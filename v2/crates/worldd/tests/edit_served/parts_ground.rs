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
//! **The yard has no terrain, so its ground covers only the squares round its things.** A crate placed first and never
//! touched ([`ANCHOR`]) keeps ground under every place read, whatever is taken. Each reading also reads [`CONTROLS`],
//! one in each place's square, where nothing ever stands: each must hold a body by every reading, or the test stops
//! there and says nothing. Before the part is placed, the very point its box will cut must hold a body too, built whole
//! and by a walk: its square keeps its floor without it.
//!
//! Each restart is of a copy of the world's folder, taken while it runs, so the running world is never stopped and
//! nothing is taken away from it: from the log alone (no checkpoint is copied), and from its newest checkpoint and the
//! log after it. A restart's walk is made once the part has come to rest, as a carry is not stored.
use super::*;
use replica::apply::Replica;
use replica::effects::{Body, Change, Part as LogPart, TransferRec};
use replica::tree::Tree;
use replica::world_model::plain;
use sim::ground::scene::{Scene, slot_points};
use sim::walk::town::{Fresh, Town};
use std::fmt::Write as _;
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

/// Where the crate stands that keeps the ground there (x and z, µm), and where nothing ever stands.
const ANCHOR: [i64; 2] = [40 * M, -46 * M];
const CONTROLS: [Place; 2] = [
    (
        "control in the square it was in",
        Vec3 {
            x: 52 * M,
            y: 0,
            z: -40 * M,
        },
    ),
    (
        "control in the square it goes to",
        Vec3 {
            x: 52 * M,
            y: 0,
            z: -31 * M,
        },
    ),
];
/// Where Soul 3 waits, off every line.
const WAITS: Vec3 = Vec3 {
    x: 52 * M,
    y: 0,
    z: -45 * M,
};

/// The middle of the box at `post` (mm, its own x and z) of part `id`, on the open ground.
fn post_at(w: &Seeded, id: Id, [x, z]: [i64; 2]) -> Vec3 {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x_to = xform_to(t, t.handle(id).unwrap(), t.handle(w.ground).unwrap()).unwrap();
    let p = x_to.point(Vec3::new(x * 1000, 0, z * 1000)).unwrap();
    v3(p.x, 0, p.z)
}

/// Where every Soul's body is in the running world now, by its live sync (none for a Soul with no body yet): whether it
/// moves, and how far it is from `p` (mm). The world seeds no other bodies.
fn bodies_now(w: &Seeded, socket: &Path, p: Vec3) -> Vec<String> {
    let ids: Vec<(usize, Option<Id>)> = {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        (w.souls.iter().enumerate())
            .map(|(k, s)| {
                let body = (t.links_at(*s).iter())
                    .filter(|e| t.ty(e).as_str() == "souls:body-of")
                    .find_map(|e| Some(t.link(e.link)?.1[0]));
                (k + 1, body)
            })
            .collect()
    };
    let known: Vec<Id> = ids.iter().filter_map(|(_, b)| *b).collect();
    let seen = live(socket, &known);
    (ids.iter())
        .map(|(n, b)| match b.and_then(|b| seen.get(&b)) {
            Some((at, moves)) => format!(
                "Soul {n} ({}, {}) mm, moving {moves}, {} mm off",
                at.x / 1000,
                at.z / 1000,
                apart_mm(*at, p)
            ),
            None => format!("Soul {n}: no body by the live sync"),
        })
        .collect()
}

/// Soul 3, which reads the running world's ground by walking.
struct Prober {
    sequence: u64,
}

impl Prober {
    /// Whether the world's ground holds a body at `p`, by Soul 3's walk there; none when its end says neither.
    fn read(&mut self, w: &Seeded, socket: &Path, p: Vec3) -> Option<bool> {
        let soul = w.souls[2];
        println!(
            "      BODIES by the live sync, before this walk: {:?}",
            bodies_now(w, socket, p)
        );
        let mut hand = Hand::new(socket, w, soul);
        hand.sequence = self.sequence;
        hand.walk_to(w.ground, p);
        let got = socket_end(&mut hand.s);
        self.sequence = hand.sequence;
        let body = body_of(w, soul);
        let (at, said) = (at_rest(w, socket, &[body])[0], walk_ended_off(w, body));
        if body_at(w, body) != at {
            readers(w, socket, body, p, "body_at differs");
        }
        let off = apart_mm(at, p);
        println!(
            "      Soul 3's walk there: {} {} {}; its feet at rest are {off} mm off ({} , {} mm); the world says {said:?} mm",
            got.kind,
            got.reason,
            got.detail,
            at.x / 1000,
            at.z / 1000
        );
        // The reader's check on a known case: the engine measured field 7 from its own place for this body.
        if got.kind == 1 {
            let mm = said.expect("NO RESULT: a done walk's end says how far off it was");
            assert!(
                (off - mm as i64).abs() <= 1,
                "NO RESULT: the checked reader has it {off} mm off, the engine {mm} mm"
            );
        }
        println!(
            "      BODIES by the live sync, after it: {:?}",
            bodies_now(w, socket, p)
        );
        match (got.kind, got.reason.as_str(), off) {
            (2, "walk.no-ground-there" | "walk.stopped-short", _) => Some(false),
            (1, _, 300..) => Some(false),
            (1, _, 0..=200) => Some(true),
            _ => None,
        }
    }
}

/// Where each Soul's body was by its last row in the log ([`last_row`]), by Soul, µm.
fn bodies_logged(w: &Seeded) -> Vec<Option<Vec3>> {
    (w.souls.iter())
        .map(|s| Some(last_row(w, body_of(w, *s))))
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
    let mut all = CONTROLS.to_vec();
    all.extend_from_slice(places);
    for (name, p) in &all {
        let built = holds(&mut whole, w.ground, *p);
        let control = CONTROLS.iter().any(|c| c.0 == *name);
        assert!(
            built || !control,
            "NO RESULT: {what}: the {name} holds nobody, built whole"
        );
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
        assert!(
            copied != Some(false) || !control,
            "NO RESULT: {what}: the {name} holds nobody in the copied ground"
        );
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
        assert!(
            walked == Some(true) || !control,
            "NO RESULT: {what}: the {name} isn't reached by a walk: {walked:?}"
        );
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
pub(super) fn copied(w: &Seeded, d: &Path, name: &str, checkpoints: bool) -> Seeded {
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
    half: 1_350_000, // for its carry only: its carriers take it at the client's grips
    holder: "mars:deck_bay",
};

/// Where Soul 3's feet must be at rest, by the checked reader, before it is sent out of a set-down post. Two kinds of
/// start, reported apart.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Feet {
    /// Inside a box the world's tree has: sent 20 mm past the post's middle, along its own way.
    InBox,
    /// In the post's cut, outside the box: in no box, at a point the whole build holds nobody at. Sent 100 mm short of
    /// the post's middle, along its own way, so a walk up to 40 mm short ends 100 to 140 mm from it.
    InCut,
}

/// A way out for a crew held up over where its part stood.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Out {
    /// Back the way they came, 3 m west.
    Back,
    /// Round where it stood: 3 m south, 8 m east, then onto the line they were held up on.
    Round,
    /// `carry:set-down`. Its answer and where it leaves everyone only: it isn't safe across a restart (#5612).
    Down,
    /// Both leave, which has the world set the part down: the same holds.
    Leave,
}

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
    /// The client's own `carry to` 8 m east over where it stood, sent by the crew's first or second, and each refusal's
    /// named next followed by the point it names first (0) or second (1).
    Next(usize, usize),
    /// Carried 8 m, the world restarted (from a checkpoint, or else its log) so that it sets the part down, and Soul 3
    /// sent into its post; then, after another restart if asked, Soul 3 sent 1 m out ([`inside`]).
    Inside {
        checkpoint: bool,
        again: bool,
        at: Feet,
    },
    /// Carried 8 m and set down by the crew, which leaves and goes; no restart. Then Soul 3 is sent into its post and 1 m
    /// out, or (`lasts`) both places are read at [`TIMES`].
    Live { lasts: bool, at: Feet },
    /// One 8 m carry east over where it stood, by the same walk: from where the take leaves the two, either side of it
    /// (`one_side` false, no carry first), or both west of it. The number only makes each start its own. `first`: either
    /// side of it, after three carries as long as the one-sided start's.
    From { one_side: bool, first: bool, n: u8 },
    /// As `Down` up to its carry. A crew held up there follows the named next by the client's own `carry to`
    /// ([`held_up_next`]).
    HeldNext,
    /// Seated in another stand's slot, in another square; its crew gone, each old post read by Soul 3's walks from both
    /// sides with a control beside them, before any restart and after one from the log and one from a checkpoint.
    SeatedElsewhere,
    /// Every walk of the crew's the client's own: each from about 2.5 m off by `carry grip`, then `carry to` 8 m east.
    Client,
    /// Held up as in [`End::Next`], then one way out that the refusal may not name ([`way_out`]), from its own start.
    Out(Out),
    /// One crew carries it 12 m east twice, along two lines 8 m apart: where nothing stood, then over where it stood.
    Same,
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
        let ids: Vec<Id> = c.souls.iter().map(|s| body_of(&c, *s)).collect();
        println!(
            "  {what}: the restarted world's live sync has them at {:?}",
            live(&socket, &ids)
        );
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

