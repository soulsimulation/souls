//! #5735: diagnose the extra startup record without relaxing the original row-fact contract.
#![allow(clippy::disallowed_methods)]

include!("creator_restart/support.rs");

fn logged(w: &Seeded) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(&r).unwrap())
        .filter(|p| !p.effects.is_empty())
        .collect()
}
use std::collections::BTreeSet;

fn plan_world(d: &Path, seeded: bool) -> (String, BTreeMap<String, u64>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    for f in std::fs::read_dir(root.join("construction")).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_some_and(|x| x == "json") {
            std::fs::copy(&p, entries.join(p.file_name().unwrap())).unwrap();
        }
    }
    std::fs::copy(
        root.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    let text = std::fs::read_to_string(root.join("construction/deck_bay.json")).unwrap();
    let kind = replica::kinds::entry::entry_to_kind(&text).unwrap();
    let mut kinds = replica::kinds::Kinds::default();
    kinds.load(&[("deck_bay", kind.as_str())]);
    let def = kinds
        .admits()
        .into_keys()
        .find_map(|k| {
            kinds
                .get(&k)
                .filter(|d| d.name.as_str().starts_with("mars:deck_bay@"))
        })
        .expect("the deck bay's kind");
    let slots: Vec<(u64, String, [i64; 3])> = def
        .slots
        .iter()
        .map(|(n, s)| {
            (
                *n,
                s.name.as_ref().unwrap().as_str().to_owned(),
                s.at_mm.unwrap_or([0, 0, 0]),
            )
        })
        .collect();
    let numbers = slots.iter().map(|s| (s.1.clone(), s.0)).collect();
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    let ints = |v: &[i64]| json::Value::Arr(v.iter().map(|&x| num(x)).collect());
    let refs = [
        ("testworld-deck-bay@1", "mars:deck_bay"),
        ("testworld-frame-12ft@1", "mars:rack_upright_12ft"),
        ("testworld-deck-beam@1", "mars:deck_beam"),
        ("testworld-two-by-four@1", "mars:two_by_four"),
        ("testworld-plywood-sheet@1", "mars:plywood_sheet"),
        ("testworld-stair-flight@1", "mars:stair_flight"),
    ];
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => {
                for (r, name) in refs {
                    a.push(json::Value::Obj(vec![
                        ("ref".into(), json::Value::s(r)),
                        (
                            "hash".into(),
                            json::Value::s(&replica::encode::to_hex(&replica::ids::sha256(
                                format!("souls/testworld/{r}").as_bytes(),
                            ))),
                        ),
                        ("name".into(), json::Value::s(name)),
                        ("form".into(), json::Value::s("point")),
                    ]));
                }
            }
            ("things", json::Value::Arr(a)) if seeded => {
                let rows = slots
                    .iter()
                    .map(|(n, _, at)| {
                        json::Value::Obj(vec![
                            ("n".into(), num(*n as i64)),
                            ("at".into(), ints(at)),
                            ("yaw".into(), num(0)),
                            ("capacity".into(), num(1)),
                        ])
                    })
                    .collect();
                a.push(json::Value::Obj(vec![
                    ("id".into(), json::Value::s("deck-bay")),
                    ("def".into(), json::Value::s(refs[0].0)),
                    ("ref".into(), json::Value::s(refs[0].0)),
                    ("parent".into(), json::Value::Null),
                    ("pose".into(), ints(&[x, 0, z, 0])),
                    ("scale_ppm".into(), num(1_000_000)),
                    ("name".into(), json::Value::s("deck-bay")),
                    ("slots".into(), json::Value::Arr(rows)),
                ]));
            }
            _ => {}
        }
    }
    (f.to_json(), numbers)
}

struct Site {
    w: Seeded,
    _s: Served,
    socket: PathBuf,
    maker: Ws,
    actor: Actor,
    kinds: BTreeMap<String, Name>,
}

