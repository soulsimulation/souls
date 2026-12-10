//! #7549: a walk the world is carrying across a link keeps its crossing while its body shows `F_CROSSING`, even when
//! the world gives it a new route then (`F_ROUTE`). A route that crosses the same link is taken from that leg, and the
//! walk goes on from its next leg once it lands; any other waits until it lands. Mid-carry the body is off any surface,
//! so it never asks its way then (the world would refuse it) and never fails for it.
//!
//! The host is a fake: open ground, one link, and a world that refuses every way asked while the body is carried.

use std::cell::Cell;
use std::collections::BTreeMap;

use replica::effects::{Change, Event, Refusal};
use replica::encode::{Name, Value};
use replica::host::{Answer, Ask, F_CROSSING, F_ROUTE, Host, Progress, Seen, Skill};
use replica::ids::{Id, Scope};
use replica::pose::{ControllerInput, Vec3};
use replica::time::Micros;
use skills::route::{Leg, Route};

const TICK: Micros = 50_000;
const SPEED: i64 = 1_400_000;

fn id(n: u64) -> Id {
    Id::new(Scope([9; 16]), n).expect("an id")
}

fn walker() -> Id {
    id(2)
}

fn link() -> Id {
    id(3)
}

/// The walker's view of itself: where it stands, its fields, and what it asked.
struct Carried {
    at: Vec3,
    fields: BTreeMap<u64, Value>,
    towards: Cell<u32>,
    crossed: u32,
}

