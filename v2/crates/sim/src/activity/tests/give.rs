//! 0.133 R4, the give (the smallest part of E24, #2793): a held book offered to another Soul and accepted ends in a
//! free hand of the one who accepted, and the offer ends; at the accept the world checks again that the
//! giver still holds it (`give.not-held`), that the two stand within reach on one floor (`give.too-far`), and that the
//! taker has a free hand (`give.no-free-hand`), and a refused accept leaves the offer open. `cargo test -p sim give`.

use std::collections::{BTreeMap, BTreeSet};

use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Rest};
use replica::encode::Value;
use replica::ids::Id;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::time::Micros;
use replica::world_model::Audience;

use super::{BOOK, CHAIR, PAIR, World, family, header, n, part, rules, world};
use crate::activity::offer::GIVEN;
use crate::slots::hands::{hands, transfer};

impl World {
    /// A new book, in hand `hand` (0 or 1) of body `who`, written by the world.
    pub(super) fn hold(&mut self, who: usize, hand: usize) -> Id {
        let book = self.mint.mint().expect("an id");
        let slot = hands(&family())[hand].slot;
        let at = self.tree.to_state().next;
        let effect = Effect {
            envelope: Envelope {
                sequence: at,
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: self.bodies[who],
            },
            body: Body::Changes(vec![ChangeRec {
                change: Change::Create {
                    node: book,
                    kind: n(BOOK),
                    pose: Pose {
                        frame: Frame {
                            node: self.bodies[who],
                            slot: Some(slot),
                        },
                        position: Vec3::ZERO,
                        orientation: Quat::IDENTITY,
                        support: Support::Slot,
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        };
        let header = header(self.root);
        self.tree
            .commit(&header, &part(&header, &[effect]), &rules(&self.souls))
            .expect("the book held");
        self.acts.next = self.tree.to_state().next;
        book
    }

    /// Soul `who` offers `book` to body `to`, as a give of the pair kind.
    fn give(
        &mut self,
        who: usize,
        to: usize,
        book: Id,
        at: Micros,
    ) -> Result<Id, replica::effects::Refusal> {
        let ask = self.ask(who, at);
        let (body, asked) = (self.bodies[who], BTreeSet::from([self.bodies[to]]));
        self.acts.offer(
            &mut self.tree,
            &mut self.mint,
            &mut self.due,
            ask,
            body,
            &n(PAIR),
            &n("test:first"),
            self.root,
            asked,
            Some(book),
        )
    }

    fn take(&mut self, who: usize, offer: Id, at: Micros) -> Result<Id, replica::effects::Refusal> {
        let ask = self.ask(who, at);
        let body = self.bodies[who];
        self.acts.accept(
            &mut self.tree,
            &mut self.mint,
            &mut self.c,
            &mut self.due,
            ask,
            body,
            offer,
        )
    }

    /// The world's effects, committed in one part, each written by its node: `(node, audience, body)`.
    fn commit(&mut self, entries: Vec<(Id, Audience, Body)>) {
        let next = self.tree.to_state().next;
        let effects: Vec<Effect> = entries
            .into_iter()
            .enumerate()
            .map(|(k, (node, audience, body))| Effect {
                envelope: Envelope {
                    sequence: next + k as u64,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience,
                    node,
                },
                body,
                events: None,
                rest: Rest::new(),
            })
            .collect();
        let header = header(self.root);
        self.tree
            .commit(&header, &part(&header, &effects), &rules(&self.souls))
            .expect("committed");
        self.acts.next = self.tree.to_state().next;
    }

    /// Body `who` stood `x` µm east of the ground's origin.
    fn stand_at(&mut self, who: usize, x: i64) {
        let (body, root) = (self.bodies[who], self.root);
        let frame = Frame {
            node: root,
            slot: None,
        };
        let pose = Pose {
            frame,
            position: Vec3::new(x, 0, 0),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: root,
                height: 0,
            },
        };
        let change = Change::Reparent {
            node: body,
            from: frame,
            pose,
        };
        self.commit(vec![(
            body,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change,
                rest: Rest::new(),
            }]),
        )]);
    }

    /// Body `who` seated in a new chair standing `x` µm east of the ground's origin, or, when `deeper`, in a chair
    /// standing in another chair there (a floor above the ground's).
    fn seat_at(&mut self, who: usize, x: i64, deeper: bool) {
        let chair = if deeper {
            let under = self.chair(self.root, x);
            self.chair(under, 0)
        } else {
            self.chair(self.root, x)
        };
        let to = Frame {
            node: chair,
            slot: Some(1),
        };
        let id = self.mint.mint().expect("an id");
        let header = header(self.root);
        let moved = transfer(&header, self.bodies[who], Audience::Everyone, to, id);
        self.commit(moved.to_vec());
    }

    /// A new chair standing on `on`, `x` µm east of its origin: its slot 450 mm up and 200 mm east of its middle.
    fn chair(&mut self, on: Id, x: i64) -> Id {
        let chair = self.mint.mint().expect("an id");
        let slots = Value::Array(vec![Value::Array(
            [1, 200, 450, 0].map(Value::Uint).to_vec(),
        )]);
        let made = Change::Create {
            node: chair,
            kind: n(CHAIR),
            pose: Pose {
                frame: Frame {
                    node: on,
                    slot: None,
                },
                position: Vec3::new(x, 0, 0),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: on,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::from([(crate::ground::scene::F_SLOTS, slots)]),
        };
        self.commit(vec![(
            on,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: made,
                rest: Rest::new(),
            }]),
        )]);
        chair
    }

    /// The body and slot that hold `thing`.
    fn held_by(&self, thing: Id) -> (Option<Id>, Option<u64>) {
        let n = self
            .tree
            .handle(thing)
            .and_then(|h| self.tree.node(h))
            .expect("the thing");
        (n.parent(), n.slot())
    }
}

