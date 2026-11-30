//! #5442 stage A: what the two kept rack-building logs say. It reads only: each seed's world `log` and nothing else. No
//! world is started and nothing is written. Crews, holds, places, orders and the world's moves come from #5644's reader
//! (`seated_loop.rs` at 7475c8444), unchanged: only the two lines that declare this module are added to it.
//!
//! What is new here, each with its own known answers (`strangers_0_made_up`, then #5377's two kept logs against what was
//! published from them): the members an activity's node says (field 4, what the harness counts as a crew), the code of
//! each answer a part keeps ([`answers::ANSWERED`]), and which bodies are near each other. An answer's words are
//! printed only for `part.grip-out-of-reach`, and only each piece of them that is all the engine's own fixed words,
//! numbers and ids ([`fixed`]). A string is printed only if it looks like a code ([`code`]).
use super::*;
use replica::effects::{Body, Change, Part};

/// Two bodies' middles nearer than this are reported, µm.
const NEAR: i64 = 300_000;
/// The harness's Soul names, the only names ever printed.
const NAMES: [&str; 6] = ["Ada", "Bo", "Cy", "Di", "Ed", "Fy"];
/// Codes with no `:` or `.`, each fixed text in the engine.
const PLAIN: [&str; 2] = ["in-a-crew", "role-taken"];
const QUIET: [&str; 3] = [GRIPS, answers::MOVE_STARTED, answers::ACT_DEADLINE];

/// Whether `s` looks like a code or a plain kind: lowercase words joined by `:`, `.`, `-` or `_`, at least one of
/// them `:` or `.` (or just `done`), and at most 48 characters.
fn code(s: &str) -> bool {
    let word = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || ":.-_".contains(c);
    s == "done"
        || PLAIN.contains(&s)
        || (s.len() <= 48
            && s.starts_with(|c: char| c.is_ascii_lowercase())
            && s.contains([':', '.'])
            && s.chars().all(word))
}

fn coded(s: &str) -> String {
    if code(s) {
        s.to_owned()
    } else {
        format!("<{} characters held back>", s.len())
    }
}

/// The words that `worldd::assembly` makes a put's `part.grip-out-of-reach` of, beside its numbers and ids.
const WORDS: &str = "would stand mm from its grip below it at most and admitted with the crew's node way beside part to \
    is not ground can walk off place track's end m out of reach has no in crew";

/// Whether a piece of a refusal's words is only [`WORDS`], numbers of at most 12 characters, and short ids.
fn fixed(piece: &str) -> bool {
    let number = |s: &str| {
        let s = s.strip_prefix('-').unwrap_or(s);
        (1..=12).contains(&s.len())
            && s.starts_with(|c: char| c.is_ascii_digit())
            && s.chars().all(|c| c.is_ascii_digit() || c == '.')
            && s.matches('.').count() <= 1
    };
    let short = |s: &str| {
        s.split_once(':').is_some_and(|(a, b)| {
            a.len() == 2 && a.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()) && number(b)
        })
    };
    let known = |t: &str| {
        let t = t.trim_matches(|c: char| ",:()".contains(c));
        let axis = t.strip_prefix("x=").or_else(|| t.strip_prefix("z=")).unwrap_or(t);
        WORDS.split_whitespace().any(|w| w == t)
            || axis.split(',').all(number)
            || short(t)
    };
    !piece.is_empty() && piece.split_whitespace().all(known)
}

/// A refusal's words, each piece between `; ` printed only if it is [`fixed`].
fn pieces(words: &str) -> String {
    let all: Vec<String> = (words.split("; "))
        .map(|p| match fixed(p) {
            true => p.to_owned(),
            false => format!("<{} characters held back>", p.len()),
        })
        .collect();
    all.join("; ")
}

/// Every id anywhere in a value.
fn ids_in(v: &Value, out: &mut Vec<Id>) {
    if let Ok(id) = replica::effects::read_id(v) {
        out.push(id);
        return;
    }
    match v {
        Value::Array(a) => a.iter().for_each(|x| ids_in(x, out)),
        Value::Map(m) => m.values().for_each(|x| ids_in(x, out)),
        _ => {}
    }
}

/// A value in short: ids and numbers, and a string only if it looks like a code.
fn brief(v: &Value) -> String {
    if let Ok(id) = replica::effects::read_id(v) {
        return show(id);
    }
    match v {
        Value::Uint(n) => n.to_string(),
        Value::Nint(n) => format!("-{}", u128::from(*n) + 1),
        Value::Text(t) => coded(plain(t.as_str())),
        Value::Bytes(b) => std::str::from_utf8(b).map_or("<bytes>".to_owned(), coded),
        Value::Array(a) if a.len() <= 4 => {
            let all: Vec<String> = a.iter().map(brief).collect();
            format!("[{}]", all.join(", "))
        }
        Value::Array(a) => format!("<{} items>", a.len()),
        Value::Map(m) => format!("<{} fields>", m.len()),
    }
}

