//! Each mode's rules during a run (DESIGN.md 7.4): what the gravity and timing are, what a lock, a top out or a
//! moment of the mode's own does, what the screen shows beyond the common numbers, and how a run ends.
//!
//! `ModeRun` never touches the game itself: it answers with `Effect`s, which the session applies to the game at
//! the same moment. So the rules are tested here with made-up locks, and the session stays the only place where
//! the game, handling and the mode meet. A new mode is one `ModeId`, one catalogue row and its arms here
//! (DESIGN.md 11).

use alloc::vec::Vec;

use game_core::rng::streams;
use game_core::{Board, Gravity, LockReport, Micros, Rng, Timing, COLS, MS, SECOND};

use crate::codec::{put_u64, put_varint, Reader};
use crate::finesse::{CoachRun, Program};
use crate::modes::{mode, Curve, ModeId, LEVEL_MAX, SLOW};
use crate::score::{self, GradeMeter, TITLE, TITLE_TIME, TRIAL_LINES};
use crate::session::{End, Grade, Hud, Start};
use crate::settings::{SettingId, Settings};

/// What the mode asks of the game, at the moment it reacts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Effect {
    /// New timing (a level, a section).
    Timing(Timing),
    /// Rubble rows from the bottom, `holes[0]` lowest.
    Garbage(Vec<u8>),
    /// A fresh, empty board after a top out (calm and practice).
    RestartBoard,
    /// The board emptied under the piece in play: the coach's next drill (Escuela).
    ClearBoard,
    /// The run ends.
    Finish(End),
}

/// Lines in a level of the level climb (and of every curve that climbs by lines).
const LINES_PER_LEVEL: u32 = 10;
/// The level climb's goal in its first variant.
const CLIMB_GOAL: u32 = 150;
/// The line race's goals by variant.
const RACE_GOALS: [u32; 3] = [20, 40, 100];
/// The score attack's minutes by variant.
const CANDLE_MINUTES: [u64; 2] = [2, 3];
/// The dig race's rows by variant.
const DIG_ROWS: [u32; 3] = [10, 18, 100];
/// Rubble rows the dig race keeps on the board while more are to come.
const DIG_ON_BOARD: u32 = 10;
/// The calm mode's climb stops at this level.
const CALM_LEVEL_MAX: u16 = 10;

/// The survival mode's rising rubble: the first interval, how much it shortens, how often, and its floor (ms).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Rise {
    pub first_ms: u64,
    pub step_ms: u64,
    pub every_ms: u64,
    pub min_ms: u64,
}

/// Calm, Standard, Fierce.
pub(crate) const RISES: [Rise; 3] = [
    Rise { first_ms: 12_000, step_ms: 1_000, every_ms: 30_000, min_ms: 4_000 },
    Rise { first_ms: 8_000, step_ms: 500, every_ms: 20_000, min_ms: 2_000 },
    Rise { first_ms: 5_000, step_ms: 500, every_ms: 15_000, min_ms: 1_000 },
];

impl Rise {
    /// The interval to the next row, `elapsed` into the run.
    pub(crate) fn interval(self, elapsed: Micros) -> Micros {
        let steps = elapsed / (self.every_ms * MS);
        let ms = self.first_ms.saturating_sub(self.step_ms.saturating_mul(steps)).max(self.min_ms);
        ms * MS
    }
}

/// A rising row's hole repeats the last with this chance in ten (DESIGN.md 7.4).
const RISE_REPEAT_IN_10: u32 = 7;

/// One run's mode state. A flat record of every mode's fields (those a mode does not use stay at their defaults), so
/// a suspended run is one plain list of numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModeRun {
    pub mode: ModeId,
    pub variant: u8,
    /// Game time of the first piece: after the countdown, if there is one.
    pub play_start: Micros,
    /// The player's lock delay, move resets and delays (each mode's gravity goes over them).
    base: Timing,
    start_level: u16,
    curve: Curve,
    /// The race, calm and practice modes' gravity option, as its index.
    gravity_option: u8,
    practice_level: u16,

    lines: u32,
    score: u64,
    falls: u32,

    rubble_total: u32,
    rubble_added: u32,
    rubble_cleared: u32,
    rubble_rng: Rng,
    rubble_last: Option<u8>,

    rise_at: Option<Micros>,
    rise_rng: Rng,
    rise_last: Option<u8>,

    meter: GradeMeter,
    decay_at: Option<Micros>,
    decay_left: Micros,

    ends_at: Option<Micros>,

    /// The coach's program and drills (Escuela only).
    pub coach: Option<CoachRun>,
}

/// The timing the player's rule settings give: lock delay, move resets, entry delay (also after a clear) and the
/// line clear delay. The gravity is the mode's.
pub(crate) fn player_timing(s: &Settings) -> Timing {
    let ms = |id| s.get(id) as Micros * MS;
    let resets = s.get(SettingId::MoveResets);
    Timing {
        gravity: SLOW,
        lock_delay: ms(SettingId::LockDelay),
        move_resets: if resets >= 31 {
            game_core::MoveResets::Unlimited
        } else {
            game_core::MoveResets::Limit(resets as u8)
        },
        entry_delay: ms(SettingId::EntryDelay),
        clear_entry_delay: ms(SettingId::EntryDelay),
        clear_delay: ms(SettingId::ClearDelay),
    }
}

