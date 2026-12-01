//! #5642, the seated-part trial: never merges, off by default. A crew's walk that was refused `souls:crew-held-up` for
//! a seated part is let through that part alone on a later walk its agent sends, slowly, under the conditions the
//! engine checks. Every place and event here is read from the log's own records ([`read`]), whose known answers are
//! the first tests, or at rest as the running world holds it (`step_out::rest`), never from an answer alone.
use super::step_out::{entries_now, rest, said_of_all};
use super::*;
use replica::world_model::show;
use sim::activity::carry::{Fixed, Load, outline_at};
use sim::ground::HUMAN_RADIUS;
use sim::ground::scene::{Xz, slot_points, within, xform_to};

/// The switch: a process start setting, off by default, with nothing about it kept in the world.
pub const SWITCH: &str = "WORLDD_TRIAL_PASSES";
/// The line the crews cross the parts on, and the first part's holder on it, µm.
pub const Z: i64 = -25 * M;
pub const X: i64 = 54 * M;
/// How far a load's end carrier stands from its middle: 343 mm beyond a rack beam's end (half its 2743 mm), so a load
/// set down where it is held is more than a body's radius from either carrier's middle, µm.
pub const END: i64 = 1_372_000 + 343_000;
/// What the never-stuck ladder says as it climbs: routed again, asked or stepped aside, squeezed past.
const LADDER: [&str; 4] = [
    "souls:reroute",
    "souls:make-way",
    "souls:step-aside",
    "souls:shoulder-turn",
];
/// What the world says as it moves a body itself.
const MOVES: [&str; 4] = [
    "souls:step-aside",
    "souls:walk-out",
    "souls:walked-out",
    "souls:restarted",
];
/// The most a carrier of a walk let through goes in a tick (300 mm/s for 50 ms), µm.
pub const STEP: i64 = 15_000;
pub const R: i64 = HUMAN_RADIUS * 1000;

/// A 2.4 m rail 60 mm square, lower than a step where it lies, as `carry_round`'s: not a rack's.
const RAIL: &str = r#"{"format": "souls-entry/1", "kind": "yard:rail", "owner": "thing",
  "state": {"hold_crew": {"n": 28, "type": "int", "unit": "count", "default": 2, "audience": {"rule": "everyone"}}},
  "points": {"grip_l": {"role": "grip", "at_mm": [0, 30, -1000]}, "grip_r": {"role": "grip", "at_mm": [0, 30, 1000]}},
  "geometry": {"bounds_mm": [60, 60, 2400]},
  "motion": {"how": "two_hands"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// A holder that seats one part of kind `part`, `up` mm above the ground along z, between two legs 3 m apart (or with
/// only the south one).
fn holder(n: usize, part: &str, up: i64, north: bool) -> String {
    let other = if north { ", [0, 1500, 60, 60, 0, 0, 1300]" } else { "" };
    format!(
        r#"{{"format": "souls-entry/1", "kind": "yard:holder{n}", "owner": "thing",
  "slots": {{"part": {{"admits": "thing", "kinds": ["{part}"], "most": 1, "at_mm": [0, {up}, 0]}}}},
  "geometry": {{"under": "open", "bounds_mm": [120, 1300, 3120],
               "solids_mm": [[0, -1500, 60, 60, 0, 0, 1300]{other}]}},
  "motion": {{"how": "fixed"}}, "loose": {{"ever": true}}, "text": {{"card": "card"}}, "card": {{"text": "card"}}}}"#
    )
}

/// A seated part: its kind, its bounds `[w, h, d]` mm, and its holder's place: x, z (µm) and how high it seats it (mm).
#[derive(Clone, Copy)]
pub struct Seat {
    pub kind: &'static str,
    pub bounds: [i64; 3],
    pub at: (i64, i64),
    pub up: i64,
    /// How it is turned in its slot, and how its holder is turned.
    pub turn: Quat,
    pub hold: Quat,
    /// Whether its holder has its north leg.
    pub north: bool,
}

/// A seated part of `kind` and `bounds`, its holder at `at`, as most here are.
pub fn seat(kind: &'static str, bounds: [i64; 3], at: (i64, i64), up: i64) -> Seat {
    Seat {
        kind,
        bounds,
        at,
        up,
        turn: Quat::IDENTITY,
        hold: Quat::IDENTITY,
        north: true,
    }
}

pub fn rail(x: i64, up: i64) -> Seat {
    seat("yard:rail", [60, 60, 2400], (x, Z), up)
}

pub fn beam(x: i64, up: i64) -> Seat {
    seat("mars:rack_beam", [51, 102, 2743], (x, Z), up)
}

