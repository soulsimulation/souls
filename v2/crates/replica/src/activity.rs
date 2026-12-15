//! Joint activities as data (Engine v2 B5, #2724): the one way Souls agree to act on each other's bodies. An activity
//! is a node made from a kind ([`ActivityKind`]); each body that joins it is linked to it ([`MEMBER`]), and the
//! activity's node keeps who holds which role ([`Member`]). The engine runs it in `sim::activity`.
//!
//! - **A kind states** its name and revision; its roles, each a name, a place (a named point of the activity, K3's
//!   named points) and what it claims on the body that takes it (T9's own terms, `v2/docs/bodies.md` rules 2 to 4);
//!   how long a proposal lasts; and the longest a leave may take, `leave_within`, in microseconds, never ticks.
//! - **The node** holds the activity's revision, its state (proposed or started), when the proposal expires and the
//!   members: for each, its role, its body, its Soul, the membership link and the intent that joined it, so a resent
//!   join is answered from the node and makes no second membership.
//! - **A role has places** (#5372): as many as its link's `most` ([`ActivityKind::places`]); a join names one by its
//!   role's name or takes [`ANY`] free place ([`ActivityKind::next_role`]). A role needs `least` members before the
//!   activity starts, and says whether its members are turned to face the others (`turns`, #6373).
//! - **Membership is a link** from the body to the activity, owned by the activity's end (T1: the activity is a node
//!   with one owner, `v2/docs/zones.md` rule 4), so the node and its links are in the log and survive a restart.
//!
//! A kind is decoded from `{1: name, 2: revision, 3: [{1: role, 2: place, 3: [want, ...], 4?: move, 5?: stands or
//! shape, 6?: within, 7?: least (one when absent), 8?: turns (1 or 0, 1 when absent)}, ...], 4: proposal lasts
//! µs, 5: leave within µs, 6?: members at most (two when absent), 7?: 1 when its moves go on the world's beat, 8?: the role that follows}`, a want as in a move (`replica::moves`): `{1: 1 every | 2 one | 3 named, 2: class number
//! or resource name}`. A role's field 5 is its stands, `[[x, y, z, yaw], ...]`, or its shape (#6481), `{1: 1 ring | 2
//! rows | 3 line | 4 pairs, 2?: apart µm, 3?: 1 front | 2 centre | 3 partner}` (a ring faces its middle and pairs each
//! other when 3 is absent, the rest the front).

use std::collections::{BTreeMap, BTreeSet};

use crate::arrange::{Arrange, Facing, Shape};
use crate::bodies::{Class, SkillShape, Want};
use crate::effects::{Refusal, read_id};
use crate::encode::{Name, Value};
use crate::ids::Id;
use crate::pose::Vec3;
use crate::time::Micros;

type R<T> = Result<T, Refusal>;

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

/// The type of the link from a member's body to its activity (T2 rule 7).
pub const MEMBER: &str = "souls:member";

/// The activity node's revision: a join names it, and a join against another is refused.
pub const F_REVISION: u64 = 1;
/// The activity node's state: 1 proposed, 2 started.
pub const F_STATE: u64 = 2;
/// When a proposal that has not started expires, µs of world time.
pub const F_EXPIRES: u64 = 3;
/// The members, `[[role, body, soul, link, intent], ...]`, in the order they joined.
pub const F_MEMBERS: u64 = 4;
/// Who is whose partner (#6491), in a kind whose members stand in pairs ([`ActivityKind::paired`]): `[[first,
/// second], ...]`, pair by pair, each place a member's body or `0` while it is free. A member takes the first free
/// place of a pair with one member, else opens a pair: members 0 and 1, 2 and 3 in joining order. One whose partner
/// leaves keeps its pair and its place and waits there; a pair left empty keeps its place in the list while a later
/// one stands, and the list ends at its last pair with a member. Written with the members; a node without it pairs
/// nobody.
pub const F_PAIRS: u64 = 5;
/// Where the node holds a thing riding each slot its kind gives (a moving group's rider, `v2/docs/moving-group.md`
/// rule 2): `[[slot, x, y, z], ...]`, mm in the node's own frame, in slot order, rowed as a thing's slot points are
/// (N1's field 13). The engine holds a rider in the node's own frame (`sim::activity::carry::Load::held`), so each
/// point is that frame's origin; a reader composes a rider's pose from it and never has to assume it. Written once,
/// in the change that makes the node, and only when its kind's rules give it a slot; a node made before the field
/// existed has none. It is not field 13: on an activity's node a slot with a point there would make its rider fixed
/// geometry to the ground (`sim::ground::scene::carried`), and a rider is carried. The number is an activity node's
/// own, as its fields 1 to 4 are: the importer writes a place's kind at 15 (`import_eden::F_PLACE_KIND`, a text), so a
/// reader takes these rows from an activity's node only, never as field 15 of any node.
pub const F_RIDES: u64 = 15;
/// A crew's kept holders (0.135 A2, `sim::structure`): how many holders its hold still counts for after its last
/// holder left the world and setting its part down would have left another hanging; 0 or absent is none. Written by
/// the world on the crew's node, beside the node's own fields above, so it takes a number of its own (#7725: it took
/// 5, [`F_PAIRS`]'s, and a crew with a kept hold read as an activity whose pairs are not a list, and was dropped at a
/// restart).
pub const F_KEPT: u64 = 153;
/// The field numbers an activity's node keeps for itself here, each once ([`Node::fields`], [`F_RIDES`], [`F_KEPT`]);
/// `sim::activity` lists the ones its runners add.
pub const NODE_FIELDS: [u64; 7] = [
    F_REVISION, F_STATE, F_EXPIRES, F_MEMBERS, F_PAIRS, F_RIDES, F_KEPT,
];

