//! #5646 steps 1 and 2: what the one-bay run's two kept logs say of a crew's follower and the Soul it overlaps. Read
//! only: it opens each seed's world `log` and nothing else, and changes nothing. The readers of the log are #5623's and
//! #5644's (`set_down_onto.rs` and `seated_loop.rs` at 6fbb2b8f7, unchanged but for the lines that declare this module).
//! Places are the log's own rows, after each record, to the µm: never `logged()` or `body_at`. A body with no new row
//! has not changed place. Speeds are arithmetic, from two rows and their ticks, unless a line says "the log's own".
use super::*;
use replica::effects::{Body, Cause, Change, Effect, Part, TransferRec};
use sim::activity::carry::grips::{GRIPS, Holds};
use sim::host::restart::{ORDER, ORDER_ENDED};
use std::collections::BTreeSet;

/// Two bodies whose middles are nearer than this overlap, µm.
const TOUCH: i64 = 300_000;
/// A tick at 20 a second, µm: checked against each log's own times.
const TICK_US: i64 = 50_000;

/// The places that changed in one record, with its number and its tick.
struct Step {
    part: usize,
    tick: Option<u64>,
    rows: BTreeMap<Id, (Id, Vec3)>,
}

fn tick_of(p: &Part) -> Option<u64> {
    match p.rest.get(&answers::TICK) {
        Some(Value::Uint(n)) => Some(*n),
        _ => None,
    }
}

/// Every record with a body row, in order: each body's frame and its place there.
fn steps(parts: &[Part]) -> Vec<Step> {
    let mut out = Vec::new();
    for (part, p) in parts.iter().enumerate() {
        let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) else {
            continue;
        };
        let rows: BTreeMap<Id, (Id, Vec3)> = (rows.iter())
            .map(|r| worldd::bodies::read_row(r).expect("NO RESULT: a body row can't be read"))
            .map(|(b, pose, _)| (b, (pose.frame.node, pose.position)))
            .collect();
        out.push(Step {
            part,
            tick: tick_of(p),
            rows,
        });
    }
    out
}

/// Both bodies' places at a step: how far apart they are, and how much nearer each one's own change since the step
/// before brought them (the other held where it was), µm. Negative is further.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pair {
    step: usize,
    at: [Vec3; 2],
    apart: i64,
    nearer: [i64; 2],
}

/// The pair at each step where either has a row, from the first at which both have one, on one frame.
fn pairs(steps: &[Step], [a, b]: [Id; 2]) -> Result<Vec<Pair>, String> {
    let mut at: [Option<(Id, Vec3)>; 2] = [None, None];
    let mut out: Vec<Pair> = Vec::new();
    for (n, s) in steps.iter().enumerate() {
        let new = [s.rows.get(&a), s.rows.get(&b)];
        if new == [None, None] {
            continue;
        }
        for k in 0..2 {
            at[k] = new[k].copied().or(at[k]);
        }
        let [Some((fa, pa)), Some((fb, pb))] = at else {
            continue;
        };
        if fa != fb {
            return Err(format!("part {}: they are on two frames", s.part));
        }
        let was = out.last().map_or([pa, pb], |w: &Pair| w.at);
        let before = plan(was[0], was[1]);
        out.push(Pair {
            step: n,
            at: [pa, pb],
            apart: plan(pa, pb),
            nearer: [before - plan(pa, was[1]), before - plan(was[0], pb)],
        });
    }
    Ok(out)
}

/// Where in `pairs` they come under [`TOUCH`] or out of it again (its index, and whether they are under it there).
fn crossings(pairs: &[Pair]) -> Vec<(usize, bool)> {
    let mut under = false;
    let mut out = Vec::new();
    for (n, p) in pairs.iter().enumerate() {
        if (p.apart < TOUCH) != under {
            under = !under;
            out.push((n, under));
        }
    }
    out
}

/// µm a second between two places `ticks` apart.
fn speed(from: Vec3, to: Vec3, ticks: u64) -> Option<i64> {
    let t = i64::try_from(ticks).ok().filter(|t| *t > 0)? * TICK_US;
    Some((i128::from(plan(from, to)) * 1_000_000 / i128::from(t)) as i64)
}

