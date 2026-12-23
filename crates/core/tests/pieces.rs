//! Pieces entering and leaving: hold, initial rotation and hold, entry and clear delays, the three top outs,
//! restart_board and stop (DESIGN.md 5.2, 5.3).

mod common;

use common::*;
use game_core::{
    Board, Cell, Command, Dir, Event, Game, HeldInput, Phase, Piece, Rot, Rules, SoftDrop, Timing, TopOut, Turn,
    PREVIEW_MAX,
};

fn spawned(piece: Piece, from_hold: bool, initial_turn: Option<Turn>) -> Event {
    Event::Spawned { piece, from_hold, initial_turn }
}

// ---- hold

#[test]
fn hold_swaps_once_per_piece() {
    let mut log = Log::default();
    let first = [Piece::T, Piece::L, Piece::S];
    let mut g = game(std_rules(), still(), &first, Board::new(), &mut log);
    log.take();
    assert!(g.hold_available());
    cmd(&mut g, ms(5), Command::Rotate(Turn::Cw), &mut log);
    cmd(&mut g, ms(6), Command::Shift(Dir::Left), &mut log);
    log.take();
    // (an empty hold takes the piece, and the queue's next enters)
    assert!(cmd(&mut g, ms(10), Command::Hold, &mut log));
    assert_eq!(log.take(), vec![Event::Held { piece: Piece::T }, spawned(Piece::L, true, None)]);
    assert_eq!((g.hold(), g.hold_available()), (Some(Piece::T), false));
    assert_eq!(g.active(), Some(at(Piece::L, Rot::Spawn, 3, 20)));
    assert_eq!(g.next(0), Piece::S);
    // (once per piece)
    assert!(!cmd(&mut g, ms(20), Command::Hold, &mut log));
    assert!(log.take().is_empty());
    // (a lock makes it available again, and the held piece comes back unturned at its entry place)
    cmd(&mut g, ms(30), Command::HardDrop, &mut log);
    assert!(g.hold_available());
    log.take();
    assert!(cmd(&mut g, ms(40), Command::Hold, &mut log));
    assert_eq!(log.take(), vec![Event::Held { piece: Piece::S }, spawned(Piece::T, true, None)]);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, 20)));
    assert_eq!(g.hold(), Some(Piece::S));
    assert_eq!(g.spawns(), 4);
    assert_eq!(g.pieces(), 1);
}

#[test]
fn hold_off_in_the_rules_refuses() {
    let mut log = Log::default();
    let rules = Rules { hold: false, ..std_rules() };
    let mut g = game(rules, still(), &[Piece::T], Board::new(), &mut log);
    log.take();
    assert!(!g.hold_available());
    assert!(!cmd(&mut g, ms(1), Command::Hold, &mut log));
    assert!(log.take().is_empty());
    assert_eq!(g.hold(), None);
}

#[test]
fn a_hold_resets_the_new_piece() {
    // The new piece starts afresh: no lock delay, no soft rows, gravity from the hold's moment.
    let mut log = Log::default();
    let timing = Timing { gravity: game_core::Gravity::Every(ms(100)), ..Timing::default() };
    let mut g = game(std_rules(), timing, &[Piece::T, Piece::I], Board::new(), &mut log);
    cmd(&mut g, ms(10), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
    assert!(g.lock_due().is_some());
    cmd(&mut g, ms(20), Command::SoftDrop(None), &mut log);
    cmd(&mut g, ms(30), Command::Hold, &mut log);
    assert_eq!(g.lock_due(), None);
    assert_eq!(g.next_deadline(), Some(ms(130)));
    cmd(&mut g, ms(40), Command::HardDrop, &mut log);
    let r = log.locks()[0];
    assert_eq!((r.piece, r.soft_rows, r.hard_rows), (Piece::I, 0, 21));
}

// ---- initial rotation and initial hold

fn irs() -> Rules {
    Rules { initial_rotation: true, initial_hold: true, ..std_rules() }
}

/// A game whose first pieces are `first`, with `held` held before the start.
fn held_game(rules: Rules, first: &[Piece], b: Board, held: HeldInput, log: &mut Log) -> Game {
    let mut g = Game::with_board(rules, still(), seed_for(rules.randomizer, first), 0, b);
    g.set_held_input(held);
    g.advance(0, log);
    g
}

#[test]
fn a_turn_held_as_a_piece_enters_turns_it() {
    for (turn, rot) in [(Turn::Cw, Rot::Right), (Turn::Ccw, Rot::Left), (Turn::Half, Rot::Half)] {
        let mut log = Log::default();
        let held = HeldInput { turn: Some(turn), hold: false };
        let g = held_game(irs(), &[Piece::J], Board::new(), held, &mut log);
        assert_eq!(log.take(), vec![spawned(Piece::J, false, Some(turn))]);
        // (turned at its place above the field, then a row down)
        assert_eq!(g.active(), Some(at(Piece::J, rot, 3, 20)));
    }
    // (off in the rules, or a half turn when half turns are off: the piece enters unturned)
    let mut log = Log::default();
    let held = HeldInput { turn: Some(Turn::Cw), hold: true };
    let g = held_game(std_rules(), &[Piece::J], Board::new(), held, &mut log);
    assert_eq!(log.take(), vec![spawned(Piece::J, false, None)]);
    assert_eq!(g.active().unwrap().rot, Rot::Spawn);
    let rules = Rules { half_turns: false, ..irs() };
    let held = HeldInput { turn: Some(Turn::Half), hold: false };
    let g = held_game(rules, &[Piece::J], Board::new(), held, &mut log);
    assert_eq!(log.take(), vec![spawned(Piece::J, false, None)]);
    assert_eq!(g.active().unwrap().rot, Rot::Spawn);
}

#[test]
fn an_initial_turn_takes_no_kicks() {
    // A block in the top visible row under the T's middle as it enters above the field: standing it up in place
    // would need that cell, so it enters flat, and the block holds it there (no row down: it has landed).
    let mut b = Board::new();
    b.set(4, 21, Cell::GARBAGE);
    let mut log = Log::default();
    let held = HeldInput { turn: Some(Turn::Cw), hold: false };
    let g = held_game(irs(), &[Piece::T], b, held, &mut log);
    assert_eq!(log.take(), vec![spawned(Piece::T, false, None), Event::Landed]);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, 21)));
}

