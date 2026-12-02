//! #5644: a crew held up again and again because a carrier "would walk into" a part seated in the bay. Test and
//! diagnosis only: it changes no product code, and never writes to a kept world. The plan is on the issue.
//!
//! The readers, the known answers and the client walks it uses are #5623's (`set_down_onto.rs` at f31d2960d, copied
//! whole; only the lines that declare this module are added to it). Every place that decides anything is read at rest by
//! [`try_rest`]. A walk's answer alone never says out.
use super::*;
use sim::activity::carry::grips::{GRIPS, Holds};
use std::collections::BTreeSet;

/// How far the engine looks ahead from rest: `CREW_PACE` for `SEATED_AHEAD`, µm.
/// #5644 on v0.152.0: v0.152.0's engine has neither constant (#5571 came later), so their a5e8223f8 values are written
/// here, unchanged, to keep this file's limits the same as the original job's.
const CREW_PACE: i64 = 1_400_000;
const SEATED_AHEAD: i64 = 100_000;
const AHEAD: i64 = CREW_PACE * SEATED_AHEAD / 1_000_000;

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

/// The kept run's rows at its hold-ups at the seated beam, moved by (+52, -44) m, µm: where the four holders stood (as
/// Souls 2 to 5: upright_a's east and west, upright_b's east and west), and the range of the leader's and of the
/// follower's places.
#[derive(Clone, Copy, Debug)]
struct Rows {
    holders: [(i64, i64); 4],
    leader: Square,
    follower: Square,
}

/// Where the carriers take their two beams from the pile (by the kept logs' rows, to the mm, moved the same): each
/// beam's number in [`PILE`], and where Soul 0 (who leads) and Soul 1 stand to take it, µm. The first goes in
/// `beam_high_l`, the second is carried to `beam_high_r`.
#[derive(Clone, Copy, Debug)]
struct Take {
    name: &'static str,
    first: (usize, [(i64, i64); 2]),
    second: (usize, [(i64, i64); 2]),
    rows: Rows,
}

/// Seed 1's crew of the 22 hold-ups.
const K1: Take = Take {
    name: "K1",
    first: (0, [(47_986_000, -22_323_000), (48_000_000, -25_711_000)]),
    second: (3, [(48_914_000, -22_294_000), (48_929_000, -25_698_000)]),
    rows: Rows {
        holders: [
            (58_960_000, -25_448_000),
            (57_040_500, -25_448_000),
            (58_959_500, -22_552_000),
            (57_040_500, -22_552_000),
        ],
        leader: [57_119_312, 57_244_849, -22_022_226, -21_983_104],
        follower: [56_989_616, 57_049_000, -25_478_158, -25_404_162],
    },
};
/// Seed 2's crew of its 2 hold-ups. Its holder east of upright_a had been moved by the world.
const K2: Take = Take {
    name: "K2",
    first: (3, [(48_901_000, -22_287_000), (48_900_000, -25_664_000)]),
    second: (2, [(48_600_000, -22_289_000), (48_601_000, -25_663_000)]),
    rows: Rows {
        holders: [
            (58_925_510, -24_788_900),
            (57_040_500, -25_448_000),
            (58_976_707, -22_546_443),
            (57_040_500, -22_552_000),
        ],
        leader: [57_055_195, 57_102_966, -21_918_235, -21_705_558],
        follower: [57_025_013, 57_032_926, -25_283_682, -25_069_300],
    },
};

/// The places tried, in order: one world at each, for each case.
const TAKES: &[Take] = &[K1, K2];
/// How far a holder may be from its row, µm: the world walks a holder to its stance only when it's farther than this
/// from it (`Engine::stance_walks`).
const HOLDER_OFF: i64 = 20_000;
/// How far outside its rows' range a carrier may be, µm: one tick of a crew's walk, as a walk may be stopped anywhere
/// in one.
const TICK_OFF: i64 = CREW_PACE / 20;

/// What differs, in a way that matters, between everyone's places (`at`, Souls 0 to 5) and the kept run's rows: a holder
/// more than [`HOLDER_OFF`] from its row, a carrier more than [`TICK_OFF`] outside its rows' range, a follower that
/// overlaps no holder (it did at every one of seed 1's hold-ups, and at seed 2's second), or a refusal that named
/// another carrier than the follower (`follower_named`).
fn differences(rows: &Rows, at: &[Vec3], follower_named: bool) -> Vec<String> {
    let mut out = Vec::new();
    for (k, (x, z)) in (2..).zip(rows.holders) {
        let off = plan(at[k], v3(x, 0, z));
        if off > HOLDER_OFF {
            out.push(format!("holder Soul {k} is {off} µm from its row"));
        }
    }
    for (who, k, range) in [("leader", 0, rows.leader), ("follower", 1, rows.follower)] {
        let off = off_square(range, [at[k].x, at[k].z]);
        if off > TICK_OFF {
            out.push(format!("the {who} is {off} µm outside its rows' range"));
        }
    }
    let near = (2..6).map(|k| plan(at[1], at[k])).min().expect("four");
    if near >= TOUCH {
        out.push(format!(
            "the follower overlaps no holder: the nearest is {near} µm away"
        ));
    }
    if !follower_named {
        out.push("the refusal did not name the follower".to_owned());
    }
    out
}

/// Whether `c` is started crew `crew` under `parent`, with 2 member links and 0 kept, whose grips, in `phase`, name
/// `load`, in `holder`'s `slot`, and which just the two in `who` hold ([`Hold::by`]).
fn crew_holds(
    c: &CrewAt,
    (crew, parent): (Id, Id),
    (load, holder, slot): (Id, Id, u64),
    phase: &str,
    who: &[Id],
) -> bool {
    let sorted = |mut v: Vec<Id>| {
        v.sort();
        v
    };
    (c.crew, c.parent, c.state, c.kept, c.links) == (crew, Some(parent), Some(2), 0, 2)
        && c.hold.as_ref().is_some_and(|h| {
            h.load == load
                && h.at == (Some(holder), Some(slot))
                && h.phase == phase
                && sorted(h.by()) == sorted(who.to_vec())
        })
}

/// KNOWN ANSWERS for [`crew_holds`], no world: yes for a made-up crew that is just so, and no with any one thing of it
/// changed (its node, where that is, its state, its kept holders, its member links, and its grips' load, place, phase,
/// bodies and members, or no grips at all).
#[test]
fn loop_0_crew_holds() {
    let id = |n| Id::new(Scope([3; 16]), n).expect("an id");
    let (crew, frame, bay, a, b, other) = (id(1), id(2), id(3), id(4), id(5), id(6));
    let is = |c: &CrewAt| crew_holds(c, (crew, frame), (frame, bay, 1), "souls:held", &[b, a]);
    let good = CrewAt {
        crew,
        parent: Some(frame),
        state: Some(2),
        kept: 0,
        links: 2,
        hold: Some(Hold {
            crew,
            load: frame,
            at: (Some(bay), Some(1)),
            phase: "souls:held".to_owned(),
            grips: vec![a, b],
            members: vec![a, b],
        }),
    };
    assert!(is(&good));
    let changes: [(&str, fn(&mut CrewAt, Id)); 12] = [
        ("crew", |c, o| c.crew = o),
        ("parent", |c, o| c.parent = Some(o)),
        ("state", |c, _| c.state = Some(1)),
        ("kept", |c, _| c.kept = 1),
        ("links", |c, _| c.links = 1),
        ("no grips", |c, _| c.hold = None),
        ("load", |c, o| c.hold.as_mut().expect("one").load = o),
        ("holder", |c, o| {
            c.hold.as_mut().expect("one").at.0 = Some(o)
        }),
        ("slot", |c, _| c.hold.as_mut().expect("one").at.1 = Some(2)),
        ("phase", |c, _| {
            c.hold.as_mut().expect("one").phase = "souls:released".to_owned()
        }),
        ("grips", |c, _| {
            c.hold.as_mut().expect("one").grips.truncate(1)
        }),
        ("members", |c, _| {
            c.hold.as_mut().expect("one").members.truncate(1)
        }),
    ];
    for (what, change) in changes {
        let mut c = good.clone();
        change(&mut c, other);
        assert!(!is(&c), "with its {what} changed: {c:?}");
    }
}

/// KNOWN ANSWERS for [`differences`], no world: none for the rows' own places, and for each change alone, that one.
#[test]
fn loop_0_differences() {
    assert_eq!(TICK_OFF, 70_000);
    for take in TAKES {
        let r = &take.rows;
        let corner = |q: Square| v3(q[0], 0, q[2]);
        let mut same = vec![corner(r.leader), corner(r.follower)];
        same.extend(r.holders.map(|(x, z)| v3(x, 0, z)));
        // Where the rows' second hold-up was, for K2: its range's corner is nearer its first, which overlapped nobody.
        if take.name == "K2" {
            same[1] = v3(57_032_926, 0, -25_283_682);
        }
        assert_eq!(
            differences(r, &same, true),
            Vec::<String>::new(),
            "{}",
            take.name
        );
        let said = |at: &[Vec3], named: bool| differences(r, at, named);
        for k in 2..6 {
            let mut at = same.clone();
            at[k].z += 20_001;
            let got = said(&at, true);
            assert!(
                got.len() == 1 && got[0].contains(&format!("Soul {k} is 20001")),
                "{got:?}"
            );
            at[k].z -= 1;
            assert!(said(&at, true).is_empty(), "20 mm is not a difference");
        }
        let mut at = same.clone();
        at[0].x = r.leader[0] - 70_001;
        let got = said(&at, true);
        assert!(
            got.len() == 1 && got[0].contains("leader is 70001"),
            "{got:?}"
        );
        let mut at = same.clone();
        at[1].x = r.follower[0] - 70_001;
        let got = said(&at, true);
        assert!(
            got.len() == 1 && got[0].contains("follower is 70001"),
            "{got:?}"
        );
        at[1].x = r.follower[0] - 2 * M;
        let got = said(&at, true);
        assert!(
            got.len() == 2 && got[1].contains("overlaps no holder"),
            "{got:?}"
        );
        assert_eq!(
            said(&same, false),
            ["the refusal did not name the follower"]
        );
    }
}

/// The first landed world (job 9's case (a) at K2), after its set-down: where Souls 0 to 5 were, and its beam's middle
/// and turn (µm, millidegrees). The points of every try are from these places.
const LANDED: [(i64, i64); 6] = [
    (57_080_240, -22_061_752),
    (57_016_094, -25_432_244),
    (58_959_500, -25_448_000),
    (57_040_500, -25_448_000),
    (58_959_500, -22_552_000),
    (57_040_500, -22_552_000),
];
const LANDED_BEAM: ((i64, i64), i64) = ((57_048_167, -23_746_998), 1_107);
/// How far the beam may be turned from the first's, millidegrees: each carrier one tick's walk from its place, the
/// opposite ways, over the 3.371 m between them.
const TURN_OFF: i64 = 2_400;

/// What makes a landing another case than the first landed world's, by limits set before any run: a carrier or the
/// beam's middle more than [`TICK_OFF`] from where it was, a holder more than [`HOLDER_OFF`], a turn more than
/// [`TURN_OFF`] from its, a beam within 280 mm of anyone but Soul 5 alone (`under`), a follower that doesn't overlap
/// Soul 3, or a refusal that named another carrier than the follower.
fn other_landing(
    at: &[Vec3],
    (middle, turn): (Vec3, i64),
    under: &[usize],
    follower_named: bool,
) -> Vec<String> {
    let mut out = Vec::new();
    for (k, (x, z)) in LANDED.into_iter().enumerate() {
        let (off, most) = (
            plan(at[k], v3(x, 0, z)),
            if k < 2 { TICK_OFF } else { HOLDER_OFF },
        );
        if off > most {
            out.push(format!("Soul {k} is {off} µm from its place"));
        }
    }
    let ((x, z), was) = LANDED_BEAM;
    let off = plan(middle, v3(x, 0, z));
    if off > TICK_OFF {
        out.push(format!("the beam is {off} µm from its place"));
    }
    if (turn - was).abs() > TURN_OFF {
        out.push(format!("the beam is turned {turn} millidegrees, not {was}"));
    }
    if under != [5] {
        out.push(format!(
            "the beam landed within 280 mm of Souls {under:?}, not 5 alone"
        ));
    }
    let near = plan(at[1], at[3]);
    if near >= TOUCH {
        out.push(format!(
            "the follower is {near} µm from Soul 3, so they don't overlap"
        ));
    }
    if !follower_named {
        out.push("a refusal did not name the follower".to_owned());
    }
    out
}

