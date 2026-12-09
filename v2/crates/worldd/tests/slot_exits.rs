//! #5669: a Soul leaving a lectern, a stage, a phone box or a seat is never dropped, moved sideways or turned at once.
//! Each served test is a `worldd serve` world of its own, with Souls' own intents through a real gateway (which
//! listens on the loopback address, a free port). No mind runs. Helpers are copied from `tests/queue_served.rs` (the
//! world, the Soul and the gateway), `tests/roles_served.rs` (a thing put in the facts) and
//! `tests/edit_served/step_out.rs` (`live`, `rest`, `world_said`, `every_entry`). `cargo test -p worldd --test
//! slot_exits`; the served ones with `-- --ignored --test-threads=1 --nocapture` (about 14 minutes in all).
//!
//! **What fails a case** ([`JUDGED`]): T, A and B, and the readings they rest on (K1 to K4). C, D, E, P, N and O are
//! printed for every case and NOT judged (#5669's movement fix asks for no turn, platform or way-out rule): a
//! descent from a stage with no steps passes through its drawn deck (P), and that is content, not this fix.
//!
//! **The rules were not set blind.** One kept rehearsal had been read first: turns of 3.6, 12.1 and 90 degrees, and
//! heights of 100 and 465 mm. The entries' 120 and 940 mm had been read too. No rule may be changed after a result.
//! They apply to these tests only: they say nothing more about the rehearsal, and its cause is still not proven.
//! The find-out run on main (2 Dec) failed the six raised-slot cases on B, and the stage's spot 1 on A as well.
//!
//! - **Sideways** ([`SIDEWAYS_MOST`]): a walk's 70 mm a tick (`sim::gaits::WALK`, 1.4 m/s) and 10 mm. Set with the
//!   fix, before any run of it; it was the coordinator's 3 m/s and 50 mm before.
//! - **Height** ([`HEIGHT_MOST`]): READ from the engine. A speed is along the surface (`sim/src/mover/mod.rs` 24-26),
//!   a walk is 1.4 m/s (`sim::gaits::WALK`) and a body stands on at most 30 degrees (`sim::ground::STEEP`, 0.5774), so
//!   a walk climbs 0.70 m/s, 35 mm a tick; and 10 mm, the coordinator's. Limits of this: it holds at a walk's speed;
//!   STEEP is a 1 m cell's mean, and one triangle may be steeper; and no entry here has a stair, a ramp, a ladder or a
//!   floor.
//!   *An ordinary step, for comparison (READ, not run):* a low floor with no room (ground cover, up to
//!   `sim::ground::STEP`, 220 mm) does not change a body's height at all (`sim/src/ground/mod.rs` 20-27 and 1148-1157).
//!   A building's porch step is a link: the body is carried along a line at its speed (`Track::advance`,
//!   `sim/src/controller/mod.rs` 412-470), at a walk's at most 70 mm of line a tick, so a 100 mm step takes at least 2
//!   ticks. How such a line's two ends meet the floors was not traced. The lectern's drop, if it is there, is
//!   therefore bigger in one tick than either. The exits' heights: lectern 100, phone box 120, stage 940 mm.
//! - **Never spread out.** Two rows next to each other are compared with ONE tick's limit, however far apart they are.
//! - **Turning** ([`TURN_MOST`], 0.1 degrees, the coordinator's: facings are whole millidegrees, and a tick copies the
//!   facing input exactly). **A slot row's facing is never judged**: `Controller::slot_in_at` writes every one as the
//!   slot's own, whatever way the body faces. The start is the Soul's last ground row before it got on, and every
//!   ground row from the exit to its next requested act is compared with it. If it did anything of its own in
//!   between, or that row is missing, there is no result. (READ: a slot holds its legs, and only
//!   who holds them may set its facing, but for `Controller::face`, for a carrier or a Soul set facing a place. No one
//!   here is either.)
//!   A turn is allowed only at the arrival of a `walk_to` in the exit form, only to its point's `yaw_mdeg`, and only
//!   at the tick the form's end is logged or the one after it. READ: that walk is the form's last step; `arrival`
//!   (`sim/src/forms/mod.rs`) sets the facing once it is done, and a tick's step applies it; walking itself never sets
//!   one. The last facing must be that way. The lectern's `step_down` has no step, so no turn is asked for. A seat's
//!   ground facings before and after are only reported. **C proves nothing about the rehearsal:** its recorded slot
//!   facings do not show how a speaker faced, or that one turned.
//! - **Standing or sitting.** An entry's body slot with no `posture` is a standing slot (READ: `standing` in
//!   `skills/src/form_runner/mod.rs`), and its point is where the feet are. Its row must say so too (stance 3); if
//!   the two differ, there is no result. For a seat, its point is not the feet: the feet's ground rows just before
//!   getting on and just after getting off are compared, and the slot's own height is only reported.
//! - **Through a platform** ([`PLATFORM_NEAR`]): within one body's radius of a standing slot's point, no ground row at
//!   the exit itself ([`PLATFORM_TICKS`]) is more than 10 mm below that point, sudden or gliding.
//! - **Who asked.** `Cause::World` and `Actor::World` are never used: every body's motion carries them (READ:
//!   `motion_effects` in `worldd/src/answers.rs`). The log's own intent records are read. They can show only that no
//!   separate intent was logged, never that nobody asked: the mover itself may turn a body.
//!
//! **Reading.** A body's rows are read from EVERY part (never `logged()` or `body_at`), each entry number must follow
//! on, and a torn end is read again. At rest, two whole syncs 0.6 s apart and the last row must agree:
//! every Soul is read so before a case starts, Souls 3 and 4 in their seats.
//! - **K1** walks' ends: `souls:move-ended`'s own place and the last row are within 2 mm, at two or more.
//! - **K2, K3** a slot's point comes "from the engine's place code, not a live reading" (`worldd::places::register` on
//!   the world's own facts and entries), and is used for that point only, never for a landing, a stand point or a
//!   move. K2: its x and z are within 2 mm of the world's last ground row before two Souls sat, at two seats that
//!   share neither. K4: so are those of the very slot judged, a seat's too, by the leaver's own row. No other slot will
//!   do. A slot entered at once has no such row, so there is no result. K3: a body the
//!   world put in the raised slot is live at 0 in that slot; the thing is live and
//!   unturned on the ground; and its place and the entry JSON's slot are within 2 mm of that point. Every thing is
//!   unturned, so a plain sum is enough: no nested place is worked out here.
//! - **T** one tick: from the live read just before the exit act to the exit's row, every tick has a part, a walking
//!   Soul has a changed row in every one, and a still Soul and the leaver have none. "No row" then means "no change",
//!   as a row is written at any change at all (READ: `Bodies::moved_and_poses`, `!=`, so its threshold is 0). THIS
//!   DEPENDS ON THE SAME CODE THAT WRITES THE ROWS. Without it, the result says how many ticks apart two rows are.
//! - **A** sideways. **B** height. **C** turning. **P** through a platform, for a standing slot: only from the exit's
//!   row to the fourth tick after it ([`PLATFORM_TICKS`]), so that an ordinary walk under it later is not judged.
//! - **D** what it stands on at rest: the engine's own `Support::Surface` on the ground, in the live record and the
//!   last row. **IT CANNOT PROVE A REAL SUPPORT:** a body marked so in mid-air passes D.
//! - **E** nobody else is moved: the still Souls have no row (the walker is not read), and no body at all has a named
//!   move by the world. **N** a refused exit's next step. **O** out: at least 900 mm from where it got off, at rest,
//!   after its own walk, with no named move of it.
//!
//! A missing reading is NO RESULT, never a pass, and fails the test. Every check of a case is reported, and so is
//! the change of height at the exit, when it can be read. How a body gets ON is reported, not judged.
//!
//! **On main before the fix** (RUN, the find-out of 2 Dec, one run each): every raised standing exit was set down at
//! the floor's height in one tick (100, 120 and 940 mm: B fails), and with a solid in the line from stage `spot_1`
//! the body was put at its stand point in one tick (2,157 mm). The eased 600 ms glide moved up to 267 mm a tick.
//! **With the fix** a body that stood is carried from the slot's point, its height kept, at a walk and no faster up or
//! down than a walk climbs (`sim::slots::step_down_track`): at most 70 mm sideways and 35 mm up or down a tick. The
//! two seats (the controls) are unchanged.
//!
//! **Not shown.** E and O cannot show "no move by the world": climb-outs and glides have no events. THAT IS A GAP, NOT
//! A PASS. No world row gives a standing slot's height. B's exit and P rest on K3 for it: the entry JSON, the thing's
//! live place and a body live at 0 in the slot. K4 shows x and z only, and stand points are never checked. Every
//! line of B, P, K2, K3 and K4 says [`HEIGHT_LABEL`]. The solid-blocked stage's box is in the leaver's way on too, so
//! no row of its own shows its spot: its K4 takes K3's point. C still allows an unasked turn to the asked yaw in
//! either of its two allowed ticks. K1's ground is flat. Only a standing slot's stance is cross-checked. P misses slow sinking anywhere else
//! under a deck, or later. 600 ms is a glide's time only: without a glide, the next step can start after the rise's
//! 300 ms recovery.
//! Each run leaves its temporary folder, WITH THE TEST TOKENS its seed made. If the test runner is killed, its world
//! may keep running. There is no test of a Soul with no clear place at all (the brief's test 4): that is a GAP, not a
//! pass. Things here have their entry's data only, not the solids that Eden's own stage and phone box may also have.
//! A row gives a body's facing but not its facing input, so rows whose facing is not its input cannot be listed. The
//! log reader ([`kept`]) is proved on each served log (K1), not on a whole made-up log. Getting on is not judged.
//! Nothing here shows what the page draws. A refused exit is never a pass: no next step is run yet (N says so).

// A real process and a real gateway on the real clock: the waits are real time.
#![allow(clippy::disallowed_methods)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use gatewayd::receipts::Receipts;
use gatewayd::token::{Grant, Token, Tokens};
use gatewayd::{Gateway, Log, resume, socket, world_link};
use replica::effects::{Actor, Body, Change, Effect, Part, read_id};
use replica::encode::{Name, Value, decode, encode, from_hex};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Hello, Intent, PROTOCOL, Target};
use replica::pose::{Frame, HandOff, Pose, Quat, Support, Vec3};
use replica::rules::json::{self, Value as Json};
use sim::controller::Stance;
use sim::recorder::Input;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use worldd::answers;

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

// ---- The limits (the header says where each comes from) ----

/// A served world's tick, µs. Checked against the log's own times by [`kept`].
const TICK_US: i64 = 50_000;
/// The most a body's place may change sideways from one row to the next, µm: a walk's step in one tick, and 10 mm.
const SIDEWAYS_MOST: i64 = sim::gaits::WALK.speed * TICK_US / 1_000_000 + 10_000;
/// The most a body's height may change from one row to the next, µm: 35 mm (a walk at 30 degrees) and 10 mm.
const HEIGHT_MOST: i64 = 35_000 + 10_000;
/// The most a body's facing may change unasked, degrees.
const TURN_MOST: f64 = 0.1;
/// How far below a standing slot's point a body near it may be, µm.
const PLATFORM_LOW: i64 = 10_000;
/// How near a standing slot's point its platform is under a body, µm: a body's own radius.
const PLATFORM_NEAR: i64 = sim::ground::HUMAN_RADIUS * 1000;
/// How many ticks from the exit's row P reads, that row included. The form's next step cannot start before the rise's
/// 300 ms recovery ends (READ `replica/fixtures/moves/rise.diag`), and the exit's row can come up to a tick after the
/// rise's contact, where that begins: so 250 ms.
const PLATFORM_TICKS: u64 = 5;
/// How closely two readings of one place must agree, µm.
const SAME: i64 = 2_000;
/// How far a Soul must be from where it got off to be out, µm.
const OUT: i64 = 900_000;

const BUILD: [u8; 4] = [0x12, 0x20, 0x56, 0x69];
const TORN: &str = "the log's last record is not whole yet";

// ---- What a check says ----

#[derive(Clone, Debug, PartialEq)]
enum Said {
    Pass(String),
    Fail(String),
    NoResult(String),
}

use Said::{Fail, NoResult, Pass};

type Checks = Vec<(&'static str, Said)>;

const LETTERS: [&str; 13] = [
    "K1", "K2", "K3", "K4", "T", "A", "B", "C", "D", "E", "P", "N", "O",
];

/// The checks that fail a case when they do not pass; the others are printed only (the header says why).
const JUDGED: [&str; 7] = ["K1", "K2", "K3", "K4", "T", "A", "B"];

/// Where a slot's height comes from, in every line that uses or prints one.
const HEIGHT_LABEL: &str = "slot's height from the entry, not read from the world";
/// The checks whose lines have that label, whatever they say: B, P and K3 use a slot's height; K2 and K4 print one.
const LABELLED: [&str; 5] = ["K2", "K3", "K4", "B", "P"];

/// The checks with [`HEIGHT_LABEL`] put on those that need it: a pass, a failure or no result.
fn label(checks: Checks) -> Checks {
    let on = |text: String| format!("{text} [{HEIGHT_LABEL}]");
    checks
        .into_iter()
        .map(|(letter, said)| match said {
            said if !LABELLED.contains(&letter) => (letter, said),
            Pass(text) => (letter, Pass(on(text))),
            Fail(text) => (letter, Fail(on(text))),
            NoResult(text) => (letter, NoResult(on(text))),
        })
        .collect()
}

/// The checks that need [`HEIGHT_LABEL`] and do not have it.
fn unlabelled(checks: &Checks) -> Vec<&'static str> {
    checks
        .iter()
        .filter(|(letter, said)| {
            let (Pass(text) | Fail(text) | NoResult(text)) = said;
            LABELLED.contains(letter) && !text.contains(HEIGHT_LABEL)
        })
        .map(|(letter, _)| *letter)
        .collect()
}

