//! #6775: two walkers held head-on in a passage narrower than two bodies' room. Neither can go round the other, so the
//! higher id gives way: it stands and names the lower on its own body (`F_GIVES_WAY`), and the lower passes it one
//! radius and slack off. Both arrive, and the mark is taken off once the lower is past.
//!
//! The host is a fake: a strip of ground 218 mm wide for a body's centre (a 0.9 m passage), whose mover refuses any
//! step that would leave it and slides none, so no step closes on a body but one the walk's own guard let through.
//! The two walk in to where #6775's pair stood on the stair's landing: 292 mm apart, each against its own side.

use std::collections::BTreeMap;

use replica::effects::{Change, Event, Refusal, read_id};
use replica::encode::{Name, Value};
use replica::host::{Answer, Ask, F_GIVES_WAY, Host, Near, Progress, Seen, Skill};
use replica::ids::{Id, Scope};
use replica::pose::{ControllerInput, Vec3};
use replica::time::Micros;
use skills::route::{GIVE_MOST, Leg, ROOM, Route, SLACK};

const TICK: Micros = 50_000;
const SPEED: i64 = 1_400_000;
/// Half the strip's width for a body's centre, µm.
const HALF: i64 = 109_000;
/// The ticks a body is carried in toward the other at the start, and a tick's step at walking speed, µm.
const IN: i64 = 5;
const STEP: i64 = SPEED * TICK / 1_000_000;

fn id(n: u64) -> Id {
    Id::new(Scope([7; 16]), n).expect("an id")
}

/// A body as the others see it: as of the last tick.
#[derive(Clone)]
struct Was {
    at: Vec3,
    velocity: Vec3,
    fields: BTreeMap<u64, Value>,
}

/// One body's view of the strip for one tick: itself now, the others as they were.
struct Strip<'a> {
    body: Id,
    now: Micros,
    was: &'a BTreeMap<Id, Was>,
    input: Option<ControllerInput>,
    set: Vec<(u64, Value)>,
}

impl Host for Strip<'_> {
    fn now(&self) -> Micros {
        self.now
    }
    fn body(&self) -> Id {
        self.body
    }
    fn read(&self, node: Id) -> Option<Seen> {
        let w = self.was.get(&node)?;
        Some(Seen {
            id: node,
            kind: Name::new("souls:body").expect("a name"),
            parent: None,
            position: w.at,
            fields: w.fields.clone(),
        })
    }
    fn ask(&self, q: &Ask) -> Option<Answer> {
        match q {
            // A point on the strip is walked to straight; one off it, by the nearest point on it.
            Ask::Toward { to, .. } => Some(Answer::Point(Vec3::new(
                to.x,
                to.y,
                to.z.clamp(-HALF, HALF),
            ))),
            Ask::Near { radius } => {
                let me = self.was[&self.body].at;
                Some(Answer::Near(
                    self.was
                        .iter()
                        .filter(|(i, w)| {
                            **i != self.body
                                && (w.at.x - me.x).abs() <= *radius
                                && (w.at.z - me.z).abs() <= *radius
                        })
                        .map(|(i, w)| Near {
                            id: *i,
                            position: w.at,
                            velocity: w.velocity,
                        })
                        .collect(),
                ))
            }
            Ask::Distance { .. } => None,
        }
    }
    fn set_timer(&mut self, _after: Micros, _name: Name) -> Id {
        self.body
    }
    fn clear_timer(&mut self, _timer: Id) {}
    fn draw(&mut self) -> u64 {
        4
    }
    fn control(&mut self, input: ControllerInput) {
        self.input = Some(input);
    }
    fn cross(&mut self, _link: Id, _speed: i64) {}
    fn emit(&mut self, changes: Vec<Change>, _meaning: Option<Event>) -> Result<(), Refusal> {
        for c in changes {
            if let Change::Set { field, to, .. } = c {
                self.set.push((field, to));
            }
        }
        Ok(())
    }
}

