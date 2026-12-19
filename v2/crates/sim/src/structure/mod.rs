//! Joined parts hold each other up (Engine v2 B18, #3339): every change to an assembly leaves each of its parts standing,
//! held or joined, and a change that would leave one hanging is refused by name before anything moves.
//!
//! - **The rule** (End goal E201, design E101.2 in #5415; carried over from `mars/viewer/engine/construction/rules.ts`
//!   `groupStability`, `isSupported`; `invariants.ts` `uprightsSupported`). A part of an assembly is held up when it is
//!   held by at least its kind's hold crew. A standing part (a kind other parts join to: a frame, a bent, a post) is
//!   held up too when it is braced: every brace its kind names is joined at `brace_levels` or more different heights.
//!   A join counts for the brace of the join point it mates on the standing part, at that point's own height (its
//!   `at_mm` y, compared for equality only), when the part joined there is also joined to another standing part of the
//!   assembly, whichever one; it is counted over all the parts joined there, not the best single neighbour. Which join
//!   point a joint mates is the plan's: the `own` and `its` its two places list; a joint between places the plan does
//!   not list together braces nothing. A standing kind that names no brace stands only while held. Any other part (a
//!   kind that declares a joining link) is held up when its joints reach as many held-up parts of the kinds its link
//!   names as the link's `most` (a beam its two frames, a cloth its rails, a joist two beams, a sheet its joists), so
//!   none of those leaves from under it. Standing parts are judged from joints alone, first; since every part must be
//!   held up after every change, a brace to a part that would fall never commits.
//! - **To any depth** (racks T3). A kind's tier is one more than the deepest kind its joining links name; a standing
//!   kind's is 0, so a beam is 1, a joist 2, a sheet on joists 3, and content may go on. Nothing in the rule counts
//!   tiers: a part is held up when it is held by its crew or enough of the parts it is joined down to are held up,
//!   found by starting from the standing parts and adding parts until none is added. Kinds that name each other in a
//!   ring have nothing to start from, so their parts are held up only by a crew. A joint counts only between a part
//!   and one of a kind its own kind names ([`Structure::rests_on`]): a sheet joined to a beam rests on nothing.
//! - **What the kinds say** (K3, B17, E301): which kinds stand and which bear is read from the link types they declare
//!   (section 4) and their connectors (`joint` points); a hold crew from their `hold_crew` field. Read from the world's
//!   entries by name, as worldd's `assembly::slot_turns` reads `turn_mdeg`: a join point's `brace`, a standing kind's
//!   `state.brace_levels` (absent: 1), and a plan's places' `joins` (`to`, `own`, `its`). An assembly is a plan: a kind
//!   whose places (its slots) admit a standing kind and a bearing one. No kind is named here.
//! - **A holder** is a body linked to a standing part through a joint activity (B5): a started activity whose node
//!   is a child of the part, and its membership links. A holder leaving is a change like any other.
//! - **What it reads, and when.** At commit, on the one write path ([`crate::commit::write_guarded`], so acts and a
//!   creator's edits) and on an activity's write ([`crate::activity`]), before the part applies: the assemblies the
//!   part's changes touch (one is found from a changed node by its parent, at most three steps up), each one's children
//!   and their `joint` links and holders as the tree has them, with the part's changes laid over that small copy.
//!   A part that touches no assembly costs the walk up and runs no check ([`Structure::checks`] counts the checks).
//! - **Refusals:** `support.holders` (a part held by some, fewer than its crew, and not joined to stand) and
//!   `support.none` (the part, and what it would hang by), each part named by its kind's name and id, each brace by its
//!   entry's name. The verdict is computed each time, never stored.
//! - **Nothing leaves with someone on it** (racks T6, T9): a part taken out of its assembly, or removed from it, while
//!   anything is on it is refused `part.stood-on`, naming what is on it (by [`named`]) and the part. On it: a child of the part that
//!   is not a crew holding it (a body in a standing place the part gives, a thing in its slot), and whoever or
//!   whatever is on a floor the part holds (a body standing on a seated sheet; a floor's rooms, windows and places
//!   are the floor's own). What leaves in the same change does not count. With `support.none` under it, nobody is
//!   left standing on nothing: the part under a body's feet stays, and so does every part that one rests on.
//!
//! - **A part moved by a transfer** (B19, `crate::activity::seating`): a leave and arrive inside the zone is read as
//!   the change of parent it makes, so a part handed into an assembly's place, out of it to a carry, and a crew's node moved
//!   to a part (a hold) or off it are checked like any other change.
//!
//! Not here: load numbers, spans and overhangs (a sheet rests on the joists its joints name, however far apart), a
//! part's own pose (a part in an assembly's place stands). A kind with more than one joining link is counted against the
//! largest `most` among them, over all the kinds they name.

#[cfg(test)]
mod deck_tests;
#[cfg(test)]
mod plan_tests;
#[cfg(test)]
mod shade_tests;
#[cfg(test)]
mod tests;

use replica::activity::{F_STATE, MEMBER};
use replica::effects::{Actor, Body, Change, Effect, Refusal, TransferRec};
use replica::encode::Value;
use replica::ids::Id;
use replica::kinds::Kinds;
use replica::pose::Frame;
use replica::tree::Tree;
use replica::world_model::{named, plain, show};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// How far up from a changed node an assembly is looked for: an activity, its standing part, the assembly.
const UP_MOST: usize = 3;
/// An activity's state when started (`replica::activity::State`).
const STARTED: u64 = 2;
/// A crew's field (0.135 A2): the holders its hold still counts for after its last holder left the world and setting
/// its part down would have left another hanging. The hold is kept until another crew holds the part; 0 or absent is
/// none. Numbered with the activity node's own fields ([`replica::activity::F_KEPT`]).
pub const F_KEPT: u64 = replica::activity::F_KEPT;
/// An assembly's field (#5374, T4 of #5269; E201): what each of its empty places waits on, by this rule
/// ([`Structure::waits`]): a map of each empty place's number to the empty places' numbers it waits on, sorted. An empty
/// list: a part that fits would be held up there now. A filled place is not in it; a full assembly holds the empty map.
/// Written by the world with each seating and take in the assembly (worldd's assembly), right after a creator's edit,
/// and at its start (E209). Absent: not stated.
pub const F_WAITS: u64 = 147;
/// An assembly's field (E101.3, E209): its filled places whose standing parts are braced now ([`Structure::braced`]),
/// sorted: they stand with no holder. Written with [`F_WAITS`], in the same part. Absent: not stated.
pub const F_BRACED: u64 = 150;
/// An assembly's field (#5453, task 1 of the take-down): what keeps each of its filled places filled, by this rule
/// ([`Structure::keeps`], the mirror of [`F_WAITS`]): a map of each filled place's number to the filled places' numbers
/// whose parts would no longer be held up if its part left, sorted. An empty list: its part may leave now, as far as
/// support goes (what stands on it is read live, `part.stood-on`). An empty place is not in it; an empty assembly
/// holds the empty map. Written with [`F_WAITS`], in the same part. Absent: not stated. 160: 151 to 159 are taken.
pub const F_KEEPS: u64 = 160;

type R<T> = Result<T, Refusal>;

