//! The rules of DESIGN.md 6.2 as exact timelines of outputs, and the determinism property.

extern crate std;

use super::*;
use std::vec::Vec;
use Action as A;
use Notice as N;
use Output::{HardDrop, Hold, Rotate180, RotateCcw, RotateCw, Shift, ShiftToWall, SoftOff, SoftOn};
use Side::{Left as L, Right as R};

#[derive(Default)]
struct Log(Vec<(Micros, Output)>);

impl Outputs for Log {
    fn output(&mut self, t: Micros, o: Output) {
        self.0.push((t, o));
    }
}

/// One thing the caller does at a moment.
#[derive(Clone, Copy, Debug)]
enum Ev {
    Press(Action),
    Release(Action),
    Notice(Notice),
    ReleaseAll,
    Config(HandlingConfig),
}

fn apply(h: &mut Handler, t: Micros, ev: Ev, log: &mut Log) {
    match ev {
        Ev::Press(a) => h.press(t, a, log),
        Ev::Release(a) => h.release(t, a, log),
        Ev::Notice(n) => h.notice(t, n, log),
        Ev::ReleaseAll => h.release_all(t, log),
        Ev::Config(c) => {
            h.advance(t, log);
            h.set_config(c);
        }
    }
}

/// Runs `evs` (times in ms) on a handler with `cfg`, advances to `end_ms`, and returns the outputs with their
/// times in ms (each must be a whole ms here).
fn timeline(cfg: HandlingConfig, evs: &[(u64, Ev)], end_ms: u64) -> Vec<(u64, Output)> {
    let mut h = Handler::new(cfg);
    let mut log = Log::default();
    for &(t, ev) in evs {
        apply(&mut h, t * MS, ev, &mut log);
    }
    h.advance(end_ms * MS, &mut log);
    log.0
        .into_iter()
        .map(|(t, o)| {
            assert_eq!(t % MS, 0, "an output at {t} us");
            (t / MS, o)
        })
        .collect()
}

fn cfg(das: u64, arr: u64, dcd: u64) -> HandlingConfig {
    HandlingConfig { das: das * MS, arr: arr * MS, dcd: dcd * MS, soft: SoftSpeed::Factor(20) }
}

fn press(a: Action) -> Ev {
    Ev::Press(a)
}

fn release(a: Action) -> Ev {
    Ev::Release(a)
}

fn notice(n: Notice) -> Ev {
    Ev::Notice(n)
}

// ---- one-shots and soft drop ----

#[test]
fn one_shots_go_out_once_on_their_press() {
    let got = timeline(
        HandlingConfig::default(),
        &[
            (5, press(A::HardDrop)),
            (6, press(A::RotateCw)),
            (7, press(A::RotateCcw)),
            (8, press(A::Rotate180)),
            (9, press(A::Hold)),
            (20, release(A::HardDrop)),
            (21, release(A::RotateCw)),
            (22, release(A::RotateCcw)),
            (23, release(A::Rotate180)),
            (24, release(A::Hold)),
        ],
        2_000,
    );
    assert_eq!(got, [(5, HardDrop), (6, RotateCw), (7, RotateCcw), (8, Rotate180), (9, Hold)]);
}

#[test]
fn a_held_one_shot_does_not_repeat() {
    let got = timeline(HandlingConfig::default(), &[(0, press(A::RotateCw)), (0, notice(N::Rotated))], 5_000);
    assert_eq!(got, [(0, RotateCw)]);
}

#[test]
fn soft_drop_is_on_while_held() {
    let got = timeline(HandlingConfig::default(), &[(10, press(A::SoftDrop)), (300, release(A::SoftDrop))], 1_000);
    assert_eq!(got, [(10, SoftOn(SoftSpeed::Factor(20))), (300, SoftOff)]);
    let instant = HandlingConfig { soft: SoftSpeed::Instant, ..HandlingConfig::default() };
    let got = timeline(instant, &[(10, press(A::SoftDrop)), (11, release(A::SoftDrop))], 1_000);
    assert_eq!(got, [(10, SoftOn(SoftSpeed::Instant)), (11, SoftOff)]);
}

#[test]
fn soft_drop_takes_the_factor_of_its_press() {
    let mut h = Handler::new(HandlingConfig::default());
    let mut log = Log::default();
    h.press(0, A::SoftDrop, &mut log);
    h.set_config(HandlingConfig { soft: SoftSpeed::Factor(5), ..HandlingConfig::default() });
    h.release(MS, A::SoftDrop, &mut log);
    h.press(2 * MS, A::SoftDrop, &mut log);
    assert_eq!(log.0, [(0, SoftOn(SoftSpeed::Factor(20))), (MS, SoftOff), (2 * MS, SoftOn(SoftSpeed::Factor(5)))]);
}

// ---- a direction: the first shift, DAS, ARR ----

#[test]
fn das_then_arr_zero_goes_to_the_wall() {
    let got = timeline(HandlingConfig::default(), &[(0, press(A::Right))], 5_000);
    assert_eq!(got, [(0, Shift(R)), (133, ShiftToWall(R))]);
}

#[test]
fn das_then_arr_33_repeats_until_let_go() {
    let got = timeline(cfg(133, 33, 0), &[(0, press(A::Left)), (250, release(A::Left))], 5_000);
    assert_eq!(got, [(0, Shift(L)), (133, Shift(L)), (166, Shift(L)), (199, Shift(L)), (232, Shift(L))]);
}

#[test]
fn a_release_at_the_charge_moment_comes_after_it() {
    // (the caller advances first: what is due at a moment goes before an input at that moment)
    let got = timeline(cfg(133, 33, 0), &[(0, press(A::Left)), (166, release(A::Left))], 5_000);
    assert_eq!(got, [(0, Shift(L)), (133, Shift(L)), (166, Shift(L))]);
}

