//! Hands, holding and tools (Engine v2 B4, #2739): a hand holds a thing, so that a thing taken or put is never in two
//! places or in none, and a held tool lengthens the hand. No code here names a kind or a move.
//!
//! - **A hand is a resource and a slot.** A family's manipulators that name a slot (`replica::bodies::Resource`) are
//!   its hands ([`hands`]). A thing held is a child of that hand's slot of the body (`v2/docs/world-model.md` rule
//!   2): a change of parent, never a link, so it moves with the hand and ends with the body.
//! - **Take and put are moves** (B2's `crate::moves`), steered to the hand they use ([`steer`]). Their contact instant
//!   does the transfer: T1's leave and arrive under one transfer id, written in one part, so that at every position
//!   of the log the thing has exactly one parent. A move cancelled before contact transfers nothing. A transfer is
//!   written for any parent and slot ([`transfer`]), not only a hand: E4's setting down uses the same one.
//! - **What a thing occupies.** Its kind says how many hands it takes, one or two (`replica::world_model::Kind::hands`,
//!   section 18). A two-handed thing is a child of one hand's slot, and the other hand counts as full while it is held
//!   ([`free_hands`]). A thing whose kind says neither is not taken (`thing-not-carried`).
//! - **Refusals by name.** A body with no hands asking to take: `take-needs-hands`, before any claim, so it never gets
//!   an imaginary grip (`docs/design/custom-bodies.md`). Not enough free hands: `hands-full`, also for a hand on a
//!   crew's load ([`on_load`]) and for a carrier whose grip takes more than it has free ([`free_for_grip`], #8800). A
//!   put of a thing the body
//!   does not hold: `not-held`. A put target filled at the check, or filled since (at contact): `slot-occupied`, and
//!   the thing stays in the hand. A thing a body sits in (a vehicle and its rider): `thing-occupied`, at the take and
//!   again at contact. A filled slot is asked of the one slot model ([`super::Slots::occupant`]): a seat a
//!   body holds is filled too. A thing gone by contact: `thing-missing`. A thing in another body's hand:
//!   `held-by-another`, naming the holder, at the take and again at contact, on every take into a hand
//!   ([`not_held_by_another`], the forms' too); only the holder's give moves it (#5275). A refusal at contact cancels
//!   the move.
//! - **A held tool's tip.** Reach is measured from the effector: the hand, or the named tip of the tool held in it
//!   (`crate::moves::Reach::tip`), so a body holding a pole presses what its bare hand cannot reach.
//! - **Before retiring.** A parent is lifetime, so a body that retires puts down what it holds first
//!   ([`Holding::put_down`]): each thing into a free slot in reach the caller names, in one part; with nowhere to put
//!   one, `retire-nowhere-to-put` and nothing changes. Retiring itself is one path, K10's `Life::retire`, which calls
//!   this first once the stacks meet; there is no second retire here.
//!
//! Not here: amounts (F4), handing to another Soul (E8), setting down where there is no slot (E4), things worn (E15),
//! carrying by two (B9: the load is a child of the carry activity's node, which nothing here prevents), throwing (N14),
//! and the route mask for a door that needs a free hand (N5).

use std::collections::{BTreeMap, BTreeSet};

use replica::activity::MEMBER;
use replica::bodies::{Class, Family, Want};
use replica::effects::{
    Actor, Body, Cause, Change, Effect, Envelope, Header, Part, Refusal, Rest, TransferRec,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Id, Minter};
use replica::moves::Move;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::time::Micros;
use replica::tree::{Rules, Tree};
use replica::world_model::{Audience, show};

use super::Slots;
use crate::activity::carry::grips::{F_GRIPS, Holds, RELEASED};
use crate::controller::Controller;
use crate::moves::{Fired, Instance, Moves, Reach};
use crate::timers::DueList;

type R<T> = Result<T, Refusal>;

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

/// A hand: a manipulator resource, and the body's slot that holds what it holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hand {
    pub resource: Name,
    pub slot: u64,
}

