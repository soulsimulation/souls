//! #5612, a put steps its own carriers just clear of its part's cut, on a served world by Souls' intents. A crew's span
//! is kept from its take, so a crew that took its part from closer than the ground the part is cut round where it goes
//! had both its places inside that cut: its put was refused `site.occupied` with a next that moved nobody, for good.
//!
//! #7566: a take and a landing are on the walkers' map (#7128), a walker stops at its own class's cut (#7221), and a put
//! judges each carrier by its own class's cut too (its step, its seating's check and the commit's guard alike). So a
//! crew of one class that takes a part standing and puts it standing needs no step: its places are half its span from
//! the part's middle, beyond its class's cut of the same footprint ([`step_out_a_large_crews_frame_needs_no_step`]).
//! Nor does a crew of two classes (#7579): a take holds the part off their middle where each stood beyond its own cut,
//! and a put's places are where each stood from the part ([`step_out_a_mixed_crews_frame_small_and_large`]). A step
//! is needed where the part is cut wider where it goes than where it was taken: here a panel taken lying, under a step
//! high, and put standing ([`PANEL`]). Spans here are set
//! by where the two stand at a take, at stated points. Every put here is at a place the part has never rested in, so no
//! old cut of it is there (#5583). Every position is read at rest ([`rest`]).
use super::*;
use replica::kinds::sizes::Size;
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

