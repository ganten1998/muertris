//! The finesse coach, Escuela (DESIGN.md 7.13): the fewest keys that bring each piece to each place it can rest on
//! an empty field, the program of drills that teaches them, a run's drills and the book of a player's mistakes the
//! save keeps. And finesse in every mode (7.14): every lock judged against the fewest keys on the board as it is,
//! with the coach's counting and search.
//!
//! The solver works the keys out with the engine's own moves (`Rules::fits`, `Rules::turned`, `Rules::entry_place`,
//! `Rules::entry_drop`): its kicks and walls are the game's, never a copy, so what the coach shows is what the keys
//! do in play.

use alloc::vec;
use alloc::vec::Vec;

use game_core::rng::streams;
use game_core::{
    kick_offsets, turns_arcade, Active, Board, Cell, Gravity, LockReport, Micros, Piece, Rng, Rot, RowMask, Rules,
    Spin, Turn, COLS, ROWS,
};
use game_handling::{frame_time, frames_of, Action, HandlingConfig, HeldSet};

use crate::codec::{put_varint, Reader};

/// The places a piece can rest on an empty field ten columns wide, every piece: I 17, O 9, T 34, S 17, Z 17, J 34,
/// L 34. A place is its cells, so an S standing upright is one place whichever way it turned to stand.
pub const SPOTS: usize = 162;

/// The most keys the search tries before the drop (a test finds no place over 4: a flipped T, J or L one column
/// from a wall without half turns, two turns and two taps).
pub const MOVES_MAX: usize = 5;

/// The most keys a place's fewest take, the drop's one or two with them.
pub const KEYS_MAX: usize = MOVES_MAX + 2;

/// The most work a lock's decision does (DESIGN.md 7.14), in its steps (`Work`): past it the lock is not judged.
pub const DECIDE_MAX: u32 = 1100;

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

    /// The tie order among paths of as many keys: fewer turns; then turns before shifts key by key.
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
    /// The hard drop key (the Arcade style's drop key, which does not lock).
    Drop,
    /// The Arcade style's soft drop after the drop key, which locks the piece at once.
    Lock,
}

/// A place's fewest keys as the player presses them: the moves, then the drop the coach shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Keys {
    steps: [Step; KEYS_MAX],
    len: u8,
    /// The first key, a turn, may be held while the piece enters (initial rotation on).
    pub held_turn: bool,
}

impl Keys {
    /// A path's keys by `rules`: its moves, then the style's drop.
    fn of(path: &Path, rules: &Rules) -> Keys {
        let drop: &[Step] = if rules.arcade { &[Step::Drop, Step::Lock] } else { &[Step::Drop] };
        let mut steps = [Step::Drop; KEYS_MAX];
        let mut n = 0;
        for step in path.moves().iter().map(|&m| Step::Move(m)).chain(drop.iter().copied()) {
            steps[n] = step;
            n += 1;
        }
        Keys { steps, len: n as u8, held_turn: rules.initial_rotation && path.held_turn }
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps[..self.len as usize]
    }

    /// How many keys.
    pub fn count(&self) -> u8 {
        self.len
    }

    /// These keys as `n` of them, for a drill whose fewest is counted with the drop the player used (`Drill::judged`):
    /// all of them, or the Arcade style's without the drop key, as soft drop alone takes the piece down too. None where
    /// they are no `n` keys (a drop not the style's own, on a piece with fewer moves than the place takes).
    pub fn as_many(&self, n: u8) -> Option<Keys> {
        let mut k = *self;
        if n + 1 == k.len && k.len >= 2 && k.steps[k.len as usize - 1] == Step::Lock {
            k.steps[k.len as usize - 2] = Step::Lock;
            k.len -= 1;
        }
        (k.len == n).then_some(k)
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

/// The first place of `piece` (the places go I, O, T, S, Z, J, L, as many of each as `count_of` says: a test holds
/// the two together; a lock's judging looks it up).
pub fn first_of(piece: Piece) -> usize {
    [0, 17, 26, 60, 77, 94, 128][piece.index()]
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
    let (mask, x0, y0) = mask_of(cells);
    if y0 != 0 || x0 < 0 {
        return None;
    }
    let (masks, n) = SHAPE_MASKS[piece.index()];
    let mut at = first_of(piece);
    for &(m, w) in &masks[..n] {
        let cols = COLS - w as usize + 1;
        if m == mask && (x0 as usize) < cols {
            return Some((at + x0 as usize) as u8);
        }
        at += cols;
    }
    None
}

/// Cells as a mask: a bit each, (x - x0) + 4 (y - y0) from their leftmost column x0 and lowest row y0 (the cells of
/// one piece fit in four by four); and x0 and y0.
const fn mask_of(cells: &[(i8, i8); 4]) -> (u16, i8, i8) {
    let (mut x0, mut y0, mut i) = (i8::MAX, i8::MAX, 0);
    while i < 4 {
        x0 = if cells[i].0 < x0 { cells[i].0 } else { x0 };
        y0 = if cells[i].1 < y0 { cells[i].1 } else { y0 };
        i += 1;
    }
    let (mut mask, mut i) = (0u16, 0);
    while i < 4 {
        let (dx, dy) = (cells[i].0 - x0, cells[i].1 - y0);
        if dx < 4 && dy < 4 {
            mask |= 1 << (dx + 4 * dy);
        }
        i += 1;
    }
    (mask, x0, y0)
}

/// By piece (`Piece::index`), each rotation's cells (`Piece::cells`), as a page is read: the top row first, each from
/// the left.
const ROTATIONS: [[[(i8, i8); 4]; 4]; 7] = {
    let mut out = [[[(0, 0); 4]; 4]; 7];
    let mut p = 0;
    while p < 7 {
        let mut r = 0;
        while r < 4 {
            if let (Some(piece), Some(rot)) = (Piece::from_index(p as u8), Rot::from_index(r as u8)) {
                let mut c = piece.cells(rot);
                let mut i = 0;
                while i < 9 {
                    let (a, b) = (c[i % 3], c[i % 3 + 1]);
                    if a.1 < b.1 || (a.1 == b.1 && a.0 > b.0) {
                        (c[i % 3], c[i % 3 + 1]) = (b, a);
                    }
                    i += 1;
                }
                out[p][r] = c;
            }
            r += 1;
        }
        p += 1;
    }
    out
};

/// By piece and rotation, its cells' mask (`mask_of`).
const ROTATION_MASKS: [[(u16, i8, i8); 4]; 7] = {
    let mut out = [[(0, 0, 0); 4]; 7];
    let mut p = 0;
    while p < 7 {
        let mut r = 0;
        while r < 4 {
            out[p][r] = mask_of(&ROTATIONS[p][r]);
            r += 1;
        }
        p += 1;
    }
    out
};

/// By piece and rotation, for a decision's field: the rows of its lowest and highest cells in its box, and the
/// places in a row where only the walls stop it (a bit a column, from FIELD_X columns left of the wall).
const ROTATION_ROWS: [[(i8, i8, u16); 4]; 7] = {
    let mut out = [[(0, 0, 0); 4]; 7];
    let mut p = 0;
    while p < 7 {
        let mut r = 0;
        while r < 4 {
            let c = &ROTATIONS[p][r];
            let (mut lo, mut hi, mut taken, mut i) = (i8::MAX, i8::MIN, 0u32, 0);
            while i < 4 {
                lo = if c[i].1 < lo { c[i].1 } else { lo };
                hi = if c[i].1 > hi { c[i].1 } else { hi };
                taken |= WALLS >> c[i].0 as u32;
                i += 1;
            }
            out[p][r] = (lo, hi, !taken as u16);
            r += 1;
        }
        p += 1;
    }
    out
};

/// By piece, its shapes at rest as `shapes` has them, each a mask (`mask_of`) and its width; and how many.
const SHAPE_MASKS: [([(u16, u8); 4], usize); 7] = {
    let mut out = [([(0, 0); 4], 0); 7];
    let mut p = 0;
    while p < 7 {
        let mut r = 0;
        while r < 4 {
            let cells = &ROTATIONS[p][r];
            let mask = mask_of(cells).0;
            let (mut x0, mut x1, mut i) = (i8::MAX, i8::MIN, 0);
            while i < 4 {
                x0 = if cells[i].0 < x0 { cells[i].0 } else { x0 };
                x1 = if cells[i].0 > x1 { cells[i].0 } else { x1 };
                i += 1;
            }
            let (mut seen, mut j) = (false, 0);
            while j < out[p].1 {
                seen |= out[p].0[j].0 == mask;
                j += 1;
            }
            if !seen {
                let n = out[p].1;
                out[p].0[n] = (mask, (x1 - x0 + 1) as u8);
                out[p].1 = n + 1;
            }
            r += 1;
        }
        p += 1;
    }
    out
};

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

/// The fewest keys to every place, by place, for one set of rules, and each piece's band (DESIGN.md 7.13, 7.14).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Solution {
    paths: Vec<Path>,
    /// By piece: the lowest row any place the piece's search found free touches. A board whose stack is lower
    /// takes the search the same steps as the empty field.
    low: [i8; 7],
}

impl Solution {
    /// The lowest row a place `piece`'s search on the empty field found free touches: on a board whose stack is
    /// no higher (`Board::height() <= low`), the board's fewest keys are this table's (DESIGN.md 7.14).
    pub fn low(&self, piece: Piece) -> i8 {
        self.low[piece.index()]
    }

    /// The fewest keys to place `i` before the drop.
    pub fn path(&self, i: u8) -> Path {
        self.paths.get(i as usize).copied().unwrap_or(Path::EMPTY)
    }

    /// Place `i`'s fewest moves (the number the coach, its books and the counter judge by, `clean`).
    pub fn fewest_moves(&self, i: u8) -> u8 {
        self.path(i).len
    }

