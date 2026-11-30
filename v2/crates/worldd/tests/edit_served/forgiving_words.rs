//! #5642, NEVER MERGE: why each `souls:crew-held-up` walk in a kept log was refused, and what its crew was sent next. It
//! opens only the log files it is named, writes nothing and starts nothing. A refusal's words are never printed: they
//! are read only if they are, whole, one of the two forms the engine makes ([`parse`]), and then only their ids (of
//! things the log itself makes) and numbers are. A code or a verb is printed only if it is in [`CODES`] or [`VERBS`].
//! An order's fields other than its verb, its Soul and its id are never read. Its known answers come first.
use super::*;
use sim::recorder::Input;
use std::collections::BTreeSet;

const CODES: [&str; 18] = [
    "done", "done.as-near-as-the-crowd-allows", "walk.goal-moved", "walk.stopped-short", "act.timed-out",
    "act.stopped", "goal-unreachable", "souls:crew-held-up", "souls:carry-blocked", "souls:partner-left",
    "souls:carriers-apart", "carry-lifted", "carry-load-claimed", "carry-holding", "carry-crew-full",
    "part.grip-out-of-reach", "slot.occupied", "in-a-crew",
];
const VERBS: [&str; 14] = [
    "dev:walk", "part:take", "part:put", "part:unseat", "part:raise", "part:lower", "activity:offer",
    "activity:accept", "activity:start", "activity:propose", "activity:leave", "activity:join",
    "activity:decline", "souls:follow",
];

fn listed(list: &[&str], s: &str) -> String {
    if list.contains(&s) { s } else { "<other>" }.to_owned()
}

/// What a held-up walk's words say: a carrier would walk into a seated part (who, the part and its holder), or one is
/// off its place (who, mm, where it stands and its place in mm, and what is in its way).
#[derive(Clone, Debug, PartialEq, Eq)]
enum Why {
    Seated(String, String, String),
    Off(String, i64, [i64; 2], [i64; 2], Option<String>),
    /// Words in neither form: only how many bytes.
    NotRead(usize),
}

/// The crew the words name in their next, and its points (mm).
type Next = Option<(String, Vec<[i64; 2]>)>;

/// Metres with three decimals, as `metres` writes them, in mm.
fn mm(s: &str) -> Option<i64> {
    let (sign, s) = s.strip_prefix('-').map_or((1, s), |s| (-1, s));
    let (a, b) = s.split_once('.')?;
    let digits = |s: &str| s.chars().all(|c| c.is_ascii_digit());
    let ok = (1..=4).contains(&a.len()) && b.len() == 3 && digits(a) && digits(b);
    ok.then(|| sign * (a.parse::<i64>().unwrap() * 1000 + b.parse::<i64>().unwrap()))
}

fn point(s: &str) -> Option<[i64; 2]> {
    let (x, z) = s.split_once(',')?;
    Some([mm(x)?, mm(z)?])
}

/// Reads `words` if they are one of the engine's two forms, whole (or cut off by the 240 bytes an answer keeps, in the
/// points at their end), each id one of `known`. Anything else is not read at all.
fn parse(words: &str, known: &BTreeSet<String>) -> (Why, Next) {
    let id = |s: &str| known.get(s).cloned();
    let read = || -> Option<(Why, Next)> {
        let (first, rest) = words.split_once("; still held; next: carry to ")?;
        let why = if let Some((who, rest)) = first.split_once(" would walk into ") {
            let (part, holder) = rest.split_once(", seated in ")?;
            Why::Seated(id(who)?, id(part)?, id(holder)?)
        } else {
            let (who, rest) = first.split_once(" is ")?;
            let (over, rest) = rest.split_once(" mm off its place (at ")?;
            let (at, rest) = rest.split_once(" m; place ")?;
            let (place, way) = rest.split_once("); ")?;
            let way = match way.strip_prefix("in its way: ") {
                Some(t) => Some(id(t)?),
                None if way == "nothing in its way" => None,
                None => return None,
            };
            let digits = (1..=6).contains(&over.len()) && over.chars().all(|c| c.is_ascii_digit());
            let over = digits.then(|| over.parse().unwrap())?;
            Why::Off(id(who)?, over, point(at)?, point(place)?, way)
        };
        let (crew, points) = rest.split_once(' ')?;
        let cut = words.len() >= 236;
        let points = match points.strip_suffix(", then on") {
            Some(all) => all.split(" or ").map(point).collect::<Option<Vec<_>>>()?,
            // Cut off: only its whole points but the last piece, which may be part of one.
            None if cut => {
                let mut all: Vec<&str> = points.split(" or ").collect();
                all.pop();
                all.into_iter().map(point).collect::<Option<Vec<_>>>()?
            }
            None => return None,
        };
        Some((why, Some((id(crew)?, points))))
    };
    read().unwrap_or((Why::NotRead(words.len()), None))
}

