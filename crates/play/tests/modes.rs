//! Every mode's rules through a real session (DESIGN.md 7.4): goals, levels and their gravity, the candle, falls,
//! rubble and its top-up, the trial's sections and grades, rising rubble, practice and its undo.

mod common;

use common::*;
use game_core::{Gravity, Micros, MoveResets, Phase, ENGINE_VERSION, MS, SECOND};
use game_handling::Action;
use game_play::modes::{ModeId, STANDARD_CURVE};
use game_play::records::RuleSet;
use game_play::save::SaveFile;
use game_play::score;
use game_play::session::{End, Grade, Session, Status};
use game_play::settings::SettingId;

/// Plays with the bot until `pred` holds (checked after each step) or the run ends.
fn bot_until(s: &mut Session, every: Micros, mut pred: impl FnMut(&Session) -> bool) -> Micros {
    let mut t = s.now();
    while !pred(s) && s.status() != Status::Finished && t < 60 * MINUTE {
        t = bot_play(s, t, t, every);
    }
    t
}

#[test]
fn vigilia_climbs_a_level_every_ten_lines_and_ends_at_150() {
    // (an entry delay equal to the bot's step makes it act the moment each piece enters, as fast hands would)
    let mut s = Session::new(start(ModeId::Vigilia, 0, 1, &[(SettingId::EntryDelay, 20)]));
    s.advance(SECOND);
    assert_eq!(s.game().timing().gravity, Gravity::Every(STANDARD_CURVE[0]));
    assert_eq!(s.view().hud.level, Some(1));
    bot_until(&mut s, 20 * MS, |s| s.stats().lines >= 10);
    assert_eq!(s.view().hud.level, Some(2));
    assert_eq!(s.game().timing().gravity, Gravity::Every(STANDARD_CURVE[1]));
    bot_until(&mut s, 20 * MS, |s| s.stats().lines >= 50);
    let level = s.view().hud.level.unwrap();
    assert_eq!(level as u32, 1 + s.stats().lines / 10);
    assert_eq!(s.game().timing().gravity, Gravity::Every(STANDARD_CURVE[level as usize - 1]));
    bot_until(&mut s, 20 * MS, |_| false);
    let o = s.outcome().unwrap();
    assert_eq!(o.end, End::Goal, "the bot reaches 150 lines");
    assert!((150..154).contains(&o.lines));
    assert!(o.score > 0 && o.ranked);
    assert_eq!(s.view().hud.score, Some(o.score));
    assert_eq!(s.view().hud.lines_goal, Some(150));
}

#[test]
fn vigilia_start_level_is_custom_and_faster() {
    let mut s = Session::new(start(ModeId::Vigilia, 1, 1, &[(SettingId::VigiliaStartLevel, 8)]));
    s.advance(SECOND);
    assert_eq!(s.view().hud.level, Some(8));
    assert_eq!(s.game().timing().gravity, Gravity::Every(STANDARD_CURVE[7]));
    assert_eq!(s.view().hud.lines_goal, None, "endless has no goal");
    s.quit(2 * SECOND);
    assert_eq!(s.outcome().unwrap().rules, RuleSet::Custom);
}

#[test]
fn carrera_ends_at_each_goal() {
    for (variant, goal) in [(0u8, 20u32), (1, 40), (2, 100)] {
        let mut s = Session::new(start(ModeId::Carrera, variant, 40 + variant as u64, &[]));
        bot_until(&mut s, 20 * MS, |_| false);
        let o = s.outcome().unwrap();
        assert_eq!(o.end, End::Goal, "variant {variant}");
        assert!(o.lines >= goal && o.lines < goal + 4);
        assert_eq!(o.score, 0);
        assert!(s.replay().verify());
    }
}

#[test]
fn carrera_gravity_options() {
    let g = |opt| {
        let mut s = Session::new(start(ModeId::Carrera, 1, 1, &[(SettingId::CarreraGravity, opt)]));
        s.advance(SECOND);
        s.game().timing().gravity
    };
    assert_eq!(g(0), Gravity::None);
    assert_eq!(g(1), Gravity::Every(SECOND));
    assert_eq!(g(2), Gravity::Every(SECOND));
    assert_eq!(g(3), Gravity::Instant);
    // With no gravity a piece stays where it entered.
    let mut s = Session::new(start(ModeId::Carrera, 1, 1, &[(SettingId::CarreraGravity, 0)]));
    s.advance(SECOND);
    let a = s.view().active;
    s.advance(30 * SECOND);
    assert_eq!(s.view().active, a);
}