/// Who an activity's node says its members are (field 4), as the page's `crewMembers` reads it (`carry-fields.ts`): the
/// bodies, or none if any row isn't `[role, body, Soul, link, intent]` or a body is there twice.
fn members(v: &Value) -> Vec<Id> {
    let Value::Array(rows) = v else {
        return Vec::new();
    };
    let read = |r: &Value| match r {
        Value::Array(r) if r.len() == 5 && matches!(r[0], Value::Text(_)) => {
            let ids: Vec<Id> = (r[1..].iter())
                .filter_map(|v| replica::effects::read_id(v).ok())
                .collect();
            (ids.len() == 4).then(|| ids[0])
        }
        _ => None,
    };
    let Some(all) = rows.iter().map(read).collect::<Option<Vec<Id>>>() else {
        return Vec::new();
    };
    let mut one = all.clone();
    one.sort();
    one.dedup();
    if one.len() == all.len() {
        all
    } else {
        Vec::new()
    }
}

/// An answer a part keeps: its intent, if it got an id; what it is (1 a receipt, 2 a refusal, 3 accepted, 4 resolved, 5
/// not read); its code; whether it has words; what of them may be printed; and the ids in its actor's key.
#[derive(Debug, PartialEq, Eq)]
struct Answered {
    intent: Option<Id>,
    what: u64,
    code: Option<String>,
    words: bool,
    said: Option<String>,
    actor: Vec<Id>,
}

fn answered(p: &Part) -> Vec<Answered> {
    let Some(rows) = p.rest.get(&answers::ANSWERED) else {
        return Vec::new();
    };
    let Value::Array(rows) = rows else {
        panic!("NO RESULT: answers that aren't a list");
    };
    (rows.iter())
        .map(|row| {
            let Value::Map(row) = row else {
                panic!("NO RESULT: an answer that isn't a map");
            };
            let Some(Value::Bytes(frame)) = row.get(&4) else {
                panic!("NO RESULT: an answer with no frame");
            };
            let Ok(frame) = decode(frame) else {
                panic!("NO RESULT: an answer's frame that can't be read");
            };
            let Value::Map(frame) = frame.value else {
                panic!("NO RESULT: a frame that isn't a map");
            };
            let Some(Value::Map(a)) = frame.get(&2) else {
                panic!("NO RESULT: a frame with no answer");
            };
            let what = number(a.get(&3)).expect("NO RESULT: an answer of no sort");
            let code = match (what, a.get(&4)) {
                (2 | 4 | 5, Some(Value::Text(t))) => Some(coded(t.as_str())),
                _ => None,
            };
            Answered {
                intent: (row.get(&3)).and_then(|v| replica::effects::read_id(v).ok()),
                what,
                code,
                words: what == 2 && a.contains_key(&8),
                said: match (a.get(&4), a.get(&8)) {
                    (Some(Value::Text(t)), Some(Value::Bytes(b)))
                        if what == 2 && t.as_str() == "part.grip-out-of-reach" =>
                    {
                        std::str::from_utf8(b).ok().map(pieces)
                    }
                    _ => None,
                },
                actor: match row.get(&1) {
                    Some(Value::Bytes(k)) => decode(k).map_or(Vec::new(), |d| {
                        let mut ids = Vec::new();
                        ids_in(&d.value, &mut ids);
                        ids
                    }),
                    _ => Vec::new(),
                },
            }
        })
        .collect()
}

/// Each two bodies on one frame whose middles are less than `most` µm apart on the plan, and how far.
fn near(at: &BTreeMap<Id, (Id, Vec3)>, most: i64) -> BTreeMap<(Id, Id), i64> {
    let all: Vec<(&Id, &(Id, Vec3))> = at.iter().collect();
    let mut out = BTreeMap::new();
    for (k, (a, (fa, pa))) in all.iter().enumerate() {
        for (b, (fb, pb)) in &all[k + 1..] {
            let d = plan(*pa, *pb);
            if fa == fb && d < most {
                out.insert((**a, **b), d);
            }
        }
    }
    out
}

/// What a log's records say, beside what #5644's [`Follow`] does.
#[derive(Default)]
struct More {
    /// Each node's members by its field 4, if it says any.
    crews: BTreeMap<Id, Vec<Id>>,
    /// Each body's frame and place, by its last row.
    at: BTreeMap<Id, (Id, Vec3)>,
    /// Each order by its id: its body (or the world's zone, with no body) and its verb.
    asked: BTreeMap<Id, (Id, String)>,
    names: BTreeMap<Id, &'static str>,
}

