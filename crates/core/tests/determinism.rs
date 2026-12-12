//! The determinism contract (DESIGN.md 3, 5.3): the same seed, settings and inputs at the same moments give the
//! same game, however often and whenever the caller advances the clock in between, and a game restored from its
//! snapshot plays on exactly as the original.

mod common;

use common::*;
use game_core::{Event, Game, Micros, Phase, Piece, Rng, Spin, TopOut, PREVIEW_MAX, SECOND};

/// What one run gave: every event in order and the digest after every operation (and one at the end).
#[derive(Debug, PartialEq, Eq)]
struct Run {
    events: Vec<Event>,
    digests: Vec<u32>,
}

/// What a screen draws, to check that `revision` moves whenever it changes.
#[derive(Clone, PartialEq, Eq)]
struct Screen {
    board: game_core::Board,
    active: Option<game_core::Active>,
    hold: Option<Piece>,
    hold_available: bool,
    next: [Piece; PREVIEW_MAX],
    clearing: u64,
    phase: Phase,
}

fn screen(g: &Game) -> Screen {
    Screen {
        board: g.board().clone(),
        active: g.active(),
        hold: g.hold(),
        hold_available: g.hold_available(),
        next: core::array::from_fn(|i| g.next(i)),
        clearing: g.clearing(),
        phase: g.phase(),
    }
}

/// The rules every state keeps, whatever the inputs.
fn check_invariants(g: &Game, t: Micros, what: &str) {
    assert_eq!(g.now(), t, "{what}: the clock");
    assert!(g.next_deadline().is_none_or(|d| d > t), "{what}: a deadline left behind");
    match g.phase() {
        Phase::Falling => {
            let a = g.active().unwrap_or_else(|| panic!("{what}: falling without a piece"));
            assert!(g.board().fits(&a), "{what}: the piece overlaps the stack");
            assert_eq!(g.grounded(), g.lock_due().is_some(), "{what}: grounded and the lock delay disagree");
        }
        Phase::Stopped => {}
        _ => assert_eq!(g.active(), None, "{what}: a piece outside play"),
    }
    assert_eq!(g.clearing() != 0, g.phase() == Phase::Clearing, "{what}: clearing rows");
    if !matches!(g.phase(), Phase::Clearing | Phase::Stopped) {
        assert_eq!(g.board().full_rows(), 0, "{what}: a full row left on the board");
    }
    assert!(!g.hold_available() || g.rules().hold, "{what}: hold");
}

/// Plays `s`: with `extra`, also advances at up to three random moments between operations; with `restore_at`,
/// replaces the game by its decoded snapshot before that operation.
fn run(s: &Stream, extra: Option<u64>, restore_at: Option<usize>, checks: bool) -> Run {
    let mut g = s.game();
    let mut log = Log::default();
    let mut digests = Vec::with_capacity(s.steps.len() + 1);
    let mut r = extra.map(|e| Rng::new(e, 5));
    let mut prev = 0;
    let mut shown = screen(&g);
    for (i, &(t, op)) in s.steps.iter().enumerate() {
        if let Some(r) = r.as_mut() {
            let mut times: Vec<Micros> = (0..r.below(4)).map(|_| prev + r.next_u32() as u64 % (t - prev + 1)).collect();
            times.sort_unstable();
            for x in times {
                g.advance(x, &mut log);
            }
        }
        if restore_at == Some(i) {
            let mut buf = [0u8; Game::SNAPSHOT_MAX];
            let n = g.encode(&mut buf);
            g = Game::decode(&buf[..n]).expect("a snapshot decodes");
        }
        let revision = g.revision();
        apply(&mut g, t, op, &mut log);
        if checks {
            let what = format!("step {i} at {t} ({op:?})");
            check_invariants(&g, t, &what);
            let now = screen(&g);
            assert!(now == shown || g.revision() != revision, "{what}: the screen changed, the revision did not");
            shown = now;
        }
        digests.push(g.digest());
        prev = t;
    }
    g.advance(prev + 10 * SECOND, &mut log);
    digests.push(g.digest());
    Run { events: log.0, digests }
}

