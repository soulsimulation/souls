//! #5612 probe: the engine's own cut round a part where it goes (`cut_at`, since #5561).
use super::*;
pub fn cut(w: &Seeded, part: Id, (node, slot, place): (Id, Option<u64>, Vec3), at: Vec3) -> Option<bool> {
    let (copy, _) = served_copy(w);
    let to = replica::pose::Frame { node, slot };
    Some(sim::ground::scene::cut_at(copy.tree(), w.ground, part, to, place, Quat::IDENTITY, sim::ground::HUMAN_RADIUS, at).unwrap())
}
