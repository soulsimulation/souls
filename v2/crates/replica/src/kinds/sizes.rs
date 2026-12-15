//! Body sizes and floaters as kind data (Engine v2 B12, #2743). A body's family kind states its size class, its
//! height and how it answers the controller's walk: on its feet, or hovering a set height over the surface below.
//!
//! - **Size classes** are a short fixed list ([`Size`]), each a radius. The walkable ground bakes the radius in, so
//!   the ground is cut once per class, never per body: a body of any radius takes the class at or above it
//!   ([`Size::for_radius`]), and one wider than the largest is refused (`body-too-large`).
//! - **The kind's fields** (section 3, by name): `size`, an enum of the class names; `height`, the body's height in
//!   whole mm; and `hover`, the height it is held above its surface in whole mm (0 or absent: it stands). A floater
//!   walks on a surface like any walker, crosses nothing a walker of its class cannot, and its height is part of its
//!   pose: `Support::Surface` with that height (T4 rule 6, settled at reconciliation), which the viewer draws.
//! - Not here: flying and swimming, custom meshes (B13), reach and seat height from the height (a later task reads
//!   [`Build::height_mm`]).

use super::{KindDef, Type};
use crate::effects::Refusal;
use crate::encode::Value;
use crate::ids::Id;
use crate::pose::Support;

type R<T> = Result<T, Refusal>;

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

/// A body's size class: what its walkable ground is cut for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Size {
    /// 0.2 m.
    Small,
    /// 0.28 m, today's walking body.
    Standard,
    /// 0.39 m (#6268): a body about 0.78 m wide, which fits Eden's 900 mm doors and its 790 to 950 mm stairs.
    Medium,
    /// 0.5 m.
    Large,
    /// 1.3 m, for explicitly admitted larger released bodies.
    Giant,
}

impl Size {
    /// Every class, smallest first.
    pub const ALL: [Size; 5] = [
        Size::Small,
        Size::Standard,
        Size::Medium,
        Size::Large,
        Size::Giant,
    ];

    /// The class's radius, mm.
    pub const fn radius_mm(self) -> i64 {
        match self {
            Size::Small => 200,
            Size::Standard => 280,
            Size::Medium => 390,
            Size::Large => 500,
            Size::Giant => 1_300,
        }
    }

    /// How much further than a standard body this class reaches, mm (#6521): every reach is counted from the body's
    /// edge, so it grows by the class's radius less the standard radius. Never below 0: a small body reaches as far
    /// as a standard one.
    pub const fn reach_more_mm(self) -> i64 {
        let more = self.radius_mm() - Size::Standard.radius_mm();
        if more > 0 { more } else { 0 }
    }

    /// The least distance between the centres of a body of this class and one of `other` at rest, mm: both radii,
    /// a small body counted as standard (two standard bodies, or a small and a standard, keep 560 mm). Births, the
    /// make-way's step aside and step back, and a restart's placing keep each pair of bodies this far apart.
    pub const fn apart_mm(self, other: Size) -> i64 {
        let least = Size::Standard.radius_mm();
        let (a, b) = (self.radius_mm(), other.radius_mm());
        (if a > least { a } else { least }) + (if b > least { b } else { least })
    }

    /// The room a place granted to a body of this class keeps from a body of `other` holding or standing at another
    /// place, mm (`sim::spots`, #5605): two standard bodies keep both radii, any other pair both radii and 140 mm
    /// more. A shape's places are spaced by it (`crate::arrange::around_sized`, #7081).
    pub const fn room_mm(self, other: Size) -> i64 {
        let sum = self.radius_mm() + other.radius_mm();
        match (self, other) {
            (Size::Standard, Size::Standard) => sum,
            _ => sum + 140,
        }
    }

