//! An agent puts its held thing down (Engine v2 E4's caller, #3604): the intent `hands:set-down`, checked off the
//! clock thread by the edit checker's thread ([`crate::answers`]) and committed at a tick with lookups only.
//!
//! - **The intent.** Verb [`VERB`], its target the thing held. Parameter 1 the word (`replica::kinds::place::Word`,
//!   by its placements name under [`NS`], `place:next_to`; `here` when absent), 2 the anchor (an id, for the words
//!   that need one), 3 the facing: a node's id (toward it) or `place:to_wall`; absent, as it was.
//! - **Off the clock** ([`check`]): on the newest frozen copy at or after the intent's arrival, with the acting body
//!   stood where the controller has it (Souls' bodies are not written to the tree as they walk), E4's
//!   `sim::setdown::plan` chooses the place on the checker's own town's ground, `sim::setdown::part` makes its one
//!   part, and G2's rule judges it on the town (`sim::edit::safety::check_on`, the call `sim::setdown::judge_on`
//!   makes, its guard kept for the commit), then for resting inside another thing's solid (`edit.overlaps-thing`,
//!   #8001). Refused by name: E4's (`not-held`, `setdown.no-room`, ...) and G2's.
//! - **At the tick** ([`still_held`] and the guard's judge): the thing is still in the same hand of the same body
//!   and its new parent still stands; the bodies as they stand now are judged by the kept guard (lookups only).
//!   Then the entries are written as one part under the intent: one receipt.
//! - **Within reach** (#8798): the place is chosen within the reach a form's own put has (`acts::reach_um`, the body's
//!   size included), from where the body is to the thing's outline there, and asked again at the tick against where the
//!   body is then ([`still_near`]): one that walked away meanwhile is refused `out-of-reach`, the thing in its hand.
//!   What the world itself sets down (a leave's, a retire's, a crew's) never comes through here.
//!
//! - **Things made at a body's feet** ([`check_makes`], #6575): the same check for a form's `create` into `here`. Each
//!   kind is planned as E4's make (`What::Make`, `here`, as it was), in the order asked, on a copy of the tree that
//!   already holds the pieces before it, so no two take one spot; one G2 guard is kept for them all. All or none.
//!   Flat things only for now: a kind walkers go round needs the walkers' maps a set-down prepares. Each is within the
//!   same reach, less how far the body may have moved by the tick that writes them (`acts::judge_made`).
//!
//! Not here: walking to the spot (a move's), the form that asks for a make (#6520), a thing's lifetime (F10).

use replica::apply::Replica;
use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Refusal, Rest};
use std::collections::BTreeMap;

use replica::encode::{Name, Value};
use replica::ids::{Id, Minter};
use replica::intents::{Intent, Target};
use replica::kinds::Kinds;
use replica::kinds::place::{Facing, Outlines, Word};
use replica::kinds::sizes::Size;
use replica::pose::{Frame, Pose, Support, Vec3};
use replica::rules::json::Value as Json;
use replica::time::Micros;
use replica::tree::{Rules, Tree};
use replica::world_model::show;
use sim::edit::safety::{self, Guard, Known, Who};
use sim::ground::scene::{slot_point, xform_to};
use sim::setdown::{self as e4, What};
use sim::slots::hands::Entry;
use sim::walk::town::Town;

use crate::edit_places::point_of;

type R<T> = Result<T, Refusal>;

/// The verb of a set-down.
pub const VERB: &str = "hands:set-down";
/// The namespace of a placement word or a facing in the intent: a text in a part is a namespaced name
/// (`v2/docs/effects.md`), so `here` is sent as `place:here`.
pub const NS: &str = "place:";

fn refusal(name: &'static str, detail: impl Into<String>) -> Refusal {
    Refusal {
        name,
        detail: detail.into(),
    }
}