/// One scenario: the part placed at home, its crew takes it and carries it 8 m south (along z), then `end`. Every reading in each
/// state is printed, then what was wrong fails the test.
fn at_each_change(case: &Case, end: End) {
    let tag = format!(
        "{}{}",
        case.tag,
        format!("{end:?}")
            .replace(['(', ')', ',', ' ', '{', '}', ':'], "")
            .replace("checkpoint", "c")
            .replace("again", "a")
            .replace("lasts", "l")
            .replace("one_side", "o")
            .replace("first", "f")
    );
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
    let (home, there) = (v3(48 * M, 0, -36 * M), v3(48 * M, 0, -28 * M));
    let anchor = v3(ANCHOR[0], 0, ANCHOR[1]);
    place(
        &mut edit,
        on_ground(1, &w, full_kind(&rules, "yard:crate"), anchor),
    );
    let stand = case.holder == "mars:frame_stand";
    // Nothing placed but the crate: where the part's box will be holds a body, and the crate is far from all of it.
    let (px, pz) = (case.post[0] * 1000, case.post[1] * 1000);
    let in_stand = if stand { 150_000 } else { 0 };
    let expected = v3(home.x + px, 0, home.z + pz - in_stand);
    for p in [
        home,
        there,
        v3(home.x - 5 * M, 0, home.z),
        CONTROLS[0].1,
        CONTROLS[1].1,
        WAITS,
    ] {
        assert!(
            apart_mm(p, anchor) >= 5_000,
            "the crate is {} mm from {p:?}",
            apart_mm(p, anchor)
        );
    }
    assert_eq!(
        square(expected),
        square(CONTROLS[0].1),
        "the control's square"
    );
    assert_eq!(square(there), square(CONTROLS[1].1), "the control's square");
    let mut soul = Prober { sequence: 0 };
    let mut none = (Vec::new(), Vec::new());
    read_places(
        (&w, &socket),
        "before the part is placed",
        &[("where its box will be", expected)],
        None,
        Some(&mut soul),
        (&mut none.0, &mut none.1),
    );
    assert!(
        none.0.is_empty(),
        "NO RESULT: its square has no floor without it: {:?}",
        none.0
    );
    {
        let (copy, rules) = served_copy(&w);
        let mut whole = committed_town(&copy, rules, w.ground);
        assert!(
            holds(&mut whole, w.ground, expected),
            "NO RESULT: no floor there without it, built whole"
        );
    }
    assert_eq!(
        soul.read(&w, &socket, WAITS),
        Some(true),
        "Soul 3 waits off every line"
    );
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
    let slot = matches!(end, End::Slot | End::SeatedElsewhere).then(|| {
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
    let mut shadow = Shadow::of(&w);
    let was: Place = ("where it was", post_at(&w, part, case.post));
    assert_eq!(was.1, expected, "its box is where the floor was read");
    read_places(
        (&w, &socket),
        "placed",
        &[was],
        Some(&mut shadow),
        Some(&mut soul),
        (&mut wrong, &mut differs),
    );
    assert_eq!(
        soul.read(&w, &socket, WAITS),
        Some(true),
        "Soul 3 waits off every line"
    );

    let mut hands: Vec<Hand> = (w.souls[..2].iter())
        .map(|s| Hand::new(&socket, &w, *s))
        .collect();
    let ends = |p: Vec3| [v3(p.x + case.half, 0, p.z), v3(p.x - case.half, 0, p.z)];
    // A stair flight's too: the carrier sent past its west end was refused (run; no cause shown).
    if end == End::Client || case.tag == FLIGHT.tag {
        // Somewhere near first, not at its ends: a Soul has a body only once it has walked. Then the client's `carry grip`.
        for (hand, p) in hands.iter_mut().zip([
            v3(home.x + 2_400_000, 0, home.z - 900_000),
            v3(home.x - 2_300_000, 0, home.z + 1_100_000),
        ]) {
            hand.walk_to(g, p);
            let got = socket_end(&mut hand.s);
            assert_eq!(got.kind, 1, "near the stand: {got:?}");
        }
        let ids = [0, 1].map(|k| body_of(&w, w.souls[k]));
        at_rest(&w, &socket, &ids);
        let grips = ["front", "back"].map(|which| {
            let req = format!(
                r#"{{"kind":"carry","do":"grip","thing":"{}","end":"{which}"}}"#,
                full(part)
            );
            let me = ids[usize::from(which == "back")];
            client_walks(&w, part, (ids[0], ids[1]), me, part, &req, true).0
        });
        println!("  the client's walks to its grips: {grips:?}");
        for (hand, walks) in hands.iter_mut().zip(&grips) {
            assert_eq!(walks.len(), 1, "one walk to a grip: {walks:?}");
            hand.send("eden:walk", g, walks[0].clone());
        }
    } else {
        for (hand, p) in hands.iter_mut().zip(ends(home)) {
            hand.walk_to(g, p);
        }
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
        let body = body_of(&w, w.souls[k]);
        println!(
            "    at rest at {:?}; its end's field 7: {:?}",
            at_rest(&w, &socket, &[body])[0],
            walk_ended_off(&w, body)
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
    at_rest(
        &w,
        &socket,
        &[body_of(&w, w.souls[0]), body_of(&w, w.souls[1])],
    );
    if let End::From {
        one_side, first, ..
    } = end
    {
        assert_eq!(
            (home.x, home.z),
            (OLD.x, OLD.z),
            "where by_old_posts takes the frame to have stood"
        );
        // The test takes it by its two ends, so its crew starts either side of it; that a take has to isn't shown. To
        // have both west of it the crew must carry it round first: 8 m south, 4 m west, 8 m north, clear of where it stood. The other start has no carry before its own.
        assert!(!(one_side && first), "two kinds of start at once");
        // `first`: three carries of the same lengths (8, 4 and 8 m), by a triangle back to where the take left the two:
        // 2 m west and 7.746 m south, 4 m east, and back. By arithmetic neither carrier comes into the old cuts.
        let legs: Vec<Vec3> = if one_side {
            vec![(0, 8 * M), (-4 * M, 8 * M), (-4 * M, 0)]
        } else if first {
            vec![(-2 * M, 7_745_967), (2 * M, 7_745_967), (0, 0)]
        } else {
            Vec::new()
        }
        .into_iter()
        .map(|(x, z)| v3(home.x + x, 0, home.z + z))
        .collect();
        for (k, p) in legs.iter().enumerate() {
            let [f, b] = ends(*p);
            let mark = all_parts(&w).len();
            hands[0].send("eden:walk", g, heading_walk(f, b));
            let got = socket_end(&mut hands[0].s);
            println!(
                "  carried before its start, leg {}: {} {} {}",
                k + 1,
                got.kind,
                got.reason,
                got.detail
            );
            assert_eq!(got.kind, 1, "NO RESULT: not brought to its start: {got:?}");
            carried_ways(&w, mark, &format!("before its start, leg {}", k + 1));
        }
        if !legs.is_empty() {
            shadow.advance(&w, part, crew, Way::None);
        }
        let begin = legs.last().copied().unwrap_or(home);
        let at = carriers(&w, &mut shadow, crew, "START", 8 * M);
        println!(
            "  START: {}; span {} mm; off its line (z, mm): front {}, back {}; east of the old middle (x, mm): front {}, back {}",
            match (one_side, first) {
                (true, _) => "both west of where it stood, after 3 carries round it",
                (_, true) => "either side of where it stood, after 3 carries as long",
                _ => "either side of where it stood, no carry first",
            },
            apart_mm(at[0], at[1]),
            (at[0].z - OLD.z) / 1000,
            (at[1].z - OLD.z) / 1000,
            (at[0].x - OLD.x) / 1000,
            (at[1].x - OLD.x) / 1000
        );
        if first {
            assert!(
                at[0].x - OLD.x >= 950_000 && OLD.x - at[1].x >= 950_000,
                "NO RESULT: the two aren't either side of where it stood: {at:?}"
            );
        }
        println!(
            "      BODIES by the live sync, before the carry: {:?}",
            bodies_now(&w, &socket, OLD)
        );
        let got = lead_east(&w, &mut hands, begin, 8 * M, case.half);
        carriers(&w, &mut shadow, crew, "END", 2 * M);
        println!(
            "      BODIES by the live sync, after the carry: {:?}",
            bodies_now(&w, &socket, OLD)
        );
        println!(
            "  RESULT one_side {one_side}: {} {} {}",
            got.kind, got.reason, got.detail
        );
        assert_eq!(got.kind, 1, "carried 8 m east over where it stood: {got:?}");
        return;
    }
    if end == End::Over {
        over(&w, &mut hands, crew, &mut shadow, home, case.half);
        return;
    }
    if let End::Next(sender, point) = end {
        follow(
            (&w, &mut shadow),
            &mut hands,
            (crew, part),
            (home, case.half),
            (sender, point),
        );
        return;
    }
    if end == End::Client {
        let goal = format!(
            "{:.3},{:.3}",
            (home.x + 8 * M) as f64 / 1e6,
            home.z as f64 / 1e6
        );
        let at = carriers(&w, &mut shadow, crew, "taken by carry grip, before", 8 * M);
        println!(
            "  START by the client's own grips: front {} mm and back {} mm east of the old frame's middle, {} and {} mm off its line; span {} mm",
            (at[0].x - OLD.x) / 1000,
            (at[1].x - OLD.x) / 1000,
            (at[0].z - OLD.z) / 1000,
            (at[1].z - OLD.z) / 1000,
            apart_mm(at[0], at[1])
        );
        let got = carry_to((&w, crew, part), &mut hands, 0, &goal);
        carriers(&w, &mut shadow, crew, "after the client's carry to", 2 * M);
        assert_eq!(got.kind, 1, "the client's carry to {goal}: {got:?}");
        return;
    }
    if let End::Out(out) = end {
        way_out(
            (&w, &mut shadow),
            &mut hands,
            (crew, part),
            (home, case.half),
            out,
        );
        return;
    }
    if end == End::Same {
        let walk = (&w, socket.as_path(), crew, case);
        same_crew(walk, &mut hands, &mut shadow, &mut soul, part, home);
        return;
    }
    let [f, b] = ends(to);
    hands[0].send("eden:walk", g, heading_walk(f, b));
    let got = socket_end(&mut hands[0].s);
    if end == End::HeldNext {
        held_up_next((&w, d.as_path()), &mut hands, (crew, part), to, &got);
        return;
    }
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
    if end == End::SeatedElsewhere {
        let (holder, n, _) = slot.unwrap();
        let p = BTreeMap::from([(1, holder.to_value()), (2, Value::Uint(n))]);
        let got = hands[0].act("part:put", crew, p);
        assert_eq!(got.kind, 1, "seated in the other stand: {got:?}");
        let (parent, in_slot, at) = where_is(&w, part);
        println!(
            "  seated elsewhere: in {parent:?}, slot {in_slot:?}, at {at:?}; its old place's square {:?}, its new one's {:?}",
            square(home),
            square(at)
        );
        assert_eq!(
            (parent, in_slot),
            (Some(holder), Some(n)),
            "in the other stand's slot"
        );
        assert_ne!(square(home), square(at), "in another square");
        shadow.advance(&w, part, crew, Way::Put);
        for (k, hand) in hands.iter_mut().enumerate() {
            let got = hand.act("activity:leave", crew, BTreeMap::new());
            assert_eq!(got.kind, 1, "Soul {} leaves: {got:?}", k + 1);
            hand.walk_to(g, v3(56 * M + 2 * M * k as i64, 0, -30 * M));
            let got = socket_end(&mut hand.s);
            assert_eq!(got.kind, 1, "Soul {} walks off: {got:?}", k + 1);
        }
        let mut open = vec![(
            "before any restart",
            old_posts(
                (&w, &socket),
                "seated elsewhere, before any restart",
                (case, home),
                Some(&mut shadow),
                &mut soul,
                &mut differs,
            ),
        )];
        println!("  the copy and the running world differ: {differs:#?}");
        for (name, checkpoint) in [("log", false), ("checkpoint", true)] {
            let c = copied(&w, &d, &format!("e{}", &name[..1]), checkpoint);
            let s = d.join(format!("e{}s", &name[..1]));
            let (_served, said) = start(&c, &s, checkpoint);
            println!("  seated elsewhere, restarted from a {name}: {said}");
            let want = if checkpoint {
                "restart: checkpoint Some("
            } else {
                "restart: checkpoint None"
            };
            assert!(said.starts_with(want), "{name}: {said}");
            let mut soul = Prober { sequence: 5_000 };
            open.push((
                name,
                old_posts(
                    (&c, &s),
                    &format!("seated elsewhere, restarted from a {name}"),
                    (case, home),
                    None,
                    &mut soul,
                    &mut differs,
                ),
            ));
        }
        println!("  every old post, by walk: {open:#?}");
        assert!(
            open.iter()
                .all(|(_, posts)| posts.iter().all(|(_, held)| *held == Some(true))),
            "an old post's ground isn't open: {open:#?}"
        );
        return;
    }
    if let End::Live { lasts, at: feet } = end {
        let got = hands[0].act("carry:set-down", crew, BTreeMap::new());
        let answered = Instant::now();
        assert_eq!(got.kind, 1, "set down: {got:?}");
        while where_is(&w, part).0 == Some(crew) {
            assert!(
                answered.elapsed() < Duration::from_secs(10),
                "NO RESULT: not set down"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        for (k, hand) in hands.iter_mut().enumerate() {
            let got = hand.act("activity:leave", crew, BTreeMap::new());
            assert_eq!(got.kind, 1, "Soul {} leaves: {got:?}", k + 1);
            hand.walk_to(g, v3(to.x + 2 * M * k as i64, 0, to.z - 5 * M));
            let got = socket_end(&mut hand.s);
            assert_eq!(got.kind, 1, "Soul {} walks off: {got:?}", k + 1);
        }
        shadow.advance(&w, part, crew, Way::None);
        let at = post_at(&w, part, case.post);
        if !lasts {
            let body = into_post((&w, &socket), &mut soul, at, feet);
            let out = walk_out(&w, &socket, body, &mut soul);
            println!(
                "  souls:restarted on Soul 3's body: {:?}",
                restarted_events(&w, body)
            );
            assert_eq!(out, Ok(()), "live, with no restart");
            return;
        }
        for due in TIMES {
            std::thread::sleep(due.saturating_sub(answered.elapsed()));
            let began = answered.elapsed().as_millis();
            read_places(
                (&w, &socket),
                &format!(
                    "live, set for {} s after the set-down's answer",
                    due.as_secs()
                ),
                &[was, ("where it is", at)],
                Some(&mut shadow),
                Some(&mut soul),
                (&mut wrong, &mut differs),
            );
            println!(
                "  TIMED, set for {} s: read from {began} to {} ms after the answer; no edit and no restart",
                due.as_secs(),
                answered.elapsed().as_millis()
            );
        }
        println!("  the copy and the running world differ: {differs:#?}");
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
        return;
    }
    if let End::Inside {
        checkpoint,
        again,
        at: feet,
    } = end
    {
        drop(hands);
        inside((&w, &d), part, case.post, (checkpoint, again), feet);
        return;
    }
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

/// Where both carriers are at rest ([`at_rest`]: the live sync and every log row agree), with the crew's node by the live
/// sync; and where the copied walkers' ground and the ground built whole hold nobody along each one's straight way
/// `far` µm east (points 10 mm apart). Neither of those two is the running engine's ground.
fn carriers(w: &Seeded, shadow: &mut Shadow, crew: Id, name: &str, far: i64) -> [Vec3; 2] {
    let socket = w.dir.parent().unwrap().join("s");
    let ids = [0, 1].map(|k| body_of(w, w.souls[k]));
    let rest = at_rest(w, &socket, &ids);
    let at = [rest[0], rest[1]];
    println!(
        "  {name}: at rest: front {:?}, back {:?}; the crew's node by the live sync {:?}",
        at[0],
        at[1],
        live(&socket, &[crew]).get(&crew)
    );
    let (copy, rules) = served_copy(w);
    let mut whole = committed_town(&copy, rules, w.ground);
    for (which, feet) in [("front", at[0]), ("back", at[1])] {
        for (ground, town) in [
            ("the copied walkers' ground", &mut shadow.town),
            ("the ground built whole", &mut whole),
        ] {
            let mut runs: Vec<[i64; 2]> = Vec::new();
            for x in (0..=far / 10_000).map(|k| feet.x + k * 10_000) {
                if holds(town, w.ground, v3(x, 0, feet.z)) {
                    continue;
                }
                match runs.last_mut() {
                    Some(r) if x / 1000 - r[1] <= 11 => r[1] = x / 1000,
                    _ => runs.push([x / 1000, x / 1000]),
                }
            }
            println!(
                "    {name}: the {which}'s way east from x {} at z {} mm: {ground} holds nobody at x {runs:?}",
                feet.x / 1000,
                feet.z / 1000
            );
        }
    }
    at
}

/// Where the frame tests' frame stands in its stand, its middle on the plan (µm).
const OLD: Vec3 = Vec3 {
    x: 48 * M,
    y: 0,
    z: -36_150_000,
};
/// How far a body's middle is kept from a box by the walkers' ground, µm (its radius, 60 mm and the cut's 1 mm).
const KEPT: i64 = 341_000;

/// How `rows` pass each of the old frame's two posts ([`OLD`], 76 mm square, 572 mm either side): the nearest row to
/// its box, how many rows are within the cut it had ([`KEPT`]), and, where two rows in order are either side of its x,
/// their z from the frame's line (mm, + south). What a body does between two rows isn't read.
fn by_old_posts(rows: &[Vec3]) -> String {
    let mut out = String::new();
    for (name, x) in [("west", OLD.x - 572_000), ("east", OLD.x + 572_000)] {
        let off = |p: &Vec3| {
            let dx = ((p.x - x).abs() - 38_000).max(0);
            let dz = ((p.z - OLD.z).abs() - 38_000).max(0);
            (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt() as i64
        };
        let nearest = rows.iter().map(off).min().map(|um| um / 1000);
        let inside = rows.iter().filter(|p| off(p) < KEPT).count();
        let passes: Vec<[i64; 2]> = (rows.windows(2))
            .filter(|p| (p[0].x < x) != (p[1].x < x))
            .map(|p| [(p[0].z - OLD.z) / 1000, (p[1].z - OLD.z) / 1000])
            .collect();
        let _ = write!(
            out,
            "{name} post: nearest row {nearest:?} mm from its box, {inside} rows in its old cut, passed at z off its line {passes:?}; "
        );
    }
    out
}

/// Both carriers' ways since part `mark` of the log, by every row, once they are at rest: how many rows, how long, how
/// far each went either side of the z it began at, and every row itself (mm). Straight lines between rows aren't read.
fn carried_ways(w: &Seeded, mark: usize, what: &str) {
    let ids = [0, 1].map(|k| body_of(w, w.souls[k]));
    at_rest(w, &w.dir.parent().unwrap().join("s"), &ids);
    for (which, body) in ["front", "back"].into_iter().zip(ids) {
        let rows = way(w, body, mark);
        let z0 = rows.first().map_or(0, |p| p.z);
        let aside = |sign: i64| rows.iter().map(|p| sign * (p.z - z0) / 1000).max();
        println!(
            "    WAY of the {which}, {what}: {} rows, {} mm long, at most {:?} mm south and {:?} mm north of its first z; all of it (mm): {:?}",
            rows.len(),
            rows.windows(2).map(|p| apart_mm(p[0], p[1])).sum::<i64>(),
            aside(1),
            aside(-1),
            rows.iter()
                .map(|p| [p.x / 1000, p.z / 1000])
                .collect::<Vec<_>>()
        );
        println!(
            "    WAY of the {which}, {what}, by the old frame's posts: {}",
            by_old_posts(&rows)
        );
    }
}

/// The crew's front leads it `far` µm east from `from`, kept turned as it is: its answer.
fn lead_east(w: &Seeded, hands: &mut [Hand], from: Vec3, far: i64, half: i64) -> Got {
    let to = v3(from.x + far, 0, from.z);
    let walk = heading_walk(v3(to.x + half, 0, to.z), v3(to.x - half, 0, to.z));
    let mark = all_parts(w).len();
    hands[0].send("eden:walk", w.ground, walk);
    let got = socket_end(&mut hands[0].s);
    carried_ways(w, mark, "the carry east");
    println!(
        "  carried {} m east from ({}, {}) mm: {} {} {}",
        far / M,
        from.x / 1000,
        from.z / 1000,
        got.kind,
        got.reason,
        got.detail
    );
    got
}

/// The crew's front leads it 8 m east from `from`: what each ground says of both ways, before and where it stops. The
/// walk must end done.
fn over(w: &Seeded, hands: &mut [Hand], crew: Id, shadow: &mut Shadow, from: Vec3, half: i64) {
    carriers(w, shadow, crew, "before", 8 * M);
    let got = lead_east(w, hands, from, 8 * M, half);
    carriers(w, shadow, crew, "where it stopped", 2 * M);
    assert_eq!(got.kind, 1, "carried 8 m east: {got:?}");
}

/// Soul 3's route from `start` to `goal`, 2 m apart on a straight line, by every logged row: all of it is printed, and where it
/// ended. Its approach, every row more than 0.7 m short of the goal (before any cut round the goal could turn it), must
/// be within 50 mm of the straight line, or going round something makes this walk unlike the others it is compared
/// with. A walk refused before it moved has no route, so it is told apart from one that moved.
fn approach(
    name: &str,
    side: &str,
    (start, goal): (Vec3, Vec3),
    route: &[Vec3],
    ends: Vec3,
) -> bool {
    let (dx, dz) = ((goal.x - start.x) as f64, (goal.z - start.z) as f64);
    let len = dx.hypot(dz).max(1.0);
    let (ux, uz) = (dx / len, dz / len);
    let left = |p: &Vec3| (goal.x - p.x) as f64 * ux + (goal.z - p.z) as f64 * uz;
    let aside =
        |p: &Vec3| (((p.x - start.x) as f64 * uz - (p.z - start.z) as f64 * ux).abs() / 1e3) as i64;
    let before: Vec<&Vec3> = (route.iter()).filter(|p| left(p) > 700_000.0).collect();
    let off = before.iter().map(|p| aside(p)).max();
    let far: i64 = route.windows(2).map(|p| apart_mm(p[0], p[1])).sum();
    println!(
        "    ROUTE to {name} from the {side}: start asked ({}, {}) mm; ended at {ends:?}, {} mm from the goal; {} rows, {far} mm long; its approach ({} rows) at most {off:?} mm off the straight line; all of it (mm): {:?}",
        start.x / 1000,
        start.z / 1000,
        apart_mm(ends, goal),
        route.len(),
        before.len(),
        route
            .iter()
            .map(|p| [p.x / 1000, p.z / 1000])
            .collect::<Vec<_>>()
    );
    if route.len() < 2 {
        println!(
            "    ROUTE to {name} from the {side}: it didn't move: refused before it set off, so it has no route to compare"
        );
        return true;
    }
    let fair = !before.is_empty() && off.is_some_and(|mm| mm <= 50);
    if !fair {
        println!(
            "    ROUTE: NO RESULT for this walk: Soul 3's approach to {name} from the {side} isn't a straight one like the others': {off:?} mm off"
        );
    }
    fair
}

/// Soul 3's walk to each old post from both sides, and between them to a control beside them on the same line, the same
/// way: every start must be reached, every approach straight ([`approach`]), and the control reached from both, held by
/// the whole build too, or the test says nothing. Only the walks read the running world. Which posts held a body, by
/// walk, is returned; where a copy of the walkers' ground is given, where it differs goes to `differs`.
fn old_posts(
    (w, socket): (&Seeded, &Path),
    what: &str,
    (case, home): (&Case, Vec3),
    mut shadow: Option<&mut Shadow>,
    soul: &mut Prober,
    differs: &mut Vec<String>,
) -> Vec<(String, Option<bool>)> {
    let post = case.post[0] * 1000;
    let beside: Place = ("a control beside them", v3(home.x + 3 * M, 0, home.z));
    let places: [Place; 3] = [
        ("its old east post", v3(home.x + post, 0, home.z)),
        beside,
        ("its old west post", v3(home.x - post, 0, home.z)),
    ];
    let mut out = Vec::new();
    for (name, p) in places {
        for (side, dz) in [("south", 2 * M), ("north", -2 * M)] {
            let start = v3(p.x, 0, p.z + dz);
            assert_eq!(
                soul.read(w, socket, start),
                Some(true),
                "NO RESULT: {what}: Soul 3 isn't where its walk from the {side} starts"
            );
            let mark = all_parts(w).len();
            let walked = soul.read(w, socket, p);
            let body = body_of(w, w.souls[2]);
            let route = way(w, body, mark);
            let ends_at = at_rest(w, socket, &[body])[0];
            // A walk whose approach isn't straight never counts. At a post the test goes on without it; at the control
            // there is nothing left to compare with.
            let fair = approach(name, side, (start, p), &route, ends_at);
            assert!(
                fair || name != beside.0,
                "NO RESULT: {what}: the approach to the control from the {side} isn't a straight one"
            );
            let counted = if fair { walked } else { None };
            let (copy, rules) = served_copy(w);
            let built = holds(&mut committed_town(&copy, rules, w.ground), w.ground, p);
            let copied = shadow
                .as_deref_mut()
                .map(|s| holds(&mut s.town, w.ground, p));
            println!(
                "  ENGINE, {what}, by Soul 3's walk from the {side}: {name} ({}, {}) mm holds a body: {walked:?}, which counts as {counted:?} | copy (not the engine): {copied:?} | built whole: {built}",
                p.x / 1000,
                p.z / 1000
            );
            assert!(
                name != beside.0 || (walked == Some(true) && copied != Some(false) && built),
                "NO RESULT: {what}: the control beside them: {walked:?}, copy {copied:?}, built whole {built}"
            );
            if fair && copied.is_some() && walked != copied {
                differs.push(format!("{what}, {name} from the {side}: the copy {copied:?}, the running world {walked:?}"));
            }
            if name != beside.0 {
                out.push((format!("{name} from the {side}"), counted));
            }
        }
    }
    out
}

/// The yard's facts with its own loose beam `id` at (x, z) mm, its box kept (a beam a creator places has none on main).
fn boxed_at(text: &str, id: &str, [x, z]: [i64; 2]) -> String {
    let mut f = json::parse(text).unwrap();
    let json::Value::Arr(things) = field(&mut f, "things") else {
        panic!("things")
    };
    let beam = (things.iter_mut())
        .find(|t| t.get("id").and_then(json::Value::str) == Some(id))
        .expect("the loose beam");
    let pose = [x, 0, z, 0].map(|v| json::Value::Int(i128::from(v)));
    *field(beam, "pose") = json::Value::Arr(pose.to_vec());
    f.to_json()
}

/// Soul 3's straight walks along x to `at` (a beam's middle) and to a control 3 m east on the same line, each from 2 m
/// east and 2 m west of it. As in [`old_posts`], a start that isn't reached, or a control that isn't reached from both
/// sides by a straight approach and held by the whole build, says nothing; a walk to the beam whose approach isn't
/// straight doesn't count. Returns what counted at the beam and what the whole build says there.
fn beam_place(
    (w, socket): (&Seeded, &Path),
    what: &str,
    at: Vec3,
    soul: &mut Prober,
) -> (Vec<(String, Option<bool>)>, bool) {
    let mut out = Vec::new();
    let control: Place = ("a control 3 m east on its line", v3(at.x + 3 * M, 0, at.z));
    let holds_at = |p: Vec3| {
        let (copy, rules) = served_copy(w);
        holds(&mut committed_town(&copy, rules, w.ground), w.ground, p)
    };
    for (name, p) in [control, ("the beam's middle", v3(at.x, 0, at.z))] {
        for (side, dx) in [("east", 2 * M), ("west", -2 * M)] {
            let start = v3(p.x + dx, 0, p.z);
            assert_eq!(
                soul.read(w, socket, start),
                Some(true),
                "NO RESULT: {what}: Soul 3 isn't where its walk from the {side} to {name} starts"
            );
            let mark = all_parts(w).len();
            let walked = soul.read(w, socket, p);
            let body = body_of(w, w.souls[2]);
            let ends_at = at_rest(w, socket, &[body])[0];
            let fair = approach(name, side, (start, p), &way(w, body, mark), ends_at);
            let built = holds_at(p);
            println!(
                "  ENGINE, {what}, by Soul 3's walk from the {side}: {name} ({}, {}) mm holds a body: {walked:?}, a fair approach: {fair} | built whole: {built}",
                p.x / 1000,
                p.z / 1000
            );
            if name == control.0 {
                assert!(
                    fair && built && walked == Some(true),
                    "NO RESULT: {what}: the control from the {side}: {walked:?}, fair {fair}, built whole {built}"
                );
            } else {
                out.push((format!("from the {side}"), if fair { walked } else { None }));
            }
        }
    }
    (out, holds_at(v3(at.x, 0, at.z)))
}

/// Shows: whether a beam a crew seats in a bay, takes out and carries away leaves its old cut, read only by Soul 3's
/// walks, live with the crew away, and after a restart from the log and one from a checkpoint. The beam is the yard's
/// own, with a box, 863 to 965 mm up; the bay's frames and other beams are a creator's, so only this beam and the
/// frames' posts have boxes. It must block Soul 3 from both sides while it is seated, or the test says nothing.
/// Expected on main: not known.
#[test]
fn a_beam_taken_out_of_its_bay_leaves_no_cut_where_it_was_seated() {
    const REACH: i64 = 1_097_000 + 350_000;
    const LOOSE: &str = "yard-beam-4";
    let (bx, bz) = (54 * M, -25 * M);
    let x = bx + 572_000 + 450_000;
    let facts = |text: String| boxed_at(&text, LOOSE, [x / 1000, bz / 1000]);
    let mut build = |edit: &mut PlaceEdit<'_>, y: Yard<'_>| {
        let bay = y.bay.unwrap();
        let ops = (FRAMES.iter().map(|s| ("mars:rack_upright", s)))
            .chain(BEAMS[..3].iter().map(|s| ("mars:rack_beam", s)))
            .enumerate()
            .map(|(k, (kind, slot))| into(k as u64 + 1, y.rules, kind, bay, y.slots[*slot]))
            .collect();
        edit(ops);
        let text = std::fs::read_to_string(y.w.dir.parent().unwrap().join("facts.json"));
        let beam = import_eden::load(&text.unwrap()).unwrap().nodes[LOOSE];
        Some((beam, v3(x, 0, bz - REACH), v3(x, 0, bz + REACH)))
    };
    let mut c = stand_crew_on("pgbeam", 3, Some((54, -25)), &facts, &|_| {}, &mut build);
    let (bay, beam, crew, g) = (c.bay.unwrap(), c.fa, c.crew, c.g);
    assert_eq!(
        boxes_on(&c.w, beam),
        Some(1),
        "NO RESULT: the beam has no box"
    );
    let socket = c.w.dir.parent().unwrap().join("s");
    let slot = c.slots["beam_high_r"];
    let put = BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slot))]);
    let got = c.hands[0].act("part:put", crew, put);
    assert_eq!(got.kind, 1, "the beam is put in: {got:?}");
    let (parent, in_slot, at) = where_is(&c.w, beam);
    assert_eq!((parent, in_slot), (Some(bay), Some(slot)), "in its slot");
    println!(
        "  the beam seated at {at:?}; its boxes: {:?}",
        boxes_on(&c.w, beam)
    );
    // The crew off, so nobody is near the beam while it is read; then back to its ends.
    for k in [0, 1] {
        let got = c.hands[k].act("activity:leave", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "Soul {} leaves: {got:?}", k + 1);
        c.hands[k].walk_to(g, v3(x + 8 * M, 0, bz + (2 * k as i64 - 1) * 2 * M));
        let got = socket_end(&mut c.hands[k].s);
        assert_eq!(got.kind, 1, "Soul {} walks off: {got:?}", k + 1);
    }
    let mut soul = Prober { sequence: 0 };
    let (seated, built) = beam_place((&c.w, &socket), "seated", at, &mut soul);
    println!("  SEATED, by walk: {seated:?}; built whole: {built}");
    assert!(
        !built && seated.iter().all(|(_, held)| *held == Some(false)),
        "NO RESULT: the seated beam doesn't block a body from both sides: {seated:?}, built whole {built}"
    );
    assert_eq!(
        soul.read(&c.w, &socket, v3(x - 6 * M, 0, bz - 4 * M)),
        Some(true),
        "Soul 3 waits off every line"
    );
    let ends = [v3(x, 0, bz - REACH), v3(x, 0, bz + REACH)];
    for (k, to) in ends.into_iter().enumerate() {
        c.hands[k].walk_to(g, to);
    }
    for k in [0, 1] {
        let got = socket_end(&mut c.hands[k].s);
        assert_eq!(got.kind, 1, "Soul {} to the beam's end: {got:?}", k + 1);
    }
    let offer = BTreeMap::from([
        (1, pinned_activity(&c.w, "mars:carry_activity")),
        (2, Value::Text(Name::new("mars:front").unwrap())),
        (3, Value::Array(vec![c.bb.to_value()])),
    ]);
    let got = c.hands[0].act("activity:offer", g, offer);
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&c.w, &got.entries, "mars:carry_activity@");
    let got = c.hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "accepted: {got:?}");
    let got = c.hands[0].act("part:unseat", crew, BTreeMap::from([(1, beam.to_value())]));
    assert_eq!(got.kind, 1, "the beam taken out: {got:?}");
    assert_eq!(where_is(&c.w, beam).0, Some(crew), "it rides its crew");
    let mark = all_parts(&c.w).len();
    c.hands[0].send(
        "eden:walk",
        g,
        heading_walk(v3(x + 8 * M, 0, bz - REACH), v3(x + 8 * M, 0, bz + REACH)),
    );
    let got = socket_end(&mut c.hands[0].s);
    println!(
        "  the beam carried 8 m east: {} {} {}",
        got.kind, got.reason, got.detail
    );
    carried_ways(&c.w, mark, "the beam carried 8 m east");
    assert_eq!(got.kind, 1, "carried away: {got:?}");
    let mut read = vec![(
        "live, the crew 8 m away".to_owned(),
        beam_place(
            (&c.w, &socket),
            "taken out, live, the crew 8 m away",
            at,
            &mut soul,
        ),
    )];
    let d = c.w.dir.parent().unwrap().to_owned();
    for (name, checkpoint) in [("log", false), ("checkpoint", true)] {
        let again = copied(&c.w, &d, &format!("b{}", &name[..1]), checkpoint);
        let s = d.join(format!("b{}s", &name[..1]));
        let (_served, said) = start(&again, &s, checkpoint);
        println!(
            "  taken out, restarted from a {name} (this world takes no checkpoints as it runs): {said}"
        );
        let want = if checkpoint {
            "restart: checkpoint Some("
        } else {
            "restart: checkpoint None"
        };
        assert!(said.starts_with(want), "{name}: {said}");
        let mut soul = Prober { sequence: 5_000 };
        read.push((
            format!("restarted from a {name}"),
            beam_place(
                (&again, &s),
                &format!("taken out, restarted from a {name}"),
                at,
                &mut soul,
            ),
        ));
    }
    println!("  the beam's old middle, by walk, and built whole: {read:#?}");
    assert!(
        read.iter()
            .all(|(_, (walks, built))| *built && walks.iter().all(|(_, held)| *held == Some(true))),
        "the beam's old middle isn't open, or a walk there doesn't count: {read:#?}"
    );
}

/// One crew carries the part the same 12 m east twice, from 4 m west of the place's line: 8 m south of where it stood
/// (nothing stood there), then over where it stood. Between them Soul 3 reads the running world's ground where it stood
/// (both its boxes), with the crew away, and each reading is compared with the copied ground.
fn same_crew(
    (w, socket, crew, case): (&Seeded, &Path, Id, &Case),
    hands: &mut [Hand],
    shadow: &mut Shadow,
    soul: &mut Prober,
    part: Id,
    home: Vec3,
) {
    let line = [v3(home.x, 0, home.z + 8 * M), home];
    let west = |p: Vec3| v3(p.x - 4 * M, 0, p.z);
    let go = |hands: &mut [Hand], to: Vec3, what: &str| {
        let walk = heading_walk(v3(to.x + case.half, 0, to.z), v3(to.x - case.half, 0, to.z));
        hands[0].send("eden:walk", w.ground, walk);
        let got = socket_end(&mut hands[0].s);
        println!("  {what}: {} {} {}", got.kind, got.reason, got.detail);
        assert_eq!(got.kind, 1, "{what}: {got:?}");
        crew_settled(w, crew);
    };
    go(hands, line[0], "8 m south of where it stood");
    shadow.advance(w, part, crew, Way::None);
    let (mut wrong, mut differs) = (Vec::new(), Vec::new());
    let posts: Vec<Place> = vec![
        ("its east post", v3(home.x + case.post[0] * 1000, 0, home.z)),
        ("its west post", v3(home.x - case.post[0] * 1000, 0, home.z)),
    ];
    read_places(
        (w, socket),
        "after the take, the crew away",
        &posts,
        Some(shadow),
        Some(soul),
        (&mut wrong, &mut differs),
    );
    old_posts(
        (w, socket),
        "after the take, the crew away",
        (case, home),
        Some(&mut *shadow),
        soul,
        &mut differs,
    );
    assert_eq!(
        soul.read(w, socket, WAITS),
        Some(true),
        "Soul 3 waits off every line"
    );
    println!("  the copied ground and the running world differ: {differs:#?}");
    let mut got = Vec::new();
    for (p, what) in line
        .into_iter()
        .zip(["where nothing stood", "over where it stood"])
    {
        if what == "over where it stood" {
            go(hands, west(line[0]), "back to the first line's start");
        }
        go(hands, west(p), &format!("to the start of the line {what}"));
        carriers(w, shadow, crew, &format!("before, {what}"), 12 * M);
        let g = lead_east(w, hands, west(p), 12 * M, case.half);
        carriers(w, shadow, crew, &format!("after, {what}"), 2 * M);
        // The old posts again once the crew has got past: it ends 8 m east of their middle, so it isn't in the way.
        if g.kind == 1 {
            let read = format!("after the carry {what}");
            let held = old_posts(
                (w, socket),
                &read,
                (case, home),
                Some(&mut *shadow),
                soul,
                &mut differs,
            );
            println!("  OLD POSTS {read}: {held:?}");
            assert_eq!(
                soul.read(w, socket, WAITS),
                Some(true),
                "Soul 3 waits off every line"
            );
        } else {
            println!(
                "  OLD POSTS after the carry {what}: not read: the crew is held up, maybe beside them"
            );
        }
        got.push((what, g.kind, g.reason));
    }
    assert!(differs.is_empty(), "{differs:#?}");
    assert!(got.iter().all(|g| g.1 == 1), "{got:?}");
}

/// The carry's client walks (copied from #5612's probe, `put_next.rs` at dfbd6312d, with its made-up kind left out): its
/// own `carryIntents`, from a snapshot. Not the full command line or its daemon.
fn full(id: Id) -> String {
    format!("{:032x}-{}", 1, id.counter())
}

fn kinds_json() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
    let mut out = Vec::new();
    for f in std::fs::read_dir(root).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let t = std::fs::read_to_string(&p).unwrap();
        if let Ok(j) = json::parse(&t)
            && let Some(k) = j.get("kind").and_then(json::Value::str)
        {
            out.push(format!("\"{k}\":{t}"));
        }
    }
    format!("{{{}}}", out.join(","))
}