    /// Place `i`'s fewest keys as pressed by `rules` (those solved for), the drop with them.
    pub fn keys(&self, i: u8, rules: &Rules) -> Keys {
        Keys::of(&self.path(i), rules)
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

/// A place the search reached, and the first path to it.
type Reached = (Active, Path);

/// The lowest row of a place's cells.
fn bottom(a: &Active) -> i8 {
    a.cells().iter().map(|c| c.1).min().unwrap_or(0)
}

/// The cells of the grid.
const GRID: usize = (4 * GRID_W * GRID_H) as usize;

/// A state the next level reaches with `q`, unless an earlier level reached it; among paths of as many keys to it,
/// the first in the tie order.
fn offer(next: &mut Vec<Reached>, seen: &[bool], slot: &mut [u16], b: Active, q: Path) {
    let Some(k) = grid_at(&b) else { return };
    if seen[k] {
        return;
    }
    match slot[k] {
        u16::MAX => {
            slot[k] = next.len() as u16;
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

/// One piece's search (DESIGN.md 7.13): from where `piece` enters on `board`, the empty field (after its entry drop),
/// one key at a time, each key the engine's own move. Level `d` holds every state first reached with `d` keys, with
/// the first path to it in the tie order (fewer turns, then turns before shifts, then taps before holds); with initial
/// rotation, a turn held while the piece enters is one more way to make the first key. `each` is given the levels from
/// 0 and answers whether to go deeper; the search also ends after MOVES_MAX keys, or when a level reaches nothing new.
/// Returns the lowest row of any place it found free: the piece's band (`Solution::low`). Every test of a place the
/// search makes that the empty field passes is of a place at or above it; those it fails there (the walls, the floor,
/// the ceiling) every board fails.
fn search(rules: &Rules, board: &Board, piece: Piece, each: &mut dyn FnMut(&[Reached]) -> bool) -> i8 {
    let mut seen = vec![false; GRID];
    let mut slot = vec![u16::MAX; GRID];
    let (x, y) = rules.entry_place(piece);
    let plain = Active { piece, rot: rules.entry_rot(piece), x, y };
    let entry = rules.entry_drop(board, plain);
    let mut low = bottom(&plain).min(bottom(&entry));
    // (a turn held while the piece enters: turned where it enters, no kicks, then the entry drop)
    let held = |turn: Turn| -> Option<Active> {
        let a = rules.turned_in_place(plain, turn);
        (rules.fits(board, &a) && (turn != Turn::Half || rules.half_turns)).then(|| rules.entry_drop(board, a))
    };
    let mut level = vec![(entry, Path::EMPTY)];
    if let Some(k) = grid_at(&entry) {
        seen[k] = true;
    }
    for depth in 0..=MOVES_MAX {
        if !each(&level) || depth == MOVES_MAX {
            break;
        }
        let mut next: Vec<Reached> = Vec::new();
        for &(a, p) in &level {
            for m in Move::ALL {
                let b = m.apply(rules, board, a);
                let at_entry = if p.is_empty() { m.turn().and_then(held) } else { None };
                if let Some(h) = at_entry {
                    low = low.min(bottom(&h));
                }
                if let Some(b) = b {
                    low = low.min(bottom(&b));
                    let mut q = p.then(m);
                    q.held_turn |= p.is_empty() && at_entry == Some(b);
                    offer(&mut next, &seen, &mut slot, b, q);
                }
                // (here the turn held as the piece enters puts it where the turn after the entry does, and is nothing
                // new; under rules where it did not, it would be a way of its own)
                if let Some(h) = at_entry.filter(|&h| rules.initial_rotation && Some(h) != b) {
                    let mut q = p.then(m);
                    q.held_turn = true;
                    offer(&mut next, &seen, &mut slot, h, q);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        for (b, _) in &next {
            if let Some(k) = grid_at(b) {
                seen[k] = true;
                slot[k] = u16::MAX;
            }
        }
        level = next;
    }
    low
}

/// The fewest keys to every place of every piece on an empty field, by `rules` (DESIGN.md 7.13): each piece's search
/// over its places from where it enters (after its entry drop), one key at a time, each key the engine's own move; a
/// place reached is where the piece rests when it drops straight down from there. The first paths to reach a place are
/// its fewest; among those, fewer turns, then turns before shifts. And each piece's band (7.14). (The Arcade style's
/// drop key, which moves may follow, saves none here: 7.15.)
pub fn solve(rules: &Rules) -> Solution {
    let board = Board::new();
    let mut paths = vec![None::<Path>; SPOTS];
    let mut low = [0i8; 7];
    for piece in Piece::ALL {
        let (s, first, n) = (shapes(piece), first_of(piece), count_of(piece));
        low[piece.index()] = search(rules, &board, piece, &mut |level| {
            for &(a, p) in level {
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
            !paths[first..first + n].iter().all(Option::is_some)
        });
    }
    Solution { paths: paths.into_iter().map(|p| p.unwrap_or(Path::EMPTY)).collect(), low }
}

// ---- Finesse in every mode (DESIGN.md 7.14)

/// A lock judged: the coach's place of the same shape and columns, and the judge's verdict on its presses (`clean`,
/// against the fewest moves that bring the piece from its entry to where it came to rest on the board as it was).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Judged {
    pub spot: u8,
    pub clean: bool,
    /// The coach's lesson (DESIGN.md 7.14): the stack is lower than the piece's band and the verdict is the one the
    /// empty field gives the same presses, so the coach's book may learn it.
    pub lesson: bool,
}

/// The four cells of the piece that locked: the board after its lock (`after`) less the board it entered on
/// (`before`). The lock's full rows (`cleared`) may have gone already (no line clear delay): they are put back where
/// they stood first. None unless the boards differ by exactly four new cells.
pub fn locked_cells(before: &Board, after: &Board, cleared: RowMask) -> Option<[(i8, i8); 4]> {
    locked_cells_in(before, after, cleared, height(before))
}

/// A row's blocks, a bit a column (cell by cell, with no loop: see `Field`).
#[inline(always)]
fn blocks(row: &[Cell; COLS]) -> u16 {
    const _: () = assert!(COLS == 10);
    let b = |x: usize| (!row[x].is_empty() as u16) << x;
    b(0) | b(1) | b(2) | b(3) | b(4) | b(5) | b(6) | b(7) | b(8) | b(9)
}

/// `Board::height`, as a lock's judging takes it (a test holds the two the same).
fn height(board: &Board) -> u8 {
    let rows = board.rows();
    let mut h = ROWS;
    while h > 0 && blocks(&rows[h - 1]) == 0 {
        h -= 1;
    }
    h as u8
}

/// `locked_cells` with the height of `before` known (`h`): a piece at rest has its lowest cell at most at `h` and its
/// highest three over that, so the rows from four over `h` are empty in both boards and need no look.
fn locked_cells_in(before: &Board, after: &Board, cleared: RowMask, h: u8) -> Option<[(i8, i8); 4]> {
    let (was, now) = (before.rows(), after.rows());
    let all = (1u16 << COLS) - 1;
    // (while a line clear delay runs the full rows still stand, and the board is as the lock left it)
    let mut gone = false;
    let mut rows = cleared & ((1 << ROWS) - 1);
    while rows != 0 {
        gone |= blocks(&now[rows.trailing_zeros() as usize % ROWS]) != all;
        rows &= rows - 1;
    }
    let mut out = [(0i8, 0i8); 4];
    let mut n = 0;
    // (the row of `after` that row `y` came down to)
    let mut from = 0;
    for (y, row) in was.iter().enumerate().take((h as usize + 4).min(ROWS)) {
        let full = gone && cleared >> y & 1 == 1;
        let (a, b) = (blocks(row), if full { all } else { blocks(&now[from]) });
        if a & !b != 0 {
            return None;
        }
        let mut new = b & !a;
        while new != 0 {
            *out.get_mut(n)? = (new.trailing_zeros() as i8, y as i8);
            n += 1;
            new &= new - 1;
        }
        from += !full as usize;
    }
    (n == 4).then_some(out)
}

/// Whether a piece at `cells` on `board` is where its shape comes to rest dropped straight down its own columns from
/// above the stack: no block over any of its cells, and one of them on the floor or a block.
pub fn rests_from_above(board: &Board, cells: &[(i8, i8); 4]) -> bool {
    rests_in(board, height(board), cells)
}

/// `rests_from_above` with the board's height known (`h`).
fn rests_in(board: &Board, h: u8, cells: &[(i8, i8); 4]) -> bool {
    let rows = board.rows();
    if cells.iter().any(|&(x, y)| !(0..COLS as i8).contains(&x) || y < 0) {
        let h = h as i8;
        return cells.iter().all(|&(x, y)| (y + 1..h).all(|above| !board.occupied(x, above)))
            && cells.iter().any(|&(x, y)| y == 0 || board.occupied(x, y - 1));
    }
    let cols = cells.iter().fold(0u16, |m, &(x, _)| m | 1 << x);
    // (a block over a cell of its column: rows over every cell's own are looked at as a whole, the rest cell by cell)
    let top = cells.iter().map(|c| c.1 as usize).max().unwrap_or(0) + 1;
    if (top..h as usize).any(|y| blocks(&rows[y]) & cols != 0) {
        return false;
    }
    cells.iter().all(|&(x, y)| (y as usize + 1..top.min(h as usize)).all(|a| rows[a][x as usize].is_empty()))
        && cells.iter().any(|&(x, y)| y == 0 || board.occupied(x, y - 1))
}

/// A lock judged (DESIGN.md 7.14): `piece` at rest at `cells` on `board` (the board before the lock) after
/// `presses`, by the run's `rules`, with the coach's `table` (its solve of the same rules). The judge is `clean`,
/// against the fewest moves before a drop: the table's where the stack is lower than the piece's band, otherwise
/// decided on the board (`fewer_than`): whether fewer moves than the lock's reach the place. (The Arcade style's drop
/// key leaves the piece free to go on, and by what it finds down there a play may take fewer: clean too.) None when it
/// is not judged: a place a straight drop from above does not reach (a tuck), or a decision past DECIDE_MAX.
pub fn judge(
    rules: &Rules,
    table: &Solution,
    board: &Board,
    piece: Piece,
    cells: &[(i8, i8); 4],
    presses: LockPresses,
) -> Option<Judged> {
    judge_in(rules, table, board, height(board), piece, cells, presses, true)
}

/// A lock judged as the session judges it (DESIGN.md 7.14): `piece` locked on `before` (its full rows `cleared`),
/// leaving `after`, after `presses`; `judge` of the cells it took (`locked_cells`), the board's height taken once.
/// `room`: as in `fewer_than_in`.
#[allow(clippy::too_many_arguments)]
fn judge_lock(
    rules: &Rules,
    table: &Solution,
    before: &Board,
    after: &Board,
    cleared: RowMask,
    piece: Piece,
    presses: LockPresses,
    room: bool,
) -> Option<Judged> {
    let h = height(before);
    let cells = locked_cells_in(before, after, cleared, h)?;
    judge_in(rules, table, before, h, piece, &cells, presses, room)
}

/// `judge` with the board's height known (`h`): the height is a look at every row, and a lock's judging needs it
/// once. `room`: as in `fewer_than_in`.
#[allow(clippy::too_many_arguments)]
fn judge_in(
    rules: &Rules,
    table: &Solution,
    board: &Board,
    h: u8,
    piece: Piece,
    cells: &[(i8, i8); 4],
    presses: LockPresses,
    room: bool,
) -> Option<Judged> {
    let floor = cells.iter().map(|c| c.1).min()?;
    let spot = spot_of(piece, &cells.map(|(x, y)| (x, y - floor)))?;
    if !rests_in(board, h, cells) {
        return None;
    }
    let (fewest, arcade) = (table.fewest_moves(spot), rules.arcade);
    // (the stack lower than the piece's band: the table is the board's answer)
    if h as i8 <= table.low(piece) {
        return Some(Judged { spot, clean: clean(presses, fewest, arcade), lesson: true });
    }
    // (the presses settle it alone: a drop not of the style's own is a fault, and no move is as few as any)
    if !presses.drop_is_clean(arcade) || presses.moves == 0 {
        return Some(Judged { spot, clean: presses.drop_is_clean(arcade), lesson: false });
    }
    let found = fewer_than_in(rules, board, h, piece, cells, presses.moves, room)?;
    Some(Judged { spot, clean: clean(presses, found.unwrap_or(presses.moves), arcade), lesson: false })
}

/// Whether `piece` comes from its entry on `board` to rest at `cells` (where its shape comes to rest dropped straight
/// down, `rests_from_above`) with fewer than `moves` moves: the coach's moves, every place at once (DESIGN.md 7.14),
/// only as deep as `moves` less one, stopping at the first level that reaches the place; the full search's answer (as
/// the tests hold it).
/// Some(Some(n)): n moves, fewer; Some(None): none fewer; None: past DECIDE_MAX, undecided. Nothing is allocated.
pub fn fewer_than(rules: &Rules, board: &Board, piece: Piece, cells: &[(i8, i8); 4], moves: u8) -> Option<Option<u8>> {
    fewer_than_in(rules, board, height(board), piece, cells, moves, true)
}

/// A decision's places of the piece (DESIGN.md 7.14): by rotation, by row of its box (from FIELD_Y rows under the
/// floor), a bit a column of its box (from FIELD_X columns left of the wall: every place a piece may stand has its
/// box's bottom-left cell within these 16 columns and the first FIELD_ROWS rows); and by rotation, a bit a row that
/// holds any.
#[derive(Clone, Copy)]
struct Places {
    rows: [[u16; FIELD_SPAN]; 4],
    any: [u64; 4],
}

const FIELD_X: i8 = 3;
const FIELD_Y: i8 = 4;
const FIELD_ROWS: usize = ROWS + FIELD_Y as usize;
/// The rows of a field: FIELD_ROWS, then rows where nothing fits up to a power of two, so that a row is taken
/// modulo FIELD_SPAN (a kick under the floor comes round to them).
const FIELD_SPAN: usize = 64;
const _: () = assert!(FIELD_ROWS + 2 < FIELD_SPAN - 2);
/// A row of the field with nothing in it but the walls.
const WALLS: u32 = ((1u32 << FIELD_X) - 1) | (!0u32 << (FIELD_X as usize + COLS));
/// Each place of a decision is in a row of its rotation; one row in another of these is a different row.
const ROW_MASK: usize = FIELD_SPAN - 1;

impl Places {
    const NONE: Places = Places { rows: [[0; FIELD_SPAN]; 4], any: [0; 4] };

    /// Puts `bits` in row `yi` of rotation `r`.
    #[inline(always)]
    fn put(&mut self, r: usize, yi: usize, bits: u16) {
        let (r, yi) = (r & 3, yi & ROW_MASK);
        self.rows[r][yi] |= bits;
        self.any[r] |= ((bits != 0) as u64) << yi;
    }

    /// Keeps of each row only the places not in `seen`, and puts them there (a row, a step of work, counted before it
    /// is done); whether any is left, None if the work would pass DECIDE_MAX.
    fn keep_new(&mut self, seen: &mut SeenRows, work: &mut u32) -> Option<bool> {
        *work += Work::SORT * self.any.iter().map(|a| a.count_ones()).sum::<u32>();
        if *work > DECIDE_MAX {
            return None;
        }
        let mut any = false;
        for (r, (rows, seen)) in self.rows.iter_mut().zip(seen.iter_mut()).enumerate() {
            let mut left = self.any[r];
            while left != 0 {
                let yi = left.trailing_zeros() as usize & ROW_MASK;
                left &= left - 1;
                let g = rows[yi] & !seen[yi];
                seen[yi] |= g;
                rows[yi] = g;
                self.any[r] &= !(((g == 0) as u64) << yi);
                any |= g != 0;
            }
        }
        Some(any)
    }

    /// Whether the place `bit` of row `wy` at rotation `r`, or a place over it in its column, is here.
    fn over(&self, r: usize, bit: u16, wy: usize) -> bool {
        let mut rows = self.any[r & 3] & !0u64 << (wy & ROW_MASK);
        while rows != 0 {
            if self.rows[r & 3][rows.trailing_zeros() as usize & ROW_MASK] & bit != 0 {
                return true;
            }
            rows &= rows - 1;
        }
        false
    }
}

/// Moves a row's places `dx` columns right (left when negative; two at most either way); those it moves off the 16
/// columns go.
#[inline(always)]
const fn shifted(m: u16, dx: i8) -> u16 {
    (((m as u32) << (dx + 2) as u32) >> 2) as u16
}

/// The places `f` of a row, where the piece fits at `fit`, each held right: it goes while the place right of it
/// fits (a place it does not fit at too, as the piece may enter where it does not fit), to the end of that run of
/// places, or stays (adding the places to the runs carries each from its place to past its run's end).
#[inline(always)]
const fn at_right_wall(f: u16, fit: u16) -> u16 {
    let (f, fit) = (f as u32, fit as u32);
    let first = f << 1 & fit;
    let run = f | first | ((fit + first) ^ fit) & fit;
    (run & !(fit >> 1)) as u16
}

/// The same held left: the right hold of the row mirrored.
#[inline(always)]
const fn at_left_wall(f: u16, fit: u16) -> u16 {
    at_right_wall(f.reverse_bits(), fit.reverse_bits()).reverse_bits()
}

/// A decision's field (DESIGN.md 7.14): where the piece fits, every place of a row at once (`Rules::fits`: the
/// walls, the floor, the stack and the ceiling), each row worked out when first wanted; so a move of every place of
/// a row is a few operations on its bits, the kicks the engine's own table in the engine's order
/// (`a_decisions_moves_are_the_engines` holds each move to the engine's own call, place by place). (Its code is laid
/// out for the fuel a lock's judging is measured in, which charges each turn of a loop for all of the code in it, run
/// or not: a row worked out, and a row's moves, are calls of their own.)
struct Field<'a> {
    board: &'a Board,
    h: i8,
    ceiling: i8,
    /// The board's rows worked out (`row`), and which, a bit a row.
    rows: [u32; ROWS],
    rows_known: u64,
    cells: [[(i8, i8); 4]; 4],
    fit: [[u16; FIELD_SPAN]; 4],
    /// The rows of `fit` worked out, a bit a row, by rotation (from FIELD_ROWS up, rows where nothing fits).
    known: [u64; 4],
    /// By rotation and turn (right, left, half), the rotation it turns to and the engine's kicks, in its order (none
    /// for a half turn the rules refuse).
    turns: [[(usize, KickList); 3]; 4],
    /// The Arcade style's T, J and L: a turn may be refused before any kick (`refused`).
    looks: bool,
    /// By rotation, the rows (lowest, highest) of the open band: the piece's cells over the stack and under the
    /// ceiling, where it fits wherever the walls let it (`open`).
    band: [(usize, usize); 4],
    open: [u16; 4],
    /// The decision's work so far (`Work`).
    work: u32,
}

/// A decision's work (DESIGN.md 7.14), in steps of about the same cost (a hundred fuel or so, as measured): what a
/// decision does, each counted as it is done (a sort before it), so that DECIDE_MAX bounds its cost. A decision
/// stops once past it, over it by one row's moves or one straight drop at most.
struct Work;

impl Work {
    /// A row of places moved by every key (each kick it tries, one more; a row a straight drop goes through, one).
    const ROW: u32 = 3;
    /// A row worked out where the piece fits, and a row of the stack.
    const FIT: u32 = 4;
    const STACK: u32 = 3;
    /// A row of new places sorted from those seen.
    const SORT: u32 = 2;
    /// A level.
    const LEVEL: u32 = 16;
}

impl<'a> Field<'a> {
    fn new(rules: &Rules, board: &'a Board, h: u8, piece: Piece) -> Field<'a> {
        let cells = ROTATIONS[piece.index()];
        let ceiling =
            if rules.enter_above { rules.visible_rows as i8 + game_core::ABOVE_ROWS as i8 } else { ROWS as i8 };
        let mut turns = [[(0, &[][..]); 3]; 4];
        for (r, by_turn) in turns.iter_mut().enumerate() {
            let from = Rot::from_index(r as u8).unwrap_or(Rot::Spawn);
            for (t, slot) in [Turn::Cw, Turn::Ccw, Turn::Half].into_iter().zip(by_turn.iter_mut()) {
                let to = rules.turned_in_place(Active { piece, rot: from, x: 0, y: 0 }, t);
                let kicks = if t == Turn::Half && !rules.half_turns {
                    &[][..]
                } else if rules.arcade {
                    &ARCADE_KICKS[(to.y + 1) as usize][..if matches!(piece, Piece::I | Piece::O) { 1 } else { 3 }]
                } else {
                    kick_offsets(rules.kicks, piece, from, t)
                };
                debug_assert!(kicks.iter().all(|k| k.0.abs() <= 2 && k.1.abs() <= 2), "a kick `shifted` can take");
                *slot = (to.rot.index(), kicks);
            }
        }
        let mut band = [(1, 0); 4];
        let mut open = [0; 4];
        for (r, &(lo, hi, o)) in ROTATION_ROWS[piece.index()].iter().enumerate() {
            band[r] = ((h as i8 - lo + FIELD_Y).max(0) as usize, (ceiling - 1 - hi + FIELD_Y).max(0) as usize);
            open[r] = o;
        }
        Field {
            board,
            h: h as i8,
            ceiling,
            rows: [0; ROWS],
            rows_known: 0,
            cells,
            fit: [[0; FIELD_SPAN]; 4],
            known: [!0u64 << FIELD_ROWS; 4],
            turns,
            looks: rules.arcade && matches!(piece, Piece::T | Piece::J | Piece::L),
            band,
            open,
            work: 0,
        }
    }

    /// The board's row `y`, a bit a cell from FIELD_X columns left of the wall: the walls, the floor and the ceiling
    /// full.
    #[inline(always)]
    fn row(&mut self, y: i8) -> u32 {
        if y < 0 || y >= self.ceiling {
            return !0;
        }
        if y >= self.h {
            return WALLS;
        }
        if self.rows_known >> y & 1 == 1 {
            return self.rows[y as usize];
        }
        self.row_new(y)
    }

    /// `row` of a row of the stack not yet worked out.
    #[inline(never)]
    fn row_new(&mut self, y: i8) -> u32 {
        self.work += Work::STACK;
        let row = WALLS | (blocks(&self.board.rows()[y as usize]) as u32) << FIELD_X;
        self.rows[y as usize] = row;
        self.rows_known |= 1 << y;
        row
    }

    /// Where the piece fits at rotation `r` in row `yi`: a bit a column.
    #[inline(always)]
    fn fit(&mut self, r: usize, yi: usize) -> u16 {
        let (r, yi) = (r & 3, yi & ROW_MASK);
        if self.known[r] >> yi & 1 == 1 {
            return self.fit[r][yi];
        }
        self.fit_new(r, yi)
    }

    /// `fit` of a row not yet worked out (under FIELD_ROWS).
    #[inline(never)]
    fn fit_new(&mut self, r: usize, yi: usize) -> u16 {
        let (r, yi) = (r & 3, yi & ROW_MASK);
        self.work += Work::FIT;
        let (lo, hi) = self.band[r];
        let fit = if (lo..=hi).contains(&yi) {
            self.open[r]
        } else {
            let y = yi as i8 - FIELD_Y;
            let cells = self.cells[r];
            !cells.iter().fold(0, |t, &(cx, cy)| t | self.row(y + cy) >> cx as u32) as u16
        };
        self.fit[r][yi] = fit;
        self.known[r] |= 1 << yi;
        fit
    }

    /// `Rules::fits` of the piece at rotation `r`, its box at (x, y).
    #[cfg(test)]
    fn fits(&mut self, r: usize, x: i8, y: i8) -> bool {
        let (xi, yi) = (x + FIELD_X, y + FIELD_Y);
        (0..16).contains(&xi) && (0..FIELD_ROWS as i8).contains(&yi) && self.fit(r, yi as usize) >> xi & 1 == 1
    }

    /// The places `f` of row `yi` at rotation `r` moved by `m`, into `to` (a place against the wall stays where it is
    /// for a hold to it, which moves it nowhere: nothing new).
    #[cfg(test)]
    fn moved(&mut self, m: Move, r: usize, yi: usize, f: u16, to: &mut Places) {
        let fit = self.fit(r, yi);
        match m {
            Move::Left => to.put(r, yi, f >> 1 & fit),
            Move::Right => to.put(r, yi, f << 1 & fit),
            Move::LeftWall => to.put(r, yi, at_left_wall(f, fit)),
            Move::RightWall => to.put(r, yi, at_right_wall(f, fit)),
            Move::Cw | Move::Ccw | Move::Half => self.turned(m as usize, r, yi, f, to),
        }
    }

    /// The places `f` of row `yi` at rotation `r` moved by each of the four shifts (a tap or a hold, left or right):
    /// one row, the same rotation.
    #[inline(always)]
    fn shifts(&mut self, r: usize, yi: usize, f: u16, to: &mut Places) {
        let fit = self.fit(r, yi);
        to.put(r, yi, (f >> 1 | f << 1) & fit | at_left_wall(f, fit) | at_right_wall(f, fit));
    }

    /// The places `f` of row `yi` at rotation `r` turned (`t`: right, left, half): each the first kick that fits, in
    /// the engine's order.
    #[inline(never)]
    fn turned(&mut self, t: usize, r: usize, yi: usize, f: u16, to: &mut Places) {
        let (r2, kicks) = self.turns[r & 3][t % 3];
        let mut left = f;
        if let (true, Some(&(_, dy))) = (self.looks, kicks.first()) {
            left &= !self.refused(r2, yi.wrapping_add(dy as usize));
        }
        for &(dx, dy) in kicks {
            self.work += 1;
            let yj = yi.wrapping_add(dy as usize);
            let got = shifted(left, dx) & self.fit(r2, yj);
            to.put(r2, yj, got);
            left &= !shifted(got, -dx);
            if left == 0 {
                break;
            }
        }
    }

    /// The places of row `yi` where the Arcade style refuses a T, J or L turned to rotation `r` (DESIGN.md 6.3): the
    /// first of its four cells taken there, as a page is read, is in the middle column of its box.
    #[inline(never)]
    fn refused(&mut self, r: usize, yi: usize) -> u16 {
        self.work += Work::FIT;
        let (mut refused, mut free) = (0, !0u16);
        for (cx, cy) in self.cells[r & 3] {
            let y = (yi & ROW_MASK) as i8 - FIELD_Y + cy;
            // (the ceiling takes no cell)
            let row = if y >= self.h {
                WALLS
            } else if y >= self.ceiling {
                self.row_new(y)
            } else {
                self.row(y)
            };
            let taken = (row >> cx as u32) as u16;
            if cx == 1 {
                refused |= free & taken;
            }
            free &= !taken;
        }
        refused
    }

    /// The places `f` of row `yi` at rotation `r` moved by every move, into `to`: turned right, left and half, and
    /// shifted, each from rows at or over `from_row`'s for it, in that order (see `Field`: a call, and each turn a
    /// call of its own, so that a turn not made costs next to nothing).
    #[inline(never)]
    fn every_move(&mut self, r: usize, yi: usize, f: u16, to: &mut Places, from_row: &[usize; 4]) {
        self.work += Work::ROW;
        if yi >= from_row[3] {
            self.shifts(r, yi, f, to);
        }
        if yi >= from_row[0] {
            self.turned(0, r, yi, f, to);
        }
        if yi >= from_row[1] {
            self.turned(1, r, yi, f, to);
        }
        if yi >= from_row[2] {
            self.turned(2, r, yi, f, to);
        }
    }
}

/// A turn's kicks, in the engine's order.
type KickList = &'static [(i8, i8)];

/// The Arcade style's, by the rows its box goes up as it turns (-1, 0, 1): there, a column right, a column left
/// (DESIGN.md 6.3; the I and the O there alone).
const ARCADE_KICKS: [[(i8, i8); 3]; 3] =
    [[(0, -1), (1, -1), (-1, -1)], [(0, 0), (1, 0), (-1, 0)], [(0, 1), (1, 1), (-1, 1)]];

/// A decision's places reached, by rotation.
type SeenRows = [[u16; FIELD_SPAN]; 4];

/// `fewer_than` with the board's height known (`h`): a search of every place at once, level by level (`Places`).
/// `room`: the piece starts as it comes only where that has room; where it has none, it entered by a turn held in, or
/// not at all. (Without, for the runs of engine 7 and older, which keep the verdicts they had: from there all the same.)
#[allow(clippy::too_many_arguments)]
fn fewer_than_in(
    rules: &Rules,
    board: &Board,
    h: u8,
    piece: Piece,
    cells: &[(i8, i8); 4],
    moves: u8,
    room: bool,
) -> Option<Option<u8>> {
    if moves == 0 {
        return Some(None);
    }
    // (by rotation, the box's place whose straight drop rests at `cells`: from (x, y) at or over it, it falls there,
    // as nothing stands over the cells)
    let (placed, wx, wy) = mask_of(cells);
    let mut want = [None::<(u16, usize)>; 4];
    for (slot, &(s, cx, cy)) in want.iter_mut().zip(&ROTATION_MASKS[piece.index()]) {
        if s == placed {
            *slot = Some((1 << (wx - cx + FIELD_X), (wy - cy + FIELD_Y) as usize));
        }
    }
    let (x, y) = rules.entry_place(piece);
    let plain = Active { piece, rot: rules.entry_rot(piece), x, y };
    let entry = rules.entry_drop(board, plain);
    let comes = !room || rules.fits(board, &plain);
    let (er, ex, ey) = (entry.rot.index() & 3, 1u16 << (entry.x + FIELD_X), (entry.y + FIELD_Y) as usize);
    if comes && want[er].is_some_and(|(bit, wy)| bit == ex && ey >= wy) {
        return Some(Some(0));
    }
    // (the deepest level searched: fewer than `moves`)
    let last = moves as usize - 1;
    if last == 0 {
        return Some(None);
    }
    let mut field = Field::new(rules, board, h, piece);
    let hit = |p: &Places| (0..4).any(|r| want[r].is_some_and(|(bit, wy)| p.over(r, bit, wy)));
    // (by rotation: the lowest row each of a right, left and half turn and the shifts is made from, a half turn not at
    // all where the rules refuse it, and at the last level only into a rotation the place has and from a row it may
    // reach the place from, as a shift keeps the row and a kick lifts two rows at most; and the fewest moves to a
    // rotation the place has, as a turn takes it to any but the opposite, which a half turn or two take it to)
    let all_rows = [0, 0, if rules.half_turns { 0 } else { usize::MAX }, 0];
    let (mut last_rows, mut rot_moves) = ([[usize::MAX; 4]; 4], [2usize; 4]);
    for r in 0..4 {
        let [cw, ccw, half] = field.turns[r].map(|t| t.0 & 3);
        let to = [cw, ccw, half, r];
        for (m, &q) in to.iter().enumerate() {
            if let Some((_, wy)) = want[q] {
                last_rows[r][m] = wy.saturating_sub(if m < 3 { 2 } else { 0 }).max(all_rows[m]);
            }
        }
        rot_moves[r] = if want[r].is_some() {
            0
        } else if want[to[0]].is_some() || want[to[1]].is_some() {
            1
        } else {
            2 - (rules.half_turns && want[to[2]].is_some()) as usize
        };
    }
    // (and from a row to the place's lowest: a state lower than two rows a move left cannot reach it)
    let lowest = want.iter().flatten().map(|&(_, wy)| wy).min().unwrap_or(0);
    let mut seen: SeenRows = [[0; FIELD_SPAN]; 4];
    // (this level's places and the next's, in turn)
    let mut levels = [Places::NONE; 2];
    if comes {
        levels[0].put(er, ey, ex);
        seen[er][ey & ROW_MASK] = ex;
    }
    for d in 0..last {
        let to_last = d + 1 == last;
        field.work += Work::LEVEL;
        let (now, next) = (d & 1, 1 - (d & 1));
        levels[next] = Places::NONE;
        let [a, b] = &mut levels;
        let (front, gen) = if now == 0 { (&*a, b) } else { (&*b, a) };
        // (with `left` moves to go, a state whose rotation needs more, or lower than the place's lowest row by more
        // than two rows a move, cannot reach it)
        let left = last - d;
        let floor = lowest.saturating_sub(2 * left);
        for r in 0..4 {
            if rot_moves[r] > left {
                continue;
            }
            let from_row = if to_last { last_rows[r] } else { all_rows };
            let mut rows = front.any[r] & !0u64 << floor;
            while rows != 0 {
                let yi = rows.trailing_zeros() as usize & ROW_MASK;
                rows &= rows - 1;
                if field.work > DECIDE_MAX {
                    return None;
                }
                field.every_move(r, yi, front.rows[r][yi], gen, &from_row);
            }
        }
        // (a turn held while the piece enters, with initial rotation: turned where it enters, no kicks, then the
        // entry drop)
        if d == 0 && rules.initial_rotation {
            for t in [Turn::Cw, Turn::Ccw, Turn::Half] {
                let a = rules.turned_in_place(plain, t);
                if rules.fits(board, &a) && (t != Turn::Half || rules.half_turns) {
                    let b = rules.entry_drop(board, a);
                    gen.put(b.rot.index(), (b.y + FIELD_Y) as usize, 1 << (b.x + FIELD_X));
                }
            }
        }
        if hit(gen) {
            return Some(Some(d as u8 + 1));
        }
        if to_last || !gen.keep_new(&mut seen, &mut field.work)? {
            break;
        }
    }
    Some(None)
}

/// What a run's play taught the coach (DESIGN.md 7.14), place by place, in a fixed size (nothing is allocated as the
/// run goes): each place's faults, and its clean pieces since its last fault (since the run began, with none), up to
/// STREAK_OUT. `Book::learn` leaves a place as `Book::record` of the run's judgments of it, one by one, would.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lessons {
    faults: [u16; SPOTS],
    cleans: [u8; SPOTS],
}

impl Default for Lessons {
    fn default() -> Lessons {
        Lessons { faults: [0; SPOTS], cleans: [0; SPOTS] }
    }
}

impl Lessons {
    /// Place `i` judged, clean or a fault.
    pub fn note(&mut self, i: u8, clean: bool) {
        let i = i as usize;
        if i >= SPOTS {
            return;
        }
        if clean {
            self.cleans[i] = (self.cleans[i] + 1).min(STREAK_OUT);
        } else {
            self.faults[i] = self.faults[i].saturating_add(1);
            self.cleans[i] = 0;
        }
    }

    pub fn is_empty(&self) -> bool {
        self.faults.iter().all(|&f| f == 0) && self.cleans.iter().all(|&c| c == 0)
    }

    /// Place `i`: its faults, and its clean pieces since the last (up to STREAK_OUT).
    pub fn of(&self, i: u8) -> (u16, u8) {
        let i = i as usize;
        (self.faults.get(i).copied().unwrap_or(0), self.cleans.get(i).copied().unwrap_or(0))
    }
}

/// A run's finesse (DESIGN.md 7.14): the pieces judged, and of those the pieces at fault.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Finesse {
    pub judged: u32,
    pub faults: u32,
}

impl Finesse {
    /// Pieces judged clean of pieces judged, in percent rounded down (100 only with no fault); None before the
    /// first judged piece.
    pub fn clean_percent(&self) -> Option<u32> {
        let clean = self.judged.saturating_sub(self.faults) as u64;
        (self.judged > 0).then(|| (clean * 100 / self.judged as u64) as u32)
    }
}

/// How long a piece that enters over `board` takes, at `gravity`, to come down to the stack: the rows from two under
/// the field's top to the stack's highest cell, a row at a time. No time at all under Instant gravity.
pub(crate) fn room(rules: &Rules, gravity: Gravity, board: &Board) -> Micros {
    let rows = (rules.visible_rows - ENTRY_ROWS).saturating_sub(height(board));
    match gravity {
        Gravity::None => Micros::MAX,
        Gravity::Every(g) => g.saturating_mul(rows as Micros),
        Gravity::Instant => 0,
    }
}

/// The frames of room a piece needs to be judged (`Judge::in_time`), and how many times ARR's frames more a hold to the
/// wall needs: with less, places were found that no play reaches with the judge's fewest moves (measured: DESIGN.md
/// 7.14).
const ROOM: u64 = 3;
const REPEATS: u64 = 3;
/// The rows under the field's top that are no room: a piece turned upright has its lowest cells there as it enters.
const ENTRY_ROWS: u8 = 2;

/// Finesse in every mode as a session keeps it (DESIGN.md 7.14): the solved table of the run's rules, the keys of
/// the piece in play and the board it entered on.
#[derive(Clone)]
pub(crate) struct Judge {
    table: Solution,
    /// The piece in play's presses (`KeyCount`, the coach's own count).
    pub(crate) count: KeyCount,
    /// The board the piece in play entered on.
    board: Board,
    /// The piece in play may be judged: it entered with the time its fewest moves can take (`in_time`), and no rubble
    /// has moved it.
    live: bool,
    /// When it entered, by the game's clock.
    entered_at: Micros,
    /// What the places judged by the table taught, not yet in the coach's book (7.14): the app puts it there as
    /// the run ends or is suspended (`SaveFile::learn`).
    pub(crate) learned: Lessons,
    /// The room a piece needs to be judged (`in_time`), from engine 9 on, and with it `fewer_than_in`'s `room`. None in
    /// the runs of older engines, which keep the verdicts they had.
    needs: Option<Micros>,
}

/// What a suspended run keeps of a `Judge`: the piece in play's part.
pub(crate) struct InPlay {
    count: KeyCount,
    live: bool,
    entered_at: Micros,
}

impl Judge {
    /// The judge of a run of `engine` under `rules`, for a player's `keys`: a direction held to the wall, one move, has
    /// the piece there after DCD and a repeat a column.
    pub(crate) fn new(rules: &Rules, keys: &HandlingConfig, engine: u16) -> Judge {
        let frames = ROOM + frames_of(keys.dcd) + REPEATS * frames_of(keys.arr);
        Judge {
            table: solve(rules),
            count: KeyCount::default(),
            board: Board::new(),
            live: false,
            entered_at: 0,
            learned: Lessons::default(),
            needs: turns_arcade(engine).then(|| frame_time(frames)),
        }
    }

    /// Whether a piece that enters on `board` under `gravity` has the time its fewest moves can take, whatever they
    /// are: the search has no clock, so where the stack is too near for the speed it finds moves nobody can make
    /// before the piece has come down beside its place. Instant gravity leaves none (the one speed older engines do not
    /// judge).
    fn in_time(&self, rules: &Rules, gravity: Gravity, board: &Board) -> bool {
        self.needs.map_or(gravity != Gravity::Instant, |n| room(rules, gravity, board) >= n)
    }

    /// A piece entered at `t` on `board`, under `gravity`. (Its count is the session's to keep, `KeyCount`.)
    pub(crate) fn entered(&mut self, rules: &Rules, gravity: Gravity, board: &Board, t: Micros) {
        self.board.clone_from(board);
        self.live = self.in_time(rules, gravity, board);
        self.entered_at = t;
    }

    /// The piece in play went into hold: it is not judged (its count ends there, so its presses do not carry to the
    /// piece that comes out; the hold key is no key of a piece's, `KeyCount::pressed`).
    pub(crate) fn kept(&mut self) {
        self.live = false;
    }

    /// Rows came in, or the board was restarted, at `t` while `active` was in play on `board`: a piece that entered
    /// at that very moment and stands where a piece entering on this board would is entered again over them (the
    /// game's own rule, `Game::add_garbage`); any other was moved by them, and is not judged.
    pub(crate) fn board_changed(
        &mut self,
        rules: &Rules,
        gravity: Gravity,
        board: &Board,
        active: Option<Active>,
        t: Micros,
    ) {
        if !self.live {
            return;
        }
        let again = active.is_some_and(|a| {
            let (x, y) = rules.entry_place(a.piece);
            t == self.entered_at && rules.entry_drop(board, Active { x, y, ..a }) == a
        });
        if again {
            self.entered(rules, gravity, board, t);
        } else {
            self.live = false;
        }
    }

    /// The piece in play locked (`r`) after `presses` (its count, closed), and the board is now `after`: judged by
    /// the coach's judge (`clean`), Some(whether at fault), or not, None.
    pub(crate) fn locked(
        &mut self,
        rules: &Rules,
        after: &Board,
        r: &LockReport,
        presses: LockPresses,
    ) -> Option<bool> {
        if !core::mem::take(&mut self.live) || r.spin != Spin::None {
            return None;
        }
        let v = judge_lock(rules, &self.table, &self.board, after, r.cleared, r.piece, presses, self.needs.is_some())?;
        if v.lesson {
            self.learned.note(v.spot, v.clean);
        }
        Some(!v.clean)
    }

    /// For a suspended run (7.11, 7.14): the count of the piece in play and whether it may be judged. Its board is
    /// the game's, which only rubble changes while it is in play.
    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        self.count.encode(out);
        out.push(self.live as u8);
        put_varint(out, self.entered_at);
    }

    pub(crate) fn decode(r: &mut Reader<'_>) -> Option<InPlay> {
        Some(InPlay { count: KeyCount::decode(r)?, live: r.flag()?, entered_at: r.varint()? })
    }

    /// The run resumed on `board` with `p` in play.
    pub(crate) fn resumed(&mut self, p: InPlay, board: &Board) {
        (self.count, self.live, self.entered_at) = (p.count, p.live, p.entered_at);
        self.board.clone_from(board);
    }

    /// Practice's undo went back to the moment the piece in play entered, or to no piece in play (`active`): a fresh
    /// count.
    pub(crate) fn undone(&mut self, rules: &Rules, gravity: Gravity, board: &Board, active: bool, t: Micros) {
        self.count = KeyCount::default();
        self.entered(rules, gravity, board, t);
        self.live &= active;
    }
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

    /// What play taught (7.14): each place as recording the run's judgments of it one by one would leave it.
    pub fn learn(&mut self, l: &Lessons) {
        if l.is_empty() {
            return;
        }
        self.grow();
        for i in 0..SPOTS {
            let (faults, cleans) = (l.faults[i], l.cleans[i]);
            if faults > 0 {
                self.misses[i] = self.misses[i].saturating_add(faults);
                self.streak[i] = cleans.min(STREAK_OUT);
            } else if cleans > 0 {
                self.streak[i] = (self.streak[i] + cleans).min(STREAK_OUT);
            }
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

/// The coach's books in the save: the Standard style's, one with half turns off and one with them on (the fewest keys
/// of a flipped T, J or L differ between them: one key or two), and the Arcade style's, whose turns are its own.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct CoachBooks {
    standard: [Book; 2],
    arcade: [Book; 1],
}

/// The layout of the save's coach sections.
const BOOKS_FORMAT: u8 = 1;

impl CoachBooks {
    /// The book of a run by `rules`.
    pub fn book(&self, rules: &Rules) -> &Book {
        if rules.arcade {
            &self.arcade[0]
        } else {
            &self.standard[rules.half_turns as usize]
        }
    }

    pub fn book_mut(&mut self, rules: &Rules) -> &mut Book {
        if rules.arcade {
            &mut self.arcade[0]
        } else {
            &mut self.standard[rules.half_turns as usize]
        }
    }

    /// The books of one section of the save (DESIGN.md 7.11): the Standard style's, or the Arcade style's.
    fn section(&self, arcade: bool) -> &[Book] {
        if arcade {
            &self.arcade
        } else {
            &self.standard
        }
    }

    pub fn is_empty(&self, arcade: bool) -> bool {
        self.section(arcade).iter().all(|b| b.next == 0 && b.misses.is_empty())
    }

    pub fn encode(&self, arcade: bool, out: &mut Vec<u8>) {
        let books = self.section(arcade);
        out.push(BOOKS_FORMAT);
        out.push(books.len() as u8);
        for b in books {
            b.encode(out);
        }
    }

    /// Reads a section's books. None, and nothing read, when the bytes are not a layout this version knows.
    pub fn decode(&mut self, arcade: bool, bytes: &[u8]) -> Option<()> {
        let mut r = Reader::new(bytes);
        if r.u8()? != BOOKS_FORMAT {
            return None;
        }
        let n = r.u8()? as usize;
        let books = (0..n).map(|_| Book::decode(&mut r)).collect::<Option<Vec<Book>>>()?;
        let slots = if arcade { &mut self.arcade[..] } else { &mut self.standard[..] };
        for (slot, b) in slots.iter_mut().zip(books) {
            *slot = b;
        }
        Some(())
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

// ---- The judge

/// A lock's presses, as the finesse judge counts them (DESIGN.md 7.13): each press once, however long it is held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LockPresses {
    /// Presses of left, right and the turns (a direction held to the wall is one).
    pub moves: u8,
    /// Presses of the hard drop key (in the Arcade style, the drop key, which does not lock).
    pub hard: u8,
    /// Presses of soft drop.
    pub soft: u8,
}

impl LockPresses {
    /// Every press.
    pub const fn total(self) -> u8 {
        self.moves.saturating_add(self.hard).saturating_add(self.soft)
    }

    /// The drop is one of the style's own. Standard: the hard drop and soft drop together at most once (the hard
    /// drop; soft drop and the lock delay's wait; or neither, when gravity and the lock delay do it). Arcade: the
    /// drop key at most once and soft drop at most once (soft drop held alone; the drop key then soft drop; the
    /// drop key and the lock delay's wait).
    pub const fn drop_is_clean(self, arcade: bool) -> bool {
        if arcade {
            self.hard <= 1 && self.soft <= 1
        } else {
            self.hard as u16 + self.soft as u16 <= 1
        }
    }
}

/// Whether a lock's presses are clean finesse, for a piece resting on a place whose fewest moves are `fewest`: no more
/// moves, and a drop of the style's own (`LockPresses::drop_is_clean`). Fewer moves are clean too (a kick on the floor
/// or while falling, a wait for the lock delay or gravity, a hold let go between repeats). Pure: the coach judges each
/// drill with it, and finesse in every mode each lock.
pub const fn clean(presses: LockPresses, fewest: u8, arcade: bool) -> bool {
    presses.moves <= fewest && presses.drop_is_clean(arcade)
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
    /// A drill judged by `clean`, kept as its keys and a fewest (four bytes in a suspended run): `keys` every press;
    /// `fewest` the fewest keys the place takes with the drop the player used (its fewest moves and those drop keys),
    /// when that drop is the style's own; otherwise the player's moves (or the place's fewest, when fewer) and a drop
    /// of one key, which the presses always pass. So `correct` is `clean` on the right place.
    pub fn judged(spot: u8, right_spot: bool, presses: LockPresses, fewest_moves: u8, arcade: bool) -> Drill {
        let fewest = if presses.drop_is_clean(arcade) {
            fewest_moves.saturating_add(presses.hard).saturating_add(presses.soft)
        } else {
            presses.moves.min(fewest_moves).saturating_add(1)
        };
        let d = Drill { spot, keys: presses.total(), fewest, right_spot };
        debug_assert!(d.correct() == (right_spot && clean(presses, fewest_moves, arcade)));
        d
    }

    /// The right place, judged clean (`Drill::judged`): no more keys than the fewest.
    pub const fn correct(&self) -> bool {
        self.right_spot && self.keys <= self.fewest
    }
}

/// The presses of the piece in play, by kind: the one count the coach's drills and finesse in every mode keep
/// (DESIGN.md 7.13, 7.14), as handling counts presses (a key once however long it is held, two keys at one moment
/// two), and a key held from before the last lock into this piece's entry once more when it acts on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub(crate) struct KeyCount {
    /// The piece's presses so far (a press in the countdown or an entry delay is the piece's to come).
    pub(crate) presses: LockPresses,
    /// The keys held at the last lock and held since (bits by `Action::index`), until the next piece enters.
    pub(crate) held_at_lock: u16,
    /// Of those, the directions and soft drop still held as the piece in play entered, and not yet counted for it:
    /// each counts once when it acts on the piece (`acted`).
    pub(crate) carried: u16,
}

/// The actions held, as bits by `Action::index`.
pub(crate) fn keys_held(held: HeldSet) -> u16 {
    Action::ALL.into_iter().filter(|&a| held.contains(a)).fold(0u16, |b, a| b | 1 << a.index())
}

impl KeyCount {
    /// A press handling counted. The hard drop key and soft drop are the drop's; left, right and the turns are
    /// moves. Hold is no key of a piece's where the rules have it (`hold`: a kept piece's count ends, `close`); with
    /// hold off (the coach) it does nothing, a key wasted, and counts as a move.
    pub(crate) fn pressed(&mut self, a: Action, hold: bool) {
        let p = &mut self.presses;
        match a {
            Action::HardDrop => p.hard = p.hard.saturating_add(1),
            Action::SoftDrop => p.soft = p.soft.saturating_add(1),
            Action::Hold if hold => {}
            _ => p.moves = p.moves.saturating_add(1),
        }
    }

    /// A key held from before the last lock into this piece's entry, and held since, acted on the piece (a direction
    /// moved it; soft drop dropped it, or in the Arcade style locked it): it counts for this piece too, once.
    pub(crate) fn acted(&mut self, a: Action) {
        let bit = 1 << a.index();
        if self.carried & bit != 0 {
            self.carried &= !bit;
            let p = &mut self.presses;
            match a {
                Action::SoftDrop => p.soft = p.soft.saturating_add(1),
                _ => p.moves = p.moves.saturating_add(1),
            }
        }
    }

    /// `a` let go: no longer held from before the last lock.
    pub(crate) fn released(&mut self, a: Action) {
        self.held_at_lock &= !(1 << a.index());
        self.carried &= !(1 << a.index());
    }

    /// A piece entered, turned as it entered by `initial_turn` (initial rotation) or not: a turn held since the last
    /// lock that turned it counts for it once more, as the turn it replaces (in the `arcade` style the 180 key turns
    /// left too); a direction or soft drop held since counts once it acts on it (`acted`).
    pub(crate) fn entered(&mut self, initial_turn: Option<Turn>, arcade: bool) {
        let turned: &[Action] = match initial_turn {
            Some(Turn::Cw) => &[Action::RotateCw],
            Some(Turn::Ccw) if arcade => &[Action::RotateCcw, Action::Rotate180],
            Some(Turn::Ccw) => &[Action::RotateCcw],
            Some(Turn::Half) => &[Action::Rotate180],
            None => &[],
        };
        if turned.iter().any(|a| self.held_at_lock & 1 << a.index() != 0) {
            self.presses.moves = self.presses.moves.saturating_add(1);
        }
        let carries = [Action::Left, Action::Right, Action::SoftDrop].iter().fold(0u16, |b, a| b | 1 << a.index());
        self.carried = self.held_at_lock & carries;
        self.held_at_lock = 0;
    }

    /// The piece locked (or, where the rules have hold, went into hold) with the keys `held` (bits by
    /// `Action::index`, `keys_held`): its presses. The next piece's count starts here.
    pub(crate) fn close(&mut self, held: u16) -> LockPresses {
        let p = self.presses;
        *self = KeyCount { presses: LockPresses::default(), held_at_lock: held, carried: 0 };
        p
    }

    /// Its layout in a suspended run: the presses by kind (three bytes), then the keys held at the last lock and
    /// those carried (varints).
    fn encode(&self, out: &mut Vec<u8>) {
        let p = self.presses;
        out.extend_from_slice(&[p.moves, p.hard, p.soft]);
        put_varint(out, self.held_at_lock as u64);
        put_varint(out, self.carried as u64);
    }

    fn decode(r: &mut Reader<'_>) -> Option<KeyCount> {
        let b = r.take(3)?;
        let presses = LockPresses { moves: b[0], hard: b[1], soft: b[2] };
        Some(KeyCount { presses, held_at_lock: r.varint16()?, carried: r.varint16()? })
    }
}

/// A run of the coach: its program, the drills done, and the presses of the drill in play so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoachRun {
    pub program: Program,
    pub done: Vec<Drill>,
    /// The drill in play's presses, by kind (`KeyCount`, the count finesse in every mode keeps too).
    pub(crate) count: KeyCount,
}

/// The first byte of a coach run's layout: its program's kind, with this bit on since the presses are kept by kind
/// (a run suspended before keeps the run's presses at the last lock instead, and comes back with the drill in
/// play's presses before the suspend forgotten, but for a held turn's).
const BY_KIND: u8 = 0x80;

impl CoachRun {
    pub fn new(program: Program) -> CoachRun {
        CoachRun { program, done: Vec::new(), count: KeyCount::default() }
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
                out.push(BY_KIND);
                put_varint(out, from as u64);
            }
            ProgramKind::Weak => out.push(BY_KIND | 1),
            ProgramKind::Review => out.push(BY_KIND | 2),
        }
        put_varint(out, self.program.drills.len() as u64);
        out.extend_from_slice(&self.program.drills);
        put_varint(out, self.done.len() as u64);
        for d in &self.done {
            out.extend_from_slice(&[d.spot, d.keys, d.fewest, d.right_spot as u8]);
        }
        self.count.encode(out);
    }

    pub(crate) fn decode(r: &mut Reader<'_>) -> Option<CoachRun> {
        let first = r.u8()?;
        let by_kind = first & BY_KIND != 0;
        let kind = match first & !BY_KIND {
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
        let count = if by_kind {
            KeyCount::decode(r)?
        } else {
            // (the run's presses at the last lock, then a held turn's credit: the credit is the drill's one move)
            let _mark = r.varint32()?;
            let presses = LockPresses { moves: r.u8()?, ..LockPresses::default() };
            KeyCount { presses, held_at_lock: r.varint16()?, carried: 0 }
        };
        Some(CoachRun { program: Program { kind, drills }, done, count })
    }
}

#[cfg(test)]
mod reach;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modes::{Curve, ModeId};
    use crate::score::SECTIONS;
    use crate::session::{Session, Start};
    use crate::settings::{SettingId, Settings};
    use alloc::collections::{BTreeMap, BTreeSet};
    use alloc::format;
    use game_core::{Kicks, ENGINE_VERSION, MS, SECOND};

    fn rules(half_turns: bool) -> Rules {
        Rules { half_turns, ..Rules::default() }
    }

    /// The Arcade style's rules, as a game settles them, on a field of `visible_rows`, with initial rotation or not.
    fn arcade(visible_rows: u8, initial_rotation: bool) -> Rules {
        Rules { arcade: true, visible_rows, initial_rotation, ..Rules::default() }.settled()
    }

    /// The four of them the table and the decision depend on.
    fn every_arcade() -> Vec<Rules> {
        [22, 24].into_iter().flat_map(|v| [false, true].map(|turned| arcade(v, turned))).collect()
    }

    /// The piece at `a` dropped straight down `board` to rest.
    fn fall(rules: &Rules, board: &Board, mut a: Active) -> Active {
        while rules.fits(board, &a.moved(0, -1)) {
            a = a.moved(0, -1);
        }
        a
    }

    /// The fewest moves that bring `piece` from its entry on `board` to each place it rests at once it drops straight
    /// down, by the plainest search there is: every move of every state, a level a move, each the engine's own (from the
    /// piece as it comes, where that has room, and as a turn held in turns it).
    fn full_search(rules: &Rules, board: &Board, piece: Piece) -> BTreeMap<[(i8, i8); 4], usize> {
        let (x, y) = rules.entry_place(piece);
        let plain = Active { piece, rot: rules.entry_rot(piece), x, y };
        let (mut out, mut seen) = (BTreeMap::new(), BTreeSet::new());
        let mut level = Vec::from_iter(rules.fits(board, &plain).then(|| rules.entry_drop(board, plain)));
        for depth in 0.. {
            level.retain(|&a| seen.insert((a.rot.index(), a.x, a.y)));
            if level.is_empty() && depth > 0 {
                break;
            }
            let mut next = Vec::new();
            for &a in &level {
                let mut cells = fall(rules, board, a).cells();
                cells.sort_unstable();
                out.entry(cells).or_insert(depth);
                next.extend(Move::ALL.iter().filter_map(|m| m.apply(rules, board, a)));
            }
            for turn in [Turn::Cw, Turn::Ccw, Turn::Half] {
                let a = rules.turned_in_place(plain, turn);
                let may = depth == 0 && rules.initial_rotation && (turn != Turn::Half || rules.half_turns);
                if may && rules.fits(board, &a) {
                    next.push(rules.entry_drop(board, a));
                }
            }
            level = next;
        }
        out
    }

    #[test]
    fn every_piece_has_its_places_and_each_is_found_again_by_its_cells() {
        let counts: Vec<usize> = Piece::ALL.iter().map(|&p| count_of(p)).collect();
        assert_eq!(counts, [17, 9, 34, 17, 17, 34, 34]);
        assert_eq!(counts.iter().sum::<usize>(), SPOTS);
        assert_eq!(Piece::ALL.map(first_of), [0, 17, 26, 60, 77, 94, 128], "the places go I, O, T, S, Z, J, L");
        for (k, p) in Piece::ALL.into_iter().enumerate() {
            assert_eq!(first_of(p), counts[..k].iter().sum::<usize>(), "{p:?}");
            let (s, n) = shapes(p);
            let (masks, m) = SHAPE_MASKS[p.index()];
            assert_eq!(m, n, "{p:?}");
            for ((cells, w), (mask, mw)) in s[..n].iter().zip(&masks[..m]) {
                assert_eq!((mask_of(cells).0, *mw as i8), (*mask, *w), "{p:?}");
            }
            for rot in [Rot::Spawn, Rot::Right, Rot::Half, Rot::Left] {
                let c = p.cells(rot);
                let mut read = c;
                read.sort_unstable_by_key(|&(x, y)| (-y, x));
                assert_eq!(ROTATIONS[p.index()][rot.index()], read, "{p:?} {rot:?}");
                assert_eq!(ROTATION_MASKS[p.index()][rot.index()], mask_of(&c), "{p:?} {rot:?}");
            }
        }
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
        let mut every = every_arcade();
        for half in [true, false] {
            for kicks in [Kicks::Standard, Kicks::None] {
                every.extend([false, true].map(|initial_rotation| Rules { kicks, initial_rotation, ..rules(half) }));
            }
        }
        let board = Board::new();
        for r in every {
            let s = solve(&r);
            for i in 0..SPOTS as u8 {
                let path = s.path(i);
                let (piece, cells) = spot(i).unwrap();
                // Every place has its keys, at most 4 before the drop (3 with half turns), and they put the piece
                // there.
                assert!(path.len() <= if r.half_turns { 3 } else { 4 }, "{i}: {:?}", path.moves());
                let (x, y) = r.entry_place(piece);
                let mut a = r.entry_drop(&board, Active { piece, rot: r.entry_rot(piece), x, y });
                for m in path.moves() {
                    a = m.apply(&r, &board, a).unwrap();
                }
                assert_eq!(spot_of(piece, &fall(&r, &board, a).cells()), Some(i), "{i}: {:?}", path.moves());
                assert_eq!(spot_of(piece, &cells), Some(i));
                assert!(r.initial_rotation || !s.keys(i, &r).held_turn, "initial rotation off: no turn held");
                assert!(r.half_turns || !path.moves().contains(&Move::Half));
            }
        }
    }

    #[test]
    fn the_fewest_keys_of_a_few_places() {
        let r = rules(true);
        let s = solve(&r);
        let moves = |i: usize| s.path(i as u8).moves().to_vec();
        // The I flat at the far left: left held to the wall, then the drop.
        assert_eq!(moves(0), [Move::LeftWall]);
        assert_eq!(s.fewest_moves(0), 1);
        assert_eq!(s.keys(0, &r).steps(), [Step::Move(Move::LeftWall), Step::Drop]);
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
        // A tie goes to the turn first: the T pointing right one column right of where it turns to, "rotate
        // right, right" (not "right, rotate right").
        let t_right = first_of(Piece::T) + 8;
        assert_eq!(moves(t_right + 4), [Move::Cw]);
        assert_eq!(moves(t_right + 5), [Move::Cw, Move::Right]);
        // A wall can make a shift come first: the I standing one column from the left wall is "left held, rotate
        // left" (turned first, held left, it would stand against the wall).
        assert_eq!(moves(8), [Move::LeftWall, Move::Ccw]);
        assert_eq!(moves(7), [Move::Cw, Move::LeftWall]);
        // The Arcade style: the drop key, then soft drop. Its T enters flat side up, so that is the T with no turn, and
        // the T flat side down has two.
        let r = arcade(22, true);
        let s = solve(&r);
        assert_eq!(s.keys(0, &r).steps(), [Step::Move(Move::LeftWall), Step::Drop, Step::Lock]);
        assert_eq!(s.keys(t_half as u8, &r).steps(), [Step::Drop, Step::Lock]);
        assert_eq!(s.path((first_of(Piece::T) + 3) as u8).moves(), [Move::Cw, Move::Cw]);
        assert!(s.keys((first_of(Piece::T) + 3) as u8, &r).held_turn);
    }

    #[test]
    fn a_turn_held_while_the_piece_enters_is_the_turn_it_replaces() {
        // On an empty field a turn held into the entry puts every piece where the turn after it would, so the first
        // turn of every place may be held.
        for r in [Rules { initial_rotation: true, ..rules(true) }, arcade(22, true)] {
            let s = solve(&r);
            for i in 0..SPOTS as u8 {
                let p = s.path(i);
                assert_eq!(p.held_turn(), p.moves().first().is_some_and(|m| m.is_turn()), "{i}");
                assert_eq!(s.keys(i, &r).held_turn, p.held_turn());
            }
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
        let presses = LockPresses { moves: 3, hard: 0, soft: 1 };
        run.count = KeyCount { presses, held_at_lock: 0b10000, carried: 0b100 };
        run.encode(&mut out);
        assert_eq!(CoachRun::decode(&mut Reader::new(&out)), Some(run.clone()));
        // A run suspended before the presses were kept by kind: the run's presses at the last lock (77), a held
        // turn's credit (1). It comes back with the credit as a move, and the rest of the drill in play forgotten.
        let mut old = vec![0, 0, 6, 0, 1, 2, 3, 4, 5, 6];
        for d in &run.done {
            old.extend_from_slice(&[d.spot, d.keys, d.fewest, d.right_spot as u8]);
        }
        old.extend_from_slice(&[77, 1, 0b10000]);
        let back = CoachRun::decode(&mut Reader::new(&old)).unwrap();
        assert_eq!(
            (back.done, back.count.presses, back.count.held_at_lock),
            (run.done, LockPresses { moves: 1, ..LockPresses::default() }, 0b10000)
        );
    }

    #[test]
    fn a_drill_is_judged_by_its_moves_and_its_drop_apart() {
        let p = |moves, hard, soft| LockPresses { moves, hard, soft };
        // Standard: the hard drop, or soft drop and the lock delay, or neither; never both, nor either twice.
        assert!(clean(p(2, 1, 0), 2, false) && clean(p(2, 0, 1), 2, false) && clean(p(1, 0, 0), 2, false));
        assert!(!clean(p(2, 1, 1), 2, false) && !clean(p(2, 0, 2), 2, false) && !clean(p(3, 1, 0), 2, false));
        // Arcade: the drop key then soft drop, soft drop alone, the drop key alone; neither twice.
        assert!(clean(p(2, 1, 1), 2, true) && clean(p(2, 0, 1), 2, true) && clean(p(2, 1, 0), 2, true));
        assert!(!clean(p(2, 0, 2), 2, true) && !clean(p(2, 2, 0), 2, true) && !clean(p(3, 1, 1), 2, true));
        // A drill's keys and fewest say what the judge says, for every count.
        for (moves, hard, soft, fewest, arcade, right) in every(0..7, 0..4, 0..4, 0..6, [false, true], [false, true]) {
            let d = Drill::judged(0, right, p(moves, hard, soft), fewest, arcade);
            assert_eq!(d.correct(), right && clean(p(moves, hard, soft), fewest, arcade));
            assert_eq!(d.keys, moves + hard + soft);
        }
    }

    /// Every combination of six ranges.
    fn every(
        a: core::ops::Range<u8>,
        b: core::ops::Range<u8>,
        c: core::ops::Range<u8>,
        d: core::ops::Range<u8>,
        e: [bool; 2],
        f: [bool; 2],
    ) -> Vec<(u8, u8, u8, u8, bool, bool)> {
        let mut out = Vec::new();
        for i in a {
            for j in b.clone() {
                for k in c.clone() {
                    for l in d.clone() {
                        for m in e {
                            for n in f {
                                out.push((i, j, k, l, m, n));
                            }
                        }
                    }
                }
            }
        }
        out
    }

    // ---- Finesse in every mode (DESIGN.md 7.14)

    /// `cells` (a shape, anywhere) lifted over `board`'s stack and dropped straight down its columns to rest.
    fn dropped(board: &Board, cells: &[(i8, i8); 4]) -> [(i8, i8); 4] {
        let floor = cells.iter().map(|c| c.1).min().unwrap_or(0);
        let mut k = board.height() as i8;
        while k > 0 && cells.iter().all(|&(x, y)| !board.occupied(x, y - floor + k - 1)) {
            k -= 1;
        }
        cells.map(|(x, y)| (x, y - floor + k))
    }

    /// A board of random columns up to `top` rows, with holes in them.
    fn random_board(rng: &mut Rng, top: u8) -> Board {
        let mut b = Board::new();
        for x in 0..COLS as u8 {
            for y in 0..rng.below(top as u32 + 1) as u8 {
                if rng.below(6) != 0 {
                    b.set(x, y, game_core::Cell::of(Piece::I));
                }
            }
        }
        b
    }

    /// Play's lessons put in a book leave it as recording each judgment one by one would, from any book.
    #[test]
    fn lessons_learned_are_the_judgments_recorded_one_by_one() {
        let mut rng = Rng::new(3, 1);
        for _ in 0..200 {
            let mut one = Book::default();
            for _ in 0..rng.below(40) {
                one.record(rng.below(12) as u8, rng.below(3) != 0);
            }
            let mut all = one.clone();
            let mut l = Lessons::default();
            for _ in 0..rng.below(60) {
                let (i, clean) = (rng.below(12) as u8, rng.below(3) != 0);
                one.record(i, clean);
                l.note(i, clean);
            }
            all.learn(&l);
            assert_eq!(all, one);
        }
        let mut empty = Book::default();
        empty.learn(&Lessons::default());
        assert!(empty.misses.is_empty(), "nothing learned keeps nothing on the heap");
    }

    /// The short cut and the decision (DESIGN.md 7.14). Wherever a board's stack is no higher than a piece's band,
    /// the solved table's fewest moves to each place are the board's own, as a full search of the one piece on that
    /// board finds them. And every lock's verdict, by the table or decided on the board, is the one the full search's
    /// fewest give, for each way of dropping and each count of moves up to 8. Over random boards, under every set of
    /// rules the table depends on. Past the band the fewest differ now and then, which is why the board decides there.
    #[test]
    fn every_verdict_is_the_full_searchs() {
        let mut every: Vec<_> = every_arcade().into_iter().map(|r| (r, 12)).collect();
        for half in [false, true] {
            for kicks in [Kicks::Standard, Kicks::None] {
                for initial_rotation in [false, true] {
                    for (enter_above, visible_rows) in [(true, 22), (true, 24), (true, 20), (false, 22)] {
                        every.push((Rules { kicks, initial_rotation, enter_above, visible_rows, ..rules(half) }, 6));
                    }
                }
            }
        }
        let mut rng = Rng::new(7, 3);
        let (mut taken, mut past, mut differs, mut blocked) = (0u32, 0u32, 0u32, 0u32);
        for (r, boards) in every {
            let table = solve(&r);
            for (n, piece) in (0..boards).flat_map(|n| Piece::ALL.map(|p| (n, p))) {
                let low = table.low(piece);
                assert!((10..=r.visible_rows as i8).contains(&low), "{piece:?}: band {low}");
                // (most boards up to the band, the rest past it, some of them up into the row pieces enter in)
                let top = [low, low, low, low, low + 3, r.visible_rows as i8 + 1][n % 6];
                let board = random_board(&mut rng, top as u8);
                let (x, y) = r.entry_place(piece);
                blocked += !r.fits(&board, &Active { piece, rot: r.entry_rot(piece), x, y }) as u32;
                let below = board.height() as i8 <= low;
                let full = full_search(&r, &board, piece);
                for i in first_of(piece)..first_of(piece) + count_of(piece) {
                    let i = i as u8;
                    let at = dropped(&board, &spot(i).unwrap().1);
                    let fewest = full.get(&at).copied();
                    if below {
                        taken += 1;
                        assert_eq!(fewest, Some(table.path(i).len()), "{piece:?} place {i}, {r:?}");
                    } else {
                        past += 1;
                        differs += (fewest != Some(table.path(i).len())) as u32;
                    }
                    for (hard, soft) in [(1, 0), (0, 1), (1, 1)] {
                        for moves in [0, 1, 2, 3, 4, 5, 8] {
                            let presses = LockPresses { moves, hard, soft };
                            let clean = presses.drop_is_clean(r.arcade) && fewest.is_none_or(|n| n >= moves as usize);
                            let want = Judged { spot: i, clean, lesson: below };
                            assert_eq!(judge(&r, &table, &board, piece, &at, presses), Some(want), "{presses:?}");
                        }
                    }
                }
            }
        }
        assert!(taken > 10_000 && past > 1_000 && differs > 0 && blocked > 50, "{taken} {past} {differs} {blocked}");
    }

    /// A piece that has no room as it comes enters by a turn held in, and its ways start there: a T to the right wall,
    /// flat side up, past a column up to the top row, takes a left turn held in, a hold to the wall and a right turn.
    /// The runs of older engines are judged as they were, from the place it never stood in: one hold.
    #[test]
    fn where_a_piece_has_no_room_as_it_comes_its_ways_start_turned() {
        let mut b = Board::new();
        for y in 0..18 {
            for x in 0..9 {
                b.set(x, y, Cell::of(Piece::O));
            }
        }
        for y in 18..23 {
            b.set(3, y, Cell::of(Piece::I));
        }
        let (r, at) = (arcade(22, true), [(7, 19), (8, 18), (8, 19), (9, 19)]);
        let table = solve(&r);
        assert_eq!(full_search(&r, &b, Piece::T).get(&at), Some(&3));
        for (moves, soft) in [(3, 1), (4, 1), (4, 2)] {
            let presses = LockPresses { moves, hard: 0, soft };
            let judged =
                [true, false].map(|room| judge_in(&r, &table, &b, height(&b), Piece::T, &at, presses, room).unwrap());
            assert_eq!(judged.map(|j| j.clean), [(moves, soft) == (3, 1), false], "{presses:?}");
        }
        assert_eq!(fewer_than(&r, &b, Piece::T, &at, 4), Some(Some(3)));
        assert_eq!(fewer_than_in(&r, &b, height(&b), Piece::T, &at, 4, false), Some(Some(1)));
    }

    /// Rows up to `high`, each with a gap at the left wall.
    fn stack_of(high: usize) -> Board {
        let mut b = Board::new();
        for y in 0..high as u8 {
            for x in 1..10 {
                b.set(x, y, Cell::of(Piece::O));
            }
        }
        b
    }

    /// The table of DESIGN.md 7.14: the highest stack a piece is judged over, by the curve's level and in the expert
    /// trial, on the field of 22 rows, in either style; two rows more on that of 24 (-9: on neither). Older engines
    /// judge at every speed but Instant.
    #[test]
    fn a_piece_is_judged_where_it_has_the_time_for_its_fewest_moves() {
        let levels: [i8; 20] = [19, 19, 19, 19, 19, 19, 19, 19, 19, 19, 18, 18, 17, 15, 12, 8, 0, -9, -9, -9];
        let trial = [19, 19, 19, 16, 7, -9];
        for is_arcade in [false, true] {
            for rows in [22, 24] {
                let r = Rules { arcade: is_arcade, visible_rows: rows, ..Rules::default() }.settled();
                let [new, old] = [ENGINE_VERSION, 7].map(|e| Judge::new(&r, &HandlingConfig::default(), e));
                let curve = levels.into_iter().zip(1..).map(|(top, l)| (Curve::Standard.gravity(l), top));
                let trial = trial.into_iter().zip(&SECTIONS).map(|(top, s)| (s.gravity, top));
                for (g, top) in curve.chain(trial).chain([(Gravity::None, 40)]) {
                    let top = top + rows as i8 - 22;
                    for high in 0..=rows as usize {
                        let b = stack_of(high);
                        let what = format!("arcade {is_arcade}, {g:?}, {rows} rows, stack {high}");
                        assert_eq!(new.in_time(&r, g, &b), high as i8 <= top, "{what}");
                        assert_eq!(old.in_time(&r, g, &b), g != Gravity::Instant);
                    }
                }
            }
        }
    }

    /// Both sides of that line in play, in both styles, as a piece enters and after practice's undo to its entry; a
    /// piece left out is left out clean or not; and a run of engine 7 has them all judged.
    #[test]
    fn a_piece_with_no_time_is_not_judged_nor_after_an_undo() {
        let (level, top) = (15, 12);
        for arcade in [false, true] {
            let mut settings = Settings::defaults();
            for (id, v) in [
                (SettingId::ControlStyle, arcade as u32),
                (SettingId::TallerGravity, 2),
                (SettingId::TallerLevel, level),
                (SettingId::TallerUndo, 1),
            ] {
                settings.set(id, v);
            }
            let start = Start { mode: ModeId::Taller, variant: 0, seed: 1, settings, countdown: true };
            for (high, engine) in [(top, 9), (top + 1, 9), (top, 7), (top + 1, 7)] {
                if arcade && engine == 7 {
                    continue; // (no longer counted)
                }
                let counts = high == top || engine == 7;
                let mut s = Session::late_in(engine, start.clone(), 0, stack_of(high));
                let mut t = SECOND;
                s.advance(t);
                for again in 0..3 {
                    // (one key too many each time but the first)
                    if again > 0 {
                        for a in [Action::Left, Action::Right] {
                            s.press(t, a);
                            s.release(t + 5 * MS, a);
                            t += 20 * MS;
                        }
                    }
                    s.press(t, Action::HardDrop);
                    s.release(t + 5 * MS, Action::HardDrop);
                    if arcade {
                        s.press(t + 40 * MS, Action::SoftDrop);
                        s.release(t + 70 * MS, Action::SoftDrop);
                    }
                    t += 300 * MS;
                    s.advance(t);
                    let what = format!("arcade {arcade}, engine {engine}, stack {high}, try {again}");
                    let f = s.stats().finesse.unwrap();
                    assert_eq!((s.stats().pieces, s.game().spawns()), (1, 2), "{what}");
                    assert_eq!((f.judged, f.faults), (counts as u32, (counts && again > 0) as u32), "{what}");
                    // (the piece in play has come in over a stack a piece higher; the undo goes back to the first)
                    while s.stats().pieces > 0 {
                        assert!(s.undo(t), "{what}");
                    }
                    t = s.now() + 10 * MS;
                }
            }
        }
    }

    #[test]
    fn a_lock_is_found_in_the_board_it_left_its_rows_cleared_or_not() {
        let mut before = Board::new();
        let block = game_core::Cell::of(Piece::O);
        for x in 4..COLS as u8 {
            before.set(x, 0, block);
        }
        before.set(5, 1, block);
        // A flat I across the bottom row's gap fills it.
        let i = [(0, 0), (1, 0), (2, 0), (3, 0)];
        let mut with = before.clone();
        for (x, y) in i {
            with.set(x as u8, y as u8, game_core::Cell::of(Piece::I));
        }
        let mut gone = with.clone();
        assert_eq!(gone.collapse(1), 1);
        // (while a line clear delay runs, and after the rows have gone)
        assert_eq!(locked_cells(&before, &with, 1), Some(i));
        assert_eq!(locked_cells(&before, &gone, 1), Some(i));
        // Nothing cleared: the new cells.
        let o = [(5, 2), (6, 2), (5, 3), (6, 3)];
        let mut on = before.clone();
        for (x, y) in o {
            on.set(x as u8, y as u8, block);
        }
        assert_eq!(locked_cells(&before, &on, 0), Some(o));
        // Anything else, no lock found: a cell gone, more than a piece.
        assert_eq!(locked_cells(&on, &before, 0), None);
        on.set(9, 5, block);
        assert_eq!(locked_cells(&before, &on, 0), None);
        // On random boards a lock's looks, a row at a time, are a look at each cell: the height, whether a place
        // rests from above, and the cells a lock took.
        let mut rng = Rng::new(5, 2);
        for _ in 0..200 {
            let top = rng.below(36) as u8;
            let b = random_board(&mut rng, top);
            assert_eq!(height(&b), b.height());
            let h = b.height() as i8;
            let by_cell = |at: &[(i8, i8); 4]| {
                at.iter().all(|&(x, y)| (y + 1..h).all(|a| !b.occupied(x, a)))
                    && at.iter().any(|&(x, y)| y == 0 || b.occupied(x, y - 1))
            };
            for i in 0..SPOTS as u8 {
                let at = dropped(&b, &spot(i).unwrap().1);
                for dy in [0, -1, 1, 3] {
                    let c = at.map(|(x, y)| (x, y + dy));
                    assert_eq!(rests_from_above(&b, &c), by_cell(&c), "{c:?}");
                }
                if at.iter().all(|c| c.1 < ROWS as i8) {
                    let mut after = b.clone();
                    for (x, y) in at {
                        after.set(x as u8, y as u8, block);
                    }
                    let mut want = at;
                    want.sort_unstable_by_key(|&(x, y)| (y, x));
                    assert_eq!(locked_cells(&b, &after, 0), Some(want));
                }
            }
        }
    }

    /// The one place of `p`, if any (and never two).
    fn places_of(p: &Places) -> Option<(usize, i8, i8)> {
        let mut out = None;
        for (r, rows) in p.rows.iter().enumerate() {
            let held = rows.iter().enumerate().fold(0u64, |m, (yi, &bits)| m | ((bits != 0) as u64) << yi);
            assert_eq!(p.any[r], held, "the rows that hold any");
            let mut left = held;
            while left != 0 {
                let yi = left.trailing_zeros() as usize;
                left &= left - 1;
                let bits = rows[yi];
                assert!(out.is_none() && bits.count_ones() == 1, "one place");
                out = Some((r, bits.trailing_zeros() as i8 - FIELD_X, yi as i8 - FIELD_Y));
            }
        }
        out
    }

    /// A decision's field is the engine's (DESIGN.md 7.14): on random boards, under every set of rules a move depends
    /// on, its `fits` is `Rules::fits` at every rotation and place of every piece, and from each place, where it fits
    /// or not (as where it enters), each of its moves is `Move::apply`'s.
    #[test]
    fn a_decisions_moves_are_the_engines() {
        let mut every = every_arcade();
        for half in [false, true] {
            for kicks in [Kicks::Standard, Kicks::None] {
                for (enter_above, visible_rows) in [(true, 22), (true, 24), (true, 20), (false, 22)] {
                    every.push(Rules { kicks, enter_above, visible_rows, ..rules(half) });
                }
            }
        }
        let mut rng = Rng::new(11, 3);
        let (mut tried, mut refused) = (0u32, 0u32);
        for r in every {
            for top in [6, 16, 30] {
                let board = random_board(&mut rng, top);
                for piece in Piece::ALL {
                    let mut f = Field::new(&r, &board, board.height(), piece);
                    let places = (0..4).flat_map(|rot| (-5..14).flat_map(move |x| (-3..42).map(move |y| (rot, x, y))));
                    for (rot, x, y) in places {
                        let a = Active { piece, rot: Rot::from_index(rot as u8).unwrap(), x, y };
                        let fits = r.fits(&board, &a);
                        assert_eq!(f.fits(rot, x, y), fits, "{a:?} {r:?}");
                        // (from a place it does not fit at too, as where it enters, but from within the field's
                        // columns)
                        if !fits && !(0..16).contains(&(x + FIELD_X)) {
                            continue;
                        }
                        tried += 1;
                        let at = |b: Active| (b.rot.index(), b.x, b.y);
                        let one = (y + FIELD_Y) as usize;
                        for m in Move::ALL {
                            let mut to = Places::NONE;
                            f.moved(m, rot, one, 1 << (x + FIELD_X), &mut to);
                            // (a hold against the wall stays where it is, as an Arcade O does turned: no move)
                            let moved = |p: &(usize, i8, i8)| *p != (rot, x, y);
                            let to = places_of(&to).filter(moved);
                            assert_eq!(to, m.apply(&r, &board, a).map(at).filter(moved), "{m:?} {a:?}");
                            // (a turn a column's kick would have made)
                            let b = m.turn().filter(|_| f.looks && to.is_none()).map(|t| r.turned_in_place(a, t));
                            refused += b.is_some_and(|b| {
                                m != Move::Half && [1, -1].iter().any(|&dx| r.fits(&board, &b.moved(dx, 0)))
                            }) as u32;
                        }
                    }
                }
            }
        }
        assert!(tried > 100_000 && refused > 100, "{tried} places, {refused} turns refused for a look");
    }

    #[test]
    fn a_tuck_is_not_judged_and_a_stack_can_make_the_fewest_fewer_or_more() {
        let r = rules(false);
        let table = solve(&r);
        let block = game_core::Cell::of(Piece::I);
        // An overhang: the place under it is no straight drop's.
        let mut b = Board::new();
        b.set(3, 2, block);
        b.set(4, 2, block);
        assert!(!rests_from_above(&b, &[(3, 0), (4, 0), (3, 1), (4, 1)]));
        let hard = |moves| LockPresses { moves, hard: 1, soft: 0 };
        assert_eq!(judge(&r, &table, &b, Piece::O, &[(3, 0), (4, 0), (3, 1), (4, 1)], hard(5)), None);
        // A wall of blocks in column 1 into the O's band: the hold left stops beside it, one key where the empty
        // field takes two taps.
        let mut w = Board::new();
        for y in 0..=table.low(Piece::O) as u8 {
            w.set(1, y, block);
        }
        let at = [(2, 0), (3, 0), (2, 1), (3, 1)];
        let i = spot_of(Piece::O, &at).unwrap();
        assert_eq!(table.fewest_moves(i), 2, "two taps");
        assert_eq!(fewer_than(&r, &w, Piece::O, &at, 2), Some(Some(1)));
        assert_eq!(
            judge(&r, &table, &w, Piece::O, &at, hard(2)),
            Some(Judged { spot: i, clean: false, lesson: false })
        );
        assert_eq!(judge(&r, &table, &w, Piece::O, &at, hard(1)), Some(Judged { spot: i, clean: true, lesson: false }));
        // ... and nothing passes over it to column 0: no fewer moves, however many the lock's (a way the search does
        // not know, clean).
        assert_eq!(fewer_than(&r, &w, Piece::I, &[(0, 0), (0, 1), (0, 2), (0, 3)], 9), Some(None));
        // A tower in column 7 into the I's band: the I standing against the right wall must go round it, if it can.
        let mut t = Board::new();
        for y in 0..=table.low(Piece::I) as u8 {
            t.set(7, y, block);
        }
        let at = [(8, 0), (8, 1), (8, 2), (8, 3)];
        let i = spot_of(Piece::I, &at).unwrap();
        let f = fewer_than(&r, &t, Piece::I, &at, 9);
        assert!(f.is_none_or(|f| f.is_none_or(|n| n >= table.fewest_moves(i))), "{f:?}");
        // With no move, or a drop not of the style's own, the presses settle it with no search.
        assert_eq!(judge(&r, &table, &t, Piece::I, &at, hard(0)).map(|j| j.clean), Some(true));
        let twice = LockPresses { moves: 9, hard: 1, soft: 1 };
        assert_eq!(judge(&r, &table, &t, Piece::I, &at, twice).map(|j| j.clean), Some(false));
    }

    #[test]
    fn the_clean_percent_rounds_down_and_waits_for_a_judged_piece() {
        let f = |judged, faults| Finesse { judged, faults }.clean_percent();
        assert_eq!(f(0, 0), None);
        assert_eq!(f(1, 0), Some(100));
        assert_eq!(f(200, 1), Some(99), "100 only with no fault");
        assert_eq!(f(3, 1), Some(66));
        assert_eq!(f(3, 3), Some(0));
    }

    #[test]
    fn the_books_round_trip_and_refuse_what_they_cannot_read() {
        let mut c = CoachBooks::default();
        assert!(c.is_empty(false) && c.is_empty(true));
        c.book_mut(&rules(true)).record(4, false);
        c.book_mut(&rules(false)).next = 30;
        c.book_mut(&rules(false)).record(161, true);
        assert!(!c.is_empty(false) && c.is_empty(true));
        c.book_mut(&arcade(22, false)).record(9, false);
        let mut back = CoachBooks::default();
        for style in [false, true] {
            let mut out = Vec::new();
            c.encode(style, &mut out);
            assert_eq!(out[1], if style { 1 } else { 2 }, "each style's books alone");
            assert_eq!(back.decode(style, &out[..out.len() - 1]), None);
            assert_eq!(back.decode(style, &[2, 2]), None, "a newer layout");
            assert!(back.is_empty(style), "nothing of either read");
            assert_eq!(back.decode(style, &out), Some(()));
        }
        assert_eq!(back, c);
        assert_eq!((c.book(&rules(true)).misses(4), c.book(&arcade(22, false)).misses(9)), (1, 1));
        assert_eq!(c.book(&arcade(22, false)).misses(4), 0);
    }

    /// Places of `boards` random boards that the judge decides, each board under a random handling and speed, of either
    /// style, with room for a piece from `from` to `to` hundredths of what it needs to be judged: how many there are,
    /// and how many no play brings the piece to in the judge's fewest moves (`reach`), its keys a frame apart.
    fn out_of_reach(seed: u64, boards: u64, from: Micros, to: Micros) -> (usize, usize) {
        extern crate std;
        let one = |i: u64| -> (usize, usize) {
            let mut rng = Rng::new(seed, i);
            let mut below = |n: u32| rng.below(n);
            let (rows, turned) = ([22, 24][below(2) as usize], below(4) == 0);
            let r = if below(2) == 0 {
                arcade(rows, turned)
            } else {
                let kicks = if below(5) == 0 { Kicks::None } else { Kicks::Standard };
                Rules { visible_rows: rows, initial_rotation: turned, kicks, ..rules(below(4) > 0) }
            };
            let mut some = |most: u32| if below(3) == 0 { 0 } else { below(most + 1) as Micros * MS };
            let (arr, dcd) = (some(200), some(200));
            let das = [50, 100, 133, 200][below(4) as usize] * MS;
            let keys = HandlingConfig { das, arr, dcd, ..HandlingConfig::default() };
            let judge = Judge::new(&r, &keys, ENGINE_VERSION);
            let needs = judge.needs.unwrap();
            // (a stack of near level columns, or of any)
            let (row, board) = loop {
                let gravity = Curve::Standard.gravity(1 + below(19) as u16);
                let (top, near) = (1 + below(rows as u32) as u8, below(2) == 0);
                let mut b = Board::new();
                for x in 0..COLS as u8 {
                    let high = if near { top.saturating_sub(below(5) as u8) } else { below(top as u32 + 1) as u8 };
                    for y in 0..high {
                        if below(8) != 0 {
                            b.set(x, y, Cell::of(Piece::I));
                        }
                    }
                }
                let has = room(&r, gravity, &b) * 100;
                if let (Gravity::Every(row), true) = (gravity, (needs * from..=needs * to).contains(&has)) {
                    break (row, b);
                }
            };
            let piece = Piece::ALL[below(7) as usize];
            let mut want = BTreeMap::new();
            for i in first_of(piece)..first_of(piece) + count_of(piece) {
                let mut at = dropped(&board, &spot(i as u8).unwrap().1);
                at.sort_unstable();
                let fewest = if board.height() as i8 <= judge.table.low(piece) {
                    Some(judge.table.fewest_moves(i as u8))
                } else {
                    fewer_than(&r, &board, piece, &at, 6).flatten()
                };
                want.extend(fewest.map(|n| (at, n as usize)));
            }
            let enters = SECOND + below(20_000) as Micros;
            let reach = reach::Reach { rules: &r, board: &board, row, keys, lock: 500 * MS };
            let all = want.len();
            let left = reach.missed(piece, enters, want);
            if !left.is_empty() && from >= 100 {
                std::println!("{r:?} {keys:?} a row {row}, {piece:?} on {board:?}: {left:?}");
            }
            (all, left.len())
        };
        let next = core::sync::atomic::AtomicU64::new(0);
        let some = || {
            let mine = core::iter::from_fn(|| Some(next.fetch_add(1, core::sync::atomic::Ordering::Relaxed)));
            mine.take_while(|&i| i < boards).map(&one).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
        };
        std::thread::scope(|sc| {
            let all: Vec<_> = (0..8).map(|_| sc.spawn(some)).collect();
            all.into_iter().map(|t| t.join().unwrap()).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
        })
    }

    /// No play of the fewest keys is a fault for want of time (DESIGN.md 7.14, Room): wherever a piece is judged, if
    /// only just, some play under the player's own DAS, ARR and DCD brings it to each place in the judge's fewest
    /// moves. With less room than it needs, some places are out of reach.
    #[test]
    fn a_judged_pieces_fewest_moves_can_be_played() {
        let (places, out) = out_of_reach(1, 500, 100, 130);
        assert!(places > 7_000 && out == 0, "{out} of {places} places");
        let (places, out) = out_of_reach(2, 40, 40, 70);
        assert!(places > 500 && out > 10, "{out} of {places} places");
    }

    /// Level 14 over 14 rows leaves 4 frames: time for the fewest moves at ARR 0, and not for a hold to the wall at an
    /// ARR of two frames or with a DCD. The I to the right wall in the three moves such a hand has time for (right held
    /// in, a turn, a tap) is a fault where the hold and the turn could be played, and is left out where they could not;
    /// so is the drop alone.
    #[test]
    fn a_piece_with_no_time_for_a_hold_to_the_wall_is_not_judged() {
        for (arcade, arr, dcd, judged) in [(0, 0, 0, 1), (0, 33, 0, 0), (0, 0, 50, 0), (1, 0, 0, 1), (1, 33, 0, 0)] {
            for moves in [0, 3] {
                let mut settings = Settings::defaults();
                for (id, v) in [
                    (SettingId::ControlStyle, arcade),
                    (SettingId::VigiliaStartLevel, 14),
                    (SettingId::Arr, arr),
                    (SettingId::Dcd, dcd),
                ] {
                    settings.set(id, v);
                }
                // (a seed whose first piece is the I)
                let first = |s: &u64| game_core::Queue::new(game_core::Randomizer::Bag7, *s).peek(0) == Piece::I;
                let seed = (0..).find(first).unwrap();
                let start = Start { mode: ModeId::Vigilia, variant: 0, seed, settings, countdown: true };
                let mut s = Session::late_in(ENGINE_VERSION, start, 0, stack_of(14));
                let what = format!("arcade {arcade}, ARR {arr}, DCD {dcd}, {moves} moves");
                if moves > 0 {
                    s.press(SECOND - 93 * MS, Action::Right);
                    s.release(SECOND + 45 * MS, Action::Right);
                    for a in [Action::RotateCw, Action::Right] {
                        s.press(SECOND + 45 * MS, a);
                        s.release(SECOND + 46 * MS, a);
                    }
                }
                s.press(SECOND + 48 * MS, Action::HardDrop);
                s.press(SECOND + 48 * MS, Action::SoftDrop);
                let f = s.stats().finesse.unwrap();
                assert_eq!((s.stats().pieces, f.judged), (1, judged), "{what}");
                assert_eq!(f.faults, if moves > 0 { judged } else { 0 }, "{what}");
            }
        }
    }

    /// The same at length: `cargo test --release -p game-play --lib -- --ignored --nocapture fewest_moves`.
    #[test]
    #[ignore]
    fn a_judged_pieces_fewest_moves_can_be_played_at_length() {
        extern crate std;
        let env = |k: &str, d: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
        for (from, to) in [(100, 130), (90, 100)] {
            let (places, out) = out_of_reach(env("SEED", 3), env("BOARDS", 20_000), from, to);
            std::println!("{from} to {to} % of the room: {places} places, {out} out of reach");
            assert!(from < 100 || out == 0);
        }
    }
}