#[test]
fn a_race_that_tops_out_is_not_ranked() {
    let mut s = Session::new(start(ModeId::Carrera, 1, 9, &[(SettingId::CarreraGravity, 3)]));
    // Hard drops in the middle, nothing else: the stack reaches the top.
    let mut t = SECOND;
    while s.status() != Status::Finished && t < 5 * MINUTE {
        s.press(t, Action::HardDrop);
        s.release(t, Action::HardDrop);
        t += 100 * MS;
    }
    let o = s.outcome().unwrap();
    assert_eq!((o.end, o.ranked), (End::ToppedOut, false));
    assert!(matches!(s.game().phase(), Phase::Over(_)));
    assert!(s.replay().verify());
}

#[test]
fn vela_ends_when_the_candle_burns_down() {
    for (variant, minutes) in [(0u8, 2u64), (1, 3)] {
        let mut s = Session::new(start(ModeId::Vela, variant, 5, &[(SettingId::EntryDelay, 100)]));
        s.advance(SECOND);
        assert_eq!(s.view().hud.time_left, Some(minutes * MINUTE));
        bot_play(&mut s, SECOND, 10 * MINUTE, 100 * MS);
        let o = s.outcome().unwrap();
        assert_eq!(o.end, End::TimeUp);
        assert_eq!(o.time, minutes * MINUTE, "the countdown is not counted");
        assert!(o.score > 0 && o.ranked);
        assert_eq!(s.replay().header.end_time, SECOND + minutes * MINUTE);
        assert!(s.replay().verify());
    }
}

#[test]
fn ofrenda_restarts_the_board_and_never_ends_by_itself() {
    let mut s = Session::new(start(ModeId::Ofrenda, 0, 3, &[(SettingId::OfrendaGravity, 1)]));
    let mut t = SECOND;
    // Hard drops in one place fill the board quickly.
    while s.view().hud.falls.unwrap_or(0) < 2 && t < 10 * MINUTE {
        s.press(t, Action::HardDrop);
        s.release(t, Action::HardDrop);
        t += 50 * MS;
    }
    assert_eq!(s.view().hud.falls, Some(2));
    assert_eq!(s.status(), Status::Playing);
    assert!(s.view().active.is_some(), "play goes on with the next piece");
    s.quit(t);
    let o = s.outcome().unwrap();
    assert_eq!((o.end, o.ranked), (End::Quit, false));
    assert!(s.replay().verify());
    // No records, but the lifetime counts grow.
    let mut f = SaveFile::new();
    let saved = f.finish_run(&s, 1);
    assert_eq!(saved.rank, None);
    assert_eq!(f.lifetime.games[ModeId::Ofrenda as usize], 1);
    assert_eq!(f.lifetime.pieces, s.stats().pieces as u64);
}

#[test]
fn cripta_digs_ten_rows() {
    let mut s = Session::new(start(ModeId::Cripta, 0, 8, &[]));
    assert_eq!(s.game().board().garbage_rows(), 10);
    assert_eq!(s.view().hud.rubble_left, Some(10));
    bot_until(&mut s, 20 * MS, |_| false);
    let o = s.outcome().unwrap();
    assert_eq!(o.end, End::Goal);
    assert_eq!(s.view().hud.rubble_left, Some(0));
    assert_eq!(s.game().board().garbage_rows(), 0);
    assert!(s.replay().verify());
}

