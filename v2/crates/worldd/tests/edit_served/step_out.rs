//! #5612's readers, on a served world by Souls' intents: where a body rests by the log's rows, what the world said of a
//! body it moved, and a put's places for a part held level or tilted. The puts that stepped a short crew's carriers
//! clear of its part's cut left with #7128: they took the part from inside its cut, which only a take or landing kept
//! off the walkers' map allowed. Every position is read at rest ([`rest`]).
use super::*;
use replica::world_model::show;

/// A line that names its test: tests run side by side and their lines are mixed together.
macro_rules! say {
    ($($t:tt)*) => {{
        let name = std::thread::current();
        let name = name.name().and_then(|n| n.rsplit("::").next()).unwrap_or("?");
        println!("[{name}] {}", format!($($t)*));
    }};
}

fn plan(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// Where `body` last stood by every body row in the log. Not [`body_at`]: that reads [`logged`], which leaves out each
/// record with no effects, and a tick whose only news is where a body is has none, so the last ticks of a walk can be
/// missing from it.
fn last_row(w: &Seeded, body: Id) -> Vec3 {
    let mut at = None;
    for r in sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
    {
        if sim::recorder::is_input(&r) {
            continue;
        }
        let p = replica::effects::Part::read(&r).unwrap();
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

/// Each of `bodies` as the running world holds it now, by a whole sync over its socket (its live copy of the tree, as
/// #5592 read it), never from the log: where it is, and whether it moves. A body it does not give is left out.
fn live(w: &Seeded, bodies: &[Id]) -> BTreeMap<Id, (Vec3, bool)> {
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
    let mut out = BTreeMap::new();
    for h in copy.reach().expect("reached") {
        let Some(Value::Map(m)) = copy
            .record(&h)
            .and_then(|b| decode(b).ok())
            .map(|d| d.value)
        else {
            continue;
        };
        let Some(id) = m
            .get(&1)
            .and_then(|v| replica::effects::read_id(v).ok())
            .filter(|i| bodies.contains(i))
        else {
            continue;
        };
        // A node's own place, and, once it has moved, its last motion sample, which is where it is now.
        if let Some(p) = m
            .get(&7)
            .and_then(|v| replica::pose::Pose::from_value(v).ok())
        {
            out.insert(id, (p.position, false));
        }
        if let Some(h) = m
            .get(&8)
            .and_then(|v| replica::pose::HandOff::from_value(v).ok())
        {
            out.insert(id, (h.pose.position, h.linear != Vec3::ZERO));
        }
    }
    out
}

/// Where each of `bodies` stands, at rest, as the running world itself holds it ([`live`]): two reads 0.6 s apart are
/// the same, to the micrometre, no body moves in either, and each body's last row in the log ([`last_row`]) says the
/// same. Never a moving body's row. Every source is printed, with the world time it was read, where one differs.
pub(super) fn rest(w: &Seeded, bodies: &[Id]) -> Vec<Vec3> {
    let t0 = Instant::now();
    let mut last: Option<Vec<Vec3>> = None;
    loop {
        let at = answers::now();
        let seen = live(w, bodies);
        let still: Option<Vec<Vec3>> = bodies
            .iter()
            .map(|b| seen.get(b).filter(|(_, moves)| !moves).map(|(p, _)| *p))
            .collect();
        let rows: Vec<Vec3> = bodies.iter().map(|b| last_row(w, *b)).collect();
        let good = still.as_ref() == Some(&rows);
        if good && last == still {
            let replayed: Vec<Option<Vec3>> = {
                let (copy, _) = served_copy(w);
                let t = copy.tree();
                let place = |b: &Id| t.node(t.handle(*b)?)?.place().map(|p| p.position);
                bodies.iter().map(place).collect()
            };
            for (k, (p, r)) in rows.iter().zip(&replayed).enumerate() {
                let old = body_at(w, bodies[k]);
                if old != *p || *r != Some(*p) {
                    say!(
                        "READS at {at} µs, body {k}: live and last row {p:?}; body_at {old:?}, {} µm off; replayed \
                         tree {r:?}, {:?} µm off",
                        plan(*p, old),
                        r.map(|r| plan(*p, r))
                    );
                }
            }
            return rows;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(30),
            "not at rest, or the sources differ, after 30 s: live {seen:?}, last rows {rows:?}"
        );
        last = if good { still } else { None };
        pass(w, Duration::from_millis(600));
    }
}

/// [`places_at`] for a part held at `held` (its position and turn in the crew's slot), or how far up or down half its
/// crew's line goes when it is held tilted: there is no place on the plan then.
fn places_held(held: (Vec3, Quat), span: i64, at: Vec3) -> Result<[Vec3; 2], i64> {
    let [w, x, y, z] = held.1.parts();
    let back = Quat::new(w, -x, -y, -z).expect("not a half turn");
    let off = back.rotate(held.0).unwrap();
    let place = |d: i64| {
        let o = back.rotate(Vec3::new(d, 0, 0)).unwrap();
        match o.y.abs() <= 1 {
            true => Ok(v3(at.x - off.x + o.x, 0, at.z - off.z + o.z)),
            false => Err(o.y),
        }
    };
    Ok([place(span / 2)?, place(-(span / 2))?])
}

/// Known answers for [`places_held`]. Held straight, the places are half the span either way on the line; turned level
/// by 1 degree, they are still the span apart on the plan, turned the other way. Held lying, as a served world held a
/// frame it was taken from lying (its turn and place there), or tilted by 1 degree, there are none.
#[test]
fn step_out_a_tilted_part_has_no_places_and_a_level_one_has_known_ones() {
    let (span, at) = (1_870_000, v3(1_000_000, 0, 26_000_000));
    let straight = places_held((Vec3::ZERO, Quat::IDENTITY), span, at);
    assert_eq!(
        straight,
        Ok([v3(1_935_000, 0, 26_000_000), v3(65_000, 0, 26_000_000)])
    );
    let turned = Quat::from_yaw_mdeg(1_000).unwrap();
    let [f, b] = places_held((Vec3::ZERO, turned), span, at).expect("level");
    assert!((plan(f, b) - span).abs() <= 2, "{f:?} {b:?}");
    // 935 mm times the cosine of a degree (934.857600 mm) and its sine (16.318000 mm).
    assert!((f.x - at.x - 934_858).abs() <= 2, "{f:?}");
    assert!(((f.z - at.z).abs() - 16_318).abs() <= 2, "{f:?}");
    let half = 536_870_912;
    let lying = Quat::new(half, -half, -half, -half).unwrap();
    let up = places_held((v3(-1_219_000, 0, 0), lying), span, at).expect_err("lying");
    assert_eq!(up.abs(), 935_000, "its crew's line is straight up");
    // A degree about z, so level no more: the level degree above, its upright axis turned onto z by the lying turn.
    let back = Quat::new(half, half, half, half).unwrap();
    let tilted = back.then(turned).unwrap().then(lying).unwrap();
    let up = places_held((Vec3::ZERO, tilted), span, at).expect_err("tilted");
    assert!((up.abs() - 16_318).abs() <= 20, "{up}");
}

/// What the world said of a body in an entry of its own (`worldd::unstick`), and whether it moved it.
struct Said {
    sequence: u64,
    name: String,
    body: Id,
    moves: bool,
}

/// Every such entry of `effects` about one of `bodies`. The body moved is field 3 of a step aside (its field 1 is the
/// walker it was done for) and field 1 of a walk-out or a restart. A make-way (field 3 the still body) and a shoulder
/// turn (field 1) move nobody: they are only said. A move's entry is on the body it moved: one that is on another, or
/// names none, is an error, never read either way.
fn world_said<'a>(
    effects: impl Iterator<Item = &'a replica::effects::Effect>,
    bodies: &[Id],
) -> Result<Vec<Said>, String> {
    let mut out = Vec::new();
    for e in effects {
        for ev in e.events.iter().flatten() {
            let name = ev.name.as_str();
            let (field, moves) = match name {
                "souls:step-aside" => (3, true),
                "souls:walk-out" | "souls:walked-out" | "souls:restarted" => (1, true),
                "souls:make-way" => (3, false),
                "souls:shoulder-turn" => (1, false),
                _ => continue,
            };
            let body = ev.fields.get(&field);
            let body = body.and_then(|v| replica::effects::read_id(v).ok());
            let Some(body) = body else {
                return Err(format!("{name} names no body: {:?}", ev.fields));
            };
            let on = e.envelope.node;
            if moves && body != on {
                return Err(format!("{name} of {} is on {}", show(body), show(on)));
            }
            if bodies.contains(&body) {
                out.push(Said {
                    sequence: e.envelope.sequence,
                    name: name.to_owned(),
                    body,
                    moves,
                });
            }
        }
    }
    Ok(out)
}

/// Every entry of a world's log, in order. Never [`logged`], which leaves out records (#5620): each record is read, as
/// what Souls sent or as a part, and each part's entries kept. A record that cannot be read, entries whose numbers do
/// not follow on, or a torn end (a record only half written yet) is an error.
fn every_entry(log: &[u8]) -> Result<Vec<replica::effects::Effect>, String> {
    let found = sim::log::recover(log).map_err(|e| format!("the log: {e:?}"))?;
    if found.torn.is_some() {
        return Err(TORN.to_owned());
    }
    let mut out: Vec<replica::effects::Effect> = Vec::new();
    for (n, r) in found.records.iter().enumerate() {
        if sim::recorder::is_input(r) {
            sim::recorder::read(r).map_err(|e| format!("record {n}, an input: {e:?}"))?;
            continue;
        }
        let part = replica::effects::Part::read(r);
        let part = part.map_err(|e| format!("record {n}, a part: {e:?}"))?;
        out.extend(part.effects);
    }
    let number = |e: &replica::effects::Effect| e.envelope.sequence;
    let gap = out.windows(2).find(|w| number(&w[1]) != number(&w[0]) + 1);
    let gap = gap.map(|w| format!("entry {} follows {}", number(&w[1]), number(&w[0])));
    gap.map_or(Ok(out), Err)
}

/// [`every_entry`]'s error for a torn end.
const TORN: &str = "a torn end";

/// The number of the last entry of `entries`.
fn last_entry(entries: &[replica::effects::Effect]) -> u64 {
    entries.last().expect("an entry").envelope.sequence
}

thread_local! {
    /// The open window: the log's last entry just before its first reading, and the bodies read.
    static WINDOW: std::cell::RefCell<Option<(u64, Vec<Id>)>> = const { std::cell::RefCell::new(None) };
}

/// No window is open: what [`open_window`] asks first.
fn none_open() {
    let open = WINDOW.with_borrow(Option::is_some);
    assert!(!open, "a window is open already");
}

/// The last line of every test that opens one: none is left open, its claim unchecked.
fn no_window_left_open() {
    let left = WINDOW.take();
    assert!(left.is_none(), "a window was left open: {left:?}");
}

/// A window opened on another, and one left open at a test's end, both fail.
#[test]
fn step_out_a_second_window_and_one_left_open_fail() {
    no_window_left_open();
    WINDOW.set(Some((1, Vec::new())));
    let left = std::panic::catch_unwind(no_window_left_open);
    assert!(left.is_err(), "one left open fails");
    assert!(WINDOW.with_borrow(Option::is_none), "and is not kept");
    WINDOW.set(Some((1, Vec::new())));
    assert!(
        std::panic::catch_unwind(none_open).is_err(),
        "nor opened on"
    );
    WINDOW.set(None);
    none_open();
    no_window_left_open();
}

/// A known answer for [`every_entry`] and [`world_said`] on a real world's whole log, 4.7 MB, too big to keep here: the
/// first run of `step_out_real_grips_short_spans_go_in` (gone with #7128) with counted puts (at c8e308441, 30 Nov). It has
/// one step aside, entry 9366: the walker 95:2, the body moved and the entry's own node 95:0. The make-way that came
/// with it is entry 9365, of 95:0. Its three puts each have a carry track that says `souls:fit` (its field 3) and one
/// that says `souls:fitted`. How often the raw bytes hold each event's name, or what a track says, counted apart from
/// any reader, is how many of it the reader has. With its last byte left off, its end is torn, and with one changed in
/// its middle, it can't be read: both are errors.
#[test]
#[ignore = "reads a kept world's whole log: STEP_OUT_KEPT_LOG is its path"]
fn step_out_the_kept_logs_step_aside_is_found() {
    let path = std::env::var("STEP_OUT_KEPT_LOG").expect("STEP_OUT_KEPT_LOG");
    let log = std::fs::read(path).expect("the kept log");
    let entries = every_entry(&log).expect("every record");
    let numbers = (entries[0].envelope.sequence, last_entry(&entries));
    say!("{} entries, {numbers:?}", entries.len());
    let events = || entries.iter().flat_map(|e| e.events.iter().flatten());
    // As the log's bytes have a name: a text of its length, then its letters.
    let raw = |name: &str| {
        let mut raw = vec![0x60 + u8::try_from(name.len()).unwrap()];
        raw.extend_from_slice(name.as_bytes());
        log.windows(raw.len()).filter(|w| *w == raw).count()
    };
    let says = |track: &str| {
        let tracks = events().filter(|ev| ev.name.as_str() == "souls:carry-track");
        let says = |v: Option<&Value>| matches!(v, Some(Value::Text(n)) if n.as_str() == track);
        let read = tracks.filter(|ev| says(ev.fields.get(&3))).count();
        say!(
            "a carry track that says {track}: {read} read, {} in the raw bytes",
            raw(track)
        );
        (read, raw(track))
    };
    assert_eq!((says("souls:fit"), says("souls:fitted")), ((3, 3), (3, 3)));
    let count = |name: &str| {
        let read = events().filter(|ev| ev.name.as_str() == name).count();
        say!("{name}: {read} read, {} in the raw bytes", raw(name));
        assert_eq!(read, raw(name), "{name}");
        read
    };
    assert_eq!((count("souls:step-aside"), count("souls:make-way")), (1, 1));
    for none in ["souls:walk-out", "souls:walked-out", "souls:restarted"] {
        assert_eq!(count(none), 0);
    }
    assert_eq!(count("souls:shoulder-turn"), 0);
    // The crew's two, as the world prints them.
    let find = |short: &str| {
        let on = entries.iter().map(|e| e.envelope.node);
        let ids: std::collections::BTreeSet<Id> = on.filter(|n| show(*n) == short).collect();
        assert_eq!(ids.len(), 1, "{short} is one node: {ids:?}");
        *ids.first().unwrap()
    };
    let (front, back) = (find("95:0"), find("95:2"));
    let said = |bodies: &[Id]| {
        let said = world_said(entries.iter(), bodies).unwrap();
        let what = |s: &Said| (s.sequence, s.name.clone(), s.body, s.moves);
        said.iter().map(what).collect::<Vec<_>>()
    };
    let both = [
        (9365, "souls:make-way".to_owned(), front, false),
        (9366, "souls:step-aside".to_owned(), front, true),
    ];
    assert_eq!(said(&[front]), both, "the one moved");
    assert!(said(&[back]).is_empty(), "the walker was not moved");
    assert_eq!(said(&[back, front]), both);
    let aside = entries.iter().find(|e| e.envelope.sequence == 9366);
    let aside = aside.unwrap();
    let event = &aside.events.as_ref().unwrap()[0];
    assert_eq!(aside.envelope.node, front);
    assert_eq!(event.fields.get(&1), Some(&back.to_value()), "the walker");
    assert_eq!(every_entry(&log[..log.len() - 1]), Err(TORN.to_owned()));
    let mut changed = log.clone();
    changed[log.len() / 2] ^= 1;
    let e = every_entry(&changed).expect_err("a byte changed in its middle");
    assert_ne!(e, TORN, "damage, not a torn end");
    say!(
        "with a byte changed in its middle: {}",
        &e[..e.len().min(160)]
    );
}

/// Known answers for [`world_said`], in the entries the engine itself writes. In a step aside, the walker (field 1) is
/// one body and the one moved (field 3) another: only the second was moved. Put on another node, the entry is an error,
/// whoever is asked about.
#[test]
fn step_out_the_body_the_world_moved_is_the_one_its_entry_is_on() {
    use sim::unstick::{Record, Rung};
    use worldd::unstick::{entry, restarted, stepped_aside};
    let id = |n| Id::new(Scope([0x56; 16]), n).unwrap();
    let (walker, moved, ground) = (id(1), id(2), id(3));
    let (from, to) = (v3(1, 0, 2), v3(3, 0, 4));
    let of = |e: &replica::effects::Effect, body: Id| {
        let said = world_said([e].into_iter(), &[body])?;
        Ok::<_, String>(said.iter().map(|s| (s.body, s.moves)).collect::<Vec<_>>())
    };
    let mut aside = stepped_aside(5, walker, moved, ground, from, to);
    assert_eq!(of(&aside, moved), Ok(vec![(moved, true)]));
    assert_eq!(of(&aside, walker), Ok(vec![]), "the walker was not moved");
    aside.envelope.node = walker;
    assert!(of(&aside, moved).is_err() && of(&aside, walker).is_err());
    let rung = |rung| {
        let (who, order) = (walker, ground);
        entry(&Record {
            at: 5,
            who,
            order,
            rung,
        })
    };
    let node = ground;
    for out in [Rung::WalkOut { node, from, to }, Rung::WalkedOut { at: to }] {
        let mut out = rung(out);
        assert_eq!(of(&out, walker), Ok(vec![(walker, true)]));
        assert_eq!(of(&out, moved), Ok(vec![]));
        out.envelope.node = moved;
        assert!(of(&out, walker).is_err() && of(&out, moved).is_err());
    }
    let mut again = restarted(5, moved, "resume-placed", ground, from, to);
    assert_eq!(of(&again, moved), Ok(vec![(moved, true)]));
    again.envelope.node = walker;
    assert!(of(&again, moved).is_err());
    // Said, not moves: asked to make way, and turned its shoulders. A walk routed again is neither.
    let way = rung(Rung::MakeWay { to: moved });
    assert_eq!(of(&way, moved), Ok(vec![(moved, false)]));
    assert_eq!(of(&way, walker), Ok(vec![]));
    let turn = rung(Rung::Shoulder);
    assert_eq!(of(&turn, walker), Ok(vec![(walker, false)]));
    assert_eq!(of(&rung(Rung::Reroute), walker), Ok(vec![]));
}

/// #5620 (A1): after a lone walk ends, where the body rests by its last row in the whole log ([`body_at`], through
/// [`logged_all`]), by the old reader that read only the entries with effects ([`body_at_last_effect`]), and by the
/// running world's own copy ([`rest`]: the live sync, twice, and [`last_row`]), each printed with its tick. The new
/// reader is the live place to the micrometre; the old one's difference is printed, as the miss it was.
#[test]
fn step_out_body_at_reads_a_walks_last_rows() {
    let f = testworld::generate(1, 0).unwrap().text;
    let d = scratch("body-at-rows");
    let w = seed_entries(&d, &f, 1, (-40, 30), None);
    let bucket = d.join("bucket");
    let (c, _) = creator(0x56);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    walk(&mut souls, &w, w.souls[0], 1, -36 * M, 31 * M);
    let got = socket_end(&mut souls);
    assert_eq!(got.kind, 1, "the walk ends done: {got:?}");
    let body = body_of(&w, w.souls[0]);
    let at = rest(&w, &[body])[0];
    let new = last_row_in(&logged_all(&w), body).expect("a body row");
    let old = body_at_last_effect(&w, body);
    say!(
        "at rest (live, twice, and its last row) {at:?}; body_at {:?} at tick {}; the old reader {:?} at tick {}, {} µm off",
        new.0,
        new.1,
        old.0,
        old.1,
        plan(at, old.0)
    );
    assert_eq!(body_at(&w, body), at, "body_at reads where the body rests");
    assert_eq!(new.0, at);
}
