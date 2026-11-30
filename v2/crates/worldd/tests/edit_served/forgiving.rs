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
/// How far a load's end carrier stands from its middle: a rack beam's end grip and the reach beyond it, µm.
pub const END: i64 = 1_097_000 + 350_000;
/// The most a carrier of a walk let through goes in a tick (300 mm/s for 50 ms), µm.
pub const STEP: i64 = 15_000;
pub const R: i64 = HUMAN_RADIUS * 1000;

/// A 2.4 m rail 60 mm square, lower than a step where it lies, as `carry_round`'s: not a rack's.
const RAIL: &str = r#"{"format": "souls-entry/1", "kind": "yard:rail", "owner": "thing",
  "state": {"hold_crew": {"n": 28, "type": "int", "unit": "count", "default": 2, "audience": {"rule": "everyone"}}},
  "points": {"grip_l": {"role": "grip", "at_mm": [0, 30, -1000]}, "grip_r": {"role": "grip", "at_mm": [0, 30, 1000]}},
  "geometry": {"bounds_mm": [60, 60, 2400]},
  "motion": {"how": "two_hands"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// A holder that seats one part of kind `part`, `up` mm above the ground along z, between two legs 3 m apart.
fn holder(n: usize, part: &str, up: i64) -> String {
    format!(
        r#"{{"format": "souls-entry/1", "kind": "yard:holder{n}", "owner": "thing",
  "slots": {{"part": {{"admits": "thing", "kinds": ["{part}"], "most": 1, "at_mm": [0, {up}, 0]}}}},
  "geometry": {{"under": "open", "bounds_mm": [120, 1300, 3120],
               "solids_mm": [[0, -1500, 60, 60, 0, 0, 1300], [0, 1500, 60, 60, 0, 0, 1300]]}},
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
    /// How it is turned in its slot.
    pub turn: Quat,
}

pub fn rail(x: i64, up: i64) -> Seat {
    Seat {
        kind: "yard:rail",
        bounds: [60, 60, 2400],
        at: (x, Z),
        up,
        turn: Quat::IDENTITY,
    }
}

pub fn beam(x: i64, up: i64) -> Seat {
    Seat {
        kind: "mars:rack_beam",
        bounds: [51, 102, 2743],
        at: (x, Z),
        up,
        turn: Quat::IDENTITY,
    }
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
            let entry = holder(n, s.kind, s.up);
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
            let holds = batch(vec![thing(1, &rules, &kind, g, None, seat.at, Quat::IDENTITY)])[&1];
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
        hands[0].walk_to(g, front);
        hands[1].walk_to(g, back);
        let (p, q) = (socket_end(&mut hands[0].s), socket_end(&mut hands[1].s));
        assert_eq!((p.kind, q.kind), (1, 1), "SETUP: to its ends: {p:?} {q:?}");
        let (f, b) = (body_of(&w, w.souls[0]), body_of(&w, w.souls[1]));
        let got = hands[0].act(
            "activity:offer",
            g,
            BTreeMap::from([
                (1, pinned_activity(&w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![b.to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "SETUP: offered: {got:?}");
        let crew = created_by(&w, &got.entries, "mars:carry_activity@");
        let got = hands[1].act("activity:accept", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "SETUP: accepted: {got:?}");
        let got = hands[0].act("part:take", crew, BTreeMap::from([(1, load.to_value())]));
        assert_eq!(got.kind, 1, "SETUP: taken: {got:?}");
        assert_eq!(
            where_is(&w, load).0,
            Some(crew),
            "SETUP: the load is in its crew"
        );
        let c = Crew {
            g,
            crew,
            load,
            f,
            b,
            seated,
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
        envs.push((SWITCH, if on { "1" } else { "0" }));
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
    let mut c = Start::new(tag, on, vec![seat]).crew();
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
    let first = c.go(beyond());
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

/// What the world itself does to a crew that could be let through, and a Soul beside it, lets nobody through: a third
/// Soul walks at the front where it stands, held by it. Prints which of the world's own moves came up: one that did
/// not is not tested by this.
#[test]
fn forgiving_2_the_worlds_own_moves_are_never_let_through() {
    let mut start = Start::new("2f", true, vec![rail(X, 700)]);
    start.souls = 3;
    let mut c = refused_once(&start);
    let third = body_of(&c.w, c.w.souls[2]);
    let [f, _] = c.at_rest();
    let (from, g) = (read(&c.w).records, c.g);
    for to in [
        v3(f.x, 0, f.z - 1_500_000),
        v3(f.x, 0, f.z + 1_500_000),
        v3(f.x, 0, f.z),
        v3(f.x, 0, f.z - 1_500_000),
    ] {
        c.hands[2].walk_to(g, to);
        println!("the third to {to:?}: {:?}", socket_end(&mut c.hands[2].s));
    }
    rest(&c.w, &[c.f, c.b, third]);
    let r = read(&c.w);
    let said: Vec<String> = said_of_all(&c.w, &entries_now(&c.w))
        .iter()
        .map(super::step_out::Said::text)
        .collect();
    println!("COVERED by the world's own words since the start: {said:?}");
    assert_eq!(r.named("souls:pass", 0).len(), 0, "nothing let through");
    assert_eq!(c.rows_in(&r, 0, (from, r.records)), 0, "no carrier in it");
    c.still_held(&r, 0);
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
    let plank = Seat {
        kind: "yard:plank",
        bounds: [200, 60, 2400],
        at: (X, Z),
        up: 700,
        turn: Quat::IDENTITY,
    };
    let mut start = Start::new("3b", true, vec![plank]);
    let floor = r#", "floors": [{"top_mm": 60, "size_mm": [200, 2400]}]"#;
    start.entries = vec![("yard_plank.json", part_entry("yard:plank", plank.bounds, floor))];
    let mut c = refused_once(&start);
    let went = c.go(beyond());
    refused_as_today(&c, &went, "a part with its own floor");
}

/// (c): a part the load's straight way would meet is refused as today.
#[test]
fn forgiving_3_c_a_part_the_load_would_meet_is_refused() {
    let mut c = refused_once(&Start::new("3c", true, vec![rail(X, 1_020)]));
    let went = c.go(beyond());
    refused_as_today(&c, &went, "the load would meet it");
}

/// A part of kind `kind` and `bounds`, whose geometry says `more`, turned `turn` in its slot, is refused as today.
fn height_refused(tag: &str, kind: &'static str, bounds: [i64; 3], more: &str, turn: Quat) {
    let seat = Seat {
        kind,
        bounds,
        at: (X, Z),
        up: 600,
        turn,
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
            kind,
            bounds,
            at: (X, Z),
            up: 700,
            turn,
        };
        refused_twice(tag, true, seat);
    }
}
