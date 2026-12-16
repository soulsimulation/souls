//! Moves as data (Engine v2 B2, #2681): every timed thing a body does is one [`Move`] read from data, and the engine
//! runs it on timers alone (`sim::moves`). No code names a move.
//!
//! - **What a move states.** Its name and revision; what it claims, blocks and is cancelled by (T9's own terms,
//!   `v2/docs/bodies.md` rules 2 to 4, so a move is a claim like any skill's); its phases, each a name and a length in
//!   microseconds, never ticks; its effector (the part that reaches) and its reach in µm; and the contact point it
//!   reaches for, by name, on the thing it acts on (K3's named points).
//! - **Phases.** A phase includes its start and excludes its end. Contact is one instant: the end of the first phase
//!   (start-up), which is the start of the second. A contact that lasts is a phase after it. At least two phases.
//! - **Reach** is one distance from the effector, asked of the geometry; the engine solves no limbs. A move that touches
//!   reaches at most [`REACH_MOST`]: a straight arm pops in the viewer, so a move reaches less than a full arm. A move
//!   that **aims** ([`Effector::Aim`]: a point, a wave, a nod, a bow, a look) touches nothing: its reach is sight, at most
//!   [`AIM_MOST`] (0.134 B1).
//! - **The record** ([`MoveRecord`]) is what the log carries of one move in progress: the move and its revision, the
//!   limbs it holds, the thing and the contact point, its start and each phase's end, and, once over, how it ended.
//!
//! Decoded from `{1: name, 2: revision, 3: [want, ...], 4: [class, ...] blocks, 5: [class, ...] cancelled by,
//! 6: [{1: phase, 2: µs}, ...], 7: effector, 8: reach µm, 9: contact point}`, a want `{1: 1 every | 2 one | 3 named,
//! 2: class number or resource name}`, an effector `{1: 1}` the body, `{1: 2}` the resource the move holds, or
//! `{1: 3, 2: point}` a named point of the thing held in it, or `{1: 4}` none: the move aims. Fixtures: `v2/crates/replica/fixtures/moves/`.
//!
//! - **Going round** (#7374). A move may go once round its contact ([`Round`]): from contact its hand keeps hold of
//!   the point while its legs take the body round it, on the side the round names, at the distance it stood, in the
//!   time the round states. Its last phase holds (the round ends it), and it claims the legs. `{13: {1: 1 left | 2
//!   right, 2: µs}}`, written only when set, so a move without it keeps its hash. Who takes the steps is the world's
//!   (`sim::forms`, `skills::round`); the move only says so.
//!
//! - **Moves come from content** (F13, #3383). A `souls-move/1` entry (`content/moves/<name>.json`, SA-D4) is read by
//!   [`Move::from_entry`], and a world's moves are a [`Library`]: each move by its hash (`souls/move/1` over its
//!   encoded value, `v2/docs/ids.md` rule 16), which is its revision, and each name's current revision.

use std::collections::BTreeMap;

use crate::bodies::{Class, SkillShape, Want};
use crate::effects::Refusal;
use crate::encode::{Name, Value, encode};
use crate::ids::{Hash, Id, Purpose};
use crate::rules::json::{Value as J, parse};
use crate::time::Micros;

type R<T> = Result<T, Refusal>;

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

/// The longest reach a move may state, µm: under a full arm, so the viewer's arm never pops straight.
pub const REACH_MOST: i64 = 700_000;
/// The longest reach an aimed move ([`Effector::Aim`]) may state, µm: sight, not an arm (0.134 B1).
pub const AIM_MOST: i64 = 20_000_000;

/// The part a move reaches with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effector {
    /// 1: the body itself (its root), reaching a seat.
    Body,
    /// 2: the resource the move holds (a hand).
    Held,
    /// 3: a named point of the thing held in that resource (a jug's spout); reach is measured from it.
    HeldPoint(Name),
    /// 4: nothing touches: the move aims at its target (a point, a wave, a look), whose distance is its reach, up to
    /// [`AIM_MOST`].
    Aim,
}

impl Effector {
    /// The longest reach a move with this effector may state, µm.
    pub fn reach_most(&self) -> i64 {
        match self {
            Effector::Aim => AIM_MOST,
            _ => REACH_MOST,
        }
    }
}

/// The shortest a round may take, µs: quicker, its body would run.
pub const ROUND_LEAST: Micros = 1_000_000;
/// The longest a round may take with its start-up, µs: within a form step's deadline (10 s), with room for a slow
/// tick.
pub const ROUND_MOST: Micros = 8_000_000;

/// The side a round keeps its contact on, as the body goes ([`Round`]): the hand on that side holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoundSide {
    Left,
    Right,
}

/// Once round the move's contact (#7374): the body goes round the point its hand holds, keeping it on `side`, in
/// `length` µs. The move's last phase holds until the round ends, and it claims the legs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Round {
    pub side: RoundSide,
    pub length: Micros,
}

/// One phase: its name and length, µs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phase {
    pub name: Name,
    pub length: Micros,
    /// The move's last phase may hold (0.134, for holding hands): it has no end of its own and lasts until the move is
    /// released (`sim::moves::Moves::release`); `length` is then only its least. Written `{3: 1}`, and only when set.
    pub held: bool,
}