impl ModeRun {
    pub(crate) fn new(start: &Start, play_start: Micros) -> ModeRun {
        let s = &start.settings;
        let info = mode(start.mode);
        let variant = start.variant.min(info.variants.len() as u8 - 1);
        let mut run = ModeRun {
            mode: start.mode,
            variant,
            play_start,
            base: player_timing(s),
            start_level: s.get(SettingId::VigiliaStartLevel) as u16,
            curve: Curve::from_index(s.get(SettingId::VigiliaCurve)),
            gravity_option: match start.mode {
                ModeId::Carrera => s.get(SettingId::CarreraGravity) as u8,
                ModeId::Ofrenda => s.get(SettingId::OfrendaGravity) as u8,
                ModeId::Taller => s.get(SettingId::TallerGravity) as u8,
                ModeId::Escuela => s.get(SettingId::EscuelaGravity) as u8,
                _ => 0,
            },
            practice_level: s.get(SettingId::TallerLevel) as u16,
            lines: 0,
            score: 0,
            falls: 0,
            rubble_total: match start.mode {
                ModeId::Cripta => DIG_ROWS[variant as usize],
                ModeId::Taller => s.get(SettingId::TallerRubble),
                _ => 0,
            },
            rubble_added: 0,
            rubble_cleared: 0,
            rubble_rng: Rng::new(start.seed, streams::GARBAGE),
            rubble_last: None,
            rise_at: None,
            rise_rng: Rng::new(start.seed, streams::MODE),
            rise_last: None,
            meter: GradeMeter::default(),
            decay_at: None,
            decay_left: score::decay(Grade(1)),
            ends_at: None,
            // (every place in order until the caller gives the player's own program: `Session::set_program`)
            coach: (start.mode == ModeId::Escuela).then(|| CoachRun::new(Program::default_from(0))),
        };
        match start.mode {
            ModeId::Vela => run.ends_at = Some(play_start + CANDLE_MINUTES[variant as usize] * 60 * SECOND),
            ModeId::Tierra => run.rise_at = Some(play_start + run.rise().interval(0)),
            _ => {}
        }
        run
    }

    fn rise(&self) -> Rise {
        RISES[(self.variant as usize).min(RISES.len() - 1)]
    }

    /// The Duel (DESIGN.md 17.4): Tierra without its rising rubble.
    pub(crate) fn without_rise(&mut self) {
        self.rise_at = None;
    }

    /// The board a run starts on: the dig race's first rubble (at most 10 rows), practice's rubble option.
    pub(crate) fn initial_board(&mut self) -> Board {
        let n = match self.mode {
            ModeId::Cripta => self.rubble_total.min(DIG_ON_BOARD),
            ModeId::Taller => self.rubble_total,
            _ => 0,
        };
        let mut b = Board::new();
        // The rubble is one column of rows read from the top down, each hole away from the row above it; the first
        // row pushed ends up highest.
        for _ in 0..n {
            let hole = self.next_rubble_hole();
            b.push_garbage_row(hole);
        }
        self.rubble_added = n;
        b
    }

    fn next_rubble_hole(&mut self) -> u8 {
        let cols = COLS as u32;
        let h = match self.rubble_last {
            None => self.rubble_rng.below(cols) as u8,
            Some(last) => {
                let h = self.rubble_rng.below(cols - 1) as u8;
                if h >= last {
                    h + 1
                } else {
                    h
                }
            }
        };
        self.rubble_last = Some(h);
        h
    }

    fn next_rise_hole(&mut self) -> u8 {
        let cols = COLS as u32;
        let h = match self.rise_last {
            None => self.rise_rng.below(cols) as u8,
            Some(last) if self.rise_rng.below(10) < RISE_REPEAT_IN_10 => last,
            Some(last) => {
                let h = self.rise_rng.below(cols - 1) as u8;
                if h >= last {
                    h + 1
                } else {
                    h
                }
            }
        };
        self.rise_last = Some(h);
        h
    }

    /// The level shown and used for points and gravity, in the modes that have one.
    pub(crate) fn level(&self) -> Option<u16> {
        let climb = (1 + self.lines / LINES_PER_LEVEL).min(u16::MAX as u32) as u16;
        match self.mode {
            ModeId::Vigilia => Some(self.start_level.saturating_add(climb - 1)),
            ModeId::Vela => Some(climb),
            ModeId::Carrera if self.gravity_option == 2 => Some(climb.min(LEVEL_MAX)),
            ModeId::Ofrenda if self.gravity_option == 2 => Some(climb.min(CALM_LEVEL_MAX)),
            ModeId::Taller if self.gravity_option == 2 => Some(self.practice_level),
            _ => None,
        }
    }

