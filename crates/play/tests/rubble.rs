//! Rubble from outside (engine 7, DESIGN.md 17.2): given at a time, it enters through the game's own rubble rules,
//! and the replay alone plays it back to its digest; an older engine's replay is the same bytes as before.

mod common;

use common::*;
use game_core::{Micros, Phase, Piece, Rng, COLS, ENGINE_VERSION, MS, SECOND};
use game_handling::Action;
use game_play::modes::ModeId;
use game_play::replay::{OutsideEvent, Replay};
use game_play::session::{Session, Status};
use game_play::settings::SettingId;

/// Random play with rubble given at random times: returns the run's replay, the run quit if it had not ended.
fn run_with_rubble(mode: ModeId, seed: u64) -> (Session, Replay) {
    let mut s = Session::new(start(mode, 0, seed, &[]));
    let mut rng = Rng::new(seed, 9);
    let mut t: Micros = 0;
    while t < 40 * SECOND && s.status() != Status::Finished {
        t += rng.below(400) as Micros * MS;
        match rng.below(8) {
            0 => {
                let rows = 1 + rng.below(4) as u8;
                assert!(s.add_rubble(t, rows, rng.below(COLS as u32) as u8) || s.status() == Status::Finished);
            }
            1..=5 => {
                s.advance(t);
                if let Some(keys) = plan(s.game(), t) {
                    tap(&mut s, t, &keys);
                }
            }
            _ => {
                let a = Action::ALL[rng.below(8) as usize];
                s.press(t, a);
                s.release(t + rng.below(150) as Micros * MS, a);
            }
        }
    }
    if s.outcome().is_none() {
        s.quit(t + MS);
    }
    let r = s.replay().clone();
    (s, r)
}

#[test]
fn rubble_from_outside_plays_back_from_the_replay_alone() {
    let mut given = 0;
    for (i, mode) in [ModeId::Carrera, ModeId::Vela, ModeId::Tierra, ModeId::Cripta, ModeId::Ofrenda].iter().enumerate()
    {
        for k in 0..12u64 {
            let (s, r) = run_with_rubble(*mode, 1_000 * i as u64 + k);
            given += r.outside.len();
            assert_eq!(r.header.engine, ENGINE_VERSION);
            assert_eq!(r.header.digest, s.game().digest());
            assert!(r.verify(), "{mode:?} {k}: the replay does not play back");
            let mut bytes = Vec::new();
            r.encode(&mut bytes);
            assert_eq!(Replay::decode(&bytes).as_ref(), Some(&r), "{mode:?} {k}");
            // (numbered in order, each after the key events logged before it)
            for (n, e) in r.outside.iter().enumerate() {
                assert_eq!(e.number, n as u32);
                assert!(e.after as usize <= r.events.len());
            }
        }
    }
    assert!(given > 100, "only {given} rubble events");
}

#[test]
fn rubble_enters_at_once_with_its_hole_and_a_piece_in_play_rides_up() {
    let mut s = Session::new(start(ModeId::Carrera, 1, 3, &[]));
    s.advance(1_200 * MS);
    let before = s.game().active().unwrap();
    assert!(s.add_rubble(1_500 * MS, 3, 4));
    let b = s.game().board();
    assert_eq!(b.garbage_rows(), 3);
    for y in 0..3 {
        for x in 0..COLS as i8 {
            assert_eq!(b.get(x, y).is_empty(), x == 4, "({x}, {y})");
        }
    }
    let after = s.game().active().unwrap();
    assert_eq!(after.x, before.x);
    assert!(after.y >= before.y, "the piece in play is not pushed down");
    // (refused: no rows, a hole outside the field, more rows than the board)
    assert!(!s.add_rubble(1_600 * MS, 0, 1));
    assert!(!s.add_rubble(1_600 * MS, 1, COLS as u8));
    assert!(!s.add_rubble(1_600 * MS, 41, 1));
    assert_eq!(s.replay().outside.len(), 1);
}

#[test]
fn rubble_past_the_top_pushes_the_run_out() {
    let mut s = Session::new(start(ModeId::Carrera, 1, 3, &[]));
    s.advance(1_100 * MS);
    assert!(s.add_rubble(1_200 * MS, 20, 0));
    assert_eq!(s.status(), Status::Playing);
    // (a run that ends takes the rubble that ended it, and nothing after)
    assert!(s.add_rubble(1_300 * MS, 6, 1));
    assert_eq!(s.status(), Status::Finished);
    assert!(matches!(s.game().phase(), Phase::Over(_)));
    assert!(!s.add_rubble(1_400 * MS, 1, 1));
    assert!(s.replay().verify());
}

/// The first seed from `from` whose first piece is the I.
fn seed_of_an_i(from: u64) -> u64 {
    (from..).find(|&seed| Session::new(start(ModeId::Carrera, 1, seed, &[])).game().next(0) == Piece::I).unwrap()
}

