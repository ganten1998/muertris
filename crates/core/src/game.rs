//! The game state machine: a piece enters, falls, moves, turns, locks; rows clear; the next piece enters.
//!
//! Time is passed in: `advance(t)` runs every deadline at or before `t`, each at its own moment, so the result is
//! the same however often the caller advances (DESIGN.md 5.2, "the determinism contract").

use crate::board::{Board, RowMask, VISIBLE_DEFAULT};
use crate::kicks::Kicks;
use crate::piece::{Active, Dir, Piece, Turn};
use crate::queue::{Queue, Randomizer};
use crate::{Micros, MS, SECOND};

pub const PREVIEW_MAX: usize = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Gravity {
    /// Pieces fall only by soft or hard drop.
    None,
    /// One row every so many microseconds (at least 1).
    Every(Micros),
    /// A piece is at the floor the moment it enters or moves (the fastest gravity).
    Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoftDrop {
    /// Gravity times this factor (1..=40); with Gravity::None, from one row a second.
    Factor(u8),
    /// To the floor at once, without locking.
    Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MoveResets {
    Limit(u8),
    Unlimited,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum SpinRule {
    /// Twists of the T piece by the corner rule.
    #[default]
    TPiece = 0,
    /// The T piece as above, and any other piece that rotated into a place it cannot leave (a mini twist).
    AllPieces = 1,
    Off = 2,
}

/// What stays fixed for a whole game.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rules {
    /// VISIBLE_MIN..=VISIBLE_MAX, default 22.
    pub visible_rows: u8,
    pub kicks: Kicks,
    /// 180 rotation allowed.
    pub half_turns: bool,
    pub hold: bool,
    /// A rotation held as a piece enters turns it.
    pub initial_rotation: bool,
    /// Hold held as a piece enters swaps it.
    pub initial_hold: bool,
    pub randomizer: Randomizer,
    pub spins: SpinRule,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            visible_rows: VISIBLE_DEFAULT,
            kicks: Kicks::Standard,
            half_turns: true,
            hold: true,
            initial_rotation: false,
            initial_hold: false,
            randomizer: Randomizer::Bag7,
            spins: SpinRule::TPiece,
        }
    }
}

/// What a mode may change between pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Timing {
    pub gravity: Gravity,
    pub lock_delay: Micros,
    pub move_resets: MoveResets,
    /// Entry delay after a lock that cleared nothing.
    pub entry_delay: Micros,
    /// Entry delay after a clear's rows have gone.
    pub clear_entry_delay: Micros,
    /// How long full rows stay before they collapse.
    pub clear_delay: Micros,
}

