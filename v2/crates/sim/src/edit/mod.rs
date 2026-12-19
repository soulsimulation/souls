//! A creator's edit committed (Engine v2 G1, #2746): the clock thread's share. `replica::edit::check` ran off the
//! clock on a frozen copy; here the clock thread confirms that what the edit touches is unchanged since it was planned
//! (`replica::edit::confirm`), mints the placed nodes' ids, and writes the batch as generic effects (T6) under one
//! cause, the edit's intent, with the creator as actor, through the one write path every act uses
//! ([`crate::commit::write`]): one part, applied whole or not at all, which the caller appends to the log as it does an
//! act's. It runs no search: the safety rule's verdict on its tick is lookups only.
//!
//! Each effect is written by its own node (T6 rule 6): a place by its parent, a move, set or remove by the node itself.
//! Operations in a row with the same writer and audience share one effect.
//!
//! The safety rule (G2's [`safety`], wired by #3280): [`plan`] runs off the clock after the check, writing the
//! would-be part on the copy (placed nodes under provisional ids, [`PROVISIONAL`], or, from the edit checker, the ids
//! its commit will mint, [`plan_classes`]) and handing it to
//! [`safety::guard`]. [`commit`] takes the plan and the bodies as they stand on its tick, and refuses the edit by the
//! first unsafe body's name ([`safety::Guard::judge`], lookups only) before it mints or writes anything.
//!
//! A terrain edit (G5's [`terrain`]) is guarded the same way: planned off the clock, its Souls and resting things
//! judged on the commit tick before the safety rule. A creator's weather is set through [`weather`].
//!
//! Each effect carries the named events that say what the edit did (#5006 row 14, [`events_of`]): `souls:placed`
//! (one a thing), `souls:moved`, `souls:changed` and `souls:removed`, each naming the changes it explains. With the
//! envelope's actor (the creator) and world time, they are the edit's public event index rows
//! (`replica::history::events::rows`), from which God Mode's panel lists the creator's edits. They add no state.

pub mod safety;
pub mod terrain;
pub mod undo;
pub mod weather;

use crate::commit::{off_clock, write_guarded};
use crate::ground::Versions;
use crate::structure::Structure;
use crate::timed::Defaults;
use crate::walk::town::{Basis, Rebuilt};
use replica::apply::Replica;
use replica::edit::{Checked, Op, Ref, Refused, confirm};
use replica::effects::{Body, Cause, Change, ChangeRec, Effect, Envelope, Event, Part, Rest};
use replica::encode::{Name, Value, encode};
use replica::ids::{Id, Minter, Scope};
use replica::kinds::defined;
use replica::kinds::sizes::Size;
use replica::pose::{Frame, Support};
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::{Audience, show};
use safety::{Guard, Known, Who, guard, guard_kept_classes, guard_on};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The scope of the ids a plan gives placed nodes on the copy: never minted for a node of a zone.
pub const PROVISIONAL: Scope = Scope([0xff; 16]);

/// The named events of a creator's edit (#5006 row 14), by the change each explains: a create, a reparent, a remove,
/// and any other change (a set, a link, an unlink).
pub const EV_PLACED: &str = "souls:placed";
pub const EV_MOVED: &str = "souls:moved";
pub const EV_REMOVED: &str = "souls:removed";
pub const EV_CHANGED: &str = "souls:changed";

/// The named events of one effect of a creator's edit, in the order of first use, each naming the changes it explains:
/// one for each thing placed (a place's effect is written by the parent, so its index row names the parent, and one
/// row a thing counts them), and one for each other kind of change it holds. None for an effect with no changes.
pub fn events_of(changes: &[Change]) -> Option<Vec<Event>> {
    let mut events: Vec<Event> = Vec::new();
    for (i, change) in changes.iter().enumerate() {
        let name = match change {
            Change::Create { .. } => EV_PLACED,
            Change::Reparent { .. } => EV_MOVED,
            Change::Remove { .. } => EV_REMOVED,
            _ => EV_CHANGED,
        };
        let same = if name == EV_PLACED {
            None
        } else {
            events.iter_mut().find(|e| e.name.as_str() == name)
        };
        match same {
            Some(e) => e.changes.push(i as u64),
            None => events.push(Event {
                name: Name::new(name).expect("a constant name"),
                fields: BTreeMap::new(),
                changes: vec![i as u64],
                rest: Rest::new(),
            }),
        }
    }
    (!events.is_empty()).then_some(events)
}

/// A committed edit: its part, for the log and the views, and the receipt's map from each temporary name to the id
/// the engine minted for it.
#[derive(Clone, Debug)]
pub struct Committed {
    pub part: Arc<Part>,
    pub names: BTreeMap<u64, Id>,
}

/// An edit checked and guarded off the clock, ready for its commit tick.
pub struct Planned {
    pub checked: Checked,
    /// Shared with the places the edit registers again (#8544): their commit-tick check judges the free places near
    /// the edit on this guard's ground.
    guard: Arc<Guard>,
    classes: BTreeMap<Size, Guard>,
    terrain: Option<terrain::Guard>,
    map: Option<PlannedMap>,
    /// The pairs the edit would stand through each other, found off the clock (#8001), and each new thing's op name
    /// by its id on the copy, to name it in the refusal.
    pub(crate) overlaps: Vec<safety::Overlap>,
    placed: BTreeMap<Id, u64>,
}

/// The ground the guard built for an edit's or an undo's part on the checker's town (#3743, #8714), kept for the map
/// preparation: it
/// installs this instead of building the same ground again when the part, its open ground, versions and basis are
/// the ones it prepares from ([`PlannedMap::reuse`]).
pub struct PlannedMap {
    part: Part,
    ground: Id,
    versions: Versions,
    basis: Basis,
    rebuilt: Rebuilt,
}

impl PlannedMap {
    /// The ground [`guard_kept_classes`] `rebuilt` for `part` on `known`, kept with what it was built from.
    pub fn of(part: Part, known: &Known<'_>, rebuilt: Rebuilt) -> PlannedMap {
        PlannedMap {
            part,
            ground: known.ground,
            versions: known.versions.clone(),
            basis: known.basis.clone(),
            rebuilt,
        }
    }

    /// The part it was built for.
    pub fn part(&self) -> &Part {
        &self.part
    }

    /// The kept ground, when it is the ground `part` leaves on `ground` with `versions` and the very `basis` (shared
    /// handles, [`Basis::same`]): the same part byte for byte, so the same ids. Otherwise none, and the caller builds it.
    pub fn reuse(
        self,
        part: &Part,
        ground: Id,
        versions: &Versions,
        basis: &Basis,
    ) -> Option<Rebuilt> {
        let bytes = |p: &Part| encode(&p.to_value()).ok();
        (self.ground == ground
            && self.versions == *versions
            && self.basis.same(basis)
            && bytes(&self.part).is_some_and(|b| Some(b) == bytes(part)))
        .then_some(self.rebuilt)
    }
}