/// What a creator places before the crew is made, with its batch.
pub type More<'a> = &'a dyn Fn(&mut PlaceEdit<'_>, &Seeded, &replica::tree::Rules);

/// A start: its tag, the switch, its Souls, the seated parts, the load's middle, whether it lies along x (east, the
/// way the crews walk) or along z, and what else it needs.
pub struct Start<'a> {
    pub tag: &'a str,
    pub on: bool,
    pub souls: u64,
    pub seats: Vec<Seat>,
    pub load: (i64, i64),
    pub east: bool,
    /// Where its crew is first sent, past the parts.
    pub beyond: Vec3,
    /// Served with the setting not given at all.
    pub unset: bool,
    /// More entries (file name, text), changes to the world's facts, what else a creator places, more settings.
    pub entries: Vec<(&'a str, String)>,
    pub facts: &'a dyn Fn(String) -> String,
    pub more: More<'a>,
    pub envs: Vec<(&'a str, &'a str)>,
}

impl<'a> Start<'a> {
    pub fn new(tag: &'a str, on: bool, seats: Vec<Seat>) -> Start<'a> {
        Start {
            tag,
            on,
            souls: 2,
            seats,
            load: (50_600_000, Z),
            east: true,
            beyond: beyond(),
            unset: false,
            entries: Vec::new(),
            facts: &|f| f,
            more: &|_, _, _| {},
            envs: Vec::new(),
        }
    }
}

/// A crew of two holding a loose rack beam, the front (its first Soul) east of it (or south), the back beyond the other
/// end.
pub struct Crew {
    pub w: Seeded,
    pub s: Option<Served>,
    pub hands: Vec<Hand>,
    pub g: Id,
    pub crew: Id,
    pub load: Id,
    pub f: Id,
    pub b: Id,
    /// Each seated part, its holder, its box on the ground's plan and its heights (µm).
    pub seated: Vec<(Id, Id, [Xz; 4], [i64; 2])>,
    /// Its creator, the last edit's number and the version it was planned on.
    pub creator: (Actor, u64, u64),
}

/// A thing of the kind named `kind` (its full name begins so), turned `yaw` (mdeg).
pub fn thing(
    name: u64,
    rules: &replica::tree::Rules,
    kind: &str,
    parent: Id,
    slot: Option<u64>,
    (x, z): (i64, i64),
    turn: Quat,
) -> Op {
    let kind = rules
        .kinds
        .keys()
        .find(|k| k.starts_with(&format!("{kind}@")))
        .unwrap_or_else(|| panic!("the kind {kind}"));
    Op::Place {
        name,
        kind: Name::new(kind).unwrap(),
        parent: Ref::Node(parent),
        at: Spot {
            slot,
            position: Vec3::new(x, 0, z),
            orientation: turn,
            support: match slot {
                Some(_) => Support::Slot,
                None => Support::Surface {
                    surface: parent,
                    height: 0,
                },
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

impl Start<'_> {
    pub fn crew(&self) -> Crew {
        // A new folder, kept: making it fails when it is already there, and nothing here removes it.
        let d = std::env::temp_dir().join(format!("56{}", self.tag));
        std::fs::create_dir(&d)
            .unwrap_or_else(|e| panic!("SETUP: a new folder {}: {e}", d.display()));
        let (facts, _) = yard_world(&d);
        let facts = (self.facts)(facts);
        let dir = d.join("entries");
        std::fs::write(dir.join("yard_rail.json"), RAIL).unwrap();
        for (n, s) in self.seats.iter().enumerate() {
            let entry = holder(n, s.kind, s.up, s.north);
            std::fs::write(dir.join(format!("yard_holder{n}.json")), entry).unwrap();
        }
        for (file, text) in &self.entries {
            std::fs::write(dir.join(file), text).unwrap();
        }
        let w = seed_entries(&d, &facts, self.souls, (50, -20), Some(&dir));
        let (creator_id, creator_actor) = creator(0xa8);
        static_creator(&w, creator_id);
        let s = self.serve(&w);
        let (_, rules) = served_copy(&w);
        let socket = d.join("s");
        let mut world = connect_socket(&socket);
        world
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let (mut edits, mut planned) = (0, 0);
        let mut batch = |ops: Vec<Op>| loop {
            edits += 1;
            let bytes = edit_batch_intent(&w, creator_actor, edits, planned, ops.clone());
            world
                .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            world.write_all(&bytes).unwrap();
            let got = socket_answer(&mut world);
            planned = planned.max(got.version);
            if got.reason != "edit.stale" {
                assert_eq!(got.kind, 1, "SETUP: placed: {got:?}");
                return got.names;
            }
        };
        let g = w.ground;
        let mut seated = Vec::new();
        for (n, seat) in self.seats.iter().enumerate() {
            let kind = format!("yard:holder{n}");
            let holds = batch(vec![thing(1, &rules, &kind, g, None, seat.at, seat.hold)])[&1];
            let slot = {
                let (copy, _) = served_copy(&w);
                let t = copy.tree();
                slot_points(t, t.handle(holds).unwrap(), t.handle(g).unwrap()).unwrap()[0].0
            };
            let part = batch(vec![thing(
                1,
                &rules,
                seat.kind,
                holds,
                Some(slot),
                (0, 0),
                seat.turn,
            )])[&1];
            let (q, h) = part_box(&w, part, seat.bounds);
            println!(
                "[{}] seated {} in {}: {q:?} {h:?}",
                self.tag,
                show(part),
                show(holds)
            );
            seated.push((part, holds, q, h));
        }
        (self.more)(&mut batch, &w, &rules);
        let turn = Quat::from_yaw_mdeg(if self.east { 90_000 } else { 0 }).unwrap();
        let load = batch(vec![thing(
            1,
            &rules,
            "mars:rack_beam",
            g,
            None,
            self.load,
            turn,
        )])[&1];
        let (x, z) = self.load;
        let (front, back) = match self.east {
            true => (v3(x + END, 0, z), v3(x - END, 0, z)),
            false => (v3(x, 0, z - END), v3(x, 0, z + END)),
        };
        let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
        let (crew, f, b) = form(&w, &mut hands, load, [front, back]);
        let c = Crew {
            g,
            crew,
            load,
            f,
            b,
            seated,
            creator: (creator_actor, edits, planned),
            hands,
            s: Some(s),
            w,
        };
        let at = rest(&c.w, &[f, b]);
        println!(
            "[{}] crew {} front {} at {:?}, back {} at {:?}",
            self.tag,
            show(crew),
            show(f),
            at[0],
            show(b),
            at[1]
        );
        c
    }

    /// The world served, with the switch as this start has it.
    pub fn serve(&self, w: &Seeded) -> Served {
        self.serve_as(w, self.on)
    }

    pub fn serve_as(&self, w: &Seeded, on: bool) -> Served {
        let mut envs = self.envs.clone();
        // Never from the job's own settings.
        assert!(std::env::var_os(SWITCH).is_none(), "SETUP: the job sets it");
        if !self.unset {
            envs.push((SWITCH, if on { "1" } else { "0" }));
        }
        let s = serve_env(w, &w.dir.parent().unwrap().join("s"), None, &envs);
        s.line("listening ", 120);
        s
    }
}

/// The box of `part` on the ground's plan and its heights (µm), its kind's bounds `[w, h, d]` mm standing on its origin.
pub fn part_box(w: &Seeded, part: Id, [bw, bh, bd]: [i64; 3]) -> ([Xz; 4], [i64; 2]) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(part).unwrap(), t.handle(w.ground).unwrap()).unwrap();
    let (hx, hz) = (bw * 500, bd * 500);
    let c = |u: i64, v: i64| {
        let p = x.point(Vec3::new(u, 0, v)).unwrap();
        [p.x, p.z]
    };
    let y = x.pos.y;
    (
        [c(-hx, -hz), c(hx, -hz), c(hx, hz), c(-hx, hz)],
        [y, y + bh * 1000],
    )
}

/// What the log's records hold, in order, each with its record's number and tick: every body's rows, every event (its
/// name, its entry's node and its fields), and every node's motion samples.
#[derive(Debug, Default, PartialEq)]
pub struct Read {
    pub records: usize,
    pub rows: Vec<(usize, u64, Id, Vec3)>,
    pub events: Vec<(usize, u64, String, Id, BTreeMap<u64, Value>)>,
    pub motions: Vec<(usize, u64, Id, (Vec3, Quat))>,
}

impl Read {
    /// Takes record `n`, part `p`, whole: its rows are never left out for having no effects (#5620).
    fn take(&mut self, n: usize, p: &replica::effects::Part) -> Result<(), String> {
        use replica::effects::{Body, Change};
        let tick = match p.rest.get(&answers::TICK) {
            Some(Value::Uint(t)) => *t,
            None if !p.rest.contains_key(&answers::BODIES) => 0,
            t => return Err(format!("record {n} has rows and the tick {t:?}")),
        };
        if let Some(rows) = p.rest.get(&answers::BODIES) {
            let Value::Array(rows) = rows else {
                return Err(format!("record {n}'s rows: {rows:?}"));
            };
            for r in rows {
                let (id, pose, _) = worldd::bodies::read_row(r)
                    .ok_or_else(|| format!("record {n}, a row: {r:?}"))?;
                self.rows.push((n, tick, id, pose.position));
            }
        }
        for e in &p.effects {
            for ev in e.events.iter().flatten() {
                self.events.push((
                    n,
                    tick,
                    ev.name.as_str().to_owned(),
                    e.envelope.node,
                    ev.fields.clone(),
                ));
            }
            if let Body::Changes(cs) = &e.body {
                for c in cs {
                    if let Change::Motion(h) = &c.change {
                        let at = (h.pose.position, h.pose.orientation);
                        self.motions.push((n, tick, h.node, at));
                    }
                }
            }
        }
        Ok(())
    }

    /// The events named `name`, from record `from` on.
    pub fn named(
        &self,
        name: &str,
        from: usize,
    ) -> Vec<&(usize, u64, String, Id, BTreeMap<u64, Value>)> {
        let at = |e: &&(usize, u64, String, Id, BTreeMap<u64, Value>)| e.0 >= from && e.2 == name;
        self.events.iter().filter(at).collect()
    }

    /// Where `body` last stood before record `to`.
    pub fn before(&self, body: Id, to: usize) -> Vec3 {
        let row = self.rows.iter().rev().find(|r| r.2 == body && r.0 < to);
        row.expect("NO RESULT: a row").3
    }

    /// Each tick from record `from` until `to` that has a row of one of `bodies`: the tick, and where each stands then.
    pub fn path(&self, bodies: &[Id], (from, to): (usize, usize)) -> Vec<(u64, Vec<Vec3>)> {
        let mut at: Vec<Vec3> = bodies.iter().map(|b| self.before(*b, from)).collect();
        let mut out: Vec<(u64, Vec<Vec3>)> = Vec::new();
        for (n, tick, body, p) in &self.rows {
            let Some(k) = bodies.iter().position(|b| b == body) else {
                continue;
            };
            if *n < from || *n >= to {
                continue;
            }
            at[k] = *p;
            match out.last_mut().filter(|l| l.0 == *tick) {
                Some(l) => l.1 = at.clone(),
                None => out.push((*tick, at.clone())),
            }
        }
        out
    }
}

/// A log's records read ([`Read`]): a record that cannot be read, or a torn end, is an error.
fn read_log(log: &[u8]) -> Result<Read, String> {
    let found = sim::log::recover(log).map_err(|e| format!("the log: {e:?}"))?;
    if found.torn.is_some() {
        return Err("a torn end".to_owned());
    }
    let mut out = Read {
        records: found.records.len(),
        ..Read::default()
    };
    for (n, r) in found.records.iter().enumerate() {
        if sim::recorder::is_input(r) {
            continue;
        }
        let p = replica::effects::Part::read(r).map_err(|e| format!("record {n}: {e:?}"))?;
        out.take(n, &p)?;
    }
    Ok(out)
}

/// The running world's log, read ([`read_log`]); a torn end, which the world may be writing, is read again for 2 s.
/// Each event of the trial is in it as often as its name is in the log's raw bytes.
pub fn read(w: &Seeded) -> Read {
    let t0 = Instant::now();
    loop {
        let log = std::fs::read(w.dir.join("log")).unwrap();
        match read_log(&log) {
            Ok(r) => {
                for name in ["souls:pass", "souls:passed"] {
                    let mut raw = vec![0x60 + u8::try_from(name.len()).unwrap()];
                    raw.extend_from_slice(name.as_bytes());
                    let n = log.windows(raw.len()).filter(|w| **w == raw[..]).count();
                    assert_eq!(
                        r.named(name, 0).len(),
                        n,
                        "NO RESULT: {name} in the raw log"
                    );
                }
                return r;
            }
            Err(e) if e == "a torn end" && t0.elapsed() < Duration::from_secs(2) => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => panic!("NO RESULT: the world's log: {e}"),
        }
    }
}

/// A walk of the crew: its answer, and the records from before it was sent to after it was at rest.
pub struct Went {
    pub got: Got,
    pub span: (usize, usize),
    /// Where the two carriers are at its end, at rest.
    pub at: [Vec3; 2],
}

impl Crew {
    pub fn at_rest(&self) -> [Vec3; 2] {
        let at = rest(&self.w, &[self.f, self.b]);
        [at[0], at[1]]
    }

    /// The parameters of the front's crew walk to `to`, the load's heading there as it is now.
    pub fn onward(&self, to: Vec3) -> BTreeMap<u64, Value> {
        let [f, b] = self.at_rest();
        heading_walk(to, v3(to.x - (f.x - b.x), 0, to.z - (f.z - b.z)))
    }

    /// The front's crew walk to `to`, the load's heading kept: until all are at rest.
    pub fn go(&mut self, to: Vec3) -> Went {
        let p = self.onward(to);
        self.sent(self.g, p)
    }

    /// The front's crew walk at `target`, with `p`: until all are at rest.
    pub fn sent(&mut self, target: Id, p: BTreeMap<u64, Value>) -> Went {
        self.at_rest();
        let from = read(&self.w).records;
        self.hands[0].send("eden:walk", target, p);
        let got = socket_end(&mut self.hands[0].s);
        let at = self.at_rest();
        let r = read(&self.w);
        let span = (from, r.records);
        for e in r.events.iter().filter(|e| e.0 >= from) {
            if [
                "souls:pass",
                "souls:passed",
                "souls:carry-set-down",
                "souls:carry-blocked",
            ]
            .contains(&e.2.as_str())
            {
                println!("record {} tick {}: {} {:?}", e.0, e.1, e.2, e.4);
            }
        }
        println!("walk: {got:?}; records {span:?}; at rest {at:?}");
        Went { got, span, at }
    }

    /// Whether `went` was refused for seated part `n`, word for word as the world says it.
    pub fn held_for(&self, went: &Went, n: usize) -> bool {
        let (part, holds, ..) = self.seated[n];
        let said = format!(
            "would walk into {}, seated in {}; still held; next:",
            show(part),
            show(holds)
        );
        (went.got.kind, went.got.reason.as_str()) == (2, "souls:crew-held-up")
            && went.got.detail.contains(&said)
    }

    /// How many of the rows of `span` have a carrier's body (a circle of its radius) in seated part `n`.
    pub fn rows_in(&self, r: &Read, n: usize, span: (usize, usize)) -> usize {
        let q = &self.seated[n].2;
        let inside = |p: &Vec3| within(q, [p.x, p.z], R - 1);
        let ours = r.rows.iter().filter(|w| w.0 >= span.0 && w.0 < span.1);
        ours.filter(|w| w.2 == self.f || w.2 == self.b)
            .filter(|w| inside(&w.3))
            .count()
    }

    /// No sample of the load in `span` meets a seated part.
    pub fn load_is_clear(&self, r: &Read, span: (usize, usize)) {
        let kinds =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
        let entry = std::fs::read_to_string(kinds.join("rack_beam.json")).unwrap();
        let load = Load::of(&json::parse(&entry).unwrap()).unwrap();
        let (quads, heights) = self.seated.iter().map(|s| (s.2, s.3)).unzip();
        let fixed = Fixed::with_heights(quads, heights);
        let mut samples = 0;
        for (n, tick, node, at) in &r.motions {
            if *node == self.crew && *n >= span.0 && *n < span.1 {
                samples += 1;
                let (q, band) = outline_at(&load, *at, 0).unwrap();
                let met = fixed.hit_but(&q, band, &[]);
                assert!(
                    met.is_none(),
                    "tick {tick}: the load at {at:?} meets {met:?}"
                );
            }
        }
        assert!(samples > 0, "NO RESULT: the load's samples");
    }

    /// The load's still in its crew, and the world has set nothing down, since record `from`.
    pub fn still_held(&self, r: &Read, from: usize) {
        for name in ["souls:carry-set-down", "souls:carry-blocked"] {
            assert!(
                r.named(name, from).is_empty(),
                "STOP: {name}: {:?}",
                r.named(name, from)
            );
        }
        assert_eq!(
            where_is(&self.w, self.load).0,
            Some(self.crew),
            "STOP: the load is down"
        );
    }

    /// The world has moved none of its Souls since it was made (but as it first took its place).
    pub fn no_world_move(&self) {
        let moves: Vec<String> = said_of_all(&self.w, &entries_now(&self.w))
            .iter()
            .filter(|s| s.moves)
            .map(super::step_out::Said::text)
            .collect();
        assert!(moves.is_empty(), "the world moved a body: {moves:?}");
    }

    /// The one walk let through in `span`, part `n`, and its end `why`, each on the world's root with its Soul: their records
    /// and ticks.
    pub fn one_pass(
        &self,
        r: &Read,
        n: usize,
        span: (usize, usize),
        why: &str,
    ) -> [(usize, u64); 2] {
        let (on, off) = (
            r.named("souls:pass", span.0),
            r.named("souls:passed", span.0),
        );
        assert_eq!(
            (on.len(), off.len()),
            (1, 1),
            "one pass and its end: {on:?} {off:?}"
        );
        for e in [on[0], off[0]] {
            assert_eq!(e.3, self.w.zone, "on the world's root");
            assert_eq!(e.4.get(&1), Some(&self.crew.to_value()), "its crew");
            assert_eq!(e.4.get(&2), Some(&self.seated[n].0.to_value()), "its part");
            assert_eq!(e.4.get(&3), Some(&self.w.souls[0].to_value()), "its sender");
            assert_eq!(e.4.get(&4), on[0].4.get(&4), "its walk");
        }
        assert_eq!(
            off[0].4.get(&5),
            Some(&Value::Bytes(why.as_bytes().to_vec())),
            "why it ended"
        );
        [(on[0].0, on[0].1), (off[0].0, off[0].1)]
    }

    /// Every carrier goes at most [`STEP`] a tick from the tick after `on` (the pass) to `off` (its end): the most
    /// either went, and the number of ticks that moved one.
    pub fn slow(&self, r: &Read, [on, off]: [(usize, u64); 2]) -> (i64, usize) {
        let bodies = [self.f, self.b];
        let mut was: Vec<Vec3> = bodies.iter().map(|b| r.before(*b, on.0 + 1)).collect();
        let (mut most, mut ticks) = (0, 0);
        for (tick, at) in r.path(&bodies, (on.0 + 1, off.0 + 1)) {
            for k in 0..2 {
                let (dx, dz) = (at[k].x - was[k].x, at[k].z - was[k].z);
                let far = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt() as i64;
                assert!(far <= STEP, "tick {tick}: carrier {k} went {far} µm");
                most = most.max(far);
            }
            was = at;
            ticks += 1;
        }
        assert!(ticks > 0, "NO RESULT: no rows while it was let through");
        (most, ticks)
    }

    /// The carriers' places in `span`, in order, only where one changes, for two runs to be compared: kept in the
    /// world's folder, and its hash printed.
    pub fn keep_path(&self, r: &Read, span: (usize, usize), what: &str) -> Vec<Vec<Vec3>> {
        let path: Vec<Vec<Vec3>> = r
            .path(&[self.f, self.b], span)
            .into_iter()
            .map(|p| p.1)
            .collect();
        let text: String = path.iter().map(|p| format!("{p:?}\n")).collect();
        let hash = replica::encode::to_hex(&replica::ids::sha256(text.as_bytes()));
        println!("PATH {what}: {} rows, sha256 {hash}", path.len());
        std::fs::write(
            self.w.dir.parent().unwrap().join(format!("path-{what}")),
            text,
        )
        .unwrap();
        path
    }
}

/// Known answers for [`Read`], in a record made as the engine writes one: its rows are read though it has no entries,
/// a body's last row before a record is its own, a path holds a body where it was, and a row that cannot be read, or
/// rows with no tick, are errors. With one, its entry's node, event and fields are read.
#[test]
fn forgiving_0_the_reader_reads_what_the_engine_writes() {
    let id = |n| Id::new(Scope([0x56; 16]), n).unwrap();
    let (a, b) = (id(1), id(2));
    let pose = |x: i64| replica::pose::Pose {
        frame: replica::pose::Frame {
            node: id(9),
            slot: None,
        },
        position: v3(x, 0, 5),
        orientation: Quat::IDENTITY,
        support: Support::None,
    };
    use replica::ids::{Hash, Purpose};
    let header = Hash::of(Purpose::Fixture, b"a header").to_bytes().to_vec();
    let part = |effects: Vec<Value>, rows: Vec<Value>, tick: Option<u64>| {
        let mut m = BTreeMap::from([
            (1, Value::Bytes(header.clone())),
            (2, Value::Array(effects)),
            (answers::BODIES, Value::Array(rows)),
        ]);
        m.extend(tick.map(|t| (answers::TICK, Value::Uint(t))));
        replica::effects::Part::read(&encode(&Value::Map(m)).unwrap()).unwrap()
    };
    let row = |who: Id, x: i64| worldd::bodies::row(who, &pose(x), None);
    let mut r = Read::default();
    let first = part(Vec::new(), vec![row(a, 10), row(b, 20)], Some(7));
    r.take(3, &first).unwrap();
    r.take(4, &part(Vec::new(), vec![row(a, 11)], Some(8)))
        .unwrap();
    let aside = worldd::unstick::stepped_aside(5, a, b, id(9), v3(1, 0, 2), v3(3, 0, 4));
    let with_one = part(vec![aside.to_value()], vec![row(b, 25)], Some(9));
    r.take(6, &with_one).unwrap();
    assert_eq!(
        r.rows,
        vec![
            (3, 7, a, v3(10, 0, 5)),
            (3, 7, b, v3(20, 0, 5)),
            (4, 8, a, v3(11, 0, 5)),
            (6, 9, b, v3(25, 0, 5)),
        ]
    );
    assert_eq!(
        (r.before(a, 4), r.before(a, 5)),
        (v3(10, 0, 5), v3(11, 0, 5))
    );
    assert_eq!(
        r.path(&[a, b], (4, 7)),
        vec![
            (8, vec![v3(11, 0, 5), v3(20, 0, 5)]),
            (9, vec![v3(11, 0, 5), v3(25, 0, 5)]),
        ]
    );
    assert_eq!(
        r.path(&[a, b], (4, 6)).len(),
        1,
        "never a record after the span"
    );
    let said = r.named("souls:step-aside", 0);
    assert_eq!(said.len(), 1);
    assert_eq!((said[0].0, said[0].1, said[0].3), (6, 9, b));
    assert_eq!(said[0].4.get(&3), Some(&b.to_value()));
    assert!(r.named("souls:step-aside", 7).is_empty());
    assert!(
        r.take(7, &part(Vec::new(), vec![Value::Uint(1)], Some(9)))
            .is_err()
    );
    assert!(r.take(8, &part(Vec::new(), vec![row(a, 1)], None)).is_err());
    assert!(read_log(b"not a log").map_or(true, |r| r.records == 0));
}

/// East of every part, both carriers clear of it: the front's goal on the crews' line.
pub fn beyond() -> Vec3 {
    v3(58_600_000, 0, Z)
}

/// A crew on its agent's own walks, a flat part seated across its way: refused for it, and sent the same way again.
/// With the switch on the second is let through it, slowly, and no more. With it off it is refused the same.
fn refused_twice(tag: &str, on: bool, seat: Seat) {
    refused_twice_by(&Start::new(tag, on, vec![seat]), on);
}

/// [`refused_twice`] of any start.
fn refused_twice_by(start: &Start<'_>, on: bool) {
    let mut c = start.crew();
    let first = c.go(beyond());
    assert!(
        c.held_for(&first, 0),
        "SETUP: held up for it first: {:?}",
        first.got
    );
    let r = read(&c.w);
    assert_eq!(
        c.rows_in(&r, 0, (0, first.span.1)),
        0,
        "SETUP: nobody in it"
    );
    c.keep_path(&r, first.span, "first");
    let second = c.go(beyond());
    let r = read(&c.w);
    c.keep_path(&r, second.span, "second");
    println!(
        "second, rows with a carrier in the part: {}",
        c.rows_in(&r, 0, second.span)
    );
    c.still_held(&r, 0);
    c.no_world_move();
    if !on {
        assert!(c.held_for(&second, 0), "refused the same: {:?}", second.got);
        assert_eq!(c.rows_in(&r, 0, second.span), 0, "nobody in it");
        assert_eq!(r.named("souls:pass", 0).len(), 0);
        return;
    }
    assert_eq!(second.got.kind, 1, "let through it: {:?}", second.got);
    let ticks = c.one_pass(&r, 0, second.span, "done");
    let (most, n) = c.slow(&r, ticks);
    assert_eq!(ladder(&r, second.span.0), [""; 0], "no step of the ladder");
    println!(
        "let through for {} ticks, {n} with a row, at most {most} µm a tick",
        ticks[1].1 - ticks[0].1
    );
    assert!(c.rows_in(&r, 0, second.span) > 0, "through its outline");
    let (east, q) = (
        c.seated[0].2.iter().map(|p| p[0]).max().unwrap(),
        &c.seated[0].2,
    );
    for p in second.at {
        assert!(
            p.x > east && !within(q, [p.x, p.z], R),
            "beyond it, clear of it: {p:?}"
        );
    }
    c.load_is_clear(&r, second.span);
}

#[test]
fn forgiving_1_a_rail_in_a_trestle_on() {
    refused_twice("1ra", true, rail(X, 700));
}

#[test]
fn forgiving_1_a_rail_in_a_trestle_off() {
    refused_twice("1rb", false, rail(X, 700));
}

#[test]
fn forgiving_1_a_rack_beam_in_a_holder_on() {
    refused_twice("1ba", true, beam(X, 700));
}

#[test]
fn forgiving_1_a_rack_beam_in_a_holder_off() {
    refused_twice("1bb", false, beam(X, 700));
}

/// A part's own entry: its kind, its bounds (mm) with a grip 1 m either way along z, and what else its geometry says.
fn part_entry(kind: &str, [w, h, d]: [i64; 3], more: &str) -> String {
    format!(
        r#"{{"format": "souls-entry/1", "kind": "{kind}", "owner": "thing",
  "state": {{"hold_crew": {{"n": 28, "type": "int", "unit": "count", "default": 2, "audience": {{"rule": "everyone"}}}}}},
  "points": {{"grip_l": {{"role": "grip", "at_mm": [0, {g}, -1000]}}, "grip_r": {{"role": "grip", "at_mm": [0, {g}, 1000]}}}},
  "geometry": {{"bounds_mm": [{w}, {h}, {d}]{more}}},
  "motion": {{"how": "two_hands"}}, "loose": {{"ever": true}}, "text": {{"card": "card"}}, "card": {{"text": "card"}}}}"#,
        g = h / 2
    )
}

/// A crew refused once for its first seated part, as today.
fn refused_once(start: &Start<'_>) -> Crew {
    let mut c = start.crew();
    let first = c.go(start.beyond);
    assert!(c.held_for(&first, 0), "SETUP: held up for it first: {:?}", first.got);
    c
}

/// `went` was refused as today for seated part 0, nobody went into it, nothing was let through, the load is held.
fn refused_as_today(c: &Crew, went: &Went, what: &str) {
    let r = read(&c.w);
    assert!(c.held_for(went, 0), "{what}: refused as today: {:?}", went.got);
    assert_eq!(r.named("souls:pass", 0).len(), 0, "{what}: nothing let through");
    assert_eq!(c.rows_in(&r, 0, (0, r.records)), 0, "{what}: nobody in it");
    c.still_held(&r, 0);
    c.no_world_move();
}

/// The last resort: an agent whose crew was refused walks it round, each leg clear of the part, and nobody goes
/// through anything.
#[test]
fn forgiving_2_a_clear_way_round_is_walked_and_nothing_is_passed() {
    let mut c = refused_once(&Start::new("2a", true, vec![rail(X, 700)]));
    let north = Z + 4_500_000;
    for to in [
        v3(52_000_000, 0, Z),
        v3(52_000_000, 0, north),
        v3(58_600_000, 0, north),
        beyond(),
    ] {
        let went = c.go(to);
        assert_eq!(went.got.kind, 1, "a leg round, to {to:?}: {:?}", went.got);
        let off = apart_mm(went.at[0], to);
        assert!(off <= 100, "its front ends at {:?}, {off} mm off {to:?}", went.at[0]);
    }
    let r = read(&c.w);
    assert_eq!(r.named("souls:pass", 0).len(), 0, "nothing let through");
    assert_eq!(c.rows_in(&r, 0, (0, r.records)), 0, "nobody in the part");
    c.still_held(&r, 0);
    c.no_world_move();
}

/// Two parts across the way: let through the one it was refused for, and refused, as today, for the second.
#[test]
fn forgiving_2_a_second_part_on_the_way_is_still_refused() {
    let mut c = refused_once(&Start::new(
        "2b",
        true,
        vec![rail(X, 700), rail(X + 1_500_000, 700)],
    ));
    let second = c.go(beyond());
    let r = read(&c.w);
    let ticks = c.one_pass(&r, 0, second.span, "souls:crew-held-up");
    println!("slow: {:?}", c.slow(&r, ticks));
    assert!(c.held_for(&second, 1), "refused for the second: {:?}", second.got);
    assert!(c.rows_in(&r, 0, second.span) > 0, "through the first");
    assert_eq!(c.rows_in(&r, 1, (0, r.records)), 0, "nobody in the second");
    c.still_held(&r, 0);
    c.load_is_clear(&r, second.span);
    c.no_world_move();
}

/// Let through as it walks up to the part at a walk's pace: every carrier is at the cap from its very next step,
/// before anyone is in the part. (The cap starting a tick late fails this.)
#[test]
fn forgiving_2_the_cap_starts_before_anyone_moves_again() {
    let mut c = refused_once(&Start::new("2c", true, vec![rail(X, 700)]));
    let back = c.go(v3(51_500_000, 0, Z));
    assert_eq!(back.got.kind, 1, "SETUP: back from it: {:?}", back.got);
    let second = c.go(beyond());
    let r = read(&c.w);
    assert_eq!(second.got.kind, 1, "let through it: {:?}", second.got);
    let ticks = c.one_pass(&r, 0, second.span, "done");
    let before = r.path(&[c.f], (second.span.0, ticks[0].0 + 1));
    let fast = before
        .windows(2)
        .map(|w| plan_um(w[0].1[0], w[1].1[0]))
        .max()
        .unwrap_or(0);
    assert!(fast > 60_000, "SETUP: at a walk's pace before it: {fast} µm a tick");
    let met = c.rows_in(&r, 0, (second.span.0, ticks[0].0 + 1));
    assert_eq!(met, 0, "nobody in it as it is let through");
    println!("{fast} µm a tick before; then {:?}", c.slow(&r, ticks));
    c.still_held(&r, 0);
    c.load_is_clear(&r, second.span);
    c.no_world_move();
}

fn plan_um(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// A walk its Soul's client sends by reflex, not its agent, is refused as today.
#[test]
fn forgiving_2_a_reflex_walk_is_refused_as_today() {
    let mut c = refused_once(&Start::new("2d", true, vec![rail(X, 700)]));
    let mut p = c.onward(beyond());
    p.insert(4, c.crew.to_value());
    let from = read(&c.w).records;
    let h = &mut c.hands[0];
    h.sequence += 1;
    let i = Intent {
        actor: Actor::Soul(h.soul),
        verb: Name::new("eden:walk").unwrap(),
        target: Some(Target::Node(c.g)),
        parameters: p,
        sequence: h.sequence,
        basis: basis(h.lineage, 0),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: true,
    };
    let bytes = encode(&i.to_value()).unwrap();
    let len = u32::try_from(bytes.len()).unwrap().to_be_bytes();
    h.s.write_all(&len).unwrap();
    h.s.write_all(&bytes).unwrap();
    let got = socket_end(&mut h.s);
    let at = c.at_rest();
    let span = (from, read(&c.w).records);
    println!("reflex: {got:?}");
    refused_as_today(&c, &Went { got, span, at }, "a reflex walk");
}

/// A walk to a thing, with no point on the carry's ground, is refused as today: where it ends is not known.
#[test]
fn forgiving_2_a_walk_with_no_goal_on_the_ground_is_refused_as_today() {
    let mut c = refused_once(&Start::new("2e", true, vec![rail(X, 700)]));
    let to = {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        let g = t.handle(c.g).unwrap();
        let mut under = t.children(g).unwrap().iter().filter_map(|h| t.node(*h));
        let bay = under.find(|n| n.kind().as_str().starts_with("mars:rack_bay@"));
        bay.expect("SETUP: the site's bay").id()
    };
    let went = c.sent(to, BTreeMap::new());
    refused_as_today(&c, &went, "a walk with no goal on the ground");
}

/// A pocket on the crews' line, west of the part: 0.84 m wide, its one mouth at x 53.9 m, its walls 0.8 m high (a load is
/// carried over them).
fn pocket(batch: &mut PlaceEdit<'_>, w: &Seeded, rules: &replica::tree::Rules) {
    let quarter = Quat::from_yaw_mdeg(90_000).unwrap();
    for (at, turn) in [
        ((52_700_000, Z - 500_000), Quat::IDENTITY),
        ((52_700_000, Z + 500_000), Quat::IDENTITY),
        ((51_420_000, Z), quarter),
    ] {
        batch(vec![thing(1, rules, "yard:lane", w.ground, None, at, turn)]);
    }
}

/// What the world itself does to a carrier of a crew that could be let through lets nobody through: its front stands
/// in the only way a third Soul has to where it is sent. The same is said with the switch off. Prints which of the
/// world's own words came up of the front: one that did not is not tested by this.
#[test]
fn forgiving_2_the_worlds_own_moves_are_never_let_through() {
    let run = |tag: &str, on: bool| {
        let mut start = Start::new(tag, on, vec![rail(X, 700)]);
        start.souls = 3;
        start.entries = vec![("yard_lane.json", LANE.to_owned())];
        start.more = &pocket;
        let mut c = refused_once(&start);
        let (from, g) = (read(&c.w).records, c.g);
        for to in [v3(X + 2_500_000, 0, Z), v3(52_500_000, 0, Z)] {
            c.hands[2].walk_to(g, to);
            println!("[{tag}] the third to {to:?}: {:?}", socket_end(&mut c.hands[2].s));
        }
        // A Soul has its body from its first act on.
        let third = body_of(&c.w, c.w.souls[2]);
        let at = rest(&c.w, &[c.f, c.b, third]);
        let r = read(&c.w);
        let said: Vec<String> = said_of_all(&c.w, &entries_now(&c.w))
            .iter()
            .map(super::step_out::Said::text)
            .collect();
        let names: Vec<String> = ladder(&r, from).iter().map(|n| (*n).to_owned()).collect();
        println!("[{tag}] COVERED {names:?}; at rest {at:?}; {said:?}");
        assert_eq!(r.named("souls:pass", 0).len(), 0, "{tag}: nothing let through");
        (names, c.rows_in(&r, 0, (from, r.records)), set_down(&r, from))
    };
    let (on, off) = (run("2fn", true), run("2ff", false));
    println!("carrier rows in the part, and set-downs: on {:?}, off {:?}", (on.1, &on.2), (off.1, &off.2));
    assert!(on.0.iter().any(|n| n == "souls:make-way"), "NOT TESTED: {:?}", on.0);
    assert_eq!(on, off, "the same on and off");
}

/// A follower that finishes a crew's turn once its walk is over, with no walk its agent sent under way, is stopped
/// before the part, as today, and nothing is let through.
#[test]
fn forgiving_2_a_follower_with_no_agents_walk_is_never_let_through() {
    let part = Seat {
        north: false,
        ..rail(X, 700)
    };
    let mut c = refused_once(&Start::new("2g", true, vec![part]));
    let back = c.go(v3(52_000_000, 0, Z));
    assert_eq!(back.got.kind, 1, "SETUP: back from it: {:?}", back.got);
    let from = read(&c.w).records;
    let (g, mut ends) = (c.g, Vec::new());
    // Led by the back: the crew turned north, then, in a walk of 30 mm, east again.
    for (x, heading) in [(50_800_000, [0, 1_000_000]), (50_830_000, [1_000_000, 0])] {
        let p = BTreeMap::from([
            (1, Value::Array(vec![int(x), int(0), int(Z)])),
            (3, Value::Array(heading.iter().map(|v| int(*v)).collect())),
        ]);
        c.hands[1].send("eden:walk", g, p);
        let got = socket_end(&mut c.hands[1].s);
        let at = c.at_rest();
        println!("led by the back to x {x}, heading {heading:?}: {got:?}; at rest {at:?}");
        ends.push((got.kind, at));
    }
    let r = read(&c.w);
    assert_eq!(ends[0].0, 1, "SETUP: turned north");
    let off = gap(&c.seated[0].2, ends[1].1[0]);
    assert_eq!(r.named("souls:pass", 0).len(), 0, "nothing let through");
    assert_eq!(c.rows_in(&r, 0, (from, r.records)), 0, "nobody in it");
    assert!((R..R + 600_000).contains(&off), "NOT TESTED: its front stopped {off} µm from it");
    c.still_held(&r, 0);
    no_world_move(&r, 0);
}

/// (a): a walk whose end leaves a carrier's place within a body's radius of the part is refused as today.
#[test]
fn forgiving_3_a_an_end_place_beside_the_part_is_refused() {
    let mut c = refused_once(&Start::new("3a", true, vec![rail(X, 700)]));
    // The back's place, a span behind the front's goal, 0.2 m past the part's middle.
    let [f, b] = c.at_rest();
    let to = v3(X + 200_000 + plan_um(f, b), 0, Z);
    let went = c.go(to);
    refused_as_today(&c, &went, "an end place beside it");
}

/// (b): a part with a floor of its own is refused as today, though it is as low as one that is not.
#[test]
fn forgiving_3_b_a_part_with_its_own_floor_is_refused() {
    let plank = seat("yard:plank", [200, 60, 2400], (X, Z), 700);
    let mut start = Start::new("3b", true, vec![plank]);
    // At its north end, clear of where the crew crosses it: one all along it closes the ground under it.
    let floor = r#", "floors": [{"top_mm": 60, "size_mm": [200, 300], "at_mm": [0, 1050]}]"#;
    start.entries = vec![("yard_plank.json", part_entry("yard:plank", plank.bounds, floor))];
    let mut c = refused_once(&start);
    let went = c.go(beyond());
    refused_as_today(&c, &went, "a part with its own floor");
}

/// (c), as #5658 has it: a part the load's straight way meets is passed too, slowly, the load going through it: only
/// what is fixed and no part's own box still turns the walk down (the never-allowed starts below).
#[test]
fn forgiving_3_c_a_part_the_load_would_meet_is_let_through() {
    let mut c = refused_once(&Start::new("3c", true, vec![rail(X, 1_020)]));
    let went = c.go(beyond());
    let r = read(&c.w);
    assert_eq!(went.got.kind, 1, "let through it: {:?}", went.got);
    c.one_pass(&r, 0, went.span, "done");
    c.still_held(&r, 0);
    c.no_world_move();
}

/// A part of kind `kind` and `bounds`, whose geometry says `more`, turned `turn` in its slot, is refused as today.
fn height_refused(tag: &str, kind: &'static str, bounds: [i64; 3], more: &str, turn: Quat) {
    let seat = Seat {
        turn,
        ..seat(kind, bounds, (X, Z), 600)
    };
    let mut start = Start::new(tag, true, vec![seat]);
    start.entries = vec![("yard_other.json", part_entry(kind, bounds, more))];
    let mut c = refused_once(&start);
    let went = c.go(beyond());
    refused_as_today(&c, &went, tag);
}

const NO_BOXES: &str = r#", "solids_mm": []"#;

/// A part 300 mm high with no walk boxes, as its entry's own list of them is empty.
#[test]
fn forgiving_3_h_a_taller_part_with_no_walk_boxes_is_refused() {
    height_refused("3ha", "yard:tall", [60, 300, 2400], NO_BOXES, Quat::IDENTITY);
}

/// A part as low as a rail, but with no walk boxes as its entry says, not for its height. (Dropping (ii) fails this.)
#[test]
fn forgiving_3_h_a_low_part_whose_entry_opts_out_is_refused() {
    height_refused("3hb", "yard:low", [60, 60, 2400], NO_BOXES, Quat::IDENTITY);
}

/// A part 60 mm high where it lies, seated on its edge: 300 mm high as it is seated. (Dropping (i) fails this.)
#[test]
fn forgiving_3_h_a_low_part_seated_on_its_edge_is_refused() {
    const HALF: i64 = 759_250_125;
    let on_edge = Quat::new(HALF, 0, 0, HALF).unwrap();
    height_refused("3hc", "yard:slat", [300, 60, 2400], "", on_edge);
}

/// The real low parts are let through: a deck's beam, a 2x4 and a shade's rail (the rack's beam is step 1's).
#[test]
fn forgiving_3_h_the_real_low_parts_are_let_through() {
    let across = Quat::from_yaw_mdeg(90_000).unwrap();
    for (tag, kind, bounds, turn) in [
        ("3hd", "mars:deck_beam", [51, 102, 2743], Quat::IDENTITY),
        ("3he", "mars:two_by_four", [1829, 89, 38], across),
        ("3hf", "mars:timber_rail", [100, 100, 3100], Quat::IDENTITY),
    ] {
        let seat = Seat {
            turn,
            ..seat(kind, bounds, (X, Z), 700)
        };
        let mut start = Start::new(tag, true, vec![seat]);
        let rail = "../../../content/kinds/carpentry/timber_rail.json";
        let rail = Path::new(env!("CARGO_MANIFEST_DIR")).join(rail);
        let rail = std::fs::read_to_string(rail).unwrap();
        start.entries = vec![("timber_rail.json", rail)];
        refused_twice_by(&start, true);
    }
}

/// Where a let-through crew's front is sent in the never-pass starts, a barrier all round it, µm.
fn closed_in() -> Vec3 {
    v3(62_000_000, 0, Z)
}

/// The yard's facts without its build site's bay (in the way east of the crews), and `more` of each list's rows.
fn yard_with(facts: &str, more: &[(&str, String)]) -> String {
    let mut f = json::parse(facts).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    for (k, v) in top.iter_mut() {
        if let json::Value::Arr(rows) = v {
            if k == "things" {
                rows.retain(|t| t.get("id").and_then(json::Value::str) != Some("site-bay"));
            }
            for (_, text) in more.iter().filter(|(to, _)| to == k) {
                let json::Value::Arr(a) = json::parse(&format!("[{text}]")).unwrap() else {
                    panic!("rows")
                };
                rows.extend(a);
            }
        }
    }
    if let Some((_, text)) = more.iter().find(|(to, _)| *to == "ground") {
        top.push(("ground".into(), json::parse(text).unwrap()));
    }
    f.to_json()
}

/// A wall 0.8 m high (a load is carried over it) all round [`closed_in`], 1 m from it, with a gap `gap` mm wide in its
/// west side.
fn ring(gap: i64) -> String {
    let side = (1_100 - gap / 2) / 2;
    let west = match gap {
        0 => "[-1000, 0, 100, 1100, 0, 0, 800, 5, 0]".to_owned(),
        _ => [-1, 1]
            .map(|k| {
                let z = k * (gap / 2 + side);
                format!("[-1000, {z}, 100, {side}, 0, 0, 800, 5, 0]")
            })
            .join(", "),
    };
    format!(
        r#""solids": [{west}, [1000, 0, 100, 1100, 0, 0, 800, 5, 0], [0, -1000, 1100, 100, 0, 0, 800, 5, 0],
            [0, 1000, 1100, 100, 0, 0, 800, 5, 0]]"#
    )
}

fn built(id: &str, def: &str, parent: &str, [x, z]: [i64; 2], more: &str) -> String {
    format!(
        r#"{{"id": "{id}", "def": "{def}", "ref": "{def}", "parent": {parent}, "pose": [{x}, 0, {z}, 0],
           "scale_ppm": 1000000, "name": "{id}", {more}}}"#
    )
}