#[derive(Debug)]
struct Told {
    tick: u64,
    walk: Option<Id>,
    code: String,
    words: bool,
    why: Option<(Why, Next)>,
}

#[derive(Default)]
struct Story {
    told: Vec<Told>,
    /// Each order in the log's inputs: its id, its tick, its body and its verb.
    orders: BTreeMap<Id, (u64, Id, String)>,
    /// What happened, in order: the tick, the body it is of (a crew's set-down has none), and what.
    lines: Vec<(u64, Option<Id>, String)>,
}

/// The answer frames a part keeps (its field 3): each one's intent, sort, code and words. Its other fields aren't read.
fn answers_of(p: &replica::effects::Part) -> Vec<(Option<Id>, u64, String, Option<Vec<u8>>)> {
    let Some(Value::Array(rows)) = p.rest.get(&answers::ANSWERED) else {
        assert!(!p.rest.contains_key(&answers::ANSWERED), "NO RESULT: answers");
        return Vec::new();
    };
    let one = |row: &Value| -> Option<(Option<Id>, u64, String, Option<Vec<u8>>)> {
        let Value::Map(row) = row else { return None };
        let Some(Value::Bytes(frame)) = row.get(&4) else { return None };
        let Value::Map(frame) = decode(frame).ok()?.value else { return None };
        let Some(Value::Map(a)) = frame.get(&2) else { return None };
        let Some(Value::Uint(sort)) = a.get(&3) else { return None };
        let code = match a.get(&4) {
            Some(Value::Text(t)) if *sort == 2 => listed(&CODES, t.as_str()),
            _ => String::new(),
        };
        let words = match a.get(&8) {
            Some(Value::Bytes(b)) if *sort == 2 => Some(b.clone()),
            _ => None,
        };
        Some((row.get(&3).and_then(|v| read_id(v).ok()), *sort, code, words))
    };
    (rows.iter())
        .map(|r| one(r).unwrap_or_else(|| panic!("NO RESULT: an answer that can't be read")))
        .collect()
}

