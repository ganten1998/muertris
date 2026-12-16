//! Gravity, soft drop, landing and the lock delay with its resets (DESIGN.md 5.2, 5.3).

mod common;

use common::*;
use game_core::{
    Board, Command, Dir, Event, Gravity, MoveResets, Phase, Piece, Rot, Rules, SoftDrop, Timing, Turn, SECOND,
};

fn every(iv: u64) -> Timing {
    Timing { gravity: Gravity::Every(iv), ..Timing::default() }
}

#[test]
fn gravity_rows_fall_exactly_on_time() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), every(ms(250)), &[Piece::T], Board::new(), &mut log);
    log.take();
    assert_eq!(g.next_deadline(), Some(ms(250)));
    g.advance(ms(250) - 1, &mut log);
    assert_eq!(g.active().unwrap().y, 20);
    assert!(log.0.is_empty());
    g.advance(ms(250), &mut log);
    assert_eq!(g.active().unwrap().y, 19);
    assert_eq!(log.take(), vec![Event::Fell { rows: 1, soft: false }]);
    // (one long advance still lets each row fall at its own moment)
    g.advance(ms(2_500) + 7, &mut log);
    assert_eq!(g.active().unwrap().y, 10);
    assert_eq!(log.take(), vec![Event::Fell { rows: 1, soft: false }; 9]);
    assert_eq!(g.next_deadline(), Some(ms(2_750)));
    assert_eq!(g.now(), ms(2_500) + 7);
}

#[test]
fn a_long_advance_lands_and_locks_at_the_right_moments() {
    // Twenty-one rows of 250 ms put the T on the floor at 5.25 s (it enters with its flat side in row 21); the
    // lock follows 500 ms later, whatever the steps.
    let run = |step: u64| {
        let mut log = Log::default();
        let mut g = game(Rules::default(), every(ms(250)), &[Piece::T], Board::new(), &mut log);
        let mut t = 0;
        while t < ms(6_000) {
            t = (t + step).min(ms(6_000));
            g.advance(t, &mut log);
        }
        (log.0, g.digest())
    };
    let (events, digest) = run(ms(6_000));
    let report = events.iter().find_map(|e| if let Event::Locked(r) = e { Some(*r) } else { None }).unwrap();
    assert_eq!(report.at, ms(5_750));
    assert_eq!((report.soft_rows, report.hard_rows), (0, 0));
    let landed = events.iter().position(|e| *e == Event::Landed).unwrap();
    assert_eq!(events[..landed].iter().filter(|e| matches!(e, Event::Fell { .. })).count(), 21);
    for step in [1, 7, ms(1), ms(33), ms(250), ms(999)] {
        assert_eq!(run(step), (events.clone(), digest), "step {step}");
    }
}

#[test]
fn soft_drop_never_delays_a_row_due_sooner() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), every(SECOND), &[Piece::T], Board::new(), &mut log);
    log.take();
    // Factor 20 of one second is 50 ms: on at 300 ms, the next row comes at 350 ms, not at 1 s.
    assert!(cmd(&mut g, ms(300), Command::SoftDrop(Some(SoftDrop::Factor(20))), &mut log));
    assert_eq!(g.next_deadline(), Some(ms(350)));
    g.advance(ms(349), &mut log);
    assert!(log.0.is_empty());
    g.advance(ms(400), &mut log);
    assert_eq!(log.take(), vec![Event::Fell { rows: 1, soft: true }; 2]);
    // Off at 420 ms: the row due at 450 ms still comes then (the slower speed would put it at 1.42 s).
    assert!(cmd(&mut g, ms(420), Command::SoftDrop(None), &mut log));
    assert_eq!(g.next_deadline(), Some(ms(450)));
    g.advance(ms(450), &mut log);
    assert_eq!(log.take(), vec![Event::Fell { rows: 1, soft: false }]);
    assert_eq!(g.next_deadline(), Some(ms(1_450)));
    // (the same soft drop again changes nothing)
    assert!(!cmd(&mut g, ms(500), Command::SoftDrop(None), &mut log));
}