/// Entries given as (a label, an entry's JSON text), as a world's rules carry them: for tests.
#[cfg(test)]
pub(crate) fn entries_of(texts: &[(String, String)]) -> replica::rules::json::Value {
    replica::rules::json::Value::Obj(
        texts
            .iter()
            .map(|(label, json)| {
                let e = replica::rules::json::parse(json).expect("an entry");
                (label.clone(), e)
            })
            .collect(),
    )
}

/// The library's entries in `content/kinds/<family>/` for each of `families`, as [`entries_of`] gives them: for tests.
#[cfg(test)]
pub(crate) fn library(families: &[&str]) -> replica::rules::json::Value {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let mut texts = Vec::new();
    for family in families {
        for e in std::fs::read_dir(root.join(family)).expect("the kinds") {
            let p = e.expect("an entry").path();
            if p.extension().is_some_and(|x| x == "json") {
                let name = p.file_name().unwrap().to_string_lossy().into_owned();
                let json = std::fs::read_to_string(&p).expect("read");
                texts.push((format!("{family}/{name}"), json));
            }
        }
    }
    texts.sort();
    entries_of(&texts)
}

/// What a kind is to the rule: its number among the joining kinds (their plain names in order), its hold crew, and
/// how it is held up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Role {
    kind: u16,
    crew: u64,
    how: How,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    /// Others join to it; it stands held or braced. `levels`: at how many different heights each brace it names must
    /// be joined (its `brace_levels`).
    Standing { levels: usize },
    /// It joins down to parts of the kinds its links name and is held up by them: `ends` supported ones needed.
    /// `tier`: how deep it sits above a standing part (a beam 1: it hangs by its ends; a cloth on rails or a joist on
    /// beams 2, a sheet on joists 3: they rest). [`NO_TIER`] for a kind in a ring of kinds that name each other.
    Borne { ends: usize, tier: u16 },
}

/// The tier of a kind no chain of links leads down from to a standing kind.
const NO_TIER: u16 = u16::MAX;

/// A plan as the rule reads it: its places by number (its kind's slot numbers).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct Plan {
    places: BTreeMap<u64, Place>,
}

/// A place of a plan: the part kinds it admits that the rule reads (plain names, in its entry's order), and the joins
/// its part makes, as its entry lists them.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
struct Place {
    kinds: Vec<String>,
    joins: Vec<Join>,
}

/// One join a place lists: the other place, this place's part's join point (`own`) and the other's (`its`), when named.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Join {
    to: u64,
    own: Option<String>,
    its: Option<String>,
}

impl Plan {
    /// The join point on the part in place `on` that the plan says its join with the part in place `with` mates:
    /// whichever of the two lists the pair. None when neither does, or the join names no point there.
    fn point(&self, on: u64, with: u64) -> Option<&str> {
        let listed = |at: u64, to: u64| {
            self.places
                .get(&at)
                .and_then(|p| p.joins.iter().find(|j| j.to == to))
        };
        match (listed(with, on), listed(on, with)) {
            (Some(j), _) => j.its.as_deref(),
            (None, Some(j)) => j.own.as_deref(),
            (None, None) => None,
        }
    }

    /// The places the plan lists a join with `place`, whichever of the two lists it: its own list first, in order.
    fn joined(&self, place: u64) -> Vec<u64> {
        let mut out: Vec<u64> = self
            .places
            .get(&place)
            .map(|p| p.joins.iter().map(|j| j.to).collect())
            .unwrap_or_default();
        for (n, p) in &self.places {
            if *n != place && p.joins.iter().any(|j| j.to == place) && !out.contains(n) {
                out.push(*n);
            }
        }
        out
    }
}

/// The rule's reading of a world's kinds, by their names without their hashes (a running world's kinds are pinned by
/// its facts, its rule read from its entries: the same kinds, other hashes; B20 #3356). Empty (the default) for a world
/// without joining kinds: then no change is checked.
#[derive(Clone, Debug, Default)]
pub struct Structure {
    roles: BTreeMap<String, Role>,
    /// The joining kinds' plain names, by their number ([`Role`]'s `kind`).
    names: Vec<String>,
    /// Each assembly kind's plan, by plain name.
    plans: BTreeMap<String, Plan>,
    /// Each standing kind's join points that name a brace: point name → (the brace, the point's height, mm).
    braces: BTreeMap<String, BTreeMap<String, (String, i64)>>,
    joints: BTreeSet<String>,
    /// (a kind, a kind its joining links name): parts of the first are held up by parts of the second.
    on: BTreeMap<(u16, u16), BTreeSet<String>>,
    /// Each joining kind's connectors: (its connector's kind, the kind it mates), by plain kind name.
    connectors: BTreeMap<String, BTreeSet<(String, String)>>,
    /// The kinds a standing part admits among its children, by plain name: its crews (B19's holders, 0.135 A2).
    crews: BTreeSet<String>,
    checks: std::sync::Arc<AtomicU64>,
}

/// One assembly as the rule sees it: its parts and their places, the joints between them, and the activities on its
/// parts.
#[derive(Clone, Debug, Default)]
struct Assembly {
    gone: bool,
    parts: BTreeMap<Id, (Role, Option<u64>)>,
    /// link → (a part, the part it is joined down to): a beam and a frame, a cloth and a rail, a sheet and a joist
    joints: BTreeMap<Id, (Id, Id)>,
    /// activity → (the part it holds, started, membership links)
    acts: BTreeMap<Id, (Id, bool, BTreeSet<Id>)>,
    /// activity → the holders its kept hold stands for ([`F_KEPT`]).
    kept: BTreeMap<Id, u64>,
}

fn uint(v: Option<&Value>) -> Option<u64> {
    match v {
        Some(Value::Uint(n)) => Some(*n),
        _ => None,
    }
}

impl Structure {
    /// Reads a world's entries (`souls-entry/1`, by name, as a running world's rules carry them: B20, #3356): each
    /// turned into its kind (K3's `entry_to_kind`, its forms and timed fields left out, as `worldd` loads them for its
    /// forms) and read with the entries as [`Structure::new`] reads them. Entries with no joining kind give the empty
    /// rule.
    pub fn from_entries(entries: &replica::rules::json::Value) -> Structure {
        use replica::rules::json::Value as J;
        let texts: Vec<(String, String)> = entries
            .obj()
            .unwrap_or(&[])
            .iter()
            .filter_map(|(name, entry)| {
                let mut e = entry.clone();
                if let J::Obj(o) = &mut e {
                    o.retain(|(k, _)| k != "forms" && k != "roles");
                    if let Some((_, J::Obj(state))) = o.iter_mut().find(|(k, _)| k == "state") {
                        state.retain(|(_, f)| {
                            !matches!(f.get("type").and_then(J::str), Some("timed" | "schedule"))
                        });
                    }
                }
                let text = replica::kinds::entry::entry_to_kind(&e.to_json()).ok()?;
                Some((name.clone(), text))
            })
            .collect();
        let sources: Vec<(&str, &str)> = texts
            .iter()
            .map(|(n, t)| (n.as_str(), t.as_str()))
            .collect();
        let mut kinds = Kinds::default();
        kinds.load(&sources);
        Structure::new(&kinds, entries)
    }

