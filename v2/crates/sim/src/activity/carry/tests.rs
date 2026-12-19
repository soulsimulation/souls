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
    with_carry(&text, souls)
}

/// The world `text` (N1's facts) with the carry's kinds, as [`eden`] has them.
fn with_carry(text: &str, souls: &[Id]) -> (Tree, Rules, Id, Id) {
    let im = import_eden::load(text).expect("the world loads");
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

/// Where the carriers set down inside `d`, in the floor's frame: the leader at the way's end, the follower `SPAN`
/// short of it.
fn set_downs(d: &Door) -> [Vec3; 2] {
    let path = straight(d);
    let to = |p: Xz| {
        crate::links::back(&d.frame, Vec3::new(p[0], d.inside.y, p[1]))
            .expect("in the floor's frame")
    };
    let u = [path[4][0] - path[3][0], path[4][1] - path[3][1]];
    [
        to(path[4]),
        to(xz(along(Vec3::new(path[4][0], 0, path[4][1]), u, -SPAN))),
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
    // Step 0: the narrowest door whose straight way passes the sweep and is open ground throughout, and whose floor
    // has room to stand where each carrier sets down (#6814: a room's furniture may stand on the way's end).
    let all = doors(&town);
    let mut passed = 0;
    let mut door = None;
    let mut widths = Vec::new();
    let doors_n = all.len();
    for d in all {
        let p = straight(&d);
        let room = set_downs(&d)
            .iter()
            .all(|&g| town.map.spot(d.floor, g).is_some());
        if sweep(&p, &fixed).is_ok() && walkable(&town, &p) && room {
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
    let lay_pose = {
        let t = &s.town.tree;
        let n = t
            .node(t.handle(s.board).expect("the board"))
            .expect("a node");
        (n.parent(), n.place().expect("a place").position)
    };
    assert_eq!(
        super::origin(&s.town.tree, s.board),
        None,
        "no origin before"
    );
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
    // #5453: the lift from rest records where the board lay, in the same part.
    let o = super::origin(&s.town.tree, s.board).expect("an origin");
    assert_eq!(
        (Some(o.frame.node), o.position),
        lay_pose,
        "the origin is where it lay"
    );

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
    let [lead_goal, follow_goal] = set_downs(&s.door);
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
    assert_eq!(
        super::origin(&s.town.tree, s.board),
        Some(o),
        "set down elsewhere, it keeps its origin"
    );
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
/// A carry of nothing on no tree, for what a carry computes without writing: B9's board, ids of its own.
fn retake_carry() -> Carry {
    let mut mint = replica::ids::Minter::new(replica::ids::Scope([0x58; 16]));
    let root = mint.mint().unwrap();
    Carry::new(
        mint.mint().unwrap(),
        mint.mint().unwrap(),
        mint.mint().unwrap(),
        Audience::Everyone,
        header(root),
        Rules::default(),
    )
}

/// A board at rest on the test world's open ground, 60 m off its things, and a carry on that world open to lift it:
/// the world, the carry, where the board lies and an id for the lift's transfer.
fn to_lift() -> (Tree, Carry, (Vec3, Quat), Id) {
    let w = testworld::generate(1, 40).expect("a world");
    let mut mint = Minter::new(Scope([0x84; 16]));
    let soul = mint.mint().expect("an id");
    let (mut tree, rules, ground, root) = with_carry(&w.text, &[soul]);
    let header = header(root);
    let board = mint.mint().expect("an id");
    let lay = (Vec3::new(-60_000_000, 0, 60_000_000), Quat::IDENTITY);
    let e = Effect {
        envelope: Envelope {
            sequence: tree.next(),
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: ground,
        },
        body: EffectBody::Changes(vec![ChangeRec {
            change: Change::Create {
                node: board,
                kind: n(BOARD),
                pose: Pose {
                    frame: Frame {
                        node: ground,
                        slot: None,
                    },
                    position: lay.0,
                    orientation: lay.1,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    tree.commit(&header, &part(&header, &[e]), &rules)
        .expect("the board");
    let kinds = vec![carry_kind()];
    let mut acts = Activities::new(header.clone(), rules.clone(), tree.next(), kinds);
    let a = ask(&mut mint, soul, 0);
    let activity = acts
        .propose(&mut tree, &mut mint, a, &n(ACTIVITY), ground)
        .expect("proposed");
    let carry = Carry::new(activity, board, ground, Audience::Everyone, header, rules);
    (tree, carry, lay, mint.mint().expect("an id"))
}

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

    /// A long part with two opposed side holds (#8446's): 2.6 m long, 0.9 m across, each hold 0.95 m along from its
    /// middle on its own side, 431 mm off its long axis, hands 180 mm either side along it.
    const SIDE_HELD: &str = r#"{
        "geometry":{"bounds_mm":[2600,1980,900]},
        "points":{
            "low":{"role":"grip","at_mm":[-950,990,-431],"hand_offsets_mm":[[-180,0,0],[180,0,0]]},
            "high":{"role":"grip","at_mm":[950,990,431],"hand_offsets_mm":[[-180,0,0],[180,0,0]]}
        }
    }"#;
    /// Not a rack's part: a long table, 2.4 m by 0.9 m and 0.75 m high, held under its top at two opposite sides.
    const TABLE: &str = r#"{
        "geometry":{"bounds_mm":[2400,750,900]},
        "points":{
            "near":{"role":"grip","at_mm":[-700,700,-450],"hand_offsets_mm":[[-200,0,0],[200,0,0]]},
            "far":{"role":"grip","at_mm":[700,700,450],"hand_offsets_mm":[[-200,0,0],[200,0,0]]}
        }
    }"#;

    /// #8446: a crew of two beside a lying load with two opposed side holds is measured to those holds, from either
    /// direction, and one too far is told to stand beside its own hold; the same on a table. Without the rule (main)
    /// each was measured to the load's long axis, 915 mm off, and refused.
    #[test]
    fn e202_two_side_holds_are_reached_from_beside_them_from_either_direction() {
        use super::super::grips;
        for (text, hold, stand, across) in [
            (SIDE_HELD, [950_000, 431_000], [950, 900], 915_000),
            (TABLE, [700_000, 450_000], [700, 900], 900_000),
        ] {
            let entry = parse(text).unwrap();
            let load = Load::of(&entry).unwrap();
            let names = grips::grips_of(&entry).unwrap();
            assert_eq!(
                load.side_holds(&names).unwrap(),
                Some([[-hold[0], -hold[1]], hold]),
                "its two side holds, in its own order"
            );
            for sign in [1, -1] {
                let l = match sign {
                    1 => load,
                    _ => load.reversed().unwrap(),
                };
                let (f, b) = (
                    [sign * hold[0], sign * across],
                    [-sign * hold[0], -sign * across],
                );
                let axis = [sign * 1_300_000, 0];
                let check = |f: [i64; 2]| l.check_lift(2, f, b, [0, 0], Some(axis), &names);
                check(f).expect("beside its hold, within reach of it");
                assert_eq!(
                    l.side_stations(&names, [0, 0], axis).unwrap(),
                    Some([
                        [-sign * stand[0] * 1000, -sign * stand[1] * 1000],
                        [sign * stand[0] * 1000, sign * stand[1] * 1000]
                    ]),
                    "the back's place, then the front's"
                );
                // 700 mm is the reach: 269 mm off the hold's side is 700 mm from it; a millimetre more is beyond.
                let edge = sign * (hold[1] + GRIP_REACH);
                check([f[0], edge]).expect("at its reach");
                let far = check([f[0], edge + sign * 1_000]).unwrap_err();
                assert_eq!(far.name, "carry-grip-out-of-reach");
                assert!(
                    far.detail.contains(&format!(
                        "next: stand at ({}, {}) mm",
                        sign * stand[0],
                        sign * stand[1]
                    )),
                    "{}",
                    far.detail
                );
                // On the wrong side of it, across from its hold: out of reach, and told where.
                let wrong = check([f[0], -f[1]]).unwrap_err();
                assert_eq!(wrong.name, "carry-grip-out-of-reach");
                // A crew of three is not a side lift: measured to the long axis, as before.
                let three = l
                    .check_lift(3, f, b, [0, 0], Some(axis), &names)
                    .unwrap_err();
                assert_eq!(three.name, "carry-grip-out-of-reach");
                assert!(!three.detail.contains(&format!("{}) mm", sign * stand[1])));
            }
        }
    }

    /// #8446 rule 7: two side holds bear a load only when its middle lies inside its four hand points on the plan by
    /// [`SIDE_SUPPORT`]. Both holds at one end, both on one side, or hands so narrow that their line passes beside
    /// the middle: no side lift, and the crew is measured to the long axis as before.
    #[test]
    fn e202_side_holds_that_do_not_bear_the_load_are_not_a_side_lift() {
        use super::super::{SIDE_SUPPORT, grips};
        let with = |low: &str, high: &str| {
            let entry = parse(&format!(
                r#"{{"geometry":{{"bounds_mm":[2600,1980,900]}},"points":{{
                    "low":{{"role":"grip",{low}}},"high":{{"role":"grip",{high}}}}}}}"#
            ))
            .unwrap();
            let load = Load::of(&entry).unwrap();
            let names = grips::grips_of(&entry).unwrap();
            (load, names)
        };
        let wide = r#""hand_offsets_mm":[[-180,0,0],[180,0,0]]"#;
        let held = |low: &str, high: &str| {
            let (load, names) = with(low, high);
            load.side_holds(&names).unwrap().is_some()
        };
        let at = |x: i64, z: i64, hands: &str| format!(r#""at_mm":[{x},990,{z}],{hands}"#);
        assert!(held(&at(-950, -431, wide), &at(950, 431, wide)));
        // Both at one end: the middle is outside the four hands.
        assert!(!held(&at(500, -431, wide), &at(950, 431, wide)));
        // Both on one side.
        assert!(!held(&at(-950, 431, wide), &at(950, 431, wide)));
        // No authored hands.
        assert!(!held(r#""at_mm":[-950,990,-431]"#, &at(950, 431, wide)));
        // Hands 20 mm either side: the middle is 8 mm inside the four hands' outline, under the margin.
        let narrow = r#""hand_offsets_mm":[[-20,0,0],[20,0,0]]"#;
        assert_eq!(SIDE_SUPPORT, 50_000);
        assert!(!held(&at(-950, -431, narrow), &at(950, 431, narrow)));
        // Refused as before: measured to the long axis, told to stand off its end.
        let (load, names) = with(&at(500, -431, wide), &at(950, 431, wide));
        let r = load
            .check_lift(
                2,
                [950_000, 915_000],
                [500_000, -915_000],
                [0, 0],
                Some([1_300_000, 0]),
                &names,
            )
            .unwrap_err();
        assert_eq!(r.name, "carry-grip-out-of-reach");
    }

    /// #8446 rule 6: the whole rise of a side-held load, straight up from where it lies, against fixed things: a box
    /// over it that it would rise into stops it, wherever between its lying and its held height the box is; one above
    /// its top as it is held, one beside it, the ground it lies on and a box it already lies in do not.
    #[test]
    fn a_rise_straight_up_is_stopped_by_what_is_over_the_load_and_by_nothing_else() {
        use super::super::{Carry, rise_way};
        use replica::pose::{Quat, Vec3};
        let load = Load::of(&parse(TABLE).unwrap()).unwrap();
        // It lies at (10, 20) m turned 30 degrees; its node there, and straight up at carrying height.
        let lay = (
            Vec3::new(10 * M, 0, 20 * M),
            Quat::from_yaw_mdeg(30_000).unwrap(),
        );
        let from = load.lying(lay).unwrap();
        let hands = Carry::pose_at(
            Vec3::new(11 * M, 0, 21 * M),
            Vec3::new(9 * M, 0, 19 * M),
            load.carried,
        )
        .unwrap();
        let up = Carry::straight_up(from, hands);
        assert_eq!((up.0.x, up.0.z, up.1), (from.0.x, from.0.z, from.1));
        let top = up.0.y + load.above + load.half.y;
        assert!(top > 750_000, "it rises: its top at {top}");
        let square = |x: i64, z: i64, h: i64| {
            [
                [x - h, z - h],
                [x + h, z - h],
                [x + h, z + h],
                [x - h, z + h],
            ]
        };
        let rise = |q, band: [i64; 2]| {
            rise_way(
                &Fixed::with_heights(vec![q], vec![band]),
                &load,
                from,
                up,
                0,
            )
            .map_err(|r| r.name)
        };
        let over = square(10 * M, 20 * M, 100_000);
        assert_eq!(
            rise(over, [top - 1_000, top + 100_000]),
            Err("carry-load-blocked")
        );
        assert_eq!(rise(over, [760_000, 800_000]), Err("carry-load-blocked"));
        assert_eq!(
            rise(over, [top, top + 100_000]),
            Ok(()),
            "above its top as held"
        );
        assert_eq!(rise(over, [-100_000, 0]), Ok(()), "what it lies on");
        assert_eq!(rise(over, [0, 300_000]), Ok(()), "a box it already lies in");
        assert_eq!(
            rise(square(13 * M, 20 * M, 100_000), [0, 3 * M]),
            Ok(()),
            "beside it"
        );
        // A box is judged by its heights, never excused by its outline: an identical thing lying exactly on the load
        // (and a shelf of its very outline above it) stops it, though a box of that outline stands where it lies.
        let (own, rest) = super::super::outline_at(&load, from, 0).unwrap();
        let tall = rest[1] - rest[0];
        assert!(top > rest[1] + 100_000);
        for over in [
            [rest[1], rest[1] + tall],
            [rest[1] + 100_000, rest[1] + 150_000],
        ] {
            let both = Fixed::with_heights(vec![own, own], vec![rest, over]);
            let r = rise_way(&both, &load, from, up, 0).expect_err("a thing of its own outline");
            assert_eq!(r.name, "carry-load-blocked", "{over:?}");
            // Its next step is one this crew can take: such a kind is always measured to its side holds.
            assert!(
                r.detail.ends_with("next: clear what is over it"),
                "{}",
                r.detail
            );
        }
        assert_eq!(
            rise(own, rest),
            Ok(()),
            "what stands only at its own heights"
        );
        // A box it stands in that reaches above its top at rest is in its way too.
        assert_eq!(rise(over, [0, 800_000]), Err("carry-load-blocked"));
        // Read from its carriers' floor: the same box 3 m up, a floor 3 m up.
        let lift = |v: (Vec3, Quat)| (Vec3::new(v.0.x, v.0.y + 3 * M, v.0.z), v.1);
        let upstairs = Fixed::with_heights(vec![over], vec![[760_000, 800_000]]);
        assert_eq!(
            rise_way(&upstairs, &load, lift(from), lift(up), 3 * M).map_err(|r| r.name),
            Err("carry-load-blocked")
        );
    }

    /// #8446 rule 2: a load lifted by its side holds is held across its carriers' line because the lift chose so, not
    /// by the angle it is held at: a take 45 degrees off that line is not, and a side lift along it is. The choice is
    /// in a set-down's planning copy too, and a later lift or take of the same carry makes it again.
    #[test]
    fn a_node_held_across_its_carriers_line_is_known_from_a_takes() {
        use super::super::Carry;
        use replica::pose::{Quat, Vec3};
        let mut carry = super::retake_carry();
        assert!(!carry.held_across());
        let hands = Carry::pose_at(Vec3::new(M, 0, M), Vec3::new(-M, 0, -M), 1_050_000).unwrap();
        let lying = (Vec3::new(100_000, 0, 0), Quat::IDENTITY);
        let rest = (carry.ground, lying.0, lying.1);
        carry.take_up(0, lying, hands, 2 * M, rest, false).unwrap();
        assert!(
            carry.held.is_some() && !carry.held_across(),
            "a take 45 degrees off their line"
        );
        // The same board, lying along x, lifted by carriers 45 degrees off it and by carriers in line with it.
        for (dz, kept) in [(M, true), (0, true), (M, false)] {
            let (mut tree, mut carry, lay, transfer) = super::to_lift();
            let at = lay.0;
            let front = Vec3::new(at.x + M, at.y, at.z + dz);
            let back = Vec3::new(at.x - M, at.y, at.z - dz);
            carry
                .lift_as(&mut tree, 0, front, back, lay, transfer, kept)
                .unwrap();
            assert_eq!(carry.held_across(), kept, "carriers {dz} um aside");
            assert_eq!(carry.planning_copy().held_across(), kept);
            carry.take_up(0, lying, hands, 2 * M, rest, false).unwrap();
            assert!(!carry.held_across(), "taken again");
        }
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

    #[test]
    fn taking_a_tall_load_at_its_foot_keeps_the_same_grip_height_as_a_centred_lift() {
        use super::super::HEIGHT;
        use replica::pose::Vec3;
        let entry = replica::rules::json::parse(
            r#"{
            "geometry":{"bounds_mm":[2600,1980,900]},
            "points":{
                "a":{"role":"grip","at_mm":[-1245,990,0]},
                "b":{"role":"grip","at_mm":[1245,990,0]}
            }
        }"#,
        )
        .unwrap();
        let load = Load::of(&entry).unwrap();
        for lifted in [load, load.reversed().unwrap()] {
            let foot = lifted.held_at(Vec3::ZERO, lifted.turn).unwrap();
            assert_eq!(lifted.carried, HEIGHT);
            assert_eq!(foot.above, 990_000);
            for held in [lifted, foot] {
                let (_, band) = held.as_held().unwrap();
                assert_eq!(band, [60_000, 2_040_000]);
                let contact = held.turn.rotate(held.grip_mid).unwrap().y;
                assert_eq!(held.carried + held.above + contact, HEIGHT);
            }
        }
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

    /// E202 (#5424, E103 D3, #7604): the side carriers hold the grips between the ends in order along the load, the
    /// pairing whose farthest side is least far, then nearest in sum; a tie to the grip earlier along the measure given; past the grips, none.
    #[test]
    fn e202_sides_hold_the_grips_in_order_along_the_load() {
        use super::super::pair_sides;
        let g = [-1_400_000, 0, 1_400_000];
        assert_eq!(
            pair_sides(&g, &[1_300_000, -1_500_000, 100_000]),
            [Some(2), Some(0), Some(1)]
        );
        assert_eq!(
            pair_sides(&g, &[0, 0]),
            [Some(0), Some(1)],
            "two at one place: in join order, the first the grip earlier along (#7604)"
        );
        // #7604: a crew standing 350 mm off the middle of grips 400 mm apart: each side one grip along, not the last
        // left with the far grip (nearest-first in join order gave it the grip 1.65 m away).
        let four = [-650_000, -250_000, 250_000, 650_000];
        let stood: Vec<i64> = four.iter().map(|g| g + 350_000).collect();
        assert_eq!(
            pair_sides(&four, &stood),
            [Some(0), Some(1), Some(2), Some(3)]
        );
        // Joined in another order, and grips listed from the load's + end (taken turned round): the same holds.
        assert_eq!(
            pair_sides(
                &[650_000, 250_000, -250_000, -650_000],
                &[stood[3], stood[1], stood[0], stood[2]]
            ),
            [Some(0), Some(2), Some(3), Some(1)]
        );
        assert_eq!(
            pair_sides(&four, &[900_000]),
            [Some(3)],
            "one side: the grip nearest it"
        );
        // Three sides by four grips: the least sum (the three grips from -250 mm: 0, 200 and 550 mm off) sends the
        // last 550 mm along, past a beam side's reach; the least farthest (from -650 mm: 400, 300, 150) sends none
        // past 400 (#7604's second read).
        assert_eq!(
            pair_sides(&four, &[-250_000, 50_000, 100_000]),
            [Some(0), Some(1), Some(2)]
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
                // #7755: its top grip is on its top crossbar, 5.965 m up (was 5.796 m, off the bar), so the two ends'
                // grips are no longer even about its middle.
                grips: [-2_748_000, 2_917_000],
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

    #[test]
    fn a_low_strip_does_not_change_the_height_of_a_lintel() {
        use super::super::floor_band;
        for levels in [[0, 2 * M], [2 * M, 0]] {
            assert_eq!(
                floor_band(2 * M, 2 * M + 100_000, levels.into_iter()),
                Some([2 * M, 2 * M + 100_000])
            );
            assert_eq!(
                floor_band(0, 100_000, levels.into_iter()),
                Some([0, 100_000])
            );
        }
        assert_eq!(
            floor_band(2 * M, 2 * M + 100_000, [2 * M].into_iter()),
            Some([0, 100_000])
        );
        assert_eq!(floor_band(0, 100_000, [2 * M].into_iter()), None);
    }

    #[test]
    fn a_low_load_meets_an_obstacle_below_a_walking_step() {
        use replica::rules::json::{self, Value as J};
        let mut facts = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
        let J::Obj(top) = &mut facts else {
            panic!("world")
        };
        let Some((_, J::Arr(things))) = top.iter_mut().find(|(k, _)| k == "things") else {
            panic!("things")
        };
        for (id, height) in [("ring", 100), ("building", 97)] {
            let thing = things
                .iter_mut()
                .find(|a| a.get("id").and_then(J::str) == Some(id))
                .unwrap();
            let J::Obj(fields) = thing else {
                panic!("thing")
            };
            let Some((_, J::Arr(solids))) = fields.iter_mut().find(|(k, _)| k == "solids") else {
                panic!("solids")
            };
            solids.push(json::parse(&format!("[0,0,25,100,0,0,{height},1,0]")).unwrap());
        }
        let im = import_eden::load(&facts.to_json()).unwrap();
        let all = Fixed::of(&im.tree, im.nodes["ground"]).unwrap();
        for height in [100_000, 97_000] {
            let k = all
                .heights
                .iter()
                .position(|h| *h == [0, height])
                .unwrap_or_else(|| panic!("missing strip {height}"));
            let q = all.quads[k];
            let f = Fixed::with_heights(vec![q], vec![all.heights[k]]);
            assert!(f.hit_but(&q, [60_000, 2_040_000], &[]).is_some());
            assert!(f.hit_but(&q, [height, 2_040_000], &[]).is_none());
            assert!(f.within(super::super::bounds(&q)).is_empty());
            let load = frame();
            let [b, fwd] = load.places();
            let x = q.iter().map(|p| p[0]).sum::<i64>() / 4;
            let z = q.iter().map(|p| p[1]).sum::<i64>() / 4;
            let at = |dx| ([x + dx + fwd, z], [x + dx + b, z]);
            let mut low = load;
            low.carried += 60_000 - load.as_held().unwrap().1[0];
            for d in [-4 * M, 4 * M] {
                assert!(way(&f, &load, at(d), at(-d), &[]).is_ok());
                let blocked = way(&f, &low, at(d), at(-d), &[]).unwrap_err();
                assert_eq!(blocked.name, "carry-load-blocked");
            }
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
        // Its node between its carriers there, turned along their line.
        let node = |x: i64| {
            (
                replica::pose::Vec3::new(x + (f + b) / 2, 0, 0),
                replica::pose::Quat::IDENTITY,
            )
        };
        assert_eq!(
            super::super::rest_top(&fixed, &load, node(x), &[]).unwrap(),
            450_000
        );
        assert_eq!(
            super::super::rest_top(&fixed, &load, node(10 * M), &[]).unwrap(),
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
        // On a node with no ground of its own there is nothing to rest on, whatever a step elsewhere found.
        carry.stopped = Some(((floor, q), 7));
        assert_eq!(
            carry.rests_on(tree, im.nodes["world"], floor, q).unwrap(),
            0
        );
    }

    /// #7270, #7128: a place beside is asked whether the load may rest there with the heights it spans resting there, as
    /// its landing will judge them: set aside onto a low box, on the box's top, not on the floor under it. On N2's test
    /// world, its last sample at carrying height over a 0.3 m box: the first place tried, 100 mm aside, is still over
    /// the box, and is asked from 300 mm up its upright side; refused there, a place off the box is asked from the floor.
    #[test]
    fn an_aside_is_judged_at_the_heights_it_rests_at() {
        use std::cell::RefCell;
        use std::collections::BTreeSet;

        use replica::pose::{Quat, Vec3};
        use replica::world_model::Audience;

        use super::super::{Carry, Fixed, HEIGHT};
        let w = testworld::generate(1, 40).unwrap();
        let im = import_eden::load(&w.text).unwrap();
        let (tree, ground) = (&im.tree, im.nodes["ground"]);
        let bx = (1..=40)
            .map(|n| im.nodes[&format!("box-{n:05}")])
            .find(|b| tree.node(tree.handle(*b).unwrap()).unwrap().parent() == Some(ground))
            .expect("a box on the open ground");
        let gh = tree.handle(ground).unwrap();
        let at = crate::ground::scene::xform_to(tree, tree.handle(bx).unwrap(), gh)
            .unwrap()
            .pos;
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
        carry
            .track
            .push((0, Vec3::new(at.x, HEIGHT, at.z), Quat::IDENTITY));
        let fixed = Fixed::of(tree, ground).unwrap();
        let (floor, span) = (HEIGHT - carry.load.carried, 2 * carry.load.rest);
        let top = floor + 300_000;
        let asked = RefCell::new(Vec::new());
        let no_body = |_: &Quad| BTreeSet::new();
        // Taken at the first place asked.
        let first = carry
            .clear_aside(None, &fixed, no_body, |_, band| {
                asked.borrow_mut().push(band);
                true
            })
            .unwrap();
        assert!(first.is_some(), "a place beside");
        assert_eq!(asked.borrow()[0], [top, top + span], "on the box's top");
        // Refused on the box (a body there, as its landing would judge it): off it, asked from the floor.
        asked.borrow_mut().clear();
        let off = carry
            .clear_aside(None, &fixed, no_body, |_, band| {
                asked.borrow_mut().push(band);
                band[0] == floor
            })
            .unwrap();
        assert!(off.is_some(), "a place off the box: {:?}", asked.borrow());
        assert_eq!(
            asked.borrow().last(),
            Some(&[floor, floor + span]),
            "on the floor"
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
        rested.take_up(0, slot, hands, 2 * M, lay, false).unwrap();
        rested
            .release(tree, 100_000, ground, None, "souls:test")
            .unwrap();
        let h = rested.hoist.expect("its way back");
        assert_eq!((h.to, h.rest), (slot, lay), "back where it lay");
        let mut seated = carry();
        seated.back = false;
        seated.take_up(0, slot, hands, 2 * M, lay, false).unwrap();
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
            .take_up(0, slot, hands, 2 * M, (ground, slot.0, q), false)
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

    /// The frame as carried, its node at (x, z) on the plan at its carried height, not turned: its length along x,
    /// its width along z (#5733).
    fn held_at(load: &Load, x: i64, z: i64) -> (replica::pose::Vec3, replica::pose::Quat) {
        let (plan, band) = load.as_held().unwrap();
        assert_eq!((plan.half_length, plan.half_width), (3_050_000, 600_000));
        (
            replica::pose::Vec3::new(x, (band[0] + band[1]) / 2, z),
            replica::pose::Quat::IDENTITY,
        )
    }

    /// A tall post (200 mm, 2 m) the frame began 120 mm into from its +z side, deeper than the frame is thick (76 mm):
    /// it is as deep as the way out is far, 120 mm, not capped at the frame's thickness. Carried 50 mm further onto it
    /// it is refused at the first sample deeper; 50 mm back off it, or 1 m along it, it passes, its depth after.
    #[test]
    fn a_load_begun_deeper_than_it_is_thick_in_a_tall_post_never_goes_deeper() {
        use super::super::{CENTRED_SLACK, depth_in};
        let no_deeper = |f: &Fixed, l: &Load, a, b, began: &[(Quad, i64)]| {
            super::super::no_deeper(f, l, a, b, began, CENTRED_SLACK)
        };
        let load = frame();
        let p = post(0, 580_000, 100_000);
        let fixed = Fixed::with_heights(vec![p], vec![[0, 2 * M]]);
        let start = held_at(&load, 0, 0);
        assert_eq!(depth_in(&fixed, &load, start, &p), Ok(120_000));
        let began = [(p, 120_000)];
        let r = no_deeper(&fixed, &load, start, held_at(&load, 0, 50_000), &began).unwrap_err();
        assert_eq!(r.name, "carry-load-blocked");
        let r = no_deeper(&fixed, &load, start, held_at(&load, 0, 400_000), &began).unwrap_err();
        assert_eq!(
            r.name, "carry-load-blocked",
            "the post never comes to its middle"
        );
        assert_eq!(
            no_deeper(&fixed, &load, start, held_at(&load, 0, -50_000), &began),
            Ok(vec![70_000])
        );
        assert_eq!(
            no_deeper(&fixed, &load, start, held_at(&load, M, 0), &began),
            Ok(vec![120_000])
        );
    }

    /// Slid along a wall it began 10 mm into, the frame is 10 mm in it all the way; with a post in each side, each is
    /// held to its own depth: away from one is deeper into the other, refused either way, naming the deeper one.
    #[test]
    fn a_load_slides_along_a_box_and_is_held_to_each_of_two_boxes_by_itself() {
        use super::super::{CENTRED_SLACK, depth_in};
        let no_deeper = |f: &Fixed, l: &Load, a, b, began: &[(Quad, i64)]| {
            super::super::no_deeper(f, l, a, b, began, CENTRED_SLACK)
        };
        let load = frame();
        let wall: Quad = [
            [-8 * M, 590_000],
            [8 * M, 590_000],
            [8 * M, 800_000],
            [-8 * M, 800_000],
        ];
        let fixed = Fixed::with_heights(vec![wall], vec![[0, 2 * M]]);
        for x in [-2 * M, -1_234_567, 0, 777_777, 2 * M] {
            assert_eq!(
                depth_in(&fixed, &load, held_at(&load, x, 0), &wall),
                Ok(10_000)
            );
        }
        assert_eq!(
            no_deeper(
                &fixed,
                &load,
                held_at(&load, 0, 0),
                held_at(&load, 3 * M, 0),
                &[(wall, 10_000)]
            ),
            Ok(vec![10_000])
        );
        let (a, b) = (
            post(1_000_000, 650_000, 80_000),
            post(-1_000_000, -670_000, 120_000),
        );
        let fixed = Fixed::with_heights(vec![a, b], vec![[0, 2 * M], [0, 2 * M]]);
        let start = held_at(&load, 0, 0);
        assert_eq!(depth_in(&fixed, &load, start, &a), Ok(30_000));
        assert_eq!(depth_in(&fixed, &load, start, &b), Ok(50_000));
        let began = [(a, 30_000), (b, 50_000)];
        assert_eq!(
            no_deeper(&fixed, &load, start, held_at(&load, 500_000, 0), &began),
            Ok(vec![30_000, 50_000])
        );
        let r = no_deeper(&fixed, &load, start, held_at(&load, 0, -20_000), &began).unwrap_err();
        assert!(r.detail.contains("(-1120, -790) mm"), "{}", r.detail);
        let r = no_deeper(&fixed, &load, start, held_at(&load, 0, 20_000), &began).unwrap_err();
        assert!(r.detail.contains("(920, 570) mm"), "{}", r.detail);
    }

    /// A box whose top is within [`RESTS_ON`] above the frame's underside as carried is under it, not in it (0); a
    /// micrometre more and it is in it by that much.
    #[test]
    fn a_load_within_a_millimetre_of_a_box_top_rests_on_it() {
        use super::super::{RESTS_ON, depth_in};
        let load = frame();
        let at = held_at(&load, 0, 0);
        let (_, band) = load.as_held().unwrap();
        let under = post(0, 0, M);
        let depth = |top: i64| {
            let fixed = Fixed::with_heights(vec![under], vec![[0, top]]);
            depth_in(&fixed, &load, at, &under).unwrap()
        };
        assert_eq!(depth(band[0]), 0);
        assert_eq!(depth(band[0] + RESTS_ON), 0);
        assert_eq!(depth(band[0] + RESTS_ON + 1), 1);
        assert_eq!(depth(band[0] + 30_000), 29_000);
    }

    /// Begun 10 mm into a wall, a taken frame never goes deeper: no slack for its carriers' drift since a take keeps its
    /// part where it rests ([`DRIFT_SLACK`] is 0, #6152). 2.8 mm deeper is refused; along the wall, or out of it, it
    /// passes; crept 1 mm a step, each step from the depth it began at, it is refused at the first. One held at its
    /// carriers' middle (a lift's, an unseat's) may drift [`CENTRED_SLACK`] deeper and no more, from where it began.
    #[test]
    fn a_taken_load_never_goes_deeper_than_it_began() {
        use super::super::{CENTRED_SLACK, DRIFT_SLACK};
        assert_eq!((DRIFT_SLACK, CENTRED_SLACK), (0, 5_000));
        let no_deeper = |f: &Fixed, l: &Load, a, b, began: &[(Quad, i64)]| {
            super::super::no_deeper(f, l, a, b, began, DRIFT_SLACK)
        };
        let centred = |f: &Fixed, l: &Load, a, b, began: &[(Quad, i64)]| {
            super::super::no_deeper(f, l, a, b, began, CENTRED_SLACK)
        };
        let load = frame();
        let wall: Quad = [
            [-8 * M, 590_000],
            [8 * M, 590_000],
            [8 * M, 800_000],
            [-8 * M, 800_000],
        ];
        let fixed = Fixed::with_heights(vec![wall], vec![[0, 2 * M]]);
        let began = [(wall, 10_000)];
        let start = held_at(&load, 0, 0);
        let r = no_deeper(&fixed, &load, start, held_at(&load, 0, 2_800), &began).unwrap_err();
        assert_eq!(r.name, "carry-load-blocked");
        assert_eq!(
            no_deeper(&fixed, &load, start, held_at(&load, M, 0), &began),
            Ok(vec![10_000])
        );
        assert_eq!(
            no_deeper(&fixed, &load, start, held_at(&load, 0, -2_800), &began),
            Ok(vec![7_200])
        );
        let crept = (1..=3)
            .map(|k| {
                let (was, now) = (
                    held_at(&load, 0, (k - 1) * 1_000),
                    held_at(&load, 0, k * 1_000),
                );
                no_deeper(&fixed, &load, was, now, &began).is_ok()
            })
            .collect::<Vec<_>>();
        assert_eq!(crept, [false, false, false]);
        assert_eq!(
            centred(&fixed, &load, start, held_at(&load, 0, 2_800), &began),
            Ok(vec![12_800])
        );
        let r = centred(&fixed, &load, start, held_at(&load, 0, 5_001), &began).unwrap_err();
        assert_eq!(r.name, "carry-load-blocked");
        let crept = (1..=6)
            .map(|k| {
                let (was, now) = (
                    held_at(&load, 0, (k - 1) * 1_000),
                    held_at(&load, 0, k * 1_000),
                );
                centred(&fixed, &load, was, now, &began).is_ok()
            })
            .collect::<Vec<_>>();
        assert_eq!(crept, [true, true, true, true, true, false]);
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
    fn room(door: i64) -> Fixed {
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

/// What bears a set-down load up lies under its own material, never under the wider rectangle along its carriers'
/// line (#8569). The load here is no part of any one assembly: a sheet 2600 by 900 mm lying level, held from opposite
/// sides by two standing 950 mm along it and 915 mm across from its middle, so it lies across their line.
mod resting_footprint {
    use replica::pose::{Quat, Vec3};
    use replica::world_model::Audience;

    use super::super::{
        Carry, Fixed, HEIGHT, Load, Quad, outline, overlap, rest_top, resting_outline, yaw_toward,
    };

    fn sheet() -> Load {
        Load {
            half: Vec3::new(1_300_000, 9_000, 450_000),
            above: 0,
            ..Load::board()
        }
    }

    /// The turn of its carriers' line on the ground: from one 950 mm back and 915 mm to one side of its middle to the
    /// other as far ahead on the other side.
    fn across() -> Quat {
        yaw_toward([1_900_000, 1_830_000]).unwrap()
    }

    /// The sheet with its length along the ground's x whichever way its carriers' line `crew` runs: its node keeps
    /// their line's turn and its own turn undoes it.
    fn lying(crew: Quat) -> Load {
        Load {
            turn: super::super::inverse(crew).unwrap(),
            ..sheet()
        }
    }

    /// [`lying`], held with its underside 60 mm over its carriers' floor.
    fn held(crew: Quat) -> Load {
        let load = lying(crew);
        load.at_height(60_000 + load.half.y - load.above, 0)
    }

    fn node() -> Vec3 {
        Vec3::new(8_000_000, 69_000, -13_000_000)
    }

    fn square(x: i64, z: i64, side: i64) -> Quad {
        let h = side / 2;
        [
            [x - h, z - h],
            [x + h, z - h],
            [x + h, z + h],
            [x - h, z + h],
        ]
    }

    /// The rectangle read before #8569: the bounds of the load as it is turned in its node, along the node's turn.
    fn along_the_line(load: &Load, (p, crew): (Vec3, Quat)) -> Quad {
        let (plan, _) = load.as_held().unwrap();
        let u = crew.rotate(Vec3::new(1 << 20, 0, 0)).unwrap();
        outline([p.x + u.x, p.z + u.z], [p.x - u.x, p.z - u.z], &plan)
    }

    /// The false support of #8569: a 50 mm square strip 1100 mm to one side of the sheet's middle, its top 45 mm up,
    /// under the 60 mm underside. It is beyond the sheet's 450 mm half width and inside the rectangle along its
    /// carriers' line, which read it as what the sheet rests on. Lowered, the sheet goes to the floor beside it.
    #[test]
    fn a_strip_beside_a_load_held_across_its_carriers_line_does_not_bear_it_up() {
        let crew = across();
        let (load, p) = (held(crew), node());
        let under = load.as_held().unwrap().1[0];
        assert!((under - 60_000).abs() <= 1, "its underside is 60 mm up");
        for side in [1, -1] {
            let strip = square(p.x, p.z + side * 1_100_000, 50_000);
            assert!(
                overlap(&along_the_line(&load, (p, crew)), &strip),
                "the strip is inside the rectangle along its carriers' line"
            );
            assert!(
                !overlap(&resting_outline(&load, (p, crew)).unwrap(), &strip),
                "no material is over the strip"
            );
            for top in [under - 15_000, under] {
                let fixed = Fixed::with_heights(vec![strip], vec![[0, top]]);
                assert_eq!(rest_top(&fixed, &load, (p, crew), &[]).unwrap(), 0);
            }
        }
    }

    /// A box under the sheet itself bears it: as high as its underside (the top it was carried over) and not a
    /// micrometre higher (one it would be carried into, which its step refuses instead), and never one of its own.
    #[test]
    fn a_box_under_the_material_bears_it_up_to_its_underside_and_no_higher() {
        let crew = across();
        let (load, p) = (held(crew), node());
        let under = load.as_held().unwrap().1[0];
        for (sx, sz) in [(1, 1), (1, -1), (-1, -1), (-1, 1)] {
            // Under a corner of the sheet: 1200 mm along it and 400 mm across.
            let real = square(p.x + sx * 1_200_000, p.z + sz * 400_000, 50_000);
            for (top, rests) in [
                (under - 15_000, under - 15_000),
                (under, under),
                (under + 1, 0),
            ] {
                let fixed = Fixed::with_heights(vec![real], vec![[0, top]]);
                assert_eq!(rest_top(&fixed, &load, (p, crew), &[]).unwrap(), rests);
                assert_eq!(rest_top(&fixed, &load, (p, crew), &[real]).unwrap(), 0);
            }
        }
    }

    /// The edge of the sheet is the edge of what can bear it: a strip 2 mm clear of its long side does not, one 2 mm
    /// under that side does.
    #[test]
    fn the_edge_of_the_material_is_the_edge_of_its_support() {
        let crew = across();
        let (load, p) = (held(crew), node());
        let top = load.as_held().unwrap().1[0] - 15_000;
        for side in [1, -1] {
            for (gap, rests) in [(2_000, 0), (-2_000, top)] {
                let strip = square(p.x + 700_000, p.z + side * (450_000 + 25_000 + gap), 50_000);
                let fixed = Fixed::with_heights(vec![strip], vec![[0, top]]);
                assert_eq!(rest_top(&fixed, &load, (p, crew), &[]).unwrap(), rests);
            }
        }
    }

    /// The same sheet over the same ground rests alike however its carriers' line runs: carried by its ends (the old
    /// central carry, whose outline is exactly the one read before), from opposite sides either way round, or square
    /// across. A strip is tried every 250 mm about it.
    #[test]
    fn the_same_material_rests_alike_however_its_carriers_line_runs() {
        let p = node();
        let plain = held(Quat::IDENTITY);
        let top = plain.as_held().unwrap().1[0] - 15_000;
        assert_eq!(
            resting_outline(&plain, (p, Quat::IDENTITY)).unwrap(),
            along_the_line(&plain, (p, Quat::IDENTITY))
        );
        let lines = [
            across(),
            yaw_toward([1_900_000, -1_830_000]).unwrap(),
            Quat::from_yaw_mdeg(90_000).unwrap(),
        ];
        let mut bears = [0, 0];
        for dx in (-6..=6).map(|k: i64| k * 250_000) {
            for dz in (-6..=6).map(|k: i64| k * 250_000) {
                let strip = square(p.x + dx, p.z + dz, 50_000);
                let fixed = Fixed::with_heights(vec![strip], vec![[0, top]]);
                let inside = dx.abs() < 1_300_000 && dz.abs() < 450_000;
                let rests = if inside { top } else { 0 };
                assert_eq!(
                    rest_top(&fixed, &plain, (p, Quat::IDENTITY), &[]).unwrap(),
                    rests
                );
                for crew in lines {
                    assert_eq!(
                        rest_top(&fixed, &held(crew), (p, crew), &[]).unwrap(),
                        rests,
                        "a strip at ({dx}, {dz}) µm from its middle"
                    );
                }
                bears[usize::from(inside)] += 1;
            }
        }
        assert_eq!(bears, [136, 33]);
    }

    /// A load or a node turned off level keeps the bounds of its turned corners along the node's turn, as before.
    #[test]
    fn a_load_or_a_node_off_level_keeps_the_bounds_along_the_nodes_turn() {
        let tilt = Quat::new(0, 1 << 30, 0, 0).unwrap();
        let p = node();
        for (turn, crew) in [
            (tilt, Quat::IDENTITY),
            (Quat::IDENTITY, tilt),
            (super::super::inverse(tilt).unwrap(), tilt),
        ] {
            let load = Load { turn, ..sheet() };
            assert_eq!(
                resting_outline(&load, (p, crew)).unwrap(),
                along_the_line(&load, (p, crew))
            );
        }
    }

    /// A carry found after a restart reads what its load rests on from its recorded height over its floor
    /// ([`Load::at_height`]) under the same material: the strip beside it bears nothing at any recorded height, a box
    /// under it bears the load from the height that clears its top.
    #[test]
    fn a_recorded_height_reads_the_same_material_after_a_restart() {
        let crew = across();
        let (p, floor, top) = (node(), 320_000, 45_000);
        let beside = square(p.x, p.z + 1_100_000, 50_000);
        let below = square(p.x + 1_200_000, p.z + 400_000, 50_000);
        let load = lying(crew);
        for (height, rests) in [(53_999, 0), (54_000, top), (69_000, top)] {
            let recorded = load.at_height(floor + height, floor);
            assert_eq!(recorded.as_held().unwrap().1[0], height - 9_000);
            let fixed = Fixed::with_heights(vec![beside], vec![[0, top]]);
            assert_eq!(rest_top(&fixed, &recorded, (p, crew), &[]).unwrap(), 0);
            let fixed = Fixed::with_heights(vec![below], vec![[0, top]]);
            assert_eq!(rest_top(&fixed, &recorded, (p, crew), &[]).unwrap(), rests);
        }
    }

    /// A step stopped by a wall leaves what its set-down falls back on (`Carry::stopped`) read under the material where
    /// its carriers last had it: nothing for the strip beside it, the top of the box under it. A set-down there that
    /// cannot read its ground rests on that; one anywhere else, turned otherwise or on another node does not (#8741).
    #[test]
    fn a_stopped_step_records_what_is_under_the_material() {
        let w = testworld::generate(1, 40).unwrap();
        let im = import_eden::load(&w.text).unwrap();
        let (tree, ground, world) = (&im.tree, im.nodes["ground"], im.nodes["world"]);
        let board = replica::ids::Id::new(world.scope(), 999_999).unwrap();
        let crew = across();
        let load = held(crew);
        let top = load.as_held().unwrap().1[0] - 15_000;
        let (x, z) = (8_000_000, -13_000_000);
        let stand = |dx: i64| {
            (
                Vec3::new(x + dx + 950_000, 0, z + 915_000),
                Vec3::new(x + dx - 950_000, 0, z - 915_000),
            )
        };
        // A wall across the way, 50 mm clear of all the carry takes up where it stands and met 600 mm on.
        let wall = [
            [x + 1_800_000, z - 3_000_000],
            [x + 2_000_000, z - 3_000_000],
            [x + 2_000_000, z + 3_000_000],
            [x + 1_800_000, z + 3_000_000],
        ];
        for (low, rests) in [
            (square(x, z + 1_100_000, 50_000), 0),
            (square(x + 1_200_000, z + 400_000, 50_000), top),
        ] {
            let fixed = Fixed::with_heights(vec![low, wall], vec![[0, top], [0, 2_400_000]]);
            let mut carry = Carry::new(
                world,
                board,
                ground,
                Audience::Everyone,
                super::header(world),
                im.rules.clone(),
            );
            carry.load = load;
            carry.span = 2_000_000;
            let (front, back) = stand(0);
            let here = carry.node_at(front, back).unwrap();
            assert_eq!(here.1, crew, "its node is turned as its carriers' line");
            carry.track.push((0, here.0, here.1));
            let (front, back) = stand(600_000);
            let stopped = carry.stage(1, front, back, &fixed).unwrap_err();
            assert_eq!(stopped.name, "carry-load-blocked");
            let floor = Vec3::new(x, 0, z);
            assert_eq!(carry.stopped, Some(((floor, crew), rests)));
            // Its ground gone from the tree: it cannot be read.
            let gone = replica::ids::Id::new(world.scope(), 999_997).unwrap();
            assert!(Fixed::of(tree, gone).is_err());
            carry.ground = gone;
            assert_eq!(carry.rests_on(tree, gone, floor, crew).unwrap(), rests);
            for (node, at, turn) in [
                (gone, Vec3::new(x + 1, 0, z), crew),
                (gone, Vec3::new(x, 1, z), crew),
                (gone, floor, Quat::IDENTITY),
                (board, floor, crew),
            ] {
                assert_eq!(carry.rests_on(tree, node, at, turn).unwrap(), 0);
            }
        }
    }

    /// The fresh reading of a set-down on a real ground (`Carry::rests_on`, N2's test world, its 0.3 m box on the open
    /// ground): the sheet held across its carriers' line over the box rests on it; held beside the box, its long side
    /// 50 mm clear, the box bears nothing of it, so the reading is the same with the box counted or not.
    #[test]
    fn a_set_down_beside_a_box_on_the_ground_is_not_borne_by_it() {
        let w = testworld::generate(1, 40).unwrap();
        let im = import_eden::load(&w.text).unwrap();
        let (tree, ground, world) = (&im.tree, im.nodes["ground"], im.nodes["world"]);
        let gh = tree.handle(ground).unwrap();
        let bx = (1..=40)
            .map(|n| im.nodes[&format!("box-{n:05}")])
            .find(|b| tree.node(tree.handle(*b).unwrap()).unwrap().parent() == Some(ground))
            .expect("a box on the open ground");
        let bh = tree.handle(bx).unwrap();
        let at = crate::ground::scene::xform_to(tree, bh, gh).unwrap().pos;
        let rings: Vec<Quad> = crate::ground::scene::solids_under(tree, bh, gh)
            .map(|v| v.into_iter().map(|s| s.ring).collect())
            .unwrap_or_default();
        let reach = rings
            .iter()
            .flatten()
            .map(|c| (c[1] - at.z).abs())
            .max()
            .expect("the box has a solid");
        let crew = across();
        let mut carry = Carry::new(
            world,
            replica::ids::Id::new(world.scope(), 999_999).unwrap(),
            ground,
            Audience::Everyone,
            super::header(world),
            im.rules.clone(),
        );
        carry.load = lying(crew).at_height(HEIGHT, 0);
        let over = Vec3::new(at.x, 0, at.z);
        assert_eq!(carry.rests_on(tree, ground, over, crew).unwrap(), 300_000);
        let beside = Vec3::new(at.x, 0, at.z + reach + 450_000 + 50_000);
        let line = along_the_line(&carry.load, (beside, crew));
        assert!(
            rings.iter().any(|r| overlap(&line, r)),
            "the box is inside the rectangle along its carriers' line"
        );
        let counted = carry.rests_on(tree, ground, beside, crew).unwrap();
        // The box as the load's own is not counted: the same reading, since it bore nothing.
        carry.board = bx;
        assert_eq!(carry.rests_on(tree, ground, beside, crew).unwrap(), counted);
    }
}

/// A different held frame must not enlarge physically identical yaw-held material.
mod held_outline {
    use replica::pose::{Quat, Vec3};

    use super::super::{Fixed, Load, node_bears, node_way, outline, outline_at};

    fn load() -> Load {
        Load {
            half: Vec3::new(1_220_000, 5_500, 610_000),
            above: 17_000,
            ..Load::board()
        }
    }

    fn inverse(q: Quat) -> Quat {
        super::super::inverse(q).unwrap()
    }

    #[test]
    fn yaw_outline_encloses_native_material_corners_in_any_world_frame() {
        let load = load();
        for angle in [0, 37_000, 90_000, -131_000] {
            let q = Quat::from_yaw_mdeg(angle).unwrap();
            let p = Vec3::new(8_000_000, 2_000_000, -13_000_000);
            let (quad, band) = outline_at(&load, (p, q), 300_000).unwrap();
            for x in [-load.half.x, load.half.x] {
                for y in [-load.half.y, load.half.y] {
                    for z in [-load.half.z, load.half.z] {
                        let v = q.rotate(Vec3::new(x, y, z)).unwrap();
                        assert!(quad.contains(&[p.x + v.x, p.z + v.z]));
                        assert!((band[0]..=band[1]).contains(&(p.y + load.above + v.y - 300_000)));
                    }
                }
            }
        }
    }

    #[test]
    fn equivalent_yaw_frames_preserve_outline_collision_touch_and_bearing() {
        let plain = load();
        let held = Quat::new(1_073_741_821, 0, -84_331, 0).unwrap();
        let skew = Load {
            turn: held,
            ..plain
        };
        for angle in [0, 180_000] {
            let world = Quat::from_yaw_mdeg(angle).unwrap();
            let crew = world.then(inverse(held)).unwrap();
            assert_eq!(crew.then(held).unwrap(), world);
            let p = Vec3::new(8_000_000, 2_000_000, -13_000_000);
            let expected = outline_at(&plain, (p, world), 0).unwrap();
            assert_eq!(outline_at(&skew, (p, crew), 0).unwrap(), expected);
            let (quad, band) = expected;
            let local_shift = world.rotate(Vec3::new(2 * plain.half.x, 0, 0)).unwrap();
            let touching = quad.map(|v| [v[0] + local_shift.x, v[1] + local_shift.z]);
            let fixed = Fixed::with_heights(vec![touching], vec![band]);
            assert!(node_way(&fixed, &skew, 0, (p, crew), (p, crew)).is_ok());
            let inward = world.rotate(Vec3::new(1, 0, 0)).unwrap();
            let overlapping = touching.map(|v| [v[0] - inward.x, v[1] - inward.z]);
            let fixed = Fixed::with_heights(vec![overlapping], vec![band]);
            assert_eq!(
                node_way(&fixed, &skew, 0, (p, crew), (p, crew))
                    .unwrap_err()
                    .name,
                "part.way-blocked"
            );
            for (top, clear, bears) in [
                (band[0] - 10_000, true, false),
                (band[0], true, true),
                (band[0] + 1, false, true),
            ] {
                let fixed = Fixed::with_heights(vec![quad], vec![[band[0] - 100_000, top]]);
                for (load, q) in [(&plain, world), (&skew, crew)] {
                    assert_eq!(node_way(&fixed, load, 0, (p, q), (p, q)).is_ok(), clear);
                    assert_eq!(node_bears(&fixed, load, 0, (p, q)).unwrap(), bears);
                }
            }
            let fixed = Fixed::with_heights(vec![quad], vec![[band[1], band[1] + 100_000]]);
            assert!(node_way(&fixed, &skew, 0, (p, crew), (p, crew)).is_ok());
            assert!(!node_bears(&fixed, &skew, 0, (p, crew)).unwrap());
        }
    }

    #[test]
    fn tilted_crew_or_material_keeps_the_conservative_outline() {
        let tilt = Quat::new(0, 1 << 30, 0, 0).unwrap();
        let p = Vec3::new(8_000_000, 2_000_000, -13_000_000);
        for (turn, crew) in [
            (tilt, Quat::IDENTITY),
            (Quat::IDENTITY, tilt),
            (inverse(tilt), tilt),
        ] {
            let load = Load { turn, ..load() };
            let e = load.held_half().unwrap();
            let u = crew.rotate(Vec3::new(1 << 20, 0, 0)).unwrap();
            let plan = Load {
                half_length: e.x,
                half_width: e.z,
                ..load
            };
            assert_eq!(
                outline_at(&load, (p, crew), 300_000).unwrap(),
                (
                    outline([p.x + u.x, p.z + u.z], [p.x - u.x, p.z - u.z], &plan),
                    [
                        p.y + load.above - 300_000 - e.y,
                        p.y + load.above - 300_000 + e.y
                    ]
                )
            );
        }
    }
}

/// #5733 (comment 7432214242): a frame set down within 5 mm of a trestle's leg and taken again. Its held outline (its
/// bounds as it is held, turned a little from its carriers' line, so wider than the frame) begins inside the leg's box,
/// and the carry passed that box until the outline had left it (`Carry::began_in`): the take's track then carried the
/// frame itself into the leg, toward its carriers' middle on the leg's side. On a fixed tick, no clock and no thread.
mod retake {
    use replica::ids::{Minter, Scope};
    use replica::pose::{Quat, Vec3};
    use replica::rules::json::parse;
    use replica::world_model::Audience;

    use super::super::{Carry, DRIFT_SLACK, Fixed, Load, Phase, STAND_LIFT, depth_in, outline};
    use super::{ACTIVITY, TICK, ask, carry_kind, header, n, with_carry};
    use crate::activity::Activities;

    const M: i64 = 1_000_000;
    /// The frame's box, `rack_upright.json`'s `[w, h, d]`, µm: it stands on its origin.
    const FRAME: [i64; 3] = [1_219_000, 2_438_000, 76_000];
    /// How near the frame stands to the leg as it was set down, µm: within the 5 mm the fault was seen at (4.6 mm).
    const GAP: i64 = 4_600;
    /// How deep the true frame may be measured in the leg, µm: [`DRIFT_SLACK`] (none since #6152) and a tenth of a
    /// millimetre, as integer turns round at the micrometre. The fault is 20 mm deep.
    const TOLERANCE: f64 = DRIFT_SLACK as f64 + 100.0;

    fn upright() -> Load {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/construction/rack_upright.json");
        Load::of(&parse(&std::fs::read_to_string(root).unwrap()).unwrap()).unwrap()
    }

    /// The frame's own footprint, the test's reading and not the engine's: its crew's node at `(p, q)`, the frame in
    /// the node's slot at its origin turned `inside` (a turn about the vertical), its four corners at the floor in order.
    fn frame_ring((p, q): (Vec3, Quat), inside: Quat) -> Vec<[f64; 2]> {
        let (hw, hd) = (FRAME[0] / 2, FRAME[2] / 2);
        [(-hw, -hd), (hw, -hd), (hw, hd), (-hw, hd)]
            .into_iter()
            .map(|(x, z)| {
                let v = q
                    .rotate(inside.rotate(Vec3::new(x, 0, z)).unwrap())
                    .unwrap();
                [(p.x + v.x) as f64, (p.z + v.z) as f64]
            })
            .collect()
    }

    /// How deep convex rings `a` and `b` overlap on the plan, µm: the least overlap of their shadows on any edge's
    /// normal, 0 when apart or touching (as worldd's served carry tests measure it).
    fn depth(a: &[[f64; 2]], b: &[[f64; 2]]) -> f64 {
        let mut least = f64::MAX;
        for ring in [a, b] {
            for i in 0..ring.len() {
                let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
                let nrm = [p[1] - q[1], q[0] - p[0]];
                let l = nrm[0].hypot(nrm[1]);
                let shadow = |r: &[[f64; 2]]| {
                    r.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| {
                        let d = (nrm[0] * v[0] + nrm[1] * v[1]) / l;
                        (lo.min(d), hi.max(d))
                    })
                };
                let ((a0, a1), (b0, b1)) = (shadow(a), shadow(b));
                least = least.min(a1.min(b1) - a0.max(b0));
            }
        }
        least.max(0.0)
    }

    /// A frame taken again ([`taken`]): the crew's node on the tree, its carry on its take's track, where its carriers
    /// stand, the leg beside it and the frame where it rested.
    struct Taken {
        tree: replica::tree::Tree,
        carry: Carry,
        activity: replica::ids::Id,
        front: Vec3,
        back: Vec3,
        fixed: Fixed,
        leg_ring: Vec<[f64; 2]>,
        inside: Quat,
        /// The frame's footprint where it rested, and its crew's node there.
        ring: Vec<[f64; 2]>,
        rest: (Vec3, Quat),
        times: (replica::time::Micros, replica::time::Micros),
    }

    impl Taken {
        /// The crew's node's pose as last written.
        fn node(&self) -> (Vec3, Quat) {
            let n = self
                .tree
                .node(self.tree.handle(self.activity).unwrap())
                .unwrap();
            let p = n.place().unwrap();
            (p.position, p.orientation)
        }
    }

    /// The frame taken again where it was set down, turned 1.633 degrees from its carriers' line (as on #6022's CI
    /// run), a trestle's leg (60 mm square, 0.9 m tall) [`GAP`] beside it; its carriers stand with their middle
    /// `toward` µm from the frame's, across their line, toward the leg's side when positive.
    fn taken(toward: i64) -> Taken {
        taken_as(toward, false)
    }

    /// [`taken`], held where it rested, or at its carriers' middle when `centred` (as a lift or an unseat holds it).
    fn taken_as(toward: i64, centred: bool) -> Taken {
        let mut mint = Minter::new(Scope([0x57; 16]));
        let w = testworld::generate(1, 40).unwrap();
        let (mut tree, rules, ground, root) = with_carry(&w.text, &[]);
        let header = header(root);
        let mut acts = Activities::new(
            header.clone(),
            rules.clone(),
            tree.next(),
            vec![carry_kind()],
        );
        let soul = mint.mint().unwrap();
        let a = ask(&mut mint, soul, 0);
        let activity = acts
            .propose(&mut tree, &mut mint, a, &n(ACTIVITY), ground)
            .expect("the crew");
        // 60 m off the world's things, on open ground; the carriers' line along +x.
        let (x, z) = (-60 * M, 60 * M);
        let turn = Quat::IDENTITY;
        let inside = Quat::from_yaw_mdeg(1_633).unwrap();
        let rest = (Vec3::new(x, 0, z), turn);
        // The leg beside the frame's +z side, 0.1 m in from the end where that side is lowest, its near face GAP clear.
        let ring = frame_ring(rest, inside);
        let mut side = ring.clone();
        side.sort_by(|a, b| b[1].total_cmp(&a[1]));
        let (hi, lo) = (side[0], side[1]);
        let x0 = if lo[0] < hi[0] {
            lo[0] + 100_000.0
        } else {
            lo[0] - 160_000.0
        };
        let at = |x: f64| lo[1] + (hi[1] - lo[1]) * (x - lo[0]) / (hi[0] - lo[0]);
        let z0 = at(x0).max(at(x0 + 60_000.0)) + GAP as f64;
        let (x0, z0) = (x0 as i64, z0 as i64);
        let leg = [
            [x0, z0],
            [x0 + 60_000, z0],
            [x0 + 60_000, z0 + 60_000],
            [x0, z0 + 60_000],
        ];
        let leg_ring: Vec<[f64; 2]> = leg.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
        let fixed = Fixed::with_heights(vec![leg], vec![[0, 900_000]]);
        assert_eq!(
            depth(&ring, &leg_ring),
            0.0,
            "the frame set down clear of the leg"
        );
        let load = upright().held_at(Vec3::ZERO, inside).unwrap();
        assert_eq!(load.carried, STAND_LIFT, "taken standing");
        let mut carry = Carry::new(
            activity,
            mint.mint().unwrap(),
            ground,
            Audience::Everyone,
            header,
            rules,
        );
        carry.load = load;
        let span = 2_400_000;
        let (front, back) = (
            Vec3::new(x + span / 2, 0, z + toward),
            Vec3::new(x - span / 2, 0, z + toward),
        );
        let hands = Carry::pose_at(front, back, STAND_LIFT).unwrap();
        let times = carry
            .take_up(0, rest, hands, span, (ground, rest.0, inside), centred)
            .unwrap();
        assert_eq!(carry.held.is_none(), centred);
        // Precondition: the held outline where the take holds it begins in the leg.
        let (plan, _) = carry.load.as_held().unwrap();
        let (f, b) = carry.ends().unwrap().unwrap();
        assert_eq!(
            fixed.hits(&outline(f, b, &plan)),
            vec![leg],
            "the held outline begins in the leg"
        );
        Taken {
            tree,
            carry,
            activity,
            front,
            back,
            fixed,
            leg_ring,
            inside,
            ring,
            rest,
            times,
        }
    }

    /// [`taken`], then each tick of the lift's track, as long as the carriers stand, stepped: each sample written (how
    /// deep the frame is in the leg, µm), and the refusal that stopped it, if any.
    fn retake(toward: i64) -> (Vec<f64>, Option<&'static str>) {
        retake_as(toward, false)
    }

    /// [`retake`], held at its carriers' middle when `centred` ([`taken_as`]).
    fn retake_as(toward: i64, centred: bool) -> (Vec<f64>, Option<&'static str>) {
        let mut k = taken_as(toward, centred);
        let mut written = Vec::new();
        let mut t = k.times.0;
        while t < k.times.1 + 2 * TICK {
            t += TICK;
            if let Err(r) = k.carry.step(&mut k.tree, t, k.front, k.back, &k.fixed) {
                return (written, Some(r.name));
            }
            written.push(depth(&frame_ring(k.node(), k.inside), &k.leg_ring));
        }
        (written, None)
    }

    /// #6500: a write refused at its first step (its sample's commit refused, as a tree can refuse it) keeps what the
    /// load began in and how deep, as read before the check, exactly as one step that checks and writes always has;
    /// its track and its lift's track stay as they were, and no step waits. The next step goes on from there, never
    /// reading them again from where the carriers have it by then.
    #[test]
    fn a_write_refused_at_the_first_step_keeps_what_the_load_began_in() {
        let mut k = taken_as(0, false);
        assert!(
            k.carry.began_in.is_none(),
            "nothing read before its first step"
        );
        let (track, hoist) = (k.carry.track.clone(), k.carry.hoist);
        // What its first step reads: the held outline's ends now, and where the node is now (a lift's track's).
        let (plan, _) = k.carry.load.as_held().unwrap();
        let (f, b) = k.carry.ends().unwrap().unwrap();
        let boxes = k.fixed.hits(&outline(f, b, &plan));
        assert!(!boxes.is_empty(), "it begins in the leg");
        let was = hoist.filter(|h| h.phase == Phase::Lift).map_or_else(
            || (track.last().unwrap().1, track.last().unwrap().2),
            |h| h.at,
        );
        let deep: Vec<i64> = boxes
            .iter()
            .map(|q| depth_in(&k.fixed, &k.carry.load, was, q).unwrap())
            .collect();
        // A tree with no crew's node to write to: the sample's commit is refused.
        let (mut elsewhere, _, _, _) = with_carry(&testworld::generate(1, 40).unwrap().text, &[]);
        let t = k.times.0 + TICK;
        let refused = k
            .carry
            .step(&mut elsewhere, t, k.front, k.back, &k.fixed)
            .expect_err("the write is refused");
        println!("refused: {} ({})", refused.name, refused.detail);
        assert_eq!(k.carry.began_in, Some(boxes), "what it began in, as read");
        assert_eq!(k.carry.began_deep, deep, "how deep, as read");
        assert_eq!(k.carry.track, track);
        assert_eq!(k.carry.hoist, hoist);
        assert!(k.carry.staged.is_none());
        // The next step, a tick on, checks from what it began in and writes.
        k.carry
            .step(&mut k.tree, t + TICK, k.front, k.back, &k.fixed)
            .unwrap();
        assert_eq!(k.carry.track.len(), track.len() + 1);
    }

    /// Taken again with its carriers' middle 30 mm toward the leg: the frame never goes into the leg. Its lift goes
    /// straight up (#6152) and runs to its end.
    #[test]
    fn a_retake_set_down_within_5_mm_of_a_leg_never_puts_the_frame_in_it() {
        let (written, stopped) = retake(30_000);
        println!(
            "toward the leg: the frame's depth in the leg at each sample written, µm: {written:?}; {stopped:?}"
        );
        for (k, d) in written.iter().enumerate() {
            assert!(
                *d <= TOLERANCE,
                "sample {k}: the frame is {d:.0} µm into the leg: {written:?}"
            );
        }
        assert_eq!(stopped, None, "lifted straight up: {written:?}");
        assert!(written.len() >= 3, "the whole lift: {written:?}");
    }

    /// Taken again with its carriers off-centre, their middle 7.4 mm toward the leg (drifted, as under load): the lift
    /// goes straight up (#6152), never into the leg, and is not refused.
    #[test]
    fn a_retake_whose_carriers_drifted_toward_a_leg_is_not_refused() {
        let (written, stopped) = retake(7_400);
        println!("drifted: the frame's depth in the leg at each sample written, µm: {written:?}");
        assert_eq!(stopped, None, "{written:?}");
        assert!(written.len() >= 3, "the whole lift: {written:?}");
        assert!(written.iter().all(|d| *d == 0.0), "{written:?}");
    }

    /// The same drift with the frame held at its carriers' middle, as a lift or an unseat holds its load: it follows
    /// their middle 7.4 mm toward the leg, 2.8 mm into it, within [`CENTRED_SLACK`], and is not refused (#5733, #6152).
    #[test]
    fn a_centred_carry_whose_carriers_drifted_toward_a_leg_is_not_refused() {
        use super::super::CENTRED_SLACK;
        let (written, stopped) = retake_as(7_400, true);
        println!("centred: the frame's depth in the leg at each sample written, µm: {written:?}");
        assert_eq!(stopped, None, "{written:?}");
        assert!(written.len() >= 3, "the whole lift: {written:?}");
        let most = written.iter().copied().fold(0.0, f64::max);
        assert!(
            most > 2_000.0 && most <= CENTRED_SLACK as f64 + 100.0,
            "{written:?}"
        );
    }

    /// The most a footprint `a` is from `b`, corner for corner, µm.
    fn moved(a: &[[f64; 2]], b: &[[f64; 2]]) -> f64 {
        a.iter()
            .zip(b)
            .map(|(p, q)| (p[0] - q[0]).hypot(p[1] - q[1]))
            .fold(0.0, f64::max)
    }

    /// #6152 H1: a take lifts its part straight up from where it rests. Its carriers stand 30 mm off its middle, their
    /// line turned 1.633 degrees from it: at every sample of the take's track the frame's footprint is where it rested
    /// (to a micrometre or two of integer turns), neither slid nor turned, and it rises; its carriers reach.
    #[test]
    fn h1_a_take_lifts_its_part_straight_up_and_its_carriers_reach() {
        let mut k = taken(30_000);
        let rest = k.rest;
        let mut t = k.times.0;
        let mut rises = Vec::new();
        while t < k.times.1 + 2 * TICK {
            t += TICK;
            k.carry
                .step(&mut k.tree, t, k.front, k.back, &k.fixed)
                .unwrap();
            let (p, q) = k.node();
            let off = moved(&frame_ring((p, q), k.inside), &k.ring);
            assert!(off <= 3.0, "at {t}: the frame moved {off} µm on the plan");
            rises.push(p.y);
        }
        assert!(rises.len() >= 3, "{rises:?}");
        assert!(
            rises.windows(2).all(|w| w[1] >= w[0]),
            "it rises: {rises:?}"
        );
        assert_eq!(rises.last(), Some(&STAND_LIFT), "into its carriers' hands");
        let (p, _) = k.node();
        assert_eq!((p.x, p.z), (rest.0.x, rest.0.z), "where it rested");
        assert!(
            (p.z - (k.front.z + k.back.z) / 2).abs() >= 29_000,
            "held off its carriers' middle: {p:?}"
        );
    }

    /// #6152 H2: the carry keeps its offset through every step and the set-down. Once the frame is in its carriers'
    /// hands they walk 1 m along +x, each drifting up to 3 mm either way along and across their line at every tick: the
    /// frame's path is their common motion (their middle's), to a tenth of a millimetre, its turn within their line's,
    /// and it is never re-centred on them. Set down, it goes straight down from where it is held.
    #[test]
    fn h2_the_carry_keeps_its_offset_as_its_carriers_drift() {
        let mut k = taken(30_000);
        let open = Fixed::new(Vec::new());
        let mut t = k.times.0;
        while k.carry.lifting() {
            t += TICK;
            k.carry
                .step(&mut k.tree, t, k.front, k.back, &open)
                .unwrap();
        }
        let (start, turn) = k.node();
        let mid = |f: Vec3, b: Vec3| Vec3::new((f.x + b.x) / 2, 0, (f.z + b.z) / 2);
        let m0 = mid(k.front, k.back);
        let off = start.z - m0.z;
        assert!(off.abs() >= 29_000, "held 30 mm off their middle: {off}");
        let drift = [
            3_000, -3_000, 1_500, -2_000, 0, 2_500, -1_000, 3_000, -3_000, 2_000,
        ];
        let x = Vec3::new(1 << 20, 0, 0);
        // How far apart two turns' +x are on the plan, radians (small).
        let apart = |a: Quat, b: Quat| {
            let (u, v) = (a.rotate(x).unwrap(), b.rotate(x).unwrap());
            (u.x as f64 * v.z as f64 - u.z as f64 * v.x as f64) / 2f64.powi(40)
        };
        let (mut f, mut b) = (k.front, k.back);
        for s in 0..50 {
            t += TICK;
            let walk = 20_000 * (s + 1);
            let d = |n: usize| drift[(s as usize + n) % drift.len()];
            f = Vec3::new(k.front.x + walk + d(0), 0, k.front.z + d(3));
            b = Vec3::new(k.back.x + walk + d(5), 0, k.back.z + d(7));
            k.carry.step(&mut k.tree, t, f, b, &open).unwrap();
            let (p, q) = k.node();
            let m = mid(f, b);
            let (dx, dz) = (p.x - (start.x + m.x - m0.x), p.z - (start.z + m.z - m0.z));
            assert!(
                dx.abs() <= 100 && dz.abs() <= 100,
                "step {s}: {dx}, {dz} µm off its carriers' common motion"
            );
            assert!((p.z - m.z - off).abs() <= 100, "step {s}: never re-centred");
            // Its turn is its carriers' line's (a take holds it so), within 0.2 degrees of where it was.
            let line = super::super::yaw_toward([f.x - b.x, f.z - b.z]).unwrap();
            assert!(apart(line, q).abs() <= 0.000_1, "step {s}");
            assert!(apart(turn, q).abs() <= 0.003_5, "step {s}");
        }
        // Set down: from where it is held, straight down, to rest under it (not under its carriers' middle).
        let held = k.node();
        let ground = k.carry.ground;
        let transfer = replica::ids::Id::new(Scope([0x57; 16]), 9_999_999).unwrap();
        k.carry
            .set_down(&k.tree, t, ground, f, b, None, transfer)
            .unwrap();
        let h = k.carry.hoist.expect("a set-down's track");
        assert_eq!(h.from, held, "from where it is held");
        assert_eq!((h.to.0.x, h.to.0.z), (held.0.x, held.0.z), "straight down");
        assert!(
            (h.rest.1.x - held.0.x).abs() <= 2 && (h.rest.1.z - held.0.z).abs() <= 2,
            "to rest under it: {:?} under {:?}",
            h.rest,
            held
        );
    }

    /// Taken again with its carriers' middle 10 mm away from the leg: its held outline still begins in the leg's box,
    /// and the frame goes away from it; the lift runs to its end.
    #[test]
    fn a_retake_beside_a_leg_lifts_away_from_it() {
        let (written, stopped) = retake(-10_000);
        assert_eq!(stopped, None, "{written:?}");
        assert!(written.len() >= 12, "the whole lift: {written:?}");
        assert!(written.iter().all(|d| *d == 0.0), "{written:?}");
    }
}

#[test]
fn the_ends_choose_one_grip_height_in_either_order_without_changing_the_load_entry() {
    use super::{HEIGHT, Load};
    use replica::kinds::sizes::Build;
    let base = Load::board();
    let walk = Build::STANDARD;
    let hover = Build {
        hover_mm: 1450,
        ..walk
    };
    let stated = Build {
        grip_mm: Some(971),
        ..hover
    };
    for (a, b, expected) in [
        (walk, walk, HEIGHT),
        (hover, walk, 1_100_000),
        (hover, hover, 1_150_000),
        (stated, hover, 1_060_500),
        (
            Build {
                grip_mm: Some(1000),
                ..walk
            },
            walk,
            HEIGHT,
        ),
    ] {
        let load = base.for_ends([a, b]).unwrap();
        assert_eq!(load, base.for_ends([b, a]).unwrap());
        assert_eq!(load.grip, expected);
        assert_eq!(load.carried, expected);
        assert_eq!(load.reversed().unwrap().carried_at().unwrap(), expected);
    }
    for hover_mm in [1, 299, 300, i64::MAX] {
        let short = Build { hover_mm, ..walk };
        assert_eq!(
            base.for_ends([short, walk]).unwrap_err().name,
            "carry-grip-out-of-reach"
        );
    }
    assert_eq!(base.grip, HEIGHT);
    assert_eq!(base.carried, HEIGHT);
}

#[test]
fn recovery_uses_the_recorded_height_over_the_floor_to_find_what_the_load_rests_on() {
    use super::{Load, rest_top};
    let mut load = Load::board();
    load.half.y = 51_000;
    let top = 1_040_000;
    let fixed = Fixed::with_heights(
        vec![[
            [-100_000, -100_000],
            [100_000, -100_000],
            [100_000, 100_000],
            [-100_000, 100_000],
        ]],
        vec![[0, top]],
    );
    let node = (Vec3::ZERO, Quat::IDENTITY);
    let floor = 320_000;
    for (height, expected) in [
        (1_050_000, 0),
        (1_090_999, 0),
        (1_091_000, top),
        (1_150_000, top),
    ] {
        let recorded = load.at_height(floor + height, floor);
        assert_eq!(recorded.as_held().unwrap().1[0], height - 51_000);
        assert_eq!(rest_top(&fixed, &recorded, node, &[]).unwrap(), expected);
    }
}

/// What a load rests on is read where it is set down, never carried over from where its carry was before (#8741): a
/// crew that walked from one floor of a building to the next sets its load down by what lies on that floor. Two floors
/// 3 m apart share one frame, so nothing about the crew's shape changes on the way. The load is a sheet 2600 by 900 mm.
mod set_down_on_another_floor {
    use replica::ids::Id;
    use replica::pose::{Quat, Vec3};
    use replica::world_model::Audience;

    use super::super::{Carry, Fixed, Load, Quad};

    const UP: i64 = 3_000_000;
    const TOP: i64 = 300_000;

    /// A building of two floors: downstairs a box 0.2 m high at (-3, -3) m, upstairs one 0.3 m high at (3, 3) m.
    const TWO_FLOORS: &str = r#"{
      "format": "souls/import-eden/1",
      "kinds": [{"ref": "core-hall@1", "hash": "aa", "name": "core:hall", "form": "point"},
                {"ref": "core-crate@1", "hash": "ab", "name": "core:crate", "form": "point"}],
      "things": [
        {"id": "e_hall", "def": "core-hall@1", "ref": "core-hall@1", "parent": null, "pose": [0, 0, 0, 0],
         "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-hall",
         "floors": [{"level": 0, "y": 0, "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]},
                    {"level": 1, "y": 3000, "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]}],
         "rooms": [{"id": "low", "name": "Low", "floor": 0, "pose": [0, 0, 0, 0], "height": 2400,
                    "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]},
                   {"id": "high", "name": "High", "floor": 1, "pose": [0, 3000, 0, 0], "height": 2400,
                    "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]}]},
        {"id": "e_low", "def": "core-crate@1", "ref": "core-crate@1", "parent": "e_hall",
         "pose": [-3000, 0, -3000, 0], "world": [-3000, 0, -3000, 0], "scale_ppm": 1000000,
         "slot": {"room": "low"}, "name": "low-box", "solids": [[0, 0, 150, 150, 0, 0, 200, 0, 0]]},
        {"id": "e_high", "def": "core-crate@1", "ref": "core-crate@1", "parent": "e_hall",
         "pose": [3000, 0, 3000, 0], "world": [3000, 3000, 3000, 0], "scale_ppm": 1000000,
         "slot": {"room": "high"}, "name": "high-box", "solids": [[0, 0, 150, 150, 0, 0, 300, 0, 0]]}
      ],
      "doors": [],
      "places": [],
      "bake": {"things": 3},
      "byRef": {"core-hall@1": 1, "core-crate@1": 2}
    }"#;

    fn sheet() -> Load {
        Load {
            half: Vec3::new(1_300_000, 9_000, 450_000),
            above: 0,
            ..Load::board()
        }
    }

    /// The two ends of a crew about (x, z) on the floor `y` up, the front ahead along x.
    fn crew(x: i64, y: i64, z: i64) -> (Vec3, Vec3) {
        (
            Vec3::new(x + 1_000_000, y, z),
            Vec3::new(x - 1_000_000, y, z),
        )
    }

    /// A carry begun on the lower floor, held at (x, z) on it.
    fn begun(im: &import_eden::Import, x: i64, z: i64) -> Carry {
        let world = im.nodes["world"];
        let mut carry = Carry::new(
            world,
            Id::new(world.scope(), 999_999).unwrap(),
            im.nodes["e_hall/floor-0"],
            Audience::Everyone,
            super::header(world),
            im.rules.clone(),
        );
        carry.load = sheet();
        carry.span = 2_000_000;
        let (f, b) = crew(x, 0, z);
        let (p, q) = carry.node_at(f, b).unwrap();
        carry.track.push((0, p, q));
        carry
    }

    /// How far above its carriers' floor `carry`'s load rests, its crew walked to (x, z) on the floor `y` up (`node`)
    /// and setting it down there ([`Carry::set_down`], its track's end).
    fn rests(im: &import_eden::Import, carry: &mut Carry, node: &str, at: [i64; 3]) -> i64 {
        let [x, y, z] = at;
        let (f, b) = crew(x, y, z);
        let (p, q) = carry.node_at(f, b).unwrap();
        carry.track.push((1, p, q));
        let transfer = Id::new(im.nodes["world"].scope(), 999_998).unwrap();
        carry
            .set_down(&im.tree, 2, im.nodes[node], f, b, None, transfer)
            .unwrap();
        let (on, rest, _) = carry.hoist.take().expect("on its way down").rest;
        assert_eq!(on, im.nodes[node]);
        let floor = Vec3::new(p.x, p.y - carry.load.carried, p.z);
        rest.y - carry.load.resting(floor, q).unwrap().0.y
    }

    /// Never stopped on its way, set down on the next floor: on the top of the box there, on the floor clear of it, and
    /// on the floor over where a box stands on the floor below.
    #[test]
    fn a_load_never_stopped_rests_on_what_is_on_the_floor_it_is_set_down_on() {
        let im = import_eden::load(TWO_FLOORS).unwrap();
        for (at, up) in [
            ([3_000_000, UP, 3_000_000], TOP),
            ([-3_000_000, UP, 3_000_000], 0),
            ([-3_000_000, UP, -3_000_000], 0),
        ] {
            let mut carry = begun(&im, 0, 0);
            assert_eq!(
                rests(&im, &mut carry, "e_hall/floor-1", at),
                up,
                "set down at {at:?}"
            );
        }
    }

    /// Stopped by a wall over a box on the first floor, then carried on to the next: what it would have rested on
    /// where it stopped says nothing there.
    #[test]
    fn a_load_stopped_on_one_floor_rests_on_what_is_on_the_next() {
        let im = import_eden::load(TWO_FLOORS).unwrap();
        let square = |x: i64, z: i64, h: i64| -> Quad {
            [
                [x - h, z - h],
                [x + h, z - h],
                [x + h, z + h],
                [x - h, z + h],
            ]
        };
        for (at, up) in [
            ([3_000_000, UP, 3_000_000], TOP),
            ([-3_000_000, UP, 3_000_000], 0),
        ] {
            let mut carry = begun(&im, -3_000_000, -3_000_000);
            // The box under it, and a wall 200 mm ahead of it, met 600 mm on.
            let fixed = Fixed::with_heights(
                vec![
                    square(-3_000_000, -3_000_000, 150_000),
                    square(-1_300_000, -3_000_000, 200_000),
                ],
                vec![[0, 200_000], [0, 2_400_000]],
            );
            let (f, b) = crew(-2_400_000, 0, -3_000_000);
            let stopped = carry.stage(1, f, b, &fixed).unwrap_err();
            assert_eq!(stopped.name, "carry-load-blocked");
            assert_eq!(
                rests(&im, &mut carry, "e_hall/floor-1", at),
                up,
                "set down at {at:?}"
            );
        }
    }

    /// On one floor all along, upstairs: the box there is as high as it stands on that floor.
    #[test]
    fn a_box_is_as_high_as_it_stands_on_its_own_floor() {
        let im = import_eden::load(TWO_FLOORS).unwrap();
        for (node, at, up) in [
            ("e_hall/floor-0", [-3_000_000, 0, -3_000_000], 200_000),
            ("e_hall/floor-0", [3_000_000, 0, 3_000_000], 0),
            ("e_hall/floor-1", [3_000_000, UP, 3_000_000], TOP),
            ("e_hall/floor-1", [-3_000_000, UP, -3_000_000], 0),
        ] {
            let mut carry = begun(&im, 0, 0);
            carry.ground = im.nodes[node];
            assert_eq!(rests(&im, &mut carry, node, at), up, "{node} at {at:?}");
            let turned = carry.track.last().unwrap().2;
            assert_eq!(turned, Quat::IDENTITY, "its crew stands along x");
        }
    }
}

/// One reading of a floor's boxes for every check of a carry (#8766): each box is measured from the floor its
/// carriers stand on, never from its building's origin. On a building of two floors 3 m apart, each with a wall and a
/// low box of its own, the load a 2 m board: a wall stops a load on its own storey and on no other, for a step, for the
/// place beside and for the set-down; a crew that climbs from one storey to the next reads the boxes where it is; a
/// load found in a wall may come out of it and be set down.
mod on_its_own_floor {
    use std::collections::BTreeSet;

    use replica::ids::Id;
    use replica::pose::{Quat, Vec3};
    use replica::world_model::{Audience, plain};

    use super::super::{Carry, Fixed, Quad};
    use crate::ground::scene::{FLOOR, Scene, Terrain};

    const UP: i64 = 3_000_000;
    const M: i64 = 1_000_000;

    /// Downstairs: a box 0.2 m high at (-3, -3) m and a wall on x = 0 for z from -4.5 to -1.5 m. Upstairs: a box 0.3 m
    /// high at (3, 3) m and a wall on x = 0 for z from 1.5 to 4.5 m. Both walls 2.4 m high and 0.2 m thick.
    const TWO_FLOORS: &str = r#"{
      "format": "souls/import-eden/1",
      "kinds": [{"ref": "core-hall@1", "hash": "aa", "name": "core:hall", "form": "point"},
                {"ref": "core-crate@1", "hash": "ab", "name": "core:crate", "form": "point"}],
      "things": [
        {"id": "e_hall", "def": "core-hall@1", "ref": "core-hall@1", "parent": null, "pose": [0, 0, 0, 0],
         "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-hall",
         "floors": [{"level": 0, "y": 0, "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]},
                    {"level": 1, "y": 3000, "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]}],
         "rooms": [{"id": "low", "name": "Low", "floor": 0, "pose": [0, 0, 0, 0], "height": 2400,
                    "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]},
                   {"id": "high", "name": "High", "floor": 1, "pose": [0, 3000, 0, 0], "height": 2400,
                    "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]}]},
        {"id": "e_low", "def": "core-crate@1", "ref": "core-crate@1", "parent": "e_hall",
         "pose": [-3000, 0, -3000, 0], "world": [-3000, 0, -3000, 0], "scale_ppm": 1000000,
         "slot": {"room": "low"}, "name": "low-box", "solids": [[0, 0, 150, 150, 0, 0, 200, 0, 0]]},
        {"id": "e_high", "def": "core-crate@1", "ref": "core-crate@1", "parent": "e_hall",
         "pose": [3000, 0, 3000, 0], "world": [3000, 3000, 3000, 0], "scale_ppm": 1000000,
         "slot": {"room": "high"}, "name": "high-box", "solids": [[0, 0, 150, 150, 0, 0, 300, 0, 0]]},
        {"id": "e_wall_low", "def": "core-crate@1", "ref": "core-crate@1", "parent": "e_hall",
         "pose": [0, 0, -3000, 0], "world": [0, 0, -3000, 0], "scale_ppm": 1000000,
         "slot": {"room": "low"}, "name": "low-wall", "solids": [[0, 0, 100, 1500, 0, 0, 2400, 0, 0]]},
        {"id": "e_wall_high", "def": "core-crate@1", "ref": "core-crate@1", "parent": "e_hall",
         "pose": [0, 0, 3000, 0], "world": [0, 3000, 3000, 0], "scale_ppm": 1000000,
         "slot": {"room": "high"}, "name": "high-wall", "solids": [[0, 0, 100, 1500, 0, 0, 2400, 0, 0]]}
      ],
      "doors": [],
      "places": [],
      "bake": {"things": 5},
      "byRef": {"core-hall@1": 1, "core-crate@1": 4}
    }"#;

    const LOW: &str = "e_hall/floor-0";
    const HIGH: &str = "e_hall/floor-1";

    /// The two ends of a crew about (x, z) with its feet `y` up, its line along x (`along`) or along z.
    fn crew(along: bool, x: i64, y: i64, z: i64) -> (Vec3, Vec3) {
        match along {
            true => (Vec3::new(x + M, y, z), Vec3::new(x - M, y, z)),
            false => (Vec3::new(x, y, z + M), Vec3::new(x, y, z - M)),
        }
    }

    /// A carry of the 2 m board whose ground is `ground`, held about (x, z) by a crew whose feet are `y` up.
    fn held(im: &import_eden::Import, ground: &str, along: bool, at: [i64; 3]) -> Carry {
        let world = im.nodes["world"];
        let mut carry = Carry::new(
            world,
            Id::new(world.scope(), 999_999).unwrap(),
            im.nodes[ground],
            Audience::Everyone,
            super::header(world),
            im.rules.clone(),
        );
        carry.span = 2 * M;
        let (f, b) = crew(along, at[0], at[1], at[2]);
        let (p, q) = carry.node_at(f, b).unwrap();
        carry.track.push((0, p, q));
        carry
    }

    /// What a step of `carry` to a crew about (x, z) with its feet `y` up answers: nothing, or its refusal's name.
    fn step(carry: &mut Carry, fixed: &Fixed, along: bool, at: [i64; 3]) -> Option<String> {
        let (f, b) = crew(along, at[0], at[1], at[2]);
        let r = carry
            .stage(1, f, b, fixed)
            .err()
            .map(|r| r.name.to_string());
        if r.is_none() {
            let node = carry.staged.take().expect("a staged step").node;
            carry.track.push((1, node.0, node.1));
        }
        r
    }

    const BLOCKED: &str = "carry-load-blocked";

    /// A load carried into a wall is refused on the wall's own storey, and passes where a wall stands on the other:
    /// alike for a carry whose ground is the storey it is on, and for one begun on the other storey, whose ground's
    /// reading the engine keeps giving it. On main the upper storey answered the opposite, both ways.
    #[test]
    fn a_wall_stops_a_load_on_its_own_storey_and_on_no_other() {
        let im = import_eden::load(TWO_FLOORS).unwrap();
        for (ground, y, z, stopped) in [
            (LOW, 0, -3 * M, true),
            (LOW, 0, 3 * M, false),
            (HIGH, UP, 3 * M, true),
            (HIGH, UP, -3 * M, false),
            // Its ground the other storey's.
            (LOW, UP, 3 * M, true),
            (LOW, UP, -3 * M, false),
            (HIGH, 0, -3 * M, true),
            (HIGH, 0, 3 * M, false),
        ] {
            let fixed = Fixed::of(&im.tree, im.nodes[ground]).unwrap();
            // Its front end 0.6 m short of the wall's plan, then on it.
            let mut carry = held(&im, ground, true, [-1_600_000, y, z]);
            let answer = step(&mut carry, &fixed, true, [-M, y, z]);
            assert_eq!(
                answer.as_deref(),
                stopped.then_some(BLOCKED),
                "ground {ground}, feet {y} up, z {z}"
            );
        }
    }

    /// A floor's reading is measured from its own surface: upstairs the wall and the box there stand from 0, and what
    /// stands downstairs is not among its outlines; downstairs as ever. Read from the other storey's height each is
    /// the other's.
    #[test]
    fn a_floors_boxes_are_measured_from_its_own_surface() {
        let im = import_eden::load(TWO_FLOORS).unwrap();
        let spans = |f: &Fixed| -> BTreeSet<(i64, [i64; 2])> {
            f.quads
                .iter()
                .zip(&f.heights)
                .map(|(q, h)| (q[0][1], *h))
                .collect()
        };
        let low = Fixed::of(&im.tree, im.nodes[LOW]).unwrap();
        let high = Fixed::of(&im.tree, im.nodes[HIGH]).unwrap();
        assert_eq!((low.level(), high.level()), (Some(0), Some(UP)));
        // Downstairs: its own two from 0, and the two upstairs 3 m up (as main read them).
        let want_low = BTreeSet::from([
            (-3_150_000, [0, 200_000]),
            (-4_500_000, [0, 2_400_000]),
            (2_850_000, [UP, UP + 300_000]),
            (1_500_000, [UP, UP + 2_400_000]),
        ]);
        assert_eq!(spans(&low), want_low);
        // Upstairs: its own two from 0; those downstairs do not rise above it.
        let want_high = BTreeSet::from([(2_850_000, [0, 300_000]), (1_500_000, [0, 2_400_000])]);
        assert_eq!(spans(&high), want_high);
        // Each read from the other's height is the other's reading, and from its own height itself.
        assert_eq!(spans(&low.seen_from(UP)), want_high);
        assert_eq!(spans(&high.seen_from(0)), want_low);
        assert_eq!(*low.seen_from(UP), high);
        assert_eq!(*high.seen_from(0), low);
        assert!(matches!(low.seen_from(0), std::borrow::Cow::Borrowed(_)));
        // More outlines on it are read from another height with its own.
        let more: Quad = [[0, 0], [M, 0], [M, M], [0, M]];
        let with = high.with(&[more], &[[100_000, 200_000]]);
        assert_eq!(with.level(), Some(UP));
        assert!(spans(&with.seen_from(0)).contains(&(0, [UP + 100_000, UP + 200_000])));
    }

    /// A crew climbs from the lower storey to the upper with its load, its ground the lower storey's all the way and
    /// its two carriers on different heights as it climbs (the front 0.3 m above the back): no step up the clear way
    /// is refused, and upstairs the wall there stops it, the place over the wall downstairs does not, and its
    /// set-down rests it on the box upstairs. Part of the way up, its feet 1.2 m up, the load (carried 1.05 m above
    /// them) is still below the top of the wall downstairs (2.4 m): there it really meets that wall, and is refused.
    #[test]
    fn a_crew_that_climbs_to_the_next_storey_reads_the_boxes_where_it_is() {
        let im = import_eden::load(TWO_FLOORS).unwrap();
        let fixed = Fixed::of(&im.tree, im.nodes[LOW]).unwrap();
        let climb = |carry: &mut Carry, to: i64| {
            // Along z = 0, clear of every box on both storeys: 0.3 m forward and 0.3 m up at each step.
            let mut y = 0;
            let mut x = -5 * M;
            while y < to {
                (x, y) = (x + 300_000, y + 300_000);
                let (f, b) = (Vec3::new(x + M, y, 0), Vec3::new(x - M, y - 300_000, 0));
                let r = carry.stage(1, f, b, &fixed);
                assert!(
                    r.is_ok(),
                    "climbing, feet {y} up: {:?}",
                    r.err().map(|r| r.name)
                );
                let node = carry.staged.take().unwrap().node;
                carry.track.push((1, node.0, node.1));
            }
            (x, y)
        };
        // To the upper storey, then level on it.
        let mut carry = held(&im, LOW, true, [-5 * M, 0, 0]);
        let (x, y) = climb(&mut carry, UP);
        assert_eq!((x, y), (-2 * M, UP));
        assert_eq!(step(&mut carry, &fixed, true, [x, UP, 0]), None);
        // Over the wall downstairs: clear upstairs.
        let mut over = carry.planning_copy();
        assert_eq!(step(&mut over, &fixed, true, [-1_600_000, UP, -M]), None);
        assert_eq!(
            step(&mut over, &fixed, true, [-1_600_000, UP, -3 * M]),
            None
        );
        assert_eq!(step(&mut over, &fixed, true, [-M, UP, -3 * M]), None);
        // Into the wall upstairs: stopped.
        let mut into = carry.planning_copy();
        assert_eq!(step(&mut into, &fixed, true, [-1_600_000, UP, M]), None);
        assert_eq!(step(&mut into, &fixed, true, [-1_600_000, UP, 3 * M]), None);
        assert_eq!(
            step(&mut into, &fixed, true, [-M, UP, 3 * M]).as_deref(),
            Some(BLOCKED)
        );
        // Set down over the box upstairs, on the node its carriers stand on and on its own ground alike: on its top.
        for node in [HIGH, LOW] {
            let mut down = held(&im, LOW, true, [3 * M, UP, 3 * M]);
            let (f, b) = crew(true, 3 * M, UP, 3 * M);
            let transfer = Id::new(im.nodes["world"].scope(), 999_998).unwrap();
            down.set_down(&im.tree, 2, im.nodes[node], f, b, None, transfer)
                .unwrap();
            let (_, rest, _) = down.hoist.take().expect("on its way down").rest;
            let (at, q): (Vec3, Quat) = (down.track[0].1, down.track[0].2);
            let floor = Vec3::new(at.x, at.y - down.load.carried, at.z);
            assert_eq!(
                rest.y - down.load.resting(floor, q).unwrap().0.y,
                300_000,
                "on {node}"
            );
        }
        // Part of the way up (feet 1.2 m), into the plan of the wall downstairs: its top is above the load.
        let mut half = held(&im, LOW, true, [-5 * M, 0, 0]);
        let (x, y) = climb(&mut half, 1_200_000);
        assert_eq!(y, 1_200_000);
        assert_eq!(step(&mut half, &fixed, true, [x, y, 0]), None);
        assert_eq!(step(&mut half, &fixed, true, [-1_600_000, y, -M]), None);
        assert_eq!(step(&mut half, &fixed, true, [-1_600_000, y, -3 * M]), None);
        assert_eq!(
            step(&mut half, &fixed, true, [-M, y, -3 * M]).as_deref(),
            Some(BLOCKED)
        );
    }

    /// The place beside a carry broken off upstairs: straight across where a wall stands downstairs, and nowhere
    /// across the wall upstairs; alike whichever storey is the carry's ground. Only places 0.6 m or more toward +x are
    /// let rest, so every one lies across the wall's plan.
    #[test]
    fn the_place_beside_reads_the_storey_its_carriers_stand_on() {
        let im = import_eden::load(TWO_FLOORS).unwrap();
        for ground in [HIGH, LOW] {
            let fixed = Fixed::of(&im.tree, im.nodes[ground]).unwrap();
            for (z, across) in [(-3 * M, true), (3 * M, false)] {
                // Its line along z, 0.6 m short of the wall's plan.
                let carry = held(&im, ground, false, [-600_000, UP, z]);
                let found = carry
                    .clear_asides(
                        None,
                        &fixed,
                        |_| BTreeSet::new(),
                        |_, band| {
                            assert_eq!(
                                band[0], UP,
                                "it would rest on the floor its carriers stand on"
                            );
                            true
                        },
                        1_000,
                    )
                    .unwrap();
                let over: Vec<_> = found.iter().filter(|d| d[0] >= 600_000).collect();
                assert_eq!(
                    !over.is_empty(),
                    across,
                    "ground {ground}, z {z}: {found:?}"
                );
            }
        }
    }

    /// A carry that stands in a wall (main let one through upstairs; the world then restarted, or the carry is found
    /// there): its first step reads what it stands in, so it may come out of the wall and never go deeper, and it may
    /// be set down where it is.
    #[test]
    fn a_load_found_in_a_wall_comes_out_and_sets_down() {
        let im = import_eden::load(TWO_FLOORS).unwrap();
        let fixed = Fixed::of(&im.tree, im.nodes[HIGH]).unwrap();
        // Its front end 0.4 m past the wall's near face.
        let at = [-700_000, UP, 3 * M];
        let mut deeper = held(&im, HIGH, true, at);
        assert_eq!(
            step(&mut deeper, &fixed, true, [-400_000, UP, 3 * M]).as_deref(),
            Some(BLOCKED)
        );
        let mut out = held(&im, HIGH, true, at);
        assert_eq!(step(&mut out, &fixed, true, [-M, UP, 3 * M]), None);
        assert_eq!(step(&mut out, &fixed, true, [-1_600_000, UP, 3 * M]), None);
        // Clear of it, the wall stops it again.
        assert_eq!(
            step(&mut out, &fixed, true, [-M, UP, 3 * M]).as_deref(),
            Some(BLOCKED)
        );
        let mut down = held(&im, HIGH, true, at);
        let (f, b) = crew(true, at[0], at[1], at[2]);
        let transfer = Id::new(im.nodes["world"].scope(), 999_998).unwrap();
        down.set_down(&im.tree, 2, im.nodes[HIGH], f, b, None, transfer)
            .expect("set down where it stands");
    }

    /// The ground storey and the open ground answer as before (#8766 decided: ground-floor answers do not change):
    /// over the generated test worlds, every floor whose own surface is at its building's origin reads exactly what the
    /// reading before read (each box from the ground under it by [`Terrain::ground`], those that rise above it), and
    /// the open ground's reading has no level and is itself from any height.
    #[test]
    fn the_ground_storey_and_the_open_ground_read_as_before() {
        let (mut floors, mut boxes, mut other) = (0, 0, 0);
        for (seed, n) in [(1, 40), (2, 120), (7, 300)] {
            let w = testworld::generate(seed, n).unwrap();
            let im = import_eden::load(&w.text).unwrap();
            let tree = &im.tree;
            let open = Fixed::of(tree, im.nodes["ground"]).unwrap();
            assert_eq!(open.level(), None);
            assert!(!open.quads.is_empty());
            assert_eq!(*open.seen_from(UP), open);
            for id in im.nodes.values() {
                let h = tree.handle(*id).unwrap();
                if plain(tree.node(h).unwrap().kind().as_str()) != FLOOR {
                    continue;
                }
                let Ok(scene) = Scene::of(tree, *id) else {
                    continue;
                };
                let new = Fixed::of(tree, *id).unwrap();
                if new.level() != Some(0) {
                    other += 1;
                    continue;
                }
                let t = scene.terrain.as_ref();
                let (mut quads, mut heights) = (Vec::new(), Vec::new());
                for s in &scene.solids {
                    let c = s
                        .ring
                        .iter()
                        .fold([0, 0], |a, p| [a[0] + p[0] / 4, a[1] + p[1] / 4]);
                    let g = Terrain::ground(t, c[0], c[1], s.y0);
                    if s.y1 > g {
                        quads.push(s.ring);
                        heights.push([s.y0 - g, s.y1 - g]);
                    }
                }
                assert_eq!(
                    (&new.quads, &new.heights),
                    (&quads, &heights),
                    "floor {id:?}"
                );
                floors += 1;
                boxes += quads.len();
            }
        }
        println!(
            "#8766 ground storeys compared: {floors} floors, {boxes} boxes; floors off their origin: {other}"
        );
        assert!(floors > 0 && boxes > 0);
    }
}