/// A join's place that takes any free place (#5372): the role [`ActivityKind::next_role`] gives. A name, as
/// an intent's text parameter must be (a text with no namespace is words, `text-not-a-name`).
pub const ANY: &str = "souls:any";

/// The longest leave a kind may state, µs: ten seconds. A leave is bounded, so nobody is held.
pub const LEAVE_MOST: Micros = 10_000_000;

/// One role of an activity: its name, where it stands (a named point of the activity) and what it claims.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Role {
    pub name: Name,
    pub place: Name,
    pub claims: Vec<Want>,
    /// The move this role makes at the other member when the activity starts (0.134 T1: a handshake's), if any.
    pub mv: Option<Name>,
    /// Where its members stand, in the activity's own frame, in order (0.135 G3): each a point (µm) and a facing
    /// (millidegrees of yaw); its k-th member takes the k-th. None: its members stay where they are.
    pub stands: Vec<(Vec3, i64)>,
    /// How its members stand when the count decides it (#6481, the entry's `places.shape`): in a ring, rows, a line or
    /// pairs, worked out for the members it has now ([`crate::arrange::around`]), in place of a list of stands.
    /// A role with neither stands nor a shape in a kind with a shaped role stands in that shape too, ahead of its
    /// members ([`ActivityKind::arranged`]).
    pub shape: Option<Arrange>,
    /// How near the activity's middle a member stands to be walked to its stand, µm (0.135 G3, the entry's
    /// `within_mm`): one farther keeps where it is. None: any distance.
    pub within: Option<i64>,
    /// The link a member of this role holds on the activity's thing while it is a member (B10, #4239): the entry's
    /// link of the role's name, which its forms' `who: {link}` and `linked` needs read. None: no link is written.
    pub link: Option<RoleLink>,
    /// How many members it needs before the activity starts (#6373, the entry's `least`; else 1 for a `required` or
    /// `replaceable` role, 0 for an `optional` one): a start with fewer is refused `roles-unfilled`.
    pub least: usize,
    /// Whether its members are turned to face the others (#423); false when they must not be (#6373, the entry's
    /// `turns: false`: hands on a load).
    pub turns: bool,
}

/// A role's link on the activity's thing (B10, #4239). The activity's thing is the node its offer or proposal was
/// made under when that node is of kind `on` (an entry's own thing, whose roles made the activity's kind); on any
/// other place (the open ground) no link is written. The link is of tree type `ty`, from the member's body (or its
/// Soul when `soul`) to the thing, owned by the thing, as a form's `link` effect writes it (`sim::forms::links`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoleLink {
    pub ty: Name,
    pub soul: bool,
    /// The plain kind of the thing the link is written on.
    pub on: String,
    /// How many may hold it on one thing at once (the entry link's `most`): one more is refused `role-taken`.
    pub most: Option<u64>,
}

/// An activity's kind, as data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ActivityKind {
    /// The kind's full name, `namespace:name@hash`: the activity node's kind.
    pub name: Name,
    pub revision: u64,
    pub roles: Vec<Role>,
    /// µs a proposal lasts before it expires unstarted.
    pub proposal_lasts: Micros,
    /// µs a leave may take at most: a body in a move is let go at the move's next phase end, or at this.
    pub leave_within: Micros,
    /// How many members it takes at most (0.134 T3): two for a pair; a dance's offer, to several, takes up to eight.
    pub most: usize,
    /// Its roles' moves go on the world's beat (0.134 T3, `v2/docs/time.md` rule 7): each member's move begins on one
    /// beat, aimed at its own body, and begins again on the next beat after it ends, until the member leaves.
    pub beat: bool,
    /// The role whose member follows the other's (0.135 G2), if any: while the activity runs, the follower's own
    /// `souls:follow` order on the leader (`v2/docs/intents.md` rule 5) walks it along the leader's trail.
    pub follows: Option<Name>,
}

fn uint(v: Option<&Value>, what: &str) -> R<u64> {
    match v {
        Some(Value::Uint(n)) => Ok(*n),
        _ => refuse("not-an-activity", format!("{what} is a whole number")),
    }
}

fn text(v: Option<&Value>, what: &str) -> R<Name> {
    match v {
        Some(Value::Text(t)) => Ok(t.clone()),
        _ => refuse("not-an-activity", format!("{what} is a name")),
    }
}

fn want(v: &Value) -> R<Want> {
    let Value::Map(w) = v else {
        return refuse("not-an-activity", "a want is a map");
    };
    match (w.get(&1), w.get(&2)) {
        (Some(Value::Uint(1)), Some(Value::Uint(c))) => Ok(Want::All(Class::from_number(*c)?)),
        (Some(Value::Uint(2)), Some(Value::Uint(c))) => Ok(Want::One(Class::from_number(*c)?)),
        (Some(Value::Uint(3)), Some(Value::Text(r))) => Ok(Want::Named(r.clone())),
        _ => refuse("not-an-activity", "a want is {1: 1|2|3, 2: class or name}"),
    }
}