impl Planned {
    /// The ground the guard built, taken out to be reused or dropped off the clock (#3743).
    pub fn take_map(&mut self) -> Option<PlannedMap> {
        self.map.take()
    }

    /// The standard body class's guard (#8544): a free place's stand point near the edit is judged on it
    /// ([`Guard::near`], [`Guard::stand_blocked`]).
    pub fn guard(&self) -> Arc<Guard> {
        Arc::clone(&self.guard)
    }
}

fn refused(name: &'static str, detail: impl Into<String>) -> Refused {
    Refused {
        op: None,
        name,
        detail: detail.into(),
    }
}

/// Off the clock thread, after `replica::edit::check` on the same copy: the safety rule's guard for the part the edit
/// would commit (see the module's notes). `ground` is the zone's open ground, none in a zone without one.
pub fn plan(checked: Checked, copy: &Replica, ground: Option<Id>) -> Result<Planned, Refused> {
    plan_with(checked, copy, ground, Minter::new(PROVISIONAL), |part| {
        Ok((guard(copy.tree(), copy.header(), ground, part)?, None))
    })
}

/// [`plan`] in a zone with a town (G2b, #3488): the guard cuts only what the edit can affect ([`safety::guard_on`]).
/// `known` is the town as it stood at the copy's version.
pub fn plan_on(checked: Checked, copy: &Replica, known: &Known) -> Result<Planned, Refused> {
    plan_with(
        checked,
        copy,
        Some(known.ground),
        Minter::new(PROVISIONAL),
        |part| Ok((guard_on(copy.tree(), copy.header(), part, known)?, None)),
    )
}

/// The same guarded plan, preparing every active non-default footprint off-clock. `names` is a copy of the minter
/// the commit will mint with (#3743), so the planned part has the ids the committed one will; on a town, the ground
/// the guard built is kept in the plan ([`Planned::take_map`]).
pub fn plan_classes(
    checked: Checked,
    copy: &Replica,
    ground: Option<Id>,
    known: Option<&Known<'_>>,
    sizes: impl IntoIterator<Item = Size>,
    names: Minter,
) -> Result<Planned, Refused> {
    let mut classes = BTreeMap::new();
    let planned = plan_with(checked, copy, ground, names, |part| {
        match known {
            // Each class on the town's kept basis for it, as the standard class's (#6285): no whole ground cut.
            Some(k) => {
                let (g, kept, rebuilt) =
                    guard_kept_classes(copy.tree(), copy.header(), part, k, sizes)?;
                classes = kept;
                Ok((g, Some(PlannedMap::of(part.clone(), k, rebuilt))))
            }
            None => {
                for size in sizes {
                    if size != Size::Standard && !classes.contains_key(&size) {
                        classes.insert(
                            size,
                            safety::guard_for(copy.tree(), copy.header(), ground, part, size)?,
                        );
                    }
                }
                Ok((guard(copy.tree(), copy.header(), ground, part)?, None))
            }
        }
    })?;
    Ok(Planned { classes, ..planned })
}

fn plan_with(
    checked: Checked,
    copy: &Replica,
    ground: Option<Id>,
    mut minter: Minter,
    guard: impl FnOnce(&Part) -> Result<(Guard, Option<PlannedMap>), String>,
) -> Result<Planned, Refused> {
    off_clock();
    // A doorway's row is read at its first end, in field 22, with at least five values after its link (`ground::scene`,
    // a door's removal): a doorway link, or a link with a door, owned by its second end, or a doorway link whose row
    // is elsewhere or short, would leave its floor unreadable and its door unremovable (#3934 review).
    for (i, op) in checked.edit.ops.iter().enumerate() {
        use crate::ground::scene::{DOORWAY, F_DOORWAYS};
        let Op::Link {
            ty,
            owner,
            field,
            row,
            door,
            ..
        } = op
        else {
            continue;
        };
        let doorway = ty.as_str() == DOORWAY;
        let why = if *owner == replica::world_model::End::Second
            && (door.is_some() || *field == F_DOORWAYS || doorway)
        {
            "a doorway link is owned by its first end, where its row is read"
        } else if doorway && (*field != F_DOORWAYS || row.len() < 5) {
            "a doorway link writes a row of at least 5 values to field 22"
        } else {
            continue;
        };
        return Err(Refused {
            op: Some(i),
            name: "edit.link",
            detail: why.to_owned(),
        });
    }
    let names = names(&checked, &mut minter)?;
    // At the check no timed field is written: the commit writes them at its own tick (#6371).
    let effects = effects(
        copy.tree(),
        copy.version(),
        &checked,
        &names,
        0,
        &Defaults::default(),
    )?;
    let bytes = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(copy.header().hash().to_bytes())),
        (
            2,
            Value::Array(effects.iter().map(Effect::to_value).collect()),
        ),
    ])))
    .map_err(|e| refused("encoding", e.to_string()))?;
    let part = Part::read(&bytes).map_err(|r| refused(r.name, r.detail))?;
    if let Some(g) = ground {
        on_ground(copy, g, &part)?;
    }
    // A solid through another thing's solid (#8001): found here, off the clock; refused on the commit tick, where the
    // world's joint types set joined parts aside, after the bodies the guard judges there.
    let overlaps = match ground {
        Some(g) => safety::overlaps(copy.tree(), copy.header(), g, &part)
            .map_err(|e| refused("edit.unchecked", e))?,
        None => Vec::new(),
    };
    let terrain = terrain::guard(copy.tree(), copy.header(), ground, &checked, &part)?;
    let (guard, map) = guard(&part).map_err(|e| refused("edit.unchecked", e))?;
    Ok(Planned {
        checked,
        guard: Arc::new(guard),
        classes: BTreeMap::new(),
        terrain,
        map,
        overlaps,
        placed: names.iter().map(|(n, id)| (*id, *n)).collect(),
    })
}

/// A thing placed or moved off the world's open ground (#3958).
pub const OFF_GROUND: &str = "edit.off-ground";

