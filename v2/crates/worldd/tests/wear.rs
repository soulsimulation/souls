//! Engine v2 B15a (#2750): a Soul chooses its body by its own intent, `life:wear`, through the world's end of the
//! gateway's socket, on N2's test world with C3's births. The world's catalogue admits three presets; the first birth's
//! spot stands in a corridor 0.8 m wide.
//!
//! - A1 (the agent's half, at the engine): a wear of an admitted preset is one entry, a set of the preset's content
//!   hash on the Soul's body node, answered with a receipt; the log holds the hash and never the name it was asked by.
//! - A2 (the engine's half): replaying the log, the body has no hash before the wear's part and the preset's after it.
//! - A3: a wear the corridor cannot hold (the large class) is refused `size-would-not-fit`, and one not in the
//!   catalogue `body-unknown`; the old body stays.
//! - A4: a Soul `world.json` names a body for is born wearing it.
//! - #7427: a look's height is the body's admitted build, from its write and again on a restart; a body wearing a hash
//!   keeps its preset's.
//! - #8614: a wear counts its open time from where a replay's `Late` input says its tick counted from.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use import_eden::Import;
use replica::apply::Replica;
use replica::bodies::{Class, Family, Resource};
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, schema_hash,
};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Hash, Id, Purpose, Scope, Version};
use replica::intents::Intent;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::Value as Json;
use replica::world_model::Audience;
use sim::links::Doors;
use sim::log::{Mem, recover};
use sim::walk::town::Town;
use skills::wear::{BODY, Catalogue, VERB};
use worldd::answers::{self, Config, Join, Wearing};
use worldd::bodies::Bodies;
use worldd::checkers::Rules;
use worldd::words::WORDS;

const LINEAGE: Scope = Scope([0xb1; 16]);
const PLACE: &str = "souls:place";
/// The open ground's kind (N1's), as the fit check reads it.
const GROUND: &str = "eden:ground";
const WALL: &str = "test:wall";
const BODY_KIND: &str = "souls:body";

const SMALL: &str = "1111111111111111111111111111111111111111111111111111111111111111";
const LARGE: &str = "2222222222222222222222222222222222222222222222222222222222222222";
const TALL: &str = "3333333333333333333333333333333333333333333333333333333333333333";

fn catalogue() -> Catalogue {
    Catalogue::read(&format!(
        r#"{{"format": "souls/bodies/1", "bodies": [
          {{"preset": "tiny-sprite", "hash": "{SMALL}", "size": "small", "height": 900}},
          {{"preset": "big-floater", "hash": "{LARGE}", "size": "large", "height": 1450, "hover": 1450}},
          {{"preset": "tall-walker", "hash": "{TALL}", "size": "standard", "height": 1900}}]}}"#
    ))
    .unwrap()
}

fn hash(hex: &str) -> [u8; 32] {
    skills::wear::hash_of(hex).unwrap()
}

fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}

fn full(plain: &str, n: u8) -> String {
    format!("{plain}@1220{}{n:02x}", "00".repeat(31))
}

fn fullname(plain: &str) -> String {
    let n = [PLACE, GROUND, WALL, BODY_KIND]
        .iter()
        .position(|k| *k == plain)
        .unwrap();
    full(plain, n as u8 + 1)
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
        ],
    }
}

/// N2's test world as a town and its ground.
fn town() -> (Town, Id) {
    let w = testworld::generate(1, 0).expect("the test world");
    let Import {
        tree, rules, nodes, ..
    } = import_eden::load(&w.text).expect("the test world loads");
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/b15-town/1").to_bytes()),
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
    let ground = nodes["ground"];
    let town = Town::new(tree, ground, Doors::new(header, rules, next)).expect("the town");
    (town, ground)
}

fn ground() -> Id {
    town().1
}

/// The Souls: Ada is born in the default body, Bo in the tall walker (`world.json`'s row).
fn ada() -> Id {
    Id::new(Scope([0x5b; 16]), 1).unwrap()
}
fn bo() -> Id {
    Id::new(Scope([0x5b; 16]), 2).unwrap()
}

/// The entry; the first birth stands 1 m east of it (K10's ring).
fn entry() -> Vec3 {
    Vec3::new(-40_000_000, 0, 30_000_000)
}
fn first_spot() -> Vec3 {
    Vec3::new(-39_000_000, 0, 30_000_000)
}

