//! What the public event index says of a thing (#8801): each change of its holder once, under the thing, by whoever
//! did it, a crew's by each carrier; and nothing of what the public may not see, judged as the world stood when it
//! happened, live and when the index is made again from the archive.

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