/// Refuses, by [`OFF_GROUND`], a part that leaves a thing past the open ground `ground`'s extent
/// ([`crate::ground::open::off_ground`]), before any ground is cut for it: the walkers' maps are cut over the whole
/// extent, so a thing 100 km off would have the edit's check cut squares for minutes and every edit after it wait.
/// A thing no walker meets (a loose beam, placed or moved) is held to it too, by its origin: placed in millimetres
/// where metres were meant, it would stand 24 km off, past anyone's reach.
fn on_ground(copy: &Replica, ground: Id, part: &Part) -> Result<(), Refused> {
    let before = copy.tree();
    let mut changed = crate::ground::changed(before, part);
    for e in &part.effects {
        if let Body::Changes(cs) = &e.body {
            for c in cs {
                if let Change::Create { node, .. } | Change::Reparent { node, .. } = &c.change
                    && !changed.contains(node)
                {
                    changed.push(*node);
                }
            }
        }
    }
    if changed.is_empty() {
        return Ok(());
    }
    let mut after = before.frozen();
    // A part that does not apply is refused by the guard, which applies it again.
    if after.apply(copy.header(), part).is_err() {
        return Ok(());
    }
    match crate::ground::open::off_ground(before, &after, ground, &changed) {
        Ok(None) => Ok(()),
        Ok(Some(why)) => Err(refused(OFF_GROUND, why)),
        Err(e) => Err(refused("edit.unchecked", e)),
    }
}

/// Each placed node's temporary name and the id `minter` gives it.
fn names(checked: &Checked, minter: &mut Minter) -> Result<BTreeMap<u64, Id>, Refused> {
    let mut names = BTreeMap::new();
    for op in &checked.edit.ops {
        if let Op::Place { name, .. } | Op::Doorway { name, .. } | Op::Link { name, .. } = op {
            let id = minter
                .mint()
                .map_err(|e| refused("edit.ids-exhausted", e.to_string()))?;
            names.insert(*name, id);
        }
    }
    Ok(names)
}

/// Commits a planned edit on the live replica at world time `at` (see the module's notes), or refuses it whole: a
/// refusal changes nothing. `bodies` are the zone's Souls' bodies as they stand on this tick. A preview's or a test's:
/// a placed thing gets no timed field (#6371), so a world's own commit is [`commit_guarded_classes`] with its table.
pub fn commit(
    live: &mut Replica,
    minter: &mut Minter,
    planned: &Planned,
    bodies: &[Who],
    at: Micros,
) -> Result<Committed, Refused> {
    commit_guarded(live, minter, planned, bodies, at, &Structure::default())
}

/// [`commit`], with the world's structure rule checked on the write (B18, `crate::structure`); no timed fields.
pub fn commit_guarded(
    live: &mut Replica,
    minter: &mut Minter,
    planned: &Planned,
    bodies: &[Who],
    at: Micros,
    structure: &Structure,
) -> Result<Committed, Refused> {
    commit_guarded_classes(
        live,
        minter,
        planned,
        bodies,
        at,
        structure,
        &BTreeMap::new(),
        &Defaults::default(),
    )
}

/// [`commit`], each body judged by its own size class's guard; no timed fields (a preview's).
pub fn commit_classes(
    live: &mut Replica,
    minter: &mut Minter,
    planned: &Planned,
    bodies: &[Who],
    at: Micros,
    classes: &BTreeMap<Id, Size>,
) -> Result<Committed, Refused> {
    commit_guarded_classes(
        live,
        minter,
        planned,
        bodies,
        at,
        &Structure::default(),
        classes,
        &Defaults::default(),
    )
}
/// [`commit_classes`], with the world's structure rule checked on the write (B18; a running world's, B20 #3356), and
/// each placed thing given its kind's timed fields set at `at` (`timed`, #6371): the world's own commit. The other
/// commits are previews and tests, and place with no timed defaults.
#[allow(clippy::too_many_arguments)]
pub fn commit_guarded_classes(
    live: &mut Replica,
    minter: &mut Minter,
    planned: &Planned,
    bodies: &[Who],
    at: Micros,
    structure: &Structure,
    classes: &BTreeMap<Id, Size>,
    timed: &Defaults,
) -> Result<Committed, Refused> {
    let (names, effects) = guarded(live, minter, planned, bodies, at, structure, classes, timed)?;
    let part = write_guarded(live, &effects, structure).map_err(|r| refused(r.name, r.detail))?;
    Ok(Committed { part, names })
}

/// #8271: a check-only edit, judged as [`commit_guarded_classes`] would judge it, with `live` left as it was: the
/// same guards in the same order (the stamps, the terrain, each body's guard, the overlaps, the structure rule on the
/// part it would write, its room). Never a second copy of a rule: both run [`guarded`] and then the write path's own
/// check (`commit::check_guarded`). Not run: the replica's own apply, which takes what those guards admitted.
#[allow(clippy::too_many_arguments)]
pub fn check_guarded_classes(
    live: &Replica,
    minter: &mut Minter,
    planned: &Planned,
    bodies: &[Who],
    at: Micros,
    structure: &Structure,
    classes: &BTreeMap<Id, Size>,
    timed: &Defaults,
) -> Result<(), Refused> {
    let (_, effects) = guarded(live, minter, planned, bodies, at, structure, classes, timed)?;
    crate::commit::check_guarded(live, &effects, structure).map_err(|r| refused(r.name, r.detail))
}

/// An edit that says it was planned on a version the world has not reached.
pub const PLANNED_AHEAD: &str = "edit.planned-ahead";

/// The guards [`commit_guarded_classes`] runs before it writes, and the effects it would write under the ids it
/// mints.
#[allow(clippy::too_many_arguments)]
fn guarded(
    live: &Replica,
    minter: &mut Minter,
    planned: &Planned,
    bodies: &[Who],
    at: Micros,
    structure: &Structure,
    classes: &BTreeMap<Id, Size>,
    timed: &Defaults,
) -> Result<(BTreeMap<u64, Id>, Vec<Effect>), Refused> {
    let checked = &planned.checked;
    // #8380: the version an edit says it was planned on comes from its sender. One ahead of the world would pass
    // every "changed since" guard below, whatever changed.
    if checked.edit.planned > live.version() {
        return Err(Refused {
            op: None,
            name: PLANNED_AHEAD,
            detail: format!(
                "the edit says it was planned on version {}, and the world is at {}",
                checked.edit.planned,
                live.version()
            ),
        });
    }
    confirm(live, checked)?;
    if let Some(t) = &planned.terrain {
        t.judge(bodies)?;
    }
    let mut unsafe_ = Vec::new();
    for body in bodies {
        let size = classes.get(&body.body).copied().unwrap_or(Size::Standard);
        let guard = if size == Size::Standard {
            &planned.guard
        } else {
            match planned.classes.get(&size) {
                Some(guard) => guard,
                None if unsafe_.is_empty() => {
                    return Err(refused(
                        "edit.class-unchecked",
                        "the current body's footprint was not prepared",
                    ));
                }
                None => break,
            }
        };
        unsafe_.extend(guard.judge(std::slice::from_ref(body)));
    }
    if let Some(first) = unsafe_.first() {
        let detail = unsafe_.iter().map(|u| u.text()).collect::<Vec<_>>();
        return Err(refused(first.name, detail.join("\n")));
    }
    if let Some(o) = planned.overlaps.iter().find(|o| !o.joined_in(structure)) {
        // A thing the edit places has no id until it commits: it is named by its op.
        let new = |id: Id| planned.placed.get(&id).copied();
        // The op that places one of the two, or else the first that moves one of them.
        let ops = &planned.checked.edit.ops;
        let pair = [o.thing, o.other];
        let op = pair
            .into_iter()
            .find_map(new)
            .and_then(|n| {
                ops.iter().position(
                    |op| matches!(op, Op::Place { name, .. } | Op::Doorway { name, .. } if *name == n),
                )
            })
            .or_else(|| {
                ops.iter().position(|op| match op {
                    Op::Move { node: Ref::Node(id), .. } => pair.contains(id),
                    Op::Move { node: Ref::New(n), .. } => pair.iter().any(|id| new(*id) == Some(*n)),
                    _ => false,
                })
            });
        return Err(Refused {
            op,
            name: safety::OVERLAPS,
            detail: o.text_as(|id| {
                new(id).map_or_else(|| show(id), |n| format!("the edit's place {n}"))
            }),
        });
    }
    let names = names(checked, minter)?;
    let effects = effects(live.tree(), live.version(), checked, &names, at, timed)?;
    Ok((names, effects))
}