    /// The class's name, as a kind's `size` field gives it.
    pub fn name(self) -> &'static str {
        match self {
            Size::Small => "small",
            Size::Standard => "standard",
            Size::Medium => "medium",
            Size::Large => "large",
            Size::Giant => "giant",
        }
    }

    /// The class of that name (`size-unknown`).
    pub fn from_name(name: &str) -> R<Size> {
        Size::ALL
            .into_iter()
            .find(|s| s.name() == name)
            .ok_or(())
            .or_else(|()| refuse("size-unknown", format!("no size class {name:?}")))
    }

    /// The smallest class whose radius is at least `mm` (rounded up), or `body-too-large`.
    pub fn for_radius(mm: i64) -> R<Size> {
        Size::ALL
            .into_iter()
            .find(|s| s.radius_mm() >= mm)
            .ok_or(())
            .or_else(|()| {
                refuse(
                    "body-too-large",
                    format!(
                        "a radius of {mm} mm is over the largest class's {} mm",
                        Size::Giant.radius_mm()
                    ),
                )
            })
    }
}

/// What a family's kind says of its body's size: its class, height, hover and optional grip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Build {
    pub size: Size,
    /// Head to foot, mm.
    pub height_mm: i64,
    /// Held this far above the surface below it, mm; 0 stands.
    pub hover_mm: i64,
    /// A floating body's stated grip above the surface, mm. Absent means 300 mm below its root.
    pub grip_mm: Option<i64>,
}

impl Build {
    /// The explicit existing default when no body hash was recorded.
    pub const STANDARD: Build = Build {
        size: Size::Standard,
        height_mm: 1_750,
        hover_mm: 0,
        grip_mm: None,
    };

    /// Reads a family kind's `size`, `height` and optional `hover` and `grip` defaults. A required field missing, of another type
    /// or out of range is refused as `family-size`.
    pub fn of(kind: &KindDef) -> R<Build> {
        let field = |name: &str| kind.state.values().find(|f| f.name.as_str() == name);
        let bad = |what: &str| refuse("family-size", format!("{}: {what}", kind.name.as_str()));
        let size = match field("size") {
            Some(f) => match (&f.ty, &f.default) {
                (Type::Enum(_), Value::Text(t)) => Size::from_name(t.as_str())?,
                _ => return bad("size is an enum of size classes"),
            },
            None => return bad("no size field"),
        };
        let mm = |name: &str, need: bool| match field(name) {
            None if !need => Ok(0),
            Some(f) => match (&f.ty, &f.default) {
                (Type::Int, Value::Uint(v)) => i64::try_from(*v).or(Err(())),
                _ => Err(()),
            },
            None => Err(()),
        };
        let Ok(height_mm) = mm("height", true) else {
            return bad("height is a whole number of mm");
        };
        let Ok(hover_mm) = mm("hover", false) else {
            return bad("hover is a whole number of mm");
        };
        if height_mm == 0 {
            return bad("height is more than nothing");
        }
        if hover_mm.checked_mul(1000).is_none() {
            return bad("hover is too high");
        }
        let grip_mm = if field("grip").is_some() {
            match mm("grip", true) {
                Ok(n) if n > 0 && n.checked_mul(1000).is_some() => Some(n),
                _ => return bad("grip is a positive whole number of mm"),
            }
        } else {
            None
        };
        Ok(Build {
            size,
            height_mm,
            hover_mm,
            grip_mm,
        })
    }

    /// Its support on `surface`: standing (height 0) or hovering at its height, in µm.
    pub fn support(self, surface: Id) -> Support {
        Support::Surface {
            surface,
            height: self.hover_mm * 1000,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Size;

    /// #6376: two bodies' least distance at rest is both radii, a small body counted as standard.
    #[test]
    fn apart_is_both_radii_a_small_body_counted_as_standard() {
        for (a, b, mm) in [
            (Size::Standard, Size::Standard, 560),
            (Size::Medium, Size::Medium, 780),
            (Size::Standard, Size::Large, 780),
            (Size::Small, Size::Small, 560),
            (Size::Small, Size::Standard, 560),
            (Size::Standard, Size::Giant, 1_580),
            (Size::Large, Size::Medium, 890),
        ] {
            assert_eq!(a.apart_mm(b), mm, "{a:?} with {b:?}");
            assert_eq!(b.apart_mm(a), mm, "{b:?} with {a:?}");
        }
    }
}
