//! #5612, a put steps its own carriers just clear of its part's cut, on a served world by Souls' intents. A crew's span
//! is kept from its take, so a crew that took its frame from closer than the ground the standing frame is cut round
//! had both its places inside that cut: its put was refused `site.occupied` with a next that moved nobody, for good.
//!
//! Spans here are set by where the two stand at a take, at stated points. Every put here is at a place the part has
//! never rested in, so no old cut of it is there (#5583). Every position is read at rest ([`rest`]).
use super::*;
use replica::pose::Frame;
use replica::world_model::show;
use sim::activity::carry::GRIP_REACH;
use sim::ground::HUMAN_RADIUS;
use sim::ground::scene::{cut_at, slot_points, xform_to};

/// The farthest beyond its place a carrier is stepped, µm (`worldd::assembly`'s cap).
const CAP: i64 = 100_000;
/// Two bodies' radii, µm.
const WIDTH: i64 = 2 * HUMAN_RADIUS * 1000;
/// Where the frame is set down to be taken again, and the open ground it is then put on, 3 m east of it, µm.
const YARD: (i64, i64) = (56_000_000, -26_000_000);
const GOAL: (i64, i64) = (59_000_000, -26_000_000);

/// A holder whose one place is in its middle, a kind of this test's own: it has no walk boxes.
const CRADLE: &str = r#"{"format": "souls-entry/1", "kind": "yard:cradle", "owner": "thing",
  "slots": {"frame": {"admits": "thing", "kinds": ["mars:rack_upright"], "most": 1, "at_mm": [0, 100, 0]}},
  "geometry": {"under": "open", "bounds_mm": [1419, 300, 600]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// A block 0.2 m thick, 1 m wide and 1 m high: what stands in a carrier's way out.
const BLOCK: &str = r#"{"format": "souls-entry/1", "kind": "yard:block", "owner": "thing",
  "geometry": {"bounds_mm": [200, 1000, 1000], "solids_mm": [[0, 0, 100, 500, 0, 0, 1000]]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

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

/// A put's place: the node and slot (or the point on the ground), and the point itself on the ground.
#[derive(Clone, Copy, Debug)]
struct Goes {
    node: Id,
    slot: Option<u64>,
    at: Vec3,
}

impl Goes {
    fn point(g: Id) -> Goes {
        Goes {
            node: g,
            slot: None,
            at: v3(GOAL.0, 0, GOAL.1),
        }
    }

    fn params(&self) -> BTreeMap<u64, Value> {
        match self.slot {
            Some(k) => into_slot(self.node, k),
            None => BTreeMap::from([
                (1, self.node.to_value()),
                (
                    3,
                    Value::Array(vec![int(self.at.x), int(0), int(self.at.z)]),
                ),
            ]),
        }
    }

    /// Whether a body at `p` is inside the ground `part` is cut round where it goes, by the engine's own check.
    fn cuts(&self, w: &Seeded, part: Id, p: Vec3) -> bool {
        let (copy, _) = served_copy(w);
        let to = Frame {
            node: self.node,
            slot: self.slot,
        };
        let place = if self.slot.is_some() {
            Vec3::ZERO
        } else {
            self.at
        };
        let turn = Quat::IDENTITY;
        cut_at(
            copy.tree(),
            w.ground,
            part,
            to,
            place,
            turn,
            HUMAN_RADIUS,
            p,
        )
        .unwrap()
    }
}

/// The two carriers walk to `f` and `b`, both answered done.
fn pair_to(c: &mut StandCrew, f: Vec3, b: Vec3, what: &str) {
    let g = c.g;
    c.hands[0].walk_to(g, f);
    c.hands[1].walk_to(g, b);
    let (x, y) = (socket_end(&mut c.hands[0].s), socket_end(&mut c.hands[1].s));
    assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
}

/// Each carrier walks to exactly `half` µm (whole mm) either side of `mid`, rounded to the whole millimetre, along the
/// frame's line. A walk goes about 70 mm a tick and ends within 50 mm of its point, so one sent from afar stops wherever
/// its ticks leave it (every span once came out the same). A last leg of more than 50 and less than 70 mm is one tick's
/// step, which ends on its point, so each walks to 0.3 m off first, then what is left in equal legs of that length. A
/// walk also ended on its point rounded to the whole millimetre (sent to x 59.916492 m it ended at 59.916000, and to
/// 59.923169 at 59.923000), so every point here is on one: a span is a whole number of millimetres. A carrier more than
/// 2 µm off its point fails the setup, saying where it was sent and where it is.
fn pair_exactly(c: &mut StandCrew, mid: Vec3, half: i64) {
    assert_eq!(half % 1000, 0, "SETUP: whole millimetres");
    let whole = |v: i64| (v + 500).div_euclid(1000) * 1000;
    let mid = v3(whole(mid.x), 0, whole(mid.z));
    let bodies = [c.fb, c.bb];
    let ends = |d: i64| (v3(mid.x + d, 0, mid.z), v3(mid.x - d, 0, mid.z));
    let (f, b) = ends(half + 300_000);
    pair_to(c, f, b, "near its edges");
    let g = c.g;
    for k in 0..2 {
        let side = if k == 0 { 1 } else { -1 };
        let to = v3(mid.x + side * half, 0, mid.z);
        let from = rest(&c.w, &bodies)[k];
        let legs = plan(from, to) / 65_000 + 1;
        for n in 1..=legs {
            let at = |a: i64, b: i64| a + (b - a) * n / legs;
            let leg = v3(whole(at(from.x, to.x)), 0, whole(at(from.z, to.z)));
            c.hands[k].walk_to(g, leg);
            let got = socket_end(&mut c.hands[k].s);
            assert_eq!(
                got.kind, 1,
                "SETUP: carrier {k}, leg {n} of {legs}: {got:?}"
            );
            rest(&c.w, &bodies);
        }
        let there = rest(&c.w, &bodies)[k];
        assert!(
            plan(there, to) <= 2,
            "SETUP: carrier {k}, sent to {to:?}, is at {there:?}: {} µm off, {half} µm out",
            plan(there, to)
        );
    }
}

/// A crew holding frame A again, its span short: the frame is carried off its stand, set down in the yard, and taken
/// again with each carrier exactly `half` µm from its middle along its line ([`pair_exactly`]). Its span.
fn short_crew(
    tag: &str,
    souls: u64,
    half: i64,
    entries: &dyn Fn(&Path),
    build: &mut BuildYard<'_>,
) -> (StandCrew, i64) {
    short_crew_env(tag, souls, half, entries, build, &[], &mut |_| {})
}

/// [`short_crew`], the served world given `envs`, and `first` run once the crew first holds its frame.
fn short_crew_env(
    tag: &str,
    souls: u64,
    half: i64,
    entries: &dyn Fn(&Path),
    build: &mut BuildYard<'_>,
    envs: &[(&str, &str)],
    first: &mut dyn FnMut(&mut StandCrew),
) -> (StandCrew, i64) {
    let mut c = stand_crew_env(tag, souls, None, entries, build, envs);
    first(&mut c);
    let bodies = [c.fb, c.bb];
    let at = rest(&c.w, &bodies);
    let span = plan(at[0], at[1]);
    let out = at[0].z - FRAME_OUT;
    for to in [
        v3(at[0].x, 0, out),
        v3(YARD.0 + span / 2, 0, out),
        v3(YARD.0 + span / 2, 0, YARD.1),
    ] {
        let (end, _) = c.led(to, span);
        assert_eq!(end.kind, 1, "to the yard: {end:?}");
    }
    rest(&c.w, &bodies);
    let crew = c.crew;
    let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "set down in the yard: {got:?}");
    rest(&c.w, &bodies);
    let mid = where_is(&c.w, c.fa).2;
    let ends = |d: i64| (v3(mid.x + d, 0, mid.z), v3(mid.x - d, 0, mid.z));
    // Off first: a walk of 50 mm or less ends where it starts.
    let (f, b) = ends(1_500_000);
    pair_to(&mut c, f, b, "off its edges");
    rest(&c.w, &bodies);
    pair_exactly(&mut c, mid, half);
    let at = rest(&c.w, &bodies);
    let span = plan(at[0], at[1]);
    assert!(
        (span - 2 * half).abs() <= 4,
        "SETUP: the span {span} µm, not {}",
        2 * half
    );
    let part = c.fa;
    let got = c.hands[0].act("part:take", crew, BTreeMap::from([(1, part.to_value())]));
    assert_eq!(got.kind, 1, "taken again: {got:?}");
    rest(&c.w, &bodies);
    say!("{tag}: taken with the two {span} µm apart");
    (c, span)
}

/// The front's and the back's places where the part goes, as [`worldd::assembly::Assembly::put`] works them out
/// (#5528): half the span either way along the crew's line as it is once the part is turned as it is seated (unturned,
/// on this unturned ground), so turned back by how the part is held in the crew's slot now. Not simply along x: a part
/// held a degree off its turn has its places some 10 mm off that line. On the plan only, so for a part held upright: one
/// held lying (a frame taken from where it lay), put standing, has its crew's line straight up, and both places in its
/// middle. That is no result.
fn places_at(c: &StandCrew, span: i64, goes: &Goes) -> [Vec3; 2] {
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let part = t.node(t.handle(c.fa).unwrap()).unwrap();
    assert_eq!(part.parent(), Some(c.crew), "SETUP: the crew holds it");
    let held = part.place().unwrap();
    places_held((held.position, held.orientation), span, goes.at).unwrap_or_else(|up| {
        panic!("NO RESULT: the part is held tilted, its crew's line {up} µm up")
    })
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

/// The crew's part carried so its middle is at `goes`, and how its carriers stand there: each one's feet and its place
/// (half the span from the middle), each inside the part's cut or not. Panics unless one carrier's feet and place are
/// both inside: else the put needs no step.
fn carried_to(c: &mut StandCrew, span: i64, goes: &Goes) -> ([Vec3; 2], [Vec3; 2]) {
    let (end, _) = c.led(v3(goes.at.x + span / 2, 0, goes.at.z), span);
    assert_eq!(end.kind, 1, "carried to where it goes: {end:?}");
    let feet = rest(&c.w, &[c.fb, c.bb]);
    let places = places_at(c, span, goes);
    let mut needs = false;
    for (who, (f, p)) in ["front", "back"].iter().zip(feet.iter().zip(&places)) {
        let (a, b) = (goes.cuts(&c.w, c.fa, *f), goes.cuts(&c.w, c.fa, *p));
        say!(
            "the {who}: feet {f:?}, {} µm from the middle, in the cut: {a}; its place {p:?}, {} µm, in the cut: {b}",
            plan(*f, goes.at),
            plan(*p, goes.at)
        );
        needs |= a && b;
    }
    say!(
        "the two stand {} µm apart; read at the take: {span} µm",
        plan(feet[0], feet[1])
    );
    assert!(
        needs,
        "SETUP: a carrier's feet and place are both inside the cut"
    );
    ([feet[0], feet[1]], places)
}

/// The crew led so its front ends exactly on `to` (whole mm), as [`pair_exactly`] walks a carrier alone: a walk from
/// afar ends anywhere within 50 mm of its point (#6717: where follows its route's length), so the crew is led 0.3 m
/// short first, then on in equal legs of 50 to 70 mm, each one tick's step that ends on its point.
fn led_exactly(c: &mut StandCrew, span: i64, to: Vec3) {
    let whole = |v: i64| (v + 500).div_euclid(1000) * 1000;
    let bodies = [c.fb, c.bb];
    let (end, _) = c.led(v3(to.x - 300_000, 0, to.z), span);
    assert_eq!(end.kind, 1, "SETUP: led 0.3 m short: {end:?}");
    let from = rest(&c.w, &bodies)[0];
    let legs = plan(from, to) / 65_000 + 1;
    for n in 1..=legs {
        let at = |a: i64, b: i64| a + (b - a) * n / legs;
        let leg = v3(whole(at(from.x, to.x)), 0, whole(at(from.z, to.z)));
        let (end, _) = c.led(leg, span);
        assert_eq!(end.kind, 1, "SETUP: led, leg {n} of {legs}: {end:?}");
        rest(&c.w, &bodies);
    }
    let there = rest(&c.w, &bodies)[0];
    assert!(
        plan(there, to) <= 2,
        "SETUP: the front, led to {to:?}, is at {there:?}"
    );
}

/// What the world said of a body in an entry of its own (`worldd::unstick`), and whether it moved it.
struct Said {
    sequence: u64,
    name: String,
    body: Id,
    moves: bool,
    fields: BTreeMap<u64, Value>,
}

impl Said {
    fn text(&self) -> String {
        let (name, body, at) = (&self.name, show(self.body), self.sequence);
        format!("{name} of {body}, entry {at}: {:?}", self.fields)
    }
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
                    fields: ev.fields.clone(),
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

/// [`every_entry`] of the running world's log. A torn end alone, which the world may be in the middle of writing, is
/// read again, for 2 s; anything else is no result.
fn entries_now(w: &Seeded) -> Vec<replica::effects::Effect> {
    let t0 = Instant::now();
    loop {
        match every_entry(&std::fs::read(w.dir.join("log")).unwrap()) {
            Ok(entries) => return entries,
            Err(e) if e == TORN && t0.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => panic!("NO RESULT: the world's log: {e}"),
        }
    }
}

/// [`world_said`] of every Soul's body in `entries`.
fn said_of_all(w: &Seeded, entries: &[replica::effects::Effect]) -> Vec<Said> {
    world_said(entries.iter(), &every_body(w)).unwrap_or_else(|e| panic!("NO RESULT: {e}"))
}

/// The body of each of the world's Souls that has one by now (its `souls:body-of` link): the carriers', and the third
/// Soul's. Read from a tree built from the log ([`served_copy`]), so it can miss a body the running world has made and
/// not yet logged. It leaves out bodies that are not one of these Souls' (none is made in these tests), and a Soul with
/// none yet. A body that comes or goes between a window's two readings is no result ([`close_window`]).
fn every_body(w: &Seeded) -> Vec<Id> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let body = |soul: &Id| {
        t.links_at(*soul)
            .iter()
            .filter(|e| t.ty(e).as_str() == "souls:body-of")
            .find_map(|e| Some(t.link(e.link)?.1[0]))
    };
    w.souls.iter().filter_map(body).collect()
}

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

/// Opens the time a claim covers: every Soul's body is read at rest, and what the world says of one from just before
/// that reading to [`close_window`]'s is in it. One at a time: an open one is never replaced, its claim unchecked.
fn open_window(w: &Seeded) {
    none_open();
    let (from, bodies) = (last_entry(&entries_now(w)), every_body(w));
    rest(w, &bodies);
    WINDOW.set(Some((from, bodies)));
}

/// Closes it: every body is read at rest again, and the world has moved none of them in between, nor said it could not
/// walk one out. No result when a Soul's body has come or gone, or the log no longer goes back to the start of the
/// window. What the world said besides, and any move before the window, is printed.
fn close_window(c: &StandCrew, what: &str) {
    let (from, bodies) = WINDOW.take().expect("a window is open");
    rest(&c.w, &bodies);
    let now = every_body(&c.w);
    assert_eq!(
        now, bodies,
        "NO RESULT: {what}: a Soul's body came or went in the window"
    );
    let entries = entries_now(&c.w);
    let first = entries[0].envelope.sequence;
    assert!(
        first <= from + 1,
        "NO RESULT: {what}: the log starts at entry {first}, the window after {from}"
    );
    let (inside, outside): (Vec<Said>, Vec<Said>) = said_of_all(&c.w, &entries)
        .into_iter()
        .partition(|s| s.moves && s.sequence > from);
    for s in outside {
        let text = s.text();
        say!("{what}: the world said, not a move in what is claimed: {text}");
    }
    let inside: Vec<String> = inside.iter().map(Said::text).collect();
    assert!(
        inside.is_empty(),
        "{what}: the world moved a body: {inside:?}"
    );
    let could_not: Vec<String> =
        c._s.lines
            .try_iter()
            .filter(|l| l.contains("could not walk out"))
            .collect();
    assert!(could_not.is_empty(), "{what}: {could_not:?}");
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
/// first run of `step_out_real_grips_short_spans_go_in` with counted puts (at c8e308441, 30 Nov). Read by hand, it has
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

/// Where each carrier holds the crew's part, in the part's frame (µm), as the world says its holds now.
fn grips(c: &StandCrew) -> BTreeMap<Id, Vec3> {
    let (copy, _) = served_copy(&c.w);
    worldd::engine::holds_on(copy.tree(), c.crew)
        .expect("the crew's holds")
        .holds
        .iter()
        .map(|h| (h.body, h.middle()))
        .collect()
}

/// The base a carrier's step was from: its place, or where it would stand, which is its feet where it has no other walk
/// in the put.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Base {
    Place,
    Feet,
}

/// Which base the rule stepped a carrier who ended at `end` from, and how many 10 mm steps out (0: main's own walk, to
/// its place). This is the base this test works out: the engine does not report the one it used. It is told by the
/// point itself: `end` is, to 2 µm, one of the points the rule tries from that base
/// (`clear_out`'s, up to its cap, out along the line from the middle between the two places) and none of the other's.
/// The rule tries its place's points first, so one from its feet says no point from its place would do. None, so no
/// result, when `end` is on neither (a walk beside the part would be) or on both.
fn base_used(end: Vec3, feet: Vec3, place: Vec3, places: &[Vec3; 2]) -> Option<(Base, i64)> {
    let mid = v3(
        i64::midpoint(places[0].x, places[1].x),
        0,
        i64::midpoint(places[0].z, places[1].z),
    );
    let on = |base: Vec3, least: i64| {
        let (dx, dz) = (base.x - mid.x, base.z - mid.z);
        let len = plan(base, mid).max(1);
        (least..=CAP / 10_000).find(|n| {
            let out = |d: i64| d * n * 10_000 / len;
            plan(end, v3(base.x + out(dx), 0, base.z + out(dz))) <= 2
        })
    };
    match (on(place, 0), on(feet, 1)) {
        (Some(n), None) => Some((Base::Place, n)),
        (None, Some(n)) => Some((Base::Feet, n)),
        (place, feet) => {
            say!(
                "NO RESULT: {end:?} is a point from its place: {place:?}, and from its feet: {feet:?}"
            );
            None
        }
    }
}

/// After a put went in: the part is in its place, and each carrier, at rest, is clear of it, on the ground as cut round
/// it, within reach of where it held it, and two radii from the other; one who moved is at most [`CAP`] from the one
/// base its step was from ([`base_used`]), and nothing is shown when that is not known.
fn stepped_clear(
    c: &StandCrew,
    goes: &Goes,
    feet: &[Vec3; 2],
    places: &[Vec3; 2],
    grips: &BTreeMap<Id, Vec3>,
) -> Vec<Vec3> {
    assert_eq!(where_is(&c.w, c.fa).0, Some(goes.node), "in its place");
    let ends = rest(&c.w, &[c.fb, c.bb]);
    let (copy, rules) = served_copy(&c.w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(c.fa).unwrap(), t.handle(c.g).unwrap()).unwrap();
    let town = committed_town(&copy, rules, c.g);
    for (k, (body, end)) in [c.fb, c.bb].iter().zip(&ends).enumerate() {
        let grip = x.point(grips[body]).unwrap();
        say!(
            "carrier {k}: {} µm from the middle, {} µm from its place, {} µm from its hold",
            plan(*end, goes.at),
            plan(*end, places[k]),
            plan(*end, grip)
        );
        assert!(
            !goes.cuts(&c.w, c.fa, *end),
            "carrier {k} is clear: {end:?}"
        );
        assert!(
            town.surfaces[&c.g].holds([end.x, end.z]),
            "carrier {k} is on the ground: {end:?}"
        );
        assert!(plan(*end, grip) <= GRIP_REACH, "carrier {k} reaches");
        // The cap is a step's, from its base: its place, or else where it would stand (its feet, here). A carrier who
        // was clear and stood still took none, however far off its place it stands.
        if *end == feet[k] {
            say!("carrier {k} did not move");
            assert!(
                !goes.cuts(&c.w, c.fa, feet[k]),
                "carrier {k} stood still, so it was clear"
            );
            continue;
        }
        let (from_place, from_feet) = (plan(*end, places[k]), plan(*end, feet[k]));
        let base = base_used(*end, feet[k], places[k], places);
        say!(
            "carrier {k} moved to {end:?}: {from_place} µm from its place (in the cut: {}), {from_feet} µm from its \
             feet {:?}; base: {base:?}",
            goes.cuts(&c.w, c.fa, places[k]),
            feet[k]
        );
        let (from_base, inside) = match base {
            Some((Base::Place, n)) => (from_place, n == 0 || goes.cuts(&c.w, c.fa, places[k])),
            Some((Base::Feet, _)) => (from_feet, goes.cuts(&c.w, c.fa, feet[k])),
            // #7221: off both bases' own lines, a step is on a line turned from one (#7187): the nearer base is its
            // base, and it was in the cut.
            None => match from_place <= from_feet {
                true => (from_place, goes.cuts(&c.w, c.fa, places[k])),
                false => (from_feet, goes.cuts(&c.w, c.fa, feet[k])),
            },
        };
        assert!(
            inside,
            "carrier {k}: a base the rule steps from is in the cut"
        );
        assert!(
            from_base <= CAP,
            "STOP: carrier {k} ended {from_base} µm from its base, at most {CAP}"
        );
    }
    assert!(plan(ends[0], ends[1]) >= WIDTH, "the two are apart");
    close_window(c, "the put");
    ends
}

/// Each carrier walks 1 m further out from `mid`, answered done: nobody is left unable to move.
fn walk_both_off(c: &mut StandCrew, mid: Vec3) {
    let at = rest(&c.w, &[c.fb, c.bb]);
    let g = c.g;
    for (k, p) in at.iter().enumerate() {
        let out = if p.x >= mid.x { M } else { -M };
        let to = v3(p.x + out, 0, p.z);
        c.hands[k].walk_to(g, to);
        let got = socket_end(&mut c.hands[k].s);
        assert_eq!(got.kind, 1, "carrier {k} walks off to {to:?}: {got:?}");
    }
    let off = rest(&c.w, &[c.fb, c.bb]);
    for (k, (a, b)) in at.iter().zip(&off).enumerate() {
        assert!(plan(*a, *b) >= 600_000, "carrier {k} moved: {a:?} to {b:?}");
    }
}

/// [`walk_both_off`] in a window of its own: the world moves nobody meanwhile. Inside another window, that one covers
/// [`walk_both_off`] alone.
fn both_walk_off(c: &mut StandCrew, mid: Vec3) {
    open_window(&c.w);
    walk_both_off(c, mid);
    close_window(c, "as they walked off");
}

/// `v` µm as the engine prints metres: to the millimetre, the rest left off, not rounded.
fn as_printed(v: i64) -> String {
    let sign = if v < 0 { "-" } else { "" };
    format!("{sign}{}.{:03}", v.abs() / M, v.abs() % M / 1000)
}

/// A refusal that names a carrier's place names the one worked out here ([`places_at`]), to the millimetre it is
/// printed to: the engine's own word for its place, so a place that differs fails the test. Which carrier it names.
fn place_as_the_engine_has_it(c: &StandCrew, got: &Got, places: &[Vec3; 2]) -> Option<usize> {
    let (_, said) = got.detail.split_once("its place ")?;
    // Not the front is the back in a crew of two, and only in one.
    let members = tree_members(&c.w, c.crew);
    assert_eq!(members, Some(2), "a crew of two only");
    let k = usize::from(!got.detail.starts_with(&format!("{} ", show(c.fb))));
    let named = show([c.fb, c.bb][k]);
    assert!(
        got.detail.starts_with(&format!("{named} ")),
        "names one of the two: {}",
        got.detail
    );
    let p = places[k];
    let mine = format!("{},{} m", as_printed(p.x), as_printed(p.z));
    say!("PLACE carrier {k}: worked out {p:?}, printed as {mine}");
    assert!(
        said.starts_with(&mine),
        "the engine's place is {said}, not {mine}"
    );
    Some(k)
}

/// Carrier `k` sends the put, up to three times while it is refused; the answer it is left with. A refused put moves
/// nobody (asserted each time), so a refusal three times over is the same put of the same world.
fn put_up_to_three_times(
    c: &mut StandCrew,
    k: usize,
    goes: &Goes,
    feet: &[Vec3; 2],
    places: &[Vec3; 2],
) -> Got {
    let crew = c.crew;
    for round in 1.. {
        open_window(&c.w);
        let got = c.hands[k].act("part:put", crew, goes.params());
        say!("round {round}: carrier {k} puts it: {got:?}");
        place_as_the_engine_has_it(c, &got, places);
        if got.kind == 1 {
            return got;
        }
        let now = rest(&c.w, &[c.fb, c.bb]);
        assert_eq!(now, feet, "a refused put moves nobody");
        close_window(c, "a refused put");
        if round == 3 {
            return got;
        }
    }
    unreachable!("three rounds at most")
}

/// A crew whose carriers took the frame from exactly `half` µm from its middle puts it at a point, carrier `k` sending.
fn point_put(tag: &str, half: i64, k: usize) {
    let (c, span) = short_crew(tag, 2, half, &|_| {}, &mut |_, _| None);
    put_at_the_point(c, span, k);
}

/// A crew whose span needs a step puts its part at a point, carrier `k` sending: it goes in, each one who moved is
/// clear of it, and both walk off.
fn put_at_the_point(mut c: StandCrew, span: i64, k: usize) {
    let goes = Goes::point(c.g);
    let (feet, places) = carried_to(&mut c, span, &goes);
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, k, &goes, &feet, &places);
    assert_eq!(got.kind, 1, "put at the point: {got:?}");
    stepped_clear(&c, &goes, &feet, &places, &held);
    both_walk_off(&mut c, goes.at);
}

/// A span of 1.870000 m, the stuck starts', the front sending.
#[test]
fn step_out_a_short_crews_put_at_a_point_goes_in() {
    point_put("p5612a", 935_000, 0);
    no_window_left_open();
}

/// The same span, the back sending.
#[test]
fn step_out_a_short_crews_put_at_a_point_goes_in_sent_by_the_back() {
    point_put("p5612b", 935_000, 1);
    no_window_left_open();
}

/// A span of 1.844 m, set by walks: a whole millimetre shorter than the shortest take by a client's own `carry grip`
/// so far (1.844619 m of 47). It is not one of those takes.
#[test]
fn step_out_the_shortest_span_seen_goes_in() {
    point_put("p5612c", 922_000, 0);
    no_window_left_open();
}

/// A span of 1.900 m, set by walks: its places are 2 mm inside the cut.
#[test]
fn step_out_a_span_a_few_millimetres_short_goes_in() {
    point_put("p5612d", 950_000, 0);
    no_window_left_open();
}

/// The carpentry kinds, added to a world's entries. A kind is a part only where another kind's link names it (the
/// bent's is its rail's), so the whole family goes in.
fn carpentry(entries: &Path) {
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/carpentry");
    for f in std::fs::read_dir(from).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_some_and(|x| x == "json") {
            std::fs::copy(&p, entries.join(p.file_name().unwrap())).unwrap();
        }
    }
}