/// A turn about +y, millidegrees.
fn turned(q: Quat) -> i64 {
    let [w, _, y, _] = q.parts();
    (2.0 * f64::from(y as i32).atan2(f64::from(w as i32)).to_degrees() * 1000.0).round() as i64
}

/// KNOWN ANSWERS for [`other_landing`] and [`turned`], no world: none for the first world's own landing (and its own
/// turn is read as 1.107 degrees), and for each change alone, that one.
#[test]
fn loop_0_other_landing() {
    let first = Quat::new(1_073_691_722, 0, 10_372_611, 0).expect("the first beam's turn");
    assert_eq!(turned(first), LANDED_BEAM.1);
    assert_eq!(turned(Quat::from_yaw_mdeg(-2_000).unwrap()), -2_000);
    let at: Vec<Vec3> = LANDED.into_iter().map(|(x, z)| v3(x, 0, z)).collect();
    let ((x, z), turn) = LANDED_BEAM;
    let beam = (v3(x, 0, z), turn);
    assert_eq!(other_landing(&at, beam, &[5], true), Vec::<String>::new());
    for (k, most) in [
        (0, 70_000),
        (1, 70_000),
        (2, 20_000),
        (3, 20_000),
        (4, 20_000),
        (5, 20_000),
    ] {
        let mut moved = at.clone();
        // Away from the Soul it overlaps or is overlapped by, which is another check.
        moved[k].x += if k == 3 { most } else { -most };
        assert!(
            other_landing(&moved, beam, &[5], true).is_empty(),
            "Soul {k} at its limit"
        );
        moved[k].x += if k == 3 { 1 } else { -1 };
        let got = other_landing(&moved, beam, &[5], true);
        assert!(
            got.len() == 1 && got[0].starts_with(&format!("Soul {k} ")),
            "{got:?}"
        );
    }
    let far = other_landing(&at, (v3(x + 70_001, 0, z), turn), &[5], true);
    assert!(
        far.len() == 1 && far[0].contains("beam is 70001"),
        "{far:?}"
    );
    let turned = other_landing(&at, (beam.0, turn + 2_401), &[5], true);
    assert!(
        turned.len() == 1 && turned[0].contains("turned 3508"),
        "{turned:?}"
    );
    for under in [&[][..], &[3], &[3, 5]] {
        let got = other_landing(&at, beam, under, true);
        assert!(got.len() == 1 && got[0].contains("not 5 alone"), "{got:?}");
    }
    let mut apart = at.clone();
    apart[1].z += 400_000;
    let got = other_landing(&apart, beam, &[5], true);
    assert!(
        got.len() == 2 && got[1].contains("don't overlap"),
        "{got:?}"
    );
    let named = other_landing(&at, beam, &[5], false);
    assert_eq!(named, ["a refusal did not name the follower"]);
}

/// Two bodies whose middles are nearer than this overlap, µm.
const TOUCH: i64 = 300_000;

/// Why a start isn't used: the state was not reached, or a stop.
#[derive(Debug)]
enum Failed {
    NotReached(String),
    Stop(String),
    /// The world moved someone, and nobody who may have held a part: it ends that world only.
    World(String),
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

/// A crew as the served copy's tree has it: its load and that load's parent and slot, its grips' phase and who they
/// name, and the bodies of `bodies` that a `souls:member` link joins to it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Hold {
    crew: Id,
    load: Id,
    at: (Option<Id>, Option<u64>),
    phase: String,
    grips: Vec<Id>,
    members: Vec<Id>,
}

impl Hold {
    /// Who holds its load: named by its grips, which have not been released, and joined to it as a member.
    fn by(&self) -> Vec<Id> {
        let held = self.phase != "souls:released";
        (self.grips.iter().copied())
            .filter(|b| held && self.members.contains(b))
            .collect()
    }
}

/// Every crew in the tree that its node's grips say anything of ([`Hold`]), wherever its node is: seating a part moves
/// its crew's node under it.
fn holds(w: &Seeded, bodies: &[Id]) -> Vec<Hold> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let mut out = Vec::new();
    let mut stack = vec![t.root()];
    while let Some(h) = stack.pop() {
        stack.extend_from_slice(t.children(h).expect("its children"));
        let n = t.node(h).expect("a node");
        if !n.kind().as_str().starts_with("mars:carry_activity@") {
            continue;
        }
        let crew = n.id();
        let Some(said) = worldd::engine::holds_on(t, crew) else {
            continue;
        };
        let load = t.handle(said.load).and_then(|h| t.node(h));
        let member = |b: &Id| {
            (t.links_at(*b).iter()).any(|e| {
                t.ty(e).as_str() == "souls:member"
                    && t.link(e.link).is_some_and(|l| l.1.contains(&crew))
            })
        };
        out.push(Hold {
            crew,
            load: said.load,
            at: load.map_or((None, None), |n| (n.parent(), n.slot())),
            phase: said.phase,
            grips: said.holds.iter().map(|x| x.body).collect(),
            members: bodies.iter().copied().filter(member).collect(),
        });
    }
    out
}

/// A world with the bay, the stand and its two frames, as a crew's frames come from it.
struct Yard {
    w: Seeded,
    run: Run,
    edits: Edits,
    hands: Vec<Hand>,
    rules: replica::tree::Rules,
    slots: BTreeMap<String, u64>,
    bay: Id,
    frames: [Id; 2],
    what: String,
}

impl Yard {
    fn new(tag: &str, souls: u64, what: &str) -> Result<Yard, Failed> {
        let d = scratch(tag);
        let (facts, slots) = yard_world(&d);
        let w = seed_entries(&d, &facts, souls, (52, -20), Some(&d.join("entries")));
        let (creator_id, actor) = creator(0xa8);
        static_creator(&w, creator_id);
        let socket = d.join("s");
        let run = Run::start(&w.dir, &socket);
        let (_, rules) = served_copy(&w);
        let mut y = Yard {
            edits: Edits::on(&socket, actor),
            hands: w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect(),
            run,
            rules,
            slots,
            bay: w.ground,
            frames: [w.ground; 2],
            what: what.to_owned(),
            w,
        };
        let made = y.batch(&[
            y.on_ground(1, "mars:rack_bay", BAY),
            y.on_ground(2, "mars:frame_stand", STAND),
        ])?;
        y.bay = made[&1];
        let frames = y.batch(&[
            y.in_slot(1, SEATED[0].0, made[&2], 1),
            y.in_slot(2, SEATED[1].0, made[&2], 2),
        ])?;
        y.frames = [frames[&1], frames[&2]];
        Ok(y)
    }

    fn place(&self, name: u64, kind: &str, parent: Id, at: Spot) -> Op {
        Op::Place {
            name,
            kind: full_kind(&self.rules, kind),
            parent: Ref::Node(parent),
            at,
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }
    }

    fn on_ground(&self, name: u64, kind: &str, (x, z): (i64, i64)) -> Op {
        let surface = self.w.ground;
        let at = Spot {
            slot: None,
            position: Vec3::new(x, 0, z),
            orientation: Quat::IDENTITY,
            support: Support::Surface { surface, height: 0 },
        };
        self.place(name, kind, surface, at)
    }

    fn in_slot(&self, name: u64, kind: &str, holder: Id, slot: u64) -> Op {
        let at = Spot {
            slot: Some(slot),
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        };
        self.place(name, kind, holder, at)
    }

    /// The creator's batch, or that the state isn't reached: its whole answer is said.
    fn batch(&mut self, ops: &[Op]) -> Result<BTreeMap<u64, Id>, Failed> {
        let got = self.edits.send(&self.w, ops);
        say!(
            "{}: the creator's batch of {}: {got:?}",
            self.what,
            ops.len()
        );
        match got.kind {
            1 => Ok(got.names),
            _ => Err(Failed::NotReached(format!(
                "SETUP: the creator's batch: {got:?}"
            ))),
        }
    }

    /// Souls `first` and `first + 1` seat frame `k` ([`seat_frame`]): frame 0 in `upright_a` by its north side, frame 1
    /// in `upright_b` by its south. Their crew, both still holding it.
    fn seat(&mut self, k: usize, first: usize) -> Result<Id, Failed> {
        let side = [-1, 1][k];
        seat_frame(
            &self.w,
            &mut self.hands[first..first + 2],
            (self.frames[k], self.bay, self.slots[SEATED[k].1]),
            (BAY.1 + side * 3 * M, BAY.1 + side * 1_448_000),
            &self.what,
        )
    }
}

