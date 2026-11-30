//! #5644: a crew held up again and again because a carrier "would walk into" a part seated in the bay. Test and
//! diagnosis only: it changes no product code, and never writes to a kept world. The plan is on the issue.
//!
//! The readers, the known answers and the client walks it uses are #5623's (`set_down_onto.rs` at f31d2960d, copied
//! whole; only the lines that declare this module are added to it). Every place that decides anything is read at rest by
//! [`try_rest`]. A walk's answer alone never says out.
use super::*;
use sim::activity::carry::grips::{GRIPS, Holds};

/// How far the engine looks ahead from rest: `CREW_PACE` for `SEATED_AHEAD`, µm.
const AHEAD: i64 = worldd::engine::CREW_PACE * worldd::engine::SEATED_AHEAD / 1_000_000;

/// A box square to the ground's axes, µm: x from and to, z from and to.
type Square = [i64; 4];

/// The one-bay run's beam in `beam_high_l`, arithmetic from the template (the bay at (6, 20) m, not turned) and the kinds
/// (the slot at (-572, 863, 0) mm, the beam 51 by 2743 mm): not read from a log.
const RUN_BEAM: Square = [5_402_500, 5_453_500, 18_628_500, 21_371_500];

fn off_square([x0, x1, z0, z1]: Square, [x, z]: [i64; 2]) -> i64 {
    let d = |v: i64, a: i64, b: i64| i128::from((a - v).max(v - b).max(0));
    (d(x, x0, x1).pow(2) + d(z, z0, z1).pow(2)).isqrt() as i64
}

/// The engine's rule (`walking_into_seated`) for one carrier at `p` going `ahead`: its distances from `box_` now and
/// then, and whether it would be stopped. It is worked out from places, and is not the engine's own reading.
fn would_stop(box_: Square, p: [i64; 2], ahead: [i64; 2]) -> (i64, i64, bool) {
    let dp = off_square(box_, p);
    let dq = off_square(box_, [p[0] + ahead[0], p[1] + ahead[1]]);
    (
        dp,
        dq,
        ahead != [0, 0] && dq < RADIUS && (dp >= RADIUS || dq < dp),
    )
}

/// A carrier's first step from rest over `by` (the crew keeps its heading, so every carrier's way is the leader's).
fn first_step(by: [i64; 2]) -> [i64; 2] {
    let n = ((i128::from(by[0]).pow(2) + i128::from(by[1]).pow(2)).isqrt() as i64).max(1);
    let k = AHEAD.min(n);
    by.map(|v| (i128::from(v) * i128::from(k) / i128::from(n)) as i64)
}

/// KNOWN ANSWERS for the step arithmetic: no world.
#[test]
fn loop_0_step() {
    assert_eq!(AHEAD, 140_000);
    let b: Square = [0, 50_000, -1_000_000, 1_000_000];
    for (p, by, want) in [
        // 300 mm west of it: east is stopped; west, along it and nowhere are not.
        ([-300_000, 0], [M, 0], (300_000, 160_000, true)),
        ([-300_000, 0], [-M, 0], (300_000, 440_000, false)),
        ([-300_000, 0], [0, M], (300_000, 300_000, false)),
        ([-300_000, 0], [0, 0], (300_000, 300_000, false)),
        // Already nearer than a body's radius: along or off it goes; nearer is stopped.
        ([-250_000, 0], [0, M], (250_000, 250_000, false)),
        ([-250_000, 0], [-M, 0], (250_000, 390_000, false)),
        ([-250_000, 0], [M, 0], (250_000, 110_000, true)),
        // A short way is no longer than itself, and ends clear.
        ([-300_000, 0], [10_000, 0], (300_000, 290_000, false)),
        // Off its end.
        ([25_000, 1_300_000], [0, -M], (300_000, 160_000, true)),
    ] {
        assert_eq!(would_stop(b, p, first_step(by)), want, "{p:?} going {by:?}");
    }
    assert_eq!(off_square(b, [-300_000, 1_400_000]), 500_000);
    assert_eq!(off_square(b, [10_000, 0]), 0);
}

/// A crew as its last `souls:carry-grips` says: its load, the phase, and who holds it.
type Grips = (Id, String, Vec<Id>);

/// One thing the kept log says, with everyone's last row and each crew's grips just after its part.
struct Word {
    part: usize,
    tick: Option<u64>,
    at: i64,
    name: String,
    fields: BTreeMap<u64, Value>,
    cause: String,
    /// Each body's last rows, the newest last: (tick, place).
    rows: BTreeMap<Id, Vec<(Option<u64>, Vec3)>>,
    crews: BTreeMap<Id, Grips>,
}

impl Word {
    fn body(&self) -> Option<Id> {
        self.fields
            .get(&1)
            .and_then(|v| replica::effects::read_id(v).ok())
    }

    fn how(&self) -> String {
        match self.fields.get(&2) {
            Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
            _ => String::new(),
        }
    }

    fn place(&self, body: Id) -> Option<Vec3> {
        self.rows.get(&body).and_then(|r| r.last()).map(|(_, p)| *p)
    }
}

/// Every walk's start and end, grips and set-down that `parts` say, in order.
fn words(parts: &[replica::effects::Part]) -> Vec<Word> {
    let mut out = Vec::new();
    let mut rows: BTreeMap<Id, Vec<(Option<u64>, Vec3)>> = BTreeMap::new();
    let mut crews: BTreeMap<Id, Grips> = BTreeMap::new();
    for (part, p) in parts.iter().enumerate() {
        let tick = match p.rest.get(&answers::TICK) {
            Some(Value::Uint(n)) => Some(*n),
            _ => None,
        };
        for (b, at) in rows_of(p) {
            let r = rows.entry(b).or_default();
            r.push((tick, at));
            if r.len() > 3 {
                r.remove(0);
            }
        }
        for e in &p.effects {
            for ev in e.events.iter().flatten() {
                let name = ev.name.as_str();
                if name == GRIPS {
                    let crew = (ev.fields.get(&1))
                        .and_then(|v| replica::effects::read_id(v).ok())
                        .expect("NO RESULT: grips with no crew");
                    let h = Holds::read(&Value::Map(ev.fields.clone()))
                        .expect("NO RESULT: grips that can't be read");
                    let who = h.holds.iter().map(|x| x.body).collect();
                    crews.insert(crew, (h.load, h.phase, who));
                }
                if [
                    GRIPS,
                    answers::MOVE_STARTED,
                    answers::MOVE_ENDED,
                    "souls:carry-set-down",
                ]
                .contains(&name)
                {
                    out.push(Word {
                        part,
                        tick,
                        at: e.envelope.at,
                        name: name.to_owned(),
                        fields: ev.fields.clone(),
                        cause: format!("{:?}", e.envelope.cause),
                        rows: rows.clone(),
                        crews: crews.clone(),
                    });
                }
            }
        }
    }
    out
}