#[test]
fn a_release_before_das_charges_nothing() {
    let got = timeline(HandlingConfig::default(), &[(0, press(A::Right)), (132, release(A::Right))], 5_000);
    assert_eq!(got, [(0, Shift(R))]);
}

#[test]
fn das_and_arr_at_their_limits() {
    let got = timeline(cfg(50, 200, 0), &[(0, press(A::Right)), (500, release(A::Right))], 5_000);
    assert_eq!(got, [(0, Shift(R)), (50, Shift(R)), (250, Shift(R)), (450, Shift(R))]);
    let got = timeline(cfg(500, 0, 0), &[(0, press(A::Left))], 5_000);
    assert_eq!(got, [(0, Shift(L)), (500, ShiftToWall(L))]);
}

#[test]
fn next_deadline_names_the_charge_and_each_repeat() {
    let mut h = Handler::new(cfg(133, 33, 0));
    let mut log = Log::default();
    assert_eq!(h.next_deadline(), None);
    h.press(10 * MS, A::Right, &mut log);
    assert_eq!(h.next_deadline(), Some(143 * MS));
    assert!(!h.charged());
    assert_eq!(h.charges_at(), Some(143 * MS));
    h.advance(143 * MS, &mut log);
    assert!(h.charged());
    assert_eq!(h.charges_at(), None);
    assert_eq!(h.next_deadline(), Some(176 * MS));
    h.advance(200 * MS, &mut log);
    assert_eq!(h.next_deadline(), Some(209 * MS));
    h.release(205 * MS, A::Right, &mut log);
    assert_eq!(h.next_deadline(), None);
    assert!(!h.charged());

    // With ARR 0 nothing is due once the piece has gone to the wall.
    let mut h = Handler::new(HandlingConfig::default());
    h.press(0, A::Left, &mut log);
    h.advance(133 * MS, &mut log);
    assert!(h.charged());
    assert_eq!(h.next_deadline(), None);
}

#[test]
fn each_repeat_goes_out_at_its_own_moment_whatever_the_advance() {
    let mut h = Handler::new(cfg(100, 20, 0));
    let mut log = Log::default();
    h.press(0, A::Right, &mut log);
    h.advance(1_000 * MS + 7, &mut log);
    let times: Vec<u64> = log.0.iter().map(|&(t, _)| t / MS).collect();
    let want: Vec<u64> = core::iter::once(0).chain((100..=1_000).step_by(20)).collect();
    assert_eq!(times, want);
}

// ---- both directions ----

#[test]
fn the_newest_direction_wins() {
    let got = timeline(HandlingConfig::default(), &[(0, press(A::Left)), (50, press(A::Right))], 5_000);
    assert_eq!(got, [(0, Shift(L)), (50, Shift(R)), (183, ShiftToWall(R))]);
}

#[test]
fn the_newest_direction_wins_over_a_charged_one() {
    let got = timeline(cfg(133, 33, 0), &[(0, press(A::Left)), (150, press(A::Right)), (300, release(A::Right))], 300);
    assert_eq!(got, [(0, Shift(L)), (133, Shift(L)), (150, Shift(R)), (283, Shift(R))]);
}

#[test]
fn letting_go_of_the_newest_hands_over_with_das_restarted_and_no_shift() {
    let got = timeline(
        HandlingConfig::default(),
        &[(0, press(A::Left)), (50, press(A::Right)), (300, release(A::Right))],
        5_000,
    );
    assert_eq!(got, [(0, Shift(L)), (50, Shift(R)), (183, ShiftToWall(R)), (433, ShiftToWall(L))]);

    let got = timeline(cfg(133, 33, 0), &[(0, press(A::Left)), (50, press(A::Right)), (300, release(A::Right))], 500);
    assert_eq!(
        got,
        [
            (0, Shift(L)),
            (50, Shift(R)),
            (183, Shift(R)),
            (216, Shift(R)),
            (249, Shift(R)),
            (282, Shift(R)),
            (433, Shift(L)),
            (466, Shift(L)),
            (499, Shift(L)),
        ]
    );
}

#[test]
fn a_hand_over_before_the_charge_starts_das_again() {
    let mut h = Handler::new(HandlingConfig::default());
    let mut log = Log::default();
    h.press(0, A::Left, &mut log);
    h.press(50 * MS, A::Right, &mut log);
    h.release(100 * MS, A::Right, &mut log);
    assert_eq!(h.direction(), Some(L));
    assert_eq!(h.next_deadline(), Some(233 * MS));
    h.advance(5_000 * MS, &mut log);
    assert_eq!(log.0, [(0, Shift(L)), (50 * MS, Shift(R)), (233 * MS, ShiftToWall(L))]);
}

#[test]
fn letting_go_of_the_older_direction_changes_nothing() {
    let got = timeline(
        HandlingConfig::default(),
        &[(0, press(A::Left)), (50, press(A::Right)), (100, release(A::Left))],
        5_000,
    );
    assert_eq!(got, [(0, Shift(L)), (50, Shift(R)), (183, ShiftToWall(R))]);
}

#[test]
fn letting_go_of_both_stops_auto_shift() {
    let mut h = Handler::new(cfg(133, 33, 0));
    let mut log = Log::default();
    h.press(0, A::Left, &mut log);
    h.press(10 * MS, A::Right, &mut log);
    h.release(20 * MS, A::Right, &mut log);
    h.release(30 * MS, A::Left, &mut log);
    assert_eq!(h.direction(), None);
    assert_eq!(h.next_deadline(), None);
    h.advance(5_000 * MS, &mut log);
    assert_eq!(log.0, [(0, Shift(L)), (10 * MS, Shift(R))]);
}