#[test]
fn soft_drop_factor_divides_the_gravity_and_without_gravity_a_second() {
    for (gravity, factor, want) in [
        (Gravity::Every(SECOND), 20, ms(50)),
        (Gravity::Every(ms(100)), 3, 33_333),
        (Gravity::Every(ms(100)), 40, 2_500),
        (Gravity::Every(3), 40, 1),
        (Gravity::None, 10, ms(100)),
        (Gravity::None, 1, SECOND),
    ] {
        let mut log = Log::default();
        let timing = Timing { gravity, ..Timing::default() };
        let mut g = game(Rules::default(), timing, &[Piece::L], Board::new(), &mut log);
        let t0 = 0;
        cmd(&mut g, t0, Command::SoftDrop(Some(SoftDrop::Factor(factor))), &mut log);
        let first = g.next_deadline().unwrap();
        g.advance(first, &mut log);
        assert_eq!(g.next_deadline().unwrap() - first, want, "{gravity:?} x{factor}");
    }
    // Without gravity and without soft drop, nothing is due.
    let mut log = Log::default();
    let timing = Timing { gravity: Gravity::None, ..Timing::default() };
    let g = game(Rules::default(), timing, &[Piece::L], Board::new(), &mut log);
    assert_eq!(g.next_deadline(), None);
}

#[test]
fn soft_drop_counts_its_rows_and_instant_takes_the_piece_down_at_once() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), still(), &[Piece::T, Piece::O], Board::new(), &mut log);
    log.take();
    cmd(&mut g, ms(10), Command::SoftDrop(Some(SoftDrop::Factor(10))), &mut log);
    g.advance(ms(310), &mut log);
    assert_eq!(log.take(), vec![Event::Fell { rows: 1, soft: true }; 3]);
    assert!(cmd(&mut g, ms(320), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log));
    assert_eq!(log.take(), vec![Event::Fell { rows: 18, soft: true }, Event::Landed]);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, -1)));
    // (on the floor it does not lock: the lock delay runs)
    assert_eq!(g.phase(), Phase::Falling);
    assert_eq!(g.lock_due(), Some(ms(820)));
    g.advance(ms(820), &mut log);
    let r = log.locks()[0];
    assert_eq!((r.soft_rows, r.hard_rows, r.at), (21, 0, ms(820)));
}

#[test]
fn a_soft_drop_held_through_the_entry_delay_works_on_the_next_piece() {
    let mut log = Log::default();
    let timing = Timing { entry_delay: ms(200), ..still() };
    let mut g = game(Rules::default(), timing, &[Piece::T, Piece::I], Board::new(), &mut log);
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    assert_eq!(g.phase(), Phase::Entry);
    // (soft drop goes on while no piece is in play)
    assert!(cmd(&mut g, ms(50), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log));
    log.take();
    g.advance(ms(210), &mut log);
    assert_eq!(
        log.take(),
        vec![
            Event::Spawned { piece: Piece::I, from_hold: false, initial_turn: None },
            Event::Fell { rows: 19, soft: true },
            Event::Landed
        ]
    );
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 3, 0)));
}

#[test]
fn hard_drop_counts_its_rows_and_locks_at_once() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), still(), &[Piece::J, Piece::S], Board::new(), &mut log);
    cmd(&mut g, ms(10), Command::SoftDrop(Some(SoftDrop::Factor(40))), &mut log);
    g.advance(ms(10) + 2 * 25_000, &mut log);
    log.take();
    assert!(cmd(&mut g, ms(70), Command::HardDrop, &mut log));
    let events = log.take();
    let r = match events[0] {
        Event::Locked(r) => r,
        e => panic!("{e:?}"),
    };
    assert_eq!((r.piece, r.soft_rows, r.hard_rows, r.at, r.lines), (Piece::J, 2, 19, ms(70), 0));
    assert_eq!(events[1], Event::Spawned { piece: Piece::S, from_hold: false, initial_turn: None });
    assert_eq!(g.pieces(), 1);
}

#[test]
fn instant_gravity_puts_every_piece_on_the_floor_as_it_enters() {
    let mut log = Log::default();
    let timing = Timing { gravity: Gravity::Instant, ..Timing::default() };
    let mut g = game(Rules::default(), timing, &[Piece::T, Piece::Z], Board::new(), &mut log);
    assert_eq!(
        log.take(),
        vec![
            Event::Spawned { piece: Piece::T, from_hold: false, initial_turn: None },
            Event::Fell { rows: 21, soft: false },
            Event::Landed
        ]
    );
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, -1)));
    assert_eq!(g.lock_due(), Some(ms(500)));
    // (a soft drop under the fastest gravity has nothing left to do)
    cmd(&mut g, ms(10), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
    assert!(log.take().is_empty());
}

