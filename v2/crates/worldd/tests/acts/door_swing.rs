//! #8300: a leaf never swings through a body. Content's own door (`content/kinds/doors/door.json`), and a thing that
//! is not a door, a garden gate (`content/kinds/containers/garden_gate.json`), on the test world's open ground: each
//! one's leaf turns about its hinge onto its front as it opens, and its points ride on the leaf. A Soul that asks to
//! open it from where the leaf would sweep walks clear of the swing first, then opens it; a second Soul standing in the
//! swing has the open refused `in-the-swing`, naming it, and the thing stays shut; a Soul clear of the swing opens it
//! where it stands. Closing goes to the open leaf where it stands, and from clear of its swing.
use super::*;
use replica::kinds::parts;
use std::sync::Arc;

/// A thing whose leaf turns about a hinge as its `open` field changes: its kind, its entry, that field's number and
/// how far its hinge stands west of its middle, µm.
#[derive(Clone, Copy)]
struct Hinged {
    kind: &'static str,
    entry: &'static str,
    open: u64,
    hinge: i64,
}
const DOOR: Hinged = Hinged {
    kind: "eden:door",
    entry: include_str!("../../../../../content/kinds/doors/door.json"),
    open: 6,
    hinge: 500_000,
};
/// The rule on a thing that is not a door: a garden gate's leaf.
const GATE: Hinged = Hinged {
    kind: "eden:garden_gate",
    entry: include_str!("../../../../../content/kinds/containers/garden_gate.json"),
    open: 28,
    hinge: 560_000,
};
fn door() -> Id {
    id(20)
}
fn pinned(t: Hinged) -> String {
    full(t.kind, 9)
}
fn entry(t: Hinged) -> Json {
    parse(t.entry).unwrap()
}
/// The hinge on the ground: 0.9 m west of the first walker and 0.6 m south, so the first walker stands where the
/// leaf sweeps as it opens (the opener of #8300, 0.89 m along the wall from the hinge and 0.58 m before it).
fn hinge() -> Vec3 {
    Vec3::new(at1().x - 900_000, 0, at1().z - 600_000)
}
/// Where the thing stands: east of its hinge.
fn door_at(t: Hinged) -> Vec3 {
    Vec3::new(hinge().x + t.hinge, 0, hinge().z)
}
/// A place `x` mm along the wall from the hinge and `z` mm before it (behind it when negative).
fn off_hinge(x: i64, z: i64) -> Vec3 {
    Vec3::new(hinge().x + x * 1000, 0, hinge().z + z * 1000)
}

