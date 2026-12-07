//! E106 (#5420): a member in a seat or a standing slot counts as on its floor for a join. A served world on N2's test
//! world: a lecture (its speaker's role states no `within`, its listener's 12 m, as `content/kinds/hall/lecture.json`
//! has them), its speaker held standing in the lectern's standing slot (handed in as a restart hands a body back into
//! its slot, K18c), a chair in the hall and a Soul upstairs in the building next to it.
//!
//! - A listener standing in the hall, 8 m from the lectern, joins the lecture (on main it was refused
//!   `together.too-far`: the speaker in the lectern's slot read as another floor).
//! - A Soul seated in the hall's chair through the gateway joins it as a listener.
//! - A Soul on the building's upper floor, within the listeners' distance of the lectern on the level, is still refused
//!   `together.too-far`, not on one floor.
//!
//! `cargo test -p worldd --test join in_slot -- --nocapture`.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

use import_eden::Import;
use replica::activity::{ActivityKind, Role, RoleLink};
use replica::apply::Replica;
use replica::bodies::{Class, Family, Resource};
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, fixture_bytes,
    schema_hash,
};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Hash, Id, Purpose, Scope, Version};
use replica::intents::{Intent, Target};
use replica::moves::Place;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::Value as Json;
use replica::tree::Rules as TreeRules;
use replica::world_model::{Audience, Kind};
use sim::controller::Stance;
use sim::links::Doors;
use sim::log::{Mem, recover};
use sim::slots::PlaceAt;
use sim::walk::town::Town;
use worldd::answers::{self, BODIES, Config};
use worldd::bodies::{Bodies, Placed, read_row};
use worldd::checkers::Rules;

const LINEAGE: Scope = Scope([0x5e; 16]);
const PLACE: &str = "souls:place";
const WALKER: &str = "test:walker";
const LECTURE: &str = "test:lecture";
const SPEAKER: &str = "test:speaker";
const LISTENER: &str = "test:listener";
/// A chair's seat: slot 1, 450 mm up, stood 300 mm in front of it.
const CHAIR: &str = include_str!("../../../replica/fixtures/seats/chair.diag");
/// The lectern's standing slot: slot 1, 100 mm up, stood 520 mm in front of it (the hall lecture's `lectern`).
const LECTERN: &str = "{1: 1, 2: 100, 3: [0, 520]}";

fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}

fn full(plain: &str) -> String {
    let n = [PLACE, WALKER, LECTURE]
        .iter()
        .position(|k| *k == plain)
        .unwrap();
    format!("{plain}@1220{}{:02x}", "00".repeat(31), n + 1)
}

/// The lecture as `serve::activity_kinds` reads the hall lecture's roles: a speaker with no `within`, listeners within
/// 12 m; one speaker's place and 120 listeners' (the entry's links' `most`: proposed on the open ground, as here, no link
/// is written); up to 121 members, open for ten minutes.
fn lecture() -> ActivityKind {
    let role = |r: &str, within, most| Role {
        name: name(r),
        place: name("souls:here"),
        claims: Vec::new(),
        mv: None,
        stands: Vec::new(),
        within,
        link: Some(RoleLink {
            ty: name(r),
            soul: false,
            on: "test:lectern".into(),
            most: Some(most),
        }),
        least: 1,
        turns: true,
    };
    ActivityKind {
        name: name(&full(LECTURE)),
        revision: 1,
        roles: vec![
            role(SPEAKER, None, 1),
            role(LISTENER, Some(12_000_000), 120),
        ],
        proposal_lasts: 600_000_000,
        leave_within: 400_000,
        most: 121,
        beat: false,
        follows: None,
    }
}

fn humanoid() -> Family {
    let r = |n: &str, class, slot| Resource {
        name: name(n),
        class,
        slot,
    };
    Family {
        name: name("souls:humanoid"),
        resources: vec![
            r("souls:leg-left", Class::Locomotion, None),
            r("souls:leg-right", Class::Locomotion, None),
            r("souls:hand-left", Class::Manipulator, Some(1)),
            r("souls:hand-right", Class::Manipulator, Some(2)),
            r("souls:voice", Class::Voice, None),
            r("souls:eyes", Class::Gaze, None),
        ],
    }
}