/// KNOWN ANSWERS for the pair reader: no log. Which one came nearer, the first record under 300 mm (300 mm itself isn't),
/// coming out of it and in again, both moving at once, a row with no change of place, two frames, and speeds.
#[test]
fn overlap_0_known() {
    let id = |n: u64| Id::new(replica::ids::Scope([7; 16]), n).expect("an id");
    let [a, b, ground, other] = [1, 2, 3, 4].map(id);
    let step = |part: usize, rows: &[(Id, Id, i64)]| Step {
        part,
        tick: Some(part as u64),
        rows: (rows.iter())
            .map(|(who, on, x)| (*who, (*on, v3(*x, 0, 0))))
            .collect(),
    };
    let said = [
        step(1, &[(a, ground, 0)]),
        step(2, &[(b, ground, 1_000_000)]),
        step(4, &[(a, ground, 700_000)]),
        step(5, &[(other, ground, 5)]),
        step(6, &[(a, ground, 700_001)]),
        step(7, &[(a, ground, 700_001)]),
        step(8, &[(b, ground, 1_100_000)]),
        step(9, &[(a, ground, 800_000), (b, ground, 1_050_000)]),
    ];
    let got = pairs(&said, [a, b]).expect("one frame");
    let short: Vec<_> = (got.iter()).map(|p| (p.step, p.apart, p.nearer)).collect();
    assert_eq!(
        short,
        [
            (1, 1_000_000, [0, 0]),
            (2, 300_000, [700_000, 0]),
            (4, 299_999, [1, 0]),
            (5, 299_999, [0, 0]),
            (6, 399_999, [0, -100_000]),
            (7, 250_000, [99_999, 50_000]),
        ]
    );
    assert_eq!(crossings(&got), [(2, true), (4, false), (5, true)]);
    assert!(crossings(&got[..2]).is_empty(), "300 mm is not an overlap");
    let two = [step(1, &[(a, ground, 0), (b, other, 0)])];
    assert!(pairs(&two, [a, b]).is_err(), "two frames");
    assert_eq!(speed(v3(0, 0, 0), v3(70_000, 0, 0), 1), Some(1_400_000));
    assert_eq!(speed(v3(0, 0, 0), v3(0, 0, 140_000), 2), Some(1_400_000));
    assert_eq!(speed(v3(0, 0, 0), v3(1, 0, 0), 0), None);
    assert_eq!(
        brief(&Value::Array(vec![a.to_value(), Value::Uint(5)])),
        "[07:1, 5]"
    );
}

/// A value in few words: an id as [`show`] has it, text as text.
fn brief(v: &Value) -> String {
    if let Ok(id) = replica::effects::read_id(v) {
        return show(id);
    }
    match v {
        Value::Uint(n) => n.to_string(),
        Value::Nint(n) => (-1 - i128::from(*n)).to_string(),
        Value::Text(t) => t.as_str().to_owned(),
        Value::Bytes(b) => match std::str::from_utf8(b) {
            Ok(s) if s.chars().all(|c| c.is_ascii_graphic() || c == ' ') => format!("{s:?}"),
            _ => format!("{} bytes", b.len()),
        },
        Value::Array(a) => format!("[{}]", a.iter().map(brief).collect::<Vec<_>>().join(", ")),
        Value::Map(m) => fields(m),
    }
}

fn fields(m: &BTreeMap<u64, Value>) -> String {
    let all: Vec<String> = m
        .iter()
        .map(|(k, v)| format!("{k}: {}", brief(v)))
        .collect();
    format!("{{{}}}", all.join(", "))
}

/// What caused an entry and who wrote it, as its envelope says.
fn by(e: &Effect) -> String {
    let who = match e.envelope.actor {
        Actor::Soul(s) => format!("Soul {}", show(s)),
        Actor::Creator(_) => "a creator".to_owned(),
        Actor::World => "the world".to_owned(),
    };
    match e.envelope.cause {
        Cause::Intent(i) => format!("by intent {} of {who}", show(i)),
        Cause::Effect(n) => format!("by entry {n}, written by {who}"),
        Cause::World => format!("by the world, written by {who}"),
    }
}

