//! #5583, condition 8: what the walkers' ground does at each change to a part that has boxes on main (a 2.4 m frame, a
//! 12 ft frame and a stair flight, each placed by a creator), live and after restarts. Nothing in the engine is changed
//! here: a test that fails shows a fault on main.
//!
//! Three readings of each place (a point in the middle of one of the part's own boxes, where it was and where it is):
//! - **The running world's**, by a third Soul's walk to that point: a body can't get nearer than 300 mm of it while it
//!   is cut, and ends within 200 mm of it when it is open. The crew has gone by then, so it isn't read in the same tick.
//! - **A copy of the walkers' ground** kept by this test ([`Shadow`]), read right after each change. It is made from
//!   the served world's tree before the first take, then takes each logged part the way the code does (read, not run
//!   in that process): a take and a carry's set-down are not given to it, a put is given as `Ready::town_part` through
//!   `PreparedMaps::prepare_part`, a creator's edit is given whole. Where a walk was made, both are compared, and the
//!   test says where they differ: only where they agree does the copy say anything about the running world.
//! - **The ground built whole** from the served tree, as a start builds it.
//!
//! After a set-down or a put, the squares of both places are also **cut again in the running world, with no restart**: a
//! creator places a crate (a kind with a box) in each square, and the crate's own middle must become ground that holds
//! nobody, in the same square, or the test says the square wasn't cut again and fails. Then both places are read again.
//!
//! Each restart is of a copy of the world's folder, taken while it runs, so the running world is never stopped and
//! nothing is taken away from it: from the log alone (no checkpoint is copied), and from its newest checkpoint and the
//! log after it. A restart's walk is made once the part has come to rest, as a carry is not stored.
use super::*;
use replica::apply::Replica;
use replica::effects::{Body, Change, Part as LogPart, TransferRec};
use replica::tree::Tree;
use sim::ground::scene::{Scene, slot_points};
use sim::walk::town::{Fresh, Town};
use worldd::assembly::{Ready, Step};
use worldd::buildsafe::{MapBasis, PreparedMaps};

/// How a change reaches the walkers' ground, by reading `worldd::answers`: not at all (a take, a carry's set-down, as
/// `commit_forms` or a `Step::Taken` writes it), as a put, or as a creator's edit.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    None,
    Put,
    Edit,
}

struct Shadow {
    town: Town,
    copy: Replica,
    ground: Id,
}

fn holds(town: &mut Town, ground: Id, p: Vec3) -> bool {
    (town.view().surfaces().get(&ground)).is_some_and(|s| s.holds([p.x, p.z]))
}

/// The boxes of the open ground's scene within 0.5 m of `p`: their corners on the plan and their heights, mm.
fn solids_near(tree: &Tree, ground: Id, p: Vec3) -> Vec<String> {
    let scene = Scene::of(tree, ground).expect("the open ground's scene");
    (scene.solids.iter())
        .filter(|s| within(&s.ring, [p.x, p.z], 500_000))
        .map(|s| {
            let ring = s.ring.map(|[x, z]| [x / 1000, z / 1000]);
            format!("{ring:?} from {} to {} mm", s.y0 / 1000, s.y1 / 1000)
        })
        .collect()
}

impl Shadow {
    fn of(w: &Seeded) -> Shadow {
        let (copy, rules) = served_copy(w);
        let town = committed_town(&copy, rules, w.ground);
        Shadow {
            town,
            copy,
            ground: w.ground,
        }
    }

