//! #5872: creator geometry is part of the guarded edit, before real map use.
#![allow(clippy::disallowed_methods)]
include!("creator_restart/support.rs");
include!("creator_geometry/actor.rs");
include!("creator_geometry/fixture.rs");
const M: i64 = 1_000_000;

struct Case {
    w: Seeded,
    _process: Served,
    hand: Hand,
    actor: Actor,
    ws: Ws,
    support: Id,
    beam: Name,
}
impl Case {
    async fn new(tag: &str) -> Self {
        Self::seeded(tag, false).await
    }
    /// With `low`, the fixture's beam stays seated on its supports at 400 mm, with no recorded geometry.
    async fn seeded(tag: &str, low: bool) -> Self {
        let d = scratch(tag);
        let mut f = json::parse(&facts(&d, false)).unwrap();
        let json::Value::Obj(top) = &mut f else {
            panic!("facts")
        };
        let things = top.iter_mut().find(|(k, _)| k == "things").unwrap();
        let json::Value::Arr(things) = &mut things.1 else {
            panic!("things")
        };
        things.retain(|t| low || t.get("id").and_then(json::Value::str) != Some("low"));
        let text = f.to_json();
        let support = import_eden::load(&text).unwrap().nodes["supports"];
        let w = seed_entries(&d, &text, 1, (-40, 35), Some(&d.join("entries")));
        let (id, actor) = creator(0xc7);
        static_creator(&w, id);
        let socket = d.join("s");
        let process = serve_with(&w, &socket, None);
        process.line("listening ", 120);
        let meta =
            json::parse(&std::fs::read_to_string(w.dir.join("world.json")).unwrap()).unwrap();
        let scope =
            replica::encode::from_hex(meta.get("souls_scope").and_then(json::Value::str).unwrap())
                .unwrap()
                .try_into()
                .unwrap();
        let soul = Id::new(Scope(scope), 1).unwrap();
        let hand = Hand::new(&socket, &w, soul);
        let (copy, _) = served_copy(&w);
        let beam = copy
            .header()
            .kinds
            .iter()
            .find(|k| k.as_str().starts_with("mars:rack_beam@"))
            .unwrap()
            .clone();
        let (url, tokens) = gateway(&socket, &[actor]).await;
        let ws = sign_in(&url, &tokens[0]).await;
        Self {
            w,
            _process: process,
            hand,
            actor,
            ws,
            support,
            beam,
        }
    }
    fn walk(&mut self, at: Vec3) {
        self.hand.walk_to(self.w.ground, at);
        let got = socket_end(&mut self.hand.s);
        assert_eq!(got.kind, 1, "walk: {got:?}");
    }
    fn beam_op(&self) -> Op {
        Op::Place {
            name: 1,
            kind: self.beam.clone(),
            parent: Ref::Node(self.support),
            at: Spot {
                slot: Some(1),
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }
    }
    async fn edit(&mut self, sequence: u64, ops: Vec<Op>) -> Got {
        let (copy, _) = served_copy(&self.w);
        send(
            &mut self.ws,
            edit_batch_intent(&self.w, self.actor, sequence, copy.version(), ops),
        )
        .await
        .0
    }
}
fn all_parts(w: &Seeded) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(&r).unwrap())
        .collect()
}
#[tokio::test(flavor = "multi_thread")]
async fn creator_thin_beam_is_recorded_and_walked_round_without_restart() {
    let mut c = Case::new("cg-walk").await;
    c.walk(v3(-38 * M, 0, 30 * M));
    let got = c.edit(1, vec![c.beam_op()]).await;
    assert_eq!(got.kind, 1, "beam placement: {got:?}");
    let (copy, _) = served_copy(&c.w);
    let beam = got.names[&1];
    assert_eq!(
        copy.tree().to_state().nodes[&beam]
            .fields
            .get(&sim::ground::scene::F_SOLIDS),
        Some(&Value::Array(vec![Value::Array(
            [0, 0, 25, 1371, 0, 0, 102].map(Value::Uint).to_vec()
        )]))
    );
    let before = all_parts(&c.w).len();
    c.walk(v3(-34 * M, 0, 30 * M));
    let body = body_of(&c.w, c.hand.soul);
    let rows: Vec<_> = all_parts(&c.w)[before..]
        .iter()
        .flat_map(|r| match r.rest.get(&answers::BODIES) {
            Some(Value::Array(rows)) => rows
                .iter()
                .filter_map(worldd::bodies::read_row)
                .filter(|(b, _, _)| *b == body)
                .map(|(_, p, _)| p.position)
                .collect(),
            _ => Vec::new(),
        })
        .collect();
    assert!(rows.len() > 5, "the native walk was observed");
    let radius = sim::ground::HUMAN_RADIUS * 1000;
    for row in rows {
        let dx = ((row.x + 36 * M).abs() - 25_500).max(0);
        let dz = ((row.z - 30 * M).abs() - 1_371_500).max(0);
        assert!(
            i128::from(dx).pow(2) + i128::from(dz).pow(2) >= i128::from(radius).pow(2),
            "body crossed the newly placed beam: {row:?}"
        );
    }
}
/// #5735 B1 at start-up: a world seeded with a load that has no recorded geometry (the crate, `facts(_, false)`)
/// records the load's admitted geometry in the canonical tree once, before any body row or intent is logged, and a
/// walker goes round it. Without it the walkers' map and the tree disagree until the load is moved.
impl Case {
    /// The Soul walks from 2 m west of `at` to 2 m east of it; none of its body rows on the way (every logged part,
    /// `all_parts`) comes within a body's radius of the box of half sides `half` there.
    fn walked_round(&mut self, at: Vec3, half: [i64; 2], what: &str) {
        self.walk(v3(at.x - 2 * M, 0, at.z));
        let before = all_parts(&self.w).len();
        self.walk(v3(at.x + 2 * M, 0, at.z));
        let body = body_of(&self.w, self.hand.soul);
        let rows: Vec<_> = all_parts(&self.w)[before..]
            .iter()
            .flat_map(|r| match r.rest.get(&answers::BODIES) {
                Some(Value::Array(rows)) => rows
                    .iter()
                    .filter_map(worldd::bodies::read_row)
                    .filter(|(b, _, _)| *b == body)
                    .map(|(_, p, _)| p.position)
                    .collect(),
                _ => Vec::new(),
            })
            .collect();
        assert!(rows.len() > 5, "the walk was observed");
        let radius = sim::ground::HUMAN_RADIUS * 1000;
        for row in rows {
            let dx = ((row.x - at.x).abs() - half[0]).max(0);
            let dz = ((row.z - at.z).abs() - half[1]).max(0);
            assert!(
                i128::from(dx).pow(2) + i128::from(dz).pow(2) >= i128::from(radius).pow(2),
                "body crossed {what}: {row:?}"
            );
        }
    }
}
/// #5735 B1 (the walk map's b1, #7101): a beam seated at 400 mm on its supports, seeded with no recorded geometry,
/// gets its entry's box at start-up, and a walker across it goes round it rather than through it.
#[tokio::test(flavor = "multi_thread")]
async fn startup_records_a_seated_beams_geometry_and_walkers_go_round_it() {
    let mut c = Case::seeded("cg-start-beam", true).await;
    // The beam (51 by 2,743 mm) lies along z on the supports at (-36, 30) m.
    c.walked_round(
        v3(-36 * M, 0, 30 * M),
        [25_500, 1_371_500],
        "the seated beam",
    );
}
#[tokio::test(flavor = "multi_thread")]
async fn startup_records_a_loads_geometry_first_and_walkers_go_round_it() {
    use replica::effects::{Body, Change};
    use sim::ground::scene::{F_SOLIDS, solids_for_entry};
    let mut c = Case::new("cg-start").await;
    let text = std::fs::read_to_string(c.w.dir.parent().unwrap().join("facts.json")).unwrap();
    let load = import_eden::load(&text).unwrap().nodes["crate"];
    let expected = solids_for_entry(&crate_entry())
        .unwrap()
        .expect("the crate's admitted geometry");
    let (copy, _) = served_copy(&c.w);
    assert_eq!(
        copy.tree()
            .node(copy.tree().handle(load).unwrap())
            .unwrap()
            .fields()
            .get(&F_SOLIDS),
        Some(&expected),
        "start-up records the exact admitted geometry in the canonical tree"
    );
    // The crate stands at (-36, 38) m, 600 by 2,000 mm: a walk across its long side goes round it.
    c.walked_round(v3(-36 * M, 0, 38 * M), [300_000, 1_000_000], "the crate");
    let records = sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
        .unwrap()
        .records;
    let (mut recorded, mut first_observed) = (None, None);
    for (index, bytes) in records.iter().enumerate() {
        if sim::recorder::is_input(bytes) {
            first_observed.get_or_insert(index);
            continue;
        }
        let part = replica::effects::Part::read(bytes).unwrap();
        if matches!(part.rest.get(&answers::BODIES), Some(Value::Array(rows)) if !rows.is_empty()) {
            first_observed.get_or_insert(index);
        }
        for effect in part.effects {
            let Body::Changes(changes) = effect.body else {
                continue;
            };
            for record in changes {
                if let Change::Set {
                    node, field, to, ..
                } = record.change
                    && node == load
                    && field == F_SOLIDS
                {
                    assert_eq!(to, expected, "the recorded field is the admitted geometry");
                    assert!(recorded.replace(index).is_none(), "start-up writes it once");
                }
            }
        }
    }
    assert!(
        recorded.expect("a start-up geometry record")
            < first_observed.expect("a body row or an intent"),
        "the geometry is recorded before the first body row or intent"
    );
}
#[tokio::test(flavor = "multi_thread")]
async fn creator_thin_beam_bury_refusal_preserves_tree_and_body() {
    let mut c = Case::new("cg-bury").await;
    c.walk(v3(-36 * M, 0, 30 * M));
    let (before, _) = served_copy(&c.w);
    let body = body_of(&c.w, c.hand.soul);
    let at = body_at(&c.w, body);
    let got = c.edit(1, vec![c.beam_op()]).await;
    refused_as(&got, "edit.would-bury", "a new beam cannot bury a body");
    let (after, _) = served_copy(&c.w);
    assert_eq!(before.version(), after.version());
    assert_eq!(before.tree().to_state(), after.tree().to_state());
    assert_eq!(body_at(&c.w, body), at);
}