/// A family's hands, in its order: its manipulators that name a slot. A beak or a trunk with a slot is a hand too.
pub fn hands(family: &Family) -> Vec<Hand> {
    family
        .resources
        .iter()
        .filter(|r| r.class == Class::Manipulator)
        .filter_map(|r| {
            r.slot.map(|slot| Hand {
                resource: r.name.clone(),
                slot,
            })
        })
        .collect()
}

/// The thing in slot `slot` of node `parent`, if any.
pub fn in_slot(tree: &Tree, parent: Id, slot: u64) -> Option<Id> {
    let h = tree.handle(parent)?;
    tree.children(h)?
        .iter()
        .filter_map(|c| tree.node(*c))
        .find(|n| n.slot() == Some(slot))
        .map(|n| n.id())
}

/// The hands a thing of kind `kind` (full name) occupies when held: 1 or 2, or none when it is not held in a hand.
pub fn occupies(rules: &Rules, kind: &str) -> Option<u8> {
    rules.kinds.get(kind).and_then(|k| k.hands)
}

/// `body`'s hands that are free: their slot holds nothing, and no two-handed thing held in another hand counts them.
pub fn free_hands(tree: &Tree, rules: &Rules, body: Id, all: &[Hand]) -> Vec<Hand> {
    let mut free = Vec::new();
    let mut second = 0usize;
    for h in all {
        match in_slot(tree, body, h.slot) {
            None => free.push(h.clone()),
            Some(t) => {
                let kind = tree.handle(t).and_then(|x| tree.node(x));
                if kind.is_some_and(|n| occupies(rules, n.kind().as_str()) == Some(2)) {
                    second += 1;
                }
            }
        }
    }
    free.truncate(free.len().saturating_sub(second));
    free
}

/// What a body's hands are on when it carries with others (#8800): the crew, its load, and how many of the body's hands
/// its grip takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OnLoad {
    pub activity: Id,
    pub load: Id,
    pub hands: usize,
}

/// The crew's load `body` has its hands on, if any (#8800): it is in the slot of an activity the body is a member of,
/// or it stands held with that activity's node under it (a part raised, or set in and held), and the holds kept there
/// name the body. A load that is no body's child is in no hand's slot, so [`free_hands`] does not count it.
pub fn on_load(tree: &Tree, body: Id) -> Option<OnLoad> {
    tree.links_at(body)
        .iter()
        .filter(|e| tree.ty(e).as_str() == MEMBER)
        .find_map(|e| {
            let n = tree.handle(e.other).and_then(|h| tree.node(h))?;
            let holds = Holds::read(n.fields().get(&F_GRIPS)?)?;
            let on = holds.phase != RELEASED
                && (n.parent() == Some(holds.load)
                    || in_slot(tree, e.other, crate::activity::carry::SLOT) == Some(holds.load));
            on.then_some(OnLoad {
                activity: e.other,
                load: holds.load,
                hands: holds.of(body)?.needs(),
            })
        })
}

/// `hands-full` for a body whose hands are on a crew's load (#8800), with the way out.
fn hands_on_load(body: Id, on: OnLoad) -> Refusal {
    Refusal {
        name: "hands-full",
        detail: format!(
            "{} holds {} with its crew, which takes {} of its hands, and this needs more than it has left; next: \
             activity:leave {}, then ask again",
            show(body),
            show(on.load),
            on.hands,
            show(on.activity)
        ),
    }
}