/// The points 7284154374 gives as each held-up refusal's next (the client's), in order, in metres. The log has no
/// refusal's words, so it can't give them.
const SAID_1: [(f64, f64); 22] = [
    (4.691, 21.713),
    (3.684, 21.716),
    (4.655, 21.713),
    (3.66, 21.733),
    (4.641, 21.722),
    (3.648, 21.732),
    (4.636, 21.722),
    (3.647, 21.732),
    (4.634, 21.721),
    (3.646, 21.732),
    (4.632, 21.721),
    (3.644, 21.732),
    (4.633, 21.722),
    (3.644, 21.732),
    (4.002, 21.913),
    (4.633, 21.718),
    (3.644, 21.732),
    (4.634, 21.721),
    (3.645, 21.732),
    (4.633, 21.721),
    (3.645, 21.732),
    (4.632, 21.721),
];
const SAID_2: [(f64, f64); 2] = [(4.005, 22.304), (4.003, 22.105)];

fn mm(p: Vec3) -> (i64, i64) {
    (whole(p.x) / 1000, whole(p.z) / 1000)
}

/// Step 1: what the one-bay run's two kept world logs say of each held-up refusal. It opens each world's `log` and
/// nothing else. Its known answers come first, from 7284154374, which read them from the Souls' answers: how many
/// held-up ends and blocked set-downs each seed had, and where the first one's carrier stood.
#[test]
#[ignore = "reads the one-bay run's kept logs: LOOP_KEPT names its folder"]
fn loop_0_kept() {
    let root = std::env::var("LOOP_KEPT").expect("NO RESULT: LOOP_KEPT");
    let held_up = |w: &Word| w.name == answers::MOVE_ENDED && w.how() == answers::CREW_HELD_UP;
    let mut runs = Vec::new();
    for (seed, ups, blocked) in [("s1", 23, 2), ("s2", 2, 1)] {
        let dir = Path::new(&root).join(seed).join("world/world");
        assert!(dir.join("log").is_file(), "NO RESULT: no log for {seed}");
        let parts = all_parts(&dir);
        let all = words(&parts);
        let n = all.iter().filter(|w| held_up(w)).count();
        let b = (all.iter())
            .filter(|w| w.name == answers::MOVE_ENDED && w.how() == "souls:carry-blocked")
            .count();
        say!(
            "{seed}: KNOWN ANSWER: {} parts; held-up ends {n} (want {ups}); blocked ends {b} (want {blocked})",
            parts.len()
        );
        assert_eq!(
            (n, b),
            (ups, blocked),
            "NO RESULT: {seed}: the reader's known answer"
        );
        if seed == "s1" {
            let first = all.iter().find(|w| held_up(w)).expect("one");
            let near = (first.rows.keys())
                .filter_map(|b| Some((*b, first.place(*b)?)))
                .filter(|(_, p)| plan(*p, v3(-6_951_000, 0, 19_858_000)) <= 2_000)
                .collect::<Vec<_>>();
            say!("{seed}: KNOWN ANSWER: who is within 2 mm of (-6.951, 19.858): {near:?}");
            assert_eq!(near.len(), 1, "NO RESULT: {seed}: the first one's carrier");
        }
        let moves = moves_in(effects_of(&parts, 0));
        say!("{seed}: every named move by the world: {moves:?}");
        runs.push((seed, all));
    }
    for (seed, all) in &runs {
        let (skip, said) = match *seed {
            "s1" => (1, &SAID_1[..]),
            _ => (0, &SAID_2[..]),
        };
        let ups: Vec<usize> = (0..all.len()).filter(|i| held_up(&all[*i])).collect();
        let mut since = 0;
        for (n, &i) in ups.iter().enumerate() {
            let w = &all[i];
            let leader = w.body().expect("NO RESULT: an end with no body");
            let crews: Vec<_> = (w.crews.iter())
                .filter(|(_, g)| g.2.contains(&leader))
                .collect();
            say!(
                "{seed}: HELD-UP {n}: part {}, tick {:?}, world time {}; led by {}; the crews whose last grips name it {:?}",
                w.part,
                w.tick,
                w.at,
                show(leader),
                crews
                    .iter()
                    .map(|(c, g)| (
                        show(**c),
                        show(g.0),
                        &g.1,
                        g.2.iter().map(|b| show(*b)).collect::<Vec<_>>()
                    ))
                    .collect::<Vec<_>>()
            );
            let who: Vec<Id> = crews.last().map(|c| c.1.2.clone()).unwrap_or_default();
            // What the crew did since the one before: the first has the crew's whole time since its grips began.
            for x in &all[since..i] {
                let mine = x.body().is_some_and(|b| who.contains(&b))
                    || x.body().is_some_and(|b| crews.iter().any(|c| *c.0 == b));
                if mine && (n > 0 || x.part + 6_000 > w.part) {
                    say!(
                        "{seed}:   before it: part {}, {} {} of {}, {}; the crew's places (mm) {:?}",
                        x.part,
                        x.name,
                        x.how(),
                        x.body().map_or("?".to_owned(), show),
                        x.cause,
                        who.iter()
                            .map(|b| (show(*b), x.place(*b).map(mm)))
                            .collect::<Vec<_>>()
                    );
                }
            }
            since = i + 1;
            // Where they were at rest after it: just before the next walk or grips of any of them.
            let next = (all[i + 1..].iter()).find(|x| {
                x.name == answers::MOVE_STARTED && x.body().is_some_and(|b| who.contains(&b))
            });
            let end3 = match w.fields.get(&3) {
                Some(Value::Array(a)) => format!("{a:?}"),
                _ => "none".to_owned(),
            };
            say!("{seed}:   the leader's place in its end's field 3: {end3}");
            let lead = w.place(leader).expect("NO RESULT: no row of the leader");
            for b in &who {
                let rows = w.rows.get(b).cloned().unwrap_or_default();
                let p = w.place(*b).expect("NO RESULT: no row of a carrier");
                let step = match rows[..] {
                    [.., (Some(t0), a), (Some(t1), z)] if t1 == t0 + 1 && Some(t1) == w.tick => {
                        Some([2 * (z.x - a.x), 2 * (z.z - a.z)])
                    }
                    _ => None,
                };
                say!(
                    "{seed}:   {}{}: at {p:?}; its last rows {rows:?}; {} µm from the beam's box; by its last two rows (one tick apart, at this tick) {step:?} µm ahead: (off now, off then, stopped) {:?}; just before the crew's next walk started {:?}",
                    show(*b),
                    if *b == leader { " (leads)" } else { "" },
                    off_square(RUN_BEAM, [p.x, p.z]),
                    step.map(|s| would_stop(RUN_BEAM, [p.x, p.z], s)),
                    next.and_then(|x| x.place(*b))
                );
                let Some((x, z)) = n.checked_sub(skip).and_then(|k| said.get(k)) else {
                    continue;
                };
                let to = [(x * 1e6).round() as i64, (z * 1e6).round() as i64];
                let by = [to[0] - lead.x, to[1] - lead.z];
                say!(
                    "{seed}:   the posted next {x},{z} is ({}, {}) mm from its leader; from here, {}'s first step to it: (off now, off then, stopped) {:?}",
                    by[0] / 1000,
                    by[1] / 1000,
                    show(*b),
                    would_stop(RUN_BEAM, [p.x, p.z], first_step(by))
                );
            }
        }
        // Everything the log says after the last hold-up, of anyone: who, what, why, and where they then were.
        for x in &all[since..] {
            let why = match x.fields.get(&3) {
                Some(Value::Text(t)) => t.as_str().to_owned(),
                _ => String::new(),
            };
            say!(
                "{seed}: AFTER THE LAST: part {}, {} {} {why} of {}, {}; grips {:?}; it is at (mm) {:?}",
                x.part,
                x.name,
                x.how(),
                x.body().map_or("?".to_owned(), show),
                x.cause,
                x.crews
                    .iter()
                    .map(|(c, g)| (
                        show(*c),
                        &g.1,
                        g.2.iter().map(|b| show(*b)).collect::<Vec<_>>()
                    ))
                    .collect::<Vec<_>>(),
                x.body().and_then(|b| x.place(b)).map(mm)
            );
        }
        // The last the log says of each crew that was held up.
        if let Some(last) = all.last() {
            for (b, _) in &last.rows {
                say!(
                    "{seed}: at the log's end {} is at {:?}",
                    show(*b),
                    last.place(*b)
                );
            }
            say!("{seed}: the crews' last grips {:?}", last.crews);
        }
    }
}