    fn gravity(&self) -> Gravity {
        let level = self.level().unwrap_or(1);
        match self.mode {
            ModeId::Vigilia => self.curve.gravity(level),
            ModeId::Vela => Curve::Standard.gravity(level),
            ModeId::Carrera | ModeId::Taller => match self.gravity_option {
                0 => Gravity::None,
                1 => SLOW,
                2 => Curve::Standard.gravity(level),
                _ => Gravity::Instant,
            },
            ModeId::Ofrenda => match self.gravity_option {
                0 => Gravity::None,
                1 => SLOW,
                _ => Curve::Standard.gravity(level),
            },
            ModeId::Escuela => match self.gravity_option {
                1 => SLOW,
                _ => Gravity::None,
            },
            ModeId::Cripta | ModeId::Tierra | ModeId::Catrina => SLOW,
        }
    }

    /// The timing now: the expert trial's section, or the player's delays under the mode's gravity.
    pub(crate) fn timing(&self) -> Timing {
        match self.mode {
            ModeId::Catrina => score::section_timing(self.lines),
            _ => Timing { gravity: self.gravity(), ..self.base },
        }
    }

    /// The run has `lines` already.
    #[cfg(test)]
    pub(crate) fn starts_at(&mut self, lines: u32) {
        self.lines = lines;
    }

    pub(crate) fn score(&self) -> u64 {
        self.score
    }

    pub(crate) fn grade(&self) -> Option<Grade> {
        (self.mode == ModeId::Catrina).then_some(self.meter.grade)
    }

    /// A piece entered at `t`: the expert trial's points start to fall again, from where they stopped.
    pub(crate) fn on_spawn(&mut self, t: Micros) {
        if self.mode == ModeId::Catrina && self.decay_at.is_none() {
            self.decay_at = Some(t + self.decay_left);
        }
    }

    /// A piece locked at `t`.
    pub(crate) fn on_lock(&mut self, t: Micros, r: &LockReport, fx: &mut Vec<Effect>) {
        let before = self.timing();
        let level = self.level().unwrap_or(1);
        let lines_before = self.lines;
        self.lines = self.lines.saturating_add(r.lines as u32);
        if matches!(self.mode, ModeId::Vigilia | ModeId::Vela) {
            self.score = self.score.saturating_add(score::points(r, level));
        }
        match self.mode {
            ModeId::Vigilia if self.variant == 0 && self.lines >= CLIMB_GOAL => fx.push(Effect::Finish(End::Goal)),
            ModeId::Carrera if self.lines >= RACE_GOALS[self.variant as usize] => fx.push(Effect::Finish(End::Goal)),
            ModeId::Cripta => {
                self.rubble_cleared = self.rubble_cleared.saturating_add(r.garbage_cleared as u32);
                if self.rubble_cleared >= self.rubble_total {
                    fx.push(Effect::Finish(End::Goal));
                } else {
                    self.top_up(fx);
                }
            }
            ModeId::Catrina => {
                if let Some(d) = self.decay_at.take() {
                    self.decay_left = d.saturating_sub(t);
                }
                self.meter.add(score::grade_points(r, lines_before));
                if self.lines >= TRIAL_LINES {
                    let play = t.saturating_sub(self.play_start);
                    if self.meter.grade.0 >= score::GRADE_MAX && play <= TITLE_TIME {
                        self.meter.grade = TITLE;
                    }
                    fx.push(Effect::Finish(End::Goal));
                }
            }
            _ => {}
        }
        let after = self.timing();
        if after != before && !fx.iter().any(|f| matches!(f, Effect::Finish(_))) {
            fx.push(Effect::Timing(after));
        }
    }

    /// Keeps the dig race's rubble at ten rows on the board while more are to come, the new rows below the rest.
    fn top_up(&mut self, fx: &mut Vec<Effect>) {
        let on_board = self.rubble_added - self.rubble_cleared.min(self.rubble_added);
        let to_come = self.rubble_total - self.rubble_added;
        let n = DIG_ON_BOARD.saturating_sub(on_board).min(to_come);
        if n == 0 {
            return;
        }
        // Read from the top down, then given lowest first.
        let mut holes: Vec<u8> = (0..n).map(|_| self.next_rubble_hole()).collect();
        holes.reverse();
        self.rubble_added += n;
        fx.push(Effect::Garbage(holes));
    }

    /// The stack passed the top at `t`: calm and practice start a fresh board, every other mode ends.
    pub(crate) fn on_top_out(&mut self, fx: &mut Vec<Effect>) {
        match self.mode {
            // (the coach's drills are on an empty field, where nothing tops out; were it to, the board starts again)
            ModeId::Ofrenda | ModeId::Taller | ModeId::Escuela => {
                self.falls = self.falls.saturating_add(1);
                fx.push(Effect::RestartBoard);
            }
            _ => fx.push(Effect::Finish(End::ToppedOut)),
        }
    }

    /// The mode's own next moment: the candle's end, the next rising row, the next grade point to fall.
    pub(crate) fn next_deadline(&self) -> Option<Micros> {
        [self.ends_at, self.rise_at, self.decay_at].into_iter().flatten().min()
    }

