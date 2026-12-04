//! `carry:turn` (#5067, Gene's "orienting"): a crew turns the load it carries about its middle, on open ground.
//!
//! - **The ask.** Any member asks, the crew's activity as the target, parameter 3 the load's heading wanted on the plan
//!   (`[x, z]`, from its back toward its front: the field a front's walk names its heading in). A carry on a lift's or
//!   a set-down's track, or broken off, is refused by name.
//! - **The turn.** The shorter way round, at most [`RATE`] a tick (30 degrees a second), so in whole ticks. Each
//!   carrier, the front, the back and every side, is walked by the world round the load's middle on its own arc, a
//!   point every tick, at the pace that has it there when the turn ends: they keep their places at their grips. The
//!   carry's own step puts the load between its front and its back each tick, so the load turns with them, one motion
//!   sample a tick, and goes on at its new heading.
//! - **Refused before anything moves** (`carry-turn-blocked`): when the load, as it is held, would meet fixed
//!   geometry at any tick of the turn (naming where), or a carrier's arc would take its body into it (naming it).
//! - **Words.** `souls:carry-track` `souls:turn` with the turn's start and end.

use replica::effects::{Actor, Cause};
use replica::ids::Id;
use replica::pose::{Quat, Vec3};
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::show;
use sim::activity::carry::{Fixed, HOIST_TICK, outline};
use sim::controller::{Controller, Track};

use super::{Act, Engine, R, refusal, stands};

/// Half the side of the square a carrier's body takes on the plan, µm: its radius (0.28 m).
const BODY_HALF: i64 = 280_000;

/// How far a carried load turns in one tick at most, millidegrees: 30 degrees a second at 20 ticks a second.
pub const RATE: i64 = 1_500;

/// The yaw of `d` on the plan, millidegrees in `[0, 360000)`, as `Quat::from_yaw_mdeg` turns +x: the nearest whole
/// one, found by a search (no floating point).
fn yaw_of(d: [i64; 2]) -> R<i64> {
    let pose = |e| refusal("part-pose", format!("{e:?}"));
    let dot = |m: i64| -> R<i128> {
        let v = Quat::from_yaw_mdeg(m)
            .and_then(|q| q.rotate(Vec3::new(1 << 20, 0, 0)))
            .map_err(pose)?;
        Ok(i128::from(v.x) * i128::from(d[0]) + i128::from(v.z) * i128::from(d[1]))
    };
    let mut best = (0, i128::MIN);
    for step in [1_000, 10, 1] {
        let (lo, hi) = if step == 1_000 {
            (0, 359_999)
        } else {
            (best.0 - step * 100, best.0 + step * 100)
        };
        let mut m = lo;
        while m <= hi {
            let d = dot(m)?;
            if d > best.1 {
                best = (m, d);
            }
            m += step;
        }
    }
    Ok(best.0.rem_euclid(360_000))
}

/// `p` turned `mdeg` about `mid` on the plan.
fn turned(p: Vec3, mid: Vec3, mdeg: i64) -> R<Vec3> {
    let v = Quat::from_yaw_mdeg(mdeg)
        .and_then(|q| q.rotate(Vec3::new(p.x - mid.x, 0, p.z - mid.z)))
        .map_err(|e| refusal("part-pose", format!("{e:?}")))?;
    Ok(Vec3::new(mid.x + v.x, p.y, mid.z + v.z))
}

