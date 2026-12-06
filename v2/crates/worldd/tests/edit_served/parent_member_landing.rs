//! #5735 B3: an idle parent member steps clear of its child's landing.
//! This beam fixture does not replace B7's separate generic-crate proof.
use super::*;
use replica::effects::{Part, read_id};
use replica::pose::Frame;
use sim::ground::scene::{cut_at, slot_point, xform_to};
use worldd::engine::steps::F_MEMBER_ACTIVITY;

fn parts(w: &Seeded) -> Vec<Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|record| !sim::recorder::is_input(record))
        .map(|record| Part::read(&record).unwrap())
        .collect()
}

fn position(w: &Seeded, body: Id) -> Vec3 {
    parts(w)
        .iter()
        .rev()
        .find_map(|part| {
            let Value::Array(rows) = part.rest.get(&answers::BODIES)? else {
                return None;
            };
            rows.iter()
                .filter_map(worldd::bodies::read_row)
                .find_map(|(id, pose, _)| (id == body).then_some(pose.position))
        })
        .expect("the served body has a public position")
}

fn belongs(tree: &replica::tree::Tree, body: Id, activity: Id) -> bool {
    tree.links_at(body)
        .iter()
        .any(|link| link.other == activity && tree.ty(link).as_str() == replica::activity::MEMBER)
}

#[test]
fn idle_parent_member_steps_clear_before_child_beam_lands() {
    let mut c = super::member_steps::Case::build(
        "parent-member-landing",
        "deck_bay",
        Some("beam_low_l"),
        3,
    );
    let mut idle = c.hands.pop().expect("third participant");
    assert_eq!(
        c.hands.len(),
        2,
        "only two participants join the carrying child"
    );
    let load = c.parts["beam_low_l"];
    let place = c
        .places
        .iter()
        .find(|p| p.name == "beam_low_l")
        .unwrap()
        .number;
    let target = Frame {
        node: c.site,
        slot: Some(place),
    };
    let ground = c.w.ground;
    let cuts = move |tree: &replica::tree::Tree, at| {
        cut_at(
            tree,
            ground,
            load,
            target,
            Vec3::ZERO,
            Quat::IDENTITY,
            sim::ground::HUMAN_RADIUS,
            at,
        )
        .expect("canonical target geometry")
    };
    // Stand at the still-empty destination before any carrier joins. The move is a normal served walk;
    // neither a loaded member's crew walk nor a join into a lifted child is used to establish this case.
    let at = {
        let (copy, _) = served_copy(&c.w);
        let tree = copy.tree();
        let site = tree.handle(c.site).unwrap();
        let slot = slot_point(tree, site, place).expect("admitted target slot");
        let at = xform_to(tree, site, tree.handle(c.w.ground).unwrap())
            .unwrap()
            .point(slot)
            .unwrap();
        Vec3::new(at.x, 0, at.z)
    };
    idle.walk_to(c.w.ground, at);
    let walked = socket_end(&mut idle.s);
    assert_eq!(walked.kind, 1, "ordinary pre-positioning: {walked:?}");
    let body = body_of(&c.w, idle.soul);
    let before = position(&c.w, body);
    {
        let (copy, _) = served_copy(&c.w);
        assert!(
            cuts(copy.tree(), before),
            "the idle body overlaps the actual target cut"
        );
        let part = copy.tree().node(copy.tree().handle(load).unwrap()).unwrap();
        assert_ne!(
            (part.parent(), part.slot()),
            (Some(c.site), Some(place)),
            "the landing target is still empty"
        );
    }
    c.join();
    let parent = {
        let first = body_of(&c.w, c.hands[0].soul);
        let (copy, _) = served_copy(&c.w);
        let tree = copy.tree();
        tree.links_at(first)
            .iter()
            .find_map(|link| {
                if tree.ty(link).as_str() != replica::activity::MEMBER {
                    return None;
                }
                let node = tree.node(tree.handle(link.other)?)?;
                (node.parent() == Some(c.site) && !node.fields().contains_key(&F_MEMBER_ACTIVITY))
                    .then_some(node.id())
            })
            .expect("the first join names the parent plan activity")
    };
    let joined = idle.act("activity:join", parent, BTreeMap::new());
    assert_eq!(
        joined.kind, 1,
        "the idle body joins only the unloaded parent: {joined:?}"
    );
    let start = Instant::now();
    let child = loop {
        let (copy, _) = served_copy(&c.w);
        let tree = copy.tree();
        assert!(
            belongs(tree, body, parent),
            "parent authorization remains live"
        );
        let child = tree
            .children(tree.handle(c.w.ground).unwrap())
            .unwrap_or(&[])
            .iter()
            .find_map(|handle| {
                let node = tree.node(*handle)?;
                (node
                    .fields()
                    .get(&F_MEMBER_ACTIVITY)
                    .and_then(|v| read_id(v).ok())
                    == Some(parent))
                .then_some(node.id())
            });
        if let Some(child) = child {
            assert!(
                !belongs(tree, body, child),
                "idle parent member is not a carrier"
            );
            assert!(
                cuts(tree, position(&c.w, body)),
                "actual overlap still holds before the child works"
            );
            let part = tree.node(tree.handle(load).unwrap()).unwrap();
            assert_ne!(
                (part.parent(), part.slot()),
                (Some(c.site), Some(place)),
                "the load has not landed before the precondition"
            );
            break child;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "parent creates its ordinary two-person child"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    let start = Instant::now();
    loop {
        let (copy, _) = served_copy(&c.w);
        let tree = copy.tree();
        assert!(
            belongs(tree, body, parent),
            "step-out keeps the original parent membership"
        );
        assert!(
            !belongs(tree, body, child),
            "step-out never turns the idle member into a carrier"
        );
        let part = tree.node(tree.handle(load).unwrap()).unwrap();
        if (part.parent(), part.slot()) == (Some(c.site), Some(place)) {
            let after = position(&c.w, body);
            assert_ne!(after, before, "the parent member actually steps out");
            assert!(
                !cuts(tree, after),
                "the completed landing never buries the parent member"
            );
            break;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "child landing waits forever instead of stepping its idle parent member clear"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}