/// Every check with no result, for one reason.
fn nothing(why: &str) -> Checks {
    label(
        LETTERS
            .iter()
            .map(|l| (*l, NoResult(why.to_owned())))
            .collect(),
    )
}

/// Prints every check of every case, then fails if a judged one ([`JUDGED`]) is not a pass, or if one is missing.
fn report(cases: Vec<(String, Checks)>) {
    let mut bad = Vec::new();
    assert!(!cases.is_empty(), "no case was read");
    for (case, checks) in cases {
        for (letter, said) in &checks {
            let judged = JUDGED.contains(letter);
            println!(
                "{case}: {letter}{}: {said:?}",
                if judged { "" } else { " (printed, not judged)" }
            );
            if judged && !matches!(said, Pass(_)) {
                bad.push(format!("{case} {letter}"));
            }
        }
        for l in LETTERS {
            if !checks.iter().any(|(c, _)| *c == l) {
                bad.push(format!("{case} {l} is missing"));
            }
        }
        for l in unlabelled(&checks) {
            bad.push(format!("{case} {l} has no height label"));
        }
    }
    assert!(bad.is_empty(), "not passed: {}", bad.join(", "));
}

// ---- Small sums, on one frame only ----

fn plan(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

fn same(a: Vec3, b: Vec3) -> bool {
    (a.x - b.x).abs() <= SAME && (a.y - b.y).abs() <= SAME && (a.z - b.z).abs() <= SAME
}

/// The way a body faces, degrees on the plan (its +x; +z is 90), for a turn about +y only.
fn facing(q: Quat) -> Option<f64> {
    let [w, x, y, z] = q.parts();
    (x == 0 && z == 0).then(|| -2.0 * (y as f64).atan2(w as f64).to_degrees())
}

/// How far apart two facings are, degrees, 0 to 180.
fn apart(a: f64, b: f64) -> f64 {
    ((b - a).rem_euclid(360.0) + 180.0).rem_euclid(360.0) - 180.0
}

fn turned(a: f64, b: f64) -> bool {
    apart(a, b).abs() > TURN_MOST
}

/// Whether the place changed too far from one row to the next: `None` when it did not.
fn too_far_sideways(a: Vec3, b: Vec3) -> Option<i64> {
    Some(plan(a, b)).filter(|d| *d > SIDEWAYS_MOST)
}

fn too_far_up_or_down(a: Vec3, b: Vec3) -> Option<i64> {
    Some((b.y - a.y).abs()).filter(|d| *d > HEIGHT_MOST)
}

/// Whether a ground row at `at` is in or under the platform whose slot's point is `point`.
fn in_platform(point: Vec3, at: Vec3) -> bool {
    plan(point, at) <= PLATFORM_NEAR && at.y < point.y - PLATFORM_LOW
}

// ---- The log, all of it ----

#[derive(Clone, Copy, Debug)]
struct Row {
    tick: u64,
    pose: Pose,
    stance: Option<Stance>,
    on_link: bool,
}

/// A `souls:move-ended`: how it ended, the engine's own place, and the body's last row up to and in that record.
#[derive(Debug)]
struct End {
    body: Id,
    how: String,
    node: Id,
    at: Vec3,
    row: Option<Row>,
}

#[derive(Debug, Default)]
struct Kept {
    /// The ticks that have a part.
    ticks: BTreeSet<u64>,
    rows: BTreeMap<Id, Vec<Row>>,
    ends: Vec<End>,
    /// Each world move: its tick, its event and the body it moved.
    moves: Vec<(u64, String, Id)>,
    /// Each logged intent: its tick, whose it is and its verb.
    intents: Vec<(u64, Id, String)>,
    /// Each form's end: its tick, its body and how it ended.
    formed: Vec<(u64, Id, String)>,
    /// Each Soul's body, by its `souls:body-of` link.
    body_of: BTreeMap<Id, Id>,
    /// The last `souls:move-ended` whose time was not its tick's, if there is one.
    off_time: Option<String>,
}

fn int(v: &Value) -> Option<i64> {
    match v {
        Value::Uint(u) => i64::try_from(*u).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    }
}

fn point_of(v: Option<&Value>) -> Option<Vec3> {
    match v {
        Some(Value::Array(a)) if a.len() == 3 => {
            Some(Vec3::new(int(&a[0])?, int(&a[1])?, int(&a[2])?))
        }
        _ => None,
    }
}

/// The body a world move moved: field 3 of a step-aside (field 1 is who it was done for), else field 1, and the entry
/// must be on that body. `None` for an event that is no move by the world.
fn moved_by_world(name: &str, on: Id, fields: &BTreeMap<u64, Value>) -> Result<Option<Id>, String> {
    let field = match name {
        "souls:step-aside" => 3,
        "souls:walk-out" | "souls:walked-out" | "souls:restarted" => 1,
        _ => return Ok(None),
    };
    match fields.get(&field).and_then(|v| read_id(v).ok()) {
        Some(body) if body == on => Ok(Some(body)),
        _ => Err(format!("{name} does not name the body it is on")),
    }
}

/// Everything the checks read, from every record of a world's log.
fn kept(log: &[u8]) -> Result<Kept, String> {
    let found = sim::log::recover(log).map_err(|e| format!("the log: {e:?}"))?;
    if found.torn.is_some() {
        return Err(TORN.to_owned());
    }
    let mut k = Kept::default();
    let mut number: Option<u64> = None;
    for (n, r) in found.records.iter().enumerate() {
        if sim::recorder::is_input(r) {
            let (tick, inputs) =
                sim::recorder::read(r).map_err(|e| format!("record {n}, an input: {e:?}"))?;
            for i in inputs {
                if let Input::Intent { soul, verb, .. } = i {
                    k.intents.push((tick, soul, verb.as_str().to_owned()));
                }
            }
            continue;
        }
        let part = Part::read(r).map_err(|e| format!("record {n}, a part: {e:?}"))?;
        let tick = match part.rest.get(&answers::TICK) {
            Some(Value::Uint(t)) => Some(*t),
            _ => None,
        };
        if let Some(t) = tick {
            if k.ticks.last().is_some_and(|last| t < *last) {
                return Err(format!("tick {t} goes back"));
            }
            k.ticks.insert(t);
        }
        let mut ends = Vec::new();
        for e in &part.effects {
            let s = e.envelope.sequence;
            if number.is_some_and(|last| s != last + 1) {
                return Err(format!("entry {s} follows {number:?}"));
            }
            number = Some(s);
            read_effect(&mut k, &mut ends, tick, e)?;
        }
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for v in rows {
                let (body, pose, stance) = worldd::bodies::read_row(v)
                    .ok_or_else(|| format!("record {n} has a row that cannot be read"))?;
                let tick = tick.ok_or_else(|| format!("record {n} has rows and no tick"))?;
                k.rows.entry(body).or_default().push(Row {
                    tick,
                    pose,
                    stance,
                    on_link: worldd::bodies::on_link(v),
                });
            }
        }
        for mut end in ends {
            end.row = k.rows.get(&end.body).and_then(|r| r.last()).copied();
            k.ends.push(end);
        }
    }
    Ok(k)
}

fn read_effect(
    k: &mut Kept,
    ends: &mut Vec<End>,
    tick: Option<u64>,
    e: &Effect,
) -> Result<(), String> {
    if let Body::Changes(cs) = &e.body {
        for c in cs {
            if let Change::Link { ty, ends, .. } = &c.change
                && ty.as_str() == "souls:body-of"
            {
                // Which end is the body is not assumed: each is kept under the other.
                k.body_of.insert(ends[0], ends[1]);
                k.body_of.insert(ends[1], ends[0]);
            }
        }
    }
    let Some(tick) = tick else { return Ok(()) };
    for ev in e.events.iter().flatten() {
        let name = ev.name.as_str();
        if let Some(body) = moved_by_world(name, e.envelope.node, &ev.fields)? {
            k.moves.push((tick, name.to_owned(), body));
        }
        if name == "souls:form-ended" {
            let body = ev.fields.get(&2).and_then(|v| read_id(v).ok());
            let (Some(body), Some(Value::Bytes(how))) = (body, ev.fields.get(&3)) else {
                return Err("a form-ended gives no body or ending".to_owned());
            };
            let how = String::from_utf8_lossy(how).into_owned();
            k.formed.push((tick, body, how));
        }
        if name != "souls:move-ended" {
            continue;
        }
        // The clock writes this at its tick's own time.
        let away = e.envelope.at - i64::try_from(tick).map_err(|e| e.to_string())? * TICK_US;
        if away.abs() > TICK_US {
            k.off_time = Some(format!("tick {tick} is {away} µs off its time"));
        }
        let id = |n: u64| ev.fields.get(&n).and_then(|v| read_id(v).ok());
        let how = match ev.fields.get(&2) {
            Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
            _ => String::new(),
        };
        let (Some(body), Some(node), Some(at)) = (id(1), id(4), point_of(ev.fields.get(&3))) else {
            return Err("a move-ended gives no body, node or place".to_owned());
        };
        ends.push(End {
            body,
            how,
            node,
            at,
            row: None,
        });
    }
    Ok(())
}

// ---- The checks ----

/// A body slot: its thing, its number, whether it stands, its point from the engine's place code (not a live
/// reading), and the same point by the entry's JSON and the thing's live place, when those can be read.
#[derive(Clone, Copy, Debug)]
struct Slot {
    frame: Frame,
    standing: bool,
    point: Option<Vec3>,
    by_entry: Option<Vec3>,
}

/// A turn the exit form's own step asks for, by name, and the way it ends, degrees.
#[derive(Clone, Debug)]
struct Asked {
    step: String,
    way: f64,
}

#[derive(Clone, Debug)]
struct Exit {
    /// What the Soul asked for, to leave.
    verb: String,
    soul: Id,
    body: Id,
    ground: Id,
    slot: Slot,
    asked: Option<Asked>,
    /// The tick the world's clock said, after the live read in the slot and before the exit was sent.
    sent: u64,
    /// The body's live place in its slot just before that.
    live: Pose,
    answer: Result<(), String>,
    /// Where the body got off, at rest.
    off: Result<Pose, String>,
    /// Where it was at rest after its own walk away, and that walk's answer.
    walked: Result<(), String>,
    out: Result<Pose, String>,
    /// The Soul that walks throughout, and those that must not be moved.
    walker: Id,
    still: Vec<Id>,
    /// Two who sat: each body and its seat's point from the engine's place code.
    sitters: Vec<(Id, Frame, Option<Vec3>)>,
    /// Why this case cannot show the x and z of the slot it judges (K4), when it cannot.
    unshown: Option<String>,
}

impl Exit {
    /// The body's place on the ground at `row`: its own there, or its slot's point while it is at 0 in this slot.
    fn at(&self, row: &Row) -> Result<Vec3, String> {
        if row.on_link {
            return Err("a row on a link".to_owned());
        }
        let on_ground = Frame {
            node: self.ground,
            slot: None,
        };
        if row.pose.frame == on_ground {
            return Ok(row.pose.position);
        }
        if row.pose.frame == self.slot.frame && row.pose.position == Vec3::ZERO {
            return self
                .slot
                .point
                .ok_or_else(|| "the slot has no point from the engine's place code".to_owned());
        }
        Err(format!("a row in another frame: {:?}", row.pose.frame))
    }
}

fn on_ground(x: &Exit, r: &Row) -> bool {
    r.pose.frame.node == x.ground && r.pose.frame.slot.is_none() && !r.on_link
}

/// Where the body got off: the rows, and which is the first out of the slot, right after one in it.
fn left<'a>(k: &'a Kept, x: &Exit) -> Result<(&'a [Row], usize), String> {
    let rows = k.rows.get(&x.body).ok_or("the body has no rows")?;
    let i = (1..rows.len())
        .find(|&i| {
            rows[i].tick >= x.sent
                && rows[i - 1].pose.frame == x.slot.frame
                && rows[i].pose.frame != x.slot.frame
        })
        .ok_or("no row shows it leaving its slot")?;
    Ok((rows.as_slice(), i))
}

fn said(r: Result<Said, String>) -> Said {
    r.unwrap_or_else(NoResult)
}

/// Printed only: every logged row of the leaver from its last in the slot to 20 on, raw, and the largest change from one
/// row to the next, sideways and up or down, µm, on the ground's frame ([`Exit::at`]).
fn most(k: &Kept, x: &Exit) {
    let Ok((rows, i)) = left(k, x) else {
        println!("most: no row shows it leaving its slot");
        return;
    };
    let span = &rows[i - 1..(i + 20).min(rows.len())];
    for r in span {
        println!(
            "most: row tick {} frame {:?} at {:?} stance {:?} link {} ground-at {:?}",
            r.tick,
            r.pose.frame,
            r.pose.position,
            r.stance,
            r.on_link,
            x.at(r)
        );
    }
    let (mut side, mut up) = ((0i64, 0u64, 0u64), (0i64, 0u64, 0u64));
    for w in span.windows(2) {
        let (Ok(p), Ok(q)) = (x.at(&w[0]), x.at(&w[1])) else {
            continue;
        };
        let gap = w[1].tick - w[0].tick;
        let s = plan(p, q);
        if s > side.0 {
            side = (s, w[1].tick, gap);
        }
        let h = (q.y - p.y).abs();
        if h > up.0 {
            up = (h, w[1].tick, gap);
        }
    }
    println!(
        "most: {} slot point {:?}: sideways {} µm at tick {} ({} ticks after the row before); up or down {} µm at tick \
         {} ({} ticks after)",
        x.verb, x.slot.point, side.0, side.1, side.2, up.0, up.1, up.2
    );
}

