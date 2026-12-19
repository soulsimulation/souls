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

#[cfg(test)]
mod tests {
    use super::*;
    use replica::bodies::{Class, Family, Resource};
    use replica::encode::Name;
    use replica::kinds::sizes::Build;
    use replica::pose::{Frame, Pose, Support};
    use sim::activity::carry::Carry;
    use sim::ground::Piece;
    use sim::mover::Surface;

    fn humanoid() -> Family {
        let r = |s: &str| Resource {
            name: Name::new(s).unwrap(),
            class: Class::Locomotion,
            slot: None,
        };
        Family {
            name: Name::new("souls:humanoid").unwrap(),
            resources: vec![r("souls:leg-left"), r("souls:leg-right")],
        }
    }

    /// A long table (not a rack's part) lying on open ground with its length along x, lifted by its two side holds:
    /// straight up from where it lies to carrying height. Its two carriers beside their holds, 450 mm off its sides,
    /// are clear of it all the way; a third body standing on the table's place, or a carrier standing inside its
    /// outline, is named and the lift refused; a third body 2 m off is not in its way.
    #[test]
    fn a_body_where_the_load_rises_is_named_before_the_lift() {
        let generated = testworld::generate(1, 0).expect("the synthetic world");
        let imported = import_eden::load(&generated.text).expect("the imported world");
        let (tree, ground) = (&imported.tree, imported.nodes["ground"]);
        let entry = replica::rules::json::parse(
            r#"{"geometry":{"bounds_mm":[2400,750,900]},"points":{
                "near":{"role":"grip","at_mm":[-700,700,-450],"hand_offsets_mm":[[-200,0,0],[200,0,0]]},
                "far":{"role":"grip","at_mm":[700,700,450],"hand_offsets_mm":[[-200,0,0],[200,0,0]]}}}"#,
        )
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let floor = Surface::new(
            ground,
            vec![Piece {
                outline: vec![vec![
                    [-20_000, 0, -20_000],
                    [20_000, 0, -20_000],
                    [20_000, 0, 20_000],
                    [-20_000, 0, 20_000],
                ]],
                vertices: vec![
                    [-20_000, 0, -20_000],
                    [20_000, 0, -20_000],
                    [20_000, 0, 20_000],
                    [-20_000, 0, 20_000],
                ],
                triangles: vec![[0, 2, 1], [0, 3, 2]],
                ground: sim::gaits::Ground::Dry,
            }],
        );
        let scope = replica::ids::Scope([0x46; 16]);
        let id = |n| Id::new(scope, n).unwrap();
        let rise = |feet: &[Vec3]| {
            let mut c = Controller::new();
            for (k, at) in feet.iter().enumerate() {
                let frame = Pose {
                    frame: Frame {
                        node: ground,
                        slot: None,
                    },
                    position: *at,
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                }
                .frame;
                let placed = floor
                    .place_built(
                        id(k as u64 + 1),
                        frame,
                        *at,
                        Quat::IDENTITY,
                        Build::STANDARD,
                    )
                    .unwrap();
                c.add_built(humanoid(), placed, Build::STANDARD).unwrap();
            }
            let from = load.lying((Vec3::ZERO, Quat::IDENTITY)).unwrap();
            let hands = Carry::pose_at(feet[0], feet[1], load.carried).unwrap();
            let up = Carry::straight_up(from, hands);
            bodies_clear(tree, &c, ground, &load, [from, up]).map_err(|r| (r.name, r.detail))
        };
        let (front, back) = (
            Vec3::new(700_000, 0, 900_000),
            Vec3::new(-700_000, 0, -900_000),
        );
        assert_eq!(
            rise(&[front, back]),
            Ok(()),
            "its carriers beside their holds"
        );
        assert_eq!(
            rise(&[front, back, Vec3::new(0, 0, 2_500_000)]),
            Ok(()),
            "a body 2 m off its side"
        );
        let (name, detail) = rise(&[front, back, Vec3::new(300_000, 0, 100_000)]).unwrap_err();
        assert_eq!(name, "carry-load-blocked");
        assert!(
            detail.contains(&show(id(3))),
            "names the body on its place: {detail}"
        );
        // A carrier inside its outline (200 mm off its long axis, the table 450 mm to each side).
        let (name, detail) = rise(&[Vec3::new(700_000, 0, 200_000), back]).unwrap_err();
        assert_eq!(name, "carry-load-blocked");
        assert!(detail.contains(&show(id(1))), "names the carrier: {detail}");
    }
}