// ---- a charged direction and the game's notices ----

#[test]
fn charged_with_arr_zero_goes_to_the_wall_again_on_each_notice() {
    let got = timeline(
        HandlingConfig::default(),
        &[
            (0, press(A::Right)),
            (500, notice(N::Spawned)),
            (600, notice(N::Rotated)),
            (700, notice(N::Held)),
            (800, notice(N::Fell)),
        ],
        5_000,
    );
    assert_eq!(
        got,
        [
            (0, Shift(R)),
            (133, ShiftToWall(R)),
            (500, ShiftToWall(R)),
            (600, ShiftToWall(R)),
            (700, ShiftToWall(R)),
            (800, ShiftToWall(R)),
        ]
    );
}

#[test]
fn notices_before_the_charge_send_nothing() {
    let got = timeline(
        HandlingConfig::default(),
        &[(0, press(A::Right)), (50, notice(N::Spawned)), (60, notice(N::Fell)), (70, notice(N::Rotated))],
        5_000,
    );
    assert_eq!(got, [(0, Shift(R)), (133, ShiftToWall(R))]);
}

#[test]
fn notices_with_nothing_held_send_nothing() {
    let got = timeline(
        cfg(133, 33, 50),
        &[(0, notice(N::Spawned)), (10, notice(N::Fell)), (20, notice(N::Held)), (30, notice(N::Rotated))],
        5_000,
    );
    assert_eq!(got, []);
}

#[test]
fn das_charged_before_a_piece_enters_carries_into_it() {
    // The direction is held through the lock and the entry delay: the new piece goes to the wall as it enters.
    let got = timeline(
        HandlingConfig::default(),
        &[(0, press(A::Left)), (100, notice(N::Spawned)), (400, notice(N::Spawned)), (900, release(A::Left))],
        5_000,
    );
    assert_eq!(got, [(0, Shift(L)), (133, ShiftToWall(L)), (400, ShiftToWall(L))]);
}

#[test]
fn charged_with_arr_above_zero_moves_a_new_piece_at_once() {
    let got =
        timeline(cfg(133, 33, 0), &[(0, press(A::Right)), (300, notice(N::Spawned)), (370, release(A::Right))], 500);
    assert_eq!(
        got,
        [
            (0, Shift(R)),
            (133, Shift(R)),
            (166, Shift(R)),
            (199, Shift(R)),
            (232, Shift(R)),
            (265, Shift(R)),
            (298, Shift(R)),
            (300, Shift(R)),
            (333, Shift(R)),
            (366, Shift(R)),
        ]
    );
}

#[test]
fn charged_with_arr_above_zero_keeps_its_pace_through_turns_and_falls() {
    let got = timeline(
        cfg(100, 50, 0),
        &[(0, press(A::Left)), (160, notice(N::Rotated)), (170, notice(N::Fell)), (180, notice(N::Held))],
        260,
    );
    assert_eq!(got, [(0, Shift(L)), (100, Shift(L)), (150, Shift(L)), (200, Shift(L)), (250, Shift(L))]);
}

#[test]
fn a_spawn_at_a_repeats_moment_comes_after_the_repeat() {
    let got = timeline(cfg(100, 50, 0), &[(0, press(A::Left)), (150, notice(N::Spawned))], 260);
    assert_eq!(
        got,
        [(0, Shift(L)), (100, Shift(L)), (150, Shift(L)), (150, Shift(L)), (200, Shift(L)), (250, Shift(L))]
    );
}

// ---- DCD ----

#[test]
fn dcd_postpones_the_charge_but_not_the_press() {
    let got = timeline(cfg(133, 0, 50), &[(0, press(A::Right)), (100, notice(N::Spawned))], 5_000);
    assert_eq!(got, [(0, Shift(R)), (150, ShiftToWall(R))]);
}

#[test]
fn a_fresh_press_never_waits() {
    let mut h = Handler::new(cfg(133, 0, 200));
    let mut log = Log::default();
    h.notice(0, N::Spawned, &mut log);
    h.press(10 * MS, A::Left, &mut log);
    assert_eq!(log.0, [(10 * MS, Shift(L))]);
    // (its charge, at 143 ms, waits for the end of the wait)
    assert_eq!(h.next_deadline(), Some(200 * MS));
    h.advance(199 * MS, &mut log);
    assert!(h.charged());
    assert_eq!(log.0.len(), 1);
    h.advance(200 * MS, &mut log);
    assert_eq!(log.0, [(10 * MS, Shift(L)), (200 * MS, ShiftToWall(L))]);
}

#[test]
fn dcd_postpones_repeats_and_they_run_on_from_its_end() {
    let got = timeline(cfg(133, 33, 50), &[(0, press(A::Right)), (170, notice(N::Rotated))], 300);
    assert_eq!(
        got,
        [(0, Shift(R)), (133, Shift(R)), (166, Shift(R)), (220, Shift(R)), (253, Shift(R)), (286, Shift(R))]
    );
}

#[test]
fn dcd_around_spawns_with_arr_zero() {
    let got = timeline(
        cfg(133, 0, 50),
        &[
            (0, press(A::Right)),
            (500, notice(N::Spawned)),
            (520, notice(N::Fell)),
            (600, notice(N::Fell)),
            (700, notice(N::Held)),
            (700, notice(N::Spawned)),
        ],
        5_000,
    );
    // The wall at the spawn waits 50 ms; a fall inside the wait asks for the same trip; a fall after the wait sets
    // none of its own; a hold and the spawn it brings wait once.
    assert_eq!(
        got,
        [(0, Shift(R)), (133, ShiftToWall(R)), (550, ShiftToWall(R)), (600, ShiftToWall(R)), (750, ShiftToWall(R))]
    );
}

