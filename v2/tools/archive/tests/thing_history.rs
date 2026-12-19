//! What the public event index says of a thing (#8801): each change of its holder once, under the thing, by whoever
//! did it, a crew's by each carrier; and nothing of what the public may not see, judged as the world stood when it
//! happened, live and when the index is made again from the archive. #8837: that holds for every sort of row, a
//! creator's edits and an act's events among them.

use std::collections::BTreeMap;
use std::sync::Arc;

use archive::script;
use archive::{Archiver, fetch, rebuild_views_with_redactions};
use directoryd::directory::store::{Memory, Store};
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Event, Header, Part, Rest, TransferRec,
};
use replica::encode::{Name, Value, encode};
use replica::history::events::{ClosedKinds, EventIndex};
use replica::ids::{Id, Scope};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::views::Redactions;
use replica::world_model::{Audience, End};

const PREFIX: &str = "worlds/things/";

/// A log written part by part, its kinds unchecked: the index reads what a log says, not what a kind allows.
struct Log {
    header: Header,
    kinds: BTreeMap<&'static str, Name>,
    ground: Id,
    next: u64,
    ids: u64,
    at: i64,
    parts: Vec<Vec<u8>>,
}

fn name(s: &str) -> Name {
    Name::new(s).expect("a name")
}

fn soul(n: u64) -> Id {
    Id::new(Scope([0x50; 16]), n).expect("a Soul")
}

fn pose(node: Id, slot: Option<u64>) -> Pose {
    Pose {
        frame: Frame { node, slot },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: slot.map_or(
            Support::Surface {
                surface: node,
                height: 0,
            },
            |_| Support::Slot,
        ),
    }
}

impl Log {
    fn new() -> Log {
        let w = script::world(0, 0, None);
        Log {
            header: w.header.clone(),
            kinds: w.kinds.clone(),
            ground: w.tree.node(w.tree.root()).expect("the root").id(),
            next: 0,
            ids: 0,
            at: 0,
            parts: Vec::new(),
        }
    }

    fn id(&mut self) -> Id {
        self.ids += 1;
        Id::new(Scope([0x77; 16]), self.ids).expect("an id")
    }

    /// One part a second after the last: `(node, actor, audience, body, event)` each.
    fn part(&mut self, entries: Vec<(Id, Actor, Audience, Body, Option<Event>)>) {
        self.at += 1_000_000;
        let effects: Vec<Value> = entries
            .into_iter()
            .map(|(node, actor, audience, body, event)| {
                self.next += 1;
                Effect {
                    envelope: Envelope {
                        sequence: self.next - 1,
                        at: self.at,
                        cause: Cause::World,
                        actor,
                        audience,
                        node,
                    },
                    body,
                    events: event.map(|e| vec![e]),
                    rest: Rest::new(),
                }
                .to_value()
            })
            .collect();
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(self.header.hash().to_bytes())),
            (2, Value::Array(effects)),
        ])))
        .expect("bytes");
        Part::read(&bytes).expect("a part");
        self.parts.push(bytes);
    }

    /// `actor` makes a thing of `kind` in `parent`.
    fn make(&mut self, kind: &str, parent: Id, audience: Audience, actor: Actor) -> Id {
        let node = self.id();
        let create = Change::Create {
            node,
            kind: self.kinds[kind].clone(),
            pose: pose(parent, None),
            audience,
            fields: BTreeMap::new(),
        };
        self.part(vec![(parent, actor, audience, changes(vec![create]), None)]);
        node
    }

    /// The body of Soul `n`.
    fn body(&mut self, n: u64) -> Id {
        let (node, link) = (self.id(), self.id());
        let create = Change::Create {
            node,
            kind: self.kinds["souls:body"].clone(),
            pose: pose(self.ground, None),
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        let of = Change::Link {
            link,
            ty: name("souls:body-of"),
            ends: [node, soul(n)],
            owner: End::First,
            audience: Audience::Everyone,
        };
        let by = Actor::Soul(soul(n));
        let body = changes(vec![create, of]);
        self.part(vec![(self.ground, by, Audience::Everyone, body, None)]);
        node
    }

    /// `thing` from its holder to `to`, as the engine writes it: a leave with `event`, an arrive, and `more` after.
    fn carry(
        &mut self,
        thing: Id,
        to: (Id, Option<u64>),
        actor: Actor,
        event: Option<Event>,
        more: Vec<(Id, Actor, Audience, Body, Option<Event>)>,
    ) {
        let transfer = self.id();
        let leave = Body::Transfer(TransferRec::Leave {
            transfer,
            node: thing,
            lineage: self.header.lineage,
            zone: self.header.zone,
            pose: pose(to.0, to.1),
        });
        let arrive = Body::Transfer(TransferRec::Arrive {
            transfer,
            carried: Vec::new(),
        });
        let mut entries = vec![
            (thing, actor, Audience::Everyone, leave, event),
            (to.0, actor, Audience::Everyone, arrive, None),
        ];
        entries.extend(more);
        self.part(entries);
    }
}