/// A role's shape, `{1: shape, 2?: apart µm, 3?: facing}` (#6481).
fn arrangement(a: &BTreeMap<u64, Value>) -> R<Arrange> {
    if a.keys().any(|k| *k == 0 || *k > 3) {
        return refuse("not-an-activity", "a role's shape has fields 1 to 3");
    }
    let shape = match a.get(&1) {
        Some(Value::Uint(1)) => Shape::Ring,
        Some(Value::Uint(2)) => Shape::Rows,
        Some(Value::Uint(3)) => Shape::Line,
        Some(Value::Uint(4)) => Shape::Pairs,
        _ => return refuse("not-an-activity", "a role's shape is 1 to 4"),
    };
    let apart = match a.get(&2) {
        None => None,
        Some(Value::Uint(n)) if *n > 0 => Some(
            i64::try_from(*n)
                .or_else(|_| refuse("not-an-activity", "a role's shape's apart is too large"))?,
        ),
        Some(_) => return refuse("not-an-activity", "a role's shape's apart is µm above zero"),
    };
    let facing = match a.get(&3) {
        None if shape == Shape::Ring => Facing::Centre,
        None if shape == Shape::Pairs => Facing::Partner,
        None | Some(Value::Uint(1)) => Facing::Front,
        Some(Value::Uint(2)) => Facing::Centre,
        Some(Value::Uint(3)) if shape == Shape::Pairs => Facing::Partner,
        _ => {
            return refuse(
                "not-an-activity",
                "a role's shape faces 1 front, 2 centre or 3 partner (pairs only)",
            );
        }
    };
    Ok(Arrange {
        shape,
        apart,
        row: None,
        facing,
    })
}

fn micros(v: Option<&Value>, what: &str) -> R<Micros> {
    let n = uint(v, what)?;
    Micros::try_from(n).or_else(|_| refuse("not-an-activity", format!("{what}: {n}")))
}

impl ActivityKind {
    /// Reads a kind, refusing by name: `not-an-activity` (unknown fields included), `class-unknown`,
    /// `activity-roles-too-few` (fewer than two: one Soul needs no agreement), `role-duplicate`, `role-claims-none`,
    /// `activity-leave-out-of-range` (none, or above [`LEAVE_MOST`]) and `activity-proposal-empty`.
    pub fn from_value(v: &Value) -> R<ActivityKind> {
        let Value::Map(m) = v else {
            return refuse("not-an-activity", "an activity kind is a map");
        };
        if let Some(k) = m.keys().find(|k| **k == 0 || **k > 8) {
            return refuse("not-an-activity", format!("field {k}"));
        }
        let name = text(m.get(&1), "the name")?;
        let revision = uint(m.get(&2), "the revision")?;
        let Some(Value::Array(rs)) = m.get(&3) else {
            return refuse("not-an-activity", "roles are a list");
        };
        let mut roles: Vec<Role> = Vec::new();
        for r in rs {
            let Value::Map(r) = r else {
                return refuse(
                    "not-an-activity",
                    "a role is {1: name, 2: place, 3: [want, ...], 4?: move, 5?: [[x, y, z, yaw], ...], 6?: within, 7?: least, 8?: turns}",
                );
            };
            if r.keys().any(|k| *k == 0 || *k > 8) {
                return refuse("not-an-activity", "a role has fields 1 to 8");
            }
            let rname = text(r.get(&1), "a role's name")?;
            let place = text(r.get(&2), "a role's place")?;
            let Some(Value::Array(ws)) = r.get(&3) else {
                return refuse("not-an-activity", "a role's claims are a list");
            };
            let claims = ws.iter().map(want).collect::<R<Vec<_>>>()?;
            if claims.is_empty() {
                return refuse("role-claims-none", rname.as_str());
            }
            if roles.iter().any(|x| x.name == rname) {
                return refuse("role-duplicate", rname.as_str());
            }
            let mv = match r.get(&4) {
                None => None,
                v => Some(text(v, "a role's move")?),
            };
            let int = |v: &Value| match v {
                Value::Uint(n) => i64::try_from(*n).ok(),
                Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
                _ => None,
            };
            let shape = match r.get(&5) {
                Some(Value::Map(a)) => Some(arrangement(a)?),
                _ => None,
            };
            let stands = match r.get(&5) {
                None | Some(Value::Map(_)) => Vec::new(),
                Some(Value::Array(ss)) => ss
                    .iter()
                    .map(|s| match s {
                        Value::Array(p) => {
                            match p.iter().map(int).collect::<Option<Vec<_>>>().as_deref() {
                                Some([x, y, z, yaw]) => Ok((Vec3::new(*x, *y, *z), *yaw)),
                                _ => refuse("not-an-activity", "a stand is [x, y, z, yaw]"),
                            }
                        }
                        _ => refuse("not-an-activity", "a stand is [x, y, z, yaw]"),
                    })
                    .collect::<R<Vec<_>>>()?,
                Some(_) => {
                    return refuse(
                        "not-an-activity",
                        "a role's stands are a list, or its shape a map",
                    );
                }
            };
            let within = match r.get(&6) {
                None => None,
                Some(v) => Some(int(v).filter(|n| *n >= 0).map_or_else(
                    || refuse("not-an-activity", "a role's within is µm, zero or more"),
                    Ok,
                )?),
            };
            let least = match r.get(&7) {
                None => 1,
                v => usize::try_from(uint(v, "a role's least")?).unwrap_or(usize::MAX),
            };
            let turns = match r.get(&8) {
                None => true,
                v => uint(v, "a role's turns")? == 1,
            };
            roles.push(Role {
                name: rname,
                place,
                claims,
                mv,
                stands,
                shape,
                within,
                least,
                turns,
                link: None,
            });
        }
        if roles.len() < 2 {
            return refuse(
                "activity-roles-too-few",
                format!("{}: two roles at least", name.as_str()),
            );
        }
        let proposal_lasts = micros(m.get(&4), "how long a proposal lasts")?;
        if proposal_lasts == 0 {
            return refuse("activity-proposal-empty", name.as_str());
        }
        let leave_within = micros(m.get(&5), "the leave's bound")?;
        if leave_within == 0 || leave_within > LEAVE_MOST {
            return refuse(
                "activity-leave-out-of-range",
                format!("{}: {leave_within} µs; 1 to {LEAVE_MOST}", name.as_str()),
            );
        }
        let most = match m.get(&6) {
            None => roles.len(),
            v => usize::try_from(uint(v, "the members at most")?).unwrap_or(usize::MAX),
        };
        if most < roles.len() {
            return refuse(
                "not-an-activity",
                format!(
                    "{}: {most} members for {} roles",
                    name.as_str(),
                    roles.len()
                ),
            );
        }
        let beat = match m.get(&7) {
            None => false,
            v => uint(v, "on the beat")? == 1,
        };
        let follows = match m.get(&8) {
            None => None,
            v => Some(text(v, "the role that follows")?),
        };
        if let Some(f) = &follows
            && !roles.iter().any(|r| r.name == *f)
        {
            return refuse(
                "not-an-activity",
                format!("{} follows as no role of its", f.as_str()),
            );
        }
        Ok(ActivityKind {
            name,
            revision,
            roles,
            proposal_lasts,
            leave_within,
            most,
            beat,
            follows,
        })
    }