/// Whether carrier `body`, whose hands are `all`, has the `need` hands free that its grip of `load` takes (#8800):
/// `hands-full` otherwise, naming the carrier, what it holds and the way out. Read from what its hands hold alone: a
/// thing worn is in no hand, and one held in the other hand leaves a grip of one hand free. Another crew's load is not
/// asked for: a body is in one started crew at a time (`body-in-activity`). A body of fewer hands than the grip takes is
/// asked for those it has. One whose hands are on `load` already is asked for nothing: an unseat or a lowering is how its
/// crew ends the hold, and how a kept leave does, so it is never refused for what a hand holds beside it.
pub fn free_for_grip(
    tree: &Tree,
    rules: &Rules,
    body: Id,
    all: &[Hand],
    need: usize,
    load: Id,
) -> R<()> {
    let need = need.min(all.len());
    let free = free_hands(tree, rules, body, all).len();
    if free >= need || on_load(tree, body).is_some_and(|on| on.load == load) {
        return Ok(());
    }
    let held: Vec<String> = all
        .iter()
        .filter_map(|h| in_slot(tree, body, h.slot))
        .map(show)
        .collect();
    // One hand short, any one of the things held is enough to put down.
    let down = held.join(if need - free == 1 { " or " } else { " and " });
    refuse(
        "hands-full",
        format!(
            "{} holds {}; its grip of {} takes {need} free, it has {free}; next: {} puts {down} down, then ask again",
            show(body),
            held.join(" and "),
            show(load),
            show(body),
        ),
    )
}

/// Refuses `hands-full` when `effects` would put into a hand of a body more than the hands it has beside those on a
/// crew's load (#8800). Asked where they are written, over `tree` as they find it: what a body asks while it carries is
/// refused as it is asked (the crew's own steps aside), but a take begun before the lift may be written after it.
pub fn still_off_load(c: &Controller, tree: &Tree, rules: &Rules, effects: &[Effect]) -> R<()> {
    let mut moved: Vec<(Id, Option<Frame>, Option<&str>)> = Vec::new();
    for e in effects {
        match &e.body {
            Body::Transfer(TransferRec::Leave { node, pose, .. }) => {
                moved.push((*node, Some(pose.frame), None));
            }
            Body::Changes(changes) => {
                moved.extend(changes.iter().filter_map(|c| match &c.change {
                    Change::Create {
                        node, kind, pose, ..
                    } => Some((*node, Some(pose.frame), Some(kind.as_str()))),
                    Change::Reparent { node, pose, .. } => Some((*node, Some(pose.frame), None)),
                    Change::Remove { node } => Some((*node, None, None)),
                    _ => None,
                }));
            }
            _ => {}
        }
    }
    for to in moved.iter().filter_map(|m| m.1) {
        let all = match (to.slot, c.claims(to.node)) {
            (Some(slot), Some(b)) => {
                let all = hands(b.family());
                if !all.iter().any(|h| h.slot == slot) {
                    continue;
                }
                all
            }
            _ => continue,
        };
        let Some(on) = on_load(tree, to.node) else {
            continue;
        };
        // What its hands hold once all of these are written, each thing by the hands it takes.
        let takes = |thing: Id, made: Option<&str>| {
            let hands = match made {
                Some(kind) => occupies(rules, kind),
                None => tree
                    .handle(thing)
                    .and_then(|h| tree.node(h))
                    .and_then(|n| occupies(rules, n.kind().as_str())),
            };
            usize::from(hands.unwrap_or(1).max(1))
        };
        let in_hand = |f: Frame| f.node == to.node && all.iter().any(|h| f.slot == Some(h.slot));
        let mut held: BTreeMap<Id, usize> = all
            .iter()
            .filter_map(|h| in_slot(tree, to.node, h.slot))
            .map(|t| (t, takes(t, None)))
            .collect();
        for (thing, at, made) in &moved {
            match at {
                Some(f) if in_hand(*f) => held.insert(*thing, takes(*thing, *made)),
                _ => held.remove(thing),
            };
        }
        if held.values().sum::<usize>() + on.hands > all.len() {
            return Err(hands_on_load(to.node, on));
        }
    }
    Ok(())
}

/// The body other than `body` whose hand `at` is (#5275): a thing there is that body's, and only its give
/// (`crate::activity::offer`) moves it into another hand.
pub fn holder_other_than(c: &Controller, at: Frame, body: Id) -> Option<Id> {
    let slot = at.slot?;
    let held = at.node != body
        && c.claims(at.node)
            .is_some_and(|b| hands(b.family()).iter().any(|h| h.slot == slot));
    held.then_some(at.node)
}