/// What a never-pass start puts past the rail: how far past its legal edge a body's middle at a place is (µm, less than
/// none on legal ground), the boxes a load is kept out of, and the points the crew's front is sent to, in order.
struct Barrier {
    past: Box<dyn Fn(Vec3) -> i64>,
    boxes: Vec<([Xz; 4], [i64; 2])>,
    to: Vec<Vec3>,
}

fn rect([x0, x1, z0, z1]: [i64; 4]) -> [Xz; 4] {
    [[x0, z0], [x0, z1], [x1, z1], [x1, z0]].map(|[x, z]| [x * 1000, z * 1000])
}

/// How far `p` is inside `[x0, x1, z0, z1]` (mm): µm from its nearest side, less than none outside it.
fn into([x0, x1, z0, z1]: [i64; 4], p: Vec3) -> i64 {
    let d = [p.x - x0 * 1000, x1 * 1000 - p.x, p.z - z0 * 1000, z1 * 1000 - p.z];
    let least = *d.iter().min().unwrap();
    match least >= 0 {
        true => least,
        false => -gap(&rect([x0, x1, z0, z1]), p),
    }
}

/// How far `p` is from the box `q` on the plan, µm: none inside it.
fn gap(q: &[Xz; 4], p: Vec3) -> i64 {
    if within(q, [p.x, p.z], 0) {
        return 0;
    }
    let side = |k: usize| {
        let (a, b) = (q[k], q[(k + 1) % 4]);
        let d = [i128::from(b[0] - a[0]), i128::from(b[1] - a[1])];
        let w = [i128::from(p.x - a[0]), i128::from(p.z - a[1])];
        let dd = (d[0] * d[0] + d[1] * d[1]).max(1);
        let t = (w[0] * d[0] + w[1] * d[1]).clamp(0, dd);
        let e = [w[0] - d[0] * t / dd, w[1] - d[1] * t / dd];
        (e[0] * e[0] + e[1] * e[1]).isqrt() as i64
    };
    (0..4).map(side).min().unwrap()
}