fn judge(k: &Kept, x: &Exit) -> Checks {
    most(k, x);
    let (k1, k2, k3, k4) = (walks_ends(k), seats(k, x), raised(x), judged_slot(k, x));
    let mut known = [("K1", &k1), ("K2", &k2), ("K3", &k3), ("K4", &k4)]
        .iter()
        .filter(|(_, s)| !matches!(s, Pass(_)))
        .map(|(l, _)| *l)
        .collect::<Vec<_>>();
    // K3 counts for a seat too: its point is used sideways. A standing slot's row must also say it stands.
    if x.slot.standing && !matches!(stance(k, x), Ok(true)) {
        known.push("standing");
    }
    let needs = |c: Said| {
        if known.is_empty() {
            c
        } else {
            NoResult(format!("these did not hold: {known:?}; it would say {c:?}"))
        }
    };
    // These need only the log reader itself.
    let read = |c: Said| match &k1 {
        Pass(_) => c,
        why => NoResult(format!("K1 did not hold: {why:?}; it would say {c:?}")),
    };
    let (t, e, o) = (
        read(one_tick(k, x)),
        read(said(others(k, x))),
        read(said(is_out(k, x))),
    );
    label(vec![
        ("T", t),
        ("A", needs(said(sideways(k, x)))),
        ("B", needs(said(height(k, x)))),
        ("C", needs(said(turning(k, x)))),
        ("D", said(stands(k, x))),
        ("E", e),
        ("P", needs(said(platform(k, x)))),
        ("N", next_step(x)),
        ("O", o),
        ("K1", k1),
        ("K2", k2),
        ("K3", k3),
        ("K4", k4),
    ])
}

/// K1.
fn walks_ends(k: &Kept) -> Said {
    if let Some(why) = &k.off_time {
        return NoResult(why.clone());
    }
    let mut seen = 0;
    for e in &k.ends {
        if e.how != "done" && !e.how.starts_with("done.") && e.how != "walk.goal-moved" {
            continue;
        }
        seen += 1;
        let row = e.row.filter(|r| r.pose.frame.node == e.node);
        match row {
            Some(r) if same(r.pose.position, e.at) => {}
            _ => return NoResult(format!("a walk's end and the last row differ: {e:?}")),
        }
    }
    if seen < 2 {
        return NoResult(format!("{seen} walks' ends, not 2 or more"));
    }
    Pass(format!("{seen} walks' ends within 2 mm"))
}

/// A slot's point, if its x and z are within 2 mm of the last ground row before this body first got into it.
fn by_a_row(
    k: &Kept,
    x: &Exit,
    (body, frame, point): &(Id, Frame, Option<Vec3>),
) -> Result<Vec3, String> {
    let rows = k.rows.get(body).map_or(&[][..], Vec::as_slice);
    let before = (1..rows.len())
        .find(|&i| rows[i].pose.frame == *frame)
        .map(|i| rows[i - 1]);
    let (Some(row), Some(point)) = (before, *point) else {
        return Err("a slot has no row before it or no point".to_owned());
    };
    if !on_ground(x, &row) {
        return Err("the row before a slot is not a ground row".to_owned());
    }
    let p = row.pose.position;
    if (p.x - point.x).abs() > SAME || (p.z - point.z).abs() > SAME {
        return Err(format!("a slot's point {point:?} and the row {p:?} differ"));
    }
    Ok(point)
}

/// K2: the last ground row before each of two Souls sat, against its seat's point, on the plan.
fn seats(k: &Kept, x: &Exit) -> Said {
    let at: Result<Vec<Vec3>, String> = x.sitters.iter().map(|s| by_a_row(k, x, s)).collect();
    match at.as_deref() {
        Err(why) => NoResult(why.clone()),
        Ok([a, b, ..]) if (a.x - b.x).abs() > SAME && (a.z - b.z).abs() > SAME => {
            Pass(format!("seats at {a:?} and {b:?}, x and z within 2 mm"))
        }
        Ok(_) => NoResult("not two seats that share neither x nor z".to_owned()),
    }
}

/// K4: the same for the very slot this case judges, a seat or not, by the leaver's own row. No other slot will do. No
/// world row gives a slot's height: K3 is all there is for that. Where the leaver's own row cannot show the slot
/// (`unshown`: something set in its way on), K3's point stands for x and z too, and only while K3 holds.
fn judged_slot(k: &Kept, x: &Exit) -> Said {
    if let Some(why) = &x.unshown {
        return match raised(x) {
            Pass(k3) => Pass(format!("not by its own row ({why}); by K3 instead: {k3}")),
            other => NoResult(format!("{why}; and K3 did not hold: {other:?}")),
        };
    }
    match by_a_row(k, x, &(x.body, x.slot.frame, x.slot.point)) {
        Err(why) => NoResult(why),
        Ok(at) => Pass(format!(
            "the slot judged, at {at:?}, x and z only, within 2 mm"
        )),
    }
}

/// K3.
fn raised(x: &Exit) -> Said {
    if x.live.frame != x.slot.frame || x.live.position != Vec3::ZERO {
        return NoResult(format!("not live at 0 in its slot: {:?}", x.live));
    }
    match (x.slot.point, x.slot.by_entry) {
        (Some(p), Some(e)) if same(p, e) => Pass(format!(
            "from the engine's place code, not a live reading: {p:?}; by the entry and the live thing: {e:?}"
        )),
        (p, e) => NoResult(format!("the engine's point {p:?}, by the entry {e:?}")),
    }
}

/// Whether its last row in the slot says the body stands in it.
fn stance(k: &Kept, x: &Exit) -> Result<bool, String> {
    let (rows, i) = left(k, x)?;
    Ok(rows[i - 1].stance == Some(Stance::Stand))
}

fn one_tick(k: &Kept, x: &Exit) -> Said {
    let (rows, i) = match left(k, x) {
        Ok(found) => found,
        Err(why) => return NoResult(why),
    };
    let (before, exit) = (rows[i - 1].tick, rows[i].tick);
    let gap = format!(
        "between two logged rows {} ticks apart",
        exit.saturating_sub(before)
    );
    if before >= x.sent {
        return NoResult(format!("{gap}: a row in the slot after the live read"));
    }
    if x.live != rows[i - 1].pose {
        return NoResult(format!(
            "{gap}: the live read and its last row in the slot differ"
        ));
    }
    let had = |body: Id, t: u64| {
        let rows = k.rows.get(&body).map_or(&[][..], Vec::as_slice);
        let j = rows.iter().position(|r| r.tick == t)?;
        Some(j > 0 && rows[j].pose.position != rows[j - 1].pose.position)
    };
    let Some(still) = x.still.first() else {
        return NoResult(format!("{gap}: no still Soul to compare"));
    };
    if exit <= x.sent {
        return NoResult(format!("{gap}: no tick before the exit to read"));
    }
    for t in x.sent..=exit {
        if !k.ticks.contains(&t) {
            return NoResult(format!("{gap}: tick {t} has no part"));
        }
        if had(x.walker, t) != Some(true) {
            return NoResult(format!("{gap}: the walking Soul has no change at tick {t}"));
        }
        if had(*still, t).is_some() {
            return NoResult(format!("{gap}: the still Soul has a row at tick {t}"));
        }
    }
    Pass(format!(
        "one tick, {exit}: every tick from {} has a part and a change by the walking Soul, and none by the still Soul \
         or this one. This depends on the code that writes the rows",
        x.sent
    ))
}

/// Each pair of rows next to each other, from the last in the slot on, with their places.
fn pairs<'a>(k: &'a Kept, x: &Exit) -> Result<Vec<(&'a Row, &'a Row, Vec3, Vec3)>, String> {
    let (rows, i) = left(k, x)?;
    rows[i - 1..]
        .windows(2)
        .map(|w| Ok((&w[0], &w[1], x.at(&w[0])?, x.at(&w[1])?)))
        .collect()
}

fn sideways(k: &Kept, x: &Exit) -> Result<Said, String> {
    let all = pairs(k, x)?;
    let first = all.first().ok_or("no rows")?;
    let exit = format!("{} µm at the exit", plan(first.2, first.3));
    for (a, b, p, q) in &all {
        if let Some(d) = too_far_sideways(*p, *q) {
            return Ok(Fail(format!(
                "{d} µm sideways from tick {} to {}; {exit}",
                a.tick, b.tick
            )));
        }
    }
    Ok(Pass(exit))
}

fn height(k: &Kept, x: &Exit) -> Result<Said, String> {
    let (rows, i) = left(k, x)?;
    let all = pairs(k, x)?;
    let first = all.first().ok_or("no rows")?;
    // Always reported, never judged on its own: the slot's height change, and the one when it got on.
    let on = got_on(x, rows, i);
    let when_on = match on {
        Some(j) => format!("{} µm", x.at(&rows[j])?.y - x.at(&rows[j - 1])?.y),
        None => "not shown".to_owned(),
    };
    let exit = format!(
        "{} µm at the exit; {when_on} getting on (not judged)",
        first.3.y - first.2.y
    );
    let from = if x.slot.standing {
        0
    } else {
        // A seat's point is not the feet: the ground rows just before getting on and just after getting off.
        let before = on.map(|j| rows[j - 1].pose.position);
        let before = before.ok_or("no ground row before it got on")?;
        if !on_ground(x, &rows[i]) {
            return Err("the row after its seat is not a ground row".to_owned());
        }
        if let Some(d) = too_far_up_or_down(before, rows[i].pose.position) {
            return Ok(Fail(format!("its feet changed height by {d} µm; {exit}")));
        }
        1
    };
    for (a, b, p, q) in &all[from..] {
        if let Some(d) = too_far_up_or_down(*p, *q) {
            return Ok(Fail(format!(
                "{d} µm up or down from tick {} to {}; {exit}",
                a.tick, b.tick
            )));
        }
    }
    Ok(Pass(exit))
}

/// The logged intents of the leaver after its exit was sent, the exit's own first.
fn intents(k: &Kept, x: &Exit) -> Vec<(u64, String)> {
    k.intents
        .iter()
        .filter(|(t, who, _)| *t >= x.sent && (*who == x.body || *who == x.soul))
        .map(|(t, _, verb)| (*t, verb.clone()))
        .collect()
}

/// Which row is its first in the slot, right after one on the ground: the last time before the exit at row `i`.
fn got_on(x: &Exit, rows: &[Row], i: usize) -> Option<usize> {
    (1..i)
        .rev()
        .find(|&j| on_ground(x, &rows[j - 1]) && rows[j].pose.frame == x.slot.frame)
}

fn turning(k: &Kept, x: &Exit) -> Result<Said, String> {
    let (rows, i) = left(k, x)?;
    let logged = intents(k, x);
    // Up to the Soul's next requested act after the exit's own. Without the exit's own intent, that is not known.
    let Some((_, own)) = logged.first() else {
        return Err("the exit's own intent is not in the log".to_owned());
    };
    if *own != x.verb {
        return Err(format!("its first logged intent is {own}, not {}", x.verb));
    }
    let until = logged.get(1).map_or(u64::MAX, |(t, _)| *t);
    let way = |r: &Row| facing(r.pose.orientation).ok_or("a facing that is not a turn about +y");
    // Never a slot row's facing: the world writes every one as the slot's own, whatever way the body faces.
    let on = got_on(x, rows, i).ok_or("no ground row before it got on")?;
    let before = way(&rows[on - 1])?;
    let window: Vec<&Row> = rows[i..].iter().filter(|r| r.tick < until).collect();
    let (Some(&first), Some(&last)) = (window.first(), window.last()) else {
        return Err("no row between the exit and the next intent".to_owned());
    };
    if !window.iter().all(|r| on_ground(x, r)) {
        return Err("a row after the exit is not a ground row".to_owned());
    }
    let (first, last) = (way(first)?, way(last)?);
    if !x.slot.standing {
        return Ok(Pass(format!(
            "a seat, only reported: {before:.3} on the ground before getting on, {first:.3} after getting off"
        )));
    }
    // A slot holds its legs, so no one else turns it (READ; the header says what could). Its own act in between might.
    let between = k.intents.iter().find(|(t, who, _)| {
        *t >= rows[on].tick && *t < x.sent && (*who == x.body || *who == x.soul)
    });
    if let Some((t, _, verb)) = between {
        return Err(format!(
            "its facing in between is not known: {verb} at tick {t}"
        ));
    }
    // The tick of the end of the exit's own form, whose last step is the walk that asks for a turn.
    let end = match &x.asked {
        None => None,
        Some(_) => {
            let end = k.formed.iter().find(|(t, body, how)| {
                *t >= rows[i].tick && *t < until && *body == x.body && how == "souls:done"
            });
            Some(end.ok_or("the exit form's own end is not in the log")?.0)
        }
    };
    // Compared with the last facing that was allowed, so that small turns cannot add up.
    let (mut held, mut was, mut bad) = (before, before, None);
    let mut turns = Vec::new();
    for r in window.iter().copied() {
        let w = way(r)?;
        if turned(was, w) {
            turns.push(format!("{was:.3} to {w:.3} at tick {}", r.tick));
        }
        was = w;
        if !turned(held, w) {
            continue;
        }
        let arrived = end.is_some_and(|t| r.tick == t || r.tick == t + 1);
        if arrived && x.asked.as_ref().is_some_and(|a| !turned(a.way, w)) {
            held = w;
        } else if bad.is_none() {
            bad = Some(format!("{held:.3} to {w:.3} at tick {}", r.tick));
        }
    }
    let asked = x.asked.as_ref().map_or("no turn".to_owned(), |a| {
        format!("{}, to {:.3}, its form done at tick {end:?}", a.step, a.way)
    });
    let seen = format!(
        "before getting on: {before:.3}; turns on the ground: {turns:?}; asked for by the entry: {asked}; its own \
         intent: {own}; no separate intent was logged before tick {until}"
    );
    if let Some(why) = bad {
        return Ok(Fail(format!("{why}; {seen}")));
    }
    if x.asked.as_ref().is_some_and(|a| turned(a.way, last)) {
        return Ok(Fail(format!("it ended facing {last:.3}; {seen}")));
    }
    Ok(Pass(seen))
}

