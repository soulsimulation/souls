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
fn rest(w: &Seeded, bodies: &[Id]) -> Vec<Vec3> {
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
        std::thread::sleep(Duration::from_millis(600));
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
        // A point is on the crew's own ground, the open ground or a floor; every holder here is on the open ground.
        let ground = if self.slot.is_some() {
            w.ground
        } else {
            self.node
        };
        cut_at(
            copy.tree(),
            ground,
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
/// held a degree off its turn has its places some 10 mm off that line.
fn places_at(c: &StandCrew, span: i64, goes: &Goes) -> [Vec3; 2] {
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let part = t.node(t.handle(c.fa).unwrap()).unwrap();
    assert_eq!(part.parent(), Some(c.crew), "SETUP: the crew holds it");
    let [w, x, y, z] = part.place().unwrap().orientation.parts();
    let back = Quat::new(w, -x, -y, -z).expect("not a half turn");
    let held = part.place().unwrap().position;
    let off = back.rotate(held).unwrap();
    [span / 2, -(span / 2)].map(|d| {
        let o = back.rotate(Vec3::new(d, 0, 0)).unwrap();
        v3(goes.at.x - off.x + o.x, 0, goes.at.z - off.z + o.z)
    })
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

/// The world's own word, since it started, that one of `bodies` was off its running ground and was walked back onto it
/// (`worldd::unstick`'s last rung): its events' names. Read from what the running world did, not from a town built
/// again from its log, which can differ (#5583).
fn walked_out(w: &Seeded, bodies: &[Id]) -> Vec<String> {
    logged(w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| matches!(ev.name.as_str(), "souls:walk-out" | "souls:walked-out"))
        .filter(|ev| {
            bodies
                .iter()
                .any(|b| ev.fields.get(&1) == Some(&b.to_value()))
        })
        .map(|ev| format!("{} {:?}", ev.name.as_str(), ev.fields))
        .collect()
}

/// [`walked_out`] has nothing of the two carriers, and the world printed no walk-out it could not make.
fn nobody_walked_out(c: &StandCrew, what: &str) {
    let said = walked_out(&c.w, &[c.fb, c.bb]);
    assert!(said.is_empty(), "{what}: off the running ground: {said:?}");
    let could_not: Vec<String> =
        c._s.lines
            .try_iter()
            .filter(|l| l.contains("could not walk out"))
            .collect();
    assert!(could_not.is_empty(), "{what}: {could_not:?}");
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
            None => panic!("NO RESULT: carrier {k}: the base its step was from is not known"),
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
    nobody_walked_out(c, "after the put");
    ends
}

/// Each carrier walks 1 m further out from `mid`, answered done: nobody is left unable to move.
fn both_walk_off(c: &mut StandCrew, mid: Vec3) {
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
    nobody_walked_out(c, "after they walked off");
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
        let got = c.hands[k].act("part:put", crew, goes.params());
        say!("round {round}: carrier {k} puts it: {got:?}");
        place_as_the_engine_has_it(c, &got, places);
        if got.kind == 1 {
            return got;
        }
        let now = rest(&c.w, &[c.fb, c.bb]);
        assert_eq!(now, feet, "a refused put moves nobody");
        if round == 3 {
            return got;
        }
    }
    unreachable!("three rounds at most")
}

/// A crew whose carriers took the frame from exactly `half` µm from its middle puts it at a point, carrier `k` sending.
fn point_put(tag: &str, half: i64, k: usize) {
    let (mut c, span) = short_crew(tag, 2, half, &|_| {}, &mut |_, _| None);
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
}

/// The same span, the back sending.
#[test]
fn step_out_a_short_crews_put_at_a_point_goes_in_sent_by_the_back() {
    point_put("p5612b", 935_000, 1);
}

/// A span of 1.844 m, set by walks: a whole millimetre shorter than the shortest take by a client's own `carry grip`
/// so far (1.844619 m of 47). It is not one of those takes.
#[test]
fn step_out_the_shortest_span_seen_goes_in() {
    point_put("p5612c", 922_000, 0);
}

/// A span of 1.900 m, set by walks: its places are 2 mm inside the cut.
#[test]
fn step_out_a_span_a_few_millimetres_short_goes_in() {
    point_put("p5612d", 950_000, 0);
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
    say!(
        "not proof of safety: walk-outs said: {:?}",
        walked_out(&c.w, &[c.fb, c.bb])
    );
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
    let got = put_up_to_three_times(c, 0, &goes, &feet, &places);
    let said = (got.kind, got.reason.as_str());
    assert_eq!(said, (2, "site.occupied"), "{what}: {got:?}");
    assert!(got.detail.starts_with(&show(c.fb)), "{what}: {got:?}");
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
}

/// The beams of the bay beside the point (the low ones 0.25 m up, the high ones 0.86 m) cross the front's way out:
/// refused before anyone moves. A beam has no boxes of its own either, and the put is at a point, not into that bay.
#[test]
fn step_out_never_through_a_beam_of_the_next_bay() {
    let (mut c, span) = short_crew("p5612n", 2, 935_000, &|_| {}, &mut |edit, y| {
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
}

/// A crew (span 1.87 m) and a third Soul, not of the crew, sent to `out` µm beyond the front's first clear point.
fn with_a_third(tag: &str, out: i64) -> (StandCrew, i64) {
    let (mut c, span) = short_crew(tag, 3, 935_000, &|_| {}, &mut |_, _| None);
    let g = c.g;
    for x in [out + 3 * M, out] {
        c.hands[2].walk_to(g, v3(GOAL.0 + 955_000 + x, 0, GOAL.1));
        let got = socket_end(&mut c.hands[2].s);
        assert_eq!(got.kind, 1, "SETUP: the third Soul: {got:?}");
    }
    (c, span)
}

/// A Soul not of the crew stands where the front would step: refused before anyone moves. It walks away, and the same
/// put goes in.
#[test]
fn step_out_never_onto_another_soul() {
    let (mut c, span) = with_a_third("p5612o", 450_000);
    let third = body_of(&c.w, c.w.souls[2]);
    let at = rest(&c.w, &[third])[0];
    let off = plan(at, v3(GOAL.0 + 955_000, 0, GOAL.1));
    say!("the third Soul is {off} µm from the front's first clear point");
    assert!(off < WIDTH, "SETUP: in the front's way");
    refused_before_anyone_moves(&mut c, span, "a Soul in the way");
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
    let got = c.hands[0].act("part:put", crew, goes.params());
    say!("the same put, the way clear: {got:?}");
    place_as_the_engine_has_it(&c, &got, &places);
    assert_eq!(got.kind, 1, "the same put: {got:?}");
    stepped_clear(&c, &goes, &feet, &places, &held);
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
/// nobody was walked out after the put says nothing: the world only looks at its bodies when their ground is cut again.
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
    nobody_walked_out(c, "the ground cut again, and still nobody walked out");
    // A stop short of the post can be the ground's or a body's: the carriers stood beside it. With each gone at least
    // 0.6 m further off (a 1 m walk was sent), it is still stopped, and reaches the control again.
    let crew = c.crew;
    for k in 0..2 {
        let got = c.hands[k].act("activity:leave", crew, BTreeMap::new());
        say!("{what}: carrier {k} leaves the crew: {got:?}");
    }
    both_walk_off(c, goes.at);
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
        let (got, off) = sent(c, v3(far.x + side * M, 0, far.z));
        assert!(got.kind == 1 && off <= 60_000, "away again: {got:?}");
    }
    nobody_walked_out(c, "in all of it");
}

/// The ground is cut again after a put at a point, in the running world itself.
#[test]
fn step_out_the_running_ground_is_cut_again_after_a_put_at_a_point() {
    let (mut c, span) = short_crew("p5612g", 3, 935_000, &|_| {}, &mut |_, _| None);
    let goes = Goes::point(c.g);
    cut_again_after_the_put(&mut c, span, &goes, "a put at a point");
}

/// And after a put into a place (a kind of this test's own, not a rack's).
#[test]
fn step_out_the_running_ground_is_cut_again_after_a_put_into_a_place() {
    let (mut c, span, goes) = short_crew_and_cradle("p5612j", 3);
    cut_again_after_the_put(&mut c, span, &goes, "a put into a place");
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

/// A carrier at exactly 951.000 mm on clean ground: the span is 1.902 m, so the front's place, and where its walk ends,
/// is 951 mm out, a millimetre inside the cut as the put judges it. Nothing has stood at the point before, shown by the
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
    let (feet, places) = carried_to(&mut c, span, &goes);
    let at = say_where(&c, &goes, "at the put, clean ground");
    assert_eq!(plan(at[0], goes.at), 951_000, "SETUP: the front at 951 mm");
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    assert_eq!(
        got.kind, 1,
        "put from 951 mm, the set-in and the commit: {got:?}"
    );
    stepped_clear(&c, &goes, &feet, &places, &held);
    both_walk_off(&mut c, goes.at);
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
}

/// A node's parent, slot, and place in it, as the log has them now.
fn held_as(c: &StandCrew, id: Id) -> (Option<Id>, Option<u64>, Option<(Vec3, [i64; 4])>) {
    let (copy, _) = served_copy(&c.w);
    let n = copy.tree().node(copy.tree().handle(id).unwrap()).unwrap();
    let place = n.place().map(|p| (p.position, p.orientation.parts()));
    (n.parent(), n.slot(), place)
}

/// A crew of two on ground `on` (in the facts' names) takes a frame placed at its point `mid`, each exactly 935 mm from
/// its middle, and puts it back down at the same point: both its places and both carriers are in the cut. Nothing is
/// walked with the frame in hand. The crew, the put, where each stands and its places, and the put's answer.
fn taken_and_put_back(
    tag: &str,
    on: &str,
    mid: Vec3,
) -> (StandCrew, Goes, [Vec3; 2], [Vec3; 2], BTreeMap<Id, Vec3>, Got) {
    let d = scratch(tag);
    let (facts, slots) = yard_world(&d);
    let node = import_eden::load(&facts).unwrap().nodes[on];
    let w = seed_entries(&d, &facts, 2, (0, 36), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa9);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_env(&w, &socket, None, &[]);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let mut op = upright(&w, &rules, None, mid.x, mid.z);
    if let Op::Place { parent, at, .. } = &mut op {
        *parent = Ref::Node(node);
        at.support = Support::Surface {
            surface: node,
            height: 0,
        };
    }
    let (mut edits, mut planned) = (0, 0);
    let fa = loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            assert_eq!(got.kind, 1, "SETUP: the frame placed: {got:?}");
            break got.names[&1];
        }
    };
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    for (hand, side) in hands.iter_mut().zip([1, -1]) {
        hand.walk_to(node, v3(mid.x + side * 1_500_000, 0, mid.z));
        let got = socket_end(&mut hand.s);
        assert_eq!(got.kind, 1, "SETUP: to the frame: {got:?}");
    }
    let (fb, bb) = (body_of(&w, w.souls[0]), body_of(&w, w.souls[1]));
    // `crew` is the offer's, below.
    let (stand, bay) = (node, None);
    let mut c = StandCrew {
        w,
        _s: s,
        hands,
        g: node,
        stand,
        fa,
        crew: node,
        fb,
        bb,
        bay,
        slots,
    };
    pair_exactly(&mut c, mid, 935_000);
    let offer = BTreeMap::from([
        (1, pinned_activity(&c.w, "mars:carry_activity")),
        (2, Value::Text(Name::new("mars:front").unwrap())),
        (3, Value::Array(vec![bb.to_value()])),
    ]);
    // On the open ground, wherever the two stand: an imported floor takes no crew of its own (`child-not-admitted`).
    let g = c.w.ground;
    let got = c.hands[0].act("activity:offer", g, offer);
    assert_eq!(got.kind, 1, "SETUP: offered: {got:?}");
    c.crew = created_by(&c.w, &got.entries, "mars:carry_activity@");
    let crew = c.crew;
    let got = c.hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "SETUP: accepted: {got:?}");
    say!("{on}: before the take, the frame is {:?}", held_as(&c, fa));
    let got = c.hands[0].act("part:take", crew, BTreeMap::from([(1, fa.to_value())]));
    say!("{on}: the take: {got:?}");
    assert_eq!(got.kind, 1, "SETUP: taken: {got:?}");
    say!("{on}: at the take's answer, the frame is {:?}, the crew {:?}", held_as(&c, fa), held_as(&c, crew));
    std::thread::sleep(Duration::from_secs(3));
    say!("{on}: 3 s later, the frame is {:?}, the crew {:?}", held_as(&c, fa), held_as(&c, crew));
    let (copy, _) = served_copy(&c.w);
    for body in [fb, bb] {
        let n = copy.tree().handle(body).unwrap();
        let under = copy.tree().node(n).unwrap().parent();
        assert_eq!(under, Some(node), "SETUP: each carrier stands on {on}");
    }
    let goes = Goes {
        node,
        slot: None,
        at: mid,
    };
    let feet = say_where(&c, &goes, on);
    let feet = [feet[0], feet[1]];
    let span = plan(feet[0], feet[1]);
    assert_eq!(span, 1_870_000, "SETUP: the span at the take");
    let places = places_at(&c, span, &goes);
    let mut needs = true;
    for (f, p) in feet.iter().zip(&places) {
        let (a, b) = (goes.cuts(&c.w, fa, *f), goes.cuts(&c.w, fa, *p));
        say!("{on}: feet {f:?} in the cut: {a}; its place as worked out here {p:?}, in the cut: {b}");
        needs &= a && b;
    }
    let held = grips(&c);
    // A place not where it should be is a setup that does not count, but the put is sent before that is asked: where
    // the engine refuses it, it prints its own place, which says whose working out is at fault.
    if !needs {
        let got = c.hands[0].act("part:put", crew, goes.params());
        say!("{on}: the put, its setup not as it should be: {got:?}");
        let worked = places.map(|p| format!("{},{}", as_printed(p.x), as_printed(p.z)));
        say!("{on}: the places worked out here, as the engine prints one: {worked:?}");
        std::thread::sleep(Duration::from_secs(3));
        say!("{on}: 3 s on, the frame is {:?}, the two are at {:?}", held_as(&c, fa), rest(&c.w, &[fb, bb]));
        panic!("SETUP: each carrier's feet and place are in the cut");
    }
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    (c, goes, feet, places, held, got)
}

