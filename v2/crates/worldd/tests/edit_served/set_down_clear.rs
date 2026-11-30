//! #5618, a set-down leaves its carriers where a restart moves them, on a served world by Souls' intents. The running
//! ground is not cut round a part that was set down, and the ground a restart builds is, so "held by the live ground"
//! is never used here. What counts is the world's own `souls:restarted`: it needs no position. A position is used only
//! in a start whose readings passed the check in [`Checks`].
use super::*;
use replica::pose::Frame;
use replica::world_model::show;
use sim::ground::HUMAN_RADIUS;
use sim::ground::scene::{Xz, cut_at, slot_points, stands_in_at, within, xform_to};
use leave::clear_out;

/// Where the frame is set down to be taken again, µm.
const YARD: (i64, i64) = (52_000_000, -28_000_000);
/// Where it is set down for the test, with nothing near it, µm.
const OPEN: (i64, i64) = (56_000_000, -28_000_000);
/// Where the things that block a side are, µm.
const BLOCKERS: (i64, i64) = (60_000_000, -28_000_000);
/// Beyond a carrier's place, how much of its way out is left before what blocks it, µm. A crew 1.77 m wide needs about
/// 67 mm, so this is too little, and that is under [`CAP`], so the cap alone is not what stops it.
const ROOM: i64 = 40_000;
/// The same with a thing on one side only, µm.
const ROOM_ONE: i64 = 10_000;
/// The farthest a carrier would be stepped (#5612's cap for a put), µm.
const CAP: i64 = 100_000;
/// The real `carry grip` takes tried, set before any run.
const GRIPS: usize = 24;

const TRESTLE: &str = r#"{"format": "souls-entry/1", "kind": "yard:trestle", "owner": "thing",
  "slots": {"rail": {"admits": "thing", "kinds": ["yard:rail"], "most": 1, "at_mm": [0, 700, 0]}},
  "geometry": {"under": "open", "bounds_mm": [120, 900, 2620],
               "solids_mm": [[0, -1250, 60, 60, 0, 0, 900], [0, 1250, 60, 60, 0, 0, 900]]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;
const RAIL: &str = r#"{"format": "souls-entry/1", "kind": "yard:rail", "owner": "thing",
  "state": {"hold_crew": {"n": 28, "type": "int", "unit": "count", "default": 2, "audience": {"rule": "everyone"}}},
  "points": {"grip_l": {"role": "grip", "at_mm": [0, 30, -1000]}, "grip_r": {"role": "grip", "at_mm": [0, 30, 1000]}},
  "geometry": {"bounds_mm": [60, 60, 2400]},
  "motion": {"how": "two_hands"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// A line that names its test: tests run side by side.
macro_rules! say {
    ($($t:tt)*) => {{
        let name = std::thread::current();
        let name = name.name().and_then(|n| n.rsplit("::").next()).unwrap_or("?");
        println!("[{name}] {}", format!($($t)*));
    }};
}

#[path = "set_down_leave.rs"]
mod leave;

fn plan(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// Every record of `w`'s log, its inputs too: a checkpoint counts them all.
fn records(w: &Seeded) -> Vec<Vec<u8>> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
}

/// The parts written by records `from` on, those with no effects too: a tick whose only news is where a body is has
/// none, and [`logged`] leaves it out.
fn parts(w: &Seeded, from: usize) -> Vec<replica::effects::Part> {
    records(w)
        .iter()
        .skip(from)
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(r).unwrap())
        .collect()
}

type Fields = BTreeMap<u64, Value>;

/// Each event of one of `names` whose field 1 is one of `bodies`, in records `from` on.
fn events(w: &Seeded, from: usize, names: &[&str], bodies: &[Id]) -> Vec<(String, Id, Fields)> {
    let mut out = Vec::new();
    for p in parts(w, from) {
        for ev in p.effects.iter().flat_map(|e| e.events.iter().flatten()) {
            if !names.contains(&ev.name.as_str()) {
                continue;
            }
            for b in bodies {
                if ev.fields.get(&1) == Some(&b.to_value()) {
                    out.push((ev.name.as_str().to_owned(), *b, ev.fields.clone()));
                }
            }
        }
    }
    out
}

fn point(v: Option<&Value>) -> Vec3 {
    let Some(Value::Array(a)) = v else {
        panic!("a point: {v:?}")
    };
    let n = |v: &Value| match v {
        Value::Uint(n) => i64::try_from(*n).unwrap(),
        Value::Nint(n) => -i64::try_from(*n).unwrap() - 1,
        _ => panic!("a coordinate: {v:?}"),
    };
    Vec3::new(n(&a[0]), n(&a[1]), n(&a[2]))
}

/// The last body row of `body` in every record of the log.
fn last_row(w: &Seeded, body: Id) -> Vec3 {
    let mut at = None;
    for p in parts(w, 0) {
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

/// Each of `bodies` as the running world holds it now, by a whole sync of its tree over its own socket (#5592's way,
/// #5612's reader), never from the log: where it is, and whether it moves. The socket is beside the world's folder.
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
        let node = copy.record(&h).and_then(|b| decode(b).ok());
        let Some(Value::Map(m)) = node.map(|d| d.value) else {
            continue;
        };
        let id = m.get(&1).and_then(|v| replica::effects::read_id(v).ok());
        let Some(id) = id.filter(|i| bodies.contains(i)) else {
            continue;
        };
        // A node's own place, and, once it has moved, its last motion sample, which is where it is now.
        let own = m.get(&7).map(replica::pose::Pose::from_value);
        if let Some(Ok(p)) = own {
            out.insert(id, (p.position, false));
        }
        let moved = m.get(&8).map(replica::pose::HandOff::from_value);
        if let Some(Ok(h)) = moved {
            out.insert(id, (h.pose.position, h.linear != Vec3::ZERO));
        }
    }
    out
}

/// Where `bodies` stand at rest: the running world's own sync ([`live`]) has none of them moving, each one's last body
/// row of every record is the same place to the micrometre, and two such reads 0.6 s apart are the same. Never a
/// moving body's row. None after 30 s.
fn rest(w: &Seeded, bodies: &[Id]) -> Option<Vec<Vec3>> {
    let t0 = Instant::now();
    let mut last = None;
    loop {
        let seen = live(w, bodies);
        let still: Option<Vec<Vec3>> = bodies
            .iter()
            .map(|b| seen.get(b).filter(|(_, moves)| !moves).map(|(p, _)| *p))
            .collect();
        let rows: Vec<Vec3> = bodies.iter().map(|b| last_row(w, *b)).collect();
        let good = still.filter(|s| *s == rows);
        if good.is_some() && good == last {
            return good;
        }
        if t0.elapsed() > Duration::from_secs(30) {
            say!("no reading at rest: the sync {seen:?}, the last rows {rows:?}");
            return None;
        }
        last = good;
        std::thread::sleep(Duration::from_millis(600));
    }
}

/// What the start's readings were checked against, each a place the world states some other way. A start with one
/// wrong uses no position.
#[derive(Default)]
struct Checks {
    good: usize,
    wrong: Vec<String>,
}

impl Checks {
    fn see(&mut self, what: &str, off_um: i64) {
        say!("reading check, {what}: {off_um} µm off");
        if off_um.abs() <= 1_000 {
            self.good += 1;
        } else {
            self.wrong.push(format!("{what}: {off_um} µm"));
        }
    }

    /// After a walk of `body`'s own to `to`, answered done: how far the reading is from the target is what the world
    /// says it is at its end (`souls:move-ended`, field 7, mm).
    fn walk_end(&self, w: &Seeded, body: Id, to: Vec3, at: Vec3, what: &str) {
        let said = events(w, 0, &["souls:move-ended"], &[body])
            .pop()
            .and_then(|(_, _, f)| match f.get(&7) {
                Some(Value::Uint(mm)) => Some(*mm as i64 * 1000),
                _ => None,
            });
        let old = body_at(w, body);
        say!(
            "{what}: the reading is {} µm from its target, the world says {said:?}; `body_at` (not used) differs from the reading by {} µm",
            plan(to, at),
            plan(old, at)
        );
        // It decides nothing: it is rounded down, and up to 0.285 mm past that is not explained (stage 1).
    }

    /// While the crew holds its part at rest: its node is half way between its two ends.
    fn crew_middle(&mut self, c: &StandCrew, at: &[Vec3], what: &str) {
        let node = where_is(&c.w, c.crew).2;
        let mid = v3((at[0].x + at[1].x) / 2, 0, (at[0].z + at[1].z) / 2);
        self.see(what, plan(node, mid));
    }
}

thread_local! {
    /// What [`serve_env`] passes as `--checkpoint-every`, if anything: a short world's log is far under the default.
    pub(super) static EVERY: std::cell::Cell<Option<&'static str>> = const { std::cell::Cell::new(None) };
}

/// What blocks the carriers' ways out, east of them (the front's side), and for `Walls` west of them as well.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Open,
    /// Open ground, with a span so short that [`CAP`] can't clear either carrier.
    Far,
    Wall,
    Walls,
    /// Two walls as far apart as in run 2 of stage 1, for a crew about 1.70 m wide (past the cap).
    Near,
    Body,
    Beam,
    Rail,
}

