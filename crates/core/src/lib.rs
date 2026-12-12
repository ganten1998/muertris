//! The rules of the game: pieces, the board, kicks, the randomizers and the game state machine.
//!
//! Pure and integer-only, on a clock the caller passes: nothing here reads a time or a chance of its own, so the
//! same seed, settings and inputs at the same times give the same game on every target (docs/DESIGN.md, 5).
//!
//! Skeleton: every public type and signature of DESIGN.md 5.1 is here; the bodies that are still placeholders
//! say so, and lane L1 fills them in.

#![no_std]
#![forbid(unsafe_code)]

pub mod board;
pub mod game;
pub mod kicks;
pub mod piece;
pub mod queue;
pub mod rng;

pub use board::{Board, Cell, RowMask, COLS, ROWS, VISIBLE_DEFAULT, VISIBLE_MAX, VISIBLE_MIN};
pub use game::{
    Command, Event, Game, Gravity, HeldInput, LockReport, MoveResets, Phase, Rules, Sink, SoftDrop, Spin, SpinRule,
    Timing, TopOut, PREVIEW_MAX,
};
pub use kicks::{kick_offsets, Kicks};
pub use piece::{Active, Dir, Piece, Rot, Turn};
pub use queue::{Queue, Randomizer};
pub use rng::Rng;

/// Game time: microseconds since the session's start. Inputs arrive in whole milliseconds.
pub type Micros = u64;
pub const MS: Micros = 1_000;
pub const SECOND: Micros = 1_000_000;
/// Bumped whenever a change would make an old replay play differently.
pub const ENGINE_VERSION: u16 = 1;