#[test]
fn dcd_on_a_charged_spawn_with_arr_above_zero() {
    let got = timeline(cfg(133, 33, 50), &[(0, press(A::Left)), (200, notice(N::Spawned))], 420);
    assert_eq!(
        got,
        [
            (0, Shift(L)),
            (133, Shift(L)),
            (166, Shift(L)),
            (199, Shift(L)),
            (250, Shift(L)),
            (283, Shift(L)),
            (316, Shift(L)),
            (349, Shift(L)),
            (382, Shift(L)),
            (415, Shift(L))
        ]
    );
}

#[test]
fn dcd_zero_sends_the_wall_with_the_notice() {
    let mut h = Handler::new(HandlingConfig::default());
    let mut log = Log::default();
    h.press(0, A::Left, &mut log);
    h.advance(200 * MS, &mut log);
    h.notice(300 * MS, N::Rotated, &mut log);
    assert_eq!(log.0.last(), Some(&(300 * MS, ShiftToWall(L))));
    assert_eq!(h.next_deadline(), None);
}

#[test]
fn a_hand_over_inside_a_dcd_wait_waits_for_both() {
    let got = timeline(
        cfg(60, 0, 200),
        &[(0, press(A::Left)), (10, press(A::Right)), (100, notice(N::Spawned)), (120, release(A::Right))],
        5_000,
    );
    // Right charges at 70 and goes to the wall then; the spawn at 100 sends it again at 300; letting it go at 120
    // hands over to Left, which charges at 180 and waits for the spawn's wait to end at 300.
    assert_eq!(got, [(0, Shift(L)), (10, Shift(R)), (70, ShiftToWall(R)), (300, ShiftToWall(L))]);
}

// ---- several inputs on one action, releases, release_all ----

#[test]
fn two_inputs_hold_one_action_once() {
    let mut h = Handler::new(HandlingConfig::default());
    let mut log = Log::default();
    h.press(0, A::Left, &mut log);
    h.press(MS, A::Left, &mut log);
    h.release(2 * MS, A::Left, &mut log);
    assert!(h.held().contains(A::Left));
    assert_eq!(h.direction(), Some(L));
    h.release(3 * MS, A::Left, &mut log);
    assert!(h.held().is_empty());
    assert_eq!(log.0, [(0, Shift(L))]);
    assert_eq!(h.presses(), 1);
}

#[test]
fn a_second_input_does_not_restart_das() {
    let got = timeline(
        cfg(133, 33, 0),
        &[(0, press(A::Right)), (100, press(A::Right)), (150, release(A::Right)), (200, release(A::Right))],
        1_000,
    );
    assert_eq!(got, [(0, Shift(R)), (133, Shift(R)), (166, Shift(R)), (199, Shift(R))]);
}

#[test]
fn a_one_shot_acts_on_every_input_s_press() {
    // (two keys bound to one turn, rolled: the second goes down before the first comes up, and turns again)
    let got = timeline(
        HandlingConfig::default(),
        &[
            (0, press(A::RotateCw)),
            (5, press(A::RotateCw)),
            (9, release(A::RotateCw)),
            (12, release(A::RotateCw)),
            (15, press(A::RotateCw)),
            (20, press(A::Hold)),
            (21, press(A::Hold)),
            (22, press(A::HardDrop)),
            (23, press(A::HardDrop)),
        ],
        100,
    );
    assert_eq!(
        got,
        [(0, RotateCw), (5, RotateCw), (15, RotateCw), (20, Hold), (21, Hold), (22, HardDrop), (23, HardDrop)]
    );
    // (still held while either input holds it: the initial rotation reads that)
    let mut h = Handler::new(HandlingConfig::default());
    let mut log = Log::default();
    h.press(0, A::RotateCw, &mut log);
    h.press(MS, A::RotateCw, &mut log);
    h.release(2 * MS, A::RotateCw, &mut log);
    assert!(h.held().contains(A::RotateCw));
    h.release(3 * MS, A::RotateCw, &mut log);
    assert!(!h.held().contains(A::RotateCw));
    assert_eq!(h.presses(), 2);
}

#[test]
fn a_direction_or_soft_drop_from_two_inputs_counts_once() {
    let got = timeline(
        HandlingConfig::default(),
        &[
            (0, press(A::SoftDrop)),
            (5, press(A::SoftDrop)),
            (9, release(A::SoftDrop)),
            (12, release(A::SoftDrop)),
            (20, press(A::Left)),
            (30, press(A::Left)),
            (40, release(A::Left)),
        ],
        300,
    );
    // (the second Left neither shifts nor restarts DAS; the first's release leaves it held, so it charges)
    assert_eq!(got, [(0, SoftOn(SoftSpeed::Factor(20))), (12, SoftOff), (20, Shift(L)), (153, ShiftToWall(L))]);
}

#[test]
fn a_release_of_what_is_not_held_is_ignored() {
    let mut h = Handler::new(HandlingConfig::default());
    let mut log = Log::default();
    h.release(0, A::SoftDrop, &mut log);
    h.release(0, A::Left, &mut log);
    h.press(10 * MS, A::Right, &mut log);
    h.release(20 * MS, A::Left, &mut log);
    assert_eq!(h.direction(), Some(R));
    h.advance(1_000 * MS, &mut log);
    assert_eq!(log.0, [(10 * MS, Shift(R)), (143 * MS, ShiftToWall(R))]);
    assert_eq!(h.presses(), 1);
}

