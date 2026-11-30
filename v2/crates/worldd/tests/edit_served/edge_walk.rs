//! #5650: in a served world, a Soul between the sides of a loose stair flight that lies across a ground square's edge
//! walks to a goal on the flight's other side, where #5647's was refused. Its own walk takes it there, also when the
//! world is stopped part way, started again, and the walk is sent again.
//!
//! Where a body is comes from the running world (a whole sync, [`live`]) and every row of its log, at rest: never from
//! `logged` or `body_at`, which leave out records with no effects (#5620). Every world move is read from the log's
//! entries.

use super::*;
use replica::effects::{Effect, Event, read_id};
use replica::pose::{HandOff, Pose};

/// "Out" is at least this far from where the walk began, µm, and a walk has reached its goal within [`REACHED`], µm.
/// A walk's end says how far short it stopped (its field 7) in mm, at most [`SHORT`].
const OUT: i64 = 900_000;
const REACHED: i64 = 300_000;
const SHORT: u64 = 300;
/// Where the flight lies (x and z mm, its turn), #5647's, and the goal its Soul was refused.
const FLIGHT: [i64; 4] = [287, 0, 5716, 69_095];

fn goal() -> Vec3 {
    v3(-2_200_000, 0, 2_500_000)
}

/// The flight's middle.
fn middle() -> Vec3 {
    v3(FLIGHT[0] * 1000, 0, FLIGHT[2] * 1000)
}

