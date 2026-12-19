//! The world takes intents, commits them at the next tick and answers after that tick's sync (Engine v2 I4, #2687;
//! the durability contract, `v2/docs/durability.md`: an act is acknowledged once it is on the machine's disk).
//!
//! Three threads, so the clock never waits on a disk or a rule:
//!
//! - **The clock thread** ([`start`]) takes each intent as it arrives: a repeat gets its kept answer or
//!   `intent.stale-seq` (`sim::commit::acts`), an expired one ends `intent.expired`, and a fresh one gets an id
//!   minted from the world's lineage, a deadline on the due list and a place on the checkers' queue (I3). At each tick
//!   it commits the checks that came back (`sim::commit::commit`), ends the acts whose deadline has passed
//!   (`act.timed-out`), and writes one record: a T6 part of the tick's entries, whose field [`ANSWERED`] lists every
//!   intent answered in the tick with its answer. Every entry an intent causes names it as its cause, so its receipt
//!   is found by that index. The logged intent is the intent as received, which holds no free text (below).
//! - **The answers thread** ([`answer_loop`]) owns the log: it waits until the words the tick kept are on the disk
//!   (the clock queues them in K16's text store and never waits for its sync, #4134), appends the tick's record,
//!   waits until the record is on the disk, and only then sends that tick's answers. Answers leave in tick order, so a repeat answered from the
//!   kept table also waits for the sync of the tick that took it.
//! - **Checker threads** (`checkers`), as I3 left them.
//!
//! **A move** (a walk, a sit or a rise, I4b #3156) is taken the same way, but goes to the world's bodies
//! ([`crate::bodies`]) instead of the checkers. At the next tick it starts, or is refused by name, and writes an entry
//! ([`MOVE_STARTED`]); the bodies step to the tick's world time; when it ends it writes another ([`MOVE_ENDED`], with
//! how) and is answered: a receipt naming its entries when done, else a refusal naming how it ended
//! (`claim-taken`, `resource-held`, `out-of-reach`, ...). A gateway walk (C29) gets its planned route's time at its gait's
//! speed, plus a margin (never under the walking time) and crossings, from the tick its route is planned, with no total cap and never beyond the
//! intent's expiry. Its deadline is written as C20's entry and it receives C20's one progress answer in that tick
//! (W11, #4087); a form act whose list goes on to its next alternative gets one for each run it starts (#8276). A walk that makes no progress is the never-stuck ladder's (0.133 N1, `crate::unstick`): routed again,
//! still bodies stepped aside, a shoulder turn, then its order ended `goal-unreachable` at 15 s.
//! No move outlives its act: a walk still going at its act's deadline stops in that tick and ends `act.timed-out`; a
//! sit, a lie or a rise runs to its end (a seat is never left half taken) and ends so then; a walk a new move
//! replaces ends `claim-taken` in the tick the new move starts.
//!
//! **A restart** starts from the newest checkpoint that verifies, when the world takes them (K5, K18c #3176): its
//! tree, and its carry (each actor's last sequence and kept answers, the next intent id, every body's pose and seat,
//! the tick); the log is opened at the checkpoint's durable place (K4b) and only the records after it are replayed.
//! Without one it replays the whole log onto the world as built. Either way each record's entries are applied, the
//! receipts index and the kept answers are rebuilt from it, and new intent ids follow the last one minted. A repeat
//! after a restart gets the answer it had. An intent that was open at the kill was never answered: a tick's part lists
//! the acts taken since the last part that are still open ([`OPENED`]), and a restart keeps those its log never
//! answered. Sent again by the gateway, such an act is taken under the id it had (#8311), so what it did under that id
//! (a form's effect, kept by intent) is not done twice and it gets the answer it would have had. A body the log last
//! had in a seat is seated in it again, the seat held in the slots table (`crate::bodies`).
//!
//! **Free text** goes to K16's text store first and the log holds its reference only (`{21: id}`, T8 rule 6). Words
//! come in an intent as T8's `{23: words}` (CBOR text is names only, so words are bytes). Each is kept in K16's store
//! ([`Config::text`]) and replaced by its reference before the intent is logged or acted on (V1b, #3361,
//! [`crate::words`]): none of their bytes reach the log (`a5_` test). A `say`, a `whisper` or a `describe` writes its
//! entry at once and is answered with a receipt after its tick's sync.
//!
//! **Joins and leaves** (C3, #3367; K10's one path, `sim::life`), when [`Config::join`] is given: a Soul's first
//! intent asks its body's birth and waits for it. At the start of a coming tick (K10's budget a tick) the body is born
//! by its entry: a `souls:body` node on the ground at a standing place, linked `souls:body-of` to its Soul, and the
//! controller's. A first intent of verb [`JOIN`] carries the body's name and description as words (parameters 1 and
//! 2, kept as a describe's) and the node is created with their references ([`words::NAME`], [`words::DESCRIPTION`]);
//! the join is answered with the birth's entry. Any other first intent is taken once the body is born. [`LEAVE`]
//! retires the body by K10's path: its seat freed, its timers and run ended, its link ended and its node removed.
//! After a restart a Soul's body is found again by its `souls:body-of` link.
//!
//! **The directory's word** (W11b, #3511; [`crate::directory`]): [`Event::Directory`] hands the world the directory's
//! Souls file. At the next tick, after its births, each Soul it names that has a body here is brought in line with it
//! by an intent of its own: a retired Soul's [`LEAVE`], a Soul whose saved words differ from its body's a
//! [`DESCRIBE`]. They go the way any intent goes, under a key of their own ([`notice_key`]) so they never take a
//! sequence of the Soul's agent, and are answered on the event's reply. A retired Soul is never born again: its intent
//! is refused `soul-retired`. A Soul the file gives a look (#7561, paired with one) is born wearing it; a body already
//! born is never changed by it.
//!
//! **Sync by hash** (R5b, #3164): a frame with key 20 is R5's sync request (`replica::sync::wire`), not an intent.
//! The [`Door`] hands it to the sync thread (`crate::syncs`, C16 #3450), never to the clock thread: it answers from
//! its own sealed copy of the zone, which takes each tick's parts from the answers thread once they are on the disk,
//! so a client compares and descends over the place, which every actor is granted. An answer never shows a change
//! before the change is on the disk, never waits for a tick, and never delays one.
//!
//! **The world's tick** (K18, #3160). One loop per zone, run by K7's ticker at the clock's rate (one tick each
//! [`Config::tick`]; world time starts as real time in µs from the Unix epoch, rate one, and [`Config::rate`] may
//! apply another at a start, published on the zone root). Each tick, in the trunk's order
//! (T1: everything reads the state as of the tick's start, and what a tick writes is seen from the next):
//!
//! 0. the intents that arrived since the last tick are taken (the recorder's inputs, K12);
//! 1. due timers: acts whose deadline passed end `act.timed-out` (K9's due list); at a start's first tick, the
//!    mapping it applies, as its time effect and the zone root's fields (E7b, #3516); the world node's light, day and
//!    weather timers due before the next tick fire at their due times and write their entries (E6, #3369; a first
//!    start writes [`Config::sky`] when the node holds no settings); loose things' ends due fire likewise (F10b,
//!    [`crate::loose`]); a move's phase timers fire;
//! 2. skills step through the host, each one unit in K11's wrapper (K13a, T9b/T9c; a panic ends that skill only);
//! 3. the controller steps the bodies (B1), moves and seats included (B2, B3); each utterance a step started is
//!    written with its hearers (`sim::speech::heard`, B11, #3369); each body's motion is written on its node, world-caused,
//!    at each hand-off and every 200 ms while it moves ([`crate::bodies::Bodies::motion`], #3799);
//! 4. committed acts: the checks that came back are committed (I3, I4), then the checked edits (G1b, `sim::edit`;
//!    each counts as outstanding, so lockstep waits for it as for an act), and new moves start (I4b); what they made
//!    loose gets its end, and what they made kept loses it (F10b, [`crate::loose`]);
//! 5. the tick's input record, then its part, go to the log (K4, K12): the part carries the answers ([`ANSWERED`]),
//!    the bodies that moved ([`BODIES`]), the tick ([`TICK`]) and the zone's state hash after it ([`STATE`]);
//! 6. the frozen copy is published (K8);
//! 7. the answers thread waits for the tick's words to be on the disk, appends and syncs the records, then hands the
//!    synced tick to the view tier (R3) and sends the answers;
//! 8. the auditor checks a slice of the tree (K11), at most [`AUDIT_TIME`] of it; its faults are queued for the
//!    auditor's own printer thread, which writes them to stderr (#3422): a blocked stderr never holds the clock on an
//!    audit line, and a line the queue ([`AUDIT_LINES`]) has no room for is dropped, counted and said, never waited
//!    for. Passes, cut slices and lines are in `health.json`'s `audit`.
//!
//! A checkpoint is taken by K5's rule (amount of log), between ticks: sealed at the start of the tick it falls due,
//! and handed to its writer at the first tick's start that finds the log on the disk up to its record (#5739), so it
//! never holds a change the log lacks and the clock never waits for the log. A tree holding changes no checkpoint
//! has (a first start from the log, or the log after the newest checkpoint) is checkpointed in [`start`], before the
//! clock and its watchdog start, so each later checkpoint and each tick's state hash hash only what changed (K20).
//! **Lockstep** ([`Config::lockstep`]) runs the same loop on a clock the caller moves ([`Event::RunTo`]) and waits for
//! every check, and for the checkers' copy to stand at the live version, before a tick, so a run fed the same inputs
//! at the same ticks writes the same log: how K12's replay is checked on the real loop.
//!
//! **Measures** (O4, #2694, `crate::measures`): each act carries its stamps from the socket to its answer, each
//! tick times the loop's own phases above ([`measures::PHASES`]), and every queue its oldest item; the answers thread
//! adds the block to each answer frame as it leaves, after the tick's records are on the disk, so the logged answer
//! never holds it. `health.json` is written by its own thread. [`Config::measures`] off takes no stamps and adds no
//! block. Intents enter through a [`Door`], which stamps them as they are read.
//!
//! **Off the clock** (K18b, #3175). The clock runs no rule check, no route search and no reach check: the checkers
//! run the rules (I3), and the bodies' planner thread (`sim::planner`) writes the spot tables, plans a walk's legs,
//! finds each walker's line and measures each reach, from the bodies as a tick left them, for the next tick; the way
//! thread sweeps a lift's way to its destination and searches one that turns its load (0.135 R2,
//! [`engine::WayAsk`]), the lift answered when it comes back or refused `carry-way-late` at its deadline. A
//! lockstep tick waits for the planner's answers to the last one as it waits for every check, so a run fed the same
//! inputs repeats; a free-running one waits at most a tenth of a tick for each batch and reads a late one at a later
//! tick, so the clock never stops for the planner.
//!
//! Not here (K18's known limits): a walk or a sit in progress at a kill is not resumed (its intent is taken again
//! when sent again); one zone a process; a check off the clock that a free-running tick does not find back is not
//! one of the recorder's inputs, so a lockstep replay, which waits for every check, commits its act at an earlier tick
//! than the free run did, and commits an edit the free run refused `act.timed-out` for its late check. Neither the
//! tick a check was taken back at nor the bodies it read are recorded: what a replay promises, and where that ends,
//! is the "Replay" section of `docs/architecture/engine-contract.md` (the tests named `i8670_known_limit_` show both).
// worldd's real clock (`Real`): the one place the process reads time.
#![allow(clippy::disallowed_methods)]

mod support_facts;

use crate::acts::{self, Acts};
use crate::bodies::{self, Ask, Asked, Bodies, Cut, HeldFrom, Placed};
use crate::buildsafe;
use crate::checkers::{self, Act, Candidate, Rules, SpotAct};
use crate::directory::Directory;
use crate::engine::{self, Engine};
use crate::loose::Ends;
use crate::measures::{self, AUDIT, Measures, Stamps};
use crate::syncs::{self, ToSync};
use crate::views::Tier;
use crate::words;
use replica::apply::Replica;
use replica::bodies::Family;
use replica::edit::{self, Edit, Refused};
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Event as Named, Part, Refusal, Rest,
    TimerRec, TransferRec,
};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Hash, Id, Minter, Purpose, Scope, Version};
use replica::intents::{Answer, BULK_MOST, INTENT_MOST, Intent, Kind, Target};
use replica::kinds::sizes::{Build, Size};
use replica::pose::Pose;
use replica::pose::{Frame, Quat, Support, Vec3};
use replica::select::Answer as Answered;
use replica::select::Spot;
use replica::select::wire::SPOT;
use replica::selector::{FREE_SLOT, Selector};
use replica::sky::{self, Sky};
use replica::sync::Records;
use replica::time::{Line, Mapping, Micros, Tempo, TickRate, TimeEffect, Timeline};
use replica::views::Redactions;
use replica::world_model::Audience;
use sim::audit::{Auditor, Counted, Tally};
use sim::checkpoint::{self, Blobs, Checkpoints};
use sim::clock::{Clock as Pace, Heartbeat, Ticker};
use sim::commit::acts::{Deadlines, Receipts, Seen, Sequences, expired};
use sim::commit::spot::{self, Spot as Bound};
use sim::commit::{Checks, Outcome, mark_clock_thread};
use sim::daylight::{self, Daylight, Write as Fire};
use sim::edit::Planned;
use sim::edit::safety::{Known, Who};
use sim::frozen::Publisher;
use sim::life::{Birth, Life, Ring, Standing};
use sim::log::{Durable, Log, Storage};
use sim::recorder::{self, Input};
use sim::speech;
use sim::text::Store;
use sim::timers::{DueList, Timer};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

type R<T> = Result<T, Refusal>;

/// The entries of `samples` (#3799), numbered from `first`: per body, its leave and its arrive at its new parent when
/// its frame changed (the transfer named from the leave's own number, which a zone gives once), then its sample.
/// Envelopes use this tick's publication time; each Motion retains its actual, possibly earlier, sample time.
fn motion_effects(
    header: &replica::effects::Header,
    first: u64,
    published_at: Micros,
    samples: &[bodies::Sample],
) -> Vec<Effect> {
    let h = replica::ids::sha256(
        format!(
            "souls/worldd/motion/{}",
            replica::world_model::show(header.zone)
        )
        .as_bytes(),
    );
    let mut scope = [0u8; 16];
    scope.copy_from_slice(&h[..16]);
    let entry = |node: Id, s: &bodies::Sample, body: Body| Effect {
        envelope: Envelope {
            sequence: 0,
            at: published_at,
            cause: Cause::World,
            actor: Actor::World,
            audience: s.audience,
            node,
        },
        body,
        events: None,
        rest: Rest::new(),
    };
    let mut out = Vec::new();
    for s in samples {
        let node = s.handoff.node;
        if let Some(pose) = s.to
            && let Some(transfer) = Id::new(Scope(scope), first + out.len() as u64)
        {
            out.push(entry(
                node,
                s,
                Body::Transfer(TransferRec::Leave {
                    transfer,
                    node,
                    lineage: header.lineage,
                    zone: header.zone,
                    pose,
                }),
            ));
            out.push(entry(
                pose.frame.node,
                s,
                Body::Transfer(TransferRec::Arrive {
                    transfer,
                    carried: Vec::new(),
                }),
            ));
        }
        // A sample at rest (a stop, a seat taken, a still body set somewhere new) leaves the node still where it is: the
        // same frame and pose again as a reparent, so the tree holds it as a still node's place (its record's pose, R5)
        // and not as a motion that never ends.
        let mut changes = vec![ChangeRec {
            change: Change::Motion(s.handoff),
            rest: Rest::new(),
        }];
        if s.handoff.linear == Vec3::ZERO {
            changes.push(ChangeRec {
                change: Change::Reparent {
                    node,
                    from: s.handoff.pose.frame,
                    pose: s.handoff.pose,
                },
                rest: Rest::new(),
            });
        }
        out.push(entry(node, s, Body::Changes(changes)));
    }
    out
}

/// The events of a form run's start and its end (`sim::forms`): field 1 the run, 2 its body, and on the end 3 the
/// ending's name. The reservation's link type, from the body to the thing.
const RUN_STARTED: &str = "souls:form-started";
const RUN_ENDED: &str = "souls:form-ended";
const RUN_RESERVES: &str = "souls:reserves";

/// An intent's entries the world refused as `refusal`, split (0.133 F1b): the ends of runs that started in an earlier
/// part, and the rest. A run that starts in `group` is written nowhere, so its end stays with the rest. A carved end
/// that ended `done` names the refusal instead; one with no unlink (its run's own effect removed its thing, and that
/// removal is refused too) unlinks the reservation its body still holds on `tree`.
fn refused_ends(
    group: Vec<Effect>,
    refusal: &str,
    tree: &replica::tree::Tree,
) -> (Vec<Effect>, Vec<Effect>) {
    let run_of = |e: &Effect, event: &str| {
        e.events
            .iter()
            .flatten()
            .find(|v| v.name.as_str() == event)
            .and_then(|v| v.fields.get(&1).cloned())
    };
    let started: Vec<Value> = group
        .iter()
        .filter_map(|e| run_of(e, RUN_STARTED))
        .collect();
    let how = match refusal.contains(':') {
        true => refusal.to_owned(),
        false => format!("souls:{refusal}"),
    };
    let (mut ends, rest): (Vec<Effect>, Vec<Effect>) = group
        .into_iter()
        .partition(|e| run_of(e, RUN_ENDED).is_some_and(|r| !started.contains(&r)));
    for e in &mut ends {
        let unlinked = e
            .changes()
            .iter()
            .any(|c| matches!(c.change, Change::Unlink { .. }));
        let (Body::Changes(changes), Some(events)) = (&mut e.body, e.events.as_mut()) else {
            continue;
        };
        let Some(v) = events.iter_mut().find(|v| v.name.as_str() == RUN_ENDED) else {
            continue;
        };
        if v.fields.get(&3) == Some(&Value::Bytes(b"souls:done".to_vec())) {
            v.fields.insert(3, Value::Bytes(how.as_bytes().to_vec()));
        }
        let body = v
            .fields
            .get(&2)
            .and_then(|b| replica::effects::read_id(b).ok());
        // A body runs one form at a time, so it holds at most one reservation: the one its run's start wrote. The
        // thing owns the link, so the end is written at the thing, as an end that unlinks always is.
        let held = body.and_then(|body| {
            tree.links_at(body).iter().find_map(|l| {
                let (ty, at, ..) = tree.link(l.link)?;
                (ty.as_str() == RUN_RESERVES && at[0] == body).then_some((l.link, at[1]))
            })
        });
        if !unlinked && let Some((link, thing)) = held {
            v.changes.push(changes.len() as u64);
            changes.push(ChangeRec {
                change: Change::Unlink { link },
                rest: Rest::new(),
            });
            e.envelope.node = thing;
        }
    }
    (ends, rest)
}

/// Whether `e` is a form run's end.
fn ends_run(e: &Effect) -> bool {
    e.events
        .iter()
        .flatten()
        .any(|v| v.name.as_str() == RUN_ENDED)
}

fn recs_of(changes: Vec<Change>) -> Vec<ChangeRec> {
    changes
        .into_iter()
        .map(|change| ChangeRec {
            change,
            rest: Rest::new(),
        })
        .collect()
}

/// Makes the world's bodies on the thread that steps them (a skill is not sent between threads), each standing where
/// the log last had it (`Placed`, empty on a first start; [`Bodies::add_body_at`]).
pub type MakeBodies = Box<dyn FnOnce(&Placed) -> R<Bodies> + Send>;
pub type MakeBuiltBodies =
    Box<dyn FnOnce(&Placed, &BTreeMap<Id, replica::kinds::sizes::Build>) -> R<Bodies> + Send>;

/// Where an answer frame goes: the connection the intent came on.
pub type Reply = Sender<Vec<u8>>;

/// The field of a tick's part that lists the intents answered in it: `[{1: actor, 2: sequence, 3: intent id, 4:
/// answer frame, 5: intent}]`, 3 left out for an intent refused before it got an id, 5 for one whose intent holds
/// words.
pub const ANSWERED: u64 = 3;
/// The field of a tick's part that lists the bodies standing on a surface whose pose changed in the tick: `[[body,
/// pose], ...]` (K18): what a restart stands them at.
pub const BODIES: u64 = 4;
/// The field of a tick's part holding its tick number (K18): where a restart's ticker resumes.
pub const TICK: u64 = 5;
/// The field of a tick's part holding the zone's state hash after the tick (K18): [`state_hash`].
pub const STATE: u64 = 6;
/// The field of a tick's part listing accepted set-downs and explicit placements (#5911, #8290): `[[intent id, actor key, actor,
/// sequence], ...]`. A terminal row in [`ANSWERED`] retires one; a restart answers those left `act.interrupted`.
const PENDING_SETDOWNS: u64 = 7;
/// The field of a tick's part listing the acts taken since the last part and still open (#8311): `[[intent id, actor
/// key, sequence, expiry, digest], ...]`. Written only in a part written for its own sake, so it adds no record; anything an act
/// does is logged in a part, which lists the act first. A row in [`ANSWERED`] with its key and sequence retires one.
/// An act a restart finds still open was never answered: sent again, it is taken under the id it had ([`Reopened`]).
const OPENED: u64 = 8;

pub enum Event {
    /// An intent's bytes as they came off the gateway's socket: taken at the start of the next tick.
    Arrival {
        bytes: Vec<u8>,
        reply: Reply,
        /// Its stamps so far and its key in the arrivals queue (default when measures are off): see [`Door`].
        stamps: Stamps,
        key: u64,
    },
    /// An intent taken at the start of tick `tick` (lockstep: a script or a replay of the recorder's inputs).
    ArrivalAt {
        tick: i64,
        bytes: Vec<u8>,
        reply: Reply,
    },
    /// Lockstep: run every tick up to and including `tick`, then report the zone's state on `done`, once every tick
    /// run is on the disk and in the sync copy, as a receipt is (so a sync asked after it sees the run's changes).
    RunTo {
        tick: i64,
        done: Sender<Ran>,
    },
    Checked(Box<(Act, Checks)>),
    /// An edit checked off the clock thread on a frozen copy (G1b): to commit at the next tick with the Souls' bodies
    /// read from that copy (G1c), or its refusal.
    Edited(Box<(Id, Result<Checked, Refused>)>),
    Worn(Box<(WearRequest, R<sim::mover::Body>)>),
    /// A set-down checked off the clock thread by the edit checker's thread (E4's caller, #3604), with the walkers'
    /// maps prepared from its part when it changes what walkers go round, or its refusal.
    SetDown(Box<(Id, R<SetDownChecked>)>),
    /// A form's things made where its body stands, placed off the clock by the edit checker's thread (#6520), or its
    /// refusal: handed to the forms at the next tick (`Acts::made`).
    Made(Box<(acts::MakeKey, R<crate::setdown::CheckedMakes>)>),
    /// A form run's held entries (#7820) with the walkers' maps prepared from them off the clock (none when the world
    /// has no map to prepare from yet), or why not.
    Held(Box<(Id, R<Option<buildsafe::PreparedMaps>>)>),
    /// A crew's take or seating with the walkers' maps prepared from its part (0.135 A2), or its refusal.
    Part(Box<PartChecked>),
    /// A lift's way that turns its load, searched off the clock by the way thread (0.135 R2), or its refusal.
    Way(Box<(engine::WayAsk, engine::Way)>),
    /// The way thread ended, however it ended: the ways it held never come back (0.135 R2).
    WaysGone,
    /// The edit checker's thread ended, however it ended: the jobs it held never come back (#8788).
    EditsGone,
    /// An undo or a redo checked off the clock thread (G4 served, #3694), or its refusal.
    Undone(Box<(Id, Result<crate::undo::Checked, Refused>)>),
    /// #7688: judging the place classes again after an edit failed on the checker's thread: counted as a fault.
    PlaceClassesFailed(String),
    /// #7681: the things an edit's place classes judged again changed for: whether no class can now take any place of
    /// each. The clock makes their no-reach listing again from it (`Acts::places_again`), judging nothing itself.
    /// One for each job sent, empty when nothing changed, so lockstep can wait for it (#8788).
    PlacesNoneTake(Vec<(Id, bool)>),
    /// The directory's Souls file as it now reads, and where the answers to the intents it causes go (W11b).
    Directory(Box<(Directory, Reply)>),
    /// A gateway connection that is told each Soul's wind-down word (#3784): now, all of them, then each change.
    States(Reply),
    /// #5378: a gateway connection's word of whose clients are connected ([`crate::away::PRESENCE`]): the connection,
    /// each Soul and whether it is here, and whether the word is whole.
    Presence(u64, Vec<(Id, bool)>, bool),
    /// #5378: a gateway connection that told presence ended.
    PresenceEnded(u64),
    /// #5378: a recorded presence word (`sim::recorder::Input::Presence`) taken at this tick, as a replay feeds the
    /// recorder's inputs back.
    InputAt {
        tick: i64,
        input: Input,
    },
    /// Holds the clock thread for this long: the stuck-thread run (O4 A4).
    Stall(Duration),
    /// Holds the clock thread from when it says so on `held` until `release` is sent to or dropped: a stuck thread for
    /// exactly as long as a test needs one, whatever the machine's speed (O4 A4, #7594).
    Hold {
        held: Sender<()>,
        release: Receiver<()>,
    },
    Stop,
}

/// Where intents enter the world: stamps each as it is read, when measures are on (O4).
#[derive(Clone)]
pub struct Door {
    pub events: Sender<Event>,
    pub measures: Option<Arc<Measures>>,
    syncs: Sender<ToSync>,
    /// The gateway's connections: an ended one's answers go to the next ([`crate::handover`]).
    pub handover: Arc<crate::handover::Handover>,
    /// A served test's clock (#6999): the intents handed to the clock thread so far, counted once each is queued.
    pub counted: Option<Arc<std::sync::atomic::AtomicU64>>,
}

impl Door {
    /// Hands an intent's bytes to the clock thread, and a sync request's to the sync thread (C16); false once the
    /// world has stopped.
    pub fn arrive(&self, bytes: Vec<u8>, reply: Reply) -> bool {
        if let Some(ask) = syncs::ask_of(&bytes) {
            return self.syncs.send(ToSync::Ask(ask, reply)).is_ok();
        }
        let (stamps, key) = self
            .measures
            .as_ref()
            .map_or((Stamps::default(), 0), |m| m.arrive());
        let sent = self
            .events
            .send(Event::Arrival {
                bytes,
                reply,
                stamps,
                key,
            })
            .is_ok();
        if let Some(n) = &self.counted {
            n.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
        sent
    }
}

/// The most the auditor's slice takes of a tick (K21, #3422): it stops there and carries on next tick.
pub const AUDIT_TIME: Duration = Duration::from_millis(2);
/// The fault lines the auditor's printer queues (#3422): a line the queue has no room for is dropped and counted.
pub const AUDIT_LINES: usize = 1024;

/// How long a lockstep tick waits for the checkers' copy to stand at the live version: only a bound on a publisher
/// that refused a part; a loaded machine catches up well within it.
const PUBLISHED_WAIT: Duration = Duration::from_secs(60);
/// How long the edit checker waits for an edit before it builds its town again, when an edit has committed since.
const EDIT_IDLE: Duration = Duration::from_millis(100);

/// Where a lockstep run stands after [`Event::RunTo`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ran {
    pub tick: i64,
    pub state: [u8; 32],
    /// Faults the auditor named so far, and units ended by a panic.
    pub faults: u64,
    pub panicked: u64,
    /// The bodies in a seat: (body, the seat's thing), in body order.
    pub seated: Vec<(Id, Id)>,
    /// Route searches the bodies' planner ran, off the clock (K18b).
    pub searched: u64,
    /// What the engine keeps for lifts' ways (0.135 R2): lifts waiting for one, and ways back not yet read.
    pub ways_kept: (usize, usize),
    /// Nothing in hand, so the world may sleep (`Clock::still`, O2).
    pub still: bool,
    /// Lockstep: every answer frame the answers thread sent since the last report, in the order sent (#6999: a
    /// served test's clock reads which intents its ticks answered).
    pub answered: Vec<Vec<u8>>,
}

/// How a start found the world (K18c, #3176): from the newest checkpoint and the log after it, or the whole log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Restart {
    /// The log record the checkpoint holds up to, when one was restored.
    pub checkpoint: Option<u64>,
    /// Log records read back (the input records included) and the parts of them applied to the tree.
    pub read: u64,
    pub applied: u64,
    /// #5911: pending set-down rows the restart could not trust, each set aside by name (`setdown-answer`) while the
    /// world starts: a local fault is contained, never a world that cannot start.
    pub set_aside: Vec<String>,
}

/// #5911: a pending set-down row a restart cannot trust is named and set aside; the world starts.
fn set_aside(restart: &mut Restart, r: R<()>) {
    if let Err(e) = r {
        eprintln!("worldd: {}: {}; that row is set aside", e.name, e.detail);
        restart.set_aside.push(e.detail);
    }
}

/// Each row of a pending set-down list, read alone: a bad row is set aside, the others kept.
fn read_each_setdown(restart: &mut Restart, value: &Value) -> Vec<SetDownAnswer> {
    let Value::Array(rows) = value else {
        set_aside(
            restart,
            Err(setdown_answer_error("pending identities are not a list")),
        );
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| match SetDownAnswer::read(row) {
            Ok(c) => Some(c),
            Err(e) => {
                set_aside(restart, Err(e));
                None
            }
        })
        .collect()
}

/// One actor's kept answers in a carry: its bytes, its last sequence, and its kept (sequence, answer frame) pairs.
type Kept = (Vec<u8>, u64, Vec<(u64, Vec<u8>)>);

/// #8311: an act taken and not yet answered, by its identity: its intent id, its actor's key and sequence, its
/// expiry and the digest of its bytes as they arrived (as [`acts::intent`]'s). A world stopped while it is open forgets the act, never its id: the log's entries name that id as their
/// cause, and what the act did is known by it (a form's effects are kept by intent, `sim::forms`). Sent again after the
/// restart, the act is taken under the same id, so what it did is not done again and it is answered as it would have
/// been. Never a payload to replay: the act is the one sent again, its bytes the same; another request under the same
/// key and sequence is refused `intent-key-reused`, as a form's is.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Reopened {
    id: Id,
    key: Vec<u8>,
    sequence: u64,
    expiry: Micros,
    digest: [u8; 32],
}

impl Reopened {
    fn to_value(&self) -> Value {
        Value::Array(vec![
            self.id.to_value(),
            Value::Bytes(self.key.clone()),
            Value::Uint(self.sequence),
            Value::Uint(u64::try_from(self.expiry).unwrap_or(0)),
            Value::Bytes(self.digest.to_vec()),
        ])
    }

    fn read(value: &Value) -> R<Self> {
        let bad = || Refusal {
            name: "opened-act",
            detail: "expected [intent id, actor key, sequence, expiry, digest]".into(),
        };
        let Value::Array(row) = value else {
            return Err(bad());
        };
        let [
            id,
            Value::Bytes(key),
            Value::Uint(sequence),
            Value::Uint(expiry),
            Value::Bytes(digest),
        ] = row.as_slice()
        else {
            return Err(bad());
        };
        Ok(Reopened {
            id: replica::effects::read_id(id).map_err(|_| bad())?,
            key: key.clone(),
            sequence: *sequence,
            expiry: Micros::try_from(*expiry).map_err(|_| bad())?,
            digest: digest.as_slice().try_into().map_err(|_| bad())?,
        })
    }
}

/// Each row of a list of open acts, read alone: a bad row is set aside, the others kept.
fn read_each_opened(restart: &mut Restart, value: &Value) -> Vec<Reopened> {
    let Value::Array(rows) = value else {
        set_aside(
            restart,
            Err(Refusal {
                name: "opened-act",
                detail: "open acts are not a list".into(),
            }),
        );
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| match Reopened::read(row) {
            Ok(r) => Some(r),
            Err(e) => {
                set_aside(restart, Err(e));
                None
            }
        })
        .collect()
}

/// Only the identity of an accepted request, never a payload to replay or a physical outcome.
#[derive(Clone, Debug, PartialEq, Eq)]
struct SetDownAnswer {
    id: Id,
    key: Vec<u8>,
    actor: Actor,
    sequence: u64,
}

fn setdown_answer_error(detail: &str) -> Refusal {
    Refusal {
        name: "setdown-answer",
        detail: detail.into(),
    }
}

impl SetDownAnswer {
    fn actor_value(&self) -> Value {
        let (kind, id) = match self.actor {
            Actor::Soul(id) => (1, id),
            Actor::Creator(id) => (2, id),
            Actor::World => return Value::Map(BTreeMap::from([(1, Value::Uint(3))])),
        };
        Value::Map(BTreeMap::from([(1, Value::Uint(kind)), (2, id.to_value())]))
    }

    fn to_value(&self) -> Value {
        Value::Array(vec![
            self.id.to_value(),
            Value::Bytes(self.key.clone()),
            self.actor_value(),
            Value::Uint(self.sequence),
        ])
    }

    fn read(value: &Value) -> R<Self> {
        let bad = || {
            setdown_answer_error(
                "expected [intent id, authenticated actor key, actor, user sequence]",
            )
        };
        let Value::Array(row) = value else {
            return Err(bad());
        };
        let [
            id,
            Value::Bytes(key),
            Value::Map(actor),
            Value::Uint(sequence),
        ] = row.as_slice()
        else {
            return Err(bad());
        };
        let id = replica::effects::read_id(id).map_err(|_| bad())?;
        if id.counter() == 0 || actor.len() != 2 {
            return Err(bad());
        }
        let who = actor
            .get(&2)
            .and_then(|v| replica::effects::read_id(v).ok())
            .ok_or_else(bad)?;
        let actor = match actor.get(&1) {
            Some(Value::Uint(1)) => Actor::Soul(who),
            Some(Value::Uint(2)) => Actor::Creator(who),
            _ => return Err(bad()),
        };
        let mut context = Self {
            id,
            key: Vec::new(),
            actor,
            sequence: *sequence,
        };
        // This is the same canonical field-1 encoding used by actor_key at intake, including creators.
        if encode(&context.actor_value()).ok().as_deref() != Some(key.as_slice()) {
            return Err(setdown_answer_error(
                "the authenticated request key does not match its actor",
            ));
        }
        context.key = key.clone();
        Ok(context)
    }
}

fn add_setdown_answer(
    pending: &mut BTreeMap<Id, SetDownAnswer>,
    context: SetDownAnswer,
    lineage: Scope,
    next_intent: u64,
) -> R<()> {
    if context.id.scope() != lineage || context.id.counter() >= next_intent {
        return Err(setdown_answer_error(
            "the pending intent is not reserved in this world's lineage",
        ));
    }
    if pending.contains_key(&context.id)
        || pending
            .values()
            .any(|p| p.key == context.key && p.sequence == context.sequence)
    {
        return Err(setdown_answer_error(
            "conflicting accepted intent or authenticated user sequence",
        ));
    }
    pending.insert(context.id, context);
    Ok(())
}

fn retire_setdown_answer(
    pending: &mut BTreeMap<Id, SetDownAnswer>,
    row: &BTreeMap<u64, Value>,
) -> R<()> {
    let id = row.get(&3).and_then(|v| replica::effects::read_id(v).ok());
    let identified = id.and_then(|id| pending.get(&id)).or_else(|| {
        pending.values().find(|p| {
            row.get(&1) == Some(&Value::Bytes(p.key.clone()))
                && row.get(&2) == Some(&Value::Uint(p.sequence))
        })
    });
    let Some(context) = identified else {
        return Ok(());
    };
    if id != Some(context.id)
        || row.get(&1) != Some(&Value::Bytes(context.key.clone()))
        || row.get(&2) != Some(&Value::Uint(context.sequence))
    {
        return Err(setdown_answer_error(
            "a terminal row conflicts with its accepted request identity",
        ));
    }
    let frame = match row.get(&4) {
        Some(Value::Bytes(bytes)) => {
            decode(bytes)
                .map_err(|_| setdown_answer_error("unreadable terminal answer"))?
                .value
        }
        _ => return Err(setdown_answer_error("missing terminal answer")),
    };
    let Value::Map(frame) = frame else {
        return Err(setdown_answer_error("terminal frame is not a map"));
    };
    let Some(Value::Map(answer)) = frame.get(&2) else {
        return Err(setdown_answer_error("missing terminal answer record"));
    };
    if answer.get(&1) != Some(&context.actor_value())
        || answer.get(&2) != Some(&Value::Uint(context.sequence))
        || !matches!(answer.get(&3), Some(Value::Uint(1 | 2)))
    {
        return Err(setdown_answer_error(
            "terminal answer actor or sequence conflicts with acceptance",
        ));
    }
    match answer.get(&3) {
        Some(Value::Uint(1)) if answer.get(&4) == Some(&context.id.to_value()) => {}
        Some(Value::Uint(2)) if matches!(answer.get(&4), Some(Value::Text(_))) => {}
        _ => {
            return Err(setdown_answer_error(
                "terminal outcome conflicts with its accepted intent",
            ));
        }
    }
    let id = context.id;
    pending.remove(&id);
    Ok(())
}

/// What a restart needs besides the tree, kept in a checkpoint's seed (K5 keeps the seed opaque; K18c, #3176):
/// `{1: [[actor, last sequence, [[sequence, answer frame], ...]], ...], 2: next intent counter, 3: [body row, ...]
/// (`crate::bodies::row`), 4: the tick, 5: the active order starts, 6: the wind-down's state, one record of the rule
/// per body (S6), 7: when the wind-down began counting, 8: whose clients are away (#5378), 9: pending set-down answer
/// identities (#5911)}`. Without it a restart from
/// a checkpoint would forget the answers kept for repeats, the bodies that had not moved since, how long each body's
/// agent had been silent, and since when each Soul's client has been away.
#[derive(Debug, Default)]
struct Carry {
    sequences: Vec<Kept>,
    next_intent: u64,
    placed: Placed,
    /// #7265: the place each body moving over moves from, written as its row's fourth item.
    held: HeldFrom,
    tick: i64,
    orders: Vec<Value>,
    /// The wind-down's state: what [`skills::wind_down::WindDown::resume`] reads before the log's records after it.
    wind: Vec<Value>,
    /// When the wind-down began counting the bodies no record names: the world's first start (S6).
    wind_since: Option<i64>,
    /// #5378: whose clients are away (`crate::away::Away::to_value`), field 8.
    away: Option<Value>,
    /// Accepted set-down identities that have no terminal answer in this checkpoint's prefix, field 9.
    pending_setdowns: Vec<SetDownAnswer>,
    /// Field 9's rows that did not read, set aside by name at the restart ([`set_aside`]).
    pending_unread: Vec<Refusal>,
    /// #8311: the acts taken and not answered, field 10: each taken under its id again when sent again after a restart.
    opened: Vec<Reopened>,
}

impl Carry {
    fn of(
        sequences: &Sequences,
        next_intent: u64,
        placed: Placed,
        tick: i64,
        orders: &[Effect],
        wind: &[Effect],
    ) -> Carry {
        Carry {
            sequences: sequences
                .kept()
                .map(|(a, last, kept)| (a.to_vec(), last, kept.cloned().collect()))
                .collect(),
            next_intent,
            placed,
            held: HeldFrom::new(),
            tick,
            orders: orders.iter().map(Effect::to_value).collect(),
            wind: wind.iter().map(Effect::to_value).collect(),
            wind_since: None,
            away: None,
            pending_setdowns: Vec::new(),
            pending_unread: Vec::new(),
            opened: Vec::new(),
        }
    }

    fn to_bytes(&self) -> Vec<u8> {
        let sequences = self
            .sequences
            .iter()
            .map(|(a, last, kept)| {
                Value::Array(vec![
                    Value::Bytes(a.clone()),
                    Value::Uint(*last),
                    Value::Array(
                        kept.iter()
                            .map(|(s, f)| {
                                Value::Array(vec![Value::Uint(*s), Value::Bytes(f.clone())])
                            })
                            .collect(),
                    ),
                ])
            })
            .collect();
        let mut m = BTreeMap::from([
            (1, Value::Array(sequences)),
            (2, Value::Uint(self.next_intent)),
            (
                3,
                Value::Array(
                    self.placed
                        .iter()
                        .map(|(id, (p, s))| {
                            bodies::row_from(*id, p, *s, self.held.get(id).copied())
                        })
                        .collect(),
                ),
            ),
        ]);
        if let Ok(t) = u64::try_from(self.tick) {
            m.insert(4, Value::Uint(t));
        }
        if !self.orders.is_empty() {
            m.insert(5, Value::Array(self.orders.clone()));
        }
        if !self.wind.is_empty() {
            m.insert(6, Value::Array(self.wind.clone()));
        }
        if let Some(t) = self.wind_since.and_then(|t| u64::try_from(t).ok()) {
            m.insert(7, Value::Uint(t));
        }
        if let Some(a) = &self.away {
            m.insert(8, a.clone());
        }
        if !self.pending_setdowns.is_empty() {
            m.insert(
                9,
                Value::Array(
                    self.pending_setdowns
                        .iter()
                        .map(SetDownAnswer::to_value)
                        .collect(),
                ),
            );
        }
        if !self.opened.is_empty() {
            m.insert(
                10,
                Value::Array(self.opened.iter().map(Reopened::to_value).collect()),
            );
        }
        encode(&Value::Map(m)).unwrap_or_default()
    }

    /// The carry a checkpoint's seed holds. A seed that is not a map is no carry (`None`): an empty one (a checkpoint
    /// from before K18c) or a fork's random seed (`sim::checkpoint::fork`). A carry is read whole or refused
    /// (`checkpoint-carry`): a key this build does not read, a field of another type, or a row in a shape it does not
    /// read is never dropped. A build put back after a newer one would otherwise restart the world from part of what
    /// the newer one kept, and checkpoint it again without the rest (#5211: Eden's terrain went that way). Fields 4
    /// to 10 may be absent, as in a carry from before each was added. A body's row in a known shape whose id or pose
    /// its own reader refuses is passed over, as before: the body is still in the tree.
    fn read(seed: &[u8]) -> R<Option<Carry>> {
        fn bad(what: String) -> Refusal {
            Refusal {
                name: "checkpoint-carry",
                detail: what,
            }
        }
        fn rows(m: &BTreeMap<u64, Value>, k: u64) -> R<&[Value]> {
            match m.get(&k) {
                None => Ok(&[]),
                Some(Value::Array(rows)) => Ok(rows),
                Some(_) => Err(bad(format!("the carry's field {k} is not a list"))),
            }
        }
        fn uint(m: &BTreeMap<u64, Value>, k: u64) -> R<Option<u64>> {
            match m.get(&k) {
                None => Ok(None),
                Some(Value::Uint(n)) => Ok(Some(*n)),
                Some(_) => Err(bad(format!(
                    "the carry's field {k} is not an unsigned integer"
                ))),
            }
        }
        let Ok(Value::Map(m)) = decode(seed).map(|d| d.value) else {
            return Ok(None);
        };
        if let Some(k) = m.keys().find(|k| !(1..=10).contains(*k)) {
            return Err(bad(format!(
                "the carry holds key {k}, which this build does not read"
            )));
        }
        let mut c = Carry {
            tick: -1,
            ..Carry::default()
        };
        for r in rows(&m, 1)? {
            let shape =
                || bad("a kept answers row is not [actor, last, [[sequence, frame], ...]]".into());
            let Value::Array(r) = r else {
                return Err(shape());
            };
            let [Value::Bytes(a), Value::Uint(last), Value::Array(kept)] = r.as_slice() else {
                return Err(shape());
            };
            let kept = kept
                .iter()
                .map(|k| match k {
                    Value::Array(p) => match p.as_slice() {
                        [Value::Uint(s), Value::Bytes(f)] => Ok((*s, f.clone())),
                        _ => Err(shape()),
                    },
                    _ => Err(shape()),
                })
                .collect::<R<Vec<_>>>()?;
            c.sequences.push((a.clone(), *last, kept));
        }
        c.next_intent = uint(&m, 2)?.unwrap_or(0);
        for r in rows(&m, 3)? {
            // `bodies::row`: `[body, pose]`, or `[body, pose, stance]` with a stance this build knows, or
            // `bodies::row_from`'s `[body, pose, stance, from]`.
            let known = match r {
                Value::Array(p) => {
                    p.len() == 2
                        || (p.len() == 3 && matches!(p[2], Value::Uint(1..=3)))
                        || (p.len() == 4
                            && matches!(p[2], Value::Uint(1..=3))
                            && matches!(p[3], Value::Uint(_)))
                }
                _ => false,
            };
            if !known {
                return Err(bad(
                    "a body's row is not [body, pose] or [body, pose, stance 1 to 3]".into(),
                ));
            }
            if let Some((id, pose, stance)) = bodies::read_row(r) {
                c.placed.insert(id, (pose, stance));
                if let Some(k) = bodies::read_from(r) {
                    c.held.insert(id, k);
                }
            }
        }
        if let Some(t) = uint(&m, 4)? {
            c.tick = i64::try_from(t).unwrap_or(i64::MAX);
        }
        c.orders = rows(&m, 5)?.to_vec();
        c.wind = rows(&m, 6)?.to_vec();
        c.wind_since = uint(&m, 7)?.and_then(|t| i64::try_from(t).ok());
        c.away = match m.get(&8) {
            None => None,
            Some(a @ Value::Map(_)) => Some(a.clone()),
            Some(_) => return Err(bad("the carry's field 8 is not a map".into())),
        };
        for row in rows(&m, 9)? {
            match SetDownAnswer::read(row) {
                Ok(context) => c.pending_setdowns.push(context),
                Err(e) => c.pending_unread.push(e),
            }
        }
        for row in rows(&m, 10)? {
            match Reopened::read(row) {
                Ok(r) => c.opened.push(r),
                Err(e) => c.pending_unread.push(e),
            }
        }
        Ok(Some(c))
    }
}

/// The newest checkpoint in `dir` that this build reads whole: its records ([`checkpoint::restore`]) and its carry
/// ([`Carry::read`]). One whose carry is refused is passed over for the one before, like one whose record is. Every
/// reader of a served world's checkpoints takes them through here, so each starts from the same one.
pub fn restore(dir: &std::path::Path) -> R<Option<checkpoint::Restored>> {
    checkpoint::restore_checked(dir, &|seed| Carry::read(seed).map(|_| ()))
}

/// The wind-down's records and the Souls' acts reduced to what its resume reads (S6): each body's last record of the
/// rule and each Soul's last act, in their order. [`skills::wind_down::WindDown::resume`] takes a body's state from its
/// last record and lets a later act of its Soul own it, so a record or an act before those changes nothing.
fn wind_carry(effects: &[Effect]) -> Vec<Effect> {
    let mut last: BTreeMap<(u8, Id), usize> = BTreeMap::new();
    for (i, e) in effects.iter().enumerate() {
        if let Some((body, _)) = skills::wind_down::read(e) {
            last.insert((0, body), i);
        } else if let Actor::Soul(soul) = e.envelope.actor {
            last.insert((1, soul), i);
        }
    }
    let mut kept: Vec<usize> = last.into_values().collect();
    kept.sort_unstable();
    kept.into_iter().map(|i| effects[i].clone()).collect()
}

/// Effects carried as values, read back as a part of `header`'s.
fn carried_effects(header: &replica::effects::Header, values: Vec<Value>) -> R<Vec<Effect>> {
    let v = Value::Map(BTreeMap::from([
        (1, Value::Bytes(header.hash().to_bytes())),
        (2, Value::Array(values)),
    ]));
    let bytes = encode(&v).map_err(|e| Refusal {
        name: "encoding",
        detail: e.to_string(),
    })?;
    Ok(Part::read(&bytes)?.effects)
}

/// Keep only active order starts in original arrival order, including across checkpoint/tail overlap.
fn remember_orders(active: &mut Vec<Effect>, effects: &[Effect]) {
    for e in effects {
        for ev in e.events.iter().flatten() {
            let Some(id) = ev.fields.get(&1) else {
                continue;
            };
            if ev.name.as_str() == "souls:order-ended" {
                active.retain(|e| {
                    !e.events
                        .iter()
                        .flatten()
                        .any(|ev| ev.fields.get(&1) == Some(id))
                });
            } else if ev.name.as_str() == "souls:order"
                && !active.iter().any(|e| {
                    e.events
                        .iter()
                        .flatten()
                        .any(|ev| ev.fields.get(&1) == Some(id))
                })
            {
                active.push(e.clone());
            }
        }
    }
}

/// Entries by their plain kind name, as a start reads them.
pub type Entries = Vec<(String, replica::rules::json::Value)>;

pub struct Config {
    /// Debug-only observation of the live map after a form's atomic effect/map commit (#7820).
    #[cfg(any(test, debug_assertions))]
    form_committed: Option<FormCommitHook>,
    /// A debug build's test rendezvous after a part's maps are checked (#7760, [`Config::test_part_checked`]).
    #[cfg(any(test, debug_assertions))]
    part_checked: Option<PartCheckHook>,
    /// A debug build's test rendezvous before the place classes judged again are answered (#8788,
    /// [`Config::test_places_judged`]).
    #[cfg(any(test, debug_assertions))]
    places_judged: Option<PlacesJudgedHook>,
    pub lineage: Scope,
    pub epoch: u64,
    /// The tick's length (K7: the loop runs at this rate).
    pub tick: Duration,
    /// The longest an act stays open, from its arrival, when its expiry is later.
    /// A release's rehearsal waits this long for the last fed intents (`supervisor::deploy::ACT_WITHIN`).
    pub deadline: Micros,
    pub checkers: usize,
    /// `<actor hex> <sequence>` appended for each fresh intent, in the order taken (I1's restart bench); ` reflex`
    /// follows when the Soul's client sent it on its own (#3764).
    pub arrivals: Option<File>,
    /// Makes the world's bodies, on the clock thread, for move intents (I4b, #3156); without them a move is refused
    /// `intent.not-a-form-on-a-node`.
    pub bodies: Option<MakeBodies>,
    pub built_bodies: Option<MakeBuiltBodies>,
    /// The clock that paces the loop; `None` is the machine's ([`Real`]). Ignored in lockstep.
    pub clock: Option<Box<dyn Pace + Send>>,
    /// Lockstep: ticks run only when asked ([`Event::RunTo`]), each after every check is back (K18).
    pub lockstep: bool,
    /// K5's checkpoints: their folder and the log bytes between two.
    pub checkpoints: Option<(PathBuf, u64)>,
    /// The newest checkpoint of that folder, already read (S5: a serve reads it once while it builds the world's facts,
    /// #5513); none: [`start`] reads it itself.
    pub restoring: Option<Option<checkpoint::Restored>>,
    /// Starts the view tier (R3) on the log, which each synced tick is handed to.
    pub views: bool,
    /// Nodes the auditor checks a tick (K11).
    pub audit: usize,
    /// The auditor's lines queued for its printer at most ([`AUDIT_LINES`]; a test shortens it to see lines dropped).
    pub audit_lines: usize,
    /// #5378: how long a Soul's client is away before it is gone ([`crate::away::GONE_AFTER`]; a test world shortens
    /// it).
    pub gone_after: Micros,
    /// `<version> <place hash hex>` appended after each tick that changed the world, the tree sealed for it (R5b's
    /// relay test checks a client's copy against it).
    pub roots: Option<File>,
    /// Stamps, the answers' block, tick phases and queue ages (O4). Off takes no stamps and adds no block.
    pub measures: bool,
    /// Where `health.json` is written every two seconds, when measures are on.
    pub health: Option<PathBuf>,
    /// The world's one creator and the kinds it pins, for edit intents (G1b, #3362); without them every edit is
    /// refused `edit.not-the-creator`.
    pub edits: Option<edit::World>,
    /// The world's one creator as its directory record names it (G1e, #3532), read again on a change: in place of
    /// `edits`'s creator, and while it names none every edit is refused `edit.not-the-creator`.
    pub creator: Option<Arc<buildsafe::Creator>>,
    /// The day, night and weather (E6) a start writes on the world node when it holds none; a world node that holds
    /// its settings keeps them. `None`: a world without settings has no sky.
    pub sky: Option<daylight::Config>,
    /// `sky`'s calendar is a stand-in (#8253): the world's zone could not be read or resolved, so it is written only on
    /// a node that holds none, and a stored calendar is kept (`daylight::settle`'s `replace`, false).
    pub sky_stand_in: bool,
    /// The kinds the release added to the world's entries since its header was made (#4954, `serve::added_kinds`), by
    /// pin: written at this start's first tick as definitions in the world's history ([`Clock::put_kinds`]), so things
    /// and activities of them are made and every copy applies them.
    pub define: Definitions,
    /// #7309: where the start wrote the activities it serves (`activities.json`) and the entries it served them from,
    /// so the clock writes them again when a creator defines one.
    pub served_activities: Option<(PathBuf, Vec<(String, replica::rules::json::Value)>)>,
    /// The view subscriptions' tier (#3292), handed each tick's part once it is on the disk.
    pub served: Option<crate::views::served::Feed>,
    /// K16's text store, where an intent's words are kept (V1b); a store in memory when none is given.
    pub text: Option<Arc<Store>>,
    /// Immutable imported public name bytes, attached only to delivered public record references off the clock.
    pub public_names: Arc<crate::views::names::PublicNames>,
    /// The world's stock (#4837, [`crate::stock`]): its stocked containers, which a take from one reads, and its
    /// libraries' words by reference, served beside the records that hold them as public words are.
    pub stocks: Arc<sim::forms::Stocks>,
    /// The forms of the world's things whose walk point no body reaches (#7365, [`crate::no_reach`]), which an act
    /// reads as its clients do.
    pub no_reach: Arc<crate::no_reach::NoReach>,
    /// Which body classes cannot take each place (#7671, [`crate::place_classes`]), as served: judged again where a
    /// god's edit touches it, and its file written again (#7688).
    pub place_classes: Option<crate::place_classes::Served>,
    pub library_words: Arc<BTreeMap<Id, Vec<u8>>>,
    /// The closed kinds of the world's entries: what one holds stays out of other Souls' sync answers (#3915).
    pub closed: crate::closed::Closed,
    /// Called once at start with the log's durable mark; what it gives is handed each part record as it is appended
    /// (its number and bytes): a view tier's `offer`, so a stream writer follows the world (V1b).
    pub follow: Option<Follow>,
    /// Each log record once it is on the disk, input records included, in order (C1, #3365): `worldd serve`'s own
    /// view tier and shipper read them here, off the clock thread.
    pub synced: Option<Sender<Synced>>,
    /// #6893: the world time (µs) every record before which has been sent on `synced`: raised by the answers thread
    /// after it sends a batch's records, and, once no tick waits for the disk, to the clock's newest tick. A reader of
    /// `synced` that has taken everything sent before it read this knows the world got that far, records or none.
    pub synced_to: Option<Arc<std::sync::atomic::AtomicI64>>,
    /// The clock's rate, world µs per real µs as `(num, den)` (E7b, #3516). With one, the mapping in force is
    /// published on the zone root ([`replica::time::F_CLOCK_WORLD`]) with its time effect, at the first tick of each
    /// start that applies a mapping: a first start's (world time is real time), or a new one when the rate differs
    /// from the last logged, continuous with it. `None`: world time is real time and nothing is published.
    pub rate: Option<(i64, i64)>,
    /// How long a free-running tick waits for each of the bodies' planner batches (K18b); `None` is a tenth of a tick.
    pub planner_wait: Option<Duration>,
    /// A replay's planner batches (K18b): the recorder's `Planned` inputs, body time µs and batches taken there.
    pub planned: BTreeMap<u64, u64>,
    /// A replay's late ticks (#8614): the recorder's `Late` inputs, each tick and the world time µs the acts it took
    /// had their open time counted from.
    pub late: BTreeMap<u64, u64>,
    /// The most bytes of waiting ticks one batch takes to the disk ([`BATCH_BYTES`]; a test sets fewer).
    pub batch_bytes: u64,
    /// The world's rules and its activity kinds, for the engine's own acts (C2: activities, offers, carrying);
    /// without them those acts are refused `engine-acts-off`.
    pub engine: Option<(replica::tree::Rules, Vec<replica::activity::ActivityKind>)>,
    /// Joins and leaves (C3, #3367): a Soul's first intent births its body here; none, the Souls' bodies are the
    /// ones [`Config::bodies`] makes.
    pub join: Option<Join>,
    /// The world's entry as its town took it, on dry ground (`Town::entry`): the main ground is the part that holds it.
    /// A creator's arrival place is judged from it when the set is made (#5006); none, never judged cut off.
    pub main_entry: Option<(Id, Vec3)>,
    /// Existing B15 recorded body catalogue and birth choices.
    pub wear: Option<Wearing>,
    /// The code hatches' modules the world ships (`<world>/hatches/*.wasm`, #3713): its forms' hatches run in them.
    pub hatches: Vec<Vec<u8>>,
    /// Called once, on the answers thread, with the reason when it ends because the log or the text store failed
    /// (nothing more can be answered): `worldd serve` ends the process with [`EXIT_DISK_FAILED`] there, so its
    /// supervisor restarts the world from its log rather than leave it ticking with no answers (#4134).
    pub halted: Option<Box<dyn FnOnce(String) + Send>>,
    /// The clock the sync thread paces its seals by ([`crate::SEAL_EVERY`]); `None` is the machine's. A test sets one.
    pub seal_clock: Option<crate::SealClock>,
}

/// The exit code of a world process whose log or text store failed ([`Config::halted`]).
pub const EXIT_DISK_FAILED: i32 = 87;

/// A world process's [`Config::halted`]: says `disk-failed` and the reason, then ends the process with
/// [`EXIT_DISK_FAILED`], so its supervisor starts the world again from its log. The line never holds up the exit
/// (#5634, [`crate::said`]).
pub fn exit_on_halt() -> Box<dyn FnOnce(String) + Send> {
    Box::new(|why| {
        crate::said::exit(
            EXIT_DISK_FAILED,
            vec![(crate::said::To::Err, format!("worldd: disk-failed: {why}"))],
        )
    })
}

#[derive(Clone)]
pub struct Wearing {
    pub catalogue: skills::wear::Catalogue,
    pub born: BTreeMap<Id, [u8; 32]>,
    /// A look each of these Souls' bodies is born wearing on the default body (`skills::wear::LOOK`): births.json's.
    /// A Soul paired with a look has the directory's first when it joins (#7561, `Clock::paired_looks`).
    pub looks: BTreeMap<Id, Vec<u8>>,
}

/// Where and how Souls' bodies are born (C3, #3367).
pub struct Join {
    /// The node bodies stand on (the open ground) and the entry's point there, µm: births ring round it.
    pub entry: (Id, Vec3),
    /// The body's family (its resources: legs, hands).
    pub family: Family,
    /// The body node's kind, by its full name as the world's header pins it.
    pub kind: Name,
    /// Births taken a tick, at most (K10's budget).
    pub per_tick: usize,
}

/// A Soul's join (C3): its first intent, whose words name its body.
pub const JOIN: &str = "life:join";
/// A join's look (#7565): the params its body is born wearing (field 33), checked as `life:look`'s parameter 1 is; a
/// join whose parameter 3 is not a look is refused `look.malformed`. The world puts a paired Soul's look here (or
/// births.json's) as it takes the join, so the join it records carries it and a replay of the recorded inputs births
/// the same body; a replayed world has no directory to tell a recorded look from one sent. One a Soul sends itself is
/// its own look at its join, as `life:look` would give it once born, and a paired look takes its place.
pub const JOIN_LOOK: u64 = 3;
/// A Soul's leave (C3): its body retired.
pub const LEAVE: &str = "life:leave";
/// A Soul's saved words given to its body (W11b): a describe (V1b), its name parameter 1, its description 2.
pub const DESCRIBE: &str = "life:describe";

/// The key the directory's intents for `soul` are numbered under (W11b): not its agent's, so they never take one of
/// its sequences.
pub fn notice_key(soul: Id) -> Vec<u8> {
    let mut k = b"directory:".to_vec();
    k.extend(encode(&soul.to_value()).unwrap_or_default());
    k
}
/// The link from a body to its Soul (K10).
const BODY_OF: &str = "souls:body-of";

/// The spots births try round `at`, by `entry`: rings 1 m apart from 1 m out, eight of them and then
/// [`sim::life::FAR_RINGS`] further (16 m in all).
fn birth_ring(entry: Id, at: (Id, Vec3)) -> Ring {
    Ring {
        entries: BTreeMap::from([(entry, at)]),
        radius: 1_000_000,
        gap: 1_000_000,
        rings: 8,
    }
}

/// Rings tried one after another for a birth (#5006): the first ring's own spots are its tries, and every spot of the
/// rings after it a further place, tried once those are.
struct Rings<'a>(Vec<&'a Ring>);

impl Standing for Rings<'_> {
    fn spot(&self, entry: Id, i: u64) -> Option<(Id, Vec3)> {
        let (r, j) = self.at(i)?;
        r.spot(entry, j)
    }
    fn tries(&self) -> u64 {
        self.0.first().map_or(0, |r| r.tries())
    }
    fn beyond(&self) -> u64 {
        let all: u64 = self.0.iter().map(|r| r.tries() + r.beyond()).sum();
        all - self.tries()
    }
    fn faces(&self, entry: Id, i: u64) -> Option<Vec3> {
        let (r, j) = self.at(i)?;
        r.faces(entry, j)
    }
}

impl Rings<'_> {
    /// The ring that holds the `i`-th spot, and the spot's index on it.
    fn at(&self, mut i: u64) -> Option<(&Ring, u64)> {
        for r in &self.0 {
            let n = r.tries() + r.beyond();
            if i < n {
                return Some((r, i));
            }
            i -= n;
        }
        None
    }
}

/// #5006: whether Souls born round a creator's arrival `place` could walk away, on `town` (the copy before the edit):
/// refused [`replica::arrival::CUT_OFF`] when its middle is on ground no walk from `from` (the world's entry, as the
/// served town took it: [`sim::walk::town::Town::entry`]) reaches, a walled pen; [`replica::arrival::NO_GROUND`] when
/// no spot births try round it is ground a Soul can stand on that a walk from `from` reaches. With no entry known, no
/// ground is cut off. `op` is the set's index in its batch.
fn arrival_stands(
    copy: &Replica,
    town: &sim::walk::town::Town,
    from: Option<(Id, Vec3)>,
    (op, place): (usize, Id),
) -> Result<(), Refused> {
    let refused = |name: &'static str, detail: String| -> Result<(), Refused> {
        Err(Refused {
            op: Some(op),
            name,
            detail,
        })
    };
    let shown = replica::world_model::show(place);
    // A place the check took is one; with none here there is nothing to stand on to judge.
    let Some((ground, at)) = replica::arrival::point_of(copy.tree(), place) else {
        return Ok(());
    };
    let size = Size::Standard;
    let cut_off = |node: Id, p: Vec3| from.is_some_and(|f| town.cut_off(f, node, p, size));
    if cut_off(ground, at) {
        return refused(
            replica::arrival::CUT_OFF,
            format!("the middle of {shown} is on ground no walk from the world's entry reaches"),
        );
    }
    let ring = birth_ring(place, (ground, at));
    let surfaces = town.surfaces_for(size);
    let stands = (0..ring.tries() + ring.beyond())
        .map_while(|i| ring.spot(place, i))
        .any(|(node, p)| {
            // As a birth asks: placed first, and only then whether its ground is cut off.
            surfaces.and_then(|s| s.get(&node)).is_some_and(|s| {
                s.place_built(
                    place,
                    Frame { node, slot: None },
                    p,
                    Quat::IDENTITY,
                    Build::STANDARD,
                )
                .is_ok()
            }) && !cut_off(node, p)
        });
    if !stands {
        return refused(
            replica::arrival::NO_GROUND,
            format!(
                "no ground a Soul can stand on and walk from within 16 m of the middle of {shown}"
            ),
        );
    }
    Ok(())
}

/// The last set of the world's arrival in `edit` that names a place, with its index in the batch (#5006): none when
/// it sets none, or its last clears it.
fn arrival_named(edit: &Edit) -> Option<(usize, Id)> {
    let (i, place) = edit
        .ops
        .iter()
        .enumerate()
        .filter_map(|(i, op)| match op {
            edit::Op::Set { field, to, .. } if *field == replica::arrival::F_ARRIVAL => {
                Some((i, replica::arrival::read(to).ok()?))
            }
            _ => None,
        })
        .next_back()?;
    Some((i, place?))
}

/// The births and the intents waiting for them (C3).
struct Lives {
    life: Life,
    ring: Ring,
    entry: Id,
    /// The entry as configured ([`Join::entry`]): when the ring round it on the open ground holds no free place, births
    /// try the floor that holds it ([`sim::walk::town::Town::entry_floor`]).
    at: (Id, Vec3),
    family: Family,
    kind: Name,
    /// The ids of a leave's set-downs (their transfers).
    mint: Minter,
    /// Intents of Souls whose body is not born yet, by Soul, in the order they came.
    unborn: Vec<(Id, Vec<u8>, Reply, Stamps)>,
}

/// A record on the disk ([`Config::synced`]): its number in the log, its bytes, and whether it is the recorder's input
/// record (K12) rather than a tick's part.
pub struct Synced {
    pub record: u64,
    pub bytes: Vec<u8>,
    pub input: bool,
}

/// See [`Config::follow`]: what each appended record (its number and bytes) is handed to.
pub type Offer = Box<dyn FnMut(u64, Vec<u8>) + Send>;
/// Kinds a start defines in the world's history (#4954, [`Config::define`]), by pin.
pub type Definitions = Vec<Name>;

/// See [`Config::follow`].
pub type Follow = Box<dyn FnOnce(Durable) -> Offer + Send>;

#[cfg(any(test, debug_assertions))]
type FormCommitHook = Box<dyn Fn(&Bodies) + Send>;

impl Config {
    /// Observe the installed live map in a debug test; absent from release builds.
    #[cfg(any(test, debug_assertions))]
    pub fn test_form_committed(&mut self, hook: impl Fn(&Bodies) + Send + 'static) {
        self.form_committed = Some(Box::new(hook));
    }

    /// A debug build's test rendezvous (#7760): `hook` is called with each part checked against the walkers' maps and
    /// whether it carries prepared maps (false for the off-surface fallback), before the result reaches the clock.
    /// Release builds have neither this setter
    /// nor the call.
    #[cfg(any(test, debug_assertions))]
    pub fn test_part_checked(
        &mut self,
        hook: impl Fn(&crate::assembly::Ready, bool) + Send + 'static,
    ) {
        self.part_checked = Some(Box::new(hook));
    }

    /// A debug build's test rendezvous (#8788): `hook` is called on the edit checker's thread once the place classes
    /// are judged again, before the clock is answered. Release builds have neither this setter nor the call.
    #[cfg(any(test, debug_assertions))]
    pub fn test_places_judged(&mut self, hook: impl Fn() + Send + 'static) {
        self.places_judged = Some(Box::new(hook));
    }

    pub fn new(lineage: Scope, epoch: u64) -> Config {
        Config {
            #[cfg(any(test, debug_assertions))]
            form_committed: None,
            #[cfg(any(test, debug_assertions))]
            part_checked: None,
            #[cfg(any(test, debug_assertions))]
            places_judged: None,
            lineage,
            epoch,
            tick: Duration::from_millis(50),
            deadline: 10_000_000,
            checkers: 2,
            arrivals: None,
            bodies: None,
            built_bodies: None,
            clock: None,
            lockstep: false,
            checkpoints: None,
            restoring: None,
            views: false,
            audit: 64,
            audit_lines: AUDIT_LINES,
            gone_after: crate::away::GONE_AFTER,
            roots: None,
            measures: true,
            health: None,
            edits: None,
            creator: None,
            synced: None,
            synced_to: None,
            planner_wait: None,
            planned: BTreeMap::new(),
            late: BTreeMap::new(),
            batch_bytes: BATCH_BYTES,
            sky: None,
            sky_stand_in: false,
            define: Vec::new(),
            served_activities: None,
            served: None,
            text: None,
            public_names: Arc::new(Default::default()),
            stocks: Arc::default(),
            no_reach: Arc::default(),
            place_classes: None,
            library_words: Arc::default(),
            closed: Default::default(),
            follow: None,
            rate: None,
            engine: None,
            join: None,
            main_entry: None,
            wear: None,
            hatches: Vec::new(),
            halted: None,
            seal_clock: None,
        }
    }
}

/// Whether the world is still and when its next change is due (O2, #2731; 0.133 S3b): the clock writes it after
/// each run of ticks, and `worldd serve`'s sleep watch reads it (`supervisor::sleep::may_sleep`).
#[derive(Debug)]
pub struct Quiet {
    still: std::sync::atomic::AtomicBool,
    /// The earliest due time over the world's due lists (world time, µs), `i64::MAX` for none.
    next: std::sync::atomic::AtomicI64,
    /// Log records written: what must be durable before the world sleeps.
    records: std::sync::atomic::AtomicU64,
}

impl Default for Quiet {
    fn default() -> Quiet {
        Quiet {
            still: std::sync::atomic::AtomicBool::new(false),
            next: std::sync::atomic::AtomicI64::new(i64::MAX),
            records: std::sync::atomic::AtomicU64::new(0),
        }
    }
}

impl Quiet {
    fn set(&self, still: bool, next: Option<Micros>, records: u64) {
        use std::sync::atomic::Ordering::SeqCst;
        self.records.store(records, SeqCst);
        self.next.store(next.unwrap_or(i64::MAX), SeqCst);
        self.still.store(still, SeqCst);
    }

    /// Still, the next due time (none: nothing is due) and the log records written.
    pub fn read(&self) -> (bool, Option<Micros>, u64) {
        use std::sync::atomic::Ordering::SeqCst;
        let still = self.still.load(SeqCst);
        let next = self.next.load(SeqCst);
        (
            still,
            (next != i64::MAX).then_some(next),
            self.records.load(SeqCst),
        )
    }
}

/// The running world: send it [`Event`]s; [`World::stop`] ends it once the answers already due are sent.
pub struct World {
    pub events: Sender<Event>,
    /// Where sync requests go (C16): the sync thread, not the clock.
    syncs: Sender<ToSync>,
    /// The tick and real time the last tick ended (K7): a watchdog reads it.
    pub beat: Arc<Heartbeat>,
    /// The view tier, when [`Config::views`]: subscribe to it.
    pub tier: Option<Arc<Tier>>,
    pub measures: Option<Arc<Measures>>,
    /// How this start found the world (K18c).
    pub restart: Restart,
    /// The log's durable mark: a tier of the caller's own waits on it (C1).
    pub durable: Durable,
    /// Still and next due, for sleep (O2).
    pub quiet: Arc<Quiet>,
    /// The world's real clock (K7's: the machine's wall clock read once, carried on by the steady clock), carried
    /// ahead of the machine's by the step a restart found (`clock.stepped`, O10): what every thread beside the clock
    /// thread reads as real time (the watchdog, the public stream, the sleep watch), so none sees another time.
    pub real: Real,
    handover: Arc<crate::handover::Handover>,
    clock: Option<JoinHandle<()>>,
}

impl World {
    /// Where intents enter: [`serve`] reads the gateway's socket into it.
    pub fn door(&self) -> Door {
        Door {
            events: self.events.clone(),
            measures: self.measures.clone(),
            syncs: self.syncs.clone(),
            handover: self.handover.clone(),
            counted: None,
        }
    }

    pub fn stop(mut self) {
        let _ = self.events.send(Event::Stop);
        if let Some(c) = self.clock.take() {
            let _ = c.join();
        }
    }
}

/// The machine's clock, in µs from the Unix epoch.
pub fn now() -> Micros {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_micros()).unwrap_or(i64::MAX))
        .saturating_add(test_step())
}

/// O10 (#2806): a test's step of the machine's clock, µs, read from the file `$WORLDD_TEST_CLOCK_STEP` names at each
/// reading, so a test steps it while the world runs or before it starts (`tests/host_faults.rs`); a debug build's
/// only.
fn test_step() -> Micros {
    #[cfg(debug_assertions)]
    if let Some(f) = std::env::var_os("WORLDD_TEST_CLOCK_STEP") {
        return std::fs::read_to_string(f)
            .ok()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0);
    }
    0
}

/// A carrier's follow order in its crew (`souls:follow`, by intent), the front's walk it was made for, whether it
/// turns, and its place from the front (`Keeps::place`).
type CarryFollow = (Id, engine::Led, bool, [i64; 2]);

/// One join can lead several walks. Reuse its Follow only on the same leg.
/// A turn finishes where the leader actually stopped, even short of the goal.
fn keep_leg(prior: engine::Led, next: engine::Led, turned: bool, going: bool) -> bool {
    prior == next && (!turned || going)
}

/// The wall clock read once, at start, carried on by the monotonic clock (K7): µs from the Unix epoch, never a step.
#[derive(Clone, Copy, Debug)]
pub struct Real {
    wall0: Micros,
    mono0: Instant,
}

impl Real {
    /// Reads the wall clock, once.
    pub fn start() -> Real {
        Real {
            wall0: now(),
            mono0: Instant::now(),
        }
    }

    /// This clock carried `by` µs ahead: a world's whose restart found the machine's clock behind it ([`World::real`]).
    pub fn ahead(self, by: Micros) -> Real {
        Real {
            wall0: self.wall0.saturating_add(by),
            ..self
        }
    }
}

impl Real {
    /// The world's real time now, µs from the Unix epoch.
    pub fn now_us(&self) -> Micros {
        self.wall0 + self.mono0.elapsed().as_micros() as Micros
    }
}

impl Pace for Real {
    fn now(&mut self) -> Micros {
        self.now_us()
    }

    fn sleep_until(&mut self, t: Micros) {
        let wait = t - self.now();
        if wait > 0 {
            std::thread::sleep(Duration::from_micros(wait as u64));
        }
    }
}

/// A clock carried `by` µs ahead of another (O10, #2806): a restart's, when the machine's clock is behind the last
/// logged tick (`clock.stepped`).
struct Ahead {
    pace: Box<dyn Pace + Send>,
    by: Micros,
}

impl Pace for Ahead {
    fn now(&mut self) -> Micros {
        self.pace.now().saturating_add(self.by)
    }

    fn sleep_until(&mut self, t: Micros) {
        self.pace.sleep_until(t.saturating_sub(self.by));
    }
}

/// Lockstep's clock: real time is what the caller last asked to run to; it never sleeps.
struct Stepped(Arc<Mutex<Micros>>);

impl Pace for Stepped {
    fn now(&mut self) -> Micros {
        *self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn sleep_until(&mut self, _: Micros) {}
}

/// The zone's state hash (K18; K20, #3395): `souls/fixture/1` over `[[[audience, state hash], ...], [[body, pose],
/// ...]]`: each audience's state hash as K5's seal gives it (`replica::tree::Tree::state_hashes`, the public one
/// first), worked out each tick from the nodes the tick changed, then the bodies the controller holds, since the tree
/// does not hold them yet.
pub fn state_hash(tree: &[(Audience, Hash)], bodies: &[(Id, Pose)]) -> [u8; 32] {
    let audience = |a: &Audience| match a {
        Audience::Everyone => Value::Map(BTreeMap::from([(1, Value::Uint(1))])),
        Audience::Of(id) => Value::Map(BTreeMap::from([(1, Value::Uint(2)), (2, id.to_value())])),
    };
    let v = Value::Array(vec![
        Value::Array(
            tree.iter()
                .map(|(a, h)| Value::Array(vec![audience(a), Value::Bytes(h.to_bytes())]))
                .collect(),
        ),
        Value::Array(
            bodies
                .iter()
                .map(|(id, p)| Value::Array(vec![id.to_value(), p.to_value()]))
                .collect(),
        ),
    ]);
    // The digest itself, past the multihash's two bytes.
    let h = Hash::of(Purpose::Fixture, &encode(&v).unwrap_or_default()).to_bytes();
    let mut out = [0; 32];
    out.copy_from_slice(&h[h.len() - 32..]);
    out
}

/// Each body's row of the state hash, `[id, pose]` encoded, with the pose it encodes: kept between ticks so a tick
/// encodes again only the bodies whose pose changed ([`state_hash_kept`]).
type PoseRows = BTreeMap<Id, (Pose, Vec<u8>)>;

/// [`state_hash`], the same bytes taken by SHA-256 piece by piece: the bodies' rows come from `kept`, and only a body
/// whose pose changed since is encoded again (with 1,000 Souls, most stand still in a tick). `kept` keeps no body
/// that is not in `bodies` once it is longer than it. Any row that will not encode gives [`state_hash`]'s answer.
pub fn state_hash_kept(
    tree: &[(Audience, Hash)],
    bodies: &[(Id, Pose)],
    kept: &mut PoseRows,
) -> [u8; 32] {
    let audience = |a: &Audience| match a {
        Audience::Everyone => Value::Map(BTreeMap::from([(1, Value::Uint(1))])),
        Audience::Of(id) => Value::Map(BTreeMap::from([(1, Value::Uint(2)), (2, id.to_value())])),
    };
    let listed = Value::Array(
        tree.iter()
            .map(|(a, h)| Value::Array(vec![audience(a), Value::Bytes(h.to_bytes())]))
            .collect(),
    );
    let Ok(listed) = encode(&listed) else {
        return state_hash(tree, bodies);
    };
    if kept.len() > bodies.len() {
        let here: std::collections::BTreeSet<Id> = bodies.iter().map(|(id, _)| *id).collect();
        kept.retain(|id, _| here.contains(id));
    }
    let mut sha = Hash::taking(Purpose::Fixture);
    sha.update(&replica::encode::head(4, 2));
    sha.update(&listed);
    sha.update(&replica::encode::head(
        4,
        u64::try_from(bodies.len()).unwrap_or(u64::MAX),
    ));
    for (id, p) in bodies {
        let row = match kept.get_mut(id) {
            Some(row) if row.0 == *p => row,
            _ => {
                let Ok(bytes) = encode(&Value::Array(vec![id.to_value(), p.to_value()])) else {
                    kept.remove(id);
                    return state_hash(tree, bodies);
                };
                kept.insert(*id, (*p, bytes));
                kept.get_mut(id).expect("just kept")
            }
        };
        sha.update(&row.1);
    }
    Hash::of_taken(sha).digest()
}

struct Open {
    actor: Actor,
    key: Vec<u8>,
    sequence: u64,
    body: Id,
    expiry: Micros,
    intent: Value,
    waiters: Vec<Reply>,
    stamps: Stamps,
    /// #8271: a creator's edit marked check only (`edit::wire::CHECK`): checked and judged as an edit is, answered
    /// as its commit would answer it, and nothing written: no part, no history, no input record and no log row.
    check: bool,
}

/// An answer to send once its tick is on the disk: to whom, its frame as logged, and its stamps (O4).
type Out = (Vec<Reply>, Vec<u8>, Stamps);

/// One tick's records (its input record, then its part) and the answers they release once they are on the disk, with
/// the tick's start and when its records were handed to the log (when measures are on).
struct Tick {
    inputs: Option<Vec<u8>>,
    record: Option<Vec<u8>>,
    replies: Vec<Out>,
    started: Option<u64>,
    handed: Option<u64>,
    /// The tick's parts as stored, handed to the sync thread once its records are on the disk (C16), which reads them
    /// back. A waiting tick holds their bytes only, never their decoded form (#5707).
    parts: Vec<Vec<u8>>,
    /// The text store's records queued by the end of the tick: on the disk before the tick's records go to the log
    /// (#4134), so the log never refers to words a crash would lose; 0 for none.
    words: u64,
    /// Answers sent as they are, with no block: a form act's progress (C20).
    bare: Vec<(Vec<Reply>, Vec<u8>)>,
    /// A lockstep run's report, sent after every tick before it is on the disk and in the sync copy.
    ran: Option<(Sender<Ran>, Ran)>,
    /// Its bytes while it waits for the disk (`log_waiting` in the measures): records, parts' stored bytes and answers.
    size: u64,
    /// #6893: what its tick has handed ([`handed_after`]: no later tick writes a record before it); none for a
    /// lockstep run's report.
    to: Option<Micros>,
}

/// The world's one creator, as its settings name it or as its directory record does now.
struct EditsOf {
    named: Option<Id>,
    record: Option<Arc<buildsafe::Creator>>,
}

impl EditsOf {
    /// Whether `actor` is the creator whose edits this world takes, as last read (up to 30 s old after a hand-over,
    /// [`buildsafe::Creator::known`]): the clock thread never waits for the store. `None` while no read was answered.
    fn is(&self, actor: Actor) -> Option<bool> {
        let (Actor::Creator(a), Some(named)) = (actor, self.named) else {
            return Some(false);
        };
        match &self.record {
            None => Some(a == named),
            Some(r) => r.known().map(|c| c == Some(a)),
        }
    }
}

struct Clock {
    #[cfg(any(test, debug_assertions))]
    form_committed: Option<FormCommitHook>,
    replica: Replica,
    boot: Arc<replica::rules::json::Value>,
    /// The world's joined-part rule, read at start and at definition commits (B18, B20 #3356): every act, form and creator's edit
    /// is checked on it before it applies.
    structure: Arc<sim::structure::Structure>,
    /// Every kind's timed fields' defaults, read from its kinds at start (#6371): a creator's place sets each on the
    /// placed thing at the commit's tick.
    timed: Arc<sim::timed::Defaults>,
    publisher: Arc<Publisher>,
    acts: Sender<Act>,
    answers: Sender<Tick>,
    sequences: Sequences,
    receipts: Receipts,
    deadlines: Deadlines,
    open: BTreeMap<Id, Open>,
    in_flight: BTreeMap<(Vec<u8>, u64), Id>,
    next_intent: u64,
    /// #8271: the counter a check-only edit's ids come from, in place of `next_intent` while it is taken
    /// ([`Clock::arrival_as`]): from [`CHECK_IDS`] up, in this run only. A check is not an input, so a world fed back
    /// its log never sees one: had it taken the world's ids, the next edit's would differ on the replay.
    check_next: u64,
    /// While a check's arrival is taken, `next_intent` holds `check_next`'s counter and this is set.
    checking: bool,
    lineage: Scope,
    zone: Id,
    epoch: u64,
    deadline: Micros,
    arrivals: Option<File>,
    roots: Option<File>,
    /// Whether the world changed since the last seal (the roots file's and the checkpoints').
    unsealed: bool,
    /// Whether the edit checker keeps the served place classes, to be judged again after each god's edit (#7688).
    place_classes: bool,
    /// The nodes the roots file's seals hashed since the last checkpoint: the next checkpoint writes them too, as its
    /// own seal finds only what changed after them.
    fresh: Vec<(Hash, Vec<u8>)>,
    checked: Vec<(Act, Checks)>,
    replies: Vec<Out>,
    /// Progress answers (C20), by act: to whom, its actor and sequence, the µs it has left and, for a walk, the µs it
    /// is expected to take (#6621). Framed at the tick's end with the tick's last version and sent after the tick's
    /// sync and its answers, so no stream sees a version go back (W11, #4087); never kept or logged; one whose act ends
    /// in the same tick is dropped, as its answer says more.
    progress: Vec<Progress>,
    rows: Vec<Value>,
    effects: Vec<Effect>,
    parts: Vec<Arc<Part>>,
    /// How many of this tick's `parts` [`Clock::places_follow`] has read (#8385).
    places_followed: usize,
    /// Whether the places of the things carried as the world opened were taken back (#8726, [`Clock::places_follow`]).
    carried_read: bool,
    /// #8794: the things whose places an edit registered since [`Clock::places_follow`] last ran, for it to judge
    /// where somebody can stand to take them.
    places_edited: BTreeSet<Id>,
    bodies: Option<Bodies>,
    /// Move intents taken since the last tick, committed at the next (I4b).
    moving: Vec<(Id, Asked)>,
    /// Gateway walks with route deadlines and the shared C21 stall watch (C29).
    walks: BTreeMap<Id, acts::Walk>,
    /// Each follow activity running (0.135 G2): its follower and the `souls:follow` order kept for it, by intent.
    follows: BTreeMap<Id, (Id, Id)>,
    /// Each carrier keeping its place from its crew's front (moving-group rule 3), by (carry, carrier): the
    /// `souls:follow` order kept for it, by intent, the front's walk it was made for, whether it turns, and the place
    /// from the front it keeps (`Keeps::place`).
    carry_follows: BTreeMap<(Id, Id), CarryFollow>,
    /// Each follower the world walks after a leader on another node (#7183).
    follow_walks: crate::follow_walks::Walks,
    /// Each walk taken since the last tick that names a carry's heading at its goal (its parameter 3, moving-group
    /// rule 3), by intent: read when it starts, if it leads a carry.
    headings: BTreeMap<Id, [i64; 2]>,
    /// Whether the open `souls:follow` orders beside a leader (0.135 R1) were checked against the holds after the
    /// world opened: one whose hold a restart ended is cancelled.
    besides_checked: bool,
    /// Acts whose deadline passed while their sit, lie or rise was going: each ends `act.timed-out` when its move
    /// ends, so no move outlives its act.
    overdue: BTreeSet<Id>,
    /// How far from its target the walk being ended stood, mm, for its end's field 7 ([`Clock::note_away`]).
    away_next: Option<u64>,
    /// The passage a walk's goal was moved off, for the next note (fields 9 and 10, #5254).
    passage_next: Option<(Id, sim::links::Kind)>,
    /// [`Clock::form_ended`]'s words for the next note (#5063: a move made from afar), field 8.
    words_next: Option<String>,
    /// The other body nearest a crowded walk's point, for the next note (field 11, A2-4).
    held_next: Option<Id>,
    /// Where edits and set-downs go to be checked off the clock thread (G1b, #3604): with the world's edits, its
    /// wear or its engine; and whether it takes edits.
    edits: Option<EditQueue>,
    editing: bool,
    /// Set-downs checked since the last tick, committed (or refused) at the next (#3604).
    set_down: Vec<(Id, R<SetDownChecked>)>,
    /// Forms' things made where the body stands, placed since the last tick, handed to the forms at the next (#6520).
    made: Vec<(acts::MakeKey, R<crate::setdown::CheckedMakes>)>,
    /// #7820: form runs' entries that move a thing walkers go round, by intent, held until the walkers' maps are
    /// prepared from them off the clock ([`Clock::hold_solids`]).
    held: BTreeMap<Id, Held>,
    /// Those maps back since the last tick, committed (or refused) at the next ([`Clock::helds`]).
    held_back: Vec<(Id, R<Option<buildsafe::PreparedMaps>>)>,
    /// Crews' takes and seatings with their maps, committed (or refused) at the next tick (0.135 A2).
    seated: Vec<PartChecked>,
    /// The crews' lifts of one tick prepared and written together, as one part with one map (#7128): each such
    /// part's lifts, by the activity of its first.
    together: BTreeMap<Id, Vec<crate::assembly::Ready>>,
    /// The crews whose lift is prepared alone next: its part written together with others was refused.
    alone: BTreeSet<Id>,
    /// Where lifts' way searches go, off the clock (0.135 R2): the way thread, with the engine.
    ways: Option<Sender<engine::WayAsk>>,
    /// Ways back since the last tick, in the order they were asked: their lifts run again at the next (0.135 R2).
    ways_back: Vec<(engine::WayAsk, engine::Way)>,
    /// Ways sent to the way thread and not yet back: each is outstanding.
    ways_out: usize,
    /// The way thread ended (`Event::WaysGone`): the lifts still waiting are refused `carry-way-off` at the next tick.
    ways_gone: bool,
    /// Edits checked since the last tick, committed (or refused) at the next.
    edited: Vec<(Id, Result<Checked, Refused>)>,
    /// The creator's edit history (G4, #3694): each committed edit's before-values, for undo and redo.
    history: sim::edit::undo::History,
    /// The closed kinds, for what the creator is told of an edit kept for undo (#8862).
    closed: crate::closed::Closed,
    /// The world's creator as the edit checker knows it: who may ask for the kept edits (#8862).
    creator: EditsOf,
    /// The build step each open edit is, when it is one.
    steps: BTreeMap<Id, sim::edit::undo::Step>,
    /// Undos and redos checked since the last tick, committed (or refused) at the next.
    undone: Vec<(Id, Result<crate::undo::Checked, Refused>)>,
    /// Where the edit checker reads the bodies the controller holds, handed off each tick (G1d).
    walkers: Option<Arc<buildsafe::Moving>>,
    /// Soul Actions (C2, #3366): the forms in progress, and the form acts taken since the last tick, committed at
    /// the next through the form runner when the world has bodies.
    forms: Acts,
    forming: Vec<(Id, Act, sim::forms::Intent, acts::Args)>,
    /// The sits by kind among them (#3178): each one's ranks and its intent, a selector's seat bound at its turn as
    /// the form starts.
    by_kind: BTreeMap<Id, (Vec<Rank>, Intent)>,
    /// The thing a selector or a bare act word chose, as the words its act's end writes (field 8): a sit by kind bound
    /// on the open ground names the place of its seat and how far it was ([`Clock::seat_by_kind`]); a bare act word, the
    /// thing and how far ([`Clock::start_offered`]).
    chosen: BTreeMap<Id, String>,
    /// The acts naming several alternatives among the form acts under way or forming again (#8276), with their intent,
    /// arguments and how far each has got ([`Clock::start_listed`], [`Clock::next_listed`]).
    listed: BTreeMap<Id, (Act, sim::forms::Intent, acts::Args, Listed)>,
    /// Each body's newest intent taken, and the tick it was taken in, from every door (the recorder's inputs, K12):
    /// what a list gives way to ([`Clock::later_act`]). Kept only while the world runs (no list outlives a restart),
    /// and only while a list may read it ([`keep_taken`]).
    taken: BTreeMap<Id, (Id, i64)>,
    /// The engine's own acts (C2): joint activities, offers, carrying; and those taken since the last tick.
    engine: Option<Engine>,
    engine_acts: Vec<engine::Act>,
    /// Engine acts written this tick, answered with a receipt once their entries are applied.
    engine_done: Vec<Id>,
    /// Kept leaves whose requests ended this tick (or that a restart found already answered): each row is cleared in
    /// the tick's part, with the answer ([`Engine::kept_leave_ended`]).
    ended_leaves: Vec<Id>,
    /// #5911: accepted set-down intents with no terminal answer yet, by id; those accepted this tick, for its record;
    /// and those a restart found open, answered `act.interrupted` at the first tick.
    pending_setdowns: BTreeMap<Id, SetDownAnswer>,
    new_setdown_answers: Vec<SetDownAnswer>,
    interrupted_setdowns: Vec<SetDownAnswer>,
    /// #8311: the acts taken and not yet answered, by id ([`Reopened`]); those taken since the last part, for the next
    /// ([`OPENED`]); and those a restart found open, by key and sequence, each taken under its id again when sent again.
    opened: BTreeMap<Id, Reopened>,
    new_opened: Vec<Id>,
    reopened: BTreeMap<(Vec<u8>, u64), Reopened>,
    /// The reopened act being taken (its key, sequence and id), until it opens or is answered ([`Clock::answered`]).
    reopening: Option<(Vec<u8>, u64, Id)>,
    order_records: Vec<Effect>,
    /// Each body's row of the state hash as last encoded, with the pose it encodes ([`state_hash_kept`]).
    pose_rows: PoseRows,
    /// Intents arrived since the last tick, taken at the start of the next; and those a script set for a tick.
    pending: Vec<(Vec<u8>, Reply, Stamps)>,
    scheduled: BTreeMap<i64, Vec<(Vec<u8>, Reply)>>,
    /// The tick's inputs, for the recorder (K12).
    inputs: Vec<Input>,
    /// Acts on the checkers' queue, not yet back (lockstep waits for none).
    outstanding: usize,
    /// Of those, the jobs with the edit checker's thread: never coming back once it has ended (#8788).
    edits_out: usize,
    /// #8614: the start of the newest tick due by the clock as this tick began, on a free-running clock: later than
    /// this tick's own start when the loop runs behind. In lockstep, what the recording says of this tick
    /// ([`Config::late`]), else `None`: set as the tick starts and dropped as it ends (#8670).
    newest_due: Option<Micros>,
    /// A replay's late ticks ([`Config::late`]), until each is run.
    late_at: BTreeMap<i64, Micros>,
    /// Whether this tick's `Late` input is recorded already: one a tick, at the first act counted from past its start.
    late_said: bool,
    auditor: Auditor,
    /// souls#7956: this pass's faults, counted by name, said once when the pass ends.
    tally: Tally,
    audit: usize,
    /// The auditor's faults, one counted line a name a pass, to the thread that prints them (#3422).
    audit_out: SyncSender<Counted>,
    faults: u64,
    checkpoints: Option<Checkpoints>,
    /// Log records written, the input records included.
    records: u64,
    /// Log bytes handed since the last checkpoint's count, and the log's durable mark (K18c).
    since: u64,
    durable: Durable,
    /// A checkpoint sealed while the log was behind, until the log is on the disk up to its record (#5739).
    unsynced: Option<Unsynced>,
    tick: i64,
    measures: Option<Arc<Measures>>,
    /// K16's store, where words are kept (V1b).
    text: Arc<Store>,
    /// Each Soul the directory told of that waits for the text store's sync: the records queued when it was first put
    /// off ([`Clock::notices`], #4134).
    put_off: BTreeMap<Id, u64>,
    /// The world node's day, night and weather (E6, #3369), when the world has them.
    sky: Option<Heavens>,
    /// The kinds this start defines at its first tick ([`Config::define`]), and the minter of their nodes' ids.
    define: Option<(Definitions, Minter)>,
    /// The writer of the served activities ([`Config::served_activities`], [`served_writer`]): off the clock thread,
    /// so serving the list never holds a tick (an edit's job waits at most [`FRESH_WAIT`] for its tick's bodies).
    served_activities:
        Option<std::sync::mpsc::Sender<(Entries, Vec<replica::activity::ActivityKind>)>>,
    /// What the served activities were last written from ([`Clock::define_activities`]): their kinds and the entries
    /// of the definitions that make them. An edit that leaves it as it was serves nothing again.
    served_from: String,
    /// The definitions at the root when [`Clock::define_activities`] last read them, by full name.
    defined_seen: Vec<String>,
    /// The definitions and activity kinds to serve at the next tick, once their pins are defined.
    serve_again: Option<(Entries, Vec<replica::activity::ActivityKind>)>,
    /// #7320: the activity kinds the definitions at the root make, every revision's: one no longer made after an edit
    /// or its undo is withdrawn ([`Engine::withdraw`]).
    defined_kinds: BTreeSet<Name>,
    /// Whether this start has seen to the default body's family on the world's root ([`Clock::put_family`]).
    family_put: bool,
    /// Whether this start has seen to where the host puts new Souls on the world's root ([`Clock::put_point`]).
    point_put: bool,
    /// The tick's length, µs: a tick fires the sky's timers due before the next tick's start (K9).
    tick_us: Micros,
    /// The mappings this start applies and the one in force, written at its first tick (E7b, [`Config::rate`]).
    clock: Option<Publish>,
    /// Joins and leaves (C3), when the world births its Souls' bodies.
    life: Option<Lives>,
    wear: Option<Wearing>,
    birth_builds: BTreeMap<Id, replica::kinds::sizes::Build>,
    worn: Vec<(WearRequest, R<sim::mover::Body>)>,
    /// The directory's word (W11b): its file as last read and where its answers go, and the Souls to bring in line
    /// with it at the next tick.
    directory: Option<(Directory, Reply)>,
    told: BTreeSet<Id>,
    /// The look each Soul paired with one is born wearing (#7561): the directory's file's `look` lines, as last read.
    /// Read at a birth by a join, into the join the world records ([`JOIN_LOOK`]); a Soul born before its line came, or
    /// by another first act, takes it as the directory's word instead ([`Clock::notices`], #7565).
    paired_looks: BTreeMap<Id, Vec<u8>>,
    /// #3784: the gateway connections told of the Souls' wind-down words, and the words they were last told (an
    /// embodied Soul that is idle, a zombie or asleep; none is awake).
    states_to: Vec<Reply>,
    states: BTreeMap<Id, &'static str>,
    /// Loose things' ends (F10b, #3476), and the ends of owner's links the tick's acts ended.
    loose: Ends,
    unlinked: Vec<Id>,
    /// #5378: whose clients are away, and the gateway's words of it taken at the next tick.
    away: crate::away::Away,
    presence: Vec<Input>,
    /// Recorded presence words a replay set for a tick.
    scheduled_inputs: BTreeMap<i64, Vec<Input>>,
    /// #6482: the role parts the world's entries declare ([`crate::parts`]), the beats a part `on_beat` starts on,
    /// and what the clock keeps of the parts it started (a cache a restart loses).
    role_parts: (crate::parts::Parts, Timeline, crate::parts::Kept),
    /// #7911: the timed places and role exits the world's entries declare ([`crate::entry_ends`]), and what the clock
    /// keeps of the ends it acted on (a cache a restart loses).
    entry_ends: (crate::entry_ends::Ends, crate::entry_ends::Kept),
}

/// The edit checker's queue (S10): each job goes with the tick whose bodies it is checked against, the newest tick
/// whose snapshot point has passed ([`EditQueue::offered`]), so the checker never checks it on older bodies, and waits
/// only when the snapshot it has is older than that. In lockstep (S10c) it is the tick running as the job is sent
/// ([`EditQueue::running`]): a job sent before that tick's snapshot point waits for it, so it reads that tick's bodies
/// in every run, never the last tick's or this one's by how far the clock has got.
///
/// Dropped as the clock thread ends, for any reason: the checker is woken and refuses what it waits on.
struct EditQueue {
    tx: Sender<(u64, CheckJob)>,
    /// The most ids each building kind's place mints with its parts (#5006, `buildsafe::ids_most`): reserved at intake.
    parts: BTreeMap<String, u64>,
    walkers: Arc<buildsafe::Moving>,
    /// The newest tick whose snapshot point (the commit's end, `offer_map`) has passed.
    offered: std::cell::Cell<u64>,
    /// Lockstep, in a world with bodies: the tick running (or last run, between ticks). `None` otherwise.
    running: Option<std::cell::Cell<u64>>,
    /// The edits on the checker's thread, waiting or being checked (#5216): at most [`EDITS_WAITING_MOST`].
    waiting: std::cell::Cell<usize>,
}

/// The most creator's edits that may be on the edit checker's thread at once, waiting or being checked (#5216). The
/// checker is one thread, and an edit is kept open [`EDIT_ANSWERED_WITHIN`] (8 s, a bulk edit [`Config::deadline`],
/// 10 s): a longer line could not all be answered in time when one check is slow, and each would end `act.timed-out`
/// only at its deadline. An edit sent
/// while that many wait is refused at once, by [`EDIT_BUSY`], and is sent again. `edit_check` in `health.json` has the
/// line's length, this limit and the edits refused by it.
const EDITS_WAITING_MOST: usize = 8;
/// An edit sent while [`EDITS_WAITING_MOST`] edits are on the checker's thread (#5216).
const EDIT_BUSY: &str = "edit.checker-busy";
/// How long a creator's edit, undo or redo stays open from its arrival, world time µs (#6285): 2 s inside the 10 s
/// the creator's client waits for its answer (the soul client's `EDIT_WITHIN`, `src/daemon/ops-creator.mjs`; a bulk
/// edit, over [`INTENT_MOST`], is waited for 120 s and keeps the act's deadline). An edit whose check is still waiting
/// or running then is refused `act.timed-out` while its creator still listens, and its check, when it comes back, is
/// dropped: never committed after its creator was told it was not. At the act's own 10 s both ended together, and the
/// refusal went to nobody: the edit was lost with no reason given.
pub const EDIT_ANSWERED_WITHIN: Micros = 8_000_000;

/// How long an act stays open from its arrival when its expiry is later: a creator's edit, undo or redo (`edit`) at
/// most [`EDIT_ANSWERED_WITHIN`], any other act the world's `deadline`.
fn open_for(edit: bool, deadline: Micros) -> Micros {
    if edit {
        deadline.min(EDIT_ANSWERED_WITHIN)
    } else {
        deadline
    }
}

impl Drop for EditQueue {
    fn drop(&mut self) {
        self.walkers.close();
    }
}

impl EditQueue {
    // The job comes back whole when the checker is gone, as `Sender::send` gives it.
    #[allow(clippy::result_large_err)]
    fn send(&self, job: CheckJob) -> Result<(), std::sync::mpsc::SendError<CheckJob>> {
        // A job that reads the bodies: the next snapshot point builds them.
        if matches!(
            job,
            CheckJob::Edit(..)
                | CheckJob::Undo(_)
                | CheckJob::SetDown(_)
                | CheckJob::Make(_)
                | CheckJob::Held(_)
                | CheckJob::Part(_)
        ) {
            self.walkers.want();
        }
        let need = self
            .running
            .as_ref()
            .map_or(self.offered.get(), std::cell::Cell::get);
        // Each of these comes back as one `Event::Edited` ([`EditQueue::back`]).
        let edit = matches!(job, CheckJob::Edit(..) | CheckJob::Reprepare(_));
        self.tx.send((need, job)).map_err(|e| {
            self.gone();
            std::sync::mpsc::SendError(e.0.1)
        })?;
        if edit {
            self.waiting.set(self.waiting.get() + 1);
            measures::EDIT_CHECKS.waiting(self.waiting.get(), EDITS_WAITING_MOST);
        }
        Ok(())
    }

    /// The checker's thread is gone: nothing waits on it, and the next edit is refused by that name
    /// ([`EDIT_NO_CHECKER`]), not by the line's.
    fn gone(&self) {
        self.waiting.set(0);
        measures::EDIT_CHECKS.waiting(0, EDITS_WAITING_MOST);
    }

    /// An edit's check came back from the checker's thread.
    fn back(&self) {
        self.waiting.set(self.waiting.get().saturating_sub(1));
        measures::EDIT_CHECKS.waiting(self.waiting.get(), EDITS_WAITING_MOST);
    }

    /// Whether the checker's thread has as many edits as it may ([`EDITS_WAITING_MOST`]).
    fn full(&self) -> bool {
        self.waiting.get() >= EDITS_WAITING_MOST
    }
}

enum CheckJob {
    Edit(Id, Edit, Minter, u64),
    /// A creator's undo or redo (#3694): the asker, whether a redo, and the effects the clock's history previewed.
    Undo(Box<(Id, Actor, bool, Vec<Effect>)>),
    /// A Soul's set-down (#3604).
    SetDown(crate::setdown::Ask),
    /// A form's things made where its body stands (#6520), by its run's cursor.
    Make(Box<(acts::MakeKey, crate::setdown::MakeAsk)>),
    /// #7820: a form run's entries that move a thing walkers go round, by intent, with the replica's version when they
    /// were held: the walkers' maps prepared from them.
    Held(Box<(Id, Vec<Effect>, u64)>),
    /// A crew's take or seating (0.135 A2), with the replica's version when it was written.
    Part(Box<(crate::assembly::Ready, u64)>),
    Wear(Box<WearRequest>),
    /// B12b: the same checked edit back, an affected body having walked out of its prepared triangle; placed again
    /// on its kept surfaces as the bodies stand now, nothing else prepared again.
    Reprepare(Box<(Id, Checked, Vec<sim::controller::BuildBasis>)>),
    /// B12b: kept surfaces the clock is done with, dropped here rather than on the clock.
    Release(Vec<sim::walk::town::RebindSurfaces>),
    /// #7688: the world's places after an edit or its undo, and the things it touched: the place classes judged again.
    PlaceClasses(Box<(Vec<sim::slots::PlaceAt>, BTreeSet<Id>)>),
}

#[derive(Clone, PartialEq)]
struct WearRecord {
    kind: Name,
    parent: Option<Id>,
    slot: Option<u64>,
    audience: Audience,
    fields: BTreeMap<u64, Value>,
}
fn wear_record(copy: &Replica, body: Id) -> Result<WearRecord, &'static str> {
    let n = copy
        .tree()
        .handle(body)
        .and_then(|h| copy.tree().node(h))
        .ok_or("intent.no-body")?;
    Ok(WearRecord {
        kind: n.kind().clone(),
        parent: n.parent(),
        slot: n.slot(),
        audience: n.audience(),
        fields: n.fields().clone(),
    })
}
pub struct WearRequest {
    id: Id,
    version: u64,
    ground: Id,
    map: Arc<sim::ground::Versions>,
    surfaces: sim::walk::town::Basis,
    basis: sim::controller::BuildBasis,
    record: WearRecord,
    preset: skills::wear::Preset,
}
impl WearRequest {
    fn check(&self, copy: &Replica) -> R<sim::mover::Body> {
        let error = |name| Refusal {
            name,
            detail: "body change basis".into(),
        };
        if copy.version() < self.version
            || wear_record(copy, self.basis.moved.id).map_err(error)? != self.record
        {
            return Err(error("body-change-stale"));
        }
        let mut old = self.basis.build;
        sim::ground::sizes::change_size(
            copy.tree(),
            self.ground,
            self.basis.moved.pose.frame.node,
            self.basis.moved.id,
            self.basis.moved.pose.position,
            &mut old,
            self.preset.build.size,
        )?;
        let surface = self.surfaces.surface(
            self.preset.build.size,
            self.basis.moved.pose.frame.node,
            self.ground,
        )?;
        let mut moved = surface.place_built(
            self.basis.moved.id,
            self.basis.moved.pose.frame,
            self.basis.moved.pose.position,
            self.basis.moved.pose.orientation,
            self.preset.build,
        )?;
        moved.linear = self.basis.moved.linear;
        Ok(moved)
    }
}

/// An edit planned off the clock, and the Souls' bodies its commit is judged against (G2's rule, G1c).
type Checked = (
    Planned,
    Vec<Who>,
    BTreeMap<Id, replica::kinds::sizes::Size>,
    Minter,
    Option<buildsafe::PreparedMaps>,
    crate::edit_places::Projection,
    (Vec<String>, Option<engine::Physical>),
);

/// Only creator records affect this projection. Empty activity and release pins are independent.
fn definition_basis(tree: &replica::tree::Tree) -> Vec<String> {
    use replica::kinds::defined;
    tree.children(tree.root())
        .unwrap_or_default()
        .iter()
        .filter_map(|h| {
            let n = tree.node(*h)?;
            if !defined::is_definition(n.kind().as_str())
                || !matches!(n.fields().get(&defined::ENTRY),Some(Value::Bytes(b)) if !b.is_empty())
            {
                return None;
            }
            defined::named(n.fields()).map(str::to_owned)
        })
        .collect()
}

/// The world node's sky in the running tick (E6, #3369): its three timers on K9's due list, each fired at its due time
/// by the tick that holds it, and each fire's entries written on the world node.
struct Heavens {
    daylight: Daylight,
    /// The world node's timers: `souls:light`, `souls:day`, `souls:weather`.
    due: DueList,
    /// Each timer's id now, by name: a fire clears it and sets the next.
    timers: BTreeMap<Name, Id>,
    mint: Minter,
    /// A first start writes the settings and the first light, date and weather at its first tick.
    first: bool,
}

/// The scope the sky's timer ids are minted in.
const SKY_TIMERS: Scope = Scope([0xe6; 16]);

impl Heavens {
    /// The sky of `replica`'s world node: its settings as the node holds them (a restart rebuilds the due list from
    /// the timers the tree holds), else `new`'s, written at the first tick; `None` with neither.
    fn of(replica: &Replica, new: Option<daylight::Config>, replace: bool) -> Option<Heavens> {
        let tree = replica.tree();
        let root = tree.node(tree.root())?;
        let world = root.id();
        // #8250: a real-time world whose node holds another calendar than its start configures takes the configured one
        // (`daylight::settle`); its old sky timers are cleared by the first tick's writes, not fired.
        // A stand-in calendar (#8253, `replace` false) never replaces a stored one.
        let (cfg, first) = daylight::settle(daylight::Config::read(root.fields()), new, replace)?;
        let names = [sky::T_LIGHT, sky::T_DAY, sky::T_WEATHER];
        let mut due = DueList::new();
        let mut timers = BTreeMap::new();
        let mut mint = Minter::new(SKY_TIMERS);
        for (id, t) in tree.timers() {
            if t.node == world && names.contains(&t.name.as_str()) {
                if !first {
                    let _ = due.set(Timer {
                        node: world,
                        id: *id,
                        due: t.due,
                        name: t.name.clone(),
                    });
                }
                timers.insert(t.name.clone(), *id);
                if id.scope() == SKY_TIMERS {
                    mint.past(id.counter());
                }
            }
        }
        Some(Heavens {
            daylight: Daylight::new(cfg, world),
            due,
            timers,
            mint,
            first,
        })
    }
}

/// Whether `part` sets one of the creator's weather fields or E6's next weather change (`sim::edit::weather::FIELDS`,
/// `sky::F_WEATHER_NEXT`): an undo or redo of a creator's weather, after which E6 takes the weather back.
fn sets_weather(part: &Part) -> bool {
    part.effects.iter().any(|e| match &e.body {
        Body::Changes(cs) => cs.iter().any(|c| {
            matches!(&c.change, Change::Set { field, .. } | Change::Rows { field, .. }
                if *field == sky::F_WEATHER_NEXT || sim::edit::weather::FIELDS.contains(field))
        }),
        _ => false,
    })
}

/// #8271: the first counter of a check-only edit's ids: half the counters an id may have, far past any the world
/// gives (its own count from 1, one per intent and new thing).
pub const CHECK_IDS: u64 = replica::ids::COUNTER_LIMIT / 2;

fn edit_names(edit: &Edit) -> u64 {
    edit.ops
        .iter()
        .filter(|op| {
            matches!(
                op,
                edit::Op::Place { .. } | edit::Op::Doorway { .. } | edit::Op::Link { .. }
            )
        })
        .count() as u64
}

/// A newer worker copy can have more peers than intake saw. Never plan a
/// generated link with a counter the clock could already have given away.
fn check_reservation(edit: &Edit, start: &Minter, end: u64) -> Result<(), Refused> {
    let needed = start
        .next()
        .checked_add(edit_names(edit))
        .ok_or_else(|| Refused {
            op: None,
            name: "edit.ids-exhausted",
            detail: "the generated names exceed the counter range".into(),
        })?;
    if needed > end {
        return Err(Refused {
            op: None,
            name: "edit.stale",
            detail: "the expanded edit needs more names than reserved, send it again".into(),
        });
    }
    Ok(())
}

/// Reserves only existing creator name counters at recorded intake; the live counter never rewinds. `parts` more are
/// reserved for the parts placed buildings bring, which the edit checker adds to the edit (#5006,
/// `buildsafe::with_buildings`, at most `buildsafe::parts_ids`), so no later intent or edit is given one of them.
fn reserve_edit(
    edit: &Edit,
    lineage: Scope,
    next: &mut u64,
    parts: u64,
) -> Result<Minter, Refused> {
    let reserved = Minter::at(lineage, *next);
    let mut end = reserved.clone();
    let own = edit_names(edit);
    for _ in 0..own.saturating_add(parts) {
        end.mint().map_err(|e| Refused {
            op: None,
            name: "edit.ids-exhausted",
            detail: e.to_string(),
        })?;
        *next = end.next();
    }
    Ok(reserved)
}

/// What an intent becomes: a form's act for the checkers, a move for the bodies, or an edit or a set-down for the
/// edit checker.
enum Taken {
    Form(Act),
    Move(Asked),
    Edit(Edit),
    /// An undo (false) or a redo (true).
    Undo(bool),
    Engine(engine::Act),
    SetDown(crate::setdown::Ask),
}

/// A set-down checked off the clock, and the walkers' maps prepared from its part when it puts down a thing walkers
/// go round (the same handoff an edit's commit takes: `buildsafe::PreparedMaps`, `Bodies::commit_map`).
type SetDownChecked = (crate::setdown::Checked, Option<buildsafe::PreparedMaps>);
/// A crew's take or seating (0.135 A2) and the walkers' maps prepared from its part (none without walkers), or why not.
type PartChecked = (
    crate::assembly::Ready,
    Result<Option<PartMaps>, crate::setdown::PartRefusal>,
);
/// A crew's seating made ready off the clock (0.135 A2): the walkers' maps prepared from it, and G2's guard on it with
/// the Souls' bodies of the copy it was judged on (BUILDSAFE: no Soul buried, cut off or in a part's way).
pub struct PartMaps {
    /// None for a lift or landing whose own holder has no place on its prepared ground (#7128): written without them.
    maps: Option<buildsafe::PreparedMaps>,
    guard: sim::edit::safety::Guard,
    /// The guard of each body class among the bodies it was judged with (#7230): a body is judged on its own class's.
    class_guards: BTreeMap<replica::kinds::sizes::Size, sim::edit::safety::Guard>,
    souls: Vec<sim::edit::safety::Who>,
    /// The bodies the guard does not judge: a lift's or landing's own carriers (#7128), [`crew_holders`].
    holders: BTreeSet<Id>,
}

impl PartMaps {
    /// The guard's verdict on `bodies`, each on its own class's guard (#7230; `classes` as the controller has them now).
    /// A body of a class it has no guard for (one it took since the check) is given back, never judged on another's
    /// (#7584).
    fn judge(
        &self,
        bodies: &[sim::edit::safety::Who],
        classes: &BTreeMap<Id, replica::kinds::sizes::Size>,
    ) -> Result<Vec<replica::edit::Unsafe>, sim::edit::safety::Unchecked> {
        sim::edit::safety::judge_by_class(&self.guard, &self.class_guards, classes, bodies)
    }

    /// [`PartMaps::judge`] at the commit: refused by the first unsafe body, or `edit.class-unchecked` for a body whose
    /// class has no guard, as an edit's commit refuses it (#7584).
    fn commit_verdict(
        &self,
        bodies: &[sim::edit::safety::Who],
        classes: &BTreeMap<Id, replica::kinds::sizes::Size>,
    ) -> Result<(), crate::setdown::PartRefusal> {
        match self.judge(bodies, classes) {
            Ok(v) => crate::setdown::part_verdict(&v),
            Err(u) => Err(Refusal {
                name: sim::edit::safety::CLASS_UNCHECKED,
                detail: u.to_string(),
            }
            .into()),
        }
    }
}

/// Whether a crew's part refused `name` at its commit is prepared again from the world as it is then (`Engine::retry`),
/// not refused for it: its walkers' maps went stale, or (#7584) a body took a class its guards were not made for, so
/// the checker makes them again with the classes as they are. Past its retries it is refused by that name.
fn prepared_again(name: &str) -> bool {
    matches!(
        name,
        "edit.body-stale" | "edit.stale" | sim::edit::safety::CLASS_UNCHECKED
    )
}

/// Whether a crew's landing refused `refused` at its commit, past any retries, is set down on the clock with no body
/// judged (`Engine::landing_unmapped`: no ground, no checker). Never for bodies in its way (it waits for them, #7128),
/// nor (#7584) for walkers' maps still stale or a body of a class its guards were not made for, past its retries: its
/// carriers keep holding the load at its last sample and it is prepared again, so nothing lands unjudged.
fn set_down_on_the_clock(refused: &crate::setdown::PartRefusal) -> bool {
    refused.unsafe_bodies.is_empty() && !prepared_again(refused.name)
}

/// The bodies a part's guard does not judge (#7128): a lift's or landing's own holders as it was prepared
/// ([`crate::assembly::Ready::holders`]). A body that joins the crew later is judged.
fn crew_holders(r: &crate::assembly::Ready) -> BTreeSet<Id> {
    r.holders.iter().copied().collect()
}

/// A form's arguments from an intent's parameter 1: `[[name as bytes, id or slot number], ...]`, a thing by its id
/// (F4) and a slot of the node by its number, 1, 2, ... in its entry's order (C12), or a slot of another thing as
/// `[id, slot number]` (E14b).
fn keep_arg_names(intent: &mut Value) {
    let Value::Map(intent) = intent else { return };
    let Some(Value::Map(parameters)) = intent.get_mut(&4) else {
        return;
    };
    let Some(Value::Array(pairs)) = parameters.get_mut(&1) else {
        return;
    };
    for pair in pairs {
        let Value::Array(pair) = pair else { continue };
        let [Value::Bytes(key), value] = pair.as_mut_slice() else {
            continue;
        };
        if !key.is_empty()
            && std::str::from_utf8(key).is_ok()
            && let Value::Text(name) = value
            && !name.as_str().contains(':')
        {
            *value = Value::Bytes(name.as_str().as_bytes().to_vec());
        }
    }
}

fn thing_args(intent: &Value) -> Result<acts::Args, &'static str> {
    let mut args = acts::Args::default();
    let pairs = match intent {
        Value::Map(intent) => match intent.get(&4) {
            Some(Value::Map(parameters)) => parameters.get(&1),
            _ => None,
        },
        _ => None,
    };
    let Some(Value::Array(pairs)) = pairs else {
        return Ok(args);
    };
    let mut seen = BTreeSet::new();
    for p in pairs {
        let Value::Array(kv) = p else {
            return Err("arg-malformed");
        };
        let [Value::Bytes(k), v] = kv.as_slice() else {
            return Err("arg-malformed");
        };
        let k = String::from_utf8(k.clone()).map_err(|_| "arg-malformed")?;
        if k.is_empty() {
            return Err("arg-malformed");
        }
        if !seen.insert(k.clone()) {
            return Err("arg-ambiguous");
        }
        use skills::form_runner::Arg;
        match v {
            Value::Uint(n) => drop(args.slots.insert(k, *n)),
            Value::Bytes(b) => {
                let n = std::str::from_utf8(b).map_err(|_| "arg-malformed")?;
                if n.is_empty() || Name::new(n).is_none() {
                    return Err("arg-malformed");
                }
                args.values.insert(k, Arg::Name(n.to_owned()));
            }
            Value::Text(n) => drop(args.values.insert(k, Arg::Name(n.as_str().to_owned()))),
            Value::Map(m) if m.len() == 1 => {
                let id = m
                    .get(&replica::audience::REFERENCE)
                    .ok_or("arg-malformed")
                    .and_then(|v| replica::effects::read_id(v).map_err(|_| "arg-malformed"))?;
                args.values.insert(k, Arg::Text(id));
            }
            // E14b: a slot of another thing, `[id, slot number]` (a seat on a bench of the hall): that thing and its
            // slot, numbered in its own entry, as the form runner reads the pair (`form_runner::args_in`).
            Value::Array(a) if matches!(a.as_slice(), [Value::Array(_), Value::Uint(_)]) => {
                let [id, Value::Uint(n)] = a.as_slice() else {
                    unreachable!("matched above")
                };
                let id = replica::effects::read_id(id).map_err(|_| "arg-malformed")?;
                if *n == 0 {
                    return Err("arg-malformed");
                }
                args.things.insert(k.clone(), id);
                args.slots.insert(k, *n);
            }
            _ => {
                args.things.insert(
                    k,
                    replica::effects::read_id(v).map_err(|_| "arg-malformed")?,
                );
            }
        }
    }
    Ok(args)
}

/// The event of the entry that names how a form's run ended (C2): field 1 the body, 2 how, by name; 8, a done act's
/// words when its move was made from afar (#5063).
/// The place on `top` (the open ground) that holds `thing`, for a sit by kind's words (#5152 follow-up): the innermost
/// node above it and below `top` that `look` shows as a place (a room or a place; a floor or a building is not one),
/// named by its id so the log holds no words and each reader's copy names it by its title, as `look` does. `None` for
/// a thing in no such place on `top` (a seat right on the open ground), or not in `tree`.
fn place_of(tree: &replica::tree::Tree, thing: Id, top: Id) -> Option<Id> {
    let node = |id: Id| tree.node(tree.handle(id)?);
    let mut at = node(thing)?.parent()?;
    for _ in 0..64 {
        if at == top {
            return None;
        }
        let n = node(at)?;
        let kind = replica::world_model::plain(n.kind().as_str());
        if kind.ends_with(":room") || kind.ends_with(":place") {
            return Some(at);
        }
        at = n.parent()?;
    }
    None
}

pub const FORM_ENDED: &str = "souls:act-ended";

/// The event of the entry a move writes when it starts, and when it ends (field 2: how, by name).
pub const MOVE_STARTED: &str = "souls:move-started";
pub const MOVE_ENDED: &str = "souls:move-ended";
/// How an act still going at its deadline ends (C8), and the move it drove with it.
pub const TIMED_OUT: &str = "act.timed-out";
/// What an act whose walk its deadline stopped says next (#6040), as `goal-unreachable` does
/// (`sim::unstick::UNREACHABLE_NEXT`).
pub const TIMED_OUT_NEXT: &str = "its walk had not arrived by the act's deadline; next: walk again, ask those in the way to make way, or walk by \
     another way";
/// How an act its own Soul stopped ends (#3705, a `souls:cancel` naming it), and the walk it drove with it.
pub const STOPPED: &str = "act.stopped";
/// How a crew's walk ends when one of its carriers is held up off its place (#5441, `Engine::held_up`): the walk
/// stops, the crew keeps holding its load, and the refusal names the carrier, how far, its place, what is in its way
/// and the next step.
pub const CREW_HELD_UP: &str = "souls:crew-held-up";
/// How a walk ends `done` short of its goal, as near as the crowd there allows (0.133 A2-4): the receipt is a done. Its
/// end says how far from its point it stood (field 7, mm) and the other body nearest that point there (field 11).
pub const DONE_SHORT: &str = "done.as-near-as-the-crowd-allows";
/// A walk done at a place moved off the point it was sent to (#5254): that point in a doorway's or a stair's clearance,
/// moved out to a walker's clearance of it (A3: [`sim::spots::CLEAR`], 0.7 m, round its ends, half that past its width
/// along its line), however far that is; or
/// off the ground a body stands on, within a walker's goal tolerance of it ([`crate::bodies::STOPPED_SHORT_MM`]). A walk
/// held off its point by a crowd is [`DONE_SHORT`] (A2-4) instead. Said as its end's word, with how far (field 7, mm)
/// and, for a passage, the thing it belongs to (field 9) and its kind (field 10: `doorway`, `stairs`, `ramp`, `ladder`
/// or `step`).
pub const GOAL_MOVED: &str = "walk.goal-moved";

/// A passage's kind as a walk's end names it (field 10, [`GOAL_MOVED`]).
fn passage_word(kind: sim::links::Kind) -> &'static str {
    use sim::links::Kind;
    match kind {
        Kind::Doorway => "doorway",
        Kind::Stairs => "stairs",
        Kind::Ramp => "ramp",
        Kind::Ladder => "ladder",
        Kind::Step => "step",
        _ => "passage",
    }
}

/// The event a form or gateway walk writes when planned (C20/C29): field 1 the body, 5 the act's
/// deadline, world time µs (its start plus its steps' span or planned route time). Its cause is the intent, so the
/// act's receipt names it.
pub const ACT_DEADLINE: &str = "souls:act-deadline";
/// A leave waits: every exit spot of the body's standing place is taken (#7472). Field 8 says what is in the way.
pub const WAY_OUT_BLOCKED: &str = "souls:way-out-blocked";

/// A progress answer waiting for its tick's end: its act, to whom, its actor and sequence, µs left and µs expected.
type Progress = (Id, Vec<Reply>, Actor, u64, Micros, Option<Micros>);

/// The answer's field of a progress answer that holds how long the act has left, µs ([`progress`]).
pub const LEFT: u64 = 5;

/// The answer's field of a progress answer that holds how long the act is expected to take, µs, when the world can
/// say (a walk: its route at its gait, with none of the deadline's margin; #6621). At most [`LEFT`].
pub const EXPECTED: u64 = 6;

/// A progress answer (C20, #3469): `{1: version, 2: {1: actor, 2: sequence, 3: 3, 4: intent id, 5: µs left, 6: µs
/// expected}}`, T10's accepted (`replica::intents::Answer::Accepted`) with how long the act has left until its
/// deadline and, for a walk, how long it is expected to take ([`EXPECTED`]). It is not the
/// act's answer: that follows, by the deadline, and a repeat is never given this one. Sent, with no block, with the
/// answers of the tick in which a form's run, a gateway walk's route or a gateway sit's, lie's or rise's move gets its
/// deadline (W11, #4087).
pub fn progress(
    version: &Value,
    actor: Actor,
    sequence: u64,
    intent: Id,
    left: Micros,
    expected: Option<Micros>,
) -> Vec<u8> {
    let mut answer = match (Answer::Accepted {
        actor,
        sequence,
        intent,
    })
    .to_value()
    {
        Value::Map(m) => m,
        _ => BTreeMap::new(),
    };
    answer.insert(LEFT, Value::Uint(u64::try_from(left).unwrap_or(0)));
    if let Some(e) = expected {
        answer.insert(EXPECTED, Value::Uint(u64::try_from(e).unwrap_or(0)));
    }
    encode(&Value::Map(
        [(1, version.clone()), (2, Value::Map(answer))].into(),
    ))
    .unwrap_or_default()
}

/// Whether `frame` is a progress answer ([`progress`]: accepted, with the µs left), which an act's own answer follows.
pub fn is_progress(frame: &[u8]) -> bool {
    progress_of(frame).is_some()
}

/// A progress answer's actor (its encoding) and sequence, which name its act; `None` for any other frame.
pub fn progress_of(frame: &[u8]) -> Option<(Vec<u8>, u64)> {
    let Value::Map(m) = decode(frame).ok()?.value else {
        return None;
    };
    let Some(Value::Map(a)) = m.get(&2) else {
        return None;
    };
    match (a.get(&1), a.get(&2), a.get(&3), a.get(&LEFT)) {
        (Some(actor), Some(Value::Uint(s)), Some(Value::Uint(3)), Some(Value::Uint(_))) => {
            Some((encode(actor).ok()?, *s))
        }
        _ => None,
    }
}

/// The backstop refusal of an intent holding a text that is not a name (#3765).
const TEXT_NOT_A_NAME: &str = "intent.text-not-a-name";

/// A join's look ([`JOIN_LOOK`]), when it carries one that is a look.
fn join_look(parameters: &BTreeMap<u64, Value>) -> Option<Vec<u8>> {
    let look = parameters.get(&JOIN_LOOK)?;
    skills::wear::look_params(&BTreeMap::from([(1, look.clone())]))
        .ok()
        .map(<[u8]>::to_vec)
}

/// An answered intent as its row logs it. The writer runs the reader's check (#3765): an intent holding a text that
/// is not a name, which every intake refuses first, is logged as its encoded bytes, never as a text the log's reader
/// refuses, and named.
fn logged_intent(intent: Value) -> Value {
    match replica::effects::not_a_name(&intent) {
        None => intent,
        Some(t) => {
            eprintln!(
                "worldd: an answered intent holds text-not-a-name {t:?}: logged as its bytes"
            );
            Value::Bytes(encode(&intent).unwrap_or_default())
        }
    }
}

fn name(s: &str) -> Name {
    Name::new(s).unwrap_or_else(|| Name::new("act.refused").expect("a name"))
}

/// An actor's encoded bytes, field 1 of the intent as received: the key of its sequences.
fn actor_key(bytes: &[u8]) -> Option<Vec<u8>> {
    match decode(bytes).ok()?.value {
        Value::Map(m) => encode(m.get(&1)?).ok(),
        _ => None,
    }
}

/// Whether a value holds words (T8's field 23) anywhere.
fn has_words(v: &Value) -> bool {
    match v {
        Value::Map(m) => m.contains_key(&23) || m.values().any(has_words),
        Value::Array(a) => a.iter().any(has_words),
        _ => false,
    }
}

/// The longest the edit checker waits for the bodies at a job's tick (S10, [`buildsafe::Moving::fresh`]) on a
/// free-running clock: 100 ms of the machine's time, whatever the world's tick length. Past that the job is refused
/// `edit.stale`, which its sender may try again, never checked on older bodies. Lockstep has no such bound: its
/// checker waits for the snapshot however long the tick takes, so the same inputs write the same log (S10c).
const FRESH_WAIT: Duration = Duration::from_millis(100);

/// The body an intent drives: the Soul's own, or the one a creator names.
fn body_of(intent: &Intent) -> Result<Id, &'static str> {
    match (intent.actor, intent.body) {
        (Actor::Soul(s), _) => Ok(s),
        (Actor::Creator(_), Some(b)) => Ok(b),
        _ => Err("intent.no-body"),
    }
}

/// One rank of an intent read as a form's act: its verb's form on its target node.
fn candidate(verb: &Name, target: &Option<Target>) -> Result<Candidate, &'static str> {
    match (verb.as_str().split_once(':'), target) {
        (Some((ns, form)), Some(Target::Node(this))) if ns != "souls" => Ok(Candidate {
            this: *this,
            form: form.to_owned(),
        }),
        _ => Err("intent.not-a-form-on-a-node"),
    }
}

/// The act the checkers take for an intent: its verb's form on its target, then each fallback's, in rank order.
/// A walk, a sit or a rise goes to the bodies instead ([`crate::bodies`], I4b); orders are B7's.
fn act_of(intent: &Intent, body: Id, id: u64, cause: Cause) -> Result<Act, &'static str> {
    let mut candidates = vec![candidate(&intent.verb, &intent.target)?];
    for f in &intent.fallbacks {
        candidates.push(candidate(&f.verb, &f.target)?);
    }
    Ok(Act {
        id,
        cause,
        actor: intent.actor,
        body,
        candidates,
        recheck: None,
        spot: None,
    })
}

/// A walk or a sit aimed at a described spot (selector 2 of I5's list, E2 #2709): `None` for any other intent, else
/// the act a checker resolves the spot for on its copy, or the spot's refusal by name.
fn spot_of(
    intent: &Intent,
    body: Result<Id, &'static str>,
    id: u64,
    cause: Cause,
) -> Option<Result<Act, &'static str>> {
    let target @ Target::Selector(SPOT, _) = intent.target.as_ref()? else {
        return None;
    };
    let sit = match intent.verb.as_str().split_once(':') {
        Some((ns, "sit")) if ns != "souls" => true,
        Some((ns, "walk")) if ns != "souls" => false,
        _ => return None,
    };
    Some(Spot::read(target).map_err(|r| r.name).and_then(|spot| {
        Ok(Act {
            id,
            cause,
            actor: intent.actor,
            body: body?,
            candidates: Vec::new(),
            recheck: None,
            spot: Some(Box::new(SpotAct {
                sit,
                spot,
                resolved: None,
            })),
        })
    }))
}

/// One rank of a sit list that holds a sit by kind (#3178): a form on a node, or the kind's selector, whose seat is
/// bound at its turn ([`Clock::start_ranked`]); or a bare act word (#7290), a form named with no target, which goes to
/// the nearest thing that offers it and whose own start admits the body.
enum Rank {
    Named(Id, String),
    Kind(Selector),
    Offered(String),
}

/// Keeps of each body's newest intent taken (#8276) only what a list may still read: none with no list open, else
/// those from the oldest list's blocked tick on, of bodies still here.
fn keep_taken(taken: &mut BTreeMap<Id, (Id, i64)>, oldest: Option<i64>, here: impl Fn(Id) -> bool) {
    match oldest {
        None => taken.clear(),
        Some(t) => taken.retain(|b, (_, at)| *at >= t && here(*b)),
    }
}

/// How far an act that names several alternatives has got (#8276), kept with its open intent: which is started next,
/// and why each before it failed. Not logged, as no open intent is: after a restart the list sent again begins anew.
#[derive(Default)]
struct Listed {
    next: usize,
    failed: Vec<(Candidate, Refusal)>,
    /// The tick the last of them ended blocked in.
    blocked: i64,
}

impl Listed {
    /// The whole list's refusal, once a walk of it was blocked and none is left: the first alternative's reason and
    /// words, then each other by its form and thing with its reason, the first's words cut to make room.
    fn refusal(&self) -> Option<Refusal> {
        let ((_, first), others) = self.failed.split_first()?;
        let others: Vec<String> = others
            .iter()
            .map(|(c, r)| {
                format!(
                    "{} {}: {}",
                    c.form,
                    replica::world_model::show(c.this),
                    r.name
                )
            })
            .collect();
        let others = match others.is_empty() {
            true => String::new(),
            false => format!("; then tried {}", others.join(", ")),
        };
        // Cut whole clauses only (`; ` apart), so no id or `next:` step is left half said; a first clause longer than
        // the room alone is cut at a word, ending "…".
        let room = replica::intents::DETAIL_MOST.saturating_sub(others.len());
        let mut detail = String::new();
        for clause in first.detail.split("; ") {
            let more = if detail.is_empty() {
                clause.len()
            } else {
                clause.len() + 2
            };
            if detail.len() + more > room {
                if detail.is_empty() {
                    let end = "…";
                    let mut cut = 0;
                    for (at, c) in clause.char_indices() {
                        if at + c.len_utf8() + end.len() > room {
                            break;
                        }
                        if c == ' ' {
                            cut = at;
                        }
                    }
                    if cut > 0 {
                        detail = format!("{}{end}", &clause[..cut]);
                    }
                }
                break;
            }
            if !detail.is_empty() {
                detail.push_str("; ");
            }
            detail.push_str(clause);
        }
        detail.push_str(&others);
        Some(Refusal {
            name: first.name,
            detail: detail.trim_start_matches("; ").to_owned(),
        })
    }
}

/// How many of the nearest things that offer a bare act word are tried, nearest first, before it is refused (#7290).
const OFFERED_TRIES: usize = 8;
/// How many of the nearest things that offer a bare act word its refusal names (#7290).
const OFFERED_NAMED: usize = 3;

/// A bare act word (#7290): a form (`eden:sit`, `eden:eat`) with no target and no fallbacks, which no other reading
/// takes (not a walk or a rise, not one of the engine's own acts, not a set-down): its form's name, else `None`.
fn bare_form(intent: &Intent) -> Option<String> {
    if intent.target.is_some() || !intent.fallbacks.is_empty() {
        return None;
    }
    let verb = intent.verb.as_str();
    if engine::Verb::of(verb).is_some() || verb == crate::setdown::VERB {
        return None;
    }
    match verb.split_once(':') {
        Some((ns, form))
            if ns != "souls" && !matches!(form, "walk" | "rise") && !form.is_empty() =>
        {
            Some(form.to_owned())
        }
        _ => None,
    }
}

/// A sit by kind (#3178) at any rank: a sit (`eden:sit`) aimed at I5's free-slot selector (selector 1, any free slot
/// of a kind in a node), as the head or a fallback of a sit. `None` when no rank is one, or the head is not a sit (a
/// walk, an engine act, another form: read as before), else every rank in order, the head first: a selector, or a
/// form on a node as [`act_of`] reads it; or the first rank's refusal by name (`selector-not-a-record`, ...,
/// `intent.not-a-form-on-a-node`). A selector's seat is then bound for the head's own sit form.
fn kind_sit(intent: &Intent) -> Option<Result<Vec<Rank>, &'static str>> {
    let ranks = std::iter::once((&intent.verb, &intent.target))
        .chain(intent.fallbacks.iter().map(|f| (&f.verb, &f.target)));
    let kind = |verb: &Name, target: &Option<Target>| match (verb.as_str().split_once(':'), target)
    {
        (Some((ns, "sit")), Some(t @ Target::Selector(FREE_SLOT, _))) if ns != "souls" => {
            Some(Selector::read(t).map_err(|r| r.name))
        }
        _ => None,
    };
    let sits = matches!(intent.verb.as_str().split_once(':'), Some((ns, "sit")) if ns != "souls");
    if !sits || !ranks.clone().any(|(v, t)| kind(v, t).is_some()) {
        return None;
    }
    Some(
        ranks
            .map(|(v, t)| match kind(v, t) {
                Some(s) => s.map(Rank::Kind),
                None => candidate(v, t).map(|c| Rank::Named(c.this, c.form)),
            })
            .collect(),
    )
}

/// The world's entry at `now` that takes `link` down at `node`, in the link's own audience; none when it is gone.
fn taken_down(tree: &replica::tree::Tree, node: Id, link: Id, now: Micros) -> Option<Effect> {
    let (_, _, _, audience) = tree.link(link)?;
    Some(Effect {
        envelope: Envelope {
            sequence: 0,
            at: now,
            cause: Cause::World,
            actor: Actor::World,
            audience,
            node,
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Unlink { link },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    })
}

/// Binds a resolved spot once, at commit (`sim::commit::spot`): a slot is sat in (or walked to), a thing or a point
/// is walked to, as N9's target in the frame of the node it stands in. Refused by the checker's name.
fn bind_spot(s: Box<SpotAct>, body: Id, actor: Actor) -> Result<Asked, String> {
    let r = s
        .resolved
        .ok_or("spot.unresolved")?
        .map_err(|r| r.name.to_owned())?;
    let ask = match (spot::once(&r), s.sit, r.answer) {
        (Bound::Slot { thing, .. }, true, _) | (_, true, Answered::Thing { thing, .. }) => {
            Ask::Sit { thing }
        }
        (Bound::Slot { thing, .. }, false, _) => Ask::Walk {
            node: thing,
            point: None,
            gait: None,
        },
        (Bound::Stand(t), false, _) => Ask::Walk {
            node: t.node,
            point: Some(t.point()),
            gait: None,
        },
        (Bound::Stand(_), true, _) => return Err("spot.not-a-slot".into()),
    };
    Ok(Asked {
        body,
        actor,
        ask,
        fallbacks: Vec::new(),
    })
}

impl Clock {
    fn version(&self) -> Value {
        Version {
            lineage: self.lineage,
            zone: self.zone,
            epoch: self.epoch,
            sequence: self.replica.version(),
        }
        .to_value()
    }

    fn frame(&self, answer: &Answer) -> Vec<u8> {
        encode(&Value::Map(
            [(1, self.version()), (2, answer.to_value())].into(),
        ))
        .unwrap_or_default()
    }

    fn refusal(&self, actor: Actor, sequence: u64, reason: &str) -> Answer {
        Answer::Refused {
            actor,
            sequence,
            reason: name(reason),
            now: self.version(),
            changed: Vec::new(),
            op: None,
            detail: None,
        }
    }

    /// A refusal with its detail, the words that say why (`together.too-far`: how far apart, how far it reaches).
    fn refused(&self, actor: Actor, sequence: u64, r: &Refusal) -> Answer {
        Answer::Refused {
            actor,
            sequence,
            reason: name(r.name),
            now: self.version(),
            changed: Vec::new(),
            op: None,
            detail: replica::intents::answer_detail(&r.detail),
        }
    }

    /// An edit's refusal: its name, and the operation that failed by its place in the batch.
    fn edit_refusal(&self, actor: Actor, sequence: u64, r: &Refused) -> Answer {
        Answer::Refused {
            actor,
            sequence,
            reason: name(r.name),
            now: self.version(),
            changed: Vec::new(),
            op: r.op.map(|o| o as u64),
            detail: replica::intents::answer_detail(&r.detail),
        }
    }

    /// Records an answer: kept for repeats, logged with the tick, sent after the tick's sync.
    fn answered(
        &mut self,
        key: Vec<u8>,
        sequence: u64,
        id: Option<Id>,
        intent: Option<Value>,
        answer: &Answer,
        (waiters, stamps): (Vec<Reply>, Stamps),
    ) {
        let frame = self.frame(answer);
        self.sequences.answered(&key, sequence, frame.clone());
        // #8311: a reopened act refused before it opened is answered under its id.
        let id = match self.reopening.take() {
            Some((k, s, reopened)) if k == key && s == sequence => id.or(Some(reopened)),
            other => {
                self.reopening = other;
                id
            }
        };
        if let Some(id) = id {
            self.receipts.ended(id);
            self.pending_setdowns.remove(&id);
            self.opened.remove(&id);
        }
        let mut row = BTreeMap::from([
            (1, Value::Bytes(key)),
            (2, Value::Uint(sequence)),
            (4, Value::Bytes(frame.clone())),
        ]);
        if let Some(id) = id {
            row.insert(3, id.to_value());
        }
        if let Some(i) = intent {
            row.insert(5, logged_intent(i));
        }
        self.rows.push(Value::Map(row));
        self.replies.push((waiters, frame, stamps));
    }

    /// [`Clock::answered`], or with `check` (a check-only edit, #8271) to its asker alone: no log row and no kept
    /// answer, so the log stands as if it was never sent (a repeat is checked again). Its intent id, and the ids
    /// reserved for its places, come from its own counter ([`CHECK_IDS`]), never the world's.
    #[allow(clippy::too_many_arguments)]
    fn answered_as(
        &mut self,
        check: bool,
        key: Vec<u8>,
        sequence: u64,
        id: Option<Id>,
        intent: Option<Value>,
        answer: &Answer,
        (waiters, stamps): (Vec<Reply>, Stamps),
    ) {
        if !check {
            return self.answered(key, sequence, id, intent, answer, (waiters, stamps));
        }
        if let Some(id) = id {
            self.receipts.ended(id);
        }
        let frame = self.frame(answer);
        self.replies.push((waiters, frame, stamps));
    }

    /// Withdraw a placement before answering it. A map already with the checker can arrive later.
    fn stop_put(&mut self, id: Id, now: Micros) {
        if self.pending_setdowns.contains_key(&id)
            && let Some(e) = self.engine.as_mut()
        {
            e.stop_put(id, self.replica.tree(), now);
        }
    }

    /// Ends open act `id` with `answer`.
    fn end(&mut self, id: Id, answer: impl FnOnce(&Clock) -> Answer) {
        let Some(o) = self.open.remove(&id) else {
            return;
        };
        self.walks.remove(&id);
        self.chosen.remove(&id);
        self.listed.remove(&id);
        self.in_flight.remove(&(o.key.clone(), o.sequence));
        self.deadlines.close(o.body, id);
        self.progress.retain(|p| p.0 != id);
        // A kept leave's row goes with its answer, however the request ends.
        if self.engine.as_ref().is_some_and(|e| e.leave_kept(id)) {
            self.ended_leaves.push(id);
        }
        if let Some(m) = &self.measures {
            if o.stamps.0[2].is_none() {
                m.ended_unchecked(id.counter());
            }
            m.left_tick(id.counter());
        }
        let a = answer(self);
        self.answered_as(
            o.check,
            o.key,
            o.sequence,
            Some(id),
            Some(o.intent),
            &a,
            (o.waiters, o.stamps),
        );
    }

    /// Seals the tree if the world changed since the last seal (the roots file, R5b's relay test).
    fn seal(&mut self) {
        if !self.unsealed {
            return;
        }
        if let Ok(sealed) = self.replica.seal() {
            if self.checkpoints.is_some() {
                self.fresh.extend(sealed.nodes);
            }
            self.unsealed = false;
        }
    }

    fn arrival(&mut self, bytes: &[u8], reply: Reply, stamps: Stamps, now: Micros) {
        self.arrival_as(bytes, None, reply, stamps, now);
    }

    /// An intent's arrival, numbered under `key` when given (the directory's, W11b), else its actor's. A check-only
    /// edit's ids are taken from [`Clock::check_next`], never the world's (#8271).
    fn arrival_as(
        &mut self,
        bytes: &[u8],
        key: Option<Vec<u8>>,
        reply: Reply,
        stamps: Stamps,
        now: Micros,
    ) {
        self.arrival_taken(bytes, key, reply, stamps, now);
        if self.checking {
            std::mem::swap(&mut self.next_intent, &mut self.check_next);
            self.checking = false;
        }
    }

    fn arrival_taken(
        &mut self,
        bytes: &[u8],
        key: Option<Vec<u8>>,
        reply: Reply,
        stamps: Stamps,
        now: Micros,
    ) {
        let mut intent = match Intent::read(bytes) {
            Ok(i) => i,
            Err(r) => {
                let f = self.frame(&Answer::Unread {
                    reason: name(r.name),
                });
                self.replies.push((vec![reply], f, stamps));
                return;
            }
        };
        let Some(key) = key.or_else(|| actor_key(bytes)) else {
            return;
        };
        let (actor, sequence) = (intent.actor, intent.sequence);
        // #8271: a creator's edit marked check only: answered to its asker alone, refused or not ([`Clock::answered_as`]).
        // #8862: so is the question which edits the world still keeps for undo.
        let edits = intent.verb.as_str() == edit::wire::VERB;
        let kept = edits
            .then(|| edit::wire::kept_asked(&intent.parameters))
            .flatten();
        let check =
            edits && (kept.is_some() || edit::wire::check_only(&intent.parameters) == Ok(true));
        if check {
            std::mem::swap(&mut self.next_intent, &mut self.check_next);
            self.checking = true;
        }
        // Sent again while still open (a gateway's resend after a reconnect): answered once, to both.
        if let Some(id) = self.in_flight.get(&(key.clone(), sequence)) {
            if let Some(o) = self.open.get_mut(id) {
                o.waiters.push(reply);
            }
            return;
        }
        match self.sequences.seen(&key, sequence) {
            Seen::Kept(f) => return self.replies.push((vec![reply], f, stamps)),
            Seen::Stale => {
                let f = self.frame(&self.refusal(actor, sequence, "intent.stale-seq"));
                return self.replies.push((vec![reply], f, stamps));
            }
            Seen::Fresh => {}
        }
        // #8271: a check-only edit from anyone but a creator is refused here, before a Soul's act asks for its birth or
        // wakes its body: a check writes nothing.
        if check && !matches!(actor, Actor::Creator(_)) {
            let a = self.refusal(actor, sequence, "edit.not-the-creator");
            return self.answered_as(check, key, sequence, None, None, &a, (vec![reply], stamps));
        }
        // #8862: read from memory and answered at once, to the world's creator alone.
        if let Some(before) = kept {
            let a = match self.creator.is(actor) {
                Some(true) => {
                    let (edits, older) = self.history.told(before, edit::kept::EDITS_MOST);
                    Answer::Kept {
                        actor,
                        sequence,
                        edits,
                        older,
                    }
                }
                Some(false) => self.refusal(actor, sequence, "edit.not-the-creator"),
                None => self.refusal(actor, sequence, "edit.creator-not-read-yet"),
            };
            return self.answered_as(check, key, sequence, None, None, &a, (vec![reply], stamps));
        }
        // A Soul with no body here waits for its birth (C3); a leave has nothing to retire.
        if let Some(soul) = self.unborn(&intent) {
            if intent.verb.as_str() == LEAVE {
                let a = self.refusal(actor, sequence, "soul-not-embodied");
                return self.answered_as(
                    check,
                    key,
                    sequence,
                    None,
                    None,
                    &a,
                    (vec![reply], stamps),
                );
            }
            // A Soul its owner retired is never born again (W11b).
            if self
                .directory
                .as_ref()
                .is_some_and(|(d, _)| d.retired.contains(&soul))
            {
                let a = self.refusal(actor, sequence, "soul-retired");
                return self.answered_as(
                    check,
                    key,
                    sequence,
                    None,
                    None,
                    &a,
                    (vec![reply], stamps),
                );
            }
            // A join's look that is not one (#7565): refused by name, never dropped.
            if intent.verb.as_str() == JOIN
                && intent.parameters.contains_key(&JOIN_LOOK)
                && join_look(&intent.parameters).is_none()
            {
                let a = self.refusal(actor, sequence, "look.malformed");
                return self.answered_as(
                    check,
                    key,
                    sequence,
                    None,
                    None,
                    &a,
                    (vec![reply], stamps),
                );
            }
            if let Some(l) = self.life.as_mut() {
                let entry = l.entry;
                // Refused `soul-embodied` only when a birth is already waiting: this intent waits with it.
                let _ = l.life.ask(Birth {
                    soul,
                    entry,
                    asked: now,
                });
                l.unborn.push((soul, bytes.to_vec(), reply, stamps));
            }
            return;
        }
        if let Some(f) = self.arrivals.as_mut() {
            // One write per line, unbuffered, so a killed world leaves every line it took.
            let hex: String = key.iter().map(|b| format!("{b:02x}")).collect();
            // A reflex (#3764) is named: its Soul's client sent it, not its agent.
            let reflex = if intent.reflex { " reflex" } else { "" };
            let _ = f.write_all(format!("{hex} {sequence}{reflex}\n").as_bytes());
        }
        if intent.verb.as_str() == skills::wear::VERB {
            return self.wear(&intent, key, (reply, stamps), now);
        }
        if intent.verb.as_str() == skills::wear::LOOK_VERB {
            return self.look(&intent, key, (reply, stamps), now);
        }
        let mut value = intent.to_value();
        keep_arg_names(&mut value);
        // Every text the intent would be logged with must be a name the log's reader takes (#3765). A malformed word
        // (an act's `sit_down:undefined`, a form argument, an edit's or a set-down's) is a backstop: the intent's own
        // checks keep their names, and one that passes them all is refused `intent.text-not-a-name` where it would be
        // taken, before anything is written, logged without its intent. Words are bytes (T8), so none is a text.
        let unnamed = replica::effects::not_a_name(&value).is_some();
        let form = words::form(&intent);
        // A turn into an activity is its members' alone: refused before its words are kept when the speaker is not one.
        let mut members = BTreeSet::new();
        if let words::Form::Members(activity) = form {
            match self
                .body_of(&intent)
                .and_then(|b| words::members(self.replica.tree(), activity, b))
            {
                Ok(m) => members = m,
                Err(reason) => {
                    let a = self.refusal(actor, sequence, reason);
                    return self.answered_as(
                        check,
                        key,
                        sequence,
                        None,
                        None,
                        &a,
                        (vec![reply], stamps),
                    );
                }
            }
        }
        // #8719: a line said to what is no body is refused before its words are kept too, by one name whatever it is.
        if let Err(reason) = words::to_a_body(self.replica.tree(), form, &intent) {
            let reason = if unnamed { TEXT_NOT_A_NAME } else { reason };
            let a = self.refusal(actor, sequence, reason);
            return self.answered_as(check, key, sequence, None, None, &a, (vec![reply], stamps));
        }
        let mut kept = Vec::new();
        // #8271: a check-only edit writes nothing, so it keeps no words: one that carries some is refused by name.
        if check && has_words(&value) {
            let a = self.refusal(actor, sequence, CHECK_WORDS);
            return self.answered_as(check, key, sequence, None, None, &a, (vec![reply], stamps));
        }
        if has_words(&value) {
            // The words go to the store and the intent is logged with their references (V1b); refused, it is logged
            // without its intent.
            // A creator's edit with no body (#3699: an event's words) keeps them for everyone, as its author. Words a
            // form writes into a field everyone reads are everyone's (#3712).
            let author = match (self.body_of(&intent), intent.actor) {
                (Ok(b), _) => {
                    let public =
                        match (form, &intent.target) {
                            (words::Form::Other, Some(Target::Node(node))) => self
                                .forms
                                .public_words(self.replica.tree(), *node, intent.verb.as_str()),
                            _ => false,
                        };
                    let audience = match public {
                        true => Audience::Everyone,
                        false => words::audience(form, b),
                    };
                    Ok((b, audience))
                }
                (Err(_), Actor::Creator(c)) => Ok((c, Audience::Everyone)),
                (Err(e), _) => Err(e),
            };
            let r = author.and_then(|(b, seen_by)| {
                words::keep(value, &self.text, seen_by, b, &mut kept).map_err(|r| r.name)
            });
            value = match r {
                Ok(v) => v,
                Err(reason) => {
                    let a = self.refusal(actor, sequence, reason);
                    return self.answered_as(
                        check,
                        key,
                        sequence,
                        None,
                        None,
                        &a,
                        (vec![reply], stamps),
                    );
                }
            };
            // The edit is read from the intent as logged, so it holds the words' references, never their bytes.
            if matches!(intent.actor, Actor::Creator(_)) {
                let read = encode(&value)
                    .map_err(|_| "intent.unread")
                    .and_then(|b| Intent::read(&b).map_err(|r| r.name));
                match read {
                    Ok(i) => intent = i,
                    Err(reason) => {
                        let a = self.refusal(actor, sequence, reason);
                        return self.answered_as(
                            check,
                            key,
                            sequence,
                            None,
                            None,
                            &a,
                            (vec![reply], stamps),
                        );
                    }
                }
            }
        }
        if expired(intent.expiry, now) {
            let a = self.refusal(actor, sequence, "intent.expired");
            return self.answered_as(
                check,
                key,
                sequence,
                None,
                Some(value),
                &a,
                (vec![reply], stamps),
            );
        }
        // #8311: an act a restart found open, never answered, is taken again under the id it had: the same bytes only.
        // Another request under its key and sequence is refused `intent-key-reused`, as a form's is, and never takes
        // that id. One refused after taking it is answered under it ([`Clock::reopening`]), so its receipt ends.
        let reopened = match check {
            true => None,
            false => self.reopened.remove(&(key.clone(), sequence)),
        };
        if let Some(r) = &reopened
            && r.digest != replica::ids::sha256(bytes)
        {
            let a = self.refused(
                actor,
                sequence,
                &Refusal {
                    name: "intent-key-reused",
                    detail: replica::world_model::show(r.id),
                },
            );
            return self.answered(key, sequence, None, Some(value), &a, (vec![reply], stamps));
        }
        let reopened = reopened.map(|r| r.id);
        self.reopening = reopened.map(|id| (key.clone(), sequence, id));
        let Some(id) = reopened.or_else(|| Id::new(self.lineage, self.next_intent)) else {
            let a = self.refusal(actor, sequence, "intent.ids-exhausted");
            return self.answered_as(
                check,
                key,
                sequence,
                None,
                Some(value),
                &a,
                (vec![reply], stamps),
            );
        };
        // B16: an agent's act (never a reflex, #3764) wakes a body the wind-down holds, on this tick; the act then runs.
        if let (true, Ok(body)) = (intent.agent_act(), self.body_of(&intent))
            && let Some(b) = self.bodies.as_mut()
        {
            b.agent_acted(body, now);
            // #5774: and ends the away step off's hold on its links (its step back is dropped in `agent_acted`).
            self.forms.acted(body);
        }
        // A leave retires the Soul's body (C3).
        if let (Actor::Soul(soul), true) =
            (actor, intent.verb.as_str() == LEAVE && self.life.is_some())
        {
            if unnamed {
                let a = self.refusal(actor, sequence, TEXT_NOT_A_NAME);
                return self.answered_as(
                    check,
                    key,
                    sequence,
                    None,
                    None,
                    &a,
                    (vec![reply], stamps),
                );
            }
            return self.leave(
                soul,
                id,
                (key, sequence, value),
                &intent,
                (reply, stamps),
                now,
            );
        }
        // A say, a whisper or a describe writes its entry now and is answered after its tick's sync (V1b).
        if form != words::Form::Other {
            let entry = match self.body_of(&intent) {
                Ok(b) if self.replica.node(b).is_some() => {
                    let env = words::envelope(self.replica.version(), now, id, actor, b);
                    words::entry(form, &value, &kept, b, members, env)
                }
                Ok(_) => Some(Err("intent.no-body")),
                Err(e) => Some(Err(e)),
            };
            if let Some(entry) = entry {
                if unnamed && entry.is_ok() {
                    let a = self.refusal(actor, sequence, TEXT_NOT_A_NAME);
                    return self.answered_as(
                        check,
                        key,
                        sequence,
                        None,
                        None,
                        &a,
                        (vec![reply], stamps),
                    );
                }
                let reason = match entry {
                    Ok(e) => {
                        // A private turn's public record goes in the same part (#3775).
                        let public = words::public_record(form, &e);
                        let all = std::iter::once(e).chain(public).collect();
                        self.write_all(all).err().map(|r| r.name)
                    }
                    Err(r) => Some(r),
                };
                let a = match reason {
                    None => {
                        self.next_intent += 1;
                        Answer::Receipt {
                            actor,
                            sequence,
                            intent: id,
                            entries: self.receipts.entries(id).to_vec(),
                            names: BTreeMap::new(),
                        }
                    }
                    Some(r) => self.refusal(actor, sequence, r),
                };
                let id = matches!(a, Answer::Receipt { .. }).then_some(id);
                return self.answered_as(
                    check,
                    key,
                    sequence,
                    id,
                    Some(value),
                    &a,
                    (vec![reply], stamps),
                );
            }
        }
        // #3705 (today's `stop`): a cancel naming an open act of the same actor ends it where the body stands, as its
        // deadline would: a walk stops in this tick (`act.stopped`), a form's run is left, and a sit, a lie or a rise,
        // short, runs to its end. The cancel is answered with a receipt and recorded as an input, so a replay agrees.
        if intent.verb.as_str() == "souls:cancel"
            && let Some((&open, o)) = self
                .open
                .iter()
                .find(|(_, o)| o.actor == actor && Some(o.sequence) == intent.replaces)
        {
            let (stopped, body) = (o.sequence, o.body);
            // E14b: stopped after its form sat the body on another thing's seat and linked it, it is still seated.
            let how = match self
                .forms
                .still_seated(self.replica.tree(), self.bodies.as_ref(), body)
            {
                true => acts::STILL_SEATED,
                false => STOPPED,
            };
            let cut = self.bodies.as_mut().and_then(|b| b.cancel(open));
            self.forms.leave(
                self.replica.tree(),
                self.bodies.as_mut(),
                body,
                Some(open),
                now,
            );
            if cut == Some(Cut::Stopped) {
                self.note(open, MOVE_ENDED, Some(STOPPED), now);
            }
            if cut != Some(Cut::Finishing) {
                self.stop_put(open, now);
                self.end(open, |c| c.refusal(actor, stopped, how));
            }
            self.next_intent += 1;
            self.inputs.push(Input::Intent {
                id,
                soul: body,
                verb: intent.verb.clone(),
                words: None,
            });
            let a = Answer::Receipt {
                actor,
                sequence,
                intent: id,
                entries: Vec::new(),
                names: BTreeMap::new(),
            };
            return self.answered(
                key,
                sequence,
                Some(id),
                Some(value),
                &a,
                (vec![reply], stamps),
            );
        }
        // #5373: bound while loaded, a carrier's walk that does not name its crew, its own standing order, and any
        // act not the crew's own are refused `in-a-crew` (`Engine::bound`); a cancel is always taken. An edit drives
        // no body.
        let at = match &intent.target {
            Some(Target::Node(n)) => Some(*n),
            _ => None,
        };
        if intent.verb.as_str() != "souls:cancel"
            && !matches!(intent.kind(), Ok(Kind::Edit))
            && let Ok(body) = self.body_of(&intent)
            && let Some(r) = self.engine.as_ref().and_then(|e| {
                e.bound(
                    self.replica.tree(),
                    body,
                    intent.verb.as_str(),
                    at,
                    &intent.parameters,
                )
            })
        {
            let a = self.refused(actor, sequence, &r);
            return self.answered_as(
                check,
                key,
                sequence,
                None,
                Some(value),
                &a,
                (vec![reply], stamps),
            );
        }
        // Standing orders are accepted once and recorded now; their later inputs and named ends are logged.
        if matches!(intent.kind(), Ok(Kind::Order)) || intent.verb.as_str() == "souls:cancel" {
            let result = self
                .body_of(&intent)
                .map_err(|name| Refusal {
                    name,
                    detail: String::new(),
                })
                .and_then(|body| match self.bodies.as_mut() {
                    Some(_) if unnamed => Err(Refusal {
                        name: TEXT_NOT_A_NAME,
                        detail: String::new(),
                    }),
                    Some(b) => crate::orders::accept(b, &intent, body, id, now),
                    None => Err(Refusal {
                        name: "orders-off",
                        detail: String::new(),
                    }),
                });
            let effects = self
                .bodies
                .as_mut()
                .map(|b| std::mem::take(&mut b.orders.log))
                .unwrap_or_default();
            let result = result.and_then(|()| self.write_all(effects));
            let answer = match result {
                Ok(()) => {
                    self.next_intent += 1;
                    self.inputs.push(Input::Intent {
                        id,
                        soul: self.body_of(&intent).unwrap_or(self.zone),
                        verb: intent.verb.clone(),
                        words: None,
                    });
                    Answer::Receipt {
                        actor,
                        sequence,
                        intent: id,
                        entries: self.receipts.entries(id).to_vec(),
                        names: BTreeMap::new(),
                    }
                }
                Err(r) => self.refused(actor, sequence, &r),
            };
            let accepted = matches!(answer, Answer::Receipt { .. }).then_some(id);
            return self.answered(
                key,
                sequence,
                accepted,
                Some(value),
                &answer,
                (vec![reply], stamps),
            );
        }
        // A sit by kind (#3178) is a seat's own form, its seat bound when it starts.
        let mut by_kind = match self.bodies {
            Some(_) => {
                kind_sit(&intent).or_else(|| bare_form(&intent).map(|f| Ok(vec![Rank::Offered(f)])))
            }
            None => None,
        };
        // A move goes to the bodies when the world has them (I4b); anything else is a form's act.
        let moved = match self.bodies {
            Some(_) if by_kind.is_some() => None,
            Some(_) if !self.forms.fixture_sit(self.replica.tree(), &intent) => self
                .body_of(&intent)
                .ok()
                .and_then(|b| bodies::read(&intent, b)),
            _ => None,
        };
        let spotted = match self.bodies {
            Some(_) => spot_of(
                &intent,
                self.body_of(&intent),
                id.counter(),
                Cause::Intent(id),
            ),
            None => None,
        };
        let verb = engine::Verb::of(intent.verb.as_str());
        let taken = match (spotted, moved, verb, intent.kind()) {
            _ if by_kind.is_some() => match by_kind.as_ref().map(Result::as_ref) {
                Some(Err(r)) => Err(*r),
                _ => self.body_of(&intent).map(|body| {
                    Taken::Form(Act {
                        id: id.counter(),
                        cause: Cause::Intent(id),
                        actor,
                        body,
                        candidates: Vec::new(),
                        recheck: None,
                        spot: None,
                    })
                }),
            },
            (Some(a), _, _, _) => a.map(Taken::Form),
            (None, Some(m), _, _) => m.map(Taken::Move),
            // The engine's own acts (C2): activities, offers and carrying, by verb.
            (None, None, Some(v), _) => self.body_of(&intent).map(|body| {
                Taken::Engine(engine::Act {
                    id,
                    soul: match actor {
                        Actor::Soul(s) => s,
                        _ => body,
                    },
                    body,
                    verb: v,
                    target: match &intent.target {
                        Some(Target::Node(n)) => Some(*n),
                        _ => None,
                    },
                    params: intent.parameters.clone(),
                })
            }),
            // An edit (G1b): checked off the clock thread, committed at a tick through `sim::edit`.
            (None, None, None, Ok(Kind::Edit)) => {
                match (self.editing, edit::wire::asked(&intent.parameters)) {
                    (false, _) => Err("edit.not-the-creator"),
                    (true, Ok(edit::wire::Asked::Undo)) => Ok(Taken::Undo(false)),
                    (true, Ok(edit::wire::Asked::Redo)) => Ok(Taken::Undo(true)),
                    (true, Ok(edit::wire::Asked::Batch(_, step))) => {
                        match edit::wire::edit_of(&intent, id) {
                            Some(e) => {
                                if let Some((build, name)) = step {
                                    self.steps.insert(id, sim::edit::undo::Step { build, name });
                                }
                                Ok(Taken::Edit(e))
                            }
                            None => Err("intent.not-an-edit"),
                        }
                    }
                    // The kept edits' question was answered as it came (#8862).
                    (true, Ok(edit::wire::Asked::Kept(_)) | Err(_)) => Err("intent.not-an-edit"),
                }
            }
            // A Soul puts its held thing down (E4, #3604): checked off the clock thread, committed at a tick.
            (None, None, None, _) if intent.verb.as_str() == crate::setdown::VERB => {
                match (&self.edits, self.body_of(&intent)) {
                    (None, _) => Err("setdown-off"),
                    (Some(_), Err(e)) => Err(e),
                    (Some(_), Ok(body)) => {
                        crate::setdown::read(&intent, id, body, self.replica.version(), now)
                            .map(Taken::SetDown)
                    }
                }
            }
            (None, None, None, _) => self.body_of(&intent).and_then(|body| {
                act_of(&intent, body, id.counter(), Cause::Intent(id)).map(Taken::Form)
            }),
        };
        let taken = match taken {
            Ok(t) => t,
            Err(reason) => {
                let a = self.refusal(actor, sequence, reason);
                return self.answered_as(
                    check,
                    key,
                    sequence,
                    None,
                    Some(value),
                    &a,
                    (vec![reply], stamps),
                );
            }
        };
        let form_args = if matches!(&taken, Taken::Form(a) if self.bodies.is_some() && a.spot.is_none())
        {
            match thing_args(&value) {
                Ok(args) => args,
                Err(reason) => {
                    let a = self.refusal(actor, sequence, reason);
                    return self.answered_as(
                        check,
                        key,
                        sequence,
                        None,
                        None,
                        &a,
                        (vec![reply], stamps),
                    );
                }
            }
        } else {
            acts::Args::default()
        };
        // #7246: a form's put that names a place, not a slot (a body's `put thing=.. at=..`), is the set-down E4
        // checks, taken here as `hands:set-down` is: the same check, the same commit, one receipt.
        let set_down = match &taken {
            Taken::Form(a) if self.bodies.is_some() && a.spot.is_none() => {
                a.candidates.first().and_then(|c| {
                    self.forms
                        .set_down_of(self.replica.tree(), c.this, &c.form, &form_args)
                })
            }
            _ => None,
        };
        let taken = match (set_down, taken) {
            (None, taken) => taken,
            (Some(Err(reason)), _) => {
                let a = self.refusal(actor, sequence, reason);
                return self.answered_as(
                    check,
                    key,
                    sequence,
                    None,
                    None,
                    &a,
                    (vec![reply], stamps),
                );
            }
            (Some(Ok(_)), _) if self.edits.is_none() => {
                let a = self.refusal(actor, sequence, "setdown-off");
                return self.answered_as(
                    check,
                    key,
                    sequence,
                    None,
                    None,
                    &a,
                    (vec![reply], stamps),
                );
            }
            (Some(Ok((thing, word, anchor))), Taken::Form(a)) => {
                Taken::SetDown(crate::setdown::Ask {
                    id,
                    soul: match intent.actor {
                        Actor::Soul(s) => s,
                        _ => a.body,
                    },
                    body: a.body,
                    thing,
                    word,
                    anchor,
                    facing: replica::kinds::place::Facing::AsItWas,
                    planned: self.replica.version(),
                    at: now,
                })
            }
            (Some(Ok(_)), taken) => taken,
        };
        if unnamed {
            let a = self.refusal(actor, sequence, TEXT_NOT_A_NAME);
            return self.answered_as(check, key, sequence, None, None, &a, (vec![reply], stamps));
        }
        let body = match &taken {
            Taken::Form(a) => a.body,
            Taken::Move(m) => m.body,
            // An edit drives no body: its deadline is kept under its actor.
            Taken::Edit(e) => match e.actor {
                Actor::Soul(a) | Actor::Creator(a) => a,
                Actor::World => self.zone,
            },
            Taken::Undo(_) => match actor {
                Actor::Soul(a) | Actor::Creator(a) => a,
                Actor::World => self.zone,
            },
            Taken::Engine(a) => a.body,
            Taken::SetDown(a) => a.body,
        };
        // #3700: a private thing is its owner's alone, whatever reaches it: a bare sit or lie, a fixture's seat, an
        // engine act (a lift's thing too) or a form. Checked once here, on the intent's target, before any dispatch.
        // A walk up to it uses nothing, and an edit is the creator's.
        let uses = match &taken {
            Taken::Edit(_) => false,
            Taken::Move(m) => !matches!(m.ask, replica::move_check::Ask::Walk { .. }),
            _ => true,
        };
        if uses && self.private_to(&intent, actor, body) {
            let a = self.refusal(actor, sequence, "object.private");
            return self.answered_as(check, key, sequence, None, None, &a, (vec![reply], stamps));
        }
        if reopened.is_none() {
            self.next_intent += 1;
        }
        // #8271: a check-only edit leaves no input record either.
        // The recorder's input (K12): the intent by id and verb; its words, were there any, by reference only.
        if !check {
            self.inputs.push(Input::Intent {
                id,
                soul: body,
                verb: intent.verb.clone(),
                words: None,
            });
        }
        // A creator's edit, undo or redo is answered while its creator still waits (#6285, [`EDIT_ANSWERED_WITHIN`]).
        // A bulk edit (over the agents' frame limit, a landform) is waited for 120 s: it keeps the act's deadline.
        let edit =
            matches!(&taken, Taken::Edit(_) | Taken::Undo(_)) && bytes.len() as u64 <= INTENT_MOST;
        let due = intent.expiry.min(
            self.opened(now)
                .saturating_add(open_for(edit, self.deadline)),
        );
        // (`opened` may record this tick's `Late` input: after the intent's own, in a live run and its replay alike.)
        self.deadlines.open(body, id, due);
        self.in_flight.insert((key.clone(), sequence), id);
        if matches!(&taken, Taken::Engine(a) if matches!(a.verb, engine::Verb::SetDown | engine::Verb::Put))
        {
            let context = SetDownAnswer {
                id,
                key: key.clone(),
                actor,
                sequence,
            };
            self.pending_setdowns.insert(id, context.clone());
            self.new_setdown_answers.push(context);
        } else if !check {
            // #8311: kept until it is answered, so a restart before then knows its id.
            self.opened.insert(
                id,
                Reopened {
                    id,
                    key: key.clone(),
                    sequence,
                    expiry: intent.expiry,
                    digest: replica::ids::sha256(bytes),
                },
            );
            self.new_opened.push(id);
        }
        self.reopening = None;
        self.open.insert(
            id,
            Open {
                actor,
                key,
                sequence,
                body,
                expiry: intent.expiry,
                intent: value,
                waiters: vec![reply],
                stamps,
                check,
            },
        );
        // #5373: a loaded carrier's walk that names its crew is kept until it starts, to lead the crew.
        if let (Taken::Move(m), Some(e)) = (&taken, self.engine.as_mut()) {
            e.mark_walk(id, m.body, &intent.parameters);
        }
        // Moving-group rule 3: a walk's parameter 3, a carry's heading at its goal (`[x, z]`), kept until it starts.
        if let (Taken::Move(_), Some(Value::Array(h))) = (&taken, intent.parameters.get(&3))
            && let [Some(x), Some(z)] = [
                h.first().and_then(acts::int_of),
                h.get(1).and_then(acts::int_of),
            ]
            && h.len() == 2
        {
            self.headings.insert(id, [x, z]);
        }
        match taken {
            // A move aimed at a described spot (E2) is resolved by a checker even with bodies, and bound at commit.
            Taken::Form(act) if self.bodies.is_none() || act.spot.is_some() => {
                if let Some(m) = &self.measures {
                    m.to_check(id.counter(), stamps.0[1]);
                }
                // Counted once a checker can answer it (#8788): a pool with no thread left takes nothing.
                if self.acts.send(act).is_ok() {
                    self.outstanding += 1;
                }
            }
            Taken::Move(m) => self.moving.push((id, m)),
            // With bodies, a form's act goes to the form runner at the next tick (C2), not to the checkers.
            Taken::Form(act) => {
                if let Some(Ok(ranks)) = by_kind.take() {
                    self.by_kind.insert(id, (ranks, intent.clone()));
                }
                let i = acts::intent(id, intent.expiry, actor, bytes);
                self.forming.push((id, act, i, form_args));
            }
            Taken::Engine(a) => self.engine_acts.push(a),
            // #5216: the checker's line has its own limit; past it an edit is refused by name, never left to wait.
            Taken::Edit(_) if self.edits.as_ref().is_some_and(EditQueue::full) => {
                measures::EDIT_CHECKS.refused();
                let r = Refused {
                    op: None,
                    name: EDIT_BUSY,
                    detail: format!(
                        "{EDITS_WAITING_MOST} edits are waiting to be checked: send it again"
                    ),
                };
                self.end(id, |c| c.edit_refusal(actor, sequence, &r));
            }
            Taken::Edit(e) => match reserve_edit(
                &e,
                self.lineage,
                &mut self.next_intent,
                self.edits.as_ref().map_or(0, |q| {
                    buildsafe::parts_ids(&e, &q.parts, self.replica.tree())
                        .saturating_add(crate::edit_joins::live_joint_ids(&e, &self.replica))
                }),
            ) {
                Ok(reserved) => {
                    if let Some(tx) = &self.edits
                        && tx
                            .send(CheckJob::Edit(id, e, reserved, self.next_intent))
                            .is_ok()
                    {
                        self.edit_job_out();
                    } else {
                        let r = Refused {
                            op: None,
                            name: EDIT_NO_CHECKER,
                            detail: "the world's edit checker is not running".into(),
                        };
                        self.end(id, |c| c.edit_refusal(actor, sequence, &r));
                    }
                }
                Err(r) => self.end(id, |c| c.edit_refusal(actor, sequence, &r)),
            },
            // Previewed on the history here (lookups only), judged and mapped off the clock, written at a tick.
            Taken::Undo(redo) => {
                let world = edit::World {
                    creator: match actor {
                        Actor::Creator(c) => c,
                        _ => self.zone,
                    },
                    kinds: BTreeMap::new(),
                };
                match self
                    .history
                    .preview(redo, &self.replica, &world, actor, now)
                {
                    Ok(effects) => {
                        if let Some(tx) = &self.edits
                            && tx
                                .send(CheckJob::Undo(Box::new((id, actor, redo, effects))))
                                .is_ok()
                        {
                            self.edit_job_out();
                        }
                    }
                    Err(r) => self.end(id, |c| c.edit_refusal(actor, sequence, &r)),
                }
            }
            Taken::SetDown(a) => {
                if let Some(tx) = &self.edits
                    && tx.send(CheckJob::SetDown(a)).is_ok()
                {
                    self.edit_job_out();
                } else {
                    self.end(id, |c| c.refusal(actor, sequence, EDIT_NO_CHECKER));
                }
            }
        }
    }

    /// The tick's checked set-downs (#3604): each still open, its thing still in the same hand and its new parent
    /// still there, is judged by G2's kept guard against the bodies as they stand now (lookups only) and written as
    /// one part under its intent, answered with one receipt; else refused by name, the thing left in the hand. One
    /// that puts down a thing walkers go round commits through the walkers' prepared maps as an edit does
    /// (`Bodies::commit_map`): the town they route on and the planner's copy take the same part, or nothing is written
    /// (`edit.map-unchecked` when no maps were prepared).
    fn set_downs(&mut self, now: Micros) {
        let mut kept = Vec::new();
        for (id, checked) in std::mem::take(&mut self.set_down) {
            let mut checked = checked;
            let mut keep = |c: &mut R<SetDownChecked>| {
                if let Ok((_, Some(maps))) = c {
                    kept.push(std::mem::take(&mut maps.surfaces));
                }
            };
            let Some(o) = self.open.get(&id) else {
                keep(&mut checked);
                continue;
            };
            let (actor, sequence) = (o.actor, o.sequence);
            if expired(o.expiry, now) {
                keep(&mut checked);
                self.end(id, |c| c.refusal(actor, sequence, "intent.expired"));
                continue;
            }
            let soul = match actor {
                Actor::Soul(s) => s,
                _ => o.body,
            };
            if let (Ok((_, Some(maps))), Some(b)) = (&checked, &self.bodies)
                && let Err(r) = b.check_map(maps)
            {
                keep(&mut checked);
                let name = r.name;
                self.end(id, |c| c.refusal(actor, sequence, name));
                continue;
            }
            let done = checked.and_then(|(c, maps)| {
                crate::setdown::still_held(self.replica.tree(), &c)?;
                crate::setdown::still_near(
                    self.replica.tree(),
                    &self.boot,
                    self.bodies.as_ref(),
                    &c,
                    now,
                )?;
                let bodies = match &self.bodies {
                    Some(b) => buildsafe::judged(c.souls, &buildsafe::moving(b)),
                    None => c.souls,
                };
                crate::setdown::verdict(&c.guard.judge(&bodies))?;
                let header = self.replica.header().clone();
                let p = sim::setdown::part(&header, 0, now, soul, Cause::Intent(id), c.entries)?;
                let replica = &mut self.replica;
                let write = || {
                    applied(replica, p.effects)
                        .map(|p| sim::edit::Committed {
                            part: Arc::new(p),
                            names: BTreeMap::new(),
                        })
                        .map_err(|r| Refused {
                            op: None,
                            name: r.name,
                            detail: r.detail,
                        })
                };
                let done = match (&mut self.bodies, maps, c.walk) {
                    (Some(b), Some(maps), _) => b.commit_map(maps, write),
                    // A thing walkers go round never reaches the world without its maps.
                    (Some(_), None, true) => Err(Refused {
                        op: None,
                        name: "edit.map-unchecked",
                        detail: "no walkers' map was prepared for the set-down".into(),
                    }),
                    _ => write(),
                };
                done.map_err(|r| Refusal {
                    name: r.name,
                    detail: r.detail,
                })
            });
            match done {
                Ok(c) => {
                    self.unsealed = true;
                    // The edit checker's town takes it too, as an edit's commit (G1e).
                    if let Some(w) = &self.walkers {
                        // A set-down hands no prepared ground on; the checker's town installs its part as G3b does.
                        w.committed(Arc::clone(&c.part), self.replica.version(), None);
                    }
                    self.receipts.index(&c.part.effects);
                    self.effects.extend(c.part.effects.iter().cloned());
                    self.parts.push(c.part);
                    self.end(id, |k| Answer::Receipt {
                        actor,
                        sequence,
                        intent: id,
                        entries: k.receipts.entries(id).to_vec(),
                        names: BTreeMap::new(),
                    });
                }
                Err(r) => self.end(id, |c| c.refused(actor, sequence, &r)),
            }
        }
        if !kept.is_empty()
            && let Some(tx) = &self.edits
        {
            let _ = tx.send(CheckJob::Release(kept));
        }
    }

    /// The forms' asks for the places of things made where a body stands (#6520), each to the edit checker's thread as
    /// one job, counted outstanding until it comes back (lockstep waits for it, as for a set-down). With no checker
    /// each is refused at once (`edit.no-checker`); one that places nothing (a world without the engine's rules)
    /// refuses it `setdown-off`.
    fn makes_out(&mut self, now: Micros) {
        for (key, pose, kinds) in self.forms.make_asks() {
            let soul = match self.open.get(&key.intent).map(|o| o.actor) {
                Some(Actor::Soul(s)) => s,
                _ => key.body,
            };
            let ask = crate::setdown::MakeAsk {
                id: key.intent,
                soul,
                body: key.body,
                pose: Some(pose),
                kinds,
                planned: self.replica.version(),
                at: now,
            };
            let sent = self
                .edits
                .as_ref()
                .is_some_and(|tx| tx.send(CheckJob::Make(Box::new((key, ask)))).is_ok());
            if sent {
                self.edit_job_out();
            } else {
                self.forms.made(
                    key,
                    Err(Refusal {
                        name: EDIT_NO_CHECKER,
                        detail: String::new(),
                    }),
                );
            }
        }
    }

    /// The engine's takes and seatings (0.135 A2) to the edit checker's thread, each to have the walkers' maps prepared
    /// from its part as a set-down's are; a seating refused at its track's end is answered here.
    fn parts_out(
        &mut self,
        (ready, refused): (Vec<crate::assembly::Ready>, Vec<(Id, Id, Refusal)>),
        now: Micros,
    ) {
        use crate::assembly::Step;
        for (id, _, r) in refused {
            // A kept leave's own safe step refused is not the leave's answer: the leave waits, says why once, and is
            // asked again.
            if let Some(said) = self
                .engine
                .as_mut()
                .and_then(|e| e.kept_step_done(self.replica.tree(), id, Some(&r), now))
            {
                self.say_kept(said);
                continue;
            }
            if let Some(o) = self.open.get(&id) {
                let (actor, sequence) = (o.actor, o.sequence);
                self.end(id, |c| c.refused(actor, sequence, &r));
            } else if let Some(e) = self.engine.as_mut() {
                e.member_refused(self.replica.tree(), id, &r, now);
            }
        }
        let mut together = Vec::new();
        for mut r in ready {
            // Resolve resting geometry on the exact post-part state before the checker cuts its maps. The
            // resulting facts join the canonical part as well; neither reader invents a second geometry state.
            let geometry = (|| {
                let Some(engine) = self.engine.as_ref() else {
                    return Ok(Vec::new());
                };
                let mut tree = self.replica.tree().frozen();
                let mut effects = r.effects.clone();
                for (k, effect) in effects.iter_mut().enumerate() {
                    effect.envelope.sequence = tree.next() + k as u64;
                }
                tree.apply(
                    self.replica.header(),
                    &part_of(self.replica.header(), &effects)?,
                )?;
                let at = effects.last().map_or(0, |effect| effect.envelope.at);
                engine.resting_geometry(&tree, at)
            })();
            match geometry {
                Ok(effects) => r.effects.extend(effects),
                Err(reason) => {
                    self.seated.push((r, Err(reason.into())));
                    continue;
                }
            }
            // #7128: a tick's lifts are prepared and written as one part, so no one of them makes the others' maps
            // stale; one that part refused is prepared alone. A lift only takes a load off the ground; a landing,
            // which puts one down, is judged alone, with only its own holders not judged.
            if r.step == Step::GenericLift && !self.alone.remove(&r.activity) {
                together.push(r);
                continue;
            }
            self.part_job(r);
        }
        if together.len() > 1 {
            let r = crate::assembly::Ready {
                by: None,
                activity: together[0].activity,
                step: Step::Together,
                effects: together.iter().flat_map(|r| r.effects.clone()).collect(),
                // Every body is judged for a batch: one crew's holder is a stranger to another's lift. A batch so
                // refused is prepared again member by member, each with its own holders not judged.
                holders: Vec::new(),
            };
            self.together.insert(r.activity, together);
            self.part_job(r);
        } else if let Some(r) = together.pop() {
            self.part_job(r);
        }
    }

    /// A crew's part to the edit checker's thread, to have the walkers' maps prepared from it; refused by name, with
    /// nothing written, when there is no checker.
    fn part_job(&mut self, r: crate::assembly::Ready) {
        let job = CheckJob::Part(Box::new((r, self.replica.version())));
        let unsent = match &self.edits {
            Some(tx) => match tx.send(job) {
                Ok(()) => {
                    self.edit_job_out();
                    None
                }
                Err(e) => Some(e.0),
            },
            None => Some(job),
        };
        if let Some(CheckJob::Part(j)) = unsent {
            let refused = Refusal {
                name: "edit.map-unchecked",
                detail: "no checker for the walkers' maps".into(),
            };
            self.seated.push((j.0, Err(refused.into())));
        }
    }

    /// What a kept leave's step said on its crew ([`engine::Engine::kept_step_done`]), written.
    fn say_kept(&mut self, said: Vec<Effect>) {
        if !said.is_empty()
            && let Err(error) = self.commit_forms(said)
        {
            eprintln!("worldd: why a leave waits was not said: {error}");
        }
    }

    /// Several crews' lifts written as one part (#7128), or refused. Written, each is told to the engine
    /// and its intent answered with its own entries. Refused, each is prepared again: alone, unless only the walkers'
    /// maps went stale, so the one that cannot be written is found and the others are written.
    fn together_written(
        &mut self,
        members: Vec<crate::assembly::Ready>,
        done: Result<Arc<Part>, crate::setdown::PartRefusal>,
        town: Option<Arc<Part>>,
        now: Micros,
    ) {
        match done {
            Ok(part) => {
                self.unsealed = true;
                let town = town.unwrap_or_else(|| Arc::clone(&part));
                if let Some(w) = &self.walkers {
                    w.committed(town, self.replica.version(), None);
                }
                self.receipts.index(&part.effects);
                self.effects.extend(part.effects.iter().cloned());
                self.parts.push(part);
                for m in members {
                    if let Some(e) = self.engine.as_mut() {
                        e.part_written(&m, true, now, self.replica.tree());
                    }
                    let open = m
                        .answer_intent()
                        .and_then(|id| self.open.get(&id).map(|o| (id, o.actor, o.sequence)));
                    if let Some((id, actor, sequence)) = open {
                        self.end(id, |k| Answer::Receipt {
                            actor,
                            sequence,
                            intent: id,
                            entries: k.receipts.entries(id).to_vec(),
                            names: BTreeMap::new(),
                        });
                    }
                }
            }
            Err(refused) => {
                let stale = prepared_again(refused.name);
                for m in members {
                    if !stale {
                        self.alone.insert(m.activity);
                    }
                    if self
                        .engine
                        .as_mut()
                        .is_some_and(|e| e.retry(m.clone(), now, self.replica.tree()))
                    {
                        continue;
                    }
                    self.alone.remove(&m.activity);
                    if let Some(e) = self.engine.as_mut() {
                        e.part_written(&m, false, now, self.replica.tree());
                    }
                    let open = m
                        .answer_intent()
                        .and_then(|id| self.open.get(&id).map(|o| (id, o.actor, o.sequence)));
                    if let Some((id, actor, sequence)) = open {
                        self.end(id, |c| c.refused(actor, sequence, &refused));
                    }
                }
            }
        }
    }

    /// The tick's checked takes and seatings (0.135 A2): each written as one part, guarded by the joined-part rule,
    /// through the walkers' prepared maps when it has them (`Bodies::commit_map`), so the ground walkers route on is
    /// rebuilt with it; then its intent is answered and the engine told, or refused by name, nothing written.
    fn crews_parts(&mut self, now: Micros) {
        let mut kept = Vec::new();
        for (mut r, mut checked) in std::mem::take(&mut self.seated) {
            // A cancelled fit's callback belongs to that request alone. Even retry and
            // part_written would act on a replacement fit by the same crew.
            if r.step == crate::assembly::Step::ExplicitPut
                && !(r
                    .answer_intent()
                    .is_some_and(|id| self.open.contains_key(&id))
                    && self.engine.as_ref().is_some_and(|e| e.current_put(&r)))
            {
                if let Ok(Some(pm)) = &mut checked {
                    kept.extend(pm.maps.as_mut().map(|m| std::mem::take(&mut m.surfaces)));
                }
                continue;
            }
            // #7353: a landing judged only: its guard's verdict, against the bodies as they stand now, goes back to the
            // engine and nothing is written. Clear unless a body is in its way; stale, asked again.
            if r.step == crate::assembly::Step::Probe {
                let answer = match &mut checked {
                    Ok(Some(pm)) => {
                        kept.extend(pm.maps.as_mut().map(|m| std::mem::take(&mut m.surfaces)));
                        let verdict = self.bodies.as_ref().map_or(Ok(Vec::new()), |b| {
                            let mut bodies =
                                buildsafe::judged(pm.souls.clone(), &buildsafe::moving(b));
                            bodies.retain(|w| !pm.holders.contains(&w.body));
                            pm.judge(&bodies, &b.classes())
                        });
                        match verdict {
                            Ok(v) if !v.is_empty() => Some(Err(v)),
                            Ok(_) => Some(Ok(())),
                            // #7584: a body that took a class the guards were not made for: asked again.
                            Err(u) => {
                                eprintln!("worldd: carry.landing-unjudged: {u}");
                                None
                            }
                        }
                    }
                    Ok(None) => Some(Ok(())),
                    Err(e) if !e.unsafe_bodies.is_empty() => Some(Err(e.unsafe_bodies.clone())),
                    // With no checker, nothing is judged off the clock: its own guard judges it as it lands.
                    Err(_) if self.edits.is_none() => Some(Ok(())),
                    // Not judged (its maps late, or the ground not yet read after a start): asked again.
                    Err(e) => {
                        eprintln!("worldd: carry.landing-unjudged: {}", e.reason.name);
                        None
                    }
                };
                if let Some(e) = self.engine.as_mut() {
                    e.probe_answered(&r, answer, now);
                }
                continue;
            }
            // #7128: a lift written after the tick it was prepared for starts now.
            engine::Engine::lift_from(&mut r.effects, now);
            if let (Ok(Some(pm)), Some(b)) = (&mut checked, &self.bodies)
                && let Some(maps) = &pm.maps
                && let Err(e) = b.check_map(maps)
            {
                kept.extend(pm.maps.as_mut().map(|m| std::mem::take(&mut m.surfaces)));
                checked = Err(Refusal {
                    name: e.name,
                    detail: e.detail,
                }
                .into());
            }
            // G2's guard, judged again against the bodies as they stand now (lookups only), as a set-down's is.
            if let (Ok(Some(pm)), Some(b)) = (&mut checked, &self.bodies) {
                let mut bodies = buildsafe::judged(pm.souls.clone(), &buildsafe::moving(b));
                bodies.retain(|w| !pm.holders.contains(&w.body));
                if let Err(e) = pm.commit_verdict(&bodies, &b.classes()) {
                    kept.extend(pm.maps.as_mut().map(|m| std::mem::take(&mut m.surfaces)));
                    checked = Err(e);
                }
            }
            // #7128: a member may leave while the checker prepares a lift; a cancelled lift is never written.
            let members = if r.step == crate::assembly::Step::Together {
                self.together.remove(&r.activity).unwrap_or_default()
            } else {
                vec![r.clone()]
            };
            if let Some(engine) = self.engine.as_ref()
                && let Some(reason) = members.iter().find_map(|m| engine.ready_current(m).err())
            {
                if let Ok(Some(pm)) = &mut checked {
                    kept.extend(pm.maps.as_mut().map(|m| std::mem::take(&mut m.surfaces)));
                }
                checked = Err(reason.into());
            }
            // #8800: a carrier may have taken something up since the lift's check.
            if let (Some(engine), Some(b)) = (&self.engine, &self.bodies)
                && let Some(full) = members.iter().find_map(|m| {
                    engine
                        .hands_current(&b.runner.controller, self.replica.tree(), m)
                        .err()
                })
            {
                if let Ok(Some(pm)) = &mut checked {
                    kept.extend(pm.maps.as_mut().map(|m| std::mem::take(&mut m.surfaces)));
                }
                checked = Err(full.into());
            }
            // #8725: a body may have taken a place of what a crew lifts or takes since its check: refused by that name,
            // also where the guard above saw it, so the refusal says the way out.
            let crew: Vec<Id> = members
                .iter()
                .flat_map(|m| m.holders.iter().copied())
                .collect();
            if let Err(used) = self.still_free(&r.effects, &crew) {
                if let Ok(Some(pm)) = &mut checked {
                    kept.extend(pm.maps.as_mut().map(|m| std::mem::take(&mut m.surfaces)));
                }
                checked = Err(used.into());
            }
            // The walkers' map takes the part as they see it (`town_part`), the replica the whole part.
            let town = checked
                .as_ref()
                .ok()
                .and_then(|m| m.as_ref())
                .and_then(|m| m.maps.as_ref())
                .map(|m| Arc::clone(&m.part));
            let done = checked.and_then(|pm| {
                let maps = pm.and_then(|pm| pm.maps);
                let (replica, structure) = (&mut self.replica, &self.structure);
                // #5374 review: the bay's waits as this part leaves it, from the world at its commit.
                let mut effects =
                    crate::assembly::waits_at_commit(replica, structure, r.effects.clone());
                for (k, e) in effects.iter_mut().enumerate() {
                    e.envelope.sequence = replica.version() + k as u64;
                    // Preparation may predate intervening ticks; the authoritative effect happens at commit.
                    e.envelope.at = now;
                }
                // The log takes the whole part; the walkers' and the planner's maps the part they were prepared from.
                let mut real = None;
                let shown = town.clone();
                let committed = {
                    let write = || {
                        let part = sim::commit::write_guarded(replica, &effects, structure)
                            .map_err(|r| Refused {
                                op: None,
                                name: r.name,
                                detail: r.detail,
                            })?;
                        real = Some(Arc::clone(&part));
                        Ok(sim::edit::Committed {
                            part: shown.unwrap_or(part),
                            names: BTreeMap::new(),
                        })
                    };
                    match (&mut self.bodies, maps) {
                        (Some(b), Some(maps)) => b.commit_map(maps, write),
                        _ => write(),
                    }
                };
                committed
                    .map_err(|r| Refusal {
                        name: r.name,
                        detail: r.detail,
                    })
                    .and_then(|_| {
                        real.ok_or_else(|| Refusal {
                            name: "part-unwritten",
                            detail: String::new(),
                        })
                    })
                    .map_err(crate::setdown::PartRefusal::from)
            });
            if r.step == crate::assembly::Step::Together {
                self.together_written(members, done, town, now);
                continue;
            }
            // A part whose walkers' maps went stale before its commit is prepared again from the world as it is then
            // (0.135 A2: a retiring holder's set-down, its body leaving; #5067: a raise's or a seating's end, bodies
            // walking meanwhile; #7584: a body of a class its guards were not made for), never refused for it: at
            // most `RETRIES` times, a raise's or a set-in's end for the
            // world's seat wait (`Engine::retry`, FOR-FABLE 15). A take is written with the maps too (#7128), so it is
            // prepared again as well.
            if done.as_ref().is_err_and(|e| prepared_again(e.name))
                && let Some(e) = self.engine.as_mut()
                && e.retry(r.clone(), now, self.replica.tree())
            {
                continue;
            }
            let written = done.is_ok();
            // #7128: a landing refused for the bodies in its way waits for them, said by the world; #7584: one still
            // stale or of an unchecked class past its retries keeps its carriers holding, prepared again from its last
            // sample; one refused for anything else is set down on the clock, as before.
            if let Err(refused) = &done
                && r.step == crate::assembly::Step::GenericLanding
                && set_down_on_the_clock(refused)
                && let Some(e) = self.engine.as_mut()
            {
                e.landing_unmapped(r.activity);
            }
            if let Err(refused) = &done {
                let said = self.engine.as_mut().map_or_else(
                    || Ok(Vec::new()),
                    |e| e.landing_wait(&r, now, self.replica.tree(), &refused.unsafe_bodies),
                );
                match said.and_then(|effects| {
                    if effects.is_empty() {
                        Ok(())
                    } else {
                        self.commit_forms(effects)
                    }
                }) {
                    Ok(()) => {}
                    Err(error) => eprintln!("worldd: a landing's wait was not said: {error}"),
                }
            }
            // A kept leave's own safe step (its part laid down first, the fifth order) is not the leave's answer: the
            // leave is answered when it goes through. Read before the commit is told, which lets the leave run again.
            let kept = r.answer_intent().filter(|id| {
                self.engine
                    .as_ref()
                    .is_some_and(|e| e.member_leave_pending(self.replica.tree(), *id))
            });
            if let Some(e) = self.engine.as_mut() {
                e.part_written(&r, written, now, self.replica.tree());
            }
            let open = r
                .answer_intent()
                .filter(|_| kept.is_none())
                .and_then(|id| self.open.get(&id).map(|o| (id, o.actor, o.sequence)));
            match done {
                Ok(part) => {
                    self.unsealed = true;
                    // A lift or landing written without prepared maps (its holder's place left in its footprint)
                    // goes to the walkers whole, as an ordinary part does.
                    let town = town.or_else(|| {
                        let generic = !crew_holders(&r).is_empty();
                        generic.then(|| Arc::clone(&part))
                    });
                    if let (Some(w), Some(town)) = (&self.walkers, town) {
                        w.committed(town, self.replica.version(), None);
                    }
                    self.receipts.index(&part.effects);
                    self.effects.extend(part.effects.iter().cloned());
                    self.parts.push(part);
                    if let Some(said) = kept.and_then(|id| {
                        let e = self.engine.as_mut()?;
                        e.kept_step_done(self.replica.tree(), id, None, now)
                    }) {
                        self.say_kept(said);
                    }
                    if let Some((id, actor, sequence)) = open {
                        self.end(id, |k| Answer::Receipt {
                            actor,
                            sequence,
                            intent: id,
                            entries: k.receipts.entries(id).to_vec(),
                            names: BTreeMap::new(),
                        });
                    }
                }
                Err(e) => {
                    if let Some(said) = kept.and_then(|id| {
                        let g = self.engine.as_mut()?;
                        g.kept_step_done(self.replica.tree(), id, Some(&e), now)
                    }) {
                        self.say_kept(said);
                    } else {
                        eprintln!("worldd: a crew's part was not written: {e}");
                    }
                    if let Some((id, actor, sequence)) = open {
                        self.end(id, |c| c.refused(actor, sequence, &e));
                    } else if let (Some(g), Some(id)) = (self.engine.as_mut(), r.answer_intent()) {
                        g.member_refused(self.replica.tree(), id, &e, now);
                    }
                }
            }
        }
        if !kept.is_empty()
            && let Some(tx) = &self.edits
        {
            let _ = tx.send(CheckJob::Release(kept));
        }
    }

    /// The places of things moved by ordinary acts follow them (#8385): each thing a part committed since the last call
    /// gave a new parent or pose (a set-down from a hand, a carried or pushed thing's landing, a form's reparent), and
    /// each thing resting on it, that has places registered has them registered again where it now rests, as a
    /// creator's move of it does ([`crate::edit_places::follow`]). The sit by kind then files it in the rooms it is now
    /// in and no longer in those it left, and its place classes are judged again off the clock, as after an edit.
    /// Asked after the tick's set-downs and crews' parts, before its forms and moves start, and again before the tick's
    /// parts are frozen, so no later tick reads a place where its thing stood before. A part that moves no thing with
    /// places costs one lookup for each node under what it moved.
    ///
    /// #8794: and a place nobody can stand at to take it is no longer offered, and is again once somebody can: those of
    /// the things moved or edited, and those by ground a commit cut again ([`crate::edit_places::judge_ground`]).
    fn places_follow(&mut self) {
        let from = std::mem::replace(&mut self.places_followed, self.parts.len());
        let Some(b) = self.bodies.as_mut() else {
            return;
        };
        let first = !std::mem::replace(&mut self.carried_read, true);
        if first {
            // The world's first tick, its start's own writes in the tree: what a hand or a crew held as it closed.
            crate::edit_places::withhold_carried(&mut b.slots, self.replica.tree(), b.town.ground);
        }
        let edited = std::mem::take(&mut self.places_edited);
        let mut moved = BTreeSet::new();
        for part in self.parts.iter().skip(from) {
            for e in &part.effects {
                match &e.body {
                    Body::Transfer(TransferRec::Leave { node, .. }) => {
                        moved.insert(*node);
                    }
                    Body::Changes(changes) => {
                        moved.extend(changes.iter().filter_map(|c| match &c.change {
                            Change::Reparent { node, .. } => Some(*node),
                            _ => None,
                        }));
                    }
                    _ => {}
                }
            }
        }
        // #8726: a thing that moved while its places could not follow is read again once they can.
        let follow = !moved.is_empty() || !b.slots.to_read_again(&b.runner.controller).is_empty();
        if !follow && !first && edited.is_empty() && !b.town.was_recut() {
            return;
        }
        let tree = self.replica.tree();
        let mut again = BTreeSet::new();
        if follow {
            again = crate::edit_places::follow(
                &mut b.slots,
                &mut b.town,
                &b.runner.controller,
                tree,
                &self.boot,
                &moved,
            );
        }
        let judged = again.union(&edited).copied().collect();
        again.extend(crate::edit_places::judge_ground(
            &mut b.slots,
            &mut b.town,
            &b.runner.controller,
            tree,
            &self.boot,
            &judged,
            first,
        ));
        if again.is_empty() {
            return;
        }
        b.refile_seats(tree, &again);
        self.places_again(again);
    }

    /// The tick's checked undos and redos (#3694): each still open is written through the history at this tick, whose
    /// rule finds the very effects checked off the clock and judges G2's guard against the bodies as they stand
    /// (lookups only); with walkers, through their prepared maps as an edit is. Else refused by name, nothing written.
    /// #7688: the world's places and the things an edit or its undo touched, handed to the edit checker's thread,
    /// which judges the place classes again on its own town ([`crate::place_classes::Served::edited`]). Never on the
    /// clock; nothing when the world serves no place classes.
    ///
    /// Counted outstanding until it is back, as every job is (#8788): a lockstep tick waits for it, so two runs read
    /// what was judged at the same tick. A free-running clock never waits.
    fn places_again(&mut self, touched: BTreeSet<Id>) {
        let (true, Some(b), Some(q)) = (self.place_classes, &self.bodies, &self.edits) else {
            return;
        };
        let now: Vec<sim::slots::PlaceAt> = b.slots.every_place().cloned().collect();
        if q.send(CheckJob::PlaceClasses(Box::new((now, touched))))
            .is_ok()
        {
            self.edit_job_out();
        }
    }

    fn undos(&mut self, now: Micros) {
        let mut kept = Vec::new();
        for (id, checked) in std::mem::take(&mut self.undone) {
            let mut checked = checked;
            let mut keep = |c: &mut Result<crate::undo::Checked, Refused>| {
                if let Ok(crate::undo::Checked {
                    maps: Some(maps), ..
                }) = c
                {
                    kept.push(std::mem::take(&mut maps.surfaces));
                }
            };
            let Some(o) = self.open.get(&id) else {
                keep(&mut checked);
                continue;
            };
            let (actor, sequence) = (o.actor, o.sequence);
            if expired(o.expiry, now) {
                keep(&mut checked);
                self.end(id, |c| c.refusal(actor, sequence, "intent.expired"));
                continue;
            }
            let mut update = None;
            let done = checked.and_then(|k| {
                let crate::undo::Checked {
                    redo,
                    effects,
                    guard,
                    classes,
                    souls,
                    maps,
                } = k;
                let sizes = self
                    .bodies
                    .as_ref()
                    .map(Bodies::classes)
                    .unwrap_or_default();
                let bodies = match &self.bodies {
                    Some(b) => buildsafe::judged(souls, &buildsafe::moving(b)),
                    None => souls,
                };
                let world = edit::World {
                    creator: match actor {
                        Actor::Creator(c) => c,
                        _ => self.zone,
                    },
                    kinds: BTreeMap::new(),
                };
                let (history, replica) = (&mut self.history, &mut self.replica);
                let mut write = || {
                    let mut rule = |live: &Replica, list: &[Effect]| {
                        if !crate::undo::same(list, &effects) {
                            return Err(Refused {
                                op: None,
                                name: "edit.stale",
                                detail: "the world changed since the undo was checked".into(),
                            });
                        }
                        // The claims as they stand now: one committed since the check still binds (#3727).
                        edit::claims::judge_effects(live, list)?;
                        let mut preview = live.frozen();
                        let refused = |r: Refusal| Refused {
                            op: None,
                            name: r.name,
                            detail: r.detail,
                        };
                        preview
                            .apply(&crate::undo::part_on(live, list.to_vec())?)
                            .map_err(refused)?;
                        if definition_basis(live.tree()) != definition_basis(preview.tree()) {
                            let catalog = engine::Physical::current(&self.boot, preview.tree());
                            catalog.preserves(&self.structure)?;
                            catalog
                                .structure
                                .activated(&self.structure, preview.tree())
                                .map_err(refused)?;
                            update = Some(catalog);
                        }
                        update
                            .as_ref()
                            .map_or(&self.structure, |u| &u.structure)
                            .check(live.tree(), list)
                            .map_err(refused)?;
                        crate::undo::judge(&guard, &classes, &sizes, &bodies)
                    };
                    let r = if redo {
                        history.redo(replica, &world, actor, now, &mut rule)
                    } else {
                        history.undo(replica, &world, actor, now, &mut rule)
                    };
                    r.map(|r| sim::edit::Committed {
                        part: r.part,
                        names: BTreeMap::new(),
                    })
                };
                match (&mut self.bodies, maps) {
                    (Some(b), Some(mut maps)) => {
                        let mine = maps.checker.take();
                        b.commit_map(maps, write).map(|c| (c, mine))
                    }
                    // Every edit a world with walkers commits reaches their town: none without its maps.
                    (Some(_), None) => Err(Refused {
                        op: None,
                        name: "edit.map-unchecked",
                        detail: "no walkers' map was prepared for the undo".into(),
                    }),
                    (None, _) => write().map(|c| (c, None)),
                }
            });
            match done {
                Ok((c, mine)) => {
                    self.unsealed = true;
                    // The edit checker's town installs the ground prepared for the undo, as it does an edit's (#8714).
                    if let Some(w) = &self.walkers {
                        w.committed(Arc::clone(&c.part), self.replica.version(), mine);
                    }
                    // #7688: what the undo or redo put back or took away, and the ground near it, judged again.
                    self.places_again(c.part.effects.iter().map(|e| e.envelope.node).collect());
                    // An undo's entries name the edit it reverses as their cause, so the index by intent has none of
                    // them: its receipt lists its own (#8862), at most one each of the 4096 nodes an edit may change.
                    let entries = c.part.effects.iter().map(|e| e.envelope.sequence).collect();
                    self.effects.extend(c.part.effects.iter().cloned());
                    let weather = sets_weather(&c.part);
                    self.parts.push(c.part);
                    // E209: an undo or redo changes what fills an assembly as an edit does.
                    if let Some(e) = self.engine.as_mut() {
                        e.edited();
                    }
                    // #7309: a definition the edit made, or its undo brought back, makes its activities.
                    self.define_activities(update);
                    if weather {
                        self.weather_back(now);
                    }
                    self.end(id, |_| Answer::Receipt {
                        actor,
                        sequence,
                        intent: id,
                        entries,
                        names: BTreeMap::new(),
                    });
                }
                Err(r) => self.end(id, |c| c.edit_refusal(actor, sequence, &r)),
            }
        }
        if !kept.is_empty()
            && let Some(tx) = &self.edits
        {
            let _ = tx.send(CheckJob::Release(kept));
        }
    }

    /// The tick's checked edits (G1b): each still open is committed through `sim::edit` on the live replica, as
    /// generic effects under its intent, and answered with a receipt carrying the map from names to ids; or refused
    /// whole, naming the failing operation. Placed nodes take their ids from the world's lineage, on the counter its
    /// intent ids use, so the two never meet.
    fn edits(&mut self, now: Micros) {
        let mut kept = Vec::new();
        let mut keep = |checked: &mut Result<Checked, Refused>| {
            if let Ok((.., Some(maps), _, _)) = checked {
                kept.push(std::mem::take(&mut maps.surfaces));
            }
        };
        for (id, mut checked) in std::mem::take(&mut self.edited) {
            let Some(o) = self.open.get(&id) else {
                keep(&mut checked);
                continue;
            };
            let (actor, sequence, check) = (o.actor, o.sequence, o.check);
            if expired(o.expiry, now) {
                keep(&mut checked);
                self.end(id, |c| c.refusal(actor, sequence, "intent.expired"));
                continue;
            }
            // Every guard first; a body that only walked on sends the same edit back to be placed again (B12b).
            let walked = match (&self.bodies, &checked) {
                (Some(b), Ok((.., Some(maps), _, _))) => b.check_map_or_walked(maps),
                _ => Ok(None),
            };
            let checked = match walked {
                Ok(Some(bases)) => {
                    let Ok(k) = checked else { unreachable!() };
                    let job = CheckJob::Reprepare(Box::new((id, k, bases)));
                    match self.edits.as_ref().map(|tx| tx.send(job).is_ok()) {
                        Some(true) => {
                            self.edit_job_out();
                            continue;
                        }
                        _ => Err(Refused {
                            op: None,
                            name: "edit.body-stale",
                            detail: "prepared triangle differs".into(),
                        }),
                    }
                }
                Ok(None) => {
                    keep(&mut checked);
                    checked
                }
                Err(r) => {
                    keep(&mut checked);
                    Err(r)
                }
            };
            // #3695: a creator's weather (plain sets on the world node) is checked here and, once committed, written
            // through E6's weather (`sim::edit::weather::set`): its event and its timer follow the creator's record.
            let weather = match &checked {
                Ok((c, ..)) => self.weather_asked(&c.checked.edit.ops, now),
                Err(_) => Ok(None),
            };
            let (checked, weather) = match weather {
                Err(r) => {
                    let mut checked = checked;
                    keep(&mut checked);
                    (Err(r), None)
                }
                Ok(w) => (checked, w),
            };
            let checked = checked.and_then(|prepared| {
                if prepared.6.0 != definition_basis(self.replica.tree()) {
                    return Err(Refused {
                        op: None,
                        name: "edit.stale",
                        detail: "definitions changed after preparation".into(),
                    });
                }
                if let Some(catalog) = &prepared.6.1 {
                    catalog
                        .structure
                        .activated(&self.structure, self.replica.tree())
                        .map_err(|r| Refused {
                            op: None,
                            name: r.name,
                            detail: r.detail,
                        })?;
                }
                Ok(prepared)
            });
            // #8271: a check-only edit, judged by every guard below as its commit would be (the walkers' town's own
            // transaction among them, rolled back), and answered with what the commit would answer, a receipt with no
            // entries and no names; nothing is written, installed or kept for an undo.
            if check {
                let judged = checked.and_then(|prepared| {
                    let (c, souls, classes, mut reserved, maps, places, (_, update)) = prepared;
                    let structure = update.as_ref().map_or(&self.structure, |u| &u.structure);
                    if let Some(b) = &self.bodies {
                        places.check(&b.slots, &b.runner.controller)?;
                    }
                    let current = self
                        .bodies
                        .as_ref()
                        .map(|b| buildsafe::judged(souls.clone(), &buildsafe::moving(b)));
                    let current_classes = self.bodies.as_ref().map(Bodies::classes);
                    let mut check = || {
                        sim::edit::check_guarded_classes(
                            &self.replica,
                            &mut reserved,
                            &c,
                            current.as_deref().unwrap_or(&souls),
                            now,
                            structure,
                            current_classes.as_ref().unwrap_or(&classes),
                            &self.timed,
                        )
                    };
                    match (&mut self.bodies, maps) {
                        (Some(b), Some(maps)) => b.check_commit_map(maps, check),
                        (Some(_), None) => Err(Refused {
                            op: None,
                            name: "edit.map-unchecked",
                            detail: "no walkers' map was prepared for the edit".into(),
                        }),
                        (None, _) => check(),
                    }
                });
                self.steps.remove(&id);
                match judged {
                    Ok(_) => self.end(id, |_| Answer::Receipt {
                        actor,
                        sequence,
                        intent: id,
                        entries: Vec::new(),
                        names: BTreeMap::new(),
                    }),
                    Err(r) => self.end(id, |k| k.edit_refusal(actor, sequence, &r)),
                }
                continue;
            }
            let committed = checked.and_then(|prepared| {
                let (c, souls, classes, mut reserved, maps, places, (_, update)) = prepared;
                let structure = update.as_ref().map_or(&self.structure, |u| &u.structure);
                if let Some(b) = &self.bodies {
                    places.check(&b.slots, &b.runner.controller)?;
                }
                let current = self
                    .bodies
                    .as_ref()
                    .map(|b| buildsafe::judged(souls.clone(), &buildsafe::moving(b)));
                let current_classes = self.bodies.as_ref().map(Bodies::classes);
                // What the edit overwrites, kept for its undo (G4, #3694): read before it is written.
                let before = sim::edit::undo::Before::of(
                    self.replica.tree(),
                    c.checked.reads.iter().map(|(_, id)| *id),
                )
                .closing(self.replica.tree(), &|t, parent| {
                    self.closed.holds(t, parent)
                });
                let mut commit = || {
                    sim::edit::commit_guarded_classes(
                        &mut self.replica,
                        &mut reserved,
                        &c,
                        current.as_deref().unwrap_or(&souls),
                        now,
                        structure,
                        current_classes.as_ref().unwrap_or(&classes),
                        &self.timed,
                    )
                };
                let done = match (&mut self.bodies, maps) {
                    (Some(b), Some(mut maps)) => {
                        let mine = maps.checker.take();
                        b.commit_map(maps, commit).map(|c| (c, mine))
                    }
                    // Every edit a world with walkers commits reaches their town: none without its maps.
                    (Some(_), None) => Err(Refused {
                        op: None,
                        name: "edit.map-unchecked",
                        detail: "no walkers' map was prepared for the edit".into(),
                    }),
                    (None, _) => commit().map(|c| (c, None)),
                };
                done.map(|(c, mine)| (c, mine, places, before, update))
            });
            let step = self.steps.remove(&id);
            match committed {
                Ok((c, mine, places, before, update)) => {
                    let part = Arc::clone(&c.part);
                    let replaced = places.things(&c.names);
                    if let Some(b) = &mut self.bodies {
                        if let Err(e) = places.install(&mut b.slots, &c.names, Some(&mut b.town)) {
                            self.faults += 1;
                            eprintln!("worldd: edit places {}", e.name);
                        }
                        // A seat the edit made is found by a sit by kind too (#3178).
                        b.file_seats(self.replica.tree(), c.names.values().copied());
                    }
                    // #7688: the places the edit touched, and those near ground it cut again, judged again off the
                    // clock (handed to the checker after `committed` below, which its town installs first).
                    self.places_edited.extend(replaced.iter().copied());
                    let mut touched = replaced;
                    touched.extend(c.part.effects.iter().map(|e| e.envelope.node));
                    self.unsealed = true;
                    // The edit checker's town installs the ground prepared for this edit (#3743), or is built again
                    // from a copy with it (G1e).
                    if let Some(w) = &self.walkers {
                        w.committed(Arc::clone(&c.part), self.replica.version(), mine);
                    }
                    self.places_again(touched);
                    self.receipts.index(&c.part.effects);
                    self.effects.extend(c.part.effects.iter().cloned());
                    self.parts.push(c.part);
                    // E209: the assemblies' facts, written again at the next tick where the edit changed them.
                    if let Some(e) = self.engine.as_mut() {
                        e.edited();
                    }
                    // #7309: a definition the edit made, or its undo brought back, makes its activities.
                    self.define_activities(update);
                    if let Some(w) = weather {
                        self.put_weather(now, w);
                    }
                    // Kept for its undo after E6's write, so its inverse sets the weather's next change back too and
                    // the world node's hash it left is the one that write left (#5073 follow-up).
                    let closes = |t: &replica::tree::Tree, parent| self.closed.holds(t, parent);
                    self.history
                        .record_told(&before, &self.replica, &part, step, &closes);
                    self.end(id, |k| Answer::Receipt {
                        actor,
                        sequence,
                        intent: id,
                        entries: k.receipts.entries(id).to_vec(),
                        names: c.names,
                    });
                }
                Err(r) => self.end(id, |k| k.edit_refusal(actor, sequence, &r)),
            }
        }
        if !kept.is_empty()
            && let Some(tx) = &self.edits
        {
            let _ = tx.send(CheckJob::Release(kept));
        }
    }

    /// G2 (0.133, from #3998): a Soul's look put on its default body, one write of [`skills::wear::LOOK`] by the
    /// body, answered with a receipt after its tick's sync, as a describe is. Refused `look.wears-body` while it wears
    /// a hash, `look.worn` when it already carries these params, `look.malformed` for anything but one JSON object of
    /// at most 2 KiB.
    fn look(
        &mut self,
        intent: &Intent,
        key: Vec<u8>,
        (reply, stamps): (Reply, Stamps),
        now: Micros,
    ) {
        let (actor, sequence) = (intent.actor, intent.sequence);
        let value = intent.to_value();
        let written = (|| {
            let params = skills::wear::look_params(&intent.parameters)?;
            if expired(intent.expiry, now) {
                return Err("intent.expired");
            }
            let body = self.body_of(intent)?;
            let tree = self.replica.tree();
            let node = tree.handle(body).and_then(|h| tree.node(h));
            match skills::wear::look(node.ok_or("intent.no-body")?.fields(), params) {
                skills::wear::Look::WearsBody => return Err("look.wears-body"),
                skills::wear::Look::Worn => return Err("look.worn"),
                skills::wear::Look::Write => {}
            }
            // The world reads the look's height (#7427): the body's standing reach follows it from this write on.
            let build = skills::wear::look_build(params);
            if let Some(b) = &self.bodies {
                b.check_height(body, build).map_err(|r| r.name)?;
                // A new height never shrinks a body under a hold it keeps or a part it plays (leave is always accepted).
                if b.height_changes(body, build)
                    && self
                        .engine
                        .as_ref()
                        .is_some_and(|e| e.takes_part(tree, body))
                {
                    return Err("body-change-in-use");
                }
            }
            let id = Id::new(self.lineage, self.next_intent).ok_or("intent.ids-exhausted")?;
            let env = words::envelope(self.replica.version(), now, id, actor, body);
            let effect = Effect {
                envelope: Envelope {
                    audience: Audience::Everyone,
                    ..env
                },
                body: Body::Changes(vec![ChangeRec {
                    change: skills::wear::look_change(body, params),
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            };
            self.write_all(vec![effect]).map_err(|r| r.name)?;
            if let Some(b) = &mut self.bodies {
                // Checked above, on this same thread, before the write.
                let _ = b.admit_height(body, build);
            }
            Ok(id)
        })();
        let a = match written {
            Ok(id) => {
                self.next_intent += 1;
                Answer::Receipt {
                    actor,
                    sequence,
                    intent: id,
                    entries: self.receipts.entries(id).to_vec(),
                    names: BTreeMap::new(),
                }
            }
            Err(r) => self.refusal(actor, sequence, r),
        };
        let id = written.ok();
        self.answered(key, sequence, id, Some(value), &a, (vec![reply], stamps));
    }

    /// B15's existing hash-only record, checked off-clock and committed without mutating refused actors.
    fn wear(
        &mut self,
        intent: &Intent,
        key: Vec<u8>,
        (reply, stamps): (Reply, Stamps),
        now: Micros,
    ) {
        let (actor, sequence) = (intent.actor, intent.sequence);
        let preset = match (&self.wear, skills::wear::asked(&intent.parameters)) {
            (None, _) => Err("wear.off"),
            (Some(w), Some(name)) => w.catalogue.find(&name).cloned().ok_or("body-unknown"),
            _ => Err("body-unknown"),
        };
        let mut logged = intent.clone();
        logged.parameters.clear();
        if let Ok(p) = &preset {
            logged.parameters.insert(1, Value::Bytes(p.hash.to_vec()));
        } else {
            logged.parameters.remove(&1);
        }
        let value = logged.to_value();
        let prepared = preset.and_then(|preset| {
            if expired(intent.expiry, now) {
                return Err("intent.expired");
            }
            let body = self.body_of(intent)?;
            let record = wear_record(&self.replica, body)?;
            let w = self.wear.as_ref().ok_or("wear.off")?;
            let old = skills::wear::built(Some(&w.catalogue), &record.fields)?;
            let b = self.bodies.as_ref().ok_or("intent.no-body")?;
            let basis = b.wear_basis(body).map_err(|r| r.name)?;
            if basis.build != old {
                return Err("body-change-stale");
            }
            b.town
                .surfaces_for(preset.build.size)
                .ok_or("body-class-unprepared")?;
            let id = Id::new(self.lineage, self.next_intent).ok_or("intent.ids-exhausted")?;
            Ok(WearRequest {
                id,
                version: self.replica.version(),
                ground: b.town.ground,
                map: Arc::clone(&b.form_map),
                surfaces: b.town.basis(),
                basis,
                record,
                preset,
            })
        });
        let request = match prepared {
            Ok(r) => r,
            Err(reason) => {
                let answer = self.refusal(actor, sequence, reason);
                return self.answered(
                    key,
                    sequence,
                    None,
                    Some(value),
                    &answer,
                    (vec![reply], stamps),
                );
            }
        };
        let id = request.id;
        let body = request.basis.moved.id;
        self.next_intent += 1;
        let due = intent
            .expiry
            .min(self.opened(now).saturating_add(self.deadline));
        self.deadlines.open(body, id, due);
        self.inputs.push(Input::Intent {
            id,
            soul: body,
            verb: intent.verb.clone(),
            words: None,
        });
        self.in_flight.insert((key.clone(), sequence), id);
        self.open.insert(
            id,
            Open {
                actor,
                key,
                sequence,
                body,
                expiry: intent.expiry,
                intent: value,
                waiters: vec![reply],
                stamps,
                check: false,
            },
        );
        if let Some(tx) = &self.edits
            && tx.send(CheckJob::Wear(Box::new(request))).is_ok()
        {
            self.edit_job_out();
        } else {
            self.end(id, |c| c.refusal(actor, sequence, "size-not-checked"));
        }
    }

    fn wears(&mut self, now: Micros) {
        for (request, checked) in std::mem::take(&mut self.worn) {
            let id = request.id;
            let Some(open) = self.open.get(&id) else {
                continue;
            };
            let (actor, sequence) = (open.actor, open.sequence);
            let result = checked.and_then(|moved| {
                let error = |name| Refusal {
                    name,
                    detail: "body change basis".into(),
                };
                if expired(open.expiry, now) {
                    return Err(error("intent.expired"));
                }
                if wear_record(&self.replica, request.basis.moved.id).map_err(error)?
                    != request.record
                {
                    return Err(error("body-change-stale"));
                }
                let bodies = self
                    .bodies
                    .as_mut()
                    .ok_or_else(|| error("intent.no-body"))?;
                if !Arc::ptr_eq(&bodies.form_map, &request.map) {
                    return Err(error("body-change-stale"));
                }
                bodies.wear_basis(request.basis.moved.id)?;
                let effect = Effect {
                    envelope: words::envelope(
                        self.replica.version(),
                        now,
                        id,
                        actor,
                        request.basis.moved.id,
                    ),
                    body: Body::Changes(vec![ChangeRec {
                        change: skills::wear::change(request.basis.moved.id, &request.preset.hash),
                        rest: Rest::new(),
                    }]),
                    events: None,
                    rest: Rest::new(),
                };
                let live = &mut self.replica;
                bodies.commit_wear(&request.basis, request.preset.build, moved, || {
                    sim::commit::write(live, &[effect])
                })
            });
            match result {
                Ok(part) => {
                    self.unsealed = true;
                    self.receipts.index(&part.effects);
                    self.effects.extend(part.effects.iter().cloned());
                    self.parts.push(part);
                    self.end(id, |c| Answer::Receipt {
                        actor,
                        sequence,
                        intent: id,
                        entries: c.receipts.entries(id).to_vec(),
                        names: BTreeMap::new(),
                    });
                }
                Err(r) => self.end(id, |c| c.refused(actor, sequence, &r)),
            }
        }
    }

    /// The body an intent drives: with joins (C3), a Soul's born body, else as [`body_of`] says.
    /// Whether the intent's target, or a lift's thing, is private to someone other than its Soul (#3700): a Soul
    /// actor is its own Soul; a body driven by the creator counts as the Soul it is linked to by `souls:body-of`.
    /// The Soul an act of `actor` on `body` is for: the actor's own, else the Soul whose body it is.
    fn soul_of(&self, actor: Actor, body: Id) -> Id {
        let tree = self.replica.tree();
        match actor {
            Actor::Soul(s) => s,
            _ => tree
                .links_at(body)
                .iter()
                .find(|e| replica::world_model::plain(tree.ty(e).as_str()) == "souls:body-of")
                .map_or(body, |e| e.other),
        }
    }

    fn private_to(&self, intent: &Intent, actor: Actor, body: Id) -> bool {
        let tree = self.replica.tree();
        let soul = self.soul_of(actor, body);
        let target = match &intent.target {
            Some(Target::Node(n)) => Some(*n),
            _ => None,
        };
        let thing = (intent.verb.as_str() == "carry:lift")
            .then(|| {
                intent
                    .parameters
                    .get(&1)
                    .and_then(|v| replica::effects::read_id(v).ok())
            })
            .flatten();
        [target, thing]
            .into_iter()
            .flatten()
            .any(|n| replica::who_may::private_to(tree, n, soul).is_some())
    }

    fn body_of(&self, intent: &Intent) -> Result<Id, &'static str> {
        match (intent.actor, &self.life) {
            (Actor::Soul(s), Some(l)) => l.life.body_of(s).ok_or("intent.no-body"),
            _ => body_of(intent),
        }
    }

    /// The Soul of `intent` when it has no body here yet (C3). A body the log has for it (its `souls:body-of` link,
    /// after a restart) is taken back first.
    fn unborn(&mut self, intent: &Intent) -> Option<Id> {
        let Actor::Soul(soul) = intent.actor else {
            return None;
        };
        let l = self.life.as_mut()?;
        if l.life.body_of(soul).is_some() {
            return None;
        }
        let tree = self.replica.tree();
        let found = tree
            .links_at(soul)
            .iter()
            .filter(|e| tree.ty(e).as_str() == BODY_OF)
            .find_map(|e| {
                let (_, [body, _], _, _) = tree.link(e.link)?;
                tree.handle(body)?;
                Some((body, e.link))
            });
        match found {
            Some((body, link)) => {
                l.life.adopt(soul, body, link);
                None
            }
            None => Some(soul),
        }
    }

    /// #3784: each embodied Soul's wind-down word, compared with what the gateways were last told; only a change is
    /// sent, as one frame ([`states_frame`]), to every gateway connection still open. A Soul now awake, or gone, is
    /// told `awake`.
    fn tell_states(&mut self) {
        let (Some(l), Some(b)) = (self.life.as_ref(), self.bodies.as_ref()) else {
            return;
        };
        let mut now = BTreeMap::new();
        for (soul, body) in l.life.embodied() {
            let word = match b.wind.word(body) {
                Some(skills::wind_down::Word::Idle) => "idle",
                Some(skills::wind_down::Word::Zombie) => "zombie",
                Some(skills::wind_down::Word::Asleep) => "asleep",
                _ => continue,
            };
            now.insert(soul, word);
        }
        if now == self.states {
            return;
        }
        let mut changed: Vec<(Id, &'static str)> = now
            .iter()
            .filter(|(s, w)| self.states.get(s) != Some(w))
            .map(|(s, w)| (*s, *w))
            .collect();
        changed.extend(
            self.states
                .keys()
                .filter(|s| !now.contains_key(s))
                .map(|s| (*s, "awake")),
        );
        self.states = now;
        let frame = states_frame(&changed);
        self.states_to.retain(|r| r.send(frame.clone()).is_ok());
    }

    /// The directory's word, at a tick's start after its births (W11b): each Soul told of since the last tick that has
    /// a body here is retired when the directory retired it, or given its saved words when its body's differ, by an
    /// intent of its own taken as any intent is, under [`notice_key`]. A Soul with no body here is left alone. A Soul
    /// paired with a look whose body wears none yet (born before the line came) is given it by `life:look` (#7565).
    ///
    /// A body's words are compared as the store reads them, which is once they are on the disk (#4134): each Soul
    /// waits, a tick at a time, until the words queued when it was first put off (its own birth's name among them)
    /// are on the disk as the tick started, `durable`, rather than be given words it holds. Words queued later never
    /// hold it up, and a Soul told of later waits for its own.
    fn notices(&mut self, now: Micros, durable: u64) {
        let told = std::mem::take(&mut self.told);
        let Some((d, reply)) = self.directory.as_ref().map(|(d, r)| (d.clone(), r.clone())) else {
            return;
        };
        if self.life.is_none() {
            return;
        }
        let queued = self.text.marks().0;
        let mut ready = Vec::new();
        for soul in told {
            let mark = *self.put_off.entry(soul).or_insert(queued);
            if mark <= durable {
                self.put_off.remove(&soul);
                ready.push(soul);
            } else {
                self.told.insert(soul);
            }
        }
        for soul in ready {
            let mut told: Vec<(&str, BTreeMap<u64, Value>)> = Vec::new();
            if d.retired.contains(&soul) {
                told.push((LEAVE, BTreeMap::new()));
            } else {
                if let Some(w) = d.words.get(&soul) {
                    let said = |n: &Option<Vec<u8>>| {
                        n.as_ref().map(|b| {
                            Value::Map(BTreeMap::from([(words::WORDS, Value::Bytes(b.clone()))]))
                        })
                    };
                    let p: BTreeMap<u64, Value> = [(1, said(&w.name)), (2, said(&w.description))]
                        .into_iter()
                        .filter_map(|(k, v)| Some((k, v?)))
                        .collect();
                    told.push((DESCRIBE, p));
                }
                // #7565: a Soul born before its paired look came takes it now, once, by the change its own `life:look`
                // makes; a body that wears a look or a preset already is left as it is.
                if let Some(look) = d.looks.get(&soul) {
                    told.push((
                        skills::wear::LOOK_VERB,
                        BTreeMap::from([(1, Value::Bytes(look.clone()))]),
                    ));
                }
            }
            for (verb, parameters) in told {
                self.notice(soul, verb, parameters, &d, &reply, now);
            }
        }
    }

    /// One word of the directory's for `soul`, taken as an intent of its own under [`notice_key`]; passed over when
    /// `soul` has no body here or its body already agrees.
    fn notice(
        &mut self,
        soul: Id,
        verb: &str,
        parameters: BTreeMap<u64, Value>,
        d: &Directory,
        reply: &Reply,
        now: Micros,
    ) {
        let Some(verb) = Name::new(verb) else {
            return;
        };
        let mut intent = Intent {
            actor: Actor::Soul(soul),
            verb,
            target: None,
            parameters,
            sequence: 0,
            basis: self.version(),
            expiry: now.saturating_add(self.deadline),
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        // Only a Soul with a body here (its link after a restart included); the directory never births one.
        if self.unborn(&intent).is_some() {
            return;
        }
        let body = self.life.as_ref().and_then(|l| l.life.body_of(soul));
        match intent.verb.as_str() {
            DESCRIBE => {
                if intent.parameters.is_empty()
                    || body.is_some_and(|b| self.says(b, &d.words[&soul]))
                {
                    return;
                }
            }
            skills::wear::LOOK_VERB => {
                // A body born by another first act than a join wears births.json's look for it, if any: the paired
                // look takes its place, as at a join.
                let births = self.wear.as_ref().and_then(|w| w.looks.get(&soul));
                let tree = self.replica.tree();
                let wears = body
                    .and_then(|b| tree.handle(b).and_then(|h| tree.node(h)))
                    .is_none_or(|n| {
                        let look = n.fields().get(&skills::wear::LOOK);
                        let from_births =
                            births.is_some_and(|b| look == Some(&Value::Bytes(b.clone())));
                        n.fields().contains_key(&skills::wear::BODY)
                            || look == intent.parameters.get(&1)
                            || (look.is_some() && !from_births)
                    });
                if wears {
                    return;
                }
            }
            _ => {}
        }
        let key = notice_key(soul);
        intent.sequence = self
            .sequences
            .kept()
            .find(|(k, _, _)| *k == key.as_slice())
            .map_or(1, |(_, last, _)| last + 1);
        let Ok(bytes) = encode(&intent.to_value()) else {
            return;
        };
        self.arrival_as(&bytes, Some(key), reply.clone(), Stamps::default(), now);
    }

    /// Whether `body`'s public name and description already read as the saved words `w` (a word not saved agrees).
    fn says(&self, body: Id, w: &crate::directory::Words) -> bool {
        let tree = self.replica.tree();
        let Some(n) = tree.handle(body).and_then(|h| tree.node(h)) else {
            return false;
        };
        let reads = |field: u64, want: &Option<Vec<u8>>| {
            let Some(want) = want else { return true };
            let r = match n.fields().get(&field) {
                Some(Value::Map(m)) => m.get(&replica::audience::REFERENCE),
                _ => None,
            };
            r.and_then(|r| replica::effects::read_id(r).ok())
                .and_then(|r| self.text.read(r, &[]).ok())
                .is_some_and(|got| &got == want)
        };
        reads(words::NAME, &w.name) && reads(words::DESCRIPTION, &w.description)
    }

    /// This tick's births (C3, K10): each body born, its node and link written, a join among its Soul's waiting
    /// intents answered with that entry, and its other intents taken now.
    fn births(&mut self, now: Micros) {
        let (Some(l), Some(b)) = (self.life.as_mut(), self.bodies.as_mut()) else {
            return;
        };
        if l.life.waiting() == 0 {
            return;
        }
        // Every reach below is judged from one place, the town's own entry (`Town::entry`, on dry ground), as each spot
        // a birth takes is (`Floors::sealed`).
        let sealed =
            |(node, at): (Id, Vec3)| sim::mover::Floors::sealed(&b.town, node, at, Build::STANDARD);
        // The open ground round where the host puts Souls (`world.json`'s arrival, else its entry); then, when it holds
        // no free place, the ground-level floor with a way out that holds that point (a world entered under a roof:
        // verdelis-eden's dome). Both are passed over when the point is walled off from the entry (#5006).
        let host = !sealed(l.at);
        let floor = (host && l.at.0 == b.town.ground)
            .then(|| b.town.entry_floor(l.at.1))
            .flatten();
        // Last, the town's entry itself, when it is neither of those: a host's arrival walled off from it, or with no
        // ground round it, never keeps a world from being joined (#5006).
        let main = b
            .town
            .entry()
            .filter(|&e| e != l.at && Some(e) != floor)
            .map(|e| birth_ring(l.entry, e));
        let floor = floor.map(|e| birth_ring(l.entry, e));
        // Before all of those, the place the world's creator names on its root (#5006, `replica::arrival`), read from
        // the tree each tick a birth waits, so a new arrival holds from the next birth with no restart. Its rings are
        // tried first and the others after them, so a place whose rings hold no free spot never keeps a birth waiting;
        // a place whose middle no walk from the entry reaches (walled in since it was named) is passed over.
        let arrival = replica::arrival::point(self.replica.tree())
            .filter(|&(ground, at)| ground == l.at.0 && !sealed((ground, at)))
            .map(|at| birth_ring(l.entry, at));
        let standing = Rings(
            arrival
                .iter()
                .chain(host.then_some(&l.ring))
                .chain(&floor)
                .chain(&main)
                .collect(),
        );
        let build_of = |soul: Id| {
            self.birth_builds
                .get(&soul)
                .copied()
                .unwrap_or(skills::wear::DEFAULT)
        };
        let mut born = b.births_built(&mut l.life, now, &standing, &l.family, &build_of);
        let mut taken = Vec::new();
        for x in &mut born {
            // The world's body kind, as its header pins it (K10 writes the plain name).
            for c in &mut x.changes {
                if let Change::Create {
                    kind, node, fields, ..
                } = c
                {
                    *kind = l.kind.clone();
                    if *node == x.body
                        && let Some(hash) = self.wear.as_ref().and_then(|w| w.born.get(&x.soul))
                    {
                        fields.insert(skills::wear::BODY, Value::Bytes(hash.to_vec()));
                    } else if *node == x.body
                        && let Some(look) = self.wear.as_ref().and_then(|w| w.looks.get(&x.soul))
                    {
                        fields.insert(skills::wear::LOOK, Value::Bytes(look.clone()));
                    }
                }
            }
            let (mine, rest) = std::mem::take(&mut l.unborn)
                .into_iter()
                .partition(|h| h.0 == x.soul);
            l.unborn = rest;
            taken.push((x.clone(), mine));
        }
        // A birth that found no place after the whole search is withdrawn, and its Soul's waiting intents are refused
        // by its name (`birth-no-free-place`, `birth-off-surface`): never left with no answer.
        let mut refused = Vec::new();
        let held: Vec<(Id, &'static str)> = l
            .unborn
            .iter()
            .map(|h| h.0)
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter_map(|s| Some((s, l.life.held_back(s)?)))
            .collect();
        for (soul, why) in held {
            l.life.withdraw(soul);
            let (mine, rest) = std::mem::take(&mut l.unborn)
                .into_iter()
                .partition::<Vec<_>, _>(|h| h.0 == soul);
            l.unborn = rest;
            refused.extend(
                mine.into_iter()
                    .map(|(_, bytes, reply, stamps)| (why, bytes, reply, stamps)),
            );
        }
        for (why, bytes, reply, stamps) in refused {
            let (Ok(intent), Some(key)) = (Intent::read(&bytes), actor_key(&bytes)) else {
                continue;
            };
            let detail = match why {
                sim::life::OFF_SURFACE => {
                    "no ground this body can stand on and leave within 16 m of where Souls arrive; next: act \
                     life:join again once the world's creator has named another place (souls-god arrival <place>)"
                }
                _ => {
                    "no free place to stand within 16 m of where Souls arrive; next: act life:join again once a \
                     body there has moved"
                }
            };
            let said = Refusal {
                name: why,
                detail: detail.to_owned(),
            };
            let a = self.refused(intent.actor, intent.sequence, &said);
            self.answered(key, intent.sequence, None, None, &a, (vec![reply], stamps));
        }
        for (x, mine) in taken {
            let mut later: Vec<(Vec<u8>, Reply, Stamps)> = Vec::new();
            let mut join = None;
            for (_, bytes, reply, stamps) in mine {
                let is_join =
                    join.is_none() && Intent::read(&bytes).is_ok_and(|i| i.verb.as_str() == JOIN);
                if is_join {
                    join = Some((bytes, reply, stamps));
                } else {
                    later.push((bytes, reply, stamps));
                }
            }
            self.told.insert(x.soul);
            self.born(x, join, now);
            for (bytes, reply, stamps) in later {
                self.arrival(&bytes, reply, stamps, now);
            }
        }
    }

    /// Writes one birth: the body's node (named by `join`'s words when it is one) and its link to its Soul. A join is
    /// answered with that entry; one sent again, or stale, is answered as any repeat.
    fn born(&mut self, x: sim::life::Born, join: Option<(Vec<u8>, Reply, Stamps)>, now: Micros) {
        let mut changes = x.changes;
        let mut cause = (Cause::World, Actor::World);
        let mut answer = None;
        if let Some((bytes, reply, stamps)) = join {
            let read = Intent::read(&bytes).ok().zip(actor_key(&bytes));
            match read.map(|(i, k)| {
                let fresh = matches!(self.sequences.seen(&k, i.sequence), Seen::Fresh);
                (i, k, fresh)
            }) {
                Some((mut intent, key, true)) if !expired(intent.expiry, now) => {
                    // #7565: a Soul paired with a look is born wearing it, carried in the join the world records; and so is
                    // births.json's look for it.
                    let paired = self.paired_looks.get(&x.soul);
                    let births = self.wear.as_ref().and_then(|w| w.looks.get(&x.soul));
                    if let Some(look) =
                        paired.or(births.filter(|_| !intent.parameters.contains_key(&JOIN_LOOK)))
                    {
                        intent
                            .parameters
                            .insert(JOIN_LOOK, Value::Bytes(look.clone()));
                    }
                    let mut kept = Vec::new();
                    let value = words::keep(
                        intent.to_value(),
                        &self.text,
                        Audience::Everyone,
                        x.body,
                        &mut kept,
                    );
                    if let (Ok(value), Some(id)) = (value, Id::new(self.lineage, self.next_intent))
                    {
                        self.next_intent += 1;
                        if let Some(Change::Create { node, fields, .. }) = changes.first_mut() {
                            fields.extend(words::naming(&value));
                            // A body that wears a preset by hash wears no look (`skills::wear::look`).
                            if *node == x.body
                                && !fields.contains_key(&skills::wear::BODY)
                                && let Some(look) = join_look(&intent.parameters)
                            {
                                fields.insert(skills::wear::LOOK, Value::Bytes(look));
                            }
                        }
                        cause = (Cause::Intent(id), intent.actor);
                        self.inputs.push(Input::Intent {
                            id,
                            soul: x.body,
                            verb: intent.verb.clone(),
                            words: None,
                        });
                        answer = Some((id, intent, key, value, reply, stamps));
                    } else {
                        // Words refused: the body is born unnamed, and the join is taken as any intent.
                        self.arrival(&bytes, reply, stamps, now);
                    }
                }
                _ => self.arrival(&bytes, reply, stamps, now),
            }
        }
        let node = match changes.first() {
            Some(Change::Create { pose, .. }) => pose.frame.node,
            _ => self.replica.header().zone,
        };
        let effect = Effect {
            envelope: Envelope {
                sequence: self.replica.version(),
                at: now,
                cause: cause.0,
                actor: cause.1,
                audience: Audience::Everyone,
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
        };
        let written = self.write(effect);
        if let Err(r) = &written {
            eprintln!("worldd: a birth was not written: {r}");
        }
        if let Some((id, intent, key, value, reply, stamps)) = answer {
            let a = match written {
                Ok(()) => Answer::Receipt {
                    actor: intent.actor,
                    sequence: intent.sequence,
                    intent: id,
                    entries: self.receipts.entries(id).to_vec(),
                    names: BTreeMap::new(),
                },
                Err(r) => self.refused(intent.actor, intent.sequence, &r),
            };
            self.answered(
                key,
                intent.sequence,
                Some(id),
                Some(value),
                &a,
                (vec![reply], stamps),
            );
        }
    }

    /// A leave (C3): `soul`'s body retired by K10's path, its link ended and its node removed in one entry, the move
    /// it was making ended `retired`; answered with that entry, or refused by name.
    fn leave(
        &mut self,
        soul: Id,
        id: Id,
        (key, sequence, value): (Vec<u8>, u64, Value),
        intent: &Intent,
        (reply, stamps): (Reply, Stamps),
        now: Micros,
    ) {
        let actor = intent.actor;
        // The entry is the body's own (T6 rule 6: it writes its own node and link).
        let mut node = self.replica.header().zone;
        let mut held = Vec::new();
        let mut leaving = Vec::new();
        if let Some(body) = self.life.as_ref().and_then(|l| l.life.body_of(soul)) {
            node = body;
            held = self.held(body, now);
            // A form's run on the body is left first, while the body is still the controller's.
            self.forms
                .leave(self.replica.tree(), self.bodies.as_mut(), body, None, now);
            // And every activity it is in, as a leave (0.135 A2): its partners are not left holding with a ghost.
            if let (Some(e), Some(b)) = (self.engine.as_mut(), self.bodies.as_mut()) {
                leaving = e.retiring(
                    self.replica.tree(),
                    &mut b.runner.controller,
                    body,
                    id,
                    soul,
                    now,
                );
            }
            // #8297: and every thing whose own leave passes a link on or takes back what it gave, as that leave: a
            // table's turn goes to the next player and the hand it dealt is taken back, never set down with the rest.
            // Written by itself: refused, the Soul still leaves and those links are only taken down. Removing the body
            // takes only the links that end at it, so one from its Soul would stay with a Soul that has gone.
            let left = self
                .forms
                .retire_leaves(self.replica.tree(), soul, body, now);
            if !left.is_empty() {
                let tree = self.replica.tree();
                let unlinks: Vec<Effect> = acts::ends_taken(tree, &left)
                    .into_iter()
                    .filter_map(|(node, link)| taken_down(tree, node, link, now))
                    .collect();
                if let Err(r) = self.try_own(left) {
                    eprintln!(
                        "worldd: leave-unwritten: things left by a retire keep what they gave, their links only taken down: {r}"
                    );
                    self.write_own(unlinks, "links left by a retire");
                }
                let tree = self.replica.tree();
                held.retain(|(thing, _)| tree.handle(*thing).is_some());
            }
        }
        let retired = match (self.life.as_mut(), self.bodies.as_mut()) {
            (Some(l), Some(b)) => b.retire(&mut l.life, soul, now),
            _ => Err(Refusal {
                name: "soul-not-embodied",
                detail: String::new(),
            }),
        };
        let (r, open) = match retired {
            Ok(x) => x,
            Err(r) => {
                let a = self.refused(actor, sequence, &r);
                return self.answered(key, sequence, None, Some(value), &a, (vec![reply], stamps));
            }
        };
        self.next_intent += 1;
        self.inputs.push(Input::Intent {
            id,
            soul: r.body,
            verb: intent.verb.clone(),
            words: None,
        });
        // What it held is set down where it stood (a leave of its hand and an arrive on the ground, in the same part),
        // before the node goes: a leave never takes a thing out of the world with the body.
        let header = self.replica.header().clone();
        let mut effects = leaving;
        for (thing, pose) in held {
            let Some(transfer) = self.life.as_mut().and_then(|l| l.mint.mint().ok()) else {
                continue;
            };
            let entry = |node, body| Effect {
                envelope: words::envelope(0, now, id, actor, node),
                body,
                events: None,
                rest: Rest::new(),
            };
            let on = pose.frame.node;
            effects.push(entry(
                thing,
                Body::Transfer(TransferRec::Leave {
                    transfer,
                    node: thing,
                    lineage: header.lineage,
                    zone: header.zone,
                    pose,
                }),
            ));
            effects.push(entry(
                on,
                Body::Transfer(TransferRec::Arrive {
                    transfer,
                    carried: Vec::new(),
                }),
            ));
        }
        effects.push(Effect {
            envelope: words::envelope(0, now, id, actor, node),
            body: Body::Changes(
                r.changes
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
        let a = match self.write_all(effects) {
            Ok(()) => Answer::Receipt {
                actor,
                sequence,
                intent: id,
                entries: self.receipts.entries(id).to_vec(),
                names: BTreeMap::new(),
            },
            Err(e) => self.refused(actor, sequence, &e),
        };
        if let Some(i) = open
            && let Some(o) = self.open.get(&i)
        {
            let (actor, sequence) = (o.actor, o.sequence);
            self.end(i, |c| c.refusal(actor, sequence, "retired"));
        }
        self.answered(
            key,
            sequence,
            Some(id),
            Some(value),
            &a,
            (vec![reply], stamps),
        );
    }

    /// What `body` holds (its node's children) and, for each, its pose set down on the node the body stands on,
    /// where it is this tick (C3: a leave never takes a thing out of the world with the body). The body's place is the
    /// controller's, read by the one function that knows it, so one in a slot is at the slot's point and one on a rise
    /// at the rise's height (#8813); the tree's only when the controller has none in a frame the tree has. A slot
    /// its thing lists no point for is at its entry's (#8827); in one whose point is not known, or that is under way
    /// about its thing, the body counts as at the thing's middle. Never refused.
    fn held(&self, body: Id, now: Micros) -> Vec<(Id, Pose)> {
        let tree = self.replica.tree();
        let Some(h) = tree.handle(body) else {
            return Vec::new();
        };
        let Some(n) = tree.node(h) else {
            return Vec::new();
        };
        let (Some(parent), Some(birth)) = (n.parent(), n.place()) else {
            return Vec::new();
        };
        let told = self
            .bodies
            .as_ref()
            .and_then(|b| b.runner.controller.body(body))
            .map(|b| (b.pose.frame, b.pose.position, b.pose.support));
        let last = Frame {
            node: parent,
            slot: n.slot(),
        };
        let points = |thing, slot| crate::edit_places::point_of(tree, &self.boot, thing, slot);
        let (on, at) = told
            .into_iter()
            .chain([(last, birth.position, birth.support)])
            .find_map(|(frame, p, support)| {
                let mut at = sim::setdown::body_on(tree, frame, p, &points, now).ok()?;
                // On the surface below a body above it (a jump), not in the air.
                if let Support::Surface { height, .. } = support {
                    at.y = at.y.saturating_sub(height);
                }
                Some((frame.node, at))
            })
            .unwrap_or((parent, birth.position));
        tree.children(h)
            .unwrap_or(&[])
            .iter()
            .filter_map(|&c| {
                let c = tree.node(c)?;
                let pose = Pose {
                    frame: Frame {
                        node: on,
                        slot: None,
                    },
                    position: at,
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: on,
                        height: 0,
                    },
                };
                Some((c.id(), pose))
            })
            .collect()
    }

    /// Writes the entry of open move `id`: event `event` with `{1: body, 2: how (once it ended; its name's bytes, since
    /// an event's text is a namespaced name), 3: [x, y, z] µm,
    /// 4: the node of its frame}`, where the body stands or sits. A move started also names the candidate of its ranked
    /// list it took (C14): `5: its rank` (0 the intent's own) and `6: its target`. Its cause is the intent, so the
    /// receipt finds it.
    fn note(&mut self, id: Id, event: &str, how: Option<&str>, at: Micros) {
        self.note_with(id, event, how, None, at);
    }

    /// [`Clock::note`], with field 7 how far from its target a walk ended, mm, when known (0.133).
    fn note_away(&mut self, id: Id, event: &str, how: Option<&str>, away: Option<u64>, at: Micros) {
        self.away_next = away;
        self.note_with(id, event, how, None, at);
    }

    /// [`Clock::note`], with field 5 the act's deadline, world time µs, when given (C20).
    fn note_with(
        &mut self,
        id: Id,
        event: &str,
        how: Option<&str>,
        due: Option<Micros>,
        at: Micros,
    ) {
        let Some(o) = self.open.get(&id) else { return };
        let mut fields = BTreeMap::from([(1, o.body.to_value())]);
        if let Some((rank, target)) = self.bodies.as_mut().and_then(|b| b.took(id)) {
            fields.insert(5, Value::Uint(rank as u64));
            if let Some(t) = target {
                fields.insert(6, t.to_value());
            }
        }
        if let Some(h) = how {
            fields.insert(2, Value::Bytes(h.as_bytes().to_vec()));
        }
        if let Some(d) = due.and_then(|d| u64::try_from(d).ok()) {
            fields.insert(5, Value::Uint(d));
        }
        if let Some(mm) = self.away_next.take() {
            fields.insert(7, Value::Uint(mm));
        }
        if let Some(w) = self.words_next.take() {
            fields.insert(8, Value::Bytes(w.into_bytes()));
        }
        if let Some(by) = self.held_next.take() {
            fields.insert(11, by.to_value());
        }
        if let Some((thing, kind)) = self.passage_next.take() {
            fields.insert(9, thing.to_value());
            fields.insert(10, Value::Bytes(passage_word(kind).as_bytes().to_vec()));
        }
        if let Some((node, p)) = self.bodies.as_ref().and_then(|b| b.pose(o.body)) {
            let i = |n: i64| {
                u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
            };
            fields.insert(3, Value::Array(vec![i(p.x), i(p.y), i(p.z)]));
            fields.insert(4, node.to_value());
        }
        let effect = Effect {
            envelope: Envelope {
                sequence: self.replica.version(),
                at,
                cause: Cause::Intent(id),
                actor: o.actor,
                audience: Audience::Everyone,
                node: self.replica.header().zone,
            },
            body: Body::Changes(Vec::new()),
            events: Some(vec![Named {
                name: name(event),
                fields,
                changes: Vec::new(),
                rest: BTreeMap::new(),
            }]),
            rest: BTreeMap::new(),
        };
        if let Err(r) = self.write(effect) {
            eprintln!("worldd: a move's entry was not written: {r}");
        }
    }

    /// Applies one entry the world writes itself (a move's, or words', V1b), indexed for receipts and logged with the
    /// tick.
    fn write(&mut self, effect: Effect) -> R<()> {
        self.write_all(vec![effect])
    }

    /// Applies entries the world writes itself as one part, whole or not at all, each numbered in turn from the
    /// replica's version.
    fn write_all(&mut self, effects: Vec<Effect>) -> R<()> {
        let changes = effects
            .iter()
            .any(|e| !matches!(&e.body, Body::Changes(c) if c.is_empty()));
        let p = applied(&mut self.replica, effects)?;
        self.unsealed |= changes;
        self.receipts.index(&p.effects);
        self.effects.extend(p.effects.iter().cloned());
        self.parts.push(Arc::new(p));
        Ok(())
    }

    /// Writes the world's own entries (its utterances, its sky), each envelope's sequence set in turn, as one part
    /// applied to the world and logged with the tick. A part the world refuses is not written, and is named.
    fn write_own(&mut self, effects: Vec<Effect>, what: &str) {
        if let Err(r) = self.try_own(effects) {
            eprintln!("worldd: {what} was not written: {r}");
        }
    }

    /// [`Clock::write_own`], the refusal handed back.
    fn try_own(&mut self, effects: Vec<Effect>) -> R<()> {
        let first = self.replica.version();
        let effects: Vec<Value> = effects
            .into_iter()
            .zip(first..)
            .map(|(mut e, sequence)| {
                e.envelope.sequence = sequence;
                e.to_value()
            })
            .collect();
        let v = Value::Map(BTreeMap::from([
            (1, Value::Bytes(self.replica.header().hash().to_bytes())),
            (2, Value::Array(effects)),
        ]));
        let part = encode(&v)
            .map_err(|e| Refusal {
                name: "encoding",
                detail: e.to_string(),
            })
            .and_then(|b| Part::read(&b));
        self.own_part(part?)
    }

    /// [`Clock::try_own`] for the motion samples and transfers [`motion_effects`] builds (0.132 scaling, #1960): the
    /// same part, its bytes encoded once and not decoded again ([`Part::of_effects`]), since those effects read back
    /// as themselves. At 500 walking Souls the decode was most of the bodies phase's largest cost.
    fn try_own_motion(&mut self, effects: Vec<Effect>) -> R<()> {
        let first = self.replica.version();
        let effects = effects
            .into_iter()
            .zip(first..)
            .map(|(mut e, sequence)| {
                e.envelope.sequence = sequence;
                e
            })
            .collect();
        let part = Part::of_effects(self.replica.header().hash().to_bytes(), effects)?;
        self.own_part(part)
    }

    /// Applies the world's own part `p` and keeps it for the tick's record and frozen copy; refused, nothing changes.
    fn own_part(&mut self, p: Part) -> R<()> {
        self.replica.apply(&p)?;
        self.unsealed = true;
        self.effects.extend(p.effects.iter().cloned());
        self.parts.push(Arc::new(p));
        Ok(())
    }

    /// The bodies' motion on their nodes, at step 3 (#3799): each sample [`Bodies::motion`] gives, world-caused, in the node's
    /// audience, after a change of parent (T1's leave and arrive inside the zone) when its frame changed. One part for
    /// the tick; when the world refuses it, each body's in a part of its own, a refused one named.
    fn write_motion(&mut self, now: Micros) {
        let Some(b) = self.bodies.as_mut() else {
            return;
        };
        let samples = b.motion(self.replica.tree());
        if samples.is_empty() {
            return;
        }
        let all = motion_effects(self.replica.header(), self.replica.version(), now, &samples);
        if self.try_own_motion(all).is_ok() {
            return;
        }
        for s in samples {
            let one = motion_effects(
                self.replica.header(),
                self.replica.version(),
                now,
                std::slice::from_ref(&s),
            );
            if let Err(r) = self.try_own_motion(one) {
                eprintln!(
                    "worldd: {}'s motion was not written: {r}",
                    replica::world_model::show(s.handoff.node)
                );
            }
        }
    }

    /// An envelope of the world's own, at `at` on node `node` (its sequence is set when written).
    fn own(node: Id, at: Micros) -> Envelope {
        Envelope {
            sequence: 0,
            at,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node,
        }
    }

    /// One fire's two entries on the world node at `at` (E6): its changes with its event, then its old timer cleared
    /// and the next set; the next goes on the due list.
    fn put_sky(&mut self, at: Micros, w: Fire) {
        let Some(h) = self.sky.as_mut() else { return };
        let Ok(id) = h.mint.mint() else {
            eprintln!("worldd: the sky's timer ids are spent");
            return;
        };
        let world = h.daylight.world;
        let mut recs = Vec::new();
        if let Some(old) = h.timers.insert(w.timer.clone(), id) {
            recs.push(TimerRec::Clear { timer: old });
        }
        recs.push(TimerRec::Set {
            timer: id,
            due: w.next,
            name: w.timer.clone(),
        });
        let _ = h.due.set(Timer {
            node: world,
            id,
            due: w.next,
            name: w.timer,
        });
        let changes = Effect {
            envelope: Clock::own(world, at),
            body: Body::Changes(recs_of(w.changes)),
            events: w.event.map(|e| vec![e]),
            rest: Rest::new(),
        };
        let timers = Effect {
            envelope: Clock::own(world, at),
            body: Body::Timers(recs),
            events: None,
            rest: Rest::new(),
        };
        self.write_own(vec![changes, timers], "the sky");
    }

    /// The creator's weather a batch asks for (#3695), checked against world time `now`: none when it sets no weather
    /// field on the world node; refused when it sets some but not all, a level is outside 0 to 100, its end is not
    /// after now, or the world has no sky.
    fn weather_asked(
        &self,
        ops: &[edit::Op],
        now: Micros,
    ) -> Result<Option<sim::edit::weather::Asked>, Refused> {
        let tree = self.replica.tree();
        let Some(world) = tree.node(tree.root()).map(|n| n.id()) else {
            return Ok(None);
        };
        let Some(asked) = sim::edit::weather::asked(ops, world) else {
            return Ok(None);
        };
        let asked = asked?;
        if self.sky.is_none() {
            return Err(Refused {
                op: None,
                name: sim::edit::weather::NO_SKY,
                detail: "this world's node has no sky".into(),
            });
        }
        sim::edit::weather::check(asked.levels, now, asked.until)?;
        Ok(Some(asked))
    }

    /// After an undo or redo that set the weather back (#5073 follow-up): E6 takes the world node's weather as it now
    /// stands, its creator's end (none at 0) and its weather timer due at the next change the node holds (at once, if
    /// that has passed). The fields are the undo's; only the timer is written, so the node's hash stays the one the undo
    /// left and its redo is not refused as a conflict.
    fn weather_back(&mut self, now: Micros) {
        let tree = self.replica.tree();
        let Some(f) = tree.node(tree.root()).map(|n| n.fields().clone()) else {
            return;
        };
        let Some(h) = self.sky.as_mut() else { return };
        let Some(next) = f.get(&sky::F_WEATHER_NEXT).and_then(sky::as_int) else {
            return;
        };
        h.daylight.cfg.until = f.get(&sky::F_WEATHER_UNTIL).and_then(sky::as_int);
        let Ok(id) = h.mint.mint() else {
            eprintln!("worldd: the sky's timer ids are spent");
            return;
        };
        let (world, name) = (
            h.daylight.world,
            Name::new(sky::T_WEATHER).expect("a constant name"),
        );
        let due = next.max(now);
        let mut recs = Vec::new();
        if let Some(old) = h.timers.insert(name.clone(), id) {
            let _ = h.due.clear(world, old);
            recs.push(TimerRec::Clear { timer: old });
        }
        recs.push(TimerRec::Set {
            timer: id,
            due,
            name: name.clone(),
        });
        let _ = h.due.set(Timer {
            node: world,
            id,
            due,
            name,
        });
        let timers = Effect {
            envelope: Clock::own(world, now),
            body: Body::Timers(recs),
            events: None,
            rest: Rest::new(),
        };
        self.write_own(vec![timers], "the sky's weather timer");
    }

    /// After the creator's batch commits: E6's weather write (its event, and the weather timer set for its end).
    fn put_weather(&mut self, now: Micros, w: sim::edit::weather::Asked) {
        let Some(h) = self.sky.as_mut() else { return };
        match sim::edit::weather::set(&mut h.daylight, w.kind, w.levels, now, w.until) {
            Ok(write) => self.put_sky(now, write),
            Err(r) => eprintln!("worldd: the creator's weather was not set: {}", r.name),
        }
    }

    /// The mapping this start applies, as its time effect and the zone root's fields in one part (E7b, #3516).
    fn put_clock(&mut self, now: Micros) {
        let Some((applied, latest)) = self.clock.take() else {
            return;
        };
        let zone = self.replica.header().zone;
        let mut effects = Vec::new();
        if !applied.is_empty() {
            effects.push(Effect {
                envelope: Clock::own(zone, now),
                body: Body::Time(applied.into_iter().map(TimeEffect::Mapping).collect()),
                events: None,
                rest: Rest::new(),
            });
        }
        let sets = latest
            .fields()
            .into_iter()
            .map(|(field, to)| Change::Set {
                node: zone,
                field,
                to,
                by: None,
            })
            .collect();
        effects.push(Effect {
            envelope: Clock::own(zone, now),
            body: Body::Changes(recs_of(sets)),
            events: None,
            rest: Rest::new(),
        });
        self.write_own(effects, "the clock's mapping");
    }

    /// Step 1 for the kinds the release added (#4954, [`Config::define`]): at this start's first tick, each its world
    /// neither pins in its header nor defines yet is defined, as a creator's kind is (#3697): a `souls:kind` node at the
    /// zone's root, for everyone, its name the pin, all in one entry of the world's own. The record is left empty: the
    /// world's rules for the kind come from its entries, which keep the entry, and a copy needs only the name, so the
    /// checkpoints and the stream's snapshots do not carry each entry's bytes. The world's log before it is unchanged,
    /// and every copy (a replay, the public stream, a fork) learns the kinds from the entry. When the world refuses the
    /// one entry, each kind is written in an entry of its own, and each refused one is said by name and stays refused
    /// per act (`kind-not-in-header`), as before.
    fn put_kinds(&mut self, now: Micros) {
        let Some((define, mut mint)) = self.define.take() else {
            return;
        };
        if !define.is_empty() {
            self.put_pins(now, define, &mut mint);
        }
        self.serve_activities();
        // Kept for the activities a creator defines later (#7309, [`Clock::define_activities`]).
        self.define = Some((Vec::new(), mint));
    }

    /// [`Clock::put_kinds`]' writing: each of `define` its world neither pins nor defines, a `souls:kind` node named by
    /// it, its ids minted by `mint`.
    fn put_pins(&mut self, now: Micros, define: Definitions, mint: &mut Minter) {
        let tree = self.replica.tree();
        let Some(root) = tree.node(tree.root()).map(|n| n.id()) else {
            return;
        };
        let header = self.replica.header();
        let mut creates = Vec::new();
        let mut names = Vec::new();
        for pin in define {
            if header.kinds.contains(&pin) || replica::kinds::defined::defines(tree, &pin) {
                continue;
            }
            let Ok(node) = mint.mint() else {
                eprintln!("worldd: the kinds added were not defined: no id left");
                return;
            };
            names.push(pin.as_str().to_owned());
            creates.push(Change::Create {
                node,
                kind: Name::new(&replica::kinds::defined::kind().0).expect("souls:kind's name"),
                pose: Pose {
                    frame: Frame {
                        node: root,
                        slot: None,
                    },
                    position: Vec3::ZERO,
                    orientation: Quat::IDENTITY,
                    support: Support::None,
                },
                audience: Audience::Everyone,
                fields: BTreeMap::from([
                    (replica::kinds::defined::NAME, Value::Text(pin)),
                    (replica::kinds::defined::ENTRY, Value::Bytes(Vec::new())),
                ]),
            });
        }
        if creates.is_empty() {
            return;
        }
        let effect = |creates: Vec<Change>| Effect {
            envelope: Clock::own(root, now),
            body: Body::Changes(recs_of(creates)),
            events: None,
            rest: Rest::new(),
        };
        let first = self.parts.len();
        if self.try_own(vec![effect(creates.clone())]).is_ok() {
            println!("kinds defined: {} [{}]", names.len(), names.join(", "));
        } else {
            let mut written = Vec::new();
            for (create, name) in creates.into_iter().zip(names) {
                match self.try_own(vec![effect(vec![create])]) {
                    Ok(()) => written.push(name),
                    Err(r) => eprintln!(
                        "worldd: the kind added {name} was not defined ({}: {}): it is refused per act",
                        r.name, r.detail
                    ),
                }
            }
            println!("kinds defined: {} [{}]", written.len(), written.join(", "));
        }
        // The edit checker's town takes the definitions too, as a set-down's commit (#6802): a creator's first place of
        // an added kind is committed on it before any other edit has rebuilt it.
        if let Some(w) = &self.walkers {
            for part in &self.parts[first..] {
                w.committed(Arc::clone(part), self.replica.version(), None);
            }
        }
    }

    /// #7309: after a creator's edit or its undo, the activities of its definitions are made as the start makes its
    /// entries' ([`crate::activity_kinds`]), when the definitions at the root changed: the engine takes each new one,
    /// with its role parts, and its pin is defined at the next tick as an added kind's is ([`Clock::put_kinds`]), where
    /// the served activities are written again, so the gateway hands them out with the entries. A changed definition
    /// is a new revision with an activity of its own; a kind's newest is the one served, and every revision's is known
    /// (an activity started under an older one runs on, and after a restart). An undone definition's activity is
    /// withdrawn at once (#7320): no new one is made, and each live one ends, its members let go as a leave does
    /// ([`Engine::withdraw`]); its definition and pin keep their bytes.
    fn define_activities(&mut self, update: Option<engine::Physical>) {
        if let Some(catalog) = &update {
            self.structure = Arc::clone(&catalog.structure);
        }
        let tree = self.replica.tree();
        let fulls = definition_basis(tree);
        if fulls == self.defined_seen {
            return;
        }
        let previous = std::mem::replace(&mut self.defined_seen, fulls);
        let definitions = crate::activity_kinds::definitions(tree);
        let made = crate::activity_kinds::of_definitions(&definitions);
        let every = crate::activity_kinds::of_definitions(&crate::activity_kinds::revisions(tree));
        let Some(e) = self.engine.as_mut() else {
            return;
        };
        let new = e.add_activities(tree, &definitions, every.clone(), import_eden::GROUND);
        if let Some(catalog) = update {
            e.physical(tree, &catalog, &previous);
        }
        let names: BTreeSet<Name> = every.iter().map(|a| a.name.clone()).collect();
        let withdrawn: Vec<Name> = self.defined_kinds.difference(&names).cloned().collect();
        if !withdrawn.is_empty() {
            e.withdraw(&withdrawn);
            println!(
                "activities withdrawn from the world: {}",
                withdrawn
                    .iter()
                    .map(|a| replica::world_model::plain(a.as_str()))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        self.defined_kinds = names;
        let header = self.replica.header();
        let pins: Vec<Name> = new
            .iter()
            .map(|a| a.name.clone())
            .filter(|n| !header.kinds.contains(n) && !replica::kinds::defined::defines(tree, n))
            .collect();
        if let Some((define, _)) = self.define.as_mut() {
            define.extend(pins);
        }
        self.role_parts.0 = crate::parts::Parts::read(&self.boot);
        self.role_parts.0.extend(crate::parts::Parts::read(
            &replica::rules::json::Value::Obj(definitions.clone()),
        ));
        // A kind defined or redefined may time things or stop timing them: the next tick reads them again.
        let (ends, kept) = (&mut self.entry_ends.0, &mut self.entry_ends.1);
        *ends = crate::entry_ends::Ends::read(&self.boot);
        kept.redefined(ends, &replica::rules::json::Value::Obj(definitions.clone()));
        if !new.is_empty() {
            println!(
                "activities defined in the world: {}",
                new.iter()
                    .map(|a| replica::world_model::plain(a.name.as_str()))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        // Served: the start's, but in place of a defined kind's, its newest revision's.
        let defined: Vec<&str> = definitions.iter().map(|(k, _)| k.as_str()).collect();
        let kinds: Vec<replica::activity::ActivityKind> = e
            .activity_kinds()
            .into_iter()
            .filter(|k| e.knows(&k.name))
            .filter(|k| {
                made.iter().any(|m| m.name == k.name)
                    || !replica::world_model::plain(k.name.as_str())
                        .strip_suffix("_activity")
                        .is_some_and(|base| defined.contains(&base))
            })
            .collect();
        // Served again only when what it is made from changed: a definition with no activity (a chair) serves nothing.
        let from = kinds
            .iter()
            .map(|k| k.name.as_str().to_owned())
            .chain(
                definitions
                    .iter()
                    .filter(|(d, _)| {
                        made.iter().any(|m| {
                            replica::world_model::plain(m.name.as_str()) == format!("{d}_activity")
                        })
                    })
                    .map(|(d, e)| format!("{d}={}", e.to_json())),
            )
            .collect::<Vec<_>>()
            .join("\n");
        if from != self.served_from {
            self.served_from = from;
            self.serve_again = Some((definitions, kinds));
        }
    }

    /// [`Clock::define_activities`]' served activities, written once their pins are defined.
    fn serve_activities(&mut self) {
        if let (Some(again), Some(tx)) = (self.serve_again.take(), &self.served_activities) {
            let _ = tx.send(again);
        }
    }

    /// Step 1, at this start's first tick (#5068): what the world's default body is made of, on the world's root
    /// ([`replica::bodies::F_DEFAULT_FAMILY`]): the kind and the family this start gives a joining Soul's body
    /// ([`Join`]), so a view reads which slot is which hand from the world. Written only when the root does not hold
    /// exactly that, so a restart of an unchanged world writes nothing; a world that births no bodies writes none.
    fn put_family(&mut self, now: Micros) {
        if std::mem::replace(&mut self.family_put, true) {
            return;
        }
        let Some(l) = self.life.as_ref() else { return };
        let to = replica::bodies::default_family(&l.kind, &l.family);
        let tree = self.replica.tree();
        let Some(root) = tree.node(tree.root()) else {
            return;
        };
        let field = replica::bodies::F_DEFAULT_FAMILY;
        if root.fields().get(&field) == Some(&to) {
            return;
        }
        let world = root.id();
        let set = Effect {
            envelope: Clock::own(world, now),
            body: Body::Changes(recs_of(vec![Change::Set {
                node: world,
                field,
                to,
                by: None,
            }])),
            events: None,
            rest: Rest::new(),
        };
        self.write_own(vec![set], "the default body's family");
    }

    /// Step 1 at a start's first tick: where the world's host puts new Souls ([`Join::entry`], `world.json`'s arrival
    /// else its entry) on the world's root ([`replica::arrival::F_POINT`], #6723), so a creator's copy holds it.
    /// Written only when the root does not hold exactly that, so a restart of an unchanged world writes nothing; a
    /// world that births no bodies writes none.
    fn put_point(&mut self, now: Micros) {
        if std::mem::replace(&mut self.point_put, true) {
            return;
        }
        let Some(l) = self.life.as_ref() else { return };
        let to = replica::arrival::point_value(l.at.1);
        let tree = self.replica.tree();
        let Some(root) = tree.node(tree.root()) else {
            return;
        };
        let field = replica::arrival::F_POINT;
        if root.fields().get(&field) == Some(&to) {
            return;
        }
        let world = root.id();
        let set = Effect {
            envelope: Clock::own(world, now),
            body: Body::Changes(recs_of(vec![Change::Set {
                node: world,
                field,
                to,
                by: None,
            }])),
            events: None,
            rest: Rest::new(),
        };
        self.write_own(vec![set], "where the host puts new Souls");
    }

    /// Step 1 for the world node's sky (E6, #3369): a first start's settings and first light, date and weather at
    /// world time `now`; then each of its timers due before the next tick's start, fired at its due time against what
    /// the node announces then, in K9's order. Nothing runs between changes, so a world that catches up 48 hours
    /// writes what one stepped writes.
    fn fire_sky(&mut self, now: Micros) {
        let Some(h) = self.sky.as_mut() else { return };
        if std::mem::take(&mut h.first) {
            let world = h.daylight.world;
            let sets = h
                .daylight
                .cfg
                .fields()
                .into_iter()
                .map(|(field, to)| Change::Set {
                    node: world,
                    field,
                    to,
                    by: None,
                })
                .collect();
            let started = h.daylight.start(now);
            let settings = Effect {
                envelope: Clock::own(world, now),
                body: Body::Changes(recs_of(sets)),
                events: None,
                rest: Rest::new(),
            };
            self.write_own(vec![settings], "the sky's settings");
            match started {
                Ok(writes) => {
                    for w in writes {
                        self.put_sky(now, w);
                    }
                }
                Err(r) => eprintln!("worldd: the sky did not start: {r}"),
            }
        }
        let before = now + self.tick_us;
        loop {
            let Some(h) = self.sky.as_mut() else { return };
            let Some(t) = h.due.fire(before) else { return };
            let tree = self.replica.tree();
            let announced = tree.node(tree.root()).and_then(|n| Sky::read(n.fields()));
            let Some(announced) = announced else {
                eprintln!(
                    "worldd: the world node announces no sky; {} not fired",
                    t.name.as_str()
                );
                continue;
            };
            match h.daylight.fire(&t.name, t.due, &announced) {
                Ok(w) => self.put_sky(t.due, w),
                Err(r) => eprintln!("worldd: the sky's {} did not fire: {r}", t.name.as_str()),
            }
        }
    }

    /// Step 1 for loose things (F10b, #3476): each end due before the next tick's start, written at its due time.
    fn fire_loose(&mut self, now: Micros) {
        let before = now + self.tick_us;
        while let Some(e) = self.loose.next(self.replica.tree(), before) {
            self.write_own(vec![e], "a loose thing's end");
        }
    }

    /// E14b: the links [`acts::Acts::untie`] ends, one world entry at each link's node, in this tick.
    fn untie(&mut self, now: Micros) {
        let acts::Untied {
            links: ends,
            leaves,
            out_of_reach,
            written,
        } = self
            .forms
            .untie(self.replica.tree(), self.bodies.as_ref(), now);
        if ends.is_empty() {
            return;
        }
        let tree = self.replica.tree();
        // #6608: a thing whose last holder has gone is left as its own leave leaves it (a played thing falls silent):
        // its fields set in the same tick, once none of the tie's links is left at it after these.
        let gone: BTreeSet<Id> = ends.iter().map(|(_, l)| *l).collect();
        let left: Vec<Effect> = leaves
            .into_iter()
            .filter(|q| {
                !tree.links_at(q.node).iter().any(|e| {
                    !gone.contains(&e.link) && q.links.iter().any(|t| t == tree.ty(e).as_str())
                })
            })
            .filter_map(|q| {
                // In the thing's own audience, as its own leave writes it (a set in another is refused).
                let audience = tree.handle(q.node).and_then(|h| tree.node(h))?.audience();
                Some((q, audience))
            })
            .map(|(q, audience)| Effect {
                envelope: Envelope {
                    sequence: 0,
                    at: now,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience,
                    node: q.node,
                },
                body: Body::Changes(
                    q.sets
                        .into_iter()
                        .map(|(field, to)| ChangeRec {
                            change: Change::Set {
                                node: q.node,
                                field,
                                to,
                                by: None,
                            },
                            rest: Rest::new(),
                        })
                        .collect(),
                ),
                events: None,
                rest: Rest::new(),
            })
            .collect();
        // #7943: a near role's member gone beyond its reach is told why, at the thing
        let told = |node: Id, at: u64| {
            vec![replica::effects::Event {
                name: Name::new(sim::activity::ENDED).expect("a name"),
                fields: BTreeMap::from([
                    (1, node.to_value()),
                    (
                        2,
                        Value::Text(Name::new(acts::OUT_OF_REACH).expect("a name")),
                    ),
                ]),
                changes: vec![at],
                rest: Rest::new(),
            }]
        };
        let plain = |(node, link): &(Id, Id)| {
            let mut e = taken_down(tree, *node, *link, now)?;
            e.events = out_of_reach.contains(link).then(|| told(*node, 0));
            Some(e)
        };
        let unlinks: Vec<Effect> = ends.iter().filter_map(plain).collect();
        if written.is_empty() {
            self.write_own(unlinks, "links left with their place");
        } else {
            // #8297: a thing whose own leave passes a link on or takes back what it gave is left as that leave leaves
            // it, the other links only taken down. Refused, every link is still taken down: none stays with one gone.
            let taken = acts::unlinked(&written);
            let mut effects = written;
            for e in &mut effects {
                let Body::Changes(c) = &e.body else { continue };
                let far = c.iter().position(
                    |r| matches!(r.change, Change::Unlink { link } if out_of_reach.contains(&link)),
                );
                if let Some(i) = far {
                    e.events = Some(told(e.envelope.node, i as u64));
                }
            }
            effects.extend(
                ends.iter()
                    .filter(|(_, l)| !taken.contains(l))
                    .filter_map(plain),
            );
            if let Err(r) = self.try_own(effects) {
                eprintln!(
                    "worldd: leave-unwritten: things left by another act keep what they gave, their links only taken down: {r}"
                );
                self.write_own(unlinks, "links left with their place");
            }
        }
        // Their own part, after the unlinks: a set refused never keeps a link alive.
        if !left.is_empty() {
            self.write_own(left, "things left as their own leave leaves them");
        }
    }

    /// After step 4 (F10b, #3476): each thing the tick's acts made loose gets its end, each made kept loses it.
    fn set_loose(&mut self, now: Micros) {
        if self.loose.idle() {
            return;
        }
        let mut nodes = Ends::touched(&self.effects);
        nodes.extend(self.unlinked.drain(..));
        let timers = self.loose.after(self.replica.tree(), nodes, now);
        if !timers.is_empty() {
            self.write_own(timers, "loose things' timers");
        }
    }

    /// Steps 1 to 3 for the bodies (I4b): their due timers, skills and controller, to world time `now`; each move that
    /// ended is answered: a receipt naming its entries when done, else its reason by name. Each utterance a step
    /// started is written with its hearers (B11, #3369): the speaker's entry, as `sim::speech::entry` makes it.
    fn step_bodies(&mut self, now: Micros) {
        let Some(b) = self.bodies.as_mut() else {
            // A world with no bodies still fires its forms' timers (#3991): a form with no steps there sets one (a
            // bell's fade), and one never fired stayed due, so the world never slept and the thing stayed as it was.
            let tick = u64::try_from(self.tick).unwrap_or(0);
            self.forms.tick(self.replica.tree(), None, tick, now);
            return;
        };
        // The loads being carried, where their last samples have them: walkers keep apart from each (moving-group rule
        // 3), as the walkers' map learns a load's place only when it is set down or seated.
        if let Some(e) = self.engine.as_ref() {
            // An act may have ended a join after the previous place pass, even if the body joined again.
            b.retain_place_walks(|a, body, join| join.is_none_or(|id| e.join_current(a, body, id)));
            let walks = b.place_walks();
            b.runner
                .place_partners(walks.into_iter().filter_map(|(a, body)| {
                    e.place_partner(a, body).map(|partner| (a, body, partner))
                }));
            b.runner
                .carrying(e.carried_loads(self.replica.tree(), &b.runner.controller));
            b.runner.crews(e.crew_bodies(self.replica.tree()));
            // Two walking hand in hand hold each other: a follow with a place beside its leader.
            let beside = e.following().into_iter();
            b.runner.holding_each_other(
                beside.filter_map(|(_, leader, follower, _, w)| w.map(|_| (leader, follower))),
            );
            let mut memberships: BTreeMap<Id, BTreeSet<Id>> = BTreeMap::new();
            let groups = e.activity_groups();
            b.runner
                .holders(actual_holders(self.replica.tree(), &groups));
            for (activity, members) in groups {
                for body in members {
                    memberships.entry(body).or_default().insert(activity);
                }
            }
            b.runner.activity_memberships(memberships);
        } else {
            b.runner.place_partners([]);
            b.runner.holders(BTreeSet::new());
        }
        // #6300: a crew's bodies and the load they carry take each tick of the controller together, or the crew stands.
        let mut ended = match self.engine.as_mut() {
            Some(e) => {
                let mut joint = e.joint(self.replica.tree(), &b.town.versions);
                // #8513: beside the world, so a walk to a thing ends where the thing is now.
                b.step_jointly_in(self.replica.tree(), now, &mut joint)
            }
            None => b.step_jointly_in(self.replica.tree(), now, &mut sim::controller::Alone),
        };
        self.follow_walks.ended(&ended);
        let orders = std::mem::take(&mut b.orders.log);
        let wind = std::mem::take(&mut b.wind_log);
        let mut deadlines = Vec::new();
        let mut made_way = Vec::new();
        for (id, walk) in &mut self.walks {
            let (planned, blocked) = walk.step(b, now);
            if let Some(p) = planned {
                deadlines.push((*id, p.due, Some(p.expected)));
            }
            // The only way is blocked (0.132 A2-3): the still bodies on it are stepped aside once, by the world, and
            // the walk goes on; a walk that stalls again, or that nothing could be stepped aside for, ends blocked.
            if blocked {
                let aside = if walk.make_way_once() {
                    b.make_way(walk.body())
                } else {
                    Vec::new()
                };
                if !aside.is_empty() {
                    made_way.push((walk.body(), aside));
                } else if b.cancel(*id) == Some(Cut::Stopped) {
                    ended.push((*id, Err(acts::BLOCKED.to_owned())));
                }
            }
        }
        // Where the planner's answers came back late (K18b), for the recorder: a replay takes them at the same tick.
        for (at, taken) in b.late() {
            self.inputs.push(Input::Planned {
                at: u64::try_from(at).unwrap_or(0),
                taken,
            });
        }
        let heard = std::mem::take(&mut b.heard);
        if !orders.is_empty() {
            self.write_orders(orders, "standing orders");
        }
        if !wind.is_empty() {
            self.write_own(wind, "the wind-down");
        }
        for (speaker, said, at) in heard {
            let e = speech::entry(Clock::own(speaker, at), speaker, &said);
            self.write_own(vec![e], "an utterance");
        }
        for (walker, aside) in made_way {
            let made: Vec<Effect> = aside
                .into_iter()
                .map(|(body, from, to)| made_way_entry(now, walker, body, from, to))
                .collect();
            self.write_own(made, "a still body stepped aside");
        }
        for (id, due, expected) in deadlines {
            self.run_started(id, due, expected, now);
        }
        for (id, how) in ended {
            self.settle(id, how, now);
        }
        let tick = u64::try_from(self.tick).unwrap_or(0);
        // The places back from the checker (#6520), judged by the forms as the bodies stand now.
        for (key, checked) in std::mem::take(&mut self.made) {
            self.forms.made(key, checked);
        }
        self.forms
            .tick(self.replica.tree(), self.bodies.as_mut(), tick, now);
        if let (Some(e), Some(b)) = (self.engine.as_mut(), self.bodies.as_mut()) {
            e.controller_tick = Some(b.runner.tick);
            // #8305: how far the clock has got, for the waits this tick starts on work done off the clock thread.
            e.newest_due = self.newest_due;
            e.tick(
                self.replica.tree(),
                &mut b.runner.controller,
                &mut b.slots,
                &b.town,
                now,
            );
            // 0.135 G3: members of an activity just started walk to their places; its moves begin once all have, or
            // are left off theirs where nothing more would move them (#7044).
            // A walk to a place no longer pending (its member left) ends here too. A member of any activity with
            // places that is already acting on its own (a harvest's pick sent as the offer was accepted, a tea made
            // while a hug is accepted) is placed where it stands: the place walk, a walk of its own Soul, would end
            // that act (`claim-taken`, intents rule 10). Its moves, if any, begin from there or are left out, as for
            // a seated member.
            let moving = b.runner.running_bodies();
            let place_walks = b.place_walks();
            let (acting, mut todo): (Vec<_>, Vec<_>) = e
                .pending_places(&b.runner.controller, &moving, &place_walks, &mut b.town)
                .into_iter()
                .partition(|t| self.forms.acting(t.1));
            // The members of an activity whose entry gives them their steps walk under their joins (the fifth order),
            // each walk said as its step once it is under way.
            let mut joins = e.member_joins(&todo);
            let regular = todo.len();
            e.member_builds(
                self.replica.tree(),
                &self.engine_acts,
                b,
                now,
                &mut todo,
                &mut joins,
                |a, body| {
                    self.forms.acting(body)
                        || self.moving.iter().any(|(_, m)| m.body == body)
                        || self.forming.iter().any(|(_, act, ..)| act.body == body)
                        || (moving.contains(&body) && !place_walks.contains(&(a, body)))
                },
                &place_walks,
            );
            let (mut taken, walked) = b.take_places_by(&todo, &joins);
            e.build_places_taken(
                self.replica.tree(),
                &todo[regular..],
                &joins,
                &mut taken,
                now,
            );
            taken.placed.extend(acting.iter().map(|t| (t.0, t.1)));
            e.placed(self.replica.tree(), &mut b.runner.controller, &taken, now);
            if !joins.is_empty() {
                e.member_steps_said(
                    self.replica.tree(),
                    &mut b.runner.controller,
                    &todo,
                    &walked,
                    &joins,
                    now,
                );
            }
        }
    }

    /// The seat a sit by kind takes as its form starts (#3178), on the clock thread, one sit at a time: the thing of the
    /// selector's kind in its node, whose own sit form (a walk to its nearest free slot, then the sit) a named sit runs,
    /// with the free slot nearest the body ([`Bodies::seat_by_kind`]); a seat another run is on its way to and a thing
    /// private to another are not free. Its form then takes the slot as for a named sit, so a burst of sits fills
    /// every seat. None free is refused `place.none-free`, naming the next step: the nearest free seat of another
    /// kind there, else to wait for a seat to be left; no seat of the kind there at all, `place.none-of-kind`, which
    /// waiting never clears.
    ///
    /// From the open ground (the selector's node is the town's ground) a seat in a place on it (a hall, a room of a
    /// building) is named by that place's id ([`Clock::place_named`]), which the client reads as its title as `look`
    /// names places, and how far it is: the bound seat's, in the words its act's end writes (the second of the pair);
    /// none free, the nearest seat of the kind the Soul may use, in the refusal. Elsewhere, and for a seat right on
    /// the open ground, the words are as before.
    fn seat_by_kind(
        &self,
        selector: &Selector,
        asked: &Intent,
        body: Id,
        now: Micros,
    ) -> Result<((Id, String), Option<String>), Refusal> {
        let Selector::FreeSlot { kind, node, .. } = selector;
        let kind = kind.as_str();
        let (tree, room) = (self.replica.tree(), replica::world_model::show(*node));
        let refused = |name, detail: String| Err(Refusal { name, detail });
        let Some(b) = self.bodies.as_ref() else {
            return refused("bodies-off", "the world has no bodies".into());
        };
        if b.runner.controller.body(body).is_none() {
            return refused("body-unknown", replica::world_model::show(body));
        }
        let soul = match asked.actor {
            Actor::Soul(s) => s,
            _ => body,
        };
        // The seat's own sit form, read as a named sit's: the intent aimed at the thing, with no arguments.
        let probe = std::cell::RefCell::new(Intent {
            parameters: BTreeMap::new(),
            ..asked.clone()
        });
        let mine = |t: Id| replica::who_may::private_to(tree, t, soul).is_none();
        let fits = |t: Id| {
            probe.borrow_mut().target = Some(Target::Node(t));
            mine(t) && self.forms.fixture_sit(tree, &probe.borrow())
        };
        let taken = |t: Id, s: u64| self.forms.seat_reserved(b, t, s, body, now);
        // From the open ground: the place on it holding seat `t`, `gap` µm² away, and how far, in metres to 0.1 m.
        let outdoors = *node == b.town.ground;
        let place = |t: Id, gap: i128| {
            let named = replica::world_model::show(place_of(tree, t, *node)?);
            let dm = (u128::try_from(gap).unwrap_or(0).isqrt() + 50_000) / 100_000;
            Some(format!("in {named}, {}.{} m away", dm / 10, dm % 10))
        };
        if let Some((t, gap)) = b.seat_by_kind(*node, Some(kind), body, &fits, &taken) {
            let form = asked.verb.as_str().split_once(':').map_or("sit", |f| f.1);
            let words = outdoors
                .then(|| place(t, gap))
                .flatten()
                .map(|p| format!("{kind} {} {p}", replica::world_model::show(t)));
            return Ok(((t, form.to_owned()), words));
        }
        // The next step: the nearest free seat of any kind there, else to wait (only where a seat of the kind is).
        let other = b
            .seat_by_kind(*node, None, body, &fits, &taken)
            .map(|(t, _)| {
                let of = tree
                    .handle(t)
                    .and_then(|h| tree.node(h))
                    .map_or(String::new(), |n| {
                        replica::world_model::plain(n.kind().as_str()).to_owned()
                    });
                format!(
                    "the nearest free place to sit there is {} ({of}): sit on it",
                    replica::world_model::show(t)
                )
            });
        if !b.has_kind(*node, kind) {
            return refused(
                "place.none-of-kind",
                format!(
                    "no {kind} to sit on in {room}{}",
                    other.map_or(String::new(), |o| format!("; {o}"))
                ),
            );
        }
        // From the open ground, the place holding the nearest seat of the kind the Soul may use (each one held).
        let near = outdoors
            .then(|| b.nearest_of_kind(*node, kind, body, &|t| mine(t)))
            .flatten()
            .and_then(|(t, gap)| place(t, gap))
            .map_or(String::new(), |p| format!(" (the nearest {kind} is {p})"));
        refused(
            sim::commit::bind::NONE_FREE,
            match other {
                Some(o) => {
                    format!("no {kind} free in {room}{near}; {o}, or wait for one to be left")
                }
                None => {
                    format!(
                        "every place to sit in {room} is held, or nobody can stand at it{near}: wait for one to be left"
                    )
                }
            },
        )
    }

    /// A sit list holding a sit by kind (#3178), started rank by rank as its form starts: a run of named ranks with
    /// the caller's arguments, as any act's candidates; a selector's seat bound then ([`Clock::seat_by_kind`]), with
    /// no arguments, its form's own pick taking the chosen thing's free slot. The first that starts is the act, and
    /// only a selector's seat has its place named in the act's end; none, the first rank's refusal.
    #[allow(clippy::too_many_arguments)]
    fn start_ranked(
        &mut self,
        id: Id,
        ranks: &[Rank],
        asked: &Intent,
        body: Id,
        args: &acts::Args,
        intent: sim::forms::Intent,
        tick: u64,
        now: Micros,
    ) -> Result<sim::forms::Asked, Refusal> {
        let none = acts::Args::default();
        let mut first = None;
        let mut at = 0;
        while at < ranks.len() {
            let (candidates, args, place) = match &ranks[at] {
                Rank::Kind(selector) => {
                    at += 1;
                    match self.seat_by_kind(selector, asked, body, now) {
                        Ok((c, place)) => (vec![c], &none, place),
                        Err(r) => {
                            first.get_or_insert(r);
                            continue;
                        }
                    }
                }
                Rank::Offered(form) => {
                    at += 1;
                    match self.start_offered(id, form, asked, body, args, intent, tick, now) {
                        Ok(a) => return Ok(a),
                        Err(r) => {
                            first.get_or_insert(r);
                            continue;
                        }
                    }
                }
                Rank::Named(..) => {
                    let mut run = Vec::new();
                    while let Some(Rank::Named(t, form)) = ranks.get(at) {
                        run.push((*t, form.clone()));
                        at += 1;
                    }
                    (run, args, None)
                }
            };
            match self.forms.start(
                self.replica.tree(),
                self.bodies.as_mut(),
                body,
                &candidates,
                args,
                intent,
                tick,
                now,
            ) {
                Ok(a) => {
                    if let Some(p) = place {
                        self.chosen.insert(id, p);
                    }
                    return Ok(a);
                }
                Err(r) => {
                    first.get_or_insert(r);
                }
            }
        }
        Err(first.unwrap_or_else(|| Refusal {
            name: "no_candidate",
            detail: String::new(),
        }))
    }

    /// A bare act word (#7290): `form` started on the nearest thing near that offers it and whose own start admits the
    /// body (its free places, its needs, its reach), trying the nearest [`OFFERED_TRIES`] in order. A thing with places
    /// is near when one is free on the body's own floor. The walk there is the form's own: one blocked on the way ends
    /// the act blocked, and is not handed to the next: only a list of named things goes on ([`Clock::next_listed`]),
    /// as its Soul chose each of them. The act's end names the
    /// thing chosen and how far it was. None admitting it, refused as the nearest refused, naming the nearest
    /// [`OFFERED_NAMED`] that offer it; none offering it, `form-not-offered`.
    #[allow(clippy::too_many_arguments)]
    fn start_offered(
        &mut self,
        id: Id,
        form: &str,
        asked: &Intent,
        body: Id,
        args: &acts::Args,
        intent: sim::forms::Intent,
        tick: u64,
        now: Micros,
    ) -> Result<sim::forms::Asked, Refusal> {
        let refused = |name, detail: String| Err(Refusal { name, detail });
        let Some(b) = self.bodies.as_ref() else {
            return refused("bodies-off", "the world has no bodies".into());
        };
        let tree = self.replica.tree();
        let Some((frame, at)) = b.pose(body) else {
            return refused("body-unknown", replica::world_model::show(body));
        };
        let root = tree.root();
        let from = tree
            .handle(frame)
            .and_then(|h| sim::ground::scene::xform_to(tree, h, root).ok())
            .and_then(|x| x.point(at).ok());
        let soul = self.soul_of(asked.actor, body);
        let c = &b.runner.controller;
        let may = |t: Id| {
            t != body
                && c.body(t).is_none()
                && replica::who_may::private_to(tree, t, soul).is_none()
        };
        // What offers the form is said first: a world where nothing does refuses it so, wherever the body stands.
        let all = self
            .forms
            .offering(tree, form, from.unwrap_or(Vec3::ZERO), &may);
        if all.is_empty() {
            return refused("form-not-offered", format!("nothing here offers {form}"));
        }
        if from.is_none() {
            return refused("body-unknown", replica::world_model::show(body));
        }
        // Near: a thing with places has one free on the floor the body stands on (the walk's own floor, as a sit by
        // kind keeps to its room); every place held, or on another floor, it is passed over before any try.
        // A seated or lying body's frame is its seat's thing: its floor is that seat's.
        let floor = b.slots.held_place(body).map_or(frame, |p| p.floor);
        // The thing whose place the body holds stays near: its own form judges a sit asked from it (#7272).
        let held = b.slots.held_by(body);
        let open = |t: Id| match b.slots.place(t) {
            None => true,
            Some(_) if held == Some(t) => true,
            Some(_) => b
                .slots
                .free_unless(c, body, t, &|s| {
                    self.forms.seat_reserved(b, t, s, body, now)
                })
                .and_then(|s| b.slots.place_in(t, s))
                .is_some_and(|p| p.floor == floor),
        };
        let near: Vec<_> = all.iter().filter(|(_, t, _)| open(*t)).cloned().collect();
        let metres = |gap: i128| {
            let dm = (u128::try_from(gap).unwrap_or(0).isqrt() + 50_000) / 100_000;
            format!("{}.{} m", dm / 10, dm % 10)
        };
        let named = |few: &[(i128, Id, String)]| {
            few.iter()
                .map(|(gap, t, kind)| {
                    format!(
                        "{kind} {} ({} away)",
                        replica::world_model::show(*t),
                        metres(*gap)
                    )
                })
                .collect::<Vec<_>>()
                .join(", ")
        };
        if near.is_empty() {
            let few = &all[..all.len().min(OFFERED_NAMED)];
            return refused(
                "form-none-near",
                format!(
                    "nothing free on this floor offers {form}; the nearest that do: {}",
                    named(few)
                ),
            );
        }
        let mut first: Option<Refusal> = None;
        for (gap, t, kind) in near.iter().take(OFFERED_TRIES) {
            match self.forms.start(
                self.replica.tree(),
                self.bodies.as_mut(),
                body,
                &[(*t, form.to_owned())],
                args,
                intent,
                tick,
                now,
            ) {
                Ok(a) => {
                    self.chosen.insert(
                        id,
                        format!(
                            "{kind} {} {} away",
                            replica::world_model::show(*t),
                            metres(*gap)
                        ),
                    );
                    return Ok(a);
                }
                Err(r) => {
                    first.get_or_insert(r);
                }
            }
        }
        let r = first.expect("at least one tried");
        let few = &near[..near.len().min(OFFERED_NAMED)];
        Err(Refusal {
            name: r.name,
            detail: format!(
                "{}{}the nearest that offer {form}: {}",
                r.detail,
                if r.detail.is_empty() { "" } else { "; " },
                named(few)
            ),
        })
    }

    /// An act on named things (#8276): the first of its alternatives still to try that can start, best first, each
    /// checked now. None can: the first's refusal, with every other's once a walk of the list was blocked.
    fn start_listed(
        &mut self,
        id: Id,
        act: Act,
        args: acts::Args,
        intent: sim::forms::Intent,
        tick: u64,
        now: Micros,
    ) -> Result<sim::forms::Asked, Refusal> {
        let mut l = self.listed.remove(&id).map(|(.., l)| l).unwrap_or_default();
        let walked = !l.failed.is_empty();
        // Gone since, or given a later act of its own, the body tries no more of the list: it ends as it would have.
        if walked && (self.later_act(id, act.body, l.blocked) || !self.body_here(act.body)) {
            l.next = act.candidates.len();
        }
        while let Some(c) = act.candidates.get(l.next) {
            l.next += 1;
            match self.forms.start(
                self.replica.tree(),
                self.bodies.as_mut(),
                act.body,
                &[(c.this, c.form.clone())],
                &args,
                intent,
                tick,
                now,
            ) {
                Ok(a) => {
                    if act.candidates.len() > 1 {
                        self.listed.insert(id, (act, intent, args, l));
                    }
                    return Ok(a);
                }
                Err(r) => l.failed.push((c.clone(), r)),
            }
        }
        let first = l.failed.first().map(|(_, r)| r.clone());
        Err(
            if walked { l.refusal() } else { first }.unwrap_or_else(|| Refusal {
                name: "no_candidate",
                detail: String::new(),
            }),
        )
    }

    /// The walk to the alternative a list had started ended blocked, `why` saying by what, before anything of it was
    /// done (#8276): the next is started at the coming tick, as a new act's is ([`Clock::start_listed`]), within the
    /// same intent's expiry, unless the body has a later act of its own ([`Clock::later_act`]) by then, or is gone. `false` when the act ends here instead:
    /// not such a list, or not such an end; with none left, its refusal is the whole list's.
    fn next_listed(&mut self, id: Id, why: &mut Option<String>, how: &mut String) -> bool {
        let Some((act, intent, args, mut l)) = self.listed.remove(&id) else {
            return false;
        };
        if !self.forms.stopped_short(id) {
            return false;
        }
        let Some(at) = l.next.checked_sub(1).and_then(|n| act.candidates.get(n)) else {
            return false;
        };
        l.failed.push((
            at.clone(),
            Refusal {
                name: acts::BLOCKED,
                detail: why.clone().unwrap_or_default(),
            },
        ));
        l.blocked = self.tick;
        if l.next < act.candidates.len() && !self.later_act(id, act.body, l.blocked) {
            self.forming.push((id, act.clone(), intent, args.clone()));
            self.listed.insert(id, (act, intent, args, l));
            return true;
        }
        if let Some(r) = l.refusal() {
            *how = r.name.to_owned();
            *why = Some(r.detail);
        }
        false
    }

    /// Whether `body` was given another intent, by any door (a walk, a sit, a form, a standing order, an engine act
    /// answered at once, even words), after intent `id` and in tick `since` or later, or holds a form run: a list of
    /// `id` then tries no more (#8276). One taken earlier, while the list's run went on, did not end that run: it goes
    /// beside it, unless it is still open (a walk or sit at its checker, a sit, lie or rise waiting for its reach, a
    /// lift waiting for its way). So a list never takes the legs from a later act, and at worst ends where it ended
    /// before #8276.
    fn later_act(&self, id: Id, body: Id, since: i64) -> bool {
        let this_tick = self
            .inputs
            .iter()
            .any(|i| matches!(i, Input::Intent { id: k, soul, .. } if *soul == body && *k > id));
        this_tick
            || self
                .taken
                .get(&body)
                .is_some_and(|(k, at)| *k > id && *at >= since)
            || self.open.iter().any(|(k, o)| *k > id && o.body == body)
            || self.forms.forms.running(body)
    }

    /// Whether `body` is still among the bodies (a Soul that left has none).
    fn body_here(&self, body: Id) -> bool {
        self.bodies
            .as_ref()
            .is_some_and(|b| b.runner.controller.body(body).is_some())
    }

    /// Hands the form acts taken since the last tick to the form runner (C2): each starts its run, joins the one
    /// going for its intent, gets its first receipt again, or is refused by name.
    fn start_forms(&mut self, now: Micros) {
        let tick = u64::try_from(self.tick).unwrap_or(0);
        // One snapshot of the bodies for all of this tick's starts: none of them moves a body (S10).
        self.forms.hold_sight();
        for (id, act, intent, args) in std::mem::take(&mut self.forming) {
            let by_kind = self.by_kind.remove(&id);
            let Some(o) = self.open.get(&id) else {
                continue;
            };
            let (actor, sequence) = (o.actor, o.sequence);
            if expired(o.expiry, now) {
                self.end(id, |c| c.refusal(actor, sequence, "intent.expired"));
                continue;
            }
            let again = self.listed.contains_key(&id);
            let r = match by_kind {
                Some((ranks, asked)) => {
                    self.start_ranked(id, &ranks, &asked, act.body, &args, intent, tick, now)
                }
                None => self.start_listed(id, act, args, intent, tick, now),
            };
            match r {
                Ok(sim::forms::Asked::Applied(_)) => self.form_ended(id, "done".into(), None, now),
                Ok(sim::forms::Asked::Started(run)) => self.form_started(id, run, now),
                Ok(_) => {}
                // A list whose last alternatives cannot start ends as the run before them would have (#8276).
                Err(r) if again => self.form_ended(id, r.name.to_owned(), Some(r.detail), now),
                Err(r) => self.end(id, |c| c.refused(actor, sequence, &r)),
            }
        }
        self.forms.release_sight();
        // Lifts whose ways came back run again first, in the order they were asked (0.135 R2); a lift whose deadline
        // passed waits no longer, and its way is dropped, as is the way of a lift ended any other way since.
        let mut acts = Vec::new();
        if let Some(e) = self.engine.as_mut() {
            for (ask, way) in std::mem::take(&mut self.ways_back) {
                if !self.open.contains_key(&ask.intent) {
                    e.way_late(ask.intent);
                    continue;
                }
                acts.extend(e.way_back(ask, way));
            }
            // #5067: acts held while a carry's lift or set-down ran, whose track has ended: run again, answered now.
            acts.extend(e.reruns());
            self.engine_done.extend(e.answered());
        }
        // The way thread ended: every lift still waiting for a way is refused by name, and none waits again.
        if std::mem::take(&mut self.ways_gone) {
            let waiting = self
                .engine
                .as_ref()
                .map(Engine::waiting_ids)
                .unwrap_or_default();
            for id in waiting {
                if let Some(e) = self.engine.as_mut() {
                    e.way_late(id);
                }
                if let Some(o) = self.open.get(&id) {
                    let (actor, sequence) = (o.actor, o.sequence);
                    self.end(id, |c| c.refusal(actor, sequence, "carry-way-off"));
                }
            }
        }
        acts.append(&mut self.engine_acts);
        for a in acts {
            let Some(o) = self.open.get(&a.id) else {
                continue;
            };
            let (actor, sequence) = (o.actor, o.sequence);
            let r = match (self.engine.as_mut(), self.bodies.as_mut()) {
                (Some(e), Some(b)) => {
                    e.controller_tick = Some(b.runner.tick);
                    e.act(
                        self.replica.tree(),
                        &mut b.runner.controller,
                        &mut b.slots,
                        &b.town,
                        &a,
                        now,
                    )
                }
                _ => Err(Refusal {
                    name: "engine-acts-off",
                    detail: "the world has no rules or no bodies for them".into(),
                }),
            };
            // A fit can outlast the ordinary act deadline. Allow the final sample, checker
            // dispatch and commit ticks. run_started still caps this at the caller's expiry.
            if r.is_ok()
                && let Some((end, until)) = self.engine.as_mut().and_then(|e| e.put_started(&a))
            {
                let due = until.saturating_add(self.tick_us.saturating_mul(3));
                self.run_started(a.id, due, Some(end), now);
            }
            let waits = self.engine.as_ref().is_some_and(|e| e.waits(a.id));
            match r {
                // A take or a seating is answered at its commit through the walkers' maps (0.135 A2); a lift that
                // names where its front goes when its way comes back (0.135 R2).
                Ok(()) if a.verb.deferred() || waits => {}
                Ok(()) => self.engine_done.push(a.id),
                Err(r) => self.end(a.id, |c| c.refused(actor, sequence, &r)),
            }
        }
        // The ways the lifts asked for go to the way thread, each outstanding until it comes back, so lockstep waits
        // for it before the next tick as for every check.
        let asked = self
            .engine
            .as_mut()
            .map(Engine::ways_asked)
            .unwrap_or_default();
        for ask in asked {
            let id = ask.intent;
            if self.ways.as_ref().is_some_and(|tx| tx.send(ask).is_ok()) {
                self.outstanding += 1;
                self.ways_out += 1;
                continue;
            }
            if let Some(e) = self.engine.as_mut() {
                e.way_late(id);
            }
            if let Some(o) = self.open.get(&id) {
                let (actor, sequence) = (o.actor, o.sequence);
                self.end(id, |c| c.refusal(actor, sequence, "carry-way-off"));
            }
        }
    }

    /// Numbers and applies what the forms wrote (F2's log hook: each entry handed back as logged), then answers the
    /// intents whose runs ended. One part for the tick; when the world refuses it, each intent's entries go in a part
    /// of their own, and an act whose entries are refused is refused by that name, its run left and nothing of it
    /// written but the end of a run that started in an earlier part, which names the refusal ([`refused_ends`]).
    fn write_forms(&mut self, now: Micros) {
        let held = std::mem::take(&mut self.forms.forms.map_effects);
        let mut effects = self.forms.out();
        let mut assembled = (Vec::new(), Vec::new());
        if let Some(e) = self.engine.as_mut() {
            effects.extend(e.out());
            assembled = e.assembled();
        }
        // #5730: a run's entries keep the time their step was due (#3991: a timer's at its own due time, even after a
        // late wake), but that can be before what this tick already wrote (a place's hand-off of the body at `now`,
        // then the form's link stamped a tick earlier). There the effect happens at its commit, as a delayed part's
        // does (`crews_parts`): never before an entry the log already holds, so its world time never runs backward.
        let mut floor = self
            .effects
            .iter()
            .map(|e| e.envelope.at)
            .max()
            .unwrap_or(Micros::MIN);
        for e in &mut effects {
            e.envelope.at = e.envelope.at.max(floor);
            floor = e.envelope.at;
        }
        if !effects.is_empty() && self.commit_free(effects.clone()).is_err() {
            let mut groups: Vec<(Option<Id>, Vec<Effect>)> = Vec::new();
            for e in effects {
                let of = match e.envelope.cause {
                    Cause::Intent(id) => Some(id),
                    _ => None,
                };
                match groups.iter_mut().find(|(g, _)| *g == of) {
                    Some((_, g)) => g.push(e),
                    None => groups.push((of, vec![e])),
                }
            }
            for (of, group) in groups {
                let Err(r) = self.commit_free(group.clone()) else {
                    continue;
                };
                self.group_refused(of, group, &r, false, now);
            }
        }
        // #5374: the start's bay waits, each in a part of its own: a refusal takes nothing else with it.
        let waits = self
            .engine
            .as_mut()
            .map(Engine::start_waits)
            .unwrap_or_default();
        for w in waits {
            let w = crate::assembly::waits_at_commit(&self.replica, &self.structure, vec![w]);
            if !w.is_empty()
                && let Err(r) = self.commit_forms(w)
            {
                eprintln!("worldd: a bay's waits were not written: {r}");
            }
        }
        for id in std::mem::take(&mut self.engine_done) {
            let Some(o) = self.open.get(&id) else {
                continue;
            };
            let (actor, sequence) = (o.actor, o.sequence);
            let entries = self.receipts.entries(id).to_vec();
            if entries.is_empty() {
                self.end(id, |c| c.refusal(actor, sequence, "act.not-written"));
            } else {
                self.end(id, |_| Answer::Receipt {
                    actor,
                    sequence,
                    intent: id,
                    entries,
                    names: BTreeMap::new(),
                });
            }
        }
        self.parts_out(assembled, now);
        // The run's start/reservation must be published before its transfer is prepared.
        self.hold_solids(held, now);
        for (id, mut how, mut why) in self.forms.ended() {
            self.role_parts.2.ended(id, how == "done", now);
            if self.next_listed(id, &mut why, &mut how) {
                continue;
            }
            self.form_ended(id, how, why, now);
        }
        // An act that waited on its body's posture step gets its run's deadline and progress answer as it starts.
        for (id, run) in self.forms.started_late() {
            self.form_started(id, run, now);
        }
        // A leave whose every exit spot is taken is taken at once, never refused (#7472, #7973): its role let go, its
        // receipt names why its step out waits, with the words of what is in the way and what follows, and its act is
        // due a tick after that wait's bound (`sim::forms::WAY_OUT_WAIT`), or by its step out once a spot clears.
        for (id, run, words) in self.forms.waits() {
            if !self.open.contains_key(&id) {
                continue;
            }
            self.words_next = Some(words);
            self.note(id, WAY_OUT_BLOCKED, None, now);
            self.form_started(id, run, now);
        }
    }

    /// #7820: the forms' entries of each intent whose entries move a thing walkers go round
    /// ([`sim::ground::moves_solid`]: a form's take of it from the ground, its put of it) are held, and its walkers'
    /// maps prepared from them off the clock ([`CheckJob::Held`]), as a set-down's are; they are written at a later tick
    /// through those maps ([`Clock::helds`]), so the ground walkers route on is cut again with them. The form stays
    /// at its effect boundary until this commit; a leave cancels it without moving the thing.
    fn hold_solids(&mut self, groups: Vec<(Id, Vec<Effect>)>, now: Micros) {
        for (id, group) in groups {
            if !self.forms.forms.committing(id) {
                continue;
            }
            if self.held_job(id, group.clone()) {
                self.held.insert(
                    id,
                    Held {
                        first: group,
                        tries: 0,
                    },
                );
            } else {
                self.forms.committed(
                    self.replica.tree(),
                    self.bodies.as_mut(),
                    id,
                    Err(Refusal {
                        name: EDIT_NO_CHECKER,
                        detail: "the form's map checker stopped".into(),
                    }),
                    now,
                );
            }
        }
    }

    /// One intent's held entries to the edit checker's thread (#7820), counted outstanding until they come back.
    fn held_job(&mut self, id: Id, effects: Vec<Effect>) -> bool {
        let job = CheckJob::Held(Box::new((id, effects, self.replica.version())));
        let sent = self.edits.as_ref().is_some_and(|tx| tx.send(job).is_ok());
        if sent {
            self.edit_job_out();
        }
        sent
    }

    /// #7820: the held entries whose walkers' maps came back, each intent's written as one part through them
    /// (`Bodies::commit_map`), as a set-down's are, then its paused form resumes. Maps gone stale while
    /// they were prepared (the map moved on, or a body walked out of its prepared triangle) are prepared again, up to
    /// [`HELD_TRIES`] times; past that, or refused, the entries are refused as a form's unwritten entries are.
    fn helds(&mut self, now: Micros) {
        let mut kept = Vec::new();
        for (id, checked) in std::mem::take(&mut self.held_back) {
            let mut checked = checked;
            let Some(mut h) = self.held.remove(&id) else {
                if let Ok(Some(m)) = &mut checked {
                    kept.push(std::mem::take(&mut m.surfaces));
                }
                continue;
            };
            if !self.forms.forms.committing(id) {
                self.forms.unwritten(&h.first);
                if let Ok(Some(m)) = &mut checked {
                    kept.push(std::mem::take(&mut m.surfaces));
                }
                continue;
            }
            // #8725: taken by a body while the maps were prepared: refused, not prepared again.
            if checked.is_ok()
                && let Err(r) = self.still_free(&h.first, &[])
            {
                if let Ok(Some(m)) = &mut checked {
                    kept.push(std::mem::take(&mut m.surfaces));
                }
                checked = Err(r);
            }
            let stale = match (&checked, &self.bodies) {
                (Ok(Some(maps)), Some(b)) => b.check_map(maps).err().map(|r| Refusal {
                    name: r.name,
                    detail: r.detail,
                }),
                (Err(r), _) if prepared_again(r.name) => Some(r.clone()),
                _ => None,
            };
            if let Some(r) = stale {
                if let Ok(Some(m)) = &mut checked {
                    kept.push(std::mem::take(&mut m.surfaces));
                }
                if h.tries < HELD_TRIES && self.held_job(id, h.first.clone()) {
                    h.tries += 1;
                    self.held.insert(id, h);
                    continue;
                }
                checked = Err(r);
            }
            let first = std::mem::take(&mut h.first);
            let done = checked.and_then(|maps| {
                let (replica, structure) = (&mut self.replica, &self.structure);
                let mut effects = first.clone();
                for (k, e) in effects.iter_mut().enumerate() {
                    e.envelope.sequence = replica.version() + k as u64;
                    // Held over ticks: the entries happen at their commit, as a delayed part's do (`crews_parts`).
                    e.envelope.at = e.envelope.at.max(now);
                }
                let write = || {
                    sim::commit::write_guarded(replica, &effects, structure)
                        .map(|part| sim::edit::Committed {
                            part,
                            names: BTreeMap::new(),
                        })
                        .map_err(|r| Refused {
                            op: None,
                            name: r.name,
                            detail: r.detail,
                        })
                };
                let done = match (&mut self.bodies, maps) {
                    (Some(b), Some(maps)) => b.commit_map(maps, write),
                    // A thing walkers go round never moves without its maps.
                    _ => Err(Refused {
                        op: None,
                        name: "edit.map-unchecked",
                        detail: "no walkers' map was prepared for the form's entries".into(),
                    }),
                };
                done.map_err(|r| Refusal {
                    name: r.name,
                    detail: r.detail,
                })
            });
            match done {
                Ok(c) => {
                    self.unsealed = true;
                    // The edit checker's town takes it too, as a set-down's (G1e).
                    if let Some(w) = &self.walkers {
                        w.committed(Arc::clone(&c.part), self.replica.version(), None);
                    }
                    for e in &c.part.effects {
                        self.forms.forms.logged(e);
                    }
                    self.receipts.index(&c.part.effects);
                    self.forms.effect_timers(&c.part.effects);
                    self.effects.extend(c.part.effects.iter().cloned());
                    self.parts.push(c.part);
                    #[cfg(any(test, debug_assertions))]
                    if let (Some(hook), Some(b)) = (&self.form_committed, &self.bodies) {
                        hook(b);
                    }
                    self.forms.committed(
                        self.replica.tree(),
                        self.bodies.as_mut(),
                        id,
                        Ok(()),
                        now,
                    );
                }
                Err(r) => {
                    self.forms.unwritten(&first);
                    self.forms.committed(
                        self.replica.tree(),
                        self.bodies.as_mut(),
                        id,
                        Err(r),
                        now,
                    );
                }
            }
        }
        if !kept.is_empty()
            && let Some(tx) = &self.edits
        {
            let _ = tx.send(CheckJob::Release(kept));
        }
    }

    /// One intent's form entries the world refused as `r` (`of`: its intent; none for a timer's run): a timer's refusal
    /// written on its thing, the ends of runs it carried written on their own, naming the refusal, then its act
    /// refused. Unless its run has ended (`ran`, or an end among them), the body leaves it.
    fn group_refused(
        &mut self,
        of: Option<Id>,
        group: Vec<Effect>,
        r: &Refusal,
        ran: bool,
        now: Micros,
    ) {
        eprintln!("worldd: a form's entries were not written: {r}");
        // A timer's run has no intent to answer (#3991): its refusal is written on its thing, by name.
        let at = group.first().map_or(now, |e| e.envelope.at);
        if let Some(e) = of.and_then(|id| self.forms.timer_unwritten(id, r, at))
            && let Err(e) = self.commit_forms(vec![e])
        {
            eprintln!("worldd: a refused timer's entry was not written: {e}");
        }
        // A run that ended with them still ends (0.133 F1b): its end, which unlinks its reservation, goes in a
        // part of its own and names the refusal, so a refused effect never leaves its thing reserved.
        let (ends, group) = refused_ends(group, r.name, self.replica.tree());
        // The intent's run ended in this tick: there is nothing of it left to leave, and the body's run now may
        // be another act's, started as this one ended (#4187).
        let ended = ran || !ends.is_empty() || group.iter().any(ends_run);
        self.forms.unwritten(&group);
        if !ends.is_empty()
            && let Err(e) = self.commit_forms(ends)
        {
            eprintln!("worldd: a refused run's end was not written: {e}");
        }
        let Some(o) = of.and_then(|id| self.open.get(&id).map(|o| (id, o))) else {
            return;
        };
        let (id, actor, sequence, body) = (o.0, o.1.actor, o.1.sequence, o.1.body);
        if !ended {
            self.forms.leave(
                self.replica.tree(),
                self.bodies.as_mut(),
                body,
                Some(id),
                now,
            );
        }
        self.stop_put(id, now);
        self.end(id, |c| c.refused(actor, sequence, r));
    }

    /// #8725: whether what `effects` move is still free, asked where they are written ([`sim::slots::Slots::still_free`]):
    /// a direct sit can commit between a take's check and its write.
    fn still_free(&self, effects: &[Effect], by: &[Id]) -> R<()> {
        self.bodies.as_ref().map_or(Ok(()), |b| {
            let (c, tree) = (&b.runner.controller, self.replica.tree());
            b.slots.still_free(c, tree, effects, by)?;
            // #8800: nor is anything put into a hand that a crew's load has taken since.
            self.engine
                .as_ref()
                .map_or(Ok(()), |e| e.still_off_load(c, tree, effects))
        })
    }

    /// [`Clock::commit_forms`] for what is still free ([`Clock::still_free`]).
    fn commit_free(&mut self, effects: Vec<Effect>) -> R<()> {
        self.still_free(&effects, &[])?;
        self.commit_forms(effects)
    }

    /// `effects` numbered from the replica's next sequence and applied as one part, each handed to the forms as
    /// logged; or the world's refusal, nothing written.
    fn commit_forms(&mut self, mut effects: Vec<Effect>) -> R<()> {
        // A kept leave's answer is part of its acceptance: written in the same part that keeps it.
        engine::steps::append_member_leave_answers(&mut effects, |intent| {
            let open = self.open.get(&intent)?;
            Some(engine::steps::PendingLeaveAnswer {
                intent,
                body: open.body,
                key: open.key.clone(),
                request: Intent::read(&encode(&open.intent).ok()?).ok()?,
            })
        })?;
        for (k, e) in effects.iter_mut().enumerate() {
            e.envelope.sequence = self.replica.version() + k as u64;
        }
        support_facts::refresh(&self.replica, &self.structure, &mut effects)?;
        let part = sim::commit::write_guarded(&mut self.replica, &effects, &self.structure)?;
        self.unsealed = true;
        for e in &part.effects {
            self.forms.forms.logged(e);
        }
        self.receipts.index(&part.effects);
        self.effects.extend(part.effects.iter().cloned());
        self.parts.push(part);
        Ok(())
    }

    /// A form's run started (C20, #3469): its act's deadline becomes the run's own, its start plus its steps' span
    /// (`sim::forms::span`: its walk, its moves and its pauses), written as an [`ACT_DEADLINE`] entry its receipt
    /// names, and the act is answered in progress then ([`Clock::run_started`]).
    fn form_started(&mut self, id: Id, run: sim::forms::RunId, now: Micros) {
        let Some(due) = self.forms.forms.due(run) else {
            return;
        };
        self.run_started(id, due, None, now);
    }

    /// C20's deadline entry and single progress answer also serve a planned gateway walk (C29). The progress answer
    /// goes now, with this tick's answers, so an act that starts a walk is answered accepted the tick after its commit
    /// (its place asked as it starts, #4974) rather than at its arrival deadline (W11, #4087), and the act is due at
    /// its run's own deadline from here on. One whose act ends in this tick is dropped, as its answer says more. A list
    /// that goes on to its next alternative says so again as that one's run starts (#8276), with the new deadline. A walk
    /// also says when it is expected to end (#6621: its route at its gait, [`EXPECTED`]), beside its deadline.
    fn run_started(&mut self, id: Id, due: Micros, expected: Option<Micros>, now: Micros) {
        let Some(o) = self.open.get(&id) else {
            return;
        };
        let due = due.min(o.expiry);
        let body = o.body;
        let answer = (
            id,
            o.waiters.clone(),
            o.actor,
            o.sequence,
            due.saturating_sub(now),
            expected.map(|e| e.min(due).saturating_sub(now)),
        );
        self.progress.retain(|p| p.0 != id);
        self.progress.push(answer);
        self.deadlines.close(body, id);
        self.deadlines.open(body, id, due);
        self.note_with(id, ACT_DEADLINE, None, Some(due), now);
    }

    /// A form's run ended: an entry naming how (and for a walk that stalled, what blocked it: C21), then its intent's
    /// answer, a receipt when `done`, else a refusal with `why` as its words (what blocked the walk; a move out of
    /// reach: how far and the reach, #5019 follow-up), which only a blocked walk's entry carries too.
    fn form_ended(&mut self, id: Id, how: String, why: Option<String>, now: Micros) {
        let Some(o) = self.open.get(&id) else { return };
        let (actor, sequence) = (o.actor, o.sequence);
        let noted = match &why {
            Some(w) if how == acts::BLOCKED => format!("{how}: {w}"),
            _ => how.clone(),
        };
        // #5063: a done act whose move was made from afar says so on its end (field 8), which its receipt names.
        self.words_next = why.clone().filter(|_| how == "done");
        if how == "done" && self.words_next.is_none() {
            self.words_next = self.chosen.remove(&id);
        }
        self.note(id, FORM_ENDED, Some(&noted), now);
        if how == "done" {
            self.end(id, |c| Answer::Receipt {
                actor,
                sequence,
                intent: id,
                entries: c.receipts.entries(id).to_vec(),
                names: BTreeMap::new(),
            });
        } else {
            self.end(id, |c| {
                let mut a = c.refusal(actor, sequence, &how);
                if let Answer::Refused { detail, .. } = &mut a {
                    *detail = why.as_deref().and_then(replica::intents::answer_detail);
                }
                a
            });
        }
    }

    /// #6482: each role part due on the tree ([`crate::parts::Parts::due`]) is kept running. A body that holds a role
    /// whose part's `while` holds, and stands in the role's place, is started on the part's act whenever it does
    /// nothing else: no form run, no open intent, no standing order. It is the lowest order: the Soul's own next act
    /// ends it, and it starts again once that act is done. The act is the body's own form, started through the forms'
    /// one start as the body's Soul, under an intent minted from the role link and the tick
    /// ([`crate::parts::intent_id`]), so every entry it writes names the link as its cause. A part `on_beat` starts
    /// only on a tick that crossed a beat of the world's line. A refused start is silent: nothing is answered, and it
    /// is asked again no sooner than [`crate::parts::AGAIN`]. An act the world started whose part is no longer due
    /// (its `while` turned false, its link went) is ended as a Soul's stop ends its run. A part `on` the thing (#8301) is
    /// the thing's form, started with the point the member's own place works at.
    fn take_parts(&mut self, now: Micros) {
        let (parts, line, kept) = &mut self.role_parts;
        if parts.is_empty() {
            return;
        }
        let Some(b) = self.bodies.as_ref() else {
            return;
        };
        let tree = self.replica.tree();
        let due = parts.due(tree, b.runner.controller.ids());
        // A beat of the world's line fell in this tick: derived from the tick's own span, so a restart agrees.
        let beat = |t: Micros| line.beat_of(t).ok();
        let crossed = beat(now.saturating_sub(self.tick_us)) != beat(now);
        // A run that is no longer the one the part started (done, or ended by the Soul's own act) is forgotten once
        // its end is read (the forms name it at the latest as this tick's runs are written; until then it is kept).
        // One that ended at once, or short of its end within [`crate::parts::AGAIN`] of its start, waits as a refused
        // start does ([`crate::parts::waits`]); a short act done starts again at once. One still running whose part is
        // no longer due is stopped.
        let held: BTreeSet<(Id, Id)> = due.iter().map(|d| (d.body, d.link)).collect();
        let forms = &self.forms.forms;
        let tick_us = self.tick_us;
        let mut stop = Vec::new();
        let mut short = Vec::new();
        let ended = &mut kept.ended;
        kept.started.retain(|body, (intent, link, at)| {
            if forms.run_intent(*body) != Some(*intent) {
                let Some((done, end)) = ended.remove(intent) else {
                    return true;
                };
                if crate::parts::waits(*at, end, done, tick_us) {
                    short.push(*body);
                }
                return false;
            }
            if held.contains(&(*body, *link)) {
                return true;
            }
            stop.push((*body, *intent));
            false
        });
        kept.refused
            .extend(short.into_iter().map(|body| (body, now)));
        kept.refused
            .retain(|_, at| now.saturating_sub(*at) < crate::parts::AGAIN);
        let open = &self.open;
        let starts: Vec<_> = due
            .into_iter()
            .filter(|d| {
                d.placed
                    && (crossed || !d.on_beat)
                    && !kept.started.contains_key(&d.body)
                    && !kept.refused.contains_key(&d.body)
                    && !forms.running(d.body)
                    && b.orders.open(d.body).is_none()
                    && !open.values().any(|o| o.body == d.body)
            })
            .collect();
        for (body, intent) in stop {
            self.forms.leave(
                self.replica.tree(),
                self.bodies.as_mut(),
                body,
                Some(intent),
                now,
            );
        }
        if starts.is_empty() {
            return;
        }
        let tick = u64::try_from(self.tick).unwrap_or(0);
        // One snapshot of the bodies for every start of the tick (S10), as the Souls' own form starts take.
        self.forms.hold_sight();
        for d in starts {
            // A second due part of the same body this tick (two roles held at once) waits for this one to end.
            if self.role_parts.2.started.contains_key(&d.body) {
                continue;
            }
            let Some(id) = crate::parts::intent_id(d.link, tick) else {
                continue;
            };
            let bytes = encode(&Value::Array(vec![d.link.to_value(), Value::Uint(tick)]))
                .unwrap_or_default();
            let intent = acts::intent(
                id,
                now.saturating_add(crate::parts::LASTS),
                Actor::Soul(d.soul),
                &bytes,
            );
            // #8301: the body's own form, or the thing's, with the point its place works at as the form's argument.
            let mut args = acts::Args::default();
            if let Some((arg, point)) = &d.reach {
                args.values
                    .insert(arg.clone(), skills::form_runner::Arg::Name(point.clone()));
            }
            let started = self.forms.start(
                self.replica.tree(),
                self.bodies.as_mut(),
                d.body,
                &[(d.on, d.act.clone())],
                &args,
                intent,
                tick,
                now,
            );
            let kept = &mut self.role_parts.2;
            match started {
                Ok(_) => {
                    kept.started.insert(d.body, (id, d.link, now));
                }
                Err(_) => {
                    kept.refused.insert(d.body, now);
                }
            }
        }
        self.forms.release_sight();
    }

    /// #7911: what is held at a timed thing's place ends when its time does ([`crate::entry_ends`]). The timed things
    /// are read from the tree once, at the first tick, and kept by each tick's changes ([`Clock::note_entry_ends`]);
    /// an end over by more than [`crate::entry_ends::GRACE`] then is written without acting. Each tick only the ends
    /// due are read: each holder of a role at the thing the end is tied to is told at its own node, once, and its
    /// role's exit form is started as the body's own Soul under an intent minted from the timed thing and its role
    /// link, through the forms' one start. A start refused twice running is told at the body's node by its name; a
    /// refused start is asked again, as a run that ended with the role still held is, no sooner than
    /// [`crate::entry_ends::AGAIN`]. Once nobody holds
    /// a role there, or [`crate::entry_ends::GRACE`] after the world first acted on it, the end is written on the timed
    /// thing, and each member still holding is told why.
    fn end_entries(&mut self, now: Micros) {
        use crate::entry_ends as ee;
        if self.entry_ends.0.is_empty() {
            return;
        }
        let tree = self.replica.tree();
        let (ends, kept) = (&self.entry_ends.0, &mut self.entry_ends.1);
        let mut out = Vec::new();
        let mut index = match kept.index.take() {
            Some(i) => i,
            None => {
                let mut index = ends.index(tree);
                for (timed, end) in index.due(now.saturating_sub(ee::GRACE)) {
                    let place = ends.place(tree, timed);
                    if place.is_some()
                        && let Some(e) = ee::ended(tree, timed, end, place, true, now)
                    {
                        out.push(e);
                    }
                    index.done(timed);
                }
                index
            }
        };
        let mut starts = Vec::new();
        for (timed, end) in index.due(now) {
            let Some(place) = ends.place(tree, timed) else {
                // Tied to nothing: it ends nothing.
                index.done(timed);
                continue;
            };
            let holders = ends.holders(tree, place);
            let first = *kept.first.entry((timed, end)).or_insert(now);
            if holders.is_empty() || now.saturating_sub(first) >= ee::GRACE {
                for h in &holders {
                    let (why, words) = kept
                        .refused
                        .get(&(timed, h.link))
                        .map_or((ee::STILL_HELD, ""), |(why, words, _)| (why, words));
                    out.extend(ee::not_released(tree, timed, h, why, words, now));
                }
                out.extend(ee::ended(tree, timed, end, Some(place), false, now));
                kept.first.remove(&(timed, end));
                kept.keep(timed, &BTreeSet::new());
                index.done(timed);
                continue;
            }
            let held: BTreeSet<Id> = holders.iter().map(|h| h.link).collect();
            kept.keep(timed, &held);
            for h in holders {
                if kept.told.insert((timed, h.link)) {
                    out.extend(ee::told(tree, timed, &h, now));
                }
                starts.push((timed, h));
            }
        }
        let open: BTreeSet<(Id, Micros)> = index.due(now).into_iter().collect();
        kept.first.retain(|k, _| open.contains(k));
        kept.index = Some(index);
        if !out.is_empty() {
            self.write_own(out, "an entry's end");
        }
        if starts.is_empty() {
            return;
        }
        let tick = u64::try_from(self.tick).unwrap_or(0);
        let mut refusals = Vec::new();
        // One exit per body at a time: a body holding two roles there leaves one, then the other, never both at once
        // (a body running an exit this clock started, or one started this tick, waits).
        let ours: BTreeSet<Id> = self
            .entry_ends
            .1
            .started
            .values()
            .map(|(i, _)| *i)
            .collect();
        let mut busy = BTreeSet::new();
        self.forms.hold_sight();
        for (timed, h) in starts {
            let key = (timed, h.link);
            let run = self.forms.forms.run_intent(h.body);
            if let Some(i) = run.filter(|i| ours.contains(i)) {
                // A run of this clock's is still going: a re-ask waits from its end, not its start.
                if let Some(s) = self.entry_ends.1.started.get_mut(&key).filter(|s| s.0 == i) {
                    s.1 = now;
                }
                continue;
            }
            if busy.contains(&h.body) {
                continue;
            }
            if let Some((intent, at)) = self.entry_ends.1.started.get(&key) {
                let running = self.forms.forms.run_intent(h.body) == Some(*intent);
                if running || now.saturating_sub(*at) < ee::AGAIN {
                    continue;
                }
            }
            let Some(id) = ee::intent_id(timed, h.link, tick) else {
                continue;
            };
            let bytes = encode(&Value::Array(vec![
                timed.to_value(),
                h.link.to_value(),
                Value::Uint(tick),
            ]))
            .unwrap_or_default();
            let intent = acts::intent(
                id,
                now.saturating_add(ee::LASTS),
                Actor::Soul(h.soul),
                &bytes,
            );
            let started = self.forms.start(
                self.replica.tree(),
                self.bodies.as_mut(),
                h.body,
                &[(h.thing, h.form.clone())],
                &acts::Args::default(),
                intent,
                tick,
                now,
            );
            let kept = &mut self.entry_ends.1;
            kept.started.insert(key, (id, now));
            busy.insert(h.body);
            if let Err(r) = started {
                // Told once for each reason, at its second refusal running.
                if kept.refuse(key, r.name, &r.detail) {
                    refusals.push((timed, h, (r.name, r.detail)));
                }
            }
        }
        self.forms.release_sight();
        let tree = self.replica.tree();
        let out: Vec<Effect> = refusals
            .iter()
            .filter_map(|(timed, h, (why, words))| {
                ee::not_released(tree, *timed, h, why, words, now)
            })
            .collect();
        if !out.is_empty() {
            self.write_own(out, "an exit's refusal at an entry's end");
        }
    }

    /// #7911: the timed things indexed ([`crate::entry_ends::Index`]) kept by the changes of `parts`, as applied.
    fn note_entry_ends(&mut self, parts: &[Arc<Part>]) {
        let (ends, kept) = (&self.entry_ends.0, &mut self.entry_ends.1);
        let Some(index) = kept.index.as_mut() else {
            return;
        };
        ends.note(
            index,
            self.replica.tree(),
            parts.iter().flat_map(|p| p.effects.iter()),
        );
    }

    /// 0.135 G2: each follow activity running keeps its follower's own `souls:follow` order on the leader
    /// (`v2/docs/intents.md` rule 5, `sim::orders`): started when the follow starts (or taken up as it is after a
    /// restart), cancelled when the follow ends. An order that ended by itself (displaced by the follower's own act,
    /// expired, its leader gone) ends the follow for both. The orders' entries are written in the same tick.
    fn follow_orders(&mut self, now: Micros) {
        self.keep_follow_orders(now);
        self.keep_carry_orders(now);
        // #7183: a follow whose leader stands on another node is walked after it by a planned walk.
        if let Some(b) = self.bodies.as_mut() {
            let (lineage, next) = (self.lineage, &mut self.next_intent);
            self.follow_walks.keep(
                b,
                || {
                    let id = Id::new(lineage, *next);
                    *next += 1;
                    id
                },
                now,
            );
        }
        // In this tick, with the follow's own entries: a stop between two ticks never finds an order without its
        // activity, or an activity without its order (0.135 G2, review R2).
        let orders = self
            .bodies
            .as_mut()
            .map(|b| std::mem::take(&mut b.orders.log))
            .unwrap_or_default();
        if !orders.is_empty() {
            self.write_orders(orders, "follow orders");
        }
    }

    /// The minted order ID (field 1) remains distinct for cancellation and replay.
    /// The follower's own join authorizes both the order start and each physical input.
    fn write_orders(&mut self, mut orders: Vec<Effect>, what: &'static str) {
        if !self.carry_follows.is_empty()
            && let Some(e) = &self.engine
        {
            for effect in &mut orders {
                let env = &mut effect.envelope;
                let (Actor::Soul(soul), Cause::Intent(id)) = (env.actor, env.cause) else {
                    continue;
                };
                if effect.events.iter().flatten().any(|v| {
                    matches!(
                        v.name.as_str(),
                        sim::host::restart::ORDER | sim::orders::INPUT
                    )
                }) && let Some((a, join)) = e.follower_join(self.replica.tree(), env.node, soul)
                    && self
                        .carry_follows
                        .get(&(a, env.node))
                        .is_some_and(|v| v.0 == id)
                {
                    env.cause = Cause::Intent(join);
                }
            }
        }
        self.write_own(orders, what);
    }

    fn keep_follow_orders(&mut self, now: Micros) {
        let (Some(e), Some(b)) = (self.engine.as_mut(), self.bodies.as_mut()) else {
            return;
        };
        let running = e.following();
        let ids: BTreeSet<Id> = running.iter().map(|f| f.0).collect();
        let basis = Version {
            lineage: self.lineage,
            zone: self.zone,
            epoch: 1,
            sequence: self.replica.version(),
        }
        .to_value();
        let gone: Vec<Id> = self
            .follows
            .keys()
            .filter(|a| !ids.contains(a))
            .copied()
            .collect();
        let mut cancel: Vec<sim::orders::Order> = Vec::new();
        for a in gone {
            let Some((follower, order)) = self.follows.remove(&a) else {
                continue;
            };
            if let Some(o) = b.orders.open(follower).filter(|o| o.intent == order) {
                cancel.push(o.clone());
            }
        }
        // 0.135 R1: a hold does not outlast a restart, so an order beside a leader that the log brought back with no
        // hold walking for it is cancelled, once, at the first tick.
        if !self.besides_checked {
            self.besides_checked = true;
            let followers: BTreeSet<Id> = running.iter().map(|f| f.2).collect();
            cancel.extend(
                b.orders
                    .opened()
                    .filter(|o| {
                        // A carry does not outlast a restart either (its load is set down at the first tick), so
                        // an order keeping a place at a crew's front goes the same way.
                        matches!(
                            o.what,
                            sim::orders::What::Follow {
                                beside: Some(_),
                                ..
                            } | sim::orders::What::Follow { at: Some(_), .. }
                        ) && !followers.contains(&o.body)
                    })
                    .cloned(),
            );
        }
        for o in cancel {
            let follower = o.body;
            let Some(id) = Id::new(self.lineage, self.next_intent) else {
                continue;
            };
            self.next_intent += 1;
            let cancel = Intent {
                actor: o.actor,
                verb: Name::new(replica::intents::CANCEL).unwrap_or_else(|| unreachable!("a name")),
                target: None,
                parameters: BTreeMap::new(),
                sequence: o.sequence.saturating_add(1),
                basis: basis.clone(),
                expiry: now.saturating_add(60_000_000),
                resources: Vec::new(),
                fallbacks: Vec::new(),
                replaces: Some(o.sequence),
                body: None,
                reflex: false,
            };
            let _ = crate::orders::accept(b, &cancel, follower, id, now);
        }
        for (a, leader, follower, soul, beside) in running {
            let open = b.orders.open(follower).cloned();
            let follows_leader = |o: &sim::orders::Order| matches!(o.what, sim::orders::What::Follow { leader: l, beside: w, .. } if l == leader && w == beside);
            match self.follows.get(&a) {
                Some(&(_, order)) => {
                    if open.as_ref().is_none_or(|o| o.intent != order) {
                        self.follows.remove(&a);
                        e.end_follow(self.replica.tree(), &mut b.runner.controller, a, now);
                    }
                }
                // After a restart the order is in the log, open again: taken up as it is.
                None if open.as_ref().is_some_and(follows_leader) => {
                    if let Some(o) = open {
                        self.follows.insert(a, (follower, o.intent));
                    }
                }
                None => {
                    let Some(id) = Id::new(self.lineage, self.next_intent) else {
                        continue;
                    };
                    self.next_intent += 1;
                    let order = Intent {
                        actor: Actor::Soul(soul),
                        verb: Name::new(skills::orders::FOLLOW)
                            .unwrap_or_else(|| unreachable!("a name")),
                        target: Some(Target::Node(leader)),
                        // 0.135 R1: walking hand in hand, a place this wide beside the leader.
                        parameters: beside
                            .map(|w| BTreeMap::from([(3, Value::Uint(w.unsigned_abs()))]))
                            .unwrap_or_default(),
                        sequence: 0,
                        basis: basis.clone(),
                        expiry: now.saturating_add(sim::orders::LONGEST),
                        resources: Vec::new(),
                        fallbacks: Vec::new(),
                        replaces: None,
                        body: None,
                        reflex: false,
                    };
                    match crate::orders::accept(b, &order, follower, id, now) {
                        Ok(()) => {
                            self.follows.insert(a, (follower, id));
                        }
                        Err(r) => {
                            eprintln!(
                                "worldd: {}'s follow order was refused: {r}",
                                replica::world_model::show(follower)
                            );
                            e.end_follow(self.replica.tree(), &mut b.runner.controller, a, now);
                        }
                    }
                }
            }
        }
    }

    /// Carrying together (`v2/docs/moving-group.md` rule 3): while a lifted carry's leader walks (#5373: whoever sent
    /// the walk that names the crew; here "the front" is that leader), each other carrier
    /// that is not moving on its own (no move of its own, no order of its own) walks with it by its own `souls:follow`
    /// order, keeping its place in the carry's frame ([`engine::Keeps`]: the back its span behind the front, a side
    /// where it stood at the lift) as an offset from the front on the plan (parameter 4, `[x, z]` µm). When the front's
    /// walk turns the crew (its heading at the goal named, or a pose of the carry's way, [`engine::Led`]) the order
    /// names the goal and the offset there too (parameter 5): the place swings with the front, so one walk turns the
    /// load square. When that walk ends, wherever the front stood (a spot short of its goal), the order is replaced by
    /// one that turns from the load's heading then to the turned one, its goal where the front stands, so the turn is
    /// finished there (as a pivot, at the skill's swing pace). A loaded carrier never walks its own way (#5373: another
    /// walk is refused `in-a-crew`, or answered already done while the crew walks, `Engine::bound`). A new walk
    /// of the front replaces the orders when it or the walk before turns the crew. An order is cancelled when its
    /// carrier is no longer in the carry, or the carry is over. A carry that broke off (`souls:partner-left`,
    /// `souls:carriers-apart`, `souls:carry-blocked`) stops its front's walk too, ended by that reason: the whole
    /// group stops with one reason. Written in the tick, with the rest.
    fn keep_carry_orders(&mut self, now: Micros) {
        let (Some(e), Some(b)) = (self.engine.as_mut(), self.bodies.as_mut()) else {
            return;
        };
        let over = e.led_over();
        // #5441: a crew held up (a carrier half a metre off its place and further off than as the walk began) stops
        // its leader's walk, refused `souls:crew-held-up`, and its carriers' orders, before the carry would break off;
        // the crew keeps holding its load.
        let held = e.held_up(&b.runner.controller, self.replica.tree(), |x| b.moving(x));
        let mut cancel: Vec<sim::orders::Order> = Vec::new();
        let mut held_walks = Vec::new();
        for (a, walk, said) in held {
            if self.open.contains_key(&walk) && b.cancel(walk) == Some(Cut::Stopped) {
                held_walks.push((walk, said));
            } else if !self.open.contains_key(&walk) {
                e.stop_member_walk(
                    self.replica.tree(),
                    b,
                    a,
                    walk,
                    Refusal {
                        name: CREW_HELD_UP,
                        detail: said,
                    },
                    now,
                );
            }
            let crew: Vec<(Id, Id)> = self
                .carry_follows
                .keys()
                .filter(|k| k.0 == a)
                .copied()
                .collect();
            for k in crew {
                let Some((order, ..)) = self.carry_follows.remove(&k) else {
                    continue;
                };
                if let Some(o) = b.orders.open(k.1).filter(|o| o.intent == order) {
                    cancel.push(o.clone());
                }
            }
        }
        let running = e.carry_follows();
        if running.is_empty()
            && self.carry_follows.is_empty()
            && over.is_empty()
            && cancel.is_empty()
        {
            for (walk, detail) in held_walks {
                let said = Refusal {
                    name: CREW_HELD_UP,
                    detail,
                };
                self.settle_with(walk, Err(CREW_HELD_UP.to_owned()), Some(&said), now);
            }
            return;
        }
        let keep: BTreeSet<(Id, Id)> = running.iter().map(|r| (r.activity, r.walker)).collect();
        let gone: Vec<(Id, Id)> = self
            .carry_follows
            .keys()
            .filter(|k| !keep.contains(k))
            .copied()
            .collect();
        for k in gone {
            let Some((order, ..)) = self.carry_follows.remove(&k) else {
                continue;
            };
            if let Some(o) = b.orders.open(k.1).filter(|o| o.intent == order) {
                cancel.push(o.clone());
            }
        }
        // An order ended by itself (the carrier's own act took its legs, or it could not keep its place) is forgotten;
        // its carrier is still in the carry.
        self.carry_follows
            .retain(|(_, f), (order, ..)| b.orders.open(*f).is_some_and(|o| o.intent == *order));
        let basis = Version {
            lineage: self.lineage,
            zone: self.zone,
            epoch: 1,
            sequence: self.replica.version(),
        }
        .to_value();
        let int = |n: i64| match u64::try_from(n) {
            Ok(u) => Value::Uint(u),
            Err(_) => Value::Nint(n.unsigned_abs() - 1),
        };
        for k in running {
            let (a, walker, walk) = (k.activity, k.walker, k.led.walk);
            let going = b.moving(k.front) == Some(walk);
            let exact = !going
                && e.member_follow_arrival(
                    self.replica.tree(),
                    &b.runner.controller,
                    &mut b.town,
                    &k,
                    now,
                );
            let was_exact = matches!(
                b.orders.follow_arrival(walker),
                skills::close::FollowArrival::Exact { .. }
            );
            let (replaces, finish) = match self.carry_follows.get(&(a, walker)).copied() {
                Some(_) if exact != was_exact => (true, !going),
                Some((_, prior, turned, _)) if keep_leg(prior, k.led, turned, going) => continue,
                Some((_, prior, ..)) if prior.walk == walk => (true, !going),
                // The front's new walk: a turn either way takes the places again; a straight one keeps them, unless
                // its place from the front is another (#7181: an end stands beyond its place on this walk).
                Some((order, _, turned, kept)) => {
                    // #5373: an order that follows another member (the crew's last leader) is taken again from this
                    // walk's leader.
                    let same = b.orders.open(walker).is_some_and(|o| {
                        o.intent == order && o.source.target == Some(Target::Node(k.front))
                    });
                    let straight = !turned && k.led.turn.is_none() && kept == k.place;
                    if same && (!going || straight) {
                        if going {
                            self.carry_follows
                                .insert((a, walker), (order, k.led, false, kept));
                        }
                        continue;
                    }
                    (true, false)
                }
                None => (false, exact),
            };
            if (!going && !finish)
                || b.moving(walker).is_some()
                || (!replaces && b.orders.open(walker).is_some())
            {
                continue;
            }
            let (Some((on, here)), Some((own, _))) = (b.pose(k.front), b.pose(walker)) else {
                continue;
            };
            if on != own {
                continue;
            }
            let Some(id) = Id::new(self.lineage, self.next_intent) else {
                continue;
            };
            self.next_intent += 1;
            // Finished where the front stands: from the load's heading now to the turned one, the front at its goal.
            let turn = match (finish, k.led.turn) {
                _ if exact => None,
                (true, Some((_, h))) => Some(([here.x, here.z], h)),
                (_, turn) => turn,
            };
            // #7181: a walk whose ends go beyond their places takes each place from where it begins to where it ends by
            // the share of the way the front has walked to its goal, as a turn does: the crew's node, between its ends,
            // keeps to the front's line.
            let (from, beyond) = match (turn, k.led.goal) {
                (None, Some(g)) if !finish && k.start != k.place => (k.start, Some([g.x, g.z])),
                _ => (k.place, None),
            };
            let at = engine::on_plan(from, k.heading);
            let mut parameters = BTreeMap::from([(4, Value::Array(vec![int(at[0]), int(at[1])]))]);
            if let Some(goal) = beyond {
                let end = engine::on_plan(k.place, k.heading);
                parameters.insert(
                    5,
                    Value::Array(vec![int(goal[0]), int(goal[1]), int(end[0]), int(end[1])]),
                );
            }
            if let Some((goal, h)) = turn {
                let end = engine::on_plan(k.place, h);
                parameters.insert(
                    5,
                    Value::Array(vec![int(goal[0]), int(goal[1]), int(end[0]), int(end[1])]),
                );
            }
            let order = Intent {
                actor: Actor::Soul(k.soul),
                verb: Name::new(skills::orders::FOLLOW).unwrap_or_else(|| unreachable!("a name")),
                target: Some(Target::Node(k.front)),
                parameters,
                sequence: 0,
                basis: basis.clone(),
                expiry: now.saturating_add(sim::orders::LONGEST),
                resources: Vec::new(),
                fallbacks: Vec::new(),
                // The order this carrier kept for the front's last walk, ended now (it is the Soul's at sequence 0).
                replaces: replaces.then_some(0),
                body: None,
                reflex: false,
            };
            match crate::orders::accept_with_arrival(b, &order, walker, id, now, exact) {
                Ok(()) => {
                    self.carry_follows.insert(
                        (a, walker),
                        (
                            id,
                            k.led,
                            (turn.is_some() || beyond.is_some()) && !finish,
                            k.place,
                        ),
                    );
                }
                Err(r) => eprintln!(
                    "worldd: {}'s place in its carry was refused: {r}",
                    replica::world_model::show(walker)
                ),
            }
        }
        for o in cancel {
            let walker = o.body;
            let Some(id) = Id::new(self.lineage, self.next_intent) else {
                continue;
            };
            self.next_intent += 1;
            let cancel = Intent {
                actor: o.actor,
                verb: Name::new(replica::intents::CANCEL).unwrap_or_else(|| unreachable!("a name")),
                target: None,
                parameters: BTreeMap::new(),
                sequence: o.sequence.saturating_add(1),
                basis: basis.clone(),
                expiry: now.saturating_add(60_000_000),
                resources: Vec::new(),
                fallbacks: Vec::new(),
                replaces: Some(o.sequence),
                body: None,
                reflex: false,
            };
            let _ = crate::orders::accept(b, &cancel, walker, id, now);
        }
        // The front's walk stops where it is, ended by why its carry broke off.
        let mut stopped = Vec::new();
        for (a, walk, why, said) in over {
            if self.open.contains_key(&walk) && b.cancel(walk) == Some(Cut::Stopped) {
                stopped.push((walk, why, said));
            } else if !self.open.contains_key(&walk) {
                e.stop_member_walk(
                    self.replica.tree(),
                    b,
                    a,
                    walk,
                    Refusal {
                        name: why,
                        detail: said.unwrap_or_default(),
                    },
                    now,
                );
            }
        }
        // #5441: a carriers-apart stop names who was off its place, how far, and what was in its way.
        for (walk, why, said) in stopped {
            let said = said.map(|detail| Refusal { name: why, detail });
            self.settle_with(walk, Err(why.to_owned()), said.as_ref(), now);
        }
        for (walk, detail) in held_walks {
            let said = Refusal {
                name: CREW_HELD_UP,
                detail,
            };
            self.settle_with(walk, Err(CREW_HELD_UP.to_owned()), Some(&said), now);
        }
    }

    /// Step 4 for moves (I4b): those taken since the last tick start, each refused by name or begun.
    fn start_moves(&mut self, now: Micros) {
        let Some(mut b) = self.bodies.take() else {
            return;
        };
        let mut asks = Vec::new();
        for (id, m) in std::mem::take(&mut self.moving) {
            let Some(o) = self.open.get(&id) else {
                self.headings.remove(&id);
                continue;
            };
            let (actor, sequence) = (o.actor, o.sequence);
            if expired(o.expiry, now) {
                self.headings.remove(&id);
                self.end(id, |c| c.refusal(actor, sequence, "intent.expired"));
            } else {
                asks.push((id, m));
            }
        }
        // 0.135 R1: a sit or a lie taken lets go of a hold, by either member (`Engine::walked`); it never leads.
        let seated: Vec<(Id, Id)> = asks
            .iter()
            .filter(|(_, a)| {
                matches!(
                    a.ask,
                    replica::move_check::Ask::Sit { .. } | replica::move_check::Ask::Lie { .. }
                )
            })
            .map(|(id, a)| (a.body, *id))
            .collect();
        // #7181: a crew walk that does not turn its crew goes where its walker's place in the crew is ground it may
        // stand on, each end stepped beyond its place on its own line from its hold when that place is not.
        if let Some(e) = self.engine.as_mut() {
            for (id, a) in &mut asks {
                if self.headings.contains_key(id) {
                    continue;
                }
                let replica::move_check::Ask::Walk {
                    node,
                    point: Some(p),
                    ..
                } = &mut a.ask
                else {
                    continue;
                };
                if let Some(to) = e.crew_walk_goal(
                    self.replica.tree(),
                    &b.runner.controller,
                    &b.slots,
                    &b.town,
                    *id,
                    a.body,
                    *node,
                    *p,
                ) {
                    *p = to;
                }
            }
        }
        // Each walk's gait, so its deadline is its route at that gait's speed (trial 0.137): the slowest of its ask
        // and its fallbacks, whichever of them starts.
        let gaits: BTreeMap<Id, i64> = asks
            .iter()
            .filter_map(|(id, a)| {
                std::iter::once(&a.ask)
                    .chain(&a.fallbacks)
                    .filter_map(|k| match k {
                        replica::move_check::Ask::Walk { gait, .. } => {
                            Some(crate::bodies::speed(*gait))
                        }
                        _ => None,
                    })
                    .min()
                    .map(|s| (*id, s))
            })
            .collect();
        // Each walk's goal, its first ask's node and point (moving-group rule 3: where a carry's front turns its crew).
        let goals: BTreeMap<Id, (Id, Vec3)> = asks
            .iter()
            .filter_map(|(id, a)| match a.ask {
                replica::move_check::Ask::Walk {
                    node,
                    point: Some(p),
                    ..
                } => Some((*id, (node, p))),
                _ => None,
            })
            .collect();
        // #5373: a walk naming a crew another member's walk already leads is answered "already done" and not started.
        if let Some(e) = self.engine.as_mut() {
            let who: Vec<(Id, Id, Id)> = asks
                .iter()
                .filter_map(|(id, a)| match self.open.get(id)?.actor {
                    Actor::Soul(s) => Some((*id, a.body, s)),
                    _ => None,
                })
                .collect();
            let done = e.crew_walks(self.replica.tree(), &who, |w| b.moving(w), now);
            asks.retain(|(id, _)| !done.contains(id));
            for id in &done {
                self.headings.remove(id);
            }
            self.engine_done.extend(done);
        }
        let mut headings = BTreeMap::new();
        for (id, _) in &asks {
            if let Some(h) = self.headings.remove(id) {
                headings.insert(*id, h);
            }
        }
        // #5605: a walk to a loose load's stand place says whose place it is, before its place is asked at the start:
        // the spot tables keep no room between two places of one thing.
        if let Some(e) = self.engine.as_ref() {
            let of: Vec<(Id, Id)> = asks
                .iter()
                .filter_map(|(id, _)| {
                    let (node, p) = goals.get(id)?;
                    Some((*id, e.place_of(self.replica.tree(), *node, *p)?))
                })
                .collect();
            b.runner.places_of(of);
        }
        // #8513: beside the world, so a walk to a thing is sent to where the thing is now.
        let started = b.start_committed_in(self.replica.tree(), asks);
        let mut walked = Vec::new();
        for (&body, &(_, id)) in &b.runner.asks {
            if started.iter().any(|(i, r)| *i == id && r.is_ok()) {
                let speed = gaits.get(&id).copied().unwrap_or(crate::bodies::WALK);
                self.walks.insert(id, acts::Walk::new(body, id, speed));
                walked.push((body, id));
            }
        }
        // 0.134 T2: a Soul holding hands that walks lets go, as its leave would (`Engine::walked`).
        if let Some(e) = self.engine.as_mut() {
            for (body, id) in walked {
                e.walked(
                    self.replica.tree(),
                    &mut b.runner.controller,
                    body,
                    id,
                    now,
                    true,
                    goals.get(&id).copied(),
                    headings.get(&id).copied(),
                );
            }
            for (body, id) in seated {
                if !started.iter().any(|(i, r)| *i == id && r.is_err()) {
                    e.walked(
                        self.replica.tree(),
                        &mut b.runner.controller,
                        body,
                        id,
                        now,
                        false,
                        None,
                        None,
                    );
                }
            }
        }
        // A walk a new move replaced stopped in this tick: its end is written now, before the new move's start.
        let replaced = b.replaced();
        self.bodies = Some(b);
        for (id, how) in replaced {
            self.settle(id, how, now);
        }
        self.answer_started(started, now);
    }

    /// The moves [`Bodies::start`] started or refused, each for its intent: a refused one ends with its refusal; a sit,
    /// lie or rise under way is answered accepted.
    fn answer_started(&mut self, started: Vec<(Id, R<()>)>, now: Micros) {
        for (id, r) in started {
            match r {
                Ok(()) => {
                    self.note(id, MOVE_STARTED, None, now);
                    // A sit, a lie or a rise under way is answered accepted now, as a walk is once its route is read
                    // (W11): its first answer was its receipt at the move's end, about 0.93 s for a rise (#5019
                    // follow-up). It is due as a form's step of the same move is (`sim::forms::span`).
                    if self.bodies.as_ref().is_some_and(|b| b.placing(id)) {
                        let span =
                            sim::forms::span(&[skills::form_runner::Step::Rise], &acts::limits());
                        self.run_started(id, now.saturating_add(span), None, now);
                    }
                }
                Err(r) => {
                    if let Some(b) = self.bodies.as_mut() {
                        b.took(id);
                    }
                    self.settle_with(id, Err(r.name.to_owned()), Some(&r), now);
                }
            }
        }
    }

    /// Ends open move `id` as it ended: its entry, then its answer. A move whose act's deadline passed while it
    /// went ends `act.timed-out`, however it ended.
    fn settle(&mut self, id: Id, how: Result<(), String>, now: Micros) {
        self.settle_with(id, how, None, now);
    }

    /// [`Self::settle`], a move refused as it started answered with its refusal's words (`said`: a rise from a balloon
    /// away from its stop says when it is back).
    fn settle_with(
        &mut self,
        id: Id,
        how: Result<(), String>,
        said: Option<&Refusal>,
        now: Micros,
    ) {
        // A walk that ended as near its goal as the crowd there allows says so (A2-4); taken off first, so a move no
        // longer open leaves nothing behind.
        let short = self.bodies.as_mut().is_some_and(|b| b.short.remove(&id));
        // 0.133: how far from its target a done walk ended, mm, taken however the move ends
        let away = self.bodies.as_mut().and_then(|b| b.away(id));
        // #5254: a walk to a point that ended short of it, sent again while bodies moved, never answers as arrived.
        let stopped = self
            .bodies
            .as_mut()
            .and_then(|b| b.stopped_short.remove(&id));
        // #5254: one done at a place moved off its point (that point in a passage's clearance), within its tolerance.
        let moved = self.bodies.as_mut().and_then(|b| b.goal_moved.remove(&id));
        // #8513: a walk that followed a thing as far as it is sent on, and ended away from it.
        let thing = self.bodies.as_mut().and_then(|b| b.thing_moved.remove(&id));
        let held = self.bodies.as_mut().and_then(|b| b.held_off_by.remove(&id));
        let no_spot = self.bodies.as_mut().and_then(|b| b.no_spot.remove(&id));
        let said = said.or(no_spot.as_ref());
        let Some(o) = self.open.get(&id) else { return };
        let how = match self.overdue.remove(&id) {
            true => Err(TIMED_OUT.to_owned()),
            false => how,
        };
        let stopped_refusal;
        // A walk held off its goal by a crowd standing at it ends done as near as the crowd allows (A2-4, after being
        // sent again while the crowd might move); one with no way nearer is a named stop.
        let (how, said) = match (how, stopped) {
            (Ok(()), Some((mm, false))) => {
                stopped_refusal = Refusal {
                    name: "walk.stopped-short",
                    detail: stopped_short_detail(mm, thing),
                };
                (Err("walk.stopped-short".to_owned()), Some(&stopped_refusal))
            }
            (how, _) => (how, said),
        };
        let (actor, sequence) = (o.actor, o.sequence);
        match how {
            Ok(()) => {
                let done = if let Some((_, why)) = moved {
                    self.passage_next = why;
                    GOAL_MOVED
                } else if short {
                    self.held_next = held;
                    DONE_SHORT
                } else {
                    "done"
                };
                // 0.133: how far from its target the walk ended, mm, as field 7 of its end (a fact, never a label)
                self.note_away(id, MOVE_ENDED, Some(done), away, now);
                self.end(id, |c| Answer::Receipt {
                    actor,
                    sequence,
                    intent: id,
                    entries: c.receipts.entries(id).to_vec(),
                    names: BTreeMap::new(),
                });
            }
            Err(reason) => {
                self.note(id, MOVE_ENDED, Some(&reason), now);
                match said.filter(|r| r.name == reason) {
                    Some(r) => self.end(id, |c| c.refused(actor, sequence, r)),
                    None => self.end(id, |c| c.refusal(actor, sequence, &reason)),
                }
            }
        }
    }

    /// The zone's state hash now ([`state_hash`]): the tree's nodes changed since the last are hashed again.
    fn state(&mut self) -> [u8; 32] {
        let poses = self.bodies.as_ref().map(Bodies::poses).unwrap_or_default();
        self.state_of(&poses)
    }

    /// [`Clock::state`] with the bodies' poses already read (the tick's record reads them once, with what moved).
    fn state_of(&mut self, poses: &[(Id, Pose)]) -> [u8; 32] {
        let tree = self
            .replica
            .tree_for_seal()
            .state_hashes()
            .unwrap_or_default();
        state_hash_kept(&tree, poses, &mut self.pose_rows)
    }

    /// A job the edit checker's thread took: outstanding until it is back ([`Clock::edit_job_back`]), or until the
    /// thread ends ([`Event::EditsGone`]).
    fn edit_job_out(&mut self) {
        self.outstanding += 1;
        self.edits_out += 1;
    }

    /// A job back from the edit checker's thread.
    fn edit_job_back(&mut self) {
        self.outstanding = self.outstanding.saturating_sub(1);
        self.edits_out = self.edits_out.saturating_sub(1);
    }

    /// A check came back (O4: its stamp and queues); kept for the next tick.
    fn checks_back(&mut self, act: Act, checks: Checks) {
        self.outstanding = self.outstanding.saturating_sub(1);
        if let Some(m) = &self.measures {
            let open = Id::new(self.lineage, act.id).and_then(|id| self.open.get_mut(&id));
            m.checked(act.id, open.map(|o| &mut o.stamps));
        }
        self.checked.push((act, checks));
    }

    /// One tick, `n`, at world time `now` (its start), in the trunk's order (the module's list). With measures on,
    /// each phase is timed on the machine's steady clock ([`measures::PHASES`]; O4, K18c).
    /// Lockstep, between ticks: when the edit checker asked for the bodies and the last snapshot point passed unasked,
    /// they are built now as that tick left them, labelled with it (S10). Nothing moves a body between ticks.
    fn offer_asked(&mut self) {
        if let (Some(c), Some(b)) = (&self.edits, &self.bodies)
            && c.walkers.asked()
        {
            c.walkers
                .offer_map(b, self.replica.version(), c.offered.get());
        }
    }

    /// Where the open time of an act taken in the tick that starts at `now` is counted from (#8614): the newest tick
    /// due by the clock, when this one runs late. A clock behind (a slow start, a held clock thread) runs its owed
    /// ticks back to back, each at its own past start: counted from there, the act's deadline was already behind the
    /// machine's clock, the catch-up passed it in milliseconds, and an act that waits on a check off the clock (a
    /// creator's edit) ended `act.timed-out` before its check could come back. On time it is `now`.
    ///
    /// The clock's reading is an input from outside, so a tick that counts from past its own start says so to the
    /// recorder, once ([`Input::Late`]); a replay in lockstep is given it back ([`Config::late`]) and counts from
    /// the same world time, so the act ends at the same tick.
    fn opened(&mut self, now: Micros) -> Micros {
        let from = self.newest_due.map_or(now, |due| due.max(now));
        if from > now && !self.late_said {
            self.late_said = true;
            self.inputs.push(Input::Late {
                due: u64::try_from(from).unwrap_or(0),
            });
        }
        from
    }

    fn tick(&mut self, n: i64, now: Micros) {
        let on = self.measures.is_some();
        let mark = || on.then(measures::steady_us);
        let mut at = [None; measures::NPHASES + 1];
        at[0] = mark();
        // K5: a checkpoint once enough log has been written since the last, sealed between ticks, here before the
        // tick, and handed to its writer once every record it holds is on the disk (K18c, #5739): it never holds a
        // change the log lacks, and the clock never waits for the log's sync.
        self.checkpoint();
        at[1] = mark();
        self.tick = n;
        // #8614: a replay's tick that ran late live counts its acts' open time from where the live run did.
        self.late_said = false;
        if let Some(due) = self.late_at.remove(&n) {
            self.newest_due = Some(due);
        }
        // A restart finishes prior acceptance, never replays its action or infers physical success (#5911).
        // This follows checkpoint capture and precedes arrivals; replies use the normal tick sync.
        for context in std::mem::take(&mut self.interrupted_setdowns) {
            let answer = self.refused(context.actor, context.sequence, &Refusal {
                name: "act.interrupted",
                detail: "The command was interrupted; physical recovery may continue. Inspect the current world before asking for a new action.".into(),
            });
            self.answered(
                context.key,
                context.sequence,
                Some(context.id),
                None,
                &answer,
                (Vec::new(), Stamps::default()),
            );
        }
        if let Some(r) = self.edits.as_ref().and_then(|c| c.running.as_ref()) {
            r.set(u64::try_from(n).unwrap_or(0));
        }
        // 0. This tick's births (C3) and the intents that waited for them; then what arrived since the last tick, and
        // what a script set for this one, is taken now. The words on the disk as the tick starts are what the
        // directory's notices read by (#4134): in lockstep that is every word queued before it.
        let words_durable = self.text.marks().1;
        // Ended intents' receipt entries go ten minutes after they end (A1-4): nothing reads them once answered.
        let open = &self.open;
        self.receipts.trim(now, |id| open.contains_key(&id));
        self.births(now);
        self.notices(now, words_durable);
        self.tell_states();
        for (bytes, reply, stamps) in std::mem::take(&mut self.pending) {
            self.arrival(&bytes, reply, stamps, now);
        }
        if let Some(due) = self.scheduled.remove(&n) {
            for (bytes, reply) in due {
                self.arrival(&bytes, reply, Stamps::default(), now);
            }
        }
        if let Some(words) = self.scheduled_inputs.remove(&n) {
            self.presence.extend(words);
        }
        self.take_presence(now);
        self.take_withdrawn(now);
        at[2] = mark();
        // #8311: an act a restart found open and that was not sent again before its expiry is never taken again.
        if !self.reopened.is_empty() {
            self.reopened.retain(|_, r| !expired(r.expiry, now));
        }
        // 1. Due timers: acts whose deadline passed. A walk going for one stops in this tick and its end is written
        // by the deadline's name; a sit, a lie or a rise runs to its end, and the act ends with it.
        while let Some(id) = self.deadlines.due(now) {
            let Some(o) = self.open.get(&id) else {
                continue;
            };
            let (actor, sequence, body) = (o.actor, o.sequence, o.body);
            // A leave kept waiting for its safe moment (the fifth order) is answered when it goes through, never by
            // the act's deadline. Its deadline is dropped here, not set again: every held act runs again when what it
            // waits for ends (`Engine::unhold`) or each tick (`Engine::reruns`), and is answered then.
            if self
                .engine
                .as_ref()
                .is_some_and(|e| e.member_leave_pending(self.replica.tree(), id))
            {
                continue;
            }
            // A lift still waiting for its way (0.135 R2) is refused by name; the way, when it comes, is dropped.
            if self.engine.as_mut().is_some_and(|e| e.way_late(id)) {
                self.end(id, |c| c.refusal(actor, sequence, "carry-way-late"));
                continue;
            }
            let cut = self.bodies.as_mut().and_then(|b| b.time_out(id));
            // A form's run whose act timed out is left: it ends at its next stable moment (F3). An act still waiting
            // on its body's run (#4187) is left alone, and never starts.
            self.forms.leave(
                self.replica.tree(),
                self.bodies.as_mut(),
                body,
                Some(id),
                now,
            );
            match cut {
                Some(Cut::Stopped) => {
                    self.note(id, MOVE_ENDED, Some(TIMED_OUT), now);
                    let why = Refusal {
                        name: TIMED_OUT,
                        detail: TIMED_OUT_NEXT.to_owned(),
                    };
                    self.end(id, |c| c.refused(actor, sequence, &why));
                    continue;
                }
                Some(Cut::Finishing) => {
                    self.overdue.insert(id);
                    continue;
                }
                None => {}
            }
            self.stop_put(id, now);
            self.end(id, |c| c.refusal(actor, sequence, TIMED_OUT));
        }
        // 1. The clock's mapping, when this start applies one (E7b, #3516); then the world node's sky: its timers due
        // in this tick, each at its due time (E6, #3369).
        self.put_clock(now);
        self.fire_sky(now);
        // 1. The kinds the release added since the world's header, defined at this start's first tick (#4954).
        self.put_kinds(now);
        // 1. What the default body is made of, on the world's root, when this start's differs (#5068).
        self.put_family(now);
        // 1. Where the host puts new Souls, on the world's root, when this start's differs (#6723).
        self.put_point(now);
        // 1. Loose things' ends due in this tick, each at its due time (F10b, #3476).
        self.fire_loose(now);
        at[3] = mark();
        // 1-3. The bodies' own timers, skills through the host, the controller; then their motion on their nodes.
        self.step_bodies(now);
        self.write_motion(now);
        at[4] = mark();
        // 4. Committed acts: the checks back since the last tick, then the moves taken. In the order the acts were
        // taken (their ids), not the order the checker threads finished them in, which no two runs share (#8788).
        let mut back = std::mem::take(&mut self.checked);
        back.sort_by_key(|(act, _)| act.id);
        for (mut act, checks) in back {
            let Some(id) = Id::new(self.lineage, act.id) else {
                continue;
            };
            // Ended already (its deadline passed): the late check is dropped.
            let Some(o) = self.open.get(&id) else {
                continue;
            };
            let (actor, sequence) = (act.actor, o.sequence);
            if expired(o.expiry, now) {
                self.end(id, |c| c.refusal(actor, sequence, "intent.expired"));
                continue;
            }
            // A described spot is bound here, once; the move then starts with this tick's moves.
            if let Some(s) = act.spot.take() {
                match bind_spot(s, act.body, actor) {
                    Ok(asked) => self.moving.push((id, asked)),
                    Err(reason) => self.end(id, |c| c.refusal(actor, sequence, &reason)),
                }
                continue;
            }
            if !self.loose.idle() {
                let changes = checks.candidates.iter().flat_map(|c| &c.changes);
                let ends = Ends::unlinking(self.replica.tree(), changes);
                self.unlinked.extend(ends);
            }
            // #3700: the checker read the private marks above the thing outside its read set; a mark committed since
            // still binds, so the candidate this commit would take is asked again on the live tree.
            let soul = match actor {
                Actor::Soul(s) => s,
                _ => act.body,
            };
            let taking = checks.candidates.iter().find(|c| {
                sim::commit::unchanged(&self.replica, &c.reads)
                    && matches!(c.verdict, sim::commit::Verdict::Yes)
            });
            if taking.is_some_and(|c| {
                replica::who_may::private_to(self.replica.tree(), c.node, soul).is_some()
            }) {
                self.end(id, |c| c.refusal(actor, sequence, "object.private"));
                continue;
            }
            match sim::commit::commit_guarded(&mut self.replica, &checks, now, &self.structure) {
                Outcome::Applied { part, .. } => {
                    self.unsealed = true;
                    self.receipts.index(&part.effects);
                    self.effects.extend(part.effects.iter().cloned());
                    self.parts.push(part);
                    self.end(id, |c| Answer::Receipt {
                        actor,
                        sequence,
                        intent: id,
                        entries: c.receipts.entries(id).to_vec(),
                        names: BTreeMap::new(),
                    });
                }
                Outcome::Recheck { version } => {
                    if let Some(m) = &self.measures {
                        m.left_tick(act.id);
                        m.to_check(act.id, None);
                    }
                    act.recheck = Some(version);
                    if self.acts.send(act).is_ok() {
                        self.outstanding += 1;
                    }
                }
                Outcome::Refused { reason } => {
                    self.end(id, |c| c.refusal(actor, sequence, &reason));
                }
            }
        }
        // 4b. Checked edits (G1b): committed through `sim::edit`, or refused whole.
        self.edits(now);
        self.undos(now);
        self.wears(now);
        // 4c. Checked set-downs (#3604): committed with lookups only, or refused by name.
        self.set_downs(now);
        self.helds(now);
        self.crews_parts(now);
        // #8385: the places of things this tick's commits moved, before a form or a move of this tick reads them.
        self.places_follow();
        self.start_forms(now);
        self.start_moves(now);
        self.follow_orders(now);
        self.take_parts(now);
        self.end_entries(now);
        self.write_forms(now);
        // 4d. Forms' things made where the body stands, asked this tick, to the edit checker's thread (#6520).
        self.makes_out(now);
        // 4. What the tick's acts made loose or kept: its timers, in the same tick (F10b, #3476).
        self.set_loose(now);
        // E14b: a body that left the seat or standing place its form put it in, by any act but a form of that same
        // thing, leaves that form's links too, in this tick (a listener who rises is no longer in the lecture's
        // audience; a dancer who steps off the floor is no longer a dancer).
        self.untie(now);
        // The bodies as they stand after the tick's steps and starts, for the edit checker (G1d): before the tick's
        // frozen copy (6).
        if let (Some(w), Some(b)) = (&self.walkers, &self.bodies) {
            let tick = u64::try_from(n).unwrap_or(0);
            w.offer_map(b, self.replica.version(), tick);
            if let Some(c) = &self.edits {
                c.offered.set(tick);
            }
        }
        // The rows of kept leaves whose requests ended, cleared in this tick's part with their answers.
        for id in std::mem::take(&mut self.ended_leaves) {
            let cleared = match self.engine.as_mut() {
                Some(e) => e.kept_leave_ended(self.replica.tree(), id, now),
                None => Vec::new(),
            };
            if !cleared.is_empty()
                && let Err(r) = self.commit_forms(cleared)
            {
                eprintln!("worldd: an ended leave's row was not cleared: {r}");
            }
        }
        at[5] = mark();
        remember_orders(&mut self.order_records, &self.effects);
        // #8354: the parts this tick's effects turned, which the page draws turning for a while after.
        self.forms.turned(self.replica.tree(), &self.effects, now);
        // #8305: a wait the engine counted from past this tick's start read the clock as an act's open time does
        // (`opened`): the same `Late` input, once a tick, in a live run and its replay alike.
        if let Some(due) = self.engine.as_mut().and_then(|e| e.counted_late.take())
            && !self.late_said
        {
            self.late_said = true;
            self.inputs.push(Input::Late {
                due: u64::try_from(due).unwrap_or(0),
            });
        }
        // 5. The tick's input record, then its part: effects, answers, the bodies that moved, the tick, the state.
        for i in &self.inputs {
            if let Input::Intent { id, soul, .. } = i {
                self.taken.insert(*soul, (*id, self.tick));
            }
        }
        let oldest = self.listed.values().map(|(.., l)| l.blocked).min();
        let bodies = self.bodies.as_ref();
        keep_taken(&mut self.taken, oldest, |b| {
            bodies.is_some_and(|x| x.runner.controller.body(b).is_some())
        });
        let inputs = match std::mem::take(&mut self.inputs) {
            i if i.is_empty() => None,
            i => recorder::record(u64::try_from(n).unwrap_or(0), &i).ok(),
        };
        let (moved, poses) = self
            .bodies
            .as_mut()
            .map(Bodies::moved_and_poses)
            .unwrap_or_default();
        let record = (!self.rows.is_empty()
            || !self.effects.is_empty()
            || !moved.is_empty()
            || !self.new_setdown_answers.is_empty())
        .then(|| {
            // #8311: the acts taken since the last part and still open. They wait for a part written for its own
            // sake, so they cost no record: what an act does is logged in a part, which then carries the act first.
            let opened: Vec<Value> = std::mem::take(&mut self.new_opened)
                .iter()
                .filter_map(|id| self.opened.get(id).map(Reopened::to_value))
                .collect();
            let state = self.state_of(&poses);
            let mut fields = BTreeMap::from([
                (1, Value::Bytes(self.replica.header().hash().to_bytes())),
                (
                    2,
                    Value::Array(self.effects.drain(..).map(|e| e.to_value()).collect()),
                ),
                (ANSWERED, Value::Array(std::mem::take(&mut self.rows))),
                (
                    BODIES,
                    Value::Array(
                        moved
                            .iter()
                            .map(|(id, p, s, on, from)| match on {
                                Some(on) => bodies::row_on(*id, p, *on),
                                None => bodies::row_from(*id, p, *s, *from),
                            })
                            .collect(),
                    ),
                ),
                (TICK, Value::Uint(u64::try_from(n).unwrap_or(0))),
                (STATE, Value::Bytes(state.to_vec())),
            ]);
            if !self.new_setdown_answers.is_empty() {
                fields.insert(
                    PENDING_SETDOWNS,
                    Value::Array(
                        std::mem::take(&mut self.new_setdown_answers)
                            .iter()
                            .map(SetDownAnswer::to_value)
                            .collect(),
                    ),
                );
            }
            if !opened.is_empty() {
                fields.insert(OPENED, Value::Array(opened));
            }
            encode(&Value::Map(fields)).unwrap_or_default()
        });
        // The next tick's writes start with a whole record's room.
        sim::commit::open_room(sim::commit::TICK_PARTS_MOST);
        if record.is_some() {
            self.unsealed = true;
        }
        at[6] = mark();
        // #8385: and of things the tick's later commits moved (a form's, a landing set down on the clock).
        self.places_follow();
        self.places_followed = 0;
        // 6. The frozen copy, for the checkers and readers.
        let parts = std::mem::take(&mut self.parts);
        if !parts.is_empty() {
            self.note_entry_ends(&parts);
            if self.roots.is_some() {
                self.seal();
                let root = self.replica.tree().node(self.replica.tree().root());
                let hash = root.and_then(|n| n.sealed()).map(|h| h.to_bytes());
                let hex: String = hash
                    .unwrap_or_default()
                    .iter()
                    .map(|b| format!("{b:02x}"))
                    .collect();
                let line = format!("{} {hex}\n", self.replica.version());
                if let Some(f) = self.roots.as_mut() {
                    let _ = f.write_all(line.as_bytes());
                }
            }
            self.publisher.publish(parts.clone());
            measures::FROZEN_KEPT.store(
                self.publisher.counts().kept,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
        // 7. The answers thread appends, syncs, hands the synced tick to the view tier, then answers.
        let replies = std::mem::take(&mut self.replies);
        let bytes = inputs.as_ref().map_or(0, Vec::len) + record.as_ref().map_or(0, Vec::len);
        let written = u64::from(inputs.is_some()) + u64::from(record.is_some());
        let handed = mark();
        // Framed now, with the tick's last version: every answer of the tick carries that version or an older one.
        let version = self.version();
        let progress: Vec<_> = std::mem::take(&mut self.progress)
            .into_iter()
            .map(|(id, to, actor, sequence, left, expected)| {
                (to, progress(&version, actor, sequence, id, left, expected))
            })
            .collect();
        if written > 0 || !replies.is_empty() || !progress.is_empty() || !parts.is_empty() {
            // While the log is behind (a tick still waits for the disk), this one will wait too: it holds its bytes
            // exactly, not an encoder's room to grow (#5707). A tick the log keeps up with skips the realloc.
            let (mut inputs, mut record) = (inputs, record);
            let behind = self
                .measures
                .as_ref()
                .is_some_and(|m| m.log_waiting.ticks() > 0);
            if behind {
                for b in [&mut inputs, &mut record].into_iter().flatten() {
                    b.shrink_to_fit();
                }
            }
            let parts: Vec<Vec<u8>> = parts.iter().map(|p| p.stored().to_vec()).collect();
            let size = bytes
                + parts.iter().map(Vec::len).sum::<usize>()
                + replies.iter().map(|r| r.1.len()).sum::<usize>()
                + progress.iter().map(|p| p.1.len()).sum::<usize>();
            let size = u64::try_from(size).unwrap_or(u64::MAX);
            if let Some(m) = &self.measures {
                m.log_waiting.handed(size);
            }
            let _ = self.answers.send(Tick {
                inputs,
                record,
                replies,
                started: at[0],
                handed,
                bare: progress,
                parts,
                words: self.text.marks().0,
                ran: None,
                size,
                to: Some(handed_after(now)),
            });
        }
        self.records += written;
        self.since += bytes as u64;
        at[7] = mark();
        // 8. A slice of the auditor: faults named, nothing repaired, the clock never stopped.
        // A seat of several places (E16) holds its `most` bodies; a thing slot its entry's `most` things, as its slots
        // field says (#7748: a line's linens, a shelf's books; #7893); every other slot one.
        let slots = self.bodies.as_ref().map(|b| &b.slots);
        let tree = self.replica.tree();
        let most = |thing: Id, slot: u64| {
            let of_places = slots
                .and_then(|s| s.place_in(thing, slot))
                .map(|p| usize::try_from(p.most()).unwrap_or(usize::MAX));
            let things = || {
                let node = tree.node(tree.handle(thing)?)?;
                let m = sim::ground::scene::slot_most(
                    node.fields().get(&sim::ground::scene::F_SLOTS)?,
                    slot,
                )?;
                Some(usize::try_from(m).unwrap_or(usize::MAX))
            };
            of_places.or_else(things).unwrap_or(1)
        };
        // The slice stops at AUDIT_TIME, and its faults are printed on the auditor's own thread (#3422): one write to
        // a loaded stderr blocked for 300 ms. The clock only queues a line, and drops and counts one with no room.
        let until = Instant::now() + AUDIT_TIME;
        let mut cut = false;
        let slice = self
            .auditor
            .slice_within(self.replica.tree(), self.audit, &most, &mut || {
                cut = Instant::now() >= until;
                cut
            });
        AUDIT.slice(cut, self.auditor.passes);
        self.faults += slice.faults.len() as u64;
        // souls#7956: a fault that stands is said once a pass, counted, not once a node a pass
        self.tally.add(&slice.faults);
        if slice.pass_ended {
            for c in self.tally.end() {
                match self.audit_out.try_send(c) {
                    Ok(()) => AUDIT.sent(),
                    Err(_) => AUDIT.dropped(),
                }
            }
        }
        at[8] = mark();
        if let Some(m) = &self.measures {
            // The Souls embodied now, for `health.json` (the home page's count, 26 Nov): off the tick's phases.
            m.souls(self.life.as_ref().map(|l| l.life.embodied().count()));
            let mut phases = [0; measures::NPHASES];
            for (i, p) in phases.iter_mut().enumerate() {
                if let (Some(a), Some(b)) = (at[i], at[i + 1]) {
                    *p = b.saturating_sub(a);
                }
            }
            m.tick(phases);
        }
    }

    /// K5's checkpoint, when due and the log is on the disk up to every record handed to it (K18c, #3176): the
    /// tree, where the log resumes (K4b) and what a restart needs besides the tree ([`Carry`], in the root's seed).
    /// Nothing in hand (O2, 0.133 S3b): no intent queued or open, no act forming or checking, no body moving for one.
    /// A form's own timers outlive no act, so an open act covers them.
    fn still(&self) -> bool {
        self.pending.is_empty()
            && self.scheduled.is_empty()
            && self.outstanding == 0
            && self.open.is_empty()
            && self.in_flight.is_empty()
            && self.moving.is_empty()
            && self.walks.is_empty()
            && self.forming.is_empty()
            && self.engine_acts.is_empty()
            && self.inputs.is_empty()
            && self.presence.is_empty()
            && self.scheduled_inputs.is_empty()
            // #5378: a Soul away is freed on time, never after a sleep that forgot it (at most two minutes awake).
            && self.away.next_due().is_none()
            // #7320: a withdrawn kind's live activity is let go before the world sleeps.
            && self.engine.as_ref().is_none_or(|e| !e.withdrawing())
            // #7408: a landing judged off the clock is answered, and the load goes down, before the world sleeps.
            && self.seated.is_empty()
            && self.engine.as_ref().is_none_or(|e| !e.landing_judged())
            && self.bodies.as_ref().is_none_or(Bodies::still)
    }

    /// #5378 (T8 of #5269): the gateway's words of whose clients are connected since the last tick, each recorded as
    /// an input and taken ([`crate::away::Away::apply`]); then each Soul whose client has been away
    /// [`crate::away::GONE_AFTER`] leaves its activities ([`Engine::gone`], a membership change only, all on one copy
    /// of the tree); one holding a part alone is asked again when its crew changes ([`Engine::kept_changed`]), one
    /// refused for a passing reason (a part on its way up) shortly ([`crate::away::AGAIN`]).
    /// #7320: each live activity of a kind withdrawn at a commit ends, its members let go as their leaves would
    /// ([`Engine::withdraw_members`]).
    fn take_withdrawn(&mut self, now: Micros) {
        let (Some(e), Some(b)) = (self.engine.as_mut(), self.bodies.as_mut()) else {
            return;
        };
        if e.withdrawing() {
            e.withdraw_members(self.replica.tree(), &mut b.runner.controller, now);
        }
    }

    fn take_presence(&mut self, now: Micros) {
        let mut told = false;
        for i in std::mem::take(&mut self.presence) {
            let embodied: Vec<Id> = self
                .life
                .as_ref()
                .map(|l| l.life.embodied().map(|(soul, _)| soul).collect())
                .unwrap_or_default();
            let i = self.away.resolve(i, embodied);
            self.away.apply(&i, now);
            self.inputs.push(i);
            told = true;
        }
        let (Some(e), Some(b)) = (self.engine.as_mut(), self.bodies.as_mut()) else {
            return;
        };
        let away = &self.away;
        if told {
            e.kept_retain(|soul| away.since(soul));
        }
        // Due now, and those holding a part alone whose crew changed since (still away since then).
        let mut gone = self.away.gone(now);
        gone.extend(e.kept_changed());
        if gone.is_empty() {
            return;
        }
        for soul in e.gone(self.replica.tree(), &mut b.runner.controller, &gone, now) {
            self.away.again(soul, now);
        }
        // #5759, #5774: one seated by a form on another thing's seat (a lecture's listener, not a sleeper in its own tent),
        // or held standing in a standing slot a form handed it into (a speaker at its lectern), stands up; the form's
        // links end with the seat ([`crate::acts::Acts::untie`]). Other moves its start committed are answered as any
        // start's.
        let mut started = Vec::new();
        for &(soul, _) in &gone {
            let body = self
                .life
                .as_ref()
                .map_or(Some(soul), |l| l.life.body_of(soul));
            if let Some(body) = body
                && self
                    .forms
                    .still_seated(self.replica.tree(), Some(&*b), body)
                && self.forms.stands_when_away(body)
            {
                self.forms.stood_away(body);
                started.extend(b.stand_away(body));
            } else if let Some(body) = body
                && self.forms.held_near(self.replica.tree(), Some(&*b), body)
            {
                // #7943: a near role's member standing off its seat has nothing to stand up from: its links end as
                // the seated one's do (`Acts::untie`, stood up as away), so its place is not held by one who has gone.
                self.forms.stood_away(body);
            }
        }
        self.answer_started(started, now);
        // #6485: one holding a link its thing's own leave passes on (a turn) is taken out of that thing as the leave
        // takes it out, the turn going to the next member ([`crate::acts::Acts::away_leaves`]): a dropped agent holds
        // up no round.
        for &(soul, since) in &gone {
            let body = self
                .life
                .as_ref()
                .map_or(Some(soul), |l| l.life.body_of(soul))
                .unwrap_or(soul);
            let out = self
                .forms
                .away_leaves(self.replica.tree(), soul, body, since, now);
            // #7028: a leave the world refuses to write is named and asked again shortly, so the turn is not left
            // with one who has gone; refused too often, the next ask only takes its links down.
            if !out.is_empty() {
                let written = self.try_own(out);
                self.forms
                    .away_leave_answered(&mut self.away, soul, since, now, written);
            }
        }
    }

    /// The earliest due time over the world's due lists (O2): the sky's, the bodies' (moves and the wind-down), the
    /// activities', the loose things' ends and the forms' timers (#3991: a bell's fade, a planter's next stage).
    fn next_due(&self) -> Option<Micros> {
        [
            self.sky.as_ref().and_then(|h| h.due.next_due()),
            self.bodies.as_ref().and_then(Bodies::next_due),
            self.engine.as_ref().and_then(Engine::next_due),
            self.loose.next_due(),
            self.forms.next_due(),
            self.away.next_due(),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn checkpoint(&mut self) {
        let Some(c) = self.checkpoints.as_mut() else {
            return;
        };
        let at = self.durable.at();
        // #5739: one sealed while the log was behind is handed to the writer once the log is on the disk up to its
        // record; until then the log after it counts toward the next.
        if let Some(u) = self.unsynced.take() {
            if at.record < u.record || c.hand_held() {
                self.unsynced = Some(u);
                return;
            }
            u.hand(c);
        }
        c.appended(std::mem::take(&mut self.since));
        // #8770: nor one while the last is still being written: the log after it counts toward the next here too.
        if !c.due() || c.busy() {
            return;
        }
        let mut carry = Carry::of(
            &self.sequences,
            self.next_intent,
            self.bodies.as_ref().map(Bodies::placed).unwrap_or_default(),
            self.tick,
            &self.order_records,
            &self
                .bodies
                .as_ref()
                .map(|b| b.wind.carried())
                .unwrap_or_default(),
        );
        carry.away = Some(self.away.to_value());
        carry.pending_setdowns = self.pending_setdowns.values().cloned().collect();
        carry.opened = self
            .opened
            .values()
            .chain(self.reopened.values())
            .cloned()
            .collect();
        carry.held = self
            .bodies
            .as_ref()
            .map(Bodies::held_from)
            .unwrap_or_default();
        let version = Version {
            lineage: self.lineage,
            zone: self.zone,
            epoch: self.epoch,
            sequence: self.replica.version(),
        };
        let minter = Minter::at(self.lineage, self.next_intent);
        let Some(c) = self.checkpoints.as_mut() else {
            return;
        };
        // One seal for both: what the roots file's seals hashed since the last checkpoint, then what changed after.
        let mut sealed = match self.replica.seal() {
            Ok(sealed) => sealed,
            Err(e) => return not_taken(&e),
        };
        self.unsealed = false;
        let mut nodes = std::mem::take(&mut self.fresh);
        nodes.append(&mut sealed.nodes);
        sealed.nodes = nodes;
        let u = Unsynced {
            sealed,
            version,
            record: self.records,
            at,
            minter,
            carry: carry.to_bytes(),
        };
        // K18c: it never holds a change the log lacks. The log behind (a sync slower than a tick under steady load
        // is behind at every tick's start), it is held, never waited for: the clock never waits on the disk (#5739).
        if at.record < self.records || c.hand_held() {
            self.unsynced = Some(u);
        } else {
            u.hand(c);
        }
    }

    fn ran(&mut self) -> Ran {
        let panicked = self
            .bodies
            .as_ref()
            .map_or(0, |b| b.runner.units.ended.len() as u64);
        let mut seated: Vec<(Id, Id)> = self
            .bodies
            .as_ref()
            .map(|b| {
                b.slots
                    .seated()
                    .into_iter()
                    .map(|(b, t, _)| (b, t))
                    .collect()
            })
            .unwrap_or_default();
        seated.sort();
        Ran {
            tick: self.tick,
            state: self.state(),
            faults: self.faults,
            panicked,
            seated,
            searched: self.bodies.as_ref().map_or(0, Bodies::searched),
            ways_kept: self.engine.as_ref().map_or((0, 0), Engine::ways_kept),
            still: self.still(),
            answered: Vec::new(),
        }
    }
}

/// `walk.stopped-short`'s words (#5619 A4): its next must be able to change something. The walk was already sent
/// again from where it stood, its place let go between sends (#5808), so the same walk ends the same way; a walk to
/// another point moves it, and its place with it. Whole within an answer's [`replica::intents::DETAIL_MOST`] bytes.
///
/// #8513: `thing` is given for a walk to a thing whose place had changed when the walk came to where it was last sent
/// and that was not sent on again: how far from the thing the body stands now, mm, when both are in one frame. Its
/// words say only that, with no count, and name nobody and no place.
fn stopped_short_detail(mm: u64, thing: Option<Option<u64>>) -> String {
    if let Some(away) = thing {
        let far = away.map_or_else(String::new, |mm| format!(" {mm} mm from it"));
        return format!(
            "stopped{far}: it had moved again when the walk came to where it was sent; next: look for where it is \
             now, then walk to it again once it is at rest"
        );
    }
    format!(
        "stopped {mm} mm short of the point it was sent to: no way nearer it that this body can walk (ground it \
         cannot stand on, or bodies in the way); walking there again changes nothing; next: walk to another point \
         first, or choose another point"
    )
}

/// A checkpoint sealed on the clock thread and not yet handed to its writer (#5739): what
/// [`Checkpoints::take_sealed`] takes.
struct Unsynced {
    sealed: replica::tree::Sealed,
    version: Version,
    record: u64,
    at: sim::log::At,
    minter: Minter,
    carry: Vec<u8>,
}

impl Unsynced {
    fn hand(self, c: &mut Checkpoints) {
        let resume = Some((self.at, &self.minter));
        if let Err(e) = c.take_sealed(self.sealed, self.version, self.record, resume, &self.carry) {
            not_taken(&e);
        }
    }
}

/// #5634: on the clock thread, and a full disk's: never held up by the print.
fn not_taken(e: &Refusal) {
    crate::said::err(format!("worldd: a checkpoint was not taken: {e}"));
}

// Diagnostic only: enabled on the I/O threads, never by the deterministic clock. No payload or actor id leaves.
fn delivery_trace(enabled: bool, stage: &str, frame: &[u8], outcome: &str) {
    if !enabled {
        return;
    }
    let Ok(d) = decode(frame) else { return };
    let Value::Map(m) = d.value else { return };
    let Some(Value::Map(a)) = m.get(&2) else {
        return;
    };
    let (Some(actor), Some(Value::Uint(sequence)), Some(Value::Uint(kind))) =
        (a.get(&1), a.get(&2), a.get(&3))
    else {
        return;
    };
    let Ok(actor) = encode(actor) else { return };
    let actor = replica::encode::to_hex(&replica::ids::sha256(&actor));
    let version = match m.get(&1) {
        Some(Value::Array(v)) => v.last().and_then(|v| match v {
            Value::Uint(n) => Some(*n),
            _ => None,
        }),
        _ => None,
    };
    eprintln!(
        "worldd: join-delivery stage={stage} actor-hash={actor} sequence={sequence} kind={kind} version={version:?} outcome={outcome}"
    );
}

/// The auditor's printer (#3422): each line the clock queued, in the `worldd: audit: Fault { … }` form (souls#7956: one a
/// fault name a pass, the first found, with ` (N <name> this pass)` when there were more), and after
/// any line the clock dropped while this thread was behind, how many. A blocked stderr holds this thread, and the
/// process's stderr lock with it. A write that fails is passed over, so this thread outlives a closed stderr. A drop
/// happens only while the queue is full, so a line read after it always says it.
fn print_audit(faults: Receiver<Counted>) {
    let mut said = 0;
    for f in faults {
        let _ = writeln!(std::io::stderr().lock(), "worldd: audit: {f}");
        AUDIT.printed();
        let dropped = AUDIT.drops();
        if dropped > said {
            let _ = writeln!(
                std::io::stderr().lock(),
                "worldd: audit: {} fault lines dropped while the printer was behind ({dropped} in all, {} queued at most)",
                dropped - said,
                AUDIT.limit_now()
            );
            said = dropped;
        }
    }
}

/// The answers thread: each tick's records appended and on the disk before its answers leave, then the part handed to
/// the view tier. A log that fails stops it for good: nothing is answered that is not on the disk.
// Each argument is one consumer of the durable tick (views, follower, served feed, sync thread); a struct would only
// rename them.
#[allow(clippy::too_many_arguments)]
fn answer_loop<S: Storage + 'static>(
    mut log: Log<S>,
    ticks: Receiver<Tick>,
    batch_bytes: u64,
    tier: Option<Arc<Tier>>,
    measures: Option<Arc<Measures>>,
    synced: Option<Sender<Synced>>,
    progress: Option<(
        Arc<std::sync::atomic::AtomicI64>,
        Arc<std::sync::atomic::AtomicI64>,
    )>,
    served: Option<crate::views::served::Feed>,
    mut follow: Option<Offer>,
    syncs: Sender<ToSync>,
    text: Arc<Store>,
    halted: Option<Box<dyn FnOnce(String) + Send>>,
    lockstep: bool,
) {
    let trace = std::env::var_os("SOULS_JOIN_DELIVERY_TRACE").is_some_and(|v| v == "1");
    // Lockstep: the answer frames sent since the last report, handed to the next (`Ran::answered`).
    let mut answered: Vec<Vec<u8>> = Vec::new();
    // A failed log or text store ends the thread for good (`sim::log` rule 6), said by name and handed to `halted`.
    let mut halted = halted;
    let mut halt = |why: String| {
        // #5634: never held up by the print, so `halted` always runs.
        crate::said::err(format!("worldd: {why}, nothing more is answered"));
        if let Some(h) = halted.take() {
            h(why);
        }
    };
    let mut k = 0u64;
    let mut give_back = GiveBack::default();
    // The ticks handed over by now are one batch (#4134): its words and then its records go to the disk with one wait
    // each, so a busy disk delays the answers by a sync or two, not by a sync per tick. Records are appended, and
    // answers sent, in tick order. A batch stops at `batch_bytes` ([`BATCH_BYTES`]): after a stall, the thousands of ticks that waited
    // go to the disk a few MB at a time, so their copies (the log's, the views', the stream's) are made for one batch
    // at once, never for all of them.
    // #6893: how far the world got, said to `synced`'s reader (Config::synced_to): a batch's newest tick once its
    // records are sent; with no tick waiting, the clock's newest tick (one with no record sends none here).
    let mut next: Option<Tick> = None;
    loop {
        let first = match next.take() {
            Some(t) => t,
            None if progress.is_none() => match ticks.recv() {
                Ok(t) => t,
                Err(_) => break,
            },
            None => match ticks.recv_timeout(PROGRESS_EVERY) {
                Ok(t) => t,
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(p) = &progress {
                        pass_progress(p, &ticks, &mut next, None);
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            },
        };
        let mut bytes = first.size;
        let mut batch = vec![first];
        while bytes < batch_bytes
            && let Ok(t) = ticks.try_recv()
        {
            bytes += t.size;
            batch.push(t);
        }
        let keys = k..k + batch.len() as u64;
        k = keys.end;
        if let Some(m) = &measures {
            for (key, t) in keys.clone().zip(&batch) {
                m.queues[measures::LOG].enter(key, t.handed.unwrap_or_else(measures::steady_us));
            }
        }
        // The batch's words first: the clock queued them and went on; the log takes no reference before the words it
        // names are on the disk. A failed text store is final, as a failed log is.
        let words = batch.iter().map(|t| t.words).max().unwrap_or(0);
        if words > 0
            && let Err(e) = text.wait(words)
        {
            halt(format!("the text store failed: {e}"));
            return;
        }
        let mut last = None;
        let mut done = Vec::with_capacity(batch.len());
        for mut t in batch {
            let mut appended = Vec::new();
            let mut durable_part = None;
            for (k, bytes) in [t.inputs.take(), t.record.take()].into_iter().enumerate() {
                let Some(bytes) = bytes else { continue };
                // Parts only (not the recorder's input records) go to the view tier and to what follows the world.
                let part = k == 1;
                let copy = (part && tier.is_some()).then(|| bytes.clone());
                let kept = (part && follow.is_some()).then(|| bytes.clone());
                let sent = synced.as_ref().map(|_| bytes.clone());
                if part && served.is_some() {
                    durable_part = Some(bytes.clone());
                }
                match log.append(bytes) {
                    Ok(n) => {
                        last = Some(n);
                        if let (Some(tier), Some(b)) = (&tier, copy) {
                            tier.offer(n, b);
                        }
                        if let (Some(f), Some(b)) = (follow.as_mut(), kept) {
                            f(n, b);
                        }
                        if let Some(b) = sent {
                            appended.push(Synced {
                                record: n,
                                bytes: b,
                                input: k == 0,
                            });
                        }
                    }
                    Err(e) => {
                        halt(format!("the log failed: {e}"));
                        return;
                    }
                }
            }
            if trace {
                for (_, frame, _) in &t.replies {
                    delivery_trace(trace, "log-wait", frame, "appended");
                }
            }
            done.push((t, appended, durable_part));
        }
        if let Some(n) = last
            && let Err(e) = log.wait_durable(n + 1)
        {
            halt(format!("the log failed: {e}"));
            return;
        }
        let batch_to = done.iter().filter_map(|(t, _, _)| t.to).max();
        for (key, (t, appended, durable_part)) in keys.zip(done) {
            if trace {
                for (_, frame, _) in &t.replies {
                    delivery_trace(trace, "log-durable", frame, "ready");
                }
            }
            if let Some(tx) = &synced {
                for s in appended {
                    let _ = tx.send(s);
                }
            }
            if let (Some(v), Some(r)) = (&served, durable_part) {
                v.record(r);
            }
            // The sync thread's copy takes the tick once it is on the disk, before its answers leave (C16).
            // As their stored bytes: the sync thread reads them back, off this thread (#5707).
            if !t.parts.is_empty() {
                let _ = syncs.send(ToSync::Parts(t.parts));
            }
            let synced = measures.as_ref().map(|_| measures::steady_us());
            for (waiters, frame, mut stamps) in t.replies {
                let frame = match &measures {
                    Some(m) => {
                        stamps.0[3] = t.started;
                        stamps.0[4] = t.handed;
                        stamps.0[5] = synced;
                        stamps.0[6] = Some(measures::steady_us());
                        measures::with_block(frame, &m.answered(&stamps))
                    }
                    None => frame,
                };
                for w in waiters {
                    let sent = w.send(frame.clone());
                    delivery_trace(
                        trace,
                        "reply-channel",
                        &frame,
                        if sent.is_ok() { "queued" } else { "closed" },
                    );
                }
                if lockstep {
                    answered.push(frame);
                }
            }
            for (waiters, frame) in t.bare {
                for w in waiters {
                    let _ = w.send(frame.clone());
                }
            }
            if let Some((done, mut ran)) = t.ran {
                ran.answered = std::mem::take(&mut answered);
                let _ = done.send(ran);
            }
            if let Some(m) = &measures {
                m.queues[measures::LOG].leave(key);
                m.log_waiting.answered(t.size);
            }
        }
        let left = measures.as_ref().map_or(0, |m| m.log_waiting.bytes());
        give_back.after_batch(bytes, left);
        if let Some(p) = &progress {
            pass_progress(p, &ticks, &mut next, batch_to);
        }
    }
}

/// #6893: how far the world has handed its records once the tick at `now` is: every record stamped before `now`. Not
/// the tick's end: a timer fires in the first tick at or after its due time and its entries keep that time (#3991,
/// #5730), so the next tick still writes entries stamped in (`now`, `now` + tick]; the sky's and loose things' are
/// stamped at or after `now` too. Said as the tick's end, a stream cut on it (PublicWriter::reached) found such a
/// record late for a half second it had already written.
pub(crate) const fn handed_after(now: Micros) -> Micros {
    now
}

/// #6893: how often the answers thread, with no tick to take, says how far the clock got (Config::synced_to).
const PROGRESS_EVERY: Duration = Duration::from_millis(10);

/// How far the clock's newest tick has handed ([`handed_after`]), and [`Config::synced_to`].
type SyncedProgress = (
    Arc<std::sync::atomic::AtomicI64>,
    Arc<std::sync::atomic::AtomicI64>,
);

/// #6893: after a batch (`to`, what its newest tick has handed, its records sent) or a wait with no tick: raises `synced_to` to
/// what every record sent covers. The clock's mark only when no tick waits, read before the queue is looked at, so
/// a tick the clock sent before raising it is never passed; a tick found waiting is kept in `next` for the next batch.
fn pass_progress(
    progress: &SyncedProgress,
    ticks: &Receiver<Tick>,
    next: &mut Option<Tick>,
    to: Option<Micros>,
) {
    use std::sync::atomic::Ordering;
    let (ticked, synced_to) = progress;
    if let Some(to) = to {
        synced_to.fetch_max(to, Ordering::Release);
    }
    if next.is_some() {
        return;
    }
    let clock = ticked.load(Ordering::Acquire);
    match ticks.try_recv() {
        Ok(t) => *next = Some(t),
        Err(_) => {
            synced_to.fetch_max(clock, Ordering::Release);
        }
    }
}

/// The most bytes of waiting ticks one batch takes to the disk (see [`answer_loop`]).
const BATCH_BYTES: u64 = 8 << 20;
/// A backlog this big, once answered, gives its memory back to the system.
const GIVE_BACK_PAST: u64 = 64 << 20;
/// At most one give-back in this time.
const GIVE_BACK_EVERY: std::time::Duration = std::time::Duration::from_secs(60);

/// After the disk was behind (#5482's way, for a backlog): the ticks that waited are freed once answered, but glibc
/// keeps the pages, so a world that waited out a stall stayed that much bigger for good. Once a backlog of at least
/// [`GIVE_BACK_PAST`] is answered down to one batch, [`TRIM`] on its own thread returns the free pages, at most once
/// a minute; it changes no world state and never runs on the clock's thread.
#[derive(Default)]
struct GiveBack {
    /// The biggest backlog since the last give-back, bytes.
    most: u64,
    last: Option<std::time::Instant>,
}

impl GiveBack {
    /// A batch of `took` bytes answered, `left` bytes still waiting.
    // Paced on the machine's clock, never the world's: it times only when memory is given back.
    #[allow(clippy::disallowed_methods)]
    fn after_batch(&mut self, took: u64, left: u64) {
        self.most = self.most.max(took + left);
        if self.most < GIVE_BACK_PAST
            || left > BATCH_BYTES
            || self.last.is_some_and(|t| t.elapsed() < GIVE_BACK_EVERY)
        {
            return;
        }
        let Some(trim) = TRIM.get().copied() else {
            return;
        };
        let backlog = self.most;
        self.most = 0;
        self.last = Some(std::time::Instant::now());
        if let Err(e) = thread::Builder::new()
            .name("give-back".into())
            .spawn(move || {
                let t = std::time::Instant::now();
                trim();
                crate::said::out(format!(
                    "memory: a backlog of {} MB answered; its free memory given back in {} ms",
                    backlog >> 20,
                    t.elapsed().as_millis()
                ));
            })
        {
            crate::said::err(format!(
                "memory: a backlog's memory not given back: no thread: {e}"
            ));
        }
    }
}

/// How the process gives free memory back to the system (`malloc_trim(0)` under glibc), set by `worldd serve`; with
/// none set, a backlog's memory is not given back.
pub static TRIM: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();

/// What a restart reads back from the log besides the tree: each body's last pose off a link and the last tick logged.
fn read_back(part: &Part, placed: &mut Placed, held: &mut HeldFrom, last: &mut Option<i64>) {
    if let Some(Value::Array(rows)) = part.rest.get(&BODIES) {
        // A row on a link (FOR-FABLE 8) is where a body was on a stair or a ladder: a restart stands it where its last
        // row off the link has it.
        for (id, pose, stance) in rows
            .iter()
            .filter(|r| !bodies::on_link(r))
            .filter_map(bodies::read_row)
        {
            placed.insert(id, (pose, stance));
            held.remove(&id);
        }
        // #7265: the place a body moving over moves from, from its row's fourth item; a later row without it ends it.
        for r in rows.iter().filter(|r| !bodies::on_link(r)) {
            if let (Some((id, _, _)), Some(k)) = (bodies::read_row(r), bodies::read_from(r)) {
                held.insert(id, k);
            }
        }
    }
    if let Some(Value::Uint(n)) = part.rest.get(&TICK) {
        *last = Some(i64::try_from(*n).unwrap_or(i64::MAX));
    }
}

fn time(e: replica::time::TimeRefusal) -> Refusal {
    Refusal {
        name: "time",
        detail: e.name().to_string(),
    }
}

/// The mappings a start applies, and the one in force, for its first tick to write (E7b).
type Publish = (Vec<Mapping>, Mapping);

/// A part's check, seen by a debug build's test ([`Config::test_part_checked`]).
#[cfg(any(test, debug_assertions))]
type PartCheckHook = Box<dyn Fn(&crate::assembly::Ready, bool) + Send>;

/// Called before the place classes judged again are answered ([`Config::test_places_judged`]).
#[cfg(any(test, debug_assertions))]
type PlacesJudgedHook = Box<dyn Fn() + Send>;

#[cfg(any(test, debug_assertions))]
fn part_maps_prepared(checked: &Result<Option<PartMaps>, crate::setdown::PartRefusal>) -> bool {
    matches!(checked, Ok(Some(part)) if part.maps.is_some())
}

/// The world's time line at a start (E7b, #3516): the first mapping (world time is real time), then each the log
/// holds; with a rate (`Config::rate`), a new mapping at real time `real0` when the last one's rate differs, on its
/// line, so world time does not jump. Gives the line, the mapping in force, and what the first tick writes: the
/// mappings this start applies, and the one in force, when either is new or the root's fields do not hold it.
/// The last mapping the world logged (E7b), if any.
fn logged_mapping(world: &Replica) -> Option<Mapping> {
    world.tree().time().iter().rev().find_map(|t| match t {
        TimeEffect::Mapping(m) => Some(*m),
        _ => None,
    })
}

fn timeline(
    world: &Replica,
    rate: Option<(i64, i64)>,
    real0: Micros,
    tick_us: Micros,
) -> R<(Timeline, Mapping, Option<Publish>)> {
    let first = Mapping::new(0, 0, 1, 1).map_err(time)?;
    let start = |m| -> R<Timeline> {
        let ticks = TickRate::new(0, 0, 1_000_000 / tick_us).map_err(time)?;
        Timeline::start(m, ticks, Tempo::per_minute(0, 0, 120).map_err(time)?).map_err(time)
    };
    let Some((num, den)) = rate else {
        return Ok((start(first)?, first, None));
    };
    let tree = world.tree();
    let logged: Vec<Mapping> = tree
        .time()
        .iter()
        .filter_map(|t| match t {
            TimeEffect::Mapping(m) => Some(*m),
            _ => None,
        })
        .collect();
    let mut line = start(logged.first().copied().unwrap_or(first))?;
    for m in logged.iter().skip(1) {
        line.apply(TimeEffect::Mapping(*m), m.world_us)
            .map_err(time)?;
    }
    let mut last = logged.last().copied().unwrap_or(first);
    let mut applied = if logged.is_empty() {
        vec![first]
    } else {
        Vec::new()
    };
    if last.rate() != Mapping::new(0, 0, num, den).map_err(time)?.rate() {
        let m = Mapping::new(last.world_at(real0).map_err(time)?, real0, num, den).map_err(time)?;
        line.apply(TimeEffect::Mapping(m), m.world_us)
            .map_err(time)?;
        applied.push(m);
        last = m;
    }
    let held = tree
        .node(tree.root())
        .and_then(|n| Mapping::from_fields(n.fields()));
    let publish = (!applied.is_empty() || held != Some(last)).then_some((applied, last));
    Ok((line, last, publish))
}

/// #7309: the thread that writes the served activities (`activities.json` at `path`) from the start's `entries`, the
/// creator's definitions and the activity kinds the clock sends; when several wait, only the newest is written.
/// Reading the move library and the entries takes about a tenth of a second, which never runs on the clock thread.
fn served_writer(
    (path, entries): (PathBuf, Entries),
) -> std::sync::mpsc::Sender<(Entries, Vec<replica::activity::ActivityKind>)> {
    let (tx, rx) = std::sync::mpsc::channel::<(Entries, Vec<replica::activity::ActivityKind>)>();
    let spawned = thread::Builder::new()
        .name("served-activities".into())
        .spawn(move || {
            while let Ok(mut next) = rx.recv() {
                while let Ok(newer) = rx.try_recv() {
                    next = newer;
                }
                let (definitions, kinds) = next;
                let all = [entries.as_slice(), definitions.as_slice()].concat();
                let moves = crate::moves::library().unwrap_or_default();
                let served = crate::activity_kinds::served_activities(&all, &kinds, &moves);
                let tmp = path.with_extension("json.tmp");
                if let Err(e) = std::fs::write(&tmp, served.to_json())
                    .and_then(|()| std::fs::rename(&tmp, &path))
                {
                    eprintln!("worldd: the activities were not served again: {e}");
                }
            }
        });
    if let Err(e) = spawned {
        eprintln!("worldd: the activities' writer did not start: {e}");
    }
    tx
}

/// Opens the log in `storage`, replays it onto `world` (the world as built, before any record), and starts the
/// clock, answers and checker threads. The bodies are made where the log last had them, standing or seated, and the
/// ticker resumes after the last tick logged.
///
/// With [`Config::checkpoints`], a restart starts from the newest checkpoint that verifies (K5): its tree and its
/// carry ([`Carry`]: kept answers, the next intent id, the bodies, the tick), with the log opened at the checkpoint's
/// durable place (K4b) and only the records after it replayed ([`World::restart`] says how many).
pub fn start<S: Storage + 'static>(
    mut world: Replica,
    mut rules: Rules,
    storage: S,
    mut cfg: Config,
) -> R<World> {
    let restored = match (&cfg.checkpoints, cfg.restoring.take()) {
        (Some(_), Some(read)) => read,
        (Some((dir, _)), None) if dir.exists() => restore(dir)?,
        _ => None,
    };
    for (name, why) in restored.iter().flat_map(|r| &r.rejected) {
        eprintln!("worldd: checkpoint {name} passed over: {why}");
    }
    let (log, found) = Log::open_at(
        storage,
        cfg.epoch,
        restored.as_ref().and_then(|r| r.root.log),
    )?;
    let mut sequences = Sequences::default();
    let mut receipts = Receipts::default();
    let mut next_intent = 1;
    let mut pending_setdowns = BTreeMap::new();
    // #8311: the acts taken and not answered as the log stands, by key and sequence ([`Reopened`]).
    let mut reopened: BTreeMap<(Vec<u8>, u64), Reopened> = BTreeMap::new();
    let mut answered_ids = BTreeSet::new();
    let mut placed = Placed::new();
    let mut held = HeldFrom::new();
    let mut last = None;
    let mut restart = Restart::default();
    let mut blobs = Blobs::default();
    let mut order_records = Vec::new();
    // B16: the wind-down's records and the Souls' acts replayed, to rebuild it.
    let mut wind_records: Vec<Effect> = Vec::new();
    // S6: when the wind-down began counting the bodies no record names, if a checkpoint carries it, and when each body
    // born in the log after the checkpoint was born (counted from then, not from the first start).
    let mut carried_since: Option<i64> = None;
    // #5378: whose clients were away as the checkpoint carried it, and the log's presence words after it.
    let mut carried_away: Option<Value> = None;
    let mut presence_log: Vec<(u64, Input)> = Vec::new();
    let mut births: BTreeMap<Id, Micros> = BTreeMap::new();
    // A compacted log (#3837) holds no records before its cut: only a checkpoint at or after it can start the world.
    let held_from = found.first;
    if held_from > restored.as_ref().map_or(0, |r| r.root.record) {
        return Err(Refusal {
            name: "log-compacted-past-checkpoint",
            detail: format!(
                "the log is kept from record {held_from}, and no checkpoint that verifies starts there or later"
            ),
        });
    }
    let records: &[Vec<u8>] = match restored {
        Some(r) => {
            let logged = found.first + found.records.len() as u64;
            if logged < r.root.record {
                // Not by K18c's rule (a checkpoint waits for the log's sync), but a log cut short by hand would.
                eprintln!(
                    "worldd: checkpoint at record {} is past the log's end ({logged}): its tree is kept",
                    r.root.record
                );
            }
            // #5983: the carried kinds stand beside the tree, not in the checkpoint: kept from the world it replaces.
            let carried = world.tree().carried_kinds().clone();
            world = Replica::restored(world.header().clone(), r.tree, r.root.version.sequence);
            world.tree_for_seal().set_carried_kinds(carried);
            if let Some(c) = Carry::read(&r.root.seed)? {
                for (actor, last_seq, kept) in c.sequences {
                    sequences.restore(&actor, last_seq, kept);
                }
                next_intent = c.next_intent.max(1);
                for e in c.pending_unread {
                    set_aside(&mut restart, Err(e));
                }
                for r in c.opened {
                    reopened.insert((r.key.clone(), r.sequence), r);
                }
                for context in c.pending_setdowns {
                    let added = add_setdown_answer(
                        &mut pending_setdowns,
                        context,
                        cfg.lineage,
                        next_intent,
                    );
                    set_aside(&mut restart, added);
                }
                placed = c.placed;
                held = c.held;
                if !c.orders.is_empty() {
                    let v = Value::Map(BTreeMap::from([
                        (1, Value::Bytes(world.header().hash().to_bytes())),
                        (2, Value::Array(c.orders)),
                    ]));
                    let bytes = encode(&v).map_err(|e| Refusal {
                        name: "encoding",
                        detail: e.to_string(),
                    })?;
                    order_records = Part::read(&bytes)?.effects;
                }
                last = (c.tick >= 0).then_some(c.tick);
                // S6: the wind-down as it was, before the records after the checkpoint.
                if !c.wind.is_empty() {
                    wind_records = carried_effects(world.header(), c.wind)?;
                }
                carried_since = c.wind_since;
                carried_away = c.away;
            }
            restart.checkpoint = Some(r.root.record);
            blobs = r.blobs;
            found.after(r.root.record)
        }
        None => &found.records,
    };
    restart.read = records.len() as u64;
    let first = found.first + (found.records.len() - records.len()) as u64;
    for (n, record) in (first..).zip(records) {
        // The recorder's input records are what the world was handed, not what it did (K12): passed by, but for the
        // presence words (#5378), which rebuild whose clients are away below.
        if recorder::is_input(record) {
            if let Ok((tick, inputs)) = recorder::read(record) {
                // #5911: an intent the world was handed reserved its id, answered or not: a restart never mints it again.
                for input in &inputs {
                    if let Input::Intent { id, .. } = input
                        && id.scope() == cfg.lineage
                    {
                        next_intent = next_intent.max(id.counter() + 1);
                    }
                }
                presence_log.extend(
                    inputs
                        .into_iter()
                        .filter(|i| matches!(i, Input::Presence { .. }))
                        .map(|i| (tick, i)),
                );
            }
            continue;
        }
        // A record its reader refuses stops the restart, named with its place; the log is kept as written (#3765).
        let part = Part::read(record).map_err(|r| Refusal {
            name: "log-record-unreadable",
            detail: format!(
                "record {n} of the log: {r}; the log is kept as written, nothing is dropped or repaired"
            ),
        })?;
        if !part.effects.is_empty() {
            world.apply(&part)?;
        }
        restart.applied += 1;
        if let Some(value) = part.rest.get(&PENDING_SETDOWNS) {
            for context in read_each_setdown(&mut restart, value) {
                let added =
                    add_setdown_answer(&mut pending_setdowns, context, cfg.lineage, next_intent);
                set_aside(&mut restart, added);
            }
        }
        if let Some(value) = part.rest.get(&OPENED) {
            for r in read_each_opened(&mut restart, value) {
                reopened.insert((r.key.clone(), r.sequence), r);
            }
        }
        receipts.index(&part.effects);
        remember_orders(&mut order_records, &part.effects);
        wind_records.extend(
            part.effects
                .iter()
                .filter(|e| {
                    matches!(e.envelope.actor, Actor::Soul(_))
                        || skills::wind_down::read(e).is_some()
                })
                .cloned(),
        );
        for e in &part.effects {
            if let Body::Changes(cs) = &e.body {
                for c in cs {
                    if let Change::Create { node, kind, .. } = &c.change
                        && replica::world_model::plain(kind.as_str()) == "souls:body"
                    {
                        births.insert(*node, e.envelope.at);
                    }
                }
            }
        }
        read_back(&part, &mut placed, &mut held, &mut last);
        // Nodes an edit placed took their ids on the intents' counter (G1b): never give one out again.
        for e in &part.effects {
            if let Body::Changes(cs) = &e.body {
                for c in cs {
                    if let Change::Create { node, .. } | Change::Link { link: node, .. } = c.change
                        && node.scope() == cfg.lineage
                    {
                        next_intent = next_intent.max(node.counter() + 1);
                    }
                }
            }
        }
        // An order the world made (0.135 G2: a follow's) took its intent id on the same counter, and its records
        // carry it in field 1 only: never give one out again.
        for ev in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
            let n = ev.name.as_str();
            if (n == sim::host::restart::ORDER || n == sim::host::restart::ORDER_ENDED)
                && let Some(id) = ev
                    .fields
                    .get(&1)
                    .and_then(|v| replica::effects::read_id(v).ok())
                && id.scope() == cfg.lineage
            {
                next_intent = next_intent.max(id.counter() + 1);
            }
        }
        let Some(Value::Array(rows)) = part.rest.get(&ANSWERED) else {
            continue;
        };
        for row in rows {
            let Value::Map(m) = row else { continue };
            let retired = retire_setdown_answer(&mut pending_setdowns, m);
            set_aside(&mut restart, retired);
            if let (Some(Value::Bytes(key)), Some(Value::Uint(seq))) = (m.get(&1), m.get(&2)) {
                reopened.remove(&(key.clone(), *seq));
            }
            if let Some(id) = m.get(&3).and_then(|v| replica::effects::read_id(v).ok()) {
                answered_ids.insert(id);
            }
            if let (Some(Value::Bytes(key)), Some(Value::Uint(seq)), Some(Value::Bytes(frame))) =
                (m.get(&1), m.get(&2), m.get(&4))
            {
                sequences.answered(key, *seq, frame.clone());
            }
            if let Some(id) = m.get(&3).and_then(|v| replica::effects::read_id(v).ok()) {
                if id.scope() == cfg.lineage {
                    next_intent = next_intent.max(id.counter() + 1);
                }
                receipts.ended(id);
            }
        }
    }
    // souls#7956: timers a checkpoint carried on nodes since gone (a restart once left their index empty, so a later
    // remove left them behind) are cleared once, named, as the world starts; the audit then finds none.
    let orphans = world.clear_orphan_timers();
    for (timer, node) in &orphans {
        eprintln!(
            "worldd: timer-orphan-cleared: timer {} on {}, a node not in the zone, cleared as the world starts",
            replica::world_model::show(*timer),
            replica::world_model::show(*node)
        );
    }
    // One already answered keeps its saved answer: it is set aside, never answered twice.
    pending_setdowns.retain(|_, p| {
        let kept = matches!(sequences.seen(&p.key, p.sequence), Seen::Kept(_));
        if kept {
            set_aside(
                &mut restart,
                Err(setdown_answer_error(
                    "a pending identity already has a saved terminal answer",
                )),
            );
        }
        !kept
    });
    // A leave kept waiting for its safe moment (the fifth order) keeps its request open across the restart: its answer
    // is the one its acceptance wrote (`engine::steps::F_PARKED_LEAVES`), checked against its leave. One already
    // answered, or a second claim on the same identity, is set aside by name.
    let mut resumed_open = BTreeMap::new();
    let mut resumed_in_flight = BTreeMap::new();
    let mut resumed_deadlines = Deadlines::default();
    let mut stale_leaves = Vec::new();
    for pending in engine::steps::pending_member_leave_answers(world.tree()) {
        let request = pending.request;
        let sequence = request.sequence;
        // Answered already (its answer kept, or replayed since the checkpoint): its row is cleared at the first tick.
        if matches!(sequences.seen(&pending.key, sequence), Seen::Kept(_))
            || answered_ids.contains(&pending.intent)
        {
            eprintln!(
                "worldd: member.leave-answer-context: a kept leave's request is already answered"
            );
            stale_leaves.push(pending.intent);
            continue;
        }
        if resumed_open.contains_key(&pending.intent)
            || resumed_in_flight.contains_key(&(pending.key.clone(), sequence))
        {
            eprintln!(
                "worldd: member.leave-answer-context: a kept leave's request is claimed twice"
            );
            continue;
        }
        let mut intent = request.to_value();
        keep_arg_names(&mut intent);
        resumed_deadlines.open(pending.body, pending.intent, request.expiry);
        resumed_in_flight.insert((pending.key.clone(), sequence), pending.intent);
        resumed_open.insert(
            pending.intent,
            Open {
                actor: request.actor,
                key: pending.key,
                sequence,
                body: pending.body,
                expiry: request.expiry,
                intent,
                waiters: Vec::new(),
                stamps: Stamps::default(),
                check: false,
            },
        );
    }
    // #8311: one answered already, or whose request a kept leave or a set-down holds open, is not taken again.
    reopened.retain(|(key, sequence), r| {
        !matches!(sequences.seen(key, *sequence), Seen::Kept(_) | Seen::Stale)
            && !resumed_in_flight.contains_key(&(key.clone(), *sequence))
            && !pending_setdowns.contains_key(&r.id)
            && r.id.scope() == cfg.lineage
    });
    // Active starts are carried by the checkpoint; later starts/ends have just replayed above.
    let order_parts = if order_records.is_empty() {
        Vec::new()
    } else {
        let value = Value::Map(BTreeMap::from([
            (1, Value::Bytes(world.header().hash().to_bytes())),
            (
                2,
                Value::Array(order_records.iter().map(Effect::to_value).collect()),
            ),
        ]));
        vec![Part::read(&encode(&value).map_err(|e| Refusal {
            name: "encoding",
            detail: e.to_string(),
        })?)?]
    };
    let zone = world.header().zone;
    let records = found.first + found.records.len() as u64;
    // Restored trees retain sealed hashes: their unchanged records will not be emitted by the next seal.
    // Keep the validated blobs for sync before the checkpoint writer takes ownership of them.
    let mut kept = Records::default();
    kept.extend(blobs.records());
    let mut checkpoints = match &cfg.checkpoints {
        Some((dir, every)) => Some(Checkpoints::open(dir, *every, blobs)?),
        None => None,
    };
    let mut cfg = cfg;
    let tick_us = i64::try_from(cfg.tick.as_micros()).unwrap_or(50_000).max(1);
    if 1_000_000 % tick_us != 0 {
        return Err(Refusal {
            name: "tick-rate",
            detail: format!("a tick of {tick_us} µs is not a whole number of ticks a second"),
        });
    }
    let shared = Arc::new(Mutex::new(0));
    // The machine's clock as the world reads it: the threads beside the clock thread read it as [`World::real`].
    let mut real = Real::start();
    let mut pace: Box<dyn Pace + Send> = match (cfg.lockstep, cfg.clock.take()) {
        (true, _) => Box::new(Stepped(Arc::clone(&shared))),
        (false, Some(c)) => c,
        (false, None) => Box::new(real),
    };
    let mut real0 = pace.now();
    // O10 (#2806): a restart whose machine clock went back while it was down (a step) finds its last logged tick in
    // the clock's future, and once waited, ticking nothing, until the clock came round to it: a frozen world. It is
    // `clock.stepped`: its clock is carried ahead of the machine's by the step, so world time goes on from the last
    // tick logged, never back and never waiting, and the step is said by name and in `health.json`. The step is
    // measured on the logged time line, before a new rate's mapping is made at the start's real time.
    if let (Some(n), false) = (last, cfg.lockstep) {
        let logged_rate = cfg.rate.and_then(|_| {
            let rate = logged_mapping(&world)?.rate();
            Some((i64::from(rate.num()), i64::from(rate.den())))
        });
        let (line, mapping, _) = timeline(&world, logged_rate.or(cfg.rate), real0, tick_us)?;
        let logged = line.tick_start(n).map_err(time)?;
        let on = Line::new(mapping.real_us, mapping.world_us, mapping.rate());
        let behind = on.x_of(logged).map_err(time)? - real0;
        if behind > 0 {
            let ahead = behind;
            pace = Box::new(Ahead { pace, by: ahead });
            real = real.ahead(ahead);
            real0 = pace.now();
            measures::CLOCK_AHEAD_MS.store(ahead / 1000, std::sync::atomic::Ordering::Relaxed);
            eprintln!(
                "worldd: clock.stepped: the machine's clock is {} ms behind the last logged tick; world time goes on \
                 from it, {} ms ahead of the machine's clock",
                ahead / 1000,
                ahead / 1000
            );
        }
    }
    // World time starts as real time, µs from the Unix epoch (rate one); tick n starts at n ticks from it. The logged
    // mappings follow, and the configured rate's (E7b).
    let (line, mapping, publish) = timeline(&world, cfg.rate, real0, tick_us)?;
    // #5378: whose clients are away, rebuilt as the checkpoint carried it and each presence word logged after it, at
    // its tick: a restart frees each Soul on the same time as the run before it would have.
    let mut away_state = crate::away::Away::after(cfg.gone_after);
    if let Some(a) = &carried_away
        && away_state.carried(a).is_none()
    {
        eprintln!("worldd: the checkpoint's away state does not read; nobody's presence is known");
    }
    for (tick, i) in &presence_log {
        let at = line
            .tick_start(i64::try_from(*tick).unwrap_or(i64::MAX))
            .map_err(time)?;
        away_state.apply(i, at);
    }
    if cfg.rate.is_some() {
        eprintln!(
            "worldd: clock world {} real {} rate {}/{}",
            mapping.world_us,
            mapping.real_us,
            mapping.rate().num(),
            mapping.rate().den()
        );
    }
    // A first start begins at the tick due now, not at the epoch's. The start's checkpoint carries the tick logged.
    let logged_last = last;
    let last = match (last, cfg.lockstep) {
        (Some(n), _) => Some(n),
        (None, true) => None,
        (None, false) => Some(
            line.tick_of(line.world_at(real0).map_err(time)?)
                .map_err(time)?
                - 1,
        ),
    };
    // Body time is the next world tick start, not the real-time deadline returned by Ticker::due.
    let body_start = line.tick_start(last.map_or(0, |n| n + 1)).map_err(time)?;
    // S6: when the wind-down counts a body no record names from: the first start's, carried by each start's checkpoint
    // (K20 below; a running checkpoint carries every body's own state instead).
    let wind_since = carried_since.unwrap_or(body_start);
    // K20 (#3395): a tree holding changes no checkpoint has (a first start from the log, or the log after the newest
    // checkpoint) is sealed and checkpointed here, before the clock and its watchdog start: hashing the whole tree is
    // never a tick's work, and from here each tick's state hash and each checkpoint hash only what changed.
    if let Some(c) = checkpoints.as_mut()
        && !world.tree().sealed()
    {
        let at = log.durable_mark().at();
        if at.record >= records {
            let mut carry = Carry::of(
                &sequences,
                next_intent,
                placed.clone(),
                logged_last.unwrap_or(-1),
                &order_records,
                &births
                    .iter()
                    .map(|(&b, &at)| skills::wind_down::WindDown::born(b, wind_since.max(at)))
                    .chain(wind_carry(&wind_records))
                    .collect::<Vec<_>>(),
            );
            carry.wind_since = Some(wind_since);
            carry.away = Some(away_state.to_value());
            carry.pending_setdowns = pending_setdowns.values().cloned().collect();
            carry.opened = reopened.values().cloned().collect();
            carry.held = held.clone();
            let version = Version {
                lineage: cfg.lineage,
                zone,
                epoch: cfg.epoch,
                sequence: world.version(),
            };
            let minter = Minter::at(cfg.lineage, next_intent);
            let sealed = world.seal()?;
            kept.keep(&sealed);
            c.take_sealed(
                sealed,
                version,
                records,
                Some((at, &minter)),
                &carry.to_bytes(),
            )?;
        }
    }
    let make = cfg.bodies.take();
    let make_built = cfg.built_bodies.take();
    let recorded_builds = placed
        .keys()
        .filter_map(|&body| world.tree().handle(body).map(|_| body))
        .map(|body| {
            let node = world
                .tree()
                .node(world.tree().handle(body).expect("existing body"));
            // The preset its hash names, else its look's height (#7427), else the default body.
            let build = skills::wear::built(
                cfg.wear.as_ref().map(|w| &w.catalogue),
                node.as_ref().map_or(&BTreeMap::new(), |n| n.fields()),
            )
            .map_err(|name| Refusal {
                name,
                detail: "recorded body catalogue".into(),
            })?;
            Ok((body, build))
        })
        .collect::<R<BTreeMap<_, _>>>()?;
    // A world whose bodies are not class-aware takes recorded heights (a look's, #7427), never another class or hover.
    let default = skills::wear::DEFAULT;
    if make_built.is_none()
        && recorded_builds
            .values()
            .any(|build| (build.size, build.hover_mm) != (default.size, default.hover_mm))
    {
        return Err(Refusal {
            name: "body-class-unprepared",
            detail: "recorded builds require the class-aware bodies caller".into(),
        });
    }
    let tick = cfg.tick;
    let planner_wait = cfg.planner_wait;
    let late_at: BTreeMap<i64, Micros> = std::mem::take(&mut cfg.late)
        .into_iter()
        .map(|(tick, due)| {
            (
                i64::try_from(tick).unwrap_or(i64::MAX),
                i64::try_from(due).unwrap_or(i64::MAX),
            )
        })
        .collect();
    let planned_at: BTreeMap<Micros, u64> = std::mem::take(&mut cfg.planned)
        .into_iter()
        .map(|(at, n)| (i64::try_from(at).unwrap_or(i64::MAX), n))
        .collect();
    let beats = line.clone();
    let part_beats = line.clone();
    let mut ticker = Ticker::new(line, mapping, last, real0).map_err(time)?;
    let beat = Arc::new(Heartbeat::loading(real0));
    let tier = match cfg.views {
        true => Some(Arc::new(Tier::start(
            world.header().clone(),
            world.tree().to_state(),
            Redactions::new([]),
            log.durable_mark(),
        )?)),
        false => None,
    };
    let loose = Ends::start(
        world.tree(),
        crate::loose::lives(&rules.kinds),
        zone,
        world.version(),
    )?;
    let publisher = Arc::new(Publisher::new(&world));
    let timed = Arc::new(sim::timed::defaults_of(&rules.kinds));
    let (header, engine_header) = (world.header().clone(), world.header().clone());
    // The world holds its kind library once (M13, #5512): a form's `create` pinned here as the header pins it, as the
    // forms make things (#3703; no other reader of the entries reads it), and every holder keeps the one parsed copy.
    rules.kinds = Arc::new(acts::pin_made(
        Arc::unwrap_or_clone(rules.kinds),
        &header.kinds,
    ));
    let (kinds, library) = (Arc::clone(&rules.kinds), acts::library()?);
    let mut role_parts = crate::parts::Parts::read(&rules.kinds);
    // #7911: the timed places and role exits of the world's entries, and of the roles a creator defined.
    let mut entry_ends = crate::entry_ends::Ends::read(&rules.kinds);
    entry_ends.extend(&replica::rules::json::Value::Obj(
        crate::activity_kinds::definitions(world.tree()),
    ));
    // #7320: the activity kinds the world's definitions make at the start, every revision's: one an undo takes away
    // is withdrawn.
    let defined_kinds: BTreeSet<Name> =
        crate::activity_kinds::of_definitions(&crate::activity_kinds::revisions(world.tree()))
            .into_iter()
            .map(|a| a.name)
            .collect();
    // #7309: and the parts of the roles a creator defined, as a start's entries' (the clock adds later ones).
    role_parts.extend(crate::parts::Parts::read(
        &replica::rules::json::Value::Obj(crate::activity_kinds::definitions(world.tree())),
    ));
    let boot = Arc::clone(&rules.kinds);
    let catalog = engine::Physical::current(&boot, world.tree());
    if let Some((r, _)) = cfg.engine.as_mut() {
        catalog.install(world.tree(), r)?;
    }
    let (engine_entries, structure) = (catalog.entries, catalog.structure);
    // The ids the forms and the engine mint (links, transfers, things made): a scope of their own for each start,
    // from the zone and the version the world starts at, so ids minted before a restart are never minted again.
    let scope = |purpose: &str| {
        let h = replica::ids::sha256(
            format!(
                "souls/worldd/{purpose}/{}/{}",
                replica::world_model::show(world.header().zone),
                world.version()
            )
            .as_bytes(),
        );
        let mut s = [0u8; 16];
        s.copy_from_slice(&h[..16]);
        Scope(s)
    };
    let (forms_scope, engine_scope) = (scope("forms"), scope("engine"));
    // The nodes of the kinds this start defines (#4954, [`Clock::put_kinds`]).
    let kinds_scope = scope("kinds");
    let life = cfg.join.take().map(|j| {
        let entry = j.entry.0;
        Lives {
            life: Life::new(scope("life"), j.per_tick),
            ring: birth_ring(entry, j.entry),
            entry,
            at: j.entry,
            family: j.family,
            kind: j.kind,
            mint: Minter::new(scope("leave")),
            unborn: Vec::new(),
        }
    });
    let birth_builds = cfg
        .wear
        .as_ref()
        .map(|w| {
            w.born
                .iter()
                .map(|(&soul, hash)| {
                    w.catalogue
                        .get(hash)
                        .map(|p| (soul, p.build))
                        .ok_or_else(|| Refusal {
                            name: "body-unknown",
                            detail: "unknown recorded birth body".into(),
                        })
                })
                // A Soul born in a look on the default body is born at its look's height (#7427).
                .chain(
                    w.looks
                        .iter()
                        .filter(|(soul, _)| !w.born.contains_key(soul))
                        .map(|(&soul, look)| Ok((soul, skills::wear::look_build(look)))),
                )
                .collect::<R<BTreeMap<_, _>>>()
        })
        .transpose()?
        .unwrap_or_default();
    let engine_parts = cfg.engine.take();
    // The initial Town was cut from this same pure geometry projection. Resolve and validate its canonical
    // facts before starting the clock; it records them before admitting any restored body or first intent.
    let startup_solids = match &engine_parts {
        Some((engine_rules, engine_kinds)) => {
            let engine = Engine::new(
                engine_header.clone(),
                engine_rules.clone(),
                engine_kinds.clone(),
                engine_scope,
            )
            .with_loads(&engine_entries);
            let mut effects = engine.starting_geometry(world.tree(), body_start)?;
            for (k, effect) in effects.iter_mut().enumerate() {
                effect.envelope.sequence = world.version() + k as u64;
            }
            if !effects.is_empty() {
                world
                    .tree()
                    .frozen()
                    .apply(world.header(), &part_of(world.header(), &effects)?)?;
            }
            effects
        }
        None => Vec::new(),
    };
    // #7136: the loads, grips and raises the entries state, read once. One that does not read never stops the world:
    // it is said here by name, and its kind's carries are refused by that name.
    let stated = engine_parts
        .as_ref()
        .map(|_| crate::engine::Stated::for_tree(&engine_entries, world.tree()));
    for why in stated.iter().flat_map(|s| s.unread().values()) {
        eprintln!("worldd: {}: {}", why.name, why.detail);
    }
    let (events, rx) = channel();
    // The edit checker's thread checks edits (with a creator), wear, and set-downs (with the engine's rules, #3604).
    let editing = cfg.edits.is_some();
    let set_downs = engine_parts
        .as_ref()
        .map(|(r, _)| (r.clone(), Minter::new(scope("setdown"))));
    let walkers = (editing || cfg.wear.is_some() || set_downs.is_some())
        .then(|| Arc::new(buildsafe::Moving::default()));
    let creator = cfg.creator.take();
    let edits_of = EditsOf {
        named: cfg.edits.as_ref().map(|w| w.creator),
        record: creator.clone(),
    };
    // #7688: the served place classes go to the edit checker, which judges them again after each edit.
    let place_classes = cfg.place_classes.take().filter(|_| walkers.is_some());
    let judges_places = place_classes.is_some();
    let building_ids = buildsafe::ids_most(&rules.kinds);
    let edits = walkers
        .clone()
        .map(|m| {
            edit_checker(
                cfg.edits.take(),
                set_downs,
                creator,
                Arc::clone(&publisher),
                Arc::clone(&m),
                events.clone(),
                Arc::clone(&rules.kinds),
                // Lockstep waits for the bodies with no deadline (S10c); a free-running clock at most FRESH_WAIT.
                (!cfg.lockstep).then_some(FRESH_WAIT),
                // A world with births judges a creator's arrival place, from the town's entry (#5006).
                life.as_ref().map(|_| cfg.main_entry),
                place_classes,
                #[cfg(any(test, debug_assertions))]
                cfg.part_checked.take(),
                #[cfg(any(test, debug_assertions))]
                cfg.places_judged.take(),
            )
            .map(|tx| EditQueue {
                tx,
                parts: building_ids,
                walkers: m,
                offered: std::cell::Cell::new(0),
                // Only a world with bodies builds snapshots: in one without, a job never waits (`offered` stays 0).
                running: (cfg.lockstep && (make.is_some() || make_built.is_some()))
                    .then(|| std::cell::Cell::new(0)),
                waiting: std::cell::Cell::new(0),
            })
        })
        .transpose()?;
    // The engine's lifts have their ways searched here, off the clock (0.135 R2).
    let ways = match engine_parts {
        Some(_) => Some(way_searcher(events.clone()).map_err(io)?),
        None => None,
    };
    let (acts, checked) = checkers::start(cfg.checkers, Arc::clone(&publisher), Arc::new(rules));
    let fwd = events.clone();
    thread::Builder::new()
        .name("checked".into())
        .spawn(move || {
            for (a, c) in checked {
                if fwd.send(Event::Checked(Box::new((a, c)))).is_err() {
                    break;
                }
            }
        })
        .map_err(io)?;
    let (audit_out, audit_in) = sync_channel(cfg.audit_lines);
    AUDIT.limit(cfg.audit_lines);
    thread::Builder::new()
        .name("audit".into())
        .spawn(move || print_audit(audit_in))
        .map_err(io)?;
    let measures = cfg.measures.then(|| Arc::new(Measures::default()));
    if let (Some(m), Some(c)) = (&measures, &checkpoints) {
        let _ = m.checkpoints.set(c.progress());
    }
    if let (Some(m), Some(path)) = (&measures, cfg.health.take()) {
        measures::write_health(Arc::clone(m), path, measures::EVERY);
    }
    let text = match cfg.text.take() {
        Some(t) => t,
        None => Arc::new(crate::words::in_memory(cfg.lineage)?),
    };
    let follow = cfg.follow.take().map(|f| f(log.durable_mark()));
    let durable = log.durable_mark();
    let world_durable = log.durable_mark();
    let synced = cfg.synced.take();
    // #6893: the end of the clock's newest tick, raised after its records are sent to the answers thread.
    let ticked = Arc::new(std::sync::atomic::AtomicI64::new(Micros::MIN));
    let progress = cfg.synced_to.take().map(|to| (Arc::clone(&ticked), to));
    let served = cfg.served.take();
    // Seal any remaining changes before the clock runs. The sync thread (C16) starts from the sealed world and
    // one complete cache: restored records, the pre-clock checkpoint's records, and this seal's incremental records.
    let first = world.seal()?;
    kept.keep(&first);
    let closed = cfg.closed.clone();
    let syncs = syncs::start(
        world.frozen(),
        kept,
        (cfg.lineage, zone, cfg.epoch),
        Arc::clone(&cfg.public_names),
        Arc::clone(&cfg.library_words),
        Arc::clone(&text),
        std::mem::take(&mut cfg.closed),
        cfg.seal_clock.take(),
    )
    .map_err(io)?;
    let fresh = if cfg.checkpoints.is_some() {
        first.nodes
    } else {
        Vec::new()
    };
    let (answers, ticks) = channel();
    let answer_tier = tier.clone();
    let answer_measures = measures.clone();
    let answer_syncs = syncs.clone();
    let answer_text = Arc::clone(&text);
    let halted = cfg.halted.take();
    let batch_bytes = cfg.batch_bytes;
    let answer_lockstep = cfg.lockstep;
    let answering = thread::Builder::new()
        .name("answers".into())
        .spawn(move || {
            answer_loop(
                log,
                ticks,
                batch_bytes,
                answer_tier,
                answer_measures,
                synced,
                progress,
                served,
                follow,
                answer_syncs,
                answer_text,
                halted,
                answer_lockstep,
            )
        })
        .map_err(io)?;
    let sky = Heavens::of(&world, cfg.sky.take(), !cfg.sky_stand_in);
    let define = Some((std::mem::take(&mut cfg.define), Minter::new(kinds_scope)));
    let served_activities = cfg.served_activities.take().map(served_writer);
    let clock_measures = measures.clone();
    // Built on the clock thread: skills (in the bodies) stay on the thread that steps them.
    let hatches = std::mem::take(&mut cfg.hatches);
    // #7353: the checker's thread judges a load's landing off the clock before it goes down.
    let judges = edits.is_some();
    let defined_seen = definition_basis(world.tree());
    let build = move || Clock {
        #[cfg(any(test, debug_assertions))]
        form_committed: cfg.form_committed.take(),
        replica: world,
        boot,
        structure,
        timed,
        publisher,
        acts,
        answers,
        sequences,
        receipts,
        deadlines: resumed_deadlines,
        open: resumed_open,
        in_flight: resumed_in_flight,
        next_intent,
        check_next: CHECK_IDS,
        checking: false,
        lineage: cfg.lineage,
        zone,
        epoch: cfg.epoch,
        deadline: cfg.deadline,
        arrivals: cfg.arrivals,
        roots: cfg.roots,
        unsealed: false,
        place_classes: judges_places,
        fresh,
        checked: Vec::new(),
        replies: Vec::new(),
        progress: Vec::new(),
        rows: Vec::new(),
        effects: Vec::new(),
        parts: Vec::new(),
        places_followed: 0,
        carried_read: false,
        places_edited: BTreeSet::new(),
        bodies: None,
        moving: Vec::new(),
        walks: BTreeMap::new(),
        follows: BTreeMap::new(),
        carry_follows: BTreeMap::new(),
        follow_walks: crate::follow_walks::Walks::default(),
        headings: BTreeMap::new(),
        besides_checked: false,
        overdue: BTreeSet::new(),
        away_next: None,
        passage_next: None,
        words_next: None,
        held_next: None,
        edits,
        editing,
        set_down: Vec::new(),
        made: Vec::new(),
        held: BTreeMap::new(),
        held_back: Vec::new(),
        seated: Vec::new(),
        together: BTreeMap::new(),
        alone: BTreeSet::new(),
        ways,
        ways_back: Vec::new(),
        ways_out: 0,
        ways_gone: false,
        edited: Vec::new(),
        history: sim::edit::undo::History::default(),
        closed,
        creator: edits_of,
        steps: BTreeMap::new(),
        undone: Vec::new(),
        walkers,
        forms: {
            let mut acts = Acts::pinned(kinds, library, header, forms_scope);
            acts.defer_solids = judges;
            acts.stocks(Arc::clone(&cfg.stocks));
            acts.no_reach(Arc::clone(&cfg.no_reach));
            // Checked at boot by `serve` (`Acts::hatches` refuses a module by name); a refused one is not loaded.
            let _ = acts.hatches(&hatches);
            acts
        },
        forming: Vec::new(),
        by_kind: BTreeMap::new(),
        chosen: BTreeMap::new(),
        listed: BTreeMap::new(),
        taken: BTreeMap::new(),
        engine: engine_parts
            .zip(stated)
            // 0.135 C2: a load is carried as its kind's entry states.
            .map(|((rules, kinds), stated)| {
                Engine::new(engine_header, rules, kinds, engine_scope)
                    .with_beats(beats)
                    .with_stated(&engine_entries, stated)
                    // 0.135 A2: crews seat parts by the joined-part rule of the world's entries.
                    .with_structure(&engine_entries)
                    .with_judges(judges)
            }),
        engine_acts: Vec::new(),
        engine_done: Vec::new(),
        ended_leaves: stale_leaves,
        interrupted_setdowns: pending_setdowns.values().cloned().collect(),
        pending_setdowns,
        new_setdown_answers: Vec::new(),
        opened: BTreeMap::new(),
        new_opened: Vec::new(),
        reopened,
        reopening: None,
        order_records,
        pose_rows: PoseRows::new(),
        pending: Vec::new(),
        scheduled: BTreeMap::new(),
        inputs: Vec::new(),
        outstanding: 0,
        edits_out: 0,
        newest_due: None,
        late_at,
        late_said: false,
        auditor: Auditor::new(),
        tally: Tally::default(),
        audit: cfg.audit,
        audit_out,
        faults: 0,
        checkpoints,
        records,
        since: 0,
        durable,
        unsynced: None,
        tick: last.unwrap_or(-1),
        measures: clock_measures,
        sky,
        define,
        served_activities,
        served_from: String::new(),
        defined_seen,
        serve_again: None,
        defined_kinds,
        family_put: false,
        point_put: false,
        tick_us,
        text,
        put_off: BTreeMap::new(),
        clock: publish,
        life,
        wear: cfg.wear.take(),
        birth_builds,
        worn: Vec::new(),
        directory: None,
        told: BTreeSet::new(),
        paired_looks: BTreeMap::new(),
        states_to: Vec::new(),
        states: BTreeMap::new(),
        loose,
        unlinked: Vec::new(),
        away: away_state,
        presence: Vec::new(),
        scheduled_inputs: BTreeMap::new(),
        role_parts: (role_parts, part_beats, crate::parts::Kept::default()),
        entry_ends: (entry_ends, crate::entry_ends::Kept::default()),
    };
    let lockstep = cfg.lockstep;
    let thread_beat = Arc::clone(&beat);
    let quiet = Arc::new(Quiet::default());
    let thread_quiet = Arc::clone(&quiet);
    let thread_ticked = Arc::clone(&ticked);
    let clock_syncs = syncs.clone();
    let clock = thread::Builder::new()
        .name("clock".into())
        .spawn(move || {
            mark_clock_thread();
            // A tick's parts fit its one log record: a write over the room left is refused `part.too-large` before
            // it reaches the live world (`sim::commit`), so the log never meets a record it refuses.
            sim::commit::open_room(sim::commit::TICK_PARTS_MOST);
            let beat = thread_beat;
            let mut c = build();
            // The exact unchanged pre-state was checked before spawn, so this cannot be refused. If it were, no body
            // is admitted against a projected map whose facts were not recorded: the clock ends by name, and in a
            // served world its watchdog ends the process (`tick-stalled`) for its supervisor to restart (#7101).
            if !startup_solids.is_empty()
                && let Err(reason) = c.try_own(startup_solids)
            {
                panic!("worldd: start-up geometry was not written: {reason:?}");
            }
            // The checkers' copy takes it now, not at the end of the first tick: a lockstep tick waits for that copy to
            // reach the live version before it runs. The parts stay in the first tick's, for the log and the view
            // tier's copies; the publisher skips a part its copy already stands past.
            if !c.parts.is_empty() {
                c.publisher.publish(c.parts.clone());
            }
            // With joins (C3), a body the log placed is stood again only while its node is in the tree: a retired
            // body's last row outlives it.
            let mut placed = placed;
            if c.life.is_some() {
                let tree = c.replica.tree();
                placed.retain(|id, _| tree.handle(*id).is_some());
            }
            let made = match (make_built, make) {
                (Some(make), _) => Some(make(&placed, &recorded_builds)),
                // The plain maker adds every body at the default build; each recorded height is admitted after.
                (None, Some(make)) => Some(make(&placed).and_then(|mut b| {
                    for (&body, &build) in &recorded_builds {
                        if b.runner
                            .controller
                            .build(body)
                            .is_some_and(|had| had != build)
                        {
                            b.admit_height(body, build)?;
                        }
                    }
                    Ok(b)
                })),
                _ => None,
            };
            if let Some(made) = made {
                match made {
                    Ok(mut b) => {
                        let at = body_start;
                        b.begin(at);
                        // A free-running clock waits at most a tenth of a tick for each planner batch (K18b); a
                        // replay takes the batches where the recorder says the live run took them.
                        if !lockstep {
                            b.wait = Some(planner_wait.unwrap_or(tick / 10));
                        }
                        // Kept with any the bodies were made with (a test's late planner, W11 #4087); the log's win.
                        b.schedule.extend(planned_at);
                        // Those the log last had in a seat sit in it again, the seat held (K18c).
                        for (body, why) in b.seat_placed(&placed, &held, at) {
                            eprintln!(
                                "worldd: {} stands, not seated again: {why}",
                                replica::world_model::show(body)
                            );
                        }
                        if let Err(r) = crate::orders::resume(&mut b, &order_parts, at) {
                            eprintln!("worldd: standing orders were not restored: {r}");
                        }
                        // N2: a form's run open at the kill is ended `restart` in the first tick (`Acts::recover`).
                        c.forms.recover(&wind_records, at);
                        b.wind_resume(
                            &wind_records,
                            |s| c.life.as_ref().and_then(|l| l.life.body_of(s)),
                            &placed,
                            at,
                            wind_since,
                            &births,
                        );
                        if let Some(w) = &c.walkers {
                            w.offer_map(&b, c.replica.version(), 0);
                        }
                        c.bodies = Some(b);
                        // The activities the log holds, so their members speak in them and leave them again (E26).
                        if let (Some(e), Some(b)) = (c.engine.as_mut(), c.bodies.as_mut())
                            && let Err(r) =
                                e.restore(c.replica.tree(), &mut b.runner.controller, &mut b.slots)
                        {
                            eprintln!("worldd: the activities were not restored: {r}");
                        }
                    }
                    Err(e) => eprintln!("worldd: the bodies did not start, moves are refused: {e}"),
                }
            }
            // The state this start resumes from, bodies included: after a kill it equals the last logged tick's (C1).
            let state = c.state();
            eprintln!(
                "worldd: started at tick {} state {}",
                c.tick,
                replica::encode::to_hex(&state)
            );
            // Takes one event; false once the world is to stop.
            let take = |c: &mut Clock, e: Event| -> Option<Sender<Ran>> {
                match e {
                    Event::Arrival {
                        bytes,
                        reply,
                        mut stamps,
                        key,
                    } => {
                        // Taken off the queue by the clock thread (O4's `world.in` ends here); its act starts at the
                        // next tick.
                        if let Some(m) = &c.measures {
                            m.taken(key, &mut stamps);
                        }
                        // A sync request (R5b) sent past the door is handed to the sync thread (C16); it is not an
                        // intent and never reaches the recorder.
                        if let Some(ask) = syncs::ask_of(&bytes) {
                            let _ = clock_syncs.send(ToSync::Ask(ask, reply));
                        } else {
                            c.pending.push((bytes, reply, stamps))
                        }
                    }
                    Event::ArrivalAt { tick, bytes, reply } => {
                        c.scheduled.entry(tick).or_default().push((bytes, reply))
                    }
                    Event::Checked(k) => {
                        let (act, checks) = *k;
                        c.checks_back(act, checks);
                    }
                    Event::Edited(k) => {
                        c.edit_job_back();
                        if let Some(q) = &c.edits {
                            q.back();
                        }
                        c.edited.push(*k);
                    }
                    Event::Worn(k) => {
                        c.edit_job_back();
                        c.worn.push(*k);
                    }
                    Event::SetDown(k) => {
                        c.edit_job_back();
                        c.set_down.push(*k);
                    }
                    Event::Held(k) => {
                        c.edit_job_back();
                        c.held_back.push(*k);
                    }
                    Event::Made(k) => {
                        c.edit_job_back();
                        c.made.push(*k);
                    }
                    Event::Part(k) => {
                        c.edit_job_back();
                        c.seated.push(*k);
                    }
                    // The way thread ended: the ways it had are never coming back, so lockstep waits no longer.
                    Event::WaysGone => {
                        c.outstanding = c.outstanding.saturating_sub(c.ways_out);
                        c.ways_out = 0;
                        c.ways = None;
                        c.ways_gone = true;
                    }
                    Event::Way(k) => {
                        c.ways_out = c.ways_out.saturating_sub(1);
                        c.outstanding = c.outstanding.saturating_sub(1);
                        c.ways_back.push(*k);
                    }
                    Event::Undone(k) => {
                        c.edit_job_back();
                        c.undone.push(*k);
                    }
                    Event::PlacesNoneTake(changed) => {
                        c.edit_job_back();
                        if !changed.is_empty() {
                            c.forms.places_again(c.replica.tree(), &changed);
                        }
                    }
                    // The edit checker's thread ended: what it had is never coming back, so lockstep waits no longer.
                    Event::EditsGone => {
                        c.faults += 1;
                        if let Some(q) = &c.edits {
                            q.gone();
                        }
                        eprintln!(
                            "worldd: the edit checker's thread ended with {} jobs",
                            c.edits_out
                        );
                        c.outstanding = c.outstanding.saturating_sub(c.edits_out);
                        c.edits_out = 0;
                    }
                    Event::PlaceClassesFailed(why) => {
                        c.faults += 1;
                        eprintln!("worldd: {}: {why}", crate::place_classes::FAULT);
                    }
                    Event::Directory(d) => {
                        let (d, reply) = *d;
                        c.told.extend(d.souls());
                        // #7561: the look a newly paired Soul's body is born wearing, when it is not born yet
                        c.paired_looks = d.looks.clone();
                        c.directory = Some((d, reply));
                    }
                    Event::States(r) => {
                        let all: Vec<(Id, &'static str)> =
                            c.states.iter().map(|(s, w)| (*s, *w)).collect();
                        if r.send(states_frame(&all)).is_ok() {
                            c.states_to.push(r);
                        }
                    }
                    Event::Presence(conn, rows, whole) => {
                        c.presence.extend(c.away.told(conn, rows, whole));
                    }
                    Event::PresenceEnded(conn) => c.presence.extend(c.away.ended(conn)),
                    Event::InputAt { tick, input } => {
                        c.scheduled_inputs.entry(tick).or_default().push(input)
                    }
                    Event::Stall(d) => thread::sleep(d),
                    Event::Hold { held, release } => {
                        let _ = held.send(());
                        let _ = release.recv();
                    }
                    Event::RunTo { done, .. } => return Some(done),
                    Event::Stop => {}
                }
                None
            };
            // #8792: loaded. A tick is owed from here, by the clock the watchdog reads: what loading took is no stall.
            beat.begin(real.now_us());
            loop {
                if lockstep {
                    let Ok(e) = rx.recv() else { break };
                    let (to, done) = match e {
                        Event::Stop => break,
                        Event::RunTo { tick, done } => (tick, done),
                        e => {
                            take(&mut c, e);
                            continue;
                        }
                    };
                    let mut stop = false;
                    while ticker.next_tick() <= to && !stop {
                        // Every check back before the tick, so the same inputs commit at the same ticks.
                        while c.outstanding > 0 {
                            // The edit checker waits on the bodies of a tick whose snapshot point passed unasked:
                            // built now, as they stood there (nothing has moved a body since), S10.
                            c.offer_asked();
                            match rx.recv_timeout(Duration::from_millis(2)) {
                                Ok(Event::Stop) | Err(RecvTimeoutError::Disconnected) => {
                                    stop = true;
                                    break;
                                }
                                Ok(e) => {
                                    take(&mut c, e);
                                }
                                Err(RecvTimeoutError::Timeout) => {}
                            }
                        }
                        // And the checkers' copy caught up with the live tree: it is published on its own thread, and
                        // an act checked on a copy behind it is rechecked a tick later, so the commit tick (and the
                        // log) would depend on that thread's speed.
                        let live = c.replica.version();
                        c.publisher.wait_for(live, PUBLISHED_WAIT);
                        // And the words queued on the disk, so a Soul the directory told of waits for them, or is
                        // taken, at the same tick in every run (`notices`); only lockstep waits, a free-running clock
                        // never does (#4134).
                        let _ = c.text.wait(c.text.marks().0);
                        let Ok(due) = ticker.due() else { break };
                        *shared.lock().unwrap_or_else(|p| p.into_inner()) = due;
                        if let Err(e) = ticker.run_due(&mut *pace, &beat, &mut |n, s| {
                            c.tick(n, s);
                            // #8670: what the recording said of that tick is said of it alone. Kept, the next tick
                            // that started before it counted its acts' open time from there too, and recorded a
                            // `Late` input the recording did not hold.
                            c.newest_due = None;
                            thread_ticked
                                .fetch_max(handed_after(s), std::sync::atomic::Ordering::Release);
                        }) {
                            eprintln!("worldd: {}", e.name());
                            stop = true;
                        }
                    }
                    // Through the answers thread, behind the run's ticks: the report is an answer the caller holds.
                    let ran = Tick {
                        inputs: None,
                        record: None,
                        replies: Vec::new(),
                        started: None,
                        handed: None,
                        bare: Vec::new(),
                        words: 0,
                        ran: Some((done, c.ran())),
                        parts: Vec::new(),
                        size: 0,
                        to: None,
                    };
                    if let Err(e) = c.answers.send(ran)
                        && let Some((done, ran)) = e.0.ran
                    {
                        let _ = done.send(ran);
                    }
                    if stop {
                        break;
                    }
                    continue;
                }
                // One complete due tick, then one FIFO event: neither catch-up nor a busy queue starves the other.
                if let Err(e) = ticker.run_one_due(&mut *pace, &beat, &mut |n, s, newest| {
                    // #8614: how far the clock has got, for the acts this tick takes, by the reading that found the
                    // tick due (#8777).
                    c.newest_due = Some(newest);
                    c.tick(n, s);
                    thread_ticked.fetch_max(handed_after(s), std::sync::atomic::Ordering::Release);
                }) {
                    eprintln!("worldd: {}", e.name());
                    break;
                }
                if let Some(m) = &c.measures {
                    m.ticked(&ticker.stats);
                }
                thread_quiet.set(c.still(), c.next_due(), c.records);
                let Ok(due) = ticker.due() else { break };
                let wait = due - pace.now();
                match rx.recv_timeout(Duration::from_micros(wait.max(0) as u64)) {
                    Ok(Event::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                    Ok(Event::RunTo { done, .. }) => {
                        let _ = done.send(c.ran());
                    }
                    Ok(e) => {
                        take(&mut c, e);
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                }
            }
            drop(c);
            let _ = answering.join();
        })
        .map_err(io)?;
    Ok(World {
        events,
        syncs,
        beat,
        tier,
        measures,
        restart,
        durable: world_durable,
        quiet,
        real,
        handover: Arc::default(),
        clock: Some(clock),
    })
}

/// A physical load's resting geometry belongs to the creator's edit, before its map and body guard.
/// Resolve exact stored or same-batch definitions first; catalogue entries are only for admitted boot kinds.
/// `edit::check` still admits the definitions and the complete enriched batch together.
fn creator_resting_solids(
    edit: &mut edit::Edit,
    copy: &Replica,
    world: &edit::World,
    entries: &replica::rules::json::Value,
    structure: &sim::structure::Structure,
    parts: &BTreeSet<u64>,
) -> Result<(), Refused> {
    use replica::kinds::defined;
    use replica::rules::json::Value as Json;
    use sim::ground::scene::{F_SOLIDS, solids_for_entry};

    let boot = defined::namespaces(copy.header().kinds.iter().map(Name::as_str));
    let mut made = BTreeMap::new();
    for op in &edit.ops {
        if let edit::Op::Place { kind, fields, .. } = op
            && defined::is_definition(kind.as_str())
            && let Some(Value::Bytes(sent)) = fields.get(&defined::ENTRY)
            && let Ok(d) = defined::read(sent, &|ns| boot.contains(ns))
        {
            made.insert(d.full, d.entry);
        }
    }
    for (i, op) in edit.ops.iter_mut().enumerate() {
        let edit::Op::Place {
            name, kind, fields, ..
        } = op
        else {
            continue;
        };
        if parts.contains(name) {
            continue;
        }
        let exact = made
            .get(kind.as_str())
            .cloned()
            .or_else(|| defined::entry_named(copy.tree(), kind.as_str()));
        // A custom holder's pointed slots belong to this exact revision, just
        // like its solids. Ordinary holders need not be joining kinds.
        if let Some(rows) = exact.as_ref().and_then(engine::thing_slot_rows) {
            fields.entry(sim::ground::scene::F_SLOTS).or_insert(rows);
        }
        if fields.contains_key(&F_SOLIDS) {
            continue;
        }
        let entry = exact.as_ref().or_else(|| {
            world.kinds.get(kind.as_str())?;
            entries.obj()?.iter().find_map(|(_, e)| {
                (e.get("kind").and_then(Json::str)
                    == Some(replica::world_model::plain(kind.as_str())))
                .then_some(e)
            })
        });
        let Some(entry) = entry else { continue };
        // Plans describe a volume for the parts. Do not synthesize an enclosing
        // box from a creator's bounds when this plan declares no solids of its own.
        if exact.is_some()
            && structure.is_assembly(kind.as_str())
            && entry
                .get("geometry")
                .is_none_or(|g| g.get("solids_mm").is_none())
        {
            fields.insert(F_SOLIDS, Value::Array(Vec::new()));
            continue;
        }
        // Ordinary ways and building plans retain their existing normalization. Physical carry loads,
        // including loads which also declare a floor way, use the same geometry as startup.
        if sim::activity::carry::Load::of(entry).is_err()
            || buildsafe::rests_unboxed(entry, fields, structure)
        {
            continue;
        }
        if let Some(solids) = solids_for_entry(entry).map_err(|detail| Refused {
            op: Some(i),
            name: "part.geometry",
            detail,
        })? {
            fields.insert(F_SOLIDS, solids);
        }
    }
    Ok(())
}

/// A creator's definitions' forms (#3697) pass the entry checker content entries pass: the import check, and each form
/// that takes no arguments binds, its steps and its effects. Refused `kind.invalid`, naming the form.
fn definitions_form_checked(c: &edit::Checked) -> Result<(), Refused> {
    use replica::kinds::defined;
    for (i, op) in c.edit.ops.iter().enumerate() {
        let edit::Op::Place { kind, fields, .. } = op else {
            continue;
        };
        let Some(replica::encode::Value::Bytes(b)) = fields.get(&defined::ENTRY) else {
            continue;
        };
        if !defined::is_definition(kind.as_str()) {
            continue;
        }
        let no = |detail: String| Refused {
            op: Some(i),
            name: "kind.invalid",
            detail,
        };
        let d = defined::read_new(b, &|_| false).map_err(|(_, why)| no(why))?;
        // #7309: its roles make its activity as a start's entry's do, or it is refused by why they do not.
        crate::activity_kinds::activity_kinds(&[(
            replica::world_model::plain(&d.full).to_owned(),
            d.entry.clone(),
        )])
        .map_err(|why| no(format!("roles: {why}")))?;
        skills::form_runner::check(&d.entry)
            .map_err(|r| no(format!("{}: {}", r.name, r.detail)))?;
        for (form, f) in d
            .entry
            .get("forms")
            .and_then(replica::rules::json::Value::obj)
            .unwrap_or(&[])
        {
            // A form that takes no arguments binds its steps and its effects now, as its run would (#3697 review);
            // what `kind.effects` cannot see without the run's arguments is refused for that run alone.
            if f.get("takes").is_none() {
                skills::form_runner::bind(&d.entry, form)
                    .map_err(|r| no(format!("{form}: {}: {}", r.name, r.detail)))?;
                skills::form_runner::bind_effects(&d.entry, form)
                    .map_err(|r| no(format!("{form}: {}: {}", r.name, r.detail)))?;
            }
        }
    }
    Ok(())
}

/// The way thread (0.135 R2): each lift's way search ([`engine::WayAsk::search`]), off the clock, in the order asked;
/// each answer goes back to the clock as [`Event::Way`]. However the thread ends, the clock is told
/// ([`Event::WaysGone`]), so no lift waits for a way that never comes.
fn way_searcher(events: Sender<Event>) -> std::io::Result<Sender<engine::WayAsk>> {
    /// Says [`Event::WaysGone`] when the thread ends, by a return or by a panic.
    struct Gone(Sender<Event>);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = self.0.send(Event::WaysGone);
        }
    }
    let (tx, rx) = channel::<engine::WayAsk>();
    thread::Builder::new()
        .name("carry-way".into())
        .spawn(move || {
            let _gone = Gone(events.clone());
            for ask in rx {
                // A panic in one search refuses that lift; the thread goes on.
                let way = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ask.search()))
                    .unwrap_or_else(|_| {
                        Err(Refusal {
                            name: "carry-unproven",
                            detail: "the way search failed".into(),
                        })
                    });
                if events.send(Event::Way(Box::new((ask, way)))).is_err() {
                    break;
                }
            }
        })?;
    Ok(tx)
}

/// The edit checker's thread (G1b): each edit is checked (`replica::edit::check`) and planned (`sim::edit::plan_on`,
/// G2's safety guard on the town, G2b) on the newest frozen copy that stands at the version it was planned against
/// (and after the last edit committed), or after a second whatever it stands at, never on the live tree. G2 is given
/// that copy's open ground and its Souls' bodies ([`crate::buildsafe`], G1c), with the bodies the controller holds as
/// the clock last handed them off, walkers and the next corner of each walker's line among them (G1d): the plan cuts
/// only what the edit can affect on the checker's own town ([`buildsafe::TownCopy`], G1e), and the commit judges the
/// bodies (lookups only), so an edit that would bury a Soul, cut it off or change what it uses is refused by name,
/// naming the Soul. While no edit waits, the town is built (again) ahead of the next. With `creator` (G1e), the
/// creator is the one it names now.
///
/// The same thread checks a Soul's set-down (#3604, [`crate::setdown::check`]) on the same town, with the engine's
/// rules: a world with the engine and no creator has the thread for set-downs alone, and refuses every edit.
///
/// `fresh_wait` bounds its wait for the bodies at a job's tick: [`FRESH_WAIT`] on a free-running clock, none in
/// lockstep (S10c).
///
/// With `arrive` (a world with births; in it, the town's entry when one is known), a set of the world's arrival naming a
/// place Souls born at could not walk away from is refused by name (#5006, [`arrival_stands`]).
#[allow(clippy::too_many_arguments)]
fn edit_checker(
    mut world: Option<edit::World>,
    mut set_downs: Option<(replica::tree::Rules, Minter)>,
    creator: Option<Arc<buildsafe::Creator>>,
    publisher: Arc<Publisher>,
    walkers: Arc<buildsafe::Moving>,
    events: Sender<Event>,
    entries: Arc<replica::rules::json::Value>,
    fresh_wait: Option<Duration>,
    arrive: Option<Option<(Id, Vec3)>>,
    mut place_classes: Option<crate::place_classes::Served>,
    #[cfg(any(test, debug_assertions))] part_checked: Option<PartCheckHook>,
    #[cfg(any(test, debug_assertions))] places_judged: Option<PlacesJudgedHook>,
) -> R<Sender<(u64, CheckJob)>> {
    let (tx, rx) = channel::<(u64, CheckJob)>();
    // The Souls' kinds: the edit world's, else the engine's rules' (a world checking set-downs alone, #3604).
    let kinds = match (&world, &set_downs) {
        (Some(w), _) => w.kinds.clone(),
        (None, Some((r, _))) => r.kinds.clone(),
        (None, None) => BTreeMap::new(),
    };
    /// Says [`Event::EditsGone`] when the thread ends, by a return or by a panic (#8788).
    struct Gone(Sender<Event>);
    impl Drop for Gone {
        fn drop(&mut self) {
            let _ = self.0.send(Event::EditsGone);
        }
    }
    thread::Builder::new()
        .name("edit-check".into())
        .spawn(move || {
            // Dropped after `rx`: a job sent later is refused to its sender, so none is counted and never answered.
            let _gone = Gone(events.clone());
            let rx = rx;
            let mut town = buildsafe::TownCopy::new(kinds.clone());
            let mut catalog: Option<(Vec<String>, engine::Physical)> = None;
            // The kinds a form makes where a body stands, with their outlines (#6520), loaded as the forms load them.
            let mut made_kinds = acts::loaded(&entries);
            // #7820 A4: actor-to-stand reach for a legal endpoint at a place.
            let seat_reach = crate::moves::library()
                .map(|l| crate::edit_places::seat_reach(&l))
                .unwrap_or(replica::moves::REACH_MOST);
            loop {
                // The tick whose bodies the job is checked against (S10).
                let (need, next) = match rx.recv_timeout(EDIT_IDLE) {
                    Ok((need, job)) => (need, Ok(job)),
                    Err(e) => (0, Err(e)),
                };
                let next = match next {
                    Err(RecvTimeoutError::Disconnected) => break,
                    Ok(CheckJob::Release(kept)) => {
                        drop(kept);
                        continue;
                    }
                    // #7688: the place classes judged again on this thread's town, with every committed edit
                    // installed; a panic or a failed write is the clock's fault by name, never the clock's stop.
                    Ok(CheckJob::PlaceClasses(job)) => {
                        let (now, touched) = *job;
                        town.add(walkers.take());
                        let copy = publisher.wait_for(walkers.edited(), Duration::from_secs(1));
                        let ground = buildsafe::open_ground(&copy);
                        let Some(served) = place_classes.as_mut() else {
                            if events.send(Event::PlacesNoneTake(Vec::new())).is_err() {
                                break;
                            }
                            continue;
                        };
                        // #7681: which things no class could take any place of, before and after.
                        let before = served.fact.none_take(&now);
                        let judged = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            town.on(&copy, ground, false)
                                .map(|t| served.edited(t, &now, &touched))
                        }));
                        let changed: Vec<(Id, bool)> = served
                            .fact
                            .none_take(&now)
                            .into_iter()
                            .filter(|(t, none)| before.get(t) != Some(none))
                            .collect();
                        let failed = match judged {
                            Ok(Some(Ok(_)) | None) => None,
                            Ok(Some(Err(e))) => Some(format!("not written: {e}")),
                            Err(_) => {
                                town.reset();
                                Some("judging panicked".into())
                            }
                        };
                        if let Some(why) = failed
                            && events.send(Event::PlaceClassesFailed(why)).is_err()
                        {
                            break;
                        }
                        #[cfg(any(test, debug_assertions))]
                        if let Some(hook) = &places_judged {
                            hook();
                        }
                        // Last, and always: the clock counts this answer (#8788).
                        if events.send(Event::PlacesNoneTake(changed)).is_err() {
                            break;
                        }
                        continue;
                    }
                    // B12b: only placing, on the surfaces kept with the edit; no check, plan, rebuild or map.
                    Ok(CheckJob::Reprepare(job)) => {
                        let (id, mut checked, bases) = *job;
                        let placed = match checked.4.as_mut() {
                            Some(maps) => maps.reprepare(&bases),
                            None => Err(Refused {
                                op: None,
                                name: "edit.body-stale",
                                detail: "prepared triangle differs".into(),
                            }),
                        };
                        let result = placed.map(|()| checked);
                        if events.send(Event::Edited(Box::new((id, result)))).is_err() {
                            break;
                        }
                        continue;
                    }
                    next => next,
                };
                // Each edit committed since, on the town; a copy that holds them all, for a town built whole.
                town.add(walkers.take());
                let edited = walkers.edited();
                let job = match next {
                    Ok(job) => job,
                    Err(_) => {
                        // #7688: a place-classes file whose write failed, written again.
                        if let Some(Err(e)) = place_classes.as_mut().and_then(|s| s.retry())
                            && events
                                .send(Event::PlaceClassesFailed(format!("not written: {e}")))
                                .is_err()
                        {
                            break;
                        }
                        let copy = publisher.wait_for(edited, Duration::from_secs(1));
                        town.on(&copy, buildsafe::open_ground(&copy), true);
                        continue;
                    }
                };
                #[cfg(test)]
                while world.as_ref().is_some_and(|w| tests::held(w.creator)) {
                    thread::sleep(Duration::from_millis(1));
                }
                // The creator whose test is told when this job's result is on the clock's queue ([`tests::sent`]).
                #[cfg(test)]
                let sent_for = world.as_ref().map(|w| w.creator);
                let (id, e, reserved, reserved_end) = match job {
                    CheckJob::Edit(id, e, reserved, end) => (id, e, reserved, end),
                    // An undo or a redo (#3694): the creator, G2's rule and the maps on its previewed part.
                    CheckJob::Undo(job) => {
                        let (id, actor, redo, effects) = *job;
                        // Its time by stage, as an edit's (#5216, #8714).
                        let stages = measures::EditStages::start();
                        let (snapshot, late) = match walkers.fresh(need, fresh_wait) {
                            Ok(s) => (s, false),
                            Err(s) => (s, true),
                        };
                        let needed = snapshot
                            .map
                            .as_ref()
                            .map_or(edited, |m| edited.max(m.version));
                        let copy = publisher.wait_for(needed, Duration::from_secs(1));
                        stages.end(measures::EDIT_BASIS);
                        let who = match (&world, &creator) {
                            (None, _) => None,
                            (Some(w), c) => c.as_ref().map_or(Some(w.creator), |c| c.get()),
                        };
                        let checked = if late || copy.version() < needed {
                            Err(Refused {
                                op: None,
                                name: "edit.stale",
                                detail: if late {
                                    "the bodies at the job's tick were not built in time".into()
                                } else {
                                    "the published copy has not reached the map basis".into()
                                },
                            })
                        } else {
                            crate::undo::check(
                                crate::undo::Ask {
                                    actor,
                                    creator: who,
                                    redo,
                                    effects,
                                    copy: &copy,
                                    kinds: &kinds,
                                    moving: &snapshot.bodies,
                                    sizes: &snapshot.classes,
                                    source: snapshot.map.as_deref(),
                                    movers: &snapshot.movers,
                                    stages: &stages,
                                },
                                &mut town,
                            )
                        };
                        measures::EDIT_CHECKS.checked(&stages);
                        if events.send(Event::Undone(Box::new((id, checked)))).is_err() {
                            break;
                        }
                        continue;
                    }
                    // A Soul's set-down (#3604): E4's plan, part and G2's rule on the town, off the clock; and, for a
                    // thing walkers go round, the walkers' maps from the same basis an edit's are prepared from.
                    CheckJob::SetDown(a) => {
                        let (snapshot, late) = match walkers.fresh(need, fresh_wait) {
                            Ok(s) => (s, false),
                            Err(s) => (s, true),
                        };
                        let needed = snapshot
                            .map
                            .as_ref()
                            .map_or(edited, |m| edited.max(m.version))
                            .max(a.planned);
                        let copy = publisher.wait_for(needed, Duration::from_secs(1));
                        let ground = buildsafe::open_ground(&copy);
                        let checked = match &mut set_downs {
                            _ if late || copy.version() < needed => Err(Refusal {
                                name: "edit.stale",
                                detail: if late {
                                    "the bodies at the job's tick were not built in time".into()
                                } else {
                                    "the published copy has not reached the map basis".into()
                                },
                            }),
                            Some((rules, mint)) => {
                                let souls = buildsafe::souls(&copy, &kinds);
                                let bodies = buildsafe::judged(souls.clone(), &snapshot.bodies);
                                let t = town.on(&copy, ground, false);
                                let classes = &snapshot.classes;
                                crate::setdown::check(
                                    &a, &copy, &entries, t, rules, mint, &bodies, classes, souls,
                                )
                            }
                            None => Err(Refusal {
                                name: "setdown-off",
                                detail: String::new(),
                            }),
                        };
                        let checked = checked.and_then(|c| {
                            let maps = match (&snapshot.map, c.walk) {
                                (Some(source), true) => {
                                    let p = sim::setdown::part(
                                        copy.header(),
                                        copy.version(),
                                        a.at,
                                        a.soul,
                                        Cause::Intent(a.id),
                                        c.entries.clone(),
                                    )?;
                                    let maps = buildsafe::PreparedMaps::prepare_part(
                                        &copy,
                                        Arc::new(p),
                                        source,
                                        &snapshot.movers,
                                    )
                                    .map_err(|r| Refusal {
                                        name: r.name,
                                        detail: r.detail,
                                    })?;
                                    Some(maps)
                                }
                                _ => None,
                            };
                            Ok((c, maps))
                        });
                        if events
                            .send(Event::SetDown(Box::new((a.id, checked))))
                            .is_err()
                        {
                            break;
                        }
                        continue;
                    }
                    // A form's things made where its body stands (#6520): E4's makes and G2's rule on the town, off
                    // the clock, as a set-down's; flat things only, so no walkers' maps.
                    // #7820: a form run's entries that move a thing walkers go round: the walkers' maps from their
                    // part, on the same basis a set-down's are prepared from.
                    CheckJob::Held(job) => {
                        let (id, mut effects, planned) = *job;
                        let (snapshot, late) = match walkers.fresh(need, fresh_wait) {
                            Ok(s) => (s, false),
                            Err(s) => (s, true),
                        };
                        let needed = snapshot
                            .map
                            .as_ref()
                            .map_or(edited, |m| edited.max(m.version))
                            .max(planned);
                        let copy = publisher.wait_for(needed, Duration::from_secs(1));
                        let checked = if late || copy.version() < needed {
                            Err(Refusal {
                                name: "edit.stale",
                                detail: if late {
                                    "the bodies at the job's tick were not built in time".into()
                                } else {
                                    "the published copy has not reached the map basis".into()
                                },
                            })
                        } else {
                            for (k, e) in effects.iter_mut().enumerate() {
                                e.envelope.sequence = copy.version() + k as u64;
                            }
                            match &snapshot.map {
                                None => Ok(None),
                                Some(source) => part_of(copy.header(), &effects).and_then(|p| {
                                    buildsafe::PreparedMaps::prepare_part(
                                        &copy,
                                        Arc::new(p),
                                        source,
                                        &snapshot.movers,
                                    )
                                    .map(Some)
                                    .map_err(|r| Refusal {
                                        name: r.name,
                                        detail: r.detail,
                                    })
                                }),
                            }
                        };
                        if events.send(Event::Held(Box::new((id, checked)))).is_err() {
                            break;
                        }
                        continue;
                    }
                    CheckJob::Make(job) => {
                        let (key, a) = *job;
                        let (snapshot, late) = match walkers.fresh(need, fresh_wait) {
                            Ok(s) => (s, false),
                            Err(s) => (s, true),
                        };
                        let needed = snapshot
                            .map
                            .as_ref()
                            .map_or(edited, |m| edited.max(m.version))
                            .max(a.planned);
                        let copy = publisher.wait_for(needed, Duration::from_secs(1));
                        let ground = buildsafe::open_ground(&copy);
                        // Each kind as the world's header pins it, read as the one loaded here of its plain name.
                        for k in &a.kinds {
                            if made_kinds.get(k.as_str()).is_none()
                                && let Some(n) = made_kinds.admits().into_keys().find(|n| {
                                    replica::world_model::plain(n)
                                        == replica::world_model::plain(k.as_str())
                                })
                            {
                                made_kinds.also_named(k.as_str(), &n);
                            }
                        }
                        let checked = match &mut set_downs {
                            _ if late || copy.version() < needed => Err(Refusal {
                                name: "edit.stale",
                                detail: if late {
                                    "the bodies at the job's tick were not built in time".into()
                                } else {
                                    "the published copy has not reached the map basis".into()
                                },
                            }),
                            Some((rules, mint)) => {
                                let souls = buildsafe::souls(&copy, &kinds);
                                let bodies = buildsafe::judged(souls.clone(), &snapshot.bodies);
                                let t = town.on(&copy, ground, false);
                                crate::setdown::check_makes(
                                    &a,
                                    &copy,
                                    &entries,
                                    t,
                                    rules,
                                    &made_kinds,
                                    mint,
                                    &bodies,
                                    &snapshot.classes,
                                    souls,
                                )
                            }
                            None => Err(Refusal {
                                name: "setdown-off",
                                detail: String::new(),
                            }),
                        };
                        if events.send(Event::Made(Box::new((key, checked)))).is_err() {
                            break;
                        }
                        continue;
                    }
                    // A crew's take or seating (0.135 A2): the walkers' maps from its part, as a set-down's.
                    CheckJob::Part(job) => {
                        let (r, planned) = *job;
                        let (snapshot, late) = match walkers.fresh(need, fresh_wait) {
                            Ok(s) => (s, false),
                            Err(s) => (s, true),
                        };
                        let needed = snapshot
                            .map
                            .as_ref()
                            .map_or(edited, |m| edited.max(m.version))
                            .max(planned);
                        let copy = publisher.wait_for(needed, Duration::from_secs(1));
                        let mut unsafe_bodies = Vec::new();
                        let checked = match &snapshot.map {
                            _ if late || copy.version() < needed => Err(Refusal {
                                name: "edit.stale",
                                detail: if late {
                                    "the bodies at the job's tick were not built in time".into()
                                } else {
                                    "the published copy has not reached the map basis".into()
                                },
                            }),
                            Some(source) => {
                                let mut effects = r.town_part();
                                for (k, e) in effects.iter_mut().enumerate() {
                                    e.envelope.sequence = copy.version() + k as u64;
                                }
                                // G2's rule on the seating as walkers see it, its guard kept for the commit.
                                let holders = crew_holders(&r);
                                let mut souls = buildsafe::souls(&copy, &kinds);
                                souls.retain(|w| !holders.contains(&w.body));
                                let mut bodies = buildsafe::judged(souls.clone(), &snapshot.bodies);
                                bodies.retain(|w| !holders.contains(&w.body));
                                part_of(copy.header(), &effects).and_then(|p| {
                                    let ground = buildsafe::open_ground(&copy);
                                    let t = town.on(&copy, ground, false).ok_or(Refusal {
                                        name: "part.no-ground",
                                        detail: "the zone has no open ground".into(),
                                    })?;
                                    let known = sim::edit::safety::Known::of(t);
                                    // #7230: each body on its own class's map, as the walkers' map cuts round it.
                                    let (guard, class_guards, v) =
                                        sim::edit::safety::check_on_classes(
                                            copy.tree(),
                                            copy.header(),
                                            &p,
                                            &bodies,
                                            &known,
                                            &snapshot.classes,
                                        )
                                        .map_err(|e| {
                                            Refusal {
                                                name: "part.unsafe-check",
                                                detail: e,
                                            }
                                        })?;
                                    // The bodies in the way are kept by name: a landing waits for them (#7128).
                                    if let Err(error) = crate::setdown::part_verdict(&v) {
                                        unsafe_bodies = error.unsafe_bodies;
                                        return Err(error.reason);
                                    }
                                    let p = Arc::new(p);
                                    let refused = |e: Refused| Refusal {
                                        name: e.name,
                                        detail: e.detail,
                                    };
                                    let maps = match buildsafe::PreparedMaps::prepare_part(
                                        &copy,
                                        Arc::clone(&p),
                                        source,
                                        &snapshot.movers,
                                    ) {
                                        Ok(maps) => Some(maps),
                                        // #7128: a landing's own holder left inside its footprint has no place on
                                        // the prepared ground. When every body off it is a holder (the ground is
                                        // prepared for the others), the part is written without prepared maps,
                                        // judged again at its commit, and the walkers' ground rebuilt from it,
                                        // which steps the holder out, as a set-down's always was.
                                        Err(e)
                                            if e.name == "off-surface" && !holders.is_empty() =>
                                        {
                                            let others: Vec<_> = snapshot
                                                .movers
                                                .iter()
                                                .filter(|m| !holders.contains(&m.moved.id))
                                                .cloned()
                                                .collect();
                                            buildsafe::PreparedMaps::prepare_part(
                                                &copy,
                                                Arc::clone(&p),
                                                source,
                                                &others,
                                            )
                                            .map_err(refused)?;
                                            None
                                        }
                                        Err(e) => return Err(refused(e)),
                                    };
                                    Ok(Some(PartMaps {
                                        maps,
                                        guard,
                                        class_guards,
                                        souls,
                                        holders,
                                    }))
                                })
                            }
                            // A seating changes what walkers go round: never written without their maps, as a set-down's.
                            None => Err(Refusal {
                                name: "edit.map-unchecked",
                                detail: "no walkers' map was prepared for the seating".into(),
                            }),
                        };
                        let checked = checked.map_err(|reason| crate::setdown::PartRefusal {
                            reason,
                            unsafe_bodies,
                        });
                        #[cfg(any(test, debug_assertions))]
                        if let Some(hook) = &part_checked {
                            hook(&r, part_maps_prepared(&checked));
                        }
                        if events.send(Event::Part(Box::new((r, checked)))).is_err() {
                            break;
                        }
                        continue;
                    }
                    CheckJob::Reprepare(_) | CheckJob::Release(_) | CheckJob::PlaceClasses(_) => {
                        continue;
                    }
                    CheckJob::Wear(request) => {
                        let request = *request;
                        let copy = publisher.wait_for(request.version, Duration::from_secs(1));
                        let result = request.check(&copy);
                        if events
                            .send(Event::Worn(Box::new((request, result))))
                            .is_err()
                        {
                            break;
                        }
                        continue;
                    }
                };
                // Where the check's time goes, by stage (#5216): `edit_check` in `health.json`.
                let stages = measures::EditStages::start();
                let (snapshot, late) = match walkers.fresh(need, fresh_wait) {
                    Ok(s) => (s, false),
                    Err(s) => (s, true),
                };
                let source = snapshot.map.as_ref();
                let needed = source
                    .as_ref()
                    .map_or(edited, |m| edited.max(m.version))
                    .max(e.planned);
                let copy = publisher.wait_for(needed, Duration::from_secs(1));
                let ground = buildsafe::open_ground(&copy);
                stages.end(measures::EDIT_BASIS);
                let Some(world) = world.as_mut() else {
                    let r = Err(Refused {
                        op: None,
                        name: "edit.not-the-creator",
                        detail: "the world takes no edits".into(),
                    });
                    if events.send(Event::Edited(Box::new((id, r)))).is_err() {
                        break;
                    }
                    continue;
                };
                let who = creator.as_ref().map_or(Some(world.creator), |c| c.get());
                // #5006: the place a set of the world's arrival names, judged once the check takes the edit.
                let arriving = arrive.zip(arrival_named(&e));
                // #3958: a panic in the check or the plan answers the edit by name and keeps the thread (and every
                // edit after it) going, on a town built again.
                let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let checked = match who {
                        _ if late || copy.version() < needed => Err(Refused {
                            op: None,
                            name: "edit.stale",
                            detail: if late {
                                "the bodies at the job's tick were not built in time".into()
                            } else {
                                "the published copy has not reached the map basis".into()
                            },
                        }),
                        Some(c) => {
                            let basis = definition_basis(copy.tree());
                            if catalog.as_ref().is_none_or(|(key, _)| key != &basis) {
                                catalog = Some((
                                    basis.clone(),
                                    engine::Physical::current(&entries, copy.tree()),
                                ));
                            }
                            let current = &catalog.as_ref().unwrap().1;
                            let update = current.after(&entries, copy.tree(), &e.ops)?;
                            let proposed = update.as_ref().unwrap_or(current);
                            let structure = Arc::clone(&proposed.structure);
                            let physical = Arc::clone(&proposed.entries);
                            world.creator = c;
                            let mut e = e;
                            buildsafe::with_buildings(&mut e, &entries, &world.kinds, copy.tree())
                                .and_then(|parts| {
                                    let entries = Arc::clone(&physical);
                                    buildsafe::stand_as_kinds(
                                        &mut e, &entries, &structure, &parts,
                                    )?;
                                    buildsafe::rest_as_kinds(&mut e, &entries, copy.tree(), &parts);
                                    crate::assembly::turned_into_slots(
                                        &mut e,
                                        &entries,
                                        copy.tree(),
                                    );
                                    creator_resting_solids(
                                        &mut e, &copy, world, &entries, &structure, &parts,
                                    )?;
                                    crate::assembly::placed_in_slots(&mut e, copy.tree());
                                    // A part placed into a bay's slot joins as a Soul's put joins it (racks, lane C).
                                    crate::edit_joins::with_joins(
                                        &mut e, &copy, world, &structure,
                                    )?;
                                    let checked = edit::check(e, &copy, world)?;
                                    check_reservation(&checked.edit, &reserved, reserved_end)?;
                                    Ok(checked)
                                })
                                .and_then(|c| definitions_form_checked(&c).map(|()| c))
                                .map(|c| (basis, update, physical, c))
                        }
                        None => Err(Refused {
                            op: None,
                            name: "edit.not-the-creator",
                            detail: "the world's record names no creator".into(),
                        }),
                    };
                    stages.end(measures::EDIT_CHECK);
                    checked
                        .and_then(|(basis, update, physical, c)| {
                            let t = town.on(&copy, ground, false);
                            // #5006: a creator's arrival place Souls born at could walk away from, judged on the town.
                            if let (Some(t), Some((from, set))) = (t.as_deref(), arriving) {
                                arrival_stands(&copy, t, from, set)?;
                            }
                            let known = t.map(|t| Known::of(t));
                            stages.end(measures::EDIT_TOWN);
                            // Planned with the ids the commit will mint, so its guard's ground is the map's (#3743).
                            let planned = sim::edit::plan_classes(
                                c,
                                &copy,
                                ground,
                                known.as_ref(),
                                snapshot.classes.values().copied(),
                                reserved.clone(),
                            );
                            stages.end(measures::EDIT_PLAN);
                            planned.map(|p| (basis, update, physical, p))
                        })
                        .and_then(|(basis, update, physical, mut p)| {
                            let kept = p.take_map();
                            let (mut places, places_part) =
                                crate::edit_places::Projection::prepare(
                                    &copy,
                                    &p,
                                    &entries,
                                    reserved.clone(),
                                )?;
                            let tree = buildsafe::souls(&copy, &world.kinds);
                            let souls = buildsafe::judged(tree, &snapshot.bodies);
                            // Nothing is placed onto a Soul: not inside a placed thing's bounds (racks, lane C).
                            buildsafe::bounds_clear(
                                &copy,
                                &p,
                                &physical,
                                &souls,
                                reserved.clone(),
                            )?;
                            stages.end(measures::EDIT_PLACES);
                            let maps = source
                                .map(|source| {
                                    buildsafe::PreparedMaps::prepare_classes(
                                        &copy,
                                        &p,
                                        kept,
                                        reserved.clone(),
                                        &souls,
                                        source,
                                        &snapshot.classes,
                                        &snapshot.movers,
                                    )
                                })
                                .transpose()?;
                            // #7820 A4: final stand admission on this batch's geometry, including new doorways.
                            if let Some(t) = town.on(&copy, ground, false) {
                                places.passages_after(
                                    t,
                                    &places_part,
                                    maps.as_ref().map(|m| &m.live),
                                    seat_reach,
                                )?;
                            }
                            stages.end(measures::EDIT_MAPS);
                            if let Some(m) = &maps {
                                let classes = m.live.whole_classes();
                                stages.ground(
                                    m.live.whole() || !classes.is_empty(),
                                    m.live.why.or_else(|| classes.iter().find_map(|(_, w)| *w)),
                                    m.live.squares(),
                                    m.live.buildings(),
                                );
                            }
                            Ok((
                                p,
                                souls,
                                snapshot.classes.clone(),
                                reserved,
                                maps,
                                places,
                                (basis, update),
                            ))
                        })
                }))
                .unwrap_or_else(|p| {
                    // Built whole again for the next edit, its classes prepared (#6285).
                    town.reset();
                    Err(Refused {
                        op: None,
                        name: EDIT_FAILED,
                        detail: panic_text(p.as_ref()),
                    })
                });
                measures::EDIT_CHECKS.checked(&stages);
                if events.send(Event::Edited(Box::new((id, checked)))).is_err() {
                    break;
                }
                #[cfg(test)]
                if let Some(creator) = sent_for {
                    tests::sent(creator);
                }
            }
        })
        .map_err(io)?;
    Ok(tx)
}

/// #7820: how many times a form run's held entries are prepared again when their maps went stale.
const HELD_TRIES: u8 = 8;

/// #7820: one intent's form entries that move a thing walkers go round, held until the walkers' maps are prepared
/// from them ([`Clock::hold_solids`]): the complete effect group and its stale-map retry count.
struct Held {
    first: Vec<Effect>,
    tries: u8,
}

/// #8271: a check-only edit that carries words (an event's): refused, since a check keeps none in the text store.
const CHECK_WORDS: &str = "edit.check-has-words";
/// An edit whose check panicked (#3958): answered by this name, the checker kept.
const EDIT_FAILED: &str = "edit.failed";
/// An edit sent when the checker's thread is gone (#3958): answered by this name, never left open.
const EDIT_NO_CHECKER: &str = "edit.no-checker";

/// A panic's message, as far as it has one.
fn panic_text(p: &(dyn std::any::Any + Send)) -> String {
    p.downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| p.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "a panic".into())
}

/// `effects` numbered from the replica's next sequence, made one part and applied to it: the part, or the refusal.
/// `effects` as one part under `header`, unapplied (0.135 A2: a crew's part, for the walkers' maps).
fn part_of(header: &replica::effects::Header, effects: &[Effect]) -> R<Part> {
    let v = Value::Map(BTreeMap::from([
        (1, Value::Bytes(header.hash().to_bytes())),
        (
            2,
            Value::Array(effects.iter().map(Effect::to_value).collect()),
        ),
    ]));
    let bytes = encode(&v).map_err(|e| Refusal {
        name: "encoding",
        detail: e.to_string(),
    })?;
    Part::read(&bytes)
}

fn applied(replica: &mut Replica, mut effects: Vec<Effect>) -> R<Part> {
    for (k, e) in effects.iter_mut().enumerate() {
        e.envelope.sequence = replica.version() + k as u64;
    }
    let v = Value::Map(BTreeMap::from([
        (1, Value::Bytes(replica.header().hash().to_bytes())),
        (
            2,
            Value::Array(effects.iter().map(Effect::to_value).collect()),
        ),
    ]));
    encode(&v)
        .map_err(|e| Refusal {
            name: "encoding",
            detail: e.to_string(),
        })
        .and_then(|b| Part::read(&b))
        .and_then(|p| replica.apply(&p).map(|()| p))
}

/// The key of a frame to the gateway that carries Souls' wind-down words (#3784; gatewayd's `world_link` reads it):
/// `{30: [[grant bytes, word], ..]}`, sent only on a connection that asked with [`states_ask`]; the grant `soul-<scope hex>-<counter>` as the tokens file writes it, the word
/// `idle`, `zombie`, `asleep` or `awake`.
pub const STATES: u64 = 30;

/// The frame a gateway sends to be told the Souls' words: `{30: []}`.
pub fn states_ask() -> Vec<u8> {
    encode(&Value::Map(BTreeMap::from([(
        STATES,
        Value::Array(Vec::new()),
    )])))
    .unwrap_or_default()
}

/// A frame of Souls' words ([`STATES`]).
pub fn states_frame(words: &[(Id, &str)]) -> Vec<u8> {
    let rows = words
        .iter()
        .filter_map(|(soul, word)| {
            let grant = format!(
                "soul-{}-{}",
                replica::encode::to_hex(&soul.scope().0),
                soul.counter()
            );
            Some(Value::Array(vec![
                Value::Bytes(grant.into_bytes()),
                Value::Text(Name::new(word)?),
            ]))
        })
        .collect();
    encode(&Value::Map(BTreeMap::from([(STATES, Value::Array(rows))]))).unwrap_or_default()
}

/// Serves one connection of the gateway's local socket (I1's framing: a 4-byte big-endian length, then that many
/// bytes): each intent read goes through `world`'s door (stamped there, O4), each answer goes back on the same
/// connection, in the order sent. Once the connection has ended, a gateway's answers still to come (a walk it sent
/// that ends after a gateway restart) are handed to its next connection ([`crate::handover`]).
pub fn serve(world: Door, mut stream: UnixStream) {
    use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
    let trace = std::env::var_os("SOULS_JOIN_DELIVERY_TRACE").is_some_and(|v| v == "1");
    let Ok(mut out) = stream.try_clone() else {
        return;
    };
    let (reply, answers) = channel::<Vec<u8>>();
    let ask = states_ask();
    let handover = world.handover.clone();
    let n = handover.connection();
    // Ended: the gateway's end closed, or a write to it failed. A gateway's: it sent the handover's ask.
    let ended = Arc::new(AtomicBool::new(false));
    let gateway = Arc::new(AtomicBool::new(false));
    {
        let (ended, gateway, handover) = (ended.clone(), gateway.clone(), handover.clone());
        // The writer lives while anything may still answer on this connection (an open act's waiter), so what comes
        // after the end is handed on rather than lost.
        std::thread::spawn(move || {
            for frame in answers {
                if !ended.load(SeqCst) {
                    delivery_trace(trace, "native-write-start", &frame, "ready");
                    let len = u32::try_from(frame.len()).unwrap_or(u32::MAX).to_be_bytes();
                    if out.write_all(&len).is_ok() && out.write_all(&frame).is_ok() {
                        delivery_trace(trace, "native-write", &frame, "sent");
                        continue;
                    }
                    delivery_trace(trace, "native-write", &frame, "failed");
                    ended.store(true, SeqCst);
                    handover.ended(n);
                }
                if gateway.load(SeqCst) {
                    handover.hand_on(n, frame);
                }
            }
        });
    }
    // #5378: a connection that told presence takes it with it when it ends.
    let told = AtomicBool::new(false);
    let end = || {
        ended.store(true, SeqCst);
        handover.ended(n);
        if told.load(SeqCst) {
            let _ = world.events.send(Event::PresenceEnded(n));
        }
    };
    loop {
        let mut len = [0u8; 4];
        if stream.read_exact(&mut len).is_err() {
            return end();
        }
        let len = u32::from_be_bytes(len) as usize;
        // A creator's bulk edit (#3695) is the largest frame the gateway hands on; `Intent::read` keeps every other
        // intent to the frame limit.
        if len > BULK_MOST as usize {
            return end();
        }
        let mut bytes = vec![0u8; len];
        if stream.read_exact(&mut bytes).is_err() {
            return end();
        }
        if bytes == crate::handover::ask() {
            gateway.store(true, SeqCst);
            handover.asked(n, &reply);
            continue;
        }
        // #3784: a gateway with a directory asks to be told the Souls' wind-down words, now and on each change. They
        // go through a queue of their own that ends with the connection, so the world stops telling an ended one.
        if bytes == ask {
            let (words, told) = channel::<Vec<u8>>();
            let (to, ended) = (reply.clone(), ended.clone());
            std::thread::spawn(move || {
                for f in told {
                    if ended.load(SeqCst) || to.send(f).is_err() {
                        return;
                    }
                }
            });
            if world.events.send(Event::States(words)).is_err() {
                return end();
            }
            continue;
        }
        // #5378: the gateway's word of whose clients are connected; it answers nothing.
        if let Some((rows, whole)) = crate::away::read_frame(&bytes) {
            told.store(true, SeqCst);
            if world.events.send(Event::Presence(n, rows, whole)).is_err() {
                return end();
            }
            continue;
        }
        if !world.arrive(bytes, reply.clone()) {
            return end();
        }
    }
}

fn io(e: std::io::Error) -> Refusal {
    Refusal {
        name: "thread",
        detail: e.to_string(),
    }
}

/// The bodies holding something now (#7756): the current members of each activity (`groups`) its contacts name, while
/// they are not released. Membership alone holds nothing; a released contact stays in the tree for the page, and a
/// contact can outlive its member: neither keeps a body from being stepped aside.
fn actual_holders(tree: &replica::tree::Tree, groups: &[(Id, Vec<Id>)]) -> BTreeSet<Id> {
    let mut holders = BTreeSet::new();
    for (activity, members) in groups {
        if let Some(holds) = engine::holds_on(tree, *activity)
            && holds.phase != sim::activity::carry::grips::RELEASED
        {
            holders.extend(
                holds
                    .holds
                    .iter()
                    .filter_map(|h| members.contains(&h.body).then_some(h.body)),
            );
        }
    }
    holders
}

#[cfg(test)]
mod read_back_tests {
    use super::*;
    use replica::ids::Scope;
    use replica::pose::{Frame, Quat, Support};

    /// FOR-FABLE 8: a restart reads no body row on a link. A body's row on the ground, then its rows up a stair (one
    /// well formed, one not), stand it where the ground row has it.
    #[test]
    fn a_restart_stands_a_body_where_its_last_row_off_a_link_has_it() {
        let id = |n| Id::new(Scope([7; 16]), n).unwrap();
        let (body, link, ground) = (id(1), id(2), id(3));
        let foot = Pose {
            frame: Frame {
                node: ground,
                slot: None,
            },
            position: Vec3::new(1_000_000, 0, 2_000_000),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: ground,
                height: 0,
            },
        };
        let up = Pose {
            position: Vec3::new(1_500_000, 400_000, 2_000_000),
            ..foot
        };
        let bad = Value::Array(vec![
            body.to_value(),
            up.to_value(),
            Value::Array(vec![Value::Uint(1)]),
        ]);
        let rows = vec![
            bodies::row(body, &foot, None),
            bodies::row_on(body, &up, (link, 250_000)),
            bad,
        ];
        assert_eq!(bodies::read_link(&rows[1]), Some((link, 250_000)));
        let v = Value::Map(BTreeMap::from([
            (1, {
                let mut h = vec![replica::ids::SHA2_256, 32];
                h.extend([0; 32]);
                Value::Bytes(h)
            }),
            (2, Value::Array(Vec::new())),
            (BODIES, Value::Array(rows)),
            (TICK, Value::Uint(9)),
        ]));
        let part = Part::read(&replica::encode::encode(&v).unwrap()).unwrap();
        let (mut placed, mut last) = (Placed::new(), None);
        read_back(&part, &mut placed, &mut HeldFrom::new(), &mut last);
        assert_eq!(
            placed.get(&body),
            Some(&(foot, None)),
            "stood at its row off the link"
        );
        assert_eq!(last, Some(9));
    }
}

#[cfg(test)]
mod tests {
    //! I4 (#2687): each `aN_` test is one acceptance box (A1 and A2 are the `act-latency` bench).
    use super::*;
    use crate::checkers::toggles;
    use replica::intents::Fallback;
    use replica::sync::{self, wire};
    use sim::log::{Mem, recover};
    use std::sync::{Condvar, Mutex};

    /// K2 (#3934): a link is named a new id when the edit is lowered, so it is reserved at intake as a place is. Before,
    /// an import's links took ids the live counter then gave again: the next edit was refused `id-duplicate`.
    /// #6893: the answers thread never says the world got past a tick whose records it has not sent. A tick waiting
    /// in the queue holds the clock's mark back until its batch is sent; a batch's own end is passed at once.
    /// #8276: a list's refusal keeps the first's words whole clause by clause, never half an id or half a `next:`.
    #[test]
    fn the_newest_intents_taken_are_kept_only_while_a_list_may_read_them() {
        let id = |n| Id::new(LINEAGE, n).unwrap();
        let mut taken = BTreeMap::from([
            (id(1), (id(10), 5)),
            (id(2), (id(11), 9)),
            (id(3), (id(12), 9)),
        ]);
        // A list blocked at tick 8: what was taken before it goes, and so does a body that left (3).
        keep_taken(&mut taken, Some(8), |b| b != id(3));
        assert_eq!(taken, BTreeMap::from([(id(2), (id(11), 9))]));
        // No list open: nothing is kept.
        keep_taken(&mut taken, None, |_| true);
        assert!(taken.is_empty());
    }

    #[test]
    fn a_lists_refusal_cuts_the_firsts_words_at_a_clause() {
        let r = |name, detail: &str| Refusal {
            name,
            detail: detail.to_owned(),
        };
        let c = |n| Candidate {
            this: Id::new(Scope([0x7c; 16]), n).unwrap(),
            form: "sit".into(),
        };
        let long = format!("{}; next: walk round it", "x".repeat(170));
        let l = Listed {
            next: 3,
            failed: vec![
                (c(1), r(acts::BLOCKED, &long)),
                (c(2), r("place-taken", "")),
                (c(3), r(acts::BLOCKED, "y")),
            ],
            blocked: 0,
        };
        let d = l.refusal().unwrap().detail;
        assert_eq!(
            d,
            format!(
                "{}; then tried sit 7c:2: place-taken, sit 7c:3: walk.blocked",
                "x".repeat(170)
            )
        );
        assert!(d.len() <= replica::intents::DETAIL_MOST);
        // Room enough: every clause.
        let l = Listed {
            next: 2,
            failed: vec![
                (c(1), r(acts::BLOCKED, "a bench; next: go round")),
                (c(2), r("place-taken", "")),
            ],
            blocked: 0,
        };
        assert_eq!(
            l.refusal().unwrap().detail,
            "a bench; next: go round; then tried sit 7c:2: place-taken"
        );
        // One clause longer than the room: cut at a word, saying so.
        let words = "a eden:bench ".repeat(30);
        let l = Listed {
            next: 2,
            failed: vec![
                (c(1), r(acts::BLOCKED, &words)),
                (c(2), r("place-taken", "")),
            ],
            blocked: 0,
        };
        let d = l.refusal().unwrap().detail;
        assert!(d.len() <= replica::intents::DETAIL_MOST, "{d}");
        assert!(d.starts_with("a eden:bench a eden:bench"), "{d}");
        let said = d
            .strip_suffix("…; then tried sit 7c:2: place-taken")
            .expect("cut, then the others");
        assert!(
            words.starts_with(said) && words[said.len()..].starts_with(' '),
            "cut at a word: {d}"
        );
        // No words of its own: the others alone.
        let l = Listed {
            next: 2,
            failed: vec![(c(1), r(acts::BLOCKED, "")), (c(2), r("place-taken", ""))],
            blocked: 0,
        };
        assert_eq!(
            l.refusal().unwrap().detail,
            "then tried sit 7c:2: place-taken"
        );
    }

    #[test]
    fn synced_to_never_passes_a_tick_not_yet_sent() {
        use std::sync::atomic::{AtomicI64, Ordering};
        let tick = |to: Micros| Tick {
            inputs: None,
            record: Some(vec![1]),
            replies: Vec::new(),
            started: None,
            handed: None,
            parts: Vec::new(),
            words: 0,
            bare: Vec::new(),
            ran: None,
            size: 1,
            to: Some(to),
        };
        let progress: SyncedProgress = (
            Arc::new(AtomicI64::new(Micros::MIN)),
            Arc::new(AtomicI64::new(Micros::MIN)),
        );
        let said = || progress.1.load(Ordering::Acquire);
        let (tx, rx) = channel();
        let mut next = None;
        // The clock sent the tick ending at 1.05 s, then raised its mark; the answers thread has not taken it yet.
        tx.send(tick(1_050_000)).unwrap();
        progress.0.store(1_050_000, Ordering::Release);
        pass_progress(&progress, &rx, &mut next, None);
        assert_eq!(
            said(),
            Micros::MIN,
            "a tick in the queue holds the mark back"
        );
        assert!(next.is_some(), "and is kept for the next batch");
        // Its batch sent: its end is said, and with nothing waiting, the clock's mark (no newer tick sent).
        let t = next.take().unwrap();
        pass_progress(&progress, &rx, &mut next, t.to);
        assert_eq!(said(), 1_050_000);
        // Still ticks with no record (none sent): the clock's mark is passed once no tick waits.
        progress.0.store(1_200_000, Ordering::Release);
        pass_progress(&progress, &rx, &mut next, None);
        assert_eq!(said(), 1_200_000);
        // A tick sent while a batch was on the disk: the batch's end is said, never the clock's past the waiting tick.
        tx.send(tick(1_300_000)).unwrap();
        progress.0.store(1_300_000, Ordering::Release);
        pass_progress(&progress, &rx, &mut next, Some(1_250_000));
        assert_eq!(said(), 1_250_000);
        assert_eq!(next.as_ref().and_then(|t| t.to), Some(1_300_000));
    }

    #[test]
    fn live_joint_ids_allow_either_order_but_never_the_next_intent() {
        use replica::edit::{Op, Ref, Spot};
        use replica::pose::{Quat, Support, Vec3};
        let w = toggles::World::build(1, 0, 0);
        let boot = w.replica.header().kinds[0].clone();
        let root = w.replica.tree().node(w.replica.tree().root()).unwrap().id();
        let live = Name::new("atelier:span").unwrap();
        let place = |name, kind, parent, slot| Op::Place {
            name,
            kind,
            parent,
            at: Spot {
                slot,
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::None,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        let batch = |parent: Name, a: Name, b: Name| Edit {
            intent: Id::new(LINEAGE, 8).unwrap(),
            actor: Actor::Creator(root),
            planned: 0,
            ops: vec![
                place(1, parent, Ref::Node(root), None),
                place(2, a, Ref::New(1), Some(1)),
                place(3, b, Ref::New(1), Some(2)),
            ],
            claim: None,
        };
        let extra = |e: &Edit| crate::edit_joins::live_joint_ids(e, &w.replica);
        assert_eq!(extra(&batch(boot.clone(), boot.clone(), boot.clone())), 0);
        // A persisted parent already has one child. Even many more potential
        // peers cannot grow the checked batch beyond its operation limit.
        let mut persisted = batch(boot.clone(), boot.clone(), boot.clone());
        persisted.ops = vec![place(1, live.clone(), Ref::Node(root), Some(1))];
        assert_eq!(extra(&persisted), 1);
        for n in 2..edit::OPS_MOST as u64 {
            persisted
                .ops
                .push(place(n, live.clone(), Ref::Node(root), Some(n)));
        }
        assert_eq!(extra(&persisted), 1);
        persisted.ops.push(place(
            edit::OPS_MOST as u64,
            live.clone(),
            Ref::Node(root),
            Some(1),
        ));
        assert_eq!(extra(&persisted), 0);
        for mut e in [
            batch(live.clone(), boot.clone(), boot.clone()),
            batch(boot.clone(), live.clone(), boot.clone()),
            batch(boot.clone(), boot.clone(), live.clone()),
        ] {
            assert_eq!(extra(&e), 1);
            // A reopened intent keeps its original number. Its names start at today's cursor.
            let mut next = 80;
            let start = reserve_edit(&e, LINEAGE, &mut next, extra(&e)).unwrap();
            assert_eq!((start.next(), next), (80, 84));
            let link = Op::Link {
                name: 4,
                ty: Name::new("atelier:joint").unwrap(),
                ends: [Ref::New(3), Ref::New(2)],
                owner: replica::world_model::End::First,
                field: 0,
                row: Vec::new(),
                door: None,
                bare: true,
            };
            e.ops.push(link);
            check_reservation(&e, &start, next).unwrap();
            // A changed copy could require one more peer than intake saw.
            e.ops.push(Op::Link {
                name: 5,
                ty: Name::new("atelier:joint").unwrap(),
                ends: [Ref::New(3), Ref::Node(root)],
                owner: replica::world_model::End::First,
                field: 0,
                row: Vec::new(),
                door: None,
                bare: true,
            });
            assert_eq!(
                check_reservation(&e, &start, next).unwrap_err().name,
                "edit.stale"
            );
        }
    }

    #[test]
    fn k2_a_links_id_is_reserved_at_intake() {
        let id = |n| Id::new(Scope([0x42; 16]), n).unwrap();
        let link = edit::Op::Link {
            name: 1,
            ty: Name::new("eden:doorway").unwrap(),
            ends: [edit::Ref::Node(id(2)), edit::Ref::Node(id(3))],
            owner: replica::world_model::End::First,
            field: 22,
            row: Vec::new(),
            door: None,
            bare: false,
        };
        let e = Edit {
            intent: id(9),
            actor: Actor::Creator(id(8)),
            planned: 0,
            ops: vec![link],
            claim: None,
        };
        let mut next = 5;
        reserve_edit(&e, Scope([0x42; 16]), &mut next, 0).unwrap();
        assert_eq!(next, 6, "the link's id is reserved");
        // #5006: a placed building's parts, which the edit checker adds after intake, are reserved with it.
        let mut next = 5;
        reserve_edit(&e, Scope([0x42; 16]), &mut next, 19).unwrap();
        assert_eq!(next, 25, "the link's id and the parts' ids are reserved");
    }

    /// #4117 review (0.132 scaling, #1960): a motion sample whose pose the log's reader refuses fails the tick's
    /// motion part in every build (this runs in release in CI too), so `write_motion` takes its per-sample fallback:
    /// the good sample's part is built and the bad one is refused by the reader's own name, never logged.
    #[test]
    fn a4117_a_bad_motion_pose_takes_the_per_sample_fallback() {
        use replica::pose::{HandOff, Owner};
        let w = toggles::World::build(1, 1, 0);
        let header = w.replica.header().clone();
        let id = |n| Id::new(Scope([0x41; 16]), n).unwrap();
        let sample = |n, slot, support| bodies::Sample {
            audience: Audience::Everyone,
            to: None,
            handoff: HandOff {
                node: id(n),
                at: 50_000,
                from: Owner::Mover,
                to: Owner::Mover,
                pose: Pose {
                    frame: Frame { node: id(1), slot },
                    position: Vec3::new(1_000_000, 0, 2_000_000),
                    orientation: Quat::IDENTITY,
                    support,
                },
                linear: Vec3::new(1_400_000, 0, 0),
                angular: Vec3::ZERO,
            },
        };
        let on_ground = Support::Surface {
            surface: id(1),
            height: 0,
        };
        let good = sample(10, None, on_ground);
        // A pose in a slot that says a surface holds it: the reader's `support-not-slot`.
        let bad = sample(11, Some(1), on_ground);
        let own = |samples: &[bodies::Sample]| {
            Part::of_effects(
                header.hash().to_bytes(),
                motion_effects(&header, 0, 100_000, samples),
            )
        };
        let read = |samples: &[bodies::Sample]| {
            let effects = motion_effects(&header, 0, 100_000, samples);
            let v = Value::Map(BTreeMap::from([
                (1, Value::Bytes(header.hash().to_bytes())),
                (
                    2,
                    Value::Array(effects.iter().map(Effect::to_value).collect()),
                ),
            ]));
            Part::read(&encode(&v).unwrap())
        };
        let both = [good.clone(), bad.clone()];
        let refused = own(&both).expect_err("the tick's part is refused");
        assert_eq!(refused.name, "support-not-slot");
        assert_eq!(
            refused.name,
            read(&both).unwrap_err().name,
            "as the reader refuses it"
        );
        // The fallback: a part per sample; the good one is written, the bad one named.
        assert_eq!(
            own(std::slice::from_ref(&good)),
            read(std::slice::from_ref(&good))
        );
        let fallback = own(std::slice::from_ref(&good)).unwrap();
        assert!(
            fallback
                .effects
                .iter()
                .all(|effect| effect.envelope.at == 100_000)
        );
        let Body::Changes(changes) = &fallback.effects[0].body else {
            panic!("motion changes");
        };
        let Change::Motion(handoff) = &changes[0].change else {
            panic!("the original motion sample");
        };
        assert_eq!(*handoff, good.handoff);
        assert_eq!(handoff.at, 50_000);
        let mut crossing = good.clone();
        crossing.to = Some(good.handoff.pose);
        let transfer = own(&[crossing]).unwrap();
        assert!(
            transfer
                .effects
                .iter()
                .all(|effect| effect.envelope.at == 100_000)
        );
        assert!(matches!(
            transfer.effects[0].body,
            Body::Transfer(TransferRec::Leave { .. })
        ));
        assert!(matches!(
            transfer.effects[1].body,
            Body::Transfer(TransferRec::Arrive { .. })
        ));
        let Body::Changes(changes) = &transfer.effects[2].body else {
            panic!("sample follows the unchanged leave/arrive order");
        };
        assert!(matches!(&changes[0].change, Change::Motion(handoff) if *handoff == good.handoff));
        assert_eq!(
            own(std::slice::from_ref(&bad)).unwrap_err().name,
            "support-not-slot"
        );
    }

    /// #3784: the frame of Souls' words names each by its grant, as the tokens file does, with its word.
    #[test]
    fn a3784_a_states_frame_names_each_soul_by_its_grant() {
        let soul = Id::new(Scope([0x4d; 16]), 3).unwrap();
        let frame = states_frame(&[(soul, "asleep"), (soul, "awake")]);
        let Value::Map(m) = decode(&frame).unwrap().value else {
            panic!("a map")
        };
        let Some(Value::Array(rows)) = m.get(&STATES) else {
            panic!("rows under STATES")
        };
        let grant = format!("soul-{}-3", "4d".repeat(16));
        assert_eq!(
            rows,
            &vec![
                Value::Array(vec![
                    Value::Bytes(grant.clone().into_bytes()),
                    Value::Text(Name::new("asleep").unwrap())
                ]),
                Value::Array(vec![
                    Value::Bytes(grant.into_bytes()),
                    Value::Text(Name::new("awake").unwrap())
                ]),
            ]
        );
    }

    const LINEAGE: Scope = Scope([9; 16]);

    /// A disk in memory whose sync waits while the test holds it.
    #[derive(Clone)]
    struct Held {
        mem: Mem,
        held: Arc<(Mutex<bool>, Condvar)>,
    }

    impl Held {
        fn new(bytes: Vec<u8>) -> Held {
            Held {
                mem: Mem::with(bytes),
                held: Arc::new((Mutex::new(false), Condvar::new())),
            }
        }

        fn hold(&self, on: bool) {
            *self.held.0.lock().unwrap() = on;
            self.held.1.notify_all();
        }

        fn bytes(&self) -> Vec<u8> {
            self.mem.0.lock().unwrap().bytes.clone()
        }
    }

    impl Storage for Held {
        fn append(&mut self, bytes: &[u8]) -> R<()> {
            self.mem.append(bytes)
        }
        fn sync(&mut self) -> R<()> {
            let mut on = self.held.0.lock().unwrap();
            while *on {
                on = self.held.1.wait(on).unwrap();
            }
            drop(on);
            self.mem.sync()
        }
        fn read(&mut self) -> R<Vec<u8>> {
            self.mem.read()
        }
        fn truncate(&mut self, len: u64) -> R<()> {
            self.mem.truncate(len)
        }
    }

    fn world(store: Held, checkers: usize, deadline: Micros) -> (World, Vec<(Id, Id)>) {
        let w = toggles::World::build(1, 4, 0);
        let pairs = w.pairs.clone();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.tick = Duration::from_millis(10);
        cfg.checkers = checkers;
        cfg.deadline = deadline;
        let world = start(w.replica, toggles::rules(), store, cfg).expect("the world starts");
        (world, pairs)
    }

    /// A toggle of the body's own: switch it on, or else off (a fallback).
    fn toggle(body: Id, thing: Id, sequence: u64, expiry: Micros) -> Intent {
        let n = |s: &str| Name::new(s).unwrap();
        Intent {
            actor: Actor::Soul(body),
            verb: n("r2:switch_on"),
            target: Some(Target::Node(thing)),
            parameters: BTreeMap::new(),
            sequence,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry,
            resources: Vec::new(),
            fallbacks: vec![Fallback {
                verb: n("r2:switch_off"),
                target: Some(Target::Node(thing)),
                parameters: BTreeMap::new(),
                resources: Vec::new(),
            }],
            replaces: None,
            body: None,
            reflex: false,
        }
    }

    fn send(w: &World, i: &Intent) -> Receiver<Vec<u8>> {
        let (reply, rx) = channel();
        let bytes = encode(&i.to_value()).unwrap();
        assert!(w.door().arrive(bytes, reply));
        rx
    }

    /// The answer on `rx`. The deadline only stops a hung test: a loaded runner can take seconds per tick.
    fn answer(rx: &Receiver<Vec<u8>>) -> Vec<u8> {
        rx.recv_timeout(Duration::from_secs(30)).expect("an answer")
    }

    /// (kind, field 4, entries) of an answer frame: kind 1 a receipt (intent id, entries), 2 a refusal (reason).
    fn read(frame: &[u8]) -> (u64, Value, Vec<u64>) {
        let Value::Map(m) = decode(frame).unwrap().value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = m.get(&2) else {
            panic!("an answer")
        };
        let entries = match a.get(&5) {
            Some(Value::Array(e)) if a.get(&3) == Some(&Value::Uint(1)) => e
                .iter()
                .map(|v| match v {
                    Value::Uint(n) => *n,
                    _ => panic!("an entry"),
                })
                .collect(),
            _ => Vec::new(),
        };
        match a.get(&3) {
            Some(Value::Uint(k)) => (*k, a.get(&4).cloned().unwrap(), entries),
            other => panic!("a kind: {other:?}"),
        }
    }

    /// A frame without its times (O4's field 3): the answer as logged.
    fn bare(frame: &[u8]) -> Vec<u8> {
        let Value::Map(mut m) = decode(frame).unwrap().value else {
            panic!("a frame")
        };
        assert!(
            m.remove(&replica::intents::ANSWER_TIMES).is_some(),
            "a frame with its times"
        );
        encode(&Value::Map(m)).unwrap()
    }

    fn reason(frame: &[u8]) -> String {
        match read(frame) {
            (2, Value::Text(t), _) => t.as_str().to_owned(),
            other => panic!("a refusal, not {other:?}"),
        }
    }

    /// The log's entries caused by intent `id`, by sequence.
    fn caused(log: &[u8], id: Id) -> Vec<u64> {
        recover(log)
            .unwrap()
            .records
            .iter()
            .filter(|r| !recorder::is_input(r))
            .flat_map(|r| Part::read(r).unwrap().effects)
            .filter(|e| e.envelope.cause == Cause::Intent(id))
            .map(|e| e.envelope.sequence)
            .collect()
    }

    #[test]
    fn a3_no_answer_leaves_before_its_ticks_sync() {
        let store = Held::new(Vec::new());
        let (w, pairs) = world(store.clone(), 2, 10_000_000);
        store.hold(true);
        let rx = send(&w, &toggle(pairs[0].0, pairs[0].1, 1, now() + 60_000_000));
        assert!(
            rx.recv_timeout(Duration::from_millis(300)).is_err(),
            "no answer while the tick's sync is held"
        );
        store.hold(false);
        let (kind, id, entries) = read(&answer(&rx));
        assert_eq!(kind, 1, "a receipt once the sync returns");
        w.stop();
        let id = replica::effects::read_id(&id).unwrap();
        assert!(!entries.is_empty());
        assert_eq!(
            caused(&store.bytes(), id),
            entries,
            "the receipt names the log's entries"
        );
    }

    /// Catch-up owes more time on every reading, but complete ticks still give FIFO events a turn.
    #[test]
    fn a5995_overrun_services_expired_arrivals_and_stop_before_catching_up() {
        use std::sync::{
            Barrier,
            atomic::{AtomicUsize, Ordering},
        };

        const ANCHOR: Micros = 1_000_000;
        const PERIOD: Micros = 50_000;
        const ADVANCES: usize = 32;
        struct OverrunPace {
            startup: bool,
            entered: Option<Sender<()>>,
            gate: Arc<Barrier>,
            advances: Arc<AtomicUsize>,
            at: Micros,
        }
        impl Pace for OverrunPace {
            fn now(&mut self) -> Micros {
                if self.startup {
                    self.startup = false;
                    return self.at;
                }
                if let Some(entered) = self.entered.take() {
                    entered.send(()).unwrap();
                    self.gate.wait();
                } else if self.advances.load(Ordering::SeqCst) < ADVANCES {
                    self.advances.fetch_add(1, Ordering::SeqCst);
                    self.at += 2 * PERIOD;
                }
                self.at
            }
            fn sleep_until(&mut self, _: Micros) {}
        }

        let gate = Arc::new(Barrier::new(2));
        let advances = Arc::new(AtomicUsize::new(0));
        let (entered, ready) = channel();
        let seed = toggles::World::build(1, 1, 0);
        let (body, thing) = seed.pairs[0];
        let store = Held::new(Vec::new());
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.tick = Duration::from_micros(PERIOD as u64);
        cfg.rate = Some((1, 1));
        cfg.clock = Some(Box::new(OverrunPace {
            startup: true,
            entered: Some(entered),
            gate: Arc::clone(&gate),
            advances: Arc::clone(&advances),
            at: ANCHOR,
        }));
        let world = start(seed.replica, toggles::rules(), store.clone(), cfg).unwrap();
        ready.recv_timeout(Duration::from_secs(30)).unwrap();
        let (reply, replies) = channel();
        for sequence in 1..=3 {
            let intent = toggle(body, thing, sequence, 1);
            assert!(
                world
                    .door()
                    .arrive(encode(&intent.to_value()).unwrap(), reply.clone())
            );
        }
        let (done, ran) = channel();
        world.events.send(Event::RunTo { tick: 0, done }).unwrap();
        world.events.send(Event::Stop).unwrap();
        let beat = Arc::clone(&world.beat);
        gate.wait();
        // Join before any behavioral assertion: the finite script lets the old draining loop stop too.
        world.stop();

        let first = ANCHOR / PERIOD;
        assert_eq!(
            ran.try_recv().unwrap().tick,
            first + 3,
            "report follows the fourth completed tick"
        );
        assert_eq!(
            beat.read().0,
            first + 4,
            "Stop follows the fifth completed tick"
        );
        let used = advances.load(Ordering::SeqCst);
        assert!(
            used < ADVANCES,
            "Stop was serviced while the clock still advanced"
        );
        assert!(
            ANCHOR + used as Micros * 2 * PERIOD > (beat.read().0 + 1) * PERIOD,
            "Stop was serviced with ticks still owed"
        );
        let frames: Vec<_> = replies.try_iter().collect();
        assert_eq!(frames.len(), 3, "every queued expired intent is answered");
        for (frame, sequence) in frames.iter().zip(1..=3) {
            assert_eq!(reason(frame), "intent.expired");
            let Value::Map(frame) = decode(frame).unwrap().value else {
                panic!("frame")
            };
            let Some(Value::Map(answer)) = frame.get(&2) else {
                panic!("answer")
            };
            assert_eq!(
                answer.get(&1),
                Some(&Value::Map(
                    [(1, Value::Uint(1)), (2, body.to_value())].into()
                ))
            );
            assert_eq!(
                answer.get(&2),
                Some(&Value::Uint(sequence)),
                "attributed FIFO reply"
            );
        }
        let parts: Vec<_> = recover(&store.bytes())
            .unwrap()
            .records
            .iter()
            .filter(|r| !recorder::is_input(r))
            .map(|r| Part::read(r).unwrap())
            .collect();
        let ticks: Vec<_> = parts
            .iter()
            .filter_map(|p| match p.rest.get(&TICK) {
                Some(Value::Uint(n)) => Some(*n as i64),
                _ => None,
            })
            .collect();
        assert_eq!(
            ticks,
            (first..=first + 3).collect::<Vec<_>>(),
            "consecutive journal ticks; final idle tick needs no record"
        );
        for part in parts {
            let Some(Value::Uint(n)) = part.rest.get(&TICK) else {
                continue;
            };
            for effect in part.effects {
                assert_eq!(
                    effect.envelope.at,
                    *n as Micros * PERIOD,
                    "the unchanged mapped tick start"
                );
            }
        }
    }

    #[test]
    fn a4_a_repeat_gets_its_answer_an_old_one_is_stale_and_an_expiry_leaves_a_gap() {
        let store = Held::new(Vec::new());
        let (w, pairs) = world(store.clone(), 2, 10_000_000);
        let (body, thing) = pairs[1];
        let later = now() + 60_000_000;
        let first = answer(&send(&w, &toggle(body, thing, 1, later)));
        assert_eq!(read(&first).0, 1);
        let again = answer(&send(&w, &toggle(body, thing, 1, later)));
        assert_eq!(
            bare(&again),
            bare(&first),
            "the kept answer (its times are its own)"
        );
        let gone = answer(&send(&w, &toggle(body, thing, 2, 1)));
        assert_eq!(reason(&gone), "intent.expired");
        let next = answer(&send(&w, &toggle(body, thing, 3, later)));
        assert_eq!(read(&next).0, 1, "the gap is accepted");
        for s in 4..=(4 + sim::commit::acts::KEPT as u64) {
            answer(&send(&w, &toggle(body, thing, s, later)));
        }
        let old = answer(&send(&w, &toggle(body, thing, 3, later)));
        assert_eq!(reason(&old), "intent.stale-seq");
        let kept = answer(&send(&w, &toggle(body, thing, 20, later)));
        w.stop();

        // A restart replays the log: the repeat gets the same answer, and a new intent a new id.
        let (w, _) = world(Held::new(store.bytes()), 2, 10_000_000);
        let again = answer(&send(&w, &toggle(body, thing, 20, later)));
        assert_eq!(bare(&again), bare(&kept), "kept across a restart");
        let (k, id, _) = read(&answer(&send(&w, &toggle(body, thing, 21, later))));
        assert_eq!(k, 1);
        assert_ne!(id, read(&kept).1, "an id is never minted twice");
        w.stop();
    }

    #[test]
    fn a5_words_never_reach_the_log() {
        let store = Held::new(Vec::new());
        let (w, pairs) = world(store.clone(), 2, 10_000_000);
        let words = "meet me by the well at noon";
        let mut i = toggle(pairs[2].0, pairs[2].1, 1, now() + 60_000_000);
        let said = Value::Map([(23, Value::Bytes(words.as_bytes().to_vec()))].into());
        i.parameters.insert(1, said);
        // Kept in K16's store and logged by reference (V1b, #3361): the act goes on as any other.
        assert_eq!(read(&answer(&send(&w, &i))).0, 1);
        w.stop();
        let log = store.bytes();
        let records = recover(&log).unwrap().records;
        let refs: Vec<_> = records
            .iter()
            .flat_map(|r| replica::audience::references(&decode(r).unwrap().value))
            .collect();
        assert!(!refs.is_empty(), "the intent is logged with its reference");
        assert!(
            !log.windows(words.len()).any(|b| b == words.as_bytes()),
            "none of the words' bytes are in the log"
        );
    }

    /// #4134: an intent's words are queued and the clock ticks on while their sync is held; its answer and its tick's
    /// records wait for the words, so a sync that never returns leaves the log with no reference to them, and the
    /// failed store halts the answers thread by name ([`Config::halted`]).
    #[test]
    fn a4134_the_clock_ticks_on_while_the_words_sync_is_held() {
        let store = Held::new(Vec::new());
        let text = Mem::default();
        let words_store = Store::open_mem(
            text.clone(),
            Mem::default(),
            Minter::new(words::scope(LINEAGE)),
        )
        .unwrap();
        {
            let mut d = text.0.lock().unwrap();
            d.stall_sync = Some(d.syncs + 1);
        }
        let w = toggles::World::build(1, 4, 0);
        let pairs = w.pairs.clone();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.tick = Duration::from_millis(10);
        cfg.deadline = 10_000_000;
        cfg.text = Some(Arc::new(words_store));
        let (halt, halted) = channel();
        cfg.halted = Some(Box::new(move |why| {
            let _ = halt.send(why);
        }));
        let w = start(w.replica, toggles::rules(), store.clone(), cfg).expect("the world starts");
        let mut i = toggle(pairs[2].0, pairs[2].1, 1, now() + 60_000_000);
        let said = Value::Map([(23, Value::Bytes(b"by the well".to_vec()))].into());
        i.parameters.insert(1, said);
        let rx = send(&w, &i);
        // On the world, not the wall clock (a loaded machine runs fewer 10 ms ticks in a fixed sleep): the words' sync
        // is held, then the clock runs ten more ticks while it is.
        let until = Instant::now() + Duration::from_secs(10);
        let held = || {
            let d = text.0.lock().unwrap();
            d.stall_sync.is_some_and(|n| d.syncs >= n)
        };
        while !held() {
            assert!(Instant::now() < until, "the words' sync is asked for");
            thread::sleep(Duration::from_millis(5));
        }
        let from = w.beat.read().0;
        while w.beat.read().0 < from + 10 {
            assert!(
                Instant::now() < until,
                "the clock ticks on: tick {from} to {}",
                w.beat.read().0
            );
            thread::sleep(Duration::from_millis(5));
        }
        assert!(
            rx.try_recv().is_err(),
            "no answer before its words are on the disk"
        );
        text.0.lock().unwrap().power_cut(0);
        // The failed store ends the answers thread by name, for the process to end (`worldd serve`).
        let why = halted
            .recv_timeout(Duration::from_secs(10))
            .expect("halted");
        assert!(why.starts_with("the text store failed"), "{why}");
        w.stop();
        assert!(
            rx.try_recv().is_err(),
            "words never on the disk are never answered"
        );
        let records = recover(&store.bytes()).unwrap().records;
        assert!(
            records
                .iter()
                .all(|r| replica::audience::references(&decode(r).unwrap().value).is_empty()),
            "the log holds no reference to words a crash lost"
        );
    }

    fn ask(w: &World, m: BTreeMap<u64, Value>) -> BTreeMap<u64, Value> {
        let (reply, rx) = channel();
        let bytes = encode(&Value::Map(m)).unwrap();
        assert!(w.door().arrive(bytes, reply));
        let Value::Map(a) = decode(&answer(&rx)).unwrap().value else {
            panic!("a map")
        };
        a
    }

    /// R5b A1 (#3164), the world's end: a client compares and descends through sync frames alone.
    fn sync_by_frames(w: &World, copy: &mut sync::Copy, place: Id) -> sync::Synced {
        let a = ask(
            w,
            BTreeMap::from([
                (wire::ASK, Value::Uint(1)),
                (wire::IDS, Value::Array(vec![])),
            ]),
        );
        assert_eq!(a.get(&wire::ASK), Some(&Value::Uint(1)));
        let (ids, hashes) = sync::read_hashes(&a).unwrap();
        assert_eq!(ids, vec![place], "granted the place");
        let mut d = copy.compare(&ids, hashes);
        loop {
            let asked = copy.ask(&mut d, wire::RECORDS_MOST);
            if asked.is_empty() {
                return copy.finish(d).unwrap();
            }
            let hs = asked.iter().cloned().map(Value::Bytes).collect();
            let a = ask(
                w,
                BTreeMap::from([
                    (wire::ASK, Value::Uint(2)),
                    (wire::RECORDS, Value::Array(hs)),
                ]),
            );
            copy.take(&mut d, &asked, sync::read_records(&a).unwrap())
                .unwrap();
        }
    }

    #[test]
    fn r5b_a1_answers_sync_requests_for_the_granted_place() {
        let roots = std::env::temp_dir().join(format!("worldd-r5b-roots-{}", std::process::id()));
        let _ = std::fs::remove_file(&roots);
        let built = toggles::World::build(1, 4, 0);
        let (place, pairs) = (built.replica.header().zone, built.pairs.clone());
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.tick = Duration::from_millis(10);
        cfg.roots = Some(File::create(&roots).unwrap());
        let w = start(built.replica, toggles::rules(), Mem::default(), cfg).unwrap();
        let mut copy = sync::Copy::default();
        let first = sync_by_frames(&w, &mut copy, place);
        assert_eq!(
            first.held, 10,
            "the place, its room, four bodies and their four toggles"
        );
        assert_eq!(first.fetched, 10);
        let receipt = answer(&send(
            &w,
            &toggle(pairs[0].0, pairs[0].1, 1, now() + 60_000_000),
        ));
        assert_eq!(read(&receipt).0, 1, "a receipt");
        let s = sync_by_frames(&w, &mut copy, place);
        assert_eq!(
            (s.changed, s.fetched, s.held),
            (1, 3, 10),
            "the place, the room and the one toggle switched"
        );
        let said = std::fs::read_to_string(&roots).unwrap();
        let last = said
            .lines()
            .last()
            .expect("a line for the tick that switched it");
        let hex: String = copy.roots()[&place]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            last.split(' ').nth(1),
            Some(hex.as_str()),
            "the world's hash"
        );
        let refused = ask(
            &w,
            BTreeMap::from([
                (wire::ASK, Value::Uint(3)),
                (wire::RECORDS, Value::Array(vec![Value::Uint(1)])),
            ]),
        );
        assert!(
            matches!(refused.get(&wire::REFUSED), Some(Value::Text(n)) if n.as_str() == "sync-ask")
        );
        let other = Id::new(Scope([9; 16]), 1).unwrap();
        let a = ask(
            &w,
            BTreeMap::from([
                (wire::ASK, Value::Uint(4)),
                (wire::IDS, Value::Array(vec![other.to_value()])),
            ]),
        );
        assert_eq!(sync::read_hashes(&a).unwrap().1, vec![None], "not granted");
        w.stop();
        let _ = std::fs::remove_file(&roots);
    }

    /// World time the hand clock starts at ([`by_hand`]).
    const HAND0: Micros = 1_800_000_000_000_000;

    /// A clock the test moves (#6602): world time stands where the test last set it, so a deadline is reached when
    /// the test says, however slowly the runner goes. The world runs free on it, as on the machine's clock.
    fn by_hand() -> (Arc<Mutex<Micros>>, Box<dyn Pace + Send>) {
        let clock = Arc::new(Mutex::new(HAND0));
        (Arc::clone(&clock), Box::new(Stepped(Arc::clone(&clock))))
    }

    /// Sets the hand clock to `t` and returns once the world has run every tick due by it. A free-running loop runs at
    /// most one tick, then takes one event, so two reports in a row that name the same tick mean none was left due.
    /// An intent sent before a call that leaves the clock where it stood is in hand by its return, and is taken at
    /// the next tick the clock reaches; one sent just before the clock moves may be taken a tick later.
    fn run_until(w: &World, clock: &Mutex<Micros>, t: Micros) {
        *clock.lock().unwrap() = t;
        let report = || {
            let (done, ran) = channel();
            w.events.send(Event::RunTo { tick: 0, done }).unwrap();
            ran.recv_timeout(Duration::from_secs(30))
                .expect("a report")
                .tick
        };
        let mut last = report();
        loop {
            let tick = report();
            if tick == last {
                return;
            }
            last = tick;
        }
    }

    /// Whether `rx` is still without an answer. Only ever a pass on a slow runner, never a false failure: the clock
    /// stands short of the deadline, so an answer here is the world's own.
    fn still_open(rx: &Receiver<Vec<u8>>) -> bool {
        rx.recv_timeout(Duration::from_millis(100)).is_err()
    }

    /// An act no checker answers ends `act.timed-out` at its deadline, by world time (#6602: on a clock the test
    /// moves, so a loaded runner's late ticks neither hurry nor miss it).
    #[test]
    fn an_act_no_checker_answers_ends_timed_out_at_its_deadline() {
        const DEADLINE: Micros = 100_000;
        let (clock, pace) = by_hand();
        let w = toggles::World::build(1, 4, 0);
        let pairs = w.pairs.clone();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.tick = Duration::from_millis(10);
        cfg.checkers = 0;
        cfg.deadline = DEADLINE;
        cfg.clock = Some(pace);
        let world = start(w.replica, toggles::rules(), Held::new(Vec::new()), cfg).unwrap();
        // The start's tick runs first, then the act is taken at the next: after HAND0, by HAND0 + 10 ms.
        run_until(&world, &clock, HAND0);
        let rx = send(
            &world,
            &toggle(pairs[3].0, pairs[3].1, 1, HAND0 + 60_000_000),
        );
        // The clock unmoved: the act is in hand before the next tick can run.
        run_until(&world, &clock, HAND0);
        run_until(&world, &clock, HAND0 + 10_000);
        // Its deadline is after HAND0 + 100 ms: still open there.
        run_until(&world, &clock, HAND0 + DEADLINE);
        assert!(still_open(&rx), "open until its deadline");
        // And by HAND0 + 110 ms: ended at that tick.
        run_until(&world, &clock, HAND0 + DEADLINE + 10_000);
        assert_eq!(reason(&answer(&rx)), TIMED_OUT);
        world.stop();
    }

    /// #8792: the heartbeat of a world whose clock thread still loads (held here as it makes its bodies) says the loop
    /// has not begun, so the watchdog counts no stall; from the loop's beginning its time is that beginning's.
    #[test]
    fn a_world_loading_its_bodies_has_not_begun_to_tick() {
        let long = Duration::from_secs(30);
        let (held, loading) = channel();
        let (go, release) = channel::<()>();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.bodies = Some(Box::new(move |_: &Placed| {
            held.send(()).unwrap();
            let _ = release.recv();
            Err(Refusal {
                name: "test.no-bodies",
                detail: "held, then none".into(),
            })
        }));
        let w = toggles::World::build(1, 1, 0);
        let world = start(w.replica, toggles::rules(), Held::new(Vec::new()), cfg).unwrap();
        loading.recv_timeout(long).unwrap();
        assert!(!world.beat.begun(), "it loads");
        assert_eq!(world.beat.read().0, -1);
        let loaded = world.real.now_us();
        go.send(()).unwrap();
        let end = Instant::now() + long;
        while !world.beat.begun() {
            assert!(Instant::now() < end, "its loop begins");
            thread::sleep(Duration::from_millis(1));
        }
        let (tick, at) = world.beat.read();
        assert!(
            at >= loaded,
            "tick {tick}: counted from {at}, loaded after {loaded}"
        );
        world.stop();
    }

    /// #8614: an act taken by a clock that is behind keeps its whole open time. The clock is moved 2 s on in one step,
    /// as a slow start or a held clock thread leaves it, so the owed ticks run back to back, each at its own past
    /// start, and the first of them takes the act. Counted from that tick's start, its deadline was 1.9 s behind the
    /// clock: the catch-up ended it `act.timed-out` at once, before a check off the clock could come back (a creator's
    /// edit sent as a loaded machine's world came up). It is open for its deadline from the newest tick due.
    #[test]
    fn an_act_taken_while_the_clock_catches_up_is_open_for_its_deadline_from_the_newest_tick_due() {
        const DEADLINE: Micros = 100_000;
        const BEHIND: Micros = 2_000_000;
        let (clock, pace) = by_hand();
        let w = toggles::World::build(1, 4, 0);
        let pairs = w.pairs.clone();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.tick = Duration::from_millis(10);
        cfg.checkers = 0;
        cfg.deadline = DEADLINE;
        cfg.clock = Some(pace);
        let world = start(w.replica, toggles::rules(), Held::new(Vec::new()), cfg).unwrap();
        run_until(&world, &clock, HAND0);
        let rx = send(
            &world,
            &toggle(pairs[3].0, pairs[3].1, 1, HAND0 + 60_000_000),
        );
        // The clock unmoved: the act is in hand before the next tick can run.
        run_until(&world, &clock, HAND0);
        // 200 ticks owed at once: the first takes the act, and the rest run past its start by 2 s.
        run_until(&world, &clock, HAND0 + BEHIND);
        assert!(still_open(&rx), "open after the catch-up");
        // The newest tick due as it was taken started at HAND0 + 2 s: open until the tick 100 ms after that one.
        run_until(&world, &clock, HAND0 + BEHIND + DEADLINE - 10_000);
        assert!(still_open(&rx), "open until its deadline");
        run_until(&world, &clock, HAND0 + BEHIND + DEADLINE);
        assert_eq!(reason(&answer(&rx)), TIMED_OUT);
        world.stop();
    }

    /// A hand clock that jumps by itself after a number of reads, so a test says between which two of them it moves.
    struct Jumps {
        clock: Arc<Mutex<Micros>>,
        /// The reads left before the jump, and where it goes.
        jump: Arc<Mutex<Option<(u32, Micros)>>>,
    }

    impl Pace for Jumps {
        fn now(&mut self) -> Micros {
            let mut jump = self.jump.lock().unwrap();
            match jump.as_mut() {
                Some((0, to)) => {
                    *self.clock.lock().unwrap() = *to;
                    *jump = None;
                }
                Some((left, _)) => *left -= 1,
                None => {}
            }
            *self.clock.lock().unwrap()
        }

        fn sleep_until(&mut self, _: Micros) {}
    }

    /// #8777: #8614's promise holds wherever in its loop the clock thread stands as the clock moves on. The thread is
    /// held with the act in hand, and the clock jumps 2 s after the thread's next 0, 1 or 2 reads of it. The loop once
    /// read how far the clock had got and then, again, which ticks were due: a jump between the two ended the act at
    /// once. Both are one reading now.
    #[test]
    fn an_act_in_hand_as_the_clock_jumps_is_open_after_the_catch_up_whichever_read_sees_the_jump() {
        const BEHIND: Micros = 2_000_000;
        let mut open = Vec::new();
        for reads in 0..3 {
            let clock = Arc::new(Mutex::new(HAND0));
            let jump = Arc::new(Mutex::new(None));
            let w = toggles::World::build(1, 4, 0);
            let pairs = w.pairs.clone();
            let mut cfg = Config::new(LINEAGE, 1);
            cfg.tick = Duration::from_millis(10);
            cfg.checkers = 0;
            cfg.deadline = 100_000;
            cfg.clock = Some(Box::new(Jumps {
                clock: Arc::clone(&clock),
                jump: Arc::clone(&jump),
            }));
            let world = start(w.replica, toggles::rules(), Held::new(Vec::new()), cfg).unwrap();
            run_until(&world, &clock, HAND0);
            let rx = send(
                &world,
                &toggle(pairs[3].0, pairs[3].1, 1, HAND0 + 60_000_000),
            );
            let (held, is_held) = channel();
            let (release, until) = channel();
            world
                .events
                .send(Event::Hold {
                    held,
                    release: until,
                })
                .unwrap();
            // Held behind the act: the thread has taken it, and reads the clock next at the top of its loop.
            is_held.recv().expect("the clock thread held");
            *jump.lock().unwrap() = Some((reads, HAND0 + BEHIND));
            release.send(()).unwrap();
            while jump.lock().unwrap().is_some() {
                thread::yield_now();
            }
            run_until(&world, &clock, HAND0 + BEHIND);
            let is_open = still_open(&rx);
            println!(
                "#8777: the clock jumped after {reads} reads: open after the catch-up: {is_open}"
            );
            open.push(is_open);
            world.stop();
        }
        assert_eq!(
            open, [true; 3],
            "open after the catch-up, by the reads before the jump"
        );
    }

    /// The creators whose worlds' edit checkers hold each job before checking it (#6285): an edit whose check cannot
    /// finish. Keyed by the creator, so no other test's checker is held.
    static HELD: Mutex<BTreeSet<Id>> = Mutex::new(BTreeSet::new());

    /// Whether the edit checker of `creator`'s world holds its jobs ([`HELD`]).
    pub(super) fn held(creator: Id) -> bool {
        HELD.lock()
            .unwrap_or_else(|p| p.into_inner())
            .contains(&creator)
    }

    /// How many checked edits the edit checker of each creator's world has put on its clock's queue (#8670), and the
    /// word that one more was. Keyed by the creator, so a test reads its own world's alone.
    static SENT: (Mutex<BTreeMap<Id, u64>>, Condvar) =
        (Mutex::new(BTreeMap::new()), Condvar::new());

    /// The edit checker of `creator`'s world has just put a checked edit on its clock's queue ([`SENT`]).
    pub(super) fn sent(creator: Id) {
        *SENT
            .0
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .entry(creator)
            .or_default() += 1;
        SENT.1.notify_all();
    }

    /// Returns once the edit checker of `creator`'s world has put `n` checked edits on its clock's queue. The bound
    /// only stops a hung test.
    fn sent_wait(creator: Id, n: u64) {
        let (sent, _) = SENT
            .1
            .wait_timeout_while(
                SENT.0.lock().unwrap_or_else(|p| p.into_inner()),
                Duration::from_secs(30),
                |sent| sent.get(&creator).copied().unwrap_or(0) < n,
            )
            .unwrap_or_else(|p| p.into_inner());
        assert!(
            sent.get(&creator).copied().unwrap_or(0) >= n,
            "the checker sent its result"
        );
    }

    /// #6285 A2, on a world whose act deadline is the served 10 s and whose edit checker is held (no check comes
    /// back): a creator's edit is answered `act.timed-out` by 8 s of world time, 2 s inside the 10 s its client waits
    /// (`EDIT_WITHIN`), so the refusal reaches it. At the act's own 10 s the client had stopped listening and the edit
    /// was lost with no reason. An ordinary act (no checker answers it) and a bulk edit (over `INTENT_MOST`, waited
    /// 120 s) stay open past 8 s, to their 10 s. The world runs on a clock the test moves (#6602), so a loaded runner's
    /// late ticks never carry the edit past 10 s.
    #[test]
    fn an_edit_whose_check_is_late_is_answered_while_its_creator_still_waits() {
        use replica::edit::wire::{VERB, parameters};
        use replica::edit::{Op, Ref, Spot};
        let (clock, pace) = by_hand();
        let w = toggles::World::build(1, 4, 0);
        let (body, thing) = w.pairs[0];
        let tree = w.replica.tree();
        let room = tree
            .children(tree.root())
            .and_then(|c| c.first())
            .and_then(|h| tree.node(*h))
            .map(|n| n.id())
            .expect("a room");
        let kinds = toggles::kinds();
        let item = kinds
            .keys()
            .find(|k| k.starts_with("souls:item@"))
            .map(|k| Name::new(k).unwrap())
            .unwrap();
        let creator = Id::new(Scope([0xc6; 16]), 6285).unwrap();
        // Held until the test ends, however it ends: a held checker never lets its world stop.
        struct Release(Id);
        impl Drop for Release {
            fn drop(&mut self) {
                HELD.lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .remove(&self.0);
            }
        }
        HELD.lock().unwrap().insert(creator);
        let release = Release(creator);
        let mut cfg = Config::new(LINEAGE, 1);
        assert_eq!(cfg.deadline, 10_000_000, "the served act deadline");
        cfg.checkers = 0;
        cfg.measures = false;
        cfg.clock = Some(pace);
        cfg.edits = Some(edit::World { creator, kinds });
        let world = start(w.replica, toggles::rules(), Held::new(Vec::new()), cfg).unwrap();
        let edit = |sequence: u64, words: usize| {
            let mut fields = BTreeMap::new();
            if words > 0 {
                fields.insert(900, Value::Bytes(vec![b'w'; words]));
            }
            Intent {
                actor: Actor::Creator(creator),
                verb: Name::new(VERB).unwrap(),
                target: None,
                parameters: parameters(&[Op::Place {
                    name: 1,
                    kind: item.clone(),
                    parent: Ref::Node(room),
                    at: Spot {
                        slot: None,
                        position: Vec3::new(1_000_000, 0, 0),
                        orientation: Quat::IDENTITY,
                        support: Support::None,
                    },
                    audience: Audience::Everyone,
                    fields,
                }]),
                sequence,
                basis: Version {
                    lineage: LINEAGE,
                    zone: Id::new(LINEAGE, 0).unwrap(),
                    epoch: 1,
                    sequence: 0,
                }
                .to_value(),
                expiry: i64::MAX,
                resources: Vec::new(),
                fallbacks: Vec::new(),
                replaces: None,
                body: None,
                reflex: false,
            }
        };
        let (small, bulk) = (edit(1, 0), edit(2, 6_000));
        assert!(encode(&small.to_value()).unwrap().len() as u64 <= INTENT_MOST);
        assert!(encode(&bulk.to_value()).unwrap().len() as u64 > INTENT_MOST);
        // The start's tick runs first, then all three are taken at the next: after HAND0, by HAND0 + its tick.
        let tick = Config::new(LINEAGE, 1).tick.as_micros() as Micros;
        run_until(&world, &clock, HAND0);
        let small = send(&world, &small);
        let bulk = send(&world, &bulk);
        let act = send(&world, &toggle(body, thing, 1, i64::MAX));
        // The clock unmoved: all three are in hand before the next tick can run.
        run_until(&world, &clock, HAND0);
        run_until(&world, &clock, HAND0 + tick);
        // The edit: open to 8 s (its deadline), `act.timed-out` from then and before 10 s, while the other two are
        // still open.
        run_until(&world, &clock, HAND0 + EDIT_ANSWERED_WITHIN);
        assert!(still_open(&small), "the edit is open to its 8 s");
        run_until(&world, &clock, HAND0 + EDIT_ANSWERED_WITHIN + tick);
        assert_eq!(
            reason(&answer(&small)),
            TIMED_OUT,
            "the late edit is refused by name, inside the client's 10 s wait"
        );
        assert!(still_open(&bulk), "the bulk edit is still open");
        assert!(still_open(&act), "the act is still open");
        // The bulk edit and the act: at their 10 s.
        run_until(&world, &clock, HAND0 + 10_000_000);
        assert!(still_open(&bulk), "the bulk edit stays open to its 10 s");
        assert!(still_open(&act), "the act stays open to its 10 s");
        run_until(&world, &clock, HAND0 + 10_000_000 + tick);
        for (what, rx) in [("bulk edit", &bulk), ("act", &act)] {
            assert_eq!(reason(&answer(rx)), TIMED_OUT, "{what}");
        }
        drop(release);
        world.stop();
    }

    // --- #8670: a creator's edit whose check comes back late, in a free run and in its lockstep replay. -----------

    /// What a run of #8670's edit left, read from its log: the edit's answer (a receipt's entries, or a refusal's
    /// name), the tick whose part holds the answer, the last state hash logged and the effects' hash.
    #[derive(Debug, PartialEq)]
    struct LateCheck {
        answer: Result<Vec<u64>, String>,
        answered_at: u64,
        state: Vec<u8>,
        effects: [u8; 32],
    }

    /// The edit's intent as the recorder kept it: the tick that took it and its bytes (the answer row's field 5).
    fn late_check_taken(log: &[u8]) -> (i64, Vec<u8>) {
        let records = recover(log).unwrap().records;
        let ticks: Vec<u64> = recorder::inputs(&records)
            .unwrap()
            .into_iter()
            .filter(|(_, inputs)| inputs.iter().any(|i| matches!(i, Input::Intent { .. })))
            .map(|(tick, _)| tick)
            .collect();
        assert_eq!(ticks.len(), 1, "one intent recorded");
        let (_, _, row) = late_check_row(log);
        (ticks[0] as i64, encode(&row[&5]).unwrap())
    }

    /// The one answer row a #8670 log holds, with its part's tick and state hash.
    fn late_check_row(log: &[u8]) -> (u64, Vec<u8>, BTreeMap<u64, Value>) {
        let mut rows = Vec::new();
        for r in recover(log)
            .unwrap()
            .records
            .iter()
            .filter(|r| !recorder::is_input(r))
        {
            let part = Part::read(r).unwrap();
            let (Some(Value::Uint(tick)), Some(Value::Bytes(state))) =
                (part.rest.get(&TICK), part.rest.get(&STATE))
            else {
                continue;
            };
            if let Some(Value::Array(answered)) = part.rest.get(&ANSWERED) {
                for row in answered {
                    let Value::Map(m) = row else {
                        panic!("an answer row")
                    };
                    rows.push((*tick, state.clone(), m.clone()));
                }
            }
        }
        assert_eq!(rows.len(), 1, "one answer logged");
        rows.remove(0)
    }

    /// The recorder's `Late` inputs in `log`, by tick.
    fn late_inputs(log: &[u8]) -> Vec<(u64, u64)> {
        recorder::inputs(&recover(log).unwrap().records)
            .unwrap()
            .into_iter()
            .flat_map(|(tick, inputs)| {
                inputs.into_iter().filter_map(move |i| match i {
                    Input::Late { due } => Some((tick, due)),
                    _ => None,
                })
            })
            .collect()
    }

    /// The last state hash `log` holds.
    fn late_check_state(log: &[u8]) -> Vec<u8> {
        recover(log)
            .unwrap()
            .records
            .iter()
            .filter(|r| !recorder::is_input(r))
            .filter_map(|r| match Part::read(r).unwrap().rest.get(&STATE) {
                Some(Value::Bytes(b)) => Some(b.clone()),
                _ => None,
            })
            .next_back()
            .expect("a part with a state")
    }

    fn late_check_read(log: &[u8], frame: &[u8]) -> LateCheck {
        let (answered_at, _, row) = late_check_row(log);
        let Some(Value::Bytes(logged)) = row.get(&4) else {
            panic!("the answer row's frame")
        };
        assert_eq!(logged, frame, "the log holds the answer as sent");
        let answer = match read(frame) {
            (1, _, entries) => Ok(entries),
            (2, Value::Text(t), _) => Err(t.as_str().to_owned()),
            other => panic!("an answer, not {other:?}"),
        };
        LateCheck {
            answer,
            answered_at,
            state: late_check_state(log),
            effects: recorder::effect_hash(&recover(log).unwrap().records),
        }
    }

    /// Two Souls' acts taken at one lockstep tick, their checks handed back in the order `back` gives (the test is the
    /// checker pool: the world has none), and the next tick run. The log.
    fn two_acts_checked(back: [usize; 2]) -> Vec<u8> {
        let w = toggles::World::build(1, 2, 0);
        let (pairs, copy, rules) = (w.pairs.clone(), w.replica.frozen(), toggles::rules());
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.checkers = 0;
        let store = Held::new(Vec::new());
        let world = start(w.replica, toggles::rules(), store.clone(), cfg).unwrap();
        let run = |tick| {
            let (done, ran) = channel();
            world.events.send(Event::RunTo { tick, done }).unwrap();
            ran.recv_timeout(Duration::from_secs(30)).unwrap();
        };
        let mut answers = Vec::new();
        for (body, thing) in &pairs[..2] {
            let (reply, rx) = channel();
            let bytes = encode(&toggle(*body, *thing, 1, i64::MAX).to_value()).unwrap();
            let sent = Event::ArrivalAt {
                tick: 1,
                bytes,
                reply,
            };
            world.events.send(sent).unwrap();
            answers.push(rx);
        }
        run(1);
        for k in back {
            // The world's first two intents.
            let (id, (body, thing)) = (k as u64 + 1, pairs[k]);
            let mut act = toggles::toggle(id, body, thing);
            act.cause = Cause::Intent(Id::new(LINEAGE, id).unwrap());
            act.actor = Actor::Soul(body);
            let checks = checkers::check(&copy, &rules, &act);
            let checked = Event::Checked(Box::new((act, checks)));
            world.events.send(checked).unwrap();
        }
        run(2);
        let done: Vec<_> = answers.iter().map(|rx| read(&answer(rx))).collect();
        assert!(done.iter().all(|d| d.0 == 1), "both acts are done");
        assert!(done[0].2 < done[1].2, "the act taken first commits first");
        world.stop();
        store.bytes()
    }

    /// #8788: two acts taken at one tick commit in the order they were taken, whichever of the checker pool's threads
    /// finished first. Before, they committed in the order their checks came back, and two lockstep runs of the same
    /// inputs could write two logs.
    #[test]
    fn i8788_acts_of_one_tick_commit_in_the_order_taken_whichever_check_is_back_first() {
        let (first, second) = (two_acts_checked([0, 1]), two_acts_checked([1, 0]));
        let records = recover(&first).unwrap().records;
        assert!(!records.is_empty(), "the log holds what the acts did");
        assert!(first == second, "the same inputs write the same log");
    }

    /// #8670's world: a room, no bodies, a creator, and that creator's place of one thing in the room. Ticks of 50 ms.
    fn late_check_world(creator: Id) -> (Replica, Config, Intent) {
        use replica::edit::wire::{VERB, parameters};
        use replica::edit::{Op, Ref, Spot};
        let w = toggles::World::build(1, 0, 0);
        let tree = w.replica.tree();
        let room = tree
            .children(tree.root())
            .and_then(|c| c.first())
            .and_then(|h| tree.node(*h))
            .map(|n| n.id())
            .expect("a room");
        let kinds = toggles::kinds();
        let item = kinds
            .keys()
            .find(|k| k.starts_with("souls:item@"))
            .map(|k| Name::new(k).unwrap())
            .unwrap();
        let mut cfg = Config::new(LINEAGE, 1);
        assert_eq!(cfg.deadline, 10_000_000, "the served act deadline");
        cfg.measures = false;
        cfg.edits = Some(edit::World { creator, kinds });
        let place = Intent {
            actor: Actor::Creator(creator),
            verb: Name::new(VERB).unwrap(),
            target: None,
            parameters: parameters(&[Op::Place {
                name: 1,
                kind: item,
                parent: Ref::Node(room),
                at: Spot {
                    slot: None,
                    position: Vec3::new(1_000_000, 0, 0),
                    orientation: Quat::IDENTITY,
                    support: Support::None,
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            }]),
            sequence: 1,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: i64::MAX,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        (w.replica, cfg, place)
    }

    /// The tick #8670's free run takes its edit at: the one after the start's.
    const LATE_CHECK_TAKEN: u64 = 2;

    /// #8670's free run, on a clock the test moves one tick at a time (no tick runs late, so #8614's `Late` input is
    /// never in play), from its start to the tick that takes the creator's place, [`LATE_CHECK_TAKEN`].
    struct LateCheckRun {
        world: World,
        clock: Arc<Mutex<Micros>>,
        store: Held,
        rx: Receiver<Vec<u8>>,
        tick: Micros,
        /// The newest tick the clock was set to.
        at: Micros,
        /// With `hold`, the checker's thread holds the edit's check until this is dropped.
        release: Option<LateCheckRelease>,
    }

    /// Lets the held checker go, however its run ends: a held checker never lets its world stop.
    struct LateCheckRelease(Id);

    impl Drop for LateCheckRelease {
        fn drop(&mut self) {
            HELD.lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&self.0);
        }
    }

    impl LateCheckRun {
        fn start(creator: Id, hold: bool) -> Self {
            let (replica, mut cfg, place) = late_check_world(creator);
            let tick = cfg.tick.as_micros() as Micros;
            // World time from the first tick, so the replay's ticks (lockstep counts from tick 0) start where these do.
            let clock = Arc::new(Mutex::new(tick));
            cfg.clock = Some(Box::new(Stepped(Arc::clone(&clock))));
            let store = Held::new(Vec::new());
            let release = hold.then(|| {
                HELD.lock().unwrap().insert(creator);
                LateCheckRelease(creator)
            });
            let world = start(replica, toggles::rules(), store.clone(), cfg).unwrap();
            // The start's tick (1), then the edit in hand before tick 2 can run, and taken there.
            run_until(&world, &clock, tick);
            let rx = send(&world, &place);
            run_until(&world, &clock, tick);
            let at = LATE_CHECK_TAKEN as Micros;
            run_until(&world, &clock, at * tick);
            LateCheckRun {
                world,
                clock,
                store,
                rx,
                tick,
                at,
                release,
            }
        }

        /// The clock one tick on, and that tick run.
        fn step(&mut self) {
            self.at += 1;
            run_until(&self.world, &self.clock, self.at * self.tick);
        }

        /// The world stopped, and its log.
        fn stop(self) -> Vec<u8> {
            drop(self.release);
            self.world.stop();
            self.store.bytes()
        }
    }

    /// #8670's free run with its check back before the next tick, by order and not by waiting: the clock stands at the
    /// tick that took the edit until the checker has put its result on the clock's queue ([`sent_wait`]) and the clock
    /// thread has answered one report asked after that (the same queue, so the result was read first); only then
    /// does the next tick run. The log and the answer.
    fn late_check_live_at_once(creator: Id) -> (Vec<u8>, Vec<u8>) {
        let mut run = LateCheckRun::start(creator, false);
        sent_wait(creator, 1);
        let (done, ran) = channel();
        run.world
            .events
            .send(Event::RunTo { tick: 0, done })
            .unwrap();
        let ran = ran.recv().unwrap();
        assert_eq!(ran.tick as u64, LATE_CHECK_TAKEN, "the clock stood");
        run.step();
        let frame = answer(&run.rx);
        (run.stop(), frame)
    }

    /// #8670's free run with its check held on the checker's thread until the clock has run `held` more ticks; then
    /// the check is let go and the clock goes on, a tick at a time, until the edit is answered, and `after` ticks
    /// more. The log and the answer.
    fn late_check_live_held(creator: Id, held: i64, after: i64) -> (Vec<u8>, Vec<u8>) {
        let mut run = LateCheckRun::start(creator, true);
        let mut frame = None;
        for _ in 0..held {
            run.step();
            frame = frame.or_else(|| run.rx.try_recv().ok());
        }
        run.release = None;
        // The check let go is given the machine's time to come back before each further tick, more each time, so
        // the clock never carries the edit to its deadline while a slow runner still checks it. A failure bound only.
        let mut wait = Duration::from_millis(5);
        let mut ticks = 0;
        while frame.is_none() {
            ticks += 1;
            assert!(ticks < 100, "the edit is answered");
            thread::sleep(wait);
            wait = (wait * 2).min(Duration::from_millis(500));
            run.step();
            frame = run.rx.try_recv().ok();
        }
        // A check let go after its edit ended may still be on its way back: given the machine's time to arrive, then
        // ticks to be read at.
        if after > 0 {
            thread::sleep(Duration::from_millis(300));
        }
        for _ in 0..after {
            run.step();
        }
        (run.stop(), frame.unwrap())
    }

    /// #8670's free run replayed in lockstep: the recorded intent at the tick that took it, run to `to`.
    fn late_check_replay(creator: Id, log: &[u8], to: i64) -> LateCheck {
        let (replica, mut cfg, _) = late_check_world(creator);
        cfg.lockstep = true;
        cfg.late = late_inputs(log).into_iter().collect();
        let store = Held::new(Vec::new());
        let world = start(replica, toggles::rules(), store.clone(), cfg).unwrap();
        let (tick, bytes) = late_check_taken(log);
        let (reply, rx) = channel();
        world
            .events
            .send(Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
        let (done, ran) = channel();
        world.events.send(Event::RunTo { tick: to, done }).unwrap();
        let ran = ran.recv().unwrap();
        let frame = answer(&rx);
        world.stop();
        let mut replayed = late_check_read(&store.bytes(), &frame);
        // The state the replay stands in at `to`, the tick the free run's log ends at.
        replayed.state = ran.state.to_vec();
        replayed
    }

    /// The last tick `log` holds a part of.
    fn late_check_last(log: &[u8]) -> i64 {
        recover(log)
            .unwrap()
            .records
            .iter()
            .filter(|r| !recorder::is_input(r))
            .filter_map(|r| match Part::read(r).unwrap().rest.get(&TICK) {
                Some(Value::Uint(n)) => Some(*n as i64),
                _ => None,
            })
            .next_back()
            .expect("a part with a tick")
    }

    /// A creator no other test's world has ([`HELD`] is keyed by it).
    fn late_check_creator(n: u64) -> Id {
        Id::new(Scope([0xc7; 16]), 8_670_000 + n).unwrap()
    }

    /// What each of #8670's known-limit asserts says when it fails: the limit is gone, and the assert is due a change.
    const KNOWN_LIMIT: &str = "known limit (\"Replay\" in docs/architecture/engine-contract.md): this becomes an \
                               equality with the free run once the recorder keeps the tick a late result was taken at \
                               and what it was checked on";

    /// #8670's control: a free-running world whose edit check is back before the next tick commits the edit at that
    /// tick, as lockstep does, and its recording replayed in lockstep gives the same answer at the same tick, the same
    /// state and the same effects. The check is back by order, never by a wait on the machine
    /// ([`late_check_live_at_once`]): one run, read once.
    #[test]
    fn i8670_an_edit_whose_check_is_back_before_the_next_tick_replays_in_lockstep_the_same() {
        let creator = late_check_creator(0);
        let (log, frame) = late_check_live_at_once(creator);
        let live = late_check_read(&log, &frame);
        println!("#8670 check back at once: free-running {live:?}");
        assert_eq!(
            live.answered_at,
            LATE_CHECK_TAKEN + 1,
            "a check read before the next tick commits its edit at that tick"
        );
        assert!(live.answer.is_ok(), "the edit commits: {:?}", live.answer);
        assert!(late_inputs(&log).is_empty(), "no tick ran late");
        let replayed = late_check_replay(creator, &log, late_check_last(&log));
        println!("#8670 check back at once: replayed {replayed:?}");
        assert_eq!(
            replayed, live,
            "the replay answers the same at the same tick, ends in the same state and writes the same effects"
        );
    }

    /// #8670, a known limit of the recorder as it stands (K12; the design question is #8711), not behaviour to keep:
    /// when a check off the clock comes back is the machine's doing, and a free-running tick that does not find it
    /// back goes on without it; the recorder keeps no input for that, and a lockstep replay waits for every check
    /// before each tick. Here the check of a creator's edit is held for 20 ticks (1 s of world time, well inside the
    /// edit's 8 s): the free run commits the edit after them, the replay at the tick after it took it. The answer
    /// and the end state are the same; the tick, and so the effects written, are not.
    #[test]
    fn i8670_known_limit_an_edit_whose_check_is_back_ticks_late_is_committed_earlier_by_its_lockstep_replay()
     {
        const HELD_TICKS: i64 = 20;
        let creator = late_check_creator(10);
        let (log, frame) = late_check_live_held(creator, HELD_TICKS, 0);
        let live = late_check_read(&log, &frame);
        println!("#8670 check back {HELD_TICKS} ticks late: free-running {live:?}");
        assert!(late_inputs(&log).is_empty(), "no tick ran late");
        assert!(live.answer.is_ok(), "the edit commits: {:?}", live.answer);
        assert!(
            live.answered_at > LATE_CHECK_TAKEN + HELD_TICKS as u64,
            "after the ticks its check was held for: {}",
            live.answered_at
        );
        let replayed = late_check_replay(creator, &log, late_check_last(&log));
        println!("#8670 check back {HELD_TICKS} ticks late: replayed {replayed:?}");
        assert_eq!(replayed.answer, live.answer, "the same answer");
        assert_eq!(replayed.state, live.state, "the same end state");
        assert_eq!(
            replayed.answered_at,
            LATE_CHECK_TAKEN + 1,
            "the replay commits it at the tick after it was taken, not at the free run's; {KNOWN_LIMIT}"
        );
        assert_ne!(
            replayed.effects, live.effects,
            "so its effects differ; {KNOWN_LIMIT}"
        );
    }

    /// #8670, the same known limit past the deadline (#8711), not behaviour to keep: a creator's edit whose check is
    /// not back 8 s of world time after it was taken is refused `act.timed-out` ([`EDIT_ANSWERED_WITHIN`]) and its
    /// check, when it comes, is dropped. No tick ran late (#8614's `Late` input is not in play, and none is
    /// recorded). The recording replayed in lockstep waits for the check and commits the edit at the tick after it
    /// took it: another answer, another end state (the thing placed) and other effects.
    #[test]
    fn i8670_known_limit_an_edit_timed_out_for_its_late_check_is_committed_by_its_lockstep_replay()
    {
        let creator = late_check_creator(20);
        let within =
            (EDIT_ANSWERED_WITHIN / Config::new(LINEAGE, 1).tick.as_micros() as Micros) as u64;
        // Held to the tick past its 8 s; then let go, and five ticks more for the dropped check to be read at.
        let (log, frame) = late_check_live_held(creator, within as i64 + 1, 5);
        let live = late_check_read(&log, &frame);
        println!("#8670 check back after the deadline: free-running {live:?}");
        assert!(late_inputs(&log).is_empty(), "no tick ran late");
        assert_eq!(live.answer, Err(TIMED_OUT.to_owned()));
        assert_eq!(
            live.answered_at,
            LATE_CHECK_TAKEN + within,
            "at the tick 8 s after it was taken"
        );
        assert_eq!(
            late_check_last(&log) as u64,
            live.answered_at,
            "the check dropped afterwards writes nothing"
        );
        let replayed = late_check_replay(creator, &log, late_check_last(&log));
        println!("#8670 check back after the deadline: replayed {replayed:?}");
        assert!(
            matches!(&replayed.answer, Ok(entries) if !entries.is_empty()),
            "the replay commits the edit the free run refused: {:?}; {KNOWN_LIMIT}",
            replayed.answer
        );
        assert_eq!(
            replayed.answered_at,
            LATE_CHECK_TAKEN + 1,
            "at the tick after it was taken; {KNOWN_LIMIT}"
        );
        assert_ne!(
            replayed.state, live.state,
            "another end state; {KNOWN_LIMIT}"
        );
        assert_ne!(
            replayed.effects, live.effects,
            "and other effects; {KNOWN_LIMIT}"
        );
    }

    // --- O4 (#2694): measures. A1 and A3 are the `measures` bench. ---------------------------------------------

    /// The log of `acts` acts sent one at a time, each after the last's answer, with measures on or off. Lockstep
    /// (K18): world time is the ticker's, so two runs log the same bytes.
    fn seeded_log(measures: bool, acts: u64) -> Vec<u8> {
        let store = Held::new(Vec::new());
        let w = toggles::World::build(1, 4, 0);
        let pairs = w.pairs.clone();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.measures = measures;
        cfg.lockstep = true;
        let world =
            start(w.replica, toggles::rules(), store.clone(), cfg).expect("the world starts");
        for s in 1..=acts {
            let (body, thing) = pairs[(s % 4) as usize];
            let rx = send(&world, &toggle(body, thing, s / 4 + 1, 1_000_000_000_000));
            // Taken at the next tick, committed at the one after (its check back in between).
            let (done, ran) = channel();
            world
                .events
                .send(Event::RunTo {
                    tick: 2 * s as i64,
                    done,
                })
                .unwrap();
            ran.recv().unwrap();
            let f = answer(&rx);
            let Value::Map(m) = decode(&f).unwrap().value else {
                panic!("a frame")
            };
            assert_eq!(
                m.contains_key(&replica::intents::ANSWER_TIMES),
                measures,
                "the block rides the answer exactly when measures are on"
            );
            assert_eq!(read(&f).0, 1, "a receipt");
        }
        world.stop();
        store.bytes()
    }

    #[test]
    fn o4_a5_the_log_is_the_same_with_measures_on_and_off() {
        let on = seeded_log(true, 200);
        let off = seeded_log(false, 200);
        assert_eq!(
            recover(&on).unwrap().records.len(),
            400,
            "one input record (K12) and one part per act"
        );
        assert_eq!(
            replica::ids::sha256(&on),
            replica::ids::sha256(&off),
            "the log hash, measures on and off"
        );
    }

    // --- G1b (#3362): edits on K18's loop. -----------------------------------------------------------------------

    /// The log of a creator placing a thing in the room and removing it, and a Soul's refused edit, in lockstep: each
    /// edit taken at one tick and committed at the next (its check back in between). The answers' kinds, in order.
    fn edits_log() -> (Vec<u8>, Vec<u64>) {
        use replica::edit::wire::{VERB, parameters};
        use replica::edit::{Op, Ref, Spot};
        use replica::pose::{Quat, Support, Vec3};
        let store = Held::new(Vec::new());
        let w = toggles::World::build(1, 0, 0);
        let tree = w.replica.tree();
        let room = tree
            .children(tree.root())
            .and_then(|c| c.first())
            .and_then(|h| tree.node(*h))
            .map(|n| n.id())
            .expect("a room");
        let kinds = toggles::kinds();
        let item = kinds
            .keys()
            .find(|k| k.starts_with("souls:item@"))
            .map(|k| Name::new(k).unwrap())
            .unwrap();
        let creator = Id::new(Scope([0xc0; 16]), 1).unwrap();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.measures = false;
        cfg.edits = Some(edit::World { creator, kinds });
        let world = start(w.replica, toggles::rules(), store.clone(), cfg).unwrap();
        let intent = |actor: Actor, sequence: u64, planned: u64, op: Op| Intent {
            actor,
            verb: Name::new(VERB).unwrap(),
            target: None,
            parameters: parameters(&[op]),
            sequence,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: planned,
            }
            .to_value(),
            expiry: i64::MAX,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let place = Op::Place {
            name: 1,
            kind: item,
            parent: Ref::Node(room),
            at: Spot {
                slot: None,
                position: Vec3::new(1_000_000, 0, 0),
                orientation: Quat::IDENTITY,
                support: Support::None,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        let mut kinds_seen = Vec::new();
        let mut run = |i: Intent, tick: i64| {
            let rx = send(&world, &i);
            let (done, ran) = channel();
            world.events.send(Event::RunTo { tick, done }).unwrap();
            ran.recv().unwrap();
            let f = answer(&rx);
            kinds_seen.push(read(&f).0);
            f
        };
        let placed = run(intent(Actor::Creator(creator), 1, 0, place.clone()), 2);
        let Value::Map(m) = decode(&placed).unwrap().value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = m.get(&2) else {
            panic!("an answer")
        };
        let Some(Value::Map(names)) = a.get(&6) else {
            panic!("the receipt's names: {a:?}")
        };
        let thing = replica::effects::read_id(&names[&1]).unwrap();
        let remove = Op::Remove {
            node: Ref::Node(thing),
        };
        // Planned against the version the place's answer gave.
        let Some(Value::Array(v)) = m.get(&1) else {
            panic!("a version")
        };
        let Some(Value::Uint(planned)) = v.get(3) else {
            panic!("a sequence")
        };
        run(intent(Actor::Creator(creator), 2, *planned, remove), 4);
        let soul = Actor::Soul(Id::new(Scope([0xdd; 16]), 1).unwrap());
        run(intent(soul, 1, 0, place), 6);
        world.stop();
        (store.bytes(), kinds_seen)
    }

    /// #3695: a creator's weather is five plain sets on the world node; once committed, E6's weather event follows and
    /// its timer is due at the creator's end. A level over 100 is refused by name and changes nothing.
    #[test]
    fn a_creators_weather_commits_with_e6s_event_and_its_end_on_the_timer() {
        use replica::edit::wire::{VERB, parameters};
        use replica::edit::{Op, Ref};
        use replica::sky::{self, int};
        let store = Held::new(Vec::new());
        let w = toggles::World::build(1, 0, 0);
        let initial = w.replica.frozen();
        let root = w.replica.tree().node(w.replica.tree().root()).unwrap().id();
        let creator = Id::new(Scope([0xc0; 16]), 1).unwrap();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.measures = false;
        cfg.edits = Some(edit::World {
            creator,
            kinds: toggles::kinds(),
        });
        let cal = sky::Calendar {
            day_s: 86_400,
            origin: 0,
            offsets: vec![(0, 0)],
        };
        cfg.sky = Some(sim::daylight::Config::today(cal, 3695));
        let world = start(w.replica, toggles::rules(), store.clone(), cfg).unwrap();
        let until: i64 = 40 * 3_600_000_000;
        let weather = |rain: i64| {
            [
                (
                    sky::F_WEATHER,
                    Value::Text(Name::new("souls:storm").unwrap()),
                ),
                (sky::F_CLOUD, int(100)),
                (sky::F_RAIN, int(rain)),
                (sky::F_WIND, int(80)),
                (sky::F_WEATHER_UNTIL, int(until)),
            ]
            .into_iter()
            .map(|(field, to)| Op::Set {
                node: Ref::Node(root),
                field,
                to,
            })
            .collect::<Vec<_>>()
        };
        let intent = |sequence: u64, planned: u64, ops: &[Op]| Intent {
            actor: Actor::Creator(creator),
            verb: Name::new(VERB).unwrap(),
            target: None,
            parameters: parameters(ops),
            sequence,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: planned,
            }
            .to_value(),
            expiry: i64::MAX,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        // (kind, reason, the version the answer gives)
        let run = |i: Intent, tick: i64| {
            let rx = send(&world, &i);
            let (done, ran) = channel();
            world.events.send(Event::RunTo { tick, done }).unwrap();
            ran.recv().unwrap();
            let f = answer(&rx);
            let Value::Map(m) = decode(&f).unwrap().value else {
                panic!("a frame")
            };
            let Some(Value::Array(v)) = m.get(&1) else {
                panic!("a version")
            };
            let Some(Value::Uint(version)) = v.get(3) else {
                panic!("a sequence")
            };
            let (kind, reason, _) = read(&f);
            (kind, reason, *version)
        };
        // The sky's first start wrote the world node after version 0: planned before it, the batch is stale.
        let (kind, reason, now) = run(intent(1, 0, &weather(90)), 2);
        assert_eq!(
            (kind, reason),
            (2, Value::Text(Name::new("edit.stale").unwrap()))
        );
        let (kind, reason, now) = run(intent(2, now, &weather(101)), 4);
        assert_eq!(kind, 2, "a level of 101 is refused");
        assert_eq!(
            reason,
            Value::Text(Name::new("edit.weather-level").unwrap())
        );
        let (kind, _, _) = run(intent(3, now, &weather(90)), 6);
        assert_eq!(kind, 1, "the storm is set");
        world.stop();
        let mut live = initial;
        let mut events = Vec::new();
        for bytes in recover(&store.bytes()).unwrap().records {
            if !recorder::is_input(&bytes) {
                let part = replica::effects::Part::read(&bytes).unwrap();
                for e in &part.effects {
                    for ev in e.events.iter().flatten() {
                        events.push((e.envelope.actor, ev.name.as_str().to_owned()));
                    }
                }
                live.apply(&part).unwrap();
            }
        }
        let tree = live.tree();
        let node = tree.node(tree.root()).unwrap();
        let f = node.fields();
        assert_eq!(
            f.get(&sky::F_WEATHER),
            Some(&Value::Text(Name::new("souls:storm").unwrap()))
        );
        assert_eq!(f.get(&sky::F_RAIN), Some(&int(90)));
        assert_eq!(
            f.get(&sky::F_WEATHER_NEXT),
            Some(&int(until)),
            "the next change is the creator's end"
        );
        let due: Vec<_> = tree
            .timers()
            .iter()
            .filter(|(_, t)| t.name.as_str() == sky::T_WEATHER)
            .map(|(_, t)| t.due)
            .collect();
        assert_eq!(due, [until], "one weather timer, due at the end");
        assert_eq!(
            events.last().map(|(_, n)| n.as_str()),
            Some(sky::EV_WEATHER),
            "E6's weather event follows the creator's record"
        );
    }

    /// #5073 follow-up: a creator's weather (the panel's Lightning: with a strike) is undone to the weather before it,
    /// through the same served undo the page and the agent send: the kind, its levels and E6's next change as they
    /// were, the creator's end and the strike read as none (0 and [], as T6 has no unset), and E6's weather timer due
    /// where it was. The edit log names the undo (`souls:undone`) and the redo (`souls:redone`) by the creator, and
    /// the redo gives the storm and its end back.
    #[test]
    fn a_creators_weather_is_undone_to_the_weather_before_it_and_redone() {
        use replica::edit::wire::{Asked, VERB, parameters, parameters_of};
        use replica::edit::{Op, Ref};
        use replica::sky::{self, int};
        let store = Held::new(Vec::new());
        let w = toggles::World::build(1, 0, 0);
        let initial = w.replica.frozen();
        let root = w.replica.tree().node(w.replica.tree().root()).unwrap().id();
        let creator = Id::new(Scope([0xc0; 16]), 1).unwrap();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.measures = false;
        cfg.edits = Some(edit::World {
            creator,
            kinds: toggles::kinds(),
        });
        let cal = sky::Calendar {
            day_s: 86_400,
            origin: 0,
            offsets: vec![(0, 0)],
        };
        cfg.sky = Some(sim::daylight::Config::today(cal, 3695));
        // One-second ticks (the longest a tick may be), so the run reaches the weather's next change after the undo.
        cfg.tick = Duration::from_secs(1);
        let tick_us: i64 = 1_000_000;
        let world = start(w.replica, toggles::rules(), store.clone(), cfg).unwrap();
        let until: i64 = 40 * 3_600_000_000;
        let storm: Vec<Op> = [
            (
                sky::F_WEATHER,
                Value::Text(Name::new("souls:storm").unwrap()),
            ),
            (sky::F_CLOUD, int(100)),
            (sky::F_RAIN, int(90)),
            (sky::F_WIND, int(80)),
            (sky::F_WEATHER_UNTIL, int(until)),
            // The panel's Lightning: the storm and one strike, in one batch (#5006 row 13).
            (
                sky::F_STRIKE,
                Value::Array(vec![int(1_000), int(2_000), int(0)]),
            ),
        ]
        .into_iter()
        .map(|(field, to)| Op::Set {
            node: Ref::Node(root),
            field,
            to,
        })
        .collect();
        let intent = |sequence: u64, planned: u64, parameters| Intent {
            actor: Actor::Creator(creator),
            verb: Name::new(VERB).unwrap(),
            target: None,
            parameters,
            sequence,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: planned,
            }
            .to_value(),
            expiry: i64::MAX,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let run = |i: Intent, tick: i64| {
            let rx = send(&world, &i);
            let (done, ran) = channel();
            world.events.send(Event::RunTo { tick, done }).unwrap();
            ran.recv().unwrap();
            let f = answer(&rx);
            let Value::Map(m) = decode(&f).unwrap().value else {
                panic!("a frame")
            };
            let Some(Value::Array(v)) = m.get(&1) else {
                panic!("a version")
            };
            let Some(Value::Uint(version)) = v.get(3) else {
                panic!("a sequence")
            };
            let (kind, reason, _) = read(&f);
            (kind, reason, *version)
        };
        // The sky's first start wrote the world node after version 0: planned before it, the batch is stale.
        let (kind, _, now) = run(intent(1, 0, parameters(&storm)), 2);
        assert_eq!(kind, 2, "stale");
        let (kind, reason, now) = run(intent(2, now, parameters(&storm)), 4);
        assert_eq!(kind, 1, "the storm is set: {reason:?}");
        let (kind, reason, now) = run(intent(3, now, parameters_of(&Asked::Undo)), 6);
        assert_eq!(kind, 1, "the storm is undone: {reason:?}");
        let (kind, reason, now) = run(intent(4, now, parameters_of(&Asked::Redo)), 8);
        assert_eq!(kind, 1, "and redone: {reason:?}");
        let (kind, reason, _) = run(intent(5, now, parameters_of(&Asked::Undo)), 10);
        assert_eq!(kind, 1, "and undone again: {reason:?}");
        // Then the clock runs on past the weather's next change before the storm (read below from the log).
        let run_to = |tick: i64| {
            let (done, ran) = channel();
            world.events.send(Event::RunTo { tick, done }).unwrap();
            ran.recv().unwrap();
        };
        run_to(12 * 3_600_000_000 / tick_us);
        world.stop();
        // The world node's fields and E6's weather timer: before the storm, after its undo, after the redo.
        let at = |live: &Replica| {
            let tree = live.tree();
            let f = tree.node(tree.root()).unwrap().fields().clone();
            let due: Vec<i64> = tree
                .timers()
                .iter()
                .filter(|(_, t)| t.name.as_str() == sky::T_WEATHER)
                .map(|(_, t)| t.due)
                .collect();
            (f, due)
        };
        let mut live = initial;
        let mut snaps = Vec::new();
        let mut log = Vec::new();
        for bytes in recover(&store.bytes()).unwrap().records {
            if recorder::is_input(&bytes) {
                continue;
            }
            let part = replica::effects::Part::read(&bytes).unwrap();
            let named: Vec<(Actor, String, i64)> = part
                .effects
                .iter()
                .flat_map(|e| {
                    e.events.iter().flatten().map(move |ev| {
                        (e.envelope.actor, ev.name.as_str().to_owned(), e.envelope.at)
                    })
                })
                .collect();
            // Snapshots just before the storm's part, the undo's and the redo's (each by the creator).
            if part
                .effects
                .first()
                .is_some_and(|e| e.envelope.actor == Actor::Creator(creator))
            {
                snaps.push(at(&live));
            }
            log.extend(named);
            live.apply(&part).unwrap();
        }
        snaps.push(at(&live));
        let [before, stormy, undone, redone, _] = &snaps[..] else {
            panic!(
                "the storm, its undo and its redo: {} snapshots",
                snaps.len()
            )
        };
        let weather = [
            sky::F_WEATHER,
            sky::F_CLOUD,
            sky::F_RAIN,
            sky::F_WIND,
            sky::F_WEATHER_NEXT,
        ];
        let of = |f: &BTreeMap<u64, Value>| weather.map(|k| f.get(&k).cloned());
        assert_ne!(
            of(&before.0),
            of(&stormy.0),
            "the storm changed the weather"
        );
        assert_eq!(
            of(&undone.0),
            of(&before.0),
            "the undo gives the weather before the storm back"
        );
        assert_eq!(before.0.get(&sky::F_WEATHER_UNTIL), None);
        assert_eq!(
            undone.0.get(&sky::F_WEATHER_UNTIL),
            Some(&Value::Uint(0)),
            "the creator's end reads as none"
        );
        assert_eq!(
            undone.0.get(&sky::F_STRIKE),
            Some(&Value::Array(Vec::new())),
            "no strike"
        );
        let mut same = undone.0.clone();
        same.remove(&sky::F_WEATHER_UNTIL);
        same.remove(&sky::F_STRIKE);
        assert_eq!(same, before.0, "nothing else on the world node moved");
        assert_eq!(undone.1, before.1, "E6's weather timer is due where it was");
        assert_eq!(
            of(&redone.0),
            of(&stormy.0),
            "the redo gives the storm back"
        );
        assert_eq!(redone.0.get(&sky::F_WEATHER_UNTIL), Some(&int(until)));
        assert_eq!(
            redone.1,
            [until],
            "the storm's timer is due at its end again"
        );
        let mine: Vec<&str> = log
            .iter()
            .filter(|(a, ..)| *a == Actor::Creator(creator))
            .map(|(_, n, _)| n.as_str())
            .collect();
        assert!(
            mine.contains(&sim::edit::undo::EV_UNDONE)
                && mine.contains(&sim::edit::undo::EV_REDONE),
            "the edit log names the undo and the redo: {mine:?}"
        );
        let first = |e: &str| mine.iter().position(|n| *n == e);
        assert!(
            first(sim::edit::undo::EV_UNDONE) < first(sim::edit::undo::EV_REDONE),
            "the undo before the redo: {mine:?}"
        );
        // Live, after the second undo: E6's table resumes at the next change it held before the storm, and nothing
        // fires at the storm's end.
        let next = sky::as_int(&before.0[&sky::F_WEATHER_NEXT]).unwrap();
        assert!(
            10 * tick_us < next && next < 12 * 3_600_000_000 && next < until,
            "the run passes the old next change {next} µs, before the storm's end"
        );
        let fires: Vec<i64> = log
            .iter()
            .filter(|(a, n, _)| *a == Actor::World && n == sky::EV_WEATHER)
            .map(|(.., at)| *at)
            .collect();
        assert!(
            fires.contains(&next),
            "the table resumes at {next}: {fires:?}"
        );
        assert!(
            !fires.contains(&until),
            "nothing at the storm's end: {fires:?}"
        );
        let (f, _) = snaps.last().expect("the end");
        assert_ne!(
            f.get(&sky::F_WEATHER),
            Some(&Value::Text(Name::new("souls:storm").unwrap())),
            "no storm"
        );
    }

    /// #5177's review: a second Undo after one that left an unset value. A god claims an area (an edit of the world
    /// node, field 140 new), then sets a storm with Lightning (fields 65 and 69 new). Undo, Undo, Redo, Redo are each admitted,
    /// as the page and the agent send them (`souls:edit` `{5: 1}` / `{5: 2}`): before, the second Undo was refused
    /// `undo.conflict`, since the storm's undo left 65 at `0` and 69 at `[]`. The world node ends as the storm left it.
    #[test]
    fn undo_twice_and_redo_twice_across_a_weather_edit_and_a_claim() {
        use replica::edit::wire::{Asked, VERB, parameters, parameters_of};
        use replica::edit::{Op, Ref};
        use replica::sky::{self, int};
        let store = Held::new(Vec::new());
        let w = toggles::World::build(1, 0, 0);
        let initial = w.replica.frozen();
        let root = w.replica.tree().node(w.replica.tree().root()).unwrap().id();
        let creator = Id::new(Scope([0xc0; 16]), 1).unwrap();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.measures = false;
        cfg.edits = Some(edit::World {
            creator,
            kinds: toggles::kinds(),
        });
        let cal = sky::Calendar {
            day_s: 86_400,
            origin: 0,
            offsets: vec![(0, 0)],
        };
        cfg.sky = Some(sim::daylight::Config::today(cal, 3695));
        let world = start(w.replica, toggles::rules(), store.clone(), cfg).unwrap();
        let set = |field, to| Op::Set {
            node: Ref::Node(root),
            field,
            to,
        };
        let claim = Value::Array(vec![Value::Array(vec![
            Value::Text(Name::new("c:a").unwrap()),
            Value::Text(Name::new("part:a").unwrap()),
            Value::Nint(9_999),
            Value::Nint(9_999),
            Value::Uint(10_000),
            Value::Uint(10_000),
        ])]);
        let claimed = vec![set(replica::edit::claims::F_CLAIMS, claim.clone())];
        let storm = vec![
            set(
                sky::F_WEATHER,
                Value::Text(Name::new("souls:storm").unwrap()),
            ),
            set(sky::F_CLOUD, int(100)),
            set(sky::F_RAIN, int(90)),
            set(sky::F_WIND, int(80)),
            set(sky::F_WEATHER_UNTIL, int(40 * 3_600_000_000)),
            set(
                sky::F_STRIKE,
                Value::Array(vec![int(1_000), int(2_000), int(0)]),
            ),
        ];
        let intent = |sequence: u64, planned: u64, parameters| Intent {
            actor: Actor::Creator(creator),
            verb: Name::new(VERB).unwrap(),
            target: None,
            parameters,
            sequence,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: planned,
            }
            .to_value(),
            expiry: i64::MAX,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let mut tick = 0;
        let mut run = |i: Intent| {
            let rx = send(&world, &i);
            let (done, ran) = channel();
            tick += 2;
            world.events.send(Event::RunTo { tick, done }).unwrap();
            ran.recv().unwrap();
            let f = answer(&rx);
            let Value::Map(m) = decode(&f).unwrap().value else {
                panic!("a frame")
            };
            let Some(Value::Array(v)) = m.get(&1) else {
                panic!("a version")
            };
            let Some(Value::Uint(version)) = v.get(3) else {
                panic!("a sequence")
            };
            let (kind, reason, _) = read(&f);
            (kind, reason, *version)
        };
        // The sky's first start wrote the world node after version 0: planned before it, the batch is stale.
        let (kind, _, now) = run(intent(1, 0, parameters(&claimed)));
        assert_eq!(kind, 2, "stale");
        let steps = [
            ("the area is claimed", parameters(&claimed)),
            ("the storm is set", parameters(&storm)),
            ("the storm is undone", parameters_of(&Asked::Undo)),
            (
                "the claim is undone, past the storm's unset values",
                parameters_of(&Asked::Undo),
            ),
            ("the claim is redone", parameters_of(&Asked::Redo)),
            ("the storm is redone", parameters_of(&Asked::Redo)),
        ];
        let mut now = now;
        for (n, (what, p)) in steps.into_iter().enumerate() {
            let (kind, reason, v) = run(intent(2 + n as u64, now, p));
            assert_eq!(kind, 1, "{what}: {reason:?}");
            now = v;
        }
        world.stop();
        let mut live = initial;
        let mut roots = Vec::new();
        for bytes in recover(&store.bytes()).unwrap().records {
            if recorder::is_input(&bytes) {
                continue;
            }
            let part = replica::effects::Part::read(&bytes).unwrap();
            live.apply(&part).unwrap();
            if part
                .effects
                .first()
                .is_some_and(|e| e.envelope.actor == Actor::Creator(creator))
            {
                let tree = live.tree();
                roots.push(tree.node(tree.root()).unwrap().fields().clone());
            }
        }
        // The claim, the storm, the two undos and the two redos.
        let [claimed, stormy, _, undone, reclaimed, redone] = &roots[..] else {
            panic!("six creator parts: {}", roots.len())
        };
        let weather = |f: &BTreeMap<u64, Value>| {
            [
                sky::F_WEATHER,
                sky::F_RAIN,
                sky::F_WEATHER_UNTIL,
                sky::F_STRIKE,
                replica::edit::claims::F_CLAIMS,
            ]
            .map(|k| f.get(&k).cloned())
        };
        assert_eq!(
            undone.get(&sky::F_WEATHER),
            claimed.get(&sky::F_WEATHER),
            "both undone: the weather before the storm"
        );
        assert_eq!(undone.get(&sky::F_STRIKE), Some(&Value::Array(Vec::new())));
        assert_eq!(
            undone.get(&replica::edit::claims::F_CLAIMS),
            Some(&Value::Array(Vec::new())),
            "both undone: no claim"
        );
        assert_eq!(
            reclaimed.get(&replica::edit::claims::F_CLAIMS),
            Some(&claim),
            "the claim is back"
        );
        assert_eq!(
            weather(redone),
            weather(stormy),
            "both redone: the storm and the claim are back"
        );
    }

    /// S10c: the clock thread's queue to the edit checker dropped (the clock ended, for any reason, `run_due`'s error
    /// among them) wakes a checker waiting for bodies with no deadline, as in lockstep: refused, never blocked.
    #[test]
    fn s10c_a_checker_waiting_with_no_deadline_wakes_when_the_clocks_queue_drops() {
        let walkers = Arc::new(buildsafe::Moving::default());
        let waiting = {
            let w = Arc::clone(&walkers);
            thread::spawn(move || w.fresh(5, None).is_err())
        };
        let (tx, _rx) = channel();
        let queue = EditQueue {
            tx,
            parts: BTreeMap::new(),
            walkers,
            offered: std::cell::Cell::new(0),
            running: Some(std::cell::Cell::new(5)),
            waiting: std::cell::Cell::new(EDITS_WAITING_MOST),
        };
        // #8788: a full line is empty once the checker's thread is gone.
        assert!(queue.full());
        queue.gone();
        assert!(!queue.full(), "the next edit is refused for the checker");
        thread::sleep(Duration::from_millis(20));
        drop(queue);
        assert!(waiting.join().unwrap(), "woken and refused");
    }

    #[test]
    fn g1b_edits_are_recorded_and_a_lockstep_run_logs_the_same_bytes() {
        let (a, kinds) = edits_log();
        let (b, _) = edits_log();
        assert_eq!(kinds, [1, 1, 2], "place, remove, a Soul's refused edit");
        let records = recover(&a).unwrap().records;
        let verbs: Vec<String> = recorder::inputs(&records)
            .unwrap()
            .into_iter()
            .flat_map(|(_, i)| i)
            .filter_map(|i| match i {
                Input::Intent { verb, .. } => Some(verb.as_str().to_owned()),
                _ => None,
            })
            .collect();
        println!("recorded inputs: {verbs:?}; log {} bytes", a.len());
        assert_eq!(
            verbs, ["souls:edit"; 3],
            "every edit is one of the recorder's inputs"
        );
        assert_eq!(
            replica::ids::sha256(&a),
            replica::ids::sha256(&b),
            "the same edits at the same ticks write the same log"
        );
    }

    /// #8271: a creator's edit marked check only is planned and judged as its edit is and answered as its commit
    /// would answer it (a receipt with no entries and no names), and the log stays byte for byte as
    /// it was: no part, no input record, no answer row. A Soul's check-only edit is refused as its edit is, and logs
    /// nothing either. The same batch sent as an edit then commits, under its own receipt.
    #[test]
    fn a_check_only_edit_is_answered_as_its_commit_would_be_and_logs_nothing() {
        use replica::edit::wire::{VERB, parameters, with_check};
        use replica::edit::{Op, Ref, Spot};
        use replica::pose::{Quat, Support, Vec3};
        let store = Held::new(Vec::new());
        let w = toggles::World::build(1, 0, 0);
        let tree = w.replica.tree();
        let room = tree
            .children(tree.root())
            .and_then(|c| c.first())
            .and_then(|h| tree.node(*h))
            .map(|n| n.id())
            .expect("a room");
        let kinds = toggles::kinds();
        let item = kinds
            .keys()
            .find(|k| k.starts_with("souls:item@"))
            .map(|k| Name::new(k).unwrap())
            .unwrap();
        let creator = Id::new(Scope([0xc8; 16]), 8271).unwrap();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.measures = false;
        cfg.edits = Some(edit::World { creator, kinds });
        let world = start(w.replica, toggles::rules(), store.clone(), cfg).unwrap();
        let place = Op::Place {
            name: 1,
            kind: item,
            parent: Ref::Node(room),
            at: Spot {
                slot: None,
                position: Vec3::new(1_000_000, 0, 0),
                orientation: Quat::IDENTITY,
                support: Support::None,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        let intent = |actor: Actor, sequence: u64, check: bool| Intent {
            actor,
            verb: Name::new(VERB).unwrap(),
            target: None,
            parameters: with_check(parameters(std::slice::from_ref(&place)), check),
            sequence,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: i64::MAX,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let run = |i: Intent, tick: i64| {
            let rx = send(&world, &i);
            let (done, ran) = channel();
            world.events.send(Event::RunTo { tick, done }).unwrap();
            ran.recv().unwrap();
            answer(&rx)
        };
        let (done, ran) = channel();
        world.events.send(Event::RunTo { tick: 1, done }).unwrap();
        ran.recv().unwrap();
        let before = store.bytes();
        // Taken at one tick, judged at the next: the check's answer.
        let checked = run(intent(Actor::Creator(creator), 1, true), 3);
        let (kind, _, entries) = read(&checked);
        assert_eq!(
            kind, 1,
            "a check-only edit the world would take is a receipt"
        );
        assert!(entries.is_empty(), "a check writes no entry");
        let Value::Map(m) = decode(&checked).unwrap().value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = m.get(&2) else {
            panic!("an answer")
        };
        assert!(
            a.get(&6).is_none_or(|n| *n == Value::Map(BTreeMap::new())),
            "a check names no id: {a:?}"
        );
        let soul = Actor::Soul(Id::new(Scope([0xdd; 16]), 1).unwrap());
        let refused = run(intent(soul, 1, true), 5);
        assert_eq!(read(&refused).0, 2, "a Soul's check-only edit is refused");
        assert_eq!(
            read(&refused).1,
            Value::Text(Name::new("edit.not-the-creator").unwrap())
        );
        assert_eq!(
            replica::ids::sha256(&store.bytes()),
            replica::ids::sha256(&before),
            "a check-only edit, taken or refused, leaves the log byte for byte"
        );
        // The same batch as an edit: committed, under a receipt with its entries.
        let placed = run(intent(Actor::Creator(creator), 2, false), 7);
        let (kind, _, entries) = read(&placed);
        assert_eq!(kind, 1, "the edit commits");
        assert!(!entries.is_empty(), "the edit writes its entries");
        assert_ne!(store.bytes(), before, "the edit is logged");
        world.stop();
    }

    /// #8271: a check is not an input, so a world fed back its recorded inputs never sees it. A check, then an edit
    /// that adds a thing: fed back the inputs the log recorded, the world writes the same effects and names the thing
    /// by the same id; restarted from the log, it goes on from the same tree.
    #[test]
    fn a_check_then_an_edit_replays_and_restarts_to_the_same_ids_and_tree() {
        use replica::edit::wire::{VERB, parameters, with_check};
        use replica::edit::{Op, Ref, Spot};
        use replica::pose::{Quat, Support, Vec3};
        let fixture = toggles::World::build(1, 1, 0);
        let tree = fixture.replica.tree();
        let room = tree
            .node(tree.children(tree.root()).unwrap()[0])
            .unwrap()
            .id();
        let kinds = toggles::kinds();
        let item = Name::new(kinds.keys().find(|k| k.starts_with("souls:item@")).unwrap()).unwrap();
        let creator = Id::new(Scope([0xc3; 16]), 1).unwrap();
        let place = |sequence: u64, check: bool| {
            let op = Op::Place {
                name: 1,
                kind: item.clone(),
                parent: Ref::Node(room),
                at: Spot {
                    slot: None,
                    position: Vec3::new(sequence as i64 * 1_000_000, 0, 0),
                    orientation: Quat::IDENTITY,
                    support: Support::None,
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            };
            let i = Intent {
                actor: Actor::Creator(creator),
                verb: Name::new(VERB).unwrap(),
                target: None,
                parameters: with_check(parameters(&[op]), check),
                sequence,
                basis: Version {
                    lineage: LINEAGE,
                    zone: Id::new(LINEAGE, 0).unwrap(),
                    epoch: 1,
                    sequence: 0,
                }
                .to_value(),
                expiry: i64::MAX,
                resources: Vec::new(),
                fallbacks: Vec::new(),
                replaces: None,
                body: None,
                reflex: false,
            };
            encode(&i.to_value()).unwrap()
        };
        let cfg = || {
            let mut cfg = Config::new(LINEAGE, 1);
            cfg.lockstep = true;
            cfg.measures = false;
            cfg.edits = Some(edit::World {
                creator,
                kinds: kinds.clone(),
            });
            cfg
        };
        let execute = |store: Held, script: &[(i64, Vec<u8>)], to: i64| {
            let world = start(
                toggles::World::build(1, 1, 0).replica,
                toggles::rules(),
                store.clone(),
                cfg(),
            )
            .unwrap();
            let answers: Vec<_> = script
                .iter()
                .map(|(tick, bytes)| {
                    let (reply, rx) = channel();
                    world
                        .events
                        .send(Event::ArrivalAt {
                            tick: *tick,
                            bytes: bytes.clone(),
                            reply,
                        })
                        .unwrap();
                    rx
                })
                .collect();
            let (done, ran) = channel();
            world.events.send(Event::RunTo { tick: to, done }).unwrap();
            ran.recv_timeout(Duration::from_secs(30)).unwrap();
            let frames: Vec<_> = answers.iter().map(answer).collect();
            world.stop();
            (store.bytes(), frames)
        };
        let placed = |frame: &[u8]| {
            let Value::Map(mut f) = decode(frame).unwrap().value else {
                panic!("frame")
            };
            let Value::Map(a) = f.remove(&2).unwrap() else {
                panic!("answer")
            };
            let Value::Map(names) = &a[&6] else {
                panic!("names: {a:?}")
            };
            replica::effects::read_id(&names[&1]).unwrap()
        };
        let tree_of = |log: &[u8]| {
            let mut t = toggles::World::build(1, 1, 0).replica.tree().frozen();
            let header = toggles::World::build(1, 1, 0).replica.header().clone();
            sim::checkpoint::replay(&mut t, &header, &recover(log).unwrap().records, 0).unwrap();
            t.to_state()
        };
        // Live: a check at one tick, the edit at a later one.
        let (live, frames) = execute(
            Held::new(Vec::new()),
            &[(1, place(1, true)), (3, place(2, false))],
            5,
        );
        assert_eq!(read(&frames[0]).0, 1, "the check is taken");
        assert_eq!(read(&frames[1]).0, 1, "the edit commits");
        let id = placed(&frames[1]);
        // Fed back what the log recorded: the intents its answer rows logged, at the ticks its inputs name.
        let records = recover(&live).unwrap().records;
        let mut logged = BTreeMap::new();
        for record in records.iter().filter(|r| !recorder::is_input(r)) {
            let part = Part::read(record).unwrap();
            let Some(Value::Array(rows)) = part.rest.get(&ANSWERED) else {
                continue;
            };
            for row in rows {
                let Value::Map(fields) = row else { continue };
                if let (Some(id), Some(input)) = (fields.get(&3), fields.get(&5)) {
                    logged.insert(
                        replica::effects::read_id(id).unwrap(),
                        encode(input).unwrap(),
                    );
                }
            }
        }
        let fed: Vec<_> = recorder::inputs(&records)
            .unwrap()
            .into_iter()
            .flat_map(|(tick, inputs)| {
                inputs
                    .into_iter()
                    .filter_map(|i| match i {
                        Input::Intent { id, .. } => Some((tick as i64, logged[&id].clone())),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(fed.len(), 1, "the log recorded the edit alone");
        let (again, refed) = execute(Held::new(Vec::new()), &fed, 5);
        assert_eq!(placed(&refed[0]), id, "fed back, the thing has its live id");
        assert_eq!(
            recorder::effect_hash(&records),
            recorder::effect_hash(&recover(&again).unwrap().records),
            "fed back, the same effects"
        );
        assert_eq!(tree_of(&again), tree_of(&live), "fed back, the same tree");
        // Restarted from the live log: the same tree, and the next edit's thing a new id.
        let (restarted, next) = execute(Held::new(live.clone()), &[(7, place(3, false))], 9);
        let (refed_on, refed_next) = execute(Held::new(again), &[(7, place(3, false))], 9);
        assert_eq!(
            placed(&next[0]),
            placed(&refed_next[0]),
            "after a restart, the same next id"
        );
        assert!(placed(&next[0]).counter() > id.counter());
        assert_eq!(
            tree_of(&restarted),
            tree_of(&refed_on),
            "after a restart, the same tree"
        );
    }

    /// #3699: a creator's edit may carry words (an event's): the world keeps them in its text store for everyone and
    /// logs their reference, so the edit is taken and no byte of the words reaches the log.
    #[test]
    fn a_creators_edit_keeps_its_words_and_logs_their_reference() {
        use replica::edit::wire::{VERB, parameters};
        use replica::edit::{Op, Ref, Spot};
        use replica::pose::{Quat, Support, Vec3};
        let store = Held::new(Vec::new());
        let w = toggles::World::build(1, 0, 0);
        let tree = w.replica.tree();
        let room = tree
            .children(tree.root())
            .and_then(|c| c.first())
            .and_then(|h| tree.node(*h))
            .map(|n| n.id())
            .expect("a room");
        let kinds = toggles::kinds();
        let item = Name::new(kinds.keys().find(|k| k.starts_with("souls:item@")).unwrap()).unwrap();
        let creator = Id::new(Scope([0xc2; 16]), 1).unwrap();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.measures = false;
        cfg.edits = Some(edit::World { creator, kinds });
        let world = start(w.replica, toggles::rules(), store.clone(), cfg).unwrap();
        const SAID: &[u8] = b"market-on-the-green at nine";
        let place = Op::Place {
            name: 1,
            kind: item,
            parent: Ref::Node(room),
            at: Spot {
                slot: None,
                position: Vec3::new(1_000_000, 0, 0),
                orientation: Quat::IDENTITY,
                support: Support::None,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::from([(
                30,
                Value::Map(BTreeMap::from([(
                    words::WORDS,
                    Value::Bytes(SAID.to_vec()),
                )])),
            )]),
        };
        let i = Intent {
            actor: Actor::Creator(creator),
            verb: Name::new(VERB).unwrap(),
            target: None,
            parameters: parameters(&[place]),
            sequence: 1,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: i64::MAX,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let rx = send(&world, &i);
        let (done, ran) = channel();
        world.events.send(Event::RunTo { tick: 2, done }).unwrap();
        ran.recv().unwrap();
        let f = answer(&rx);
        world.stop();
        assert_eq!(read(&f).0, 1, "taken: {:?}", decode(&f).unwrap().value);
        let log = store.bytes();
        assert!(
            !log.windows(SAID.len()).any(|w| w == SAID),
            "no byte of the words in the log"
        );
    }

    /// K18d reservations are taken by recorded intake, independent of checker completion. Interleaved normal
    /// intents and refused edits never reuse those counters; replay and restart preserve published names.
    #[test]
    fn k18d_reservations_interleave_record_replay_and_recover_without_aliasing() {
        use replica::edit::wire::{VERB, parameters};
        use replica::edit::{Op, Ref, Spot};
        use replica::pose::{Quat, Support, Vec3};
        let fixture = toggles::World::build(1, 1, 0);
        let room = fixture
            .replica
            .tree()
            .children(fixture.replica.tree().root())
            .unwrap()[0];
        let room = fixture.replica.tree().node(room).unwrap().id();
        let kinds = toggles::kinds();
        let item = Name::new(kinds.keys().find(|k| k.starts_with("souls:item@")).unwrap()).unwrap();
        let creator = Id::new(Scope([0xc1; 16]), 1).unwrap();
        let place = |actor, sequence| Intent {
            actor,
            verb: Name::new(VERB).unwrap(),
            target: None,
            parameters: parameters(&[Op::Place {
                name: 1,
                kind: item.clone(),
                parent: Ref::Node(room),
                at: Spot {
                    slot: None,
                    position: Vec3::new(sequence as i64 * 1_000_000, 0, 0),
                    orientation: Quat::IDENTITY,
                    support: Support::None,
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            }]),
            sequence,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: i64::MAX,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let cfg = || {
            let mut cfg = Config::new(LINEAGE, 1);
            cfg.lockstep = true;
            cfg.measures = false;
            cfg.edits = Some(edit::World {
                creator,
                kinds: kinds.clone(),
            });
            cfg
        };
        let scripted: Vec<(i64, Vec<u8>)> = vec![
            (
                1,
                encode(&place(Actor::Creator(creator), 1).to_value()).unwrap(),
            ),
            (
                1,
                encode(&toggle(fixture.pairs[0].0, fixture.pairs[0].1, 1, i64::MAX).to_value())
                    .unwrap(),
            ),
            (
                1,
                encode(
                    &place(Actor::Creator(Id::new(Scope([0xc2; 16]), 1).unwrap()), 1).to_value(),
                )
                .unwrap(),
            ),
            (
                3,
                encode(&place(Actor::Creator(creator), 2).to_value()).unwrap(),
            ),
        ];
        let execute = |script: &[(i64, Vec<u8>)]| {
            let store = Held::new(Vec::new());
            let world = start(
                toggles::World::build(1, 1, 0).replica,
                toggles::rules(),
                store.clone(),
                cfg(),
            )
            .unwrap();
            let answers: Vec<_> = script
                .iter()
                .map(|(tick, bytes)| {
                    let (reply, rx) = channel();
                    world
                        .events
                        .send(Event::ArrivalAt {
                            tick: *tick,
                            bytes: bytes.clone(),
                            reply,
                        })
                        .unwrap();
                    rx
                })
                .collect();
            let (done, ran) = channel();
            world.events.send(Event::RunTo { tick: 5, done }).unwrap();
            ran.recv_timeout(Duration::from_secs(30)).unwrap();
            let frames: Vec<_> = answers.iter().map(answer).collect();
            world.stop();
            (store.bytes(), frames)
        };
        let (logged, frames) = execute(&scripted);
        assert_eq!(
            frames.iter().map(|f| read(f).0).collect::<Vec<_>>(),
            [1, 1, 2, 1]
        );
        let answer_fields = |frame: &[u8]| {
            let Value::Map(mut frame) = decode(frame).unwrap().value else {
                panic!("frame")
            };
            let Value::Map(answer) = frame.remove(&2).unwrap() else {
                panic!("answer")
            };
            answer
        };
        let placed = |frame: &[u8]| {
            let fields = answer_fields(frame);
            let Value::Map(names) = &fields[&6] else {
                panic!("names")
            };
            replica::effects::read_id(&names[&1]).unwrap()
        };
        let first = placed(&frames[0]);
        let second = placed(&frames[3]);
        let normal = replica::effects::read_id(&answer_fields(&frames[1])[&4]).unwrap();
        assert_ne!(
            first, normal,
            "a normal intent cannot consume the in-flight edit's name"
        );
        assert!(
            second.counter() > normal.counter() + 2,
            "the refused edit's intent and reserved name leave distinct counters"
        );
        let records = recover(&logged).unwrap().records;
        let mut input_bytes = BTreeMap::new();
        for record in records.iter().filter(|r| !recorder::is_input(r)) {
            let part = Part::read(record).unwrap();
            let Some(Value::Array(rows)) = part.rest.get(&ANSWERED) else {
                continue;
            };
            for row in rows {
                let Value::Map(fields) = row else { continue };
                if let (Some(id), Some(input)) = (fields.get(&3), fields.get(&5)) {
                    input_bytes.insert(
                        replica::effects::read_id(id).unwrap(),
                        encode(input).unwrap(),
                    );
                }
            }
        }
        let replay: Vec<_> = recorder::inputs(&records)
            .unwrap()
            .into_iter()
            .flat_map(|(tick, inputs)| {
                inputs
                    .into_iter()
                    .filter_map(|input| match input {
                        Input::Intent { id, .. } => Some((tick as i64, input_bytes[&id].clone())),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
        assert_eq!(replay, scripted);
        let (again, replayed) = execute(&replay);
        assert_eq!(
            recorder::effect_hash(&records),
            recorder::effect_hash(&recover(&again).unwrap().records)
        );
        assert_eq!(placed(&replayed[0]), first);
        assert_eq!(placed(&replayed[3]), second);

        let store = Held::new(logged);
        let world = start(
            toggles::World::build(1, 1, 0).replica,
            toggles::rules(),
            store,
            cfg(),
        )
        .unwrap();
        let received = send(&world, &place(Actor::Creator(creator), 3));
        let (done, ran) = channel();
        world.events.send(Event::RunTo { tick: 8, done }).unwrap();
        ran.recv_timeout(Duration::from_secs(30)).unwrap();
        let after = placed(&answer(&received));
        assert!(
            after.counter() > second.counter(),
            "recovery does not reuse a published name"
        );
        world.stop();
        // A doorway's published name is a link, and its retirement must not make that name reusable.
        let fixture = toggles::World::build(1, 1, 0);
        let root = fixture
            .replica
            .tree()
            .node(fixture.replica.tree().root())
            .unwrap()
            .id();
        let link = Id::new(LINEAGE, 9_000).unwrap();
        let store = Held::new(Vec::new());
        let (mut log, _) = sim::log::Log::open(store.clone(), 1).unwrap();
        let mut admitted = fixture.replica.tree().frozen();
        let admitted_rules = replica::tree::Rules {
            kinds: toggles::kinds(),
            ..Default::default()
        };
        for (k, change) in [
            Change::Link {
                link,
                ty: Name::new("souls:tied-to").unwrap(),
                ends: [root, room],
                owner: replica::world_model::End::First,
                audience: Audience::Everyone,
            },
            Change::Unlink { link },
        ]
        .into_iter()
        .enumerate()
        {
            let effect = Effect {
                envelope: Envelope {
                    sequence: fixture.replica.version() + k as u64,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: root,
                },
                body: Body::Changes(vec![ChangeRec {
                    change,
                    rest: BTreeMap::new(),
                }]),
                events: None,
                rest: BTreeMap::new(),
            };
            let bytes = encode(&Value::Map(BTreeMap::from([
                (1, Value::Bytes(fixture.replica.header().hash().to_bytes())),
                (2, Value::Array(vec![effect.to_value()])),
            ])))
            .unwrap();
            // Same canonical T6 link type as the tree fixtures; real entry/kind/endpoint/ownership rules apply.
            admitted
                .commit(
                    fixture.replica.header(),
                    &Part::read(&bytes).unwrap(),
                    &admitted_rules,
                )
                .unwrap();
            let record = log.append(bytes).unwrap();
            log.wait_durable(record).unwrap();
        }
        drop(log);
        let world = start(fixture.replica, toggles::rules(), store, cfg()).unwrap();
        let received = send(&world, &place(Actor::Creator(creator), 1));
        let (done, ran) = channel();
        world.events.send(Event::RunTo { tick: 2, done }).unwrap();
        ran.recv_timeout(Duration::from_secs(30)).unwrap();
        assert!(
            placed(&answer(&received)).counter() > link.counter(),
            "a retired published link name is never minted again after recovery"
        );
        world.stop();
        println!("K18d: reserved place/normal/refusal/replay/restart IDs remain distinct");
    }

    /// `"<name>":{"items":n,"oldest_us":m}` in a health file: (n, m).
    fn queue(health: &str, name: &str) -> (u64, u64) {
        let at = health
            .find(&format!("\"{name}\":{{\"items\":"))
            .expect(name);
        let rest = &health[at + name.len() + 12..];
        let num = |s: &str| {
            s.chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
        };
        let items = num(rest);
        let rest = &rest[rest.find("\"oldest_us\":").unwrap() + 12..];
        (items.parse().unwrap(), num(rest).parse().unwrap())
    }

    /// `"written":n` in a health file: which write of the file it is.
    fn written(health: &str) -> u64 {
        let at = health.find("\"written\":").expect("written") + 10;
        health[at..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .unwrap()
    }

    /// Reads the health file at `path` until `done` holds for it. The deadline only stops a hung test: the health
    /// thread and this one may be starved for seconds on a loaded runner, so no bound here is a measure.
    fn health_until(
        path: &std::path::Path,
        what: &str,
        mut done: impl FnMut(&str) -> bool,
    ) -> String {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            let h = std::fs::read_to_string(path).unwrap_or_default();
            if !h.is_empty() && done(&h) {
                return h;
            }
            assert!(Instant::now() < deadline, "{what} within 30 s: {h}");
            thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn o4_a2_a4_health_shows_phases_and_queues_and_updates_with_the_clock_stuck() {
        let dir = std::env::temp_dir().join(format!("o4-health-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("health.json");
        let w = toggles::World::build(1, 4, 0);
        let pairs = w.pairs.clone();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.health = Some(path.clone());
        // #7594: an act's deadline is world time, and a held clock thread's catch-up runs world time on as fast as it
        // can tick: an act opened then, held longer than its deadline, ends `act.timed-out` unless its check comes
        // back within those few catch-up ticks, which a loaded machine's checker does not. Here an act may stay open
        // until its intent expires, so how long the hold lasts on this machine has no bearing on its answer.
        let open = 600_000_000;
        cfg.deadline = open;
        let world = start(w.replica, toggles::rules(), Held::new(Vec::new()), cfg).unwrap();
        let later = now() + open;
        for s in 1..=20 {
            answer(&send(&world, &toggle(pairs[0].0, pairs[0].1, s, later)));
        }
        // A2: each tick's phases against the budget, and every queue's oldest item, in the first write after the 20
        // answers (the file is written every 2 s; on a loaded runner, later).
        let h = health_until(&path, "a write after the 20 answers", |h| {
            measures::PARTS
                .iter()
                .all(|p| h.contains(&format!("\"{p}\":{{\"count\":20,")))
        });
        assert!(h.contains("\"budget_us\":50000"), "{h}");
        for p in measures::PHASES {
            assert!(h.contains(&format!("\"{p}\":")), "phase {p}: {h}");
        }
        for p in measures::PARTS {
            assert!(
                h.contains(&format!("\"{p}\":{{\"count\":20,")),
                "part {p}: {h}"
            );
        }
        for q in measures::QUEUES {
            assert_eq!(queue(&h, q).0, 0, "queue {q} is empty at rest: {h}");
        }

        // A4: the clock thread held until the test lets it go (#7594: by events, never a length of time, so no machine
        // is too slow for it); the health file keeps coming every 2 s, its arrival waiting and ageing. Stuck is read
        // from the file itself (the arrival still queued: only the clock thread takes it) and the writes are counted
        // by its own `written`, so a starved reader misses none of them and sees no false gap.
        let (held, is_held) = channel();
        let (release, until) = channel();
        world
            .events
            .send(Event::Hold {
                held,
                release: until,
            })
            .unwrap();
        is_held.recv().expect("the clock thread held");
        let rx = send(&world, &toggle(pairs[1].0, pairs[1].1, 1, later));
        // (write, arrivals oldest µs) of each health file read while the arrival waits: three of them, then let go.
        let mut seen: Vec<(u64, u64)> = Vec::new();
        health_until(&path, "three writes while the arrival waits", |h| {
            let (items, oldest) = queue(h, "arrivals");
            if items > 0 && seen.last().is_none_or(|s| s.0 != written(h)) {
                seen.push((written(h), oldest));
            }
            seen.len() >= 3
        });
        eprintln!(
            "o4 a4: health.json writes while the clock thread is held (write, arrivals oldest µs): {seen:?}"
        );
        let every = u64::try_from(measures::EVERY.as_micros()).unwrap();
        for pair in seen.windows(2) {
            assert!(
                pair[1].1 >= pair[0].1 + (pair[1].0 - pair[0].0) * every,
                "every 2 s, the arrival older each time: {seen:?}"
            );
        }
        assert!(seen[2].1 >= 2 * every, "{seen:?}");
        release.send(()).unwrap();
        let got = read(&answer(&rx));
        assert_eq!(got.0, 1, "answered once the clock thread is back: {got:?}");
        health_until(
            &path,
            "the arrival taken once the clock thread is back",
            |h| queue(h, "arrivals").0 == 0,
        );
        world.stop();
        let _ = std::fs::remove_dir_all(&dir);
    }

    // --- E7b (#3516): the clock's mapping on the zone root. ----------------------------------------------------

    /// The mapping the root record of a copy holds.
    fn root_mapping(copy: &sync::Copy, place: Id) -> Option<Mapping> {
        let rec = copy.record(copy.roots().get(&place)?)?;
        let Value::Map(m) = decode(rec).ok()?.value else {
            return None;
        };
        let Some(Value::Map(f)) = m.get(&6) else {
            return None;
        };
        Mapping::from_fields(f)
    }

    /// A lockstep lamps world at `rate`, run to tick `to`, then its root's mapping as a Soul's copy syncs it.
    fn clock_run(store: Held, rate: (i64, i64), to: i64) -> Option<Mapping> {
        let w = toggles::World::build(1, 4, 0);
        let place = w.replica.header().zone;
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.measures = false;
        cfg.rate = Some(rate);
        let world = start(w.replica, toggles::rules(), store, cfg).expect("the world starts");
        let (done, ran) = channel();
        world.events.send(Event::RunTo { tick: to, done }).unwrap();
        ran.recv().unwrap();
        // A Soul's copy: the scope the world grants every actor is the place, the zone's root (`sync_by_frames`).
        let mut copy = sync::Copy::default();
        sync_by_frames(&world, &mut copy, place);
        world.stop();
        root_mapping(&copy, place)
    }

    #[test]
    fn w3b_a_mapped_free_running_fork_ticks_answers_and_restarts_without_a_gap() {
        // A filtered fork retains a world clock far below its real-time anchor and has no logged tick yet.
        struct MappedPace {
            real: Micros,
            zero: std::sync::OnceLock<Instant>,
        }
        impl Pace for MappedPace {
            fn now(&mut self) -> Micros {
                self.real + self.zero.get_or_init(Instant::now).elapsed().as_micros() as Micros
            }
            fn sleep_until(&mut self, _: Micros) {}
        }
        let real = 1_000_000_000_000;
        let first_mapping = Mapping::new(0, real - 1_000_000, 1, 1).unwrap();
        let mapping = Mapping::new(1_000_000, real, 1, 1).unwrap();
        let mappings = [first_mapping, mapping].map(TimeEffect::Mapping);
        let mut seed = toggles::World::build(1, 1, 0);
        let pair = seed.pairs[0];
        let effect = Effect {
            envelope: Envelope {
                sequence: seed.replica.version(),
                at: mapping.world_us,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: seed.replica.header().zone,
            },
            body: Body::Time(mappings.to_vec()),
            events: None,
            rest: Rest::new(),
        };
        let part = Part::read(
            &encode(&Value::Map(BTreeMap::from([
                (1, Value::Bytes(seed.replica.header().hash().to_bytes())),
                (2, Value::Array(vec![effect.to_value()])),
            ])))
            .unwrap(),
        )
        .unwrap();
        seed.replica.apply(&part).unwrap();
        let store = Held::new(Vec::new());
        let mut last_logged = None;
        for restart in 0..2 {
            let mut cfg = Config::new(LINEAGE, 1);
            cfg.measures = true;
            cfg.rate = Some((1, 1));
            cfg.clock = Some(Box::new(MappedPace {
                real: real + restart * 1_000_000,
                zero: std::sync::OnceLock::new(),
            }));
            let world = start(seed.replica.frozen(), toggles::rules(), store.clone(), cfg).unwrap();
            let response = answer(&send(
                &world,
                &toggle(pair.0, pair.1, restart as u64 + 1, 60_000_000),
            ));
            let beat = Arc::clone(&world.beat);
            let measured = Arc::clone(world.measures.as_ref().unwrap());
            world.stop();
            // Joined clock: measures and heartbeat now describe exactly the same completed ticks.
            let beat = beat.read();
            let health = replica::rules::json::parse(&measured.health(0)).unwrap();
            let Some(replica::rules::json::Value::Int(count)) =
                health.get("ticks").and_then(|t| t.get("count"))
            else {
                panic!("actual completed tick count: {health:?}");
            };
            let first = last_logged.map_or(20, |tick| tick + 1);
            assert_eq!(
                *count,
                i128::from(beat.0 - first + 1),
                "every due tick runs, including idle catch-up"
            );
            assert_eq!(read(&response).0, 1, "mapped free-running act is admitted");
            assert!(beat.0 >= 20, "the mapped clock advances: {beat:?}");
            assert!(
                beat.0 <= mapping.world_at(beat.1).unwrap().div_euclid(50_000),
                "heartbeat never precedes its start on the preserved world line: {beat:?}"
            );
            last_logged = recover(&store.bytes())
                .unwrap()
                .records
                .iter()
                .filter(|bytes| !recorder::is_input(bytes))
                .filter_map(|bytes| match Part::read(bytes).unwrap().rest.get(&TICK) {
                    Some(Value::Uint(tick)) => Some(*tick as i64),
                    _ => None,
                })
                .next_back();
            assert!(last_logged.is_some(), "receipt's actual logged tick");
        }
        let mut replay = seed.replica.frozen();
        let mut ticks = Vec::new();
        for bytes in recover(&store.bytes()).unwrap().records {
            if recorder::is_input(&bytes) {
                continue;
            }
            let part = Part::read(&bytes).unwrap();
            if let Some(Value::Uint(tick)) = part.rest.get(&TICK) {
                ticks.push(*tick);
            }
            replay.apply(&part).unwrap();
        }
        assert_eq!(
            ticks.first(),
            Some(&20),
            "first tick is due on the preserved world line"
        );
        assert!(
            ticks.windows(2).all(|w| w[1] > w[0]),
            "persisted ticks increase; idle ticks need no record: {ticks:?}"
        );
        assert_eq!(replay.tree().time(), &mappings);
        let tree = replay.tree();
        assert_eq!(
            Mapping::from_fields(tree.node(tree.root()).unwrap().fields()),
            Some(mapping)
        );
    }

    #[test]
    fn e7b_a1_a3_the_mapping_is_on_the_root_with_its_effect_and_a_replay_gives_the_same() {
        let store = Held::new(Vec::new());
        let first = clock_run(store.clone(), (1, 1), 3);
        assert_eq!(first, Mapping::new(0, 0, 1, 1).ok(), "A1: a first start's");
        // A restart at another rate applies a new mapping, continuous with the last; one at the same rate writes none.
        let store = Held::new(store.bytes());
        let second = clock_run(store.clone(), (2, 1), 6).expect("A1: the new mapping");
        assert_eq!(second.rate(), Mapping::new(0, 0, 2, 1).unwrap().rate());
        let store = Held::new(store.bytes());
        assert_eq!(
            clock_run(store.clone(), (2, 1), 9),
            Some(second),
            "A1: kept"
        );
        let log = store.bytes();
        let parts: Vec<Part> = recover(&log)
            .unwrap()
            .records
            .iter()
            .filter(|r| !recorder::is_input(r))
            .map(|r| Part::read(r).unwrap())
            .collect();
        // A1: each mapping's time effect and the root's fields are in one part.
        let mut written = Vec::new();
        for p in &parts {
            let time: Vec<TimeEffect> = p
                .effects
                .iter()
                .filter_map(|e| match &e.body {
                    Body::Time(t) => Some(t.clone()),
                    _ => None,
                })
                .flatten()
                .collect();
            if time.is_empty() {
                continue;
            }
            let sets = p.effects.iter().any(|e| match &e.body {
                Body::Changes(c) => c.iter().any(|c| {
                    matches!(c.change, Change::Set { field, .. } if field == replica::time::F_CLOCK_WORLD)
                }),
                _ => false,
            });
            assert!(sets, "A1: the fields in the effect's part");
            written.extend(time);
        }
        let want = [first.unwrap(), second].map(TimeEffect::Mapping);
        println!("E7b A1: mappings written {written:?}");
        assert_eq!(written, want, "A1: one effect for each mapping applied");
        // A3: the log replayed onto the world as built gives the same root fields.
        let mut replayed = toggles::World::build(1, 4, 0).replica;
        for p in &parts {
            replayed.apply(p).unwrap();
        }
        let tree = replayed.tree();
        let root = tree.node(tree.root()).unwrap();
        assert_eq!(
            Mapping::from_fields(root.fields()),
            Some(second),
            "A3: the same on replay"
        );
    }

    /// #5619 A4: `walk.stopped-short`'s next reaches the Soul whole (an answer carries at most
    /// [`replica::intents::DETAIL_MOST`] bytes of it), for a stop up to a kilometre short, and names a step that changes
    /// something.
    #[test]
    fn a5619_a4_a_stopped_short_walks_next_is_whole_in_its_answer() {
        let words = stopped_short_detail(999_999, None);
        assert_eq!(
            replica::intents::answer_detail(&words).as_deref(),
            Some(words.as_str()),
            "not cut"
        );
        assert!(
            words.ends_with("next: walk to another point first, or choose another point"),
            "{words}"
        );
    }

    /// A disk whose every sync takes `delay` (slower than a tick, or shared with heavy writers), which a test can
    /// also hold as [`Held`]'s.
    #[derive(Clone)]
    struct Slow {
        disk: Held,
        delay: Duration,
    }

    impl Storage for Slow {
        fn append(&mut self, bytes: &[u8]) -> R<()> {
            self.disk.append(bytes)
        }
        fn sync(&mut self) -> R<()> {
            thread::sleep(self.delay);
            self.disk.sync()
        }
        fn read(&mut self) -> R<Vec<u8>> {
            self.disk.read()
        }
        fn truncate(&mut self, len: u64) -> R<()> {
            self.disk.truncate(len)
        }
    }

    /// The log record each checkpoint on the disk in `dir` holds up to (its name, `ckpt-<record>`), in order.
    fn checkpointed(dir: &std::path::Path) -> Vec<u64> {
        let mut records: Vec<u64> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| {
                e.ok()?
                    .file_name()
                    .to_str()?
                    .strip_prefix("ckpt-")?
                    .parse()
                    .ok()
            })
            .collect();
        records.sort_unstable();
        records
    }

    /// The checkpoints' writer of a world that takes them and is measured.
    fn writer_of(w: &World) -> checkpoint::Progress {
        let m = w.measures.as_ref().expect("measured");
        m.checkpoints.get().expect("takes checkpoints").clone()
    }

    /// The parts a log holds: the ticks a world under load ran, as a tick with no change logs none, so this is at
    /// most the ticks run.
    fn logged_parts(bytes: &[u8]) -> u64 {
        let records = recover(bytes).unwrap().records;
        records.iter().filter(|r| !recorder::is_input(r)).count() as u64
    }

    /// #8770: a world that owes a checkpoint on every tick that logs anything, its start's written. `load` is given
    /// the checkpoints' writer, the log's store and what sends the world one toggle and waits 5 ms. Returns the world,
    /// the store and the checkpoints' folder.
    #[cfg(debug_assertions)]
    fn owing(
        tag: &str,
        load: impl FnOnce(&checkpoint::Progress, &Held, &mut dyn FnMut()),
    ) -> (World, Held, PathBuf) {
        let dir = std::env::temp_dir().join(format!("souls-8770-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let store = Held::new(Vec::new());
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.tick = Duration::from_millis(10);
        cfg.checkpoints = Some((dir.clone(), 1));
        cfg.measures = true;
        let w = toggles::World::build(1, 4, 0);
        let pairs = w.pairs.clone();
        let world = start(w.replica, toggles::rules(), store.clone(), cfg).unwrap();
        let writer = writer_of(&world);
        writer.wait().expect("the start's checkpoint is written");
        let expiry = now() + 60_000_000;
        let (mut sent, mut answers) = (0, Vec::new());
        load(&writer, &store, &mut || {
            let (body, thing) = pairs[sent % pairs.len()];
            let sequence = (sent / pairs.len()) as u64 + 1;
            answers.push(send(&world, &toggle(body, thing, sequence, expiry)));
            sent += 1;
            thread::sleep(Duration::from_millis(5));
        });
        (world, store, dir)
    }

    /// #8770: a checkpoint's write that outlasts every interval of log leaves one checkpoint waiting, never a queue:
    /// the writer held, the world goes on logging ticks and takes no second one; let go, the next one taken holds
    /// every record logged by then (the interval is one byte). Handed over all the same, they queued without limit,
    /// and the one on the disk fell further behind the world for as long as the load lasted.
    #[test]
    #[cfg(debug_assertions)]
    fn w8770_a_world_whose_checkpoint_is_still_being_written_takes_no_second_one() {
        let mut logged = 0;
        let (world, store, dir) = owing("writer", |writer, store, toggle| {
            writer.hold_writer(true);
            let parts = logged_parts(&store.bytes());
            // By ticks logged, not by time: 100 of them, each owing a checkpoint.
            while logged_parts(&store.bytes()) < parts + 100 {
                toggle();
                let s = writer.stats();
                assert!(s.taken - s.written <= 1, "one waits: {s:?}");
            }
            let s = writer.stats();
            assert_eq!(s.taken - s.written, 1, "one is being written: {s:?}");
            assert!(s.held_busy > 0, "and the next waited for it: {s:?}");
            logged = recover(&store.bytes()).unwrap().records.len() as u64;
            writer.hold_writer(false);
            // The next one is owed already: the clock takes it once that write ends, with no more load.
            while writer.stats().taken == s.taken {
                thread::yield_now();
            }
            writer.wait().expect("written");
        });
        let newest = checkpointed(&dir).last().copied().unwrap_or(0);
        world.stop();
        let total = recover(&store.bytes()).unwrap().records.len();
        println!(
            "#8770: {logged} records logged at the release, checkpoint {newest} next, {total} in all"
        );
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(
            newest >= logged,
            "the checkpoint on the disk, {newest}, is behind the {logged} records logged at the release"
        );
    }

    /// #8770: the floor of [`a5739_a_busy_world_on_a_slow_disk_takes_checkpoints`] is missed when the clock never
    /// hands a checkpoint over: none is taken, and none waits for the writer either.
    #[test]
    #[cfg(debug_assertions)]
    fn w8770_a_world_that_never_hands_a_checkpoint_over_misses_the_floor() {
        let (world, _, dir) = owing("hand", |writer, store, toggle| {
            writer.hold_hand(true);
            let (before, parts) = (writer.stats(), logged_parts(&store.bytes()));
            while logged_parts(&store.bytes()) < parts + 100 {
                toggle();
            }
            let (s, ticks) = (writer.stats(), logged_parts(&store.bytes()) - parts);
            let counted = s.taken - before.taken + s.held_busy - before.held_busy;
            println!("#8770: the hand held, {counted} counted in {ticks} ticks");
            assert!(counted < (ticks / 20).max(1), "{counted} in {ticks} ticks");
        });
        world.stop();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// #5739: under steady load on a disk whose sync is slower than a tick, the log is behind at the start of every
    /// tick. A1: checkpoints are still taken, at least one per interval and one sync, or the last is still being written
    /// (#8770: how long that takes is the speed of the machine's own disk). A2: none holds a change the log lacks:
    /// with the sync held, every checkpoint on the disk is within the synced log. Prints the measure (A3): checkpoints
    /// taken under the load, and how many records a restart then reads.
    #[test]
    fn a5739_a_busy_world_on_a_slow_disk_takes_checkpoints() {
        let store = Slow {
            disk: Held::new(Vec::new()),
            delay: Duration::from_millis(30),
        };
        let dir = std::env::temp_dir().join(format!("souls-5739-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let config = |dir: &PathBuf| {
            let mut cfg = Config::new(LINEAGE, 1);
            cfg.tick = Duration::from_millis(10);
            cfg.checkpoints = Some((dir.clone(), 1));
            cfg.measures = true;
            cfg
        };
        let w = toggles::World::build(1, 4, 0);
        let pairs = w.pairs.clone();
        let world = start(w.replica, toggles::rules(), store.clone(), config(&dir))
            .expect("the world starts");
        let writer = writer_of(&world);
        // An open loop, as many agents are: a toggle every 5 ms, each body in turn, none waiting for its answer.
        let expiry = now() + 60_000_000;
        let mut sequence = 0;
        let mut answers = Vec::new();
        let mut load = |secs: f64| {
            let from = Instant::now();
            while from.elapsed() < Duration::from_secs_f64(secs) {
                sequence += 1;
                for &(body, thing) in &pairs {
                    answers.push(send(&world, &toggle(body, thing, sequence, expiry)));
                    thread::sleep(Duration::from_millis(5));
                }
            }
        };
        let before = writer.wait().expect("the start's checkpoint is written");
        let first = checkpointed(&dir).last().copied().unwrap_or(0);
        let parts_before = logged_parts(&store.disk.bytes());
        load(3.0);
        let ticks = logged_parts(&store.disk.bytes()) - parts_before;
        let after = writer.stats();
        let taken = after.taken - before.taken;
        let held_busy = after.held_busy - before.held_busy;

        // A2: the sync held under the same load, every checkpoint on the disk is within what the log has synced.
        store.disk.hold(true);
        load(0.5);
        let synced = {
            let d = store.disk.mem.0.lock().unwrap();
            recover(&d.bytes[..d.durable]).unwrap().records.len() as u64
        };
        let held = checkpointed(&dir);
        store.disk.hold(false);
        load(0.3);
        world.stop();
        let log = store.disk.bytes();
        let recovered = recover(&log).unwrap().records;
        let total = recovered.len() as u64;
        // The state hash the log's last part holds.
        let last = recovered
            .iter()
            .filter(|r| !recorder::is_input(r))
            .filter_map(|r| match Part::read(r).unwrap().rest.get(&STATE) {
                Some(Value::Bytes(b)) => Some(b.clone()),
                _ => None,
            })
            .next_back()
            .expect("a part with a state");
        // A restart from a checkpoint whose log place is before its own record (sealed while the log was behind):
        // in lockstep, so nothing ticks before its state is read.
        let w = toggles::World::build(1, 4, 0);
        let mut cfg = config(&dir);
        cfg.lockstep = true;
        let again = start(w.replica, toggles::rules(), Mem::with(log), cfg)
            .expect("the world starts again");
        let (done, ran) = channel();
        again.events.send(Event::RunTo { tick: 0, done }).unwrap();
        let restarted = ran.recv().unwrap();
        let restart = again.restart.clone();
        println!(
            "#5739: {taken} checkpoints taken in 3 s of load, {held_busy} times one waited for the last to be written, \
             {ticks} ticks logged (a 30 ms sync, a 10 ms tick, one every byte); \
             {total} log records; restart {restart:?}; state hash restarted at tick {} matches the last logged: {}",
            restarted.tick,
            restarted.state.to_vec() == last
        );
        again.stop();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(
            held.iter().all(|&r| r <= synced),
            "a checkpoint past the synced log ({synced} records): {held:?}"
        );
        // A1's floor comes from the ticks the world ran, not the machine's speed (a fixed 40 failed on a slower CI
        // runner with 26). A 30 ms sync is 3 ticks of 10 ms; a checkpoint sealed at a tick's start waits at most two
        // syncs for the log to cover it and is handed at the next tick's start: about 7 ticks. One per 20 ticks
        // leaves room for a loaded machine's late syncs. A tick that found one due and the last still being written
        // counts too (#8770). Before #5739's fix: none.
        let floor = (ticks / 20).max(1);
        assert!(
            taken + held_busy >= floor,
            "{taken} checkpoints, {held_busy} waits for the writer, in {ticks} logged ticks of load (at least {floor})"
        );
        assert!(taken > 0, "a checkpoint is taken under the load");
        let from = restart
            .checkpoint
            .expect("the restart starts from a checkpoint");
        assert!(
            from > first,
            "the restart starts from a checkpoint taken under the load, not checkpoint {first}"
        );
        assert_eq!(
            restart.read,
            total - from,
            "only the records after the checkpoint's own are read"
        );
        assert_eq!(
            restarted.state.to_vec(),
            last,
            "the restarted state hash is the last logged state"
        );
    }
}

/// The world's entry for a still body it stepped aside for a walker whose only way it blocked (0.132 A2-3): the
/// world is its actor, on the body moved, with a `souls:made-way` event naming the body (1), the walker (2), and
/// where it stood and where it is going (3, 4: `[x, y, z]` µm, its node's frame). The steps are its motion.
fn made_way_entry(at: Micros, walker: Id, body: Id, from: Vec3, to: Vec3) -> Effect {
    let point = |p: Vec3| {
        let i = |n: i64| {
            u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
        };
        Value::Array(vec![i(p.x), i(p.y), i(p.z)])
    };
    Effect {
        envelope: Clock::own(body, at),
        body: Body::Changes(Vec::new()),
        events: Some(vec![Named {
            name: name(MADE_WAY),
            fields: BTreeMap::from([
                (1, body.to_value()),
                (2, walker.to_value()),
                (3, point(from)),
                (4, point(to)),
            ]),
            changes: Vec::new(),
            rest: Rest::new(),
        }]),
        rest: Rest::new(),
    }
}

/// The event of a still body the world stepped aside ([`made_way_entry`]).
pub const MADE_WAY: &str = "souls:made-way";

#[cfg(test)]
mod made_way_tests {
    use super::*;

    #[test]
    fn actual_holders_exclude_released_and_stale_contacts_and_plain_members() {
        use sim::activity::carry::grips::{self, Hold, Holds};
        let mut imported = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let activity = imported.nodes["world"];
        let id = |n| Id::new(Scope([0x4c; 16]), n).unwrap();
        let (holder, departed, member) = (id(1), id(2), id(3));
        let groups = vec![(activity, vec![holder, member])];
        assert!(
            actual_holders(&imported.tree, &groups).is_empty(),
            "membership is not holding"
        );
        let header = import_eden::header(activity, &imported.rules).unwrap();
        let mut contacts = Holds {
            load: imported.nodes["building"],
            phase: grips::HELD.into(),
            since: 0,
            until: None,
            holds: [holder, departed]
                .into_iter()
                .map(|body| Hold {
                    body,
                    grip: "test".into(),
                    at: Vec3::ZERO,
                    hands: [Vec3::ZERO; 2],
                })
                .collect(),
        };
        for phase in [grips::HELD, grips::RELEASED, grips::CARRY] {
            contacts.phase = phase.into();
            let mut envelope = Clock::own(activity, 0);
            envelope.sequence = imported.tree.next();
            let effect = Effect {
                envelope,
                body: Body::Changes(recs_of(vec![Change::Set {
                    node: activity,
                    by: None,
                    field: grips::F_GRIPS,
                    to: Value::Map(contacts.fields(activity).unwrap()),
                }])),
                events: None,
                rest: Rest::new(),
            };
            imported
                .tree
                .apply(&header, &part_of(&header, &[effect]).unwrap())
                .unwrap();
            let got = actual_holders(&imported.tree, &groups);
            if phase == grips::RELEASED {
                assert!(
                    got.is_empty(),
                    "release retains contact data but removes protection"
                );
            } else {
                assert_eq!(
                    got,
                    [holder].into(),
                    "stale departed contact and plain member are not holders"
                );
            }
            assert!(
                actual_holders(&imported.tree, &[]).is_empty(),
                "ended activity's contacts are stale"
            );
        }
    }

    /// 0.132 A2-3: the entry for a body the world stepped aside names the world as its actor and cause, is on the
    /// body moved, and its event names the body, the walker it made way for, and where it stood and goes.
    #[test]
    fn a_body_stepped_aside_is_the_worlds_entry() {
        let (walker, body) = (
            Id::new(Scope([0x4a; 16]), 1).unwrap(),
            Id::new(Scope([0x4a; 16]), 2).unwrap(),
        );
        let e = made_way_entry(
            7_000_000,
            walker,
            body,
            Vec3::new(1_000_000, 0, -500_000),
            Vec3::new(1_000_000, 0, 160_000),
        );
        assert_eq!(e.envelope.actor, Actor::World);
        assert_eq!(e.envelope.cause, Cause::World);
        assert_eq!((e.envelope.node, e.envelope.at), (body, 7_000_000));
        let [ev] = e.events.as_deref().expect("an event") else {
            panic!("one event")
        };
        assert_eq!(ev.name.as_str(), MADE_WAY);
        assert_eq!(ev.fields[&1], body.to_value());
        assert_eq!(ev.fields[&2], walker.to_value());
        assert_eq!(
            ev.fields[&3],
            Value::Array(vec![
                Value::Uint(1_000_000),
                Value::Uint(0),
                Value::Nint(499_999)
            ])
        );
    }
}

#[cfg(test)]
mod standing_order_carry_tests {
    use super::*;

    #[test]
    fn another_leg_of_the_same_join_refreshes_the_follow() {
        let leg = engine::Led {
            front: Id::new(Scope([0x73; 16]), 1).unwrap(),
            walk: Id::new(Scope([0x73; 16]), 2).unwrap(),
            turn: None,
            from: 0,
            goal: Some(Vec3::ZERO),
            out: 0,
            out_from: 0,
        };
        assert!(keep_leg(leg, leg, false, true));
        assert!(keep_leg(leg, leg, false, false));
        let farther = engine::Led {
            goal: Some(Vec3::new(1_000_000, 0, 0)),
            ..leg
        };
        assert!(!keep_leg(leg, farther, false, true));
        let turned = engine::Led {
            turn: Some(([0, 0], [1, 0])),
            ..leg
        };
        assert!(!keep_leg(leg, turned, false, true));
        assert!(keep_leg(turned, turned, true, true));
        assert!(!keep_leg(turned, turned, true, false));
    }

    fn effect(intent: Id, ended: bool) -> Effect {
        Effect {
            envelope: Envelope {
                sequence: 0,
                at: 1,
                cause: Cause::Intent(intent),
                actor: Actor::Soul(intent),
                audience: Audience::Everyone,
                node: intent,
            },
            body: Body::Changes(Vec::new()),
            events: Some(vec![replica::effects::Event {
                name: name(if ended {
                    "souls:order-ended"
                } else {
                    "souls:order"
                }),
                fields: BTreeMap::from([
                    (1, intent.to_value()),
                    (
                        2,
                        Value::Text(name(if ended {
                            "souls:order-cancelled"
                        } else {
                            "souls:hold"
                        })),
                    ),
                ]),
                changes: Vec::new(),
                rest: Rest::new(),
            }]),
            rest: Rest::new(),
        }
    }

    #[test]
    /// S6: the wind-down's state rides in the carry and reads back as the same records; reduced to each body's last
    /// record and each Soul's last act, the log's records rebuild the same rule as all of them.
    fn s6_the_carry_holds_the_wind_down_and_its_reduction_rebuilds_the_same_rule() {
        use skills::wind_down::{KNOBS, Order, Phase, State, WindDown, record};
        let id = |n| Id::new(Scope([0x56; 16]), n).unwrap();
        let (a, b, soul_b) = (id(1), id(2), id(3));
        let rec = |body, phase, last: i64, wander: Option<i64>, at: i64| {
            let s = State {
                last,
                wander,
                zombie: None,
                slept: false,
                spot: None,
            };
            record(
                &Order {
                    body,
                    phase,
                    what: Vec::new(),
                },
                &s,
                at,
                0,
            )
        };
        let act = |soul, at| {
            let mut e = rec(soul, Phase::Woken, at, None, at);
            e.envelope.actor = replica::effects::Actor::Soul(soul);
            e.events = None;
            e
        };
        let log = vec![
            rec(a, Phase::Woken, 5, None, 5),
            act(soul_b, 6),
            rec(a, Phase::Wander, 5, Some(3_600_000_005), 3_600_000_005),
            act(soul_b, 9),
            rec(b, Phase::Woken, 7, None, 7),
            act(soul_b, 12),
        ];
        let body_of = |s: Id| (s == soul_b).then_some(b);
        let rebuilt = |effects: &[Effect]| {
            let mut w = WindDown::new(KNOBS);
            w.resume(effects, body_of, [a, b], 20);
            ([a, b].map(|x| w.state(x).copied()), w.next())
        };
        let reduced = wind_carry(&log);
        assert_eq!(
            reduced.len(),
            3,
            "a's last record, b's last record, b's Soul's last act"
        );
        assert_eq!(rebuilt(&reduced), rebuilt(&log));
        let mut carry = Carry::of(&Sequences::default(), 1, Placed::new(), 0, &[], &reduced);
        assert_eq!(read_carry(&carry.to_bytes()).wind_since, None);
        carry.wind_since = Some(1_795_000_000_000_000);
        let back = read_carry(&carry.to_bytes());
        assert_eq!(back.wind, carry.wind);
        assert_eq!(
            back.wind_since,
            Some(1_795_000_000_000_000),
            "field 7 round-trips"
        );
        let mut w = WindDown::new(KNOBS);
        w.resume(&log, body_of, [a, b], 20);
        let header = crate::checkers::toggles::World::build(1, 1, 0)
            .replica
            .header()
            .clone();
        let carried = carried_effects(
            &header,
            Carry::of(
                &Sequences::default(),
                1,
                Placed::new(),
                0,
                &[],
                &w.carried(),
            )
            .wind,
        )
        .unwrap();
        assert_eq!(rebuilt(&carried), rebuilt(&log));
    }

    #[test]
    fn carry_preserves_fifo_ignores_overlap_and_forgets_ended_orders() {
        let a = Id::new(Scope([0x73; 16]), 1).unwrap();
        let b = Id::new(Scope([0x73; 16]), 2).unwrap();
        let mut active = Vec::new();
        remember_orders(&mut active, &[effect(a, false), effect(b, false)]);
        remember_orders(&mut active, &[effect(a, false)]); // checkpoint/tail overlap is idempotent.
        assert_eq!(
            active.iter().map(|e| e.envelope.node).collect::<Vec<_>>(),
            vec![a, b]
        );
        let carry = Carry::of(&Sequences::default(), 1, Placed::new(), 0, &active, &[]);
        let bytes = carry.to_bytes();
        assert_eq!(read_carry(&bytes).orders, carry.orders);
        let Value::Map(mut old) = decode(&bytes).unwrap().value else {
            panic!("carry")
        };
        old.remove(&5);
        assert!(
            read_carry(&encode(&Value::Map(old)).unwrap())
                .orders
                .is_empty(),
            "older carry reads without orders"
        );
        remember_orders(&mut active, &[effect(a, true)]);
        assert_eq!(
            active.iter().map(|e| e.envelope.node).collect::<Vec<_>>(),
            vec![b],
            "cancelled order cannot restart"
        );
    }

    /// A carry is read whole or refused by name, as a node's record is (#5211): a build put back after a newer one
    /// never restarts a world from part of a carry and checkpoints it again without the rest.
    #[test]
    fn a_carry_with_a_key_or_a_row_this_build_does_not_read_is_refused() {
        let body = Id::new(Scope([0x73; 16]), 3).unwrap();
        let pose = Pose {
            frame: Frame {
                node: body,
                slot: None,
            },
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::None,
        };
        let mut placed = Placed::new();
        placed.insert(body, (pose, None));
        // #7265: a body moving over, seated, with the place it moves from.
        let over = Id::new(Scope([0xd1; 16]), 2).unwrap();
        placed.insert(over, (pose, Some(sim::controller::Stance::Sit)));
        let carry = Carry {
            sequences: vec![(b"actor".to_vec(), 4, vec![(4, b"frame".to_vec())])],
            next_intent: 9,
            placed,
            held: HeldFrom::from([(over, 2)]),
            tick: 12,
            orders: Vec::new(),
            wind: Vec::new(),
            wind_since: Some(7),
            away: Some(crate::away::Away::default().to_value()),
            pending_setdowns: Vec::new(),
            pending_unread: Vec::new(),
            opened: vec![Reopened {
                id: Id::new(Scope([7; 16]), 8).unwrap(),
                key: b"actor".to_vec(),
                sequence: 5,
                expiry: 90,
                digest: [3; 32],
            }],
        };
        let bytes = carry.to_bytes();
        assert_eq!(
            read_carry(&bytes).to_bytes(),
            bytes,
            "what this build writes it reads back whole, byte for byte"
        );
        assert_eq!(
            read_carry(&bytes).held,
            HeldFrom::from([(over, 2)]),
            "the place a body moving over moves from (#7265)"
        );
        assert_eq!(
            read_carry(&bytes).opened,
            carry.opened,
            "the acts open at the checkpoint (#8311)"
        );
        let with = |change: &dyn Fn(&mut BTreeMap<u64, Value>)| {
            let Value::Map(mut m) = decode(&bytes).unwrap().value else {
                panic!("carry")
            };
            change(&mut m);
            Carry::read(&encode(&Value::Map(m)).unwrap())
        };
        let refused = |read: R<Option<Carry>>, what: &str| {
            let e = read.err().unwrap_or_else(|| panic!("{what} is refused"));
            assert_eq!(e.name, "checkpoint-carry", "{what}");
            e.detail
        };
        let row = |m: &mut BTreeMap<u64, Value>, field: u64, more: Value| {
            let Some(Value::Array(rows)) = m.get_mut(&field) else {
                panic!("rows")
            };
            let Value::Array(r) = &mut rows[0] else {
                panic!("a row")
            };
            r.push(more);
        };
        let later_key = with(&|m| {
            // Field 10 is the open acts (#8311); 11 is the first key no build reads.
            m.insert(11, Value::Uint(1));
        });
        assert!(refused(later_key, "a later build's key").contains("key 11"));
        refused(
            with(&|m| {
                m.insert(2, Value::Bytes(vec![1]));
            }),
            "a counter of another type",
        );
        refused(
            with(&|m| {
                m.insert(5, Value::Uint(1));
            }),
            "orders of another type",
        );
        refused(
            with(&|m| row(m, 3, Value::Uint(4))),
            "a body's row with a stance this build does not know",
        );
        refused(
            with(&|m| row(m, 1, Value::Uint(0))),
            "a kept answers row of another shape",
        );
        // Not a carry at all: an empty seed (before K18c) and a fork's random seed.
        assert!(Carry::read(b"").unwrap().is_none());
        assert!(Carry::read(&[0xf3; 32]).unwrap().is_none());
    }

    /// [`restore`] passes a checkpoint over for its carry, as for a record it does not read whole, and gives the one
    /// before: every reader of a served world's checkpoints starts from it.
    #[test]
    fn a_checkpoint_whose_carry_this_build_does_not_read_is_passed_over_for_the_one_before() {
        let zone = Id::new(Scope([0x73; 16]), 0).unwrap();
        let mut tree = replica::tree::Tree::start(zone, name("souls:place"));
        let dir = std::env::temp_dir().join(format!("souls-carry-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let version = Version {
            lineage: Scope([0x73; 16]),
            zone,
            epoch: 1,
            sequence: 1,
        };
        let old = Carry::of(&Sequences::default(), 5, Placed::new(), 3, &[], &[]).to_bytes();
        let Value::Map(mut later) = decode(&old).unwrap().value else {
            panic!("carry")
        };
        later.insert(8, Value::Uint(1));
        let later = encode(&Value::Map(later)).unwrap();
        let mut taken = Checkpoints::open(&dir, 1, Blobs::default()).unwrap();
        taken.take(&mut tree, version, 1, &old).unwrap();
        taken.take(&mut tree, version, 2, &later).unwrap();
        taken.wait().unwrap();
        drop(taken);
        let r = restore(&dir).unwrap().expect("the one before");
        assert_eq!(r.root.record, 1);
        assert_eq!(r.rejected.len(), 1);
        assert_eq!(r.rejected[0].1.name, "checkpoint-carry");
        assert_eq!(read_carry(&r.root.seed).next_intent, 5);
        assert_eq!(
            checkpoint::restore(&dir).unwrap().unwrap().root.record,
            2,
            "read without the carry's check, the newest"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn read_carry(bytes: &[u8]) -> Carry {
        Carry::read(bytes).unwrap().expect("a carry")
    }
}

#[cfg(test)]
mod no_brick_tests {
    //! #3765 A4: the writer of an answered row against the log's reader, over many intent words.
    use super::*;

    /// Text the encoding allows (rule 6), so each word could arrive in an intent.
    const ALPHABET: &[u8] = b"abcdefgxyzABCZ0189_-.:/@";

    /// A tick record holding one answered row whose intent carries `word` as its verb and as a form argument.
    fn record(row_intent: Value) -> Vec<u8> {
        let row = Value::Map(BTreeMap::from([
            (1, Value::Bytes(vec![1])),
            (2, Value::Uint(1)),
            (4, Value::Bytes(vec![2])),
            (5, row_intent),
        ]));
        encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(Hash::of(Purpose::Header, b"h").to_bytes())),
            (2, Value::Array(Vec::new())),
            (ANSWERED, Value::Array(vec![row])),
        ])))
        .unwrap()
    }

    #[test]
    fn every_logged_intent_word_reads_back() {
        let mut seed: u64 = 0x3765;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let (mut names, mut not_names) = (0, 0);
        for _ in 0..20_000 {
            // Half the words are near-names: lowercase parts round one colon, as a client means them.
            let near = next() % 2 == 0;
            let alphabet: &[u8] = if near { b"abcxyz019_-" } else { ALPHABET };
            let len = 1 + (next() % 24) as usize;
            let mut word: String = (0..len)
                .map(|_| alphabet[(next() % alphabet.len() as u64) as usize] as char)
                .collect();
            if near {
                word.insert(0, 'a');
                word.insert(1 + (next() % len as u64) as usize, ':');
            }
            let text = Value::Text(Name::new(&word).expect("the alphabet is names' bytes"));
            let intent = Value::Map(BTreeMap::from([
                (2, text.clone()),
                (
                    4,
                    Value::Map(BTreeMap::from([(
                        1,
                        Value::Array(vec![Value::Array(vec![
                            Value::Bytes(b"thing".to_vec()),
                            text,
                        ])]),
                    )])),
                ),
            ]));
            // Intake's check and the reader agree: what intake passes, the reader reads as written.
            let raw = Part::read(&record(intent.clone()));
            let refused = replica::effects::not_a_name(&intent).is_some();
            assert_eq!(raw.is_err(), refused, "intake and reader agree on {word:?}");
            if refused {
                not_names += 1
            } else {
                names += 1
            }
            // The writer never logs what the reader refuses, and keeps a name as it is.
            let logged = logged_intent(intent.clone());
            Part::read(&record(logged.clone()))
                .unwrap_or_else(|r| panic!("{word:?} logged unreadable: {r}"));
            if !refused {
                assert_eq!(logged, intent, "a name is logged as written");
            }
        }
        assert!(
            names > 100 && not_names > 100,
            "both kinds tried: {names} names, {not_names} not"
        );
    }
}

#[cfg(test)]
mod state_hash_kept_tests {
    use super::*;

    fn pose(ground: Id, x: i64) -> Pose {
        Pose {
            frame: Frame {
                node: ground,
                slot: None,
            },
            position: Vec3::new(x, 0, -x),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: ground,
                height: 0,
            },
        }
    }

    /// The kept rows give the same state hash as the whole encoding, tick after tick, as bodies move, arrive and
    /// leave, with one audience or two.
    #[test]
    fn kept_rows_hash_as_the_whole() {
        let id = |n| Id::new(Scope([0x5b; 16]), n).unwrap();
        let ground = id(1);
        let mut kept = PoseRows::new();
        let mut bodies: Vec<(Id, Pose)> =
            (10..30).map(|n| (id(n), pose(ground, n as i64))).collect();
        let tree = [
            (Audience::Everyone, Hash::of(Purpose::Fixture, b"a")),
            (Audience::Of(id(2)), Hash::of(Purpose::Fixture, b"b")),
        ];
        for tick in 0..8i64 {
            match tick {
                2 => bodies[3].1 = pose(ground, 900),
                3 => bodies.push((id(40), pose(ground, 40))),
                4 => {
                    bodies.remove(0);
                    bodies.remove(5);
                }
                5 => bodies.iter_mut().for_each(|b| b.1.position.x += 1),
                6 => bodies.clear(),
                7 => bodies.push((id(11), pose(ground, 11))),
                _ => {}
            }
            let t = if tick % 2 == 0 { &tree[..1] } else { &tree[..] };
            assert_eq!(
                state_hash_kept(t, &bodies, &mut kept),
                state_hash(t, &bodies),
                "tick {tick}"
            );
            assert!(kept.len() <= bodies.len().max(20) + 1);
        }
    }
}

#[cfg(test)]
mod commit_verdict_tests {
    use super::*;
    use replica::encode::{Value, encode};
    use replica::ids::{Hash, Purpose, Scope};
    use replica::kinds::sizes::Size;
    use replica::pose::{Frame, Pose, Quat, Support, Vec3};

    /// A crew's part as the commit has it (#7584): a guard on the test world for a part that changes nothing, a guard of
    /// each class of `prepared`, and two bodies standing on the open ground.
    fn part_maps(prepared: &[Size]) -> (PartMaps, Vec<sim::edit::safety::Who>) {
        let w = testworld::generate(1, 0).expect("the test world");
        let imp = import_eden::load(&w.text).expect("the test world loads");
        let root = imp.nodes["world"];
        let v = Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"souls/commit-verdict-test/1").to_bytes()),
            ),
            (2, Value::Bytes(replica::effects::schema_hash().to_bytes())),
            (3, Value::Bytes(root.scope().0.to_vec())),
            (4, root.to_value()),
            (5, Value::Uint(0)),
            (6, Value::Array(Vec::new())),
            (7, Value::Array(Vec::new())),
        ]));
        let header = replica::effects::Header::read(&encode(&v).unwrap()).unwrap();
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(Vec::new())),
        ])))
        .unwrap();
        let part = replica::effects::Part::read(&bytes).expect("a part");
        let ground = imp.nodes["ground"];
        let guard =
            || sim::edit::safety::guard(&imp.tree, &header, Some(ground), &part).expect("a guard");
        let id = |n| Id::new(Scope([0x75; 16]), n).expect("an id");
        let who: Vec<sim::edit::safety::Who> = (1..=2)
            .map(|n| sim::edit::safety::Who {
                soul: id(n),
                body: id(100 + n),
                pose: Pose {
                    frame: Frame {
                        node: ground,
                        slot: None,
                    },
                    position: Vec3::new(n as i64 * 3_000_000, 0, 0),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                },
                has: sim::routes::HANDS,
                crossing: None,
                rise: None,
            })
            .collect();
        let maps = PartMaps {
            maps: None,
            guard: guard(),
            class_guards: prepared.iter().map(|s| (*s, guard())).collect(),
            souls: who.clone(),
            holders: BTreeSet::new(),
        };
        (maps, who)
    }

    #[test]
    fn part_check_hook_does_not_count_the_off_surface_fallback_as_prepared_maps() {
        let (part, _) = part_maps(&[Size::Small]);
        assert!(
            part.maps.is_none(),
            "the accepted fallback retains guards without maps"
        );
        assert!(!part_maps_prepared(&Ok(Some(part))));
        assert!(!part_maps_prepared(&Ok(None)));
    }

    /// #7584: at its commit a crew's part refuses a body whose class has no prepared guard (one it took after the
    /// check) by name, `edit.class-unchecked`, as an edit's commit does, naming the body and claiming no unsafe body;
    /// and that refusal is prepared again with the classes as they are, so a landing is never set down unchecked. A body
    /// of a class with a guard, or of none named (standard), is judged as before.
    #[test]
    fn a_body_of_a_class_with_no_guard_is_refused_by_name_and_prepared_again() {
        let (maps, who) = part_maps(&[Size::Small]);
        let classes = |size: Size| BTreeMap::from([(who[1].body, size)]);
        let judged = |c: &BTreeMap<Id, Size>| maps.commit_verdict(&who, c);
        assert!(judged(&BTreeMap::new()).is_ok(), "all standard");
        assert!(
            judged(&classes(Size::Small)).is_ok(),
            "a small body: its guard"
        );
        let e = judged(&classes(Size::Large)).expect_err("a large body: no guard for its class");
        assert_eq!(e.name, "edit.class-unchecked", "{e}");
        assert!(
            e.detail.contains(&replica::world_model::show(who[1].body)),
            "names the body: {}",
            e.detail
        );
        assert!(e.unsafe_bodies.is_empty(), "no unsafe body is claimed");
        assert!(
            prepared_again(e.name),
            "prepared again, not set down unchecked"
        );
        assert!(prepared_again("edit.stale") && prepared_again("edit.body-stale"));
        assert!(
            !prepared_again("edit.would-bury"),
            "an unsafe verdict is not"
        );
    }

    /// #7584: a landing whose retries have run out (`Engine::retry` false, so its refusal stands) is set down on the
    /// clock unjudged only for a reason no body check would change; still stale or of an unchecked class, or with bodies
    /// in its way, its carriers keep holding.
    #[test]
    fn a_landing_past_its_retries_is_never_set_down_unjudged_for_a_stale_map_or_an_unchecked_class()
    {
        let (maps, who) = part_maps(&[]);
        let refused = |name: &'static str| {
            crate::setdown::PartRefusal::from(Refusal {
                name,
                detail: String::new(),
            })
        };
        let unchecked = maps
            .commit_verdict(&who, &BTreeMap::from([(who[0].body, Size::Giant)]))
            .expect_err("no guard for its class");
        assert!(
            !set_down_on_the_clock(&unchecked),
            "an unchecked class: held"
        );
        for name in ["edit.stale", "edit.body-stale"] {
            assert!(!set_down_on_the_clock(&refused(name)), "{name}: held");
        }
        let mut in_the_way = refused("edit.would-bury");
        in_the_way.unsafe_bodies = vec![replica::edit::Unsafe {
            name: "edit.would-bury",
            soul: who[0].soul,
            node: who[0].body,
            at: who[0].pose.position,
            thing: None,
            slot: None,
        }];
        assert!(
            !set_down_on_the_clock(&in_the_way),
            "a body in its way: it waits"
        );
        for name in ["part-unwritten", "carry.landing-state", "part.unsafe-check"] {
            assert!(
                set_down_on_the_clock(&refused(name)),
                "{name}: set down on the clock"
            );
        }
    }
}

#[cfg(test)]
#[path = "../tests/setdown_restart/mod.rs"]
mod setdown_restart_tests;

#[cfg(test)]
#[path = "../tests/pending_lift_callback/mod.rs"]
mod pending_lift_callback_tests;
