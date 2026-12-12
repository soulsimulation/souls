//! #6719: a walker the guard holds a step short of a link's near end (within `NEAR_LINK`) by a body walking by asks
//! the world to carry it across only once the carry's straight start to the end keeps the guard's room from that body
//! (two radii and slack). The carry is the world's and the guard never sees it: in the crowd gate a walker held at 324 mm
//! was carried to 269 mm from a body in one tick. Once the body has walked on, it crosses: never held for good.
//!
//! The host is a fake: a passage as wide as the walker to a link not taken in turns, its near end at the origin, the
//! walker 150 mm short of it, and one body beside the end walking slowly east away from it (280 mm from the end at
//! first, 317 mm from the walker).

use std::collections::BTreeMap;

use replica::effects::{Change, Event, Refusal};
use replica::encode::{Name, Value};
use replica::host::{Answer, Ask, Host, Near, Progress, Seen, Skill};
use replica::ids::{Id, Scope};
use replica::pose::{ControllerInput, Vec3};
use replica::time::Micros;
use skills::route::{Leg, NEAR_LINK, ROOM, Route, SLACK};

const TICK: Micros = 50_000;
const SPEED: i64 = 1_400_000;
/// The walking body's speed east, µm a second: 2 mm a tick.
const BY: i64 = 40_000;

fn id(n: u64) -> Id {
    Id::new(Scope([9; 16]), n).expect("an id")
}

fn walker() -> Id {
    id(2)
}

fn other() -> Id {
    id(1)
}

fn link() -> Id {
    id(3)
}

struct Ground {
    at: Vec3,
    by: Vec3,
    input: Option<ControllerInput>,
    crossed: bool,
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
        } else if node == other() {
            (self.by, BTreeMap::new())
        } else if node == link() {
            (Vec3::ZERO, BTreeMap::new())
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
                id: other(),
                position: self.by,
                velocity: Vec3::new(BY, 0, 0),
            }])),
            Ask::Distance { .. } => None,
        }
    }
    fn apart(&self, _other: Id) -> Option<i64> {
        None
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
    fn cross(&mut self, _link: Id, _speed: i64) {
        self.crossed = true;
    }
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

#[test]
fn i6719_a_crossing_asked_short_of_the_link_never_carries_the_walker_into_a_body_walking_by() {
    let mut g = Ground {
        at: Vec3::new(0, 0, -150_000),
        by: Vec3::new(280_000, 0, 0),
        input: None,
        crossed: false,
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
    let room = 2 * ROOM + SLACK;
    let mut held_short = 0;
    for t in 0..400 {
        g.input = None;
        assert_eq!(run.step(&mut g), Progress::Going, "tick {t}");
        if g.crossed {
            // The carry's straight start ends on the link's near end: it keeps the guard's room from the body.
            let end = apart(Vec3::ZERO, g.by);
            println!(
                "#6719 crossing asked at tick {t}, {} mm short of the end, the end {} mm from the body (held short {held_short} ticks)",
                apart(g.at, Vec3::ZERO) / 1000,
                end / 1000
            );
            assert!(end >= room, "the end inside the body's room: {end} µm");
            return;
        }
        let v = g.input.map_or(Vec3::ZERO, |i| i.velocity);
        // A passage as wide as the walker: the mover keeps it on the line to the link (its sideways part slides).
        g.at = Vec3::new(
            (g.at.x + v.x * TICK / 1_000_000).clamp(-2_000, 2_000),
            0,
            g.at.z + v.z * TICK / 1_000_000,
        );
        g.by = Vec3::new(g.by.x + BY * TICK / 1_000_000, 0, g.by.z);
        assert!(
            apart(g.at, g.by) >= 300_000,
            "tick {t}: nearer the body than 300 mm"
        );
        if apart(g.at, Vec3::ZERO) <= NEAR_LINK {
            held_short += 1;
        }
    }
    panic!("never crossed: held for good at {:?}", g.at);
}