impl Engine {
    /// The act `carry:turn` on `tree`. See the module's notes.
    pub(super) fn turn_act(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        a: &Act,
        now: Micros,
    ) -> R<()> {
        let activity = a
            .target
            .ok_or_else(|| refusal("carry-needs-an-activity", "a target node"))?;
        let members: Vec<Id> = self
            .activities
            .members(activity)
            .ok_or_else(|| refusal("activity-missing", show(activity)))?
            .iter()
            .map(|m| m.body)
            .collect();
        if !members.contains(&a.body) {
            return Err(refusal("not-a-member", show(a.body)));
        }
        let carry = self
            .carries
            .get(&activity)
            .ok_or_else(|| refusal("carry-not-lifted", show(activity)))?;
        if carry.lifting() {
            return Err(refusal("carry-lifting", show(activity)));
        }
        if carry.lowering() {
            return Err(refusal("carry-setting-down", show(activity)));
        }
        let want = match super::param_point(&a.params, 3, "carry-turn-heading")? {
            Some(v) if v.x != 0 || v.z != 0 => [v.x, v.z],
            _ => {
                return Err(refusal(
                    "carry-turn-heading",
                    "parameter 3: a heading [x, z]",
                ));
            }
        };
        let (front, back) = carry
            .ends()?
            .ok_or_else(|| refusal("carry-not-lifted", show(activity)))?;
        let mid = carry
            .track
            .last()
            .map(|(_, p, _)| *p)
            .ok_or_else(|| refusal("carry-not-lifted", show(activity)))?;
        let mid = Vec3::new(mid.x, 0, mid.z);
        let now_yaw = yaw_of([front[0] - back[0], front[1] - back[1]])?;
        let mut turn = (yaw_of(want)? - now_yaw).rem_euclid(360_000);
        if turn > 180_000 {
            turn -= 360_000;
        }
        let turn = turn.clamp(-179_000, 179_000);
        let mut ticks = (turn.abs() + RATE - 1) / RATE;
        if ticks == 0 {
            return Ok(());
        }
        // No carrier is walked round faster than a walk (review of #5268): a long load turns slower. Its arc is at most
        // its radius times the turn, in radians (π/180000 a millidegree, as 1745/10^8).
        let radius = members
            .iter()
            .filter_map(|b| stands(c, *b).ok())
            .map(|(_, f)| (i128::from(f.x - mid.x).pow(2) + i128::from(f.z - mid.z).pow(2)).isqrt())
            .max()
            .unwrap_or(0);
        let arc = radius * i128::from(turn.abs()) * 1745 / 100_000_000;
        let fastest = i128::from(crate::bodies::WALK) * i128::from(HOIST_TICK) / 1_000_000;
        ticks = ticks.max(i64::try_from((arc + fastest - 1) / fastest.max(1)).unwrap_or(ticks));
        let ground = carry.ground;
        // A crew still walking (its front's walk, a carrier's own) turns once it stands (review of #5268): the world
        // never walks a body round while its own walk would take it on after.
        if let Some(b) = members
            .iter()
            .find(|b| c.body(**b).is_some_and(|m| m.linear != Vec3::ZERO) || c.carried(**b))
        {
            return Err(refusal(
                "carry-turn-walking",
                format!(
                    "{} is walking; next: turn it once the crew stands",
                    show(*b)
                ),
            ));
        }
        // The load as it is held, at every tick of the turn, against its ground's fixed geometry.
        let fixed = Fixed::of(tree, ground).map_err(|e| refusal("carry-geometry", e))?;
        let (plan, band) = carry.load.as_held()?;
        let (f0, b0) = (
            Vec3::new(front[0], 0, front[1]),
            Vec3::new(back[0], 0, back[1]),
        );
        let start = fixed.hits(&outline(front, back, &plan));
        for k in 1..=ticks {
            let m = turn * k / ticks;
            let (f, b) = (turned(f0, mid, m)?, turned(b0, mid, m)?);
            let q = outline([f.x, f.z], [b.x, b.z], &plan);
            if let Some(hit) = fixed.hit_but(&q, band, &start) {
                return Err(refusal(
                    "carry-turn-blocked",
                    format!(
                        "turned {} degrees of {}, the load meets the box at ({}, {}) mm; next: carry it to open ground, \
                         then turn it",
                        m / 1000,
                        turn / 1000,
                        hit[0][0] / 1000,
                        hit[0][1] / 1000
                    ),
                ));
            }
        }
        // Each carrier's arc, a point a tick, over ground its body stands on.
        let span = ticks * HOIST_TICK;
        let mut walks = Vec::new();
        for body in &members {
            let (on, feet) = stands(c, *body)?;
            if on != ground || c.carried(*body) {
                return Err(refusal(
                    "carry-turn-blocked",
                    format!("{} does not stand on the crew's ground", show(*body)),
                ));
            }
            let mut line = Vec::new();
            let mut last = feet;
            let mut far = 0i128;
            for k in 1..=ticks {
                let p = turned(feet, mid, turn * k / ticks)?;
                // Its body's footprint against the ground's fixed geometry as the tree has it now: the load it carries
                // is not on the ground, though the walkers' map may still hold where it lay until it is rebuilt.
                let r = BODY_HALF;
                let foot = [
                    [p.x - r, p.z - r],
                    [p.x + r, p.z - r],
                    [p.x + r, p.z + r],
                    [p.x - r, p.z + r],
                ];
                if fixed.hit(&foot).is_some() {
                    return Err(refusal(
                        "carry-turn-blocked",
                        format!(
                            "{}'s way round the load, at ({}, {}) mm, meets something; next: carry it to open \
                             ground, then turn it",
                            show(*body),
                            p.x / 1000,
                            p.z / 1000
                        ),
                    ));
                }
                far += (i128::from(p.x - last.x).pow(2) + i128::from(p.z - last.z).pow(2)).isqrt();
                last = p;
                line.push(p);
            }
            let speed = i64::try_from(far * 1_000_000 / i128::from(span))
                .unwrap_or(1)
                .max(1);
            walks.push((*body, line, speed));
        }
        // A walk the front led is over: the world walks every carrier now.
        self.led.remove(&activity);
        for (body, line, speed) in walks {
            let track = Track {
                link: None,
                line,
                speed,
                to: ground,
                arrive: None,
                hold: false,
            };
            if let Err(e) = c.carry_on(body, track) {
                eprintln!("worldd: {} was not walked round its load: {e}", show(body));
            }
        }
        let word = (now, Actor::Soul(a.soul), Cause::Intent(a.id));
        self.activities.next = tree.next();
        let load = self
            .carries
            .get(&activity)
            .map(|c| c.board)
            .unwrap_or(activity);
        if let Err(e) = self.activities.carry_track(
            tree,
            activity,
            load,
            "souls:turn",
            (now, now + span),
            None,
            word,
        ) {
            eprintln!("worldd: a turn's track was not said: {e}");
        }
        self.collect(Some((a.id, a.soul)));
        Ok(())
    }
}

