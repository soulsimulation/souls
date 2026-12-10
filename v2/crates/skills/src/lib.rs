//! The built-in skills (Engine v2 T9, #2663; `v2/docs/bodies.md`). They touch the world only through
//! `replica::host::Host`, the same interface a creator's module will have, and this crate depends on `replica`
//! alone: the world's state lives in `sim`, which it cannot name. `scan` checks what the compiler cannot refuse.
#![forbid(unsafe_code)]
// No float in what a skill decides (lane note 4; K14).
#![deny(clippy::float_arithmetic)]

pub mod close;
/// The form runner (F1, #2766).
pub mod form_runner;
/// The three standing orders (B7, #2726).
pub mod orders;
/// Once round a held point: the legs of a move that goes round its contact (#7374).
pub mod round;
/// N7's walk through the host (T9b #3120).
pub mod route;
pub mod scan;
pub mod walk;

/// The existing B15 recorded body-choice and admitted catalogue interface.
pub mod wear;
/// The wind-down, the one move the world starts on a body (B16, #2751).
pub mod wind_down;
