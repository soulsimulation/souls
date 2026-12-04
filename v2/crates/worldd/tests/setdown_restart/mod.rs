//! #5911: durable acceptance identity, independently of physical carry recovery.
use super::*;
use crate::checkers::toggles;
use sim::log::{Mem, recover};
use std::path::PathBuf;

const LINEAGE: Scope = Scope([0xa6; 16]);
const PENDING: u64 = 7;
const CARRIED: u64 = 9;

struct Fixture {
    initial: Replica,
    request: Intent,
    id: Id,
    key: Vec<u8>,
    row: Value,
}

impl Fixture {
    fn new() -> Self {
        let built = toggles::World::build(1, 1, 0);
        let (body, target) = built.pairs[0];
        let request = Intent {
            actor: Actor::Soul(body),
            verb: name("carry:set-down"),
            target: Some(Target::Node(target)),
            parameters: BTreeMap::new(),
            sequence: 7,
            basis: Version {
                lineage: LINEAGE,
                zone: built.replica.header().zone,
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: 0,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let Value::Map(m) = request.to_value() else {
            unreachable!()
        };
        let actor = m[&1].clone();
        let key = encode(&actor).unwrap();
        let id = Id::new(LINEAGE, 90).unwrap();
        let row = Value::Array(vec![
            id.to_value(),
            Value::Bytes(key.clone()),
            actor,
            Value::Uint(request.sequence),
        ]);
        Self {
            initial: built.replica,
            request,
            id,
            key,
            row,
        }
    }

    fn part(&self, rest: &[(u64, Value)]) -> Vec<u8> {
        let mut m = BTreeMap::from([
            (1, Value::Bytes(self.initial.header().hash().to_bytes())),
            (2, Value::Array(Vec::new())),
            (TICK, Value::Uint(0)),
        ]);
        m.extend(rest.iter().cloned());
        encode(&Value::Map(m)).unwrap()
    }

    fn input(&self, id: Id) -> Vec<u8> {
        sim::recorder::record(
            0,
            &[Input::Intent {
                id,
                soul: body_of(&self.request).unwrap(),
                verb: self.request.verb.clone(),
                words: None,
            }],
        )
        .unwrap()
    }

    fn accepted(&self) -> Vec<u8> {
        self.part(&[(PENDING, Value::Array(vec![self.row.clone()]))])
    }

    fn cfg(&self) -> Config {
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.measures = false;
        cfg
    }

    fn open(&self, store: Mem, cfg: Config) -> R<World> {
        start(self.initial.frozen(), toggles::rules(), store, cfg)
    }

    fn retry(&self, world: &World) -> Vec<u8> {
        let (reply, rx) = channel();
        assert!(
            world
                .door()
                .arrive(encode(&self.request.to_value()).unwrap(), reply)
        );
        run(world, 10);
        loop {
            let frame = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            if !is_progress(&frame) {
                return frame;
            }
        }
    }

    fn terminal(&self, frame: &[u8]) -> Vec<u8> {
        self.part(&[(
            ANSWERED,
            Value::Array(vec![Value::Map(BTreeMap::from([
                (1, Value::Bytes(self.key.clone())),
                (2, Value::Uint(self.request.sequence)),
                (3, self.id.to_value()),
                (4, Value::Bytes(frame.to_vec())),
            ]))]),
        )])
    }
}

fn store(records: &[Vec<u8>]) -> Mem {
    let mem = Mem::default();
    let (mut log, _) = Log::open(mem.clone(), 1).unwrap();
    for record in records {
        log.append(record.clone()).unwrap();
    }
    log.wait_durable(records.len() as u64).unwrap();
    log.close()
}

fn run(world: &World, tick: i64) {
    let (done, ran) = channel();
    world.events.send(Event::RunTo { tick, done }).unwrap();
    ran.recv_timeout(Duration::from_secs(5)).unwrap();
}

fn reason(frame: &[u8]) -> String {
    let Value::Map(m) = decode(frame).unwrap().value else {
        panic!("frame")
    };
    let Some(Value::Map(answer)) = m.get(&2) else {
        panic!("answer")
    };
    assert_eq!(
        answer.get(&3),
        Some(&Value::Uint(2)),
        "truthful interrupted outcome is not success"
    );
    let Some(Value::Text(reason)) = answer.get(&4) else {
        panic!("reason")
    };
    reason.as_str().to_owned()
}

fn pending_checkpoint(f: &Fixture, dir: &std::path::Path) {
    let c = Carry::of(&Sequences::default(), 91, Placed::new(), 0, &[], &[]);
    let Value::Map(mut seed) = decode(&c.to_bytes()).unwrap().value else {
        unreachable!()
    };
    seed.insert(CARRIED, Value::Array(vec![f.row.clone()]));
    let mut checkpoints = Checkpoints::open(dir, 1, Blobs::default()).unwrap();
    let mut tree = f.initial.tree().frozen();
    checkpoints
        .take(
            &mut tree,
            Version {
                lineage: LINEAGE,
                zone: f.initial.header().zone,
                epoch: 1,
                sequence: f.initial.version(),
            },
            2,
            &encode(&Value::Map(seed)).unwrap(),
        )
        .unwrap();
    checkpoints.wait().unwrap();
}

fn scratch() -> PathBuf {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../.local/5911/replay")
        .join(format!(
            "{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn accepted_expired_setdown_is_interrupted_once_even_after_a_second_early_reopen() {
    let f = Fixture::new();
    let mem = store(&[f.input(f.id), f.accepted()]);
    for _ in 0..2 {
        f.open(mem.clone(), f.cfg()).unwrap().stop();
    }
    let world = f.open(mem.clone(), f.cfg()).unwrap();
    let frame = f.retry(&world);
    assert_eq!(reason(&frame), "act.interrupted");
    assert_eq!(f.retry(&world), frame);
    world.stop();
    let world = f.open(mem.clone(), f.cfg()).unwrap();
    assert_eq!(f.retry(&world), frame);
    world.stop();
    let rows = recover(&mem.0.lock().unwrap().bytes)
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| Part::read(&r).unwrap())
        .flat_map(|p| match p.rest.get(&ANSWERED) {
            Some(Value::Array(rows)) => rows.clone(),
            _ => Vec::new(),
        })
        .filter(|r| matches!(r, Value::Map(m) if m.get(&3)==Some(&f.id.to_value())))
        .count();
    assert_eq!(rows, 1);
}

#[test]
fn pending_checkpoint_and_suffix_terminal_retain_the_exact_answer() {
    for ended in [false, true] {
        let f = Fixture::new();
        let expected = encode(&Value::Map(BTreeMap::from([
            (1, f.request.basis.clone()),
            (
                2,
                Answer::Refused {
                    actor: f.request.actor,
                    sequence: f.request.sequence,
                    reason: name("test:already-ended"),
                    now: f.request.basis.clone(),
                    changed: Vec::new(),
                    op: None,
                    detail: None,
                }
                .to_value(),
            ),
        ])))
        .unwrap();
        let mut records = vec![f.input(f.id), f.accepted()];
        if ended {
            records.push(f.terminal(&expected));
        }
        let mem = store(&records);
        let dir = scratch();
        pending_checkpoint(&f, &dir);
        let mut cfg = f.cfg();
        cfg.checkpoints = Some((dir.clone(), u64::MAX));
        let world = f.open(mem, cfg).unwrap();
        assert_eq!(world.restart.checkpoint, Some(2));
        let frame = f.retry(&world);
        if ended {
            assert_eq!(frame, expected);
        } else {
            assert_eq!(reason(&frame), "act.interrupted");
        }
        world.stop();
    }
}

#[test]
fn input_only_high_watermark_reserves_current_lineage_without_using_foreign_ids() {
    let mut f = Fixture::new();
    f.request.verb = name("r2:switch_on");
    f.request.expiry = i64::MAX;
    let foreign = Id::new(Scope([0xbf; 16]), 900).unwrap();
    let mem = store(&[f.input(f.id), f.input(foreign)]);
    let world = f.open(mem, f.cfg()).unwrap();
    let frame = f.retry(&world);
    let Value::Map(m) = decode(&frame).unwrap().value else {
        unreachable!()
    };
    let Some(Value::Map(answer)) = m.get(&2) else {
        unreachable!()
    };
    assert_eq!(
        answer.get(&3),
        Some(&Value::Uint(1)),
        "ordinary control succeeds"
    );
    assert_eq!(
        answer.get(&4),
        Some(&Id::new(LINEAGE, 91).unwrap().to_value())
    );
    world.stop();
}

#[test]
fn malformed_and_conflicting_pending_identity_is_visible() {
    let f = Fixture::new();
    let Value::Array(row) = &f.row else {
        unreachable!()
    };
    let mut bad_key = row.clone();
    bad_key[1] = Value::Bytes(vec![0]);
    let mut duplicate_key = row.clone();
    duplicate_key[0] = Id::new(LINEAGE, 91).unwrap().to_value();
    for rows in [
        vec![Value::Uint(1)],
        vec![Value::Array(bad_key)],
        vec![f.row.clone(), f.row.clone()],
        vec![f.row.clone(), Value::Array(duplicate_key)],
    ] {
        let mem = store(&[f.part(&[(PENDING, Value::Array(rows))])]);
        match f.open(mem, f.cfg()) {
            Err(e) => assert_eq!(e.name, "setdown-answer"),
            Ok(world) => {
                world.stop();
                panic!("malformed or conflicting acceptance identity must refuse startup");
            }
        }
    }
}
