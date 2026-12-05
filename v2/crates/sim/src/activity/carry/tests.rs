//! B9's checks (#2741), on Eden: two scripted Souls lift a 2 m board, carry it 100 m across the open ground straight
//! through one door and set it down inside (A1); the board's track is read back from the log and never overlaps fixed
//! geometry (A2); a route that turns into the same door is refused by name before the lift, with nothing written
//! (A3); the carry is E23's group, its board the activity node's child and its carriers linked to it (A4).
//!
//! They need N1's exported Eden facts (`node v2/tools/import-eden/export/export.ts` from the repository root) and run
//! with `cargo test -p sim --release carry -- --ignored --nocapture`. With `CARRY_TRACE=<file>` the carry is also
//! written as a bird's-eye trace (V14's `v2/tools/birdseye/view.html`): the two carriers, then ten dots along the
//! board, with the fixed geometry near the route as outlines.

use std::collections::BTreeMap;
use std::io::Write;

use replica::activity::{ActivityKind, MEMBER};
use replica::bodies::{Class, Family, Resource};
use replica::effects::{
    Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest,
    schema_hash,
};
use replica::encode::{Name, Value, encode};
use replica::group::Scene as Groups;
use replica::ids::{Hash, Id, Minter, Purpose, Scope};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::time::Micros;
use replica::tree::{Rules, Tree};
use replica::world_model::{Audience, Kind};

use super::{Carry, Fixed, HALF_LENGTH, HALF_WIDTH, Quad, SPAN, group, sweep};
use crate::activity::{Activities, Ask};
use crate::ground::scene::{Xform, Xz, xform_to};
use crate::host::Runner;
use crate::links::{Doors, Kind as LinkKind};
use crate::mover::Body;
use crate::walk::World as _;
use crate::walk::town::Town;

const TICK: Micros = 50_000;
const SPEED: i64 = 1_400_000;
/// The carry's length on the open ground before the door, µm: with the door and the way in, just over 100 m.
const OUTSIDE: i64 = 97_000_000;
/// How far in past the door's far end the leader sets down, µm.
const INSIDE: i64 = 3_200_000;
const ACTIVITY: &str =
    "souls:carry@12200000000000000000000000000000000000000000000000000000000000000b91";
const BOARD: &str =
    "souls:board@12200000000000000000000000000000000000000000000000000000000000000b92";
const WALKER: &str =
    "souls:walker@12200000000000000000000000000000000000000000000000000000000000000b93";

fn n(s: &str) -> Name {
    Name::new(s).expect("a name")
}

fn humanoid() -> Family {
    let r = |s: &str, class| Resource {
        name: n(s),
        class,
        slot: None,
    };
    Family {
        name: n("souls:humanoid"),
        resources: vec![
            r("souls:leg-left", Class::Locomotion),
            r("souls:leg-right", Class::Locomotion),
        ],
    }
}

/// The carry: two roles, front and back, each holding its body's legs.
fn carry_kind() -> ActivityKind {
    let role = |r: &str| {
        Value::Map(BTreeMap::from([
            (1, Value::Text(n(r))),
            (2, Value::Text(n(&format!("{r}-place")))),
            (
                3,
                Value::Array(vec![Value::Map(BTreeMap::from([
                    (1, Value::Uint(1)),
                    (2, Value::Uint(1)),
                ]))]),
            ),
        ]))
    };
    ActivityKind::from_value(&Value::Map(BTreeMap::from([
        (1, Value::Text(n(ACTIVITY))),
        (2, Value::Uint(1)),
        (
            3,
            Value::Array(vec![role("souls:carry-front"), role("souls:carry-back")]),
        ),
        (4, Value::Uint(60_000_000)),
        (5, Value::Uint(400_000)),
    ])))
    .expect("the carry kind")
}

fn header(root: Id) -> Header {
    let kinds = [ACTIVITY, BOARD, WALKER]
        .iter()
        .map(|k| Value::Text(n(k)))
        .collect();
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/b9-carry/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(root.scope().0.to_vec())),
        (4, root.to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(kinds)),
        (7, Value::Array(Vec::new())),
    ]));
    Header::read(&encode(&v).expect("bytes")).expect("a header")
}

fn part(header: &Header, effects: &[Effect]) -> Part {
    let v = Value::Map(BTreeMap::from([
        (1, Value::Bytes(header.hash().to_bytes())),
        (
            2,
            Value::Array(effects.iter().map(Effect::to_value).collect()),
        ),
    ]));
    Part::read(&encode(&v).expect("bytes")).expect("a part")
}

/// Eden with the carry's kinds: the ground admits carriers, boards and the carry; the carry's slot admits a thing.
fn eden(souls: &[Id]) -> (Tree, Rules, Id, Id) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("run the exporter first");
    let im = import_eden::load(&text).expect("Eden loads");
    let (tree, mut rules) = (im.tree, im.rules);
    let ground = im.nodes["ground"];
    let root = im.nodes["world"];
    let gk = tree
        .node(tree.handle(ground).expect("the ground"))
        .expect("the ground")
        .kind()
        .as_str()
        .to_owned();
    let g = rules.kinds.get_mut(&gk).expect("the ground's kind");
    for k in [ACTIVITY, BOARD, WALKER] {
        g.children
            .insert(k.split('@').next().unwrap_or(k).to_owned());
    }
    // A floor takes a board set down on it.
    for (k, v) in rules.kinds.iter_mut() {
        if k.starts_with("eden:floor@") {
            v.children
                .insert(BOARD.split('@').next().unwrap_or(BOARD).to_owned());
        }
    }
    let kind =
        |owner: &str, slots: BTreeMap<u64, std::collections::BTreeSet<String>>, hands| Kind {
            owner: owner.into(),
            children: Default::default(),
            slots,
            hands,
            fields: Default::default(),
        };
    rules.kinds.insert(
        ACTIVITY.to_owned(),
        kind(
            "activity",
            BTreeMap::from([(super::SLOT, ["thing".to_owned()].into())]),
            None,
        ),
    );
    rules
        .kinds
        .insert(BOARD.to_owned(), kind("thing", BTreeMap::new(), Some(2)));
    rules
        .kinds
        .insert(WALKER.to_owned(), kind("family", BTreeMap::new(), None));
    rules.souls.extend(souls.iter().copied());
    (tree, rules, ground, root)
}

/// A door between the open ground and a building's lowest floor: its link, the floor, the ends' middles on the open
/// ground's plan (outside, inside) and the floor's frame.
struct Door {
    link: Id,
    floor: Id,
    out: Vec3,
    inside: Vec3,
    frame: Xform,
    width: i64,
}

fn xz(v: Vec3) -> Xz {
    [v.x, v.z]
}

fn along(from: Vec3, d: Xz, by: i64) -> Vec3 {
    let l = (i128::from(d[0]).pow(2) + i128::from(d[1]).pow(2)).isqrt() as i64;
    Vec3::new(
        from.x + (i128::from(d[0]) * i128::from(by) / i128::from(l)) as i64,
        from.y,
        from.z + (i128::from(d[1]) * i128::from(by) / i128::from(l)) as i64,
    )
}

fn doors(t: &Town) -> Vec<Door> {
    let gh = t.tree.handle(t.ground).expect("the ground");
    let mut out = Vec::new();
    for b in &t.buildings {
        for l in &b.links {
            if l.kind != LinkKind::Doorway || l.blocked.is_some() {
                continue;
            }
            let [Some(e0), Some(e1)] = l.ends else {
                continue;
            };
            let (g, f) = match (e0.floor == t.ground, e1.floor == t.ground) {
                (true, false) => (e0, e1),
                (false, true) => (e1, e0),
                _ => continue,
            };
            let Some(fh) = t.tree.handle(f.floor) else {
                continue;
            };
            let Ok(frame) = xform_to(&t.tree, fh, gh) else {
                continue;
            };
            let Ok(inside) = frame.point(f.middle()) else {
                continue;
            };
            out.push(Door {
                link: l.id,
                floor: f.floor,
                out: g.middle(),
                inside,
                frame,
                width: l.width,
            });
        }
    }
    out
}

/// The way straight through `d`: from `OUTSIDE` out, through the door, to `INSIDE` in, the follower `SPAN` behind.
fn straight(d: &Door) -> Vec<Xz> {
    let u = [d.inside.x - d.out.x, d.inside.z - d.out.z];
    let start = along(d.out, u, -OUTSIDE);
    vec![
        xz(along(start, u, -SPAN)),
        xz(start),
        xz(d.out),
        xz(d.inside),
        xz(along(d.inside, u, INSIDE)),
    ]
}

/// Whether every metre of the way outside is open ground a body stands on.
fn walkable(t: &Town, path: &[Xz]) -> bool {
    let (a, b) = (path[0], path[2]);
    let l = (i128::from(b[0] - a[0]).pow(2) + i128::from(b[1] - a[1]).pow(2)).isqrt() as i64;
    (0..=l / 1_000_000).all(|k| {
        let p = [
            a[0] + ((b[0] - a[0]) as i128 * i128::from(k) * 1_000_000 / i128::from(l)) as i64,
            a[1] + ((b[1] - a[1]) as i128 * i128::from(k) * 1_000_000 / i128::from(l)) as i64,
        ];
        t.surfaces[&t.ground]
            .place(
                Id::new(Scope([1; 16]), 1).expect("an id"),
                Frame {
                    node: t.ground,
                    slot: None,
                },
                Vec3::new(p[0], 0, p[1]),
                Quat::IDENTITY,
            )
            .is_ok()
    })
}

struct Setup {
    town: Town,
    fixed: Fixed,
    door: Door,
    header: Header,
    rules: Rules,
    souls: [Id; 2],
    bodies: [Id; 2],
    board: Id,
    mint: Minter,
}

fn setup() -> Setup {
    let mut mint = Minter::new(Scope([0xb9; 16]));
    let mut id = || mint.mint().expect("an id");
    let souls = [id(), id()];
    let bodies = [id(), id()];
    let board = id();
    let (tree, rules, ground, root) = eden(&souls);
    let header = header(root);
    let next = tree.next();
    let town = Town::new(
        tree,
        ground,
        Doors::new(header.clone(), rules.clone(), next),
    )
    .expect("the town");
    let fixed = Fixed::of(&town.tree, ground).expect("the fixed geometry");
    // Step 0: the first door, in the town's order, whose straight way passes the sweep and is open ground throughout.
    let all = doors(&town);
    let mut passed = 0;
    let mut door = None;
    let mut widths = Vec::new();
    let doors_n = all.len();
    for d in all {
        let p = straight(&d);
        if sweep(&p, &fixed).is_ok() && walkable(&town, &p) {
            passed += 1;
            widths.push(d.width / 1000);
            if door.as_ref().is_none_or(|b: &Door| d.width < b.width) {
                door = Some(d);
            }
        }
    }
    let door = door.expect("a door in Eden passed straight");
    println!(
        "step 0: {} fixed boxes; of {doors_n} doors between the open ground and a lowest floor, {passed} are passed straight for {} m (widths {widths:?} mm); the narrowest: link {}, {} mm wide, out ({}, {}) mm",
        fixed.quads.len(),
        (OUTSIDE + INSIDE) / 1_000_000,
        door.link.counter(),
        door.width / 1000,
        door.out.x / 1000,
        door.out.z / 1000
    );
    Setup {
        town,
        fixed,
        door,
        header,
        rules,
        souls,
        bodies,
        board,
        mint,
    }
}

impl Setup {
    /// The carriers' and the board's nodes on the open ground, written by the world: the carriers at `front` and
    /// `back`, the board at rest between them.
    fn place(&mut self, front: Vec3, back: Vec3) {
        let ground = self.town.ground;
        let on = |p: Vec3| Pose {
            frame: Frame {
                node: ground,
                slot: None,
            },
            position: p,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: ground,
                height: 0,
            },
        };
        let mid = Vec3::new((front.x + back.x) / 2, 0, (front.z + back.z) / 2);
        let create = |node, kind: &str, at| ChangeRec {
            change: Change::Create {
                node,
                kind: n(kind),
                pose: on(at),
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
            rest: Rest::new(),
        };
        let e = Effect {
            envelope: Envelope {
                sequence: self.town.tree.next(),
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: ground,
            },
            body: EffectBody::Changes(vec![
                create(self.bodies[0], WALKER, front),
                create(self.bodies[1], WALKER, back),
                create(self.board, BOARD, mid),
            ]),
            events: None,
            rest: Rest::new(),
        };
        self.town
            .tree
            .commit(&self.header, &part(&self.header, &[e]), &self.rules)
            .expect("the carriers and the board");
    }
}

fn ask(mint: &mut Minter, soul: Id, at: Micros) -> Ask {
    Ask {
        soul,
        intent: mint.mint().expect("an intent"),
        at,
    }
}

/// The board's outline from one sample of the frame: its centre and turn (the board rides at the frame's origin).
fn outline(c: Vec3, q: Quat) -> Quad {
    let r = |x, z| {
        let v = q.rotate(Vec3::new(x, 0, z)).expect("a turn");
        [c.x + v.x, c.z + v.z]
    };
    [
        r(HALF_LENGTH, HALF_WIDTH),
        r(HALF_LENGTH, -HALF_WIDTH),
        r(-HALF_LENGTH, -HALF_WIDTH),
        r(-HALF_LENGTH, HALF_WIDTH),
    ]
}

