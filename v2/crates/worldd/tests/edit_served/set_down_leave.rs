//! #5618: after a crew whose put was refused sets its part down and leaves, can each carrier walk to an ordinary place
//! about 5 m away? Everything is fixed here before any run (the plan is on the issue). Positions are read only by
//! [`rest`]; `body_at` and `logged()` decide nothing (they are used by [`StandCrew::led`] for a mark nothing here reads,
//! and by `walk_end` in the setup, which only prints them).
use super::*;
use std::sync::OnceLock;

/// The bearings tried, in this order, as (x, z) in µm of a metre: east, then every 45 degrees.
const WAYS: [(&str, i64, i64); 8] = [
    ("E", 1_000_000, 0),
    ("SE", 707_107, 707_107),
    ("S", 0, 1_000_000),
    ("SW", -707_107, 707_107),
    ("W", -1_000_000, 0),
    ("NW", -707_107, -707_107),
    ("N", 0, -1_000_000),
    ("NE", 707_107, -707_107),
];
/// How far out each destination is, m, and the fixed fallback when the ground built whole does not hold it.
const FAR: [i64; 2] = [5, 6];
/// A point beside a destination is this far to each side of it, across its bearing, m.
const ASIDE: i64 = 1;
/// A walk reaches its point only when it is done and the body is at rest this near it, µm.
const REACHED: i64 = 50_000;
/// A point that a refusal names counts as a way out only when it is this far from the frame's middle, µm.
const AWAY: i64 = 4_000_000;
/// How many times a refusal's named next is followed in one direction.
const ROUNDS: usize = 3;
/// The valid directions a start needs.
const LEAST: usize = 4;
/// How far each carrier is sent from the frame's middle for a past-the-cap start, µm, one for each world tried.
const PAST_CAP: [i64; TRIES] = [840_000, 830_000, 820_000];
/// The pen's inside half size, and its walls' half thickness, mm.
const PEN: (i64, i64) = (2_200, 100);

/// Where the ring's control Soul goes before the ring is placed, outside it, µm.
const OUTSIDE: Vec3 = Vec3 {
    x: 53_000_000,
    y: 0,
    z: -15_000_000,
};

/// The kinds of start, and the two the test is tried on first.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Walls,
    Wall,
    Far,
    /// A crew inside a closed ring of solids, placed before anyone has a body: nobody in it can get out.
    Pen,
    /// The same crew, with no ring.
    Free,
}
use Kind::*;

impl Kind {
    /// The middle the destinations are round, which the frame's own must be within 100 mm of, µm.
    fn centre(self) -> Vec3 {
        match self {
            Walls | Wall => v3(58_750_000, 0, -28_000_000),
            Far => v3(OPEN.0, 0, OPEN.1),
            Pen | Free => v3(53_000_000, 0, -20_000_000),
        }
    }

    fn side(self) -> Side {
        match self {
            Walls => Side::Walls,
            Wall => Side::Wall,
            _ => Side::Far,
        }
    }
}

/// Where a Soul is sent: a bearing, its point, and the valid points beside it.
#[derive(Clone, Debug, PartialEq)]
struct Dest {
    way: &'static str,
    at: Vec3,
    beside: Vec<Vec3>,
}

/// The pen round its kind's centre: four walls with no gap, 2.5 m tall, as one thing.
fn pen(w: &Seeded) -> Op {
    let (inside, half) = PEN;
    let (off, long) = (inside + half, inside + 2 * half);
    let mut op = solids(
        w,
        &[
            [0, -off, long, half],
            [0, off, long, half],
            [-off, 0, half, long],
            [off, 0, half, long],
        ],
    );
    if let Op::Place { at, .. } = &mut op {
        at.position = Pen.centre();
    }
    op
}

/// How far the farthest corner of `kind`'s walls is from its centre, µm: every destination is farther than that.
fn walls_reach(kind: Kind) -> i64 {
    let near = |x: i64| v3(x, 0, BLOCKERS.1 + 100_000);
    let c = kind.centre();
    match kind {
        Walls => plan(near(BLOCKERS.0 + 1_000_000), c)
            .max(plan(near(BLOCKERS.0 - WALLS_APART - 1_000_000), c)),
        Wall => plan(near(BLOCKERS.0 + 1_000_000), c),
        Pen => {
            let out = (PEN.0 + 2 * PEN.1) * 1000;
            plan(v3(c.x + out, 0, c.z + out), c)
        }
        Far | Free => 0,
    }
}

/// The destinations round `kind`'s centre that the ground built whole from `w`'s tree holds, with the points beside
/// each that it holds.
fn choose(w: &Seeded, kind: Kind) -> Vec<Dest> {
    let (copy, rules) = served_copy(w);
    let town = committed_town(&copy, rules, w.ground);
    let holds = |p: Vec3| town.surfaces[&w.ground].holds([p.x, p.z]);
    let c = kind.centre();
    let mut out = Vec::new();
    for (way, x, z) in WAYS {
        let at = FAR
            .iter()
            .map(|m| v3(c.x + x * m, 0, c.z + z * m))
            .find(|p| {
                let good = holds(*p);
                if !good {
                    say!("{kind:?}: the whole build does not hold {way} at {p:?}");
                }
                good
            });
        let Some(at) = at else { continue };
        assert!(plan(at, c) > walls_reach(kind) + HUMAN_RADIUS * 1000);
        let beside = [1, -1].map(|s| v3(at.x - z * s * ASIDE, 0, at.z + x * s * ASIDE));
        let beside = beside.into_iter().filter(|p| holds(*p)).collect();
        out.push(Dest { way, at, beside });
    }
    out
}