/// The live bodies a proposed resting outline would cover, including the part's own crew and seated bodies.
/// `outline` and the absolute bottom/top `band` are in `ground`'s frame, from the same physical geometry the
/// caller is about to commit. A member must step clear before that commit; a stranger makes it wait or choose
/// another place. This reads state only and returns bodies in id order, never moves them or repairs a landing.
///
/// Both physical contact and the new walk cut matter: a body just outside the load but inside its cut would be
/// left off legal ground and could move on restart. The cut uses the existing map clearance, while contact uses
/// the body's admitted radius and full height, including feet below the map's step-over band. Lying and slotted
/// bodies use the same conservative horizontal reach (radius plus admitted height) as `assembly::others`. One held
/// where its thing lists no point is at the point the thing's entry gives (`entries`, the world's, by kind), at world
/// time `now` (#8827).
pub fn landing_blockers(
    tree: &Tree,
    (entries, now): (&Json, Micros),
    controller: &sim::controller::Controller,
    ground: Id,
    outline: &[[i64; 2]; 4],
    band: [i64; 2],
) -> R<Vec<Id>> {
    use sim::ground::{BODY_HIGH, BODY_LOW, cut_round, scene};

    let bad = |detail: String| refusal("setdown.body-check", detail);
    if band[1] <= band[0] {
        return Err(bad(
            "a resting load needs an outline and a positive height span".into(),
        ));
    }
    let frame = tree
        .handle(ground)
        .ok_or_else(|| bad("no resting ground".into()))?;
    let to_root = xform_to(tree, frame, tree.root()).map_err(&bad)?;
    let [w, x, y, z] = to_root.rot.parts();
    let inverse = if w == 0 {
        to_root.rot
    } else {
        replica::pose::Quat::new(w, -x, -y, -z).map_err(|e| bad(format!("{e:?}")))?
    };
    let mut blocked = Vec::new();
    for id in controller.ids() {
        let body = controller
            .body(id)
            .ok_or_else(|| bad(format!("no body {}", show(id))))?;
        let build = controller
            .build(id)
            .ok_or_else(|| bad(format!("no build {}", show(id))))?;
        let from = tree
            .handle(body.pose.frame.node)
            .ok_or_else(|| bad(format!("no frame for {}", show(id))))?;
        let slot = match body.pose.frame.slot {
            Some(slot) => match scene::slot_point(tree, from, slot) {
                Some(p) => p,
                None => e4::in_thing(
                    tree,
                    body.pose.frame,
                    Vec3::ZERO,
                    &|thing, slot| point_of(tree, entries, thing, slot),
                    now,
                )
                .map_err(|r| bad(format!("no slot for {}: {r}", show(id))))?,
            },
            None => Vec3::ZERO,
        };
        let in_frame = body
            .pose
            .position
            .plus(slot)
            .map_err(|e| bad(format!("{e:?}")))?;
        let world = xform_to(tree, from, tree.root())
            .and_then(|x| x.point(in_frame))
            .map_err(&bad)?;
        let relative = Vec3::new(
            world.x - to_root.pos.x,
            world.y - to_root.pos.y,
            world.z - to_root.pos.z,
        );
        let p = inverse
            .rotate(relative)
            .map_err(|e| bad(format!("{e:?}")))?;
        let radius = build.size.radius_mm();
        let lies = controller
            .input(id)
            .ok_or_else(|| bad(format!("no input for {}", show(id))))?
            .stance
            == sim::controller::Stance::Lie;
        let long = if lies || body.pose.frame.slot.is_some() {
            build.height_mm * 1000
        } else {
            0
        };
        let touches = band[1] > p.y
            && band[0] < p.y + build.height_mm * 1000
            && scene::within(outline, [p.x, p.z], radius * 1000 + long);
        let off_ground = band[1] > p.y + BODY_LOW * 1000
            && band[0] < p.y + BODY_HIGH * 1000
            && cut_round(outline, [p.x, p.z], radius);
        if touches || off_ground {
            blocked.push(id);
        }
    }
    blocked.sort();
    Ok(blocked)
}

/// A set-down as the clock thread takes it, for the checker.
#[derive(Clone, Debug)]
pub struct Ask {
    pub id: Id,
    pub soul: Id,
    pub body: Id,
    pub thing: Id,
    pub word: Word,
    pub anchor: Option<Id>,
    pub facing: Facing,
    /// The replica's version at its arrival: it is planned on a copy at least this new.
    pub planned: u64,
    pub at: Micros,
}