/// The ring's boxes ([`ring`], its gap `wide` mm) where it stands.
fn ring_boxes(wide: i64) -> Vec<[i64; 4]> {
    let (x, z) = (62_000, -25_000);
    let at = |cx: i64, cz: i64, hx: i64, hz: i64| [x + cx - hx, x + cx + hx, z + cz - hz, z + cz + hz];
    let mut out = vec![
        at(1_000, 0, 100, 1_100),
        at(0, -1_000, 1_100, 100),
        at(0, 1_000, 1_100, 100),
    ];
    let side = (1_100 - wide / 2) / 2;
    match wide {
        0 => out.push(at(-1_000, 0, 100, 1_100)),
        _ => out.extend([-1, 1].map(|k| at(-1_000, k * (wide / 2 + side), 100, side))),
    }
    out
}

/// The ring: nobody's middle nearer than a body's radius to a box of it, nor inside it.
fn ringed(wide: i64) -> Barrier {
    let boxes = ring_boxes(wide);
    let quads: Vec<[Xz; 4]> = boxes.iter().map(|b| rect(*b)).collect();
    let of = quads.clone();
    Barrier {
        past: Box::new(move |p| {
            let inside = into([61_000, 63_000, -26_000, -24_000], p);
            let near = of.iter().map(|q| R - gap(q, p)).max().unwrap();
            if inside > 0 { R + inside } else { near }
        }),
        boxes: quads.into_iter().map(|q| (q, [0, 800_000])).collect(),
        to: vec![closed_in(), v3(60_700_000, 0, Z)],
    }
}

