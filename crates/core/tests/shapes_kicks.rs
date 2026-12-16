//! Shapes, rotations, entry places, kick tables, and kicks against the walls and the floor (DESIGN.md 5.2, 5.3).

mod common;

use common::*;
use game_core::{
    kick_offsets, Board, Command, Dir, Event, Kicks, Piece, Rot, Rules, SoftDrop, Turn, VISIBLE_DEFAULT, VISIBLE_MAX,
    VISIBLE_MIN,
};

/// DESIGN.md 5.2's table, written out again here so the const table in the crate is checked against it.
const TABLE: [ShapeRow; 7] = [
    (Piece::I, 4, [(0, 2), (1, 2), (2, 2), (3, 2)]),
    (Piece::O, 2, [(0, 0), (1, 0), (0, 1), (1, 1)]),
    (Piece::T, 3, [(1, 2), (0, 1), (1, 1), (2, 1)]),
    (Piece::S, 3, [(1, 2), (2, 2), (0, 1), (1, 1)]),
    (Piece::Z, 3, [(0, 2), (1, 2), (1, 1), (2, 1)]),
    (Piece::J, 3, [(0, 2), (0, 1), (1, 1), (2, 1)]),
    (Piece::L, 3, [(2, 2), (0, 1), (1, 1), (2, 1)]),
];

/// A table row: a piece, its box and its cells at Spawn.
type ShapeRow = (Piece, i8, [(i8, i8); 4]);
/// A kick row: from, to, the offsets.
type KickRow = (Rot, Rot, [(i8, i8); 5]);

const ROTS: [Rot; 4] = [Rot::Spawn, Rot::Right, Rot::Half, Rot::Left];

fn sorted(mut c: [(i8, i8); 4]) -> [(i8, i8); 4] {
    c.sort();
    c
}

#[test]
fn every_rotation_is_the_table_turned() {
    for (piece, n, spawn) in TABLE {
        assert_eq!(piece.box_size(), n);
        let mut cells = spawn;
        for rot in ROTS {
            let want = if piece == Piece::O { spawn } else { cells };
            assert_eq!(sorted(piece.cells(rot)), sorted(want), "{piece:?} at {rot:?}");
            // (a cell turned right: (x, y) becomes (y, N - 1 - x))
            cells = cells.map(|(x, y)| (y, n - 1 - x));
            for &(x, y) in &piece.cells(rot) {
                assert!((0..n).contains(&x) && (0..n).contains(&y), "{piece:?} {rot:?} leaves its box");
            }
        }
    }
}

#[test]
fn turns_and_indices() {
    for (i, rot) in ROTS.into_iter().enumerate() {
        assert_eq!(rot.index(), i);
        assert_eq!(Rot::from_index(i as u8), Some(rot));
        assert_eq!(rot.turned(Turn::Cw).turned(Turn::Ccw), rot);
        assert_eq!(rot.turned(Turn::Half).turned(Turn::Half), rot);
        assert_eq!(rot.turned(Turn::Cw).turned(Turn::Cw), rot.turned(Turn::Half));
    }
    assert_eq!(Rot::from_index(4), None);
    assert_eq!(Rot::Spawn.turned(Turn::Cw), Rot::Right);
    assert_eq!(Rot::Spawn.turned(Turn::Ccw), Rot::Left);
    let letters: String = Piece::ALL.iter().map(|p| p.letter()).collect();
    assert_eq!(letters, "IOTSZJL");
    assert_eq!((Dir::Left.dx(), Dir::Right.dx()), (-1, 1));
}