impl Host for Carried {
    fn now(&self) -> Micros {
        0
    }
    fn body(&self) -> Id {
        walker()
    }
    fn read(&self, node: Id) -> Option<Seen> {
        (node == walker()).then(|| Seen {
            id: node,
            kind: Name::new("souls:body").expect("a name"),
            parent: None,
            position: self.at,
            fields: self.fields.clone(),
        })
    }
    fn ask(&self, q: &Ask) -> Option<Answer> {
        match q {
            // Carried, the body is off any surface: the world refuses its way (`walk.ground-changed`).
            Ask::Toward { to, .. } => {
                self.towards.set(self.towards.get() + 1);
                (!self.fields.contains_key(&F_CROSSING)).then_some(Answer::Point(*to))
            }
            Ask::Near { .. } => Some(Answer::Near(Vec::new())),
            Ask::Distance { .. } => None,
        }
    }
    fn set_timer(&mut self, _after: Micros, _name: Name) -> Id {
        walker()
    }
    fn clear_timer(&mut self, _timer: Id) {}
    fn draw(&mut self) -> u64 {
        4
    }
    fn control(&mut self, _input: ControllerInput) {}
    fn cross(&mut self, _link: Id, _speed: i64) {
        self.crossed += 1;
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

/// An `F_ROUTE` value: route `n`, each leg `[x, y, z]` or `[x, y, z, link]`.
fn route_value(n: u64, legs: &[Leg]) -> Value {
    let int = |v: i64| match u64::try_from(v) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(v.unsigned_abs() - 1),
    };
    let legs = legs
        .iter()
        .map(|l| {
            let mut v = vec![int(l.to.x), int(l.to.y), int(l.to.z)];
            v.extend(l.link.map(|k| k.to_value()));
            Value::Array(v)
        })
        .collect();
    Value::Array(vec![Value::Uint(n), Value::Array(legs)])
}

/// The link's near end at the origin; past it, a point 2 m on.
fn legs() -> Vec<Leg> {
    vec![
        Leg {
            to: Vec3::ZERO,
            link: Some(link()),
        },
        Leg {
            to: Vec3::new(0, 0, 2_000_000),
            link: None,
        },
    ]
}

/// The walker at the link's near end asks to cross, and the world carries it (`F_CROSSING`) up a ramp; mid-carry the
/// world gives it `new` as route 1. Returns the walk, the host, and each carried tick's progress.
fn carried_with(new: &[Leg]) -> (Route, Carried, Vec<Progress>) {
    let mut g = Carried {
        at: Vec3::ZERO,
        fields: BTreeMap::new(),
        towards: Cell::new(0),
        crossed: 0,
    };
    let mut run = Route::new(legs(), SPEED, TICK);
    assert_eq!(
        run.step(&mut g),
        Progress::Going,
        "at the near end it asks to cross"
    );
    assert!(g.crossed >= 1, "it asked the world to carry it");
    g.fields.insert(F_CROSSING, link().to_value());
    let mut carried = Vec::new();
    for k in 1..=6 {
        g.at = Vec3::new(0, 15_000 * k, 70_000 * k);
        if k == 2 {
            g.fields.insert(F_ROUTE, route_value(1, new));
        }
        let towards = g.towards.get();
        carried.push(run.step(&mut g));
        assert_eq!(
            g.towards.get(),
            towards,
            "carried, it asks no way (tick {k})"
        );
    }
    (run, g, carried)
}

/// #7549: given a route that crosses the same link while carried, the walk neither fails nor turns back: it lands on
/// that route's next leg and walks it.
#[test]
fn a_walk_given_a_route_while_carried_keeps_its_crossing() {
    let mut new = legs();
    new[0].to = Vec3::new(0, 0, -100_000);
    new[1].to = Vec3::new(500_000, 100_000, 2_500_000);
    let (mut run, mut g, carried) = carried_with(&new);
    assert!(
        carried.iter().all(|p| *p == Progress::Going),
        "carried, it goes on: {carried:?}"
    );
    assert_eq!(run.legs, new, "the new route is taken");
    assert_eq!(
        run.leg, 0,
        "on the leg that crosses the link it is carried across"
    );
    // Landed: F_CROSSING gone, it stands on the far side and walks the new route's next leg.
    g.fields.remove(&F_CROSSING);
    g.at = Vec3::new(0, 100_000, 500_000);
    assert_eq!(run.step(&mut g), Progress::Going);
    assert_eq!(run.leg, 1, "landed, on the new route's next leg");
    assert_eq!(
        run.step(&mut g),
        Progress::Going,
        "it walks on, asking its way"
    );
}

/// #7549: a route that does not cross the link it is carried across waits until it lands, and is then walked from its
/// first leg.
#[test]
fn a_route_that_does_not_cross_the_carried_link_waits_until_it_lands() {
    let other = vec![Leg {
        to: Vec3::new(1_000_000, 100_000, 3_000_000),
        link: None,
    }];
    let (mut run, mut g, carried) = carried_with(&other);
    assert!(
        carried.iter().all(|p| *p == Progress::Going),
        "carried, it goes on: {carried:?}"
    );
    assert_eq!(run.legs, legs(), "the new route waits");
    g.fields.remove(&F_CROSSING);
    g.at = Vec3::new(0, 100_000, 500_000);
    assert_eq!(run.step(&mut g), Progress::Going, "landed");
    assert_eq!(run.step(&mut g), Progress::Going);
    assert_eq!(run.legs, other, "taken once it landed");
    assert_eq!(run.leg, 0);
}

/// #7549 (review): a route that crosses the carried link the other way (its leg walks to the link's other end first) is
/// not the same crossing: it waits until the body lands, never taken mid-carry and walked on in the wrong frame.
#[test]
fn a_route_across_the_carried_link_the_other_way_waits_until_it_lands() {
    let back = vec![
        Leg {
            to: Vec3::new(0, 100_000, 500_000),
            link: Some(link()),
        },
        Leg {
            to: Vec3::new(0, 0, -2_000_000),
            link: None,
        },
    ];
    let (run, _, carried) = carried_with(&back);
    assert!(
        carried.iter().all(|p| *p == Progress::Going),
        "carried, it goes on: {carried:?}"
    );
    assert_eq!(run.legs, legs(), "the route the other way waits");
}