/// The client's walks for `carry to <crew> <stand> <k>` sent by `me`: each parameter 1 and heading 3; whether more follow.
#[allow(clippy::too_many_arguments)]
fn client_walks(
    w: &Seeded,
    crew: Id,
    (front, back): (Id, Id),
    me: Id,
    held: Id,
    req: &str,
    clear: bool,
) -> (Vec<BTreeMap<u64, Value>>, bool) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let g = t.handle(w.ground).unwrap();
    let mut rows = String::new();
    let mut ids: Vec<(Id, Id, Option<u64>)> = Vec::new();
    for h in t.children(g).unwrap() {
        let n = t.node(*h).unwrap();
        ids.push((n.id(), w.ground, None));
        for c in t.children(*h).unwrap_or(&[]) {
            let m = t.node(*c).unwrap();
            ids.push((m.id(), n.id(), m.slot()));
        }
    }
    for (id, parent, slot) in ids {
        let h = t.handle(id).unwrap();
        if [front, back].contains(&id) {
            continue;
        }
        let Ok(x) = sim::ground::scene::xform_to(t, h, g) else {
            continue;
        };
        let ax = x.rot.rotate(Vec3::new(1 << 20, 0, 0)).unwrap();
        let half = -(ax.z as f64).atan2(ax.x as f64) / 2.0;
        let _ = write!(
            rows,
            "{}{{\"id\":\"{}\",\"parent\":\"{}\",\"slot\":{},\"kind\":\"{}\",\"pos\":[{},{},{}],\"rot\":[{},0,{},0]}}",
            if rows.is_empty() { "" } else { "," },
            full(id),
            full(parent),
            slot.map_or("null".into(), |s| s.to_string()),
            plain(t.node(h).unwrap().kind().as_str()),
            x.pos.x,
            x.pos.y,
            x.pos.z,
            half.cos() * f64::from(1 << 30),
            half.sin() * f64::from(1 << 30),
        );
    }
    for b in [front, back] {
        let p = last_row(w, b); // #5612 at dfbd6312d read `body_at`, which leaves rows out
        let _ = write!(
            rows,
            ",{{\"id\":\"{}\",\"parent\":\"{}\",\"slot\":null,\"kind\":\"humanoid\",\"pos\":[{},{},{}],\"rot\":[{},0,0,0]}}",
            full(b),
            full(w.ground),
            p.x,
            p.y,
            p.z,
            1 << 30
        );
    }
    let snap = format!(
        "{{\"ground\":\"{}\",\"me\":\"{}\",\"crew\":\"{}\",\"req\":{req},\"held\":\"{}\",\"ends\":[\"{}\",\"{}\"],\"clear\":{clear},\"rows\":[{rows}],\"kinds\":{}}}",
        full(w.ground),
        full(me),
        full(crew),
        full(held),
        full(front),
        full(back),
        kinds_json()
    );
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new("node")
        .arg(base.join("tests/edit_served/parts_ground_client.mjs"))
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
    let text = String::from_utf8(out.stdout).unwrap();
    println!("  client {req}: {}", text.trim());
    let j = json::parse(text.trim()).unwrap();
    let n = |v: &json::Value| match v {
        json::Value::Int(i) => i64::try_from(*i).unwrap(),
        v => v.to_json().parse::<f64>().unwrap() as i64,
    };
    let arr = |v: &json::Value| match v {
        json::Value::Arr(a) => Value::Array(a.iter().map(|x| int(n(x))).collect()),
        _ => panic!("{v:?}"),
    };
    let walks = match j.get("walks") {
        Some(json::Value::Arr(a)) => a
            .iter()
            .map(|p| {
                if let Some(json::Value::Str(_)) = p.get("1") {
                    return BTreeMap::from([
                        (1, w.ground.to_value()),
                        (3, arr(p.get("3").unwrap())),
                    ]);
                }
                let mut m = BTreeMap::from([(1, arr(p.get("1").unwrap()))]);
                if let Some(h) = p.get("3") {
                    m.insert(3, arr(h));
                }
                m
            })
            .collect(),
        _ => Vec::new(),
    };
    (walks, text.contains("\"then\":true"))
}

