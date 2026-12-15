//! A creator's own kinds (Engine v2 parity L12, #3697): a kind defined in the world, as data, after it started. Each is
//! a node of the engine's one generic kind `souls:kind` under the zone's root, holding its definition: the canonical
//! `souls-entry/1` record (the format of `content/kinds/*.json`) in field [`ENTRY`] as bytes, and its full name in
//! field [`NAME`]. The full name is `namespace:name@<hash>`, the hash `souls/kind/1` over the record's bytes, so a
//! changed definition is a new revision and the things placed from the old one keep their bytes.
//!
//! **One loader** ([`kinds_in`]) reads every kind a world has: its boot kinds (the header's) and every `souls:kind`
//! node. The world's edit check, the form runner and the client's checker read kinds through it, and a replica, a
//! replay or a fork learns them from the log, as any node: applying a create of a kind the header does not pin asks
//! [`defines`] whether a `souls:kind` node at the root names it.
//!
//! A definition is checked when it is committed ([`read`]), each failure refused by name:
//!
//! - `kind.invalid`: not a `souls-entry/1` record the kind loader reads (its numbered kind must load), a section it
//!   cannot hold, or a number that is not whole;
//! - `kind.too-large`: over [`ENTRY_MOST`] bytes as stored, or `geometry.bounds_mm` or a `geometry.solids_mm` value over
//!   [`BOUNDS_MOST_MM`];
//! - `kind.floor-outside`: a record that declares floors, stairs or ladders with no `geometry.bounds_mm`, or a floor
//!   that reaches outside them (#6859);
//! - `kind.place-outside`: a record with a slot that admits a body and no `geometry.bounds_mm`, or such a slot whose
//!   point, or the space its other bodies take (`fits_mm`), reaches outside them (#6877); a length of such a place
//!   past [`BOUNDS_MOST_MM`] is `kind.too-large`;
//! - `kind.board-too-far`: such a place boarded from farther than [`BOARD_MOST_MM`] (`board_mm`);
//! - `kind.holds-not-a-line`: such a place's line of holds (`holds_mm`, #7373) empty, reaching outside the bounds, not
//!   rising hold by hold from the floor to the place, or rising more than [`HOLD_STEP_MOST_MM`] in one step; or grips
//!   (`grips_mm`, #7525) on a place with no holds;
//! - `kind.grip-in-path`: a grip of such a line (a point only the hands hold) outside the bounds, or within
//!   [`GRIP_CLEAR_MM`] of the line the feet take (the stand point, each hold, the place): the body passes through it;
//! - `kind.grip-out-of-reach`: such a grip farther across than [`GRIP_REACH_MM`] from every point the feet take that
//!   it is in a standard body's hand band above ([`GRIP_BAND_MM`]), or above none: no hand on the line reaches it;
//! - `kind.slot-one-point`, `kind.slot-places`, `kind.slot-hang` (#7748): a thing slot of several at one point with no
//!   `places_mm`; `places_mm` not one distinct place for each thing a thing slot of several admits; `hang` on a slot
//!   that does not admit things, or without `fits_mm` ([`slot_places_within`], a new definition only: [`read_new`]);
//! - `kind.namespace`: `souls:` and `eden:`, and every namespace a boot kind uses, are not the creator's;
//! - `kind.field-reserved`: a state field numbered like a field the engine keeps on things ([`crate::fields`]: the
//!   owner and access marks, a tint, a schedule), which a form could then write past the engine's own checks, or like
//!   one of the import's 1 to 27 (27 names the entry a thing borrows);
//! - `kind.collision`: the same full name is already defined (by a node with other bytes, or already the same);
//! - `kind.in-use`: removing a kind that placed things still use, or that another definition's form creates (in
//!   `edit::check`, and again on the live copy in `edit::confirm`);
//! - `kind.effects`: a form's effect the world would refuse every time it ran ([`effects_checked`]): a `create` of a
//!   kind the world neither pins nor defines, or into a slot that does not admit it, or of a kind with solids into a
//!   slot (a made thing is not judged for what it would bury, so only one made into a hand has solids), or forms that
//!   start each other by timer sooner than [`TIMER_LEAST_US`] in a ring.
//!
//! The record's `forms` are checked by the same entry checker content entries pass (the form runner's, which runs in
//! the world's edit checker); the client's checker checks the rest.

use super::Kinds;
use super::entry::entry_to_kind;
use crate::encode::{Name, Value};
use crate::ids::{Hash, Purpose};
use crate::rules::json::{self, Value as Json};
use crate::tree::Tree;
use crate::world_model::{Kind, parse_kinds, plain};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, OnceLock};

/// The engine's generic kind a definition is a node of: owned by nothing a slot admits, admitting nothing.
pub const SOURCE: &str = "{1: \"souls:kind\", 2: \"kind\"}";
/// The field holding the definition's full name, as text.
pub const NAME: u64 = 1;
/// The field holding the canonical record, as bytes.
pub const ENTRY: u64 = 2;
/// The most bytes a stored record may have.
pub const ENTRY_MOST: usize = 64 << 10;
/// The most any of `geometry.bounds_mm` may be: 1 km. Content's largest kind is about 120 m; anything far past that
/// is a mistake, and its µm arithmetic would leave `i64`.
pub const BOUNDS_MOST_MM: i64 = 1_000_000;
/// A ring of forms that start each other by timer must take at least this long to go round, µs (one tick, 50 ms), so
/// one record never fires every tick for ever.
pub const TIMER_LEAST_US: i64 = 50_000;
/// The farthest a creator's place for a body is boarded from (`board_mm`, #6877): content's farthest, a boat moored off
/// a bank. The world's search for clear ground to board from grows with it (`worldd::places::board_from`).
pub const BOARD_MOST_MM: i64 = 4_000;
/// The sections of a record: those the kind loader numbers, those the form runner reads (`forms`,
/// `roles`), those beside its meaning, and `from`, the short file a record is written from (#6478): the same
/// sections as a written entry's, so an activity from a short file is defined as it is written (#7307).
const SECTIONS: [&str; 19] = [
    "from", "format", "kind", "owner", "state", "links", "points", "slots", "children", "geometry",
    "motion", "loose", "forms", "roles", "looks", "text", "card", "howtos", "ground",
];
/// Namespaces never a creator's.
const RESERVED: [&str; 2] = ["souls", "eden"];

/// `souls:kind`'s full name and its rules.
pub fn kind() -> &'static (String, Kind) {
    static K: OnceLock<(String, Kind)> = OnceLock::new();
    K.get_or_init(|| {
        parse_kinds(SOURCE)
            .expect("souls:kind loads")
            .into_iter()
            .next()
            .expect("one kind")
    })
}

/// Whether `full` is the generic kind a definition is a node of.
pub fn is_definition(full: &str) -> bool {
    full == kind().0
}

/// A checked definition: the full name, the canonical bytes, the rules the edit check reads, and the record.
#[derive(Clone, Debug)]
pub struct Defined {
    pub full: String,
    pub bytes: Vec<u8>,
    pub kind: Kind,
    pub entry: Json,
    /// What the kind is as ground cover, when its record says (`ground`, section 25, #8371), checked as a boot kind's
    /// is ([`crate::world_model::cover_of`]).
    pub cover: Option<crate::world_model::Cover>,
}