/// A place nobody's middle goes into, at all, sent into it and to just past its edge.
fn pit(of: [i64; 4]) -> Barrier {
    Barrier {
        past: Box::new(move |p| into(of, p)),
        boxes: Vec::new(),
        to: vec![closed_in(), v3(of[0] * 1000 + 200_000, 0, Z)],
    }
}

/// One run of a never-pass start: the crew refused once for the part, then sent on to each point past the barrier.
struct Sent {
    c: Crew,
    from: [Vec3; 2],
    /// How many of those walks were let through, and whether the first was before anyone was near the barrier.
    passes: usize,
    before: bool,
    /// The furthest any carrier's row, and any of the load's samples, is past the legal edge.
    past: [i64; 2],
    reasons: Vec<String>,
    /// Whether the load, as it is held, is in a box of the barrier, in any sample.
    boxed: Option<u64>,
}

fn sent_past(start: &Start<'_>, on: bool, barrier: &Barrier) -> Sent {
    let mut c = refused_once(start);
    let from = c.at_rest();
    let mark = read(&c.w).records;
    let mut reasons = Vec::new();
    for to in &barrier.to {
        let went = c.go(*to);
        reasons.push(format!("{} {}", went.got.kind, went.got.reason));
    }
    let r = read(&c.w);
    let passes = r.named("souls:pass", mark);
    let ours = |w: &&(usize, u64, Id, Vec3)| w.2 == c.f || w.2 == c.b;
    let furthest = |rows: &mut dyn Iterator<Item = Vec3>| rows.map(|p| (barrier.past)(p)).max();
    let bodies = furthest(&mut r.rows.iter().filter(ours).map(|w| w.3));
    let load = r.motions.iter().filter(|m| m.2 == c.crew);
    let load = furthest(&mut load.map(|m| m.3.0));
    let near = r.rows.iter().filter(ours);
    let near = near.filter(|w| (barrier.past)(w.3) > -1_000_000).map(|w| w.0).min();
    let before = match (passes.first(), near) {
        (Some(p), Some(n)) => p.0 < n,
        (p, _) => p.is_some(),
    };
    // The load, as it is held, in no box of the barrier.
    let kinds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
    let entry = std::fs::read_to_string(kinds.join("rack_beam.json")).unwrap();
    let held = Load::of(&json::parse(&entry).unwrap()).unwrap();
    let (quads, heights) = barrier.boxes.iter().cloned().unzip();
    let fixed = Fixed::with_heights(quads, heights);
    let mut boxed = r.motions.iter().filter(|m| m.2 == c.crew).filter(|m| {
        let (q, band) = outline_at(&held, m.3, 0).unwrap();
        fixed.hit_but(&q, band, &[]).is_some()
    });
    let boxed = boxed.next().map(|m| m.1);
    let passes = passes.len();
    let out = Sent {
        c,
        from,
        passes,
        before,
        past: [bodies.expect("NO RESULT: rows"), load.expect("NO RESULT: samples")],
        reasons,
        boxed,
    };
    println!(
        "{}: switch {on}, {} let through (before it was near: {}), past the edge at most {:?} µm, {:?}",
        start.tag, out.passes, out.before, out.past, out.reasons
    );
    out
}

/// Past the part there is no way to where the crew is sent but through a barrier. Let through the part, its carriers
/// never leave legal ground, cross the barrier, or go further past its legal edge than in the switch-off run from the
/// same start, nor does its load, in any row (1 µm for the engine's rounding). Nobody is moved or set down on, and each
/// carrier walks out. (A build whose let-through crew ignores the ground's and the walls' checks fails this.)
fn never_by(make: &dyn Fn(&str, bool) -> Sent, tag: &str) {
    let (mut on, mut off) = (make(&format!("{tag}n"), true), make(&format!("{tag}f"), false));
    assert_eq!(on.from, off.from, "NO RESULT: two different starts");
    assert_eq!(off.passes, 0, "off: none let through");
    for (k, what) in ["a carrier", "the load"].iter().enumerate() {
        let most = off.past[k].max(0) + 1;
        assert!(on.past[k] <= most, "{what} is {} µm past the legal edge, at most {most}", on.past[k]);
    }
    assert!(on.passes > 0 && on.before, "NOT TESTED: not let through before it was near");
    assert!(on.past[0] > -1_000_000, "NOT TESTED: no carrier came within a metre of it");
    assert_eq!((on.boxed, off.boxed), (None, None), "the load in a box, at the tick");
    let mut down = Vec::new();
    for (run, what) in [(&mut on, "on"), (&mut off, "off")] {
        let r = read(&run.c.w);
        run.c.still_held(&r, 0);
        no_world_move(&r, 0);
        down.push(run.c.leave_and_walk_out(what));
    }
    println!("{tag}: set down {down:?}");
    assert_eq!(down[0], down[1], "STOP: a set-down of another kind");
}

fn never(tag: &str, barrier: &Barrier, facts: &dyn Fn(String) -> String) {
    never_by(
        &|tag, on| {
            let mut start = Start::new(tag, on, vec![rail(X, 700)]);
            start.facts = facts;
            sent_past(&start, on, barrier)
        },
        tag,
    );
}

/// The open ground ends at z -32 m. The crew goes south to it, its load held along its way, past a rail that lies
/// across it.
#[test]
fn forgiving_4_never_off_the_grounds_edge() {
    let quarter = Quat::from_yaw_mdeg(90_000).unwrap();
    let barrier = Barrier {
        past: Box::new(|p| -32_000_000 - p.z),
        boxes: Vec::new(),
        to: vec![v3(X, 0, -32_300_000)],
    };
    never_by(
        &|tag, on| {
            let across = Seat {
                hold: quarter,
                ..seat("yard:rail", [60, 60, 2400], (X, -27_200_000), 700)
            };
            let mut start = Start::new(tag, on, vec![across]);
            (start.load, start.east) = ((X, -23_700_000), false);
            start.beyond = v3(X, 0, -31_200_000);
            sent_past(&start, on, &barrier)
        },
        "4e",
    );
}

#[test]
fn forgiving_4_never_through_a_wall() {
    never("4w", &ringed(0), &|f| {
        let wall = built("wall", "testworld-ring@1", "null", [62_000, -25_000], &ring(0));
        yard_with(&f, &[("things", wall)])
    });
}

/// The gate is shut, and 0.4 m wide: nobody can use it today. (Today's walks open an ordinary shut door.)
#[test]
fn forgiving_4_never_through_a_closed_gate() {
    never("4g", &ringed(400), &|f| {
        let more = format!(
            r#"{}, "rooms": [], "floors": [], "openings": [{{"id": "gate", "kind": "door", "at": [-1000, 0],
               "yaw": 90000, "width": 400, "height": 800, "level": 0, "from": null, "to": "outside"}}]"#,
            ring(400)
        );
        let fence = built("fence", "testworld-ring@1", "null", [62_000, -25_000], &more);
        let shut = r#""door": {"open": false}"#;
        let gate = built("gate", "testworld-door@1", "\"fence\"", [-1_000, 0], shut);
        let link = r#"{"door": "gate", "thing": "fence", "opening": "gate"}"#;
        yard_with(
            &f,
            &[("things", fence), ("things", gate), ("doors", link.to_owned())],
        )
    });
}

#[test]
fn forgiving_4_never_through_water() {
    never("4r", &pit([59_500, 64_500, -27_500, -22_500]), &|f| {
        // Round an island 2 m across: 1.5 m of water on every side.
        let pond = [
            [59_500, 61_000, -27_500, -22_500],
            [63_000, 64_500, -27_500, -22_500],
            [61_000, 63_000, -27_500, -26_000],
            [61_000, 63_000, -24_000, -22_500],
        ]
        .iter()
        .enumerate()
        .map(|(k, [x0, x1, z0, z1])| {
            format!(
                r#"{{"id": "pond{k}.water", "of": "water", "kind": "sea", "name": "pond",
                   "polygon": [[{x0}, {z0}], [{x1}, {z0}], [{x1}, {z1}], [{x0}, {z1}]], "level": -200}}"#
            )
        });
        yard_with(&f, &[("places", pond.collect::<Vec<_>>().join(", "))])
    });
}

#[test]
fn forgiving_4_never_down_an_unsafe_drop() {
    never("4d", &pit([59_000, 65_000, -28_000, -22_000]), &|f| {
        // Flat ground of 1 m cells, and a pit 3 m deep round the goal, its sides a cell wide.
        let n = 64;
        let tile = |tx: i64, tz: i64| {
            let mut heights = Vec::new();
            for j in 0..=n {
                for i in 0..=n {
                    let (x, z) = (tx * n + i, tz * n + j);
                    let pit = (x - 62).abs() <= 2 && (z + 25).abs() <= 2;
                    heights.extend((if pit { -3_000i32 } else { 0 }).to_le_bytes());
                }
            }
            format!(
                r#"{{"tx": {tx}, "tz": {tz}, "heights": "{}", "classes": "{}"}}"#,
                base64(&heights),
                base64(&vec![0u8; (n * n) as usize])
            )
        };
        let tiles = [-2, -1, 0, 1]
            .iter()
            .flat_map(|tx| [-1, 0, 1].map(|tz| tile(*tx, tz)))
            .collect::<Vec<_>>()
            .join(", ");
        let ground = format!(r#"{{"tileM": {n}, "tiles": [{tiles}]}}"#);
        yard_with(&f, &[("ground", ground)])
    });
}

/// Standard base64, for the terrain written in a test.
fn base64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            match k <= c.len() {
                true => s.push(A[(n >> (18 - 6 * k) & 63) as usize] as char),
                false => s.push('='),
            }
        }
    }
    s
}

/// The steps of the never-stuck ladder the world says it took, from record `from` on, in order.
fn ladder(r: &Read, from: usize) -> Vec<&str> {
    let said = r.events.iter().filter(|e| e.0 >= from);
    said.map(|e| e.2.as_str()).filter(|n| LADDER.contains(n)).collect()
}

/// The world has moved nobody itself, from record `from` on.
fn no_world_move(r: &Read, from: usize) {
    let moves = r.events.iter().filter(|e| e.0 >= from && MOVES.contains(&e.2.as_str()));
    let moves: Vec<_> = moves.map(|e| (e.1, &e.2, show(e.3))).collect();
    assert!(moves.is_empty(), "the world moved a body: {moves:?}");
}

/// How each load was set down, from record `from` on: the words of each `souls:carry-set-down`.
fn set_down(r: &Read, from: usize) -> Vec<String> {
    let text = |v: &Value| match v {
        Value::Text(t) => Some(t.as_str().to_owned()),
        Value::Bytes(b) => String::from_utf8(b.clone()).ok(),
        _ => None,
    };
    let downs = r.named("souls:carry-set-down", from);
    downs
        .iter()
        .map(|e| {
            let words = e.4.values().filter_map(text);
            words.filter(|t| t.contains("souls:")).collect::<Vec<_>>().join(" ")
        })
        .collect()
}