/// `carry to <crew> <where_>` sent by Soul `k`, as the client sends it (its first walk, then the rest): the last answer.
fn carry_to((w, crew, part): (&Seeded, Id, Id), hands: &mut [Hand], k: usize, where_: &str) -> Got {
    let ids = [0, 1].map(|n| body_of(w, w.souls[n]));
    let req = format!(
        r#"{{"kind":"carry","do":"to","crew":"{}","where":"{where_}"}}"#,
        full(crew)
    );
    let mut clear = true;
    loop {
        let (walks, then) = client_walks(w, crew, (ids[0], ids[1]), ids[k], part, &req, clear);
        assert!(!walks.is_empty(), "the client sends a walk for `{req}`");
        let mut last = None;
        for p in walks {
            let mark = all_parts(w).len();
            let got = hands[k].act("eden:walk", w.ground, p);
            carried_ways(w, mark, &format!("carry to {where_}"));
            println!(
                "  Soul {}: carry to {where_}: {} {} {}",
                k + 1,
                got.kind,
                got.reason,
                got.detail
            );
            let done = got.kind == 1;
            last = Some(got);
            if !done {
                break;
            }
        }
        let got = last.unwrap();
        if got.kind != 1 || !then || !clear {
            return got;
        }
        clear = false;
    }
}

