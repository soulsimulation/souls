//! Joint activities (Engine v2 B5, #2724): the one way Souls agree to act on each other. An activity is a node made
//! from a kind (`replica::activity`), each Soul joins it by its own intent, and each can always leave. Bodies touch
//! only inside an activity both joined.
//!
//! - **Five steps, each the acting Soul's in the log.** Propose creates the node under a place and reserves nothing;
//!   it expires unstarted. Join links the Soul's body to the activity in a role, against the activity's revision; a
//!   resent join (the same intent id) is answered from the node and makes no second membership. Start takes every
//!   role's claims on every member's body through the controller (B1), all or none: a body another started activity
//!   holds is refused naming that activity, so the first to start has it. Leave is always accepted, unless it would
//!   leave a part of a bay unsupported (B18, [`crate::structure`]). The activity ends (its node is removed) when its
//!   last member leaves. Every step is one effect whose actor is the Soul and whose cause is its intent, with an event
//!   naming the step (`souls:activity-proposed`, `-joined`, `-started`, `-left`).
//! - **Open activities, joined at a place (#5372).** A join names a place: a role, by its name, or
//!   [`ANY`], the role [`ActivityKind::next_role`] gives. A role has [`ActivityKind::places`] places,
//!   counted among the activity's own members, and the kind's `most` caps them all; a join at a full role is refused
//!   `role-taken` naming who holds it and the free places, one at a full activity `activity-full`. An activity is open
//!   while it has a free place: proposed and not past its expiry (its kind's `proposal_lasts`, unchanged; a lapsed one
//!   is proposed again), or started, when the joiner's role claims are taken at once, as a group offer's later accept's
//!   are ([`Activities::claim_joiner`]). worldd refuses a joiner farther than its role's distance from the opener
//!   ([`Activities::join_reach`]).
//! - **Only the activity aims a move at its members.** [`Activities::aim`] starts a B2 move by one member at
//!   another's body only when both are members of the same started activity; anything else is refused
//!   (`target-outside-activity`) and changes nothing. A move whose claims meet the activity's own claim on the actor
//!   runs in its place, and the activity takes its role's claims back when it ends ([`Activities::settle`]).
//! - **A role may name a move (0.134 T1).** When an activity of such a kind starts, each member whose role names
//!   one aims it at the other member through [`Activities::aim`] ([`Activities::begin_moves`]), and the move's record
//!   goes out for viewers as a form's does (`souls:form-move`): a handshake, a hug, a high-five.
//! - **A touch ends with its moves.** When every member's move of a touch has ended by itself, each member leaves it
//!   ([`Activities::finish`]), so its role claims are let go: both arms are free, and the next touch between the
//!   same two starts and plays its moves. A touch whose move holds (T2) is not ended this way.
//! - **Following another Soul (0.135 G2).** A kind may name the role that follows
//!   ([`replica::activity::ActivityKind::follows`]); the other member leads. The offer and its accept are the consent;
//!   while it runs, worldd keeps the follower's own `souls:follow` order on the leader (`v2/docs/intents.md` rule 5,
//!   `crate::orders`), so following is the one existing order and its skill. Either member's leave ends it for both;
//!   the follower's own walk leaves it ([`Activities::walk_leaves`]); its order ending (displaced by the follower's
//!   own act, expired, the leader gone) ends it too ([`Activities::following`]).
//! - **Members take their places (0.135 G3).** A role whose kind says where its members stand has them walk there
//!   and turn to their facing when the activity starts, before its moves begin ([`places`], [`Activities::pending_places`]).
//! - **A held move lasts while both stay (0.134 T2).** A role's move whose last phase holds (`hold_hand`) holds until
//!   a member leaves: then every member's held move is released, so both hands come free, each release goes out
//!   for viewers as its record again, ended `released`, and the others leave the hold too ([`Activities::leave`]). A walk sent by a member ends it the same
//!   way ([`Activities::walk_leaves`] names the activity; worldd sends the leave).
//! - **Walking hand in hand (0.135 R1).** In a hold, the first member to walk leads ([`Activities::lead`]): its walk
//!   does not let go, and the other keeps its place beside it, the width of the kind's two stands apart
//!   (`v2/docs/moving-group.md`, a walker steering to its place), by its own `souls:follow` order, as a follower
//!   does ([`Activities::following`]). The other's own walk lets go, as before; so does its order ending (its own
//!   act, or a place it could not keep). When the leader stops, both stand holding hands.
//! - **An activity whose roles name moves does not outlast a restart (0.135 R1).** Its moves are not stored, so a
//!   started one (not a dance) is ended at the first tick after a restart, each member leaving as its own leave
//!   would ([`Activities::restore`], [`Activities::finish`]): nobody is kept in a hold whose hands came apart. This is
//!   every such kind, not only touches and holds, because the engine treats them all as touches: each ends when its
//!   moves end, or, if they hold, when a member leaves ([`Activities::begin_moves`]). After a restart no move comes
//!   back to end, so without this its members would keep its role claims with nothing playing, and every later
//!   activity of theirs would be refused `body-in-activity` until each left by hand.
//! - **Dancing together on one beat (0.134 T3).** A kind whose moves go on the beat (`beat`) takes up to its `most`
//!   members, offered to several at once; each later accept joins the offer's own activity ([`offer`]). Its first
//!   beat is fixed when it starts: the last whole beat of the world's clock at most 2 s ahead (`v2/docs/time.md`
//!   rule 7), so accepts that arrive within about 1.5 s of the first all begin on it. Each member's move is aimed at
//!   its own body and starts on that beat, or, for a member who joins after it, on the next whole beat; when it ends
//!   it begins again on the next whole beat, until the member leaves. A leave is always accepted, as any leave.
//! - **A leave completes within the time the kind states.** Membership ends at once, in the log. A body with no move
//!   in progress is let go at once; a body in a move is let go at the move's next phase end, or at the kind's
//!   `leave_within`, whichever is first, by a timer in K9's due list ([`Activities::fire`]).
//! - **A role binds its member on the activity's thing (B10, #4239).** An activity offered or proposed at a thing
//!   whose kind its roles' links are on (an entry's own thing, [`replica::activity::RoleLink`]) is that thing's: each
//!   member holds its role's link on the thing, its body (or Soul) to the thing, owned by the thing, so the entry's
//!   forms that ask for the link (`who: {link}`, a `linked` need) pass for it and refuse others by name. The link is
//!   written in the part of the offer, accept or join that makes the member, one more effect at the thing acted and
//!   caused as that step; it is taken down in the part of its leave, or of the offer's lapse or decline that ends the
//!   node, unless the member holds the same role at the thing in another activity. On the open ground none is written.
//!   A role the thing already holds as often as its link's `most` allows, by others, is not taken again: the offer,
//!   accept or join is refused `role-taken` and writes nothing. An offer asks bodies only (`offer-asked-not-a-body`).
//!   A bound activity claims no part of its members' bodies: the thing's forms, which its members play it through,
//!   take what they use.
//! - **Nothing bound outlives its reason (B10).** An unstarted activity past its expiry that no offer or pair waits on
//!   (a proposal nobody started, or an offer or waiting pair a restart did not keep) ends at worldd's tick, with its
//!   memberships and role links ([`Activities::expire`], `souls:activity-expired`). A bound activity whose thing a
//!   creator's edit removed (the tree takes its node and links with it) is forgotten at the next tick and its members
//!   let go at once, each told at its body by name ([`Activities::release_gone`], [`ENDED`] why [`THING_GONE`]).
//! - **A restart does not end an activity**, except one whose roles name moves (above). Its node and its membership
//!   links are in the log; [`Activities::restore`] reads them back and takes each started activity's claims again. A move in progress is not stored, so after a
//!   restart no claim is held by a move that did not come back, and a member can leave at once.
//!
//! Not here: contact rules (B6), the beat (B8), activities that keep members while empty, the gateway path (I7), a new
//! revision when roles or places change, walking a member to its role's place. Offers, accepted, declined or lapsed,
//! are [`offer`] (E8); standing consent is a rule in the Soul's own client (R9), never here.

use std::collections::{BTreeMap, BTreeSet};

use replica::activity::{
    ANY, ActivityKind, F_MEMBERS, F_STATE, MEMBER, MEMBER_GONE, Member, Node, RoleLink, State,
};
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Event, Header, Part, Refusal, Rest,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Id, Minter};
use replica::kinds::sizes::Size;
use replica::moves::{Effector, Move};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::time::{Micros, Timeline};
use replica::tree::{Rules, Tree};
use replica::world_model::{Audience, End, plain, show};

use replica::bodies::SkillShape;

use crate::controller::{Controller, Driver};
use crate::moves::{Instance, Moves, Reach};
use crate::structure::Structure;
use crate::timers::{DueList, Timer};

pub mod carry;
pub mod offer;
pub mod places;
pub mod seating;

type R<T> = Result<T, Refusal>;

/// One more effect in an activity's part (B10): its node, its audience and its changes.
type Bound = (Id, Audience, Vec<Change>);

/// The conversation's kind, by its plain name (E26): it claims one voice, so a Soul in one still walks, sits and does
/// any other activity with the same or another Soul (trial of 25 Nov: a follow offered by two Souls who were talking
/// never started). Its holds are kept apart from every other activity's ([`Activities::talking`]).
pub const CONVERSATION: &str = "souls:conversation";

/// Whether activities of `kind` are conversations, held apart from the rest.
fn talk(kind: &Name) -> bool {
    plain(kind.as_str()) == CONVERSATION
}

/// #7728: the members of `activity` as the tree links them (`souls:member`, a body to its activity), when its node does
/// not read: each body, its Soul by its `souls:body-of` link (a body with none is its own, as an act reads it), in the
/// role whose link (B10) it holds on the thing the activity is under, else its kind's first role (one that binds
/// nothing there), its membership link as its cause (no intent is kept but in the node).
fn linked_members(tree: &Tree, activity: Id, kind: &ActivityKind) -> Vec<Member> {
    let Some(first) = kind.roles.first().map(|r| r.name.clone()) else {
        return Vec::new();
    };
    let place = parent(tree, activity);
    let role_of = |body: Id, soul: Id| {
        kind.roles
            .iter()
            .find(|r| {
                r.link.as_ref().is_some_and(|rl| {
                    let end = if rl.soul { soul } else { body };
                    place.is_some_and(|p| {
                        !Activities::role_links_at(tree, p, &rl.ty, end).is_empty()
                    })
                })
            })
            .map_or_else(|| first.clone(), |r| r.name.clone())
    };
    let soul_of = |body: Id| {
        tree.links_at(body)
            .iter()
            .find(|e| plain(tree.ty(e).as_str()) == "souls:body-of")
            .map_or(body, |e| e.other)
    };
    tree.links_at(activity)
        .iter()
        .filter_map(|e| {
            let (ty, ends, ..) = tree.link(e.link)?;
            if ty.as_str() != MEMBER || ends[1] != activity {
                return None;
            }
            let soul = soul_of(ends[0]);
            Some(Member {
                role: role_of(ends[0], soul),
                body: ends[0],
                soul,
                link: e.link,
                intent: e.link,
            })
        })
        .collect()
}

/// #7732: what the leave of an activity of `kind`, which has no definition at a restart, reads in its place: each of
/// `roles` takes no claim, makes no move, has no place to stand and turns nobody; no follow (nobody's leave takes
/// another's), no pairs, and a leave bound of zero (no move is restored to wait on). A role's link on the activity's
/// thing (B10) is the definition's to name, so none is read: such a link stays. Whether a member's release would leave
/// a part hanging is the structure's to say at its leave, not the definition's.
fn stand_in(kind: &Name, roles: &BTreeSet<Name>) -> ActivityKind {
    ActivityKind {
        name: kind.clone(),
        revision: 0,
        roles: roles
            .iter()
            .map(|r| replica::activity::Role {
                name: r.clone(),
                place: r.clone(),
                claims: Vec::new(),
                mv: None,
                stands: Vec::new(),
                shape: None,
                within: None,
                link: None,
                least: 0,
                turns: false,
            })
            .collect(),
        proposal_lasts: 0,
        leave_within: 0,
        most: usize::MAX,
        beat: false,
        follows: None,
    }
}

/// The node `id` is under, if it is in the tree.
fn parent(tree: &Tree, id: Id) -> Option<Id> {
    tree.handle(id)
        .and_then(|h| tree.node(h))
        .and_then(|n| n.parent())
}

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

/// The event a move's record goes out in, a form's own (#3741), so the page draws a role's move as it draws a form's.
const FORM_MOVE: &str = "souls:form-move";

/// `v` with every text as bytes, as a form's move record goes out (`forms::as_bytes`): its names need no namespace.
fn as_bytes(v: Value) -> Value {
    match v {
        Value::Text(t) => Value::Bytes(t.as_str().as_bytes().to_vec()),
        Value::Array(a) => Value::Array(a.into_iter().map(as_bytes).collect()),
        Value::Map(m) => Value::Map(m.into_iter().map(|(k, v)| (k, as_bytes(v))).collect()),
        v => v,
    }
}

/// A dance's first beat when it starts at `at` (0.134 T3): the last whole beat at most 2 s ahead, or the next beat
/// when none falls in that time. At `at` itself on error (a time before the world's start).
fn first_beat(line: &Timeline, at: Micros) -> Micros {
    let last = line
        .beat_of(at.saturating_add(BEAT_AHEAD))
        .and_then(|k| line.beat_time(k));
    match last {
        Ok(t) if t > at => t,
        _ => on_beat(line, at),
    }
}

/// The first whole beat at or after `t`.
fn on_beat(line: &Timeline, t: Micros) -> Micros {
    let Ok(k) = line.beat_of(t) else {
        return t;
    };
    match line.beat_time(k) {
        Ok(b) if b >= t => b,
        _ => line.beat_time(k + 1).unwrap_or(t),
    }
}

/// How far ahead a dance's first beat may be, µs (0.134 T3).
const BEAT_AHEAD: Micros = 2_000_000;

/// Whether move `n` is live and has a phase that holds until released (0.134 T2): its record ends it never.
fn held(moves: &Moves, n: Instance) -> bool {
    moves
        .record(n)
        .is_some_and(|r| r.ends.contains(&Micros::MAX))
}

fn name(s: &'static str) -> Name {
    Name::new(s).unwrap_or_else(|| unreachable!("a literal name"))
}

fn minted(mint: &mut Minter) -> R<Id> {
    mint.mint().map_err(|e| Refusal {
        name: "id-counter-exhausted",
        detail: e.to_string(),
    })
}

/// The change that makes activity node `id` of `kind` under `place`, holding `node`. A kind whose rules give it slots
/// (a carry's, where its load rides) makes a moving group's frame: its node says where it holds each slot's rider
/// ([`replica::activity::F_RIDES`]) from the effect that makes it, so a reader has the point before a lift puts a
/// load there.
fn create(
    rules: &Rules,
    id: Id,
    kind: &Name,
    place: Id,
    audience: Audience,
    node: &Node,
) -> Change {
    let mut fields = node.fields();
    let rides = rules
        .kinds
        .get(kind.as_str())
        .and_then(|k| replica::activity::rides(k.slots.keys().copied()));
    if let Some(v) = rides {
        fields.insert(replica::activity::F_RIDES, v);
    }
    Change::Create {
        node: id,
        kind: kind.clone(),
        pose: Pose {
            frame: Frame {
                node: place,
                slot: None,
            },
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: place,
                height: 0,
            },
        },
        audience,
        fields,
    }
}

