use super::*;
use sim::{
    activity::carry::{
        self, Fixed, Load, grips,
        raise::{FOLLOW, Raise, Spec},
    },
    ground::scene::Solid,
};
use worldd::assembly::{self, Carrier, Crew, Stood};

fn signed(v: &Value) -> i64 {
    match v {
        Value::Uint(n) => *n as i64,
        Value::Nint(n) => -1 - (*n as i64),
        _ => panic!("geometry integer"),
    }
}
pub fn solids(entry: &J, slot: &J) -> Vec<Solid> {
    // The world's geometry reader handles bounds and explicit solids alike.
    let Some(Value::Array(rows)) = replica::kinds::defined::solids_of(entry) else {
        return vec![];
    };
    let at = vec3(slot.get("at_mm").unwrap());
    let turn = Quat::from_yaw_mdeg(int(slot.get("turn_mdeg"))).unwrap();
    rows.iter()
        .map(|r| {
            let Value::Array(v) = r else {
                panic!("solid row")
            };
            let n: Vec<_> = v.iter().map(signed).collect();
            let local = Quat::from_yaw_mdeg(n[4]).unwrap();
            let ring =
                ground::ring(-n[2] * 1000, -n[3] * 1000, n[2] * 1000, n[3] * 1000).map(|p| {
                    let p = local.rotate(Vec3::new(p[0], 0, p[1])).unwrap();
                    let p = turn
                        .rotate(Vec3::new(p.x + n[0] * 1000, 0, p.z + n[1] * 1000))
                        .unwrap();
                    [at.x + p.x, at.z + p.z]
                });
            Solid {
                ring,
                y0: at.y + n[5] * 1000,
                y1: at.y + n[6] * 1000,
                loose: replica::kinds::defined::carried_kind(entry),
            }
        })
        .collect()
}
fn fixed(solids: &[Solid]) -> Fixed {
    Fixed::with_heights(
        solids.iter().map(|s| s.ring).collect(),
        solids.iter().map(|s| [s.y0, s.y1]).collect(),
    )
}

pub fn reach(
    entry: &J,
    slot: &J,
    body: Id,
    standing: bool,
) -> Result<(), replica::effects::Refusal> {
    let at = vec3(slot.get("at_mm").unwrap());
    let turn = Quat::from_yaw_mdeg(int(slot.get("turn_mdeg"))).unwrap();
    let load = Load::of(entry).unwrap();
    let grips = grips::grips_of(entry).unwrap();
    let mut holds = grips::assign(&grips, &load, load.held()?, body, body, &[])?;
    if standing {
        holds = grips::standing(&holds, load.half);
    }
    let carriers: Vec<_> = holds
        .iter()
        .map(|h| {
            let grip = h.middle();
            let p = turn.rotate(grip).unwrap();
            let feet = if standing {
                let (feet, _) = grips::stance(h);
                let p = turn.rotate(feet).unwrap();
                Vec3::new(at.x + p.x, 0, at.z + p.z)
            } else {
                Vec3::new(at.x + p.x, 0, at.z + p.z)
            };
            Carrier {
                body,
                feet,
                reach: sim::slots::STANDARD_REACH,
                grip,
                hands: Some(h.hands),
            }
        })
        .collect();
    assembly::out_of_reach(&carriers, (at, turn))
}

