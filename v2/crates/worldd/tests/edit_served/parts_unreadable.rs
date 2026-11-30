//! #5583, condition 3: what a world does when its tree holds a thing whose boxes (field 12) can't be read. Nothing in
//! the engine is changed here. One bad row must not stop a world or leave somebody stuck.
use super::*;

/// Values of field 12 that `scene::solids_of` can't read (the first three), and two it reads as no boxes.
fn values() -> [(&'static str, Value); 5] {
    let row = |v: &[i64]| Value::Array(vec![Value::Array(v.iter().map(|n| int(*n)).collect())]);
    [
        ("a row of three numbers", row(&[0, 0, 25])),
        (
            "a number past the world",
            row(&[2_000_000_000, 0, 25, 25, 0, 0, 900]),
        ),
        (
            "a text in a row",
            Value::Array(vec![Value::Array(vec![Value::Bytes(vec![1])])]),
        ),
        ("no list", Value::Uint(5)),
        ("a list of numbers", Value::Array(vec![Value::Uint(5)])),
    ]
}

/// `worldd serve` on `w`, waited for until it listens, ends or 60 s pass: what serves it, when it listens, and what it
/// said.
fn try_start(w: &Seeded, socket: &Path, checkpoints: bool) -> (Option<Served>, Vec<String>) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_worldd"));
    c.args(["serve", "--dir"])
        .arg(&w.dir)
        .arg("--socket")
        .arg(socket)
        .args(["--machine", "test-machine"]);
    if checkpoints {
        c.args(["--checkpoint-every", "2048"]);
    }
    let mut child = c
        .env_remove("WORLDD_STORE")
        .env_remove("DIRECTORY_STORE_URL")
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("worldd serve starts");
    let (tx, lines) = channel();
    let out = child.stdout.take().expect("stdout");
    let err = child.stderr.take().expect("stderr");
    for pipe in [Box::new(out) as Box<dyn Read + Send>, Box::new(err)] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
    }
    drop(tx);
    let s = Served { child, lines };
    let (end, mut said) = (Instant::now() + Duration::from_secs(60), Vec::new());
    while let Ok(l) = s
        .lines
        .recv_timeout(end.saturating_duration_since(Instant::now()))
    {
        let listening = l.starts_with("listening ");
        said.push(l);
        if listening {
            return (Some(s), said);
        }
    }
    (None, said)
}

/// Soul 1 walks 3 m along x from `from`, then back: what each walk said. Whether both were done.
fn walks(w: &Seeded, socket: &Path, sequence: u64, what: &str) -> bool {
    let mut hand = Hand::new(socket, w, w.souls[0]);
    hand.sequence = sequence;
    let mut done = true;
    for x in [53, 50] {
        hand.walk_to(w.ground, v3(x * M, 0, -24 * M));
        let got = socket_end(&mut hand.s);
        println!(
            "  {what}: a walk to ({x}, -24) m: {} {} {}",
            got.kind, got.reason, got.detail
        );
        done &= got.kind == 1;
    }
    done
}

/// Shows: which unreadable boxes a creator's edit lets in, and whether the world then goes on and starts again.
/// Expected on main: not known.
#[test]
fn a_creators_unreadable_boxes_are_refused_or_leave_the_world_running_and_starting() {
    let mut wrong = Vec::new();
    for (k, (what, value)) in values().into_iter().enumerate() {
        for placed_so in [true, false] {
            let how = if placed_so { "placed with" } else { "set to" };
            let d = scratch(&format!("pue{k}{}", u8::from(placed_so)));
            let (facts, _) = yard_world(&d);
            std::fs::write(d.join("entries/crate.json"), CRATE).unwrap();
            let w = seed_entries(&d, &facts, 1, (50, -24), Some(&d.join("entries")));
            let (creator_id, actor) = creator(0xa3);
            static_creator(&w, creator_id);
            let socket = d.join("s");
            let (live, _) = start(&w, &socket, false);
            let (_, rules) = served_copy(&w);
            let mut s = connect_socket(&socket);
            s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
            let (mut sequence, mut planned) = (0, 0);
            let mut edit = |op: Op| loop {
                sequence += 1;
                let bytes = edit_batch_intent(&w, actor, sequence, planned, vec![op.clone()]);
                s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                    .unwrap();
                s.write_all(&bytes).unwrap();
                let got = socket_answer(&mut s);
                planned = planned.max(got.version);
                if got.reason != "edit.stale" {
                    return got;
                }
            };
            let mut op = on_ground(
                1,
                &w,
                full_kind(&rules, "yard:crate"),
                v3(54 * M, 0, -28 * M),
            );
            if placed_so && let Op::Place { fields, .. } = &mut op {
                fields.insert(12, value.clone());
            }
            let mut got = edit(op);
            if !placed_so {
                assert_eq!(got.kind, 1, "the crate placed: {got:?}");
                got = edit(Op::Set {
                    node: Ref::Node(got.names[&1]),
                    field: 12,
                    to: value.clone(),
                });
            }
            println!(
                "a crate {how} {what}: {} {} {}",
                got.kind, got.reason, got.detail
            );
            let let_in = got.kind == 1;
            let case = format!("a crate {how} {what}");
            if !walks(&w, &socket, 0, &case) {
                wrong.push(format!("{case}: the Soul can't walk in the running world"));
            }
            drop(live);
            if !let_in {
                continue;
            }
            let (again, said) = try_start(&w, &d.join("s1"), false);
            println!("  {case}: started again: {}; {said:#?}", again.is_some());
            if again.is_none() {
                wrong.push(format!(
                    "{case}: the world doesn't start again: {:?}",
                    said.last()
                ));
            } else if !walks(&w, &d.join("s1"), 1_000, &format!("{case}, started again")) {
                wrong.push(format!("{case}: the Soul can't walk after the start"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Shows: whether a world whose facts hold one unreadable row is seeded, starts and lets its Soul walk. Expected on
/// main, by reading: it doesn't start, as `Scene::of` gives one error for the whole ground.
#[test]
fn a_world_seeded_with_one_unreadable_box_starts_and_its_soul_walks() {
    let d = scratch("puseed");
    let (facts, _) = yard_world(&d);
    let mut f = json::parse(&facts).unwrap();
    let json::Value::Arr(things) = field(&mut f, "things") else {
        panic!("things")
    };
    let beam = (things.iter_mut())
        .find(|t| t.get("id").and_then(json::Value::str) == Some("yard-beam-4"))
        .expect("the loose beam");
    *field(beam, "solids") = json::parse("[[0, 0, 25]]").unwrap();
    let facts = f.to_json();
    let im = import_eden::load(&facts).expect("the import takes it");
    let ground = im.nodes["ground"];
    println!(
        "its scene: {:?}",
        sim::ground::scene::Scene::of(&im.tree, ground).map(|s| s.solids.len())
    );
    println!(
        "its carries' boxes: {:?}",
        sim::activity::carry::Fixed::of(&im.tree, ground).map(|f| f.quads.len())
    );
    let seeded = std::panic::catch_unwind(|| {
        seed_entries(&d, &facts, 1, (50, -24), Some(&d.join("entries")))
    });
    let Ok(w) = seeded else {
        panic!("the seed refuses it: a world can't begin with such a row (read its words above)");
    };
    let (live, said) = try_start(&w, &d.join("s"), false);
    println!("started: {}; {said:#?}", live.is_some());
    assert!(live.is_some(), "the world doesn't start: {:?}", said.last());
    assert!(
        walks(&w, &d.join("s"), 0, "seeded with it"),
        "its Soul walks"
    );
}
