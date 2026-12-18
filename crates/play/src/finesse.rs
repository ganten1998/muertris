//! The finesse coach, Escuela (DESIGN.md 7.13): the fewest keys that bring each piece to each place it can rest on
//! an empty field, the program of drills that teaches them, a run's drills and the book of a player's mistakes the
//! save keeps.
//!
//! The solver works the keys out with the engine's own moves (`Rules::fits`, `Rules::turned`, `Rules::entry_place`,
//! `Rules::entry_drop`): its kicks and walls are the game's, never a copy, so what the coach shows is what the keys
//! do in play.

use alloc::vec;
use alloc::vec::Vec;

use game_core::rng::streams;
use game_core::{Active, Board, Piece, Rng, Rot, Rules, Turn, COLS};

use crate::codec::{put_varint, Reader};

/// The places a piece can rest on an empty field ten columns wide, every piece: I 17, O 9, T 34, S 17, Z 17, J 34,
/// L 34. A place is its cells, so an S standing upright is one place whichever way it turned to stand.
pub const SPOTS: usize = 162;

/// The most keys the search tries before the drop (a test finds no place over 4: a flipped T, J or L one column
/// from a wall without half turns, two turns and two taps).
pub const MOVES_MAX: usize = 5;

/// The most keys a place's fewest take, the drop's one or two with them.
pub const KEYS_MAX: usize = MOVES_MAX + 2;

/// Correct drills in a row that take a place off a player's weak list.
pub const STREAK_OUT: u8 = 3;

/// The most weak places one program drills.
const WEAK_MAX: usize = 16;
/// A program of weak places is filled up to this many drills with places to review.
const PROGRAM_MIN: usize = 21;
/// A review (nothing weak): this many places of each piece.
const REVIEW_EACH: usize = 4;

/// A key before the drop: the coach's alphabet. Its order is the tie order: turns before shifts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Move {
    /// Rotate right.
    Cw = 0,
    /// Rotate left.
    Ccw = 1,
    /// The half turn.
    Half = 2,
    /// One tap left.
    Left = 3,
    /// One tap right.
    Right = 4,
    /// Left held to the wall (auto shift): one key.
    LeftWall = 5,
    /// Right held to the wall.
    RightWall = 6,
}

impl Move {
    pub const ALL: [Move; 7] =
        [Move::Cw, Move::Ccw, Move::Half, Move::Left, Move::Right, Move::LeftWall, Move::RightWall];

    pub const fn is_turn(self) -> bool {
        matches!(self, Move::Cw | Move::Ccw | Move::Half)
    }

    pub const fn turn(self) -> Option<Turn> {
        match self {
            Move::Cw => Some(Turn::Cw),
            Move::Ccw => Some(Turn::Ccw),
            Move::Half => Some(Turn::Half),
            _ => None,
        }
    }

    /// The piece at `a` after this key, by the engine's rules; None when it cannot move (a wall, a refused turn).
    pub fn apply(self, rules: &Rules, board: &Board, a: Active) -> Option<Active> {
        let step = |dx: i8| {
            let b = a.moved(dx, 0);
            rules.fits(board, &b).then_some(b)
        };
        let wall = |dx: i8| {
            let mut b = a;
            while rules.fits(board, &b.moved(dx, 0)) {
                b = b.moved(dx, 0);
            }
            (b != a).then_some(b)
        };
        match self {
            Move::Cw | Move::Ccw | Move::Half => rules.turned(board, a, self.turn()?).map(|(b, _)| b),
            Move::Left => step(-1),
            Move::Right => step(1),
            Move::LeftWall => wall(-1),
            Move::RightWall => wall(1),
        }
    }
}

/// The fewest keys to one place before the drop, in the order pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Path {
    moves: [Move; MOVES_MAX],
    len: u8,
    /// The first key, a turn, may be held while the piece enters (with initial rotation on): it puts the piece where
    /// the turn after the entry would.
    held_turn: bool,
}

impl Path {
    const EMPTY: Path = Path { moves: [Move::Cw; MOVES_MAX], len: 0, held_turn: false };

    pub fn moves(&self) -> &[Move] {
        &self.moves[..self.len as usize]
    }

    pub fn len(&self) -> usize {
        self.len as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn turns(&self) -> usize {
        self.moves().iter().filter(|m| m.is_turn()).count()
    }

    /// Whether its first key, a turn, may be held while the piece enters.
    pub fn held_turn(&self) -> bool {
        self.held_turn
    }

    fn then(&self, m: Move) -> Path {
        let mut p = *self;
        p.moves[p.len as usize] = m;
        p.len += 1;
        p
    }

    /// The tie order among paths of as many keys: fewer turns, then turns before shifts key by key.
    fn rank(&self) -> (u8, usize, [u8; MOVES_MAX]) {
        let mut keys = [u8::MAX; MOVES_MAX];
        for (k, m) in keys.iter_mut().zip(self.moves()) {
            *k = *m as u8;
        }
        (self.len, self.turns(), keys)
    }
}

/// One key the coach shows, the drop's among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Step {
    Move(Move),
    /// The hard drop key (the Arcade style's drop, which does not lock).
    Drop,
    /// The Arcade style's soft drop after the drop, which locks the piece at once.
    Lock,
}

