//! A Soul's body chosen (Engine v2 B15a, #2750): the Soul's own intent [`VERB`] names a body the world's
//! [`Catalogue`] admits, and the change is one write, the body's content hash on the Soul's body node ([`BODY`]).
//!
//! - **By hash.** The node holds the content hash (32 bytes), never a preset's name, so a replay draws the body it had
//!   at each moment. A preset's hash is the SHA-256 of its kind file as B13's importer wrote it
//!   (`v2/tools/import-body`), which names both its models by their own hashes and holds its size, height and hover.
//! - **The catalogue** is the world's: `bodies.json` in its folder, `{"format": "souls/bodies/1", "bodies": [{"preset",
//!   "hash" (64 hex), "size", "height" (mm), "hover" (mm)}, ...]}`, the presets it admits. A released preset is never
//!   re-pinned (`docs/design/custom-bodies.md`): a changed body is a new entry with a new hash.
//! - **The intent** `life:wear` names the body in parameter 1 as T8's words shape, `{23: bytes}`: the preset's name
//!   or its 64-hex hash. The world resolves it here and logs only the hash.
//! - A body with no [`BODY`] field wears the world's default ([`DEFAULT`], today's walking body).
//! - **A look** (#3998): a body with no [`BODY`] may carry a humanoid look made in today's editor, its core/humanoid@2
//!   params as UTF-8 JSON (one object, at most [`LOOK_MOST`] bytes), in [`LOOK`]. The page draws it over the default
//!   body. The Soul's own [`LOOK_VERB`] writes it ([`look`]), only while it wears no hash.
//! - **The world reads one field of a look: `height`** (#7427, [`look_build`]). The page draws a look at its height and
//!   never stretches an arm, so the body's standing reach (`sim::slots::standing_reach`) must scale with it, or a short
//!   Soul is admitted to places and grips its drawn hand falls short of. Only the height changes: the class stays the
//!   default's, so walkable ground, doors and spacing are those of every other look. The rest of a look is a costume.
//!   The height is parsed as decimal digits to whole millimetres, never as a float; out of range is clamped, and an
//!   absent or malformed height is the default's. [`built`] is a body's build from its node: the preset its hash
//!   names, else its look's height, else [`DEFAULT`]; the world admits it on a look's write, a birth and a restart.
//!
//! The fit check (`sim::ground::sizes::change_size`) is the world's: this crate cannot name `sim`.

use std::collections::BTreeMap;

use replica::effects::Change;
use replica::encode::{Value, from_hex, to_hex};
use replica::ids::Id;
use replica::kinds::sizes::{Build, Size};
use replica::rules::json::{self, Value as Json};

/// The Soul's intent that chooses its body, in the namespace of C3's `life:join` (`souls:` verbs are a closed list).
pub const VERB: &str = "life:wear";
/// The body node's field holding the content hash of the body it wears (32 bytes).
pub const BODY: u64 = 32;
/// The body node's field holding its humanoid look's params (#3998): a costume over the default body.
pub const LOOK: u64 = 33;
/// The most bytes a look's params take.
pub const LOOK_MOST: usize = 2048;
/// The Soul's intent that puts a look on its default body: parameter 1 is the params' bytes.
pub const LOOK_VERB: &str = "life:look";
/// T8's words key: parameter 1 of a wear is `{23: bytes}`.
const WORDS: u64 = 23;
/// The body a node with no [`BODY`] field wears: the standard class, 1.75 m, standing.
pub const DEFAULT: Build = Build {
    size: Size::Standard,
    height_mm: 1_750,
    hover_mm: 0,
    grip_mm: None,
};

/// The shortest and tallest a look's height is read as, mm (#7427): the editor's range.
pub const LOOK_SHORTEST: i64 = 1_500;
pub const LOOK_TALLEST: i64 = 2_000;