/// `held-by-another`, naming the holder, when `thing`, at `at`, is in the hand of a body other than `body` (#5275).
/// Every take into a hand asks it before anything changes, and again where it transfers.
pub fn not_held_by_another(c: &Controller, at: Option<Frame>, body: Id, thing: Id) -> R<()> {
    match at.and_then(|f| holder_other_than(c, f, body)) {
        Some(holder) => refuse(
            "held-by-another",
            format!(
                "{} is in {}'s hand; next: ask {} to give it",
                show(thing),
                show(holder),
                show(holder)
            ),
        ),
        None => Ok(()),
    }
}

/// `mv` steered to `hands`: its claims of any one manipulator name these hands, in order, and a hand left over is
/// added as a claim by name (a two-handed take holds both). Other claims are kept.
pub fn steer(mv: &Move, hands: &[Name]) -> Move {
    let mut left = hands.iter();
    let mut out = mv.clone();
    for w in &mut out.claims {
        if *w == Want::One(Class::Manipulator)
            && let Some(h) = left.next()
        {
            *w = Want::Named(h.clone());
        }
    }
    out.claims.extend(left.cloned().map(Want::Named));
    out
}

/// The pose a thing arrives at in `to`: the frame's origin, held by the slot, or standing on the parent with none.
fn arrival(to: Frame) -> Pose {
    Pose {
        frame: to,
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: match to.slot {
            Some(_) => Support::Slot,
            None => Support::Surface {
                surface: to.node,
                height: 0,
            },
        },
    }
}

/// One entry of a part: the node whose system writes it, the audience, and what it writes.
pub type Entry = (Id, Audience, Body);

/// The transfer of `thing` (whose audience is `audience`) into `to`, any parent and slot: T1's leave, written by the
/// thing's entry, and the arrive, written by the new parent's, under the one id `transfer`, inside this zone.
pub fn transfer(header: &Header, thing: Id, audience: Audience, to: Frame, id: Id) -> [Entry; 2] {
    transfer_at(header, thing, audience, arrival(to), id)
}

/// A transfer of `thing` to its own pose `pose` in the frame it names (#7748: a slot's free place, [`crate::ground::scene::slot_spot`]).
pub fn transfer_at(
    header: &Header,
    thing: Id,
    audience: Audience,
    pose: Pose,
    id: Id,
) -> [Entry; 2] {
    let to = pose.frame;
    [
        (
            thing,
            audience,
            Body::Transfer(TransferRec::Leave {
                transfer: id,
                node: thing,
                lineage: header.lineage,
                zone: header.zone,
                pose,
            }),
        ),
        (
            to.node,
            audience,
            Body::Transfer(TransferRec::Arrive {
                transfer: id,
                carried: Vec::new(),
            }),
        ),
    ]
}

/// The zone's writer for holding: each part it commits, in order, is the log.
pub struct Log {
    pub header: Header,
    pub rules: Rules,
    /// The zone's next sequence.
    pub next: u64,
    /// Every part committed, in order.
    pub parts: Vec<Vec<Effect>>,
}

impl Log {
    pub fn new(header: Header, rules: Rules, next: u64) -> Log {
        Log {
            header,
            rules,
            next,
            parts: Vec::new(),
        }
    }

    /// Commits `entries` at `at` as one part, all or none: T2's checks at commit (a slot that does not admit the thing
    /// is `child-not-admitted`).
    pub fn write(&mut self, tree: &mut Tree, at: Micros, entries: Vec<Entry>) -> R<()> {
        let effects: Vec<Effect> = entries
            .into_iter()
            .zip(self.next..)
            .map(|((node, audience, body), sequence)| Effect {
                envelope: Envelope {
                    sequence,
                    at,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience,
                    node,
                },
                body,
                events: None,
                rest: Rest::new(),
            })
            .collect();
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(self.header.hash().to_bytes())),
            (
                2,
                Value::Array(effects.iter().map(Effect::to_value).collect()),
            ),
        ])))
        .or_else(|e| refuse("encoding", e.to_string()))?;
        tree.commit(&self.header, &Part::read(&bytes)?, &self.rules)?;
        self.next += effects.len() as u64;
        self.parts.push(effects);
        Ok(())
    }
}

