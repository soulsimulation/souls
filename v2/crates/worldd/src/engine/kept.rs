//! A carry through a restart (#5581): a world started again finds its crews' loads riding their slots (the node and its
//! rider are in the log, the carry's own state is not). A load held at carrying height, with every member of its crew
//! standing where the log left it, at its place, is the carry it was: it is taken up again as it was, its crew still
//! holding it at their places, and its next step (a walk, a put, a set-down) is the carry's. Nothing is written for it
//! at the start: its holds are on its node already.
//!
//! - **What is rebuilt** from the tree and the bodies: the load as its entry states it and as it is held, the node's
//!   pose as its last sample, the span between its front and its back and each side's place as they stand now (the
//!   lift's are not stored; a crew walking together keeps them, so the carry is judged from where it stopped). A part
//!   the crew had taken is its own again (`Assembly::held_again`), so its put is the crew's.
//! - **What is not kept** goes on as before, by name: a load on a lift's or a set-down's track, a raise part way, a
//!   crew with a member gone, or a node away from where its carriers have the frame is set down at the first tick,
//!   `souls:world-restarted` (0.135 C3). Why it was not kept is said on the world's own lines.

use replica::pose::{Quat, Vec3};
use replica::time::Micros;
use replica::tree::Tree;
use sim::activity::carry::Carry;
use sim::controller::Controller;

use super::{Engine, stands};

/// How far the crew's node may be from where its carriers, as the log stands them, have the frame, µm, for the carry
/// to be taken up again as it was: a carrier's walk in one tick, and some.
pub const KEPT_NEAR: i64 = 150_000;
/// How far the node's heading may be off the line from its back carrier to its front, as a sine times 2^20: about 6°.
const KEPT_TURN: i64 = 110_000;

fn plan_len(x: i64, z: i64) -> i64 {
    i64::try_from((i128::from(x).pow(2) + i128::from(z).pow(2)).isqrt()).unwrap_or(i64::MAX)
}

impl Engine {
    /// Whether `carry`, its load found riding its crew's slot at a restart with its node at `here`, is kept as it was
    /// (#5581): its track, span and sides are set from where its crew stands, and the part it had taken is its own
    /// again. Not kept, why.
    pub(super) fn kept(
        &mut self,
        tree: &Tree,
        c: &Controller,
        carry: &mut Carry,
        here: (Vec3, Quat),
        now: Micros,
    ) -> Result<(), String> {
        let members: Vec<_> = self
            .activities
            .members(carry.activity)
            .unwrap_or(&[])
            .iter()
            .map(|m| m.body)
            .collect();
        let [f, k, sides @ ..] = members.as_slice() else {
            return Err("a crew of fewer than two".into());
        };
        let at = |b| stands(c, b).map(|(_, at)| at).map_err(|r| r.detail);
        let (front, back) = (at(*f)?, at(*k)?);
        let (p, _) =
            Carry::pose_at(front, back, carry.load.carried).map_err(|r| r.detail.clone())?;
        let off = plan_len(p.x - here.0.x, p.z - here.0.z).max((p.y - here.0.y).abs());
        if off > KEPT_NEAR {
            return Err(format!(
                "its node is {off} µm from where its carriers have the frame"
            ));
        }
        // The node's heading against the line from the back to the front: the same way round, within KEPT_TURN.
        let h = here
            .1
            .rotate(Vec3::new(1 << 20, 0, 0))
            .map_err(|e| format!("{e:?}"))?;
        let d = [front.x - back.x, front.z - back.z];
        let l = i128::from(plan_len(d[0], d[1]).max(1)) * i128::from(plan_len(h.x, h.z).max(1));
        let dot = i128::from(h.x) * i128::from(d[0]) + i128::from(h.z) * i128::from(d[1]);
        let cross = i128::from(h.x) * i128::from(d[1]) - i128::from(h.z) * i128::from(d[0]);
        if dot <= 0 || cross.abs() * (1 << 20) > i128::from(KEPT_TURN) * l {
            return Err("its node is not turned from its back carrier to its front".into());
        }
        let mut placed = Vec::new();
        for s in sides {
            placed.push((*s, Carry::place_of(front, back, at(*s)?)));
        }
        carry.track.push((now, here.0, here.1));
        carry.span = plan_len(d[0], d[1]);
        carry.sides = placed;
        if let Some(s) = self.asm.as_mut() {
            s.held_again(tree, carry.activity, carry.board);
        }
        Ok(())
    }
}
