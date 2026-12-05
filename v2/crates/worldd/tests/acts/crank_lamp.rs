//! The crank lamp's `crank` lands on a served world: content's own entry (`content/kinds/lights/crank_lamp.json`), its
//! move `turn` at the crank, its 4 s pause, then its charge up by 2. Before, its step named the move `crank`, which the
//! world's library does not have, and every crank was refused `move-unknown`, so the lamp could never be lit.
use super::*;
use std::sync::Arc;

const LAMP: &str = "eden:crank_lamp";
/// The lamp entry's `charge` field.
const CHARGE: u64 = 28;
fn lamp() -> Id {
    id(20)
}
fn pinned() -> String {
    full(LAMP, 8)
}
fn entry() -> Json {
    parse(include_str!(
        "../../../../../content/kinds/lights/crank_lamp.json"
    ))
    .unwrap()
}
/// Where the lamp stands: 0.7 m north of the first walker, on the ground.
fn lamp_at() -> Vec3 {
    Vec3::new(at1().x, 0, at1().z - 700_000)
}

struct LampRun {
    world: Option<answers::World>,
    store: Mem,
    initial: Replica,
    path: std::path::PathBuf,
}
impl LampRun {
    fn charge(&self) -> Option<Value> {
        let mut r = self.initial.frozen();
        for bytes in recover(&self.store.0.lock().unwrap().bytes)
            .unwrap()
            .records
        {
            if !sim::recorder::is_input(&bytes) {
                r.apply(&Part::read(&bytes).unwrap()).unwrap();
            }
        }
        let t = r.tree();
        t.node(t.handle(lamp()).unwrap())
            .unwrap()
            .fields()
            .get(&CHARGE)
            .cloned()
    }
}
impl Drop for LampRun {
    fn drop(&mut self) {
        if let Some(w) = self.world.take() {
            w.stop();
        }
        let _ = std::fs::remove_file(&self.path);
    }
}

/// The header with the lamp's kind pinned.
fn header_with_lamp(stored: &[u8]) -> Header {
    let Value::Map(mut fields) = decode(stored).unwrap().value else {
        unreachable!()
    };
    let Some(Value::Array(kinds)) = fields.get_mut(&6) else {
        unreachable!()
    };
    kinds.push(Value::Text(name(&pinned())));
    Header::read(&encode(&Value::Map(fields)).unwrap()).unwrap()
}

/// The part that places the lamp, its effects numbered from `next`.
fn placing(header: &Header, next: u64) -> Part {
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
                node: lamp(),
                kind: name(&pinned()),
                pose: Pose {
                    frame: Frame {
                        node: ground(),
                        slot: None,
                    },
                    position: lamp_at(),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground(),
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::from([(CHARGE, Value::Uint(0))]),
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

/// The town's bodies, with the lamp on its ground.
fn lamp_bodies() -> Result<Bodies, replica::effects::Refusal> {
    let (mut base, ground) = town();
    let header = header_with_lamp(base.doors.header.stored());
    let part = placing(&header, base.tree.next());
    base.tree.apply(&header, &part)?;
    base.doors.header = header;
    base.doors.next = base.tree.next();
    let town = Town::new(base.tree, ground, base.doors).expect("the town with the lamp");
    let planner = town.copy().expect("independent planner town");
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let p1 = town.surfaces[&ground].place(w1(), frame, at1(), Quat::IDENTITY)?;
    let p2 = town.surfaces[&ground].place(w2(), frame, at2(), Quat::IDENTITY)?;
    let mut bodies = Bodies::with_planner(town, planner, 50_000)?;
    bodies.add_body(humanoid(), p1)?;
    bodies.add_body(humanoid(), p2)?;
    Ok(bodies)
}

fn lamp_world() -> (LampRun, Client) {
    let old = world();
    let header = header_with_lamp(old.header().stored());
    let mut initial = Replica::restored(header.clone(), old.tree().frozen(), old.version());
    initial.apply(&placing(&header, initial.version())).unwrap();
    let mut rules = tree_rules();
    rules.kinds.insert(
        pinned(),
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
    cfg.bodies = Some(Box::new(|_| lamp_bodies()));
    cfg.engine = Some((rules, Vec::new()));
    cfg.text = Some(Arc::new(worldd::words::in_memory(LINEAGE).unwrap()));
    let mut kinds = entries();
    let Json::Obj(loaded) = &mut kinds else {
        unreachable!()
    };
    loaded.push((LAMP.into(), entry()));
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
    let path = std::path::PathBuf::from(format!(
        "../../../.local/crank-lamp/{}.sock",
        std::process::id()
    ));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    assert!(!path.exists());
    let listener = UnixListener::bind(&path).unwrap();
    let door = world.door();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let door = door.clone();
            std::thread::spawn(move || answers::serve(door, stream));
        }
    });
    let socket = UnixStream::connect(&path).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    (
        LampRun {
            world: Some(world),
            store,
            initial,
            path,
        },
        Client(socket, w1(), 0, Vec::new(), Vec::new()),
    )
}

#[test]
fn a_crank_on_the_crank_lamp_lands_and_its_charge_rises_by_two() {
    let (run, mut a) = lamp_world();
    assert_eq!(run.charge(), Some(Value::Uint(0)), "an empty lamp");
    let cranked = a.act("eden:crank", Some(lamp()), BTreeMap::new());
    println!("crank: {cranked:?}, charge {:?}", run.charge());
    assert!(!cranked.expect("the crank lands").is_empty(), "one receipt");
    assert_eq!(run.charge(), Some(Value::Uint(2)), "two charges stored");
}