    pub fn role(&self, name: &Name) -> Option<&Role> {
        self.roles.iter().find(|r| r.name == *name)
    }

    /// The role whose shape `role`'s members stand in (#6481): its own when it has one; else, when it names no stands,
    /// the kind's first role with a shape (a lead stands on its listeners' ring), so every member of a kind with a
    /// shape stands in one; else none.
    pub fn arranged<'a>(&'a self, role: &'a Role) -> Option<&'a Role> {
        if role.shape.is_some() {
            return Some(role);
        }
        if !role.stands.is_empty() {
            return None;
        }
        self.roles.iter().find(|r| r.shape.is_some())
    }

    /// Whether `role`'s members are given places when the activity starts (0.135 G3): it names stands, or stands in a
    /// shape ([`ActivityKind::arranged`]).
    pub fn placed(&self, role: &Role) -> bool {
        !role.stands.is_empty() || self.arranged(role).is_some()
    }

    /// Whether any role of the kind says where its members stand.
    pub fn places_anyone(&self) -> bool {
        self.roles.iter().any(|r| self.placed(r))
    }

    /// Whether the kind stands its members in a shape sized by their count (#6481): every join and leave of it started
    /// re-places them all, unless they stand in pairs ([`ActivityKind::paired`]).
    pub fn shaped(&self) -> bool {
        self.roles.iter().any(|r| r.shape.is_some())
    }

    /// The pairs shape its members stand in (#6491), when a role stands in pairs: each member then has a partner on
    /// the node ([`F_PAIRS`]), its role's move is aimed at that partner, and a pair keeps its place while it stands
    /// (a join takes a free place; a leave frees one), so nobody holding a partner is walked.
    pub fn paired(&self) -> Option<&Arrange> {
        self.roles
            .iter()
            .filter_map(|r| r.shape.as_ref())
            .find(|a| a.shape == Shape::Pairs)
    }

    /// How many members `role` takes in one activity, its places (#5372): its link's `most` on the entry (a carry's
    /// sides four, a dance's others seven); one when it has no link. A role of several places is any with more than one
    /// (#6373): no other fact says so.
    pub fn places(&self, role: &Role) -> usize {
        role.link
            .as_ref()
            .and_then(|l| l.most)
            .map_or(1, |most| usize::try_from(most).unwrap_or(usize::MAX).max(1))
    }

    /// The role one more member takes when it names none (#6373: an accept, a join with [`ANY`]), given how many hold
    /// each role now (`held`): of the roles with a place free, the one with the fewest members, then the first in the
    /// kind's order. No role is special. None when every place is held.
    pub fn next_role(&self, held: impl Fn(&Name) -> usize) -> Option<&Role> {
        self.roles
            .iter()
            .map(|r| (r, held(&r.name)))
            .filter(|(r, n)| *n < self.places(r))
            .min_by_key(|(_, n)| *n)
            .map(|(r, _)| r)
    }

    /// The role an offer's asker takes (#6373): the kind's first, when it takes one place. None: the kind is not
    /// offered (its first role takes several places), only proposed. An offer in another of its roles is taken too: the
    /// accepts fill the rest by [`ActivityKind::next_role`].
    pub fn offerer(&self) -> Option<&Role> {
        self.roles.first().filter(|r| self.places(r) == 1)
    }

    /// The claim role `role` makes on its body, as a skill's shape (T9 rule 3): it blocks and gives way to nothing.
    pub fn shape(&self, role: &Role) -> SkillShape {
        SkillShape {
            name: Name::new(&format!("{}/{}", self.name.as_str(), role.name.as_str()))
                .unwrap_or_else(|| self.name.clone()),
            claims: role.claims.clone(),
            blocks: Vec::new(),
            cancelled_by: Vec::new(),
        }
    }
}