#[test]
fn cripta_keeps_ten_rows_of_rubble_while_more_are_to_come() {
    // (a seed the test bot, a poor digger, finishes)
    let mut s = Session::new(start(ModeId::Cripta, 1, 4, &[]));
    assert_eq!(s.game().board().garbage_rows(), 10);
    let mut min_seen = 10;
    let mut t = 0;
    while s.status() != Status::Finished && t < 30 * MINUTE {
        t = bot_play(&mut s, t, t + 200 * MS, 20 * MS);
        let left = s.view().hud.rubble_left.unwrap();
        let on_board = s.game().board().garbage_rows() as u32;
        if s.game().phase() != Phase::Clearing {
            // (the rubble on the board is what is left, at most ten)
            assert_eq!(on_board, left.min(10), "at {t}");
            min_seen = min_seen.min(on_board);
        }
    }
    assert_eq!(s.outcome().unwrap().end, End::Goal);
    assert!(min_seen < 10);
}

/// With no entry or clear delay (the defaults) the top-up comes at the moment the next piece enters; that piece
/// stays at its entry place over the new rows, never lifted out of view (DESIGN.md 5.2, Garbage).
#[test]
fn cripta_tops_up_under_the_next_piece_not_over_it() {
    for (variant, seed) in [(1u8, 8u64), (2, 3), (2, 8), (2, 21)] {
        let mut s = Session::new(start(ModeId::Cripta, variant, seed, &[]));
        let mut t = SECOND;
        let (mut drops, mut topped_up) = (0, 0);
        while s.status() != Status::Finished && t < 20 * MINUTE {
            s.advance(t);
            if s.game().phase() == Phase::Falling {
                if let Some(keys) = plan(s.game(), t) {
                    let added = s.view().hud.rubble_left;
                    tap(&mut s, t, &keys);
                    drops += 1;
                    if s.view().hud.rubble_left != added {
                        topped_up += 1;
                    }
                    // (straight after the hard drop, at the same moment: the next piece has just entered)
                    // (above the field, and a row down when that row is free)
                    if let Some(a) = s.game().active() {
                        let (x, y) = a.piece.spawn_above(s.view().visible_rows);
                        let at = (a.x, a.y);
                        assert!(
                            at == (x, y - 1) || at == (x, y),
                            "variant {variant} seed {seed}, piece {drops}: {at:?}"
                        );
                    }
                }
            }
            t += 20 * MS;
        }
        assert!(drops > 20 && topped_up > 0, "variant {variant} seed {seed}: {drops} pieces, {topped_up} clears");
    }
}

#[test]
fn cripta_100_rows_keeps_ten_on_the_board() {
    let mut s = Session::new(start(ModeId::Cripta, 2, 11, &[]));
    let mut t = 0;
    let mut dug = 0;
    while s.status() != Status::Finished && t < 10 * MINUTE {
        t = bot_play(&mut s, t, t + 100 * MS, 20 * MS);
        let left = s.view().hud.rubble_left.unwrap();
        dug = 100 - left;
        if s.game().phase() != Phase::Clearing && s.status() != Status::Finished {
            assert_eq!(s.game().board().garbage_rows(), 10, "{left} left");
        }
    }
    assert!(dug >= 10, "the bot dug past the first ten ({dug})");
}

#[test]
fn catrina_fixes_its_timing_by_section() {
    let mut s =
        Session::new(start(ModeId::Catrina, 0, 12, &[(SettingId::LockDelay, 2000), (SettingId::MoveResets, 31)]));
    assert_eq!(
        s.start().settings.rule_set(ModeId::Catrina, ENGINE_VERSION),
        RuleSet::Standard,
        "the player's delays do not apply here"
    );
    s.advance(SECOND);
    let t0 = *s.game().timing();
    assert_eq!(t0, score::section_timing(0));
    assert_eq!(t0.move_resets, MoveResets::Limit(15));
    assert_eq!(s.view().hud.grade, Some(Grade(1)));
    assert_eq!(s.view().hud.lines_goal, Some(200));
    let mut checked = 0;
    let mut t = SECOND;
    while s.status() != Status::Finished && t < 30 * MINUTE {
        t = bot_play(&mut s, t, t + 100 * MS, 5 * MS);
        if s.status() == Status::Finished {
            break;
        }
        assert_eq!(*s.game().timing(), score::section_timing(s.stats().lines), "at {} lines", s.stats().lines);
        checked += 1;
    }
    assert!(checked > 0);
    let o = s.outcome().unwrap();
    assert!(o.ranked);
    let g = o.grade.unwrap();
    assert!(g.0 >= 1 && g.0 <= 19);
    assert!(s.replay().verify());
    eprintln!("catrina bot: {:?} at {} lines in {} s, grade {}", o.end, o.lines, o.time / SECOND, g.0);
}