/// The old rule's entry place (`Rules::enter_above` off, engine 2): entering above is `spawn_above`, two rows
/// higher, and the game drops it a row when it can (`pieces.rs`).
#[test]
fn every_piece_enters_in_the_top_two_visible_rows() {
    for v in VISIBLE_MIN..=VISIBLE_MAX {
        for p in Piece::ALL {
            let a = at(p, Rot::Spawn, p.spawn(v).0, p.spawn(v).1);
            let rows: Vec<i8> = a.cells().iter().map(|c| c.1).collect();
            assert!(rows.iter().all(|&y| y == v as i8 - 1 || y == v as i8 - 2), "{p:?} at {v} rows: {rows:?}");
            let cols: Vec<i8> = a.cells().iter().map(|c| c.0).collect();
            // (centred: the 3-wide pieces in columns 3 to 5, the I in 3 to 6, the O in 4 and 5)
            assert!(cols.iter().all(|&x| (3..=6).contains(&x)), "{p:?}: {cols:?}");
            assert!(Board::new().fits(&a));
        }
        // (the boxes' tops meet the top visible row: the I lies in the row of the T's flat side, one under the top)
        let (x, y) = Piece::I.spawn(v);
        assert!(at(Piece::I, Rot::Spawn, x, y).cells().iter().all(|c| c.1 == v as i8 - 2));
        let (tx, ty) = Piece::T.spawn(v);
        let t_flat = at(Piece::T, Rot::Spawn, tx, ty).cells().iter().map(|c| c.1).min();
        assert_eq!(t_flat, Some(v as i8 - 2));
        for p in Piece::ALL {
            let n = p.box_size();
            assert_eq!(p.spawn(v).1 + n, v as i8, "{p:?}: the box's top is the top visible row");
        }
    }
    assert_eq!(Piece::T.spawn(VISIBLE_DEFAULT), (3, 19));
    assert_eq!(Piece::O.spawn(VISIBLE_DEFAULT), (4, 20));
}

/// DESIGN.md 5.2's kick tables, row by row: from, to, offsets.
const JLSTZ: [KickRow; 8] = [
    (Rot::Spawn, Rot::Right, [(0, 0), (-1, 0), (-1, 1), (0, -2), (-1, -2)]),
    (Rot::Right, Rot::Spawn, [(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)]),
    (Rot::Right, Rot::Half, [(0, 0), (1, 0), (1, -1), (0, 2), (1, 2)]),
    (Rot::Half, Rot::Right, [(0, 0), (-1, 0), (-1, 1), (0, -2), (-1, -2)]),
    (Rot::Half, Rot::Left, [(0, 0), (1, 0), (1, 1), (0, -2), (1, -2)]),
    (Rot::Left, Rot::Half, [(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)]),
    (Rot::Left, Rot::Spawn, [(0, 0), (-1, 0), (-1, -1), (0, 2), (-1, 2)]),
    (Rot::Spawn, Rot::Left, [(0, 0), (1, 0), (1, 1), (0, -2), (1, -2)]),
];

const I_KICKS: [KickRow; 8] = [
    (Rot::Spawn, Rot::Right, [(0, 0), (-2, 0), (1, 0), (-2, -1), (1, 2)]),
    (Rot::Right, Rot::Spawn, [(0, 0), (2, 0), (-1, 0), (2, 1), (-1, -2)]),
    (Rot::Right, Rot::Half, [(0, 0), (-1, 0), (2, 0), (-1, 2), (2, -1)]),
    (Rot::Half, Rot::Right, [(0, 0), (1, 0), (-2, 0), (1, -2), (-2, 1)]),
    (Rot::Half, Rot::Left, [(0, 0), (2, 0), (-1, 0), (2, 1), (-1, -2)]),
    (Rot::Left, Rot::Half, [(0, 0), (-2, 0), (1, 0), (-2, -1), (1, 2)]),
    (Rot::Left, Rot::Spawn, [(0, 0), (1, 0), (-2, 0), (1, -2), (-2, 1)]),
    (Rot::Spawn, Rot::Left, [(0, 0), (-1, 0), (2, 0), (-1, 2), (2, -1)]),
];

const HALF: [(i8, i8); 7] = [(0, 0), (0, 1), (1, 0), (-1, 0), (1, 1), (-1, 1), (0, -1)];

/// The quarter turn that goes from `from` to `to`.
fn turn_between(from: Rot, to: Rot) -> Turn {
    if from.turned(Turn::Cw) == to {
        Turn::Cw
    } else {
        assert_eq!(from.turned(Turn::Ccw), to);
        Turn::Ccw
    }
}

