//! Occupied space, storage and competing placements in creator-defined slots (#8394).
use super::*;

#[test]
fn standalone_holder_checks_its_authored_slot_points() {
    use sim::ground::scene::{F_SLOTS, F_SOLIDS, slot_point, solids_under, xform_to};

    let item = r#"{"format":"souls-entry/1","kind":"slotcase:item","owner":"thing",
        "points":{"left":{"role":"grip","at_mm":[0,300,-250]},"right":{"role":"grip","at_mm":[0,300,250]}},
        "geometry":{"bounds_mm":[500,600,500]},"motion":{"how":"two_hands"},"loose":{"ever":true}}"#;
    let second = item.replace("slotcase:item", "slotcase:second");
    let close = r#"{"format":"souls-entry/1","kind":"slotcase:holder","owner":"thing",
        "slots":{"a":{"admits":"thing","most":1,"at_mm":[0,0,0]},
                 "b":{"admits":"thing","most":1,"at_mm":[100,0,0]}}}"#;
    let apart = close.replace("[100,0,0]", "[900,0,0]");
    let turn = Quat::from_yaw_mdeg(90_000).unwrap();
    let seated = |name, record: &str, holder, slot| Op::Place {
        name,
        kind: full(record),
        parent: holder,
        at: Spot {
            slot: Some(slot),
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let check_slot = |live: &Live, holder, record: &str, distance| {
        let (copy, _) = served_copy(&live.w);
        let tree = copy.tree();
        let h = tree.handle(holder).unwrap();
        let node = tree.node(h).unwrap();
        assert_eq!(node.kind(), &full(record));
        let entry = defined::read(record.as_bytes(), &|_| false).unwrap().entry;
        assert_eq!(
            node.fields().get(&F_SLOTS),
            defined::slots_of(&entry).as_ref()
        );
        assert_eq!(slot_point(tree, h, 1), Some(Vec3::ZERO));
        assert_eq!(slot_point(tree, h, 2), Some(v3(distance, 0, 0)));
    };

    let mut live = Live::start("standalone-slot-points");
    for record in [item, &second, close] {
        live.define(record);
    }
    let setup = live.edit(vec![
        live.loose(1, close, 0, 0),
        seated(2, item, Ref::New(1), 1),
    ]);
    assert_eq!(setup.kind, 1, "first seat {setup:?}");
    let (holder, first) = (setup.names[&1], setup.names[&2]);
    let got = live.edit(vec![seated(1, &second, Ref::Node(holder), 2)]);
    assert_eq!(
        got.reason, "edit.overlaps-thing",
        "unlinked overlap {got:?}"
    );
    check_slot(&live, holder, close, 100_000);
    let (copy, _) = served_copy(&live.w);
    assert_eq!(in_slot(copy.tree(), holder, 1), Some(first));
    assert_eq!(in_slot(copy.tree(), holder, 2), None);

    // The exact separated revision is defined and used in the same batch. Rotating the
    // holder rotates the two centres in the ground frame without changing slot-local poses.
    let mut placed = live.loose(2, &apart, 3000, 0);
    let Op::Place { at, .. } = &mut placed else {
        unreachable!()
    };
    at.orientation = turn;
    let origin = at.position;
    let got = live.edit(vec![
        live.record(1, &apart),
        placed,
        seated(3, item, Ref::New(2), 1),
        seated(4, &second, Ref::New(2), 2),
    ]);
    assert_eq!(got.kind, 1, "separated same-batch placement {got:?}");
    let rotated = got.names[&2];
    let inspect = |live: &Live| {
        check_slot(live, rotated, &apart, 900_000);
        let (copy, _) = served_copy(&live.w);
        let tree = copy.tree();
        let frame = tree.handle(live.w.ground).unwrap();
        let centre = |slot, name, record: &str, local| {
            let id = got.names[&name];
            assert_eq!(in_slot(tree, rotated, slot), Some(id));
            let h = tree.handle(id).unwrap();
            let node = tree.node(h).unwrap();
            assert_eq!(node.kind(), &full(record));
            assert_eq!(node.place().unwrap().position, Vec3::ZERO);
            let entry = defined::read(record.as_bytes(), &|_| false).unwrap().entry;
            assert_eq!(
                node.fields().get(&F_SOLIDS),
                defined::solids_of(&entry).as_ref()
            );
            let expected = origin.plus(turn.rotate(local).unwrap()).unwrap();
            assert_eq!(xform_to(tree, h, frame).unwrap().pos, expected);
            let solids = solids_under(tree, h, frame).unwrap();
            assert_eq!(solids.len(), 1);
            let ring = solids[0].ring;
            assert_eq!(ring.iter().map(|p| p[0]).sum::<i64>() / 4, expected.x);
            assert_eq!(ring.iter().map(|p| p[1]).sum::<i64>() / 4, expected.z);
            assert_eq!(solids[0].y1 - solids[0].y0, 600_000);
        };
        centre(1, 3, item, Vec3::ZERO);
        centre(2, 4, &second, v3(900_000, 0, 0));
    };
    inspect(&live);
    let mut live = live.restart();
    inspect(&live);
    let got = live.edit(vec![
        live.loose(1, item, 0, 3000),
        live.loose(2, &second, 100, 3000),
    ]);
    assert_eq!(
        got.reason, "edit.overlaps-thing",
        "loose-ground control {got:?}"
    );
}

#[test]
fn same_batch_slot_places_are_final_before_restart() {
    use sim::ground::scene::{F_SLOTS, F_SOLIDS, slot_point, xform_to};

    let holder = r#"{"format":"souls-entry/1","kind":"atelier:holder","owner":"thing",
        "slots":{"posts":{"admits":"thing","most":2,"at_mm":[0,0,0],
                          "places_mm":[[-2000,0,0],[2000,0,0]]}}}"#;
    let [post, _] = parts();
    let mut live = Live::start("same-batch-posts");
    live.define(holder);
    let seat = |name, parent, position| Op::Place {
        name,
        kind: full(&post),
        parent: Ref::New(parent),
        at: Spot {
            slot: Some(1),
            position,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    // Both holders are empty when placed. Only the first post asks for the first free point.
    let left = v3(-2_000_000, 0, 0);
    let right = v3(2_000_000, 0, 0);
    let got = live.edit(vec![
        live.loose(1, holder, 0, 0),
        seat(2, 1, Vec3::ZERO),
        live.loose(3, holder, 0, 4000),
        seat(4, 3, right),
    ]);
    assert_eq!(got.kind, 1, "same-batch placement {got:?}");
    let inspect = |live: &Live| {
        let (copy, _) = served_copy(&live.w);
        let tree = copy.tree();
        let state = tree.to_state();
        let Value::Map(view) = replica::stream::public::project(copy.header(), &state).unwrap()
        else {
            panic!("public view")
        };
        let Value::Array(nodes) = &view[&2] else {
            panic!("public nodes")
        };
        let definition = defined::read(holder.as_bytes(), &|_| false).unwrap();
        let slots = defined::slots_of(&definition.entry).unwrap();
        [1, 3].map(|name| {
            let parent = got.names[&name];
            let child = got.names[&(name + 1)];
            let h = tree.handle(parent).unwrap();
            let c = tree.handle(child).unwrap();
            let node = tree.node(h).unwrap();
            assert_eq!(node.kind(), &full(holder));
            assert!(!node.fields().contains_key(&F_SOLIDS));
            assert_eq!(node.fields().get(&F_SLOTS), Some(&slots));
            assert_eq!(slot_point(tree, h, 1), Some(Vec3::ZERO));
            assert_eq!(in_slot(tree, parent, 1), Some(child));
            let part = tree.node(c).unwrap();
            assert_eq!(part.kind(), &full(&post));
            let position = part.place().unwrap().position;
            assert_eq!(xform_to(tree, c, h).unwrap().pos, position);
            // The public stream must carry the very same holder, parent, slot and pose.
            for id in [parent, child] {
                assert!(nodes.contains(&Value::Array(vec![
                    id.to_value(),
                    state.nodes[&id].to_value()
                ])));
            }
            position
        })
    };
    let before = inspect(&live);
    let live = live.restart();
    let after = inspect(&live);
    assert_eq!(
        before, after,
        "restart moved a post placed in the same batch as its holder"
    );
    assert_eq!(before, [left, right], "first free place and explicit place");
}

#[test]
fn a_link_with_another_pairs_type_is_not_a_joint_or_an_overlap_exemption() {
    let mut live = Live::start("live-overlap");
    live.define(PLAN);
    let item = r#"{"format":"souls-entry/1","kind":"atelier:item","owner":"thing",
        "points":{"left":{"role":"grip","at_mm":[0,300,-250]},"right":{"role":"grip","at_mm":[0,300,250]}}, "geometry":{"bounds_mm":[500,600,500]},"motion":{"how":"two_hands"},"loose":{"ever":true}}"#;
    live.define(item);
    let mut ops = vec![live.loose(3, item, 0, 0), live.loose(4, item, 100, 0)];
    ops.push(Op::Link {
        name: 5,
        ty: Name::new("atelier:joint").unwrap(),
        ends: [Ref::New(3), Ref::New(4)],
        owner: replica::world_model::End::First,
        field: 0,
        row: vec![],
        door: None,
        bare: true,
    });
    let got = live.edit(ops.clone());
    assert_eq!(got.reason, "edit.overlaps-thing", "unrelated link {got:?}");

    ops[1] = live.loose(4, item, 900, 0);
    let got = live.edit(ops);
    assert_eq!(got.kind, 1, "separate things {got:?}");
    let (copy, _) = served_copy(&live.w);
    let t = copy.tree();
    let s = sim::structure::Structure::from_entries(&json::Value::Obj(
        worldd::activity_kinds::definitions(t),
    ));
    let link = got.names[&5];
    assert!(t.link(link).is_some());
    assert!(!s.joint_link(t, link));
}

const SLOT_CASE_ITEM: &str = r#"{"format":"souls-entry/1","kind":"slotcheck:item","owner":"thing",
    "points":{"left":{"role":"grip","at_mm":[0,300,-250]},"right":{"role":"grip","at_mm":[0,300,250]}},
    "geometry":{"bounds_mm":[500,600,500]},"motion":{"how":"two_hands"},"loose":{"ever":true}}"#;

