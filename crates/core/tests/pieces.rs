//! Pieces entering and leaving: hold, initial rotation and hold, entry and clear delays, the three top outs,
//! restart_board and stop (DESIGN.md 5.2, 5.3).

mod common;

use common::*;
use game_core::{
    Board, Cell, Command, Dir, Event, Game, HeldInput, Phase, Piece, Rot, Rules, SoftDrop, Timing, TopOut, Turn,
};

fn spawned(piece: Piece, from_hold: bool, initial_turn: Option<Turn>) -> Event {
    Event::Spawned { piece, from_hold, initial_turn }
}

// ---- hold

#[test]
fn hold_swaps_once_per_piece() {
    let mut log = Log::default();
    let first = [Piece::T, Piece::L, Piece::S];
    let mut g = game(Rules::default(), still(), &first, Board::new(), &mut log);
    log.take();
    assert!(g.hold_available());
    cmd(&mut g, ms(5), Command::Rotate(Turn::Cw), &mut log);
    cmd(&mut g, ms(6), Command::Shift(Dir::Left), &mut log);
    log.take();
    // (an empty hold takes the piece, and the queue's next enters)
    assert!(cmd(&mut g, ms(10), Command::Hold, &mut log));
    assert_eq!(log.take(), vec![Event::Held { piece: Piece::T }, spawned(Piece::L, true, None)]);
    assert_eq!((g.hold(), g.hold_available()), (Some(Piece::T), false));
    assert_eq!(g.active(), Some(at(Piece::L, Rot::Spawn, 3, 19)));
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
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, 19)));
    assert_eq!(g.hold(), Some(Piece::S));
    assert_eq!(g.spawns(), 4);
    assert_eq!(g.pieces(), 1);
}

#[test]
fn hold_off_in_the_rules_refuses() {
    let mut log = Log::default();
    let rules = Rules { hold: false, ..Rules::default() };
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
    let mut g = game(Rules::default(), timing, &[Piece::T, Piece::I], Board::new(), &mut log);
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
    Rules { initial_rotation: true, initial_hold: true, ..Rules::default() }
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
        assert_eq!(g.active(), Some(at(Piece::J, rot, 3, 19)));
    }
    // (off in the rules, or a half turn when half turns are off: the piece enters unturned)
    let mut log = Log::default();
    let held = HeldInput { turn: Some(Turn::Cw), hold: true };
    let g = held_game(Rules::default(), &[Piece::J], Board::new(), held, &mut log);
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
    // A block under the T's middle: standing it up in place would need that cell, so it enters flat.
    let mut b = Board::new();
    b.set(4, 19, Cell::GARBAGE);
    let mut log = Log::default();
    let held = HeldInput { turn: Some(Turn::Cw), hold: false };
    let g = held_game(irs(), &[Piece::T], b, held, &mut log);
    assert_eq!(log.take(), vec![spawned(Piece::T, false, None), Event::Landed]);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Spawn, 3, 19)));
}

#[test]
fn an_initial_turn_can_save_a_piece_from_a_block_out() {
    // A block where the flat T's left end goes: the T stood up does not need that cell.
    let mut b = Board::new();
    b.set(3, 20, Cell::GARBAGE);
    let mut log = Log::default();
    let g = held_game(irs(), &[Piece::T], b.clone(), HeldInput { turn: Some(Turn::Cw), hold: false }, &mut log);
    assert_eq!(g.phase(), Phase::Falling);
    assert_eq!(g.active(), Some(at(Piece::T, Rot::Right, 3, 19)));
    let g = held_game(irs(), &[Piece::T], b, HeldInput::default(), &mut log);
    assert_eq!(g.phase(), Phase::Over(TopOut::BlockOut));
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
    assert_eq!(g.active(), Some(at(Piece::Z, Rot::Left, 3, 19)));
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
    let mut g = game(Rules::default(), still(), &[Piece::T, Piece::O], Board::new(), &mut log);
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
    let mut g = game(Rules::default(), timing, &[Piece::T, Piece::O], Board::new(), &mut log);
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
    let mut g = game(Rules::default(), timing, &[Piece::I, Piece::O], b, &mut log);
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
    let mut g = game(Rules::default(), still(), &[Piece::I, Piece::O], b, &mut log);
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
    let mut g = Game::new(Rules::default(), still(), seed_for(Rules::default().randomizer, &[Piece::L]), ms(1_000));
    assert!(!cmd(&mut g, ms(999), Command::Shift(Dir::Left), &mut log));
    assert!(cmd(&mut g, ms(1_000), Command::Shift(Dir::Left), &mut log));
    assert_eq!(log.take(), vec![spawned(Piece::L, false, None), Event::Shifted { dir: Dir::Left, columns: 1 }]);
}