impl Site {
    async fn serve_plan(tag: &str, souls: u64, seeded: bool) -> Site {
        let d = scratch(tag);
        let (facts, _slots) = plan_world(&d, seeded);
        let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
        let w = seed_entries(
            &d,
            &facts,
            souls,
            ((x - 4_000) / 1000, (z - 5_000) / 1000),
            Some(&d.join("entries")),
        );
        let (c, actor) = creator(0xc5);
        static_creator(&w, c);
        let socket = d.join("s");
        let s = serve_with(&w, &socket, None);
        s.line("listening ", 120);
        let (url, tokens) = gateway(&socket, &[actor]).await;
        let maker = sign_in(&url, &tokens[0]).await;
        let (_, rules) = served_copy(&w);
        let kinds = rules
            .kinds
            .keys()
            .filter(|k| k.starts_with("mars:"))
            .map(|k| {
                let plain = replica::world_model::plain(k).to_owned();
                (plain, Name::new(k).unwrap())
            })
            .collect();
        Site {
            w,
            _s: s,
            socket,
            maker,
            actor,
            kinds,
        }
    }

    async fn edit_next(&mut self, sequence: &mut u64, ops: Vec<Op>) -> Got {
        for _ in 0..20 {
            *sequence += 1;
            let planned = served_copy(&self.w).0.version();
            let bytes = edit_batch_intent(&self.w, self.actor, *sequence, planned, ops.clone());
            let (got, _) = send(&mut self.maker, bytes).await;
            println!("the batch: {got:?}");
            if got.reason != "edit.stale" {
                return got;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        panic!("the edit stayed stale")
    }
}
struct RowPlan {
    places: Vec<(String, u64, String, Vec<String>)>,
}

impl RowPlan {
    fn read() -> RowPlan {
        let root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
        let text = std::fs::read_to_string(root.join("deck_row_2.json")).unwrap();
        let kind = replica::kinds::entry::entry_to_kind(&text).unwrap();
        let mut kinds = replica::kinds::Kinds::default();
        kinds.load(&[("deck_row_2", kind.as_str())]);
        let def = kinds
            .admits()
            .into_keys()
            .find_map(|k| {
                kinds
                    .get(&k)
                    .filter(|d| d.name.as_str().starts_with("mars:deck_row_2@"))
            })
            .expect("the row's kind");
        let entry = json::parse(&text).unwrap();
        let slots = entry.get("slots").unwrap();
        let mut places: Vec<(String, u64, String, Vec<String>)> = def
            .slots
            .iter()
            .map(|(n, s)| {
                let name = s.name.as_ref().unwrap().as_str().to_owned();
                let e = slots.get(&name).unwrap();
                let kind = e.get("kinds").unwrap().arr().unwrap()[0]
                    .str()
                    .unwrap()
                    .to_owned();
                let joins = e
                    .get("joins")
                    .and_then(json::Value::arr)
                    .unwrap_or(&[])
                    .iter()
                    .map(|j| j.get("to").unwrap().str().unwrap().to_owned())
                    .collect();
                (name, *n, kind, joins)
            })
            .collect();
        places.sort_by_key(|p| p.1);
        RowPlan { places }
    }

    fn number(&self, place: &str) -> u64 {
        self.places.iter().find(|p| p.0 == place).unwrap().1
    }

    fn kind(&self, place: &str) -> &str {
        &self.places.iter().find(|p| p.0 == place).unwrap().2
    }
}
fn into(site: &Site, name: u64, kind: &str, parent: Ref, slot: u64) -> Op {
    Op::Place {
        name,
        kind: site.kinds[kind].clone(),
        parent,
        at: Spot {
            slot: Some(slot),
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

fn the_row(site: &Site, name: u64) -> Op {
    let g = site.w.ground;
    Op::Place {
        name,
        kind: site.kinds["mars:deck_row_2"].clone(),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: v3(testworld::SITE_X * 1000, 0, testworld::YARD_Z * 1000),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

fn facts_for(
    w: &Seeded,
    row: Id,
    filled: &BTreeSet<u64>,
    all: &BTreeSet<u64>,
) -> (BTreeMap<u64, Vec<u64>>, BTreeSet<u64>) {
    let nums = |v: &Value| match v {
        Value::Array(a) => a
            .iter()
            .map(|x| match x {
                Value::Uint(n) => *n,
                _ => panic!("a place number: {x:?}"),
            })
            .collect::<Vec<u64>>(),
        _ => panic!("a list: {v:?}"),
    };
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        let fields = t.node(t.handle(row).unwrap()).unwrap().fields().clone();
        drop(copy);
        let waits = match fields.get(&sim::structure::F_WAITS) {
            Some(Value::Map(m)) => Some(
                m.iter()
                    .map(|(k, v)| (*k, nums(v)))
                    .collect::<BTreeMap<_, _>>(),
            ),
            _ => None,
        };
        let braced = fields
            .get(&sim::structure::F_BRACED)
            .map(|v| nums(v).into_iter().collect::<BTreeSet<_>>());
        if let (Some(waits), Some(braced)) = (waits, braced) {
            let empty: BTreeSet<u64> = all.difference(filled).copied().collect();
            if waits.keys().copied().collect::<BTreeSet<_>>() == empty {
                return (waits, braced);
            }
        }
        assert!(
            Instant::now() < end,
            "the row's facts for {} filled places are not written: {fields:?}",
            filled.len()
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn creator_row_restart_records_only_missing_geometry_then_is_idempotent() {
    let mut site = Site::serve_plan("creator-row-facts", 1, false).await;
    let plan = RowPlan::read();
    let all: BTreeSet<u64> = plan.places.iter().map(|p| p.1).collect();
    let frames = ["frame_1", "frame_2", "frame_3"];
    let mut sequence = 0;
    let got = site.edit_next(&mut sequence, vec![the_row(&site, 1)]).await;
    assert_eq!(got.kind, 1, "the empty row placed: {got:?}");
    let row = got.names[&1];
    let mut filled: BTreeSet<u64> = BTreeSet::new();
    let bay = |b: u64| -> Vec<String> {
        let mut out = Vec::new();
        for f in [b, b + 1] {
            out.push(format!("frame_{f}"));
        }
        for side in ["low_l", "low_r", "high_l", "high_r"] {
            out.push(format!("beam_{b}_{side}"));
        }
        out
    };
    let stages: [(&str, Vec<String>, &[&str]); 3] = [
        ("the empty row", vec![], &[]),
        ("bay 1's frames and beams", bay(1), &frames[..2]),
        (
            "bay 2's frames and beams too",
            bay(2).into_iter().filter(|p| p != "frame_2").collect(),
            &frames,
        ),
    ];
    for (stage, places, want_braced) in stages {
        if !places.is_empty() {
            let ops: Vec<Op> = places
                .iter()
                .enumerate()
                .map(|(k, p)| {
                    into(
                        &site,
                        k as u64 + 1,
                        plan.kind(p),
                        Ref::Node(row),
                        plan.number(p),
                    )
                })
                .collect();
            let got = site.edit_next(&mut sequence, ops).await;
            assert_eq!(got.kind, 1, "{stage}: placed: {got:?}");
            filled.extend(places.iter().map(|p| plan.number(p)));
        }
        let (waits, braced) = facts_for(&site.w, row, &filled, &all);
        println!("{stage}: waits {waits:?}, braced {braced:?}");
        assert_eq!(
            braced,
            want_braced.iter().map(|f| plan.number(f)).collect(),
            "{stage}: the braced frames"
        );
        // The refused first (nothing changes), then those taken, each in its own batch.
        let mut order: Vec<&(String, u64, String, Vec<String>)> = plan
            .places
            .iter()
            .filter(|p| !filled.contains(&p.1))
            .collect();
        order.sort_by_key(|p| waits[&p.1].is_empty());
        for (name, n, kind, own) in order {
            let wait = &waits[n];
            if frames.contains(&name.as_str()) {
                assert!(
                    wait.is_empty(),
                    "{stage}: a standing place waits on nothing"
                );
                continue;
            }
            let got = site
                .edit_next(
                    &mut sequence,
                    vec![into(&site, 1, kind, Ref::Node(row), *n)],
                )
                .await;
            if wait.is_empty() {
                assert_eq!(
                    got.kind, 1,
                    "{stage}: {name} waits on nothing, taken: {got:?}"
                );
                filled.insert(*n);
                // Written right after the edit, before the next is made.
                facts_for(&site.w, row, &filled, &all);
            } else {
                refused_as(
                    &got,
                    "support.none",
                    &format!("{stage}: {name} waits on {wait:?}"),
                );
                let own: Vec<u64> = own.iter().map(|o| plan.number(o)).collect();
                assert!(
                    wait.iter().all(|w| !filled.contains(w) && own.contains(w)),
                    "{stage}, {name}: waits on empty places it joins: {wait:?}"
                );
            }
        }
    }
    // A restart: the facts are as they were, and the start writes nothing.
    let held = facts_for(&site.w, row, &filled, &all);
    let before = logged(&site.w).len();
    let before_copy = served_copy(&site.w).0;
    let mut expected = before_copy.tree().to_state();
    let Site { w, _s, socket, .. } = site;
    drop(_s);
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(
        facts_for(&w, row, &filled, &all),
        held,
        "the facts after a restart"
    );
    let first = logged(&w);
    println!("restart counts: before={before}, first={}", first.len());
    use replica::effects::{Body, Cause, Change};
    use sim::ground::scene::{F_SOLIDS, solids_for_entry, solids_under};
    let entries: BTreeMap<_, _> = seeded_entries(&w).into_iter().collect();
    let after_copy = served_copy(&w).0;
    let mut kinds = BTreeMap::<String, usize>::new();
    let mut changed = BTreeSet::new();
    for part in &first[before..] {
        for effect in &part.effects {
            assert_eq!(effect.envelope.cause, Cause::World);
            assert_eq!(effect.envelope.actor, Actor::World);
            assert_eq!(effect.envelope.sequence, expected.next);
            expected.next += 1;
            let Body::Changes(changes) = &effect.body else {
                panic!("only geometry Sets");
            };
            for record in changes {
                let Change::Set {
                    node,
                    field,
                    to,
                    by,
                } = &record.change
                else {
                    panic!("only geometry Sets");
                };
                assert_eq!(*field, F_SOLIDS);
                assert!(by.is_none());
                assert!(changed.insert(*node), "each newly recorded shape once");
                let old = expected.nodes.get_mut(node).unwrap();
                let plain = replica::world_model::plain(old.kind.as_str()).to_owned();
                assert_eq!(
                    old.fields.get(field),
                    None,
                    "runtime creator part has no geometry"
                );
                assert_eq!(
                    solids_for_entry(&entries[&plain]).unwrap().as_ref(),
                    Some(to)
                );
                // This is the same public scene reader consumed by Town's rebuild, not a viewer box.
                let boxes = |copy: &replica::apply::Replica| {
                    let t = copy.tree();
                    solids_under(t, t.handle(*node).unwrap(), t.handle(w.ground).unwrap()).unwrap()
                };
                let before_boxes = boxes(&before_copy);
                let after_boxes = boxes(&after_copy);
                assert!(
                    before_boxes.is_empty(),
                    "no runtime scene shape for {plain}"
                );
                assert!(
                    !after_boxes.is_empty(),
                    "restart adds the actual scene shape for {plain}"
                );
                println!(
                    "geometry kind={plain} before={} after={} value={to:?}",
                    before_boxes.len(),
                    after_boxes.len()
                );
                *kinds.entry(plain).or_default() += 1;
                old.fields.insert(*field, to.clone());
            }
        }
    }
    // Characterize the observed gap if present; the original no-write assertion below must still pass.
    if !kinds.is_empty() {
        assert_eq!(
            kinds,
            BTreeMap::from([
                ("mars:deck_beam".into(), 8),
                ("mars:two_by_four".into(), 10),
                ("mars:plywood_sheet".into(), 2),
            ])
        );
    }
    assert_eq!(
        after_copy.tree().to_state(),
        expected,
        "only the exact missing field12 facts and their sequence increments change"
    );
    println!("exact startup geometry changes: {kinds:?}");
    drop(s);
    let second = serve_with(&w, &socket, None);
    second.line("listening ", 120);
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(
        facts_for(&w, row, &filled, &all),
        held,
        "the facts after a second restart"
    );
    let after_second = logged(&w);
    println!("second restart count={}", after_second.len());
    assert_eq!(
        after_second.len(),
        first.len(),
        "the second start writes nothing"
    );
    assert_eq!(
        served_copy(&w).0.tree().to_state(),
        expected,
        "the full canonical state is stable on second restart"
    );
    assert_eq!(first.len(), before, "the start writes nothing");
}