    /// Every part logged since: the ones that make, move or remove `part` are given to the copy's ground the `way` named.
    fn advance(&mut self, w: &Seeded, part: Id, crew: Id, way: Way) {
        for p in logged(w) {
            if p.effects.last().unwrap().envelope.sequence < self.copy.version() {
                continue;
            }
            let moves = p.effects.iter().any(|e| {
                matches!(&e.body, Body::Transfer(TransferRec::Leave { node, .. }) if *node == part)
            });
            let removes = p.effects.iter().any(|e| {
                matches!(&e.body, Body::Changes(cs) if cs.iter().any(
                    |c| matches!(&c.change, Change::Remove { node } | Change::Create { node, .. } if *node == part)))
            });
            let mut effects = match way {
                Way::Put if moves => Ready {
                    intent: part,
                    soul: part,
                    activity: crew,
                    step: Step::Seated,
                    effects: p.effects.clone(),
                }
                .town_part(),
                Way::Edit if removes => p.effects.clone(),
                _ => Vec::new(),
            };
            if moves || removes {
                println!(
                    "    logged: sequence {}, moves it {moves}, makes or removes it {removes}; given to the copied ground: {} of {} entries",
                    p.effects[0].envelope.sequence,
                    effects.len(),
                    p.effects.len()
                );
            }
            if !effects.is_empty() {
                for (k, e) in effects.iter_mut().enumerate() {
                    e.envelope.sequence = self.copy.version() + k as u64;
                }
                let v = Value::Map(BTreeMap::from([
                    (1, Value::Bytes(self.copy.header().hash().to_bytes())),
                    (
                        2,
                        Value::Array(effects.iter().map(|e| e.to_value()).collect()),
                    ),
                ]));
                let given = LogPart::read(&encode(&v).unwrap()).expect("the part given");
                let source = MapBasis {
                    version: self.copy.version(),
                    ground: self.ground,
                    stamp: Arc::new(self.town.versions.clone()),
                    basis: self.town.basis(),
                };
                let maps = PreparedMaps::prepare_part(&self.copy, Arc::new(given), &source, &[])
                    .unwrap_or_else(|r| panic!("prepared: {} {}", r.name, r.detail));
                let cut = match &maps.live.fresh {
                    Fresh::Whole(_) => "all of it built again".to_owned(),
                    Fresh::Squares(s, ..) => format!("{} squares cut again", s.len()),
                    Fresh::Buildings(b) => format!("{} buildings read again", b.len()),
                };
                println!("    the copied ground: {cut}");
                let part = Arc::clone(&maps.part);
                (self.town.install(maps.live, &part))
                    .unwrap_or_else(|r| panic!("installed: {} {}", r.name, r.detail));
            }
            self.copy.apply(&p).unwrap();
        }
    }
}