/// A part that is not a rack's: the shade's timber bent, whose posts are 1.8 m apart over their outsides, where a
/// frame's are 1.22 m. Its crew takes it from 1.225 m from its middle, inside the ground it cuts, and puts it at a
/// point by the same checks as a frame's crew.
#[test]
fn step_out_a_timber_bents_crew_steps_clear_of_it() {
    let (c, span) = short_crew("p5612n", 2, 1_225_000, &carpentry, &mut |edit, y| {
        let (x, z) = (52 * M, -32 * M);
        let bent = edit(vec![on_ground(y.w, y.rules, "mars:timber_bent", (x, z))])[&1];
        let beside = |d: i64| v3(x + d, 0, z);
        Some((bent, beside(1_350_000), beside(-1_350_000)))
    });
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let kind = t.node(t.handle(c.fa).unwrap()).unwrap().kind().clone();
    assert!(
        kind.as_str().starts_with("mars:timber_bent@"),
        "the crew holds the bent: {kind:?}"
    );
    put_at_the_point(c, span, 0);
    no_window_left_open();
}

/// A crew with its frame's span 1.87 m, and the one place of a holder ([`CRADLE`]) at [`GOAL`].
fn short_crew_and_cradle(tag: &str, souls: u64) -> (StandCrew, i64, Goes) {
    let mut cradle = None;
    let (c, span) = short_crew(
        tag,
        souls,
        935_000,
        &|d| std::fs::write(d.join("yard_cradle.json"), CRADLE).unwrap(),
        &mut |edit, y| {
            cradle = Some(edit(vec![on_ground(y.w, y.rules, "yard:cradle", GOAL)])[&1]);
            None
        },
    );
    let cradle = cradle.unwrap();
    let goes = {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        let (slot, at) =
            slot_points(t, t.handle(cradle).unwrap(), t.handle(c.g).unwrap()).unwrap()[0];
        Goes {
            node: cradle,
            slot: Some(slot),
            at: v3(at.x, 0, at.z),
        }
    };
    (c, span, goes)
}