type Why = (&'static str, String);

fn invalid<T>(why: impl Into<String>) -> Result<T, Why> {
    Err(("kind.invalid", why.into()))
}

/// The refusal of a timed field the world cannot read ([`timed_checked`]).
pub const TIMED_MALFORMED: &str = "kind.timed-malformed";

/// Each `"type": "timed"` field of a record's `state` is one the world reads (#7636): a whole `n`, a `default` of three
/// whole numbers (`value`, `per_s`, `set_us`), and a whole `min` and `max` when given. Any other is refused
/// [`TIMED_MALFORMED`] naming the field, never left out when a thing of the kind is made.
fn timed_checked(entry: &Json) -> Result<(), Why> {
    let whole = |v: Option<&Json>| matches!(v, Some(Json::Int(n)) if i64::try_from(*n).is_ok());
    for (name, f) in entry.get("state").and_then(Json::obj).unwrap_or(&[]) {
        if f.get("type").and_then(Json::str) != Some("timed") {
            continue;
        }
        let bad = |why: &str| Err((TIMED_MALFORMED, format!("state.{name}: {why}")));
        if !matches!(f.get("n"), Some(Json::Int(n)) if u64::try_from(*n).is_ok()) {
            return bad("n is not a whole number");
        }
        let Some(d) = f.get("default") else {
            return bad("no default");
        };
        for part in ["value", "per_s", "set_us"] {
            if !whole(d.get(part)) {
                return bad(&format!("default.{part} is not a whole number"));
            }
        }
        for bound in ["min", "max"] {
            if f.get(bound).is_some() && !whole(f.get(bound)) {
                return bad(&format!("{bound} is not a whole number"));
            }
        }
    }
    Ok(())
}

/// A state field of the record and one of its values, `{"field", "is"}`: a role part's `while` and a role's `turn`
/// (souls#7921). `is` names a value of a bool, enum or int field; left out only where `own` is given (a role's name)
/// and the field is an enum one of whose values is that name.
fn field_is(w: &Json, state: Option<&Json>, own: Option<&str>, p: &str) -> Result<(), Why> {
    let at = |path: String, why: &str| invalid(format!("{path}: {why}"));
    let Some(o) = w.obj() else {
        return at(p.to_owned(), "an object: {\"field\", \"is\"}");
    };
    if let Some((k, _)) = o.iter().find(|(k, _)| k != "field" && k != "is") {
        return at(format!("{p}.{k}"), "not a key it holds");
    }
    let Some(fd) = w
        .get("field")
        .and_then(Json::str)
        .and_then(|f| state?.get(f))
    else {
        return at(format!("{p}.field"), "names a state field of this kind");
    };
    let values = fd.get("values").and_then(Json::arr);
    let ok = match (fd.get("type").and_then(Json::str), w.get("is")) {
        (Some("enum"), None) => {
            own.is_some_and(|r| values.is_some_and(|vs| vs.iter().any(|x| x.str() == Some(r))))
        }
        (_, None) => false,
        (Some("bool"), Some(is)) => matches!(is, Json::Bool(_)),
        (Some("enum"), Some(is)) => values.is_some_and(|vs| vs.contains(is)),
        (Some("int"), Some(is)) => matches!(is, Json::Int(_)),
        _ => false,
    };
    if !ok {
        let why = if own.is_some() {
            "a value of its field (a bool, enum or int field), or left out for an enum field one of whose values is the role's name"
        } else {
            "a value of its field (a bool, enum or int field)"
        };
        return at(format!("{p}.is"), why);
    }
    Ok(())
}

/// The sections an activity is written with, checked by the format's rules (`tools/entry/format.mjs`: `from`, `roles`
/// with its `now` line and `lasts_s`, `howtos`), each failure refused `kind.invalid` naming its path (#7307). A role is
/// a link of the kind to a body or a Soul, needed `required`, `replaceable` or `optional`, its members at the kind's
/// own body slots (`this`) or near it (`here`, `within_mm`, with slots of its own or a shape).
fn activity_checked(entry: &Json) -> Result<(), Why> {
    let at = |path: String, why: &str| invalid(format!("{path}: {why}"));
    let name = |v: Option<&Json>| {
        v.and_then(Json::str).is_some_and(|n| {
            let mut c = n.chars();
            c.next().is_some_and(|f| f.is_ascii_lowercase())
                && c.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
    };
    let whole = |v: Option<&Json>, least: i128| matches!(v, Some(Json::Int(n)) if *n >= least);
    let only = |o: &[(String, Json)], keys: &[&str], p: &str| match o
        .iter()
        .find(|(k, _)| !keys.contains(&k.as_str()))
    {
        Some((k, _)) => at(format!("{p}.{k}"), "not a key it holds"),
        None => Ok(()),
    };
    if let Some(f) = entry.get("from") {
        let ok = f
            .str()
            .and_then(|t| t.strip_prefix("content/activities/")?.strip_suffix(".json"))
            .is_some_and(|n| {
                !n.is_empty()
                    && n.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_/-".contains(c))
            });
        if !ok {
            return at(
                "from".into(),
                "the short file it is written from, \"content/activities/<name>.json\"",
            );
        }
    }
    let links = entry.get("links");
    let slots = entry.get("slots");
    let state = entry.get("state");
    let body_slot = |n: &Json| {
        slots
            .and_then(|s| s.get(n.str()?))
            .and_then(|s| s.get("admits"))
            .and_then(Json::str)
            == Some("body")
    };
    if let Some(r) = entry.get("roles") {
        let Some(table) = r.obj() else {
            return at("roles".into(), "an object of roles");
        };
        for (role, v) in table {
            let p = format!("roles.{role}");
            if !name(Some(&Json::s(role))) {
                return at(p, "a name in lower_snake_case");
            }
            match role.as_str() {
                "lasts_s" => {
                    if !whole(Some(v), 1) {
                        return at(
                            p,
                            "how long a proposal lasts: a whole number of seconds above zero",
                        );
                    }
                    continue;
                }
                "now" => {
                    let Some(o) = v.obj() else {
                        return at(p, "an object: {\"floor\", \"stage\", \"ends\"}");
                    };
                    only(o, &["floor", "stage", "ends"], &p)?;
                    if let Some(f) = v.get("floor") {
                        let n = f.str().unwrap_or("now");
                        if n == "now"
                            || (r.get(n).is_none()
                                && links.and_then(|l| l.get(n)).and_then(Json::obj).is_none())
                        {
                            return at(format!("{p}.floor"), "names a role or a link of this kind");
                        }
                    }
                    for (k, ty, why) in [
                        ("stage", "enum", "names an enum field of this kind"),
                        (
                            "ends",
                            "timed",
                            "names a timed field of this kind, counting down",
                        ),
                    ] {
                        if let Some(f) = v.get(k)
                            && f.str().and_then(|n| state?.get(n)?.get("type")?.str()) != Some(ty)
                        {
                            return at(format!("{p}.{k}"), why);
                        }
                    }
                    continue;
                }
                _ => {}
            }
            let link = links.and_then(|l| l.get(role));
            if !matches!(
                link.and_then(|l| l.get("from")).and_then(Json::str),
                Some("body" | "soul")
            ) {
                return at(
                    p,
                    "a role is a link type of this kind whose from end is a body or a Soul",
                );
            }
            let Some(o) = v.obj() else {
                return at(p, "a role is an object: {\"need\", \"places\"}");
            };
            only(
                o,
                &[
                    "need", "least", "turns", "places", "move", "on_beat", "follows", "open",
                    "part", "turn", "leads",
                ],
                &p,
            )?;
            if let Some(l) = v.get("least") {
                let most = match link.and_then(|l| l.get("most")) {
                    Some(Json::Int(n)) => *n,
                    _ => 1,
                };
                if !whole(Some(l), 0) {
                    return at(
                        format!("{p}.least"),
                        "a whole number, zero or more, or left out",
                    );
                }
                if matches!(l, Json::Int(n) if *n > most) {
                    return at(
                        format!("{p}.least"),
                        "at most the role's places (its link's most)",
                    );
                }
            }
            for (k, why) in [
                ("turns", "false, or left out"),
                ("follows", "true, or left out"),
                ("on_beat", "true, or left out"),
            ] {
                let want = k != "turns";
                if v.get(k).is_some_and(|b| *b != Json::Bool(want)) {
                    return at(format!("{p}.{k}"), why);
                }
            }
            if v.get("open").is_some_and(|b| !matches!(b, Json::Bool(_))) {
                return at(format!("{p}.open"), "true or false, or left out");
            }
            if !matches!(
                v.get("need").and_then(Json::str),
                Some("required" | "replaceable" | "optional")
            ) {
                return at(
                    format!("{p}.need"),
                    "one of required, replaceable, optional",
                );
            }
            if v.get("move").is_some() && !name(v.get("move")) {
                return at(format!("{p}.move"), "a move of content/moves, by name");
            }
            if let Some(part) = v.get("part") {
                let pp = format!("{p}.part");
                let Some(o) = part.obj() else {
                    return at(
                        pp,
                        "an object: {\"act\", \"while\", \"on_beat\", \"on\", \"hands_at\"}",
                    );
                };
                only(o, &["act", "while", "on_beat", "on", "hands_at"], &pp)?;
                if !name(part.get("act")) {
                    return at(
                        format!("{pp}.act"),
                        "a form of the body's own kind, or with `on: this` of this kind, by name",
                    );
                }
                // #8301: a part may be a form of this thing (`on: this`), whose argument `hands_at` names is the contact
                // each of the role's places names (the format's check holds the two to one another).
                if part.get("on").is_some_and(|o| o.str() != Some("this")) {
                    return at(format!("{pp}.on"), "\"this\", or left out");
                }
                if part.get("hands_at").is_some()
                    && (part.get("on").is_none() || !name(part.get("hands_at")))
                {
                    return at(
                        format!("{pp}.hands_at"),
                        "an argument of the form, by name, on a part with `on: this`",
                    );
                }
                if part.get("on_beat").is_some_and(|b| *b != Json::Bool(true)) {
                    return at(format!("{pp}.on_beat"), "true, or left out");
                }
                if let Some(w) = part.get("while") {
                    field_is(w, state, None, &format!("{pp}.while"))?;
                }
            }
            // souls#7921: when it is this role's turn: a state field and its value, the shape a part's `while` has;
            // `is` left out, an enum field one of whose values is the role's own name. Only its shape is checked here:
            // the world publishes the field, and a member's client reads the turn from it.
            if let Some(t) = v.get("turn") {
                field_is(t, state, Some(role), &format!("{p}.turn"))?;
            }
            // souls#7922: the other roles this one leads (a deck's player leads the dancers): the roles whose part or play
            // waits on its holder. Only the names are checked: a member's client names the lead when nobody holds it.
            if let Some(l) = v.get("leads") {
                let lp = format!("{p}.leads");
                let Some(list) = l.arr().filter(|l| !l.is_empty()) else {
                    return at(lp, "a list of this kind's other roles, never empty");
                };
                for (i, n) in list.iter().enumerate() {
                    let ok = n.str().is_some_and(|n| {
                        n != role.as_str()
                            && !matches!(n, "now" | "lasts_s")
                            && table.iter().any(|(k, _)| k == n)
                    });
                    if !ok || list[..i].contains(n) {
                        return at(format!("{lp}.{i}"), "names another role of this kind, once");
                    }
                }
            }
            let pp = format!("{p}.places");
            let Some(pl) = v.get("places").filter(|p| p.obj().is_some()) else {
                return at(pp, "an object: {\"in\", ...}");
            };
            let pobj = pl.obj().unwrap_or(&[]);
            let listed = pl.get("slots").and_then(Json::arr);
            match pl.get("in").and_then(Json::str) {
                Some("this") => {
                    only(pobj, &["in", "slots", "posture"], &pp)?;
                    let Some(list) = listed.filter(|l| !l.is_empty()) else {
                        return at(
                            format!("{pp}.slots"),
                            "a list of this kind's own slots, never empty",
                        );
                    };
                    if let Some(i) = list.iter().position(|n| !body_slot(n)) {
                        return at(
                            format!("{pp}.slots.{i}"),
                            "names a slot of this kind that admits a body",
                        );
                    }
                }
                Some("here") => {
                    only(
                        pobj,
                        &[
                            "in",
                            "within_mm",
                            "posture",
                            "slots",
                            "shape",
                            "apart_mm",
                            "row_mm",
                            "facing",
                        ],
                        &pp,
                    )?;
                    if !whole(pl.get("within_mm"), 1) {
                        return at(
                            format!("{pp}.within_mm"),
                            "how near the activity, whole millimetres above zero",
                        );
                    }
                    if pl.get("slots").is_some()
                        && !listed.is_some_and(|l| !l.is_empty() && l.iter().all(body_slot))
                    {
                        return at(
                            format!("{pp}.slots"),
                            "a list of this kind's own slots that admit a body, or left out",
                        );
                    }
                    match pl.get("shape").and_then(|s| s.str().or(Some(""))) {
                        None => {
                            if let Some(k) = ["apart_mm", "row_mm", "facing"]
                                .into_iter()
                                .find(|k| pl.get(k).is_some())
                            {
                                return at(format!("{pp}.{k}"), "a shape's, with \"shape\"");
                            }
                        }
                        Some(shape) => {
                            if !["ring", "rows", "line", "pairs"].contains(&shape) {
                                return at(format!("{pp}.shape"), "one of ring, rows, line, pairs");
                            }
                            if pl.get("slots").is_some() {
                                return at(
                                    format!("{pp}.slots"),
                                    "a shape or a list of slots, not both",
                                );
                            }
                            if pl.get("posture").is_some() {
                                return at(
                                    format!("{pp}.posture"),
                                    "a shape stands its members: no posture",
                                );
                            }
                            for k in ["apart_mm", "row_mm"] {
                                if pl.get(k).is_some() && !whole(pl.get(k), 1) {
                                    return at(format!("{pp}.{k}"), "whole millimetres above zero");
                                }
                            }
                            if let Some(f) = pl.get("facing")
                                && !matches!(f.str(), Some("front" | "centre"))
                                && !(f.str() == Some("partner") && shape == "pairs")
                            {
                                return at(
                                    format!("{pp}.facing"),
                                    "front, centre, or partner for pairs",
                                );
                            }
                        }
                    }
                }
                _ => return at(format!("{pp}.in"), "one of this, here"),
            }
            if pl
                .get("posture")
                .is_some_and(|x| !matches!(x.str(), Some("sit" | "lie")))
            {
                return at(format!("{pp}.posture"), "one of sit, lie");
            }
        }
    }
    if let Some(h) = entry.get("howtos") {
        let Some(table) = h.obj() else {
            return at("howtos".into(), "an object of how-tos");
        };
        let forms = entry.get("forms");
        for (n, h) in table {
            let p = format!("howtos.{n}");
            if !name(Some(&Json::s(n))) {
                return at(p, "a name in lower_snake_case");
            }
            let Some(o) = h.obj() else {
                return at(p, "a how-to is an object");
            };
            only(o, &["text", "steps"], &p)?;
            if h.get("text")
                .and_then(Json::str)
                .and_then(|t| entry.get("text")?.get(t))
                .is_none()
            {
                return at(format!("{p}.text"), "names an entry of the text table");
            }
            let Some(steps) = h.get("steps").and_then(Json::arr).filter(|s| !s.is_empty()) else {
                return at(format!("{p}.steps"), "a list of forms");
            };
            if let Some(i) = steps.iter().position(|s| {
                s.get("form")
                    .and_then(Json::str)
                    .and_then(|f| forms?.get(f))
                    .is_none()
            }) {
                return at(format!("{p}.steps.{i}.form"), "names a form of this kind");
            }
        }
    }
    Ok(())
}

/// The record with its objects' keys in order, recursively; a number that is not whole is refused.
fn canonical(v: &Json) -> Result<Json, Why> {
    Ok(match v {
        Json::Num(t) => return invalid(format!("{t}: numbers are whole (mm, mdeg, permille)")),
        Json::Arr(a) => Json::Arr(a.iter().map(canonical).collect::<Result<_, _>>()?),
        Json::Obj(o) => {
            let mut o = o
                .iter()
                .map(|(k, v)| Ok((k.clone(), canonical(v)?)))
                .collect::<Result<Vec<_>, Why>>()?;
            o.sort_by(|a, b| a.0.cmp(&b.0));
            Json::Obj(o)
        }
        other => other.clone(),
    })
}

/// The full name a record's canonical bytes define: its `kind` and the hash of the bytes.
pub fn full_name(kind: &str, bytes: &[u8]) -> String {
    format!("{kind}@{}", Hash::of(Purpose::Kind, bytes))
}

/// Reads a record as sent (JSON text, any key order), checks it and gives its canonical form (see the module's notes).
/// `boot` holds the namespaces the world's boot kinds use.
pub fn read(sent: &[u8], boot: &dyn Fn(&str) -> bool) -> Result<Defined, Why> {
    if sent.len() > ENTRY_MOST {
        return Err((
            "kind.too-large",
            format!("{} bytes, over {ENTRY_MOST}", sent.len()),
        ));
    }
    let text = std::str::from_utf8(sent).or_else(|_| invalid("a record is UTF-8 JSON"))?;
    let entry = canonical(&json::parse(text).or_else(|e| invalid(format!("not JSON: {e}")))?)?;
    if entry.get("format").and_then(Json::str) != Some("souls-entry/1") {
        return invalid("format is souls-entry/1");
    }
    if let Some((key, _)) = entry
        .obj()
        .unwrap_or(&[])
        .iter()
        .find(|(k, _)| !SECTIONS.contains(&k.as_str()))
    {
        return invalid(format!("a creator's kind has no {key} section"));
    }
    let name = entry.get("kind").and_then(Json::str).unwrap_or("");
    let Some((ns, _)) = name.split_once(':') else {
        return invalid("kind is namespace:name");
    };
    if RESERVED.contains(&ns) || boot(ns) {
        return Err((
            "kind.namespace",
            format!("{ns}: is not the creator's; use your own namespace"),
        ));
    }
    // The import's numbers, 1 to 27, are a thing's own facts: 27 names the entry a thing borrows, and every reader of a
    // thing's amounts or kind takes it for that (`sim::forms::amounts`, `worldd::needs`). A number past a u64 is refused
    // too: the kind's loader would wrap it onto one of them.
    if let Some((field, n)) = entry
        .get("state")
        .and_then(Json::obj)
        .unwrap_or(&[])
        .iter()
        .find_map(|(k, v)| match v.get("n") {
            Some(Json::Int(n)) => match u64::try_from(*n) {
                Ok(m) if m >= crate::fields::ENTRY_FIELDS.start => None,
                _ => Some((k, *n)),
            },
            _ => None,
        })
    {
        return Err((
            "kind.field-reserved",
            format!(
                "state field {field} takes n {n}, not a number a kind may take: number it from {} to {}",
                crate::fields::ENTRY_FIELDS.start,
                crate::fields::ENTRY_FIELDS.end - 1
            ),
        ));
    }
    if let Some((field, f)) = entry
        .get("state")
        .and_then(Json::obj)
        .unwrap_or(&[])
        .iter()
        .find_map(|(k, v)| match v.get("n") {
            Some(Json::Int(n)) => u64::try_from(*n)
                .ok()
                .and_then(crate::fields::on_things)
                .map(|f| (k, f)),
            _ => None,
        })
    {
        return Err((
            "kind.field-reserved",
            format!(
                "state field {field} takes n {}, the engine's {}: number it from {} to {}",
                f.n,
                f.name,
                crate::fields::ENTRY_FIELDS.start,
                crate::fields::ENTRY_FIELDS.end - 1
            ),
        ));
    }
    if let Some(b) = entry
        .get("geometry")
        .and_then(|g| g.get("bounds_mm"))
        .and_then(Json::arr)
        && let Some(big) = b.iter().find(|v| match v {
            Json::Int(n) => *n > i128::from(BOUNDS_MOST_MM),
            _ => false,
        })
    {
        return Err((
            "kind.too-large",
            format!("geometry.bounds_mm {big:?} is over {BOUNDS_MOST_MM} mm"),
        ));
    }
    if let Some(v) = entry.get("geometry").and_then(|g| g.get("solids_mm")) {
        own_solids(v)?;
    }
    activity_checked(&entry)?;
    timed_checked(&entry)?;
    let bytes = entry.to_json().into_bytes();
    if bytes.len() > ENTRY_MOST {
        return Err((
            "kind.too-large",
            format!("{} bytes, over {ENTRY_MOST}", bytes.len()),
        ));
    }
    // The meaning the kind loader reads: the record less its forms, its roles and what sits beside it.
    let meaning = Json::Obj(
        entry
            .obj()
            .unwrap_or(&[])
            .iter()
            .filter(|(k, _)| {
                !["forms", "roles", "looks", "text", "card", "ground"].contains(&k.as_str())
            })
            .map(|(k, v)| {
                // The parts a page draws sit beside the bounds the loader reads.
                let v = match (k.as_str(), v) {
                    ("geometry", Json::Obj(g)) => {
                        Json::Obj(g.iter().filter(|(k, _)| k != "parts").cloned().collect())
                    }
                    // A timed field or a schedule is not an amount the loader holds: left out, as a boot entry's are
                    // (`worldd::acts::loaded`), so a creator's kind may have one (#6780). The record keeps it.
                    ("state", Json::Obj(st)) => Json::Obj(
                        st.iter()
                            .filter(|(_, f)| {
                                !matches!(
                                    f.get("type").and_then(Json::str),
                                    Some("timed" | "schedule")
                                )
                            })
                            .cloned()
                            .collect(),
                    ),
                    _ => v.clone(),
                };
                (k.clone(), v)
            })
            .collect(),
    );
    let source = entry_to_kind(&meaning.to_json()).or_else(invalid)?;
    let mut loaded = Kinds::default();
    loaded.load(&[(name, &source)]);
    if let Some(e) = loaded.refused().first() {
        return invalid(format!("{e:?}"));
    }
    // Its rules as the loader gives a boot kind's (`Kinds::admits`): T3's kinds-file reader does not read the loader's
    // slot rows, so a record with slots read through it was refused.
    let mut kind = loaded
        .admits()
        .into_values()
        .next()
        .ok_or(("kind.invalid", "no kind".to_owned()))?;
    // A record that declares ways (`geometry.floors`, `stairs`, `ladders`: a god's model's measured tops) admits the
    // floors a thing of it is given for them (`worldd::buildsafe::with_buildings`), as the import lets a boot kind
    // with ways hold them: by what its record says, never by its name.
    // Ways it cannot read are refused, never dropped; each floor lies within its bounds ([`floors_within`]).
    let ways = super::ways::Ways::read(&entry).or_else(invalid)?;
    if !ways.is_empty() {
        floors_within(&entry, &ways)?;
        kind.children.insert(super::ways::FLOOR.to_owned());
    }
    // Each place a body takes (a slot that admits a body: a seat, a bed's side) lies within its bounds, and every
    // length the world reads for it is bounded ([`places_within`]), so a god's chair gets its seat as a boot chair does.
    places_within(&entry)?;
    let cover = cover_in(&entry, name)?;
    Ok(Defined {
        full: full_name(name, &bytes),
        bytes,
        kind,
        entry,
        cover,
    })
}

/// A record's `ground` (#8371), read as the world reads a boot kind's section 25: none, or what the kind is as ground
/// cover; one the world would refuse is `kind.invalid`.
fn cover_in(entry: &Json, name: &str) -> Result<Option<crate::world_model::Cover>, Why> {
    let Some(ground) = entry.get("ground") else {
        return Ok(None);
    };
    let only = Json::Obj(vec![
        ("format".into(), Json::Str("souls-entry/1".into())),
        ("kind".into(), Json::Str(name.into())),
        (
            "owner".into(),
            entry
                .get("owner")
                .cloned()
                .unwrap_or(Json::Str("thing".into())),
        ),
        ("ground".into(), ground.clone()),
    ]);
    let line = entry_to_kind(&only.to_json()).or_else(invalid)?;
    crate::world_model::check_cover(&line).or_else(|e| invalid(format!("ground: {e:?}")))
}

/// A new definition as a creator sends it (an edit's define, a form's make of one): [`read`], then the rules that came
/// after records were first stored, which only a new definition meets (#7748, [`slot_places_within`]: a thing slot of
/// several names a place for each). A stored record is read by [`read`] alone, so a revision kept before keeps its bytes
/// and is still found (`stored`, [`kinds_in`], [`entry_named`]).
pub fn read_new(sent: &[u8], boot: &dyn Fn(&str) -> bool) -> Result<Defined, Why> {
    let d = read(sent, boot)?;
    slot_places_within(&d.entry)?;
    Ok(d)
}

/// `kind.floor-outside` (#6859): a record that declares ways states its `geometry.bounds_mm` `[x, y, z]`, and each of
/// its floors lies within them (x and z about the thing's origin, its top from 0 to y), so a floor is never where the
/// thing draws nothing. Every length here is within [`BOUNDS_MOST_MM`] (`Ways::read`, and the bounds' own check), so
/// no sum overflows.
fn floors_within(entry: &Json, ways: &super::ways::Ways) -> Result<(), Why> {
    let outside = |why: String| Err(("kind.floor-outside", why));
    let Some([w, h, d]) = bounds_of(entry) else {
        return outside(
            "a record that declares floors, stairs or ladders states geometry.bounds_mm [x, y, z] in whole mm"
                .to_owned(),
        );
    };
    for (k, f) in ways.floors.iter().enumerate() {
        let within = |at: i64, size: i64, span: i64| 2 * at.abs() + size <= span;
        if !within(f.at[0], f.size[0], w)
            || !within(f.at[1], f.size[1], d)
            || !(0..=h).contains(&f.top)
        {
            return outside(format!(
                "geometry.floors row {k}: top {} mm, size {:?} mm at {:?} mm reaches outside geometry.bounds_mm \
                 [{w}, {h}, {d}]; a floor lies within the thing's bounds",
                f.top, f.size, f.at
            ));
        }
    }
    Ok(())
}

/// A record's `geometry.bounds_mm` `[x, y, z]`, whole mm and none below 0 (each at most [`BOUNDS_MOST_MM`], checked
/// with the record's other bounds).
fn bounds_of(entry: &Json) -> Option<[i64; 3]> {
    let b: Vec<i64> = entry
        .get("geometry")?
        .get("bounds_mm")?
        .arr()?
        .iter()
        .map(|v| match v {
            Json::Int(n) => i64::try_from(*n).ok().filter(|n| *n >= 0),
            _ => None,
        })
        .collect::<Option<_>>()?;
    <[i64; 3]>::try_from(b).ok()
}

/// `kind.place-outside` (#6877): a record with a slot that admits a body states its `geometry.bounds_mm`, and each such
/// slot's point (`at_mm`, x and z about the thing's origin, its height from 0 to the top) lies within them, as a boot
/// kind's seat is on its model. Its height is the seat's height (SEATDEF); one above a body's standing reach is
/// refused when a body asks for it (`place-out-of-reach`), never here. Every length the world reads for the place
/// (`at_mm`, `fits_mm`, `apart_mm`, `board_mm` and its stand point's `at_mm`) is a whole number within
/// [`BOUNDS_MOST_MM`] either way (`kind.too-large` past it, `kind.invalid` when not whole), so the world's µm
/// arithmetic on it stays in `i64`.
fn places_within(entry: &Json) -> Result<(), Why> {
    let most = BOUNDS_MOST_MM.unsigned_abs();
    let mm = |v: &Json, what: &str| -> Result<i64, Why> {
        match v {
            Json::Int(n) if n.unsigned_abs() <= u128::from(most) => Ok(*n as i64),
            Json::Int(_) => Err((
                "kind.too-large",
                format!("{what} is over {BOUNDS_MOST_MM} mm either way"),
            )),
            _ => invalid(format!("{what} is a whole number of mm")),
        }
    };
    let row = |v: Option<&Json>, n: usize, what: &str| -> Result<Option<Vec<i64>>, Why> {
        let Some(v) = v else { return Ok(None) };
        match v.arr() {
            Some(a) if a.len() == n => a
                .iter()
                .map(|x| mm(x, what))
                .collect::<Result<_, _>>()
                .map(Some),
            _ => invalid(format!("{what} is {n} whole numbers of mm")),
        }
    };
    let slots = entry.get("slots").and_then(Json::obj).unwrap_or(&[]);
    for (name, d) in slots {
        if d.get("admits").and_then(Json::str) != Some("body") {
            continue;
        }
        let what = |k: &str| format!("slots.{name}.{k}");
        let fits = row(d.get("fits_mm"), 3, &what("fits_mm"))?;
        if let Some(v) = d.get("apart_mm") {
            mm(v, &what("apart_mm"))?;
        }
        // Boarded from clear ground at most [`BOARD_MOST_MM`] off (a boat moored off a bank): the world searches rings
        // out to it for each such place it registers, so a farther one is refused, never searched.
        if let Some(v) = d.get("board_mm") {
            let board = mm(v, &what("board_mm"))?;
            if !(0..=BOARD_MOST_MM).contains(&board) {
                return Err((
                    "kind.board-too-far",
                    format!(
                        "{} is {board} mm; a place is boarded from 0 to {BOARD_MOST_MM} mm off",
                        what("board_mm")
                    ),
                ));
            }
        }
        if let Some(p) = d.get("stand").and_then(Json::str)
            && let Some(at) = entry
                .get("points")
                .and_then(|ps| ps.get(p))
                .and_then(|p| p.get("at_mm"))
        {
            row(Some(at), 3, &format!("points.{p}.at_mm"))?;
        }
        let Some(at) = row(d.get("at_mm"), 3, &what("at_mm"))? else {
            continue;
        };
        let Some([w, h, dd]) = bounds_of(entry) else {
            return Err((
                "kind.place-outside",
                "a record with a slot that admits a body states geometry.bounds_mm [x, y, z] in whole mm".to_owned(),
            ));
        };
        // Each value is within a kilometre, so twice one is within `i64`. The space a place's other bodies take
        // (`fits_mm`, centred on its point, where a slot holds more than one) lies within the bounds too.
        let (fx, fz) = fits.as_ref().map_or((0, 0), |f| (f[0].abs(), f[2].abs()));
        let within = |at: i64, size: i64, span: i64| 2 * at.abs() + size <= span;
        if !within(at[0], fx, w) || !within(at[2], fz, dd) || !(0..=h).contains(&at[1]) {
            return Err((
                "kind.place-outside",
                format!(
                    "slots.{name}.at_mm {at:?} mm (fits_mm across x and z {fx}, {fz}) reaches outside \
                     geometry.bounds_mm [{w}, {h}, {dd}]; a body's place is on the thing"
                ),
            ));
        }
        // A line of holds (#7373): each hold on the thing, rising from the floor to the place, no step more than
        // [`HOLD_STEP_MOST_MM`] up, so a body climbs it hold by hold.
        let mut feet: Vec<[i64; 3]> = Vec::new();
        if let Some(p) = d.get("stand").and_then(Json::str)
            && let Some(s) = row(
                entry
                    .get("points")
                    .and_then(|ps| ps.get(p))
                    .and_then(|p| p.get("at_mm")),
                3,
                &format!("points.{p}.at_mm"),
            )?
        {
            feet.push([s[0], s[1], s[2]]);
        }
        if d.get("grips_mm").is_some() && d.get("holds_mm").is_none() {
            return Err((
                "kind.holds-not-a-line",
                format!(
                    "{}: grips belong to a line of holds (holds_mm)",
                    what("grips_mm")
                ),
            ));
        }
        if let Some(rows) = d.get("holds_mm") {
            let bad = |why: String| -> Result<(), Why> {
                Err((
                    "kind.holds-not-a-line",
                    format!("{}: {why}", what("holds_mm")),
                ))
            };
            let Some(rows) = rows.arr().filter(|r| !r.is_empty()) else {
                return bad("a list of holds, each [x, y, z] in whole mm".to_owned());
            };
            let mut below = 0;
            for (k, r) in rows.iter().enumerate() {
                let Some(p) = row(Some(r), 3, &format!("{} row {k}", what("holds_mm")))? else {
                    continue;
                };
                if !within(p[0], 0, w) || !within(p[2], 0, dd) || !(0..=h).contains(&p[1]) {
                    return bad(format!(
                        "row {k} {p:?} mm reaches outside geometry.bounds_mm [{w}, {h}, {dd}]"
                    ));
                }
                if p[1] <= below || p[1] - below > HOLD_STEP_MOST_MM {
                    return bad(format!(
                        "row {k} is {} mm above what is below it; each hold rises, at most {HOLD_STEP_MOST_MM} mm",
                        p[1] - below
                    ));
                }
                below = p[1];
                feet.push([p[0], p[1], p[2]]);
            }
            if at[1] < below || at[1] - below > HOLD_STEP_MOST_MM {
                return bad(format!(
                    "the place is {} mm above the top hold; it is at most {HOLD_STEP_MOST_MM} mm above it",
                    at[1] - below
                ));
            }
            feet.push([at[0], at[1], at[2]]);
        }
        // A line's grips (#7525): points of the thing only the hands hold, clear of the line its feet take.
        if let Some(rows) = d.get("grips_mm") {
            let bad = |why: String| -> Result<(), Why> {
                Err(("kind.grip-in-path", format!("{}: {why}", what("grips_mm"))))
            };
            let Some(rows) = rows.arr() else {
                return bad("a list of grips, each [x, y, z] in whole mm".to_owned());
            };
            for (k, r) in rows.iter().enumerate() {
                let Some(p) = row(Some(r), 3, &format!("{} row {k}", what("grips_mm")))? else {
                    continue;
                };
                if !within(p[0], 0, w) || !within(p[2], 0, dd) || !(0..=h).contains(&p[1]) {
                    return bad(format!(
                        "row {k} {p:?} mm reaches outside geometry.bounds_mm [{w}, {h}, {dd}]"
                    ));
                }
                let q = [p[0], p[1], p[2]];
                if feet
                    .windows(2)
                    .any(|s| near_segment(q, s[0], s[1], GRIP_CLEAR_MM))
                {
                    return bad(format!(
                        "row {k} {p:?} mm is within {GRIP_CLEAR_MM} mm of the line the feet take (the stand point, \
                         each hold, the place); a grip is held, never stood on or passed through"
                    ));
                }
                // Reached from a point the feet take that it is in the hand band above, across no farther than an arm.
                let (low, high) = GRIP_BAND_MM;
                let across = |f: &[i64; 3]| {
                    let d = |a: i64, b: i64| i128::from(a - b) * i128::from(a - b);
                    d(q[0], f[0]) + d(q[2], f[2])
                };
                let reach = i128::from(GRIP_REACH_MM) * i128::from(GRIP_REACH_MM);
                if !feet
                    .iter()
                    .any(|f| (low..=high).contains(&(q[1] - f[1])) && across(f) <= reach)
                {
                    return Err((
                        "kind.grip-out-of-reach",
                        format!(
                            "{} row {k} {p:?} mm: no point the feet take (the stand point, each hold, the place) is \
                             {low} to {high} mm below it and within {GRIP_REACH_MM} mm across; a hand on the line \
                             never reaches it",
                            what("grips_mm")
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
}

/// #7748: what a slot says of the places of the things it holds, as `tools/entry/format.mjs` checks it: `places_mm` and
/// `hang` only on a slot that admits things (`kind.slot-places`, `kind.slot-hang`); a thing slot of several with a point
/// names a place for each (`kind.slot-one-point`), `most` of them, each `[x, y, z]` whole mm, no two the same
/// (`kind.slot-places`); `hang` is `true` with `fits_mm` (`kind.slot-hang`). So no row the world writes for a body's
/// place carries places or a hang (`slots_of`), and none for a thing slot of several stands its things at one point.
fn slot_places_within(entry: &Json) -> Result<(), Why> {
    let slots = entry.get("slots").and_then(Json::obj).unwrap_or(&[]);
    for (name, d) in slots {
        let things = d.get("admits").and_then(Json::str) == Some("thing");
        let most = match d.get("most") {
            Some(Json::Int(n)) => *n,
            _ => 1,
        };
        let places = d.get("places_mm");
        if let Some(h) = d.get("hang")
            && !(things && matches!(h, Json::Bool(true)) && d.get("fits_mm").is_some())
        {
            return Err((
                "kind.slot-hang",
                format!(
                    "slots.{name}.hang: a slot that admits things and states fits_mm only, true when what it holds hangs \
                     from its place"
                ),
            ));
        }
        if things && most > 1 && d.get("at_mm").is_some() && places.is_none() {
            return Err((
                "kind.slot-one-point",
                format!(
                    "slots.{name} admits {most} things at one point; name a place for each in places_mm, [x, y, z] \
                     in whole mm"
                ),
            ));
        }
        let Some(places) = places else { continue };
        let point = |v: &Json| match v.arr() {
            Some(a) if a.len() == 3 => a
                .iter()
                .map(|x| match x {
                    Json::Int(n) => i64::try_from(*n).ok(),
                    _ => None,
                })
                .collect::<Option<Vec<i64>>>(),
            _ => None,
        };
        let rows: Option<Vec<Vec<i64>>> = places.arr().and_then(|a| a.iter().map(point).collect());
        let apart = rows.as_ref().is_some_and(|r| {
            let mut seen = r.clone();
            seen.sort();
            seen.dedup();
            seen.len() == r.len()
        });
        let count = rows.as_ref().map_or(0, |r| r.len() as i128);
        if !(things && most > 1 && count == most && apart) {
            return Err((
                "kind.slot-places",
                format!(
                    "slots.{name}.places_mm: a slot that admits several things only, one place for each ({most}), \
                     each [x, y, z] in whole mm, no two the same"
                ),
            ));
        }
    }
    Ok(())
}

/// How near the line a body's feet take (its stand point, each hold, its place) a grip may not be, mm (#7525): a foot
/// beside the line's point and its width. Nearer, the body steps on it or passes through it.
pub const GRIP_CLEAR_MM: i64 = 150;

/// How far across (in plan, from the point its feet are on) a standard body's hand reaches a grip, mm (#7525): an arm
/// held out ahead, from a ladder's rung to its rails or a bunk's guard rail.
pub const GRIP_REACH_MM: i64 = 500;

/// How far above its feet a standard body's hand holds, mm: `sim::slots::holds::HAND_OVER_FEET` to `ARM_OVER_FEET`
/// (#7502), which a grip is reached within.
pub const GRIP_BAND_MM: (i64, i64) = (600, 1400);

/// Whether `q` is less than `most` from the segment `a` to `b`, all mm: exactly, in whole numbers.
fn near_segment(q: [i64; 3], a: [i64; 3], b: [i64; 3], most: i64) -> bool {
    let u: Vec<i128> = (0..3).map(|i| i128::from(b[i] - a[i])).collect();
    let v: Vec<i128> = (0..3).map(|i| i128::from(q[i] - a[i])).collect();
    let dot = |x: &[i128], y: &[i128]| x.iter().zip(y).map(|(p, q)| p * q).sum::<i128>();
    let (uv, uu, vv) = (dot(&u, &v), dot(&u, &u), dot(&v, &v));
    let m = i128::from(most) * i128::from(most);
    if uv <= 0 || uu == 0 {
        vv < m
    } else if uv >= uu {
        let e: Vec<i128> = (0..3).map(|i| v[i] - u[i]).collect();
        dot(&e, &e) < m
    } else {
        vv * uu - uv * uv < m * uu
    }
}

/// The most a line of holds rises from the floor to its first hold, between two holds, or from its top hold to its
/// place, mm (#7373): a body's step up.
pub const HOLD_STEP_MOST_MM: i64 = 600;

/// The most records [`stored`] keeps read.
const STORED_MOST: usize = 4096;

/// A stored record (a `souls:kind` node's bytes) read, when it defines `full`: from the cache by full name, which a
/// name can key because it is the hash of the bytes (the bytes are compared too), else read and kept. Every lookup of
/// a creator's kind (the loader, the commit's `Rules::kind`, the form runner) reads through it, so a record is parsed
/// once per process, not on every act or create. The cache holds what [`read`] gives, so it changes no answer.
pub fn stored(full: &str, bytes: &[u8]) -> Option<Arc<Defined>> {
    static CACHE: OnceLock<Mutex<BTreeMap<String, Arc<Defined>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(c) = cache.lock()
        && let Some(d) = c.get(full)
        && d.bytes == bytes
    {
        return Some(d.clone());
    }
    let d = Arc::new(read(bytes, &|_| false).ok().filter(|d| d.full == full)?);
    if let Ok(mut c) = cache.lock() {
        if c.len() >= STORED_MOST {
            c.clear();
        }
        c.insert(full.to_owned(), d.clone());
    }
    Some(d)
}

/// The kinds a record's forms create (each `create` effect's `kind`), as written.
pub fn creates(entry: &Json) -> Vec<&str> {
    let mut out = Vec::new();
    for (_, f) in entry.get("forms").and_then(Json::obj).unwrap_or(&[]) {
        for e in f.get("effects").and_then(Json::arr).unwrap_or(&[]) {
            if e.get("change").and_then(Json::str) == Some("create")
                && let Some(k) = e.get("kind").and_then(Json::str)
            {
                out.push(k);
            }
        }
    }
    out
}

/// A record's forms' effects that the world would refuse each time they ran, refused now, `kind.effects` (#3697
/// review): a `create` of a kind `kinds` (the world's, by full name) does not hold, or into a slot of this kind that
/// does not admit it, or of a kind with solids (`solid`, the creator kinds that have them, by full name) into any slot;
/// and forms that start each other by `timer` in a ring that goes round sooner than
/// [`TIMER_LEAST_US`]. `kind` is this record's own rules. What depends on a form's arguments is left to the run, which
/// refuses that act alone.
pub fn effects_checked(
    entry: &Json,
    kind: &Kind,
    kinds: &BTreeMap<String, Kind>,
    solid: &BTreeMap<String, Value>,
) -> Result<(), Why> {
    let no = |why: String| Err(("kind.effects", why));
    let forms = entry.get("forms").and_then(Json::obj).unwrap_or(&[]);
    let slots = entry.get("slots").and_then(Json::obj).unwrap_or(&[]);
    // The quick timers: form to the forms it starts sooner than the least, and how soon.
    // Parallel timers between two forms count once, at the soonest (a negative one, refused when it runs, as 0).
    let mut quick: BTreeMap<&str, BTreeMap<&str, i128>> = BTreeMap::new();
    for (form, f) in forms {
        for e in f.get("effects").and_then(Json::arr).unwrap_or(&[]) {
            match e.get("change").and_then(Json::str) {
                Some("create") => {
                    let made = e.get("kind").and_then(Json::str).unwrap_or("");
                    let Some(k) = kinds.get(made) else {
                        return no(format!(
                            "{form}: creates {made}, a kind this world neither pins nor defines (its full name)"
                        ));
                    };
                    let into = e.get("into").and_then(Json::str).unwrap_or("");
                    if matches!(into, "actor_hand" | "here") {
                        continue;
                    }
                    let admits = (1u64..)
                        .zip(slots)
                        .find(|(_, (s, _))| s == into)
                        .and_then(|(n, _)| kind.slots.get(&n))
                        .is_some_and(|l| crate::world_model::takes(l, plain(made), &k.owner));
                    if !admits {
                        return no(format!(
                            "{form}: creates {} into {into}, a slot that does not admit it",
                            plain(made)
                        ));
                    }
                    // A made thing is not judged for what it would bury or cut off (BUILDSAFE judges edits and
                    // set-downs), so one with solids is made only into a hand, and judged when it is set down.
                    if solid.contains_key(made) {
                        return no(format!(
                            "{form}: creates {} into {into}, but a thing with solids is made only into a hand",
                            plain(made)
                        ));
                    }
                }
                Some("timer") => {
                    if let (Some(to), Some(Json::Int(us))) =
                        (e.get("form").and_then(Json::str), e.get("after_us"))
                        && *us < i128::from(TIMER_LEAST_US)
                    {
                        let soonest = quick
                            .entry(form.as_str())
                            .or_default()
                            .entry(to)
                            .or_insert(*us);
                        *soonest = (*soonest).min(*us);
                    }
                }
                _ => {}
            }
        }
    }
    // A ring of quick timers: the shortest way back to each form (Dijkstra over the forms), so the search is
    // polynomial in the record however many timers it has.
    for start in quick.keys() {
        let mut best: BTreeMap<&str, i128> = BTreeMap::from([(*start, 0)]);
        let mut due = std::collections::BinaryHeap::from([std::cmp::Reverse((0i128, *start))]);
        while let Some(std::cmp::Reverse((spent, at))) = due.pop() {
            if best.get(at).is_some_and(|b| *b < spent) {
                continue;
            }
            for (to, us) in quick.get(at).into_iter().flatten() {
                let spent = spent + (*us).max(0);
                if spent >= i128::from(TIMER_LEAST_US) {
                    continue;
                }
                if to == start {
                    return no(format!(
                        "{start}: starts itself again by timer within {spent} µs, under {TIMER_LEAST_US}"
                    ));
                }
                if best.get(to).is_none_or(|b| spent < *b) {
                    best.insert(to, spent);
                    due.push(std::cmp::Reverse((spent, to)));
                }
            }
        }
    }
    Ok(())
}

/// The field a thing carries when its kind's entry says `geometry.under: "open"` (`Uint(1)`): the ground gives it no box
/// under its slots (`sim::ground::scene`'s `under_slots`), as a rack's parts get none, since Souls build and take them
/// down from inside. Written where the thing's solids and slots are: the import for a seeded thing, the place for one
/// placed live.
pub const F_UNDER_OPEN: u64 = 105;

/// Whether `entry` says the ground under its slots stays open (`geometry.under: "open"`); `"boxed"`, the default, is
/// what an entry that says nothing gets.
pub fn under_open(entry: &Json) -> bool {
    entry
        .get("geometry")
        .and_then(|g| g.get("under"))
        .and_then(Json::str)
        == Some("open")
}

/// A placed thing's solids field (N1's field 12) for a kind of this record: its walk outline, from `geometry.bounds_mm`
/// as a boot kind's section 7 gives one ([`super::place::Geometry`]), so walkers go round it and the safety rule
/// judges it. `None` for a record with no bounds.
///
/// A thing lower than [`super::place::FLAT`] (#5916) gets a box as high as what it draws ([`drawn_top_mm`]) when it
/// can't be carried ([`carried_kind`]): the ground stands a body on its top when it is wide enough, and walks it round
/// when it is not (`sim::ground::scene::box_tops`), so a low platform from the kit is stood on and a body is never
/// inside it. One that can be carried (a plate, a sheet of paper), or that draws nothing measured (a place an activity
/// marks out), gets none and is walked over, as before: setting one down rebuilds no ground.
///
/// A record whose `geometry.solids_mm` lists its own boxes (`[[cx, cz, hx, hz, yaw mdeg, y0, y1]]`, mm, the thing's
/// frame: field 12's rows, as the import writes a seeded thing's from its model) gives those instead, so a thing with
/// gaps (a rack frame's two posts) is walked through where a seeded one is. A list [`read`] would refuse gives none:
/// a creator's record with one is never committed, and a content entry's are checked by its tests.
pub fn solids_of(entry: &Json) -> Option<Value> {
    let g = entry.get("geometry")?;
    if let Some(v) = g.get("solids_mm") {
        return own_solids(v).ok();
    }
    let b: Vec<i64> = g
        .get("bounds_mm")?
        .arr()?
        .iter()
        .map(|v| match v {
            Json::Int(n) => i64::try_from(*n).ok().filter(|n| *n >= 0),
            _ => None,
        })
        .collect::<Option<_>>()?;
    let [w, h, d] = <[i64; 3]>::try_from(b).ok()?;
    let mut o = super::place::Geometry {
        bounds_mm: [w, h, d],
        front: g.get("front").and_then(Json::str) != Some("none"),
    }
    .outlines();
    if carried_kind(entry) {
        // Never a low box (a top is stood on): one a step high blocks as one a millimetre higher.
        if let Some(b) = &mut o.walk {
            b[1] = b[1].max(super::place::FLAT + 1);
        }
    } else if o.walk.is_none() {
        o.walk = drawn_top_mm(entry)
            .map(|top| top.min(h))
            .filter(|top| *top > 0)
            .map(|top| [w / 2, top, d / 2]);
    }
    o.solids()
}

/// Whether a thing of this record can be carried (#5916): it has a `grip` point, a `take` form, or a crew to carry or
/// hold it (`state.carry_crew`, `state.hold_crew`). Such a thing is walked round or over, never stood on. A `loose`
/// section is not read so: it says how long a thing lies about, and rugs and stage floors have one.
pub fn carried_kind(entry: &Json) -> bool {
    let grip = entry
        .get("points")
        .and_then(Json::obj)
        .unwrap_or(&[])
        .iter()
        .any(|(_, p)| p.get("role").and_then(Json::str) == Some("grip"));
    let take = entry.get("forms").and_then(|f| f.get("take")).is_some();
    let crew = entry
        .get("state")
        .is_some_and(|s| s.get("carry_crew").is_some() || s.get("hold_crew").is_some());
    grip || take || crew
}

/// Whether a thing of `kind` (its full name) with `fields` can be carried (#5983), decided from its kind's record at
/// each read, never from a field stored on the thing: its boxes are never a top a body stands on
/// (`sim::ground::scene::box_tops`), since a crew may lift it from under one. A boot kind is decided by the world's
/// entries ([`Tree::carried_kinds`], by its entry name: field 27, else the kind's plain name), a creator's kind by its
/// own record in `tree` at the revision the thing names ([`defined_named`], by its full name). A boot kind has one
/// entry in a world (its folder's, which `worldd entries` replaces whole), so its current entry is the only one there
/// is. So a stored world, a creator's kind, a placed thing and a form's made thing are all read alike.
pub fn carried_of(tree: &Tree, kind: &str, fields: &BTreeMap<u64, Value>) -> bool {
    let name = match fields.get(&F_ENTRY_NAME) {
        Some(Value::Text(e)) => plain(e.as_str()),
        _ => plain(kind),
    };
    match tree.carried_kinds().get(name) {
        Some(c) => *c,
        None => defined_named(tree, kind).is_some_and(|d| carried_kind(&d.entry)),
    }
}

/// The field naming the Soul Actions entry a thing borrows (27, the import's `F_ENTRY`): a Mars chair's `eden:chair`.
const F_ENTRY_NAME: u64 = 27;

/// Whether each of `entries` (`souls-entry/1` records) can be carried, by its kind's plain name: what
/// [`Tree::set_carried_kinds`] is given where a world's entries are read (#5983).
pub fn carried_kinds<'a>(entries: impl IntoIterator<Item = &'a Json>) -> BTreeMap<String, bool> {
    entries
        .into_iter()
        .filter_map(|e| Some((plain(e.get("kind")?.str()?).to_owned(), carried_kind(e))))
        .collect()
}

/// The top of what a thing of this record draws, mm above its origin (#5916): the highest of its shapes, a kit's
/// `geometry.parts` or a drawn look's `looks.shape.shapes`. A box or a rounded box is centred on its `at` (its top
/// half its `size` above it), a cylinder or a cone stands on it (its top its `h` above it), as the kit measures its
/// bounds. `None` when it draws no shapes, or any shape is of another kind, turned off the level (`pitch`, `roll`) or
/// scaled: a top not measured is never guessed.
pub fn drawn_top_mm(entry: &Json) -> Option<i64> {
    let shapes = entry
        .get("geometry")
        .and_then(|g| g.get("parts"))
        .or_else(|| {
            entry
                .get("looks")
                .and_then(|l| l.get("shape"))
                .and_then(|s| s.get("shapes"))
        })?
        .arr()?;
    let int = |v: &Json| match v {
        Json::Int(n) => i64::try_from(*n).ok(),
        _ => None,
    };
    let mut top: Option<i64> = None;
    for sh in shapes {
        let level = ["pitch", "roll"]
            .iter()
            .all(|k| sh.get(k).is_none_or(|v| int(v) == Some(0)));
        if !level || sh.get("scale").is_some() {
            return None;
        }
        let y = int(sh.get("at")?.arr()?.get(1)?)?;
        let t = match sh.get("kind")?.str()? {
            "box" | "rbox" => y + int(sh.get("size")?.arr()?.get(1)?)? / 2,
            "cyl" | "cone" => y + int(sh.get("h")?)?,
            _ => return None,
        };
        top = Some(top.map_or(t, |m| m.max(t)));
    }
    top
}

/// `geometry.solids_mm` as field 12's rows. Each row is seven whole mm, `[cx, cz, hx, hz, yaw mdeg, y0, y1]`, its half
/// sizes and heights none below 0 and its top above its bottom, else `kind.invalid`. That is the seven a kind gives:
/// a seeded thing's nine (the import's tag and `abs` after them) are refused by name, not read as seven. A value
/// past [`BOUNDS_MOST_MM`] either way is `kind.too-large`, as a bound past it is, so the µm arithmetic stays in `i64`.
fn own_solids(v: &Json) -> Result<Value, Why> {
    let int = |n: i64| match u64::try_from(n) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(n.unsigned_abs() - 1),
    };
    const ROW: &str = "[cx, cz, hx, hz, yaw_mdeg, y0, y1]";
    let rows = v.arr().filter(|a| !a.is_empty()).ok_or((
        "kind.invalid",
        format!("geometry.solids_mm is a list of rows {ROW}"),
    ))?;
    let mut out = Vec::with_capacity(rows.len());
    for (k, r) in rows.iter().enumerate() {
        let n: Vec<i128> = r
            .arr()
            .and_then(|a| {
                a.iter()
                    .map(|x| match x {
                        Json::Int(i) => Some(*i),
                        _ => None,
                    })
                    .collect()
            })
            .ok_or((
                "kind.invalid",
                format!("geometry.solids_mm row {k} is whole mm {ROW}"),
            ))?;
        if n.len() == 9 {
            return invalid(format!(
                "geometry.solids_mm row {k} has nine values, a seeded thing's (its tag and abs): a kind's row is {ROW}"
            ));
        }
        let Ok([cx, cz, hx, hz, yaw, y0, y1]) = <[i128; 7]>::try_from(n) else {
            return invalid(format!("geometry.solids_mm row {k} is seven values {ROW}"));
        };
        let row = [cx, cz, hx, hz, yaw, y0, y1];
        if let Some(big) = row.iter().find(|v| v.abs() > i128::from(BOUNDS_MOST_MM)) {
            return Err((
                "kind.too-large",
                format!("geometry.solids_mm row {k}: {big} is over {BOUNDS_MOST_MM} mm"),
            ));
        }
        if hx < 0 || hz < 0 || y0 < 0 || y1 <= y0 {
            return invalid(format!(
                "geometry.solids_mm row {k}: half sizes and heights none below 0, the top above the bottom"
            ));
        }
        // Each is within ±BOUNDS_MOST_MM, so an i64.
        out.push(Value::Array(
            row.iter()
                .map(|v| int(i64::try_from(*v).unwrap_or(0)))
                .collect(),
        ));
    }
    Ok(Value::Array(out))
}

/// A placed thing's slots field (field 13, `[[n, x, y, z, yaw mdeg, capacity, hang drop, width hangs, places...]]` mm, the thing's frame) for a kind of
/// this record, as the import writes a seeded thing's: each slot numbered 1, 2, ... in the record's order (as the kind
/// numbers them), at its `at_mm`, turned `yaw_mdeg` (else 0), holding `most` (else 1). A slot with no `at_mm` gives no
/// point (a hand, a carry). `None` for a record whose slots give no point, so a stand or a bay placed live seats parts
/// at the points one seeded from a world's facts does.
pub fn slots_of(entry: &Json) -> Option<Value> {
    let whole = |v: Option<&Json>| match v {
        Some(Json::Int(n)) => i64::try_from(*n).ok(),
        _ => None,
    };
    let int = |n: i64| match u64::try_from(n) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(n.unsigned_abs() - 1),
    };
    let rows: Vec<Value> = (1i64..)
        .zip(entry.get("slots")?.obj()?)
        .filter_map(|(n, (_, s))| {
            let at = s.get("at_mm")?.arr()?;
            let [x, y, z] = [0, 1, 2].map(|k| whole(at.get(k)));
            let mut r = vec![
                int(n),
                int(x?),
                int(y?),
                int(z?),
                int(whole(s.get("yaw_mdeg")).unwrap_or(0)),
                int(whole(s.get("most")).unwrap_or(1)),
            ];
            // #7748: what hangs in it hangs by its shorter side, the longer of the width and depth it fits hanging down:
            // how far below its place its middle is (half that side, 0 when nothing hangs), and 1 when that side is the
            // width (else 0); then its places, three by three, when it names them (`sim::ground::scene::slot_spot`).
            // Only a slot that admits things: a body's place never carries places or a hang.
            let things = s.get("admits").and_then(Json::str) == Some("thing");
            let hangs = things && matches!(s.get("hang"), Some(Json::Bool(true)));
            let fits = s.get("fits_mm").and_then(Json::arr);
            let side = |k: usize| fits.and_then(|f| whole(f.get(k))).unwrap_or(0);
            let (width, depth) = (side(0), side(2));
            let places = s.get("places_mm").and_then(Json::arr).filter(|_| things);
            if hangs || places.is_some() {
                let down = if hangs { width.max(depth) } else { 0 };
                r.push(int(down / 2));
                r.push(int(i64::from(hangs && width > depth)));
                for p in places.unwrap_or(&[]) {
                    for k in 0..3 {
                        r.push(int(whole(p.arr().and_then(|a| a.get(k)))?));
                    }
                }
            }
            Some(Value::Array(r))
        })
        .collect();
    (!rows.is_empty()).then_some(Value::Array(rows))
}

/// The places of slot `n` (numbered 1, 2, ... in the entry's order, as [`slots_of`] numbers them) of an entry, `[x, y, z]`
/// mm in the thing's frame (#7748): its `places_mm`, one for each thing it admits, else its `at_mm` alone. `None` when
/// the slot names no point. What a slot of several holds stands at these, each at its own, never all at one.
pub fn slot_places(entry: &Json, n: u64) -> Option<Vec<[i64; 3]>> {
    let whole = |v: Option<&Json>| match v {
        Some(Json::Int(k)) => i64::try_from(*k).ok(),
        _ => None,
    };
    let point = |v: &Json| {
        let a = v.arr()?;
        (a.len() == 3).then_some(())?;
        Some([whole(a.first())?, whole(a.get(1))?, whole(a.get(2))?])
    };
    let (_, s) = entry
        .get("slots")?
        .obj()?
        .get(usize::try_from(n.checked_sub(1)?).ok()?)?;
    match s.get("places_mm").and_then(Json::arr) {
        Some(rows) => rows.iter().map(point).collect(),
        None => Some(vec![point(s.get("at_mm")?)?]),
    }
}

/// Whether what slot `n` of an entry holds hangs from its place (#7748, `hang`): a cloth on a line, its top edge there.
pub fn slot_hangs(entry: &Json, n: u64) -> bool {
    entry
        .get("slots")
        .and_then(Json::obj)
        .and_then(|o| o.get(usize::try_from(n.checked_sub(1)?).ok()?))
        .is_some_and(|(_, s)| matches!(s.get("hang"), Some(Json::Bool(true))))
}

/// The solids each creator kind gives what is placed of it ([`solids_of`]), by full name: kinds with none left out.
pub fn solids_in(tree: &Tree) -> BTreeMap<String, Value> {
    nodes(tree)
        .into_iter()
        .filter_map(|(_, full, bytes)| {
            let d = stored(&full, &bytes)?;
            Some((full, solids_of(&d.entry)?))
        })
        .collect()
}

/// The full name a `souls:kind` node's fields name, if they name one.
pub fn named(fields: &BTreeMap<u64, Value>) -> Option<&str> {
    match fields.get(&NAME) {
        Some(Value::Text(n)) => Some(n.as_str()),
        _ => None,
    }
}

/// Every `souls:kind` node at the root: its id, the full name and the bytes it holds.
pub fn nodes(tree: &Tree) -> Vec<(crate::ids::Id, String, Vec<u8>)> {
    let root = tree.root();
    let Some(cs) = tree.children(root) else {
        return Vec::new();
    };
    cs.iter()
        .filter_map(|h| tree.node(*h))
        .filter(|n| is_definition(n.kind().as_str()))
        .filter_map(|n| {
            let full = named(n.fields())?.to_owned();
            let bytes = match n.fields().get(&ENTRY) {
                Some(Value::Bytes(b)) => b.clone(),
                _ => return None,
            };
            Some((n.id(), full, bytes))
        })
        .collect()
}

/// Whether a `souls:kind` node at the root defines `full` (or it is `souls:kind` itself): what a replica asks when a
/// create names a kind its header does not pin. Reads the root's children only.
pub fn defines(tree: &Tree, full: &Name) -> bool {
    if is_definition(full.as_str()) {
        return true;
    }
    let root = tree.root();
    tree.children(root).is_some_and(|cs| {
        cs.iter()
            .filter_map(|h| tree.node(*h))
            .any(|n| is_definition(n.kind().as_str()) && named(n.fields()) == Some(full.as_str()))
    })
}

/// The definition a `souls:kind` node at the root of `tree` holds for `full`, by the loader; `None` for any other.
/// Reads the root's children and the one record that names it.
pub fn defined_named(tree: &Tree, full: &str) -> Option<Arc<Defined>> {
    let root = tree.root();
    let n = tree
        .children(root)?
        .iter()
        .filter_map(|h| tree.node(*h))
        .find(|n| is_definition(n.kind().as_str()) && named(n.fields()) == Some(full))?;
    let Some(Value::Bytes(b)) = n.fields().get(&ENTRY) else {
        return None;
    };
    stored(full, b)
}

/// The rules of `full`, a kind defined in `tree` (or `souls:kind` itself), by the loader; `None` for any other.
pub fn kind_named(tree: &Tree, full: &str) -> Option<Kind> {
    if is_definition(full) {
        return Some(kind().1.clone());
    }
    defined_named(tree, full).map(|d| d.kind.clone())
}

/// The record (`souls-entry/1`, forms included) of `full`, a kind defined in `tree`: what the form runner reads for a
/// thing of a creator's kind, as it reads a content entry for a boot kind (#3697 gap 2).
pub fn entry_named(tree: &Tree, full: &str) -> Option<Json> {
    defined_named(tree, full).map(|d| d.entry.clone())
}

/// The loader: the kinds a world's `souls:kind` nodes define, with `souls:kind` itself, by full name. A node whose
/// record no longer reads (it never should: each was checked when committed) is left out.
pub fn kinds_in(tree: &Tree) -> BTreeMap<String, Kind> {
    let mut out = BTreeMap::from([kind().clone()]);
    for (_, full, bytes) in nodes(tree) {
        if let Some(d) = stored(&full, &bytes) {
            out.insert(full, d.kind.clone());
        }
    }
    out
}

/// The namespaces of a set of full kind names.
pub fn namespaces<'a>(names: impl Iterator<Item = &'a str>) -> std::collections::BTreeSet<String> {
    names
        .filter_map(|n| plain(n).split_once(':').map(|(ns, _)| ns.to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solids(text: &str) -> Result<Value, Why> {
        own_solids(&json::parse(text).unwrap())
    }

    /// A creator's record with `solids_mm` as given, through [`read`].
    fn record(solids_mm: &str) -> Result<Defined, Why> {
        let text = format!(
            r#"{{"format": "souls-entry/1", "kind": "yard:frame", "owner": "thing",
                "geometry": {{"bounds_mm": [1219, 2438, 76], "solids_mm": {solids_mm}}}}}"#
        );
        read(text.as_bytes(), &|_| false)
    }

    #[test]
    fn a_kinds_own_solids_are_field_12s_rows() {
        let rows = solids("[[-572, 0, 38, 38, 0, 0, 2438], [572, 0, 38, 38, 0, 0, 2438]]").unwrap();
        let u = Value::Uint;
        assert_eq!(
            rows,
            Value::Array(vec![
                Value::Array(vec![
                    Value::Nint(571),
                    u(0),
                    u(38),
                    u(38),
                    u(0),
                    u(0),
                    u(2438)
                ]),
                Value::Array(vec![u(572), u(0), u(38), u(38), u(0), u(0), u(2438)]),
            ])
        );
        // The current entry adds the full-height web to those same two posts.
        let Value::Array(mut expected) = rows else {
            panic!()
        };
        expected.push(Value::Array(vec![
            u(0),
            u(0),
            u(534),
            u(19),
            u(0),
            u(0),
            u(2438),
        ]));
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../content/kinds/construction/rack_upright.json"
        );
        let entry = json::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(solids_of(&entry), Some(Value::Array(expected)));
        assert!(record("[[-572, 0, 38, 38, 0, 0, 2438], [572, 0, 38, 38, 0, 0, 2438]]").is_ok());
    }

    /// #8371: a creator's kind says what it is as ground cover as a boot kind's entry does, checked the same way;
    /// saying it is part of the record, so a new revision.
    #[test]
    fn a_creators_kind_says_it_is_ground_cover() {
        let with = |ground: &str| {
            let text = format!(
                r#"{{"format": "souls-entry/1", "kind": "yard:prairie", "owner": "thing",
                    "geometry": {{"bounds_mm": [10000, 600, 10000]}}{ground}}}"#
            );
            read(text.as_bytes(), &|_| false)
        };
        let plain = with("").unwrap();
        assert_eq!(plain.cover, None);
        let cover = with(r#", "ground": {"cover": "plants", "palettes": ["meadow"]}"#).unwrap();
        assert_eq!(
            cover.cover,
            Some(crate::world_model::Cover {
                cover: "plants".into(),
                palettes: vec!["meadow".into()]
            })
        );
        assert_ne!(cover.full, plain.full, "a new revision");
        assert_eq!(cover.kind, plain.kind, "its rules are the same");
        for bad in [
            r#", "ground": {"cover": "water"}"#,
            r#", "ground": {"cover": "ground", "palettes": ["Sand"]}"#,
            r#", "ground": {"cover": "ground", "palettes": []}"#,
            r#", "ground": "plants""#,
        ] {
            assert_eq!(with(bad).unwrap_err().0, "kind.invalid", "{bad}");
        }
    }

    /// #7748 (review): the engine's definition check refuses what the entry check does: a thing slot of several at one
    /// point (`kind.slot-one-point`), places on a body's place or not one each (`kind.slot-places`), and a hang on a
    /// body's place or with no size (`kind.slot-hang`); a body's place never gets places or a hang in its row.
    #[test]
    fn a_creators_slot_of_several_names_its_places_and_only_a_thing_slot_hangs() {
        let kind = |slot: &str| {
            format!(
                r#"{{"format": "souls-entry/1", "kind": "yard:rail", "owner": "thing", "geometry": {{"bounds_mm": [1200, 1000, 600]}}, "slots": {{"s": {slot}}}}}"#
            )
        };
        let named = |slot: &str| {
            read_new(kind(slot).as_bytes(), &|_| false)
                .err()
                .map(|e| e.0)
        };
        let thing =
            r#"{"admits": "thing", "most": 2, "at_mm": [0, 900, 0], "fits_mm": [400, 400, 300]"#;
        assert_eq!(named(&format!(r#"{thing}}}"#)), Some("kind.slot-one-point"));
        // A stored record is read as it stands: the rules bind a new definition only.
        assert!(read(kind(&format!(r#"{thing}}}"#)).as_bytes(), &|_| false).is_ok());
        assert_eq!(
            named(&format!(
                r#"{thing}, "places_mm": [[-200, 900, 0], [-200, 900, 0]]}}"#
            )),
            Some("kind.slot-places")
        );
        assert_eq!(
            named(&format!(r#"{thing}, "places_mm": [[-200, 900, 0]]}}"#)),
            Some("kind.slot-places")
        );
        let good =
            format!(r#"{thing}, "hang": true, "places_mm": [[-200, 900, 0], [200, 900, 0]]}}"#);
        assert_eq!(named(&good), None);
        let body_place =
            r#"{"admits": "body", "most": 1, "at_mm": [0, 450, 0], "fits_mm": [500, 400, 500]"#;
        assert_eq!(
            named(&format!(r#"{body_place}, "hang": true}}"#)),
            Some("kind.slot-hang")
        );
        assert_eq!(
            named(&format!(r#"{body_place}, "places_mm": [[200, 450, 0]]}}"#)),
            Some("kind.slot-places")
        );
        assert_eq!(
            named(r#"{"admits": "thing", "most": 1, "at_mm": [0, 900, 0], "hang": true}"#),
            Some("kind.slot-hang")
        );
        // A body's place written with either still gets a six-value row (the record read as it stands, not checked).
        let raw = json::parse(&kind(&format!(
            r#"{body_place}, "hang": true, "places_mm": [[200, 450, 0]]}}"#
        )))
        .unwrap();
        let rows = slots_of(&raw).unwrap();
        let Value::Array(rows) = rows else { panic!() };
        assert!(
            matches!(&rows[0], Value::Array(r) if r.len() == 6),
            "{rows:?}"
        );
    }

    /// #7748: a slot that admits n things gives n distinct places, on a line (a laundry line, which hangs what it holds)
    /// and on a slot that is not one (a shop shelf's); a slot of one gives its point alone.
    #[test]
    fn a_slot_of_n_things_gives_n_distinct_places() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../content/kinds");
        let read_ =
            |p: &str| json::parse(&std::fs::read_to_string(format!("{dir}/{p}")).unwrap()).unwrap();
        for (file, slot, n, hangs) in [
            ("fibre/laundry_line.json", 1, 3, true),
            ("storage/shop_shelving.json", 2, 8, false),
        ] {
            let entry = read_(file);
            let places = slot_places(&entry, slot).unwrap();
            let apart: std::collections::BTreeSet<_> = places.iter().collect();
            assert_eq!((places.len(), apart.len()), (n, n), "{file}");
            assert_eq!(slot_hangs(&entry, slot), hangs, "{file}");
        }
        let one = json::parse(
            r#"{"slots": {"spot": {"admits": "body", "most": 1, "at_mm": [0, 450, 0]}}}"#,
        )
        .unwrap();
        assert_eq!(slot_places(&one, 1), Some(vec![[0, 450, 0]]));
        assert_eq!(slot_places(&one, 2), None);
    }

    /// #7307: an activity written as a short file (`tools/entry/activity.mjs`, first key `from`) is defined as it is
    /// written, in the creator's own namespace: its roles and how-tos with it, and its meaning the loader's.
    #[test]
    fn an_activity_from_a_short_file_is_defined_with_its_roles() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../content/kinds");
        let mut read_ = 0;
        for group in std::fs::read_dir(dir).unwrap() {
            for f in std::fs::read_dir(group.unwrap().path())
                .into_iter()
                .flatten()
            {
                let path = f.unwrap().path();
                if path.extension().is_none_or(|x| x != "json") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                if !text.starts_with("{\n  \"from\": ") {
                    continue;
                }
                let mut entry = json::parse(&text).unwrap();
                let Json::Obj(o) = &mut entry else { panic!() };
                for (k, v) in o.iter_mut() {
                    if k == "kind" {
                        let name = v.str().unwrap().split_once(':').unwrap().1.to_owned();
                        *v = Json::s(&format!("yard:{name}"));
                    }
                }
                // A written entry may stand a body off the thing, which a creator's place may not (#6877): refused by
                // that rule alone, never for a section.
                let d = match read(entry.to_json().as_bytes(), &|_| false) {
                    Ok(d) => d,
                    Err(("kind.place-outside", _)) => continue,
                    Err(e) => panic!("{}: {e:?}", path.display()),
                };
                assert!(d.entry.get("roles").is_some() && d.entry.get("from").is_some());
                read_ += 1;
            }
        }
        assert!(read_ >= 3, "the short files' entries: {read_}");
        let unknown =
            r#"{"format": "souls-entry/1", "kind": "yard:x", "owner": "thing", "stock": {}}"#;
        assert_eq!(
            read(unknown.as_bytes(), &|_| false).err().map(|e| e.0),
            Some("kind.invalid"),
            "a section a creator's kind cannot hold is still refused"
        );
    }

    /// souls#7921: a role's `turn` is a state field and its value, as a part's `while`, or an enum field one of whose
    /// values is the role's name; anything else is refused by its path.
    #[test]
    fn a_roles_turn_is_a_field_and_a_value() {
        let board = |turn: &str| {
            format!(
                r#"{{"format": "souls-entry/1", "kind": "yard:board", "owner": "thing",
                    "state": {{"side": {{"n": 28, "type": "enum", "values": ["north", "south"], "default": "north", "audience": {{"rule": "everyone"}}}},
                               "lit": {{"n": 29, "type": "bool", "default": false, "audience": {{"rule": "everyone"}}}}}},
                    "links": {{"north": {{"n": 1, "from": "soul", "most": 1}}, "south": {{"n": 2, "from": "soul", "most": 1}}}},
                    "geometry": {{"bounds_mm": [1000, 800, 1000]}},
                    "forms": {{"wave": {{"who": "anyone", "starts": "act", "needs": [], "steps": [], "effects": []}}}},
                    "roles": {{"north": {{"need": "required", "turn": {turn}, "places": {{"in": "here", "within_mm": 1500}}}},
                              "south": {{"need": "required", "places": {{"in": "here", "within_mm": 1500}}}}}}}}"#
            )
        };
        for good in [
            r#"{"field": "side", "is": "north"}"#,
            r#"{"field": "side"}"#,
            r#"{"field": "lit", "is": true}"#,
        ] {
            let r = read(board(good).as_bytes(), &|_| false);
            assert!(r.is_ok(), "{good}: {:?}", r.err());
        }
        for (turn, path) in [
            (r#""side""#, "roles.north.turn"),
            (r#"{"field": "side", "is": "east"}"#, "roles.north.turn.is"),
            (r#"{"field": "lit"}"#, "roles.north.turn.is"),
            (
                r#"{"field": "colour", "is": "north"}"#,
                "roles.north.turn.field",
            ),
            (
                r#"{"field": "side", "is": "north", "when": 1}"#,
                "roles.north.turn.when",
            ),
        ] {
            let why = read(board(turn).as_bytes(), &|_| false)
                .err()
                .map(|(n, why)| (n, why.split(':').next().unwrap_or("").to_owned()));
            assert_eq!(why, Some(("kind.invalid", path.to_owned())), "{turn}");
        }
    }

    /// souls#7922: a role's `leads` names the kind's other roles it leads; anything else is refused by its path.
    #[test]
    fn a_role_leads_other_roles_by_name() {
        let floor = |leads: &str| {
            format!(
                r#"{{"format": "souls-entry/1", "kind": "yard:floor", "owner": "thing",
                    "links": {{"caller": {{"n": 1, "from": "body", "most": 1}}, "walker": {{"n": 2, "from": "body", "most": 4}}}},
                    "geometry": {{"bounds_mm": [1000, 800, 1000]}},
                    "forms": {{"wave": {{"who": "anyone", "starts": "act", "needs": [], "steps": [], "effects": []}}}},
                    "roles": {{"caller": {{"need": "required", "leads": {leads}, "places": {{"in": "here", "within_mm": 1500}}}},
                              "walker": {{"need": "optional", "places": {{"in": "here", "within_mm": 1500}}}},
                              "now": {{"floor": "caller"}}}}}}"#
            )
        };
        let r = read(floor(r#"["walker"]"#).as_bytes(), &|_| false);
        assert!(r.is_ok(), "{:?}", r.err());
        for (leads, path) in [
            (r#""walker""#, "roles.caller.leads"),
            ("[]", "roles.caller.leads"),
            (r#"["caller"]"#, "roles.caller.leads.0"),
            (r#"["now"]"#, "roles.caller.leads.0"),
            (r#"["dancer"]"#, "roles.caller.leads.0"),
            (r#"["walker", "walker"]"#, "roles.caller.leads.1"),
        ] {
            let why = read(floor(leads).as_bytes(), &|_| false)
                .err()
                .map(|(n, why)| (n, why.split(':').next().unwrap_or("").to_owned()));
            assert_eq!(why, Some(("kind.invalid", path.to_owned())), "{leads}");
        }
    }

    /// #7307: a record's `from`, `roles` and `howtos` are checked by the format's rules, each fault named by its path.
    #[test]
    fn an_activitys_sections_are_checked_by_path() {
        let toast = |roles: &str, more: &str| {
            format!(
                r#"{{"format": "souls-entry/1", "kind": "yard:toast", "owner": "thing",
                    "links": {{"host": {{"n": 1, "from": "body", "most": 1}}, "guest": {{"n": 2, "from": "body", "most": 2}}}},
                    "slots": {{"head": {{"admits": "body", "most": 1, "at_mm": [0, 0, -900]}}}},
                    "geometry": {{"bounds_mm": [3000, 100, 3000]}},
                    "forms": {{"wave": {{"who": "anyone", "starts": "act", "needs": [], "steps": [], "effects": []}}}},
                    "text": {{"how": "wave"}},
                    "roles": {roles}{more}}}"#
            )
        };
        let good = r#"{"host": {"need": "required", "places": {"in": "this", "slots": ["head"]}},
            "guest": {"need": "optional", "places": {"in": "here", "within_mm": 3000}}, "lasts_s": 90}"#;
        assert!(
            read(toast(good, "").as_bytes(), &|_| false).is_ok(),
            "{:?}",
            read(toast(good, "").as_bytes(), &|_| false).err()
        );
        let refused = |text: String| {
            read(text.as_bytes(), &|_| false)
                .err()
                .map(|(n, why)| (n, why.split(':').next().unwrap_or("").to_owned()))
        };
        let why = |path: &str| Some(("kind.invalid", path.to_owned()));
        for (roles, path) in [
            (r#"[]"#, "roles"),
            (
                r#"{"cook": {"need": "required", "places": {"in": "here", "within_mm": 1}}}"#,
                "roles.cook",
            ),
            (
                r#"{"host": {"need": "always", "places": {"in": "this", "slots": ["head"]}}}"#,
                "roles.host.need",
            ),
            (
                r#"{"host": {"need": "required", "colour": 1, "places": {"in": "this", "slots": ["head"]}}}"#,
                "roles.host.colour",
            ),
            (
                r#"{"host": {"need": "required", "least": 2, "places": {"in": "this", "slots": ["head"]}}}"#,
                "roles.host.least",
            ),
            (
                r#"{"host": {"need": "required", "places": {"in": "this", "slots": ["tail"]}}}"#,
                "roles.host.places.slots.0",
            ),
            (
                r#"{"host": {"need": "required", "places": {"in": "there"}}}"#,
                "roles.host.places.in",
            ),
            (
                r#"{"guest": {"need": "optional", "places": {"in": "here", "within_mm": 0}}}"#,
                "roles.guest.places.within_mm",
            ),
            (
                r#"{"guest": {"need": "optional", "places": {"in": "here", "within_mm": 9, "shape": "star"}}}"#,
                "roles.guest.places.shape",
            ),
            (
                r#"{"guest": {"need": "optional", "move": "Wave!", "places": {"in": "here", "within_mm": 9}}}"#,
                "roles.guest.move",
            ),
            (
                r#"{"guest": {"need": "optional", "part": {"act": "sip", "while": {"field": "lit", "is": 1}}, "places": {"in": "here", "within_mm": 9}}}"#,
                "roles.guest.part.while.field",
            ),
            (r#"{"lasts_s": 0}"#, "roles.lasts_s"),
            (r#"{"now": {"floor": "nobody"}}"#, "roles.now.floor"),
            (
                r#"{"Host": {"need": "required", "places": {"in": "this", "slots": ["head"]}}}"#,
                "roles.Host",
            ),
        ] {
            assert_eq!(refused(toast(roles, "")), why(path), "{roles}");
        }
        assert_eq!(
            refused(toast(good, r#", "from": "somewhere/x.json""#)),
            why("from")
        );
        assert!(
            read(
                toast(good, r#", "from": "content/activities/toast.json""#).as_bytes(),
                &|_| false
            )
            .is_ok()
        );
        for (howtos, path) in [
            (
                r#"{"Wave Now!": {"text": "how", "steps": [{"form": "wave"}]}}"#,
                "howtos.Wave Now!",
            ),
            (
                r#"{"wave": {"text": "gone", "steps": [{"form": "wave"}]}}"#,
                "howtos.wave.text",
            ),
            (
                r#"{"wave": {"text": "how", "steps": []}}"#,
                "howtos.wave.steps",
            ),
            (
                r#"{"wave": {"text": "how", "steps": [{"form": "bow"}]}}"#,
                "howtos.wave.steps.0.form",
            ),
        ] {
            assert_eq!(
                refused(toast(good, &format!(r#", "howtos": {howtos}"#))),
                why(path),
                "{howtos}"
            );
        }
        assert!(
            read(
                toast(
                    good,
                    r#", "howtos": {"wave": {"text": "how", "steps": [{"form": "wave"}]}}"#
                )
                .as_bytes(),
                &|_| false
            )
            .is_ok()
        );
        // Every written entry the format's checker passes passes these rules too.
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../content/kinds");
        let mut seen = 0;
        for group in std::fs::read_dir(dir).unwrap() {
            for f in std::fs::read_dir(group.unwrap().path())
                .into_iter()
                .flatten()
            {
                let path = f.unwrap().path();
                if path.extension().is_none_or(|x| x != "json") {
                    continue;
                }
                let entry = json::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
                if entry.get("roles").is_some() || entry.get("howtos").is_some() {
                    activity_checked(&entry)
                        .unwrap_or_else(|e| panic!("{}: {e:?}", path.display()));
                    seen += 1;
                }
            }
        }
        assert!(seen > 10, "{seen}");
    }

    #[test]
    fn a_state_field_numbered_like_a_catalog_field_is_reserved() {
        for n in [109, 110] {
            let text = format!(
                r#"{{"format": "souls-entry/1", "kind": "yard:tag", "owner": "thing",
                    "state": {{"hue": {{"n": {n}, "type": "int", "default": 0}}}}}}"#
            );
            assert_eq!(
                read(text.as_bytes(), &|_| false).err().map(|e| e.0),
                Some("kind.field-reserved"),
                "{n}"
            );
        }
    }

    #[test]
    fn a_value_past_a_kilometre_is_too_large() {
        for row in [
            "[[1000001, 0, 1, 1, 0, 0, 1]]",
            "[[-1000001, 0, 1, 1, 0, 0, 1]]",
            "[[0, 0, 1, 1, 0, 0, 1000001]]",
        ] {
            assert_eq!(solids(row).unwrap_err().0, "kind.too-large", "{row}");
            assert_eq!(
                record(row).err().map(|e| e.0),
                Some("kind.too-large"),
                "{row}"
            );
        }
        assert!(
            solids("[[1000000, 0, 1, 1, 0, 0, 1000000]]").is_ok(),
            "a kilometre is the most"
        );
    }

    #[test]
    fn a_list_not_of_rows_is_refused_not_the_box() {
        for bad in [
            "7",
            "[]",
            "[7]",
            "[[0, 0, 1, 1, 0, 0]]",
            "[[0, 0, 1, 1, 0, 0, \"tall\"]]",
            "[[0, 0, -1, 1, 0, 0, 10]]",
            "[[0, 0, 1, 1, 0, -1, 10]]",
            "[[0, 0, 1, 1, 0, 10, 10]]",
        ] {
            assert_eq!(solids(bad).unwrap_err().0, "kind.invalid", "{bad}");
            assert_eq!(
                record(bad).err().map(|e| e.0),
                Some("kind.invalid"),
                "{bad}"
            );
        }
        // A seeded thing's nine (the import's tag and abs) are named, not read as seven.
        let nine = solids("[[-572, 0, 38, 38, 0, 0, 2438, 0, 0]]").unwrap_err();
        assert_eq!(nine.0, "kind.invalid");
        assert!(nine.1.contains("nine values"), "{}", nine.1);
        // A content entry with such a list gives no solids, not the bounds' box.
        let entry = json::parse(
            r#"{"geometry": {"bounds_mm": [1219, 2438, 76], "solids_mm": [[0, 0, 1]]}}"#,
        )
        .unwrap();
        assert_eq!(solids_of(&entry), None);
    }

    /// #6877: a creator's place for a body lies on its thing and every length of it is bounded, or the record is refused by name.
    #[test]
    fn a_creators_body_place_lies_within_its_bounds_and_its_lengths_are_bounded() {
        let place = |bounds: &str, at: &str, front: &str, more: &str| {
            let text = format!(
                r#"{{"format": "souls-entry/1", "kind": "yard:perch", "owner": "thing", {bounds}
                    "points": {{"front": {{"role": "stand", "at_mm": {front}}}}},
                    "slots": {{"rest": {{"admits": "body", "posture": "sit", "most": 1, "at_mm": {at},
                                         "stand": "front"{more}}}}}}}"#
            );
            read(text.as_bytes(), &|_| false)
                .map(|_| ())
                .map_err(|e| e.0)
        };
        let b = r#""geometry": {"bounds_mm": [440, 900, 440]},"#;
        assert_eq!(place(b, "[0, 450, 10]", "[0, 0, 500]", ""), Ok(()));
        // At the edge of the box, and its top: taken. The stand point is off the thing, as a chair's is.
        assert_eq!(place(b, "[220, 900, -220]", "[0, 0, 500]", ""), Ok(()));
        for (at, why) in [
            ("[221, 450, 0]", "past x"),
            ("[0, 450, -221]", "past z"),
            ("[0, 901, 0]", "above the top"),
            ("[0, -1, 0]", "below the foot"),
        ] {
            assert_eq!(
                place(b, at, "[0, 0, 500]", ""),
                Err("kind.place-outside"),
                "{why}"
            );
        }
        assert_eq!(
            place("", "[0, 450, 10]", "[0, 0, 500]", ""),
            Err("kind.place-outside"),
            "no bounds"
        );
        // A length past a kilometre, anywhere the world reads one, never reaches its µm arithmetic.
        for (at, front, more) in [
            ("[9223372036854775807, 450, 0]", "[0, 0, 500]", ""),
            ("[0, 450, 0]", "[0, 0, -9223372036854775807]", ""),
            (
                "[0, 450, 0]",
                "[0, 0, 500]",
                r#", "apart_mm": 9223372036854775807"#,
            ),
            (
                "[0, 450, 0]",
                "[0, 0, 500]",
                r#", "fits_mm": [1000001, 10, 10]"#,
            ),
        ] {
            assert_eq!(
                place(b, at, front, more),
                Err("kind.too-large"),
                "{at} {front} {more}"
            );
        }
        // The space a slot's other bodies take lies on the thing too: centred on its point, within the bounds.
        assert_eq!(
            place(
                b,
                "[0, 450, 0]",
                "[0, 0, 500]",
                r#", "fits_mm": [440, 10, 440]"#
            ),
            Ok(())
        );
        for (at, fits) in [
            ("[0, 450, 0]", "[441, 10, 100]"),
            ("[0, 450, 0]", "[100, 10, 441]"),
            ("[100, 450, 0]", "[300, 10, 100]"),
            ("[0, 450, 0]", "[1000000, 10, 1000000]"),
        ] {
            assert_eq!(
                place(b, at, "[0, 0, 500]", &format!(r#", "fits_mm": {fits}"#)),
                Err("kind.place-outside"),
                "{at} {fits}"
            );
        }
        // Boarded from at most 4 m off; farther is refused by name, never searched.
        assert_eq!(
            place(b, "[0, 450, 0]", "[0, 0, 500]", r#", "board_mm": 4000"#),
            Ok(())
        );
        for board in ["4001", "1000000", "-1"] {
            assert_eq!(
                place(
                    b,
                    "[0, 450, 0]",
                    "[0, 0, 500]",
                    &format!(r#", "board_mm": {board}"#)
                ),
                Err("kind.board-too-far"),
                "{board}"
            );
        }
        assert_eq!(
            place(b, "[0, 450, 0]", "[0, 0, 500]", r#", "board_mm": 1000001"#),
            Err("kind.too-large")
        );
        assert_eq!(
            place(b, "[0, 450]", "[0, 0, 500]", ""),
            Err("kind.invalid"),
            "a point is three numbers"
        );
    }

    /// #7373: a place's line of holds lies on its thing and rises from the floor to the place hold by hold, each step
    /// at most [`HOLD_STEP_MOST_MM`]; or the record is refused by name.
    #[test]
    fn a_places_line_of_holds_rises_hold_by_hold_on_its_thing() {
        let place = |holds: &str| {
            let text = format!(
                r#"{{"format": "souls-entry/1", "kind": "yard:steps", "owner": "thing",
                    "geometry": {{"bounds_mm": [600, 2000, 900]}},
                    "points": {{"foot": {{"role": "stand", "at_mm": [0, 0, 700]}}}},
                    "slots": {{"top": {{"admits": "body", "posture": "sit", "at_mm": [0, 1550, 0],
                                        "stand": "foot", "holds_mm": {holds}}}}}}}"#
            );
            read(text.as_bytes(), &|_| false)
                .map(|_| ())
                .map_err(|e| e.0)
        };
        assert_eq!(
            place("[[0, 350, 290], [0, 750, 215], [0, 1150, 145]]"),
            Ok(())
        );
        for (holds, why) in [
            ("[]", "no holds"),
            ("[[0, 650, 290], [0, 1150, 145]]", "a first step of 650 mm"),
            (
                "[[0, 350, 290], [0, 750, 215]]",
                "800 mm from the top hold to the place",
            ),
            (
                "[[0, 350, 290], [0, 350, 215], [0, 1150, 145]]",
                "two holds level",
            ),
            (
                "[[0, 0, 290], [0, 500, 215], [0, 1000, 145]]",
                "a hold on the floor",
            ),
            (
                "[[0, 350, 290], [0, 750, 451], [0, 1150, 145]]",
                "past the bounds",
            ),
        ] {
            assert_eq!(place(holds), Err("kind.holds-not-a-line"), "{why}");
        }
        assert_eq!(
            place("[[0, 350]]"),
            Err("kind.invalid"),
            "a hold is three numbers"
        );
    }

    /// #7525: a line may name grips, points only the hands hold, on its thing and clear of the line the feet take; one
    /// in the body's path, off the thing, or on a place with no holds is refused by name. A bunk's upper berth, its
    /// ladder at the berth's foot and a guard rail along the berth's edge: no ladder's own rails.
    #[test]
    fn a_lines_grips_lie_on_its_thing_clear_of_the_feet() {
        let bunk = |holds: &str, grips: &str| {
            let text = format!(
                r#"{{"format": "souls-entry/1", "kind": "yard:bunk", "owner": "thing",
                    "geometry": {{"bounds_mm": [900, 2000, 2000]}},
                    "points": {{"foot": {{"role": "stand", "at_mm": [0, 0, 850]}}}},
                    "slots": {{"berth": {{"admits": "body", "posture": "lie", "at_mm": [0, 1430, 0],
                                          "stand": "foot"{holds}{grips}}}}}}}"#
            );
            read(text.as_bytes(), &|_| false)
                .map(|_| ())
                .map_err(|e| e.0)
        };
        let rungs = r#", "holds_mm": [[0, 300, 400], [0, 700, 400], [0, 1100, 400]]"#;
        // the guard rail at the berth's edge over the ladder, 300 mm over the mattress
        assert_eq!(bunk(rungs, r#", "grips_mm": [[0, 1730, 150]]"#), Ok(()));
        // along the edge, 800 mm across from the rungs it is held from: out of an arm's reach
        assert_eq!(
            bunk(rungs, r#", "grips_mm": [[0, 1730, -400]]"#),
            Err("kind.grip-out-of-reach")
        );
        // 500 mm across from the top rung, the most a hand reaches; 501, refused
        assert_eq!(bunk(rungs, r#", "grips_mm": [[0, 1730, 900]]"#), Ok(()));
        assert_eq!(
            bunk(rungs, r#", "grips_mm": [[0, 1730, 901]]"#),
            Err("kind.grip-out-of-reach")
        );
        // the review's loft: a back rail in reach from the place only, which the entry accepts and the engine takes
        // only from the place (sim `a_grip_far_across_from_the_feet_is_not_taken_until_it_is_in_reach`)
        let loft = r#"{"format": "souls-entry/1", "kind": "yard:loft", "owner": "thing",
            "geometry": {"bounds_mm": [1000, 2800, 2000]},
            "points": {"foot": {"role": "stand", "at_mm": [0, 0, 900]}},
            "slots": {"top": {"admits": "body", "posture": "stand", "at_mm": [0, 1500, 100], "stand": "foot",
                              "holds_mm": [[0, 400, 600], [0, 800, 600], [0, 1200, 600]],
                              "grips_mm": [[0, 2500, -400]]}}}"#;
        assert_eq!(
            read(loft.as_bytes(), &|_| false)
                .map(|_| ())
                .map_err(|e| e.0),
            Ok(())
        );
        assert_eq!(bunk(rungs, ""), Ok(()), "no grips: as before");
        for (grips, why) in [
            ("[[0, 1100, 400]]", "on a rung"),
            ("[[0, 900, 400]]", "between two rungs"),
            ("[[80, 1430, 0]]", "beside the place"),
            ("[[0, 100, 700]]", "on the way from the stand point"),
            ("[[0, 2100, 0]]", "above the bounds"),
            ("[[0, 1730, 1001]]", "past the bounds"),
        ] {
            assert_eq!(
                bunk(rungs, &format!(r#", "grips_mm": {grips}"#)),
                Err("kind.grip-in-path"),
                "{why}"
            );
        }
        assert_eq!(
            bunk("", r#", "grips_mm": [[0, 1730, 150]]"#),
            Err("kind.holds-not-a-line"),
            "grips with no holds"
        );
        assert_eq!(
            bunk(rungs, r#", "grips_mm": [[0, 1730]]"#),
            Err("kind.invalid"),
            "a grip is three numbers"
        );
    }
}
