//! The session loop with the real rules and handling (DESIGN.md 7.2, 7.3): countdown, inputs, held input for the
//! next piece, statistics, notices, the end of a run.

mod common;

use common::*;
use game_core::{Phase, Piece, Rot, Spin, ENGINE_VERSION, MS, SECOND};
use game_handling::Action;
use game_play::modes::ModeId;
use game_play::records::RuleSet;
use game_play::session::{End, Session, Status};
use game_play::settings::SettingId;

#[test]
fn counts_down_then_the_first_piece_enters() {
    let mut s = Session::new(start(ModeId::Carrera, 1, 7, &[]));
    assert_eq!(s.status(), Status::Countdown);
    assert_eq!(s.view().countdown_left, Some(Session::COUNTDOWN));
    assert!(s.view().active.is_none());
    s.advance(400 * MS);
    assert_eq!(s.view().countdown_left, Some(600 * MS));
    assert_eq!(s.view().hud.time, 0);
    s.advance(SECOND);
    assert_eq!(s.status(), Status::Playing);
    assert_eq!(s.view().countdown_left, None);
    assert!(s.view().active.is_some());
    assert_eq!(s.view().hud.time, 0, "play time starts at the first piece");
    s.advance(SECOND + 1_500 * MS);
    assert_eq!(s.view().hud.time, 1_500 * MS);
    assert_eq!(s.view().next.iter().filter(|p| p.is_some()).count(), 5);
}

#[test]
fn without_a_countdown_the_first_piece_enters_at_once() {
    let mut st = start(ModeId::Carrera, 1, 7, &[]);
    st.countdown = false;
    let mut s = Session::new(st);
    assert_eq!(s.status(), Status::Playing);
    s.advance(0);
    assert!(s.view().active.is_some());
}

#[test]
fn a_direction_held_through_the_countdown_moves_the_first_piece_to_the_wall() {
    // ARR 0 (instant): the charged direction sends each new piece to the wall.
    let mut s = Session::new(start(ModeId::Carrera, 1, 7, &[(SettingId::Arr, 0)]));
    s.press(200 * MS, Action::Right);
    s.advance(SECOND);
    let a = s.view().active.unwrap();
    assert_eq!(a.cells().iter().map(|c| c.0).max(), Some(9), "{a:?}");
    s.release(SECOND + 10 * MS, Action::Right);
    s.press(SECOND + 20 * MS, Action::HardDrop);
    let b = s.view().active.unwrap();
    assert_ne!(b, a);
    assert!(b.cells().iter().map(|c| c.0).max() < Some(9), "a released direction no longer moves new pieces");
}

/// The columns the piece in play covers, left and right.
fn span(s: &Session) -> (i8, i8) {
    let a = s.view().active.expect("a piece in play");
    let xs = a.cells().map(|c| c.0);
    (*xs.iter().min().unwrap(), *xs.iter().max().unwrap())
}

#[test]
fn from_engine_5_das_counts_frames_and_older_engines_keep_their_microseconds() {
    // A press at 1,005 ms with DAS 100 (ARR instant). Engine 4 charges 100 ms on, at 1,105 ms. Engine 5 waits six
    // frames from the first at or after the press (frame 61, at 1,016.7 ms): frame 67, at 1,116.7 ms.
    let right_after = |engine: u16, t: u64| {
        let mut s = Session::with_engine(start(ModeId::Carrera, 1, 7, &[]), engine);
        s.advance(SECOND);
        s.press(SECOND + 5 * MS, Action::Right);
        s.advance(t);
        span(&s).1
    };
    assert!(right_after(4, 1_104 * MS) < 9);
    assert_eq!(right_after(4, 1_105 * MS), 9);
    assert!(right_after(5, 1_116 * MS) < 9);
    assert_eq!(right_after(5, 1_117 * MS), 9);
    assert_eq!(game_handling::frame_time(67), 1_116_666);
}