/// One member: its role, its body, the Soul that joined, the membership link and the intent that joined it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub role: Name,
    pub body: Id,
    pub soul: Id,
    pub link: Id,
    pub intent: Id,
}

/// Where an activity is: proposed (reserving nothing) or started (holding every member's role claims).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Proposed,
    Started,
}

/// One pair's two places (#6491, [`F_PAIRS`]): the body in each, none while it is free.
pub type Pair = [Option<Id>; 2];

/// What an activity node holds, read from and written to its fields.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub revision: u64,
    pub state: State,
    pub expires: Micros,
    pub members: Vec<Member>,
    /// Who is whose partner, in a kind whose members stand in pairs ([`F_PAIRS`]); empty in any other.
    pub pairs: Vec<Pair>,
}

/// [`F_RIDES`]' value for a node whose kind gives `slots`; none when it gives none.
pub fn rides(slots: impl Iterator<Item = u64>) -> Option<Value> {
    let rows: Vec<Value> = slots
        .map(|n| Value::Array(vec![Value::Uint(n), int(0), int(0), int(0)]))
        .collect();
    (!rows.is_empty()).then_some(Value::Array(rows))
}

fn int(n: i64) -> Value {
    match u64::try_from(n) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(n.unsigned_abs() - 1),
    }
}

impl Node {
    /// Pairs its members again after a join or a leave (#6491, [`F_PAIRS`]): a body no longer a member frees its
    /// place, and each member in no pair, in joining order, takes the first free place of a pair with one member, else
    /// the first empty pair, else opens a pair. Trailing empty pairs are dropped.
    pub fn pair_members(&mut self) {
        self.free_places();
        let paired: BTreeSet<Id> = self.pairs.iter().flatten().flatten().copied().collect();
        for body in self.members.iter().map(|m| m.body) {
            if paired.contains(&body) {
                continue;
            }
            let half = self
                .pairs
                .iter()
                .position(|p| p.iter().flatten().count() == 1);
            let empty = || {
                self.pairs
                    .iter()
                    .position(|p| p.iter().all(Option::is_none))
            };
            match half.or_else(empty) {
                Some(k) => {
                    let p = &mut self.pairs[k];
                    let free = usize::from(p[0].is_some());
                    p[free] = Some(body);
                }
                None => self.pairs.push([Some(body), None]),
            }
        }
        while self
            .pairs
            .last()
            .is_some_and(|p| p.iter().all(Option::is_none))
        {
            self.pairs.pop();
        }
    }

    /// The places of bodies no longer members are free.
    fn free_places(&mut self) {
        let here: BTreeSet<Id> = self.members.iter().map(|m| m.body).collect();
        for p in &mut self.pairs {
            for b in p.iter_mut() {
                if b.is_some_and(|b| !here.contains(&b)) {
                    *b = None;
                }
            }
        }
    }

    /// After a leave (#6491): pairs left with one member each close up, the last such pair's member taking the free
    /// place of the first, until at most one member waits alone. Returns the members that changed place, in order;
    /// [`Node::pair_members`] then seats anyone unpaired.
    pub fn close_pairs(&mut self) -> Vec<Id> {
        self.free_places();
        let mut moved = Vec::new();
        loop {
            let halves: Vec<usize> = (0..self.pairs.len())
                .filter(|k| self.pairs[*k].iter().flatten().count() == 1)
                .collect();
            let [first, .., last] = halves[..] else {
                break;
            };
            let Some(body) = self.pairs[last].iter_mut().find_map(Option::take) else {
                break;
            };
            let p = &mut self.pairs[first];
            p[usize::from(p[0].is_some())] = Some(body);
            moved.push(body);
        }
        moved
    }

    /// `body`'s partner (#6491): the other member of its pair, if that place is held.
    pub fn partner(&self, body: Id) -> Option<Id> {
        self.pairs.iter().find_map(|p| match p {
            [Some(a), b] if *a == body => *b,
            [a, Some(b)] if *b == body => *a,
            _ => None,
        })
    }

    /// Where `body` stands among the pairs (#6491): its pair's index and its place in it (0 or 1).
    pub fn pair_place(&self, body: Id) -> Option<(usize, usize)> {
        self.pairs.iter().enumerate().find_map(|(k, p)| {
            p.iter()
                .position(|b| *b == Some(body))
                .map(|side| (k, side))
        })
    }

    /// The pairs' field value ([`F_PAIRS`]).
    pub fn pairs_value(&self) -> Value {
        Value::Array(
            self.pairs
                .iter()
                .map(|p| {
                    Value::Array(
                        p.iter()
                            .map(|b| b.map_or(Value::Uint(0), Id::to_value))
                            .collect(),
                    )
                })
                .collect(),
        )
    }

    /// The members' field value.
    pub fn members_value(&self) -> Value {
        Value::Array(
            self.members
                .iter()
                .map(|m| {
                    Value::Array(vec![
                        Value::Text(m.role.clone()),
                        m.body.to_value(),
                        m.soul.to_value(),
                        m.link.to_value(),
                        m.intent.to_value(),
                    ])
                })
                .collect(),
        )
    }