#[test]
fn a_book_given_and_accepted_ends_in_the_takers_free_hand() {
    let mut w = world(2, 41);
    let book = w.hold(0, 0);
    let offer = w.give(0, 1, book, 1_000).expect("offered");
    let before = w.acts.stream.len();
    assert_eq!(w.take(1, offer, 2_000).expect("accepted"), offer);
    let (parent, slot) = w.held_by(book);
    assert_eq!(parent, Some(w.bodies[1]), "in the taker's hand");
    assert_eq!(slot, Some(hands(&family())[0].slot), "its first free hand");
    // The transfer's leave and arrive (one part, as a hand's take), then the offer's end with the given event.
    let part = &w.acts.stream[before..];
    println!("give: {} effects", part.len());
    assert_eq!(part.len(), 3);
    assert!(
        part[..2]
            .iter()
            .all(|e| matches!(e.body, Body::Transfer(_))),
        "the transfer first"
    );
    let event = part[2]
        .events
        .as_ref()
        .and_then(|e| e.first())
        .expect("an event");
    assert_eq!(event.name.as_str(), GIVEN);
    assert!(
        w.tree.handle(offer).is_none(),
        "a give makes no activity node"
    );
    assert_eq!(
        w.take(1, offer, 3_000).expect_err("answered").name,
        "offer-missing",
        "a give is accepted once"
    );
}

#[test]
fn refused_by_name_and_the_offer_stays_open() {
    // Too far: bodies 0 and 2 stand 2 m apart.
    let mut w = world(3, 42);
    let book = w.hold(0, 0);
    let offer = w.give(0, 2, book, 1_000).expect("offered");
    assert_eq!(
        w.take(2, offer, 2_000).expect_err("too far").name,
        "give.too-far"
    );
    assert_eq!(w.held_by(book).0, Some(w.bodies[0]), "still the giver's");
    // No free hand: the taker holds a book in each hand; the offer stays open, and after a hand is free it goes.
    let mut w = world(2, 43);
    let book = w.hold(0, 0);
    let full = [w.hold(1, 0), w.hold(1, 1)];
    let offer = w.give(0, 1, book, 1_000).expect("offered");
    assert_eq!(
        w.take(1, offer, 2_000).expect_err("hands full").name,
        "give.no-free-hand"
    );
    assert_eq!(w.held_by(book).0, Some(w.bodies[0]));
    assert_eq!(w.held_by(full[0]).0, Some(w.bodies[1]));
    // Not held: offering what another holds, and accepting once the giver no longer holds it.
    let mut w = world(2, 44);
    let book = w.hold(0, 0);
    assert_eq!(
        w.give(1, 0, book, 1_000).expect_err("not held").name,
        "give.not-held"
    );
    let offer = w.give(0, 1, book, 1_000).expect("offered");
    let other = w.give(0, 1, book, 1_100).expect("offered twice");
    w.take(1, offer, 2_000).expect("the first accepted");
    assert_eq!(
        w.take(1, other, 2_100).expect_err("gone").name,
        "give.not-held"
    );
}

/// P4b: a give out of reach says how far the two are and how far a give reaches, to one decimal (1.905 m reads 1.9).
#[test]
fn too_far_says_how_far() {
    let mut w = world(2, 45);
    w.stand_at(1, 1_905_000);
    let book = w.hold(0, 0);
    let offer = w.give(0, 1, book, 1_000).expect("offered");
    let r = w.take(1, offer, 2_000).expect_err("too far");
    assert_eq!(r.name, "give.too-far");
    assert!(
        r.detail.ends_with("is 1.9 m away; a give reaches 1.5 m"),
        "{}",
        r.detail
    );
}

/// P4b: a taker seated in a chair on the giver's floor is measured where it sits (its slot's point included): 1.0 m
/// away it takes the book, 1.6 m away it is refused, saying so; 1.0 m away in a chair standing in another chair (a
/// floor above the giver's), it is refused.
#[test]
fn a_seated_taker_within_reach_takes_it() {
    let mut w = world(2, 46);
    w.seat_at(1, 800_000, false);
    assert_eq!(
        w.held_by(w.bodies[1]).1,
        Some(1),
        "seated in the chair's slot"
    );
    let book = w.hold(0, 0);
    let offer = w.give(0, 1, book, 1_000).expect("offered");
    w.take(1, offer, 2_000)
        .expect("a seated taker 1.0 m away takes it");
    assert_eq!(
        w.held_by(book).0,
        Some(w.bodies[1]),
        "in the seated taker's hand"
    );
    let mut w = world(2, 47);
    w.seat_at(1, 1_400_000, false);
    let book = w.hold(0, 0);
    let offer = w.give(0, 1, book, 1_000).expect("offered");
    let r = w.take(1, offer, 2_000).expect_err("too far");
    assert_eq!(r.name, "give.too-far");
    assert!(r.detail.contains("is 1.6 m away"), "{}", r.detail);
    assert_eq!(w.held_by(book).0, Some(w.bodies[0]), "still the giver's");
    let mut w = world(2, 48);
    w.seat_at(1, 800_000, true);
    let book = w.hold(0, 0);
    let offer = w.give(0, 1, book, 1_000).expect("offered");
    let r = w.take(1, offer, 2_000).expect_err("another floor");
    assert_eq!(r.name, "give.too-far");
    assert!(r.detail.contains("is not on the floor"), "{}", r.detail);
}
