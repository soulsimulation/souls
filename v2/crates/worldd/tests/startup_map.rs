//! #5735 B1: startup maps retain the admitted resting geometry.
//! These tests use fresh synthetic worlds and read every body row, including parts with no effects.
#![allow(clippy::disallowed_methods)]

include!("startup_map/support.rs");

fn scratch(tag: &str) -> PathBuf {
    let root = std::env::var_os("SOULS_TEST_SCRATCH").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.local/walk-map"),
        PathBuf::from,
    );
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = root.join(format!("{tag}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}

fn p(x: i64, z: i64) -> Vec3 {
    Vec3::new(-36 * M + x, 0, 30 * M + z)
}

/// The same two-grip load rule on a crate, without assembly roles or joint rules.
fn crate_entry() -> json::Value {
    json::parse(
        r#"{
      "format":"souls-entry/1", "kind":"test:crate", "owner":"thing",
      "points": {
        "left":{"role":"grip","at_mm":[0,300,-1000]},
        "middle":{"role":"grip","at_mm":[0,300,0]},
        "right":{"role":"grip","at_mm":[0,300,1000]}
      },
      "geometry":{"bounds_mm":[600,600,2000],"solids_mm":[[0,0,300,1000,0,0,600]]},
      "motion":{"how":"two_hands"}, "loose":{"ever":true}
    }"#,
    )
    .unwrap()
}

/// A supported low beam, a free-standing frame, and a crate, away from the test world's buildings.
fn facts(d: &Path, recorded_solids: bool) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    for f in std::fs::read_dir(root.join("construction")).unwrap() {
        let path = f.unwrap().path();
        if path.extension().is_some_and(|s| s == "json") {
            std::fs::copy(&path, entries.join(path.file_name().unwrap())).unwrap();
        }
    }
    std::fs::copy(
        root.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    std::fs::write(entries.join("crate.json"), crate_entry().to_json()).unwrap();
    std::fs::write(
        entries.join("supports.json"),
        r#"{
      "format":"souls-entry/1", "kind":"test:supports", "owner":"thing",
      "slots":{"load":{"admits":"thing","kinds":["mars:rack_beam"],"most":1,"at_mm":[0,400,0]}},
      "geometry":{"under":"open","bounds_mm":[200,400,2800],
        "solids_mm":[[0,-1300,100,100,0,0,400],[0,1300,100,100,0,0,400]]},
      "motion":{"how":"fixed"}
    }"#,
    )
    .unwrap();
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |n: i64| json::Value::Int(i128::from(n));
    for (key, value) in top.iter_mut() {
        if let ("kinds", json::Value::Arr(kinds)) = (key.as_str(), &mut *value) {
            for (r, kind) in [("crate@1", "test:crate"), ("supports@1", "test:supports")] {
                kinds.push(
                    json::parse(&format!(
                        r#"{{"ref":"{r}","hash":"{}","name":"{kind}","form":"point"}}"#,
                        replica::encode::to_hex(&replica::ids::sha256(r.as_bytes()))
                    ))
                    .unwrap(),
                );
            }
        }
        if let ("things", json::Value::Arr(things)) = (key.as_str(), value) {
            for (name, kind, parent, at) in [
                ("supports", "supports@1", None, [-36_000, 0, 30_000, 0]),
                (
                    "low",
                    "testworld-rack-beam@1",
                    Some("supports"),
                    [0, 400, 0, 0],
                ),
                (
                    "standing",
                    "testworld-rack-upright@1",
                    None,
                    [-30_000, 0, 30_000, 0],
                ),
                ("crate", "crate@1", None, [-36_000, 0, 38_000, 0]),
            ] {
                let mut fields = vec![
                    ("id".into(), json::Value::s(name)),
                    ("ref".into(), json::Value::s(kind)),
                    ("def".into(), json::Value::s(kind)),
                    (
                        "parent".into(),
                        parent.map_or(json::Value::Null, json::Value::s),
                    ),
                    ("pose".into(), json::Value::Arr(at.map(num).to_vec())),
                    ("scale_ppm".into(), num(1_000_000)),
                    ("name".into(), json::Value::s(name)),
                ];
                if name == "crate" && recorded_solids {
                    fields.push((
                        "solids".into(),
                        json::parse("[[0,0,300,1000,0,0,600,5,0]]").unwrap(),
                    ));
                }
                if name == "standing" {
                    fields.push((
                        "solids".into(),
                        json::parse("[[-571,0,38,38,0,0,2438,5,0],[571,0,38,38,0,0,2438,5,0]]")
                            .unwrap(),
                    ));
                }
                if name == "supports" {
                    fields.push((
                        "solids".into(),
                        json::parse("[[0,-1300,100,100,0,0,400,5,0],[0,1300,100,100,0,0,400,5,0]]")
                            .unwrap(),
                    ));
                }
                if name == "low" {
                    fields.push(("slot".into(), json::parse(r#"{"n":1}"#).unwrap()));
                }
                if name == "supports" {
                    fields.push((
                        "slots".into(),
                        json::parse(r#"[{"n":1,"at":[0,400,0],"yaw":0,"capacity":1}]"#).unwrap(),
                    ));
                }
                things.push(json::Value::Obj(fields));
            }
        }
    }
    f.to_json()
}

struct Case {
    w: Seeded,
    _process: Option<Served>,
    hands: Vec<Hand>,
}

impl Case {
    fn new(tag: &str) -> Self {
        Self::with_solids(tag, true)
    }

    fn with_solids(tag: &str, recorded_solids: bool) -> Self {
        let d = scratch(tag);
        let text = facts(&d, recorded_solids);
        let w = seed_entries(&d, &text, 3, (-42, 35), Some(&d.join("entries")));
        let socket = d.join("s");
        let process = serve_with(&w, &socket, None);
        process.line("listening ", 120);
        let hands = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
        let mut c = Self {
            w,
            _process: Some(process),
            hands,
        };
        for i in 0..3 {
            c.walk(i, p(-6 * M + i as i64 * 2 * M, 5 * M));
        }
        c
    }

    fn walk(&mut self, hand: usize, to: Vec3) -> Got {
        let got = self.aim(hand, to);
        assert_eq!(got.kind, 1, "walk: {}", got.why);
        got
    }

    fn aim(&mut self, hand: usize, to: Vec3) -> Got {
        self.hands[hand].walk_to(self.w.ground, to);
        socket_end(&mut self.hands[hand].s)
    }
}

#[test]
fn b1_a_walker_goes_round_a_seated_low_beam_and_standing_frame() {
    let mut c = Case::new("b1");
    for (at, half) in [
        (p(0, 0), [25_500, 1_371_500]),
        (p(6 * M + 571_500, 0), [38_000, 38_000]),
    ] {
        c.walk(2, Vec3::new(at.x - 2 * M, 0, at.z));
        let before = logged(&c.w).len();
        c.walk(2, Vec3::new(at.x + 2 * M, 0, at.z));
        let body = body_of(&c.w, c.w.souls[2]);
        let rows: Vec<_> = logged(&c.w)[before..]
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
                "B1: body inside resting part outline: {row:?}"
            );
        }
    }
}