/// Into a place in its holder's middle (a kind of this test's own, not a rack's), the 1.87 m span.
#[test]
fn step_out_into_a_place_in_its_holders_middle() {
    let (mut c, span, goes) = short_crew_and_cradle("p5612m", 2);
    let (feet, places) = carried_to(&mut c, span, &goes);
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    assert_eq!(got.kind, 1, "put in the middle place: {got:?}");
    stepped_clear(&c, &goes, &feet, &places, &held);
    both_walk_off(&mut c, goes.at);
    no_window_left_open();
}

/// A record, not proof of a way out: the front's way out is blocked (a block's own cut starts 5 mm beyond its place).
/// The put is refused `site.occupied` naming a carrier of the crew, three times, and moves nobody. Then what
/// `carry set-down` does is written down. It is not proven safe (#5612, condition 2), so nothing here says it is.
#[test]
fn step_out_blocked_is_refused_and_moves_nobody() {
    let face = GOAL.0 + 935_000 + 5_000 + 341_000;
    let (mut c, span) = short_crew(
        "p5612w",
        2,
        935_000,
        &|d| std::fs::write(d.join("yard_block.json"), BLOCK).unwrap(),
        &mut |edit, y| {
            let at = (face + 100_000, GOAL.1);
            edit(vec![on_ground(y.w, y.rules, "yard:block", at)]);
            None
        },
    );
    let goes = Goes::point(c.g);
    let (feet, places) = carried_to(&mut c, span, &goes);
    let crew = c.crew;
    for round in 0..3 {
        open_window(&c.w);
        let got = c.hands[0].act("part:put", crew, goes.params());
        say!("round {round}: the front puts it: {got:?}");
        place_as_the_engine_has_it(&c, &got, &places);
        assert_eq!((got.kind, got.reason.as_str()), (2, "site.occupied"));
        assert!(
            got.detail.starts_with(&show(c.fb)) || got.detail.starts_with(&show(c.bb)),
            "names the carrier: {}",
            got.detail
        );
        assert_eq!(rest(&c.w, &[c.fb, c.bb]), feet, "nobody moved");
        close_window(&c, "a refused put");
    }
    let got = c.hands[1].act("carry:set-down", crew, BTreeMap::new());
    say!("not proof of safety: the back's set-down: {got:?}");
    let at = rest(&c.w, &[c.fb, c.bb]);
    let (copy, rules) = served_copy(&c.w);
    let town = committed_town(&copy, rules, c.g);
    for (k, p) in at.iter().enumerate() {
        let holds = town.surfaces[&c.g].holds([p.x, p.z]);
        say!(
            "not proof of safety: carrier {k} at {p:?}; ground built again from the log holds it: {holds}"
        );
    }
    for s in said_of_all(&c.w, &entries_now(&c.w)) {
        say!("not proof of safety: the world said: {}", s.text());
    }
    no_window_left_open();
}

