//! The Arcade style's game (DESIGN.md 6.3): its pieces as they enter, its drop key, and the rest a Standard game's. Its
//! turns are held to the model in game-play's tests/arcade.rs, and whole runs to the Standard style's in
//! tests/arcade_runs.rs there.

mod common;

use common::*;
use game_core::{
    Board, Command, Dir, Event, Game, Gravity, HeldInput, Kicks, Micros, MoveResets, Phase, Piece, Rot, Rules,
    SoftDrop, Spin, Timing, Turn, MS, SECOND,
};

fn rules() -> Rules {
    Rules { arcade: true, ..std_rules() }
}

fn timing(gravity: Gravity) -> Timing {
    Timing { gravity, ..Timing::default() }
}

/// A game on `b` that deals `first`, its first piece in play.
fn started(rules: Rules, timing: Timing, first: &[Piece], b: Board, log: &mut Log) -> Game {
    let mut g = Game::with_board(rules, timing, seed_for(rules.randomizer, first), 0, b);
    g.advance(0, log);
    assert_eq!(g.phase(), Phase::Falling);
    g
}

const DOWN: Command = Command::Drop(true);
const UP: Command = Command::Drop(false);

/// The rows the piece in play fell, by each `Fell` of the log.
fn falls(log: &Log) -> Vec<(u8, bool)> {
    let fell = |e: &Event| if let Event::Fell { rows, soft } = *e { Some((rows, soft)) } else { None };
    log.0.iter().filter_map(fell).collect()
}

#[test]
fn a_piece_enters_where_a_standard_one_does_in_its_own_state() {
    for v in [22, 24] {
        let (arcade, standard) =
            (Rules { visible_rows: v, ..rules() }, Rules { visible_rows: v, arcade: false, ..rules() });
        for p in Piece::ALL {
            assert_eq!(arcade.entry_place(p), standard.entry_place(p), "{p:?}");
            let mut log = Log::default();
            let g = started(arcade, timing(Gravity::None), &[p], Board::new(), &mut log);
            // (after the row it drops as it enters: the I and the O as in Standard, the others with their flat side up
            // in the top two rows)
            let v = v as i8;
            let want = match p {
                Piece::O => at(p, Rot::Spawn, 4, v - 1),
                Piece::I => at(p, Rot::Spawn, 3, v - 3),
                _ => at(p, Rot::Half, 3, v - 2),
            };
            assert_eq!(g.active(), Some(want));
            let rows: Vec<i8> = want.cells().iter().map(|c| c.1).collect();
            assert_eq!(rows.iter().max(), Some(&if p == Piece::O { v } else { v - 1 }), "{p:?}: its top row");
        }
    }
}

#[test]
fn the_drop_key_takes_a_piece_down_and_keeps_it_there() {
    // (the O on a ledge three rows up, a pit two rows down beside it, then the floor)
    let b = || board(&["...####...", "...####...", "...#######", "...#######"]);
    let mut log = Log::default();
    let mut g = started(rules(), timing(Gravity::Every(SECOND)), &[Piece::O], b(), &mut log);
    log.take();
    assert!(g.command(100 * MS, DOWN, &mut log));
    assert_eq!((g.active(), g.lock_due()), (Some(at(Piece::O, Rot::Spawn, 4, 4)), Some(600 * MS)));
    assert_eq!((falls(&log), g.phase()), (vec![(17, true)], Phase::Falling), "at rest, not locked");
    // Pressed again at rest it does nothing, and gives no time back.
    g.command(200 * MS, UP, &mut log);
    g.command(200 * MS, DOWN, &mut log);
    assert_eq!((g.lock_due(), falls(&log).len()), (Some(600 * MS), 1));
    // Held, the piece falls to rest again off the ledge, with the lock delay a fall gives; let go, it hangs there.
    let off = |g: &mut Game, log: &mut Log| {
        g.command(300 * MS, Command::Shift(Dir::Right), log);
        g.command(300 * MS, Command::Shift(Dir::Right), log);
        g.command(300 * MS, Command::Shift(Dir::Right), log)
    };
    let mut let_go = g.clone();
    assert!(off(&mut g, &mut log));
    assert_eq!((g.active(), g.lock_due()), (Some(at(Piece::O, Rot::Spawn, 7, 2)), Some(800 * MS)));
    let_go.command(250 * MS, UP, &mut ());
    off(&mut let_go, &mut Log::default());
    assert_eq!((let_go.active(), let_go.lock_due()), (Some(at(Piece::O, Rot::Spawn, 7, 4)), None));
    // Sent to the wall with the key held, it drops into the first pit in its way, as at the fastest soft drop.
    let mut g = started(rules(), timing(Gravity::None), &[Piece::O], board(&["#..#######"]), &mut log);
    g.command(0, DOWN, &mut log);
    g.command(0, Command::ShiftToWall(Dir::Left), &mut log);
    assert_eq!(g.active(), Some(at(Piece::O, Rot::Spawn, 1, 0)));
    // The lock is the lock delay's.
    log.take();
    g.advance(500 * MS - 1, &mut log);
    assert!(log.locks().is_empty());
    g.advance(500 * MS, &mut log);
    assert_eq!(log.locks().len(), 1);
}

