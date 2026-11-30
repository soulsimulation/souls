//! #5612 probe: is `carry set-down` safe for a short-span crew? Each start is one world: the crew takes a frame at a
//! span, carries it where its put is refused, sets it down, and each carrier's feet, live ground and any move of the
//! world's own are read from the engine (its print, never committed): as the part lands, after each leaves, and after
//! a restart from the log or from a checkpoint. PUT_STARTS: `place,te,tw,sender,mode` (`;` between), place `point`,
//! `slot` or `blocked`; mode `walk`, `leave`, `log` or `ckpt`.
use super::put_next::{Case, client_walks, full};
use super::*;
use replica::world_model::show;

fn probe_lines() -> Vec<String> {
    std::fs::read_to_string(std::env::var("PUT_PROBE").expect("the engine's print"))
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect()
}

/// `body`'s last reading: its feet (µm), holds, off, carried.
fn now_at(body: Id) -> ([i64; 3], bool, bool, bool) {
    let id = show(body);
    let l = probe_lines();
    let l = l.iter().rfind(|l| l.starts_with("WATCH ") && l.split(' ').nth(2) == Some(id.as_str())).expect("a reading");
    let f: Vec<&str> = l.split(' ').collect();
    let n = |k: usize| f[k].parse::<i64>().unwrap();
    ([n(3), n(4), n(5)], f[6] == "holds=true", f[7] == "off=true", f[8] == "carried=true")
}

/// What the engine said of `bodies` since line `from`: each one's first and last reading, and every reading off its
/// ground, off by the runner, or carried by the world. Whether any was.
fn watched(what: &str, from: usize, bodies: &[(&str, Id)]) -> (usize, bool) {
    let lines = probe_lines();
    let mut bad = false;
    for l in lines[from..].iter().filter(|l| l.starts_with("LANDED") || l.starts_with("WATCH-START")) {
        println!("    {l}");
        bad |= l.contains("on its live ground Some(false)");
    }
    for (who, body) in bodies {
        let id = show(*body);
        let mine: Vec<&String> =
            lines[from..].iter().filter(|l| l.starts_with("WATCH ") && l.split(' ').nth(2) == Some(id.as_str())).collect();
        let odd: Vec<&&String> = mine
            .iter()
            .filter(|l| l.contains("holds=false") || l.contains("off=true") || l.contains("carried=true"))
            .collect();
        println!(
            "    {what}: the {who} {id}: {} readings, first [{}], last [{}]; off its ground, off by the runner or carried: {}",
            mine.len(),
            mine.first().map_or("none", |l| l.as_str()),
            mine.last().map_or("none", |l| l.as_str()),
            odd.len()
        );
        for l in odd.iter().take(6) {
            println!("      {l}");
        }
        bad |= mine.is_empty() || !odd.is_empty();
    }
    (lines.len(), bad)
}

/// Asks the engine's print whether the live ground holds each point, from now on (its file is only added to).
fn ask_holds(tag: &str, points: &[(&str, i64, i64)]) {
    let p = std::env::var("PUT_PROBE").expect("the engine's print");
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(format!("{p}.holds")).unwrap();
    for (name, x, z) in points {
        writeln!(f, "{tag}:{name} {x} {z}").unwrap();
    }
}

/// What it said of this start's points since line `from`.
fn holds_said(tag: &str, from: usize) {
    for l in probe_lines()[from..].iter().filter(|l| l.starts_with("HOLDS") && l.contains(&format!(" {tag}:"))) {
        println!("    {}", l.replace(&format!("{tag}:"), ""));
    }
}

