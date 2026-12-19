//! End goal E302 (#5432): six Souls, each on its own connection, driven by this one script, build the two-bay row
//! (`content/kinds/construction/deck_row_2.json`, E301) by intents in a served world: three 12 ft frames raised into
//! their places and held, the middle one first; bay 1's four beams while frames 1 and 2 are held, then bay 2's while
//! frame 3 is held, so the middle frame is braced from both sides; ten 2x4s fed over the near beam; four sheets; the
//! stair. A creator conjures the parts (as God Mode does): the loose beams, 2x4s and the flight are in the world's
//! facts, each frame is placed lying at its place, and the sheets lying under theirs before they go in.
//!
//! Read from the log afterwards: the middle frame's holders stand beyond its ends, outside both bays, from its raise
//! until they let go, and never where a beam goes; `F_BRACED` names each frame in the part that braces it, and each
//! crew lets go after that; the log replays to the same bytes twice. A Soul walks up the stair, across bay 1's deck and
//! onto bay 2's (by the middle frame's ladder: no floor joins the two bays' sheets over it).
use super::*;
use replica::world_model::show;
use sim::activity::carry::grips::{GRIPS, HELD, HOLD_HANDS, Holds};
use sim::activity::carry::raise::{SIDE, Spec};
use std::collections::BTreeSet;

/// From a beam's middle to each of its two carriers along it, mm (E209, as `BEAM_END`): inside its end grips, so at
/// the mouth they stand inside the frames' planes, clear of a frame's holders.
const BEAM_END: i64 = 760;
/// How far outside a beam place's line its crew stands to put it in, mm (as `BEAM_MOUTH`).
const MOUTH: i64 = 450;
/// The beam places' lines either side of the row's middle, x mm (`deck_row_2.json`).
const BEAM_LINE: i64 = 572;
/// Where the loose beams lie, x mm from the row's middle (the low ones, then the high ones), outside the row.
const LOW_PILE: i64 = 2_400;
const HIGH_PILE: i64 = 3_000;
/// Where the loose 2x4s lie, east of the row (x mm), each level with its place; a 2x4's carriers stand 1.082 m from
/// its middle, in line with it.
const JOIST_PILE: i64 = 4_700;
const JOIST_PLACE: i64 = 1_082;
/// Where the flight stands before it is set: 0.8 m west of its place, 2.4 m south of it (clear of the beam piles).
const FLIGHT_OFF: i64 = 800;
const FLIGHT_SOUTH: i64 = 2_400;
/// From the flight's middle to each of its carriers, mm: beyond its 2.5 m length by more than a body's radius. Its
/// stringers are on the walk map from the start (#7101), and a body overlapping where it lay is held there.
const FLIGHT_END: i64 = 1_600;
/// A frame's foot is conjured this far off its place, along the way it lies, mm: the raise slides it in.
const FOOT_OFF: i64 = 60;

/// The row's plan: each place's name, number, the kind it admits and the places its `joins` name, in number order.
struct Plan {
    places: Vec<(String, u64, String, Vec<String>)>,
    /// Each place's point in the row, mm.
    at: BTreeMap<String, [i64; 3]>,
}

impl Plan {
    fn read() -> Plan {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
        let text = std::fs::read_to_string(root.join("deck_row_2.json")).unwrap();
        let kind = replica::kinds::entry::entry_to_kind(&text).unwrap();
        let mut kinds = replica::kinds::Kinds::default();
        kinds.load(&[("deck_row_2", kind.as_str())]);
        let def = kinds
            .admits()
            .into_keys()
            .find_map(|k| {
                kinds
                    .get(&k)
                    .filter(|d| d.name.as_str().starts_with("mars:deck_row_2@"))
            })
            .expect("the row's kind");
        let entry = json::parse(&text).unwrap();
        let slots = entry.get("slots").unwrap();
        let mut places = Vec::new();
        let mut at = BTreeMap::new();
        for (n, s) in &def.slots {
            let name = s.name.as_ref().unwrap().as_str().to_owned();
            let e = slots.get(&name).unwrap();
            let kind = e.get("kinds").unwrap().arr().unwrap()[0]
                .str()
                .unwrap()
                .to_owned();
            let joins = e
                .get("joins")
                .and_then(json::Value::arr)
                .unwrap_or(&[])
                .iter()
                .map(|j| j.get("to").unwrap().str().unwrap().to_owned())
                .collect();
            at.insert(name.clone(), s.at_mm.unwrap_or([0, 0, 0]));
            places.push((name, *n, kind, joins));
        }
        places.sort_by_key(|p| p.1);
        Plan { places, at }
    }

    fn number(&self, place: &str) -> u64 {
        self.places.iter().find(|p| p.0 == place).unwrap().1
    }

    fn name(&self, n: u64) -> &str {
        &self.places.iter().find(|p| p.1 == n).unwrap().0
    }

    fn x(&self, place: &str) -> i64 {
        self.at[place][0]
    }

    fn z(&self, place: &str) -> i64 {
        self.at[place][2]
    }

    /// Every pair of places the plan lists a join between, each pair once, by number (lower first).
    fn pairs(&self) -> BTreeSet<(u64, u64)> {
        self.places
            .iter()
            .flat_map(|(_, n, _, joins)| {
                joins.iter().map(|j| {
                    let m = self.number(j);
                    (*n.min(&m), *n.max(&m))
                })
            })
            .collect()
    }
}

/// The beams' places in build order (bay 1's, then bay 2's): low ones first, left then right.
fn beams(bay: u64) -> [String; 4] {
    ["low_l", "low_r", "high_l", "high_r"].map(|s| format!("beam_{bay}_{s}"))
}

/// N2's test world with the two-bay row at the build site (its places empty) and its loose parts: the eight beams
/// lying along z outside the row (the low ones 2.4 m out, the high ones 3 m), each level with its bay; the ten 2x4s
/// lying along x 4.7 m east of the row, each level with its place; the flight standing south-west of its place. The
/// construction kinds are the entries. Returns the facts.
fn row_world(d: &Path, plan: &Plan) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    for f in std::fs::read_dir(root.join("construction")).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_some_and(|x| x == "json") {
            std::fs::copy(&p, entries.join(p.file_name().unwrap())).unwrap();
        }
    }
    std::fs::copy(
        root.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    let ints = |v: &[i64]| json::Value::Arr(v.iter().map(|&x| num(x)).collect());
    let refs = [
        ("testworld-deck-row-2@1", "mars:deck_row_2"),
        ("testworld-frame-12ft@1", "mars:rack_upright_12ft"),
        ("testworld-deck-beam@1", "mars:deck_beam"),
        ("testworld-two-by-four@1", "mars:two_by_four"),
        ("testworld-plywood-sheet@1", "mars:plywood_sheet"),
        ("testworld-stair-flight@1", "mars:stair_flight"),
    ];
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let mut things: Vec<(String, usize, [i64; 4])> = vec![("row".into(), 0, [x, 0, z, 0])];
    for bay in [1, 2] {
        for b in beams(bay) {
            let side = plan.x(&b).signum();
            let out = if b.contains("low") {
                LOW_PILE
            } else {
                HIGH_PILE
            };
            things.push((b.clone(), 2, [x + side * out, 0, z + plan.z(&b), 0]));
        }
    }
    for (name, _, kind, _) in &plan.places {
        if kind == "mars:two_by_four" {
            things.push((name.clone(), 3, [x + JOIST_PILE, 0, z + plan.z(name), 0]));
        }
    }
    things.push((
        "stair".into(),
        5,
        [
            x + plan.x("stair") - FLIGHT_OFF,
            0,
            z + plan.z("stair") - FLIGHT_SOUTH,
            0,
        ],
    ));
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => {
                for (r, name) in refs {
                    a.push(json::Value::Obj(vec![
                        ("ref".into(), json::Value::s(r)),
                        (
                            "hash".into(),
                            json::Value::s(&replica::encode::to_hex(&replica::ids::sha256(
                                format!("souls/testworld/{r}").as_bytes(),
                            ))),
                        ),
                        ("name".into(), json::Value::s(name)),
                        ("form".into(), json::Value::s("point")),
                    ]));
                }
            }
            ("things", json::Value::Arr(a)) => {
                for (id, r, pose) in &things {
                    let mut t = vec![
                        ("id".into(), json::Value::s(id)),
                        ("def".into(), json::Value::s(refs[*r].0)),
                        ("ref".into(), json::Value::s(refs[*r].0)),
                        ("parent".into(), json::Value::Null),
                        ("pose".into(), ints(pose)),
                        ("scale_ppm".into(), num(1_000_000)),
                        ("name".into(), json::Value::s(id)),
                    ];
                    if *r == 0 {
                        let rows = plan
                            .places
                            .iter()
                            .map(|(name, n, ..)| {
                                json::Value::Obj(vec![
                                    ("n".into(), num(*n as i64)),
                                    ("at".into(), ints(&plan.at[name])),
                                    ("yaw".into(), num(0)),
                                    ("capacity".into(), num(1)),
                                ])
                            })
                            .collect();
                        t.push(("slots".into(), json::Value::Arr(rows)));
                    }
                    a.push(json::Value::Obj(t));
                }
            }
            _ => {}
        }
    }
    f.to_json()
}