    /// Runs the mode's moments due at `t`.
    pub(crate) fn on_deadline(&mut self, t: Micros, fx: &mut Vec<Effect>) {
        if self.ends_at.is_some_and(|e| e <= t) {
            self.ends_at = None;
            fx.push(Effect::Finish(End::TimeUp));
            return;
        }
        if let Some(at) = self.rise_at.filter(|&a| a <= t) {
            let hole = self.next_rise_hole();
            fx.push(Effect::Garbage(alloc::vec![hole]));
            self.rise_at = Some(at + self.rise().interval(at.saturating_sub(self.play_start)));
        }
        if let Some(at) = self.decay_at.filter(|&a| a <= t) {
            self.meter.decay();
            self.decay_at = Some(at + score::decay(self.meter.grade));
        }
    }

    /// The mode's part of the screen's numbers at game time `now`.
    pub(crate) fn hud(&self, h: &mut Hud, now: Micros) {
        h.level = self.level();
        match self.mode {
            ModeId::Vigilia => {
                h.score = Some(self.score);
                h.lines_goal = (self.variant == 0).then_some(CLIMB_GOAL);
            }
            ModeId::Carrera => h.lines_goal = Some(RACE_GOALS[self.variant as usize]),
            ModeId::Vela => {
                h.score = Some(self.score);
                let end = CANDLE_MINUTES[self.variant as usize] * 60 * SECOND;
                let played = now.saturating_sub(self.play_start);
                h.time_left = Some(end.saturating_sub(played));
            }
            ModeId::Ofrenda | ModeId::Taller => h.falls = Some(self.falls),
            ModeId::Cripta => h.rubble_left = Some(self.rubble_total.saturating_sub(self.rubble_cleared)),
            ModeId::Catrina => {
                h.lines_goal = Some(TRIAL_LINES);
                h.grade = Some(self.meter.grade);
                h.grade_points = Some(self.meter.points.min(99) as u8);
            }
            ModeId::Tierra => {}
            ModeId::Escuela => {
                if let Some(c) = &self.coach {
                    let n = c.program.drills.len() as u16;
                    h.drill = Some((c.done.len() as u16 + 1).min(n));
                    h.drills = Some(n);
                    h.fewest = Some(c.fewest_count() as u16);
                }
            }
        }
    }