/// A body at rest standing on the ground, by the engine's own word for what holds it.
fn held_up(x: &Exit, p: &Pose) -> bool {
    p.frame.node == x.ground
        && p.frame.slot.is_none()
        && matches!(p.support, Support::Surface { surface, height: 0 } if surface == x.ground)
}

fn stands(_k: &Kept, x: &Exit) -> Result<Said, String> {
    x.answer.clone()?;
    for p in [x.off.clone()?, x.out.clone()?] {
        if !held_up(x, &p) {
            return Ok(Fail(format!("{p:?}")));
        }
    }
    Ok(Pass(
        "the engine says the ground holds it up, both times; that is not proof of a real support"
            .to_owned(),
    ))
}

fn others(k: &Kept, x: &Exit) -> Result<Said, String> {
    if x.still.is_empty() {
        return Err("no still Soul to read".to_owned());
    }
    if let Some((t, name, who)) = k.moves.iter().find(|(t, ..)| *t >= x.sent) {
        return Ok(Fail(format!("{name} moved {who:?} at tick {t}")));
    }
    for body in &x.still {
        let rows = k.rows.get(body).ok_or("a still Soul has no rows at all")?;
        if let Some(r) = rows.iter().find(|r| r.tick >= x.sent) {
            return Ok(Fail(format!("{body:?} has a row at tick {}", r.tick)));
        }
    }
    Ok(Pass(format!(
        "no named move by the world, and no row of {} still Souls",
        x.still.len()
    )))
}

fn platform(k: &Kept, x: &Exit) -> Result<Said, String> {
    if !x.slot.standing {
        return Ok(Pass("a seat: not a platform".to_owned()));
    }
    let point = x.slot.point.ok_or("no point")?;
    let (rows, i) = left(k, x)?;
    let until = rows[i].tick + PLATFORM_TICKS;
    for r in rows[i..].iter().filter(|r| r.tick < until) {
        if in_platform(point, x.at(r)?) {
            return Ok(Fail(format!(
                "{} µm below the slot's point at tick {}",
                point.y - x.at(r)?.y,
                r.tick
            )));
        }
    }
    Ok(Pass(format!(
        "no row in or under it from tick {} to {}",
        rows[i].tick,
        until - 1
    )))
}

fn next_step(x: &Exit) -> Said {
    match &x.answer {
        Ok(()) => Pass("not refused, so no next step is needed".to_owned()),
        Err(why) if !why.contains("next: ") => Fail(format!("refused with no next step: {why}")),
        Err(why) => NoResult(format!("this test cannot run its next step yet: {why}")),
    }
}

fn is_out(k: &Kept, x: &Exit) -> Result<Said, String> {
    x.answer.clone()?;
    let (off, out) = (x.off.clone()?, x.out.clone()?);
    if let Err(why) = &x.walked {
        return Ok(Fail(format!("its walk away was refused: {why}")));
    }
    if let Some((t, name, _)) = k
        .moves
        .iter()
        .find(|(t, _, who)| *t >= x.sent && *who == x.body)
    {
        return Ok(Fail(format!("{name} moved it at tick {t}")));
    }
    let far = plan(off.position, out.position);
    if !held_up(x, &off) || !held_up(x, &out) || far < OUT {
        return Ok(Fail(format!("{far} µm away, at {out:?}")));
    }
    let mut after = intents(k, x).into_iter().skip(1);
    if !after.any(|(_, verb)| verb == "eden:walk") {
        return Err("its own walk is not in the log's intents".to_owned());
    }
    Ok(Pass(format!(
        "{far} µm away after its own walk, at rest, with no named move by the world"
    )))
}

// ---- The served world ----

/// A new folder of this test's own. It is never removed, and nothing is removed for it.
fn scratch(tag: &str) -> PathBuf {
    // Short: a Unix socket's path is at most 104 bytes on macOS.
    let d = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
    std::fs::create_dir(&d).expect("a new folder of its own");
    d
}

/// A running `worldd serve`, its output lines on a channel. Only this child is stopped, by its own handle.
struct Served {
    child: Child,
    lines: Receiver<String>,
}

impl Served {
    fn line(&self, prefix: &str, secs: u64) -> Result<String, String> {
        let end = Instant::now() + Duration::from_secs(secs);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(l) if l.starts_with(prefix) => return Ok(l),
                Ok(_) => {}
                Err(_) => break,
            }
        }
        Err(format!("no line {prefix:?}"))
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A thing in the world's facts, unturned on the open ground, mm: its id, its kind's name, and a box (half its width,
/// in x and z) that is solid to 1.5 m, if it is one.
struct Thing {
    id: &'static str,
    name: &'static str,
    at: [i64; 2],
    solid: Option<i64>,
}

const fn thing(id: &'static str, name: &'static str, at: [i64; 2]) -> Thing {
    Thing {
        id,
        name,
        at,
        solid: None,
    }
}

/// Where each test's lectern, stage or phone box is, mm.
const AT: [i64; 2] = [0, -6_000];
/// Two seats that share neither x nor z, for K2, and two for the controls.
static SEATS: [Thing; 4] = [
    thing("bench-a", "bench", [-7_000, 2_000]),
    thing("chair-a", "chair", [7_000, 4_500]),
    thing("bench-b", "bench", [-4_000, 5_000]),
    thing("chair-b", "chair", [4_000, 7_500]),
];
/// The ends of the long walk of the Soul that moves throughout, m.
const LANE: [(i64, i64); 2] = [(-24, 22), (24, 22)];
/// Where the Souls are born, m: on rings round this point, so nothing here may depend on just where.
const BORN: &str = "-4,14";

/// N2's test world with `things`, as facts; the entries they need are copied, as shipped, to `entries`.
fn facts(things: &[&Thing], entries: &Path) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    std::fs::create_dir(entries).expect("a folder of entries");
    for (from, to) in [
        ("body/humanoid.json", "humanoid.json"),
        ("hall/lecture.json", "lecture.json"),
        ("floors/stage.json", "stage.json"),
        ("signage/phone_box.json", "phone_box.json"),
        ("seating/bench.json", "bench.json"),
        ("seating/chair.json", "chair.json"),
    ] {
        std::fs::copy(root.join(from), entries.join(to)).expect("a shipped entry");
    }
    let mut f = json::parse(&testworld::generate(1, 0).expect("the test world").text).unwrap();
    let Json::Obj(top) = &mut f else {
        panic!("facts")
    };
    let mut names: Vec<&str> = things.iter().map(|t| t.name).collect();
    names.sort_unstable();
    names.dedup();
    for (key, value) in top.iter_mut() {
        match (key.as_str(), value) {
            ("kinds", Json::Arr(a)) => {
                for (n, name) in names.iter().enumerate() {
                    let hash = format!("{:064x}", 0x5669_0000 + n);
                    a.push(
                        json::parse(&format!(
                            r#"{{"ref":"core-{name}@1","hash":"{hash}","name":"core:{name}","form":"point","layer":"solid","door":false,"mesh":false,"slots":1}}"#
                        ))
                        .unwrap(),
                    );
                }
            }
            ("things", Json::Arr(a)) => {
                for t in things {
                    let (id, name, [x, z]) = (t.id, t.name, t.at);
                    let solid = t.solid.map_or(String::new(), |half| {
                        format!(r#","solids":[[0,0,{half},{half},0,0,1500,0,0]]"#)
                    });
                    a.push(
                        json::parse(&format!(
                            r#"{{"id":"{id}","def":"core-{name}@1","ref":"core-{name}@1","parent":null,"pose":[{x},0,{z},0],"world":[{x},0,{z},0],"scale_ppm":1000000,"name":"{id}"{solid}}}"#
                        ))
                        .unwrap(),
                    );
                }
            }
            _ => {}
        }
    }
    f.to_json()
}

/// Every entry a world keeps in its folder, as `worldd serve` reads them.
fn entries_in(dir: &Path, out: &mut Vec<(String, Json)>) {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("the world's entries")
        .map(|e| e.expect("an entry").path())
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            entries_in(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            let v = json::parse(&std::fs::read_to_string(&p).expect("an entry")).expect("JSON");
            if v.get("format").and_then(Json::str) == Some("souls-entry/1")
                && let Some(kind) = v.get("kind").and_then(Json::str)
            {
                out.push((kind.to_owned(), v.clone()));
            }
        }
    }
}

struct World {
    dir: PathBuf,
    socket: PathBuf,
    nodes: BTreeMap<String, Id>,
    ground: Id,
    /// Each thing's entry, by its node.
    kinds: BTreeMap<Id, Json>,
    /// Each slot's point from the engine's place code, not a live reading.
    points: BTreeMap<(Id, u64), Vec3>,
    souls: Vec<Soul>,
    bodies: Vec<Id>,
    /// Which end of the lane the walker goes to next.
    lap: usize,
    /// Two who sat, for K2.
    sitters: Vec<(Id, Frame, Option<Vec3>)>,
    /// Why a case in this world cannot show the x and z of the slot it judges (K4), when it cannot.
    unshown: Option<String>,
    // Last, so that the world is stopped after the Souls' connections close.
    _served: Served,
}

/// Where Souls 0 and 1 walk first, m, so that no case depends on where they were born.
const STARTS: [(i64, i64); 2] = [(-2, 12), (2, 12)];
/// The Souls: 0 and 1 act in a test, 2 walks throughout, and 3 and 4 sit throughout.
const WALKER: usize = 2;
const SITTERS: [(usize, &str); 2] = [(3, "bench-a"), (4, "chair-a")];

async fn world(tag: &str, more: &[Thing]) -> Result<World, String> {
    let d = scratch(tag);
    let things: Vec<&Thing> = SEATS.iter().chain(more).collect();
    let entries = d.join("entries");
    let text = facts(&things, &entries);
    let path = d.join("facts.json");
    std::fs::write(&path, &text).map_err(|e| e.to_string())?;
    let (dir, socket) = (d.join("w"), d.join("s"));
    let out = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["seed", "--facts"])
        .arg(&path)
        .arg("--dir")
        .arg(&dir)
        .args(["--souls", "5", "--at", BORN])
        .arg("--entries")
        .arg(&entries)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!("seed: {}", String::from_utf8_lossy(&out.stderr)));
    }
    let im = import_eden::load(&text).map_err(|e| format!("the facts: {e:?}"))?;
    let (zone, ground, nodes) = (im.nodes["world"], im.nodes["ground"], im.nodes.clone());
    let mut found = Vec::new();
    entries_in(&dir.join("entries"), &mut found);
    let kinds = things
        .iter()
        .filter_map(|t| {
            let kind = format!("eden:{}", t.name);
            let e = found.iter().find(|(k, _)| *k == kind)?;
            Some((nodes[t.id], e.1.clone()))
        })
        .collect();
    let header = import_eden::header(zone, &im.rules).map_err(|e| format!("{e:?}"))?;
    let next = im.tree.to_state().next;
    let doors = sim::links::Doors::new(header, im.rules, next);
    let mut town = sim::walk::town::Town::new(im.tree, ground, doors)?;
    let (places, ..) = worldd::places::register(&mut town, &found);
    let points = places
        .iter()
        .filter(|p| p.floor == ground)
        .map(|p| ((p.thing, p.place.slot), p.point))
        .collect();

    let meta = std::fs::read_to_string(dir.join("world.json")).map_err(|e| e.to_string())?;
    let meta = json::parse(&meta).map_err(|e| format!("{e:?}"))?;
    let scope: [u8; 16] = meta
        .get("souls_scope")
        .and_then(Json::str)
        .and_then(|s| from_hex(s).ok())
        .and_then(|b| b.try_into().ok())
        .ok_or("no Souls' scope")?;
    let ids: Vec<Id> = (1..=5).map(|c| Id::new(Scope(scope), c).unwrap()).collect();
    let served = serve(&dir, &socket)?;
    served.line("listening ", 180)?;
    let (url, tokens) = gateway(&socket, &ids).await?;
    let mut souls = Vec::new();
    for (id, token) in ids.iter().zip(&tokens) {
        let mut s = Soul::connect(&url, *id, zone.scope(), token).await?;
        s.act("life:join", None, BTreeMap::new()).await?;
        souls.push(s);
    }
    let end = Instant::now() + Duration::from_secs(30);
    let bodies = loop {
        let k = log_of(&dir)?;
        let all: Option<Vec<Id>> = ids.iter().map(|s| k.body_of.get(s).copied()).collect();
        match all {
            Some(all) => break all,
            None if Instant::now() > end => return Err("not every Soul has a body".to_owned()),
            None => wait(200).await,
        }
    };
    let mut w = World {
        dir,
        socket,
        nodes,
        ground,
        kinds,
        points,
        souls,
        bodies,
        lap: 0,
        sitters: Vec::new(),
        unshown: None,
        _served: served,
    };
    // Each by its own walk, and read where it really is, at rest, before any case starts.
    for (who, to) in [(0, STARTS[0]), (1, STARTS[1]), (WALKER, LANE[0])] {
        w.walk(who, to).await?;
        let p = w.rest(w.bodies[who]).await?.position;
        let away = plan(p, Vec3::new(to.0 * 1_000_000, 0, to.1 * 1_000_000));
        println!("Soul {who} starts at {p:?}, {away} µm from {to:?} m");
        // Set-up only: within a body's own radius of where it was sent.
        if away > sim::ground::HUMAN_RADIUS * 1000 {
            return Err(format!("Soul {who} starts {away} µm from its place"));
        }
    }
    for (who, seat) in SITTERS {
        let node = w.nodes[seat];
        w.souls[who]
            .act("eden:sit", Some(node), BTreeMap::new())
            .await?;
        // At rest: two whole syncs 0.6 s apart and its last row are the same.
        let frame = w.rest(w.bodies[who]).await?.frame;
        let Some(slot) = frame.slot.filter(|_| frame.node == node) else {
            return Err(format!("Soul {who} is not in {seat}"));
        };
        let point = w.points.get(&(node, slot)).copied();
        println!("Soul {who} starts in {seat}, slot {slot}");
        w.sitters.push((w.bodies[who], frame, point));
    }
    Ok(w)
}

