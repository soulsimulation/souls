//! A `souls-entry/1` file (`content/kinds`, `docs/soul-actions/entry-format.md`) as the numbered kind K3 loads
//! (Engine v2 B17, #3338). The entry names its sections and parts; K3's text numbers them. This writes the sections
//! K3 reads, and the ones beside them that a part needs to be named by its meaning:
//!
//! - **1** kind, **2** owner;
//! - **3** state, numbered by each field's `n`: `{1: name, 2: type, 3: default, 4: audience rule}` (5: an enum's values;
//!   6, 7, 8: an amount's unit, min and max; 9: a list's most records or a text's most bytes; 10: a list's record
//!   fields, `{1: name, 2: type, 5: values}`);
//! - **4** links, numbered by each type's `n`: `{1: name, 2: from, 3: most, 4: most_per}`;
//! - **5** points, numbered 1, 2, ... in the file's order: `{1: name, 2: at_mm, 3: role, 4: yaw_mdeg}`, and for a
//!   `joint` (a connector) `5: connector kind, 6: the kind it mates with`; a grip may declare
//!   `7: hand_offsets_mm`, two centered local vectors for its lying hand contacts; a point on a moving part names it,
//!   `8: part` (#8300);
//! - **6** slots, numbered 1, 2, ... in the file's order: `{1: what it admits, 2: at_mm, 3: name, 4?: approach_mdeg}` (0 omitted, 180000 the reverse lay approach);
//! - **7** geometry `{1: bounds_mm, 2: front, 3: solids_mm, 4: floors, 5: stairs, 6: ladders, 7: under, 8: parts}` (E4: `"none"`
//!   for a thing with no front; 3, its own walk boxes, [`super::defined::solids_of`]; 4 to 6, what it is walked on and
//!   up, [`super::ways`]; 7, `"open"` for a thing given no box under its slots, [`super::defined::under_open`], left
//!   out for `"boxed"`, the default, so a kind that says nothing keeps its hash), **18** motion `{1: how}`, **19** loose `{1: 1}` (ever) or `{2: us}`;
//! - **11** children, each named child as `{1: kind, 2: most}`, in the file's order (B19: a frame admits its crew's
//!   activity as it holds it); `most`, how many such children at most, is part of the meaning, so the kind's hash
//!   covers it, and a child with none is refused (`entry-value`), as the format bounds every child.
//!
//! A `closed` section (9, `{"audience": rule, "fields": [...]}`, the format's section 9) is read for its audience: the
//! state fields it names, which declare no audience of their own, take the section's (#6968), so every reader of an
//! entry gets the same kind. The section itself is the view tier's rule and is in no section here.
//!
//! Any other meaning section (forms, areas, ...) is refused by name, `entry-section-not-read`, rather than
//! dropped: a kind named without it would be named by less than its meaning. Sections 20 and up (looks, text, card,
//! howtos, and a building kind's rooms, 24, which a place of it is given in its own edit) sit beside the meaning and
//! are left out, as is `from`, the short file a written entry was expanded from (`tools/entry/activity.mjs`): a comment,
//! in no section and no hash.

use crate::rules::json::{Value, parse};