fn story(records: &[Vec<u8>]) -> Story {
    let mut out = Story::default();
    let mut known: BTreeSet<String> = BTreeSet::new();
    let mut tick = 0;
    for (n, record) in records.iter().enumerate() {
        if sim::recorder::is_input(record) {
            let Ok((at, inputs)) = sim::recorder::read(record) else {
                panic!("NO RESULT: an input record")
            };
            for i in inputs {
                if let Input::Intent { id, soul, verb, .. } = i {
                    let verb = listed(&VERBS, verb.as_str());
                    out.lines.push((at, Some(soul), format!("ordered {verb}")));
                    out.orders.insert(id, (at, soul, verb));
                }
            }
            continue;
        }
        let Ok(p) = replica::effects::Part::read(record) else {
            panic!("NO RESULT: part {n}")
        };
        if let Some(Value::Uint(t)) = p.rest.get(&answers::TICK) {
            tick = *t;
        }
        for e in &p.effects {
            let made: &[replica::effects::ChangeRec] = match &e.body {
                Body::Changes(cs) => cs.as_slice(),
                Body::Transfer(TransferRec::Arrive { carried, .. }) => carried.as_slice(),
                _ => &[],
            };
            for c in made {
                if let Change::Create { node, .. } = &c.change {
                    known.insert(show(*node));
                }
            }
            for ev in e.events.iter().flatten() {
                let id = |f: u64| ev.fields.get(&f).and_then(|v| read_id(v).ok());
                // Only a place's three whole numbers (µm): anything else in field 3 is left out.
                let whole = |v: &Value| match v {
                    Value::Uint(n) => i64::try_from(*n).ok(),
                    Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
                    _ => None,
                };
                let at = match ev.fields.get(&3) {
                    Some(Value::Array(a)) if a.len() == 3 => a.iter().map(whole).collect(),
                    _ => None::<Vec<i64>>,
                };
                let at = at.map_or(String::new(), |a| format!("({}, {})", a[0], a[2]));
                let how = |f: u64| listed(&CODES, &text(ev.fields.get(&f)));
                match ev.name.as_str() {
                    answers::MOVE_STARTED => out.lines.push((tick, id(1), format!("walk started at {at}"))),
                    answers::MOVE_ENDED => {
                        let off = match ev.fields.get(&7) {
                            Some(Value::Uint(n)) => format!(", {n} mm off its point"),
                            _ => String::new(),
                        };
                        out.lines.push((tick, id(1), format!("walk ended {} at {at}{off}", how(2))));
                    }
                    "souls:carry-set-down" => {
                        let why = match ev.fields.get(&3) {
                            Some(Value::Text(t)) => listed(&CODES, t.as_str()),
                            _ => String::new(),
                        };
                        let crew = id(1).map(show);
                        let load = id(2).map(show);
                        out.lines.push((tick, None, format!("set down {why}: crew {crew:?}, load {load:?}")));
                    }
                    _ => {}
                }
            }
        }
        for (walk, sort, code, words) in answers_of(&p) {
            if sort != 2 {
                continue;
            }
            let held = code == answers::CREW_HELD_UP;
            let why = match &words {
                Some(b) if held => Some(match std::str::from_utf8(b) {
                    Ok(s) => parse(s, &known),
                    Err(_) => (Why::NotRead(b.len()), None),
                }),
                _ => None,
            };
            let body = walk.and_then(|w| out.orders.get(&w)).map(|o| o.1);
            out.lines.push((tick, body, format!("answered refused {code}")));
            out.told.push(Told { tick, walk, code, words: words.is_some(), why });
        }
    }
    out
}

fn records(log: &Path) -> Vec<Vec<u8>> {
    let Ok(bytes) = std::fs::read(log) else {
        panic!("NO RESULT: the log")
    };
    let Ok(found) = sim::log::recover(&bytes) else {
        panic!("NO RESULT: the log reads")
    };
    found.records.iter().map(|r| r.to_vec()).collect()
}

/// A body's place before tick `tick`, and how far it went in that row's tick if the one before it is the tick before
/// (and how many ticks ago that was).
fn before(bay: &Bay, body: Id, tick: u64) -> Option<(Vec3, Option<([i64; 2], u64)>)> {
    let rows = bay.rows.get(&body)?;
    let k = rows.partition_point(|r| r.0 < tick);
    let (t, p) = *rows.get(k.checked_sub(1)?)?;
    let went = k.checked_sub(2).and_then(|j| rows.get(j)).filter(|r| r.0 + 1 == t);
    Some((p, went.map(|r| ([p.x - r.1.x, p.z - r.1.z], tick - t))))
}

