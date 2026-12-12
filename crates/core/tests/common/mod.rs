//! Helpers the rule tests share: an event log, boards drawn as text, seeds that deal chosen pieces, and a small
//! placer that tries every rotation and column for the piece in play.

#![allow(dead_code)]

use game_core::{
    Active, Board, Cell, Command, Dir, Event, Game, LockReport, Micros, Piece, Queue, Randomizer, Rot, Rules, Sink,
    Timing, Turn, MS,
};

/// Every event, in order.
#[derive(Default, Debug)]
pub struct Log(pub Vec<Event>);

impl Sink for Log {
    fn event(&mut self, e: &Event) {
        self.0.push(*e);
    }
}

impl Log {
    pub fn take(&mut self) -> Vec<Event> {
        core::mem::take(&mut self.0)
    }

    pub fn locks(&self) -> Vec<LockReport> {
        self.0
            .iter()
            .filter_map(|e| match e {
                Event::Locked(r) => Some(*r),
                _ => None,
            })
            .collect()
    }
}

/// A board from rows of text, the top row first and the last row at the bottom (row 0). `.` is empty, `#`
/// garbage, and a piece letter that piece's block.
pub fn board(rows: &[&str]) -> Board {
    let mut b = Board::new();
    for (i, row) in rows.iter().enumerate() {
        let y = (rows.len() - 1 - i) as u8;
        assert_eq!(row.len(), 10, "row {i} is not 10 wide: {row:?}");
        for (x, c) in row.chars().enumerate() {
            let cell = match c {
                '.' => Cell::EMPTY,
                '#' => Cell::GARBAGE,
                l => Cell::of(Piece::ALL.into_iter().find(|p| p.letter() == l).expect("a piece letter")),
            };
            b.set(x as u8, y, cell);
        }
    }
    b
}

/// The board's lowest `rows` rows as text, the top row first.
pub fn show(b: &Board, rows: u8) -> Vec<String> {
    (0..rows as i8)
        .rev()
        .map(|y| {
            (0..10)
                .map(|x| {
                    let c = b.get(x, y);
                    if c.is_empty() {
                        '.'
                    } else if c.is_garbage() {
                        '#'
                    } else {
                        c.piece().unwrap().letter()
                    }
                })
                .collect()
        })
        .collect()
}

/// The first seed whose queue deals `prefix` first.
pub fn seed_for(r: Randomizer, prefix: &[Piece]) -> u64 {
    (0..1_000_000u64)
        .find(|&seed| {
            let mut q = Queue::new(r, seed);
            prefix.iter().all(|&p| q.take() == p)
        })
        .expect("a seed that deals the pieces")
}

/// A game on `b` whose first pieces are `first`, started at 0 with the first piece in play.
pub fn game(rules: Rules, timing: Timing, first: &[Piece], b: Board, log: &mut Log) -> Game {
    let seed = seed_for(rules.randomizer, first);
    let mut g = Game::with_board(rules, timing, seed, 0, b);
    g.advance(0, log);
    g
}

/// Timing without gravity, so a piece stays where the test puts it.
pub fn still() -> Timing {
    Timing { gravity: game_core::Gravity::None, ..Timing::default() }
}

pub fn cmd(g: &mut Game, t: Micros, c: Command, log: &mut Log) -> bool {
    g.command(t, c, log)
}

/// The piece in play as `piece`, `rot`, `x`, `y`.
pub fn at(piece: Piece, rot: Rot, x: i8, y: i8) -> Active {
    Active { piece, rot, x, y }
}

/// One placement of the piece in play: the turn (if any) and the shifts before a hard drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub turn: Option<Turn>,
    pub dx: i8,
}

pub const TURNS: [Option<Turn>; 4] = [None, Some(Turn::Cw), Some(Turn::Half), Some(Turn::Ccw)];

/// Plays `p` at `t`: the turn, single shifts, a hard drop. Whether every step happened.
pub fn place(g: &mut Game, t: Micros, p: Placement, log: &mut Log) -> bool {
    if let Some(turn) = p.turn {
        if !g.command(t, Command::Rotate(turn), log) {
            return false;
        }
    }
    let dir = if p.dx < 0 { Dir::Left } else { Dir::Right };
    for _ in 0..p.dx.unsigned_abs() {
        if !g.command(t, Command::Shift(dir), log) {
            return false;
        }
    }
    g.command(t, Command::HardDrop, log)
}

/// Every placement of the piece in play that works, with the game after it and its lock report.
pub fn placements(g: &Game, t: Micros) -> Vec<(Placement, Game, LockReport)> {
    let mut out = Vec::new();
    for turn in TURNS {
        for dx in -6..=6 {
            let p = Placement { turn, dx };
            let mut h = g.clone();
            let mut log = Log::default();
            if place(&mut h, t, p, &mut log) {
                let r = log.locks()[0];
                out.push((p, h, r));
            }
        }
    }
    out
}

pub const T0: Micros = 0;

/// Milliseconds as game time.
pub const fn ms(n: u64) -> Micros {
    n * MS
}
