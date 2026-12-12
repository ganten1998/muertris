//! Kicks: the offsets a turn tries, in order, until the piece fits (DESIGN.md 5.2).

use crate::piece::{Piece, Rot, Turn};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Kicks {
    #[default]
    Standard = 0,
    None = 1,
}

/// The rows of the quarter-turn tables, in DESIGN.md's order: Spawn -> Right, Right -> Spawn, Right -> Half,
/// Half -> Right, Half -> Left, Left -> Half, Left -> Spawn, Spawn -> Left.
static JLSTZ: [[(i8, i8); 5]; 8] = [
    [(0, 0), (-1, 0), (-1, 1), (0, -2), (-1, -2)],
    [(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)],
    [(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)],
    [(0, 0), (-1, 0), (-1, 1), (0, -2), (-1, -2)],
    [(0, 0), (1, 0), (1, 1), (0, -2), (1, -2)],
    [(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)],
    [(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)],
    [(0, 0), (1, 0), (1, 1), (0, -2), (1, -2)],
];

static I: [[(i8, i8); 5]; 8] = [
    [(0, 0), (-2, 0), (1, 0), (-2, -1), (1, 2)],
    [(0, 0), (2, 0), (-1, 0), (2, 1), (-1, -2)],
    [(0, 0), (-1, 0), (2, 0), (-1, 2), (2, -1)],
    [(0, 0), (1, 0), (-2, 0), (1, -2), (-2, 1)],
    [(0, 0), (2, 0), (-1, 0), (2, 1), (-1, -2)],
    [(0, 0), (-2, 0), (1, 0), (-2, -1), (1, 2)],
    [(0, 0), (1, 0), (-2, 0), (1, -2), (-2, 1)],
    [(0, 0), (-1, 0), (2, 0), (-1, 2), (2, -1)],
];

/// Half turns: our own table, every piece but O, from any rotation.
static HALF: [(i8, i8); 7] = [(0, 0), (0, 1), (1, 0), (-1, 0), (1, 1), (-1, 1), (0, -1)];

static IN_PLACE: [(i8, i8); 1] = [(0, 0)];

/// The row of a quarter-turn table for a turn from `from`.
const fn quarter_row(from: Rot, turn: Turn) -> usize {
    match (from, turn) {
        (Rot::Spawn, Turn::Cw) => 0,
        (Rot::Right, Turn::Ccw) => 1,
        (Rot::Right, Turn::Cw) => 2,
        (Rot::Half, Turn::Ccw) => 3,
        (Rot::Half, Turn::Cw) => 4,
        (Rot::Left, Turn::Ccw) => 5,
        (Rot::Left, Turn::Cw) => 6,
        (Rot::Spawn, Turn::Ccw) => 7,
        // (a half turn has a table of its own and never asks for a row)
        (_, Turn::Half) => 0,
    }
}

/// The offsets a turn of `piece` from `from` tries, in order; the first is always (0, 0).
/// Standard: 5 for a quarter turn, 7 for a half turn. None: (0, 0) alone. O: (0, 0) alone.
pub fn kick_offsets(kicks: Kicks, piece: Piece, from: Rot, turn: Turn) -> &'static [(i8, i8)] {
    match (kicks, piece, turn) {
        (Kicks::None, _, _) | (_, Piece::O, _) => &IN_PLACE,
        (Kicks::Standard, _, Turn::Half) => &HALF,
        (Kicks::Standard, Piece::I, _) => &I[quarter_row(from, turn)],
        (Kicks::Standard, _, _) => &JLSTZ[quarter_row(from, turn)],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_and_first_offset() {
        for p in Piece::ALL {
            for r in [Rot::Spawn, Rot::Right, Rot::Half, Rot::Left] {
                for t in [Turn::Cw, Turn::Ccw, Turn::Half] {
                    let k = kick_offsets(Kicks::Standard, p, r, t);
                    let want = match (p, t) {
                        (Piece::O, _) => 1,
                        (_, Turn::Half) => 7,
                        _ => 5,
                    };
                    assert_eq!(k.len(), want);
                    assert_eq!(k[0], (0, 0));
                    assert_eq!(kick_offsets(Kicks::None, p, r, t), &[(0, 0)]);
                }
            }
        }
    }
}
