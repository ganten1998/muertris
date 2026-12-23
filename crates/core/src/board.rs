//! The board: 10 columns, 40 rows, row 0 at the bottom; the first `visible_rows` are shown.

use crate::piece::{Active, Piece};

pub const COLS: usize = 10;
pub const ROWS: usize = 40;
pub const VISIBLE_MIN: u8 = 20;
pub const VISIBLE_MAX: u8 = 24;
pub const VISIBLE_DEFAULT: u8 = 22;

/// A set of board rows: bit y is row y (row 0 at the bottom).
pub type RowMask = u64;

/// One cell: empty, a piece's block, or garbage. Stored as 0 (empty), 1..=7 (piece index + 1), 8 (garbage).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Cell(u8);

impl Cell {
    pub const EMPTY: Cell = Cell(0);
    pub const GARBAGE: Cell = Cell(8);

    pub const fn of(p: Piece) -> Cell {
        Cell(p as u8 + 1)
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn is_garbage(self) -> bool {
        self.0 == 8
    }

    pub const fn piece(self) -> Option<Piece> {
        if self.0 >= 1 && self.0 <= 7 {
            Piece::from_index(self.0 - 1)
        } else {
            None
        }
    }

    pub const fn raw(self) -> u8 {
        self.0
    }

    pub const fn from_raw(v: u8) -> Option<Cell> {
        if v <= 8 {
            Some(Cell(v))
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Board {
    rows: [[Cell; COLS]; ROWS],
}

impl Default for Board {
    fn default() -> Board {
        Board::new()
    }
}

impl Board {
    pub const fn new() -> Board {
        Board { rows: [[Cell::EMPTY; COLS]; ROWS] }
    }

    /// The rows, row 0 first, each from the left.
    pub const fn rows(&self) -> &[[Cell; COLS]; ROWS] {
        &self.rows
    }

    /// The cell at (x, y). Outside the walls and below the floor reads GARBAGE; above the top row, EMPTY.
    pub fn get(&self, x: i8, y: i8) -> Cell {
        if x < 0 || x as usize >= COLS || y < 0 {
            return Cell::GARBAGE;
        }
        if y as usize >= ROWS {
            return Cell::EMPTY;
        }
        self.rows[y as usize][x as usize]
    }

    /// Whether (x, y) blocks a piece: a filled cell, a wall or the floor.
    pub fn occupied(&self, x: i8, y: i8) -> bool {
        !self.get(x, y).is_empty()
    }

    /// Sets a cell; ignored outside the board.
    pub fn set(&mut self, x: u8, y: u8, c: Cell) {
        if (x as usize) < COLS && (y as usize) < ROWS {
            self.rows[y as usize][x as usize] = c;
        }
    }

    pub fn fits(&self, a: &Active) -> bool {
        a.cells().iter().all(|&(x, y)| !self.occupied(x, y))
    }

    pub fn row_full(&self, y: u8) -> bool {
        (y as usize) < ROWS && self.rows[y as usize].iter().all(|c| !c.is_empty())
    }

    pub fn full_rows(&self) -> RowMask {
        (0..ROWS as u8).filter(|&y| self.row_full(y)).fold(0, |m, y| m | 1 << y)
    }

    /// Removes the rows in `rows` and moves everything above them down. Returns how many went.
    pub fn collapse(&mut self, rows: RowMask) -> u8 {
        let mut to = 0;
        for from in 0..ROWS {
            if rows & (1 << from) != 0 {
                continue;
            }
            self.rows[to] = self.rows[from];
            to += 1;
        }
        let gone = ROWS - to;
        for row in &mut self.rows[to..] {
            *row = [Cell::EMPTY; COLS];
        }
        gone as u8
    }

    /// The number of rows up to and including the highest one with a block (0 for an empty board).
    pub fn height(&self) -> u8 {
        self.rows.iter().rposition(|r| r.iter().any(|c| !c.is_empty())).map_or(0, |y| y as u8 + 1)
    }

    pub fn is_empty(&self) -> bool {
        self.height() == 0
    }

    /// Rows holding at least one garbage cell.
    pub fn garbage_rows(&self) -> u8 {
        self.rows.iter().filter(|r| r.iter().any(|c| c.is_garbage())).count() as u8
    }

    /// Adds one garbage row at the bottom, full but for column `hole`, moving everything up a row.
    /// False when a block was pushed past the top row (the caller's top out).
    pub fn push_garbage_row(&mut self, hole: u8) -> bool {
        let lost = self.rows[ROWS - 1].iter().any(|c| !c.is_empty());
        self.rows.copy_within(0..ROWS - 1, 1);
        let mut row = [Cell::GARBAGE; COLS];
        if (hole as usize) < COLS {
            row[hole as usize] = Cell::EMPTY;
        }
        self.rows[0] = row;
        !lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walls_and_floor_block() {
        let b = Board::new();
        assert!(b.occupied(-1, 0) && b.occupied(10, 0) && b.occupied(0, -1));
        assert!(!b.occupied(0, 40));
        assert!(b.is_empty());
    }

    #[test]
    fn garbage_then_collapse() {
        let mut b = Board::new();
        assert!(b.push_garbage_row(3));
        assert!(b.push_garbage_row(4));
        assert_eq!((b.height(), b.garbage_rows()), (2, 2));
        // (the newest row is at the bottom: its hole is column 4)
        b.set(4, 0, Cell::of(Piece::T));
        assert_eq!(b.full_rows(), 1);
        assert_eq!(b.collapse(1), 1);
        assert_eq!(b.height(), 1);
        assert!(b.get(3, 0).is_empty());
    }
}