/// A move, as data.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    pub name: Name,
    pub revision: u64,
    pub claims: Vec<Want>,
    pub blocks: Vec<Class>,
    pub cancelled_by: Vec<Class>,
    pub phases: Vec<Phase>,
    pub effector: Effector,
    /// µm.
    pub reach: i64,
    pub contact: Name,
    /// Made from a seat (#4143): a body a slot holds (seated, lying, in a standing slot) makes it with its legs left to
    /// the slot, which neither its claims nor its blocks take (`sim::forms`): a seated stretch or slump. Written
    /// `{10: 1}`, and only when set, so a move without it keeps its hash.
    pub seated: bool,
    /// Done on the ground (#5729: push-ups, yoga): a body a slot holds standing is refused it `move-needs-ground`
    /// (`sim::forms`), since the slot keeps it on its feet. Written `{11: 1}`, and only when set, so a move without it
    /// keeps its hash.
    pub ground: bool,
    /// Made with what the hand holds (#7243: a toast raises what is held): a one-hand move takes a hand that holds a thing
    /// when one does and its empty hands are known (`sim::moves`), never an empty one in its place. Written `{12: 1}`, and only when set, so a move
    /// without it keeps its hash.
    pub uses_held: bool,
    /// Goes once round its contact ([`Round`], #7374). Written `{13: {..}}`, and only when set, so a move without it
    /// keeps its hash.
    pub round: Option<Round>,
}

fn class(v: &Value) -> R<Class> {
    match v {
        Value::Uint(n) => Class::from_number(*n),
        _ => refuse("not-a-move", "a class is a number"),
    }
}

fn classes(v: Option<&Value>) -> R<Vec<Class>> {
    match v {
        None => Ok(Vec::new()),
        Some(Value::Array(a)) => a.iter().map(class).collect(),
        Some(_) => refuse("not-a-move", "a list of classes"),
    }
}

fn uint(v: Option<&Value>, what: &str) -> R<u64> {
    match v {
        Some(Value::Uint(n)) => Ok(*n),
        _ => refuse("not-a-move", format!("{what} is a whole number")),
    }
}

fn text(v: Option<&Value>, what: &str) -> R<Name> {
    match v {
        Some(Value::Text(t)) => Ok(t.clone()),
        _ => refuse("not-a-move", format!("{what} is a name")),
    }
}

fn int(n: i64) -> Value {
    match u64::try_from(n) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(n.unsigned_abs() - 1),
    }
}

impl Move {
    /// Reads a move, refusing by name: `not-a-move` (unknown fields included), `class-unknown`,
    /// `move-phases-too-few` (fewer than two), `move-phase-empty` (a length of zero), `move-reach-out-of-range`
    /// (none, or above [`REACH_MOST`]), `move-round-not-held` (a round whose last phase does not hold, or that does not
    /// claim every leg, or a move that aims), `move-round-out-of-range` (a round quicker than [`ROUND_LEAST`], or longer
    /// with its start-up than [`ROUND_MOST`]).
    pub fn from_value(v: &Value) -> R<Move> {
        let Value::Map(m) = v else {
            return refuse("not-a-move", "a move is a map");
        };
        if let Some(k) = m.keys().find(|k| **k == 0 || **k > 13) {
            return refuse("not-a-move", format!("field {k}"));
        }
        let name = text(m.get(&1), "the name")?;
        let revision = uint(m.get(&2), "the revision")?;
        let Some(Value::Array(ws)) = m.get(&3) else {
            return refuse("not-a-move", "claims are a list of wants");
        };
        let mut claims = Vec::new();
        for w in ws {
            let Value::Map(w) = w else {
                return refuse("not-a-move", "a want is a map");
            };
            claims.push(match (w.get(&1), w.get(&2)) {
                (Some(Value::Uint(1)), Some(c)) => Want::All(class(c)?),
                (Some(Value::Uint(2)), Some(c)) => Want::One(class(c)?),
                (Some(Value::Uint(3)), Some(Value::Text(r))) => Want::Named(r.clone()),
                _ => return refuse("not-a-move", "a want is {1: 1|2|3, 2: class or name}"),
            });
        }
        if claims.is_empty() {
            return refuse("not-a-move", "a move claims something");
        }
        let blocks = classes(m.get(&4))?;
        let cancelled_by = classes(m.get(&5))?;
        let Some(Value::Array(ps)) = m.get(&6) else {
            return refuse("not-a-move", "phases are a list");
        };
        let mut phases = Vec::new();
        for p in ps {
            let Value::Map(p) = p else {
                return refuse("not-a-move", "a phase is {1: name, 2: µs}");
            };
            let pname = text(p.get(&1), "a phase's name")?;
            let length = uint(p.get(&2), "a phase's length")?;
            if length == 0 {
                return refuse("move-phase-empty", pname.as_str());
            }
            let length =
                i64::try_from(length).or_else(|_| refuse("not-a-move", "a phase's length"))?;
            let held = match p.get(&3) {
                None => false,
                Some(Value::Uint(1)) => true,
                Some(_) => return refuse("not-a-move", "a phase holds as {3: 1}"),
            };
            phases.push(Phase {
                name: pname,
                length,
                held,
            });
        }
        if phases.iter().rev().skip(1).any(|p| p.held) {
            return refuse(
                "move-held-not-last",
                format!("{}: only the last phase may hold", name.as_str()),
            );
        }
        if phases.len() < 2 {
            return refuse(
                "move-phases-too-few",
                format!("{}: start-up, then at least one more", name.as_str()),
            );
        }
        let effector = match m.get(&7) {
            Some(Value::Map(e)) => match (e.get(&1), e.get(&2)) {
                (Some(Value::Uint(1)), None) => Effector::Body,
                (Some(Value::Uint(2)), None) => Effector::Held,
                (Some(Value::Uint(3)), Some(Value::Text(p))) => Effector::HeldPoint(p.clone()),
                (Some(Value::Uint(4)), None) => Effector::Aim,
                _ => {
                    return refuse(
                        "not-a-move",
                        "an effector is {1: 1|2|4} or {1: 3, 2: point}",
                    );
                }
            },
            _ => return refuse("not-a-move", "a move has an effector"),
        };
        let reach = uint(m.get(&8), "the reach")?;
        let reach = i64::try_from(reach).unwrap_or(i64::MAX);
        let most = effector.reach_most();
        if reach == 0 || reach > most {
            return refuse(
                "move-reach-out-of-range",
                format!("{}: {reach} µm; 1 to {most}", name.as_str()),
            );
        }
        let contact = text(m.get(&9), "the contact point")?;
        let seated = match m.get(&10) {
            None => false,
            Some(Value::Uint(1)) => true,
            Some(_) => return refuse("not-a-move", "a move made in a slot is {10: 1}"),
        };
        let ground = match m.get(&11) {
            None => false,
            Some(Value::Uint(1)) => true,
            Some(_) => return refuse("not-a-move", "a move done on the ground is {11: 1}"),
        };
        let uses_held = match m.get(&12) {
            None => false,
            Some(Value::Uint(1)) => true,
            Some(_) => {
                return refuse(
                    "not-a-move",
                    "a move made with what the hand holds is {12: 1}",
                );
            }
        };
        let round = match m.get(&13) {
            None => None,
            Some(Value::Map(r)) => {
                let side = match r.get(&1) {
                    Some(Value::Uint(1)) => RoundSide::Left,
                    Some(Value::Uint(2)) => RoundSide::Right,
                    _ => return refuse("not-a-move", "a round's side is {1: 1|2}"),
                };
                let length = uint(r.get(&2), "a round's length")?;
                if length == 0 || r.keys().any(|k| *k == 0 || *k > 2) {
                    return refuse("not-a-move", "a round is {1: side, 2: µs above zero}");
                }
                let length = i64::try_from(length).unwrap_or(i64::MAX);
                // The round starts at contact, after every phase but the held last one.
                let before: Micros = phases.iter().filter(|p| !p.held).map(|p| p.length).sum();
                if length < ROUND_LEAST || before.saturating_add(length) > ROUND_MOST {
                    return refuse(
                        "move-round-out-of-range",
                        format!(
                            "{}: {length} µs after {before} µs; at least {ROUND_LEAST}, at most {ROUND_MOST} in all",
                            name.as_str()
                        ),
                    );
                }
                Some(Round { side, length })
            }
            Some(_) => return refuse("not-a-move", "a round is a map"),
        };
        // A round's steps are the body's velocity, which only a driver holding every leg sets.
        let legs = claims.contains(&Want::All(Class::Locomotion));
        if round.is_some()
            && (!phases.last().is_some_and(|p| p.held) || !legs || effector == Effector::Aim)
        {
            return refuse(
                "move-round-not-held",
                format!(
                    "{}: a round holds its last phase, claims the legs and reaches with a hand",
                    name.as_str()
                ),
            );
        }
        Ok(Move {
            name,
            revision,
            claims,
            blocks,
            cancelled_by,
            phases,
            effector,
            reach,
            contact,
            seated,
            ground,
            uses_held,
            round,
        })
    }