/// A block 0.2 m thick, 1 m wide and 1 m high: what stands in a carrier's way out.
const BLOCK: &str = r#"{"format": "souls-entry/1", "kind": "yard:block", "owner": "thing",
  "geometry": {"bounds_mm": [200, 1000, 1000], "solids_mm": [[0, 0, 100, 500, 0, 0, 1000]]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// How far a small body's walkers' ground is cut beyond a box, µm: its class's radius and the ground's margin, and 1.
const SMALL_CUT: i64 =
    (replica::kinds::sizes::Size::Small.radius_mm() + sim::ground::MARGIN + 1) * 1000;
/// The same for a standard body (#7230).
const STANDARD_CUT: i64 =
    (replica::kinds::sizes::Size::Standard.radius_mm() + sim::ground::MARGIN + 1) * 1000;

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

    /// Whether a body of `radius` mm at `p` is inside the ground `part` is cut round where it goes, by the engine's own
    /// check.
    fn cuts(&self, w: &Seeded, part: Id, p: Vec3, radius: i64) -> bool {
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
        cut_at(copy.tree(), w.ground, part, to, place, turn, radius, p).unwrap()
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

/// The front walks to exactly `halves[0]` µm (whole mm) east of `mid`, rounded to the whole millimetre, and the back
/// `halves[1]` west of it, along the part's line. A walk goes about 70 mm a tick and ends within 50 mm of its point, so one sent from afar stops wherever
/// its ticks leave it (every span once came out the same). A last leg of more than 50 and less than 70 mm is one tick's
/// step, which ends on its point, so each walks to 0.3 m off first, then what is left in equal legs of that length. A
/// walk also ended on its point rounded to the whole millimetre (sent to x 59.916492 m it ended at 59.916000, and to
/// 59.923169 at 59.923000), so every point here is on one: a span is a whole number of millimetres. A carrier more than
/// 2 µm off its point fails the setup, saying where it was sent and where it is.
fn pair_exactly(c: &mut StandCrew, mid: Vec3, halves: [i64; 2]) {
    assert!(
        halves.iter().all(|h| h % 1000 == 0),
        "SETUP: whole millimetres"
    );
    let whole = |v: i64| (v + 500).div_euclid(1000) * 1000;
    let mid = v3(whole(mid.x), 0, whole(mid.z));
    let bodies = [c.fb, c.bb];
    let (f, b) = (
        v3(mid.x + halves[0] + 300_000, 0, mid.z),
        v3(mid.x - halves[1] - 300_000, 0, mid.z),
    );
    pair_to(c, f, b, "near its edges");
    let g = c.g;
    for (k, &half) in halves.iter().enumerate() {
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

/// A crew whose two wear `worn` ([`stand_crew_env`]) holding the part `build` names (else frame A, from its stand),
/// which it carries off, sets down in the yard and walks 1.5 m off either way along its line. The crew.
fn crew_in_the_yard(
    tag: &str,
    entries: &dyn Fn(&Path),
    build: &mut BuildYard<'_>,
    worn: [Option<&str>; 2],
) -> StandCrew {
    crew_and_souls_in_the_yard(tag, 2, entries, build, worn)
}

/// [`crew_in_the_yard`] in a world of `souls` Souls: the crew's two, and the others where they were made.
fn crew_and_souls_in_the_yard(
    tag: &str,
    souls: u64,
    entries: &dyn Fn(&Path),
    build: &mut BuildYard<'_>,
    worn: [Option<&str>; 2],
) -> StandCrew {
    let mut c = stand_crew_env(tag, souls, None, entries, build, &[], worn);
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
    // Off first: a walk of 50 mm or less ends where it starts.
    let (f, b) = (
        v3(mid.x + 1_500_000, 0, mid.z),
        v3(mid.x - 1_500_000, 0, mid.z),
    );
    pair_to(&mut c, f, b, "off its edges");
    rest(&c.w, &bodies);
    c
}

/// [`crew_in_the_yard`]'s crew takes its part again with the front exactly `halves[0]` µm east of where it lies and the
/// back `halves[1]` west of it ([`pair_exactly`]). Its span.
fn taken_again(tag: &str, c: &mut StandCrew, halves: [i64; 2]) -> i64 {
    let bodies = [c.fb, c.bb];
    let mid = where_is(&c.w, c.fa).2;
    pair_exactly(c, mid, halves);
    let at = rest(&c.w, &bodies);
    let span = plan(at[0], at[1]);
    assert!(
        (span - halves[0] - halves[1]).abs() <= 4,
        "SETUP: the span {span} µm, not {}",
        halves[0] + halves[1]
    );
    let (crew, part) = (c.crew, c.fa);
    let got = c.hands[0].act("part:take", crew, BTreeMap::from([(1, part.to_value())]));
    assert_eq!(got.kind, 1, "taken again: {got:?}");
    rest(&c.w, &bodies);
    say!("{tag}: taken with the two {span} µm apart");
    span
}

/// In a world of `souls` Souls, a small crew holding the part `build` names again, its span short: taken again with
/// each carrier exactly `half` µm from where it lies along its line. Its span.
fn short_crew_of(
    tag: &str,
    souls: u64,
    half: i64,
    entries: &dyn Fn(&Path),
    build: &mut BuildYard<'_>,
) -> (StandCrew, i64) {
    let mut c = crew_and_souls_in_the_yard(tag, souls, entries, build, [Some(SMALL); 2]);
    let span = taken_again(tag, &mut c, [half; 2]);
    (c, span)
}

/// The front's and the back's places where the part goes, as [`worldd::assembly::Assembly::put`] works them out
/// (#5528, #7579): where each stood from the crew's node at the take, `ends` µm ahead and behind (half the span each for
/// a crew that took its part from its middle), along the crew's line as it is once the part is turned as it is seated
/// (unturned, on this unturned ground), so turned back by how the part is held in the crew's slot now. Not simply along x: a part
/// held a degree off its turn has its places some 10 mm off that line. On the plan only, so for a part held upright: one
/// held lying (a frame taken from where it lay), put standing, has its crew's line straight up, and both places in its
/// middle. That is no result. A part held a little tilted (a panel taken lying, its width a tenth of a degree off its
/// crew's line) has its places on the plan, its crew's line's height left off, as the engine's are.
fn places_at(c: &StandCrew, ends: [i64; 2], goes: &Goes) -> [Vec3; 2] {
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let part = t.node(t.handle(c.fa).unwrap()).unwrap();
    assert_eq!(part.parent(), Some(c.crew), "SETUP: the crew holds it");
    let held = part.place().unwrap();
    places_held((held.position, held.orientation), ends, goes.at).unwrap_or_else(|up| {
        panic!("NO RESULT: the part is held tilted, its crew's line {up} µm up")
    })
}

/// [`places_at`] for a part held at `held` (its position and turn in the crew's slot), or how far up or down half its
/// crew's line goes when it is held tilted: there is no place on the plan then.
fn places_held(held: (Vec3, Quat), ends: [i64; 2], at: Vec3) -> Result<[Vec3; 2], i64> {
    let [w, x, y, z] = held.1.parts();
    let back = Quat::new(w, -x, -y, -z).expect("not a half turn");
    let off = back.rotate(held.0).unwrap();
    let place = |d: i64| {
        let o = back.rotate(Vec3::new(d, 0, 0)).unwrap();
        match o.y.abs() <= d.abs() / 20 {
            true => Ok(v3(at.x - off.x + o.x, 0, at.z - off.z + o.z)),
            false => Err(o.y),
        }
    };
    Ok([place(ends[0])?, place(-ends[1])?])
}

/// The crew's part carried so its middle is at `goes`, and how its carriers stand there: each one's feet and its place
/// (half the span from the middle), each inside the part's cut for its body's class (`classes`) or not. Panics unless one
/// carrier's feet and place are both inside: else the put needs no step.
fn carried_to(
    c: &mut StandCrew,
    span: i64,
    goes: &Goes,
    classes: [Size; 2],
) -> ([Vec3; 2], [Vec3; 2]) {
    let (end, _) = c.led(v3(goes.at.x + span / 2, 0, goes.at.z), span);
    assert_eq!(end.kind, 1, "carried to where it goes: {end:?}");
    let feet = rest(&c.w, &[c.fb, c.bb]);
    let places = places_at(c, [span / 2; 2], goes);
    let mut needs = false;
    for (k, (f, p)) in feet.iter().zip(&places).enumerate() {
        let who = ["front", "back"][k];
        let (a, b) = (
            goes.cuts(&c.w, c.fa, *f, classes[k].radius_mm()),
            goes.cuts(&c.w, c.fa, *p, classes[k].radius_mm()),
        );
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

/// After a put went in: the part is in its place, and each carrier, at rest, is clear of it for its body's class
/// (`classes`), on its class's ground as cut round it, within reach of where it held it, and two radii from the other; one who moved is at most [`CAP`] from the one
/// base its step was from ([`base_used`]). A step on neither base's own line is on a line turned from one (#7187):
/// its base is then the nearer of the two, which must itself be in the cut.
fn stepped_clear(
    c: &StandCrew,
    goes: &Goes,
    feet: &[Vec3; 2],
    places: &[Vec3; 2],
    grips: &BTreeMap<Id, Vec3>,
    classes: [Size; 2],
) -> Vec<Vec3> {
    assert_eq!(where_is(&c.w, c.fa).0, Some(goes.node), "in its place");
    let ends = rest(&c.w, &[c.fb, c.bb]);
    let (copy, rules) = served_copy(&c.w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(c.fa).unwrap(), t.handle(c.g).unwrap()).unwrap();
    let mut town = committed_town(&copy, rules, c.g);
    town.prepare_classes(classes).unwrap();
    for (k, (body, end)) in [c.fb, c.bb].iter().zip(&ends).enumerate() {
        let grip = x.point(grips[body]).unwrap();
        say!(
            "carrier {k}: {} µm from the middle, {} µm from its place, {} µm from its hold",
            plan(*end, goes.at),
            plan(*end, places[k]),
            plan(*end, grip)
        );
        assert!(
            !goes.cuts(&c.w, c.fa, *end, classes[k].radius_mm()),
            "carrier {k} is clear: {end:?}"
        );
        assert!(
            town.surfaces_for(classes[k]).unwrap()[&c.g].holds([end.x, end.z]),
            "carrier {k} is on the ground: {end:?}"
        );
        assert!(plan(*end, grip) <= GRIP_REACH, "carrier {k} reaches");
        // The cap is a step's, from its base: its place, or else where it would stand (its feet, here). A carrier who
        // was clear and stood still took none, however far off its place it stands.
        if *end == feet[k] {
            say!("carrier {k} did not move");
            assert!(
                !goes.cuts(&c.w, c.fa, feet[k], classes[k].radius_mm()),
                "carrier {k} stood still, so it was clear"
            );
            continue;
        }
        let (from_place, from_feet) = (plan(*end, places[k]), plan(*end, feet[k]));
        let base = base_used(*end, feet[k], places[k], places);
        say!(
            "carrier {k} moved to {end:?}: {from_place} µm from its place (in the cut: {}), {from_feet} µm from its \
             feet {:?}; base: {base:?}",
            goes.cuts(&c.w, c.fa, places[k], classes[k].radius_mm()),
            feet[k]
        );
        let (from_base, inside) = match base {
            Some((Base::Place, n)) => (
                from_place,
                n == 0 || goes.cuts(&c.w, c.fa, places[k], classes[k].radius_mm()),
            ),
            Some((Base::Feet, _)) => (
                from_feet,
                goes.cuts(&c.w, c.fa, feet[k], classes[k].radius_mm()),
            ),
            // #7221: off both bases' own lines, a step is on a line turned from one (#7187): the nearer base is its
            // base, and it was in the cut.
            None => match from_place <= from_feet {
                true => (
                    from_place,
                    goes.cuts(&c.w, c.fa, places[k], classes[k].radius_mm()),
                ),
                false => (
                    from_feet,
                    goes.cuts(&c.w, c.fa, feet[k], classes[k].radius_mm()),
                ),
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

/// The class of the body a carrier wears ([`stand_crew_env`]'s `worn`): a standard body's when it wears none.
fn class_worn(preset: Option<&str>) -> Size {
    match preset {
        Some(SMALL) => Size::Small,
        Some(LARGE) => Size::Large,
        None => Size::Standard,
        Some(other) => panic!("SETUP: no preset {other}"),
    }
}

/// A panel 1.8 m wide, 1.2 m high and 40 mm thick, held at its two side edges, a kind of this test's own (not a rack's).
/// It stands, so another kind's link names it ([`PANEL_CAP`]). Lying on its face it is under a stride high, so the
/// walkers' ground is not cut round it, and a crew may stand anywhere beside its ends to take it; standing it is cut
/// round, a small body's ground 1.161 m either side of its middle along its width.
const PANEL: &str = r#"{"format": "souls-entry/1", "kind": "yard:panel", "owner": "thing",
  "state": {"hold_crew": {"n": 28, "type": "int", "unit": "count", "default": 1, "audience": {"rule": "everyone"}},
            "carry_crew": {"n": 29, "type": "int", "unit": "count", "default": 2, "audience": {"rule": "everyone"}}},
  "points": {"grip_l": {"role": "grip", "at_mm": [-850, 300, 0]}, "grip_r": {"role": "grip", "at_mm": [850, 300, 0]},
             "seat_l": {"role": "joint", "connector": "cap_seat", "mates": "cap_end", "at_mm": [-850, 1200, 0], "yaw_mdeg": 0},
             "seat_r": {"role": "joint", "connector": "cap_seat", "mates": "cap_end", "at_mm": [850, 1200, 0], "yaw_mdeg": 0}},
  "geometry": {"bounds_mm": [1800, 1200, 40], "solids_mm": [[0, 0, 900, 20, 0, 0, 1200]]},
  "children": {"crew": {"kind": "mars:carry_activity", "most": 2}},
  "motion": {"how": "two_hands"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// The cap seated across a panel's top, whose link names the panel, so the panel is a standing part.
const PANEL_CAP: &str = r#"{"format": "souls-entry/1", "kind": "yard:panel_cap", "owner": "thing",
  "links": {"joint": {"n": 1, "from": "yard:panel", "most": 2, "most_per": 2, "audience": {"rule": "everyone"}}},
  "points": {"end_l": {"role": "joint", "connector": "cap_end", "mates": "cap_seat", "at_mm": [-850, 0, 0], "yaw_mdeg": 180000},
             "end_r": {"role": "joint", "connector": "cap_end", "mates": "cap_seat", "at_mm": [850, 0, 0], "yaw_mdeg": 0}},
  "geometry": {"bounds_mm": [1800, 40, 40]},
  "motion": {"how": "two_hands"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// How far from the panel's middle each small carrier takes it, µm: 1.135 m, 26 mm inside a small body's cut of it
/// standing (half its width, the class's radius and the margin, and 1: 1.161 m). Its first clear point out along its
/// line, 30 mm out, is within the step's cap.
const PANEL_TAKE: i64 = 1_135_000;

/// A quarter turn about +x the other way: a panel so turned lies on its back, its top along −z, its front face up.
fn lying() -> Quat {
    (759_250_120..759_250_130)
        .find_map(|k| Quat::new(k, -k, 0, 0).ok())
        .expect("a quarter turn in its one form")
}

/// A small crew holding a panel ([`PANEL`]) it took lying on its back, each carrier [`PANEL_TAKE`] from its middle along
/// its width, with `more` run on the entries and `then` with the creator's place once the panel lies. Its span.
fn panel_crew(
    tag: &str,
    more: &dyn Fn(&Path),
    then: &mut dyn FnMut(&mut PlaceEdit<'_>, &Yard<'_>),
) -> (StandCrew, i64) {
    panel_crew_from(tag, PANEL_TAKE, more, then)
}

/// [`panel_crew`], each carrier `half` µm from the panel's middle.
fn panel_crew_from(
    tag: &str,
    half: i64,
    more: &dyn Fn(&Path),
    then: &mut dyn FnMut(&mut PlaceEdit<'_>, &Yard<'_>),
) -> (StandCrew, i64) {
    panel_crew_in(tag, 2, half, more, then)
}

/// [`panel_crew`] in a world of `souls` Souls.
fn panel_crew_of(
    tag: &str,
    souls: u64,
    more: &dyn Fn(&Path),
    then: &mut dyn FnMut(&mut PlaceEdit<'_>, &Yard<'_>),
) -> (StandCrew, i64) {
    panel_crew_in(tag, souls, PANEL_TAKE, more, then)
}

/// [`panel_crew_from`] in a world of `souls` Souls.
fn panel_crew_in(
    tag: &str,
    souls: u64,
    half: i64,
    more: &dyn Fn(&Path),
    then: &mut dyn FnMut(&mut PlaceEdit<'_>, &Yard<'_>),
) -> (StandCrew, i64) {
    let (c, span) = short_crew_of(
        tag,
        souls,
        half,
        &|d| {
            std::fs::write(d.join("yard_panel.json"), PANEL).unwrap();
            std::fs::write(d.join("yard_panel_cap.json"), PANEL_CAP).unwrap();
            more(d);
        },
        &mut |edit, y| {
            let (x, z) = (52 * M, -32 * M);
            let mut op = on_ground(y.w, y.rules, "yard:panel", (x, z));
            if let Op::Place { at, .. } = &mut op {
                // On its back, its face 20 mm under its origin: its back on the ground.
                at.position.y = 20_000;
                at.orientation = lying();
            }
            let panel = edit(vec![op])[&1];
            then(edit, &y);
            let beside = |d: i64| v3(x + d, 0, z);
            Some((panel, beside(half), beside(-half)))
        },
    );
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    // Its turn in its crew's slot: the crew's node is turned about the upright only.
    let held = t.node(t.handle(c.fa).unwrap()).unwrap().place().unwrap();
    let up = held.orientation.rotate(Vec3::new(0, 1 << 20, 0)).unwrap();
    say!("{tag}: the panel is held with its up along {up:?} in its crew's slot");
    assert!(
        up.y.abs() < 1 << 10,
        "SETUP: the crew holds the panel lying: its up {up:?}"
    );
    (c, span)
}

/// In the original short stance the carrier is inside the material, even
/// though a step at the destination would clear the walking margin.
#[test]
fn step_out_a_panel_cannot_turn_through_its_own_carrier() {
    let (mut c, span) = panel_crew_from("p8561", SHORT_TAKE, &|_| {}, &mut |_, _| {});
    let goes = Goes::point(c.g);
    let (feet, _) = carried_to(&mut c, span, &goes, [Size::Small; 2]);
    let held = grips(&c);
    let crew = c.crew;
    open_window(&c.w);
    let got = c.hands[0].act("part:put", crew, goes.params());
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, "part.way-blocked"),
        "{got:?}"
    );
    assert_eq!(rest(&c.w, &[c.fb, c.bb]), feet);
    assert_eq!(grips(&c), held);
    close_window(&c, "a refused put");
    no_window_left_open();
}

/// #7566: a non-rack part whose crew needs a step. A small crew takes a panel lying on its back, where the walkers'
/// ground is not cut, from 1.135 m either side of its middle, and puts it standing at a point: each carrier's place is
/// 26 mm inside its own class's cut of it there. The put goes in, each carrier stepped just clear of that cut, within
/// the cap, and the panel stands.
#[test]
fn step_out_a_panel_taken_lying_is_put_standing_and_its_crew_steps_clear() {
    let (c, span) = panel_crew("p7566a", &|_| {}, &mut |_, _| {});
    put_standing(c, span);
    no_window_left_open();
}

/// A small crew whose span needs a step puts its part at a point, the front sending: it goes in, each carrier is
/// stepped just clear of it, and the part stands. Both walk off.
fn put_standing(mut c: StandCrew, span: i64) {
    let goes = Goes::point(c.g);
    let (feet, places) = carried_to(&mut c, span, &goes, [Size::Small; 2]);
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, 0, &goes, &feet, &places);
    assert_eq!(got.kind, 1, "put at the point: {got:?}");
    let ends = stepped_clear(&c, &goes, &feet, &places, &held, [Size::Small; 2]);
    for (k, (end, place)) in ends.iter().zip(&places).enumerate() {
        assert!(
            plan(*end, *place) > 0,
            "carrier {k} was stepped out of its place"
        );
    }
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(c.fa).unwrap(), t.handle(c.g).unwrap()).unwrap();
    let up = x.rot.rotate(Vec3::new(0, 1 << 20, 0)).unwrap();
    assert_eq!(up, Vec3::new(0, 1 << 20, 0), "the panel stands");
    both_walk_off(&mut c, goes.at);
}

// Keep the original short stance and the two exact obstacle distances
// for the blocked cases. A small body is 86 mm inside the final cut.
// With a standard cut at 5 mm, the small cut starts 85 mm away.
const SHORT_TAKE: i64 = 1_075_000;

#[test]
fn step_out_a_panel_blocked_a_small_cut_away_is_refused_and_moves_nobody() {
    blocked_panel("p7566w", SHORT_TAKE, SHORT_TAKE + 5_000 + SMALL_CUT);
    no_window_left_open();
}

#[test]
fn step_out_a_panel_blocked_a_standard_cut_away_is_refused_and_moves_nobody() {
    blocked_panel("p7566x", SHORT_TAKE, SHORT_TAKE + 5_000 + STANDARD_CUT);
    no_window_left_open();
}

fn blocked_panel(tag: &str, half: i64, edge: i64) -> (StandCrew, i64, Goes) {
    let face = GOAL.0 + edge;
    let (mut c, span) = panel_crew_from(
        tag,
        half,
        &|d| std::fs::write(d.join("yard_block.json"), BLOCK).unwrap(),
        &mut |edit, y| {
            let at = (face + 100_000, GOAL.1);
            edit(vec![on_ground(y.w, y.rules, "yard:block", at)]);
        },
    );
    // Measure both roots against the actual lifted node. The take can
    // keep a horizontal offset even with equal distances between the feet.
    let start = rest(&c.w, &[c.fb, c.bb]);
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let node = xform_to(t, t.handle(c.crew).unwrap(), t.handle(c.g).unwrap()).unwrap();
    let slot = t.node(t.handle(c.fa).unwrap()).unwrap().place().unwrap();
    let inverse = |q: Quat| {
        let [w, x, y, z] = q.parts();
        Quat::new(w, -x, -y, -z).unwrap()
    };
    let to = inverse(slot.orientation);
    let offset = to.rotate(slot.position).unwrap();

    let goes = Goes::point(c.g);
    let (feet, _) = carried_to(&mut c, span, &goes, [Size::Small; 2]);
    let measured = [start[0], start[1]].map(|p| {
        let mut local = inverse(node.rot)
            .rotate(p.minus(node.pos).unwrap())
            .unwrap();
        local.y = 0;
        let v = to.rotate(local).unwrap();
        v3(goes.at.x - offset.x + v.x, 0, goes.at.z - offset.z + v.z)
    });

    let places = measured;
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
    // #7579: never the same put. No body of any class stands clear of the panel there along its line within reach
    // (the block is in the way out, and no class is smaller): the next is another place. Followed: carried 1 m
    // west, the put goes in, the front stepped clear of the panel and of the block.
    open_window(&c.w);
    let got = c.hands[0].act("part:put", crew, goes.params());
    let next = got.detail.split_once("next: ").map(|(_, n)| n.to_owned());
    say!("the next: {next:?}");
    assert_eq!(
        next.as_deref(),
        Some(
            format!(
                "carry {} to another place, then part put there: no body of any class can stand clear of it at {} \
                 59.000,-26.000",
                show(crew),
                show(crew)
            )
            .as_str()
        ),
        "{got:?}"
    );
    close_window(&c, "a refused put");
    (c, span, goes)
}

// Repeat the blocked puts from outside the held material. Keep both
// the tight 5 mm gap and the obstacle 1 mm short of a usable corridor.
// In each case the same crew carries the original part 1 m west and puts it.
#[test]
fn step_out_a_panel_blocked_near_its_carrier_can_move_and_retry() {
    retry_blocked("p8561w", PANEL_TAKE + 5_000 + SMALL_CUT);
}

#[test]
fn step_out_a_panel_blocked_by_one_mm_can_move_and_retry() {
    retry_blocked("p8561x", 900_000 + 2 * SMALL_CUT - 1_000);
}

fn retry_blocked(tag: &str, edge: i64) {
    let (mut c, span, goes) = blocked_panel(tag, PANEL_TAKE, edge);
    let west = Goes {
        at: v3(GOAL.0 - 1_000_000, 0, GOAL.1),
        ..goes
    };
    let (feet, places) = carried_to(&mut c, span, &west, [Size::Small; 2]);
    let held = grips(&c);
    let got = put_up_to_three_times(&mut c, 0, &west, &feet, &places);
    assert_eq!(got.kind, 1, "put at another place: {got:?}");
    stepped_clear(&c, &west, &feet, &places, &held, [Size::Small; 2]);
    both_walk_off(&mut c, west.at);
    no_window_left_open();
}

/// `x,z` (metres) as the engine prints a point, µm.
fn printed_point(text: &str) -> Vec3 {
    let (x, z) = text.split_once(',').expect("x,z");
    let m = |t: &str| {
        let (whole, mm) = t.split_once('.').expect("metres");
        let sign = if whole.starts_with('-') { -1 } else { 1 };
        sign * (whole.trim_start_matches('-').parse::<i64>().unwrap() * M
            + mm.parse::<i64>().unwrap() * 1000)
    };
    v3(m(x), 0, m(z))
}

/// #7579: a small panel crew whose places are 150 mm inside its cut where the panel goes, beyond the step's cap. The
/// put is refused, and its next is not the same put: set down, each carrier walks to the point it names, then the crew
/// takes the panel again and puts it. Followed to the letter: the set-down leaves both carriers on their class's
/// ground, clear of the panel lying there; each walk ends clear; the take keeps each where it stood; and the same put
/// goes in, nobody stepped.
#[test]
fn step_out_a_panel_crew_past_the_cap_follows_its_next_and_puts_it() {
    let half = 1_011_000;
    let (mut c, span) = panel_crew_from("p7579r", half, &|_| {}, &mut |_, _| {});
    let goes = Goes::point(c.g);
    let (feet, places) = carried_to(&mut c, span, &goes, [Size::Small; 2]);
    let crew = c.crew;
    open_window(&c.w);
    let got = c.hands[0].act("part:put", crew, goes.params());
    say!("the front puts it: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "site.occupied"));
    assert_eq!(rest(&c.w, &[c.fb, c.bb]), feet, "nobody moved");
    close_window(&c, "a refused put");
    let _ = places;
    let next = got
        .detail
        .split_once("next: ")
        .expect("a next")
        .1
        .to_owned();
    let (crew_s, part_s) = (show(crew), show(c.fa));
    let (set_down, rest_of) = next.split_once(", then ").expect("a set-down, then walks");
    assert_eq!(set_down, format!("carry set-down {crew_s}"), "{next}");
    let tail = format!(", then part take {crew_s} {part_s}, then the same put");
    let walks = rest_of.strip_suffix(tail.as_str()).expect(&next);
    let mut to = [None, None];
    for w in walks.split(", ") {
        let (body, point) = w.split_once(" walk to ").expect(w);
        let k = [c.fb, c.bb]
            .iter()
            .position(|b| show(*b) == body)
            .expect(body);
        to[k] = Some(printed_point(point));
    }
    say!("the next: {next}; walks {to:?}");
    let g = c.g;
    // Set down: straight down, the panel lying where it was held, and both carriers still on their class's ground.
    let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "set down: {got:?}");
    let at = rest(&c.w, &[c.fb, c.bb]);
    assert_eq!(
        where_is(&c.w, c.fa).0,
        Some(g),
        "the panel lies on the ground"
    );
    {
        let (copy, rules) = served_copy(&c.w);
        let mut town = committed_town(&copy, rules, g);
        town.prepare_classes([Size::Small]).unwrap();
        for (k, p) in at.iter().enumerate() {
            assert!(
                town.surfaces_for(Size::Small).unwrap()[&g].holds([p.x, p.z]),
                "carrier {k} is on its class's ground after the set-down: {p:?}"
            );
        }
    }
    for (k, p) in to.iter().enumerate() {
        if let Some(p) = p {
            c.hands[k].walk_to(g, *p);
            let got = socket_end(&mut c.hands[k].s);
            assert_eq!(got.kind, 1, "carrier {k} walks to {p:?}: {got:?}");
        }
    }
    let stood = rest(&c.w, &[c.fb, c.bb]);
    let got = c.hands[0].act("part:take", crew, BTreeMap::from([(1, c.fa.to_value())]));
    assert_eq!(got.kind, 1, "taken again: {got:?}");
    let feet2 = rest(&c.w, &[c.fb, c.bb]);
    assert_eq!(feet2, stood, "a take moves nobody");
    open_window(&c.w);
    let got = c.hands[0].act("part:put", crew, goes.params());
    say!("the put again: {got:?}");
    assert_eq!(got.kind, 1, "the put goes in: {got:?}");
    let ends = rest(&c.w, &[c.fb, c.bb]);
    for (k, end) in ends.iter().enumerate() {
        say!("carrier {k}: {} µm from the middle", plan(*end, goes.at));
        assert!(
            !goes.cuts(&c.w, c.fa, *end, Size::Small.radius_mm()),
            "carrier {k} ends beyond its own class's cut"
        );
    }
    close_window(&c, "the put");
    both_walk_off(&mut c, goes.at);
    no_window_left_open();
}

/// A holder with one place for a panel at its middle, 0.1 m up (a kind of this test's own, not a rack's).
const PANEL_CRADLE: &str = r#"{"format": "souls-entry/1", "kind": "yard:panel_cradle", "owner": "thing",
  "slots": {"panel": {"admits": "thing", "kinds": ["yard:panel"], "most": 1, "at_mm": [0, 100, 0]}},
  "geometry": {"under": "open", "bounds_mm": [400, 300, 600]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// How near another body may be to a point the third Soul is sent to, µm, for its walk to say how the ground is there:
/// two standard bodies' radii and 0.14 m, which a granted standing spot keeps, and 0.1 m to spare.
const NOBODY_NEAR: i64 = 2 * HUMAN_RADIUS * 1000 + 240_000;

/// The third Soul ([`panel_crew_of`] with 3) walks to `to`: its answer, and how far from `to` its body comes to rest.
fn sent(c: &mut StandCrew, to: Vec3) -> (Got, i64) {
    let g = c.g;
    c.hands[2].walk_to(g, to);
    let got = socket_end(&mut c.hands[2].s);
    let third = body_of(&c.w, c.w.souls[2]);
    let at = rest(&c.w, &[third])[0];
    (got, plan(at, to))
}

/// Every Soul's body and how far it is from `to`, said; no body but the third Soul's is within [`NOBODY_NEAR`] of it.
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

/// The third Soul sent to `to` exactly: first 0.3 m off it on the `side` of x, then in legs of at most 65 mm (each
/// within the 50 mm a walk ends short by, rounded to whole millimetres). Its last answer and how far from `to` it is.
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

/// A small panel crew ([`panel_crew_of`]) and a third Soul of the small class too, so it may stand wherever a carrier
/// of the crew may. With `cradle`, a [`PANEL_CRADLE`] at [`GOAL`] and where the panel goes is its place; else the point.
fn panel_crew_and_a_third(tag: &str, cradle: bool) -> (StandCrew, i64, Goes) {
    let mut holder = None;
    let (mut c, span) = panel_crew_of(
        tag,
        3,
        &|d| std::fs::write(d.join("yard_panel_cradle.json"), PANEL_CRADLE).unwrap(),
        &mut |edit, y| {
            if cradle {
                holder = Some(edit(vec![on_ground(y.w, y.rules, "yard:panel_cradle", GOAL)])[&1]);
            }
        },
    );
    wear_preset(&mut c.hands[2], SMALL);
    let goes = match holder {
        None => Goes::point(c.g),
        Some(holder) => {
            let (copy, _) = served_copy(&c.w);
            let t = copy.tree();
            let (slot, at) =
                slot_points(t, t.handle(holder).unwrap(), t.handle(c.g).unwrap()).unwrap()[0];
            Goes {
                node: holder,
                slot: Some(slot),
                at: v3(at.x, 0, at.z),
            }
        }
    };
    (c, span, goes)
}

/// How near the small third Soul comes to the middle of a standing panel's face, at least, µm, once the ground is cut
/// round it: half the panel's thickness (20 mm) and a small body's cut ([`SMALL_CUT`]), less 11 mm (a walk may end
/// short by 10 mm, and the cut's 1).
const PANEL_FACE_NEAREST: i64 = 20_000 + SMALL_CUT - 11_000;

/// #7584 (as `cut_again_after_the_put` was on a frame before #7566): the running world's walkers' ground is cut again
/// round a panel a small crew put standing. Before the put the small third Soul walks to a point on the panel's face
/// line and to a control 1.5 m beyond; after it, and again with the crew gone, the control is reached and the point is
/// not: it stops at least [`PANEL_FACE_NEAREST`] from it. Then it stands exactly where each carrier ended, with nobody
/// near, and on a control beside it.
fn panel_cut_again_after_the_put(c: &mut StandCrew, span: i64, goes: &Goes, what: &str) {
    let face = v3(goes.at.x + 572_000, 0, goes.at.z);
    let control = v3(face.x, 0, goes.at.z + 1_500_000);
    let away = v3(face.x, 0, goes.at.z + 3 * M);
    for (to, name) in [(face, "the face"), (control, "the control")] {
        let (got, off) = sent(c, to);
        say!("{what}, before the put: sent to {name} {to:?}: {off} µm off, {got:?}");
        assert!(
            got.kind == 1 && off <= 60_000,
            "SETUP: {name} is reached before"
        );
    }
    let (got, off) = sent(c, away);
    assert!(got.kind == 1 && off <= 60_000, "SETUP: away again: {got:?}");
    let (feet, places) = carried_to(c, span, goes, [Size::Small; 2]);
    let held = grips(c);
    let got = put_up_to_three_times(c, 0, goes, &feet, &places);
    assert_eq!(got.kind, 1, "{what}: {got:?}");
    let ends = stepped_clear(c, goes, &feet, &places, &held, [Size::Small; 2]);
    open_window(&c.w);
    let (got, off) = sent(c, control);
    say!("{what}, after the put: sent to the control: {off} µm off, {got:?}");
    assert!(
        got.kind == 1 && off <= 60_000,
        "the control is reached after"
    );
    let (got, off) = sent(c, face);
    say!("{what}, after the put: sent to the face: {off} µm off, {got:?}");
    assert!(
        off >= PANEL_FACE_NEAREST,
        "{what}: the running ground is not cut round the panel: the third Soul got to {off} µm from its face's middle"
    );
    let crew = c.crew;
    for k in 0..2 {
        let got = c.hands[k].act("activity:leave", crew, BTreeMap::new());
        say!("{what}: carrier {k} leaves the crew: {got:?}");
    }
    walk_both_off(c, goes.at);
    nobody_near(c, control, "the control");
    nobody_near(c, face, "the face");
    let (got, off) = sent(c, control);
    say!("{what}, the crew gone: sent to the control: {off} µm off, {got:?}");
    assert!(got.kind == 1 && off <= 60_000, "the control, the crew gone");
    let (got, off) = sent(c, face);
    say!("{what}, the crew gone: sent to the face: {off} µm off, {got:?}");
    assert!(
        off >= PANEL_FACE_NEAREST,
        "{what}: with the crew gone, the third Soul got to {off} µm from the face's middle: it was not the ground"
    );
    // Each carrier's own point at the put's end, on the same running ground, with nobody near: the third Soul, of the
    // carriers' class, stands on it exactly (to the whole millimetre, rounded outward). Beside each, a control 0.3 m
    // further out.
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

/// #7584: the running ground is cut again after a small crew puts a panel standing at a point.
#[test]
fn step_out_a_panel_the_running_ground_is_cut_again_after_a_put_at_a_point() {
    let (mut c, span, goes) = panel_crew_and_a_third("p7584g", false);
    panel_cut_again_after_the_put(&mut c, span, &goes, "a panel put at a point");
    no_window_left_open();
}

/// #7584: and after a put of the panel into a place, a holder of this test's own (not a rack).
#[test]
fn step_out_a_panel_the_running_ground_is_cut_again_after_a_put_into_a_place() {
    let (mut c, span, goes) = panel_crew_and_a_third("p7584j", true);
    panel_cut_again_after_the_put(&mut c, span, &goes, "a panel put into a place");
    no_window_left_open();
}

/// Half a frame's width over its posts' outsides, µm: 1.219 m wide.
const FRAME_HALF: i64 = 610_000;

/// #7566, #7579: a crew whose two wear `worn` takes a frame standing from as near as each one's own class's walkers'
/// ground lets it stand (10 mm beyond its cut of the frame), carries it to a point and puts it there standing. Each
/// one's place is where it stood from the frame at the take, beyond its own class's cut of the same footprint, whatever
/// the other's class: the put goes in at once and nobody is stepped (each ends where it stood or at its place).
fn crew_puts_a_frame(tag: &str, worn: [Option<&str>; 2]) {
    let classes = worn.map(class_worn);
    let mut c = crew_in_the_yard(tag, &|_| {}, &mut |_, _| None, worn);
    let halves = classes.map(|s| FRAME_HALF + (s.radius_mm() + sim::ground::CUT_ROOM + 10) * 1000);
    let span = taken_again(tag, &mut c, halves);
    let goes = Goes::point(c.g);
    // Led so the frame's middle is over the point: the front as far east of it as it stood from the frame.
    let (end, _) = c.led(v3(goes.at.x + halves[0], 0, goes.at.z), span);
    assert_eq!(end.kind, 1, "carried to where it goes: {end:?}");
    let at = rest(&c.w, &[c.fb, c.bb]);
    let feet = [at[0], at[1]];
    let places = places_at(&c, halves, &goes);
    for k in 0..2 {
        let inside = goes.cuts(&c.w, c.fa, places[k], classes[k].radius_mm());
        say!(
            "carrier {k} ({:?}): stood {} µm from the frame's middle at the take; feet {:?}; place {:?}, {} µm from \
             the middle, inside its own class's cut: {inside}",
            classes[k],
            halves[k],
            feet[k],
            places[k],
            plan(places[k], goes.at),
        );
        assert!(!inside, "carrier {k}'s place is beyond its own class's cut");
    }
    let held = grips(&c);
    open_window(&c.w);
    let crew = c.crew;
    let got = c.hands[0].act("part:put", crew, goes.params());
    say!("the front puts it: {got:?}");
    assert_eq!(got.kind, 1, "put at the point at once: {got:?}");
    assert_eq!(where_is(&c.w, c.fa).0, Some(goes.node), "in its place");
    let ends = rest(&c.w, &[c.fb, c.bb]);
    let (copy, rules) = served_copy(&c.w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(c.fa).unwrap(), t.handle(c.g).unwrap()).unwrap();
    let mut town = committed_town(&copy, rules, c.g);
    town.prepare_classes(classes).unwrap();
    for (k, (body, end)) in [c.fb, c.bb].iter().zip(&ends).enumerate() {
        let grip = x.point(held[body]).unwrap();
        say!(
            "carrier {k}: ends {end:?}, {} µm from its feet, {} µm from its place, {} µm from its hold",
            plan(*end, feet[k]),
            plan(*end, places[k]),
            plan(*end, grip)
        );
        // Not stepped: where it stood, or walked to its place (to the millimetre: the place worked out here is the
        // engine's to within its turn's rounding).
        assert!(
            *end == feet[k] || plan(*end, places[k]) <= 1_000,
            "carrier {k} is not stepped: it ends where it stood or at its place"
        );
        assert!(
            !goes.cuts(&c.w, c.fa, *end, classes[k].radius_mm()),
            "carrier {k} ends beyond its own class's cut"
        );
        assert!(
            town.surfaces_for(classes[k]).unwrap()[&c.g].holds([end.x, end.z]),
            "carrier {k} is on its class's ground"
        );
        assert!(plan(*end, grip) <= GRIP_REACH, "carrier {k} reaches");
    }
    close_window(&c, "the put");
    both_walk_off(&mut c, goes.at);
    no_window_left_open();
}

/// A crew of two large bodies.
#[test]
fn step_out_a_large_crews_frame_needs_no_step() {
    crew_puts_a_frame("p7566l", [Some(LARGE), Some(LARGE)]);
}

/// A small front and a standard back.
#[test]
fn step_out_a_mixed_crews_frame_small_and_standard() {
    crew_puts_a_frame("p7566s", [Some(SMALL), None]);
}

/// #7579: a small front and a large back. Before, its places were half its span either side of the frame's middle, so
/// the large back's was 140 mm inside its own class's cut: refused `site.occupied` for good.
#[test]
fn step_out_a_mixed_crews_frame_small_and_large() {
    crew_puts_a_frame("p7579m", [Some(SMALL), Some(LARGE)]);
}

/// #7579: a large front and a standard back (the large front's place was 100 mm inside its own class's cut).
#[test]
fn step_out_a_mixed_crews_frame_large_and_standard() {
    crew_puts_a_frame("p7579n", [Some(LARGE), None]);
}