/// An event in few words: a follow order with its leader and its place's offset (its intent's parameters 4 and 5), a
/// crew's grips with the load, the phase and who holds, and any other with all its fields.
fn event_words(ev: &replica::effects::Event) -> String {
    let name = ev.name.as_str();
    if name == GRIPS {
        let h = Holds::read(&Value::Map(ev.fields.clone())).expect("NO RESULT: grips unread");
        let who: Vec<String> = h.holds.iter().map(|x| show(x.body)).collect();
        return format!(
            "{name}: crew {}, load {}, phase {}, held by {who:?}",
            ev.fields.get(&1).map_or("?".to_owned(), brief),
            show(h.load),
            h.phase
        );
    }
    if name == ORDER {
        let params = match ev.fields.get(&6) {
            Some(Value::Map(m)) => m.get(&4).map(brief),
            _ => None,
        };
        return format!(
            "{name}: {} intent {} on {}; its intent's parameters {params:?}",
            ev.fields.get(&2).map_or("?".to_owned(), brief),
            ev.fields.get(&1).map_or("?".to_owned(), brief),
            ev.fields.get(&3).map_or("?".to_owned(), brief)
        );
    }
    format!("{name} {}", fields(&ev.fields))
}

/// Each change that says who or what holds what: a node made or moved into another, a link made or ended.
struct Tie {
    part: usize,
    tick: Option<u64>,
    about: Vec<Id>,
    words: String,
}

fn ties(parts: &[Part]) -> Vec<Tie> {
    let mut links: BTreeMap<Id, (String, [Id; 2])> = BTreeMap::new();
    let mut out = Vec::new();
    let place = |f: &replica::pose::Frame| format!("into {} slot {:?}", show(f.node), f.slot);
    for (part, p) in parts.iter().enumerate() {
        for e in &p.effects {
            let mut add = |about: Vec<Id>, words: String| {
                out.push(Tie {
                    part,
                    tick: tick_of(p),
                    about,
                    words: format!("{words}, {}", by(e)),
                });
            };
            let all: &[replica::effects::ChangeRec] = match &e.body {
                Body::Changes(cs) => cs,
                Body::Transfer(TransferRec::Leave { node, pose, .. }) => {
                    let w = format!("{} goes {}", show(*node), place(&pose.frame));
                    add(vec![*node, pose.frame.node], w);
                    continue;
                }
                Body::Transfer(TransferRec::Return { .. }) => {
                    add(Vec::new(), "A TRANSFER CAME BACK".to_owned());
                    continue;
                }
                _ => continue,
            };
            for c in all {
                match &c.change {
                    Change::Create {
                        node, kind, pose, ..
                    } => {
                        let k = kind.as_str().split('@').next().unwrap_or("?");
                        let w = format!("{} ({k}) is made {}", show(*node), place(&pose.frame));
                        add(vec![*node, pose.frame.node], w);
                    }
                    Change::Remove { node } => {
                        add(vec![*node], format!("{} is removed", show(*node)));
                    }
                    Change::Reparent { node, pose, .. } => {
                        let w = format!("{} goes {}", show(*node), place(&pose.frame));
                        add(vec![*node, pose.frame.node], w);
                    }
                    Change::Link { link, ty, ends, .. } => {
                        links.insert(*link, (ty.as_str().to_owned(), *ends));
                        let w = format!(
                            "{} links {} and {}",
                            ty.as_str(),
                            show(ends[0]),
                            show(ends[1])
                        );
                        add(ends.to_vec(), w);
                    }
                    Change::Unlink { link } => {
                        let (ty, ends) = links
                            .remove(link)
                            .expect("NO RESULT: a link ends that the log never made");
                        let w =
                            format!("{ty} between {} and {} ends", show(ends[0]), show(ends[1]));
                        add(ends.to_vec(), w);
                    }
                    Change::Set { .. } | Change::Motion(_) => {}
                }
            }
        }
    }
    out
}

/// The one body with a row whose short name is `name`.
fn named(steps: &[Step], name: &str) -> Id {
    let all: BTreeSet<Id> = (steps.iter())
        .flat_map(|s| s.rows.keys().copied())
        .filter(|b| show(*b) == name)
        .collect();
    assert_eq!(all.len(), 1, "NO RESULT: the bodies called {name}: {all:?}");
    *all.first().expect("one")
}