impl More {
    /// Takes a record once [`Follow`] has.
    fn take(&mut self, r: &super::Read, track: &Track) {
        match r {
            super::Read::Inputs(_, inputs) => {
                for i in inputs {
                    if let sim::recorder::Input::Intent { id, soul, verb, .. } = i {
                        self.asked.insert(*id, (*soul, verb.as_str().to_owned()));
                    }
                }
            }
            super::Read::Part(_, p) => {
                if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
                    for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                        self.at.insert(b, (pose.frame.node, pose.position));
                    }
                }
                for e in &p.effects {
                    if let Body::Changes(cs) = &e.body {
                        cs.iter().for_each(|c| self.change(&c.change));
                    }
                }
                self.crews.retain(|n, _| track.nodes.contains_key(n));
            }
        }
    }

    fn change(&mut self, change: &Change) {
        let (node, set) = match change {
            Change::Create { node, fields, .. } => {
                (*node, fields.iter().map(|(f, v)| (*f, v)).collect::<Vec<_>>())
            }
            Change::Set {
                node, field, to, ..
            } => (*node, vec![(*field, to)]),
            _ => return,
        };
        for (field, v) in set {
            if field == replica::activity::F_MEMBERS {
                let now = members(v);
                if now.is_empty() {
                    self.crews.remove(&node);
                } else {
                    self.crews.insert(node, now);
                }
            }
            let text = match v {
                Value::Text(t) => t.as_str().as_bytes(),
                Value::Bytes(b) => b.as_slice(),
                _ => continue,
            };
            if let Some(n) = NAMES.iter().find(|n| n.as_bytes() == text) {
                self.names.insert(node, *n);
            }
        }
    }

    /// How many nodes say they have members, and how many members they have in all: the harness's crews.
    fn harness(&self) -> (usize, usize) {
        (
            self.crews.len(),
            self.crews.values().map(Vec::len).sum::<usize>(),
        )
    }

    fn who(&self, id: Id) -> String {
        match self.names.get(&id) {
            Some(n) => format!("{}={n}", show(id)),
            None => show(id),
        }
    }
}

/// A named move by the world: its tick, the body moved, and what that body held just before: (crew, load, since).
type Moved = (u64, Id, Vec<(Id, Id, u64)>);

/// What the checks are made on.
#[derive(Default)]
struct Found {
    /// How many walks ended each way.
    ends: BTreeMap<String, usize>,
    /// How many refusals of each code the parts' answers have, and how many of them all have words.
    refused: BTreeMap<String, usize>,
    words: usize,
    /// How many answers' keys named the body that their recorded order does, and how many didn't.
    keys: (usize, usize),
    moves: Vec<Moved>,
    /// Each `souls:member-gone`: its tick, and the body.
    gone: Vec<(u64, Id)>,
    /// At each held-up end: its tick, the leader, its crew's holders (the leader too), and every two bodies' distance
    /// under 1.5 m.
    ups: Vec<(u64, Id, Vec<Id>, BTreeMap<(Id, Id), i64>)>,
    /// The harness's crews and members each time they changed, and when.
    harness: Vec<(u64, (usize, usize))>,
    first: Option<u64>,
    last: u64,
    bodies: usize,
    unmade: usize,
    kinds: BTreeMap<String, usize>,
}

/// One crew in short, as #5644's reader has it.
fn crew_line(c: &CrewAt, f: &Follow, m: &More) -> String {
    let hold = c.hold.as_ref().map(|h| {
        let who = |ids: &[Id]| ids.iter().map(|b| m.who(*b)).collect::<Vec<_>>();
        format!(
            "grips on {} ({}) in {:?} ({}) slot {:?}, phase {}, name {:?}, of them members {:?}",
            show(h.load),
            coded(&f.kind(h.load)),
            h.at.0.map(show),
            h.at.0.map_or("?".to_owned(), |p| coded(&f.kind(p))),
            h.at.1,
            coded(&h.phase),
            who(&h.grips),
            who(&h.by())
        )
    });
    format!(
        "{} under {} ({}), state {:?}, member links {}, kept shares {}; {}",
        show(c.crew),
        c.parent.map_or("?".to_owned(), show),
        c.parent.map_or("?".to_owned(), |p| coded(&f.kind(p))),
        c.state,
        c.links,
        c.kept,
        hold.unwrap_or("no grips".to_owned())
    )
}

fn mm3(p: Vec3) -> (i64, i64, i64) {
    (p.x / 1000, p.y / 1000, p.z / 1000)
}

