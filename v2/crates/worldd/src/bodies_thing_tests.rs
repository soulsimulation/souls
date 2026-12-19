//! #8513: where a walk that names a thing goes, how far it is told to be and what it may know, on N2's test world:
//! the walking map built from the world as it started, and the world's own tree beside it with what came after.

use super::*;
use replica::rules::json::{self, Value as Json};

const M: i64 = 1_000_000;

fn humanoid() -> Family {
    let leg = |n: &str| replica::bodies::Resource {
        name: Name::new(n).expect("a fixed name"),
        class: Class::Locomotion,
        slot: None,
    };
    Family {
        name: Name::new("souls:humanoid").expect("a fixed name"),
        resources: vec![leg("souls:leg-left"), leg("souls:leg-right")],
    }
}

/// The closed container's entry: only the world's creator sees in.
const BOX: &str = r#"{"closed": {"audience": {"rule": "creator"}, "fields": []}}"#;

/// N2's test world with, after its own things: a table, a small thing on the open ground, a box of a closed kind with
/// a small thing in it, and two marks where the bodies stand, each with a small thing. `live` is the world as it is
/// now; without it, the world as the walking map last heard of it: the small thing on the ground somewhere else, and
/// the two the bodies hold still lying on the ground. Both list the same things in the same order, so each has the
/// same id in both.
fn facts(live: bool) -> String {
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let Json::Obj(top) = &mut f else {
        panic!("facts")
    };
    let kind = |name: &str| {
        json::parse(&format!(
            r#"{{"ref": "core-{name}@1", "hash": "{}", "name": "core:{name}", "form": "point"}}"#,
            replica::encode::to_hex(&replica::ids::sha256(
                format!("souls/testworld/core-{name}@1").as_bytes()
            ))
        ))
        .unwrap()
    };
    let thing = |id: &str, kind: &str, parent: Option<&str>, (x, z): (i64, i64)| {
        let parent = parent.map_or("null".to_owned(), |p| format!(r#""{p}""#));
        let world = if parent == "null" {
            format!(r#""world": [{x}, 0, {z}, 0],"#)
        } else {
            String::new()
        };
        json::parse(&format!(
            r#"{{"id": "{id}", "def": "core-{kind}@1", "ref": "core-{kind}@1", "parent": {parent},
                "pose": [{x}, 0, {z}, 0], {world} "scale_ppm": 1000000, "name": "{id}"}}"#
        ))
        .unwrap()
    };
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", Json::Arr(a)) => a.extend(["table", "small", "box", "mark"].map(kind)),
            ("things", Json::Arr(a)) => {
                a.push(thing("table", "table", None, (4_000, 18_000)));
                a.push(thing("moved", "small", None, if live { NOW } else { WAS }));
                a.push(thing("box", "box", None, (-8_000, 31_000)));
                a.push(thing("inside", "small", Some("box"), (0, 0)));
                a.push(thing("walker", "mark", None, (0, 26_000)));
                a.push(thing("holder", "mark", None, (10_000, 20_000)));
                if live {
                    a.push(thing("held", "small", Some("holder"), (0, 0)));
                    a.push(thing("mine", "small", Some("walker"), (0, 0)));
                } else {
                    a.push(thing("held", "small", None, (20_000, 20_000)));
                    a.push(thing("mine", "small", None, (22_000, 20_000)));
                }
            }
            _ => {}
        }
    }
    f.to_json()
}

/// Where the small thing on the ground was when the walking map last heard of it, and where the world has it, mm.
const WAS: (i64, i64) = (16_000, 31_000);
const NOW: (i64, i64) = (-14_000, 10_000);

/// The bodies on the walking map built from the world as it was, the world as it is now, and its closed kinds.
fn bench() -> (Bodies, import_eden::Import, crate::closed::Closed) {
    let im = import_eden::load(&facts(false)).expect("the map's world");
    let ground = im.nodes["ground"];
    let root = im.nodes["world"];
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(
                replica::ids::Hash::of(replica::ids::Purpose::Fixture, b"souls/8513/1").to_bytes(),
            ),
        ),
        (2, Value::Bytes(replica::effects::schema_hash().to_bytes())),
        (3, Value::Bytes(root.scope().0.to_vec())),
        (4, root.to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(Vec::new())),
        (7, Value::Array(Vec::new())),
    ]));
    let header = replica::effects::Header::read(&replica::encode::encode(&v).unwrap()).unwrap();
    let next = im.tree.to_state().next;
    let names = im.nodes;
    let town = Town::new(
        im.tree,
        ground,
        sim::links::Doors::new(header, im.rules, next),
    )
    .expect("the map");
    let live = import_eden::load(&facts(true)).expect("the world");
    assert_eq!(live.nodes, names, "each thing has one id in both");
    let placed: Vec<Moved> = [("walker", (0, 26)), ("holder", (10, 20))]
        .into_iter()
        .map(|(name, (x, z))| {
            town.surfaces[&ground]
                .place(
                    live.nodes[name],
                    Frame {
                        node: ground,
                        slot: None,
                    },
                    Vec3::new(x * M, 0, z * M),
                    Quat::IDENTITY,
                )
                .expect("placed")
        })
        .collect();
    let mut bodies = Bodies::new(town, 50_000).expect("the bodies");
    for m in placed {
        bodies.add_body(humanoid(), m).expect("added");
    }
    let closed = crate::closed::Closed::of(&[("eden:box".to_owned(), json::parse(BOX).unwrap())]);
    (bodies, live, closed)
}