    /// The kinds the rule read, by name: its plans, its standing parts and its bearing parts (a running world prints
    /// them as it starts, B20 #3356).
    pub fn kinds(&self) -> (Vec<&str>, Vec<&str>, Vec<&str>) {
        let of = |standing: bool| {
            self.roles
                .iter()
                .filter(|(_, r)| matches!(r.how, How::Standing { .. }) == standing)
                .map(|(n, _)| n.as_str())
                .collect()
        };
        (
            self.plans.keys().map(String::as_str).collect(),
            of(true),
            of(false),
        )
    }

    /// Reads `kinds`, with `entries` (the world's entries, `souls-entry/1`, that they were made from; any keys) for what
    /// the kinds do not carry: each join point's `brace`, each standing kind's `brace_levels` and each plan's `joins`.
    pub fn new(kinds: &Kinds, entries: &replica::rules::json::Value) -> Structure {
        use replica::rules::json::Value as J;
        let entry: BTreeMap<&str, &J> = entries
            .obj()
            .unwrap_or(&[])
            .iter()
            .filter_map(|(_, e)| Some((e.get("kind")?.str()?, e)))
            .collect();
        let whole = |v: Option<&J>| match v {
            Some(J::Int(n)) => i64::try_from(*n).ok(),
            _ => None,
        };
        let defs: Vec<_> = kinds
            .admits()
            .into_keys()
            .filter_map(|n| kinds.get(&n))
            .collect();
        let crew = |name: &str| {
            kinds.get(name).and_then(|k| {
                k.state
                    .values()
                    .find(|f| f.name.as_str() == "hold_crew")
                    .and_then(|f| uint(Some(&f.default)))
            })
        };
        let mut s = Structure::default();
        for k in defs.iter().filter(|k| k.joins()) {
            let set = k
                .points
                .values()
                .filter_map(|p| p.connector.as_ref())
                .map(|c| (c.kind.as_str().to_owned(), c.mates.as_str().to_owned()))
                .collect();
            s.connectors.insert(plain(k.name.as_str()).to_owned(), set);
        }
        // Every joining kind has a number: its plain name's place in their order.
        let names: BTreeSet<&str> = defs
            .iter()
            .filter(|k| k.joins())
            .map(|k| plain(k.name.as_str()))
            .collect();
        let number = |name: &str| names.iter().position(|n| *n == name).map(|i| i as u16);
        s.names = names.iter().map(|n| (*n).to_owned()).collect();
        // A kind that declares a link to a kind that joins is held up by parts of that kind. `below`: each such kind's
        // number, the kinds its links name, the most any of them allows and its hold crew.
        let mut below: BTreeMap<u16, (BTreeSet<u16>, usize, u64)> = BTreeMap::new();
        for k in defs.iter().filter(|k| k.joins()) {
            let Some(me) = number(plain(k.name.as_str())) else {
                continue;
            };
            for l in k.links.values() {
                let Some(other) = number(l.from.as_str()) else {
                    continue;
                };
                // A link's type in the tree is a name: the declaring kind's namespace and the link's own name.
                let ns = plain(k.name.as_str()).split(':').next().unwrap_or("");
                let ty = format!("{ns}:{}", l.name.as_str());
                s.joints.insert(ty.clone());
                s.on.entry((me, other)).or_default().insert(ty);
                let e = below
                    .entry(me)
                    .or_insert_with(|| (BTreeSet::new(), 0, crew(k.name.as_str()).unwrap_or(1)));
                e.0.insert(other);
                e.1 = e.1.max(l.most.unwrap_or(2) as usize);
            }
        }
        // A kind a link names that declares no joining link itself stands: tier 0. Each other kind's tier is one more
        // than the deepest it names, found in rounds; a ring of kinds never gets one.
        let mut tiers: BTreeMap<u16, u16> = BTreeMap::new();
        for k in defs.iter().filter(|k| k.joins()) {
            let name = plain(k.name.as_str());
            let Some(me) = number(name).filter(|me| !below.contains_key(me)) else {
                continue;
            };
            if !s.on.keys().any(|(_, o)| *o == me) {
                continue;
            }
            tiers.insert(me, 0);
            // Its braces and the levels each needs, from its entry: each join point that names a brace, at its height.
            let e = entry.get(name);
            let levels = whole(e.and_then(|e| e.get("state")?.get("brace_levels")?.get("default")))
                .and_then(|n| usize::try_from(n).ok())
                .unwrap_or(1);
            let braces: BTreeMap<String, (String, i64)> = e
                .and_then(|e| e.get("points")?.obj())
                .unwrap_or(&[])
                .iter()
                .filter_map(|(point, p)| {
                    let brace = p.get("brace")?.str()?.to_owned();
                    let y = whole(p.get("at_mm")?.arr()?.get(1))?;
                    Some((point.clone(), (brace, y)))
                })
                .collect();
            if !braces.is_empty() {
                s.braces.insert(name.to_owned(), braces);
            }
            s.roles.insert(
                name.to_owned(),
                Role {
                    kind: me,
                    crew: crew(k.name.as_str()).unwrap_or(1),
                    how: How::Standing { levels },
                },
            );
        }
        loop {
            let found: Vec<(u16, u16)> = below
                .iter()
                .filter(|(me, _)| !tiers.contains_key(*me))
                .filter_map(|(me, (under, ..))| {
                    let mut top = 0;
                    for o in under {
                        top = top.max(*tiers.get(o)?);
                    }
                    Some((*me, (top + 1).min(NO_TIER - 1)))
                })
                .collect();
            if found.is_empty() {
                break;
            }
            tiers.extend(found);
        }
        for (me, (_, ends, hold)) in &below {
            let Some(name) = names.iter().nth(*me as usize) else {
                continue;
            };
            s.roles.insert(
                (*name).to_owned(),
                Role {
                    kind: *me,
                    crew: *hold,
                    how: How::Borne {
                        ends: *ends,
                        tier: tiers.get(me).copied().unwrap_or(NO_TIER),
                    },
                },
            );
        }
        // A standing part's crew: a kind its entry names among its children (a frame admits the crew that holds it).
        for k in &defs {
            if s.stands(k.name.as_str()) {
                s.crews.extend(
                    k.admits
                        .children
                        .iter()
                        .filter(|c| c.contains(':'))
                        .cloned(),
                );
            }
        }
        // An assembly: a plan, a kind whose places admit a standing kind and a bearing one (a stand that holds frames
        // is not one; a resting kind alone does not make one). Its places' joins from its entry, by place name.
        let of = |bearing: bool| -> BTreeSet<&str> {
            s.roles
                .iter()
                .filter(|(_, r)| match r.how {
                    How::Standing { .. } => !bearing,
                    How::Borne { tier, .. } => bearing && tier == 1,
                })
                .map(|(n, _)| plain(n))
                .collect()
        };
        let (standing, bearing) = (of(false), of(true));
        let admits = |k: &&replica::kinds::KindDef, set: &BTreeSet<&str>| {
            k.slots
                .values()
                .any(|sl| sl.admits.iter().any(|a| set.contains(a.as_str())))
        };
        let mut plans = BTreeMap::new();
        for k in &defs {
            if !admits(k, &standing) || !admits(k, &bearing) {
                continue;
            }
            let name = plain(k.name.as_str());
            let number_of = |place: &str| {
                k.slots
                    .iter()
                    .find(|(_, sl)| sl.name.as_ref().is_some_and(|n| n.as_str() == place))
                    .map(|(n, _)| *n)
            };
            let listed = entry.get(name).and_then(|e| e.get("slots"));
            let places = k
                .slots
                .iter()
                .map(|(n, sl)| {
                    let kinds = sl
                        .admits
                        .iter()
                        .map(|a| plain(a.as_str()).to_owned())
                        .filter(|a| s.roles.contains_key(a))
                        .collect();
                    let own = sl.name.as_ref().map(|n| n.as_str());
                    let joins = own
                        .and_then(|own| listed?.get(own)?.get("joins")?.arr())
                        .unwrap_or(&[])
                        .iter()
                        .filter_map(|j| {
                            let point = |key: &str| j.get(key).and_then(J::str).map(str::to_owned);
                            Some(Join {
                                to: number_of(j.get("to")?.str()?)?,
                                own: point("own"),
                                its: point("its"),
                            })
                        })
                        .collect();
                    (*n, Place { kinds, joins })
                })
                .collect();
            plans.insert(name.to_owned(), Plan { places });
        }
        s.plans = plans;
        s
    }