pub fn arrival(
    entry: &J,
    slot: &J,
    standing: bool,
    solids: &[Solid],
) -> Result<[Vec3; 2], replica::effects::Refusal> {
    let load = Load::of(entry).unwrap();
    let at = vec3(slot.get("at_mm").unwrap());
    let turn = Quat::from_yaw_mdeg(int(slot.get("turn_mdeg"))).unwrap();
    let fixed = fixed(solids);
    let mut mint = Minter::new(Scope([0x33; 16]));
    let front = mint.mint().unwrap();
    let back = mint.mint().unwrap();
    let grip_points = grips::grips_of(entry).unwrap();
    let span = entry
        .get("state")
        .and_then(|s| s.get("member_stand_mm"))
        .and_then(|s| s.get("default"))
        .map(|n| int(Some(n)) * 1000);
    let places = span.map_or_else(|| load.places(), |s| [-s, s]);
    let crew_at = |from: (Vec3, Quat)| {
        let stood = |body, along| {
            let offset = from.1.rotate(Vec3::new(along, 0, 0)).unwrap();
            Stood {
                body,
                feet: Vec3::new(from.0.x + offset.x, 0, from.0.z + offset.z),
                reach: sim::slots::STANDARD_REACH,
            }
        };
        Crew {
            grips: &grip_points,
            load: &load,
            front: stood(front, places[1]),
            back: stood(back, places[0]),
            sides: &[],
        }
        .carriers(load.held()?)
    };
    if standing {
        // Check the selected lay pose with the carry rule. This catches the long
        // part arriving inside an already seated neighbour before raising starts.
        let Some(spec) = Spec::of(entry) else {
            // Structural standing does not imply a foot-based raise. The
            // ordinary standing take/put uses a different held-load pose; this
            // checker's flat-load hypothesis cannot certify that arrival.
            return Err(replica::effects::Refusal {
                name: "carry.standing-arrival-unproven",
                detail: "checker has no ordinary standing take/put arrival hypothesis for this non-raise part".into(),
            });
        };
        let lay_turn = worldd::engine::raise_approach(spec, turn, int(slot.get("approach_mdeg")))?;
        let foot = entry
            .get("state")
            .and_then(|s| s.get("member_raise_foot_mm"))
            .and_then(|s| s.get("default"))
            .map(|n| int(Some(n)) * 1000)
            .unwrap_or(load.rest);
        let node = load.lying((Vec3::new(at.x, at.y + foot, at.z), lay_turn))?;
        let axis = node.1.rotate(Vec3::new(1_000_000, 0, 0)).unwrap();
        let ends = (
            [node.0.x + axis.x, node.0.z + axis.z],
            [node.0.x - axis.x, node.0.z - axis.z],
        );
        carry::way(
            &fixed,
            &Load {
                carried: node.0.y,
                ..load
            },
            ends,
            ends,
            &[],
        )?;
        let raise = Raise::up(
            spec,
            Vec3::new(at.x, at.y + foot, at.z),
            lay_turn,
            Vec3::new(at.x + spec.beside(), 0, at.z),
        )?;
        if !assembly::walk_clear(&fixed, raise.footer_at(), raise.footer_at())
            || !assembly::walk_clear(&fixed, raise.lifter_at(spec.height), raise.lifter_at(0))
        {
            return Err(replica::effects::Refusal {
                name: "raise.way-blocked",
                detail: "the raise crew has no straight ground beside the part".into(),
            });
        }
        let mut mint = Minter::new(Scope([0x34; 16]));
        let ids = [mint.mint().unwrap(), mint.mint().unwrap()];
        let mut r = spec.height;
        loop {
            let pose = raise.node(r)?;
            let holds = raise.holds(r)?;
            let carriers = [
                Carrier {
                    body: ids[0],
                    feet: raise.lifter_at(r),
                    reach: sim::slots::STANDARD_REACH,
                    grip: holds[0],
                    hands: Some(worldd::engine::raise_contacts(holds[0], spec.height)),
                },
                Carrier {
                    body: ids[1],
                    feet: raise.footer_at(),
                    reach: sim::slots::STANDARD_REACH,
                    grip: holds[1],
                    hands: Some(worldd::engine::raise_contacts(holds[1], spec.height)),
                },
            ];
            assembly::out_of_reach(&carriers, pose)?;
            let posed = load.held_at(Vec3::ZERO, pose.1)?;
            let middle = pose.1.rotate(load.middle).unwrap();
            let centre = Vec3::new(pose.0.x + middle.x, pose.0.y, pose.0.z + middle.z);
            carry::node_way(
                &fixed,
                &posed,
                0,
                (centre, Quat::IDENTITY),
                (centre, Quat::IDENTITY),
            )?;
            if r == 0 {
                break;
            }
            r = (r - FOLLOW).max(0);
        }
        let from = (Vec3::new(node.0.x, load.carried, node.0.z), node.1);
        carry::node_way(&fixed, &load, 0, from, node)?;
        return incoming(&fixed, &load, from, &crew_at(from)?);
    }
    let to = load.lying((at, turn))?;
    let clear = |_: &(), a, b| carry::node_way(&fixed, &load, 0, a, b);
    let bears = |_: &(), p| carry::node_bears(&fixed, &load, 0, p).unwrap_or(false);
    let walk = |_: &(), _: Id, a: Vec3, b: Vec3| assembly::walk_clear(&fixed, a, b);
    let feed = assembly::Feed {
        most: 2 * load.half_length + assembly::PUT_REACH,
        half_length: load.half_length,
        place: places[1],
        clear: &clear,
        bears: &bears,
        walk: &walk,
    };
    let mut refused = None;
    if let Some((point, _)) = assembly::fed_from(&(), to, load.carried, &feed) {
        let from = (point, to.1);
        let carriers = crew_at(from)?;
        if carriers
            .iter()
            .all(|c| assembly::walk_clear(&fixed, c.feet, c.feet))
        {
            match assembly::fed(&(), &carriers, from, to, &feed) {
                Ok(_) => match incoming(&fixed, &load, from, &carriers) {
                    Ok(path) => return Ok(path),
                    Err(r) => refused = Some(r),
                },
                Err(r) => refused = Some(r),
            }
        }
    }
    // Ask the runner's ADMITTED_AT answer for an ordinary-put origin, then
    // check its swept load and an incoming path for the same crew.
    for (dx, dz) in [
        (0, 0),
        (-assembly::PUT_REACH, 0),
        (assembly::PUT_REACH, 0),
        (0, -assembly::PUT_REACH),
        (0, assembly::PUT_REACH),
    ] {
        let seed = (Vec3::new(to.0.x + dx, load.carried, to.0.z + dz), to.1);
        let Some(point) =
            assembly::admitted_from(&crew_at(seed)?, [front, back], seed, to, &|_, a, b| {
                assembly::walk_clear(&fixed, a, b)
            })
        else {
            continue;
        };
        let from = (point, to.1);
        let carriers = crew_at(from)?;
        if !carriers
            .iter()
            .all(|c| assembly::walk_clear(&fixed, c.feet, c.feet))
        {
            continue;
        }
        if carry::node_way(&fixed, &load, 0, from, to).is_err() {
            continue;
        }
        match assembly::ways_turning(
            &carriers,
            [front, back],
            from.0,
            to.0,
            (from.1, to.1),
            &|_, a, b| assembly::walk_clear(&fixed, a, b),
        ) {
            Ok(_) => match incoming(&fixed, &load, from, &carriers) {
                Ok(path) => return Ok(path),
                Err(r) => refused = Some(r),
            },
            Err(r) => refused = Some(r),
        }
    }
    Err(refused.unwrap_or(replica::effects::Refusal {
        name: "part.way-blocked",
        detail: "no admitted crew and load feed or short set-in reaches the place".into(),
    }))
}