fn level(a: Vec3, b: Vec3) -> i64 {
    ((i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt()) as i64
}

/// A thing moved since the walking map last heard of it: a walk to it is sent to where the world has it, and the
/// distance told is the distance to there. With the map's tree alone (as before the fix) it goes to the old place.
#[test]
fn a_thing_moved_since_the_map_heard_of_it_is_walked_to_where_the_world_has_it() {
    let (mut b, live, closed) = bench();
    let (walker, moved, ground) = (
        live.nodes["walker"],
        live.nodes["moved"],
        live.nodes["ground"],
    );
    let world = World {
        tree: &live.tree,
        closed: &closed,
    };
    let (was, now) = (
        Vec3::new(WAS.0 * 1_000, 0, WAS.1 * 1_000),
        Vec3::new(NOW.0 * 1_000, 0, NOW.1 * 1_000),
    );
    let old = b.goal(None, walker, moved, None).expect("the map's goal");
    assert!(level(old.point(), was) < 1_000, "the map alone: {old:?}");
    let to = b.goal(Some(&world), walker, moved, None).expect("a goal");
    assert!(
        to.node == ground && level(to.point(), now) < 1_000,
        "{to:?}"
    );
    assert_eq!(
        b.thing_spot(Some(&world), moved),
        Some((ground, to.point()))
    );
    let far = level(Vec3::new(0, 0, 26 * M), now) / 1000;
    assert_eq!(
        b.gap_of(Some(&world), moved, walker),
        u64::try_from(far).ok()
    );
    assert_ne!(b.gap_of(None, moved, walker), u64::try_from(far).ok());
}

/// A thing made after the walking map was built is in the world's tree only: a walk to it is sent to where it is, it
/// is there for the check a client runs, and the distance told is the distance to it. With the map's tree alone (as
/// before the fix) the walk is refused: the map has no such node.
#[test]
fn a_thing_made_after_the_map_was_built_is_walked_to_where_the_world_has_it() {
    use replica::effects::{Body, Cause, Change, ChangeRec, Effect, Envelope, Rest};
    let (mut b, live, closed) = bench();
    let (walker, ground, root) = (
        live.nodes["walker"],
        live.nodes["ground"],
        live.nodes["world"],
    );
    let like = live
        .tree
        .node(live.tree.handle(live.nodes["moved"]).unwrap())
        .unwrap();
    let (kind, fields) = (like.kind().clone(), like.fields().clone());
    let header = import_eden::header(root, &live.rules).unwrap();
    let version = live.tree.next();
    let mut now = replica::apply::Replica::restored(header, live.tree, version);
    let made = Id::new(Scope([0x96; 16]), 999).unwrap();
    assert!(b.town.tree.handle(made).is_none() && now.tree().handle(made).is_none());
    let at = Vec3::new(-20 * M, 0, 4 * M);
    let effect = Effect {
        envelope: Envelope {
            sequence: now.version(),
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: ground,
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Create {
                node: made,
                kind,
                pose: Pose {
                    frame: Frame {
                        node: ground,
                        slot: None,
                    },
                    position: at,
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields,
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    sim::commit::write(&mut now, &[effect]).expect("made");
    let world = World {
        tree: now.tree(),
        closed: &closed,
    };
    let ask = Ask::Walk {
        node: made,
        point: None,
        gait: None,
    };
    let refused = b.goal(None, walker, made, None).unwrap_err();
    assert_eq!(refused.name, "node-missing", "the map alone: {refused:?}");
    assert!(!b.seen(None, walker, &ask).has);
    let to = b.goal(Some(&world), walker, made, None).expect("a goal");
    assert!(to.node == ground && level(to.point(), at) < 1_000, "{to:?}");
    assert!(b.seen(Some(&world), walker, &ask).has);
    assert_eq!(b.thing_spot(Some(&world), made), Some((ground, to.point())));
    let far = level(Vec3::new(0, 0, 26 * M), at) / 1000;
    assert_eq!(
        b.gap_of(Some(&world), made, walker),
        u64::try_from(far).ok()
    );
}

/// A thing in a closed container is, for a walk, a node that is not there: the same name and words as an id the
/// world never had, no place, no distance, and not there for the check a client runs. The container is walked to.
#[test]
fn a_thing_in_a_closed_container_is_never_placed_told_or_named_by_a_walk() {
    let (mut b, live, closed) = bench();
    let (walker, inside, boxed) = (
        live.nodes["walker"],
        live.nodes["inside"],
        live.nodes["box"],
    );
    let world = World {
        tree: &live.tree,
        closed: &closed,
    };
    let never = Id::new(walker.scope(), 4_000_000_000).unwrap();
    assert!(live.tree.handle(never).is_none());
    let hidden = b.goal(Some(&world), walker, inside, None).unwrap_err();
    let unknown = b.goal(Some(&world), walker, never, None).unwrap_err();
    assert_eq!(hidden.name, unknown.name);
    assert_eq!(hidden.detail, replica::world_model::show(inside));
    assert_eq!(unknown.detail, replica::world_model::show(never));
    assert!(!hidden.detail.contains(&replica::world_model::show(boxed)));
    assert_eq!(b.thing_spot(Some(&world), inside), None);
    assert_eq!(b.gap_of(Some(&world), inside, walker), None);
    let ask = Ask::Walk {
        node: inside,
        point: None,
        gait: None,
    };
    assert!(!b.seen(Some(&world), walker, &ask).has);
    // A fallback after it is taken, and nothing of the hidden thing is in what the bind answers.
    let asked = Asked {
        body: walker,
        actor: Actor::Soul(walker),
        ask,
        fallbacks: vec![Ask::Walk {
            node: boxed,
            point: None,
            gait: None,
        }],
    };
    assert_eq!(
        b.bind(Some(&world), &asked).map(|(rank, _)| rank).ok(),
        Some(1)
    );
    let to = b
        .goal(Some(&world), walker, boxed, None)
        .expect("the container is walked to");
    assert!(
        level(to.point(), Vec3::new(-8 * M, 0, 31 * M)) < 1_000,
        "{to:?}"
    );
}

/// A thing in a hand is walked to as the body that holds it is, and is as far as that body; in the walker's own
/// hand it is where the walker stands.
#[test]
fn a_thing_in_a_hand_is_walked_to_as_its_holder_is() {
    let (mut b, live, closed) = bench();
    let n = |name: &str| live.nodes[name];
    let (walker, holder, held, mine) = (n("walker"), n("holder"), n("held"), n("mine"));
    let world = World {
        tree: &live.tree,
        closed: &closed,
    };
    let to_holder = b
        .goal(Some(&world), walker, holder, None)
        .expect("to a body");
    assert_eq!(
        b.goal(Some(&world), walker, held, None).ok(),
        Some(to_holder)
    );
    assert_eq!(b.thing_spot(Some(&world), held), b.pose(holder));
    assert_eq!(
        b.gap_of(Some(&world), held, walker),
        b.gap_of(Some(&world), holder, walker)
    );
    let here = b.pose(walker).map(|(frame, at)| Target::new(frame, at));
    assert_eq!(b.goal(Some(&world), walker, mine, None).ok(), here);
    assert_eq!(b.gap_of(Some(&world), mine, walker), Some(0));
}

/// A walk to a body, to a thing the map has where the world has it, and to a named place is sent where it was
/// before: the same goal with the world beside the map as with the map alone.
#[test]
fn a_walk_to_a_body_a_thing_at_rest_or_a_place_is_sent_where_it_was_before() {
    let (mut b, live, closed) = bench();
    let n = |name: &str| live.nodes[name];
    let walker = n("walker");
    let world = World {
        tree: &live.tree,
        closed: &closed,
    };
    for to in [n("holder"), n("table"), n("square")] {
        let before = b.goal(None, walker, to, None);
        assert!(before.is_ok(), "{before:?}");
        assert_eq!(b.goal(Some(&world), walker, to, None).ok(), before.ok());
        assert_eq!(
            b.gap_of(Some(&world), to, walker),
            b.gap_of(None, to, walker)
        );
    }
    assert_eq!(
        b.thing_spot(Some(&world), n("holder")),
        None,
        "a body is not re-aimed"
    );
    assert_eq!(
        b.thing_spot(Some(&world), n("square")),
        None,
        "a place is not re-aimed"
    );
}