fn changes(list: Vec<Change>) -> Body {
    Body::Changes(
        list.into_iter()
            .map(|change| ChangeRec {
                change,
                rest: Rest::new(),
            })
            .collect(),
    )
}

fn event(what: &str, fields: BTreeMap<u64, Value>) -> Event {
    Event {
        name: name(what),
        fields,
        changes: Vec::new(),
        rest: Rest::new(),
    }
}

/// A form's key on the effect it commits: a take's or a put's.
fn key() -> Option<Event> {
    Some(event("souls:effect", BTreeMap::from([(1, Value::Uint(0))])))
}

/// The crew's word of who holds which grip of `load`, in the part that moves it.
fn grips(crew: Id, load: Id, by: &[Id]) -> Vec<(Id, Actor, Audience, Body, Option<Event>)> {
    let holds = by
        .iter()
        .map(|b| Value::Map(BTreeMap::from([(1, b.to_value())])))
        .collect();
    let fields = BTreeMap::from([
        (1, crew.to_value()),
        (2, load.to_value()),
        (6, Value::Array(holds)),
    ]);
    vec![(
        crew,
        Actor::Soul(soul(1)),
        Audience::Everyone,
        changes(Vec::new()),
        Some(event("souls:carry-grips", fields)),
    )]
}

/// The index the archiver writes of `log` as it runs, checked equal to the one made again from its store, as rows of
/// seconds, kind, node and actor.
fn indexed(log: &Log, closed: ClosedKinds) -> Vec<(i64, String, Id, Actor)> {
    let store = Memory::default();
    let kind = log.kinds["souls:place"].clone();
    let mut a = Archiver::open(&store, PREFIX, &log.header, log.ground, kind)
        .expect("opens")
        .keeping(closed.clone());
    for (n, p) in log.parts.iter().enumerate() {
        a.push(n as u64, p.clone()).expect("archives");
    }
    a.flush().expect("flushes");
    let fetched = fetch(&store, PREFIX).expect("fetched");
    let again =
        rebuild_views_with_redactions(&fetched, Redactions::default(), closed).expect("made again");
    let mut rows = Vec::new();
    for (k, v) in &again {
        let stored = store.get(&format!("{PREFIX}{k}")).expect("get");
        assert_eq!(&stored.expect("there").bytes, v, "{k} made again");
        if k.contains("/events/") {
            rows.extend(EventIndex::read(v).expect("an index").rows);
        }
    }
    rows.into_iter()
        .map(|r| {
            (
                r.at / 1_000_000,
                r.kind.as_str().to_owned(),
                r.node,
                r.actor,
            )
        })
        .collect()
}

/// What the index says of `thing`: each row's kind and actor.
fn of(rows: &[(i64, String, Id, Actor)], thing: Id) -> Vec<(&str, Actor)> {
    rows.iter()
        .filter(|r| r.2 == thing)
        .map(|r| (r.1.as_str(), r.3))
        .collect()
}

