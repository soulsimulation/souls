// Native Soul/socket helpers from edit_served.rs.
use replica::intents::Target;
use std::io::Write;
use std::os::unix::net::UnixStream;
use worldd::answers;
fn int(v: i64) -> Value {
    u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
}

fn socket_answer(s: &mut UnixStream) -> Got {
    let mut len = [0u8; 4];
    s.read_exact(&mut len).expect("an answer");
    let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
    s.read_exact(&mut frame).expect("an answer");
    read_answer(&decode(&frame).expect("a frame").value)
}

fn socket_end(s: &mut UnixStream) -> Got {
    loop {
        let got = socket_answer(s);
        if got.kind != 3 {
            return got;
        }
    }
}

fn connect_socket(socket: &Path) -> UnixStream {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        match UnixStream::connect(socket) {
            Ok(s) => return s,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("the socket: {e}"),
        }
    }
}

fn body_of(w: &Seeded, soul: Id) -> Id {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    t.links_at(soul)
        .iter()
        .filter(|e| t.ty(e).as_str() == "souls:body-of")
        .find_map(|e| Some(t.link(e.link)?.1[0]))
        .expect("a body")
}

/// The body's last logged pose. It reads every part of the log (`all_parts`), not `logged`, which drops a part with
/// no effects and so can miss a walk's last rows (#5620).
fn body_at(w: &Seeded, body: Id) -> Vec3 {
    let mut at = None;
    for p in all_parts(w) {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == body {
                    at = Some(pose.position);
                }
            }
        }
    }
    at.expect("a body row")
}

struct Hand {
    s: UnixStream,
    soul: Id,
    lineage: Scope,
    sequence: u64,
    /// The crew this Soul last acted in ([`crew_mark`]).
    crew: Option<Id>,
}

fn crew_mark(crew: &mut Option<Id>, verb: &str, target: Option<Id>, p: &mut BTreeMap<u64, Value>) {
    match (verb, target) {
        ("activity:leave", _) => *crew = None,
        (v, Some(t))
            if v.starts_with("carry:")
                || v.starts_with("part:")
                || matches!(v, "activity:accept" | "activity:join" | "activity:start") =>
        {
            *crew = Some(t)
        }
        (v, _) if v.ends_with(":walk") => {
            if let Some(c) = *crew {
                p.entry(4).or_insert(c.to_value());
            }
        }
        _ => {}
    }
}

impl Hand {
    fn new(socket: &Path, w: &Seeded, soul: Id) -> Hand {
        let s = connect_socket(socket);
        s.set_read_timeout(Some(Duration::from_secs(90))).unwrap();
        Hand {
            s,
            soul,
            lineage: w.root.scope(),
            sequence: 0,
            crew: None,
        }
    }

    fn send(&mut self, verb: &str, target: Id, parameters: BTreeMap<u64, Value>) {
        self.send_to(verb, Some(target), parameters);
    }

    fn send_to(&mut self, verb: &str, target: Option<Id>, mut parameters: BTreeMap<u64, Value>) {
        crew_mark(&mut self.crew, verb, target, &mut parameters);
        self.sequence += 1;
        let i = Intent {
            actor: Actor::Soul(self.soul),
            verb: Name::new(verb).unwrap(),
            target: target.map(Target::Node),
            parameters,
            sequence: self.sequence,
            basis: basis(self.lineage, 0),
            expiry: answers::now() + 120_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let bytes = encode(&i.to_value()).unwrap();
        self.s
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        self.s.write_all(&bytes).unwrap();
    }

    fn walk_to(&mut self, ground: Id, at: Vec3) {
        let p = BTreeMap::from([(1, Value::Array(vec![int(at.x), int(0), int(at.z)]))]);
        self.send("eden:walk", ground, p);
    }
}