async fn wait(ms: u64) {
    tokio::time::sleep(Duration::from_millis(ms)).await;
}

fn log_of(dir: &Path) -> Result<Kept, String> {
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        // A log cut short (`sim/src/log/compact.rs`) has lost its first records, so not every part could be read.
        if dir.join("log.cut").exists() {
            return Err("the log was compacted".to_owned());
        }
        let bytes = std::fs::read(dir.join("log")).map_err(|e| e.to_string())?;
        match kept(&bytes) {
            // Only half written yet: read again.
            Err(e) if e == TORN && Instant::now() < end => {
                std::thread::sleep(Duration::from_millis(50));
            }
            other => return other,
        }
    }
}

fn serve(dir: &Path, socket: &Path) -> Result<Served, String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["serve", "--dir"])
        .arg(dir)
        .arg("--socket")
        .arg(socket)
        .args(["--machine", "test-machine"])
        .env_remove("WORLDD_STORE")
        .env_remove("DIRECTORY_STORE_URL")
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    let (tx, lines) = channel();
    let (out, err) = (child.stdout.take(), child.stderr.take());
    // From here on, the child is stopped when this is dropped.
    let served = Served { child, lines };
    let pipes: [Box<dyn Read + Send>; 2] = [
        Box::new(out.ok_or("no output")?),
        Box::new(err.ok_or("no errors")?),
    ];
    for pipe in pipes {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
    }
    Ok(served)
}

/// [`live_once`], begun again for up to 5 s while a whole sync cannot be finished: someone walks throughout, and the
/// world may change under one. Only a sync that failed is begun again, never one that was read.
fn live(socket: &Path, ids: &[Id]) -> Result<BTreeMap<Id, (Pose, bool)>, String> {
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        match live_once(socket, ids) {
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            other => return other,
        }
    }
}

/// Each of `ids` as the running world itself holds it now, by a whole sync over its socket, never from the log: its
/// pose in its own frame, and whether it moves.
fn live_once(socket: &Path, ids: &[Id]) -> Result<BTreeMap<Id, (Pose, bool)>, String> {
    use replica::sync::{self, Copy, wire};
    let mut s = UnixStream::connect(socket).map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(Duration::from_secs(60)))
        .map_err(|e| e.to_string())?;
    let mut ask = |m: BTreeMap<u64, Value>| -> Result<BTreeMap<u64, Value>, String> {
        let bytes = encode(&Value::Map(m)).map_err(|e| e.to_string())?;
        let len = u32::try_from(bytes.len()).map_err(|e| e.to_string())?;
        s.write_all(&len.to_be_bytes()).map_err(|e| e.to_string())?;
        s.write_all(&bytes).map_err(|e| e.to_string())?;
        loop {
            let mut len = [0u8; 4];
            s.read_exact(&mut len).map_err(|e| e.to_string())?;
            let mut out = vec![0u8; u32::from_be_bytes(len) as usize];
            s.read_exact(&mut out).map_err(|e| e.to_string())?;
            if let Value::Map(m) = decode(&out).map_err(|e| e.to_string())?.value
                && m.contains_key(&wire::ASK)
            {
                return Ok(m);
            }
        }
    };
    let a = ask(BTreeMap::from([
        (wire::ASK, Value::Uint(1)),
        (wire::IDS, Value::Array(vec![])),
    ]))?;
    let (scope, hashes) = sync::read_hashes(&a).map_err(|e| e.to_string())?;
    let mut copy = Copy::default();
    let mut d = copy.compare(&scope, hashes);
    loop {
        let asked = copy.ask(&mut d, wire::RECORDS_MOST);
        if asked.is_empty() {
            copy.finish(d).map_err(|e| e.to_string())?;
            break;
        }
        let hs = asked.iter().cloned().map(Value::Bytes).collect();
        let a = ask(BTreeMap::from([
            (wire::ASK, Value::Uint(2)),
            (wire::RECORDS, Value::Array(hs)),
        ]))?;
        let got = sync::read_records(&a).map_err(|e| e.to_string())?;
        copy.take(&mut d, &asked, got).map_err(|e| e.to_string())?;
    }
    let mut out = BTreeMap::new();
    for h in copy.reach().map_err(|e| e.to_string())? {
        let Some(Value::Map(m)) = copy
            .record(&h)
            .and_then(|b| decode(b).ok())
            .map(|d| d.value)
        else {
            continue;
        };
        let Some(id) = m
            .get(&1)
            .and_then(|v| read_id(v).ok())
            .filter(|i| ids.contains(i))
        else {
            continue;
        };
        // A node's own place, and, once it has moved, its last motion sample, which is where it is now.
        if let Some(p) = m.get(&7).and_then(|v| Pose::from_value(v).ok()) {
            out.insert(id, (p, false));
        }
        if let Some(h) = m.get(&8).and_then(|v| HandOff::from_value(v).ok()) {
            out.insert(id, (h.pose, h.linear != Vec3::ZERO));
        }
    }
    Ok(out)
}

impl World {
    /// The live pose of `id`.
    fn pose(&self, id: Id) -> Result<Pose, String> {
        live(&self.socket, &[id])?
            .get(&id)
            .map(|(p, _)| *p)
            .ok_or_else(|| format!("{id:?} is not in the live world"))
    }

    /// Where `body` is at rest: two whole syncs 0.6 s apart and its last row are the same, and it moves in neither.
    async fn rest(&self, body: Id) -> Result<Pose, String> {
        let end = Instant::now() + Duration::from_secs(30);
        let mut last = None;
        while Instant::now() < end {
            let now = live(&self.socket, &[body])?.get(&body).copied();
            let row = log_of(&self.dir)?
                .rows
                .get(&body)
                .and_then(|r| r.last())
                .map(|r| r.pose);
            let still = now.filter(|(p, moves)| !moves && Some(*p) == row);
            if still.is_some() && still == last {
                return still.map(|(p, _)| p).ok_or_else(String::new);
            }
            last = still;
            wait(600).await;
        }
        Err("not at rest, or the live record and the last row differ, after 30 s".to_owned())
    }

    /// A Soul's own walk to a point of the ground, m, to its answer.
    async fn walk(&mut self, who: usize, to: (i64, i64)) -> Result<(), String> {
        let ground = self.ground;
        self.souls[who]
            .act("eden:walk", Some(ground), point(to.0 * 1000, to.1 * 1000))
            .await
    }

    /// Slot `frame`, as its entry and the engine's place code give it.
    fn slot(&self, frame: Frame) -> Result<Slot, String> {
        let n = frame.slot.ok_or("not in a slot")?;
        let entry = self.kinds.get(&frame.node).ok_or("no entry")?;
        let slots = entry.get("slots").and_then(Json::obj).ok_or("no slots")?;
        let index = usize::try_from(n).ok().and_then(|n| n.checked_sub(1));
        let (_, slot) = index.and_then(|i| slots.get(i)).ok_or("no such slot")?;
        if slot.get("admits").and_then(Json::str) != Some("body") {
            return Err("not a body's slot".to_owned());
        }
        let standing = match slot.get("posture").map(Json::str) {
            None => true,
            Some(Some("sit" | "lie")) => false,
            other => return Err(format!("a posture that is not known: {other:?}")),
        };
        // The thing's own live place, unturned on the ground, and its entry's slot: a plain sum.
        let thing = self.pose(frame.node)?;
        let plain = thing.frame.node == self.ground
            && thing.frame.slot.is_none()
            && thing.orientation == Quat::IDENTITY;
        let mm = |k: usize| match slot.get("at_mm").and_then(Json::arr)?.get(k)? {
            Json::Int(v) => i64::try_from(*v).ok()?.checked_mul(1000),
            _ => None,
        };
        let by_entry = match (plain, mm(0), mm(1), mm(2)) {
            (true, Some(x), Some(y), Some(z)) => Some(Vec3::new(
                thing.position.x + x,
                thing.position.y + y,
                thing.position.z + z,
            )),
            _ => None,
        };
        Ok(Slot {
            frame,
            standing,
            point: self.points.get(&(frame.node, n)).copied(),
            by_entry,
        })
    }

    /// The turn that form `verb` (`eden:step_down`) of `thing` asks for: its last `walk_to`'s point's `yaw_mdeg`.
    fn asked(&self, thing: Id, verb: &str) -> Result<Option<Asked>, String> {
        let name = verb.strip_prefix("eden:").ok_or("not a form")?;
        let entry = self.kinds.get(&thing).ok_or("no entry")?;
        let form = entry.get("forms").and_then(|f| f.get(name));
        let form = form.ok_or_else(|| format!("its entry has no form {name}"))?;
        let steps = form.get("steps").and_then(Json::arr);
        let walk = steps
            .unwrap_or(&[])
            .iter()
            .rev()
            .find(|s| s.get("step").and_then(Json::str) == Some("walk_to"));
        let Some(walk) = walk else { return Ok(None) };
        let point = walk
            .get("point")
            .and_then(Json::str)
            .ok_or("its walk_to names no point")?;
        let at = entry.get("points").and_then(|p| p.get(point));
        let Some(Json::Int(yaw)) = at.and_then(|p| p.get("yaw_mdeg")) else {
            return Err(format!(
                "walk_to {point} gives no yaw, so its way is not known"
            ));
        };
        // Its point's yaw turns the thing's +z (90 degrees here); the thing itself is unturned (K3 checks it).
        Ok(Some(Asked {
            step: format!("walk_to {point}, yaw_mdeg {yaw}"),
            way: 90.0 - *yaw as f64 / 1000.0,
        }))
    }

    /// Soul `who` leaves its slot by `verb` at `target`, then walks away to `to`, m, while the walker walks. `still`
    /// must not be moved. The slot's thing is where the Soul is now, not `target` (a listener leaves a lecture).
    async fn exit(
        &mut self,
        who: usize,
        verb: &str,
        target: Option<Id>,
        still: &[usize],
        to: (i64, i64),
    ) -> Result<Exit, String> {
        let body = self.bodies[who];
        // A walk of some 34 s: long enough for the exit, and waited for after it.
        self.lap = 1 - self.lap;
        let (x, z) = LANE[self.lap];
        let ground = self.ground;
        let lap = self.souls[WALKER]
            .send("eden:walk", Some(ground), point(x * 1000, z * 1000))
            .await?;
        wait(2_000).await;
        let before = self.pose(body)?;
        let slot = self.slot(before.frame)?;
        let asked = match target {
            Some(thing) if slot.standing => self.asked(thing, verb)?,
            _ => None,
        };
        // Read again, right before the act: nothing may be between this and the act but the clock.
        let seen = self.pose(body)?;
        let sent = u64::try_from(answers::now() / TICK_US).map_err(|e| e.to_string())?;
        let answer = self.souls[who].act(verb, target, BTreeMap::new()).await;
        wait(2_000).await;
        let off = self.rest(body).await;
        let walked = match &answer {
            Ok(()) => self.walk(who, to).await,
            Err(_) => Err("it did not get off, so it was not sent to walk".to_owned()),
        };
        let out = match &walked {
            Ok(()) => self.rest(body).await,
            Err(e) => Err(e.clone()),
        };
        let x = Exit {
            verb: verb.to_owned(),
            soul: self.souls[who].id,
            body,
            ground,
            slot,
            asked,
            sent,
            live: seen,
            answer,
            off,
            walked,
            out,
            walker: self.bodies[WALKER],
            still: still.iter().map(|i| self.bodies[*i]).collect(),
            sitters: self.sitters.clone(),
            unshown: self.unshown.clone(),
        };
        // Only printed: T says whether the walker was a control, and this exit is still judged.
        let ended = self.souls[WALKER].answer(lap).await;
        println!("the walking Soul's walk: {ended:?}");
        Ok(x)
    }

    /// The checks of one exit, on the log as it is now. Called straight after the exit, before anyone else acts.
    fn judged(&self, x: Result<Exit, String>) -> Checks {
        let read = x.and_then(|x| Ok((log_of(&self.dir)?, x)));
        read.map_or_else(|e| nothing(&e), |(k, x)| judge(&k, &x))
    }
}

/// A point of the ground, mm, as a walk's parameters.
fn point(x: i64, z: i64) -> BTreeMap<u64, Value> {
    let um = |mm: i64| {
        let v = mm * 1000;
        u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
    };
    BTreeMap::from([(1, Value::Array(vec![um(x), um(0), um(z)]))])
}

/// A form's one named argument.
fn named(name: &str, value: Value) -> BTreeMap<u64, Value> {
    let pair = Value::Array(vec![Value::Bytes(name.as_bytes().to_vec()), value]);
    BTreeMap::from([(1, Value::Array(vec![pair]))])
}

/// The next message as a value. An error, never a panic, so that every check is still reported.
async fn next(ws: &mut Ws) -> Result<Value, String> {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(90), ws.next())
            .await
            .map_err(|_| "no answer within 90 s")?
            .ok_or("the socket is closed")?
            .map_err(|e| e.to_string())?;
        if let Message::Binary(b) = m {
            return Ok(decode(&b).map_err(|e| e.to_string())?.value);
        }
    }
}

async fn put(ws: &mut Ws, bytes: Vec<u8>) -> Result<(), String> {
    ws.send(Message::Binary(bytes.into()))
        .await
        .map_err(|e| e.to_string())
}

