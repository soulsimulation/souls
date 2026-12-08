//! #6480: a thing a creator places with an outline (a god's `place <kind> --rect`, or `--size`: the thing at the open
//! ground's origin, its outline where it stands) has its slot rows (field 13) laid on that outline, each slot's place
//! where the world puts a body it hands in, not about the origin far from it. Its edit is judged as before: a bench
//! placed on a standing Soul is still refused `edit.would-bury`, with an outline or without, and an outline too large
//! for whole µm is refused `edit.outline-out-of-range` (`buildsafe::stand_as_kinds`).
use super::*;

#[tokio::test(flavor = "multi_thread")]
async fn a6480_an_outlined_thing_s_slots_are_on_its_outline_and_buildsafe_still_refuses() {
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    for (k, v) in top.iter_mut() {
        if let ("kinds", json::Value::Arr(a)) = (k.as_str(), v) {
            a.push(
                json::parse(&format!(
                    r#"{{"ref": "core-bench@1", "hash": "{}", "name": "core:bench", "form": "point", "layer": "solid",
                        "door": false, "mesh": false, "slots": 2}}"#,
                    replica::encode::to_hex(&replica::ids::sha256(b"souls/testworld/core-bench@1"))
                ))
                .unwrap(),
            );
        }
    }
    let d = scratch("outline-slots");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/seating/bench.json"),
        entries.join("bench.json"),
    )
    .unwrap();
    let w = seed_entries(&d, &f.to_json(), 1, (4, 4), Some(&entries));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc3);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (_, rules) = served_copy(&w);
    let kind = rules
        .kinds
        .keys()
        .find(|k| replica::world_model::plain(k) == "eden:bench")
        .expect("the world pins the kind")
        .clone();
    let place = |at: Vec3, fields: BTreeMap<u64, Value>| Op::Place {
        name: 1,
        kind: Name::new(&kind).unwrap(),
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: at,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields,
    };
    // `place eden:bench --rect -20,30,4,4`: a 4 m square round (-20, 30) m, at the origin.
    let (cx, cz, half) = (-20_000, 30_000, 2_000);
    let outline = Value::Array(
        [
            [cx - half, cz - half],
            [cx + half, cz - half],
            [cx + half, cz + half],
            [cx - half, cz + half],
        ]
        .iter()
        .map(|p| Value::Array(p.iter().map(|&v| int(v)).collect()))
        .collect(),
    );
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (got, _) = send(
        &mut ws,
        edit_intent(
            &w,
            creator,
            1,
            0,
            place(
                Vec3::new(0, 0, 0),
                BTreeMap::from([(import_eden::F_OUTLINE, outline)]),
            ),
        ),
    )
    .await;
    assert_eq!(got.kind, 1, "the outlined bench commits: {got:?}");
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let placed = t.node(t.handle(got.names[&1]).unwrap()).unwrap();
    let Some(Value::Array(rows)) = placed.fields().get(&import_eden::F_SLOTS) else {
        panic!("the placed bench's slot rows: {:?}", placed.fields());
    };
    println!("the outlined bench's slot rows: {rows:?}");
    let num = |v: &Value| match v {
        Value::Uint(u) => *u as i64,
        Value::Nint(u) => -(*u as i64) - 1,
        _ => panic!("a number"),
    };
    assert_eq!(rows.len(), 2, "its two seats");
    for r in rows {
        let Value::Array(r) = r else { panic!("a row") };
        let (x, z, capacity) = (num(&r[1]), num(&r[3]), num(&r[5]));
        assert!(
            (x - cx).abs() <= half && (z - cz).abs() <= half,
            "seat {r:?} on the outline round ({cx}, {cz}) mm, not about the origin"
        );
        assert_eq!(capacity, 1, "a seat holds one");
    }
    // BUILDSAFE as before: the Soul at (20, 0) m, and a bench placed where it stands is refused.
    walk(&mut souls, &w, w.souls[0], 1, 20 * M, 0);
    let got_walk = socket_end(&mut souls);
    assert_eq!(got_walk.kind, 1, "the Soul walks to (20, 0): {got_walk:?}");
    let base = got.version;
    let ring = |cx: i64, cz: i64, half: i64| {
        Value::Array(
            [[-1, -1], [1, -1], [1, 1], [-1, 1]]
                .iter()
                .map(|[sx, sz]| Value::Array(vec![int(cx + sx * half), int(cz + sz * half)]))
                .collect(),
        )
    };
    // a plain bench, an outlined one (a 4 m square round where it stands), and one whose outline overflows whole µm
    let huge = i64::MAX / 1000;
    for (n, fields, reason) in [
        (2, BTreeMap::new(), "edit.would-bury"),
        (
            3,
            BTreeMap::from([(import_eden::F_OUTLINE, ring(0, 0, half))]),
            "edit.would-bury",
        ),
        (
            4,
            BTreeMap::from([(import_eden::F_OUTLINE, ring(0, 0, huge))]),
            "edit.outline-out-of-range",
        ),
    ] {
        let (got, _) = send(
            &mut ws,
            edit_intent(&w, creator, n, base, place(Vec3::new(20 * M, 0, 0), fields)),
        )
        .await;
        println!("bench {n} placed where the Soul stands: {got:?}");
        assert_eq!((got.kind, got.reason.as_str()), (2, reason), "bench {n}");
    }
}