/// One walk by a Soul's own intent, as `walk:<x>,<z>` sends it, and what came of it.
struct Walked {
    kind: u64,
    reason: String,
    detail: String,
    from: Vec3,
    at: Vec3,
    /// The world's own moves of the body since it was sent.
    moved: Vec<String>,
    to: Vec3,
}

impl Walked {
    /// `done`, at rest within [`REACHED`], and the world moved nobody meanwhile.
    fn reached(&self) -> bool {
        self.near() && self.moved.is_empty()
    }

    fn near(&self) -> bool {
        let done = self.kind == 1 && (self.reason.is_empty() || self.reason == "done");
        done && plan(self.at, self.to) <= REACHED
    }
}

/// Sends `body` (its first intent may be what gives it one) to `to`; `Err` when a reading is not at rest.
fn go(
    w: &Seeded,
    h: &mut Hand,
    body: Option<Id>,
    to: Vec3,
    what: &str,
) -> Result<(Id, Walked), String> {
    let unread = || format!("{what}: no reading at rest");
    let from = match body {
        Some(b) => rest(w, &[b]).ok_or_else(unread)?[0],
        None => to,
    };
    let mark = records(w).len();
    let t0 = Instant::now();
    h.crew = None;
    h.walk_to(w.ground, to);
    let got = socket_end(&mut h.s);
    let took = t0.elapsed().as_millis();
    let body = body.unwrap_or_else(|| body_of(w, h.soul));
    let at = rest(w, &[body]).ok_or_else(unread)?[0];
    let moved: Vec<String> = events(w, mark, &MOVED, &[body])
        .iter()
        .map(|(name, _, f)| format!("{name} {f:?}"))
        .collect();
    let out = Walked {
        kind: got.kind,
        reason: got.reason,
        detail: got.detail,
        from,
        at,
        moved,
        to,
    };
    say!(
        "{what}: walk to {to:?}: answer {} {:?} {:?} after {took} ms; from {:?} to {:?}, moved {} µm, {} µm from its point; reached {}; the world's moves of it {:?}; every word on or naming it {:?}",
        out.kind,
        out.reason,
        out.detail,
        out.from,
        out.at,
        plan(out.from, out.at),
        plan(out.at, to),
        out.reached(),
        out.moved,
        words(w, mark, &[body])
    );
    let slept = sleeps(w, mark);
    if !slept.is_empty() {
        say!("{what}: SLEEP words during this walk: {slept:?}");
    }
    Ok((body, out))
}

/// Each of the wind-down's words (`souls:asleep` and the others) in records `from` on, on any node: its name, world time
/// in µs, node and fields. It is only printed (#5632).
fn sleeps(w: &Seeded, from: usize) -> Vec<String> {
    const WORDS: [&str; 4] = ["souls:awake", "souls:idle", "souls:zombie", "souls:asleep"];
    let mut out = Vec::new();
    for p in parts(w, from) {
        for e in &p.effects {
            for ev in e.events.iter().flatten() {
                if WORDS.contains(&ev.name.as_str()) {
                    let (at, node) = (e.envelope.at, show(e.envelope.node));
                    let name = ev.name.as_str();
                    out.push(format!("{name} at {at} on {node}: {:?}", ev.fields));
                }
            }
        }
    }
    out
}

/// Every body a Soul of `w` has.
fn all_bodies(w: &Seeded) -> Vec<Id> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let of = |s: &Id| {
        let links = t.links_at(*s);
        let mut on = links.iter().filter(|e| t.ty(e).as_str() == "souls:body-of");
        on.find_map(|e| Some(t.link(e.link)?.1[0]))
    };
    w.souls.iter().filter_map(of).collect()
}

/// Says, and decides nothing: where each of `bodies` stands by [`rest`], whether the ground built whole holds it there,
/// whether its circle meets `part`'s own boxes or its feet are in the cut round it, every body within 2 m of it, and the
/// world's words on it since record `from`.
fn state(w: &Seeded, part: Id, bodies: &[Id], from: usize, what: &str) {
    let all = all_bodies(w);
    let Some(at) = rest(w, &all) else {
        say!("{what}: STATE not read: not at rest");
        return;
    };
    let (copy, rules) = served_copy(w);
    let town = committed_town(&copy, rules, w.ground);
    let t = copy.tree();
    let node = t.node(t.handle(part).unwrap()).unwrap();
    let on_ground = node.parent() == Some(w.ground) && node.slot().is_none();
    let p = node.place().unwrap();
    let to = Frame {
        node: w.ground,
        slot: None,
    };
    for b in bodies {
        let here = at[all.iter().position(|a| a == b).expect("a Soul's body")];
        let args = (p.position, p.orientation);
        let boxes = on_ground.then(|| {
            let g = w.ground;
            let on = stands_in_at(t, g, part, to, args.0, args.1, HUMAN_RADIUS, here);
            let cut = cut_at(t, g, part, to, args.0, args.1, HUMAN_RADIUS, here);
            (on.unwrap(), cut.unwrap())
        });
        let near: Vec<String> = all
            .iter()
            .zip(&at)
            .filter(|(o, q)| *o != b && plan(**q, here) <= 2 * M)
            .map(|(o, q)| format!("{} {} µm off", show(*o), plan(*q, here)))
            .collect();
        say!(
            "{what}: STATE {} at {here:?}: held by the ground built whole {}; (its circle meets the part's boxes, its feet are in its cut) {boxes:?}; bodies within 2 m {near:?}; the world's moves since {:?}",
            show(*b),
            town.surfaces[&w.ground].holds([here.x, here.z]),
            events(w, from, &MOVED, &[*b])
                .iter()
                .map(|(n, _, f)| format!("{n} {f:?}"))
                .collect::<Vec<_>>()
        );
    }
    say!(
        "{what}: STATE every word since: {:?}; SLEEP words in the whole log: {:?}",
        words(w, from, bodies),
        sleeps(w, 0)
    );
}