/// On a floor (the test world's hall) no step is tried: a body just off a floor's edge would not be counted. The put
/// is refused three times with main's words to the letter, nobody moves and the crew still holds its frame. Its next
/// still loops, so this crew is still stuck: a gap this leaves open, not one it passes.
#[test]
fn step_out_on_a_floor_is_refused_as_before_and_moves_nobody() {
    let mid = v3(0, 0, -15 * M);
    let (c, _, feet, places, _, got) = taken_and_put_back("p5612g", "hall/floor-0", mid);
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, "site.occupied"),
        "{got:?}"
    );
    let k = place_as_the_engine_has_it(&c, &got, &places).expect("a place");
    let at = |p: Vec3| format!("{},{}", as_printed(p.x), as_printed(p.z));
    let (who, again) = (
        show([c.fb, c.bb][k]),
        format!("{} {}", show(c.crew), at(mid)),
    );
    let main = format!(
        "{who} holds {} and would stand where it goes (at {} m; its place {} m); next: carry to {again}, then part \
         put {again}",
        show(c.fa),
        at(feet[k]),
        at(places[k])
    );
    assert_eq!(got.detail, main, "main's words");
    assert_eq!(where_is(&c.w, c.fa).0, Some(c.crew), "still held");
}

/// The same crew, frame and put on the open ground, 20 m away from the hall: it goes in.
#[test]
fn step_out_the_same_put_on_the_open_ground_goes_in() {
    let mid = v3(0, 0, 26 * M);
    let (c, goes, feet, places, held, got) = taken_and_put_back("p5612o", "ground", mid);
    assert_eq!(got.kind, 1, "on the open ground: {got:?}");
    stepped_clear(&c, &goes, &feet, &places, &held);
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
    let got = c.hands[0].act("part:put", crew, known.params());
    say!("KNOWN CASE: the put: {got:?}");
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
    for n in 0..GRIPS {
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
}

/// Every `souls:asleep` the world has said of `body` (its wind-down's own record, B16).
fn asleep(w: &Seeded, body: Id) -> bool {
    logged(w)
        .iter()
        .flat_map(|p| p.effects.iter())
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
        std::thread::sleep(Duration::from_millis(500));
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
#[test]
fn step_out_never_onto_a_sleepers_head_or_feet() {
    let (mut c, span, goes, node) = beside_a_sleeper("p5612s", 1_500_000);
    let third = body_of(&c.w, c.w.souls[2]);
    let (feet, places) = carried_to(&mut c, span, &goes);
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    let said = (got.kind, got.reason.as_str());
    assert_eq!(said, (2, "site.occupied"), "near a sleeper: {got:?}");
    assert_eq!(where_is(&c.w, c.fa).0, Some(c.crew), "still held");
    assert_eq!(rest(&c.w, &[third])[0], node, "the sleeper stays");
    assert!(lies(&c.w, third), "and sleeps on");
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
