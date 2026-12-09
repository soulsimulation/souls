//! A follow whose leader crossed a link (#7183). A standing `souls:follow` along a trail (`sim::orders`,
//! `skills::close::Follow`) walks the points its leader stood on by velocity, in close quarters: it never crosses a
//! link. When the leader stands on another node than its follower (through a doorway, up a stair), the world pauses
//! the follow and gives the follower one planned walk to where the leader stands, by the town's route as any walk:
//! shut doors asked to open under their rules, narrow links taken in turns, other bodies' room, support and
//! admission all as a walk's. When the walk has brought it onto its leader's node the follow takes up the trail again
//! there. A walk refused or ended short ends the follow by the walk's own reason (`souls:order-ended`), the follower
//! standing where the walk left it; any move of its own that takes its legs ends it displaced. Nothing here touches
//! the leader, the clock or any other body.
//!
//! A follower or leader that stands on no floor (seated, carried across a link) is left as it is: the trail waits
//! for its leader standing still, as it always has.
use std::collections::BTreeMap;

use replica::ids::Id;
use replica::pose::{Support, Vec3};
use replica::time::Micros;
use sim::orders::{DISPLACED, What};
use sim::walk::node_of;

use crate::bodies::{Ask, Asked, Bodies};

/// The followers the world is walking after their leaders, and how each walk ended.
#[derive(Default)]
pub struct Walks {
    /// By follower: its walk (by intent) and its order's intent.
    going: BTreeMap<Id, (Id, Id)>,
    /// How each of those walks ended, as the bodies' step said, until it is read.
    ended: BTreeMap<Id, Result<(), String>>,
}

/// Where `body` stands, when it stands on a floor: that floor's node and its point there.
fn standing(b: &Bodies, body: Id) -> Option<(Id, Vec3)> {
    let m = b.runner.controller.body(body)?;
    matches!(m.pose.support, Support::Surface { .. }).then(|| (node_of(m), m.pose.position))
}

impl Walks {
    /// The bodies' moves that ended this tick: those that were the world's walks after a leader are kept to read.
    pub fn ended(&mut self, ends: &[(Id, Result<(), String>)]) {
        for (id, how) in ends {
            if self.going.values().any(|(w, _)| w == id) {
                self.ended.insert(*id, how.clone());
            }
        }
    }

    /// One tick: each walk under way read, each follow whose leader is on another node handed to a walk. `mint`
    /// gives each new walk its intent id. The orders' ends go to `b.orders.log`, written with the tick's follow
    /// orders.
    pub fn keep(&mut self, b: &mut Bodies, mut mint: impl FnMut() -> Option<Id>, now: Micros) {
        for (follower, (walk, order)) in std::mem::take(&mut self.going) {
            let how = self.ended.remove(&walk);
            let leader = match b.orders.open(follower) {
                Some(o) if o.intent == order && b.orders.paused(follower) => match o.what {
                    What::Follow { leader, .. } => leader,
                    _ => continue,
                },
                // Ended while it walked (a cancel, its expiry, its leader gone): the walk stops where it is.
                _ => {
                    if b.moving(follower) == Some(walk) {
                        let _ = b.cancel(walk);
                    }
                    continue;
                }
            };
            match b.moving(follower) {
                Some(w) if w == walk => {
                    self.going.insert(follower, (walk, order));
                    continue;
                }
                // A move of its own took its legs.
                Some(_) => {
                    crate::orders::end(b, follower, DISPLACED, now);
                    continue;
                }
                None => {}
            }
            let here = standing(b, follower).map(|s| s.0);
            if here.is_some() && here == standing(b, leader).map(|s| s.0) {
                if crate::orders::unpause(b, follower).is_err() {
                    crate::orders::end(b, follower, DISPLACED, now);
                }
            } else if let Some(Err(why)) = how {
                crate::orders::end(b, follower, &why, now);
            }
            // Arrived, and the leader has gone on to another node: walked after again below.
        }
        let open: Vec<(Id, Id, Id, replica::effects::Actor)> = b
            .orders
            .opened()
            .filter_map(|o| match o.what {
                What::Follow {
                    leader,
                    beside: None,
                    at: None,
                    ..
                } if !self.going.contains_key(&o.body) => Some((o.body, leader, o.intent, o.actor)),
                _ => None,
            })
            .collect();
        for (follower, leader, order, actor) in open {
            let (Some(here), Some((node, point))) = (standing(b, follower), standing(b, leader))
            else {
                continue;
            };
            if here.0 == node {
                // Paused, and its leader came back onto its node: the trail again.
                if b.orders.paused(follower) && crate::orders::unpause(b, follower).is_err() {
                    crate::orders::end(b, follower, DISPLACED, now);
                }
                continue;
            }
            if b.moving(follower).is_some() {
                continue;
            }
            let Some(walk) = mint() else { continue };
            if !b.orders.paused(follower) && !crate::orders::pause(b, follower) {
                continue;
            }
            let started = b.start(vec![(
                walk,
                Asked {
                    body: follower,
                    actor,
                    ask: Ask::Walk {
                        node,
                        point: Some(point),
                        gait: None,
                    },
                    fallbacks: Vec::new(),
                },
            )]);
            match started.into_iter().find(|(id, _)| *id == walk) {
                Some((_, Ok(()))) => {
                    self.going.insert(follower, (walk, order));
                }
                Some((_, Err(r))) => crate::orders::end(b, follower, r.name, now),
                None => crate::orders::end(b, follower, sim::orders::NO_WAY, now),
            }
        }
    }
}