/// What came of one carrier's walks.
#[derive(Debug)]
enum Out {
    /// It got to a point: its bearing, how, how many walks it took, and the first answer in full.
    Free(String),
    /// Every valid direction and every named next was tried and none was reached.
    Stuck(String),
    /// Neither: something could not be read, or a next could not be followed.
    Undecided(String),
}

/// The points a refusal's next names, in the order it names them, for a walk sent to `d`. A next that no walk can
/// follow gives none.
fn nexts(detail: &str, d: &Dest) -> Vec<(String, Vec3)> {
    let Some((_, next)) = detail.split_once("next: ") else {
        return Vec::new();
    };
    let mut out = Vec::new();
    if next.contains("walk there again") {
        out.push(("walk there again".to_owned(), d.at));
    }
    if next.contains("choose a point beside it") {
        for p in &d.beside {
            out.push(("choose a point beside it".to_owned(), *p));
        }
    }
    if let Some(p) = next.strip_prefix("act walk:") {
        let n: Vec<f64> = p.split(',').filter_map(|v| v.trim().parse().ok()).collect();
        if let [x, z] = n[..] {
            let um = |v: f64| (v * 1e6).round() as i64;
            out.push((format!("act walk:{p}"), v3(um(x), 0, um(z))));
        }
    }
    out
}

/// Carrier `body` walks out: to each of `dests` in order, following a refusal's named next, until it reaches one.
fn walk_out(
    w: &Seeded,
    h: &mut Hand,
    (part, body): (Id, Id),
    middle: Vec3,
    dests: &[Dest],
    what: &str,
) -> Out {
    let (mut tries, mut first) = (0, None);
    let (mut unsure, mut unfollowed) = (Vec::new(), Vec::new());
    let mut stood = None;
    for (k, d) in dests.iter().enumerate() {
        let mut step = |to: Vec3, how: &str, tries: &mut usize| -> Result<Walked, String> {
            *tries += 1;
            let mark = records(w).len();
            let what = format!("{what}: walk {tries}, {} ({how})", d.way);
            let (_, got) = go(w, h, Some(body), to, &what)?;
            if stood == Some(got.at) {
                say!("{what}: it stands where it last stood");
            } else {
                state(w, part, &[body], mark, &what);
            }
            stood = Some(got.at);
            if got.near() && !got.moved.is_empty() {
                unsure.push(format!("{what}: near it, but the world moved it"));
            }
            Ok(got)
        };
        let mut last = match step(d.at, "its point", &mut tries) {
            Ok(got) => got,
            Err(e) => return Out::Undecided(e),
        };
        let said = format!("{} {:?} {:?}", last.kind, last.reason, last.detail);
        let first = first.get_or_insert(said);
        let out = |how: &str, tries: usize| {
            let named = match k {
                0 => "its first direction",
                _ => "NOT NAMED BY ANY ANSWER: a direction found by trying",
            };
            Out::Free(format!(
                "{} {how}; {named}; {tries} walks; the first answer: {first}",
                d.way
            ))
        };
        if last.reached() {
            return out("its point", tries);
        }
        for round in 1..=ROUNDS {
            if last.kind == 1 {
                break;
            }
            let all = nexts(&last.detail, d);
            if all.is_empty() {
                say!(
                    "{what}: NO NEXT TO FOLLOW in {:?} {:?}",
                    last.reason,
                    last.detail
                );
                if last.detail.contains("next: ") {
                    unfollowed.push(format!("a next not followed: {}", last.detail));
                }
                break;
            }
            let mut refused = None;
            for (how, to) in all {
                let how = format!("round {round}, its named next: {how}");
                let got = match step(to, &how, &mut tries) {
                    Ok(got) => got,
                    Err(e) => return Out::Undecided(e),
                };
                if got.reached() && plan(got.at, middle) >= AWAY {
                    return out(&how, tries);
                }
                if got.kind != 1 {
                    refused = Some(got);
                }
            }
            match refused {
                Some(r) => last = r,
                None => break,
            }
        }
    }
    let said = format!(
        "{} directions, {tries} walks; the first answer: {}",
        dests.len(),
        first.as_deref().unwrap_or("none")
    );
    unsure.extend(unfollowed);
    match unsure.is_empty() && !dests.is_empty() {
        true => Out::Stuck(said),
        false => Out::Undecided(format!("{said}; not sure: {unsure:?}")),
    }
}

/// The directions a Soul in no crew reaches, in a fresh world with `kind`'s things and no crew in it (it is run before
/// any is made, when nobody else has a body). With no ring it starts each walk from the crew's centre. A direction it
/// does not reach is dropped, and so is a point beside one.
fn control(kind: Kind) -> &'static [Dest] {
    static DONE: [OnceLock<Vec<Dest>>; 5] = [const { OnceLock::new() }; 5];
    DONE[kind as usize].get_or_init(|| {
        let mut good = Vec::new();
        let tag = format!("s5618c{}", kind as usize);
        let _world = stand_crew_by(&tag, 4, None, &|_| {}, &mut |edit, y| {
            let what = format!("CONTROL {kind:?}");
            assert!(all_bodies(y.w).is_empty(), "nobody has a body yet");
            let mut h = Hand::new(&y.w.dir.parent().unwrap().join("s"), y.w, y.w.souls[2]);
            let mut body = None;
            let mut walk = |to: Vec3, what: &str| {
                let (b, got) = go(y.w, &mut h, body, to, what).expect("a reading");
                body = Some(b);
                got.reached()
            };
            // Everyone is born round one place, which the ring is round: its control walks out before the ring is there.
            let out = kind != Pen || walk(OUTSIDE, &format!("{what}: out, before the ring"));
            assert!(out, "DOES NOT COUNT: the ring's control is not outside it");
            things(kind, edit, y.w);
            let dests = choose(y.w, kind);
            for d in dests {
                let home = kind == Pen || walk(kind.centre(), &format!("{what}: to the centre"));
                assert!(home, "DOES NOT COUNT: the control is not at the centre");
                if !walk(d.at, &format!("{what}: {}", d.way)) {
                    say!("{what}: {} DROPPED: the control did not reach it", d.way);
                    continue;
                }
                let mut beside = d.beside.clone();
                beside.retain(|p| walk(*p, &format!("{what}: beside {}", d.way)));
                good.push(Dest { beside, ..d });
            }
            // The crew the harness makes next is not read. In the ring it needs a load it can walk to.
            (kind == Pen).then(|| {
                let c = kind.centre();
                let frame = edit(vec![upright(y.w, y.rules, None, c.x, c.z)])[&1];
                let (front, back) = frame_ends(c);
                (frame, front, back)
            })
        });
        say!("CONTROL {kind:?}: valid {good:?}");
        good
    })
}