#[test]
fn an_initial_turn_can_save_a_piece_from_a_block_out() {
    // A block where the flat T's left end goes, in the first row over the field: the T stood up does not need
    // that cell, and it drops its row as any piece entering above does.
    let mut b = Board::new();
    b.set(3, 22, Cell::GARBAGE);
    let mut log = Log::default();
    let g = held_game(irs(), &[Piece::T], b.clone(), HeldInput { turn: Some(Turn::Cw), hold: false }, &mut log);
    assert_eq!(g.phase(), Phase::Falling);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Right, 3, 20)));
    let g = held_game(irs(), &[Piece::T], b, HeldInput::default(), &mut log);
    assert_eq!(g.phase(), Phase::Over(TopOut::BlockOut));
}

#[test]
fn a_turn_and_a_hold_held_work_as_a_piece_enters_above_a_high_stack() {
    // A stack one row under the top visible row, a well two wide at the right wall: the piece from hold enters
    // above the field turned, cannot drop its row, and is in play there, over the stack.
    let rows: Vec<&str> = core::iter::repeat_n("########..", 21).collect();
    let mut log = Log::default();
    let held = HeldInput { turn: Some(Turn::Ccw), hold: true };
    let mut g = held_game(irs(), &[Piece::Z, Piece::J], board(&rows), held, &mut log);
    assert_eq!(
        log.take(),
        vec![Event::Held { piece: Piece::Z }, spawned(Piece::J, true, Some(Turn::Ccw)), Event::Landed]
    );
    assert_eq!(g.phase(), Phase::Falling);
    // (J turned left in its box at (3, 21): cells in rows 21 to 23; row 20 under it is the stack's)
    assert_eq!(g.active(), Some(at(Piece::J, Rot::Left, 3, 21)));
    assert!(g.grounded());
    // (sent to the well at the right wall, it goes down it and the game goes on)
    assert!(cmd(&mut g, ms(10), Command::ShiftToWall(Dir::Right), &mut log));
    assert!(cmd(&mut g, ms(20), Command::HardDrop, &mut log));
    assert_eq!(g.phase(), Phase::Falling);
}

#[test]
fn hold_held_as_a_piece_enters_swaps_it() {
    let mut log = Log::default();
    let first = [Piece::Z, Piece::O, Piece::T];
    let held = HeldInput { turn: None, hold: true };
    let mut g = held_game(irs(), &first, Board::new(), held, &mut log);
    assert_eq!(log.take(), vec![Event::Held { piece: Piece::Z }, spawned(Piece::O, true, None)]);
    assert_eq!((g.hold(), g.hold_available()), (Some(Piece::Z), false));
    // (with a piece in hold the swap brings it back, and a turn held turns the piece that enters)
    g.set_held_input(HeldInput { turn: Some(Turn::Ccw), hold: true });
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    let events = log.take();
    assert_eq!(&events[1..], &[Event::Held { piece: Piece::T }, spawned(Piece::Z, true, Some(Turn::Ccw))]);
    assert_eq!(g.active(), Some(at(Piece::Z, Rot::Left, 3, 20)));
    assert_eq!(g.hold(), Some(Piece::T));
    // (without initial hold in the rules, holding as a piece enters does nothing)
    let rules = Rules { initial_hold: false, ..irs() };
    let g = held_game(rules, &first, Board::new(), HeldInput { turn: None, hold: true }, &mut log);
    assert_eq!(log.take(), vec![spawned(Piece::Z, false, None)]);
    assert_eq!(g.hold(), None);
}

// ---- entry and clear delays, and the order at one moment

#[test]
fn an_entry_delay_of_zero_brings_the_next_piece_at_once() {
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T, Piece::O], Board::new(), &mut log);
    log.take();
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    let events = log.take();
    assert!(matches!(events[0], Event::Locked(r) if r.at == ms(10) && r.lines == 0));
    assert_eq!(events[1..], [spawned(Piece::O, false, None)]);
    assert_eq!(g.phase(), Phase::Falling);
}

#[test]
fn an_entry_delay_waits_before_the_next_piece() {
    let mut log = Log::default();
    let timing = Timing { entry_delay: ms(200), clear_entry_delay: ms(50), ..still() };
    let mut g = game(std_rules(), timing, &[Piece::T, Piece::O], Board::new(), &mut log);
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    log.take();
    assert_eq!((g.phase(), g.active(), g.next_deadline()), (Phase::Entry, None, Some(ms(210))));
    // (nothing but soft drop acts while no piece is in play)
    assert!(!cmd(&mut g, ms(20), Command::Shift(Dir::Left), &mut log));
    assert!(!cmd(&mut g, ms(20), Command::Hold, &mut log));
    assert!(!cmd(&mut g, ms(20), Command::HardDrop, &mut log));
    g.advance(ms(209), &mut log);
    assert!(log.0.is_empty());
    g.advance(ms(210), &mut log);
    assert_eq!(log.take(), vec![spawned(Piece::O, false, None)]);
}

