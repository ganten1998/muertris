//! Clears: twists and mini twists on boards drawn as text, combo, streak, clean board, and garbage with a piece
//! in play (DESIGN.md 5.2, 5.3).

mod common;

use common::*;
use game_core::{
    Board, Command, Dir, Event, LockReport, Phase, Piece, Rot, Rules, SoftDrop, Spin, SpinRule, Timing, TopOut, Turn,
};

fn rules(spins: SpinRule) -> Rules {
    Rules { spins, ..std_rules() }
}

/// The lock report of the one hard drop at the end of `steps`.
fn play(rules: Rules, first: &[Piece], b: &Board, steps: &[Command]) -> (LockReport, Board) {
    let mut log = Log::default();
    let mut g = game(rules, still(), first, b.clone(), &mut log);
    for (i, &c) in steps.iter().enumerate() {
        assert!(cmd(&mut g, ms(10 * (i as u64 + 1)), c, &mut log), "step {i}: {c:?}");
    }
    let locks = log.locks();
    assert_eq!(locks.len(), 1, "{:?}", log.0);
    (locks[0], g.board().clone())
}

const DOWN: Command = Command::SoftDrop(Some(SoftDrop::Instant));

/// A slot for the T pointing down, with an overhang on its right: the classic double.
fn double_slot() -> Board {
    board(&[
        "..........", //
        "...#######",
        "#...######",
        "##.#######",
    ])
}

/// Into the slot of `double_slot`: stood up pointing left, down column 1 and 2, then turned left in place.
const INTO_DOUBLE: [Command; 6] = [
    Command::Rotate(Turn::Ccw),
    Command::Shift(Dir::Left),
    Command::Shift(Dir::Left),
    DOWN,
    Command::Rotate(Turn::Ccw),
    Command::HardDrop,
];

#[test]
fn a_t_turned_into_a_slot_with_both_front_corners_is_a_twist() {
    let (r, after) = play(rules(SpinRule::TPiece), &[Piece::T], &double_slot(), &INTO_DOUBLE);
    assert_eq!((r.piece, r.spin, r.lines, r.cleared), (Piece::T, Spin::Full, 2, 0b11));
    assert_eq!(
        (r.hard_rows, r.soft_rows, r.combo, r.streak, r.streak_bonus, r.clean_board),
        (0, 20, 0, 1, false, false)
    );
    assert_eq!(show(&after, 2), vec!["..........", "...#######"]);
    // (the same lock with twists off, and under the all-pieces rule, which keeps the T's corner rule)
    let (r, _) = play(rules(SpinRule::Off), &[Piece::T], &double_slot(), &INTO_DOUBLE);
    assert_eq!((r.spin, r.lines, r.streak), (Spin::None, 2, 0));
    let (r, _) = play(rules(SpinRule::AllPieces), &[Piece::T], &double_slot(), &INTO_DOUBLE);
    assert_eq!(r.spin, Spin::Full);
}

#[test]
fn a_twist_that_clears_nothing_is_still_a_twist() {
    let b = board(&[
        "..........", //
        "...#######",
        "#...#####.",
        "##.######.",
    ]);
    let (r, _) = play(rules(SpinRule::TPiece), &[Piece::T], &b, &INTO_DOUBLE);
    assert_eq!((r.spin, r.lines, r.combo, r.streak, r.streak_bonus), (Spin::Full, 0, 0, 0, false));
}

#[test]
fn three_corners_without_both_front_ones_is_a_mini_twist() {
    // The T lies flat on the floor against the left wall; the floor gives two corners and the block above its
    // right end a third. Its front corners (the two above) are not both filled.
    let b = board(&[
        "..#.......", //
        "...#######",
    ]);
    let steps = [
        Command::Rotate(Turn::Cw),
        Command::ShiftToWall(Dir::Left),
        DOWN,
        // (in place and one column right are blocked; the second kick, right and down, fits)
        Command::Rotate(Turn::Ccw),
        Command::HardDrop,
    ];
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T], b.clone(), &mut log);
    for (i, &c) in steps[..3].iter().enumerate() {
        assert!(cmd(&mut g, ms(i as u64 + 1), c, &mut log));
    }
    log.take();
    cmd(&mut g, ms(10), steps[3], &mut log);
    assert_eq!(log.take()[0], Event::Rotated { turn: Turn::Ccw, kick: 2 });
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 0, -1)));

    let (r, after) = play(rules(SpinRule::TPiece), &[Piece::T], &b, &steps);
    assert_eq!((r.spin, r.lines, r.streak), (Spin::Mini, 1, 1));
    assert_eq!(show(&after, 1), vec![".T#......."]);
}