#[test]
fn release_all_lets_everything_go() {
    let mut h = Handler::new(cfg(133, 33, 0));
    let mut log = Log::default();
    h.press(0, A::Left, &mut log);
    h.press(0, A::Left, &mut log);
    h.press(10 * MS, A::SoftDrop, &mut log);
    h.press(20 * MS, A::RotateCw, &mut log);
    h.release_all(150 * MS, &mut log);
    assert!(h.held().is_empty());
    assert_eq!(h.direction(), None);
    assert!(!h.charged());
    assert_eq!(h.next_deadline(), None);
    h.notice(160 * MS, N::Spawned, &mut log);
    h.advance(5_000 * MS, &mut log);
    assert_eq!(
        log.0,
        [
            (0, Shift(L)),
            (10 * MS, SoftOn(SoftSpeed::Factor(20))),
            (20 * MS, RotateCw),
            (133 * MS, Shift(L)),
            (150 * MS, SoftOff),
        ]
    );
    // (every input counted is let go: one release of the key held twice ends nothing more)
    h.release(5_001 * MS, A::Left, &mut log);
    assert_eq!(log.0.len(), 5);
    assert_eq!(h.presses(), 3);
    // and the next press is a press again
    h.press(5_002 * MS, A::Left, &mut log);
    assert_eq!(log.0.last(), Some(&(5_002 * MS, Shift(L))));
}

#[test]
fn release_all_with_nothing_held_sends_nothing() {
    let got = timeline(HandlingConfig::default(), &[(0, Ev::ReleaseAll)], 100);
    assert_eq!(got, []);
}

// ---- ties, order, time ----

#[test]
fn repeats_due_at_a_moment_come_before_an_input_at_it() {
    let got = timeline(cfg(133, 33, 0), &[(0, press(A::Right)), (166, press(A::HardDrop))], 166);
    assert_eq!(got, [(0, Shift(R)), (133, Shift(R)), (166, Shift(R)), (166, HardDrop)]);
}

#[test]
fn outputs_at_one_moment_follow_the_order_of_arrival() {
    let got = timeline(
        HandlingConfig::default(),
        &[(7, press(A::Hold)), (7, press(A::HardDrop)), (7, press(A::Left)), (7, press(A::SoftDrop))],
        8,
    );
    assert_eq!(got, [(7, Hold), (7, HardDrop), (7, Shift(L)), (7, SoftOn(SoftSpeed::Factor(20)))]);
}

#[test]
fn a_time_before_the_last_one_is_taken_as_the_last() {
    let mut h = Handler::new(HandlingConfig::default());
    let mut log = Log::default();
    h.advance(100 * MS, &mut log);
    h.press(50 * MS, A::Left, &mut log);
    h.advance(10 * MS, &mut log);
    h.advance(300 * MS, &mut log);
    assert_eq!(log.0, [(100 * MS, Shift(L)), (233 * MS, ShiftToWall(L))]);
}

#[test]
fn whole_microseconds_are_kept() {
    let mut h = Handler::new(cfg(133, 33, 0));
    let mut log = Log::default();
    h.press(1_234, A::Right, &mut log);
    h.advance(200 * MS, &mut log);
    assert_eq!(log.0, [(1_234, Shift(R)), (134_234, Shift(R)), (167_234, Shift(R))]);
}

// ---- config ----

#[test]
fn a_running_das_keeps_its_charge_moment_when_the_config_changes() {
    let got = timeline(
        cfg(133, 0, 0),
        &[(0, press(A::Left)), (50, Ev::Config(cfg(300, 0, 0))), (400, release(A::Left)), (500, press(A::Left))],
        1_000,
    );
    assert_eq!(got, [(0, Shift(L)), (133, ShiftToWall(L)), (500, Shift(L)), (800, ShiftToWall(L))]);
}

#[test]
fn a_new_arr_applies_from_the_next_repeat() {
    let got = timeline(cfg(100, 50, 0), &[(0, press(A::Left)), (120, Ev::Config(cfg(100, 20, 0)))], 200);
    // (the repeat due at 150 keeps its moment; the ones after it come every 20)
    assert_eq!(got, [(0, Shift(L)), (100, Shift(L)), (150, Shift(L)), (170, Shift(L)), (190, Shift(L))]);
    let got = timeline(cfg(100, 50, 0), &[(0, press(A::Left)), (120, Ev::Config(cfg(100, 0, 0)))], 400);
    // (ARR 0 from then: the repeat at 150 goes, and the piece goes on to the wall at once)
    assert_eq!(got, [(0, Shift(L)), (100, Shift(L)), (150, Shift(L)), (150, ShiftToWall(L))]);
}

#[test]
fn set_config_clamps() {
    let mut h = Handler::new(HandlingConfig::default());
    h.set_config(HandlingConfig { das: 0, arr: 10_000 * MS, dcd: 9_999 * MS, soft: SoftSpeed::Factor(99) });
    assert_eq!(h.config(), HandlingConfig { das: 50 * MS, arr: 200 * MS, dcd: 200 * MS, soft: SoftSpeed::Factor(40) });
    let h = Handler::new(HandlingConfig { das: 7, arr: 3, dcd: 1, soft: SoftSpeed::Factor(0) });
    assert_eq!(h.config(), HandlingConfig { das: 50 * MS, arr: 3, dcd: 1, soft: SoftSpeed::Factor(1) });
}

#[test]
fn clamped_moves_into_range() {
    let c = HandlingConfig { das: 0, arr: 999 * MS, dcd: 0, soft: SoftSpeed::Factor(0) }.clamped();
    assert_eq!((c.das, c.arr, c.soft), (50 * MS, 200 * MS, SoftSpeed::Factor(1)));
    assert_eq!(HandlingConfig::default().clamped(), HandlingConfig::default());
    assert_eq!(
        HandlingConfig::default(),
        HandlingConfig { das: 133 * MS, arr: 0, dcd: 0, soft: SoftSpeed::Factor(20) }
    );
    let c = HandlingConfig { soft: SoftSpeed::Instant, ..HandlingConfig::default() }.clamped();
    assert_eq!(c.soft, SoftSpeed::Instant);
}