/// One Soul on its own connection through the gateway, signed in with its own token.
struct Soul {
    ws: Ws,
    id: Id,
    lineage: Scope,
    sequence: u64,
}

impl Soul {
    async fn connect(url: &str, id: Id, lineage: Scope, token: &Token) -> Result<Soul, String> {
        let (mut ws, _) = tokio_tungstenite::connect_async(url)
            .await
            .map_err(|e| e.to_string())?;
        let hello = Hello {
            protocol: PROTOCOL,
            build: BUILD.to_vec(),
            refused: None,
            other: None,
        };
        put(&mut ws, hello.to_bytes().map_err(|e| format!("{e:?}"))?).await?;
        next(&mut ws).await?;
        let secret = Name::new(token.reveal()).ok_or("a token that is not a name")?;
        let sign_in = Value::Map(BTreeMap::from([(1, Value::Text(secret))]));
        put(&mut ws, encode(&sign_in).map_err(|e| e.to_string())?).await?;
        let started = Value::Text(Name::new(resume::STARTED).ok_or("a word that is not a name")?);
        match next(&mut ws).await? {
            Value::Map(o) if o.get(&4) == Some(&started) => Ok(Soul {
                ws,
                id,
                lineage,
                sequence: 0,
            }),
            _ => Err("the sign-in did not start".to_owned()),
        }
    }

