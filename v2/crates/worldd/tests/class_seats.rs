//! #6607: a body of every size class takes a seat at the party of the E502 rehearsal (#5451), where three medium
//! guests were refused at every bench (`place-no-stand-point`) and only the host joined. The scene is join-once's
//! `party` case (`tools/playtest/join-once/cases.mjs`) exported to facts: a party table with a bench along each side.
//!
//! The cause: a seat's stand point is placed for a standard body (moved clear at registration), and the check that a
//! body can rise from a seat (`sim::slots::rise_point`) searched only along the seat's exit, from the slot through
//! the stand point. A larger class's ground is cut its own clearance from each thing, and here the exit runs toward
//! the table: the benches' stand points are moved clear past the table's corners, and the cake's slot is its own
//! stand point, facing the table. So no point on the exit held a medium, large or giant body, though such ground lay
//! beside the stand point. Now the search goes round the stand point too, out to the same bound (the class's radius).
//!
//! - In process: every seat as `worldd serve` registers it ([`worldd::places::register`]), and whether a body of each
//!   class rises from it, as the sit's own check asks before it seats anyone.
//! - Served: one world per class, as `worldd serve` runs it; a Soul walks to a start west of the table, puts on a
//!   body of its class (`life:wear`), walks in it to an open point on the grass, and joins the party as a guest
//!   (`eden:join_the_party`, the form the client's `join` sends): it ends seated, and then leaves
//!   (`eden:leave_the_party`): it rises.
//!
//! `cargo test -p worldd --test class_seats -- --nocapture` from `v2/` (the served test: four worlds at once, about
//! half a minute).

// A real process on the real clock: the waits are real time.
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use replica::effects::Actor;
use replica::encode::{Name, Value, decode, encode, from_hex};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Pose, Support};
use replica::rules::json::{self, Value as Json};
use sim::controller::Stance;
use worldd::answers;

mod world_child;
use world_child::SpawnWorld;

/// The party table's id in the facts.
const TABLE: &str = "e_5f056e19";