#[test]
fn a_clear_delay_keeps_the_rows_then_collapses_them() {
    let mut log = Log::default();
    let timing = Timing { clear_delay: ms(300), clear_entry_delay: ms(100), entry_delay: ms(999), ..still() };
    let b = board(&["###....###", "#.#.#.#.#."]);
    let mut g = game(std_rules(), timing, &[Piece::I, Piece::O], b, &mut log);
    log.take();
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    let r = log.take().iter().find_map(|e| if let Event::Locked(r) = e { Some(*r) } else { None }).unwrap();
    assert_eq!((r.lines, r.cleared), (1, 0b10));
    assert_eq!((g.phase(), g.clearing(), g.next_deadline()), (Phase::Clearing, 0b10, Some(ms(310))));
    assert!(g.board().row_full(1), "the rows stay until the collapse");
    g.advance(ms(309), &mut log);
    assert!(log.0.is_empty());
    g.advance(ms(310), &mut log);
    assert_eq!(log.take(), vec![Event::Collapsed { rows: 1 }]);
    assert_eq!((g.phase(), g.clearing(), g.next_deadline()), (Phase::Entry, 0, Some(ms(410))));
    assert_eq!(show(g.board(), 2), vec!["..........", "#.#.#.#.#."]);
    g.advance(ms(410), &mut log);
    assert_eq!(log.take(), vec![spawned(Piece::O, false, None)]);
}

#[test]
fn without_delays_lock_collapse_and_entry_happen_at_one_moment() {
    let mut log = Log::default();
    let b = board(&["###....###"]);
    let mut g = game(std_rules(), still(), &[Piece::I, Piece::O], b, &mut log);
    log.take();
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    let events = log.take();
    assert!(matches!(events[0], Event::Locked(r) if r.lines == 1 && r.clean_board));
    assert_eq!(events[1..], [Event::Collapsed { rows: 1 }, spawned(Piece::O, false, None)]);
    assert!(g.board().is_empty());
    assert_eq!(g.lines(), 1);
}

#[test]
fn a_command_at_the_start_acts_on_the_first_piece() {
    let mut log = Log::default();
    let mut g = Game::new(std_rules(), still(), seed_for(std_rules().randomizer, &[Piece::L]), ms(1_000));
    assert!(!cmd(&mut g, ms(999), Command::Shift(Dir::Left), &mut log));
    assert!(cmd(&mut g, ms(1_000), Command::Shift(Dir::Left), &mut log));
    assert_eq!(log.take(), vec![spawned(Piece::L, false, None), Event::Shifted { dir: Dir::Left, columns: 1 }]);
}

#[test]
fn a_time_before_now_changes_nothing() {
    let mut log = Log::default();
    let mut g = game(std_rules(), Timing::default(), &[Piece::L], Board::new(), &mut log);
    g.advance(ms(1_500), &mut log);
    let before = g.clone();
    g.advance(ms(1_000), &mut log);
    assert_eq!(g, before);
    // (a command stamped earlier acts now)
    assert!(cmd(&mut g, ms(1_200), Command::Shift(Dir::Right), &mut log));
    assert_eq!(g.now(), ms(1_500));
}

// ---- top outs

#[test]
fn a_piece_with_no_room_to_enter_is_a_block_out() {
    // A block in the first row over the field, where the T's flat side enters: its entry place is taken.
    let mut log = Log::default();
    let mut b = Board::new();
    b.set(4, 22, Cell::GARBAGE);
    let mut g = game(std_rules(), still(), &[Piece::T], b, &mut log);
    assert_eq!(log.take(), vec![Event::ToppedOut(TopOut::BlockOut)]);
    assert_eq!((g.phase(), g.active(), g.next_deadline()), (Phase::Over(TopOut::BlockOut), None, None));
    // (nothing acts after the end)
    for c in [Command::Shift(Dir::Left), Command::Hold, Command::HardDrop, Command::SoftDrop(Some(SoftDrop::Instant))] {
        assert!(!cmd(&mut g, ms(10), c, &mut log));
    }
    g.add_garbage(ms(20), &[1], &mut log);
    assert!(log.take().is_empty());
}

/// The rule before 0.3.2 (engine 2's replays and suspended runs): a piece entered in the top visible rows.
fn classic() -> Rules {
    Rules { enter_above: false, ..std_rules() }
}

#[test]
fn a_block_out_after_a_lock() {
    // The old rule: a column of garbage up to row 19 under the entry place: the first T locks on it and the next
    // has no room.
    let mut log = Log::default();
    let mut b = Board::new();
    for y in 0..20 {
        b.set(4, y, Cell::GARBAGE);
    }
    let mut g = game(classic(), still(), &[Piece::T, Piece::L], b.clone(), &mut log);
    log.take();
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    let events = log.take();
    assert!(matches!(events[0], Event::Locked(r) if r.hard_rows == 0));
    assert_eq!(events[1..], [Event::ToppedOut(TopOut::BlockOut)]);
    assert_eq!(g.pieces(), 1);
    // Entering above: the T comes down a row onto the column, its point in row 21, and the L enters over it, in
    // play (it can be moved off the column).
    let mut g = game(std_rules(), still(), &[Piece::T, Piece::L], b, &mut log);
    log.take();
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    let events = log.take();
    assert!(matches!(events[0], Event::Locked(r) if r.hard_rows == 1));
    assert_eq!(events[1..], [spawned(Piece::L, false, None), Event::Landed]);
    assert_eq!((g.phase(), g.active()), (Phase::Falling, Some(at(Piece::L, Rot::Spawn, 3, 21))));
}

