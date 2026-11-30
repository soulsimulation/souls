//! #5642, NEVER MERGE: what a kept one-bay run's log says of its passes, hold-ups, places filled, set-downs and who was
//! near whom. It opens the log files it is named and no other, writes nothing, and starts nothing. The programs of
//! the one-bay runs are never built with it. It doesn't read who holds what, or the world's own moves: so it never
//! says that anyone got out. Its known answers ([`bay_0_known`]) come first. Places are the log's rows.
use super::*;
use replica::effects::{Body, Change, TransferRec, read_id};
use replica::world_model::plain;

/// A seated beam's box on the plan, µm, by its slot's number in the bay: arithmetic from the template (the bay at
/// (6, 20) m, not turned) and the kinds (slots 3 and 5 at x -572 mm, 4 and 6 at 572; a beam is 51 by 2743 mm).
fn beam_box(slot: Option<u64>) -> Option<[Xz; 4]> {
    let x = match slot? {
        3 | 5 => 5_428_000,
        4 | 6 => 6_572_000,
        _ => return None,
    };
    let (x0, x1, z0, z1) = (x - 25_500, x + 25_500, 18_628_500, 21_371_500);
    Some([[x0, z0], [x0, z1], [x1, z1], [x1, z0]])
}

/// The bay's four posts on the plan, µm (38 mm either way): an upright's two posts, at its slot's place.
fn posts() -> Vec<[Xz; 4]> {
    let mut out = Vec::new();
    for z in [18_552_000, 21_448_000] {
        for x in [5_428_000, 6_572_000] {
            let (x0, x1, z0, z1) = (x - 38_000, x + 38_000, z - 38_000, z + 38_000);
            out.push([[x0, z0], [x0, z1], [x1, z1], [x1, z0]]);
        }
    }
    out
}

struct Passed {
    tick: u64,
    crew: Id,
    part: Id,
    slot: Option<u64>,
    soul: Id,
    walk: Value,
    /// Its carriers' bodies (the crew's members as it began), and where each was last.
    was: BTreeMap<Id, Vec3>,
    from: BTreeMap<Id, Vec3>,
    /// The most any went in a tick's row, the rows, and how near any came: to the part's box (and the rows with a
    /// body in it), to a post, and to anyone else (who).
    most: i64,
    rows: usize,
    part_gap: Option<i64>,
    inside: usize,
    post_gap: i64,
    other: Option<(i64, Id, Id)>,
    end: Option<(u64, String)>,
}

struct HeldUp {
    tick: u64,
    leader: Id,
    /// The other members of its crews, each with the nearest body to it.
    with: Vec<(Id, Option<(i64, Id)>)>,
    /// How near each member is to a seated beam: the slot, and µm.
    beams: Vec<(Id, u64, i64)>,
}

#[derive(Default)]
struct Near {
    times: usize,
    ticks: u64,
    least: Option<i64>,
    since: Option<u64>,
    in_pass: bool,
}

struct Ended {
    tick: u64,
    body: Id,
    how: String,
    off: Option<u64>,
    at: Option<Vec3>,
}

#[derive(Default)]
struct Bay {
    first: Option<u64>,
    tick: u64,
    torn: bool,
    /// Each change of what is in a slot of the bay: the tick, the slot and the part, or none.
    fills: Vec<(u64, u64, Option<Id>)>,
    ups: Vec<HeldUp>,
    passes: Vec<Passed>,
    near: BTreeMap<(Id, Id), Near>,
    downs: Vec<(u64, String)>,
    ends: Vec<Ended>,
    rows: BTreeMap<Id, Vec<(u64, Vec3)>>,
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
        v => format!("{v:?}"),
    }
}