    /// Sends one intent, and returns its sequence.
    async fn send(
        &mut self,
        verb: &str,
        target: Option<Id>,
        parameters: BTreeMap<u64, Value>,
    ) -> Result<u64, String> {
        self.sequence += 1;
        let i = Intent {
            actor: Actor::Soul(self.id),
            verb: Name::new(verb).ok_or("a verb that is not a name")?,
            target: target.map(Target::Node),
            parameters,
            sequence: self.sequence,
            basis: Version {
                lineage: self.lineage,
                zone: Id::new(self.lineage, 0).ok_or("no zone")?,
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: answers::now() + 600_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        put(
            &mut self.ws,
            encode(&i.to_value()).map_err(|e| e.to_string())?,
        )
        .await?;
        Ok(self.sequence)
    }

    /// The end of the intent of `sequence`: done, or refused with its reason and words. A progress answer is read past.
    async fn answer(&mut self, sequence: u64) -> Result<(), String> {
        loop {
            let Value::Map(f) = next(&mut self.ws).await? else {
                continue;
            };
            let Some(Value::Map(a)) = f.get(&2) else {
                continue;
            };
            if a.get(&2) != Some(&Value::Uint(sequence)) {
                continue;
            }
            match a.get(&3) {
                Some(Value::Uint(1)) => return Ok(()),
                Some(Value::Uint(2)) => {
                    let reason = match a.get(&4) {
                        Some(Value::Text(t)) => t.as_str().to_owned(),
                        _ => "refused with no reason".to_owned(),
                    };
                    let words = match a.get(&8) {
                        Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                        _ => String::new(),
                    };
                    return Err(format!("{reason}: {words}"));
                }
                _ => {}
            }
        }
    }

    async fn act(
        &mut self,
        verb: &str,
        target: Option<Id>,
        parameters: BTreeMap<u64, Value>,
    ) -> Result<(), String> {
        let sequence = self.send(verb, target, parameters).await?;
        self.answer(sequence)
            .await
            .map_err(|e| format!("{verb}: {e}"))
    }
}

/// A gateway in this process, linked to the world's socket, with one token for each Soul: its URL and the tokens.
async fn gateway(socket: &Path, souls: &[Id]) -> Result<(String, Vec<Token>), String> {
    let mut tokens = Tokens::default();
    let mut out = Vec::new();
    for &s in souls {
        let grant = Grant::Actor(Actor::Soul(s));
        let token = Token::issue(grant).map_err(|_| "a token could not be made")?;
        tokens.add(grant, token.hash());
        out.push(token);
    }
    let log: Log = Arc::new(|_: &str| {});
    let gw = Gateway::with_receipts(tokens, BUILD.to_vec(), log, Receipts::off());
    tokio::spawn(world_link::run(gw.clone(), socket.to_owned()));
    let tcp = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(|e| e.to_string())?;
    let address = tcp.local_addr().map_err(|e| e.to_string())?;
    let url = format!("ws://{address}{}", socket::PATH);
    tokio::spawn(axum::serve(tcp, socket::router(gw.clone())).into_future());
    let end = Instant::now() + Duration::from_secs(60);
    while !gw.link.up() {
        if Instant::now() > end {
            return Err("the gateway did not link to the world".to_owned());
        }
        wait(5).await;
    }
    Ok((url, out))
}

// ---- The served cases ----

type Cases = Vec<(String, Checks)>;

/// The cases, or every check of `case` with no result when the world could not be set up. With some cases already
/// read, they are kept, and the failure is one more case.
fn or_nothing(case: &str, mut done: Cases, r: Result<(), String>) -> Cases {
    if let Err(why) = r {
        done.push((format!("{case}, stopped"), nothing(&why)));
    }
    done
}

async fn lectern(done: &mut Cases) -> Result<(), String> {
    let mut w = world("e69a", &[thing("target", "hall_lecture", AT)]).await?;
    let target = w.nodes["target"];
    for (who, to) in [(0, (4, 10)), (1, (8, 11))] {
        w.souls[who]
            .act("eden:take_the_lectern", Some(target), BTreeMap::new())
            .await?;
        wait(3_000).await;
        // The other speaker is far away and at rest; the two sitters never move.
        let x = w
            .exit(who, "eden:step_down", Some(target), &[3, 4, 1 - who], to)
            .await;
        done.push((format!("lectern, speaker {}", who + 1), w.judged(x)));
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a served world of its own, about 3 minutes: run one at a time"]
async fn two_speakers_step_down_from_a_lectern() {
    let mut done = Vec::new();
    let r = lectern(&mut done).await;
    report(or_nothing("lectern", done, r));
}

async fn stage_clear(done: &mut Cases) -> Result<(), String> {
    let mut w = world("e69b", &[thing("target", "stage", AT)]).await?;
    let target = w.nodes["target"];
    for (who, spot, to) in [(0, "spot_1", (4, 10)), (1, "spot_3", (8, 11))] {
        let spot_name = Value::Bytes(spot.as_bytes().to_vec());
        w.souls[who]
            .act("eden:step_up", Some(target), named("spot", spot_name))
            .await?;
        wait(3_000).await;
        let x = w
            .exit(who, "eden:step_down", Some(target), &[3, 4, 1 - who], to)
            .await;
        done.push((format!("stage, clear, {spot}"), w.judged(x)));
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a served world of its own, about 3 minutes: run one at a time"]
async fn two_souls_step_down_from_a_stage_with_a_clear_way() {
    let mut done = Vec::new();
    let r = stage_clear(&mut done).await;
    report(or_nothing("stage, clear", done, r));
}

/// A solid box in the middle of the straight line from spot 1 to its stand point, which stays clear. Both are the
/// stage entry's: (-3150, 1800) and (-1600, 3300) mm from the stage.
async fn stage_solid(done: &mut Cases) -> Result<(), String> {
    let block = Thing {
        solid: Some(150),
        ..thing("block", "test_block", [AT[0] - 2_375, AT[1] + 2_550])
    };
    let mut w = world("e69c", &[thing("target", "stage", AT), block]).await?;
    let target = w.nodes["target"];
    // The box is there from the start, so it is in the leaver's way on as well, and no row shows this spot's x and z:
    // K4 takes K3's point for them (the engine's place code, the entry and the live thing, within 2 mm).
    w.unshown = Some("the solid is in the leaver's way on too".to_owned());
    let spot = Value::Bytes(b"spot_1".to_vec());
    w.souls[0]
        .act("eden:step_up", Some(target), named("spot", spot))
        .await?;
    wait(3_000).await;
    let x = w
        .exit(0, "eden:step_down", Some(target), &[3, 4, 1], (4, 10))
        .await;
    done.push((
        "stage, a solid in the way and its stand point clear".to_owned(),
        w.judged(x),
    ));
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a served world of its own, about 2 minutes: run one at a time"]
async fn a_soul_steps_down_from_a_stage_with_a_solid_in_the_way() {
    let mut done = Vec::new();
    let r = stage_solid(&mut done).await;
    report(or_nothing("stage, solid", done, r));
}

/// Soul 1 walks to where it takes every point the engine tries for a body set down from `slot` at `stand` (the
/// entry's own x and z, mm from [`AT`]), and is read there at rest. READ `sim::slots::rise_point`: it tries from the
/// stand point to a body's radius further on, away from the slot, and a point with a body within `LANDING_ROOM` is
/// taken. The middle of that line is used, so it does not matter just where the walk ends or the Soul was born. If both
/// ends are within that of the Soul, so is all between. This sets a case up. It never decides a check.
async fn stand_in_the_way(w: &mut World, slot: [i64; 2], stand: [i64; 2]) -> Result<(), String> {
    let (dx, dz) = (stand[0] - slot[0], stand[1] - slot[1]);
    let len = (dx * dx + dz * dz).isqrt();
    if len == 0 {
        return Err("the slot and its stand point are one point".to_owned());
    }
    let on = |mm: i64| [stand[0] + dx * mm / len, stand[1] + dz * mm / len];
    let (near, middle, far) = (
        on(0),
        on(sim::ground::HUMAN_RADIUS / 2),
        on(sim::ground::HUMAN_RADIUS),
    );
    let ground = w.ground;
    w.souls[1]
        .act(
            "eden:walk",
            Some(ground),
            point(AT[0] + middle[0], AT[1] + middle[1]),
        )
        .await?;
    let p = w.rest(w.bodies[1]).await?.position;
    for end in [near, far] {
        let end = Vec3::new((AT[0] + end[0]) * 1000, 0, (AT[1] + end[1]) * 1000);
        let away = plan(p, end);
        println!("the Soul in the way is at {p:?}, {away} µm from {end:?}");
        if away > sim::controller::LANDING_ROOM - SAME {
            return Err(format!("the Soul in the way is {away} µm from {end:?}"));
        }
    }
    Ok(())
}

async fn stage_taken(done: &mut Cases) -> Result<(), String> {
    let mut w = world("e69d", &[thing("target", "stage", AT)]).await?;
    let target = w.nodes["target"];
    let spot = Value::Bytes(b"spot_1".to_vec());
    w.souls[0]
        .act("eden:step_up", Some(target), named("spot", spot))
        .await?;
    wait(3_000).await;
    // The stage entry's `spot_1` and its stand point, `steps`.
    stand_in_the_way(&mut w, [-3_150, 1_800], [-1_600, 3_300]).await?;
    let x = w
        .exit(0, "eden:step_down", Some(target), &[3, 4, 1], (4, 10))
        .await;
    done.push(("stage, a Soul on its stand point".to_owned(), w.judged(x)));
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a served world of its own, about 2 minutes: run one at a time"]
async fn a_soul_steps_down_from_a_stage_with_its_stand_point_taken() {
    let mut done = Vec::new();
    let r = stage_taken(&mut done).await;
    report(or_nothing("stage, taken", done, r));
}

/// #5695: a Soul gets on the stage by `step_up` and off by `step_down`, both done. On the way up, from the row before
/// its `step_up` to its first slot row, no ground row is more than a walk's climb ([`HEIGHT_MOST`]) above or below the
/// one before, and the last is at its slot's height (the engine's place code, K3's).
async fn stage_get_on() -> Result<(), String> {
    let mut w = world("e69h", &[thing("target", "stage", AT)]).await?;
    let (target, body) = (w.nodes["target"], w.bodies[0]);
    let from = log_of(&w.dir)?.rows.get(&body).map_or(0, Vec::len);
    let spot = Value::Bytes(b"spot_1".to_vec());
    w.souls[0]
        .act("eden:step_up", Some(target), named("spot", spot))
        .await?;
    let kept = log_of(&w.dir)?;
    let rows = kept.rows.get(&body).map_or(&[][..], Vec::as_slice);
    let rows = &rows[from.saturating_sub(1).min(rows.len())..];
    let on = rows
        .iter()
        .position(|r| r.pose.frame.slot.is_some())
        .ok_or("no slot row after step_up")?;
    let up = &rows[..on];
    if up.len() < 2 || up.iter().any(|r| r.pose.frame.node != w.ground) {
        return Err(format!("{} ground rows before the slot row", up.len()));
    }
    let mut side = 0;
    for pair in up.windows(2) {
        let (a, b) = (pair[0].pose.position, pair[1].pose.position);
        if let Some(d) = too_far_up_or_down(a, b) {
            return Err(format!("{d} µm up or down at tick {}", pair[1].tick));
        }
        side = side.max(plan(a, b));
    }
    let frame = rows[on].pose.frame;
    let slot = frame.slot.ok_or("not in a slot")?;
    let point = w.points.get(&(frame.node, slot)).ok_or("no slot point")?;
    let top = up.last().map_or(0, |r| r.pose.position.y);
    if (top - point.y).abs() > SAME {
        return Err(format!(
            "{top} µm high before its slot row, the slot {} µm",
            point.y
        ));
    }
    // Sideways is printed, not judged: the glide's pace is set by its climb (#5695), and a spot far from its steps
    // is glided to faster than a walk (#5729's ground moves in a standing slot).
    println!(
        "got on over {} ground rows, last at {top} µm; most sideways in a tick {side} µm",
        up.len()
    );
    w.souls[0]
        .act("eden:step_down", Some(target), BTreeMap::new())
        .await?;
    w.rest(body).await.map(|_| ())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a served world of its own, about 2 minutes: run one at a time"]
async fn a_soul_gets_on_a_stage_at_a_walks_climb_and_off_again() {
    let r = stage_get_on().await;
    assert!(r.is_ok(), "stage, get on and off: {r:?}");
}

/// Into the phone box by its own forms, then out; with `taken`, Soul 1 stands at its doorway first.
async fn phone_box(tag: &str, taken: bool, done: &mut Cases) -> Result<(), String> {
    let mut w = world(tag, &[thing("target", "phone_box", AT)]).await?;
    let target = w.nodes["target"];
    for verb in ["eden:open", "eden:step_in"] {
        w.souls[0].act(verb, Some(target), BTreeMap::new()).await?;
        wait(3_000).await;
    }
    if taken {
        // The phone box entry's `inside` and its stand point, `doorway`.
        stand_in_the_way(&mut w, [0, 0], [0, 900]).await?;
    }
    let x = w
        .exit(0, "eden:step_out", Some(target), &[3, 4, 1], (4, 10))
        .await;
    let how = if taken {
        "a Soul at its doorway"
    } else {
        "clear"
    };
    done.push((format!("phone box, {how}"), w.judged(x)));
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a served world of its own, about 2 minutes: run one at a time"]
async fn a_soul_steps_out_of_a_phone_box_with_a_clear_way() {
    let mut done = Vec::new();
    let r = phone_box("e69e", false, &mut done).await;
    report(or_nothing("phone box, clear", done, r));
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a served world of its own, about 2 minutes: run one at a time"]
async fn a_soul_steps_out_of_a_phone_box_with_its_doorway_taken() {
    let mut done = Vec::new();
    let r = phone_box("e69f", true, &mut done).await;
    report(or_nothing("phone box, taken", done, r));
}

/// The controls: a listener leaves a bench by the lecture's own `leave`, and a Soul rises from a chair.
async fn controls(done: &mut Cases) -> Result<(), String> {
    let mut w = world("e69g", &[thing("target", "hall_lecture", AT)]).await?;
    let (target, bench, chair) = (w.nodes["target"], w.nodes["bench-b"], w.nodes["chair-b"]);
    let seat = Value::Array(vec![bench.to_value(), Value::Uint(1)]);
    w.souls[0]
        .act("eden:attend", Some(target), named("seat", seat))
        .await?;
    wait(3_000).await;
    let x = w
        .exit(0, "eden:leave", Some(target), &[3, 4, 1], (-2, 11))
        .await;
    done.push(("a listener's leave".to_owned(), w.judged(x)));
    w.souls[1]
        .act("eden:sit", Some(chair), BTreeMap::new())
        .await?;
    wait(3_000).await;
    let x = w.exit(1, "eden:rise", None, &[3, 4, 0], (8, 11)).await;
    done.push(("an ordinary rise from a chair".to_owned(), w.judged(x)));
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a served world of its own, about 3 minutes: run one at a time"]
async fn controls_a_listener_leaves_and_a_soul_rises() {
    let mut done = Vec::new();
    let r = controls(&mut done).await;
    report(or_nothing("controls", done, r));
}

// ---- The readers and the rules, on made-up records ----

fn id(n: u64) -> Id {
    Id::new(Scope([0x69; 16]), n).unwrap()
}

const GROUND: u64 = 1;
const PLATFORM: u64 = 2;
const LEAVER: u64 = 3;
const MOVER: u64 = 4;
const STILL: u64 = 5;

fn pose(frame: Frame, position: Vec3, mdeg: i64) -> Pose {
    Pose {
        frame,
        position,
        orientation: Quat::from_yaw_mdeg(mdeg).unwrap(),
        support: match frame.slot {
            Some(_) => Support::Slot,
            None => Support::Surface {
                surface: frame.node,
                height: 0,
            },
        },
    }
}

fn floor() -> Frame {
    Frame {
        node: id(GROUND),
        slot: None,
    }
}

fn in_slot() -> Frame {
    Frame {
        node: id(PLATFORM),
        slot: Some(1),
    }
}

fn row(tick: u64, pose: Pose) -> Row {
    Row {
        tick,
        pose,
        stance: pose.frame.slot.map(|_| Stance::Stand),
        on_link: false,
    }
}

/// A made-up exit at tick 110, sent at tick 100, that every check passes. The slot's point is at height 0.
fn made_up() -> (Kept, Exit) {
    let off = pose(floor(), Vec3::ZERO, 0);
    let out = pose(floor(), Vec3::new(1_000_000, 0, 0), 0);
    let mut k = Kept {
        ticks: (90..=160).collect(),
        ..Kept::default()
    };
    let mut rows = vec![
        row(40, off),
        row(50, pose(in_slot(), Vec3::ZERO, 0)),
        row(110, off),
    ];
    // Its own walk away: 50 mm a tick, from tick 131.
    for n in 1..=20_i64 {
        rows.push(row(
            130 + n as u64,
            pose(floor(), Vec3::new(n * 50_000, 0, 0), 0),
        ));
    }
    k.rows.insert(id(LEAVER), rows);
    let walks = (90..=160)
        .map(|t| {
            row(
                t,
                pose(floor(), Vec3::new(t as i64 * 50_000, 0, 9_000_000), 0),
            )
        })
        .collect();
    k.rows.insert(id(MOVER), walks);
    k.rows.insert(
        id(STILL),
        vec![row(10, pose(floor(), Vec3::new(0, 0, 5_000_000), 0))],
    );
    // Two who sat, at points that share neither x nor z.
    let mut sitters = Vec::new();
    for (n, at) in [(6, (1, 2)), (7, (3, 4))] {
        let at = Vec3::new(at.0 * 1_000_000, 0, at.1 * 1_000_000);
        let seat = Frame {
            node: id(n + 10),
            slot: Some(1),
        };
        let rows = vec![
            row(20, pose(floor(), at, 0)),
            row(21, pose(seat, Vec3::ZERO, 0)),
        ];
        k.rows.insert(id(n), rows);
        sitters.push((id(n), seat, Some(Vec3::new(at.x, 465_000, at.z))));
    }
    for how in ["done", "walk.goal-moved"] {
        k.ends.push(End {
            body: id(LEAVER),
            how: how.to_owned(),
            node: id(GROUND),
            at: Vec3::ZERO,
            row: Some(row(110, off)),
        });
    }
    k.intents = vec![
        (101, id(LEAVER), "eden:step_down".to_owned()),
        (130, id(LEAVER), "eden:walk".to_owned()),
    ];
    let x = Exit {
        verb: "eden:step_down".to_owned(),
        soul: id(8),
        body: id(LEAVER),
        ground: id(GROUND),
        slot: Slot {
            frame: in_slot(),
            standing: true,
            point: Some(Vec3::ZERO),
            by_entry: Some(Vec3::ZERO),
        },
        asked: None,
        sent: 100,
        live: pose(in_slot(), Vec3::ZERO, 0),
        answer: Ok(()),
        off: Ok(off),
        walked: Ok(()),
        out: Ok(out),
        walker: id(MOVER),
        still: vec![id(STILL)],
        sitters,
        unshown: None,
    };
    (k, x)
}

/// What check `letter` says of `(k, x)`.
fn says(letter: &str, (k, x): &(Kept, Exit)) -> Said {
    let all = judge(k, x);
    assert_eq!(all.len(), LETTERS.len(), "every check is there once");
    let found = all.into_iter().find(|(l, _)| *l == letter);
    found.expect("a check").1
}

fn passes(letter: &str, case: &(Kept, Exit)) -> bool {
    matches!(says(letter, case), Pass(_))
}

fn fails(letter: &str, case: &(Kept, Exit)) -> bool {
    matches!(says(letter, case), Fail(_))
}

fn none(letter: &str, case: &(Kept, Exit)) -> bool {
    matches!(says(letter, case), NoResult(_))
}

fn rows_of(case: &mut (Kept, Exit), n: u64) -> &mut Vec<Row> {
    case.0.rows.get_mut(&id(n)).expect("rows")
}

/// Puts the made-up slot's point at `at`, both ways it is read, and the row before getting on at its x and z (K4).
fn raise(case: &mut (Kept, Exit), at: Vec3) {
    case.1.slot.point = Some(at);
    case.1.slot.by_entry = Some(at);
    let on = &mut rows_of(case, LEAVER)[0].pose.position;
    *on = Vec3::new(at.x, on.y, at.z);
}

#[test]
fn every_line_with_a_slot_s_height_says_where_it_is_from() {
    let mut seen = BTreeSet::new();
    let mut check = |checks: Checks| {
        assert_eq!(unlabelled(&checks), Vec::<&str>::new());
        for (letter, said) in &checks {
            let (how, text) = match said {
                Pass(text) => ("pass", text),
                Fail(text) => ("fail", text),
                NoResult(text) => ("no result", text),
            };
            assert_eq!(text.contains(HEIGHT_LABEL), LABELLED.contains(letter));
            seen.insert((*letter, how));
        }
    };
    let good = made_up();
    check(judge(&good.0, &good.1));
    let mut case = made_up();
    raise(&mut case, Vec3::new(0, HEIGHT_MOST + 1, 0));
    check(judge(&case.0, &case.1)); // B and P fail
    case.1.slot.by_entry = None;
    case.1.unshown = Some("a made-up reason".to_owned());
    case.1.sitters.clear();
    check(judge(&case.0, &case.1)); // K2, K3 and K4 have no result, so B and P have none either
    let mut seat = made_up();
    seat.1.slot.standing = false;
    check(judge(&seat.0, &seat.1));
    check(nothing("a made-up reason"));
    for (letter, how) in [
        ("B", "pass"),
        ("B", "fail"),
        ("B", "no result"),
        ("P", "pass"),
        ("P", "fail"),
        ("P", "no result"),
        ("K2", "pass"),
        ("K2", "no result"),
        ("K3", "pass"),
        ("K3", "no result"),
        ("K4", "pass"),
        ("K4", "no result"),
    ] {
        assert!(seen.contains(&(letter, how)), "{letter} {how} was not read");
    }
    // Each one is noticed without its label.
    for l in LABELLED {
        let mut checks = judge(&good.0, &good.1);
        for (letter, said) in &mut checks {
            if *letter == l {
                *said = Pass("no label".to_owned());
            }
        }
        assert_eq!(unlabelled(&checks), [l]);
    }
}

#[test]
fn the_limits_are_what_the_engine_s_code_gives() {
    // 1.4 m/s along a surface at STEEP: its climb in one tick, µm. STEEP is rise over run, in millionths.
    let (rise, one) = (i128::from(sim::ground::STEEP), 1_000_000_i128);
    let along = i128::from(sim::gaits::WALK.speed) * i128::from(TICK_US) / one;
    let climb = along * rise / (one * one + rise * rise).isqrt();
    assert!((34_900..=35_100).contains(&climb), "{climb} µm");
    assert_eq!(HEIGHT_MOST, 45_000);
    assert_eq!(SIDEWAYS_MOST, 80_000);
    assert_eq!(sim::slots::STEP_OFF % TICK_US, 0, "a whole number of ticks");
}

#[test]
fn a_made_up_good_exit_passes_every_check() {
    let case = made_up();
    for l in LETTERS {
        assert!(passes(l, &case), "{l}: {:?}", says(l, &case));
    }
}

#[test]
fn sideways_is_judged_just_under_and_just_over() {
    let mut case = made_up();
    raise(&mut case, Vec3::new(SIDEWAYS_MOST, 0, 0));
    assert!(passes("A", &case));
    raise(&mut case, Vec3::new(SIDEWAYS_MOST + 1, 0, 0));
    assert!(fails("A", &case), "{:?}", says("A", &case));
    // Rows 60 ticks apart are still compared with one tick's limit; and a jump after the exit fails as well.
    let mut case = made_up();
    let last = rows_of(&mut case, LEAVER).last().copied().unwrap();
    let on = last.pose.position.x;
    let far = pose(floor(), Vec3::new(on + SIDEWAYS_MOST + 1, 0, 0), 0);
    rows_of(&mut case, LEAVER).push(row(1_000, far));
    assert!(fails("A", &case));
}

#[test]
fn height_is_judged_just_under_and_just_over() {
    let mut case = made_up();
    raise(&mut case, Vec3::new(0, HEIGHT_MOST, 0));
    assert!(passes("B", &case));
    raise(&mut case, Vec3::new(0, HEIGHT_MOST + 1, 0));
    assert!(fails("B", &case), "{:?}", says("B", &case));
    raise(&mut case, Vec3::new(0, -HEIGHT_MOST - 1, 0));
    assert!(fails("B", &case), "up fails as down does");
}

#[test]
fn a_seat_s_own_height_is_not_judged_but_its_feet_are() {
    let mut case = made_up();
    case.1.slot.standing = false;
    raise(&mut case, Vec3::new(0, 465_000, 0));
    assert!(passes("B", &case), "{:?}", says("B", &case));
    // Its feet just before getting on, against just after getting off.
    let on = |y| pose(floor(), Vec3::new(0, y, 0), 0);
    rows_of(&mut case, LEAVER)[0].pose = on(HEIGHT_MOST);
    assert!(passes("B", &case));
    rows_of(&mut case, LEAVER)[0].pose = on(HEIGHT_MOST + 1);
    assert!(fails("B", &case));
    // Sideways is judged as for any slot.
    raise(&mut case, Vec3::new(SIDEWAYS_MOST + 1, 465_000, 0));
    assert!(fails("A", &case));
}

#[test]
fn turning_is_judged_just_under_and_just_over() {
    let turned_by = |mdeg: i64| {
        let mut case = made_up();
        // One tick after the exit, before the Soul's own walk.
        let turn = row(111, pose(floor(), Vec3::ZERO, mdeg));
        rows_of(&mut case, LEAVER).insert(3, turn);
        case
    };
    assert!(passes("C", &turned_by(99)));
    assert!(
        fails("C", &turned_by(101)),
        "{:?}",
        says("C", &turned_by(101))
    );
    assert!(fails("C", &turned_by(-101)));
    // Small turns that add up fail too.
    let mut case = turned_by(60);
    rows_of(&mut case, LEAVER).insert(4, row(112, pose(floor(), Vec3::ZERO, 120)));
    assert!(fails("C", &case));
    // A turn after the Soul's next intent is that intent's.
    let mut case = made_up();
    rows_of(&mut case, LEAVER).push(row(155, pose(floor(), Vec3::new(1_000_000, 0, 0), 90_000)));
    assert!(passes("C", &case));
    // With no intent of its own in the log, there is no result.
    case.0.intents.clear();
    assert!(none("C", &case));
}

#[test]
fn a_slot_row_s_facing_is_never_judged_and_the_ground_row_before_it_is() {
    let mut case = made_up();
    rows_of(&mut case, LEAVER)[1].pose = pose(in_slot(), Vec3::ZERO, 45_000);
    assert!(passes("C", &case), "{:?}", says("C", &case));
    // Its last ground row before getting on, just under and just over.
    for (mdeg, good) in [(99, true), (101, false)] {
        let mut case = made_up();
        rows_of(&mut case, LEAVER)[0].pose = pose(floor(), Vec3::ZERO, mdeg);
        assert_eq!(passes("C", &case), good);
        assert_eq!(fails("C", &case), !good);
    }
    // Set down facing the slot's way for one row, then turned back: that fails too.
    let mut case = made_up();
    rows_of(&mut case, LEAVER)[2].pose = pose(floor(), Vec3::ZERO, 5_000);
    rows_of(&mut case, LEAVER).insert(3, row(111, pose(floor(), Vec3::ZERO, 0)));
    assert!(fails("C", &case));
    // With its own act in between, or no ground row before it got on, there is no result.
    let mut case = made_up();
    case.0
        .intents
        .insert(0, (60, id(LEAVER), "eden:wave".to_owned()));
    assert!(none("C", &case));
    let mut case = made_up();
    rows_of(&mut case, LEAVER).remove(0);
    assert!(none("C", &case));
}

#[test]
fn only_an_asked_walk_s_arrival_may_turn_it_and_only_its_way() {
    // Its form is done at tick 124. A yaw of 90 degrees turns a body's facing by -90.
    let asked = |way: f64, tick: u64| {
        let mut case = made_up();
        case.1.asked = Some(Asked {
            step: "walk_to a made-up point".to_owned(),
            way,
        });
        let end = (124, id(LEAVER), "souls:done".to_owned());
        case.0.formed.push(end);
        let turn = row(tick, pose(floor(), Vec3::ZERO, 90_000));
        rows_of(&mut case, LEAVER).insert(3, turn);
        case
    };
    for tick in [124, 125] {
        let case = asked(-90.0, tick);
        assert!(passes("C", &case), "{:?}", says("C", &case));
    }
    // Just over the limit the other way, and a tick too early or too late.
    assert!(passes("C", &asked(-90.09, 125)));
    assert!(fails("C", &asked(-90.11, 125)));
    assert!(fails("C", &asked(-90.0, 123)) && fails("C", &asked(-90.0, 126)));
    // The asked way, but before the walk starts: the first mistake.
    assert!(fails("C", &asked(-90.0, 111)));
    // A turn while it walks, turned back before it arrives: the second mistake.
    let mut case = asked(-90.0, 125);
    let walking = |tick, mdeg| row(tick, pose(floor(), Vec3::new(70_000, 0, 0), mdeg));
    rows_of(&mut case, LEAVER).insert(3, walking(118, 5_000));
    rows_of(&mut case, LEAVER).insert(4, walking(119, 0));
    assert!(fails("C", &case), "{:?}", says("C", &case));
    // It never turned the asked way, and a form whose end was not logged.
    let mut case = asked(-90.0, 125);
    rows_of(&mut case, LEAVER).remove(3);
    assert!(fails("C", &case));
    let mut case = asked(-90.0, 125);
    case.0.formed.clear();
    assert!(none("C", &case));
}

#[test]
fn a_seat_s_turn_is_only_reported() {
    let mut case = made_up();
    case.1.slot.standing = false;
    rows_of(&mut case, LEAVER)[2].pose = pose(floor(), Vec3::ZERO, 90_000);
    assert!(passes("C", &case));
}

#[test]
fn a_body_in_a_platform_fails_at_any_speed() {
    let point = Vec3::new(0, 100_000, 0);
    let below = |x, down| Vec3::new(x, point.y - down, 0);
    assert!(!in_platform(point, below(0, PLATFORM_LOW)));
    assert!(in_platform(point, below(0, PLATFORM_LOW + 1)));
    assert!(in_platform(point, below(PLATFORM_NEAR, PLATFORM_LOW + 1)));
    assert!(!in_platform(
        point,
        below(PLATFORM_NEAR + 1, PLATFORM_LOW + 1)
    ));
    // Slowly down through it: no jump, but it is in the platform.
    let mut case = made_up();
    raise(&mut case, point);
    let down = (1..=10)
        .map(|n: i64| {
            let at = Vec3::new(0, 100_000 - n * 10_000, 0);
            row(109 + n as u64, pose(floor(), at, 0))
        })
        .collect::<Vec<_>>();
    drop(rows_of(&mut case, LEAVER).splice(2..3, down));
    assert!(passes("B", &case), "{:?}", says("B", &case));
    assert!(fails("P", &case));
    // Only the exit itself is judged: four ticks on is, five is not. A later ordinary walk under it passes.
    for (tick, judged) in [(114, true), (115, false)] {
        let mut case = made_up();
        raise(&mut case, point);
        rows_of(&mut case, LEAVER)[2].pose = pose(floor(), Vec3::new(300_000, 0, 0), 0);
        rows_of(&mut case, LEAVER).insert(3, row(tick, pose(floor(), Vec3::ZERO, 0)));
        assert_eq!(fails("P", &case), judged);
        assert_eq!(passes("P", &case), !judged);
    }
}

#[test]
fn one_tick_needs_every_tick_and_both_controls() {
    let mut case = made_up();
    case.0.ticks.remove(&105);
    assert!(none("T", &case));
    let mut case = made_up();
    rows_of(&mut case, MOVER).retain(|r| r.tick != 105);
    assert!(none("T", &case));
    // A walking Soul whose row did not change there is no control.
    let mut case = made_up();
    let at = rows_of(&mut case, MOVER)[14].pose;
    rows_of(&mut case, MOVER)[15].pose = at;
    assert!(none("T", &case), "tick 105 has no change");
    let mut case = made_up();
    rows_of(&mut case, STILL).push(row(105, pose(floor(), Vec3::ZERO, 0)));
    assert!(none("T", &case));
    // The leaver's own row in its slot after the live read.
    let mut case = made_up();
    let again = row(104, pose(in_slot(), Vec3::ZERO, 0));
    rows_of(&mut case, LEAVER).insert(2, again);
    assert!(none("T", &case));
}

#[test]
fn a_missing_or_wrong_reading_is_no_result() {
    // K1: 2 mm agrees, a little more does not, and one walk's end is too few.
    let mut case = made_up();
    case.0.ends[0].at = Vec3::new(SAME, 0, 0);
    assert!(passes("K1", &case));
    case.0.ends[0].at = Vec3::new(SAME + 1, 0, 0);
    for l in ["K1", "T", "A", "B", "C", "E", "P", "O"] {
        assert!(none(l, &case), "{l}");
    }
    let mut case = made_up();
    case.0.ends.pop();
    assert!(none("K1", &case));
    let mut case = made_up();
    case.0.off_time = Some("a made-up tick off its time".to_owned());
    assert!(none("K1", &case));
    // K2: a seat 2 mm off agrees, a little more does not; and seats that share x are not enough.
    for (off, good) in [(SAME, true), (SAME + 1, false)] {
        let mut case = made_up();
        case.1.sitters[0].2 = Some(Vec3::new(1_000_000 + off, 465_000, 2_000_000));
        assert_eq!(passes("K2", &case), good);
        assert_eq!(none("B", &case), !good);
    }
    let mut case = made_up();
    case.1.sitters[1] = case.1.sitters[0];
    assert!(none("K2", &case));
    // K4: the same for the very slot judged, a seat or not; and a case that cannot show it.
    for standing in [true, false] {
        for (off, good) in [(SAME, true), (SAME + 1, false)] {
            let mut case = made_up();
            case.1.slot.standing = standing;
            rows_of(&mut case, LEAVER)[0].pose = pose(floor(), Vec3::new(0, 0, off), 0);
            assert_eq!(passes("K4", &case), good);
            for l in ["A", "B", "C", "P"] {
                assert_eq!(none(l, &case), !good, "{l}");
            }
        }
        // Another slot's row will not do, even one of the same thing at the same point.
        let mut case = made_up();
        case.1.slot.standing = standing;
        let other = Frame {
            node: id(PLATFORM),
            slot: Some(2),
        };
        case.1.slot.frame = other;
        assert!(none("K4", &case));
        for l in ["A", "B", "C", "P"] {
            assert!(none(l, &case), "{l}");
        }
        let mut case = made_up();
        case.1.slot.standing = standing;
        // A slot its leaver's own row cannot show takes K3's point for x and z, and only while K3 holds.
        case.1.unshown = Some("a made-up reason".to_owned());
        assert!(passes("K4", &case), "{:?}", says("K4", &case));
        case.1.slot.by_entry = None;
        for l in ["K4", "A", "B", "C", "P"] {
            assert!(none(l, &case), "{l}");
        }
    }
    // K3: the same for the raised slot, and a body that is not live at 0 in it.
    for (off, good) in [(SAME, true), (SAME + 1, false)] {
        let mut case = made_up();
        case.1.slot.by_entry = Some(Vec3::new(0, off, 0));
        assert_eq!(passes("K3", &case), good);
        assert_eq!(none("P", &case), !good);
    }
    let mut case = made_up();
    case.1.live = pose(floor(), Vec3::ZERO, 0);
    assert!(none("K3", &case) && none("T", &case));
    // A standing slot whose row does not say it stands.
    let mut case = made_up();
    rows_of(&mut case, LEAVER)[1].stance = Some(Stance::Sit);
    assert!(none("B", &case) && none("C", &case));
    // No row that leaves the slot, and a row on a link.
    let mut case = made_up();
    rows_of(&mut case, LEAVER).truncate(2);
    assert!(none("T", &case) && none("A", &case) && none("C", &case) && none("P", &case));
    let mut case = made_up();
    rows_of(&mut case, LEAVER)[3].on_link = true;
    assert!(none("A", &case) && none("B", &case));
}

#[test]
fn what_holds_it_up_who_else_moved_and_being_out_are_judged() {
    // D: held up by something else, or not at rest.
    let mut case = made_up();
    let mut up = pose(floor(), Vec3::ZERO, 0);
    up.support = Support::Surface {
        surface: id(GROUND),
        height: 1,
    };
    case.1.off = Ok(up);
    assert!(fails("D", &case) && fails("O", &case));
    case.1.off = Err("not at rest".to_owned());
    assert!(none("D", &case) && none("O", &case));
    // E: a still Soul's row, and a move by the world.
    let mut case = made_up();
    rows_of(&mut case, STILL).push(row(140, pose(floor(), Vec3::ZERO, 0)));
    assert!(fails("E", &case));
    let mut case = made_up();
    let moved = (120, "souls:step-aside".to_owned(), id(LEAVER));
    case.0.moves.push(moved);
    assert!(fails("E", &case) && fails("O", &case));
    let mut case = made_up();
    case.1.still.clear();
    assert!(none("E", &case) && none("T", &case));
    // O: just under and just at 900 mm, a refused walk, and no walk of its own in the log.
    for (far, good) in [(OUT, true), (OUT - 1, false)] {
        let mut case = made_up();
        case.1.out = Ok(pose(floor(), Vec3::new(far, 0, 0), 0));
        assert_eq!(passes("O", &case), good);
        assert_eq!(fails("O", &case), !good);
    }
    let mut case = made_up();
    case.1.walked = Err("a made-up refusal".to_owned());
    assert!(fails("O", &case));
    let mut case = made_up();
    case.0.intents.truncate(1);
    assert!(none("O", &case));
    // N: refused with no next step fails, and one this test cannot run is no result. Neither is out.
    let mut case = made_up();
    case.1.answer = Err("off-surface: no way out".to_owned());
    assert!(fails("N", &case) && none("O", &case) && none("D", &case));
    case.1.answer = Err("off-surface: a Soul is in the way; next: ask it to move".to_owned());
    assert!(none("N", &case));
}

#[test]
fn which_body_the_world_moved_is_read() {
    let fields = BTreeMap::from([(1, id(1).to_value()), (3, id(3).to_value())]);
    let said = |name: &str, on: u64| moved_by_world(name, id(on), &fields);
    assert_eq!(said("souls:step-aside", 3), Ok(Some(id(3))));
    assert!(said("souls:step-aside", 1).is_err(), "field 1 is not it");
    assert_eq!(said("souls:walk-out", 1), Ok(Some(id(1))));
    assert!(said("souls:walk-out", 3).is_err());
    assert_eq!(said("souls:make-way", 1), Ok(None));
    assert!(kept(b"not a log").is_err());
}

#[test]
fn facings_and_plans_are_read() {
    let way = |mdeg| facing(Quat::from_yaw_mdeg(mdeg).unwrap()).unwrap();
    assert!((way(0)).abs() < 0.001);
    // +90 degrees about +y takes +x to -z.
    assert!(apart(way(90_000), -90.0).abs() < 0.001);
    assert!(apart(way(180_000), 180.0).abs() < 0.001);
    assert!((apart(179.95, -179.95) - 0.1).abs() < 0.000_1);
    assert!((apart(-179.0, 179.0) + 2.0).abs() < 0.000_1);
    assert_eq!(plan(Vec3::ZERO, Vec3::new(3_000, 9, 4_000)), 5_000);
}