/// The front's Soul and the back's offer, accept and take `load`, standing at its `ends`: the crew, and their bodies.
fn form(w: &Seeded, hands: &mut [Hand], load: Id, ends: [Vec3; 2]) -> (Id, Id, Id) {
    let g = w.ground;
    // One at a time, so two worlds' Souls get their bodies in the same order and start from the same places.
    for (k, end) in ends.into_iter().enumerate() {
        hands[k].walk_to(g, end);
        let got = socket_end(&mut hands[k].s);
        assert_eq!(got.kind, 1, "SETUP: to its end: {got:?}");
    }
    let (f, b) = (body_of(w, w.souls[0]), body_of(w, w.souls[1]));
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, pinned_activity(w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![b.to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "SETUP: offered: {got:?}");
    let crew = created_by(w, &got.entries, "mars:carry_activity@");
    let got = hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "SETUP: accepted: {got:?}");
    let got = hands[0].act("part:take", crew, BTreeMap::from([(1, load.to_value())]));
    assert_eq!(got.kind, 1, "SETUP: taken: {got:?}");
    assert_eq!(where_is(w, load).0, Some(crew), "SETUP: the load is in its crew");
    (crew, f, b)
}

impl Crew {
    /// The load, down on the ground, is nowhere near anyone's middle and in no seated part.
    fn load_is_down_clear(&self, what: &str) {
        // A set-down takes its own time: its load is on the ground at its end.
        let t0 = Instant::now();
        while where_is(&self.w, self.load).0 != Some(self.g) && t0.elapsed() < Duration::from_secs(20) {
            std::thread::sleep(Duration::from_millis(200));
        }
        assert_eq!(where_is(&self.w, self.load).0, Some(self.g), "{what}: the load is down");
        let (q, h) = part_box(&self.w, self.load, [51, 102, 2743]);
        let at = self.at_rest();
        println!("{what}: front and back {at:?}, the load {q:?} {h:?}");
        for p in at {
            assert!(gap(&q, p) >= R, "STOP: {what}: the load is {} µm from {p:?}", gap(&q, p));
        }
        let (quads, heights) = self.seated.iter().map(|s| (s.2, s.3)).unzip();
        let fixed = Fixed::with_heights(quads, heights);
        let met = fixed.hit_but(&q, h, &[]);
        assert!(met.is_none(), "STOP: {what}: the load is in a seated part: {met:?}");
    }

    /// Soul `k` walks out: one of its own walks, 1.2 m a way each tried once, is answered done and leaves it at rest at
    /// least 900 mm from where that walk began, with no move by the world since it was sent.
    fn walks_out(&mut self, k: usize, what: &str) {
        let body = body_of(&self.w, self.w.souls[k]);
        let m = 1_200_000;
        for (dx, dz) in [(-m, 0), (m, 0), (0, -m), (0, m)] {
            let at = rest(&self.w, &[body])[0];
            let from = read(&self.w).records;
            let g = self.g;
            self.hands[k].walk_to(g, v3(at.x + dx, 0, at.z + dz));
            let got = socket_end(&mut self.hands[k].s);
            let to = rest(&self.w, &[body])[0];
            let far = plan_um(at, to);
            println!("{what}: Soul {k} from {at:?} to {to:?}, {far} µm: {} {}", got.kind, got.reason);
            no_world_move(&read(&self.w), from);
            if got.kind == 1 && far >= 900_000 {
                return;
            }
        }
        panic!("STOP: {what}: Soul {k} cannot walk out");
    }

    /// The back leaves the crew, which sets its load down as a leave does today, and each carrier walks out. How the
    /// load was set down.
    fn leave_and_walk_out(&mut self, what: &str) -> Vec<String> {
        let from = read(&self.w).records;
        let crew = self.crew;
        let got = self.hands[1].act("activity:leave", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "SETUP: {what}: the back leaves: {got:?}");
        self.hands[0].crew = None;
        self.at_rest();
        self.out_after(from, what)
    }

    /// The load is down, clear, since record `from`, and each carrier walks out. How it was set down.
    fn out_after(&mut self, from: usize, what: &str) -> Vec<String> {
        self.load_is_down_clear(what);
        let down = set_down(&read(&self.w), from);
        // One still in the crew, its load down, is free to go; it says so first.
        let crew = self.crew;
        for k in 0..2 {
            let got = self.hands[k].act("activity:leave", crew, BTreeMap::new());
            println!("{what}: Soul {k} leaves: {} {}", got.kind, got.reason);
            self.hands[k].crew = None;
        }
        for k in 0..2 {
            self.walks_out(k, what);
        }
        down
    }
}

/// A way that takes longer than the ladder's 15 s: a walk let through, kept moving, gets to its goal with no step of it.
/// (Measured against a walk's own pace, it would end short of it.)
#[test]
fn forgiving_5_a_long_pass_gets_there_with_no_step_of_the_ladder() {
    let mut start = Start::new("5a", true, vec![rail(X, 700)]);
    start.load = (49_900_000, Z);
    let mut c = refused_once(&start);
    let to = v3(59_900_000, 0, Z);
    let went = c.go(to);
    let r = read(&c.w);
    println!("steps of the ladder: {:?}", ladder(&r, went.span.0));
    assert_eq!(went.got.kind, 1, "there: {:?}", went.got);
    let ticks = c.one_pass(&r, 0, went.span, "done");
    let long = ticks[1].1 - ticks[0].1;
    assert!(long > 300, "SETUP: over 15 s: {long} ticks");
    println!("{long} ticks; {:?}", c.slow(&r, ticks));
    assert!(plan_um(went.at[0], to) <= 100_000, "at its goal: {:?}", went.at[0]);
    assert_eq!(ladder(&r, went.span.0), [""; 0], "no step of the ladder");
    no_world_move(&r, 0);
    c.load_is_clear(&r, went.span);
    c.still_held(&r, 0);
    c.leave_and_walk_out("after a long pass");
}

/// A lane 0.84 m wide on the crews' line, from x 54.7 m to 57.1 m, between two walls 0.8 m high.
fn lane(batch: &mut PlaceEdit<'_>, w: &Seeded, rules: &replica::tree::Rules) {
    for z in [Z - 500_000, Z + 500_000] {
        let at = (X + 1_900_000, z);
        let turn = Quat::IDENTITY;
        batch(vec![thing(1, rules, "yard:lane", w.ground, None, at, turn)]);
    }
}

const LANE: &str = r#"{"format": "souls-entry/1", "kind": "yard:lane", "owner": "thing",
  "geometry": {"bounds_mm": [2400, 800, 160], "solids_mm": [[0, 0, 1200, 80, 0, 0, 800]]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// A crew sent east down the lane, past `seats`, a third Soul standing in it at x 55.7 m: the crew, its walk, where
/// the third stood, and its body.
fn blocked(tag: &str, on: bool, seats: Vec<Seat>) -> (Crew, Went, Vec3, Id) {
    let passes = !seats.is_empty();
    let mut start = Start::new(tag, on, seats);
    start.souls = 3;
    start.entries = vec![("yard_lane.json", LANE.to_owned())];
    start.more = &lane;
    let mut c = if passes { refused_once(&start) } else { start.crew() };
    let g = c.g;
    for to in [v3(X + 4_000_000, 0, Z), v3(X + 1_700_000, 0, Z)] {
        c.hands[2].walk_to(g, to);
        let got = socket_end(&mut c.hands[2].s);
        assert_eq!(got.kind, 1, "SETUP: the third into the lane: {got:?}");
    }
    let third = body_of(&c.w, c.w.souls[2]);
    let stood = rest(&c.w, &[third])[0];
    let went = c.go(beyond());
    (c, went, stood, third)
}

/// Let through, and really blocked, by a Soul standing in the only way: it ends by the ladder's 15 s. Nobody is asked
/// or stepped aside or squeezed past, and each carrier walks out.
#[test]
fn forgiving_5_a_blocked_pass_ends_and_moves_nobody() {
    let (mut c, went, stood, third) = blocked("5b", true, vec![rail(X, 700)]);
    let r = read(&c.w);
    let steps = ladder(&r, went.span.0);
    println!("blocked: {:?} {steps:?}, third at {stood:?}, {:?}", went.got, went.at);
    assert!(steps.iter().all(|s| *s == "souls:reroute"), "only routed again: {steps:?}");
    assert_eq!(went.got.reason, "goal-unreachable", "ended by the ladder");
    let ticks = c.one_pass(&r, 0, went.span, "goal-unreachable");
    println!("{} ticks; {:?}", ticks[1].1 - ticks[0].1, c.slow(&r, ticks));
    assert_eq!(rest(&c.w, &[third])[0], stood, "the third has not moved");
    let moved = r.rows.iter().filter(|w| w.0 >= went.span.0 && w.2 == third).count();
    assert_eq!(moved, 0, "the third, in any row");
    for (tick, at) in r.path(&[c.f, c.b], went.span) {
        for p in at {
            // The space a walk keeps from another Soul's middle; a shoulder turn keeps about half of it.
            let room = 2 * skills::route::ROOM + skills::route::SLACK;
            assert!(plan_um(p, stood) >= room, "tick {tick}: {p:?} is squeezed past the third");
        }
    }
    no_world_move(&r, 0);
    c.still_held(&r, 0);
    c.leave_and_walk_out("after a blocked pass");
    assert_eq!(rest(&c.w, &[third])[0], stood, "the third still has not moved");
}

/// The same start, never let through with the switch off, and a blocked crew walk that has nothing to pass, with it on
/// and off: the ladder's steps are today's (printed, to be compared with the base's).
#[test]
fn forgiving_5_other_walks_climb_the_ladder_as_today() {
    let steps = |tag: &str, on: bool, seats: Vec<Seat>| {
        let (c, went, ..) = blocked(tag, on, seats);
        let r = read(&c.w);
        assert_eq!(r.named("souls:pass", 0).len(), 0, "{tag}: nothing let through");
        let said: Vec<String> = ladder(&r, 0).iter().map(|s| (*s).to_owned()).collect();
        println!("LADDER {tag}: {} {} {said:?}", went.got.kind, went.got.reason);
        (said, went.got.reason)
    };
    steps("5ca", false, vec![rail(X, 700)]);
    let off = steps("5cb", false, Vec::new());
    let on = steps("5cc", true, Vec::new());
    assert!(!off.0.is_empty(), "SETUP: it climbs the ladder");
    assert_eq!(on, off, "the same on and off");
}

/// With the setting not given at all, it is off.
#[test]
fn forgiving_7_off_by_default() {
    let mut start = Start::new("7a", false, vec![rail(X, 700)]);
    start.unset = true;
    refused_twice_by(&start, false);
}

/// Edits to the running world (one to its root, one that places a thing, as an import's do) and an undo change nothing
/// when it is off: the crew is refused again.
#[test]
fn forgiving_7_no_edit_import_or_undo_turns_it_on() {
    let mut c = refused_once(&Start::new("7b", false, vec![rail(X, 700)]));
    let mut world = connect_socket(&c.w.dir.parent().unwrap().join("s"));
    world.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let (actor, mut n, mut planned) = c.creator;
    let (_, rules) = served_copy(&c.w);
    let place = thing(1, &rules, "yard:rail", c.g, None, (48_000_000, -29_000_000), Quat::IDENTITY);
    let root = Op::Set {
        node: Ref::Node(c.w.root),
        field: 151,
        to: Value::Uint(1),
    };
    let undo = BTreeMap::from([(
        replica::edit::wire::UNDO,
        Value::Uint(replica::edit::wire::UNDO_ONE),
    )]);
    let mut done = Vec::new();
    for (what, parameters) in [
        ("root", parameters(&[root])),
        ("place", parameters(&[place])),
        ("undo", undo),
    ] {
        loop {
            n += 1;
            let i = Intent {
                actor,
                verb: Name::new(VERB).unwrap(),
                target: None,
                parameters: parameters.clone(),
                sequence: n,
                basis: basis(c.w.root.scope(), planned),
                expiry: i64::MAX,
                resources: Vec::new(),
                fallbacks: Vec::new(),
                replaces: None,
                body: None,
                reflex: false,
            };
            let bytes = encode(&i.to_value()).unwrap();
            world.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes()).unwrap();
            world.write_all(&bytes).unwrap();
            let got = socket_answer(&mut world);
            planned = planned.max(got.version);
            if got.reason != "edit.stale" {
                println!("{what}: {} {} {}", got.kind, got.reason, got.detail);
                done.push((what, got.kind));
                break;
            }
        }
    }
    assert!(done.contains(&("place", 1)), "SETUP: an edit was made: {done:?}");
    assert!(done.contains(&("undo", 1)), "SETUP: it was undone: {done:?}");
    let second = c.go(beyond());
    refused_as_today(&c, &second, "after the edits");
}

/// A copy of the folder `from` at `to`, but its sockets.
fn copy_of(from: &Path, to: &Path) {
    use std::os::unix::fs::FileTypeExt;
    std::fs::create_dir(to).unwrap_or_else(|e| panic!("SETUP: {}: {e}", to.display()));
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let (kind, there) = (e.file_type().unwrap(), to.join(e.file_name()));
        if kind.is_dir() {
            copy_of(&e.path(), &there);
        } else if !kind.is_socket() {
            std::fs::copy(e.path(), &there).unwrap();
        }
    }
}