/// Every move or placing by the world itself in `dir`'s log from record part `from` on: the never-stuck ladder's rungs
/// (a walk out, a step aside, ...) and what a restart did with a body.
fn world_moved(dir: &Path, from: usize) -> Vec<String> {
    let parts: Vec<replica::effects::Part> = sim::log::recover(&std::fs::read(dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(&r).unwrap())
        .collect();
    let mut out = Vec::new();
    for p in &parts[from.min(parts.len())..] {
        for e in &p.effects {
            for ev in e.events.iter().flatten() {
                let n = ev.name.as_str();
                // An order's own end (fields 1 its id, 2 the reason) has the ladder's event name: the ladder's has a 3.
                if n == "souls:order-ended" && !ev.fields.contains_key(&3) {
                    continue;
                }
                if ["walk-out", "walked-out", "step-aside", "make-way", "shoulder-turn", "restarted", "order-ended"]
                    .iter()
                    .any(|r| n == format!("souls:{r}"))
                {
                    out.push(format!("{n} on {}: {:?}", show(e.envelope.node), ev.fields));
                }
            }
        }
    }
    out
}

fn parts_in(dir: &Path) -> (usize, usize) {
    let r = sim::log::recover(&std::fs::read(dir.join("log")).unwrap()).unwrap().records;
    (r.len(), r.iter().filter(|r| !sim::recorder::is_input(r)).count())
}

fn checkpoints(dir: &Path) -> Vec<u64> {
    let mut v: Vec<u64> = std::fs::read_dir(dir.join("checkpoints"))
        .map(|d| d.flatten().filter_map(|f| f.file_name().to_str()?.strip_prefix("ckpt-")?.parse().ok()).collect())
        .unwrap_or_default();
    v.sort_unstable();
    v
}

/// A copy of the world folder in a new folder; `checkpoints` left out for a start from the log alone.
fn copy_world(from: &Path, to: &Path, checkpoints: bool) {
    std::fs::create_dir(to).expect("a new folder");
    for f in std::fs::read_dir(from).unwrap().flatten() {
        let (p, t) = (f.path(), to.join(f.file_name()));
        if f.file_name() == "checkpoints" && !checkpoints {
            continue;
        }
        let k = f.file_type().unwrap();
        if k.is_dir() {
            copy_world(&p, &t, true);
        } else if k.is_file() {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

/// [`serve_env`] of world folder `dir`, with `more` arguments.
fn serve_dir(dir: &Path, socket: &Path, more: &[&str]) -> Served {
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["serve", "--dir"])
        .arg(dir)
        .arg("--socket")
        .arg(socket)
        .args(["--machine", "test-machine"])
        .args(more)
        .env_remove("WORLDD_STORE")
        .env_remove("DIRECTORY_STORE_URL")
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("worldd serve starts");
    let (tx, lines) = channel();
    let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    for pipe in [Box::new(out) as Box<dyn Read + Send>, Box::new(err)] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
    }
    Served { child, lines }
}

/// Asks with a put that names no place (refused before anything moves, its carry there or not) until the engine's own
/// record has crew `c`'s carry again and both carriers are at rest, for at most 30 s: after how many, and whether.
async fn wait_back(a: &mut GwSoul, c: Id, (fb, bb): (Id, Id)) -> (u64, bool) {
    let t0 = Instant::now();
    loop {
        let from = probe_lines().len();
        let got = a.act("part:put", c, BTreeMap::new()).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let lines = probe_lines();
        let line = lines[from..].iter().rfind(|l| l.starts_with("ENGINE crew")).cloned();
        let there = line.as_ref().is_some_and(|l| l.contains("its carry is there true"));
        let was = (now_at(fb).0, now_at(bb).0);
        tokio::time::sleep(Duration::from_millis(1200)).await;
        let rest = (now_at(fb).0, now_at(bb).0) == was;
        let secs = t0.elapsed().as_secs();
        if (there && rest) || secs >= 30 {
            println!("  back with its crew after {secs} s: {there}, both at rest: {rest}; asked with no place: {} {} {}; {line:?}", got.kind, got.reason, got.detail);
            return (secs, there && rest);
        }
    }
}

/// `soul` walks 1 m straight away from `mid` along x, as anyone's walk: its answer, and how far it went by the engine.
async fn walk_1m(soul: &mut GwSoul, ground: Id, body: Id, mid: Vec3, who: &str) -> bool {
    let (at, ..) = now_at(body);
    let dx = if at[0] >= mid.x { M } else { -M };
    soul.crew = None;
    let got = soul.act("eden:walk", ground, to_point(v3(at[0] + dx, 0, at[2]))).await;
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let (to, holds, off, _) = now_at(body);
    let went = (i128::from(to[0] - at[0]).pow(2) + i128::from(to[2] - at[2]).pow(2)).isqrt() / 1000;
    println!("    the {who} walks 1 m: {} {} {}; went {went} mm, from {at:?} to {to:?}, holds={holds} off={off}", got.kind, got.reason, got.detail);
    got.kind == 1 && went >= 900 && holds && !off
}

async fn down(tag: &str, t: &str) -> String {
    let f: Vec<&str> = t.split(',').collect();
    // `np<mode>`: no put before the set-down (a start of its own, never counted with the others).
    let (place, back, mode) = (f[0], f[3] == "b", f[4].strip_prefix("np").unwrap_or(f[4]));
    let no_put = f[4].starts_with("np");
    let [te, tw] = [1, 2].map(|k| f[k].parse::<i64>().unwrap() * 1000);
    let d = super::put_next::fresh(tag);
    let (facts, _) = three_bays_world(&d);
    let mut w = seed_entries(&d, &facts, 3, (84, -27), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa8);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let more: &[&str] = if mode == "ckpt" { &["--checkpoint-every", "2048"] } else { &[] };
    let served = serve_dir(&w.dir, &socket, more);
    served.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let (part, stand) = (im.nodes["yard-frame-e3"], im.nodes["yard-stand-e2"]);
    let actors: Vec<Actor> = w.souls.iter().map(|s| Actor::Soul(*s)).collect();
    let (url, tokens) = gateway(&socket, &actors).await;
    let mut a = GwSoul::new(&url, &tokens[0], &w, w.souls[0]).await;
    let mut b = GwSoul::new(&url, &tokens[1], &w, w.souls[1]).await;
    let mut third = GwSoul::new(&url, &tokens[2], &w, w.souls[2]).await;
    let (c, fb, bb, span, mid);
    {
        let s = Site { w: &w, g: w.ground, crew: pinned_activity(&w, "mars:carry_activity") };
        let home = where_is(&w, part).2;
        let off = |m: Vec3, e: i64, w: i64| (v3(m.x + e, 0, m.z), v3(m.x - w, 0, m.z));
        walk_two(&s, &mut a, &mut b, frame_ends(home), "to its edges").await;
        c = crew_of(&s, &mut a, &mut b, w.ground).await;
        let got = a.act("part:take", c, part_of(part)).await;
        assert_eq!(got.kind, 1, "first take: {got:?}");
        walk_two(&s, &mut a, &mut b, frame_ends(v3(home.x - 8 * M, 0, -28 * M)), "out").await;
        let got = a.act("carry:set-down", c, BTreeMap::new()).await;
        assert_eq!(got.kind, 1, "set down in the yard: {got:?}");
        let at = where_is(&w, part).2;
        walk_two(&s, &mut a, &mut b, off(at, 1_500_000, 1_500_000), "off its edges").await;
        walk_two(&s, &mut a, &mut b, off(at, te, tw), "to the span").await;
        tokio::time::sleep(Duration::from_millis(1200)).await;
        (fb, bb) = (body_of(&w, a.soul), body_of(&w, b.soul));
        println!("  before the take, by the engine: front {:?} back {:?}, the frame at {at:?}", now_at(fb), now_at(bb));
        let got = a.act("part:take", c, part_of(part)).await;
        if got.kind != 1 {
            return format!("the take refused this span: {} {}", got.reason, got.detail);
        }
        let l = probe_lines();
        let l = l.iter().rfind(|l| l.starts_with("ENGINE take")).unwrap();
        span = l.rsplit(' ').next().unwrap().parse::<i64>().unwrap();
        println!("  span stored {span}");
        mid = if place == "slot" { home } else { v3(84 * M, 0, -28 * M) };
        if place == "slot" {
            walk_two(&s, &mut a, &mut b, off(mid, 980_000, 980_000), "to the slot").await;
        } else {
            let req = format!("{{\"kind\":\"carry\",\"do\":\"to\",\"crew\":\"{}\",\"where\":\"84.000,-28.000\"}}", full(c));
            for p in client_walks(&w, c, (fb, bb), fb, part, &req, true).0 {
                let got = a.act("eden:walk", w.ground, p).await;
                println!("  carry to the point: {} {} {}", got.kind, got.reason, got.detail);
            }
        }
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
    if let Some(room) = place.strip_prefix("blocked") {
        let room = room.parse::<i64>().unwrap() * 1000;
        // A neighbouring frame, set by the creator beyond the front once it stands there: its post's cut starts that many
        // mm past the front, so there is no clear point outward for it (the cut round this part ends 952 mm out).
        let (_, rules) = served_copy(&w);
        let (at, ..) = now_at(fb);
        let mut world = connect_socket(&socket);
        world.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let x = at[0] + room + 341_000 + 610_000;
        let op = super::put_next::thing(&w, &rules, "mars:rack_upright", Err((x, at[2])));
        let (mut planned, mut n) = (0, 0);
        loop {
            n += 1;
            let bytes = edit_intent(&w, creator_actor, n, planned, op.clone());
            world.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes()).unwrap();
            world.write_all(&bytes).unwrap();
            let got = socket_answer(&mut world);
            planned = planned.max(got.version);
            if got.reason != "edit.stale" {
                println!("  the neighbour at x {x}: {} {} {}", got.kind, got.reason, got.detail);
                if got.kind != 1 {
                    return format!("the blocked side could not be made: {}", got.reason);
                }
                break;
            }
        }
        tokio::time::sleep(Duration::from_millis(1500)).await;
    }
    println!("  holding it there: front {:?} back {:?}", now_at(fb), now_at(bb));
    // The refused put first: the state a crew is in when the fallback next is named.
    let put_again = if place == "slot" {
        into_slot(stand, 1)
    } else {
        BTreeMap::from([(1, w.ground.to_value()), (3, Value::Array(vec![int(mid.x), int(0), int(mid.z)]))])
    };
    let put = put_again.clone();
    let refused = if no_put {
        println!("  no put is sent in this start");
        "no put sent".to_owned()
    } else {
        let got = a.act("part:put", c, put).await;
        println!("  put: {} {} {}", got.kind, got.reason, got.detail);
        if got.kind == 1 {
            return format!("span {span}: the put went in, so there was nothing to set down here");
        }
        got.reason.clone()
    };
    // A put refused at its commit brings the part back first (older builds): waited for by the engine's own record.
    if !no_put {
        let (secs, ok) = wait_back(&mut a, c, (fb, bb)).await;
        if !ok {
            return format!("span {span}: {refused}; THE PART WAS NOT BACK WITH ITS CREW, both at rest, in {secs} s");
        }
    }
    println!("  at rest before the set-down: front {:?} back {:?}, the part rides its crew: {}", now_at(fb), now_at(bb), where_is(&w, part).0 == Some(c));
    let both = [("front", fb), ("back", bb)];
    let (_, parts0) = parts_in(&w.dir);
    if mode == "again" {
        // The same put again, up to three times, each once the part is back.
        let mut said = Vec::new();
        for n in 1..=3 {
            let got = a.act("part:put", c, put_again.clone()).await;
            println!("  the same put again, try {n}: {} {} {}", got.kind, got.reason, got.detail);
            said.push(format!("{} {}", got.kind, got.reason));
            if got.kind == 1 || !wait_back(&mut a, c, (fb, bb)).await.1 {
                break;
            }
        }
        return format!("span {span}: {refused}; the same put again: {}", said.join(", "));
    }
    if mode == "away" {
        // Carried 4 m off by the client's own `carry to`, then put there.
        let req = format!("{{\"kind\":\"carry\",\"do\":\"to\",\"crew\":\"{}\",\"where\":\"80.000,-28.000\"}}", full(c));
        let mut said = Vec::new();
        for p in client_walks(&w, c, (fb, bb), fb, part, &req, true).0 {
            let got = a.act("eden:walk", w.ground, p).await;
            println!("  carried away: {} {} {}", got.kind, got.reason, got.detail);
            said.push(format!("walk {} {}", got.kind, got.reason));
        }
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let got = a.act("part:put", c, BTreeMap::from([(1, w.ground.to_value()), (3, Value::Array(vec![int(80 * M), int(0), int(-28 * M)]))])).await;
        println!("  put there: {} {} {}; front {:?} back {:?}", got.kind, got.reason, got.detail, now_at(fb), now_at(bb));
        return format!("span {span}: {refused}; carried away: {}; put there: {} {}", said.join(", "), got.kind, got.reason);
    }
    if mode == "leave0" {
        // Each leaves with the part still carried, the sender first; then each walks off.
        let (mut said, mut from) = (Vec::new(), probe_lines().len());
        for k in 0..2 {
            let first = (k == 0) == back;
            let (who, soul) = if first { ("back", &mut b) } else { ("front", &mut a) };
            let got = soul.act("activity:leave", c, BTreeMap::new()).await;
            println!("  the {who} leaves, the part carried: {} {} {}", got.kind, got.reason, got.detail);
            said.push(format!("{who} leaves {} {}", got.kind, got.reason));
            tokio::time::sleep(Duration::from_millis(2500)).await;
            from = watched(&format!("the {who} left"), from, &both).0;
        }
        println!("  the frame is at {:?}", where_is(&w, part));
        let ok = [
            walk_1m(&mut a, w.ground, fb, mid, "front").await,
            walk_1m(&mut b, w.ground, bb, mid, "back").await,
        ];
        println!("  the world's own moves: {:?}", world_moved(&w.dir, parts0));
        return format!("span {span}: {refused}; {}; walked 1 m front {} back {}", said.join(", "), ok[0], ok[1]);
    }
    let mut from = probe_lines().len();
    let mut bad = false;
    let got = if back { b.act("carry:set-down", c, BTreeMap::new()).await } else { a.act("carry:set-down", c, BTreeMap::new()).await };
    println!("  SET-DOWN by the {}: {} {} {}", if back { "back" } else { "front" }, got.kind, got.reason, got.detail);
    if got.kind != 1 {
        return format!("span {span}: {refused}, then THE SET-DOWN WAS REFUSED {} {}", got.reason, got.detail);
    }
    tokio::time::sleep(Duration::from_millis(2200)).await;
    let r = watched("set down", from, &both);
    (from, bad) = (r.0, bad | r.1);
    println!("  the frame is at {:?}", where_is(&w, part));
    let mid_part = where_is(&w, part).2;
    let (f0, b0) = (now_at(fb).0, now_at(bb).0);
    // The new part of `rebuild`: a frame 4 m off across the line, its post beside the middle line's.
    let new = v3(mid_part.x, 0, mid_part.z + 4 * M);
    let lines1 = probe_lines().len();
    ask_holds(tag, &[
        ("front-old-feet", f0[0], f0[2]),
        ("back-old-feet", b0[0], b0[2]),
        ("frame-east-post", mid_part.x + 572_000, mid_part.z),
        ("frame-west-post", mid_part.x - 572_000, mid_part.z),
        // A frame in slot 1 of a stand at `new` stands 150 mm off the stand's middle line.
        ("new-part-post", new.x + 572_000, new.z - 150_000),
        ("open-control", mid_part.x, mid_part.z + 2 * M),
    ]);
    tokio::time::sleep(Duration::from_millis(600)).await;
    holds_said(tag, lines1);
    let mut walked = Vec::new();
    let mut out;
    match mode {
        "walk" => {
            walked.push(("front", walk_1m(&mut a, w.ground, fb, mid, "front").await));
            walked.push(("back", walk_1m(&mut b, w.ground, bb, mid, "back").await));
            out = world_moved(&w.dir, parts0);
        }
        "rebuild" => {
            // A creator's frame 4 m off, in the same 16 m square of the ground: only the ground is changed, nobody's way.
            let lines2 = probe_lines().len();
            let (_, rules) = served_copy(&w);
            let mut world = connect_socket(&socket);
            world.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
            let (mut planned, mut n) = (0, 0);
            let mut edit = |op: Op| loop {
                n += 1;
                let bytes = edit_intent(&w, creator_actor, n, planned, op.clone());
                world.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes()).unwrap();
                world.write_all(&bytes).unwrap();
                let got = socket_answer(&mut world);
                planned = planned.max(got.version);
                if got.reason != "edit.stale" {
                    return got;
                }
            };
            // A stand, then a frame standing in it: a frame placed on the open ground alone cut nothing (r6).
            let got = edit(super::put_next::thing(&w, &rules, "mars:frame_stand", Err((new.x, new.z))));
            println!("  THE LIVE EDIT 1, a stand at {new:?}: {} {} {}", got.kind, got.reason, got.detail);
            if got.kind == 1 {
                let holder = got.names[&1];
                let got = edit(super::put_next::thing(&w, &rules, "mars:rack_upright", Ok((holder, 1))));
                println!("  THE LIVE EDIT 2, a frame in its slot 1: {} {} {}", got.kind, got.reason, got.detail);
            }
            tokio::time::sleep(Duration::from_secs(3)).await;
            println!("  the ground after it:");
            holds_said(tag, lines2);
            let r = watched("after the live edit", lines2, &both);
            bad |= r.1;
            let moved = [(fb, f0), (bb, b0)].iter().any(|(id, was)| now_at(*id).0 != *was);
            println!("  the live edit moved a carrier: {moved}");
            bad |= moved;
            walked.push(("front", walk_1m(&mut a, w.ground, fb, mid, "front").await));
            walked.push(("back", walk_1m(&mut b, w.ground, bb, mid, "back").await));
            out = world_moved(&w.dir, parts0);
        }
        "leave" => {
            // The one who set it down leaves first.
            for k in 0..2 {
                let first = (k == 0) == back;
                let (who, soul, _body) = if first { ("back", &mut b, bb) } else { ("front", &mut a, fb) };
                let got = soul.act("activity:leave", c, BTreeMap::new()).await;
                println!("  the {who} leaves: {} {} {}", got.kind, got.reason, got.detail);
                bad |= got.kind != 1;
                tokio::time::sleep(Duration::from_millis(1500)).await;
                let r = watched(&format!("the {who} left"), from, &both);
                (from, bad) = (r.0, bad | r.1);
            }
            walked.push(("front", walk_1m(&mut a, w.ground, fb, mid, "front").await));
            walked.push(("back", walk_1m(&mut b, w.ground, bb, mid, "back").await));
            out = world_moved(&w.dir, parts0);
        }
        _ => {
            let (records, _) = parts_in(&w.dir);
            if mode == "ckpt" {
                // Log enough for a checkpoint after the set-down: the third Soul walks, off to one side.
                for k in 0..30 {
                    if checkpoints(&w.dir).last().is_some_and(|c| *c >= records as u64) {
                        break;
                    }
                    let to = v3(84 * M, 0, if k % 2 == 0 { -26_000_000 } else { -25 * M });
                    let _ = third.act("eden:walk", w.ground, to_point(to)).await;
                }
            }
            let cks = checkpoints(&w.dir);
            println!("  records at the set-down {records}; checkpoints {cks:?}");
            let before = (now_at(fb), now_at(bb));
            let (sa, sb) = (a.sequence, b.sequence);
            drop(served);
            let dir = if mode == "log" {
                let to = d.join("from-log");
                copy_world(&w.dir, &to, false);
                println!("  started from the log alone: checkpoints in the copy {:?}", checkpoints(&to));
                to
            } else {
                if !cks.last().is_some_and(|c| *c >= records as u64) {
                    return format!("span {span}: no checkpoint was written after the set-down, so that start was not tried");
                }
                w.dir.clone()
            };
            let (_, parts1) = parts_in(&dir);
            w.dir = dir;
            let socket = d.join("s2");
            let lines0 = probe_lines().len();
            let _served = serve_dir(&w.dir, &socket, &[]);
            _served.line("listening ", 120);
            tokio::time::sleep(Duration::from_secs(3)).await;
            let r = watched("after the restart", lines0, &both);
            bad |= r.1;
            println!("  the ground after the restart:");
            holds_said(tag, lines0);
            println!("  before the restart: front {:?} back {:?}", before.0, before.1);
            let moved = [(fb, before.0), (bb, before.1)].iter().any(|(id, was)| now_at(*id).0 != was.0);
            println!("  the restart moved a carrier: {moved}");
            bad |= moved;
            let (url, tokens) = gateway(&socket, &actors).await;
            let mut a2 = GwSoul::new(&url, &tokens[0], &w, w.souls[0]).await;
            let mut b2 = GwSoul::new(&url, &tokens[1], &w, w.souls[1]).await;
            (a2.sequence, b2.sequence) = (sa + 100, sb + 100);
            walked.push(("front", walk_1m(&mut a2, w.ground, fb, mid, "front").await));
            walked.push(("back", walk_1m(&mut b2, w.ground, bb, mid, "back").await));
            out = world_moved(&w.dir, parts0.min(parts1));
        }
    }
    out.dedup();
    println!("  the world's own moves since the set-down: {}", if out.is_empty() { "none".into() } else { out.join(" | ") });
    bad |= !out.is_empty();
    let fails: Vec<&str> = walked.iter().filter(|w| !w.1).map(|w| w.0).collect();
    format!(
        "span {span}: {refused}; set down 1; {}; {}",
        if bad { "NOT SAFE, read above" } else { "both on their ground at every reading, the world moved nobody" },
        if fails.is_empty() { "both walked 1 m".to_owned() } else { format!("COULD NOT WALK 1 m: {fails:?}") }
    )
}

#[test]
#[ignore = "probe"]
fn put_next_setdown() {
    let starts = std::env::var("PUT_STARTS").unwrap();
    let mut all = Vec::new();
    for (n, t) in starts.split(';').filter(|t| !t.is_empty()).enumerate() {
        println!("START {n} {t}");
        let (tag, case) = (format!("p5612d{}x{n}", std::process::id() % 100_000), t.to_owned());
        let r = std::thread::spawn(move || {
            tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(down(&tag, &case))
        })
        .join()
        .unwrap_or_else(|_| "the start's own steps failed (see above)".into());
        println!("RESULT {n} {t} => {r}");
        all.push(format!("{t} => {r}"));
    }
    println!("SUMMARY\n{}", all.join("\n"));
    let _: Option<Case> = None;
}