#[test]
fn every_kick_row_is_the_table() {
    for p in [Piece::J, Piece::L, Piece::S, Piece::T, Piece::Z] {
        for (from, to, row) in JLSTZ {
            assert_eq!(kick_offsets(Kicks::Standard, p, from, turn_between(from, to)), &row, "{p:?} {from:?}->{to:?}");
        }
    }
    for (from, to, row) in I_KICKS {
        assert_eq!(kick_offsets(Kicks::Standard, Piece::I, from, turn_between(from, to)), &row, "I {from:?}->{to:?}");
    }
    for p in Piece::ALL {
        for from in ROTS {
            let half = kick_offsets(Kicks::Standard, p, from, Turn::Half);
            if p == Piece::O {
                assert_eq!(half, &[(0, 0)]);
            } else {
                assert_eq!(half, &HALF, "{p:?} from {from:?}");
            }
            for turn in [Turn::Cw, Turn::Ccw, Turn::Half] {
                assert_eq!(kick_offsets(Kicks::None, p, from, turn), &[(0, 0)]);
            }
        }
        if p == Piece::O {
            for from in ROTS {
                assert_eq!(kick_offsets(Kicks::Standard, p, from, Turn::Cw), &[(0, 0)]);
                assert_eq!(kick_offsets(Kicks::Standard, p, from, Turn::Ccw), &[(0, 0)]);
            }
        }
    }
}

#[test]
fn an_i_against_the_left_wall_kicks_one_column_right() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), still(), &[Piece::I], Board::new(), &mut log);
    assert!(cmd(&mut g, ms(10), Command::Rotate(Turn::Ccw), &mut log));
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Left, 3, 19)));
    assert!(cmd(&mut g, ms(20), Command::ShiftToWall(Dir::Left), &mut log));
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Left, -1, 19)));
    log.take();
    // (lying flat in place would cross the wall; the first kick, one column right, fits)
    assert!(cmd(&mut g, ms(30), Command::Rotate(Turn::Cw), &mut log));
    assert_eq!(log.take(), vec![Event::Rotated { turn: Turn::Cw, kick: 1 }]);
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 0, 19)));
}

#[test]
fn a_t_against_the_right_wall_kicks_one_column_left() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), still(), &[Piece::T], Board::new(), &mut log);
    assert!(cmd(&mut g, ms(10), Command::Rotate(Turn::Ccw), &mut log));
    assert!(cmd(&mut g, ms(20), Command::ShiftToWall(Dir::Right), &mut log));
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Left, 8, 20)));
    log.take();
    assert!(cmd(&mut g, ms(30), Command::Rotate(Turn::Cw), &mut log));
    assert_eq!(log.take(), vec![Event::Rotated { turn: Turn::Cw, kick: 1 }]);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 7, 20)));

    // Without kicks the same turn has nowhere to go.
    let rules = Rules { kicks: Kicks::None, ..Rules::default() };
    let mut g = game(rules, still(), &[Piece::T], Board::new(), &mut log);
    cmd(&mut g, ms(10), Command::Rotate(Turn::Ccw), &mut log);
    cmd(&mut g, ms(20), Command::ShiftToWall(Dir::Right), &mut log);
    log.take();
    assert!(!cmd(&mut g, ms(30), Command::Rotate(Turn::Cw), &mut log));
    assert!(log.take().is_empty());
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Left, 8, 20)));
}

#[test]
fn a_t_on_the_floor_kicks_up_a_row() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), still(), &[Piece::T], Board::new(), &mut log);
    assert!(cmd(&mut g, ms(10), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log));
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, -1)));
    log.take();
    // (in place and one column left both reach below the floor; the next kick, left and up, fits)
    assert!(cmd(&mut g, ms(20), Command::Rotate(Turn::Cw), &mut log));
    assert_eq!(log.take()[0], Event::Rotated { turn: Turn::Cw, kick: 2 });
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Right, 2, 0)));
}

#[test]
fn an_i_on_the_floor_needs_the_last_kick() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), still(), &[Piece::I], Board::new(), &mut log);
    cmd(&mut g, ms(10), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 3, -2)));
    log.take();
    assert!(cmd(&mut g, ms(20), Command::Rotate(Turn::Cw), &mut log));
    assert_eq!(log.take()[0], Event::Rotated { turn: Turn::Cw, kick: 4 });
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Right, 4, 0)));
}