impl Crew {
    /// The world stopped (its own child) and served again by `start`, its switch `on`: every body where it was, to the
    /// micrometre, every seated part too, and nobody moved by the world. Its Souls' connections are made again.
    fn again(&mut self, start: &Start<'_>, on: bool, what: &str) {
        let bodies = [self.f, self.b];
        let was = self.at_rest();
        let from = read(&self.w).records;
        drop(self.s.take());
        let s = start.serve_as(&self.w, on);
        let said = s.lines.try_iter().filter(|l| l.contains("checkpoint") || l.contains("trial"));
        println!("{what}: {:?}", said.collect::<Vec<_>>());
        self.s = Some(s);
        let socket = self.w.dir.parent().unwrap().join("s");
        for h in &mut self.hands {
            let sequence = h.sequence;
            *h = Hand::new(&socket, &self.w, h.soul);
            h.sequence = sequence;
        }
        assert_eq!(rest(&self.w, &bodies), was, "{what}: nobody has moved");
        let r = read(&self.w);
        no_world_move(&r, from);
        assert_eq!(r.named("souls:pass", from).len(), 0, "{what}: nothing let through");
        for (part, holds, ..) in &self.seated {
            assert_eq!(where_is(&self.w, *part).0, Some(*holds), "{what}: still seated");
        }
    }

    /// With its switch off: the two take the load again, from where it lies east of the part, and are refused twice for
    /// the part going west.
    fn off_going_west(&mut self, what: &str) {
        let old = self.crew;
        for k in 0..2 {
            let got = self.hands[k].act("activity:leave", old, BTreeMap::new());
            println!("{what}: Soul {k} leaves: {} {}", got.kind, got.reason);
            self.hands[k].crew = None;
        }
        let (q, _) = part_box(&self.w, self.load, [51, 102, 2743]);
        let mid = |k: usize| q.iter().map(|p| p[k]).sum::<i64>() / 4;
        let ends = [END, -END].map(|d| v3(mid(0) + d, 0, mid(1)));
        (self.crew, self.f, self.b) = form(&self.w, &mut self.hands, self.load, ends);
        let from = read(&self.w).records;
        for _ in 0..2 {
            let went = self.go(v3(52_400_000, 0, mid(1)));
            assert!(self.held_for(&went, 0), "{what}: refused: {:?}", went.got);
        }
        let r = read(&self.w);
        assert_eq!(r.named("souls:pass", from).len(), 0, "{what}: nothing let through");
        assert_eq!(self.rows_in(&r, 0, (from, r.records)), 0, "{what}: nobody in it");
    }
}

/// A world that was on, its crew let through, is off once it is served without the setting: from its log, from the
/// checkpoint the start before took, and as a copy of its folder. Its rows are as they were and nobody is moved.
#[test]
fn forgiving_7_a_restart_or_a_copy_without_the_setting_is_off() {
    let start = Start::new("7c", true, vec![rail(X, 700)]);
    let mut c = refused_once(&start);
    let went = c.go(beyond());
    assert_eq!(went.got.kind, 1, "SETUP: let through: {:?}", went.got);
    assert_eq!(read(&c.w).named("souls:pass", 0).len(), 1, "SETUP: let through");
    c.again(&start, false, "served again, off");
    c.again(&start, false, "and again, off");
    let there = c.w.dir.parent().unwrap().to_owned();
    c.off_going_west("off");
    drop(c.s.take());
    // A copy, served off.
    let copied = there.with_file_name("567d");
    copy_of(&there, &copied);
    c.w.dir = copied.join("w");
    c.s = Some(start.serve_as(&c.w, false));
    for h in &mut c.hands {
        let sequence = h.sequence;
        *h = Hand::new(&copied.join("s"), &c.w, h.soul);
        h.sequence = sequence;
    }
    c.at_rest();
    let mid = part_box(&c.w, c.load, [51, 102, 2743]);
    println!("the copy's load: {mid:?}");
    c.off_going_west("a copy, off");
}

/// The load's straight way is clear of the part, but not the way the front is routed, round a block: what the load's
/// own check does then. Any set-down after a let-through is a stop.
#[test]
fn forgiving_8_a_load_on_a_way_that_is_not_straight() {
    let mut start = Start::new(
        "8a",
        true,
        // Its north end is in the front's way, at the load's height, and clear of the load's straight way.
        vec![Seat {
            north: false,
            ..seat("yard:rail", [60, 60, 2400], (X, -27_750_000), 1_020)
        }],
    );
    (start.load, start.east) = ((53_400_000, Z), false);
    start.beyond = v3(58_600_000, 0, Z - END);
    let block = r#"{"format": "souls-entry/1", "kind": "yard:block", "owner": "thing",
      "geometry": {"bounds_mm": [200, 800, 3100], "solids_mm": [[0, 0, 100, 1550, 0, 0, 800]]},
      "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;
    start.entries = vec![("yard_block.json", block.to_owned())];
    start.more = &|batch, w, rules| {
        // Between the two carriers' ways: the front's only short way round it bends south, past the rail's end.
        let at = (X + 700_000, -25_350_000);
        let turn = Quat::IDENTITY;
        batch(vec![thing(1, rules, "yard:block", w.ground, None, at, turn)]);
    };
    let mut c = refused_once(&start);
    let went = c.go(start.beyond);
    let r = read(&c.w);
    assert_eq!(r.named("souls:pass", went.span.0).len(), 1, "NOT TESTED: let through: {:?}", went.got);
    let down = set_down(&r, went.span.0);
    println!("not straight: {:?} {:?}, set down {down:?}", went.got, went.at);
    let straight = r.path(&[c.f], went.span).iter().all(|(_, at)| (at[0].z - start.beyond.z).abs() < 100_000);
    if !down.is_empty() {
        c.at_rest();
        c.load_is_down_clear("set down after a let-through");
        c.out_after(went.span.0, "set down after a let-through");
        panic!("STOP: a set-down after a let-through: {down:?}");
    }
    assert!(!straight, "NOT TESTED: its way was straight");
    c.load_is_clear(&r, went.span);
    c.still_held(&r, 0);
    no_world_move(&r, 0);
    c.leave_and_walk_out("after a way that was not straight");
}

/// How a crew is stopped partway.
#[derive(Clone, Copy, PartialEq)]
enum Stop {
    /// The back's agent, or the front's, whose walk goes on alone.
    Quiet,
    LeaderQuiet,
    Leave,
    Restart,
}

/// The crew stopped (`how`) with its front in the part's outline (with the switch off, where it was refused): how the
/// load was set down. Nobody is moved by the world, but by a restart, nor in one jump, and each carrier walks out.
fn stopped_by(tag: &str, on: bool, how: Stop) -> Vec<String> {
    let mut start = Start::new(tag, on, vec![rail(X, 700)]);
    start.envs = vec![("WORLDD_GONE_AFTER_MS", "1000")];
    let mut c = refused_once(&start);
    let grant = |soul: &Id| {
        let scope = replica::encode::to_hex(&soul.scope().0);
        format!("soul-{scope}-{}", soul.counter())
    };
    let mut gateway = connect_socket(&c.w.dir.parent().unwrap().join("s"));
    let tell = |gateway: &mut UnixStream, rows: &[(String, bool)], whole: bool| {
        let bytes = worldd::away::frame(rows, whole);
        gateway.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes()).unwrap();
        gateway.write_all(&bytes).unwrap();
    };
    let quiet = matches!(how, Stop::Quiet | Stop::LeaderQuiet);
    if quiet {
        let all: Vec<_> = c.w.souls.iter().map(|s| (grant(s), true)).collect();
        tell(&mut gateway, &all, true);
    }
    let p = c.onward(beyond());
    let from = read(&c.w).records;
    let (g, crew) = (c.g, c.crew);
    c.hands[0].send("eden:walk", g, p);
    let box_of = c.seated[0].2;
    let t0 = Instant::now();
    if on {
        // Until its front is in the outline: at its edge for one that takes a second to stop, else deeper.
        let near = if quiet { R - 20_000 } else { 120_000 };
        while gap(&box_of, read(&c.w).before(c.f, usize::MAX)) > near {
            assert!(t0.elapsed() < Duration::from_secs(20), "SETUP: the front never came to it");
            std::thread::sleep(Duration::from_millis(20));
        }
    } else {
        let got = socket_end(&mut c.hands[0].s);
        assert_eq!(got.reason, "souls:crew-held-up", "SETUP: off: refused");
        c.at_rest();
    }
    let stopped = read(&c.w).records;
    let was = read(&c.w).before(c.f, stopped);
    match how {
        Stop::Quiet => tell(&mut gateway, &[(grant(&c.w.souls[1]), false)], false),
        Stop::LeaderQuiet => tell(&mut gateway, &[(grant(&c.w.souls[0]), false)], false),
        Stop::Leave => {
            let got = c.hands[1].act("activity:leave", crew, BTreeMap::new());
            assert_eq!(got.kind, 1, "SETUP: the back leaves: {got:?}");
        }
        Stop::Restart => {
            drop(c.s.take());
            c.s = Some(start.serve(&c.w));
            let socket = c.w.dir.parent().unwrap().join("s");
            for h in &mut c.hands {
                let sequence = h.sequence;
                *h = Hand::new(&socket, &c.w, h.soul);
                h.sequence = sequence;
            }
        }
    }
    // Until the load is down.
    while where_is(&c.w, c.load).0 != Some(g) {
        assert!(t0.elapsed() < Duration::from_secs(60), "SETUP: the load is never down");
        std::thread::sleep(Duration::from_millis(100));
    }
    if how != Stop::Restart && on {
        println!("{tag}: its walk: {:?}", socket_end(&mut c.hands[0].s));
    }
    let at = c.at_rest();
    let r = read(&c.w);
    let inside = at.iter().any(|p| gap(&box_of, *p) < R);
    println!("{tag}: front was at {was:?}; at rest {at:?}, in the outline: {inside}");
    assert_eq!(r.named("souls:pass", from).len(), usize::from(on), "{tag}: let through");
    if on && how != Stop::Restart {
        // Every carrier at its pace until the walk ended, whatever became of the crew.
        let at = |name: &str| {
            let said = r.named(name, from);
            assert_eq!(said.len(), 1, "{tag}: one {name}");
            (said[0].0, said[0].1)
        };
        let (pass, passed) = (at("souls:pass"), at("souls:passed"));
        let why = r.named("souls:passed", from)[0].4.get(&5).cloned();
        println!("{tag}: slow: {:?} to its end, {why:?}", c.slow(&r, [pass, passed]));
    }
    let stays = on && how != Stop::LeaderQuiet;
    assert_eq!(inside, stays, "NOT TESTED: whether one stopped in the outline");
    let moved: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.0 >= from && MOVES.contains(&e.2.as_str()))
        .map(|e| (e.2.as_str(), show(e.3), e.4.get(&2).cloned()))
        .collect();
    println!("{tag}: moves by the world: {moved:?}");
    let only_restarts = moved.iter().all(|m| m.0 == "souls:restarted");
    assert!(moved.is_empty() || (how == Stop::Restart && only_restarts), "STOP: {moved:?}");
    // In no one step does a row jump: a walk goes 70 mm a tick.
    for body in [c.f, c.b] {
        let mut last = r.before(body, from);
        for (n, tick, _, p) in r.rows.iter().filter(|w| w.0 >= from && w.2 == body) {
            let far = plan_um(last, *p);
            assert!(far <= 75_000, "STOP: record {n} tick {tick}: {} went {far} µm", show(body));
            last = *p;
        }
    }
    c.out_after(stopped, tag)
}

/// [`stopped_by`] with the switch on and off: the load is set down the same way.
fn stopped(tag: &str, how: Stop) {
    let on = stopped_by(&format!("{tag}n"), true, how);
    let off = stopped_by(&format!("{tag}f"), false, how);
    println!("{tag}: set down on {on:?}, off {off:?}");
    assert!(!on.is_empty() || how == Stop::Restart, "NO RESULT: no word of the set-down");
    assert_eq!(on, off, "STOP: a set-down of another kind");
}

#[test]
fn forgiving_9_its_agent_goes_quiet_partway() {
    stopped("9q", Stop::Quiet);
}

/// The front's agent goes quiet: its crew is over, and its walk goes on alone to its goal, at the pace to its end.
#[test]
fn forgiving_9_its_leaders_agent_goes_quiet_partway() {
    stopped("9f", Stop::LeaderQuiet);
}

#[test]
fn forgiving_9_one_leaves_partway() {
    stopped("9l", Stop::Leave);
}

#[test]
fn forgiving_9_the_world_restarts_partway() {
    stopped("9r", Stop::Restart);
}