#[test]
fn each_change_of_holder_is_one_row_under_the_thing_by_who_did_it() {
    let mut l = Log::new();
    let ground = l.ground;
    let (ada, bo) = (Actor::Soul(soul(1)), Actor::Soul(soul(2)));
    let god = Actor::Creator(Id::new(Scope([0xc0; 16]), 0).expect("an id"));
    let (a, b) = (l.body(1), l.body(2));
    let table = l.make("souls:cup", ground, Audience::Everyone, Actor::World);
    let cup = l.make("souls:cup", ground, Audience::Everyone, Actor::World);
    let crates = l.make("souls:cup", ground, Audience::Everyone, Actor::World);
    let crew = l.make("souls:cup", ground, Audience::Everyone, Actor::World);

    l.carry(cup, (a, Some(1)), ada, key(), vec![]);
    l.carry(cup, (table, None), ada, None, vec![]);
    l.carry(cup, (b, Some(2)), bo, key(), vec![]);
    l.carry(cup, (a, Some(1)), bo, None, vec![]);
    l.carry(cup, (table, Some(1)), ada, key(), vec![]);
    l.carry(cup, (ground, None), Actor::World, None, vec![]);
    let held = grips(crew, crates, &[a, b]);
    l.carry(crates, (crew, Some(1)), ada, None, held.clone());
    l.carry(crates, (ground, None), ada, None, held.clone());
    // Broken off: the world writes it, and the hands that let go are still the two.
    l.carry(crates, (crew, Some(1)), bo, None, held.clone());
    l.carry(crates, (ground, None), Actor::World, None, held);
    let lamp = l.make("souls:cup", ground, Audience::Everyone, god);

    let rows = indexed(&l, ClosedKinds::default());
    assert_eq!(
        of(&rows, cup),
        [
            ("souls:taken", ada),
            ("souls:set-down", ada),
            ("souls:taken", bo),
            ("souls:given", bo),
            ("souls:put", ada),
            ("souls:set-down", Actor::World),
        ]
    );
    let crew_of_two = |kind| [(kind, ada), (kind, bo)];
    let (up, down) = (crew_of_two("souls:lifted"), crew_of_two("souls:set-down"));
    assert_eq!(of(&rows, crates), [up, down, up, down].concat());
    assert_eq!(of(&rows, lamp), [("souls:made", god)]);
    for n in [a, b, table, ground] {
        assert_eq!(of(&rows, n), [], "a body, what the world made, the holder");
    }
}

#[test]
fn nothing_is_said_of_what_the_public_may_not_see_judged_as_the_world_stood() {
    let mut l = Log::new();
    let ground = l.ground;
    let (ada, everyone) = (Actor::Soul(soul(1)), Audience::Everyone);
    let private = Audience::Of(Id::new(Scope([0xa0; 16]), 1).expect("an id"));
    let a = l.body(1);
    let chest = l.make("souls:room", ground, everyone, Actor::World);
    let shelf = l.make("souls:cup", chest, everyone, Actor::World);
    let drawer = l.make("souls:cup", ground, private, Actor::World);
    let [ring, note, secret] =
        [everyone, everyone, private].map(|who| l.make("souls:cup", ground, who, Actor::World));

    let mut shown = Vec::new();
    for (thing, inside) in [(ring, (chest, Some(1))), (note, (drawer, None))] {
        l.carry(thing, (a, Some(1)), ada, key(), vec![]);
        shown.push((l.at / 1_000_000, "souls:taken".to_owned(), thing, ada));
        // In, out of sight: no row, whether or not the log names an event.
        l.carry(thing, inside, ada, key(), vec![]);
        if thing == ring {
            l.carry(thing, (shelf, None), ada, None, vec![]);
        }
        // Out again, in everyone's sight: who holds it now, and nothing of the moves inside.
        l.carry(thing, (a, Some(1)), ada, key(), vec![]);
        shown.push((l.at / 1_000_000, "souls:taken".to_owned(), thing, ada));
        l.carry(thing, (ground, None), ada, None, vec![]);
        shown.push((l.at / 1_000_000, "souls:set-down".to_owned(), thing, ada));
        // And in for good: what was said before stays, the last move is not said.
        l.carry(thing, inside, ada, None, vec![]);
    }
    let made_inside = l.make("souls:cup", chest, everyone, ada);
    let made_private = l.make("souls:cup", ground, private, ada);

    let closed: ClosedKinds = Arc::new(["souls:room".to_owned()].into());
    let rows = indexed(&l, closed);
    assert_eq!(rows, shown);
    for id in [chest, shelf, drawer, secret, made_inside, made_private] {
        assert_eq!(of(&rows, id), [], "never named");
    }
}

/// An event that explains every one of `n` changes, as an edit's and a form's do.
fn says(what: &str, n: u64) -> Option<Event> {
    Some(Event {
        changes: (0..n).collect(),
        ..event(what, BTreeMap::new())
    })
}

type Entry = (Id, Actor, Audience, Body, Option<Event>);

/// An entry at `node`, for everyone, of `list` and the event that says it.
fn entry(node: Id, by: Actor, what: &str, list: Vec<Change>) -> Entry {
    let said = says(what, list.len() as u64);
    (node, by, Audience::Everyone, changes(list), said)
}

fn set(node: Id) -> Change {
    Change::Set {
        node,
        field: 1,
        to: Value::Uint(1),
        by: None,
    }
}

fn god() -> Actor {
    Actor::Creator(Id::new(Scope([0xc0; 16]), 0).expect("an id"))
}

/// The closed kind of these worlds.
fn closed() -> ClosedKinds {
    Arc::new(["souls:room".to_owned()].into())
}

