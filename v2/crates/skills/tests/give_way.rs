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
use replica::host::{
    Answer, Ask, F_GIVES_WAY, F_TURNS, F_WAITING, Host, Near, Progress, Seen, Skill,
};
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

/// No link on the strip.
const NO_LINKS: BTreeMap<Id, BTreeMap<u64, Value>> = BTreeMap::new();

/// One body's view of the strip for one tick: itself now, the others as they were, and the links' fields.
struct Strip<'a> {
    body: Id,
    now: Micros,
    was: &'a BTreeMap<Id, Was>,
    links: &'a BTreeMap<Id, BTreeMap<u64, Value>>,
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
        if let Some(fields) = self.links.get(&node) {
            return Some(Seen {
                id: node,
                kind: Name::new("souls:link").expect("a name"),
                parent: None,
                position: Vec3::ZERO,
                fields: fields.clone(),
            });
        }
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
                links: &NO_LINKS,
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
            links: &NO_LINKS,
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

/// #7122: a walker (id 2) held head-on, with no way round, by a body (id 1) that came toward it and stands, on the
/// strip by a link taken in turns that lets nobody in, its end at x 3 m. The walker walks to that link to wait its
/// turn when `to_link` (marked waiting from its first step: within `MARK` of the link's end, not yet in its queue), or
/// past it along the strip; the body stands marked waiting for that link when `marked`. Returns the first tick the
/// walker named the body as given way to, if it did.
fn held_by_a_link(to_link: bool, marked: bool) -> Option<i64> {
    let (a, b, link) = (id(1), id(2), id(99));
    let links = BTreeMap::from([(link, BTreeMap::from([(F_TURNS, Value::Uint(1))]))]);
    let mut was: BTreeMap<Id, Was> = [(a, Vec3::new(800_000 + IN * STEP, 0, 0)), (b, Vec3::ZERO)]
        .into_iter()
        .map(|(i, at)| {
            let mut fields = BTreeMap::new();
            if marked && i == a {
                fields.insert(
                    F_WAITING,
                    Value::Array(vec![link.to_value(), Value::Uint(2_200_000)]),
                );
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
    let end = Vec3::new(3_000_000, 0, 0);
    let on = Vec3::new(8_000_000, 0, 0);
    let legs = if to_link {
        vec![
            Leg {
                to: end,
                link: Some(link),
            },
            Leg { to: on, link: None },
        ]
    } else {
        vec![Leg { to: on, link: None }]
    };
    let mut run = Route::new(legs, SPEED, TICK);
    let (mut first, mut now) = (None, 0);
    for tick in 0..200i64 {
        let mut next = was.clone();
        let mut host = Strip {
            body: b,
            now,
            was: &was,
            links: &links,
            input: None,
            set: Vec::new(),
        };
        run.step(&mut host);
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
        // It comes toward the walker the first ticks (out of the link, or along to it), then stands.
        let other = next.get_mut(&a).expect("a body");
        if tick < IN {
            other.at.x -= STEP;
            other.velocity = Vec3::new(-SPEED, 0, 0);
        } else {
            other.velocity = Vec3::ZERO;
        }
        was = next;
        now += TICK;
        if to_link && tick == 0 {
            assert!(
                matches!(was[&b].fields.get(&F_WAITING), Some(Value::Array(m)) if !m.is_empty()),
                "the walker to the link marks itself waiting from its first step"
            );
        }
        if first.is_none()
            && was[&b]
                .fields
                .get(&F_GIVES_WAY)
                .and_then(|v| read_id(v).ok())
                == Some(a)
        {
            first = Some(tick);
        }
    }
    first
}

/// #7122: by a link taken in turns, the higher id gives way to one that came head-on, whether it is on its way to wait
/// its turn there itself or the other stands marked waiting for that link on its way back; one waiting at the very
/// link this walker waits for is that link's queue, and it is not given way to (the link keeps its own turns).
#[test]
fn c7122_by_a_link_taken_in_turns_the_higher_id_gives_way_until_the_queue() {
    let going = held_by_a_link(true, false);
    let past_one_waiting = held_by_a_link(false, true);
    let queue = held_by_a_link(true, true);
    println!(
        "#7122 strip by a link: the walker to the link gave way at tick {going:?}; one going past a body marked \
         waiting, at tick {past_one_waiting:?}; one in that body's queue, at tick {queue:?}"
    );
    assert!(
        going.is_some(),
        "a walker on its way to wait its turn gives way"
    );
    assert!(
        past_one_waiting.is_some(),
        "a walker gives way to one marked waiting that came head-on"
    );
    assert!(
        queue.is_none(),
        "one waiting for the same link is the queue: not given way to"
    );
}