/// A trestle and its rail, kinds of this test's own (not a rack's): two legs 2.5 m apart along z and a rail between
/// them `up` mm up. The rail is lower than a step where it lies, so it has no boxes of its own: the walkers' ground is
/// not cut round it, however high it is seated.
fn trestle(up: i64) -> String {
    format!(
        r#"{{"format": "souls-entry/1", "kind": "yard:trestle", "owner": "thing",
  "slots": {{"rail": {{"admits": "thing", "kinds": ["yard:rail"], "most": 1, "at_mm": [0, {up}, 0]}}}},
  "geometry": {{"under": "open", "bounds_mm": [120, {top}, 2620],
               "solids_mm": [[0, -1250, 60, 60, 0, 0, {top}], [0, 1250, 60, 60, 0, 0, {top}]]}},
  "motion": {{"how": "fixed"}}, "loose": {{"ever": true}}, "text": {{"card": "card"}}, "card": {{"text": "card"}}}}"#,
        top = up + 200
    )
}
const RAIL: &str = r#"{"format": "souls-entry/1", "kind": "yard:rail", "owner": "thing",
  "state": {"hold_crew": {"n": 28, "type": "int", "unit": "count", "default": 2, "audience": {"rule": "everyone"}}},
  "points": {"grip_l": {"role": "grip", "at_mm": [0, 30, -1000]}, "grip_r": {"role": "grip", "at_mm": [0, 30, 1000]}},
  "geometry": {"bounds_mm": [60, 60, 2400]},
  "motion": {"how": "two_hands"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// How far east of the put's middle the near face of what is seated across the front's way out is, µm: 1.230 m. A body
/// at the front's place, 0.935 m out, is 15 mm clear of it, so the crew's own walk reaches its place; one at its first
/// clear point, 0.955 m out, is 5 mm into it.
const NEAR: i64 = 1_230_000;

/// The put of a crew whose front could only step into something in its way: refused as main refuses it, three times
/// over, and nobody moves ([`put_up_to_three_times`]).
fn refused_before_anyone_moves(c: &mut StandCrew, span: i64, what: &str) {
    let goes = Goes::point(c.g);
    let (feet, places) = carried_to(c, span, &goes);
    refused_from(c, &goes, &feet, &places, what);
}

/// [`refused_before_anyone_moves`] for a crew already carried to `goes`, its carriers' `feet` and `places`.
fn refused_from(c: &mut StandCrew, goes: &Goes, feet: &[Vec3; 2], places: &[Vec3; 2], what: &str) {
    let got = put_up_to_three_times(c, 0, goes, feet, places);
    let said = (got.kind, got.reason.as_str());
    assert_eq!(said, (2, "site.occupied"), "{what}: {got:?}");
    // The front, as it alone cannot step here: who is named depends on who cannot, not on who is first.
    let front = format!("{} ", show(c.fb));
    assert!(got.detail.starts_with(&front), "{what}: {got:?}");
    assert_eq!(where_is(&c.w, c.fa).0, Some(c.crew), "{what}: still held");
}

/// A crew (span 1.87 m) whose front's way out is crossed by a rail seated `up` mm up in a trestle beside the point.
fn by_a_rail(tag: &str, up: i64) -> (StandCrew, i64) {
    let mut made = None;
    let entries = |d: &Path| {
        std::fs::write(d.join("yard_trestle.json"), trestle(up)).unwrap();
        std::fs::write(d.join("yard_rail.json"), RAIL).unwrap();
    };
    let (c, span) = short_crew(tag, 2, 935_000, &entries, &mut |edit, y| {
        let at = (GOAL.0 + NEAR + 30_000, GOAL.1);
        let holder = edit(vec![on_ground(y.w, y.rules, "yard:trestle", at)])[&1];
        let slot = {
            let (copy, _) = served_copy(y.w);
            let t = copy.tree();
            let g = t.handle(y.w.ground).unwrap();
            slot_points(t, t.handle(holder).unwrap(), g).unwrap()[0].0
        };
        let rail = edit(vec![in_slot(1, y.rules, "yard:rail", holder, slot)])[&1];
        made = Some((holder, rail));
        None
    });
    let (holder, rail) = made.unwrap();
    assert_eq!(where_is(&c.w, rail).0, Some(holder), "SETUP: the rail");
    (c, span)
}

/// A rail seated 0.7 m up in a trestle (not a rack) crosses the front's way out: refused before anyone moves. The
/// walkers' ground is not cut round it, so only the put's own box check sees it.
#[test]
fn step_out_never_through_a_rail_seated_in_a_trestle() {
    let (mut c, span) = by_a_rail("p5612r", 700);
    refused_before_anyone_moves(&mut c, span, "a rail 0.7 m up");
    no_window_left_open();
}

/// The same rail seated 1.9 m up, high enough to walk under, is in nobody's way: the put goes in.
#[test]
fn step_out_under_a_rail_high_enough_to_walk_under() {
    let (mut c, span) = by_a_rail("p5612h", 1_900);
    let goes = Goes::point(c.g);
    let (feet, places) = carried_to(&mut c, span, &goes);
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    assert_eq!(got.kind, 1, "put under the rail: {got:?}");
    stepped_clear(&c, &goes, &feet, &places, &held);
    no_window_left_open();
}

/// The beams of the bay beside the point (the low ones 0.25 m up, the high ones 0.86 m) cross the front's way out:
/// refused before anyone moves. A beam has no boxes of its own either, and the put is at a point, not into that bay.
#[test]
fn step_out_never_through_a_beam_of_the_next_bay() {
    let (mut c, span) = short_crew("p5612k", 2, 935_000, &|_| {}, &mut |edit, y| {
        // The near beams' line is 572 mm west of the bay's middle, and a beam is 51 mm wide.
        let at = (GOAL.0 + NEAR + 25_500 + 572_000, GOAL.1);
        let bay = edit(vec![on_ground(y.w, y.rules, "mars:rack_bay", at)])[&1];
        // One batch, frames first: a frame alone stands held by nobody.
        let parts = [
            ("mars:rack_upright", "upright_a"),
            ("mars:rack_upright", "upright_b"),
            ("mars:rack_beam", "beam_low_l"),
            ("mars:rack_beam", "beam_low_r"),
            ("mars:rack_beam", "beam_high_l"),
            ("mars:rack_beam", "beam_high_r"),
        ];
        let ops = parts
            .iter()
            .enumerate()
            .map(|(k, (kind, slot))| in_slot(k as u64 + 1, y.rules, kind, bay, y.slots[*slot]))
            .collect();
        edit(ops);
        None
    });
    refused_before_anyone_moves(&mut c, span, "the next bay's beams");
    no_window_left_open();
}

/// A crew (span 1.87 m) and a third Soul, not of the crew, sent to `out` µm beyond the front's first clear point.
fn with_a_third(tag: &str, out: i64) -> (StandCrew, i64) {
    let (mut c, span) = short_crew(tag, 3, 935_000, &|_| {}, &mut |_, _| None);
    third_at(&mut c, out);
    (c, span)
}

/// The third Soul walks to `out` beyond the front's first clear point, from 3 m further out.
fn third_at(c: &mut StandCrew, out: i64) {
    let g = c.g;
    for x in [out + 3 * M, out] {
        c.hands[2].walk_to(g, v3(GOAL.0 + 955_000 + x, 0, GOAL.1));
        let got = socket_end(&mut c.hands[2].s);
        assert_eq!(got.kind, 1, "SETUP: the third Soul: {got:?}");
    }
}

/// A Soul not of the crew stands where the front would step: refused before anyone moves. It walks away, and the same
/// put goes in.
#[test]
fn step_out_never_onto_another_soul() {
    let (mut c, span) = short_crew("p5612o", 3, 935_000, &|_| {}, &mut |_, _| None);
    // The crew is carried to the point first: a Soul at rest there before it would keep its body's room from the
    // front's place (#5605), and the front would not stand inside the cut.
    let goes = Goes::point(c.g);
    let (feet, places) = carried_to(&mut c, span, &goes);
    third_at(&mut c, 450_000);
    let third = body_of(&c.w, c.w.souls[2]);
    let at = rest(&c.w, &[third])[0];
    let off = plan(at, v3(GOAL.0 + 955_000, 0, GOAL.1));
    say!("the third Soul is {off} µm from the front's first clear point");
    assert!(off < WIDTH, "SETUP: in the front's way");
    refused_from(&mut c, &goes, &feet, &places, "a Soul in the way");
    assert_eq!(rest(&c.w, &[third])[0], at, "nor does the third Soul move");
    let g = c.g;
    c.hands[2].walk_to(g, v3(at.x + 3 * M, 0, at.z));
    let got = socket_end(&mut c.hands[2].s);
    assert_eq!(got.kind, 1, "the third Soul walks away: {got:?}");
    rest(&c.w, &[third]);
    let goes = Goes::point(c.g);
    let feet = rest(&c.w, &[c.fb, c.bb]);
    let feet = [feet[0], feet[1]];
    let places = places_at(&c, span, &goes);
    let held = grips(&c);
    let crew = c.crew;
    open_window(&c.w);
    let got = c.hands[0].act("part:put", crew, goes.params());
    say!("the same put, the way clear: {got:?}");
    place_as_the_engine_has_it(&c, &got, &places);
    assert_eq!(got.kind, 1, "the same put: {got:?}");
    stepped_clear(&c, &goes, &feet, &places, &held);
    no_window_left_open();
}

/// A Soul standing about 2 m beyond the front's new point is in nobody's way: the put goes in, and it stays there.
#[test]
fn step_out_past_a_soul_standing_two_metres_off() {
    let (mut c, span) = with_a_third("p5612f", 2 * M);
    let third = body_of(&c.w, c.w.souls[2]);
    let at = rest(&c.w, &[third])[0];
    let goes = Goes::point(c.g);
    let (feet, places) = carried_to(&mut c, span, &goes);
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    assert_eq!(got.kind, 1, "put with a Soul 2 m off: {got:?}");
    stepped_clear(&c, &goes, &feet, &places, &held);
    assert_eq!(rest(&c.w, &[third])[0], at, "the third Soul stays");
    no_window_left_open();
}

/// Where the third Soul gets to when it is sent to `to`: the walk's end, and how far it stands from `to`, at rest, µm.
fn sent(c: &mut StandCrew, to: Vec3) -> (Got, i64) {
    let g = c.g;
    c.hands[2].walk_to(g, to);
    let got = socket_end(&mut c.hands[2].s);
    let third = body_of(&c.w, c.w.souls[2]);
    let at = rest(&c.w, &[third])[0];
    (got, plan(at, to))
}

/// How near another body may be to a point the third Soul is sent to, µm, for its walk to say how the ground is there:
/// two bodies' radii and 0.14 m, which a granted standing spot keeps, and 0.1 m to spare.
const NOBODY_NEAR: i64 = WIDTH + 240_000;

/// Every Soul's body and how far it is from `to`, said; no body but the third Soul's is within [`NOBODY_NEAR`] of it,
/// or the test stops: a walk stopped there could be stopped by a body.
fn nobody_near(c: &StandCrew, to: Vec3, what: &str) {
    for k in 0..c.hands.len() {
        let body = body_of(&c.w, c.w.souls[k]);
        let at = rest(&c.w, &[body])[0];
        let off = plan(at, to);
        say!("{what}: Soul {k}'s body is at {at:?}, {off} µm from {to:?}");
        assert!(
            k == 2 || off >= NOBODY_NEAR,
            "SETUP: {what}: Soul {k} is {off} µm from the point, near enough to be in the way"
        );
    }
}

/// The third Soul walks to exactly `to` (whole millimetres), coming to it along x from `side` (1 east, -1 west): 0.3 m
/// off first, then legs of one tick each ([`pair_exactly`]), so it ends on the point itself and not up to 50 mm short.
/// How far from it it stands, and the last walk's answer.
fn third_exactly(c: &mut StandCrew, to: Vec3, side: i64) -> (Got, i64) {
    let third = body_of(&c.w, c.w.souls[2]);
    let (got, off) = sent(c, v3(to.x + side * 300_000, 0, to.z));
    say!("the third Soul, 0.3 m off {to:?}: {off} µm off that, {got:?}");
    assert!(got.kind == 1 && off <= 60_000, "0.3 m off the point");
    let from = rest(&c.w, &[third])[0];
    let legs = plan(from, to) / 65_000 + 1;
    let mut last = (got, 0);
    for n in 1..=legs {
        let at = |a: i64, b: i64| (a + (b - a) * n / legs + 500).div_euclid(1000) * 1000;
        last = sent(c, v3(at(from.x, to.x), 0, at(from.z, to.z)));
        if last.0.kind != 1 {
            break;
        }
    }
    let at = rest(&c.w, &[third])[0];
    (last.0, plan(at, to))
}

/// Whether the running world's own ground is cut round the part a put has just put down, asked by a third Soul's walks
/// (a town built again from the log could differ, #5583): sent to the middle of where the frame's east post goes and to a control
/// 1.5 m beside it, it reaches both before the put, and after it the control alone. The walks say how the ground is
/// at those two points only, not where the carriers stand, and the third Soul never comes near them. Without this, that
/// the world walked nobody out after the put says nothing: it only looks at its bodies when their ground is cut again.
fn cut_again_after_the_put(c: &mut StandCrew, span: i64, goes: &Goes, what: &str) {
    // A post is 76 mm square, its middle 0.572 m from the frame's, and the ground is cut 341 mm round it: the nearest
    // ground a body stands on is then 379 mm from the post's middle, so no walk ends within its own 50 mm of it.
    let post = v3(goes.at.x + 572_000, 0, goes.at.z);
    let control = v3(post.x, 0, goes.at.z + 1_500_000);
    let away = v3(post.x, 0, goes.at.z + 3 * M);
    for (to, name) in [(post, "the post"), (control, "the control")] {
        let (got, off) = sent(c, to);
        say!("{what}, before the put: sent to {name} {to:?}: {off} µm off, {got:?}");
        assert!(
            got.kind == 1 && off <= 60_000,
            "SETUP: {name} is reached before"
        );
    }
    let (got, off) = sent(c, away);
    assert!(got.kind == 1 && off <= 60_000, "SETUP: away again: {got:?}");
    let (feet, places) = carried_to(c, span, goes);
    let held = grips(c);
    let got = put_up_to_three_times(c, 0, goes, &feet, &places);
    assert_eq!(got.kind, 1, "{what}: {got:?}");
    let ends = stepped_clear(c, goes, &feet, &places, &held);
    open_window(&c.w);
    let (got, off) = sent(c, control);
    say!("{what}, after the put: sent to the control: {off} µm off, {got:?}");
    assert!(
        got.kind == 1 && off <= 60_000,
        "the control is reached after"
    );
    let (got, off) = sent(c, post);
    say!("{what}, after the put: sent to the post: {off} µm off, {got:?}");
    assert!(
        off >= 370_000,
        "{what}: the running ground is not cut round the part: the third Soul got to {off} µm from the post's middle"
    );
    // A stop short of the post can be the ground's or a body's: the carriers stood beside it. With each gone at least
    // 0.6 m further off (a 1 m walk was sent), it is still stopped, and reaches the control again.
    let crew = c.crew;
    for k in 0..2 {
        let got = c.hands[k].act("activity:leave", crew, BTreeMap::new());
        say!("{what}: carrier {k} leaves the crew: {got:?}");
    }
    walk_both_off(c, goes.at);
    nobody_near(c, control, "the control");
    nobody_near(c, post, "the post");
    let (got, off) = sent(c, control);
    say!("{what}, the crew gone: sent to the control: {off} µm off, {got:?}");
    assert!(got.kind == 1 && off <= 60_000, "the control, the crew gone");
    let (got, off) = sent(c, post);
    say!("{what}, the crew gone: sent to the post: {off} µm off, {got:?}");
    assert!(
        off >= 370_000,
        "{what}: with the crew gone, the third Soul got to {off} µm from the post's middle: it was not the ground"
    );
    // Each carrier's own point at the put's end, on the same running ground, with nobody near: the third Soul stands on
    // it exactly (to the whole millimetre, rounded outward). This says the ground holds a body there now. It is not a
    // reading of the ground while the carrier stood there. Beside each, a control 0.3 m further out.
    for (k, end) in ends.iter().enumerate() {
        let side = if end.x >= goes.at.x { 1 } else { -1 };
        let whole = |v: i64| v.div_euclid(1000) * 1000;
        let out = if side == 1 {
            whole(end.x + 999)
        } else {
            whole(end.x)
        };
        let to = v3(out, 0, (end.z + 500).div_euclid(1000) * 1000);
        let far = v3(to.x + side * 300_000, 0, to.z);
        nobody_near(c, to, "a carrier's point");
        let (got, off) = sent(c, far);
        say!("{what}: the control beside carrier {k}'s point: {off} µm off, {got:?}");
        assert!(got.kind == 1 && off <= 60_000, "the control beside it");
        let (got, off) = third_exactly(c, to, side);
        say!(
            "{what}: carrier {k} ended at {end:?}; the third Soul sent to {to:?}, {} µm from it: {off} µm off, {got:?}",
            plan(to, *end)
        );
        assert!(
            got.kind == 1 && off <= 2,
            "{what}: STOP: the third Soul cannot stand where carrier {k} ended, with nobody near"
        );
        // 2 m out: each carrier stands about 1 m off its own end, so a point 1 m out lies within a body of it, and the
        // walk ends beside it (#5605).
        let (got, off) = sent(c, v3(far.x + side * 2 * M, 0, far.z));
        assert!(
            got.kind == 1 && off <= 60_000,
            "away again: {off} µm off, {got:?}"
        );
    }
    close_window(
        c,
        "from the put to the end of the running ground's readings",
    );
}

/// The ground is cut again after a put at a point, in the running world itself.
#[test]
fn step_out_the_running_ground_is_cut_again_after_a_put_at_a_point() {
    let (mut c, span) = short_crew("p5612g", 3, 935_000, &|_| {}, &mut |_, _| None);
    let goes = Goes::point(c.g);
    cut_again_after_the_put(&mut c, span, &goes, "a put at a point");
    no_window_left_open();
}

/// And after a put into a place (a kind of this test's own, not a rack's).
#[test]
fn step_out_the_running_ground_is_cut_again_after_a_put_into_a_place() {
    let (mut c, span, goes) = short_crew_and_cradle("p5612j", 3);
    cut_again_after_the_put(&mut c, span, &goes, "a put into a place");
    no_window_left_open();
}

/// How far out along its line (east and west of the put's middle) and off it each carrier stands, µm.
fn say_where(c: &StandCrew, goes: &Goes, what: &str) -> Vec<Vec3> {
    let at = rest(&c.w, &[c.fb, c.bb]);
    for (who, p) in ["front", "back"].iter().zip(&at) {
        say!(
            "{what}: the {who} at {p:?}: {} µm out along the line, {} µm off it",
            (p.x - goes.at.x).abs(),
            p.z - goes.at.z
        );
    }
    at
}

/// A carrier at exactly 951.000 mm on clean ground: the span is 1.902 m, so the front's place, and where the crew is led
/// to ([`led_exactly`]), is 951 mm out, a millimetre inside the cut as the put judges it. Nothing has stood at the point before, shown by the
/// third Soul, who walks to where the post goes. The put goes in, the front stepped clear.
#[test]
fn step_out_from_951_mm_on_clean_ground() {
    let (mut c, span) = short_crew("p5612x", 3, 951_000, &|_| {}, &mut |_, _| None);
    let goes = Goes::point(c.g);
    let post = v3(goes.at.x + 572_000, 0, goes.at.z);
    let (got, off) = sent(&mut c, post);
    say!("before the put, the third Soul sent to the post: {off} µm off, {got:?}");
    assert!(got.kind == 1 && off <= 60_000, "SETUP: no cut there before");
    let (got, off) = sent(&mut c, v3(post.x, 0, goes.at.z + 3 * M));
    assert!(got.kind == 1 && off <= 60_000, "SETUP: away again: {got:?}");
    carried_to(&mut c, span, &goes);
    led_exactly(&mut c, span, v3(goes.at.x + span / 2, 0, goes.at.z));
    let at = say_where(&c, &goes, "at the put, clean ground");
    let out = plan(at[0], goes.at);
    assert!(
        (out - 951_000).abs() <= 2 && goes.cuts(&c.w, c.fa, at[0]),
        "SETUP: the front at 951 mm, inside the cut: {out} µm"
    );
    let (feet, places) = ([at[0], at[1]], places_at(&c, span, &goes));
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    assert_eq!(
        got.kind, 1,
        "put from 951 mm, the set-in and the commit: {got:?}"
    );
    stepped_clear(&c, &goes, &feet, &places, &held);
    both_walk_off(&mut c, goes.at);
    no_window_left_open();
}

/// The frame carried home to the stand it was taken from, whose place the running ground is still cut round (a take is
/// not written to the walkers' map, #5583): shown by the third Soul, who cannot get to where its post stood while the
/// frame is in the crew's hands. The stored span (1.87 m) has its places inside the cut, and not to be walked to, so a
/// carrier is stopped at the old cut's edge, 951 mm out. What the put does from there is this test's finding: it goes in
/// with each carrier stepped clear and on the ground, or it fails here with its whole refusal, and nothing is loosened.
#[test]
fn step_out_home_to_its_stand_from_its_old_cuts_edge() {
    let (mut c, span) = short_crew("p5612y", 3, 935_000, &|_| {}, &mut |_, _| None);
    let goes = {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        let (stand, g) = (t.handle(c.stand).unwrap(), t.handle(c.g).unwrap());
        let held: Vec<u64> = t
            .children(stand)
            .unwrap()
            .iter()
            .filter_map(|h| t.node(*h).unwrap().slot())
            .collect();
        let points = slot_points(t, stand, g).unwrap();
        say!("the stand's places: {points:?}; filled just before the put: {held:?}");
        let (slot, at) = *points.iter().find(|(k, _)| !held.contains(k)).unwrap();
        Goes {
            node: c.stand,
            slot: Some(slot),
            at: v3(at.x, 0, at.z),
        }
    };
    let post = v3(goes.at.x + 572_000, 0, goes.at.z);
    let (got, off) = sent(&mut c, v3(post.x, 0, post.z - 2 * M));
    say!("the third Soul, 2 m south of where the post stood: {off} µm off, {got:?}");
    nobody_near(&c, post, "where the post stood");
    let (got, off) = sent(&mut c, post);
    say!("the frame in hand, the third Soul sent to where its post stood: {off} µm off, {got:?}");
    assert!(
        off >= 300_000,
        "SETUP: its old cut is still in the running ground"
    );
    let (got, off) = sent(&mut c, v3(goes.at.x, 0, goes.at.z - 3_500_000));
    assert!(got.kind == 1 && off <= 60_000, "SETUP: away again: {got:?}");
    // In from the frame's outer side, as a crew brings one home.
    for to in [
        v3(goes.at.x + span / 2, 0, goes.at.z - FRAME_OUT),
        v3(goes.at.x + span / 2, 0, goes.at.z),
    ] {
        let (end, _) = c.led(to, span);
        say!("the crew's walk home to {to:?}: {end:?}");
    }
    let feet = say_where(&c, &goes, "at the put, home");
    let feet = [feet[0], feet[1]];
    let places = places_at(&c, span, &goes);
    for (who, (f, p)) in ["front", "back"].iter().zip(feet.iter().zip(&places)) {
        say!(
            "the {who}: feet in the cut: {}; its place {p:?}, {} µm out, in the cut: {}",
            goes.cuts(&c.w, c.fa, *f),
            plan(*p, goes.at),
            goes.cuts(&c.w, c.fa, *p)
        );
    }
    assert!(
        feet.iter().any(|f| (f.x - goes.at.x).abs() == 951_000),
        "SETUP: a carrier is stopped 951 mm out along the line"
    );
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    assert_eq!(got.kind, 1, "put home, the set-in and the commit: {got:?}");
    stepped_clear(&c, &goes, &feet, &places, &held);
    no_window_left_open();
}

/// What the client's own code sends for `req` (`step_out_client.mjs`), asked as the Soul whose body is `me`, the crew's
/// front and back where the running world has them now ([`rest`]): each verb and its parameters.
fn client_sends(
    c: &StandCrew,
    ends: [Id; 2],
    me: Id,
    req: &str,
) -> Vec<(String, BTreeMap<u64, Value>)> {
    use replica::world_model::plain;
    use std::fmt::Write as _;
    let full = |id: Id| format!("{:032x}-{}", id.scope().0[0], id.counter());
    let at = rest(&c.w, &ends);
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let g = t.handle(c.g).unwrap();
    let mut rows = String::new();
    let mut row = |id: Id, parent: Id, slot: Option<u64>, kind: &str, p: Vec3, q: [f64; 2]| {
        let (id, parent) = (full(id), full(parent));
        let slot = slot.map_or("null".into(), |s| s.to_string());
        let comma = if rows.is_empty() { "" } else { "," };
        let _ = write!(
            rows,
            "{comma}{{\"id\":\"{id}\",\"parent\":\"{parent}\",\"slot\":{slot},\"kind\":\"{kind}\",\
             \"pos\":[{},{},{}],\"rot\":[{},0,{},0]}}",
            p.x, p.y, p.z, q[0], q[1]
        );
    };
    let one = f64::from(1 << 30);
    let mut stack: Vec<_> = t.children(g).unwrap().iter().map(|h| (*h, c.g)).collect();
    while let Some((h, parent)) = stack.pop() {
        let n = t.node(h).unwrap();
        stack.extend(t.children(h).unwrap().iter().map(|k| (*k, n.id())));
        if ends.contains(&n.id()) {
            continue;
        }
        let Ok(x) = xform_to(t, h, g) else { continue };
        let ax = x.rot.rotate(Vec3::new(1 << 20, 0, 0)).unwrap();
        let half = -(ax.z as f64).atan2(ax.x as f64) / 2.0;
        let turn = [half.cos() * one, half.sin() * one];
        row(
            n.id(),
            parent,
            n.slot(),
            plain(n.kind().as_str()),
            x.pos,
            turn,
        );
    }
    for (id, p) in ends.iter().zip(&at) {
        row(*id, c.g, None, "humanoid", *p, [one, 0.0]);
    }
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut kinds = Vec::new();
    for f in std::fs::read_dir(base.join("../../../content/kinds/construction")).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_some_and(|e| e == "json") {
            let text = std::fs::read_to_string(&p).unwrap();
            let j = json::parse(&text).unwrap();
            if let Some(k) = j.get("kind").and_then(json::Value::str) {
                kinds.push(format!("\"{k}\":{text}"));
            }
        }
    }
    let snap = format!(
        "{{\"ground\":\"{}\",\"me\":\"{}\",\"held\":\"{}\",\"ends\":[\"{}\",\"{}\"],\"req\":{req},\
         \"rows\":[{rows}],\"kinds\":{{{}}}}}",
        full(c.g),
        full(me),
        full(c.fa),
        full(ends[0]),
        full(ends[1]),
        kinds.join(",")
    );
    let mut child = Command::new("node")
        .arg(base.join("tests/edit_served/step_out_client.mjs"))
        .arg(base.join("../../client/src/carry/carry.mjs"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("node");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(snap.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    let j = json::parse(text.trim()).unwrap_or_else(|e| panic!("the client's code: {e:?}: {text}"));
    let Some(json::Value::Arr(sends)) = j.get("sends") else {
        panic!("the client's code refuses {req}: {text}");
    };
    let whole = |v: &json::Value| match v {
        json::Value::Int(i) => i64::try_from(*i).unwrap(),
        v => v.to_json().parse::<f64>().unwrap().round() as i64,
    };
    let named = [c.g, c.crew, c.fa];
    let value = |v: &json::Value| match v {
        json::Value::Arr(a) => Value::Array(a.iter().map(|n| int(whole(n))).collect()),
        // An id: the ground's, or its crew's on a crew's walk (#5373).
        json::Value::Str(s) => named
            .iter()
            .find(|id| full(**id) == *s)
            .unwrap_or_else(|| panic!("{req} names {s}"))
            .to_value(),
        v => panic!("a parameter {v:?}"),
    };
    let sends: Vec<_> = sends
        .iter()
        .map(|s| {
            let params = s.get("params").and_then(json::Value::obj).unwrap_or(&[]);
            let of = |(k, v): &(String, json::Value)| (k.parse().unwrap(), value(v));
            let verb = s.get("verb").and_then(json::Value::str).unwrap();
            (verb.to_owned(), params.iter().map(of).collect())
        })
        .collect();
    say!("the client, {req}: {sends:?}");
    sends
}

/// How many times the crew takes its frame by the client's own `carry grip` in [`step_out_real_grips_short_spans_go_in`],
/// set before it was first run; every one is said, whatever came of it.
const GRIPS: usize = 64;

/// Test 5 of #5612's design: real spans. First a known case, through a real take: the two stand at points that are
/// known exactly, take the frame, and a put whose way out is blocked is refused, naming where the carrier stands and its
/// place: both are what the reads here say, to the millimetre the engine prints, or nothing is counted. Then
/// [`GRIPS`] takes, each by the client's own `carry grip` walks (its code's, not the whole client's), in one world, the
/// carriers sent to starts 1.6 to 3.2 m off on sides that change. Each span is said. One whose put needs the step (a
/// carrier's feet and its real place, as the engine works it out, both in the cut by the engine's own check) is
/// counted: its frame is carried by the client's `carry to` to a point no part has rested at, and put there, the front
/// and the back sending in turn, at that point and `here` in turn. It goes in at the first ask, each carrier clear and
/// on the ground, at most the cap from its place. A walk or a take refused is an attempt, said and never sent again.
#[test]
#[ignore = "nightly: 64 takes by the client's own grips, about 15 min; nightly runs it"]
fn step_out_real_grips_short_spans_go_in() {
    let face = GOAL.0 + 935_000 + 5_000 + 341_000;
    let (mut c, span) = short_crew(
        "p5612v",
        2,
        935_000,
        &|d| std::fs::write(d.join("yard_block.json"), BLOCK).unwrap(),
        &mut |edit, y| {
            let at = (face + 100_000, GOAL.1);
            edit(vec![on_ground(y.w, y.rules, "yard:block", at)]);
            None
        },
    );
    let crew = c.crew;
    let ends = [c.fb, c.bb];
    // The known case. [`short_crew`] has put the two at exact points, so the span is known, and checks they are there.
    assert_eq!(span, 1_870_000, "KNOWN CASE: the span at the take");
    let known = Goes::point(c.g);
    let (feet, places) = carried_to(&mut c, span, &known);
    open_window(&c.w);
    let got = c.hands[0].act("part:put", crew, known.params());
    say!("KNOWN CASE: the put: {got:?}");
    close_window(&c, "KNOWN CASE");
    let k = place_as_the_engine_has_it(&c, &got, &places).expect("KNOWN CASE: a place");
    let at = format!("(at {},{} m;", as_printed(feet[k].x), as_printed(feet[k].z));
    assert!(
        got.detail.contains(&at),
        "KNOWN CASE: the reads have carrier {k} {at} the engine does not: {}",
        got.detail
    );
    say!("KNOWN CASE: carrier {k}'s place and where it stands, both as the engine prints them");

    // Where a counted frame is put, each used once, and where it is set down to be taken from next.
    let goals = (0..12).map(|n| v3((53 + 3 * (n % 4)) * M, 0, -(29 + 3 * (n / 4)) * M));
    let mut goals = goals.collect::<Vec<_>>().into_iter();
    let yard = v3(YARD.0, 0, YARD.1);
    let full = |id: Id| format!("{:032x}-{}", id.scope().0[0], id.counter());
    let (mut spans, mut short, mut clear) = (Vec::new(), 0, 0);
    let mut counted: BTreeMap<(usize, bool), u32> = BTreeMap::new();
    let g = c.g;
    let part = c.fa;
    // The client's `carry to` sends its front's walk; from each place it is asked again until it has got there.
    let carry_to = |c: &mut StandCrew, to: Vec3| {
        let req = format!(
            "{{\"do\":\"to\",\"crew\":\"{}\",\"where\":\"{:.3},{:.3}\",\"clear\":false}}",
            full(crew),
            to.x as f64 / 1e6,
            to.z as f64 / 1e6
        );
        for (verb, p) in client_sends(c, ends, ends[0], &req) {
            let got = c.hands[0].act(&verb, g, p);
            say!("carry to {to:?}: {got:?}");
            if got.kind != 1 {
                return false;
            }
        }
        true
    };
    assert!(carry_to(&mut c, yard), "SETUP: back to the yard");
    let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "SETUP: set down: {got:?}");
    let mut began = Vec::new();
    for n in 0..GRIPS {
        began.push((n, last_entry(&entries_now(&c.w))));
        let mid = where_is(&c.w, part).2;
        let far = 1.6e6 + 0.4e6 * (n % 5) as f64;
        let start = |k: usize, more: f64| {
            let a = std::f64::consts::TAU * k as f64 / 8.0 + more;
            v3(
                mid.x + (far * a.cos()) as i64,
                0,
                mid.z + (far * a.sin()) as i64,
            )
        };
        let starts = [
            start(n, 0.1 * n as f64),
            start(n + 3 + n / 8, 0.07 * n as f64),
        ];
        for (k, to) in starts.iter().enumerate() {
            c.hands[k].walk_to(g, *to);
            let got = socket_end(&mut c.hands[k].s);
            if got.kind != 1 {
                say!("ATTEMPT {n}: carrier {k}'s walk to its start: {got:?}");
            }
        }
        let mut refused = false;
        for (k, end) in ["front", "back"].iter().enumerate() {
            let req = format!(
                "{{\"do\":\"grip\",\"thing\":\"{}\",\"end\":\"{end}\"}}",
                full(part)
            );
            for (verb, p) in client_sends(&c, ends, ends[k], &req) {
                let got = c.hands[k].act(&verb, g, p);
                if got.kind != 1 {
                    say!("ATTEMPT {n}: carry grip {end} refused, not sent again: {got:?}");
                    refused = true;
                }
            }
        }
        if refused {
            say!("ATTEMPT {n}: no take");
            continue;
        }
        let stood = rest(&c.w, &ends);
        let span = plan(stood[0], stood[1]);
        let got = c.hands[0].act("part:take", crew, BTreeMap::from([(1, part.to_value())]));
        if got.kind != 1 {
            say!("ATTEMPT {n}: span {span} µm, the take refused, not sent again: {got:?}");
            continue;
        }
        spans.push(span);
        let goal = goals.next();
        // A frame's two places are both clear from twice 952.001 mm. Only a shorter span's put can need the step.
        if span >= 1_904_002 || goal.is_none() {
            let why = if goal.is_some() {
                "wide"
            } else {
                "no fresh point left"
            };
            say!("ATTEMPT {n}: span {span} µm, not put: {why}");
            if let (Some(p), true) = (goal, span >= 1_904_002) {
                goals = std::iter::once(p)
                    .chain(goals)
                    .collect::<Vec<_>>()
                    .into_iter();
            }
        } else if let Some(goal) = goal {
            short += 1;
            // The sender and the form of put with the fewest counted so far.
            let forms = [(0, false), (1, false), (0, true), (1, true)];
            let (k, here) = forms
                .into_iter()
                .min_by_key(|f| counted.get(f).copied().unwrap_or(0))
                .unwrap();
            let what = format!(
                "ATTEMPT {n}: span {span} µm, SHORT, the {} sends, {}",
                ["front", "back"][k],
                if here { "here" } else { "a point" }
            );
            assert!(carry_to(&mut c, goal), "{what}: carried to a fresh point");
            let feet = rest(&c.w, &ends);
            let feet = [feet[0], feet[1]];
            let mut goes = Goes {
                node: g,
                slot: None,
                at: goal,
            };
            let mut params = goes.params();
            if here {
                let req = format!(
                    "{{\"kind\":\"part\",\"do\":\"put\",\"crew\":\"{}\",\"into\":\"here\"}}",
                    full(crew)
                );
                let sends = client_sends(&c, ends, ends[k], &req);
                assert_eq!(sends.len(), 1, "{what}: one put");
                assert_eq!(sends[0].0, "part:put", "{what}");
                params = sends[0].1.clone();
                let Some(Value::Array(p)) = params.get(&3) else {
                    panic!("{what}: `here` is a point: {params:?}");
                };
                let um = |v: &Value| match v {
                    Value::Uint(n) => i64::try_from(*n).unwrap(),
                    Value::Nint(n) => -1 - i64::try_from(*n).unwrap(),
                    v => panic!("{v:?}"),
                };
                goes.at = v3(um(&p[0]), 0, um(&p[2]));
            }
            let places = places_at(&c, span, &goes);
            let cut = |p: Vec3| goes.cuts(&c.w, part, p);
            let needs: Vec<bool> = (0..2).map(|k| cut(feet[k]) && cut(places[k])).collect();
            for k in 0..2 {
                say!(
                    "{what}: carrier {k}: feet {:?}, {} µm out, in the cut: {}; its place {:?}, {} µm out, in the cut: {}",
                    feet[k],
                    plan(feet[k], goes.at),
                    cut(feet[k]),
                    places[k],
                    plan(places[k], goes.at),
                    cut(places[k])
                );
            }
            let held = grips(&c);
            open_window(&c.w);
            let got = c.hands[k].act("part:put", crew, params);
            say!("{what}: {got:?}");
            place_as_the_engine_has_it(&c, &got, &places);
            assert_eq!(got.kind, 1, "{what}: put at the first ask: {got:?}");
            stepped_clear(&c, &goes, &feet, &places, &held);
            if needs.contains(&true) {
                *counted.entry((k, here)).or_default() += 1;
                say!("{what}: COUNTED");
            } else {
                clear += 1;
                say!("{what}: not counted: each carrier's feet or place happened to be clear");
            }
            // Taken up again from where it is, and off to the yard, for the next take.
            for (k, end) in ["front", "back"].iter().enumerate() {
                let req = format!(
                    "{{\"do\":\"grip\",\"thing\":\"{}\",\"end\":\"{end}\"}}",
                    full(part)
                );
                for (verb, p) in client_sends(&c, ends, ends[k], &req) {
                    let got = c.hands[k].act(&verb, g, p);
                    assert_eq!(got.kind, 1, "{what}: up again: {got:?}");
                }
            }
            let got = c.hands[0].act("part:take", crew, BTreeMap::from([(1, part.to_value())]));
            assert_eq!(got.kind, 1, "{what}: taken up again: {got:?}");
            assert!(carry_to(&mut c, yard), "{what}: back to the yard");
        }
        let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "ATTEMPT {n}: set down: {got:?}");
    }
    // No counted put's window has a move in it ([`close_window`]). The rest of the takes are not claimed free of them.
    for s in said_of_all(&c.w, &entries_now(&c.w)) {
        let attempt = began.iter().rev().find(|(_, from)| s.sequence > *from);
        let attempt = attempt.map_or("the setup".to_owned(), |(n, _)| format!("attempt {n}"));
        say!("THE WORLD SAID, in {attempt}: {}", s.text());
    }
    say!(
        "RESULT: {GRIPS} attempts, {} takes, spans {spans:?}; {short} short and put, {clear} of them not needing the \
         step; counted by (sender, here): {counted:?}",
        spans.len()
    );
    for f in [(0, false), (1, false), (0, true), (1, true)] {
        if !counted.contains_key(&f) {
            say!(
                "NOT SHOWN: the {} sending, {}",
                ["front", "back"][f.0],
                if f.1 { "here" } else { "at a point" }
            );
        }
    }
    assert!(
        !counted.is_empty(),
        "no real short span whose put needed the step in {GRIPS} attempts: not shown"
    );
    no_window_left_open();
}

/// Every `souls:asleep` the world has said of `body` (its wind-down's own record, B16).
fn asleep(w: &Seeded, body: Id) -> bool {
    entries_now(w)
        .iter()
        .filter(|e| e.envelope.node == body)
        .flat_map(|e| e.events.iter().flatten())
        .any(|ev| ev.name.as_str() == "souls:asleep")
}

/// Every row of body `body` in the log, in order: where it is, and whether it lies.
fn rows_of(w: &Seeded, body: Id) -> Vec<(Vec3, bool)> {
    let mut out = Vec::new();
    for r in sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
    {
        if sim::recorder::is_input(&r) {
            continue;
        }
        let p = replica::effects::Part::read(&r).unwrap();
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, stance) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == body {
                    let lies = stance == Some(sim::controller::Stance::Lie);
                    out.push((pose.position, lies));
                }
            }
        }
    }
    out
}