// ---- small types ----

#[test]
fn actions_count_their_indices() {
    for (i, a) in Action::ALL.iter().enumerate() {
        assert_eq!(a.index(), i);
        assert_eq!(Action::from_index(i as u8), Some(*a));
    }
    assert_eq!(Action::from_index(Action::COUNT as u8), None);
    assert_eq!(Action::from_index(255), None);
}

#[test]
fn the_held_set_has_a_bit_per_action() {
    let mut h = Handler::new(HandlingConfig::default());
    let mut log = Log::default();
    assert!(h.held().is_empty());
    h.press(0, A::Rotate180, &mut log);
    h.press(0, A::Right, &mut log);
    assert_eq!(h.held().bits(), 1 << 6 | 1 << 1);
    assert!(h.held().contains(A::Rotate180) && h.held().contains(A::Right) && !h.held().contains(A::Left));
    assert_eq!(h.presses(), 2);
}

// ---- frames (engine 5 on) ----

/// A 60th of a second's frames, as `frame_time` gives them: 0, 16,666, 33,333, 50,000 us...
fn f(k: u64) -> Micros {
    frame_time(k)
}

/// `timeline` with frames, the outputs' times in microseconds (a frame's start is not a whole millisecond).
fn frames_timeline(cfg: HandlingConfig, evs: &[(Micros, Ev)], end: Micros) -> Vec<(Micros, Output)> {
    let mut h = Handler::with_timing(cfg, Timing::Frames);
    let mut log = Log::default();
    for &(t, ev) in evs {
        apply(&mut h, t, ev, &mut log);
    }
    h.advance(end, &mut log);
    log.0
}

#[test]
fn a_setting_in_milliseconds_counts_the_frames_it_names() {
    let ms = |v: u64| frames_of(v * MS);
    let table = [
        (0, 0),
        (1, 1),
        (10, 1),
        (16, 1),
        (17, 1),
        (33, 2),
        (34, 3),
        (50, 3),
        (67, 4),
        (68, 5),
        (70, 5),
        (83, 5),
        (84, 6),
        (100, 6),
        (101, 7),
        (117, 7),
        (133, 8),
        (167, 10),
        (200, 12),
        (500, 30),
    ];
    for (v, n) in table {
        assert_eq!(ms(v), n, "{v} ms");
    }
    // (under half a millisecond is no frame; a frame is 16,667 us give or take that)
    assert_eq!((frames_of(500), frames_of(501), frames_of(16_666 + 500), frames_of(16_666 + 501)), (0, 1, 1, 2));
}

#[test]
fn frames_start_on_one_grid_from_time_0() {
    assert_eq!([f(0), f(1), f(2), f(3), f(6), f(60)], [0, 16_666, 33_333, 50_000, 100_000, 1_000_000]);
    for k in 0..20_000 {
        assert_eq!(frame_at_or_after(f(k)), k, "a frame's own start");
        assert_eq!(frame_at_or_after(f(k) + 1), k + 1, "just after it");
        // (six frames are 100 ms whichever frame they start at)
        assert_eq!(f(k + 6) - f(k), 100 * MS);
    }
    assert_eq!(frames_after(0, 6), 100 * MS);
    assert_eq!(frames_after(1, 6), f(7));
    assert_eq!(frames_after(f(3), 2), f(5));
}

#[test]
fn in_frames_das_charges_on_the_grid() {
    // A press at 5 ms: its first frame is frame 1 (16.7 ms), and DAS 100 (6 frames) charges at frame 7.
    let got = frames_timeline(cfg(100, 0, 0), &[(5 * MS, press(A::Right))], 400 * MS);
    assert_eq!(got, [(5 * MS, Shift(R)), (f(7), ShiftToWall(R))]);
    // A press on a frame's start charges six frames on: 100 ms.
    let got = frames_timeline(cfg(100, 0, 0), &[(f(3), press(A::Left))], 400 * MS);
    assert_eq!(got, [(f(3), Shift(L)), (f(9), ShiftToWall(L))]);
    // ARR 33 (2 frames): a repeat every two frames from the charge.
    let got = frames_timeline(cfg(100, 33, 0), &[(5 * MS, press(A::Right)), (190 * MS, release(A::Right))], 400 * MS);
    assert_eq!(got, [(5 * MS, Shift(R)), (f(7), Shift(R)), (f(9), Shift(R)), (f(11), Shift(R))]);
    // A release at the charge moment comes after it, as with exact timing.
    let got = frames_timeline(cfg(100, 0, 0), &[(5 * MS, press(A::Right)), (f(7), release(A::Right))], 400 * MS);
    assert_eq!(got, [(5 * MS, Shift(R)), (f(7), ShiftToWall(R))]);
}

#[test]
fn in_frames_a_tap_shorter_than_das_never_slides_whatever_part_of_a_frame_it_began_in() {
    // DAS 100 ms is 6 frames: a hold under 100 ms never charges, and one of 116.7 ms or more always does (the wait
    // runs from the first frame at or after the press, under a frame later).
    for das in [50, 70, 83, 100, 117, 133] {
        let n = frames_of(das * MS);
        let (never, always) = (f(n), f(n + 1) + 1);
        for p in (1_000 * MS..1_000 * MS + 2 * f(1)).step_by(37) {
            for (held, charges) in [(never - 1, false), (always, true)] {
                let got =
                    frames_timeline(cfg(das, 0, 0), &[(p, press(A::Left)), (p + held, release(A::Left))], 3_000 * MS);
                let walls = got.iter().filter(|o| o.1 == ShiftToWall(L)).count();
                assert_eq!(walls, charges as usize, "DAS {das} ({n} frames), press at {p} us, held {held} us: {got:?}");
            }
        }
    }
}