/// Places `kind`'s things, as [`yard`] does.
fn things(kind: Kind, edit: &mut PlaceEdit<'_>, w: &Seeded) {
    let (x, z) = BLOCKERS;
    match kind {
        Walls => {
            edit(vec![wall(w, x + 500_000, z)]);
            edit(vec![wall(w, x - WALLS_APART - 500_000, z)]);
        }
        Wall => {
            edit(vec![wall(w, x + 500_000, z)]);
        }
        Pen => {
            edit(vec![pen(w)]);
        }
        Far | Free => {}
    }
}

/// The directions that are still the control's in `w` as it is now: the ground built whole still holds each, and its
/// points beside it.
fn valid(w: &Seeded, kind: Kind) -> Result<Vec<Dest>, String> {
    let now = choose(w, kind);
    let mut out = Vec::new();
    for d in control(kind) {
        let same = now.iter().find(|n| n.way == d.way && n.at == d.at);
        match same {
            Some(n) if d.beside.iter().all(|p| n.beside.contains(p)) => out.push(d.clone()),
            _ => say!("{kind:?}: {} DROPPED: not as in the control's world", d.way),
        }
    }
    match out.len() >= LEAST {
        true => Ok(out),
        false => Err(format!("only {} valid directions", out.len())),
    }
}

/// The engine's own search, which is crate-private at the commit tested: a copy, word for word (its test is
/// [`leave_the_search_is_the_engines`]). It only says whether the cap alone would stop a step.
pub(super) fn clear_out(
    middle: Vec3,
    bases: &[Vec3],
    inside: &dyn Fn(Vec3) -> Result<bool, String>,
    reaches: Option<&dyn Fn(Vec3) -> bool>,
    walked: &dyn Fn(Vec3) -> Result<bool, String>,
) -> Result<Option<Vec3>, String> {
    for base in bases {
        let (dx, dz) = (
            i128::from(base.x) - i128::from(middle.x),
            i128::from(base.z) - i128::from(middle.z),
        );
        let len = (dx * dx + dz * dz).isqrt();
        if len == 0 || !inside(*base)? {
            continue;
        }
        for k in 1..=STEP_OUT / STEP_OUT_BY {
            // Rounded toward the base: never beyond the cap.
            let out = |d: i128| (d * i128::from(k * STEP_OUT_BY) / len) as i64;
            let p = Vec3::new(base.x + out(dx), base.y, base.z + out(dz));
            if !inside(p)? && reaches.is_none_or(|r| r(p)) && walked(p)? {
                return Ok(Some(p));
            }
        }
    }
    Ok(None)
}

const STEP_OUT: i64 = 100_000;
const STEP_OUT_BY: i64 = 10_000;

/// The copy of `clear_out` above is the engine's, with its two constants.
#[test]
fn leave_the_search_is_the_engines() {
    let body = |text: &'static str| {
        let (_, rest) = text.split_once("clear_out(\n    middle: Vec3,").unwrap();
        let (_, rest) = rest.split_once("> {\n").unwrap();
        rest.split_once("\n}\n").unwrap().0
    };
    let engine = include_str!("../../src/assembly.rs");
    assert_eq!(body(include_str!("set_down_leave.rs")), body(engine));
    assert!(body(engine).contains("i128::from(k * STEP_OUT_BY)"));
    assert!(engine.contains("const STEP_OUT: i64 = 100_000;"));
    assert!(engine.contains("const STEP_OUT_BY: i64 = 10_000;"));
}

/// The client's own `carry set-down` and `carry leave` for crew `crew`: each one's verb, its target checked.
fn client_acts(crew: Id, ground: Id) -> [String; 2] {
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let [id, ground] = [crew, ground].map(|n| format!("{:032x}-{}", 1, n.counter()));
    let out = Command::new("node")
        .arg(base.join("tests/edit_served/set_down_leave.mjs"))
        .arg(base.join("../../client/src/carry/carry.mjs"))
        .args([&id, &ground])
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(
        out.status.success(),
        "SETUP: the client's carry acts: {err}"
    );
    let text = String::from_utf8(out.stdout).unwrap();
    let mut verbs = text.lines().map(|l| {
        let (verb, target) = l.split_once(' ').unwrap();
        assert_eq!(target, id, "the client's act is at the crew");
        verb.to_owned()
    });
    [verbs.next().unwrap(), verbs.next().unwrap()]
}