fn apart(a: Vec3, b: Vec3) -> i64 {
    let (x, z) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
    (x * x + z * z).isqrt() as i64
}

#[test]
fn c6775_held_head_on_in_a_narrow_passage_the_higher_id_gives_way_and_the_lower_passes() {
    let (a, b) = (id(1), id(2));
    // Each walks in against its own side of the strip, carried the first `IN` ticks to where #6775's pair stood: 292 mm
    // apart and so inside the other's room (two radii and slack), where the guard lets neither nearer. Each walks to
    // a point 8 m on along its side, past the other by more than the walk's `CROWDED`, so neither ends as near as the
    // crowd allows.
    let start = [
        (a, Vec3::new(-IN * STEP, 0, HALF)),
        (b, Vec3::new(195_000 + IN * STEP, 0, -HALF)),
    ];
    let goal = BTreeMap::from([
        (a, Vec3::new(8_000_000, 0, HALF)),
        (b, Vec3::new(-7_805_000, 0, -HALF)),
    ]);
    let mut was: BTreeMap<Id, Was> = start
        .iter()
        .map(|&(i, at)| {
            (
                i,
                Was {
                    at,
                    velocity: Vec3::ZERO,
                    fields: BTreeMap::new(),
                },
            )
        })
        .collect();
    let mut runs: BTreeMap<Id, Route> = goal
        .iter()
        .map(|(&i, &to)| (i, Route::new(vec![Leg { to, link: None }], SPEED, TICK)))
        .collect();
    let mut done: BTreeMap<u64, i64> = BTreeMap::new();
    let (mut nearest, mut named, mut passed_at) = (i64::MAX, Vec::new(), None);
    let mut now = 0;
    for tick in 0..1_200i64 {
        if runs.is_empty() {
            break;
        }
        let mut next = was.clone();
        let ids: Vec<Id> = runs.keys().copied().collect();
        for who in ids {
            let mut host = Strip {
                body: who,
                now,
                was: &was,
                input: None,
                set: Vec::new(),
            };
            let end = runs.get_mut(&who).expect("a run").step(&mut host);
            let me = next.get_mut(&who).expect("a body");
            for (f, to) in host.set {
                me.fields.insert(f, to);
            }
            let v = host.input.map_or(Vec3::ZERO, |i| i.velocity);
            // Walking in: the first ticks' steps are the test's, straight along its side.
            let v = if tick < IN {
                Vec3::new(if who == a { SPEED } else { -SPEED }, 0, 0)
            } else {
                v
            };
            let to = Vec3::new(
                me.at.x + v.x * TICK / 1_000_000,
                0,
                me.at.z + v.z * TICK / 1_000_000,
            );
            // The mover: a step that would leave the strip is not taken, and nothing is slid.
            if to.z.abs() <= HALF && to != me.at {
                (me.at, me.velocity) = (to, v);
            } else {
                me.velocity = Vec3::ZERO;
            }
            if end != Progress::Going {
                assert_eq!(end, Progress::Done, "{} ended", who.counter());
                done.insert(who.counter(), tick);
                runs.remove(&who);
            }
        }
        was = next;
        now += TICK;
        nearest = nearest.min(apart(was[&a].at, was[&b].at));
        for (who, other) in [(a, b), (b, a)] {
            let names = was[&who]
                .fields
                .get(&F_GIVES_WAY)
                .and_then(|v| read_id(v).ok());
            if names == Some(other) && !named.contains(&(who.counter(), tick)) && named.len() < 4 {
                named.push((who.counter(), tick));
            }
        }
        if passed_at.is_none() && was[&a].at.x > was[&b].at.x {
            passed_at = Some(tick);
        }
    }
    let mark = was[&b].fields.get(&F_GIVES_WAY).cloned();
    println!(
        "#6775 strip: gave way (who, tick) {named:?}; the lower passed at tick {passed_at:?}; arrived (who, tick) \
         {done:?}; nearest {} mm; the mark at the end {mark:?}",
        nearest / 1000
    );
    assert_eq!(done.len(), 2, "both arrive: {done:?}");
    assert!(
        named.first().is_some_and(|n| n.0 == 2) && named.iter().all(|n| n.0 == 2),
        "the higher id gives way, never the lower: {named:?}"
    );
    assert!(passed_at.is_some(), "the lower passes it");
    assert!(
        nearest >= ROOM + SLACK - 5_000,
        "never nearer than one radius and slack: {nearest} um"
    );
    assert_eq!(
        mark,
        Some(Value::Array(Vec::new())),
        "the mark is taken off once the lower is past"
    );
}

