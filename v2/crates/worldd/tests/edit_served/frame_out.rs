//! #5652: crews held a lying frame and never placed it. Can everyone get out? Test only: it changes no product code and
//! writes no world state but by Souls' own orders and the creator's layout before anyone moves. The plan is on the issue.
//!
//! The readers are #5644's (`seated_loop.rs` at 7475c8444), unchanged: only the two lines that declare this module are
//! added to it. The layout is #5442's at 66735afb4, as `frame_out_layout.json`. Each walk and put is what the client's
//! own code gives for the served world (`seated_loop_client.mjs`). Every place that decides anything is read at rest by
//! [`try_rest`]. A walk's answer alone never says out, and a count of holders never says a part is held up.
use super::*;
use replica::effects::Effect;

const LAYOUT: &str = include_str!("frame_out_layout.json");
/// Each crew's frame by its title, in the order crews are numbered: 0 is A, 1 is B and 2 is C. Souls 2n and 2n + 1 are
/// crew n's front and back.
const TITLES: [&str; 3] = ["frame 1", "frame 2", "frame 3"];
const SLOTS: [&str; 3] = ["frame_1", "frame_2", "frame_3"];
/// The frame's size in its own frame, standing on its foot: half its width, its height, half its depth, µm.
const SIZE: [i64; 3] = [609_500, 3_658_000, 38_000];
/// A body's radius beside another body: nearer than this to a post it overlaps it, and nearer than twice this to
/// another body it overlaps that body, µm.
const BODY: i64 = 150_000;
/// How far a carrier or an overlap may be from #5442's, µm.
const LIMIT: i64 = 150_000;

/// Each crew's front and back, (x, z) µm, by their last body rows in #5442.
type Rows = [[(i64, i64); 2]; 3];
const SEED_1: Rows = [
    [(3_950_000, 3_377_000), (3_952_000, 7_723_000)],
    [(4_701_000, 6_275_000), (4_697_000, 9_887_000)],
    [(4_050_000, 13_597_000), (4_049_000, 9_305_000)],
];
const SEED_2: Rows = [
    [(3_950_000, 3_382_000), (3_952_000, 7_720_000)],
    [(4_836_000, 4_722_000), (4_842_000, 9_052_000)],
    [(3_950_000, 13_509_000), (3_943_000, 9_188_000)],
];
/// How far each point a Soul walks to is from its row, and which way, in order, µm: north is -z.
const POINTS: [(&str, i64, i64); 4] = [
    ("east", 1_500_000, 0),
    ("west", -1_500_000, 0),
    ("north", 0, -1_500_000),
    ("south", 0, 1_500_000),
];

/// Why a world or the whole job ends.
#[derive(Debug)]
enum Halt {
    /// The world refused a setup step, or the frames are not held.
    NotReached(String),
    /// A Soul that holds nothing was moved by the world: a result, and the end of this world only.
    World(String),
    /// A holder was moved: this world ends, and so does the job, so that it is read and posted before the next world.
    Holder(String),
    /// The whole job stops, and is kept.
    Stop(String),
}

fn not<T>(why: impl Into<String>) -> Result<T, Halt> {
    Err(Halt::NotReached(why.into()))
}

fn stop<T>(why: impl Into<String>) -> Result<T, Halt> {
    Err(Halt::Stop(why.into()))
}

type Pose = (Vec3, Quat);

fn along(turn: Quat, v: Vec3) -> Vec3 {
    turn.rotate(v).expect("a turned point")
}

/// How far `p` is on the plan from the nearer post of a frame lying at `pose`, µm: 0 inside or on one.
fn off_lying(pose: Pose, p: Vec3) -> i64 {
    let back = along(conj(pose.1), Vec3::new(p.x - pose.0.x, 0, p.z - pose.0.z));
    let dy = (-back.y).max(back.y - SIZE[1]).max(0);
    [-572_000, 572_000]
        .map(|x: i64| {
            let dx = ((back.x - x).abs() - 38_000).max(0);
            (i128::from(dx).pow(2) + i128::from(dy).pow(2)).isqrt() as i64
        })
        .into_iter()
        .min()
        .expect("two posts")
}

fn corners(pose: Pose) -> Vec<Vec3> {
    let mut out = Vec::new();
    for x in [-SIZE[0], SIZE[0]] {
        for y in [0, SIZE[1]] {
            for z in [-SIZE[2], SIZE[2]] {
                let c = along(pose.1, Vec3::new(x, y, z));
                out.push(v3(c.x + pose.0.x, c.y + pose.0.y, c.z + pose.0.z));
            }
        }
    }
    out
}

/// A frame's outline on the plan, square to the ground's axes, µm.
fn outline(pose: Pose) -> Square {
    let c = corners(pose);
    let (xs, zs) = (c.iter().map(|p| p.x), c.iter().map(|p| p.z));
    [
        xs.clone().min().unwrap(),
        xs.max().unwrap(),
        zs.clone().min().unwrap(),
        zs.max().unwrap(),
    ]
}

fn lowest(pose: Pose) -> i64 {
    corners(pose).iter().map(|p| p.y).min().unwrap()
}

/// Whether a frame's length is level (within 3 degrees).
fn level(pose: Pose) -> bool {
    along(pose.1, v3(0, 1_000_000, 0)).y.abs() < 52_000
}

fn middle(pose: Pose) -> Vec3 {
    let c = along(pose.1, Vec3::new(0, SIZE[1] / 2, 0));
    v3(c.x + pose.0.x, c.y + pose.0.y, c.z + pose.0.z)
}

/// How far two outlines overlap in x and in z, µm: not more than 0 in either when they don't overlap.
fn overlap_of(a: Square, b: Square) -> [i64; 2] {
    [
        a[1].min(b[1]) - a[0].max(b[0]),
        a[3].min(b[3]) - a[2].max(b[2]),
    ]
}

fn near(got: i64, want: i64, within: i64) -> bool {
    (got - want).abs() <= within
}

/// A frame lying with its top toward -z (`dir` -1) or +z, its middle over (x, z), as the world lays one.
fn lying_at((x, z): (i64, i64), dir: i64) -> Pose {
    let lie = Quat::new(1 << 29, -(1 << 29), -(1 << 29), -(1 << 29)).expect("a turn");
    let yaw = Quat::from_yaw_mdeg(if dir < 0 { 90_000 } else { 270_000 }).expect("a yaw");
    let turn = yaw.then(lie).expect("a turn");
    (v3(x, SIZE[2], z - dir * SIZE[1] / 2), turn)
}

/// Whether a Soul is out: its own walk worked ([`walked`]), and nobody was moved since the state was checked.
fn is_out(kind: u64, from: Vec3, at: Vec3, moved: bool) -> bool {
    walked(kind, Some(from), Some(at)) == Some(true) && !moved
}

/// One of the world's own moves: its part, the body moved, the event in full, and each (crew, load) that body held
/// just before or just after its part.
type Moved = (usize, Id, String, Vec<(Id, Id)>);

/// Follows part `n`'s effects on `track`, and gives each of the world's own moves in them.
fn moves_in_part(track: &mut Track, n: usize, effects: &[Effect]) -> Result<Vec<Moved>, String> {
    let moves = moves_in(effects.iter().map(|e| (n, e)))?;
    let held = |t: &Track| match moves.is_empty() {
        true => Vec::new(),
        false => held_by(&t.crews()),
    };
    let mut both = held(&*track);
    effects.iter().for_each(|e| track.apply(e));
    both.extend(held(&*track));
    Ok((moves.into_iter())
        .map(|(n, body, full)| {
            let mut had: Vec<(Id, Id)> = (both.iter().filter(|h| h.2 == body))
                .map(|h| (h.0, h.1))
                .collect();
            had.sort();
            had.dedup();
            (n, body, full, had)
        })
        .collect())
}

/// Every one of the world's own moves in `dir`'s log, with what each moved body held ([`moves_in_part`]).
fn all_moves(dir: &Path) -> Result<Vec<Moved>, String> {
    let mut track = Track::default();
    let mut out = Vec::new();
    for (n, p) in all_parts(dir).iter().enumerate() {
        out.extend(moves_in_part(&mut track, n, &p.effects)?);
    }
    Ok(out)
}

/// How a walk of one body ended: the word (field 2), how far off its point, mm (7), the nearest other body (11), and
/// all its fields.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Ended {
    word: String,
    off: Option<u64>,
    by: Option<Id>,
    full: String,
}

fn ended_of<'a>(effects: impl Iterator<Item = (usize, &'a Effect)>, body: Id) -> Vec<Ended> {
    let mut out = Vec::new();
    for (part, e) in effects {
        for ev in e.events.iter().flatten() {
            if ev.name.as_str() != answers::MOVE_ENDED || ev.fields.get(&1) != Some(&body.to_value())
            {
                continue;
            }
            out.push(Ended {
                word: match ev.fields.get(&2) {
                    Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                    Some(Value::Text(t)) => t.as_str().to_owned(),
                    other => format!("{other:?}"),
                },
                off: number(ev.fields.get(&7)),
                by: (ev.fields.get(&11)).and_then(|v| replica::effects::read_id(v).ok()),
                full: format!("{} (part {part})", said(&ev.fields)),
            });
        }
    }
    out
}

/// The place a refused put says it would be admitted from, in metres as the client writes it.
fn admitted(got: &Got) -> Option<String> {
    let (_, rest) = got.detail.split_once("admitted with the crew's node at x=")?;
    let (x, rest) = rest.split_once(" z=")?;
    let z = rest.split_once(" mm")?.0;
    let m = |s: &str| Some(format!("{}", s.parse::<i64>().ok()? as f64 / 1000.0));
    Some(format!("{},{}", m(x)?, m(z)?))
}

/// The point at which a take refused for the front's reach says to stand.
fn stand_at(got: &Got) -> Option<Vec3> {
    if got.reason != "part.grip-out-of-reach" || !got.detail.starts_with("the front stands ") {
        return None;
    }
    let rest = got.detail.split_once("next: stand at (")?.1;
    let mut n = rest.split_once(") mm")?.0.split(", ");
    let mut mm = || n.next()?.parse::<i64>().ok();
    let (x, z) = (mm()?, mm()?);
    Some(v3(x * 1000, 0, z * 1000))
}

fn copy_json(from: &Path, to: &Path) {
    std::fs::create_dir(to).expect("NO RESULT: a new entries folder");
    for f in std::fs::read_dir(from).expect("NO RESULT: the content") {
        let p = f.expect("NO RESULT: a file").path();
        let name = to.join(p.file_name().expect("a name"));
        match p.is_dir() {
            true => copy_json(&p, &name),
            false if p.extension().is_some_and(|x| x == "json") => {
                std::fs::copy(&p, &name).expect("NO RESULT: copied");
            }
            false => {}
        }
    }
}