#[test]
fn rubble_while_a_clear_waits_goes_in_after_the_collapse() {
    // Four rows of rubble with the hole in the right column, an I stood up against the right wall: a quad, which
    // waits 300 ms (the line clear delay) before it collapses; rubble given meanwhile goes in after the collapse.
    let seed = seed_of_an_i(1);
    let mut s = Session::new(start(ModeId::Carrera, 1, seed, &[(SettingId::ClearDelay, 300)]));
    s.advance(1_000 * MS);
    assert!(s.add_rubble(1_000 * MS, 4, 9));
    tap(&mut s, 1_050 * MS, &[Action::RotateCw]);
    s.press(1_100 * MS, Action::Right);
    s.release(1_400 * MS, Action::Right);
    tap(&mut s, 1_450 * MS, &[Action::HardDrop]);
    assert_eq!(s.game().phase(), Phase::Clearing);
    assert_eq!(s.game().clearing().count_ones(), 4);
    assert!(s.add_rubble(1_600 * MS, 2, 3));
    // (still waiting: the four full rows on the board, the new ones not yet)
    assert_eq!(s.game().board().garbage_rows(), 4);
    s.advance(1_800 * MS);
    assert_eq!(s.stats().quads, 1);
    assert_eq!(s.game().board().garbage_rows(), 2, "the two rows went in after the four went");
    assert!(s.game().board().get(3, 0).is_empty() && s.game().board().get(3, 1).is_empty());
    s.quit(2 * SECOND);
    assert!(s.replay().verify());
}

#[test]
fn rubble_and_a_key_at_one_millisecond_play_back_in_the_order_they_came() {
    let mut digests = Vec::new();
    for rubble_first in [true, false] {
        let mut s = Session::new(start(ModeId::Carrera, 1, 11, &[]));
        s.advance(1_300 * MS);
        let t = 1_500 * MS;
        if rubble_first {
            s.add_rubble(t, 2, 6);
            tap(&mut s, t, &[Action::HardDrop]);
        } else {
            tap(&mut s, t, &[Action::HardDrop]);
            s.add_rubble(t, 2, 6);
        }
        s.quit(3 * SECOND);
        let r = s.replay().clone();
        assert_eq!(r.outside[0].after, if rubble_first { 0 } else { 2 });
        assert!(r.verify(), "rubble first: {rubble_first}");
        digests.push(r.header.digest);
    }
    assert_ne!(digests[0], digests[1], "the piece dropped onto the rubble, or the rubble lifted the piece dropped");
}

#[test]
fn an_older_engine_takes_no_rubble_and_writes_the_same_bytes() {
    let mut s = Session::with_engine(start(ModeId::Carrera, 1, 5, &[]), 6);
    s.advance(1_200 * MS);
    assert!(!s.add_rubble(1_300 * MS, 2, 2));
    tap(&mut s, 1_400 * MS, &[Action::HardDrop]);
    s.quit(2 * SECOND);
    let old = s.replay().clone();
    let mut bytes = Vec::new();
    old.encode(&mut bytes);
    // An engine 6 replay ends with its key events, as 0.3.10 wrote it; an engine 7 one adds the count of its outside
    // events and its versus flag (one byte each for none).
    let mut new = old.clone();
    new.header.engine = 7;
    let mut new_bytes = Vec::new();
    new.encode(&mut new_bytes);
    assert_eq!(new_bytes.len(), bytes.len() + 2);
    assert_eq!(new_bytes[2..bytes.len()], bytes[2..]);
    assert_eq!(new_bytes[bytes.len()..], [0, 0]);
    // (outside events in an older engine's replay are not written, and an old replay reads with none)
    let mut forged = old.clone();
    forged.outside.push(OutsideEvent { t: SECOND, after: 0, number: 0, rows: 1, hole: 0 });
    let mut forged_bytes = Vec::new();
    forged.encode(&mut forged_bytes);
    assert_eq!(forged_bytes, bytes);
    assert_eq!(Replay::decode(&bytes).unwrap().outside, []);
}

#[test]
fn damaged_outside_events_are_refused() {
    let (_, r) = run_with_rubble(ModeId::Carrera, 77);
    assert!(!r.outside.is_empty());
    let mut ok = Vec::new();
    r.encode(&mut ok);
    assert!(Replay::decode(&ok).is_some());
    let damaged = |f: &dyn Fn(&mut Replay)| {
        let mut d = r.clone();
        f(&mut d);
        let mut bytes = Vec::new();
        d.encode(&mut bytes);
        Replay::decode(&bytes)
    };
    assert_eq!(damaged(&|d| d.outside[0].hole = COLS as u8), None);
    assert_eq!(damaged(&|d| d.outside[0].rows = 0), None);
    assert_eq!(damaged(&|d| d.outside[0].rows = 41), None);
    // (out of time order with the key events around it)
    let last = r.events.last().unwrap().t;
    assert_eq!(damaged(&|d| d.outside[0].t = last + SECOND), None);
    assert_eq!(damaged(&|d| d.outside[0].after = r.events.len() as u32 + 1), None);
}

#[test]
fn a_suspended_run_keeps_its_rubble_and_its_replay() {
    let mut s = Session::new(start(ModeId::Tierra, 1, 21, &[]));
    let mut t = bot_play(&mut s, 0, 3 * SECOND, 200 * MS);
    assert!(s.add_rubble(t, 3, 2));
    t = bot_play(&mut s, t + MS, 6 * SECOND, 200 * MS);
    s.release_all(t);
    let bytes = s.encode();
    let mut back = Session::decode(&bytes).expect("it resumes");
    assert_eq!(back.game().digest(), s.game().digest());
    assert_eq!(back.replay().outside, s.replay().outside);
    assert!(back.add_rubble(t + 100 * MS, 1, 7));
    let t = bot_play(&mut back, t + 200 * MS, 9 * SECOND, 200 * MS);
    back.quit(t);
    assert_eq!(back.replay().outside.len(), 2);
    assert!(back.replay().verify());
}
