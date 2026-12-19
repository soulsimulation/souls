//! #8446: a load lifted by two opposed side holds rises straight up from where it lies, its carriers beside it. The
//! whole rise is judged before the load changes hands: no body stands where it passes, its own carriers included.
use super::{Controller, Id, Load, R, Tree, Vec3, carry_room, refusal, show};
use replica::pose::Quat;

/// `carry-load-blocked`, naming the first body on `ground` (or any other the crew's frame reaches) that the material
/// of `load` would meet as its carry's node goes from `from` to `to` (on `ground`, µm), each body where it stands
/// now: the same sweep a carry's every step is judged by ([`carry_room::Sweep`]). A body whose place cannot be read
/// in the crew's frame is taken to be in the way, as a step takes it.
pub(super) fn bodies_clear(
    tree: &Tree,
    c: &Controller,
    ground: Id,
    load: &Load,
    [from, to]: [(Vec3, Quat); 2],
) -> R<()> {
    let blocked = |who: Id| {
        refusal(
            "carry-load-blocked",
            format!(
                "{} stands where the load rises; next: ask it to stand clear (a carrier stands beside its hold, \
                 off the load's side), then lift again",
                show(who)
            ),
        )
    };
    let sweep = carry_room::Sweep::new(load, load.held()?, [from, to])
        .ok_or_else(|| refusal("carry-pose", "the load's rise cannot be read"))?;
    let still = |b: Id| Some([*c.body(b)?; 2]);
    for id in c.ids() {
        let clear = carry_room::body_path(tree, ground, c, &still, id)
            .is_some_and(|path| sweep.clear(path));
        if !clear {
            return Err(blocked(id));
        }
    }
    Ok(())
}