/// The put of the crew's part where it is held: refused `site.occupied` in the engine's own words, naming a carrier
/// whose place is the one worked out here ([`put_refused`]'s way) and is inside the cut the put would make, by the
/// engine's `cut_at` in the put's own geometry. Past the cap, the search finds no point with nothing in the way; with
/// walls it finds one, so the cap is not what stops it. Which carrier, or why the start does not count.
fn blocked_put(c: &mut StandCrew, kind: Kind, span: i64) -> Result<usize, String> {
    let both = [c.fb, c.bb];
    let feet = rest(&c.w, &both).ok_or("not at rest before the put")?;
    let node = where_is(&c.w, c.crew).2;
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let held = t.node(t.handle(c.fa).unwrap()).unwrap().place().unwrap();
    let [w, x, y, z] = held.orientation.parts();
    let conj = Quat::new(w, -x, -y, -z).expect("not a half turn");
    let off = conj.rotate(held.position).unwrap();
    let middle = v3(node.x - off.x, 0, node.z - off.z);
    let places = [span / 2, -(span / 2)].map(|d| {
        let o = conj.rotate(Vec3::new(d, 0, 0)).unwrap();
        v3(middle.x + o.x, 0, middle.z + o.z)
    });
    let (crew, g, fa) = (c.crew, c.g, c.fa);
    let params = BTreeMap::from([
        (1, g.to_value()),
        (3, Value::Array(vec![int(node.x), int(0), int(node.z)])),
    ]);
    let got = c.hands[0].act("part:put", crew, params);
    say!(
        "{kind:?}: a put where it is held, span {span} µm, the held part's turn {:?}, places {places:?}, feet {feet:?}: {} {:?} {:?}",
        held.orientation,
        got.kind,
        got.reason,
        got.detail
    );
    if got.kind != 2 || got.reason != "site.occupied" {
        return Err(format!(
            "the put was not refused site.occupied: {} {} {}",
            got.kind, got.reason, got.detail
        ));
    }
    let named = |b: Id| {
        let head = format!(
            "{} holds {} and would stand where it goes (at ",
            show(b),
            show(fa)
        );
        got.detail.starts_with(&head)
    };
    let n = both
        .iter()
        .position(|b| named(*b))
        .ok_or("the refusal names neither carrier in the rule's form")?;
    let mine = format!(
        "; its place {},{} m); next: carry to ",
        printed(places[n].x),
        printed(places[n].z)
    );
    if !got.detail.contains(&mine) || !got.detail.contains(", then part put ") {
        return Err(format!("the refusal's form or place is not {mine:?}"));
    }
    if kind == Wall && n != 0 {
        return Err("the refusal names the back, not the blocked front".into());
    }
    let to = Frame {
        node: g,
        slot: None,
    };
    let at = v3(node.x, 0, node.z);
    let inside = |p: Vec3| cut_at(t, g, fa, to, at, Quat::IDENTITY, HUMAN_RADIUS, p);
    for m in 0..2 {
        let alone = clear_out(middle, &[places[m], feet[m]], &inside, None, &|_| Ok(true))?;
        say!(
            "{kind:?}: carrier {m}{}: in the put's geometry its place is in the cut {:?}, its feet {:?}; with nothing in the way the search finds {alone:?}",
            if m == n {
                ", which the refusal names"
            } else {
                ""
            },
            inside(places[m]),
            inside(feet[m])
        );
        if m != n {
            continue;
        }
        if !inside(places[m])? {
            return Err("the named carrier's place is not inside the cut".into());
        }
        if (kind == Far) != alone.is_none() {
            return Err(format!(
                "with nothing in the way the search finds {alone:?}"
            ));
        }
    }
    Ok(n)
}

/// A crew holding its frame where it goes, the creator's things placed before it is made, and its span.
fn holding(tag: &str, kind: Kind, world: usize) -> Result<(StandCrew, i64), String> {
    let (mut c, _) = yard(tag, kind.side());
    let mut k = Checks::default();
    let sent = if kind == Far {
        PAST_CAP[world]
    } else {
        885_000
    };
    // As `blocked_once`: the frame's middle is its room and half its span west of the east wall's face.
    let room = if kind == Wall { ROOM_ONE } else { ROOM };
    let to = move |span: i64| match kind {
        Far => OPEN,
        _ => (BLOCKERS.0 - 341_000 - room - span / 2, BLOCKERS.1),
    };
    let span = stated(&mut c, &mut k, sent, kind == Wall, to).map_err(|e| format!("setup: {e}"))?;
    Ok((c, span))
}

/// A crew that takes a frame standing at its kind's centre, inside the ring or with none, and holds it there.
fn at_hand(tag: &str, kind: Kind) -> StandCrew {
    stand_crew_by(tag, 4, None, &|_| {}, &mut |edit, y| {
        let c = kind.centre();
        let frame = edit(vec![upright(y.w, y.rules, None, c.x, c.z)])[&1];
        things(kind, edit, y.w);
        let (front, back) = frame_ends(c);
        Some((frame, front, back))
    })
}

/// A start after its set-down (and both leaves, once [`left`]), and where its carriers then stand.
struct Left {
    c: StandCrew,
    dests: Vec<Dest>,
    middle: Vec3,
    at: Vec<Vec3>,
    /// How many records the log then had.
    after: usize,
}

/// A frame's middle on the plan: its origin is at its foot, so one that lies is half its height from it.
fn frame_middle(w: &Seeded, frame: Id) -> Vec3 {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(frame).unwrap(), t.handle(w.ground).unwrap()).unwrap();
    let up = x.rot.rotate(Vec3::new(0, 1_219_000, 0)).unwrap();
    say!("the frame's origin {:?}, its up {up:?}", x.pos);
    v3(x.pos.x + up.x, 0, x.pos.z + up.z)
}