/// Follows a log to its end. With `tell`, says what happened as it goes: `t` is seconds after the first Soul's body is
/// in the log, by its ticks (20 a second), not the harness's own clock.
fn follow(seed: &str, all: &[super::Read], tell: bool) -> Found {
    let mut out = Found::default();
    let mut f = Follow::default();
    let mut m = More::default();
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    let mut crews: BTreeMap<Id, String> = BTreeMap::new();
    let mut close: BTreeMap<(Id, Id), (u64, i64)> = BTreeMap::new();
    // Each body's last answer, last refusal and last walk's end, with their ticks.
    let mut answer: BTreeMap<Id, (u64, String)> = BTreeMap::new();
    let mut refusal: BTreeMap<Id, (u64, String)> = BTreeMap::new();
    let mut ended: BTreeMap<Id, (u64, String)> = BTreeMap::new();
    let mut order: BTreeMap<Id, (u64, String)> = BTreeMap::new();
    let mut acts: BTreeMap<String, (usize, u64, u64)> = BTreeMap::new();
    let secs = |first: Option<u64>, tick: u64| match first {
        Some(z) => format!("{:.2}", (tick as f64 - z as f64) / 20.0),
        None => "before".to_owned(),
    };
    for r in all {
        // What each body moved by the world held just before this part.
        if let super::Read::Part(n, p) = r {
            let moves = moves_in(p.effects.iter().map(|e| (*n, e)))
                .unwrap_or_else(|_| panic!("NO RESULT: a move whose body can't be read"));
            let tick = number(p.rest.get(&answers::TICK)).unwrap_or(f.tick);
            for (_, body, _) in moves {
                let held = (f.since.0.iter())
                    .filter(|(k, _)| k.2 == body)
                    .map(|(k, t)| (k.0, k.1, *t))
                    .collect();
                out.moves.push((tick, body, held));
            }
        }
        f.take(r);
        m.take(r, &f.track);
        let p = match r {
            super::Read::Inputs(tick, inputs) => {
                for i in inputs {
                    let sim::recorder::Input::Intent { id, soul, verb, .. } = i else {
                        continue;
                    };
                    let verb = coded(verb.as_str());
                    order.insert(*soul, (*tick, verb.clone()));
                    let a = acts.entry(verb.clone()).or_insert((0, *tick, *tick));
                    (a.0, a.2) = (a.0 + 1, *tick);
                    if tell {
                        say!(
                            "{seed}: t={} ORDER {verb} by {} ({})",
                            secs(out.first, *tick),
                            m.who(*soul),
                            show(*id)
                        );
                    }
                }
                continue;
            }
            super::Read::Part(_, p) => p,
        };
        if out.first.is_none() && !f.track.bodies().is_empty() {
            out.first = Some(f.tick);
        }
        let t = secs(out.first, f.tick);
        for a in answered(p) {
            let mut by = a.intent.and_then(|i| m.asked.get(&i)).cloned();
            let bodies = f.track.bodies();
            let keyed = (bodies.iter()).find(|(_, soul)| a.actor.contains(soul)).map(|b| b.0);
            match &by {
                Some((body, _)) if bodies.iter().any(|b| b.0 == *body) => {
                    if keyed == Some(*body) {
                        out.keys.0 += 1;
                    } else {
                        out.keys.1 += 1;
                    }
                }
                Some(_) => {}
                None => by = keyed.map(|b| (b, "an order not in the log".to_owned())),
            }
            let says = a.code.clone().unwrap_or("no code".to_owned());
            if a.what == 2 {
                *out.refused.entry(says.clone()).or_default() += 1;
                out.words += usize::from(a.words);
            }
            let line = format!(
                "{} {says} to {}",
                match a.what {
                    1 => "receipt",
                    2 => "REFUSED",
                    3 => "accepted",
                    4 => "resolved",
                    _ => "not read",
                },
                by.as_ref().map_or("an order not in the log".to_owned(), |b| b.1.clone())
            );
            if let Some((body, _)) = &by {
                answer.insert(*body, (f.tick, line.clone()));
                if a.what == 2 {
                    refusal.insert(*body, (f.tick, line.clone()));
                }
            }
            if tell && a.what == 2 && a.said.is_some() {
                let at: Vec<String> = (m.at.iter())
                    .map(|(b, (_, p))| format!("{} {:?}", m.who(*b), mm3(*p)))
                    .collect();
                say!("{seed}: t={t} EVERYONE's place in mm at the refusal below: {at:?}");
            }
            if tell && a.what != 3 {
                say!(
                    "{seed}: t={t} ANSWER {line}, by {}, words {}: {}",
                    by.map_or("?".to_owned(), |b| m.who(b.0)),
                    a.words,
                    a.said.unwrap_or_default()
                );
            }
        }
        for e in &p.effects {
            if tell
                && let Body::Transfer(replica::effects::TransferRec::Leave { node, pose, .. }) = &e.body
                && f.kind(*node).starts_with("mars:rack")
            {
                say!(
                    "{seed}: t={t} FRAME {} into {} ({}) slot {:?} at mm {:?}, turn {:?}",
                    show(*node),
                    show(pose.frame.node),
                    coded(&f.kind(pose.frame.node)),
                    pose.frame.slot,
                    mm3(pose.position),
                    pose.orientation.parts()
                );
            }
            if tell && let Body::Changes(cs) = &e.body {
                for c in cs {
                    if let Change::Reparent { node, pose, .. } = &c.change
                        && f.kind(*node).starts_with("mars:")
                    {
                        say!(
                            "{seed}: t={t} PART {} ({}) into {} ({}) slot {:?} at mm {:?}, turn {:?}",
                            show(*node),
                            coded(&f.kind(*node)),
                            show(pose.frame.node),
                            coded(&f.kind(pose.frame.node)),
                            pose.frame.slot,
                            mm3(pose.position),
                            pose.orientation.parts()
                        );
                    }
                    if let Change::Create { node, kind, pose, .. } = &c.change
                        && ["mars:rack_upright_12ft", "mars:deck_row_2"].contains(&plain(kind.as_str()))
                    {
                        say!(
                            "{seed}: t={t} PLACED {} ({}) in {} at mm {:?}, turn {:?}",
                            show(*node),
                            coded(plain(kind.as_str())),
                            show(pose.frame.node),
                            mm3(pose.position),
                            pose.orientation.parts()
                        );
                    }
                }
            }
            for ev in e.events.iter().flatten() {
                let name = ev.name.as_str();
                *names.entry(coded(name)).or_default() += 1;
                let id = |k| ev.fields.get(&k).and_then(|v| replica::effects::read_id(v).ok());
                if name == answers::MOVE_ENDED {
                    let how = match ev.fields.get(&2) {
                        Some(Value::Bytes(b)) => coded(&String::from_utf8_lossy(b)),
                        Some(v) => brief(v),
                        None => "no word".to_owned(),
                    };
                    let body = id(1).expect("NO RESULT: an end with no body");
                    let off = |k| ev.fields.get(&k).map(brief);
                    let line = format!("{how}, field 7 {:?}, field 11 {:?}", off(7), off(11));
                    ended.insert(body, (f.tick, line));
                    if how == answers::CREW_HELD_UP {
                        let with = (f.since.0.keys().filter(|k| k.2 == body))
                            .flat_map(|k| f.since.0.keys().filter(move |o| o.0 == k.0))
                            .map(|k| k.2)
                            .collect();
                        out.ups.push((f.tick, body, with, near(&m.at, 1_500_000)));
                    }
                    *out.ends.entry(how).or_default() += 1;
                }
                if name == "souls:member-gone" {
                    let body = id(2).expect("NO RESULT: a member gone with no body");
                    out.gone.push((f.tick, body));
                }
                if tell && !QUIET.contains(&name) {
                    let fields: Vec<String> = (ev.fields.iter())
                        .map(|(k, v)| format!("{k}: {}", brief(v)))
                        .collect();
                    say!(
                        "{seed}: t={t} EVENT {} on {} {{{}}}",
                        coded(name),
                        m.who(e.envelope.node),
                        fields.join(", ")
                    );
                }
            }
        }
        if !p.effects.is_empty() {
            let now = f.track.crews();
            if tell {
                for e in &p.effects {
                    let Body::Changes(cs) = &e.body else { continue };
                    for c in cs {
                        if let Change::Create { node, pose, .. } | Change::Reparent { node, pose, .. } = &c.change
                            && now.iter().any(|c| c.crew == *node)
                        {
                            say!(
                                "{seed}: t={t} CREW PLACE {} in {} at mm {:?}, turn {:?}",
                                show(*node),
                                show(pose.frame.node),
                                mm3(pose.position),
                                pose.orientation.parts()
                            );
                        }
                    }
                }
                for c in &now {
                    let line = crew_line(c, &f, &m);
                    if crews.get(&c.crew) != Some(&line) {
                        say!("{seed}: t={t} CREW (carry crews only) {line}");
                        crews.insert(c.crew, line);
                    }
                }
                let gone: Vec<Id> = (crews.keys().copied())
                    .filter(|c| !now.iter().any(|n| n.crew == *c))
                    .collect();
                for c in gone {
                    crews.remove(&c);
                    say!("{seed}: t={t} CREW {} is gone", show(c));
                }
            }
            let h = m.harness();
            if out.harness.last().map(|l| l.1) != Some(h) {
                out.harness.push((f.tick, h));
                if tell {
                    say!(
                        "{seed}: t={t} HARNESS COUNT (any node with members in field 4): {} crews, {} members",
                        h.0,
                        h.1
                    );
                }
            }
        }
        let now = near(&m.at, NEAR);
        for (k, d) in &now {
            let c = close.entry(*k).or_insert_with(|| {
                if tell {
                    say!(
                        "{seed}: t={t} NEAR starts: {} and {}, {:.1} mm",
                        m.who(k.0),
                        m.who(k.1),
                        *d as f64 / 1000.0
                    );
                }
                (f.tick, *d)
            });
            c.1 = c.1.min(*d);
        }
        close.retain(|k, (from, least)| {
            let still = now.contains_key(k);
            if !still && tell {
                say!(
                    "{seed}: t={t} NEAR ends: {} and {}, it began at t={}, nearest {:.1} mm",
                    m.who(k.0),
                    m.who(k.1),
                    secs(out.first, *from),
                    *least as f64 / 1000.0
                );
            }
            still
        });
    }
    out.last = f.tick;
    out.bodies = f.track.bodies().len();
    out.unmade = f.track.unmade().len();
    for n in f.track.nodes.values() {
        *out.kinds.entry(coded(plain(&n.0))).or_default() += 1;
    }
    if !tell {
        return out;
    }
    say!(
        "{seed}: END: last tick {}, t={}",
        f.tick,
        secs(out.first, f.tick)
    );
    let at = |x: Option<&(u64, String)>| {
        x.map_or("none".to_owned(), |(t, s)| {
            format!("{s} at t={}", secs(out.first, *t))
        })
    };
    for (b, _) in f.track.bodies() {
        let place = m.at.get(&b);
        let close: Vec<String> = (near(&m.at, 1_500_000).iter())
            .filter(|(k, _)| k.0 == b || k.1 == b)
            .map(|(k, d)| {
                let other = if k.0 == b { k.1 } else { k.0 };
                format!("{} {:.1} mm", m.who(other), *d as f64 / 1000.0)
            })
            .collect();
        let holds: Vec<String> = (f.since.0.iter())
            .filter(|(k, _)| k.2 == b)
            .map(|(k, t)| {
                format!(
                    "{} ({}) with {} since t={}",
                    show(k.1),
                    coded(&f.kind(k.1)),
                    show(k.0),
                    secs(out.first, *t)
                )
            })
            .collect();
        let links: Vec<String> = (f.track.at(b, "souls:member").into_iter())
            .map(|c| format!("{} ({})", show(c), coded(&f.kind(c))))
            .collect();
        say!(
            "{seed}: END SOUL {}: at mm {:?} on {}, last row t={}; member of {links:?}; HOLDS by links and grips {holds:?}; within 1.5 m {close:?}",
            m.who(b),
            place.map(|p| mm3(p.1)),
            place.map_or("?".to_owned(), |p| coded(&f.kind(p.0))),
            f.rows.get(&b).map_or("none".to_owned(), |r| secs(out.first, r.0)),
        );
        say!(
            "{seed}: END SOUL {}: last order {}; last answer {}; last REFUSAL {}; last walk's end {}",
            m.who(b),
            at(order.get(&b)),
            at(answer.get(&b)),
            at(refusal.get(&b)),
            at(ended.get(&b))
        );
    }
    for c in f.track.crews() {
        say!(
            "{seed}: END CREW (carry crews only) {}",
            crew_line(&c, &f, &m)
        );
    }
    for (c, who) in &m.crews {
        say!(
            "{seed}: END HARNESS CREW (field 4) {} ({}): {:?}; in it {:?}",
            show(*c),
            coded(&f.kind(*c)),
            who.iter().map(|b| m.who(*b)).collect::<Vec<_>>(),
            (f.track.nodes.iter())
                .filter(|(_, n)| n.1 == *c)
                .map(|(id, n)| format!("{} {}", show(*id), coded(plain(&n.0))))
                .collect::<Vec<_>>()
        );
    }
    for (id, n) in &f.track.nodes {
        let kind = f.kind(*id);
        let part = ["rack", "deck", "ply", "stair", "joist", "two_by"];
        if n.2.is_some() && part.iter().any(|w| kind.contains(w)) {
            say!(
                "{seed}: END IN A SLOT: {} ({}) in {} ({}) slot {:?}",
                show(*id),
                coded(&kind),
                show(n.1),
                coded(&f.kind(n.1)),
                n.2
            );
        }
    }
    for (verb, (n, a, z)) in &acts {
        say!(
            "{seed}: ORDERS of {verb}: {n}, first t={}, last t={}",
            secs(out.first, *a),
            secs(out.first, *z)
        );
    }
    for (body, from) in &close {
        say!(
            "{seed}: END STILL NEAR: {} and {} since t={}, nearest {:.1} mm",
            m.who(body.0),
            m.who(body.1),
            secs(out.first, from.0),
            from.1 as f64 / 1000.0
        );
    }
    say!("{seed}: EVENTS by name {names:?}");
    say!("{seed}: WALKS' ENDS {:?}", out.ends);
    say!(
        "{seed}: REFUSALS by code {:?}, {} of them with words (never printed)",
        out.refused,
        out.words
    );
    for (tick, body, held) in &out.moves {
        say!(
            "{seed}: NAMED MOVE BY THE WORLD at t={} of {}; just before it, it held {:?}",
            secs(out.first, *tick),
            m.who(*body),
            held.iter()
                .map(|h| (show(h.0), show(h.1), secs(out.first, h.2)))
                .collect::<Vec<_>>()
        );
    }
    for (tick, body) in &out.gone {
        say!(
            "{seed}: MEMBER GONE at t={}: {}",
            secs(out.first, *tick),
            m.who(*body)
        );
    }
    out
}