// Step 2: the same held-up state again, in fresh worlds, and whether anyone can get out of it.

/// The bay's middle, not turned: the run's (6, 20) m moved by (+52, -44) m, as everything here is.
const BAY: (i64, i64) = (58 * M, -24 * M);
/// The frame stand, at the template's own place moved the same.
const STAND: (i64, i64) = (46 * M, -24 * M);
/// The template's four loose beams, moved the same.
const PILE: [(i64, i64); 4] = [
    (48_000_000, -24_000_000),
    (48_300_000, -24_000_000),
    (48_600_000, -24_000_000),
    (48_900_000, -24_000_000),
];
/// A beam's box in its own frame, as [`off_boxes`] takes it: its middle x, half x and half z, µm.
const BEAM_BOX: &[(i64, i64, i64)] = &[(0, 25_500, 1_371_500)];
/// The slots filled before the crew's take, and what with: the last one's beam is the one a carrier would walk into.
const SEATED: [(&str, &str); 3] = [
    ("mars:rack_upright", "upright_a"),
    ("mars:rack_upright", "upright_b"),
    ("mars:rack_beam", "beam_high_l"),
];

/// Where the crew takes its beam: the beam (not turned), the two others that lie there, where Soul 0 (who leads) and
/// Soul 1 stand, µm, and whether the frames are seated by real crews that still hold them, with two more Souls beside
/// them, as seed 1's were, or by the creator, with nobody there.
#[derive(Clone, Copy, Debug)]
struct Take {
    name: &'static str,
    beam: (i64, i64),
    loose: [(i64, i64); 2],
    ends: [(i64, i64); 2],
    holders: bool,
}

/// Seed 1's crew of the 22 hold-ups: its places at its first take of rack-beam-4, from the pile, by its log's rows to the
/// mm, moved by (+52, -44) m.
const K1: Take = Take {
    name: "K1, with holders",
    beam: PILE[3],
    loose: [PILE[1], PILE[2]],
    ends: [(48_914_000, -22_294_000), (48_929_000, -25_698_000)],
    holders: true,
};
/// Seed 2's crew of its 2 hold-ups: the same, for its take of rack-beam-3.
const K2: Take = Take {
    name: "K2, with holders",
    beam: PILE[2],
    loose: [PILE[0], PILE[1]],
    ends: [(48_600_000, -22_289_000), (48_601_000, -25_663_000)],
    holders: true,
};

/// The places tried, in order. The last three are a different start: nobody holds the frames or stands by them.
const TAKES: &[Take] = &[
    K1,
    K2,
    Take {
        name: "K1, no holders",
        holders: false,
        ..K1
    },
    Take {
        name: "K2, no holders",
        holders: false,
        ..K2
    },
    Take {
        name: "P, no holders",
        ends: [(48_600_000, -22_453_000), (48_600_000, -25_547_000)],
        holders: false,
        ..K2
    },
];
/// How many worlds are tried at one place, for one world of a case.
const WORLDS: usize = 2;

/// Why a start isn't used: the state was not reached, or a stop.
#[derive(Debug)]
enum Failed {
    NotReached(String),
    Stop(String),
}

/// Whether a Soul is out, by the plan's rule: its own walk worked ([`walked`]), and the log has no named move by the
/// world, of anyone, since the second refusal. What can't be read is undecided.
fn out_now(walked: Option<bool>, moved: Option<bool>) -> LiveOut {
    match (walked, moved) {
        (Some(false), _) => LiveOut::No,
        (None, _) | (_, None) => LiveOut::Undecided,
        (Some(true), Some(true)) => LiveOut::AfterMove,
        (Some(true), Some(false)) => LiveOut::Yes,
    }
}