/// A place's fewest keys as the player presses them: the moves, then the drop (and in the Arcade style the soft
/// drop that locks).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Keys {
    steps: [Step; KEYS_MAX],
    len: u8,
    /// The first key, a turn, may be held while the piece enters (initial rotation on).
    pub held_turn: bool,
}

impl Keys {
    pub fn of(path: &Path, arcade: bool, initial_rotation: bool) -> Keys {
        let mut steps = [Step::Drop; KEYS_MAX];
        let mut n = 0;
        for &m in path.moves() {
            steps[n] = Step::Move(m);
            n += 1;
        }
        steps[n] = Step::Drop;
        n += 1;
        if arcade {
            steps[n] = Step::Lock;
            n += 1;
        }
        Keys { steps, len: n as u8, held_turn: initial_rotation && path.held_turn }
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps[..self.len as usize]
    }

    /// How many keys.
    pub fn count(&self) -> u8 {
        self.len
    }
}

/// The keys of the drop: one (the hard drop) in the Standard style, two in the Arcade (the drop, then soft drop
/// to lock at once).
pub const fn drop_keys(arcade: bool) -> u8 {
    if arcade {
        2
    } else {
        1
    }
}

// ---- Places

/// A shape at rest: its cells from (0, 0) at its lowest row and leftmost column, sorted, and its width.
type Shape = ([(i8, i8); 4], i8);

/// A piece's shapes at rest, each the same shape counted once in rotation order (Spawn, Right, Half, Left): its
/// cells from (0, 0) at its lowest row and leftmost column, sorted, and its width. I, S and Z have two, O one, T, J
/// and L four.
fn shapes(piece: Piece) -> ([Shape; 4], usize) {
    let mut out = [([(0, 0); 4], 0); 4];
    let mut n = 0;
    for rot in [Rot::Spawn, Rot::Right, Rot::Half, Rot::Left] {
        let (cells, w) = normal(&piece.cells(rot));
        if !out[..n].iter().any(|s| s.0 == cells) {
            out[n] = (cells, w);
            n += 1;
        }
    }
    (out, n)
}

/// Cells moved to (0, 0) at their lowest row and leftmost column, sorted, and their width.
fn normal(cells: &[(i8, i8); 4]) -> ([(i8, i8); 4], i8) {
    let x0 = cells.iter().map(|c| c.0).min().unwrap_or(0);
    let x1 = cells.iter().map(|c| c.0).max().unwrap_or(0);
    let y0 = cells.iter().map(|c| c.1).min().unwrap_or(0);
    let mut out = cells.map(|(x, y)| (x - x0, y - y0));
    out.sort_unstable();
    (out, x1 - x0 + 1)
}

/// The places of `piece`: one for each shape and column, in shape order, then from the left.
fn count_of(piece: Piece) -> usize {
    let (s, n) = shapes(piece);
    s[..n].iter().map(|&(_, w)| COLS - w as usize + 1).sum()
}

/// The first place of `piece` (the places go I, O, T, S, Z, J, L).
pub fn first_of(piece: Piece) -> usize {
    Piece::ALL.iter().take_while(|&&p| p != piece).map(|&p| count_of(p)).sum()
}

/// The piece and its cells at rest for place `i` (None past SPOTS).
pub fn spot(i: u8) -> Option<(Piece, [(i8, i8); 4])> {
    let mut i = i as usize;
    for p in Piece::ALL {
        let (s, n) = shapes(p);
        for &(cells, w) in &s[..n] {
            let cols = COLS - w as usize + 1;
            if i < cols {
                return Some((p, cells.map(|(x, y)| (x + i as i8, y))));
            }
            i -= cols;
        }
    }
    None
}

/// The place of `piece` resting at `cells` on the floor of an empty field, if it is one.
pub fn spot_of(piece: Piece, cells: &[(i8, i8); 4]) -> Option<u8> {
    spot_in(&shapes(piece), first_of(piece), cells)
}

/// `spot_of` with the piece's shapes and first place already found (the solver's, once a piece).
fn spot_in(shapes: &([Shape; 4], usize), first: usize, cells: &[(i8, i8); 4]) -> Option<u8> {
    let x0 = cells.iter().map(|c| c.0).min()?;
    if cells.iter().map(|c| c.1).min()? != 0 || x0 < 0 {
        return None;
    }
    let (cells, w) = normal(cells);
    let (s, n) = shapes;
    let mut at = first;
    for &(shape, sw) in &s[..*n] {
        let cols = COLS - sw as usize + 1;
        if shape == cells && (x0 as usize) < cols && w == sw {
            return Some((at + x0 as usize) as u8);
        }
        at += cols;
    }
    None
}