/// Whether body `body`'s last row says it lies.
fn lies(w: &Seeded, body: Id) -> bool {
    rows_of(w, body).last().is_some_and(|r| r.1)
}

/// A third Soul goes to sleep on open ground by the world's own wind-down (its clocks shortened: 40 s after its last act
/// it sets off for a place to sleep, and 3 s in, it lies down where it has got to), and a crew (span 1.87 m) is ready.
/// The put's point is chosen from where the sleeper's node then is: the front's first clear point is `off` µm square
/// to the crew's line from it. Its node does not move as it lies down. The put, and where the node is.
fn beside_a_sleeper(tag: &str, off: i64) -> (StandCrew, i64, Goes, Vec3) {
    // Every Soul's clock is shortened, the crew's too. Waiting for the sleeper with the crew already holding its frame
    // (25 s clocks), a carrier was held up on the crew's next walk, both times it was tried (`souls:crew-held-up`,
    // nothing in its way: #5625, its cause not known). Here the clocks are 40 s and the third Soul acts before the
    // crew's part of the setup, so it is asleep by its end or soon after. That neither explains nor fixes the hold-up.
    let envs = [("WORLDD_WIND_DOWN", "40,2,3600,3600,3")];
    let (c, span) = short_crew_env(
        tag,
        3,
        935_000,
        &|_| {},
        &mut |_, _| None,
        &envs,
        &mut |c| {
            let g = c.g;
            c.hands[2].walk_to(g, v3(GOAL.0 + 955_000, 0, GOAL.1 + 2_600_000));
            let got = socket_end(&mut c.hands[2].s);
            assert_eq!(got.kind, 1, "SETUP: the third Soul: {got:?}");
        },
    );
    let g = c.g;
    // It has a body only once it has acted.
    let third = body_of(&c.w, c.w.souls[2]);
    let t0 = Instant::now();
    while !(asleep(&c.w, third) && lies(&c.w, third)) {
        let waited = t0.elapsed();
        assert!(waited < Duration::from_secs(90), "SETUP: it never slept");
        pass(&c.w, Duration::from_millis(500));
    }
    let node = rest(&c.w, &[third])[0];
    let rows = rows_of(&c.w, third);
    let lay = rows.iter().position(|r| r.1).expect("a row lying");
    let (before, at) = (rows[lay - 1].0, rows[lay].0);
    say!("the sleeper stood at {before:?}, lay down at {at:?}, and is at {node:?}");
    assert!(
        rows[lay..].iter().all(|r| *r == (at, true)) && node == at,
        "its node stays where it lay down: {:?}",
        &rows[lay..]
    );
    assert!(plan(before, at) <= 100_000, "it lay down where it stood");
    let whole = |v: i64| v.div_euclid(1000) * 1000;
    let mut goes = Goes::point(g);
    goes.at = v3(whole(node.x - 955_000), 0, whole(node.z - off));
    say!("the put's point is {:?}", goes.at);
    (c, span, goes, node)
}