/// Where two runs part, for a readable failure.
fn first_difference(a: &Run, b: &Run) -> String {
    let d = a.digests.iter().zip(&b.digests).position(|(x, y)| x != y);
    let e = a.events.iter().zip(&b.events).position(|(x, y)| x != y);
    format!(
        "first digest difference at step {d:?}, first event difference at {e:?} ({:?} / {:?}); {} and {} events",
        e.map(|i| a.events[i]),
        e.map(|i| b.events[i]),
        a.events.len(),
        b.events.len()
    )
}

#[test]
fn a_thousand_random_streams_play_the_same_however_often_time_is_advanced() {
    let mut seen = Seen::default();
    for seed in 0..1_000u64 {
        let s = random_stream(seed, 300);
        let plain = run(&s, None, None, true);
        let extra = run(&s, Some(seed), None, false);
        assert!(plain == extra, "stream {seed}, extra advances: {}", first_difference(&plain, &extra));
        let restored = run(&s, None, Some(seed as usize * 7 % s.steps.len()), false);
        assert!(plain == restored, "stream {seed}, restored: {}", first_difference(&plain, &restored));
        seen.count(&plain.events);
    }
    // The streams must reach the rules they are meant to check, or the property says little. The floors sit near
    // half of what these seeds give.
    let all = format!("{seen:?}");
    let Seen { locks, lines, quads, full, mini, clean, combos, streaks, holds, garbage, collapses, top_outs, restarts } =
        seen;
    assert!(locks > 25_000 && lines > 2_000 && quads > 70, "{all}");
    assert!(full >= 5 && mini > 35 && clean > 15, "{all}");
    assert!(combos > 200 && streaks >= 3, "{all}");
    assert!(holds > 2_500 && garbage > 1_400 && collapses > 1_500, "{all}");
    assert!(top_outs.iter().all(|&n| n >= 8) && restarts > 1_200, "{all}");
    // (shown with --nocapture)
    eprintln!("{all}");
}

#[derive(Default, Debug)]
struct Seen {
    locks: u32,
    lines: u32,
    quads: u32,
    full: u32,
    mini: u32,
    clean: u32,
    combos: u32,
    streaks: u32,
    holds: u32,
    garbage: u32,
    collapses: u32,
    top_outs: [u32; 3],
    restarts: u32,
}

impl Seen {
    fn count(&mut self, events: &[Event]) {
        for e in events {
            match e {
                Event::Locked(r) => {
                    self.locks += 1;
                    self.lines += r.lines as u32;
                    self.quads += (r.lines == 4) as u32;
                    self.full += (r.spin == Spin::Full) as u32;
                    self.mini += (r.spin == Spin::Mini) as u32;
                    self.clean += r.clean_board as u32;
                    self.combos += (r.combo > 0) as u32;
                    self.streaks += r.streak_bonus as u32;
                }
                Event::Held { .. } => self.holds += 1,
                Event::Garbage { .. } => self.garbage += 1,
                Event::Collapsed { .. } => self.collapses += 1,
                Event::ToppedOut(why) => {
                    self.top_outs[match why {
                        TopOut::BlockOut => 0,
                        TopOut::LockOut => 1,
                        TopOut::PushedOut => 2,
                    }] += 1
                }
                Event::BoardRestarted => self.restarts += 1,
                _ => {}
            }
        }
    }
}

#[test]
fn the_counters_agree_with_the_events() {
    for seed in 0..100u64 {
        let s = random_stream(seed, 300);
        let mut g = s.game();
        let mut log = Log::default();
        for &(t, op) in &s.steps {
            apply(&mut g, t, op, &mut log);
        }
        let locks = log.locks();
        let spawned = log.0.iter().filter(|e| matches!(e, Event::Spawned { .. })).count();
        assert_eq!(g.pieces() as usize, locks.len(), "stream {seed}");
        assert_eq!(g.lines(), locks.iter().map(|r| r.lines as u32).sum::<u32>(), "stream {seed}");
        assert_eq!(g.spawns() as usize, spawned, "stream {seed}");
        // (each lock's time is a moment the game reached, in order)
        assert!(locks.windows(2).all(|w| w[0].at <= w[1].at), "stream {seed}");
    }
}
