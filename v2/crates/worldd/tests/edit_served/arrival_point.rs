//! #6723: a served world says where its host puts new Souls, on its root node, and only the world writes it.

use super::*;
use replica::arrival::{F_POINT, POINT_REFUSED};

/// The root's arrival point of the served world as its log has it now, once it holds one.
fn published(w: &Seeded) -> Value {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        if let Some(v) = t
            .node(t.root())
            .and_then(|n| n.fields().get(&F_POINT).cloned())
        {
            return v;
        }
        assert!(
            Instant::now() < until,
            "the served world never wrote where Souls arrive"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// How many times the served world's log sets the field.
fn writes(w: &Seeded) -> usize {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .iter()
        .filter(|record| !sim::recorder::is_input(record))
        .filter_map(|record| replica::effects::Part::read(record).ok())
        .flat_map(|part| part.effects)
        .map(|e| match e.body {
            replica::effects::Body::Changes(cs) => cs
                .iter()
                .filter(|c| matches!(&c.change, replica::effects::Change::Set { field, .. } if *field == F_POINT))
                .count(),
            _ => 0,
        })
        .sum()
}

/// The world writes its host's arrival point (here the seed's entry, -40 m east and 30 m south) at its first tick, in
/// whole mm; a creator's set is refused `edit.arrival-point` with nothing written; a restart writes nothing more.
#[tokio::test(flavor = "multi_thread")]
async fn the_world_says_where_new_souls_arrive_and_no_edit_changes_it() {
    let text = testworld::generate(1, 0).unwrap().text;
    let d = scratch("arrival-point");
    let w = seed(&d, &text, 1, (-40, 30));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc6);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;

    let held = published(&w);
    assert_eq!(
        held,
        replica::arrival::point_value(replica::pose::Vec3::new(-40_000_000, 0, 30_000_000))
    );
    let forged = Value::Array(vec![Value::Uint(1), Value::Uint(2)]);
    let (got, _) = send(
        &mut ws,
        edit_intent(
            &w,
            creator,
            1,
            0,
            Op::Set {
                node: Ref::Node(w.root),
                field: F_POINT,
                to: forged.clone(),
            },
        ),
    )
    .await;
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, POINT_REFUSED),
        "a creator's set is refused: {got:?}"
    );
    assert_eq!(published(&w), held);
    assert_eq!(writes(&w), 1, "written once");

    // A restart of the unchanged world leaves it as it was, and writes nothing.
    drop(ws);
    drop(s);
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    assert_eq!(published(&w), held);
    assert_eq!(
        writes(&w),
        1,
        "a restart of the unchanged world writes nothing"
    );
    drop(s);
}