fn apart(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// `body` as the running world has it, by a whole sync over its socket: its last motion sample, else its node's own
/// place, and whether it moves.
fn live(w: &Seeded, body: Id) -> Option<(Pose, bool)> {
    use replica::sync::{self, Copy, wire};
    let mut s = connect_socket(&w.dir.parent().unwrap().join("s"));
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let mut ask = |m: BTreeMap<u64, Value>| -> BTreeMap<u64, Value> {
        let bytes = encode(&Value::Map(m)).unwrap();
        s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        s.write_all(&bytes).unwrap();
        loop {
            let mut len = [0u8; 4];
            s.read_exact(&mut len).unwrap();
            let mut out = vec![0u8; u32::from_be_bytes(len) as usize];
            s.read_exact(&mut out).unwrap();
            if let Value::Map(m) = decode(&out).unwrap().value
                && m.contains_key(&wire::ASK)
            {
                return m;
            }
        }
    };
    let a = ask(BTreeMap::from([
        (wire::ASK, Value::Uint(1)),
        (wire::IDS, Value::Array(vec![])),
    ]));
    let (ids, hashes) = sync::read_hashes(&a).expect("hashes");
    let mut copy = Copy::default();
    let mut d = copy.compare(&ids, hashes);
    loop {
        let asked = copy.ask(&mut d, wire::RECORDS_MOST);
        if asked.is_empty() {
            copy.finish(d).expect("the sync finishes");
            break;
        }
        let hs = asked.iter().cloned().map(Value::Bytes).collect();
        let a = ask(BTreeMap::from([
            (wire::ASK, Value::Uint(2)),
            (wire::RECORDS, Value::Array(hs)),
        ]));
        copy.take(&mut d, &asked, sync::read_records(&a).expect("records"))
            .expect("taken");
    }
    for h in copy.reach().expect("reached") {
        let record = copy.record(&h).and_then(|b| decode(b).ok());
        let Some(Value::Map(m)) = record.map(|d| d.value) else {
            continue;
        };
        if m.get(&1).and_then(|v| read_id(v).ok()) != Some(body) {
            continue;
        }
        let sample = m.get(&8).and_then(|v| HandOff::from_value(v).ok());
        let place = m.get(&7).and_then(|v| Pose::from_value(v).ok());
        return sample
            .map(|h| (h.pose, h.linear != Vec3::ZERO))
            .or(place.map(|p| (p, false)));
    }
    None
}

/// Every entry of the world's log, and every row of `body` in it, in order, from every record but what Souls sent.
/// Entries whose numbers do not follow on, or a record that cannot be read, fail; a torn end (the world writing it) is
/// read again for 2 s.
fn read_log(w: &Seeded, body: Id) -> (Vec<Effect>, Vec<Pose>) {
    let t0 = Instant::now();
    let found = loop {
        let found = sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap()).expect("the log");
        if found.torn.is_none() {
            break found;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(2),
            "NO RESULT: a torn end"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    read_records(found.records, body)
}

/// [`read_log`] of a log's `records`.
fn read_records(records: Vec<Vec<u8>>, body: Id) -> (Vec<Effect>, Vec<Pose>) {
    let (mut entries, mut rows) = (Vec::<Effect>::new(), Vec::new());
    for r in records {
        if sim::recorder::is_input(&r) {
            continue;
        }
        let part = replica::effects::Part::read(&r).expect("a part");
        if let Some(Value::Array(all)) = part.rest.get(&answers::BODIES) {
            let mine = all.iter().filter_map(worldd::bodies::read_row);
            rows.extend(mine.filter(|(b, ..)| *b == body).map(|(_, pose, _)| pose));
        }
        entries.extend(part.effects);
    }
    let number = |e: &Effect| e.envelope.sequence;
    let gap = entries
        .windows(2)
        .find(|w| number(&w[1]) != number(&w[0]) + 1);
    assert!(gap.is_none(), "NO RESULT: the entries do not follow on");
    (entries, rows)
}

fn last_entry(entries: &[Effect]) -> u64 {
    entries.last().expect("an entry").envelope.sequence
}

/// `body` at rest: two live reads 0.6 s apart are the same, it moves in neither, and its last row says the same.
fn rest(w: &Seeded, body: Id) -> Pose {
    let (t0, mut last) = (Instant::now(), None);
    loop {
        let now = live(w, body);
        let row = read_log(w, body).1.last().copied();
        let still = now.and_then(|(p, moves)| (!moves).then_some(p));
        let same = still
            .zip(row)
            .is_some_and(|(p, r)| p.position == r.position && p.frame.node == r.frame.node);
        if same && last == still {
            return still.unwrap();
        }
        assert!(
            t0.elapsed() < Duration::from_secs(60),
            "NOT AT REST after 60 s: live {now:?}, last row {row:?}"
        );
        last = still.filter(|_| same);
        std::thread::sleep(Duration::from_millis(600));
    }
}

/// What the world did to a body after entry `after`, read from its entries: (its moves, what it only said). The body
/// moved is field 3 of a step aside and field 1 of the rest, and a move's entry is on it, else the read fails. No
/// other Soul has a body here, so every entry counts.
fn world_did(entries: &[Effect], after: u64) -> (Vec<String>, Vec<String>) {
    let (mut moves, mut said) = (Vec::new(), Vec::new());
    for e in entries.iter().filter(|e| e.envelope.sequence > after) {
        for ev in e.events.iter().flatten() {
            let (field, moved) = match ev.name.as_str() {
                "souls:step-aside" => (3, true),
                "souls:walk-out" | "souls:walked-out" | "souls:restarted" => (1, true),
                "souls:idle" | "souls:zombie" | "souls:asleep" => (0, true),
                "souls:make-way" | "souls:shoulder-turn" | "souls:reroute" => (0, false),
                _ => continue,
            };
            if field != 0 {
                let who = ev.fields.get(&field).and_then(|v| read_id(v).ok());
                assert_eq!(who, Some(e.envelope.node), "NO RESULT: {ev:?}");
            }
            let text = format!("{}: {:?}", ev.name.as_str(), ev.fields);
            if moved { &mut moves } else { &mut said }.push(text);
        }
    }
    (moves, said)
}

/// [`world_did`]'s known answers: a step aside of the body its entry is on, one that names another, and a make-way.
#[test]
fn edge_walk_its_reader_of_world_moves_has_known_answers() {
    let d = scratch("e5650r");
    let w = world(&d);
    let (entries, _) = read_log(&w, w.souls[0]);
    let mut e = entries.last().expect("a seeded entry").clone();
    let (on, other) = (e.envelope.node, w.souls[0]);
    assert_ne!(on, other);
    let event = |name: &str, who: Id| Event {
        name: Name::new(name).unwrap(),
        fields: BTreeMap::from([(3, who.to_value())]),
        changes: Vec::new(),
        rest: Default::default(),
    };
    let (aside, wrong, way) = (
        event("souls:step-aside", on),
        event("souls:step-aside", other),
        event("souls:make-way", other),
    );
    e.events = Some(vec![aside, way]);
    let (moves, said) = world_did(&[e.clone()], 0);
    assert_eq!((moves.len(), said.len()), (1, 1), "{moves:?} {said:?}");
    let after = e.envelope.sequence;
    assert_eq!(world_did(&[e.clone()], after), (vec![], vec![]));
    e.events = Some(vec![wrong]);
    assert!(std::panic::catch_unwind(|| world_did(&[e], 0)).is_err());
}

/// The empty template with the one flight on its ground, and today's entries: one Soul, whose body is born 5 m off
/// the flight's foot.
fn world(d: &Path) -> Seeded {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut text =
        std::fs::read_to_string(root.join("worlds/templates/empty/facts.json")).expect("the facts");
    let [x, y, z, yaw] = FLIGHT;
    let kind = r#""kinds":[{"ref":"e5650-flight@1","hash":"ab","name":"mars:stair_flight","form":"point"}]"#;
    let thing = format!(
        r#""things":[{{"id":"flight","def":"e5650-flight@1","ref":"e5650-flight@1","parent":null,
            "pose":[{x},{y},{z},{yaw}],"world":[{x},{y},{z},{yaw}],"scale_ppm":1000000,
            "solids":[[0,-431,1250,19,0,0,1980,1,0],[0,431,1250,19,0,0,1980,1,0]]}}]"#
    );
    for (old, new) in [(r#""kinds":[]"#, kind), (r#""things":[]"#, thing.as_str())] {
        assert_eq!(text.matches(old).count(), 1, "{old}");
        text = text.replace(old, new);
    }
    seed_entries(d, &text, 1, (0, 12), Some(&root.join("content/kinds")))
}