/// A place read: what it is and where.
type Place = (&'static str, Vec3);

/// The middle of the box at `post` (mm, its own x and z) of part `id`, on the open ground.
fn post_at(w: &Seeded, id: Id, [x, z]: [i64; 2]) -> Vec3 {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x_to = xform_to(t, t.handle(id).unwrap(), t.handle(w.ground).unwrap()).unwrap();
    let p = x_to.point(Vec3::new(x * 1000, 0, z * 1000)).unwrap();
    v3(p.x, 0, p.z)
}

/// Soul 3, which reads the running world's ground by walking.
struct Prober {
    sequence: u64,
}

impl Prober {
    /// Whether the world's ground holds a body at `p`, by Soul 3's walk there; none when its end says neither.
    fn read(&mut self, w: &Seeded, socket: &Path, p: Vec3) -> Option<bool> {
        let soul = w.souls[2];
        let mut hand = Hand::new(socket, w, soul);
        hand.sequence = self.sequence;
        hand.walk_to(w.ground, p);
        let got = socket_end(&mut hand.s);
        self.sequence = hand.sequence;
        still(w, soul);
        let body = body_of(w, soul);
        let (at, said) = (body_at(w, body), walk_ended_off(w, body));
        let off = apart_mm(at, p);
        println!(
            "      Soul 3's walk there: {} {} {}; its last logged feet are {off} mm off ({} , {} mm); the world says {said:?} mm",
            got.kind,
            got.reason,
            got.detail,
            at.x / 1000,
            at.z / 1000
        );
        match (got.kind, got.reason.as_str(), off) {
            (2, "walk.no-ground-there" | "walk.stopped-short", _) => Some(false),
            (1, _, 300..) => Some(false),
            (1, _, 0..=200) => Some(true),
            _ => None,
        }
    }
}

/// Where each Soul's body was last logged, by Soul, µm (none before its first walk).
fn bodies_logged(w: &Seeded) -> Vec<Option<Vec3>> {
    (w.souls.iter())
        .map(|s| stand_now(w, *s, *s).map(|p| p.0))
        .collect()
}

/// The square of the open ground `p` is in.
fn square(p: Vec3) -> [i64; 2] {
    [p.x, p.z].map(|v| v.div_euclid(sim::ground::SQUARE * 1000))
}

/// What every reading says of `places` in state `what`, the running world's by walks when `walks`. What is wrong goes
/// to `wrong`: where a walk says other than the ground built whole, and (`differs`) other than the copied ground.
fn read_places(
    (w, socket): (&Seeded, &Path),
    what: &str,
    places: &[Place],
    mut shadow: Option<&mut Shadow>,
    prober: Option<&mut Prober>,
    (wrong, differs): (&mut Vec<String>, &mut Vec<String>),
) {
    let (copy, rules) = served_copy(w);
    let mut whole = committed_town(&copy, rules, w.ground);
    let mut prober = prober;
    for (name, p) in places {
        let built = holds(&mut whole, w.ground, *p);
        println!(
            "  {what} | {name} ({}, {}) mm | built whole now, it holds a body: {built}; boxes near in the world's tree: {:?}",
            p.x / 1000,
            p.z / 1000,
            solids_near(copy.tree(), w.ground, *p)
        );
        let copied = shadow.as_deref_mut().map(|s| {
            let held = holds(&mut s.town, w.ground, *p);
            println!(
                "      the copied walkers' ground holds a body: {held}; boxes near in its own tree: {:?}",
                solids_near(&s.town.tree, w.ground, *p)
            );
            held
        });
        let Some(soul) = prober.as_deref_mut() else {
            if let Some(held) = copied.filter(|h| *h != built) {
                println!(
                    "      COPY ONLY: the copied ground says {held}, built whole says {built}"
                );
            }
            continue;
        };
        let walked = soul.read(w, socket, *p);
        println!("      the running world's ground holds a body: {walked:?}");
        if walked != Some(built) {
            wrong.push(format!(
                "{what}, {name}: the running world's ground holds a body: {walked:?}; built whole: {built}"
            ));
        }
        if let Some(held) = copied.filter(|h| Some(*h) != walked) {
            differs.push(format!(
                "{what}, {name}: the copied ground says {held}, the running world {walked:?}"
            ));
        }
    }
}

/// A copy of `w`'s folder, taken as it runs, at `<d>/<name>`: its checkpoints first (only when asked for), its log last,
/// so the log is never older than them. A file its world took away meanwhile is passed over.
fn copied(w: &Seeded, d: &Path, name: &str, checkpoints: bool) -> Seeded {
    fn all(from: &Path, to: &Path) {
        if from.is_dir() {
            std::fs::create_dir_all(to).unwrap();
            for e in std::fs::read_dir(from).into_iter().flatten().flatten() {
                all(&e.path(), &to.join(e.file_name()));
            }
        } else if let Err(e) = std::fs::copy(from, to) {
            println!("    not copied: {:?}: {e}", from.file_name());
        }
    }
    let to = d.join(name);
    std::fs::create_dir_all(&to).unwrap();
    if checkpoints {
        all(&w.dir.join("checkpoints"), &to.join("checkpoints"));
    }
    for e in std::fs::read_dir(&w.dir).unwrap().flatten() {
        let n = e.file_name();
        if n != "checkpoints" && n != "log" {
            all(&e.path(), &to.join(n));
        }
    }
    all(&w.dir.join("log"), &to.join("log"));
    Seeded {
        dir: to,
        souls: w.souls.clone(),
        root: w.root,
        zone: w.zone,
        ground: w.ground,
        wall: w.wall.clone(),
    }
}

/// What each scenario needs: the part, where one of its boxes is in its own frame (mm), and how far along its x its
/// carriers stand from its origin (µm).
struct Case {
    tag: &'static str,
    kind: &'static str,
    post: [i64; 2],
    half: i64,
    /// What holds it when it is seated, and whether it starts there too (the frame's stand).
    holder: &'static str,
}

const FRAME: Case = Case {
    tag: "pgf",
    kind: "mars:rack_upright",
    post: [572, 0],
    half: 1_010_000,
    holder: "mars:frame_stand",
};
const TALL: Case = Case {
    tag: "pgt",
    kind: "mars:rack_upright_12ft",
    post: [572, 0],
    half: 1_060_000,
    holder: "mars:deck_bay",
};
const FLIGHT: Case = Case {
    tag: "pgs",
    kind: "mars:stair_flight",
    post: [0, 431],
    half: 1_350_000,
    holder: "mars:deck_bay",
};

/// How the crew ends its carry.
#[derive(Clone, Copy, Debug, PartialEq)]
enum End {
    /// `carry:set-down`, then a creator removes the part.
    Down,
    /// `part:put` at a point of the ground.
    Point,
    /// `part:put` in a holder's slot.
    Slot,
    /// No end: the crew carries it 8 m east straight over where it stood, as far as it gets.
    Over,
    /// The same 8 m east, from 8 m south of where it stood: a control, over ground nothing stood on.
    Elsewhere,
}

/// The world restarted from copies of its folder, in state `what`: the part's place read there once it rests.
#[allow(clippy::too_many_arguments)]
fn restarts(
    w: &Seeded,
    d: &Path,
    (what, at): (&str, &str),
    part: Option<(Id, [i64; 2])>,
    old: Place,
    walk_new: bool,
    wrong: &mut Vec<String>,
) {
    for (how, checkpoint) in [("log", false), ("checkpoint", true)] {
        let c = copied(w, d, &format!("{at}{}", &how[..1]), checkpoint);
        let records = |w: &Seeded| {
            let log = std::fs::read(w.dir.join("log")).unwrap();
            sim::log::recover(&log).unwrap().records.len()
        };
        let before = records(&c);
        let stood = bodies_logged(&c);
        let socket = d.join(format!("{at}{}s", &how[..1]));
        let (_served, said) = start(&c, &socket, checkpoint);
        let what = format!("{what}, restarted from a {how}");
        println!("  {what}: {said}; {before} records in the copied log");
        let want = if checkpoint {
            "restart: checkpoint Some("
        } else {
            "restart: checkpoint None"
        };
        assert!(said.starts_with(want), "{what}: {said}");
        let mut places = vec![old];
        if let Some((id, post)) = part {
            // A part still riding its crew is set down by the world: the new place is read once it rests.
            let t0 = Instant::now();
            let rests = |p: Option<Id>| p.is_some_and(|p| !kind_is(&c, p, "mars:carry_activity"));
            while !rests(where_is(&c, id).0) && t0.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(200));
            }
            let (parent, slot, is) = where_is(&c, id);
            println!(
                "  {what}: the part is in {parent:?}, slot {slot:?}, at ({}, {}, {}) mm, {} ms after the start",
                is.x / 1000,
                is.y / 1000,
                is.z / 1000,
                t0.elapsed().as_millis()
            );
            if !rests(parent) {
                wrong.push(format!("{what}: the part is still in the crew's hands"));
            } else if walk_new {
                places.push(("where it is", post_at(&c, id, post)));
            }
        }
        // Any row a start writes for a body it placed elsewhere is in the log by now: the start has been 2 s or more.
        std::thread::sleep(Duration::from_secs(2));
        for (k, (a, b)) in stood.iter().zip(bodies_logged(&c)).enumerate() {
            let moved = a.zip(b).map(|(a, b)| apart_mm(a, b));
            println!(
                "  {what}: Soul {}: logged at {a:?} before the start, {b:?} 2 s after, {moved:?} mm apart",
                k + 1
            );
        }
        let words = (logged(&c).iter())
            .flat_map(|p| p.effects.clone())
            .flat_map(|e| e.events.into_iter().flatten())
            .filter(|e| e.name.as_str().contains("placed") || e.name.as_str().contains("resume"))
            .map(|e| format!("{} {:?}", e.name.as_str(), e.fields))
            .collect::<Vec<_>>();
        println!("  {what}: what the log says was placed: {words:?}");
        for l in _served.lines.try_iter() {
            println!("  {what}: worldd said: {l}");
        }
        // The crew's bodies stay where they are, beside the part: a walk that ends neither near nor far says nothing.
        let mut soul = Prober { sequence: 5_000 };
        read_places(
            (&c, &socket),
            &what,
            &places,
            None,
            Some(&mut soul),
            (wrong, &mut Vec::new()),
        );
    }
}

