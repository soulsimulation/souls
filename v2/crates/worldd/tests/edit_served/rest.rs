//! E203 (#5425; E103's D1, #5417): a part a creator conjures loose rests as its kind says, through the creator's edit
//! (the path the page's God Mode and `souls-god place` both take). A kind raised about its foot to stand (a 2.4 m and a
//! 12 ft frame) cannot stand loose, so placed on the ground with an upright turn it lies as a crew's set-down leaves it
//! (`Load::resting`); a beam, a 2x4 and a sheet lie as drawn; a frame into a stand's slot stands; a place whose turn
//! already lies is kept. Rows at `souls-god`'s help gaps lie side by side, never overlapping; a yaw turns each as it lies.
use super::*;
use sim::activity::carry::Load;

/// The construction kinds a creator conjures for the end goal's building.
const PARTS: [&str; 5] = [
    "mars:rack_upright",
    "mars:rack_upright_12ft",
    "mars:deck_beam",
    "mars:two_by_four",
    "mars:plywood_sheet",
];

fn entry_of(plain: &str) -> json::Value {
    let file = format!("{}.json", plain.trim_start_matches("mars:"));
    let p = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/kinds/construction")
        .join(file);
    json::parse(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// A served yard world ([`yard_world`]) and its creator on the world's socket.
struct Conjure {
    w: Seeded,
    _s: Served,
    socket: PathBuf,
    world: UnixStream,
    creator: Id,
    rules: replica::tree::Rules,
    edits: u64,
}

impl Conjure {
    fn serve(tag: &str, souls: u64) -> Conjure {
        let d = scratch(tag);
        let (facts, _) = yard_world(&d);
        let w = seed_entries(&d, &facts, souls, (52, -20), Some(&d.join("entries")));
        let (id, _) = creator(0xe2);
        static_creator(&w, id);
        let socket = d.join("s");
        let s = serve_clocked(&w, &socket);
        s.line("listening ", 120);
        let (_, rules) = served_copy(&w);
        let world = connect_socket(&socket);
        world
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        Conjure {
            w,
            _s: s,
            socket,
            world,
            creator: id,
            rules,
            edits: 0,
        }
    }

    fn kind(&self, plain: &str) -> Name {
        Name::new(
            self.rules
                .kinds
                .keys()
                .find(|k| replica::world_model::plain(k) == plain)
                .unwrap_or_else(|| panic!("the world's {plain}")),
        )
        .unwrap()
    }

    /// A place of `plain` on the open ground at `at` (µm) turned `turn`, named `name` in its batch.
    fn on_ground(&self, name: u64, plain: &str, at: Vec3, turn: Quat) -> Op {
        Op::Place {
            name,
            kind: self.kind(plain),
            parent: Ref::Node(self.w.ground),
            at: Spot {
                slot: None,
                position: at,
                orientation: turn,
                support: Support::Surface {
                    surface: self.w.ground,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }
    }

    fn edit(&mut self, ops: Vec<Op>) -> Got {
        // The clock stays here until this edit arrives. Plan against the actual served version, including any walks.
        let (copy, _) = served_copy(&self.w);
        self.edits += 1;
        let bytes = edit_batch_intent(
            &self.w,
            Actor::Creator(self.creator),
            self.edits,
            copy.version(),
            ops,
        );
        self.world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        self.world.write_all(&bytes).unwrap();
        clock_sent(
            &self.world,
            clock_of(&self.w.dir).as_ref(),
            self.creator,
            self.edits,
        );
        socket_answer(&mut self.world)
    }

    fn placed(&mut self, ops: Vec<Op>, what: &str) -> Vec<Id> {
        let n = ops.len() as u64;
        let got = self.edit(ops);
        println!("the creator conjures {what}: {got:?}");
        assert_eq!(got.kind, 1, "{what} commits: {got:?}");
        (1..=n).map(|k| got.names[&k]).collect()
    }
}

/// A node's parent, slot and place in it, as the served copy has them.
fn place_of(w: &Seeded, id: Id) -> (Option<Id>, Option<u64>, replica::tree::Place) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let n = t.node(t.handle(id).expect("the node")).unwrap();
    (n.parent(), n.slot(), n.place().expect("a place"))
}

/// A part's outline on the plan (µm, x0, x1, z0, z1) and its lowest and highest points, as it rests: its entry's bounds
/// (x and z centred, y from its floor up) turned and moved by its place.
fn footprint(plain: &str, p: &replica::tree::Place) -> ([i64; 4], i64, i64) {
    let b: Vec<i64> = entry_of(plain)
        .get("geometry")
        .unwrap()
        .get("bounds_mm")
        .unwrap()
        .arr()
        .unwrap()
        .iter()
        .map(|v| match v {
            json::Value::Int(n) => i64::try_from(*n).unwrap() * 1000,
            _ => panic!("a side"),
        })
        .collect();
    let (mut o, mut low, mut high) = ([i64::MAX, i64::MIN, i64::MAX, i64::MIN], i64::MAX, i64::MIN);
    for x in [-b[0] / 2, b[0] / 2] {
        for y in [0, b[1]] {
            for z in [-b[2] / 2, b[2] / 2] {
                let c = p.orientation.rotate(Vec3::new(x, y, z)).unwrap();
                let (cx, cy, cz) = (c.x + p.position.x, c.y + p.position.y, c.z + p.position.z);
                o = [o[0].min(cx), o[1].max(cx), o[2].min(cz), o[3].max(cz)];
                (low, high) = (low.min(cy), high.max(cy));
            }
        }
    }
    (o, low, high)
}

fn overlap(a: [i64; 4], b: [i64; 4]) -> bool {
    a[0] < b[1] && b[0] < a[1] && a[2] < b[3] && b[2] < a[3]
}

fn yaw(deg: i64) -> Quat {
    Quat::from_yaw_mdeg(deg * 1000).unwrap()
}

/// E203.1 and E203.3: the creator conjures each construction part on the ground with no turn. The two frames lie as a
/// crew's set-down leaves them (middle over the point, lowest side on the ground, front face up, top along +x); a beam,
/// a 2x4 and a sheet lie as drawn, their places kept. A frame into a stand's slot stands in it; one placed already
/// lying, turned 30 degrees and 3 mm high, is kept to the micrometre. A sheet on a standing Soul is refused `edit.would-bury`
/// as before, and so is a frame whose lying outline covers the Soul where its standing one would not. A crew of two takes the lying 2.4 m frame from just beyond its ends (E103's D2: 1294 mm behind its middle
/// and 1338 mm ahead), and the creator removes every other part.
#[test]
fn conjured_parts_rest_as_their_kind_says() {
    let mut c = Conjure::serve("rest", 2);
    let g = c.w.ground;
    let row_z = -32 * M;
    // The 12 ft frame at 54 m, not 53: the frame laid over the front carrier below lies between it and the first (#8001).
    let xs = [48 * M, 54 * M, 57 * M, 59 * M, 61 * M];
    let ops = PARTS
        .iter()
        .zip(xs)
        .enumerate()
        .map(|(k, (p, x))| c.on_ground(k as u64 + 1, p, Vec3::new(x, 0, row_z), Quat::IDENTITY))
        .collect();
    let singles = c.placed(ops, "one of each part, no turn");
    for ((plain, id), x) in PARTS.iter().zip(&singles).zip(xs) {
        let (parent, slot, p) = place_of(&c.w, *id);
        let point = Vec3::new(x, 0, row_z);
        let (o, low, high) = footprint(plain, &p);
        println!(
            "{plain}: at {:?} turned {:?}, on the plan {o:?} mm·1000, {low}..{high} µm up",
            p.position,
            p.orientation.parts()
        );
        assert_eq!(
            (parent, slot),
            (Some(g), None),
            "{plain} on the open ground"
        );
        assert_eq!(
            p.support,
            Support::Surface {
                surface: g,
                height: 0
            },
            "{plain} on the ground's surface"
        );
        assert_eq!(low, 0, "{plain}'s lowest side on the ground");
        let load = Load::of(&entry_of(plain)).unwrap();
        if plain.starts_with("mars:rack_upright") {
            let (at, turn) = load.resting(point, Quat::IDENTITY).unwrap();
            assert_eq!(
                (p.position, p.orientation),
                (at, turn),
                "{plain} lies as a set-down leaves it"
            );
            assert!(high <= 76_000, "{plain} lies flat, 76 mm deep: {high} µm");
            assert_eq!(
                p.position.y, 38_000,
                "{plain}'s origin 38 mm above the ground"
            );
            // Its top (its own +y) along the ground's +x, its front face (its own +z) up.
            let top = p.orientation.rotate(Vec3::new(0, 1 << 20, 0)).unwrap();
            let front = p.orientation.rotate(Vec3::new(0, 0, 1 << 20)).unwrap();
            assert_eq!(
                (top, front),
                (Vec3::new(1 << 20, 0, 0), Vec3::new(0, 1 << 20, 0)),
                "{plain}'s top along +x, its front up"
            );
            assert_eq!(
                ((o[0] + o[1]) / 2, (o[2] + o[3]) / 2),
                (x, row_z),
                "{plain}'s middle over the point"
            );
        } else {
            assert_eq!(
                (p.position, p.orientation),
                (point, Quat::IDENTITY),
                "{plain} lies as drawn, as placed"
            );
        }
    }

    // A yaw turns a frame as it lies: turned 90 degrees, its top along the ground's −z.
    let q90 = yaw(90);
    let ids = c.placed(
        vec![c.on_ground(1, PARTS[0], Vec3::new(48 * M, 0, -27 * M), q90)],
        "a frame turned 90 degrees",
    );
    let (_, _, p) = place_of(&c.w, ids[0]);
    let (at, turn) = Load::of(&entry_of(PARTS[0]))
        .unwrap()
        .resting(Vec3::new(48 * M, 0, -27 * M), q90)
        .unwrap();
    assert_eq!(
        (p.position, p.orientation),
        (at, turn),
        "the turned frame lies turned"
    );
    let top = p.orientation.rotate(Vec3::new(0, 1 << 20, 0)).unwrap();
    assert_eq!(top, Vec3::new(0, 0, -(1 << 20)), "its top along −z");
    let yawed = ids[0];

    // A place whose turn already lies (a world file's, a clone's), turned 30 degrees: kept to the micrometre.
    let lying = yaw(30)
        .then(Load::of(&entry_of(PARTS[0])).unwrap().turn)
        .unwrap();
    let kept_at = Vec3::new(53 * M + 123, 41_007, -27 * M - 45);
    let ids = c.placed(
        vec![c.on_ground(1, PARTS[0], kept_at, lying)],
        "a frame placed already lying",
    );
    let (_, _, p) = place_of(&c.w, ids[0]);
    assert_eq!(
        (p.position, p.orientation),
        (kept_at, lying),
        "a lying place is kept as stated"
    );
    let kept = ids[0];

    // A frame into a stand's slot stands in it, as the slot says.
    let stand = c.placed(
        vec![c.on_ground(
            1,
            "mars:frame_stand",
            Vec3::new(58 * M, 0, -27 * M),
            Quat::IDENTITY,
        )],
        "a frame stand",
    )[0];
    let into = Op::Place {
        name: 1,
        kind: c.kind(PARTS[0]),
        parent: Ref::Node(stand),
        at: Spot {
            slot: Some(1),
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let seated = c.placed(vec![into], "a frame into the stand's slot 1")[0];
    let (parent, slot, p) = place_of(&c.w, seated);
    assert_eq!(
        (parent, slot, p.orientation),
        (Some(stand), Some(1), Quat::IDENTITY),
        "the frame stands in the stand"
    );
    assert_eq!(p.support, Support::Slot);

    // BUILDSAFE as before: a sheet conjured where a Soul stands is refused, naming it.
    let mut hands: Vec<Hand> =
        c.w.souls
            .iter()
            .map(|s| Hand::new(&c.socket, &c.w, *s))
            .collect();
    let (fx, fz) = (xs[0], row_z);
    let ends = [
        Vec3::new(fx + 1_338_000, 0, fz),
        Vec3::new(fx - 1_294_000, 0, fz),
    ];
    for (h, at) in hands.iter_mut().zip(ends) {
        h.walk_to(g, at);
        let end = socket_end(&mut h.s);
        assert_eq!(
            end.kind, 1,
            "a carrier walks to its end of the frame: {end:?}"
        );
    }
    let stood = body_at(&c.w, body_of(&c.w, c.w.souls[0]));
    println!("the front carrier stands at {stood:?}");
    // The sheet's west edge 4 mm beyond the frame's east end, the Soul 115 mm inside it.
    let got = c.edit(vec![c.on_ground(
        1,
        PARTS[4],
        Vec3::new(fx + 2_138_000, 0, fz),
        Quat::IDENTITY,
    )]);
    println!("a sheet conjured where a Soul stands: {got:?}");
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, "edit.would-bury"),
        "{got:?}"
    );
    // The judge sees the lying pose: a frame whose point is 1.1 m beside the Soul would stand clear of it (0.61 m either
    // side of the point), but lies over it (1.22 m either side); so too, 1 m off, turned 90 degrees, lying along z.
    // Each lies clear of the row's parts (#8001): along x 1.1 m off, not 1 m, between the row's first two parts; along
    // z half a metre east of the Soul (still over it), past the end of the row's first frame.
    for (at, turn, what) in [
        (
            Vec3::new(stood.x + 1_100_000, 0, stood.z),
            Quat::IDENTITY,
            "no turn",
        ),
        (
            Vec3::new(stood.x + 500_000, 0, stood.z + 1_000_000),
            yaw(90),
            "turned 90 degrees",
        ),
    ] {
        let got = c.edit(vec![c.on_ground(1, PARTS[0], at, turn)]);
        println!("a frame conjured lying over a standing Soul, {what}: {got:?}");
        assert_eq!(
            (got.kind, got.reason.as_str()),
            (2, "edit.would-bury"),
            "{what}: {got:?}"
        );
    }

    // E203.3: the crew takes the lying 2.4 m frame from beyond its ends.
    let body = body_of(&c.w, c.w.souls[1]);
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, pinned_activity(&c.w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![body.to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&c.w, &got.entries, "mars:carry_activity@");
    let got = hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "accepted: {got:?}");
    let got = hands[0].act(
        "part:take",
        crew,
        BTreeMap::from([(1, singles[0].to_value())]),
    );
    println!("the crew takes the lying frame from beyond its ends: {got:?}");
    assert_eq!(got.kind, 1, "taken: {got:?}");
    assert_eq!(
        place_of(&c.w, singles[0]).0,
        Some(crew),
        "the frame rides its crew"
    );

    // The creator removes every other part it conjured.
    let gone: Vec<Op> = singles[1..]
        .iter()
        .chain([&yawed, &kept, &seated])
        .map(|&id| Op::Remove {
            node: Ref::Node(id),
        })
        .collect();
    let got = c.edit(gone);
    println!("the creator removes them: {got:?}");
    assert_eq!(got.kind, 1, "removed: {got:?}");
}

/// The spots of a row or a grid as `souls-god`'s `spotsOf` gives them: `cols` along x `gx` mm apart, `rows` along z
/// `gz` mm apart, centred on (x, z) µm.
fn spots(x: i64, z: i64, cols: i64, rows: i64, gx: i64, gz: i64) -> Vec<Vec3> {
    let mut out = Vec::new();
    for r in 0..rows {
        for k in 0..cols {
            out.push(Vec3::new(
                x + (2 * k - (cols - 1)) * gx * 500,
                0,
                z + (2 * r - (rows - 1)) * gz * 500,
            ));
        }
    }
    out
}

/// One batch of `plain` at `at` turned `turn`: it commits, each part rests on the ground, and none overlaps any in `all`
/// on the plan; their outlines are added to `all`.
fn lay(
    c: &mut Conjure,
    plain: &'static str,
    at: &[Vec3],
    turn: Quat,
    what: &str,
    all: &mut Vec<(&'static str, [i64; 4])>,
) {
    let ops = at
        .iter()
        .enumerate()
        .map(|(k, p)| c.on_ground(k as u64 + 1, plain, *p, turn))
        .collect();
    for id in c.placed(ops, what) {
        let (_, _, p) = place_of(&c.w, id);
        let (o, low, _) = footprint(plain, &p);
        assert_eq!(low, 0, "{what}: each on the ground");
        for (other, b) in all.iter() {
            assert!(
                !overlap(o, *b),
                "{what}: {plain} at {o:?} overlaps {other} at {b:?}"
            );
        }
        all.push((plain, o));
    }
}

/// E203.2: four of each part in a row at `souls-god`'s help gaps (`place --row 4 --gap g [--along z]`, the spots
/// `spotsOf` sends: `--gap` apart, centred on `--at`), a 2x2 grid of each at the help's grid gaps, and a row of frames
/// turned 90 degrees
/// (`--facing`): each batch commits and no two parts overlap on the plan.
#[test]
fn rows_of_conjured_parts_lie_side_by_side() {
    let mut c = Conjure::serve("rest-rows", 1);
    // The help's rows: (kind, along z, gap mm), and the row's middle (m).
    let rows: [(&'static str, bool, i64, i64); 5] = [
        (PARTS[0], true, 1_600, 48),
        (PARTS[1], true, 1_600, 52),
        (PARTS[2], false, 500, 56),
        (PARTS[3], true, 300, 59),
        (PARTS[4], true, 1_500, 61),
    ];
    let mut all: Vec<(&'static str, [i64; 4])> = Vec::new();
    for (plain, along_z, gap, x) in rows {
        let at = if along_z {
            spots(x * M, -17 * M, 1, 4, 0, gap)
        } else {
            spots(x * M, -17 * M, 4, 1, gap, 0)
        };
        lay(
            &mut c,
            plain,
            &at,
            Quat::IDENTITY,
            &format!("a row of four {plain}"),
            &mut all,
        );
    }
    // The help's 2x2 grids: (kind, x gap, z gap mm), and the grid's middle (m). North of the ring's solid middle (x 64
    // to 86 m, z -11 to 11 m), which a grid at z -10 m stood through (#8001).
    let grids: [(&'static str, i64, i64, i64); 5] = [
        (PARTS[0], 2_800, 1_600, 45),
        (PARTS[1], 4_000, 1_600, 53),
        (PARTS[2], 500, 3_100, 59),
        (PARTS[3], 2_200, 300, 62),
        (PARTS[4], 2_200, 1_500, 67),
    ];
    for (plain, gx, gz, x) in grids {
        lay(
            &mut c,
            plain,
            &spots(x * M, 14 * M, 2, 2, gx, gz),
            Quat::IDENTITY,
            &format!("a 2x2 grid of {plain}"),
            &mut all,
        );
    }
    // `--facing e`'s yaw: each frame turned as it lies, its length now along z, the row along x.
    let before = all.len();
    lay(
        &mut c,
        PARTS[0],
        &spots(40 * M, -15 * M, 4, 1, 1_600, 0),
        yaw(90),
        "a row of four frames turned 90 degrees",
        &mut all,
    );
    for (_, o) in &all[before..] {
        assert!(
            o[3] - o[2] > o[1] - o[0],
            "a turned frame's length along z: {o:?}"
        );
    }
}