#[test]
#[ignore = "needs the exported Eden facts file"]
fn a1_a2_a4_two_souls_carry_a_board_100_m_through_a_door() {
    let mut s = setup();
    let ground = s.town.ground;
    let path = straight(&s.door);
    let (back, front) = (path[0], path[1]);
    let terrain = |p: Xz| {
        s.town.surfaces[&ground]
            .place(
                s.bodies[0],
                Frame {
                    node: ground,
                    slot: None,
                },
                Vec3::new(p[0], 0, p[1]),
                Quat::IDENTITY,
            )
            .expect("on the ground")
    };
    let (lb, fb): (Body, Body) = (
        terrain(front),
        Body {
            id: s.bodies[1],
            ..terrain(back)
        },
    );
    s.place(lb.pose.position, fb.pose.position);

    // B5: the leader's Soul proposes the carry, both join it.
    let next = s.town.tree.next();
    let mut acts = Activities::new(s.header.clone(), s.rules.clone(), next, vec![carry_kind()]);
    let a = ask(&mut s.mint, s.souls[0], 0);
    let activity = acts
        .propose(&mut s.town.tree, &mut s.mint, a, &n(ACTIVITY), ground)
        .expect("proposed");
    for (k, role) in [(0, "souls:carry-front"), (1, "souls:carry-back")] {
        acts.next = s.town.tree.next();
        let a = ask(&mut s.mint, s.souls[k], 0);
        acts.join(
            &mut s.town.tree,
            &mut s.mint,
            &mut crate::controller::Controller::new(),
            a,
            s.bodies[k],
            activity,
            &n(role),
            1,
        )
        .expect("joined");
    }

    // Before the lift: the sweep along the whole route.
    let poses = sweep(&path, &s.fixed).expect("the straight way passes");
    println!("sweep: {poses} poses of the board along the route, none clips");

    let mut carry = Carry::new(
        activity,
        s.board,
        ground,
        Audience::Everyone,
        s.header.clone(),
        s.rules.clone(),
    );
    let lift = s.mint.mint().expect("an id");
    // #5067: the lift's track starts where the board lies.
    let lay = {
        let t = &s.town.tree;
        let at = xform_to(
            t,
            t.handle(s.board).expect("the board"),
            t.handle(ground).expect("the ground"),
        )
        .expect("on the ground");
        (at.pos, at.rot)
    };
    carry
        .lift(
            &mut s.town.tree,
            0,
            lb.pose.position,
            fb.pose.position,
            lay,
            lift,
        )
        .expect("lifted");

    // A4: E23's group read from the tree, and its check.
    let parent = |t: &Tree, id: Id| {
        t.node(t.handle(id).expect("live"))
            .and_then(|n| n.parent())
            .expect("a parent")
    };
    let g = group(activity, s.board, s.bodies[0], s.bodies[1]);
    let scene = Groups {
        parents: [activity, s.board, s.bodies[0], s.bodies[1]]
            .into_iter()
            .map(|i| (i, parent(&s.town.tree, i)))
            .collect(),
        groups: vec![g],
    };
    scene.check().expect("E23's check");
    assert_eq!(parent(&s.town.tree, s.board), activity);
    let links: Vec<Id> = acts
        .members(activity)
        .expect("live")
        .iter()
        .map(|m| m.body)
        .collect();
    assert_eq!(links, s.bodies.to_vec());
    println!(
        "A4: the board {} is the child of the carry's node {}; carriers {} and {} are linked to it ({MEMBER}); E23's check passes, steered by {}",
        s.board.counter(),
        activity.counter(),
        s.bodies[0].counter(),
        s.bodies[1].counter(),
        scene.groups[0].steerer().expect("one steerer")
    );

    // The walk: each carrier its own ordinary route, the follower to SPAN short of the leader's goal.
    let goal = s.door.frame;
    let to = |p: Xz| {
        crate::links::back(&goal, Vec3::new(p[0], s.door.inside.y, p[1]))
            .expect("in the floor's frame")
    };
    let u = [path[4][0] - path[3][0], path[4][1] - path[3][1]];
    let lead_goal = to(path[4]);
    let follow_goal = to(xz(along(Vec3::new(path[4][0], 0, path[4][1]), u, -SPAN)));
    let mut r = Runner::new(TICK);
    for (b, g) in [(lb, lead_goal), (fb, follow_goal)] {
        let legs = s.town.plan(&b, s.door.floor, g).expect("planned");
        assert!(
            legs.iter().any(|l| l.link == Some(s.door.link)),
            "the route goes through the door"
        );
        let legs = legs
            .iter()
            .map(|l| skills::route::Leg {
                to: l.to,
                link: l.link,
            })
            .collect();
        r.add(
            humanoid(),
            b,
            Box::new(skills::route::Route::new(legs, SPEED, TICK)),
        )
        .expect("walking");
    }
    let gh = s.town.tree.handle(ground).expect("the ground");
    let on_plan = |t: &Tree, b: &Body| -> Vec3 {
        if b.pose.frame.node == ground {
            return b.pose.position;
        }
        let h = t.handle(b.pose.frame.node).expect("live");
        xform_to(t, h, gh)
            .expect("a frame")
            .point(b.pose.position)
            .expect("a point")
    };
    let mut walked = 0i64;
    let mut last = lb.pose.position;
    let mut grips: Vec<(Xz, Xz)> = Vec::new();
    let mut tick = 0;
    while !r.runs.is_empty() {
        tick += 1;
        assert!(tick < 4_000, "the carry ends within 200 s");
        s.town.doors.next = s.town.tree.next();
        r.tick(&mut s.town)
            .unwrap_or_else(|e| panic!("tick {tick}: {}: {}", e.name, e.detail));
        let f = on_plan(
            &s.town.tree,
            r.controller.body(s.bodies[0]).expect("leader"),
        );
        let b = on_plan(
            &s.town.tree,
            r.controller.body(s.bodies[1]).expect("follower"),
        );
        walked +=
            (i128::from(f.x - last.x).pow(2) + i128::from(f.z - last.z).pow(2)).isqrt() as i64;
        last = f;
        grips.push((xz(f), xz(b)));
        carry
            .step(&mut s.town.tree, tick * TICK, f, b, &s.fixed)
            .unwrap_or_else(|e| panic!("tick {tick}: {}: {}", e.name, e.detail));
    }
    let (lf, ff) = (
        *r.controller.body(s.bodies[0]).expect("leader"),
        *r.controller.body(s.bodies[1]).expect("follower"),
    );
    assert_eq!(lf.pose.frame.node, s.door.floor, "the leader is inside");
    assert_eq!(ff.pose.frame.node, s.door.floor, "the follower is inside");
    let down = s.mint.mint().expect("an id");
    // #5067: the set-down's track, a sample a tick, the board on the floor at its end.
    let (t0, t1) = carry
        .set_down(
            &s.town.tree,
            (tick + 1) * TICK,
            s.door.floor,
            lf.pose.position,
            ff.pose.position,
            None,
            down,
        )
        .expect("set down");
    let mut lowered = 0;
    for k in 1..=(t1 - t0) / TICK {
        lowered += 1;
        let done = carry
            .lower(&mut s.town.tree, t0 + k * TICK, || {
                unreachable!("its own id")
            })
            .expect("lowered");
        assert_eq!(done, t0 + k * TICK >= t1);
    }
    assert_eq!(parent(&s.town.tree, s.board), s.door.floor);
    let spans: Vec<i64> = grips
        .iter()
        .map(|(f, b)| {
            (i128::from(f[0] - b[0]).pow(2) + i128::from(f[1] - b[1]).pow(2)).isqrt() as i64
        })
        .collect();
    println!(
        "A1: lifted at 0 s, carried {} ticks ({:.1} s): the leader walked {} mm, through door link {} ({} mm wide), and set the board down on floor {} at {:.1} s; carriers {} to {} mm apart (the places say {} mm)",
        tick,
        tick as f64 * TICK as f64 / 1e6,
        walked / 1000,
        s.door.link.counter(),
        s.door.width / 1000,
        s.door.floor.counter(),
        (tick + 1) as f64 * TICK as f64 / 1e6,
        spans.iter().min().expect("ticks") / 1000,
        spans.iter().max().expect("ticks") / 1000,
        SPAN / 1000,
    );
    assert!(walked >= 99_000_000, "100 m carried");

    // A2: the board's track, read back from the log, against the fixed geometry.
    let mut samples = 0;
    let mut clips = Vec::new();
    for e in carry.log.parts.iter().flatten() {
        let EffectBody::Changes(cs) = &e.body else {
            continue;
        };
        for c in cs {
            if let Change::Motion(h) = &c.change
                && h.node == activity
            {
                samples += 1;
                let q = outline(h.pose.position, h.pose.orientation);
                if s.fixed.hit(&q).is_some() {
                    clips.push(h.at);
                }
            }
        }
    }
    println!(
        "A2: the board's track in the log: {samples} samples of the carry's node, {} overlap fixed geometry",
        clips.len()
    );
    assert_eq!(samples, tick as usize + 1 + lowered as usize);
    assert!(clips.is_empty(), "the board overlaps at {clips:?}");

    if let Ok(out) = std::env::var("CARRY_TRACE") {
        let mut walkers = vec![(xz(lb.pose.position), xz(fb.pose.position))];
        walkers.extend(grips.iter().copied());
        trace(&out, &s.fixed, &path, &carry, &walkers);
        println!("trace written: {} ticks", carry.track.len());
    }
}

#[test]
#[ignore = "needs the exported Eden facts file"]
fn a3_a_route_that_turns_into_the_door_is_refused_before_the_lift() {
    let s = setup();
    let d = &s.door;
    let u = [d.inside.x - d.out.x, d.inside.z - d.out.z];
    // Along the wall, 4 m to the side and 0.6 m out, then a right angle into the door.
    let side = [-u[1], u[0]];
    let start = along(along(d.out, side, 4_000_000), u, -600_000);
    let path = vec![
        xz(along(start, side, SPAN)),
        xz(start),
        xz(d.out),
        xz(d.inside),
        xz(along(d.inside, u, INSIDE)),
    ];
    let before = s.town.tree.next();
    let r = sweep(&path, &s.fixed).expect_err("refused");
    println!("A3: {}: {}", r.name, r.detail);
    assert_eq!(r.name, "carry-board-clips");
    assert_eq!(s.town.tree.next(), before, "nothing written");
}

/// The carry as V14's bird's-eye trace: the two carriers, then ten dots along the board, a tick a row, relative to
/// the route's middle; the fixed boxes near the route as outlines.
fn trace(out: &str, fixed: &Fixed, path: &[Xz], carry: &Carry, walkers: &[(Xz, Xz)]) {
    let b = path
        .iter()
        .fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        });
    let o = [(b[0] + b[2]) / 2, (b[1] + b[3]) / 2];
    let cm = |p: Xz| [(p[0] - o[0]) / 10_000, (p[1] - o[1]) / 10_000];
    let near = fixed.within([
        b[0] - 8_000_000,
        b[1] - 8_000_000,
        b[2] + 8_000_000,
        b[3] + 8_000_000,
    ]);
    let outlines: Vec<String> = near
        .iter()
        .map(|q| {
            let pts: Vec<String> = q
                .iter()
                .map(|p| {
                    let c = cm(*p);
                    format!("[{},{}]", c[0], c[1])
                })
                .collect();
            format!(
                "{{\"floor\":0,\"kind\":\"room\",\"pts\":[{}]}}",
                pts.join(",")
            )
        })
        .collect();
    // Twelve bodies: a row's offsets must be even for the view's 16-bit arrays.
    let n = 12;
    let head = format!(
        "{{\"format\":\"birdseye/0\",\"note\":\"B9's carry: two carriers, then ten dots along the board\",\"tick_us\":{TICK},\"ticks\":{},\"bodies\":{n},\"unit\":\"cm\",\"step_cm\":{},\"floors\":[0],\"nodes\":[{{\"name\":\"Eden\",\"floor\":0}}],\"outlines\":[{}]}}",
        carry.track.len(),
        SPEED * TICK / 1_000_000 / 10_000,
        outlines.join(",")
    );
    let mut file = std::io::BufWriter::new(std::fs::File::create(out).expect("the trace file"));
    file.write_all(&(head.len() as u32).to_le_bytes()).unwrap();
    file.write_all(head.as_bytes()).unwrap();
    file.write_all(&vec![0u8; (4 - (4 + head.len()) % 4) % 4])
        .unwrap();
    let on_board = |q: Quat, c: Vec3, x: i64| {
        let v = q.rotate(Vec3::new(x, 0, 0)).expect("a turn");
        [c.x + v.x, c.z + v.z]
    };
    for ((_, c, q), (f, b)) in carry.track.iter().zip(walkers) {
        let mut pts = vec![*f, *b];
        for k in 0..10 {
            pts.push(on_board(*q, *c, -HALF_LENGTH + k * 2 * HALF_LENGTH / 9));
        }
        let mut row = vec![0u8; 5 * n];
        for (k, p) in pts.iter().enumerate() {
            let p = cm(*p);
            row[2 * k..2 * k + 2].copy_from_slice(&(p[0] as i16).to_le_bytes());
            row[2 * n + 2 * k..2 * n + 2 * k + 2].copy_from_slice(&(p[1] as i16).to_le_bytes());
        }
        file.write_all(&row).unwrap();
    }
    file.flush().unwrap();
}

/// 0.135 C2: a load read from its kind's entry, and its checks before the lift.
mod from_entry {
    use replica::rules::json::parse;

    use super::super::{Fixed, GRIP_REACH, Load, REACH, SIDE_REACH};

    const M: i64 = 1_000_000;

    fn entry(path: &str) -> replica::rules::json::Value {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/construction");
        parse(&std::fs::read_to_string(root.join(path)).expect("the entry")).expect("json")
    }

    /// E202 (#5424, E103 D2): a load too low to block a walker is taken from off its ends, each end carrier
    /// `max(0.25 m, its grip's distance in from its end + 0.34 m)` beyond its grip, each end by itself (the 0.34 m, a
    /// body's radius and clearance, the coordinator's refinement of D2): its whole body off the load, within reach of its grip, the same places held the other way round. A load that blocks a walker
    /// keeps [`REACH`].
    #[test]
    fn e202_each_end_carrier_stands_off_its_own_end_of_a_low_load() {
        for (file, places) in [
            ("rack_beam.json", [-1_711_500, 1_711_500]),
            ("two_by_four.json", [-1_254_500, 1_254_500]),
            ("plywood_sheet.json", [-1_254_500, 1_254_500]),
            ("rack_upright.json", [-1_559_000, 1_559_000]),
            ("rack_upright_12ft.json", [-2_169_000, 2_169_000]),
            ("rack_upright_6m.json", [-3_388_000, 3_388_000]),
        ] {
            let load = Load::of(&entry(file)).expect("a load");
            assert_eq!(load.places(), places, "{file}");
            assert!(
                -places[0] > load.half_length && places[1] > load.half_length,
                "{file}: off its ends"
            );
            for (p, g) in places.iter().zip(load.grips) {
                assert!(
                    (p - load.hold_along(g)).abs() <= GRIP_REACH,
                    "{file}: within reach of its grip"
                );
            }
            let r = load.reversed().expect("turned round");
            assert_eq!(
                r.places(),
                [-places[1], -places[0]],
                "{file}: held the other way round"
            );
        }
        let generator = Load::of(&entry("generator.json")).expect("the generator");
        assert_eq!(generator.reach(), [REACH; 2], "a load that blocks a walker");
    }

    /// E202 (#5424): every load in `content/kinds` has its end grips at most 0.36 m in from its ends, so an end carrier
    /// standing off its end ([`Load::reach`]) is within [`GRIP_REACH`] of its grip.
    #[test]
    fn e202_every_load_in_the_library_has_its_end_grips_near_its_ends() {
        fn files(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for f in std::fs::read_dir(d).expect("the library") {
                let p = f.expect("a file").path();
                if p.is_dir() {
                    files(&p, out);
                } else if p.extension().is_some_and(|x| x == "json") {
                    out.push(p);
                }
            }
        }
        let mut all = Vec::new();
        files(
            &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds"),
            &mut all,
        );
        all.sort();
        let mut loads = 0;
        for p in all {
            let Ok(e) = parse(&std::fs::read_to_string(&p).expect("read")) else {
                continue;
            };
            let Ok(load) = Load::of(&e) else { continue };
            loads += 1;
            let inset = [
                load.half_length + load.grips[0],
                load.half_length - load.grips[1],
            ];
            assert!(
                inset.iter().all(|i| *i <= 360_000),
                "{}: its end grips {inset:?} µm in from its ends",
                p.display()
            );
            for (p_at, g) in load.places().iter().zip(load.grips) {
                assert!(
                    (p_at - load.hold_along(g)).abs() <= GRIP_REACH,
                    "{}: reach",
                    p.display()
                );
            }
        }
        assert!(loads >= 12, "the library's loads: {loads}");
    }

    /// E210 (#5462, E103 D4): a load is carried with its two end grips 1.05 m above its carriers' feet, its node
    /// [`HEIGHT`] less how far they are above its middle as it is held. The issue's values within 1 mm: the generator
    /// rises to 1.54 m; the beam, the 2x4, the sheet and the lying frames stay; the stair flight, whose top would be
    /// 3.03 m so carried, keeps its middle at 1.05 m. Held the other way round, the same; a part taken lying turned its
    /// own way (`Load::held_at`) by its grips too, one taken standing [`STAND_LIFT`].
    #[test]
    fn e210_a_load_is_carried_with_its_grips_at_1_05_m() {
        use super::super::{HEIGHT, STAND_LIFT};
        use replica::pose::{Quat, Vec3};
        let cases = [
            ("rack_beam.json", 1_050_000, HEIGHT),
            ("deck_beam.json", 1_050_000, HEIGHT),
            ("plywood_sheet.json", 1_050_500, HEIGHT),
            ("two_by_four.json", 1_050_500, HEIGHT),
            ("rack_upright.json", 1_050_000, HEIGHT),
            ("rack_upright_12ft.json", 1_050_000, HEIGHT),
            ("rack_upright_6m.json", 1_050_000, HEIGHT),
            ("generator.json", 1_540_000, HEIGHT),
            ("pallet_crates.json", 1_525_000, HEIGHT),
            ("timber_bundle.json", 1_050_000, HEIGHT),
            ("stair_flight.json", 1_050_000, 60_000),
        ];
        for (file, node, hands) in cases {
            let l = Load::of(&entry(file)).expect("a load");
            let grip = l.carried + l.turn.rotate(l.grip_mid).expect("turned").y;
            println!("{file}: its node {} µm, its grips {grip} µm up", l.carried);
            assert!(
                (l.carried - node).abs() <= 1_000,
                "{file}: its node {}",
                l.carried
            );
            assert!((grip - hands).abs() <= 1_000, "{file}: its grips {grip}");
            let (_, [low, high]) = l.as_held().expect("held");
            assert!(low >= 50_000, "{file}: its lowest side {low}");
            assert!(
                high <= 2_100_000 || l.carried == HEIGHT,
                "{file}: its top {high}"
            );
            let r = l.reversed().expect("turned round");
            assert_eq!(r.carried, l.carried, "{file}: held the other way round");
        }
        // Taken lying turned its own way: the 2.4 m frame laid flat (its middle on its node), the beam where its origin
        // is (its middle 51 mm above its node): each as it was, its grips at 1.05 m and 1.101 m. Taken standing, lifted.
        let frame = Load::of(&entry("rack_upright.json")).expect("the frame");
        let lying = frame.held_at(Vec3::ZERO, frame.turn).expect("taken lying");
        assert!(
            (lying.carried - HEIGHT).abs() <= 1_000,
            "a lying frame taken: {}",
            lying.carried
        );
        let standing = frame
            .held_at(Vec3::ZERO, Quat::IDENTITY)
            .expect("taken standing");
        assert_eq!(standing.carried, STAND_LIFT, "a frame taken standing");
        let beam = Load::of(&entry("rack_beam.json")).expect("the beam");
        let taken = beam.held_at(Vec3::ZERO, beam.turn).expect("taken");
        assert_eq!(
            (taken.carried, taken.above),
            (HEIGHT, 51_000),
            "a beam taken where its origin is"
        );
    }