fn kind_is(w: &Seeded, id: Id, plain: &str) -> bool {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    (t.handle(id).and_then(|h| t.node(h)))
        .is_some_and(|n| n.kind().as_str().starts_with(&format!("{plain}@")))
}

/// One scenario: the part placed at home, its crew takes it and carries it 8 m north (along z), then `end`. Every reading in each
/// state is printed, then what was wrong fails the test.
fn at_each_change(case: &Case, end: End) {
    let tag = format!("{}{}", case.tag, &format!("{end:?}")[..2]);
    let d = scratch(&tag);
    let (facts, _) = yard_world(&d);
    std::fs::write(d.join("entries/crate.json"), CRATE).unwrap();
    let w = seed_entries(&d, &facts, 3, (52, -20), Some(&d.join("entries")));
    let (creator_id, actor) = creator(0xa4);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let (live, said) = start(&w, &socket, true);
    println!(
        "{tag}: {}; {end:?}; the running world began: {said}",
        case.kind
    );
    let (_, rules) = served_copy(&w);
    let mut made = (0, 0);
    let mut edit = |ops: Vec<Op>| -> Got {
        let mut s = connect_socket(&socket);
        s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        loop {
            made.0 += 1;
            let bytes = edit_batch_intent(&w, actor, made.0, made.1, ops.clone());
            s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            s.write_all(&bytes).unwrap();
            let got = socket_answer(&mut s);
            made.1 = made.1.max(got.version);
            if got.reason != "edit.stale" {
                return got;
            }
        }
    };
    fn place(edit: &mut impl FnMut(Vec<Op>) -> Got, op: Op) -> Id {
        let got = edit(vec![op]);
        assert_eq!(got.kind, 1, "placed: {got:?}");
        got.names[&1]
    }
    let g = w.ground;
    // Carried along z, sideways to the frame's line: no carrier's way crosses where it stood ([`End::Over`]'s does).
    // The two places are in two squares.
    let (home, there) = (v3(48 * M, 0, -29 * M), v3(48 * M, 0, -37 * M));
    let stand = case.holder == "mars:frame_stand";
    let part = if stand {
        let s = place(
            &mut edit,
            on_ground(1, &w, full_kind(&rules, case.holder), home),
        );
        place(&mut edit, into(1, &rules, case.kind, s, 1))
    } else {
        place(
            &mut edit,
            on_ground(1, &w, full_kind(&rules, case.kind), home),
        )
    };
    let home = where_is(&w, part).2;
    // What holds it at its end, and the slot's number and place: a stand's first, a deck bay's first frame's.
    let slot = (end == End::Slot).then(|| {
        let at = if stand {
            v3(there.x, 0, there.z)
        } else {
            v3(there.x, 0, there.z + 1_448_000)
        };
        let holder = place(
            &mut edit,
            on_ground(1, &w, full_kind(&rules, case.holder), at),
        );
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let h = t.handle(holder).unwrap();
        let points = slot_points(t, h, t.handle(g).unwrap()).unwrap();
        let (n, p) = (points.into_iter())
            .min_by_key(|(_, p)| (p.x - there.x).abs() + (p.z - there.z).abs() + p.y.abs())
            .expect("the holder's slots");
        println!("  its slot {n} at {p:?}");
        (holder, n, p)
    });
    let to = slot.map_or(there, |(_, _, p)| v3(p.x, 0, p.z));
    println!("  the part's boxes: {:?}", boxes_on(&w, part));

    let (mut wrong, mut differs) = (Vec::new(), Vec::new());
    let mut soul = Prober { sequence: 0 };
    let mut shadow = Shadow::of(&w);
    let was: Place = ("where it was", post_at(&w, part, case.post));
    read_places(
        (&w, &socket),
        "placed",
        &[was],
        Some(&mut shadow),
        Some(&mut soul),
        (&mut wrong, &mut differs),
    );
    soul.read(&w, &socket, v3(56 * M, 0, -33 * M));

    let mut hands: Vec<Hand> = (w.souls[..2].iter())
        .map(|s| Hand::new(&socket, &w, *s))
        .collect();
    let ends = |p: Vec3| [v3(p.x + case.half, 0, p.z), v3(p.x - case.half, 0, p.z)];
    for (hand, p) in hands.iter_mut().zip(ends(home)) {
        hand.walk_to(g, p);
    }
    for (k, hand) in hands.iter_mut().enumerate() {
        let got = socket_end(&mut hand.s);
        println!(
            "  Soul {} to the part's end: {} {} {}",
            k + 1,
            got.kind,
            got.reason,
            got.detail
        );
        assert_eq!(got.kind, 1, "to the part's end: {got:?}");
    }
    let back = body_of(&w, w.souls[1]).to_value();
    let offer = BTreeMap::from([
        (1, pinned_activity(&w, "mars:carry_activity")),
        (2, Value::Text(Name::new("mars:front").unwrap())),
        (3, Value::Array(vec![back])),
    ]);
    let got = hands[0].act("activity:offer", g, offer);
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&w, &got.entries, "mars:carry_activity@");
    // One alone asks to take it, before the second joins.
    let alone = hands[0].act("part:take", crew, BTreeMap::from([(1, part.to_value())]));
    println!(
        "  one alone takes it: {} {} {}",
        alone.kind, alone.reason, alone.detail
    );
    assert_ne!(
        alone.kind, 1,
        "one alone takes it: this test's carry is a crew's"
    );
    let got = hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "accepted: {got:?}");
    let got = hands[0].act("part:take", crew, BTreeMap::from([(1, part.to_value())]));
    assert_eq!(got.kind, 1, "taken: {got:?}");
    assert_eq!(where_is(&w, part).0, Some(crew), "it rides its crew");
    shadow.advance(&w, part, crew, Way::None);
    read_places(
        (&w, &socket),
        "taken, at once",
        &[was],
        Some(&mut shadow),
        None,
        (&mut wrong, &mut differs),
    );
    still(&w, w.souls[1]);
    if end == End::Over {
        over(&w, &mut hands, crew, &mut shadow, home, case.half);
        return;
    }
    let [f, b] = ends(to);
    hands[0].send("eden:walk", g, heading_walk(f, b));
    let got = socket_end(&mut hands[0].s);
    assert_eq!(got.kind, 1, "carried: {got:?}");
    if end == End::Elsewhere {
        crew_settled(&w, crew);
        shadow.advance(&w, part, crew, Way::None);
        over(&w, &mut hands, crew, &mut shadow, to, case.half);
        return;
    }
    let node = crew_settled(&w, crew).2;
    println!(
        "  carried: the crew's node at ({}, {}) mm, sent to ({}, {})",
        node.x / 1000,
        node.z / 1000,
        to.x / 1000,
        to.z / 1000
    );
    shadow.advance(&w, part, crew, Way::None);
    read_places(
        (&w, &socket),
        "carried 8 m away",
        &[was],
        Some(&mut shadow),
        Some(&mut soul),
        (&mut wrong, &mut differs),
    );
    if end == End::Down {
        restarts(
            &w,
            &d,
            ("still carried", "a"),
            Some((part, case.post)),
            was,
            true,
            &mut wrong,
        );
    }

    // The carry's end.
    let got = match (end, slot) {
        (End::Down, _) => hands[0].act("carry:set-down", crew, BTreeMap::new()),
        (End::Slot, Some((holder, n, _))) => {
            let p = BTreeMap::from([(1, holder.to_value()), (2, Value::Uint(n))]);
            hands[0].act("part:put", crew, p)
        }
        _ => {
            let at = Value::Array(vec![int(to.x), int(0), int(to.z)]);
            hands[0].act(
                "part:put",
                crew,
                BTreeMap::from([(1, g.to_value()), (3, at)]),
            )
        }
    };
    println!("  {end:?}: {} {} {}", got.kind, got.reason, got.detail);
    assert_eq!(got.kind, 1, "{end:?}: {got:?}");
    let answered = Instant::now();
    while where_is(&w, part).0 == Some(crew) && answered.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(100));
    }
    let (parent, in_slot, at) = where_is(&w, part);
    println!(
        "  {end:?}: it is in {parent:?}, slot {in_slot:?}, at ({}, {}, {}) mm",
        at.x / 1000,
        at.y / 1000,
        at.z / 1000
    );
    assert_ne!(parent, Some(crew), "it is out of the crew's hands");
    let way = if end == End::Down {
        Way::None
    } else {
        Way::Put
    };
    shadow.advance(&w, part, crew, way);
    let is: Place = ("where it is", post_at(&w, part, case.post));
    let state = format!("after {end:?}");
    read_places(
        (&w, &socket),
        &format!("{state}, at once"),
        &[was, is],
        Some(&mut shadow),
        None,
        (&mut wrong, &mut differs),
    );
    println!(
        "  read {} ms after the answer",
        answered.elapsed().as_millis()
    );
    // The old place by a walk, with the crew still beside the new one (a walk can't come near that until they go).
    read_places(
        (&w, &socket),
        &format!("{state}, the crew still there"),
        &[was],
        Some(&mut shadow),
        Some(&mut soul),
        (&mut wrong, &mut differs),
    );
    println!(
        "  read {} ms after the answer",
        answered.elapsed().as_millis()
    );
    // A 12 ft frame in its bay is held until its beams are in, so its crew stays; any other crew leaves and goes.
    let held = end == End::Slot && !stand;
    if !held {
        for (k, hand) in hands.iter_mut().enumerate() {
            let got = hand.act("activity:leave", crew, BTreeMap::new());
            println!(
                "  Soul {} leaves: {} {} {}",
                k + 1,
                got.kind,
                got.reason,
                got.detail
            );
            let away = v3(to.x + 2 * M * k as i64, 0, to.z - 5 * M);
            hand.walk_to(g, away);
            let got = socket_end(&mut hand.s);
            println!(
                "  Soul {} walks off: {} {} {}",
                k + 1,
                got.kind,
                got.reason,
                got.detail
            );
        }
    }
    let places = if held { vec![was] } else { vec![was, is] };
    read_places(
        (&w, &socket),
        &state,
        &places,
        Some(&mut shadow),
        Some(&mut soul),
        (&mut wrong, &mut differs),
    );
    println!(
        "  read {} ms after the answer",
        answered.elapsed().as_millis()
    );
    restarts(
        &w,
        &d,
        (&state, "b"),
        Some((part, case.post)),
        was,
        !held,
        &mut wrong,
    );
    // Both places' squares cut again in the running world: a crate 2.5 m from each, in its square.
    for (name, p) in [was, is] {
        let beside = [-2_500_000, 2_500_000]
            .map(|dz| v3(p.x, 0, p.z + dz))
            .into_iter()
            .find(|c| square(*c) == square(p))
            .expect("a place for the crate in the same square");
        let op = on_ground(1, &w, full_kind(&rules, "yard:crate"), beside);
        let id = place(&mut edit, op);
        shadow.advance(&w, id, crew, Way::Edit);
        let cut = soul.read(&w, &socket, beside);
        println!(
            "  a crate at ({}, {}) mm: square {:?}; {name}: square {:?}; the crate's middle holds a body: {cut:?}",
            beside.x / 1000,
            beside.z / 1000,
            square(beside),
            square(p)
        );
        assert_eq!(
            cut,
            Some(false),
            "the square {:?} was cut again with the crate in it",
            square(p)
        );
    }
    read_places(
        (&w, &socket),
        &format!("{state}, both squares cut again live"),
        &places,
        Some(&mut shadow),
        Some(&mut soul),
        (&mut wrong, &mut differs),
    );
    println!(
        "  read {} ms after the answer",
        answered.elapsed().as_millis()
    );
    if end == End::Down {
        let got = edit(vec![Op::Remove {
            node: Ref::Node(part),
        }]);
        println!(
            "  a creator removes it: {} {} {}",
            got.kind, got.reason, got.detail
        );
        assert_eq!(got.kind, 1, "removed: {got:?}");
        shadow.advance(&w, part, crew, Way::Edit);
        read_places(
            (&w, &socket),
            "removed",
            &[was, ("where it was set down", is.1)],
            Some(&mut shadow),
            Some(&mut soul),
            (&mut wrong, &mut differs),
        );
        restarts(&w, &d, ("removed", "c"), None, was, false, &mut wrong);
    }
    drop(hands);
    drop(live);
    println!("{tag}: the copied ground and the running world differ: {differs:#?}");
    assert!(
        wrong.is_empty() && differs.is_empty(),
        "{} {end:?}: {} places where the running world's ground is not its tree's:\n{}\nthe copied ground differs from the running world at:\n{}",
        case.kind,
        wrong.len(),
        wrong.join("\n"),
        differs.join("\n")
    );
}