/// The party scene's facts. Its flat ground's four tiles are one tile, stored once without its heights (all 0).
fn party_facts() -> String {
    let path = format!(
        "{}/tests/fixtures/party-benches.facts.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let f = json::parse(&text).unwrap();
    let classes = f
        .get("ground")
        .and_then(|g| g.get("tiles"))
        .and_then(Json::arr)
        .and_then(|t| t.first())
        .and_then(|t| t.get("classes"))
        .and_then(Json::str)
        .unwrap()
        .to_owned();
    // 16,900 zero bytes (130 × 130 heights), in base64.
    let heights = "A".repeat(16_900 / 3 * 4) + "AA==";
    let tiles: Vec<String> = [(-1, -1), (0, -1), (-1, 0), (0, 0)]
        .iter()
        .map(|(x, z)| {
            format!(r#"{{"tx":{x},"tz":{z},"heights":"{heights}","classes":"{classes}"}}"#)
        })
        .collect();
    let start = text.find(r#""tiles":["#).unwrap();
    let end = start + text[start..].find(']').unwrap() + 1;
    format!(
        "{}\"tiles\":[{}]{}",
        &text[..start],
        tiles.join(","),
        &text[end..]
    )
}

fn entries(dir: &Path, out: &mut Vec<(String, Json)>) {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            entries(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            let Ok(v) = json::parse(&std::fs::read_to_string(&p).unwrap()) else {
                continue;
            };
            if v.get("format").and_then(Json::str) == Some("souls-entry/1")
                && let Some(k) = v.get("kind").and_then(Json::str)
            {
                out.push((k.to_owned(), v.clone()));
            }
        }
    }
}

/// A seat (its thing's facts id and its slot) and where a body rises from it, mm, if anywhere.
type Rise = (String, u64, Option<(i64, i64)>);

/// Each seat of the party scene as `worldd serve` registers it (the thing's facts id and the slot), and whether a body
/// of `size` rises from it (`sim::slots::rise_point` on the class's ground): where it would stand, mm, or `None`.
fn rises(size: Size) -> Vec<Rise> {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = party_facts();
    let mut found = Vec::new();
    entries(Path::new(&format!("{root}/content/kinds")), &mut found);
    let _ = import_eden::clear_stand_points(&import_eden::load(&text).unwrap(), &mut found);
    let texts: Vec<(String, String)> = found
        .iter()
        .map(|(k, e)| (k.clone(), e.to_json()))
        .collect();
    let im = import_eden::load_with(&text, &texts).unwrap();
    let names: BTreeMap<Id, String> = im.nodes.iter().map(|(k, v)| (*v, k.clone())).collect();
    let ground = im.nodes["ground"];
    let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let mut town = sim::walk::town::Town::new(
        im.tree,
        ground,
        sim::links::Doors::new(header, im.rules, next),
    )
    .unwrap();
    town.prepare_classes([Size::Standard, size]).unwrap();
    let (places, ..) = worldd::places::register(&mut town, &found);
    let body = Id::new(Scope([0xc1; 16]), 1).unwrap();
    let build = Build {
        size,
        ..Build::STANDARD
    };
    places
        .iter()
        .map(|p| {
            let floor = town.surfaces_for(size).and_then(|s| s.get(&p.floor));
            let at = floor
                .and_then(|f| sim::slots::rise_point(f, p, body, build, &|_| false).ok())
                .flatten()
                .map(|q| (q.x / 1000, q.z / 1000));
            (names[&p.thing].clone(), p.place.slot, at)
        })
        .collect()
}

/// #7671: the published place classes agree with the planner's own answer on the party scene. For every place and every
/// class, a body of that class standing west of the table asks the planner's rule for where a walk before a sit ends
/// (`View::walk_end`, with the sit's reach for its class) and its route there (`View::plan`): the fact names the class
/// as unable exactly when the planner finds no end; here no place is out of any class's reach.
#[test]
fn the_place_classes_fact_agrees_with_the_planner() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = party_facts();
    let mut found = Vec::new();
    entries(Path::new(&format!("{root}/content/kinds")), &mut found);
    let _ = import_eden::clear_stand_points(&import_eden::load(&text).unwrap(), &mut found);
    let texts: Vec<(String, String)> = found
        .iter()
        .map(|(k, e)| (k.clone(), e.to_json()))
        .collect();
    let im = import_eden::load_with(&text, &texts).unwrap();
    let ground = im.nodes["ground"];
    let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let mut town = sim::walk::town::Town::new(
        im.tree,
        ground,
        sim::links::Doors::new(header, im.rules, next),
    )
    .unwrap();
    let sizes = [Size::Standard, Size::Medium, Size::Large, Size::Giant];
    town.prepare_classes(sizes).unwrap();
    let (places, ..) = worldd::places::register(&mut town, &found);
    let fact = worldd::place_classes::PlaceClasses::of(&mut town, &found, &places);
    let frame = replica::pose::Frame {
        node: ground,
        slot: None,
    };
    let mut ends = 0;
    for size in sizes {
        let build = Build {
            size,
            ..Build::STANDARD
        };
        let surface = &town.surfaces_for(size).unwrap()[&ground];
        let body = surface
            .place_built(
                Id::new(Scope([0xc2; 16]), 1).unwrap(),
                frame,
                replica::pose::Vec3::new(-5_000_000, 0, -1_000_000),
                replica::pose::Quat::IDENTITY,
                build,
            )
            .expect("a body of the class west of the table");
        let view = town.view_for_size(size).unwrap();
        let reach = skills::form_runner::SIT_REACH + size.reach_more_mm() * 1000;
        for p in &places {
            let end = p.walk_end().unwrap();
            let planner = view
                .walk_end(p.floor, end, reach, None, None, None, Some(&body))
                .and_then(|(floor, to)| view.plan(&body, floor, to).map_err(|r| r.detail))
                .and_then(|legs| {
                    if legs.is_empty() {
                        Err("no route".into())
                    } else {
                        Ok(legs)
                    }
                });
            println!(
                "{} | slot {} | {}: planner {:?}, fact cannot {}",
                replica::world_model::show(p.thing),
                p.place.slot,
                size.name(),
                planner.as_ref().map(|legs| legs.len()),
                fact.cannot(p.thing, p.place.slot, size)
            );
            assert_eq!(
                fact.cannot(p.thing, p.place.slot, size),
                planner.is_err(),
                "the fact and the planner disagree on a {} body at {} slot {}",
                size.name(),
                replica::world_model::show(p.thing),
                p.place.slot
            );
            ends += usize::from(planner.is_ok());
        }
    }
    assert_eq!(
        ends,
        places.len() * sizes.len(),
        "every class reaches every place"
    );
    assert_eq!(fact.counts().0, 0, "no place is listed");
}

/// Every seat of the scene, the cake's standing place and the benches' four seats, holds a body of `size` rising.
fn every_seat_holds(size: Size) {
    let rows = rises(size);
    for (thing, slot, at) in &rows {
        println!("RISE {} | {thing} slot {slot} | {at:?}", size.name());
    }
    assert_eq!(rows.len(), 5, "the cake's place and four bench seats");
    let none: Vec<_> = rows.iter().filter(|r| r.2.is_none()).collect();
    assert!(
        none.is_empty(),
        "a {} body rises nowhere from {none:?}",
        size.name()
    );
}

#[test]
fn a_standard_body_rises_from_every_party_seat() {
    every_seat_holds(Size::Standard);
}

/// Before the fix: no seat (`None` at all five).
#[test]
fn a_medium_body_rises_from_every_party_seat() {
    every_seat_holds(Size::Medium);
}

/// Before the fix: no seat.
#[test]
fn a_large_body_rises_from_every_party_seat() {
    every_seat_holds(Size::Large);
}

/// Before the fix: no seat.
#[test]
fn a_giant_body_rises_from_every_party_seat() {
    every_seat_holds(Size::Giant);
}

/// The search's worst case (#6607 review): a giant at each seat with every point taken, so the rise looks along the
/// exit and all the way round. How many points it tries (each looked up on the class's ground), and how long it takes
/// here, printed; the count is the bound `sim::slots::rise_point_by` states.
#[test]
fn a_rise_that_finds_nothing_tries_a_bounded_number_of_points() {
    let size = Size::Giant;
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = party_facts();
    let mut found = Vec::new();
    entries(Path::new(&format!("{root}/content/kinds")), &mut found);
    let _ = import_eden::clear_stand_points(&import_eden::load(&text).unwrap(), &mut found);
    let texts: Vec<(String, String)> = found
        .iter()
        .map(|(k, e)| (k.clone(), e.to_json()))
        .collect();
    let im = import_eden::load_with(&text, &texts).unwrap();
    let ground = im.nodes["ground"];
    let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let mut town = sim::walk::town::Town::new(
        im.tree,
        ground,
        sim::links::Doors::new(header, im.rules, next),
    )
    .unwrap();
    town.prepare_classes([Size::Standard, size]).unwrap();
    let (places, ..) = worldd::places::register(&mut town, &found);
    let body = Id::new(Scope([0xc1; 16]), 1).unwrap();
    let build = Build {
        size,
        ..Build::STANDARD
    };
    let steps = sim::slots::rise_bound(build) / sim::slots::RISE_STEP;
    let most = steps + 1 + steps * (sim::slots::RISE_WAYS - 1);
    for p in &places {
        let floor = &town.surfaces_for(size).unwrap()[&p.floor];
        let tried = std::cell::Cell::new(0i64);
        let started = Instant::now();
        let frame = replica::pose::Frame {
            node: p.floor,
            slot: None,
        };
        // Each point is looked up on the ground as an untaken one is, then called taken.
        let r = sim::slots::rise_point(floor, p, body, build, &|q| {
            tried.set(tried.get() + 1);
            let _ = floor.place_built(body, frame, q, p.facing, build);
            true
        })
        .unwrap();
        println!(
            "SEARCH giant | slot {} | {} points | {} µs",
            p.place.slot,
            tried.get(),
            started.elapsed().as_micros()
        );
        assert_eq!(r, None);
        assert_eq!(tried.get(), most, "every point within the bound, once");
    }
}

// ---- Served ----

fn scratch(tag: &str) -> PathBuf {
    // Short: a Unix socket's path is at most 104 bytes on macOS.
    let d = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("a scratch folder");
    d
}

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `worldd seed` from the facts `text` with the kind library as entries, one Soul born at `at` (`x,z` m), and a
/// catalogue of one preset of `class`, then `worldd serve`: the server, its socket's path and the Soul's body.
fn serve(d: &Path, text: &str, at: &str, class: &str, height: i64) -> (Served, PathBuf, Id) {
    let path = d.join("facts.json");
    std::fs::write(&path, text).unwrap();
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let dir = d.join("w");
    let out = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["seed", "--facts"])
        .arg(&path)
        .arg("--dir")
        .arg(&dir)
        .args(["--entries", &format!("{root}/content/kinds")])
        .args(["--souls", "1", "--at", at])
        .output()
        .expect("seed runs");
    assert!(
        out.status.success(),
        "seed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    std::fs::write(
        dir.join("bodies.json"),
        format!(
            r#"{{"format":"souls/bodies/1","bodies":[{{"preset":"{class}","hash":"{}","size":"{class}","height":{height},"hover":0}}]}}"#,
            "66".repeat(32)
        ),
    )
    .unwrap();
    let meta = json::parse(&std::fs::read_to_string(dir.join("world.json")).unwrap()).unwrap();
    let scope: [u8; 16] = from_hex(meta.get("souls_scope").and_then(Json::str).unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let socket = d.join("s");
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["serve", "--dir"])
        .arg(&dir)
        .arg("--socket")
        .arg(&socket)
        .args(["--machine", "test-machine"])
        .env_remove("WORLDD_STORE")
        .env_remove("DIRECTORY_STORE_URL")
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .spawn_world()
        .expect("worldd serve starts");
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let served = Served(child);
    let mut line = String::new();
    while out.read_line(&mut line).unwrap() > 0 && !line.contains("listening ") {
        line.clear();
    }
    std::thread::spawn(move || for _ in out.lines().map_while(Result::ok) {});
    (served, socket, Id::new(Scope(scope), 1).unwrap())
}