    /// The move as a claim on a body (T9 rule 3).
    pub fn shape(&self) -> SkillShape {
        SkillShape {
            name: self.name.clone(),
            claims: self.claims.clone(),
            blocks: self.blocks.clone(),
            cancelled_by: self.cancelled_by.clone(),
        }
    }

    /// The whole move's length, µs.
    pub fn length(&self) -> Micros {
        self.phases.iter().map(|p| p.length).sum()
    }

    /// The move as data: what [`Move::from_value`] reads.
    pub fn to_value(&self) -> Value {
        let map = |pairs: [(u64, Value); 2]| Value::Map(BTreeMap::from(pairs));
        let classes =
            |cs: &[Class]| Value::Array(cs.iter().map(|c| Value::Uint(number(c))).collect());
        let want = |w: &Want| match w {
            Want::All(c) => map([(1, Value::Uint(1)), (2, Value::Uint(number(c)))]),
            Want::One(c) => map([(1, Value::Uint(2)), (2, Value::Uint(number(c)))]),
            Want::Named(r) => map([(1, Value::Uint(3)), (2, Value::Text(r.clone()))]),
        };
        let effector = match &self.effector {
            Effector::Body => Value::Map(BTreeMap::from([(1, Value::Uint(1))])),
            Effector::Held => Value::Map(BTreeMap::from([(1, Value::Uint(2))])),
            Effector::HeldPoint(p) => map([(1, Value::Uint(3)), (2, Value::Text(p.clone()))]),
            Effector::Aim => Value::Map(BTreeMap::from([(1, Value::Uint(4))])),
        };
        let phases = self
            .phases
            .iter()
            .map(|p| {
                let mut m = BTreeMap::from([(1, Value::Text(p.name.clone())), (2, int(p.length))]);
                if p.held {
                    m.insert(3, Value::Uint(1));
                }
                Value::Map(m)
            })
            .collect();
        let mut m = BTreeMap::from([
            (1, Value::Text(self.name.clone())),
            (2, Value::Uint(self.revision)),
            (3, Value::Array(self.claims.iter().map(want).collect())),
            (4, classes(&self.blocks)),
            (5, classes(&self.cancelled_by)),
            (6, Value::Array(phases)),
            (7, effector),
            (8, int(self.reach)),
            (9, Value::Text(self.contact.clone())),
        ]);
        if self.seated {
            m.insert(10, Value::Uint(1));
        }
        if self.ground {
            m.insert(11, Value::Uint(1));
        }
        if self.uses_held {
            m.insert(12, Value::Uint(1));
        }
        if let Some(r) = &self.round {
            let side = match r.side {
                RoundSide::Left => 1,
                RoundSide::Right => 2,
            };
            m.insert(
                13,
                Value::Map(BTreeMap::from([(1, Value::Uint(side)), (2, int(r.length))])),
            );
        }
        Value::Map(m)
    }