/// The crew's front leads it 8 m east from `from`. First, which points (10 mm apart) of the back's straight way there
/// hold a body, in the copied walkers' ground and in the ground built whole. Then the walk must end done. Its refusal's
/// next is only printed: it is the client's `carry to`, which this test doesn't have.
fn over(w: &Seeded, hands: &mut [Hand], crew: Id, shadow: &mut Shadow, from: Vec3, half: i64) {
    let feet = body_at(w, body_of(w, w.souls[1]));
    let (copy, rules) = served_copy(w);
    let mut whole = committed_town(&copy, rules, w.ground);
    for (name, town) in [
        ("the copied walkers' ground", &mut shadow.town),
        ("the ground built whole", &mut whole),
    ] {
        let off: Vec<i64> = (0..=800)
            .map(|k| feet.x + k * 10_000)
            .filter(|x| !holds(town, w.ground, v3(*x, 0, feet.z)))
            .map(|x| x / 1000)
            .collect();
        // Each run of points as its first and last, x in mm.
        let mut runs: Vec<[i64; 2]> = Vec::new();
        for x in off {
            match runs.last_mut() {
                Some(r) if x - r[1] <= 10 => r[1] = x,
                _ => runs.push([x, x]),
            }
        }
        println!(
            "  the back's way, x from {} mm east 8 m at z {} mm: {name} holds nobody at x {runs:?}",
            feet.x / 1000,
            feet.z / 1000
        );
    }
    let to = v3(from.x + 8 * M, 0, from.z);
    let walk = heading_walk(v3(to.x + half, 0, to.z), v3(to.x - half, 0, to.z));
    hands[0].send("eden:walk", w.ground, walk);
    let got = socket_end(&mut hands[0].s);
    println!(
        "  carried 8 m east from ({}, {}) mm: {} {} {}; the crew's node: {:?}; the back was logged at {:?} then",
        from.x / 1000,
        from.z / 1000,
        got.kind,
        got.reason,
        got.detail,
        crew_settled(w, crew).2,
        body_at(w, body_of(w, w.souls[1]))
    );
    assert_eq!(got.kind, 1, "carried 8 m east: {got:?}");
}