fn connect(socket: &Path) -> UnixStream {
    let end = Instant::now() + Duration::from_secs(60);
    let s = loop {
        match UnixStream::connect(socket) {
            Ok(s) => break s,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("the socket: {e}"),
        }
    };
    s.set_read_timeout(Some(Duration::from_secs(120))).unwrap();
    s
}

fn int(v: i64) -> Value {
    u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
}

/// Sends one intent of `body`'s on the world's socket and reads its end: `Ok` done, or the refusal's name and words.
fn act(
    s: &mut UnixStream,
    lineage: Scope,
    body: Id,
    sequence: u64,
    verb: &str,
    target: Option<Id>,
    parameters: BTreeMap<u64, Value>,
) -> Result<(), String> {
    let i = Intent {
        actor: Actor::Soul(body),
        verb: Name::new(verb).unwrap(),
        target: target.map(Target::Node),
        parameters,
        sequence,
        basis: Version {
            lineage,
            zone: Id::new(lineage, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    s.write_all(&bytes).unwrap();
    loop {
        let mut len = [0u8; 4];
        s.read_exact(&mut len).expect("an answer");
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        s.read_exact(&mut frame).unwrap();
        let Value::Map(mut f) = decode(&frame).unwrap().value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = f.remove(&2) else {
            continue;
        };
        match (a.get(&3), a.get(&4)) {
            (Some(Value::Uint(1)), _) => return Ok(()),
            (Some(Value::Uint(2)), Some(Value::Text(t))) => {
                let words = match a.get(&8) {
                    Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                    _ => String::new(),
                };
                return Err(format!("{} ({words})", t.as_str()));
            }
            _ => {}
        }
    }
}

/// One world of `class`: its Soul walks to a start west of the table, puts on its body, walks to an open point in it,
/// joins as a guest and leaves.
fn joins(class: &str, height: i64) -> Result<(), String> {
    let text = party_facts();
    let im = import_eden::load(&text).expect("the scene loads");
    let d = scratch(&format!("c6607{}", &class[..2]));
    let (served, socket, body) = serve(&d, &text, "-5,-1", class, height);
    let lineage = im.nodes["world"].scope();
    let mut s = connect(&socket);
    let to = BTreeMap::from([(
        1,
        Value::Array(vec![int(-5_000_000), int(0), int(1_000_000)]),
    )]);
    let out = (|| {
        act(
            &mut s,
            lineage,
            body,
            1,
            "eden:walk",
            Some(im.nodes["ground"]),
            to,
        )
        .map_err(|e| format!("never at its start: {e}"))?;
        if class != "standard" {
            let words = BTreeMap::from([(
                worldd::words::WORDS,
                Value::Bytes(class.as_bytes().to_vec()),
            )]);
            let mut worn = Err(String::new());
            for n in 0..10 {
                std::thread::sleep(Duration::from_secs(1));
                worn = act(
                    &mut s,
                    lineage,
                    body,
                    2 + n,
                    skills::wear::VERB,
                    None,
                    BTreeMap::from([(1, Value::Map(words.clone()))]),
                );
                if !worn
                    .as_ref()
                    .is_err_and(|e| e.starts_with("body-change-stale"))
                {
                    break;
                }
            }
            worn.map_err(|e| format!("never in its body: {e}"))?;
        }
        // In its own body, a walk to an open point on the grass, 3.5 m on: it arrives (the walk is done, not refused).
        let open = BTreeMap::from([(
            1,
            Value::Array(vec![int(-5_000_000), int(0), int(4_500_000)]),
        )]);
        act(
            &mut s,
            lineage,
            body,
            15,
            "eden:walk",
            Some(im.nodes["ground"]),
            open,
        )
        .map_err(|e| format!("never at the open point: {e}"))?;
        // #6607's first criterion: it stops within the reach a standard body's walk gets (`skills::route::AT_GOAL`).
        let (pose, _) = last_row(&d.join("w"), |_| true)?;
        let (dx, dz) = (pose.position.x + 5_000_000, pose.position.z - 4_500_000);
        let off =
            (i128::from(dx) * i128::from(dx) + i128::from(dz) * i128::from(dz)).isqrt() as i64;
        println!("ARRIVE {class} | {off} µm from the open point");
        if off > skills::route::AT_GOAL {
            return Err(format!(
                "stopped {off} µm from the open point, past a standard body's {} µm",
                skills::route::AT_GOAL
            ));
        }
        act(
            &mut s,
            lineage,
            body,
            20,
            "eden:join_the_party",
            Some(im.nodes[TABLE]),
            BTreeMap::new(),
        )?;
        // Seated: its last row is held in a seat, sitting.
        last_row(&d.join("w"), |(pose, stance)| {
            pose.support == Support::Slot && *stance == Some(Stance::Sit)
        })
        .map_err(|e| format!("joined, but not seated: {e}"))?;
        // And rises from its seat again, on its class's ground.
        act(
            &mut s,
            lineage,
            body,
            21,
            "eden:leave_the_party",
            Some(im.nodes[TABLE]),
            BTreeMap::new(),
        )
        .map_err(|e| format!("seated, but never rose: {e}"))
    })();
    drop(served);
    let _ = std::fs::remove_dir_all(&d);
    out
}

/// The one body's last row in the served world's log under `dir`, once `ok` holds of it (within 10 s): its pose and
/// its stance in a seat. Its words when no row holds.
fn last_row(
    dir: &Path,
    ok: impl Fn(&(Pose, Option<Stance>)) -> bool,
) -> Result<(Pose, Option<Stance>), String> {
    let end = Instant::now() + Duration::from_secs(10);
    let mut last = None;
    loop {
        let bytes = std::fs::read(dir.join("log")).map_err(|e| e.to_string())?;
        let parts = sim::log::recover(&bytes).map_err(|e| format!("{e:?}"))?;
        for r in parts
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
        {
            let Ok(p) = replica::effects::Part::read(&r) else {
                continue;
            };
            if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
                for (_, pose, stance) in rows.iter().filter_map(worldd::bodies::read_row) {
                    last = Some((pose, stance));
                }
            }
        }
        match last.take() {
            Some(row) if ok(&row) => return Ok(row),
            row if Instant::now() >= end => return Err(format!("its last row: {row:?}")),
            _ => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Before the fix the medium, large and giant guests were refused `place-no-stand-point`, as in the rehearsal.
#[test]
fn a_guest_of_every_class_joins_and_leaves_the_party() {
    let classes = [
        ("standard", 1_750),
        ("medium", 2_000),
        ("large", 2_500),
        ("giant", 5_000),
    ];
    let ends: Vec<Result<(), String>> = std::thread::scope(|sc| {
        let runs: Vec<_> = classes
            .iter()
            .map(|&(c, h)| sc.spawn(move || joins(c, h)))
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let mut wrong = Vec::new();
    for ((class, _), end) in classes.iter().zip(&ends) {
        println!("JOIN {class} | {end:?}");
        if let Err(e) = end {
            wrong.push(format!("{class}: {e}"));
        }
    }
    assert!(wrong.is_empty(), "guests not seated:\n{}", wrong.join("\n"));
}