#[test]
fn the_last_kick_makes_a_mini_twist_a_full_one() {
    // Only the fifth kick of the turn fits, two rows down into a slot whose lower front corner is open: the
    // corners alone say mini, the kick says full.
    let b = board(&[
        "##........", //
        "#.........",
        "#.########",
        "#..#######",
        "#..#######",
    ]);
    let steps =
        [Command::Shift(Dir::Left), DOWN, Command::Shift(Dir::Left), Command::Rotate(Turn::Cw), Command::HardDrop];
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T], b.clone(), &mut log);
    for (i, &c) in steps[..3].iter().enumerate() {
        assert!(cmd(&mut g, ms(i as u64 + 1), c, &mut log));
    }
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 1, 2)));
    log.take();
    cmd(&mut g, ms(10), steps[3], &mut log);
    assert_eq!(log.take()[0], Event::Rotated { turn: Turn::Cw, kick: 4 });
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Right, 0, 0)));

    let (r, after) = play(rules(SpinRule::TPiece), &[Piece::T], &b, &steps);
    assert_eq!((r.spin, r.lines, r.cleared), (Spin::Full, 2, 0b110));
    assert_eq!(show(&after, 3), vec!["##........", "#.........", "#T.#######"]);
}

#[test]
fn a_fall_after_the_turn_is_no_twist() {
    // A pocket on the floor: a T standing in it, pointing right, has three corners filled (the front-lower one
    // and both on its back).
    let b = board(&[
        "...#......", //
        "..........",
        "...#.#....",
    ]);
    // (turned in place last: a mini twist)
    let turned =
        [Command::Rotate(Turn::Cw), DOWN, Command::Rotate(Turn::Ccw), Command::Rotate(Turn::Cw), Command::HardDrop];
    let (r, _) = play(std_rules(), &[Piece::T], &b, &turned);
    assert_eq!((r.spin, r.hard_rows), (Spin::Mini, 0));
    // (a shift that fails is no action: still a mini twist)
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T], b.clone(), &mut log);
    for (i, &c) in turned[..4].iter().enumerate() {
        assert!(cmd(&mut g, ms(i as u64 + 1), c, &mut log));
    }
    assert!(!cmd(&mut g, ms(10), Command::Shift(Dir::Left), &mut log));
    assert!(!cmd(&mut g, ms(11), Command::Shift(Dir::Right), &mut log));
    cmd(&mut g, ms(12), Command::HardDrop, &mut log);
    assert_eq!(log.locks()[0].spin, Spin::Mini);
    // (turned in the air, then hard dropped some rows: the drop is the last action)
    let (r, _) = play(std_rules(), &[Piece::T], &b, &[Command::Rotate(Turn::Cw), Command::HardDrop]);
    assert_eq!((r.spin, r.hard_rows), (Spin::None, 20));
    // (turned in the air, then soft dropped: the same)
    let (r, _) = play(std_rules(), &[Piece::T], &b, &[Command::Rotate(Turn::Cw), DOWN, Command::HardDrop]);
    assert_eq!((r.spin, r.hard_rows), (Spin::None, 0));
}

#[test]
fn an_immobile_piece_turned_into_place_is_a_mini_twist_under_the_all_pieces_rule() {
    // An I stands in column 0, then lies down into the gap of row 1 with the second kick: the wall on its left,
    // the stack on its right and a block over it hold it in.
    let b = board(&[
        ".#........", //
        "....######",
        ".#########",
    ]);
    let steps = [
        Command::Rotate(Turn::Ccw),
        Command::ShiftToWall(Dir::Left),
        DOWN,
        Command::Rotate(Turn::Ccw),
        Command::HardDrop,
    ];
    let (r, after) = play(rules(SpinRule::AllPieces), &[Piece::I], &b, &steps);
    assert_eq!((r.piece, r.spin, r.lines), (Piece::I, Spin::Mini, 1));
    assert_eq!(show(&after, 2), vec![".#........", ".#########"]);
    let (r, _) = play(rules(SpinRule::TPiece), &[Piece::I], &b, &steps);
    assert_eq!(r.spin, Spin::None);
}