// ---- The solver

/// The fewest keys to every place, by place, for one set of rules.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Solution {
    paths: Vec<Path>,
}

impl Solution {
    /// The fewest keys to place `i` before the drop.
    pub fn path(&self, i: u8) -> Path {
        self.paths.get(i as usize).copied().unwrap_or(Path::EMPTY)
    }

    /// Place `i`'s fewest keys as pressed, the drop's with them.
    pub fn keys(&self, i: u8, arcade: bool, initial_rotation: bool) -> Keys {
        Keys::of(&self.path(i), arcade, initial_rotation)
    }

    /// How many keys place `i` takes at the fewest, the drop's with them.
    pub fn fewest(&self, i: u8, arcade: bool) -> u8 {
        self.path(i).len + drop_keys(arcade)
    }
}

/// The box places the search keeps apart: x from -3, y from -3, 16 by 48 a rotation (a board is 40 rows).
const GRID_W: i32 = 16;
const GRID_H: i32 = 48;

fn grid_at(a: &Active) -> Option<usize> {
    let (x, y) = (a.x as i32 + 3, a.y as i32 + 3);
    ((0..GRID_W).contains(&x) && (0..GRID_H).contains(&y))
        .then(|| (a.rot.index() as i32 * GRID_W * GRID_H + x * GRID_H + y) as usize)
}

/// The fewest keys to every place of every piece on an empty field, by `rules` (DESIGN.md 7.13): a search over the
/// piece's places from where it enters (after its entry drop), one key at a time, each key the engine's own move;
/// a place reached is where the piece rests when it drops straight down from there. The first paths to reach a place
/// are its fewest; among those, fewer turns, then turns before shifts.
pub fn solve(rules: &Rules) -> Solution {
    let board = Board::new();
    let mut paths = vec![None::<Path>; SPOTS];
    let cells = (4 * GRID_W * GRID_H) as usize;
    let mut seen = vec![false; cells];
    let mut slot = vec![u16::MAX; cells];
    for piece in Piece::ALL {
        seen.iter_mut().for_each(|s| *s = false);
        let (s, first, n) = (shapes(piece), first_of(piece), count_of(piece));
        let (x, y) = rules.entry_place(piece);
        let plain = Active { piece, rot: Rot::Spawn, x, y };
        let entry = rules.entry_drop(&board, plain);
        // (a turn held while the piece enters: turned where it enters, no kicks, then the entry drop)
        let held = |turn: Turn| -> Option<Active> {
            let a = Active { rot: Rot::Spawn.turned(turn), ..plain };
            (rules.fits(&board, &a) && (turn != Turn::Half || rules.half_turns)).then(|| rules.entry_drop(&board, a))
        };
        let mut level = vec![(entry, Path::EMPTY)];
        if let Some(g) = grid_at(&entry) {
            seen[g] = true;
        }
        for depth in 0..=MOVES_MAX {
            for &(a, p) in &level {
                // (where it rests, dropped straight down the empty field: its lowest cells on the floor)
                let cells = a.cells();
                let floor = cells.iter().map(|c| c.1).min().unwrap_or(0);
                let Some(i) = spot_in(&s, first, &cells.map(|(x, y)| (x, y - floor))) else { continue };
                let best = &mut paths[i as usize];
                if best.is_none_or(|b| p.rank() < b.rank()) {
                    *best = Some(p);
                }
            }
            // (every place of the piece reached: a deeper key can only make a path longer)
            if depth == MOVES_MAX || paths[first..first + n].iter().all(Option::is_some) {
                break;
            }
            let mut next: Vec<(Active, Path)> = Vec::new();
            for &(a, p) in &level {
                for m in Move::ALL {
                    let Some(b) = m.apply(rules, &board, a) else { continue };
                    let Some(g) = grid_at(&b) else { continue };
                    if seen[g] {
                        continue;
                    }
                    let mut q = p.then(m);
                    if p.is_empty() {
                        q.held_turn = m.turn().and_then(held) == Some(b);
                    }
                    match slot[g] {
                        u16::MAX => {
                            slot[g] = next.len() as u16;
                            next.push((b, q));
                        }
                        k => {
                            let e = &mut next[k as usize];
                            if q.rank() < e.1.rank() {
                                e.1 = q;
                            }
                        }
                    }
                }
            }
            if next.is_empty() {
                break;
            }
            for (b, _) in &next {
                if let Some(g) = grid_at(b) {
                    seen[g] = true;
                    slot[g] = u16::MAX;
                }
            }
            level = next;
        }
    }
    Solution { paths: paths.into_iter().map(|p| p.unwrap_or(Path::EMPTY)).collect() }
}

// ---- A player's book