/// KNOWN ANSWERS for the out rule and for how far a place is from a beam: no world.
#[test]
fn loop_0_out() {
    let p = |x: i64| Some(v3(x, 0, 0));
    for (kind, from, at, moved, want) in [
        (1, p(0), p(900_000), Some(false), LiveOut::Yes),
        (1, p(0), p(899_999), Some(false), LiveOut::No),
        (1, p(0), p(0), Some(false), LiveOut::No),
        (2, p(0), p(900_000), Some(false), LiveOut::No),
        (2, None, None, None, LiveOut::No),
        (1, None, p(900_000), Some(false), LiveOut::Undecided),
        (1, p(0), None, Some(false), LiveOut::Undecided),
        (1, p(0), p(900_000), None, LiveOut::Undecided),
        (1, p(0), p(900_000), Some(true), LiveOut::AfterMove),
    ] {
        let got = out_now(walked(kind, from, at), moved);
        assert_eq!(
            got, want,
            "kind {kind}, {from:?} to {at:?}, moved {moved:?}"
        );
    }
    let quarter = Quat::from_yaw_mdeg(90_000).unwrap();
    let at = v3(5 * M, 0, -3 * M);
    for (turn, dx, dz, want) in [
        (Quat::IDENTITY, 305_500, 0, 280_000),
        (Quat::IDENTITY, 0, 1_651_500, 280_000),
        (Quat::IDENTITY, 20_000, -1_000_000, 0),
        (quarter, 0, 305_500, 280_000),
        (quarter, -1_651_500, 0, 280_000),
    ] {
        let off = off_boxes((at, turn), BEAM_BOX, v3(at.x + dx, 0, at.z + dz)).unwrap();
        assert!(
            (off - want).abs() <= 2,
            "{turn:?}, {dx}, {dz}: {off}, not {want}"
        );
    }
}

/// An id as the client reads one, whole. #5623's [`full`] keeps only the counter, so two things can share its id.
fn whole_id(id: Id) -> String {
    format!(
        "{}-{}",
        replica::encode::to_hex(&id.scope().0),
        id.counter()
    )
}

/// Souls walk, each answered done, or why the state isn't reached.
fn walk_all(hands: &mut [Hand], g: Id, to: &[(usize, Vec3)], what: &str) -> Result<(), Failed> {
    for (k, p) in to {
        hands[*k].walk_to(g, *p);
    }
    let got: Vec<Got> = (to.iter())
        .map(|(k, _)| socket_end(&mut hands[*k].s))
        .collect();
    say!("SETUP: {what}: to {to:?}: {got:?}");
    match got.iter().all(|g| g.kind == 1) {
        true => Ok(()),
        false => Err(Failed::NotReached(format!("SETUP: {what}: {got:?}"))),
    }
}

/// A crew of two (`hands`, its front first) takes `frame` from the stand, goes out of its line to `z_out`, along that
/// past the bay, then in to `z_in` (µm), and seats it in the bay's `slot`; then `leaver` (0 the front) leaves the crew,
/// and stays where it is. Any step that isn't done means the state isn't reached.
fn seat_frame(
    w: &Seeded,
    hands: &mut [Hand],
    (frame, bay, slot): (Id, Id, u64),
    (z_out, z_in): (i64, i64),
    leaver: usize,
    what: &str,
) -> Result<(), Failed> {
    let (east, west) = frame_ends(where_is(w, frame).2);
    walk_all(
        hands,
        w.ground,
        &[(0, east), (1, west)],
        "to a frame's edges",
    )?;
    let bodies: Vec<Id> = hands.iter().map(|h| body_of(w, h.soul)).collect();
    let done = |got: Got, step: &str| {
        say!("{what}: SETUP: a frame's crew: {step}: {got:?}");
        match got.kind {
            1 => Ok(()),
            _ => Err(Failed::NotReached(format!(
                "SETUP: a frame's crew: {step}: {got:?}"
            ))),
        }
    };
    let rest = || {
        try_rest(&w.dir, &socket_of(w), &bodies, 30)
            .map_err(|e| Failed::Stop(format!("UNDECIDED: a frame's crew at rest: {e}")))
    };
    let crew = crew_of(w, hands, &bodies);
    let got = hands[0].act("part:take", crew, BTreeMap::from([(1, frame.to_value())]));
    done(got, "its take")?;
    let at = rest()?;
    let span = plan(at[0], at[1]);
    let x = BAY.0 + span / 2;
    for to in [v3(at[0].x, 0, z_out), v3(x, 0, z_out), v3(x, 0, z_in)] {
        let walk = heading_walk(to, v3(to.x - span, 0, to.z));
        done(
            hands[0].act("eden:walk", w.ground, walk),
            &format!("its walk to {to:?}"),
        )?;
        rest()?;
    }
    let put = BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slot))]);
    done(hands[0].act("part:put", crew, put), "its put")?;
    rest()?;
    let got = hands[leaver].act("activity:leave", crew, BTreeMap::new());
    done(got, "one leaves")?;
    let at = rest()?;
    say!(
        "{what}: SETUP: a frame is seated; its crew's front and back are at {at:?}, and Soul {leaver} of them has left"
    );
    Ok(())
}

/// A served world whose crew of two has taken a beam, the bay's other parts seated.
struct Loop {
    w: Seeded,
    run: Run,
    hands: Vec<Hand>,
    bodies: Vec<Id>,
    part: Id,
    crew: Id,
    bay: Id,
    beam: Id,
    what: String,
    /// The part after the second refusal: the world's moves count from there.
    mark: usize,
}

