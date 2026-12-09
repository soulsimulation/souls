//! #7359: a walker waiting its turn at a link taken in turns (N8), within `QUEUE` of the link's near end, with no one
//! to stand aside for, keeps from a body at rest that is not waiting the distance the world says the two keep apart
//! at rest (`Host::apart`, from their sizes): it steps straight back from it to that distance, then stands. With no
//! answer from the world it stands where it is, as before.
//!
//! The host is a fake: open ground, a link whose owner takes it in turns and lets no one in, and one body at rest.

use std::collections::BTreeMap;

use replica::effects::{Change, Event, Refusal};
use replica::encode::{Name, Value};
use replica::host::{Answer, Ask, F_TURNS, F_WAITING, Host, Near, Progress, Seen, Skill};
use replica::ids::{Id, Scope};
use replica::pose::{ControllerInput, Vec3};
use replica::time::Micros;
use skills::route::{KEEP, Leg, QUEUE, Route};

const TICK: Micros = 50_000;
const SPEED: i64 = 1_400_000;

fn id(n: u64) -> Id {
    Id::new(Scope([9; 16]), n).expect("an id")
}

fn walker() -> Id {
    id(2)
}

fn resting() -> Id {
    id(1)
}

fn link() -> Id {
    id(3)
}

/// The walker's view: itself and the body at rest, the link, and the world's distance apart (if it says one).
struct Ground {
    at: Vec3,
    rest: Vec3,
    apart: Option<i64>,
    /// The body at rest's waiting mark at the link, `[link, distance]`, if it waits.
    rest_waits: Option<u64>,
    input: Option<ControllerInput>,
    fields: BTreeMap<u64, Value>,
}

impl Host for Ground {
    fn now(&self) -> Micros {
        0
    }
    fn body(&self) -> Id {
        walker()
    }
    fn read(&self, node: Id) -> Option<Seen> {
        let (position, fields) = if node == walker() {
            (self.at, self.fields.clone())
        } else if node == resting() {
            let mark = self.rest_waits.map(|g| {
                (
                    F_WAITING,
                    Value::Array(vec![link().to_value(), Value::Uint(g)]),
                )
            });
            (self.rest, mark.into_iter().collect())
        } else if node == link() {
            (Vec3::ZERO, BTreeMap::from([(F_TURNS, Value::Uint(1))]))
        } else {
            return None;
        };
        Some(Seen {
            id: node,
            kind: Name::new("souls:body").expect("a name"),
            parent: None,
            position,
            fields,
        })
    }
    fn ask(&self, q: &Ask) -> Option<Answer> {
        match q {
            Ask::Toward { to, .. } => Some(Answer::Point(*to)),
            Ask::Near { .. } => Some(Answer::Near(vec![Near {
                id: resting(),
                position: self.rest,
                velocity: Vec3::ZERO,
            }])),
            Ask::Distance { .. } => None,
        }
    }
    fn apart(&self, other: Id) -> Option<i64> {
        (other == resting()).then_some(self.apart).flatten()
    }
    fn set_timer(&mut self, _after: Micros, _name: Name) -> Id {
        walker()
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
                self.fields.insert(field, to);
            }
        }
        Ok(())
    }
}

fn apart(a: Vec3, b: Vec3) -> i64 {
    let (x, z) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
    (x * x + z * z).isqrt() as i64
}

/// The walker at `from`, the link's near end at the origin, a body at rest at `rest`, for 80 ticks: where the walker
/// ends, whether it still moved on the last tick, and the least and most of its distance from the link's near end.
fn wait_near(world_apart: Option<i64>, from: Vec3, rest: Vec3) -> (Vec3, bool, i64, i64) {
    wait_queued(world_apart, from, rest, None)
}

/// As [`wait_near`], the body at rest waiting at the link `rest_waits` from its near end, if given.
fn wait_queued(
    world_apart: Option<i64>,
    from: Vec3,
    rest: Vec3,
    rest_waits: Option<u64>,
) -> (Vec3, bool, i64, i64) {
    let mut g = Ground {
        at: from,
        rest,
        apart: world_apart,
        rest_waits,
        input: None,
        fields: BTreeMap::new(),
    };
    let mut run = Route::new(
        vec![
            Leg {
                to: Vec3::ZERO,
                link: Some(link()),
            },
            Leg {
                to: Vec3::new(0, 0, 2_000_000),
                link: None,
            },
        ],
        SPEED,
        TICK,
    );
    let (mut moved, mut least, mut most) = (false, i64::MAX, 0);
    for _ in 0..80 {
        g.input = None;
        assert_eq!(run.step(&mut g), Progress::Going, "it waits its turn");
        let v = g.input.map_or(Vec3::ZERO, |i| i.velocity);
        let next = Vec3::new(
            g.at.x + v.x * TICK / 1_000_000,
            0,
            g.at.z + v.z * TICK / 1_000_000,
        );
        moved = next != g.at;
        g.at = next;
        let gap = apart(g.at, Vec3::ZERO);
        (least, most) = (least.min(gap), most.max(gap));
    }
    (g.at, moved, least, most)
}