    /// A definition may add an assembly, but not withdraw or redirect a place or
    /// its supports while that plan is still defined. Internal kind numbers can change.
    pub fn preserves(&self, old: &Self, name: &str) -> bool {
        let Some(plan) = old.plans.get(name) else {
            return true;
        };
        let Some(next) = self.plans.get(name) else {
            return false;
        };
        let supports = |s: &Self, k: &str| s.roles.get(k).map(|r| (r.crew, r.how));
        plan == next
            && plan
                .places
                .values()
                .flat_map(|p| &p.kinds)
                .all(|k| supports(self, k) == supports(old, k))
    }

    /// Making a kind a joining part can activate existing plans, including
    /// parts in unnamed slots that were ordinary things before this edit.
    pub fn activated(&self, old: &Self, tree: &Tree) -> R<()> {
        if self.plans.is_empty() || (self.plans == old.plans && self.roles == old.roles) {
            return Ok(());
        }
        let mut stack = vec![tree.root()];
        while let Some(h) = stack.pop() {
            stack.extend(tree.children(h).unwrap_or_default());
            if let Some(n) = tree.node(h)
                && let Some(plan) = self.plans.get(plain(n.kind().as_str()))
            {
                self.read(tree, n.id())
                    .verdict(self, plan, &BTreeSet::new())?;
            }
        }
        Ok(())
    }

    pub fn has_parts(&self) -> bool {
        !self.roles.is_empty()
    }

    /// Assembly checks run since the structure was made.
    pub fn checks(&self) -> u64 {
        self.checks.load(Relaxed)
    }

    fn kind_of(&self, tree: &Tree, id: Id, made: &BTreeMap<Id, (Id, String)>) -> Option<String> {
        if let Some((_, k)) = made.get(&id) {
            return Some(plain(k).to_owned());
        }
        tree.handle(id)
            .and_then(|h| tree.node(h))
            .map(|n| plain(n.kind().as_str()).to_owned())
    }

