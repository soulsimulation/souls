//! #8486: a held load against the bodies of the carriers who hold it. A load that leaves what it rests on goes into
//! its carriers' hands on a track; this measures how deep its outline would be in each carrier's standing body on
//! that track, so the world chooses a track that keeps clear of them or refuses before the load moves. It reads the
//! load's outline as every other check does ([`outline_at`]) and names no kind.
use replica::ids::Id;
use replica::pose::{Quat, Vec3};

use super::{Load, Quad, R, SWEEP_STEP, Xz, between, outline_at};

/// A carrier's body as its load is judged against it: where it stands on the load's ground, its radius and its
/// height, µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holder {
    pub body: Id,
    pub feet: Vec3,
    pub radius: i64,
    pub height: i64,
}

/// How far `p` is outside the convex outline `q` on the plan, µm: negative inside it, by how far it is from the
/// nearest side.
fn outside(q: &Quad, p: Xz) -> i64 {
    let wide = |v: i64| i128::from(v);
    let mut inside = [true, true];
    let mut near_side = i128::MAX;
    let mut near = i128::MAX;
    for i in 0..4 {
        let (a, b) = (q[i], q[(i + 1) % 4]);
        let (dx, dz) = (wide(b[0] - a[0]), wide(b[1] - a[1]));
        let (px, pz) = (wide(p[0] - a[0]), wide(p[1] - a[1]));
        let l2 = dx * dx + dz * dz;
        if l2 == 0 {
            continue;
        }
        let cross = dx * pz - dz * px;
        inside[0] &= cross >= 0;
        inside[1] &= cross <= 0;
        near_side = near_side.min(cross.abs() / l2.isqrt().max(1));
        // The nearest point of the side, and how far `p` is from it.
        let t = (px * dx + pz * dz).clamp(0, l2);
        let (cx, cz) = (dx * t / l2, dz * t / l2);
        near = near.min(((px - cx).pow(2) + (pz - cz).pow(2)).isqrt());
    }
    let d = if inside[0] || inside[1] {
        -near_side
    } else {
        near
    };
    i64::try_from(d).unwrap_or(i64::MAX)
}

/// How deep `load`'s outline is in `holder`'s body with its carry's node at `node` (on the holder's ground, µm): 0
/// when the load is wholly above or below the body, or its outline on the plan is clear of the body's circle.
pub fn depth(load: &Load, node: (Vec3, Quat), holder: &Holder) -> R<i64> {
    let (quad, [low, high]) = outline_at(load, node, holder.feet.y)?;
    if high <= 0 || low >= holder.height {
        return Ok(0);
    }
    Ok((holder.radius - outside(&quad, [holder.feet.x, holder.feet.z])).max(0))
}

/// The first of `holders` whose body `load` would be deeper in on its node's way from `from` to `to` (its position
/// in a straight line, its turn blended, as [`between`] has it) than it is at `from`, and how deep at most, µm; none
/// when it goes no deeper into any of them. A load that touches or overlaps a carrier where it rests (a standing
/// frame held at its edges) may stay so or come away, never go further in. Read at both ends and at every
/// [`SWEEP_STEP`] the load's farthest corner moves, so no body, wider than that step, is passed between two reads.
pub fn meets(
    load: &Load,
    from: (Vec3, Quat),
    to: (Vec3, Quat),
    holders: &[Holder],
) -> R<Option<(Id, i64)>> {
    if holders.is_empty() {
        return Ok(None);
    }
    let floor = holders[0].feet.y;
    let (a, _) = outline_at(load, from, floor)?;
    let (b, _) = outline_at(load, to, floor)?;
    let mut far = (to.0.y - from.0.y).abs();
    for k in 0..4 {
        let (dx, dz) = (
            i128::from(b[k][0] - a[k][0]),
            i128::from(b[k][1] - a[k][1]),
        );
        far = far.max(i64::try_from((dx * dx + dz * dz).isqrt()).unwrap_or(i64::MAX));
    }
    // A turn's corners go round an arc longer than its chord: twice as many reads when it turns.
    let turns = if from.1 == to.1 { 1 } else { 2 };
    let n = (far / SWEEP_STEP + 1).saturating_mul(turns).max(1);
    let mut worst: Option<(Id, i64)> = None;
    for h in holders {
        let began = depth(load, from, h)?;
        for k in 1..=n {
            let d = depth(load, between(from, to, (0, n), k)?, h)?;
            if d > began && worst.is_none_or(|w| d > w.1) {
                worst = Some((h.body, d));
            }
        }
        if worst.is_some() {
            break;
        }
    }
    Ok(worst)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holder(x: i64, z: i64) -> Holder {
        Holder {
            body: Id::new(replica::ids::Scope([7; 16]), 1).expect("an id"),
            feet: Vec3::new(x, 0, z),
            radius: 280_000,
            height: 1_750_000,
        }
    }

    /// B9's 2 m board, 0.3 m wide, lying along x at the origin.
    fn node(x: i64, y: i64, z: i64) -> (Vec3, Quat) {
        (Vec3::new(x, y, z), Quat::IDENTITY)
    }

    #[test]
    fn a_load_straight_up_beside_a_body_meets_nobody_and_one_brought_across_it_does() {
        let load = Load::board();
        let beside = holder(500_000, 450_000);
        // Straight up from the floor to carrying height, 450 mm beside the body: 20 mm clear of it throughout.
        let up = meets(&load, node(0, 0, 0), node(0, 1_050_000, 0), &[beside]).unwrap();
        assert_eq!(up, None);
        // Brought 450 mm across, onto the line the body stands on: its outline over the body's middle.
        let across = meets(&load, node(0, 0, 0), node(0, 1_050_000, 450_000), &[beside]).unwrap();
        let (who, deep) = across.expect("it meets the body");
        assert_eq!(who, beside.body);
        assert_eq!(
            deep,
            280_000 + 150_000,
            "the body's radius and half the board's width"
        );
    }

    #[test]
    fn a_load_over_a_bodys_head_meets_nobody_until_it_comes_down_onto_it() {
        let load = Load::board();
        let under = holder(0, 0);
        // Wholly above the body: 2 m up, moved along over its head.
        let over = meets(
            &load,
            node(-500_000, 2_000_000, 0),
            node(500_000, 2_000_000, 0),
            &[under],
        );
        assert_eq!(over.unwrap(), None);
        let down = meets(
            &load,
            node(0, 2_000_000, 0),
            node(0, 1_050_000, 0),
            &[under],
        );
        assert!(down.unwrap().is_some(), "down onto the body under it");
    }

    #[test]
    fn a_load_already_in_a_body_may_stay_or_come_away_never_go_further_in() {
        let load = Load::board();
        // 100 mm off the board's side: 180 mm inside its outline's reach of the body.
        let close = holder(0, 250_000);
        assert_eq!(depth(&load, node(0, 500_000, 0), &close).unwrap(), 180_000);
        let up = meets(&load, node(0, 500_000, 0), node(0, 1_050_000, 0), &[close]);
        assert_eq!(up.unwrap(), None, "straight up: no deeper");
        let away = meets(
            &load,
            node(0, 500_000, 0),
            node(0, 500_000, -300_000),
            &[close],
        );
        assert_eq!(away.unwrap(), None, "away from it");
        let nearer = meets(
            &load,
            node(0, 500_000, 0),
            node(0, 500_000, 100_000),
            &[close],
        );
        assert!(nearer.unwrap().is_some(), "further in");
    }
}
