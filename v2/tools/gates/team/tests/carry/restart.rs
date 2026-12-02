//! #5611: the team gate's own restart mid-carry, where a front's old walk was answered `act.timed-out` about 45 s after
//! (PR #5588). [`answers::World::stop`] ends this process's world and leaves the gateway's connection to it open, which
//! a killed `worldd` does not. One run waits for the old walks; the other sends something new at once. Each counts the
//! connections the new world is given. A measure, ignored by default; nothing is deleted.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

type Got = (Instant, u64, String);

/// [`start_world`] with its connections counted, an older world's socket renamed, never removed.
fn counted(store: &Mem, path: &std::path::Path) -> (answers::World, Arc<AtomicUsize>) {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.measures = false;
    cfg.bodies = Some(Box::new(|p: &Placed| bodies_of(2, p)));
    cfg.engine = Some((
        tree_rules(),
        vec![carry_kind(), carry_of(BRIEF, 500_000), crew_kind()],
    ));
    let rules = Rules {
        kinds: entries().into(),
        moves: Json::Obj(Vec::new()),
    };
    let served = answers::start(world_of(2), rules, store.clone(), cfg).expect("the world starts");
    if path.exists() {
        let old = path.with_extension("old");
        assert!(!old.exists(), "a new name for the old socket");
        std::fs::rename(path, old).unwrap();
    }
    let listener = UnixListener::bind(path).unwrap();
    let door = served.door();
    let count = Arc::new(AtomicUsize::new(0));
    let n = count.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            n.fetch_add(1, Ordering::SeqCst);
            let d = door.clone();
            std::thread::spawn(move || answers::serve(d, stream));
        }
    });
    (served, count)
}

/// Reads one frame, if one comes within `within`, and keeps an answer to one of this Soul's intents.
async fn pull(s: &mut Soul, got: &mut Vec<Got>, within: Duration) {
    let Ok(m) = tokio::time::timeout(within, s.ws.next()).await else {
        return;
    };
    let Message::Binary(b) = m.expect("the socket is open").expect("a message") else {
        return;
    };
    let Value::Map(f) = decode(&b).unwrap().value else {
        return;
    };
    let Some(Value::Map(a)) = f.get(&2) else {
        return;
    };
    if let (Some(Value::Uint(seq)), Some(Value::Uint(kind))) = (a.get(&2), a.get(&3)) {
        let what = match kind {
            1 => "done".to_owned(),
            2 => format!("refused {:?}", a.get(&4)),
            3 => format!("progress, left {:?} µs", a.get(&answers::LEFT)),
            k => format!("kind {k}"),
        };
        got.push((Instant::now(), *seq, what));
    }
}

/// Sends a plain walk 3 m off and watches it for 5 s: its sequence. Printed: whether its body went 0.3 m its way (by its
/// rows in the log), and the connections the new world had been given.
#[allow(clippy::too_many_arguments)]
async fn try_walk(
    tag: &str,
    s: &mut Soul,
    got: &mut Vec<Got>,
    store: &Mem,
    by: i64,
    old: u64,
    t0: Instant,
    count: &AtomicUsize,
) -> u64 {
    let from = start_of(store, s.id);
    let open = !got
        .iter()
        .any(|g| g.1 == old && !g.2.starts_with("progress"));
    s.crew = None;
    let (sent, before) = (Instant::now(), count.load(Ordering::SeqCst));
    let to = Vec3::new(from.x, 0, from.z + by);
    s.send("eden:walk", Some(ground()), point(to)).await;
    let seq = s.sequence;
    let mut moved = None;
    while sent.elapsed() < Duration::from_secs(5) {
        pull(s, got, Duration::from_millis(100)).await;
        if got.iter().any(|g| g.1 == seq && g.2.starts_with("refused")) {
            break;
        }
        if moved.is_none() && (start_of(store, s.id).z - from.z) * by.signum() >= 300_000 {
            moved = Some(sent.elapsed());
        }
    }
    println!(
        "[{tag}] a plain walk (sequence {seq}) sent at {:.2} s, the old act {}: 0.3 m its way after {moved:?}; \
         connections to the new world {before} before, {} after",
        (sent - t0).as_secs_f64(),
        if open { "not answered" } else { "answered" },
        count.load(Ordering::SeqCst)
    );
    seq
}

