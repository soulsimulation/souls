//! Standing orders on served bodies: the existing order skills, real town ground and seat-change notifications. A
//! queue walks to its spot by the town's supported route (B7c, #3593): the existing planner's corner for the body's
//! admitted class, asked in the runner's own batch, never a straight line through furniture.
use std::cell::RefCell;
use std::collections::BTreeMap;

use crate::bodies::{Ask, Asked, Bodies};
use replica::effects::{Actor, Part, Refusal};
use replica::ids::Id;
use replica::intents::{Intent, Target};
use replica::kinds::sizes::Size;
use replica::pose::Vec3;
use replica::time::Micros;
use sim::mover::Body as Moved;
use sim::orders::{SlotAt, Where};
use sim::slots::Slots;
use sim::spots::Ground;
use sim::walk::town::Plans;
use skills::close::THERE;

type R<T> = Result<T, Refusal>;

/// A queueing body's way this tick: where it stood, the spot asked for, and the planner's corner toward it (none: the
/// planner refused the route).
struct Approach {
    at: Vec3,
    goal: Option<Vec3>,
    corner: Option<Vec3>,
}

struct World<'a> {
    ground: &'a mut dyn Ground,
    slots: &'a Slots,
    approaches: &'a BTreeMap<Id, Approach>,
}
impl Ground for World<'_> {
    fn stand(&self, n: Id, p: Vec3) -> Option<(Vec3, Vec3)> {
        self.ground.stand(n, p)
    }
    fn passage(&self, n: Id, p: Vec3) -> bool {
        self.ground.passage(n, p)
    }
    fn walk(&mut self, an: Id, a: Vec3, bn: Id, b: Vec3) -> Option<i64> {
        self.ground.walk(an, a, bn, b)
    }
}
impl Where for World<'_> {
    fn toward(&self, body: Id, to: Vec3) -> Option<Vec3> {
        let a = self.approaches.get(&body)?;
        if a.goal == Some(to) {
            a.corner
        } else {
            // A seat change moved this body's spot during the tick: it stands until its new spot's way is asked.
            Some(a.at)
        }
    }
    fn slot(&self, thing: Id) -> Option<SlotAt> {
        let p = self.slots.place(thing)?;
        Some(SlotAt {
            floor: p.floor,
            stand: p.stand().ok()?,
            point: p.point,
        })
    }
    fn way(&self, c: &sim::controller::Controller, body: Id, thing: Id) -> Option<Refusal> {
        self.slots.way_refused(c, body, thing)
    }
}
fn available(slots: &Slots, thing: Id) -> bool {
    slots
        .places_of(thing)
        .any(|p| !slots.full(thing, p.place.slot))
}

/// `body` is resolved by the authenticated actor's world membership, never taken from the submitted field.
pub fn accept(b: &mut Bodies, source: &Intent, body: Id, id: Id, now: Micros) -> R<()> {
    accept_with_arrival(b, source, body, id, now, false)
}

pub(crate) fn accept_precise_follow(
    b: &mut Bodies,
    source: &Intent,
    body: Id,
    id: Id,
    now: Micros,
) -> R<()> {
    accept_with_arrival(b, source, body, id, now, true)
}

fn accept_with_arrival(
    b: &mut Bodies,
    source: &Intent,
    body: Id,
    id: Id,
    now: Micros,
    precise: bool,
) -> R<()> {
    let mut intent = source.clone();
    intent.body = Some(body);
    if intent.verb.as_str() == "souls:queue"
        && let Some(replica::encode::Value::Text(act)) = intent.parameters.get(&1)
        && !matches!(act.as_str().rsplit(':').next(), Some("sit" | "lie"))
    {
        return Err(Refusal {
            name: "order-queue-act",
            detail: "a slot's sit or lie".into(),
        });
    }
    b.town.with_ground(|_, ground| {
        let w = World {
            ground,
            slots: &b.slots,
            approaches: &BTreeMap::new(),
        };
        if precise {
            b.orders.accept_precise_follow(
                &mut b.runner.controller,
                &w,
                &intent,
                id,
                now,
                b.runner.tick,
            )?;
        } else {
            b.orders
                .accept(&mut b.runner.controller, &w, &intent, id, now)?;
        }
        if intent.verb.as_str() == "souls:queue"
            && let Some(Target::Node(slot)) = intent.target
            && available(&b.slots, slot)
        {
            b.orders.freed(&w, slot);
        }
        Ok(())
    })
}

