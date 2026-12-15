//! #8354: a turning part (a door's leaf, a gate's) never swings through a Soul, whatever turns it. #8300 checks a
//! form's own turn, at its move's start and as its effects land (`sim::forms`, `crate::acts`); this holds the rest to
//! the same rule:
//!
//! - **A creator's edit** that sets a part's field is refused `edit.in-the-swing`, naming the Soul, while a Soul stands
//!   where the part would sweep ([`edit_clear`], from `crate::buildsafe::bounds_clear`): refused, not repaired, as
//!   BUILDSAFE refuses an edit that would bury a Soul.
//! - **The drawn turn.** The page turns a part over its looks table's `over_us` after the world has changed its field
//!   (a door's leaf, 0.9 s), whatever changed it: a form, a timer's world form, an edit. For that long the world keeps
//!   the part's sweep as turning ([`Turning`], fed from the effects each tick commits), and a walk that would end in it is refused `in-the-swing` with when
//!   to walk there again (`crate::bodies`), so the drawn leaf passes through nobody who walks in while it turns.
//!
//! A body is in a sweep as #8300 measures it (`replica::kinds::parts::Sweep::holds`, its radius), at a height the part
//! spans: from the part's foot up its entry's `geometry.bounds_mm` height. Places are carried between frames through
//! the tree's root ([`into_frame`]), so a body on a building's floor is measured against an outer door of it.

use replica::effects::{Body, Change, ChangeRec, Effect, TransferRec};
use replica::encode::Value;
use replica::ids::Id;
use replica::kinds::parts::{self, Sweep};
use replica::pose::{Quat, Vec3};
use replica::rules::json::Value as Json;
use replica::tree::Tree;
use sim::ground::scene::{Xform, xform_to};
use std::collections::BTreeMap;

type Micros = i64;

/// What a part of a thing sweeps, in the thing's frame, and where that frame stands in the tree root's.
#[derive(Clone, Debug)]
pub struct Swung {
    pub thing: Id,
    pub sweeps: Vec<Sweep>,
    /// How high the part stands above its foot, µm.
    pub high: i64,
    /// The thing's frame in the root's.
    pub at: Xform,
}

/// The entry of `node` in `kinds`: the one it names, else its kind's.
fn entry_of<'a>(kinds: &'a Json, n: &replica::tree::NodeRef<'_>) -> Option<&'a Json> {
    kinds.get(import_eden::entry_name(n.kind().as_str(), n.fields()))
}

/// Each of the entry's part fields, by name and number.
fn part_fields(entry: &Json) -> Vec<(String, u64)> {
    let mut out: Vec<(String, u64)> = Vec::new();
    for p in parts::parts(entry) {
        let n = match entry
            .get("state")
            .and_then(|s| s.get(&p.field))
            .and_then(|f| f.get("n"))
        {
            Some(Json::Int(n)) => u64::try_from(*n).ok(),
            _ => None,
        };
        if let Some(n) = n
            && !out.iter().any(|(_, k)| *k == n)
        {
            out.push((p.field.clone(), n));
        }
    }
    out
}

/// How high `entry`'s parts stand, µm: its bounds' height, else as high as any body.
fn high_of(entry: &Json) -> i64 {
    match entry
        .get("geometry")
        .and_then(|g| g.get("bounds_mm"))
        .and_then(Json::arr)
        .and_then(|b| b.get(1))
    {
        Some(Json::Int(h)) => i64::try_from(*h)
            .ok()
            .and_then(|h| h.checked_mul(1000))
            .unwrap_or(i64::MAX / 4),
        _ => i64::MAX / 4,
    }
}