/// A set-down checked off the clock: the hand it is taken from, its entries, the parent it goes to, whether it asks
/// for G3's rebuild, G2's guard, and the Souls' bodies on the copy (those the controller holds are judged where it
/// has them at the commit).
pub struct Checked {
    pub thing: Id,
    pub body: Id,
    pub hand: u64,
    pub parent: Id,
    pub entries: Vec<Entry>,
    pub walk: bool,
    pub guard: Guard,
    pub souls: Vec<Who>,
    /// The reach it was chosen within, and the thing's outline in `parent`'s frame ([`still_near`]).
    pub reach: e4::Reach,
    pub outline: Vec<sim::activity::carry::Quad>,
    /// Where the body stood when it was chosen, on the open ground's plan: where a body that walked away since is sent
    /// back to. None for one that sat or lay.
    pub stood: Option<Vec3>,
}

/// The ask of intent `id` driving `body`: its thing, words and facing, or the reason it is not one.
pub fn read(
    intent: &Intent,
    id: Id,
    body: Id,
    planned: u64,
    at: Micros,
) -> Result<Ask, &'static str> {
    let Some(Target::Node(thing)) = intent.target else {
        return Err("setdown.no-thing");
    };
    let p = &intent.parameters;
    let word = match p.get(&1) {
        None => Word::Here,
        Some(Value::Text(t)) => t
            .as_str()
            .strip_prefix(NS)
            .and_then(Word::from_name)
            .ok_or("setdown.unknown-word")?,
        Some(_) => return Err("setdown.unknown-word"),
    };
    let id_at = |k| match p.get(&k) {
        None => Ok(None),
        Some(v) => replica::effects::read_id(v)
            .map(Some)
            .map_err(|_| "arg-malformed"),
    };
    let anchor = id_at(2)?;
    let facing = match p.get(&3) {
        None => Facing::AsItWas,
        Some(Value::Text(t)) if t.as_str().strip_prefix(NS) == Some("to_wall") => Facing::ToWall,
        Some(Value::Text(t)) if t.as_str().strip_prefix(NS) == Some("as_it_was") => Facing::AsItWas,
        Some(_) => Facing::Toward(id_at(3)?.ok_or("arg-malformed")?),
    };
    Ok(Ask {
        id,
        soul: match intent.actor {
            Actor::Soul(s) => s,
            _ => body,
        },
        body,
        thing,
        word,
        anchor,
        facing,
        planned,
        at,
    })
}

/// What a put that names a place sets down: the thing, the word and the anchor ([`of_form`]).
pub type PutDown = (Id, Word, Option<Id>);

/// A form's put that names a place, not a slot (#7246): `{"step": "put", "place": {"at": .., "anchor": ..}}`, as a
/// body's `put thing=<id> at=<placement> [anchor=<id>]` is written (SA-F11, #2883). It is the set-down this module
/// checks: the thing the step's `what` names (else the form's `reparent` effect's `what`, as the form runner reads a
/// put with no `what`), the word its `at` gives (a word, or an argument holding one) and the thing its `anchor` names
/// when the caller gave one. `None` for any other form (one with other steps, or effects besides its `reparent`);
/// refused `arg-missing` for a thing the caller left out and `setdown.unknown-word` for a word not in the placements
/// list. Facing stays as it was.
pub fn of_form(
    form: &Json,
    things: &BTreeMap<String, Id>,
    values: &skills::form_runner::Args,
) -> Option<Result<PutDown, &'static str>> {
    // Only a form that is that one put and nothing more: a form with other steps or other effects is the form
    // runner's, which would lose them here.
    let [step] = form.get("steps").and_then(Json::arr)? else {
        return None;
    };
    if step.get("step").and_then(Json::str) != Some("put") || step.get("slot").is_some() {
        return None;
    }
    let effects = form.get("effects").and_then(Json::arr).unwrap_or(&[]);
    if effects.len() > 1
        || effects
            .iter()
            .any(|e| e.get("change").and_then(Json::str) != Some("reparent"))
    {
        return None;
    }
    let place = step.get("place")?;
    fn arg(v: Option<&Json>) -> Option<&str> {
        v.and_then(|v| v.get("arg")).and_then(Json::str)
    }
    let what = step.get("what").or_else(|| {
        form.get("effects")
            .and_then(Json::arr)?
            .iter()
            .find(|e| e.get("change").and_then(Json::str) == Some("reparent"))?
            .get("what")
    });
    Some((|| {
        let key = arg(what).ok_or("arg-missing")?;
        let thing = *things.get(key).ok_or("arg-missing")?;
        let word = match (place.get("at").and_then(Json::str), arg(place.get("at"))) {
            (Some(w), _) => Some(w),
            (None, Some(a)) => match values.get(a) {
                Some(skills::form_runner::Arg::Name(n)) => Some(n.as_str()),
                None => return Err("arg-missing"),
                Some(_) => None,
            },
            (None, None) => Some(Word::Here.name()),
        }
        .and_then(|w| Word::from_name(w.strip_prefix(NS).unwrap_or(w)))
        .ok_or("setdown.unknown-word")?;
        let anchor = arg(place.get("anchor")).and_then(|a| things.get(a).copied());
        Ok((thing, word, anchor))
    })())
}