fn thin_record(height: u64, carry: bool) -> String {
    let points = if carry {
        r#"{"left":{"role":"grip","at_mm":[0,50,-1000]},"right":{"role":"grip","at_mm":[0,50,1000]}}"#
    } else {
        "{}"
    };
    format!(
        r#"{{"format":"souls-entry/1","kind":"maker:{}","owner":"thing",
        "points":{points},"geometry":{{"bounds_mm":[600,{height},2000]}},
        "motion":{{"how":"{}"}},"loose":{{"ever":true}}}}"#,
        if carry { "thin" } else { "fixed" },
        if carry { "two_hands" } else { "fixed" }
    )
}

fn define(w: &Seeded, name: u64, record: &str) -> Op {
    use replica::kinds::defined;
    Op::Place {
        name,
        kind: Name::new(&defined::kind().0).unwrap(),
        parent: Ref::Node(w.root),
        at: Spot {
            slot: None,
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::None,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::from([(defined::ENTRY, Value::Bytes(record.as_bytes().to_vec()))]),
    }
}
fn loose(w: &Seeded, name: u64, kind: &str, fields: BTreeMap<u64, Value>) -> Op {
    Op::Place {
        name,
        kind: Name::new(kind).unwrap(),
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: v3((-46 + name as i64 * 2) * M, 0, 45 * M),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields,
    }
}
#[tokio::test(flavor = "multi_thread")]
async fn same_batch_and_stored_exact_entries_preserve_explicit_geometry() {
    use replica::kinds::defined;
    use sim::ground::scene::F_SOLIDS;
    let mut c = Case::new("cg-entry").await;
    let records = [
        thin_record(100, true),
        thin_record(120, true),
        thin_record(100, false),
    ];
    let defs: Vec<_> = records
        .iter()
        .map(|r| defined::read(r.as_bytes(), &|_| false).unwrap())
        .collect();
    assert_ne!(
        defs[0].full, defs[1].full,
        "two exact revisions of one plain kind"
    );
    let empty = Value::Array(Vec::new());
    let authored = Value::Array(vec![Value::Array(
        [0, 0, 10, 20, 0, 0, 30].map(Value::Uint).to_vec(),
    )]);
    let mut ops: Vec<_> = records
        .iter()
        .enumerate()
        .map(|(i, r)| define(&c.w, 10 + i as u64, r))
        .collect();
    ops.extend([
        loose(&c.w, 1, &defs[0].full, BTreeMap::new()),
        loose(&c.w, 2, &defs[1].full, BTreeMap::new()),
        loose(
            &c.w,
            3,
            &defs[0].full,
            BTreeMap::from([(F_SOLIDS, empty.clone())]),
        ),
        loose(
            &c.w,
            4,
            &defs[0].full,
            BTreeMap::from([(F_SOLIDS, authored.clone())]),
        ),
        loose(&c.w, 5, &defs[2].full, BTreeMap::new()),
    ]);
    let got = c.edit(1, ops).await;
    assert_eq!(got.kind, 1, "define and place atomically: {got:?}");
    let state = served_copy(&c.w).0.tree().to_state();
    for (name, d) in [(1, &defs[0]), (2, &defs[1])] {
        let expected = sim::ground::scene::solids_for_entry(&d.entry)
            .unwrap()
            .unwrap();
        assert_eq!(
            state.nodes[&got.names[&name]].fields.get(&F_SOLIDS),
            Some(&expected),
            "the exact same-batch record"
        );
    }
    assert_eq!(
        state.nodes[&got.names[&3]].fields.get(&F_SOLIDS),
        Some(&empty)
    );
    assert_eq!(
        state.nodes[&got.names[&4]].fields.get(&F_SOLIDS),
        Some(&authored)
    );
    assert!(
        !state.nodes[&got.names[&5]].fields.contains_key(&F_SOLIDS),
        "non-carry behavior is unchanged"
    );
    let got = c
        .edit(2, vec![loose(&c.w, 6, &defs[0].full, BTreeMap::new())])
        .await;
    assert_eq!(got.kind, 1, "place the older stored revision: {got:?}");
    let expected = sim::ground::scene::solids_for_entry(&defs[0].entry)
        .unwrap()
        .unwrap();
    assert_eq!(
        served_copy(&c.w).0.tree().to_state().nodes[&got.names[&6]]
            .fields
            .get(&F_SOLIDS),
        Some(&expected)
    );
    let mut invalid = define(&c.w, 10, &thin_record(140, true));
    if let Op::Place { parent, .. } = &mut invalid {
        *parent = Ref::Node(c.w.ground);
    }
    let before = served_copy(&c.w).0;
    let got = c.edit(3, vec![invalid]).await;
    refused_as(
        &got,
        "kind.invalid",
        "normal definition admission still owns the batch",
    );
    let after = served_copy(&c.w).0;
    assert_eq!(before.version(), after.version());
    assert_eq!(before.tree().to_state(), after.tree().to_state());
}