/// The planner's corner toward each queueing body's spot, read as any walker's is (K18b): the line it found last
/// tick, else the controller's dry run of the straight way, else asked of it now (the body stands this tick). Returns
/// the lines asked, for this tick's planner batch.
fn approaches(b: &mut Bodies, now: Micros) -> (BTreeMap<Id, Approach>, Vec<(Moved, Vec3)>) {
    let c = &b.runner.controller;
    let goals: Vec<(Moved, Size, Option<Vec3>)> = b
        .orders
        .approaches(c, now)
        .map(|(body, goal)| {
            let size = c.build(body.id).map_or(Size::Standard, |d| d.size);
            (*body, size, goal)
        })
        .collect();
    let asked = RefCell::new(Vec::new());
    let mut out = BTreeMap::new();
    for (body, size, goal) in goals {
        let corner = goal.and_then(|to| {
            // On its spot: the skill stands without asking, so the planner is not asked either.
            let (dx, dz) = (to.x - body.pose.position.x, to.z - body.pose.position.z);
            if i128::from(dx).pow(2) + i128::from(dz).pow(2) <= i128::from(THERE).pow(2) {
                return Some(to);
            }
            let view = b.town.view_for_size(size).ok()?;
            let plans = Plans {
                found: &b.planned.lines,
                asked: &asked,
            };
            let [x, z] = view.corner_planned(&body, to, &plans).ok()?;
            Some(Vec3::new(
                x,
                if [x, z] == [to.x, to.z] { to.y } else { 0 },
                z,
            ))
        });
        out.insert(
            body.id,
            Approach {
                at: body.pose.position,
                goal,
                corner,
            },
        );
    }
    (out, asked.into_inner())
}

/// Seat events wake the queue; its skills run before this tick's one controller step. Returns the lines its
/// approaches asked of the planner.
pub fn step(b: &mut Bodies, now: Micros) -> Vec<(Moved, Vec3)> {
    let (approaches, asked) = approaches(b, now);
    let changed = b.slots.changes();
    // A climb out of a seat (E11d) is seen as the body's own motion; its record is not kept here.
    let _ = b.slots.climbs();
    let (takes, mut staged) = b.town.with_ground(|_, ground| {
        let w = World {
            ground,
            slots: &b.slots,
            approaches: &approaches,
        };
        for slot in changed {
            if available(&b.slots, slot) {
                b.orders.freed(&w, slot);
            } else {
                b.orders.taken(&w, slot);
            }
        }
        b.orders.stage(&mut b.runner.controller, &w, now)
    });
    let followers = staged
        .controls
        .iter()
        .filter_map(|(body, _, _)| {
            matches!(
                &b.orders.open(*body)?.what,
                sim::orders::What::Follow { .. }
            )
            .then_some(*body)
        })
        .collect();
    for (_, refusal) in b
        .runner
        .guard_order_inputs(&mut b.town, &followers, &mut staged)
    {
        eprintln!("worldd: standing follow input refused: {refusal}");
    }
    b.orders.finish(&mut b.runner.controller, &staged, now);
    for t in takes {
        let actor = b
            .orders
            .log
            .iter()
            .rev()
            .find(|e| e.envelope.cause == replica::effects::Cause::Intent(t.intent))
            .map(|e| e.envelope.actor)
            .unwrap_or(Actor::World);
        let ask = if t.act.as_str().ends_with(":lie") {
            Ask::Lie { thing: t.slot }
        } else {
            Ask::Sit { thing: t.slot }
        };
        // Takes pass through the same reach, ownership, admission and move path as an ordinary sit.
        let _ = b.start(vec![(
            t.intent,
            Asked {
                body: t.body,
                actor,
                ask,
                fallbacks: Vec::new(),
            },
        )]);
    }
    asked
}

/// Restore the accepted order records in log order, after the bodies and seats have been restored.
pub fn resume(b: &mut Bodies, parts: &[Part], now: Micros) -> R<()> {
    b.town.with_ground(|_, ground| {
        let w = World {
            ground,
            slots: &b.slots,
            approaches: &BTreeMap::new(),
        };
        b.orders.resume(&mut b.runner.controller, &w, parts, now)?;
        let slots: std::collections::BTreeSet<Id> = b
            .runner
            .controller
            .ids()
            .filter_map(|body| match &b.orders.open(body)?.what {
                sim::orders::What::Queue { slot, .. } => Some(*slot),
                _ => None,
            })
            .collect();
        for slot in slots {
            if available(&b.slots, slot) {
                b.orders.freed(&w, slot);
            }
        }
        Ok(())
    })
}