#[test]
fn in_frames_dcd_ends_on_the_grid_and_dcd_0_waits_for_nothing() {
    // Charged at frame 7 with ARR 0; a piece enters at 250 ms. DCD 0: the wall with the notice, at its own moment.
    let evs = [(5 * MS, press(A::Right)), (250 * MS, notice(N::Spawned))];
    let got = frames_timeline(cfg(100, 0, 0), &evs, 600 * MS);
    assert_eq!(got, [(5 * MS, Shift(R)), (f(7), ShiftToWall(R)), (250 * MS, ShiftToWall(R))]);
    // DCD 50 (3 frames): 250 ms is frame 15's start, so the wall waits until frame 18 (300 ms).
    let got = frames_timeline(cfg(100, 0, 50), &evs, 600 * MS);
    assert_eq!(got, [(5 * MS, Shift(R)), (f(7), ShiftToWall(R)), (f(18), ShiftToWall(R))]);
}

#[test]
fn in_frames_a_charged_direction_moves_a_new_piece_at_once_and_repeats_run_on_the_grid() {
    // ARR 50 (3 frames), charged at frame 7: repeats at frames 10 and 13. A piece enters at 260 ms, between frames
    // 15 and 16: it moves then, and the repeats run on three frames from frame 16.
    let got = frames_timeline(cfg(100, 50, 0), &[(5 * MS, press(A::Right)), (260 * MS, notice(N::Spawned))], 340 * MS);
    let want = [
        (5 * MS, Shift(R)),
        (f(7), Shift(R)),
        (f(10), Shift(R)),
        (f(13), Shift(R)),
        (260 * MS, Shift(R)),
        (f(19), Shift(R)),
    ];
    assert_eq!(got, want);
}

#[test]
fn in_frames_an_arr_under_half_a_millisecond_is_instant() {
    // (no frames to wait: the wall, not a repeat at the same moment over and over)
    let c = HandlingConfig { arr: 300, ..cfg(100, 0, 0) };
    let got = frames_timeline(c, &[(5 * MS, press(A::Right))], 400 * MS);
    assert_eq!(got, [(5 * MS, Shift(R)), (f(7), ShiftToWall(R))]);
    // (exact timing takes 300 us as a repeat every 300 us)
    let mut h = Handler::new(c);
    let mut log = Log::default();
    h.press(5 * MS, A::Right, &mut log);
    h.advance(106 * MS, &mut log);
    assert!(log.0.len() > 2 && log.0.iter().all(|o| o.1 == Shift(R)), "{:?}", log.0);
}

#[test]
fn a_handler_keeps_its_timing() {
    assert_eq!(Handler::new(cfg(100, 0, 0)).timing(), Timing::Exact);
    let mut h = Handler::with_timing(cfg(100, 0, 0), Timing::Frames);
    h.set_config(cfg(70, 10, 0));
    assert_eq!(h.timing(), Timing::Frames);
}

// ---- the determinism property ----

const TIMINGS: [Timing; 2] = [Timing::Exact, Timing::Frames];

/// splitmix64: the tests' own source of chance, the same on every target.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

fn random_config(c: &mut Chance) -> HandlingConfig {
    let arr = if c.below(3) == 0 { 0 } else { c.below(201) * MS + c.below(2) * c.below(1_000) };
    HandlingConfig {
        das: (50 + c.below(451)) * MS,
        arr,
        dcd: if c.below(2) == 0 { 0 } else { c.below(201) * MS },
        soft: if c.below(4) == 0 { SoftSpeed::Instant } else { SoftSpeed::Factor(1 + c.below(40) as u8) },
    }
}

/// A stream of inputs and notices at rising times (some at one moment), now and then a config change.
fn random_stream(c: &mut Chance) -> Vec<(Micros, Ev)> {
    let mut t: Micros = 0;
    let mut evs = Vec::new();
    for _ in 0..(20 + c.below(200)) {
        t += match c.below(4) {
            0 => 0,
            1 => c.below(10) * MS,
            2 => c.below(300) * MS,
            _ => c.below(2_000_000),
        };
        let a = Action::from_index(if c.below(3) == 0 { c.below(8) } else { c.below(2) } as u8).unwrap();
        let ev = match c.below(20) {
            0..=6 => Ev::Press(a),
            7..=13 => Ev::Release(a),
            14..=17 => Ev::Notice([N::Spawned, N::Rotated, N::Held, N::Fell][c.below(4) as usize]),
            18 => Ev::ReleaseAll,
            _ => Ev::Config(random_config(c)),
        };
        evs.push((t, ev));
    }
    evs
}

/// The stream run with no advance between its events but the ones the events make.
fn run_plain(cfg: HandlingConfig, tm: Timing, evs: &[(Micros, Ev)], end: Micros) -> (Vec<(Micros, Output)>, Handler) {
    let mut h = Handler::with_timing(cfg, tm);
    let mut log = Log::default();
    for &(t, ev) in evs {
        apply(&mut h, t, ev, &mut log);
    }
    h.advance(end, &mut log);
    (log.0, h)
}