/// The diagnostic-notation text of the numbered kind for this entry's JSON text, for [`super::Kinds::load`].
pub fn entry_to_kind(json: &str) -> Result<String, String> {
    let e = parse(json)?;
    if e.get("format").and_then(Value::str) != Some("souls-entry/1") {
        return Err("entry-format: not a souls-entry/1 entry".into());
    }
    // The fields a `closed` section names take its audience (they declare none of their own; the format's section 9,
    // as `rules::audience_of` reads a need on one).
    let closed = e.get("closed").and_then(|c| c.get("audience"));
    let named: Vec<&str> = e
        .get("closed")
        .and_then(|c| c.get("fields"))
        .and_then(Value::arr)
        .unwrap_or(&[])
        .iter()
        .filter_map(Value::str)
        .collect();
    let mut out: Vec<(u64, String)> = Vec::new();
    for (key, v) in e.obj().unwrap_or(&[]) {
        let section = match key.as_str() {
            "from" | "format" | "looks" | "text" | "card" | "howtos" | "building" | "closed" => {
                continue;
            }
            "kind" => (1, quoted(v)?),
            "owner" => (2, quoted(v)?),
            "state" => (
                3,
                numbered_by_n(v, &|n, f| {
                    state_field(n, f, closed.filter(|_| named.contains(&n)))
                })?,
            ),
            "links" => (4, numbered_by_n(v, &link_type)?),
            "points" => (5, in_order(v, point)?),
            "slots" => (6, in_order(v, slot)?),
            "children" => (11, children(v)?),
            "geometry" => {
                let [floors, stairs, ladders] = super::ways::Ways::read(&e)
                    .map_err(|w| format!("entry-value: {w}"))?
                    .diag();
                (
                    7,
                    map(&[
                        (1, v.get("bounds_mm").map(diag).transpose()?),
                        (2, v.get("front").map(quoted).transpose()?),
                        (3, v.get("solids_mm").map(diag).transpose()?),
                        (4, floors),
                        (5, stairs),
                        (6, ladders),
                        (7, under(v)?),
                        (
                            8,
                            v.get("parts")
                                .map(|p| in_order(p, moving_part))
                                .transpose()?,
                        ),
                    ]),
                )
            }
            "motion" => (18, map(&[(1, v.get("how").map(quoted).transpose()?)])),
            // What it is as ground cover (#8371), beside the kind: `world_model::cover_of` checks it.
            "ground" => (
                crate::world_model::SECTION_GROUND,
                map(&[
                    (1, v.get("cover").map(quoted).transpose()?),
                    (2, v.get("palettes").map(diag).transpose()?),
                ]),
            ),
            "loose" => (
                19,
                map(&[
                    (1, v.get("ever").filter(|x| x.truthy()).map(|_| "1".into())),
                    (2, v.get("us").map(diag).transpose()?),
                ]),
            ),
            other => return Err(format!("entry-section-not-read: {other}")),
        };
        out.push(section);
    }
    out.sort_by_key(|(n, _)| *n);
    Ok(map(&out
        .into_iter()
        .map(|(n, t)| (n, Some(t)))
        .collect::<Vec<_>>()))
}

/// A body's forms come from its family (E21, #2791). A body kind with no entry of its own (a served Soul's
/// generated `souls:body`) gets, under its name, the world's family entry (owner `family`, such as
/// `content/kinds/body/humanoid.json`), so a wave or a bow on a Soul's own body runs the family's form. A world whose
/// entries hold more than one family entry gives the body none: the body kind must then name its family. The thin
/// client applies the same rule to the entries it holds (soul's `src/check/state.mjs` `kindsIn`). Returns whether
/// the body got the family's entry.
pub fn family_forms(entries: &mut Vec<(String, Value)>, body: &str) -> bool {
    if entries.iter().any(|(k, _)| k == body) {
        return false;
    }
    let mut families = entries
        .iter()
        .filter(|(_, e)| e.get("owner").and_then(Value::str) == Some("family"));
    let (Some((_, family)), None) = (families.next(), families.next()) else {
        return false;
    };
    let mut entry = family.clone();
    if let Value::Obj(o) = &mut entry {
        for (k, v) in o.iter_mut() {
            if k == "kind" {
                *v = Value::s(body);
            }
        }
    }
    entries.push((body.to_owned(), entry));
    true
}

fn map(entries: &[(u64, Option<String>)]) -> String {
    let inner: Vec<String> = entries
        .iter()
        .filter_map(|(n, t)| t.as_ref().map(|t| format!("{n}: {t}")))
        .collect();
    format!("{{{}}}", inner.join(", "))
}

/// A JSON value as diagnostic notation: whole numbers, names as text, lists and objects (an object only as a map of
/// named parts is converted by the section readers, never here).
fn diag(v: &Value) -> Result<String, String> {
    match v {
        Value::Int(i) => Ok(i.to_string()),
        Value::Bool(b) => Ok(u8::from(*b).to_string()),
        Value::Str(_) => quoted(v),
        Value::Arr(a) => Ok(format!(
            "[{}]",
            a.iter()
                .map(diag)
                .collect::<Result<Vec<_>, _>>()?
                .join(", ")
        )),
        _ => Err(format!(
            "entry-value: {} is not a whole number, name or list",
            v.to_json()
        )),
    }
}

/// Section 7's `under`: `"open"`, or nothing for `"boxed"` (the default) and when none is said.
fn under(g: &Value) -> Result<Option<String>, String> {
    match g.get("under").map(Value::str) {
        None | Some(Some("boxed")) => Ok(None),
        Some(Some("open")) => Ok(Some("\"open\"".into())),
        Some(_) => Err("entry-value: geometry.under is \"boxed\" or \"open\"".into()),
    }
}

fn quoted(v: &Value) -> Result<String, String> {
    match v.str() {
        Some(s) if !s.contains(['"', '\\', '#']) => Ok(format!("\"{s}\"")),
        _ => Err(format!("entry-value: {} is not a name", v.to_json())),
    }
}

