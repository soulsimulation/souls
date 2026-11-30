//! #5612 probe: a4's last steps of a frame's way home (set down, taken up by its edges, carried to its stand, put) on
//! a4's own stands, and, when the put is refused, its named next followed as written by the client's own `carry to`.
//! Starts from PUT_STARTS: `frame,te,tw,fe,fw,slot,who,exit` (mm; `;` between starts).
use super::*;
use replica::world_model::{plain, show};
use std::fmt::Write as _;

type Pair = (Vec3, Vec3);

fn full(id: Id) -> String {
    format!("{:032x}-{}", 1, id.counter())
}

fn kinds_json() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
    let mut out = Vec::new();
    for f in std::fs::read_dir(root).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let t = std::fs::read_to_string(&p).unwrap();
        if let Ok(j) = json::parse(&t)
            && let Some(k) = j.get("kind").and_then(json::Value::str)
        {
            out.push(format!("\"{k}\":{t}"));
        }
    }
    format!("{{{}}}", out.join(","))
}

/// The client's walks for `carry to <crew> <stand> <k>` sent by `me`: each parameter 1 and heading 3; whether more follow.
#[allow(clippy::too_many_arguments)]
fn client_walks(
    w: &Seeded,
    crew: Id,
    (front, back): (Id, Id),
    me: Id,
    held: Id,
    stand: Id,
    k: u64,
    clear: bool,
) -> (Vec<BTreeMap<u64, Value>>, bool) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let g = t.handle(w.ground).unwrap();
    let mut rows = String::new();
    let mut ids: Vec<(Id, Id, Option<u64>)> = Vec::new();
    for h in t.children(g).unwrap() {
        let n = t.node(*h).unwrap();
        ids.push((n.id(), w.ground, None));
        for c in t.children(*h).unwrap_or(&[]) {
            let m = t.node(*c).unwrap();
            ids.push((m.id(), n.id(), m.slot()));
        }
    }
    for (id, parent, slot) in ids {
        let h = t.handle(id).unwrap();
        if [front, back].contains(&id) {
            continue;
        }
        let Ok(x) = sim::ground::scene::xform_to(t, h, g) else { continue };
        let ax = x.rot.rotate(Vec3::new(1 << 20, 0, 0)).unwrap();
        let half = -(ax.z as f64).atan2(ax.x as f64) / 2.0;
        let _ = write!(
            rows,
            "{}{{\"id\":\"{}\",\"parent\":\"{}\",\"slot\":{},\"kind\":\"{}\",\"pos\":[{},{},{}],\"rot\":[{},0,{},0]}}",
            if rows.is_empty() { "" } else { "," },
            full(id),
            full(parent),
            slot.map_or("null".into(), |s| s.to_string()),
            plain(t.node(h).unwrap().kind().as_str()),
            x.pos.x,
            x.pos.y,
            x.pos.z,
            half.cos() * f64::from(1 << 30),
            half.sin() * f64::from(1 << 30),
        );
    }
    for b in [front, back] {
        let p = body_at(w, b);
        let _ = write!(
            rows,
            ",{{\"id\":\"{}\",\"parent\":\"{}\",\"slot\":null,\"kind\":\"humanoid\",\"pos\":[{},{},{}],\"rot\":[{},0,0,0]}}",
            full(b), full(w.ground), p.x, p.y, p.z, 1 << 30
        );
    }
    let snap = format!(
        "{{\"ground\":\"{}\",\"me\":\"{}\",\"crew\":\"{}\",\"stand\":\"{}\",\"slot\":{k},\"held\":\"{}\",\"ends\":[\"{}\",\"{}\"],\"clear\":{clear},\"rows\":[{rows}],\"kinds\":{}}}",
        full(w.ground), full(me), full(crew), full(stand), full(held), full(front), full(back), kinds_json()
    );
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new("node")
        .arg(base.join("tests/edit_served/put_next_client.mjs"))
        .arg(base.join("../../client/src/carry/carry.mjs"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(snap.as_bytes()).unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    println!("  client carry to: {}", text.trim());
    let j = json::parse(text.trim()).unwrap();
    let n = |v: &json::Value| match v {
        json::Value::Int(i) => i64::try_from(*i).unwrap(),
        v => v.to_json().parse::<f64>().unwrap() as i64,
    };
    let arr = |v: &json::Value| match v {
        json::Value::Arr(a) => Value::Array(a.iter().map(|x| int(n(x))).collect()),
        _ => panic!("{v:?}"),
    };
    let walks = match j.get("walks") {
        Some(json::Value::Arr(a)) => a
            .iter()
            .map(|p| {
                let mut m = BTreeMap::from([(1, arr(p.get("1").unwrap()))]);
                if let Some(h) = p.get("3") {
                    m.insert(3, arr(h));
                }
                m
            })
            .collect(),
        _ => Vec::new(),
    };
    (walks, text.contains("\"then\":true"))
}

struct Case {
    frame: String,
    mm: [i64; 4],
    slot: u64,
    who: String,
    exit: String,
}

async fn start(tag: &str, case: &Case) -> String {
    let d = scratch(tag);
    let (facts, _) = three_bays_world(&d);
    let w = seed_entries(&d, &facts, 2, (84, -34), Some(&d.join("entries")));
    let socket = d.join("s");
    let served = serve_with(&w, &socket, None);
    served.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let n = |k: &str| im.nodes[k];
    let (part, stand, own) = match case.frame.as_str() {
        "e1" => (n("yard-frame-e1"), n("yard-stand-e"), 1),
        "e2" => (n("yard-frame-e2"), n("yard-stand-e"), 2),
        _ => (n("yard-frame-e3"), n("yard-stand-e2"), 1),
    };
    let k = if case.slot == 0 { own } else { case.slot };
    let actors: Vec<Actor> = w.souls.iter().map(|s| Actor::Soul(*s)).collect();
    let (url, tokens) = gateway(&socket, &actors).await;
    let mut a = GwSoul::new(&url, &tokens[0], &w, w.souls[0]).await;
    let mut b = GwSoul::new(&url, &tokens[1], &w, w.souls[1]).await;
    let s = Site { w: &w, g: w.ground, crew: pinned_activity(&w, "mars:carry_activity") };
    let home = where_is(&w, part).2;
    let slot = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(stand).unwrap(), t.handle(w.ground).unwrap())
            .unwrap().into_iter().find(|(m, _)| *m == k).unwrap().1
    };
    // Where the cut starts west and east of the slot's middle along its line, um.
    let edge = |side: i64| {
        let (mut lo, mut hi) = (800_000i64, 1_100_000i64);
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            match put_next_cut::cut(&w, part, stand, k, v3(slot.x + side * m, 0, slot.z)) {
                Some(true) => lo = m,
                Some(false) => hi = m,
                None => return None,
            }
        }
        Some(hi)
    };
    println!("  slot {slot:?}; clear of the cut from {:?} west, {:?} east", edge(-1), edge(1));
    let out = if home.z < YARD_MID_Z { -3 * M } else { 3 * M };
    walk_two(&s, &mut a, &mut b, frame_ends(home), "to its edges").await;
    let c = crew_of(&s, &mut a, &mut b, w.ground).await;
    let got = a.act("part:take", c, part_of(part)).await;
    assert_eq!(got.kind, 1, "first take: {got:?}");
    let yard = v3(home.x, 0, home.z + out);
    walk_two(&s, &mut a, &mut b, frame_ends(yard), "out").await;
    let got = a.act("carry:set-down", c, BTreeMap::new()).await;
    assert_eq!(got.kind, 1, "set down: {got:?}");
    let at = where_is(&w, part).2;
    let [te, tw, fe, fw] = case.mm.map(|v| v * 1000);
    let off = |m: Vec3, e: i64, w: i64| -> Pair { (v3(m.x + e, 0, m.z), v3(m.x - w, 0, m.z)) };
    walk_two(&s, &mut a, &mut b, off(at, te, tw), "to its edges again").await;
    still(&w, a.soul);
    still(&w, b.soul);
    let (fb, bb) = (body_of(&w, a.soul), body_of(&w, b.soul));
    let (f, kb) = (body_at(&w, fb), body_at(&w, bb));
    let um = |p: Vec3, q: Vec3| (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt() as i64;
    let span = um(f, kb);
    println!("  taken at: front {:?} back {:?} of the frame's middle {at:?}; span {span} um, half {}", (f.x - at.x, f.z - at.z), (kb.x - at.x, kb.z - at.z), span / 2);
    let got = a.act("part:take", c, part_of(part)).await;
    assert_eq!(got.kind, 1, "second take: {got:?}");
    walk_two(&s, &mut a, &mut b, off(slot, fe, fw), "to its slot").await;
    let show_at = |what: &str| {
        let (f, kb) = (body_at(&w, fb), body_at(&w, bb));
        let place = [span / 2, -span / 2].map(|o| v3(slot.x + o, 0, slot.z));
        let cut = |p: Vec3| put_next_cut::cut(&w, part, stand, k, p);
        println!(
            "  {what}: front {:?} back {:?} um from the slot's middle, apart {}; crew node {:?}; stands in the cut: front {:?} back {:?}; place in the cut: front {:?} back {:?}",
            (f.x - slot.x, f.z - slot.z), (kb.x - slot.x, kb.z - slot.z), um(f, kb), where_is(&w, c).2,
            cut(f), cut(kb), cut(place[0]), cut(place[1])
        );
    };
    show_at("before the put");
    let got = a.act("part:put", c, into_slot(stand, k)).await;
    println!("  put: {} {} {}", got.kind, got.reason, got.detail);
    if got.kind == 1 {
        return format!("half span {}: put at once", span / 2);
    }
    let first = got.reason.clone();
    let next = format!("next: carry to {} {} {k}, then part put {} {} {k}", show(c), show(stand), show(c), show(stand));
    println!("  names the next `{next}`: {}", got.detail.contains(&next));
    let mut reason = got.reason;
    let mut said = got.detail;
    for round in 1..=3 {
        if !said.contains("next: carry to") {
            break;
        }
        let me = if case.who == "b" { bb } else { fb };
        let mut clear = true;
        loop {
            let (walks, then) = client_walks(&w, c, (fb, bb), me, part, stand, k, clear);
            for p in walks {
                let who = if case.who == "b" { &mut b } else { &mut a };
                let got = who.act("eden:walk", w.ground, p).await;
                println!("  round {round} carry to: {} {} {}", got.kind, got.reason, got.detail);
            }
            if !then || !clear {
                break;
            }
            clear = false;
        }
        tokio::time::sleep(Duration::from_millis(1500)).await;
        show_at(&format!("round {round} before the put"));
        let who = if case.who == "b" { &mut b } else { &mut a };
        let got = who.act("part:put", c, into_slot(stand, k)).await;
        println!("  round {round} put: {} {} {}", got.kind, got.reason, got.detail);
        if got.kind == 1 {
            return format!("half span {}: {first}, CLEARED in round {round}", span / 2);
        }
        reason = got.reason;
        said = got.detail;
    }
    // Stuck after three rounds: can the crew get out?
    let mut ends = String::new();
    let mut say = |what: &str, got: &Got| {
        println!("  exit {what}: {} {} {}", got.kind, got.reason, got.detail);
        let _ = write!(ends, " {what}={}{}", got.kind, got.reason);
    };
    match case.exit.as_str() {
        "leave" => {}
        "retake" => {
            walk_two(&s, &mut a, &mut b, off(yard, span / 2, span / 2), "back out").await;
            let got = a.act("carry:set-down", c, BTreeMap::new()).await;
            say("set-down-outside", &got);
            let at = where_is(&w, part).2;
            walk_two(&s, &mut a, &mut b, off(at, 1_020_000, 1_020_000), "wider").await;
            let got = a.act("part:take", c, part_of(part)).await;
            say("retake", &got);
            walk_two(&s, &mut a, &mut b, off(slot, 1_020_000, 1_020_000), "in again").await;
            show_at("retaken");
            let got = a.act("part:put", c, into_slot(stand, k)).await;
            say("put-after-retake", &got);
        }
        _ => {
            let got = a.act("carry:set-down", c, BTreeMap::new()).await;
            say("set-down-here", &got);
            println!("  the frame is now {:?}", where_is(&w, part));
        }
    }
    let got = b.act("activity:leave", c, BTreeMap::new()).await;
    say("back-leaves", &got);
    let got = a.act("activity:leave", c, BTreeMap::new()).await;
    say("front-leaves", &got);
    let got = b.act("eden:walk", w.ground, to_point(v3(slot.x - 3 * M, 0, slot.z + out))).await;
    say("back-walks-off", &got);
    let got = a.act("eden:walk", w.ground, to_point(v3(slot.x + 3 * M, 0, slot.z + out))).await;
    say("front-walks-off", &got);
    println!("  in the end the frame is {:?}, front {:?} back {:?}", where_is(&w, part), body_at(&w, fb), body_at(&w, bb));
    format!("half span {}: {first}, NOT CLEARED in three rounds (last {reason});{ends}", span / 2)
}

#[test]
#[ignore = "probe"]
fn put_next_probe() {
    let starts = std::env::var("PUT_STARTS").unwrap_or_else(|_| "e3,980,980,980,980,0,f,setdown".into());
    let mut all = Vec::new();
    for (n, t) in starts.split(';').filter(|t| !t.is_empty()).enumerate() {
        let f: Vec<&str> = t.split(',').collect();
        let case = Case {
            frame: f[0].into(),
            mm: [1, 2, 3, 4].map(|i| f[i].parse().unwrap()),
            slot: f[5].parse().unwrap(),
            who: f[6].into(),
            exit: f[7].into(),
        };
        println!("START {n} {t}");
        let tag = format!("p5612{}x{n}", std::process::id() % 1000);
        let r = std::thread::spawn(move || {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(start(&tag, &case))
        })
        .join()
        .unwrap_or_else(|_| "the start's own steps failed (see above)".into());
        println!("RESULT {n} {t} => {r}");
        all.push(format!("{t} => {r}"));
    }
    println!("SUMMARY\n{}", all.join("\n"));
}