/// What thing `thing`'s parts sweep as its part fields go from `before` (by number; one not given: its default) to
/// `after` (one not given: unchanged), with its entry from `kinds`. None when no part would turn.
pub fn swung(
    kinds: &Json,
    tree: &Tree,
    thing: Id,
    before: &dyn Fn(u64) -> Option<Value>,
    after: &dyn Fn(u64) -> Option<Value>,
) -> Option<Swung> {
    let h = tree.handle(thing)?;
    let n = tree.node(h)?;
    let entry = entry_of(kinds, &n)?;
    let fields = part_fields(entry);
    let words = |of: &dyn Fn(u64) -> Option<Value>, field: &str| {
        let (_, k) = fields.iter().find(|(f, _)| f == field)?;
        parts::held_words(entry, field, &of(*k)?)
    };
    let found = parts::sweeps(entry, &|f| words(before, f), &|f| {
        let (_, k) = fields.iter().find(|(name, _)| name == f)?;
        parts::held_words(entry, f, &after(*k)?)
    });
    if found.is_empty() {
        return None;
    }
    Some(Swung {
        thing,
        sweeps: found.into_iter().map(|(_, s)| s).collect(),
        high: high_of(entry),
        at: xform_to(tree, h, tree.root()).ok()?,
    })
}

/// Point `p` of node `from`'s frame in the frame `to` stands at in the root's.
fn into(tree: &Tree, from: Id, p: Vec3, to: &Xform) -> Option<Vec3> {
    let h = tree.handle(from)?;
    let world = xform_to(tree, h, tree.root()).ok()?.point(p).ok()?;
    let [w, x, y, z] = to.rot.parts();
    let back = Quat::new(w, -x, -y, -z)
        .or_else(|_| Quat::new(-w, x, y, z))
        .ok()?;
    back.rotate(world.minus(to.pos).ok()?).ok()
}

/// Point `p` of node `from`'s frame in node `to`'s frame, both read on `tree`.
pub fn into_frame(tree: &Tree, from: Id, p: Vec3, to: Id) -> Option<Vec3> {
    let at = xform_to(tree, tree.handle(to)?, tree.root()).ok()?;
    into(tree, from, p, &at)
}

impl Swung {
    /// Whether a body whose feet are at `p` of node `frame`'s frame (read on `tree`), `radius` µm round and `tall` µm
    /// high, stands where a part sweeps.
    pub fn holds(&self, tree: &Tree, frame: Id, p: Vec3, radius: i64, tall: i64) -> bool {
        let Some(q) = into(tree, frame, p, &self.at) else {
            return false;
        };
        q.y < self.high
            && 0 < q.y.saturating_add(tall)
            && self.sweeps.iter().any(|s| s.holds([q.x, q.z], radius))
    }
}

/// #8354: the creator's edit `planned` refused `edit.in-the-swing`, naming the Soul, when a set it makes of a thing's
/// part field (a door's `open`) would turn the part through a Soul of `souls` (each at its pose's place, a body in a
/// slot at the slot's point), its entry read from `entries`. A thing the edit places is not judged: it has no turn
/// before.
pub fn edit_clear(
    copy: &replica::apply::Replica,
    planned: &sim::edit::Planned,
    entries: &Json,
    souls: &[sim::edit::safety::Who],
) -> Result<(), replica::edit::Refused> {
    use replica::edit::{Op, Ref};
    let tree = copy.tree();
    let mut sets: BTreeMap<Id, (usize, Vec<(u64, Value)>)> = BTreeMap::new();
    for (i, op) in planned.checked.edit.ops.iter().enumerate() {
        if let Op::Set {
            node: Ref::Node(id),
            field,
            to,
        } = op
        {
            let e = sets.entry(*id).or_insert((i, Vec::new()));
            e.1.retain(|(f, _)| f != field);
            e.1.push((*field, to.clone()));
        }
    }
    let radius = replica::kinds::sizes::Size::Standard.radius_mm() * 1000;
    let tall = replica::kinds::sizes::Build::STANDARD.height_mm * 1000;
    for (thing, (op, to)) in sets {
        let after = |k: u64| to.iter().find(|(f, _)| *f == k).map(|(_, v)| v.clone());
        let now = |k: u64| {
            tree.handle(thing)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.fields().get(&k).cloned())
        };
        let Some(s) = swung(entries, tree, thing, &now, &after) else {
            continue;
        };
        for w in souls {
            let base = match w.pose.frame.slot {
                Some(n) => tree
                    .handle(w.pose.frame.node)
                    .and_then(|h| sim::ground::scene::slot_point(tree, h, n))
                    .unwrap_or(Vec3::ZERO),
                None => Vec3::ZERO,
            };
            let Ok(p) = base.plus(w.pose.position) else {
                continue;
            };
            if s.holds(tree, w.pose.frame.node, p, radius, tall) {
                return Err(replica::edit::Refused {
                    op: Some(op),
                    name: IN_THE_SWING,
                    detail: format!(
                        "{} would swing through Soul {}, in its swing; next: wait until it stands clear, then edit again",
                        replica::world_model::show(thing),
                        replica::world_model::show(w.soul)
                    ),
                });
            }
        }
    }
    Ok(())
}