// ---- combo, streak, clean board

#[test]
fn clears_in_a_row_build_a_combo_and_a_lock_without_one_ends_it() {
    // Three bands, one for each of the first pieces, in columns that do not let a piece fall into the next band:
    // the O at the left wall, the I in the middle, the T pointing down at the right wall.
    let b = board(&["..########", "..########", "###....###", "#######...", "########.#"]);
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::O, Piece::I, Piece::T], b, &mut log);
    let mut t = 0;
    let mut go = |g: &mut game_core::Game, steps: &[Command], log: &mut Log| {
        for &c in steps {
            t += ms(10);
            assert!(cmd(g, t, c, log), "{c:?}");
        }
    };
    go(&mut g, &[Command::ShiftToWall(Dir::Left), Command::HardDrop], &mut log);
    go(&mut g, &[Command::HardDrop], &mut log);
    go(&mut g, &[Command::Rotate(Turn::Half), Command::ShiftToWall(Dir::Right), Command::HardDrop], &mut log);
    let r = log.locks();
    let got: Vec<_> = r.iter().map(|r| (r.piece, r.lines, r.combo, r.streak, r.clean_board)).collect();
    assert_eq!(got, vec![(Piece::O, 2, 0, 0, false), (Piece::I, 1, 1, 0, false), (Piece::T, 2, 2, 0, true)]);
    assert!(g.board().is_empty());
    assert_eq!((g.combo(), g.lines(), g.pieces()), (Some(2), 5, 3));
    go(&mut g, &[Command::HardDrop], &mut log);
    let last = *log.locks().last().unwrap();
    assert_eq!((last.lines, last.combo), (0, 0));
    assert_eq!(g.combo(), None);
}

#[test]
fn difficult_clears_in_a_row_build_a_streak() {
    // A twist double in the left of the stack, then a quad down column 9 once the twist has opened it.
    let b = board(&["...######.", "#...######", "##.#######", "#########.", "#########.", "#########.", "#########."]);
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T, Piece::I], b, &mut log);
    for (i, &c) in INTO_DOUBLE.iter().enumerate() {
        assert!(cmd(&mut g, ms(10 * i as u64 + 10), c, &mut log));
    }
    cmd(&mut g, ms(100), Command::SoftDrop(None), &mut log);
    for (i, c) in
        [Command::Rotate(Turn::Cw), Command::ShiftToWall(Dir::Right), Command::HardDrop].into_iter().enumerate()
    {
        assert!(cmd(&mut g, ms(200 + i as u64), c, &mut log));
    }
    let got: Vec<_> = log.locks().iter().map(|r| (r.spin, r.lines, r.combo, r.streak, r.streak_bonus)).collect();
    assert_eq!(got, vec![(Spin::Full, 2, 0, 1, false), (Spin::None, 4, 1, 2, true)]);
    assert_eq!(g.streak(), 2);
    // (a lock that clears nothing leaves the streak where it was)
    cmd(&mut g, ms(300), Command::HardDrop, &mut log);
    assert_eq!((g.streak(), g.combo()), (2, None));
    assert_eq!(log.locks().last().unwrap().streak, 0);
}

#[test]
fn an_easy_clear_ends_the_streak() {
    let b = board(&["...#####..", "#...######", "##.#######", "########..", "########.."]);
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T, Piece::O], b, &mut log);
    for (i, &c) in INTO_DOUBLE.iter().enumerate() {
        assert!(cmd(&mut g, ms(10 * i as u64 + 10), c, &mut log));
    }
    assert_eq!(g.streak(), 1);
    cmd(&mut g, ms(200), Command::ShiftToWall(Dir::Right), &mut log);
    cmd(&mut g, ms(210), Command::HardDrop, &mut log);
    let got: Vec<_> = log.locks().iter().map(|r| (r.piece, r.lines, r.combo, r.streak, r.streak_bonus)).collect();
    assert_eq!(got, vec![(Piece::T, 2, 0, 1, false), (Piece::O, 2, 1, 0, false)]);
    assert_eq!(g.streak(), 0);
}