/// Steps 1: for each seed, the two bodies 7285541348 names (the follower first). KNOWN ANSWERS first, from that post,
/// made by #5644's reader: both last places to the µm, and how far apart those are.
#[test]
#[ignore = "reads the one-bay run's kept logs: OVERLAP_KEPT names its folder"]
fn overlap_1_kept() {
    let root = std::env::var("OVERLAP_KEPT").expect("NO RESULT: OVERLAP_KEPT");
    let runs = [
        (
            "s1",
            "2f:8",
            "2f:6",
            [(5_038_788, 18_575_306), (5_040_500, 18_552_000)],
            234,
        ),
        (
            "s2",
            "2f:10",
            "2f:2",
            [(5_032_926, 18_716_318), (5_040_500, 18_552_000)],
            1645,
        ),
    ];
    let mut read = Vec::new();
    for (seed, a, b, last, tenths) in runs {
        let dir = Path::new(&root).join(seed).join("world/world");
        assert!(dir.join("log").is_file(), "NO RESULT: no log for {seed}");
        let parts = all_parts(&dir);
        let steps = steps(&parts);
        let both = [named(&steps, a), named(&steps, b)];
        let pairs = pairs(&steps, both).expect("NO RESULT: the pair");
        let end = *pairs.last().expect("NO RESULT: no pair");
        say!(
            "{seed}: KNOWN ANSWER: {} records that aren't inputs, {} with rows; the last places {:?} (want {last:?}), {} µm apart (want {tenths} tenths of a mm)",
            parts.len(),
            steps.len(),
            end.at,
            end.apart
        );
        assert_eq!(
            (end.at.map(|p| (p.x, p.z)), (end.apart + 50) / 100),
            (last, tenths),
            "NO RESULT: {seed}: the known answer"
        );
        read.push((seed, parts, steps, both, pairs));
    }
    for (seed, parts, steps, both, pairs) in &read {
        one(seed, parts, steps, *both, pairs);
    }
}