/// KNOWN ANSWERS on made-up values, no world and no file. All must hold.
#[test]
fn strangers_0_made_up() {
    let id = |n| Id::new(Scope([7; 16]), n).expect("an id");
    for yes in ["done", "in-a-crew", "souls:crew-held-up", "walk.goal-moved", "mars:deck_row_2"] {
        assert!(code(yes), "{yes}");
    }
    let long = format!("a:{}", "b".repeat(47));
    for no in [
        "", "ABCD-EFGH", "https://a.b/pair?code=ABCD", "two words", "deadbeefdeadbeef", "a.B", &long,
    ] {
        assert!(!code(no), "{no}");
    }
    assert_eq!(coded("ABCD-EFGH"), "<9 characters held back>");
    assert_eq!(brief(&Value::Bytes(b"ABCD-EFGH".to_vec())), "<9 characters held back>");
    assert_eq!(brief(&id(4).to_value()), show(id(4)));
    assert_eq!(brief(&Value::Nint(4)), "-5");

    let row = |b: u64| {
        let ids = [b, b + 20, b + 40, b + 60].map(|n| id(n).to_value());
        let mut r = vec![Value::Text(Name::new("souls:carrier").unwrap())];
        r.extend(ids);
        Value::Array(r)
    };
    assert_eq!(members(&Value::Array(vec![row(1), row(2)])), [id(1), id(2)]);
    assert!(members(&Value::Array(vec![row(1), row(1)])).is_empty());
    assert!(members(&Value::Array(vec![row(1), Value::Uint(1)])).is_empty());
    assert!(members(&Value::Array(Vec::new())).is_empty());

    let v = |x, z| v3(x, 0, z);
    let at = BTreeMap::from([
        (id(1), (id(9), v(0, 0))),
        (id(2), (id(9), v(299_999, 0))),
        (id(3), (id(9), v(-180_000, -240_000))),
        (id(4), (id(8), v(0, 0))),
    ]);
    assert_eq!(near(&at, NEAR), BTreeMap::from([((id(1), id(2)), 299_999)]));
    assert_eq!(near(&at, NEAR + 1).len(), 2, "300 mm exactly isn't under it");

    let actor = replica::effects::Actor::Soul(id(50));
    let refused = replica::intents::Answer::Refused {
        actor,
        sequence: 3,
        reason: Name::new("souls:crew-held-up").unwrap(),
        now: Value::Uint(1),
        changed: Vec::new(),
        op: None,
        detail: Some("ABCD-EFGH".to_owned()),
    };
    let accepted = replica::intents::Answer::Accepted {
        actor,
        sequence: 4,
        intent: id(61),
    };
    // The engine's own refusal is printed whole. A name, a title, a code or a link in a piece holds that piece back.
    let far = worldd::assembly::Carrier {
        body: id(9),
        feet: Vec3::ZERO,
        reach: 2_060_000,
        grip: v3(1_000_000, 3_339_000, 0),
    };
    let r = worldd::assembly::out_of_reach(&[far], (Vec3::ZERO, Quat::IDENTITY)).expect_err("out of reach");
    let own = format!(
        "{} would stand 1000 mm from its grip, 3339 mm below it; at most 700 mm and 2060 mm",
        show(id(9))
    );
    assert_eq!((r.name, r.detail.as_str()), ("part.grip-out-of-reach", own.as_str()));
    assert_eq!(pieces(&own), own);
    let more = format!("{own}; {} x=3950 z=-12 mm", worldd::assembly::ADMITTED_AT);
    assert_eq!(pieces(&more), more);
    for piece in ["ABCD-EFGH", "Fy stands 4 mm from its grip", "at most 1234567890123 mm", "to deadbeefdeadbeef", "https://a.b", "at 10.0.0.1", ""] {
        assert!(!fixed(piece), "{piece}");
        assert_eq!(
            pieces(&format!("{own}; {piece}")),
            format!("{own}; <{} characters held back>", piece.len())
        );
    }
    let key = |a: &replica::intents::Answer| match a.to_value() {
        Value::Map(m) => Value::Bytes(encode(&m[&1]).expect("a key")),
        _ => panic!("an answer that isn't a map"),
    };
    let frame = |a: &replica::intents::Answer| {
        let v = Value::Map(BTreeMap::from([(1, Value::Uint(1)), (2, a.to_value())]));
        Value::Bytes(encode(&v).expect("a frame"))
    };
    let rows = Value::Array(vec![
        Value::Map(BTreeMap::from([(1, key(&refused)), (3, id(60).to_value()), (4, frame(&refused))])),
        Value::Map(BTreeMap::from([(4, frame(&accepted))])),
    ]);
    let part = Value::Map(BTreeMap::from([
        (1, Value::Bytes([vec![0x12, 0x20], vec![0; 32]].concat())),
        (2, Value::Array(Vec::new())),
        (answers::ANSWERED, rows),
    ]));
    let part = Part::read(&encode(&part).expect("a part")).expect("a part");
    let got = answered(&part);
    assert_eq!(
        got,
        [
            Answered {
                intent: Some(id(60)),
                what: 2,
                code: Some("souls:crew-held-up".to_owned()),
                words: true,
                said: None,
                actor: vec![id(50)],
            },
            Answered {
                intent: None,
                what: 3,
                code: None,
                words: false,
                said: None,
                actor: Vec::new(),
            },
        ]
    );
    assert!(!format!("{got:?}").contains("ABCD"), "never an answer's words");
}