/// As at the bandstand's steps (#6718): the walker 800 mm short of the link's near end, the body at rest 468 mm
/// beside it.
fn wait_beside(world_apart: Option<i64>) -> (Vec3, Vec3, bool) {
    let rest = Vec3::new(468_000, 0, -800_000);
    let (at, moved, ..) = wait_near(world_apart, Vec3::new(0, 0, -800_000), rest);
    (at, rest, moved)
}

/// The body at rest behind the waiter, farther from the link: straight back from it is into the link's mouth, which
/// the waiter never enters; it steps aside instead, and stands once apart.
#[test]
fn c7359_a_waiter_never_steps_into_the_mouth_to_keep_apart() {
    let rest = Vec3::new(0, 0, -950_000);
    let (at, moved, least, _) = wait_near(Some(560_000), Vec3::new(0, 0, -470_000), rest);
    println!(
        "#7359 body behind: ends {} mm from it, {} mm from the link at least",
        apart(at, rest) / 1000,
        least / 1000
    );
    assert!(least >= KEEP, "never in the mouth: {least}");
    assert!(apart(at, rest) >= 560_000, "apart");
    assert!(!moved, "then it stands");
}

/// The body at rest between the waiter and the link: straight back from it leaves the queue, which the waiter never
/// does; it keeps as far as the queue allows and stands.
#[test]
fn c7359_a_waiter_never_steps_out_of_the_queue_to_keep_apart() {
    // 500 mm apart: beyond the walk's own touch, so only the distance apart moves it; straight back leaves the queue.
    let rest = Vec3::new(0, 0, -680_000);
    let (at, moved, _, most) = wait_near(Some(560_000), Vec3::new(0, 0, -1_180_000), rest);
    println!(
        "#7359 body between: ends {} mm from it, {} mm from the link at most",
        apart(at, rest) / 1000,
        most / 1000
    );
    assert!(most <= QUEUE, "never out of the queue: {most}");
    assert!(apart(at, rest) > 500_000, "farther than it began");
    assert!(!moved, "then it stands");
}

#[test]
fn c7359_a_waiter_keeps_the_worlds_distance_apart_from_a_body_at_rest_not_waiting() {
    // Two medium bodies keep 780 mm apart at rest.
    let (at, rest, moved) = wait_beside(Some(780_000));
    println!(
        "#7359 waiter: ends {} mm from the body at rest, at {at:?}",
        apart(at, rest) / 1000
    );
    assert!(apart(at, rest) >= 780_000, "it keeps the distance apart");
    assert!(!moved, "then it stands");
    assert!(
        apart(at, Vec3::ZERO) <= QUEUE + 400_000,
        "near the link still"
    );
}

/// A queue keeps its bodies' sizes apart (as four did not on their way out by the bandstand's steps, #6718): a waiter
/// 400 mm behind one waiting ahead of it at the same link steps back to their distance apart. One waiting farther
/// back is not stepped from.
#[test]
fn c7359_a_waiter_keeps_apart_from_one_waiting_ahead() {
    let rest = Vec3::new(0, 0, -450_000);
    let (at, moved, _, most) = wait_queued(
        Some(560_000),
        Vec3::new(0, 0, -850_000),
        rest,
        Some(450_000),
    );
    println!(
        "#7359 waiting ahead: ends {} mm from it",
        apart(at, rest) / 1000
    );
    assert!(apart(at, rest) >= 560_000, "apart");
    assert!(most <= QUEUE);
    assert!(!moved, "then it stands");
    let rest = Vec3::new(0, 0, -1_150_000);
    let (at, ..) = wait_queued(
        Some(560_000),
        Vec3::new(0, 0, -750_000),
        rest,
        Some(1_150_000),
    );
    assert_eq!(
        at,
        Vec3::new(0, 0, -750_000),
        "it stands ahead of one waiting behind"
    );
}

#[test]
fn c7359_with_no_answer_from_the_world_a_waiter_stands_as_before() {
    let (at, rest, moved) = wait_beside(None);
    assert_eq!(at, Vec3::new(0, 0, -800_000), "it stands where it waits");
    assert_eq!(apart(at, rest), 468_000);
    assert!(!moved);
}