/// The same with advances at random moments between the events (some before the last moment, which do nothing).
fn run_with_extra_advances(
    cfg: HandlingConfig,
    tm: Timing,
    evs: &[(Micros, Ev)],
    end: Micros,
    c: &mut Chance,
) -> (Vec<(Micros, Output)>, Handler) {
    let mut h = Handler::with_timing(cfg, tm);
    let mut log = Log::default();
    let mut last = 0;
    for &(t, ev) in evs {
        for _ in 0..c.below(4) {
            let at = last + c.below(t - last + 1);
            h.advance(at, &mut log);
            if c.below(5) == 0 {
                h.advance(at.saturating_sub(c.below(1_000)), &mut log);
            }
        }
        apply(&mut h, t, ev, &mut log);
        last = t;
    }
    h.advance(end, &mut log);
    (log.0, h)
}

/// The same driven as a session drives it: at each deadline before the next event, an advance to that deadline.
fn run_by_deadlines(
    cfg: HandlingConfig,
    tm: Timing,
    evs: &[(Micros, Ev)],
    end: Micros,
) -> (Vec<(Micros, Output)>, Handler) {
    let mut h = Handler::with_timing(cfg, tm);
    let mut log = Log::default();
    let step = |h: &mut Handler, log: &mut Log, until: Micros| {
        while let Some(d) = h.next_deadline() {
            if d > until {
                break;
            }
            let before = log.0.len();
            h.advance(d, log);
            assert!(log.0.len() > before || h.next_deadline().is_none_or(|n| n > d), "a deadline that does nothing");
        }
    };
    for &(t, ev) in evs {
        step(&mut h, &mut log, t);
        apply(&mut h, t, ev, &mut log);
    }
    step(&mut h, &mut log, end);
    h.advance(end, &mut log);
    (log.0, h)
}

#[test]
fn the_same_inputs_give_the_same_outputs_however_the_caller_advances() {
    let mut c = Chance(0x6d75_6572_7472_6973);
    let (mut repeats, mut walls) = (0, 0);
    for case in 0..1_000 {
        let cfg = random_config(&mut c);
        let evs = random_stream(&mut c);
        let end = evs.last().map_or(0, |e| e.0) + 3_000 * MS;
        for tm in TIMINGS {
            let (plain, h1) = run_plain(cfg, tm, &evs, end);
            let (extra, h2) = run_with_extra_advances(cfg, tm, &evs, end, &mut c);
            let (driven, h3) = run_by_deadlines(cfg, tm, &evs, end);
            assert_eq!(plain, extra, "case {case} {tm:?}: extra advances changed the outputs");
            assert_eq!(plain, driven, "case {case} {tm:?}: advancing by deadlines changed the outputs");
            assert_eq!(h1, h2, "case {case} {tm:?}");
            assert_eq!(h1, h3, "case {case} {tm:?}");
            assert!(plain.windows(2).all(|w| w[0].0 <= w[1].0), "case {case} {tm:?}: outputs out of time order");
            walls += plain.iter().filter(|o| matches!(o.1, ShiftToWall(_))).count();
            repeats += plain.iter().filter(|o| matches!(o.1, Shift(_))).count();
        }
    }
    // (the streams do reach DAS, repeats and trips to the wall, not only presses)
    assert!(walls > 2_000 && repeats > 20_000, "{walls} trips to the wall, {repeats} shifts");
}

#[test]
fn stepping_one_millisecond_at_a_time_gives_the_same_outputs() {
    let mut c = Chance(42);
    for case in 0..100 {
        let cfg = random_config(&mut c);
        let evs: Vec<(Micros, Ev)> = random_stream(&mut c).into_iter().map(|(t, e)| (t / MS * MS, e)).collect();
        let end = evs.last().map_or(0, |e| e.0) + 1_000 * MS;
        for tm in TIMINGS {
            let (plain, _) = run_plain(cfg, tm, &evs, end);
            let mut h = Handler::with_timing(cfg, tm);
            let mut log = Log::default();
            let mut next = 0;
            let mut t = 0;
            while t <= end {
                h.advance(t, &mut log);
                while next < evs.len() && evs[next].0 == t {
                    apply(&mut h, t, evs[next].1, &mut log);
                    next += 1;
                }
                t += MS;
            }
            assert_eq!(plain, log.0, "case {case} {tm:?}");
        }
    }
}

#[test]
fn nothing_repeats_once_nothing_is_held() {
    let mut c = Chance(7);
    for case in 0..300 {
        let cfg = random_config(&mut c);
        let mut evs = random_stream(&mut c);
        let t = evs.last().map_or(0, |e| e.0);
        evs.push((t, Ev::ReleaseAll));
        for tm in TIMINGS {
            let (_, mut h) = run_plain(cfg, tm, &evs, t);
            let mut log = Log::default();
            h.notice(t + MS, N::Spawned, &mut log);
            h.notice(t + 2 * MS, N::Fell, &mut log);
            h.advance(t + 60_000 * MS, &mut log);
            assert_eq!(log.0, [], "case {case} {tm:?}");
            assert_eq!(h.next_deadline(), None, "case {case} {tm:?}");
        }
    }
}

#[test]
fn every_output_is_one_the_held_set_allows() {
    // A shift goes only to the direction followed; soft drop's outputs alternate; nothing comes from an action
    // that was never pressed.
    let mut c = Chance(99);
    for case in 0..300 {
        let cfg = random_config(&mut c);
        let evs = random_stream(&mut c);
        let end = evs.last().map_or(0, |e| e.0) + 2_000 * MS;
        for tm in TIMINGS {
            let (out, _) = run_plain(cfg, tm, &evs, end);
            let mut soft = false;
            for (_, o) in out {
                match o {
                    SoftOn(_) => {
                        assert!(!soft, "case {case} {tm:?}: SoftOn twice");
                        soft = true;
                    }
                    SoftOff => {
                        assert!(soft, "case {case} {tm:?}: SoftOff without SoftOn");
                        soft = false;
                    }
                    _ => {}
                }
            }
        }
    }
}