/// What the engine's holding works on: the tree and its writer, the seats (who holds each), the controller, the due
/// list, the minter, the moves in progress and the geometry.
pub struct Cx<'a, G: Reach> {
    pub tree: &'a mut Tree,
    pub log: &'a mut Log,
    pub slots: &'a Slots,
    pub c: &'a mut Controller,
    pub due: &'a mut DueList,
    pub mint: &'a mut Minter,
    pub moves: &'a mut Moves,
    pub geo: &'a G,
}

#[derive(Clone, Debug)]
struct Pending {
    thing: Id,
    /// The thing's kind when the take or put started, for its words should the thing be gone by contact (#8632).
    kind: Name,
    to: Frame,
    /// A take (into a hand), not a put: at contact it is refused when a body has sat in the thing since.
    take: bool,
}

/// The takes and puts in progress, by their move's instance: each transfers at its contact instant.
#[derive(Default)]
pub struct Holding {
    pending: BTreeMap<Instance, Pending>,
}

/// A kind as a person reads it (#8632): its name without its namespace and its revision, its underscores as spaces
/// (`ns:garden_bench@1220ab` reads `garden bench`). Empty for a kind with no name of its own.
pub fn kind_words(kind: &str) -> String {
    let plain = replica::world_model::plain(kind);
    plain.rsplit(':').next().unwrap_or(plain).replace('_', " ")
}

/// `thing-missing` (#8531, #8632): `thing` is not in the world, in words, with the way on. A thing gone has no row in
/// an agent's copy of the world, so its short id alone names nothing: it is named by its kind, the one name the world
/// still has for it, read off its node while the tree as of the tick's start holds it (a thing removed this tick) or
/// kept by the act from its start (`kind`). With neither (an id that never was), the short id stays, and the words
/// say so.
pub fn gone(thing: Id, kind: Option<&str>) -> Refusal {
    let named = kind.map(kind_words).filter(|k| !k.is_empty());
    let detail = match named {
        Some(k) => format!(
            "the {k} {} is not in the world (gone while the act ran); next: find one like it, then ask again",
            show(thing)
        ),
        None => format!(
            "{} is not in the world (gone since it was seen, or never was); next: find one like it, then ask again",
            show(thing)
        ),
    };
    Refusal {
        name: "thing-missing",
        detail,
    }
}

/// `thing`'s node, or `thing-missing` in [`gone`]'s words, by the kind `kept` from when it was there.
fn node_of(
    tree: &Tree,
    thing: Id,
    kept: Option<&Name>,
) -> R<(Name, Audience, Option<Id>, Option<u64>)> {
    let n = tree
        .handle(thing)
        .and_then(|h| tree.node(h))
        .ok_or_else(|| gone(thing, kept.map(Name::as_str)))?;
    Ok((n.kind().clone(), n.audience(), n.parent(), n.slot()))
}

/// Where `thing` is on the tree: its parent and slot.
fn frame_of(tree: &Tree, thing: Id) -> Option<Frame> {
    let n = tree.handle(thing).and_then(|h| tree.node(h))?;
    Some(Frame {
        node: n.parent()?,
        slot: n.slot(),
    })
}

fn family(c: &Controller, body: Id) -> R<Family> {
    c.claims(body)
        .map(|b| b.family().clone())
        .ok_or_else(|| Refusal {
            name: "body-unknown",
            detail: show(body),
        })
}

impl Holding {
    pub fn new() -> Holding {
        Holding::default()
    }