/// KNOWN ANSWERS on #5377's two kept logs (only each seed's world `log` is opened), from what was published before this
/// file was written (#5644's 7286726160, and #5377's 7284154374 for the harness's counts). READER, for crews, holds,
/// moves and places: all of these must hold. COUNT, for the harness's crews, and CODES, for the answers' codes, are
/// decided apart: if one fails, what needs it is "not read", and this test still fails.
#[test]
#[ignore = "reads #5377's kept logs: STRANGERS_5377 names their folder"]
fn strangers_0_kept() {
    let root = std::env::var("STRANGERS_5377").expect("NO RESULT: STRANGERS_5377");
    let mut wrong: Vec<String> = Vec::new();
    let mut check = |set: &str, what: String, ok: bool| {
        say!("KNOWN ANSWER, {set}: {what}: {}", if ok { "holds" } else { "FAILS" });
        if !ok {
            wrong.push(format!("{set}: {what}"));
        }
    };
    for (seed, ups, blocked, crews) in [("s1", 23, 2, (3, 4)), ("s2", 2, 1, (3, 3))] {
        let all = read_log(&Path::new(&root).join(seed).join("world/world"));
        let x = follow(seed, &all, false);
        let end = |how: &str| x.ends.get(how).copied().unwrap_or(0);
        let got = (x.unmade, end(answers::CREW_HELD_UP), end("souls:carry-blocked"));
        check("READER", format!("{seed}: (unmade, held-up, blocked) ends {got:?}"), got == (1, ups, blocked));
        let is = |id: Id, want: &str| show(id) == want;
        match seed {
            "s1" => {
                check("READER", format!("{seed}: {} moves", x.moves.len()), x.moves.is_empty());
                // The last 22: the follower 2f:8, led by 2f:10, and the holder 2f:6, in mm as published.
                let want = [
                    67.2, 31.3, 44.1, 38.9, 26.9, 8.8, 43.6, 54.7, 33.1, 43.7, 23.5, 20.3, 24.9, 16.0, 27.0,
                    43.9, 8.6, 45.3, 58.2, 36.6, 49.7, 23.4,
                ];
                let is_it: Vec<bool> = (x.ups.iter().skip(1).zip(want))
                    .map(|((_, lead, with, near), want)| {
                        let d = (near.iter())
                            .find(|(k, _)| is(k.0, "2f:6") && is(k.1, "2f:8"))
                            .map(|(_, d)| *d as f64 / 1000.0);
                        is(*lead, "2f:10")
                            && with.len() == 2
                            && with.iter().all(|b| is(*b, "2f:8") || is(*b, "2f:10"))
                            && d.is_some_and(|d| (d - want).abs() < 0.11)
                    })
                    .collect();
                let ok = is_it.len() == 22 && is_it.iter().all(|b| *b);
                check("READER", format!("{seed}: who, and how near, at each hold-up {is_it:?}"), ok);
            }
            _ => {
                let ok = match &x.moves[..] {
                    [(tick, body, held)] => {
                        *tick == 35_921_069_166
                            && is(*body, "2f:0")
                            && held.len() == 1
                            && is(held[0].0, "e7:0")
                            && is(held[0].1, "cd:115")
                            && held[0].2 == 35_921_067_786
                    }
                    _ => false,
                };
                check("READER", format!("{seed}: its one move and what that body held"), ok);
                let d: Vec<Option<i64>> = (x.ups.iter())
                    .map(|u| {
                        (u.3.iter())
                            .find(|(k, _)| is(k.0, "2f:2") && is(k.1, "2f:10"))
                            .map(|(_, d)| (*d + 50) / 100)
                    })
                    .collect();
                check("READER", format!("{seed}: how near at its hold-ups {d:?}"), d == [Some(3790), Some(1645)]);
                let last = x.last == 35_921_092_631;
                let gone = x.gone.iter().any(|(t, b)| *t == 35_921_092_609 && is(*b, "2f:8"));
                check("READER", format!("{seed}: its last tick and its leader's end"), last && gone);
            }
        }
        // The harness's verdict comes a few seconds before the world ends, so its count must be one the log had in its
        // last 30 s. The most members it ever had is 6.
        let most = x.harness.iter().map(|h| h.1.1).max();
        let from = x.harness.iter().rposition(|h| h.0 + 600 <= x.last).unwrap_or(0);
        let late: Vec<(usize, usize)> = x.harness[from..].iter().map(|h| h.1).collect();
        check("COUNT", format!("{seed}: most members {most:?}; counts in its last 30 s {late:?}"), most == Some(6) && late.contains(&crews));
        check("CODES", format!("{seed}: answers whose key names the recorded order's body, and not: {:?}", x.keys), x.keys.0 > 0 && x.keys.1 == 0);
        let refused = |c: &str| x.refused.get(c).copied().unwrap_or(0);
        let got = (refused(answers::CREW_HELD_UP), refused("souls:carry-blocked"));
        check("CODES", format!("{seed}: refused (held-up, blocked) {got:?}; {} refusals with words", x.words), got == (ups, blocked));
        say!("{seed}: every refusal by code, for #5377's own table: {:?}", x.refused);
    }
    assert!(wrong.is_empty(), "NO RESULT for what needs these: {wrong:?}");
}