#[test]
fn a_turn_with_no_kick_that_fits_is_refused() {
    let mut log = Log::default();
    // (a one-row tunnel under a roof, open on the right: an I slides in and lies there)
    let b = board(&["..........", "######....", "..........", "##########"]);
    let mut g = game(Rules::default(), still(), &[Piece::I], b, &mut log);
    cmd(&mut g, ms(1), Command::ShiftToWall(Dir::Right), &mut log);
    cmd(&mut g, ms(2), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
    assert!(cmd(&mut g, ms(3), Command::ShiftToWall(Dir::Left), &mut log));
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 0, -1)));
    log.take();
    // (standing up crosses the floor or the roof in place and at every kick)
    for turn in [Turn::Cw, Turn::Ccw] {
        assert!(!cmd(&mut g, ms(4), Command::Rotate(turn), &mut log), "{turn:?}");
    }
    assert!(log.take().is_empty());
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 0, -1)));
}

#[test]
fn half_turns_in_the_air_on_the_floor_and_when_off() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), still(), &[Piece::T], Board::new(), &mut log);
    log.take();
    assert!(cmd(&mut g, ms(10), Command::Rotate(Turn::Half), &mut log));
    assert_eq!(log.take(), vec![Event::Rotated { turn: Turn::Half, kick: 0 }]);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Half, 3, 20)));
    assert!(cmd(&mut g, ms(20), Command::Rotate(Turn::Half), &mut log));
    cmd(&mut g, ms(30), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, -1)));
    log.take();
    // (pointing down on the floor would reach below it: the first half-turn kick lifts it a row)
    assert!(cmd(&mut g, ms(40), Command::Rotate(Turn::Half), &mut log));
    assert_eq!(log.take()[0], Event::Rotated { turn: Turn::Half, kick: 1 });
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Half, 3, 0)));

    let rules = Rules { half_turns: false, ..Rules::default() };
    let mut g = game(rules, still(), &[Piece::T], Board::new(), &mut log);
    log.take();
    assert!(!cmd(&mut g, ms(10), Command::Rotate(Turn::Half), &mut log));
    assert!(log.take().is_empty());
    assert_eq!(g.active().unwrap().rot, Rot::Spawn);
}

#[test]
fn the_o_turns_in_place() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), still(), &[Piece::O], Board::new(), &mut log);
    let cells = sorted(g.active().unwrap().cells());
    log.take();
    for (i, turn) in [Turn::Cw, Turn::Half, Turn::Ccw].into_iter().enumerate() {
        assert!(cmd(&mut g, ms(10 * (i as u64 + 1)), Command::Rotate(turn), &mut log));
        assert_eq!(sorted(g.active().unwrap().cells()), cells);
    }
    assert_eq!(
        log.take(),
        vec![
            Event::Rotated { turn: Turn::Cw, kick: 0 },
            Event::Rotated { turn: Turn::Half, kick: 0 },
            Event::Rotated { turn: Turn::Ccw, kick: 0 },
        ]
    );
}

#[test]
fn shifts_stop_at_the_walls() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), still(), &[Piece::T], Board::new(), &mut log);
    log.take();
    assert!(cmd(&mut g, ms(1), Command::Shift(Dir::Left), &mut log));
    assert!(cmd(&mut g, ms(2), Command::ShiftToWall(Dir::Left), &mut log));
    assert_eq!(
        log.take(),
        vec![Event::Shifted { dir: Dir::Left, columns: 1 }, Event::Shifted { dir: Dir::Left, columns: 2 }]
    );
    assert!(!cmd(&mut g, ms(3), Command::Shift(Dir::Left), &mut log));
    assert!(!cmd(&mut g, ms(4), Command::ShiftToWall(Dir::Left), &mut log));
    assert!(log.take().is_empty());
    assert!(cmd(&mut g, ms(5), Command::ShiftToWall(Dir::Right), &mut log));
    assert_eq!(log.take(), vec![Event::Shifted { dir: Dir::Right, columns: 7 }]);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 7, 20)));
}

#[test]
fn shifts_stop_at_the_stack() {
    let mut log = Log::default();
    let b = board(&["#.........", "#.........", "#........#"]);
    let mut g = game(Rules::default(), still(), &[Piece::I], b, &mut log);
    cmd(&mut g, ms(1), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
    // (the I lies on row 0, between the garbage at both ends)
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 3, -2)));
    assert!(cmd(&mut g, ms(2), Command::ShiftToWall(Dir::Left), &mut log));
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 1, -2)));
    assert!(cmd(&mut g, ms(3), Command::ShiftToWall(Dir::Right), &mut log));
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 5, -2)));
}