/// The owner's case (0.3.1 on the Manta): an O near the top with one line of room over the stack, and the game
/// said Fin, because the next piece could not enter in the top visible rows. Now it enters above the field, is
/// moved to a lower column and played, and the game goes on.
#[test]
fn a_piece_enters_above_a_stack_one_line_from_the_top_and_plays_on() {
    // The stack fills rows 0 to 20 in columns 2 to 8: only row 21, the top visible row, is free over it; columns
    // 0 and 1 are open to the floor.
    let rows: Vec<&str> = core::iter::repeat_n("..#######.", 21).collect();
    let b = board(&rows);
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::O, Piece::T], b.clone(), &mut log);
    assert_eq!(log.take(), vec![spawned(Piece::O, false, None), Event::Landed]);
    // (above the field in rows 22 and 23, then a row down into row 21: it shows one row over the well's top)
    assert_eq!(g.active(), Some(at(Piece::O, Rot::Spawn, 4, 21)));
    assert!(g.grounded(), "it rests on the stack");
    // (its ghost is where it is: nowhere lower in its columns)
    assert_eq!(g.ghost(), g.active());
    // To the left wall, where the floor is open: its ghost goes down there, and so does it.
    assert!(cmd(&mut g, ms(10), Command::ShiftToWall(Dir::Left), &mut log));
    assert_eq!(g.active(), Some(at(Piece::O, Rot::Spawn, 0, 21)));
    assert_eq!(g.ghost(), Some(at(Piece::O, Rot::Spawn, 0, 0)));
    assert!(cmd(&mut g, ms(20), Command::HardDrop, &mut log));
    let events = log.take();
    assert!(matches!(events[1], Event::Locked(r) if r.hard_rows == 21 && r.lines == 0), "{events:?}");
    // (the T enters above, drops its row and rests on the stack)
    assert_eq!(events[2..], [spawned(Piece::T, false, None), Event::Landed]);
    assert_eq!(g.phase(), Phase::Falling);
    // The old rule: the O's entry rows, 20 and 21, take the stack's row 20: a block out at once.
    let mut g = game(classic(), still(), &[Piece::O, Piece::T], b, &mut log);
    assert_eq!(g.phase(), Phase::Over(TopOut::BlockOut));
    assert!(!cmd(&mut g, ms(10), Command::ShiftToWall(Dir::Left), &mut log));
}

#[test]
fn a_lock_with_a_cell_above_the_field_plays_on_and_was_a_lock_out() {
    // A stack up to row 20 but for the wells at the walls: the T comes down a row onto it, its flat side in row
    // 21 (the top visible row) and its point in row 22, over the field. Locked there, three of its four cells in
    // the field, the game goes on (0.3.9, engine 6): the point stays in the row over the field. The O after it
    // enters where that point is: it has no room, a block out.
    let rows: Vec<&str> = core::iter::repeat_n(".########.", 21).collect();
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T, Piece::O], board(&rows), &mut log);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, 20)));
    log.take();
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    let events = log.take();
    assert!(matches!(events[0], Event::Locked(r) if r.lines == 0 && r.hard_rows == 0));
    assert_eq!(events[1..], [Event::ToppedOut(TopOut::BlockOut)]);
    assert_eq!(g.board().get(4, 22).piece(), Some(Piece::T), "the T's point, over the field");
    // Engines 3 to 5: any cell left above the field was a lock out.
    let mut g = game(any_cell(), still(), &[Piece::T, Piece::O], board(&rows), &mut log);
    log.take();
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    let events = log.take();
    assert!(matches!(events[0], Event::Locked(r) if r.lines == 0 && r.hard_rows == 0));
    assert_eq!(events[1..], [Event::ToppedOut(TopOut::LockOut)]);
    assert_eq!(g.phase(), Phase::Over(TopOut::LockOut));
    // An I, which comes down whole into row 21, locks in the field: no lock out, and the next piece enters (over
    // the I, where it cannot drop its row).
    let mut g = game(std_rules(), still(), &[Piece::I, Piece::O], board(&rows), &mut log);
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 3, 19)));
    log.take();
    cmd(&mut g, ms(20), Command::HardDrop, &mut log);
    let events = log.take();
    assert!(matches!(events[0], Event::Locked(r) if r.lines == 0 && r.hard_rows == 0), "{events:?}");
    assert_eq!(events[1..], [spawned(Piece::O, false, None), Event::Landed]);
    assert_eq!(g.active(), Some(at(Piece::O, Rot::Spawn, 4, 22)));
}

/// The owner's runs of 0.3.7 and 0.3.8 (2026-12-17 and 18, Kindle, Manta and a computer): seven of eight ended on
/// a lock that left one or two cells over the field. Now such a lock plays on, its cells in the rows over the
/// field, and only a piece locked wholly above the field ends the game there.
#[test]
fn a_piece_over_the_field_ends_the_game_only_locked_wholly_above_it() {
    // Columns 8 and 9 stand to row 20: an O taken to the right wall rests on them in rows 21 and 22, half over
    // the field. It plays on, and the T after it enters in the middle, where there is room.
    let rows: Vec<&str> = core::iter::repeat_n("........##", 21).collect();
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::O, Piece::T, Piece::I], board(&rows), &mut log);
    log.take();
    assert!(cmd(&mut g, ms(10), Command::ShiftToWall(Dir::Right), &mut log));
    assert_eq!(g.active(), Some(at(Piece::O, Rot::Spawn, 8, 21)));
    log.take();
    assert!(cmd(&mut g, ms(20), Command::HardDrop, &mut log));
    let events = log.take();
    assert!(matches!(events[0], Event::Locked(r) if r.lines == 0 && r.hard_rows == 0), "{events:?}");
    assert_eq!(events[1..], [spawned(Piece::T, false, None)]);
    assert_eq!(g.phase(), Phase::Falling);
    for (x, y) in [(8, 21), (9, 21), (8, 22), (9, 22)] {
        assert_eq!(g.board().get(x, y).piece(), Some(Piece::O), "({x}, {y})");
    }
    // The same lock by engines 3 to 5's rule: a lock out.
    let mut g = game(any_cell(), still(), &[Piece::O, Piece::T], board(&rows), &mut log);
    cmd(&mut g, ms(10), Command::ShiftToWall(Dir::Right), &mut log);
    log.take();
    cmd(&mut g, ms(20), Command::HardDrop, &mut log);
    assert_eq!(log.take()[1..], [Event::ToppedOut(TopOut::LockOut)]);
    // The middle columns standing to row 21, the top visible row: the I enters in row 22 and cannot drop its row.
    // Locked there, wholly over the field, it is a lock out by both rules.
    let rows: Vec<&str> = core::iter::repeat_n("...####...", 22).collect();
    for rules in [std_rules(), any_cell()] {
        let mut g = game(rules, still(), &[Piece::I, Piece::O], board(&rows), &mut log);
        assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 3, 20)));
        log.take();
        cmd(&mut g, ms(10), Command::HardDrop, &mut log);
        let events = log.take();
        assert!(matches!(events[0], Event::Locked(r) if r.lines == 0), "{events:?}");
        assert_eq!(events[1..], [Event::ToppedOut(TopOut::LockOut)]);
    }
}