#[test]
fn a_quad_that_empties_the_board_is_a_clean_board() {
    let b = board(&["#########.", "#########.", "#########.", "#########."]);
    let steps = [Command::Rotate(Turn::Cw), Command::ShiftToWall(Dir::Right), Command::HardDrop];
    let (r, after) = play(std_rules(), &[Piece::I], &b, &steps);
    assert_eq!((r.lines, r.cleared, r.streak, r.streak_bonus, r.clean_board), (4, 0b1111, 1, false, true));
    assert!(after.is_empty());
    // (the same quad with a block left above is not)
    let b = board(&["#.........", "#########.", "#########.", "#########.", "#########."]);
    let (r, _) = play(std_rules(), &[Piece::I], &b, &steps);
    assert_eq!((r.lines, r.clean_board), (4, false));
}

// ---- garbage

#[test]
fn garbage_comes_in_from_the_bottom_and_the_piece_rides_up() {
    let mut log = Log::default();
    let b = board(&["T........."]);
    let mut g = game(std_rules(), Timing::default(), &[Piece::L], b, &mut log);
    // (moved down two rows first, so the ride stays under the rows over the field)
    let (x, y) = entered(Piece::L);
    cmd(&mut g, ms(10), Command::SoftDrop(Some(SoftDrop::Factor(40))), &mut log);
    cmd(&mut g, ms(60), Command::SoftDrop(None), &mut log);
    assert_eq!(g.active(), Some(at(Piece::L, Rot::Spawn, x, y - 2)));
    // (the soft drop's next row, due at 85 ms, stays due then)
    assert_eq!(g.next_deadline(), Some(ms(85)));
    log.take();
    g.add_garbage(ms(70), &[2, 7], &mut log);
    assert_eq!(log.take(), vec![Event::Garbage { rows: 2 }]);
    // (holes[0] is the lowest row)
    assert_eq!(show(g.board(), 3), vec!["T.........", "#######.##", "##.#######"]);
    assert_eq!(g.active(), Some(at(Piece::L, Rot::Spawn, x, y)));
    // (gravity goes on as it was: the next row is still due when it was)
    assert_eq!(g.next_deadline(), Some(ms(85)));
    assert_eq!(g.board().garbage_rows(), 2);
}

/// Entering above, the piece in play is never lifted out of the rows the screen shows over the field: rows that
/// would take it higher come in under it while it stays; once the stack reaches it there it lands on it, and one
/// row more is a pushed out.
#[test]
fn garbage_lifts_a_piece_no_higher_than_the_rows_over_the_field() {
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T], Board::new(), &mut log);
    let (x, y) = entered(Piece::T);
    // (the T's flat side in row 21, its point in row 22: one row more puts the point in row 23, the last there is)
    g.add_garbage(ms(10), &[0], &mut log);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, x, y + 1)));
    log.take();
    g.add_garbage(ms(20), &[0; 20], &mut log);
    assert_eq!(log.take(), vec![Event::Garbage { rows: 20 }]);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, x, y + 1)), "held at the top of what is shown");
    assert!(!g.grounded());
    // (the stack's top in row 20 now; one more row reaches the T's flat side in row 22: it lands there)
    g.add_garbage(ms(30), &[0], &mut log);
    assert_eq!(log.take(), vec![Event::Garbage { rows: 1 }, Event::Landed]);
    assert_eq!((g.phase(), g.lock_due()), (Phase::Falling, Some(ms(530))));
    g.add_garbage(ms(40), &[0], &mut log);
    assert_eq!(log.take(), vec![Event::Garbage { rows: 1 }, Event::ToppedOut(TopOut::PushedOut)]);
    assert_eq!(g.phase(), Phase::Over(TopOut::PushedOut));
}