/// KNOWN ANSWERS on made-up records, set before any kept log was read with this. Fake names, links, codes and tokens
/// are put in every place of a record this reads or passes by: no part of one is ever in what it keeps or prints. The
/// engine's own two forms are read whole, with ids the log makes, and only so.
#[test]
fn words_0_made_up() {
    let secrets = ["ABCD-EFGH", "https://pair.example/x?code=QWERTY", "sk-live-0123456789abcdef", "Fy", "deadbeefdeadbeef", "ab:123456", "123456789012"];
    let known: BTreeSet<String> = ["2f:8", "cd:116", "cd:9", "e7:1"].map(str::to_owned).into();
    let seated = "2f:8 would walk into cd:116, seated in cd:9; still held; next: carry to e7:1 4.691,21.713 or -3.000,-0.050, then on";
    let off = "2f:8 is 528 mm off its place (at -6.951,19.858 m; place -6.422,19.872); nothing in its way; still held; next: carry to e7:1 4.691,21.713, then on";
    let by = off.replace("nothing in its way", "in its way: cd:9");
    let next = |p: &[[i64; 2]]| Some(("e7:1".to_owned(), p.to_vec()));
    let why = Why::Seated("2f:8".into(), "cd:116".into(), "cd:9".into());
    assert_eq!(parse(seated, &known), (why, next(&[[4691, 21713], [-3000, -50]])));
    let why = |way| Why::Off("2f:8".into(), 528, [-6951, 19858], [-6422, 19872], way);
    assert_eq!(parse(off, &known), (why(None), next(&[[4691, 21713]])));
    assert_eq!(parse(&by, &known), (why(Some("cd:9".into())), next(&[[4691, 21713]])));
    assert_eq!(parse(seated, &BTreeSet::new()), (Why::NotRead(seated.len()), None));
    // Each secret in place of each word of each form, and before and after it: never read, and never shown.
    let mut tried = 0;
    let mut all: Vec<String> = Vec::new();
    for s in secrets {
        all.push(s.to_owned());
        for form in [seated, off, &by] {
            all.extend([format!("{s} {form}"), format!("{form} {s}"), format!("{form}{s}")]);
            let words: Vec<&str> = form.split(' ').collect();
            for k in 0..words.len() {
                let mut w = words.clone();
                w[k] = s;
                all.push(w.join(" "));
            }
        }
    }
    for words in &all {
        let got = format!("{:?}", parse(words, &known));
        for s in secrets {
            assert!(!got.contains(s), "a secret is shown");
        }
        tried += 1;
    }
    assert!(tried > 400, "{tried}");
    for s in secrets {
        assert_eq!([listed(&CODES, s), listed(&VERBS, s)], ["<other>", "<other>"]);
    }
    // Whole made-up records: an input record, and a part whose answers hold them in every field.
    let id = |n| Id::new(Scope([7; 16]), n).expect("an id");
    let name = |s| Name::new(s).expect("a name");
    let inputs = vec![
        Input::Intent { id: id(60), soul: id(50), verb: name("dev:walk"), words: Some(id(77)) },
        Input::Intent { id: id(61), soul: id(50), verb: name("sk:live0123456789"), words: None },
    ];
    let mut rows = Vec::new();
    for (n, words) in [seated, "ABCD-EFGH at https://pair.example/x?code=QWERTY"].iter().enumerate() {
        let refused = replica::intents::Answer::Refused {
            actor: replica::effects::Actor::Soul(id(50)),
            sequence: 3,
            reason: name(answers::CREW_HELD_UP),
            now: Value::Uint(1),
            changed: Vec::new(),
            op: None,
            detail: Some(words.to_string()),
        };
        let frame = Value::Map(BTreeMap::from([(1, Value::Uint(1)), (2, refused.to_value())]));
        rows.push(Value::Map(BTreeMap::from([
            (1, Value::Bytes(b"sk-live-0123456789abcdef".to_vec())),
            (3, id(60 + n as u64).to_value()),
            (4, Value::Bytes(encode(&frame).expect("a frame"))),
            (5, Value::Bytes(b"ABCD-EFGH deadbeefdeadbeef".to_vec())),
        ])));
    }
    let mut odd = replica::intents::Answer::Refused {
        actor: replica::effects::Actor::Soul(id(50)),
        sequence: 4,
        reason: name("sk:live0123456789"),
        now: Value::Uint(1),
        changed: Vec::new(),
        op: None,
        detail: Some("ABCD-EFGH".to_owned()),
    }
    .to_value();
    if let Value::Map(m) = &mut odd {
        m.insert(99, Value::Bytes(b"https://pair.example/x?code=QWERTY".to_vec()));
    }
    let frame = Value::Map(BTreeMap::from([(1, Value::Uint(1)), (2, odd)]));
    rows.push(Value::Map(BTreeMap::from([(4, Value::Bytes(encode(&frame).expect("a frame")))])));
    let part = Value::Map(BTreeMap::from([
        (1, Value::Bytes([vec![0x12, 0x20], vec![0; 32]].concat())),
        (2, Value::Array(Vec::new())),
        (answers::ANSWERED, Value::Array(rows)),
    ]));
    let made = [
        sim::recorder::record(9, &inputs).expect("an input record"),
        encode(&part).expect("a part"),
    ];
    let s = story(&made);
    let shown = format!("{:?} {:?} {:?}", s.told, s.orders, s.lines);
    for secret in secrets.iter().filter(|s| s.len() > 2).chain(&["live0123", "QWERTY", "pair.example"]) {
        assert!(!shown.contains(secret), "a secret is kept");
    }
    let codes: Vec<(&str, bool)> = s.told.iter().map(|t| (t.code.as_str(), t.words)).collect();
    assert_eq!(codes, [(answers::CREW_HELD_UP, true), (answers::CREW_HELD_UP, true), ("<other>", true)]);
    // No node is made in this log, so no id of its words is known: neither is read.
    let whys: Vec<bool> = s.told.iter().map(|t| matches!(t.why, Some((Why::NotRead(_), None)))).collect();
    assert_eq!(whys, [true, true, false]);
    let verbs: Vec<&str> = s.orders.values().map(|o| o.2.as_str()).collect();
    assert_eq!(verbs, ["dev:walk", "<other>"]);
}