/// `(kind, node, actor)` of every row.
fn told(rows: &[(i64, String, Id, Actor)]) -> Vec<(&str, Id, Actor)> {
    rows.iter().map(|r| (r.1.as_str(), r.2, r.3)).collect()
}

#[test]
fn a_creators_edits_are_told_in_the_open_and_not_of_what_is_out_of_sight() {
    let mut l = Log::new();
    let (ground, everyone, world) = (l.ground, Audience::Everyone, Actor::World);
    let private = Audience::Of(Id::new(Scope([0xa0; 16]), 1).expect("an id"));
    let table = l.make("souls:cup", ground, everyone, world);
    let chest = l.make("souls:room", ground, everyone, world);
    let shelf = l.make("souls:cup", chest, everyone, world);
    let drawer = l.make("souls:cup", ground, private, world);
    let mut shown = Vec::new();
    for place in [chest, shelf, drawer, table] {
        let cup = l.id();
        let create = Change::Create {
            node: cup,
            kind: l.kinds["souls:cup"].clone(),
            pose: pose(place, None),
            audience: everyone,
            fields: BTreeMap::new(),
        };
        let slide = Change::Reparent {
            node: cup,
            from: pose(place, None).frame,
            pose: pose(place, Some(1)),
        };
        let gone = Change::Remove { node: cup };
        for (what, at, change) in [
            ("souls:placed", place, create.clone()),
            ("souls:undone", cup, gone.clone()),
            ("souls:redone", place, create.clone()),
            ("souls:moved", cup, slide),
            ("souls:changed", cup, set(cup)),
            ("souls:removed", cup, gone.clone()),
        ] {
            let made = matches!(change, Change::Create { .. });
            l.part(vec![entry(at, god(), what, vec![change])]);
            if place == table {
                shown.push((what, at, god()));
                shown.extend(made.then_some(("souls:made", cup, god())));
            }
        }
        // What the world takes away itself, its time up.
        l.part(vec![entry(place, world, "souls:refreshed", vec![create])]);
        l.part(vec![entry(cup, world, "souls:expired", vec![gone])]);
        if place == table {
            shown.push(("souls:refreshed", table, world));
            shown.push(("souls:expired", cup, world));
        }
    }
    // The container's own doings are told as before.
    l.part(vec![entry(chest, god(), "souls:changed", vec![set(chest)])]);
    shown.push(("souls:changed", chest, god()));
    l.part(vec![entry(
        chest,
        god(),
        "souls:removed",
        vec![Change::Remove { node: chest }],
    )]);
    shown.push(("souls:removed", chest, god()));
    assert_eq!(told(&indexed(&l, closed())), shown);
}

#[test]
fn an_acts_events_are_told_in_the_open_and_not_of_what_is_out_of_sight() {
    let mut l = Log::new();
    let (ground, everyone, world) = (l.ground, Audience::Everyone, Actor::World);
    let private = Audience::Of(Id::new(Scope([0xa0; 16]), 1).expect("an id"));
    let (ada, bo) = (Actor::Soul(soul(1)), Actor::Soul(soul(2)));
    let (a, b) = (l.body(1), l.body(2));
    let chest = l.make("souls:room", ground, everyone, world);
    let shelf = l.make("souls:cup", chest, everyone, world);
    let drawer = l.make("souls:cup", ground, private, world);
    let mut shown = Vec::new();
    for place in [chest, shelf, drawer, ground] {
        let cup = l.make("souls:cup", place, everyone, world);
        let hold = Change::Link {
            link: l.id(),
            ty: name("souls:reserves"),
            ends: [cup, a],
            owner: End::First,
            audience: everyone,
        };
        for (what, by, list) in [
            ("souls:form-started", ada, vec![hold]),
            ("souls:form-move", ada, vec![]),
            ("souls:effect", ada, vec![set(cup)]),
            ("souls:form-ended", ada, vec![]),
            ("souls:timer-refused", world, vec![]),
        ] {
            l.part(vec![entry(cup, by, what, list)]);
            if place == ground {
                shown.push((what, cup, by));
            }
        }
    }
    // What an act says at the ground names nothing that is hidden, nor does the container's own event.
    l.part(vec![entry(ground, ada, "souls:act-ended", vec![])]);
    shown.push(("souls:act-ended", ground, ada));
    l.part(vec![entry(chest, ada, "souls:opened", vec![set(chest)])]);
    shown.push(("souls:opened", chest, ada));
    // A body in there is out of sight too, whatever it does, until it comes out.
    let effect = ("souls:effect", b, bo);
    l.carry(b, (chest, Some(1)), bo, key(), vec![]);
    l.part(vec![entry(b, bo, "souls:order", vec![])]);
    l.part(vec![entry(b, bo, "souls:said", vec![])]);
    l.carry(b, (ground, None), bo, key(), vec![]);
    l.part(vec![entry(b, bo, "souls:order", vec![])]);
    shown.extend([effect, ("souls:order", b, bo)]);
    assert_eq!(told(&indexed(&l, closed())), shown);
}