/// The copy's tree with `body` at `pose`, where the controller has it, or where the tree has it with none. A body held
/// in a slot its thing lists no point for, or one that moves about its thing, is put at the point it is at now
/// ([`e4::in_thing`], #8827), in the thing's own axes: every reader of this tree then finds it, and what it holds, where it is.
fn standing(copy: &Replica, entries: &Json, body: Id, pose: Option<Pose>, at: Micros) -> R<Tree> {
    let mut tree = copy.tree().frozen();
    let had = || {
        let n = tree.node(tree.handle(body)?)?;
        let (node, place) = (n.parent()?, n.place()?);
        Some(Pose {
            frame: Frame {
                node,
                slot: n.slot(),
            },
            position: place.position,
            orientation: place.orientation,
            support: place.support,
        })
    };
    let listed = |f: Frame| match (f.slot, tree.handle(f.node)) {
        (Some(slot), Some(h)) => {
            slot_point(&tree, h, slot).is_some() && e4::slot_course(&tree, f).is_none()
        }
        _ => true,
    };
    let pose = match pose.or_else(had) {
        Some(p) if !listed(p.frame) => Some(Pose {
            frame: Frame {
                node: p.frame.node,
                slot: None,
            },
            position: e4::in_thing(
                &tree,
                p.frame,
                p.position,
                &|thing, slot| point_of(&tree, entries, thing, slot),
                at,
            )?,
            support: Support::Surface {
                surface: p.frame.node,
                height: 0,
            },
            ..p
        }),
        _ => pose,
    };
    let Some(pose) = pose else { return Ok(tree) };
    let n = tree
        .handle(body)
        .and_then(|h| tree.node(h))
        .ok_or_else(|| refusal("intent.no-body", show(body)))?;
    let Some(parent) = n.parent() else {
        return Ok(tree);
    };
    let from = Frame {
        node: parent,
        slot: n.slot(),
    };
    let entry: Entry = (
        body,
        n.audience(),
        Body::Changes(vec![ChangeRec {
            change: Change::Reparent {
                node: body,
                from,
                pose,
            },
            rest: Rest::new(),
        }]),
    );
    let p = e4::part(
        copy.header(),
        tree.next(),
        at,
        body,
        Cause::World,
        vec![entry],
    )?;
    tree.apply(copy.header(), &p)?;
    Ok(tree)
}