/// KNOWN ANSWERS on #5377's two kept logs (only each seed's `world/world/log` is opened), set before they were read with
/// this, from #5377's results (comment 7284154374), #5644's (7286726160) and #5442's counts (7288131682):
/// 1. 25 refusals with words in seed 1 and 8 in seed 2; 23 and 2 of them are `souls:crew-held-up`, all read.
/// 2. Seed 1's first is a carrier 528 mm off its place, with nothing in its way, at (-6.951, 19.858), its place
///    (-6.422, 19.872).
/// 3. The other 22, and both of seed 2's, are a carrier that would walk into the part in the bay's slot 3: the crew's
///    other member, `2f:8` in seed 1 and `2f:10` in seed 2. Each is within a tick of its hold-up, and its order is
///    that leader's `dev:walk`.
/// 4. The world's points are those published, in order: each published next is one of them, but at 1182 s in seed 1,
///    and in both of seed 2's, the world's own points published are: one alone in seed 1, and one of them in seed 2.
#[test]
#[ignore = "BAY_KEPT names #5377's kept folder"]
fn words_0_kept() {
    let kept = std::env::var("BAY_KEPT").expect("NO RESULT: BAY_KEPT");
    let first = [
        [4691, 21713], [3684, 21716], [4655, 21713], [3660, 21733], [4641, 21722], [3648, 21732],
        [4636, 21722], [3647, 21732], [4634, 21721], [3646, 21732], [4632, 21721], [3644, 21732],
        [4633, 21722], [3644, 21732], [3633, 21721], [4633, 21718], [3644, 21732], [4634, 21722],
        [3645, 21732], [4633, 21721], [3645, 21732], [4632, 21721],
    ];
    let seeds = [
        ("s1", 25, 1, "2f:8", first.to_vec()),
        ("s2", 8, 0, "2f:10", vec![[3587, 21681], [3607, 21682]]),
    ];
    for (seed, words, skip, who, points) in seeds {
        let log = Path::new(&kept).join(seed).join("world/world/log");
        let (bay, s) = (follow(&log), story(&records(&log)));
        assert_eq!(s.told.iter().filter(|t| t.words).count(), words, "{seed}: with words");
        let ups: Vec<&Told> = s.told.iter().filter(|t| t.code == answers::CREW_HELD_UP).collect();
        assert_eq!(ups.len(), skip + points.len(), "{seed}: hold-ups");
        let part = bay.fills.iter().find(|f| f.1 == 3).and_then(|f| f.2).map(show).expect("slot 3");
        for (k, (t, up)) in ups.iter().zip(&bay.ups).enumerate() {
            let (why, next) = t.why.as_ref().expect("words");
            assert!(!matches!(why, Why::NotRead(_)), "{seed}: {k} isn't read");
            assert!(t.tick.abs_diff(up.tick) <= 1, "{seed}: {k}: its tick");
            let order = t.walk.and_then(|w| s.orders.get(&w)).expect("its order");
            assert_eq!((order.1, order.2.as_str()), (up.leader, "dev:walk"), "{seed}: {k}");
            if k < skip {
                let Why::Off(_, 528, [-6951, 19858], [-6422, 19872], None) = why else {
                    panic!("{seed}: the first one")
                };
                continue;
            }
            let Why::Seated(w, p, _) = why else {
                panic!("{seed}: {k} isn't for a seated part")
            };
            assert_eq!([w.as_str(), p], [who, &part], "{seed}: {k}: who, and the part");
            let (want, all) = (points[k - skip], &next.as_ref().expect("a next").1);
            assert!(all.contains(&want), "{seed}: {k}: {all:?}, not {want:?}");
            if seed == "s1" && k - skip == 14 {
                assert_eq!(all.len(), 1, "{seed}: {k}: one alone");
            }
        }
        println!("KNOWN {seed}: all hold");
    }
}

