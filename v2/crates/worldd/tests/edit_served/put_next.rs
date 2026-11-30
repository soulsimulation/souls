//! #5612 probe: a4's last steps of a frame's way home (set down, taken up by its edges, carried to its stand, put) on
//! a4's own stands, and, when the put is refused, its named next followed as written by the client's own `carry to`.
//! Starts from PUT_STARTS: `frame,te,tw,fe,fw,slot,who,exit` (mm; `;` between starts).
use super::*;
use replica::world_model::{plain, show};
use std::fmt::Write as _;

type Pair = (Vec3, Vec3);

pub fn full(id: Id) -> String {
    format!("{:032x}-{}", 1, id.counter())
}

/// A made-up holder of this probe's own: `mars:frame_stand`'s entry with one place, in its middle.
const CRADLE: &str = r#"{"format": "souls-entry/1", "kind": "yard:cradle", "owner": "thing",
  "slots": {"frame": {"admits": "thing", "kinds": ["mars:rack_upright"], "most": 1, "at_mm": [0, 100, 0]}},
  "geometry": {"under": "open", "bounds_mm": [1419, 300, 600]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

fn kinds_json() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
    let mut out = vec![format!("\"yard:cradle\":{CRADLE}")];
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

fn to_req(crew: Id, stand: Id, k: u64) -> String {
    format!("{{\"kind\":\"carry\",\"do\":\"to\",\"crew\":\"{}\",\"where\":\"{}\",\"slot\":\"{k}\"}}", full(crew), full(stand))
}

fn grip_req(part: Id, end: &str) -> String {
    format!("{{\"kind\":\"carry\",\"do\":\"grip\",\"thing\":\"{}\",\"end\":\"{end}\"}}", full(part))
}

/// What the engine's own print (added to the checkout for the run, never committed) has said since last asked.
fn engine_said() {
    static SEEN: std::sync::Mutex<usize> = std::sync::Mutex::new(0);
    let Ok(p) = std::env::var("PUT_PROBE") else { return };
    let Ok(t) = std::fs::read_to_string(p) else { return };
    let mut seen = SEEN.lock().unwrap();
    for l in t.lines().skip(*seen) {
        println!("  {l}");
    }
    *seen = t.lines().count();
}

/// Both Souls to their ends of `part` by the client's own `carry grip`, the front's and the back's.
async fn grip_both(w: &Seeded, a: &mut GwSoul, b: &mut GwSoul, part: Id, (fb, bb): (Id, Id), c: Option<Id>) -> bool {
    let crew = c.unwrap_or(part);
    (a.crew, b.crew) = (None, None);
    let mut ok = true;
    let (p, _) = client_walks(w, crew, (fb, bb), fb, part, &grip_req(part, "front"), true);
    let (q, _) = client_walks(w, crew, (fb, bb), bb, part, &grip_req(part, "back"), true);
    let (p, q) = (p[0].clone(), q[0].clone());
    a.send("eden:walk", w.ground, p).await;
    b.send("eden:walk", w.ground, q).await;
    for got in [a.end().await, b.end().await] {
        println!("  carry grip: {} {} {}", got.kind, got.reason, got.detail);
        ok &= got.kind == 1;
    }
    (a.crew, b.crew) = (c, c);
    ok
}

/// The client's walks for `carry to <crew> <stand> <k>` sent by `me`: each parameter 1 and heading 3; whether more follow.
#[allow(clippy::too_many_arguments)]
pub fn client_walks(
    w: &Seeded,
    crew: Id,
    (front, back): (Id, Id),
    me: Id,
    held: Id,
    req: &str,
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
        "{{\"ground\":\"{}\",\"me\":\"{}\",\"crew\":\"{}\",\"req\":{req},\"held\":\"{}\",\"ends\":[\"{}\",\"{}\"],\"clear\":{clear},\"rows\":[{rows}],\"kinds\":{}}}",
        full(w.ground), full(me), full(crew), full(held), full(front), full(back), kinds_json()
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
    println!("  client {req}: {}", text.trim());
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
                if let Some(json::Value::Str(_)) = p.get("1") {
                    return BTreeMap::from([(1, w.ground.to_value()), (3, arr(p.get("3").unwrap()))]);
                }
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

/// A new folder for one world: never one that is there already, and nothing is removed.
pub fn fresh(tag: &str) -> PathBuf {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() % 100_000_000;
    let d = std::env::temp_dir().join(format!("{tag}-{now}"));
    std::fs::create_dir(&d).expect("a folder of its own, not there already");
    d
}

/// A creator's place of a thing of the kind `kind`, in a slot or on the open ground at (x, z) µm.
pub fn thing(w: &Seeded, rules: &replica::tree::Rules, kind: &str, at: Result<(Id, u64), (i64, i64)>) -> Op {
    let full = rules.kinds.keys().find(|k| k.starts_with(&format!("{kind}@"))).unwrap_or_else(|| panic!("{kind}")).clone();
    let (parent, slot, position, support) = match at {
        Ok((holder, k)) => (holder, Some(k), Vec3::ZERO, Support::Slot),
        Err((x, z)) => (w.ground, None, v3(x, 0, z), Support::Surface { surface: w.ground, height: 0 }),
    };
    Op::Place {
        name: 1,
        kind: Name::new(&full).unwrap(),
        parent: Ref::Node(parent),
        at: Spot { slot, position, orientation: Quat::IDENTITY, support },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

/// Points out from the frame's east post where it goes, each a distance in µm from its box: across its face along the
/// frame's line (0 degrees), across its other face (90) and from its corner between; for the engine's print.
fn ground_points(w: &Seeded, part: Id, goes: (Id, Option<u64>, Vec3), mid: Vec3) {
    let Ok(p) = std::env::var("PUT_PROBE") else { return };
    let mut t = String::new();
    for side in [1i64, -1] {
        for deg in [0, 15, 22, 30, 45, 60, 67, 75, 90] {
            for mm10 in [3400i64, 3405, 3410, 3415, 3420, 3425] {
                let a = f64::from(deg).to_radians();
                let d = (mm10 * 100) as f64;
                let x = mid.x + side * (610_000 + (d * a.cos()).round() as i64);
                let z = mid.z + if deg == 0 { 0 } else { 38_000 + (d * a.sin()).round() as i64 };
                // At 90 degrees, off the middle of the post's side face.
                let x = if deg == 90 { mid.x + side * 572_000 } else { x };
                let cut = put_next_cut::cut(w, part, goes, v3(x, 0, z));
                let _ = writeln!(t, "side{side}:{deg}deg:{}.{}mm:put-check-inside={cut:?} {x} {z}", mm10 / 10, mm10 % 10);
            }
        }
    }
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(format!("{p}.points")).unwrap();
    f.write_all(t.as_bytes()).unwrap();
}

pub struct Case {
    frame: String,
    mm: [i64; 4],
    slot: u64,
    who: String,
    exit: String,
    /// How the first walk into the slot goes: a4's (`a4`) or the client's own `carry to` by the front (`client`).
    way: String,
}

async fn start(tag: &str, case: &Case) -> String {
    let d = fresh(tag);
    let (facts, _) = three_bays_world(&d);
    std::fs::write(d.join("entries/yard_cradle.json"), CRADLE).unwrap();
    let w = seed_entries(&d, &facts, 3, (84, -27), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa8);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let served = serve_with(&w, &socket, None);
    served.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let n = |k: &str| im.nodes[k];
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut place = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes()).unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            assert_eq!(got.kind, 1, "placed: {got:?}");
            return got.names[&1];
        }
    };
    let row = case.frame == "row";
    let (part, stand, own) = match case.frame.as_str() {
        // A stand and its frame as a creator places them; the row's middle place, at its middle, and its 12 ft frame.
        "cs" => {
            let stand = place(thing(&w, &rules, "mars:frame_stand", Err((84 * M, -28 * M))));
            (place(thing(&w, &rules, "mars:rack_upright", Ok((stand, 1)))), stand, 1)
        }
        "row" => {
            let stand = place(thing(&w, &rules, "mars:deck_row_2", Err((78 * M, -26_500_000))));
            (place(thing(&w, &rules, "mars:rack_upright_12ft", Ok((stand, 1)))), stand, 2)
        }
        "cr" => (n("yard-frame-e3"), place(thing(&w, &rules, "yard:cradle", Err((84 * M, -28 * M)))), 1),
        "e1" => (n("yard-frame-e1"), n("yard-stand-e"), 1),
        "e2" => (n("yard-frame-e2"), n("yard-stand-e"), 2),
        _ => (n("yard-frame-e3"), n("yard-stand-e2"), 1),
    };
    let point = case.slot == 99;
    let k = if case.slot == 0 || point { own } else { case.slot };
    let actors: Vec<Actor> = w.souls.iter().map(|s| Actor::Soul(*s)).collect();
    let (url, tokens) = gateway(&socket, &actors).await;
    let mut a = GwSoul::new(&url, &tokens[0], &w, w.souls[0]).await;
    let mut b = GwSoul::new(&url, &tokens[1], &w, w.souls[1]).await;
    let mut third = GwSoul::new(&url, &tokens[2], &w, w.souls[2]).await;
    let s = Site { w: &w, g: w.ground, crew: pinned_activity(&w, "mars:carry_activity") };
    let home = where_is(&w, part).2;
    let slot = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(stand).unwrap(), t.handle(w.ground).unwrap())
            .unwrap().into_iter().find(|(m, _)| *m == k).unwrap().1
    };
    // Or a point on the open ground, off everything.
    let slot = if point { v3(84 * M, 0, -28 * M) } else { slot };
    let goes = if point { (w.ground, None, slot) } else { (stand, Some(k), Vec3::ZERO) };
    let put_to = || match point {
        true => BTreeMap::from([(1, w.ground.to_value()), (3, Value::Array(vec![int(slot.x), int(0), int(slot.z)]))]),
        false => into_slot(stand, k),
    };
    let to_words = |c: Id| match point {
        true => format!("{{\"kind\":\"carry\",\"do\":\"to\",\"crew\":\"{}\",\"where\":\"84.000,-28.000\"}}", full(c)),
        false => to_req(c, stand, k),
    };
    // Where the cut starts west and east of the slot's middle along its line, um.
    let edge = |side: i64| {
        let (mut lo, mut hi) = (800_000i64, 1_100_000i64);
        while hi - lo > 1 {
            let m = (lo + hi) / 2;
            match put_next_cut::cut(&w, part, goes, v3(slot.x + side * m, 0, slot.z)) {
                Some(true) => lo = m,
                Some(false) => hi = m,
                None => return None,
            }
        }
        Some(hi)
    };
    println!("  slot {slot:?}; clear of the cut from {:?} west, {:?} east", edge(-1), edge(1));
    // Off the stand, on the side with ground (it ends 1.2 m south of the second stand).
    let solids = |when: &str| {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let g = t.handle(w.ground).unwrap();
        for h in t.children(g).unwrap() {
            for s in sim::ground::scene::solids_under(t, *h, g).unwrap_or_default() {
                let xs = s.ring.iter().map(|p| p[0] - slot.x);
                let zs = s.ring.iter().map(|p| p[1] - slot.z);
                let (x0, x1) = (xs.clone().min().unwrap(), xs.max().unwrap());
                let (z0, z1) = (zs.clone().min().unwrap(), zs.max().unwrap());
                if x0 < 1_300_000 && x1 > -1_300_000 && z0 < 700_000 && z1 > -700_000 {
                    let n = t.node(*h).unwrap();
                    println!("  solid {when}: under {} {}: x {x0}..{x1} z {z0}..{z1} y {}..{}", plain(n.kind().as_str()), show(n.id()), s.y0, s.y1);
                }
            }
        }
    };
    solids("at the start");
    let out = if home.z < -27 * M { 3 * M } else { -3 * M };
    walk_two(&s, &mut a, &mut b, frame_ends(home), "to its edges").await;
    // Out of the row, as a4's crews take a frame out of a bay: a crew on the frame itself, then `part:unseat`.
    let c = crew_of(&s, &mut a, &mut b, if row { part } else { w.ground }).await;
    let first = if row { "part:unseat" } else { "part:take" };
    let got = a.act(first, c, part_of(part)).await;
    assert_eq!(got.kind, 1, "first {first}: {got:?}");
    // West of the stand, where a4's crew comes from.
    let yard = if row { v3(84 * M, 0, -28_500_000) } else { v3(home.x - 8 * M, 0, if home.z < YARD_MID_Z { -28 * M } else { -20 * M }) };
    walk_two(&s, &mut a, &mut b, frame_ends(yard), "out").await;
    let got = a.act("carry:set-down", c, BTreeMap::new()).await;
    assert_eq!(got.kind, 1, "set down: {got:?}");
    let at = where_is(&w, part).2;
    let [te, tw, fe, fw] = case.mm.map(|v| v * 1000);
    let off = |m: Vec3, e: i64, w: i64| -> Pair { (v3(m.x + e, 0, m.z), v3(m.x - w, 0, m.z)) };
    let (fb, bb) = (body_of(&w, a.soul), body_of(&w, b.soul));
    if te == 0 {
        assert!(grip_both(&w, &mut a, &mut b, part, (fb, bb), Some(c)).await, "carry grip");
    } else {
        // Off first: a walk of 50 mm or less ends where it starts.
        walk_two(&s, &mut a, &mut b, off(at, 1_500_000, 1_500_000), "off its edges").await;
        walk_two(&s, &mut a, &mut b, off(at, te, tw), "to its edges again").await;
    }
    still(&w, a.soul);
    still(&w, b.soul);
    let (f, kb) = (body_at(&w, fb), body_at(&w, bb));
    let um = |p: Vec3, q: Vec3| (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt() as i64;
    let span = um(f, kb);
    println!("  by the log, taken at: front {:?} back {:?} of the frame's middle {at:?}; span {span} um, half {}", (f.x - at.x, f.z - at.z), (kb.x - at.x, kb.z - at.z), span / 2);
    let got = a.act("part:take", c, part_of(part)).await;
    if got.kind != 1 {
        println!("  second take: {} {} {}", got.kind, got.reason, got.detail);
        return format!("half span {}: the take refused it: {}", span / 2, got.reason);
    }
    engine_said();
    if case.way == "client" {
        let mut clear = true;
        loop {
            let (walks, then) = client_walks(&w, c, (fb, bb), fb, part, &to_words(c), clear);
            for p in walks {
                let got = a.act("eden:walk", w.ground, p).await;
                println!("  first carry to: {} {} {}", got.kind, got.reason, got.detail);
                assert_eq!(got.kind, 1, "the first carry to");
            }
            if !then || !clear {
                break;
            }
            clear = false;
        }
        tokio::time::sleep(Duration::from_millis(1500)).await;
    } else {
        walk_two(&s, &mut a, &mut b, off(slot, fe, fw), "to its slot").await;
    }
    let show_at = |what: &str| {
        let (f, kb) = (body_at(&w, fb), body_at(&w, bb));
        let place = [span / 2, -span / 2].map(|o| v3(slot.x + o, 0, slot.z));
        let cut = |p: Vec3| put_next_cut::cut(&w, part, goes, p);
        println!(
            "  by the log, {what}: front {:?} back {:?} um from the slot's middle, apart {}; crew node {:?}; stands in the cut: front {:?} back {:?}; place in the cut: front {:?} back {:?}",
            (f.x - slot.x, f.z - slot.z), (kb.x - slot.x, kb.z - slot.z), um(f, kb), where_is(&w, c).2,
            cut(f), cut(kb), cut(place[0]), cut(place[1])
        );
    };
    // `third<mm*10>`: a Soul of no crew stands that far off the side face of the part's east post, asked before the put.
    if let Some(mm10) = case.exit.strip_prefix("third") {
        let off = 38_000 + mm10.parse::<i64>().unwrap() * 100;
        for at in [v3(slot.x, 0, slot.z - 1_000_000), v3(slot.x + 572_000, 0, slot.z - off)] {
            let got = third.act("eden:walk", w.ground, to_point(at)).await;
            println!("  the third Soul to {at:?}: {} {} {}", got.kind, got.reason, got.detail);
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
        let at = body_at(&w, body_of(&w, third.soul));
        println!("  by the log, the third Soul {} um off the post's side face, x {} from the slot's middle", slot.z - 38_000 - at.z, at.x - slot.x);
    }
    show_at("before the put");
    solids("before the put");
    ground_points(&w, part, goes, slot);
    let got = a.act("part:put", c, put_to()).await;
    println!("  put: {} {} {}", got.kind, got.reason, got.detail);
    engine_said();
    if got.kind == 1 {
        // The ground as it is once the part is in, asked by a take the crew need not be given.
        still(&w, a.soul);
        if case.exit.starts_with("third") {
            let at = body_at(&w, body_of(&w, third.soul));
            println!("  committed; by the log, the third Soul {} um off the post's side face", slot.z - 38_000 - at.z);
            let got = third.act("eden:walk", w.ground, to_point(v3(slot.x, 0, slot.z - 1_100_000))).await;
            println!("  the third Soul walks off after the commit: {} {} {}", got.kind, got.reason, got.detail);
        }
        show_at("after the commit");
        ground_points(&w, part, goes, slot);
        let got = a.act("part:take", c, part_of(part)).await;
        println!("  asked again for the ground: take {} {}", got.kind, got.reason);
        engine_said();
        for (who, soul) in [("front", &mut a), ("back", &mut b)] {
            let me = if who == "front" { fb } else { bb };
            let at = body_at(&w, me);
            println!("  {who} in the end at {:?} from the middle", (at.x - slot.x, at.z - slot.z));
            let _ = soul;
        }
        return format!("half span {}: put at once", span / 2);
    }
    let first = got.reason.clone();
    let to = if point { "84.000,-28.000".to_owned() } else { format!("{} {k}", show(stand)) };
    let next = format!("next: carry to {} {to}, then part put {} {to}", show(c), show(c));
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
            let (walks, then) = client_walks(&w, c, (fb, bb), me, part, &to_words(c), clear);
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
        let got = who.act("part:put", c, put_to()).await;
        println!("  round {round} put: {} {} {}", got.kind, got.reason, got.detail);
        engine_said();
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
            let got = a.act("part:put", c, put_to()).await;
            say("put-after-retake", &got);
            engine_said();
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
            way: f.get(8).unwrap_or(&"a4").to_string(),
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

/// #5612, the spans `carry grip` gives: each frame taken where it stands in its stand, then set down in the yard and
/// taken again, the two coming to it from another side each time; every walk the client's own.
#[test]
#[ignore = "probe"]
fn put_next_grips() {
    tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(async {
        let d = fresh("p5612g");
        let (facts, _) = three_bays_world(&d);
        let w = seed_entries(&d, &facts, 2, (84, -27), Some(&d.join("entries")));
        let socket = d.join("s");
        let served = serve_with(&w, &socket, None);
        served.line("listening ", 120);
        let im = import_eden::load(&facts).unwrap();
        let actors: Vec<Actor> = w.souls.iter().map(|s| Actor::Soul(*s)).collect();
        let (url, tokens) = gateway(&socket, &actors).await;
        let mut a = GwSoul::new(&url, &tokens[0], &w, w.souls[0]).await;
        let mut b = GwSoul::new(&url, &tokens[1], &w, w.souls[1]).await;
        let s = Site { w: &w, g: w.ground, crew: pinned_activity(&w, "mars:carry_activity") };
        let part = im.nodes["yard-frame-e3"];
        let round = std::env::var("PUT_ROUNDS").ok().and_then(|r| r.parse().ok()).unwrap_or(16);
        let mut c: Option<Id> = None;
        for n in 0..round {
            let at = where_is(&w, part).2;
            let turn = |k: usize| {
                let t = std::f64::consts::TAU * k as f64 / 8.0 + 0.2;
                v3(at.x + (2.5e6 * t.cos()) as i64, 0, at.z + (2.5e6 * t.sin()) as i64)
            };
            // From `n` eighths round for the front; the back from another side.
            let (p, q) = (turn(n), turn(n + 3 + n / 8));
            println!("GRIP {n}: from {:?} and {:?} of the frame", (p.x - at.x, p.z - at.z), (q.x - at.x, q.z - at.z));
            for (soul, to) in [(&mut a, p), (&mut b, q)] {
                let got = soul.act("eden:walk", w.ground, to_point(to)).await;
                println!("  to its start: {} {} {}", got.kind, got.reason, got.detail);
            }
            let ids = (body_of(&w, a.soul), body_of(&w, b.soul));
            if !grip_both(&w, &mut a, &mut b, part, ids, c).await {
                println!("GRIPPED {n} => a grip walk was refused");
                continue;
            }
            let crew = match c {
                Some(c) => c,
                None => crew_of(&s, &mut a, &mut b, w.ground).await,
            };
            c = Some(crew);
            let got = a.act("part:take", crew, part_of(part)).await;
            println!("GRIPPED {n} => take {} {} {}", got.kind, got.reason, got.detail);
            engine_said();
            if got.kind != 1 {
                continue;
            }
            if n == 0 {
                walk_two(&s, &mut a, &mut b, frame_ends(v3(at.x - 8 * M, 0, -28 * M)), "out of the stand").await;
            }
            let got = a.act("carry:set-down", crew, BTreeMap::new()).await;
            println!("  set down: {} {} {}", got.kind, got.reason, got.detail);
        }
    });
}

/// The span the engine last stored at a take, by its own print.
fn last_span() -> i64 {
    let t = std::fs::read_to_string(std::env::var("PUT_PROBE").expect("the engine's print")).unwrap();
    let l = t.lines().rfind(|l| l.starts_with("ENGINE take")).expect("a take");
    l.rsplit(' ').next().unwrap().parse().unwrap()
}

/// #5612, the two halves in one run: PUT_ROUNDS takes by the client's own `carry grip` in one world, every span said;
/// each one short of the cut is carried to a point by the client's `carry to`, put there (or `here`), and, refused, its
/// next is followed as written by the front or the back, three rounds at most. Then it is set down for the next take.
#[test]
#[ignore = "probe"]
fn put_next_joined() {
    tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(async {
        let d = fresh("p5612j");
        let (facts, _) = three_bays_world(&d);
        let w = seed_entries(&d, &facts, 2, (84, -27), Some(&d.join("entries")));
        let socket = d.join("s");
        let served = serve_with(&w, &socket, None);
        served.line("listening ", 120);
        let im = import_eden::load(&facts).unwrap();
        let actors: Vec<Actor> = w.souls.iter().map(|s| Actor::Soul(*s)).collect();
        let (url, tokens) = gateway(&socket, &actors).await;
        let mut a = GwSoul::new(&url, &tokens[0], &w, w.souls[0]).await;
        let mut b = GwSoul::new(&url, &tokens[1], &w, w.souls[1]).await;
        let s = Site { w: &w, g: w.ground, crew: pinned_activity(&w, "mars:carry_activity") };
        let part = im.nodes["yard-frame-e3"];
        let rounds: usize = std::env::var("PUT_ROUNDS").unwrap().parse().unwrap();
        let mut c: Option<Id> = None;
        let mut short = 0usize;
        for n in 0..rounds {
            let at = where_is(&w, part).2;
            // The two start 1.6 to 3.2 m off, on sides that change every take.
            let far = 1.6e6 + 0.4e6 * (n % 5) as f64;
            let turn = |k: usize, more: f64| {
                let t = std::f64::consts::TAU * k as f64 / 8.0 + more;
                v3(at.x + (far * t.cos()) as i64, 0, at.z + (far * t.sin()) as i64)
            };
            let (p, q) = (turn(n, 0.1 * n as f64), turn(n + 3 + n / 8, 0.07 * n as f64));
            for (soul, to) in [(&mut a, p), (&mut b, q)] {
                let got = soul.act("eden:walk", w.ground, to_point(to)).await;
                if got.kind != 1 {
                    println!("  to its start: {} {} {}", got.kind, got.reason, got.detail);
                }
            }
            let ids = (body_of(&w, a.soul), body_of(&w, b.soul));
            if !grip_both(&w, &mut a, &mut b, part, ids, c).await {
                println!("JOIN {n} => a grip walk was refused");
                continue;
            }
            let crew = match c {
                Some(c) => c,
                None => crew_of(&s, &mut a, &mut b, w.ground).await,
            };
            c = Some(crew);
            let got = a.act("part:take", crew, part_of(part)).await;
            if got.kind != 1 {
                println!("JOIN {n} => take refused {} {}", got.reason, got.detail);
                continue;
            }
            engine_said();
            let span = last_span();
            if n == 0 {
                walk_two(&s, &mut a, &mut b, frame_ends(v3(at.x - 8 * M, 0, -28 * M)), "out of the stand").await;
            }
            if span >= 2 * 952_001 {
                println!("JOIN {n} => span {span}: not short, set down");
                let got = a.act("carry:set-down", crew, BTreeMap::new()).await;
                println!("  set down: {} {}", got.kind, got.reason);
                continue;
            }
            // Short: the front's or the back's, at a point or `here`, in turn.
            let (back, here) = (short % 2 == 1, short % 4 >= 2);
            short += 1;
            let goal = if at.x < 82 * M { (84, -28) } else { (80, -28) };
            let to = format!("{}.000,{}.000", goal.0, goal.1);
            let to_req = |to: &str| format!("{{\"kind\":\"carry\",\"do\":\"to\",\"crew\":\"{}\",\"where\":\"{to}\"}}", full(crew));
            println!("SHORT {n}: span {span}, sender {}, {}", if back { "back" } else { "front" }, if here { "here" } else { "a point" });
            let mut where_to = to.clone();
            let (walks, _) = client_walks(&w, crew, ids, ids.0, part, &to_req(&to), true);
            for p in walks {
                let got = a.act("eden:walk", w.ground, p).await;
                println!("  first carry to {to}: {} {} {}", got.kind, got.reason, got.detail);
            }
            tokio::time::sleep(Duration::from_millis(1500)).await;
            let mut put = BTreeMap::from([
                (1, w.ground.to_value()),
                (3, Value::Array(vec![int(goal.0 * M), int(0), int(goal.1 * M)])),
            ]);
            if here {
                let req = format!("{{\"kind\":\"part\",\"do\":\"put\",\"crew\":\"{}\",\"into\":\"here\"}}", full(crew));
                let me = if back { ids.1 } else { ids.0 };
                put = client_walks(&w, crew, ids, me, part, &req, true).0[0].clone();
            }
            let mut end = String::new();
            for round in 0..=3 {
                let me = if back { ids.1 } else { ids.0 };
                let who = if back { &mut b } else { &mut a };
                if round > 0 {
                    let (walks, _) = client_walks(&w, crew, ids, me, part, &to_req(&where_to), true);
                    for p in walks {
                        let got = who.act("eden:walk", w.ground, p).await;
                        println!("  round {round} carry to {where_to}: {} {} {}", got.kind, got.reason, got.detail);
                    }
                    tokio::time::sleep(Duration::from_millis(1500)).await;
                }
                let got = who.act("part:put", crew, put.clone()).await;
                println!("  round {round} put: {} {} {}", got.kind, got.reason, got.detail);
                engine_said();
                if got.kind == 1 {
                    end = if round == 0 { "PUT AT ONCE".into() } else { format!("CLEARED in round {round}") };
                    break;
                }
                end = format!("NOT CLEARED after {round} rounds, last {}", got.reason);
                // The next as it is written: `carry to <crew> x,z, then part put <crew> x,z` (the put's own words).
                let next = format!("next: carry to {} ", show(crew));
                let Some(rest) = got.detail.split(&next).nth(1) else {
                    end = format!("{end}; its answer names no `carry to`: {}", got.detail);
                    break;
                };
                where_to = rest.split(", then part put").next().unwrap().to_owned();
                let xz: Vec<i64> = where_to
                    .split(',')
                    .map(|v| (v.parse::<f64>().unwrap() * 1e6).round() as i64)
                    .collect();
                put = BTreeMap::from([
                    (1, w.ground.to_value()),
                    (3, Value::Array(vec![int(xz[0]), int(0), int(xz[1])])),
                ]);
            }
            println!("JOIN {n} => span {span} SHORT, {} {}: {end}", if back { "back sends" } else { "front sends" }, if here { "here" } else { "at a point" });
            if where_is(&w, part).0 == Some(crew) {
                let got = a.act("carry:set-down", crew, BTreeMap::new()).await;
                println!("  set down: {} {}", got.kind, got.reason);
            }
        }
        println!("JOINED: {short} of {rounds} takes were short");
    });
}