/// How a walk ended: its end's word, how far short it says it stopped (field 7, mm) and its field 11.
#[derive(Debug)]
struct Ended {
    word: String,
    off: Option<u64>,
    field_11: Option<Value>,
}

impl Ended {
    /// It ended `done`, at most [`SHORT`] short, and not because another body stood there (field 11).
    fn at_its_goal(&self) -> bool {
        self.word == "done" && self.off.is_some_and(|o| o <= SHORT) && self.field_11.is_none()
    }
}

/// Known answers, on made-up ends: field 7 is in mm, so a walk that stopped 301 mm or 1,422 mm short fails.
#[test]
fn edge_walk_an_end_too_far_short_fails() {
    let end = |word: &str, off, field_11| Ended {
        word: word.to_owned(),
        off,
        field_11,
    };
    for near in [0, 38, 300] {
        assert!(end("done", Some(near), None).at_its_goal(), "{near} mm");
    }
    for far in [301, 1_422, 300_000] {
        assert!(!end("done", Some(far), None).at_its_goal(), "{far} mm");
    }
    assert!(!end("done", None, None).at_its_goal());
    assert!(!end("done", Some(38), Some(Value::Uint(1))).at_its_goal());
    assert!(!end("goal-unreachable", Some(38), None).at_its_goal());
}

/// The ends of `body`'s walks after entry `after`.
fn ends(entries: &[Effect], body: Id, after: u64) -> Vec<Ended> {
    let new = entries.iter().filter(|e| e.envelope.sequence > after);
    let events = new.flat_map(|e| e.events.iter().flatten());
    events
        .filter(|ev| {
            ev.name.as_str() == answers::MOVE_ENDED && ev.fields.get(&1) == Some(&body.to_value())
        })
        .map(|ev| Ended {
            word: match ev.fields.get(&2) {
                Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                Some(Value::Text(t)) => t.as_str().to_owned(),
                other => format!("{other:?}"),
            },
            off: match ev.fields.get(&7) {
                Some(Value::Uint(n)) => Some(*n),
                _ => None,
            },
            field_11: ev.fields.get(&11).cloned(),
        })
        .collect()
}

/// A served world with its Soul at rest between the flight's sides, at the flight's middle (287 mm from x = 0, on the
/// side away from the goal), by a walk of its own.
struct Between {
    w: Seeded,
    s: Option<Served>,
    hand: Hand,
    body: Id,
    start: Pose,
    /// The log's last entry at the world's start.
    from: u64,
}

fn between(tag: &str) -> Between {
    let d = scratch(tag);
    let w = world(&d);
    let from = last_entry(&read_log(&w, w.souls[0]).0);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 180);
    let mut hand = Hand::new(&socket, &w, w.souls[0]);
    let ground = w.ground;
    let inside = middle();
    hand.walk_to(ground, inside);
    let got = socket_end(&mut hand.s);
    let body = body_of(&w, w.souls[0]);
    let start = rest(&w, body);
    let (entries, _) = read_log(&w, body);
    println!(
        "to {inside:?}, between the sides: {got:?}; its end {:?}; at rest at {:?}, {} µm off; the world did {:?}",
        ends(&entries, body, from),
        start.position,
        apart(start.position, inside),
        world_did(&entries, from)
    );
    let sides = apart(start.position, inside) <= 60_000;
    assert!(
        got.kind == 1 && start.frame.node == ground && sides && start.position.x > 0,
        "NOT TESTED: the Soul is not between the flight's sides, short of the edge"
    );
    assert_eq!(world_did(&entries, from).0, Vec::<String>::new());
    Between {
        w,
        s: Some(s),
        hand,
        body,
        start,
        from,
    }
}