/// Every Soul's body where it is, in the root's frame, with its size class: no place is chosen within its own class's
/// clearance of one, as that class's ground is cut round the thing (#6320). One held in a slot is at the slot's point,
/// as [`e4::body_in_root`] has it (#8827); where neither its thing nor the thing's entry (`entries`) gives one, the
/// thing's own place is kept clear for it. One riding what is under way at world time `at` is left out: it is not where
/// the tree has it.
fn stood(
    tree: &Tree,
    entries: &Json,
    bodies: &[Who],
    classes: &BTreeMap<Id, Size>,
    at: Micros,
) -> Vec<(Vec3, Size)> {
    let points = |thing, slot| point_of(tree, entries, thing, slot);
    bodies
        .iter()
        .filter_map(|w| {
            let Pose {
                frame, position, ..
            } = w.pose;
            let bare = Frame {
                slot: None,
                ..frame
            };
            if !e4::rests(tree, frame, &points, at) {
                return None;
            }
            let at = e4::body_in_root(tree, frame, position, &points, at)
                .or_else(|_| e4::body_in_root(tree, bare, position, &points, at))
                .ok()?;
            Some((at, classes.get(&w.body).copied().unwrap_or(Size::Standard)))
        })
        .collect()
}

/// Checks `a` off the clock thread on `copy` and the checker's `town` (its open ground's), with `bodies` the Souls'
/// bodies as G2 judges them (the controller's where it holds them), `classes` each body's size class where it is not
/// the standard (the clock's snapshot), and `souls` the copy's. `entries` are the world's, by kind.
#[allow(clippy::too_many_arguments)]
pub fn check(
    a: &Ask,
    copy: &Replica,
    entries: &Json,
    town: Option<&mut Town>,
    rules: &Rules,
    mint: &mut Minter,
    bodies: &[Who],
    classes: &BTreeMap<Id, Size>,
    souls: Vec<Who>,
) -> R<Checked> {
    let town = town.ok_or_else(|| refusal("setdown.no-ground", "the zone has no open ground"))?;
    let pose = bodies.iter().find(|w| w.body == a.body).map(|w| w.pose);
    // Whether it stands: a seat it was in is no point to send it back to (#8827).
    let stands = match pose {
        Some(p) => p.frame.slot.is_none(),
        None => placed(copy.tree(), a.body)?.0.slot.is_none(),
    };
    let tree = standing(copy, entries, a.body, pose, a.at)?;
    let hand = tree
        .handle(a.thing)
        .and_then(|h| tree.node(h))
        .filter(|n| n.parent() == Some(a.body))
        .and_then(|n| n.slot())
        .ok_or_else(|| {
            refusal(
                "not-held",
                format!("{} holds no {}", show(a.body), show(a.thing)),
            )
        })?;
    let standing = stood(&tree, entries, bodies, classes, a.at);
    let (frame, position) = placed(&tree, a.body)?;
    let reach = reach_from(
        &tree,
        (frame, position),
        classes.get(&a.body).copied(),
        a.at,
    )?;
    let ask = e4::Ask {
        soul: a.soul,
        body: a.body,
        what: What::Held(a.thing),
        word: a.word,
        anchor: a.anchor,
        facing: a.facing,
        bodies: &standing,
        reach: Some(reach),
    };
    let header = copy.header();
    let none = |_: &Name| None;
    let planned = town.with_ground(|_, ground| {
        let mut w = e4::World {
            tree: &tree,
            rules,
            ground,
            outlines: &none,
            header,
            mint,
        };
        e4::plan(&mut w, &ask, a.at)
    })?;
    // Judged as the body's: G2's bodies name their Soul by its body (`crate::buildsafe`), so the holder's own thing is
    // not counted in use by it.
    let part = e4::part(
        header,
        tree.next(),
        a.at,
        a.body,
        Cause::Intent(a.id),
        planned.entries.clone(),
    )?;
    // G2's rule as `sim::setdown::judge_on` calls it, its guard kept for the commit's lookups.
    let (guard, v) = safety::check_on(&tree, header, &part, bodies, &Known::of(town))
        .map_err(|e| refusal("setdown.unsafe-check", e))?;
    verdict(&v)?;
    // Then a thing that would rest inside another thing's solid (#8001), as `sim::setdown::judge_on` refuses it.
    let found = safety::overlaps(&tree, header, town.ground, &part)
        .map_err(|e| refusal("setdown.unsafe-check", e))?;
    // A set-down makes no joint: no pair is set aside as joined.
    if let Some(o) = safety::refused(&found, |_| false) {
        return Err(refusal(safety::OVERLAPS, o.text()));
    }
    Ok(Checked {
        thing: a.thing,
        body: a.body,
        hand,
        parent: planned.chosen.parent,
        entries: planned.entries,
        walk: planned.walk,
        guard,
        souls,
        reach,
        outline: planned.outline,
        stood: stands
            .then(|| {
                let (floor, ground) = (tree.handle(frame.node)?, tree.handle(town.ground)?);
                xform_to(&tree, floor, ground).ok()?.point(position).ok()
            })
            .flatten(),
    })
}