// ---- a piece that enters resting on the stack (the owner, 2026-12-18: "don't immediately lock a piece spawned
// above line"), on engine 6's default field of 20 rows and on the default 22, with the default timing (a row a
// second, a lock delay of 500 ms, 15 move resets)

/// The fields the pins below run on: engine 6's default (20 rows, 0.3.9 and 0.3.10) and the default, 22.
fn both_heights() -> [Rules; 2] {
    [Rules { visible_rows: 20, ..Rules::default() }, std_rules()]
}

/// A stack of `rows` rows from the floor, filled where `row` has `#` (the same row each time).
fn stack(row: &str, rows: u8) -> Board {
    let rows: Vec<&str> = core::iter::repeat_n(row, rows as usize).collect();
    board(&rows)
}

#[test]
fn a_piece_that_enters_on_the_stack_rests_its_whole_lock_delay_and_moves() {
    for rules in both_heights() {
        let v = rules.visible_rows as i8;
        // Columns 3 to 9 stand to the top visible row, 0 to 2 are open to the floor: the T enters over the stack
        // (its flat side in the first row over the field) and cannot drop its row.
        let b = stack("...#######", v as u8);
        let mut log = Log::default();
        let mut g = game(rules, Timing::default(), &[Piece::T, Piece::O], b, &mut log);
        assert_eq!(log.take(), vec![spawned(Piece::T, false, None), Event::Landed], "{v} rows");
        assert_eq!((g.phase(), g.active()), (Phase::Falling, Some(at(Piece::T, Rot::Spawn, 3, v - 1))));
        assert!(g.grounded());
        // (not locked at its entry: the whole lock delay)
        assert_eq!(g.lock_due(), Some(ms(500)));
        g.advance(ms(499), &mut log);
        assert!(log.take().is_empty());
        assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, v - 1)));
        // A shift along the stack: still on it, and the delay starts again (a move reset).
        assert!(cmd(&mut g, ms(499), Command::Shift(Dir::Left), &mut log));
        assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 2, v - 1)));
        assert!(g.grounded());
        assert_eq!(g.lock_due(), Some(ms(999)));
        // A turn: kicked a column left, its right arm still on the stack; the delay starts again.
        log.take();
        assert!(cmd(&mut g, ms(900), Command::Rotate(Turn::Cw), &mut log));
        assert_eq!(log.take(), vec![Event::Rotated { turn: Turn::Cw, kick: 1 }]);
        assert_eq!(g.active(), Some(at(Piece::T, Rot::Right, 1, v - 1)));
        assert!(g.grounded());
        assert_eq!(g.lock_due(), Some(ms(1_400)));
        assert_eq!(g.pieces(), 0, "nothing has locked");
        // Off the stack, over the open columns: it falls (no lock waits), a row a second from the move.
        assert!(cmd(&mut g, ms(1_300), Command::ShiftToWall(Dir::Left), &mut log));
        assert_eq!(g.active(), Some(at(Piece::T, Rot::Right, -1, v - 1)));
        assert!(!g.grounded());
        assert_eq!((g.lock_due(), g.next_deadline()), (None, Some(ms(2_300))));
        log.take();
        g.advance(ms(2_300), &mut log);
        assert_eq!(log.take(), vec![Event::Fell { rows: 1, soft: false }]);
        assert_eq!(g.active(), Some(at(Piece::T, Rot::Right, -1, v - 2)));
        // To the floor, and play goes on: the O enters over the stack, resting there with its whole delay too.
        assert!(cmd(&mut g, ms(2_400), Command::HardDrop, &mut log));
        let events = log.take();
        assert!(matches!(events[0], Event::Locked(r) if r.lines == 0 && r.hard_rows as i8 == v - 2), "{events:?}");
        assert_eq!(events[1..], [spawned(Piece::O, false, None), Event::Landed]);
        assert_eq!((g.phase(), g.lock_due()), (Phase::Falling, Some(ms(2_900))));
    }
}

#[test]
fn a_piece_that_enters_on_the_stack_and_stays_locks_only_after_its_lock_delay() {
    for rules in both_heights() {
        let v = rules.visible_rows as i8;
        // Left alone on the stack, it locks after its whole delay: wholly above the field, a lock out.
        let mut log = Log::default();
        let mut g = game(rules, Timing::default(), &[Piece::T, Piece::O], stack("...#######", v as u8), &mut log);
        log.take();
        g.advance(ms(499), &mut log);
        assert!(log.take().is_empty() && g.phase() == Phase::Falling);
        g.advance(ms(500), &mut log);
        let events = log.take();
        assert!(matches!(events[0], Event::Locked(r) if r.at == ms(500) && r.lines == 0), "{events:?}");
        assert_eq!(events[1..], [Event::ToppedOut(TopOut::LockOut)]);
    }
}