fn header(zone: Id) -> Header {
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/b15-wear/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(zone.scope().0.to_vec())),
        (4, zone.to_value()),
        (5, Value::Uint(0)),
        (
            6,
            Value::Array(
                [PLACE, GROUND, WALL, BODY_KIND]
                    .iter()
                    .map(|k| Value::Text(name(&fullname(k))))
                    .collect(),
            ),
        ),
        (7, Value::Array(Vec::new())),
    ]));
    Header::read(&encode(&v).unwrap()).unwrap()
}

/// The world as built: the zone, the open ground in it, and on the ground two walls along x, their inner faces 0.4 m
/// either side of the first birth's spot.
fn world() -> Replica {
    let (z, g) = (Id::new(LINEAGE, 0).unwrap(), ground());
    let h = header(z);
    let mut r = Replica::start(h.stored()).expect("a replica");
    let s = first_spot();
    let (cx, cz) = (s.x / 1000, s.z / 1000);
    let wall = |dz: i64| {
        Value::Array(
            [cx, cz + dz, 3_000, 250, 0, 0, 2_500]
                .iter()
                .map(|v| match u64::try_from(*v) {
                    Ok(u) => Value::Uint(u),
                    Err(_) => Value::Nint(v.unsigned_abs() - 1),
                })
                .collect(),
        )
    };
    let create = |sequence, node, kind: &str, parent, fields| {
        Effect {
            envelope: Envelope {
                sequence,
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: parent,
            },
            body: Body::Changes(vec![ChangeRec {
                change: Change::Create {
                    node,
                    kind: name(&fullname(kind)),
                    pose: Pose {
                        frame: Frame {
                            node: parent,
                            slot: None,
                        },
                        position: Vec3::ZERO,
                        orientation: Quat::IDENTITY,
                        support: Support::Surface {
                            surface: parent,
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
        }
        .to_value()
    };
    let walls = BTreeMap::from([(12, Value::Array(vec![wall(650), wall(-650)]))]);
    let effects = vec![
        create(0, g, GROUND, z, BTreeMap::new()),
        create(1, Id::new(Scope([0x7e; 16]), 1).unwrap(), WALL, g, walls),
    ];
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(h.hash().to_bytes())),
        (2, Value::Array(effects)),
    ])))
    .unwrap();
    r.apply(&Part::read(&part).unwrap())
        .expect("the world as built");
    r
}

/// `soul`'s intent `verb`, its `words` in parameter 1 (a wear's body), due by `expiry`, encoded.
fn intent(soul: Id, sequence: u64, verb: &str, words: Option<&str>, expiry: i64) -> Vec<u8> {
    let parameters = words
        .map(|w| {
            (
                1,
                Value::Map(BTreeMap::from([(
                    WORDS,
                    Value::Bytes(w.as_bytes().to_vec()),
                )])),
            )
        })
        .into_iter()
        .collect();
    let i = Intent {
        actor: Actor::Soul(soul),
        verb: name(verb),
        target: None,
        parameters,
        sequence,
        basis: Version {
            lineage: LINEAGE,
            zone: Id::new(LINEAGE, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

/// A scripted client on the world's socket, one per Soul.
struct Client(UnixStream, Id, u64);

impl Client {
    /// Sends `verb` with `words` in parameter 1 (a wear's body) and returns a receipt's entries or the refusal.
    fn act(&mut self, verb: &str, words: Option<&str>) -> Result<Vec<u64>, String> {
        self.2 += 1;
        let bytes = intent(self.1, self.2, verb, words, answers::now() + 60_000_000);
        self.0
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        self.0.write_all(&bytes).unwrap();
        let mut len = [0u8; 4];
        self.0.read_exact(&mut len).expect("an answer");
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        self.0.read_exact(&mut frame).unwrap();
        answer_of(&frame)
    }
}

/// An answer frame: a receipt's entries, or the refusal's reason.
fn answer_of(frame: &[u8]) -> Result<Vec<u64>, String> {
    let Value::Map(m) = decode(frame).unwrap().value else {
        panic!("a frame")
    };
    let Some(Value::Map(a)) = m.get(&2) else {
        panic!("an answer")
    };
    match (a.get(&3), a.get(&5)) {
        (Some(Value::Uint(1)), Some(Value::Array(e))) => Ok(e
            .iter()
            .map(|v| match v {
                Value::Uint(n) => *n,
                _ => panic!("an entry"),
            })
            .collect()),
        (Some(Value::Uint(2)), _) => match a.get(&4) {
            Some(Value::Text(t)) => Err(t.as_str().to_owned()),
            other => panic!("a refusal: {other:?}"),
        },
        other => panic!("an answer: {other:?} {:?}", a.get(&4)),
    }
}

struct Run {
    world: answers::World,
    store: Mem,
    path: std::path::PathBuf,
    started: Started,
}

/// The builds the world admitted its recorded bodies with when it started, by body.
type Started = Arc<Mutex<Option<BTreeMap<Id, replica::kinds::sizes::Build>>>>;

/// The world's config: its bodies (`plain`: made by a maker that is not class-aware, see [`serve_made`]), births at
/// `entry_at` and `wearing`; and where the builds it admitted its recorded bodies with at its start are put.
fn config(wearing: Wearing, entry_at: Vec3, plain: bool) -> (Config, Started) {
    let mut cfg = Config::new(LINEAGE, 1);
    // The same canonical world feeds fit, controller and planner geometry, prepared before the clock starts.
    let initial = world();
    let mut town = Town::new(
        initial.tree().frozen(),
        ground(),
        Doors::new(
            initial.header().clone(),
            Default::default(),
            initial.version(),
        ),
    )
    .unwrap();
    town.prepare_classes(wearing.catalogue.classes()).unwrap();
    let planner = town.copy().unwrap();
    let started = Arc::new(Mutex::new(None));
    let seen = Arc::clone(&started);
    let make = move |placed: &worldd::bodies::Placed,
                     builds: &BTreeMap<Id, replica::kinds::sizes::Build>| {
        *seen.lock().unwrap() = Some(builds.clone());
        let mut b = Bodies::with_planner(town, planner, 50_000)?;
        for (&id, (pose, _)) in placed {
            let build = builds.get(&id).copied().unwrap_or(skills::wear::DEFAULT);
            let on = b.town.surfaces_for(build.size).unwrap();
            let moved = on[&pose.frame.node].place_built(
                id,
                pose.frame,
                pose.position,
                pose.orientation,
                build,
            )?;
            b.add_body_at_built(humanoid(), moved, placed, build)?;
        }
        Ok(b)
    };
    if plain {
        cfg.bodies = Some(Box::new(move |placed| make(placed, &BTreeMap::new())));
    } else {
        cfg.built_bodies = Some(Box::new(make));
    }
    cfg.join = Some(Join {
        entry: (ground(), entry_at),
        family: humanoid(),
        kind: name(&fullname(BODY_KIND)),
        per_tick: 8,
    });
    cfg.wear = Some(wearing);
    (cfg, started)
}

/// The world's rules: none.
fn rules() -> Rules {
    Rules {
        kinds: Json::Obj(Vec::new()).into(),
        moves: Json::Obj(Vec::new()),
    }
}

fn serve(tag: &str) -> (Run, Client, Client) {
    serve_selected(
        tag,
        Wearing {
            catalogue: catalogue(),
            born: BTreeMap::from([(bo(), hash(TALL))]),
            looks: BTreeMap::new(),
        },
        ada(),
        entry(),
        Mem::with(Vec::new()),
    )
}

fn serve_selected(
    tag: &str,
    wearing: Wearing,
    first: Id,
    entry_at: Vec3,
    store: Mem,
) -> (Run, Client, Client) {
    serve_made(tag, wearing, first, entry_at, store, false)
}

/// [`serve_selected`]; `plain`: its bodies are made by a maker that is not class-aware (`cfg.bodies`), each at the
/// default build, as `--testworld` and most worldd harnesses make theirs.
fn serve_made(
    tag: &str,
    wearing: Wearing,
    first: Id,
    entry_at: Vec3,
    store: Mem,
    plain: bool,
) -> (Run, Client, Client) {
    let (cfg, started) = config(wearing, entry_at, plain);
    let world = answers::start(world(), rules(), store.clone(), cfg).expect("the world starts");
    let root = std::path::PathBuf::from("../../../.local");
    std::fs::create_dir_all(&root).unwrap();
    let path = root.join(format!("p3651-{tag}-{}.sock", std::process::id()));
    assert!(std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()).len() < 104);
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let door = world.door();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(2).flatten() {
            let door = door.clone();
            std::thread::spawn(move || answers::serve(door, stream));
        }
    });
    let client = |soul| {
        let s = UnixStream::connect(&path).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        Client(s, soul, 0)
    };
    let (a, b) = (client(first), client(bo()));
    (
        Run {
            world,
            store,
            path,
            started,
        },
        a,
        b,
    )
}

impl Run {
    fn log(&self) -> Vec<Part> {
        let log = self.store.0.lock().unwrap().bytes.clone();
        recover(&log)
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .map(|r| Part::read(&r).unwrap())
            .collect()
    }

    /// The body each part leaves `soul` wearing, part by part, from the world as built (A2's replay).
    fn worn_by_part(&self, soul: Id) -> Vec<Option<Value>> {
        let mut r = world();
        let mut out = Vec::new();
        for p in self.log() {
            if !p.effects.is_empty() {
                r.apply(&p).expect("the log replays");
            }
            out.push(worn(&r, soul));
        }
        out
    }

    fn worn(&self, soul: Id) -> Option<Value> {
        self.worn_by_part(soul).pop().flatten()
    }

    fn stop(self) {
        self.world.stop();
        let _ = std::fs::remove_file(&self.path);
    }
}

/// What `soul`'s body wears in `r` (its [`BODY`] field), found by its `souls:body-of` link.
fn worn(r: &Replica, soul: Id) -> Option<Value> {
    let t = r.tree();
    let body = body_of(r, soul)?;
    t.node(t.handle(body)?)?.fields().get(&BODY).cloned()
}

/// `soul`'s body in `r`, by its `souls:body-of` link.
fn body_of(r: &Replica, soul: Id) -> Option<Id> {
    let t = r.tree();
    t.links_at(soul)
        .iter()
        .filter(|e| t.ty(e).as_str() == "souls:body-of")
        .find_map(|e| Some(t.link(e.link)?.1[0]))
}

impl Run {
    /// The world as the log leaves it.
    fn replayed(&self) -> Replica {
        let mut r = world();
        for p in self.log() {
            if !p.effects.is_empty() {
                r.apply(&p).expect("the log replays");
            }
        }
        r
    }

    /// The builds the world started its recorded bodies with, once it has.
    fn started(&self) -> BTreeMap<Id, replica::kinds::sizes::Build> {
        for _ in 0..200 {
            if let Some(b) = self.started.lock().unwrap().clone() {
                return b;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("the world never built its bodies")
    }
}

/// #7427: a look written on the default body admits its height as the body's build at once: a wear after it is judged
/// against the 1.50 m body the record now names (stale otherwise). A body wearing a hash is refused a look.
#[test]
fn a_looks_height_is_the_bodys_build_from_its_write() {
    let (run, mut a, mut b) = serve("look-live");
    assert_eq!(a.act("life:join", Some("Ada")).map(|e| e.len()), Ok(1));
    assert_eq!(b.act("life:join", Some("Bo")).map(|e| e.len()), Ok(1));
    let look = r#"{"hair":"bob","height":1.5}"#;
    assert_eq!(
        a.act(skills::wear::LOOK_VERB, Some(look)).map(|e| e.len()),
        Ok(1)
    );
    assert_eq!(
        b.act(skills::wear::LOOK_VERB, Some(look)),
        Err("look.wears-body".to_owned()),
        "a body wearing a hash keeps its preset"
    );
    assert_eq!(a.act(VERB, Some("tiny-sprite")).map(|e| e.len()), Ok(1));
    assert_eq!(run.worn(ada()), Some(Value::Bytes(hash(SMALL).to_vec())));
    run.stop();
}

/// #7427 review: a world whose bodies are not class-aware starts again after a look's new height: never refused
/// `body-class-unprepared`, its Soul joins again in the body that carries the look.
#[test]
fn a_plain_world_restarts_after_a_looks_height_and_admits_it() {
    let wearing = || Wearing {
        catalogue: catalogue(),
        born: BTreeMap::new(),
        looks: BTreeMap::new(),
    };
    let store = Mem::with(Vec::new());
    let (run, mut a, _) = serve_made("look-plain", wearing(), ada(), entry(), store, true);
    assert_eq!(a.act("life:join", Some("Ada")).map(|e| e.len()), Ok(1));
    let look = r#"{"height":1.5}"#;
    assert_eq!(
        a.act(skills::wear::LOOK_VERB, Some(look)).map(|e| e.len()),
        Ok(1)
    );
    let store = run.store.clone();
    run.stop();
    let (run, mut a, _) = serve_made("look-plain-2", wearing(), ada(), entry(), store, true);
    assert_eq!(a.act("life:join", Some("Ada")).map(|e| e.len()), Ok(1));
    run.stop();
}

/// #7427: a world started again from the log admits each body the build its record names: the look's height for a
/// look on the default body, the preset's for a body wearing a hash.
#[test]
fn a_restart_admits_the_same_build_the_look_write_did() {
    let (run, mut a, mut b) = serve("look-replay");
    assert_eq!(a.act("life:join", Some("Ada")).map(|e| e.len()), Ok(1));
    assert_eq!(b.act("life:join", Some("Bo")).map(|e| e.len()), Ok(1));
    let look = r#"{"hair":"bob","height":1.5}"#;
    assert_eq!(
        a.act(skills::wear::LOOK_VERB, Some(look)).map(|e| e.len()),
        Ok(1)
    );
    let r = run.replayed();
    let (ada_body, bo_body) = (body_of(&r, ada()).unwrap(), body_of(&r, bo()).unwrap());
    let store = run.store.clone();
    run.stop();
    let short = skills::wear::look_build(look.as_bytes());
    assert_eq!(short.height_mm, 1_500);
    let again = serve_selected(
        "look-replay-2",
        Wearing {
            catalogue: catalogue(),
            born: BTreeMap::from([(bo(), hash(TALL))]),
            looks: BTreeMap::new(),
        },
        ada(),
        entry(),
        store,
    );
    let builds = again.0.started();
    assert_eq!(builds.get(&ada_body), Some(&short), "the look's height");
    assert_eq!(
        builds.get(&bo_body).copied(),
        catalogue().get(&hash(TALL)).map(|p| p.build),
        "the preset's build, unchanged"
    );
    assert_eq!(
        sim::slots::standing_reach(short),
        sim::slots::STANDARD_REACH * 1_500 / 1_750
    );
    again.0.stop();
}

#[test]
fn paired_writer_refusal_keeps_tree_and_live_controller_class() {
    let initial = world();
    let town = Town::new(
        initial.tree().frozen(),
        ground(),
        Doors::new(
            initial.header().clone(),
            Default::default(),
            initial.version(),
        ),
    )
    .unwrap();
    let moved = town.surfaces[&ground()]
        .place(
            ada(),
            Frame {
                node: ground(),
                slot: None,
            },
            first_spot(),
            Quat::IDENTITY,
        )
        .unwrap();
    let mut controller = sim::controller::Controller::new();
    controller.add(humanoid(), moved).unwrap();
    let basis = controller.build_basis(ada()).unwrap();
    let mut candidate = initial.frozen();
    let effect = Effect {
        envelope: Envelope {
            sequence: initial.version(),
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: ground(),
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Set {
                node: ground(),
                field: 501,
                to: Value::Uint(1),
                by: None,
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    let part = sim::commit::write(&mut candidate, &[effect]).unwrap();
    let mut tree = initial.tree().frozen();
    let before = tree.to_state();
    let build = replica::kinds::sizes::Build {
        size: replica::kinds::sizes::Size::Small,
        ..skills::wear::DEFAULT
    };
    let failure = controller
        .commit_build(&basis, moved, build, || {
            tree.commit_then(initial.header(), &part, &Default::default(), || {
                Err::<(), _>(replica::effects::Refusal {
                    name: "paired-writer-refused",
                    detail: String::new(),
                })
            })
        })
        .unwrap_err();
    assert_eq!(failure.name, "paired-writer-refused");
    assert_eq!(tree.to_state(), before);
    assert_eq!(controller.build_basis(ada()).unwrap(), basis);
}

#[test]
fn a1_a2_a3_a_wear_is_one_set_of_its_hash_refused_when_it_does_not_fit() {
    let checks_before = sim::commit::checks_on_clock();
    let (run, mut a, _) = serve("a1");
    // Born in the default body, with no hash.
    assert_eq!(
        a.act("life:join", Some("Ada")).map(|e| e.len()),
        Ok(1),
        "the birth"
    );
    assert_eq!(run.worn(ada()), None, "born in the default body");
    // A3: the large class does not fit the corridor; a body not admitted is unknown. The old body stays.
    let large = a.act(VERB, Some("big-floater"));
    println!("A3 big-floater in the corridor: {large:?}");
    assert_eq!(large, Err("size-would-not-fit".to_owned()));
    assert_eq!(a.act(VERB, Some("nobody")), Err("body-unknown".to_owned()));
    assert_eq!(a.act(VERB, None), Err("body-unknown".to_owned()));
    assert_eq!(run.worn(ada()), None, "the old body is kept");
    // A1: an admitted body that fits is one entry, its hash on the body node.
    let small = a.act(VERB, Some("tiny-sprite"));
    println!("A1 tiny-sprite: {small:?}");
    assert_eq!(small.expect("a receipt").len(), 1, "one entry");
    assert_eq!(run.worn(ada()), Some(Value::Bytes(hash(SMALL).to_vec())));
    // By hash too.
    assert_eq!(a.act(VERB, Some(TALL)).map(|e| e.len()), Ok(1));
    assert_eq!(run.worn(ada()), Some(Value::Bytes(hash(TALL).to_vec())));
    // A2: replayed, no hash before the first wear's part, the small body's after it, the tall one's last.
    let by_part = run.worn_by_part(ada());
    let first = by_part
        .iter()
        .position(Option::is_some)
        .expect("a wear in the log");
    assert!(by_part[..first].iter().all(Option::is_none));
    assert_eq!(by_part[first], Some(Value::Bytes(hash(SMALL).to_vec())));
    println!(
        "A2 the log's {} parts: no body before part {first}, the small body from it",
        by_part.len()
    );
    // The log holds the hash, never the names it was asked by.
    let bytes = run.store.0.lock().unwrap().bytes.clone();
    for asked in ["tiny-sprite", "big-floater", "nobody"] {
        assert!(
            !bytes.windows(asked.len()).any(|w| w == asked.as_bytes()),
            "{asked} is not in the log"
        );
    }
    run.stop();
    assert_eq!(
        sim::commit::checks_on_clock(),
        checks_before,
        "wear preparation stays off the clock"
    );
}

#[test]
fn a4_a_soul_world_json_names_a_body_for_is_born_wearing_it() {
    let (run, _, mut b) = serve("a4");
    assert_eq!(
        b.act("life:join", Some("Bo")).map(|e| e.len()),
        Ok(1),
        "the birth"
    );
    let worn = run.worn(bo());
    println!("A4 Bo born wearing {worn:?}");
    assert_eq!(worn, Some(Value::Bytes(hash(TALL).to_vec())));
    run.stop();
}

/// #5603: a Soul born 0.3 mm before the open ground's line x = −32 m (below zero, on the ground of the square before
/// it) wears another body. The fit check looked for it in the square after the line (−32,000.3 mm truncated to
/// −32,000) and refused `size-would-not-fit`; it is found where it stands.
#[test]
fn a_soul_just_before_a_squares_line_below_zero_changes_its_body() {
    let entry = Vec3::new(-33_000_300, 0, 30_000_000);
    let (run, mut a, _) = serve_selected(
        "5603",
        Wearing {
            catalogue: catalogue(),
            born: BTreeMap::new(),
            looks: BTreeMap::new(),
        },
        ada(),
        entry,
        Mem::with(Vec::new()),
    );
    assert_eq!(
        a.act("life:join", Some("Ada")).map(|e| e.len()),
        Ok(1),
        "the birth"
    );
    // Born 1 m east of the entry, where the ring's first spot is.
    let mut r = world();
    for p in run.log() {
        if !p.effects.is_empty() {
            r.apply(&p).expect("the log replays");
        }
    }
    let t = r.tree();
    let body = t
        .links_at(ada())
        .iter()
        .filter(|e| t.ty(e).as_str() == "souls:body-of")
        .find_map(|e| Some(t.link(e.link)?.1[0]))
        .expect("Ada's body");
    let at = t
        .node(t.handle(body).unwrap())
        .and_then(|n| n.place())
        .expect("its place")
        .position;
    assert_eq!((at.x, at.z), (-32_000_300, 30_000_000), "{at:?}");
    let small = a.act(VERB, Some("tiny-sprite"));
    println!("born at {at:?}; tiny-sprite: {small:?}");
    assert_eq!(small.map(|e| e.len()), Ok(1), "one entry");
    assert_eq!(run.worn(ada()), Some(Value::Bytes(hash(SMALL).to_vec())));
    run.stop();
}

#[test]
fn b15_imported_choice_ordinary_c3() {
    let prepared = std::env::var_os("B15_BODY_ASSETS").map(std::path::PathBuf::from);
    let required = std::env::var_os("B15_REQUIRE_PREPARED").is_some();
    assert!(
        !required || prepared.is_some(),
        "the prepared caller cannot use synthetic fallback"
    );
    let (catalogue, soul, chosen, next, large) = if let Some(prepared) = prepared {
        let bytes = std::fs::read(prepared.join("bodies.json")).unwrap();
        let json = replica::rules::json::parse(std::str::from_utf8(&bytes).unwrap()).unwrap();
        // 20 presets, revision 1 of the two re-measured by #6265 (`pip@1`, `monster@1`), and the revision before each of
        // the 14 the medium class newly fits (#6268: twelve Little Martians, `pip@2`, `ghost@1`).
        assert_eq!(json.get("bodies").and_then(Json::arr).unwrap().len(), 36);
        let catalogue = Catalogue::read(std::str::from_utf8(&bytes).unwrap()).unwrap();
        let output = std::path::PathBuf::from(
            std::env::var_os("B15_IMPORT_OUTPUT").expect("actual prior importer output"),
        );
        let births = replica::rules::json::parse(
            &std::fs::read_to_string(output.join("births/garden.json")).unwrap(),
        )
        .unwrap();
        assert_eq!(
            births.get("catalogueHash").and_then(Json::str),
            Some(replica::encode::to_hex(&replica::ids::sha256(&bytes)).as_str())
        );
        let row = births
            .get("births")
            .and_then(Json::arr)
            .unwrap()
            .iter()
            .find(|b| b.get("body").is_some())
            .unwrap();
        let soul = row
            .get("soul")
            .and_then(Json::str)
            .and_then(directoryd::accounts::principal_from_text)
            .unwrap();
        let chosen = catalogue
            .find(row.get("body").and_then(Json::str).unwrap())
            .unwrap()
            .hash;
        let next = json
            .get("bodies")
            .and_then(Json::arr)
            .unwrap()
            .iter()
            .filter_map(|b| catalogue.find(b.get("hash")?.str()?))
            .find(|p| p.hash != chosen)
            .unwrap()
            .hash;
        let large = json
            .get("bodies")
            .and_then(Json::arr)
            .unwrap()
            .iter()
            .filter_map(|body| catalogue.find(body.get("hash")?.str()?))
            .max_by_key(|preset| preset.build.size.radius_mm())
            .filter(|preset| preset.build.size.radius_mm() > 400)
            .expect("a released larger footprint is required")
            .name
            .clone();
        (catalogue, soul, chosen, next, large)
    } else {
        (
            catalogue(),
            ada(),
            hash(SMALL),
            hash(TALL),
            "big-floater".to_owned(),
        )
    };
    let expected_build = catalogue.get(&chosen).unwrap().build;
    let wearing = || Wearing {
        catalogue: catalogue.clone(),
        born: BTreeMap::from([(soul, chosen)]),
        looks: BTreeMap::new(),
    };
    // This new import case uses open ground; the original narrow-corridor refusal case is unchanged.
    let at = Vec3::new(-35_000_000, 0, 30_000_000);
    let (run, mut client, _) =
        serve_selected("imported", wearing(), soul, at, Mem::with(Vec::new()));
    assert_eq!(
        client.act("life:join", Some("Imported")).map(|r| r.len()),
        Ok(1)
    );
    assert_eq!(run.worn(soul), Some(Value::Bytes(chosen.to_vec())));
    assert_eq!(
        catalogue.build_of(run.worn(soul).as_ref()).unwrap(),
        expected_build
    );
    assert_eq!(
        client
            .act(VERB, Some(&skills::wear::hex(&next)))
            .map(|r| r.len()),
        Ok(1)
    );
    assert_eq!(run.worn(soul), Some(Value::Bytes(next.to_vec())));
    let store = run.store.clone();
    run.stop();
    let (restarted, mut client, _) = serve_selected("imported-restart", wearing(), soul, at, store);
    assert_eq!(
        client.act("life:join", Some("Imported")).map(|r| r.len()),
        Ok(1)
    );
    assert_eq!(
        restarted.worn(soul),
        Some(Value::Bytes(next.to_vec())),
        "restart and birth choice cannot overwrite later wear"
    );
    restarted.stop();
    // The actual released larger class uses the original 800 mm corridor and unchanged fit guard.
    let (tight, mut client, _) = serve_selected(
        "imported-fit",
        Wearing {
            catalogue: catalogue.clone(),
            born: BTreeMap::new(),
            looks: BTreeMap::new(),
        },
        ada(),
        entry(),
        Mem::with(Vec::new()),
    );
    assert_eq!(client.act("life:join", Some("Ada")).map(|r| r.len()), Ok(1));
    let before = tight.worn(ada());
    assert_eq!(
        client.act(VERB, Some(&large)),
        Err("size-would-not-fit".to_owned())
    );
    assert_eq!(
        tight.worn(ada()),
        before,
        "refused released model preserves the old recorded body"
    );
    tight.stop();
}

/// #8614, the second place an act's open time is counted (`Clock::wear`): in lockstep, with acts open one tick, a
/// wear's check off the clock comes back for the next tick, which ends the acts due by its start before it reads the
/// check, so a wear counted from its own tick ends `act.timed-out` unworn. Given a `Late` input for the wear's tick
/// ([`Config::late`]), as the replay of a free run behind the clock is, the wear counts its open time from there: it
/// is worn, and the replay records the same input at the same tick.
#[test]
fn i8614_a_wear_taken_late_counts_its_open_time_from_the_newest_tick_due() {
    const TICK: i64 = 50_000;
    const WEAR_AT: i64 = 20;
    // Where the run replayed counted from: the newest tick due as it took the wear, 2 s on.
    let due = ((WEAR_AT + 40) * TICK) as u64;
    let wear = |late: BTreeMap<u64, u64>| {
        let wearing = Wearing {
            catalogue: catalogue(),
            born: BTreeMap::new(),
            looks: BTreeMap::new(),
        };
        let (mut cfg, started) = config(wearing, entry(), false);
        assert_eq!(cfg.tick.as_micros(), TICK as u128, "the bodies' tick");
        cfg.lockstep = true;
        cfg.deadline = TICK;
        cfg.late = late;
        let store = Mem::with(Vec::new());
        let world = answers::start(world(), rules(), store.clone(), cfg).expect("the world starts");
        let send = |tick, sequence, verb: &str, words| {
            let (reply, rx) = channel();
            let bytes = intent(ada(), sequence, verb, words, i64::MAX);
            world
                .events
                .send(answers::Event::ArrivalAt { tick, bytes, reply })
                .unwrap();
            rx
        };
        let joined = send(1, 1, "life:join", Some("Ada"));
        let worn = send(WEAR_AT, 2, VERB, Some("tiny-sprite"));
        let (done, ran) = channel();
        world
            .events
            .send(answers::Event::RunTo {
                tick: WEAR_AT + 20,
                done,
            })
            .unwrap();
        ran.recv().unwrap();
        let last = |rx: &Receiver<Vec<u8>>| {
            rx.try_iter()
                .filter(|f| answers::progress_of(f).is_none())
                .map(|f| answer_of(&f))
                .last()
                .expect("an answer")
        };
        let answers = (last(&joined), last(&worn));
        let run = Run {
            world,
            store,
            path: std::path::PathBuf::new(),
            started,
        };
        let out = (answers, run.worn(ada()), recorded_late(&run.store));
        run.stop();
        out
    };
    let ((joined, on_time), body, counted) = wear(BTreeMap::new());
    println!("#8614 the wear counted from its own tick: join {joined:?}, wear {on_time:?}");
    assert_eq!(joined.map(|e| e.len()), Ok(1), "the birth");
    assert_eq!(
        on_time,
        Err(answers::TIMED_OUT.to_owned()),
        "timed out before its check is read"
    );
    assert_eq!(body, None, "unworn");
    assert!(counted.is_empty(), "no Late input");
    let ((_, late_wear), body, counted) = wear(BTreeMap::from([(WEAR_AT as u64, due)]));
    println!("#8614 the wear counted from the newest tick due: {late_wear:?}");
    assert_eq!(late_wear.map(|e| e.len()), Ok(1), "worn");
    assert_eq!(body, Some(Value::Bytes(hash(SMALL).to_vec())));
    assert_eq!(
        counted,
        BTreeMap::from([(WEAR_AT as u64, due)]),
        "the same Late input recorded at the wear's tick"
    );
}

/// The recorder's `Late` inputs in `store`'s log, by tick (#8614).
fn recorded_late(store: &Mem) -> BTreeMap<u64, u64> {
    let log = store.0.lock().unwrap().bytes.clone();
    let records = recover(&log).unwrap().records;
    let mut out = BTreeMap::new();
    for (tick, inputs) in sim::recorder::inputs(&records).unwrap() {
        for i in inputs {
            if let sim::recorder::Input::Late { due } = i {
                out.insert(tick, due);
            }
        }
    }
    out
}