// A successful local arrival also needs an admitted loaded-crew path from open
// space outside the built footprint. Candidate selection is authoring search;
// every load sweep, carrier walk and hand reach is judged by the world rules.
// Failure means these straight incoming candidates did not prove a path, not
// that an arbitrary route planner could never find a turning route.
fn incoming(
    fixed: &Fixed,
    load: &Load,
    to: (Vec3, Quat),
    crew: &[Carrier],
) -> Result<[Vec3; 2], replica::effects::Refusal> {
    let extent = fixed
        .quads
        .iter()
        .flatten()
        .flatten()
        .map(|v| v.abs())
        .max()
        .unwrap_or(0);
    let span = crew
        .iter()
        .map(|c| (c.feet.x - to.0.x).abs().max((c.feet.z - to.0.z).abs()))
        .max()
        .unwrap_or(0);
    let edge = extent
        + 2 * load.half_length
        + span
        + replica::kinds::sizes::Size::Standard.radius_mm() * 1000;
    for (x, z) in [
        (-edge, to.0.z),
        (edge, to.0.z),
        (to.0.x, -edge),
        (to.0.x, edge),
        (-edge, -edge),
        (-edge, edge),
        (edge, -edge),
        (edge, edge),
    ] {
        let from = Vec3::new(x, to.0.y, z);
        let moved: Vec<_> = crew
            .iter()
            .map(|c| Carrier {
                feet: Vec3::new(c.feet.x + x - to.0.x, c.feet.y, c.feet.z + z - to.0.z),
                ..*c
            })
            .collect();
        if carry::node_way(fixed, load, 0, (from, to.1), to).is_ok()
            && assembly::ways_turning(
                &moved,
                [crew[0].body, crew[1].body],
                from,
                to.0,
                (to.1, to.1),
                &|_, a, b| assembly::walk_clear(fixed, a, b),
            )
            .is_ok()
        {
            return Ok([from, to.0]);
        }
    }
    Err(replica::effects::Refusal {
        name: "carry.arrival-unproven",
        detail: "local arrival is clear but no incoming loaded-crew path from outside the built footprint was proved".into(),
    })
}

