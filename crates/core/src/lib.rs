//! The rules of the game: pieces, the board, kicks, the randomizers and the game state machine.
//!
//! Pure and integer-only, on a clock the caller passes: nothing here reads a time or a chance of its own, so the
//! same seed, settings and inputs at the same times give the same game on every target (docs/DESIGN.md, 5).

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
    Timing, TopOut, ABOVE_ROWS, PREVIEW_MAX,
};
pub use kicks::{kick_offsets, Kicks};
pub use piece::{Active, Dir, Piece, Rot, Turn};
pub use queue::{Queue, Randomizer};
pub use rng::Rng;

/// Game time: microseconds since the session's start. Inputs arrive in whole milliseconds.
pub type Micros = u64;
pub const MS: Micros = 1_000;
pub const SECOND: Micros = 1_000_000;
/// Bumped whenever a change would make an old replay play differently. 2: the I enters in the T's flat row,
/// garbage at the moment a piece enters goes in under it, and a one-shot action acts on every key's press. 3 (0.3.2):
/// pieces enter above the field and must lock inside it (`Rules::enter_above`).
pub const ENGINE_VERSION: u16 = 3;
/// The oldest engine whose replays and suspended runs still play: engine 2's play with `Rules::enter_above` off,
/// exactly as they were recorded (DESIGN.md 7.9).
pub const ENGINE_OLDEST: u16 = 2;

/// Whether the games of `engine` enter their pieces above the field (`Rules::enter_above`): from engine 3 on.
pub const fn enters_above(engine: u16) -> bool {
    engine >= 3
}
