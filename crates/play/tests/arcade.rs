//! The Arcade style's turns (DESIGN.md 6.3) against their model, tools/arcade-model/arcade_model.py.

use game_core::{Active, Board, Cell, Piece, Rot, Rules, Turn};

const TURNS: &str = include_str!("vectors/arcade/turns.txt");

fn piece(letter: &str) -> Piece {
    *Piece::ALL.iter().find(|p| letter.starts_with(p.letter())).expect("a piece's letter")
}

/// A board from its rows' hex, the bottom one first.
fn board(rows: &str) -> Board {
    let mut b = Board::new();
    for (y, row) in rows.split('.').enumerate() {
        let row = u16::from_str_radix(row, 16).unwrap();
        for x in (0..10u8).filter(|x| row >> x & 1 == 1) {
            b.set(x, y as u8, Cell::of(Piece::O));
        }
    }
    b
}

/// The model's piece: its state counts right turns from the one it enters in, its box stands still as it turns.
fn placed(p: Piece, state: usize, x: i8, y: i8) -> Active {
    use Rot::*;
    let rot = match p {
        Piece::T | Piece::J | Piece::L => [Half, Left, Spawn, Right],
        Piece::S => [Half, Left, Half, Left],
        Piece::Z => [Half, Right, Half, Right],
        Piece::I => [Spawn, Right, Spawn, Right],
        Piece::O => [Spawn; 4],
    }[state];
    let lower = matches!(p, Piece::T | Piece::J | Piece::L) && rot == Spawn;
    Active { piece: p, rot, x, y: y - lower as i8 }
}

#[test]
fn every_turn_is_the_models() {
    let rules = Rules { visible_rows: 24, arcade: true, ..Rules::default() };
    let mut turns = 0;
    for line in TURNS.lines().filter(|l| !l.starts_with('#')) {
        let words: Vec<&str> = line.split(' ').collect();
        let [p, state, x, y, way, on, "=", ref end @ ..] = words[..] else { panic!("{line}") };
        let place = |state: &str, x: &str, y: &str| {
            placed(piece(p), state.parse().unwrap(), x.parse().unwrap(), y.parse().unwrap())
        };
        let turn = if way == "r" { Turn::Cw } else { Turn::Ccw };
        let want = match *end {
            [s, x, y] => Some(place(s, x, y)),
            _ => None,
        };
        let got = rules.turned(&board(on), place(state, x, y), turn).map(|(a, _)| a);
        assert_eq!(got, want, "{line}");
        turns += 1;
    }
    assert_eq!(turns, 4_000);
}
