//! The game state machine: a piece enters, falls, moves, turns, locks; rows clear; the next piece enters.
//!
//! Time is passed in: `advance(t)` runs every deadline at or before `t`, each at its own moment, so the result is
//! the same however often the caller advances (DESIGN.md 5.2, "the determinism contract").

use crate::board::{Board, Cell, RowMask, COLS, ROWS, VISIBLE_DEFAULT, VISIBLE_MAX, VISIBLE_MIN};
use crate::kicks::{kick_offsets, Kicks};
use crate::piece::{Active, Dir, Piece, Rot, Turn};
use crate::queue::{Queue, Randomizer, QUEUE_BYTES};
use crate::{Micros, MS, SECOND};

pub const PREVIEW_MAX: usize = 6;
/// The rows over the visible field the piece in play may use when pieces enter above it (`Rules::enter_above`):
/// a piece enters with its lowest cells in the first of them, and the play screen shows them over the well.
pub const ABOVE_ROWS: u8 = 2;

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
    /// VISIBLE_MIN..=VISIBLE_MAX, default 22 (20 in 0.3.9 and 0.3.10).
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
    /// Pieces enter above the visible rows and must lock inside them (0.3.2, engine 3; DESIGN.md 5.2, Entry and
    /// Top outs): every new game. Off: the rule before it (a piece entered in the top visible rows, and a lock was
    /// a lock out only wholly above them), kept for the replays and suspended runs of engine 2.
    pub enter_above: bool,
    /// With `enter_above`: a lock ends the game only when the whole piece lies above the field once its full rows
    /// have gone (0.3.9, engine 6; DESIGN.md 5.2, Top outs): every new game. A lock that leaves only some of its cells
    /// above plays on, those cells in the rows over the field, and rubble that pushes any of the stack past those
    /// rows ends the game. Off: any cell above ends it (engines 3 to 5).
    pub whole_lock_out: bool,
    /// The Arcade style (0.3.13, engine 9; DESIGN.md 6.3): its own states, turns and kicks, whatever `kicks` and
    /// `half_turns` say. (Its two drop rules are the keys': game-play's session.)
    pub arcade: bool,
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
            enter_above: true,
            whole_lock_out: true,
            arcade: false,
        }
    }
}

impl Rules {
    /// These rules as a game keeps them: a field in its range, and nothing the other rules decide.
    pub fn settled(self) -> Rules {
        // (a field outside the range would put the entry places off the board, or in a snapshot decode refuses)
        let rules = Rules { visible_rows: self.visible_rows.clamp(VISIBLE_MIN, VISIBLE_MAX), ..self };
        if rules.arcade {
            // (what the style decides itself; its entry and its lock out are every new game's)
            return Rules {
                kicks: Kicks::Standard,
                half_turns: false,
                enter_above: true,
                whole_lock_out: true,
                ..rules
            };
        }
        // (the lock out of the whole piece is a rule of pieces that enter above the field: the old rule has its own)
        Rules { whole_lock_out: rules.whole_lock_out && rules.enter_above, ..rules }
    }

    /// The top of what the piece in play may reach: the rows over the field the screen shows when pieces enter
    /// above it, the board's top otherwise.
    const fn ceiling(&self) -> i8 {
        if self.enter_above {
            self.visible_rows as i8 + ABOVE_ROWS as i8
        } else {
            ROWS as i8
        }
    }

    /// Whether a place of the piece in play is under the ceiling.
    fn under_ceiling(&self, a: &Active) -> bool {
        let top = self.ceiling();
        a.cells().iter().all(|&(_, y)| y < top)
    }

    /// Whether the piece in play may stand at `a` on `board`: clear of the walls, the floor and the stack, and under
    /// the ceiling (entering above, the rows over the field the screen shows are as far up as it goes: a shift, a
    /// turn or a kick that would take a cell higher does not fit). The game's own test, for a caller that works out
    /// moves without a game (the coach's solver: game-play's `finesse`).
    pub fn fits(&self, board: &Board, a: &Active) -> bool {
        board.fits(a) && self.under_ceiling(a)
    }

    /// Where `piece`'s box enters: above the field (its lowest cells in the first hidden row), or, under the old
    /// rule, with its top at the top visible row.
    pub const fn entry_place(&self, piece: Piece) -> (i8, i8) {
        if self.enter_above {
            piece.spawn_above(self.visible_rows)
        } else {
            piece.spawn(self.visible_rows)
        }
    }

    /// The rotation `piece` enters at (previews and hold show it so): the Arcade style's T, J, L, S and Z come with
    /// their flat side up.
    pub const fn entry_rot(&self, piece: Piece) -> Rot {
        match piece {
            Piece::I | Piece::O => Rot::Spawn,
            _ if self.arcade => Rot::Half,
            _ => Rot::Spawn,
        }
    }

    /// A piece entering above the field at `a` drops one row at once when the row under it is free (into the top
    /// visible row, as a piece from above it does in the modern games); under the old rule it stays where it entered.
    pub fn entry_drop(&self, board: &Board, a: Active) -> Active {
        if self.enter_above && self.fits(board, &a.moved(0, -1)) {
            a.moved(0, -1)
        } else {
            a
        }
    }

    /// The piece at `a` turned by `turn` in place, before any kick is tried. The Arcade style's S, Z and I have two
    /// states, either turn going to the other.
    pub const fn turned_in_place(&self, a: Active, turn: Turn) -> Active {
        let mut b = Active { rot: a.rot.turned(turn), ..a };
        if self.arcade {
            match (a.piece, a.rot) {
                (Piece::O, _) => b.rot = Rot::Spawn,
                (Piece::I, Rot::Spawn) | (Piece::Z, Rot::Half) => b.rot = Rot::Right,
                (Piece::I, _) => b.rot = Rot::Spawn,
                (Piece::S, Rot::Half) => b.rot = Rot::Left,
                (Piece::S | Piece::Z, _) => b.rot = Rot::Half,
                (Piece::T | Piece::J | Piece::L, _) => {}
            }
        }
        b.y += self.row(&a) - self.row(&b);
        b
    }

    /// The row the piece at `a` is on, by its box: a turn in place leaves it there. The Arcade style's T, J and L have
    /// their box a row lower at `Rot::Spawn`, so that every state of theirs stands on the same row.
    const fn row(&self, a: &Active) -> i8 {
        let sunk = self.arcade && matches!((a.piece, a.rot), (Piece::T | Piece::J | Piece::L, Rot::Spawn));
        a.y + sunk as i8
    }

    /// The piece at `a` on `board` turned by `turn`: the first kick that fits (DESIGN.md 5.2; the Arcade style's: 6.3)
    /// and its index, or None when none does or the rules refuse the turn (a half turn without `half_turns`).
    pub fn turned(&self, board: &Board, a: Active, turn: Turn) -> Option<(Active, u8)> {
        if turn == Turn::Half && !self.half_turns {
            return None;
        }
        let b = self.turned_in_place(a, turn);
        let kicks = if self.arcade { arcade_kicks(board, &b) } else { kick_offsets(self.kicks, a.piece, a.rot, turn) };
        kicks.iter().enumerate().find_map(|(i, &(dx, dy))| {
            let c = b.moved(dx, dy);
            self.fits(board, &c).then_some((c, i as u8))
        })
    }
}

