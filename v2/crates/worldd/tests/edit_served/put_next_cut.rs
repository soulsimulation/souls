//! #5612 probe: the engine's own cut round a part in a slot (`cut_at`, since #5561).
use super::*;
pub fn cut(w: &Seeded, part: Id, stand: Id, k: u64, at: Vec3) -> Option<bool> {
    let (copy, _) = served_copy(w);
    let to = replica::pose::Frame { node: stand, slot: Some(k) };
    Some(sim::ground::scene::cut_at(copy.tree(), w.ground, part, to, Vec3::ZERO, Quat::IDENTITY, sim::ground::HUMAN_RADIUS, at).unwrap())
}
