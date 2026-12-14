//! What the open ground is made of, for the page to colour it by (#8148): one field of the open ground's node, the
//! name of a ground palette as `souls:<palette>` (an import writes it, `import_eden::F_GROUND_PALETTE`; a creator's
//! edit may set it). Display only, like the sky's palette: no rule reads it. A named area with its own ground cover
//! keeps drawing over it.
//!
//! The palettes are one list, `content/ground/palettes.json`, which the page draws and the creator client offers.
//! A set of the field is checked as it is written ([`check`]): on the open ground only, and a palette of that list or
//! the empty list, which reads as none (the page's default), so an undo can take back a batch that added the field
//! (`edit::claims::neutral`). Anything else is refused by name with the list. A place that carries the field is checked
//! the same way; rows and a link's row into it are refused. Only an edit writes it, and only the world's creator
//! edits (`edit::claims::admits`); a Soul's act writes its kind's own state fields, never this one.
//!
//! "The open ground" is any node whose kind's name ends `:ground` (`arrival::is_ground`). The page colours the ground
//! only from such a node that has tiles (field 25), so a set on a creator-defined `x:ground`, or on a flat world's
//! ground with no tiles, is accepted and draws nothing.

use crate::encode::Value;

/// The ground palette field, on the open ground's node.
pub const F_GROUND_PALETTE: u64 = 103;
/// A set of the palette that is not a palette of the list (or none), or not on the open ground.
pub const UNKNOWN: &str = "edit.ground-palette-unknown";

/// The palettes, as the one list has them.
const LIST: &str = include_str!("../../../../content/ground/palettes.json");

/// The palette names, in the list's order.
pub fn palettes() -> impl Iterator<Item = &'static str> {
    LIST.split('"').skip(1).step_by(2)
}

/// The value the field reads as unset: no palette, the page's default.
pub fn unset() -> Value {
    Value::Array(Vec::new())
}

/// Whether `to` may be written to `field` of a node of `kind`: any write to another field may; the palette field
/// takes `souls:<palette>` or [`unset`], on the open ground only. Otherwise the refusal's words.
pub fn check(field: u64, kind: &str, to: &Value) -> Result<(), String> {
    if field != F_GROUND_PALETTE {
        return Ok(());
    }
    if !crate::arrival::is_ground(kind) {
        return Err(format!(
            "the ground's palette is set on the open ground, not on {}",
            crate::world_model::plain(kind)
        ));
    }
    match to {
        Value::Array(rows) if rows.is_empty() => Ok(()),
        Value::Text(n)
            if n.as_str()
                .strip_prefix("souls:")
                .is_some_and(|p| palettes().any(|x| x == p)) =>
        {
            Ok(())
        }
        _ => Err(format!(
            "the ground's palette is souls:<palette>, one of {}",
            palettes().collect::<Vec<_>>().join(", ")
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::encode::Name;

    fn text(t: &str) -> Value {
        Value::Text(Name::new(t).unwrap())
    }

    #[test]
    fn the_list_is_the_nine_palettes_the_page_draws() {
        assert_eq!(
            palettes().collect::<Vec<_>>(),
            [
                "grass", "desert", "dust", "sand", "snow", "rock", "garden", "playa", "meadow"
            ]
        );
    }

    #[test]
    fn a_palette_of_the_list_or_none_is_set_on_the_open_ground_alone() {
        assert_eq!(
            check(F_GROUND_PALETTE, "eden:ground", &text("souls:desert")),
            Ok(())
        );
        assert_eq!(check(F_GROUND_PALETTE, "eden:ground@3", &unset()), Ok(()));
        let unknown = check(F_GROUND_PALETTE, "eden:ground", &text("souls:lava")).unwrap_err();
        assert!(unknown.contains("grass, desert"), "{unknown}");
        assert!(check(F_GROUND_PALETTE, "eden:ground", &text("desert")).is_err());
        assert!(check(F_GROUND_PALETTE, "eden:ground", &Value::Uint(1)).is_err());
        assert!(check(F_GROUND_PALETTE, "eden:bench", &text("souls:desert")).is_err());
        assert_eq!(
            check(F_GROUND_PALETTE + 1, "eden:bench", &Value::Uint(1)),
            Ok(())
        );
    }
}
