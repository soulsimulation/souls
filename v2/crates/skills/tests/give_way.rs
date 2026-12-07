//! #6775: giving way in a passage too narrow to go round a body, at the walk's own step. A walker held head-on by a
//! lower id with no way round it stands and names it on its own body (`F_GIVES_WAY`), for a bounded time and once;
//! and a walker passes a body at rest that names it one radius and slack off, where one that names nobody holds it.
//! The whole exchange between two walkers is `unstick`'s scene of a stair opening onto a narrow door, with #6185's
//! guard: without that guard a walker along the passage's side slides past, and is never held.
//!
//! The host is a fake: a strip of ground 218 mm wide for a body's centre (a 0.9 m passage), whose mover refuses any
//! step that would leave it and slides none, so no step closes on a body but one the walk's own guard let through.

use std::collections::BTreeMap;

use replica::effects::{Change, Event, Refusal, read_id};
use replica::encode::{Name, Value};
use replica::host::{Answer, Ask, F_GIVES_WAY, Host, Near, Progress, Seen, Skill};
use replica::ids::{Id, Scope};
use replica::pose::{ControllerInput, Vec3};
use replica::time::Micros;
use skills::route::{GIVE, GIVE_MOST, Leg, ROOM, Route, SLACK};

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

/// The one named passes: a body at rest against one side of the passage names the walker, and the walker, along
/// the other side 218 mm off, passes it nearer than the walk's whole room and never nearer than one radius and slack.
/// The same body naming nobody holds the walker: the control.
#[test]
fn c6775_the_one_named_passes_one_radius_and_slack_off_and_one_not_named_is_held() {
    let (a, b) = (id(1), id(2));
    let to = Vec3::new(8_000_000, 0, HALF);
    let mut out = Vec::new();
    for named in [true, false] {
        let mut was: BTreeMap<Id, Was> = [
            (a, Vec3::new(-600_000, 0, HALF)),
            (b, Vec3::new(195_000, 0, -HALF)),
        ]
        .into_iter()
        .map(|(i, at)| {
            let mut fields = BTreeMap::new();
            if named && i == b {
                fields.insert(F_GIVES_WAY, a.to_value());
            }
            (
                i,
                Was {
                    at,
                    velocity: Vec3::ZERO,
                    fields,
                },
            )
        })
        .collect();
        let mut run = Route::new(vec![Leg { to, link: None }], SPEED, TICK);
        let (mut nearest, mut arrived, mut now) = (i64::MAX, None, 0);
        for tick in 0..400i64 {
            let mut next = was.clone();
            let mut host = Strip {
                body: a,
                now,
                was: &was,
                input: None,
                set: Vec::new(),
            };
            let end = run.step(&mut host);
            let me = next.get_mut(&a).expect("a body");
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
            was = next;
            now += TICK;
            nearest = nearest.min(apart(was[&a].at, was[&b].at));
            if end != Progress::Going {
                arrived =
                    (end == Progress::Done && apart(was[&a].at, to) < 300_000).then_some(tick);
                break;
            }
        }
        println!(
            "#6775 strip, a body at rest {}: the walker arrived at tick {arrived:?}, nearest {} mm",
            if named {
                "naming the walker"
            } else {
                "naming nobody"
            },
            nearest / 1000
        );
        out.push((arrived, nearest));
    }
    let [(passed, near), (held, far)] = out[..] else {
        unreachable!()
    };
    assert!(passed.is_some(), "the one named passes and arrives");
    assert!(
        (ROOM + SLACK - 5_000..2 * ROOM + SLACK).contains(&near),
        "nearer than the whole room, never nearer than one radius and slack: {near} um"
    );
    assert!(
        held.is_none() && far >= 2 * ROOM + SLACK - 5_000,
        "one not named keeps its whole room: {held:?}, {far} um"
    );
}

/// A walker held by a lower id with no walk, which came toward it and stands in the strip's middle, no way round
/// it. Once named that body shuffles 5 mm to and fro every tick (so it never stands and never passes) or stands
/// still. The first and last tick the walker's mark named it, the ticks it did in all, and whether it does at the end.
fn held_by_one_that_never_passes(shuffles: bool) -> (i64, i64, i64, bool) {
    let (a, b) = (id(1), id(2));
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
    let (mut first, mut last, mut count, mut now) = (None, None, 0, 0);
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
        if shuffles && first.is_some() {
            let dx = if tick % 2 == 0 { 5_000 } else { -5_000 };
            other.at.x += dx;
            other.velocity = Vec3::new(dx * 1_000_000 / TICK, 0, 0);
        }
        was = next;
        now += TICK;
        if names(&was) {
            first.get_or_insert(tick);
            last = Some(tick);
            count += 1;
        }
        if end != Progress::Going {
            break;
        }
    }
    (
        first.expect("it gives way"),
        last.expect("it gives way"),
        count,
        names(&was),
    )
}