/// The dig race with no entry or clear delay: a lock clears rubble, the next piece enters at that moment, and the
/// mode's top-up comes in at the same moment. The new piece stays at its entry place, over the new rows.
#[test]
fn garbage_at_the_moment_a_piece_enters_goes_in_under_it() {
    let b = board(&["#########.", "#########."]);
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::I, Piece::T], b, &mut log);
    assert!(cmd(&mut g, ms(10), Command::Rotate(Turn::Cw), &mut log));
    assert!(cmd(&mut g, ms(10), Command::ShiftToWall(Dir::Right), &mut log));
    assert!(cmd(&mut g, ms(10), Command::HardDrop, &mut log));
    assert_eq!((log.locks()[0].lines, log.locks()[0].garbage_cleared), (2, 2));
    let spawn = entered(Piece::T);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, spawn.0, spawn.1)));
    log.take();
    g.add_garbage(ms(10), &[3, 5], &mut log);
    // (no second Spawned: the piece is the same piece, entered over the rows that came with it)
    assert_eq!(log.take(), vec![Event::Garbage { rows: 2 }]);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, spawn.0, spawn.1)));
    assert_eq!(show(g.board(), 4), vec![".........I", ".........I", "#####.####", "###.######"]);
    // (it falls from its entry place as a piece just entered does)
    assert_eq!(g.next_deadline(), None);
    // A moment later the rows lift it as they lift any piece in play.
    g.add_garbage(ms(20), &[1], &mut log);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, spawn.0, spawn.1 + 1)));
}

#[test]
fn garbage_at_the_moment_of_entry_lifts_a_piece_already_moved() {
    // (moved at that moment, the piece is the player's: it rides up as any piece in play does)
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T], Board::new(), &mut log);
    let spawn = entered(Piece::T);
    assert!(cmd(&mut g, 0, Command::Shift(Dir::Left), &mut log));
    g.add_garbage(0, &[0], &mut log);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, spawn.0 - 1, spawn.1 + 1)));
}

#[test]
fn garbage_at_the_moment_of_entry_under_the_fastest_fall_lands_the_piece_on_it() {
    let timing = Timing { gravity: game_core::Gravity::Instant, ..Timing::default() };
    let mut log = Log::default();
    let mut g = game(std_rules(), timing, &[Piece::O], Board::new(), &mut log);
    assert_eq!(g.active(), Some(at(Piece::O, Rot::Spawn, 4, 0)));
    log.take();
    g.add_garbage(0, &[0, 0, 0], &mut log);
    assert_eq!(g.active(), Some(at(Piece::O, Rot::Spawn, 4, 3)));
    // (it enters again above the new rows, drops its row, then falls 18 rows to them)
    assert_eq!(log.take(), vec![Event::Garbage { rows: 3 }, Event::Fell { rows: 18, soft: false }, Event::Landed]);
    assert_eq!(g.lock_due(), Some(ms(500)));
}

#[test]
fn garbage_at_the_moment_of_entry_that_fills_the_entry_place_is_a_block_out() {
    // A stack up to row 18 with an open well; four rows more reach row 22, the first of the T's entry rows over
    // the field (22 and 23).
    let rows: Vec<&str> = core::iter::repeat_n(".#########", 19).collect();
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T], board(&rows), &mut log);
    assert!(g.active().is_some());
    log.take();
    g.add_garbage(0, &[0, 0, 0, 0], &mut log);
    assert_eq!(g.phase(), Phase::Over(game_core::TopOut::BlockOut));
    assert_eq!(log.take(), vec![Event::Garbage { rows: 4 }, Event::ToppedOut(game_core::TopOut::BlockOut)]);
}