    /// Every field, for a suspended run. The settings come back from the run's `Start`.
    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        let opt = |out: &mut Vec<u8>, v: Option<u64>| match v {
            None => out.push(0),
            Some(v) => {
                out.push(1);
                put_varint(out, v);
            }
        };
        put_varint(out, self.lines as u64);
        put_varint(out, self.score);
        put_varint(out, self.falls as u64);
        put_varint(out, self.rubble_added as u64);
        put_varint(out, self.rubble_cleared as u64);
        for rng in [self.rubble_rng, self.rise_rng] {
            let (state, inc) = rng.to_parts();
            put_u64(out, state);
            put_u64(out, inc);
        }
        opt(out, self.rubble_last.map(u64::from));
        opt(out, self.rise_at);
        opt(out, self.rise_last.map(u64::from));
        out.push(self.meter.grade.0);
        put_varint(out, self.meter.points as u64);
        opt(out, self.decay_at);
        put_varint(out, self.decay_left);
        opt(out, self.ends_at);
        // (the coach's own, after every field the modes before it had: a run of another mode reads as before)
        if let Some(c) = &self.coach {
            c.encode(out);
        }
    }

    /// Reads `encode` onto a run made fresh from the same `Start`.
    pub(crate) fn decode(mut self, r: &mut Reader<'_>) -> Option<ModeRun> {
        fn opt(r: &mut Reader<'_>) -> Option<Option<u64>> {
            match r.u8()? {
                0 => Some(None),
                1 => Some(Some(r.varint()?)),
                _ => None,
            }
        }
        let hole = |v: Option<u64>| -> Option<Option<u8>> {
            match v {
                None => Some(None),
                Some(h) if h < COLS as u64 => Some(Some(h as u8)),
                Some(_) => None,
            }
        };
        self.lines = r.varint32()?;
        self.score = r.varint()?;
        self.falls = r.varint32()?;
        self.rubble_added = r.varint32()?;
        self.rubble_cleared = r.varint32()?;
        self.rubble_rng = Rng::from_parts(r.u64()?, r.u64()?);
        self.rise_rng = Rng::from_parts(r.u64()?, r.u64()?);
        self.rubble_last = hole(opt(r)?)?;
        self.rise_at = opt(r)?;
        self.rise_last = hole(opt(r)?)?;
        let grade = r.u8()?;
        if !(1..=TITLE.0).contains(&grade) {
            return None;
        }
        self.meter.grade = Grade(grade);
        self.meter.points = r.varint32()?;
        self.decay_at = opt(r)?;
        self.decay_left = r.varint()?;
        self.ends_at = opt(r)?;
        if self.mode == ModeId::Escuela {
            self.coach = Some(CoachRun::decode(r)?);
        }
        if self.rubble_added > self.rubble_total {
            return None;
        }
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::{Piece, Spin};

    fn start(mode: ModeId, variant: u8, set: &[(SettingId, u32)]) -> Start {
        let mut settings = Settings::defaults();
        for &(id, v) in set {
            settings.set(id, v);
        }
        Start { mode, variant, seed: 99, settings, countdown: true }
    }

    fn run(mode: ModeId, variant: u8) -> ModeRun {
        ModeRun::new(&start(mode, variant, &[]), SECOND)
    }

    fn lock(lines: u8) -> LockReport {
        LockReport {
            piece: Piece::I,
            at: 0,
            lines,
            cleared: 0,
            garbage_cleared: 0,
            spin: Spin::None,
            combo: 0,
            streak: 0,
            streak_bonus: false,
            clean_board: false,
            soft_rows: 0,
            hard_rows: 0,
        }
    }

    fn locks(r: &mut ModeRun, n: usize, lines: u8) -> Vec<Effect> {
        let mut fx = Vec::new();
        for i in 0..n {
            r.on_lock(SECOND + i as u64 * SECOND, &lock(lines), &mut fx);
        }
        fx
    }

    fn finishes(fx: &[Effect]) -> Vec<End> {
        fx.iter().filter_map(|f| if let Effect::Finish(e) = f { Some(*e) } else { None }).collect()
    }

    fn gravity_of(fx: &[Effect]) -> Vec<Gravity> {
        fx.iter().filter_map(|f| if let Effect::Timing(t) = f { Some(t.gravity) } else { None }).collect()
    }

    #[test]
    fn the_level_climb_speeds_up_by_ten_lines_and_stops_at_150() {
        let mut r = run(ModeId::Vigilia, 0);
        assert_eq!(r.timing().gravity, Gravity::Every(1_000_000));
        assert_eq!(r.level(), Some(1));
        let fx = locks(&mut r, 2, 4);
        assert!(gravity_of(&fx).is_empty(), "8 lines stay at level 1");
        let fx = locks(&mut r, 1, 2);
        assert_eq!(gravity_of(&fx), [Gravity::Every(793_000)]);
        assert_eq!(r.level(), Some(2));
        let fx = locks(&mut r, 34, 4);
        assert_eq!(r.lines, 146);
        assert!(finishes(&fx).is_empty());
        let fx = locks(&mut r, 1, 4);
        assert_eq!(finishes(&fx), [End::Goal]);
        assert!(gravity_of(&fx).is_empty(), "no new timing for a run that ends");
    }

    #[test]
    fn endless_climb_holds_level_20_speed() {
        let mut r = run(ModeId::Vigilia, 1);
        let fx = locks(&mut r, 100, 4);
        assert!(finishes(&fx).is_empty());
        assert_eq!(r.level(), Some(41));
        assert_eq!(r.timing().gravity, Gravity::Every(455));
    }

    #[test]
    fn climb_points_use_the_level_before_the_clear() {
        let mut r = ModeRun::new(&start(ModeId::Vigilia, 0, &[(SettingId::VigiliaStartLevel, 3)]), 0);
        assert_eq!(r.level(), Some(3));
        let mut fx = Vec::new();
        r.on_lock(0, &LockReport { hard_rows: 10, ..lock(4) }, &mut fx);
        assert_eq!(r.score(), 800 * 3 + 20);
        locks(&mut r, 2, 4);
        assert_eq!(r.level(), Some(4));
        assert_eq!(r.score(), 800 * 3 + 20 + 800 * 3 + 800 * 3);
    }

    #[test]
    fn climb_curves() {
        let gentle = ModeRun::new(&start(ModeId::Vigilia, 0, &[(SettingId::VigiliaCurve, 1)]), 0);
        let steep = ModeRun::new(&start(ModeId::Vigilia, 0, &[(SettingId::VigiliaCurve, 2)]), 0);
        let mut g = gentle.clone();
        let mut s = steep.clone();
        locks(&mut g, 5, 4);
        locks(&mut s, 5, 4);
        // Level 3: gentle runs at 2, steep at 4.
        assert_eq!(g.timing().gravity, Gravity::Every(crate::modes::STANDARD_CURVE[1]));
        assert_eq!(s.timing().gravity, Gravity::Every(crate::modes::STANDARD_CURVE[3]));
    }

    #[test]
    fn the_race_ends_at_its_goal_and_counts_no_score() {
        for (variant, goal) in [(0u8, 20u32), (1, 40), (2, 100)] {
            let mut r = run(ModeId::Carrera, variant);
            let fx = locks(&mut r, (goal / 4 - 1) as usize, 4);
            assert!(finishes(&fx).is_empty());
            let fx = locks(&mut r, 1, 4);
            assert_eq!(finishes(&fx), [End::Goal], "variant {variant}");
            assert_eq!(r.score(), 0);
            let mut h = Hud::default();
            r.hud(&mut h, 0);
            assert_eq!((h.lines_goal, h.score, h.level), (Some(goal), None, None));
        }
    }

    #[test]
    fn race_gravity_options() {
        let g = |opt| ModeRun::new(&start(ModeId::Carrera, 1, &[(SettingId::CarreraGravity, opt)]), 0).timing();
        assert_eq!(g(0).gravity, Gravity::None);
        assert_eq!(g(1).gravity, Gravity::Every(SECOND));
        assert_eq!(g(2).gravity, Gravity::Every(SECOND));
        assert_eq!(g(3).gravity, Gravity::Instant);
        let mut climb = ModeRun::new(&start(ModeId::Carrera, 2, &[(SettingId::CarreraGravity, 2)]), 0);
        let fx = locks(&mut climb, 3, 4);
        assert_eq!(gravity_of(&fx), [Gravity::Every(793_000)]);
        assert_eq!(climb.level(), Some(2));
        // The player's delays come through under the mode's gravity.
        let t =
            ModeRun::new(&start(ModeId::Carrera, 1, &[(SettingId::LockDelay, 700), (SettingId::EntryDelay, 50)]), 0)
                .timing();
        assert_eq!((t.lock_delay, t.entry_delay, t.clear_entry_delay), (700 * MS, 50 * MS, 50 * MS));
    }

    #[test]
    fn the_candle_burns_from_the_first_piece() {
        for (variant, minutes) in [(0u8, 2u64), (1, 3)] {
            let mut r = run(ModeId::Vela, variant);
            let end = SECOND + minutes * 60 * SECOND;
            assert_eq!(r.next_deadline(), Some(end));
            let mut h = Hud::default();
            r.hud(&mut h, 0);
            assert_eq!(h.time_left, Some(minutes * 60 * SECOND), "the countdown does not burn the candle");
            r.hud(&mut h, end - 5 * SECOND);
            assert_eq!(h.time_left, Some(5 * SECOND));
            let mut fx = Vec::new();
            r.on_deadline(end - 1, &mut fx);
            assert!(fx.is_empty());
            r.on_deadline(end, &mut fx);
            assert_eq!(finishes(&fx), [End::TimeUp]);
            assert_eq!(r.next_deadline(), None);
        }
        let mut r = run(ModeId::Vela, 1);
        locks(&mut r, 3, 4);
        assert_eq!(r.score(), 800 * 3, "all three at level 1: 8 lines before the third");
        assert_eq!(r.timing().gravity, Gravity::Every(793_000));
    }

    #[test]
    fn calm_restarts_and_counts_falls() {
        let mut r = run(ModeId::Ofrenda, 0);
        let mut fx = Vec::new();
        r.on_top_out(&mut fx);
        r.on_top_out(&mut fx);
        assert_eq!(fx, [Effect::RestartBoard, Effect::RestartBoard]);
        let mut h = Hud::default();
        r.hud(&mut h, 0);
        assert_eq!(h.falls, Some(2));
        let fx = locks(&mut r, 1000, 4);
        assert!(finishes(&fx).is_empty(), "calm never ends by itself");
        let climb = |lines: usize| {
            let mut r = ModeRun::new(&start(ModeId::Ofrenda, 0, &[(SettingId::OfrendaGravity, 2)]), 0);
            locks(&mut r, lines, 1);
            r.timing().gravity
        };
        assert_eq!(climb(0), Gravity::Every(SECOND));
        assert_eq!(climb(95), Gravity::Every(crate::modes::STANDARD_CURVE[9]));
        assert_eq!(climb(500), Gravity::Every(crate::modes::STANDARD_CURVE[9]), "capped at level 10");
    }

    #[test]
    fn other_modes_end_at_a_top_out() {
        for m in [ModeId::Vigilia, ModeId::Carrera, ModeId::Vela, ModeId::Cripta, ModeId::Catrina, ModeId::Tierra] {
            let mut fx = Vec::new();
            run(m, 0).on_top_out(&mut fx);
            assert_eq!(finishes(&fx), [End::ToppedOut], "{m:?}");
        }
    }

    /// The holes of the rubble rows from the top down.
    fn rubble(b: &Board) -> Vec<u8> {
        let mut out = Vec::new();
        for y in (0..b.garbage_rows() as i8).rev() {
            let holes: Vec<u8> = (0..COLS as i8).filter(|&x| b.get(x, y).is_empty()).map(|x| x as u8).collect();
            assert_eq!(holes.len(), 1, "row {y} has one hole");
            assert!((0..COLS as i8).filter(|&x| !b.get(x, y).is_empty()).all(|x| b.get(x, y).is_garbage()));
            out.push(holes[0]);
        }
        out
    }

    #[test]
    fn dig_rubble_starts_at_ten_rows_and_never_stacks_holes() {
        for (variant, rows) in [(0u8, 10usize), (1, 10), (2, 10)] {
            let mut r = run(ModeId::Cripta, variant);
            let b = r.initial_board();
            let holes = rubble(&b);
            assert_eq!(holes.len(), rows);
            assert!(holes.windows(2).all(|w| w[0] != w[1]));
        }
        // The same seed gives the same rubble.
        assert_eq!(run(ModeId::Cripta, 0).initial_board(), run(ModeId::Cripta, 0).initial_board());
    }

    #[test]
    fn dig_rubble_is_topped_up_while_more_is_to_come() {
        let mut r = run(ModeId::Cripta, 1);
        let b = r.initial_board();
        let top = rubble(&b);
        let mut fx = Vec::new();
        r.on_lock(SECOND, &LockReport { garbage_cleared: 3, ..lock(3) }, &mut fx);
        let Some(Effect::Garbage(holes)) = fx.first() else { panic!("{fx:?}") };
        assert_eq!(holes.len(), 3);
        // Lowest first: the last hole given sits right below the old bottom row and differs from it.
        assert_ne!(holes[2], *top.last().unwrap());
        assert!(holes.windows(2).all(|w| w[0] != w[1]));
        // 18 rows: 10 + 3 added; 5 remain to come, and 8 are left to clear.
        let mut fx = Vec::new();
        r.on_lock(2 * SECOND, &LockReport { garbage_cleared: 7, ..lock(4) }, &mut fx);
        let Some(Effect::Garbage(holes)) = fx.first() else { panic!("{fx:?}") };
        assert_eq!(holes.len(), 5);
        let mut h = Hud::default();
        r.hud(&mut h, 0);
        assert_eq!(h.rubble_left, Some(8));
        let mut fx = Vec::new();
        r.on_lock(3 * SECOND, &LockReport { garbage_cleared: 7, ..lock(4) }, &mut fx);
        assert!(fx.is_empty(), "nothing more to come, not done yet");
        r.on_lock(3 * SECOND, &LockReport { garbage_cleared: 1, ..lock(1) }, &mut fx);
        assert_eq!(finishes(&fx), [End::Goal]);
    }

    #[test]
    fn ten_row_dig_never_tops_up() {
        let mut r = run(ModeId::Cripta, 0);
        r.initial_board();
        let mut fx = Vec::new();
        r.on_lock(SECOND, &LockReport { garbage_cleared: 4, ..lock(4) }, &mut fx);
        assert!(fx.is_empty());
        r.on_lock(SECOND, &LockReport { garbage_cleared: 6, ..lock(4) }, &mut fx);
        assert_eq!(finishes(&fx), [End::Goal]);
    }

    #[test]
    fn practice_rubble_gravity_and_falls() {
        let mut r = ModeRun::new(
            &start(
                ModeId::Taller,
                0,
                &[(SettingId::TallerRubble, 18), (SettingId::TallerGravity, 2), (SettingId::TallerLevel, 7)],
            ),
            0,
        );
        assert_eq!(rubble(&r.initial_board()).len(), 18);
        assert_eq!(r.timing().gravity, Gravity::Every(crate::modes::STANDARD_CURVE[6]));
        assert_eq!(r.level(), Some(7));
        let fx = locks(&mut r, 50, 4);
        assert!(fx.is_empty(), "practice never changes its gravity nor ends by itself");
        let none = ModeRun::new(&start(ModeId::Taller, 0, &[(SettingId::TallerGravity, 0)]), 0);
        assert_eq!(none.timing().gravity, Gravity::None);
        let instant = ModeRun::new(&start(ModeId::Taller, 0, &[(SettingId::TallerGravity, 3)]), 0);
        assert_eq!(instant.timing().gravity, Gravity::Instant);
        let mut plain = run(ModeId::Taller, 0);
        assert!(plain.initial_board().is_empty());
    }

    #[test]
    fn survival_rows_rise_faster_and_faster() {
        // (variant, first rows' times after the first piece, in seconds)
        for (variant, rise) in RISES.iter().enumerate() {
            let mut r = run(ModeId::Tierra, variant as u8);
            let mut times = Vec::new();
            let mut holes = Vec::new();
            while times.len() < 400 {
                let at = r.next_deadline().unwrap();
                let mut fx = Vec::new();
                r.on_deadline(at, &mut fx);
                let [Effect::Garbage(h)] = fx.as_slice() else { panic!("{fx:?}") };
                assert_eq!(h.len(), 1);
                holes.push(h[0]);
                times.push(at - SECOND);
            }
            assert_eq!(times[0], rise.first_ms * MS);
            let gaps: Vec<u64> = times.windows(2).map(|w| w[1] - w[0]).collect();
            assert!(gaps.windows(2).all(|w| w[1] <= w[0]), "intervals never grow");
            assert_eq!(*gaps.last().unwrap(), rise.min_ms * MS, "the floor is reached");
            // About seven in ten holes repeat the last.
            let repeats = holes.windows(2).filter(|w| w[0] == w[1]).count();
            assert!((230..=330).contains(&repeats), "variant {variant}: {repeats} repeats of 399");
            assert!(holes.iter().all(|&h| (h as usize) < COLS));
        }
        assert_eq!(RISES[1].interval(0), 8 * SECOND);
        assert_eq!(RISES[1].interval(19 * SECOND), 8 * SECOND);
        assert_eq!(RISES[1].interval(20 * SECOND), 7_500 * MS);
        assert_eq!(RISES[1].interval(1_000 * SECOND), 2 * SECOND);
        assert_eq!(RISES[0].interval(30 * SECOND), 11 * SECOND);
        assert_eq!(RISES[2].interval(15 * SECOND), 4_500 * MS);
    }

    #[test]
    fn the_trial_changes_timing_by_section() {
        let mut r = run(ModeId::Catrina, 0);
        assert_eq!(r.timing(), score::section_timing(0));
        // (the player's delays do not apply)
        let custom = ModeRun::new(&start(ModeId::Catrina, 0, &[(SettingId::LockDelay, 2000)]), 0);
        assert_eq!(custom.timing().lock_delay, 500 * MS);
        let fx = locks(&mut r, 5, 4);
        assert_eq!(gravity_of(&fx), [Gravity::Every(250 * MS)]);
        let fx = locks(&mut r, 20, 4);
        assert_eq!(
            gravity_of(&fx),
            [Gravity::Every(60 * MS), Gravity::Every(16 * MS), Gravity::Every(4 * MS), Gravity::Instant]
        );
        assert_eq!(r.lines, 100);
        // From 100 on the gravity stays instant and the delays shrink.
        let fx = locks(&mut r, 5, 4);
        let Some(Effect::Timing(t)) = fx.first() else { panic!("{fx:?}") };
        assert_eq!((t.gravity, t.lock_delay), (Gravity::Instant, 450 * MS));
    }

    #[test]
    fn trial_points_fall_only_while_a_piece_is_in_play() {
        let mut r = run(ModeId::Catrina, 0);
        assert_eq!(r.next_deadline(), None, "nothing falls before the first piece");
        r.on_spawn(SECOND);
        assert_eq!(r.next_deadline(), Some(SECOND + 1_200 * MS));
        let mut fx = Vec::new();
        // A quad at 0.5 s into the piece: 60 points; 0.7 s of decay are left for the next piece.
        r.on_lock(SECOND + 500 * MS, &lock(4), &mut fx);
        assert_eq!((r.meter.grade, r.meter.points), (Grade(1), 60));
        assert_eq!(r.next_deadline(), None);
        r.on_spawn(10 * SECOND);
        assert_eq!(r.next_deadline(), Some(10 * SECOND + 700 * MS));
        r.on_deadline(10 * SECOND + 700 * MS, &mut fx);
        assert_eq!(r.meter.points, 59);
        assert_eq!(r.next_deadline(), Some(10 * SECOND + 1_900 * MS));
        // A hold's new piece does not restart the fall.
        r.on_spawn(11 * SECOND);
        assert_eq!(r.next_deadline(), Some(10 * SECOND + 1_900 * MS));
        assert!(fx.is_empty());
    }

    #[test]
    fn trial_grades_rise_decay_faster_and_earn_the_title() {
        let mut r = run(ModeId::Catrina, 0);
        let mut fx = Vec::new();
        r.on_spawn(SECOND);
        // Two quads: 120 points, grade 2 and 20 points; the next point falls on grade 2's time.
        r.on_lock(SECOND, &lock(4), &mut fx);
        r.on_spawn(SECOND);
        r.on_lock(SECOND, &lock(4), &mut fx);
        assert_eq!((r.meter.grade, r.meter.points), (Grade(2), 20));
        r.on_spawn(2 * SECOND);
        let at = r.next_deadline().unwrap();
        r.on_deadline(at, &mut fx);
        assert_eq!(r.next_deadline(), Some(at + 1_000 * MS));
        // Clear the rest with combos and twists: the meter reaches 18, then all 200 lines in time earn the title.
        let mut t = 3 * SECOND;
        while r.lines < 196 {
            r.on_spawn(t);
            r.on_lock(t, &LockReport { spin: Spin::Full, combo: 9, ..lock(3) }, &mut fx);
            t += 100 * MS;
        }
        assert_eq!(r.meter.grade, Grade(18));
        r.on_spawn(t);
        r.on_lock(t, &lock(4), &mut fx);
        assert_eq!(finishes(&fx), [End::Goal]);
        assert_eq!(r.grade(), Some(TITLE));
    }

    #[test]
    fn the_title_needs_the_time_and_the_grade() {
        let finish = |grade: u8, at: Micros| {
            let mut r = run(ModeId::Catrina, 0);
            r.lines = 199;
            r.meter.grade = Grade(grade);
            let mut fx = Vec::new();
            // (a single in the last section: 50 points, not enough to raise a grade from 0)
            r.on_lock(at, &lock(1), &mut fx);
            assert_eq!(finishes(&fx), [End::Goal]);
            r.grade().unwrap()
        };
        assert_eq!(finish(18, SECOND + TITLE_TIME), TITLE);
        assert_eq!(finish(18, SECOND + TITLE_TIME + 1), Grade(18));
        assert_eq!(finish(17, SECOND), Grade(17));
    }

    #[test]
    fn a_run_round_trips() {
        for m in ModeId::ALL {
            let mut r = run(m, 1);
            r.initial_board();
            locks(&mut r, 7, 3);
            r.on_spawn(9 * SECOND);
            let mut fx = Vec::new();
            if let Some(at) = r.next_deadline() {
                r.on_deadline(at, &mut fx);
            }
            let mut out = Vec::new();
            r.encode(&mut out);
            let fresh = run(m, 1);
            let mut rd = Reader::new(&out);
            assert_eq!(fresh.decode(&mut rd), Some(r.clone()), "{m:?}");
            assert!(rd.is_empty());
        }
    }
}