#[test]
fn a_piece_locked_part_in_the_field_plays_on_and_only_wholly_above_it_ends_the_game() {
    for rules in both_heights() {
        let v = rules.visible_rows as i8;
        // One row of room over a stack in columns 0 to 8: the T drops its row as it enters, its flat side in the
        // top visible row and its point over the field, resting on the stack. Taken to the left wall and left to
        // lock there after its delay, it plays on: the point stays over the field, and the O enters beside it.
        let mut log = Log::default();
        let mut g = game(rules, Timing::default(), &[Piece::T, Piece::O], stack("#########.", v as u8 - 1), &mut log);
        assert_eq!(log.take(), vec![spawned(Piece::T, false, None), Event::Landed]);
        assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, v - 2)));
        assert!(cmd(&mut g, ms(100), Command::ShiftToWall(Dir::Left), &mut log));
        assert_eq!((g.active(), g.lock_due()), (Some(at(Piece::T, Rot::Spawn, 0, v - 2)), Some(ms(600))));
        log.take();
        g.advance(ms(600), &mut log);
        let events = log.take();
        assert!(matches!(events[0], Event::Locked(r) if r.at == ms(600) && r.lines == 0), "{events:?}");
        assert_eq!(events[1..], [spawned(Piece::O, false, None), Event::Landed]);
        assert_eq!(g.phase(), Phase::Falling);
        assert_eq!(g.board().get(1, v).piece(), Some(Piece::T), "the point, over the field");
        assert_eq!(g.active(), Some(at(Piece::O, Rot::Spawn, 4, v - 1)));
        // Columns 3 to 6 standing to the top visible row: the I enters over them and cannot drop its row. Locked
        // there, wholly above the field, it ends the game.
        let mut g = game(rules, Timing::default(), &[Piece::I, Piece::O], stack("...####...", v as u8), &mut log);
        assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 3, v - 2)));
        log.take();
        assert!(cmd(&mut g, ms(10), Command::HardDrop, &mut log));
        let events = log.take();
        assert!(matches!(events[0], Event::Locked(r) if r.lines == 0), "{events:?}");
        assert_eq!(events[1..], [Event::ToppedOut(TopOut::LockOut)]);
    }
}

#[test]
fn a_lock_above_the_field_that_clears_back_under_its_top_plays_on() {
    // Row 21 full but for the T's flat side, the stack under it: the T locks with its point in row 22, over the
    // field, and the row its flat side fills clears: the point comes down into row 21 and the game goes on.
    let mut rows = vec!["###...####"];
    rows.extend(core::iter::repeat_n("#########.", 21));
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T, Piece::O], board(&rows), &mut log);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, 20)));
    log.take();
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    let events = log.take();
    assert!(matches!(events[0], Event::Locked(r) if r.lines == 1 && r.cleared == 1 << 21), "{events:?}");
    assert_eq!(events[1..], [Event::Collapsed { rows: 1 }, spawned(Piece::O, false, None), Event::Landed]);
    assert_eq!(g.phase(), Phase::Falling);
    assert_eq!(g.board().get(4, 21).piece(), Some(Piece::T), "the T's point, come down into the top visible row");
    assert!(g.board().get(4, 22).is_empty());
}

#[test]
fn a_piece_in_play_goes_no_higher_than_the_rows_over_the_field() {
    // Entering above, a turn whose only fitting kick would lift a cell past row 23 is refused, as a wall is.
    // The I lies in row 22 on a stack whose row 21 is full but for column 9; turning it right in place needs rows
    // 20 and 21 of column 5, the kicks two columns over (taken) or two rows up (rows 22 to 25: too high).
    let rows: Vec<&str> = core::iter::repeat_n("#########.", 22).collect();
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::I], board(&rows), &mut log);
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 3, 20)));
    assert!(!cmd(&mut g, ms(10), Command::Rotate(Turn::Cw), &mut log));
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 3, 20)));
    // (the old rule has no such ceiling: the last kick lifts it)
    let mut g = game(classic(), still(), &[Piece::I], board(&rows[2..]), &mut log);
    assert_eq!(g.active(), Some(at(Piece::I, Rot::Spawn, 3, 18)));
    assert!(cmd(&mut g, ms(10), Command::Rotate(Turn::Cw), &mut log));
}

#[test]
fn a_lock_wholly_above_the_field_is_a_lock_out() {
    // The old rule: a T resting on a column under the entry place is pushed up three rows by garbage: wholly
    // above the 22 visible rows, it locks out.
    let mut log = Log::default();
    let mut b = Board::new();
    for y in 0..19 {
        b.set(4, y, Cell::GARBAGE);
    }
    let mut g = game(classic(), still(), &[Piece::T], b.clone(), &mut log);
    cmd(&mut g, ms(5), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, 18)));
    g.add_garbage(ms(10), &[0, 0, 0], &mut log);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, 21)));
    log.take();
    cmd(&mut g, ms(20), Command::HardDrop, &mut log);
    let events = log.take();
    assert!(matches!(events[0], Event::Locked(r) if r.lines == 0));
    assert_eq!(events[1..], [Event::ToppedOut(TopOut::LockOut)]);
    assert_eq!(g.phase(), Phase::Over(TopOut::LockOut));
    // (two rows of garbage leave the T's lower row in the field: no lock out, though the next piece then has
    // no room)
    let mut g = game(classic(), still(), &[Piece::T, Piece::O], b, &mut log);
    cmd(&mut g, ms(5), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
    g.add_garbage(ms(10), &[0, 0], &mut log);
    log.take();
    cmd(&mut g, ms(20), Command::HardDrop, &mut log);
    assert_eq!(log.take()[1..], [Event::ToppedOut(TopOut::BlockOut)]);
}

