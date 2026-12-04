//! The shared world-pose tilt test for held geometry (#5521). This does not enable a geometry reader.

use crate::pose::{PoseRefusal, Quat, UNIT, Vec3};

/// Centre and three half-axis vectors in the thing's frame, whole mm. Written when a held load comes to rest.
pub const F_HELD_BOX: u64 = 152;

/// Whether the frame's up or +x is more than 1/1024 off level. `turn` is the actual composed world turn,
/// not the kind's intended carry turn. Exact yaw is level; the input quaternion is never rewritten.
pub fn tilted(turn: Quat) -> Result<bool, PoseRefusal> {
    let up = turn.rotate(Vec3::new(0, UNIT, 0))?;
    let x = turn.rotate(Vec3::new(UNIT, 0, 0))?;
    let square = |v: i64| i128::from(v) * i128::from(v);
    let off = square(up.x) + square(up.y - UNIT) + square(up.z);
    Ok(off > square(UNIT / 1024) || x.y.abs() > UNIT / 1024)
}
