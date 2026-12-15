//! #8300: a leaf never swings through a body. Content's own door (`content/kinds/doors/door.json`), and a thing that
//! is not a door, a garden gate (`content/kinds/containers/garden_gate.json`), on the test world's open ground: each
//! one's leaf turns about its hinge onto its front as it opens, and its points ride on the leaf. A Soul that asks to
//! open it from where the leaf would sweep walks clear of the swing first, then opens it; a second Soul standing in the
//! swing has the open refused `in-the-swing`, naming it, and the thing stays shut; a Soul clear of the swing opens it
//! where it stands. Closing goes to the open leaf where it stands, and from clear of its swing.
use super::*;
use replica::effects::TransferRec;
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
    part_of(header, vec![creating(t, next)])
}

/// The part of `effects`, under `header`.
fn part_of(header: &Header, effects: Vec<Effect>) -> Part {
    Part::read(
        &encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (
                2,
                Value::Array(effects.iter().map(Effect::to_value).collect()),
            ),
        ])))
        .unwrap(),
    )
    .unwrap()
}

/// The world's effect, number `sequence`, of the one change `change` at node `node`.
fn world_effect(sequence: u64, node: Id, change: Change) -> Effect {
    Effect {
        envelope: Envelope {
            sequence,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node,
        },
        body: Body::Changes(vec![ChangeRec {
            change,
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    }
}

/// The effect, number `next`, that places the thing.
fn creating(t: Hinged, next: u64) -> Effect {
    Effect {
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
    }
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
    door_world_with(t, tag, (first, second), lockstep, |_| {})
}

/// [`door_world_as`], the thing's entry as `more` makes it.
fn door_world_with(
    t: Hinged,
    tag: &str,
    (first, second): (Vec3, Vec3),
    lockstep: bool,
    more: fn(&mut Json),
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
    let mut thing = entry(t);
    more(&mut thing);
    loaded.push((t.kind.into(), thing));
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
    let run_to = |tick| {
        let (done, ran) = std::sync::mpsc::channel();
        world
            .events
            .send(answers::Event::RunTo { tick, done })
            .unwrap();
        ran.recv().unwrap();
    };
    // The open's move began with the walker clear: its record is written, the walker still where it started.
    run_to(WALK_IN_AT - 1);
    assert!(!run.touches().is_empty(), "the open's move began");
    assert!(
        !in_swing(t, run.at(w2()), true),
        "with the walker clear of the swing: the refusal is the check as the effects land"
    );
    run_to(200);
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

/// The thing's entry with a form that opens it by a timer (#8354): `prop` sets a 1 s timer whose world form `blow_open`,
/// with no steps, opens it.
fn with_a_timer(e: &mut Json) {
    let Json::Obj(top) = e else { unreachable!() };
    let Some((_, Json::Obj(forms))) = top.iter_mut().find(|(k, _)| k == "forms") else {
        unreachable!()
    };
    let more = parse(
        r#"{ "prop": { "who": "anyone", "starts": "act", "steps": [],
               "effects": [{ "change": "timer", "form": "blow_open", "after_us": 1000000, "event": "will_open" }] },
             "blow_open": { "who": "world", "starts": "timer", "steps": [],
               "needs": [{ "need": "state", "field": "open", "is": false }],
               "effects": [{ "change": "set", "field": "open", "to": true, "event": "opened" }] } }"#,
    )
    .unwrap();
    let Json::Obj(more) = more else {
        unreachable!()
    };
    forms.extend(more);
}

/// #8354: a timer's world form that would open the thing while a Soul stands in its swing leaves it shut; with nobody
/// in the swing, the same timer opens it.
fn a_timer_never_swings_it_through_a_soul(t: Hinged) {
    for (second, opens) in [(off_hinge(600, 400), false), (at2(), true)] {
        assert_eq!(in_swing(t, second, true), !opens);
        let (run, _) = door_world_with(
            t,
            if opens { "timer-clear" } else { "timer" },
            (off_hinge(900, -700), second),
            true,
            with_a_timer,
        );
        let world = run.world.as_ref().unwrap();
        let (prop, _rx) = std::sync::mpsc::channel();
        let bytes = intent_bytes(w1(), 1, "eden:prop", Some(door()), BTreeMap::new());
        world
            .events
            .send(answers::Event::ArrivalAt {
                tick: 1,
                bytes,
                reply: prop,
            })
            .unwrap();
        let (done, ran) = std::sync::mpsc::channel();
        world
            .events
            .send(answers::Event::RunTo { tick: 60, done })
            .unwrap();
        ran.recv().unwrap();
        println!(
            "#8354 {} timer, second Soul at {second:?}: open {}",
            t.kind,
            run.open()
        );
        assert_eq!(run.open(), opens, "opened only with nobody in the swing");
    }
}

/// #8354: a walk sent, while the page still draws the leaf turning (its looks' `over_us` after the open lands), to end
/// in its swing is refused `in-the-swing`, saying when to walk there again; once the drawn turn is over, the same walk
/// goes.
fn a_walk_into_the_drawn_turn_is_refused(t: Hinged) {
    let edge = (0..2_000)
        .rev()
        .step_by(10)
        .find(|k| in_swing(t, off_hinge(*k, *k), true))
        .unwrap();
    let into = off_hinge(edge - 300, edge - 300);
    let (run, _) = door_world_as(t, "drawn", off_hinge(900, -700), at2(), true);
    let world = run.world.as_ref().unwrap();
    let send = |tick, sequence, soul, verb: &str, target, parameters| {
        let (reply, rx) = std::sync::mpsc::channel();
        let bytes = intent_bytes(soul, sequence, verb, target, parameters);
        world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
        rx
    };
    let run_to = |tick| {
        let (done, ran) = std::sync::mpsc::channel();
        world
            .events
            .send(answers::Event::RunTo { tick, done })
            .unwrap();
        ran.recv().unwrap();
    };
    let ended = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        rx.try_iter()
            .find(|f| answers::progress_of(f).is_none())
            .map(|f| answer_in(&f).1)
    };
    let open = send(1, 1, w1(), "eden:open", Some(door()), BTreeMap::new());
    // Tick by tick until the open lands: the thing's field set, which the page then draws turning.
    let mut tick = 1;
    while !run.open() {
        tick += 1;
        assert!(tick < 100, "the open lands");
        run_to(tick);
    }
    // The next tick: the leaf is still drawn turning for most of its 0.9 s.
    let walk = send(tick + 1, 1, w2(), "test:walk", Some(ground()), point(into));
    run_to(tick + 25);
    let early = ended(&walk);
    println!("#8354 {} walk into the drawn turn: {early:?}", t.kind);
    let Some(Err(name)) = early else {
        panic!("refused: {early:?}")
    };
    assert_eq!(name, "in-the-swing");
    // 1.5 s later the drawing is over: the same walk goes.
    let again = send(tick + 30, 2, w2(), "test:walk", Some(ground()), point(into));
    run_to(tick + 120);
    let later = ended(&again);
    assert!(
        matches!(ended(&open), Some(Ok(_))),
        "the open was answered done"
    );
    println!(
        "#8354 {} the same walk after the drawn turn: {later:?}",
        t.kind
    );
    assert!(matches!(later, Some(Ok(_))), "it goes: {later:?}");
}

/// #8354: a thing made in the same tick as another is removed is still known, and its leaf drawn turning once it opens.
/// Found by counting the tree's nodes each tick, it was missed: the count stayed the same.
fn made_as_another_goes_is_drawn_turning(t: Hinged) {
    let old = world();
    let header = header_with_door(t, old.header().stored());
    let mut r = Replica::restored(header.clone(), old.tree().frozen(), old.version());
    let kinds = Json::Obj(vec![(t.kind.into(), entry(t))]);
    let mut turning = worldd::swing::Turning::default();
    turning.start(&kinds, r.tree());
    let next = r.version();
    let tick = vec![
        world_effect(next, vessel(), Change::Remove { node: vessel() }),
        creating(t, next + 1),
    ];
    let count = r.tree().counts().0;
    r.apply(&part_of(&header, tick.clone())).unwrap();
    assert_eq!(r.tree().counts().0, count, "as many nodes as before");
    turning.committed(&kinds, r.tree(), &tick, 50_000);
    let open = vec![world_effect(
        r.version(),
        door(),
        Change::Set {
            node: door(),
            field: t.open,
            to: Value::Uint(1),
            by: None,
        },
    )];
    r.apply(&part_of(&header, open.clone())).unwrap();
    turning.committed(&kinds, r.tree(), &open, 100_000);
    let inside = off_hinge(600, 400);
    assert!(in_swing(t, inside, true));
    let held = worldd::swing::holding(&turning.drawn, r.tree(), ground(), inside, 150_000);
    println!(
        "#8354 {} made as another went, then opened: {held:?}",
        t.kind
    );
    assert_eq!(held.map(|(id, _)| id), Some(door()), "its turn is drawn");
    assert!(
        worldd::swing::holding(&turning.drawn, r.tree(), ground(), inside, 2_000_000).is_none(),
        "and over once its looks have turned it"
    );
}

/// #8354: a thing with moving parts that arrives from another zone (its create carried by the arrive) is known, and its
/// leaf drawn turning once it opens, as one made here is.
fn arrived_from_another_zone_is_drawn_turning(t: Hinged) {
    let old = world();
    let header = header_with_door(t, old.header().stored());
    let mut r = Replica::restored(header.clone(), old.tree().frozen(), old.version());
    let kinds = Json::Obj(vec![(t.kind.into(), entry(t))]);
    let mut turning = worldd::swing::Turning::default();
    turning.start(&kinds, r.tree());
    // The tree as the arrive leaves it: the thing created. Turning reads the arrive's record, which carries the create.
    let made = creating(t, r.version());
    r.apply(&part_of(&header, vec![made.clone()])).unwrap();
    let Body::Changes(carried) = made.body.clone() else {
        unreachable!()
    };
    let arrive = Effect {
        body: Body::Transfer(TransferRec::Arrive {
            transfer: Id::new(LINEAGE, 9_201).unwrap(),
            carried,
        }),
        ..made
    };
    turning.committed(&kinds, r.tree(), &[arrive], 50_000);
    let open = vec![world_effect(
        r.version(),
        door(),
        Change::Set {
            node: door(),
            field: t.open,
            to: Value::Uint(1),
            by: None,
        },
    )];
    r.apply(&part_of(&header, open.clone())).unwrap();
    turning.committed(&kinds, r.tree(), &open, 100_000);
    let held = worldd::swing::holding(
        &turning.drawn,
        r.tree(),
        ground(),
        off_hinge(600, 400),
        150_000,
    );
    println!(
        "#8354 {} arrived from another zone, then opened: {held:?}",
        t.kind
    );
    assert_eq!(held.map(|(id, _)| id), Some(door()), "its turn is drawn");
}

#[test]
fn i8354_door_arrived_from_another_zone_is_drawn_turning() {
    arrived_from_another_zone_is_drawn_turning(DOOR);
}

#[test]
fn i8354_door_made_as_another_goes_is_drawn_turning() {
    made_as_another_goes_is_drawn_turning(DOOR);
}

#[test]
fn i8354_door_a_timer_never_swings_it_through_a_soul() {
    a_timer_never_swings_it_through_a_soul(DOOR);
}

#[test]
fn i8354_garden_gate_a_timer_never_swings_it_through_a_soul() {
    a_timer_never_swings_it_through_a_soul(GATE);
}

#[test]
fn i8354_door_a_walk_into_the_drawn_turn_is_refused_until_it_has_turned() {
    a_walk_into_the_drawn_turn_is_refused(DOOR);
}

#[test]
fn i8354_garden_gate_a_walk_into_the_drawn_turn_is_refused_until_it_has_turned() {
    a_walk_into_the_drawn_turn_is_refused(GATE);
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
