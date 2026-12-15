//! A plan and its parts keep the declared joint rules across edits (#8142).
use super::*;

#[test]
fn new_namespace_preserves_declared_joints_and_full_revisions() {
    let mut live = Live::seed("live-mixed", true);
    live.define(PLAN);
    let old = parts()[0].clone();
    let label = old.replace("A timber bent", "Another timber bent");
    assert_ne!(full(&old), full(&label));
    live.define(&label);
    let changed = old.replace("[0, 300, 0]", "[0, 350, 0]");
    let got = live.edit(vec![live.record(1, &changed)]);
    assert_eq!(got.reason, "kind.invalid", "{got:?}");
    assert!(got.detail.contains("physical revision"));
    let (copy, _) = served_copy(&live.w);
    for record in [&old, &label] {
        assert!(defined::defines(copy.tree(), &full(record)));
    }
    assert!(!defined::defines(copy.tree(), &full(&changed)));
    let catalog = worldd::engine::Physical::current(
        &Arc::new(json::Value::Obj(seeded_entries(&live.w))),
        copy.tree(),
    );
    let s = &catalog.structure;
    for (a, b, ty) in [
        ("mars:timber_bent", "mars:timber_rail", "mars:joint"),
        ("atelier:post", "atelier:span", "atelier:joint"),
    ] {
        assert_eq!(s.joint_type(a, b), Some(ty));
        assert_eq!(s.joint_type(b, a), Some(ty));
    }
    assert_eq!(s.joint_type("mars:timber_bent", "atelier:span"), None);
    let mut ops = unsupported(&live);
    let mut span = ops[1].clone();
    let Op::Place { name, kind, at, .. } = &mut span else {
        unreachable!()
    };
    *name = 4;
    *kind = full(&parts()[1]);
    at.slot = Some(2);
    ops.push(span);
    ops.push(Op::Link {
        name: 5,
        ty: Name::new("mars:joint").unwrap(),
        ends: [Ref::New(4), Ref::New(3)],
        owner: replica::world_model::End::First,
        field: 0,
        row: vec![],
        door: None,
        bare: true,
    });
    let got = live.edit(ops);
    assert_eq!(got.reason, "joint-undeclared", "wrong namespace {got:?}");
}

#[test]
fn generated_joints_reserve_ids_and_later_targets_cannot_change_a_built_frame() {
    let mut live = Live::start("live-ids");
    // Only the new span has this dormant declaration. Activating it would raise
    // the required supports from two to three without changing its tier.
    let span = parts()[1]
        .replace("atelier:span", "atelier:beam")
        .replace(r#""most": 1,"#, r#""most": 2,"#)
        .replace(
            r#""links": {"#,
            r#""links": {
          "spare":{"n":2,"from":"atelier:extra","most":3,"most_per":4,
                   "audience":{"rule":"everyone"}},"#,
        );
    assert!(span.contains("atelier:extra"));
    live.define(&span);
    let plan = r#"{
       "format":"souls-entry/1","kind":"atelier:frame","owner":"thing",
       "slots":{
         "a":{"admits":"thing","kinds":["atelier:post"],"most":1,"at_mm":[0,0,-1500]},
         "b":{"admits":"thing","kinds":["atelier:post"],"most":1,"at_mm":[0,0,1500]},
         "c":{"admits":"thing","kinds":["atelier:beam"],"most":1,"at_mm":[-850,1900,0],
              "joins":[{"to":"a","own":"end_l","its":"seat_front_l"},
                       {"to":"b","own":"end_r","its":"seat_back_l"}]},
         "d":{"admits":"thing","kinds":["atelier:beam"],"most":1,"at_mm":[850,1900,0],
              "joins":[{"to":"a","own":"end_l","its":"seat_front_r"},
                       {"to":"b","own":"end_r","its":"seat_back_r"}]}
       },
       "geometry":{"bounds_mm":[1900,2030,3100]},"motion":{"how":"fixed"},"loose":{"ever":true}
    }"#;
    let mut ops = unsupported(&live);
    let Op::Place { kind, .. } = &mut ops[0] else {
        unreachable!()
    };
    *kind = full(plan);
    ops.insert(0, live.record(1, plan));
    for slot in 2..=4 {
        let mut op = ops[2].clone();
        let Op::Place { name, kind, at, .. } = &mut op else {
            unreachable!()
        };
        *name = slot + 2;
        at.slot = Some(slot);
        if slot > 2 {
            *kind = full(&span);
        }
        ops.push(op);
    }
    let built = live.edit(ops);
    assert_eq!(built.kind, 1, "complete frame {built:?}");
    let (copy, _) = served_copy(&live.w);
    let tree = copy.tree();
    let links: std::collections::BTreeSet<_> = [5, 6]
        .into_iter()
        .flat_map(|n| tree.links_at(built.names[&n]).iter())
        .filter(|e| tree.ty(e).as_str() == "atelier:joint")
        .map(|e| e.link)
        .collect();
    assert_eq!(links.len(), 4);
    let next = live.seq + 1;
    let after = live.edit(vec![live.record(1, PLAN)]);
    assert_eq!(
        live.seq, next,
        "check the immediately following intent, without retries"
    );
    assert_eq!(after.kind, 1, "subsequent definition {after:?}");
    let cause = logged(&live.w)
        .iter()
        .flat_map(|p| &p.effects)
        .find(|e| after.entries.contains(&e.envelope.sequence))
        .expect("next edit effect")
        .envelope
        .cause;
    let Cause::Intent(intent) = cause else {
        panic!("{cause:?}")
    };
    for id in &links {
        assert_eq!(intent.scope(), id.scope());
        assert!(
            intent.counter() > id.counter(),
            "{intent:?} reuses or precedes {id:?}"
        );
    }
    let extra = parts()[0].replace("atelier:post", "atelier:extra");
    let got = live.edit(vec![live.record(1, &extra)]);
    assert_eq!(got.reason, "kind.in-use", "{got:?}");
    let (copy, _) = served_copy(&live.w);
    assert!(!defined::defines(copy.tree(), &full(&extra)));
    assert!(links.iter().all(|id| copy.tree().link(*id).is_some()));
}

#[test]
fn plan_bounds_protect_a_soul_in_the_defining_batch() {
    let mut live = Live::start("live-feet");
    let mut h = Hand::new(&live.socket, &live.w, live.w.souls[0]);
    h.walk_to(
        live.w.ground,
        v3(testworld::SITE_X * 1000, 0, testworld::YARD_Z * 1000),
    );
    assert_eq!(socket_end(&mut h.s).kind, 1);
    let mut site = live.loose(2, PLAN, 0, 0);
    let Op::Place { at, .. } = &mut site else {
        unreachable!()
    };
    at.position = body_at(&live.w, body_of(&live.w, h.soul));
    let got = live.edit(vec![live.record(1, PLAN), site]);
    assert_eq!(
        got.reason, "edit.would-bury",
        "bounds at active body {got:?}"
    );
    assert!(!defined::defines(
        served_copy(&live.w).0.tree(),
        &full(PLAN)
    ));
}

#[test]
fn optional_points_are_checked_when_present() {
    let mut live = Live::start("live-points");
    let bad = PLAN.replace("seat_front_l", "stand_front");
    let got = live.edit(vec![live.record(1, &bad)]);
    assert_eq!(got.reason, "kind.invalid", "{got:?}");
    live.define(&PLAN.replace(r#","own":"end_l","its":"seat_front_l""#, ""));
}