/// One part can take a thing out, or put one in, between two events at it: each is judged at its own moment, and so is
/// what is removed, and what an earlier part sent on its way.
#[test]
fn each_event_of_a_part_is_judged_as_the_world_stands_at_it() {
    let mut l = Log::new();
    let (ground, everyone, world) = (l.ground, Audience::Everyone, Actor::World);
    let ada = Actor::Soul(soul(1));
    let a = l.body(1);
    let chest = l.make("souls:room", ground, everyone, world);
    let (lineage, zone) = (l.header.lineage, l.header.zone);
    let leave = |transfer, node, to: (Id, Option<u64>)| {
        Body::Transfer(TransferRec::Leave {
            transfer,
            node,
            lineage,
            zone,
            pose: pose(to.0, to.1),
        })
    };
    let arrive = |transfer| {
        Body::Transfer(TransferRec::Arrive {
            transfer,
            carried: Vec::new(),
        })
    };
    let at = |node, what| entry(node, ada, what, vec![]);
    let mut shown = Vec::new();

    let ring = l.make("souls:cup", chest, everyone, world);
    let hand = (a, Some(1));
    for (to, first, kind, last) in [
        (hand, false, "souls:taken", true),
        ((chest, None), true, "souls:put", false),
        (hand, false, "souls:taken", true),
    ] {
        let t = l.id();
        l.part(vec![
            at(ring, "souls:form-started"),
            (ring, ada, everyone, leave(t, ring, to), key()),
            (to.0, ada, everyone, arrive(t), None),
            at(ring, "souls:form-ended"),
        ]);
        shown.extend(first.then_some(("souls:form-started", ring, ada)));
        shown.extend(last.then_some((kind, ring, ada)));
        shown.extend(last.then_some(("souls:form-ended", ring, ada)));
    }
    // In and gone within one part, and out and gone.
    for (to, seen) in [((chest, None), false), ((ground, None), true)] {
        let cup = l.make(
            "souls:cup",
            if seen { chest } else { ground },
            everyone,
            world,
        );
        let t = l.id();
        l.part(vec![
            (cup, ada, everyone, leave(t, cup, to), None),
            (to.0, ada, everyone, arrive(t), None),
            entry(
                cup,
                ada,
                "souls:removed",
                vec![Change::Remove { node: cup }],
            ),
        ]);
        shown.extend(seen.then_some(("souls:removed", cup, ada)));
    }
    // On its way over the end of a part, with what it holds: into the chest, back to where it was in there, and out.
    let bag = l.make("souls:cup", ground, everyone, world);
    let coin = l.make("souls:cup", bag, everyone, world);
    for (to, lands, seen) in [
        (chest, true, false),
        (ground, false, false),
        (ground, true, true),
    ] {
        let t = l.id();
        l.part(vec![(bag, ada, everyone, leave(t, bag, (to, None)), None)]);
        let (writer, ends) = if lands {
            (to, arrive(t))
        } else {
            let back = TransferRec::Return {
                transfer: t,
                reason: name("souls:refused"),
            };
            (chest, Body::Transfer(back))
        };
        l.part(vec![
            (writer, ada, everyone, ends, None),
            at(coin, "souls:form-move"),
        ]);
        shown.extend(seen.then_some(("souls:form-move", coin, ada)));
    }
    assert_eq!(told(&indexed(&l, closed())), shown);
}

/// An activity a Soul starts is no thing made: its own event tells it. What a form of the Soul's makes is.
#[test]
fn an_activity_that_starts_is_not_told_as_a_thing_made() {
    let mut l = Log::new();
    let (ground, ada) = (l.ground, Actor::Soul(soul(1)));
    let mut made = |what| {
        let node = l.id();
        let create = Change::Create {
            node,
            kind: l.kinds["souls:cup"].clone(),
            pose: pose(ground, None),
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        l.part(vec![entry(ground, ada, what, vec![create])]);
        node
    };
    made("souls:activity-proposed");
    let cup = made("souls:effect");
    assert_eq!(
        told(&indexed(&l, closed())),
        [
            ("souls:activity-proposed", ground, ada),
            ("souls:effect", ground, ada),
            ("souls:made", cup, ada),
        ]
    );
}