/// The effects of a checked edit on `tree` at version `first`, its placed nodes under `names`, each placed thing with
/// its kind's timed fields set at `at` (#6371) unless the place sets the field itself.
fn effects(
    tree: &Tree,
    first: u64,
    checked: &Checked,
    names: &BTreeMap<u64, Id>,
    at: Micros,
    timed: &Defaults,
) -> Result<Vec<Effect>, Refused> {
    let edit = &checked.edit;
    let audiences: BTreeMap<u64, Audience> = edit
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Place { name, audience, .. } => Some((*name, *audience)),
            _ => None,
        })
        .collect();
    // A kind the world defines (#6780): its record as the tree holds it, or as this edit defines it (the check made its
    // fields the canonical record and full name).
    let batch: BTreeMap<&str, &[u8]> = edit
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Place { kind, fields, .. } if defined::is_definition(kind.as_str()) => {
                match fields.get(&defined::ENTRY) {
                    Some(Value::Bytes(b)) => Some((defined::named(fields)?, b.as_slice())),
                    _ => None,
                }
            }
            _ => None,
        })
        .collect();
    let held = |full: &str| {
        defined::defined_named(tree, full)
            .or_else(|| batch.get(full).and_then(|b| defined::stored(full, b)))
    };
    let id = |r: Ref| match r {
        Ref::Node(id) => id,
        Ref::New(n) => names[&n],
    };
    let audience = |r: Ref| match r {
        Ref::New(n) => audiences[&n],
        Ref::Node(id) => names
            .iter()
            .find_map(|(name, minted)| {
                (*minted == id)
                    .then(|| audiences.get(name))
                    .flatten()
                    .copied()
            })
            .or_else(|| {
                tree.handle(id)
                    .and_then(|h| tree.node(h))
                    .map(|n| n.audience())
            })
            .unwrap_or(Audience::Everyone),
    };
    let mut frames: BTreeMap<Id, (Id, Option<u64>)> = BTreeMap::new();
    let mut fields: BTreeMap<(Id, u64), Value> = BTreeMap::new();
    let mut linked: BTreeMap<Id, [Id; 2]> = BTreeMap::new();
    let mut groups: Vec<(Id, Audience, Vec<Change>)> = Vec::new();
    for (index, op) in edit.ops.iter().enumerate() {
        if let Some(geometry) = checked.geometry.get(&index) {
            let wall = id(geometry.wall);
            fields.insert(
                (wall, crate::ground::scene::F_SOLIDS),
                geometry.solids.clone(),
            );
            groups.push((
                wall,
                audience(geometry.wall),
                vec![Change::Set {
                    node: wall,
                    field: crate::ground::scene::F_SOLIDS,
                    to: geometry.solids.clone(),
                    by: None,
                }],
            ));
        }
        if let Op::Doorway {
            name,
            door,
            from,
            to,
            at: [x, z],
            yaw,
            width,
            height,
            wall,
            closed,
            open,
        } = op
        {
            use crate::ground::scene::{DOORWAY, F_DOORWAYS, F_OPEN_DOOR_LINK};
            let (owner_audience, leaf_audience) = (audience(*from), audience(*door));
            let (from, to, door, link) = (id(*from), id(*to), id(*door), names[name]);
            let mut rows_list = match field(tree, &fields, from, F_DOORWAYS) {
                Value::Array(rows) => rows,
                _ => Vec::new(),
            };
            rows_list.push(Value::Array(vec![
                link.to_value(),
                Value::Text(Name::new("eden:door").unwrap()),
                int(*x),
                int(*z),
                int(*yaw),
                int(*width),
                int(*height),
            ]));
            let rows = Value::Array(rows_list);
            fields.insert((from, F_DOORWAYS), rows.clone());
            fields.insert((door, F_OPEN_DOOR_LINK), link.to_value());
            linked.insert(link, [from, to]);
            groups.push((
                from,
                owner_audience,
                vec![
                    Change::Link {
                        link,
                        ty: Name::new(DOORWAY).unwrap(),
                        ends: [from, to],
                        owner: replica::world_model::End::First,
                        audience: owner_audience,
                    },
                    Change::Set {
                        node: from,
                        field: F_DOORWAYS,
                        to: rows,
                        by: None,
                    },
                ],
            ));
            groups.push((
                door,
                leaf_audience,
                vec![
                    Change::Set {
                        node: door,
                        field: F_OPEN_DOOR_LINK,
                        to: link.to_value(),
                        by: None,
                    },
                    Change::Set {
                        node: door,
                        field: replica::edit::DOOR_GEOMETRY,
                        to: Value::Array(vec![
                            id(*wall).to_value(),
                            Value::Array(closed.clone()),
                            Value::Array(open.clone()),
                        ]),
                        by: None,
                    },
                ],
            ));
            continue;
        }
        if let Op::Link {
            name,
            ty,
            ends,
            owner,
            field: on,
            row,
            door,
            bare,
        } = op
        {
            // A bare link (a creator's joint): the link alone, as a Soul's `part:put` makes it.
            if *bare {
                let end = usize::from(*owner == replica::world_model::End::Second);
                let both = [id(ends[0]), id(ends[1])];
                groups.push((
                    both[end],
                    audience(ends[end]),
                    vec![Change::Link {
                        link: names[name],
                        ty: ty.clone(),
                        ends: both,
                        owner: *owner,
                        audience: audience(ends[end]),
                    }],
                ));
                continue;
            }
            // #3728: the link, its row appended to its owner's field, and the door standing in it naming it.
            use crate::ground::scene::F_OPEN_DOOR_LINK;
            let end = usize::from(*owner == replica::world_model::End::Second);
            let (both, link) = ([id(ends[0]), id(ends[1])], names[name]);
            let (at, seen) = (both[end], audience(ends[end]));
            let mut rows = match field(tree, &fields, at, *on) {
                Value::Array(rows) => rows,
                _ => Vec::new(),
            };
            rows.push(Value::Array(
                std::iter::once(link.to_value())
                    .chain(row.iter().cloned())
                    .collect(),
            ));
            let rows = Value::Array(rows);
            fields.insert((at, *on), rows.clone());
            if end == 0 && *on == crate::ground::scene::F_DOORWAYS {
                linked.insert(link, both);
            }
            groups.push((
                at,
                seen,
                vec![
                    Change::Link {
                        link,
                        ty: ty.clone(),
                        ends: both,
                        owner: *owner,
                        audience: seen,
                    },
                    Change::Set {
                        node: at,
                        field: *on,
                        to: rows,
                        by: None,
                    },
                ],
            ));
            if let Some(door) = door {
                let d = id(*door);
                fields.insert((d, F_OPEN_DOOR_LINK), link.to_value());
                groups.push((
                    d,
                    audience(*door),
                    vec![Change::Set {
                        node: d,
                        field: F_OPEN_DOOR_LINK,
                        to: link.to_value(),
                        by: None,
                    }],
                ));
            }
            continue;
        }
        let (writer, seen_by, change) = match op {
            Op::Place {
                name,
                kind,
                parent,
                at: spot,
                audience,
                fields,
            } => {
                let p = id(*parent);
                frames.insert(names[name], (p, spot.slot));
                let mut made = fields.clone();
                timed.fill(kind.as_str(), &mut made, at, &held);
                let mut pose = spot.pose(p);
                // #7503: a thing put in another thing with neither a slot nor a support named, standing inside one of
                // that thing's boxes (a toast at a table's origin), rests on its top, as a set-down on it would. A
                // parent placed in the same edit is left as written: its boxes are not in the tree yet, and a new
                // building's own parts (floors, doors) are placed in it this way.
                if spot.slot.is_none()
                    && spot.support == Support::None
                    && let Some(y) = crate::setdown::rest_on(tree, p, pose.position)
                {
                    pose.position.y = y;
                    pose.support = Support::Surface {
                        surface: p,
                        height: 0,
                    };
                }
                let change = Change::Create {
                    node: names[name],
                    kind: kind.clone(),
                    pose,
                    audience: *audience,
                    fields: made,
                };
                (p, *audience, change)
            }
            Op::Move { node, at } => {
                let n = id(*node);
                // Its frame as the batch has left it so far, else as the tree has it.
                let (parent, slot) = frames.get(&n).copied().unwrap_or_else(|| {
                    tree.handle(n)
                        .and_then(|h| tree.node(h))
                        .and_then(|x| x.parent().map(|p| (p, x.slot())))
                        .unwrap_or_else(|| unreachable!("the check found it"))
                });
                frames.insert(n, (parent, at.slot));
                let change = Change::Reparent {
                    node: n,
                    from: Frame { node: parent, slot },
                    pose: at.pose(parent),
                };
                (n, audience(*node), change)
            }
            Op::Set { node, field, to } => {
                let n = id(*node);
                let change = Change::Set {
                    node: n,
                    field: *field,
                    to: to.clone(),
                    by: None,
                };
                (n, audience(*node), change)
            }
            Op::Rows {
                node,
                field: on,
                rows,
            } => {
                // #3728: the field with the rows merged in, as one set (`replica::edit::merged_rows`); the check has
                // refused rows that do not merge, so the field as it is stands in for none.
                // #8380: rows that only replace rows the field holds are written as those rows alone, so a land
                // edit's part carries the tiles it changes and never the whole terrain again.
                let n = id(*node);
                let now = field(tree, &fields, n, *on);
                // #8380: the check merged these rows into the field as its copy held it. Rows that no longer go into
                // the field as it is now are refused whole; the field as it was once stood in for them, and the
                // operation then wrote nothing while the rest of its batch committed.
                let to = replica::edit::rows_merged(Some(&now), rows).map_err(|why| Refused {
                    op: Some(index),
                    name: "edit.stale",
                    detail: format!(
                        "the rows no longer go into field {on} of {} as it is now ({why})",
                        show(n)
                    ),
                })?;
                // #8380: rows that leave the field as it is write nothing. They once wrote the whole field as a set
                // (a terrain's 5.4 MB for a cells row of no amounts, or for a whole row the field already holds).
                if to == now {
                    continue;
                }
                let change = match replica::edit::changed_rows(&now, &to) {
                    Some(rows) => {
                        fields.insert((n, *on), to);
                        Change::Rows {
                            node: n,
                            field: *on,
                            rows,
                        }
                    }
                    None => Change::Set {
                        node: n,
                        field: *on,
                        to,
                        by: None,
                    },
                };
                (n, audience(*node), change)
            }
            Op::Remove { node } => {
                let n = id(*node);
                use crate::ground::scene::{DOORWAY, F_DOORWAYS, F_OPEN_DOOR_LINK};
                if let Ok(link) =
                    replica::effects::read_id(&field(tree, &fields, n, F_OPEN_DOOR_LINK))
                {
                    let ends = linked.get(&link).copied().or_else(|| {
                        tree.link(link)
                            .filter(|(ty, ..)| ty.as_str() == DOORWAY)
                            .map(|(_, ends, ..)| ends)
                    });
                    if let Some([owner, _]) = ends {
                        let mut rows = field(tree, &fields, owner, F_DOORWAYS);
                        if let Value::Array(ref mut rows_list) = rows {
                            rows_list.retain(|r| !matches!(r, Value::Array(r) if r.first() == Some(&link.to_value())));
                        }
                        fields.insert((owner, F_DOORWAYS), rows.clone());
                        groups.push((
                            owner,
                            audience(Ref::Node(owner)),
                            vec![
                                Change::Unlink { link },
                                Change::Set {
                                    node: owner,
                                    field: F_DOORWAYS,
                                    to: rows,
                                    by: None,
                                },
                            ],
                        ));
                        linked.remove(&link);
                    }
                }
                (n, audience(*node), Change::Remove { node: n })
            }
            Op::Doorway { .. } | Op::Link { .. } => unreachable!("handled above"),
        };
        match &change {
            Change::Create {
                node,
                fields: added,
                ..
            } => fields.extend(added.iter().map(|(k, v)| ((*node, *k), v.clone()))),
            Change::Set {
                node, field, to, ..
            } => {
                fields.insert((*node, *field), to.clone());
            }
            _ => {}
        }
        match groups.last_mut() {
            Some((w, a, changes)) if *w == writer && *a == seen_by => changes.push(change),
            _ => groups.push((writer, seen_by, vec![change])),
        }
    }
    Ok(groups
        .into_iter()
        .zip(first..)
        .map(|((node, audience, changes), sequence)| Effect {
            envelope: Envelope {
                sequence,
                at,
                cause: Cause::Intent(edit.intent),
                actor: edit.actor,
                audience,
                node,
            },
            events: events_of(&changes),
            body: Body::Changes(
                changes
                    .into_iter()
                    .map(|change| ChangeRec {
                        change,
                        rest: Rest::new(),
                    })
                    .collect(),
            ),
            rest: Rest::new(),
        })
        .collect())
}