fn numbered_by_n(
    v: &Value,
    each: &dyn Fn(&str, &Value) -> Result<String, String>,
) -> Result<String, String> {
    let mut rows = Vec::new();
    for (name, x) in v.obj().unwrap_or(&[]) {
        let Some(Value::Int(n)) = x.get("n") else {
            return Err(format!("entry-number: {name} has no n"));
        };
        rows.push((*n as u64, Some(each(name, x)?)));
    }
    rows.sort_by_key(|(n, _)| *n);
    Ok(map(&rows))
}

fn in_order(v: &Value, each: fn(&str, &Value) -> Result<String, String>) -> Result<String, String> {
    let rows = v
        .obj()
        .unwrap_or(&[])
        .iter()
        .enumerate()
        .map(|(i, (name, x))| Ok((i as u64 + 1, Some(each(name, x)?))))
        .collect::<Result<Vec<_>, String>>()?;
    Ok(map(&rows))
}

fn name(n: &str) -> Result<String, String> {
    quoted(&Value::s(n))
}

/// A state field, its audience the `closed` section's when the section names it (`closed`, #6968), else its own.
fn state_field(n: &str, f: &Value, closed: Option<&Value>) -> Result<String, String> {
    let rule = closed.or(f.get("audience")).and_then(|a| a.get("rule"));
    // A text field with no words yet has `null` for its default: no reference, `{}`.
    let default = match f.get("default") {
        Some(Value::Null) if f.get("type").and_then(Value::str) == Some("text") => {
            Some("{}".into())
        }
        d => d.map(diag).transpose()?,
    };
    Ok(map(&[
        (1, Some(name(n)?)),
        (2, f.get("type").map(quoted).transpose()?),
        (3, default),
        (4, rule.map(quoted).transpose()?),
        (5, f.get("values").map(diag).transpose()?),
        (6, f.get("unit").map(quoted).transpose()?),
        (7, f.get("min").map(diag).transpose()?),
        (8, f.get("max").map(diag).transpose()?),
        (9, f.get("most").map(diag).transpose()?),
        (
            10,
            f.get("of").map(|o| in_order(o, record_field)).transpose()?,
        ),
    ]))
}

/// A list record's field: `{1: name, 2: type, 5: values}` (F11, #2774).
fn record_field(n: &str, f: &Value) -> Result<String, String> {
    Ok(map(&[
        (1, Some(name(n)?)),
        (2, f.get("type").map(quoted).transpose()?),
        (5, f.get("values").map(diag).transpose()?),
    ]))
}

fn link_type(n: &str, l: &Value) -> Result<String, String> {
    Ok(map(&[
        (1, Some(name(n)?)),
        (2, l.get("from").map(quoted).transpose()?),
        (3, l.get("most").map(diag).transpose()?),
        (4, l.get("most_per").map(diag).transpose()?),
    ]))
}

fn point(n: &str, p: &Value) -> Result<String, String> {
    Ok(map(&[
        (1, Some(name(n)?)),
        (2, p.get("at_mm").map(diag).transpose()?),
        (3, p.get("role").map(quoted).transpose()?),
        (4, p.get("yaw_mdeg").map(diag).transpose()?),
        (5, p.get("connector").map(quoted).transpose()?),
        (6, p.get("mates").map(quoted).transpose()?),
        (7, hand_offsets(p)?),
        (8, p.get("part").map(quoted).transpose()?),
    ]))
}

/// A moving part (`geometry.parts`, #8300, [`super::parts`]): `{1: name, 2: field, 3: axis, 4: pivot_mm, 5: edge_mm,
/// 6: [[value, turn_mdeg], ...]}`, its turns in the file's order.
fn moving_part(n: &str, p: &Value) -> Result<String, String> {
    let turns = p
        .get("turn_mdeg")
        .and_then(Value::obj)
        .map(|t| {
            t.iter()
                .map(|(k, v)| Ok(format!("[{}, {}]", name(k)?, diag(v)?)))
                .collect::<Result<Vec<_>, String>>()
                .map(|rows| format!("[{}]", rows.join(", ")))
        })
        .transpose()?;
    Ok(map(&[
        (1, Some(name(n)?)),
        (2, p.get("field").map(quoted).transpose()?),
        (3, p.get("axis").map(quoted).transpose()?),
        (4, p.get("pivot_mm").map(diag).transpose()?),
        (5, p.get("edge_mm").map(diag).transpose()?),
        (6, turns),
    ]))
}