async fn run(tag: &str, starts: bool) {
    let out = PathBuf::from(std::env::var("RESTART_OUT").expect("RESTART_OUT, a folder"));
    let d = out.join(tag);
    std::fs::create_dir(&d).expect("a new folder of this run's own");
    let path = d.join("s");
    let store = Mem::with(Vec::new());
    let (served, first) = counted(&store, &path);
    let Gate { url, issued } = gate(&path).await;
    let mut a = Soul::connect(&url, soul(1), &issued[0]).await;
    let mut b = Soul::connect(&url, soul(2), &issued[1]).await;

    // The gate's own steps to a restart mid-carry.
    to_the_beam(&mut a, &mut b, &store).await;
    let carry = offer(&mut a, 2, &store).await;
    b.act("activity:accept", Some(carry), BTreeMap::new())
        .await
        .expect("accepted");
    a.act("carry:lift", Some(carry), lift(beam(), None))
        .await
        .expect("lifted");
    walk_on(&mut a, &store, 6 * M).await;
    let walked = Instant::now();
    walk_on(&mut b, &store, 6 * M).await;
    let old = [a.sequence, b.sequence];
    let mut got: [Vec<Got>; 2] = [Vec::new(), Vec::new()];
    while walked.elapsed() < Duration::from_millis(1_500) {
        pull(&mut a, &mut got[0], Duration::from_millis(50)).await;
        pull(&mut b, &mut got[1], Duration::from_millis(50)).await;
    }
    for (who, g) in ["front", "back"].iter().zip(&got) {
        println!("[{tag}] {who}: before the stop {g:?}");
    }
    assert!(
        got[0].iter().all(|g| g.2.starts_with("progress")),
        "{tag}: the front's walk was running"
    );
    served.stop();
    let (served, count) = counted(&store, &path);
    let t0 = Instant::now();
    println!(
        "[{tag}] the new world started {:.2} s after the front's walk was sent; the old world had been given {} \
         connections",
        (t0 - walked).as_secs_f64(),
        first.load(Ordering::SeqCst)
    );

    if starts {
        for (k, by) in [(0, 3 * M), (1, -3 * M)] {
            let who = ["front", "back"][k];
            let s = if k == 0 { &mut a } else { &mut b };
            let g = &mut got[k];
            let tag = format!("{tag} {who}");
            let seq = try_walk(&tag, s, g, &store, by, old[k], t0, &count).await;
            if g.iter().any(|g| g.1 == seq && g.2.starts_with("refused")) {
                s.send("activity:leave", Some(carry), BTreeMap::new()).await;
                let (left, end) = (s.sequence, Instant::now() + Duration::from_secs(5));
                let answered = |g: &[Got]| g.iter().any(|g| g.1 == left);
                while !answered(g) && Instant::now() < end {
                    pull(s, g, Duration::from_millis(100)).await;
                }
                println!("[{tag}] leave (sequence {left}): answered {}", answered(g));
                try_walk(&tag, s, g, &store, by, old[k], t0, &count).await;
            }
        }
    }
    // Every answer for 75 s, with the connections the new world had been given as each came.
    let (mut seen, mut told) = ([0, 0], [false; 2]);
    while t0.elapsed() < Duration::from_secs(75) {
        pull(&mut a, &mut got[0], Duration::from_millis(50)).await;
        pull(&mut b, &mut got[1], Duration::from_millis(50)).await;
        for k in 0..2 {
            for (t, seq, what) in &got[k][seen[k]..] {
                println!(
                    "[{tag}] {}: sequence {seq} {} (old {}): {what}; connections to the new world by now {}",
                    ["front", "back"][k],
                    t.checked_duration_since(t0)
                        .map_or("before it started".into(), |d| format!(
                            "at {:.2} s",
                            d.as_secs_f64()
                        )),
                    old[k],
                    count.load(Ordering::SeqCst)
                );
                told[k] |= *seq == old[k] && !what.starts_with("progress");
            }
            seen[k] = got[k].len();
        }
    }
    println!(
        "[{tag}] old walks answered within 75 s: front {}, back {}; connections to the new world {}; set down {:?}",
        told[0],
        told[1],
        count.load(Ordering::SeqCst),
        Logged::read(&store).set_downs()
    );
    served.stop();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure of minutes; needs RESTART_OUT"]
async fn restart_answers_the_gate_waits_for_the_old_walks() {
    run("gate-wait", false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure of minutes; needs RESTART_OUT"]
async fn restart_answers_the_gate_starts_something_else_at_once() {
    run("gate-start", true).await;
}