/// Nobody is frozen: a body that keeps moving ahead of the one giving way, and never passes, holds it `GIVE_MOST`
/// ticks at most, and is not given way to again while it stays near.
#[test]
fn c6775_one_that_never_passes_holds_the_giver_a_bounded_time_and_once() {
    let (first, last, count, named) = held_by_one_that_never_passes(true);
    println!(
        "#6775 strip, one that never passes: named from tick {first} to tick {last}, {count} ticks"
    );
    assert!(
        last - first <= i64::from(GIVE_MOST) + 1 && count == last - first + 1,
        "it gives way {GIVE_MOST} ticks at most, and once: from {first} to {last}, {count} ticks"
    );
    assert!(!named, "the mark is off at the end");
}

/// One that stands still where it is named took no way: the giver stands `GIVE` ticks for it, once, and its own step
/// back while it gives way does not start the count again (review of #6792).
#[test]
fn c6775_one_that_stands_still_holds_the_giver_give_ticks_and_once() {
    let (first, last, count, named) = held_by_one_that_never_passes(false);
    println!(
        "#6775 strip, one that stands still: named from tick {first} to tick {last}, {count} ticks"
    );
    assert!(
        last - first <= i64::from(GIVE) + 1 && count == last - first + 1,
        "it gives way {GIVE} ticks, and once: from {first} to {last}, {count} ticks"
    );
    assert!(!named, "the mark is off at the end");
}

/// Two walkers head-on along the strip's middle, where neither passes the other at all, and a body at rest behind the
/// lower id shuts its step back: the walk itself sets the mark. The higher id names the lower, the lower never names
/// the higher, and the higher stands for it `GIVE` ticks, once; the two are never nearer than the walk's whole room.
#[test]
fn c6775_two_walkers_head_on_the_higher_id_names_the_lower_once() {
    let (a, b) = (id(1), id(2));
    let goal = BTreeMap::from([
        (a, Vec3::new(8_000_000, 0, 0)),
        (b, Vec3::new(-7_000_000, 0, 0)),
    ]);
    // The body at rest stands outside the reach the higher id looks in for a third body.
    let mut was: BTreeMap<Id, Was> = [
        (a, Vec3::new(200_000, 0, 0)),
        (b, Vec3::new(900_000, 0, 0)),
        (id(3), Vec3::new(-150_000, 0, 0)),
    ]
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
    let mut runs: BTreeMap<Id, Route> = goal
        .iter()
        .map(|(&i, &to)| (i, Route::new(vec![Leg { to, link: None }], SPEED, TICK)))
        .collect();
    let (mut nearest, mut now) = (i64::MAX, 0);
    // The ticks each one's mark named the other: first, last and count.
    let mut named: BTreeMap<u64, (i64, i64, i64)> = BTreeMap::new();
    for tick in 0..400i64 {
        let mut next = was.clone();
        for (&who, run) in runs.iter_mut() {
            let mut host = Strip {
                body: who,
                now,
                was: &was,
                input: None,
                set: Vec::new(),
            };
            assert_eq!(run.step(&mut host), Progress::Going, "neither passes");
            let me = next.get_mut(&who).expect("a body");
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
        }
        was = next;
        now += TICK;
        nearest = nearest.min(apart(was[&a].at, was[&b].at));
        for (who, other) in [(a, b), (b, a)] {
            if was[&who]
                .fields
                .get(&F_GIVES_WAY)
                .and_then(|v| read_id(v).ok())
                == Some(other)
            {
                let n = named.entry(who.counter()).or_insert((tick, tick, 0));
                (n.1, n.2) = (tick, n.2 + 1);
            }
        }
    }
    println!(
        "#6775 strip, two walkers head-on: named (who: first, last, ticks) {named:?}; nearest {} mm",
        nearest / 1000
    );
    let &(first, last, count) = named.get(&2).expect("the higher id gives way");
    assert!(
        !named.contains_key(&1),
        "the lower id never gives way: {named:?}"
    );
    assert!(
        last - first <= i64::from(GIVE) + 1 && count == last - first + 1,
        "it gives way {GIVE} ticks, and once: from {first} to {last}, {count} ticks"
    );
    assert!(
        nearest >= 2 * ROOM + SLACK - 5_000,
        "never nearer than the walk's whole room: {nearest} um"
    );
}