    /// Every field the node holds.
    pub fn fields(&self) -> BTreeMap<u64, Value> {
        BTreeMap::from([
            (F_REVISION, Value::Uint(self.revision)),
            (
                F_STATE,
                Value::Uint(match self.state {
                    State::Proposed => 1,
                    State::Started => 2,
                }),
            ),
            (F_EXPIRES, int(self.expires)),
            (F_MEMBERS, self.members_value()),
        ])
        .into_iter()
        .chain((!self.pairs.is_empty()).then(|| (F_PAIRS, self.pairs_value())))
        .collect()
    }

    /// Reads the node back from its fields (`not-an-activity` when one is missing or malformed).
    pub fn from_fields(f: &BTreeMap<u64, Value>) -> R<Node> {
        let revision = uint(f.get(&F_REVISION), "the revision")?;
        let state = match f.get(&F_STATE) {
            Some(Value::Uint(1)) => State::Proposed,
            Some(Value::Uint(2)) => State::Started,
            _ => return refuse("not-an-activity", "the state is 1 or 2"),
        };
        let expires = match f.get(&F_EXPIRES) {
            Some(Value::Uint(n)) => Micros::try_from(*n).unwrap_or(Micros::MAX),
            Some(Value::Nint(n)) => -1 - Micros::try_from(*n).unwrap_or(Micros::MAX - 1),
            _ => return refuse("not-an-activity", "the expiry"),
        };
        let Some(Value::Array(ms)) = f.get(&F_MEMBERS) else {
            return refuse("not-an-activity", "the members are a list");
        };
        let mut members = Vec::new();
        for m in ms {
            let Value::Array(m) = m else {
                return refuse("not-an-activity", "a member is a list");
            };
            let [Value::Text(role), body, soul, link, intent] = m.as_slice() else {
                return refuse(
                    "not-an-activity",
                    "a member is [role, body, soul, link, intent]",
                );
            };
            members.push(Member {
                role: role.clone(),
                body: read_id(body)?,
                soul: read_id(soul)?,
                link: read_id(link)?,
                intent: read_id(intent)?,
            });
        }
        // #6491: absent on a kind not in pairs, and on a node whose members were never paired.
        let mut pairs = Vec::new();
        match f.get(&F_PAIRS) {
            None => {}
            Some(Value::Array(ps)) => {
                for p in ps {
                    let place = |v: &Value| match v {
                        Value::Uint(0) => Ok(None),
                        v => read_id(v).map(Some),
                    };
                    match p {
                        Value::Array(p) if p.len() == 2 => {
                            pairs.push([place(&p[0])?, place(&p[1])?])
                        }
                        _ => return refuse("not-an-activity", "a pair is [body or 0, body or 0]"),
                    }
                }
            }
            Some(_) => return refuse("not-an-activity", "the pairs are a list"),
        }
        Ok(Node {
            revision,
            state,
            expires,
            members,
            pairs,
        })
    }
}

// --- Offers (Engine v2 E8, #2779) ------------------------------------------------------------------------------------

/// An offer: a proposal of a two-role kind with the asker already in its role, asked of other bodies until it
/// expires. `souls:offer {1: activity, 2: kind, 3: [body asked, ...], 4: expires µs, 5: the asker's body}`, one
/// effect however many it asks; 6 names the thing a give hands over, and a group's offer to several says how long
/// each accept keeps it open (7, µs) and the latest it stays open (8, µs). The bodies asked are resolved when it is
/// written (T8): one who comes in later was not.
pub const OFFER: &str = "souls:offer";
/// An answer of no: `souls:offer-declined {1: offer, 2: the asker's body, 3: [the body that declined]}`.
pub const OFFER_DECLINED: &str = "souls:offer-declined";
/// No answer in time: `souls:offer-lapsed {1: offer, 2: the asker's body, 3: [body, ...]}`, the bodies that did not
/// answer the offer, or those whose accepted pair waited past its own expiry (then 4 is that pair's activity).
pub const OFFER_LAPSED: &str = "souls:offer-lapsed";

/// The bodies an offer's event is addressed to, for the queue of events addressed to a Soul (R4): an offer goes to
/// each body asked, a refusal to the asker, and a lapse to the asker and to the bodies it names (those that did not
/// answer, or those whose accepted pair never started), so no one is left waiting on an offer that is gone.
/// `None` for any other event.
pub fn addressed(name: &str, fields: &BTreeMap<u64, Value>) -> Option<BTreeSet<Id>> {
    let listed = |v: Option<&Value>| -> BTreeSet<Id> {
        match v {
            Some(Value::Array(a)) => a.iter().filter_map(|x| read_id(x).ok()).collect(),
            _ => BTreeSet::new(),
        }
    };
    match (name, fields.get(&3), fields.get(&2)) {
        (OFFER, Some(Value::Array(_)), _) => Some(listed(fields.get(&3))),
        (OFFER_DECLINED, _, Some(asker)) => Some(read_id(asker).into_iter().collect()),
        (OFFER_LAPSED, asked, Some(asker)) => {
            let mut to = listed(asked);
            to.extend(read_id(asker));
            Some(to)
        }
        (OFFER | OFFER_DECLINED | OFFER_LAPSED, _, _) => Some(BTreeSet::new()),
        _ => None,
    }
}