#[test]
fn a_direction_pressed_before_a_piece_enters_moves_it_one_column_as_it_enters() {
    // (DAS 100, ARR instant by default; the first piece enters at the end of the 1 s countdown)
    let plain = |engine: u16| {
        let mut s = Session::with_engine(start(ModeId::Carrera, 1, 7, &[]), engine);
        s.advance(SECOND);
        span(&s)
    };
    let at_entry = plain(ENGINE_VERSION);
    let pressed = |engine: u16, release: Option<u64>| {
        let mut s = Session::with_engine(start(ModeId::Carrera, 1, 7, &[]), engine);
        s.press(SECOND - 30 * MS, Action::Right);
        if let Some(r) = release {
            s.release(r * MS, Action::Right);
        }
        s.advance(SECOND);
        let entered = span(&s);
        s.advance(SECOND + 100 * MS);
        (entered, span(&s))
    };
    // Still held as it enters, not yet past DAS: one column now, the wall once DAS is past (six frames from the first
    // at or after the press at 970 ms: frame 59, so frame 65, at 1,083 ms).
    let (entered, later) = pressed(ENGINE_VERSION, None);
    assert_eq!(entered, (at_entry.0 + 1, at_entry.1 + 1));
    assert_eq!(later.1, 9);
    // Let go before the piece entered: nothing (a press for a piece not yet seen does not move it).
    let (entered, later) = pressed(ENGINE_VERSION, Some(990));
    assert_eq!((entered, later), (at_entry, at_entry));
    // A tap across the entry (pressed before, let go after, under DAS): the one column.
    let (entered, later) = pressed(ENGINE_VERSION, Some(1_020));
    assert_eq!((entered, later), ((at_entry.0 + 1, at_entry.1 + 1), (at_entry.0 + 1, at_entry.1 + 1)));
    // Engine 3 plays its runs back as recorded: the early press moved nothing until DAS.
    assert_eq!(plain(3), at_entry);
    let (entered, later) = pressed(3, Some(1_020));
    assert_eq!((entered, later), (at_entry, at_entry));
}

#[test]
fn engine_7s_arcade_drops_without_locking_and_soft_drop_locks_a_piece_on_the_stack() {
    let mut s = Session::with_engine(start(ModeId::Carrera, 1, 7, &[(SettingId::ControlStyle, 1)]), OLD_ARCADE);
    s.advance(SECOND);
    let first = s.view().active.unwrap();
    s.press(SECOND + 10 * MS, Action::HardDrop);
    s.release(SECOND + 20 * MS, Action::HardDrop);
    // Down on the floor and still in play: it can still slide, and its lock delay runs.
    assert_eq!(s.game().pieces(), 0);
    assert!(s.game().grounded());
    let landed = s.view().active.unwrap();
    assert_eq!(landed.piece, first.piece);
    assert!(landed.y < first.y);
    s.press(SECOND + 30 * MS, Action::Left);
    s.release(SECOND + 40 * MS, Action::Left);
    assert_eq!(s.view().active.unwrap().x, landed.x - 1);
    // Soft drop locks it at once.
    s.press(SECOND + 50 * MS, Action::SoftDrop);
    assert_eq!(s.game().pieces(), 1);
    // Held, it takes the next piece down and locks it the moment it lands: never seen resting on the stack.
    let mut t = SECOND + 51 * MS;
    while s.game().pieces() == 1 && t < 10 * SECOND {
        s.advance(t);
        assert!(!s.game().grounded() || s.game().pieces() > 1, "at {t}");
        t += MS;
    }
    assert_eq!(s.game().pieces(), 2);
    // The standard style: the hard drop key locks, and a piece on the stack waits for its lock delay.
    let mut s = Session::new(start(ModeId::Carrera, 1, 7, &[]));
    s.advance(SECOND);
    s.press(SECOND + 10 * MS, Action::HardDrop);
    assert_eq!(s.game().pieces(), 1);
    s.press(SECOND + 20 * MS, Action::SoftDrop);
    let mut grounded = 0;
    let mut t = SECOND + 21 * MS;
    while s.game().pieces() == 1 && t < 10 * SECOND {
        s.advance(t);
        grounded += s.game().grounded() as u32;
        t += MS;
    }
    assert!(grounded >= 400, "rested {grounded} ms");
}