#[test]
fn instant_gravity_sends_a_piece_to_the_wall_one_column_at_a_time() {
    // At the fastest gravity a piece crossing a well drops into it, so sending it to the wall stops there.
    let mut log = Log::default();
    let timing = Timing { gravity: Gravity::Instant, ..Timing::default() };
    let b = board(&["##..######"]);
    let mut g = game(Rules::default(), timing, &[Piece::O], b.clone(), &mut log);
    assert_eq!(g.active(), Some(at(Piece::O, Rot::Spawn, 4, 1)));
    log.take();
    // (over column 3 it still rests on column 4; over columns 2 and 3 it drops into the well)
    assert!(cmd(&mut g, ms(2), Command::ShiftToWall(Dir::Left), &mut log));
    assert_eq!(log.take(), vec![Event::Shifted { dir: Dir::Left, columns: 2 }, Event::Fell { rows: 1, soft: false }]);
    assert_eq!(g.active(), Some(at(Piece::O, Rot::Spawn, 2, 0)));
    assert!(!cmd(&mut g, ms(3), Command::ShiftToWall(Dir::Left), &mut log));
    // (the drop reached a new lowest row: the lock delay starts again from the move)
    assert_eq!(g.lock_due(), Some(ms(502)));

    // With slower gravity the same command crosses the well to the wall.
    let mut g = game(Rules::default(), still(), &[Piece::O], b, &mut log);
    log.take();
    assert!(cmd(&mut g, ms(2), Command::ShiftToWall(Dir::Left), &mut log));
    assert_eq!(log.take(), vec![Event::Shifted { dir: Dir::Left, columns: 4 }]);
    assert_eq!(g.active(), Some(at(Piece::O, Rot::Spawn, 0, 21)));
}

#[test]
fn set_timing_changes_gravity_at_once_and_the_rest_later() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), every(SECOND), &[Piece::T], Board::new(), &mut log);
    log.take();
    g.set_timing(ms(300), every(ms(100)), &mut log);
    assert_eq!(g.next_deadline(), Some(ms(400)));
    g.set_timing(ms(350), Timing { gravity: Gravity::Instant, lock_delay: ms(200), ..Timing::default() }, &mut log);
    assert_eq!(log.take(), vec![Event::Fell { rows: 21, soft: false }, Event::Landed]);
    assert_eq!(g.lock_due(), Some(ms(550)));
    assert_eq!(g.timing().lock_delay, ms(200));
}

#[test]
fn a_piece_locks_a_lock_delay_after_it_lands() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), every(ms(10)), &[Piece::T], Board::new(), &mut log);
    // (21 rows of 10 ms)
    g.advance(ms(210), &mut log);
    assert!(g.grounded());
    assert_eq!(log.0.last(), Some(&Event::Landed));
    assert_eq!(g.lock_due(), Some(ms(710)));
    assert_eq!(g.next_deadline(), Some(ms(710)));
    g.advance(ms(709), &mut log);
    assert!(log.locks().is_empty());
    g.advance(ms(710), &mut log);
    assert_eq!(log.locks()[0].at, ms(710));
}

#[test]
fn moves_on_the_ground_reset_the_lock_delay_up_to_the_limit() {
    let mut log = Log::default();
    let timing = Timing { move_resets: MoveResets::Limit(3), ..every(ms(10)) };
    let mut g = game(Rules::default(), timing, &[Piece::T], Board::new(), &mut log);
    g.advance(ms(210), &mut log);
    assert_eq!(g.lock_due(), Some(ms(710)));
    cmd(&mut g, ms(300), Command::Shift(Dir::Left), &mut log);
    assert_eq!(g.lock_due(), Some(ms(800)));
    cmd(&mut g, ms(400), Command::Rotate(Turn::Half), &mut log);
    assert_eq!(g.lock_due(), Some(ms(900)));
    cmd(&mut g, ms(500), Command::ShiftToWall(Dir::Right), &mut log);
    assert_eq!(g.lock_due(), Some(ms(1_000)));
    // (the fourth move works but no longer buys time)
    assert!(cmd(&mut g, ms(600), Command::Shift(Dir::Left), &mut log));
    assert_eq!(g.lock_due(), Some(ms(1_000)));
    // (a move that fails costs nothing)
    assert!(!cmd(&mut g, ms(650), Command::ShiftToWall(Dir::Right), &mut log) || g.lock_due() == Some(ms(1_000)));
    g.advance(ms(1_000), &mut log);
    assert_eq!(log.locks()[0].at, ms(1_000));
}

#[test]
fn unlimited_resets_never_run_out() {
    let mut log = Log::default();
    let timing = Timing { move_resets: MoveResets::Unlimited, ..every(ms(10)) };
    let mut g = game(Rules::default(), timing, &[Piece::T], Board::new(), &mut log);
    g.advance(ms(200), &mut log);
    let mut t = ms(200);
    for i in 0..100 {
        t += ms(100);
        let dir = if i % 2 == 0 { Dir::Left } else { Dir::Right };
        assert!(cmd(&mut g, t, Command::Shift(dir), &mut log));
        assert_eq!(g.lock_due(), Some(t + ms(500)));
    }
    assert!(log.locks().is_empty());
}