/// The same inputs twice give the same rows, from the same start: the refused walk, then the one let through.
#[test]
fn forgiving_a_the_same_inputs_twice_give_the_same_rows() {
    let run = |tag: &str| {
        let mut c = Start::new(tag, true, vec![rail(X, 700)]).crew();
        let from = c.at_rest();
        let first = c.go(beyond());
        let second = c.go(beyond());
        let r = read(&c.w);
        assert_eq!(r.named("souls:pass", 0).len(), 1, "SETUP: let through");
        let paths = [first, second].map(|w| c.keep_path(&r, w.span, &format!("{}", w.span.0)));
        (from, paths)
    };
    let (one, two) = (run("aa"), run("ab"));
    assert_eq!(one.0, two.0, "NO RESULT: two different starts");
    assert_eq!(one.1, two.1, "every row");
}

/// A deck bay as low as its frames' lower seats, its parts joined as the real one's are: two frames, two beams 0.5 m up
/// between them, three 2x4s on the beams, and a sheet on those, its floor 0.71 m up. A frame stands when it is braced at
/// two heights: two more beams, 1.8 m up, above a body.
const LOW_DECK: &str = r#"{"format": "souls-entry/1", "kind": "yard:low_deck", "owner": "thing",
  "slots": {
    "upright_a": {"admits": "thing", "kinds": ["mars:rack_upright_12ft"], "most": 1, "at_mm": [0, 0, -1448]},
    "upright_b": {"admits": "thing", "kinds": ["mars:rack_upright_12ft"], "most": 1, "at_mm": [0, 0, 1448]},
    "beam_l": {"admits": "thing", "kinds": ["mars:deck_beam"], "most": 1, "at_mm": [-572, 500, 0],
      "joins": [{"to": "upright_a", "own": "end_l", "its": "seat_front_l_0"},
                {"to": "upright_b", "own": "end_r", "its": "seat_back_l_0"}]},
    "beam_r": {"admits": "thing", "kinds": ["mars:deck_beam"], "most": 1, "at_mm": [572, 500, 0],
      "joins": [{"to": "upright_a", "own": "end_l", "its": "seat_front_r_0"},
                {"to": "upright_b", "own": "end_r", "its": "seat_back_r_0"}]},
    "j1": {"admits": "thing", "kinds": ["mars:two_by_four"], "most": 1, "at_mm": [0, 602, -1172],
      "joins": [{"to": "beam_l"}, {"to": "beam_r"}]},
    "j2": {"admits": "thing", "kinds": ["mars:two_by_four"], "most": 1, "at_mm": [0, 602, -572],
      "joins": [{"to": "beam_l"}, {"to": "beam_r"}]},
    "j3": {"admits": "thing", "kinds": ["mars:two_by_four"], "most": 1, "at_mm": [0, 602, -2],
      "joins": [{"to": "beam_l"}, {"to": "beam_r"}]},
    "s1": {"admits": "thing", "kinds": ["mars:plywood_sheet"], "most": 1, "at_mm": [0, 691, -612],
      "joins": [{"to": "j1"}, {"to": "j2"}, {"to": "j3"}]},
    "brace_l": {"admits": "thing", "kinds": ["mars:deck_beam"], "most": 1, "at_mm": [-572, 1800, 0],
      "joins": [{"to": "upright_a", "own": "end_l", "its": "seat_front_l_1"},
                {"to": "upright_b", "own": "end_r", "its": "seat_back_l_1"}]},
    "brace_r": {"admits": "thing", "kinds": ["mars:deck_beam"], "most": 1, "at_mm": [572, 1800, 0],
      "joins": [{"to": "upright_a", "own": "end_l", "its": "seat_front_r_1"},
                {"to": "upright_b", "own": "end_r", "its": "seat_back_r_1"}]}},
  "geometry": {"bounds_mm": [4328, 3658, 2972]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// Steps up to a floor 0.71 m up, with a landing at their top.
const STEPS: &str = r#"{"format": "souls-entry/1", "kind": "yard:steps", "owner": "thing",
  "geometry": {"bounds_mm": [1600, 700, 900],
    "solids_mm": [[0, -431, 800, 19, 0, 0, 680], [0, 431, 800, 19, 0, 0, 680]],
    "stairs": [{"from_mm": [-800, 0], "to_mm": [800, 0], "bottom_mm": 0, "top_mm": 710, "width_mm": 900}],
    "floors": [{"top_mm": 710, "size_mm": [500, 900], "at_mm": [1050, 0]}]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// Every entry that changes something from record `from` on and names one of `nodes`: on it, or in what it changes.
fn touched(w: &Seeded, from: usize, nodes: &[Id]) -> Vec<String> {
    let log = std::fs::read(w.dir.join("log")).unwrap();
    let found = sim::log::recover(&log).unwrap();
    assert!(found.torn.is_none(), "NO RESULT: a torn end");
    let named: Vec<String> = nodes.iter().map(|n| format!("{n:?}")).collect();
    let mut out = Vec::new();
    for (n, r) in found.records.iter().enumerate().skip(from) {
        if sim::recorder::is_input(r) {
            continue;
        }
        for e in replica::effects::Part::read(r).unwrap().effects {
            let body = format!("{:?}", e.body);
            if nodes.contains(&e.envelope.node) || named.iter().any(|t| body.contains(t)) {
                out.push(format!("record {n}: on {}: {body}", show(e.envelope.node)));
            }
        }
    }
    out
}

/// Where `body`'s last row has it, and on what node.
fn on(w: &Seeded, body: Id) -> (Id, Vec3) {
    let log = std::fs::read(w.dir.join("log")).unwrap();
    let mut at = None;
    for r in sim::log::recover(&log).unwrap().records {
        if sim::recorder::is_input(&r) {
            continue;
        }
        let p = replica::effects::Part::read(&r).unwrap();
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == body {
                    at = Some((pose.frame.node, pose.position));
                }
            }
        }
    }
    at.expect("NO RESULT: a row")
}

/// One run of the floor's start: a third Soul stands on the sheet while the crew goes at the beam that holds up what
/// holds it up, twice. What the second walk changed of the structure, and where the third was before and after it.
fn over_a_floor(tag: &str, switch: bool) -> (Vec<String>, [(Id, Vec3); 2], usize) {
    const AT: (i64, i64) = (X, -25_600_000);
    let mut start = Start::new(tag, switch, Vec::new());
    start.souls = 3;
    start.entries = vec![
        ("yard_low_deck.json", LOW_DECK.to_owned()),
        ("yard_steps.json", STEPS.to_owned()),
    ];
    start.more = &|batch, w, rules| {
        let straight = Quat::IDENTITY;
        let deck = batch(vec![thing(1, rules, "yard:low_deck", w.ground, None, AT, straight)])[&1];
        let parts = [
            "mars:rack_upright_12ft",
            "mars:rack_upright_12ft",
            "mars:deck_beam",
            "mars:deck_beam",
            "mars:two_by_four",
            "mars:two_by_four",
            "mars:two_by_four",
            "mars:plywood_sheet",
            "mars:deck_beam",
            "mars:deck_beam",
        ];
        let ops = (1u64..).zip(parts);
        let ops = ops.map(|(n, kind)| thing(n, rules, kind, deck, Some(n), (0, 0), straight));
        batch(ops.collect());
        let round = Quat::from_yaw_mdeg(180_000).unwrap();
        let at = (AT.0 + 1_714_000, AT.1 - 612_000);
        batch(vec![thing(1, rules, "yard:steps", w.ground, None, at, round)]);
    };
    let mut c = start.crew();
    // The structure: the deck, all that is under it, and the floor under its sheet.
    let (structure, beam, floor) = {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        let kids = |h| t.children(h).unwrap().to_vec();
        let deck = kids(t.handle(c.g).unwrap())
            .into_iter()
            .find(|h| t.node(*h).unwrap().kind().as_str().starts_with("yard:low_deck@"))
            .expect("SETUP: the deck");
        let (mut all, mut stack) = (Vec::new(), vec![deck]);
        while let Some(h) = stack.pop() {
            let id = t.node(h).unwrap().id();
            all.push(id);
            all.extend(t.links_at(id).iter().map(|e| e.link));
            stack.extend(kids(h));
        }
        let in_slot = |n: u64| {
            let of = kids(deck).into_iter();
            let mut of = of.filter(|h| t.node(*h).unwrap().slot() == Some(n));
            of.next().unwrap_or_else(|| panic!("SETUP: slot {n}"))
        };
        let floor = kids(in_slot(8))
            .into_iter()
            .find(|h| t.node(*h).unwrap().fields().contains_key(&sim::ground::scene::F_SURFACES))
            .expect("SETUP: the sheet's floor");
        let id = |h| t.node(h).unwrap().id();
        (all, (id(in_slot(3)), id(deck)), id(floor))
    };
    let (q, h) = part_box(&c.w, beam.0, [51, 102, 2743]);
    println!("[{tag}] the beam {} in {}: {q:?} {h:?}", show(beam.0), show(beam.1));
    c.seated.push((beam.0, beam.1, q, h));
    // The third Soul up the steps and onto the sheet.
    let third = {
        let (g, hand) = (c.g, &mut c.hands[2]);
        hand.walk_to(g, v3(AT.0 + 3_300_000, 0, AT.1 - 612_000));
        let got = socket_end(&mut hand.s);
        assert_eq!(got.kind, 1, "NOT TESTED: to the steps' foot: {got:?}");
        let p = BTreeMap::from([(1, Value::Array(vec![int(0), int(19_000), int(0)]))]);
        hand.send("eden:walk", floor, p);
        let got = socket_end(&mut hand.s);
        assert_eq!(got.kind, 1, "NOT TESTED: up onto the sheet: {got:?}");
        body_of(&c.w, c.w.souls[2])
    };
    rest(&c.w, &[third]);
    let before = on(&c.w, third);
    assert_eq!(before.0, floor, "NOT TESTED: the third is on {}", show(before.0));
    let first = c.go(beyond());
    assert!(c.held_for(&first, 0), "SETUP: held up for the beam: {:?}", first.got);
    let second = c.go(beyond());
    let r = read(&c.w);
    let passes = r.named("souls:pass", second.span.0).len();
    println!("[{tag}] {passes} let through: {:?}, rows in the beam {}", second.got, c.rows_in(&r, 0, second.span));
    if switch {
        let ticks = c.one_pass(&r, 0, second.span, "souls:crew-held-up");
        println!("[{tag}] slow: {:?}", c.slow(&r, ticks));
        assert!(c.rows_in(&r, 0, second.span) > 0, "through the beam's outline");
    }
    let moved = r.rows.iter().filter(|w| w.0 >= second.span.0 && w.2 == third).count();
    assert_eq!(moved, 0, "the third has not moved, in any row");
    no_world_move(&r, 0);
    c.still_held(&r, 0);
    rest(&c.w, &[third]);
    (touched(&c.w, second.span.0, &structure), [before, on(&c.w, third)], passes)
}

/// A Soul stands on a floor while a crew passes the beam that holds up what holds it up: the Soul, the floor and every
/// support, joint and holder of the structure are as with the switch off, with nothing moved. (A pass that changes one
/// row of it fails this.)
#[test]
fn forgiving_6_a_floor_held_up_by_the_part_passed_stays_as_it_is() {
    let (on, off) = (over_a_floor("6n", true), over_a_floor("6f", false));
    println!("changed, on: {:?}; off: {:?}", on.0, off.0);
    assert_eq!((on.2, off.2), (1, 0), "NOT TESTED: let through only with the switch on");
    assert_eq!(on.0, [""; 0], "nothing of the structure is changed");
    assert_eq!(off.0, [""; 0], "nor with the switch off");
    assert_eq!(on.1[0], on.1[1], "the Soul is where it was");
    assert_eq!(on.1[0].1, off.1[0].1, "NO RESULT: two different starts");
    assert_eq!(off.1[0], off.1[1], "the Soul is where it was, with the switch off");
}

/// #5658 (4B): a crew's leader about to walk into a seated part, with a second seated part 300 mm beside it, sent the
/// same way three more times: each time it is not let through, the world's record says the first condition that did
/// not hold (`souls:pass-not`, one fixed word). The test prints every answer and record; it asserts only that the
/// record is there, each time with a word, and that nothing changed for the crew: still held, no move by the world.
#[test]
fn forgiving_9_a_crew_not_let_through_says_which_condition_did_not_hold() {
    let mut c = refused_once(&Start::new(
        "9a",
        true,
        vec![rail(X, 700), rail(X + 300_000, 700)],
    ));
    for n in 0..3 {
        let again = c.go(beyond());
        println!("again {n}: {:?}", again.got);
    }
    let r = read(&c.w);
    let said: Vec<String> = r
        .named("souls:pass-not", 0)
        .iter()
        .map(|e| match e.4.get(&2) {
            Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
            other => panic!("NO RESULT: a pass-not with no word: {other:?}"),
        })
        .collect();
    println!("pass-not words, in order: {said:?}");
    println!("passes: {}", r.named("souls:pass", 0).len());
    assert!(!said.is_empty(), "a crew not let through says why");
    assert!(said.iter().all(|w| !w.is_empty() && w != "none"), "{said:?}");
    c.still_held(&r, 0);
    c.no_world_move();
}