    /// Takes and puts in progress.
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Starts `mv`, steered to free hands, for `body` to take `thing` at `now`: at contact the thing becomes a child of
    /// the first of those hands' slots. Refused, with nothing changed: `take-needs-hands`, `thing-missing`,
    /// `thing-not-carried`, `thing-occupied` (a body sits in it, here or by contact), `held-by-another` (in another
    /// body's hand, here or by contact), `hands-full`, then the move's own
    /// refusals (`out-of-reach` among them).
    pub fn take<G: Reach>(
        &mut self,
        cx: &mut Cx<'_, G>,
        body: Id,
        mv: &Move,
        thing: Id,
        now: Micros,
    ) -> R<Instance> {
        let all = hands(&family(cx.c, body)?);
        if all.is_empty() {
            return refuse("take-needs-hands", format!("{} has no hands", show(body)));
        }
        let (kind, ..) = node_of(cx.tree, thing, None)?;
        let Some(need) = occupies(&cx.log.rules, kind.as_str()) else {
            return refuse(
                "thing-not-carried",
                format!("{} is not held in a hand", show(thing)),
            );
        };
        seated_in(cx, thing)?;
        not_held_by_another(cx.c, frame_of(cx.tree, thing), body, thing)?;
        let free = free_hands(cx.tree, &cx.log.rules, body, &all);
        if free.len() < usize::from(need) {
            return refuse(
                "hands-full",
                format!("{} has {} free of {need} needed", show(body), free.len()),
            );
        }
        let using: Vec<Name> = free[..usize::from(need)]
            .iter()
            .map(|h| h.resource.clone())
            .collect();
        let n = cx.moves.start(
            cx.c,
            cx.due,
            cx.mint,
            cx.geo,
            body,
            &steer(mv, &using),
            thing,
            now,
        )?;
        let to = Frame {
            node: body,
            slot: Some(free[0].slot),
        };
        self.pending.insert(
            n,
            Pending {
                thing,
                kind,
                to,
                take: true,
            },
        );
        Ok(n)
    }

    /// Starts `mv`, steered to the hand that holds `thing`, for `body` to put it into `to` (a parent and its slot) at
    /// `now`. Refused, with nothing changed: `thing-missing`, `not-held`, `slot-occupied`, then the move's own.
    pub fn put<G: Reach>(
        &mut self,
        cx: &mut Cx<'_, G>,
        body: Id,
        mv: &Move,
        thing: Id,
        to: Frame,
        now: Micros,
    ) -> R<Instance> {
        let (kind, _, parent, slot) = node_of(cx.tree, thing, None)?;
        let hand = hands(&family(cx.c, body)?)
            .into_iter()
            .find(|h| parent == Some(body) && slot == Some(h.slot));
        let Some(hand) = hand else {
            return refuse(
                "not-held",
                format!("{} holds no {}", show(body), show(thing)),
            );
        };
        occupied(cx.slots, cx.tree, to)?;
        let n = cx.moves.start(
            cx.c,
            cx.due,
            cx.mint,
            cx.geo,
            body,
            &steer(mv, &[hand.resource]),
            to.node,
            now,
        )?;
        self.pending.insert(
            n,
            Pending {
                thing,
                kind,
                to,
                take: false,
            },
        );
        Ok(n)
    }

    /// Answers what a move's timer did ([`Moves::fire`]): at a take's or a put's contact the thing is transferred, in
    /// one part. A refusal then (`slot-occupied`, `thing-missing`, or T2's at commit) cancels the move, under that name,
    /// and the thing stays where it was. A move that ended before contact transfers nothing. `None` when `fired` is
    /// not a contact of a take or a put.
    pub fn fired<G: Reach>(&mut self, cx: &mut Cx<'_, G>, fired: &Fired) -> Option<R<()>> {
        let moves = &*cx.moves;
        self.pending.retain(|n, _| moves.record(*n).is_some());
        match fired {
            Fired::Phase { instance, phase: 1 } => self.pending.remove(instance).map(|p| {
                let at = cx.moves.record(*instance).map_or(0, |r| r.contact_at());
                let done = self.contact(cx, p, at);
                if let Err(r) = &done {
                    cx.moves.cancel(
                        cx.c,
                        cx.due,
                        *instance,
                        at,
                        Name::new(r.name).unwrap_or_else(|| unreachable!("a refusal's name")),
                    );
                }
                done
            }),
            _ => None,
        }
    }