/// How far apart two Souls walking hand in hand keep, µm, when the kind's stands do not say (0.135 R1).
const HAND_IN_HAND: i64 = 500_000;

/// The due list's name for the timer that lets a leaving body go.
const LEAVE_TIMER: &str = "souls:activity-leave";

/// Who asks: the Soul, the intent it sent, and the world time it is handled at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    pub soul: Id,
    pub intent: Id,
    pub at: Micros,
}

struct Live {
    kind: Name,
    audience: Audience,
    node: Node,
    /// The activity's driver on each member's body while it holds the role's claims.
    drivers: BTreeMap<Id, Driver>,
    /// The move each member's body is making inside the activity.
    moves: BTreeMap<Id, Instance>,
    /// Bound to its thing (B10): it was made under a thing its roles' links are on, so it claims nothing.
    bound: bool,
    /// The node it was made under: its place, or its thing when bound.
    under: Id,
}

impl Live {
    /// A touch aims at the other member. On the beat only partners aim at one another.
    fn move_target(&self, kind: &ActivityKind, body: Id) -> Option<Id> {
        if !kind.beat {
            self.node
                .members
                .iter()
                .find(|o| o.body != body)
                .map(|o| o.body)
        } else if kind.paired().is_some() {
            self.node.partner(body)
        } else {
            Some(body)
        }
    }
}

/// The members of `l` (of `kind`) who are turned to face the others (#423): those whose role turns (#6373).
fn turners(kind: &ActivityKind, l: &Live) -> Vec<Id> {
    l.node
        .members
        .iter()
        .filter(|m| kind.role(&m.role).is_none_or(|r| r.turns))
        .map(|m| m.body)
        .collect()
}

/// What `role` of `kind` claims on its member's body: its claims, or nothing when its activity is bound to its thing
/// (B10): it is played through the thing's own forms, whose runs take what they use, so its members' hands stay theirs.
fn shape_of(kind: &ActivityKind, role: &replica::activity::Role, bound: bool) -> SkillShape {
    let mut shape = kind.shape(role);
    if bound {
        shape.claims.clear();
    }
    shape
}

/// The event of an activity that ended without a member's leave (B10): `{1: activity, 2: why}`, at each member's body.
pub const ENDED: &str = "souls:activity-ended";
/// Why: its node went with the thing it was under (a creator's edit removed it).
pub const THING_GONE: &str = "souls:thing-gone";
/// Why: it did not start before it expired, and no offer or pair waits on it (or its offer did not survive a restart).
pub const EXPIRED: &str = "souls:activity-expired";
/// Why (#7320): its kind was withdrawn: a creator undid the definition that made it.
pub const KIND_WITHDRAWN: &str = "souls:kind-withdrawn";
/// Why (#7728): its saved node did not read at a restart (a store written by another build, say), so its members were
/// taken out of it as for a withdrawn kind, from the membership links the tree keeps.
pub const ACTIVITY_UNREADABLE: &str = "souls:activity-unreadable";
/// Why (#7732): its kind has no definition at a restart, so its members were taken out of it as for a withdrawn kind,
/// by a stand-in definition ([`stand_in`]) that holds nobody to anybody, pairs nobody and waits on no move.
pub const ACTIVITY_KIND_UNKNOWN: &str = "souls:activity-kind-unknown";
/// A started parent whose live memberships authorize child work. It owns no body drivers; each working child
/// takes its own claims. This persistent boolean (1 true, absent false) is restored with F_STATE, never used as a progress cursor.
pub const F_MEMBER_SCOPE: u64 = 159;
/// Why a started membership scope's work waits now (#8717): the record [`wait_record`] makes, as its
/// `souls:member-waiting` says it, written in the same effect; an empty map once the work goes on (no change takes a
/// field away). Written by the world alone. The world reads it back only to empty it (a wait from before a restart,
/// a scope its last member left): it is what a member's `look` reads, not a progress cursor.
pub const F_MEMBER_WAIT: u64 = 162;

/// What a refusal was tested against, stated where the refusal is made (#8717), never read from its name or words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tested {
    /// Fixed geometry and things at rest, and no body: the thing met, where the check names one, and whether its kind
    /// can be carried away.
    AtRest { thing: Option<Id>, loose: bool },
    /// The body in the way: never the one that would have moved.
    Body(Id),
}

/// A wait's reason as it is published (#8717): `{2: name, 3: words}`, and where the refusal states what it was tested
/// against, `4`: 0 for things at rest, 1 for a body; `5`: the body in the way (only with 4 = 1); `6`: the thing met,
/// when known (only with 4 = 0); `7`: 1 when that thing can be carried away. No reason (an empty name) is an empty map.
pub fn wait_record(reason: &Refusal, tested: Option<Tested>) -> BTreeMap<u64, Value> {
    if reason.name.is_empty() {
        return BTreeMap::new();
    }
    let mut out = BTreeMap::from([
        (2, Value::Bytes(reason.name.as_bytes().to_vec())),
        (3, Value::Bytes(reason.detail.as_bytes().to_vec())),
    ]);
    match tested {
        Some(Tested::AtRest { thing, loose }) => {
            out.insert(4, Value::Uint(0));
            if let Some(thing) = thing {
                out.insert(6, thing.to_value());
            }
            if loose {
                out.insert(7, Value::Uint(1));
            }
        }
        Some(Tested::Body(body)) => {
            out.insert(4, Value::Uint(1));
            out.insert(5, body.to_value());
        }
        None => {}
    }
    out
}

/// Who turns to face its activity's middle (#423, [`Activities::turns`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Turn {
    /// The bodies that turn.
    pub bodies: Vec<Id>,
    /// Every member of the activity: whose middle they face.
    pub members: Vec<Id>,
    /// The middle when the world set it (an activity with places): the node its members stand on and the point there.
    pub middle: Option<(Id, Vec3)>,
}

/// A body that left while in a move: it is let go when the timer fires or the move ends first.
struct Leaving {
    body: Id,
    instance: Instance,
    due: Micros,
}

/// Every activity of a zone, and the writer of their nodes' effects.
pub struct Activities {
    pub header: Header,
    pub rules: Rules,
    /// The structure rule (B18): a leave that would leave a part of a bay unsupported is refused.
    pub structure: Structure,
    /// The zone's next sequence.
    pub next: u64,
    /// Every effect written, in order: the activities' share of the log.
    pub stream: Vec<Effect>,
    kinds: BTreeMap<Name, ActivityKind>,
    live: BTreeMap<Id, Live>,
    member_scopes: BTreeSet<Id>,
    /// The started activity that holds each body, a conversation apart.
    holding: BTreeMap<Id, Id>,
    /// The started conversation that holds each body (E26): a body talks in one and does one other activity at once.
    talking: BTreeMap<Id, Id>,
    /// Leaves in progress, by their timer's id.
    leaving: BTreeMap<Id, Leaving>,
    /// Offers still open or with pairs waiting (E8), and their bookkeeping.
    offers: offer::Offers,
    /// Activities started since [`Activities::begin_moves`] last ran, whose roles' moves are still to be aimed.
    begun: Vec<Id>,
    /// Each dancing activity's first beat, µs (0.134 T3), and the members whose move was refused there, not tried
    /// again.
    beats: BTreeMap<Id, Micros>,
    stalled: BTreeSet<(Id, Id)>,
    /// Touches that end when their moves end (0.134 T1: a handshake, a hug, a high-five), by activity.
    ending: BTreeSet<Id>,
    /// Members still taking their places, by activity (0.135 G3); each activity's frame once set, with the node its
    /// members stand on (None: they stand where they are); and each member's stand, its index in its role.
    placing: BTreeMap<Id, BTreeSet<Id>>,
    /// Members marked to take their places again while still taking an earlier one (#6481: a shape changed under a
    /// walk on its way), by (activity, body): the walk on its way ends at its old place, so its end does not place
    /// them; they are given the new one.
    again: BTreeSet<(Id, Id)>,
    frames: BTreeMap<Id, Option<(Id, places::Frame)>>,
    stands: BTreeMap<Id, BTreeMap<Id, usize>>,
    /// Shapes that closed up after a leave and are still to be laid clear of bodies at rest that are not their members
    /// (#7111, [`places::clear_of`]); and how far each activity's frame has moved since it was set, µm: a member is
    /// walked from that much farther from its middle.
    closing: BTreeSet<Id>,
    shifted: BTreeMap<Id, i64>,
    /// The member leading each hold that walks hand in hand (0.135 R1), by activity.
    leaders: BTreeMap<Id, Id>,
    /// Activities started, or another joined after they started (a group's later accept), since [`Activities::turns`]
    /// last ran, and members of placed activities left where they stand ([`Activities::pending_places`]), by
    /// (activity, body): who turns to face its activity's middle (#423). Each is read once.
    to_face: Vec<Id>,
    unplaced: Vec<(Id, Id)>,
    /// What a restart did not bring back whole ([`Activities::restore`]): each activity node, its kind and why. Read
    /// once by [`Activities::take_unrestored`].
    unrestored: Vec<(Id, Name, Refusal)>,
    /// Kinds withdrawn since the start (#7320: a creator undid the definition that made them): none is proposed,
    /// offered or joined again, as a kind the world does not know; each live one ends ([`Activities::withdrawing`]).
    /// Kept in `kinds` while a live activity of it is let go.
    withdrawn: BTreeSet<Name>,
    /// Activities whose saved node did not read at a restart but whose members the tree still links (#7728): each is
    /// let go as one of a withdrawn kind is ([`Activities::withdrawing`]), told [`ACTIVITY_UNREADABLE`].
    unreadable: BTreeSet<Id>,
    /// Activities whose kind had no definition at a restart but whose members the tree still links (#7732): each is
    /// let go by its kind's stand-in ([`stand_in`], kept in `kinds` and listed withdrawn), told
    /// [`ACTIVITY_KIND_UNKNOWN`].
    unknown: BTreeSet<Id>,
}

impl Activities {
    /// Takes `kind` too (#7309: an activity a creator defined after the start), as `new` takes its kinds; a kind
    /// withdrawn before is known again (#7320: its definition's undo was redone).
    pub fn add_kind(&mut self, kind: ActivityKind) {
        self.withdrawn.remove(&kind.name);
        self.kinds.insert(kind.name.clone(), kind);
    }

    /// Whether an activity of `kind` can be written: known, and not withdrawn.
    pub fn has_kind(&self, kind: &Name) -> bool {
        self.kinds.contains_key(kind) && !self.withdrawn.contains(kind)
    }

    /// #7320: `kind` is withdrawn (the definition that made it is undone): no activity of it is proposed, offered or
    /// joined again, refused `activity-kind-unknown` as after a restart; each live one is let go
    /// ([`Activities::withdrawing`], [`Activities::end_withdrawn`]).
    pub fn withdraw_kind(&mut self, kind: &Name) {
        if self.kinds.contains_key(kind) {
            self.withdrawn.insert(kind.clone());
        }
    }

    /// #7320: the live activities of a withdrawn kind, by id, with their members; #7728: and those whose saved node
    /// did not read at a restart; #7732: and those whose kind had no definition there.
    pub fn withdrawing(&self) -> Vec<(Id, Vec<Member>)> {
        self.live
            .iter()
            .filter(|(a, l)| {
                self.withdrawn.contains(&l.kind)
                    || self.unreadable.contains(*a)
                    || self.unknown.contains(*a)
            })
            .map(|(a, l)| (*a, l.node.members.clone()))
            .collect()
    }

    /// #7320: `activity` of a withdrawn kind, once it has no member (its members left it as a leave does, or it never
    /// had one: a proposal): what is left of it (its node and any role link) goes, with `souls:activity-ended` why
    /// [`KIND_WITHDRAWN`] at its node. And each of `told` (bodies that have just left it) is told the same at its body,
    /// by the world; a body gone from the tree is not told.
    pub fn end_withdrawn(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        activity: Id,
        told: &[Id],
        at: Micros,
    ) {
        let by = (at, Actor::World, Cause::World);
        let word = if self.unreadable.contains(&activity) {
            ACTIVITY_UNREADABLE
        } else if self.unknown.contains(&activity) {
            ACTIVITY_KIND_UNKNOWN
        } else {
            KIND_WITHDRAWN
        };
        let why = |a: Id| BTreeMap::from([(1, a.to_value()), (2, Value::Text(name(word)))]);
        if let Some(l) = self
            .live
            .get(&activity)
            .filter(|l| l.node.members.is_empty())
        {
            for (b, d) in l.drivers.clone() {
                let _ = c.release(b, d);
            }
            let audience = l.audience;
            let mut changes: Vec<Change> = l
                .node
                .members
                .iter()
                .map(|m| Change::Unlink { link: m.link })
                .collect();
            changes.push(Change::Remove { node: activity });
            let bound = self.role_unlinks(tree, activity);
            match self.emit_with(
                tree,
                activity,
                audience,
                by,
                ENDED,
                why(activity),
                changes,
                bound,
            ) {
                Ok(()) => self.forgotten(activity),
                Err(r) => eprintln!("a withdrawn activity {} did not end: {r}", show(activity)),
            }
        }
        for &body in told {
            let Some(audience) = tree
                .handle(body)
                .and_then(|h| tree.node(h))
                .map(|n| n.audience())
            else {
                continue;
            };
            if let Err(r) = self.emit(tree, body, audience, by, ENDED, why(activity), Vec::new()) {
                eprintln!("an activity's end was not told to {}: {r}", show(body));
            }
        }
    }

    /// A writer for activities of `kinds`, writing from sequence `next` under `header`, checked by `rules`.
    pub fn new(header: Header, rules: Rules, next: u64, kinds: Vec<ActivityKind>) -> Activities {
        Activities {
            header,
            rules,
            structure: Structure::default(),
            next,
            stream: Vec::new(),
            kinds: kinds.into_iter().map(|k| (k.name.clone(), k)).collect(),
            live: BTreeMap::new(),
            member_scopes: BTreeSet::new(),
            holding: BTreeMap::new(),
            talking: BTreeMap::new(),
            leaving: BTreeMap::new(),
            offers: offer::Offers::default(),
            begun: Vec::new(),
            beats: BTreeMap::new(),
            stalled: BTreeSet::new(),
            ending: BTreeSet::new(),
            placing: BTreeMap::new(),
            again: BTreeSet::new(),
            frames: BTreeMap::new(),
            closing: BTreeSet::new(),
            shifted: BTreeMap::new(),
            stands: BTreeMap::new(),
            leaders: BTreeMap::new(),
            to_face: Vec::new(),
            unplaced: Vec::new(),
            unrestored: Vec::new(),
            withdrawn: BTreeSet::new(),
            unreadable: BTreeSet::new(),
            unknown: BTreeSet::new(),
        }
    }

    /// The members of `activity`, in the order they joined.
    pub fn members(&self, activity: Id) -> Option<&[Member]> {
        self.live.get(&activity).map(|l| l.node.members.as_slice())
    }