fn one(seed: &str, parts: &[Part], steps: &[Step], both: [Id; 2], pairs: &[Pair]) {
    // Times: every entry's world time against its record's tick.
    let times: Vec<(usize, u64, i64)> = (parts.iter().enumerate())
        .filter_map(|(n, p)| Some((n, tick_of(p)?, p.effects.last()?.envelope.at)))
        .collect();
    let (first, last) = (times[0], times[times.len() - 1]);
    let off: Vec<i64> = times.iter().map(|t| t.2 - t.1 as i64 * TICK_US).collect();
    say!(
        "{seed}: the first and last entries (record, tick, world time µs) {first:?}, {last:?}; the last record's tick {:?}; world time less {TICK_US} µs a tick is from {:?} to {:?}",
        parts.iter().rev().find_map(tick_of),
        off.iter().min(),
        off.iter().max()
    );
    let moves = moves_in(effects_of(parts, 0)).expect("NO RESULT: the moves by the world");
    say!(
        "{seed}: {} NAMED MOVES BY THE WORLD, of anyone, in the whole log: {moves:?}",
        moves.len()
    );
    // Who holds what: every tie of either body, of every crew they're linked to or hold with, and of its loads.
    let ties = ties(parts);
    let mut about: BTreeSet<Id> = both.into_iter().collect();
    let mut crews: BTreeMap<Id, BTreeSet<Id>> = BTreeMap::new();
    for (_, e) in effects_of(parts, 0) {
        for ev in (e.events.iter().flatten()).filter(|ev| ev.name.as_str() == GRIPS) {
            let h = Holds::read(&Value::Map(ev.fields.clone())).expect("NO RESULT: grips unread");
            let crew = replica::effects::read_id(&ev.fields[&1]).expect("NO RESULT: a crew");
            let who: Vec<Id> = h.holds.iter().map(|x| x.body).collect();
            if both.iter().any(|b| who.contains(b)) {
                about.extend([crew, h.load]);
                crews.entry(crew).or_default().extend(who);
            }
        }
    }
    let shown = |v: &[Id]| v.iter().map(|b| show(*b)).collect::<Vec<_>>().join(", ");
    say!(
        "{seed}: the follower {}, the other {}; every crew either ever held with, and all who did: {:?}",
        show(both[0]),
        show(both[1]),
        (crews.iter())
            .map(|(c, w)| (show(*c), shown(&w.iter().copied().collect::<Vec<_>>())))
            .collect::<Vec<_>>()
    );
    for t in
        (ties.iter()).filter(|t| t.about.is_empty() || t.about.iter().any(|x| about.contains(x)))
    {
        say!(
            "{seed}: TIE: record {}, tick {:?}: {}",
            t.part,
            t.tick,
            t.words
        );
    }
    // What each of those was ever put into: what kind of thing that is.
    let put_into: BTreeSet<Id> = (ties.iter())
        .filter(|t| t.about.len() == 2 && about.contains(&t.about[0]))
        .map(|t| t.about[1])
        .collect();
    for t in (ties.iter())
        .filter(|t| t.words.contains(" is made into ") && put_into.contains(&t.about[0]))
    {
        say!("{seed}: PUT INTO: record {}: {}", t.part, t.words);
    }
    // The log's last 6 s: every event and tie, of anyone, with its cause.
    let end = last.1.saturating_sub(120);
    for (n, e) in effects_of(parts, 0) {
        let Some(t) = tick_of(&parts[n]).filter(|t| *t >= end) else {
            continue;
        };
        for ev in e.events.iter().flatten() {
            say!(
                "{seed}: ENDING: record {n}, tick {t} (the last less {}): on {} {}: {}",
                last.1 - t,
                show(e.envelope.node),
                by(e),
                event_words(ev)
            );
        }
    }
    for t in ties.iter().filter(|t| t.tick.is_some_and(|n| n >= end)) {
        say!(
            "{seed}: ENDING TIE: record {}, tick {:?}: {}",
            t.part,
            t.tick,
            t.words
        );
    }
    for (n, e) in effects_of(parts, 0) {
        for ev in (e.events.iter().flatten()).filter(|ev| ev.name.as_str() == GRIPS) {
            let h = Holds::read(&Value::Map(ev.fields.clone())).expect("NO RESULT: grips unread");
            if h.holds.iter().any(|x| both.contains(&x.body)) {
                say!(
                    "{seed}: GRIPS: record {n}, tick {:?}: {}",
                    tick_of(&parts[n]),
                    event_words(ev)
                );
            }
        }
    }

    // When they come under 300 mm, and out of it.
    let all = crossings(pairs);
    say!(
        "{seed}: {} crossings of 300 mm, of {} steps with a row of either",
        all.len(),
        pairs.len()
    );
    for (n, under) in &all {
        let (p, s) = (pairs[*n], &steps[pairs[*n].step]);
        say!(
            "{seed}: CROSSING: {}: record {}, tick {:?}; the follower {:?}, the other {:?}; {} µm apart, {:?} before; came nearer by (the follower, the other) {:?} µm in this step",
            if *under { "UNDER" } else { "OUT" },
            s.part,
            s.tick,
            p.at[0],
            p.at[1],
            p.apart,
            n.checked_sub(1).map(|k| pairs[k].apart),
            p.nearer
        );
    }
    let Some(&(start, true)) = all.first() else {
        say!("{seed}: NEVER UNDER 300 mm: no more is read");
        return;
    };
    let least = pairs.iter().min_by_key(|p| p.apart).expect("one");
    say!(
        "{seed}: nearest at record {}, tick {:?}: {} µm",
        steps[least.step].part,
        steps[least.step].tick,
        least.apart
    );
    let begun = steps[pairs[start].step].tick.expect("NO RESULT: no tick");

    // The crew that the follower holds with at the first overlap, and everything said of anyone in it, or of the other.
    let crew = effects_of(parts, 0)
        .take_while(|(n, _)| *n <= steps[pairs[start].step].part)
        .flat_map(|(_, e)| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == GRIPS)
        .filter_map(|ev| {
            let h = Holds::read(&Value::Map(ev.fields.clone()))?;
            let who: Vec<Id> = h.holds.iter().map(|x| x.body).collect();
            who.contains(&both[0]).then_some((ev, who))
        })
        .last();
    let mut watch = both.to_vec();
    if let Some((ev, who)) = &crew {
        say!(
            "{seed}: the follower's last grips before the first overlap: {}",
            event_words(ev)
        );
        watch.extend(who.iter().filter(|b| !both.contains(b)));
    }
    say!("{seed}: rows below are of, in order: {}", shown(&watch));
    let from = begun.saturating_sub(1200);
    for (n, e) in effects_of(parts, 0) {
        let Some(t) = tick_of(&parts[n]).filter(|t| *t >= from) else {
            continue;
        };
        for ev in e.events.iter().flatten() {
            let name = ev.name.as_str();
            let ours = watch.contains(&e.envelope.node)
                || (ev.fields.values()).any(|v| watch.iter().any(|b| *v == b.to_value()));
            let order = name == ORDER || name == ORDER_ENDED;
            let walk = name == answers::MOVE_STARTED || name == answers::MOVE_ENDED;
            let carry = name.starts_with("souls:carry-") && name != GRIPS;
            let asked = ["souls:make-way", "souls:shoulder-turn"].contains(&name);
            if ours && (order || walk || carry || asked) {
                say!(
                    "{seed}: SAID: record {n}, tick {t} ({:+}): on {} {}: {}",
                    t as i64 - begun as i64,
                    show(e.envelope.node),
                    by(e),
                    event_words(ev)
                );
            }
        }
    }

    // Every row of the three from 3 s before the first time under to 1 s after it, and 1 s around each later crossing.
    let near = |t: u64| {
        (t + 60 >= begun && t <= begun + 20)
            || all.iter().skip(1).any(|(n, _)| {
                (steps[pairs[*n].step].tick).is_some_and(|c| t + 20 >= c && t <= c + 20)
            })
    };
    let mut at: BTreeMap<Id, (u64, Vec3)> = BTreeMap::new();
    for s in steps {
        let Some(t) = s.tick else { continue };
        let new: Vec<Id> = (watch.iter().copied())
            .filter(|b| s.rows.contains_key(b))
            .collect();
        let mut words = Vec::new();
        for b in &watch {
            let was = at.get(b).copied();
            match (s.rows.get(b), was) {
                (Some((_, p)), Some((w, q))) => words.push(format!(
                    "{} ({}, {}) {:?} µm/s",
                    show(*b),
                    p.x,
                    p.z,
                    // With no row between, it stood there until the tick before this one.
                    speed(q, *p, u64::from(t > w))
                )),
                (Some((_, p)), None) => words.push(format!("{} ({}, {})", show(*b), p.x, p.z)),
                (None, Some((w, q))) => words.push(format!(
                    "{} ({}, {}) no new row since tick {w}",
                    show(*b),
                    q.x,
                    q.z
                )),
                (None, None) => words.push(format!("{} has no row yet", show(*b))),
            }
            if let Some((_, p)) = s.rows.get(b) {
                at.insert(*b, (t, *p));
            }
        }
        if near(t) && !new.is_empty() {
            let d = match (at.get(&both[0]), at.get(&both[1])) {
                (Some(x), Some(y)) => plan(x.1, y.1),
                _ => -1,
            };
            say!(
                "{seed}: ROW: tick {t} ({:+}): {d} µm apart: {}",
                t as i64 - begun as i64,
                words.join("; ")
            );
        }
    }
    // The log's own speeds (each motion entry's) in the same windows.
    for (n, e) in effects_of(parts, 0) {
        let Some(t) = tick_of(&parts[n]).filter(|t| near(*t)) else {
            continue;
        };
        if let Body::Changes(cs) = &e.body {
            for c in cs {
                if let Change::Motion(h) = &c.change
                    && watch.contains(&h.node)
                {
                    say!(
                        "{seed}: THE LOG'S OWN SPEED: tick {t} ({:+}): {} at ({}, {}) goes ({}, {}) µm/s",
                        t as i64 - begun as i64,
                        show(h.node),
                        h.pose.position.x,
                        h.pose.position.z,
                        h.linear.x,
                        h.linear.z
                    );
                }
            }
        }
    }

    // Every row from 3 s before to the end, as each body's stretches of change (at most 2 ticks between its rows).
    for b in &watch {
        let mine: Vec<(u64, Vec3)> = (steps.iter())
            .filter_map(|s| Some((s.tick?, s.rows.get(b)?.1)))
            .collect();
        let mut k = mine.partition_point(|(t, _)| t + 60 < begun);
        while k < mine.len() {
            let mut end = k;
            while end + 1 < mine.len() && mine[end + 1].0 <= mine[end].0 + 2 {
                end += 1;
            }
            let was = k.checked_sub(1).map_or(mine[k].1, |j| mine[j].1);
            let (t0, t1, to) = (mine[k].0, mine[end].0, mine[end].1);
            let d: Vec<i64> = (pairs.iter())
                .filter(|p| steps[p.step].tick.is_some_and(|t| t0 <= t && t <= t1))
                .map(|p| p.apart)
                .collect();
            say!(
                "{seed}: STRETCH of {}: ticks {t0} to {t1} ({:+} to {:+}), {} rows: from ({}, {}) to ({}, {}), {} µm; the pair was {:?} to {:?} µm apart in it, {:?} at its end",
                show(*b),
                t0 as i64 - begun as i64,
                t1 as i64 - begun as i64,
                end - k + 1,
                was.x,
                was.z,
                to.x,
                to.z,
                plan(was, to),
                d.iter().min(),
                d.iter().max(),
                d.last()
            );
            k = end + 1;
        }
    }
    say!("{seed}: read to its end");
}