#[test]
fn catrina_points_fall_while_a_piece_is_in_play() {
    let mut s = Session::new(start(ModeId::Catrina, 0, 12, &[]));
    // Clear a few lines, then let the piece hang (gravity 1 s a row; no input).
    let t = bot_until(&mut s, 200 * MS, |s| s.view().hud.grade_points.unwrap_or(0) >= 20);
    let p0 = s.view().hud.grade_points.unwrap();
    s.advance(t + 3 * SECOND);
    let p1 = s.view().hud.grade_points.unwrap();
    // Grade 1 decays a point every 1.2 s: two or three in 3 s (a piece may lock and enter meanwhile).
    assert!(p0 - p1 >= 1 && p0 - p1 <= 3, "{p0} -> {p1}");
}

#[test]
fn tierra_raises_rubble_on_its_clock_and_ends_at_a_top_out() {
    for (variant, first) in [(0u8, 12u64), (1, 8), (2, 5)] {
        let mut s = Session::new(start(ModeId::Tierra, variant, 4, &[]));
        s.advance(SECOND + first * SECOND - MS);
        assert_eq!(s.game().board().garbage_rows(), 0, "variant {variant}");
        s.advance(SECOND + first * SECOND);
        assert_eq!(s.game().board().garbage_rows(), 1, "variant {variant}");
        idle(&mut s, SECOND + first * SECOND, 60 * MINUTE, 100 * MS);
        let o = s.outcome().unwrap();
        assert_eq!(o.end, End::ToppedOut);
        assert!(o.ranked);
        assert!(o.time > first * SECOND);
        assert!(s.replay().verify());
    }
}

#[test]
fn tierra_survives_longer_with_play() {
    let mut idle_run = Session::new(start(ModeId::Tierra, 2, 4, &[]));
    idle(&mut idle_run, 0, 60 * MINUTE, 100 * MS);
    let mut played = Session::new(start(ModeId::Tierra, 2, 4, &[]));
    bot_play(&mut played, 0, 10 * MINUTE, 50 * MS);
    let a = idle_run.outcome().unwrap().time;
    let b = played.outcome().map_or(10 * MINUTE, |o| o.time);
    assert!(b > a, "{b} > {a}");
}

#[test]
fn taller_rubble_and_gravity_options() {
    let s = Session::new(start(
        ModeId::Taller,
        0,
        2,
        &[(SettingId::TallerRubble, 6), (SettingId::TallerGravity, 2), (SettingId::TallerLevel, 12)],
    ));
    assert_eq!(s.game().board().garbage_rows(), 6);
    assert_eq!(s.game().timing().gravity, Gravity::Every(STANDARD_CURVE[11]));
    assert_eq!(s.view().hud.level, Some(12));
    assert!(!s.replay_valid(), "practice keeps no replay");
    // Every rule setting applies in practice.
    let s = Session::new(start(ModeId::Taller, 0, 2, &[(SettingId::LockDelay, 1500), (SettingId::EntryDelay, 200)]));
    assert_eq!(s.game().timing().lock_delay, 1500 * MS);
    assert_eq!(s.game().timing().entry_delay, 200 * MS);
}

#[test]
fn after_an_undo_das_still_counts_frames_of_the_game_s_time() {
    // An undo puts the game's clock back and makes a new handler: it counts frames as the run did, on the grid of
    // the game's time (the session's less the time the undo took back).
    let mut s = Session::new(start(ModeId::Taller, 0, 6, &[]));
    s.advance(SECOND);
    let keys = plan(s.game(), SECOND).unwrap();
    tap(&mut s, SECOND, &keys);
    let t = SECOND + 300 * MS;
    s.advance(t);
    assert!(s.undo(t));
    let shift = t - s.game().now();
    assert!(shift > 0, "the undo took time back");
    // (a press 1 ms after a frame's start, in whole milliseconds as the session logs inputs: every third frame
    // starts on a whole 50 ms. Six frames from the next one is 115.7 ms on; exact timing would charge at 100 ms)
    let at = (s.game().now() / (50 * MS) + 1) * 50 * MS + MS;
    let charge = game_handling::frames_after(at, 6);
    assert_eq!(charge - at, 115_666);
    let right = |s: &Session| s.view().active.unwrap().cells().iter().map(|c| c.0).max().unwrap();
    s.press(at + shift, Action::Right);
    s.advance(at + shift + 110 * MS);
    assert!(right(&s) < 9, "not charged at 110 ms");
    s.advance(charge + shift - 1);
    assert!(right(&s) < 9, "not charged before the frame");
    s.advance(charge + shift);
    assert_eq!(right(&s), 9, "charged on the frame");
}

