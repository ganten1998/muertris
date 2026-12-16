//! The seven pieces, their rotations and where they enter.

/// The seven pieces, by the letter each one's shape looks like.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Piece {
    I = 0,
    O = 1,
    T = 2,
    S = 3,
    Z = 4,
    J = 5,
    L = 6,
}

/// The cells of each piece at `Rot::Spawn`, inside its box, y up (DESIGN.md 5.2's table).
const SPAWN_CELLS: [[(i8, i8); 4]; 7] = [
    [(0, 2), (1, 2), (2, 2), (3, 2)], // I
    [(0, 0), (1, 0), (0, 1), (1, 1)], // O
    [(1, 2), (0, 1), (1, 1), (2, 1)], // T
    [(1, 2), (2, 2), (0, 1), (1, 1)], // S
    [(0, 2), (1, 2), (1, 1), (2, 1)], // Z
    [(0, 2), (0, 1), (1, 1), (2, 1)], // J
    [(2, 2), (0, 1), (1, 1), (2, 1)], // L
];

impl Piece {
    pub const ALL: [Piece; 7] = [Piece::I, Piece::O, Piece::T, Piece::S, Piece::Z, Piece::J, Piece::L];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(i: u8) -> Option<Piece> {
        if (i as usize) < Piece::ALL.len() {
            Some(Piece::ALL[i as usize])
        } else {
            None
        }
    }

    pub const fn letter(self) -> char {
        match self {
            Piece::I => 'I',
            Piece::O => 'O',
            Piece::T => 'T',
            Piece::S => 'S',
            Piece::Z => 'Z',
            Piece::J => 'J',
            Piece::L => 'L',
        }
    }

    /// The side of the piece's box: 2 for O, 4 for I, 3 for the rest.
    pub const fn box_size(self) -> i8 {
        match self {
            Piece::O => 2,
            Piece::I => 4,
            _ => 3,
        }
    }

    /// The four cells at `rot`, as (x, y) inside the box, y up, (0, 0) the box's bottom-left cell.
    pub const fn cells(self, rot: Rot) -> [(i8, i8); 4] {
        let mut c = SPAWN_CELLS[self.index()];
        // (O is the same in every rotation, and its cells keep their order)
        if matches!(self, Piece::O) {
            return c;
        }
        let n = self.box_size();
        let mut turns = 0;
        while turns < rot.index() {
            // (a cell turned right: (x, y) becomes (y, N - 1 - x))
            let mut i = 0;
            while i < 4 {
                let (x, y) = c[i];
                c[i] = (y, n - 1 - x);
                i += 1;
            }
            turns += 1;
        }
        c
    }

    /// Where the box's bottom-left cell entered on the board before 0.3.2 (`Rules::enter_above` off), for a field
    /// `visible_rows` high. The boxes' tops meet the top visible row, so the I lies in the row of the T's flat side
    /// (the lower of the two entry rows).
    pub const fn spawn(self, visible_rows: u8) -> (i8, i8) {
        let v = visible_rows as i8;
        match self {
            Piece::O => (4, v - 2),
            Piece::I => (3, v - 4),
            _ => (3, v - 3),
        }
    }

    /// Where the box's bottom-left cell enters above the field (`Rules::enter_above`, 0.3.2): two rows over
    /// `spawn`, so every piece's lowest cells lie in the first hidden row (row `visible_rows`), the I in the row of
    /// the T's flat side as before. The game then drops it one row at once when the row under it is free.
    pub const fn spawn_above(self, visible_rows: u8) -> (i8, i8) {
        let (x, y) = self.spawn(visible_rows);
        (x, y + 2)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Rot {
    #[default]
    Spawn = 0,
    Right = 1,
    Half = 2,
    Left = 3,
}

impl Rot {
    const ALL: [Rot; 4] = [Rot::Spawn, Rot::Right, Rot::Half, Rot::Left];

    pub const fn turned(self, turn: Turn) -> Rot {
        let by = match turn {
            Turn::Cw => 1,
            Turn::Ccw => 3,
            Turn::Half => 2,
        };
        Rot::ALL[(self.index() + by) % 4]
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(i: u8) -> Option<Rot> {
        if i < 4 {
            Some(Rot::ALL[i as usize])
        } else {
            None
        }
    }
}

/// A rotation command: right (clockwise), left (counterclockwise), a half turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Turn {
    Cw = 0,
    Ccw = 1,
    Half = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Dir {
    Left = 0,
    Right = 1,
}

impl Dir {
    /// -1 for left, +1 for right.
    pub const fn dx(self) -> i8 {
        match self {
            Dir::Left => -1,
            Dir::Right => 1,
        }
    }
}

/// The piece in play: its kind, rotation and the board place of its box's bottom-left cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Active {
    pub piece: Piece,
    pub rot: Rot,
    pub x: i8,
    pub y: i8,
}

impl Active {
    /// Its four cells on the board.
    pub const fn cells(&self) -> [(i8, i8); 4] {
        let mut c = self.piece.cells(self.rot);
        let mut i = 0;
        while i < 4 {
            c[i] = (c[i].0 + self.x, c[i].1 + self.y);
            i += 1;
        }
        c
    }

    pub const fn moved(self, dx: i8, dy: i8) -> Active {
        Active { piece: self.piece, rot: self.rot, x: self.x + dx, y: self.y + dy }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_places_with_22_rows() {
        assert_eq!(Piece::I.spawn(22), (3, 18));
        assert_eq!(Piece::O.spawn(22), (4, 20));
        // (the I's cells sit in row 20, the row of the T's flat side, one under the top visible row)
        let a = Active { piece: Piece::I, rot: Rot::Spawn, x: 3, y: 18 };
        assert!(a.cells().iter().all(|&(_, y)| y == 20));
        let t = Active { piece: Piece::T, rot: Rot::Spawn, x: 3, y: 19 };
        assert_eq!(t.cells().iter().map(|c| c.1).min(), Some(20));
    }

    #[test]
    fn above_the_field_every_lowest_cell_is_in_the_first_hidden_row() {
        for v in [20u8, 22, 24] {
            for p in Piece::ALL {
                let (x, y) = p.spawn_above(v);
                let a = Active { piece: p, rot: Rot::Spawn, x, y };
                assert_eq!(a.cells().iter().map(|c| c.1).min(), Some(v as i8), "{p:?} at {v}");
                assert!(a.cells().iter().all(|c| c.1 <= v as i8 + 1), "{p:?}: two rows at most");
            }
        }
        assert_eq!(Piece::T.spawn_above(22), (3, 21));
        assert_eq!(Piece::O.spawn_above(22), (4, 22));
        assert_eq!(Piece::I.spawn_above(22), (3, 20));
    }

    #[test]
    fn a_turn_right_of_t_points_right() {
        let mut c = Piece::T.cells(Rot::Right);
        c.sort();
        assert_eq!(c, [(1, 0), (1, 1), (1, 2), (2, 1)]);
    }

    #[test]
    fn four_turns_come_back() {
        for p in Piece::ALL {
            let mut r = Rot::Spawn;
            for _ in 0..4 {
                r = r.turned(Turn::Cw);
            }
            assert_eq!(r, Rot::Spawn);
            assert_eq!(Rot::Right.turned(Turn::Ccw), Rot::Spawn);
            assert_eq!(Rot::Left.turned(Turn::Half), Rot::Right);
            assert_eq!(Piece::from_index(p as u8), Some(p));
        }
        assert_eq!(Piece::from_index(7), None);
    }
}