fn follow(log: &Path) -> Bay {
    let bytes = std::fs::read(log).unwrap_or_else(|e| panic!("NO RESULT: the log: {e}"));
    let found = sim::log::recover(&bytes).expect("NO RESULT: the log reads");
    let mut bay = Bay {
        torn: found.torn.is_some(),
        ..Bay::default()
    };
    let mut r = Read::default();
    let mut nodes: BTreeMap<Id, (String, Id, Option<u64>)> = BTreeMap::new();
    let mut links: BTreeMap<Id, (String, [Id; 2])> = BTreeMap::new();
    let mut flights: BTreeMap<Id, (Id, Id, Option<u64>)> = BTreeMap::new();
    let mut at: BTreeMap<Id, Vec3> = BTreeMap::new();
    let mut seated: BTreeMap<u64, Id> = BTreeMap::new();
    for (n, record) in found.records.iter().enumerate() {
        if sim::recorder::is_input(record) {
            continue;
        }
        let p = replica::effects::Part::read(record).expect("NO RESULT: a part");
        if let Some(Value::Uint(t)) = p.rest.get(&answers::TICK) {
            bay.tick = *t;
            bay.first.get_or_insert(*t);
        }
        let (rows, events, tick) = (r.rows.len(), r.events.len(), bay.tick);
        r.take(n, &p).unwrap_or_else(|e| panic!("NO RESULT: {e}"));
        let moved: Vec<(Id, Vec3)> = r.rows[rows..].iter().map(|w| (w.2, w.3)).collect();
        for (b, to) in &moved {
            at.insert(*b, *to);
            bay.rows.entry(*b).or_default().push((tick, *to));
        }
        for pass in bay.passes.iter_mut().filter(|p| p.end.is_none()) {
            for (b, to) in &moved {
                if let Some(was) = pass.was.get_mut(b) {
                    (pass.most, pass.rows) = (pass.most.max(plan_um(*was, *to)), pass.rows + 1);
                    *was = *to;
                    if let Some(q) = beam_box(pass.slot) {
                        let d = gap(&q, *to);
                        pass.part_gap = Some(pass.part_gap.map_or(d, |g| g.min(d)));
                        pass.inside += usize::from(d < R);
                    }
                    let posts = posts();
                    let least = posts.iter().map(|q| gap(q, *to)).min().expect("a post");
                    pass.post_gap = pass.post_gap.min(least);
                }
            }
            for b in pass.was.keys() {
                for (o, there) in at.iter().filter(|o| o.0 != b) {
                    let d = plan_um(at[b], *there);
                    if pass.other.is_none_or(|x| d < x.0) {
                        pass.other = Some((d, *b, *o));
                    }
                }
            }
        }
        for (b, to) in &moved {
            for (o, there) in at.iter().filter(|o| o.0 != b) {
                let d = plan_um(*to, *there);
                let key = (*b.min(o), *b.max(o));
                if d < 300_000 {
                    let open = bay.passes.iter().filter(|p| p.end.is_none());
                    let passing = open.flat_map(|p| p.was.keys()).any(|w| w == b || w == o);
                    let near = bay.near.entry(key).or_default();
                    if near.since.is_none() {
                        (near.times, near.since) = (near.times + 1, Some(tick));
                    }
                    near.least = Some(near.least.map_or(d, |l| l.min(d)));
                    near.in_pass |= passing;
                } else if let Some(near) = bay.near.get_mut(&key)
                    && let Some(since) = near.since.take()
                {
                    near.ticks += tick - since;
                }
            }
        }
        for e in &p.effects {
            let changes: &[replica::effects::ChangeRec] = match &e.body {
                Body::Changes(cs) => cs.as_slice(),
                Body::Transfer(TransferRec::Leave { transfer, node, pose, .. }) => {
                    flights.insert(*transfer, (*node, pose.frame.node, pose.frame.slot));
                    &[]
                }
                Body::Transfer(TransferRec::Arrive { transfer, carried }) => {
                    if let Some((node, parent, slot)) = flights.remove(transfer)
                        && let Some(x) = nodes.get_mut(&node)
                    {
                        (x.1, x.2) = (parent, slot);
                    }
                    carried.as_slice()
                }
                Body::Transfer(TransferRec::Return { transfer, .. }) => {
                    flights.remove(transfer);
                    &[]
                }
                _ => &[],
            };
            for c in changes {
                match &c.change {
                    Change::Create { node, kind, pose, .. } => {
                        let kind = plain(kind.as_str()).to_owned();
                        nodes.insert(*node, (kind, pose.frame.node, pose.frame.slot));
                    }
                    Change::Reparent { node, pose, .. } => {
                        if let Some(x) = nodes.get_mut(node) {
                            (x.1, x.2) = (pose.frame.node, pose.frame.slot);
                        }
                    }
                    Change::Remove { node } => {
                        let mut gone = vec![*node];
                        let mut k = 0;
                        while k < gone.len() {
                            let of = gone[k];
                            gone.extend(nodes.iter().filter(|x| x.1.1 == of).map(|x| *x.0));
                            k += 1;
                        }
                        nodes.retain(|id, _| !gone.contains(id));
                        links.retain(|_, l| !l.1.iter().any(|end| gone.contains(end)));
                    }
                    Change::Link { link, ty, ends, .. } => {
                        links.insert(*link, (ty.as_str().to_owned(), *ends));
                    }
                    Change::Unlink { link } => {
                        links.remove(link);
                    }
                    _ => {}
                }
            }
        }
        if !p.effects.is_empty() {
            let mut now: BTreeMap<u64, Id> = BTreeMap::new();
            for (id, (_, parent, slot)) in &nodes {
                let bay_kind = nodes.get(parent).is_some_and(|x| x.0 == "mars:rack_bay");
                if let (true, Some(s)) = (bay_kind, slot) {
                    now.insert(*s, *id);
                }
            }
            for s in 1..=6 {
                if now.get(&s) != seated.get(&s) {
                    bay.fills.push((tick, s, now.get(&s).copied()));
                }
            }
            seated = now;
        }
        // Who is joined to `node`, of what can be a body.
        let joined = |node: Id, ty: &str| -> Vec<Id> {
            (links.values().filter(|l| l.0 == ty && l.1.contains(&node)))
                .map(|l| if l.1[0] == node { l.1[1] } else { l.1[0] })
                .collect()
        };
        for (_, _, name, _, fields) in &r.events[events..] {
            let id = |f: u64| {
                let v = fields.get(&f).and_then(|v| read_id(v).ok());
                v.unwrap_or_else(|| panic!("NO RESULT: {name} with no id in field {f}"))
            };
            match name.as_str() {
                "souls:pass" => {
                    let was: BTreeMap<Id, Vec3> = (joined(id(1), "souls:member").into_iter())
                        .filter_map(|b| Some((b, *at.get(&b)?)))
                        .collect();
                    assert!(was.len() >= 2, "NO RESULT: a pass with {} carriers", was.len());
                    bay.passes.push(Passed {
                        tick,
                        crew: id(1),
                        part: id(2),
                        slot: nodes.get(&id(2)).and_then(|x| x.2),
                        soul: id(3),
                        walk: fields[&4].clone(),
                        from: was.clone(),
                        was,
                        most: 0,
                        rows: 0,
                        part_gap: None,
                        inside: 0,
                        post_gap: i64::MAX,
                        other: None,
                        end: None,
                    });
                }
                "souls:passed" => {
                    let open = bay.passes.iter_mut().find(|p| p.end.is_none() && p.walk == fields[&4]);
                    let pass = open.expect("NO RESULT: an end with no pass");
                    pass.end = Some((tick, text(fields.get(&5))));
                }
                answers::MOVE_ENDED => {
                    let (body, how) = (id(1), text(fields.get(&2)));
                    let off = match fields.get(&7) {
                        Some(Value::Uint(n)) => Some(*n),
                        _ => None,
                    };
                    if how == answers::CREW_HELD_UP {
                        let crews = joined(body, "souls:member").into_iter().filter(|c| {
                            nodes.get(c).is_some_and(|x| x.0.starts_with("mars:carry_activity"))
                        });
                        let mut all: Vec<Id> = crews.flat_map(|c| joined(c, "souls:member")).collect();
                        all.retain(|b| at.contains_key(b));
                        let nearest = |b: &Id| {
                            (at.iter().filter(|o| o.0 != b))
                                .map(|(o, p)| (plan_um(at[b], *p), *o))
                                .min()
                        };
                        let mut beams = Vec::new();
                        for b in &all {
                            for s in seated.keys() {
                                if let Some(q) = beam_box(Some(*s)) {
                                    beams.push((*b, *s, gap(&q, at[b])));
                                }
                            }
                        }
                        bay.ups.push(HeldUp {
                            tick,
                            leader: body,
                            with: (all.iter().filter(|b| **b != body))
                                .map(|b| (*b, nearest(b)))
                                .collect(),
                            beams,
                        });
                    }
                    bay.ends.push(Ended { tick, body, how, off, at: at.get(&body).copied() });
                }
                "souls:carry-set-down" | "souls:carry-blocked" => {
                    let passed: Vec<String> = (bay.passes.iter())
                        .filter(|p| {
                            let crew = p.crew.to_value();
                            fields.values().any(|v| *v == crew)
                        })
                        .map(|p| format!("{} let through at tick {}", show(p.crew), p.tick))
                        .collect();
                    let said = format!("{name} {fields:?}; crews it names that were {passed:?}");
                    bay.downs.push((tick, said));
                }
                _ => {}
            }
        }
    }
    for name in ["souls:pass", "souls:passed"] {
        let mut raw = vec![0x60 + u8::try_from(name.len()).unwrap()];
        raw.extend_from_slice(name.as_bytes());
        let n = bytes.windows(raw.len()).filter(|w| **w == raw[..]).count();
        assert_eq!(r.named(name, 0).len(), n, "NO RESULT: {name} in the raw log");
    }
    let last = bay.tick;
    for near in bay.near.values_mut() {
        if let Some(since) = near.since.take() {
            near.ticks += last - since;
        }
    }
    bay
}