    /// The move's revision: the hash of its meaning, `souls/move/1` over its encoded value (`v2/docs/ids.md`
    /// rule 16). A retuned phase is a new revision, and the old one keeps its hash.
    pub fn hash(&self) -> R<Hash> {
        let bytes = encode(&self.to_value()).map_err(|e| Refusal {
            name: "not-a-move",
            detail: e.to_string(),
        })?;
        Ok(Hash::of(Purpose::Move, &bytes))
    }

    /// Reads a `souls-move/1` entry (SA-D4, `content/moves`, `docs/soul-actions/entry-format.md`), as R2's JSON, and
    /// checks it as [`Move::from_value`] does. Its name is in the `souls` namespace, as a form's bare move name is.
    /// Each class it claims is one resource of that class; `claim_taken` in `cancels_on` makes a claim on any class it
    /// claims cancel it (reach at contact is always asked, `sim::moves`). Its phases keep the entry's order, start-up
    /// first and recovery last, each named for its key without `_us`. The effector `hand` is the hand the move holds;
    /// `held_point`, a point of the thing held in it, reaches from that hand through a held tool's tip, which the
    /// geometry names (B4, `sim::moves::Reach::tip`). An entry names no contact point, since a form's `move` step
    /// names it (`at`), so `souls:contact` stands in. An entry's revision number is 1: its hash tells revisions apart.
    pub fn from_entry(e: &J) -> R<Move> {
        if e.get("format").and_then(J::str) != Some("souls-move/1") {
            return refuse("not-a-move", "format: souls-move/1");
        }
        let Some(bare) = e.get("move").and_then(J::str) else {
            return refuse("not-a-move", "move: a name");
        };
        let claimed = entry_classes(e, "claims")?;
        let cancels = match e.get("cancels_on") {
            None => Vec::new(),
            Some(J::Arr(a)) => a.iter().filter_map(J::str).collect(),
            Some(_) => return refuse("not-a-move", "cancels_on: a list"),
        };
        let effector = match e.get("effector").and_then(J::str) {
            Some("hand" | "held_point") => Effector::Held,
            Some("aim") => Effector::Aim,
            _ => return refuse("not-a-move", "effector: hand, held_point or aim"),
        };
        let Some(ps) = e.get("phases").and_then(J::obj) else {
            return refuse("not-a-move", "phases: a table of µs");
        };
        let (first, last) = (
            ps.first().map(|p| p.0.as_str()),
            ps.last().map(|p| p.0.as_str()),
        );
        if first != Some("start_up_us") || !matches!(last, Some("recovery_us" | "hold_us")) {
            return refuse(
                "not-a-move",
                format!(
                    "{bare}: phases start with start_up_us and end with recovery_us or hold_us"
                ),
            );
        }
        if ps.iter().rev().skip(1).any(|p| p.0 == "hold_us") {
            return refuse(
                "move-held-not-last",
                format!("{bare}: hold_us is the last phase"),
            );
        }
        let phases = ps
            .iter()
            .map(|(k, v)| {
                let phase = k.strip_suffix("_us").unwrap_or(k).replace('_', "-");
                Ok(Phase {
                    name: entry_name(&format!("souls:{phase}"))?,
                    length: whole(Some(v), k)?,
                    held: k == "hold_us",
                })
            })
            .collect::<R<Vec<Phase>>>()?;
        // A round's legs are all of them (#7374): its steps are the body's velocity.
        let round = e.get("round").is_some();
        let mv = Move {
            name: entry_name(&format!("souls:{bare}"))?,
            revision: 1,
            claims: claimed
                .iter()
                .cloned()
                .map(|c| match c {
                    Class::Locomotion if round => Want::All(c),
                    c => Want::One(c),
                })
                .collect(),
            blocks: entry_classes(e, "blocks")?,
            cancelled_by: match cancels.contains(&"claim_taken") {
                true => claimed,
                false => Vec::new(),
            },
            phases,
            effector,
            reach: whole(e.get("reach_mm"), "reach_mm")?.saturating_mul(1000),
            contact: entry_name("souls:contact")?,
            seated: matches!(e.get("seated"), Some(J::Bool(true))),
            ground: matches!(e.get("ground"), Some(J::Bool(true))),
            uses_held: matches!(e.get("uses_held"), Some(J::Bool(true))),
            round: match e.get("round") {
                None => None,
                Some(r) => Some(Round {
                    side: match r.get("side").and_then(J::str) {
                        Some("left") => RoundSide::Left,
                        Some("right") => RoundSide::Right,
                        _ => {
                            return refuse(
                                "not-a-move",
                                format!("{bare}: round.side: left or right"),
                            );
                        }
                    },
                    length: whole(r.get("turn_us"), "round.turn_us")?,
                }),
            },
        };
        Move::from_value(&mv.to_value())
    }
}

fn number(c: &Class) -> u64 {
    match c {
        Class::Locomotion => 1,
        Class::Manipulator => 2,
        Class::Gaze => 3,
        Class::Voice => 4,
    }
}

/// A resource class by its entry name: SA-D4's `claims` and `blocks` are classes, never anatomy.
fn class_named(n: &str) -> R<Class> {
    match n {
        "locomotion" => Ok(Class::Locomotion),
        "manipulator" => Ok(Class::Manipulator),
        "gaze" => Ok(Class::Gaze),
        "voice" => Ok(Class::Voice),
        _ => refuse("class-unknown", n),
    }
}

fn entry_name(t: &str) -> R<Name> {
    Name::new(t).ok_or_else(|| Refusal {
        name: "not-a-move",
        detail: format!("{t}: not a name"),
    })
}