/// What #5442's two logs say, once its known answers have passed. It opens only each seed's world `log`. Before it says
/// anything of a seed, its log must have one parent its records never make, one two-bay plan, three 12 ft frames, six
/// Souls' bodies.
#[test]
#[ignore = "its known answers must have passed: STRANGERS_5442 names the run's folder"]
fn strangers_1_read() {
    let root = std::env::var("STRANGERS_5442").expect("NO RESULT: STRANGERS_5442");
    for seed in ["s1", "s2"] {
        let all = read_log(&Path::new(&root).join(seed).join("world/world"));
        let x = follow(seed, &all, false);
        let kind = |k: &str| x.kinds.get(k).copied().unwrap_or(0);
        let got = (
            x.unmade,
            kind("mars:deck_row_2"),
            kind("mars:rack_upright_12ft"),
            x.bodies,
            x.first.is_some(),
        );
        assert_eq!(got, (1, 1, 3, 6, true), "NO RESULT: {seed}: its start");
        assert!(x.keys.0 > 0 && x.keys.1 == 0, "NO RESULT: {seed}: its answers' keys {:?}", x.keys);
        say!("{seed}: STARTS HOLD; its answers' keys {:?}; kinds at the end {:?}", x.keys, x.kinds);
        follow(seed, &all, true);
    }
}