/// The kinds of link that join `body` to `crew` in the world's tree.
fn linked(w: &Seeded, body: Id, crew: Id) -> Vec<String> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    t.links_at(body)
        .iter()
        .filter(|e| t.link(e.link).is_some_and(|l| l.1.contains(&crew)))
        .map(|e| t.ty(e).as_str().to_owned())
        .collect()
}

/// The crew's front sends the client's `carry set-down`; nobody leaves or walks. `Err` when the start does not count.
fn set_down(mut c: StandCrew, kind: Kind, what: &str) -> Result<Left, String> {
    let both = [c.fb, c.bb];
    let crew = c.crew;
    let [verb, _] = client_acts(crew, c.g);
    let from = records(&c.w).len();
    let got = c.hands[0].act(&verb, crew, BTreeMap::new());
    say!(
        "{what}: the front sends the client's carry set-down ({verb}): {} {:?} {:?}",
        got.kind,
        got.reason,
        got.detail
    );
    if got.kind != 1 || where_is(&c.w, c.fa).0 != Some(c.g) {
        return Err(format!("the part is not set down: {got:?}"));
    }
    let middle = frame_middle(&c.w, c.fa);
    if plan(middle, kind.centre()) > 100_000 {
        return Err(format!("the frame's middle is at {middle:?}"));
    }
    let what = format!("{what}: after the set-down");
    state(&c.w, c.fa, &both, from, &what);
    let at = rest(&c.w, &both).ok_or("not at rest after the set-down")?;
    let dests = valid(&c.w, kind)?;
    let after = records(&c.w).len();
    say!("{what}: the frame's middle {middle:?}, the carriers at {at:?}, {after} records");
    Ok(Left {
        c,
        dests,
        middle,
        at,
        after,
    })
}

/// The front, then the back, sends the client's `carry leave`; nobody walks. Both must be linked to the crew before the
/// first leave (so the check can fail) and neither after both. A refused leave is said in full; while its carrier is
/// still linked, a next or a try that names the leave is followed, at most [`ROUNDS`] times. Anything else ends the test.
fn leave_both(w: &Seeded, hands: &mut [Hand], part: Id, crew: Id, both: &[Id; 2], what: &str) {
    let [_, verb] = client_acts(crew, w.ground);
    let before = both.map(|b| linked(w, b, crew));
    say!("{what}: before any leave, each carrier's links with the crew: {before:?}");
    assert!(
        before.iter().all(|l| !l.is_empty()),
        "STOP: a carrier is not linked before any leave: {before:?}"
    );
    for n in 0..2 {
        for round in 0..=ROUNDS {
            let from = records(w).len();
            let got = hands[n].act(&verb, crew, BTreeMap::new());
            let on = both.map(|b| linked(w, b, crew));
            say!(
                "{what}: carrier {n} sends the client's carry leave ({verb}), round {round}: {} {:?} {:?}; each carrier's links with the crew then: {on:?}",
                got.kind,
                got.reason,
                got.detail
            );
            state(
                w,
                part,
                both,
                from,
                &format!("{what}: after carrier {n}'s leave"),
            );
            if on[n].is_empty() {
                break;
            }
            let next = ["next: ", "try: "]
                .iter()
                .find_map(|k| Some(got.detail.split_once(k)?.1));
            let named =
                next.is_some_and(|t| t.contains("activity:leave") || t.contains("carry leave"));
            assert!(
                got.kind != 1 && named && round < ROUNDS,
                "STOP: UNDECIDED, {what}: carrier {n} is still linked after its leave: {on:?}, {} {:?} {:?}",
                got.kind,
                got.reason,
                got.detail
            );
        }
    }
    let on = both.map(|b| linked(w, b, crew));
    assert!(
        on.iter().all(Vec::is_empty),
        "STOP: a carrier is still linked: {on:?}"
    );
}

/// Both carriers of `l` leave, live.
fn left(mut l: Left, what: &str) -> Result<Left, String> {
    let both = [l.c.fb, l.c.bb];
    let (part, crew) = (l.c.fa, l.c.crew);
    leave_both(&l.c.w, &mut l.c.hands, part, crew, &both, what);
    l.at = rest(&l.c.w, &both).ok_or("not at rest after the leaves")?;
    l.after = records(&l.c.w).len();
    say!("{what}: both have left, at {:?}, {} records", l.at, l.after);
    Ok(l)
}

/// A start of `kind` in its own fresh world, `world` of [`TRIES`], its part set down and nobody gone.
fn begin(tag: &str, kind: Kind, world: usize, what: &str) -> Result<Left, String> {
    let (mut c, span) = holding(tag, kind, world)?;
    valid(&c.w, kind)?;
    let n = blocked_put(&mut c, kind, span)?;
    say!("{what}: BLOCKED by the engine's refusal of carrier {n}, span {span} µm");
    set_down(c, kind, what)
}

/// Says a carrier's result, and stops the test when it is stuck or not decided.
fn judge(out: Out, what: &str) {
    say!("RESULT {what}: {out:?}");
    match out {
        Out::Free(_) => {}
        Out::Stuck(s) => panic!("STUCK, {what}: {s}"),
        Out::Undecided(s) => panic!("STOP: UNDECIDED, {what}: {s}"),
    }
}

/// Each carrier in its own fresh world, live, with no restart.
fn live_start(tag: &str, kind: Kind) {
    for n in 0..2 {
        let mut counted = false;
        for world in 0..TRIES {
            let what = format!("{kind:?} live, carrier {n}, world {world}");
            let start = begin(&format!("{tag}{n}{world}"), kind, world, &what);
            match start.and_then(|l| left(l, &what)) {
                Err(why) => say!("{what}: DOES NOT COUNT: {why}"),
                Ok(Left {
                    mut c,
                    dests,
                    middle,
                    ..
                }) => {
                    say!("{what}: COUNTS");
                    let ids = (c.fa, [c.fb, c.bb][n]);
                    let out = walk_out(&c.w, &mut c.hands[n], ids, middle, &dests, &what);
                    judge(out, &what);
                    counted = true;
                    break;
                }
            }
        }
        assert!(
            counted,
            "DOES NOT COUNT: {kind:?} live, carrier {n}: none of {TRIES} worlds"
        );
    }
}