    /// E202 (#5424, E103 D3): each side carrier holds the free grip between the ends it stands nearest along the load,
    /// in join order, ties to the lower number; past the grips, none.
    #[test]
    fn e202_sides_hold_the_free_grip_they_stand_nearest() {
        use super::super::pair_sides;
        let g = [-1_400_000, 0, 1_400_000];
        assert_eq!(
            pair_sides(&g, &[1_300_000, -1_500_000, 100_000]),
            [Some(2), Some(0), Some(1)]
        );
        assert_eq!(
            pair_sides(&g, &[0, 0]),
            [Some(1), Some(0)],
            "the second nearest free one, the lower on a tie"
        );
        assert_eq!(
            pair_sides(&[-1, 1], &[0]),
            [Some(0)],
            "a tie: the lower number"
        );
        assert_eq!(pair_sides(&[5], &[5, 5]), [Some(0), None], "past its grips");
    }

    #[test]
    fn c2_the_beam_and_the_upright_as_their_entries_state() {
        let beam = Load::of(&entry("rack_beam.json")).expect("the beam");
        assert_eq!(
            beam,
            Load {
                half_length: 1_371_500,
                half_width: 51_000,
                grips: [-1_197_000, 1_197_000],
                crew: 2,
                ..beam
            }
        );
        let upright = Load::of(&entry("rack_upright.json")).expect("the upright");
        assert_eq!(
            upright,
            Load {
                half_length: 1_219_000,
                half_width: 609_500,
                grips: [-900_000, 1_088_000],
                crew: 2,
                ..upright
            }
        );
        // E202: on its end braces, 0.319 m and 0.131 m in from its ends; lying, each carrier 0.34 m off its own end.
        assert_eq!(upright.places(), [-1_559_000, 1_559_000]);
        // 0.135 C6: the 6.1 m frame, held standing by one and carried by four to six, one at each of its six grips (a
        // crew of six: its front, its back and four sides).
        let tall = Load::of(&entry("rack_upright_6m.json")).expect("the 6.1 m upright");
        assert_eq!(
            tall,
            Load {
                half_length: 3_048_000,
                half_width: 609_500,
                grips: [-2_748_000, 2_748_000],
                inner: [
                    Some(-1_649_000),
                    Some(-550_000),
                    Some(550_000),
                    Some(1_649_000)
                ],
                crew: 4,
                ..tall
            }
        );
        assert_eq!(tall.most(), 6);
    }

    /// 0.135 C4: held in the carry's slot, each load's long axis runs along the carry's +x, from the back carrier to
    /// the front (the beam's z, the upright's y), the beam on its edge and the upright flat, its middle at the slot's origin;
    /// set down between carriers facing +z, it lies the same way, its middle between them and its lowest side on the
    /// floor. B9's board is held as before.
    #[test]
    fn c4_a_load_is_held_and_set_down_lengthwise_between_its_carriers() {
        use replica::pose::{Quat, Vec3};
        let near = |a: Vec3, b: Vec3| {
            (a.x - b.x).abs() <= 2 && (a.y - b.y).abs() <= 2 && (a.z - b.z).abs() <= 2
        };
        // Each load's long axis, the side that lies across, and the side that stands up, from its middle, µm: the
        // beam stays on its edge, the upright is laid flat.
        for (name, file, long, wide, thin) in [
            (
                "beam",
                "rack_beam.json",
                Vec3::new(0, 0, 1_371_500),
                Vec3::new(25_500, 0, 0),
                Vec3::new(0, 51_000, 0),
            ),
            (
                "upright",
                "rack_upright.json",
                Vec3::new(0, 1_219_000, 0),
                Vec3::new(609_500, 0, 0),
                Vec3::new(0, 0, 38_000),
            ),
        ] {
            let load = Load::of(&entry(file)).unwrap();
            let (at, q) = load.held().unwrap();
            // Its long axis's end, from its middle, turned: along the carry's +x, by half its length.
            let end = q.rotate(long).unwrap();
            assert!(
                near(end, Vec3::new(load.half_length, 0, 0)),
                "{name}: its length runs between the carriers: {end:?}"
            );
            let across = q.rotate(wide).unwrap();
            assert!(
                across.y.abs() <= 2 && across.x.abs() <= 2,
                "{name}: its wider side lies across: {across:?}"
            );
            let up = q.rotate(thin).unwrap();
            assert!(
                up.x.abs() <= 2 && up.z.abs() <= 2,
                "{name}: its thinnest side stands up: {up:?}"
            );
            let middle = q.rotate(load.middle).unwrap();
            assert!(
                near(
                    Vec3::new(at.x + middle.x, at.y + middle.y, at.z + middle.z),
                    Vec3::ZERO
                ),
                "{name}: its middle at the slot's origin"
            );
            // Set down between carriers that face +z (the carry's +x turned a quarter turn).
            let facing = Quat::from_yaw_mdeg(-90_000).unwrap();
            assert!(near(
                facing.rotate(Vec3::new(1_000_000, 0, 0)).unwrap(),
                Vec3::new(0, 0, 1_000_000)
            ));
            let c = Vec3::new(5 * M, 0, -3 * M);
            let (p, o) = load.resting(c, facing).unwrap();
            let m = o.rotate(load.middle).unwrap();
            assert!(
                near(
                    Vec3::new(p.x + m.x, p.y + m.y, p.z + m.z),
                    Vec3::new(c.x, up.y.abs(), c.z)
                ),
                "{name}: its middle between the carriers, its lowest side on the floor"
            );
            let end = o.rotate(long).unwrap();
            assert!(
                near(end, Vec3::new(0, 0, load.half_length)),
                "{name}: set down lengthwise along the way they faced: {end:?}"
            );
        }
        let board = Load::board();
        assert_eq!(board.held().unwrap(), (Vec3::ZERO, Quat::IDENTITY));
        let q = Quat::from_yaw_mdeg(30_000).unwrap();
        assert_eq!(
            board.resting(Vec3::new(1, 2, 3), q).unwrap(),
            (Vec3::new(1, 2, 3), q)
        );
    }

    /// A frame taken standing from its stand is held upright, not laid flat: set down where a carry breaks off, its
    /// posts' feet rest on the floor. Before, it kept the flat rest (half its thickness) under its middle, and sank
    /// 1.18 m, half its height, into the ground. Held as its entry turns it, the rest is as before.
    #[test]
    fn a_load_held_standing_is_set_down_on_its_feet() {
        use replica::pose::{Quat, Vec3};
        let load = Load::of(&entry("rack_upright.json")).unwrap();
        let c = Vec3::new(5 * M, 0, -3 * M);
        let facing = Quat::from_yaw_mdeg(-90_000).unwrap();
        let standing = load.held_at(Vec3::ZERO, Quat::IDENTITY).unwrap();
        // #5067: lifted 0.15 m, not carried a metre up; its middle half its height above its node (its foot).
        assert_eq!(
            (standing.carried, standing.above),
            (super::super::STAND_LIFT, load.half.y)
        );
        let (p, o) = standing.resting(c, facing).unwrap();
        assert_eq!(
            p.y,
            c.y,
            "its feet on the floor, not {} µm under it",
            c.y - p.y
        );
        assert_eq!(o.rotate(Vec3::new(0, M, 0)).unwrap().y, M, "still standing");
        let flat = load.held_at(load.held().unwrap().0, load.turn).unwrap();
        assert_eq!((flat.carried, flat.above), (super::super::HEIGHT, 0));
        assert_eq!(
            flat.rest, load.rest,
            "laid flat as its entry turns it: rest unchanged"
        );
        assert_eq!(
            flat.resting(c, facing).unwrap(),
            load.resting(c, facing).unwrap()
        );
    }

    /// Two walls with a 0.9 m passage between them, across a straight way east: the upright (1.22 m wide) is refused
    /// before the lift (`carry-unproven` since 0.135 R2: no way that turns it is found within the search's small
    /// budget) and the beam (0.1 m) is not; a crew of one and a carrier off its grip are refused by name.
    #[test]
    fn c2_a_passage_a_crew_and_a_grip_refused_before_the_lift() {
        let wall = |z0: i64, z1: i64| {
            [
                [10 * M, z0],
                [10 * M + 200_000, z0],
                [10 * M + 200_000, z1],
                [10 * M, z1],
            ]
        };
        let fixed = Fixed::new(vec![wall(450_000, 3 * M), wall(-3 * M, -450_000)]);
        for (name, load, ok) in [
            (
                "upright",
                Load::of(&entry("rack_upright.json")).unwrap(),
                false,
            ),
            ("beam", Load::of(&entry("rack_beam.json")).unwrap(), true),
        ] {
            let [b, f] = load.places();
            let r = load.check(2, [f, 0], [b, 0], [0, 0], None, Some(([20 * M, 0], &fixed)));
            match ok {
                true => assert!(r.is_ok(), "{name}: {r:?}"),
                false => assert_eq!(r.map_err(|e| e.name), Err("carry-unproven"), "{name}"),
            }
        }
        let beam = Load::of(&entry("rack_beam.json")).unwrap();
        let [b, f] = beam.places();
        let crew = beam.check(1, [f, 0], [b, 0], [0, 0], None, None);
        assert_eq!(crew.map_err(|e| e.name), Err("carry-crew-too-small"));
        let off = beam.check(2, [f + GRIP_REACH + 400_000, 0], [b, 0], [0, 0], None, None);
        assert_eq!(off.map_err(|e| e.name), Err("carry-grip-out-of-reach"));
    }

    /// 0.135 C4: the grips lie along the load's own long axis. A beam lying with its length along z is taken by
    /// carriers at its ends (either way round), not by carriers standing beside it; a standing upright is taken along
    /// the line its carriers stand on.
    #[test]
    fn c4_carriers_stand_at_the_ends_of_the_load_as_it_lies() {
        use replica::pose::Quat;
        let beam = Load::of(&entry("rack_beam.json")).unwrap();
        let axis = beam
            .lies_along(Quat::IDENTITY)
            .unwrap()
            .expect("it lies flat");
        assert_eq!(axis, [0, beam.half_length]);
        let [b, f] = beam.places();
        let ends = beam.check(2, [0, f], [0, b], [0, 0], Some(axis), None);
        assert!(ends.is_ok(), "at its ends: {ends:?}");
        let beside = beam.check(2, [f, 0], [b, 0], [0, 0], Some(axis), None);
        assert_eq!(beside.map_err(|e| e.name), Err("carry-grip-out-of-reach"));
        let back = beam.reversed().unwrap();
        let [b, f] = back.places();
        let other = back.check(2, [0, -f], [0, -b], [0, 0], Some([0, -axis[1]]), None);
        assert!(other.is_ok(), "the other way round: {other:?}");
        let upright = Load::of(&entry("rack_upright.json")).unwrap();
        assert_eq!(
            upright.lies_along(Quat::IDENTITY).unwrap(),
            None,
            "it stands"
        );
    }

    /// 0.135 C5: a carrier at every grip. A plank with five grips takes five at most; its three sides stand beside
    /// its middle grips, alternating sides, and each is checked at its grip by name. Turned the other way round its
    /// middle grips are taken from its new back. A side's place is kept in the carry's frame.
    #[test]
    fn c5_one_carrier_at_each_grip_and_each_side_checked_by_name() {
        use super::super::Carry;
        use replica::ids::{Id, Scope};
        use replica::pose::Vec3;
        let plank = Load::of(
            &parse(
                r#"{"kind": "test:plank", "geometry": {"bounds_mm": [6000, 100, 300]},
                "state": {"hold_crew": {"default": 4}},
                "points": {"a": {"role": "grip", "at_mm": [-2800, 50, 0]}, "b": {"role": "grip", "at_mm": [-1400, 50, 0]},
                    "c": {"role": "grip", "at_mm": [0, 50, 0]}, "d": {"role": "grip", "at_mm": [1400, 50, 0]},
                    "e": {"role": "grip", "at_mm": [2800, 50, 0]}}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(plank.most(), 5);
        assert_eq!(
            plank.inner,
            [Some(-1_400_000), Some(0), Some(1_400_000), None]
        );
        let off = 150_000 + SIDE_REACH;
        assert_eq!(
            plank.side_places(),
            vec![[-1_400_000, off], [0, -off], [1_400_000, off]]
        );
        let back = plank.reversed().unwrap();
        assert_eq!(
            back.inner,
            [Some(-1_400_000), Some(0), Some(1_400_000), None]
        );
        let id = |n| Id::new(Scope([1; 16]), n).unwrap();
        let [b, f] = plank.places();
        let sides: Vec<(Id, [i64; 2])> = plank
            .side_places()
            .into_iter()
            .enumerate()
            .map(|(k, p)| (id(k as u64 + 3), p))
            .collect();
        let check = |s: &[(Id, [i64; 2])], crew| {
            plank.check_sides(
                crew,
                [f, 0],
                [b, 0],
                [0, 0],
                Some([plank.half_length, 0]),
                s,
                &[],
            )
        };
        assert!(check(&sides, 5).is_ok(), "{:?}", check(&sides, 5));
        let six = check(&sides, 6).unwrap_err();
        assert_eq!(six.name, "carry-crew-too-large");
        let mut far = sides.clone();
        far[2].1 = [1_400_000, off + GRIP_REACH];
        let r = check(&far, 5).unwrap_err();
        assert_eq!(r.name, "carry-grip-out-of-reach");
        assert!(
            r.detail.contains(&replica::world_model::show(id(5))),
            "{}",
            r.detail
        );
        // The carry's frame: along from the back toward the front, across its +z.
        let (fr, bk) = (Vec3::new(f, 0, 0), Vec3::new(b, 0, 0));
        assert_eq!(Carry::place_of(fr, bk, Vec3::new(0, 0, off)), [0, off]);
        let turned = |v: Vec3| Vec3::new(-v.z, 0, v.x);
        assert_eq!(
            Carry::place_of(turned(fr), turned(bk), turned(Vec3::new(1_400_000, 0, off))),
            [1_400_000, off]
        );
    }
}

/// 0.135 C7: every step of a carried load is checked against fixed geometry, with or without a named destination.
mod each_step {
    use replica::rules::json::parse;

    use super::super::{Fixed, Load, Quad, SWEEP_STEP, node_bears, node_way, outline, way};

    const M: i64 = 1_000_000;

    /// A 6.1 m frame, 1.2 m wide, its grips 1.75 m from its middle: its ends reach 0.95 m beyond its carriers.
    fn frame() -> Load {
        Load::of(
            &parse(
                r#"{"kind": "test:frame", "geometry": {"bounds_mm": [1200, 6100, 76]},
                "points": {"a": {"role": "grip", "at_mm": [0, 1300, 0]}, "b": {"role": "grip", "at_mm": [0, 4800, 0]}}}"#,
            )
            .unwrap(),
        )
        .unwrap()
    }

    fn post(x: i64, z: i64, half: i64) -> Quad {
        [
            [x - half, z - half],
            [x + half, z - half],
            [x + half, z + half],
            [x - half, z + half],
        ]
    }

    /// Carried lengthways east toward a wall across the way, a tick's walk at a time, with no destination named:
    /// every step short of the wall passes, and the first whose load would meet it is refused `carry-load-blocked`,
    /// naming the wall. The load's front end reaches it while its front carrier is still short of it.
    #[test]
    fn c7_a_long_load_carried_toward_a_wall_is_stopped_at_it() {
        let load = frame();
        assert_eq!(load.half_length, 3_050_000);
        let wall = [
            [20 * M, -3 * M],
            [20 * M + 200_000, -3 * M],
            [20 * M + 200_000, 3 * M],
            [20 * M, 3 * M],
        ];
        let fixed = Fixed::new(vec![wall]);
        let [b, f] = load.places();
        let at = |x: i64| ([x + f, 0], [x + b, 0]);
        let tick = 70_000;
        let mut x = 0;
        let r = loop {
            match way(&fixed, &load, at(x), at(x + tick), &[]) {
                Ok(()) => x += tick,
                Err(r) => break r,
            }
            assert!(x < 30 * M, "stopped before 30 m");
        };
        assert_eq!(r.name, "carry-load-blocked");
        assert!(r.detail.contains("(20000, -3000)"), "{}", r.detail);
        let front_end = x + tick + load.half_length;
        assert!(
            front_end > 20 * M && front_end - 20 * M <= tick,
            "{front_end}"
        );
        // E202: a low load's carriers stand off its ends (its grips here 1.75 m in: never on it), so its front carrier
        // leads it, 75 mm beyond its front end, and meets the wall with it.
        assert_eq!(
            f - load.half_length,
            super::super::END_CLEAR,
            "the front carrier off its end"
        );
    }

    /// One long tick that would sweep a thin load through a post between its carriers, the load clear of it before
    /// and after: refused, since the way is checked at every [`SWEEP_STEP`], not only where it ends.
    #[test]
    fn c7_a_post_between_the_carriers_is_not_jumped() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/construction/rack_beam.json");
        let beam = Load::of(&parse(&std::fs::read_to_string(root).unwrap()).unwrap()).unwrap();
        let [b, f] = beam.places();
        // The beam along z, its carriers north and south of the post; they walk east past it in one step.
        let at = |x: i64| ([x, f], [x, b]);
        let fixed = Fixed::new(vec![post(10 * M, 0, 50_000)]);
        let (from, to) = (at(10 * M - 4 * SWEEP_STEP), at(10 * M + 4 * SWEEP_STEP));
        assert!(fixed.hit(&outline(from.0, from.1, &beam)).is_none());
        assert!(fixed.hit(&outline(to.0, to.1, &beam)).is_none());
        let r = way(&fixed, &beam, from, to, &[]).unwrap_err();
        assert_eq!(r.name, "carry-load-blocked");
        // With no post the same step passes; a step that does not move is checked where it stands.
        assert!(way(&Fixed::new(Vec::new()), &beam, from, to, &[]).is_ok());
        assert!(way(&fixed, &beam, at(10 * M), at(10 * M), &[]).is_err());
    }