impl Bay {
    fn s(&self, tick: u64) -> String {
        let n = tick - self.first.expect("NO RESULT: a tick");
        format!("{}.{:02} s", n / 20, n % 20 * 5)
    }

    /// `body`'s first own walk after `tick` that ended `done`, 0 mm off its point, at least 900 mm from `from`, with no
    /// row for the 10 ticks after. The world's own moves aren't read, so this isn't "out".
    fn walked_on(&self, body: Id, from: Vec3, tick: u64) -> Option<(u64, i64)> {
        self.ends.iter().find_map(|e| {
            let far = plan_um(e.at?, from);
            let later = (self.rows.get(&body)?.iter()).find(|w| w.0 > e.tick);
            let rest = later.is_none_or(|w| w.0 > e.tick + 10) && e.tick + 10 <= self.tick;
            let its = e.body == body && e.tick > tick && e.how == "done" && e.off == Some(0);
            (its && rest && far >= 900_000).then_some((e.tick, far))
        })
    }

    fn say(&self, name: &str) {
        println!("{name}: {} long, torn end: {}", self.s(self.tick), self.torn);
        for (t, s, part) in &self.fills {
            println!("{name}: SLOT {s} at {}: {:?}", self.s(*t), part.map(show));
        }
        println!("{name}: HELD UP {} times", self.ups.len());
        for u in &self.ups {
            let with: Vec<_> = (u.with.iter())
                .map(|(b, near)| (show(*b), near.map(|(d, o)| (d, show(o)))))
                .collect();
            let beams: Vec<_> = u.beams.iter().map(|(b, s, d)| (show(*b), *s, *d)).collect();
            println!(
                "{name}: UP at {}: leader {}; others, each with the nearest to it (µm) {with:?}; each member to each seated beam (slot, µm) {beams:?}",
                self.s(u.tick),
                show(u.leader)
            );
        }
        let leaders: std::collections::BTreeSet<Id> = self.ups.iter().map(|u| u.leader).collect();
        for b in leaders {
            let its: Vec<&Ended> = self.ends.iter().filter(|e| e.body == b).collect();
            let up = |e: &&&Ended| e.how == answers::CREW_HELD_UP;
            let last = its.iter().rev().take_while(up).count();
            println!(
                "{name}: HELD UP {}: {} of its {} ends; the last {last} in a row; its last end {:?}",
                show(b),
                its.iter().filter(up).count(),
                its.len(),
                its.last().map(|e| (self.s(e.tick), &e.how))
            );
        }
        println!("{name}: PASSES {}", self.passes.len());
        for p in &self.passes {
            let end = p.end.as_ref().map(|(t, why)| (self.s(*t), t - p.tick, why));
            println!(
                "{name}: PASS at {}: crew {}, part {}, slot {:?}, sent by {}, walk {:?}; ended (when, ticks, why) {end:?}; {} rows, the most in one {} µm; nearest the part's box {:?} µm, {} rows within {R} µm of it; nearest a post {} µm; nearest anyone {:?}; from {:?} to {:?}",
                self.s(p.tick),
                show(p.crew),
                show(p.part),
                p.slot,
                show(p.soul),
                p.walk,
                p.rows,
                p.most,
                p.part_gap,
                p.inside,
                p.post_gap,
                p.other.map(|(d, a, b)| (d, show(a), show(b))),
                p.from.iter().map(|(b, at)| (show(*b), *at)).collect::<Vec<_>>(),
                p.was.iter().map(|(b, at)| (show(*b), *at)).collect::<Vec<_>>(),
            );
            if let Some((t, _)) = &p.end {
                for (b, at) in &p.was {
                    let on = self.walked_on(*b, *at, *t).map(|(t, d)| (self.s(t), d));
                    println!("{name}: AFTER IT {}: its own walk at least 900 mm on, at rest (not \"out\"): {on:?}", show(*b));
                }
            }
        }
        for (t, said) in &self.downs {
            println!("{name}: DOWN at {}: {said}", self.s(*t));
        }
        for ((a, b), n) in &self.near {
            println!(
                "{name}: UNDER 300 mm {} and {}: {} times, {:?} µm at least, {} ticks in all, in a pass {}",
                show(*a),
                show(*b),
                n.times,
                n.least,
                n.ticks,
                n.in_pass
            );
        }
    }
}