/// Where the tree has `body`: its frame and its position there.
fn placed(tree: &Tree, body: Id) -> R<(Frame, Vec3)> {
    tree.handle(body)
        .and_then(|h| tree.node(h))
        .and_then(|n| {
            let frame = Frame {
                node: n.parent()?,
                slot: n.slot(),
            };
            Some((frame, n.place()?.position))
        })
        .ok_or_else(|| refusal("intent.no-body", show(body)))
}

/// The reach of a body of class `size` (the standard when `None`) at a place of `tree` at world time `at`: a form's
/// own ([`crate::acts`]).
fn reach_from(
    tree: &Tree,
    (frame, position): (Frame, Vec3),
    size: Option<Size>,
    at: Micros,
) -> R<e4::Reach> {
    let size = size.unwrap_or(Size::Standard);
    Ok(e4::Reach {
        from: e4::body_in_root(tree, frame, position, &|_, _| None, at)?,
        um: crate::acts::reach_um(size.reach_more_mm() * 1000),
        size,
    })
}

/// Things made at a body's feet (#6575), as the clock thread takes them for the checker: the intent, its Soul and
/// body, where the controller has the body (`None`: its entry in the bodies judged, else where the copy has it; given,
/// it is the one pose the maker stands, is kept clear of and is judged at), the kinds to make in order, and when.
#[derive(Clone, Debug)]
pub struct MakeAsk {
    pub id: Id,
    pub soul: Id,
    pub body: Id,
    pub pose: Option<Pose>,
    pub kinds: Vec<Name>,
    /// The replica's version at its arrival: it is planned on a copy at least this new.
    pub planned: u64,
    pub at: Micros,
}

/// One thing a make writes: its id (minted off the clock: the one committed), its kind, its parent, its pose there
/// (its support in it) and the planner's fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub node: Id,
    pub kind: Name,
    pub parent: Id,
    pub pose: Pose,
    pub fields: BTreeMap<u64, Value>,
}

/// Things made at a body's feet, checked off the clock: each made thing in the order asked, the entries that write
/// them (one `Create` each, the same order), G2's guard for the commit tick, and the copy's Souls.
pub struct CheckedMakes {
    pub body: Id,
    pub made: Vec<Made>,
    pub entries: Vec<Entry>,
    pub guard: Guard,
    pub souls: Vec<Who>,
}

/// The made thing's outlines from the world's `kinds` (section 7), refused before anything is planned:
/// `setdown.unknown-kind` for a kind that gives none, `effect-not-built` for one walkers go round.
fn flat_outlines(kinds: &Kinds, kind: &Name) -> R<Outlines> {
    let o = kinds
        .get(kind.as_str())
        .and_then(|k| k.geometry)
        .map(|g| g.outlines())
        .ok_or_else(|| {
            refusal(
                "setdown.unknown-kind",
                format!("{} gives no outline", kind.as_str()),
            )
        })?;
    if o.walk.is_some() {
        return Err(refusal(
            "effect-not-built",
            format!(
                "create here of a thing walkers go round ({})",
                kind.as_str()
            ),
        ));
    }
    Ok(o)
}

