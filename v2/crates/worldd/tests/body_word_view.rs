//! #8306: the world's word to a member that it was not let out at an end (`souls:not-released`, written at its body
//! with no changes, whose field 1 is the thing) reaches that body's Soul, addressed as an activity's end is, and not a
//! second Soul standing beside it. No other entry of that shape is delivered by it: each is asked by its event's name.

use std::collections::{BTreeMap, BTreeSet};

use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Event, Part, Rest,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope as IdScope};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::views::Level;
use replica::world_model::Audience;
use worldd::views::subscription::{Hub, Kind, Request, Scope};

const BODY: &str =
    "souls:body@1220ee1ad75a34f067112ef6d2a095fe5bd3e121a75611a1a95ba85198efcb131cb2";
const WORD: &str = "souls:not-released";

fn id(n: u64) -> Id {
    Id::new(IdScope([0x8e; 16]), n).expect("an id")
}

fn name(s: &str) -> Name {
    Name::new(s).expect("a name")
}

fn part(effects: &[Effect]) -> Part {
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"8306-body-word").to_bytes()),
        ),
        (
            2,
            Value::Array(effects.iter().map(Effect::to_value).collect()),
        ),
    ]));
    Part::read(&encode(&v).expect("bytes")).expect("a part")
}

fn effect(
    sequence: u64,
    node: Id,
    actor: Actor,
    changes: Vec<Change>,
    events: Option<Vec<Event>>,
) -> Effect {
    Effect {
        envelope: Envelope {
            sequence,
            at: 1_000_000 * (sequence as i64 + 1),
            cause: Cause::World,
            actor,
            audience: Audience::Everyone,
            node,
        },
        body: Body::Changes(
            changes
                .into_iter()
                .map(|change| ChangeRec {
                    change,
                    rest: Rest::new(),
                })
                .collect(),
        ),
        events,
        rest: Rest::new(),
    }
}

/// Whether `bytes` holds `word`.
fn holds(bytes: &[u8], word: &str) -> bool {
    bytes.windows(word.len()).any(|w| w == word.as_bytes())
}

#[test]
fn i8306_a_word_to_one_body_reaches_its_soul_and_not_the_one_beside_it() {
    let (floor, a, b, thing) = (id(1), id(2), id(3), id(9));
    let create = |n: Id, x: i64| Change::Create {
        node: n,
        kind: name(BODY),
        pose: Pose {
            frame: Frame {
                node: floor,
                slot: None,
            },
            position: Vec3::new(x, 0, 0),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: floor,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let mut hub = Hub::new();
    // Two bodies a metre apart.
    let start: Vec<Effect> = [a, b]
        .iter()
        .enumerate()
        .map(|(k, n)| {
            effect(
                k as u64,
                floor,
                Actor::World,
                vec![create(*n, k as i64 * 1_000_000)],
                None,
            )
        })
        .collect();
    hub.tick(&part(&start)).expect("the start");
    let sub = |hub: &mut Hub, n: Id| {
        hub.subscribe_as(
            Request {
                scopes: vec![Scope::Follow(n)],
                level: Level::Full,
                budget: 1_000_000,
            },
            BTreeSet::from([n]),
        )
        .expect("subscribed")
    };
    let subs = [sub(&mut hub, a), sub(&mut hub, b)];
    // A second passes, so each set is read.
    hub.tick(&part(&[effect(2, floor, Actor::World, Vec::new(), None)]))
        .expect("a second on");
    for s in subs {
        hub.drain(s);
    }
    assert!(
        hub.interest(subs[1]).expect("a set").contains(&a),
        "the Soul beside it has `a` in its set: it would see `a`'s public entries"
    );
    // The world's word to `a`, at `a`, under the body's audience (everyone), as the world writes it: field 1 the
    // thing, not a body.
    let word = |n: &str| {
        Some(vec![Event {
            name: name(n),
            fields: BTreeMap::from([
                (1, thing.to_value()),
                (2, Value::Text(name("souls:field_differs"))),
                (5, id(10).to_value()),
            ]),
            changes: Vec::new(),
            rest: Rest::new(),
        }])
    };
    hub.tick(&part(&[effect(3, a, Actor::World, Vec::new(), word(WORD))]))
        .expect("the word");
    let got = subs.map(|s| {
        hub.drain(s)
            .iter()
            .filter(|o| holds(&o.bytes, WORD))
            .map(|o| o.kind)
            .collect::<Vec<_>>()
    });
    assert_eq!(
        got,
        [vec![Kind::Addressed], vec![]],
        "once, addressed, to the body's own Soul, and to no one beside it"
    );
    // The same shape under any other name goes to nobody by this rule, whoever wrote it: a move's `souls:form-move`
    // (a Soul's, or the world's own for a seat's move), and a word of the world's that no rule names.
    for (k, (who, other)) in [
        (Actor::Soul(id(20)), "souls:form-move"),
        (Actor::World, "souls:form-move"),
        (Actor::World, "test:wound-down"),
    ]
    .into_iter()
    .enumerate()
    {
        let e = effect(4 + k as u64, a, who, Vec::new(), word(other));
        hub.tick(&part(&[e])).expect("an entry of that shape");
        let got = subs.map(|s| hub.drain(s).iter().any(|o| holds(&o.bytes, other)));
        assert_eq!(got, [false, false], "{who:?} {other}: nobody new");
    }
    // Nor does a Soul's own entry under the word's name: only the world says it.
    let e = effect(7, a, Actor::Soul(id(20)), Vec::new(), word(WORD));
    hub.tick(&part(&[e])).expect("a Soul's own");
    let got = subs.map(|s| hub.drain(s).iter().any(|o| holds(&o.bytes, WORD)));
    assert_eq!(got, [false, false], "only the world's word");
}