    /// FOR-FABLE 6: a 2x4 on a set-in's track, its node at any height. Level with the top of a beam it slides over it
    /// (touching is not meeting) and rests on it; a millimetre lower it meets it; raised beside the beam it meets
    /// nothing; raised from under it, it meets it.
    #[test]
    fn a_part_slides_on_the_top_of_a_beam_and_never_through_it() {
        let load = Load::of(
            &parse(
                r#"{"kind": "test:two_by_four", "geometry": {"bounds_mm": [1829, 89, 38]},
                "points": {"a": {"role": "grip", "at_mm": [-732, 44, 0]}, "b": {"role": "grip", "at_mm": [732, 44, 0]}}}"#,
            )
            .unwrap(),
        )
        .unwrap();
        // A beam along z at x = 572 mm, 51 mm wide, its top 1.902 m up.
        let beam: Quad = [
            [546_500, -1_372_000],
            [597_500, -1_372_000],
            [597_500, 1_372_000],
            [546_500, 1_372_000],
        ];
        let fixed = Fixed::with_heights(vec![beam], vec![[1_800_000, 1_902_000]]);
        let half = load.held_half().unwrap().y;
        let at = |x: i64, low: i64| {
            (
                replica::pose::Vec3::new(x, low + half, 0),
                replica::pose::Quat::IDENTITY,
            )
        };
        let (out, top) = (2_200_000, 1_902_000);
        assert!(node_way(&fixed, &load, 0, at(out, 1_005_500), at(out, top)).is_ok());
        assert!(node_way(&fixed, &load, 0, at(out, top), at(0, top)).is_ok());
        let r = node_way(&fixed, &load, 0, at(out, top - 1_000), at(0, top - 1_000)).unwrap_err();
        assert_eq!(r.name, "part.way-blocked");
        let r = node_way(&fixed, &load, 0, at(0, 1_005_500), at(0, top)).unwrap_err();
        assert_eq!(r.name, "part.way-blocked", "raised from under the beam");
        assert_eq!(node_bears(&fixed, &load, 0, at(out, top)), Ok(false));
        assert_eq!(node_bears(&fixed, &load, 0, at(1_400_000, top)), Ok(true));
        assert_eq!(
            node_bears(&fixed, &load, 0, at(1_400_000, top + 50_000)),
            Ok(false)
        );
    }

    /// Held at its carriers' height (1.05 m), a load passes over a low box (a beam seated low in a bay, and one seated
    /// in its high slot, whose top is 0.965 m up) and is stopped by one as high as it is carried.
    #[test]
    fn c7_a_load_passes_over_a_low_box_not_through_a_high_one() {
        let load = frame();
        let [b, f] = load.places();
        let at = |x: i64| ([x + f, 0], [x + b, 0]);
        let band = load.as_held().unwrap().1;
        assert!(
            band[0] < super::super::HEIGHT && band[1] > super::super::HEIGHT,
            "{band:?}"
        );
        let low = Fixed::with_heights(vec![post(6 * M, 0, 100_000)], vec![[254_000, 356_000]]);
        assert!(way(&low, &load, at(0), at(8 * M), &[]).is_ok());
        let seated = Fixed::with_heights(vec![post(6 * M, 0, 100_000)], vec![[863_000, 965_000]]);
        assert!(way(&seated, &load, at(0), at(8 * M), &[]).is_ok());
        let high = Fixed::with_heights(
            vec![post(6 * M, 0, 100_000)],
            vec![[super::super::HEIGHT - 50_000, super::super::HEIGHT + 50_000]],
        );
        let r = way(&high, &load, at(0), at(8 * M), &[]).unwrap_err();
        assert_eq!(r.name, "carry-load-blocked");
    }

    /// What a load takes up as it is held: the upright laid flat (its entry's turn) is 2.44 m along the carry, 1.22 m
    /// across and 76 mm deep; held standing, as a crew takes it from its slot, 1.22 m along, 76 mm across and 2.44 m
    /// high.
    #[test]
    fn c7_a_load_takes_up_what_it_does_as_it_is_held() {
        use replica::pose::{Quat, Vec3};
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/construction/rack_upright.json");
        let up = Load::of(&parse(&std::fs::read_to_string(root).unwrap()).unwrap()).unwrap();
        let near = |a: Vec3, b: Vec3| {
            (a.x - b.x).abs() <= 2 && (a.y - b.y).abs() <= 2 && (a.z - b.z).abs() <= 2
        };
        let flat = up.held_half().unwrap();
        assert!(
            near(flat, Vec3::new(1_219_000, 38_000, 609_500)),
            "{flat:?}"
        );
        let standing = Load {
            turn: Quat::IDENTITY,
            ..up
        };
        let e = standing.held_half().unwrap();
        assert!(near(e, Vec3::new(609_500, 1_219_000, 38_000)), "{e:?}");
        let (plan, band) = standing.as_held().unwrap();
        assert_eq!((plan.half_length, plan.half_width), (e.x, e.z));
        assert_eq!(
            band,
            [super::super::HEIGHT - e.y, super::super::HEIGHT + e.y]
        );
    }

    /// What its load already met where the carry began (a part taken from beside the parts of its bay) is passed, so
    /// it can be carried out from there; any other geometry on the way still stops it.
    #[test]
    fn c7_a_load_carried_out_from_beside_what_it_touched() {
        let load = frame();
        let [b, f] = load.places();
        let at = |x: i64| ([x + f, 0], [x + b, 0]);
        let beside = post(0, 600_000, 100_000);
        let fixed = Fixed::new(vec![beside, post(10 * M, 0, 100_000)]);
        let began = fixed.hits(&outline(at(0).0, at(0).1, &load));
        assert_eq!(began, vec![beside]);
        assert!(way(&fixed, &load, at(0), at(SWEEP_STEP), &[]).is_err());
        assert!(way(&fixed, &load, at(0), at(SWEEP_STEP), &began).is_ok());
        let r = way(&fixed, &load, at(0), at(8 * M), &began).unwrap_err();
        assert!(r.detail.contains("(9900, -100)"), "{}", r.detail);
    }

    fn upright() -> Load {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/construction/rack_upright.json");
        Load::of(&parse(&std::fs::read_to_string(root).unwrap()).unwrap()).unwrap()
    }

    /// An upright held standing, as a crew takes it from its slot, reaches 2.12 m: a lintel over a doorway (2.1 to
    /// 2.4 m) and a beam seated high (1.98 to 2.08 m) stop it, though a walking body passes under both.
    #[test]
    fn c7_a_load_held_standing_is_stopped_by_a_lintel_and_a_high_beam() {
        use replica::pose::Quat;
        let standing = Load {
            turn: Quat::IDENTITY,
            ..upright()
        };
        assert!(standing.as_held().unwrap().1[1] > 2_100_000);
        let at = |x: i64| ([x + M, 0], [x - M, 0]);
        for (name, h) in [
            ("lintel", [2_100_000, 2_400_000]),
            ("beam", [1_981_000, 2_083_000]),
        ] {
            let fixed = Fixed::with_heights(vec![post(5 * M, 0, 100_000)], vec![h]);
            let r = way(&fixed, &standing, at(0), at(8 * M), &[]).unwrap_err();
            assert_eq!(r.name, "carry-load-blocked", "{name}");
            let clear = outline(at(5 * M).0, at(5 * M).1, &standing.as_held().unwrap().0);
            assert!(
                fixed.hit(&clear).is_none(),
                "{name}: a walking body passes under it"
            );
            assert!(fixed.within([4 * M, -M, 6 * M, M]).is_empty(), "{name}");
        }
    }

    /// N2's test world, read as fixed geometry: boxes that start above a walking body's height (its lintels and its
    /// upper floor's walls on the building's lowest floor) are kept, with their heights, and B9's checks still do not
    /// see them.
    #[test]
    fn c7_fixed_geometry_keeps_the_boxes_above_a_body() {
        let w = testworld::generate(1, 0).unwrap();
        let im = import_eden::load(&w.text).unwrap();
        let fixed = Fixed::of(&im.tree, im.nodes["ground"]).unwrap();
        let high: Vec<usize> = (0..fixed.quads.len())
            .filter(|k| fixed.heights[*k][0] >= 1_800_000)
            .collect();
        println!(
            "{} boxes, {} start 1.8 m or more above their floor",
            fixed.quads.len(),
            high.len()
        );
        assert!(!high.is_empty(), "boxes above a body are kept");
        // A node with no ground of its own (a thing) has no fixed geometry: a carry over it is not stopped for want of
        // a scene.
        let thing = Fixed::of(&im.tree, im.nodes["world"]).unwrap();
        assert!(thing.quads.is_empty());
        // B9's checks read only the boxes a walking body meets.
        for k in high {
            let q = &fixed.quads[k];
            let b = [
                q.iter().map(|p| p[0]).min().unwrap(),
                q.iter().map(|p| p[1]).min().unwrap(),
                q.iter().map(|p| p[0]).max().unwrap(),
                q.iter().map(|p| p[1]).max().unwrap(),
            ];
            assert!(
                !fixed.within(b).iter().any(|f| std::ptr::eq(*f, q)),
                "box {k}"
            );
        }
    }

    /// What its load began in is passed only until it is clear of it: carried away from a wall it touched at the lift,
    /// then turned back into it, it is stopped.
    #[test]
    fn c7_a_load_clear_of_what_it_began_in_is_stopped_by_it_again() {
        let load = frame();
        let [b, f] = load.places();
        let at = |x: i64, z: i64| ([x + f, z], [x + b, z]);
        // The wall along x, just touching the frame's +z side where it was lifted.
        let wall = [
            [-4 * M, 500_000],
            [4 * M, 500_000],
            [4 * M, 750_000],
            [-4 * M, 750_000],
        ];
        let fixed = Fixed::new(vec![wall]);
        let mut but = fixed.hits(&outline(at(0, 0).0, at(0, 0).1, &load));
        assert_eq!(but, vec![wall]);
        assert!(
            super::super::step_way(&fixed, &load, at(0, 0), at(0, -SWEEP_STEP), &mut but).is_ok()
        );
        assert_eq!(but, vec![wall], "still touching it");
        assert!(
            super::super::step_way(&fixed, &load, at(0, -SWEEP_STEP), at(0, -M), &mut but).is_ok()
        );
        assert!(but.is_empty(), "clear of it");
        // Turned so its front end swings up through the wall.
        let turned = ([2 * M, 1_500_000], [-2 * M, -M]);
        let r = super::super::step_way(&fixed, &load, at(0, -M), turned, &mut but).unwrap_err();
        assert_eq!(r.name, "carry-load-blocked");
    }

    /// Carried over a low box (a bench, 0.45 m) and stopped by a high one beyond it, it is set down on the bench, not
    /// through it; stopped clear of the bench, on the floor.
    #[test]
    fn c7_a_load_stopped_over_a_low_box_rests_on_it() {
        let load = frame();
        let [b, f] = load.places();
        let at = |x: i64| ([x + f, 0], [x + b, 0]);
        let bench = post(0, 0, 400_000);
        let wall = [
            [5 * M, -3 * M],
            [5 * M + 200_000, -3 * M],
            [5 * M + 200_000, 3 * M],
            [5 * M, 3 * M],
        ];
        let fixed = Fixed::with_heights(vec![bench, wall], vec![[0, 450_000], [0, 2_400_000]]);
        let tick = 70_000;
        let mut x = -M;
        loop {
            match way(&fixed, &load, at(x), at(x + tick), &[]) {
                Ok(()) => x += tick,
                Err(r) => {
                    assert_eq!(r.name, "carry-load-blocked");
                    break;
                }
            }
        }
        assert_eq!(
            super::super::rest_top(&fixed, &load, at(x), &[]).unwrap(),
            450_000
        );
        assert_eq!(
            super::super::rest_top(&fixed, &load, at(10 * M), &[]).unwrap(),
            0
        );
    }

    /// Every set-down rests the load on a low box under it, not inside it: where a carry broken off last had it (a
    /// partner left, its carriers drifted apart, the world restarted, a step was blocked: `Carry::set_down_here`) and
    /// where the crew sets it down (`Carry::set_down`), both through `Carry::rests_on`. On N2's test world with one
    /// box (0.3 m high) on the open ground: over it, 300 mm up; 12 m off it, on the ground.
    #[test]
    fn c7_every_set_down_rests_on_a_low_box_not_in_it() {
        use replica::pose::{Quat, Vec3};
        use replica::world_model::Audience;

        use super::super::{Carry, HEIGHT};
        let w = testworld::generate(1, 40).unwrap();
        let im = import_eden::load(&w.text).unwrap();
        let (tree, ground) = (&im.tree, im.nodes["ground"]);
        // A box on the open ground (the others stand in rooms and the hall).
        let bx = (1..=40)
            .map(|n| im.nodes[&format!("box-{n:05}")])
            .find(|b| tree.node(tree.handle(*b).unwrap()).unwrap().parent() == Some(ground))
            .expect("a box on the open ground");
        let gh = tree.handle(ground).unwrap();
        let at = crate::ground::scene::xform_to(tree, tree.handle(bx).unwrap(), gh)
            .unwrap()
            .pos;
        // Its load a node not in the world's tree: one carried has no boxes there.
        let load = replica::ids::Id::new(im.nodes["world"].scope(), 999_999).unwrap();
        let mut carry = Carry::new(
            im.nodes["world"],
            load,
            ground,
            Audience::Everyone,
            super::header(im.nodes["world"]),
            im.rules.clone(),
        );
        carry.load = frame();
        let q = Quat::IDENTITY;
        // Broken off: its last sample, at carrying height over the box, lowered to the floor.
        carry.track.push((0, Vec3::new(at.x, HEIGHT, at.z), q));
        let (c, q) = (carry.track[0].1, carry.track[0].2);
        let floor = Vec3::new(c.x, c.y - HEIGHT, c.z);
        assert_eq!(carry.rests_on(tree, ground, floor, q).unwrap(), 300_000);
        // The crew's set-down between its carriers, 12 m off the box: on the ground.
        let off = Vec3::new(at.x, 0, at.z + 12 * M);
        assert_eq!(carry.rests_on(tree, ground, off, q).unwrap(), 0);
        // A part laid down from where it is seated is not set on its own boxes.
        carry.board = bx;
        assert_eq!(carry.rests_on(tree, ground, floor, q).unwrap(), 0);
        // On another node, what the last step found.
        carry.raise = 7;
        assert_eq!(
            carry.rests_on(tree, im.nodes["world"], floor, q).unwrap(),
            7
        );
    }

    /// A take broken off on its track (#5067, review): a part that rested on the ground goes back along the track to
    /// where it lay; one taken out of a slot or a stand, unjoined as it was taken, never goes back to hang there. It
    /// goes straight down from where the node is, to rest on its carriers' floor.
    #[test]
    fn a_take_broken_off_sets_a_part_back_only_where_it_rested_on_the_ground() {
        use replica::pose::{Quat, Vec3};
        use replica::world_model::Audience;

        use super::super::{Carry, HEIGHT, Phase};
        let w = testworld::generate(1, 40).unwrap();
        let im = import_eden::load(&w.text).unwrap();
        let (tree, ground) = (&im.tree, im.nodes["ground"]);
        let load = replica::ids::Id::new(im.nodes["world"].scope(), 999_999).unwrap();
        let carry = || {
            let mut c = Carry::new(
                im.nodes["world"],
                load,
                ground,
                Audience::Everyone,
                super::header(im.nodes["world"]),
                im.rules.clone(),
            );
            c.load = frame();
            c
        };
        let q = Quat::IDENTITY;
        // 60 m off the world's things. Taken from a slot 1.4 m up and 1 m east of its carriers' middle.
        let slot = (Vec3::new(-59 * M, 1_400_000, 60 * M), q);
        let hands = (Vec3::new(-60 * M, HEIGHT, 60 * M), q);
        let lay = (ground, slot.0, q);
        let mut rested = carry();
        rested.take_up(0, slot, hands, 2 * M, lay).unwrap();
        rested
            .release(tree, 100_000, ground, None, "souls:test")
            .unwrap();
        let h = rested.hoist.expect("its way back");
        assert_eq!((h.to, h.rest), (slot, lay), "back where it lay");
        let mut seated = carry();
        seated.back = false;
        seated.take_up(0, slot, hands, 2 * M, lay).unwrap();
        seated
            .release(tree, 100_000, ground, None, "souls:test")
            .unwrap();
        let h = seated.hoist.expect("a set-down's track");
        assert_eq!(h.phase, Phase::Release("souls:test"));
        assert_eq!(h.from, slot, "from where the node is");
        assert_eq!((h.to.0.x, h.to.0.z), (slot.0.x, slot.0.z), "straight down");
        assert_eq!(
            (h.rest.0, h.rest.1.y),
            (ground, frame().rest),
            "to rest on the ground"
        );
        assert_eq!(h.to.0.y, frame().rest);
    }

    /// #5067 (review of #5268): a frame taken standing out of a stand whose take breaks off on its track comes down to
    /// rest on its carriers' floor, measured from the carry's own height (0.15 m), not 0.9 m under it.
    #[test]
    fn a_standing_take_broken_off_comes_down_onto_the_floor_not_under_it() {
        use replica::pose::{Quat, Vec3};
        use replica::world_model::Audience;

        use super::super::{Carry, STAND_LIFT};
        let w = testworld::generate(1, 40).unwrap();
        let im = import_eden::load(&w.text).unwrap();
        let (tree, ground) = (&im.tree, im.nodes["ground"]);
        let load = replica::ids::Id::new(im.nodes["world"].scope(), 999_998).unwrap();
        let mut carry = Carry::new(
            im.nodes["world"],
            load,
            ground,
            Audience::Everyone,
            super::header(im.nodes["world"]),
            im.rules.clone(),
        );
        carry.load = upright().held_at(Vec3::ZERO, Quat::IDENTITY).unwrap();
        carry.back = false;
        // #5067 review of #5268: taken out of a stand 0.1 m up, on its way to its carriers' hands 0.15 m up, broken off.
        let q = Quat::IDENTITY;
        let slot = (Vec3::new(-60 * M, 100_000, 60 * M), q);
        let hands = (Vec3::new(-60 * M, STAND_LIFT, 60 * M), q);
        carry
            .take_up(0, slot, hands, 2 * M, (ground, slot.0, q))
            .unwrap();
        carry
            .release(tree, 100_000, ground, None, "souls:test")
            .unwrap();
        let h = carry.hoist.expect("a set-down's track");
        assert_eq!(h.to.0.y, 0, "its foot onto the floor: {:?}", h.to);
        assert_eq!(h.rest.1.y, 0, "at rest on the floor: {:?}", h.rest);
    }

    /// #5067: a frame held standing has its own carry height. Its node (its foot) is 0.15 m above its carriers' feet,
    /// not at the 1.05 m a load is carried by its middle; it spans 0.15 m to 2.59 m; and a carry broken off lowers the
    /// node those 0.15 m to the floor, where the frame is then put. Before, the set-down measured from its middle: the
    /// node rose half the frame's height and the frame jumped down at the track's end.
    #[test]
    fn a_frame_held_standing_is_lifted_15_cm_and_goes_straight_down_to_its_feet() {
        use replica::pose::{Quat, Vec3};
        use replica::world_model::Audience;

        use super::super::{Carry, HEIGHT, STAND_LIFT};
        let standing = upright().held_at(Vec3::ZERO, Quat::IDENTITY).unwrap();
        assert_eq!(standing.carried, STAND_LIFT);
        assert_eq!(
            standing.as_held().unwrap().1,
            [STAND_LIFT, STAND_LIFT + 2_438_000]
        );
        let (front, back) = (Vec3::new(960_000, 0, 0), Vec3::new(-960_000, 0, 0));
        let node = Carry::pose_at(front, back, standing.carried).unwrap();
        assert_eq!(node.0, Vec3::new(0, STAND_LIFT, 0));
        assert_eq!(Carry::pose(front, back).unwrap().0.y, HEIGHT);
        let w = testworld::generate(1, 40).unwrap();
        let im = import_eden::load(&w.text).unwrap();
        let (tree, ground) = (&im.tree, im.nodes["ground"]);
        let load = replica::ids::Id::new(im.nodes["world"].scope(), 999_999).unwrap();
        let mut carry = Carry::new(
            im.nodes["world"],
            load,
            ground,
            Audience::Everyone,
            super::header(im.nodes["world"]),
            im.rules.clone(),
        );
        carry.load = standing;
        // 60 m off the world's things, on open ground.
        let at = Vec3::new(-60 * M, STAND_LIFT, 60 * M);
        carry.track.push((0, at, Quat::IDENTITY));
        let under = Vec3::new(at.x, 0, at.z);
        assert_eq!(
            carry.rests_on(tree, ground, under, Quat::IDENTITY).unwrap(),
            0
        );
        carry
            .release(tree, 50_000, ground, None, "souls:test")
            .unwrap();
        let h = carry.hoist.expect("a set-down's track");
        assert_eq!(h.from.0.y, STAND_LIFT, "from where it is held");
        assert_eq!(h.to.0.y, 0, "its foot straight down to the floor");
        assert_eq!(
            h.rest.1,
            Vec3::new(at.x, 0, at.z),
            "put where the track ends"
        );
        // A beam taken where its origin is (its underside, 51 mm under its middle) comes down the same way.
        let beam = super::turning::beam();
        let taken = beam.held_at(Vec3::ZERO, beam.turn).unwrap();
        assert_eq!(taken.carried, HEIGHT);
        assert!((taken.above - 51_000).abs() <= 2, "{}", taken.above);
        carry.load = taken;
        carry.hoist = None;
        carry
            .track
            .push((60_000, Vec3::new(at.x, HEIGHT, at.z), Quat::IDENTITY));
        carry
            .release(tree, 100_000, ground, None, "souls:test")
            .unwrap();
        let end = carry.hoist.expect("a track").to.0.y;
        assert!(end.abs() <= 2, "its underside on the floor: {end}");
    }
}