/// A Soul asleep on the ground, its node 1.5 m beside the front's way out: nearer than its whole body may reach and a
/// body's radius. Refused before anyone moves, and it sleeps on. The refusal is main's, its next still loops, and the
/// crew is still stuck: a way that is blocked is a gap this leaves open (#5616), not one this passes.
/// #7221: a step out may also be tried on its line turned away (#7187). Then the put may go in, each carrier stepped
/// clear of the part and none nearer the sleeper than it stood; either way the sleeper stays and sleeps on.
#[test]
fn step_out_never_onto_a_sleepers_head_or_feet() {
    let (mut c, span, goes, node) = beside_a_sleeper("p5612s", 1_500_000);
    let third = body_of(&c.w, c.w.souls[2]);
    let (feet, places) = carried_to(&mut c, span, &goes);
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    if got.kind == 1 {
        stepped_clear(&c, &goes, &feet, &places, &held);
        let now = rest(&c.w, &[c.fb, c.bb]);
        for k in 0..2 {
            assert!(
                plan(now[k], node) >= plan(feet[k], node),
                "carrier {k} stepped toward the sleeper: from {:?} to {:?}, its node {node:?}",
                feet[k],
                now[k]
            );
        }
    } else {
        let said = (got.kind, got.reason.as_str());
        assert_eq!(said, (2, "site.occupied"), "near a sleeper: {got:?}");
        assert_eq!(where_is(&c.w, c.fa).0, Some(c.crew), "still held");
    }
    assert_eq!(rest(&c.w, &[third])[0], node, "the sleeper stays");
    assert!(lies(&c.w, third), "and sleeps on");
    no_window_left_open();
}

