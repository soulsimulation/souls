//! Typed safety facts survive the verdict boundary used by both crew checks.
use replica::{
    edit::Unsafe,
    effects::Refusal,
    ids::{Id, Scope},
    pose::Vec3,
};
use worldd::setdown::{PartRefusal, part_verdict};

#[test]
fn crew_guard_retains_every_exact_unsafe_finding() {
    let findings: Vec<_> = (1..=2)
        .map(|n| Unsafe {
            name: "edit.buries",
            soul: Id::new(Scope([42; 16]), n).unwrap(),
            node: Id::new(Scope([42; 16]), 3).unwrap(),
            at: Vec3::new(n as i64, 0, 17),
            thing: None,
            slot: None,
        })
        .collect();
    let error = part_verdict(&findings).unwrap_err();
    assert_eq!(error.reason.name, findings[0].name);
    assert_eq!(error.unsafe_bodies, findings);
    assert_eq!(
        error.clone().unsafe_bodies,
        findings,
        "retry retains exact facts"
    );
}

#[test]
fn ordinary_refusals_and_safe_verdict_have_no_invented_blockers() {
    assert!(part_verdict(&[]).is_ok());
    let error = PartRefusal::from(Refusal {
        name: "edit.stale",
        detail: "retry".into(),
    });
    assert!(error.unsafe_bodies.is_empty());
    assert_eq!(error.reason.detail, "retry");
}
