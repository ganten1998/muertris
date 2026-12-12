//! Helpers for the session tests: a small placement bot that plays through the session's own keys, and a driver
//! of random input streams.
//!
//! The bot tries every rotation and column on a clone of the game at the moment it acts, scores the board each
//! leaves, and sends the winner as key taps (each press and its release at the same millisecond), so the session
//! does exactly what the clone did. It is deterministic: the same game gives the same plan.

#![allow(dead_code)]

use std::sync::atomic::{AtomicI64, Ordering};

use game_core::{Board, Command, Dir, Game, Micros, Phase, Rng, Turn, COLS, MS, SECOND};
use game_handling::Action;
use game_play::modes::ModeId;
use game_play::session::{Session, Start, Status};
use game_play::settings::{SettingId, Settings};

/// The bot's weights: lines, rubble dug, height, holes, blocks over holes, bumpiness.
pub static WEIGHTS: [AtomicI64; 6] = [
    AtomicI64::new(760),
    AtomicI64::new(1000),
    AtomicI64::new(510),
    AtomicI64::new(700),
    AtomicI64::new(150),
    AtomicI64::new(180),
];

pub fn start(mode: ModeId, variant: u8, seed: u64, set: &[(SettingId, u32)]) -> Start {
    let mut settings = Settings::defaults();
    for &(id, v) in set {
        settings.set(id, v);
    }
    Start { mode, variant, seed, settings, countdown: true }
}

/// What the bot weighs on a board, its pending rows taken away.
struct Shape {
    /// The sum of the column heights.
    agg: i64,
    holes: i64,
    /// Blocks sitting above a hole in their column (what digging has to clear away).
    cover: i64,
    bump: i64,
    rubble: i64,
}

fn shape(board: &Board, clearing: u64) -> Shape {
    let mut b = board.clone();
    b.collapse(clearing);
    let mut heights = [0i64; COLS];
    let (mut holes, mut cover) = (0i64, 0i64);
    for (x, h) in heights.iter_mut().enumerate() {
        let mut top = 0;
        for y in (0..40i8).rev() {
            if !b.get(x as i8, y).is_empty() {
                top = y as i64 + 1;
                break;
            }
        }
        *h = top;
        let mut lowest_hole = None;
        for y in 0..top as i8 {
            if b.get(x as i8, y).is_empty() {
                holes += 1;
                lowest_hole.get_or_insert(y);
            }
        }
        if let Some(y0) = lowest_hole {
            cover += (y0 + 1..top as i8).filter(|&y| !b.get(x as i8, y).is_empty()).count() as i64;
        }
    }
    let agg: i64 = heights.iter().sum();
    let bump: i64 = heights.windows(2).map(|w| (w[0] - w[1]).abs()).sum();
    Shape { agg, holes, cover, bump, rubble: b.garbage_rows() as i64 }
}

/// The keys for one placement: the turns, the shifts, then a hard drop.
pub fn plan(game: &Game, t: Micros) -> Option<Vec<Action>> {
    game.active()?;
    if game.phase() != Phase::Falling {
        return None;
    }
    let mut best: Option<(i64, Vec<Action>)> = None;
    for turns in 0..4 {
        for dx in -6i8..=6 {
            let mut g = game.clone();
            let mut keys = Vec::new();
            let turn_keys: &[(Turn, Action)] = match turns {
                0 => &[],
                1 => &[(Turn::Cw, Action::RotateCw)],
                2 => &[(Turn::Cw, Action::RotateCw), (Turn::Cw, Action::RotateCw)],
                _ => &[(Turn::Ccw, Action::RotateCcw)],
            };
            for &(turn, key) in turn_keys {
                g.command(t, Command::Rotate(turn), &mut ());
                keys.push(key);
            }
            let (dir, key) = if dx < 0 { (Dir::Left, Action::Left) } else { (Dir::Right, Action::Right) };
            let mut moved = true;
            for _ in 0..dx.unsigned_abs() {
                moved &= g.command(t, Command::Shift(dir), &mut ());
                keys.push(key);
            }
            if !moved {
                // (a placement a wall or the stack stops short is the same as a shorter one, tried already)
                continue;
            }
            g.command(t, Command::HardDrop, &mut ());
            keys.push(Action::HardDrop);
            let lines = (g.lines() - game.lines()) as i64;
            let score = if matches!(g.phase(), Phase::Over(_)) {
                i64::MIN / 2
            } else {
                let sh = shape(g.board(), g.clearing());
                // (digging rubble out is worth more than any line of the bot's own)
                let dug = game.board().garbage_rows() as i64 - sh.rubble;
                let w = |i: usize| WEIGHTS[i].load(Ordering::Relaxed);
                w(0) * lines + w(1) * dug - w(2) * sh.agg - w(3) * sh.holes - w(4) * sh.cover - w(5) * sh.bump
            };
            if best.as_ref().is_none_or(|(s, _)| score > *s) {
                best = Some((score, keys));
            }
        }
    }
    best.map(|(_, k)| k)
}

/// Taps `keys` at `t`, each pressed and let go at the same moment.
pub fn tap(s: &mut Session, t: Micros, keys: &[Action]) {
    for &k in keys {
        s.press(t, k);
        s.release(t, k);
    }
}

/// Plays with the bot, one placement every `every` of game time, until `until` or the end of the run.
pub fn bot_play(s: &mut Session, from: Micros, until: Micros, every: Micros) -> Micros {
    let mut t = from;
    let mut last_spawn = u32::MAX;
    while t <= until && s.status() != Status::Finished {
        s.advance(t);
        let g = s.game();
        if g.spawns() != last_spawn && g.phase() == Phase::Falling {
            last_spawn = g.spawns();
            if let Some(keys) = plan(g, t) {
                tap(s, t, &keys);
            }
        }
        t += every;
    }
    t
}

/// A random input stream for a session: bot placements mixed with key mashing, at random times, with random
/// extra `advance` calls when `extra` is set. Returns nothing; the session logs what it got.
pub fn random_play(s: &mut Session, seed: u64, until: Micros, extra: bool) {
    let mut rng = Rng::new(seed, 77);
    let mut extra_rng = Rng::new(seed, 78);
    let mut t: Micros = 0;
    let mut held = [false; 8];
    while t < until && s.status() != Status::Finished {
        t += rng.below(250) as Micros * MS;
        if extra {
            for _ in 0..extra_rng.below(3) {
                let at = t.saturating_sub(extra_rng.below(200) as Micros * MS);
                s.advance(at);
            }
        }
        match rng.below(10) {
            0..=3 => {
                s.advance(t);
                if let Some(keys) = plan(s.game(), t) {
                    tap(s, t, &keys);
                }
            }
            _ => {
                let a = Action::ALL[rng.below(8) as usize];
                let i = a as usize;
                if held[i] {
                    s.release(t, a);
                } else {
                    s.press(t, a);
                }
                held[i] = !held[i];
            }
        }
    }
    // A pause lets everything go, as the app does.
    s.release_all(t);
}

/// Advances in steps of `step` until `until` or the end of the run, with no input.
pub fn idle(s: &mut Session, from: Micros, until: Micros, step: Micros) -> Micros {
    let mut t = from;
    while t <= until && s.status() != Status::Finished {
        s.advance(t);
        t += step;
    }
    t
}

pub const MINUTE: Micros = 60 * SECOND;