struct DoorRun {
    thing: Hinged,
    world: Option<answers::World>,
    store: Mem,
    initial: Replica,
    path: std::path::PathBuf,
}
impl DoorRun {
    fn now(&self) -> Replica {
        let mut r = self.initial.frozen();
        for bytes in recover(&self.store.0.lock().unwrap().bytes)
            .unwrap()
            .records
        {
            if !sim::recorder::is_input(&bytes) {
                r.apply(&Part::read(&bytes).unwrap()).unwrap();
            }
        }
        r
    }
    fn open(&self) -> bool {
        let r = self.now();
        let t = r.tree();
        let n = t.node(t.handle(door()).unwrap()).unwrap();
        n.fields().get(&self.thing.open) == Some(&Value::Uint(1))
    }
    fn at(&self, who: Id) -> Vec3 {
        at(&self.now(), who)
    }
    /// Each move record's contact point and touch (its field 12: where on the thing, as it begins and as it ends).
    fn touches(&self) -> Vec<(String, [i64; 3], [i64; 3])> {
        let int = |v: &Value| match v {
            Value::Uint(n) => i64::try_from(*n).unwrap(),
            Value::Nint(n) => -1 - i64::try_from(*n).unwrap(),
            other => panic!("an integer: {other:?}"),
        };
        let xyz = |v: Option<&Value>| match v {
            Some(Value::Array(a)) => [int(&a[0]), int(&a[1]), int(&a[2])],
            other => panic!("a point: {other:?}"),
        };
        recover(&self.store.0.lock().unwrap().bytes)
            .unwrap()
            .records
            .iter()
            .filter(|rec| !sim::recorder::is_input(rec))
            .flat_map(|rec| Part::read(rec).unwrap().effects)
            .flat_map(|e| e.events.unwrap_or_default())
            .filter(|ev| ev.name.as_str() == "souls:form-move")
            .filter_map(|ev| {
                match ev.fields.get(&3).map(|r| match r {
                    Value::Bytes(b) => decode(b).unwrap().value,
                    other => other.clone(),
                }) {
                    Some(Value::Map(m)) => {
                        let Some(Value::Map(t)) = m.get(&12) else {
                            return None;
                        };
                        let contact = match m.get(&6) {
                            Some(Value::Text(n)) => n.as_str().to_owned(),
                            Some(Value::Bytes(b)) => String::from_utf8(b.clone()).unwrap(),
                            other => panic!("a contact: {other:?}"),
                        };
                        Some((contact, xyz(t.get(&2)), xyz(t.get(&3))))
                    }
                    _ => None,
                }
            })
            .collect()
    }
}
impl Drop for DoorRun {
    fn drop(&mut self) {
        if let Some(w) = self.world.take() {
            w.stop();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Where the thing's point `point` is, in its frame, µm, with its leaf `open` or shut.
fn point_at(t: Hinged, point: &str, open: bool) -> [i64; 3] {
    let e = entry(t);
    let words = move |_: &str| Some(open.to_string());
    // A leaf at rest leaves its points where the entry writes them.
    let posed = parts::posed(&e, &words).unwrap_or_else(|| e.clone());
    let a = posed
        .get("points")
        .and_then(|p| p.get(point))
        .and_then(|p| p.get("at_mm"))
        .and_then(Json::arr)
        .unwrap();
    let mm = |v: &Json| match v {
        Json::Int(n) => i64::try_from(*n).unwrap() * 1000,
        other => panic!("mm: {other:?}"),
    };
    [mm(&a[0]), mm(&a[1]), mm(&a[2])]
}

/// Whether a standard body at `p` stands where the leaf sweeps between shut and open (`opening`), or back.
fn in_swing(t: Hinged, p: Vec3, opening: bool) -> bool {
    let e = entry(t);
    let words = |b: bool| move |_: &str| Some(b.to_string());
    let s = parts::sweeps(&e, &words(!opening), &words(opening));
    let q = [p.x - door_at(t).x, p.z - door_at(t).z];
    s.iter().any(|(_, s)| s.holds(q, 280_000))
}

fn header_with_door(t: Hinged, stored: &[u8]) -> Header {
    let Value::Map(mut fields) = decode(stored).unwrap().value else {
        unreachable!()
    };
    let Some(Value::Array(kinds)) = fields.get_mut(&6) else {
        unreachable!()
    };
    kinds.push(Value::Text(name(&pinned(t))));
    Header::read(&encode(&Value::Map(fields)).unwrap()).unwrap()
}

fn placing(t: Hinged, header: &Header, next: u64) -> Part {
    let effect = Effect {
        envelope: Envelope {
            sequence: next,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: ground(),
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Create {
                node: door(),
                kind: name(&pinned(t)),
                pose: Pose {
                    frame: Frame {
                        node: ground(),
                        slot: None,
                    },
                    position: door_at(t),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground(),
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
    };
    Part::read(
        &encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(vec![effect.to_value()])),
        ])))
        .unwrap(),
    )
    .unwrap()
}

/// The town's bodies with the thing on its ground: the first walker where `first` says, the second where `second`
/// says, staying by its own orders.
fn door_bodies(t: Hinged, first: Vec3, second: Vec3) -> Result<Bodies, replica::effects::Refusal> {
    let (mut base, ground) = town();
    let header = header_with_door(t, base.doors.header.stored());
    let part = placing(t, &header, base.tree.next());
    base.tree.apply(&header, &part)?;
    base.doors.header = header;
    base.doors.next = base.tree.next();
    let town = Town::new(base.tree, ground, base.doors).expect("the town with the thing");
    let planner = town.copy().expect("independent planner town");
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let p1 = town.surfaces[&ground].place(w1(), frame, first, Quat::IDENTITY)?;
    let p2 = town.surfaces[&ground].place(w2(), frame, second, Quat::IDENTITY)?;
    let mut bodies = Bodies::with_planner(town, planner, 50_000)?;
    bodies.add_body(humanoid(), p1)?;
    bodies.add_body(humanoid(), p2)?;
    bodies.runner.staying.insert(w2());
    Ok(bodies)
}

fn door_world(t: Hinged, tag: &str, first: Vec3, second: Vec3) -> (DoorRun, Client) {
    door_world_as(t, tag, first, second, false)
}

/// [`door_world`], in lockstep when `lockstep` says: its ticks run as a test sends them.
fn door_world_as(
    t: Hinged,
    tag: &str,
    first: Vec3,
    second: Vec3,
    lockstep: bool,
) -> (DoorRun, Client) {
    let old = world();
    let header = header_with_door(t, old.header().stored());
    let mut initial = Replica::restored(header.clone(), old.tree().frozen(), old.version());
    initial
        .apply(&placing(t, &header, initial.version()))
        .unwrap();
    let mut rules = tree_rules();
    rules.kinds.insert(
        pinned(t),
        Kind {
            owner: "thing".into(),
            children: BTreeSet::new(),
            slots: BTreeMap::new(),
            hands: None,
            fields: Default::default(),
        },
    );
    let store = Mem::default();
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = lockstep;
    cfg.bodies = Some(Box::new(move |_| door_bodies(t, first, second)));
    cfg.engine = Some((rules, Vec::new()));
    cfg.text = Some(Arc::new(worldd::words::in_memory(LINEAGE).unwrap()));
    let mut kinds = entries();
    let Json::Obj(loaded) = &mut kinds else {
        unreachable!()
    };
    loaded.push((t.kind.into(), entry(t)));
    let world = answers::start(
        initial.frozen(),
        Rules {
            kinds: kinds.into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .unwrap();
    let path =
        std::env::temp_dir().join(format!("door-{tag}-{}-{}.sock", t.open, std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let gate = world.door();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let gate = gate.clone();
            std::thread::spawn(move || answers::serve(gate, stream));
        }
    });
    let socket = UnixStream::connect(&path).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    (
        DoorRun {
            thing: t,
            world: Some(world),
            store,
            initial,
            path,
        },
        Client(socket, w1(), 0, Vec::new(), Vec::new()),
    )
}

/// A Soul in the swing walks clear of it, then opens; it closes from clear of the swing back.
fn walks_clear_then_opens_and_closes(t: Hinged) {
    let (run, mut a) = door_world(t, "in", at1(), at2());
    assert!(
        in_swing(t, run.at(w1()), true),
        "the first walker starts in the swing"
    );
    let opened = a.act("eden:open", Some(door()), BTreeMap::new());
    let after = run.at(w1());
    println!(
        "#8300 {} open from the swing: {opened:?} {:?}; body {:?} then {after:?}",
        t.kind,
        a.detail(),
        at1()
    );
    opened.expect("opened");
    assert!(run.open(), "it is open");
    assert!(
        !in_swing(t, after, true),
        "it opened from clear of the swing: {after:?}"
    );
    // The world says where the hand touches: on the leaf as it was shut, and on the leaf as it opened.
    let touches = run.touches();
    println!("#8300 {} touches: {touches:?}", t.kind);
    let (contact, at, to) = touches
        .first()
        .expect("the open's move record has its touch")
        .clone();
    let point = contact.rsplit(':').next().unwrap();
    assert_eq!(
        (at, to),
        (point_at(t, point, false), point_at(t, point, true)),
        "on the leaf, shut then open"
    );
    let closed = a.act("eden:close", Some(door()), BTreeMap::new());
    let shut = run.at(w1());
    println!(
        "#8300 {} close: {closed:?} {:?}; body then {shut:?}",
        t.kind,
        a.detail()
    );
    closed.expect("closed");
    assert!(!run.open(), "it is shut");
    assert!(
        !in_swing(t, shut, false),
        "it closed from clear of the swing: {shut:?}"
    );
}

/// A second Soul standing in the swing: the open is refused, naming it, and the thing stays shut.
fn second_in_the_swing_is_refused(t: Hinged) {
    let second = off_hinge(600, 400);
    let (run, mut a) = door_world(t, "second", off_hinge(900, -700), second);
    assert!(
        in_swing(t, second, true),
        "the second walker stands in the swing"
    );
    let opened = a.act("eden:open", Some(door()), BTreeMap::new());
    let detail = a.detail().unwrap_or_default();
    println!(
        "#8300 {} open with another in the swing: {opened:?} {detail}",
        t.kind
    );
    assert_eq!(opened, Err("in-the-swing".into()));
    assert!(
        detail.contains(&replica::world_model::show(w2())),
        "it names the Soul in the way: {detail}"
    );
    assert!(detail.contains("next:"), "and a step that works: {detail}");
    assert!(!run.open(), "it stays shut");
}

/// A Soul clear of the swing opens it where it stands.
fn clear_opens_where_it_stands(t: Hinged) {
    let first = off_hinge(900, -700);
    let (run, mut a) = door_world(t, "clear", first, at2());
    assert!(!in_swing(t, first, true));
    let opened = a.act("eden:open", Some(door()), BTreeMap::new());
    let after = run.at(w1());
    println!(
        "#8300 {} open from behind: {opened:?} {:?}; body {first:?} then {after:?}",
        t.kind,
        a.detail()
    );
    opened.expect("opened");
    assert!(run.open(), "it is open");
    assert!(
        !in_swing(t, after, true),
        "it stayed clear of the swing: {after:?}"
    );
}

/// A Soul that walks into the swing while the open's swing plays, after the move started with the swing clear: the
/// open is refused `in-the-swing` as its effects would land, naming it, and the thing stays shut; the walker stands
/// where it walked, the leaf never through it.
fn walked_in_while_it_swings_is_refused(t: Hinged) {
    // The second Soul 0.1 m out from where the leaf would hold it, before the door on the diagonal from the hinge; it
    // walks in 0.3 m.
    let edge = (0..2_000)
        .rev()
        .step_by(10)
        .find(|k| in_swing(t, off_hinge(*k, *k), true))
        .unwrap();
    let (first, second, into) = (
        off_hinge(900, -700),
        off_hinge(edge + 80, edge + 80),
        off_hinge(edge - 150, edge - 150),
    );
    assert!(!in_swing(t, first, true) && !in_swing(t, second, true));
    assert!(in_swing(t, into, true), "it walks into the swing");
    let (run, _) = door_world_as(t, "midway", first, second, true);
    let world = run.world.as_ref().unwrap();
    let (open, walk) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    let arrive = |tick, soul, verb: &str, target, parameters, reply| {
        let bytes = intent_bytes(soul, 1, verb, target, parameters);
        world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
    };
    arrive(1, w1(), "eden:open", Some(door()), BTreeMap::new(), open.0);
    // Once the open's move is under way: it started with the second Soul clear.
    arrive(
        WALK_IN_AT,
        w2(),
        "test:walk",
        Some(ground()),
        point(into),
        walk.0,
    );
    let (done, ran) = std::sync::mpsc::channel();
    world
        .events
        .send(answers::Event::RunTo { tick: 200, done })
        .unwrap();
    ran.recv().unwrap();
    let final_of = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        let ends: Vec<_> = rx
            .try_iter()
            .filter(|f| answers::progress_of(f).is_none())
            .collect();
        assert_eq!(ends.len(), 1, "one final answer");
        answer_in(&ends[0]).1
    };
    let (opened, walked) = (final_of(&open.1), final_of(&walk.1));
    let there = run.at(w2());
    let moves = run.touches();
    println!(
        "#8300 {} walked in mid-swing: open {opened:?}, walk {walked:?}, walker at {there:?}, moves {moves:?}",
        t.kind
    );
    walked.expect("the walk ends where it was sent");
    assert!(
        !moves.is_empty(),
        "the open's swing played before it landed"
    );
    assert_eq!(opened, Err("in-the-swing".into()));
    assert!(in_swing(t, there, true), "the walker stands in the swing");
    assert!(
        !run.open(),
        "it stays shut, the leaf not through the walker"
    );
}

/// The tick the second Soul's walk into the swing arrives at, 50 ms each: after the open's move starts, with the leaf
/// still to turn as its effects land (without the check as they land, the leaf turns through the walker for a walk
/// arriving at any tick from 1 to 5).
const WALK_IN_AT: i64 = 3;

#[test]
fn i8300_door_a_soul_walking_into_the_swing_while_it_plays_has_the_open_refused() {
    walked_in_while_it_swings_is_refused(DOOR);
}

#[test]
fn i8300_garden_gate_a_soul_walking_into_the_swing_while_it_plays_has_the_open_refused() {
    walked_in_while_it_swings_is_refused(GATE);
}

#[test]
fn i8300_door_a_soul_in_the_swing_walks_clear_of_it_then_opens_and_closes_from_clear_of_it() {
    walks_clear_then_opens_and_closes(DOOR);
}

#[test]
fn i8300_door_a_second_soul_in_the_swing_has_the_open_refused_naming_it() {
    second_in_the_swing_is_refused(DOOR);
}

#[test]
fn i8300_door_a_soul_clear_of_the_swing_opens_where_it_stands() {
    clear_opens_where_it_stands(DOOR);
}

#[test]
fn i8300_garden_gate_a_soul_in_the_swing_walks_clear_of_it_then_opens_and_closes_from_clear_of_it()
{
    walks_clear_then_opens_and_closes(GATE);
}

#[test]
fn i8300_garden_gate_a_second_soul_in_the_swing_has_the_open_refused_naming_it() {
    second_in_the_swing_is_refused(GATE);
}

#[test]
fn i8300_garden_gate_a_soul_clear_of_the_swing_opens_where_it_stands() {
    clear_opens_where_it_stands(GATE);
}