/// The events of an activity its members are told wherever they stand (0.135): a join (an offer's answer of yes), its
/// start, a leave, its end (`souls:activity-ended`, at a member's body), its expiry, a carry's set-down, (#5412) a
/// crew's `souls:activity-ready` and (#8306) the world's word that it could not let a member out at an end
/// (`souls:not-released`, at that member's body, to it alone), each with
/// the activity in field 1 or as the node it is written at. The view tier addresses each to the bodies that were
/// members as it was written and those it made members (`worldd`'s hub keeps the membership links).
pub const TO_MEMBERS: [&str; 9] = [
    "souls:activity-joined",
    "souls:activity-started",
    "souls:activity-left",
    "souls:activity-ended",
    "souls:activity-expired",
    "souls:carry-set-down",
    // #5412: a crew ready for its load's next step.
    "souls:activity-ready",
    // #5378: a member whose Soul's client was away too long, taken out.
    MEMBER_GONE,
    NOT_RELEASED,
];

/// The world's word, at a member's body, that its role's exit did not let it out at a timed thing's end (#7911):
/// `{1: the thing, 2: why, 3: its words, 4: [role], 5: the timed thing}`.
pub const NOT_RELEASED: &str = "souls:not-released";

/// How long a member's Soul's client may be away before the world takes the member out of the activity (#5378, T8
/// of #5269): two minutes of world time. Its place is free again and the rest are told ([`MEMBER_GONE`]).
pub const GONE_AFTER: Micros = 120_000_000;

/// A member taken out because its Soul's client was away [`GONE_AFTER`] (#5378):
/// `souls:member-gone {1: activity, 2: body, 3: Soul, 4: away since µs}`, at the activity's node (at the body when
/// the node went with it), acted and caused by the world. A membership change only: the body is not moved.
pub const MEMBER_GONE: &str = "souls:member-gone";

