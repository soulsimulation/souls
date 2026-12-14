//! The node field numbers the engine and the import keep for themselves: one list, so content cannot take them.
//!
//! A Soul Actions entry numbers its kind's state fields on the thing's own node, beside the fields the import and
//! the engine write there. An entry field numbered like one of those reads the engine's value and the engine's checks
//! (an edit refuses a set of [`crate::edit::DOOR_GEOMETRY`], for one) refuse the creator's. Entries number their state
//! in [`ENTRY_FIELDS`] (from 28, `content/kinds`, #3843); engine fields a thing carries sit outside it, new ones at
//! [`ENGINE_THING_FIELDS`] or above. `import-eden`'s `entries` test refuses an entry state field that takes a number [`reserved`] keeps on
//! things, and the crates that define these numbers test that this list names them.

/// Which nodes a reserved number is kept on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum On {
    /// Any thing's node (or any node at all): an entry's state field must not take it.
    Thing,
    /// A Soul's body.
    Body,
    /// A link (a doorway, a stair).
    Link,
    /// The world's root node.
    World,
    /// A place node (a landform).
    Place,
}

/// A reserved field: its number, the constant that names it and where it lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reserved {
    pub n: u64,
    pub name: &'static str,
    pub on: On,
}

/// The numbers an entry's state fields take: above the import's 1 to 27, below the engine's 80 to 87.
pub const ENTRY_FIELDS: std::ops::Range<u64> = 28..80;
/// The first number of the block new engine fields take.
pub const ENGINE_THING_FIELDS: u64 = 100;

const fn r(n: u64, name: &'static str, on: On) -> Reserved {
    Reserved { n, name, on }
}

