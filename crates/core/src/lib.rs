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
/// pieces enter above the field and must lock inside it (`Rules::enter_above`). 4 (0.3.4): a direction pressed
/// while no piece is in play and still held when the next one enters moves it one column as it enters; the Arcade
/// control style (`Command::Drop`, `Command::Lock`). 5 (0.3.7): DAS, ARR and DCD count whole frames of a 60th of a
/// second (`counts_frames`). 6 (0.3.9): a lock ends the game only when the whole piece lies above the field
/// (`Rules::whole_lock_out`), and rubble that pushes any of the stack past the rows over the field pushes it out.
/// 7 (0.3.11): the height setting's first choice, its default, is 22 rows again (the owner's ruling of 2026-12-21);
/// 20 rows is no longer offered, and only engine 6's runs keep it (`first_height`). 8 (0.3.12, never published): an
/// Arcade control style in whole frames, by delays of its own; none of its runs plays any more (`plays`). 9 (0.3.13):
/// the Arcade control style has turns and kicks of its own (`turns_arcade`), and all else is the player's.
pub const ENGINE_VERSION: u16 = 9;
/// The oldest engine whose replays and suspended runs still play: engine 2's play with `Rules::enter_above` off,
/// exactly as they were recorded (DESIGN.md 7.9).
pub const ENGINE_OLDEST: u16 = 2;

/// Whether the replays and suspended runs of `engine` still play: not those of one newer than this, older than
/// ENGINE_OLDEST, or engine 8's.
pub const fn plays(engine: u16) -> bool {
    engine >= ENGINE_OLDEST && engine <= ENGINE_VERSION && engine != 8
}

/// Whether the games of `engine` enter their pieces above the field (`Rules::enter_above`): from engine 3 on.
pub const fn enters_above(engine: u16) -> bool {
    engine >= 3
}

/// Whether the games of `engine` keep a direction pressed before a piece entered for it (engine 4 on): a press
/// while no piece is in play, still held and not yet past DAS as the next piece enters, moves it one column then.
pub const fn keeps_early_shift(engine: u16) -> bool {
    engine >= 4
}

/// Whether the games of `engine` count DAS, ARR and DCD in whole frames of a 60th of a second, on one grid from the
/// session's start (engine 5 on: `game_handling::Timing::Frames`); before, in microseconds.
pub const fn counts_frames(engine: u16) -> bool {
    engine >= 5
}

/// Whether the games of `engine` end at a lock only when the whole piece lies above the field (engine 6 on:
/// `Rules::whole_lock_out`); before, when any cell of it did.
pub const fn locks_out_whole(engine: u16) -> bool {
    engine >= 6
}

/// The field's height in the games of `engine` at the height setting's first choice, its default: 20 rows in engine
/// 6 (0.3.9 and 0.3.10), 22 before it and from engine 7 on (a replay keeps the setting's choice, not its rows).
pub const fn first_height(engine: u16) -> u8 {
    if engine == 6 {
        20
    } else {
        22
    }
}

/// Whether the runs of `engine` may be given rubble from outside, kept in their replays beside the key events (engine
/// 7 on: DESIGN.md 17.2).
pub const fn carries_outside(engine: u16) -> bool {
    engine >= 7
}

/// Whether the games of `engine` may be played in the Arcade control style (engine 4 on: `Command::Drop`,
/// `Command::Lock`).
pub const fn knows_arcade(engine: u16) -> bool {
    engine >= 4
}

/// Whether the Arcade style has turns and kicks of its own in the games of `engine` (engine 9 on: `Rules::arcade`);
/// before, it was what the two drop keys mean alone.
pub const fn turns_arcade(engine: u16) -> bool {
    engine >= 9
}
