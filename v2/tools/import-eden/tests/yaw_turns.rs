//! #7618: the import's kept turns ([`import_eden::yaw_turn`]) are [`Quat::from_yaw_mdeg`]'s, bit for bit, the first
//! time a yaw is asked and every time after, across whole turns both ways and past the point where the kept turns are
//! let go. `cargo test -p import-eden --test yaw_turns` from `v2/`.

use replica::pose::Quat;

#[test]
fn a_kept_turn_is_the_same_bits_as_working_it_out() {
    let sweep = (-720_000..=720_000)
        .step_by(997)
        .chain((0..360_000).step_by(61))
        .chain([
            0, 1, -1, 45_000, 90_000, 180_000, 270_000, 359_999, 360_000, -360_000,
        ]);
    let mut asked = 0;
    for mdeg in sweep {
        let exact = Quat::from_yaw_mdeg(mdeg).map(Quat::parts);
        for _ in 0..2 {
            assert_eq!(
                import_eden::yaw_turn(mdeg).map(Quat::parts),
                exact,
                "yaw {mdeg}"
            );
        }
        asked += 1;
    }
    assert!(asked > 4096, "{asked} yaws");
}
