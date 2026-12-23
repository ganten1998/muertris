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

/// The rules the tests play by: the defaults, on a field of 22 rows (the default height but in 0.3.9 and 0.3.10),
/// which their boards, rows and entry places are drawn for.
pub fn std_rules() -> Rules {
    Rules { visible_rows: 22, ..Rules::default() }
}

/// `std_rules` with engines 3 to 5's lock out: any cell left above the field once the full rows have gone.
pub fn any_cell() -> Rules {
    Rules { whole_lock_out: false, ..std_rules() }
}

/// Where `piece`'s box stands once it has entered on an empty field of 22 rows: above the field, then a row down.
pub fn entered(piece: Piece) -> (i8, i8) {
    let (x, y) = piece.spawn_above(22);
    (x, y - 1)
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

// ---- random games for the property tests

use game_core::{Gravity, HeldInput, Kicks, MoveResets, Rng, SoftDrop, SpinRule, VISIBLE_MAX, VISIBLE_MIN};

/// Something the caller does to a game at a moment.
#[derive(Clone, Copy, Debug)]
pub enum Op {
    Cmd(Command),
    Held(HeldInput),
    /// So many garbage rows, their holes drawn from the seed.
    Garbage(u8, u64),
    Timing(Timing),
    /// restart_board with a board drawn from the seed, if the game is over (a calm mode's way).
    Restart(u64),
    Advance,
    Stop,
}

/// A random game: its rules, timing, seed and start, and the moments and operations of one run.
#[derive(Clone, Debug)]
pub struct Stream {
    pub rules: Rules,
    pub timing: Timing,
    pub seed: u64,
    pub start: Micros,
    pub board: Board,
    pub steps: Vec<(Micros, Op)>,
}

impl Stream {
    /// The game the stream starts from.
    pub fn game(&self) -> Game {
        Game::with_board(self.rules, self.timing, self.seed, self.start, self.board.clone())
    }
}

pub fn chance(r: &mut Rng, in_100: u32) -> bool {
    r.below(100) < in_100
}

pub fn random_timing(r: &mut Rng) -> Timing {
    let gravity = match r.below(20) {
        0..=1 => Gravity::None,
        2..=4 => Gravity::Instant,
        // (from a microsecond a row, which falls through the field between two inputs, to over a second)
        5 => Gravity::Every(1 + r.below(200) as Micros),
        _ => Gravity::Every(ms(1 + r.below(1_200) as u64)),
    };
    let delay = |r: &mut Rng, max_ms: u32| if chance(r, 50) { 0 } else { ms(1 + r.below(max_ms) as u64) };
    Timing {
        gravity,
        lock_delay: if chance(r, 5) { 0 } else { ms(1 + r.below(1_000) as u64) },
        move_resets: if chance(r, 15) { MoveResets::Unlimited } else { MoveResets::Limit(r.below(21) as u8) },
        entry_delay: delay(r, 300),
        clear_entry_delay: delay(r, 300),
        clear_delay: delay(r, 500),
    }
}

pub fn random_rules(r: &mut Rng) -> Rules {
    let mut rules = Rules {
        visible_rows: VISIBLE_MIN + r.below((VISIBLE_MAX - VISIBLE_MIN + 1) as u32) as u8,
        kicks: if chance(r, 85) { Kicks::Standard } else { Kicks::None },
        half_turns: chance(r, 70),
        hold: chance(r, 80),
        initial_rotation: chance(r, 40),
        initial_hold: chance(r, 30),
        randomizer: [Randomizer::Bag7, Randomizer::Bag14, Randomizer::History][r.below(3) as usize],
        spins: [SpinRule::TPiece, SpinRule::AllPieces, SpinRule::Off][r.below(3) as usize],
        // (the old entry rule too: engine 2's replays still play by it)
        enter_above: chance(r, 70),
        whole_lock_out: false,
        arcade: false,
    };
    // (and the lock out of any cell above, engines 3 to 5's)
    rules.whole_lock_out = rules.enter_above && chance(r, 60);
    rules.arcade = chance(r, 25);
    rules
}

fn random_op(r: &mut Rng) -> Op {
    let dir = |r: &mut Rng| if chance(r, 50) { Dir::Left } else { Dir::Right };
    let turn = |r: &mut Rng| [Turn::Cw, Turn::Ccw, Turn::Half][r.below(3) as usize];
    match r.below(100) {
        0..=21 => Op::Cmd(Command::Shift(dir(r))),
        22..=29 => Op::Cmd(Command::ShiftToWall(dir(r))),
        30..=49 => Op::Cmd(Command::Rotate(turn(r))),
        50..=55 => {
            let s = if chance(r, 30) { SoftDrop::Instant } else { SoftDrop::Factor(r.below(45) as u8) };
            Op::Cmd(Command::SoftDrop(Some(s)))
        }
        56..=61 => Op::Cmd(Command::SoftDrop(None)),
        62..=71 => Op::Cmd(Command::HardDrop),
        72..=77 => Op::Cmd(Command::Hold),
        78..=85 => Op::Held(HeldInput { turn: if chance(r, 50) { None } else { Some(turn(r)) }, hold: chance(r, 30) }),
        86..=88 => {
            let rows = if chance(r, 10) { 8 + r.below(14) } else { 1 + r.below(4) };
            Op::Garbage(rows as u8, r.next_u32() as u64)
        }
        89..=90 => Op::Timing(random_timing(r)),
        91..=95 => Op::Restart(r.next_u32() as u64),
        _ => Op::Advance,
    }
}

/// A random stream: about `ops` operations at random moments, some of them at the same moment. Part of the
/// time the piece in play is placed by `aim`, so lines, combos, streaks and twists come often enough for the
/// property tests to reach them; the rest is random input.
pub fn random_stream(seed: u64, ops: usize) -> Stream {
    let mut r = Rng::new(seed, 99);
    let rules = random_rules(&mut r);
    let timing = random_timing(&mut r);
    let start = if chance(&mut r, 50) { 0 } else { ms(r.below(2_000) as u64) };
    let board = random_board(seed);
    let aim_share = [0, 30, 60, 85, 95][r.below(5) as usize];
    // (some streams keep column 9 open for quads, which is how streaks of them happen)
    let well = chance(&mut r, 35);
    let mut s = Stream { rules, timing, seed: r.next_u32() as u64, start, board, steps: Vec::with_capacity(ops + 8) };
    // (the stream is made by playing it, so an aimed placement sees the board it will meet)
    let mut g = s.game();
    let mut t = 0;
    while s.steps.len() < ops {
        t += match r.below(10) {
            0..=1 => 0,
            2..=5 => r.below(40_000) as Micros,
            6..=8 => ms(r.below(400) as u64),
            _ => ms(r.below(3_000) as u64),
        };
        let mut ops_now = Vec::new();
        g.advance(t, &mut ());
        if g.phase() == game_core::Phase::Falling && chance(&mut r, aim_share) {
            ops_now.extend(aim(&g, well, &mut r).into_iter().map(Op::Cmd));
        } else if rules.arcade && chance(&mut r, 15) {
            // (its drop key down or up, and what its soft drop does)
            ops_now.push(Op::Cmd([Command::Drop(true), Command::Drop(false), Command::Lock][r.below(3) as usize]));
        } else {
            ops_now.push(random_op(&mut r));
        }
        for op in ops_now {
            apply(&mut g, t, op, &mut ());
            s.steps.push((t, op));
        }
    }
    if chance(&mut r, 20) {
        s.steps.push((t + ms(r.below(500) as u64), Op::Stop));
    }
    s
}

/// A quick placement for the piece in play: every turn and column from where it is, dropped straight down,
/// scored by lines cleared, then holes made, then height. With `well`, nothing goes in column 9 unless it clears
/// four lines. Sometimes it ends with a soft drop and a turn at the bottom instead, which is how twists happen.
/// The commands that play it.
pub fn aim(g: &Game, well: bool, r: &mut Rng) -> Vec<Command> {
    let Some(a) = g.active() else {
        return vec![Command::HardDrop];
    };
    let b = g.board();
    // (the top of each column: a piece falling from above stops on it)
    let top: [i8; 10] =
        core::array::from_fn(|x| (0..40).rev().find(|&y| !b.get(x as i8, y).is_empty()).map_or(0, |y| y + 1));
    let mut best: Option<(i32, Option<Turn>, i8)> = None;
    for turn in TURNS {
        let rot = turn.map_or(a.rot, |t| a.rot.turned(t));
        let start = Active { rot, ..a };
        if !b.fits(&start) || (turn == Some(Turn::Half) && !g.rules().half_turns) {
            continue;
        }
        for dx in -6i8..=6 {
            let step = dx.signum();
            let mut p = start;
            let mut ok = true;
            for _ in 0..dx.abs() {
                p = p.moved(step, 0);
                if !b.fits(&p) {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            let cells = p.cells();
            let drop = cells.iter().map(|&(x, y)| y - top[x as usize]).min().unwrap_or(0).max(0);
            let p = p.moved(0, -drop);
            if !b.fits(&p) {
                continue;
            }
            let cells = p.cells();
            let mut lines = 0;
            for y in cells.iter().map(|c| c.1).collect::<std::collections::BTreeSet<_>>() {
                let filled = (0..10).filter(|&x| !b.get(x, y).is_empty() || cells.contains(&(x, y))).count();
                lines += (filled == 10) as i32;
            }
            if well && lines < 4 && cells.iter().any(|c| c.0 == 9) {
                continue;
            }
            let holes = cells
                .iter()
                .filter(|&&(x, y)| y > 0 && b.get(x, y - 1).is_empty() && !cells.contains(&(x, y - 1)))
                .count();
            let height = cells.iter().map(|c| c.1 as i32).max().unwrap_or(0);
            let score = lines * 1_000 - holes as i32 * 40 - height * 3 + r.below(8) as i32;
            if best.is_none_or(|(s, _, _)| score > s) {
                best = Some((score, turn, dx));
            }
        }
    }
    if a.piece == Piece::T && chance(r, 40) {
        if let Some(plan) = twist_search(g) {
            return plan;
        }
    }
    let Some((_, turn, dx)) = best else {
        return vec![Command::HardDrop];
    };
    let mut out = Vec::new();
    out.extend(turn.map(Command::Rotate));
    let dir = if dx < 0 { Dir::Left } else { Dir::Right };
    out.extend((0..dx.abs()).map(|_| Command::Shift(dir)));
    if chance(r, 30) {
        // (down to the stack, then a turn or two there: keep the first that locks as a twist, if any does)
        out.push(Command::SoftDrop(Some(SoftDrop::Instant)));
        let tries: [&[Turn]; 6] = [
            &[Turn::Cw],
            &[Turn::Ccw],
            &[Turn::Half],
            &[Turn::Cw, Turn::Cw],
            &[Turn::Ccw, Turn::Ccw],
            &[Turn::Cw, Turn::Ccw],
        ];
        let pick = tries
            .iter()
            .find(|turns| {
                let mut h = g.clone();
                let mut log = Log::default();
                let t = h.now();
                for &c in out.iter().chain(turns.iter().map(|&t| Command::Rotate(t)).collect::<Vec<_>>().iter()) {
                    h.command(t, c, &mut log);
                }
                h.command(t, Command::HardDrop, &mut log);
                log.locks().first().is_some_and(|l| l.spin != game_core::Spin::None)
            })
            .copied()
            .unwrap_or(tries[r.below(3) as usize]);
        out.extend(pick.iter().map(|&t| Command::Rotate(t)));
        out.push(Command::SoftDrop(None));
    }
    out.push(Command::HardDrop);
    out
}

/// A board with `rows` rubble rows, holes from `r`.
pub fn rubble(rows: u8, seed: u64) -> Board {
    let mut r = Rng::new(seed, 7);
    let mut b = Board::new();
    for _ in 0..rows {
        b.push_garbage_row(r.below(10) as u8);
    }
    b
}

/// A board to start on: empty, rubble, a well one column wide (quads), or rows open in four columns side by side
/// (flat clears that can empty the board).
pub fn random_board(seed: u64) -> Board {
    let mut r = Rng::new(seed, 8);
    let rows = 1 + r.below(8) as u8;
    match r.below(10) {
        0..=2 => Board::new(),
        3..=4 => rubble(rows, seed),
        5..=7 => {
            let well = if chance(&mut r, 50) { 9 } else { r.below(10) as u8 };
            let mut b = Board::new();
            for y in 0..rows {
                for x in (0..10).filter(|&x| x != well) {
                    b.set(x, y, Cell::GARBAGE);
                }
            }
            b
        }
        8 => {
            let open = r.below(7) as u8;
            let mut b = Board::new();
            for x in (0..10).filter(|&x| !(open..open + 4).contains(&x)) {
                b.set(x, 0, Cell::GARBAGE);
            }
            b
        }
        _ => {
            // (a slot for a T pointing down at column k + 1, with an overhang on its right: a twist double)
            let k = r.below(7) as u8;
            let mut b = Board::new();
            for x in 0..10u8 {
                if x != k + 1 {
                    b.set(x, 0, Cell::GARBAGE);
                }
                if !(k..=k + 2).contains(&x) {
                    b.set(x, 1, Cell::GARBAGE);
                }
                if x >= k + 2 {
                    b.set(x, 2, Cell::GARBAGE);
                }
            }
            b
        }
    }
}

/// Every turn and column for the T in play, then down and one or two turns at the bottom: the first plan that
/// locks as a full twist clearing lines, if any.
fn twist_search(g: &Game) -> Option<Vec<Command>> {
    let ends: [&[Turn]; 4] = [&[Turn::Cw], &[Turn::Ccw], &[Turn::Cw, Turn::Cw], &[Turn::Ccw, Turn::Ccw]];
    for turn in TURNS {
        for dx in -6i8..=6 {
            for end in ends {
                let dir = if dx < 0 { Dir::Left } else { Dir::Right };
                let mut plan: Vec<Command> = turn.map(Command::Rotate).into_iter().collect();
                plan.extend((0..dx.abs()).map(|_| Command::Shift(dir)));
                plan.push(Command::SoftDrop(Some(SoftDrop::Instant)));
                plan.extend(end.iter().map(|&t| Command::Rotate(t)));
                plan.push(Command::SoftDrop(None));
                plan.push(Command::HardDrop);
                let mut h = g.clone();
                let mut log = Log::default();
                let t = h.now();
                for &c in &plan {
                    h.command(t, c, &mut log);
                }
                if log.locks().first().is_some_and(|l| l.spin == game_core::Spin::Full && l.lines > 0) {
                    return Some(plan);
                }
            }
        }
    }
    None
}

/// Applies one operation at `t`.
pub fn apply(g: &mut Game, t: Micros, op: Op, sink: &mut dyn Sink) {
    match op {
        Op::Cmd(c) => {
            g.command(t, c, sink);
        }
        Op::Held(h) => {
            g.advance(t, sink);
            g.set_held_input(h);
        }
        Op::Garbage(n, seed) => {
            let mut r = Rng::new(seed, 9);
            let holes: Vec<u8> = (0..n).map(|_| r.below(10) as u8).collect();
            g.add_garbage(t, &holes, sink)
        }
        Op::Timing(tm) => g.set_timing(t, tm, sink),
        Op::Restart(seed) => {
            g.advance(t, sink);
            if matches!(g.phase(), game_core::Phase::Over(_)) {
                g.restart_board(t, random_board(seed), sink);
            }
        }
        Op::Advance => g.advance(t, sink),
        Op::Stop => {
            g.advance(t, sink);
            g.stop(t);
        }
    }
}
