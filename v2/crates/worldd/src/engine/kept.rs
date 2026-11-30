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
//! - **What says it was carried** is on its node: its lift has ended and no set-down has begun ([`F_TRACK`] is
//!   [`LIFTED`]), its holds are [`grips::CARRY`] of this load, one for each member and no one else, and each member is
//!   within reach of its hold (`crate::assembly::out_of_reach`, as at the lift).
//! - **What is not kept** goes on as before, by name: a load on a lift's, a set-down's or a set-in's track, a raise
//!   part way, a crew with a member gone or out of reach of its hold (a body the start placed elsewhere), a load of no
//!   grips, a node away from where its carriers have the frame, or a carry lifted before its node kept [`F_TRACK`] is
//!   set down at the first tick, `souls:world-restarted` (0.135 C3). Why it was not kept is said on the world's lines.

use replica::encode::Value;
use replica::pose::{Quat, Vec3};
use replica::time::Micros;
use replica::tree::Tree;
use sim::activity::carry::{Carry, F_TRACK, LIFTED, grips};
use sim::controller::Controller;
use sim::slots::Slots;

use super::{Engine, holds_on, stands};
use crate::assembly::{Carrier, out_of_reach};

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
        slots: &Slots,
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
        // Its track, its holds and its carriers' reach of them, as its node keeps them: the load's place alone would
        // take a set-down just begun, or a lift about to end, for a carry.
        let lifted = tree
            .handle(carry.activity)
            .and_then(|h| tree.node(h))
            .is_some_and(|n| {
                matches!(n.fields().get(&F_TRACK), Some(Value::Text(t)) if t.as_str() == LIFTED)
            });
        if !lifted {
            return Err("its lift had not ended, or its set-down had begun".into());
        }
        let holds = holds_on(tree, carry.activity)
            .filter(|h| {
                h.phase == grips::CARRY
                    && h.load == carry.board
                    && h.holds.len() == members.len()
            })
            .ok_or("its crew's holds are not a carry's of it")?;
        let held = tree
            .handle(carry.board)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.place())
            .ok_or("its load has no place")?;
        let mut carriers = Vec::new();
        for b in &members {
            let hold = holds
                .of(*b)
                .ok_or_else(|| format!("{} has no hold of it", replica::world_model::show(*b)))?;
            let [l, r] = hold.hands;
            let mid = Vec3::new((l.x + r.x) / 2, (l.y + r.y) / 2, (l.z + r.z) / 2);
            let g = held
                .orientation
                .rotate(mid)
                .map_err(|e| format!("{e:?}"))?;
            carriers.push(Carrier {
                body: *b,
                feet: at(*b)?,
                reach: slots.reach_of(*b),
                grip: Vec3::new(
                    held.position.x + g.x,
                    held.position.y + g.y,
                    held.position.z + g.z,
                ),
            });
        }
        out_of_reach(&carriers, here).map_err(|r| r.detail)?;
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