/// Preserve absent point bytes, and reject malformed pairs before diagnostic conversion.
fn hand_offsets(point: &Value) -> Result<Option<String>, String> {
    let Some(value) = point.get("hand_offsets_mm") else {
        return Ok(None);
    };
    let bad = || {
        "entry-value: a grip's hand_offsets_mm is two centered three-integer vectors convertible to micrometres".to_owned()
    };
    if point.get("role").and_then(Value::str) != Some("grip") {
        return Err(bad());
    }
    let pair = value.arr().filter(|a| a.len() == 2).ok_or_else(bad)?;
    let vector = |v: &Value| -> Result<[i64; 3], String> {
        let a = v.arr().filter(|a| a.len() == 3).ok_or_else(bad)?;
        let coordinate = |v: &Value| match v {
            Value::Int(n) => i64::try_from(*n)
                .ok()
                .filter(|n| n.checked_mul(1000).is_some())
                .ok_or_else(bad),
            _ => Err(bad()),
        };
        Ok([coordinate(&a[0])?, coordinate(&a[1])?, coordinate(&a[2])?])
    };
    let a = vector(&pair[0])?;
    let b = vector(&pair[1])?;
    if a.iter()
        .zip(b)
        .any(|(a, b)| i128::from(*a) + i128::from(b) != 0)
    {
        return Err(bad());
    }
    Ok(Some(diag(value)?))
}

fn children(v: &Value) -> Result<String, String> {
    let mut out = Vec::new();
    for (n, c) in v.obj().unwrap_or(&[]) {
        let k = c
            .get("kind")
            .ok_or(format!("entry-value: child {n} names no kind"))?;
        // The format bounds every child (`docs/soul-actions/entry-format.md` section 11): a whole number above zero.
        let most = match c.get("most") {
            Some(Value::Int(m)) if *m > 0 => *m,
            _ => {
                return Err(format!(
                    "entry-value: child {n}'s most is not a whole number above zero"
                ));
            }
        };
        out.push(map(&[(1, Some(quoted(k)?)), (2, Some(most.to_string()))]));
    }
    Ok(format!("[{}]", out.join(", ")))
}

fn slot(n: &str, s: &Value) -> Result<String, String> {
    // Approach is separate from final seated orientation. Omitted and explicit zero share the old meaning.
    let approach = match s.get("approach_mdeg") {
        None | Some(Value::Int(0)) => None,
        Some(Value::Int(180_000)) => Some("180000".to_owned()),
        _ => {
            return Err(format!(
                "entry-value: slot {n} approach_mdeg must be 0 or 180000"
            ));
        }
    };
    let admits = match s.get("kinds") {
        Some(k) => diag(k)?,
        None => format!(
            "[{}]",
            s.get("admits").map(quoted).transpose()?.unwrap_or_default()
        ),
    };
    Ok(map(&[
        (1, Some(admits)),
        (2, s.get("at_mm").map(diag).transpose()?),
        (3, Some(name(n)?)),
        (4, approach),
    ]))
}

#[cfg(test)]
mod tests {
    use super::entry_to_kind;