impl Between {
    /// Reads how the walk to the goal ended, at rest, prints all of it, and fails unless it is out, at the goal, by
    /// its own walk.
    fn out(&self, what: &str, answer: &Got, after: u64) {
        let at = rest(&self.w, self.body);
        let (entries, rows) = read_log(&self.w, self.body);
        let ended = ends(&entries, self.body, after);
        let (moves, said) = world_did(&entries, self.from);
        let (gone, off) = (
            apart(at.position, self.start.position),
            apart(at.position, goal()),
        );
        println!(
            "{what}: answered {answer:?}; its end {ended:?}; at rest at {:?} on {}, {gone} µm from its start and \
             {off} µm from the goal; {} rows; the world's moves {moves:?}; it also said {said:?}",
            at.position,
            replica::world_model::show(at.frame.node),
            rows.len()
        );
        assert!(moves.is_empty(), "{what}: the world moved a body");
        assert!(
            gone >= OUT && at.frame.node == self.w.ground,
            "{what}: NOT OUT, {gone} µm from its start: {answer:?}, {ended:?}"
        );
        assert!(
            answer.kind == 1 && ended.len() == 1 && ended[0].at_its_goal(),
            "{what}: {answer:?}, {ended:?}"
        );
        assert!(off <= REACHED, "{what}: {off} µm from its goal");
    }
}

#[test]
fn edge_walk_from_inside_a_loose_flight_ends_at_its_goal() {
    let mut c = between("e5650a");
    let after = last_entry(&read_log(&c.w, c.body).0);
    let ground = c.w.ground;
    c.hand.walk_to(ground, goal());
    let got = socket_end(&mut c.hand.s);
    c.out("to the goal", &got, after);
}

/// The world is killed part way through that walk and started again from its log. A walk in progress at a kill is not
/// resumed (`worldd::answers`), so the Soul's walk is sent again, as its client sends it, from where the log last had
/// its body: it ends at its goal. A move the restart made fails the test as any other does.
#[test]
fn edge_walk_sent_again_after_a_restart_part_way_ends_at_its_goal() {
    let mut c = between("e5650b");
    let after = last_entry(&read_log(&c.w, c.body).0);
    let ground = c.w.ground;
    c.hand.walk_to(ground, goal());
    let t0 = Instant::now();
    // Over the edge, between the sides still, on its way round the foot.
    let at = loop {
        let (pose, _) = live(&c.w, c.body).expect("its body");
        if apart(pose.position, c.start.position) >= 300_000 {
            break pose.position;
        }
        assert!(t0.elapsed() < Duration::from_secs(20), "it never set off");
        std::thread::sleep(Duration::from_millis(50));
    };
    // Dropping it kills the one process this test started.
    drop(c.s.take());
    // The kill may leave a record half written, which the next start drops: only whole ones are read.
    let found = sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap()).expect("the log");
    let (entries, rows) = read_records(found.records, c.body);
    println!(
        "killed after it was seen at {at:?}; its last kept row {:?}, its ends by then {:?}",
        rows.last().map(|p| p.position),
        ends(&entries, c.body, after)
    );
    assert!(
        ends(&entries, c.body, after).is_empty(),
        "NOT TESTED: its walk had ended"
    );
    let socket = c.w.dir.parent().unwrap().join("s");
    let s = serve_with(&c.w, &socket, None);
    s.line("listening ", 180);
    c.s = Some(s);
    let back = rest(&c.w, c.body);
    let after = last_entry(&read_log(&c.w, c.body).0);
    println!("at rest after the restart at {:?}", back.position);
    assert_eq!(
        rows.last().map(|p| p.position),
        Some(back.position),
        "NOT TESTED: the restart did not put it where the log last had it"
    );
    // Above the number of the walk before the restart (the world keeps the last one).
    let mut hand = Hand::new(&socket, &c.w, c.w.souls[0]);
    hand.sequence = c.hand.sequence;
    c.hand = hand;
    c.hand.walk_to(ground, goal());
    let got = socket_end(&mut c.hand.s);
    c.out("sent again after the restart", &got, after);
}