/// What the coach remembers of a player for one setting of half turns (DESIGN.md 7.13): how far the default program
/// has come, and each place's mistakes and correct drills since its last.
#[derive(Clone, Debug, Default)]
pub struct Book {
    /// The default program's next drill; SPOTS once it has been played through.
    pub next: u16,
    /// Each place's mistakes, all time; empty until the first drill is recorded (a player who never opens the coach
    /// keeps nothing on the heap for it).
    misses: Vec<u16>,
    /// Each place's correct drills in a row since its last mistake, up to STREAK_OUT; empty as `misses` is.
    streak: Vec<u8>,
}

impl PartialEq for Book {
    fn eq(&self, o: &Book) -> bool {
        self.next == o.next && (0..SPOTS as u8).all(|i| self.misses(i) == o.misses(i) && self.streak(i) == o.streak(i))
    }
}

impl Eq for Book {}

impl Book {
    /// Place `i`'s mistakes, all time.
    pub fn misses(&self, i: u8) -> u16 {
        self.misses.get(i as usize).copied().unwrap_or(0)
    }

    /// Place `i`'s correct drills in a row since its last mistake.
    pub fn streak(&self, i: u8) -> u8 {
        self.streak.get(i as usize).copied().unwrap_or(0)
    }

    /// Room for every place's counts, once there is one to keep.
    fn grow(&mut self) {
        if self.misses.len() < SPOTS {
            self.misses.resize(SPOTS, 0);
            self.streak.resize(SPOTS, 0);
        }
    }

    /// A drill of place `i`: a mistake counts and starts its streak again, a correct one adds to its streak.
    pub fn record(&mut self, i: u8, correct: bool) {
        let i = i as usize;
        if i >= SPOTS {
            return;
        }
        self.grow();
        if correct {
            self.streak[i] = (self.streak[i] + 1).min(STREAK_OUT);
        } else {
            self.misses[i] = self.misses[i].saturating_add(1);
            self.streak[i] = 0;
        }
    }

    /// Whether place `i` is on the weak list: missed, and not yet right STREAK_OUT times in a row since.
    pub fn is_weak(&self, i: u8) -> bool {
        (i as usize) < SPOTS && self.misses(i) > 0 && self.streak(i) < STREAK_OUT
    }

    /// The weak places, the most missed first (then in program order).
    pub fn weak(&self) -> Vec<u8> {
        let mut v: Vec<u8> = (0..SPOTS as u8).filter(|&i| self.is_weak(i)).collect();
        v.sort_by_key(|&i| (core::cmp::Reverse(self.misses(i)), i));
        v
    }

    /// A run's drills, and the default program's bookmark moved on past those it played.
    pub fn record_run(&mut self, run: &CoachRun) {
        for d in &run.done {
            self.record(d.spot, d.correct());
        }
        if let ProgramKind::Default { from } = run.program.kind {
            let to = (from as usize + run.done.len()).min(SPOTS) as u16;
            self.next = self.next.max(to);
        }
    }

    fn encode(&self, out: &mut Vec<u8>) {
        put_varint(out, self.next as u64);
        let marked: Vec<u8> = (0..SPOTS as u8).filter(|&i| self.misses(i) > 0 || self.streak(i) > 0).collect();
        put_varint(out, marked.len() as u64);
        for i in marked {
            out.push(i);
            put_varint(out, self.misses(i) as u64);
            out.push(self.streak(i));
        }
    }

    fn decode(r: &mut Reader<'_>) -> Option<Book> {
        let mut b = Book { next: r.varint16()?.min(SPOTS as u16), ..Book::default() };
        let n = r.varint()? as usize;
        if n > SPOTS {
            return None;
        }
        for _ in 0..n {
            let i = r.u8()? as usize;
            let misses = r.varint16()?;
            let streak = r.u8()?;
            if i >= SPOTS {
                return None;
            }
            b.grow();
            b.misses[i] = misses;
            b.streak[i] = streak.min(STREAK_OUT);
        }
        Some(b)
    }
}

/// The coach's books in the save: one with half turns off, one with them on (the fewest keys of a flipped T, J or
/// L differ between them: one key or two). The control style changes only the drop's keys, which are the same for
/// every place, so both styles share a book.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CoachBooks {
    books: [Book; 2],
}

/// The layout of the save's coach section.
const BOOKS_FORMAT: u8 = 1;

impl CoachBooks {
    pub fn book(&self, half_turns: bool) -> &Book {
        &self.books[half_turns as usize]
    }

    pub fn book_mut(&mut self, half_turns: bool) -> &mut Book {
        &mut self.books[half_turns as usize]
    }

    pub fn is_empty(&self) -> bool {
        self.books.iter().all(|b| b.next == 0 && b.misses.is_empty())
    }

    pub fn encode(&self, out: &mut Vec<u8>) {
        out.push(BOOKS_FORMAT);
        out.push(self.books.len() as u8);
        for b in &self.books {
            b.encode(out);
        }
    }