    fn parent_of(tree: &Tree, id: Id, made: &BTreeMap<Id, (Id, String)>) -> Option<Id> {
        if let Some((p, _)) = made.get(&id) {
            return Some(*p);
        }
        tree.handle(id)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.parent())
    }

    /// The assembly `id` is in or is, looking at most [`UP_MOST`] steps up.
    fn assembly_of(&self, tree: &Tree, id: Id, made: &BTreeMap<Id, (Id, String)>) -> Option<Id> {
        let mut at = id;
        for _ in 0..=UP_MOST {
            if self.plans.contains_key(&self.kind_of(tree, at, made)?) {
                return Some(at);
            }
            at = Self::parent_of(tree, at, made)?;
        }
        None
    }

    /// Checks the changes of `effects`, as if applied to `tree`, against the rule: the first part of a touched
    /// assembly left unsupported is refused (see the module's notes). A part touching no assembly is not checked.
    pub fn check(&self, tree: &Tree, effects: &[Effect]) -> R<()> {
        if self.plans.is_empty() {
            return Ok(());
        }
        // Where each node created or moved by the part ends up, and its kind. A transfer's leave inside the zone (B19:
        // a part handed to a slot or to a carry) is read as the change of parent it makes, from where the node is
        // when it leaves.
        let mut made: BTreeMap<Id, (Id, String)> = BTreeMap::new();
        let mut changes: Vec<Change> = Vec::new();
        let mut geometry = BTreeSet::new();
        for e in effects {
            match &e.body {
                Body::Changes(cs) => {
                    for c in cs {
                        if matches!(e.envelope.actor, Actor::Creator(_))
                            && let Change::Set {
                                node, field, to, ..
                            } = &c.change
                            && matches!(*field, 12 | replica::kinds::solid::F_HELD_BOX)
                            && tree
                                .handle(*node)
                                .and_then(|h| tree.node(h))
                                .is_some_and(|n| n.fields().get(field) != Some(to))
                        {
                            geometry.insert(*node);
                        }
                        // #8380: a rows write carries only the rows that differ, so it always changes its field.
                        if matches!(e.envelope.actor, Actor::Creator(_))
                            && let Change::Rows { node, field, .. } = &c.change
                            && matches!(*field, 12 | replica::kinds::solid::F_HELD_BOX)
                            && tree.handle(*node).is_some()
                        {
                            geometry.insert(*node);
                        }
                        if let Change::Create {
                            node, kind, pose, ..
                        } = &c.change
                        {
                            made.insert(*node, (pose.frame.node, kind.as_str().to_owned()));
                        }
                        changes.push(c.change.clone());
                    }
                }
                Body::Transfer(TransferRec::Leave { node, pose, .. }) => {
                    let (Some(from), Some(kind)) = (
                        Self::parent_of(tree, *node, &made),
                        self.kind_of(tree, *node, &made),
                    ) else {
                        continue;
                    };
                    let slot = tree
                        .handle(*node)
                        .and_then(|h| tree.node(h))
                        .and_then(|n| n.slot());
                    made.insert(*node, (pose.frame.node, kind));
                    changes.push(Change::Reparent {
                        node: *node,
                        from: Frame { node: from, slot },
                        pose: *pose,
                    });
                }
                _ => {}
            }
        }
        self.stood_on(tree, &changes)?;
        let mut assemblies = BTreeSet::new();
        let mut touched = BTreeSet::new();
        for c in &changes {
            let named: Vec<Id> = match c {
                Change::Create { node, .. }
                | Change::Remove { node }
                | Change::Set { node, .. }
                | Change::Rows { node, .. } => {
                    vec![*node]
                }
                Change::Reparent { node, from, pose } => vec![*node, from.node, pose.frame.node],
                Change::Link { ends, .. } => ends.to_vec(),
                Change::Unlink { link } => {
                    tree.link(*link).map_or(vec![], |(_, e, _, _)| e.to_vec())
                }
                _ => vec![],
            };
            for id in named {
                touched.insert(id);
                touched.extend(Self::parent_of(tree, id, &made));
                assemblies.extend(self.assembly_of(tree, id, &made));
            }
        }
        for at in assemblies {
            self.checks.fetch_add(1, Relaxed);
            let mut a = self.read(tree, at);
            // Judge the existing supporting crew before laying this batch over it. Removing memberships
            // in the same creator edit cannot permit changing the geometry beneath those holders.
            if let Some(part) = geometry.iter().find(|part| a.holders(**part) > 0) {
                return Err(Refusal {
                    name: replica::edit::IN_USE,
                    detail: format!(
                        "{} is held by its crew; leave its geometry unchanged until released",
                        a.name(self, *part)
                    ),
                });
            }
            for c in &changes {
                self.lay(tree, &mut a, at, c);
            }
            let plan = self
                .kind_of(tree, at, &made)
                .and_then(|k| self.plans.get(&k));
            if let (false, Some(plan)) = (a.gone, plan) {
                a.verdict(self, plan, &touched)?;
            }
        }
        Ok(())
    }

    /// `part.stood-on` when `changes` take a part out of its assembly, or remove it from it, with something on it (see the
    /// module's notes).
    fn stood_on(&self, tree: &Tree, changes: &[Change]) -> R<()> {
        let leaving: BTreeSet<Id> = changes
            .iter()
            .filter_map(|c| match c {
                Change::Reparent { node, .. } | Change::Remove { node } => Some(*node),
                _ => None,
            })
            .collect();
        let node = |id: Id| tree.handle(id).and_then(|h| tree.node(h));
        for c in changes {
            let (part, from) = match c {
                Change::Reparent { node, from, pose } if from.node != pose.frame.node => {
                    (*node, from.node)
                }
                Change::Remove { node: gone } => match node(*gone).and_then(|n| n.parent()) {
                    Some(p) => (*gone, p),
                    None => continue,
                },
                _ => continue,
            };
            let in_assembly = node(from).is_some_and(|n| self.is_assembly(n.kind().as_str()));
            let is_part = node(part).is_some_and(|n| self.is_part(n.kind().as_str()));
            if !in_assembly || !is_part {
                continue;
            }
            if let Some(on) = Self::on_it(tree, part, &leaving) {
                return Err(Refusal {
                    name: "part.stood-on",
                    detail: format!(
                        "{} is on {}; next: ask again once nothing is on it",
                        named(tree, &BTreeSet::from([on])),
                        show(part)
                    ),
                });
            }
        }
        Ok(())
    }

    /// The first thing on part `part` that is not in `leaving`: a child that is no crew holding it, or a child of a
    /// floor it holds that is not the floor's own room, window or place.
    fn on_it(tree: &Tree, part: Id, leaving: &BTreeSet<Id>) -> Option<Id> {
        use crate::ground::scene::{DOORWAY, FLOOR, PLACE, ROOM, WINDOW};
        let kids = |id: Id| -> Vec<(Id, String)> {
            tree.handle(id)
                .and_then(|h| tree.children(h))
                .unwrap_or(&[])
                .iter()
                .filter_map(|c| tree.node(*c))
                .map(|n| (n.id(), plain(n.kind().as_str()).to_owned()))
                .filter(|(id, _)| !leaving.contains(id))
                .collect()
        };
        for (child, kind) in kids(part) {
            if kind == FLOOR {
                let own = [ROOM, WINDOW, PLACE, DOORWAY];
                if let Some((on, _)) = kids(child)
                    .into_iter()
                    .find(|(_, k)| !own.contains(&k.as_str()))
                {
                    return Some(on);
                }
            } else if Self::act(tree, child).is_none() {
                return Some(child);
            }
        }
        None
    }

    /// An assembly as the tree holds it now (empty when it is not there yet).
    fn read(&self, tree: &Tree, at: Id) -> Assembly {
        let mut b = Assembly::default();
        let Some(h) = tree.handle(at) else {
            return b;
        };
        for c in tree.children(h).unwrap_or(&[]).to_vec() {
            let Some(n) = tree.node(c) else { continue };
            if let Some(role) = self.roles.get(plain(n.kind().as_str())) {
                b.parts.insert(n.id(), (*role, n.slot()));
            }
        }
        let parts: Vec<Id> = b.parts.keys().copied().collect();
        for p in parts {
            self.read_links(tree, &mut b, p);
            let Some(h) = tree.handle(p) else { continue };
            for a in tree.children(h).unwrap_or(&[]).to_vec() {
                let Some(n) = tree.node(a) else { continue };
                if let Some((started, members)) = Self::act(tree, n.id()) {
                    b.acts.insert(n.id(), (p, started, members));
                    b.kept
                        .insert(n.id(), uint(n.fields().get(&F_KEPT)).unwrap_or(0));
                }
            }
        }
        b
    }

    /// Whether `node` is an activity as the tree holds it: started, and its membership links.
    fn act(tree: &Tree, node: Id) -> Option<(bool, BTreeSet<Id>)> {
        let n = tree.handle(node).and_then(|h| tree.node(h))?;
        let state = uint(n.fields().get(&F_STATE))?;
        let members = tree
            .links_of(tree.handle(node)?)
            .unwrap_or(&[])
            .iter()
            .filter(|e| tree.ty(e).as_str() == MEMBER)
            .map(|e| e.link)
            .collect();
        Some((state == STARTED, members))
    }

    /// Whether `kind` (a plain or full name) stands: others join to it, and it is held until it is braced.
    pub fn stands(&self, kind: &str) -> bool {
        self.roles
            .get(plain(kind))
            .is_some_and(|r| matches!(r.how, How::Standing { .. }))
    }

    /// Whether `kind` (a plain or full name) is a part the rule reads: one that stands, bears or rests.
    pub fn is_part(&self, kind: &str) -> bool {
        self.roles.contains_key(plain(kind))
    }

    /// Whether `kind` (a plain or full name) rests on parts that are themselves borne (tier 2 or deeper: a cloth on
    /// rails, a joist on beams, a sheet on joists): what a part of it joins in an assembly are not its standing parts.
    /// Which parts they are: [`Structure::rests_on`].
    pub fn rests(&self, kind: &str) -> bool {
        self.tier(kind).is_some_and(|t| t >= 2)
    }

    /// Whether `kind` (a plain or full name) bears: it joins standing parts (tier 1) and others may rest on it.
    pub fn bears(&self, kind: &str) -> bool {
        self.tier(kind) == Some(1)
    }

    /// How deep `kind` (a plain or full name) sits above a standing part: 0 a standing kind, 1 one that joins
    /// standing kinds, and one more for each kind between. None for a kind the rule does not read, or one in a ring
    /// of kinds that name each other.
    pub fn tier(&self, kind: &str) -> Option<u16> {
        match self.roles.get(plain(kind))?.how {
            How::Standing { .. } => Some(0),
            How::Borne { tier: NO_TIER, .. } => None,
            How::Borne { tier, .. } => Some(tier),
        }
    }

    /// Whether a part of `kind` is held up by parts of `under` (plain or full names): `kind` declares a joining link
    /// that names `under`. A beam rests on a frame, a joist on a beam, a sheet on a joist; a sheet on a beam does
    /// not, so a joint between those two holds nothing up.
    pub fn rests_on(&self, kind: &str, under: &str) -> bool {
        match (self.roles.get(plain(kind)), self.roles.get(plain(under))) {
            (Some(a), Some(b)) => self.on.contains_key(&(a.kind, b.kind)),
            _ => false,
        }
    }

    /// What each empty place of assembly `at` waits on, as [`F_WAITS`] holds it (#5374, E201): for the first kind its
    /// place admits that the rule reads, a part of it put there with the joints its plan lists between that place and
    /// a filled one ([`Structure::plan_joins`]), judged by this rule as a seating is. A standing kind waits on nothing
    /// (its crew holds it). A part that would not be held up waits on the empty places among those its place's own
    /// joins name; one that would not be held up and waits on no empty place is left out (not stated). Every part in an
    /// assembly is held up, so this changes only when its places do. None when `at` is no assembly in `tree`.
    pub fn waits(&self, tree: &Tree, at: Id) -> Option<BTreeMap<u64, Vec<u64>>> {
        let th = tree.handle(at)?;
        let plan = self.plans.get(plain(tree.node(th)?.kind().as_str()))?;
        let filled: BTreeSet<u64> = tree
            .children(th)
            .unwrap_or(&[])
            .iter()
            .filter_map(|h| tree.node(*h)?.slot())
            .collect();
        let base = self.read(tree, at);
        let part_at: BTreeMap<u64, Id> = base
            .parts
            .iter()
            .filter_map(|(id, (_, place))| Some(((*place)?, *id)))
            .collect();
        // The would-be part and its joints: ids no writer mints (the top counters of the zero scope).
        let unminted = |k: u64| Id::new(replica::ids::Scope([0; 16]), (1 << 53) - 1 - k);
        let mut out = BTreeMap::new();
        for (&place, p) in plan.places.iter().filter(|(n, _)| !filled.contains(*n)) {
            let Some(role) = p.kinds.iter().find_map(|k| self.roles.get(k).copied()) else {
                continue;
            };
            if let How::Standing { .. } = role.how {
                out.insert(place, Vec::new());
                continue;
            }
            // No would-be id: not stated, never a silent "waits on nothing".
            let Some(part) = unminted(0) else { continue };
            let mut a = base.clone();
            a.parts.insert(part, (role, Some(place)));
            let others = plan.joined(place);
            for (i, other) in others.iter().filter_map(|o| part_at.get(o)).enumerate() {
                if let (Some(pair), Some(link)) =
                    (a.joint(self, part, *other, None), unminted(1 + i as u64))
                {
                    a.joints.insert(link, pair);
                }
            }
            if a.held_up(self, plan).0.contains(&part) {
                out.insert(place, Vec::new());
                continue;
            }
            let wait: BTreeSet<u64> = p
                .joins
                .iter()
                .map(|j| j.to)
                .filter(|n| !filled.contains(n))
                .collect();
            if !wait.is_empty() {
                out.insert(place, wait.into_iter().collect());
            }
        }
        Some(out)
    }

    /// What keeps each filled place of assembly `at` filled, as [`F_KEEPS`] holds it (#5453): for each filled place, the
    /// other filled places whose parts are held up now and would no longer be if its part left, its joints undone and
    /// any hold on it gone with it, judged by this rule as a take-out is. So a part that rests on it keeps it, and so
    /// does a standing part it braces that nobody holds. Bodies are not in it: what stands on a part is read live
    /// (`part.stood-on`). One reading of what is held up for each filled place; it changes only when the assembly's
    /// places or holds do. A place two parts share is kept by the other's place, its own. None when `at` is no
    /// assembly in `tree`.
    pub fn keeps(&self, tree: &Tree, at: Id) -> Option<BTreeMap<u64, Vec<u64>>> {
        let th = tree.handle(at)?;
        let plan = self.plans.get(plain(tree.node(th)?.kind().as_str()))?;
        let base = self.read(tree, at);
        let (up, _) = base.held_up(self, plan);
        let mut out: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
        for (part, (_, place)) in &base.parts {
            let Some(place) = place else { continue };
            let mut a = base.clone();
            a.drop_part(*part);
            let (after, _) = a.held_up(self, plan);
            let kept = a
                .parts
                .iter()
                .filter(|(id, _)| up.contains(*id) && !after.contains(*id))
                .filter_map(|(_, (_, p))| *p);
            out.entry(*place).or_default().extend(kept);
        }
        Some(
            out.into_iter()
                .map(|(k, v)| (k, v.into_iter().collect()))
                .collect(),
        )
    }

    /// [`F_KEEPS`] as a field's value: each filled place's number to the list of numbers.
    pub fn keeps_value(keeps: &BTreeMap<u64, Vec<u64>>) -> Value {
        Self::waits_value(keeps)
    }

    /// [`F_WAITS`] as a field's value: each slot's number to the list of numbers.
    pub fn waits_value(waits: &BTreeMap<u64, Vec<u64>>) -> Value {
        Value::Map(
            waits
                .iter()
                .map(|(k, v)| {
                    (
                        *k,
                        Value::Array(v.iter().map(|n| Value::Uint(*n)).collect()),
                    )
                })
                .collect(),
        )
    }

    /// Whether `kind` (a plain or full name) is a crew: a kind a standing part admits as its holders.
    pub fn is_crew(&self, kind: &str) -> bool {
        self.crews.contains(plain(kind))
    }

    /// Whether `kind` (a plain or full name) is an assembly's: a plan, whose places take standing and bearing parts.
    pub fn is_assembly(&self, kind: &str) -> bool {
        self.plans.contains_key(plain(kind))
    }

    /// [`Structure::is_assembly`], by its old name (until E209).
    pub fn is_bay(&self, kind: &str) -> bool {
        self.is_assembly(kind)
    }

    /// The places plan `kind` (a plain or full name) lists a join with its place `place`, whichever of the two lists
    /// it: the place's own list first, in its order (E209: the joints a put there makes; E504). Empty for a place or
    /// kind the rule reads no plan of.
    pub fn plan_joins(&self, kind: &str, place: u64) -> Vec<u64> {
        self.plans
            .get(plain(kind))
            .map_or_else(Vec::new, |p| p.joined(place))
    }

    /// The filled places of assembly `at` whose standing parts are braced now, as `tree` has it: they stand with no
    /// holder (E101.3's `F_BRACED`). None when `at` is no assembly in `tree`.
    pub fn braced(&self, tree: &Tree, at: Id) -> Option<BTreeSet<u64>> {
        let node = tree.node(tree.handle(at)?)?;
        let plan = self.plans.get(plain(node.kind().as_str()))?;
        let a = self.read(tree, at);
        Some(
            a.parts
                .iter()
                .filter(|(id, (r, _))| {
                    matches!(r.how, How::Standing { .. }) && a.is_braced(self, plan, **id)
                })
                .filter_map(|(_, (_, place))| *place)
                .collect(),
        )
    }

    /// An explicitly named joint must be declared for this pair.
    pub fn declares(&self, a: &str, b: &str, ty: &str) -> bool {
        let (Some(a), Some(b)) = (self.roles.get(plain(a)), self.roles.get(plain(b))) else {
            return false;
        };
        [(a.kind, b.kind), (b.kind, a.kind)]
            .iter()
            .any(|p| self.on.get(p).is_some_and(|types| types.contains(ty)))
    }

    /// A type name can occur on other links. Only take apart an actual joint.
    pub fn joint_link(&self, tree: &Tree, link: Id) -> bool {
        let Some((ty, ends, ..)) = tree.link(link) else {
            return false;
        };
        let [Some(a), Some(b)] = ends.map(|id| tree.handle(id).and_then(|h| tree.node(h))) else {
            return false;
        };
        self.declares(a.kind().as_str(), b.kind().as_str(), ty.as_str())
    }

    /// Only a declaration linking this pair can supply its joint, in either placement order.
    pub fn joint_type(&self, a: &str, b: &str) -> Option<&str> {
        let a = self.roles.get(plain(a))?.kind;
        let b = self.roles.get(plain(b))?.kind;
        self.on
            .get(&(a, b))
            .or_else(|| self.on.get(&(b, a)))?
            .first()
            .map(String::as_str)
    }

    /// `connectors-do-not-mate` unless a connector of kind `a` mates one of kind `b` both ways (plain or full names):
    /// a part joins only where its kind and the other's have mating connectors.
    pub fn mates(&self, a: &str, b: &str) -> R<()> {
        let of = |k: &str| self.connectors.get(plain(k));
        let fits = match (of(a), of(b)) {
            (Some(ca), Some(cb)) => ca
                .iter()
                .any(|(ka, ma)| cb.iter().any(|(kb, mb)| ma == kb && mb == ka)),
            _ => false,
        };
        if fits {
            return Ok(());
        }
        Err(Refusal {
            name: "connectors-do-not-mate",
            detail: format!("{} has no connector that mates with {}", plain(a), plain(b)),
        })
    }

    /// Whether links of type `ty` (a full link type name) are joints: the rule reads them.
    pub fn joint(&self, ty: &str) -> bool {
        self.joints.contains(ty)
    }

    /// The joints at part `p` whose other end is a part of the assembly.
    fn read_links(&self, tree: &Tree, b: &mut Assembly, p: Id) {
        let Some(h) = tree.handle(p) else { return };
        for e in tree.links_of(h).unwrap_or(&[]) {
            if !self.joints.contains(tree.ty(e).as_str()) {
                continue;
            }
            if let Some(j) = b.joint(self, p, e.other, Some(tree.ty(e).as_str())) {
                b.joints.insert(e.link, j);
            }
        }
    }

    /// Lays one change over assembly `at`.
    fn lay(&self, tree: &Tree, b: &mut Assembly, at: Id, c: &Change) {
        match c {
            Change::Create {
                node,
                kind,
                pose,
                fields,
                ..
            } => {
                if *node == at {
                    b.gone = false;
                } else if pose.frame.node == at {
                    if let Some(role) = self.roles.get(plain(kind.as_str())) {
                        b.parts.insert(*node, (*role, pose.frame.slot));
                    }
                } else if b.parts.contains_key(&pose.frame.node)
                    && let Some(state) = uint(fields.get(&F_STATE))
                {
                    b.acts
                        .insert(*node, (pose.frame.node, state == STARTED, BTreeSet::new()));
                }
            }
            Change::Remove { node } => {
                if *node == at {
                    b.gone = true;
                }
                b.drop_part(*node);
                b.acts.remove(node);
            }
            Change::Reparent { node, from, pose } => {
                if from.node == at && pose.frame.node != at {
                    b.drop_part(*node);
                } else if pose.frame.node == at {
                    let kind = tree
                        .handle(*node)
                        .and_then(|h| tree.node(h))
                        .map(|n| plain(n.kind().as_str()).to_owned());
                    if let Some(role) = kind.and_then(|k| self.roles.get(&k).copied()) {
                        let fresh = !b.parts.contains_key(node);
                        b.parts.insert(*node, (role, pose.frame.slot));
                        if fresh {
                            self.read_links(tree, b, *node);
                        }
                    }
                } else if b.acts.get(node).is_some_and(|a| a.0 == from.node) {
                    // An activity that held a part leaves it (B19: a hold becomes a carry again).
                    b.acts.remove(node);
                } else if b.parts.contains_key(&pose.frame.node)
                    && let Some(a) = Self::act(tree, *node)
                {
                    // An activity comes to a part (B19: a carry becomes a hold), with its members.
                    b.acts.insert(*node, (pose.frame.node, a.0, a.1));
                    let kept = tree
                        .handle(*node)
                        .and_then(|h| tree.node(h))
                        .and_then(|n| uint(n.fields().get(&F_KEPT)));
                    b.kept.insert(*node, kept.unwrap_or(0));
                }
            }
            Change::Set {
                node, field, to, ..
            } if *field == F_KEPT => {
                if b.acts.contains_key(node) {
                    b.kept.insert(*node, uint(Some(to)).unwrap_or(0));
                }
            }
            Change::Set {
                node, field, to, ..
            } if *field == F_STATE => {
                if let Some(a) = b.acts.get_mut(node) {
                    a.1 = uint(Some(to)) == Some(STARTED);
                }
            }
            Change::Link { link, ty, ends, .. } => {
                if self.joints.contains(ty.as_str()) {
                    if let Some(j) = b.joint(self, ends[0], ends[1], Some(ty.as_str())) {
                        b.joints.insert(*link, j);
                    }
                } else if ty.as_str() == MEMBER {
                    for end in ends {
                        if let Some(a) = b.acts.get_mut(end) {
                            a.2.insert(*link);
                        }
                    }
                }
            }
            Change::Unlink { link } => {
                b.joints.remove(link);
                for a in b.acts.values_mut() {
                    a.2.remove(link);
                }
            }
            _ => {}
        }
    }
}

