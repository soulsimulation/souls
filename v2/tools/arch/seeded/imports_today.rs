// Seeded (K14, #2648): a v2 crate that reads one of today's packages. v2/tools/arch/check.mjs must fail it by
// `v2-imports-today`, as if it were crates/sim/src/ground/legacy.rs. Never compiled, so the path it names need not exist
// (#6563: it names no real package, so deleting old packages never touches it).
pub const BRIDGE: &str = include_str!("../../../../../packages/example/src/bridge.ts");