/// The places the Arcade style tries for a piece turned in place to `b`, in order (DESIGN.md 6.3): there, a column
/// right, a column left. There alone for I and O, and for a T, J or L whose first taken cell, as a page is read, is
/// in the middle column of its box.
fn arcade_kicks(board: &Board, b: &Active) -> &'static [(i8, i8)] {
    const TRIED: [(i8, i8); 3] = [(0, 0), (1, 0), (-1, 0)];
    let refused = match b.piece {
        Piece::I | Piece::O => true,
        Piece::S | Piece::Z => false,
        Piece::T | Piece::J | Piece::L => {
            let mut cells = b.cells();
            cells.sort_unstable_by_key(|&(x, y)| (-y, x));
            cells.iter().find(|&&(x, y)| board.occupied(x, y)).is_some_and(|c| c.0 == b.x + 1)
        }
    };
    &TRIED[..if refused { 1 } else { 3 }]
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
    /// The Arcade style's drop key begins to work (true) or stops (engine 4): while it works the piece in play goes to
    /// rest whenever it can fall and lands there without locking, so its lock delay runs and it can still slide and
    /// turn. The rows count as soft drop rows. A lock ends it, and so does a hold of the piece in play: a key still
    /// down from the piece before does nothing to the next.
    Drop(bool),
    /// Locks the piece in play at once if it rests on the stack or the floor (the Arcade soft drop, engine 4).
    Lock,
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
    /// A piece locked wholly above the visible rows once its full rows had gone (`Rules::whole_lock_out`); with
    /// a cell still above them (`Rules::enter_above`, engines 3 to 5); under the old rule, a piece locked wholly above
    /// them and cleared nothing.
    LockOut,
    /// Garbage pushed the stack, or the piece, past the top (`Rules::whole_lock_out`: the stack past the rows over
    /// the field).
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

/// The version byte of `encode`'s snapshot of a game whose pieces enter above the field and lock out only wholly
/// above it (`Rules::whole_lock_out`, engine 6).
const SNAPSHOT_VERSION: u8 = 4;
/// The version byte of a game whose pieces enter above the field and lock out with any cell above it (engines 3 to
/// 5): their snapshot byte for byte, so their replays verify as they were recorded.
const SNAPSHOT_ANY_CELL: u8 = 3;
/// The version byte of a game under the old entry rule: the snapshot of engine 2, byte for byte, so the digests its
/// replays end on are the same and they verify as they were recorded. (The version byte is the rule: the two
/// layouts are otherwise one.)
const SNAPSHOT_CLASSIC: u8 = 2;
/// The version byte of an Arcade game (`Rules::arcade`, engine 9): the same layout, then whether its drop key works.
const SNAPSHOT_ARCADE: u8 = 5;

/// How the piece in play falls right now: the gravity, as soft drop changes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fall {
    Never,
    Every(Micros),
    /// To the floor whenever it enters or moves; `soft` when a drop key, not gravity, takes it there.
    Instant {
        soft: bool,
    },
}

/// The last successful action of the piece in play, when it was a turn (twists look at it).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct LastTurn {
    half: bool,
    /// The index of the kick that fitted (0: none was needed).
    kick: u8,
}