#[test]
fn a_grounded_piece_stays_grounded_as_garbage_comes_in() {
    let mut log = Log::default();
    let mut g = game(std_rules(), Timing::default(), &[Piece::J], Board::new(), &mut log);
    cmd(&mut g, ms(10), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
    let due = g.lock_due();
    assert!(due.is_some());
    g.add_garbage(ms(20), &[0, 1, 2], &mut log);
    assert!(g.grounded());
    assert_eq!(g.lock_due(), due);
    assert_eq!(g.active(), Some(at(Piece::J, Rot::Spawn, 3, 2)));
    cmd(&mut g, ms(30), Command::HardDrop, &mut log);
    assert_eq!(log.locks()[0].hard_rows, 0);
}

#[test]
fn a_piece_on_the_floor_over_the_new_hole_falls_again() {
    // An upright I stands on the floor in column 5; the new row's hole is right under it.
    for soft in [false, true] {
        let mut log = Log::default();
        let mut g = game(std_rules(), Timing::default(), &[Piece::I], Board::new(), &mut log);
        cmd(&mut g, ms(10), Command::Rotate(Turn::Cw), &mut log);
        cmd(&mut g, ms(10), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
        assert_eq!(g.active(), Some(at(Piece::I, Rot::Right, 3, 0)));
        if !soft {
            cmd(&mut g, ms(15), Command::SoftDrop(None), &mut log);
        }
        log.take();
        g.add_garbage(ms(20), &[5], &mut log);
        if soft {
            // (the soft drop still held takes it down into the hole at once, where it lands afresh)
            assert_eq!(
                log.take(),
                vec![Event::Garbage { rows: 1 }, Event::Fell { rows: 1, soft: true }, Event::Landed]
            );
            assert_eq!(g.active(), Some(at(Piece::I, Rot::Right, 3, 0)));
            assert_eq!(g.lock_due(), Some(ms(520)));
        } else {
            assert_eq!(log.take(), vec![Event::Garbage { rows: 1 }]);
            assert_eq!(g.active(), Some(at(Piece::I, Rot::Right, 3, 1)));
            assert!(!g.grounded());
            assert_eq!((g.lock_due(), g.next_deadline()), (None, Some(ms(1_020))));
            g.advance(ms(1_020), &mut log);
            assert_eq!(log.take(), vec![Event::Fell { rows: 1, soft: false }, Event::Landed]);
            assert_eq!(g.lock_due(), Some(ms(1_520)));
        }
    }
}

#[test]
fn garbage_that_comes_while_rows_wait_to_clear_comes_in_after_the_collapse() {
    let mut log = Log::default();
    let timing = Timing { clear_delay: ms(300), ..still() };
    // (a column of garbage at the left wall reaches row 38: pushed in before the collapse, two rows would take
    // it past the top; after it, they fit. Engines 3 to 5's rules, whose stack may stand that high: entering
    // above and locked out only wholly above, it may not stand past the rows over the field,
    // `garbage_that_lifts_the_stack_past_the_rows_over_the_field_is_a_pushed_out`)
    let mut rows = vec!["#........."; 38];
    rows.push("###....###");
    let b = board(&rows);
    assert_eq!(b.height(), 39);
    let mut g = game(any_cell(), timing, &[Piece::I, Piece::O], b, &mut log);
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    assert_eq!((g.phase(), g.clearing()), (Phase::Clearing, 1));
    log.take();
    g.add_garbage(ms(100), &[4, 5], &mut log);
    assert!(log.take().is_empty());
    assert_eq!(g.board().height(), 39, "nothing comes in yet");
    g.advance(ms(310), &mut log);
    assert_eq!(
        log.take(),
        vec![
            Event::Collapsed { rows: 1 },
            Event::Garbage { rows: 2 },
            Event::Spawned { piece: Piece::O, from_hold: false, initial_turn: None }
        ]
    );
    assert_eq!(show(g.board(), 3), vec!["#.........", "#####.####", "####.#####"]);
    assert_eq!(g.board().height(), 40);
}

#[test]
fn garbage_cleared_counts_the_rubble_rows_a_lock_clears() {
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::I], board(&["###....###"]), &mut log);
    log.take();
    // (no holes, no rows, no event)
    g.add_garbage(ms(1), &[], &mut log);
    assert!(log.0.is_empty());
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    let r = log.locks()[0];
    assert_eq!((r.lines, r.garbage_cleared), (1, 1));
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::I], board(&["IIIIII...."]), &mut log);
    cmd(&mut g, ms(10), Command::ShiftToWall(Dir::Right), &mut log);
    cmd(&mut g, ms(20), Command::HardDrop, &mut log);
    let r = log.locks()[0];
    assert_eq!((r.lines, r.garbage_cleared), (1, 0));
}

#[test]
fn garbage_after_the_game_ends_does_nothing() {
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T], Board::new(), &mut log);
    // (the T held at the top of what is shown, the stack comes up to it and on into it)
    g.add_garbage(ms(10), &[0; 23], &mut log);
    assert_eq!(g.phase(), Phase::Over(TopOut::PushedOut));
    let before = g.clone();
    g.add_garbage(ms(20), &[1], &mut log);
    assert_eq!(g.board(), before.board());
}