/// A look's height, mm: its `height` (metres, a JSON number) read as decimal digits, with no float parsing; the digits
/// past a millimetre are dropped. Clamped to [`LOOK_SHORTEST`]..=[`LOOK_TALLEST`] (a number too large for any integer
/// is the tallest); absent, malformed, zero or less (`-0` too) or written with an exponent, it is the default body's.
pub fn look_height_mm(params: &[u8]) -> i64 {
    let digits = |d: &str| !d.is_empty() && d.bytes().all(|c| c.is_ascii_digit());
    let mm = std::str::from_utf8(params)
        .ok()
        .and_then(|t| json::parse(t).ok())
        .and_then(|v| match v.get("height")? {
            Json::Int(m) => Some(m.saturating_mul(1000)),
            Json::Num(t) => {
                let (whole, frac) = match t.split_once('.') {
                    Some((w, f)) => (w, f),
                    None => (t.as_str(), "0"),
                };
                (digits(whole) && digits(frac)).then_some(())?;
                let frac = format!("{:0<3}", &frac[..frac.len().min(3)]);
                // Digits alone, so a whole part that does not parse is too large for any integer.
                let whole = whole.parse::<i128>().unwrap_or(i128::MAX);
                Some(
                    whole
                        .saturating_mul(1000)
                        .saturating_add(frac.parse::<i128>().ok()?),
                )
            }
            _ => None,
        });
    match mm {
        Some(mm) if mm > 0 => i64::try_from(mm.clamp(LOOK_SHORTEST.into(), LOOK_TALLEST.into()))
            .unwrap_or(DEFAULT.height_mm),
        _ => DEFAULT.height_mm,
    }
}

/// The build a look puts on the default body: the default's class and hover, at the look's height.
pub fn look_build(params: &[u8]) -> Build {
    Build {
        height_mm: look_height_mm(params),
        ..DEFAULT
    }
}

/// A body's build from its node's `fields`: the preset its [`BODY`] hash names in `catalogue` (none, or an unknown
/// hash, is `body-unknown`), else its [`LOOK`]'s ([`look_build`]), else [`DEFAULT`].
pub fn built(
    catalogue: Option<&Catalogue>,
    fields: &BTreeMap<u64, Value>,
) -> Result<Build, &'static str> {
    match (fields.get(&BODY), fields.get(&LOOK), catalogue) {
        (Some(worn), _, Some(c)) => c.build_of(Some(worn)),
        (Some(_), _, None) => Err("body-unknown"),
        (None, Some(Value::Bytes(look)), _) => Ok(look_build(look)),
        (None, _, _) => Ok(DEFAULT),
    }
}

/// One body a world admits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preset {
    pub name: String,
    pub hash: [u8; 32],
    pub build: Build,
}

/// The presets a world admits, by content hash.
#[derive(Clone, Debug, Default)]
pub struct Catalogue {
    by_hash: BTreeMap<[u8; 32], Preset>,
}

impl Catalogue {
    /// Reads `bodies.json` (`souls/bodies/1`); an entry malformed is refused by its index.
    pub fn read(text: &str) -> Result<Catalogue, String> {
        let v = json::parse(text)?;
        if v.get("format").and_then(Json::str) != Some("souls/bodies/1") {
            return Err("bodies.json is not souls/bodies/1".into());
        }
        let mut by_hash = BTreeMap::new();
        for (i, e) in v
            .get("bodies")
            .and_then(Json::arr)
            .unwrap_or(&[])
            .iter()
            .enumerate()
        {
            let bad = |what: &str| format!("bodies.json body {i}: {what}");
            let text = |k: &str| e.get(k).and_then(Json::str).ok_or_else(|| bad(k));
            let mm = |k: &str| match e.get(k) {
                Some(Json::Int(n)) if *n >= 0 => i64::try_from(*n).map_err(|_| bad(k)),
                None if k == "hover" => Ok(0),
                _ => Err(bad(k)),
            };
            let hash = hash_of(text("hash")?).ok_or_else(|| bad("hash is 64 hex"))?;
            let build = Build {
                size: Size::from_name(text("size")?).map_err(|r| bad(&r.detail))?,
                height_mm: mm("height")?,
                hover_mm: mm("hover")?,
                grip_mm: e.get("grip").map(|_| mm("grip")).transpose()?,
            };
            if build.height_mm <= 0
                || build.hover_mm.checked_mul(1000).is_none()
                || build
                    .grip_mm
                    .is_some_and(|n| n == 0 || n.checked_mul(1000).is_none())
            {
                return Err(bad("body dimensions"));
            }
            let name = text("preset")?.to_owned();
            by_hash.insert(hash, Preset { name, hash, build });
        }
        Ok(Catalogue { by_hash })
    }