fn entry_classes(e: &J, key: &str) -> R<Vec<Class>> {
    let Some(a) = e.get(key).and_then(J::arr) else {
        return refuse("not-a-move", format!("{key}: a list of classes"));
    };
    a.iter()
        .map(|c| match c.str() {
            Some(n) => class_named(n),
            None => refuse("not-a-move", format!("{key}: a list of classes")),
        })
        .collect()
}

/// A whole number above zero in an entry, as µs or mm.
fn whole(v: Option<&J>, what: &str) -> R<i64> {
    match v {
        Some(J::Int(n)) if *n > 0 => {
            i64::try_from(*n).or_else(|_| refuse("not-a-move", format!("{what}: too large")))
        }
        _ => refuse("not-a-move", format!("{what}: a whole number above zero")),
    }
}

/// The moves a world has loaded, by hash (`v2/docs/ids.md` rule 16). Revisions of one name sit side by side, so a
/// record or a header that names an older one by its hash still finds it; a name's current revision is the one loaded
/// last. No code names a move: what a world can do comes from the entries it loads.
#[derive(Clone, Debug, Default)]
pub struct Library {
    by_hash: BTreeMap<Hash, Move>,
    current: BTreeMap<Name, Hash>,
}

impl Library {
    pub fn new() -> Library {
        Library::default()
    }

    /// Adds `mv` as its name's current revision; returns its hash.
    pub fn insert(&mut self, mv: Move) -> R<Hash> {
        let h = mv.hash()?;
        self.current.insert(mv.name.clone(), h);
        self.by_hash.insert(h, mv);
        Ok(h)
    }

    /// Loads `souls-move/1` entries from their texts, each with a label (its file name). A bad one is refused by name
    /// and the rest load. Returns each refusal with its label.
    pub fn load(&mut self, sources: &[(&str, &str)]) -> Vec<(String, Refusal)> {
        let mut refused = Vec::new();
        for (label, text) in sources {
            let read = parse(text)
                .map_err(|e| Refusal {
                    name: "not-a-move",
                    detail: e,
                })
                .and_then(|e| Move::from_entry(&e))
                .and_then(|mv| self.insert(mv));
            if let Err(r) = read {
                refused.push(((*label).to_owned(), r));
            }
        }
        refused
    }

    /// The current revision of the move of this full name (`souls:press`).
    pub fn get(&self, name: &Name) -> Option<&Move> {
        self.by_hash.get(self.current.get(name)?)
    }

    /// The current revision's hash of the move of this full name.
    pub fn revision(&self, name: &Name) -> Option<Hash> {
        self.current.get(name).copied()
    }

    /// The move of this revision, if loaded.
    pub fn by_hash(&self, hash: &Hash) -> Option<&Move> {
        self.by_hash.get(hash)
    }

    /// Every name's current revision, by name: what a form's `move` step can name.
    pub fn current(&self) -> Vec<Move> {
        self.current
            .values()
            .filter_map(|h| self.by_hash.get(h).cloned())
            .collect()
    }

    /// How many names it has.
    pub fn len(&self) -> usize {
        self.current.len()
    }

    pub fn is_empty(&self) -> bool {
        self.current.is_empty()
    }
}

/// How a move ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    pub at: Micros,
    /// `done`, or the name of what cancelled it.
    pub how: Name,
}

/// Where and when a move's body lands from the glide its contact began (#6951): a step off a seat at the world's own
/// pace. `at` world µs, `on` the node whose frame `position` (µm) is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Landing {
    pub at: Micros,
    pub on: Id,
    pub position: crate::pose::Vec3,
}

/// Where on its thing a move's contact point is (#8300): in the frame of `on`, the thing the move acts on, µm, as
/// the move's contact begins (`at`) and as the move ends (`to`). The two differ when a moving part of the thing carries
/// the point as the move turns it (a door's handle on its leaf as it opens): the hand rides from one to the other about
/// the part's pivot. What the world publishes so a page puts the hand where the world says it touches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Touch {
    pub on: Id,
    pub at: crate::pose::Vec3,
    pub to: crate::pose::Vec3,
}

impl Touch {
    /// `{1: on, 2: [x, y, z] at contact, 3: [x, y, z] at the end}`.
    pub fn to_value(self) -> Value {
        let p = |v: crate::pose::Vec3| Value::Array(vec![int(v.x), int(v.y), int(v.z)]);
        Value::Map(BTreeMap::from([
            (1, self.on.to_value()),
            (2, p(self.at)),
            (3, p(self.to)),
        ]))
    }
}

/// A line of holds a body climbs (#7373): the points of the holds, foot to top, then of the line's grips (#7525: points
/// only hands hold, never a leg), in one node's frame, and when each of the body's limbs takes or lets go of one. What
/// the world publishes so a page puts each hand and foot where the world says it touches. `on` the node whose frame
/// `line` (µm) is in; its last point is the place the line leads to (the slot's point).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HoldLine {
    pub on: Id,
    pub line: Vec<crate::pose::Vec3>,
    pub contacts: Vec<Contact>,
}

/// One limb taking a hold of a [`HoldLine`] at a world time, or letting go (`hold` none: off the line, on the floor or
/// the place it reached). `limb` is the body's own resource name (a hand or a leg of its family).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Contact {
    pub at: Micros,
    pub limb: Name,
    pub hold: Option<u32>,
}

impl HoldLine {
    /// `{1: on, 2: [[x, y, z], ...], 3: [[at, limb, hold?], ...]}`: a contact with no hold is `[at, limb]`.
    pub fn to_value(&self) -> Value {
        let line = self
            .line
            .iter()
            .map(|p| Value::Array(vec![int(p.x), int(p.y), int(p.z)]))
            .collect();
        let contacts = self
            .contacts
            .iter()
            .map(|c| {
                let mut row = vec![int(c.at), Value::Text(c.limb.clone())];
                if let Some(h) = c.hold {
                    row.push(Value::Uint(u64::from(h)));
                }
                Value::Array(row)
            })
            .collect();
        Value::Map(BTreeMap::from([
            (1, self.on.to_value()),
            (2, Value::Array(line)),
            (3, Value::Array(contacts)),
        ]))
    }
}