/// Every engine-reserved node field number above the import's (the import's `F_*`, 1 to 27, are all on things and
/// are listed by `import-eden`'s own constants).
const RESERVED: &[Reserved] = &[
    r(28, "sim::edit::terrain landform parameters", On::Place),
    r(30, "worldd::words::NAME", On::Body),
    r(31, "worldd::words::DESCRIPTION", On::Body),
    r(32, "skills::wear::BODY", On::Body),
    r(33, "skills::wear::LOOK", On::Body),
    r(crate::host::F_CROSSING, "host::F_CROSSING", On::Body),
    r(crate::host::F_WAITING, "host::F_WAITING", On::Body),
    r(crate::host::F_TURNS, "host::F_TURNS", On::Link),
    r(crate::host::F_GRANTED, "host::F_GRANTED", On::Link),
    r(crate::host::F_SHOULDER, "host::F_SHOULDER", On::Body),
    r(crate::host::F_ROUTE, "host::F_ROUTE", On::Body),
    r(crate::host::F_HELD, "host::F_HELD", On::Body),
    r(crate::host::F_SETTLED, "host::F_SETTLED", On::Body),
    r(crate::host::F_LINE, "host::F_LINE", On::Body),
    r(crate::host::F_GIVES_WAY, "host::F_GIVES_WAY", On::Body),
    r(crate::walk::F_MANNER, "walk::F_MANNER", On::Body),
    r(crate::sky::F_DAY_S, "sky::F_DAY_S", On::World),
    r(crate::sky::F_CIVIL_ORIGIN, "sky::F_CIVIL_ORIGIN", On::World),
    r(crate::sky::F_OFFSETS, "sky::F_OFFSETS", On::World),
    r(crate::sky::F_LIGHT_TABLE, "sky::F_LIGHT_TABLE", On::World),
    r(crate::sky::F_SEED, "sky::F_SEED", On::World),
    r(
        crate::sky::F_WEATHER_UNTIL,
        "sky::F_WEATHER_UNTIL",
        On::World,
    ),
    r(crate::sky::F_SKY_DATE, "sky::F_SKY_DATE", On::World),
    r(crate::sky::F_PALETTE, "sky::F_PALETTE", On::World),
    r(crate::sky::F_MIST, "sky::F_MIST", On::World),
    r(crate::sky::F_SKY_HOUR, "sky::F_SKY_HOUR", On::World),
    r(crate::sky::F_STRIKE, "sky::F_STRIKE", On::World),
    r(crate::time::F_CLOCK_WORLD, "time::F_CLOCK_WORLD", On::World),
    r(crate::time::F_CLOCK_REAL, "time::F_CLOCK_REAL", On::World),
    r(crate::time::F_CLOCK_RATE, "time::F_CLOCK_RATE", On::World),
    r(crate::sky::F_LIGHT, "sky::F_LIGHT", On::World),
    r(crate::sky::F_LIGHT_NEXT, "sky::F_LIGHT_NEXT", On::World),
    r(crate::sky::F_DATE, "sky::F_DATE", On::World),
    r(crate::sky::F_WEEKDAY, "sky::F_WEEKDAY", On::World),
    r(crate::sky::F_DAY_NEXT, "sky::F_DAY_NEXT", On::World),
    r(crate::sky::F_WEATHER, "sky::F_WEATHER", On::World),
    r(crate::sky::F_CLOUD, "sky::F_CLOUD", On::World),
    r(crate::sky::F_RAIN, "sky::F_RAIN", On::World),
    r(crate::sky::F_WIND, "sky::F_WIND", On::World),
    r(crate::sky::F_WEATHER_NEXT, "sky::F_WEATHER_NEXT", On::World),
    r(crate::arrival::F_ARRIVAL, "arrival::F_ARRIVAL", On::World),
    r(crate::arrival::F_POINT, "arrival::F_POINT", On::World),
    r(crate::schedule::F_COURSE, "schedule::F_COURSE", On::Thing),
    r(crate::schedule::F_HOURS, "schedule::F_HOURS", On::Thing),
    r(crate::schedule::F_PLACE, "schedule::F_PLACE", On::Thing),
    r(crate::schedule::F_START, "schedule::F_START", On::Thing),
    r(crate::schedule::F_END, "schedule::F_END", On::Thing),
    r(crate::schedule::F_TEXT, "schedule::F_TEXT", On::Thing),
    r(
        crate::schedule::F_POSTED_BY,
        "schedule::F_POSTED_BY",
        On::Thing,
    ),
    r(crate::schedule::F_STEER, "schedule::F_STEER", On::Thing),
    r(crate::schedule::F_ENDED, "schedule::F_ENDED", On::Thing),
    r(crate::edit::DOOR_GEOMETRY, "edit::DOOR_GEOMETRY", On::Thing),
    // Kept for fields in review (21 Nov): a place's aliases (#3904), district plans, build claims and land-use zones
    // on the zone's root (#3879, #3913), and the owner and access marks any node may carry (#3913).
    r(101, "F_ALIASES (#3904)", On::Place),
    r(102, "import_eden::F_DEF_BODIES", On::Thing),
    r(
        crate::ground_palette::F_GROUND_PALETTE,
        "ground_palette::F_GROUND_PALETTE (import_eden::F_GROUND_PALETTE)",
        On::Thing,
    ),
    // Racks T6: a floor that is ground only while a part joined to its thing sits at its height.
    r(104, "import_eden::F_WHILE_JOINED", On::Thing),
    // The Soul catalog (docs/design/soul-catalog.md, K01 #6051): a creator's description of any node, a named
    // place's building and storey, and a labelled part's box. The client writes them; the engine reads none.
    r(106, "catalog F_DESCRIPTION (#6051)", On::Thing),
    r(107, "catalog F_PLACE_IN (#6051)", On::Place),
    r(108, "catalog F_PART_BOX (#6051)", On::Thing),
    // A creator's uses of any node, one a line (#6447), and the world's own words for a kind (#6449). Kept on things so
    // no kind's state takes either; the engine reads neither.
    r(109, "catalog F_USES (#6447)", On::Thing),
    r(110, "catalog F_KIND_WORDS (#6449)", On::Thing),
    // E107: a thing whose kind's entry says `geometry.under: "open"`, given no box under its slots.
    r(
        crate::kinds::defined::F_UNDER_OPEN,
        "kinds::defined::F_UNDER_OPEN",
        On::Thing,
    ),
    r(140, "edit::claims F_DISTRICTS (#3879)", On::Place),
    r(141, "edit::claims F_CLAIMS (#3879)", On::Place),
    r(142, "F_ZONES (#3913)", On::Place),
    r(143, "who_may::F_OWNER (#3913)", On::Thing),
    r(144, "who_may::F_ACCESS (#3913)", On::Thing),
    // 0.134 R4: a creator's tint on a thing or one of its parts (`souls-god recolor`).
    r(crate::tint::F_TINT, "tint::F_TINT", On::Thing),
    // #5068: what the world's default body is made of, on the world's root, written by the world alone. Kept on
    // things too, so no kind's state takes the number: an edit that names it on any node (a set, rows, a placed
    // thing's first fields, a link's row) is refused.
    r(
        crate::bodies::F_DEFAULT_FAMILY,
        "bodies::F_DEFAULT_FAMILY",
        On::Thing,
    ),
];