#[test]
fn a_rotation_held_as_a_piece_enters_turns_it_with_initial_rotation() {
    for (irs, want) in [(1, Rot::Right), (0, Rot::Spawn)] {
        let mut s = Session::new(start(ModeId::Carrera, 1, 11, &[(SettingId::InitialRotation, irs)]));
        s.press(500 * MS, Action::RotateCw);
        s.advance(SECOND);
        let a = s.view().active.unwrap();
        if a.piece != Piece::O {
            assert_eq!(a.rot, want, "initial rotation {irs}");
        }
    }
}

#[test]
fn hold_held_as_a_piece_enters_swaps_it_with_initial_hold() {
    let mut s = Session::new(start(ModeId::Carrera, 1, 11, &[(SettingId::InitialHold, 1)]));
    let first = s.game().next(0);
    s.press(500 * MS, Action::Hold);
    s.advance(SECOND);
    assert_eq!(s.view().hold, Some(first));
    assert_ne!(s.view().active.map(|a| a.piece), Some(first));
}

#[test]
fn inputs_are_logged_in_whole_milliseconds_and_counted() {
    let mut s = Session::new(start(ModeId::Carrera, 1, 7, &[]));
    s.advance(SECOND);
    s.press(SECOND + 250 * MS + 7, Action::HardDrop);
    s.release(SECOND + 260 * MS, Action::HardDrop);
    // (a release of a key not held is not logged)
    s.release(SECOND + 270 * MS, Action::Left);
    let ev = &s.replay().events;
    assert_eq!(ev.len(), 2);
    assert_eq!(ev[0].t, SECOND + 250 * MS);
    assert_eq!(s.stats().presses, 1);
    assert_eq!(s.stats().pieces, 1);
    let h = s.view().hud;
    assert_eq!((h.pieces, h.kpp_x100), (1, 100));
    // An input earlier than the session's clock happens at the clock.
    s.advance(SECOND + 400 * MS + 500);
    s.press(SECOND + 300 * MS, Action::Left);
    assert_eq!(s.replay().events.last().unwrap().t, SECOND + 401 * MS);
}

#[test]
fn an_earlier_advance_does_nothing() {
    let mut s = Session::new(start(ModeId::Carrera, 1, 7, &[]));
    s.advance(5 * SECOND);
    let before = s.game().digest();
    s.advance(3 * SECOND);
    assert_eq!(s.now(), 5 * SECOND);
    assert_eq!(s.game().digest(), before);
}

#[test]
fn the_view_follows_the_looks_and_rules() {
    let s = Session::new(start(ModeId::Carrera, 1, 7, &[(SettingId::Previews, 2), (SettingId::Ghost, 0)]));
    let mut s2 = Session::new(start(ModeId::Carrera, 1, 7, &[(SettingId::FieldHeight, 1), (SettingId::Hold, 0)]));
    assert_eq!(s.view().next.iter().filter(|p| p.is_some()).count(), 2);
    s2.advance(SECOND);
    let v = s2.view();
    assert_eq!(v.visible_rows, 24);
    assert!(!v.hold_enabled);
    assert!(v.ghost.is_some());
    let mut s = s;
    s.advance(SECOND);
    assert!(s.view().ghost.is_none(), "ghost off hides it");
    assert!(s.view().active.is_some());
}

#[test]
fn a_bot_race_finishes_at_its_goal() {
    let mut s = Session::new(start(ModeId::Carrera, 0, 3, &[]));
    bot_play(&mut s, 0, 10 * MINUTE, 50 * MS);
    let o = s.outcome().expect("the race ended").clone();
    assert_eq!(o.end, End::Goal);
    assert!(o.ranked && o.rules == RuleSet::Standard);
    assert!(o.lines >= 20 && o.lines < 24);
    assert_eq!(o.time, s.stats().time);
    assert!(o.time > 0);
    assert_eq!(s.view().hud.lines_goal, Some(20));
    assert_eq!(s.status(), Status::Finished);
    assert_eq!(s.game().phase(), Phase::Stopped);
    let st = s.stats();
    assert_eq!(st.singles + 2 * st.doubles + 3 * st.triples + 4 * st.quads, st.lines);
    assert_eq!(st.pieces, s.game().pieces());
    assert!(st.pps_x100() > 0);
    // Inputs after the end are not taken.
    let n = s.replay().events.len();
    s.press(o.time + 5 * SECOND, Action::HardDrop);
    assert_eq!(s.replay().events.len(), n);
    assert!(s.replay().verify());
    assert!(s.replay_valid());
}