/// A new world from the empty template with every content entry, as `run.sh --facts` seeds one, and `souls` Souls 2 m
/// apart from (0, 0). Its folder is a new one, `FRAME_OUT`/`tag`.
fn empty_world(tag: &str, souls: u64) -> Seeded {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let base = PathBuf::from(std::env::var_os("FRAME_OUT").expect("NO RESULT: FRAME_OUT"));
    let d = base.join(tag);
    std::fs::create_dir(&d).expect("NO RESULT: the world's folder is new");
    let dir = d.join("w");
    assert!(
        dir.as_os_str().len() <= 48,
        "NO RESULT: the world's path is too long"
    );
    copy_json(&root.join("content/kinds"), &d.join("entries"));
    let text = std::fs::read_to_string(root.join("worlds/templates/empty/facts.json"))
        .expect("NO RESULT: the template's facts");
    let facts = d.join("facts.json");
    std::fs::write(&facts, &text).expect("NO RESULT: the facts");
    let im = import_eden::load(&text).expect("NO RESULT: the template loads");
    let (w_root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let zone = import_eden::header(w_root, &im.rules)
        .expect("a header")
        .zone;
    let t = &im.tree;
    let wall = (t.handle(ground).and_then(|h| t.node(h)))
        .expect("the ground")
        .kind()
        .clone();
    let out = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["seed", "--facts"])
        .arg(&facts)
        .arg("--dir")
        .arg(&dir)
        .args(["--souls", &souls.to_string(), "--at", "0,0", "--entries"])
        .arg(d.join("entries"))
        .output()
        .expect("NO RESULT: seed runs");
    assert!(
        out.status.success(),
        "NO RESULT: seed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let meta = json::parse(&std::fs::read_to_string(dir.join("world.json")).unwrap()).unwrap();
    let scope: [u8; 16] = from_hex(meta.get("souls_scope").and_then(json::Value::str).unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    Seeded {
        dir,
        souls: (1..=souls)
            .map(|c| Id::new(Scope(scope), c).unwrap())
            .collect(),
        root: w_root,
        zone,
        ground,
        wall,
    }
}

/// What a frame should be, once the state has been checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Frame {
    /// Never taken here.
    Loose,
    /// Held by both members of its crew.
    Held,
    /// Put down by its crew: lying on the ground.
    Down,
}

/// The six Souls in #5442's layout.
struct Six {
    w: Seeded,
    run: Run,
    hands: Vec<Hand>,
    bodies: Vec<Id>,
    row: Id,
    frames: [Id; 3],
    slots: [u64; 3],
    crews: [Option<Id>; 3],
    want: [Frame; 3],
    what: String,
    /// The part after the state's check: before it, none.
    mark: Option<usize>,
    /// Everyone's place at the last record.
    seen: Vec<Vec3>,
    /// Each limit that is not met.
    off: Vec<String>,
}

impl Six {
    /// The layout, then each Soul's first walk, to z = -1.5 m (a Soul has no body until its first order, C3).
    fn new(tag: &str, what: &str) -> Result<Six, Halt> {
        let w = empty_world(tag, 6);
        let (creator_id, actor) = creator(0xa8);
        static_creator(&w, creator_id);
        let socket = socket_of(&w);
        let run = Run::start(&w.dir, &socket);
        let (_, rules) = served_copy(&w);
        let mut edits = Edits::on(&socket, actor);
        let batches = json::parse(LAYOUT).expect("the layout");
        let num = |o: &json::Value, k: &str| match o.get(k) {
            Some(json::Value::Int(n)) => i64::try_from(*n).expect("a number"),
            other => panic!("NO RESULT: {k}: {other:?}"),
        };
        let mut named: BTreeMap<String, Id> = BTreeMap::new();
        for batch in batches.arr().expect("batches") {
            let ops: Vec<Op> = (batch.arr().expect("its edits").iter().zip(1..))
                .map(|(o, name)| Op::Place {
                    name,
                    kind: full_kind(&rules, o.get("kind").and_then(json::Value::str).unwrap()),
                    parent: Ref::Node(w.ground),
                    at: Spot {
                        slot: None,
                        position: Vec3::new(num(o, "x"), num(o, "y"), num(o, "z")),
                        orientation: Quat::from_yaw_mdeg(num(o, "yaw").rem_euclid(360_000))
                            .expect("a yaw"),
                        support: Support::Surface {
                            surface: w.ground,
                            height: 0,
                        },
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                })
                .collect();
            let got = edits.send(&w, &ops);
            say!("{what}: SETUP: the creator's batch of {}: {got:?}", ops.len());
            if got.kind != 1 {
                return not(format!("the creator's batch: {got:?}"));
            }
            for (o, name) in batch.arr().unwrap().iter().zip(1..) {
                let title = o.get("title").and_then(json::Value::str).unwrap();
                named.insert(title.to_owned(), got.names[&name]);
            }
        }
        drop(edits);
        let entry = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../content/kinds/construction/deck_row_2.json"),
        )
        .expect("the plan's entry");
        let entry = json::parse(&entry).expect("the plan's entry");
        let places = entry.get("slots").and_then(json::Value::obj).unwrap();
        let slots = SLOTS.map(|s| {
            let k = places.iter().position(|(n, _)| n == s).expect("its place");
            u64::try_from(k).unwrap() + 1
        });
        let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
        for (k, h) in hands.iter_mut().enumerate() {
            h.walk_to(w.ground, v3(2 * M * k as i64, 0, -1_500_000));
            let got = socket_end(&mut h.s);
            say!("{what}: SETUP: Soul {k}'s first walk: {got:?}");
            if got.kind != 1 {
                return not(format!("Soul {k}'s first walk: {got:?}"));
            }
        }
        let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
        let mut s = Six {
            row: named["rack building"],
            frames: TITLES.map(|t| named[t]),
            slots,
            crews: [None; 3],
            want: [Frame::Loose; 3],
            what: what.to_owned(),
            mark: None,
            seen: Vec::new(),
            off: Vec::new(),
            w,
            run,
            hands,
            bodies,
        };
        say!(
            "{what}: Souls 0 to 5 are A's front and back, B's and C's: bodies {:?}; frames {:?}; the plan {}; its places {slots:?}",
            s.bodies.iter().map(|b| show(*b)).collect::<Vec<_>>(),
            s.frames.map(show),
            show(s.row)
        );
        s.record("after the layout and each Soul's first walk", &[0, 1, 2, 3, 4, 5])?;
        Ok(s)
    }

    fn parts(&self) -> Vec<replica::effects::Part> {
        all_parts(&self.w.dir)
    }

    fn rest(&self) -> Result<Vec<Vec3>, Halt> {
        try_rest(&self.w.dir, &socket_of(&self.w), &self.bodies, 30)
            .or_else(|e| stop(format!("UNDECIDED: the places can't be read: {e}")))
    }

    /// Where crew `c`'s frame is, held by arithmetic ([`frame_pose`]) and else by the tree, and whether it is held.
    fn pose(&self, c: usize) -> Result<(bool, Pose), Halt> {
        // With no crew, a thing that is no node's parent: the frame's own id.
        let crew = self.crews[c].unwrap_or(self.frames[c]);
        frame_pose(&self.w, (self.frames[c], crew))
            .or_else(|e| stop(format!("UNDECIDED: {}'s place can't be read: {e}", TITLES[c])))
    }

    /// Says everything that is read, and checks it. `own` are the Souls who may be anywhere else than at the last
    /// record: they walked, or their crew took a step. Anyone else who is has been moved.
    fn record(&mut self, when: &str, own: &[usize]) -> Result<Vec<Vec3>, Halt> {
        let what = format!("{}: RECORD: {when}", self.what);
        let at = self.rest()?;
        let (copy, _) = served_copy(&self.w);
        let t = copy.tree();
        let crews = crews_in(t, &self.bodies);
        let holds = holds(&self.w, &self.bodies);
        let who = |b: Id| (self.bodies.iter().position(|x| *x == b));
        let mut poses = Vec::new();
        for c in 0..3 {
            poses.push(self.pose(c)?);
        }
        for (k, p) in at.iter().enumerate() {
            let pairs: Vec<(usize, i64)> = (0..at.len())
                .filter(|o| *o != k && plan(*p, at[*o]) < 2 * BODY)
                .map(|o| (o, plan(*p, at[o])))
                .collect();
            say!(
                "{what}: Soul {k}: at {p:?}; {:?} µm from its last record; µm from frame 1, 2 and 3's nearest post {:?}; UNDER 300 mm from (Soul, µm) {pairs:?}",
                self.seen.get(k).map(|s| plan(*s, *p)),
                poses.iter().map(|f| off_lying(f.1, *p)).collect::<Vec<_>>()
            );
        }
        let mut broken = Vec::new();
        for c in 0..3 {
            let (frame, (held, pose)) = (self.frames[c], poses[c]);
            let node = t.handle(frame).and_then(|h| t.node(h));
            let place = node.as_ref().and_then(|n| n.place());
            let mine = holds.iter().filter(|h| h.load == frame);
            let by: Vec<(Id, Vec<Id>)> = mine.map(|h| (h.crew, h.by())).collect();
            let holders: Vec<usize> = (by.iter().flat_map(|x| x.1.iter()))
                .filter_map(|b| who(*b))
                .collect();
            let kept: Vec<_> = (crews.iter())
                .filter(|x| Some(x.crew) == self.crews[c] || x.parent == Some(frame))
                .map(|x| (show(x.crew), ("state", x.state), ("member links", x.links), ("kept", x.kept)))
                .collect();
            let reach: Vec<_> = (self.crews[c].and_then(|a| worldd::engine::holds_on(t, a)))
                .iter()
                .flat_map(|h| h.holds.clone())
                .filter_map(|x| {
                    let k = who(x.body)?;
                    let m = along(pose.1, x.middle());
                    let m = v3(m.x + pose.0.x, m.y + pose.0.y, m.z + pose.0.z);
                    Some((k, x.grip.clone(), plan(m, at[k]), m.y - at[k].y))
                })
                .collect();
            let parent = node.as_ref().and_then(|n| n.parent());
            let support = place.map(|p| p.support);
            say!(
                "{what}: {}: in its crew's hands {held}; holders by the tree's links and grips {holders:?} ({by:?}); its crews {kept:?}; joints {}; parent {:?} (the ground {}, its crew {:?}), slot {:?}, support {support:?}; foot {:?} turn {:?}, middle {:?}, outline {:?}, lowest {} µm, level {}; each hold its crew's grips name (Soul, grip, µm on the plan from its body, µm above its feet) {reach:?}",
                TITLES[c],
                joints_at(&self.w, frame),
                parent.map(show),
                show(self.w.ground),
                self.crews[c].map(show),
                node.and_then(|n| n.slot()),
                pose.0,
                pose.1.parts(),
                middle(pose),
                outline(pose),
                lowest(pose),
                level(pose)
            );
            let on_ground = Support::Surface {
                surface: self.w.ground,
                height: 0,
            };
            let ok = match self.want[c] {
                Frame::Loose => true,
                Frame::Held => {
                    let mut two = holders.clone();
                    two.sort();
                    held && two == [2 * c, 2 * c + 1]
                }
                Frame::Down => {
                    !held
                        && holders.is_empty()
                        && parent == Some(self.w.ground)
                        && support == Some(on_ground)
                        && level(pose)
                        && lowest(pose).abs() <= 2_000
                }
            };
            if !ok {
                broken.push(format!("{} should be {:?}", TITLES[c], self.want[c]));
            }
        }
        for a in 0..3 {
            for b in a + 1..3 {
                let by = overlap_of(outline(poses[a].1), outline(poses[b].1));
                say!(
                    "{what}: outlines of {} and {}: {by:?} µm (x, z), overlap {}",
                    TITLES[a],
                    TITLES[b],
                    by.iter().all(|d| *d > 0)
                );
            }
        }
        let parts = self.parts();
        let moves = all_moves(&self.w.dir)
            .or_else(|e| stop(format!("the world's moves can't be read: {e}")))?;
        say!(
            "{what}: {} parts; every move by the world, with what that Soul held (crew, load) {:?}; not moves {:?}; the world's output {:?}",
            parts.len(),
            (moves.iter())
                .map(|m| (who(m.1), m.0, &m.2, &m.3))
                .collect::<Vec<_>>(),
            asked_in(effects_of(&parts, 0), &self.bodies),
            self.run.heard(&self.bodies)
        );
        let seen = std::mem::replace(&mut self.seen, at.clone());
        if !self.run.failed.is_empty() {
            return stop(format!("the world says {:?}", self.run.failed));
        }
        if self.mark.is_some() && !broken.is_empty() {
            return stop(format!("{when}: {broken:?}"));
        }
        // A holder moved by the world ends its world at any time; anyone else, once the state has been checked.
        if let Some(m) = moves.iter().find(|m| !m.3.is_empty()) {
            return Err(Halt::Holder(format!(
                "{when}: THE WORLD MOVED A HOLDER: {m:?}"
            )));
        }
        let holds_now = |k: usize| holds.iter().any(|h| h.by().contains(&self.bodies[k]));
        let strayed: Vec<(usize, i64)> = (seen.iter().enumerate())
            .filter(|(k, s)| !own.contains(k) && plan(**s, at[*k]) > 1_000)
            .map(|(k, s)| (k, plan(*s, at[k])))
            .collect();
        if strayed.iter().any(|(k, _)| holds_now(*k)) {
            return Err(Halt::Holder(format!(
                "{when}: A HOLDER MOVED, REASON NOT KNOWN (Soul, µm): {strayed:?}"
            )));
        }
        let Some(mark) = self.mark else {
            if !strayed.is_empty() {
                self.off
                    .push(format!("moved, reason not known: {strayed:?}"));
            }
            return Ok(at);
        };
        let since: Vec<&Moved> = moves.iter().filter(|m| m.0 >= mark).collect();
        if !since.is_empty() || !strayed.is_empty() {
            return Err(Halt::World(format!(
                "{when}: one who holds nothing was moved: by the world {since:?}; reason not known {strayed:?}"
            )));
        }
        Ok(at)
    }

    /// The client's own answer to Soul `me`'s `req` about crew `c`'s frame: its walks, or, given the refusal `answer`,
    /// its exact next. Made as [`Loop::client`] makes it, for any of the three crews.
    fn client(
        &self,
        (c, me): (usize, usize),
        req: &str,
        clear: bool,
        answer: Option<&Got>,
    ) -> Result<String, Halt> {
        let (copy, _) = served_copy(&self.w);
        let t = copy.tree();
        let g = t.handle(self.w.ground).unwrap();
        let mut rows: Vec<String> = Vec::new();
        let mut row = |id: Id, parent: Id, slot: Option<u64>, kind: &str, p: Vec3, q: Quat| {
            let [w, x, y, z] = q.parts();
            rows.push(format!(
                "{{\"id\":\"{}\",\"parent\":\"{}\",\"slot\":{},\"kind\":\"{kind}\",\"pos\":[{},{},{}],\"rot\":[{w},{x},{y},{z}]}}",
                whole_id(id),
                whole_id(parent),
                slot.map_or("null".into(), |s| s.to_string()),
                p.x,
                p.y,
                p.z
            ));
        };
        for h in t.children(g).unwrap() {
            let n = t.node(*h).unwrap();
            if self.bodies.contains(&n.id()) {
                continue;
            }
            for (h, parent) in std::iter::once((*h, self.w.ground))
                .chain(t.children(*h).unwrap_or(&[]).iter().map(|k| (*k, n.id())))
            {
                let n = t.node(h).unwrap();
                let pose = match n.id() == self.frames[c] {
                    true => Some(self.pose(c)?.1),
                    false => xform_to(t, h, g).ok().map(|x| (x.pos, x.rot)),
                };
                if let Some((p, q)) = pose {
                    row(n.id(), parent, n.slot(), plain(n.kind().as_str()), p, q);
                }
            }
        }
        for (b, p) in self.bodies.iter().zip(last_rows(&self.w.dir, &self.bodies)) {
            row(*b, self.w.ground, None, "humanoid", p, Quat::IDENTITY);
        }
        let ends = match self.crews[c] {
            Some(_) => [2 * c, 2 * c + 1],
            None => [me, me],
        };
        let refused = answer.map_or(String::new(), |a| {
            let text = |s: &str| json::Value::s(s).to_json();
            format!(
                ",\"answer\":{{\"ok\":false,\"code\":{},\"detail\":{}}}",
                text(&a.reason),
                text(&a.detail)
            )
        });
        let snap = format!(
            "{{\"ground\":\"{}\",\"me\":\"{}\",\"req\":{req},\"held\":\"{}\",\"ends\":[\"{}\",\"{}\"],\"clear\":{clear}{refused},\"rows\":[{}],\"kinds\":{}}}",
            whole_id(self.w.ground),
            whole_id(self.bodies[me]),
            whole_id(self.frames[c]),
            whole_id(self.bodies[ends[0]]),
            whole_id(self.bodies[ends[1]]),
            rows.join(","),
            kinds_json()
        );
        let base = Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut child = Command::new("node")
            .arg(base.join("tests/edit_served/seated_loop_client.mjs"))
            .arg(base.join("../../client/src/carry/carry.mjs"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("NO RESULT: the client's script starts");
        (child.stdin.take().unwrap())
            .write_all(snap.as_bytes())
            .expect("NO RESULT: the client's script reads");
        let out = child.wait_with_output().expect("NO RESULT: its answer");
        assert!(
            out.status.success(),
            "NO RESULT: the client's script failed"
        );
        let text = String::from_utf8(out.stdout).unwrap().trim().to_owned();
        say!(
            "{}: the client's answer to Soul {me}'s {req} (clear {clear}, a refusal {}): {text}",
            self.what,
            answer.is_some()
        );
        Ok(text)
    }

    /// The one walk in the client's answer (its point and any heading), and whether another step follows it.
    fn walk_in(text: &str) -> Result<(BTreeMap<u64, Value>, bool), Halt> {
        let j = json::parse(text).expect("NO RESULT: the client's answer");
        let n = |v: &json::Value| match v {
            json::Value::Int(i) => i64::try_from(*i).unwrap(),
            v => v.to_json().parse::<f64>().unwrap() as i64,
        };
        let arr = |v: Option<&json::Value>| match v {
            Some(json::Value::Arr(a)) => Some(Value::Array(a.iter().map(|x| int(n(x))).collect())),
            _ => None,
        };
        let walks = j.get("walks").and_then(json::Value::arr).unwrap_or(&[]);
        let [walk] = walks else {
            return not(format!("the client gives no one walk: {text}"));
        };
        let Some(goal) = arr(walk.get("1")) else {
            return not(format!("a walk with no point: {text}"));
        };
        let mut p = BTreeMap::from([(1, goal)]);
        if let Some(h) = arr(walk.get("3")) {
            p.insert(3, h);
        }
        Ok((p, text.contains("\"then\":true")))
    }

    /// Soul `k`'s own walk to `to`, naming no crew: its whole answer.
    fn own(&mut self, k: usize, to: Vec3) -> Got {
        self.hands[k].crew = None;
        self.hands[k].walk_to(self.w.ground, to);
        socket_end(&mut self.hands[k].s)
    }

    /// Soul `me` walks to its end of crew `c`'s frame, as `carry grip` does. A refusal's first named next is followed once.
    fn grip(&mut self, c: usize, me: usize, end: &str, from: Option<&str>) -> Result<(), Halt> {
        let from = from.map_or(String::new(), |f| format!(",\"from\":\"{f}\""));
        let req = format!(
            "{{\"kind\":\"carry\",\"do\":\"grip\",\"thing\":\"{}\",\"end\":\"{end}\"{from}}}",
            whole_id(self.frames[c])
        );
        let (p, _) = Self::walk_in(&self.client((c, me), &req, true, None)?)?;
        let Some(Value::Array(to)) = p.get(&1) else {
            return not("a grip's walk has no point");
        };
        let um = |v: &Value| replica::sky::as_int(v).expect("a number");
        let to = v3(um(&to[0]), 0, um(&to[2]));
        let mut got = self.own(me, to);
        say!("{}: Soul {me}'s walk to its {end} at {to:?}: {got:?}", self.what);
        if got.kind != 1
            && let Some((next, to)) = nexts_of(&got, to, (M, 0)).into_iter().next()
        {
            got = self.own(me, to);
            say!("{}: its next, {next}, to {to:?}: {got:?}", self.what);
        }
        match got.kind {
            1 => Ok(()),
            _ => not(format!("Soul {me}'s walk to its {end}: {got:?}")),
        }
    }

    /// Soul `k`'s order in crew `c`, which the setup needs: its answer, or that the state isn't reached.
    fn need(
        &mut self,
        (c, k): (usize, usize),
        verb: &str,
        p: BTreeMap<u64, Value>,
    ) -> Result<Got, Halt> {
        let crew = self.crews[c].expect("its crew");
        let got = self.hands[k].act(verb, crew, p);
        say!("{}: Soul {k}'s {verb}: {got:?}", self.what);
        match got.kind {
            1 => Ok(got),
            _ => not(format!("Soul {k}'s {verb}: {got:?}")),
        }
    }

    /// `carry open <frame> --to <plan> <place>` by crew `c`'s front: its walk to its place, a crew proposed, joined at
    /// the front, and its goal named.
    fn open(&mut self, c: usize) -> Result<(), Halt> {
        let front = 2 * c;
        self.grip(c, front, "front", None)?;
        let pin = pinned_activity(&self.w, "mars:carry_activity");
        let got = self.hands[front].act(
            "activity:propose",
            self.w.ground,
            BTreeMap::from([(1, pin)]),
        );
        say!("{}: Soul {front}'s activity:propose: {got:?}", self.what);
        if got.kind != 1 {
            return not(format!("Soul {front}'s activity:propose: {got:?}"));
        }
        let crew = (self.parts().iter())
            .flat_map(|p| p.effects.iter())
            .filter(|e| got.entries.contains(&e.envelope.sequence))
            .find_map(|e| match &e.body {
                replica::effects::Body::Changes(cs) => cs.iter().find_map(|x| match &x.change {
                    replica::effects::Change::Create { node, kind, .. }
                        if kind.as_str().starts_with(CREW_KIND) =>
                    {
                        Some(*node)
                    }
                    _ => None,
                }),
                _ => None,
            });
        let Some(crew) = crew else {
            return not("the proposal's crew has no node");
        };
        self.crews[c] = Some(crew);
        self.join(c, front, "mars:front")?;
        let goal = BTreeMap::from([
            (1, self.row.to_value()),
            (2, Value::Uint(self.slots[c])),
            (3, self.frames[c].to_value()),
        ]);
        self.need((c, front), "carry:goal", goal)?;
        Ok(())
    }

    fn join(&mut self, c: usize, k: usize, role: &str) -> Result<(), Halt> {
        let role = Value::Text(Name::new(role).unwrap());
        self.need((c, k), "activity:join", BTreeMap::from([(1, role)]))?;
        Ok(())
    }

    /// `join <crew>` by crew `c`'s back: its walk to its place, the join at the back, and the start.
    fn back(&mut self, c: usize, from: Option<&str>) -> Result<(), Halt> {
        let k = 2 * c + 1;
        self.grip(c, k, "back", from)?;
        self.join(c, k, "mars:back")?;
        self.need((c, k), "activity:start", BTreeMap::new())?;
        self.record(&format!("after crew {c} started"), &[2 * c, k])?;
        Ok(())
    }

    /// `part take` by crew `c`'s front; one refused for the front's reach has the point it names walked to, once, and
    /// is asked again.
    fn take(&mut self, c: usize) -> Result<(), Halt> {
        let p = BTreeMap::from([(1, self.frames[c].to_value())]);
        let crew = self.crews[c].expect("its crew");
        let got = self.hands[2 * c].act("part:take", crew, p.clone());
        say!("{}: crew {c}'s take: {got:?}", self.what);
        if got.kind != 1 {
            let Some(to) = stand_at(&got) else {
                return not(format!("crew {c}'s take: {got:?}"));
            };
            let walk = self.own(2 * c, to);
            say!("{}: its next, to {to:?}: {walk:?}", self.what);
            self.need((c, 2 * c), "part:take", p)?;
        }
        self.record(&format!("after crew {c}'s take"), &[2 * c, 2 * c + 1])?;
        Ok(())
    }

    /// `carry to <crew> <plan> <place>`, by a clear point first when the client was given one.
    fn to_place(&self, c: usize, via: Option<&str>) -> String {
        let via = via.map_or(String::new(), |v| format!(",\"via\":\"{v}\""));
        format!(
            "{{\"kind\":\"carry\",\"do\":\"to\",\"crew\":\"{}\",\"where\":\"{}\",\"slot\":\"{}\"{via}}}",
            whole_id(self.crews[c].expect("its crew")),
            whole_id(self.row),
            SLOTS[c]
        )
    }

    /// Sends the crew's walk that the client gives for `req`, and doesn't wait for its answer: whether another step
    /// follows, and the part after it was sent.
    fn send_walk(&mut self, c: usize, req: &str, clear: bool) -> Result<(bool, usize), Halt> {
        let (mut p, then) = Self::walk_in(&self.client((c, 2 * c), req, clear, None)?)?;
        p.insert(4, self.crews[c].expect("its crew").to_value());
        let mark = self.parts().len();
        say!("{}: crew {c}'s walk, for {req}: sent {p:?}", self.what);
        self.hands[2 * c].send("eden:walk", self.w.ground, p);
        Ok((then, mark))
    }

    /// The answer to crew `c`'s walk, and how it ended in the log.
    fn walk_end(&mut self, c: usize, mark: usize) -> (Got, Vec<Ended>) {
        let got = socket_end(&mut self.hands[2 * c].s);
        // The end is in the log by the time that everyone is at rest.
        let rest = self.rest();
        let ended = ended_of(effects_of(&self.parts(), mark), self.bodies[2 * c]);
        say!(
            "{}: crew {c}'s walk: {got:?}; how it ended {ended:?}; at rest {:?}",
            self.what,
            rest.as_ref().ok()
        );
        (got, ended)
    }

    /// The answer to crew `c`'s first step, which the client follows with its next walk at once.
    fn step_end(&mut self, c: usize) -> Got {
        let got = socket_end(&mut self.hands[2 * c].s);
        say!("{}: crew {c}'s first step: {got:?}", self.what);
        got
    }

    /// The crew's whole `carry to` as the client sends it: a first step, when it gives one, then the rest. One held up
    /// or blocked has its exact next followed once. Its last answer and its end, and how many walks went before it.
    fn carry(&mut self, c: usize) -> Result<(Got, Vec<Ended>, usize), Halt> {
        let mut req = self.to_place(c, None);
        let mut steps = 0;
        for tries in 0..2 {
            let (then, mark) = self.send_walk(c, &req, true)?;
            let (got, ended) = match then {
                false => self.walk_end(c, mark),
                true => {
                    let got = self.step_end(c);
                    if got.kind == 1 {
                        steps += 1;
                        let (_, mark) = self.send_walk(c, &req, false)?;
                        self.walk_end(c, mark)
                    } else {
                        (got, Vec::new())
                    }
                }
            };
            if got.kind == 1 || tries == 1 {
                return Ok((got, ended, steps));
            }
            let via = match got.reason.as_str() {
                "souls:carry-blocked" => {
                    let crew = self.crews[c].expect("its crew");
                    let key = format!(", then carry to {} ", show(crew));
                    let via = (got.detail.split_once(&key))
                        .and_then(|(_, rest)| rest.split([' ', ';']).next())
                        .map(|p| p.trim_end_matches(',').to_owned());
                    if via.is_some() {
                        let p = BTreeMap::from([(1, self.frames[c].to_value())]);
                        self.need((c, 2 * c), "part:take", p)?;
                    }
                    via
                }
                answers::CREW_HELD_UP => {
                    let text = self.client((c, 2 * c), &req, true, Some(&got))?;
                    let j = json::parse(&text).expect("NO RESULT: the client's next");
                    let next = j.get("next").and_then(json::Value::str).unwrap_or("");
                    (next.split_once(" --via ")).map(|(_, v)| v.trim_end_matches('`').to_owned())
                }
                _ => None,
            };
            let Some(via) = via else {
                return Ok((got, ended, steps));
            };
            req = self.to_place(c, Some(&via));
        }
        unreachable!("the second try returns")
    }

    /// `part put` by crew `c`'s front, as the client asks it: one refused with a place it would be admitted from has
    /// the crew walk there, and is asked once more. Its answers.
    fn put(&mut self, c: usize) -> Result<Vec<Got>, Halt> {
        let crew = self.crews[c].expect("its crew");
        let p = BTreeMap::from([
            (1, self.row.to_value()),
            (2, Value::Uint(self.slots[c])),
        ]);
        let first = self.hands[2 * c].act("part:put", crew, p.clone());
        say!("{}: crew {c}'s put: {first:?}", self.what);
        let at = match (first.kind, first.reason.as_str()) {
            (2, "part.grip-out-of-reach") => admitted(&first),
            _ => None,
        };
        let Some(at) = at else {
            return Ok(vec![first]);
        };
        let req = format!(
            "{{\"kind\":\"carry\",\"do\":\"to\",\"crew\":\"{}\",\"where\":\"{at}\"}}",
            whole_id(crew)
        );
        let (_, mark) = self.send_walk(c, &req, false)?;
        let got = socket_end(&mut self.hands[2 * c].s);
        say!(
            "{}: crew {c}'s walk to where its put would be admitted, {at}: {got:?}; how it ended so far {:?}",
            self.what,
            ended_of(effects_of(&self.parts(), mark), self.bodies[2 * c])
        );
        if got.kind != 1 {
            return Ok(vec![first]);
        }
        let again = self.hands[2 * c].act("part:put", crew, p);
        say!(
            "{}: crew {c}'s put, asked again: {again:?}; the client's next for it: {:?}",
            self.what,
            admitted(&again)
        );
        Ok(vec![first, again])
    }

    /// Notes crew `c`'s puts when they aren't `count` refusals of `part.grip-out-of-reach`.
    fn puts_match(&mut self, c: usize, puts: &[Got], count: usize) {
        let refused = (puts.iter()).all(|g| (g.kind, g.reason.as_str()) == (2, "part.grip-out-of-reach"));
        if puts.len() != count || !refused {
            self.off.push(format!(
                "crew {c}'s puts are not {count} refused part.grip-out-of-reach: {puts:?}"
            ));
        }
    }

    /// Crew `c`'s front asks for a walk of its own, 1 m east, while it holds: that must be refused `in-a-crew`, and name
    /// its leave.
    fn bound(&mut self, c: usize) -> Result<(), Halt> {
        let k = 2 * c;
        let from = self.rest()?[k];
        let got = self.own(k, v3(whole(from.x + M), 0, whole(from.z)));
        let crew = self.crews[c].expect("its crew");
        let leave = format!("try: activity:leave {}", show(crew));
        let named = got.detail.contains(&leave);
        say!(
            "{}: Soul {k}'s own walk while it holds: {got:?}; it names its leave {named}",
            self.what
        );
        if (got.kind, got.reason.as_str()) != (2, "in-a-crew") || !named {
            self.off.push(format!(
                "Soul {k}'s own walk is not refused in-a-crew with its leave: {got:?}"
            ));
        }
        self.record(&format!("after Soul {k}'s refused walk"), &[k])?;
        Ok(())
    }

    /// Crew `c`'s whole carry was answered done; how it ended is said, and is no limit.
    fn carried(&self, c: usize, got: &Got, ended: &[Ended]) -> Result<(), Halt> {
        say!("{}: crew {c}'s carry: {got:?}; {ended:?}", self.what);
        match got.kind {
            1 => Ok(()),
            _ => not(format!("crew {c}'s carry: {got:?}")),
        }
    }

    /// Crew `c` opens, fills, takes its frame, carries it, asks for its put as the client does, and is refused
    /// `in-a-crew`.
    fn whole_way(&mut self, c: usize) -> Result<(), Halt> {
        self.open(c)?;
        self.back(c, None)?;
        self.take(c)?;
        let (got, ended, _) = self.carry(c)?;
        self.carried(c, &got, &ended)?;
        let both = [2 * c, 2 * c + 1];
        self.record(&format!("after crew {c}'s carry"), &both)?;
        let puts = self.put(c)?;
        self.puts_match(c, &puts, 2);
        self.record(&format!("after crew {c}'s puts"), &both)?;
        self.bound(c)
    }

    /// Case 1's steps, in #5442's order.
    fn case_1(&mut self) -> Result<(), Halt> {
        self.whole_way(0)?;
        self.open(1)?;
        self.back(1, Some("1.443"))?;
        self.take(1)?;
        self.open(2)?;
        self.back(2, None)?;
        let (got, ended, steps) = self.carry(1)?;
        let short = ended.last().is_some_and(|e| {
            e.word == answers::DONE_SHORT
                && e.off
                    .is_some_and(|mm| near(mm as i64 * 1000, 814_000, LIMIT))
                && e.by == Some(self.bodies[1])
        });
        say!("{}: B's carry had {steps} first steps", self.what);
        if got.kind != 1 || !short {
            self.off.push(format!(
                "B's walk didn't end as #5442's: {got:?}, {ended:?}"
            ));
        }
        self.record("after B's carry", &[2, 3])?;
        self.take(2)?;
        let req = self.to_place(2, None);
        let (then, mark) = self.send_walk(2, &req, true)?;
        std::thread::sleep(Duration::from_millis(550));
        let puts = self.put(1)?;
        self.puts_match(1, &puts, 1);
        let (mut got, mut ended) = self.walk_end(2, mark);
        if got.kind == 1 && then {
            let (_, mark) = self.send_walk(2, &req, false)?;
            (got, ended) = self.walk_end(2, mark);
        }
        self.carried(2, &got, &ended)?;
        self.record("after B's put and C's carry", &[2, 3, 4, 5])?;
        self.bound(1)?;
        let puts = self.put(2)?;
        self.puts_match(2, &puts, 2);
        self.record("after C's puts", &[4, 5])?;
        self.bound(2)
    }

    /// Case 2's steps, in #5442's order.
    fn case_2(&mut self) -> Result<(), Halt> {
        self.whole_way(0)?;
        self.open(1)?;
        self.back(1, None)?;
        self.open(2)?;
        self.back(2, None)?;
        self.take(2)?;
        let (got, ended, _) = self.carry(2)?;
        self.carried(2, &got, &ended)?;
        self.record("after C's carry", &[4, 5])?;
        self.take(1)?;
        let req = self.to_place(1, None);
        let (then, mark) = self.send_walk(1, &req, true)?;
        if then {
            let got = self.step_end(1);
            if got.kind != 1 {
                return not(format!("B's first walk: {got:?}"));
            }
            self.send_walk(1, &req, false)?;
        } else {
            self.off.push("B's carry has no first walk".to_owned());
        }
        std::thread::sleep(Duration::from_millis(2_550));
        let puts = self.put(2)?;
        self.puts_match(2, &puts, 2);
        // From its first walk on: that one's end, then the long one's.
        let (got, ended) = self.walk_end(1, mark);
        if then && ended.first().is_none_or(|e| e.word != "done") {
            self.off
                .push(format!("B's first walk didn't end done: {ended:?}"));
        }
        if (got.kind, got.reason.as_str()) != (2, "act.timed-out") {
            self.off.push(format!(
                "B's long walk isn't act.timed-out: {got:?}, {ended:?}"
            ));
        }
        self.record("after B's long walk and C's puts", &[2, 3, 4, 5])?;
        self.bound(2)
    }

    /// Whether the state is `case`'s, with `rows` and the crews `of` it. Ok says whether it is (or why not), and who
    /// overlaps a frame that their own crew doesn't hold, or another Soul.
    fn check(
        &mut self,
        case: usize,
        rows: &Rows,
        of: &[usize],
    ) -> Result<(Vec<String>, Vec<String>), Halt> {
        let at = self.record("the state's check", &[])?;
        let all = holds(&self.w, &self.bodies);
        let (copy, _) = served_copy(&self.w);
        let crews = crews_in(copy.tree(), &self.bodies);
        let mut poses = BTreeMap::new();
        for &c in of {
            let (held, pose) = self.pose(c)?;
            let crew = self.crews[c];
            let mut by: Vec<Id> = (all.iter())
                .filter(|h| Some(h.crew) == crew && h.load == self.frames[c])
                .flat_map(|h| h.by())
                .collect();
            let mut both = self.bodies[2 * c..2 * c + 2].to_vec();
            by.sort();
            both.sort();
            if !held || by != both || !level(pose) {
                return not(format!(
                    "{} isn't held lying by both of its crew: {held}, {by:?}, level {}",
                    TITLES[c],
                    level(pose)
                ));
            }
            let kept = (crews.iter().find(|x| Some(x.crew) == crew)).map(|x| x.kept);
            if kept != Some(0) {
                self.off.push(format!("{} has kept {kept:?}", TITLES[c]));
            }
            poses.insert(c, pose);
            self.want[c] = Frame::Held;
            for (end, (x, z)) in rows[c].iter().enumerate() {
                let off = plan(at[2 * c + end], v3(*x, 0, *z));
                say!(
                    "{}: CHECK: Soul {} is {off} µm from its row",
                    self.what,
                    2 * c + end
                );
                if off > LIMIT {
                    self.off
                        .push(format!("Soul {} is {off} µm from its row", 2 * c + end));
                }
            }
        }
        if case != 3 {
            let (pair, want) = match case {
                1 => ([1, 2], [568_000, 288_000]),
                _ => ([0, 1], [325_000, 2_322_000]),
            };
            let by = overlap_of(outline(poses[&pair[0]]), outline(poses[&pair[1]]));
            say!("{}: CHECK: the outlines overlap {by:?} µm, for {want:?}", self.what);
            if !(0..2).all(|i| by[i] > 0 && near(by[i], want[i], LIMIT)) {
                self.off
                    .push(format!("the outlines overlap {by:?} µm, not {want:?}"));
            }
        }
        if case == 1 {
            let off = [(3, 2), (5, 1)].map(|(k, c)| off_lying(poses[&c], at[k]));
            say!("{}: CHECK: Bb and Cb are {off:?} µm from the other's post", self.what);
            if off.iter().any(|d| *d >= BODY) {
                self.off
                    .push(format!("Bb and Cb are {off:?} µm from the other's post"));
            }
        }
        let moves = all_moves(&self.w.dir)
            .or_else(|e| stop(format!("the world's moves can't be read: {e}")))?;
        if !moves.is_empty() {
            self.off.push(format!("moved by the world: {moves:?}"));
        }
        let mut over = Vec::new();
        for (k, p) in at.iter().enumerate() {
            for (c, pose) in poses.iter().filter(|(c, _)| **c != k / 2) {
                let d = off_lying(*pose, *p);
                if d < BODY {
                    over.push(format!("Soul {k} is {d} µm from {}'s post", TITLES[*c]));
                }
            }
            for (o, q) in at.iter().enumerate().skip(k + 1) {
                let d = plan(*p, *q);
                if d < 2 * BODY {
                    over.push(format!("Souls {k} and {o} are {d} µm apart"));
                }
            }
        }
        self.mark = Some(self.parts().len());
        Ok((self.off.clone(), over))
    }

    /// Crew `c`'s frame is put down by Soul `k`'s `verb`, on the whole crew's behalf or its own.
    fn down(&mut self, k: usize, verb: &str) -> Result<(), Halt> {
        let (c, crew) = (k / 2, self.crews[k / 2].expect("its crew"));
        let when = format!("after Soul {k}'s {verb}");
        self.record(&format!("before Soul {k}'s {verb}"), &[])?;
        let mut got = self.hands[k].act(verb, crew, BTreeMap::new());
        say!("{}: TRY: Soul {k}'s {verb}: {got:?}", self.what);
        if got.kind != 1 && (got.detail.contains("next:") || got.detail.contains("try:")) {
            self.rest()?;
            got = self.hands[k].act(verb, crew, BTreeMap::new());
            say!("{}: TRY: Soul {k}'s {verb}, asked again: {got:?}", self.what);
        }
        if got.kind != 1 {
            self.want[c] = Frame::Held;
            self.record(&when, &[])?;
            return stop(format!("Soul {k}'s {verb} is refused: {got:?}"));
        }
        let t0 = Instant::now();
        while self.pose(c)?.0 && t0.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(200));
        }
        self.want[c] = Frame::Down;
        self.record(&when, &[2 * c, 2 * c + 1])?;
        Ok(())
    }

    /// Soul `k`'s own walk to `to`: whether it is out, with its whole answer.
    fn try_walk(&mut self, k: usize, to: Vec3, how: &str) -> Result<(bool, Got), Halt> {
        let from = self.rest()?[k];
        let mark = self.parts().len();
        let got = self.own(k, to);
        let at = self.record(&format!("after Soul {k}'s own walk, {how}"), &[k]);
        // Whatever the record found, the walk's own facts are said first.
        let now = self.seen.get(k).copied().unwrap_or(from);
        let out = is_out(got.kind, from, now, at.is_err());
        say!(
            "{}: WALK: Soul {k}, {how}: from {from:?} to {to:?}: {got:?}; how it ended {:?}; now at rest {now:?}, {} µm from its start and {} µm from its point (a done isn't an arrival); checks passed {}: OUT {out}",
            self.what,
            ended_of(effects_of(&self.parts(), mark), self.bodies[k]),
            plan(from, now),
            plan(now, to),
            at.is_ok()
        );
        at?;
        Ok((out, got))
    }

    /// Soul `k` walks to the four points beside its row, in order, until it's out; each refusal's exact nexts are each
    /// followed once. Not out after all of them is a stop.
    fn walk_away(&mut self, k: usize, rows: &Rows) -> Result<String, Halt> {
        let (x, z) = rows[k / 2][k % 2];
        let mut tried = Vec::new();
        for (way, dx, dz) in POINTS {
            let to = v3(x + dx, 0, z + dz);
            let from = self.rest()?[k];
            if plan(from, to) < M {
                say!("{}: Soul {k}'s point {way} is skipped: {} µm away", self.what, plan(from, to));
                tried.push(format!("{way} skipped"));
                continue;
            }
            let (out, got) = self.try_walk(k, to, way)?;
            tried.push(format!("{way}: {} {}", got.kind, got.reason));
            if out {
                return Ok(format!("Soul {k} OUT by its own walk {way} (tried {tried:?})"));
            }
            if got.kind == 1 {
                continue;
            }
            for (next, to) in nexts_of(&got, to, (dx, dz)) {
                let how = format!("{way}, its next: {next}");
                let (out, got) = self.try_walk(k, to, &how)?;
                tried.push(format!("{how}: {} {}", got.kind, got.reason));
                if out {
                    return Ok(format!("Soul {k} OUT by {how} (tried {tried:?})"));
                }
            }
        }
        stop(format!("Soul {k} IS NOT OUT in the ways tried: {tried:?}"))
    }
}

/// One crew's turn: who puts its frame down and how, then who walks, in order.
type Turn = (usize, &'static str, [usize; 2]);
const DOWN: &str = "carry:set-down";
const LEAVE: &str = "activity:leave";
/// Each world: its case, and each crew's turn in order. Only the first turn is tried on the state itself.
const WORLDS: [(usize, &[Turn]); 7] = [
    (1, &[(3, DOWN, [3, 2]), (5, DOWN, [5, 4]), (1, DOWN, [1, 0])]),
    (1, &[(3, LEAVE, [3, 2]), (5, LEAVE, [5, 4]), (1, LEAVE, [1, 0])]),
    (1, &[(5, LEAVE, [5, 4]), (3, LEAVE, [3, 2]), (1, LEAVE, [1, 0])]),
    (1, &[(2, LEAVE, [2, 3]), (4, LEAVE, [4, 5]), (0, LEAVE, [0, 1])]),
    (3, &[(0, DOWN, [0, 1]), (4, DOWN, [4, 5])]),
    (3, &[(0, LEAVE, [0, 1]), (4, LEAVE, [4, 5])]),
    (2, &[(2, LEAVE, [2, 3]), (1, LEAVE, [1, 0]), (5, LEAVE, [5, 4])]),
];

/// World `n` (from 1): what it says, and whether its state counted for its try (its case, or one that overlaps).
fn one_world(n: usize, case: usize, turns: &[Turn]) -> Result<(String, bool), Halt> {
    let what = format!("WORLD {n}, CASE {case}");
    let (rows, of): (&Rows, &[usize]) = match case {
        1 => (&SEED_1, &[0, 1, 2]),
        2 => (&SEED_2, &[0, 1, 2]),
        _ => (&SEED_2, &[0, 2]),
    };
    let mut s = Six::new(&format!("w{n}"), &what)?;
    match case {
        1 => s.case_1()?,
        2 => s.case_2()?,
        _ => of.iter().try_for_each(|c| s.whole_way(*c))?,
    }
    let (off, over) = s.check(case, rows, of)?;
    let state = match off.is_empty() {
        true => format!("CASE {case} REACHED"),
        false => "DIFFERENT CASE".to_owned(),
    };
    say!("{what}: {state}; limits not met {off:?}; overlapping {over:?}");
    if !off.is_empty() && over.is_empty() {
        return Ok((
            format!("{state}, and nobody overlaps: not tested; {off:?}"),
            false,
        ));
    }
    let mut results = Vec::new();
    for (t, (k, verb, walkers)) in turns.iter().enumerate() {
        let order = match t {
            0 => "first, on the state itself".to_owned(),
            _ => format!("after {t} other crew(s) had acted"),
        };
        let mut turn = || -> Result<(), Halt> {
            s.down(*k, verb)?;
            for w in walkers {
                let said = s.walk_away(*w, rows)?;
                say!("{what}: RESULT: {order}, after Soul {k}'s {verb}: {said}");
                results.push(format!("{order}, after Soul {k}'s {verb}: {said}"));
            }
            Ok(())
        };
        match turn() {
            Ok(()) => {}
            Err(Halt::World(why)) => {
                results.push(format!("{order}: THIS WORLD STOPPED: {why}; the rest not tested"));
                break;
            }
            Err(Halt::Holder(why)) => {
                return Err(Halt::Holder(format!(
                    "{state}: {order}: {why}; the rest not tested; before it {results:?}"
                )));
            }
            Err(Halt::NotReached(why) | Halt::Stop(why)) => {
                return stop(format!("{state}: {order}: {why}; before it {results:?}"));
            }
        }
    }
    Ok((format!("{state}; {off:?}; {over:?}; {results:?}"), true))
}

/// The tries of the worlds that `FRAME_WORLDS` lists (such as `4,5`), one at a time, in [`WORLDS`]' order. The first
/// stop ends them all, and so does a holder's move, which is read and posted before the next. A case whose first world
/// here is neither its state nor one where someone overlaps has no more worlds.
#[test]
#[ignore = "#5652's tries: the known answers must have passed (FRAME_OUT names a new folder)"]
fn frame_1_tries() {
    let chosen: Vec<usize> = (std::env::var("FRAME_WORLDS").expect("NO RESULT: FRAME_WORLDS"))
        .split(',')
        .map(|n| n.parse().expect("NO RESULT: a world's number"))
        .collect();
    assert!(
        (chosen.iter()).all(|n| (1..=WORLDS.len()).contains(n)),
        "NO RESULT: {chosen:?}"
    );
    let mut results: Vec<String> = Vec::new();
    let mut given_up: Vec<usize> = Vec::new();
    let mut first: Vec<usize> = Vec::new();
    for (n, (case, turns)) in WORLDS.iter().enumerate().map(|(n, w)| (n + 1, *w)) {
        if !chosen.contains(&n) {
            continue;
        }
        if given_up.contains(&case) {
            say!("WORLD {n}, CASE {case}: NOT MADE: its first world did not reach it");
            continue;
        }
        say!("WORLD {n}, CASE {case}: BEGINS");
        let done = one_world(n, case, turns);
        let result = match done {
            Ok((said, counts)) => {
                if !counts && !first.contains(&case) {
                    given_up.push(case);
                }
                said
            }
            Err(Halt::NotReached(why)) => {
                if !first.contains(&case) {
                    given_up.push(case);
                }
                format!("NOT REACHED: {why}")
            }
            Err(Halt::World(why)) => format!("THIS WORLD STOPPED IN ITS SETUP: {why}"),
            Err(Halt::Holder(why)) => panic!(
                "HOLDER MOVED: WORLD {n}, CASE {case} ended, to be read and posted before any other: {why}; before it {results:?}"
            ),
            Err(Halt::Stop(why)) => panic!("STOP: WORLD {n}, CASE {case}: {why}; before it {results:?}"),
        };
        first.push(case);
        say!("WORLD {n}, CASE {case}: ENDS: {result}");
        results.push(format!("WORLD {n}, CASE {case}: {result}"));
    }
    say!("ALL: {results:?}");
}

/// KNOWN ANSWERS, no world. Made-up frames and bodies give exact distances and overlaps; #5442's published rows give
/// its published distances within 10 mm; each limit and the out rule on both sides of its edge; a walk's end word and
/// fields 7 and 11; the places that refusals name; and the world's move of a Soul who holds a frame, and of one who
/// doesn't. It passes only if every check here holds.
#[test]
fn frame_0_made_up() {
    use replica::effects::{Body, Change, ChangeRec};
    // A frame lying along z, its middle over (4, 8) m: its top is toward -z, or +z.
    for dir in [-1, 1] {
        let f = lying_at((4 * M, 8 * M), dir);
        let o = outline(f);
        for (got, want) in o.iter().zip([3_390_500, 4_609_500, 6_171_000, 9_829_000]) {
            assert!(near(*got, want, 5), "{dir}: {o:?}");
        }
        assert!(lowest(f).abs() <= 5 && level(f), "{dir}: {}", lowest(f));
        assert!(plan(middle(f), v3(4 * M, 0, 8 * M)) <= 5, "{dir}");
        for (x, z, want) in [
            (4_572_000, 8_000_000, 0),
            (4_610_000, 8_000_000, 0),
            (4_710_000, 8_000_000, 100_000),
            (3_290_000, 7_000_000, 100_000),
            (4_000_000, 8_000_000, 534_000),
            (4_572_000, 9_929_000, 100_000),
            (3_428_000, 6_071_000, 100_000),
            (4_640_000, 9_869_000, 50_000),
        ] {
            let off = off_lying(f, v3(x, 0, z));
            assert!(near(off, want, 5), "{dir}: ({x}, {z}): {off}, not {want}");
        }
    }
    let standing = (v3(0, 0, 0), Quat::IDENTITY);
    assert!(!level(standing) && lowest(standing) == 0);
    assert_eq!(overlap_of([0, 10, 0, 20], [5, 30, 18, 40]), [5, 2]);
    assert_eq!(overlap_of([0, 10, 0, 20], [11, 30, 18, 40]), [-1, 2]);

    // #5442's published distances, from its published rows: each frame's middle is between its carriers.
    let frame = |r: &Rows, c: usize| {
        let [(fx, fz), (bx, bz)] = r[c];
        lying_at(((fx + bx) / 2, (fz + bz) / 2), if c == 2 { 1 } else { -1 })
    };
    let at = |r: &Rows, c: usize, end: usize| v3(r[c][end].0, 0, r[c][end].1);
    let [a, b, c] = [0, 1, 2].map(|c| frame(&SEED_1, c));
    for (got, want) in [
        (off_lying(c, at(&SEED_1, 1, 1)), 32_000),
        (off_lying(b, at(&SEED_1, 2, 1)), 47_000),
        (off_lying(b, at(&SEED_1, 0, 1)), 144_000),
        (overlap_of(outline(b), outline(c))[0], 568_000),
        (overlap_of(outline(b), outline(c))[1], 288_000),
        (overlap_of(outline(a), outline(b))[1], 1_127_000),
    ] {
        assert!(near(got, want, 10_000), "seed 1: {got}, not {want}");
    }
    let by = overlap_of(outline(frame(&SEED_2, 0)), outline(frame(&SEED_2, 1)));
    assert!(
        near(by[0], 325_000, 10_000) && near(by[1], 2_322_000, 10_000),
        "seed 2: {by:?}"
    );
    assert!(near(150_000, 0, LIMIT) && !near(150_001, 0, LIMIT) && !near(-150_001, 0, LIMIT));

    let p = |x: i64| v3(x, 0, 0);
    for (kind, to, moved, want) in [
        (1, 900_000, false, true),
        (1, 899_999, false, false),
        (1, 900_000, true, false),
        (2, 900_000, false, false),
    ] {
        assert_eq!(is_out(kind, p(0), p(to), moved), want, "{kind} {to} {moved}");
    }

    let got = |reason: &str, detail: &str| Got {
        kind: 2,
        reason: reason.to_owned(),
        detail: detail.to_owned(),
        version: 0,
        names: BTreeMap::new(),
        entries: Vec::new(),
    };
    let put = "part.grip-out-of-reach";
    let words = "x is 2184 mm off; admitted with the crew's node at x=3950 z=-5554 mm";
    assert_eq!(admitted(&got(put, words)).as_deref(), Some("3.95,-5.554"));
    assert_eq!(admitted(&got(put, "x is 701 mm off")), None);
    let words = "the front stands 900 mm off; next: stand at (4000, -1546) mm";
    assert_eq!(
        stand_at(&got(put, words)),
        Some(v3(4 * M, 0, -1_546_000))
    );
    assert_eq!(stand_at(&got(put, "the back stands 900 mm off")), None);

    let id = |n| Id::new(Scope([9; 16]), n).expect("an id");
    let (ground, walker, holder, other) = (id(1), id(2), id(3), id(4));
    let (frame, crew) = (id(20), id(21));
    let moved = |body: Id| {
        worldd::unstick::stepped_aside(1, walker, body, ground, v3(M, 0, M), v3(2 * M, 0, M))
    };
    let mut end = moved(holder);
    let ev = &mut end.events.as_mut().expect("its event")[0];
    ev.name = Name::new(answers::MOVE_ENDED).unwrap();
    ev.fields = BTreeMap::from([
        (1, holder.to_value()),
        (2, Value::Bytes(answers::DONE_SHORT.as_bytes().to_vec())),
        (7, Value::Uint(814)),
        (11, other.to_value()),
    ]);
    let ended = ended_of(std::iter::once((5, &end)), holder);
    assert_eq!(ended.len(), 1);
    assert_eq!(
        (ended[0].word.as_str(), ended[0].off, ended[0].by),
        (answers::DONE_SHORT, Some(814), Some(other))
    );
    assert!(ended_of(std::iter::once((5, &end)), other).is_empty());

    // A crew whose grips name one member, who holds its frame; then it has let go.
    let pose = |node: Id, slot: Option<u64>| replica::pose::Pose {
        frame: replica::pose::Frame { node, slot },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: match slot {
            Some(_) => Support::Slot,
            None => Support::Surface {
                surface: node,
                height: 0,
            },
        },
    };
    let create = |node: Id, kind: &str, at| Change::Create {
        node,
        kind: Name::new(kind).unwrap(),
        pose: at,
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let link = |link: Id, ty: &str, ends: [Id; 2]| Change::Link {
        link,
        ty: Name::new(ty).unwrap(),
        ends,
        owner: replica::world_model::End::First,
        audience: Audience::Everyone,
    };
    let grips = |phase: &str| {
        let holds = Holds {
            load: frame,
            phase: phase.to_owned(),
            since: 1,
            until: None,
            holds: vec![sim::activity::carry::grips::Hold {
                body: holder,
                grip: "grip_low".to_owned(),
                at: Vec3::ZERO,
                hands: [Vec3::ZERO; 2],
            }],
        };
        Change::Set {
            node: crew,
            field: FIELDS[2],
            to: Value::Map(holds.fields(crew).expect("its fields")),
            by: None,
        }
    };
    let changes = |cs: Vec<Change>| Effect {
        events: None,
        body: Body::Changes(
            (cs.into_iter())
                .map(|change| ChangeRec {
                    change,
                    rest: BTreeMap::new(),
                })
                .collect(),
        ),
        ..moved(holder)
    };
    let mut t = Track::default();
    let begin = [changes(vec![
        create(crew, "mars:carry_activity@x", pose(ground, None)),
        create(frame, "mars:rack_upright_12ft@x", pose(crew, Some(1))),
        link(id(30), "souls:member", [crew, holder]),
        link(id(31), "souls:body-of", [holder, id(40)]),
        link(id(32), "souls:body-of", [other, id(41)]),
        grips("souls:carry"),
    ])];
    assert!(moves_in_part(&mut t, 0, &begin).expect("read").is_empty());
    let both = [moved(holder), moved(other)];
    let got = moves_in_part(&mut t, 1, &both).expect("read");
    let is: Vec<_> = got.iter().map(|m| (m.0, m.1, m.3.clone())).collect();
    assert_eq!(
        is,
        [(1, holder, vec![(crew, frame)]), (1, other, Vec::new())]
    );
    // Moved in the same part as it lets go, it still held it; in the next part it doesn't.
    let last = [changes(vec![grips("souls:released")]), moved(holder)];
    let got = moves_in_part(&mut t, 2, &last).expect("read");
    assert_eq!(got[0].3, vec![(crew, frame)]);
    let got = moves_in_part(&mut t, 3, &[moved(holder)]).expect("read");
    assert_eq!((got.len(), got[0].3.len()), (1, 0));
    let mut elsewhere = moved(holder);
    elsewhere.envelope.node = walker;
    assert!(moves_in_part(&mut t, 4, &[elsewhere]).is_err());
}

/// KNOWN ANSWERS, world 0: crew C takes `frame_3`, sets it down, and its front leaves. The rules are in the plan on the
/// issue; they were set before it ran. No try, and no result.
#[test]
#[ignore = "#5652's known answers on a served world (FRAME_OUT names a new folder)"]
fn frame_0_world() {
    let what = "KNOWN ANSWERS: world 0";
    let mut s = Six::new("w0", what).expect("NO RESULT: the layout");
    let sorted = |mut v: Vec<Id>| {
        v.sort();
        v
    };
    let both = sorted(s.bodies[4..].to_vec());
    let now = |s: &Six| {
        let all = holds(&s.w, &s.bodies);
        say!("{what}: {all:?}");
        all
    };
    assert!(now(&s).is_empty(), "NOBODY HOLDS ANYTHING YET");
    s.open(2).expect("NO RESULT: it opens");
    s.back(2, None).expect("NO RESULT: its back joins");
    assert!(
        now(&s).iter().all(|h| h.by().is_empty()),
        "NOBODY HOLDS ANYTHING BEFORE THE TAKE"
    );
    s.take(2).expect("NO RESULT: its take");
    let crew = s.crews[2].expect("its crew");
    let frame = s.frames[2];
    let held = now(&s);
    assert_eq!(held.len(), 1, "one crew's grips");
    assert_eq!((held[0].crew, held[0].load), (crew, frame));
    assert_eq!(
        held[0].at,
        (Some(crew), Some(sim::activity::carry::SLOT)),
        "IN ITS CREW'S SLOT"
    );
    assert_eq!(sorted(held[0].by()), both, "BOTH HOLD IT");
    let (is_held, pose) = s.pose(2).expect("its place");
    let at = s.rest().expect("at rest");
    let mid = v3((at[4].x + at[5].x) / 2, 0, (at[4].z + at[5].z) / 2);
    let off = plan(middle(pose), mid);
    say!("{what}: held {is_held}, level {}, its middle {off} µm from its carriers' middle", level(pose));
    assert!(is_held && level(pose) && off <= 1_000, "ITS PLACE: {off}");
    let (copy, _) = served_copy(&s.w);
    let one = (crews_in(copy.tree(), &s.bodies).into_iter())
        .find(|c| c.crew == crew)
        .expect("its crew");
    assert_eq!((one.kept, joints_at(&s.w, frame)), (0, 0), "KEPT AND JOINTS");
    let said = worldd::engine::holds_on(copy.tree(), crew).expect("its grips");
    assert_eq!(said.holds.len(), 2, "two holds");
    for h in &said.holds {
        let k = s.bodies.iter().position(|b| *b == h.body).expect("a Soul");
        let m = along(pose.1, h.middle());
        let d = plan(v3(m.x + pose.0.x, 0, m.z + pose.0.z), at[k]);
        say!("{what}: Soul {k} is {d} µm on the plan from its hold");
        assert!(near(d, 659_000, 60_000), "SOUL {k} AND ITS HOLD: {d}");
    }

    s.mark = Some(s.parts().len());
    s.want[2] = Frame::Held;
    s.down(4, DOWN).expect("NO RESULT: its set-down");
    let set = now(&s);
    assert!(
        set.iter().all(|h| h.by().is_empty()),
        "NOBODY HOLDS IT: {set:?}"
    );
    let on = set.iter().find(|h| h.crew == crew).expect("its crew");
    assert_eq!(on.at.0, Some(s.w.ground), "ON THE GROUND");
    assert_eq!(sorted(on.members.clone()), both, "BOTH STILL MEMBERS");
    let (is_held, pose) = s.pose(2).expect("its place");
    say!("{what}: down: held {is_held}, level {}, lowest {} µm", level(pose), lowest(pose));
    assert!(!is_held && level(pose) && lowest(pose).abs() <= 2_000);
    let got = s.hands[4].act(LEAVE, crew, BTreeMap::new());
    say!("{what}: its front's leave: {got:?}");
    assert_eq!(got.kind, 1, "NO RESULT: the leave");
    s.record("after its front's leave", &[]).expect("a record");
    let (copy, _) = served_copy(&s.w);
    let members: Vec<Id> = (s.bodies.iter().copied())
        .filter(|b| {
            let t = copy.tree();
            (t.links_at(*b).iter()).any(|e| {
                t.ty(e).as_str() == "souls:member"
                    && t.link(e.link).is_some_and(|l| l.1.contains(&crew))
            })
        })
        .collect();
    assert_eq!(members, [s.bodies[5]], "ONLY ITS BACK IS A MEMBER");
}

/// Where a frame is in a tree, and whether it is held: [`frame_pose`]'s own arithmetic, on a log's tree at any part.
fn pose_in(t: &replica::tree::Tree, ground: Id, (frame, crew): (Id, Id)) -> Option<(bool, Pose)> {
    let node = |id: Id| t.handle(id).and_then(|h| t.node(h));
    let n = node(frame)?;
    if n.parent() != Some(crew) {
        let x = xform_to(t, t.handle(frame)?, t.handle(ground)?).ok()?;
        return Some((false, (x.pos, x.rot)));
    }
    let c = node(crew).filter(|c| c.parent() == Some(ground))?;
    let (c, n) = (c.place()?, n.place()?);
    let pose = compose((c.position, c.orientation), (n.position, n.orientation))?;
    Some((true, pose))
}

/// Each hold that the crew's grips name: its body, its grip, and how far it is from that body's last row, on the plan
/// and up from its feet, µm. The hands are the middle of the hold's two, in the frame's own place.
fn reach_in(
    t: &replica::tree::Tree,
    crew: Id,
    pose: Pose,
    rows: &BTreeMap<Id, Vec3>,
) -> Vec<(Id, String, i64, i64)> {
    let said = worldd::engine::holds_on(t, crew);
    (said.iter().flat_map(|h| h.holds.iter()))
        .filter_map(|x| {
            let (m, at) = (along(pose.1, x.middle()), rows.get(&x.body)?);
            let m = v3(m.x + pose.0.x, m.y + pose.0.y, m.z + pose.0.z);
            Some((x.body, x.grip.clone(), plan(m, *at), m.y - at.y))
        })
        .collect()
}

/// What a tree says of a frame and its crew, but for their places: the frame's parent, slot, support, joints and
/// whether it's level, its grips' phase and who they name, and the crew's state, member links and kept shares.
fn said_of(
    t: &replica::tree::Tree,
    ground: Id,
    (frame, crew): (Id, Id),
    bodies: &[Id],
) -> String {
    let n = t.handle(frame).and_then(|h| t.node(h));
    let place = n.as_ref().and_then(|n| n.place());
    let joints = (t.links_at(frame).iter())
        .filter(|e| t.ty(e).as_str().contains("joint"))
        .count();
    let crew_at = crews_in(t, bodies).into_iter().find(|c| c.crew == crew);
    let pose = pose_in(t, ground, (frame, crew));
    format!(
        "parent {:?}, slot {:?}, support {:?}, joints {joints}; in its crew's hands {:?}, level {:?}; the crew: {:?}",
        n.as_ref().and_then(|n| n.parent()).map(show),
        n.as_ref().and_then(|n| n.slot()),
        place.map(|p| p.support),
        pose.map(|p| p.0),
        pose.map(|p| level(p.1)),
        crew_at.map(|c| {
            let hold = c.hold.as_ref();
            (
                ("state", c.state, "member links", c.links, "kept", c.kept),
                hold.map(|h| h.phase.clone()),
                hold.map(|h| h.by().into_iter().map(show).collect::<Vec<_>>()),
            )
        })
    )
}

/// A kept world's six Souls' bodies, with the world as [`served_copy`] reads it. Nothing is served.
fn kept_six(home: &Path, n: usize) -> (Seeded, Vec<Id>) {
    let mut w = kept_world(&home.join(format!("w{n}")).join("w"));
    let scope = w.souls[0].scope();
    w.souls = (1..=6)
        .map(|k| Id::new(scope, k).expect("a Soul"))
        .collect();
    let bodies = w.souls.iter().map(|s| body_of(&w, *s)).collect();
    (w, bodies)
}

/// How many bodies hold anything, each time that it changes, by a log's own records ([`Track`]).
fn holder_counts(dir: &Path) -> Vec<usize> {
    let (mut track, mut out) = (Track::default(), vec![0]);
    for p in all_parts(dir) {
        p.effects.iter().for_each(|e| track.apply(e));
        let now = held_by(&track.crews()).len();
        if !p.effects.is_empty() && out.last() != Some(&now) {
            out.push(now);
        }
    }
    out
}

/// KNOWN ANSWERS from job 2's own worlds, kept in the folder `home`: worlds 0, 1 and 2 have no move by the world, and
/// in world 0, nobody held anything, then both of C's did, then nobody. In world 3, the world made one move, of a
/// holder. After its first 3184 parts, frame 2's middle and both holds are where job 2's live record put them, and so
/// they are after 3561.
fn kept_known(home: &Path) {
    for n in 0..=3 {
        let dir = home.join(format!("w{n}")).join("w");
        let moves = all_moves(&dir).expect("NO RESULT: the moves are read");
        let holders = moves.iter().filter(|m| !m.3.is_empty()).count();
        say!("KEPT KNOWN: world {n}: {} moves, {holders} of holders", moves.len());
        assert_eq!((moves.len(), holders), if n == 3 { (1, 1) } else { (0, 0) });
    }
    let counts = holder_counts(&home.join("w0").join("w"));
    assert_eq!(counts, [0, 2, 0], "WORLD 0'S HOLDERS");
    let (w, bodies) = kept_six(home, 3);
    let (whole, _) = served_copy(&w);
    let mut copy = replica::apply::Replica::start(whole.header().stored()).expect("a header");
    let mut rows = BTreeMap::new();
    let mut seen = 0;
    for (n, p) in all_parts(&w.dir).iter().enumerate() {
        rows.extend(rows_of(p));
        if !p.effects.is_empty() {
            copy.apply(p).expect("the log's own part applies");
        }
        let want = match n + 1 {
            3184 => (4_786_806, 8_058_985, 283_811, 9_852_792),
            3561 => (4_788_694, 8_125_938, 350_763, 9_986_698),
            _ => continue,
        };
        seen += 1;
        let t = copy.tree();
        let b = all_moves(&w.dir).expect("read")[0].3[0];
        let (held, pose) = pose_in(t, w.ground, (b.1, b.0)).expect("frame 2's place");
        let reach = reach_in(t, b.0, pose, &rows);
        let m = middle(pose);
        say!("KEPT KNOWN: world 3 after {} parts: {m:?}, {reach:?}", n + 1);
        assert!(held && reach.len() == 2);
        assert_eq!((m.x, m.z), (want.0, want.1), "FRAME 2'S MIDDLE");
        assert!(
            reach.iter().all(|r| (r.2, r.3) == (want.2, 1_050_000)),
            "ITS HOLDS"
        );
        assert_eq!(rows[&bodies[3]].z, want.3, "SOUL 3'S ROW");
    }
    assert_eq!(seen, 2, "both records are in the log");
}

/// Reads kept world `n` round its first move of a holder: from 5 s (100 ticks) before it to the log's end.
fn read_kept(home: &Path, n: usize) {
    let what = format!("KEPT WORLD {n}");
    let (w, bodies) = kept_six(home, n);
    let parts = all_parts(&w.dir);
    let moves = all_moves(&w.dir).expect("NO RESULT: the moves are read");
    say!("{what}: {} parts; every move by the world {moves:?}", parts.len());
    let Some(m) = moves.iter().find(|m| !m.3.is_empty()) else {
        say!("{what}: NO HOLDER WAS MOVED");
        return;
    };
    let (at_part, moved) = (m.0, m.1);
    assert_eq!(m.3.len(), 1, "NO RESULT: it held more than one load");
    let (crew, frame) = m.3[0];
    let who = |b: Id| bodies.iter().position(|x| *x == b);
    let walker = (parts[at_part].effects.iter().flat_map(|e| e.events.iter().flatten()))
        .find(|ev| ev.name.as_str() == "souls:step-aside")
        .map(|ev| {
            let rule = rule_of(&ev.fields);
            let by = (ev.fields.get(&1)).and_then(|v| replica::effects::read_id(v).ok());
            (by, rule)
        });
    let mut tick = 0;
    let ticks: Vec<u64> = (parts.iter())
        .map(|p| {
            if let Some(Value::Uint(t)) = p.rest.get(&answers::TICK) {
                tick = *t;
            }
            tick
        })
        .collect();
    let zero = ticks[at_part];
    let walks = walker.and_then(|x| x.0);
    say!(
        "{what}: THE MOVE: part {at_part}, tick {zero}: {} moved Soul {:?}, crew {}, load {}; the walker and the rule by the event's fields {:?}; the log's last tick is {} after it",
        show(moved),
        who(moved),
        show(crew),
        show(frame),
        walker.map(|x| (x.0.and_then(who), x.1)),
        ticks.last().unwrap() - zero
    );
    let (whole, _) = served_copy(&w);
    let mut copy = replica::apply::Replica::start(whole.header().stored()).expect("a header");
    let mut track = Track::default();
    // The root is the header's, not a record's, as in #5644's own comparison (`loop_0_read_worlds`).
    let (root, kind) = {
        let n = (copy.tree().node(copy.tree().root())).expect("the root");
        (n.id(), n.kind().as_str().to_owned())
    };
    track.nodes.insert(root, (kind, root, None));
    let mut rows: BTreeMap<Id, Vec3> = BTreeMap::new();
    let (mut state, mut places, mut lifted) = (String::new(), String::new(), false);
    let mut checked = 0;
    let values = [moved, crew, frame].map(|i| i.to_value());
    let names = |v: &Value| values.iter().any(|i| holds_id(v, i));
    for (i, p) in parts.iter().enumerate() {
        let inside = ticks[i] + 100 >= zero;
        let after = ticks[i] as i64 - zero as i64;
        let when = format!("part {i}, {after} ticks");
        let apart = |rows: &BTreeMap<Id, Vec3>| {
            let by = rows.get(&walks?)?;
            Some(plan(*by, *rows.get(&moved)?))
        };
        if i == at_part {
            say!(
                "{what}: JUST BEFORE {when}: the walker and the moved body are {:?} µm apart by their last rows; {state}; {places}",
                apart(&rows)
            );
        }
        let new = rows_of(p);
        for (b, at) in &new {
            rows.insert(*b, *at);
        }
        if !p.effects.is_empty() {
            copy.apply(p).expect("the log's own part applies");
            p.effects.iter().for_each(|e| track.apply(e));
        }
        let t = copy.tree();
        let held = (t.handle(frame).and_then(|h| t.node(h))).and_then(|n| n.parent()) == Some(crew);
        if held && !lifted {
            let ends: Vec<Option<&Vec3>> = (bodies.iter())
                .filter(|b| t.links_at(**b).iter().any(|e| {
                    t.ty(e).as_str() == "souls:member"
                        && t.link(e.link).is_some_and(|l| l.1.contains(&crew))
                }))
                .map(|b| rows.get(b))
                .collect();
            let span = match ends[..] {
                [Some(a), Some(b)] => Some(plan(*a, *b)),
                _ => None,
            };
            say!("{what}: THE TAKE: {when}: the frame is in its crew's slot, its carriers {span:?} µm apart by their rows");
        }
        lifted = held;
        if !inside {
            continue;
        }
        if !p.effects.is_empty() {
            let d = differs(&track, t).0;
            assert!(d.is_empty(), "NO RESULT: {when}: the readers differ: {d:?}");
            checked += 1;
        }
        for (b, at) in &new {
            if *b == moved || Some(*b) == walks || t.links_at(*b).iter().any(|e| {
                t.ty(e).as_str() == "souls:member"
                    && t.link(e.link).is_some_and(|l| l.1.contains(&crew))
            }) {
                say!("{what}: ROW: {when}: Soul {:?} at ({}, {}); walker to moved {:?} µm", who(*b), at.x, at.z, apart(&rows));
            }
        }
        let now = said_of(t, w.ground, (frame, crew), &bodies);
        if now != state {
            say!("{what}: STATE: {when}: {now}");
            state = now;
        }
        let pose = pose_in(t, w.ground, (frame, crew));
        let now = pose.map_or("no place".to_owned(), |(held, pose)| {
            let reach: Vec<_> = (reach_in(t, crew, pose, &rows).into_iter())
                .map(|r| (who(r.0), r.1, r.2, r.3))
                .collect();
            let carriers: Vec<Vec3> = (worldd::engine::holds_on(t, crew).iter())
                .flat_map(|h| h.holds.iter())
                .filter_map(|x| rows.get(&x.body).copied())
                .collect();
            let span = match carriers[..] {
                [a, b] => Some(plan(a, b)),
                _ => None,
            };
            format!(
                "held {held}, foot {:?}, middle {:?}, lowest {} µm, its carriers {span:?} µm apart; each hold (Soul, grip, µm on the plan, µm up) {reach:?}",
                pose.0,
                middle(pose),
                lowest(pose)
            )
        });
        if now != places {
            say!("{what}: PLACES: {when}: {now}");
            places = now;
        }
        for e in &p.effects {
            let on = [moved, crew, frame].contains(&e.envelope.node);
            let walker_on = Some(e.envelope.node) == walks;
            let events: Vec<String> = (e.events.iter().flatten())
                .filter(|ev| on || walker_on || ev.fields.values().any(names))
                .map(|ev| format!("{} {}", ev.name.as_str(), said(&ev.fields)))
                .collect();
            let changes: Vec<String> = match &e.body {
                replica::effects::Body::Changes(cs) => (cs.iter())
                    .filter(|c| match &c.change {
                        // The crew's node moves each tick: its places are above. A body's own motion is shown.
                        replica::effects::Change::Motion(_) => e.envelope.node == moved,
                        _ => on || names(&c.to_value()),
                    })
                    .map(|c| format!("{:?}", c.change))
                    .collect(),
                replica::effects::Body::Transfer(x) if on || names(&x.to_value()) => {
                    vec![format!("{x:?}")]
                }
                _ => Vec::new(),
            };
            if !events.is_empty() || !changes.is_empty() {
                say!(
                    "{what}: EVENT: {when}: on {}, by {:?}, cause {:?}: events {events:?}; changes {changes:?}",
                    show(e.envelope.node),
                    e.envelope.actor,
                    e.envelope.cause
                );
            }
        }
    }
    say!(
        "{what}: THE LOG'S END: part {}, {} ticks after the move: {state}; {places}; the moved body at {:?}; the readers were the same after each of {checked} parts",
        parts.len() - 1,
        ticks.last().unwrap() - zero,
        rows.get(&moved)
    );
}

/// Reads kept worlds, and serves none: `FRAME_KEPT` names a job's folder, and each world in it with a move of a holder
/// is read round that move. With `FRAME_KNOWN`, that folder is job 2's, and its known answers ([`kept_known`]) must all
/// hold first.
#[test]
#[ignore = "reads this issue's own kept worlds: FRAME_KEPT names their folder"]
fn frame_2_read() {
    let home = PathBuf::from(std::env::var_os("FRAME_KEPT").expect("NO RESULT: FRAME_KEPT"));
    if std::env::var_os("FRAME_KNOWN").is_some() {
        kept_known(&home);
        say!("KEPT KNOWN: all hold");
    }
    let mut read = 0;
    for n in 1..=WORLDS.len() {
        if home.join(format!("w{n}")).join("w").join("log").is_file() {
            read_kept(&home, n);
            read += 1;
        }
    }
    assert!(read > 0, "NO RESULT: no kept world");
}