/// A Soul asleep 2.6 m beside it, its whole body clear: the put goes in, and it sleeps on.
#[test]
fn step_out_past_a_sleeper_just_clear() {
    let (mut c, span, goes, node) = beside_a_sleeper("p5612t", 2_600_000);
    let third = body_of(&c.w, c.w.souls[2]);
    let (feet, places) = carried_to(&mut c, span, &goes);
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    assert_eq!(got.kind, 1, "put beside a sleeper clear of it: {got:?}");
    stepped_clear(&c, &goes, &feet, &places, &held);
    assert_eq!(rest(&c.w, &[third])[0], node, "the sleeper stays");
    assert!(lies(&c.w, third), "and sleeps on");
    no_window_left_open();
}

/// The control for the sleeper's refusal: a Soul standing, awake, 1.5 m beside the front's way out is in nobody's way,
/// so the put goes in. Only its lying down makes the same place too near.
#[test]
fn step_out_past_a_soul_standing_where_the_sleeper_lies() {
    let (mut c, span) = short_crew("p5612u", 3, 935_000, &|_| {}, &mut |_, _| None);
    let g = c.g;
    for z in [3_500_000, 1_500_000] {
        c.hands[2].walk_to(g, v3(GOAL.0 + 955_000, 0, GOAL.1 + z));
        let got = socket_end(&mut c.hands[2].s);
        assert_eq!(got.kind, 1, "SETUP: the third Soul: {got:?}");
    }
    let third = body_of(&c.w, c.w.souls[2]);
    let at = rest(&c.w, &[third])[0];
    assert!(!lies(&c.w, third), "SETUP: it stands");
    let goes = Goes::point(c.g);
    let (feet, places) = carried_to(&mut c, span, &goes);
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    assert_eq!(got.kind, 1, "put beside a standing Soul: {got:?}");
    stepped_clear(&c, &goes, &feet, &places, &held);
    assert_eq!(rest(&c.w, &[third])[0], at, "the third Soul stays");
    no_window_left_open();
}

/// A creator's place of a thing of the kind `kind` into slot `slot` of `holder`, the batch's name `name`.
fn in_slot(name: u64, rules: &replica::tree::Rules, kind: &str, holder: Id, slot: u64) -> Op {
    let kind = rules
        .kinds
        .keys()
        .find(|k| k.starts_with(&format!("{kind}@")))
        .unwrap_or_else(|| panic!("the kind {kind}"))
        .clone();
    Op::Place {
        name,
        kind: Name::new(&kind).unwrap(),
        parent: Ref::Node(holder),
        at: Spot {
            slot: Some(slot),
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

/// A creator's place of a thing of the kind `kind` on the ground at (x, z) µm.
fn on_ground(w: &Seeded, rules: &replica::tree::Rules, kind: &str, (x, z): (i64, i64)) -> Op {
    let kind = rules
        .kinds
        .keys()
        .find(|k| k.starts_with(&format!("{kind}@")))
        .unwrap_or_else(|| panic!("the kind {kind}"))
        .clone();
    Op::Place {
        name: 1,
        kind: Name::new(&kind).unwrap(),
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: Vec3::new(x, 0, z),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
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
