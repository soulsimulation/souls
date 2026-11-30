//! #5581: which carries a restart keeps, at exact places in a served world's log. A crew's lift and its set-down (or
//! its set-in) are played once on a world that writes checkpoints often; its log is then cut after chosen records, and
//! each cut started twice: from the first checkpoint with the whole log applied, and from the newest checkpoint the cut
//! has. Both starts must decide the same. Held, its lift ended, the load is kept, its holds as they were; on its way up,
//! down or in, it is set down by name, though its node is where its carriers have the frame.

use super::grips::{crew_at, field, grips_world, places_north, rail_at, said, serve_with};
use super::hoist::wait_word;
use super::*;
use sim::activity::carry::grips::{self, Holds};
use sim::log::{HEAD_LEN, HEADER_LEN};

/// What a start makes of the carry: the reasons it broke off for since, its holds, and where its load went down.
type Found = (Vec<String>, Option<Holds>, Option<Pose>);

/// Each record of `log`: the byte it ends at, and its effects (none for an input).
fn records(log: &[u8]) -> Vec<(usize, Vec<Effect>)> {
    let mut end = HEADER_LEN;
    let found = sim::log::recover(log).expect("the log reads").records;
    let mut out = Vec::new();
    for r in found {
        end += HEAD_LEN + r.len();
        let effects = match sim::recorder::is_input(&r) {
            true => Vec::new(),
            false => Part::read(&r).map(|p| p.effects).unwrap_or_default(),
        };
        out.push((end, effects));
    }
    out
}

/// Copies every checkpoint in `from` that `to` has not got: the world keeps only its newest few.
fn save_checkpoints(from: &Path, to: &Path) {
    for f in std::fs::read_dir(from).into_iter().flatten().flatten() {
        let name = f.file_name();
        let whole = name
            .to_str()
            .and_then(|n| n.strip_prefix("ckpt-"))
            .is_some_and(|n| n.len() == 20 && n.bytes().all(|b| b.is_ascii_digit()));
        let part = to.join("part");
        if whole && !to.join(&name).exists() && std::fs::copy(f.path(), &part).is_ok() {
            std::fs::rename(&part, to.join(&name)).unwrap();
        }
    }
}

/// Copies folder `from` to `to`, without what the world makes from its log (it may be past a cut).
fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for f in std::fs::read_dir(from).unwrap().flatten() {
        let name = f.file_name();
        let made = ["checkpoints", "stream-backup", ".stream-recovery-store"];
        let made = made
            .iter()
            .chain(&["history", "views", "health.json", "log"]);
        if made.into_iter().any(|m| name == **m) {
            continue;
        }
        let at = to.join(&name);
        match f.file_type().unwrap() {
            t if t.is_dir() => copy(&f.path(), &at),
            t if t.is_file() => drop(std::fs::copy(f.path(), &at).unwrap()),
            _ => {}
        }
    }
}