/// A key held from before a lock, or from before a hold of the piece in play, does nothing until it is pressed again.
/// One pressed in the wait for a piece works as it enters, with an initial hold too.
#[test]
fn a_lock_and_a_hold_end_the_drop_keys_work() {
    for wait in [0, 200 * MS] {
        let t = Timing { entry_delay: wait, ..timing(Gravity::None) };
        let mut log = Log::default();
        let mut g = started(rules(), t, &[Piece::O, Piece::I, Piece::T], Board::new(), &mut log);
        g.command(0, DOWN, &mut log);
        g.advance(500 * MS + wait, &mut log);
        let entered = at(Piece::I, Rot::Spawn, 3, 19);
        assert_eq!((g.pieces(), g.active()), (1, Some(entered)));
        // (moved, it stays in the air; pressed again it goes down)
        g.command(SECOND, Command::Shift(Dir::Left), &mut log);
        assert_eq!(g.active(), Some(entered.moved(-1, 0)));
        g.command(SECOND, UP, &mut log);
        g.command(SECOND, DOWN, &mut log);
        assert!(g.grounded());
        g.command(SECOND, Command::Hold, &mut log);
        assert_eq!(g.active(), Some(at(Piece::T, Rot::Half, 3, 20)), "out of the queue, in the air");
    }
    let t = Timing { entry_delay: 200 * MS, ..timing(Gravity::None) };
    for initial_hold in [false, true] {
        let mut log = Log::default();
        let r = Rules { initial_hold, ..rules() };
        let mut g = started(r, t, &[Piece::O, Piece::I, Piece::T], Board::new(), &mut log);
        g.command(0, Command::HardDrop, &mut log);
        g.set_held_input(HeldInput { turn: None, hold: true });
        g.command(100 * MS, DOWN, &mut log);
        assert_eq!(g.phase(), Phase::Entry);
        g.advance(200 * MS, &mut log);
        assert_eq!(g.active().map(|a| a.piece), Some(if initial_hold { Piece::T } else { Piece::I }));
        assert!(g.grounded() && g.lock_due() == Some(700 * MS));
    }
}

#[test]
fn rows_the_drop_key_takes_are_soft_drop_rows() {
    let rows = |gravity, soft: Option<Micros>, drop: Micros| {
        let mut log = Log::default();
        let mut g = started(rules(), timing(gravity), &[Piece::O], Board::new(), &mut log);
        if let Some(t) = soft {
            g.command(t, Command::SoftDrop(Some(SoftDrop::Factor(20))), &mut log);
        }
        g.command(drop, DOWN, &mut log);
        g.advance(drop + SECOND, &mut log);
        (log.locks()[0].soft_rows, log.locks()[0].hard_rows)
    };
    assert_eq!(rows(Gravity::Every(SECOND), None, 0), (21, 0));
    assert_eq!(rows(Gravity::Every(SECOND), None, 3 * SECOND), (18, 0), "three by gravity");
    assert_eq!(rows(Gravity::Every(SECOND), Some(0), 150 * MS), (21, 0), "three by soft drop");
    assert_eq!(rows(Gravity::Instant, None, 0), (0, 0), "gravity had it down");
}