/// N2's test world as a town, its ground and its building's upper floor.
fn town() -> (Town, Id, Id) {
    let w = testworld::generate(1, 0).expect("the test world");
    let Import {
        tree, rules, nodes, ..
    } = import_eden::load(&w.text).expect("the test world loads");
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/e106-town/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(nodes["world"].scope().0.to_vec())),
        (4, nodes["world"].to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(Vec::new())),
        (7, Value::Array(Vec::new())),
    ]));
    let header = Header::read(&encode(&v).unwrap()).unwrap();
    let next = tree.to_state().next;
    let (ground, upstairs) = (nodes["ground"], nodes["building/floor-1"]);
    let town = Town::new(tree, ground, Doors::new(header, rules, next)).expect("the town");
    (town, ground, upstairs)
}

fn ground() -> Id {
    town().1
}

/// The Souls' bodies (each Soul's id is its body's): 1 the speaker, 2 a listener standing in the hall, 3 one who sits
/// in the hall's chair, 4 one upstairs.
fn soul(n: u64) -> Id {
    Id::new(LINEAGE, n).unwrap()
}

fn lectern() -> Id {
    Id::new(Scope([0x5d; 16]), 1).unwrap()
}

fn chair() -> Id {
    Id::new(Scope([0x5d; 16]), 2).unwrap()
}

/// The lectern on the open ground between the square and the building (its middle 14 m west, at x = -60 m).
fn lectern_at() -> Vec3 {
    Vec3::new(-46_000_000, 0, 0)
}

/// A chair on the upper floor, 1 m in front of Soul 4 in the building's axes.
fn upper_chair() -> Id {
    Id::new(Scope([0x5d; 16]), 3).unwrap()
}

fn chair_at() -> Vec3 {
    let l = lectern_at();
    Vec3::new(l.x + 2_000_000, 450_000, l.z + 6_000_000)
}

/// Where each body is added: the speaker at the lectern's stand point, Soul 2 8 m from the lectern, Soul 3 beside
/// the chair; Soul 4 on the upper floor, in the building's axes, 5.3 m from its middle: within 19.3 m of the lectern
/// on the level, inside the listeners' 24 m.
fn at(n: u64) -> Vec3 {
    let l = lectern_at();
    match n {
        1 => Vec3::new(l.x, 0, l.z + 520_000),
        2 => Vec3::new(l.x, 0, l.z + 8_000_000),
        3 => Vec3::new(l.x + 3_000_000, 0, l.z + 7_000_000),
        _ => Vec3::new(4_000_000, 0, 3_500_000),
    }
}

fn header(zone: Id) -> Header {
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/e106/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(zone.scope().0.to_vec())),
        (4, zone.to_value()),
        (5, Value::Uint(0)),
        (
            6,
            Value::Array(
                [PLACE, WALKER, LECTURE]
                    .iter()
                    .map(|k| Value::Text(name(&full(k))))
                    .collect(),
            ),
        ),
        (7, Value::Array(Vec::new())),
    ]));
    Header::read(&encode(&v).unwrap()).unwrap()
}

/// The world's rules (T2): the ground takes bodies and lectures.
fn tree_rules() -> TreeRules {
    let k = |owner: &str, children: &[&str]| Kind {
        owner: owner.into(),
        children: children.iter().map(|c| (*c).to_owned()).collect(),
        slots: BTreeMap::new(),
        hands: None,
        fields: Default::default(),
    };
    TreeRules {
        kinds: BTreeMap::from([
            (full(PLACE), k("place", &["body", LECTURE])),
            (full(WALKER), k("family", &[])),
            (full(LECTURE), k("activity", &[])),
        ]),
        souls: (1..=4).map(soul).collect(),
        audiences: BTreeMap::new(),
    }
}

/// The world as built: the four walkers' nodes on the ground.
fn world() -> Replica {
    let g = ground();
    let h = header(g);
    let mut r = Replica::start(h.stored()).expect("a replica");
    let effects: Vec<Value> = (1..=4)
        .map(|n| {
            Effect {
                envelope: Envelope {
                    sequence: n - 1,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: g,
                },
                body: Body::Changes(vec![ChangeRec {
                    change: Change::Create {
                        node: soul(n),
                        kind: name(&full(WALKER)),
                        pose: Pose {
                            frame: Frame {
                                node: g,
                                slot: None,
                            },
                            position: at(n.min(3)),
                            orientation: Quat::IDENTITY,
                            support: Support::Surface {
                                surface: g,
                                height: 0,
                            },
                        },
                        audience: Audience::Everyone,
                        fields: BTreeMap::new(),
                    },
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            }
            .to_value()
        })
        .collect();
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(h.hash().to_bytes())),
        (2, Value::Array(effects)),
    ])))
    .unwrap();
    r.apply(&Part::read(&part).unwrap())
        .expect("the world as built");
    r
}