/// The crew held up by the walk that did it in starts A and B (the front's, sent by this test, 8 m east over where the
/// part stood). Then, while it is refused with a next, the next is followed as it says by the client's own `carry to`,
/// sent by `sender`, for up to three rounds: to the point it names first or second, then on (to the goal of the walk that
/// was held up). It must get there; every answer and both carriers are printed.
fn follow(
    (w, shadow): (&Seeded, &mut Shadow),
    hands: &mut [Hand],
    (crew, part): (Id, Id),
    (home, half): (Vec3, i64),
    (sender, point): (usize, usize),
) {
    let metres = |p: Vec3| format!("{:.3},{:.3}", p.x as f64 / 1e6, p.z as f64 / 1e6);
    let goal = metres(v3(home.x + 8 * M, 0, home.z));
    let mut stops = vec![carriers(w, shadow, crew, "before", 8 * M)];
    // Held up by the walk that did it in starts A and B: the front's, straight over where the frame stood, by this test.
    // The client's own `carry to` steps such a crew aside first (run: it wasn't held up), so it is used only to follow.
    let mut got = lead_east(w, hands, home, 8 * M, half);
    // A pass must mean that a crew really was held up and its next cleared it.
    assert_eq!(
        got.reason, "souls:crew-held-up",
        "NO RESULT: the crew wasn't held up, so there is no next to follow: {got:?}"
    );
    stops.push(carriers(w, shadow, crew, "held up", 2 * M));
    let mut rounds = 0;
    while got.kind != 1 && rounds < 3 {
        let Some((_, next)) = got.detail.split_once("next: carry to ") else {
            println!("  no `next: carry to` to follow in: {}", got.detail);
            break;
        };
        rounds += 1;
        // `<crew> x,z[ or x,z], then on`
        let points: Vec<&str> = (next.split(", then on").next().unwrap())
            .split(" or ")
            .filter_map(|p| p.split_whitespace().last())
            .collect();
        let to = points[point.min(points.len() - 1)].to_owned();
        println!("  round {rounds}: the points named {points:?}; followed: {to}");
        let step = carry_to((w, crew, part), hands, sender, &to);
        stops.push(carriers(
            w,
            shadow,
            crew,
            &format!("round {rounds}, after the step"),
            2 * M,
        ));
        if step.kind != 1 {
            got = step;
            continue;
        }
        got = carry_to((w, crew, part), hands, sender, &goal);
        stops.push(carriers(
            w,
            shadow,
            crew,
            &format!("round {rounds}, after going on"),
            2 * M,
        ));
    }
    for (k, a) in stops.iter().enumerate() {
        let same: Vec<usize> = (0..k)
            .filter(|j| (0..2).all(|c| apart_mm(a[c], stops[*j][c]) <= 20))
            .collect();
        println!("  stop {k}: both within 20 mm of where they were at stops {same:?}");
    }
    println!(
        "  in the end: {} {} {} after {rounds} rounds; the part is in {:?}",
        got.kind,
        got.reason,
        got.detail,
        where_is(w, part)
    );
    assert_eq!(
        got.kind,
        1,
        "Soul {}, point {point}: not there after {rounds} rounds: {got:?}",
        sender + 1
    );
}