/// 0.135 R2 (#2814): a long load turned through a door narrower than it is long, by the search over its poses; every
/// move checked by C7's own check; no way refused by name before the lift, and a search past its budget unproven.
mod turning {
    use replica::rules::json::parse;

    use super::super::turn::{BUDGET, Ends, STEP, search, turn_way};
    use super::super::{Fixed, Load, Quad, len, outline, step_way, sweep_load};

    const M: i64 = 1_000_000;

    pub(super) fn beam() -> Load {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/construction");
        let e = std::fs::read_to_string(root.join("rack_beam.json")).expect("the entry");
        Load::of(&parse(&e).expect("json")).expect("the beam")
    }

    /// A box from (x0, z0) to (x1, z1), µm.
    fn wall(x0: i64, z0: i64, x1: i64, z1: i64) -> Quad {
        [[x0, z0], [x1, z0], [x1, z1], [x0, z1]]
    }

    /// A room 8 m wide and 6 m deep north of a wall along x at z 0 (0.2 m thick), its one doorway `door` wide in the
    /// middle of that wall; the wall runs on 8 m either way, and south of it is open.
    pub(super) fn room(door: i64) -> Fixed {
        let (d, t) = (door / 2, 200_000);
        Fixed::new(vec![
            wall(-8 * M, 0, -d, t),
            wall(d, 0, 8 * M, t),
            wall(-4 * M - t, t, -4 * M, 6 * M + t),
            wall(4 * M, t, 4 * M + t, 6 * M + t),
            wall(-4 * M, 6 * M, 4 * M, 6 * M + t),
        ])
    }

    /// Every move of `way` checked as a carry's step is ([`step_way`], as `Carry::step` calls it, the load as it is
    /// held, not grown), and each carrier's body (0.28 m about it) clear at each pose: the number of poses.
    fn walked(fixed: &Fixed, load: &Load, way: &[Ends]) -> usize {
        let body = Load {
            half_length: 280_000,
            half_width: 280_000,
            ..*load
        };
        let mut but = Vec::new();
        for w in way.windows(2) {
            step_way(fixed, load, w[0], w[1], &mut but)
                .unwrap_or_else(|r| panic!("a move through fixed geometry: {r:?}"));
            let (f, b) = w[1];
            for p in [f, b] {
                let q = outline(
                    [p[0] + f[0] - b[0], p[1] + f[1] - b[1]],
                    [p[0] - f[0] + b[0], p[1] - f[1] + b[1]],
                    &body,
                );
                assert!(fixed.hit(&q).is_none(), "a carrier in a wall at {p:?}");
            }
        }
        way.len()
    }

    /// The heading from the back to the front, in whole degrees from +x toward +z.
    fn heading(e: Ends) -> i64 {
        let d = [e.0[0] - e.1[0], e.0[1] - e.1[1]];
        ((d[1] as f64).atan2(d[0] as f64).to_degrees()).round() as i64
    }

    /// The beam (2.74 m) lying along the wall 1 m south of it, its carriers at its ends: the straight way to a point
    /// 5 m into the room clips the wall, so the lift's check finds a way that turns it a quarter and carries it
    /// through the 1.2 m doorway; the front ends within a step of that point, the back inside the room too.
    #[test]
    fn r2_the_beam_turns_through_a_door_narrower_than_it_is_long() {
        let (load, fixed) = (beam(), room(1_200_000));
        assert!(
            2 * load.half_length > 2 * 1_200_000,
            "the door less than half its length"
        );
        let [b, f] = load.places();
        let (front, back, to) = ([f, -M], [b, -M], [0, 5 * M]);
        assert!(sweep_load(&[back, front, to], &fixed, &load, f - b).is_err());
        load.check(2, front, back, [0, -M], None, Some((to, &fixed)))
            .expect("a way that turns it");
        let way = turn_way(&load, &fixed, front, back, to, BUDGET).expect("a way");
        let poses = walked(&fixed, &load, &way);
        let end = *way.last().unwrap();
        assert!(len([end.0[0] - to[0], end.0[1] - to[1]]) <= STEP, "{end:?}");
        assert!(end.1[1] > 200_000, "the back inside the room too: {end:?}");
        assert_eq!(heading(way[0]), 0);
        assert!(
            (heading(end) - 90).abs() <= 15,
            "turned a quarter: {}",
            heading(end)
        );
        println!(
            "R2: the beam turned through the 1.2 m door in {poses} poses, from 0 to {} degrees",
            heading(end)
        );
    }

    /// #2814 A2: twenty starts along the wall (moved along it and away from it, either end first), each carried into
    /// the room through the doorway; no move of any of them meets fixed geometry. E202 (#5424): the beam's end carriers
    /// stand 0.34 m off its ends, 3.42 m apart, and from start 15 the search finds no way within its budget: that lift
    /// is refused `carry-unproven` before anything moves, and the other nineteen are carried in.
    #[test]
    fn r2_twenty_runs_never_meet_fixed_geometry() {
        let (load, fixed) = (beam(), room(1_200_000));
        let [b, f] = load.places();
        let (mut poses, mut tried) = (0, 0);
        for k in 0..20i64 {
            let (x, z) = ((k % 5 - 2) * 400_000, -M - (k / 5) * 150_000);
            let (front, back) = if k % 2 == 0 {
                ([x + f, z], [x + b, z])
            } else {
                ([x + b, z], [x + f, z])
            };
            let to = [(k % 3 - 1) * 500_000, 5 * M];
            let (way, n) = search(&load, &fixed, front, back, to, BUDGET);
            if k == 15 {
                let r = way.expect_err("run 15: no way within the budget");
                assert_eq!(r.name, "carry-unproven", "run 15: {r:?}");
                continue;
            }
            let way = way.unwrap_or_else(|r| panic!("run {k}: {r:?}"));
            tried = tried.max(n);
            poses += walked(&fixed, &load, &way);
            assert!(way.last().unwrap().1[1] > 200_000, "run {k}: inside");
        }
        println!(
            "R2: 19 runs carried in, {poses} poses, none meeting fixed geometry; at most {tried} tried"
        );
    }

    /// An L of corridors `width` wide: east along z 0 to a corner at the origin, then north.
    fn corner(width: i64) -> Fixed {
        let (h, t) = (width / 2, 200_000);
        Fixed::new(vec![
            wall(-20 * M, -h - t, h + t, -h),
            wall(h, -h - t, h + t, 20 * M),
            wall(-20 * M, h, -h, 20 * M),
        ])
    }

    /// #2814 A3, and the corner #2814 A1 asks: B9's 2 m board, carried in line, cannot round a corner between 0.9 m
    /// corridors, and is refused `carry-load-blocked` before the lift. Between 1.2 m corridors it is refused too: in
    /// line, the board, both reaches and both bodies are 3.26 m (the limit there is 2.27 m). That corner needs carriers
    /// that swing about their grips.
    #[test]
    fn r2_a_corner_too_tight_is_refused_before_the_lift() {
        let board = Load::board();
        let [b, f] = board.places();
        for width in [900_000, 1_200_000] {
            let fixed = corner(width);
            let (front, back) = ([-3 * M + f, 0], [-3 * M + b, 0]);
            let r = board.check(
                2,
                front,
                back,
                [-3 * M, 0],
                None,
                Some(([0, 5 * M], &fixed)),
            );
            assert_eq!(r.map_err(|e| e.name), Err("carry-load-blocked"), "{width}");
        }
        // The corridor itself is no bar: carried on east along it.
        let fixed = corner(900_000);
        let (front, back) = ([-6 * M + f, 0], [-6 * M + b, 0]);
        turn_way(&board, &fixed, front, back, [-M, 0], BUDGET).expect("along the corridor");
    }