    pub fn classes(&self) -> impl Iterator<Item = Size> + '_ {
        self.by_hash.values().map(|p| p.build.size)
    }

    /// The preset of this hash.
    pub fn get(&self, hash: &[u8; 32]) -> Option<&Preset> {
        self.by_hash.get(hash)
    }

    /// The preset named `asked`: its name, or its hash in hex.
    pub fn find(&self, asked: &str) -> Option<&Preset> {
        match hash_of(asked) {
            Some(h) => self.get(&h),
            None => self.by_hash.values().find(|p| p.name == asked),
        }
    }

    /// The recorded admitted build. Only an absent hash uses [`DEFAULT`]; unknown or malformed hashes refuse.
    pub fn build_of(&self, worn: Option<&Value>) -> Result<Build, &'static str> {
        match worn {
            None => Ok(DEFAULT),
            Some(Value::Bytes(b)) => <[u8; 32]>::try_from(b.as_slice())
                .ok()
                .and_then(|h| self.get(&h))
                .map(|p| p.build)
                .ok_or("body-unknown"),
            Some(_) => Err("body-unknown"),
        }
    }
}

/// A hash in hex (64 digits, `sha256:` allowed before them).
pub fn hash_of(text: &str) -> Option<[u8; 32]> {
    let hex = text.strip_prefix("sha256:").unwrap_or(text);
    (hex.len() == 64).then_some(())?;
    from_hex(hex).ok()?.try_into().ok()
}

/// A hash as the catalogue writes it.
pub fn hex(hash: &[u8; 32]) -> String {
    to_hex(hash)
}

/// What a wear's parameters ask for: parameter 1's words, as text.
pub fn asked(parameters: &BTreeMap<u64, Value>) -> Option<String> {
    match parameters.get(&1)? {
        Value::Map(m) => match m.get(&WORDS)? {
            Value::Bytes(b) => String::from_utf8(b.clone()).ok(),
            _ => None,
        },
        _ => None,
    }
}

/// The one write: `body` wears `hash`.
pub fn change(body: Id, hash: &[u8; 32]) -> Change {
    Change::Set {
        node: body,
        field: BODY,
        to: Value::Bytes(hash.to_vec()),
        by: None,
    }
}

/// Where a body stands for a look, from its node's fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// It wears a body by hash: a look is not put on it.
    WearsBody,
    /// It already carries these very params.
    Worn,
    /// The look is written.
    Write,
}

/// A look's params from parameter 1, checked: one JSON object as UTF-8, at most [`LOOK_MOST`] bytes. Parameter 1 is
/// the bytes, or T8's words shape `{23: bytes}` as a client sends words (a wear's own shape).
pub fn look_params(parameters: &BTreeMap<u64, Value>) -> Result<&[u8], &'static str> {
    let b = match parameters.get(&1) {
        Some(Value::Bytes(b)) => b,
        Some(Value::Map(m)) if m.len() == 1 => match m.get(&WORDS) {
            Some(Value::Bytes(b)) => b,
            _ => return Err("look.malformed"),
        },
        _ => return Err("look.malformed"),
    };
    let text = std::str::from_utf8(b).map_err(|_| "look.malformed")?;
    let object = json::parse(text).is_ok_and(|v| v.obj().is_some());
    if b.len() > LOOK_MOST || !object {
        return Err("look.malformed");
    }
    Ok(b)
}

/// What a look `params` does to a body whose node holds `fields`.
pub fn look(fields: &BTreeMap<u64, Value>, params: &[u8]) -> Look {
    match (fields.get(&BODY), fields.get(&LOOK)) {
        (Some(_), _) => Look::WearsBody,
        (None, Some(Value::Bytes(b))) if b == params => Look::Worn,
        _ => Look::Write,
    }
}