    fn contact<G: Reach>(&mut self, cx: &mut Cx<'_, G>, p: Pending, at: Micros) -> R<()> {
        let (_, audience, ..) = node_of(cx.tree, p.thing, Some(&p.kind))?;
        if p.take {
            seated_in(cx, p.thing)?;
            not_held_by_another(cx.c, frame_of(cx.tree, p.thing), p.to.node, p.thing)?;
        }
        occupied(cx.slots, cx.tree, p.to)?;
        let id = cx.mint.mint().map_err(|e| Refusal {
            name: "id-counter-exhausted",
            detail: e.to_string(),
        })?;
        let entries = transfer(&cx.log.header, p.thing, audience, p.to, id).to_vec();
        cx.log.write(cx.tree, at, entries)
    }

    /// Puts down everything `body` holds at `at`, before it retires: each thing into the first free slot of `down`
    /// (slots in reach, the caller's), in one part, written only when it holds something. Refused with nothing changed:
    /// `retire-nowhere-to-put` when a held thing has no free slot left, or T2's refusal at commit. K10's
    /// `Life::retire` calls this first, then retires the body by its one path.
    pub fn put_down<G: Reach>(
        &mut self,
        cx: &mut Cx<'_, G>,
        body: Id,
        down: &[Frame],
        at: Micros,
    ) -> R<()> {
        let all =
            cx.c.claims(body)
                .map(|b| hands(b.family()))
                .unwrap_or_default();
        let mut used = BTreeSet::new();
        let mut entries = Vec::new();
        for h in &all {
            let Some(thing) = in_slot(cx.tree, body, h.slot) else {
                continue;
            };
            let to = down
                .iter()
                .enumerate()
                .find(|(i, f)| !used.contains(i) && cx.slots.occupant(cx.tree, **f).is_none());
            let Some((i, to)) = to else {
                return refuse(
                    "retire-nowhere-to-put",
                    format!("{} holds {}", show(body), show(thing)),
                );
            };
            used.insert(i);
            let (_, audience, ..) = node_of(cx.tree, thing, None)?;
            let id = cx.mint.mint().map_err(|e| Refusal {
                name: "id-counter-exhausted",
                detail: e.to_string(),
            })?;
            entries.extend(transfer(&cx.log.header, thing, audience, *to, id));
        }
        if entries.is_empty() {
            return Ok(());
        }
        cx.log.write(cx.tree, at, entries)
    }
}

/// `slot-occupied` when `to` names a slot someone or something is in, asked of the one slot model: a seat a body
/// holds, or a slot the tree holds a thing in.
/// Refuses `thing-occupied` when a body sits in `thing`: one holding a seat of it (the slot model), a body's node in
/// one of its slots (a kind whose owner is a family), or one climbing down its line of holds (#7373). A thing someone sits in is never taken into a hand, so a
/// vehicle that can be held never carries its rider off (0.135 E10b).
fn seated_in<G: Reach>(cx: &Cx<'_, G>, thing: Id) -> R<()> {
    let family = |k: &Name| {
        cx.log
            .rules
            .kinds
            .get(k.as_str())
            .is_some_and(|d| d.owner == "family")
    };
    let in_slot = cx
        .tree
        .handle(thing)
        .and_then(|h| cx.tree.children(h))
        .into_iter()
        .flatten()
        .filter_map(|c| cx.tree.node(*c))
        .find(|n| n.slot().is_some() && family(n.kind()))
        .map(|n| n.id());
    // A body climbing down its line of holds is on it still (#7373).
    let climbing = || cx.slots.climbing_on(cx.c, thing);
    match cx.slots.holder(thing).or(in_slot).or_else(climbing) {
        Some(rider) => refuse(
            "thing-occupied",
            format!("{} sits in {}", show(rider), show(thing)),
        ),
        None => Ok(()),
    }
}

fn occupied(slots: &Slots, tree: &Tree, to: Frame) -> R<()> {
    match to.slot.filter(|_| slots.occupant(tree, to).is_some()) {
        Some(slot) => Err(super::slot_taken(to.node, slot, 1)),
        None => Ok(()),
    }
}