/// Every part the served world has logged, in order, those with no effects too (they carry body rows).
fn parts(w: &Seeded) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(&r).unwrap())
        .collect()
}

/// The index in [`parts`] of the part holding log entry `entry`.
fn part_of_entry(all: &[replica::effects::Part], entry: u64) -> usize {
    all.iter()
        .position(|p| p.effects.iter().any(|e| e.envelope.sequence == entry))
        .unwrap_or_else(|| panic!("no part holds entry {entry}"))
}

/// The served world, its six Souls each on its own connection, its creator's connection and the row.
pub(super) struct Row {
    w: Seeded,
    s: Served,
    hands: Vec<Hand>,
    plan: Plan,
    row: Id,
    nodes: BTreeMap<String, Id>,
    kinds: BTreeMap<String, Name>,
    maker: UnixStream,
    /// The creator's id, for the test clock's count of its batches.
    maker_id: Id,
    actor: Actor,
    edits: u64,
    planned: u64,
    spec: Spec,
    /// For each Soul's act that ended a crew's hold or brought a part, its log entries: (what, entries).
    acts: Vec<(String, Vec<u64>)>,
}

impl Row {
    fn serve(tag: &str, souls: u64) -> Row {
        Row::serve_with(tag, souls, |_| {})
    }

    /// [`Row::serve`], with `more` writing the test's own entries into the world's entries folder before it is seeded.
    fn serve_with(tag: &str, souls: u64, more: impl FnOnce(&Path)) -> Row {
        let d = scratch(tag);
        let plan = Plan::read();
        let facts = row_world(&d, &plan);
        more(&d.join("entries"));
        let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
        let w = seed_entries(
            &d,
            &facts,
            souls,
            ((x - 6_000) / 1000, (z - 6_000) / 1000),
            Some(&d.join("entries")),
        );
        let (maker_id, actor) = creator(0xe3);
        static_creator(&w, maker_id);
        let socket = d.join("s");
        // #7142: on the test clock, so each act lands on a named tick and a run repeats under any load.
        let s = serve_clocked(&w, &socket);
        s.line("listening ", 120);
        let texts: Vec<(String, String)> = std::fs::read_dir(d.join("entries"))
            .unwrap()
            .map(|f| f.unwrap().path())
            .map(|p| {
                let name = p.file_stem().unwrap().to_string_lossy().into_owned();
                (name, std::fs::read_to_string(&p).unwrap())
            })
            .collect();
        let nodes: BTreeMap<String, Id> = import_eden::load_with(&facts, &texts)
            .unwrap()
            .nodes
            .into_iter()
            .collect();
        let (_, rules) = served_copy(&w);
        let kinds = rules
            .kinds
            .keys()
            .filter(|k| k.starts_with("mars:"))
            .map(|k| {
                let plain = replica::world_model::plain(k).to_owned();
                (plain, Name::new(k).unwrap())
            })
            .collect();
        let maker = connect_socket(&socket);
        maker
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let hands = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
        let spec = Spec::of(
            &json::parse(
                &std::fs::read_to_string(d.join("entries/rack_upright_12ft.json")).unwrap(),
            )
            .unwrap(),
        )
        .unwrap();
        Row {
            row: nodes["row"],
            w,
            s,
            hands,
            plan,
            nodes,
            kinds,
            maker,
            maker_id,
            actor,
            edits: 0,
            planned: 0,
            spec,
            acts: Vec::new(),
        }
    }

    /// The row's point `(dx, dz)` mm from its middle, on the ground, µm.
    fn at(dx: i64, dz: i64) -> Vec3 {
        v3(
            (testworld::SITE_X + dx) * 1000,
            0,
            (testworld::YARD_Z + dz) * 1000,
        )
    }

    fn says(&self) {
        for l in self.s.lines.try_iter().filter(|l| l.starts_with("worldd:")) {
            println!("  {l}");
        }
    }

    fn ok(&self, got: &Got, what: &str) {
        println!("{what}: {} {}", got.kind, got.reason);
        if got.kind != 1 {
            self.says();
            panic!("{what}: {got:?}");
        }
    }

    /// A creator's batch, asked again while the world answers `edit.stale`; accepted.
    fn conjure(&mut self, ops: Vec<Op>, what: &str) -> Got {
        for _ in 0..20 {
            self.edits += 1;
            let bytes =
                edit_batch_intent(&self.w, self.actor, self.edits, self.planned, ops.clone());
            self.maker
                .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            self.maker.write_all(&bytes).unwrap();
            clock_sent(
                &self.maker,
                clock_of(&self.w.dir).as_ref(),
                self.maker_id,
                self.edits,
            );
            let got = socket_answer(&mut self.maker);
            self.planned = self.planned.max(got.version);
            if got.reason != "edit.stale" {
                self.ok(&got, what);
                return got;
            }
            pass(&self.w, Duration::from_millis(300));
        }
        panic!("{what}: the edit stayed stale")
    }