    /// The search runs on the world's clock thread, inside the lift's check (review of #4564): a destination no way
    /// reaches (a sealed 4 m box 10 m and 40 m away, across a ground of 0.2 m posts every 1.5 m or 0.9 m) is refused
    /// once [`BUDGET`] poses are tried, `carry-unproven` or `carry-load-blocked`, never more. Measured in release at
    /// about 20 µs a pose, so a few milliseconds of a 50 ms tick; what is asserted is the count of poses, and the
    /// time is printed, since a loaded machine's wall clock is no bound.
    #[test]
    // The wall clock, to measure the search: the engine never reads it.
    #[allow(clippy::disallowed_methods)]
    fn r2_a_sealed_destination_never_holds_the_clock() {
        let load = beam();
        let [b, f] = load.places();
        let mut worst = std::time::Duration::ZERO;
        for (pitch, far) in [
            (1_500_000i64, 10 * M),
            (1_500_000, 40 * M),
            (900_000, 40 * M),
        ] {
            let mut boxes = Vec::new();
            for i in -12..(far / pitch + 12) {
                for j in -15..15i64 {
                    let (x, z) = (i * pitch + pitch / 2, j * pitch + pitch / 2);
                    if (x.abs() > 3 * M || z.abs() > M) && (x - far).abs() > 3 * M {
                        boxes.push(wall(x - 100_000, z - 100_000, x + 100_000, z + 100_000));
                    }
                }
            }
            boxes.extend([
                wall(far - 2 * M, -2 * M, far + 2 * M, -2 * M + 200_000),
                wall(far - 2 * M, 2 * M - 200_000, far + 2 * M, 2 * M),
                wall(far - 2 * M, -2 * M, far - 2 * M + 200_000, 2 * M),
                wall(far + 2 * M - 200_000, -2 * M, far + 2 * M, 2 * M),
            ]);
            let fixed = Fixed::new(boxes);
            let t = std::time::Instant::now();
            let (r, n) = search(&load, &fixed, [f, 0], [b, 0], [far, 0], BUDGET);
            let took = t.elapsed();
            worst = worst.max(took);
            println!(
                "R2: sealed {} m away, posts every {} mm: {:?} after {n} poses in {took:?}",
                far / M,
                pitch / 1000,
                r.as_ref().map_err(|e| e.name)
            );
            assert!(r.is_err() && n <= BUDGET + 1, "{n} poses");
        }
        // The bound is the poses tried, which the machine's load never changes; its time is printed, never asserted.
        println!("R2: the longest search took {worst:?}");
    }

    /// #2814 A4: the same door with a search allowed only twenty poses is refused `carry-unproven`.
    #[test]
    fn r2_a_search_past_its_budget_is_unproven() {
        let (load, fixed) = (beam(), room(1_200_000));
        let [b, f] = load.places();
        let r = turn_way(&load, &fixed, [f, -M], [b, -M], [0, 5 * M], 20);
        assert_eq!(r.map_err(|e| e.name), Err("carry-unproven"));
    }

    /// The search runs off the clock (the follow-up to #4564's review): searched on eight threads at once, the door's
    /// way is the way searched here, pose for pose; on a thread marked as the world's clock it is a route search run
    /// there, which panics in a debug build and is counted in a release build (`crate::commit::off_clock`).
    #[test]
    fn r2_the_search_gives_the_same_way_on_any_thread_and_never_on_the_clock() {
        let (load, fixed) = (beam(), std::sync::Arc::new(room(1_200_000)));
        let [b, f] = load.places();
        let (front, back, to) = ([f, -M], [b, -M], [0, 5 * M]);
        let here = turn_way(&load, &fixed, front, back, to, BUDGET).expect("a way");
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let fixed = std::sync::Arc::clone(&fixed);
                std::thread::spawn(move || turn_way(&load, &fixed, front, back, to, BUDGET))
            })
            .collect();
        for t in threads {
            assert_eq!(t.join().unwrap().expect("a way"), here, "the same way");
        }
        let on_clock = std::thread::spawn(move || {
            crate::commit::mark_clock_thread();
            let before = crate::commit::checks_on_clock();
            let _ = turn_way(&load, &fixed, front, back, to, BUDGET);
            crate::commit::checks_on_clock() - before
        })
        .join();
        if cfg!(debug_assertions) {
            assert!(on_clock.is_err(), "panics on the clock in a debug build");
        } else {
            assert!(on_clock.is_ok_and(|n| n >= 1), "counted in a release build");
        }
    }
}

/// #5521: what every load there was before a load's grips could be held level does, kept byte for byte.
mod unchanged {
    use std::fmt::Write as _;

    use replica::pose::{Quat, Vec3};
    use replica::rules::json::{Value as Json, parse};
    use replica::world_model::Audience;

    use super::super::turn::{BUDGET, MARGIN, search};
    use super::super::{Carry, Fixed, Load, between, grips, outline_at};

    const M: i64 = 1_000_000;

    /// Every load in `content/kinds`, by its file's name, in order; the stair flight as it was before #5521.
    /// `fixtures/stair_flight_r1.json` is `content/kinds/construction/stair_flight.json` copied byte for byte from main
    /// at b7966e16e (SHA-1 540fa42d833682336cd86c7ecdf4a24d69bdb88c). It is kept because the flight's entry is to get a
    /// new revision (#5601): these checks go on proving what the old one does, and no world reads it from here.
    pub(super) fn loads() -> Vec<(String, Json)> {
        fn files(d: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            for f in std::fs::read_dir(d).expect("the library") {
                let p = f.expect("a file").path();
                if p.is_dir() {
                    files(&p, out);
                } else if p.extension().is_some_and(|x| x == "json") {
                    out.push(p);
                }
            }
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut all = Vec::new();
        files(&root.join("../../../content/kinds"), &mut all);
        all.retain(|p| !p.ends_with("construction/stair_flight.json"));
        all.push(root.join("src/activity/carry/fixtures/stair_flight_r1.json"));
        let mut out: Vec<(String, Json)> = all
            .into_iter()
            .filter_map(|p| {
                let e = parse(&std::fs::read_to_string(&p).ok()?).ok()?;
                Load::of(&e).ok()?;
                let name = p.file_stem()?.to_str()?.to_owned();
                Some((name, e))
            })
            .collect();
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }

    /// Everything a load's carry, set-down, take, release and holds are worked out from, one line each, and the
    /// samples of its lift's, its take's and its set-downs' tracks.
    fn facts(
        im: &import_eden::Import,
        load: &Load,
        held: (Vec3, Quat),
        g: &[grips::Grip],
    ) -> String {
        let mut o = String::new();
        let (tree, ground) = (&im.tree, im.nodes["ground"]);
        let yaw = |m: i64| Quat::from_yaw_mdeg(m).unwrap();
        let _ = writeln!(
            o,
            "{} {} {:?} {:?} {} {:?} {:?} {} {:?} {:?} {} {} {:?}",
            load.half_length,
            load.half_width,
            load.grips,
            load.inner,
            load.crew,
            load.turn,
            load.middle,
            load.rest,
            load.long,
            load.half,
            load.carried,
            load.above,
            load.grip_mid
        );
        let _ = writeln!(
            o,
            "{:?} {:?} {:?} {:?} {:?} {:?} {:?} {:?}",
            load.held(),
            load.held_half(),
            load.as_held()
                .map(|h| (h.0.half_length, h.0.half_width, h.1)),
            load.reach(),
            load.places(),
            load.side_places(),
            load.inner_own(),
            load.grips.map(|a| load.hold_along(a)),
        );
        for turn in [Quat::IDENTITY, yaw(30_000), yaw(-90_000), load.turn] {
            let lay = (Vec3::new(3 * M, 7_000, -2 * M), turn);
            let _ = writeln!(
                o,
                "{:?} {:?} {:?}",
                load.resting(lay.0, turn),
                load.lying(lay),
                load.lies_along(turn)
            );
        }
        let id = |n: u64| replica::ids::Id::new(im.nodes["world"].scope(), 900_000 + n).unwrap();
        let sides = [
            (id(3), [200_000, load.half_width + 450_000]),
            (id(4), [-300_000, -load.half_width - 450_000]),
        ];
        let _ = writeln!(
            o,
            "{:?}",
            grips::assign(g, load, held, id(1), id(2), &sides)
        );
        let new = || {
            let mut c = Carry::new(
                im.nodes["world"],
                id(9),
                ground,
                Audience::Everyone,
                super::header(im.nodes["world"]),
                im.rules.clone(),
            );
            c.load = *load;
            c
        };
        // 60 m off the world's things: lifted and taken from where it lies, turned 20 degrees, to carriers' hands.
        let hands = (Vec3::new(-60 * M, load.carried, 60 * M), yaw(20_000));
        let lay = (Vec3::new(-60 * M + 200_000, 0, 60 * M), yaw(35_000));
        let track = |o: &mut String, c: &Carry| {
            let h = c.hoist.expect("a track");
            let _ = writeln!(
                o,
                "{:?} {} {} {:?} {:?} {:?} {}",
                h.phase, h.t0, h.t1, h.from, h.to, h.rest, h.floor
            );
            let mut at = h.t0;
            while at <= h.t1 {
                let p = between(h.from, h.to, (h.t0, h.t1), at).unwrap();
                let f = c.floored(h.floor, p).unwrap();
                let _ = writeln!(o, "{f:?} {:?} {:?}", c.low(f), outline_at(load, f, 0));
                at += super::super::HOIST_TICK;
            }
        };
        for back in [true, false] {
            let mut c = new();
            c.back = back;
            let from = load.lying(lay).unwrap();
            c.take_up(0, from, hands, 2 * M, (ground, lay.0, lay.1))
                .unwrap();
            track(&mut o, &c);
            c.hoist.as_mut().unwrap().at = between(from, hands, (0, 600_000), 250_000).unwrap();
            c.release(tree, 250_000, ground, None, "souls:test")
                .unwrap();
            track(&mut o, &c);
        }
        // Carried, then broken off; and found riding after a restart, its carriers' floor known or not.
        let mut c = new();
        c.track.push((0, hands.0, hands.1));
        c.release(tree, 50_000, ground, None, "souls:test").unwrap();
        track(&mut o, &c);
        for floor in [None, Some(0)] {
            let mut c = new();
            let here = Some((hands, floor));
            c.release(tree, 50_000, ground, here, "souls:test").unwrap();
            track(&mut o, &c);
        }
        o
    }

    /// The turn search's margin as it is: `load` fits where it is lifted with a box 102 mm off it beside, over or under
    /// its middle, between its carriers, and not with that box 98 mm off.
    pub(super) fn margin(load: &Load) -> Result<(), String> {
        let (plan, [low, top]) = load.as_held().unwrap();
        let [b, f] = load.places();
        let box_at = |z0: i64, z1: i64| {
            let x = 100_000;
            [[-x, z0], [x, z0], [x, z1], [-x, z1]]
        };
        // Its middle between its carriers, as the carry has it.
        let c = (f + b) / 2;
        let (front, back) = ([f - c, 0], [b - c, 0]);
        let (side, all) = (plan.half_width, [i64::MIN, i64::MAX]);
        for (what, at) in [("beside", 0), ("over", 1), ("under", 2)] {
            for (gap, fits) in [(MARGIN - 2_000, false), (MARGIN + 2_000, true)] {
                let (quad, heights) = match at {
                    0 => (box_at(side + gap, side + gap + M), all),
                    1 => (box_at(-side, side), [top + gap, i64::MAX]),
                    _ => (box_at(-side, side), [i64::MIN, low - gap]),
                };
                let fixed = Fixed::with_heights(vec![quad], vec![heights]);
                let r = search(load, &fixed, front, back, front, BUDGET).0;
                if r.is_ok() != fits {
                    return Err(format!("a box {gap} µm {what} it: {r:?}"));
                }
            }
        }
        Ok(())
    }

    /// Every load there was: its turn search gives the same way, the same refusal and the same count of poses tried, to
    /// the byte (`fixtures/turn_search.txt`, written on main's code), and keeps its margin to 2 mm.
    #[test]
    fn every_load_there_was_gets_the_same_answers_from_the_turn_search() {
        let mut out = String::new();
        let mut off = Vec::new();
        for (name, e) in &loads() {
            let load = Load::of(e).unwrap();
            for (how, l) in [
                ("as-its-entry", load),
                ("turned-round", load.reversed().unwrap()),
            ] {
                if let Err(why) = margin(&l) {
                    off.push(format!("{name} {how}: {why}"));
                }
                let [b, f] = l.places();
                for door in [900_000, 1_200_000, 2_000_000] {
                    let fixed = super::turning::room(door);
                    let (front, back) = ([f, -1_200_000], [b, -1_200_000]);
                    let (way, tried) = search(&l, &fixed, front, back, [0, 4 * M], BUDGET);
                    let said = match &way {
                        Ok(w) => format!("way-of-{}", w.len()),
                        Err(r) => r.name.to_owned(),
                    };
                    let text = format!("{way:?}");
                    let hash = replica::encode::to_hex(&replica::ids::sha256(text.as_bytes()));
                    let mm = door / 1000;
                    let _ = writeln!(out, "{name} {how} door-{mm} {said} {tried} {}", &hash[..32]);
                }
            }
        }
        assert!(off.is_empty(), "its margin: {off:#?}");
        let was = include_str!("fixtures/turn_search.txt");
        assert!(out == was, "a search changed; now:\n{out}");
    }

    /// The 16 loads there were, each held as its entry has it, the other way round, and taken as it lay (level, and
    /// laid along its carriers), the same to the byte: `fixtures/loads_held.txt`, written by this test's code on main
    /// before #5521 changed anything. A line is a load, how it is held, its node's height and the hash of its facts.
    #[test]
    fn every_load_there_was_is_held_carried_and_set_down_as_before() {
        let w = testworld::generate(1, 0).unwrap();
        let im = import_eden::load(&w.text).unwrap();
        let mut out = String::new();
        let all = loads();
        assert_eq!(all.len(), 16, "the library's loads");
        for (name, e) in &all {
            let load = Load::of(e).unwrap();
            let g = grips::grips_of(e).unwrap();
            let quarter = Quat::from_yaw_mdeg(-90_000).unwrap();
            let round = load.reversed().unwrap();
            let held = |l: Load| (l, l.held().unwrap());
            let taken = |turn: Quat| {
                let m = turn.rotate(load.middle).unwrap();
                let at = match load.lies_along(turn).unwrap() {
                    Some(_) => Vec3::new(-m.x, 0, -m.z),
                    None => Vec3::ZERO,
                };
                (load.held_at(at, turn).unwrap(), (at, turn))
            };
            for (how, (l, h)) in [
                ("as-its-entry", held(load)),
                ("turned-round", held(round)),
                ("taken-as-it-stands", taken(Quat::IDENTITY)),
                ("taken-across", taken(quarter)),
                ("taken-lying", taken(load.turn)),
            ] {
                let f = facts(&im, &l, h, &g);
                if let Some(r) = f.lines().find(|l| l.starts_with("Err(")) {
                    println!("RECORDED-REFUSAL {name} {how}: {r}");
                }
                let hash = replica::encode::to_hex(&replica::ids::sha256(f.as_bytes()));
                let _ = writeln!(out, "{name} {how} {} {}", l.carried, &hash[..32]);
            }
        }
        let was = include_str!("fixtures/loads_held.txt");
        assert!(out == was, "a load changed; now:\n{out}");
    }
}

/// #5521: a load whose end grips do not lie along one of its sides is held with the line through them level, at
/// carrying height. Any load: a stair flight, a ramp, a leaning ladder and a skewed brace, each by its grips alone.
mod level {
    use replica::pose::{Quat, Vec3};
    use replica::rules::json::{Value as Json, parse};

    use super::super::{
        Carry, GRIP_REACH, GRIPS_MOST, HEIGHT, HOIST_TICK, LEVEL_OFF, LOW_CLEAR, Level, Load,
        TOP_CLEAR, between, grips, hoist_time, outline, overlap, yaw_toward,
    };
    use crate::ground::HUMAN_RADIUS;

    const M: i64 = 1_000_000;
    const BODY: i64 = HUMAN_RADIUS * 1000;

    /// The flight's grips and its size as held, mm: the one place the tests take them from, as the design's ruling on
    /// #5521 has them (section 4). Test data: its entry does not have them (#5601).
    const FLIGHT_GRIPS: [[i64; 3]; 4] = [[-1250, 0, 0], [0, 990, 0], [0, 990, 0], [1265, 1992, 0]];
    const FLIGHT_HELD: [i64; 4] = [3212, 98, 142, 900];
    const FLIGHT_BOUNDS: [i64; 3] = [2500, 1980, 900];