/// The one write of a look: `body` carries `params`.
pub fn look_change(body: Id, params: &[u8]) -> Change {
    Change::Set {
        node: body,
        field: LOOK,
        to: Value::Bytes(params.to_vec()),
        by: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use replica::ids::Scope;

    const H: &str = "0a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20212223242526272829";

    fn cat() -> Catalogue {
        Catalogue::read(&format!(
            r#"{{"format": "souls/bodies/1", "bodies": [
              {{"preset": "verdelis", "hash": "{H}", "size": "large", "height": 1450, "hover": 1450}}]}}"#
        ))
        .unwrap()
    }

    #[test]
    fn a_floating_preset_can_state_its_own_grip() {
        let read = |value: &str| {
            Catalogue::read(&format!(
                r#"{{"format":"souls/bodies/1","bodies":[{{"preset":"floating","hash":"{H}","size":"medium","height":1450,"hover":1450,"grip":{value}}}]}}"#
            ))
        };
        assert_eq!(cat().find("verdelis").unwrap().build.grip_mm, None);
        assert_eq!(
            read("971").unwrap().find("floating").unwrap().build.grip_mm,
            Some(971)
        );
        for invalid in ["0", "-1", "null", "9223372036854776"] {
            assert!(read(invalid).is_err(), "{invalid}");
        }
    }

    #[test]
    fn a_preset_is_found_by_name_or_hash_and_the_write_is_its_hash() {
        let c = cat();
        let p = c.find("verdelis").unwrap();
        assert_eq!(hex(&p.hash), H);
        assert_eq!(c.find(&format!("sha256:{H}")), Some(p));
        assert_eq!(p.build.size, Size::Large);
        assert!(c.find("nobody").is_none());
        let body = Id::new(Scope([1; 16]), 7).unwrap();
        let Change::Set {
            node, field, to, ..
        } = change(body, &p.hash)
        else {
            panic!("a set")
        };
        assert_eq!((node, field), (body, BODY));
        assert_eq!(c.build_of(Some(&to)), Ok(p.build));
        assert_eq!(c.build_of(None), Ok(DEFAULT));
        assert_eq!(
            c.build_of(Some(&Value::Bytes(vec![0xff; 32]))),
            Err("body-unknown")
        );
        assert_eq!(c.build_of(Some(&Value::Uint(1))), Err("body-unknown"));
    }

    #[test]
    fn a_wear_names_its_body_in_parameter_one() {
        let p = BTreeMap::from([(
            1,
            Value::Map(BTreeMap::from([(WORDS, Value::Bytes(b"pip".to_vec()))])),
        )]);
        assert_eq!(asked(&p).as_deref(), Some("pip"));
        assert_eq!(asked(&BTreeMap::new()), None);
    }

    #[test]
    fn a_look_is_one_object_and_goes_only_on_a_default_body() {
        let params = br##"{"frame":"fem","hair":"bob","skin":"#a0785a"}"##;
        let p = |b: &[u8]| BTreeMap::from([(1, Value::Bytes(b.to_vec()))]);
        assert_eq!(look_params(&p(params)), Ok(&params[..]));
        let long = format!("{{\"a\":\"{}\"}}", "x".repeat(LOOK_MOST));
        for bad in [&b"[1]"[..], b"nope", &[0xff], long.as_bytes()] {
            assert_eq!(look_params(&p(bad)), Err("look.malformed"));
        }
        assert_eq!(look_params(&BTreeMap::new()), Err("look.malformed"));
        let mut fields = BTreeMap::new();
        assert_eq!(look(&fields, params), Look::Write);
        fields.insert(LOOK, Value::Bytes(b"{}".to_vec()));
        assert_eq!(look(&fields, params), Look::Write);
        fields.insert(LOOK, Value::Bytes(params.to_vec()));
        assert_eq!(look(&fields, params), Look::Worn);
        fields.insert(BODY, Value::Bytes(vec![1; 32]));
        assert_eq!(look(&fields, params), Look::WearsBody);
        let body = Id::new(Scope([1; 16]), 7).unwrap();
        assert!(matches!(
            look_change(body, params),
            Change::Set { field: LOOK, .. }
        ));
    }

    #[test]
    fn a_looks_height_is_read_in_whole_millimetres_and_clamped() {
        let h = |t: &str| look_height_mm(t.as_bytes());
        assert_eq!(h(r#"{"height":1.62}"#), 1_620);
        assert_eq!(h(r#"{"height":1.5}"#), 1_500);
        assert_eq!(h(r#"{"height":2}"#), 2_000);
        assert_eq!(
            h(r#"{"height":1.7549}"#),
            1_754,
            "past a millimetre is dropped"
        );
        assert_eq!(h(r#"{"height":1.2}"#), LOOK_SHORTEST);
        assert_eq!(h(r#"{"height":2.5}"#), LOOK_TALLEST);
        assert_eq!(h(r#"{"height":0.001}"#), LOOK_SHORTEST);
        for huge in [
            r#"{"height":9223372036854775807}"#,
            r#"{"height":99999999999999999999999}"#,
            r#"{"height":999999999999999999999999999999999999999999.5}"#,
            r#"{"height":1999999999999999999999999999999999999999999}"#,
        ] {
            assert_eq!(h(huge), LOOK_TALLEST, "{huge}");
        }
        for absent in [
            r#"{}"#,
            r#"{"hair":"bob"}"#,
            r#"{"height":"1.62"}"#,
            r#"{"height":-1.6}"#,
            r#"{"height":-2}"#,
            r#"{"height":-0}"#,
            r#"{"height":-0.0}"#,
            r#"{"height":0}"#,
            r#"{"height":-99999999999999999999999}"#,
            r#"{"height":1.62e0}"#,
            r#"{"height":2E3}"#,
            r#"{"height":null}"#,
            "not json",
            "[1.62]",
        ] {
            assert_eq!(h(absent), DEFAULT.height_mm, "{absent}");
        }
        assert_eq!(look_height_mm(&[0xff]), DEFAULT.height_mm);
        let b = look_build(br#"{"height":1.5}"#);
        assert_eq!(
            (b.size, b.height_mm, b.hover_mm),
            (Size::Standard, 1_500, 0)
        );
    }

    #[test]
    fn a_body_is_built_by_its_hash_else_its_look_else_the_default() {
        let c = cat();
        let mut fields = BTreeMap::new();
        assert_eq!(built(Some(&c), &fields), Ok(DEFAULT));
        assert_eq!(built(None, &fields), Ok(DEFAULT));
        fields.insert(LOOK, Value::Bytes(br#"{"height":1.5}"#.to_vec()));
        let short = Build {
            height_mm: 1_500,
            ..DEFAULT
        };
        assert_eq!(built(Some(&c), &fields), Ok(short));
        assert_eq!(built(None, &fields), Ok(short));
        fields.insert(LOOK, Value::Bytes(br#"{"height":"tall"}"#.to_vec()));
        assert_eq!(built(Some(&c), &fields), Ok(DEFAULT));
        // A body wearing a hash keeps its preset's build whatever look it still carries.
        fields.insert(LOOK, Value::Bytes(br#"{"height":1.5}"#.to_vec()));
        fields.insert(BODY, Value::Bytes(hash_of(H).unwrap().to_vec()));
        assert_eq!(
            built(Some(&c), &fields),
            Ok(c.find("verdelis").unwrap().build)
        );
        assert_eq!(built(None, &fields), Err("body-unknown"));
        fields.insert(BODY, Value::Bytes(vec![0xff; 32]));
        assert_eq!(built(Some(&c), &fields), Err("body-unknown"));
    }

    #[test]
    fn a_malformed_catalogue_is_refused() {
        assert!(Catalogue::read(r#"{"format": "x"}"#).is_err());
        let e = Catalogue::read(
            r#"{"format": "souls/bodies/1", "bodies": [{"preset": "a", "hash": "zz"}]}"#,
        );
        assert!(e.unwrap_err().contains("hash"));
    }
}