/// Shows: whether a crew can carry a frame over where it stood. One start at b3d32386b was held up there.
#[test]
fn a_crew_carries_a_frame_over_where_it_stood() {
    at_each_change(&FRAME, End::Over);
}

/// The same carry where nothing stood: a control.
#[test]
fn a_crew_carries_a_frame_the_same_way_where_nothing_stood() {
    at_each_change(&FRAME, End::Elsewhere);
}

/// Shows: what the ground does when a crew takes a frame from a stand, carries it, sets it down, and a creator removes
/// it. Expected on main, by reading: fails. Its old place stays cut until the world restarts, and nothing is cut where
/// it is set down.
#[test]
fn a_frame_taken_set_down_and_removed_is_in_the_ground_where_it_is_alone() {
    at_each_change(&FRAME, End::Down);
}

/// The same for a put at a point of the ground. Expected on main, by reading: fails, the stand's place still cut.
#[test]
fn a_frame_taken_and_put_at_a_point_is_in_the_ground_where_it_is_alone() {
    at_each_change(&FRAME, End::Point);
}

/// The same for a put in another stand's slot. Expected on main, by reading: fails, the first stand's place still cut.
#[test]
fn a_frame_taken_and_seated_is_in_the_ground_where_it_is_alone() {
    at_each_change(&FRAME, End::Slot);
}

/// The same for a 12 ft frame that stood on the ground.
#[test]
fn a_12ft_frame_taken_set_down_and_removed_is_in_the_ground_where_it_is_alone() {
    at_each_change(&TALL, End::Down);
}

#[test]
fn a_12ft_frame_taken_and_put_at_a_point_is_in_the_ground_where_it_is_alone() {
    at_each_change(&TALL, End::Point);
}

/// Expected on main, by reading: a frame with ladders has the whole ground built again at its seating.
#[test]
fn a_12ft_frame_taken_and_seated_is_in_the_ground_where_it_is_alone() {
    at_each_change(&TALL, End::Slot);
}

/// The same for a stair flight that stood on the ground (its seating needs a built deck bay: not here).
#[test]
fn a_stair_flight_taken_set_down_and_removed_is_in_the_ground_where_it_is_alone() {
    at_each_change(&FLIGHT, End::Down);
}

#[test]
fn a_stair_flight_taken_and_put_at_a_point_is_in_the_ground_where_it_is_alone() {
    at_each_change(&FLIGHT, End::Point);
}