#[test]
fn a_quit_enters_nothing_and_ends_at_once() {
    let mut s = Session::new(start(ModeId::Vela, 1, 5, &[]));
    bot_play(&mut s, 0, 20 * SECOND, 50 * MS);
    s.quit(21 * SECOND);
    let o = s.outcome().unwrap();
    assert_eq!((o.end, o.ranked), (End::Quit, false));
    assert_eq!(o.time, 20 * SECOND);
    assert_eq!(s.game().phase(), Phase::Stopped);
    // A second quit, or more time, changes nothing.
    let d = s.game().digest();
    s.quit(30 * SECOND);
    s.advance(40 * SECOND);
    assert_eq!(s.game().digest(), d);
    assert_eq!(s.next_deadline(), None);
    assert!(s.replay().verify(), "a quit run plays back to the same end");
}

#[test]
fn pausing_lets_every_key_go_in_the_log() {
    let mut s = Session::new(start(ModeId::Carrera, 1, 7, &[]));
    s.advance(SECOND);
    s.press(SECOND + 10 * MS, Action::Left);
    s.press(SECOND + 20 * MS, Action::SoftDrop);
    s.release_all(SECOND + 30 * MS);
    let ev = &s.replay().events;
    assert_eq!(ev.len(), 4);
    assert!(ev[2..].iter().all(|e| !e.down && e.t == SECOND + 30 * MS));
    assert_eq!(s.game().soft_drop(), None);
}

#[test]
fn clear_notices_name_notable_clears() {
    // The bot clears lines; every notice it earns names a quad, a twist, a combo, a streak or a clean board, and
    // their serials count up.
    let mut s = Session::new(start(ModeId::Carrera, 2, 21, &[]));
    let mut t = 0;
    let mut last_serial = 0;
    let mut seen = 0;
    while t < 4 * MINUTE && s.status() != Status::Finished {
        t = bot_play(&mut s, t, t + 2 * SECOND, 50 * MS);
        if let Some(n) = s.view().notice {
            if n.serial != last_serial {
                assert!(n.serial > last_serial);
                assert!(n.lines >= 4 || n.spin != Spin::None || n.combo > 0 || n.streak >= 2 || n.clean_board, "{n:?}");
                last_serial = n.serial;
                seen += 1;
            }
        }
    }
    assert!(seen > 0, "a 100-line race earns some words");
}

/// Two inputs on one action held at a pause: `release_all` lets both go (two releases in the replay), so the
/// action is not held after it, and the replay plays the run back.
#[test]
fn release_all_lets_go_of_every_input_that_holds_an_action() {
    let mut s = Session::new(start(ModeId::Carrera, 0, 5, &[]));
    s.advance(SECOND);
    s.press(SECOND + 10 * MS, Action::SoftDrop);
    s.press(SECOND + 20 * MS, Action::SoftDrop);
    s.press(SECOND + 30 * MS, Action::Left);
    s.release_all(SECOND + 100 * MS);
    assert!(s.held().is_empty());
    let releases = s.replay().events.iter().filter(|e| !e.down && e.action == Action::SoftDrop).count();
    assert_eq!(releases, 2);
    // (a later real release of either key is nothing)
    let n = s.replay().events.len();
    s.release(SECOND + 200 * MS, Action::SoftDrop);
    assert_eq!(s.replay().events.len(), n);
    s.quit(2 * SECOND);
    assert!(s.replay().verify());
}

/// Two keys on one turn, rolled (the second down before the first comes up): two turns.
#[test]
fn two_keys_rolled_on_one_turn_turn_twice() {
    let mut s = Session::new(start(ModeId::Taller, 0, 3, &[(SettingId::TallerGravity, 0)]));
    s.advance(SECOND);
    let before = s.game().active().unwrap();
    s.press(SECOND + 100 * MS, Action::RotateCw);
    s.press(SECOND + 130 * MS, Action::RotateCw);
    s.release(SECOND + 160 * MS, Action::RotateCw);
    s.release(SECOND + 170 * MS, Action::RotateCw);
    let after = s.game().active().unwrap();
    assert_eq!(after.rot as u8, (before.rot as u8 + 2) % 4);
    assert!(s.held().is_empty());
}
