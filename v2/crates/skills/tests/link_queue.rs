//! #7359: a walker waiting its turn at a link taken in turns (N8), within `QUEUE` of the link's near end, with no one
//! to stand aside for, keeps from a body at rest that is not waiting the distance the world says the two keep apart
//! at rest (`Host::apart`, from their sizes): it steps straight back from it to that distance, then stands. With no
//! answer from the world it stands where it is, as before.
//!
//! The host is a fake: open ground, a link whose owner takes it in turns and lets no one in, and one body at rest.

use std::collections::BTreeMap;

use replica::effects::{Change, Event, Refusal};
use replica::encode::{Name, Value};
use replica::host::{Answer, Ask, F_TURNS, Host, Near, Progress, Seen, Skill};
use replica::ids::{Id, Scope};
use replica::pose::{ControllerInput, Vec3};
use replica::time::Micros;
use skills::route::{Leg, QUEUE, Route};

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
            (self.rest, BTreeMap::new())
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

/// The walker 800 mm short of the link's near end, the body at rest 468 mm beside it (as at the bandstand's steps,
/// #6718), for 60 ticks: where the walker ends, and whether it still moved on the last tick.
fn wait_beside(world_apart: Option<i64>) -> (Vec3, Vec3, bool) {
    let mut g = Ground {
        at: Vec3::new(0, 0, -800_000),
        rest: Vec3::new(468_000, 0, -800_000),
        apart: world_apart,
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
    let mut moved = false;
    for _ in 0..60 {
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
    }
    (g.at, g.rest, moved)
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

#[test]
fn c7359_with_no_answer_from_the_world_a_waiter_stands_as_before() {
    let (at, rest, moved) = wait_beside(None);
    assert_eq!(at, Vec3::new(0, 0, -800_000), "it stands where it waits");
    assert_eq!(apart(at, rest), 468_000);
    assert!(!moved);
}