fn place(text: &str) -> Result<Place, replica::effects::Refusal> {
    Place::from_value(&decode(&fixture_bytes(text)?).unwrap().value)
}

/// The bodies, the lectern's standing slot and the chair; the speaker held standing in the lectern's slot.
fn bodies() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground, upstairs) = town();
    let on = |n: u64| {
        let node = if n == 4 { upstairs } else { ground };
        town.surfaces[&node].place(soul(n), Frame { node, slot: None }, at(n), Quat::IDENTITY)
    };
    let placed = (1..=4).map(on).collect::<Result<Vec<_>, _>>()?;
    let mut b = Bodies::new(town, 50_000)?;
    for p in placed {
        b.add_body(humanoid(), p)?;
    }
    let l = lectern_at();
    b.add_place(PlaceAt {
        thing: lectern(),
        place: place(LECTERN)?,
        point: Vec3::new(l.x, 100_000, l.z),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
        in_order: false,
    })?;
    b.add_place(PlaceAt {
        thing: chair(),
        place: place(CHAIR)?,
        point: chair_at(),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
        in_order: false,
    })?;
    b.add_place(PlaceAt {
        thing: upper_chair(),
        place: place(CHAIR)?,
        point: Vec3::new(4_000_000, 450_000, 2_500_000),
        facing: Quat::IDENTITY,
        floor: upstairs,
        more: Vec::new(),
        turns: Vec::new(),
        in_order: false,
    })?;
    let pose = Pose {
        frame: Frame {
            node: lectern(),
            slot: None,
        },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: Support::Slot,
    };
    let refused = b.seat_placed(&Placed::from([(soul(1), (pose, Some(Stance::Stand)))]), 0);
    assert!(
        refused.is_empty(),
        "the speaker at the lectern: {refused:?}"
    );
    let speaker = b.runner.controller.body(soul(1)).expect("the speaker").pose;
    assert_eq!(
        speaker.support,
        Support::Slot,
        "the speaker is in the lectern's slot"
    );
    Ok(b)
}

/// A scripted Soul on the world's socket: its stream, its id and its last sequence.
struct Client(UnixStream, Id, u64);

impl Client {
    /// One intent and its one answer, `started` read past: a receipt's entries, or a refusal's reason and detail.
    fn act(
        &mut self,
        verb: &str,
        target: Option<Id>,
        p: &[(u64, Value)],
    ) -> Result<Vec<u64>, String> {
        self.2 += 1;
        let i = Intent {
            actor: Actor::Soul(self.1),
            verb: name(verb),
            target: target.map(Target::Node),
            parameters: p.iter().cloned().collect(),
            sequence: self.2,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: answers::now() + 60_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let bytes = encode(&i.to_value()).unwrap();
        self.0
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        self.0.write_all(&bytes).unwrap();
        let a = loop {
            let mut len = [0u8; 4];
            self.0.read_exact(&mut len).expect("an answer");
            let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
            self.0.read_exact(&mut frame).unwrap();
            if answers::progress_of(&frame).is_some() {
                continue;
            }
            let Value::Map(mut m) = decode(&frame).unwrap().value else {
                panic!("a frame")
            };
            let Some(Value::Map(a)) = m.remove(&2) else {
                panic!("an answer")
            };
            if a.get(&3) != Some(&Value::Uint(3)) {
                break a;
            }
        };
        match (a.get(&3), a.get(&5)) {
            (Some(Value::Uint(1)), Some(Value::Array(e))) => Ok(e
                .iter()
                .map(|v| match v {
                    Value::Uint(n) => *n,
                    _ => panic!("an entry"),
                })
                .collect()),
            (Some(Value::Uint(2)), _) => {
                let reason = match a.get(&4) {
                    Some(Value::Text(t)) => t.as_str().to_owned(),
                    other => panic!("a refusal: {other:?}"),
                };
                let detail = match a.get(&8) {
                    Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                    _ => String::new(),
                };
                Err(format!("{reason}: {detail}"))
            }
            other => panic!("an answer: {other:?}"),
        }
    }

    fn join(&mut self, open: Id, role: &str) -> Result<Vec<u64>, String> {
        self.act("activity:join", Some(open), &[(1, Value::Text(name(role)))])
    }
}

/// A world serving on a socket, and its log.
struct Run {
    world: answers::World,
    store: Mem,
    path: std::path::PathBuf,
}

impl Run {
    fn start(tag: &str) -> Run {
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.bodies = Some(Box::new(|_: &Placed| bodies()));
        cfg.engine = Some((tree_rules(), vec![lecture()]));
        let rules = Rules {
            kinds: Json::Obj(Vec::new()).into(),
            moves: Json::Obj(Vec::new()),
        };
        let store = Mem::with(Vec::new());
        let world = answers::start(world(), rules, store.clone(), cfg).expect("the world starts");
        let path = std::env::temp_dir().join(format!("e106-{tag}-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        let door = world.door();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let door = door.clone();
                std::thread::spawn(move || answers::serve(door, stream));
            }
        });
        Run { world, store, path }
    }