pub fn check_approach(entry: &J, slot: &J) -> J {
    let load = Load::of(entry).unwrap();
    let spec = Spec::of(entry).unwrap();
    let turn = Quat::from_yaw_mdeg(int(slot.get("turn_mdeg"))).unwrap();
    let direction = int(slot.get("approach_mdeg"));
    let lay = match worldd::engine::raise_approach(spec, turn, direction) {
        Ok(q) => q,
        Err(r) => return failure("", r.name, r.detail),
    };
    let foot = Vec3::new(0, spec.half_thick, 0);
    let node = load.lying((foot, lay)).unwrap();
    let up = node.1.rotate(Vec3::new(0, 1_000_000, 0)).unwrap();
    let rested = load.resting(node.0, node.1).unwrap();
    let close = |a: Vec3, b: Vec3| {
        (a.x - b.x).abs() <= 5 && (a.y - b.y).abs() <= 5 && (a.z - b.z).abs() <= 5
    };
    let same_turn = |a: Quat, b: Quat| {
        [Vec3::new(1_000_000, 0, 0), Vec3::new(0, 1_000_000, 0)]
            .into_iter()
            .all(|v| close(a.rotate(v).unwrap(), b.rotate(v).unwrap()))
    };
    // A carry turns only about vertical. The round-trip alone would also accept
    // an impossible tilted crew frame, so explicitly require its up axis here.
    let compatible = close(up, Vec3::new(0, 1_000_000, 0)) && same_turn(rested.1, lay);
    let raise = Raise::up(spec, foot, lay, Vec3::new(spec.beside(), 0, 0)).unwrap();
    let expected = turn.then(Quat::from_yaw_mdeg(direction).unwrap()).unwrap();
    let top = lay.rotate(Vec3::new(0, spec.height, 0)).unwrap();
    obj(vec![
        ("ok", J::Bool(compatible)),
        ("restingCompatible", J::Bool(compatible)),
        (
            "uprightMatchesApproach",
            J::Bool(same_turn(raise.stand, expected)),
        ),
        (
            "top",
            J::Arr(vec![
                num(top.x / 1000),
                num(top.y / 1000),
                num(top.z / 1000),
            ]),
        ),
    ])
}