/// Starts a copy of the stopped world `w` (its first `stopped` records) from its log alone or its newest checkpoint,
/// and says what it read and whom it moved. A `from` that is not the reading before the stop ends the test. Its
/// checkpoint must be from record `least` or later.
fn again(
    w: &Seeded,
    name: &str,
    log_only: bool,
    (stopped, least): (usize, usize),
    (both, at): (&[Id; 2], &[Vec3]),
    what: &str,
) -> (Seeded, Served) {
    assert!(
        !w.dir.join("log.cut").exists(),
        "DOES NOT COUNT: the log was cut"
    );
    let newest = newest_checkpoint(&w.dir);
    let (w2, s, line) = start_copy(w, name, log_only);
    say!(
        "{what}: {line}; it stopped at record {stopped}, its newest checkpoint was {newest:?}, checkpoints copied {}",
        !log_only
    );
    let from = line
        .strip_prefix("restart: checkpoint Some(")
        .and_then(|l| l.split(')').next()?.parse::<usize>().ok());
    let meant = match log_only {
        true => line.starts_with("restart: checkpoint None"),
        false => from.is_some_and(|n| n >= least),
    };
    assert!(
        meant,
        "DOES NOT COUNT: not the start meant (from {least} on): {line}"
    );
    for (_, body, f) in events(&w2, stopped, &["souls:restarted"], both) {
        let n = usize::from(body == both[1]);
        let (was, to) = (point(f.get(&4)), point(f.get(&5)));
        say!(
            "{what}: souls:restarted on carrier {n}: from {was:?} to {to:?}, {} µm, reason {:?}; the reading before the stop was {} µm from its `from`. This is the world's move, never a way out",
            plan(was, to),
            f.get(&2),
            plan(was, at[n])
        );
        assert_eq!(
            was, at[n],
            "STOP: a reading disagrees with the world's `from`"
        );
    }
    (w2, s)
}

/// Soul 4 walks to and fro until `w` has a checkpoint from record `least` or later.
fn grow(w: &Seeded, h: &mut Hand, least: usize) -> Result<(), String> {
    let t0 = Instant::now();
    let mut step = M;
    while newest_checkpoint(&w.dir).is_none_or(|n| n < least) {
        if t0.elapsed() > Duration::from_secs(120) {
            let newest = newest_checkpoint(&w.dir);
            return Err(format!("no checkpoint from record {least} on: {newest:?}"));
        }
        h.walk_to(w.ground, v3(46 * M + step, 0, -14 * M));
        let _ = socket_end(&mut h.s);
        step = -step;
    }
    Ok(())
}

/// One world, stopped once its crew has set its part down and both have left. From its log and from a checkpoint, each
/// carrier walks out in its own fresh copy. With `twice`, a copy of each is started again in the same way, stopped, and
/// started once more the same way for each carrier; the second checkpoint is one written after the first restart.
fn restarted(tag: &str, kind: Kind, twice: bool) {
    for world in 0..TRIES {
        let what = format!("{kind:?} restarts, world {world}");
        let start = begin(&format!("{tag}{world}"), kind, world, &what);
        let start = match start.and_then(|l| left(l, &what)) {
            Ok(start) => start,
            Err(why) => {
                say!("{what}: DOES NOT COUNT: {why}");
                continue;
            }
        };
        let Left {
            mut c,
            dests,
            middle,
            at,
            after,
        } = start;
        if let Err(why) = grow(&c.w, &mut c.hands[3], after) {
            say!("{what}: DOES NOT COUNT: {why}");
            continue;
        }
        let both = [c.fb, c.bb];
        let now = rest(&c.w, &both).expect("at rest before the stop");
        assert_eq!(now, at, "STOP: a carrier moved before the stop");
        let StandCrew {
            w, _s, hands, fa, ..
        } = c;
        let mut sequences: Vec<u64> = hands.iter().map(|h| h.sequence).collect();
        drop(hands);
        // Killed, as a restart's hardest case.
        drop(_s);
        let stopped = records(&w).len();
        say!("{what}: COUNTS; stopped at record {stopped}, both had left by record {after}");
        for (start, log_only) in [("log", true), ("ckpt", false)] {
            for n in 0..2 {
                let what = format!("{what}, from the {start}, carrier {n}");
                let marks = (stopped, after);
                let (w2, _s2) = again(
                    &w,
                    &format!("{start}{n}"),
                    log_only,
                    marks,
                    (&both, &at),
                    &what,
                );
                state(&w2, fa, &both, stopped, &format!("{what}: after it"));
                let mut hands = connected(&w2, &sequences);
                let ids = (fa, both[n]);
                let out = walk_out(&w2, &mut hands[n], ids, middle, &dests, &what);
                judge(out, &what);
            }
            if !twice {
                continue;
            }
            let first = format!("{what}, from the {start}, the first of two");
            EVERY.set(Some("2048"));
            let (w1, s1) = again(
                &w,
                &format!("{start}a"),
                log_only,
                (stopped, after),
                (&both, &at),
                &first,
            );
            EVERY.set(None);
            state(&w1, fa, &both, stopped, &format!("{first}: after it"));
            let there = rest(&w1, &both).expect("at rest after the first restart");
            let least = records(&w1).len();
            if !log_only {
                let mut hands = connected(&w1, &sequences);
                grow(&w1, &mut hands[3], least).expect("a second checkpoint");
                sequences[3] = hands[3].sequence;
            }
            let now = rest(&w1, &both).expect("at rest before the second stop");
            assert_eq!(now, there, "STOP: a carrier moved before the second stop");
            drop(s1);
            let stopped = records(&w1).len();
            for n in 0..2 {
                let what = format!("{what}, from the {start} twice, carrier {n}");
                let marks = (stopped, least);
                let (w2, _s2) = again(
                    &w1,
                    &format!("{start}b{n}"),
                    log_only,
                    marks,
                    (&both, &there),
                    &what,
                );
                state(&w2, fa, &both, stopped, &format!("{what}: after it"));
                let mut hands = connected(&w2, &sequences);
                let ids = (fa, both[n]);
                let out = walk_out(&w2, &mut hands[n], ids, middle, &dests, &what);
                judge(out, &what);
            }
        }
        return;
    }
    panic!("DOES NOT COUNT: {kind:?} restarts: none of {TRIES} worlds");
}

