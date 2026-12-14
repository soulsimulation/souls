//! #8148 A1: a creator changes what the open ground is made of in one edit (its palette, `replica::ground_palette`),
//! which an undo takes back; a palette not of the list, the field on another node, a link's row into it and a Soul's act
//! are refused, with nothing written.

use super::*;
use replica::ground_palette::{F_GROUND_PALETTE, UNKNOWN, unset};

/// The open ground's palette on the served world once its log holds `want` (`None`: no field), within 30 s.
fn holds(w: &Seeded, want: Option<&Value>) {
    let until = Instant::now() + Duration::from_secs(30);
    loop {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        let got = t
            .handle(w.ground)
            .and_then(|h| t.node(h))
            .and_then(|n| n.fields().get(&F_GROUND_PALETTE).cloned());
        if got.as_ref() == want {
            return;
        }
        assert!(
            Instant::now() < until,
            "the ground's palette is {got:?}, not {want:?}"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_creator_sets_the_grounds_palette_in_one_edit_and_an_undo_takes_it_back() {
    let text = testworld::generate(1, 0).unwrap().text;
    let d = scratch("ground-palette");
    let w = seed(&d, &text, 1, (-40, 30));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc8);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let palette = |node: Id, to: Value| Op::Set {
        node: Ref::Node(node),
        field: F_GROUND_PALETTE,
        to,
    };
    let text = |t: &str| Value::Text(Name::new(t).unwrap());
    holds(&w, None);

    // A palette the list does not hold, and the field on the world's root, are refused by name.
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 1, 0, palette(w.ground, text("souls:lava"))),
    )
    .await;
    assert_eq!((got.kind, got.reason.as_str()), (2, UNKNOWN), "{got:?}");
    assert!(
        got.detail.contains("desert"),
        "the refusal lists them: {got:?}"
    );
    let (got, _) = send(
        &mut ws,
        edit_intent(
            &w,
            creator,
            2,
            got.version,
            palette(w.root, text("souls:desert")),
        ),
    )
    .await;
    assert_eq!((got.kind, got.reason.as_str()), (2, UNKNOWN), "{got:?}");

    // The creator's set commits, in one edit, and is timed.
    let started = Instant::now();
    let (got, took) = send(
        &mut ws,
        edit_intent(
            &w,
            creator,
            3,
            got.version,
            palette(w.ground, text("souls:desert")),
        ),
    )
    .await;
    println!(
        "the ground made desert in one edit: {got:?}, answered in {:.1} ms ({:.1} ms with the send)",
        took.as_secs_f64() * 1000.0,
        started.elapsed().as_secs_f64() * 1000.0
    );
    assert_eq!(got.kind, 1, "{got:?}");
    holds(&w, Some(&text("souls:desert")));

    // A Soul's act cannot set it: the same set sent as the Soul's is refused, and the palette stays.
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let bytes = edit_intent(
        &w,
        Actor::Soul(w.souls[0]),
        1,
        got.version,
        palette(w.ground, text("souls:snow")),
    );
    souls
        .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    souls.write_all(&bytes).unwrap();
    let soul = socket_end(&mut souls);
    println!("a Soul's set of the ground's palette: {soul:?}");
    assert_eq!(soul.kind, 2, "a Soul's act is refused: {soul:?}");
    holds(&w, Some(&text("souls:desert")));

    // The set added the field: its undo sets it back to none (the empty list, the page's default), the redo again.
    let got = send(
        &mut ws,
        asked_intent(&w, creator, 4, got.version, &Asked::Undo),
    )
    .await
    .0;
    assert_eq!(got.kind, 1, "undone: {got:?}");
    holds(&w, Some(&unset()));

    // A link appends its row to its owner's field, which after the undo is a list: into the palette it is refused,
    // owned by the ground or by any other node, and the field stays none.
    let link = |name: u64, owner: Id, other: Id| Op::Link {
        name,
        ty: Name::new("mars:joint").unwrap(),
        ends: [Ref::Node(owner), Ref::Node(other)],
        owner: replica::world_model::End::First,
        field: F_GROUND_PALETTE,
        row: vec![Value::Uint(7)],
        door: None,
        bare: false,
    };
    let mut version = got.version;
    for (seq, op) in [
        (6, link(1, w.ground, w.root)),
        (7, link(2, w.root, w.ground)),
    ] {
        let (got, _) = send(&mut ws, edit_intent(&w, creator, seq, version, op)).await;
        assert_eq!(
            (got.kind, got.reason.as_str()),
            (2, UNKNOWN),
            "a link into the palette: {got:?}"
        );
        version = got.version;
    }
    holds(&w, Some(&unset()));
    let got = send(&mut ws, asked_intent(&w, creator, 8, version, &Asked::Redo))
        .await
        .0;
    assert_eq!(got.kind, 1, "redone: {got:?}");
    holds(&w, Some(&text("souls:desert")));
    drop(s);
}