/// When both places are read after a live set-down's answer ([`End::Live`]), set before any run.
const TIMES: [Duration; 5] = [
    Duration::from_secs(10),
    Duration::from_secs(60),
    Duration::from_secs(120),
    Duration::from_secs(210),
    Duration::from_secs(300),
];

/// Every `souls:restarted` in the log on `body`: when, its reason (field 2), the node, and where it was and is (4, 5).
fn restarted_events(w: &Seeded, body: Id) -> Vec<String> {
    (all_parts(w).into_iter())
        .flat_map(|p| p.effects)
        .flat_map(|e| {
            let at = e.envelope.at;
            (e.events.into_iter().flatten()).map(move |ev| (at, ev))
        })
        .filter(|(_, ev)| {
            ev.name.as_str() == worldd::unstick::RESTARTED
                && ev.fields.get(&1) == Some(&body.to_value())
        })
        .map(|(at, ev)| {
            let how = match ev.fields.get(&2) {
                Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                other => format!("{other:?}"),
            };
            format!("at {at}: reason {how}; fields {:?}", ev.fields)
        })
        .collect()
}

/// How far `p` is from the nearest box the world's tree has that a body meets, mm, 0 inside it; none within 2 m.
fn off_a_box(w: &Seeded, p: Vec3) -> Option<i64> {
    let (copy, _) = served_copy(w);
    let scene = Scene::of(copy.tree(), w.ground).expect("the open ground's scene");
    let boxes: Vec<_> = (scene.solids.iter())
        .filter(|s| s.y1 > BODY_LOW * 1000 && s.y0 < BODY_HIGH * 1000)
        .collect();
    (0..=2_000).find(|mm| boxes.iter().any(|s| within(&s.ring, [p.x, p.z], mm * 1000)))
}

/// Whether Soul 3's feet at `p` are where `feet` says, with what each is read from. The whole build isn't the engine.
fn is_there(w: &Seeded, p: Vec3, feet: Feet) -> (bool, String) {
    let (copy, rules) = served_copy(w);
    let built = holds(&mut committed_town(&copy, rules, w.ground), w.ground, p);
    let (boxed, off) = (in_a_box(w, p), off_a_box(w, p));
    let met = off.is_some_and(|mm| mm < HUMAN_RADIUS);
    let there = match feet {
        Feet::InBox => boxed,
        Feet::InCut => !boxed && !built,
    };
    let said = format!(
        "feet in a box of the tree: {boxed}; {off:?} mm from the nearest box (its {HUMAN_RADIUS} mm body overlaps it: {met}); the whole build holds a body there: {built}"
    );
    (there, said)
}

/// Soul 3 sent to the post at `at`, to be where `feet` says: its body, which must be at rest there, or the test says
/// nothing. All of what was read is printed first, so a start that isn't there is still read.
fn into_post((w, socket): (&Seeded, &Path), soul: &mut Prober, at: Vec3, feet: Feet) -> Id {
    let body = body_of(w, w.souls[2]);
    // A walk may end up to 40 mm short of its point, and a post is 76 mm square: sent to its middle, Soul 3 can stop just
    // outside its box (it did once, in ground13). So both aims are set along its way, past or short of the middle.
    let from = at_rest(w, socket, &[body])[0];
    let (dx, dz) = ((at.x - from.x) as f64, (at.z - from.z) as f64);
    let far = dx.hypot(dz).max(1.0);
    let past = match feet {
        Feet::InBox => 20_000.0,
        Feet::InCut => -100_000.0,
    };
    let aim = v3(
        at.x + (dx / far * past) as i64,
        0,
        at.z + (dz / far * past) as i64,
    );
    let reached = soul.read(w, socket, aim);
    let stood = at_rest(w, socket, &[body])[0];
    let (there, said) = is_there(w, stood, feet);
    println!(
        "  START {feet:?}: Soul 3 sent to {aim:?} ({past} um past the post's middle {at:?}): holds a body {reached:?}; at rest at {stood:?}, {} mm from the middle; {said}; it counts: {there}",
        apart_mm(stood, at)
    );
    assert!(there, "NO RESULT: Soul 3 isn't where {feet:?} says: {said}");
    body
}

/// Soul 3 walks 1 m north of where it is. A refusal's named walk is followed as it says, for up to three rounds: the
/// point it names (`act walk:x,z`), or the same walk again. Those are the same walk intents, not sent by the client.
/// It is out when a walk ends done, outside every box of the tree, on ground the whole build holds. Each answer and what
/// the world itself wrote on its body meanwhile are printed.
fn walk_out(w: &Seeded, socket: &Path, body: Id, soul: &mut Prober) -> Result<(), String> {
    let from = at_rest(w, socket, &[body])[0];
    let mut to = v3(from.x, 0, from.z - M);
    let mark = all_parts(w).len();
    let mut last = String::new();
    for round in 0..=3 {
        let mut hand = Hand::new(socket, w, w.souls[2]);
        hand.sequence = soul.sequence;
        hand.walk_to(w.ground, to);
        let got = socket_end(&mut hand.s);
        soul.sequence = hand.sequence;
        let now = at_rest(w, socket, &[body])[0];
        let (copy, rules) = served_copy(w);
        let built = holds(&mut committed_town(&copy, rules, w.ground), w.ground, now);
        let boxed = in_a_box(w, now);
        println!(
            "  OUT, round {round}: from {from:?} to {to:?}: {} {} {}; at rest at {now:?}, moved {} mm, {} mm from where it was sent; inside a box of the tree: {boxed}; the whole build holds it: {built}",
            got.kind,
            got.reason,
            got.detail,
            apart_mm(from, now),
            apart_mm(to, now)
        );
        println!(
            "  OUT, round {round}: by the world on its body since it began: {:?}",
            by_the_world(w, body, mark)
        );
        if got.kind == 1 && !boxed && built {
            println!(
                "  OUT: its way, by every row (mm): {:?}",
                way(w, body, mark)
                    .iter()
                    .map(|p| [p.x / 1000, p.z / 1000])
                    .collect::<Vec<_>>()
            );
            return Ok(());
        }
        last = format!("{} {} {}; at {now:?}", got.kind, got.reason, got.detail);
        if let Some((_, named)) = got.detail.split_once("act walk:") {
            let xz: Vec<i64> = named
                .split(|c: char| c != '-' && c != '.' && c != ',' && !c.is_ascii_digit())
                .next()
                .unwrap_or("")
                .split(',')
                .filter_map(|n| n.trim_end_matches('.').parse::<f64>().ok())
                .map(|n| (n * 1e6).round() as i64)
                .collect();
            let [x, z] = xz[..] else {
                return Err(format!("a next this test can't read: {last}"));
            };
            to = v3(x, 0, z);
        } else if !got.detail.contains("walk there again") {
            break;
        }
    }
    Err(last)
}