/// KNOWN ANSWERS for who holds what ([`holds`]). A crew that has taken a frame holds it, and nobody else does; once it
/// has set it down nobody does, and one who has then left is no member. In another world: nobody before a crew takes a
/// frame; both of its crew once it's seated in `upright_a`; and both still, after one's leave is refused
/// `support.holders` (as in job 2's worlds). No start, and no result.
#[test]
fn loop_0_holds() {
    let what = "KNOWN ANSWERS: holds";
    let mut c = Crew::taken("slkh", 935_000, false).expect("NO RESULT: a crew with a frame");
    c.rest();
    let one = |c: &Crew| {
        let all = holds(&c.w, &c.bodies);
        say!("{what}: {all:?}");
        assert_eq!(all.len(), 1, "one crew");
        all[0].clone()
    };
    let held = one(&c);
    assert_eq!((held.crew, held.load), (c.crew, c.part));
    assert_eq!(held.at.0, Some(c.crew));
    let sorted = |mut v: Vec<Id>| {
        v.sort();
        v
    };
    assert_eq!(sorted(held.by()), sorted(c.bodies[..2].to_vec()));
    let got = c.hands[0].act("carry:set-down", c.crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "NO RESULT: the set-down: {got:?}");
    c.rest();
    let down = one(&c);
    assert_eq!(down.at.0, Some(c.w.ground));
    assert!(down.by().is_empty(), "NOBODY HOLDS IT: {down:?}");
    assert_eq!(sorted(down.members.clone()), sorted(c.bodies[..2].to_vec()));
    let got = c.hands[0].act("activity:leave", c.crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "NO RESULT: the leave: {got:?}");
    c.rest();
    let left = holds(&c.w, &c.bodies);
    say!("{what}: after the front's leave {left:?}");
    assert!(
        left.iter()
            .all(|h| !h.members.contains(&c.bodies[0]) && h.by().is_empty()),
        "ONE WHO LEFT: {left:?}"
    );
    drop(c);

    let mut y = Yard::new("slky", 2, what).expect("NO RESULT: a yard");
    let none = holds(&y.w, &[]);
    assert!(none.is_empty(), "NO CREW YET: {none:?}");
    let crew = y.seat(0, 0).expect("NO RESULT: a seated frame");
    let bodies: Vec<Id> = y.w.souls.iter().map(|s| body_of(&y.w, *s)).collect();
    let seated = |y: &Yard| {
        let all = holds(&y.w, &bodies);
        say!("{what}: seated {all:?}");
        assert_eq!(all.len(), 1, "one crew");
        let h = &all[0];
        assert_eq!((h.crew, h.load), (crew, y.frames[0]));
        assert_eq!(h.at, (Some(y.bay), Some(y.slots["upright_a"])));
        assert_eq!(sorted(h.by()), sorted(bodies.clone()), "BOTH HOLD IT");
    };
    seated(&y);
    let got = y.hands[0].act("activity:leave", crew, BTreeMap::new());
    say!("{what}: one's leave: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "support.holders"));
    seated(&y);
}

/// Souls 0 and 1 walk to `ends`, their own places at the ends of the beam that lies at `beam` (µm): first to 1 m past
/// them, then exactly there. Any step that isn't done means the state isn't reached. (A Soul has no body until its
/// first intent, C3.)
fn to_beam(
    w: &Seeded,
    hands: &mut [Hand],
    beam: (i64, i64),
    ends: [(i64, i64); 2],
) -> Result<(), Failed> {
    let mid = v3(beam.0, 0, beam.1);
    let ends = ends.map(|(x, z)| v3(x, 0, z));
    let past: Vec<(usize, Vec3)> = (0..2)
        .map(|k| {
            let (x, z) = metre_from(mid, ends[k]);
            (k, v3(ends[k].x + x, 0, ends[k].z + z))
        })
        .collect();
    walk_all(hands, w.ground, &past, "past the beam's ends")?;
    for k in 0..2 {
        let body = body_of(w, hands[k].soul);
        exactly(
            (&w.dir, &socket_of(w), w.ground),
            &mut hands[k],
            body,
            ends[k],
        )
        .map_err(|e| Failed::NotReached(format!("Soul {k} to its end: {e}")))?;
    }
    Ok(())
}

/// A crew of two (`hands`, its front first) takes `frame` from the stand, goes out of its line to `z_out`, along that
/// past the bay, then in to `z_in` (µm), and seats it in the bay's `slot`. Both still hold it: their crew. Any step that
/// isn't done means the state isn't reached.
fn seat_frame(
    w: &Seeded,
    hands: &mut [Hand],
    (frame, bay, slot): (Id, Id, u64),
    (z_out, z_in): (i64, i64),
    what: &str,
) -> Result<Id, Failed> {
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
    let at = rest()?;
    say!("{what}: SETUP: a frame is seated; its crew's front and back are at {at:?}");
    Ok(crew)
}

/// A served world whose crew of two has carried one beam from the pile to `beam_high_l` and seated it, and has then
/// taken another. The bay's two frames are each held by the two Souls who seated it, and nobody has left a crew.
struct Loop {
    w: Seeded,
    run: Run,
    hands: Vec<Hand>,
    bodies: Vec<Id>,
    part: Id,
    crew: Id,
    bay: Id,
    beam: Id,
    frames: [Id; 2],
    /// Each holder (Souls 2 to 5) and its crew.
    holders: Vec<(usize, Id)>,
    slots: BTreeMap<String, u64>,
    rows: Rows,
    what: String,
    /// The part after the second refusal (before it, the part at the take): the world's moves count from there.
    mark: usize,
    /// Whether the first hold-up has come: from then on, a follower that overlaps someone who holds a load is kept.
    watch: bool,
    /// Each Soul who holds a load and whose body Soul 1's, the follower's, overlapped at rest: who, its crew, when.
    overlaps: Vec<(usize, Id, String)>,
    /// Whether both refusals named the follower.
    named: bool,
    /// Everyone whose middle the load landed within 280 mm of, nearest first, and how far (µm).
    under: Vec<(usize, i64)>,
    /// Everyone who may have held a part since the last check that found no move by the world ([`Loop::unmoved`]).
    held: BTreeSet<Id>,
    /// Where the seated parts were when the carried beam was taken ([`Loop::structure`]).
    base: Vec<(Id, (Option<Id>, Option<u64>, Vec3))>,
}

/// What came of a Soul's own ways ([`Loop::alone`]), with every try and what needs others.
#[derive(Clone, Debug)]
enum Alone {
    Out(String),
    /// Its walk didn't get it out and its leave was refused, because it holds a part up: neither stuck for that alone,
    /// nor known to be free.
    HoldsUp(String),
    /// Every way tried failed: never "stuck for good".
    NotOut(String),
}

impl Loop {
    /// The creator's yard (the bay, the stand with its frames, and the four loose beams), then only the crews' own
    /// ordinary steps: Souls 2 and 3 seat upright_a and Souls 4 and 5 upright_b, each pair's first on its east side; all
    /// four stay in their crews and hold their frames. Souls 0 and 1 seat `take`'s first beam in `beam_high_l`, as the
    /// kept logs' carriers did, and then take its second with the same crew.
    fn make(tag: &str, take: &Take, what: &str) -> Result<Loop, Failed> {
        let mut y = Yard::new(tag, 6, what)?;
        let ops: Vec<Op> = (1..)
            .zip(PILE)
            .map(|(name, at)| y.on_ground(name, "mars:rack_beam", at))
            .collect();
        let beams = y.batch(&ops)?;
        let beam = |k: usize| beams[&(k as u64 + 1)];
        let crews = [y.seat(0, 2)?, y.seat(1, 4)?];
        let Yard {
            w,
            run,
            mut hands,
            slots,
            bay,
            frames,
            ..
        } = y;
        to_beam(&w, &mut hands, PILE[take.first.0], take.first.1)?;
        let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
        let crew = crew_of(&w, &mut hands[..2], &bodies[..2]);
        let mut l = Loop {
            w,
            run,
            hands,
            bodies,
            part: beam(take.first.0),
            crew,
            bay,
            beam: beam(take.first.0),
            frames,
            holders: vec![(2, crews[0]), (3, crews[0]), (4, crews[1]), (5, crews[1])],
            slots,
            rows: take.rows,
            what: what.to_owned(),
            mark: 0,
            watch: false,
            overlaps: Vec::new(),
            named: false,
            under: Vec::new(),
            held: BTreeSet::new(),
            base: Vec::new(),
        };
        l.record("SETUP: before the first beam's take")?;
        l.take("the first beam")?;
        let req = l.request("beam_high_l", None);
        let (mut n, mut got) = l.carry(&req)?;
        if got.reason == "souls:carry-blocked" {
            (_, n, got) = l.blocked("beam_high_l", n, &got)?;
        }
        say!("{what}: SETUP: the first beam's carry: walk {n} gave the last answer: {got:?}");
        if got.kind != 1 {
            return Err(Failed::NotReached(format!(
                "the first beam's carry: {got:?}"
            )));
        }
        l.record("SETUP: before the first beam's put")?;
        let put = BTreeMap::from([
            (1, l.bay.to_value()),
            (2, Value::Uint(l.slots["beam_high_l"])),
        ]);
        let got = l.hands[0].act("part:put", l.crew, put);
        say!("{what}: SETUP: the first beam's put: {got:?}");
        if got.kind != 1 {
            return Err(Failed::NotReached(format!("the first beam's put: {got:?}")));
        }
        l.record("SETUP: after the first beam's put")?;
        // Neither has left their crew, which holds nothing now: each walks to its end of the second beam.
        for h in &mut l.hands[..2] {
            h.crew = None;
        }
        to_beam(&l.w, &mut l.hands, PILE[take.second.0], take.second.1)?;
        l.part = beam(take.second.0);
        l.mark = all_parts(&l.w.dir).len();
        l.take("the second beam")?;
        Ok(l)
    }

    /// The crew takes `part` ([`Loop::part`]), or that the setup's step was refused.
    fn take(&mut self, what: &str) -> Result<(), Failed> {
        let take = BTreeMap::from([(1, self.part.to_value())]);
        let got = self.hands[0].act("part:take", self.crew, take);
        say!("{}: the take of {what}: {got:?}", self.what);
        match got.kind {
            1 => Ok(()),
            _ => Err(Failed::NotReached(format!("the take of {what}: {got:?}"))),
        }
    }

    /// As both seeds' crews did: a carry to `slot` whose load met something (`got`, at walk `n`) and was set down is
    /// taken again, then goes on by the first clear point the world named, which is the client's next for it
    /// (`blockedNext`, then `nextStep`). Gives that request, which of its walks gave the last answer, and that answer.
    fn blocked(&mut self, slot: &str, n: usize, got: &Got) -> Result<(String, usize, Got), Failed> {
        say!("{}: BLOCKED at walk {n}: {got:?}", self.what);
        self.record("after the carry was blocked")?;
        let key = format!(", then carry to {} ", show(self.crew));
        let via = (got.detail.split_once(&key))
            .and_then(|(_, rest)| rest.split([' ', ';']).next())
            .map(|p| p.trim_end_matches(',').to_owned());
        let Some(via) = via else {
            return Err(Failed::NotReached(format!(
                "a blocked carry that names no point: {got:?}"
            )));
        };
        self.take("the same beam again, its named next")?;
        self.record("after the take again")?;
        let req = self.request(slot, Some(&via));
        let (n, got) = self.carry(&req)?;
        Ok((req, n, got))
    }

    /// What the state must be for a world to count, as at all 24 of the kept run's hold-ups: each upright in its slot,
    /// held by its two Souls (a started crew under it, 2 member links, 0 kept, grips `souls:held`); the first beam in
    /// `beam_high_l`, joined to both uprights, and nothing else in the bay; and the carriers' crew, started, with 2
    /// member links and 0 kept, holding the second beam (grips `souls:carry`, naming both). Everything that isn't so.
    fn must(&self) -> Vec<String> {
        let (copy, _) = served_copy(&self.w);
        let t = copy.tree();
        let crews = crews_in(t, &self.bodies);
        let mut out = Vec::new();
        if crews.len() != 3 {
            out.push(format!("{} crews, not 3", crews.len()));
        }
        let sorted = |mut v: Vec<Id>| {
            v.sort();
            v
        };
        let mut want: Vec<(&str, Id, Id, Id, u64, Id, &str, usize)> = Vec::new();
        for k in 0..2 {
            let slot = self.slots[SEATED[k].1];
            let (crew, frame) = (self.holders[2 * k].1, self.frames[k]);
            want.push((
                SEATED[k].1,
                crew,
                frame,
                frame,
                slot,
                self.bay,
                "souls:held",
                2 * k + 2,
            ));
        }
        let (crew, ground) = (self.crew, self.w.ground);
        want.push((
            "the carried beam",
            crew,
            ground,
            self.part,
            1,
            crew,
            "souls:carry",
            0,
        ));
        for (what, crew, parent, load, slot, holder, phase, k) in want {
            let who = &self.bodies[k..k + 2];
            let ok = (crews.iter())
                .any(|c| crew_holds(c, (crew, parent), (load, holder, slot), phase, who));
            if !ok {
                out.push(format!("{what}: not as it must be: {crews:?}"));
            }
        }
        let (parent, slot, _) = where_is(&self.w, self.beam);
        if (parent, slot) != (Some(self.bay), Some(self.slots["beam_high_l"])) {
            out.push(format!("the first beam is in {parent:?}, slot {slot:?}"));
        }
        let joined = |part: Id| -> Vec<Id> {
            sorted(
                (t.links_at(part).iter())
                    .filter(|e| t.ty(e).as_str() == "mars:joint")
                    .filter_map(|e| t.link(e.link))
                    .flat_map(|l| l.1)
                    .filter(|end| *end != part)
                    .collect(),
            )
        };
        if joined(self.beam) != sorted(self.frames.to_vec()) {
            out.push(format!(
                "the first beam is joined to {:?}",
                joined(self.beam)
            ));
        }
        let seated = (t.handle(self.bay).and_then(|h| t.children(h))).map_or(0, <[_]>::len);
        if seated != 3 {
            out.push(format!("{seated} parts in the bay, not 3"));
        }
        out
    }

    /// Where the seated frames and beam are: each one's parent, slot and place.
    fn structure(&self) -> Vec<(Id, (Option<Id>, Option<u64>, Vec3))> {
        [self.frames[0], self.frames[1], self.beam]
            .map(|p| (p, where_is(&self.w, p)))
            .to_vec()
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
                "{}: RECORD: {when}: Soul {k} ({}): {off:?} µm from the load's box on the plan; {} µm from the seated beam's box; {:?} mm from the nearest box of the tree; middle to middle, each other Soul (which, µm) {:?}; its links with the crew {:?}",
                self.what,
                show(self.bodies[k]),
                off_square(box_, [p.x, p.z]),
                off_a_box(&self.w, *p),
                (0..at.len())
                    .filter(|o| *o != k)
                    .map(|o| (o, plan(*p, at[o])))
                    .collect::<Vec<_>>(),
                linked(&self.w, self.bodies[k], self.crew)
            );
        }
        let all = holds(&self.w, &self.bodies);
        self.held.extend(all.iter().flat_map(Hold::by));
        say!(
            "{}: RECORD: {when}: who holds what, by the tree's links and grips {all:?}; the seated frames and beam {:?}",
            self.what,
            self.structure()
        );
        for h in all.iter().filter(|h| h.crew != self.crew && self.watch) {
            for b in h.by() {
                let j = self.bodies.iter().position(|x| *x == b).expect("a Soul");
                let off = plan(at[1], at[j]);
                if off < TOUCH {
                    say!(
                        "{}: OVERLAP: {when}: the follower, Soul 1, is {off} µm from Soul {j}, who holds {} with crew {}: {:?} and {:?}",
                        self.what,
                        show(h.load),
                        show(h.crew),
                        at[1],
                        at[j]
                    );
                    if !self.overlaps.iter().any(|o| o.0 == j) {
                        self.overlaps.push((j, h.crew, when.to_owned()));
                    }
                }
            }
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

    /// Soul 0's `carry to <crew> <bay> <slot>`, by `via` when it has one.
    fn request(&self, slot: &str, via: Option<&str>) -> String {
        let via = via.map_or(String::new(), |v| format!(",\"via\":\"{v}\""));
        format!(
            "{{\"kind\":\"carry\",\"do\":\"to\",\"crew\":\"{}\",\"where\":\"{}\",\"slot\":\"{slot}\"{via}}}",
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
        let mut l = Loop::make(tag, take, what).map_err(|e| match e {
            Failed::NotReached(why) => Failed::Stop(format!(
                "A SETUP STEP WAS REFUSED, so the state is not reached. This is the final stop: {why}"
            )),
            e => e,
        })?;
        let taken = l.mark;
        l.base = l.structure();
        let reached = l.reach(what);
        say!("{what}: THE START GAVE: {reached:?}");
        // Reached or not: a holder of a seated frame moved at any time, or a carrier since the take, is a stop.
        let moves = moves_in(effects_of(&all_parts(&l.w.dir), 0))
            .map_err(|e| Failed::Stop(format!("the world's moves can't be read: {e}")))?;
        let holder = moves.iter().find(|(part, body, _)| {
            l.bodies[2..].contains(body) || (*part >= taken && l.bodies[..2].contains(body))
        });
        if let Some(moved) = holder {
            return Err(Failed::Stop(format!(
                "REPORT FIRST: A HOLDER MAY HAVE BEEN MOVED BY THE WORLD in the start: {moved:?}; reached {reached:?}"
            )));
        }
        l.kept_up(&l.base, "after the start")?;
        say!(
            "{what}: the follower's overlaps at rest by the start's end, with someone who holds a load: {:?}",
            l.overlaps
        );
        reached.map(|()| l)
    }

    /// [`Loop::start`], from the take on.
    fn reach(&mut self, what: &str) -> Result<(), Failed> {
        let l = self;
        let taken = l.mark;
        l.record("after the take")?;
        let mut req = l.request("beam_high_r", None);
        let (mut n, mut first) = l.carry(&req)?;
        if first.reason == "souls:carry-blocked" {
            (req, n, first) = l.blocked("beam_high_r", n, &first)?;
        }
        say!(
            "{what}: FIRST: walk {n} gave the last answer: {first:?}; about the seated beam: {}",
            l.would_walk_in(&first)
        );
        l.watch = l.would_walk_in(&first);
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
        let req = l.request("beam_high_r", Some(&via));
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
        let must = l.must();
        let follower = format!("{} would walk into ", show(l.bodies[1]));
        let named = [&first, &second]
            .iter()
            .all(|g| g.detail.starts_with(&follower));
        l.named = named;
        let not = differences(&l.rows, &two, named);
        let name = match not.is_empty() {
            true => "MATCHES THE KEPT RUN'S ROWS ON EVERY CHECK (a fresh world, not the kept one)",
            false => "NOT THE KEPT RUN'S CASE: it differs in a way that matters",
        };
        say!(
            "{what}: STATE CHECK: what it must be and isn't {must:?}; {name}: {not:?}; the follower from each holder (µm) {:?}; the follower named by both refusals {named}; every crew {:?}",
            (2..6)
                .map(|k| (k, plan(two[1], two[k])))
                .collect::<Vec<_>>(),
            crews_in(served_copy(&l.w).0.tree(), &l.bodies)
        );
        if !must.is_empty() {
            return Err(Failed::NotReached(format!(
                "the state must be, and isn't: {must:?}"
            )));
        }
        l.what = format!(
            "{} [{}]",
            l.what,
            if not.is_empty() { "matches" } else { "differs" }
        );
        match (held, one == two, moves.is_empty()) {
            (Ok(true), true, true) => Ok(()),
            (Err(e), ..) => Err(Failed::Stop(format!("the load can't be read: {e}"))),
            _ => Err(Failed::NotReached(
                "not held, not still, or moved by the world".to_owned(),
            )),
        }
    }

    /// The world's moves of anyone since the second refusal: none, or it fails. It's a stop if one is of anyone who may
    /// have held a part ([`Loop::held`]), or if a part has lost its support ([`Loop::kept_up`]); otherwise it ends this
    /// world only.
    fn unmoved(&mut self, when: &str) -> Result<(), Failed> {
        let now: BTreeSet<Id> = (holds(&self.w, &self.bodies).iter())
            .flat_map(Hold::by)
            .collect();
        self.held.extend(&now);
        let moves = moves_in(effects_of(&all_parts(&self.w.dir), self.mark))
            .map_err(|e| Failed::Stop(format!("{when}: the world's moves can't be read: {e}")))?;
        if moves.is_empty() {
            self.held = now;
            return Ok(());
        }
        if moves.iter().any(|m| self.held.contains(&m.1)) {
            return Err(Failed::Stop(format!(
                "REPORT FIRST: {when}: A HOLDER WAS MOVED BY THE WORLD: {moves:?}; who may have held a part {:?}",
                self.held
            )));
        }
        self.kept_up(&self.base, when)?;
        Err(Failed::World(format!(
            "{when}: the world moved someone, and nobody who may have held a part ({:?}): {moves:?}",
            self.held
        )))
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
            LiveOut::Undecided => Err(Failed::Stop(format!("{what}: {out:?}"))),
            // After a move by the world, this fails.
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

    /// After a set-down or a leave: once the load no longer changes (10 s at most), everything is said. Everyone whose
    /// middle a load on the ground is within 280 mm of is kept ([`Loop::under`]), to be tested. One whose place can't be
    /// read is a stop. Whether it is held.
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
            let Some(off) = off_boxes(pose, BEAM_BOX, *p) else {
                return Err(Failed::Stop(format!(
                    "{when}: how far the load is from Soul {k} can't be read: {pose:?}"
                )));
            };
            if off < RADIUS && !self.under.iter().any(|u| u.0 == k) {
                say!(
                    "{}: LANDED ON SOMEONE: {when}: the load is {off} µm from Soul {k}'s middle: load {pose:?}, places {at:?}",
                    self.what
                );
                self.under.push((k, off));
            }
        }
        self.under.sort_by_key(|u| u.1);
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

    /// Says each upright's holders as the structure rule counts them (its crew's member links and its kept shares), who
    /// holds it by its links and grips, and its joints. It's a stop if a seated frame or beam is anywhere else than in
    /// `before`, or an upright has no holder at all, or fewer than 2 with fewer than 2 joints. It also says how far each
    /// holder is on the plan from the middle of its hands, by this world's grips and frame, which decides nothing.
    fn kept_up(
        &self,
        before: &[(Id, (Option<Id>, Option<u64>, Vec3))],
        when: &str,
    ) -> Result<(), Failed> {
        let (copy, _) = served_copy(&self.w);
        let t = copy.tree();
        let at = self.rest()?;
        let crews = crews_in(t, &self.bodies);
        let mut none = Vec::new();
        for frame in self.frames {
            let on: Vec<&CrewAt> = crews.iter().filter(|c| c.parent == Some(frame)).collect();
            let count: u64 = on.iter().map(|c| c.counts()).sum();
            let who: Vec<Vec<String>> = (on.iter().filter_map(|c| c.hold.as_ref()))
                .map(|h| h.by().into_iter().map(show).collect())
                .collect();
            let joints = (t.links_at(frame).iter())
                .filter(|e| t.ty(e).as_str() == "mars:joint")
                .count();
            say!(
                "{}: SUPPORT: {when}: {}: {count} holders counted, of 2 needed (member links and kept shares {:?}); held by {who:?}; {joints} joints",
                self.what,
                show(frame),
                on.iter().map(|c| (c.links, c.kept)).collect::<Vec<_>>()
            );
            let ends = t.handle(frame).zip(t.handle(self.w.ground));
            let x = ends.and_then(|(f, g)| xform_to(t, f, g).ok());
            let said = on
                .iter()
                .filter_map(|c| worldd::engine::holds_on(t, c.crew));
            let hands: Vec<_> = said
                .flat_map(|s| s.holds)
                .map(|hold| {
                    let k = self.bodies.iter().position(|b| *b == hold.body);
                    let hands = x.as_ref().and_then(|x| x.point(hold.middle()).ok());
                    (k, hands, k.zip(hands).map(|(k, h)| plan(at[k], h)))
                })
                .collect();
            say!(
                "{}: HANDS: {when}: {} is at {:?}, turned {:?}; each holder by its grips (Soul, the middle of its hands, µm from it on the plan) {hands:?}",
                self.what,
                show(frame),
                x.as_ref().map(|x| x.pos),
                x.as_ref().map(|x| x.rot)
            );
            if count == 0 || (count < 2 && joints < 2) {
                none.push(show(frame));
            }
        }
        let after = self.structure();
        if after != before || !none.is_empty() {
            return Err(Failed::Stop(format!(
                "REPORT FIRST: {when}: a seated part lost its support or moved: too few holders and joints for {none:?}; {before:?} to {after:?}"
            )));
        }
        Ok(())
    }

    /// Soul `j`'s own walks with no crew named: 1 m west, north, south and east (for a Soul east of the bay, east, north,
    /// south and west) of where it stood in the first landed world, or of its own place if that's more than one tick's
    /// walk away. Each refusal's named next is followed once. It ends at the first that gets it out, or at one refused
    /// `in-a-crew`, which no other direction would change. Whether it's out.
    fn own_walks(&mut self, j: usize, said: &mut Vec<String>) -> Result<bool, Failed> {
        let start = v3(LANDED[j].0, 0, LANDED[j].1);
        let here = self.rest()?[j];
        let side = if here.x < BAY.0 { -1 } else { 1 };
        let ways = [
            ("away from the bay", side * M, 0),
            ("north", 0, -M),
            ("south", 0, M),
            ("toward the bay", -side * M, 0),
        ];
        for (way, x, z) in ways {
            let now = self.rest()?[j];
            let from = if plan(now, start) <= TICK_OFF {
                start
            } else {
                now
            };
            let to = v3(whole(from.x + x), 0, whole(from.z + z));
            let (out, got) = self.walk(j, to, way)?;
            said.push(format!(
                "walk {way} to ({}, {}): {} {:?}, {out:?}",
                to.x, to.z, got.kind, got.reason
            ));
            if out == LiveOut::Yes {
                return Ok(true);
            }
            if got.reason == "in-a-crew" {
                said.push("no other direction: the crew refuses any walk".to_owned());
                return Ok(false);
            }
            if got.kind == 1 {
                continue;
            }
            for (next, to) in nexts_of(&got, to, (x, z)) {
                let (out, got) = self.walk(j, to, &format!("{way}, its next: {next}"))?;
                said.push(format!(
                    "its next ({next}) to ({}, {}): {} {:?}, {out:?}",
                    to.x, to.z, got.kind, got.reason
                ));
                if out == LiveOut::Yes {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// Soul `j`'s own ways out, alone and in order: its own walks ([`Loop::own_walks`]); then, if it's still a member of
    /// its crew, its leave, once; then its own walks again. After a leave that's refused, no more is sent: its refusal's
    /// nexts all need others, and are only kept. Who holds what, the joints and the support are said before and after
    /// everything, and a seated part that loses its holders or moves is a stop ([`Loop::kept_up`]).
    fn alone(&mut self, j: usize, after: &str) -> Result<Alone, Failed> {
        let crew = (self.holders.iter().find(|h| h.0 == j)).map_or(self.crew, |h| h.1);
        say!("{}: SOUL {j} ALONE, tested {after}", self.what);
        self.record(&format!("before Soul {j}'s own ways"))?;
        let before = self.structure();
        self.kept_up(&before, &format!("before Soul {j}'s own ways"))?;
        let mut said = vec![format!("tested {after}")];
        let out = self.own_walks(j, &mut said)?;
        self.kept_up(&before, &format!("after Soul {j}'s own walks"))?;
        let mut how: fn(String) -> Alone = Alone::Out;
        if !out {
            how = Alone::NotOut;
            if linked(&self.w, self.bodies[j], crew).contains(&"souls:member".to_owned()) {
                let got = self.hands[j].act("activity:leave", crew, BTreeMap::new());
                say!("{}: Soul {j}'s own leave: {got:?}", self.what);
                let when = format!("after Soul {j}'s own leave");
                self.landed(&when)?;
                self.kept_up(&before, &when)?;
                said.push(format!(
                    "its own leave: {} {:?}: {:?}",
                    got.kind, got.reason, got.detail
                ));
                if got.kind == 1 {
                    if self.own_walks(j, &mut said)? {
                        how = Alone::Out;
                    }
                    self.kept_up(&before, &format!("after Soul {j}'s walks after its leave"))?;
                } else {
                    said.push(
                        "its leave's nexts need others, so they weren't tried alone".to_owned(),
                    );
                    if got.reason.starts_with("support.") {
                        how = Alone::HoldsUp;
                    }
                }
            }
        }
        let result = how(said.join("; "));
        say!("{}: SOUL {j} RESULT: {result:?}", self.what);
        Ok(result)
    }

    /// The crew's own set-down, and which limits its landing is outside of ([`other_landing`]): the first landed world's
    /// case, or a different one.
    fn land(&mut self) -> Result<Vec<String>, Failed> {
        let got = self.hands[0].act("carry:set-down", self.crew, BTreeMap::new());
        say!("{}: the crew's set-down: {got:?}", self.what);
        let held = self.landed("after the crew's set-down")?;
        if got.kind != 1 || held {
            return Err(Failed::Stop(format!(
                "the set-down: {got:?}, still held {held}"
            )));
        }
        let at = self.rest()?;
        let pose = (self.load(&at))
            .map_err(|e| Failed::Stop(format!("the landing: {e}")))?
            .1;
        let under: Vec<usize> = self.under.iter().map(|u| u.0).collect();
        let other = other_landing(&at, (pose.0, turned(pose.1)), &under, self.named);
        let name = match other.is_empty() {
            true => "THE SAME CASE as the first landed world, by the limits",
            false => "A DIFFERENT CASE from the first landed world",
        };
        say!(
            "{}: LANDING: {name}: {other:?}; landed on (Soul, µm) {:?}; overlaps {:?}",
            self.what,
            self.under,
            self.overlaps
        );
        self.what = format!(
            "{} [{}]",
            self.what,
            if other.is_empty() {
                "same landing"
            } else {
                "different landing"
            }
        );
        Ok(other)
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

/// World `n` of `case`: both carriers out, or a stop; then every holder's own ways ([`Loop::alone`]): first those the
/// load landed on or the follower overlapped, then the others. One who is not out in the ways tried is a stop.
fn run_case(l: &mut Loop, case: Case, n: usize) -> Result<String, Failed> {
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
                "Soul {k} is not out; out so far {out:?}; overlaps {:?}",
                l.overlaps
            )));
        }
    }
    l.kept_up(&l.base, "after the carriers' own steps")?;
    let mut said = match l.overlaps.is_empty() {
        true => "both carriers out; overlap not reached".to_owned(),
        false => format!("both carriers out; OVERLAP REACHED {:?}", l.overlaps),
    };
    let mut first: Vec<usize> = l.under.iter().map(|u| u.0).collect();
    first.extend(l.overlaps.iter().map(|o| o.0));
    first.extend(l.holders.iter().map(|h| h.0));
    let mut tested: Vec<usize> = Vec::new();
    for j in first {
        if j < 2 || tested.contains(&j) {
            continue;
        }
        let after =
            format!("after the case's own steps and Souls {tested:?}'s (not independent of them)");
        tested.push(j);
        match l.alone(j, &after)? {
            Alone::Out(tries) => said = format!("{said}; Soul {j}: out: {tries}"),
            other => {
                return Err(Failed::Stop(format!(
                    "Soul {j} is NOT OUT IN THE WAYS TRIED: {other:?}; before it {said}"
                )));
            }
        }
    }
    Ok(said)
}

/// Soul 3's one point, posted before its world: chosen from World A's kept places at the set-down.
const POINT_3: (i64, i64) = (57_490_000, -27_397_000);

/// Soul 3's world: after only the set-down, whatever its landing, Soul 3 walks to [`POINT_3`] and in no other direction.
/// If it's refused, each walk its refusal names is sent once; then, if it names its leave, that is, once, and if it's
/// accepted, the same walk again. Not out is a stop. Only if it's out, Souls 0, 2 and 4 try their own ways
/// ([`Loop::alone`]), after others' acts, and one who isn't out is a stop.
fn world_3(l: &mut Loop) -> Result<String, Failed> {
    l.land()?;
    l.kept_up(&l.base, "after only the set-down")?;
    let to = v3(POINT_3.0, 0, POINT_3.1);
    let from = l.rest()?[3];
    let far = plan(from, to).max(1);
    let way = ((to.x - from.x) * M / far, (to.z - from.z) * M / far);
    let crew = (l.holders.iter().find(|h| h.0 == 3)).expect("Soul 3").1;
    let (mut out, first) = l.walk(3, to, "first, after only the set-down")?;
    l.kept_up(&l.base, "after Soul 3's walk")?;
    let mut said = format!(
        "its walk: {} {:?}, {out:?}; landed on {:?}",
        first.kind, first.reason, l.under
    );
    if out != LiveOut::Yes && first.kind != 1 {
        for (next, p) in nexts_of(&first, to, way) {
            let got;
            (out, got) = l.walk(3, p, &format!("its next: {next}"))?;
            l.kept_up(&l.base, "after Soul 3's next")?;
            said = format!(
                "{said}; its next ({next}): {} {:?}, {out:?}",
                got.kind, got.reason
            );
            if out == LiveOut::Yes {
                break;
            }
        }
        if out != LiveOut::Yes && first.detail.contains("activity:leave") {
            let left = l.hands[3].act("activity:leave", crew, BTreeMap::new());
            say!("{}: Soul 3's own leave: {left:?}", l.what);
            l.landed("after Soul 3's own leave")?;
            l.kept_up(&l.base, "after Soul 3's own leave")?;
            said = format!("{said}; its leave: {} {:?}", left.kind, left.reason);
            if left.kind == 1 {
                let got;
                (out, got) = l.walk(3, to, "again, after its own leave")?;
                l.kept_up(&l.base, "after Soul 3's walk after its leave")?;
                said = format!(
                    "{said}; its walk again: {} {:?}, {out:?}",
                    got.kind, got.reason
                );
            }
        }
    }
    if out != LiveOut::Yes {
        return Err(Failed::Stop(format!(
            "Soul 3 is NOT OUT IN THE WAYS TRIED: {said}"
        )));
    }
    said = format!("SOUL 3 OUT ALONE, ONE WORLD: {said}");
    say!("{}: {said}", l.what);
    let mut tested = vec![3];
    for j in [0, 2, 4] {
        let after = format!("after others' acts: Souls {tested:?}'s (not independent of them)");
        tested.push(j);
        match l.alone(j, &after)? {
            Alone::Out(tries) => said = format!("{said}; Soul {j}: out: {tries}"),
            other => {
                return Err(Failed::Stop(format!(
                    "Soul {j} is NOT OUT IN THE WAYS TRIED: {other:?}; before it {said}"
                )));
            }
        }
    }
    Ok(said)
}

/// World A: after the crew's set-down, everyone it landed on tries their own ways first ([`Loop::alone`]). Only if they
/// are all out, so do the follower and its holder (Souls 1 and 3), and then the rest; each is said to come after the ones
/// before it. Nothing more is done once one isn't out, or holds a part up.
fn world_a(l: &mut Loop) -> Result<String, Failed> {
    l.land()?;
    let mut order: Vec<usize> = l.under.iter().map(|u| u.0).collect();
    order.extend([1, 3, 0, 5, 2, 4]);
    let mut said = format!("landed on {:?}", l.under);
    let mut tested: Vec<usize> = Vec::new();
    for j in order {
        if tested.contains(&j) {
            continue;
        }
        let after = match tested.is_empty() {
            true => "first, after only the set-down".to_owned(),
            false => format!("after Souls {tested:?} (not independent of them)"),
        };
        tested.push(j);
        let got = l.alone(j, &after)?;
        said = format!("{said}; Soul {j}: {got:?}");
        if !matches!(got, Alone::Out(_)) {
            return Ok(format!(
                "{said}; no one else was tested in this world after that"
            ));
        }
    }
    Ok(said)
}

/// World B: after the same set-down, the beam's carriers take it back up, by the client's own next after a set-down
/// (`carry lift`), or if that's refused by `part take`, each once; then everyone it had landed on (or, if nobody, each
/// holder whom the follower overlaps) tries their own ways: out, if they are, with others' help and never alone. If
/// neither takes it up, no one is tested.
fn world_b(l: &mut Loop) -> Result<String, Failed> {
    l.land()?;
    let mut under: Vec<usize> = l.under.iter().map(|u| u.0).collect();
    if under.is_empty() {
        under = l.overlaps.iter().map(|o| o.0).collect();
    }
    let mut up = false;
    for verb in ["carry:lift", "part:take"] {
        let got = l.hands[0].act(verb, l.crew, BTreeMap::from([(1, l.part.to_value())]));
        say!(
            "{}: the carriers take the beam back up by {verb}: {got:?}",
            l.what
        );
        l.record(&format!("after {verb}"))?;
        l.unmoved(&format!("after {verb}"))?;
        if got.kind == 1 {
            up = true;
            break;
        }
    }
    let mut said = format!(
        "landed on {:?}; tested {under:?}; the beam taken back up: {up}",
        l.under
    );
    if !up {
        return Ok(format!("{said}; no one was tested"));
    }
    for j in under {
        let got = l.alone(
            j,
            "after the beam's carriers took it back up, so never alone",
        )?;
        said = format!("{said}; with others' help, Soul {j}: {got:?}");
    }
    Ok(said)
}

/// The last worlds, all at K2: A, B and Soul 3's ([`world_a`], [`world_b`], [`world_3`]), then the posted cases (b) and
/// (c), as `LOOP_WORLDS` names them in order (`A`, `B`, `3`, `b` and `c`), each made once. A start that isn't reached, or
/// a move by the world of someone who held no part, ends only that world; a stop ends the job, and a refused setup step
/// is one.
#[test]
#[ignore = "the worlds after a landing: LOOP_WORLDS names them, and its known answers must have passed"]
fn loop_2_landing() {
    let worlds = std::env::var("LOOP_WORLDS").expect("NO RESULT: LOOP_WORLDS");
    let mut results: Vec<String> = Vec::new();
    for (n, world) in worlds.split(',').enumerate() {
        assert!(
            ["A", "B", "3", "b", "c"].contains(&world),
            "NO RESULT: world {world:?}"
        );
        let what = format!("WORLD {world}, K2");
        let result = match Loop::start(&format!("sn{n}"), &K2, &what) {
            Ok(mut l) => {
                say!("{}: REACHED", l.what);
                let done = match world {
                    "A" => world_a(&mut l),
                    "B" => world_b(&mut l),
                    "3" => world_3(&mut l),
                    "b" => run_case(&mut l, Case::B, 1),
                    _ => run_case(&mut l, Case::C, 1),
                };
                match done {
                    Ok(said) => format!("{}: {said}", l.what),
                    Err(Failed::World(why)) => format!("{}: ENDED THIS WORLD ONLY: {why}", l.what),
                    Err(why) => panic!("STOP: {}: {why:?}; before it {results:?}", l.what),
                }
            }
            Err(Failed::NotReached(why)) => format!("{what}: NOT REACHED: {why}"),
            Err(why) => panic!("STOP: {what}: in the start: {why:?}; before it {results:?}"),
        };
        say!("RESULT: {result}");
        results.push(result);
    }
    say!("ALL: {results:?}");
}

/// Step 2. One world at a time, and the first stop ends it (a refused setup step is one). Each case makes one world at
/// K1, then one at K2, whether or not they reach the state, and no more. A case that none reaches the state for is not
/// reached, and if case A is, no other case is run.
#[test]
#[ignore = "step 2 of #5644: its known answers must have passed"]
fn loop_1_cases() {
    let mut results: Vec<String> = Vec::new();
    let mut made = 0;
    for case in [Case::A, Case::B, Case::C] {
        let mut reached = 0;
        for (n, take) in TAKES.iter().enumerate() {
            let what = format!("CASE {case:?}, {}", take.name);
            let start = Loop::start(&format!("sl{made}"), take, &what);
            made += 1;
            let result = match start {
                Ok(mut l) => {
                    say!("{}: REACHED", l.what);
                    reached += 1;
                    match run_case(&mut l, case, n) {
                        Ok(said) => format!("{}: {said}", l.what),
                        Err(why) => panic!("STOP: {}: {why:?}; before it {results:?}", l.what),
                    }
                }
                Err(Failed::NotReached(why)) => format!("{what}: NOT REACHED: {why}"),
                Err(why) => {
                    panic!("STOP: {what}: in the start: {why:?}; before it {results:?}")
                }
            };
            say!("RESULT: {result}");
            results.push(result);
        }
        say!("CASE {case:?}: {reached} of its 2 worlds reached the state");
        if reached == 0 && matches!(case, Case::A) {
            panic!("NOT REACHED: {made} worlds: {results:?}");
        }
    }
    say!("ALL: {results:?}");
}

// The kept logs at one tick: nodes, links, grips and orders followed through a log's own records. No world is started,
// and for the one-bay run no file but each seed's log is opened.

/// A crew, where its node is, its state (2 is started) and how many holders that left it are still counted (`F_KEPT`),
/// how many `souls:member` links are at its node, and its grips ([`Hold`]), if its node says any.
#[derive(Clone, Debug, PartialEq, Eq)]
struct CrewAt {
    crew: Id,
    parent: Option<Id>,
    state: Option<u64>,
    kept: u64,
    links: usize,
    hold: Option<Hold>,
}

impl CrewAt {
    /// How many holders the structure rule (`Assembly::holders`, sim's structure) counts for the part this crew's node
    /// is under: its member links and its kept holders, when it's started. Worked out here, not the engine's reading.
    fn counts(&self) -> u64 {
        match self.state {
            Some(2) => self.links as u64 + self.kept,
            _ => 0,
        }
    }
}

const CREW_KIND: &str = "mars:carry_activity@";
const FIELDS: [u64; 3] = [
    replica::activity::F_STATE,
    sim::structure::F_KEPT,
    sim::activity::carry::grips::F_GRIPS,
];

fn number(v: Option<&Value>) -> Option<u64> {
    match v {
        Some(Value::Uint(n)) => Some(*n),
        _ => None,
    }
}

/// What a log's records say so far of each node (kind, parent and slot), the fields a crew is read by, and each link.
#[derive(Default)]
struct Track {
    nodes: BTreeMap<Id, (String, Id, Option<u64>)>,
    fields: BTreeMap<(Id, u64), Value>,
    links: BTreeMap<Id, (String, [Id; 2])>,
    /// A move to another parent that has left and not arrived: its node, and the frame it goes to.
    flights: BTreeMap<Id, (Id, replica::pose::Frame)>,
}

impl Track {
    fn remove(&mut self, node: Id) {
        let mut gone = vec![node];
        let mut k = 0;
        while k < gone.len() {
            let of = gone[k];
            gone.extend((self.nodes.iter()).filter(|(_, n)| n.1 == of).map(|n| *n.0));
            k += 1;
        }
        for id in &gone {
            self.nodes.remove(id);
        }
        self.fields.retain(|(id, _), _| !gone.contains(id));
        self.links
            .retain(|_, l| !l.1.iter().any(|end| gone.contains(end)));
    }

    fn put(&mut self, node: Id, frame: replica::pose::Frame) {
        if let Some(n) = self.nodes.get_mut(&node) {
            (n.1, n.2) = (frame.node, frame.slot);
        }
    }

    fn change(&mut self, change: &replica::effects::Change) {
        use replica::effects::Change;
        match change {
            Change::Create {
                node,
                kind,
                pose,
                fields,
                ..
            } => {
                let at = pose.frame;
                self.nodes
                    .insert(*node, (kind.as_str().to_owned(), at.node, at.slot));
                for f in FIELDS {
                    if let Some(v) = fields.get(&f) {
                        self.fields.insert((*node, f), v.clone());
                    }
                }
            }
            Change::Remove { node } => self.remove(*node),
            Change::Reparent { node, pose, .. } => self.put(*node, pose.frame),
            Change::Set {
                node, field, to, ..
            } => {
                if FIELDS.contains(field) {
                    self.fields.insert((*node, *field), to.clone());
                }
            }
            Change::Link { link, ty, ends, .. } => {
                self.links.insert(*link, (ty.as_str().to_owned(), *ends));
            }
            Change::Unlink { link } => {
                self.links.remove(link);
            }
            Change::Motion(_) => {}
        }
    }

    fn apply(&mut self, e: &replica::effects::Effect) {
        use replica::effects::{Body, TransferRec};
        match &e.body {
            Body::Changes(cs) => cs.iter().for_each(|c| self.change(&c.change)),
            Body::Transfer(TransferRec::Leave {
                transfer,
                node,
                pose,
                ..
            }) => {
                self.flights.insert(*transfer, (*node, pose.frame));
            }
            Body::Transfer(TransferRec::Arrive { transfer, carried }) => {
                carried.iter().for_each(|c| self.change(&c.change));
                if let Some((node, frame)) = self.flights.remove(transfer) {
                    self.put(node, frame);
                }
            }
            Body::Transfer(TransferRec::Settle { transfer }) => {
                if let Some((node, _)) = self.flights.remove(transfer) {
                    self.remove(node);
                }
            }
            Body::Transfer(TransferRec::Return { transfer, .. }) => {
                self.flights.remove(transfer);
            }
            Body::Time(_) | Body::Timers(_) => {}
        }
    }

    /// Each node that another is in and that no record made. A log's records make every node but the root, which the
    /// header makes (`Replica::start`), so on its own records alone this is the root, and nothing else.
    fn unmade(&self) -> std::collections::BTreeSet<Id> {
        (self.nodes.values().map(|n| n.1))
            .filter(|p| !self.nodes.contains_key(p))
            .collect()
    }

    /// Each Soul's body, by its `souls:body-of` link: (body, Soul).
    fn bodies(&self) -> Vec<(Id, Id)> {
        (self.links.values())
            .filter(|l| l.0 == "souls:body-of")
            .map(|l| (l.1[0], l.1[1]))
            .collect()
    }

    /// Each link of type `ty` at `node`: its other end.
    fn at(&self, node: Id, ty: &str) -> Vec<Id> {
        (self.links.values())
            .filter(|l| l.0 == ty && l.1.contains(&node))
            .map(|l| if l.1[0] == node { l.1[1] } else { l.1[0] })
            .collect()
    }

    fn crews(&self) -> Vec<CrewAt> {
        let bodies = self.bodies();
        (self.nodes.iter())
            .filter(|(_, n)| n.0.starts_with(CREW_KIND))
            .map(|(crew, n)| {
                let field = |f| self.fields.get(&(*crew, f));
                let members = self.at(*crew, "souls:member");
                let hold = field(FIELDS[2]).and_then(Holds::read).map(|h| Hold {
                    crew: *crew,
                    load: h.load,
                    at: (self.nodes.get(&h.load)).map_or((None, None), |l| (Some(l.1), l.2)),
                    phase: h.phase,
                    grips: h.holds.iter().map(|x| x.body).collect(),
                    members: (bodies.iter().map(|b| b.0))
                        .filter(|b| members.contains(b))
                        .collect(),
                });
                CrewAt {
                    crew: *crew,
                    parent: Some(n.1),
                    state: number(field(FIELDS[0])),
                    kept: number(field(FIELDS[1])).unwrap_or(0),
                    links: members.len(),
                    hold,
                }
            })
            .collect()
    }
}

/// [`Track::crews`] as the engine's own replica has them in its tree, each crew's body members in `bodies`' order.
fn crews_in(t: &replica::tree::Tree, bodies: &[Id]) -> Vec<CrewAt> {
    let mut out = Vec::new();
    let mut stack = vec![t.root()];
    while let Some(h) = stack.pop() {
        stack.extend_from_slice(t.children(h).expect("its children"));
        let n = t.node(h).expect("a node");
        if !n.kind().as_str().starts_with(CREW_KIND) {
            continue;
        }
        let crew = n.id();
        let joined = |b: Id| {
            (t.links_at(crew).iter()).any(|e| {
                t.ty(e).as_str() == "souls:member"
                    && t.link(e.link).is_some_and(|l| l.1.contains(&b))
            })
        };
        let hold = worldd::engine::holds_on(t, crew).map(|said| {
            let load = t.handle(said.load).and_then(|h| t.node(h));
            Hold {
                crew,
                load: said.load,
                at: load.map_or((None, None), |n| (n.parent(), n.slot())),
                phase: said.phase,
                grips: said.holds.iter().map(|x| x.body).collect(),
                members: bodies.iter().copied().filter(|b| joined(*b)).collect(),
            }
        });
        out.push(CrewAt {
            crew,
            parent: n.parent(),
            state: number(n.fields().get(&FIELDS[0])),
            kept: number(n.fields().get(&FIELDS[1])).unwrap_or(0),
            links: (t.links_at(crew).iter())
                .filter(|e| t.ty(e).as_str() == "souls:member")
                .count(),
            hold,
        });
    }
    out.sort_by_key(|c| c.crew);
    out
}

/// What differs between `track` and the engine's own replica of the same records, and how many nodes they have: each
/// node's kind, parent and slot, the links at it, and every crew.
fn differs(track: &Track, t: &replica::tree::Tree) -> (Vec<String>, usize) {
    let mut out = Vec::new();
    let (mut nodes, mut stack) = (0, vec![t.root()]);
    let mut at: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    for (link, l) in &track.links {
        for end in l.1 {
            at.entry(end).or_default().push(*link);
        }
    }
    while let Some(h) = stack.pop() {
        stack.extend_from_slice(t.children(h).expect("its children"));
        let n = t.node(h).expect("a node");
        let id = n.id();
        nodes += 1;
        let mine = track.nodes.get(&id);
        let same = mine.is_some_and(|m| {
            m.0 == n.kind().as_str() && m.2 == n.slot() && n.parent().is_none_or(|p| p == m.1)
        });
        if !same {
            out.push(format!(
                "{}: {mine:?}, not {:?} in {:?}, slot {:?}",
                show(id),
                n.kind().as_str(),
                n.parent().map(show),
                n.slot()
            ));
        }
        let mut theirs: Vec<Id> = t.links_at(id).iter().map(|e| e.link).collect();
        theirs.sort();
        theirs.dedup();
        let mut mine = at.get(&id).cloned().unwrap_or_default();
        mine.sort();
        mine.dedup();
        if mine != theirs {
            out.push(format!("{}: links {mine:?}, not {theirs:?}", show(id)));
        }
    }
    if nodes != track.nodes.len() {
        out.push(format!("{} nodes, not {nodes}", track.nodes.len()));
    }
    let bodies: Vec<Id> = track.bodies().iter().map(|b| b.0).collect();
    let (mine, theirs) = (track.crews(), crews_in(t, &bodies));
    if mine != theirs {
        out.push(format!("crews {mine:?}, not {theirs:?}"));
    }
    (out, nodes)
}

/// Since which tick each body has held a load with a crew without a break: (crew, load, body).
#[derive(Default)]
struct Since(BTreeMap<(Id, Id, Id), u64>);

impl Since {
    fn see(&mut self, tick: u64, now: &[(Id, Id, Id)]) {
        self.0.retain(|k, _| now.contains(k));
        for k in now {
            self.0.entry(*k).or_insert(tick);
        }
    }
}

/// Who holds what now: each (crew, load, body) by [`Hold::by`].
fn held_by(crews: &[CrewAt]) -> Vec<(Id, Id, Id)> {
    (crews.iter().filter_map(|c| c.hold.as_ref()))
        .flat_map(|h| h.by().into_iter().map(move |b| (h.crew, h.load, b)))
        .collect()
}

/// The rule that wrote a `souls:step-aside`, by its fields: the never-stuck ladder names the walker's order in field 2,
/// and a form's stalled walk names the walker itself (`worldd::unstick::stepped_aside`).
fn rule_of(fields: &BTreeMap<u64, Value>) -> &'static str {
    match (fields.get(&1), fields.get(&2)) {
        (Some(a), Some(b)) if a == b => "a form's stalled walk",
        (Some(_), Some(_)) => "the never-stuck ladder",
        _ => "not known",
    }
}

/// One record of a log, in order: a tick's inputs, or a part.
enum Read {
    Inputs(u64, Vec<sim::recorder::Input>),
    Part(usize, replica::effects::Part),
}

fn read_log(dir: &Path) -> Vec<Read> {
    let mut parts = 0;
    (sim::log::recover(&std::fs::read(dir.join("log")).expect("NO RESULT: the log")))
        .expect("NO RESULT: the log")
        .records
        .iter()
        .map(|r| {
            if sim::recorder::is_input(r) {
                let (tick, inputs) = sim::recorder::read(r).expect("NO RESULT: an input record");
                return Read::Inputs(tick, inputs);
            }
            parts += 1;
            Read::Part(
                parts - 1,
                replica::effects::Part::read(r).expect("NO RESULT: a part"),
            )
        })
        .collect()
}

/// A log followed record by record.
#[derive(Default)]
struct Follow {
    track: Track,
    since: Since,
    tick: u64,
    /// Each body's last row: the tick, and where.
    rows: BTreeMap<Id, (u64, Vec3)>,
    /// Each body's last order in the log's inputs, whose `soul` is its body's id (`answers.rs`): the tick it was taken
    /// at, and its verb.
    sent: BTreeMap<Id, (u64, String)>,
    /// The same by Soul, by each body's `souls:body-of` link.
    orders: BTreeMap<Id, (u64, String)>,
    /// When each Soul's client was last said to come or go: the tick, and whether it's here.
    here: BTreeMap<Id, (u64, bool)>,
}

impl Follow {
    fn take(&mut self, r: &Read) {
        use sim::recorder::Input;
        match r {
            Read::Inputs(tick, inputs) => {
                for i in inputs {
                    match i {
                        Input::Intent { soul, verb, .. } => {
                            self.sent.insert(*soul, (*tick, verb.as_str().to_owned()));
                        }
                        // #5644 on v0.152.0: its recorder has no `Presence` input (#5378 came later).
                        #[cfg(any())]
                        Input::Presence { here, away, whole } => {
                            if *whole {
                                let mut gone: Vec<Id> = self.here.keys().copied().collect();
                                gone.retain(|s| !here.contains(s) && self.here[s].1);
                                for s in gone {
                                    self.here.insert(s, (*tick, false));
                                }
                            }
                            for (souls, is) in [(here, true), (away, false)] {
                                for s in souls {
                                    if self.here.get(s).is_none_or(|h| h.1 != is) {
                                        self.here.insert(*s, (*tick, is));
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
            Read::Part(_, p) => {
                if let Some(Value::Uint(n)) = p.rest.get(&answers::TICK) {
                    self.tick = *n;
                }
                for (b, at) in rows_of(p) {
                    self.rows.insert(b, (self.tick, at));
                }
                if !p.effects.is_empty() {
                    p.effects.iter().for_each(|e| self.track.apply(e));
                    self.since.see(self.tick, &held_by(&self.track.crews()));
                }
            }
        }
        for (body, soul) in self.track.bodies() {
            if let Some(o) = self.sent.get(&body) {
                self.orders.insert(soul, o.clone());
            }
        }
    }

    /// What the grips of each crew that name `body` say, by the engine's own reader: each hold's body, grip, point and
    /// hands, the middle of those hands (where its reach is measured to) and where a holder of it stands, all µm in the
    /// load's own frame.
    fn grips_of(&self, body: Id) -> Vec<String> {
        (self.track.nodes.keys())
            .filter_map(|crew| {
                Some((
                    crew,
                    Holds::read(self.track.fields.get(&(*crew, FIELDS[2]))?)?,
                ))
            })
            .filter(|(_, h)| h.holds.iter().any(|x| x.body == body))
            .map(|(crew, h)| {
                let holds: Vec<_> = (h.holds.iter())
                    .map(|x| {
                        let stand = sim::activity::carry::grips::stance(x, Vec3::ZERO).0;
                        (
                            show(x.body),
                            &x.grip,
                            x.at,
                            x.hands,
                            ("middle", x.middle()),
                            ("stance", stand),
                        )
                    })
                    .collect();
                format!(
                    "GRIPS of {} on {}, phase {}, since {}: {holds:?}",
                    show(*crew),
                    show(h.load),
                    h.phase,
                    h.since
                )
            })
            .collect()
    }

    fn ago(&self, tick: u64) -> String {
        match self.tick.checked_sub(tick) {
            Some(n) => format!("{}.{:02} s before", n / 20, n % 20 * 5),
            None => format!("at tick {tick}, after this tick"),
        }
    }

    fn kind(&self, id: Id) -> String {
        (self.track.nodes.get(&id)).map_or("not there".to_owned(), |n| plain(&n.0).to_owned())
    }

    /// Each rack frame in the bay or held by a crew, and each crew: what the tree's links, grips and counts say.
    fn structure(&self) -> Vec<String> {
        let crews = self.track.crews();
        let mut out = Vec::new();
        for (id, n) in &self.track.nodes {
            if !["mars:rack_upright", "mars:rack_beam"].contains(&plain(&n.0)) {
                continue;
            }
            let on: Vec<&CrewAt> = crews.iter().filter(|c| c.parent == Some(*id)).collect();
            let named: Vec<&CrewAt> = (crews.iter())
                .filter(|c| c.hold.as_ref().is_some_and(|h| h.load == *id))
                .collect();
            let in_bay = self.kind(n.1) == "mars:rack_bay";
            if !in_bay && on.is_empty() && named.is_empty() {
                continue;
            }
            let held: Vec<String> = (self.since.0.iter())
                .filter(|(k, _)| k.1 == *id)
                .map(|(k, t)| format!("{} with {} since tick {t}", show(k.2), show(k.0)))
                .collect();
            out.push(format!(
                "PART {} ({}) in {} ({}), slot {:?}: held by its links and grips: {held:?}; holders counted by the crews whose node is under it: {} ({:?}); crews whose grips name it {:?}; joined to {:?}",
                show(*id),
                plain(&n.0),
                show(n.1),
                self.kind(n.1),
                n.2,
                on.iter().map(|c| c.counts()).sum::<u64>(),
                on.iter()
                    .map(|c| (show(c.crew), ("state", c.state), ("member links", c.links), ("kept", c.kept)))
                    .collect::<Vec<_>>(),
                named
                    .iter()
                    .map(|c| {
                        let h = c.hold.as_ref().expect("its grips");
                        (
                            show(c.crew),
                            h.phase.clone(),
                            h.grips.iter().map(|b| show(*b)).collect::<Vec<_>>(),
                        )
                    })
                    .collect::<Vec<_>>(),
                (self.track.at(*id, "mars:joint").into_iter())
                    .map(show)
                    .collect::<Vec<_>>()
            ));
        }
        out
    }

    /// Each Soul: its place, crews, what it holds, its last order and whether its client is there, and how far its body
    /// is from `from`.
    fn souls(&self, from: Vec3) -> Vec<String> {
        let mut bodies = self.track.bodies();
        bodies.sort();
        (bodies.into_iter())
            .map(|(b, soul)| {
                let row = self.rows.get(&b);
                let crews: Vec<String> = (self.track.at(b, "souls:member").into_iter())
                    .map(show)
                    .collect();
                let holds: Vec<String> = (self.since.0.iter())
                    .filter(|(k, _)| k.2 == b)
                    .map(|(k, t)| {
                        format!(
                            "{} ({}) with {} since tick {t}",
                            show(k.1),
                            self.kind(k.1),
                            show(k.0)
                        )
                    })
                    .collect();
                format!(
                    "SOUL {}: at {:?} (row {}), {:?} µm away; crews {crews:?}; holds {holds:?}; last order {:?}; client {:?}",
                    show(b),
                    row.map(|r| r.1),
                    row.map_or("none".to_owned(), |r| self.ago(r.0)),
                    row.map(|r| plan(r.1, from)),
                    (self.orders.get(&soul)).map(|o| format!("{} {}", o.1, self.ago(o.0))),
                    (self.here.get(&soul)).map(|h| format!(
                        "{} since {}",
                        if h.1 { "here" } else { "away" },
                        self.ago(h.0)
                    ))
                )
            })
            .collect()
    }
}

/// KNOWN ANSWERS on made-up records, no world: [`Since`] starts again after a break and keeps its tick without one;
/// [`rule_of`] tells both of the engine's own step asides apart; [`CrewAt::counts`] counts members and kept holders of a
/// started crew only; and a [`Track`] follows a create, a move to another parent, a set, links, and a remove with
/// what's under it. It passes only if every check here holds.
#[test]
fn loop_0_read_made_up() {
    use replica::effects::{Body, Change, ChangeRec, TransferRec};
    use sim::unstick::{Record, Rung};
    let id = |n| Id::new(Scope([5; 16]), n).expect("an id");
    let (a, b, c) = (
        (id(1), id(2), id(3)),
        (id(1), id(2), id(4)),
        (id(5), id(2), id(3)),
    );
    let mut s = Since::default();
    for (tick, now, want) in [
        (10, vec![a, b], vec![(a, 10), (b, 10)]),
        (11, vec![a], vec![(a, 10)]),
        (12, vec![a, b], vec![(a, 10), (b, 12)]),
        (13, vec![], vec![]),
        (14, vec![c, a], vec![(a, 14), (c, 14)]),
    ] {
        s.see(tick, &now);
        let is: Vec<_> = s.0.iter().map(|(k, t)| (*k, *t)).collect();
        assert_eq!(is, want, "at tick {tick}");
    }

    let (ground, walker, body, order) = (id(10), id(11), id(12), id(13));
    let (from, to) = (v3(M, 0, M), v3(2 * M, 0, M));
    let ladder = worldd::unstick::entry(&Record {
        at: 1,
        who: walker,
        order,
        rung: Rung::StepAside {
            body,
            node: ground,
            from,
            to,
        },
    });
    let form = worldd::unstick::stepped_aside(1, walker, body, ground, from, to);
    let rule =
        |e: &replica::effects::Effect| rule_of(&e.events.as_ref().expect("an event")[0].fields);
    assert_eq!(rule(&ladder), "the never-stuck ladder");
    assert_eq!(rule(&form), "a form's stalled walk");

    let crew = |state, links, kept| CrewAt {
        crew: id(1),
        parent: None,
        state,
        kept,
        links,
        hold: None,
    };
    assert_eq!(crew(Some(2), 1, 1).counts(), 2);
    assert_eq!(crew(Some(2), 2, 0).counts(), 2);
    assert_eq!(crew(Some(1), 2, 1).counts(), 0);
    assert_eq!(crew(None, 2, 0).counts(), 0);

    let pose = |node: Id, slot: Option<u64>| replica::pose::Pose {
        frame: replica::pose::Frame { node, slot },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: match slot {
            Some(_) => Support::Slot,
            None => Support::Surface {
                surface: node,
                height: 0,
            },
        },
    };
    let mut t = Track::default();
    let create = |node: Id, kind: &str, at: replica::pose::Pose| Change::Create {
        node,
        kind: Name::new(kind).unwrap(),
        pose: at,
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let link = |link: Id, ty: &str, ends: [Id; 2]| Change::Link {
        link,
        ty: Name::new(ty).unwrap(),
        ends,
        owner: replica::world_model::End::First,
        audience: Audience::Everyone,
    };
    let effect = |body: Body| replica::effects::Effect {
        body,
        ..form.clone()
    };
    let changes = |cs: Vec<Change>| {
        effect(Body::Changes(
            cs.into_iter()
                .map(|change| ChangeRec {
                    change,
                    rest: BTreeMap::new(),
                })
                .collect(),
        ))
    };
    let (part, crew, soul, over) = (id(20), id(21), id(22), id(23));
    t.apply(&changes(vec![
        create(part, "mars:rack_upright@x", pose(ground, None)),
        create(crew, "mars:carry_activity@x", pose(ground, None)),
        create(over, "a:thing@x", pose(crew, Some(1))),
        link(id(30), "souls:member", [crew, body]),
        link(id(31), "souls:body-of", [body, soul]),
        Change::Set {
            node: crew,
            field: FIELDS[0],
            to: Value::Uint(2),
            by: None,
        },
    ]));
    let one = t.crews();
    assert_eq!((one.len(), one[0].links, one[0].counts()), (1, 1, 1));
    assert_eq!(
        (one[0].parent, t.bodies()),
        (Some(ground), vec![(body, soul)])
    );
    let leave = TransferRec::Leave {
        transfer: id(40),
        node: crew,
        lineage: Scope([5; 16]),
        zone: ground,
        pose: pose(part, Some(3)),
    };
    t.apply(&effect(Body::Transfer(leave)));
    assert_eq!(t.crews()[0].parent, Some(ground), "not until it arrives");
    t.apply(&effect(Body::Transfer(TransferRec::Arrive {
        transfer: id(40),
        carried: Vec::new(),
    })));
    assert_eq!(t.crews()[0].parent, Some(part));
    assert_eq!(t.nodes[&crew].2, Some(3));
    t.apply(&changes(vec![Change::Unlink { link: id(30) }]));
    assert_eq!(t.crews()[0].counts(), 0, "no member, none kept");
    t.apply(&changes(vec![Change::Remove { node: part }]));
    assert!(t.crews().is_empty() && !t.nodes.contains_key(&over));
    assert_eq!(t.bodies(), vec![(body, soul)], "its Soul is not under it");
}

/// KNOWN ANSWERS on six logs that this issue's own tests kept (job 5): nothing is served, and nothing is written. It
/// passes only if all of this holds:
/// - After every part of every log, [`Track`] and the engine's own replica have the same nodes (kind, parent, slot),
///   links and crews (parent, state, kept, member links, grips), by [`differs`].
/// - **Who holds a frame at a given tick:** in `loop_0_holds`'s first world, the bodies that hold the frame go, in
///   order, nobody, both, nobody, both, nobody: that test took it, set it down, took it again and set it down. In its
///   second, they go nobody, then both, who still hold it at the end, with `upright_a`'s frame counting 2 holders, as
///   the refused leave said. Each time the first of them began to hold it is the tick of the part that changed it.
/// - In its second world, its Souls' last orders are `activity:leave` and `activity:accept`, as that test sent them.
/// - In each of the four start worlds, both frames end with 2 counted holders, as Soul 2's refused leave said of its own.
#[test]
#[ignore = "reads logs that job 5 kept: LOOP_OWN names its folder"]
fn loop_0_read_worlds() {
    let own = std::env::var("LOOP_OWN").expect("NO RESULT: LOOP_OWN");
    let own = Path::new(&own);
    let mut worlds: Vec<PathBuf> = Vec::new();
    for under in ["loop_0_holds", "t"] {
        for d in std::fs::read_dir(own.join(under)).expect("NO RESULT: a folder of job 5's") {
            let w = d.expect("an entry").path().join("w");
            if w.join("log").is_file() {
                worlds.push(w);
            }
        }
    }
    worlds.sort();
    assert_eq!(worlds.len(), 6, "NO RESULT: the worlds found: {worlds:?}");
    let mut seen = Vec::new();
    for dir in &worlds {
        let home = dir.parent().and_then(Path::file_name).expect("a name");
        let name = home.to_string_lossy();
        let name = name.split('-').next().expect("a tag").to_owned();
        let w = kept_world(dir);
        let (full, _) = served_copy(&w);
        let mut copy = replica::apply::Replica::start(full.header().stored()).expect("a header");
        let mut f = Follow::default();
        // The root is the header's, not a record's: the tracker starts with it as the replica does. A second tracker,
        // on the records alone, as the kept logs are read, must find that the root is all they don't make.
        let (root, kind) = {
            let n = (copy.tree().node(copy.tree().root())).expect("the root");
            (n.id(), n.kind().as_str().to_owned())
        };
        f.track.nodes.insert(root, (kind, root, None));
        let mut bare = Track::default();
        let (mut parts, mut nodes) = (0, 0);
        let mut holders: Vec<(u64, Vec<Id>)> = vec![(0, Vec::new())];
        for r in read_log(dir) {
            f.take(&r);
            let Read::Part(n, p) = &r else { continue };
            if p.effects.is_empty() {
                continue;
            }
            copy.apply(p).expect("the log's own part applies");
            let (wrong, all) = differs(&f.track, copy.tree());
            assert!(wrong.is_empty(), "{name}: part {n}: {wrong:?}");
            p.effects.iter().for_each(|e| bare.apply(e));
            let unmade: Vec<Id> = bare.unmade().into_iter().collect();
            assert_eq!(
                unmade,
                [root],
                "{name}: part {n}: not made by the log's records"
            );
            (parts, nodes) = (parts + 1, all);
            let mut now: Vec<Id> = f.since.0.keys().map(|k| k.2).collect();
            now.sort();
            if holders.last().expect("one").1 != now {
                assert!(
                    f.since.0.is_empty() || f.since.0.values().any(|t| *t == f.tick),
                    "{name}: part {n}: {:?} at tick {}",
                    f.since.0,
                    f.tick
                );
                holders.push((f.tick, now));
            }
        }
        let counts: Vec<usize> = holders.iter().map(|h| h.1.len()).collect();
        let last = |k: usize| f.orders.get(&w.souls[k]).map(|o| o.1.clone());
        let frames: Vec<u64> = (f.track.nodes.iter())
            .filter(|(_, n)| plain(&n.0) == "mars:rack_upright" && f.kind(n.1) == "mars:rack_bay")
            .map(|(id, _)| {
                (f.track.crews().iter())
                    .filter(|c| c.parent == Some(*id))
                    .map(CrewAt::counts)
                    .sum()
            })
            .collect();
        say!(
            "OWN {name}: {parts} parts with entries agree with the replica, {nodes} nodes at the end; how many hold, in order {counts:?} {holders:?}; each bay frame's counted holders {frames:?}; the first two Souls' last orders {:?}, {:?}",
            last(0),
            last(1)
        );
        match name.as_str() {
            "slkh" => assert_eq!(counts, [0, 2, 0, 2, 0], "{name}"),
            "slky" => {
                assert_eq!((counts, frames), (vec![0, 2], vec![2]), "{name}");
                let want = ["activity:leave", "activity:accept"].map(|v| Some(v.to_owned()));
                assert_eq!([last(0), last(1)], want, "{name}");
            }
            _ => assert_eq!(frames, [2, 2], "{name}"),
        }
        seen.push(name);
    }
    assert_eq!(
        seen,
        ["slkh", "slky", "sl0", "sl1", "sl2", "sl3"],
        "each once"
    );
    say!("OWN: all six worlds' logs agree");
}

/// The state of both kept logs at every hold-up at the seated beam, at every named move by the world from 5 s before to
/// 5 s after it, and what changed after the last hold-up. It opens each seed's world `log` and nothing else. Before it
/// says anything, the same known answers as [`loop_0_kept`]'s must hold.
#[test]
#[ignore = "reads the one-bay run's kept logs: LOOP_KEPT names its folder"]
fn loop_0_read_kept() {
    let root = std::env::var("LOOP_KEPT").expect("NO RESULT: LOOP_KEPT");
    let held_up = |w: &Word| w.name == answers::MOVE_ENDED && w.how() == answers::CREW_HELD_UP;
    let mut runs = Vec::new();
    for (seed, skip, ups) in [("s1", 1, 23), ("s2", 0, 2)] {
        let dir = Path::new(&root).join(seed).join("world/world");
        assert!(dir.join("log").is_file(), "NO RESULT: no log for {seed}");
        let all = read_log(&dir);
        let parts: Vec<replica::effects::Part> = (all.iter())
            .filter_map(|r| match r {
                Read::Part(_, p) => Some(p.clone()),
                Read::Inputs(..) => None,
            })
            .collect();
        let mut bare = Track::default();
        parts
            .iter()
            .flat_map(|p| &p.effects)
            .for_each(|e| bare.apply(e));
        let unmade = bare.unmade();
        assert_eq!(
            unmade.len(),
            1,
            "NO RESULT: {seed}: not only the root is unmade: {unmade:?}"
        );
        let said = words(&parts);
        let at: Vec<(usize, Id)> = (said.iter().filter(|w| held_up(w)))
            .map(|w| (w.part, w.body().expect("NO RESULT: an end with no body")))
            .collect();
        assert_eq!(at.len(), ups, "NO RESULT: {seed}: the hold-ups");
        if seed == "s1" {
            let first = said.iter().find(|w| held_up(w)).expect("one");
            let near = (first.rows.keys())
                .filter(|b| {
                    (first.place(**b))
                        .is_some_and(|p| plan(p, v3(-6_951_000, 0, 19_858_000)) <= 2_000)
                })
                .count();
            assert_eq!(near, 1, "NO RESULT: {seed}: the first one's carrier");
        }
        let moves = moves_in(effects_of(&parts, 0)).unwrap_or_else(|e| panic!("NO RESULT: {e}"));
        say!(
            "{seed}: KNOWN ANSWERS hold ({ups} held-up ends); {} parts; NAMED MOVES BY THE WORLD, all checked below: {}",
            parts.len(),
            moves.len()
        );
        runs.push((seed, all, parts, at[skip..].to_vec(), moves));
    }
    for (seed, all, parts, ups, moves) in &runs {
        let mut f = Follow::default();
        // Each part's tick, as far as the log says.
        let mut tick = 0;
        let ticks: Vec<u64> = (parts.iter())
            .map(|p| {
                if let Some(Value::Uint(n)) = p.rest.get(&answers::TICK) {
                    tick = *n;
                }
                tick
            })
            .collect();
        let last_up = ups.last().expect("one").0;
        let mut before = Vec::new();
        for r in all {
            if let Read::Part(n, _) = r
                && let Some((_, body, full)) = moves.iter().find(|m| m.0 == *n)
            {
                say!(
                    "{seed}: WORLD MOVE in part {n}, tick {}, of {}: {full}",
                    ticks[*n],
                    show(*body)
                );
                for l in (f.structure().iter())
                    .chain(&f.grips_of(*body))
                    .chain(&f.souls(f.rows[body].1))
                {
                    say!("{seed}: WORLD MOVE, JUST BEFORE part {n}: {l}");
                }
            }
            f.take(r);
            let Read::Part(n, p) = r else { continue };
            let now = f.structure();
            // Within 5 s (100 ticks) of a move: every change, every row of the moved body, and what names it.
            for (m, body, _) in moves {
                if ticks[*n].abs_diff(ticks[*m]) > 100 {
                    continue;
                }
                let off = (ticks[*n] as i64 - ticks[*m] as i64) * 50;
                for (b, at) in rows_of(p).iter() {
                    say!(
                        "{seed}: NEAR MOVE {m}: {off} ms: a row of {}: {at:?}",
                        show(*b)
                    );
                }
                for l in now.iter().filter(|l| !before.contains(*l)) {
                    say!("{seed}: NEAR MOVE {m}: {off} ms: CHANGED TO {l}");
                }
                for e in &p.effects {
                    for ev in e.events.iter().flatten() {
                        let v = body.to_value();
                        let named =
                            e.envelope.node == *body || ev.fields.values().any(|x| holds_id(x, &v));
                        if named {
                            let rule = match ev.name.as_str() {
                                "souls:step-aside" => {
                                    format!(", written by {}", rule_of(&ev.fields))
                                }
                                _ => String::new(),
                            };
                            say!(
                                "{seed}: NEAR MOVE {m}: {off} ms: {} {} on {}{rule}",
                                ev.name.as_str(),
                                said(&ev.fields),
                                show(e.envelope.node)
                            );
                        }
                    }
                }
                if n == m
                    || (*n == 0 || ticks[*n - 1].abs_diff(ticks[*m]) > 100)
                    || ticks
                        .get(*n + 1)
                        .is_none_or(|t| t.abs_diff(ticks[*m]) > 100)
                {
                    for l in (now.iter())
                        .chain(&f.grips_of(*body))
                        .chain(&f.souls(f.rows[body].1))
                    {
                        say!("{seed}: NEAR MOVE {m}: {off} ms: STATE: {l}");
                    }
                }
            }
            for (k, (_, leader)) in ups.iter().enumerate().filter(|u| u.1.0 == *n) {
                let crews: Vec<CrewAt> = (f.track.crews().into_iter())
                    .filter(|c| f.track.at(*leader, "souls:member").contains(&c.crew))
                    .collect();
                let follower = (crews.iter().filter_map(|c| c.hold.as_ref()))
                    .filter(|h| h.phase == "souls:carry")
                    .flat_map(|h| h.by())
                    .find(|b| b != leader);
                let from = follower
                    .and_then(|b| f.rows.get(&b))
                    .map_or(Vec3::ZERO, |r| r.1);
                say!(
                    "{seed}: UP {k}: part {n}, tick {}; leader {}, follower {:?}; the leader's crews {crews:?}",
                    f.tick,
                    show(*leader),
                    follower.map(show)
                );
                for l in now.iter().chain(&f.souls(from)) {
                    say!("{seed}: UP {k}: {l}");
                }
            }
            if *n > last_up {
                for l in now.iter().filter(|l| !before.contains(*l)) {
                    say!(
                        "{seed}: AFTER THE LAST HOLD-UP: part {n}, tick {}: CHANGED TO {l}",
                        f.tick
                    );
                }
                for ev in p.effects.iter().flat_map(|e| e.events.iter().flatten()) {
                    if [
                        "souls:member-gone",
                        "souls:hold-kept",
                        "souls:carry-set-down",
                    ]
                    .contains(&ev.name.as_str())
                    {
                        say!(
                            "{seed}: AFTER THE LAST HOLD-UP: part {n}, tick {}: {} {}",
                            f.tick,
                            ev.name.as_str(),
                            said(&ev.fields)
                        );
                    }
                }
            }
            before = now;
        }
        say!(
            "{seed}: THE LOG'S END: tick {}, {} parts",
            f.tick,
            parts.len()
        );
        for l in f.structure().iter().chain(&f.souls(Vec3::ZERO)) {
            say!("{seed}: AT THE END: {l}");
        }
    }
}

// #5657: the walk round the bay, which uses this file's setup and readers. Only these lines are added for it.
// #5644 on v0.152.0: `round.rs` needs `carry::outline_at`, which came after v0.152.0; it isn't brought over.
#[cfg(any())]
#[path = "round.rs"]
mod round;
// #5644: the landing of the first beam's blocked carry. Only these lines are added for it.
#[path = "blocked_out.rs"]
mod blocked_out;