/// Checks `a` off the clock thread (#6575), as [`check`] does a set-down: on `copy` with the body stood where the
/// controller has it, on the checker's `town`, each standing body kept clear by its own class (`classes`). Each kind
/// is E4's make `here`, as it was, planned on this function's own tree with the pieces before it already made, so
/// their footprints are among what the next must not meet; then G2's rule judges them all as one part, its guard
/// kept. All or none: the first piece with no place refuses the whole ask by the planner's name (`setdown.no-room`).
#[allow(clippy::too_many_arguments)]
pub fn check_makes(
    a: &MakeAsk,
    copy: &Replica,
    entries: &Json,
    town: Option<&mut Town>,
    rules: &Rules,
    kinds: &Kinds,
    mint: &mut Minter,
    bodies: &[Who],
    classes: &BTreeMap<Id, Size>,
    souls: Vec<Who>,
) -> R<CheckedMakes> {
    let town = town.ok_or_else(|| refusal("setdown.no-ground", "the zone has no open ground"))?;
    if a.kinds.is_empty() {
        return Err(refusal("setdown.no-thing", "nothing to make"));
    }
    let mut outlines = BTreeMap::new();
    for k in &a.kinds {
        outlines.insert(k.clone(), flat_outlines(kinds, k)?);
    }
    // One pose for the maker everywhere: where it stands on the tree, the clearance the planner keeps from it, and
    // where G2 judges it. `a.pose`, when given, is the controller's and replaces the maker's entry in `bodies`.
    let moved: Vec<Who>;
    let bodies = match a.pose {
        Some(pose) => {
            moved = bodies
                .iter()
                .map(|w| {
                    if w.body == a.body {
                        Who { pose, ..w.clone() }
                    } else {
                        w.clone()
                    }
                })
                .collect();
            &moved[..]
        }
        None => bodies,
    };
    let pose = bodies
        .iter()
        .find(|w| w.body == a.body)
        .map(|w| w.pose)
        .or(a.pose);
    let before = standing(copy, entries, a.body, pose, a.at)?;
    let standing = stood(&before, entries, bodies, classes, a.at);
    let mut reach = reach_from(
        &before,
        placed(&before, a.body)?,
        classes.get(&a.body).copied(),
        a.at,
    )?;
    // The tick that writes them takes a body this far off the pose they were planned from (`acts::judge_made`).
    reach.um -= skills::route::AT_GOAL;
    let header = copy.header();
    // Only the kinds asked give outlines here, so a thing already made of one (with no boxes) is met by its footprint.
    let outline = |k: &Name| outlines.get(k).copied();
    let mut tree = before.frozen();
    let (made, entries) = town.with_ground(|_, ground| -> R<(Vec<Made>, Vec<Entry>)> {
        let (mut made, mut entries) = (Vec::new(), Vec::new());
        for kind in &a.kinds {
            let ask = e4::Ask {
                soul: a.soul,
                body: a.body,
                what: What::Make(kind.clone()),
                word: Word::Here,
                anchor: None,
                facing: Facing::AsItWas,
                bodies: &standing,
                reach: Some(reach),
            };
            let planned = {
                let mut w = e4::World {
                    tree: &tree,
                    rules,
                    ground: &mut *ground,
                    outlines: &outline,
                    header,
                    mint: &mut *mint,
                };
                e4::plan(&mut w, &ask, a.at)?
            };
            // The piece made on this tree, so the next is planned round it.
            let p = e4::part(
                header,
                tree.next(),
                a.at,
                a.body,
                Cause::Intent(a.id),
                planned.entries.clone(),
            )?;
            tree.apply(header, &p)?;
            let c = planned.chosen;
            let fields = planned
                .entries
                .iter()
                .find_map(|(_, _, b)| match b {
                    Body::Changes(cs) => cs.iter().find_map(|r| match &r.change {
                        Change::Create { node, fields, .. } if *node == c.thing => {
                            Some(fields.clone())
                        }
                        _ => None,
                    }),
                    _ => None,
                })
                .unwrap_or_default();
            made.push(Made {
                node: c.thing,
                kind: kind.clone(),
                parent: c.parent,
                pose: c.pose,
                fields,
            });
            entries.extend(planned.entries);
        }
        Ok((made, entries))
    })?;
    // G2's rule on the copy as it stands, the pieces as one part, its guard kept for the commit's lookups.
    let part = e4::part(
        header,
        before.next(),
        a.at,
        a.body,
        Cause::Intent(a.id),
        entries.clone(),
    )?;
    let (guard, v) = safety::check_on(&before, header, &part, bodies, &Known::of(town))
        .map_err(|e| refusal("setdown.unsafe-check", e))?;
    verdict(&v)?;
    Ok(CheckedMakes {
        body: a.body,
        made,
        entries,
        guard,
        souls,
    })
}