/// Everything the world itself (no Soul, no intent) has written on `body` in the parts after the first `from` with
/// effects: when (µs), each event's name and fields, and each change. Read from every log entry.
fn by_the_world(w: &Seeded, body: Id, from: usize) -> Vec<String> {
    use replica::effects::Cause;
    (all_parts(w).into_iter().skip(from))
        .flat_map(|p| p.effects)
        .filter(|e| e.envelope.node == body && e.envelope.cause == Cause::World)
        .map(|e| {
            let events: Vec<String> = (e.events.iter().flatten())
                .map(|ev| format!("{} {:?}", ev.name.as_str(), ev.fields))
                .collect();
            // A body's ordinary motion is the world's own entry too, with no event (`write_motion`): shown with its
            // velocity (µm a second), so that anything else on the body stands out.
            let changes: Vec<String> = match &e.body {
                Body::Changes(cs) => (cs.iter())
                    .map(|c| match &c.change {
                        Change::Motion(h) => {
                            format!("motion: at {:?}, velocity {:?}", h.pose.position, h.linear)
                        }
                        other => format!("NOT MOTION: {other:?}"),
                    })
                    .collect(),
                other => vec![format!("NOT MOTION: {other:?}")],
            };
            let odd = !events.is_empty() || changes.iter().any(|c| c.starts_with("NOT"));
            format!(
                "{}at {}: events {events:?}; {changes:?}",
                if odd { "NOT ONLY MOTION " } else { "" },
                e.envelope.at
            )
        })
        .collect()
}

/// Whether `p` is inside a box of the open ground in the served world's tree, over a step and under a body's height.
fn in_a_box(w: &Seeded, p: Vec3) -> bool {
    let (copy, _) = served_copy(w);
    let scene = Scene::of(copy.tree(), w.ground).expect("the open ground's scene");
    scene.solids.iter().any(|s| {
        s.y1 > BODY_LOW * 1000 && s.y0 < BODY_HIGH * 1000 && within(&s.ring, [p.x, p.z], 0)
    })
}