impl Assembly {
    /// `(a part, the part it is joined down to)` when `x` and `y` are parts of the assembly and the kind of one names the
    /// kind of the other (`on`: [`Structure::rests_on`]): a beam and a frame, a cloth and a rail, a sheet and a joist.
    fn joint(&self, s: &Structure, x: Id, y: Id, ty: Option<&str>) -> Option<(Id, Id)> {
        let kind = |id| self.parts.get(&id).map(|p| p.0.kind);
        let (a, b) = (kind(x)?, kind(y)?);
        let joins = |pair| {
            s.on.get(&pair)
                .is_some_and(|types| ty.is_none_or(|t| types.contains(t)))
        };
        if joins((a, b)) {
            Some((x, y))
        } else if joins((b, a)) {
            Some((y, x))
        } else {
            None
        }
    }

    fn drop_part(&mut self, id: Id) {
        if self.parts.remove(&id).is_some() {
            self.joints.retain(|_, (b, s)| *b != id && *s != id);
            self.acts.retain(|_, a| a.0 != id);
        }
    }

    fn holders(&self, part: Id) -> usize {
        self.acts
            .iter()
            .filter(|(_, a)| a.0 == part && a.1)
            .map(|(id, a)| a.2.len() + self.kept.get(id).copied().unwrap_or(0) as usize)
            .sum()
    }