#[test]
fn a_time_before_now_changes_nothing() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), Timing::default(), &[Piece::L], Board::new(), &mut log);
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
    let mut log = Log::default();
    let mut b = Board::new();
    b.set(4, 21, Cell::GARBAGE);
    let mut g = game(Rules::default(), still(), &[Piece::T], b, &mut log);
    assert_eq!(log.take(), vec![Event::ToppedOut(TopOut::BlockOut)]);
    assert_eq!((g.phase(), g.active(), g.next_deadline()), (Phase::Over(TopOut::BlockOut), None, None));
    // (nothing acts after the end)
    for c in [Command::Shift(Dir::Left), Command::Hold, Command::HardDrop, Command::SoftDrop(Some(SoftDrop::Instant))] {
        assert!(!cmd(&mut g, ms(10), c, &mut log));
    }
    g.add_garbage(ms(20), &[1], &mut log);
    assert!(log.take().is_empty());
}

#[test]
fn a_block_out_after_a_lock() {
    // A column of garbage up to row 19 under the entry place: the first T locks on it and the next has no room.
    let mut log = Log::default();
    let mut b = Board::new();
    for y in 0..20 {
        b.set(4, y, Cell::GARBAGE);
    }
    let mut g = game(Rules::default(), still(), &[Piece::T, Piece::L], b, &mut log);
    log.take();
    cmd(&mut g, ms(10), Command::HardDrop, &mut log);
    let events = log.take();
    assert!(matches!(events[0], Event::Locked(r) if r.hard_rows == 0));
    assert_eq!(events[1..], [Event::ToppedOut(TopOut::BlockOut)]);
    assert_eq!(g.pieces(), 1);
}

#[test]
fn a_lock_wholly_above_the_field_is_a_lock_out() {
    // A T resting on a column under the entry place is pushed up three rows by garbage: wholly above the 22
    // visible rows, it locks out.
    let mut log = Log::default();
    let mut b = Board::new();
    for y in 0..19 {
        b.set(4, y, Cell::GARBAGE);
    }
    let mut g = game(Rules::default(), still(), &[Piece::T], b.clone(), &mut log);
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
    let mut g = game(Rules::default(), still(), &[Piece::T, Piece::O], b, &mut log);
    cmd(&mut g, ms(5), Command::SoftDrop(Some(SoftDrop::Instant)), &mut log);
    g.add_garbage(ms(10), &[0, 0], &mut log);
    log.take();
    cmd(&mut g, ms(20), Command::HardDrop, &mut log);
    assert_eq!(log.take()[1..], [Event::ToppedOut(TopOut::BlockOut)]);
}

#[test]
fn garbage_past_the_top_is_a_pushed_out() {
    // The stack: a block in the top row goes past it.
    let mut log = Log::default();
    let mut b = Board::new();
    b.set(0, 39, Cell::GARBAGE);
    let mut g = game(Rules::default(), still(), &[Piece::T], b, &mut log);
    log.take();
    g.add_garbage(ms(10), &[5], &mut log);
    assert_eq!(log.take(), vec![Event::Garbage { rows: 1 }, Event::ToppedOut(TopOut::PushedOut)]);
    assert_eq!(g.phase(), Phase::Over(TopOut::PushedOut));

    // The piece: it rides up with the stack, and its top row may not pass row 39.
    let mut g = game(Rules::default(), still(), &[Piece::T], Board::new(), &mut log);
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
    b.set(4, 21, Cell::GARBAGE);
    b.set(4, 20, Cell::GARBAGE);
    let first = [Piece::T, Piece::I, Piece::L];
    let mut g = Game::with_board(Rules::default(), still(), seed_for(Rules::default().randomizer, &first), 0, b);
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
    let mut g = game(Rules::default(), still(), &first, b, &mut log);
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
    let mut g = Game::new(Rules::default(), still(), 1, ms(100));
    g.restart_board(ms(50), board(&["#........."]), &mut log);
    assert_eq!(log.take(), vec![Event::BoardRestarted]);
    assert_eq!(g.phase(), Phase::Ready);
    g.advance(ms(100), &mut log);
    assert_eq!(g.phase(), Phase::Falling);
    assert!(!g.board().get(0, 0).is_empty());
}

#[test]
fn stop_ends_the_game_and_keeps_a_top_out() {
    let mut log = Log::default();
    let mut g = game(Rules::default(), Timing::default(), &[Piece::T], Board::new(), &mut log);
    g.stop(ms(2_500));
    assert_eq!((g.phase(), g.next_deadline(), g.now()), (Phase::Stopped, None, ms(2_500)));
    assert_eq!(g.active().map(|a| a.y), Some(17), "the piece stays where it was, two rows down");
    log.take();
    assert!(!cmd(&mut g, ms(3_000), Command::Shift(Dir::Left), &mut log));
    g.restart_board(ms(3_000), Board::new(), &mut log);
    g.add_garbage(ms(3_000), &[0], &mut log);
    assert!(log.take().is_empty());
    assert_eq!(g.phase(), Phase::Stopped);

    let mut b = Board::new();
    b.set(4, 21, Cell::GARBAGE);
    let mut g = game(Rules::default(), still(), &[Piece::T], b, &mut log);
    g.stop(ms(10));
    assert_eq!(g.phase(), Phase::Over(TopOut::BlockOut));
}