/// [`End::Inside`]: every restart is of a copy of the world's folder. Soul 3 must first be at rest inside a box the
/// world's tree has, or the test says nothing. Then it is sent 1 m out of it (north, away from the crew), straight away
/// or after another restart with it still inside. What the world itself wrote on its body is printed at each step, so
/// that its being moved is never read as its walking out. It must get there by its own walk.
fn inside(
    (w, d): (&Seeded, &Path),
    part: Id,
    post: [i64; 2],
    (checkpoint, again): (bool, bool),
    feet: Feet,
) {
    let from = if checkpoint {
        "a checkpoint"
    } else {
        "its log"
    };
    let restart = |w: &Seeded, name: &str| {
        let c = copied(w, d, name, checkpoint);
        let socket = d.join(format!("{name}s"));
        let (served, said) = start(&c, &socket, checkpoint);
        println!("  {name}: restarted from {from}: {said}");
        let want = if checkpoint {
            "restart: checkpoint Some("
        } else {
            "restart: checkpoint None"
        };
        assert!(said.starts_with(want), "{name}: {said}");
        (c, served, socket)
    };
    let (c, served, socket) = restart(w, "i");
    let t0 = Instant::now();
    while kind_is(&c, where_is(&c, part).0.unwrap(), "mars:carry_activity") {
        assert!(
            t0.elapsed() < Duration::from_secs(20),
            "NO RESULT: the world doesn't set it down"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    let at = post_at(&c, part, post);
    let mut soul = Prober { sequence: 5_000 };
    let body = into_post((&c, &socket), &mut soul, at, feet);
    let first = walk_out(&c, &socket, body, &mut soul);
    println!(
        "  before any other restart, it gets out: {first:?}; souls:restarted on it: {:?}",
        restarted_events(&c, body)
    );
    let _first_served = served;
    if !again {
        assert_eq!(first, Ok(()), "before any other restart");
        return;
    }
    // Back inside, if it got out: the second restart finds it there.
    if first.is_ok() {
        into_post((&c, &socket), &mut soul, at, feet);
    }
    let stood = at_rest(&c, &socket, &[body])[0];
    let (there, said) = is_there(&c, stood, feet);
    assert!(
        there,
        "NO RESULT: it isn't where {feet:?} says before the second restart: {said}"
    );
    let before = all_parts(&c).len();
    let (c2, _served2, s2) = restart(&c, "j");
    std::thread::sleep(Duration::from_secs(3));
    println!(
        "  by the world on Soul 3's body since: {:?}",
        by_the_world(&c2, body, before)
    );
    println!(
        "  souls:restarted on Soul 3's body, the whole log: {:?}",
        restarted_events(&c2, body)
    );
    let now = at_rest(&c2, &s2, &[body])[0];
    let (copy, _) = served_copy(&c2);
    println!(
        "  restarted again: Soul 3 was at {stood:?}, is at {now:?}, {} mm off; inside a box of the tree: {}; boxes near where it was: {:?}",
        apart_mm(stood, now),
        in_a_box(&c2, now),
        solids_near(copy.tree(), c2.ground, stood)
    );
    let second = walk_out(&c2, &s2, body, &mut soul);
    println!("  after the second restart, it can walk: {second:?}");
    assert_eq!(
        (first, second),
        (Ok(()), Ok(())),
        "(before, after the second restart)"
    );
}

/// The start on its own, four starts set beforehand: the carriers either side of where the frame stood, twice, and both
/// west of it, twice. Each carries it 8 m east over that place by the same walk. Any of them may be held up.
#[test]
fn start_a_either_side_of_where_its_frame_stood_first() {
    at_each_change(
        &FRAME,
        End::From {
            one_side: false,
            first: false,
            n: 1,
        },
    );
}

#[test]
fn start_b_either_side_of_where_its_frame_stood_second() {
    at_each_change(
        &FRAME,
        End::From {
            one_side: false,
            first: false,
            n: 2,
        },
    );
}

#[test]
fn start_c_both_west_of_where_its_frame_stood_first() {
    at_each_change(
        &FRAME,
        End::From {
            one_side: true,
            first: false,
            n: 1,
        },
    );
}

#[test]
fn start_d_both_west_of_where_its_frame_stood_second() {
    at_each_change(
        &FRAME,
        End::From {
            one_side: true,
            first: false,
            n: 2,
        },
    );
}

/// The third kind, set once A and B (the same) had answered other than C and D (the same): either side of where it
/// stood, as A and B, but after three carries as long as C's and D's. Twice. The directions of its carries differ from
/// theirs, as they must to end either side.
#[test]
fn start_e_either_side_after_three_carries_first() {
    at_each_change(
        &FRAME,
        End::From {
            one_side: false,
            first: true,
            n: 1,
        },
    );
}

#[test]
fn start_f_either_side_after_three_carries_second() {
    at_each_change(
        &FRAME,
        End::From {
            one_side: false,
            first: true,
            n: 2,
        },
    );
}

/// Shows: whether a frame taken off its stand and seated in another, in another square, leaves its old cut, read only
/// by Soul 3's walks. Expected on main: not known.
#[test]
fn a_frame_seated_in_another_square_leaves_no_cut_at_its_old_posts() {
    at_each_change(&FRAME, End::SeatedElsewhere);
}

/// Shows: whether a Soul inside a post the world set down at a restart can walk out on its own.
#[test]
fn a_soul_inside_a_post_set_down_at_a_log_restart_walks_out() {
    at_each_change(
        &FRAME,
        End::Inside {
            checkpoint: false,
            again: false,
            at: Feet::InBox,
        },
    );
}

#[test]
fn a_soul_inside_a_post_set_down_at_a_checkpoint_restart_walks_out() {
    at_each_change(
        &FRAME,
        End::Inside {
            checkpoint: true,
            again: false,
            at: Feet::InBox,
        },
    );
}

/// The same in the running world, with no restart at all: the state another Soul could be in.
#[test]
fn a_soul_inside_a_post_set_down_live_walks_out() {
    at_each_change(
        &FRAME,
        End::Live {
            lasts: false,
            at: Feet::InBox,
        },
    );
}

/// "In the post's cut, feet outside the box": the same five states, each its own start, reported apart from the ones
/// above.
#[test]
fn a_soul_in_a_posts_cut_feet_outside_the_box_walks_out_live() {
    at_each_change(
        &FRAME,
        End::Live {
            lasts: false,
            at: Feet::InCut,
        },
    );
}

#[test]
fn a_soul_in_a_posts_cut_feet_outside_the_box_walks_out_at_a_log_restart() {
    at_each_change(
        &FRAME,
        End::Inside {
            checkpoint: false,
            again: false,
            at: Feet::InCut,
        },
    );
}

#[test]
fn a_soul_in_a_posts_cut_feet_outside_the_box_walks_after_another_at_a_log_restart() {
    at_each_change(
        &FRAME,
        End::Inside {
            checkpoint: false,
            again: true,
            at: Feet::InCut,
        },
    );
}

#[test]
fn a_soul_in_a_posts_cut_feet_outside_the_box_walks_out_at_a_checkpoint_restart() {
    at_each_change(
        &FRAME,
        End::Inside {
            checkpoint: true,
            again: false,
            at: Feet::InCut,
        },
    );
}

#[test]
fn a_soul_in_a_posts_cut_feet_outside_the_box_walks_after_another_at_a_checkpoint_restart() {
    at_each_change(
        &FRAME,
        End::Inside {
            checkpoint: true,
            again: true,
            at: Feet::InCut,
        },
    );
}

/// Shows: how both places read at [`TIMES`] after a live set-down, with no edit and no restart. No longer than that.
#[test]
fn a_set_down_frames_ground_is_right_within_five_minutes() {
    at_each_change(
        &FRAME,
        End::Live {
            lasts: true,
            at: Feet::InBox,
        },
    );
}

/// Shows: what another restart does to that Soul, and whether it can then walk.
#[test]
fn a_soul_inside_a_post_set_down_at_a_log_restart_walks_after_another() {
    at_each_change(
        &FRAME,
        End::Inside {
            checkpoint: false,
            again: true,
            at: Feet::InBox,
        },
    );
}

#[test]
fn a_soul_inside_a_post_set_down_at_a_checkpoint_restart_walks_after_another() {
    at_each_change(
        &FRAME,
        End::Inside {
            checkpoint: true,
            again: true,
            at: Feet::InBox,
        },
    );
}

/// Shows: whether a crew can carry a frame over where it stood. One start at b3d32386b was held up there.
#[test]
fn a_crew_carries_a_frame_over_where_it_stood() {
    at_each_change(&FRAME, End::Over);
}

/// The same crew, line and distance, where nothing stood and then over where it stood.
#[test]
fn one_crew_carries_a_frame_where_nothing_stood_then_over_where_it_stood() {
    at_each_change(&FRAME, End::Same);
}

/// Shows: whether a crew whose every walk is the client's own (`carry grip`, then `carry to`) gets over where the frame
/// it took off its stand stood. Its client is the copied helper's, not the full command line or its daemon.
#[test]
fn a_crew_by_the_clients_own_grips_and_carry_to_gets_over_where_its_frame_stood() {
    at_each_change(&FRAME, End::Client);
}

/// Shows: whether each refusal's next gets a crew over where its frame stood, as each carrier and by each point named.
#[test]
fn the_front_following_the_first_point_named_gets_over_where_its_frame_stood() {
    at_each_change(&FRAME, End::Next(0, 0));
}

#[test]
fn the_front_following_the_second_point_named_gets_over_where_its_frame_stood() {
    at_each_change(&FRAME, End::Next(0, 1));
}

#[test]
fn the_back_following_the_first_point_named_gets_over_where_its_frame_stood() {
    at_each_change(&FRAME, End::Next(1, 0));
}

#[test]
fn the_back_following_the_second_point_named_gets_over_where_its_frame_stood() {
    at_each_change(&FRAME, End::Next(1, 1));
}

/// The same carry where nothing stood: a control.
#[test]
fn a_crew_carries_a_frame_the_same_way_where_nothing_stood() {
    at_each_change(&FRAME, End::Elsewhere);
}

/// A crew held up at its first carry ([`End::HeldNext`], one start): its folder is copied, then the refusal's next is
/// followed exactly by the client's own `carry to`: the first point, then the second, each from the carrier the refusal
/// names as off its place, then from the other, for up to three rounds, following any new next (the same one of its
/// points). A next works only if the crew's node ends within 50 mm of the point, the crew still holds the part, and the
/// world has moved neither carrier since that carry was sent: a `done` isn't enough. The first that works is followed
/// by the same 8 m carry to `goal`, once, by `carry to`, whose result is only recorded. When none works the test stops:
/// nobody leaves, sets the part down or restarts anything.
fn held_up_next(
    (w, d): (&Seeded, &Path),
    hands: &mut [Hand],
    (crew, part): (Id, Id),
    goal: Vec3,
    got: &Got,
) {
    let socket = d.join("s");
    let ids = [0, 1].map(|k| body_of(w, w.souls[k]));
    println!("  HELD UP: {got:?}");
    assert_eq!(
        got.reason, "souls:crew-held-up",
        "NOT REACHED IN 1 START: {got:?}"
    );
    let named = |detail: &str| -> Vec<String> {
        let next = detail.split_once("next: carry to ").map_or("", |x| x.1);
        (next.split(", then on").next().unwrap_or("").split(" or "))
            .filter_map(|p| p.split_whitespace().last())
            .map(str::to_owned)
            .collect()
    };
    let points = named(&got.detail);
    assert_eq!(points.len(), 2, "NO RESULT: not two points: {points:?}");
    let off = ids
        .iter()
        .position(|b| {
            got.detail
                .starts_with(&format!("{} ", replica::world_model::show(*b)))
        })
        .expect("NO RESULT: the refusal names neither carrier");
    let order = [off, 1 - off];
    println!(
        "  the points: {points:?}; senders, in order: Soul {} (the carrier off its place), Soul {}",
        order[0] + 1,
        order[1] + 1
    );
    let state = |what: &str| -> (Vec3, bool) {
        let at = at_rest(w, &socket, &ids);
        let node = live(&socket, &[crew]).get(&crew).copied();
        println!(
            "    {what}: at rest: front {:?}, back {:?}; the crew's node by the live sync {node:?}; the part is in {:?}",
            at[0],
            at[1],
            where_is(w, part)
        );
        node.expect("NO RESULT: no crew node")
    };
    state("held up");
    let kept = copied(w, d, "kept", true);
    println!(
        "    copied before any step, never served: {} records",
        all_parts(&kept).len()
    );
    // One `carry to`: its answer, every walk's end since, and whether it works by the rule above.
    let go = |hands: &mut [Hand], k: usize, to: &str, what: &str| -> (bool, Got) {
        let mark = all_parts(w).len();
        let got = carry_to((w, crew, part), hands, k, to);
        let (node, moving) = state(what);
        for ev in (all_parts(w).iter().skip(mark))
            .flat_map(|p| &p.effects)
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == answers::MOVE_ENDED)
        {
            let word = match ev.fields.get(&2) {
                Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                other => format!("{other:?}"),
            };
            println!(
                "    MOVE ENDED: {word:?}; field 1 {:?}, field 7 {:?}, field 11 {:?}",
                ev.fields.get(&1),
                ev.fields.get(&7),
                ev.fields.get(&11)
            );
        }
        let moves = super::forms_put::world_moves(w, mark, &ids);
        let xz: Vec<i64> = to
            .split(',')
            .map(|n| (n.parse::<f64>().expect("a point") * 1e6).round() as i64)
            .collect();
        let far = ((node.x - xz[0]) as f64).hypot((node.z - xz[1]) as f64);
        let holds_it = where_is(w, part).0 == Some(crew);
        let works = far <= 50_000.0 && !moving && holds_it && moves.is_empty();
        println!(
            "  {what}: {got:?}; the node is {far:.0} µm from {to}, moving {moving}; the crew holds the part: {holds_it}; THE WORLD'S MOVES of the carriers: {moves:?}; WORKS: {works}"
        );
        (works, got)
    };
    for (n, point) in points.iter().enumerate() {
        for k in order {
            let mut to = point.clone();
            for round in 1..=3 {
                let what = format!("point {}, Soul {}, round {round}", n + 1, k + 1);
                let (works, got) = go(hands, k, &to, &what);
                if works {
                    println!("  A NEXT WORKS: {what}, to {to}; no other is tried");
                    let goal = format!("{:.3},{:.3}", goal.x as f64 / 1e6, goal.z as f64 / 1e6);
                    let (there, got) = go(hands, k, &goal, "the same 8 m carry, once, a record");
                    println!("  THE 8 M CARRY: there: {there}; {got:?}");
                    return;
                }
                let next = named(&got.detail);
                let Some(p) = (got.kind != 1)
                    .then(|| next.get(n).or(next.first()))
                    .flatten()
                else {
                    println!("  {what}: no new next to follow");
                    break;
                };
                to = p.clone();
            }
        }
    }
    panic!("STOP: no named next works; nothing else is done");
}

/// The crew held up as in [`follow`], then `out` alone, its carries by the client's own `carry to`, sent by the front.
/// It says whether the last refusal named that way, and (but for a set-down or a leave, which prove nothing here) the
/// crew must get where it was sent. When it isn't held up, the test says nothing.
fn way_out(
    (w, shadow): (&Seeded, &mut Shadow),
    hands: &mut [Hand],
    (crew, part): (Id, Id),
    (home, half): (Vec3, i64),
    out: Out,
) {
    let metres = |x: i64, z: i64| {
        let (x, z) = (home.x + x * M, home.z + z * M);
        format!("{:.3},{:.3}", x as f64 / 1e6, z as f64 / 1e6)
    };
    let of = (w, crew, part);
    let held = lead_east(w, hands, home, 8 * M, half); // as in [`follow`]
    carriers(w, shadow, crew, "held up", 2 * M);
    assert_eq!(
        held.reason, "souls:crew-held-up",
        "NO RESULT: not held up: {held:?}"
    );
    println!(
        "  the refusal's words, to compare with {out:?}: {}",
        held.detail
    );
    let steps = match out {
        Out::Back => vec![metres(-3, 0)],
        Out::Round => vec![metres(0, 3), metres(8, 3), metres(8, 0)],
        Out::Down | Out::Leave => Vec::new(),
    };
    for to in &steps {
        let got = carry_to(of, hands, 0, to);
        carriers(
            w,
            shadow,
            crew,
            &format!("{out:?}, after carry to {to}"),
            2 * M,
        );
        assert_eq!(got.kind, 1, "{out:?}: carry to {to}: {got:?}");
    }
    if out == Out::Down {
        let got = hands[0].act("carry:set-down", crew, BTreeMap::new());
        println!("  set down: {} {} {}", got.kind, got.reason, got.detail);
    }
    if out == Out::Leave {
        for (k, hand) in hands.iter_mut().enumerate() {
            let got = hand.act("activity:leave", crew, BTreeMap::new());
            println!(
                "  Soul {} leaves: {} {} {}",
                k + 1,
                got.kind,
                got.reason,
                got.detail
            );
        }
    }
    if steps.is_empty() {
        std::thread::sleep(Duration::from_secs(3));
        let ids = [0, 1].map(|k| body_of(w, w.souls[k]));
        let at = at_rest(w, &w.dir.parent().unwrap().join("s"), &ids);
        println!(
            "  {out:?}: the part is in {:?}; the two at rest at {at:?}. This says nothing of a restart.",
            where_is(w, part)
        );
    }
}

/// Shows: whether a held-up crew gets out back the way it came. The refusal doesn't name it.
#[test]
fn a_crew_held_up_over_where_its_frame_stood_carries_it_back() {
    at_each_change(&FRAME, End::Out(Out::Back));
}

/// The same, round where the frame stood.
#[test]
fn a_crew_held_up_over_where_its_frame_stood_carries_it_round() {
    at_each_change(&FRAME, End::Out(Out::Round));
}

/// A record of a set-down's answer while held up. A pass isn't a safe way out.
#[test]
fn a_crew_held_up_over_where_its_frame_stood_sets_it_down_as_a_record() {
    at_each_change(&FRAME, End::Out(Out::Down));
}

/// A record of both leaving while held up. A pass isn't a safe way out.
#[test]
fn a_crew_held_up_over_where_its_frame_stood_leaves_as_a_record() {
    at_each_change(&FRAME, End::Out(Out::Leave));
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
fn a_held_up_stair_flight_crew_follows_its_named_next() {
    at_each_change(&FLIGHT, End::HeldNext);
}

#[test]
fn a_stair_flight_taken_and_put_at_a_point_is_in_the_ground_where_it_is_alone() {
    at_each_change(&FLIGHT, End::Point);
}