/// Plays one carry of `load` by a crew standing at `places`, born in a row from (`born` m, -18 m), lifted by `lift` and ended by `end` (its first
/// word `began`, its last `ended`), then cuts and starts its log as the module says.
#[allow(clippy::too_many_arguments)]
async fn cuts(
    tag: &str,
    load: &str,
    born: i64,
    places: Vec<Vec3>,
    lift: &str,
    end: (&str, BTreeMap<u64, Value>),
    began: &str,
    ended: &str,
) {
    let d = scratch(tag);
    let facts = grips_world(&d);
    let (dir, ids, first) =
        seed_and_serve(&d, &facts, (born, -18), &d.join("s0"), places.len() as u64);
    first.line("listening ", 180);
    drop(first);
    let saved = d.join("saved");
    std::fs::create_dir_all(&saved).unwrap();
    save_checkpoints(&dir.join("checkpoints"), &saved);
    let socket = d.join("s");
    let served = serve_with(&dir, &socket, &["--checkpoint-every", "512"]);
    served.line("listening ", 180);
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let saver = {
        let (stop, from, to) = (stop.clone(), dir.join("checkpoints"), saved.clone());
        std::thread::spawn(move || {
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                save_checkpoints(&from, &to);
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };
    let im = import_eden::load(&facts).unwrap();
    let (ground, load) = (im.nodes["ground"], im.nodes[load]);
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &ids).await;
    let mut souls = Vec::new();
    for (s, t) in ids.iter().zip(&tokens) {
        souls.push(Soul::connect(&url, *s, lineage, t).await);
    }
    for (j, s) in souls.iter_mut().enumerate() {
        let at = Vec3::new((born + 2 * j as i64) * M, 0, -18 * M);
        s.act("eden:walk", ground, point(at)).await.expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let crew: Vec<usize> = (0..places.len()).collect();
    let carry = crew_at(&mut souls, &dir, ground, &bodies, &crew, &places).await;
    souls[0]
        .act(lift, carry, BTreeMap::from([(1, load.to_value())]))
        .await
        .expect("lifted");
    let up = wait_word(&dir, carry, "souls:lifted", 0, 20).at;
    tokio::time::sleep(Duration::from_secs(2)).await;
    let mut params = end.1;
    if end.0 == "part:put" {
        params.insert(1, ground.to_value());
    }
    souls[0].act(end.0, carry, params).await.expect("ended");
    let (began, ended) = (
        wait_word(&dir, carry, began, up, 20).at,
        wait_word(&dir, carry, ended, up, 20).at,
    );
    said(&served);
    drop(served);
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    saver.join().unwrap();

    let log = std::fs::read(dir.join("log")).unwrap();
    let all = records(&log);
    // How many records end by world time `t`, and how many come before it.
    let by = |t: i64| {
        let last = all
            .iter()
            .rposition(|r| r.1.iter().any(|e| e.envelope.at <= t));
        last.expect("a record") + 1
    };
    let before = |t: i64| {
        let first = all
            .iter()
            .position(|r| r.1.iter().any(|e| e.envelope.at >= t));
        first.expect("a record")
    };
    let mut kept: Vec<u64> = std::fs::read_dir(&saved)
        .unwrap()
        .flatten()
        .filter_map(|f| f.file_name().to_str()?.strip_prefix("ckpt-")?.parse().ok())
        .collect();
    kept.sort_unstable();
    println!(
        "{tag}: {} records, {} checkpoints saved",
        all.len(),
        kept.len()
    );
    let (mut past, mut wrong) = ([false; 2], Vec::new());
    for (name, n, keeps) in [
        ("just before its lift ends", before(up), false),
        ("just after its lift ended", by(up), true),
        ("held for a second", by(up + 1_000_000), true),
        ("at its end's first tick", by(began), false),
        ("half way through its end", by((began + ended) / 2), false),
        ("just before its end is done", before(ended), false),
    ] {
        let cut = &log[..all[n - 1].0];
        let newest = *kept.iter().rfind(|k| **k <= n as u64).expect("one");
        past[0] |= keeps && newest >= by(up) as u64;
        past[1] |= !keeps && newest >= by(began) as u64;
        let start = |arm: &str, record: u64| -> Found {
            let w = d.join(format!("{n}-{arm}"));
            copy(&dir, &w);
            std::fs::create_dir_all(w.join("checkpoints")).unwrap();
            let ckpt = format!("ckpt-{record:020}");
            std::fs::copy(saved.join(&ckpt), w.join("checkpoints").join(&ckpt)).unwrap();
            std::fs::write(w.join("log"), cut).unwrap();
            let was = broke(&w).len();
            let again = serve_with(&w, &d.join(format!("{n}{}", &arm[..1])), &[]);
            let from = again.line("restart: ", 180);
            println!("{tag}, {name}, {arm} (checkpoint {record}): {from}");
            assert!(from.contains(&record.to_string()), "{from}");
            std::thread::sleep(Duration::from_secs(4));
            drop(again);
            let down = moves_of(&w, load).last().cloned();
            let mut holds = field(&w, carry);
            if let Some(h) = holds.as_mut().filter(|h| h.phase == grips::RELEASED) {
                h.since = 0; // the start's own time
            }
            let found = (broke(&w).split_off(was), holds, down);
            std::fs::remove_dir_all(&w).unwrap();
            found
        };
        let whole = start("log", kept[0]);
        let quick = start("checkpoint", newest);
        println!(
            "{tag}, {name}: {:?}, {:?}",
            whole.0,
            whole.1.as_ref().map(|h| &h.phase)
        );
        // Every cut is judged before the test fails, so each wrong one is named.
        if whole != quick {
            wrong.push(format!(
                "{name}: from its log {whole:?}, from a checkpoint {quick:?}"
            ));
        }
        let (why, phase): (&[&str], _) = match keeps {
            true => (&[], grips::CARRY),
            false => (&["souls:world-restarted"], grips::RELEASED),
        };
        let found = whole.1.map(|h| h.phase);
        if whole.0 != why || found.as_deref() != Some(phase) {
            wrong.push(format!(
                "{name}: {:?}, {found:?}, not {why:?}, {phase}",
                whole.0
            ));
        }
    }
    assert!(wrong.is_empty(), "{tag}:\n{}", wrong.join("\n"));
    println!("{tag}: checkpoints past the lift's end, past its end's start: {past:?}");
    assert!(
        past[0],
        "a held carry is started from a checkpoint past its lift's end"
    );
    assert!(
        past[1],
        "one ending is started from a checkpoint past its end's start"
    );
}

fn beam_places() -> Vec<Vec3> {
    let l = Load::of(&construction("rack_beam.json")).unwrap();
    places_north(beam_at(), &l, 2)
}

/// A standing frame, taken and set down: its whole track is within the height a kept carry's node may be off.
#[tokio::test(flavor = "multi_thread")]
async fn kept_a_standing_frame_is_kept_only_while_held_from_its_log_or_a_checkpoint() {
    let l = Load::of(&construction("rack_upright.json")).unwrap();
    let edge = l.half_width + sim::activity::carry::REACH;
    let at = upright_at();
    let places = vec![spot(at, edge, false), spot(at, -edge, false)];
    let end = ("carry:set-down", BTreeMap::new());
    let words = ("souls:set-down", "souls:released");
    cuts(
        "ckf",
        "loose-upright",
        40,
        places,
        "part:take",
        end,
        words.0,
        words.1,
    )
    .await;
}

/// A beam lifted and set down: its holds say `souls:carry` from its lift's first tick.
#[tokio::test(flavor = "multi_thread")]
async fn kept_a_beam_is_kept_only_while_held_from_its_log_or_a_checkpoint() {
    let end = ("carry:set-down", BTreeMap::new());
    let words = ("souls:set-down", "souls:released");
    cuts(
        "ckb",
        "yard-beam-4",
        40,
        beam_places(),
        "carry:lift",
        end,
        words.0,
        words.1,
    )
    .await;
}

/// A beam taken and put on the ground beside it: a part on its set-in's track is not kept.
#[tokio::test(flavor = "multi_thread")]
async fn kept_a_beam_on_its_way_in_is_not_kept_from_its_log_or_a_checkpoint() {
    let at = beam_at();
    let to = Value::Array(vec![int(at.x + 300_000), int(0), int(at.z)]);
    let end = ("part:put", BTreeMap::from([(3, to)]));
    let words = ("souls:fit", "souls:fitted");
    cuts(
        "cki",
        "yard-beam-4",
        40,
        beam_places(),
        "part:take",
        end,
        words.0,
        words.1,
    )
    .await;
}

/// Not a rack's: the shade's timber rail, lifted by four, two of them at its sides, and set down. A crew's side
/// carriers are judged by their own holds.
#[tokio::test(flavor = "multi_thread")]
async fn kept_a_shades_rail_held_by_four_is_kept_only_while_held_from_its_log_or_a_checkpoint() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/carpentry");
    let rail = std::fs::read_to_string(root.join("timber_rail.json")).unwrap();
    let l = Load::of(&json::parse(&rail).unwrap()).unwrap();
    let places = places_north(rail_at(), &l, 4);
    let end = ("carry:set-down", BTreeMap::new());
    let words = ("souls:set-down", "souls:released");
    cuts(
        "ckr",
        "timber-rail",
        -6,
        places,
        "carry:lift",
        end,
        words.0,
        words.1,
    )
    .await;
}