/// The first unsafe body's refusal, by the rule's name, naming the Soul.
pub fn verdict(v: &[replica::edit::Unsafe]) -> R<()> {
    match v.first() {
        Some(u) => Err(refusal(
            u.name,
            format!("{} at {}", show(u.soul), show(u.node)),
        )),
        None => Ok(()),
    }
}

/// A crew's checked refusal, retaining safety facts separately from its human-readable reason.
#[derive(Clone, Debug)]
pub struct PartRefusal {
    pub reason: Refusal,
    pub unsafe_bodies: Vec<replica::edit::Unsafe>,
}

impl From<Refusal> for PartRefusal {
    fn from(reason: Refusal) -> Self {
        Self {
            reason,
            unsafe_bodies: Vec::new(),
        }
    }
}

impl std::ops::Deref for PartRefusal {
    type Target = Refusal;
    fn deref(&self) -> &Refusal {
        &self.reason
    }
}

impl std::fmt::Display for PartRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        #[cfg(debug_assertions)]
        if !self.unsafe_bodies.is_empty() {
            return write!(f, "{} {:?}", self.reason, self.unsafe_bodies);
        }
        self.reason.fmt(f)
    }
}

/// The safety boundary shared by initial crew checks and the live commit guard.
pub fn part_verdict(v: &[replica::edit::Unsafe]) -> Result<(), PartRefusal> {
    verdict(v).map_err(|reason| PartRefusal {
        reason,
        unsafe_bodies: v.to_vec(),
    })
}

/// The commit's lookups: the thing is still in the same hand of the same body, and its new parent still stands.
pub fn still_held(tree: &Tree, c: &Checked) -> R<()> {
    let held = tree
        .handle(c.thing)
        .and_then(|h| tree.node(h))
        .is_some_and(|n| n.parent() == Some(c.body) && n.slot() == Some(c.hand));
    if !held {
        return Err(refusal(
            "not-held",
            format!("{} no longer holds {}", show(c.body), show(c.thing)),
        ));
    }
    if tree.handle(c.parent).is_none() {
        return Err(refusal("setdown.gone", show(c.parent)));
    }
    Ok(())
}

/// The commit's second look at the reach (#8798), by lookups: the body where `bodies` has it now (where the tree has
/// it, in a world with none) is still within the reach its set-down was chosen within, of the place where its parent has
/// it now. Either may have moved. Past it: `out-of-reach`, with how far it is, and where the body stood when the place
/// was chosen if the body is the one that moved. `entries` are the world's, by kind, as [`check`] had them, and `at`
/// the world's time.
pub fn still_near(
    tree: &Tree,
    entries: &Json,
    bodies: Option<&crate::bodies::Bodies>,
    c: &Checked,
    at: Micros,
) -> R<()> {
    let now = bodies
        .and_then(|b| b.runner.controller.body(c.body))
        .map(|b| (b.pose.frame, b.pose.position));
    let (frame, position) = match now {
        Some(p) => p,
        None => placed(tree, c.body)?,
    };
    let points = |thing, slot| point_of(tree, entries, thing, slot);
    near(
        tree,
        c,
        e4::body_in_root(tree, frame, position, &points, at)?,
    )
}

/// [`still_near`] for a body at root point `from`.
pub fn near(tree: &Tree, c: &Checked, from: Vec3) -> R<()> {
    let far = e4::gap(tree, c.parent, &c.outline, from)?;
    if far <= c.reach.um {
        return Ok(());
    }
    let next = match c.stood {
        _ if from == c.reach.from => "ask again".to_owned(),
        Some(p) => format!(
            "stand at ({}, {}) mm, then ask again",
            p.x / 1000,
            p.z / 1000
        ),
        None => "walk nearer to that place, then ask again".to_owned(),
    };
    Err(refusal(
        "out-of-reach",
        format!(
            "{} is now {} mm from where it would be put down, reach {} mm; next: {next}",
            show(c.body),
            e4::mm(far),
            c.reach.um / 1000
        ),
    ))
}