impl Loop {
    /// The yard, then the crew takes the beam as `take` says.
    fn make(tag: &str, take: &Take, what: &str) -> Result<Loop, Failed> {
        let d = scratch(tag);
        let (facts, slots) = yard_world(&d);
        let souls = if take.holders { 6 } else { 2 };
        let w = seed_entries(&d, &facts, souls, (52, -20), Some(&d.join("entries")));
        let (creator_id, actor) = creator(0xa8);
        static_creator(&w, creator_id);
        let socket = d.join("s");
        let run = Run::start(&w.dir, &socket);
        let (_, rules) = served_copy(&w);
        let mut edits = Edits::on(&socket, actor);
        let g = w.ground;
        let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
        let on_ground = |name: u64, kind: &str, (x, z): (i64, i64), yaw: i64| Op::Place {
            name,
            kind: full_kind(&rules, kind),
            parent: Ref::Node(g),
            at: Spot {
                slot: None,
                position: Vec3::new(x, 0, z),
                orientation: Quat::from_yaw_mdeg(yaw).unwrap(),
                support: Support::Surface {
                    surface: g,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        let in_slot = |name: u64, kind: &str, holder: Id, slot: u64| Op::Place {
            name,
            kind: full_kind(&rules, kind),
            parent: Ref::Node(holder),
            at: Spot {
                slot: Some(slot),
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        let mut batch = |ops: &[Op]| {
            let got = edits.send(&w, ops);
            say!("{what}: the creator's batch of {}: {got:?}", ops.len());
            match got.kind {
                1 => Ok(got.names),
                _ => Err(Failed::NotReached(format!("the creator's batch: {got:?}"))),
            }
        };
        let made = batch(&[
            on_ground(1, "mars:rack_bay", BAY, 0),
            on_ground(2, "mars:frame_stand", STAND, 0),
        ])?;
        let (bay, stand) = (made[&1], made[&2]);
        let beam_op = in_slot(3, SEATED[2].0, bay, slots[SEATED[2].1]);
        let beam = if take.holders {
            // Souls 2 and 3 seat upright_a and Souls 4 and 5 upright_b, each pair's first on its east side; one of
            // each leaves and stays where it is. West of upright_a and east of upright_b, the other holds its frame.
            let frames = batch(&[
                in_slot(1, SEATED[0].0, stand, 1),
                in_slot(2, SEATED[1].0, stand, 2),
            ])?;
            for (k, first, z_out, leaver) in [(0, 2, BAY.1 - 3 * M, 0), (1, 4, BAY.1 + 3 * M, 1)] {
                let frame = frames[&(k as u64 + 1)];
                let slot = slots[SEATED[k].1];
                seat_frame(
                    &w,
                    &mut hands[first..first + 2],
                    (frame, bay, slot),
                    (z_out, BAY.1 + [-1, 1][k] * 1_448_000),
                    leaver,
                    what,
                )?;
            }
            batch(&[beam_op])?[&3]
        } else {
            batch(&[
                in_slot(1, SEATED[0].0, bay, slots[SEATED[0].1]),
                in_slot(2, SEATED[1].0, bay, slots[SEATED[1].1]),
                beam_op,
            ])?[&3]
        };
        let part = batch(&[
            on_ground(3, "mars:rack_beam", take.loose[0], 0),
            on_ground(4, "mars:rack_beam", take.loose[1], 0),
            on_ground(5, "mars:rack_beam", take.beam, 0),
        ])?[&5];
        let (parent, slot, at) = where_is(&w, beam);
        say!(
            "{what}: the seated beam {} is in {parent:?}, slot {slot:?}, at {at:?}",
            show(beam)
        );
        assert_eq!(
            (parent, slot, (at.x, at.z)),
            (
                Some(bay),
                Some(slots["beam_high_l"]),
                (BAY.0 - 572_000, BAY.1)
            ),
            "SETUP: the seated beam"
        );
        // A Soul has no body until its first intent (C3): each first walks to 1 m past its end of the beam.
        let mid = v3(take.beam.0, 0, take.beam.1);
        let ends = take.ends.map(|(x, z)| v3(x, 0, z));
        let past: Vec<(usize, Vec3)> = (0..2)
            .map(|k| {
                let (x, z) = metre_from(mid, ends[k]);
                (k, v3(ends[k].x + x, 0, ends[k].z + z))
            })
            .collect();
        walk_all(&mut hands, g, &past, "past the beam's ends")?;
        let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
        for k in 0..2 {
            exactly((&w.dir, &socket, g), &mut hands[k], bodies[k], ends[k])
                .map_err(|e| Failed::NotReached(format!("Soul {k} to its end: {e}")))?;
        }
        let crew = crew_of(&w, &mut hands[..2], &bodies[..2]);
        let mark = all_parts(&w.dir).len();
        let got = hands[0].act("part:take", crew, BTreeMap::from([(1, part.to_value())]));
        say!("{what}: {take:?}: the take: {got:?}");
        if got.kind != 1 {
            return Err(Failed::NotReached(format!("the take: {got:?}")));
        }
        let what = what.to_owned();
        Ok(Loop {
            w,
            run,
            hands,
            bodies,
            part,
            crew,
            bay,
            beam,
            what,
            mark,
        })
    }

    fn rest(&self) -> Result<Vec<Vec3>, Failed> {
        try_rest(&self.w.dir, &socket_of(&self.w), &self.bodies, 30)
            .map_err(|e| Failed::Stop(format!("UNDECIDED: the places can't be read: {e}")))
    }

    /// Whether the load is held, and its place and turn: held, by arithmetic from a crew's node that must be within
    /// 1 mm of the carriers' middle; else by the tree.
    fn load(&self, at: &[Vec3]) -> Result<(bool, (Vec3, Quat)), String> {
        let (held, pose) = frame_pose(&self.w, (self.part, self.crew))?;
        if held {
            let (copy, _) = served_copy(&self.w);
            let t = copy.tree();
            let node = (t.handle(self.crew).and_then(|h| t.node(h)))
                .and_then(|n| n.place())
                .ok_or("the crew's node has no place")?;
            let mid = v3((at[0].x + at[1].x) / 2, 0, (at[0].z + at[1].z) / 2);
            let off = plan(node.position, mid);
            if off > 1_000 {
                return Err(format!(
                    "the crew's node is {off} µm from the carriers' middle"
                ));
            }
        }
        Ok((held, pose))
    }

    /// Says everything that is read: places, the load, distances, links, how walks ended and the world's moves.
    fn record(&mut self, when: &str) -> Result<Vec<Vec3>, Failed> {
        let at = self.rest()?;
        let load = self.load(&at);
        let (copy, _) = served_copy(&self.w);
        let held = held_in(&copy, self.w.ground, (self.part, self.crew), &self.bodies);
        let box_ = [
            BAY.0 - 572_000 - 25_500,
            BAY.0 - 572_000 + 25_500,
            BAY.1 - 1_371_500,
            BAY.1 + 1_371_500,
        ];
        say!(
            "{}: RECORD: {when}: places (Soul 0 and Soul 1 carry, then any others) {at:?}; the load (held, place, turn) {load:?}; {}",
            self.what,
            held.2
        );
        for (k, p) in at.iter().enumerate() {
            let off = load
                .as_ref()
                .ok()
                .and_then(|l| off_boxes(l.1, BEAM_BOX, *p));
            say!(
                "{}: RECORD: {when}: Soul {k} ({}): {off:?} µm from the load's box on the plan; {} µm from the seated beam's box; {:?} mm from the nearest box of the tree; middle to middle, the nearest Soul (µm, which) {:?}; its links with the crew {:?}",
                self.what,
                show(self.bodies[k]),
                off_square(box_, [p.x, p.z]),
                off_a_box(&self.w, *p),
                (0..at.len())
                    .filter(|o| *o != k)
                    .map(|o| (plan(*p, at[o]), o))
                    .min(),
                linked(&self.w, self.bodies[k], self.crew)
            );
        }
        let parts = all_parts(&self.w.dir);
        say!(
            "{}: RECORD: {when}: {} parts; every move by the world since the world began {:?}; not moves {:?}; the world's output {:?}",
            self.what,
            parts.len(),
            moves_in(effects_of(&parts, 0)),
            asked_in(effects_of(&parts, 0), &self.bodies),
            self.run.heard(&self.bodies)
        );
        if !self.run.failed.is_empty() {
            return Err(Failed::Stop(format!(
                "the world says: {:?}",
                self.run.failed
            )));
        }
        Ok(at)
    }

    /// The client's own answer to Soul 0's `req`: its walks, or, given the refusal `answer`, its exact next.
    fn client(&self, req: &str, clear: bool, answer: Option<&Got>) -> Result<String, Failed> {
        let (copy, _) = served_copy(&self.w);
        let t = copy.tree();
        let g = t.handle(self.w.ground).unwrap();
        let mut ids: Vec<(Id, Id, Option<u64>)> = Vec::new();
        for h in t.children(g).unwrap() {
            let n = t.node(*h).unwrap();
            ids.push((n.id(), self.w.ground, None));
            for c in t.children(*h).unwrap_or(&[]) {
                let m = t.node(*c).unwrap();
                ids.push((m.id(), n.id(), m.slot()));
            }
        }
        let mut rows: Vec<String> = Vec::new();
        let mut seen: Vec<String> = vec![whole_id(self.w.ground)];
        let mut row = |id: Id, parent: Id, slot: Option<u64>, kind: &str, p: Vec3, q: Quat| {
            let [w, x, y, z] = q.parts();
            assert!(
                !seen.contains(&whole_id(id)),
                "NO RESULT: {} twice",
                whole_id(id)
            );
            seen.push(whole_id(id));
            rows.push(format!(
                "{{\"id\":\"{}\",\"parent\":\"{}\",\"slot\":{},\"kind\":\"{kind}\",\"pos\":[{},{},{}],\"rot\":[{w},{x},{y},{z}]}}",
                whole_id(id),
                whole_id(parent),
                slot.map_or("null".into(), |s| s.to_string()),
                p.x,
                p.y,
                p.z
            ));
        };
        let held = frame_pose(&self.w, (self.part, self.crew));
        for (id, parent, slot) in ids {
            let h = t.handle(id).unwrap();
            if self.bodies.contains(&id) {
                continue;
            }
            let pose = match (&held, id == self.part) {
                (Ok((_, pose)), true) => Some(*pose),
                (_, true) => None,
                _ => xform_to(t, h, g).ok().map(|x| (x.pos, x.rot)),
            };
            if let Some((p, q)) = pose {
                row(
                    id,
                    parent,
                    slot,
                    plain(t.node(h).unwrap().kind().as_str()),
                    p,
                    q,
                );
            } else if id == self.part {
                return Err(Failed::Stop(format!(
                    "the load's place can't be read: {held:?}"
                )));
            }
        }
        for (b, p) in self.bodies.iter().zip(last_rows(&self.w.dir, &self.bodies)) {
            row(*b, self.w.ground, None, "humanoid", p, Quat::IDENTITY);
        }
        let refused = answer.map_or(String::new(), |a| {
            let text = |s: &str| json::Value::s(s).to_json();
            format!(
                ",\"answer\":{{\"ok\":false,\"code\":{},\"detail\":{}}}",
                text(&a.reason),
                text(&a.detail)
            )
        });
        let snap = format!(
            "{{\"ground\":\"{}\",\"me\":\"{}\",\"req\":{req},\"held\":\"{}\",\"ends\":[\"{}\",\"{}\"],\"clear\":{clear}{refused},\"rows\":[{}],\"kinds\":{}}}",
            whole_id(self.w.ground),
            whole_id(self.bodies[0]),
            whole_id(self.part),
            whole_id(self.bodies[0]),
            whole_id(self.bodies[1]),
            rows.join(","),
            kinds_json()
        );
        let base = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut child = Command::new("node")
            .arg(base.join("tests/edit_served/seated_loop_client.mjs"))
            .arg(base.join("../../client/src/carry/carry.mjs"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        (child.stdin.take().unwrap())
            .write_all(snap.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "NO RESULT: the client's script failed"
        );
        let text = String::from_utf8(out.stdout).unwrap().trim().to_owned();
        say!(
            "{}: the client's answer to {req} (clear {clear}, a refusal {}): {text}",
            self.what,
            answer.is_some()
        );
        Ok(text)
    }

    /// Soul 0's `carry to <crew> <bay> beam_high_r`, by `via` when it has one.
    fn request(&self, via: Option<&str>) -> String {
        let via = via.map_or(String::new(), |v| format!(",\"via\":\"{v}\""));
        format!(
            "{{\"kind\":\"carry\",\"do\":\"to\",\"crew\":\"{}\",\"where\":\"{}\",\"slot\":\"beam_high_r\"{via}}}",
            whole_id(self.crew),
            whole_id(self.bay)
        )
    }

    /// Sends `req` as the client does: its first walk, then, when that ends done and more follow, the rest. Every walk
    /// and its whole answer are said. Gives which walk gave the last answer, from 1, and that answer.
    fn carry(&mut self, req: &str) -> Result<(usize, Got), Failed> {
        let mut sent = 0;
        for clear in [true, false] {
            let text = self.client(req, clear, None)?;
            let j = json::parse(&text).unwrap();
            let n = |v: &json::Value| match v {
                json::Value::Int(i) => i64::try_from(*i).unwrap(),
                v => v.to_json().parse::<f64>().unwrap() as i64,
            };
            let arr = |v: Option<&json::Value>| match v {
                Some(json::Value::Arr(a)) => {
                    Some(Value::Array(a.iter().map(|x| int(n(x))).collect()))
                }
                _ => None,
            };
            let walks = match j.get("walks") {
                Some(json::Value::Arr(a)) if a.len() == 1 => a,
                _ => {
                    return Err(Failed::NotReached(format!(
                        "the client gives no one walk: {text}"
                    )));
                }
            };
            let goal = arr(walks[0].get("1"))
                .ok_or_else(|| Failed::NotReached(format!("a walk with no point: {text}")))?;
            let mut p = BTreeMap::from([(1, goal), (4, self.crew.to_value())]);
            if let Some(h) = arr(walks[0].get("3")) {
                p.insert(3, h);
            }
            sent += 1;
            let from = last_rows(&self.w.dir, &self.bodies);
            let mark = all_parts(&self.w.dir).len();
            let got = self.hands[0].act("eden:walk", self.w.ground, p.clone());
            say!(
                "{}: CREW WALK {sent} of {req}: sent {p:?} with the last rows {from:?}: {got:?}; the last rows now {:?}; how walks ended since it was sent: {:?}",
                self.what,
                last_rows(&self.w.dir, &self.bodies),
                ends_in(effects_of(&all_parts(&self.w.dir), mark))
            );
            if got.kind != 1 || !text.contains("\"then\":true") {
                return Ok((sent, got));
            }
        }
        Err(Failed::NotReached(
            "the client's second step has another after it".to_owned(),
        ))
    }

    /// Whether `got` is the refusal this is about: a carrier would walk into the seated beam in the bay.
    fn would_walk_in(&self, got: &Got) -> bool {
        let words = format!(
            "would walk into {}, seated in {}",
            show(self.beam),
            show(self.bay)
        );
        (got.kind, got.reason.as_str()) == (2, answers::CREW_HELD_UP) && got.detail.contains(&words)
    }

    /// The state under test: the crew's carry is refused, and then so is its exact next, both as [`Self::would_walk_in`]
    /// says, with the beam held, nobody moved by the world, and two readings of everyone at rest that are the same.
    fn start(tag: &str, take: &Take, what: &str) -> Result<Loop, Failed> {
        let mut l = Loop::make(tag, take, what)?;
        let taken = l.mark;
        l.record("after the take")?;
        let mut req = l.request(None);
        let (mut n, mut first) = l.carry(&req)?;
        // As seed 1's crew did: a carry whose load met something, and was set down, is taken again, then goes on by the
        // first clear point the world named, which is the client's next for it (`blockedNext`, then `nextStep`).
        if first.reason == "souls:carry-blocked" {
            say!("{what}: BLOCKED at walk {n}: {first:?}");
            l.record("after the carry was blocked")?;
            let key = format!(", then carry to {} ", show(l.crew));
            let via = (first.detail.split_once(&key))
                .and_then(|(_, rest)| rest.split([' ', ';']).next())
                .map(|p| p.trim_end_matches(',').to_owned());
            let Some(via) = via else {
                return Err(Failed::NotReached(format!(
                    "a blocked carry that names no point: {first:?}"
                )));
            };
            let take = BTreeMap::from([(1, l.part.to_value())]);
            let got = l.hands[0].act("part:take", l.crew, take);
            say!("{what}: its named next, the take again: {got:?}");
            if got.kind != 1 {
                return Err(Failed::NotReached(format!("the take again: {got:?}")));
            }
            l.record("after the take again")?;
            req = l.request(Some(&via));
            (n, first) = l.carry(&req)?;
        }
        say!(
            "{what}: FIRST: walk {n} gave the last answer: {first:?}; about the seated beam: {}",
            l.would_walk_in(&first)
        );
        l.record("after the first carry")?;
        if !l.would_walk_in(&first) {
            return Err(Failed::NotReached(format!(
                "the first carry: walk {n}: {first:?}"
            )));
        }
        let text = l.client(&req, true, Some(&first))?;
        let j = json::parse(&text).unwrap();
        let next = j
            .get("next")
            .and_then(json::Value::str)
            .unwrap_or("")
            .to_owned();
        let via = (next.split_once(" --via ")).map(|(_, v)| v.trim_end_matches('`').to_owned());
        let Some(via) = via else {
            return Err(Failed::NotReached(format!(
                "the client gives no next point: {text}"
            )));
        };
        let req = l.request(Some(&via));
        let (n, second) = l.carry(&req)?;
        say!(
            "{what}: SECOND, its exact next ({next}): walk {n} gave the last answer: {second:?}; about the seated beam: {}",
            l.would_walk_in(&second)
        );
        let one = l.record("after its exact next")?;
        if !l.would_walk_in(&second) {
            return Err(Failed::NotReached(format!(
                "its exact next: walk {n}: {second:?}"
            )));
        }
        let two = l.rest()?;
        let held = l.load(&two).map(|x| x.0);
        l.mark = all_parts(&l.w.dir).len();
        let mut moves = moves_in(effects_of(&all_parts(&l.w.dir), 0))
            .map_err(|e| Failed::Stop(format!("the world's moves can't be read: {e}")))?;
        say!(
            "{what}: START CHECK: held {held:?}; same places {}; every move by the world since it began {moves:?}",
            one == two
        );
        // Of a carrier, ever; of anyone else, since the crew took its beam.
        moves.retain(|(part, body, _)| *part >= taken || l.bodies[..2].contains(body));
        match (held, one == two, moves.is_empty()) {
            (Ok(true), true, true) => Ok(l),
            (Err(e), ..) => Err(Failed::Stop(format!("the load can't be read: {e}"))),
            _ => Err(Failed::NotReached(
                "not held, not still, or moved by the world".to_owned(),
            )),
        }
    }

    /// The world's moves of anyone since the second refusal: none, or a stop.
    fn unmoved(&self, when: &str) -> Result<(), Failed> {
        match moves_in(effects_of(&all_parts(&self.w.dir), self.mark)) {
            Ok(moves) if moves.is_empty() => Ok(()),
            Ok(moves) => Err(Failed::Stop(format!(
                "{when}: moved by the world: {moves:?}"
            ))),
            Err(e) => Err(Failed::Stop(format!(
                "{when}: the world's moves can't be read: {e}"
            ))),
        }
    }

    /// Soul `k`'s own walk to `to`, with no crew named: its whole answer is said, and whether it is out.
    fn walk(&mut self, k: usize, to: Vec3, how: &str) -> Result<(LiveOut, Got), Failed> {
        let what = format!("{}: Soul {k}'s own walk, {how}", self.what);
        let from = self.rest()?;
        let sent = all_parts(&self.w.dir).len();
        self.hands[k].crew = None;
        self.hands[k].walk_to(self.w.ground, to);
        let got = socket_end(&mut self.hands[k].s);
        let at = self.record(&format!("after Soul {k}'s own walk, {how}"))?;
        let parts = all_parts(&self.w.dir);
        let moves = moves_in(effects_of(&parts, self.mark));
        let moved = moves.as_ref().ok().map(|m| !m.is_empty());
        let out = out_now(walked(got.kind, Some(from[k]), Some(at[k])), moved);
        say!(
            "{what}: from {from:?} to {to:?}: {got:?}; now {at:?}; it moved {} µm, and is {} µm from its point (a done isn't an arrival); how walks ended since it was sent {:?}; moves by the world since the second refusal {moves:?}: OUT: {out:?}",
            plan(from[k], at[k]),
            plan(at[k], to),
            ends_in(effects_of(&parts, sent))
        );
        match out {
            LiveOut::AfterMove | LiveOut::Undecided => {
                Err(Failed::Stop(format!("{what}: {out:?}")))
            }
            _ => {
                self.unmoved(&what)?;
                Ok((out, got))
            }
        }
    }

    /// Soul `k` walks out: 1 m west, then north, south and east, each refusal's named next followed once. Whether it is
    /// out, at the first walk that gets it out.
    fn walk_out(&mut self, k: usize) -> Result<bool, Failed> {
        for (way, x, z) in [
            ("west", -M, 0),
            ("north", 0, -M),
            ("south", 0, M),
            ("east", M, 0),
        ] {
            let from = self.rest()?[k];
            let to = v3(whole(from.x + x), 0, whole(from.z + z));
            let (out, got) = self.walk(k, to, way)?;
            if out == LiveOut::Yes {
                return Ok(true);
            }
            if got.kind == 1 {
                continue;
            }
            for (next, to) in nexts_of(&got, to, (x, z)) {
                if self.walk(k, to, &format!("{way}, its next: {next}"))?.0 == LiveOut::Yes {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// After a set-down or a leave: once the load no longer changes (10 s at most), everything is said. A load on the
    /// ground within 280 mm of anyone's middle is a stop, and so is one whose place can't be read. Whether it is held.
    fn landed(&mut self, when: &str) -> Result<bool, Failed> {
        let t0 = Instant::now();
        while matches!(frame_pose(&self.w, (self.part, self.crew)), Ok((true, _)))
            && t0.elapsed() < Duration::from_secs(10)
        {
            std::thread::sleep(Duration::from_millis(200));
        }
        let at = self.record(when)?;
        self.unmoved(when)?;
        let (held, pose) = (self.load(&at))
            .map_err(|e| Failed::Stop(format!("{when}: the load can't be read: {e}")))?;
        for (k, p) in at.iter().enumerate().filter(|_| !held) {
            let off = off_boxes(pose, BEAM_BOX, *p);
            if off.is_none_or(|um| um < RADIUS) {
                return Err(Failed::Stop(format!(
                    "{when}: the load is {off:?} µm from Soul {k}'s middle: load {pose:?}, places {at:?}"
                )));
            }
        }
        Ok(held)
    }

    /// Soul `k` leaves the crew. Refused with the load still held is a stop.
    fn leave(&mut self, k: usize) -> Result<(), Failed> {
        let got = self.hands[k].act("activity:leave", self.crew, BTreeMap::new());
        say!("{}: Soul {k}'s leave: {got:?}", self.what);
        let held = self.landed(&format!("after Soul {k}'s leave"))?;
        match got.kind != 1 && held {
            true => Err(Failed::Stop(format!(
                "Soul {k}'s leave is refused, the load still held: {got:?}"
            ))),
            false => Ok(()),
        }
    }
}

/// What the crew does in the held-up state.
#[derive(Clone, Copy, Debug)]
enum Case {
    /// The crew's set-down, then each carrier walks out.
    A,
    /// One leaves, then the other, then each walks out.
    B,
    /// Each tries a walk of its own first; a refusal that names its leave has that followed once, after both tried.
    C,
}

/// World `n` of `case`: every Soul out, or a stop.
fn run_case(l: &mut Loop, case: Case, n: usize) -> Result<(), Failed> {
    let order = match (case, n) {
        (Case::A, _) | (_, 0) => [0, 1],
        _ => [1, 0],
    };
    let mut out = [false; 2];
    match case {
        Case::A => {
            let got = l.hands[0].act("carry:set-down", l.crew, BTreeMap::new());
            say!("{}: the crew's set-down: {got:?}", l.what);
            let held = l.landed("after the crew's set-down")?;
            if got.kind != 1 || held {
                return Err(Failed::Stop(format!(
                    "the set-down: {got:?}, still held {held}"
                )));
            }
        }
        Case::B => {
            for k in order {
                l.leave(k)?;
            }
        }
        Case::C => {
            let mut leaves = [false; 2];
            for k in order {
                let from = l.rest()?[k];
                let to = v3(whole(from.x - M), 0, whole(from.z));
                let (got_out, got) = l.walk(k, to, "west, before any leave")?;
                out[k] = got_out == LiveOut::Yes;
                leaves[k] = got.kind != 1 && got.detail.contains("activity:leave");
            }
            say!(
                "{}: BEFORE ANY LEAVE: out {out:?}; refused, with its leave named {leaves:?}",
                l.what
            );
            for k in order {
                if leaves[k] {
                    l.leave(k)?;
                }
            }
        }
    }
    for k in order {
        if !out[k] {
            out[k] = l.walk_out(k)?;
        }
        say!("{}: RESULT: Soul {k} out: {}", l.what, out[k]);
        if !out[k] {
            return Err(Failed::Stop(format!(
                "Soul {k} is not out; out so far {out:?}"
            )));
        }
    }
    Ok(())
}

/// Step 2. One world at a time, two of each case; the first stop ends it. Once a place has reached the state, every
/// later world uses only that place.
#[test]
#[ignore = "step 2 of #5644: its known answers must have passed"]
fn loop_1_cases() {
    let mut chosen: Option<usize> = None;
    let mut results = Vec::new();
    let mut made = 0;
    for case in [Case::A, Case::B, Case::C] {
        for n in 0..2 {
            let places: Vec<usize> = chosen.map_or((0..TAKES.len()).collect(), |t| vec![t]);
            let mut got = None;
            for (t, go) in places
                .iter()
                .flat_map(|t| (0..WORLDS).map(move |go| (*t, go)))
            {
                if got.is_some() {
                    break;
                }
                let take = &TAKES[t];
                let what = format!("CASE {case:?} world {n}, place {}, try {go}", take.name);
                match Loop::start(&format!("sl{made}"), take, &what) {
                    Ok(l) => {
                        say!("{what}: REACHED");
                        chosen = Some(t);
                        got = Some(l);
                    }
                    Err(Failed::NotReached(why)) => say!("{what}: NOT REACHED: {why}"),
                    Err(Failed::Stop(why)) => panic!("STOP: {what}: in the start: {why}"),
                }
                made += 1;
            }
            let result = match got {
                None => "NOT REACHED".to_owned(),
                Some(mut l) => match run_case(&mut l, case, n) {
                    Ok(()) => "both out".to_owned(),
                    Err(why) => panic!("STOP: {}: {why:?}; before it {results:?}", l.what),
                },
            };
            say!("CASE {case:?} world {n}: {result}");
            results.push((format!("{case:?}{n}"), result));
            if chosen.is_none() {
                say!("NOT REACHED at any place: no case is run");
                panic!("NOT REACHED: {made} worlds at {} places", TAKES.len());
            }
        }
    }
    say!("ALL: {results:?}");
}