    /// The other body this member is walking into position to touch. A shared activity
    /// alone gives no such permission. Read the current pair even on a walk already under way.
    pub fn place_partner(&self, activity: Id, body: Id, library: &[Move]) -> Option<Id> {
        if !self.started(activity) || !self.placing.get(&activity)?.contains(&body) {
            return None;
        }
        let l = self.live.get(&activity)?;
        let kind = self.kinds.get(&l.kind)?;
        let contact = |who| {
            let member = l.node.members.iter().find(|m| m.body == who)?;
            let name = kind.role(&member.role)?.mv.as_ref()?;
            let mv = library.iter().find(|m| &m.name == name)?;
            if mv.effector == Effector::Aim {
                return None;
            }
            l.move_target(kind, who)
        };
        let partner = contact(body)?;
        (partner != body && contact(partner) == Some(body)).then_some(partner)
    }

    /// Live memberships, in activity id order. The world may read these to perform an entry's listed member steps.
    pub fn memberships(&self) -> impl Iterator<Item = (Id, &Name, &[Member])> {
        self.live
            .iter()
            .map(|(id, live)| (*id, &live.kind, live.node.members.as_slice()))
    }

    /// Whether `activity` has started.
    pub fn started(&self, activity: Id) -> bool {
        self.live
            .get(&activity)
            .is_some_and(|l| l.node.state == State::Started)
    }

    /// Why `activity`, not started, is not: the refusal its accepted pair's last start met (a member held by another
    /// activity, say), or that no one has accepted its offer yet. None once it has started, or when it is not live.
    pub fn unstarted_why(&self, activity: Id) -> Option<String> {
        if self.started(activity) || !self.live.contains_key(&activity) {
            return None;
        }
        Some(match self.offers.why.get(&activity) {
            Some(r) => format!("its start was refused {}: {}", r.name, r.detail),
            None if self.offers.pairs.contains_key(&activity) => {
                "its pair waits behind its asker's earlier one".to_owned()
            }
            None => "no one has accepted its offer yet".to_owned(),
        })
    }

    /// The started activity holding `body`, if any: the one besides a conversation, else its conversation.
    pub fn holder(&self, body: Id) -> Option<Id> {
        self.holding
            .get(&body)
            .or_else(|| self.talking.get(&body))
            .copied()
    }

    /// The started activities of `kind`'s sort (a conversation, or any other) holding each body.
    fn holds_of(&self, kind: &Name) -> &BTreeMap<Id, Id> {
        if talk(kind) {
            &self.talking
        } else {
            &self.holding
        }
    }

    /// `body` held by started `activity` of `kind`.
    fn hold(&mut self, kind: &Name, body: Id, activity: Id) {
        if talk(kind) {
            self.talking.insert(body, activity);
        } else {
            self.holding.insert(body, activity);
        }
    }

    /// Whether `driver` on `body` is held by a live activity: its own claim, or a move it aimed.
    pub fn holds(&self, moves: &Moves, body: Id, driver: Driver) -> bool {
        [self.holding.get(&body), self.talking.get(&body)]
            .into_iter()
            .flatten()
            .filter_map(|a| self.live.get(a))
            .any(|l| {
                l.drivers.get(&body) == Some(&driver)
                    || l.moves
                        .get(&body)
                        .is_some_and(|n| moves.record(*n).is_some())
            })
    }

    /// Pairs `node`'s members again when `kind` stands them in pairs (#6491, [`replica::activity::F_PAIRS`]).
    pub(super) fn pair(&self, kind: &Name, node: &mut Node) {
        if self.kinds[kind].paired().is_some() {
            node.pair_members();
        }
    }

    /// The changes that write `node`'s members on `activity`, and, when `kind` stands them in pairs (#6491), who is
    /// whose partner, paired again first.
    pub(super) fn members_set(&self, kind: &Name, activity: Id, node: &mut Node) -> Vec<Change> {
        let mut out = vec![Change::Set {
            node: activity,
            field: F_MEMBERS,
            to: node.members_value(),
            by: None,
        }];
        if self.kinds[kind].paired().is_some() {
            node.pair_members();
            out.push(Change::Set {
                node: activity,
                field: replica::activity::F_PAIRS,
                to: node.pairs_value(),
                by: None,
            });
        }
        out
    }

    fn write(
        &mut self,
        tree: &mut Tree,
        node: Id,
        audience: Audience,
        ask: Ask,
        event: &'static str,
        changes: Vec<Change>,
    ) -> R<()> {
        self.write_with(tree, node, audience, ask, event, changes, Vec::new())
    }

    /// [`Activities::write`] with `bound` in its part ([`Activities::emit_with`]).
    #[allow(clippy::too_many_arguments)]
    fn write_with(
        &mut self,
        tree: &mut Tree,
        node: Id,
        audience: Audience,
        ask: Ask,
        event: &'static str,
        changes: Vec<Change>,
        bound: Vec<Bound>,
    ) -> R<()> {
        let by = (ask.at, Actor::Soul(ask.soul), Cause::Intent(ask.intent));
        self.emit_with(
            tree,
            node,
            audience,
            by,
            event,
            BTreeMap::new(),
            changes,
            bound,
        )
    }

    /// Writes one effect at `node`: `by` is (when, who acted, why), with one event of `fields` naming every change.
    #[allow(clippy::too_many_arguments)]
    fn emit(
        &mut self,
        tree: &mut Tree,
        node: Id,
        audience: Audience,
        by: (Micros, Actor, Cause),
        event: &'static str,
        fields: BTreeMap<u64, Value>,
        changes: Vec<Change>,
    ) -> R<()> {
        self.emit_with(tree, node, audience, by, event, fields, changes, Vec::new())
    }