/// What the log carries of one move: which move and revision, the limbs it holds, the thing it acts on and the
/// contact point, when it started and when each phase ends (the first is contact), once over, how it ended, and, once
/// its contact began a glide of its body, where and when that glide lands; for a move that climbs a line of holds into
/// or out of a place, the line and its contacts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MoveRecord {
    pub body: Id,
    pub name: Name,
    pub revision: u64,
    pub limbs: Vec<Name>,
    pub target: Id,
    pub contact: Name,
    pub start: Micros,
    pub ends: Vec<Micros>,
    pub ended: Option<Ended>,
    pub land: Option<Landing>,
    pub holds: Option<HoldLine>,
    pub touch: Option<Touch>,
}

impl MoveRecord {
    /// The record planned for `mv` on `body`, holding `limbs`, started at `start`.
    pub fn planned(mv: &Move, body: Id, limbs: Vec<Name>, target: Id, start: Micros) -> MoveRecord {
        let mut at = start;
        let ends = mv
            .phases
            .iter()
            .map(|p| {
                at += p.length;
                // A held phase has no end of its own: it lasts until the move is released.
                if p.held { Micros::MAX } else { at }
            })
            .collect();
        MoveRecord {
            body,
            name: mv.name.clone(),
            revision: mv.revision,
            limbs,
            target,
            contact: mv.contact.clone(),
            start,
            ends,
            ended: None,
            land: None,
            holds: None,
            touch: None,
        }
    }

    /// When contact is: the end of the first phase.
    pub fn contact_at(&self) -> Micros {
        self.ends[0]
    }

    /// `{1: body, 2: move, 3: revision, 4: [limb, ...], 5: target, 6: contact point, 7: start, 8: [phase end, ...],
    /// 9: {1: at, 2: how}, 10: {1: at, 2: on, 3: [x, y, z]}, 11: line of holds, 12: touch}`, 9 only once it has ended, 10
    /// only once it has a landing, 11 only for a climb along a line of holds ([`HoldLine::to_value`]), 12 only for a
    /// contact on a moving part of its thing ([`Touch::to_value`], #8300).
    pub fn to_value(&self) -> Value {
        let mut m = BTreeMap::from([
            (1, self.body.to_value()),
            (2, Value::Text(self.name.clone())),
            (3, Value::Uint(self.revision)),
            (
                4,
                Value::Array(self.limbs.iter().cloned().map(Value::Text).collect()),
            ),
            (5, self.target.to_value()),
            (6, Value::Text(self.contact.clone())),
            (7, int(self.start)),
            (8, Value::Array(self.ends.iter().map(|t| int(*t)).collect())),
        ]);
        if let Some(e) = &self.ended {
            m.insert(
                9,
                Value::Map(BTreeMap::from([
                    (1, int(e.at)),
                    (2, Value::Text(e.how.clone())),
                ])),
            );
        }
        if let Some(l) = &self.land {
            let p = l.position;
            m.insert(
                10,
                Value::Map(BTreeMap::from([
                    (1, int(l.at)),
                    (2, l.on.to_value()),
                    (3, Value::Array(vec![int(p.x), int(p.y), int(p.z)])),
                ])),
            );
        }
        if let Some(h) = &self.holds {
            m.insert(11, h.to_value());
        }
        if let Some(t) = &self.touch {
            m.insert(12, t.to_value());
        }
        Value::Map(m)
    }
}

/// A seat (Engine v2 B3, #2682): one slot of a thing, as its kind's data. Its height above the floor the thing stands on
/// comes from the kind's model geometry (SEATDEF), and its stand point is where a body stands to sit down and is set
/// back on rising, in the slot's frame (x and z). Decoded from `{1: slot, 2: height mm, 3: [x, z] mm}`; fixture
/// `v2/crates/replica/fixtures/seats/`. A seat holds one body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub slot: u64,
    /// µm above the floor, never below it.
    pub height: i64,
    /// µm, x and z in the slot's frame.
    pub stand: [i64; 2],
}