/// Locked out only wholly above the field, the stack may stand in the rows over it, which the screen shows; rubble
/// that would lift any of it past them ends the game. Engines 3 to 5's stack never stood there but by rubble, and
/// rode on to the board's top.
#[test]
fn garbage_that_lifts_the_stack_past_the_rows_over_the_field_is_a_pushed_out() {
    // A block in row 23, the last row over the field (of 22): one row of rubble lifts it out of sight.
    let mut b = Board::new();
    b.set(0, 23, Cell::GARBAGE);
    let mut log = Log::default();
    let mut g = game(std_rules(), still(), &[Piece::T], b.clone(), &mut log);
    log.take();
    g.add_garbage(ms(10), &[5], &mut log);
    assert_eq!(log.take(), vec![Event::Garbage { rows: 1 }, Event::ToppedOut(TopOut::PushedOut)]);
    // (one row lower, it stays in sight)
    let mut lower = Board::new();
    lower.set(0, 22, Cell::GARBAGE);
    let mut g = game(std_rules(), still(), &[Piece::T], lower, &mut log);
    log.take();
    g.add_garbage(ms(10), &[5], &mut log);
    assert_eq!(log.take(), vec![Event::Garbage { rows: 1 }]);
    assert_eq!(g.phase(), Phase::Falling);
    // Engines 3 to 5: it rides on.
    let mut g = game(any_cell(), still(), &[Piece::T], b, &mut log);
    log.take();
    g.add_garbage(ms(10), &[5], &mut log);
    assert_eq!(log.take(), vec![Event::Garbage { rows: 1 }]);
}

#[test]
fn garbage_past_the_top_is_a_pushed_out() {
    // The stack: a block in the top row goes past it.
    let mut log = Log::default();
    let mut b = Board::new();
    b.set(0, 39, Cell::GARBAGE);
    let mut g = game(std_rules(), still(), &[Piece::T], b, &mut log);
    log.take();
    g.add_garbage(ms(10), &[5], &mut log);
    assert_eq!(log.take(), vec![Event::Garbage { rows: 1 }, Event::ToppedOut(TopOut::PushedOut)]);
    assert_eq!(g.phase(), Phase::Over(TopOut::PushedOut));

    // The piece, under the old rule: it rides up with the stack, and its top row may not pass row 39. (Entering
    // above, it rides no higher than the rows over the field: `garbage_lifts_a_piece_no_higher_than_the_rows_over_
    // the_field`.)
    let mut g = game(classic(), still(), &[Piece::T], Board::new(), &mut log);
    log.take();
    g.add_garbage(ms(10), &[3; 18], &mut log);
    assert_eq!(log.take(), vec![Event::Garbage { rows: 18 }]);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, 37)));
    g.add_garbage(ms(20), &[3], &mut log);
    assert_eq!(log.take(), vec![Event::Garbage { rows: 1 }, Event::ToppedOut(TopOut::PushedOut)]);
}

// ---- restart_board and stop

#[test]
fn restart_board_after_a_top_out_plays_on() {
    let mut log = Log::default();
    let mut b = Board::new();
    b.set(4, 22, Cell::GARBAGE);
    b.set(4, 21, Cell::GARBAGE);
    let first = [Piece::T, Piece::I, Piece::L];
    let mut g = Game::with_board(std_rules(), still(), seed_for(std_rules().randomizer, &first), 0, b);
    // (the block out swallowed the T; the queue goes on from the I)
    g.advance(0, &mut log);
    assert_eq!(g.phase(), Phase::Over(TopOut::BlockOut));
    log.take();
    g.restart_board(ms(500), Board::new(), &mut log);
    assert_eq!(log.take(), vec![Event::BoardRestarted, spawned(Piece::I, false, None)]);
    assert_eq!((g.phase(), g.combo(), g.streak()), (Phase::Falling, None, 0));
    assert!(g.board().is_empty());
    assert_eq!(g.next(0), Piece::L);
}

#[test]
fn restart_board_keeps_hold_and_the_queue_and_ends_the_chains() {
    let mut log = Log::default();
    let b = board(&["###....###"]);
    let first = [Piece::I, Piece::S, Piece::Z, Piece::J];
    let mut g = game(std_rules(), still(), &first, b, &mut log);
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    assert_eq!(g.combo(), Some(0));
    cmd(&mut g, ms(20), Command::Hold, &mut log);
    log.take();
    // (at any time: the piece in play goes, and the queue's next enters on the new board)
    g.restart_board(ms(30), board(&["#........#"]), &mut log);
    assert_eq!(log.take(), vec![Event::BoardRestarted, spawned(Piece::J, false, None)]);
    assert_eq!((g.hold(), g.hold_available(), g.combo(), g.streak()), (Some(Piece::S), true, None, 0));
    assert_eq!(show(g.board(), 1), vec!["#........#"]);
}

#[test]
fn restart_board_before_the_start_only_replaces_the_board() {
    let mut log = Log::default();
    let mut g = Game::new(std_rules(), still(), 1, ms(100));
    g.restart_board(ms(50), board(&["#........."]), &mut log);
    assert_eq!(log.take(), vec![Event::BoardRestarted]);
    assert_eq!(g.phase(), Phase::Ready);
    g.advance(ms(100), &mut log);
    assert_eq!(g.phase(), Phase::Falling);
    assert!(!g.board().get(0, 0).is_empty());
}