/// Two walls: one world, stopped after the set-down with both carriers still in the crew, and started from its log
/// alone in a fresh copy for each carrier. There both leave, and that carrier walks out.
fn restarted_before_the_leaves(tag: &str) {
    for world in 0..TRIES {
        let what = format!("Walls log restart before the leaves, world {world}");
        let Left {
            c,
            dests,
            middle,
            at,
            after,
        } = match begin(&format!("{tag}{world}"), Walls, world, &what) {
            Ok(start) => start,
            Err(why) => {
                say!("{what}: DOES NOT COUNT: {why}");
                continue;
            }
        };
        let both = [c.fb, c.bb];
        let StandCrew {
            w,
            _s,
            hands,
            fa,
            crew,
            ..
        } = c;
        let on = both.map(|b| linked(&w, b, crew));
        say!("{what}: before the stop, each carrier's links with the crew: {on:?}");
        let sequences: Vec<u64> = hands.iter().map(|h| h.sequence).collect();
        drop(hands);
        drop(_s);
        let stopped = records(&w).len();
        say!("{what}: COUNTS; stopped at record {stopped}, the part down by record {after}");
        for n in 0..2 {
            let what = format!("{what}, carrier {n}");
            let name = format!("early{n}");
            let (w2, _s2) = again(&w, &name, true, (stopped, after), (&both, &at), &what);
            state(&w2, fa, &both, stopped, &format!("{what}: after it"));
            let mut hands = connected(&w2, &sequences);
            leave_both(&w2, &mut hands, fa, crew, &both, &what);
            let ids = (fa, both[n]);
            let out = walk_out(&w2, &mut hands[n], ids, middle, &dests, &what);
            judge(out, &what);
        }
        return;
    }
    panic!("DOES NOT COUNT: Walls log restart before the leaves: none of {TRIES} worlds");
}

/// The test can fail: a carrier inside a closed ring, after its set-down and leave, comes out as stuck by the same code.
#[test]
fn leave_0_a_closed_ring_comes_out_as_stuck() {
    let c = at_hand("s5618pen", Pen);
    let start = set_down(c, Pen, "Pen live").and_then(|l| left(l, "Pen live"));
    let Left {
        mut c,
        dests,
        middle,
        ..
    } = start.expect("the ring's start");
    let ids = (c.fa, c.fb);
    let out = walk_out(&c.w, &mut c.hands[0], ids, middle, &dests, "Pen live");
    say!("RESULT Pen live, carrier 0: {out:?}");
    assert!(
        matches!(out, Out::Stuck(_)),
        "a closed ring did not come out as stuck: {out:?}"
    );
}

/// The same crew with no ring is free by the same code, each carrier in its own fresh world.
#[test]
fn leave_0_a_free_crew_does_not_come_out_as_stuck() {
    for n in 0..2 {
        let what = format!("Free live, carrier {n}");
        let c = at_hand(&format!("s5618free{n}"), Free);
        let start = set_down(c, Free, &what).and_then(|l| left(l, &what));
        let Left {
            mut c,
            dests,
            middle,
            ..
        } = start.expect("the free crew's start");
        let ids = (c.fa, [c.fb, c.bb][n]);
        let out = walk_out(&c.w, &mut c.hands[n], ids, middle, &dests, &what);
        judge(out, &what);
    }
}

/// A Soul in no crew reaches the destinations of `kind`, in a fresh world with no crew.
fn control_reaches(kind: Kind) {
    let good = control(kind);
    assert!(good.len() >= LEAST, "{kind:?}: {good:?}");
}

#[test]
fn leave_0_control_two_walls() {
    control_reaches(Walls);
}

#[test]
fn leave_0_control_one_wall() {
    control_reaches(Wall);
}

#[test]
fn leave_0_control_past_the_cap() {
    control_reaches(Far);
}

#[test]
fn leave_0_control_ring() {
    control_reaches(Pen);
}

#[test]
fn leave_0_control_free() {
    control_reaches(Free);
}

#[test]
fn leave_1_two_walls_live() {
    live_start("s5618dl", Walls);
}

#[test]
fn leave_1_two_walls_restarted() {
    restarted("s5618dr", Walls, true);
}

#[test]
fn leave_1_two_walls_restarted_before_the_leaves() {
    restarted_before_the_leaves("s5618de");
}

#[test]
fn leave_1_one_wall_live() {
    live_start("s5618wl", Wall);
}

#[test]
fn leave_1_one_wall_restarted() {
    restarted("s5618wr", Wall, false);
}

#[test]
fn leave_1_past_the_cap_live() {
    live_start("s5618fl", Far);
}

#[test]
fn leave_1_past_the_cap_restarted() {
    restarted("s5618fr", Far, false);
}