impl Place {
    /// Reads a seat, refusing anything else as `not-a-place` (unknown fields included).
    pub fn from_value(v: &Value) -> R<Place> {
        let um = |v: &Value| match v {
            Value::Uint(n) => i64::try_from(*n).ok()?.checked_mul(1000),
            Value::Nint(n) => (-1 - i64::try_from(*n).ok()?).checked_mul(1000),
            _ => None,
        };
        let Value::Map(m) = v else {
            return refuse("not-a-place", "a place is a map");
        };
        if let Some(k) = m.keys().find(|k| **k == 0 || **k > 3) {
            return refuse("not-a-place", format!("field {k}"));
        }
        let stand = match m.get(&3) {
            Some(Value::Array(a)) if a.len() == 2 => (um(&a[0]), um(&a[1])),
            _ => (None, None),
        };
        match (m.get(&1), m.get(&2).and_then(um), stand) {
            (Some(Value::Uint(slot)), Some(height), (Some(x), Some(z))) if height >= 0 => {
                Ok(Place {
                    slot: *slot,
                    height,
                    stand: [x, z],
                })
            }
            _ => refuse(
                "not-a-place",
                "{1: slot, 2: height mm (not below the floor), 3: [x, z] mm}",
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::fixture_bytes;
    use crate::encode::{decode, encode};
    use crate::ids::{Minter, Scope};

    const DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/moves");

    /// Every fixture move, read by file, never by name.
    fn fixtures() -> Vec<Move> {
        let mut files: Vec<_> = std::fs::read_dir(DIR)
            .expect("the fixtures")
            .map(|e| e.expect("an entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "diag"))
            .collect();
        files.sort();
        files
            .iter()
            .map(|f| {
                let text = std::fs::read_to_string(f).expect("a file");
                let v = decode(&fixture_bytes(&text).expect("bytes"))
                    .expect("decodes")
                    .value;
                Move::from_value(&v).unwrap_or_else(|r| panic!("{}: {r}", f.display()))
            })
            .collect()
    }

    #[test]
    fn every_fixture_reads_and_its_record_encodes() {
        let moves = fixtures();
        assert_eq!(moves.len(), 5);
        let mut mint = Minter::new(Scope([0x2b; 16]));
        let (body, target) = (mint.mint().expect("id"), mint.mint().expect("id"));
        for mv in &moves {
            let shape = mv.shape();
            assert_eq!(shape.name, mv.name);
            let mut r = MoveRecord::planned(mv, body, vec![], target, 1_000);
            assert_eq!(r.contact_at(), 1_000 + mv.phases[0].length);
            assert_eq!(*r.ends.last().expect("an end"), 1_000 + mv.length());
            r.ended = Some(Ended {
                at: r.contact_at(),
                how: Name::new("done").expect("a name"),
            });
            let bytes = encode(&r.to_value()).expect("encodes");
            assert_eq!(decode(&bytes).expect("decodes").value, r.to_value());
        }
    }

    /// #5729: a move without `ground` keeps its record, so its hash: each fixture's bytes, written before the field,
    /// read and written again unchanged (a fixture that leaves out an empty `4`, its blocks, is compared without it).
    /// A ground move writes `{11: 1}` and only that: a new revision, read back the same; any other value there is
    /// refused `not-a-move`.
    #[test]
    fn a_move_without_ground_keeps_its_record_and_a_ground_move_is_a_new_revision() {
        let mut files: Vec<_> = std::fs::read_dir(DIR)
            .expect("the fixtures")
            .map(|e| e.expect("an entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "diag"))
            .collect();
        files.sort();
        assert!(!files.is_empty());
        for f in &files {
            let before =
                fixture_bytes(&std::fs::read_to_string(f).expect("a file")).expect("bytes");
            let Value::Map(was) = decode(&before).expect("decodes").value else {
                panic!("a map");
            };
            let mv = Move::from_value(&Value::Map(was.clone())).expect("a move");
            assert!(!mv.ground, "{}", f.display());
            let Value::Map(mut after) = mv.to_value() else {
                panic!("a map");
            };
            if !was.contains_key(&4) && after.get(&4) == Some(&Value::Array(Vec::new())) {
                after.remove(&4);
            }
            assert_eq!(
                encode(&Value::Map(after)).expect("encodes"),
                before,
                "{}",
                f.display()
            );
            let ground = Move {
                ground: true,
                ..mv.clone()
            };
            let Value::Map(mut m) = ground.to_value() else {
                panic!("a map");
            };
            assert_eq!(m.remove(&11), Some(Value::Uint(1)));
            assert_eq!(
                Value::Map(m.clone()),
                mv.to_value(),
                "only {{11: 1}} is added"
            );
            assert_ne!(ground.hash(), mv.hash());
            assert_eq!(Move::from_value(&ground.to_value()).as_ref(), Ok(&ground));
            m.insert(11, Value::Uint(2));
            let r = Move::from_value(&Value::Map(m)).expect_err("refused");
            assert_eq!(r.name, "not-a-move");
        }
    }

    #[test]
    fn a_bad_move_is_refused_by_name() {
        let good = |reach: u64, phases: Vec<u64>| {
            let ps = phases
                .iter()
                .map(|n| {
                    Value::Map(BTreeMap::from([
                        (1, Value::Text(Name::new("p").expect("n"))),
                        (2, Value::Uint(*n)),
                    ]))
                })
                .collect();
            Value::Map(BTreeMap::from([
                (1, Value::Text(Name::new("m").expect("n"))),
                (2, Value::Uint(1)),
                (
                    3,
                    Value::Array(vec![Value::Map(BTreeMap::from([
                        (1, Value::Uint(2)),
                        (2, Value::Uint(2)),
                    ]))]),
                ),
                (6, Value::Array(ps)),
                (7, Value::Map(BTreeMap::from([(1, Value::Uint(2))]))),
                (8, Value::Uint(reach)),
                (9, Value::Text(Name::new("q").expect("n"))),
            ]))
        };
        assert!(Move::from_value(&good(600_000, vec![1, 1])).is_ok());
        let name = |v| Move::from_value(&v).expect_err("refused").name;
        assert_eq!(name(good(700_001, vec![1, 1])), "move-reach-out-of-range");
        assert_eq!(name(good(0, vec![1, 1])), "move-reach-out-of-range");
        assert_eq!(name(good(1, vec![1])), "move-phases-too-few");
        assert_eq!(name(good(1, vec![1, 0])), "move-phase-empty");
        let Value::Map(mut m) = good(1, vec![1, 1]) else {
            unreachable!()
        };
        m.insert(10, Value::Uint(0));
        assert_eq!(name(Value::Map(m)), "not-a-move");
    }

    /// Every `content/moves` entry, by file, as `(file name, text)`.
    fn entries() -> Vec<(String, String)> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../content/moves");
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .expect("content/moves")
            .map(|e| e.expect("an entry").path())
            .filter(|p| p.extension().is_some_and(|x| x == "json"))
            .collect();
        files.sort();
        files
            .iter()
            .map(|f| {
                let label = f
                    .file_name()
                    .expect("a name")
                    .to_string_lossy()
                    .into_owned();
                (label, std::fs::read_to_string(f).expect("a file"))
            })
            .collect()
    }

    #[test]
    fn every_content_move_loads_by_its_hash() {
        let texts = entries();
        let sources: Vec<(&str, &str)> = texts
            .iter()
            .map(|(l, t)| (l.as_str(), t.as_str()))
            .collect();
        let mut lib = Library::new();
        assert_eq!(lib.load(&sources), Vec::new(), "every entry reads");
        assert_eq!(lib.len(), texts.len());
        for (label, _) in &texts {
            let full =
                Name::new(&format!("souls:{}", label.trim_end_matches(".json"))).expect("a name");
            let mv = lib.get(&full).unwrap_or_else(|| panic!("{label} loaded"));
            let h = lib.revision(&full).expect("a revision");
            assert_eq!(mv.hash().expect("hashes"), h);
            assert_eq!(lib.by_hash(&h), Some(mv));
            assert_eq!(Move::from_value(&mv.to_value()).as_ref(), Ok(mv));
            assert_eq!(
                mv.phases.first().map(|p| p.name.as_str()),
                Some("souls:start-up")
            );
            // The last is recovery, or a held phase (0.134: holding hands lasts until released).
            assert!(
                mv.phases
                    .last()
                    .is_some_and(|p| p.name.as_str() == "souls:recovery" || p.held),
                "{label}"
            );
        }
        assert_eq!(lib.current().len(), texts.len());
    }

    #[test]
    fn a_retuned_entry_is_a_new_revision_and_the_old_one_stays() {
        let entry = |start: u64| {
            format!(
                r#"{{"format": "souls-move/1", "move": "m", "claims": ["manipulator"], "blocks": ["manipulator"],
                "cancels_on": ["claim_taken"], "effector": "hand", "reach_mm": 600,
                "phases": {{"start_up_us": {start}, "recovery_us": 300000}}}}"#
            )
        };
        let (a, b) = (entry(250_000), entry(260_000));
        let mut lib = Library::new();
        assert!(lib.load(&[("m.json", &a)]).is_empty());
        let full = Name::new("souls:m").expect("a name");
        let old = lib.revision(&full).expect("loaded");
        let mv = lib.get(&full).expect("loaded").clone();
        assert_eq!(
            (mv.reach, mv.cancelled_by.clone()),
            (600_000, vec![Class::Manipulator])
        );
        assert_eq!(mv.claims, vec![Want::One(Class::Manipulator)]);
        assert!(lib.load(&[("m.json", &b)]).is_empty());
        let new = lib.revision(&full).expect("loaded");
        assert_ne!(old, new);
        assert_eq!(lib.len(), 1);
        assert_eq!(lib.by_hash(&old).map(|m| m.phases[0].length), Some(250_000));
        assert_eq!(lib.get(&full).map(|m| m.phases[0].length), Some(260_000));
        let refused = lib.load(&[
            ("bad.json", &a.replace("600", "701")),
            ("odd.json", &a.replace("\"recovery_us\"", "\"slide_us\"")),
            ("hand.json", &a.replace("manipulator\"]", "hand\"]")),
        ]);
        let names: Vec<_> = refused.iter().map(|(l, r)| (l.as_str(), r.name)).collect();
        assert_eq!(
            names,
            vec![
                ("bad.json", "move-reach-out-of-range"),
                ("odd.json", "not-a-move"),
                ("hand.json", "class-unknown")
            ]
        );
        assert_eq!(lib.revision(&full), Some(new));
    }

    /// #7374: a round is read from its entry, claims every leg, is covered by the hash, and is refused without a held
    /// last phase.
    #[test]
    fn i7374_a_round_is_read_claims_the_legs_and_moves_the_hash() {
        let entry = |round: &str, phases: &str| {
            parse(&format!(
                r#"{{"format": "souls-move/1", "move": "go_round", "claims": ["locomotion", "manipulator"],
                "blocks": ["locomotion", "manipulator"], "cancels_on": ["claim_taken"], "effector": "hand",
                "reach_mm": 650, {round} "phases": {phases}}}"#
            ))
            .expect("json")
        };
        let held = r#"{"start_up_us": 400000, "hold_us": 4000000}"#;
        let left = Move::from_entry(&entry(
            r#""round": {"side": "left", "turn_us": 4000000},"#,
            held,
        ))
        .unwrap();
        assert_eq!(
            left.round,
            Some(Round {
                side: RoundSide::Left,
                length: 4_000_000
            })
        );
        assert!(left.claims.contains(&Want::All(Class::Locomotion)));
        let back = Move::from_value(&left.to_value()).unwrap();
        assert_eq!(back, left);
        let right = Move::from_entry(&entry(
            r#""round": {"side": "right", "turn_us": 4000000},"#,
            held,
        ))
        .unwrap();
        let none = Move::from_entry(&entry("", held)).unwrap();
        assert_eq!(none.round, None);
        let hashes = [
            left.hash().unwrap(),
            right.hash().unwrap(),
            none.hash().unwrap(),
        ];
        assert!(hashes[0] != hashes[1] && hashes[0] != hashes[2] && hashes[1] != hashes[2]);
        let unheld = Move::from_entry(&entry(
            r#""round": {"side": "left", "turn_us": 4000000},"#,
            r#"{"start_up_us": 400000, "recovery_us": 400000}"#,
        ));
        assert_eq!(unheld.map_err(|r| r.name), Err("move-round-not-held"));
        for us in ["999999", "7600001"] {
            let odd = Move::from_entry(&entry(
                &format!(r#""round": {{"side": "left", "turn_us": {us}}},"#),
                held,
            ));
            assert_eq!(
                odd.map_err(|r| r.name),
                Err("move-round-out-of-range"),
                "{us}"
            );
        }
    }
}