    /// The parts a part is joined down to: a bearing part's standing parts, a resting part's parts under it.
    fn ends(&self, bearing: Id) -> BTreeSet<Id> {
        self.joints
            .values()
            .filter(|(b, _)| *b == bearing)
            .map(|(_, s)| *s)
            .collect()
    }

    /// A part named for a refusal: its kind's plain name and its id.
    fn name(&self, s: &Structure, id: Id) -> String {
        match self
            .parts
            .get(&id)
            .and_then(|p| s.names.get(p.0.kind as usize))
        {
            Some(kind) => format!("{kind} {}", show(id)),
            None => show(id),
        }
    }

    /// For standing part `u`: each brace its kind names, and the different heights it is joined at for it (see the
    /// module's notes): a joint to a part that is also joined to another standing part, at the join point the plan
    /// says it mates on `u`. Empty when its kind names no brace.
    fn bracing<'s>(
        &self,
        s: &'s Structure,
        plan: &Plan,
        u: Id,
    ) -> BTreeMap<&'s str, BTreeSet<i64>> {
        let Some((role, place)) = self.parts.get(&u) else {
            return BTreeMap::new();
        };
        let Some(points) = s
            .names
            .get(role.kind as usize)
            .and_then(|k| s.braces.get(k))
        else {
            return BTreeMap::new();
        };
        let mut out: BTreeMap<&str, BTreeSet<i64>> = points
            .values()
            .map(|(brace, _)| (brace.as_str(), BTreeSet::new()))
            .collect();
        let standing = |v: &Id| {
            self.parts
                .get(v)
                .is_some_and(|p| matches!(p.0.how, How::Standing { .. }))
        };
        for (w, _) in self.joints.values().filter(|(_, down)| *down == u) {
            if !self.ends(*w).iter().any(|v| *v != u && standing(v)) {
                continue;
            }
            let (Some(at), Some((_, Some(there)))) = (place, self.parts.get(w)) else {
                continue;
            };
            let Some((brace, y)) = plan.point(*at, *there).and_then(|p| points.get(p)) else {
                continue;
            };
            if let Some(heights) = out.get_mut(brace.as_str()) {
                heights.insert(*y);
            }
        }
        out
    }

    /// Whether standing part `u` is braced: every brace its kind names joined at its levels or more heights.
    fn is_braced(&self, s: &Structure, plan: &Plan, u: Id) -> bool {
        let Some((
            Role {
                how: How::Standing { levels },
                ..
            },
            _,
        )) = self.parts.get(&u)
        else {
            return false;
        };
        let b = self.bracing(s, plan, u);
        !b.is_empty() && b.values().all(|h| h.len() >= *levels)
    }

    /// A part left unsupported, refused (see the module's notes): of those, one the change named first (`named`, with
    /// its parent, so an activity stands for the part it holds).
    fn verdict(&self, s: &Structure, plan: &Plan, named: &BTreeSet<Id>) -> R<()> {
        let (held_up, standing_failed) = self.held_up(s, plan);
        let mut failed: Vec<(u8, Refusal)> = standing_failed
            .into_iter()
            .map(|(u, r)| (if named.contains(&u) { 1 } else { 3 }, r))
            .collect();
        for (tier, p, ends) in self.borne() {
            if held_up.contains(&p) {
                continue;
            }
            let joined = self.ends(p);
            let list: Vec<String> = joined.iter().map(|o| self.name(s, *o)).collect();
            let detail = if tier == 1 {
                let by = if joined.is_empty() {
                    "nothing".to_owned()
                } else {
                    format!(
                        "its joint{} to {}",
                        if joined.len() > 1 { "s" } else { "" },
                        list.join(" and ")
                    )
                };
                format!(
                    "{} would hang by {by}; it needs {ends} joined to parts that stand",
                    self.name(s, p)
                )
            } else {
                // A resting part (a cloth, a joist, a sheet) rests on as many parts as its link allows, each held up.
                let on = joined.iter().filter(|b| held_up.contains(*b)).count();
                let by = if list.is_empty() {
                    "nothing".to_owned()
                } else {
                    list.join(" and ")
                };
                format!(
                    "{} would rest on {by}, {on} held up; it needs {ends} joined to parts that are held up",
                    self.name(s, p)
                )
            };
            let refusal = Refusal {
                name: "support.none",
                detail,
            };
            failed.push((if named.contains(&p) { 0 } else { 2 }, refusal));
        }
        // The part the change named comes first, a borne part (the shallowest first) before a standing one; then the
        // rest, in id order.
        failed.sort_by_key(|(rank, _)| *rank);
        failed.into_iter().next().map_or(Ok(()), |(_, r)| Err(r))
    }

    /// The assembly's borne parts, the shallowest first: (tier, part, ends it needs).
    fn borne(&self) -> Vec<(u16, Id, usize)> {
        let mut borne: Vec<(u16, Id, usize)> = self
            .parts
            .iter()
            .filter_map(|(id, (role, _))| match role.how {
                How::Borne { ends, tier } => Some((tier, *id, ends)),
                How::Standing { .. } => None,
            })
            .collect();
        borne.sort();
        borne
    }

    /// The assembly's parts that are held up (see the module's notes), and each standing part that is not, with why.
    fn held_up(&self, s: &Structure, plan: &Plan) -> (BTreeSet<Id>, Vec<(Id, Refusal)>) {
        let mut up = BTreeSet::new();
        let mut failed: Vec<(Id, Refusal)> = Vec::new();
        for (u, (role, _)) in &self.parts {
            let How::Standing { levels } = role.how else {
                continue;
            };
            let (held, crew) = (self.holders(*u), role.crew);
            if held as u64 >= crew {
                up.insert(*u);
                continue;
            }
            let bracing = self.bracing(s, plan, *u);
            if !bracing.is_empty() && bracing.values().all(|h| h.len() >= levels) {
                up.insert(*u);
                continue;
            }
            let why = if bracing.is_empty() {
                "its kind names no brace, so it stands only while held".to_owned()
            } else {
                let each: Vec<String> = bracing
                    .iter()
                    .map(|(brace, h)| format!("{} on {brace}", h.len()))
                    .collect();
                let joined = match each.split_last() {
                    Some((last, [])) => last.clone(),
                    Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
                    None => String::new(),
                };
                format!(
                    "each brace needs {levels} level{}, it is joined at {joined}",
                    if levels == 1 { "" } else { "s" }
                )
            };
            let detail = if held > 0 {
                format!(
                    "{} would stand held by {held} of the {crew} it needs; {why}",
                    self.name(s, *u)
                )
            } else {
                format!("{} would stand held by nobody; {why}", self.name(s, *u))
            };
            let name = if held > 0 {
                "support.holders"
            } else {
                "support.none"
            };
            failed.push((*u, Refusal { name, detail }));
        }
        // Every other part, the shallowest first: held by its crew, or joined down to enough parts that are held up.
        // Parts are added until none is: one pass for kinds in tiers, and a ring of kinds starts from nothing.
        let borne: Vec<(u16, Id, u64, usize)> = self
            .borne()
            .into_iter()
            .map(|(tier, p, ends)| (tier, p, self.parts.get(&p).map_or(0, |r| r.0.crew), ends))
            .collect();
        let mut held_up = up;
        loop {
            let before = held_up.len();
            for (_, p, crew, ends) in &borne {
                if held_up.contains(p) {
                    continue;
                }
                let on = self
                    .ends(*p)
                    .iter()
                    .filter(|s| held_up.contains(*s))
                    .count();
                if self.holders(*p) as u64 >= *crew || on >= *ends {
                    held_up.insert(*p);
                }
            }
            if held_up.len() == before {
                break;
            }
        }
        (held_up, failed)
    }
}