/// Walks authorized by joined memberships use the same route and body admission as sent walks. A refused or
/// short walk remains visibly unfinished; it never pretends the member reached the entry's place.
pub fn member_steps(
    live: &replica::tree::Tree,
    b: &mut Bodies,
    e: &mut crate::engine::Engine,
    now: Micros,
) {
    // A remembered destination is not a live order: refused, short and completed walks are read again from
    // the current world. Only the same in-flight order suppresses another attempt.
    e.member_walks
        .retain(|body, old| b.moving(*body) == Some(old.join));
    let mut todo = e.member_places(&b.runner.controller);
    todo.extend(e.member_builds(live, &mut b.runner.controller, &mut b.slots, &b.town, now));
    let gone: Vec<_> = e
        .member_walks
        .iter()
        .filter(|(_, old)| {
            !todo
                .iter()
                .any(|w| w.body == old.body && w.join == old.join)
        })
        .map(|(body, old)| (*body, old.join))
        .collect();
    for (body, join) in gone {
        b.cancel(join);
        e.member_walks.remove(&body);
    }
    let mut done = Vec::new();
    for w in todo {
        let Some(body) = b.runner.controller.body(w.body) else {
            continue;
        };
        if sim::index::place_of(body).0 != w.node || body.pose.frame.slot.is_some() {
            continue;
        }
        let at = body.pose.position;
        let near = i128::from(at.x - w.point.x).pow(2) + i128::from(at.z - w.point.z).pow(2)
            <= i128::from(skills::route::AT_SPOT).pow(2);
        if near {
            b.cancel(w.join);
            e.member_walks.remove(&w.body);
            if w.crew {
                // The carry's admitted walk/turn owns its orientation. Never turn a loaded leader directly.
                continue;
            }
            let shape = replica::bodies::SkillShape {
                name: replica::encode::Name::new("souls:member-place").expect("literal name"),
                claims: vec![replica::bodies::Want::All(
                    replica::bodies::Class::Locomotion,
                )],
                blocks: Vec::new(),
                cancelled_by: Vec::new(),
            };
            if let Ok(driver) = b.runner.controller.claim(w.body, &shape) {
                let _ = b.runner.controller.set(
                    w.body,
                    driver,
                    sim::controller::Part::Facing(w.facing),
                );
                let _ = b.runner.controller.release(w.body, driver);
                done.push((w.activity, w.body));
            }
            continue;
        }
        if e.member_walks.get(&w.body) == Some(&w) && b.moving(w.body) == Some(w.join) {
            continue;
        }
        if b.moving(w.body).is_some_and(|id| id != w.join) {
            continue;
        }
        if let Err(r) = e.member_walk_said(live, &w, now) {
            eprintln!("worldd: member's walk was not written: {r}");
            continue;
        }
        b.runner.places_of([(w.join, w.activity)]);
        if w.crew {
            e.mark_walk(
                w.join,
                w.body,
                &BTreeMap::from([(crate::engine::CREW_WALK, w.activity.to_value())]),
            );
        }
        let result = b.start(vec![(
            w.join,
            Asked {
                body: w.body,
                actor: Actor::Soul(w.soul),
                ask: Ask::Walk {
                    node: w.node,
                    point: Some(w.point),
                    gait: None,
                },
                fallbacks: Vec::new(),
            },
        )]);
        let mut accepted = false;
        for (_, r) in result {
            accepted |= r.is_ok();
            if r.is_ok() && w.crew {
                e.walked(
                    live,
                    &mut b.runner.controller,
                    w.body,
                    w.join,
                    now,
                    true,
                    Some((w.node, w.point)),
                    w.heading,
                );
            }
            if let Err(r) = r {
                eprintln!("worldd: member's place remains unfinished: {r}");
            }
        }
        if accepted {
            e.member_walks.insert(w.body, w);
        }
    }
    match e.member_tree(live) {
        Ok(tree) => e.placed(&tree, &mut b.runner.controller, &done, now),
        Err(r) => eprintln!("worldd: member places were not completed: {r}"),
    }
}