/// Each one-bay run's hold-ups: their words, and everyone's place just before; then each order, walk, refusal and
/// set-down of those crews' members from 60 s before the first with a beam seated.
#[test]
#[ignore = "BAY_RUNS names the four one-bay runs' folder; its known answers must have passed"]
fn words_1_read() {
    let runs = std::env::var("BAY_RUNS").expect("NO RESULT: BAY_RUNS");
    for name in ["f1", "f2", "n1", "n2"] {
        let log = Path::new(&runs).join(name).join("world/world/log");
        let (bay, s) = (follow(&log), story(&records(&log)));
        let ups: Vec<&Told> = s.told.iter().filter(|t| t.code == answers::CREW_HELD_UP).collect();
        println!(
            "{name}: {} refusals, {} with words; {} hold-ups by answers, {} by walks' ends",
            s.told.len(),
            s.told.iter().filter(|t| t.words).count(),
            ups.len(),
            bay.ups.len()
        );
        for t in &ups {
            let order = t.walk.and_then(|w| s.orders.get(&w));
            let order = order.map(|o| (show(o.1), bay.s(o.0), o.2.clone()));
            println!("{name}: WHY at {}: ordered by {order:?}: {:?}", bay.s(t.tick), t.why);
        }
        let mut who: BTreeSet<Id> = BTreeSet::new();
        let late: Vec<&HeldUp> = bay.ups.iter().filter(|u| !u.beams.is_empty()).collect();
        for u in &late {
            let members: BTreeSet<Id> = u.beams.iter().map(|b| b.0).collect();
            for m in members {
                who.insert(m);
                let Some((p, went)) = before(&bay, m, u.tick) else { continue };
                let ahead = went.map(|(d, _)| v3(p.x + 2 * d[0], 0, p.z + 2 * d[1]));
                let boxes: Vec<_> = (u.beams.iter().filter(|b| b.0 == m))
                    .filter_map(|b| beam_box(Some(b.1)).map(|q| (b.1, q)))
                    .map(|(slot, q)| (slot, gap(&q, p), ahead.map(|a| gap(&q, a))))
                    .collect();
                println!(
                    "{name}: BEFORE {}: {} at ({}, {}), its last row's step (µm, ticks ago) {went:?}; to each seated beam (slot, now µm, two such steps on µm) {boxes:?}",
                    bay.s(u.tick),
                    show(m),
                    p.x,
                    p.z
                );
            }
        }
        let Some(from) = late.first().map(|u| u.tick.saturating_sub(1200)) else { continue };
        for (tick, body, what) in &s.lines {
            if *tick >= from && body.is_none_or(|b| who.contains(&b)) {
                println!("{name}: LINE {}: {}: {what}", bay.s(*tick), body.map_or("-".to_owned(), show));
            }
        }
    }
}