/// Every state of a T stands on the same row, so turning it on the floor is a move and no fall: the lock delay's resets
/// run out as they do in Standard.
#[test]
fn turning_on_the_floor_gives_no_resets_back() {
    // (an I that lies on the floor has no room to turn)
    for p in [Piece::T, Piece::J, Piece::L, Piece::S, Piece::Z] {
        for turn in [Turn::Cw, Turn::Ccw] {
            for n in [0, 3, 15] {
                let mut log = Log::default();
                let t = Timing { move_resets: MoveResets::Limit(n), ..timing(Gravity::None) };
                let mut g = started(rules(), t, &[p], Board::new(), &mut log);
                g.command(0, DOWN, &mut log);
                let mut t = 0;
                while log.locks().is_empty() {
                    t += 100 * MS;
                    g.command(t, Command::Rotate(turn), &mut log);
                }
                assert_eq!(log.locks()[0].at, (n as Micros * 100 + 500) * MS, "{p:?} {turn:?}, {n} resets");
            }
        }
    }
}

#[test]
fn a_turn_in_place_can_twist_a_t() {
    let locked = |b: Board, commands: &[Command]| {
        let mut log = Log::default();
        let mut g = started(rules(), timing(Gravity::None), &[Piece::T], b, &mut log);
        for &c in commands {
            g.command(0, c, &mut log);
        }
        assert!(g.command(0, Command::Lock, &mut log));
        (log.locks()[0].spin, log.locks()[0].lines)
    };
    let (cw, ccw) = (Command::Rotate(Turn::Cw), Command::Rotate(Turn::Ccw));
    // Down the well standing, then turned under the block on the left.
    let slot = || board(&["####..####", "###...####", "####.#####"]);
    assert_eq!(locked(slot(), &[ccw, DOWN, cw]), (Spin::Full, 2));
    // On its back its box is a row under the floor, and its corners with it.
    let b = || board(&[".....#....", ".........."]);
    assert_eq!(locked(b(), &[cw, DOWN, cw]), (Spin::Mini, 0));
    // (a row fallen since the turn makes it none)
    assert_eq!(locked(b(), &[cw, cw, DOWN]).0, Spin::None);
}

#[test]
fn the_style_sets_its_turns_and_no_more() {
    let odd = Rules {
        kicks: Kicks::None,
        half_turns: true,
        initial_rotation: false,
        initial_hold: true,
        enter_above: false,
        whole_lock_out: false,
        ..rules()
    };
    let g = Game::new(odd, timing(Gravity::None), 1, 0);
    assert_eq!(*g.rules(), Rules { half_turns: false, initial_rotation: false, initial_hold: true, ..rules() });
    // (a half turn is the caller's to make: another left turn)
    assert_eq!(g.rules().turned(g.board(), at(Piece::T, Rot::Half, 3, 10), Turn::Half), None);
}

#[test]
fn an_arcade_snapshot_is_no_other_games() {
    let mut log = Log::default();
    let mut g = started(rules(), timing(Gravity::Every(SECOND)), &[Piece::T], Board::new(), &mut log);
    g.command(20 * MS, DOWN, &mut log);
    let mut buf = [0u8; Game::SNAPSHOT_MAX];
    let n = g.encode(&mut buf);
    let good = buf[..n].to_vec();
    assert_eq!(Game::decode(&good).as_ref(), Some(&g));
    assert_eq!((good[0], good.len(), good[n - 1]), (5, 464, 1), "the drop key works");
    let refused = |what: &str, change: &dyn Fn(&mut Vec<u8>)| {
        let mut b = good.clone();
        change(&mut b);
        assert!(Game::decode(&b).is_none(), "{what} was accepted");
    };
    let (kicks, half_turns) = (2, 3);
    refused("a Standard game's version", &|b| b[0] = 4);
    refused("a Standard game's bytes", &|b| b.truncate(n - 1));
    refused("no kicks", &|b| b[kicks] = 1);
    refused("half turns", &|b| b[half_turns] = 1);
    refused("a drop key flag 2", &|b| b[n - 1] = 2);
    // (engine 8's: the next frame, eight bytes, and the frames of rest, two)
    refused("engine 8's", &|b| b.extend([0; 9]));
}