#[cfg(test)]
mod admission_tests {
    use super::*;
    use replica::activity::ActivityKind;
    use replica::bodies::{Class, Family, Resource};
    use replica::effects::{
        Body, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, schema_hash,
    };
    use replica::encode::{Name, Value, encode};
    use replica::ids::{Hash, Minter, Purpose, Scope};
    use replica::pose::{Frame, Pose, Support};
    use replica::world_model::{Audience, Kind};
    use sim::activity::{
        Ask,
        carry::{
            Carry,
            grips::{Hold, Holds},
        },
    };
    use sim::ground::Piece;
    use sim::mover::Surface;
    use std::collections::BTreeMap;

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

    fn fixture(stranger: Option<Vec3>, reach: i64) -> (Engine, Tree, Controller, Act) {
        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let (mut tree, mut rules, ground, root) =
            (im.tree, im.rules, im.nodes["ground"], im.nodes["world"]);
        let mut mint = Minter::new(Scope([0x71; 16]));
        let bodies: Vec<_> = (0..3).map(|_| mint.mint().unwrap()).collect();
        let souls: Vec<_> = (0..3).map(|_| mint.mint().unwrap()).collect();
        let board = mint.mint().unwrap();
        let gk = tree
            .node(tree.handle(ground).unwrap())
            .unwrap()
            .kind()
            .as_str()
            .to_owned();
        rules
            .kinds
            .get_mut(&gk)
            .unwrap()
            .children
            .extend([ACTIVITY, BOARD, WALKER].map(|k| k.split('@').next().unwrap().to_owned()));
        let kind = |owner: &str| Kind {
            owner: owner.into(),
            children: Default::default(),
            slots: BTreeMap::new(),
            hands: None,
            fields: Default::default(),
        };
        let mut activity = kind("activity");
        activity
            .slots
            .insert(sim::activity::carry::SLOT, ["thing".to_owned()].into());
        rules.kinds.insert(ACTIVITY.into(), activity);
        rules.kinds.insert(BOARD.into(), kind("thing"));
        rules.kinds.insert(WALKER.into(), kind("family"));
        rules.souls.extend(souls.iter().copied());
        let header = header(root);
        let feet = [
            Vec3::new(1_500_000, 0, 0),
            Vec3::new(-1_500_000, 0, 0),
            stranger.unwrap_or(Vec3::new(8_000_000, 0, 0)),
        ];
        let pose = |at| Pose {
            frame: Frame {
                node: ground,
                slot: None,
            },
            position: at,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: ground,
                height: 0,
            },
        };
        let creates = bodies
            .iter()
            .zip(feet)
            .map(|(b, at)| (*b, WALKER, at))
            .chain([(board, BOARD, Vec3::ZERO)])
            .map(|(node, kind, at)| ChangeRec {
                change: Change::Create {
                    node,
                    kind: n(kind),
                    pose: pose(at),
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                },
                rest: Rest::new(),
            })
            .collect();
        let e = Effect {
            envelope: Envelope {
                sequence: tree.next(),
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: ground,
            },
            body: Body::Changes(creates),
            events: None,
            rest: Rest::new(),
        };
        tree.commit(&header, &part(&header, &[e]), &rules).unwrap();
        let corners = vec![
            [-20_000, 0, -20_000],
            [20_000, 0, -20_000],
            [20_000, 0, 20_000],
            [-20_000, 0, 20_000],
        ];
        let floor = Surface::new(
            ground,
            vec![Piece {
                outline: vec![corners.clone()],
                vertices: corners,
                triangles: vec![[0, 2, 1], [0, 3, 2]],
                ground: sim::gaits::Ground::Dry,
            }],
        );
        let mut c = Controller::new();
        for (b, at) in bodies.iter().zip(feet) {
            c.add(
                humanoid(),
                floor.place(*b, pose(at).frame, at, Quat::IDENTITY).unwrap(),
            )
            .unwrap();
        }
        let mut engine = Engine::new(
            header.clone(),
            rules.clone(),
            vec![carry_kind()],
            Scope([0x72; 16]),
        );
        let ask = |who: usize, intent| Ask {
            soul: souls[who],
            intent,
            at: 0,
        };
        engine.activities.next = tree.next();
        let a = engine
            .activities
            .propose(
                &mut tree,
                &mut mint,
                ask(0, mint_id(100)),
                &n(ACTIVITY),
                ground,
            )
            .unwrap();
        for (who, role) in ["souls:carry-front", "souls:carry-back"].iter().enumerate() {
            engine
                .activities
                .join(
                    &mut tree,
                    &mut mint,
                    &mut c,
                    ask(who, mint_id(101 + who as u64)),
                    bodies[who],
                    a,
                    &n(role),
                    1,
                )
                .unwrap();
        }
        let mut carry = Carry::new(a, board, ground, Audience::Everyone, header, rules);
        carry
            .lift(
                &mut tree,
                0,
                feet[0],
                feet[1],
                (Vec3::ZERO, Quat::IDENTITY),
                mint.mint().unwrap(),
            )
            .unwrap();
        carry
            .step(&mut tree, 5_000_000, feet[0], feet[1], &Fixed::new(vec![]))
            .unwrap();
        let held = carry.load.held().unwrap();
        let holds = Holds {
            load: board,
            phase: sim::activity::carry::grips::CARRY.into(),
            since: 0,
            until: None,
            holds: bodies[..2]
                .iter()
                .zip([1, -1])
                .map(|(b, side)| {
                    let p = Vec3::new(side * (1_500_000 - reach), 0, 0);
                    assert_eq!(held.1, Quat::IDENTITY);
                    let p = p.minus(held.0).unwrap();
                    Hold {
                        body: *b,
                        grip: "end".into(),
                        at: p,
                        hands: [p, p],
                    }
                })
                .collect(),
        };
        engine.activities.next = tree.next();
        engine
            .activities
            .carry_grips(
                &mut tree,
                a,
                &holds,
                (5_000_000, Actor::World, Cause::World),
            )
            .unwrap();
        // The fixture has already applied its lift and settled sample to this tree.
        // Do not replay those setup parts when the real engine next ticks.
        carry.log.parts.clear();
        engine.carries.insert(a, carry);
        engine.out.clear();
        let act = Act {
            id: mint.mint().unwrap(),
            soul: souls[0],
            body: bodies[0],
            verb: super::super::Verb::Turn,
            target: Some(a),
            params: BTreeMap::from([(
                3,
                Value::Array(vec![Value::Uint(0), Value::Uint(0), Value::Uint(1_000_000)]),
            )]),
        };
        (engine, tree, c, act)
    }
    fn mint_id(n: u64) -> Id {
        Id::new(Scope([0x73; 16]), n).unwrap()
    }

    fn flush(e: &mut Engine, tree: &mut Tree) {
        for mut effect in std::mem::take(&mut e.out) {
            effect.envelope.sequence = tree.next();
            tree.apply(
                &e.header,
                &Part::of_effects(e.header.hash().to_bytes(), vec![effect]).unwrap(),
            )
            .unwrap();
        }
    }

    #[test]
    fn nonfinal_leave_during_actual_turn_releases_walking_without_losing_support() {
        use replica::bodies::{SkillShape, Want};
        use replica::pose::Mode;
        use sim::controller::Part as InputPart;
        use sim::links::Doors;
        use sim::slots::Slots;
        use sim::walk::town::Town;
        let (mut e, mut tree, mut c, turn) = fixture(None, 400_000);
        let activity = turn.target.unwrap();
        let ground = c.body(turn.body).unwrap().pose.frame.node;
        let town = Town::new(
            tree.frozen(),
            ground,
            Doors::new(e.header.clone(), e.rules.clone(), tree.next()),
        )
        .unwrap();
        let mut slots = Slots::new();
        e.activities.stream.clear();
        assert!(
            c.ids().all(|body| !c.carried(body)),
            "no fixture-installed track"
        );
        e.act(&tree, &mut c, &mut slots, &town, &turn, 5_000_000)
            .expect("actual clear Turn admitted");
        flush(&mut e, &mut tree);
        assert!(c.carried(turn.body));
        assert!(c.step(&town.surfaces, 1_000, 5_001_000).refused.is_empty());
        e.tick(&tree, &mut c, &mut slots, &town, 5_001_000);
        flush(&mut e, &mut tree);
        // Track's fields are private in BuildBasis; its existing debug snapshot lets this
        // diagnostic count the actual remaining vertices without a new controller API.
        let basis = format!("{:?}", c.build_basis(turn.body).unwrap());
        let line = basis
            .split("line: [")
            .nth(1)
            .unwrap()
            .split("], speed:")
            .next()
            .unwrap();
        let remaining = line.matches("Vec3 {").count();
        assert!(
            remaining >= 4,
            "actual multipoint Turn has at least four remaining vertices: {remaining}"
        );
        let before = c.body(turn.body).unwrap().pose;
        let on = &town.surfaces[&ground];
        let supported = on
            .place_built(
                turn.body,
                before.frame,
                before.position,
                before.orientation,
                c.build(turn.body).unwrap(),
            )
            .unwrap();
        assert_eq!(supported.pose, before, "current body is exactly supported");
        let holds = super::super::holds_on(&tree, activity).unwrap();
        assert_eq!(holds.holds.len(), 2);
        let partner = holds
            .holds
            .iter()
            .find(|h| h.body != turn.body)
            .unwrap()
            .body;
        let node = tree
            .node(tree.handle(activity).unwrap())
            .unwrap()
            .place()
            .unwrap();
        let reaches = e.reaches(&tree, &c, &slots, activity);
        assert_eq!(
            reaches.len(),
            2,
            "both current physical contacts are readable"
        );
        crate::assembly::out_of_reach(&reaches, (node.position, node.orientation)).unwrap();
        let load_before = tree.node(tree.handle(holds.load).unwrap()).unwrap().place();
        let leave = Act {
            id: mint_id(200),
            verb: super::super::Verb::Leave,
            params: BTreeMap::new(),
            ..turn.clone()
        };
        e.act(&tree, &mut c, &mut slots, &town, &leave, 5_001_001)
            .expect("nonfinal Leave accepted");
        flush(&mut e, &mut tree);
        assert_eq!(
            c.body(turn.body).unwrap().pose,
            before,
            "departure does not move or change support"
        );
        assert!(
            !e.activities
                .members(activity)
                .unwrap()
                .iter()
                .any(|m| m.body == turn.body)
        );
        let after_holds = super::super::holds_on(&tree, activity).unwrap();
        assert_eq!(after_holds.holds.len(), 1);
        assert_eq!(after_holds.holds[0].body, partner);
        assert_eq!(
            tree.node(tree.handle(holds.load).unwrap()).unwrap().place(),
            load_before,
            "load remains at its supported departure pose"
        );
        assert!(
            e.carries.get(&activity).is_some_and(Carry::lowering),
            "remaining holder supports safe lowering"
        );
        let was_carried = c.carried(turn.body);
        let driver = c
            .claim(
                turn.body,
                &SkillShape {
                    name: n("souls:walk"),
                    claims: vec![Want::All(Class::Locomotion)],
                    blocks: vec![],
                    cancelled_by: vec![],
                },
            )
            .unwrap();
        c.set(
            turn.body,
            driver,
            InputPart::Velocity(Vec3::new(400_000, 0, 0), Mode::Surface),
        )
        .unwrap();
        assert!(c.step(&town.surfaces, 50_000, 5_051_001).refused.is_empty());
        let after = c.body(turn.body).unwrap().pose;
        let walked = after.position.x > before.position.x && after.position.z == before.position.z;
        eprintln!(
            "real Turn departure: remaining_vertices={remaining}, still_carried={was_carried}, ordinary_walk={walked}, before={:?}, after={:?}",
            before.position, after.position
        );
        assert!(
            !was_carried && walked,
            "accepted nonfinal Leave must release its actual Turn track and allow ordinary Walk"
        );
    }
}