/// A thing's words, as a creator's naming pass sets them: its title (the import's name field, 4), its other names
/// (101), its description (106), a labelled part's box (108) and its uses (109). The world moves, supports and seats
/// nothing by them, so setting one is not an edit of the thing in use (BUILDSAFE, #6905). They are a thing's numbers
/// only: see [`sets_words`].
pub const WORDS: [u64; 5] = [4, 101, 106, 108, 109];

/// Whether setting `field` on a node whose fields are `on` sets a thing's [`WORDS`]. An activity's node is not a
/// thing: it is read as one by its own fields 1 to 4 ([`crate::activity::Node::from_fields`]), and its field 4 is its
/// members ([`crate::activity::F_MEMBERS`]), never words.
pub fn sets_words(on: &std::collections::BTreeMap<u64, crate::encode::Value>, field: u64) -> bool {
    WORDS.contains(&field) && crate::activity::Node::from_fields(on).is_err()
}

/// Whether setting `field` on a node whose fields are `on` changes only how a thing looks or is named, never its shape,
/// place or supports: its [`WORDS`] or its tint ([`crate::tint::F_TINT`]). The world moves, supports and seats nothing
/// by them, so setting one is not an edit of the thing in use (BUILDSAFE, #6905, #7607). An activity's node is no thing
/// ([`sets_words`]).
pub fn sets_appearance(
    on: &std::collections::BTreeMap<u64, crate::encode::Value>,
    field: u64,
) -> bool {
    (WORDS.contains(&field) || field == crate::tint::F_TINT)
        && crate::activity::Node::from_fields(on).is_err()
}

/// Every engine-reserved node field number above the import's, in the order listed.
pub fn reserved() -> &'static [Reserved] {
    RESERVED
}

/// The reserved field numbered `n` on things, if one is.
pub fn on_things(n: u64) -> Option<&'static Reserved> {
    RESERVED.iter().find(|f| f.n == n && f.on == On::Thing)
}

/// The root fields only the world writes (#6723): an edit that sets one, or creates a node holding it, is refused
/// with the refusal's name and words. `None` for every other field.
pub fn world_only(field: u64) -> Option<(&'static str, &'static str)> {
    match field {
        crate::bodies::F_DEFAULT_FAMILY => Some((
            crate::bodies::DEFAULT_FAMILY_REFUSED,
            "what the default body is made of is written only by the world",
        )),
        crate::arrival::F_POINT => Some((
            crate::arrival::POINT_REFUSED,
            "where the world's host puts new Souls is written only by the world",
        )),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_number_is_kept_twice_on_the_same_nodes() {
        for (i, a) in RESERVED.iter().enumerate() {
            for b in &RESERVED[..i] {
                assert!(
                    a.n != b.n || (a.on != b.on && a.on != On::Thing && b.on != On::Thing),
                    "{} and {} both take {}",
                    a.name,
                    b.name,
                    a.n
                );
            }
        }
    }

    #[test]
    fn words_are_a_things_and_an_activitys_members_are_not_words() {
        use crate::activity::{F_EXPIRES, F_MEMBERS, F_REVISION, F_STATE};
        use crate::encode::Value;
        use std::collections::BTreeMap;
        let thing = BTreeMap::from([(2, Value::Bytes(b"eden-bench".to_vec()))]);
        for field in WORDS {
            assert!(sets_words(&thing, field), "{field} on a thing");
        }
        assert!(!sets_words(&thing, 13), "a thing's slots are not words");
        for field in WORDS.into_iter().chain([crate::tint::F_TINT]) {
            assert!(
                sets_appearance(&thing, field),
                "{field} is how a thing looks or is named"
            );
        }
        assert!(
            !sets_words(&thing, crate::tint::F_TINT),
            "a tint is not words"
        );
        assert!(
            !sets_appearance(&thing, 13),
            "a thing's slots are not its appearance"
        );
        let activity = BTreeMap::from([
            (F_REVISION, Value::Uint(1)),
            (F_STATE, Value::Uint(2)),
            (F_EXPIRES, Value::Uint(0)),
            (F_MEMBERS, Value::Array(Vec::new())),
        ]);
        assert_eq!(F_MEMBERS, 4);
        assert!(!sets_words(&activity, F_MEMBERS), "an activity's members");
        assert!(
            !sets_appearance(&activity, F_MEMBERS),
            "an activity's members"
        );
    }

    #[test]
    fn engine_fields_on_things_sit_outside_the_entries_range() {
        for f in RESERVED.iter().filter(|f| f.on == On::Thing) {
            assert!(
                !ENTRY_FIELDS.contains(&f.n),
                "{} = {} is in the entries' range",
                f.name,
                f.n
            );
        }
        const { assert!(crate::edit::DOOR_GEOMETRY >= ENGINE_THING_FIELDS) };
    }
}