// ---- the coach's calls (game-play's Escuela): pieces put ahead, the board emptied under the piece in play

#[test]
fn put_next_deals_the_pieces_asked_for_ahead_of_the_randomizer() {
    let mut log = Log::default();
    let first = [Piece::T, Piece::I, Piece::L, Piece::S];
    let mut g = game(std_rules(), still(), &first, Board::new(), &mut log);
    g.put_next(0, Piece::O);
    g.put_next(1, Piece::O);
    // (out of the previews' reach: nothing)
    g.put_next(PREVIEW_MAX, Piece::Z);
    assert_eq!((g.next(0), g.next(1), g.next(2)), (Piece::O, Piece::O, Piece::S));
    log.take();
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    assert_eq!(log.take()[1..], [spawned(Piece::O, false, None)]);
    cmd(&mut g, ms(20), Command::HardDrop, &mut log);
    assert_eq!(log.take()[1..], [spawned(Piece::O, false, None)]);
    // (behind them, the randomizer's pieces as it dealt them)
    assert_eq!(g.next(0), Piece::S);
    // Before the start, the first piece too.
    let mut g = Game::new(std_rules(), still(), seed_for(std_rules().randomizer, &first), ms(100));
    g.put_next(0, Piece::J);
    g.advance(ms(100), &mut log);
    assert_eq!(g.active().map(|a| a.piece), Some(Piece::J));
}

#[test]
fn clear_board_empties_the_field_and_the_piece_in_play_stays() {
    // A T resting on a plateau, its lock delay running: the plateau goes, the T stays where it is and falls again
    // (gravity from this moment), with no new piece.
    let b = board(&["#########.", "#########.", "#########.", "#########."]);
    let mut log = Log::default();
    let timing = Timing { gravity: game_core::Gravity::Every(ms(100)), ..Timing::default() };
    let mut g = game(std_rules(), timing, &[Piece::T, Piece::O], b, &mut log);
    cmd(&mut g, ms(10), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
    cmd(&mut g, ms(20), Command::SoftDrop(None), &mut log);
    let rest = g.active().unwrap();
    assert!(g.grounded() && g.lock_due().is_some());
    log.take();
    g.clear_board(ms(30), &mut log);
    assert_eq!(log.take(), vec![Event::BoardRestarted]);
    assert!(g.board().is_empty());
    assert_eq!((g.active(), g.lock_due(), g.next_deadline()), (Some(rest), None, Some(ms(130))));
    assert_eq!((g.phase(), g.next(0), g.pieces()), (Phase::Falling, Piece::O, 0));
    // A piece in the air keeps its fall as it was.
    let mut g = game(std_rules(), timing, &[Piece::T], board(&["#........."]), &mut log);
    let due = g.next_deadline();
    log.take();
    g.clear_board(ms(50), &mut log);
    assert_eq!(log.take(), vec![Event::BoardRestarted]);
    assert_eq!(g.next_deadline(), due);
    // (after the end, nothing)
    let mut over = Board::new();
    over.set(4, 22, Cell::GARBAGE);
    let mut g = game(std_rules(), still(), &[Piece::T], over, &mut log);
    log.take();
    g.clear_board(ms(10), &mut log);
    assert!(log.take().is_empty() && !g.board().is_empty());
}

#[test]
fn the_rules_answer_with_the_games_own_entry_fit_and_turns() {
    // On an empty field and on a stack, each piece's entry and every turn by the rules are what the game does.
    for b in [Board::new(), board(&["....##....", "...####...", "..######.."])] {
        for rules in [std_rules(), Rules { half_turns: false, kicks: game_core::Kicks::None, ..Rules::default() }] {
            for p in Piece::ALL {
                let mut log = Log::default();
                let g = game(rules, still(), &[p], b.clone(), &mut log);
                let (x, y) = rules.entry_place(p);
                let entered = rules.entry_drop(&b, at(p, Rot::Spawn, x, y));
                assert_eq!(g.active(), Some(entered), "{p:?}");
                for turn in [Turn::Cw, Turn::Ccw, Turn::Half] {
                    let mut h = g.clone();
                    let turned = cmd(&mut h, ms(10), Command::Rotate(turn), &mut log);
                    let by_rules = rules.turned(&b, entered, turn);
                    assert_eq!(turned, by_rules.is_some(), "{p:?} {turn:?}");
                    if let Some((a, _)) = by_rules {
                        assert_eq!(h.active(), Some(a), "{p:?} {turn:?}");
                        assert!(rules.fits(&b, &a));
                    }
                }
            }
        }
    }
}

#[test]
fn stop_ends_the_game_and_keeps_a_top_out() {
    let mut log = Log::default();
    let mut g = game(std_rules(), Timing::default(), &[Piece::T], Board::new(), &mut log);
    g.stop(ms(2_500));
    assert_eq!((g.phase(), g.next_deadline(), g.now()), (Phase::Stopped, None, ms(2_500)));
    assert_eq!(g.active().map(|a| a.y), Some(18), "the piece stays where it was, two rows down");
    log.take();
    assert!(!cmd(&mut g, ms(3_000), Command::Shift(Dir::Left), &mut log));
    g.restart_board(ms(3_000), Board::new(), &mut log);
    g.add_garbage(ms(3_000), &[0], &mut log);
    assert!(log.take().is_empty());
    assert_eq!(g.phase(), Phase::Stopped);

    let mut b = Board::new();
    b.set(4, 22, Cell::GARBAGE);
    let mut g = game(std_rules(), still(), &[Piece::T], b, &mut log);
    g.stop(ms(10));
    assert_eq!(g.phase(), Phase::Over(TopOut::BlockOut));
}