#[test]
fn taller_undo_goes_back_one_piece_at_a_time() {
    let mut s = Session::new(start(ModeId::Taller, 0, 6, &[]));
    assert!(!s.can_undo());
    s.advance(SECOND);
    let first = (s.game().board().clone(), s.view().active);
    assert!(!s.can_undo(), "nothing to go back to before the first piece moved");
    let mut boards = Vec::new();
    let mut t = SECOND;
    for _ in 0..3 {
        boards.push((s.game().board().clone(), s.view().active, s.stats().pieces));
        let keys = plan(s.game(), t).unwrap();
        tap(&mut s, t, &keys);
        t += 100 * MS;
        s.advance(t);
    }
    assert_eq!(s.stats().pieces, 3);
    // The fourth piece has not moved: undo goes back to the moment the third entered.
    assert!(s.can_undo());
    assert!(s.undo(t));
    assert_eq!(s.game().board(), &boards[2].0);
    assert_eq!(s.view().active, boards[2].1);
    assert_eq!(s.stats().pieces, 2);
    assert!(s.undo(t + 10 * MS));
    assert_eq!(s.game().board(), &boards[1].0);
    assert_eq!(s.view().active, boards[1].1);
    // Time goes on from the undo: the piece falls a row a second from now, not all at once.
    let row = s.view().active.unwrap().y;
    s.advance(t + 900 * MS);
    assert_eq!(s.view().active.unwrap().y, row);
    s.advance(t + 1_100 * MS);
    assert_eq!(s.view().active.unwrap().y, row - 1);
    assert!(s.undo(t + 1_200 * MS), "a piece that moved goes back to its own entry");
    assert_eq!(s.view().active, boards[1].1);
    assert!(s.undo(t + 1_300 * MS));
    assert_eq!((s.game().board(), s.view().active), (&first.0, first.1));
    assert!(!s.can_undo());
    assert!(!s.undo(t + 1_400 * MS));
    assert!(!s.replay_valid());
    // Play goes on after an undo.
    let t = t + 2 * SECOND;
    s.advance(t);
    let keys = plan(s.game(), t).unwrap();
    tap(&mut s, t, &keys);
    assert_eq!(s.stats().pieces, 1);
    assert!(s.stats().presses > 0);
}

#[test]
fn undo_is_practice_only_and_can_be_off() {
    for (mode, set) in [(ModeId::Carrera, vec![]), (ModeId::Taller, vec![(SettingId::TallerUndo, 0)])] {
        let mut s = Session::new(start(mode, 0, 6, &set));
        s.advance(SECOND);
        tap(&mut s, SECOND, &[Action::HardDrop]);
        s.advance(SECOND + 100 * MS);
        assert!(!s.can_undo(), "{mode:?}");
        assert!(!s.undo(SECOND + 200 * MS));
        assert_eq!(s.stats().pieces, 1);
    }
}

#[test]
fn taller_restarts_the_board_at_a_top_out() {
    let mut s = Session::new(start(ModeId::Taller, 0, 3, &[(SettingId::TallerRubble, 15)]));
    let mut t = SECOND;
    while s.view().hud.falls.unwrap_or(0) < 1 && t < 5 * MINUTE {
        tap(&mut s, t, &[Action::HardDrop]);
        t += 50 * MS;
    }
    assert_eq!(s.view().hud.falls, Some(1));
    assert_eq!(s.status(), Status::Playing);
    assert_eq!(s.game().board().garbage_rows(), 0, "the fresh board is empty");
}