    /// None when the bytes are not a coach section this version reads.
    pub fn decode(bytes: &[u8]) -> Option<CoachBooks> {
        let mut r = Reader::new(bytes);
        if r.u8()? != BOOKS_FORMAT {
            return None;
        }
        let n = r.u8()? as usize;
        let mut c = CoachBooks::default();
        for i in 0..n {
            let b = Book::decode(&mut r)?;
            if let Some(slot) = c.books.get_mut(i) {
                *slot = b;
            }
        }
        Some(c)
    }
}

// ---- Programs

/// What a program is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProgramKind {
    /// Every place in order, from place `from` (the book's bookmark) to the last.
    Default { from: u16 },
    /// The player's weak places, the most missed first, filled up with places to review.
    Weak,
    /// Nothing weak: a few places of every piece.
    Review,
}

/// A run's drills: the places, in the order they come.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub kind: ProgramKind,
    pub drills: Vec<u8>,
}

impl Program {
    /// Every place in order, from `from`.
    pub fn default_from(from: u16) -> Program {
        let from = from.min(SPOTS as u16);
        Program { kind: ProgramKind::Default { from }, drills: (from as u8..SPOTS as u8).collect() }
    }

    /// The next program for a player's book (DESIGN.md 7.13): the default program until it has been played through;
    /// then the weak places, the most missed first, each as many times as it still needs correct drills (grouped by
    /// piece, its places taking turns), filled up to PROGRAM_MIN drills with other places; with nothing weak, a
    /// review of REVIEW_EACH places of every piece. `seed` picks the places to review.
    pub fn next_for(book: &Book, seed: u64) -> Program {
        if (book.next as usize) < SPOTS {
            return Program::default_from(book.next);
        }
        let mut rng = Rng::new(seed, streams::MODE);
        let weak: Vec<u8> = book.weak().into_iter().take(WEAK_MAX).collect();
        if weak.is_empty() {
            let mut drills = Vec::new();
            for p in Piece::ALL {
                let (first, n) = (first_of(p), count_of(p));
                let mut pool: Vec<u8> = (first..first + n).map(|i| i as u8).collect();
                let mut picked = Vec::new();
                for _ in 0..REVIEW_EACH.min(n) {
                    let k = rng.below(pool.len() as u32) as usize;
                    picked.push(pool.remove(k));
                }
                picked.sort_unstable();
                drills.extend(picked);
            }
            return Program { kind: ProgramKind::Review, drills };
        }
        // The pieces in the order of their most missed place; each piece's places take turns, each as many times as
        // it still needs.
        let mut pieces: Vec<Piece> = Vec::new();
        for &i in &weak {
            let p = spot(i).map_or(Piece::I, |s| s.0);
            if !pieces.contains(&p) {
                pieces.push(p);
            }
        }
        let mut drills = Vec::new();
        for p in pieces {
            let mut left: Vec<(u8, u8)> = weak
                .iter()
                .filter(|&&i| spot(i).map(|s| s.0) == Some(p))
                .map(|&i| (i, STREAK_OUT - book.streak(i).min(STREAK_OUT)))
                .collect();
            while left.iter().any(|e| e.1 > 0) {
                for e in left.iter_mut().filter(|e| e.1 > 0) {
                    drills.push(e.0);
                    e.1 -= 1;
                }
            }
        }
        // Filled up with places to review, none of them weak, in program order.
        let mut more = Vec::new();
        let mut pool: Vec<u8> = (0..SPOTS as u8).filter(|&i| !book.is_weak(i)).collect();
        while drills.len() + more.len() < PROGRAM_MIN && !pool.is_empty() {
            let k = rng.below(pool.len() as u32) as usize;
            more.push(pool.remove(k));
        }
        more.sort_unstable();
        drills.extend(more);
        Program { kind: ProgramKind::Weak, drills }
    }
}

// ---- A run's drills

/// One drill done: its place, the keys pressed, the fewest, and whether the piece came to rest there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Drill {
    pub spot: u8,
    pub keys: u8,
    pub fewest: u8,
    pub right_spot: bool,
}

impl Drill {
    /// The right place with no more keys than the fewest (DESIGN.md 7.13: fewer, as the Arcade style's soft drop
    /// alone or a wait for the lock delay can be, is correct too).
    pub const fn correct(&self) -> bool {
        self.right_spot && self.keys <= self.fewest
    }
}

/// A run of the coach: its program, the drills done, and what the key count of the drill in play starts from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoachRun {
    pub program: Program,
    pub done: Vec<Drill>,
    /// The run's presses when the last drill locked: the drill in play's keys are those since.
    pub(crate) mark: u32,
    /// A turn held from before that lock into the entry of the drill in play (initial rotation): its key was
    /// counted for the drill before, and counts for this one too, once.
    pub(crate) credit: u8,
    /// The turns held when the last drill locked and held since (bits by `Action::index`).
    pub(crate) held_at_lock: u16,
}

