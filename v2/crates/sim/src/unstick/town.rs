//! The ladder's reads of the engine as it stands ([`Town`]): N8's turn states, N4's links and N6's surfaces.

use super::Unstick;
use crate::ground::exits;
use crate::links::turns::Turn;
use crate::walk::town::Town;
use replica::ids::Id;
use replica::pose::Vec3;
use replica::time::Micros;

fn dist2(a: Vec3, b: Vec3) -> i128 {
    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
    d(a.x, b.x) + d(a.y, b.y) + d(a.z, b.z)
}

impl Unstick for Town {
    fn moved(&self, link: Id) -> Option<Micros> {
        let l = self.buildings.iter().find_map(|b| b.link(link))?;
        let s = self.turns.as_ref()?.state(l)?;
        // A turn taken back (#6911) is no move of the queue.
        s.timeline.iter().rev().find_map(|t| match *t {
            Turn::Change { at, .. } | Turn::Grant { at, .. } => Some(at),
            Turn::TakenBack { .. } => None,
        })
    }

    fn far_end(&self, link: Id, node: Id, at: Vec3) -> Option<(Id, Vec3)> {
        let l = self.buildings.iter().find_map(|b| b.link(link))?;
        let near = (0..2)
            .filter(|&k| l.ends[k].is_some_and(|e| e.floor == node))
            .min_by_key(|&k| l.ends[k].map_or(i128::MAX, |e| dist2(at, e.middle())))?;
        l.ends[1 - near].map(|e| (e.floor, e.middle()))
    }

    fn nearest(&self, node: Id, at: Vec3) -> Option<Vec3> {
        let s = self.surfaces.get(&node)?;
        exits::nearest(s.pieces(), at).map(|(_, p)| p)
    }

    fn nearest_for(&self, body: Id, node: Id, at: Vec3) -> Option<Vec3> {
        let s = self.surfaces_for(self.size_of(body))?.get(&node)?;
        exits::nearest(s.pieces(), at).map(|(_, p)| p)
    }

    fn steps(&self, node: Id, at: Vec3, within: i64) -> Vec<[(Vec3, Vec3); 2]> {
        let near = |e: &crate::links::End| super::to_segment(e.a, e.b, at) <= within;
        self.buildings
            .iter()
            .flat_map(|b| &b.links)
            .filter(|l| {
                l.kind == crate::links::Kind::Step && l.blocked.is_none() && !l.line.is_empty()
            })
            .filter_map(|l| {
                let [Some(e0), Some(e1)] = l.ends else {
                    return None;
                };
                if e0.floor != node || e1.floor != node {
                    return None;
                }
                let (n, f) = match (near(&e0), near(&e1)) {
                    (false, false) => return None,
                    (true, true) if dist2(at, e1.middle()) < dist2(at, e0.middle()) => (e1, e0),
                    (false, true) => (e1, e0),
                    _ => (e0, e1),
                };
                Some([(n.a, n.b), (f.a, f.b)])
            })
            .collect()
    }

    /// A point in a triangle of the ground (found through its cells) is its own nearest point, as `exits::nearest`
    /// finds it after reading every triangle of the surface; only a point that is not asks that way. A crowd's step
    /// asides ask this for each spot they try.
    fn legal(&self, node: Id, at: Vec3) -> bool {
        let Some(s) = self.surfaces.get(&node) else {
            return false;
        };
        s.holds([at.x, at.z])
            || exits::nearest(s.pieces(), at).is_some_and(|(_, q)| super::len(q, at) == 0)
    }
}