    /// [`Activities::emit`] with `bound` after it in the same part: each one more effect at its node, with no event,
    /// acted and caused alike (B10: a role's links written or taken down with the membership that holds them).
    #[allow(clippy::too_many_arguments)]
    fn emit_with(
        &mut self,
        tree: &mut Tree,
        node: Id,
        audience: Audience,
        by: (Micros, Actor, Cause),
        event: &'static str,
        fields: BTreeMap<u64, Value>,
        changes: Vec<Change>,
        bound: Vec<Bound>,
    ) -> R<()> {
        let n = changes.len() as u64;
        let effect = Effect {
            envelope: Envelope {
                sequence: self.next,
                at: by.0,
                cause: by.2,
                actor: by.1,
                audience,
                node,
            },
            body: Body::Changes(
                changes
                    .into_iter()
                    .map(|change| ChangeRec {
                        change,
                        rest: Rest::new(),
                    })
                    .collect(),
            ),
            events: Some(vec![Event {
                name: name(event),
                fields,
                changes: (0..n).collect(),
                rest: Rest::new(),
            }]),
            rest: Rest::new(),
        };
        let mut effects = vec![effect];
        for (k, (node, audience, changes)) in bound.into_iter().enumerate() {
            effects.push(Effect {
                envelope: Envelope {
                    sequence: self.next + 1 + k as u64,
                    at: by.0,
                    cause: by.2,
                    actor: by.1,
                    audience,
                    node,
                },
                body: Body::Changes(
                    changes
                        .into_iter()
                        .map(|change| ChangeRec {
                            change,
                            rest: Rest::new(),
                        })
                        .collect(),
                ),
                events: None,
                rest: Rest::new(),
            });
        }
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(self.header.hash().to_bytes())),
            (
                2,
                Value::Array(effects.iter().map(Effect::to_value).collect()),
            ),
        ])))
        .map_err(|e| Refusal {
            name: "encoding",
            detail: e.to_string(),
        })?;
        let part = Part::read(&bytes)?;
        self.structure.check(tree, &part.effects)?;
        tree.commit(&self.header, &part, &self.rules)?;
        self.next += effects.len() as u64;
        self.stream.extend(effects);
        Ok(())
    }

    /// The role link (B10) `kind`'s `role` names, and `place`'s audience, when `place` is a thing of the kind that
    /// link is on; else None (an activity on the open ground binds nothing).
    fn bound_on(
        &self,
        tree: &Tree,
        kind: &Name,
        place: Id,
        role: &Name,
    ) -> Option<(RoleLink, Audience)> {
        let link = self.kinds.get(kind)?.role(role)?.link.as_ref()?;
        let n = tree.handle(place).and_then(|h| tree.node(h))?;
        (plain(n.kind().as_str()) == link.on).then(|| (link.clone(), n.audience()))
    }

    /// Whether an activity of `kind` under `place` is bound to its thing there (B10): a role of it links on `place`.
    pub(super) fn binds(&self, tree: &Tree, kind: &Name, place: Id) -> bool {
        self.kinds.get(kind).is_some_and(|k| {
            k.roles
                .iter()
                .any(|r| self.bound_on(tree, kind, place, &r.name).is_some())
        })
    }

    /// `place`'s own links of type `ty` ending at `end`.
    fn role_links_at(tree: &Tree, place: Id, ty: &Name, end: Id) -> Vec<Id> {
        tree.links_at(place)
            .iter()
            .filter(|e| tree.ty(e) == ty && e.other == end)
            .filter(|e| {
                tree.link(e.link).is_some_and(|(_, ends, owner, _)| {
                    ends[usize::from(owner == End::Second)] == place
                })
            })
            .map(|e| e.link)
            .collect()
    }

    /// The entry that gives member `m` of an activity of `kind` under `place` its role's link (B10): its body (or its
    /// Soul) linked to the thing, owned by the thing. None when its role binds nothing there, or the link is there;
    /// `role-taken` when the thing holds the role's `most` already, by others.
    fn role_link(
        &self,
        tree: &Tree,
        mint: &mut Minter,
        kind: &Name,
        place: Id,
        m: &Member,
    ) -> R<Option<Bound>> {
        let Some((rl, audience)) = self.bound_on(tree, kind, place, &m.role) else {
            return Ok(None);
        };
        let end = if rl.soul { m.soul } else { m.body };
        if !Self::role_links_at(tree, place, &rl.ty, end).is_empty() {
            return Ok(None);
        }
        // Held by as many others as it takes: one more is refused, and nothing is written.
        let held: Vec<Id> = tree
            .links_at(place)
            .iter()
            .filter(|e| tree.ty(e) == &rl.ty && e.other != end)
            .map(|e| e.other)
            .collect();
        if rl.most.is_some_and(|most| held.len() as u64 >= most) {
            return refuse(
                "role-taken",
                format!(
                    "{} at {} is held by {}",
                    m.role.as_str(),
                    show(place),
                    held.iter().map(|h| show(*h)).collect::<Vec<_>>().join(", ")
                ),
            );
        }
        let link = minted(mint)?;
        Ok(Some((
            place,
            audience,
            vec![Change::Link {
                link,
                ty: rl.ty,
                ends: [end, place],
                owner: End::Second,
                audience,
            }],
        )))
    }

    /// The entry that takes down the role link (B10) member `m` of `activity` holds on its thing, as it stops being a
    /// member. None when it binds nothing, or the member holds the same role on the same thing in another activity.
    fn role_unlink(&self, tree: &Tree, activity: Id, m: &Member) -> Option<Bound> {
        let l = self.live.get(&activity)?;
        let place = parent(tree, activity)?;
        let (rl, audience) = self.bound_on(tree, &l.kind, place, &m.role)?;
        let other = self.live.iter().any(|(id, o)| {
            *id != activity
                && o.kind == l.kind
                && parent(tree, *id) == Some(place)
                && o.node
                    .members
                    .iter()
                    .any(|x| x.body == m.body && x.role == m.role)
        });
        let end = if rl.soul { m.soul } else { m.body };
        let links = Self::role_links_at(tree, place, &rl.ty, end);
        if other || links.is_empty() {
            return None;
        }
        Some((
            place,
            audience,
            links
                .into_iter()
                .map(|link| Change::Unlink { link })
                .collect(),
        ))
    }

    /// The entries that take down the role links of every member of `activity` (B10), as its node ends.
    pub(super) fn role_unlinks(&self, tree: &Tree, activity: Id) -> Vec<Bound> {
        self.live.get(&activity).map_or_else(Vec::new, |l| {
            l.node
                .members
                .iter()
                .filter_map(|m| self.role_unlink(tree, activity, m))
                .collect()
        })
    }

    /// `entries` as one part, caused and acted as `by` says, with no event: a give's transfer (T1's leave and arrive).
    fn emit_part(
        &mut self,
        tree: &mut Tree,
        by: (Micros, Actor, Cause),
        entries: Vec<(Id, Audience, Body)>,
    ) -> R<()> {
        let effects: Vec<Effect> = entries
            .into_iter()
            .zip(self.next..)
            .map(|((node, audience, body), sequence)| Effect {
                envelope: Envelope {
                    sequence,
                    at: by.0,
                    cause: by.2,
                    actor: by.1,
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
        .map_err(|e| Refusal {
            name: "encoding",
            detail: e.to_string(),
        })?;
        let part = Part::read(&bytes)?;
        self.structure.check(tree, &part.effects)?;
        tree.commit(&self.header, &part, &self.rules)?;
        self.next += effects.len() as u64;
        self.stream.extend(effects);
        Ok(())
    }

    /// Proposes an activity of `kind` under `place`: its node, with no members, expiring after the kind's
    /// `proposal_lasts`. Reserves nothing. `activity-kind-unknown`, `place-missing`.
    pub fn propose(
        &mut self,
        tree: &mut Tree,
        mint: &mut Minter,
        ask: Ask,
        kind: &Name,
        place: Id,
    ) -> R<Id> {
        let Some(k) = self
            .kinds
            .get(kind)
            .filter(|_| !self.withdrawn.contains(kind))
        else {
            return refuse("activity-kind-unknown", kind.as_str());
        };
        let audience = tree
            .handle(place)
            .and_then(|h| tree.node(h))
            .map(|n| n.audience())
            .ok_or_else(|| Refusal {
                name: "place-missing",
                detail: show(place),
            })?;
        let node = Node {
            revision: k.revision,
            state: State::Proposed,
            expires: ask.at.saturating_add(k.proposal_lasts),
            members: Vec::new(),
            pairs: Vec::new(),
        };
        let id = minted(mint)?;
        let create = create(&self.rules, id, kind, place, audience, &node);
        self.write(
            tree,
            place,
            audience,
            ask,
            "souls:activity-proposed",
            vec![create],
        )?;
        let bound = self.binds(tree, kind, place);
        self.live.insert(
            id,
            Live {
                kind: kind.clone(),
                audience,
                node,
                drivers: BTreeMap::new(),
                moves: BTreeMap::new(),
                bound,
                under: place,
            },
        );
        Ok(id)
    }

    /// `ask.soul` joins `activity` with `body` at `place` (#5372: a role by name, or [`ANY`] free place), against the
    /// activity's `revision`: the membership link, owned by the activity, and the member written on its node. A join
    /// already made by `ask.intent` returns its link and writes nothing. An activity is open while it has a free place:
    /// proposed and not past its expiry, or started, when the joiner's role claims are taken now. `activity-missing`,
    /// `activity-expired`, `activity-revision-stale`, `role-unknown`, `role-taken`, `activity-full`, `already-member`,
    /// `body-in-activity`, T9's refusals by name.
    #[allow(clippy::too_many_arguments)]
    pub fn join(
        &mut self,
        tree: &mut Tree,
        mint: &mut Minter,
        c: &mut Controller,
        ask: Ask,
        body: Id,
        activity: Id,
        place: &Name,
        revision: u64,
    ) -> R<Id> {
        let Some(l) = self.live.get(&activity) else {
            return refuse("activity-missing", show(activity));
        };
        if let Some(m) = l.node.members.iter().find(|m| m.intent == ask.intent) {
            return Ok(m.link);
        }
        // #7320: its kind was withdrawn; it ends at the next tick.
        if self.withdrawn.contains(&l.kind) {
            return refuse("activity-kind-unknown", l.kind.as_str());
        }
        // #5372: open while it has a free place, proposed and not past its expiry, or started.
        if l.node.state == State::Proposed && ask.at >= l.node.expires {
            return refuse("activity-expired", show(activity));
        }
        if revision != l.node.revision {
            return refuse(
                "activity-revision-stale",
                format!(
                    "{} is at revision {}, the join names {revision}",
                    show(activity),
                    l.node.revision
                ),
            );
        }
        if l.node.members.iter().any(|m| m.body == body) {
            return refuse("already-member", show(body));
        }
        let role = &Self::place_in(&self.kinds[&l.kind], activity, l, place)?;
        let link = minted(mint)?;
        let mut node = l.node.clone();
        let me = Member {
            role: role.clone(),
            body,
            soul: ask.soul,
            link,
            intent: ask.intent,
        };
        let kind = l.kind.clone();
        node.members.push(me.clone());
        let audience = l.audience;
        let set = self.members_set(&kind, activity, &mut node);
        // B10: the role's link on the activity's thing, in the join's part.
        let bound: Vec<Bound> = match parent(tree, activity) {
            Some(place) => self
                .role_link(tree, mint, &kind, place, &me)?
                .into_iter()
                .collect(),
            None => Vec::new(),
        };
        // #5372: one who joins a started activity takes its role's claims now, as a group offer's later accept does.
        let driver = self.claim_joiner(c, activity, body, &me.role)?;
        let changes = vec![Change::Link {
            link,
            ty: name(MEMBER),
            ends: [body, activity],
            owner: End::Second,
            audience,
        }]
        .into_iter()
        .chain(set)
        .collect::<Vec<_>>();
        if let Err(r) = self.write_with(
            tree,
            activity,
            audience,
            ask,
            "souls:activity-joined",
            changes,
            bound,
        ) {
            if let Some(d) = driver {
                let _ = c.release(body, d);
            }
            return Err(r);
        }
        if let Some(l) = self.live.get_mut(&activity) {
            l.node = node;
        }
        self.seat_joiner(activity, body, driver);
        Ok(link)
    }

    /// The role claims of `body` joining `activity` in `role` after it started (#5372's join, and a group offer's later
    /// accept, 0.134 T3), taken now; None when it has not started (its claims are taken at its start, with every
    /// member's). `body-in-activity` (naming the activity that holds it), T9's refusals by name.
    fn claim_joiner(
        &self,
        c: &mut Controller,
        activity: Id,
        body: Id,
        role: &Name,
    ) -> R<Option<Driver>> {
        let Some(l) = self
            .live
            .get(&activity)
            .filter(|l| l.node.state == State::Started)
        else {
            return Ok(None);
        };
        if self.member_scopes.contains(&activity) {
            return Ok(None);
        }
        if let Some(other) = self.holds_of(&l.kind).get(&body) {
            return refuse(
                "body-in-activity",
                format!("{} is held by {}", show(body), show(*other)),
            );
        }
        let k = &self.kinds[&l.kind];
        let role = k.role(role).expect("the joiner's role");
        Ok(Some(c.claim(body, &shape_of(k, role, l.bound))?))
    }

    /// A joiner of a started activity, written ([`Activities::claim_joiner`]'s `driver`): its claims held for
    /// `activity`, and it takes its place (0.135 G3; in a shape sized by its count, every member takes its place again,
    /// #6481) and its members face their new middle (#423). Nothing when it joined before the start.
    fn seat_joiner(&mut self, activity: Id, body: Id, driver: Option<Driver>) {
        let Some(d) = driver else {
            return;
        };
        let Some(l) = self.live.get_mut(&activity) else {
            return;
        };
        l.drivers.insert(body, d);
        let kind = l.kind.clone();
        self.hold(&kind, body, activity);
        // #6481: a shape sized by its count takes one more place, so every member takes its place again; in pairs
        // (#6491) the joiner alone takes the free place it was given, and its partner's move is tried again.
        let k = &self.kinds[&kind];
        let only = (!k.shaped() || k.paired().is_some()).then_some(body);
        if let Some(p) = self.live.get(&activity).and_then(|l| l.node.partner(body)) {
            self.stalled.remove(&(activity, p));
        }
        self.mark_places(activity, only);
        self.to_face.push(activity);
    }

    /// The role a join naming `place` takes in `activity` (live as `l`), of `kind` (#5372): the role of that name while
    /// one of its places is free, or with [`ANY`] the role [`ActivityKind::next_role`] gives (a free place, the
    /// fewest members, then the kind's order). A role has [`ActivityKind::places`] places. `role-unknown`, `role-taken` (who holds it,
    /// and the free places by the names a join sends: `free: mars:back, mars:side (4)`), `activity-full`.
    fn place_in(kind: &ActivityKind, activity: Id, l: &Live, place: &Name) -> R<Name> {
        let free = |r: &replica::activity::Role| {
            let held = l.node.members.iter().filter(|m| m.role == r.name).count();
            kind.places(r).saturating_sub(held)
        };
        if place.as_str() != ANY && kind.role(place).is_none() {
            return refuse("role-unknown", place.as_str());
        }
        if l.node.members.len() >= kind.most {
            return refuse(
                "activity-full",
                format!("{}: {} members", show(activity), kind.most),
            );
        }
        if place.as_str() == ANY {
            let held = |r: &Name| l.node.members.iter().filter(|m| m.role == *r).count();
            return match kind.next_role(held) {
                Some(r) => Ok(r.name.clone()),
                None => refuse(
                    "activity-full",
                    format!("{}: {} members", show(activity), l.node.members.len()),
                ),
            };
        }
        let Some(role) = kind.role(place) else {
            return refuse("role-unknown", place.as_str());
        };
        if free(role) > 0 {
            return Ok(role.name.clone());
        }
        let by: Vec<String> = l
            .node
            .members
            .iter()
            .filter(|m| m.role == role.name)
            .map(|m| show(m.body))
            .collect();
        let open: Vec<String> = kind
            .roles
            .iter()
            .filter(|r| free(r) > 0)
            .map(|r| match kind.places(r) {
                1 => r.name.as_str().to_owned(),
                _ => format!("{} ({})", r.name.as_str(), free(r)),
            })
            .collect();
        refuse(
            "role-taken",
            format!(
                "{} by {}; free: {}",
                role.name.as_str(),
                by.join(", "),
                if open.is_empty() {
                    "none".to_owned()
                } else {
                    open.join(", ")
                }
            ),
        )
    }

    /// Who a join naming `place` in `activity` must stand near, and how near, µm (#5372, the kind's distance): its
    /// opener (the first member) and twice the `within` of the role it would take (the largest of its kind's roles'
    /// when that role states none: a lecture's speaker), as a dance's accept is checked. None when it has no member
    /// yet, its kind states no `within`, or the join is refused anyway (a proposal past its expiry at `now` too).
    pub fn join_reach(&self, activity: Id, place: &Name, now: Micros) -> Option<(Id, i64)> {
        let l = self
            .live
            .get(&activity)
            .filter(|l| l.node.state == State::Started || now < l.node.expires)?;
        let kind = self.kinds.get(&l.kind)?;
        let opener = l.node.members.first()?.body;
        let role = Self::place_in(kind, activity, l, place).ok()?;
        let within = kind
            .role(&role)?
            .within
            .or_else(|| kind.roles.iter().filter_map(|r| r.within).max())?;
        Some((opener, within.saturating_mul(2)))
    }

    /// Starts `activity` at a member's ask: every role filled, and every role's claims taken on its member's body
    /// through the controller, all or none. `activity-missing`, `not-a-member`, `activity-started`,
    /// `activity-expired`, `roles-unfilled`, `body-in-activity` (naming the activity that holds it), and T9's
    /// refusals by name, naming the body.
    pub fn start(&mut self, tree: &mut Tree, c: &mut Controller, ask: Ask, activity: Id) -> R<()> {
        self.start_as(tree, c, ask, activity, false)
    }

    /// Starts a parent membership scope after the world's entry and plan admission. Required roles and the
    /// member's ask are checked normally; only child activities may claim and move these bodies.
    pub fn start_members(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        ask: Ask,
        activity: Id,
    ) -> R<()> {
        self.start_as(tree, c, ask, activity, true)
    }

    fn start_as(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        ask: Ask,
        activity: Id,
        members_only: bool,
    ) -> R<()> {
        let Some(l) = self.live.get(&activity) else {
            return refuse("activity-missing", show(activity));
        };
        if !l.node.members.iter().any(|m| m.soul == ask.soul) {
            return refuse("not-a-member", show(ask.soul));
        }
        if l.node.state == State::Started {
            return refuse("activity-started", show(activity));
        }
        if ask.at >= l.node.expires {
            return refuse("activity-expired", show(activity));
        }
        let kind = &self.kinds[&l.kind];
        // #6373: each role needs its `least` members (none for an optional role).
        let open: Vec<&str> = kind
            .roles
            .iter()
            .filter(|r| l.node.members.iter().filter(|m| m.role == r.name).count() < r.least)
            .map(|r| r.name.as_str())
            .collect();
        if !open.is_empty() {
            return refuse("roles-unfilled", open.join(", "));
        }
        if members_only {
            let audience = l.audience;
            self.write(
                tree,
                activity,
                audience,
                ask,
                "souls:activity-started",
                vec![
                    Change::Set {
                        node: activity,
                        field: F_STATE,
                        to: Value::Uint(2),
                        by: None,
                    },
                    Change::Set {
                        node: activity,
                        field: F_MEMBER_SCOPE,
                        to: Value::Uint(1),
                        by: None,
                    },
                ],
            )?;
            self.live
                .get_mut(&activity)
                .expect("validated activity")
                .node
                .state = State::Started;
            self.member_scopes.insert(activity);
            return Ok(());
        }
        for m in &l.node.members {
            if let Some(other) = self.holds_of(&l.kind).get(&m.body) {
                return refuse(
                    "body-in-activity",
                    format!("{} is held by {}", show(m.body), show(*other)),
                );
            }
        }
        let shapes: Vec<_> = l
            .node
            .members
            .iter()
            .map(|m| {
                let role = kind.role(&m.role).expect("a member's role");
                (m.body, shape_of(kind, role, l.bound))
            })
            .collect();
        for (body, shape) in &shapes {
            let Some(claims) = c.claims(*body) else {
                return refuse("body-unknown", show(*body));
            };
            claims.plan(Driver::MAX, shape).map_err(|r| Refusal {
                name: r.name,
                detail: format!("{}: {}", show(*body), r.detail),
            })?;
        }
        let mut drivers = BTreeMap::new();
        for (body, shape) in &shapes {
            match c.claim(*body, shape) {
                Ok(d) => {
                    drivers.insert(*body, d);
                }
                Err(r) => {
                    for (b, d) in drivers {
                        let _ = c.release(b, d);
                    }
                    return Err(r);
                }
            }
        }
        let (audience, kind) = (l.audience, l.kind.clone());
        let set = Change::Set {
            node: activity,
            field: F_STATE,
            to: Value::Uint(2),
            by: None,
        };
        if let Err(r) = self.write(
            tree,
            activity,
            audience,
            ask,
            "souls:activity-started",
            vec![set],
        ) {
            for (b, d) in drivers {
                let _ = c.release(b, d);
            }
            return Err(r);
        }
        for body in drivers.keys() {
            self.hold(&kind, *body, activity);
        }
        if let Some(l) = self.live.get_mut(&activity) {
            l.node.state = State::Started;
            l.drivers = drivers;
        }
        self.begun.push(activity);
        self.to_face.push(activity);
        self.mark_places(activity, None);
        Ok(())
    }

    /// Whether a bound activity's thing is gone from `tree` (B10: a creator's edit removed it, and the activity's node
    /// and links with it).
    pub fn stranded(&self, tree: &Tree) -> bool {
        self.live
            .values()
            .any(|l| l.bound && tree.handle(l.under).is_none())
    }

    /// Every bound activity whose thing is gone from `tree` (B10: a creator's edit removed it, and the tree took the
    /// activity's node and links with it) forgotten, its members' claims let go, and each member told by name at
    /// its body ([`ENDED`], why [`THING_GONE`]), acted and caused by the world. Its members are free at once: they may
    /// act, offer and join again. Returns the activities forgotten.
    pub fn release_gone(&mut self, tree: &mut Tree, c: &mut Controller, at: Micros) -> Vec<Id> {
        let gone: Vec<Id> = self
            .live
            .iter()
            .filter(|(_, l)| l.bound && tree.handle(l.under).is_none())
            .map(|(a, _)| *a)
            .collect();
        for a in &gone {
            let Some(l) = self.live.get(a) else { continue };
            let members: Vec<Id> = l.node.members.iter().map(|m| m.body).collect();
            for (b, d) in l.drivers.clone() {
                let _ = c.release(b, d);
            }
            self.forgotten(*a);
            for body in members {
                let Some(audience) = tree
                    .handle(body)
                    .and_then(|h| tree.node(h))
                    .map(|n| n.audience())
                else {
                    continue;
                };
                let fields =
                    BTreeMap::from([(1, a.to_value()), (2, Value::Text(name(THING_GONE)))]);
                let by = (at, Actor::World, Cause::World);
                if let Err(r) = self.emit(tree, body, audience, by, ENDED, fields, Vec::new()) {
                    eprintln!("an activity's end was not told to {}: {r}", show(body));
                }
            }
        }
        gone
    }

    /// When the next unstarted activity no offer or pair waits on expires ([`Activities::expire`]): a sleeping world
    /// wakes for it.
    pub fn next_expiry(&self) -> Option<Micros> {
        self.live
            .iter()
            .filter(|(a, l)| self.lapses(**a, l, Micros::MAX))
            .map(|(_, l)| l.node.expires)
            .min()
    }

    /// Whether an unstarted activity no offer or pair waits on is past its expiry at `now` ([`Activities::expire`]).
    pub fn expiring(&self, now: Micros) -> bool {
        self.live.iter().any(|(a, l)| self.lapses(*a, l, now))
    }

    fn lapses(&self, a: Id, l: &Live, now: Micros) -> bool {
        l.node.state == State::Proposed
            && l.node.expires <= now
            && !self.offers.open.contains_key(&a)
            && !self.offers.pairs.contains_key(&a)
    }

    /// Ends every unstarted activity past its expiry that no offer or pair waits on (B10): a proposal nobody started,
    /// or an offer or waiting pair whose offer did not survive a restart (offers are not restored). Its node goes with
    /// its memberships and its members' role links, in one part acted and caused by the world, event [`EXPIRED`].
    pub fn expire(&mut self, tree: &mut Tree, now: Micros) -> Vec<Id> {
        let due: Vec<Id> = self
            .live
            .iter()
            .filter(|(a, l)| self.lapses(**a, l, now))
            .map(|(a, _)| *a)
            .collect();
        for a in &due {
            let Some(l) = self.live.get(a) else { continue };
            let audience = l.audience;
            let mut changes: Vec<Change> = l
                .node
                .members
                .iter()
                .map(|m| Change::Unlink { link: m.link })
                .collect();
            changes.push(Change::Remove { node: *a });
            let bound = self.role_unlinks(tree, *a);
            let fields = BTreeMap::from([(1, a.to_value())]);
            let by = (now, Actor::World, Cause::World);
            match self.emit_with(tree, *a, audience, by, EXPIRED, fields, changes, bound) {
                Ok(()) => self.forgotten(*a),
                Err(r) => eprintln!("an expired activity {} did not end: {r}", show(*a)),
            }
        }
        due
    }

    /// Every activity running, by id (0.135 C3: worldd finds the loads riding them after a restart).
    pub fn ids(&self) -> Vec<Id> {
        self.live.keys().copied().collect()
    }

    /// The world's word that a carry in `activity` broke off and `load` was set down where it was, and `why`
    /// (`souls:partner-left`, `souls:carriers-apart`, `souls:world-restarted`, C7's `souls:carry-blocked`):
    /// `souls:carry-set-down`, `{1: activity, 2: load, 3: why}`, to the activity's audience, acted and caused as `by`
    /// says (0.135 C3).
    pub fn carry_set_down(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        load: Id,
        why: &'static str,
        by: (Micros, Actor, Cause),
    ) -> R<()> {
        self.carry_set_down_with(tree, activity, load, why, by, BTreeMap::new())
    }

    /// [`Activities::carry_set_down`] with the fields `more` after its three (worldd #5441: who was off its place).
    pub fn carry_set_down_with(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        load: Id,
        why: &'static str,
        by: (Micros, Actor, Cause),
        more: BTreeMap<u64, Value>,
    ) -> R<()> {
        let audience = self
            .live
            .get(&activity)
            .map_or(Audience::Everyone, |l| l.audience);
        let mut fields = BTreeMap::from([
            (1, activity.to_value()),
            (2, load.to_value()),
            (3, Value::Text(name(why))),
        ]);
        for (n, v) in more {
            fields.entry(n).or_insert(v);
        }
        let node = if tree.handle(activity).is_some() {
            activity
        } else {
            load
        };
        self.emit(
            tree,
            node,
            audience,
            by,
            "souls:carry-set-down",
            fields,
            Vec::new(),
        )
    }

    /// The world's word of the way `activity`'s carriers walk `load` (0.135 R2: one that turns it, found at the lift):
    /// `souls:carry-way`, `{1: activity, 2: load, 3: [[front x, front z, back x, back z], ...]}`, each pose where its
    /// front and back carriers stand on the open ground's plan, µm, the first where they stand at the lift.
    pub fn carry_way(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        load: Id,
        way: &[carry::turn::Ends],
        by: (Micros, Actor, Cause),
    ) -> R<()> {
        let audience = self
            .live
            .get(&activity)
            .map_or(Audience::Everyone, |l| l.audience);
        let num = |v: i64| {
            u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
        };
        let poses = way
            .iter()
            .map(|(f, b)| Value::Array(vec![num(f[0]), num(f[1]), num(b[0]), num(b[1])]))
            .collect();
        let fields = BTreeMap::from([
            (1, activity.to_value()),
            (2, load.to_value()),
            (3, Value::Array(poses)),
        ]);
        self.emit(
            tree,
            activity,
            audience,
            by,
            "souls:carry-way",
            fields,
            Vec::new(),
        )
    }

    /// The world's word of who holds which grip of `activity`'s load, and the same kept on its node (#5067:
    /// [`carry::grips`]): `souls:carry-grips` with `holds`' fields, and its field [`carry::grips::F_GRIPS`] set to them,
    /// in one effect at the activity's node, to its audience, acted and caused as `by` says.
    pub fn carry_grips(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        holds: &carry::grips::Holds,
        by: (Micros, Actor, Cause),
    ) -> R<()> {
        let audience = self
            .live
            .get(&activity)
            .map_or(Audience::Everyone, |l| l.audience);
        let fields = holds.fields(activity)?;
        let set = Change::Set {
            node: activity,
            field: carry::grips::F_GRIPS,
            to: Value::Map(fields.clone()),
            by: None,
        };
        self.emit(
            tree,
            activity,
            audience,
            by,
            carry::grips::GRIPS,
            fields,
            vec![set],
        )
    }

    /// The world's word that `load`, held by `activity`, was kept as it stands, and `why` (0.135 A2: its last holder
    /// left and setting it down would leave a joined part hanging): `souls:hold-kept`, `{1: activity, 2: load, 3: why}`,
    /// as [`Activities::carry_set_down`] says it.
    pub fn hold_kept(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        load: Id,
        why: &'static str,
        by: (Micros, Actor, Cause),
    ) -> R<()> {
        self.load_word(tree, activity, load, "souls:hold-kept", why, by)
    }

    /// The world's word that crew `activity` keeps holding `load` up because member `missing` (a Soul) is gone and
    /// letting go would drop it (#5378): `souls:hold-kept`, `{1: activity, 2: load, 3: souls:member-gone, 4: the Soul
    /// missing}`.
    pub fn hold_kept_missing(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        load: Id,
        missing: Id,
        by: (Micros, Actor, Cause),
    ) -> R<()> {
        let audience = self
            .live
            .get(&activity)
            .map_or(Audience::Everyone, |l| l.audience);
        let fields = BTreeMap::from([
            (1, activity.to_value()),
            (2, load.to_value()),
            (3, Value::Text(name(MEMBER_GONE))),
            (4, missing.to_value()),
        ]);
        self.emit(
            tree,
            activity,
            audience,
            by,
            "souls:hold-kept",
            fields,
            Vec::new(),
        )
    }

    /// The world's word that member `body` of Soul `soul` was taken out of `activity`, its Soul's client away since
    /// `since` (#5378, [`MEMBER_GONE`]), said to `audience` at the activity's node, or at the body when the node went
    /// with the member.
    #[allow(clippy::too_many_arguments)]
    pub fn member_gone(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        audience: Audience,
        body: Id,
        soul: Id,
        since: Micros,
        by: (Micros, Actor, Cause),
    ) -> R<()> {
        let fields = BTreeMap::from([
            (1, activity.to_value()),
            (2, body.to_value()),
            (3, soul.to_value()),
            (4, Value::Uint(u64::try_from(since).unwrap_or(0))),
        ]);
        let node = if tree.handle(activity).is_some() {
            activity
        } else {
            body
        };
        self.emit(tree, node, audience, by, MEMBER_GONE, fields, Vec::new())
    }

    /// Ends kept hold `activity` (0.135 A2: its last holder left the world and its part was kept as it stood), as
    /// another crew holds, takes or unseats its part: its node is removed, caused and acted as `ask` says
    /// (`souls:hold-ended`), and it is forgotten here. Nothing else is held by it: its members' bodies are gone.
    pub fn forget(&mut self, tree: &mut Tree, activity: Id, ask: Ask) -> R<()> {
        let audience = self
            .live
            .get(&activity)
            .map_or(Audience::Everyone, |l| l.audience);
        self.write(
            tree,
            activity,
            audience,
            ask,
            "souls:hold-ended",
            vec![Change::Remove { node: activity }],
        )?;
        self.forgotten(activity);
        Ok(())
    }

    /// Forgets `activity`, whose node is gone (0.135 A2: a kept hold removed with its part's set-down).
    pub fn forgotten(&mut self, activity: Id) {
        self.live.remove(&activity);
        self.unreadable.remove(&activity);
        self.unknown.remove(&activity);
        self.member_scopes.remove(&activity);
        self.offers.open.remove(&activity);
        if self.offers.pairs.remove(&activity).is_some() {
            for q in self.offers.queues.values_mut() {
                q.retain(|p| *p != activity);
            }
        }
        self.offers.why.remove(&activity);
        self.offers.timers.retain(|_, a| *a != activity);
        self.beats.remove(&activity);
        self.ending.remove(&activity);
        self.begun.retain(|a| *a != activity);
        self.holding.retain(|_, a| *a != activity);
        self.talking.retain(|_, a| *a != activity);
        self.stalled.retain(|(a, _)| *a != activity);
        self.placing.remove(&activity);
        self.again.retain(|(a, _)| *a != activity);
        self.frames.remove(&activity);
        self.stands.remove(&activity);
        self.closing.remove(&activity);
        self.shifted.remove(&activity);
        self.leaders.remove(&activity);
    }

    /// A step authorized by a current membership: the body's join is the cause, even for a world-started walk.
    #[allow(clippy::too_many_arguments)]
    pub fn member_step(
        &mut self,
        tree: &mut Tree,
        ask: Ask,
        activity: Id,
        body: Id,
        verb: &'static str,
        target: Id,
        point: Option<Vec3>,
    ) -> R<()> {
        let live = self.live.get(&activity).ok_or_else(|| Refusal {
            name: "activity-missing",
            detail: show(activity),
        })?;
        if !live
            .node
            .members
            .iter()
            .any(|m| m.body == body && m.soul == ask.soul && m.intent == ask.intent)
        {
            return refuse("not-a-member", show(body));
        }
        if live.node.state != State::Started {
            return refuse("activity-not-started", show(activity));
        }
        let audience = live.audience;
        let mut fields = BTreeMap::from([
            (1, activity.to_value()),
            (2, body.to_value()),
            (3, Value::Text(name(verb))),
            (4, target.to_value()),
        ]);
        if let Some(p) = point {
            fields.insert(
                5,
                Value::Array(
                    [p.x, p.y, p.z]
                        .into_iter()
                        .map(|n| {
                            u64::try_from(n)
                                .map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
                        })
                        .collect(),
                ),
            );
        }
        self.emit(
            tree,
            activity,
            audience,
            (ask.at, Actor::Soul(ask.soul), Cause::Intent(ask.intent)),
            "souls:member-step",
            fields,
            Vec::new(),
        )
    }

    /// A started activity's current reason it cannot advance; public evidence, never a script cursor. An empty reason
    /// says it waits no more. `tested` (#8717): what the refusal was tested against, where it states that, in the
    /// record's own fields ([`wait_record`]). `kept`: the same record is written on the activity's node
    /// ([`F_MEMBER_WAIT`]) in this effect, for a membership scope's own work.
    pub fn member_wait(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        now: Micros,
        reason: &Refusal,
        tested: Option<Tested>,
        kept: bool,
    ) -> R<()> {
        let live = self.live.get(&activity).ok_or_else(|| Refusal {
            name: "activity-missing",
            detail: show(activity),
        })?;
        // An empty reason takes the wait back, whatever the activity's state: a field never outlives its wait.
        if live.node.state != State::Started && !reason.name.is_empty() {
            return refuse("activity-not-started", show(activity));
        }
        let record = wait_record(reason, tested);
        let mut fields = BTreeMap::from([
            (1, activity.to_value()),
            (2, Value::Bytes(reason.name.as_bytes().to_vec())),
            (3, Value::Bytes(reason.detail.as_bytes().to_vec())),
        ]);
        fields.extend(record.iter().map(|(k, v)| (*k, v.clone())));
        let changes = match kept {
            true => vec![Change::Set {
                node: activity,
                field: F_MEMBER_WAIT,
                to: Value::Map(record),
                by: None,
            }],
            false => Vec::new(),
        };
        self.emit(
            tree,
            activity,
            live.audience,
            (now, Actor::World, Cause::World),
            "souls:member-waiting",
            fields,
            changes,
        )
    }

    /// The world's word `event` about `load`, held by `activity`, and `why`: `{1: activity, 2: load, 3: why}`, as
    /// [`Activities::carry_set_down`] says it (0.135 C5: `souls:carry-going-on`, a side carrier left).
    pub fn load_word(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        load: Id,
        event: &'static str,
        why: &'static str,
        by: (Micros, Actor, Cause),
    ) -> R<()> {
        let audience = self
            .live
            .get(&activity)
            .map_or(Audience::Everyone, |l| l.audience);
        let fields = BTreeMap::from([
            (1, activity.to_value()),
            (2, load.to_value()),
            (3, Value::Text(name(why))),
        ]);
        let node = if tree.handle(activity).is_some() {
            activity
        } else {
            load
        };
        self.emit(tree, node, audience, by, event, fields, Vec::new())
    }

    /// The world's word that crew `activity` keeps holding `load` (#7250, #7259): breaking its carry off (`why`, its
    /// break-off's name; by member `leaver`'s leave, when one) would set the load down where the bodies `in_way` stand,
    /// none of them holding it. `souls:set-down-waiting`, `{1: activity, 2: load, 3: edit.would-bury, 4: why, 5:
    /// [in_way], 6: leaver, 7: [x, z]}`, said at the crew's node to its audience. Field 7 (#7270): the load is not kept
    /// but set down that far aside on the plan, µm, on the nearest clear ground (a carrier gone from the world).
    #[allow(clippy::too_many_arguments)]
    pub fn set_down_waiting(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        load: Id,
        why: &'static str,
        what: (Option<Id>, Option<[i64; 2]>),
        in_way: &BTreeSet<Id>,
        by: (Micros, Actor, Cause),
    ) -> R<()> {
        let rule = replica::edit::BURIES;
        self.set_down_waiting_for(tree, activity, load, (rule, why), what, in_way, by)
    }

    /// [`Activities::set_down_waiting`] for the safety rule `rule` (field 3), the one its landing was refused by
    /// (#7353: `edit.would-cut-off`, the bodies `in_way` those it would cut off).
    #[allow(clippy::too_many_arguments)]
    pub fn set_down_waiting_for(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        load: Id,
        (rule, why): (&'static str, &'static str),
        (leaver, aside): (Option<Id>, Option<[i64; 2]>),
        in_way: &BTreeSet<Id>,
        by: (Micros, Actor, Cause),
    ) -> R<()> {
        let audience = self
            .live
            .get(&activity)
            .map_or(Audience::Everyone, |l| l.audience);
        let mut fields = BTreeMap::from([
            (1, activity.to_value()),
            (2, load.to_value()),
            (3, Value::Bytes(rule.as_bytes().to_vec())),
            (4, Value::Text(name(why))),
            (
                5,
                Value::Array(in_way.iter().map(|b| b.to_value()).collect()),
            ),
        ]);
        if let Some(leaver) = leaver {
            fields.insert(6, leaver.to_value());
        }
        if let Some(xz) = aside {
            let int = |v: i64| {
                u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
            };
            fields.insert(7, Value::Array(xz.map(int).to_vec()));
        }
        let node = if tree.handle(activity).is_some() {
            activity
        } else {
            load
        };
        self.emit(
            tree,
            node,
            audience,
            by,
            "souls:set-down-waiting",
            fields,
            Vec::new(),
        )
    }

    /// The world's word of a lift's or a set-down's track on `activity`'s node (#5067, [`carry::Hoist`]):
    /// `souls:carry-track`, `{1: activity, 2: load, 3: phase, 4: t0, 5: t1, 6: why}`, said at the node. `phase` is
    /// `souls:lift` (the track begins at t0 and ends at t1), `souls:lifted` (it ended: the load in its carriers'
    /// hands), `souls:lift-cancelled` (it ended before t1, `why` naming the cause; a set-down back to where the load
    /// lay begins at once), `souls:set-down` (a set-down's track begins, `why` naming a carry that broke off) or
    /// `souls:released` (it ended: the load at rest, out of the crew's slot). Times are µs of world time.
    #[allow(clippy::too_many_arguments)]
    pub fn carry_track(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        load: Id,
        phase: &'static str,
        (t0, t1): (Micros, Micros),
        why: Option<&'static str>,
        by: (Micros, Actor, Cause),
    ) -> R<()> {
        let audience = self
            .live
            .get(&activity)
            .map_or(Audience::Everyone, |l| l.audience);
        let time = |t: Micros| Value::Uint(u64::try_from(t).unwrap_or(0));
        let mut fields = BTreeMap::from([
            (1, activity.to_value()),
            (2, load.to_value()),
            (3, Value::Text(name(phase))),
            (4, time(t0)),
            (5, time(t1)),
        ]);
        if let Some(why) = why {
            fields.insert(6, Value::Text(name(why)));
        }
        let node = if tree.handle(activity).is_some() {
            activity
        } else {
            load
        };
        self.emit(
            tree,
            node,
            audience,
            by,
            "souls:carry-track",
            fields,
            Vec::new(),
        )
    }

    /// The bodies of the activities started since [`Activities::begin_moves`] last ran: whom their moves reach.
    pub fn beginning(&self) -> Vec<Id> {
        self.begun
            .iter()
            .chain(self.dancing().iter())
            .filter_map(|a| self.live.get(a))
            .flat_map(|l| l.node.members.iter().map(|m| m.body))
            .collect()
    }

    /// Who turns to face its activity's middle (#423), read once. The members of an activity whose
    /// roles say nowhere to stand (a conversation; a follow apart) turn as it begins, and again whenever
    /// another joins it (a group's later accept), so two face each other (trial of 25 Nov: two Souls talking faced
    /// different ways) and a group of three or more faces its middle. A member of an activity with places that is left
    /// where it stands ([`Activities::pending_places`]) faces the activity's middle. Members given places face as their
    /// stands say (0.135 G3). A member whose role says `turns: false` (#6373: hands on a load) is never turned.
    pub fn turns(&mut self) -> Vec<Turn> {
        let to_face = std::mem::take(&mut self.to_face);
        let unplaced = std::mem::take(&mut self.unplaced);
        let bodies = |l: &Live| -> Vec<Id> { l.node.members.iter().map(|m| m.body).collect() };
        let mut seen = BTreeSet::new();
        let mut out = Vec::new();
        for a in &to_face {
            let Some(l) = self.live.get(a).filter(|_| seen.insert(*a)) else {
                continue;
            };
            let kind = &self.kinds[&l.kind];
            // #6373: a member of a role that says it does not turn (hands on a load) is not turned.
            let turning = turners(kind, l);
            if kind.follows.is_none()
                && !kind.places_anyone()
                && l.node.members.len() > 1
                && !turning.is_empty()
            {
                out.push(Turn {
                    bodies: turning,
                    members: bodies(l),
                    middle: None,
                });
            }
        }
        for (a, body) in unplaced {
            if let Some(l) = self
                .live
                .get(&a)
                .filter(|l| turners(&self.kinds[&l.kind], l).contains(&body))
            {
                let middle = self.frames.get(&a).copied().flatten();
                out.push(Turn {
                    bodies: vec![body],
                    members: bodies(l),
                    middle: middle.map(|(n, f)| (n, f.origin)),
                });
            }
        }
        out
    }

    /// The started activities whose moves go on the beat (0.134 T3).
    fn dancing(&self) -> Vec<Id> {
        self.live
            .iter()
            .filter(|(_, l)| l.node.state == State::Started && self.kinds[&l.kind].beat)
            .map(|(a, _)| *a)
            .collect()
    }

    /// The roles' moves of the activities started since the last call (0.134 T1): each member whose role names a move
    /// of `library` aims it at the other member through [`Activities::aim`], at `at`, and its record goes out for
    /// viewers as a form's move does (`souls:form-move`: 1 the activity, 2 the body, 3 the record, its texts as
    /// bytes). A move refused (unknown, out of reach, its claims held) is left out and the member plays its role
    /// without it; the refusals come back, by body.
    #[allow(clippy::too_many_arguments)]
    pub fn begin_moves(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        moves: &mut Moves,
        due: &mut DueList,
        mint: &mut Minter,
        library: &[Move],
        geo: &impl Reach,
        line: &Timeline,
        at: Micros,
    ) -> Vec<(Id, Refusal)> {
        let mut refused = Vec::new();
        let mut waiting = Vec::new();
        for activity in std::mem::take(&mut self.begun) {
            let Some(l) = self.live.get(&activity) else {
                continue;
            };
            let kind = &self.kinds[&l.kind];
            if kind.beat {
                continue;
            }
            // 0.135 G3: the moves begin once every member has taken its place.
            if self.placing.get(&activity).is_some_and(|p| !p.is_empty()) {
                waiting.push(activity);
                continue;
            }
            let audience = l.audience;
            let aims: Vec<(Member, Option<Id>, Name)> = l
                .node
                .members
                .iter()
                .filter_map(|m| {
                    let mv = kind.role(&m.role)?.mv.clone()?;
                    Some((m.clone(), l.move_target(kind, m.body), mv))
                })
                .collect();
            // A touch whose moves all end by themselves ends with them ([`Activities::finish`]); one that holds (T2's
            // hands) lasts until a member leaves.
            let mut held_any = false;
            let touches = !aims.is_empty();
            for (m, other, mv) in aims {
                let Some(found) = library.iter().find(|x| x.name == mv) else {
                    refused.push((
                        m.body,
                        Refusal {
                            name: "move-unknown",
                            detail: mv.as_str().to_owned(),
                        },
                    ));
                    continue;
                };
                let Some(target) = other else {
                    continue;
                };
                // #5608: the member's hands that hold nothing, so a role's one-hand move (a handshake) is given its
                // declared hand or an empty one, as a form's move is.
                let empty: Vec<Name> = c
                    .claims(m.body)
                    .map(|b| {
                        let all = crate::slots::hands::hands(b.family());
                        crate::slots::hands::free_hands(tree, &self.rules, m.body, &all)
                    })
                    .unwrap_or_default()
                    .into_iter()
                    .map(|h| h.resource)
                    .collect();
                let aimed = self
                    .aim_with_empty(c, moves, due, mint, geo, m.body, found, target, at, &empty);
                let n = match aimed {
                    Ok(n) => n,
                    Err(r) => {
                        refused.push((m.body, r));
                        continue;
                    }
                };
                let Some(r) = moves.record(n) else {
                    continue;
                };
                held_any |= r.ends.contains(&Micros::MAX);
                let fields = BTreeMap::from([
                    (1, activity.to_value()),
                    (2, m.body.to_value()),
                    (3, as_bytes(r.to_value())),
                ]);
                let by = (at, Actor::Soul(m.soul), Cause::Intent(m.intent));
                if let Err(r) =
                    self.emit(tree, activity, audience, by, FORM_MOVE, fields, Vec::new())
                {
                    refused.push((m.body, r));
                }
            }
            if touches && !held_any {
                self.ending.insert(activity);
            }
        }
        self.begun.extend(waiting);
        for activity in self.dancing() {
            // 0.135 G3: a dance's first beat is set once every member has taken its place; one who joins later
            // starts on the next beat after it has.
            let placing = self.placing.get(&activity).cloned().unwrap_or_default();
            if !placing.is_empty() && !self.beats.contains_key(&activity) {
                continue;
            }
            let first = *self
                .beats
                .entry(activity)
                .or_insert_with(|| first_beat(line, at));
            // A move that has ended is no longer the member's (#6481: a member of a shape waits for its own to end
            // before it takes its place again, `pending_places`).
            if let Some(l) = self.live.get_mut(&activity) {
                l.moves.retain(|_, n| moves.record(*n).is_some());
            }
            let l = &self.live[&activity];
            let (kind, audience) = (&self.kinds[&l.kind], l.audience);
            // #6491: in pairs, a member's move is aimed at its partner once both have taken their places; one with no
            // partner waits for the next to join. Otherwise it is aimed at its own body.
            let due_now: Vec<(Member, Name, Id)> = l
                .node
                .members
                .iter()
                .filter(|m| {
                    l.moves
                        .get(&m.body)
                        .is_none_or(|n| moves.record(*n).is_none())
                        && !self.stalled.contains(&(activity, m.body))
                        && !placing.contains(&m.body)
                })
                .filter_map(|m| {
                    let mv = kind.role(&m.role)?.mv.clone()?;
                    let target = l
                        .move_target(kind, m.body)
                        .filter(|p| !placing.contains(p))?;
                    Some((m.clone(), mv, target))
                })
                .collect();
            let start = if at <= first {
                first
            } else {
                on_beat(line, at)
            };
            for (m, mv, target) in due_now {
                if let Some(l) = self.live.get_mut(&activity) {
                    l.moves.remove(&m.body);
                }
                let found = library.iter().find(|x| x.name == mv);
                let aimed = match found {
                    Some(f) => self.aim(c, moves, due, mint, geo, m.body, f, target, start),
                    None => refuse("move-unknown", mv.as_str()),
                };
                let n = match aimed {
                    Ok(n) => n,
                    Err(r) => {
                        self.stalled.insert((activity, m.body));
                        refused.push((m.body, r));
                        continue;
                    }
                };
                let Some(r) = moves.record(n) else {
                    continue;
                };
                let fields = BTreeMap::from([
                    (1, activity.to_value()),
                    (2, m.body.to_value()),
                    (3, as_bytes(r.to_value())),
                ]);
                let by = (at, Actor::Soul(m.soul), Cause::Intent(m.intent));
                if let Err(r) =
                    self.emit(tree, activity, audience, by, FORM_MOVE, fields, Vec::new())
                {
                    refused.push((m.body, r));
                }
            }
        }
        refused
    }

    /// Ends each touch whose moves have all ended (0.134 T1: a handshake, a hug, a high-five): every member leaves it,
    /// as its own `activity:leave` would (caused by the intent that joined it, at `at`), so its role claims are let
    /// go and both arms are free for the next act or the next touch. Returns the leaves refused, by body.
    #[allow(clippy::too_many_arguments)]
    pub fn finish(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        moves: &mut Moves,
        due: &mut DueList,
        mint: &mut Minter,
        at: Micros,
    ) -> Vec<(Id, Refusal)> {
        let done: Vec<Id> = self
            .ending
            .iter()
            .filter(|a| {
                self.live
                    .get(a)
                    .is_none_or(|l| l.moves.values().all(|n| moves.record(*n).is_none()))
            })
            .copied()
            .collect();
        let mut refused = Vec::new();
        for activity in done {
            self.ending.remove(&activity);
            let members = self
                .live
                .get(&activity)
                .map(|l| l.node.members.clone())
                .unwrap_or_default();
            for m in members {
                let ask = Ask {
                    soul: m.soul,
                    intent: m.intent,
                    at,
                };
                if let Err(r) = self.leave(tree, c, moves, due, mint, ask, m.body, activity) {
                    refused.push((m.body, r));
                }
            }
        }
        refused
    }

    /// Whether a touch that ends with its moves is waiting for them to end.
    pub fn finishing(&self) -> bool {
        !self.ending.is_empty()
    }

    /// Marks every member of `activity` (or only `only`) whose role says where it stands, or stands in a shape (#6481), as
    /// still to take its place (0.135 G3).
    pub(crate) fn mark_places(&mut self, activity: Id, only: Option<Id>) {
        let Some(l) = self.live.get(&activity) else {
            return;
        };
        let kind = &self.kinds[&l.kind];
        let bodies: BTreeSet<Id> = l
            .node
            .members
            .iter()
            .filter(|m| only.is_none_or(|b| b == m.body))
            .filter(|m| kind.role(&m.role).is_some_and(|r| kind.placed(r)))
            .map(|m| m.body)
            .collect();
        if !bodies.is_empty() {
            let placing = self.placing.entry(activity).or_default();
            // #6481: one still on its way to an earlier place is given the new one when that walk ends.
            self.again.extend(
                bodies
                    .iter()
                    .filter(|b| placing.contains(b))
                    .map(|b| (activity, *b)),
            );
            placing.extend(bodies);
        }
    }

    /// The places still to take (0.135 G3): `(activity, body, Soul, node, point, facing)`, the point in the axes of
    /// the node its members stand on. `at` is where a body stands: its node and its position there
    /// (`sim::index::place_of`). An activity's frame is set once, from where its members stand, and only when they
    /// all stand on one node; otherwise, or when the frame cannot be set, every member keeps where it stands and is
    /// taken as placed, as is a member on another node than the frame's, farther from its middle than its role's
    /// `within` (in a shape, that far beyond the shape's reach at the count now), or with no stand left in its role. A
    /// member
    /// keeps the stand it is given; one given a stand later takes the first of its role no other member holds. A member
    /// in a shape (#6481) takes the place [`places::in_shapes`] gives it for the count now; on the beat, they all wait
    /// until every move among them has ended, then walk together. `size` is a body's size: a shape is spaced by its
    /// members' rooms (#7081). `still` gives the bodies at rest by an activity, on a node, each with where it stands
    /// and its size: a shape that closes up after a leave moves its frame off those that are not its members (#7111,
    /// [`places::clear_of`]), and only where `stand_at` says no fewer of its members could stand on their places (a
    /// body, a node and a point: whether the body may stand there and reach it).
    pub fn pending_places(
        &mut self,
        at: impl Fn(Id) -> Option<(Id, Vec3)>,
        size: impl Fn(Id) -> Size,
        still: impl Fn(Id, Id) -> Vec<(Id, Vec3, Size)>,
        mut stand_at: impl FnMut(Id, Id, Vec3) -> bool,
    ) -> Vec<(Id, Id, Id, Id, Vec3, Quat)> {
        let live = &self.live;
        self.placing.retain(|a, _| live.contains_key(a));
        let mut out = Vec::new();
        let mut none = Vec::new();
        for (activity, bodies) in &self.placing {
            if bodies.is_empty() {
                continue;
            }
            let Some(l) = self.live.get(activity) else {
                continue;
            };
            let kind = &self.kinds[&l.kind];
            // #6481: the members in a shape take the places it has for their count now, by their order.
            let arranged: Vec<_> = l
                .node
                .members
                .iter()
                .map(|m| {
                    let r = kind.role(&m.role);
                    (r.map(|r| &r.name), r.and_then(|r| kind.arranged(r)))
                })
                .collect();
            // #6491: in pairs, each member stands at its pair's place, which no join or leave of another moves.
            // #7081: any other shape is spaced by its members' rooms.
            let in_shape = match kind.paired() {
                Some(a) => places::in_pairs(&l.node, a),
                None => {
                    let sizes: Vec<Size> = l.node.members.iter().map(|m| size(m.body)).collect();
                    places::in_shapes(&arranged, &sizes)
                }
            };
            // How far the shape reaches from its middle at the count now: a member in it is walked from within its
            // role's `within` beyond that (a ring of thirty is wider than a small ring's `within`).
            let reach = in_shape
                .iter()
                .flatten()
                .map(|(p, _)| (i128::from(p.x).pow(2) + i128::from(p.z).pow(2)).isqrt())
                .max()
                .map_or(0, |r| i64::try_from(r).unwrap_or(i64::MAX));
            // Each member's stand: the one it holds, else the first of its role no other member holds.
            let held = self.stands.entry(*activity).or_default();
            let mut stands = Vec::new();
            for (i, m) in l.node.members.iter().enumerate() {
                if arranged[i].1.is_some() {
                    stands.push((m.clone(), in_shape[i], reach));
                    continue;
                }
                let role = kind.role(&m.role).map_or(&[][..], |r| r.stands.as_slice());
                let k = match held.get(&m.body) {
                    Some(k) => Some(*k),
                    None if bodies.contains(&m.body) => {
                        let taken: BTreeSet<usize> = l
                            .node
                            .members
                            .iter()
                            .filter(|o| o.role == m.role)
                            .filter_map(|o| held.get(&o.body).copied())
                            .collect();
                        let k = (0..role.len()).find(|k| !taken.contains(k));
                        if let Some(k) = k {
                            held.insert(m.body, k);
                        }
                        k
                    }
                    None => None,
                };
                stands.push((m.clone(), k.and_then(|k| role.get(k).copied()), 0));
            }
            let mut frame = *self.frames.entry(*activity).or_insert_with(|| {
                let pos: Option<Vec<(Id, Vec3)>> =
                    l.node.members.iter().map(|m| at(m.body)).collect();
                let pos = pos?;
                let node = pos.first()?.0;
                if pos.iter().any(|p| p.0 != node) {
                    return None;
                }
                let first = stands
                    .iter()
                    .find_map(|(_, s, _)| s.map(|s| s.0))
                    .unwrap_or(Vec3::ZERO);
                let pts: Vec<Vec3> = pos.iter().map(|p| p.1).collect();
                places::Frame::of(&pts, first).ok().map(|f| (node, f))
            });
            // #6481: the members of a shape on the beat take their places together, once every move among them has
            // ended (a move may hold its legs; the next waits until they have): one left standing at rest while the
            // others walk holds the spot it stands on from their places (the spot tables, #5617).
            if kind.beat && kind.shaped() && bodies.iter().any(|b| l.moves.contains_key(b)) {
                continue;
            }
            // #7111: a shape that closed up after a leave keeps its places' room from bodies at rest that are not its
            // members (the leavers stay where they stood, on or beside its smaller places): its frame moves off them.
            if self.closing.remove(activity)
                && let Some((node, f)) = frame
            {
                let laid: Vec<(Id, Vec3)> = stands
                    .iter()
                    .filter_map(|(m, s, _)| {
                        let (p, yaw) = (*s)?;
                        Some((m.body, f.place(p, yaw).ok()?.0))
                    })
                    .collect();
                let sized: Vec<(Vec3, Size)> = laid.iter().map(|(b, p)| (*p, size(*b))).collect();
                let others: Vec<(Vec3, Size)> = still(*activity, node)
                    .into_iter()
                    .filter(|(b, _, _)| !l.node.members.iter().any(|m| m.body == *b))
                    .map(|(_, p, s)| (p, s))
                    .collect();
                let stood = |(dx, dz): (i64, i64)| {
                    laid.iter()
                        .filter(|(b, p)| stand_at(*b, node, Vec3::new(p.x + dx, p.y, p.z + dz)))
                        .count()
                };
                let (dx, dz) = places::clear_of(&sized, &others, f.origin, stood);
                if (dx, dz) != (0, 0) {
                    let o = f.origin;
                    let moved = places::Frame {
                        origin: Vec3::new(o.x + dx, o.y, o.z + dz),
                        yaw: f.yaw,
                    };
                    frame = Some((node, moved));
                    self.frames.insert(*activity, frame);
                    *self.shifted.entry(*activity).or_default() += places::len(dx, dz);
                }
            }
            let shifted = self.shifted.get(activity).copied().unwrap_or(0);
            for (m, s, reach) in stands {
                if !bodies.contains(&m.body) {
                    continue;
                }
                // On the frame's node, and near enough its middle where the role says how near (never walked from
                // far away); in a shape, that far beyond the shape's reach.
                let within = kind
                    .role(&m.role)
                    .and_then(|r| r.within)
                    .map(|w| w.saturating_add(reach).saturating_add(shifted));
                let place = frame.filter(|(node, f)| {
                    at(m.body).is_some_and(|(n, p)| {
                        let (dx, dz) = (i128::from(p.x - f.origin.x), i128::from(p.z - f.origin.z));
                        n == *node
                            && within.is_none_or(|w| dx * dx + dz * dz <= i128::from(w).pow(2))
                    })
                });
                match place
                    .zip(s)
                    .map(|((node, f), (p, yaw))| (node, f.place(p, yaw)))
                {
                    Some((node, Ok((p, q)))) => out.push((*activity, m.body, m.soul, node, p, q)),
                    _ => none.push((*activity, m.body)),
                }
            }
        }
        for (a, b) in none {
            self.placed(a, b);
            self.unplaced.push((a, b));
        }
        out
    }

    /// `body` has taken its place in `activity` (0.135 G3). One marked again on its way there (#6481) has taken an
    /// earlier place: it is still to take the one it was given since.
    pub fn placed(&mut self, activity: Id, body: Id) {
        if self.again.remove(&(activity, body)) {
            return;
        }
        if let Some(p) = self.placing.get_mut(&activity) {
            p.remove(&body);
        }
    }

    /// `body` is left off its place in `activity`, where it stands (#7044): something that stays keeps the place, and
    /// no further walk would move the member onto it. Its taking is over, as [`Activities::placed`], but it has not
    /// taken its place: it faces the activity's middle, as any member left where it stands ([`Activities::turns`]),
    /// and takes its place when the members are next marked (a join, a leave).
    pub fn left_off(&mut self, activity: Id, body: Id) {
        self.placed(activity, body);
        self.unplaced.push((activity, body));
    }

    /// `ask.soul` takes `body` out of `activity`. Always accepted: membership ends now, in the log, and the activity
    /// ends when its last member has left. Returns when the body is let go: now, or, in a move, at the move's next
    /// phase end or the kind's `leave_within`, whichever is first ([`Activities::fire`]). A body that is not a member
    /// is let go now and nothing is written.
    #[allow(clippy::too_many_arguments)]
    pub fn leave(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        moves: &mut Moves,
        due: &mut DueList,
        mint: &mut Minter,
        ask: Ask,
        body: Id,
        activity: Id,
    ) -> R<Micros> {
        // A hold (T2) lasts while both stay: when one leaves, the rest leave it too, so nobody is kept in a hold that
        // is over and the next hold between them starts.
        // 0.135 G2: a follow is over for both when either leaves, as a hold is.
        // #6491: in pairs, a hold is the pair's own: the partner's is let go and the partner stays, waiting for another.
        let holds = self.live.get(&activity).is_some_and(|l| {
            let kind = &self.kinds[&l.kind];
            l.node.members.iter().any(|m| m.body == body)
                && (kind.follows.is_some()
                    || kind.paired().is_none() && l.moves.values().any(|n| held(moves, *n)))
        });
        let at = self.leave_one(tree, c, moves, due, mint, ask, body, activity)?;
        if holds {
            let rest: Vec<Member> = self
                .live
                .get(&activity)
                .map(|l| l.node.members.clone())
                .unwrap_or_default();
            for m in rest {
                let theirs = Ask {
                    soul: m.soul,
                    intent: m.intent,
                    at: ask.at,
                };
                self.leave_one(tree, c, moves, due, mint, theirs, m.body, activity)?;
            }
        }
        Ok(at)
    }

    /// One member's leave ([`Activities::leave`]).
    #[allow(clippy::too_many_arguments)]
    fn leave_one(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        moves: &mut Moves,
        due: &mut DueList,
        mint: &mut Minter,
        ask: Ask,
        body: Id,
        activity: Id,
    ) -> R<Micros> {
        let Some(l) = self.live.get(&activity) else {
            return Ok(ask.at);
        };
        if !l.node.members.iter().any(|m| m.body == body) {
            return Ok(ask.at);
        }
        // #6491: in pairs, only the leaver's hold and its partner's are let go.
        let only = (self.kinds[&l.kind].paired().is_some())
            .then(|| BTreeSet::from_iter([Some(body), l.node.partner(body)].into_iter().flatten()));
        self.let_go(tree, c, moves, due, ask, activity, only.as_ref())?;
        let l = self.live.get(&activity).expect("live above");
        let Some(i) = l.node.members.iter().position(|m| m.body == body) else {
            return Ok(ask.at);
        };
        let mut node = l.node.clone();
        let member = node.members.remove(i);
        // #6491: two left alone pair up; the one that changes place walks to it.
        let closed = if self.kinds[&l.kind].paired().is_some() {
            node.close_pairs()
        } else {
            Vec::new()
        };
        let audience = l.audience;
        let within = self.kinds[&l.kind].leave_within;
        // B10: the role's link on the activity's thing goes with the membership.
        let bound: Vec<Bound> = self
            .role_unlink(tree, activity, &member)
            .into_iter()
            .collect();
        let mut changes = vec![Change::Unlink { link: member.link }];
        if node.members.is_empty() {
            changes.push(Change::Remove { node: activity });
        } else {
            let kind = l.kind.clone();
            changes.extend(self.members_set(&kind, activity, &mut node));
        }
        self.write_with(
            tree,
            activity,
            audience,
            ask,
            "souls:activity-left",
            changes,
            bound,
        )?;
        let l = self.live.get_mut(&activity).expect("live above");
        l.node = node;
        let driver = l.drivers.remove(&body);
        let instance = l.moves.remove(&body);
        if l.node.members.is_empty() {
            self.live.remove(&activity);
            self.member_scopes.remove(&activity);
            self.beats.remove(&activity);
        }
        self.stalled.remove(&(activity, body));
        self.again.remove(&(activity, body));
        if let Some(p) = self.placing.get_mut(&activity) {
            p.remove(&body);
        }
        if let Some(s) = self.stands.get_mut(&activity) {
            s.remove(&body);
        }
        if self.leaders.get(&activity) == Some(&body) || !self.live.contains_key(&activity) {
            self.leaders.remove(&activity);
        }
        if !self.live.contains_key(&activity) {
            self.placing.remove(&activity);
            self.again.retain(|(a, _)| *a != activity);
            self.frames.remove(&activity);
            self.stands.remove(&activity);
            self.closing.remove(&activity);
            self.shifted.remove(&activity);
        } else if self.started(activity)
            && self.live.get(&activity).is_some_and(|l| {
                let kind = &self.kinds[&l.kind];
                kind.shaped() && kind.paired().is_none()
            })
        {
            // #6481: a shape sized by its count closes up: every member left takes its place again. In pairs (#6491)
            // each pair keeps its place, and one whose partner left waits on its own for the next to join. #7111: it
            // is laid clear of the leaver, who stays where it stood.
            self.mark_places(activity, None);
            self.closing.insert(activity);
        } else if self.started(activity) {
            // #6491: one alone that took the free place of another alone walks to it; the two hold on the next beat.
            for b in closed {
                let partner = self.live.get(&activity).and_then(|l| l.node.partner(b));
                for x in std::iter::once(b).chain(partner) {
                    self.stalled.remove(&(activity, x));
                }
                self.mark_places(activity, Some(b));
            }
        }
        if self.holding.get(&body) == Some(&activity) {
            self.holding.remove(&body);
        }
        if self.talking.get(&body) == Some(&activity) {
            self.talking.remove(&body);
        }
        if let Some(d) = driver {
            let _ = c.release(body, d);
        }
        let Some((n, record)) = instance.and_then(|n| moves.record(n).map(|r| (n, r))) else {
            // Let go now: a pair accepted from its offer and waiting for this body starts (E8).
            self.advance(tree, c, due, body, ask.at);
            return Ok(ask.at);
        };
        let bound = ask.at.saturating_add(within);
        let at = record
            .ends
            .iter()
            .copied()
            .find(|e| *e > ask.at)
            .map_or(bound, |e| e.min(bound));
        let id = minted(mint)?;
        due.set(Timer {
            node: body,
            id,
            due: at,
            name: name(LEAVE_TIMER),
        })?;
        self.leaving.insert(
            id,
            Leaving {
                body,
                instance: n,
                due: at,
            },
        );
        Ok(at)
    }

    /// The started activity holding `body` that a walk `body` sends leaves, as a leave does, if any: one in which a
    /// member's move holds (0.134 T2: holding hands), or one on the beat (T3: a dance).
    pub fn walk_leaves(&self, moves: &Moves, body: Id) -> Option<Id> {
        let a = *self.holding.get(&body)?;
        let l = self.live.get(&a)?;
        let kind = &self.kinds[&l.kind];
        // 0.135 G2: the follower's own walk ends the follow; the leader's walks are what it follows.
        let follower = kind.follows.as_ref().is_some_and(|f| {
            l.node
                .members
                .iter()
                .any(|m| m.body == body && m.role == *f)
        });
        (kind.beat || follower || l.moves.values().any(|n| held(moves, *n))).then_some(a)
    }

    /// Whether a walk `body` sends leads the hold it is in (0.135 R1, walking hand in hand): a hold of two whose
    /// leader is none yet (then `body` leads it from now on) or `body`. The other member's walk still lets go.
    pub fn lead(&mut self, moves: &Moves, body: Id) -> bool {
        let Some(&a) = self.holding.get(&body) else {
            return false;
        };
        let Some(l) = self.live.get(&a) else {
            return false;
        };
        let kind = &self.kinds[&l.kind];
        let hold = !kind.beat
            && kind.follows.is_none()
            && l.node.members.len() == 2
            && l.moves.values().any(|n| held(moves, *n));
        if !hold || self.leaders.get(&a).is_some_and(|b| *b != body) {
            return false;
        }
        self.leaders.insert(a, body);
        true
    }

    /// Every follow running (0.135 G2): its activity, the leader's body, the follower's body and Soul, and for a
    /// hold walking hand in hand (R1) the width of the follower's place beside the leader, µm: the distance between
    /// the kind's first two stands, or half a metre.
    pub fn following(&self) -> Vec<(Id, Id, Id, Id, Option<i64>)> {
        self.live
            .iter()
            .filter(|(_, l)| l.node.state == State::Started)
            .filter_map(|(a, l)| {
                let kind = &self.kinds[&l.kind];
                if let Some(lead) = self.leaders.get(a) {
                    let leader = l.node.members.iter().find(|m| m.body == *lead)?;
                    let follower = l.node.members.iter().find(|m| m.body != *lead)?;
                    let at = |m: &Member| {
                        kind.role(&m.role)
                            .and_then(|r| r.stands.first())
                            .map(|s| s.0)
                    };
                    let width = match (at(leader), at(follower)) {
                        (Some(p), Some(q)) => {
                            let (dx, dz) = (i128::from(q.x - p.x), i128::from(q.z - p.z));
                            i64::try_from((dx * dx + dz * dz).isqrt()).unwrap_or(HAND_IN_HAND)
                        }
                        _ => HAND_IN_HAND,
                    };
                    let width = if width > 0 { width } else { HAND_IN_HAND };
                    return Some((*a, leader.body, follower.body, follower.soul, Some(width)));
                }
                let f = kind.follows.as_ref()?;
                let follower = l.node.members.iter().find(|m| m.role == *f)?;
                let leader = l.node.members.iter().find(|m| m.role != *f)?;
                Some((*a, leader.body, follower.body, follower.soul, None))
            })
            .collect()
    }

    /// Releases every member's held move in `activity` (0.134 T2), or only those of `only` (#6491: a pair's), so both
    /// hands come free, each written for viewers as its record again, ended `released`, caused by `ask`.
    #[allow(clippy::too_many_arguments)]
    fn let_go(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        moves: &mut Moves,
        due: &mut DueList,
        ask: Ask,
        activity: Id,
        only: Option<&BTreeSet<Id>>,
    ) -> R<()> {
        let Some(l) = self.live.get(&activity) else {
            return Ok(());
        };
        let audience = l.audience;
        let held: Vec<(Id, Instance)> = l
            .moves
            .iter()
            .filter(|(b, n)| held(moves, **n) && only.is_none_or(|o| o.contains(b)))
            .map(|(b, n)| (*b, *n))
            .collect();
        for (body, n) in held {
            let Some(r) = moves.release(c, due, n, ask.at) else {
                continue;
            };
            let fields = BTreeMap::from([
                (1, activity.to_value()),
                (2, body.to_value()),
                (3, as_bytes(r.to_value())),
            ]);
            let by = (ask.at, Actor::Soul(ask.soul), Cause::Intent(ask.intent));
            self.emit(tree, activity, audience, by, FORM_MOVE, fields, Vec::new())?;
        }
        Ok(())
    }

    /// Runs a timer the due list handed back: `None` when it is not a leave's. The leaving body's move is cancelled
    /// `left` if it still runs, which releases what it held. Returns the body and when it was let go.
    pub fn fire(
        &mut self,
        c: &mut Controller,
        moves: &mut Moves,
        due: &mut DueList,
        t: &Timer,
    ) -> Option<(Id, Micros)> {
        if t.name.as_str() != LEAVE_TIMER {
            return None;
        }
        let lv = self.leaving.remove(&t.id)?;
        let _ = moves.cancel(c, due, lv.instance, t.due, name("left"));
        Some((lv.body, t.due))
    }

    /// After moves have fired: each member whose move inside the activity has ended has its role's claims taken
    /// again, and a leaving body whose move ended first is let go then (its timer cleared). Returns the bodies whose
    /// role claims could not be taken again, each with T9's refusal.
    pub fn settle(
        &mut self,
        c: &mut Controller,
        moves: &Moves,
        due: &mut DueList,
    ) -> Vec<(Id, Refusal)> {
        let mut refused = Vec::new();
        for l in self.live.values_mut() {
            let ended: Vec<Id> = l
                .moves
                .iter()
                .filter(|(_, n)| moves.record(**n).is_none())
                .map(|(b, _)| *b)
                .collect();
            for body in ended {
                l.moves.remove(&body);
                if l.drivers.contains_key(&body) {
                    continue;
                }
                let kind = &self.kinds[&l.kind];
                let Some(m) = l.node.members.iter().find(|m| m.body == body) else {
                    continue;
                };
                let shape = shape_of(kind, kind.role(&m.role).expect("a member's role"), l.bound);
                match c.claim(body, &shape) {
                    Ok(d) => {
                        l.drivers.insert(body, d);
                    }
                    Err(r) => refused.push((body, r)),
                }
            }
        }
        let done: Vec<Id> = self
            .leaving
            .iter()
            .filter(|(_, lv)| moves.record(lv.instance).is_none())
            .map(|(id, _)| *id)
            .collect();
        for id in done {
            if let Some(lv) = self.leaving.remove(&id) {
                due.cancel((lv.due, id));
            }
        }
        refused
    }

    /// Starts move `mv` by `actor` at `target`'s body, which only the activity may do: both must be members of the
    /// same started activity (`target-outside-activity`, which changes nothing), and the actor must have no move in
    /// progress in it (`move-in-progress`). A move whose claims meet the activity's own claim on the actor runs in its
    /// place until it ends; B2's refusals come back by name, with the activity's claim kept or taken back.
    #[allow(clippy::too_many_arguments)]
    pub fn aim(
        &mut self,
        c: &mut Controller,
        moves: &mut Moves,
        due: &mut DueList,
        mint: &mut Minter,
        geo: &impl Reach,
        actor: Id,
        mv: &Move,
        target: Id,
        at: Micros,
    ) -> R<Instance> {
        self.aim_with_empty(c, moves, due, mint, geo, actor, mv, target, at, &[])
    }

    /// [`Activities::aim`], where `empty` are the actor's hands that hold nothing (#5608, [`Moves::start_with_empty`]):
    /// a role's one-hand move is given its declared hand or an empty one as a form's move is.
    #[allow(clippy::too_many_arguments)]
    pub fn aim_with_empty(
        &mut self,
        c: &mut Controller,
        moves: &mut Moves,
        due: &mut DueList,
        mint: &mut Minter,
        geo: &impl Reach,
        actor: Id,
        mv: &Move,
        target: Id,
        at: Micros,
        empty: &[Name],
    ) -> R<Instance> {
        // A move at the actor's own body touches nobody (0.134 T3: a dance on the beat). The activity both are in: the
        // one besides a conversation, else the conversation they share.
        let shared = |m: &BTreeMap<Id, Id>| {
            m.get(&actor)
                .filter(|a| actor == target || m.get(&target) == Some(*a))
                .copied()
        };
        let Some(activity) = shared(&self.holding).or_else(|| shared(&self.talking)) else {
            return refuse(
                "target-outside-activity",
                format!(
                    "{} at {}: no started activity holds both",
                    show(actor),
                    show(target)
                ),
            );
        };
        let l = self
            .live
            .get_mut(&activity)
            .expect("a holding activity is live");
        if l.moves.contains_key(&actor) {
            return refuse("move-in-progress", show(actor));
        }
        let kind = &self.kinds[&l.kind];
        let m = l
            .node
            .members
            .iter()
            .find(|m| m.body == actor)
            .expect("a held body is a member");
        let shape = shape_of(kind, kind.role(&m.role).expect("a member's role"), l.bound);
        let first = moves.start_with_empty(c, due, mint, geo, actor, mv, target, at, empty);
        let held =
            matches!(&first, Err(r) if r.name == "resource-held" || r.name == "resource-blocked");
        let started = match (first, l.drivers.remove(&actor)) {
            (Err(_), Some(d)) if held => {
                let _ = c.release(actor, d);
                let again = moves.start_with_empty(c, due, mint, geo, actor, mv, target, at, empty);
                if again.is_err()
                    && let Ok(d) = c.claim(actor, &shape)
                {
                    l.drivers.insert(actor, d);
                }
                again
            }
            (r, d) => {
                l.drivers.extend(d.map(|d| (actor, d)));
                r
            }
        };
        let n = started?;
        l.moves.insert(actor, n);
        Ok(n)
    }

    /// #7732: `id`, a node `n` of a kind with no definition at a restart, whose members are still linked to it: it is
    /// let go from the first step as one of a withdrawn kind is ([`Activities::withdrawing`]), by its kind's stand-in
    /// ([`stand_in`]), listed withdrawn so none of it is proposed, offered or joined again. Its members are the node's,
    /// those whose membership link the tree still holds, in their roles; if the node does not read either, the
    /// tree's member links, in the stand-in's one role ([`ANY`]). None takes a claim, and none is invented.
    fn let_go_unknown(&mut self, tree: &Tree, id: Id, n: &replica::effects::NodeState) {
        let links: BTreeSet<Id> = tree.links_at(id).iter().map(|e| e.link).collect();
        let read = Node::from_fields(&n.fields).ok().map(|mut node| {
            node.members.retain(|m| links.contains(&m.link));
            node
        });
        let mut roles: BTreeSet<Name> = self
            .kinds
            .get(&n.kind)
            .map(|k| k.roles.iter().map(|r| r.name.clone()).collect())
            .unwrap_or_default();
        match &read {
            Some(node) => roles.extend(node.members.iter().map(|m| m.role.clone())),
            None => {
                roles.insert(name(ANY));
            }
        }
        let kind = stand_in(&n.kind, &roles);
        let members = match read.as_ref() {
            Some(node) => node.members.clone(),
            None => linked_members(tree, id, &kind),
        };
        if members.is_empty() {
            return;
        }
        let (state, expires) = read
            .as_ref()
            .map_or((State::Started, 0), |node| (node.state, node.expires));
        let revision = match n.fields.get(&replica::activity::F_REVISION) {
            Some(Value::Uint(r)) => *r,
            _ => 0,
        };
        self.kinds.insert(n.kind.clone(), kind);
        self.withdrawn.insert(n.kind.clone());
        self.unknown.insert(id);
        let under = parent(tree, id).unwrap_or(id);
        self.live.insert(
            id,
            Live {
                kind: n.kind.clone(),
                audience: n.audience,
                node: Node {
                    revision,
                    state,
                    expires,
                    members,
                    pairs: Vec::new(),
                },
                drivers: BTreeMap::new(),
                moves: BTreeMap::new(),
                bound: false,
                under,
            },
        );
    }

    /// The activities of `tree` after a restart, read from their nodes and membership links: each started one takes
    /// its members' role claims again through `c`, all or none for that activity. One whose claims cannot all be
    /// taken again holds none and ends alone at the first tick ([`Activities::finish`]), each member leaving by the
    /// ordinary leave, unless a node is under it (then it is only named); the others are restored. A node that does
    /// not read as an activity, and an activity of a kind with no entry, are left in the tree. Each of these is named
    /// in [`Activities::take_unrestored`]. A member whose link is not in the tree is dropped. No move is restored,
    /// since none is stored.
    pub fn restore(
        header: Header,
        rules: Rules,
        kinds: Vec<ActivityKind>,
        tree: &Tree,
        c: &mut Controller,
    ) -> R<Activities> {
        let state = tree.to_state();
        let mut a = Activities::new(header, rules, state.next, kinds);
        for (id, n) in &state.nodes {
            // A kind already given a stand-in here (#7732) is still one with no entry.
            if !a.kinds.contains_key(&n.kind) || a.withdrawn.contains(&n.kind) {
                // An activity (its rules say so, or members are linked to it) whose kind has no entry.
                let activity = a
                    .rules
                    .kinds
                    .get(n.kind.as_str())
                    .is_some_and(|k| k.owner == "activity")
                    || tree.links_at(*id).iter().any(|e| {
                        tree.link(e.link)
                            .is_some_and(|(ty, ends, ..)| ty.as_str() == MEMBER && ends[1] == *id)
                    });
                if activity {
                    let why = Refusal {
                        name: "activity-kind-unknown",
                        detail: n.kind.as_str().to_owned(),
                    };
                    a.unrestored.push((*id, n.kind.clone(), why));
                    // #7732: its members, as the node and the tree link them, are taken out of it at the first step
                    // by its kind's stand-in, as from one of a withdrawn kind; none takes a claim, none is invented.
                    a.let_go_unknown(tree, *id, n);
                }
                continue;
            }
            let mut node = match Node::from_fields(&n.fields) {
                Ok(node) => node,
                Err(r) => {
                    a.unrestored.push((*id, n.kind.clone(), r));
                    // #7728: its members, as the tree links them, are taken out of it at the first step, as from one
                    // of a withdrawn kind; none takes its role's claims, and none is invented.
                    let members = linked_members(tree, *id, &a.kinds[&n.kind]);
                    if members.is_empty() {
                        continue;
                    }
                    let under = parent(tree, *id).unwrap_or(*id);
                    let bound = a.binds(tree, &n.kind, under);
                    let revision = match n.fields.get(&replica::activity::F_REVISION) {
                        Some(Value::Uint(r)) => *r,
                        _ => 0,
                    };
                    a.unreadable.insert(*id);
                    a.live.insert(
                        *id,
                        Live {
                            kind: n.kind.clone(),
                            audience: n.audience,
                            node: Node {
                                revision,
                                state: State::Started,
                                expires: 0,
                                members,
                                pairs: Vec::new(),
                            },
                            drivers: BTreeMap::new(),
                            moves: BTreeMap::new(),
                            bound,
                            under,
                        },
                    );
                    continue;
                }
            };
            let links: BTreeSet<Id> = tree.links_at(*id).iter().map(|e| e.link).collect();
            node.members.retain(|m| links.contains(&m.link));
            // #6491: a member gone with its link is no one's partner (its place is free; nobody else moves).
            a.pair(&n.kind, &mut node);
            let mut drivers = BTreeMap::new();
            let under = parent(tree, *id).unwrap_or(*id);
            let bound = a.binds(tree, &n.kind, under);
            let members_only = n.fields.get(&F_MEMBER_SCOPE) == Some(&Value::Uint(1));
            if members_only && node.state == State::Started {
                a.member_scopes.insert(*id);
            }
            if node.state == State::Started && !members_only {
                let kind = &a.kinds[&n.kind];
                // 0.135 R1: an activity whose roles' moves did not come back is over (a touch, a hold, and any kind
                // the engine plays as one); the first tick ends it.
                if !kind.beat && kind.roles.iter().any(|r| r.mv.is_some()) {
                    a.ending.insert(*id);
                }
                let mut failed = None;
                for m in &node.members {
                    let claimed = kind
                        .role(&m.role)
                        .ok_or_else(|| Refusal {
                            name: "role-unknown",
                            detail: m.role.as_str().to_owned(),
                        })
                        .and_then(|role| c.claim(m.body, &shape_of(kind, role, bound)));
                    match claimed {
                        Ok(d) => {
                            drivers.insert(m.body, d);
                        }
                        Err(r) => {
                            failed = Some(r);
                            break;
                        }
                    }
                }
                if let Some(r) = failed {
                    // A member that cannot hold its role is not in the activity: it holds nothing and ends alone at
                    // the first tick. Not one with a node under it (a thing riding it): its end would take that
                    // node out with it, so it is only named and holds nothing, its members free to leave it.
                    for (b, d) in std::mem::take(&mut drivers) {
                        let _ = c.release(b, d);
                    }
                    let under_it = tree
                        .handle(*id)
                        .and_then(|h| tree.children(h))
                        .is_some_and(|k| !k.is_empty());
                    if under_it {
                        a.ending.remove(id);
                    } else {
                        a.ending.insert(*id);
                    }
                    a.unrestored.push((*id, n.kind.clone(), r));
                } else {
                    // Fields apart (`kind` borrows the kinds): as [`Activities::hold`].
                    let held = if talk(&n.kind) {
                        &mut a.talking
                    } else {
                        &mut a.holding
                    };
                    held.extend(drivers.keys().map(|b| (*b, *id)));
                }
            }
            a.live.insert(
                *id,
                Live {
                    kind: n.kind.clone(),
                    audience: n.audience,
                    node,
                    drivers,
                    moves: BTreeMap::new(),
                    bound,
                    under,
                },
            );
        }
        Ok(a)
    }

    /// What the restart did not bring back whole, read once: each activity node, its kind and why. A started
    /// activity named here holds nothing, and ends at the first tick unless a node is under it; any other is left in
    /// the tree.
    pub fn take_unrestored(&mut self) -> Vec<(Id, Name, Refusal)> {
        std::mem::take(&mut self.unrestored)
    }
}

#[cfg(test)]
mod tests;