/// The piece in play as it entered: the moment, its entry place, and where it was once settled (the fastest fall
/// takes it to the floor as it enters). Garbage that comes at that same moment, while the piece is still where it
/// settled, goes in under it and the piece enters again over the new rows (DESIGN.md 5.2, Garbage).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Entered {
    at: Micros,
    place: Active,
    settled: Active,
}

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
    /// The Arcade style's drop key works (`Command::Drop`).
    drop: bool,
    clearing: RowMask,
    /// Set exactly while the piece in play is grounded.
    lock_due: Option<Micros>,
    /// The next gravity row, set only while the piece in play is in the air and something makes it fall.
    fall_at: Option<Micros>,
    /// When the next piece enters (Phase::Entry).
    entry_at: Option<Micros>,
    /// When the full rows collapse (Phase::Clearing).
    clear_at: Option<Micros>,
    /// Lock delay resets this piece has used since it last reached a new lowest row.
    resets: u8,
    /// The lowest row this piece has reached (`Rules::row`).
    lowest: i8,
    /// Whether this piece has been grounded since it last reached a new lowest row.
    touched: bool,
    last_turn: Option<LastTurn>,
    soft_rows: u8,
    entered: Option<Entered>,
    /// Garbage rows added while rows wait to collapse, in the order they will be pushed in.
    pending: [u8; ROWS],
    pending_len: u8,
    /// More garbage came than the board holds: whatever else happens, the stack goes past the top.
    pending_over: bool,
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
        let rules = rules.settled();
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
            drop: false,
            clearing: 0,
            lock_due: None,
            fall_at: None,
            entry_at: None,
            clear_at: None,
            resets: 0,
            lowest: 0,
            touched: false,
            last_turn: None,
            soft_rows: 0,
            entered: None,
            pending: [0; ROWS],
            pending_len: 0,
            pending_over: false,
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
        if t < self.now {
            return;
        }
        // Each deadline runs at its own moment and moves the game on (a phase ends, or the piece falls or lands),
        // so the loop ends. Only one phase is live at a time, and a falling piece has a gravity row or a lock due,
        // never both, so the order of DESIGN 5.2 for one moment follows from the phases.
        while let Some(d) = self.next_deadline() {
            if d > t {
                break;
            }
            self.now = self.now.max(d);
            self.run_deadline(sink);
        }
        self.now = t;
    }

    /// The earliest moment `advance` has something to do; None when nothing is pending.
    pub fn next_deadline(&self) -> Option<Micros> {
        match self.phase {
            Phase::Over(_) | Phase::Stopped => None,
            Phase::Ready => Some(self.start),
            Phase::Falling => match (self.fall_at, self.lock_due) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            },
            Phase::Entry => self.entry_at,
            Phase::Clearing => self.clear_at,
        }
    }

    /// Advances to `t`, then applies the command at `t`. Whether it changed anything.
    pub fn command(&mut self, t: Micros, cmd: Command, sink: &mut dyn Sink) -> bool {
        let t = t.max(self.now);
        self.advance(t, sink);
        let changed = match cmd {
            Command::SoftDrop(s) => self.set_soft(t, s, sink),
            Command::Drop(on) => self.set_drop(t, on, sink),
            _ if self.phase != Phase::Falling => false,
            Command::Shift(dir) => self.shift(t, dir, false, sink),
            Command::ShiftToWall(dir) => self.shift(t, dir, true, sink),
            Command::HardDrop => self.hard_drop(t, sink),
            Command::Lock => self.lock_grounded(t, sink),
            Command::Rotate(turn) => self.rotate(t, turn, sink),
            Command::Hold => self.hold_piece(t, sink),
        };
        // (a lock, clear or entry delay of 0 the command set going falls due at this very moment)
        self.advance(t, sink);
        changed
    }

    /// What the player holds now, for the next piece to enter.
    pub fn set_held_input(&mut self, held: HeldInput) {
        self.held_input = held;
    }

    /// Advances to `t`, then the mode's new timing: gravity at once, the rest from their next use.
    pub fn set_timing(&mut self, t: Micros, timing: Timing, sink: &mut dyn Sink) {
        let t = t.max(self.now);
        self.advance(t, sink);
        self.timing = timing;
        self.fall_changed(t, sink);
        self.advance(t, sink);
    }

    /// Advances to `t`, then garbage rows from the bottom, `holes[0]` lowest. The piece in play rides up
    /// with the stack; ToppedOut(PushedOut) when anything passes the top.
    pub fn add_garbage(&mut self, t: Micros, holes: &[u8], sink: &mut dyn Sink) {
        let t = t.max(self.now);
        self.advance(t, sink);
        if holes.is_empty() {
            return;
        }
        match self.phase {
            Phase::Over(_) | Phase::Stopped => return,
            Phase::Clearing => {
                // (pushed in after the collapse, so the rows waiting to go are not pushed past the top first)
                for &h in holes.iter().rev() {
                    if (self.pending_len as usize) < ROWS {
                        self.pending[self.pending_len as usize] = h;
                        self.pending_len += 1;
                    } else {
                        self.pending_over = true;
                    }
                }
                return;
            }
            Phase::Ready | Phase::Falling | Phase::Entry => {}
        }
        // A piece that entered at this very moment and is still where it settled does not ride up: the rows came
        // with its entry (the dig race's top-up after the clear that let it in), so it enters again over them.
        let fresh = self.entered.filter(|e| e.at == t && self.active == Some(e.settled));
        if fresh.is_some() {
            self.active = None;
        }
        // (the last hole is pushed in first, so that holes[0] ends up lowest)
        let mut rows = 0u8;
        let mut ok = true;
        for &h in holes.iter().rev() {
            rows = rows.saturating_add(1);
            if !self.push_garbage_row(h) {
                ok = false;
                break;
            }
        }
        self.bump();
        sink.event(&Event::Garbage { rows });
        if !ok {
            self.top_out(TopOut::PushedOut, sink);
        } else if let Some(e) = fresh {
            self.enter_again(t, e, sink);
        } else if self.lock_due.is_some() && !self.grounded() {
            // A piece resting on the floor now rests on the new row, which holds it up unless its hole is under
            // every cell the piece stood on: then it has left the ground and falls again from this moment, and
            // lands afresh (Landed, a new lock delay or, with no resets left, an at-once lock).
            self.lock_due = None;
            self.piece_moved(t, false, sink);
        } else if self.rules.enter_above && self.lock_due.is_none() && self.grounded() {
            // (a piece held at the ceiling while the stack rose under it: it lands on the stack)
            self.piece_moved(t, false, sink);
        }
        self.advance(t, sink);
    }

    /// After a top out (or at any time): a fresh board and play goes on with the next piece (calm modes).
    pub fn restart_board(&mut self, t: Micros, board: Board, sink: &mut dyn Sink) {
        let t = t.max(self.now);
        self.advance(t, sink);
        if self.phase == Phase::Stopped {
            return;
        }
        self.board = board;
        self.combo = None;
        self.streak = 0;
        self.clearing = 0;
        self.pending = [0; ROWS];
        self.pending_len = 0;
        self.pending_over = false;
        self.active = None;
        self.entered = None;
        self.clear_timers();
        self.bump();
        sink.event(&Event::BoardRestarted);
        // (before the start, the start itself brings the first piece)
        if self.phase == Phase::Ready {
            return;
        }
        self.hold_used = false;
        self.begin_entry(t, 0, sink);
        self.advance(t, sink);
    }

    /// Advances to `t`, then empties the board and nothing else: the piece in play stays where it is (falling again
    /// if it rested on what went), and the queue, hold, the timers and the chains go on (`BoardRestarted`, no new
    /// piece). Rows waiting to clear go with the rest (their collapse still comes, and moves nothing). The coach's
    /// drills each start on an empty field this way, at the moment of the lock before them (game-play's Escuela).
    pub fn clear_board(&mut self, t: Micros, sink: &mut dyn Sink) {
        let t = t.max(self.now);
        self.advance(t, sink);
        if matches!(self.phase, Phase::Over(_) | Phase::Stopped) {
            return;
        }
        self.board = Board::new();
        self.clearing = 0;
        self.pending = [0; ROWS];
        self.pending_len = 0;
        self.pending_over = false;
        self.bump();
        sink.event(&Event::BoardRestarted);
        if self.lock_due.is_some() && !self.grounded() {
            // (it rested on what went: in the air again from this moment, as a move off the stack leaves it)
            self.lock_due = None;
            self.piece_moved(t, false, sink);
        }
        self.advance(t, sink);
    }

    /// The `i`-th piece to come (`i < PREVIEW_MAX`) is `piece` from now on, in the place of the one the randomizer
    /// dealt there: the coach's drills come in their program's order (game-play's Escuela). The pieces behind it are
    /// the randomizer's as before.
    pub fn put_next(&mut self, i: usize, piece: Piece) {
        if i < PREVIEW_MAX && self.queue.peek(i) != piece {
            self.queue.put(i, piece);
            self.bump();
        }
    }

    /// No key held any more, the piece in play at the moment it entered (practice's undo, back there): it enters again
    /// with none, unturned, and nothing but gravity takes it down.
    pub fn let_go(&mut self) {
        self.held_input = HeldInput::default();
        self.soft = None;
        self.drop = false;
        if let Some(e) = self.entered.filter(|e| e.at == self.now && self.active == Some(e.settled)) {
            // (a piece with no room but turned keeps the turn it entered with)
            let plain = self.plain_entry(e.place.piece);
            let place = if self.fits(&plain) { plain } else { e.place };
            self.enter_again(self.now, Entered { place, ..e }, &mut ());
        }
    }

    /// Ends the game at `t` (a goal reached, time up, the player quit): Phase::Stopped.
    pub fn stop(&mut self, t: Micros) {
        self.advance(t, &mut ());
        // (a game that topped out keeps saying how it ended)
        if matches!(self.phase, Phase::Over(_) | Phase::Stopped) {
            return;
        }
        self.phase = Phase::Stopped;
        // (rows waiting to clear stay on the board as they were; they are no longer waiting)
        self.clearing = 0;
        self.clear_timers();
        self.bump();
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

    /// Whether the piece in play may stand at `a`: clear of the walls, the floor and the stack, and under the
    /// ceiling (entering above, the rows over the field the screen shows are as far up as it goes: a shift, a turn
    /// or a kick that would take a cell higher does not fit).
    fn fits(&self, a: &Active) -> bool {
        self.rules.fits(&self.board, a)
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

    /// When the piece in play locks if nothing changes; None while it is in the air.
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

    // ---- the deadlines

    fn run_deadline(&mut self, sink: &mut dyn Sink) {
        let t = self.now;
        match self.phase {
            Phase::Ready | Phase::Entry => self.spawn_next(t, sink),
            Phase::Clearing => self.collapse(t, sink),
            Phase::Falling => {
                if self.fall_at.is_some_and(|f| f <= t) {
                    self.gravity_row(t, sink);
                } else {
                    self.lock(t, 0, sink);
                }
            }
            Phase::Over(_) | Phase::Stopped => {}
        }
    }

    /// How fast a piece falls: the gravity, as soft drop held changes it.
    pub fn speed(&self) -> Gravity {
        match (self.timing.gravity, self.soft) {
            (g, None) => g,
            (Gravity::Instant, _) | (_, Some(SoftDrop::Instant)) => Gravity::Instant,
            (g, Some(SoftDrop::Factor(f))) => {
                let base = match g {
                    Gravity::Every(iv) => iv.max(1),
                    // (soft drop works without gravity too, from one row a second)
                    Gravity::None | Gravity::Instant => SECOND,
                };
                Gravity::Every(base / f.clamp(1, 40) as Micros)
            }
        }
    }

    /// The same for the piece in play, with the Arcade style's drop key.
    fn fall(&self) -> Fall {
        match self.speed() {
            _ if self.timing.gravity == Gravity::Instant => Fall::Instant { soft: false },
            _ if self.drop => Fall::Instant { soft: true },
            Gravity::Instant => Fall::Instant { soft: true },
            Gravity::Every(iv) => Fall::Every(iv.max(1)),
            Gravity::None => Fall::Never,
        }
    }

    /// The first gravity row of a piece that is in the air from `t`.
    fn first_fall(&self, t: Micros) -> Option<Micros> {
        match self.fall() {
            Fall::Every(iv) => Some(t.saturating_add(iv)),
            Fall::Never | Fall::Instant { .. } => None,
        }
    }

    /// One gravity row at `t`.
    fn gravity_row(&mut self, t: Micros, sink: &mut dyn Sink) {
        let Some(a) = self.active else {
            self.fall_at = None;
            return;
        };
        let down = a.moved(0, -1);
        if !self.board.fits(&down) {
            // (a piece in the air can always fall; landing here only keeps the loop going if it ever cannot)
            self.fall_at = None;
            self.land(t, true, sink);
            return;
        }
        let soft = self.soft.is_some();
        self.active = Some(down);
        self.last_turn = None;
        if soft {
            self.soft_rows = self.soft_rows.saturating_add(1);
        }
        self.bump();
        sink.event(&Event::Fell { rows: 1, soft });
        self.reached(&down);
        if self.board.fits(&down.moved(0, -1)) {
            self.fall_at = self.first_fall(t);
        } else {
            self.fall_at = None;
            self.land(t, true, sink);
        }
    }

    /// The step reset: a new lowest row gives the piece its lock delay resets back.
    fn reached(&mut self, a: &Active) -> bool {
        let y = self.rules.row(a);
        if y < self.lowest {
            self.lowest = y;
            self.resets = 0;
            self.touched = false;
            true
        } else {
            false
        }
    }

    /// The piece in play is grounded at `t`: its lock delay starts.
    fn land(&mut self, t: Micros, announce: bool, sink: &mut dyn Sink) {
        // A piece that has used every reset, been grounded before at this depth and lands again (after a move
        // or a kick lifted it) locks at once; otherwise lifting it would buy a fresh delay forever.
        let used_up = match self.timing.move_resets {
            MoveResets::Limit(n) => self.resets >= n,
            MoveResets::Unlimited => false,
        };
        let delay = if used_up && self.touched { 0 } else { self.timing.lock_delay };
        self.lock_due = Some(t.saturating_add(delay));
        self.touched = true;
        self.bump();
        if announce {
            sink.event(&Event::Landed);
        }
    }

    /// Whether a move may reset the lock delay, given the resets used before it.
    fn reset_allowed(&self, used: u8) -> bool {
        match self.timing.move_resets {
            MoveResets::Limit(n) => used < n,
            MoveResets::Unlimited => true,
        }
    }

    /// Under the fastest fall, takes the piece in play to the floor (one `Fell`). The rows it fell.
    fn drop_if_instant(&mut self, sink: &mut dyn Sink) -> u8 {
        let Fall::Instant { soft } = self.fall() else {
            return 0;
        };
        let (Some(a), Some(g)) = (self.active, self.ghost()) else {
            return 0;
        };
        let rows = (a.y - g.y) as u8;
        if rows > 0 {
            self.active = Some(g);
            self.last_turn = None;
            if soft {
                self.soft_rows = self.soft_rows.saturating_add(rows);
            }
            self.bump();
            sink.event(&Event::Fell { rows, soft });
        }
        rows
    }

    /// Settles the piece in play after it entered, after the player shifted or turned it (`player`), or after
    /// its fall speed changed: the instant fall, the step reset, landing, and the lock delay's move reset.
    fn piece_moved(&mut self, t: Micros, player: bool, sink: &mut dyn Sink) {
        let was_grounded = self.lock_due.is_some();
        let used = self.resets;
        if player && was_grounded {
            self.resets = self.resets.saturating_add(1);
        }
        self.drop_if_instant(sink);
        let Some(a) = self.active else {
            return;
        };
        let stepped = self.reached(&a);
        if self.board.fits(&a.moved(0, -1)) {
            if was_grounded {
                // (off the ground: the lock waits, gravity starts again from this moment)
                self.lock_due = None;
                self.fall_at = self.first_fall(t);
            } else if self.fall_at.is_none() {
                self.fall_at = self.first_fall(t);
            }
        } else {
            self.fall_at = None;
            if !was_grounded || stepped {
                self.land(t, !was_grounded, sink);
            } else if player && self.reset_allowed(used) {
                self.lock_due = Some(t.saturating_add(self.timing.lock_delay));
            }
        }
    }

    /// The fall speed changed at `t` (a drop key on or off, a new timing). A change never delays a row that was
    /// due sooner.
    fn fall_changed(&mut self, t: Micros, sink: &mut dyn Sink) {
        if self.phase != Phase::Falling || self.lock_due.is_some() {
            return;
        }
        match self.fall() {
            Fall::Instant { .. } => self.piece_moved(t, false, sink),
            Fall::Every(iv) => {
                let next = t.saturating_add(iv);
                self.fall_at = Some(self.fall_at.map_or(next, |f| f.min(next)));
            }
            Fall::Never => self.fall_at = None,
        }
    }

    // ---- the commands

    fn set_soft(&mut self, t: Micros, s: Option<SoftDrop>, sink: &mut dyn Sink) -> bool {
        if matches!(self.phase, Phase::Over(_) | Phase::Stopped) {
            return false;
        }
        let s = s.map(|s| match s {
            SoftDrop::Factor(f) => SoftDrop::Factor(f.clamp(1, 40)),
            SoftDrop::Instant => SoftDrop::Instant,
        });
        if self.soft == s {
            return false;
        }
        self.soft = s;
        self.fall_changed(t, sink);
        true
    }

    fn set_drop(&mut self, t: Micros, on: bool, sink: &mut dyn Sink) -> bool {
        if self.drop == on || matches!(self.phase, Phase::Over(_) | Phase::Stopped) {
            return false;
        }
        self.drop = on;
        self.fall_changed(t, sink);
        true
    }

    fn shift(&mut self, t: Micros, dir: Dir, to_wall: bool, sink: &mut dyn Sink) -> bool {
        let Some(mut a) = self.active else {
            return false;
        };
        let dx = dir.dx();
        if !self.fits(&a.moved(dx, 0)) {
            return false;
        }
        // Under the fastest fall a piece sent to the wall drops at every column, as it would moving one column
        // at a time, so it stops at the first well in its way.
        let drops = to_wall && matches!(self.fall(), Fall::Instant { .. });
        let mut columns = 0u8;
        while self.fits(&a.moved(dx, 0)) {
            a = a.moved(dx, 0);
            columns += 1;
            if !to_wall {
                break;
            }
            if drops && self.board.fits(&a.moved(0, -1)) {
                self.active = Some(a);
                self.bump();
                sink.event(&Event::Shifted { dir, columns });
                columns = 0;
                self.drop_if_instant(sink);
                a = self.active.unwrap_or(a);
            }
        }
        self.active = Some(a);
        self.last_turn = None;
        if columns > 0 {
            self.bump();
            sink.event(&Event::Shifted { dir, columns });
        }
        self.piece_moved(t, true, sink);
        true
    }

    fn rotate(&mut self, t: Micros, turn: Turn, sink: &mut dyn Sink) -> bool {
        let Some(a) = self.active else {
            return false;
        };
        let Some((b, kick)) = self.rules.turned(&self.board, a, turn) else {
            return false;
        };
        self.active = Some(b);
        self.last_turn = Some(LastTurn { half: turn == Turn::Half, kick });
        self.bump();
        sink.event(&Event::Rotated { turn, kick });
        self.piece_moved(t, true, sink);
        true
    }

    fn hard_drop(&mut self, t: Micros, sink: &mut dyn Sink) -> bool {
        let (Some(a), Some(g)) = (self.active, self.ghost()) else {
            return false;
        };
        let rows = (a.y - g.y) as u8;
        if rows > 0 {
            self.last_turn = None;
        }
        self.active = Some(g);
        self.lock(t, rows, sink);
        true
    }

    /// Locks the piece in play where it is, if it is grounded.
    fn lock_grounded(&mut self, t: Micros, sink: &mut dyn Sink) -> bool {
        if !self.grounded() {
            return false;
        }
        self.lock(t, 0, sink);
        true
    }

    fn hold_piece(&mut self, t: Micros, sink: &mut dyn Sink) -> bool {
        let Some(a) = self.active else {
            return false;
        };
        if !self.hold_available() {
            return false;
        }
        let next = match self.hold.replace(a.piece) {
            Some(h) => h,
            None => self.queue.take(),
        };
        self.active = None;
        self.drop = false;
        sink.event(&Event::Held { piece: a.piece });
        self.enter(t, next, true, None, sink);
        true
    }

    // ---- pieces entering and locking

    /// The next piece from the queue enters at `t`, with the initial hold and rotation the player holds.
    fn spawn_next(&mut self, t: Micros, sink: &mut dyn Sink) {
        let mut piece = self.queue.take();
        let mut from_hold = false;
        // (hold is always available here: a lock or a restart has just made it so)
        if self.rules.initial_hold && self.rules.hold && self.held_input.hold {
            let next = match self.hold.replace(piece) {
                Some(h) => h,
                None => self.queue.take(),
            };
            sink.event(&Event::Held { piece });
            piece = next;
            from_hold = true;
        }
        let turn = match self.held_input.turn {
            _ if !self.rules.initial_rotation => None,
            Some(Turn::Half) if !self.rules.half_turns => None,
            turn => turn,
        };
        self.enter(t, piece, from_hold, turn, sink);
    }

    /// The one-row drop of a piece entering above the field (`Rules::entry_drop`).
    fn entry_drop(&self, a: Active) -> Active {
        self.rules.entry_drop(&self.board, a)
    }

    /// `piece` where it enters with no turn held.
    fn plain_entry(&self, piece: Piece) -> Active {
        let (x, y) = self.rules.entry_place(piece);
        Active { piece, rot: self.rules.entry_rot(piece), x, y }
    }

    /// `piece` enters at its spawn place at `t`, turned by `turn` if that fits without kicks, and drops its one
    /// row when it enters above the field.
    fn enter(&mut self, t: Micros, piece: Piece, from_hold: bool, turn: Option<Turn>, sink: &mut dyn Sink) {
        self.entered = None;
        let plain = self.plain_entry(piece);
        let turned = turn.map(|turn| (turn, self.rules.turned_in_place(plain, turn))).filter(|(_, a)| self.fits(a));
        let (a, initial_turn) = match turned {
            Some((turn, a)) => (a, Some(turn)),
            None => (plain, None),
        };
        self.clear_timers();
        self.resets = 0;
        self.touched = false;
        self.lowest = self.rules.row(&a);
        self.last_turn = None;
        self.soft_rows = 0;
        self.hold_used = from_hold;
        self.bump();
        if !self.fits(&a) {
            self.active = None;
            self.top_out(TopOut::BlockOut, sink);
            return;
        }
        let dropped = self.entry_drop(a);
        self.lowest = self.rules.row(&dropped);
        self.active = Some(dropped);
        self.phase = Phase::Falling;
        self.spawns = self.spawns.wrapping_add(1);
        sink.event(&Event::Spawned { piece, from_hold, initial_turn });
        self.piece_moved(t, false, sink);
        self.entered = self.active.map(|settled| Entered { at: t, place: a, settled });
    }

    /// Garbage came at the moment the piece in play entered, before anything moved it: the piece enters again at
    /// its entry place over the new rows, as if the rows had come first (no second `Spawned`; a block out when
    /// the place is taken now). And `let_go`.
    fn enter_again(&mut self, t: Micros, e: Entered, sink: &mut dyn Sink) {
        self.clear_timers();
        self.resets = 0;
        self.touched = false;
        self.lowest = self.rules.row(&e.place);
        self.last_turn = None;
        self.soft_rows = 0;
        self.entered = None;
        self.bump();
        if !self.fits(&e.place) {
            self.top_out(TopOut::BlockOut, sink);
            return;
        }
        let dropped = self.entry_drop(e.place);
        self.lowest = self.rules.row(&dropped);
        self.active = Some(dropped);
        self.piece_moved(t, false, sink);
        self.entered = self.active.map(|settled| Entered { settled, ..e });
    }

    /// The piece in play locks at `t` where it is.
    fn lock(&mut self, t: Micros, hard_rows: u8, sink: &mut dyn Sink) {
        let Some(a) = self.active.take() else {
            self.lock_due = None;
            return;
        };
        self.entered = None;
        self.drop = false;
        let spin = self.spin_of(&a);
        for (x, y) in a.cells() {
            if x >= 0 && y >= 0 {
                self.board.set(x as u8, y as u8, Cell::of(a.piece));
            }
        }
        let full = self.board.full_rows();
        let lines = full.count_ones() as u8;
        let garbage_cleared = (0..ROWS as i8)
            .filter(|&y| full & (1 << y) != 0 && (0..COLS as i8).any(|x| self.board.get(x, y).is_garbage()))
            .count() as u8;
        let clean_board = lines > 0 && {
            let mut after = self.board.clone();
            after.collapse(full);
            after.is_empty()
        };
        let v = self.rules.visible_rows as i8;
        let lock_out = if self.rules.enter_above {
            // (where its cells are once the full rows have gone: a cell in a full row goes with it, the others come
            // down a row for each full row under them)
            let mut left = a.cells().into_iter().filter(|&(_, y)| full & ((1 as RowMask) << y) == 0);
            let above = |(_, y): (i8, i8)| y - (full & ((1 as RowMask) << y).wrapping_sub(1)).count_ones() as i8 >= v;
            if self.rules.whole_lock_out {
                // (wholly above: none of what is left of it inside the field, and something left)
                let mut left = left.peekable();
                left.peek().is_some() && left.all(above)
            } else {
                left.any(above)
            }
        } else {
            lines == 0 && a.cells().iter().all(|&(_, y)| y >= v)
        };

        let (combo, streak, streak_bonus) = if lines > 0 {
            let combo = self.combo.map_or(0, |c| c.saturating_add(1));
            self.combo = Some(combo);
            let difficult = lines >= 4 || spin != Spin::None;
            if difficult {
                let bonus = self.streak > 0;
                self.streak = self.streak.saturating_add(1);
                (combo, self.streak, bonus)
            } else {
                self.streak = 0;
                (combo, 0, false)
            }
        } else {
            self.combo = None;
            (0, 0, false)
        };

        self.pieces = self.pieces.wrapping_add(1);
        self.lines = self.lines.wrapping_add(lines as u32);
        self.hold_used = false;
        self.clear_timers();
        self.bump();
        sink.event(&Event::Locked(LockReport {
            piece: a.piece,
            at: t,
            lines,
            cleared: full,
            garbage_cleared,
            spin,
            combo,
            streak,
            streak_bonus,
            clean_board,
            soft_rows: self.soft_rows,
            hard_rows,
        }));

        if lock_out {
            // (the game ends at the lock: its full rows, if any, stay on the board)
            self.top_out(TopOut::LockOut, sink);
        } else if lines == 0 {
            self.begin_entry(t, self.timing.entry_delay, sink);
        } else if self.timing.clear_delay > 0 {
            self.phase = Phase::Clearing;
            self.clearing = full;
            self.clear_at = Some(t.saturating_add(self.timing.clear_delay));
        } else {
            self.clearing = full;
            self.collapse(t, sink);
        }
    }

    /// The rows waiting to clear go at `t`, then any garbage that came meanwhile, then the entry delay.
    fn collapse(&mut self, t: Micros, sink: &mut dyn Sink) {
        let rows = self.board.collapse(self.clearing);
        self.clearing = 0;
        self.clear_at = None;
        self.bump();
        sink.event(&Event::Collapsed { rows });
        if self.pending_len > 0 || self.pending_over {
            let n = self.pending_len as usize;
            let holes = self.pending;
            let over = self.pending_over;
            self.pending = [0; ROWS];
            self.pending_len = 0;
            self.pending_over = false;
            let mut pushed = 0u8;
            let mut ok = true;
            for &h in &holes[..n] {
                pushed += 1;
                if !self.push_garbage_row(h) {
                    ok = false;
                    break;
                }
            }
            if ok && over {
                // (a board full of garbage and one row more: the top row is pushed out)
                pushed += 1;
                ok = self.push_garbage_row(0);
            }
            sink.event(&Event::Garbage { rows: pushed });
            if !ok {
                self.top_out(TopOut::PushedOut, sink);
                return;
            }
        }
        self.begin_entry(t, self.timing.clear_entry_delay, sink);
    }

    /// The next piece enters `delay` from `t`: at once with none.
    fn begin_entry(&mut self, t: Micros, delay: Micros, sink: &mut dyn Sink) {
        if delay == 0 {
            self.spawn_next(t, sink);
        } else {
            self.phase = Phase::Entry;
            self.entry_at = Some(t.saturating_add(delay));
            self.bump();
        }
    }

    /// One garbage row in at the bottom, the piece in play riding up with the stack. False when anything went
    /// past the top row. A piece in play at the ceiling (entering above: the rows over the field the screen shows)
    /// is never lifted out of sight: it stays where it is, and when the stack reaches it there it is pushed out.
    fn push_garbage_row(&mut self, hole: u8) -> bool {
        let mut ok = self.board.push_garbage_row(hole);
        // (the stack, which may stand in the rows over the field, is never lifted out of sight either)
        if self.rules.whole_lock_out && self.board.height() as i8 > self.rules.ceiling() {
            ok = false;
        }
        if let Some(a) = self.active {
            let up = a.moved(0, 1);
            if self.rules.enter_above && !self.rules.under_ceiling(&up) {
                if !self.board.fits(&a) {
                    ok = false;
                }
            } else {
                self.active = Some(up);
                self.lowest = self.lowest.saturating_add(1);
                if up.cells().iter().any(|&(_, y)| y >= ROWS as i8) {
                    ok = false;
                }
            }
        }
        ok
    }

    fn top_out(&mut self, why: TopOut, sink: &mut dyn Sink) {
        self.phase = Phase::Over(why);
        self.active = None;
        self.entered = None;
        self.clear_timers();
        self.bump();
        sink.event(&Event::ToppedOut(why));
    }

    fn clear_timers(&mut self) {
        self.lock_due = None;
        self.fall_at = None;
        self.entry_at = None;
        self.clear_at = None;
    }

    fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    /// The twist a lock of `a` makes, before its cells are written to the board.
    fn spin_of(&self, a: &Active) -> Spin {
        let Some(last) = self.last_turn else {
            return Spin::None;
        };
        match (self.rules.spins, a.piece) {
            (SpinRule::Off, _) => Spin::None,
            (_, Piece::T) => {
                let filled = |&(cx, cy): &(i8, i8)| self.board.occupied(a.x + cx, a.y + cy);
                let corners = [(0, 0), (2, 0), (0, 2), (2, 2)].iter().filter(|c| filled(c)).count();
                if corners < 3 {
                    return Spin::None;
                }
                let front = match a.rot {
                    Rot::Spawn => [(0, 2), (2, 2)],
                    Rot::Right => [(2, 2), (2, 0)],
                    Rot::Half => [(0, 0), (2, 0)],
                    Rot::Left => [(0, 0), (0, 2)],
                };
                // (the last kick of a quarter turn is the one that takes a T deep into a slot)
                if front.iter().all(filled) || (!last.half && last.kick == 4) {
                    Spin::Full
                } else {
                    Spin::Mini
                }
            }
            // (the O turns in place: turning it never puts it anywhere)
            (SpinRule::AllPieces, Piece::O) => Spin::None,
            (SpinRule::AllPieces, _) => {
                let stuck = [(-1, 0), (1, 0), (0, 1)].iter().all(|&(dx, dy)| !self.fits(&a.moved(dx, dy)));
                if stuck {
                    Spin::Mini
                } else {
                    Spin::None
                }
            }
            (SpinRule::TPiece, _) => Spin::None,
        }
    }

    // ---- snapshots

    /// The whole state as bytes (suspend, undo, digests). `out` must hold SNAPSHOT_MAX bytes.
    pub fn encode(&self, out: &mut [u8]) -> usize {
        let mut w = Writer { out, n: 0 };
        w.u8(match (self.rules.enter_above, self.rules.whole_lock_out) {
            _ if self.rules.arcade => SNAPSHOT_ARCADE,
            (true, true) => SNAPSHOT_VERSION,
            (true, false) => SNAPSHOT_ANY_CELL,
            (false, _) => SNAPSHOT_CLASSIC,
        });

        let r = &self.rules;
        w.u8(r.visible_rows);
        w.u8(r.kicks as u8);
        w.u8(r.half_turns as u8);
        w.u8(r.hold as u8);
        w.u8(r.initial_rotation as u8);
        w.u8(r.initial_hold as u8);
        w.u8(r.randomizer as u8);
        w.u8(r.spins as u8);

        let tm = &self.timing;
        let (tag, every) = match tm.gravity {
            Gravity::None => (0, 0),
            Gravity::Every(iv) => (1, iv),
            Gravity::Instant => (2, 0),
        };
        w.u8(tag);
        w.u64(every);
        w.u64(tm.lock_delay);
        match tm.move_resets {
            MoveResets::Limit(n) => w.bytes(&[0, n]),
            MoveResets::Unlimited => w.bytes(&[1, 0]),
        }
        w.u64(tm.entry_delay);
        w.u64(tm.clear_entry_delay);
        w.u64(tm.clear_delay);

        w.u64(self.seed);
        w.u64(self.start);
        w.u64(self.now);
        let (tag, why) = match self.phase {
            Phase::Ready => (0, 0),
            Phase::Falling => (1, 0),
            Phase::Entry => (2, 0),
            Phase::Clearing => (3, 0),
            Phase::Over(why) => (4, why as u8),
            Phase::Stopped => (5, 0),
        };
        w.bytes(&[tag, why]);

        // (two cells a byte: every cell is 0..=8)
        for y in 0..ROWS as i8 {
            for x in (0..COLS as i8).step_by(2) {
                w.u8(self.board.get(x, y).raw() | (self.board.get(x + 1, y).raw() << 4));
            }
        }
        let mut q = [0u8; QUEUE_BYTES];
        self.queue.encode(&mut q);
        w.bytes(&q);

        match self.active {
            Some(a) => w.bytes(&[1, a.piece as u8, a.rot as u8, a.x as u8, a.y as u8]),
            None => w.bytes(&[0; 5]),
        }
        w.u8(self.hold.map_or(0, |p| p as u8 + 1));
        w.u8(self.hold_used as u8);
        w.u8(self.held_input.turn.map_or(0, |t| t as u8 + 1));
        w.u8(self.held_input.hold as u8);
        match self.soft {
            None => w.bytes(&[0, 0]),
            Some(SoftDrop::Factor(f)) => w.bytes(&[1, f]),
            Some(SoftDrop::Instant) => w.bytes(&[2, 0]),
        }
        w.u64(self.clearing);
        for due in [self.lock_due, self.fall_at, self.entry_at, self.clear_at] {
            w.u8(due.is_some() as u8);
            w.u64(due.unwrap_or(0));
        }
        w.u8(self.resets);
        w.u8(self.lowest as u8);
        w.u8(self.touched as u8);
        match self.last_turn {
            Some(l) => w.bytes(&[1, l.half as u8, l.kick]),
            None => w.bytes(&[0, 0, 0]),
        }
        w.u8(self.soft_rows);
        match self.entered {
            Some(e) => {
                w.u8(1);
                w.u64(e.at);
                for a in [e.place, e.settled] {
                    w.bytes(&[a.piece as u8, a.rot as u8, a.x as u8, a.y as u8]);
                }
            }
            None => {
                w.u8(0);
                w.u64(0);
                w.bytes(&[0; 8]);
            }
        }
        w.u8(self.pending_len);
        w.u8(self.pending_over as u8);
        w.bytes(&self.pending);
        w.u32(self.pieces);
        w.u32(self.lines);
        w.u8(self.combo.is_some() as u8);
        w.u16(self.combo.unwrap_or(0));
        w.u16(self.streak);
        w.u32(self.spawns);
        w.u32(self.revision);
        if self.rules.arcade {
            w.u8(self.drop as u8);
        }
        w.n.min(w.out.len())
    }

    pub fn decode(bytes: &[u8]) -> Option<Game> {
        let mut r = Reader { b: bytes, i: 0 };
        let version = r.u8()?;
        let (enter_above, whole_lock_out) = match version {
            SNAPSHOT_VERSION | SNAPSHOT_ARCADE => (true, true),
            SNAPSHOT_ANY_CELL => (true, false),
            SNAPSHOT_CLASSIC => (false, false),
            _ => return None,
        };
        let visible_rows = r.u8()?;
        if !(VISIBLE_MIN..=VISIBLE_MAX).contains(&visible_rows) {
            return None;
        }
        let kicks = match r.u8()? {
            0 => Kicks::Standard,
            1 => Kicks::None,
            _ => return None,
        };
        let half_turns = r.bool()?;
        let hold = r.bool()?;
        let initial_rotation = r.bool()?;
        let initial_hold = r.bool()?;
        let randomizer = Randomizer::from_index(r.u8()?)?;
        let spins = match r.u8()? {
            0 => SpinRule::TPiece,
            1 => SpinRule::AllPieces,
            2 => SpinRule::Off,
            _ => return None,
        };
        let rules = Rules {
            visible_rows,
            kicks,
            half_turns,
            hold,
            initial_rotation,
            initial_hold,
            randomizer,
            spins,
            enter_above,
            whole_lock_out,
            arcade: version == SNAPSHOT_ARCADE,
        };
        if rules != rules.settled() {
            return None;
        }

        let gravity = match (r.u8()?, r.u64()?) {
            (0, 0) => Gravity::None,
            (1, iv) => Gravity::Every(iv),
            (2, 0) => Gravity::Instant,
            _ => return None,
        };
        let lock_delay = r.u64()?;
        let move_resets = match (r.u8()?, r.u8()?) {
            (0, n) => MoveResets::Limit(n),
            (1, 0) => MoveResets::Unlimited,
            _ => return None,
        };
        let entry_delay = r.u64()?;
        let clear_entry_delay = r.u64()?;
        let clear_delay = r.u64()?;
        let timing = Timing { gravity, lock_delay, move_resets, entry_delay, clear_entry_delay, clear_delay };

        let seed = r.u64()?;
        let start = r.u64()?;
        let now = r.u64()?;
        let phase = match (r.u8()?, r.u8()?) {
            (0, 0) => Phase::Ready,
            (1, 0) => Phase::Falling,
            (2, 0) => Phase::Entry,
            (3, 0) => Phase::Clearing,
            (4, 0) => Phase::Over(TopOut::BlockOut),
            (4, 1) => Phase::Over(TopOut::LockOut),
            (4, 2) => Phase::Over(TopOut::PushedOut),
            (5, 0) => Phase::Stopped,
            _ => return None,
        };

        let mut board = Board::new();
        for y in 0..ROWS as u8 {
            for x in (0..COLS as u8).step_by(2) {
                let b = r.u8()?;
                board.set(x, y, Cell::from_raw(b & 0x0f)?);
                board.set(x + 1, y, Cell::from_raw(b >> 4)?);
            }
        }
        let queue = Queue::decode(r.take::<QUEUE_BYTES>()?)?;
        if queue.randomizer() != randomizer {
            return None;
        }

        let active = match *r.take::<5>()? {
            [0, 0, 0, 0, 0] => None,
            [1, p, rot, x, y] => Some(placed(p, rot, x, y)?),
            _ => return None,
        };
        // (a piece is in play only while falling, or kept by stop, and it always fits the stack)
        match (phase, active) {
            (Phase::Falling, None) => return None,
            (Phase::Falling | Phase::Stopped, Some(a)) if !board.fits(&a) || !rules.under_ceiling(&a) => return None,
            (Phase::Ready | Phase::Entry | Phase::Clearing | Phase::Over(_), Some(_)) => return None,
            _ => {}
        }
        let hold_piece = match r.u8()? {
            0 => None,
            v => Some(Piece::from_index(v - 1)?),
        };
        let hold_used = r.bool()?;
        let turn = match r.u8()? {
            0 => None,
            1 => Some(Turn::Cw),
            2 => Some(Turn::Ccw),
            3 => Some(Turn::Half),
            _ => return None,
        };
        let held_input = HeldInput { turn, hold: r.bool()? };
        let soft = match (r.u8()?, r.u8()?) {
            (0, 0) => None,
            (1, f @ 1..=40) => Some(SoftDrop::Factor(f)),
            (2, 0) => Some(SoftDrop::Instant),
            _ => return None,
        };
        let clearing = r.u64()?;
        if clearing >> ROWS != 0 {
            return None;
        }
        let lock_due = r.due()?;
        let fall_at = r.due()?;
        let entry_at = r.due()?;
        let clear_at = r.due()?;
        let resets = r.u8()?;
        let lowest = r.u8()? as i8;
        let touched = r.bool()?;
        let last_turn = match *r.take::<3>()? {
            [0, 0, 0] => None,
            [1, half, kick @ 0..=6] if half <= 1 => Some(LastTurn { half: half == 1, kick }),
            _ => return None,
        };
        let soft_rows = r.u8()?;
        let entered = match (r.u8()?, r.u64()?, *r.take::<8>()?) {
            (0, 0, [0, 0, 0, 0, 0, 0, 0, 0]) => None,
            (1, at, [p, rot, x, y, sp, srot, sx, sy]) if p == sp => {
                let place = placed(p, rot, x, y)?;
                let settled = placed(sp, srot, sx, sy)?;
                // (only a piece in play has an entry, and it is that piece)
                if active.is_none_or(|a| a.piece != place.piece) {
                    return None;
                }
                Some(Entered { at, place, settled })
            }
            _ => return None,
        };
        let pending_len = r.u8()?;
        if pending_len as usize > ROWS {
            return None;
        }
        let pending_over = r.bool()?;
        let pending = *r.take::<ROWS>()?;
        if pending[pending_len as usize..].iter().any(|&h| h != 0) {
            return None;
        }
        let pieces = r.u32()?;
        let lines = r.u32()?;
        let combo = match (r.u8()?, r.u16()?) {
            (0, 0) => None,
            (1, c) => Some(c),
            _ => return None,
        };
        let streak = r.u16()?;
        let spawns = r.u32()?;
        let revision = r.u32()?;
        let drop = rules.arcade && r.bool()?;
        if r.i != bytes.len() {
            return None;
        }
        Some(Game {
            rules,
            timing,
            seed,
            start,
            now,
            phase,
            board,
            queue,
            active,
            hold: hold_piece,
            hold_used,
            held_input,
            soft,
            drop,
            clearing,
            lock_due,
            fall_at,
            entry_at,
            clear_at,
            resets,
            lowest,
            touched,
            last_turn,
            soft_rows,
            entered,
            pending,
            pending_len,
            pending_over,
            pieces,
            lines,
            combo,
            streak,
            spawns,
            revision,
        })
    }

    /// FNV-1a (32-bit) of `encode`'s bytes: replays and tests compare it.
    pub fn digest(&self) -> u32 {
        let mut buf = [0u8; Game::SNAPSHOT_MAX];
        let n = self.encode(&mut buf);
        buf[..n].iter().fold(0x811c_9dc5u32, |h, &b| (h ^ b as u32).wrapping_mul(0x0100_0193))
    }
}

/// A piece's place as a snapshot writes it, if it is one: a piece never strays further than its box and the kicks
/// take it outside the board.
fn placed(p: u8, rot: u8, x: u8, y: u8) -> Option<Active> {
    let (x, y) = (x as i8, y as i8);
    if !(-4..=COLS as i8 + 4).contains(&x) || !(-4..=ROWS as i8 + 4).contains(&y) {
        return None;
    }
    Some(Active { piece: Piece::from_index(p)?, rot: Rot::from_index(rot)?, x, y })
}

/// Writes little-endian values into a snapshot, keeping count past the end so `encode` never panics.
struct Writer<'a> {
    out: &'a mut [u8],
    n: usize,
}