fn slot_case_child(name: u64, parent: Ref, slot: u64, offset: Vec3) -> Op {
    Op::Place {
        name,
        kind: full(SLOT_CASE_ITEM),
        parent,
        at: Spot {
            slot: Some(slot),
            position: offset,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

#[test]
fn a_slot_with_no_authored_point_keeps_generic_storage_semantics() {
    use sim::ground::scene::{F_SLOTS, F_SOLIDS, carried, slot_point, solids_under, xform_to};

    let holder = r#"{"format":"souls-entry/1","kind":"slotcheck:mixed","owner":"thing",
        "slots":{"storage":{"admits":"thing","most":1},
                 "surface":{"admits":"thing","most":1,"at_mm":[0,0,0]}}}"#;
    let mut live = Live::start("slot-omitted");
    live.define(SLOT_CASE_ITEM);
    live.define(holder);
    let offset = v3(100_000, 20_000, -100_000);
    let got = live.edit(vec![
        live.loose(1, holder, 0, 0),
        slot_case_child(2, Ref::New(1), 1, offset),
        slot_case_child(3, Ref::New(1), 2, Vec3::ZERO),
    ]);
    assert_eq!(
        got.kind, 1,
        "pointless storage and grounded slot coexist: {got:?}"
    );

    let inspect = |live: &Live| {
        let (copy, _) = served_copy(&live.w);
        let tree = copy.tree();
        let holder_id = got.names[&1];
        let h = tree.handle(holder_id).unwrap();
        let frame = tree.handle(live.w.ground).unwrap();
        let stored = tree.handle(got.names[&2]).unwrap();
        let pointed = tree.handle(got.names[&3]).unwrap();
        let holder_node = tree.node(h).unwrap();
        let definition = defined::read(holder.as_bytes(), &|_| false).unwrap();
        assert_eq!(holder_node.kind(), &full(holder));
        assert_eq!(
            holder_node.fields().get(&F_SLOTS),
            defined::slots_of(&definition.entry).as_ref()
        );
        assert_eq!(slot_point(tree, h, 1), None);
        assert_eq!(slot_point(tree, h, 2), Some(Vec3::ZERO));
        for (slot, handle, position) in [(1, stored, offset), (2, pointed, Vec3::ZERO)] {
            let part = tree.node(handle).unwrap();
            assert_eq!((part.parent(), part.slot()), (Some(holder_id), Some(slot)));
            assert_eq!(part.kind(), &full(SLOT_CASE_ITEM));
            let pose = part.place().unwrap();
            assert_eq!((pose.position, pose.support), (position, Support::Slot));
            let solid = defined::read(SLOT_CASE_ITEM.as_bytes(), &|_| false).unwrap();
            assert_eq!(
                part.fields().get(&F_SOLIDS),
                defined::solids_of(&solid.entry).as_ref()
            );
        }
        assert!(
            carried(tree, stored),
            "storage is not part of the ground geometry"
        );
        assert!(
            !carried(tree, pointed),
            "a declared origin is a physical point"
        );
        assert!(xform_to(tree, stored, frame).is_err());
        assert!(xform_to(tree, pointed, frame).is_ok());
        assert_eq!(solids_under(tree, h, frame).unwrap().len(), 1);
    };
    inspect(&live);
    let live = live.restart();
    inspect(&live);
}

#[test]
fn a_prepared_slot_edit_is_refused_after_a_competing_placement() {
    let holder = r#"{"format":"souls-entry/1","kind":"slotcheck:stale","owner":"thing",
        "slots":{"a":{"admits":"thing","most":1,"at_mm":[0,0,0]},
                 "b":{"admits":"thing","most":1,"at_mm":[100,0,0]}}}"#;
    let separated = holder.replace("[100,0,0]", "[900,0,0]");
    let mut live = Live::start("slot-stale-prepared");
    live.define(SLOT_CASE_ITEM);
    live.define(holder);
    let placed = live.edit(vec![live.loose(1, holder, 0, 0)]);
    assert_eq!(placed.kind, 1, "{placed:?}");
    let parent = placed.names[&1];
    let candidate = slot_case_child(1, Ref::Node(parent), 2, Vec3::ZERO);
    let checked = live.ask_mode(Asked::Batch(vec![candidate.clone()], None), true);
    assert_eq!(
        checked.kind, 1,
        "slot two is safe before the competing edit: {checked:?}"
    );
    assert!(checked.entries.is_empty() && checked.names.is_empty());
    let competing = vec![
        live.record(1, &separated),
        slot_case_child(2, Ref::Node(parent), 1, Vec3::ZERO),
    ];

    // Queue both commands before advancing the lockstep tick. The checker prepares both against the
    // same live map and definition basis. The first commit installs a new map and fills slot one
    // before the second prepared edit is admitted. No helper may silently retry the stale answer.
    let (maker, actor) = creator(0xe3);
    let clock = clock_of(&live.w.dir);
    let basis = live.basis;
    let mut challenger = connect_socket(&live.socket);
    challenger
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    for (stream, ops) in [
        (&mut live.maker, competing),
        (&mut challenger, vec![candidate.clone()]),
    ] {
        live.seq += 1;
        let bytes = asked_intent(&live.w, actor, live.seq, basis, &Asked::Batch(ops, None));
        stream
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        stream.write_all(&bytes).unwrap();
        clock_sent(stream, clock.as_ref(), maker, live.seq);
    }
    let placed = socket_end(&mut live.maker);
    let stale = socket_end(&mut challenger);
    assert_eq!(placed.kind, 1, "the competing edit commits: {placed:?}");
    assert_eq!(
        (stale.kind, stale.reason.as_str()),
        (2, "edit.stale"),
        "{stale:?}"
    );
    assert_eq!(
        stale.detail, "the prepared map changed",
        "the prepared decision was stale, rather than the wire basis: {stale:?}"
    );
    assert!(stale.names.is_empty());
    live.basis = placed.version.max(stale.version);

    let inspect = |live: &Live| {
        let (copy, _) = served_copy(&live.w);
        let tree = copy.tree();
        let h = tree.handle(parent).unwrap();
        assert_eq!(tree.node(h).unwrap().kind(), &full(holder));
        assert_eq!(
            sim::ground::scene::slot_point(tree, h, 2),
            Some(v3(100_000, 0, 0)),
            "the first holder keeps the 100 mm revision"
        );
        assert!(defined::entry_named(tree, full(&separated).as_str()).is_some());
        assert_eq!(in_slot(tree, parent, 1), Some(placed.names[&2]));
        assert_eq!(in_slot(tree, parent, 2), None, "no placement written");
    };
    inspect(&live);
    let retry = live.edit(vec![candidate]);
    assert_eq!(
        retry.reason, "edit.overlaps-thing",
        "the current physical decision: {retry:?}"
    );
    inspect(&live);
}