    fn entry(bounds: [i64; 3], at: &[[i64; 3]], held: [i64; 4]) -> Json {
        let points: Vec<String> = at
            .iter()
            .enumerate()
            .map(|(k, p)| format!(r#""grip_{k}": {{"role": "grip", "at_mm": {p:?}}}"#))
            .collect();
        parse(&format!(
            r#"{{"points": {{{}}}, "geometry": {{"bounds_mm": {bounds:?}, "held_mm": {held:?}}}}}"#,
            points.join(", ")
        ))
        .expect("json")
    }

    /// Each load, its name and its entry: four slopes that share no kind, side or length.
    fn cases() -> Vec<(&'static str, Json)> {
        vec![
            ("flight", entry(FLIGHT_BOUNDS, &FLIGHT_GRIPS, FLIGHT_HELD)),
            // Its slope along its z, its low end at its +z.
            (
                "ramp",
                entry(
                    [1000, 600, 2000],
                    &[[0, 0, 1000], [0, 600, -1000]],
                    [2100, 60, 90, 1000],
                ),
            ),
            // Steep, its height its longest side, and too low to block a walker where it lies.
            (
                "ladder",
                entry(
                    [1000, 2800, 400],
                    &[[-500, 0, 0], [0, 1400, 0], [500, 2800, 0]],
                    [2980, 40, 40, 400],
                ),
            ),
            // Along none of its own planes.
            (
                "brace",
                entry(
                    [1800, 700, 800],
                    &[[-900, 0, -400], [900, 700, 400]],
                    [2100, 50, 50, 120],
                ),
            ),
        ]
    }

    /// Runs `check` on every load and prints each one's result, then fails naming each that failed: one load's
    /// failure never hides another's.
    fn each(check: impl Fn(&Json, &Load) -> Result<(), String>) {
        let mut failed = Vec::new();
        for (name, e) in cases() {
            let r = load_of(&e).and_then(|l| check(&e, &l));
            println!(
                "RESULT {name}: {}",
                r.as_ref().map_or_else(|w| w.as_str(), |()| "ok")
            );
            if let Err(why) = r {
                failed.push(format!("{name}: {why}"));
            }
        }
        assert!(failed.is_empty(), "{failed:#?}");
    }

    fn must(ok: bool, why: impl FnOnce() -> String) -> Result<(), String> {
        if ok { Ok(()) } else { Err(why()) }
    }

    /// Every way an entry is not held level: what it states as held missing, broken or too small, grips too far apart,
    /// out of order, along a side or at one point, and no load at all. None may be held level.
    fn not_level() -> Vec<(&'static str, Json)> {
        let sloped = [[-1000, 0, 0], [1000, 800, 0]];
        let bounds = [2400, 900, 400];
        let ok = "[2400, 50, 50, 400]";
        let with = |bounds: [i64; 3], at: &[[i64; 3]], held: &str| {
            let e = entry(bounds, at, [0; 4]).to_json();
            assert_eq!(e.matches("[0,0,0,0]").count(), 1, "{e}");
            parse(&e.replace("[0,0,0,0]", held)).expect("json")
        };
        let without = parse(
            &with(bounds, &sloped, "0")
                .to_json()
                .replace("\"held_mm\"", "\"other_mm\""),
        );
        let km = 1_000_001;
        vec![
            ("held-missing", without.expect("json")),
            ("held-null", with(bounds, &sloped, "null")),
            ("held-not-a-list", with(bounds, &sloped, "2400")),
            ("held-empty", with(bounds, &sloped, "[]")),
            ("held-three", with(bounds, &sloped, "[2400,50,50]")),
            ("held-five", with(bounds, &sloped, "[2400,50,50,400,1]")),
            (
                "held-five-one-bad",
                with(bounds, &sloped, "[2400,-1,50,50,400]"),
            ),
            ("held-below-none", with(bounds, &sloped, "[2400,50,-1,400]")),
            ("held-a-word", with(bounds, &sloped, "[2400,50,\"50\",400]")),
            (
                "held-too-large",
                with(bounds, &sloped, "[2000001,50,50,400]"),
            ),
            (
                "held-past-an-i64",
                with(bounds, &sloped, "[99999999999999999999,50,50,400]"),
            ),
            ("held-too-short", with(bounds, &sloped, "[2000,50,50,400]")),
            (
                "grips-too-far-along",
                with(
                    [2 * km, 900, 400],
                    &[[0, 0, 0], [km, 1, 0]],
                    "[2000000,0,0,0]",
                ),
            ),
            (
                "grips-too-far-up",
                with(
                    [900, 2 * km, 400],
                    &[[0, 0, 0], [1, km, 0]],
                    "[2000000,0,0,0]",
                ),
            ),
            (
                "grips-out-of-order",
                with(
                    [2400, 2100, 400],
                    &[[-1000, 0, 0], [990, 2050, 0], [1000, 1800, 0]],
                    "[3600,50,50,400]",
                ),
            ),
            (
                "grips-along-a-side",
                with(bounds, &[[-1000, 50, 0], [1000, 50, 0]], ok),
            ),
            (
                "grips-along-a-side-held-broken",
                with(bounds, &[[-1000, 50, 0], [1000, 50, 0]], "[1]"),
            ),
            (
                "one-end-grip-twice",
                with(bounds, &[[-1000, 0, 0], [-1000, 0, 0]], ok),
            ),
            (
                "grips-apart-only-across",
                with(bounds, &[[0, 0, 0], [0, 800, 0]], ok),
            ),
            ("one-grip", with(bounds, &[[-1000, 0, 0]], ok)),
        ]
    }

    /// The load of an entry as it is to be carried.
    fn load_of(e: &Json) -> Result<Load, String> {
        Load::level_of(e)?.ok_or_else(|| "its grips lie along one of its sides".to_owned())
    }

    fn id(n: u64) -> replica::ids::Id {
        replica::ids::Id::new(replica::ids::Scope([7; 16]), n).expect("an id")
    }

    /// Each end carrier's and each side carrier's two hands above its feet, the load carried at its own height.
    fn hands(e: &Json, load: &Load) -> Vec<i64> {
        let g = grips::grips_of(e).expect("its grips");
        let held = load.held().expect("held");
        let sides: Vec<_> = load
            .side_places()
            .into_iter()
            .enumerate()
            .map(|(k, p)| (id(3 + k as u64), p))
            .collect();
        let h = grips::assign(&g, load, held, id(1), id(2), &sides).expect("holds");
        assert_eq!(h.len(), g.len(), "a carrier at each grip");
        h.iter()
            .flat_map(|h| h.hands)
            .map(|p| load.carried + held.0.y + held.1.rotate(p).expect("turned").y)
            .collect()
    }

    /// Both hands of every carrier are within 50 mm of 1.05 m, either way round it is lifted.
    #[test]
    fn level_every_hand_is_at_carrying_height() {
        each(|e, load| {
            for l in [*load, load.reversed().unwrap()] {
                let up = hands(e, &l);
                must(up.iter().all(|y| (y - HEIGHT).abs() <= 50_000), || {
                    format!("hands {up:?} µm up")
                })?;
            }
            Ok(())
        });
    }

    /// The first tick, if any, at which a body is under `load`: walked 10 m east and then round a quarter turn, a
    /// sample a tick, the load drawn between its front and its back as the carry has it, and each carrier at its place
    /// as a square of its body's width turned with the crew. Its place there, `[along, across]`.
    fn under(load: &Load) -> Option<(i64, [i64; 2])> {
        let (plan, _) = load.as_held().expect("held");
        let [b, f] = load.places();
        let mut bodies = vec![[f, 0], [b, 0]];
        bodies.extend(load.side_places());
        for tick in 0..=400i64 {
            let (x, turn) = (tick.min(200) * 50_000, (tick - 200).max(0) * 450);
            let q = Quat::from_yaw_mdeg(turn).unwrap();
            let at = |[a, c]: [i64; 2]| {
                let v = q.rotate(Vec3::new(a, 0, c)).unwrap();
                [x + v.x, v.z]
            };
            let drawn = outline(at([f, 0]), at([b, 0]), &plan);
            for p in &bodies {
                let body = [[1, 1], [1, -1], [-1, -1], [-1, 1]]
                    .map(|[u, v]| at([p[0] + u * BODY, p[1] + v * BODY]));
                if overlap(&drawn, &body) {
                    return Some((tick, *p));
                }
            }
        }
        None
    }

    /// Its lowest side is at least 50 mm up and its top at most 2.1 m, and no carrier, at an end or at a side, is
    /// under any of it on any tick of a 10 m walk and a quarter turn.
    #[test]
    fn level_it_is_clear_of_the_ground_the_lintel_and_its_carriers_all_the_way() {
        each(|_, load| {
            let (_, [low, top]) = load.as_held().unwrap();
            must(low >= LOW_CLEAR, || format!("its lowest side {low}"))?;
            must(top <= TOP_CLEAR, || format!("its top {top}"))?;
            let met = under(load);
            must(met.is_none(), || format!("a carrier under it: {met:?}"))
        });
    }

    /// FAULT, not approval (#5521): the flight a world carries today is gripped at its foot, and its front carrier
    /// walks under it. Once worlds carry it level this test must become the one that says the fault is gone.
    #[test]
    fn fault_5521_todays_flight_has_its_front_carrier_under_it() {
        let e = parse(include_str!("fixtures/stair_flight_r1.json")).expect("json");
        let load = Load::of(&e).expect("a load");
        assert_eq!(under(&load), Some((0, [1_350_000, 0])));
    }

    /// The line through its end grips runs along the carry, level, what lies across it level and its top side up.
    #[test]
    fn level_its_grip_line_lies_along_the_carry() {
        each(|e, load| {
            let g = grips::grips_of(e)?;
            let line = g[g.len() - 1].at.minus(g[0].at).unwrap();
            let held = load.turn.rotate(line).unwrap();
            must(
                held.x > 0 && held.y.abs() <= 50 && held.z.abs() <= 50,
                || format!("its grip line as held {held:?}"),
            )?;
            let across = load.turn.rotate(Vec3::new(-line.z, 0, line.x)).unwrap();
            must(across.y.abs() <= 50, || format!("across it {across:?}"))?;
            let up = load.turn.rotate(Vec3::new(0, M, 0)).unwrap();
            must(up.y > 0, || format!("its top side {up:?}"))
        });
    }

    /// Set down, its held box lies level on the floor, and it is lifted again from there with no turn.
    #[test]
    fn level_it_rests_on_its_lowest_side_and_is_lifted_from_there_unturned() {
        each(|e, load| {
            let yaw = Quat::from_yaw_mdeg(25_000).unwrap();
            let (at, turn) = load.resting(Vec3::new(3 * M, 0, -M), yaw).unwrap();
            let up: Vec<i64> = grips::grips_of(e)?
                .iter()
                .map(|g| at.y + turn.rotate(g.at).unwrap().y)
                .collect();
            let ends = (up[0] - up[up.len() - 1]).abs();
            must(ends <= 100, || format!("its grips at rest {up:?} µm up"))?;
            let (node, q) = load.lying((at, turn)).unwrap();
            let x = q.rotate(Vec3::new(M, 0, 0)).unwrap();
            must(x.y.abs() <= 50, || format!("lifted at a slope: {x:?}"))?;
            must((node.y - load.rest).abs() <= 2, || {
                format!("its middle {} µm up, {} at rest", node.y, load.rest)
            })?;
            let half = load.held_half().unwrap().y;
            must((half - load.rest).abs() <= 50, || {
                format!("half its height {half}, {} at rest", load.rest)
            })
        });
    }

    /// Each carrier at its place is within reach of its hold.
    #[test]
    fn level_every_place_is_within_reach_of_its_hold() {
        each(|_, load| {
            for (place, g) in load.places().iter().zip(load.grips) {
                let far = (place - load.hold_along(g)).abs();
                must(far <= GRIP_REACH, || format!("{far} µm from its hold"))?;
            }
            Ok(())
        });
    }

    /// Lifted from where it stands as its entry states: its held box never meets any carrier's round body at its
    /// place, on any of the track's ticks or between them. Every load, every carrier and every tick is reported; a
    /// load's hit, or a moment not proved clear, fails it.
    #[test]
    fn level_lifted_from_standing_it_never_meets_a_carrier() {
        each(|_, load| {
            let bad = lifted("held", load);
            must(bad.is_empty(), || bad.join("; "))
        });
    }

    /// The round body's radius and height, µm.
    const ROUND: f64 = BODY as f64;
    const TALL: f64 = crate::ground::BODY_HIGH as f64 * 1000.0;
    /// How many poses are checked in each of the track's ticks.
    const FINE: i64 = 64;

    /// The lift of `load` from standing on its entry's feet, checked against each carrier's round body at its place.
    /// Two tracks: the lift's own (its ticks and time, no corner below its floor: [`Carry::floored`]) and the plain
    /// blend in 24 steps, which a model outside the engine repeats. Prints each carrier's hits on the track's samples,
    /// the worst overlap anywhere and whether the rest is proved clear; gives every hit and every moment not proved.
    fn lifted(how: &str, load: &Load) -> Vec<String> {
        let w = testworld::generate(1, 0).unwrap();
        let im = import_eden::load(&w.text).unwrap();
        let mut carry = Carry::new(
            im.nodes["world"],
            id(9),
            im.nodes["ground"],
            replica::world_model::Audience::Everyone,
            super::header(im.nodes["world"]),
            im.rules.clone(),
        );
        carry.load = *load;
        let from = load.lying((Vec3::ZERO, Quat::IDENTITY)).unwrap();
        let x = from.1.rotate(Vec3::new(M, 0, 0)).unwrap();
        let heading = yaw_toward([x.x, x.z]).unwrap();
        let to = (Vec3::new(from.0.x, load.carried, from.0.z), heading);
        let floor = carry.low(from).unwrap().min(carry.low(to).unwrap());
        let ticks = hoist_time(to.0.y - from.0.y) / HOIST_TICK;
        let [b, f] = load.places();
        let mut bodies = vec![("front".to_owned(), [f, 0]), ("back".to_owned(), [b, 0])];
        for (k, p) in load.side_places().into_iter().enumerate() {
            bodies.push((format!("side-{}", k + 1), p));
        }
        let mut bad = Vec::new();
        for (track, n, floored) in [("lift", ticks, true), ("blend", 24, false)] {
            let pose = |k: i64| {
                let p = between(from, to, (0, n * FINE), k).unwrap();
                if floored {
                    carry.floored(floor, p).unwrap()
                } else {
                    p
                }
            };
            // How far any point of the box can move between two poses checked: its middle's way and its turn, about
            // its farthest corner; twice that when a corner kept off the floor can raise it as it turns. Any moment
            // between is nearer than that to the pose before it.
            let h = load.held_half().unwrap();
            let r = [h.x, h.y, h.z]
                .iter()
                .map(|v| (*v as f64).powi(2))
                .sum::<f64>()
                .sqrt();
            let part = |q: Quat| q.parts().map(|v| v as f64 / f64::from(1 << 30));
            for (who, place) in &bodies {
                let d = heading.rotate(Vec3::new(place[0], 0, place[1])).unwrap();
                let feet = [(from.0.x + d.x) as f64, (from.0.z + d.z) as f64];
                let (mut hits, mut worst, mut unproved) = (Vec::new(), (f64::INFINITY, 0), 0);
                for k in 0..=n * FINE {
                    let at = pose(k);
                    let clear = |more| gap(load, at, feet, more);
                    let gap = clear(0.0);
                    if gap < worst.0 {
                        worst = (gap, k);
                    }
                    if k % FINE == 0 && gap < 0.0 {
                        hits.push(format!("{}:{:.2}", k / FINE, -gap / 1000.0));
                    }
                    if k < n * FINE {
                        let (a, b) = (
                            between(from, to, (0, n * FINE), k).unwrap(),
                            between(from, to, (0, n * FINE), k + 1).unwrap(),
                        );
                        let way = (b.0.apart(a.0) as f64).sqrt();
                        let (qa, qb) = (part(a.1), part(b.1));
                        let chord = |s: f64| {
                            qa.iter()
                                .zip(qb)
                                .map(|(u, v)| (u - s * v).powi(2))
                                .sum::<f64>()
                                .sqrt()
                        };
                        let turn = 4.0 * (chord(1.0).min(chord(-1.0)) / 2.0).asin();
                        let more = (way + r * turn) * if floored { 2.0 } else { 1.0 } + 10.0;
                        if clear(more) < 0.0 {
                            unproved += 1;
                        }
                    }
                }
                println!(
                    "ROUND hold={how} turn={:?} track={track} ticks={n} carrier={who} place={place:?} \
                     hits(sample:mm)=[{}] nearest={:.2}mm at={:.3} unproved-between={unproved}",
                    load.turn.parts(),
                    hits.join(","),
                    worst.0 / 1000.0,
                    worst.1 as f64 / FINE as f64,
                );
                if worst.0 < 0.0 || unproved > 0 {
                    bad.push(format!(
                        "{track}, {who}: nearest {:.2} mm at {:.3}, on samples [{}], {unproved} not proved between",
                        worst.0 / 1000.0,
                        worst.1 as f64 / FINE as f64,
                        hits.join(","),
                    ));
                }
            }
        }
        bad
    }

    /// How far `load`'s box, its node at `node`, is from a round body standing at `feet`, µm: below 0 by how much they
    /// overlap. The body is its radius and height, each `more` larger. Exact for the two shapes: the box cut to the
    /// body's height, its outline on the plan, and the body's middle's distance from that.
    fn gap(load: &Load, node: (Vec3, Quat), feet: [f64; 2], more: f64) -> f64 {
        let o = node.1.then(load.turn).unwrap();
        let (turn, h) = (load.box_turn(o).unwrap(), load.box_half());
        let corner: Vec<[f64; 3]> = (0..8)
            .map(|k| {
                let s = |b: i64, v: i64| if k & b == 0 { v } else { -v };
                let c = turn
                    .rotate(Vec3::new(s(1, h.x), s(2, h.y), s(4, h.z)))
                    .unwrap();
                [node.0.x + c.x, node.0.y + c.y, node.0.z + c.z].map(|v| v as f64)
            })
            .collect();
        let (low, high) = (-more, TALL + more);
        let mut plan: Vec<[f64; 2]> = corner
            .iter()
            .filter(|c| c[1] >= low && c[1] <= high)
            .map(|c| [c[0], c[2]])
            .collect();
        for k in 0..8usize {
            for e in [1, 2, 4] {
                let (a, b) = (corner[k], corner[k ^ e]);
                for y in [low, high] {
                    if k & e == 0 && (a[1] - y) * (b[1] - y) < 0.0 {
                        let t = (y - a[1]) / (b[1] - a[1]);
                        plan.push([a[0] + t * (b[0] - a[0]), a[2] + t * (b[2] - a[2])]);
                    }
                }
            }
        }
        if plan.is_empty() {
            return f64::INFINITY;
        }
        // Its outline: the points' convex hull, then the middle's distance, less than none inside it.
        plan.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
        let turns = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
            (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
        };
        let side = |points: &mut dyn Iterator<Item = &[f64; 2]>| {
            let mut out: Vec<[f64; 2]> = Vec::new();
            for p in points {
                while out.len() > 1 && turns(out[out.len() - 2], out[out.len() - 1], *p) <= 0.0 {
                    out.pop();
                }
                out.push(*p);
            }
            out
        };
        let (mut hull, upper) = (side(&mut plan.iter()), side(&mut plan.iter().rev()));
        hull.pop();
        hull.extend(&upper[..upper.len() - 1]);
        let (mut inside, mut near) = (hull.len() > 2, f64::INFINITY);
        for k in 0..hull.len() {
            let (a, b) = (hull[k], hull[(k + 1) % hull.len()]);
            inside &= turns(a, b, feet) >= 0.0;
            let e = [b[0] - a[0], b[1] - a[1]];
            let l = e[0] * e[0] + e[1] * e[1];
            let t = if l == 0.0 {
                0.0
            } else {
                (((feet[0] - a[0]) * e[0] + (feet[1] - a[1]) * e[1]) / l).clamp(0.0, 1.0)
            };
            near = near.min((feet[0] - a[0] - t * e[0]).hypot(feet[1] - a[1] - t * e[1]));
        }
        if inside {
            -near - ROUND - more
        } else {
            near - ROUND - more
        }
    }

    /// The check itself: a board beside a body, touching it, a millimetre into it, past a corner only a square body
    /// would meet, over its head, and standing inside it.
    #[test]
    fn level_the_round_check_tells_touching_from_meeting() {
        let board = Load::board();
        let at = |x: i64, y: i64, z: i64| {
            gap(
                &board,
                (Vec3::new(x, y, z), Quat::IDENTITY),
                [0.0, 0.0],
                0.0,
            )
        };
        let end = board.half.x + BODY;
        assert!(at(end, M, 0).abs() < 1.0, "touching: {}", at(end, M, 0));
        assert!(
            (at(end + 1_000, M, 0) - 1_000.0).abs() < 1.0,
            "a millimetre off"
        );
        assert!(
            (at(end - 1_000, M, 0) + 1_000.0).abs() < 1.0,
            "a millimetre in"
        );
        // Its corner 250 mm along and across from the middle of the body: inside a square body, 73.6 mm off a round one.
        let corner = at(board.half.x + 250_000, M, board.half.z + 250_000);
        assert!((corner - 73_553.0).abs() < 10.0, "past a corner: {corner}");
        assert_eq!(at(0, 1_800_001, 0), f64::INFINITY, "over its head");
        assert!(at(0, M, 0) < -ROUND, "through its middle: {}", at(0, M, 0));
    }

    /// The held box is its own fact: what reads a load's own bounds (a seated part's) reads what it did.
    #[test]
    fn level_its_own_bounds_are_still_its_entrys() {
        each(|e, load| {
            let was = Load::of(e)?;
            must(
                (load.middle, load.half, load.crew) == (was.middle, was.half, was.crew),
                || {
                    format!(
                        "{:?} {:?}, was {:?} {:?}",
                        load.middle, load.half, was.middle, was.half
                    )
                },
            )
        });
    }

    /// A turn search's margin grows the box a load is held by on every side, and the search itself keeps it beside,
    /// over and under the load, to 2 mm, as it does for every other load.
    #[test]
    fn level_a_searchs_margin_grows_the_held_box() {
        each(|_, load| {
            super::unchanged::margin(load)?;
            let (was, now) = (
                load.held_half().unwrap(),
                load.grown(10_000).held_half().unwrap(),
            );
            let more = [now.x - was.x, now.y - was.y, now.z - was.z];
            must(more.iter().all(|m| (m - 10_000).abs() <= 2), || {
                format!("{more:?} µm more")
            })
        });
    }

    /// No load there was is held so: none states its size as held, and stating one does not change a load whose grips
    /// lie along one of its sides. What a world carries ([`Load::of`]) does not read it yet.
    #[test]
    fn level_only_a_load_whose_grips_slope_is_held_so() {
        for (name, e) in super::unchanged::loads() {
            assert_eq!(Load::level_of(&e).expect("a load"), None, "{name}");
        }
        let flat = entry(
            [2000, 100, 100],
            &[[-900, 50, 0], [900, 50, 0]],
            [2000, 50, 50, 100],
        );
        assert_eq!(Load::level_of(&flat).expect("a load"), None);
        for (name, e) in cases() {
            assert_eq!(Load::of(&e).expect("a load").level, None, "{name}");
        }
    }

    /// An entry whose size as held cannot be right is no load, by its reason.
    #[test]
    fn level_a_size_that_cannot_be_held_is_refused() {
        let grips = [[-1000, 0, 0], [1000, 800, 0]];
        let why = |at: &[[i64; 3]], held| {
            Load::level_of(&entry([2400, 900, 400], at, held)).expect_err("refused")
        };
        assert!(why(&grips, [2000, 50, 50, 400]).contains("at least as long"));
        assert!(why(&grips, [2400, -1, 50, 400]).contains("[length, above, below, across]"));
        // Between its ends along its length, but past one along its grip line.
        let past = [[-1000, 0, 0], [990, 2050, 0], [1000, 1800, 0]];
        let e = entry([2400, 2100, 400], &past, [3600, 50, 50, 400]);
        let r = Load::level_of(&e).expect_err("refused");
        assert!(r.contains("in order"), "{r}");
    }

    /// The least and the greatest slope an entry can state, up and down and to each side and turned about: 1 mm in the
    /// 1 km a thing may span, and 1 km in 1 mm. Each is laid level, to [`LEVEL_OFF`], by a turn of its own: never by
    /// the turn of a line with no slope.
    #[test]
    fn level_the_least_and_the_greatest_slope_are_laid_level() {
        let far = GRIPS_MOST;
        let mut lines = Vec::new();
        for (a, b) in [(far, 1_000), (1_000, far), (far, far)] {
            for s in [1, -1] {
                for t in [1, -1] {
                    lines.push(Vec3::new(s * a, t * b, 0));
                    lines.push(Vec3::new(0, t * b, s * a));
                    lines.push(Vec3::new(s * a, 0, t * b));
                    lines.push(Vec3::new(s * a, t * b, 1_000));
                    lines.push(Vec3::new(s * a, t * 1_000, b));
                }
            }
        }
        let (mut worst, mut failed) = (0, Vec::new());
        for g in &lines {
            let l = match Level::of(Vec3::ZERO, *g, [4 * far, 0, 0, 0]) {
                Ok(Some(l)) => l,
                r => {
                    failed.push(format!("{g:?}: {r:?}"));
                    continue;
                }
            };
            let v = l.tilt.rotate(*g).unwrap();
            worst = worst.max(v.y.abs()).max(v.z.abs());
            if v.x <= 0 || v.y.abs().max(v.z.abs()) > LEVEL_OFF || l.tilt == Quat::IDENTITY {
                failed.push(format!("{g:?}: laid {v:?} by {:?}", l.tilt));
            }
        }
        println!(
            "SLOPES {} lines, the worst {worst} µm off level at its far end",
            lines.len()
        );
        assert!(failed.is_empty(), "{failed:#?}");
    }

    /// A line longer along a side than a thing may be is refused by name, and what it says to do works.
    #[test]
    fn level_a_grip_line_out_of_range_is_refused_and_its_next_works() {
        let held = [4 * GRIPS_MOST, 0, 0, 0];
        let at = |x, y| Level::of(Vec3::ZERO, Vec3::new(x, y, 0), held);
        for (x, y) in [(GRIPS_MOST + 1_000, 1_000), (1_000, -GRIPS_MOST - 1_000)] {
            let r = at(x, y).expect_err("out of range");
            assert!(
                r.starts_with("load-grip-line: ") && r.contains("; next: "),
                "{r}"
            );
        }
        assert_eq!(
            at(GRIPS_MOST + 1_000, 0),
            Ok(None),
            "along one of its sides"
        );
        assert!(at(GRIPS_MOST, 1_000).is_ok_and(|l| l.is_some()), "in range");
    }

    /// The ruling's numbers for the flight, worked out again here: its line, pitch, heights, places and its drawn
    /// shapes (its old revision's, the same shapes) inside its size as held. Each within 1 mm of what it says.
    #[test]
    fn level_the_rulings_numbers_for_the_flight() {
        let e = entry(FLIGHT_BOUNDS, &FLIGHT_GRIPS, FLIGHT_HELD);
        let l = load_of(&e).unwrap();
        let (_, [low, top]) = l.as_held().unwrap();
        let [b, f] = l.places();
        let [gb, gf] = l.grips;
        let clear = [f - l.half_length, -b - l.half_length];
        println!(
            "FLIGHT line {} low {low} top {top} places {b} {f} apart {} clear {clear:?} lying {}",
            gf - gb,
            f - b,
            2 * l.rest
        );
        let near = |got: i64, mm: i64| (got - mm * 1000).abs() <= 1_000;
        assert!(near(gf - gb, 3208), "its line {}", gf - gb);
        assert!(near(low, 908) && near(top, 1148), "{low} to {top}");
        assert!(near(f - b, 3908), "its carriers {} apart", f - b);
        assert!(
            clear.iter().all(|c| near(*c, 348)),
            "{clear:?} clear of its box"
        );
        assert!(near(2 * l.rest, 240), "lying {} high", 2 * l.rest);
        // What is drawn, along the line and off it: each shape's corners, turned by its roll.
        let old = parse(include_str!("fixtures/stair_flight_r1.json")).unwrap();
        let level = l.level.unwrap();
        let box_at = level.tilt.rotate(level.middle).unwrap();
        let grips = level.tilt.rotate(Vec3::new(7_500, 996_000, 0)).unwrap();
        let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
        let shapes = old.get("looks").and_then(|l| l.get("shape")).unwrap();
        let shapes = shapes.get("shapes").and_then(Json::arr).unwrap();
        assert_eq!(shapes.len(), 12, "its two stringers and ten treads");
        for shape in shapes {
            let num = |v: &Json| match v {
                Json::Int(n) => *n as f64,
                v => panic!("{v:?}"),
            };
            let row = |k| -> Vec<f64> {
                let v = shape.get(k).and_then(Json::arr).unwrap();
                v.iter().map(num).collect()
            };
            let (at, size) = (row("at"), row("size"));
            let roll = shape.get("roll").map_or(0.0, num) / 1000.0;
            let (sin, cos) = roll.to_radians().sin_cos();
            for k in 0..8 {
                let s = |b: i32, v: f64| if k & b == 0 { v / 2.0 } else { -v / 2.0 };
                let (x, y) = (s(1, size[0]), s(2, size[1]));
                let p = [
                    at[0] + x * cos - y * sin,
                    at[1] + x * sin + y * cos,
                    at[2] + s(4, size[2]),
                ];
                let p = Vec3::new(
                    (p[0] * 1000.0).round() as i64,
                    (p[1] * 1000.0).round() as i64,
                    (p[2] * 1000.0).round() as i64,
                );
                let v = level.tilt.rotate(p).unwrap();
                let v = [v.x - grips.x, v.y - grips.y, v.z].map(|v| v as f64 / 1000.0);
                for a in 0..3 {
                    lo[a] = lo[a].min(v[a]);
                    hi[a] = hi[a].max(v[a]);
                }
            }
        }
        println!("FLIGHT drawn {lo:.1?} to {hi:.1?} mm about its grips' middle");
        for (got, said) in [
            (lo[0], -1604.4),
            (hi[0], 1604.5),
            (hi[1], 95.6),
            (lo[1], -140.4),
            (hi[2], 450.0),
        ] {
            assert!(
                (got - said).abs() <= 1.0,
                "drawn to {got:.2} mm, the ruling says {said}"
            );
        }
        let [length, above, below, across] = FLIGHT_HELD.map(|v| v as f64);
        assert!(hi[0].max(-lo[0]) <= length / 2.0 && hi[2] <= across / 2.0);
        assert!(hi[1] <= above && -lo[1] <= below, "{lo:?} {hi:?}");
        assert!(
            (box_at.x - grips.x).abs() <= 2,
            "its box about its grips' middle"
        );
    }

    /// What the client works out too (`v2/client/src/carry/carry.mjs`, its test reads the same file): every load in
    /// the library as a world carries it, and the made-up loads as they would be held level. `fixtures/loads.json`.
    #[test]
    fn every_load_is_as_the_client_works_it_out() {
        let mut rows = Vec::new();
        let mut row = |name: &str, from: String, l: &Load| {
            let inner: Vec<i64> = l.inner.iter().flatten().copied().collect();
            let c = l.centre();
            rows.push(format!(
                r#" {{"name": "{name}", {from}, "half_length": {}, "half_width": {}, "inner": {inner:?}, "middle": {:?}, "long": {:?}, "reach": {:?}, "places": {:?}, "sides": {:?}, "carried": {}}}"#,
                l.half_length,
                l.half_width,
                [c.x, c.y, c.z],
                [l.long.x, l.long.y, l.long.z],
                l.reach(),
                l.places(),
                l.side_places(),
                l.carried,
            ));
        };
        for (name, e) in super::unchanged::loads() {
            row(&name, r#""level": false"#.into(), &Load::of(&e).unwrap());
        }
        for (name, e) in cases() {
            let from = format!(r#""level": true, "entry": {}"#, e.to_json());
            row(name, from, &load_of(&e).unwrap());
        }
        for (name, e) in not_level() {
            let (outcome, why) = match (Load::of(&e), Load::level_of(&e)) {
                (Err(_), _) => ("not-a-load", String::new()),
                (_, Ok(None)) => ("by-its-sides", String::new()),
                (_, Err(why)) => ("refused", why),
                (_, Ok(Some(_))) => ("held-level", String::new()),
            };
            rows.push(format!(
                r#" {{"name": "{name}", "outcome": "{outcome}", "why": {why:?}, "entry": {}}}"#,
                e.to_json()
            ));
        }
        let now = format!("[\n{}\n]\n", rows.join(",\n"));
        let was = include_str!("fixtures/loads.json");
        assert!(now == was, "LOADS-BEGIN\n{now}LOADS-END");
    }
}