#[test]
fn reaching_a_lower_row_gives_the_resets_back() {
    let mut log = Log::default();
    let timing = Timing { move_resets: MoveResets::Limit(1), ..every(ms(10)) };
    // (a plateau four rows high under the entry place, open floor to its right)
    let b = board(&["######....", "######....", "######....", "######...."]);
    let mut g = game(Rules::default(), timing, &[Piece::T], b, &mut log);
    g.advance(ms(170), &mut log);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, 3)));
    assert_eq!(g.lock_due(), Some(ms(670)));
    cmd(&mut g, ms(200), Command::Shift(Dir::Left), &mut log);
    assert_eq!(g.lock_due(), Some(ms(700)));
    cmd(&mut g, ms(250), Command::Shift(Dir::Left), &mut log);
    assert_eq!(g.lock_due(), Some(ms(700)), "the one reset is used");
    // Off the plateau: the lock waits, and gravity starts again from the move.
    log.take();
    cmd(&mut g, ms(300), Command::ShiftToWall(Dir::Right), &mut log);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 7, 3)));
    assert_eq!((g.lock_due(), g.next_deadline()), (None, Some(ms(310))));
    g.advance(ms(340), &mut log);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 7, -1)));
    // (four rows lower than it ever was: a fresh lock delay, and the reset is back)
    assert_eq!(g.lock_due(), Some(ms(840)));
    cmd(&mut g, ms(400), Command::Shift(Dir::Left), &mut log);
    assert_eq!(g.lock_due(), Some(ms(900)));
}

#[test]
fn landing_again_with_no_resets_left_locks_at_once() {
    // An I lying on a ledge with open floor under its right end: turning it, only the last kick fits, and that
    // lifts it into the air over the gap. It falls back one row, no lower than it has been.
    let b = board(&["######...."]);
    let run = |limit: MoveResets| {
        let mut log = Log::default();
        let timing = Timing { move_resets: limit, ..every(ms(10)) };
        let mut g = game(Rules::default(), timing, &[Piece::I], b.clone(), &mut log);
        g.advance(ms(200), &mut log);
        assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 3, -1)));
        // (the I enters in row 22, drops to 21 at once and lands after 20 rows)
        assert_eq!(g.lock_due(), Some(ms(700)));
        log.take();
        assert!(cmd(&mut g, ms(300), Command::Rotate(Turn::Cw), &mut log));
        assert_eq!(log.take(), vec![Event::Rotated { turn: Turn::Cw, kick: 4 }]);
        assert_eq!(g.active(), Some(at(Piece::I, Rot::Right, 4, 1)));
        assert_eq!((g.lock_due(), g.next_deadline()), (None, Some(ms(310))));
        g.advance(ms(310), &mut log);
        (g, log)
    };
    let (g, log) = run(MoveResets::Limit(1));
    assert_eq!(log.locks()[0].at, ms(310), "the one reset went on the turn");
    assert_eq!(g.pieces(), 1);
    assert!((0..4).all(|y| !g.board().get(6, y).is_empty()), "locked standing in column 6");
    let (g, log) = run(MoveResets::Limit(2));
    assert!(log.locks().is_empty());
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Right, 4, 0)));
    assert_eq!(g.lock_due(), Some(ms(810)));
    // (with no resets at all, the first landing still has its full delay)
    let mut log = Log::default();
    let timing = Timing { move_resets: MoveResets::Limit(0), ..every(ms(10)) };
    let mut g = game(Rules::default(), timing, &[Piece::T], Board::new(), &mut log);
    g.advance(ms(210), &mut log);
    assert_eq!(g.lock_due(), Some(ms(710)));
    cmd(&mut g, ms(300), Command::Shift(Dir::Left), &mut log);
    assert_eq!(g.lock_due(), Some(ms(710)));
}

#[test]
fn a_lock_delay_of_zero_locks_on_landing() {
    let mut log = Log::default();
    let timing = Timing { lock_delay: 0, ..every(ms(10)) };
    let mut g = game(Rules::default(), timing, &[Piece::T, Piece::O], Board::new(), &mut log);
    g.advance(ms(210), &mut log);
    let events = log.take();
    let landed = events.iter().position(|e| *e == Event::Landed).unwrap();
    assert!(matches!(events[landed + 1], Event::Locked(r) if r.at == ms(210)));
    assert_eq!(events[landed + 2], Event::Spawned { piece: Piece::O, from_hold: false, initial_turn: None });
}