/// KNOWN ANSWERS, set before any log was read with this: #5377's two kept logs against what #5644 (comment 7286726160)
/// and #5377 (comment 7284154374) posted, then two of this issue's own kept step 1 worlds.
/// 1. Seed 1 has 23 ends `souls:crew-held-up`, seed 2 has 2, and neither has a pass.
/// 2. Seed 1's last 22 have leader `2f:10` and one other member, `2f:8`, whose nearest body is `2f:6`, as near as
///    posted to 0.1 mm. Seed 2's have `2f:8` and `2f:10`, whose nearest is `2f:2` at 379.0 and then 164.5 mm.
/// 3. Slots 1, 2 and 3 are filled once each, in that order, and no other: slot 1 by `cd:115`, slot 2 by `cd:114`, and
///    the times between them are within 4 s of 386 and 284 s in seed 1, and 216 and 298 s in seed 2.
/// 4. Seed 1's `2f:6` and `2f:8` come under 300 mm of each other, 8.6 mm at least or nearer.
/// 5. Each step 1 world has 1 hold-up with two members, and 1 pass of two carriers, ended `done` with 333 rows' ticks, its
///    most in a row 1 to 15000 µm, and its off twin has none, and 2 hold-ups.
#[test]
#[ignore = "BAY_KEPT names #5377's kept folder, BAY_OWN this lane's job 22 temp folder"]
fn bay_0_known() {
    let kept = std::env::var("BAY_KEPT").expect("NO RESULT: BAY_KEPT");
    let own = std::env::var("BAY_OWN").expect("NO RESULT: BAY_OWN");
    let first = [
        672, 313, 441, 389, 269, 88, 436, 547, 331, 437, 235, 203, 249, 160, 270, 439, 86, 453,
        582, 366, 497, 234,
    ];
    let seeds = [
        ("s1", 1, ["2f:10", "2f:8", "2f:6"], first.to_vec(), [386, 284]),
        ("s2", 0, ["2f:8", "2f:10", "2f:2"], vec![3790, 1645], [216, 298]),
    ];
    for (seed, skip, [leader, with, by], near, apart) in seeds {
        let bay = follow(&Path::new(&kept).join(seed).join("world/world/log"));
        assert_eq!(bay.passes.len(), 0, "{seed}: passes");
        assert_eq!(bay.ups.len(), skip + near.len(), "{seed}: hold-ups");
        for (u, want) in bay.ups[skip..].iter().zip(&near) {
            assert_eq!(show(u.leader), leader, "{seed}: a leader");
            let [(other, Some((d, who)))] = u.with[..] else {
                panic!("{seed}: {} other members", u.with.len());
            };
            assert_eq!([show(other), show(who)], [with, by], "{seed}: who");
            assert!((d - want * 100).abs() <= 100, "{seed}: {d} µm, not {want}00");
        }
        let slots: Vec<(u64, bool)> = bay.fills.iter().map(|f| (f.1, f.2.is_some())).collect();
        assert_eq!(slots, [(1, true), (2, true), (3, true)], "{seed}: slots");
        let parts = [0, 1].map(|k| bay.fills[k].2.map(show).unwrap());
        assert_eq!(parts, ["cd:115", "cd:114"], "{seed}: frames");
        for k in 0..2 {
            let s = (bay.fills[k + 1].0 - bay.fills[k].0) / 20;
            assert!(s.abs_diff(apart[k]) <= 4, "{seed}: {s} s, not {}", apart[k]);
        }
        if seed == "s1" {
            let pair = |k: &&(Id, Id)| [show(k.0), show(k.1)] == ["2f:6", "2f:8"];
            let k = bay.near.keys().find(pair).expect("the pair");
            assert!(bay.near[k].least.unwrap() <= 8_700, "{:?}", bay.near[k].least);
        }
        println!("KNOWN {seed}: all hold");
    }
    for (on, off) in [("561ba", "561bb"), ("561ra", "561rb")] {
        let [a, b] = [on, off].map(|d| follow(&Path::new(&own).join(d).join("w/log")));
        assert_eq!((a.ups.len(), a.passes.len()), (1, 1), "{on}");
        assert_eq!((b.ups.len(), b.passes.len()), (2, 0), "{off}");
        let (p, end) = (&a.passes[0], a.passes[0].end.as_ref().expect("its end"));
        assert_eq!((p.was.len(), end.1.as_str()), (2, "done"), "{on}");
        assert_eq!(end.0 - p.tick, 333, "{on}: ticks");
        assert!((1..=STEP).contains(&p.most), "{on}: {} µm", p.most);
        assert!(a.ups[0].with.len() == 1 && b.ups[0].with.len() == 1, "two members");
        println!("KNOWN {on}, {off}: all hold");
    }
}

/// What each one-bay run's log says, after the known answers: `BAY_RUNS` names the four runs' folder. It opens each
/// run's log and nothing else.
#[test]
#[ignore = "BAY_RUNS names the four one-bay runs' folder"]
fn bay_1_read() {
    let runs = std::env::var("BAY_RUNS").expect("NO RESULT: BAY_RUNS");
    for name in ["f1", "f2", "n1", "n2"] {
        follow(&Path::new(&runs).join(name).join("world/world/log")).say(name);
    }
}

#[path = "forgiving_words.rs"]
mod forgiving_words;
#[path = "forgiving_way.rs"]
mod forgiving_way;