/// How a start ends: the two carriers walk off in the running world, or it is stopped and started again from each kind
/// of start, each in its own folder.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    Live,
    Restarts,
}

/// A thing in the way: its ring on the plan and its heights, µm.
type Boxed = ([Xz; 4], [i64; 2]);

/// The box of `part`, a kind of bounds `[w, h, d]` mm that stands on its origin.
fn part_box(w: &Seeded, part: Id, [bw, bh, bd]: [i64; 3]) -> Boxed {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(part).unwrap(), t.handle(w.ground).unwrap()).unwrap();
    let (hx, hz) = (bw * 500, bd * 500);
    let c = |u: i64, v: i64| {
        let p = x.point(Vec3::new(u, 0, v)).unwrap();
        [p.x, p.z]
    };
    (
        [c(-hx, -hz), c(hx, -hz), c(hx, hz), c(-hx, hz)],
        [x.pos.y, x.pos.y + bh * 1000],
    )
}

/// A creator's place of `kind` in `holder`'s slot, or on the ground at (x, z) µm, the batch's name `name`.
fn place(name: u64, y: &Yard<'_>, kind: &str, at: Result<(Id, u64), (i64, i64)>) -> Op {
    let kind = y
        .rules
        .kinds
        .keys()
        .find(|k| k.starts_with(&format!("{kind}@")))
        .unwrap_or_else(|| panic!("the kind {kind}"))
        .clone();
    let (parent, slot, position, support) = match at {
        Ok((holder, slot)) => (holder, Some(slot), Vec3::ZERO, Support::Slot),
        Err((x, z)) => (
            y.w.ground,
            None,
            Vec3::new(x, 0, z),
            Support::Surface {
                surface: y.w.ground,
                height: 0,
            },
        ),
    };
    Op::Place {
        name,
        kind: Name::new(&kind).unwrap(),
        parent: Ref::Node(parent),
        at: Spot {
            slot,
            position,
            orientation: Quat::IDENTITY,
            support,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

/// How far apart `Side::Walls` puts its two faces: a crew about 1.77 m wide, its bodies' room and [`ROOM`] each side.
const WALLS_APART: i64 = 1_770_000 + 2 * (341_000 + ROOM);

/// The world, its crew of two holding frame A (and two more Souls), with `side`'s things placed by the creator before the
/// crew is made, and their boxes.
fn yard(tag: &str, side: Side) -> (StandCrew, Vec<Boxed>) {
    let bay = (side == Side::Beam).then_some((BLOCKERS.0 / M, BLOCKERS.1 / M));
    let entries = |d: &Path| {
        if side == Side::Rail {
            std::fs::write(d.join("yard_trestle.json"), TRESTLE).unwrap();
            std::fs::write(d.join("yard_rail.json"), RAIL).unwrap();
        }
    };
    let mut made: Vec<Id> = Vec::new();
    let mut boxes: Vec<Boxed> = Vec::new();
    let wall_box = |x: i64, z: i64| {
        let (hx, hz) = (500_000, 100_000);
        (
            [
                [x - hx, z - hz],
                [x + hx, z - hz],
                [x + hx, z + hz],
                [x - hx, z + hz],
            ],
            [0, 2_500_000],
        )
    };
    EVERY.set(Some("2048"));
    let c = stand_crew_by(tag, 4, bay, &entries, &mut |edit, y| {
        let (x, z) = BLOCKERS;
        match side {
            Side::Open | Side::Far | Side::Body => {}
            Side::Wall | Side::Walls | Side::Near => {
                let mut at = vec![x + 500_000];
                match side {
                    Side::Walls => at.push(x - WALLS_APART - 500_000),
                    Side::Near => at.push(x - (1_703_000 + 2 * (341_000 + ROOM)) - 500_000),
                    _ => {}
                }
                for x in at {
                    edit(vec![wall(y.w, x, z)]);
                    boxes.push(wall_box(x, z));
                }
            }
            Side::Beam => {
                let bay = y.bay.unwrap();
                let ops = [
                    ("mars:rack_upright", "upright_a"),
                    ("mars:rack_upright", "upright_b"),
                    ("mars:rack_beam", "beam_low_l"),
                    ("mars:rack_beam", "beam_low_r"),
                    ("mars:rack_beam", "beam_high_l"),
                    ("mars:rack_beam", "beam_high_r"),
                ];
                let ops = (1..)
                    .zip(ops)
                    .map(|(k, (kind, s))| place(k, &y, kind, Ok((bay, y.slots[s]))))
                    .collect();
                let names = edit(ops);
                made.extend((3..=6).map(|k| names[&k]));
            }
            Side::Rail => {
                let trestle = edit(vec![place(1, &y, "yard:trestle", Err((x, z)))])[&1];
                let slot = {
                    let (copy, _) = served_copy(y.w);
                    let t = copy.tree();
                    let (h, g) = (t.handle(trestle).unwrap(), t.handle(y.w.ground).unwrap());
                    slot_points(t, h, g).unwrap()[0].0
                };
                made.push(edit(vec![place(1, &y, "yard:rail", Ok((trestle, slot)))])[&1]);
            }
        }
        None
    });
    EVERY.set(None);
    let bounds = if side == Side::Beam {
        [51, 102, 2743]
    } else {
        [60, 60, 2400]
    };
    boxes.extend(made.iter().map(|p| part_box(&c.w, *p, bounds)));
    (c, boxes)
}

/// Both carriers walk to `f` and `b` as anyone would; each answered done, at rest, its reading checked.
fn pair_to(
    c: &mut StandCrew,
    to: [Vec3; 2],
    k: &mut Checks,
    what: &str,
) -> Result<Vec<Vec3>, String> {
    let g = c.g;
    for (h, p) in c.hands.iter_mut().zip(to) {
        // Not a crew's walk: it names no crew.
        h.crew = None;
        h.walk_to(g, p);
    }
    for (n, h) in c.hands.iter_mut().take(2).enumerate() {
        let got = socket_end(&mut h.s);
        if got.kind != 1 {
            return Err(format!("{what}: carrier {n}: {got:?}"));
        }
    }
    let at = rest(&c.w, &[c.fb, c.bb]).ok_or(format!("{what}: not at rest"))?;
    for (n, (body, (to, at))) in [c.fb, c.bb].iter().zip(to.iter().zip(&at)).enumerate() {
        k.walk_end(&c.w, *body, *to, *at, &format!("{what}, carrier {n}"));
    }
    Ok(at)
}

/// The crew, asked by its front, carries its part so that its middle is at (x, z).
fn carry(c: &mut StandCrew, x: i64, z: i64, span: i64, what: &str) -> Result<(), String> {
    c.hands[0].crew = Some(c.crew);
    let (end, _) = c.led(v3(x + span / 2, 0, z), span);
    match end.kind {
        1 => Ok(()),
        _ => Err(format!("{what}: {end:?}")),
    }
}

/// Frame A carried off its stand and set down in the yard.
fn to_yard(c: &mut StandCrew) -> Result<(), String> {
    let both = [c.fb, c.bb];
    let at = rest(&c.w, &both).ok_or("the crew is not at rest")?;
    let span = plan(at[0], at[1]);
    let x = (at[0].x + at[1].x) / 2;
    carry(c, x, at[0].z - FRAME_OUT, span, "out of the stand")?;
    carry(c, YARD.0, at[0].z - FRAME_OUT, span, "beside the yard")?;
    carry(c, YARD.0, YARD.1, span, "to the yard")?;
    let crew = c.crew;
    let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
    if got.kind != 1 {
        return Err(format!("set down in the yard: {got:?}"));
    }
    Ok(())
}

/// The crew takes frame A again where it stands, with its carriers where they are; its readings and how far apart the
/// two stand.
fn take_again(c: &mut StandCrew, k: &mut Checks) -> Result<(Vec<Vec3>, i64), String> {
    let both = [c.fb, c.bb];
    let before = rest(&c.w, &both).ok_or("not at rest before the take")?;
    let (crew, part) = (c.crew, c.fa);
    let got = c.hands[0].act("part:take", crew, BTreeMap::from([(1, part.to_value())]));
    if got.kind != 1 {
        return Err(format!("taken again: {got:?}"));
    }
    let at = rest(&c.w, &both).ok_or("not at rest after the take")?;
    say!(
        "the take moved them {} and {} µm by the readings",
        plan(before[0], at[0]),
        plan(before[1], at[1])
    );
    k.crew_middle(
        c,
        &at,
        "after the take, the crew's node and the two carriers' middle",
    );
    Ok((at.clone(), plan(at[0], at[1])))
}

/// A crew of a stated span: its carriers sent to `sent` µm each side of the frame's middle for the take (a walk may end
/// up to 50 mm short), then the frame carried to `to`, which is asked with its span.
fn stated(
    c: &mut StandCrew,
    k: &mut Checks,
    sent: i64,
    west: bool,
    to: impl Fn(i64) -> (i64, i64),
) -> Result<i64, String> {
    to_yard(c)?;
    let mid = where_is(&c.w, c.fa).2;
    let ends = |d: i64| [v3(mid.x + d, 0, mid.z), v3(mid.x - d, 0, mid.z)];
    // Off first: a walk of 50 mm or less ends where it starts.
    pair_to(c, ends(1_500_000), k, "off its edges")?;
    pair_to(c, ends(sent), k, "to the stated span")?;
    let (_, span) = take_again(c, k)?;
    say!(
        "stated span, not a client's own grip: sent to {sent} µm each side, {span} µm apart by the readings"
    );
    let (x, z) = to(span);
    // The way in: from the west along the frame's line, so the load never crosses an assembly's own frames or legs,
    // or else from the north, square to the frame, between things on both its sides.
    let (bx, bz) = if west { (x - 3 * M, z) } else { (x, z + 3 * M) };
    carry(c, bx, bz, span, "beside where it goes")?;
    carry(c, x, z, span, "where it goes")?;
    Ok(span)
}

/// Which carriers are inside the ground a restart cuts round the part where it rests, and which are in its own boxes,
/// by the engine's own code and the part's own pose.
fn inside(c: &StandCrew, at: &[Vec3]) -> Vec<(bool, bool)> {
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let p = t.node(t.handle(c.fa).unwrap()).unwrap().place().unwrap();
    let to = Frame {
        node: c.g,
        slot: None,
    };
    at.iter()
        .map(|b| {
            let args = (p.position, p.orientation);
            let cut = cut_at(t, c.g, c.fa, to, args.0, args.1, HUMAN_RADIUS, *b).unwrap();
            let in_it = stands_in_at(t, c.g, c.fa, to, args.0, args.1, HUMAN_RADIUS, *b).unwrap();
            (cut, in_it)
        })
        .collect()
}

/// The world's own moves of a body, as its events name them.
const MOVED: [&str; 6] = [
    "souls:walk-out",
    "souls:walked-out",
    "souls:step-aside",
    "souls:make-way",
    "souls:shoulder-turn",
    "souls:restarted",
];

/// Every event, by name, that is on one of `bodies` or names one, in records `from` on: not only the names this test
/// knows as moves.
fn words(w: &Seeded, from: usize, bodies: &[Id]) -> BTreeMap<String, usize> {
    let ids: Vec<Value> = bodies.iter().map(|b| b.to_value()).collect();
    let mut out = BTreeMap::new();
    for p in parts(w, from) {
        for e in &p.effects {
            for ev in e.events.iter().flatten() {
                if bodies.contains(&e.envelope.node) || ev.fields.values().any(|v| ids.contains(v))
                {
                    *out.entry(ev.name.as_str().to_owned()).or_insert(0) += 1;
                }
            }
        }
    }
    out
}

/// How many rows of `body` in records `from` on are not at `base`, and the farthest from it, µm.
fn rows_off(w: &Seeded, from: usize, body: Id, base: Vec3) -> (usize, i64) {
    let mut out = (0, 0);
    for p in parts(w, from) {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == body && pose.position != base {
                    out = (out.0 + 1, out.1.max(plan(pose.position, base)));
                }
            }
        }
    }
    out
}

/// One walk of carrier `n` to `to`, by its own intent: the answer's kind, its words and how far it went, µm.
fn one_walk(c: &mut StandCrew, n: usize, to: Vec3) -> Option<(u64, String, i64)> {
    let body = [c.fb, c.bb][n];
    let at = rest(&c.w, &[body])?[0];
    let g = c.g;
    c.hands[n].crew = None;
    c.hands[n].walk_to(g, to);
    let got = socket_end(&mut c.hands[n].s);
    let after = rest(&c.w, &[body])?[0];
    Some((
        got.kind,
        format!("{} {}", got.reason, got.detail),
        plan(at, after),
    ))
}

/// Carrier `n` walks 1 m: away from `mid` first (along z first when a side is blocked). A first walk of 980 mm is
/// enough. After a shorter or refused one, its named next is followed as written, when it has one; if that does not get
/// it out, each other way is tried. What got it out is said, and whether the world named it. How far it went; `None`
/// when no walk went 900 mm.
fn walks_1m(c: &mut StandCrew, n: usize, mid: Vec3, side: Side, what: &str) -> Option<i64> {
    let both = [c.fb, c.bb];
    let out = if n == 0 { M } else { -M };
    let ways = match side {
        Side::Open | Side::Far => [(out, 0), (0, M), (0, -M), (-out, 0)],
        _ => [(0, M), (0, -M), (out, 0), (-out, 0)],
    };
    let mut best = None;
    for (k, (dx, dz)) in ways.into_iter().enumerate() {
        let stood = rest(&c.w, &both)?;
        let at = stood[n];
        let to = v3(at.x + dx, 0, at.z + dz);
        let (kind, said, went) = one_walk(c, n, to)?;
        say!(
            "{what}: carrier {n} ({} µm from the middle) walks by ({dx}, {dz}): {kind} {said}; {went} µm by the readings",
            plan(at, mid)
        );
        if kind == 1 && went >= 980_000 {
            say!(
                "{what}: carrier {n} GOT OUT by way {k}, by ({dx}, {dz}); {}",
                if k == 0 {
                    "its first walk"
                } else {
                    "a way the world did not name"
                }
            );
            return Some(went);
        }
        if kind == 1 && went >= 900_000 {
            best = best.max(Some(went));
        }
        if kind != 1 {
            // Where the two stood and ended, and where the ground built whole from the tree holds a body on the way.
            let rel = |p: Vec3| (p.x - mid.x, p.z - mid.z);
            let ended = rest(&c.w, &both)?;
            let (copy, rules) = served_copy(&c.w);
            let town = committed_town(&copy, rules, c.g);
            let shut: Vec<i64> = (0..=10)
                .filter(|s| {
                    let p = [at.x + dx * s / 10, at.z + dz * s / 10];
                    !town.surfaces[&c.g].holds(p)
                })
                .map(|s| s * 100)
                .collect();
            say!(
                "{what}: REFUSED walk of carrier {n}, from the middle: it stood {:?} and ended {:?}, the other stood {:?} and ended {:?}, its goal {:?}; mm along the way where the ground built whole holds no body: {shut:?}",
                rel(at),
                rel(ended[n]),
                rel(stood[1 - n]),
                rel(ended[1 - n]),
                rel(to)
            );
        }
        if said.contains("next: walk there again") {
            let (kind, said, went) = one_walk(c, n, to)?;
            say!(
                "{what}: carrier {n} follows its named next, walk there again: {kind} {said}; {went} µm by the readings"
            );
            if kind == 1 && plan(rest(&c.w, &both)?[n], to) <= 50_000 {
                say!("{what}: carrier {n} GOT OUT by the next the world named");
                return Some(plan(at, to));
            }
        }
    }
    say!("{what}: carrier {n} went {best:?} µm at most in one answered walk, of the ways tried");
    best
}

/// A copy of the world folder `from` in a new folder, its checkpoints left out when `log_only`. Nothing is removed.
fn copy_world(from: &Path, to: &Path, log_only: bool) {
    std::fs::create_dir(to).expect("a new folder");
    for f in std::fs::read_dir(from).unwrap().flatten() {
        let kind = f.file_type().unwrap();
        if kind.is_dir() && !(log_only && f.file_name() == "checkpoints") {
            copy_world(&f.path(), &to.join(f.file_name()), log_only);
        } else if kind.is_file() {
            std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
        }
    }
}

fn newest_checkpoint(dir: &Path) -> Option<usize> {
    std::fs::read_dir(dir.join("checkpoints"))
        .ok()?
        .flatten()
        .filter_map(|f| f.file_name().to_str()?.strip_prefix("ckpt-")?.parse().ok())
        .max()
}

/// A start's result: whether it counts, and if not why; what failed, if anything; and anyone who could not walk.
#[derive(Default)]
struct Result_ {
    not_counted: Option<String>,
    failed: Vec<String>,
    stuck: Vec<String>,
    /// How far each reading before the stop was from the `from` a restart wrote for that carrier, µm.
    compared: Vec<i64>,
}

/// The reader's known case: every `from` a restart wrote was where the reading had that carrier, to the µm.
fn reader_agrees(r: &Result_) {
    say!(
        "READER: {} readings compared with the world's `from`: {:?} µm off",
        r.compared.len(),
        r.compared
    );
    assert!(
        r.compared.iter().all(|off| *off == 0),
        "STOP: a reading disagrees with the world's `from`: {:?}",
        r.compared
    );
}

/// Why a start is not blocked, if it is not: a carrier that should be blocked stood clear of the cut to come, or the
/// engine's own search ([`clear_out`]) finds it a point. That search is asked as the set-down would ask it: from the
/// crew's `node` through where the carrier stood, with the part's real resting turn. A point counts when `free` says a
/// body can go straight there. No hold is asked to reach it, so it can only find more points than the world would.
fn not_blocked(
    c: &StandCrew,
    side: Side,
    node: Vec3,
    before: &[Vec3],
    was: &[(bool, bool)],
    free: &dyn Fn(Vec3, Vec3) -> bool,
) -> Option<String> {
    for (n, at) in before.iter().enumerate() {
        let search = |open: &dyn Fn(Vec3) -> bool| {
            clear_out(node, &[*at], &|p| Ok(inside(c, &[p])[0].0), None, &|p| {
                Ok(open(p))
            })
            .expect("the search")
        };
        let (alone, found) = (search(&|_| true), search(&|p| free(*at, p)));
        say!(
            "carrier {n}: on its real line from the crew's node, the engine's search finds {found:?} ({:?} µm out); with nothing in the way {alone:?}",
            found.map(|p| plan(p, *at))
        );
        let asked = n == 0 || matches!(side, Side::Walls | Side::Near | Side::Far);
        if asked && (!was[n].0 || found.is_some()) {
            return Some(format!(
                "carrier {n} is not blocked: inside the cut {}, the engine's search finds {found:?}",
                was[n].0
            ));
        }
        // A block is shown only where the cap alone is not what stops the carrier.
        if asked && !matches!(side, Side::Near | Side::Far) && alone.is_none() {
            return Some(format!(
                "carrier {n} is past the cap: a block is not what stops it"
            ));
        }
    }
    None
}

/// Metres as a put's refusal prints them.
fn printed(v: i64) -> String {
    let sign = if v < 0 { "-" } else { "" };
    format!("{sign}{}.{:03}", v.abs() / M, v.abs() % M / 1000)
}

/// The put of the crew's part where it is held, asked before the set-down: refused `site.occupied`, naming a carrier
/// that should be blocked, its place the one worked out here as the engine works it out, from the part's real turn in
/// the crew's slot (a put at a point turns the part straight, so it may not be the set-down's place). Why not, if not.
fn put_refused(c: &mut StandCrew, span: i64, side: Side) -> Option<String> {
    let node = where_is(&c.w, c.crew).2;
    let (held, conj) = {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        let p = t.node(t.handle(c.fa).unwrap()).unwrap().place().unwrap();
        let [w, x, y, z] = p.orientation.parts();
        (p, Quat::new(w, -x, -y, -z).expect("not a half turn"))
    };
    let off = conj.rotate(held.position).unwrap();
    let places = [span / 2, -(span / 2)].map(|d| {
        let o = conj.rotate(Vec3::new(d, 0, 0)).unwrap();
        v3(node.x - off.x + o.x, 0, node.z - off.z + o.z)
    });
    say!(
        "the held part's turn {:?}; the places a put here gives, worked out: {places:?}",
        held.orientation
    );
    let (crew, g) = (c.crew, c.g);
    let params = BTreeMap::from([
        (1, g.to_value()),
        (3, Value::Array(vec![int(node.x), int(0), int(node.z)])),
    ]);
    let got = c.hands[0].act("part:put", crew, params);
    say!(
        "a put where it is held: {} {} {}",
        got.kind,
        got.reason,
        got.detail
    );
    if got.kind != 2 || got.reason != "site.occupied" {
        return Some(format!(
            "a put here was not refused site.occupied: {} {}",
            got.kind, got.reason
        ));
    }
    let named = [c.fb, c.bb]
        .iter()
        .position(|b| got.detail.starts_with(&format!("{} holds ", show(*b))));
    let Some(n) = named else {
        return Some("the put's refusal names neither carrier".into());
    };
    if n == 1 && !matches!(side, Side::Walls | Side::Near | Side::Far) {
        return Some("the put's refusal names the back, not the blocked front".into());
    }
    let mine = format!("{},{} m", printed(places[n].x), printed(places[n].z));
    match got.detail.split_once("its place ") {
        Some((_, said)) if said.starts_with(&mine) => {
            say!("carrier {n}: the engine's place in its refusal is mine, {mine}");
            None
        }
        said => Some(format!(
            "the engine's place for carrier {n} is not {mine}: {said:?}"
        )),
    }
}

/// From the crew holding its part where it goes: carrier `sender` sets it down, and what follows, live or after both
/// restarts. The start counts only if a carrier stood inside the cut to come. `free`, for a start that is blocked or
/// past the cap: whether a body could go straight from one point to another before the set-down ([`not_blocked`]).
fn down(
    mut c: StandCrew,
    k: &mut Checks,
    sender: usize,
    side: Side,
    end: End,
    boxes: &[Boxed],
    free: Option<&dyn Fn(Vec3, Vec3) -> bool>,
) -> Result_ {
    let mut r = Result_::default();
    let both = [c.fb, c.bb];
    let none = |why: String| Result_ {
        not_counted: Some(why),
        ..Result_::default()
    };
    let Some(before) = rest(&c.w, &both) else {
        return none("not at rest before the set-down".into());
    };
    k.crew_middle(
        &c,
        &before,
        "before the set-down, the crew's node and its middle",
    );
    let node = where_is(&c.w, c.crew).2;
    let from = records(&c.w).len();
    let crew = c.crew;
    let got = c.hands[sender].act("carry:set-down", crew, BTreeMap::new());
    say!(
        "carrier {sender} sends carry set-down: {} {} {}",
        got.kind,
        got.reason,
        got.detail
    );
    if got.kind != 1 {
        return none(format!("the set-down was refused: {got:?}"));
    }
    if where_is(&c.w, c.fa).0 != Some(c.g) {
        return none("answered done, but the part is not on the ground".into());
    }
    let landed = records(&c.w).len();
    let Some(at) = rest(&c.w, &both) else {
        return none("not at rest after the set-down".into());
    };
    let mid = where_is(&c.w, c.fa).2;
    for n in 0..2 {
        say!(
            "carrier {n}: {} µm from the middle before the set-down, {} after; moved {} µm by the readings",
            plan(before[n], mid),
            plan(at[n], mid),
            plan(before[n], at[n])
        );
    }
    let (was, now) = (inside(&c, &before), inside(&c, &at));
    say!(
        "inside the ground to be cut round the part, and its own boxes: before {was:?}, after {now:?}"
    );
    for (n, p) in at.iter().enumerate() {
        for (b, [y0, y1]) in boxes {
            let meets = *y1 > 220_000 && *y0 < 1_800_000;
            if meets && within(b, [p.x, p.z], HUMAN_RADIUS * 1000 - 1) {
                r.failed
                    .push(format!("carrier {n} stands in the thing at {b:?}"));
            }
            say!(
                "carrier {n} is in the thing at {b:?}, heights {y0} to {y1}: {}",
                meets && within(b, [p.x, p.z], HUMAN_RADIUS * 1000 - 1)
            );
        }
    }
    for (name, body, f) in events(&c.w, from, &MOVED, &both) {
        say!(
            "the world moved {} in the running world: {name} {f:?}",
            show(body)
        );
        r.failed
            .push(format!("{name} on {} in the running world", show(body)));
    }
    for (n, body) in both.iter().enumerate() {
        let (rows, far) = rows_off(&c.w, from, *body, before[n]);
        say!(
            "carrier {n}: {rows} rows not where it stood before the set-down, {far} µm off at most"
        );
    }
    say!(
        "every word on or naming a carrier since the set-down: {:?}",
        words(&c.w, from, &both)
    );
    if !k.wrong.is_empty() {
        r.not_counted = Some(format!("its readings failed their check: {:?}", k.wrong));
    } else if k.good == 0 {
        r.not_counted = Some("none of its readings was checked".into());
    } else if let Some(why) = free.and_then(|free| not_blocked(&c, side, node, &before, &was, free))
    {
        r.not_counted = Some(why);
    } else if !was.iter().any(|w| w.0) {
        r.not_counted = Some(format!("no carrier stood inside the cut: {was:?}"));
    }
    say!(
        "{} reading checks agreed within 1 mm, {} did not; not counted: {:?}",
        k.good,
        k.wrong.len(),
        r.not_counted
    );
    if end == End::Live {
        for n in 0..2 {
            if walks_1m(&mut c, n, mid, side, "live").is_none() {
                r.stuck.push(format!("carrier {n}, live"));
            }
        }
        for (name, body, f) in events(&c.w, landed, &MOVED, &both) {
            say!(
                "the world moved {} as they walked off: {name} {f:?}",
                show(body)
            );
            r.failed
                .push(format!("{name} on {} as they walked off", show(body)));
        }
        return r;
    }
    // A checkpoint from at or after the record of the set-down: the fourth Soul walks to and fro to grow the log.
    let t0 = Instant::now();
    let g = c.g;
    let mut step = M;
    while newest_checkpoint(&c.w.dir).is_none_or(|n| n < landed) {
        if t0.elapsed() > Duration::from_secs(60) {
            return none(format!(
                "no checkpoint from record {landed} on: {:?}",
                newest_checkpoint(&c.w.dir)
            ));
        }
        c.hands[3].walk_to(g, v3(46 * M + step, 0, -14 * M));
        let _ = socket_end(&mut c.hands[3].s);
        step = -step;
    }
    let StandCrew {
        w,
        _s,
        hands,
        fa,
        fb,
        bb,
        crew,
        stand,
        bay,
        slots,
        ..
    } = c;
    let sequences: Vec<u64> = hands.iter().map(|h| h.sequence).collect();
    drop(hands);
    // Killed, as a restart's hardest case.
    drop(_s);
    let stopped = records(&w).len();
    if w.dir.join("log.cut").exists() {
        return none("its log was cut: no start from the log alone".into());
    }
    say!(
        "stopped at record {stopped}; the part rested by record {landed}; newest checkpoint {:?}",
        newest_checkpoint(&w.dir)
    );
    for (start, log_only) in [("log", true), ("checkpoint", false)] {
        let name = if log_only { "from-log" } else { "from-ckpt" };
        let home = w.dir.parent().unwrap().join(name);
        std::fs::create_dir(&home).expect("a new folder");
        let dir = home.join("w");
        copy_world(&w.dir, &dir, log_only);
        let w2 = Seeded {
            dir,
            souls: w.souls.clone(),
            root: w.root,
            zone: w.zone,
            ground: w.ground,
            wall: w.wall.clone(),
        };
        let socket = home.join("s");
        let s = serve_with(&w2, &socket, None);
        let line = s.line("restart: ", 120);
        s.line("listening ", 120);
        say!("from the {start}: {line}");
        let from_ckpt = line
            .strip_prefix("restart: checkpoint Some(")
            .and_then(|l| l.split(')').next()?.parse::<usize>().ok());
        let as_meant = match (log_only, from_ckpt) {
            (true, None) => line.starts_with("restart: checkpoint None"),
            (false, Some(n)) => n >= landed,
            _ => false,
        };
        if !as_meant {
            r.not_counted = Some(format!("the start from the {start} was not one: {line}"));
            return r;
        }
        std::thread::sleep(Duration::from_secs(3));
        // First, what needs no position.
        let moved = events(&w2, stopped, &["souls:restarted"], &both);
        for (_, body, f) in &moved {
            let (was, to) = (point(f.get(&4)), point(f.get(&5)));
            let n = usize::from(*body == bb);
            let (copy, _) = served_copy(&w2);
            let t = copy.tree();
            let part = t.node(t.handle(fa).unwrap()).unwrap().place().unwrap();
            let on = Frame {
                node: g,
                slot: None,
            };
            let cut = cut_at(
                t,
                g,
                fa,
                on,
                part.position,
                part.orientation,
                HUMAN_RADIUS,
                was,
            );
            say!(
                "from the {start}: carrier {n}'s `from`, as the world wrote it, is inside the cut by the engine's check: {cut:?}"
            );
            r.compared.push(plan(was, at[n]));
            say!(
                "from the {start}: souls:restarted on carrier {n} {:?}: {} µm, from {} to {} µm from the middle; the reading before the stop was {} µm from its `from`",
                f.get(&2),
                plan(was, to),
                plan(was, mid),
                plan(to, mid),
                plan(was, at[n])
            );
            r.failed.push(format!(
                "from the {start}: the restart moved carrier {n} by {} µm",
                plan(was, to)
            ));
        }
        if moved.is_empty() {
            say!("from the {start}: no souls:restarted for either carrier");
        }
        say!(
            "from the {start}: every word on or naming a carrier before its first walk: {:?}; rows not where it stood: {:?}",
            words(&w2, stopped, &both),
            [0, 1].map(|n| rows_off(&w2, stopped, both[n], at[n]))
        );
        let mut c2 = StandCrew {
            hands: w2
                .souls
                .iter()
                .zip(&sequences)
                .map(|(soul, n)| {
                    let mut h = Hand::new(&socket, &w2, *soul);
                    h.sequence = *n;
                    h
                })
                .collect(),
            w: w2,
            _s: s,
            g,
            stand,
            fa,
            crew,
            fb,
            bb,
            bay,
            slots: slots.clone(),
        };
        match rest(&c2.w, &both) {
            Some(there) => {
                for n in 0..2 {
                    let off = plan(there[n], at[n]);
                    say!(
                        "from the {start}: carrier {n} stands {off} µm from where it stood before"
                    );
                    if off > 1_000 {
                        r.failed.push(format!(
                            "from the {start}: carrier {n} stands {off} µm away"
                        ));
                    }
                }
            }
            None => r.failed.push(format!("from the {start}: not at rest")),
        }
        for n in 0..2 {
            if walks_1m(&mut c2, n, mid, side, &format!("from the {start}")).is_none() {
                r.stuck.push(format!("carrier {n}, from the {start}"));
            }
        }
        for (name, body, f) in events(&c2.w, stopped, &MOVED[..5], &both) {
            say!(
                "from the {start}: the world moved {}: {name} {f:?}",
                show(body)
            );
            r.failed
                .push(format!("from the {start}: {name} on {}", show(body)));
        }
    }
    r
}

/// Ends a test whose start's result is the thing asked: it must count, nothing may have failed, nobody may be stuck.
fn must_pass(r: Result_) {
    reader_agrees(&r);
    say!(
        "RESULT: not counted {:?}; failed {:?}; stuck {:?}",
        r.not_counted,
        r.failed,
        r.stuck
    );
    assert!(r.stuck.is_empty(), "STUCK: {:?}", r.stuck);
    assert!(
        r.not_counted.is_none(),
        "DOES NOT COUNT: {:?}",
        r.not_counted
    );
    assert!(r.failed.is_empty(), "{:?}", r.failed);
}

/// Ends a test that writes down what main does: it must count and nobody may be stuck. What a restart moved is said.
fn record_only(r: Result_) {
    reader_agrees(&r);
    say!(
        "RECORD: not counted {:?}; moved or in a thing {:?}; stuck {:?}",
        r.not_counted,
        r.failed,
        r.stuck
    );
    assert!(r.stuck.is_empty(), "STUCK: {:?}", r.stuck);
    assert!(
        r.not_counted.is_none(),
        "DOES NOT COUNT: {:?}",
        r.not_counted
    );
}

/// A crew of a stated span sets its frame down at an open point, carrier `sender` sending, then both restarts.
fn open(tag: &str, sent: i64, sender: usize) {
    let (mut c, boxes) = yard(tag, Side::Open);
    let mut k = Checks::default();
    if let Err(e) = stated(&mut c, &mut k, sent, false, |_| OPEN) {
        panic!("DOES NOT COUNT: setup: {e}");
    }
    must_pass(down(
        c,
        &mut k,
        sender,
        Side::Open,
        End::Restarts,
        &boxes,
        None,
    ));
}

/// The known case, before any other use of a reading: two walks of each carrier to stated points, checked with the
/// world's own word of where they ended, and the take, checked with the crew's own node. Nothing else is asked.
#[test]
fn set_down_clear_a_reading_agrees_with_what_the_world_says() {
    let (mut c, _) = yard("s5618k", Side::Open);
    let mut k = Checks::default();
    if let Err(e) = stated(&mut c, &mut k, 885_000, false, |_| OPEN) {
        panic!("DOES NOT COUNT: setup: {e}");
    }
    let at = rest(&c.w, &[c.fb, c.bb]).expect("at rest");
    k.crew_middle(
        &c,
        &at,
        "where it goes, the crew's node and the two carriers' middle",
    );
    say!(
        "KNOWN CASE: {} agreed within 1 mm; wrong {:?}",
        k.good,
        k.wrong
    );
    assert!(
        k.wrong.is_empty() && k.good >= 2,
        "{} good, wrong {:?}",
        k.good,
        k.wrong
    );
}

/// A stated span of 1.87 m, the front sending.
#[test]
fn set_down_clear_a_stated_short_span_sent_by_the_front() {
    open("s5618f", 935_000, 0);
}

/// A stated span of 1.844 m, the shortest seen of a real `carry grip` (1.8446 m), the back sending.
#[test]
fn set_down_clear_a_stated_shorter_span_sent_by_the_back() {
    open("s5618b", 922_000, 1);
}

/// Where the client's own `carry grip` sends the front and the back for `part` where it stands.
fn client_grips(w: &Seeded, part: Id) -> [Vec3; 2] {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let entry = base.join("../../../content/kinds/construction/rack_upright.json");
    let entry = std::fs::read_to_string(entry).unwrap();
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let p = t.node(t.handle(part).unwrap()).unwrap().place().unwrap();
    let [qw, qx, qy, qz] = p.orientation.parts();
    let id = |n: Id| format!("{:032x}-{}", 1, n.counter());
    let snap = format!(
        "{{\"ground\":\"{}\",\"thing\":\"{}\",\"kind\":\"mars:rack_upright\",\"entry\":{entry},\"pos\":[{},{},{}],\"rot\":[{qw},{qx},{qy},{qz}]}}",
        id(w.ground),
        id(part),
        p.position.x,
        p.position.y,
        p.position.z
    );
    let mut child = Command::new("node")
        .arg(base.join("tests/edit_served/set_down_grip.mjs"))
        .arg(base.join("../../client/src/carry/carry.mjs"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(snap.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "SETUP: the client's carry grip");
    let text = String::from_utf8(out.stdout).unwrap();
    let n: Vec<i64> = text
        .split(|c: char| !c.is_ascii_digit() && c != '-')
        .filter(|t| !t.is_empty())
        .map(|t| t.parse().unwrap())
        .collect();
    assert_eq!(n.len(), 6, "SETUP: two points: {text}");
    [v3(n[0], n[1], n[2]), v3(n[3], n[4], n[5])]
}

/// Real short spans: up to [`GRIPS`] takes, each carrier sent by the client's own `carry grip` from a start 2.5 m off
/// on a side that changes, the frame set down and taken again where it is. The first take with a carrier inside the cut
/// to come goes on to the set-down and both restarts; its carriers are never placed by the test.
#[test]
fn set_down_clear_a_real_carry_grip_span() {
    let (mut c, boxes) = yard("s5618g", Side::Open);
    let mut k = Checks::default();
    if let Err(e) = to_yard(&mut c) {
        panic!("DOES NOT COUNT: setup: {e}");
    }
    for n in 0..GRIPS {
        let mid = where_is(&c.w, c.fa).2;
        let lay = {
            let (copy, _) = served_copy(&c.w);
            let t = copy.tree();
            let n = t.node(t.handle(c.fa).unwrap()).unwrap();
            n.place().unwrap().orientation
        };
        let turn = |k: usize| {
            let t = std::f64::consts::TAU * k as f64 / 8.0 + 0.2;
            v3(
                mid.x + (2.5e6 * t.cos()) as i64,
                0,
                mid.z + (2.5e6 * t.sin()) as i64,
            )
        };
        let grips = client_grips(&c.w, c.fa);
        let took = pair_to(
            &mut c,
            [turn(n), turn(n + 3 + n / 8)],
            &mut k,
            "to its start",
        )
        .and_then(|_| pair_to(&mut c, grips, &mut k, "carry grip"))
        .and_then(|_| take_again(&mut c, &mut k));
        let (at, span) = match took {
            Ok(t) => t,
            Err(e) => {
                say!("grip {n}: does not count: {e}");
                if where_is(&c.w, c.fa).0 == Some(c.crew) {
                    panic!("DOES NOT COUNT: grip {n}: {e}, and the frame is held");
                }
                continue;
            }
        };
        // The part's middle as it is held is the crew's: where it will rest, unturned, is under it.
        let node = where_is(&c.w, c.crew).2;
        let to = Frame {
            node: c.g,
            slot: None,
        };
        let cut: Vec<bool> = {
            let (copy, _) = served_copy(&c.w);
            at.iter()
                .map(|b| {
                    let p = v3(node.x, 0, node.z);
                    cut_at(copy.tree(), c.g, c.fa, to, p, lay, HUMAN_RADIUS, *b).unwrap()
                })
                .collect()
        };
        say!(
            "grip {n}: a real carry grip span of {span} µm by the readings; inside the cut to come: {cut:?}"
        );
        if cut.contains(&true) {
            say!("grip {n} of at most {GRIPS}: short, set down where it was taken");
            must_pass(down(
                c,
                &mut k,
                n % 2,
                Side::Open,
                End::Restarts,
                &boxes,
                None,
            ));
            return;
        }
        let crew = c.crew;
        let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
        assert_eq!(
            got.kind, 1,
            "DOES NOT COUNT: set down between takes: {got:?}"
        );
    }
    panic!("DOES NOT COUNT: no short span in {GRIPS} real carry grip takes");
}

/// What main does when `side` is in the carriers' way out, a span of 1.77 m, `end`.
fn blocked_once(tag: &str, side: Side, end: End) -> Result<Result_, String> {
    let (mut c, boxes) = yard(tag, side);
    let mut k = Checks::default();
    // A thing on one side only: less room, as a take may end wider than it was sent.
    let one = matches!(side, Side::Wall | Side::Beam | Side::Rail);
    let room = if one { ROOM_ONE } else { ROOM };
    let face = match side {
        Side::Body => OPEN.0,
        _ => boxes
            .iter()
            .flat_map(|(b, _)| b.iter().map(|p| p[0]))
            .filter(|x| *x > BLOCKERS.0 - 1_500_000)
            .min()
            .unwrap(),
    };
    let to = move |span: i64| match side {
        Side::Body => OPEN,
        // A wall is cut round; a body goes as near as its own radius to a beam or a rail, which no walk map holds.
        Side::Beam | Side::Rail => (face - HUMAN_RADIUS * 1000 - room - span / 2, BLOCKERS.1),
        _ => (face - 341_000 - room - span / 2, BLOCKERS.1),
    };
    let sent = if side == Side::Near { 845_000 } else { 885_000 };
    let span = stated(&mut c, &mut k, sent, one, to).map_err(|e| format!("setup: {e}"))?;
    let mut third_at = None;
    if side == Side::Body {
        let g = c.g;
        let front = rest(&c.w, &[c.fb]).expect("at rest")[0];
        let to = v3(front.x + 2 * HUMAN_RADIUS * 1000 + 20_000, 0, front.z);
        c.hands[2].walk_to(g, to);
        let got = socket_end(&mut c.hands[2].s);
        // A Soul has a body from its first intent on.
        let third = body_of(&c.w, c.w.souls[2]);
        let at = rest(&c.w, &[third]).expect("at rest")[0];
        third_at = Some(at);
        say!(
            "the third Soul walks to beside the front: {got:?}; {} µm from the front",
            plan(at, front)
        );
        if got.kind != 1 || plan(at, front) > 2 * HUMAN_RADIUS * 1000 + 70_000 {
            return Err("the third Soul is not beside the front".into());
        }
    }
    if let Some(why) = put_refused(&mut c, span, side) {
        return Err(why);
    }
    // Whether a body could go straight from one point to another: on the engine's ground of the world as it is now,
    // through no box at body height (a part with no walk outline is in no walk map), and two radii from the third Soul
    // or no nearer it than it starts.
    let (copy, rules) = served_copy(&c.w);
    let town = committed_town(&copy, rules, c.g);
    let ground = c.g;
    let free = |a: Vec3, b: Vec3| {
        let steps = plan(a, b) / 5_000 + 1;
        (0..=steps).all(|s| {
            let p = v3(
                a.x + (b.x - a.x) * s / steps,
                0,
                a.z + (b.z - a.z) * s / steps,
            );
            town.surfaces[&ground].holds([p.x, p.z])
                && third_at.is_none_or(|t| plan(t, p) >= (2 * HUMAN_RADIUS * 1000).min(plan(t, a)))
                && boxes.iter().all(|(q, [y0, y1])| {
                    *y1 <= 220_000
                        || *y0 >= 1_800_000
                        || !within(q, [p.x, p.z], HUMAN_RADIUS * 1000 - 1)
                })
        })
    };
    Ok(down(c, &mut k, 0, side, end, &boxes, Some(&free)))
}

/// The worlds tried for each blocked case, set before any run: the first that counts ends it, and each is said.
const TRIES: usize = 3;

/// [`blocked_once`], each time in a fresh world. Anyone stuck fails it, in a start that counts or not.
fn blocked(tag: &str, side: Side, end: End) {
    for n in 0..TRIES {
        match blocked_once(&format!("{tag}{n}"), side, end) {
            Err(why) => say!("try {n} of {TRIES} DOES NOT COUNT: {why}"),
            Ok(r) if r.not_counted.is_some() => {
                reader_agrees(&r);
                assert!(
                    r.stuck.is_empty(),
                    "STUCK, in a start that does not count: {:?}",
                    r.stuck
                );
                say!("try {n} of {TRIES} DOES NOT COUNT: {:?}", r.not_counted);
            }
            Ok(r) => {
                say!("try {n} of {TRIES} counts");
                return record_only(r);
            }
        }
    }
    panic!("DOES NOT COUNT: none of {TRIES} worlds");
}

/// Run 2 of stage 1 refused a carrier's first walk after both restarts, between two walls and past the cap. Its setup
/// again, in two worlds at most, set before any run. It records where everyone stood, where the ground built whole
/// holds no body on a refused walk's way, what the named next does and what gets the carrier out.
#[test]
fn set_down_clear_why_a_first_walk_was_refused() {
    for n in 0..2 {
        match blocked_once(&format!("s5618n{n}"), Side::Near, End::Restarts) {
            Err(why) => say!("try {n} of 2 DOES NOT COUNT: {why}"),
            Ok(r) => {
                reader_agrees(&r);
                say!(
                    "try {n} of 2: not counted {:?}; moved {:?}",
                    r.not_counted,
                    r.failed
                );
                assert!(r.stuck.is_empty(), "STUCK: {:?}", r.stuck);
            }
        }
    }
}

macro_rules! blocked_tests {
    ($($name:ident, $tag:literal, $side:ident, $end:ident;)*) => {$(
        #[test]
        fn $name() {
            blocked($tag, Side::$side, End::$end);
        }
    )*};
}

// A record of what main does, each in the running world and after both restarts; nobody may be stuck in any of them.
blocked_tests! {
    set_down_clear_blocked_by_a_wall_live, "s5618wl", Wall, Live;
    set_down_clear_blocked_by_a_wall_restarted, "s5618wr", Wall, Restarts;
    set_down_clear_blocked_both_sides_live, "s5618dl", Walls, Live;
    set_down_clear_blocked_both_sides_restarted, "s5618dr", Walls, Restarts;
    set_down_clear_blocked_by_a_body_live, "s5618pl", Body, Live;
    set_down_clear_blocked_by_a_body_restarted, "s5618pr", Body, Restarts;
    set_down_clear_blocked_by_a_beam_live, "s5618bl", Beam, Live;
    set_down_clear_blocked_by_a_beam_restarted, "s5618br", Beam, Restarts;
    set_down_clear_blocked_by_a_rail_live, "s5618rl", Rail, Live;
    set_down_clear_blocked_by_a_rail_restarted, "s5618rr", Rail, Restarts;
}

/// Copies the stopped world `w` into a new folder `name` beside it, starts the copy (its checkpoints left out when
/// `log_only`) and waits 3 s: the copy, its process and what it said it started from.
fn start_copy(w: &Seeded, name: &str, log_only: bool) -> (Seeded, Served, String) {
    let home = w.dir.parent().unwrap().join(name);
    std::fs::create_dir(&home).expect("a new folder");
    let dir = home.join("w");
    copy_world(&w.dir, &dir, log_only);
    let w2 = Seeded {
        dir,
        souls: w.souls.clone(),
        root: w.root,
        zone: w.zone,
        ground: w.ground,
        wall: w.wall.clone(),
    };
    let s = serve_with(&w2, &home.join("s"), None);
    let line = s.line("restart: ", 120);
    s.line("listening ", 120);
    std::thread::sleep(Duration::from_secs(3));
    (w2, s, line)
}

/// Every Soul of `w` connected again, each going on from its last sequence, by the socket beside the world's folder.
fn connected(w: &Seeded, sequences: &[u64]) -> Vec<Hand> {
    let socket = w.dir.parent().unwrap().join("s");
    w.souls
        .iter()
        .zip(sequences)
        .map(|(soul, n)| {
            let mut h = Hand::new(&socket, w, *soul);
            h.sequence = *n;
            h
        })
        .collect()
}

/// Whether the running world keeps a body out of the post of `part`, which it set down at its first tick (read by real
/// walks, never by a ground this test builds): both carriers walk 2 m off along z, the third Soul walks to a control
/// point 2 m from the post, then straight to the post. Its reading at each end is checked with the world's word of it.
/// `None`, and why, when the walks before the post did not go as meant.
fn post_blocks(w: &Seeded, sequences: &[u64], part: Id, both: &[Id; 2]) -> Result<bool, String> {
    let mut hands = connected(w, sequences);
    let g = w.ground;
    let mut k = Checks::default();
    let mut walk =
        |n: usize, body: Option<Id>, to: Vec3, what: &str| -> Result<(u64, Id, Vec3), String> {
            hands[n].crew = None;
            hands[n].walk_to(g, to);
            let got = socket_end(&mut hands[n].s);
            // A Soul has a body from its first intent on.
            let body = body.unwrap_or_else(|| body_of(w, w.souls[n]));
            let at = rest(w, &[body]).ok_or(format!("{what}: not at rest"))?[0];
            say!(
                "{what}: {} {} {}; {} µm from its target",
                got.kind,
                got.reason,
                got.detail,
                plan(at, to)
            );
            if got.kind == 1 {
                k.walk_end(w, body, to, at, what);
            }
            Ok((got.kind, body, at))
        };
    let at = rest(w, both).ok_or("the carriers are not at rest")?;
    for n in 0..2 {
        let to = v3(at[n].x, 0, at[n].z - 2 * M);
        if walk(n, Some(both[n]), to, &format!("carrier {n} goes 2 m off"))?.0 != 1 {
            return Err(format!("carrier {n} did not go off"));
        }
    }
    let mid = where_is(w, part).2;
    let post = v3(mid.x + 572_000, 0, mid.z);
    let control = v3(post.x, 0, post.z + 2 * M);
    if walk(2, None, control, "the third Soul goes to its control point")?.0 != 1 {
        return Err("the control point was not reached".into());
    }
    let (kind, _, there) = walk(2, None, post, "the third Soul goes to the post")?;
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let p = t.node(t.handle(part).unwrap()).unwrap().place().unwrap();
    let to = Frame {
        node: g,
        slot: None,
    };
    let its_feet_in = stands_in_at(t, g, part, to, p.position, p.orientation, 1, there)?;
    say!(
        "the third Soul ended {} µm from the post's middle, its feet within 1 mm of the part's boxes: {its_feet_in}; readings wrong: {:?}",
        plan(there, post),
        k.wrong
    );
    if !k.wrong.is_empty() {
        return Err(format!("its readings failed their check: {:?}", k.wrong));
    }
    Ok(kind != 1 && !its_feet_in)
}

/// The world is stopped while a short crew still holds its frame at an open point, and started from its log. If that
/// start's ground left the held frame uncut, neither carrier is moved then; the world sets the frame down at its first
/// tick (`souls:world-restarted`). Started from its log again, the ground is cut round the frame, so on main that second
/// start moves both. A first start that moves nobody shows nothing by itself: its running ground may not block the frame
/// it set down. That is read in a copy of its own ([`post_blocks`]), so its walkers are in no world whose carriers are
/// checked. Only log starts are used here.
#[test]
fn set_down_clear_a_part_still_held_at_a_restart() {
    let (mut c, _) = yard("s5618h", Side::Open);
    let mut k = Checks::default();
    if let Err(e) = stated(&mut c, &mut k, 885_000, false, |_| OPEN) {
        panic!("DOES NOT COUNT: setup: {e}");
    }
    let both = [c.fb, c.bb];
    let before = rest(&c.w, &both).expect("at rest");
    k.crew_middle(&c, &before, "held, the crew's node and its middle");
    assert!(k.wrong.is_empty(), "DOES NOT COUNT: {:?}", k.wrong);
    assert_eq!(where_is(&c.w, c.fa).0, Some(c.crew), "the frame is held");
    let StandCrew {
        w,
        _s,
        hands,
        fa,
        g,
        ..
    } = c;
    let sequences: Vec<u64> = hands.iter().map(|h| h.sequence).collect();
    drop(hands);
    drop(_s);
    let stopped = records(&w).len();
    let moved = |w: &Seeded, from: usize, what: &str| {
        let m = events(w, from, &["souls:restarted"], &both);
        for (_, body, f) in &m {
            say!(
                "{what}: souls:restarted on {}: {} µm",
                show(*body),
                plan(point(f.get(&4)), point(f.get(&5)))
            );
        }
        m.len()
    };
    let (w1, s1, line) = start_copy(&w, "held", true);
    say!("the first start, the frame held: {line}");
    assert!(line.starts_with("restart: checkpoint None"), "{line}");
    let first = moved(&w1, stopped, "the first start");
    let t0 = Instant::now();
    while where_is(&w1, fa).0 != Some(g) && t0.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(500));
    }
    assert_eq!(where_is(&w1, fa).0, Some(g), "the world set the frame down");
    let at = rest(&w1, &both).expect("at rest after the first start");
    let cut: Vec<bool> = {
        let (copy, _) = served_copy(&w1);
        let t = copy.tree();
        let part = t.node(t.handle(fa).unwrap()).unwrap().place().unwrap();
        let on = Frame {
            node: g,
            slot: None,
        };
        before
            .iter()
            .map(|b| {
                cut_at(
                    t,
                    g,
                    fa,
                    on,
                    part.position,
                    part.orientation,
                    HUMAN_RADIUS,
                    *b,
                )
                .unwrap()
            })
            .collect()
    };
    say!("each carrier inside the cut round where the first start set the part down: {cut:?}");
    for n in 0..2 {
        say!(
            "after the first start: carrier {n} is {} µm from where it stood",
            plan(before[n], at[n])
        );
    }
    drop(s1);
    // The same stopped world, started in a copy of its own only for the post.
    let (w3, s3, line) = start_copy(&w, "post", true);
    say!("the start for the post's reading, the frame held: {line}");
    let t0 = Instant::now();
    while where_is(&w3, fa).0 != Some(g) && t0.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(500));
    }
    let blocks = post_blocks(&w3, &sequences, fa, &both);
    say!(
        "whether the running ground blocks the post of the part the first start set down: {blocks:?}"
    );
    drop(s3);
    let again = records(&w1).len();
    let (w2, _s2, line) = start_copy(&w1, "again", true);
    say!("the second start, the frame down: {line}");
    assert!(line.starts_with("restart: checkpoint None"), "{line}");
    let second = moved(&w2, again, "the second start");
    say!(
        "RESULT: carriers moved by the first start {first}, by the second {second}; the post blocks in the running world after the first: {blocks:?}; when it does not, the first start's result is no proof"
    );
    assert!(
        cut.contains(&true),
        "DOES NOT COUNT: no carrier stood inside the cut: {cut:?}"
    );
    assert_eq!(
        first, 0,
        "the first start moved a carrier: its ground was cut round a held part, or for another reason"
    );
    assert_eq!(
        second, 0,
        "the second start moved {second} carriers round the part the first set down"
    );
}

/// A span the cap can't clear (by arithmetic, a place 851.770 mm out, span 1.703541 m, is 0.231 mm short): a record of
/// what main does, not a case the set-down's step is to fix. The crew is sent to 840 mm each side. It counts only if
/// every point out to the cap, on each carrier's line out, is inside the cut. A restart's move of it is a listed limit.
#[test]
fn set_down_clear_a_span_past_the_cap_is_a_listed_limit() {
    let (mut c, boxes) = yard("s5618u", Side::Far);
    let mut k = Checks::default();
    if let Err(e) = stated(&mut c, &mut k, 840_000, false, |_| OPEN) {
        panic!("DOES NOT COUNT: setup: {e}");
    }
    let open: &dyn Fn(Vec3, Vec3) -> bool = &|_, _| true;
    let r = down(c, &mut k, 0, Side::Far, End::Restarts, &boxes, Some(open));
    assert_eq!(
        r.compared.len(),
        4,
        "STOP: the known case needs a `from` for each carrier after each kind of restart: {:?}",
        r.compared
    );
    record_only(r);
}
