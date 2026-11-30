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
    (dp, dq, ahead != [0, 0] && dq < RADIUS && (dp >= RADIUS || dq < dp))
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
        self.rows
            .get(&body)
            .and_then(|r| r.last())
            .map(|(_, p)| *p)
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
        assert_eq!((n, b), (ups, blocked), "NO RESULT: {seed}: the reader's known answer");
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
            let crews: Vec<_> = (w.crews.iter()).filter(|(_, g)| g.2.contains(&leader)).collect();
            say!(
                "{seed}: HELD-UP {n}: part {}, tick {:?}, world time {}; led by {}; the crews whose last grips name it {:?}",
                w.part,
                w.tick,
                w.at,
                show(leader),
                crews
                    .iter()
                    .map(|(c, g)| (show(**c), show(g.0), &g.1, g.2.iter().map(|b| show(*b)).collect::<Vec<_>>()))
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
                        who.iter().map(|b| (show(*b), x.place(*b).map(mm))).collect::<Vec<_>>()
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
        // The last the log says of each crew that was held up.
        if let Some(last) = all.last() {
            for (b, _) in &last.rows {
                say!("{seed}: at the log's end {} is at {:?}", show(*b), last.place(*b));
            }
            say!("{seed}: the crews' last grips {:?}", last.crews);
        }
    }
}