    /// A thing of `kind` placed lying on the ground at `at`, turned `q`.
    fn lying(&self, name: u64, kind: &str, at: Vec3, q: Quat) -> Op {
        let g = self.w.ground;
        Op::Place {
            name,
            kind: self.kinds[kind].clone(),
            parent: Ref::Node(g),
            at: Spot {
                slot: None,
                position: at,
                orientation: q,
                support: Support::Surface {
                    surface: g,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }
    }

    /// Each Soul `k` walks to its point, all at once; each walk ends where it was sent.
    fn walk(&mut self, to: &[(usize, Vec3)], what: &str) {
        let g = self.w.ground;
        for (k, p) in to {
            self.hands[*k].walk_to(g, *p);
        }
        for (k, _) in to {
            let got = socket_end(&mut self.hands[*k].s);
            if got.kind != 1 {
                self.says();
                for (n, soul) in self.w.souls.iter().enumerate() {
                    let at = body_at(&self.w, body_of(&self.w, *soul));
                    println!(
                        "  Soul {} at ({}, {}) mm from the row's middle",
                        n + 1,
                        at.x / 1000 - testworld::SITE_X,
                        at.z / 1000 - testworld::YARD_Z
                    );
                }
                println!(
                    "  sent to {:?}",
                    to.iter()
                        .map(|(n, p)| (
                            n + 1,
                            p.x / 1000 - testworld::SITE_X,
                            p.z / 1000 - testworld::YARD_Z
                        ))
                        .collect::<Vec<_>>()
                );
            }
            assert_eq!(got.kind, 1, "{what}: Soul {}: {got:?}", k + 1);
        }
    }

    /// A crew: Soul `a` offers in front, the others accept.
    fn crew(&mut self, a: usize, others: &[usize]) -> Id {
        let bodies = others
            .iter()
            .map(|o| body_of(&self.w, self.w.souls[*o]).to_value())
            .collect();
        let got = self.hands[a].act(
            "activity:offer",
            self.w.ground,
            BTreeMap::from([
                (1, pinned_activity(&self.w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(bodies)),
            ]),
        );
        self.ok(&got, "a crew offered");
        let made = created_by(&self.w, &got.entries, "mars:carry_activity@");
        for o in others {
            let got = self.hands[*o].act("activity:accept", made, BTreeMap::new());
            self.ok(&got, &format!("Soul {} accepts", o + 1));
        }
        made
    }

    fn leave(&mut self, k: usize, c: Id, what: &str) {
        let got = self.hands[k].act("activity:leave", c, BTreeMap::new());
        self.ok(&got, &format!("{what}: Soul {} leaves", k + 1));
        self.acts
            .push((format!("{what}: Soul {} leaves", k + 1), got.entries));
    }

    fn take(&mut self, k: usize, c: Id, part: Id, what: &str) {
        let got = self.hands[k].act("part:take", c, BTreeMap::from([(1, part.to_value())]));
        self.ok(&got, what);
    }

    /// `part:put` into the row's `place`, its joins the plan's.
    fn put(&mut self, k: usize, c: Id, place: &str) -> Got {
        let p = BTreeMap::from([
            (1, self.row.to_value()),
            (2, Value::Uint(self.plan.number(place))),
        ]);
        self.hands[k].act("part:put", c, p)
    }

    fn put_ok(&mut self, k: usize, c: Id, place: &str) {
        let got = self.put(k, c, place);
        self.ok(&got, place);
        self.acts.push((place.to_owned(), got.entries));
    }

    /// Crew `c`'s last word of who holds which grip.
    fn holds(&self, c: Id) -> Option<Holds> {
        logged(&self.w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == GRIPS && ev.fields.get(&1) == Some(&c.to_value()))
            .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
            .next_back()
    }

    /// The row's braced places as the served tree holds them now.
    fn braced(&self) -> BTreeSet<u64> {
        let (copy, _) = served_copy(&self.w);
        let t = copy.tree();
        match t
            .node(t.handle(self.row).unwrap())
            .unwrap()
            .fields()
            .get(&sim::structure::F_BRACED)
        {
            Some(Value::Array(a)) => a
                .iter()
                .filter_map(|v| match v {
                    Value::Uint(n) => Some(*n),
                    _ => None,
                })
                .collect(),
            _ => BTreeSet::new(),
        }
    }

    /// Waits (at most 20 s of the world's time) until the row's `F_BRACED` names `frames`.
    fn until_braced(&self, frames: &[&str]) {
        let want: BTreeSet<u64> = frames.iter().map(|f| self.plan.number(f)).collect();
        let t0 = world_tick(&self.w);
        loop {
            let b = self.braced();
            if want.is_subset(&b) {
                println!(
                    "braced: {:?}",
                    b.iter().map(|n| self.plan.name(*n)).collect::<Vec<_>>()
                );
                return;
            }
            assert!(
                world_since(&self.w, t0) < Duration::from_secs(20),
                "{frames:?} never braced: {b:?}"
            );
            pass(&self.w, Duration::from_millis(200));
        }
    }

    /// Frame `place` conjured lying at its place, its foot [`FOOT_OFF`] off it along the way it lies (`dir`: −1 its
    /// top toward −z, 1 toward +z), then raised into it by Souls `lifter` and `footer`, who hold it there: the lifter
    /// beside its top end, the footer beside its base on the other side. Returns the crew and the raise's entries.
    fn raise(&mut self, place: &str, dir: i64, (lifter, footer): (usize, usize)) -> (Id, Vec<u64>) {
        let spec = self.spec;
        let (px, pz) = (self.plan.x(place), self.plan.z(place));
        let foot = {
            let p = Row::at(px, pz + dir * FOOT_OFF);
            v3(p.x, spec.half_thick, p.z)
        };
        let half = 759_250_125;
        let lie = Quat::new(half, -half, 0, 0).unwrap();
        let lie = match dir {
            -1 => lie,
            _ => Quat::from_yaw_mdeg(180_000).unwrap().then(lie).unwrap(),
        };
        let got = self.conjure(
            vec![self.lying(1, "mars:rack_upright_12ft", foot, lie)],
            &format!("{place} conjured lying"),
        );
        let frame = got.names[&1];
        self.nodes.insert(place.to_owned(), frame);
        let beside = spec.half_width + SIDE;
        // The lifter on the frame's +x side when its top is toward −z, else on its −x side (as the frame lies).
        let side = -dir;
        let stations = [
            (
                lifter,
                v3(foot.x + side * beside, 0, foot.z + dir * spec.height),
            ),
            (footer, v3(foot.x - side * beside, 0, foot.z)),
        ];
        // First 0.8 m further out beside the frame, then in to the stations: a straight way along the lying frame's
        // side from where a Soul held another frame passes too near it.
        let wide = [
            (
                lifter,
                v3(
                    foot.x + side * (beside + 800_000),
                    0,
                    foot.z + dir * spec.height,
                ),
            ),
            (footer, v3(foot.x - side * (beside + 800_000), 0, foot.z)),
        ];
        self.walk(
            &wide,
            &format!("{place}'s raise stations, from further out"),
        );
        self.walk(&stations, &format!("{place}'s raise stations"));
        let crew = self.crew(lifter, &[footer]);
        let into = BTreeMap::from([
            (1, frame.to_value()),
            (4, self.row.to_value()),
            (5, Value::Uint(self.plan.number(place))),
        ]);
        let got = self.hands[lifter].act("part:raise", crew, into);
        self.ok(&got, &format!("{place} raised"));
        let t0 = world_tick(&self.w);
        while self.holds(crew).is_none_or(|h| h.phase != HELD) {
            if world_since(&self.w, t0) > Duration::from_secs(60) {
                self.says();
                panic!("{place} never held: {:?}", where_is(&self.w, frame));
            }
            pass(&self.w, Duration::from_millis(200));
        }
        let (parent, slot, _) = where_is(&self.w, frame);
        assert_eq!(
            (parent, slot),
            (Some(self.row), Some(self.plan.number(place))),
            "{place} in its place"
        );
        at_stances(&self.w, crew, frame, place);
        (crew, got.entries)
    }

    /// Bay `bay`'s four beams, by Souls 5 and 6 (one crew for all four): each taken where it lies, its carriers
    /// [`BEAM_END`] from its middle along it, carried to its place's mouth and put in from there.
    fn beams(&mut self, bay: u64) {
        let mut crew = None;
        for b in beams(bay) {
            let (x, z) = (self.plan.x(&b), self.plan.z(&b));
            let side = x.signum();
            let pile = if b.contains("low") {
                LOW_PILE
            } else {
                HIGH_PILE
            };
            let ends = |px: i64| {
                [
                    (4, Row::at(px, z + BEAM_END)),
                    (5, Row::at(px, z - BEAM_END)),
                ]
            };
            self.walk(&ends(side * pile), &format!("Souls 5 and 6 to {b}'s pile"));
            let c = match crew {
                Some(c) => c,
                None => *crew.insert(self.crew(4, &[5])),
            };
            let beam = self.nodes[&b];
            self.take(4, c, beam, &format!("{b} taken"));
            self.walk(
                &ends(side * (BEAM_LINE + MOUTH)),
                &format!("{b} carried to its mouth"),
            );
            self.put_ok(4, c, &b);
            assert_eq!(joints_at(&self.w, beam), 2, "{b} joins both frames");
        }
        let c = crew.unwrap();
        self.leave(4, c, "the beams' crew");
        self.leave(5, c, "the beams' crew");
    }

    /// Each of bay `bay`'s five 2x4s fed over the near 1.8 m beam by Souls 3 and 4, from the east: carried from its
    /// pile toward the row until the put is refused saying where it would be fed from, then carried there and put.
    fn joists(&mut self, bay: u64) {
        for j in 1..=5 {
            let place = format!("joist_{bay}_{j}");
            let z = self.plan.z(&place);
            self.walk(
                &[
                    (2, Row::at(JOIST_PILE + JOIST_PLACE, z)),
                    (3, Row::at(JOIST_PILE - JOIST_PLACE, z)),
                ],
                &format!("Souls 3 and 4 to {place}'s pile"),
            );
            let c = self.crew(2, &[3]);
            let joist = self.nodes[&place];
            self.take(2, c, joist, &format!("{place} taken"));
            let got = self.put(2, c, &place);
            // From its pile the straight set-in is out of reach: refused, saying where it would be fed from.
            assert!(
                got.kind != 1 && got.detail.contains(worldd::assembly::FED_FROM),
                "{place}: the refusal says where it would be fed from: {got:?}"
            );
            let (fx, fz) = named_place(&got.detail, worldd::assembly::FED_FROM);
            let (hx, hz) = (fx - testworld::SITE_X, fz - testworld::YARD_Z);
            self.walk(
                &[
                    (3, Row::at(hx - JOIST_PLACE, hz)),
                    (2, Row::at(hx + JOIST_PLACE, hz)),
                ],
                &format!("{place} carried to where it is fed from"),
            );
            self.put_ok(2, c, &place);
            Self::fed_over(&self.w, c, &place);
            assert_eq!(
                joints_at(&self.w, joist),
                2,
                "{place} rests on both 1.8 m beams"
            );
            self.leave(2, c, &place);
            self.leave(3, c, &place);
        }
    }

    /// Crew `c`'s set-in was a feed (FOR-FABLE 6): its node's samples reach the place's height while still more than
    /// 0.5 m from where it ends on the plan, then slide level to it.
    pub(super) fn fed_over(w: &Seeded, c: Id, place: &str) {
        use replica::effects::{Body, Change};
        let samples: Vec<Vec3> = logged(w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .filter_map(|e| match &e.body {
                Body::Changes(cs) => cs.iter().find_map(|c2| match &c2.change {
                    Change::Motion(h) if h.node == c => Some(h.pose.position),
                    _ => None,
                }),
                _ => None,
            })
            .collect();
        let end = *samples.last().expect("the set-in's samples");
        let raised_off = samples.iter().any(|p| {
            p.y >= end.y - 20_000
                && (i128::from(p.x - end.x).pow(2) + i128::from(p.z - end.z).pow(2)).isqrt()
                    > 500_000
        });
        assert!(
            raised_off,
            "{place}: fed, raised to its height before it slid in ({} samples)",
            samples.len()
        );
    }

    /// The four sheets, conjured lying under their places, each put in by Souls 1 and 2 from beside its ends.
    fn sheets(&mut self) {
        let names: Vec<String> = self
            .plan
            .places
            .iter()
            .filter(|p| p.2 == "mars:plywood_sheet")
            .map(|p| p.0.clone())
            .collect();
        let ops = names
            .iter()
            .enumerate()
            .map(|(k, s)| {
                self.lying(
                    k as u64 + 1,
                    "mars:plywood_sheet",
                    Row::at(0, self.plan.z(s)),
                    Quat::IDENTITY,
                )
            })
            .collect();
        let got = self.conjure(ops, "the sheets conjured under their places");
        for (k, s) in names.iter().enumerate() {
            self.nodes.insert(s.clone(), got.names[&(k as u64 + 1)]);
        }
        for s in names {
            let z = self.plan.z(&s);
            self.walk(
                &[(0, Row::at(-1_264, z)), (1, Row::at(1_264, z))],
                &format!("Souls 1 and 2 to {s}'s ends"),
            );
            let c = self.crew(0, &[1]);
            let sheet = self.nodes[&s];
            self.take(0, c, sheet, &format!("{s} taken"));
            self.put_ok(0, c, &s);
            assert_eq!(joints_at(&self.w, sheet), 3, "{s} on its three 2x4s");
            self.leave(0, c, &s);
            self.leave(1, c, &s);
        }
    }

    /// The flight: Souls 1 and 2 at its ends, carried north to 0.8 m west of its place and set in it.
    fn stair(&mut self) {
        let (x, z) = (self.plan.x("stair") - FLIGHT_OFF, self.plan.z("stair"));
        self.walk(
            &[
                (0, Row::at(x - FLIGHT_END, z - FLIGHT_SOUTH)),
                (1, Row::at(x + FLIGHT_END, z - FLIGHT_SOUTH)),
            ],
            "Souls 1 and 2 to the flight's ends",
        );
        let c = self.crew(0, &[1]);
        let flight = self.nodes["stair"];
        self.take(0, c, flight, "the flight taken");
        self.walk(
            &[
                (0, Row::at(x - FLIGHT_END, z)),
                (1, Row::at(x + FLIGHT_END, z)),
            ],
            "the flight carried beside its place",
        );
        self.put_ok(0, c, "stair");
        assert_eq!(joints_at(&self.w, flight), 1, "the flight hooks one beam");
        self.leave(0, c, "the flight");
        self.leave(1, c, "the flight");
    }
}

/// The numbers after `x=` and `z=` in a refusal's detail following `words`, mm.
fn named_place(detail: &str, words: &str) -> (i64, i64) {
    let rest = detail.split(words).nth(1).expect("the words");
    let num = |key: &str| -> i64 {
        let t = rest.split(key).nth(1).expect("a number");
        t.split(|c: char| c != '-' && !c.is_ascii_digit())
            .next()
            .and_then(|n| n.parse().ok())
            .expect("a whole number")
    };
    (num("x="), num("z="))
}

/// The floor a placed part holds (its top), by the tree as served.
fn floor_of(w: &Seeded, part: Id) -> Id {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    t.children(t.handle(part).unwrap())
        .unwrap_or(&[])
        .iter()
        .filter_map(|h| t.node(*h))
        .find(|n| replica::world_model::plain(n.kind().as_str()) == sim::ground::scene::FLOOR)
        .map(|n| n.id())
        .expect("a floor")
}

/// Every body row of `body` in parts `from..to`: its node and its place there.
fn rows_in(all: &[replica::effects::Part], body: Id, from: usize, to: usize) -> Vec<(Id, Vec3)> {
    let mut out = Vec::new();
    for p in &all[from..=to.min(all.len() - 1)] {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == body {
                    out.push((pose.frame.node, pose.position));
                }
            }
        }
    }
    out
}

/// #8507: E302's first low beam passes the shared frame's holder on its way in.
/// The carriers can both be clear while the end of their load crosses Soul 2.
#[test]
fn shared_frame_holder_clears_first_low_beam() {
    use replica::effects::{Body, Change};
    let mut k = Row::serve("row-bend", 6);
    k.walk(
        &(0..6)
            .map(|s| (s, Row::at(-5_000, -6_000 + 1_200 * s as i64)))
            .collect::<Vec<_>>(),
        "the six to the site",
    );
    let (middle, _) = k.raise("frame_2", -1, (0, 1));
    k.raise("frame_1", -1, (2, 3));
    let holder = body_of(&k.w, k.w.souls[1]);
    let place = "beam_1_low_l";
    let beam = k.nodes[place];
    let z = k.plan.z(place);
    let ends = |x| [(4, Row::at(x, z + BEAM_END)), (5, Row::at(x, z - BEAM_END))];
    k.walk(&ends(-LOW_PILE), "to the low pile");
    let crew = k.crew(4, &[5]);
    k.take(4, crew, beam, "first low beam taken");
    k.walk(&ends(-BEAM_LINE - MOUTH), "to the mouth");
    let held = k.holds(middle).unwrap();
    assert_eq!(held.phase, HELD);
    assert!(held.holds.iter().any(|h| h.body == holder));
    k.put_ok(4, crew, place);
    assert_eq!(joints_at(&k.w, beam), 2);

    // The level beam runs along z. Compare each logged crew pose with the
    // latest feet, including ticks when the holder did not move.
    let radius = replica::kinds::sizes::Size::Standard.radius_mm() * 1000;
    let mut feet = None;
    let mut crossed = false;
    for part in parts(&k.w) {
        if let Some((p, _)) = last_row_in(std::slice::from_ref(&part), holder) {
            feet = Some(p);
        }
        for e in &part.effects {
            let Body::Changes(cs) = &e.body else { continue };
            for c in cs {
                let Change::Motion(m) = &c.change else {
                    continue;
                };
                if m.node != crew {
                    continue;
                }
                let p = m.pose.position;
                let h = feet.expect("holder at the shared frame");
                // deck_beam bounds are 51 by 2743 mm in plan.
                let dx = ((p.x - h.x).abs() - 25_500).max(0);
                let dz = ((p.z - h.z).abs() - 1_371_500).max(0);
                let gap = (dx * dx + dz * dz).isqrt();
                assert!(gap >= radius, "Soul 2 only {gap} µm from the beam at {p:?}");
                crossed |= p.x > Row::at(-BEAM_LINE - MOUTH, z).x && p.x < Row::at(-BEAM_LINE, z).x;
            }
        }
    }
    assert!(crossed, "observed the beam sliding in from the mouth");
}

/// E302: six Souls build the two-bay row by intents (above); then every check reads the world and its log.
#[test]
fn six_souls_build_two_bays_that_share_a_frame_by_intents() {
    use replica::effects::{Body, Change};
    let t0 = Instant::now();
    let mut k = Row::serve("e302-row", 6);
    let g = k.w.ground;
    // Each Soul to its own spot south of the row: the first intent gives it its body.
    k.walk(
        &(0..6)
            .map(|s| (s, Row::at(-5_000, -6_000 + 1_200 * s as i64)))
            .collect::<Vec<_>>(),
        "the six to the site",
    );
    let bodies: Vec<Id> = (0..6).map(|s| body_of(&k.w, k.w.souls[s])).collect();

    // The middle frame first, lying into bay 1 (its neighbours are not there yet), by Souls 1 and 2.
    let (middle, middle_raised) = k.raise("frame_2", -1, (0, 1));
    // Frames 1 and 3 conjured lying outward; Souls 3 and 4 raise frame 1.
    let (first, first_raised) = k.raise("frame_1", -1, (2, 3));
    // Bay 1's beams while frames 1 and 2 are held: both braced, then their crews let go.
    k.beams(1);
    k.until_braced(&["frame_1", "frame_2"]);
    k.leave(0, middle, "frame_2's crew");
    k.leave(1, middle, "frame_2's crew");
    k.leave(2, first, "frame_1's crew");
    k.leave(3, first, "frame_1's crew");
    // Frame 3, by Souls 4 and 3; bay 2's beams while it is held: the middle frame braced from both sides.
    k.walk(
        &[
            (0, Row::at(-5_000, -6_000)),
            (1, Row::at(-5_000, -4_800)),
            (4, Row::at(3_600, -1_000)),
            (5, Row::at(3_600, -2_200)),
        ],
        "Souls 1 and 2 stand clear west, 5 and 6 east",
    );
    // Frame 3 lies the other way from frame 1, so its lifter's side is frame 1's footer's: Soul 4, who held frame 1's
    // foot on the -x side, lifts, and Soul 3 holds the foot on the +x side. Each keeps its side, so their two walks
    // from frame 1 do not cross in the middle frame's opening. With the roles the other way round they met head-on
    // there, which neither could pass while both were walking; whether they met depended on the ticks the two walk
    // intents landed on, so the test failed only under load (#6858).
    let (last, last_raised) = k.raise("frame_3", 1, (3, 2));
    k.beams(2);
    k.until_braced(&["frame_1", "frame_2", "frame_3"]);
    k.leave(2, last, "frame_3's crew");
    k.leave(3, last, "frame_3's crew");
    let framed = t0.elapsed();
    println!("frames and beams in {} s", framed.as_secs());

    // The 2x4s, fed from the east; the others stand off west.
    k.walk(
        &[
            (0, Row::at(-5_000, -6_000)),
            (1, Row::at(-5_000, -4_800)),
            (4, Row::at(-6_200, -6_000)),
            (5, Row::at(-6_200, -4_800)),
        ],
        "the others stand off west",
    );
    k.joists(1);
    k.joists(2);
    k.walk(
        &[(2, Row::at(3_500, 4_500)), (3, Row::at(3_500, 5_700))],
        "Souls 3 and 4 stand clear",
    );
    k.sheets();
    k.stair();
    println!("built in {} s", t0.elapsed().as_secs());

    // E302.1: nobody holds anything, every place is filled, every joint the plan lists is there, once.
    let (copy, _) = served_copy(&k.w);
    let t = copy.tree();
    let rh = t.handle(k.row).unwrap();
    let mut filled = BTreeMap::new();
    for h in t.children(rh).unwrap_or(&[]) {
        let n = t.node(*h).unwrap();
        if let Some(s) = n.slot() {
            filled.insert(s, n.id());
        }
    }
    let all: BTreeSet<u64> = k.plan.places.iter().map(|p| p.1).collect();
    assert_eq!(
        filled.keys().copied().collect::<BTreeSet<_>>(),
        all,
        "every place filled"
    );
    let number: BTreeMap<Id, u64> = filled.iter().map(|(n, id)| (*id, *n)).collect();
    let mut joints = Vec::new();
    for id in number.keys() {
        for e in t.links_at(*id) {
            let Some((ty, ends, ..)) = t.link(e.link) else {
                continue;
            };
            if ty.as_str() == "mars:joint" && ends[0] == *id {
                let (a, b) = (number[&ends[0]], number.get(&ends[1]).copied().unwrap_or(0));
                joints.push((a.min(b), a.max(b)));
            }
        }
    }
    let made: BTreeSet<(u64, u64)> = joints.iter().copied().collect();
    println!(
        "{} joints; the plan lists {}",
        joints.len(),
        k.plan.pairs().len()
    );
    assert_eq!(joints.len(), made.len(), "each pair joined once");
    assert_eq!(made, k.plan.pairs(), "every joint as the plan lists it");
    let state = t.to_state();
    let holding: Vec<(Id, Id)> = state
        .nodes
        .iter()
        .filter_map(|(id, n)| Some((*id, n.parent?)))
        .filter(|(_, p)| {
            state
                .nodes
                .get(p)
                .is_some_and(|n| n.kind.as_str().starts_with("mars:carry_activity@"))
        })
        .collect();
    assert!(holding.is_empty(), "nobody holds anything: {holding:?}");
    drop(copy);

    // E302.4: a Soul walks up the stair onto bay 1's deck, and across onto bay 2's.
    let decks: Vec<Id> = ["sheet_1_1", "sheet_1_2", "sheet_2_1", "sheet_2_2"]
        .iter()
        .map(|s| floor_of(&k.w, k.nodes[*s]))
        .collect();
    k.walk(
        &[(5, Row::at(k.plan.x("stair") - 2_300, k.plan.z("stair")))],
        "Soul 6 to the flight's foot",
    );
    let walker = bodies[5];
    let before = parts(&k.w).len();
    let mut walked = Vec::new();
    for (n, deck) in decks.iter().enumerate() {
        let to = BTreeMap::from([(1, Value::Array(vec![int(300_000), int(19_000), int(0)]))]);
        k.hands[5].send("eden:walk", *deck, to);
        let got = socket_end(&mut k.hands[5].s);
        let at = super::deck::body_on(&k.w, walker);
        println!(
            "Soul 6 onto sheet {}: {got:?}, on {} at {:?}",
            n + 1,
            show(at.0),
            at.1
        );
        walked.push((
            got.kind == 1 && at.0 == *deck,
            got.reason.clone(),
            got.detail.clone(),
        ));
        if got.kind != 1 {
            k.says();
            break;
        }
    }

    // E302.2, from the log: the middle frame's holders, from its raise until each lets go.
    let log = parts(&k.w);
    // E302.4's way, leg by leg from the first sheet on: bay 1's deck is crossed on its two sheets' tops. Bay 2's is
    // reached as the world finds a way: the row's plan leaves 457 mm between the bays' sheets, the middle frame's posts
    // and rungs in it, so today that way goes down the middle frame's ladder and up again (printed, not asserted).
    let on: Vec<(Id, Vec3)> = rows_in(&log, walker, before, log.len() - 1);
    let first = on
        .iter()
        .position(|(n, _)| *n == decks[0])
        .expect("on the first sheet");
    // Up the stair: before the first sheet, its rows rise off the ground on the flight's run (its place's x less its
    // 2.5 m length, to its place's x, on its line) to the deck's height.
    let (sx, sz) = (k.plan.x("stair"), k.plan.z("stair"));
    let local = |p: &Vec3| {
        (
            p.x / 1000 - testworld::SITE_X,
            p.z / 1000 - testworld::YARD_Z,
        )
    };
    let climb: Vec<&(Id, Vec3)> = on[..first]
        .iter()
        .filter(|(n, p)| {
            let (dx, dz) = local(p);
            *n == g && p.y > 0 && (sx - 2_500..=sx + 1_250).contains(&dx) && (dz - sz).abs() <= 450
        })
        .collect();
    let top = climb.iter().map(|(_, p)| p.y).max().unwrap_or(0);
    for (n, p) in on[..first].iter().filter(|(_, p)| p.y > 0) {
        if !climb.iter().any(|(m, q)| m == n && q == p) {
            println!(
                "  a row off the ground beside the flight: on {} at {:?}",
                show(*n),
                local(p)
            );
        }
    }
    println!(
        "Soul 6 up the stair: {} rows on the flight's run, up to {} mm",
        climb.len(),
        top / 1000
    );
    assert!(
        climb.len() > 5 && top >= 1_900_000,
        "Soul 6 walks up the stair to the deck's height"
    );
    // Its way has no jump: rows on one node follow one another at most 0.3 m apart (a walk's tick is 75 mm).
    for w in on.windows(2) {
        let ((a, p), (b, q)) = (&w[0], &w[1]);
        if a == b {
            let d = (i128::from(p.x - q.x).pow(2)
                + i128::from(p.y - q.y).pow(2)
                + i128::from(p.z - q.z).pow(2))
            .isqrt();
            assert!(
                d <= 300_000,
                "Soul 6 jumped {} mm on {}",
                d / 1000,
                show(*a)
            );
        }
    }
    let nodes_on: BTreeSet<Id> = on[first..].iter().map(|(n, _)| *n).collect();
    println!(
        "Soul 6 across the decks: {} rows on {:?}",
        on.len() - first,
        nodes_on.iter().map(|n| show(*n)).collect::<Vec<_>>()
    );
    let mut legs: Vec<(Id, Vec3, usize)> = Vec::new();
    for (n, p) in &on[first..] {
        match legs.last_mut() {
            Some(l) if l.0 == *n => l.2 += 1,
            _ => legs.push((*n, *p, 1)),
        }
    }
    for (n, p, rows) in &legs {
        println!(
            "  on {} from ({}, {}, {}) mm, {rows} rows",
            show(*n),
            p.x / 1000,
            p.y / 1000,
            p.z / 1000
        );
    }
    let nodes: Vec<Id> = legs.iter().map(|l| l.0).collect();
    let bay1 = nodes.starts_with(&[decks[0], decks[1]]);
    let to_bay2 = nodes
        .iter()
        .position(|n| *n == decks[2])
        .unwrap_or(nodes.len());
    println!(
        "Soul 6 from bay 1's deck to bay 2's by way of the open ground: {}",
        nodes[..to_bay2].contains(&g)
    );
    let row_x = testworld::SITE_X * 1000;
    let lets_go = |what: &str| -> Vec<usize> {
        k.acts
            .iter()
            .filter(|(w, _)| w.starts_with(what))
            .map(|(_, e)| part_of_entry(&log, e[0]))
            .collect()
    };
    let beam_lines: Vec<(i64, i64, i64)> = [1i64, 2]
        .iter()
        .flat_map(|b| {
            [-1i64, 1].map(|s| {
                let z0 = if *b == 1 { -2_858 } else { 38 };
                (s * BEAM_LINE * 1000, z0 * 1000, (z0 + 2_820) * 1000)
            })
        })
        .collect();
    let radius = replica::kinds::sizes::Size::Standard.radius_mm() * 1000;
    let half = k.spec.half_width;
    // Each frame's holders (the middle one's first), from its raise until each lets go: beyond one of its ends (all
    // three stand on the row's middle line, x 0), so outside both bays, and never where a beam goes.
    for (frame, raised, holders) in [
        ("frame_2", &middle_raised, [bodies[0], bodies[1]]),
        ("frame_1", &first_raised, [bodies[2], bodies[3]]),
        ("frame_3", &last_raised, [bodies[2], bodies[3]]),
    ] {
        let from = part_of_entry(&log, raised[0]);
        let go = lets_go(&format!("{frame}'s crew"));
        for (n, b) in holders.iter().enumerate() {
            let rows = rows_in(&log, *b, from, go[n]);
            assert!(
                rows.len() > 10,
                "rows of {frame}'s holder {n}: {}",
                rows.len()
            );
            let mut least = i64::MAX;
            for (node, p) in &rows {
                assert_eq!(*node, g, "{frame}'s holder {n} on the ground");
                let dx = p.x - row_x;
                least = least.min(dx.abs());
                assert!(
                    dx.abs() > half,
                    "{frame}'s holder {n} beyond one of its ends, outside both bays: {} mm",
                    dx / 1000
                );
                for (bx, z0, z1) in &beam_lines {
                    let lz = p.z - testworld::YARD_Z * 1000;
                    let off_z = if lz < *z0 {
                        z0 - lz
                    } else if lz > *z1 {
                        lz - z1
                    } else {
                        0
                    };
                    let off_x = ((p.x - row_x) - bx).abs() - 25_500;
                    let off = (i128::from(off_x.max(0)).pow(2) + i128::from(off_z).pow(2)).isqrt();
                    assert!(
                        off > i128::from(radius),
                        "{frame}'s holder {n} where a beam goes: {} mm off",
                        off / 1000
                    );
                }
            }
            println!(
                "{frame}'s holder {n}: {} rows from its raise to its letting go, at least {} mm beyond its middle",
                rows.len(),
                least / 1000
            );
        }
    }
    // `F_BRACED` names each frame in the part that brings the beam whose joint braces it, and each crew lets go after.
    let mut braced_at: BTreeMap<u64, usize> = BTreeMap::new();
    for (i, p) in log.iter().enumerate() {
        for e in &p.effects {
            let Body::Changes(cs) = &e.body else { continue };
            for c in cs {
                if let Change::Set {
                    node,
                    field,
                    to: Value::Array(a),
                    ..
                } = &c.change
                    && *node == k.row
                    && *field == sim::structure::F_BRACED
                {
                    for v in a {
                        if let Value::Uint(f) = v {
                            braced_at.entry(*f).or_insert(i);
                        }
                    }
                }
            }
        }
    }
    for (f, crew) in [
        ("frame_1", "frame_1's crew"),
        ("frame_2", "frame_2's crew"),
        ("frame_3", "frame_3's crew"),
    ] {
        let at = braced_at[&k.plan.number(f)];
        let frame = k.nodes[f];
        let joined_here = log[at].effects.iter().any(|e| match &e.body {
            Body::Changes(cs) => cs.iter().any(|c| {
                matches!(&c.change, Change::Link { ty, ends, .. }
                    if ty.as_str() == "mars:joint" && ends.contains(&frame))
            }),
            _ => false,
        });
        assert!(
            joined_here,
            "{f}: F_BRACED names it in the part that joins its bracing beam"
        );
        for go in lets_go(crew) {
            assert!(
                go > at,
                "{f}: its crew lets go (part {go}) after it is braced (part {at})"
            );
        }
        println!(
            "{f}: braced in part {at}; its crew let go in {:?}",
            lets_go(crew)
        );
    }

    // E302.3: the log replays to the same bytes twice.
    let seal = |w: &Seeded| {
        let (mut copy, _) = served_copy(w);
        let state = copy.tree().to_state();
        let s = copy.seal().unwrap();
        (copy.version(), s.nodes, state)
    };
    let (a, b) = (seal(&k.w), seal(&k.w));
    assert_eq!(a.0, b.0, "the same version");
    assert!(a.1 == b.1, "the same bytes, {} records", a.1.len());
    assert!(a.2 == b.2, "the same state, {} nodes", a.2.nodes.len());
    println!(
        "replayed twice: version {}, {} records the same",
        a.0,
        a.1.len()
    );

    // E302.4's verdict last, so the rest is read whatever it says.
    assert!(
        bay1,
        "Soul 6 up the stair and across bay 1's deck on its sheets: {nodes:?}"
    );
    for (n, (ok, reason, detail)) in walked.iter().enumerate() {
        assert!(ok, "Soul 6 onto sheet {}: {reason} {detail}", n + 1);
    }
    assert_eq!(walked.len(), 4, "Soul 6 walked onto all four sheets");
    println!("E302 done in {} s", t0.elapsed().as_secs());
}

/// The phase a raise's contacts are said in, as the world says it (`engine::raise::RAISE`).
const RAISE: &str = "souls:raise";

/// A deck beam, a kind of this test's own (not a rack's part): 3.6 m long, 140 by 90 mm, its foot at its origin, raised
/// by two and stood on end (#7757, A3); a deck joist ([`DECK_JOIST`]) joins it at its join point, so it is a standing part.
const DECK_BEAM: &str = r#"{"format": "souls-entry/1", "kind": "mars:deck_beam", "owner": "thing",
  "state": {
    "hold_crew": {"n": 28, "type": "int", "unit": "count", "default": 2, "audience": {"rule": "everyone"}},
    "carry_crew": {"n": 29, "type": "int", "unit": "count", "default": 2, "audience": {"rule": "everyone"}},
    "raise_crew": {"n": 30, "type": "int", "unit": "count", "default": 2, "audience": {"rule": "everyone"}}},
  "points": {"foot": {"role": "contact", "at_mm": [0, 0, 0]},
             "join": {"role": "joint", "connector": "joist_socket", "mates": "joist_end", "at_mm": [0, 3000, 45],
                      "yaw_mdeg": 0},
             "grip_low": {"role": "grip", "at_mm": [0, 400, 0]},
             "grip_high": {"role": "grip", "at_mm": [0, 3200, 0]}},
  "geometry": {"bounds_mm": [140, 3600, 90]},
  "children": {"crew": {"kind": "mars:carry_activity", "most": 2}},
  "motion": {"how": "two_hands"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// What joins a deck beam ([`DECK_BEAM`]): a joist, of this test's own.
const DECK_JOIST: &str = r#"{"format": "souls-entry/1", "kind": "mars:deck_joist", "owner": "thing",
  "state": {
    "hold_crew": {"n": 28, "type": "int", "unit": "count", "default": 2, "audience": {"rule": "everyone"}},
    "carry_crew": {"n": 29, "type": "int", "unit": "count", "default": 2, "audience": {"rule": "everyone"}}},
  "links": {"joint": {"n": 1, "from": "mars:deck_beam", "most": 2, "most_per": 2, "audience": {"rule": "everyone"}}},
  "points": {"end_l": {"role": "joint", "connector": "joist_end", "mates": "joist_socket", "at_mm": [0, 0, -1200],
                       "yaw_mdeg": 180000},
             "end_r": {"role": "joint", "connector": "joist_end", "mates": "joist_socket", "at_mm": [0, 0, 1200],
                       "yaw_mdeg": 0},
             "grip_l": {"role": "grip", "at_mm": [0, 50, -1000]},
             "grip_r": {"role": "grip", "at_mm": [0, 50, 1000]}},
  "geometry": {"bounds_mm": [50, 140, 2400]},
  "motion": {"how": "two_hands"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// The row's world with a deck beam ([`DECK_BEAM`]) conjured lying on open ground west of the row, its top toward −z,
/// and Souls 1 and 2 at its raise stations (the lifter beside its top, the footer beside its foot), a crew: its raise
/// asked, stood up on the ground at its foot. The row, the crew and the beam.
fn deck_beam_raised(tag: &str) -> (Row, Id, Id) {
    let (mut r, crew, beam, _) = deck_beam_lying(tag);
    let got = r.hands[0].act("part:raise", crew, BTreeMap::from([(1, beam.to_value())]));
    r.ok(&got, "the deck beam raised");
    (r, crew, beam)
}

/// [`deck_beam_raised`] before the raise is asked, and two joists that a Soul may take in both hands (`mars:take`): one
/// lying by the lifter, one by where the raise takes it. The row, the crew, the beam and the joists.
fn deck_beam_lying(tag: &str) -> (Row, Id, Id, [Id; 2]) {
    let mut r = Row::serve_with(tag, 2, |entries| {
        std::fs::write(entries.join("deck_beam.json"), DECK_BEAM).unwrap();
        let joist = DECK_JOIST.trim_end().strip_suffix('}').unwrap();
        let take = r#""take": {"who": "anyone", "starts": "act", "needs": [{"need": "hand", "free": true}],
            "steps": [{"step": "take"}],
            "effects": [{"change": "reparent", "what": "this", "into": "actor_hand", "event": "taken"}]}"#;
        let joist = format!("{joist}, \"forms\": {{{take}}}}}");
        std::fs::write(entries.join("deck_joist.json"), joist).unwrap();
    });
    let spec = Spec::of(&json::parse(DECK_BEAM).unwrap()).unwrap();
    let p = Row::at(-7_000, 2_000);
    let foot = v3(p.x, spec.half_thick, p.z);
    let half = 759_250_125;
    let lie = Quat::new(half, -half, 0, 0).unwrap();
    let got = r.conjure(
        vec![r.lying(1, "mars:deck_beam", foot, lie)],
        "a deck beam lying",
    );
    let beam = got.names[&1];
    let beside = spec.half_width + SIDE;
    let joists = [foot.z - spec.height, foot.z].map(|z| {
        let by = v3(foot.x + beside + 700_000, 0, z);
        let got = r.conjure(
            vec![r.lying(1, "mars:deck_joist", by, Quat::IDENTITY)],
            "a joist on the lifter's side",
        );
        got.names[&1]
    });
    r.walk(
        &[
            (0, v3(foot.x + beside, 0, foot.z - spec.height)),
            (1, v3(foot.x - beside, 0, foot.z)),
        ],
        "the deck beam's raise stations",
    );
    let crew = r.crew(0, &[1]);
    (r, crew, beam, joists)
}

/// #8800: a raise takes both hands of each, as a lift does: with the lifter's hands full it is refused by name and the
/// beam stays where it lies.
#[test]
fn i8800_a_raise_waits_for_the_lifters_hands() {
    let (mut r, crew, beam, [joist, _]) = deck_beam_lying("i8800-raise-full");
    let lifter = body_of(&r.w, r.w.souls[0]);
    let got = r.hands[0].act("mars:take", joist, BTreeMap::new());
    r.ok(&got, "the lifter takes the joist in both hands");
    let lay = where_is(&r.w, beam);
    let got = r.hands[0].act("part:raise", crew, BTreeMap::from([(1, beam.to_value())]));
    println!("#8800 a raise with full hands: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "hands-full"));
    pass(&r.w, Duration::from_secs(1));
    assert_eq!(where_is(&r.w, beam), lay, "the beam lies where it lay");
    assert_eq!(
        where_is(&r.w, joist).0,
        Some(lifter),
        "the joist is still held"
    );
}

/// #8800: the hands that hold a part up are on it, while it turns and once it stands held: the lifter takes nothing up.
/// Its crew can leave all the same, and then it takes the joist.
#[test]
fn i8800_hands_that_hold_a_part_up_take_nothing_else() {
    let (mut r, crew, beam, joists) = deck_beam_lying("i8800-raise-take");
    let lifter = body_of(&r.w, r.w.souls[0]);
    let got = r.hands[0].act("part:raise", crew, BTreeMap::from([(1, beam.to_value())]));
    r.ok(&got, "the deck beam raised");
    for (phase, joist) in [RAISE, HELD].into_iter().zip(joists) {
        run_until(
            &r,
            crew,
            |h| h.phase == phase,
            "the raise never came so far",
        );
        let got = r.hands[0].act("mars:take", joist, BTreeMap::new());
        println!("#8800 a take in {phase}: {got:?}");
        assert_eq!(
            (got.kind, got.reason.as_str()),
            (2, "hands-full"),
            "{phase}"
        );
        assert_ne!(where_is(&r.w, joist).0, Some(lifter), "{phase}: not taken");
    }
    for k in [1, 0] {
        let got = r.hands[k].act("activity:leave", crew, BTreeMap::new());
        r.ok(&got, "a holder leaves");
    }
    pass(&r.w, Duration::from_secs(3));
    let got = r.hands[0].act("mars:take", joists[1], BTreeMap::new());
    r.ok(&got, "its hands are its own again");
}

/// Runs the row's world on until crew `crew`'s contacts say `until`, at most 60 s of the world's time.
fn run_until(r: &Row, crew: Id, until: impl Fn(&Holds) -> bool, what: &str) {
    let t0 = world_tick(&r.w);
    while r.holds(crew).is_none_or(|h| !until(&h)) {
        if world_since(&r.w, t0) > Duration::from_secs(60) {
            r.says();
            panic!("{what}: {:?}", r.holds(crew));
        }
        pass(&r.w, Duration::from_millis(50));
    }
}

/// #7757, A3 (racks first, never racks only): a deck beam, not a rack's part, raised by two Souls. Its crew's hands
/// are said along it at each step of the raise, then slide on to where a standing part is held, and it is held.
#[test]
fn a_deck_beam_is_raised_by_two_and_held_once_their_hands_are_there() {
    let (r, crew, beam) = deck_beam_raised("deck-beam-raise");
    run_until(&r, crew, |h| h.phase == HELD, "the deck beam never held");
    let said: Vec<Holds> = logged(&r.w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == GRIPS && ev.fields.get(&1) == Some(&crew.to_value()))
        .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
        .collect();
    let raising = said.iter().filter(|h| h.phase == RAISE).count();
    println!(
        "deck beam: {raising} raise contacts said, then {:?}",
        said.last()
    );
    assert!(
        raising > 2,
        "its hands are said along it as it goes: {raising}"
    );
    let held = said.last().unwrap();
    assert_eq!(held.load, beam);
    assert_eq!(held.holds.len(), 2, "both hold it");
    for h in &held.holds {
        assert_eq!(h.hands.map(|p| p.y), HOLD_HANDS, "standing hold");
    }
}

/// #7757: a leave while the deck beam's crew's hands are still sliding on to the standing hold ends that slide: the
/// leave's own contacts stand, never overwritten by the slide's (no more said in its phase), and no later contacts name
/// #7757: a holder leaving while the crew's hands slide on to their hold. A leave asked while the part turns is kept
/// (the fifth order) and taken once it stands, inside the slide: the leaver's contacts go and the one left slides on
/// to its hold; with every holder gone the slide ends and nothing is held. No contact said after names a leaver.
#[test]
fn a_leave_while_the_hands_settle_ends_the_slide() {
    for all in [false, true] {
        let (mut r, crew, _) = deck_beam_raised(if all {
            "deck-beam-all-leave"
        } else {
            "deck-beam-leave"
        });
        run_until(&r, crew, |h| h.phase == RAISE, "the raise never began");
        // Asked mid-raise, the leave is kept and taken once the part stands: it lands inside the 1 s slide.
        let before = logged(&r.w).len();
        let got = r.hands[1].act("activity:leave", crew, BTreeMap::new());
        assert_eq!(
            got.kind, 1,
            "a leave mid-raise is taken once it stands: {got:?}"
        );
        let at = r.holds(crew).expect("contacts at the leave");
        assert_eq!(at.phase, RAISE, "the leave lands inside the slide: {at:?}");
        let mut gone = vec![body_of(&r.w, r.w.souls[1])];
        if all {
            let got = r.hands[0].act("activity:leave", crew, BTreeMap::new());
            assert_eq!(got.kind, 1, "the last holder's leave is taken: {got:?}");
            gone.push(body_of(&r.w, r.w.souls[0]));
        }
        pass(&r.w, Duration::from_secs(3));
        // What the world said from the last leave on (the raise's own end may be said in the leave's tick, before it).
        let said: Vec<(String, Option<Holds>)> = logged(&r.w)[before..]
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .map(|ev| {
                let h = (ev.name.as_str() == GRIPS && ev.fields.get(&1) == Some(&crew.to_value()))
                    .then(|| Holds::read(&Value::Map(ev.fields.clone())))
                    .flatten();
                (ev.name.as_str().to_owned(), h)
            })
            .collect();
        let left = said
            .iter()
            .rposition(|(name, _)| name == "souls:activity-left")
            .expect("the leave is said");
        let after: Vec<Holds> = said[left..].iter().filter_map(|(_, h)| h.clone()).collect();
        for h in &after {
            let who: Vec<_> = h
                .holds
                .iter()
                .map(|x| (gone.contains(&x.body), x.hands[0].y))
                .collect();
            println!(
                "after the leave: {} {} {:?} {who:?}",
                h.phase, h.since, h.until
            );
        }
        if all {
            assert!(
                after.iter().all(|h| h.phase != HELD),
                "nobody left holds it: {after:?}"
            );
            let last = after.last().map_or(0, |h| h.holds.len());
            assert_eq!(last, 0, "no holder is said once all have left: {after:?}");
        } else {
            for h in &after {
                assert!(
                    !h.holds.iter().any(|x| gone.contains(&x.body)),
                    "no contacts name the one who left: {h:?}"
                );
            }
            let held = after.last().expect("the one left is said");
            assert_eq!(held.phase, HELD, "the one left holds it: {held:?}");
            assert_eq!(held.holds.len(), 1);
            let [lo, hi] = held.holds[0].hands;
            assert_eq!([lo.y, hi.y], HOLD_HANDS, "at its hold: {held:?}");
        }
    }
}