/// #8354: an edit's refusal while a Soul stands where a part it turns would sweep.
pub const IN_THE_SWING: &str = "edit.in-the-swing";

/// #8354: the parts the world has turned whose drawn turn is not over: each thing with moving parts and its part fields
/// as last committed, and each sweep still being drawn with when its drawing ends. Fed from the effects each tick
/// commits ([`Turning::committed`]): the tree is walked once, at start ([`Turning::start`]), never on the clock.
#[derive(Default)]
pub struct Turning {
    /// Each thing with moving parts, its part fields' values as last committed, by number.
    known: BTreeMap<Id, Vec<(u64, Option<Value>)>>,
    started: bool,
    /// The sweeps being drawn, with when the drawing ends.
    pub drawn: Vec<(Swung, Micros)>,
    /// Whether `drawn` has changed since it was last taken ([`Turning::changed`]).
    changed: bool,
}

/// How long the page draws a part of `entry` turning as its field `field` changes, µs: its looks table's rotate row
/// for that field (`over_us`), none when it has none.
fn drawn_us(entry: &Json, field: &str) -> Option<Micros> {
    entry
        .get("looks")?
        .get("table")?
        .arr()?
        .iter()
        .filter(|r| r.get("do").and_then(Json::str) == Some("rotate"))
        .filter(|r| r.get("field").and_then(Json::str) == Some(field))
        .filter_map(|r| match r.get("over_us")? {
            Json::Int(us) => i64::try_from(*us).ok(),
            _ => None,
        })
        .max()
}

impl Turning {
    /// The things of `tree` with moving parts, each with its part fields' values now: once, as the world starts.
    pub fn start(&mut self, kinds: &Json, tree: &Tree) {
        if std::mem::replace(&mut self.started, true) {
            return;
        }
        let mut stack = vec![tree.root()];
        while let Some(h) = stack.pop() {
            let Some(n) = tree.node(h) else { continue };
            if let Some(entry) = entry_of(kinds, &n) {
                let fields = part_fields(entry);
                if !fields.is_empty() {
                    let seen = fields
                        .iter()
                        .map(|(_, k)| (*k, n.fields().get(k).cloned()))
                        .collect();
                    self.known.insert(n.id(), seen);
                }
            }
            stack.extend(tree.children(h).unwrap_or(&[]).iter().copied());
        }
    }

