//! Carrying a place between frames through the tree's root ([`into_frame`]). The swing checks that once lived here
//! (#8300, #8354) are reverted by #8563; the carry stays, as the engine's carry and turn code reads it.

use replica::ids::Id;
use replica::pose::{Quat, Vec3};
use replica::tree::Tree;
use sim::ground::scene::{Xform, xform_to};

/// Point `p` of node `from`'s frame in the frame `to` stands at in the root's.
fn into(tree: &Tree, from: Id, p: Vec3, to: &Xform) -> Option<Vec3> {
    let h = tree.handle(from)?;
    let world = xform_to(tree, h, tree.root()).ok()?.point(p).ok()?;
    let [w, x, y, z] = to.rot.parts();
    let back = Quat::new(w, -x, -y, -z)
        .or_else(|_| Quat::new(-w, x, y, z))
        .ok()?;
    back.rotate(world.minus(to.pos).ok()?).ok()
}

/// Point `p` of node `from`'s frame in node `to`'s frame, both read on `tree`.
pub fn into_frame(tree: &Tree, from: Id, p: Vec3, to: Id) -> Option<Vec3> {
    let at = xform_to(tree, tree.handle(to)?, tree.root()).ok()?;
    into(tree, from, p, &at)
}