impl Writer<'_> {
    fn bytes(&mut self, b: &[u8]) {
        for &v in b {
            if let Some(o) = self.out.get_mut(self.n) {
                *o = v;
            }
            self.n += 1;
        }
    }

    fn u8(&mut self, v: u8) {
        self.bytes(&[v]);
    }

    fn u16(&mut self, v: u16) {
        self.bytes(&v.to_le_bytes());
    }

    fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }

    fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
}

/// Reads what `Writer` wrote; None past the end.
struct Reader<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Reader<'a> {
    fn take<const N: usize>(&mut self) -> Option<&'a [u8; N]> {
        let s = self.b.get(self.i..self.i + N)?;
        self.i += N;
        s.try_into().ok()
    }

    fn u8(&mut self) -> Option<u8> {
        Some(self.take::<1>()?[0])
    }

    fn bool(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(*self.take()?))
    }

    fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(*self.take()?))
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(*self.take()?))
    }

    /// An optional moment: a flag byte, then the time (0 when absent).
    fn due(&mut self) -> Option<Option<Micros>> {
        match (self.u8()?, self.u64()?) {
            (0, 0) => Some(None),
            (1, t) => Some(Some(t)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_the_documented_ones() {
        let r = Rules::default();
        assert_eq!((r.visible_rows, r.kicks, r.half_turns, r.hold), (22, Kicks::Standard, true, true));
        // (the height setting's first choice: 22 rows but in engine 6, 0.3.9 and 0.3.10, whose replays keep 20)
        let firsts: [u8; 6] = core::array::from_fn(|i| crate::first_height(i as u16 + 2));
        assert_eq!(firsts, [22, 22, 22, 22, 20, 22]);
        assert_eq!(
            (r.initial_rotation, r.initial_hold, r.randomizer, r.spins, r.enter_above, r.whole_lock_out),
            (false, false, Randomizer::Bag7, SpinRule::TPiece, true, true)
        );
        let t = Timing::default();
        assert_eq!(t.gravity, Gravity::Every(SECOND));
        assert_eq!(t.lock_delay, 500 * MS);
        assert_eq!(t.move_resets, MoveResets::Limit(15));
        assert_eq!((t.entry_delay, t.clear_entry_delay, t.clear_delay), (0, 0, 0));
    }

    #[test]
    fn a_new_game_waits_for_its_start() {
        let mut g = Game::new(Rules::default(), Timing::default(), 1, 1_000 * MS);
        assert_eq!(g.phase(), Phase::Ready);
        assert_eq!(g.next_deadline(), Some(1_000 * MS));
        g.advance(999 * MS, &mut ());
        assert_eq!(g.phase(), Phase::Ready);
        assert_eq!(g.active(), None);
        assert_eq!(g.digest(), g.clone().digest());
    }

    #[test]
    fn the_first_piece_enters_at_start() {
        let mut g = Game::new(Rules::default(), Timing::default(), 1, 0);
        let first = g.next(0);
        g.advance(0, &mut ());
        assert_eq!(g.phase(), Phase::Falling);
        let a = g.active().unwrap();
        assert_eq!(a.piece, first);
        // (above the field, then a row down at once: the row under it is free)
        let (x, y) = first.spawn_above(VISIBLE_DEFAULT);
        assert_eq!((a.x, a.y), (x, y - 1));
        assert_eq!(g.spawns(), 1);
    }

    #[test]
    fn the_snapshot_fits_with_room_to_spare() {
        let g = Game::new(Rules::default(), Timing::default(), 1, 0);
        let mut buf = [0u8; Game::SNAPSHOT_MAX];
        let n = g.encode(&mut buf);
        assert!(n <= Game::SNAPSHOT_MAX / 2, "{n} bytes");
        // (a short buffer gets what fits, and never a panic)
        let mut short = [0u8; 10];
        assert_eq!(g.encode(&mut short), 10);
    }

    #[test]
    fn soft_drop_factors_are_kept_in_range() {
        let mut g = Game::new(Rules::default(), Timing::default(), 1, 0);
        g.command(0, Command::SoftDrop(Some(SoftDrop::Factor(0))), &mut ());
        assert_eq!(g.soft_drop(), Some(SoftDrop::Factor(1)));
        g.command(0, Command::SoftDrop(Some(SoftDrop::Factor(200))), &mut ());
        assert_eq!(g.soft_drop(), Some(SoftDrop::Factor(40)));
    }

    fn still_game(rules: Rules, board: Board) -> Game {
        let mut g = Game::with_board(rules, Timing { gravity: Gravity::None, ..Timing::default() }, 1, 0, board);
        g.advance(0, &mut ());
        g
    }

    #[test]
    fn a_shift_after_a_turn_forgets_the_turn_and_a_failed_one_does_not() {
        let mut g = still_game(Rules::default(), Board::new());
        assert!(g.command(0, Command::Rotate(Turn::Cw), &mut ()));
        assert_eq!(g.last_turn, Some(LastTurn { half: false, kick: 0 }));
        assert!(g.command(0, Command::Shift(Dir::Left), &mut ()));
        assert_eq!(g.last_turn, None);
        assert!(g.command(0, Command::Rotate(Turn::Half), &mut ()));
        assert_eq!(g.last_turn, Some(LastTurn { half: true, kick: 0 }));
        assert!(g.command(0, Command::ShiftToWall(Dir::Left), &mut ()));
        assert!(g.command(0, Command::Rotate(Turn::Ccw), &mut ()));
        // (already at the wall: the shift fails and the turn stays the last action)
        assert!(!g.command(0, Command::ShiftToWall(Dir::Left), &mut ()));
        assert!(g.last_turn.is_some());
        assert!(g.command(0, Command::SoftDrop(Some(SoftDrop::Factor(2))), &mut ()));
        assert!(g.last_turn.is_some(), "turning soft drop on moves nothing yet");
        g.advance(SECOND, &mut ());
        assert_eq!(g.last_turn, None, "the soft drop row moved it");
    }

    #[test]
    fn an_o_is_never_a_twist() {
        // A closed pocket two wide on the floor, with the O in it as if it had just turned there, and an I in a
        // closed pocket four wide for contrast.
        let mut b = Board::new();
        for (x, y) in [(2, 0), (2, 1), (0, 2), (1, 2)] {
            b.set(x, y, Cell::GARBAGE);
        }
        for x in 0..4 {
            b.set(x + 5, 1, Cell::GARBAGE);
        }
        b.set(4, 0, Cell::GARBAGE);
        b.set(9, 0, Cell::GARBAGE);
        let mut g = still_game(Rules { spins: SpinRule::AllPieces, ..Rules::default() }, b);
        g.last_turn = Some(LastTurn { half: false, kick: 0 });
        let o = Active { piece: Piece::O, rot: Rot::Right, x: 0, y: 0 };
        assert!(g.board.fits(&o) && !g.board.fits(&o.moved(1, 0)) && !g.board.fits(&o.moved(0, 1)));
        assert_eq!(g.spin_of(&o), Spin::None);
        let i = Active { piece: Piece::I, rot: Rot::Spawn, x: 5, y: -2 };
        assert!(g.board.fits(&i));
        assert_eq!(g.spin_of(&i), Spin::Mini);
        g.last_turn = None;
        assert_eq!(g.spin_of(&i), Spin::None);
    }
}