    fn client(&self, n: u64) -> Client {
        let s = UnixStream::connect(&self.path).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        Client(s, soul(n), 0)
    }

    /// The lecture the entries numbered `seq` created.
    fn created(&self, seq: &[u64]) -> Id {
        let log = self.store.0.lock().unwrap().bytes.clone();
        recover(&log)
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .flat_map(|r| Part::read(&r).unwrap().effects)
            .filter(|e| seq.contains(&e.envelope.sequence))
            .find_map(|e| match e.body {
                Body::Changes(cs) => cs.into_iter().find_map(|c| match c.change {
                    Change::Create { node, kind, .. } if kind.as_str() == full(LECTURE) => {
                        Some(node)
                    }
                    _ => None,
                }),
                _ => None,
            })
            .unwrap_or_else(|| panic!("no lecture created in {seq:?}"))
    }

    /// Whether the log's last row of `soul`'s body has it resting in a slot.
    fn in_slot(&self, soul: Id) -> bool {
        let log = self.store.0.lock().unwrap().bytes.clone();
        recover(&log)
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .flat_map(|r| match Part::read(&r).unwrap().rest.get(&BODIES) {
                Some(Value::Array(rows)) => rows.clone(),
                _ => Vec::new(),
            })
            .filter_map(|v| read_row(&v))
            .rfind(|(b, _, _)| *b == soul)
            .is_some_and(|(_, p, _)| p.support == Support::Slot)
    }

    /// Waits up to 10 s for `soul`'s body to rest in its seat.
    fn seated(&self, soul: Id) -> bool {
        (0..200).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            self.in_slot(soul)
        })
    }

    fn stop(self) {
        self.world.stop();
        let _ = std::fs::remove_file(&self.path);
    }
}

#[test]
fn e106_a_lecture_at_the_lectern_is_joined_standing_and_seated_and_refused_upstairs() {
    let run = Run::start("lecture");
    let mut c: Vec<Client> = (1..=4).map(|n| run.client(n)).collect();
    let kind = [(1, Value::Text(name(&full(LECTURE))))];
    let open = run.created(
        &c[0]
            .act("activity:propose", Some(ground()), &kind)
            .expect("the speaker proposes the lecture from the lectern"),
    );
    c[0].join(open, SPEAKER)
        .expect("the speaker joins at the lectern");
    // Soul 3 sits in the hall's chair, and Soul 4 in the upper floor's, through the gateway, before anyone joins.
    for (k, seat) in [(2, chair()), (3, upper_chair())] {
        c[k].act("eden:walk", Some(seat), &[])
            .expect("walks to its chair");
        c[k].act("eden:sit", Some(seat), &[]).expect("sits");
        assert!(run.seated(soul(k as u64 + 1)), "Soul {} is seated", k + 1);
    }
    // E106.2: a listener standing in the hall, 8 m from the lectern; one seated in the hall; one seated upstairs.
    let standing = c[1].join(open, LISTENER);
    let seated = c[2].join(open, LISTENER);
    let upstairs = c[3].join(open, LISTENER);
    println!("e106: standing in the hall: {standing:?}");
    println!("e106: seated in the hall: {seated:?}");
    println!("e106: seated upstairs: {upstairs:?}");
    // Soul 4 rises and stands upstairs: still another floor.
    c[3].act("eden:rise", None, &[]).expect("Soul 4 rises");
    let risen = c[3].join(open, LISTENER);
    println!("e106: standing upstairs: {risen:?}");
    standing.expect("a listener standing in the hall joins");
    seated.expect("a Soul seated in the hall joins as a listener");
    for r in [upstairs, risen] {
        let r = r.expect_err("upstairs is another floor");
        assert!(
            r.starts_with("together.too-far") && r.contains("not on one floor"),
            "{r}"
        );
    }
    run.stop();
}