fn field(tree: &Tree, staged: &BTreeMap<(Id, u64), Value>, node: Id, key: u64) -> Value {
    staged
        .get(&(node, key))
        .cloned()
        .or_else(|| {
            tree.handle(node)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.fields().get(&key).cloned())
        })
        .unwrap_or_else(|| Value::Array(Vec::new()))
}

fn int(n: i64) -> Value {
    u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
}

#[cfg(test)]
mod defined_tests;

#[cfg(test)]
mod doorway_lowering_tests {
    use super::*;
    use crate::ground::scene::{F_DOORWAYS, F_OPEN_DOOR_LINK, F_SOLIDS};
    use replica::edit::{DOOR_GEOMETRY, DoorGeometry, Edit};
    use replica::effects::Actor;

    /// #3728: a link operation lowers to the link, its row appended to the owner's field and the door naming it, in
    /// one part that passes its canonical reader; nothing else (no wall is cut).
    #[test]
    fn a_link_lowers_to_its_link_its_row_and_its_door() {
        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let door = im.nodes["door-building-to-b"];
        let leaf = im.tree.node(im.tree.handle(door).unwrap()).unwrap();
        let old = replica::effects::read_id(&leaf.fields()[&F_OPEN_DOOR_LINK]).unwrap();
        let (ty, [from, to], owner, _) = im.tree.link(old).unwrap();
        let owner_rows = |tree: &replica::tree::Tree| match tree
            .node(tree.handle(from).unwrap())
            .unwrap()
            .fields()
            .get(&F_DOORWAYS)
            .cloned()
        {
            Some(Value::Array(rows)) => rows,
            _ => Vec::new(),
        };
        let row = owner_rows(&im.tree)
            .into_iter()
            .find_map(|r| match r {
                Value::Array(r) if r.first() == Some(&old.to_value()) => Some(r[1..].to_vec()),
                _ => None,
            })
            .expect("the doorway's row at its owner");
        let checked = Checked {
            edit: Edit {
                claim: None,
                intent: Id::new(Scope([0xec; 16]), 1).unwrap(),
                actor: Actor::Creator(Id::new(Scope([0xed; 16]), 1).unwrap()),
                planned: 0,
                ops: vec![Op::Link {
                    name: 1,
                    ty: ty.clone(),
                    ends: [Ref::Node(from), Ref::Node(to)],
                    owner,
                    field: F_DOORWAYS,
                    row: row.clone(),
                    door: Some(Ref::Node(door)),
                    bare: false,
                }],
            },
            reads: Vec::new(),
            parents: Vec::new(),
            geometry: BTreeMap::new(),
        };
        let link = Id::new(Scope([0xee; 16]), 1).unwrap();
        let lowered = effects(
            &im.tree,
            0,
            &checked,
            &BTreeMap::from([(1, link)]),
            0,
            &Defaults::default(),
        )
        .unwrap();
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (
                2,
                Value::Array(lowered.iter().map(Effect::to_value).collect()),
            ),
        ])))
        .unwrap();
        let part = Part::read(&bytes).expect("the lowered link's part passes its canonical reader");
        let mut want = owner_rows(&im.tree);
        want.push(Value::Array(
            std::iter::once(link.to_value()).chain(row).collect(),
        ));
        let mut seen = Vec::new();
        for effect in &part.effects {
            let Body::Changes(changes) = &effect.body else {
                continue;
            };
            for c in changes {
                match &c.change {
                    Change::Link { link: id, ends, .. } => {
                        assert_eq!((*id, *ends, effect.envelope.node), (link, [from, to], from));
                        seen.push("link");
                    }
                    Change::Set {
                        node,
                        field: F_DOORWAYS,
                        to: Value::Array(rows),
                        ..
                    } => {
                        assert_eq!(
                            (*node, rows),
                            (from, &want),
                            "the row is appended, the others kept"
                        );
                        seen.push("row");
                    }
                    Change::Set {
                        node,
                        field: F_OPEN_DOOR_LINK,
                        to: v,
                        ..
                    } => {
                        assert_eq!((*node, v), (door, &link.to_value()));
                        seen.push("door");
                    }
                    other => panic!("a link changes nothing else: {other:?}"),
                }
            }
        }
        assert_eq!(seen, ["link", "row", "door"]);
    }

    /// #3728: a rows operation lowers to one set of the whole field, each row merged over the one with its first two
    /// values (a land edit's changed tiles), the other rows kept.
    #[test]
    fn rows_lower_to_one_set_of_the_merged_field() {
        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let wall = im.nodes["building"];
        let Value::Array(rows) = im
            .tree
            .node(im.tree.handle(wall).unwrap())
            .unwrap()
            .fields()[&F_SOLIDS]
            .clone()
        else {
            panic!("solid rows")
        };
        let Value::Array(mut first) = rows[0].clone() else {
            panic!("a row")
        };
        first.push(Value::Uint(1));
        let added = Value::Array(vec![Value::Nint(9_999), Value::Nint(9_999)]);
        let checked = Checked {
            edit: Edit {
                claim: None,
                intent: Id::new(Scope([0xec; 16]), 1).unwrap(),
                actor: Actor::Creator(Id::new(Scope([0xed; 16]), 1).unwrap()),
                planned: 0,
                ops: vec![Op::Rows {
                    node: Ref::Node(wall),
                    field: F_SOLIDS,
                    rows: vec![Value::Array(first.clone()), added.clone()],
                }],
            },
            reads: Vec::new(),
            parents: Vec::new(),
            geometry: BTreeMap::new(),
        };
        let lowered = effects(
            &im.tree,
            0,
            &checked,
            &BTreeMap::new(),
            0,
            &Defaults::default(),
        )
        .unwrap();
        let mut want = rows.clone();
        want[0] = Value::Array(first);
        want.push(added);
        let sets: Vec<_> = lowered
            .iter()
            .filter_map(|e| match &e.body {
                Body::Changes(c) => Some(c),
                _ => None,
            })
            .flatten()
            .map(|c| c.change.clone())
            .collect();
        assert_eq!(sets.len(), 1);
        assert!(
            matches!(&sets[0], Change::Set { node, field: F_SOLIDS, to: Value::Array(r), .. } if *node == wall && *r == want)
        );
    }

    #[test]
    fn g1f_lowered_doorway_part_uses_the_importers_qualified_row_label() {
        assert_eq!(
            DOOR_GEOMETRY, 100,
            "entries take 28 to 79 (replica::fields)"
        );
        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let door = im.nodes["door-building-to-b"];
        let leaf = im.tree.node(im.tree.handle(door).unwrap()).unwrap();
        let old_link = replica::effects::read_id(&leaf.fields()[&F_OPEN_DOOR_LINK]).unwrap();
        let (_, [from, to], ..) = im.tree.link(old_link).unwrap();
        let wall = im.nodes["building"];
        let solids = im
            .tree
            .node(im.tree.handle(wall).unwrap())
            .unwrap()
            .fields()[&F_SOLIDS]
            .clone();
        let Value::Array(rows) = &solids else {
            panic!("solid rows")
        };
        // Codec regression only: the served test separately proves authored geometry, admission and BUILDSAFE.
        let checked = Checked {
            edit: Edit {
                claim: None,
                intent: Id::new(Scope([0xec; 16]), 1).unwrap(),
                actor: Actor::Creator(Id::new(Scope([0xed; 16]), 1).unwrap()),
                planned: 0,
                ops: vec![Op::Doorway {
                    name: 1,
                    door: Ref::Node(door),
                    from: Ref::Node(from),
                    to: Ref::Node(to),
                    at: [1000, -550],
                    yaw: 0,
                    width: 1200,
                    height: 2100,
                    wall: Ref::Node(wall),
                    closed: vec![rows[0].clone()],
                    open: vec![rows[1].clone()],
                }],
            },
            reads: Vec::new(),
            parents: Vec::new(),
            geometry: BTreeMap::from([(
                0,
                DoorGeometry {
                    wall: Ref::Node(wall),
                    solids: solids.clone(),
                },
            )]),
        };
        let link = Id::new(Scope([0xee; 16]), 1).unwrap();
        let lowered = effects(
            &im.tree,
            0,
            &checked,
            &BTreeMap::from([(1, link)]),
            0,
            &Defaults::default(),
        )
        .unwrap();
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (
                2,
                Value::Array(lowered.iter().map(Effect::to_value).collect()),
            ),
        ])))
        .unwrap();
        let part = Part::read(&bytes)
            .expect("the actual lowered doorway Part must pass its canonical reader");
        let mut saw = (false, false, false, false);
        for effect in &part.effects {
            let Body::Changes(changes) = &effect.body else {
                continue;
            };
            for change in changes {
                match &change.change {
                    Change::Link { link: id, ends, .. } => {
                        assert_eq!((*id, *ends), (link, [from, to]));
                        saw.0 = true;
                    }
                    Change::Set {
                        node,
                        field: F_DOORWAYS,
                        to: Value::Array(rows),
                        ..
                    } if *node == from => {
                        let Value::Array(row) = rows.last().unwrap() else {
                            panic!("doorway row")
                        };
                        assert_eq!(row[0], link.to_value());
                        assert_eq!(row[1], Value::Text(Name::new("eden:door").unwrap()));
                        saw.1 = true;
                    }
                    Change::Set {
                        node,
                        field: F_OPEN_DOOR_LINK,
                        to,
                        ..
                    } if *node == door => {
                        assert_eq!(*to, link.to_value());
                        saw.2 = true;
                    }
                    Change::Set {
                        node,
                        field: DOOR_GEOMETRY,
                        ..
                    } if *node == door => {
                        saw.3 = true;
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(saw, (true, true, true, true));
        println!(
            "G1f lowered Part canonical reader PASS; qualified eden:door row, exact link endpoints, leaf backlink and owned geometry present"
        );
    }
}

#[cfg(test)]
mod on_top_tests {
    use super::*;
    use crate::ground::scene::F_SOLIDS;
    use replica::edit::{Edit, Spot};
    use replica::effects::{Actor, Envelope};
    use replica::pose::{Pose, Quat, Vec3};

    /// A cabinet that is not a table, put on the test world's ground (of the kind of its ring, which the ground
    /// admits), its boxes in mm: a base 0 to 450 high with a shelf board 1200 to 1250 over it; 2 m east a block turned a
    /// quarter, 600 by 200 before its turn, 0 to 700; 2 m west two boxes stacked, 0 to 500 and 500 to 900.
    fn cabinet() -> (Tree, Id) {
        host(
            &[
                [0, 0, 400, 200, 0, 0, 450],
                [0, 0, 400, 200, 0, 1200, 1250],
                [2000, 0, 300, 100, 90_000, 0, 700],
                [-2000, 0, 300, 300, 0, 0, 500],
                [-2000, 0, 300, 300, 0, 500, 900],
            ],
            &[],
        )
    }

    /// A thing put on the test world's ground with boxes `solids` (N1's rows, mm: `[cx, cz, hx, hz, yaw mdeg, y0, y1]`)
    /// and slots `slots` (`[n, x, y, z]`, mm, its frame).
    fn host(solids: &[[i64; 7]], slots: &[[i64; 4]]) -> (Tree, Id) {
        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let ring = im.nodes["ring"];
        let ring = im.tree.node(im.tree.handle(ring).unwrap()).unwrap();
        let (kind, ground) = (ring.kind().clone(), ring.parent().unwrap());
        let row = |r: &[i64]| {
            Value::Array(
                r.iter()
                    .map(|n| match u64::try_from(*n) {
                        Ok(u) => Value::Uint(u),
                        Err(_) => Value::Nint(n.unsigned_abs() - 1),
                    })
                    .collect(),
            )
        };
        let solids = Value::Array(solids.iter().map(|r| row(r)).collect());
        let mut fields = BTreeMap::from([(F_SOLIDS, solids)]);
        if !slots.is_empty() {
            fields.insert(
                crate::ground::scene::F_SLOTS,
                Value::Array(slots.iter().map(|r| row(r)).collect()),
            );
        }
        let node = Id::new(Scope([0xca; 16]), 1).unwrap();
        let create = Change::Create {
            node,
            kind,
            pose: Pose {
                frame: Frame {
                    node: ground,
                    slot: None,
                },
                position: Vec3::new(-30_000_000, 0, -30_000_000),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: ground,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields,
        };
        let effect = Effect {
            envelope: Envelope {
                sequence: im.tree.to_state().next,
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: ground,
            },
            body: Body::Changes(vec![ChangeRec {
                change: create,
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        };
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(vec![effect.to_value()])),
        ])))
        .unwrap();
        let mut r = Replica::restored(header, im.tree, 0);
        r.apply(&Part::read(&bytes).unwrap()).expect("the cabinet");
        (r.tree().frozen(), node)
    }

    /// The pose a place in `parent` at `position` (mm) lowers to, as its point (mm) and support.
    fn lowered(
        tree: &Tree,
        parent: Ref,
        position: [i64; 3],
        slot: Option<u64>,
        support: Support,
    ) -> ([i64; 3], Support) {
        let mm = |v: i64| v * 1000;
        let checked = Checked {
            edit: Edit {
                claim: None,
                intent: Id::new(Scope([0xec; 16]), 1).unwrap(),
                actor: Actor::Creator(Id::new(Scope([0xed; 16]), 1).unwrap()),
                planned: 0,
                ops: vec![Op::Place {
                    name: 1,
                    // Any kind: the lowering reads only the parent's boxes.
                    kind: tree.node(tree.root()).unwrap().kind().clone(),
                    parent,
                    at: Spot {
                        slot,
                        position: Vec3::new(mm(position[0]), mm(position[1]), mm(position[2])),
                        orientation: Quat::IDENTITY,
                        support,
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                }],
            },
            reads: Vec::new(),
            parents: Vec::new(),
            geometry: BTreeMap::new(),
        };
        let made = Id::new(Scope([0xee; 16]), 1).unwrap();
        let mut names = BTreeMap::from([(1, made)]);
        if let Ref::New(n) = parent {
            names.insert(n, Id::new(Scope([0xef; 16]), 1).unwrap());
        }
        effects(tree, 0, &checked, &names, 0, &Defaults::default())
            .unwrap()
            .iter()
            .find_map(|e| match &e.body {
                Body::Changes(cs) => cs.iter().find_map(|c| match &c.change {
                    Change::Create { pose, .. } => Some((
                        [
                            pose.position.x / 1000,
                            pose.position.y / 1000,
                            pose.position.z / 1000,
                        ],
                        pose.support,
                    )),
                    _ => None,
                }),
                _ => None,
            })
            .expect("the create")
    }

    /// #7503: a creator's place in another thing, naming neither a slot nor a support, standing inside one of that
    /// thing's boxes, rests on its top, supported by it: out of the cabinet's base (not up to the shelf board over it),
    /// out of the turned block where its turned footprint holds the point, and out of two stacked boxes onto the upper.
    /// Beside every box, between the base and the board, above all, with a slot or a support named, or in a parent the
    /// same edit places, the place is as written.
    #[test]
    fn a_thing_placed_in_a_thing_with_no_slot_rests_on_its_top() {
        let (tree, cabinet) = cabinet();
        let on = Support::Surface {
            surface: cabinet,
            height: 0,
        };
        let none = Support::None;
        let at = |p: [i64; 3]| lowered(&tree, Ref::Node(cabinet), p, None, none);
        assert_eq!(
            at([0, 0, 0]),
            ([0, 450, 0], on),
            "out of the base, not up to the board"
        );
        assert_eq!(
            at([100, 200, -100]),
            ([100, 450, -100], on),
            "from inside the base"
        );
        assert_eq!(
            at([0, 600, 0]),
            ([0, 600, 0], none),
            "between the base and the board"
        );
        assert_eq!(at([0, 1300, 0]), ([0, 1300, 0], none), "above all");
        assert_eq!(
            at([2000, 0, 250]),
            ([2000, 700, 250], on),
            "in the turned block"
        );
        assert_eq!(
            at([2250, 0, 0]),
            ([2250, 0, 0], none),
            "beside the turned block"
        );
        assert_eq!(
            at([-2000, 0, 0]),
            ([-2000, 900, 0], on),
            "out of both stacked boxes"
        );
        assert_eq!(at([5000, 0, 0]), ([5000, 0, 0], none), "beside every box");
        assert_eq!(
            lowered(&tree, Ref::Node(cabinet), [0, 0, 0], Some(1), none).0,
            [0, 0, 0],
            "a slot named"
        );
        let named = Support::Surface {
            surface: cabinet,
            height: 0,
        };
        assert_eq!(
            lowered(&tree, Ref::Node(cabinet), [0, 0, 0], None, named),
            ([0, 0, 0], named),
            "a support named"
        );
        assert_eq!(
            lowered(&tree, Ref::New(2), [0, 0, 0], None, none),
            ([0, 0, 0], none),
            "a parent the same edit places"
        );
    }

    /// #7503: a host whose own boxes leave its top out stands what is placed in it on that top, the box under it that
    /// the ground draws (its legs or sides spanning up to its top slot): a long table (two leg panels 25 to 695 mm, its
    /// top slot 760 mm up, Eden's seeded one) and a shelf unit that is no table (two side panels 0 to 1800 mm, shelves
    /// at 400, 800 and 1200 mm). Beside it, or above its top, the place is as written.
    #[test]
    fn a_thing_placed_in_a_host_with_no_slot_stands_on_its_top() {
        let none = Support::None;
        let (tree, table) = host(
            &[
                [-1200, 0, 25, 335, 0, 25, 695],
                [1200, 0, 25, 335, 0, 25, 695],
            ],
            &[[1, 0, 760, 0]],
        );
        let on = Support::Surface {
            surface: table,
            height: 0,
        };
        let at = |p: [i64; 3]| lowered(&tree, Ref::Node(table), p, None, none);
        assert_eq!(
            at([0, 0, 0]),
            ([0, 760, 0], on),
            "at its origin: on its top"
        );
        assert_eq!(
            at([600, 0, 200]),
            ([600, 760, 200], on),
            "off its middle: on its top"
        );
        assert_eq!(at([0, 900, 0]), ([0, 900, 0], none), "above its top");
        assert_eq!(at([0, 0, 1000]), ([0, 0, 1000], none), "beside it");
        let (tree, shelf) = host(
            &[
                [-450, 0, 20, 150, 0, 0, 1800],
                [450, 0, 20, 150, 0, 0, 1800],
            ],
            &[[1, 0, 400, 0], [2, 0, 800, 0], [3, 0, 1200, 0]],
        );
        let on = Support::Surface {
            surface: shelf,
            height: 0,
        };
        assert_eq!(
            lowered(&tree, Ref::Node(shelf), [0, 0, 0], None, none),
            ([0, 1200, 0], on),
            "a shelf unit: on its top shelf"
        );
    }
}