/// Nobody is frozen: a body that keeps moving ahead of the one giving way, and never passes, holds it `GIVE_MOST`
/// ticks at most, and is not given way to again while it stays near.
#[test]
fn c6775_one_that_never_passes_holds_the_giver_a_bounded_time_and_once() {
    let (a, b) = (id(1), id(2));
    // The lower id has no walk: it comes toward the walker, then stands in the strip's middle, no way round it. Once named, it shuffles 5 mm to
    // and fro every tick, so it never stands and never passes.
    let mut was: BTreeMap<Id, Was> = [(a, Vec3::new(800_000 + IN * STEP, 0, 0)), (b, Vec3::ZERO)]
        .into_iter()
        .map(|(i, at)| {
            (
                i,
                Was {
                    at,
                    velocity: Vec3::ZERO,
                    fields: BTreeMap::new(),
                },
            )
        })
        .collect();
    let to = Vec3::new(8_000_000, 0, 0);
    let mut run = Route::new(vec![Leg { to, link: None }], SPEED, TICK);
    let names = |w: &BTreeMap<Id, Was>| {
        w[&b].fields.get(&F_GIVES_WAY).and_then(|v| read_id(v).ok()) == Some(a)
    };
    let (mut first, mut last, mut now) = (None, None, 0);
    for tick in 0..600i64 {
        let mut next = was.clone();
        let mut host = Strip {
            body: b,
            now,
            was: &was,
            input: None,
            set: Vec::new(),
        };
        let end = run.step(&mut host);
        let me = next.get_mut(&b).expect("a body");
        for (f, to) in host.set {
            me.fields.insert(f, to);
        }
        let v = host.input.map_or(Vec3::ZERO, |i| i.velocity);
        let at = Vec3::new(
            me.at.x + v.x * TICK / 1_000_000,
            0,
            me.at.z + v.z * TICK / 1_000_000,
        );
        if at.z.abs() <= HALF && at != me.at {
            (me.at, me.velocity) = (at, v);
        } else {
            me.velocity = Vec3::ZERO;
        }
        // It comes toward the walker the first ticks, then stands until it is named.
        let other = next.get_mut(&a).expect("a body");
        if tick < IN {
            other.at.x -= STEP;
            other.velocity = Vec3::new(-SPEED, 0, 0);
        } else {
            other.velocity = Vec3::ZERO;
        }
        if first.is_some() {
            let other = next.get_mut(&a).expect("a body");
            let dx = if tick % 2 == 0 { 5_000 } else { -5_000 };
            other.at.x += dx;
            other.velocity = Vec3::new(dx * 1_000_000 / TICK, 0, 0);
        }
        was = next;
        now += TICK;
        if names(&was) {
            first.get_or_insert(tick);
            last = Some(tick);
        }
        if end != Progress::Going {
            break;
        }
    }
    println!("#6775 strip, one that never passes: named from tick {first:?} to tick {last:?}");
    let (first, last) = (first.expect("it gives way"), last.expect("it gives way"));
    assert!(
        last - first <= i64::from(GIVE_MOST) + 1,
        "it gives way {GIVE_MOST} ticks at most, and once: from {first} to {last}"
    );
    assert!(!names(&was), "the mark is off at the end");
}