impl Default for Timing {
    fn default() -> Timing {
        Timing {
            gravity: Gravity::Every(SECOND),
            lock_delay: 500 * MS,
            move_resets: MoveResets::Limit(15),
            entry_delay: 0,
            clear_entry_delay: 0,
            clear_delay: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Command {
    Shift(Dir),
    ShiftToWall(Dir),
    /// Soft drop starts (Some) or stops (None).
    SoftDrop(Option<SoftDrop>),
    HardDrop,
    Rotate(Turn),
    Hold,
}

/// What the player holds as the next piece enters (initial rotation and initial hold).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct HeldInput {
    pub turn: Option<Turn>,
    pub hold: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TopOut {
    /// The next piece had no room to enter.
    BlockOut,
    /// A piece locked wholly above the visible rows and cleared nothing.
    LockOut,
    /// Garbage pushed the stack, or the piece, past the top.
    PushedOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Phase {
    Ready,
    Falling,
    Entry,
    Clearing,
    Over(TopOut),
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Spin {
    #[default]
    None = 0,
    Mini = 1,
    Full = 2,
}

/// What one lock did. A difficult clear is four lines, or any clear with a twist.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LockReport {
    pub piece: Piece,
    pub at: Micros,
    pub lines: u8,
    pub cleared: RowMask,
    pub garbage_cleared: u8,
    pub spin: Spin,
    /// Clearing locks in a row before this one (0: the first of a chain). 0 when lines == 0.
    pub combo: u16,
    /// Difficult clears in a row, this one counted (0 when this clear was not difficult or cleared nothing).
    pub streak: u16,
    /// This difficult clear followed another with no easy clear between.
    pub streak_bonus: bool,
    pub clean_board: bool,
    pub soft_rows: u8,
    pub hard_rows: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// A piece entered. `from_hold`: it came out of hold (a hold, or an initial hold).
    Spawned {
        piece: Piece,
        from_hold: bool,
        initial_turn: Option<Turn>,
    },
    Shifted {
        dir: Dir,
        columns: u8,
    },
    /// Fell one row by gravity or soft drop (`soft`), or several at once under Instant gravity.
    Fell {
        rows: u8,
        soft: bool,
    },
    Rotated {
        turn: Turn,
        kick: u8,
    },
    Held {
        piece: Piece,
    },
    Landed,
    Locked(LockReport),
    Collapsed {
        rows: u8,
    },
    Garbage {
        rows: u8,
    },
    ToppedOut(TopOut),
    BoardRestarted,
}

/// Where the game sends its events, in the order they happen.
pub trait Sink {
    fn event(&mut self, e: &Event);
}

impl Sink for () {
    fn event(&mut self, _: &Event) {}
}

/// The version byte of `encode`'s snapshot.
const SNAPSHOT_VERSION: u8 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Game {
    rules: Rules,
    timing: Timing,
    seed: u64,
    start: Micros,
    now: Micros,
    phase: Phase,
    board: Board,
    queue: Queue,
    active: Option<Active>,
    hold: Option<Piece>,
    hold_used: bool,
    held_input: HeldInput,
    soft: Option<SoftDrop>,
    clearing: RowMask,
    lock_due: Option<Micros>,
    pieces: u32,
    lines: u32,
    combo: Option<u16>,
    streak: u16,
    spawns: u32,
    revision: u32,
}

impl Game {
    pub const SNAPSHOT_MAX: usize = 1024;

    /// A new game on an empty board. Nothing happens before `start` (Phase::Ready until then).
    pub fn new(rules: Rules, timing: Timing, seed: u64, start: Micros) -> Game {
        Game::with_board(rules, timing, seed, start, Board::new())
    }

    /// The same with a board the caller prepared (the dig mode's rubble, practice).
    pub fn with_board(rules: Rules, timing: Timing, seed: u64, start: Micros, board: Board) -> Game {
        Game {
            rules,
            timing,
            seed,
            start,
            now: 0,
            phase: Phase::Ready,
            board,
            queue: Queue::new(rules.randomizer, seed),
            active: None,
            hold: None,
            hold_used: false,
            held_input: HeldInput::default(),
            soft: None,
            clearing: 0,
            lock_due: None,
            pieces: 0,
            lines: 0,
            combo: None,
            streak: 0,
            spawns: 0,
            revision: 0,
        }
    }

    /// Runs every deadline at or before `t`, each at its own time, in time order: Ready's end, gravity rows,
    /// the lock, entry delay, the clear's collapse. A `t` earlier than `now()` does nothing.
    pub fn advance(&mut self, t: Micros, sink: &mut dyn Sink) {
        // Placeholder (lane L1): only the clock moves.
        let _ = sink;
        if t > self.now {
            self.now = t;
        }
    }

    /// The earliest moment `advance` has something to do; None when nothing is pending.
    pub fn next_deadline(&self) -> Option<Micros> {
        // Placeholder (lane L1).
        None
    }

    /// Advances to `t`, then applies the command at `t`. Whether it changed anything.
    pub fn command(&mut self, t: Micros, cmd: Command, sink: &mut dyn Sink) -> bool {
        self.advance(t, sink);
        // Placeholder (lane L1): soft drop is kept whatever the phase; nothing else acts yet.
        if let Command::SoftDrop(s) = cmd {
            self.soft = s;
        }
        false
    }

    /// What the player holds now, for the next piece to enter.
    pub fn set_held_input(&mut self, held: HeldInput) {
        self.held_input = held;
    }

    /// Advances to `t`, then the mode's new timing: gravity at once, the rest from their next use.
    pub fn set_timing(&mut self, t: Micros, timing: Timing, sink: &mut dyn Sink) {
        self.advance(t, sink);
        self.timing = timing;
    }

    /// Advances to `t`, then garbage rows from the bottom, `holes[0]` lowest. The piece in play rides up
    /// with the stack; ToppedOut(PushedOut) when anything passes the top.
    pub fn add_garbage(&mut self, t: Micros, holes: &[u8], sink: &mut dyn Sink) {
        self.advance(t, sink);
        // Placeholder (lane L1): no riding piece, no top out, no Garbage event yet.
        for &h in holes {
            self.board.push_garbage_row(h);
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// After a top out (or at any time): a fresh board and play goes on with the next piece (calm modes).
    pub fn restart_board(&mut self, t: Micros, board: Board, sink: &mut dyn Sink) {
        self.advance(t, sink);
        self.board = board;
        self.combo = None;
        self.streak = 0;
        self.revision = self.revision.wrapping_add(1);
        sink.event(&Event::BoardRestarted);
    }

    /// Ends the game at `t` (a goal reached, time up, the player quit): Phase::Stopped.
    pub fn stop(&mut self, t: Micros) {
        self.advance(t, &mut ());
        self.phase = Phase::Stopped;
        self.revision = self.revision.wrapping_add(1);
    }

    pub fn now(&self) -> Micros {
        self.now
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn rules(&self) -> &Rules {
        &self.rules
    }

    pub fn timing(&self) -> &Timing {
        &self.timing
    }

    pub fn board(&self) -> &Board {
        &self.board
    }

    pub fn active(&self) -> Option<Active> {
        self.active
    }

    /// Where a hard drop would put the piece in play.
    pub fn ghost(&self) -> Option<Active> {
        let mut a = self.active?;
        while self.board.fits(&a.moved(0, -1)) {
            a = a.moved(0, -1);
        }
        Some(a)
    }

    pub fn hold(&self) -> Option<Piece> {
        self.hold
    }

    /// Hold allowed by the rules and not yet used by this piece.
    pub fn hold_available(&self) -> bool {
        self.rules.hold && !self.hold_used
    }

    /// The i-th piece to come, for i < PREVIEW_MAX.
    pub fn next(&self, i: usize) -> Piece {
        self.queue.peek(i)
    }

    /// The rows waiting to collapse (Phase::Clearing), else 0.
    pub fn clearing(&self) -> RowMask {
        self.clearing
    }

    pub fn grounded(&self) -> bool {
        self.active.is_some_and(|a| !self.board.fits(&a.moved(0, -1)))
    }

    pub fn lock_due(&self) -> Option<Micros> {
        self.lock_due
    }

    pub fn soft_drop(&self) -> Option<SoftDrop> {
        self.soft
    }

    pub fn pieces(&self) -> u32 {
        self.pieces
    }

    pub fn lines(&self) -> u32 {
        self.lines
    }

    /// The running combo after the last lock (None after a lock that cleared nothing).
    pub fn combo(&self) -> Option<u16> {
        self.combo
    }

    pub fn streak(&self) -> u16 {
        self.streak
    }

    pub fn spawns(&self) -> u32 {
        self.spawns
    }

    /// Bumped by every change of anything a screen draws.
    pub fn revision(&self) -> u32 {
        self.revision
    }

    /// The whole state as bytes (suspend, undo, digests). `out` must hold SNAPSHOT_MAX bytes.
    pub fn encode(&self, out: &mut [u8]) -> usize {
        // Placeholder (lane L1): the version byte, the seed and the clock, not yet every field.
        let mut n = 0;
        let mut put = |bytes: &[u8]| {
            let end = (n + bytes.len()).min(out.len());
            out[n..end].copy_from_slice(&bytes[..end - n]);
            n = end;
        };
        put(&[SNAPSHOT_VERSION]);
        put(&self.seed.to_le_bytes());
        put(&self.start.to_le_bytes());
        put(&self.now.to_le_bytes());
        n
    }

    pub fn decode(bytes: &[u8]) -> Option<Game> {
        // Placeholder (lane L1): refuses everything until the snapshot holds every field.
        let _ = bytes;
        None
    }

    /// FNV-1a (32-bit) of `encode`'s bytes: replays and tests compare it.
    pub fn digest(&self) -> u32 {
        let mut buf = [0u8; Game::SNAPSHOT_MAX];
        let n = self.encode(&mut buf);
        buf[..n].iter().fold(0x811c_9dc5u32, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_documented_ones() {
        let r = Rules::default();
        assert_eq!((r.visible_rows, r.kicks, r.half_turns, r.hold), (22, Kicks::Standard, true, true));
        let t = Timing::default();
        assert_eq!(t.gravity, Gravity::Every(SECOND));
        assert_eq!(t.move_resets, MoveResets::Limit(15));
    }

    #[test]
    fn a_new_game_waits_for_its_start() {
        let g = Game::new(Rules::default(), Timing::default(), 1, 0);
        assert_eq!(g.phase(), Phase::Ready);
        assert_eq!(g.digest(), g.clone().digest());
    }

    #[test]
    #[ignore = "pending: lane L1 writes the state machine (DESIGN.md 5.3)"]
    fn the_first_piece_enters_at_start() {
        let mut g = Game::new(Rules::default(), Timing::default(), 1, 0);
        g.advance(0, &mut ());
        assert_eq!(g.phase(), Phase::Falling);
        assert!(g.active().is_some());
    }
}