/// Whether an event named `name` is one an activity's members are told ([`TO_MEMBERS`]).
pub fn to_members(name: &str) -> bool {
    TO_MEMBERS.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{Minter, Scope};

    fn n(s: &str) -> Name {
        Name::new(s).expect("a name")
    }

    fn kind(roles: &[&str], leave: u64) -> Value {
        let rs = roles
            .iter()
            .map(|r| {
                Value::Map(BTreeMap::from([
                    (1, Value::Text(n(r))),
                    (2, Value::Text(n("p"))),
                    (
                        3,
                        Value::Array(vec![Value::Map(BTreeMap::from([
                            (1, Value::Uint(2)),
                            (2, Value::Uint(3)),
                        ]))]),
                    ),
                ]))
            })
            .collect();
        Value::Map(BTreeMap::from([
            (1, Value::Text(n("test:pair@1"))),
            (2, Value::Uint(1)),
            (3, Value::Array(rs)),
            (4, Value::Uint(60_000_000)),
            (5, Value::Uint(leave)),
        ]))
    }

    #[test]
    fn a_kind_reads_and_a_bad_one_is_refused_by_name() {
        let k = ActivityKind::from_value(&kind(&["a", "b"], 500_000)).expect("a kind");
        assert_eq!(k.roles.len(), 2);
        assert_eq!(k.shape(&k.roles[0]).claims, vec![Want::One(Class::Gaze)]);
        let name = |v| ActivityKind::from_value(&v).expect_err("refused").name;
        assert_eq!(name(kind(&["a"], 1)), "activity-roles-too-few");
        assert_eq!(name(kind(&["a", "a"], 1)), "role-duplicate");
        assert_eq!(name(kind(&["a", "b"], 0)), "activity-leave-out-of-range");
        assert_eq!(
            name(kind(&["a", "b"], 10_000_001)),
            "activity-leave-out-of-range"
        );
    }

    /// #6481: a role's field 5 is its stands or its shape; a shape's absent facing is its shape's own.
    #[test]
    fn a_role_reads_a_shape_in_place_of_stands() {
        let with = |five: Value| {
            let Value::Map(mut k) = kind(&["a", "b"], 500_000) else {
                unreachable!()
            };
            let Some(Value::Array(rs)) = k.get_mut(&3) else {
                unreachable!()
            };
            let Value::Map(r) = &mut rs[1] else {
                unreachable!()
            };
            r.insert(5, five);
            ActivityKind::from_value(&Value::Map(k))
        };
        let ring = with(Value::Map(BTreeMap::from([
            (1, Value::Uint(1)),
            (2, Value::Uint(900_000)),
        ])))
        .expect("a ring");
        let b = &ring.roles[1];
        assert_eq!(
            b.shape,
            Some(Arrange {
                shape: Shape::Ring,
                apart: Some(900_000),
                row: None,
                facing: Facing::Centre,
            })
        );
        assert!(b.stands.is_empty());
        // The other role names no stands: it stands on the ring too, ahead of its members.
        assert_eq!(
            ring.arranged(&ring.roles[0]).map(|r| &r.name),
            Some(&b.name)
        );
        assert!(ring.shaped() && ring.places_anyone());
        let rows = with(Value::Map(BTreeMap::from([(1, Value::Uint(2))]))).expect("rows");
        assert_eq!(rows.roles[1].shape.map(|a| a.facing), Some(Facing::Front));
        for bad in [
            BTreeMap::from([(1, Value::Uint(9))]),
            BTreeMap::from([(1, Value::Uint(1)), (4, Value::Uint(1))]),
            BTreeMap::from([(1, Value::Uint(2)), (3, Value::Uint(3))]),
            BTreeMap::from([(1, Value::Uint(1)), (2, Value::Uint(0))]),
        ] {
            assert_eq!(
                with(Value::Map(bad.clone())).expect_err("refused").name,
                "not-an-activity",
                "{bad:?}"
            );
        }
    }

    #[test]
    fn an_offer_goes_to_those_asked_its_decline_to_the_asker_and_its_lapse_to_both() {
        let mut mint = Minter::new(Scope([0xe8; 16]));
        let mut id = || mint.mint().expect("an id");
        let (asker, a, b) = (id(), id(), id());
        let offer = BTreeMap::from([
            (1, id().to_value()),
            (3, Value::Array(vec![a.to_value(), b.to_value()])),
            (5, asker.to_value()),
        ]);
        assert_eq!(addressed(OFFER, &offer), Some(BTreeSet::from([a, b])));
        let lapsed = BTreeMap::from([(2, asker.to_value()), (3, Value::Array(vec![a.to_value()]))]);
        assert_eq!(
            addressed(OFFER_LAPSED, &lapsed),
            Some(BTreeSet::from([asker, a])),
            "a lapse reaches the asker and the body that did not answer"
        );
        let declined =
            BTreeMap::from([(2, asker.to_value()), (3, Value::Array(vec![b.to_value()]))]);
        assert_eq!(
            addressed(OFFER_DECLINED, &declined),
            Some(BTreeSet::from([asker])),
            "a decline reaches the asker alone"
        );
        assert_eq!(addressed("souls:said", &lapsed), None);
    }

    #[test]
    fn a_node_round_trips_through_its_fields() {
        let mut mint = Minter::new(Scope([0xb5; 16]));
        let mut id = || mint.mint().expect("an id");
        let node = Node {
            revision: 3,
            state: State::Started,
            expires: 1_000,
            members: vec![Member {
                role: n("a"),
                body: id(),
                soul: id(),
                link: id(),
                intent: id(),
            }],
            pairs: Vec::new(),
        };
        assert_eq!(Node::from_fields(&node.fields()).expect("reads"), node);
    }

    /// #7725: a crew's node as the world keeps it, its own fields and a kept hold's count beside them ([`F_KEPT`]),
    /// reads back as the node it saved; the node's own numbers are each taken once.
    #[test]
    fn a_crews_node_with_a_kept_hold_reads_back_as_saved() {
        let mut mint = Minter::new(Scope([0x77; 16]));
        let mut id = || mint.mint().expect("an id");
        let body = id();
        let node = Node {
            revision: 1,
            state: State::Started,
            expires: 0,
            members: vec![Member {
                role: n("a"),
                body,
                soul: id(),
                link: id(),
                intent: id(),
            }],
            pairs: vec![[Some(body), None]],
        };
        let mut saved = node.fields();
        saved.insert(F_KEPT, Value::Uint(1));
        assert_eq!(Node::from_fields(&saved).expect("reads"), node);
        let mut seen = BTreeSet::new();
        assert!(
            NODE_FIELDS.iter().all(|f| seen.insert(*f)),
            "{NODE_FIELDS:?}"
        );
    }

    /// #6491: members pair in joining order, 0 and 1, 2 and 3; one whose partner leaves keeps its place and waits, and
    /// the next to join takes the free place beside it; the pairs round-trip through the node, and a node without
    /// them reads as pairing nobody.
    #[test]
    fn members_pair_in_joining_order_and_a_joiner_takes_a_free_place() {
        let mut mint = Minter::new(Scope([0x64; 16]));
        let mut id = || mint.mint().expect("an id");
        let mut member = || Member {
            role: n("a"),
            body: id(),
            soul: id(),
            link: id(),
            intent: id(),
        };
        let ms: Vec<Member> = (0..6).map(|_| member()).collect();
        let b: Vec<Id> = ms.iter().map(|m| m.body).collect();
        let mut node = Node {
            revision: 1,
            state: State::Started,
            expires: 0,
            members: ms[..5].to_vec(),
            pairs: Vec::new(),
        };
        let fields = node.fields();
        assert!(!fields.contains_key(&F_PAIRS));
        assert!(Node::from_fields(&fields).expect("reads").pairs.is_empty());
        node.pair_members();
        assert_eq!(
            node.pairs,
            vec![
                [Some(b[0]), Some(b[1])],
                [Some(b[2]), Some(b[3])],
                [Some(b[4]), None]
            ]
        );
        assert_eq!(node.partner(b[1]), Some(b[0]));
        assert_eq!(node.partner(b[4]), None, "an odd member has none");
        // b[2] leaves: b[3] keeps its place and waits; b[4] is not moved over to it.
        node.members.retain(|m| m.body != b[2]);
        node.pair_members();
        assert_eq!(node.partner(b[3]), None);
        assert_eq!(node.pair_place(b[3]), Some((1, 1)));
        assert_eq!(node.pair_place(b[4]), Some((2, 0)));
        // The next to join takes the first free place of a pair with one member: beside b[3].
        node.members.push(ms[5].clone());
        node.pair_members();
        assert_eq!(node.pairs[1], [Some(b[5]), Some(b[3])]);
        assert_eq!(node.partner(b[3]), Some(b[5]));
        assert_eq!(Node::from_fields(&node.fields()).expect("reads"), node);
        // A pair emptied in the middle keeps its place; trailing empty pairs go.
        node.members.retain(|m| m.body != b[5] && m.body != b[3]);
        node.pair_members();
        assert_eq!(node.pairs.len(), 3);
        assert_eq!(node.pairs[1], [None, None]);
        node.members.retain(|m| m.body != b[4]);
        node.pair_members();
        assert_eq!(node.pairs, vec![[Some(b[0]), Some(b[1])]]);
    }
}