    fn kind(under: &str) -> Result<String, String> {
        entry_to_kind(&format!(
            r#"{{"format": "souls-entry/1", "kind": "x:stand", "owner": "thing",
                "geometry": {{"bounds_mm": [600, 300, 600]{under}}}}}"#
        ))
    }

    #[test]
    fn slot_approach_is_hashed_separately_and_only_accepts_the_two_authored_directions() {
        let read = |extra: &str| {
            entry_to_kind(&format!(
                r#"{{"format":"souls-entry/1","kind":"x:plan","owner":"thing","slots":{{"part":{{"admits":"x:frame","at_mm":[0,0,0]{extra}}}}}}}"#
            ))
        };
        let default = read("").unwrap();
        assert_eq!(default, read(",\"approach_mdeg\":0").unwrap());
        let reverse = read(",\"approach_mdeg\":180000").unwrap();
        assert_ne!(default, reverse);
        assert!(reverse.contains("4: 180000"));
        for value in ["90000", "-180000", "360000", "\"180000\"", "null"] {
            assert!(
                read(&format!(",\"approach_mdeg\":{value}")).is_err(),
                "{value}"
            );
        }
    }

    /// E107: `geometry.under` is meaning only when it is `"open"`; `"boxed"` reads as no word, and any other is refused.
    #[test]
    fn under_open_is_section_7_key_7_and_boxed_is_the_default() {
        let none = kind("").unwrap();
        assert_eq!(kind(r#", "under": "boxed""#).unwrap(), none);
        let open = kind(r#", "under": "open""#).unwrap();
        assert!(open.contains(r#"7: "open""#), "{open}");
        assert_ne!(open, none);
        let bad = kind(r#", "under": "never""#).unwrap_err();
        assert!(bad.starts_with("entry-value: geometry.under"), "{bad}");
    }

    /// #6760: `from`, the short file an entry was written from, is a comment: read past, and the kind is the same.
    #[test]
    fn from_is_a_comment_in_no_section() {
        let plain = kind("").unwrap();
        let from = entry_to_kind(
            r#"{"from": "content/activities/x.json", "format": "souls-entry/1", "kind": "x:stand", "owner": "thing",
                "geometry": {"bounds_mm": [600, 300, 600]}}"#,
        )
        .unwrap();
        assert_eq!(from, plain);
        let other = entry_to_kind(r#"{"format": "souls-entry/1", "kind": "x:stand", "frm": 1}"#)
            .unwrap_err();
        assert_eq!(other, "entry-section-not-read: frm");
    }

    /// #6968: a state field with no audience of its own (a count a `closed` section names) takes the section's, where
    /// the entry becomes a kind, for every reader: a wardrobe's `garments` (storage) and a fridge's `pies` (kitchen)
    /// load with their sections' rule, and a field with its own audience keeps it. Without the section's, the kind
    /// loader refused the whole entry (`kind-state`: no audience).
    #[test]
    fn i6968_a_field_with_no_audience_takes_the_closed_sections() {
        use crate::rules::json::{Value, parse};
        for (file, count) in [("storage/wardrobe", 29), ("kitchen/fridge", 29)] {
            let path = format!(
                "{}/../../../content/kinds/{file}.json",
                env!("CARGO_MANIFEST_DIR")
            );
            let mut e = parse(&std::fs::read_to_string(path).unwrap()).unwrap();
            let closed = e.get("closed").and_then(|c| c.get("audience")).cloned();
            let rule = closed
                .as_ref()
                .and_then(|a| a.get("rule"))
                .and_then(Value::str)
                .expect("a closed section's rule")
                .to_owned();
            // The meaning a kind loader reads: no forms, roles or stock (worldd's F4 loader).
            if let Value::Obj(o) = &mut e {
                o.retain(|(k, _)| !["forms", "roles", "stock"].contains(&k.as_str()));
            }
            let field = e
                .get("state")
                .and_then(Value::obj)
                .and_then(|s| {
                    s.iter()
                        .find(|(_, f)| f.get("n") == Some(&Value::Int(count)))
                })
                .map(|(_, f)| f.clone())
                .expect("the count");
            assert!(
                field.get("audience").is_none(),
                "{file}: no audience of its own"
            );
            let text = entry_to_kind(&e.to_json()).expect("numbered");
            let mut kinds = crate::kinds::Kinds::default();
            let named = kinds.load(&[(file, text.as_str())]);
            assert_eq!(named.len(), 1, "{file} loaded: {:?}", kinds.refused());
            let def = kinds.get(named[0].as_str()).expect("its kind");
            println!(
                "{file}: field {count} {:?}, field 28 {:?}",
                def.state[&(count as u64)].audience,
                def.state[&28].audience
            );
            assert_eq!(
                def.state[&(count as u64)].audience.as_str(),
                rule,
                "{file}: the section's rule"
            );
            assert_eq!(
                def.state[&28].audience.as_str(),
                "everyone",
                "{file}: its own kept"
            );
        }
        // Another rule on another number, and a field with no audience the section does not name: still refused.
        let entry = |names: &str| {
            format!(
                r#"{{"format": "souls-entry/1", "kind": "x:box", "owner": "thing",
                    "state": {{"count": {{"n": 31, "type": "int", "default": 2}}}},
                    "closed": {{"audience": {{"rule": "owner"}}, "fields": [{names}]}}}}"#
            )
        };
        let text = entry_to_kind(&entry(r#""count""#)).expect("numbered");
        let mut kinds = crate::kinds::Kinds::default();
        let named = kinds.load(&[("box", text.as_str())]);
        assert_eq!(named.len(), 1, "loaded: {:?}", kinds.refused());
        let def = kinds.get(named[0].as_str()).expect("its kind");
        assert_eq!(def.state[&31].audience.as_str(), "owner");
        let text = entry_to_kind(&entry("")).expect("numbered");
        let mut kinds = crate::kinds::Kinds::default();
        assert!(
            kinds.load(&[("box", text.as_str())]).is_empty(),
            "not named: no audience"
        );
        assert_eq!(kinds.refused()[0].name, "kind-state");
    }
}