    /// A tick's committed `effects`, at world time `now`, `tree` as they left it: a thing with moving parts made is
    /// known, also one arriving from another zone (an arrive's carried creates); one removed (or in a subtree removed,
    /// or settled into another zone) is let go, once, after them all; and a set of a part field that turns a part
    /// starts its drawn turn, from the value last committed to the one set, as long as its looks draw it.
    pub fn committed(&mut self, kinds: &Json, tree: &Tree, effects: &[Effect], now: Micros) {
        self.start(kinds, tree);
        let mut removed = false;
        for e in effects {
            let changes: &[ChangeRec] = match &e.body {
                Body::Changes(changes) => changes,
                Body::Transfer(TransferRec::Arrive { carried, .. }) => carried,
                Body::Transfer(TransferRec::Settle { .. }) => {
                    removed = true;
                    continue;
                }
                _ => continue,
            };
            for c in changes {
                match &c.change {
                    Change::Create {
                        node, kind, fields, ..
                    } => {
                        let Some(entry) = kinds.get(import_eden::entry_name(kind.as_str(), fields))
                        else {
                            continue;
                        };
                        let parts = part_fields(entry);
                        if !parts.is_empty() {
                            let seen = parts
                                .iter()
                                .map(|(_, k)| (*k, fields.get(k).cloned()))
                                .collect();
                            self.known.insert(*node, seen);
                        }
                    }
                    Change::Remove { .. } => removed = true,
                    Change::Set {
                        node, field, to, ..
                    } => self.set(kinds, tree, (*node, *field, to), now),
                    // #8380: a rows write sets its field to what the tree now holds, row by row.
                    Change::Rows { node, field, .. } => {
                        if let Some(to) = tree
                            .handle(*node)
                            .and_then(|h| tree.node(h))
                            .and_then(|n| n.fields().get(field).cloned())
                        {
                            self.set(kinds, tree, (*node, *field, &to), now);
                        }
                    }
                    _ => {}
                }
            }
        }
        if removed {
            self.known.retain(|id, _| tree.handle(*id).is_some());
            let before = self.drawn.len();
            self.drawn.retain(|(s, _)| tree.handle(s.thing).is_some());
            self.changed |= self.drawn.len() != before;
        }
    }

    /// Field `field` of thing `thing` set to `to`: when it is a part field and its value changes, the part's drawn
    /// turn starts.
    fn set(
        &mut self,
        kinds: &Json,
        tree: &Tree,
        (thing, field, to): (Id, u64, &Value),
        now: Micros,
    ) {
        let Some(seen) = self.known.get_mut(&thing) else {
            return;
        };
        let Some(was) = seen.iter_mut().find(|(k, _)| *k == field) else {
            return;
        };
        if was.1.as_ref() == Some(to) {
            return;
        }
        let old = was.1.replace(to.clone());
        let Some(n) = tree.handle(thing).and_then(|h| tree.node(h)) else {
            return;
        };
        let Some(entry) = entry_of(kinds, &n) else {
            return;
        };
        let over = part_fields(entry)
            .iter()
            .filter(|(_, k)| *k == field)
            .filter_map(|(f, _)| drawn_us(entry, f))
            .max()
            .unwrap_or(0);
        if over <= 0 {
            return;
        }
        let before = |k: u64| {
            if k == field {
                old.clone()
            } else {
                n.fields().get(&k).cloned()
            }
        };
        let after = |k: u64| (k == field).then(|| to.clone());
        if let Some(s) = swung(kinds, tree, thing, &before, &after) {
            self.drawn.push((s, now.saturating_add(over)));
            self.changed = true;
        }
    }

    /// At world time `now`, each drawn turn that is over let go.
    pub fn expire(&mut self, now: Micros) {
        let before = self.drawn.len();
        self.drawn.retain(|(_, until)| *until > now);
        self.changed |= self.drawn.len() != before;
    }

    /// The drawn turns, when they changed since last taken: to be shared with the bodies.
    pub fn changed(&mut self) -> Option<std::sync::Arc<Vec<(Swung, Micros)>>> {
        std::mem::take(&mut self.changed).then(|| std::sync::Arc::new(self.drawn.clone()))
    }
}

/// The thing whose drawn turn of `drawn` ([`Turning::drawn`]), at world time `now`, sweeps where a standard body would
/// stand at `p` of node `frame`'s frame (read on `tree`), with when its drawing ends.
pub fn holding(
    drawn: &[(Swung, Micros)],
    tree: &Tree,
    frame: Id,
    p: Vec3,
    now: Micros,
) -> Option<(Id, Micros)> {
    let radius = replica::kinds::sizes::Size::Standard.radius_mm() * 1000;
    let tall = replica::kinds::sizes::Build::STANDARD.height_mm * 1000;
    drawn
        .iter()
        .filter(|(_, until)| *until > now)
        .find(|(s, _)| s.holds(tree, frame, p, radius, tall))
        .map(|(s, until)| (s.thing, *until))
}