impl CoachRun {
    pub fn new(program: Program) -> CoachRun {
        CoachRun { program, done: Vec::new(), mark: 0, credit: 0, held_at_lock: 0 }
    }

    /// The place of the drill in play (or next to come), if the program has one left.
    pub fn in_play(&self) -> Option<u8> {
        self.program.drills.get(self.done.len()).copied()
    }

    /// The drills done with the fewest keys.
    pub fn fewest_count(&self) -> usize {
        self.done.iter().filter(|d| d.correct()).count()
    }

    /// This run's most missed places (up to `n`), the most missed first, then the first missed: (place, mistakes).
    pub fn top_mistakes(&self, n: usize) -> Vec<(u8, u16)> {
        let mut v: Vec<(u8, u16, usize)> = Vec::new();
        for (k, d) in self.done.iter().enumerate().filter(|(_, d)| !d.correct()) {
            match v.iter_mut().find(|e| e.0 == d.spot) {
                Some(e) => e.1 += 1,
                None => v.push((d.spot, 1, k)),
            }
        }
        v.sort_by_key(|e| (core::cmp::Reverse(e.1), e.2));
        v.into_iter().take(n).map(|e| (e.0, e.1)).collect()
    }

    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        match self.program.kind {
            ProgramKind::Default { from } => {
                out.push(0);
                put_varint(out, from as u64);
            }
            ProgramKind::Weak => out.push(1),
            ProgramKind::Review => out.push(2),
        }
        put_varint(out, self.program.drills.len() as u64);
        out.extend_from_slice(&self.program.drills);
        put_varint(out, self.done.len() as u64);
        for d in &self.done {
            out.extend_from_slice(&[d.spot, d.keys, d.fewest, d.right_spot as u8]);
        }
        put_varint(out, self.mark as u64);
        out.push(self.credit);
        put_varint(out, self.held_at_lock as u64);
    }

    pub(crate) fn decode(r: &mut Reader<'_>) -> Option<CoachRun> {
        let kind = match r.u8()? {
            0 => ProgramKind::Default { from: r.varint16()? },
            1 => ProgramKind::Weak,
            2 => ProgramKind::Review,
            _ => return None,
        };
        let n = r.varint()? as usize;
        let drills = r.take(n)?.to_vec();
        if drills.iter().any(|&i| i as usize >= SPOTS) {
            return None;
        }
        let k = r.varint()? as usize;
        if k > drills.len() {
            return None;
        }
        let mut done = Vec::with_capacity(k);
        for _ in 0..k {
            let b = r.take(4)?;
            done.push(Drill { spot: b[0], keys: b[1], fewest: b[2], right_spot: b[3] != 0 });
        }
        let mark = r.varint32()?;
        let credit = r.u8()?;
        let held_at_lock = r.varint16()?;
        Some(CoachRun { program: Program { kind, drills }, done, mark, credit, held_at_lock })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::Kicks;

    fn rules(half_turns: bool) -> Rules {
        Rules { half_turns, ..Rules::default() }
    }

    #[test]
    fn every_piece_has_its_places_and_each_is_found_again_by_its_cells() {
        let counts: Vec<usize> = Piece::ALL.iter().map(|&p| count_of(p)).collect();
        assert_eq!(counts, [17, 9, 34, 17, 17, 34, 34]);
        assert_eq!(counts.iter().sum::<usize>(), SPOTS);
        assert_eq!(Piece::ALL.map(first_of), [0, 17, 26, 60, 77, 94, 128], "the places go I, O, T, S, Z, J, L");
        for i in 0..SPOTS as u8 {
            let (p, cells) = spot(i).unwrap();
            assert_eq!(spot_of(p, &cells), Some(i));
            assert!(cells.iter().all(|&(x, y)| (0..COLS as i8).contains(&x) && y >= 0));
            assert_eq!(cells.iter().map(|c| c.1).min(), Some(0), "{i}: on the floor");
        }
        assert_eq!(spot(SPOTS as u8), None);
        // The I lies flat first, from the left, then stands.
        assert_eq!(spot(0), Some((Piece::I, [(0, 0), (1, 0), (2, 0), (3, 0)])));
        assert_eq!(spot(7), Some((Piece::I, [(0, 0), (0, 1), (0, 2), (0, 3)])));
        // (off the floor, or not the piece's shape: no place)
        assert_eq!(spot_of(Piece::I, &[(0, 1), (1, 1), (2, 1), (3, 1)]), None);
        assert_eq!(spot_of(Piece::O, &[(0, 0), (1, 0), (2, 0), (3, 0)]), None);
    }

    #[test]
    fn the_solver_reaches_every_place_with_the_engines_moves() {
        for half in [true, false] {
            for kicks in [Kicks::Standard, Kicks::None] {
                for initial_rotation in [false, true] {
                    let r = Rules { kicks, initial_rotation, ..rules(half) };
                    let s = solve(&r);
                    let board = Board::new();
                    for i in 0..SPOTS as u8 {
                        let path = s.path(i);
                        let (piece, cells) = spot(i).unwrap();
                        // Every place has its keys, at most 4 before the drop (3 with half turns), and they put
                        // the piece there.
                        assert!(path.len() <= if half { 3 } else { 4 }, "{i}: {:?}", path.moves());
                        let (x, y) = r.entry_place(piece);
                        let mut a = r.entry_drop(&board, Active { piece, rot: Rot::Spawn, x, y });
                        for m in path.moves() {
                            a = m.apply(&r, &board, a).unwrap();
                        }
                        while r.fits(&board, &a.moved(0, -1)) {
                            a = a.moved(0, -1);
                        }
                        assert_eq!(spot_of(piece, &a.cells()), Some(i), "{i}: {:?}", path.moves());
                        assert_eq!(spot_of(piece, &cells), Some(i));
                        assert!(!s.keys(i, false, false).held_turn, "initial rotation off: no turn held");
                        if !half {
                            assert!(!path.moves().contains(&Move::Half));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_fewest_keys_of_a_few_places() {
        let s = solve(&rules(true));
        let moves = |i: usize| s.path(i as u8).moves().to_vec();
        // The I flat at the far left: left held to the wall, then the drop.
        assert_eq!(moves(0), [Move::LeftWall]);
        assert_eq!(s.fewest(0, false), 2);
        assert_eq!(s.keys(0, false, false).steps(), [Step::Move(Move::LeftWall), Step::Drop]);
        // Where it enters (columns 3 to 6): the drop alone; at the far right, right held.
        assert_eq!(moves(3), []);
        assert_eq!(moves(6), [Move::RightWall]);
        // Two columns from where it enters: two taps (as few keys as held to the wall and a tap back, and taps
        // come first in the tie order).
        assert_eq!(moves(1), [Move::Left, Move::Left]);
        assert_eq!(moves(5), [Move::Right, Move::Right]);
        // The O: from the wall, held; next to where it enters, a tap.
        let o = first_of(Piece::O);
        assert_eq!(moves(o), [Move::LeftWall]);
        assert_eq!(moves(o + 3), [Move::Left]);
        assert_eq!(moves(o + 4), []);
        // A flipped T with half turns, and with two quarter turns without them.
        let t_half = first_of(Piece::T) + 8 + 9 + 3;
        assert_eq!(moves(t_half), [Move::Half]);
        let quarter = solve(&rules(false));
        assert_eq!(quarter.path(t_half as u8).moves(), [Move::Cw, Move::Cw]);
        // The Arcade style: the drop, then the soft drop that locks.
        assert_eq!(s.fewest(0, true), 3);
        assert_eq!(s.keys(0, true, false).steps(), [Step::Move(Move::LeftWall), Step::Drop, Step::Lock]);
        // A tie goes to the turn first: the T pointing right one column right of where it turns to, "rotate
        // right, right" (not "right, rotate right").
        let t_right = first_of(Piece::T) + 8;
        assert_eq!(moves(t_right + 4), [Move::Cw]);
        assert_eq!(moves(t_right + 5), [Move::Cw, Move::Right]);
        // A wall can make a shift come first: the I standing one column from the left wall is "left held, rotate
        // left" (turned first, held left, it would stand against the wall).
        assert_eq!(moves(8), [Move::LeftWall, Move::Ccw]);
        assert_eq!(moves(7), [Move::Cw, Move::LeftWall]);
    }

    #[test]
    fn a_turn_held_while_the_piece_enters_is_the_turn_it_replaces() {
        // On an empty field a turn held into the entry puts every piece where the turn after it would, so the first
        // turn of every place may be held.
        let r = Rules { initial_rotation: true, ..rules(true) };
        let s = solve(&r);
        for i in 0..SPOTS as u8 {
            let p = s.path(i);
            assert_eq!(p.held_turn(), p.moves().first().is_some_and(|m| m.is_turn()), "{i}");
            assert_eq!(s.keys(i, false, true).held_turn, p.held_turn());
            assert!(!s.keys(i, false, false).held_turn, "initial rotation off: no turn held");
        }
    }

    #[test]
    fn kicks_change_no_fewest_keys_on_an_empty_field() {
        // (the books are kept by half turns alone: DESIGN.md 7.13)
        for half in [true, false] {
            let a = solve(&rules(half));
            let b = solve(&Rules { kicks: Kicks::None, ..rules(half) });
            for i in 0..SPOTS as u8 {
                assert_eq!(a.path(i).len(), b.path(i).len(), "{i}");
            }
        }
    }

    #[test]
    fn a_book_counts_mistakes_and_lets_a_place_go_after_three_correct() {
        let mut b = Book::default();
        assert!(b.weak().is_empty());
        b.record(5, false);
        b.record(9, false);
        b.record(9, false);
        assert_eq!(b.weak(), [9, 5]);
        b.record(9, true);
        b.record(9, true);
        assert!(b.is_weak(9));
        b.record(9, true);
        assert!(!b.is_weak(9), "three correct in a row");
        assert_eq!(b.weak(), [5]);
        // A mistake again: back on the list, its streak from nothing.
        b.record(9, false);
        assert_eq!(b.weak(), [9, 5]);
        b.record(9, true);
        b.record(9, true);
        b.record(9, false);
        b.record(9, true);
        assert!(b.is_weak(9));
        assert_eq!((b.misses(9), b.streak(9)), (4, 1));
    }

    #[test]
    fn the_default_program_goes_through_every_place_in_order_from_its_bookmark() {
        let b = Book::default();
        let p = Program::next_for(&b, 1);
        assert_eq!(p.kind, ProgramKind::Default { from: 0 });
        assert_eq!(p.drills, (0..SPOTS as u8).collect::<Vec<_>>());
        // A first run left after 20 drills: the next starts at the 21st.
        let mut run = CoachRun::new(p);
        for i in 0..20u8 {
            run.done.push(Drill { spot: i, keys: 2, fewest: 2, right_spot: true });
        }
        let mut b = Book::default();
        b.record_run(&run);
        assert_eq!(b.next, 20);
        assert_eq!(Program::next_for(&b, 1).drills.first(), Some(&20));
        assert_eq!(Program::next_for(&b, 1).drills.len(), SPOTS - 20);
    }

    #[test]
    fn after_the_default_program_the_most_missed_places_come_first() {
        let mut b = Book { next: SPOTS as u16, ..Book::default() };
        // A T place missed three times, an I place twice, another T place once (and right once since).
        let (t1, t2, i1) = (30u8, 40u8, 2u8);
        for _ in 0..3 {
            b.record(t1, false);
        }
        b.record(i1, false);
        b.record(i1, false);
        b.record(t2, false);
        b.record(t2, true);
        let p = Program::next_for(&b, 7);
        assert_eq!(p.kind, ProgramKind::Weak);
        // The T first (its place is the most missed), its two places taking turns (t2 needs two more), then the I.
        assert_eq!(p.drills[..8], [t1, t2, t1, t2, t1, i1, i1, i1]);
        // Filled up to PROGRAM_MIN with places that are not weak, in program order.
        assert_eq!(p.drills.len(), PROGRAM_MIN);
        let rest = &p.drills[8..];
        assert!(rest.iter().all(|&i| !b.is_weak(i)));
        assert!(rest.windows(2).all(|w| w[0] < w[1]));
        // The same book and seed, the same program.
        assert_eq!(Program::next_for(&b, 7), p);
        // Nothing weak: a review, four places of every piece.
        let clear = Book { next: SPOTS as u16, ..Book::default() };
        let r = Program::next_for(&clear, 3);
        assert_eq!(r.kind, ProgramKind::Review);
        assert_eq!(r.drills.len(), 7 * REVIEW_EACH);
        for (k, p) in Piece::ALL.iter().enumerate() {
            let part = &r.drills[k * REVIEW_EACH..(k + 1) * REVIEW_EACH];
            assert!(part.iter().all(|&i| spot(i).unwrap().0 == *p));
            assert!(part.windows(2).all(|w| w[0] < w[1]));
        }
    }

    #[test]
    fn a_run_counts_its_mistakes_and_its_most_missed() {
        let mut run = CoachRun::new(Program::default_from(0));
        let d = |spot, keys, right_spot| Drill { spot, keys, fewest: 2, right_spot };
        run.done = vec![d(0, 2, true), d(1, 3, true), d(2, 2, false), d(1, 4, true), d(3, 1, true), d(2, 2, false)];
        assert_eq!(run.fewest_count(), 2);
        assert_eq!(run.top_mistakes(3), [(1, 2), (2, 2)]);
        assert_eq!(run.in_play(), Some(6));
        let mut out = Vec::new();
        run.mark = 77;
        run.credit = 1;
        run.held_at_lock = 0b10000;
        run.encode(&mut out);
        assert_eq!(CoachRun::decode(&mut Reader::new(&out)), Some(run));
    }

    #[test]
    fn the_books_round_trip_and_refuse_what_they_cannot_read() {
        let mut c = CoachBooks::default();
        assert!(c.is_empty());
        c.book_mut(true).record(4, false);
        c.book_mut(false).next = 30;
        c.book_mut(false).record(161, true);
        let mut out = Vec::new();
        c.encode(&mut out);
        assert_eq!(CoachBooks::decode(&out), Some(c.clone()));
        assert_eq!(c.book(true).misses(4), 1);
        assert_eq!(CoachBooks::decode(&[2, 2]), None, "a newer layout");
        assert_eq!(CoachBooks::decode(&out[..out.len() - 1]), None);
    }
}
