//! Points, attack and the expert trial's grades (DESIGN.md 7.4 "Catrina", 7.6).
//!
//! Every table here is data: the owner tunes them on a device, and the tests pin them.

use game_core::{Gravity, LockReport, Micros, MoveResets, Spin, Timing, MS, SECOND};

use crate::session::Grade;

/// Points for 0 to 4 lines with no twist (0 lines: nothing).
pub const CLEAR_POINTS: [u64; 5] = [0, 100, 300, 500, 800];
/// Points for a mini twist with 0, 1, 2 lines (more lines score as a plain clear).
pub const MINI_TWIST_POINTS: [u64; 3] = [100, 200, 400];
/// Points for a twist with 0, 1, 2, 3 lines (a fourth line scores as three).
pub const TWIST_POINTS: [u64; 4] = [400, 800, 1200, 1600];
/// Points for a clean board after 1, 2, 3, 4 lines.
pub const CLEAN_BOARD_POINTS: [u64; 4] = [800, 1200, 1800, 2000];
/// A clean board after a quad that continues a streak.
pub const CLEAN_BOARD_QUAD_STREAK: u64 = 3200;
/// Points per combo step.
pub const COMBO_POINTS: u64 = 50;

/// The points a lock's lines and twist are worth, before the level: no combo, no clean board, no drops.
fn clear_points(r: &LockReport) -> u64 {
    let lines = r.lines.min(4) as usize;
    match r.spin {
        Spin::Full => TWIST_POINTS[lines.min(3)],
        Spin::Mini if lines <= 2 => MINI_TWIST_POINTS[lines],
        _ => CLEAR_POINTS[lines],
    }
}

/// A difficult clear: four lines, or any clear with a twist (the rules' own definition, DESIGN.md 5.1).
pub fn is_difficult(r: &LockReport) -> bool {
    r.lines >= 4 || (r.lines > 0 && r.spin != Spin::None)
}

/// The points one lock earns at `level` (the level the lock happened at): the clear (times 3/2 for a difficult
/// clear with the streak bonus), the combo and the clean board, all times the level; then the drops, not.
pub fn points(r: &LockReport, level: u16) -> u64 {
    let level = level.max(1) as u64;
    let mut p = clear_points(r);
    if r.streak_bonus && is_difficult(r) {
        p = p * 3 / 2;
    }
    if r.lines > 0 {
        p += COMBO_POINTS * r.combo as u64;
    }
    if r.clean_board && r.lines > 0 {
        p += if r.lines >= 4 && r.streak_bonus {
            CLEAN_BOARD_QUAD_STREAK
        } else {
            CLEAN_BOARD_POINTS[(r.lines.min(4) - 1) as usize]
        };
    }
    p * level + r.soft_rows as u64 + 2 * r.hard_rows as u64
}

/// Attack for 0 to 4 lines with no twist.
pub const CLEAR_ATTACK: [u32; 5] = [0, 0, 1, 2, 4];
/// Attack for a twist with 0 to 4 lines.
pub const TWIST_ATTACK: [u32; 5] = [0, 2, 4, 6, 6];
/// Attack for a mini twist with 0 to 4 lines (single 0, double 1; more as a plain clear).
pub const MINI_TWIST_ATTACK: [u32; 5] = [0, 0, 1, 2, 4];
/// The combo bonus by `combo` (0 for the first clear of a chain); 5 from 12 on.
pub const COMBO_ATTACK: [u32; 12] = [0, 0, 1, 1, 1, 2, 2, 3, 3, 4, 4, 4];
pub const COMBO_ATTACK_MAX: u32 = 5;
pub const STREAK_ATTACK: u32 = 1;
pub const CLEAN_BOARD_ATTACK: u32 = 5;

/// The rubble a lock's clear would send (a statistic in every mode). Nothing for a lock that cleared nothing.
pub fn attack(r: &LockReport) -> u32 {
    if r.lines == 0 {
        return 0;
    }
    let lines = r.lines.min(4) as usize;
    let mut a = match r.spin {
        Spin::Full => TWIST_ATTACK[lines],
        Spin::Mini => MINI_TWIST_ATTACK[lines],
        Spin::None => CLEAR_ATTACK[lines],
    };
    if r.streak_bonus && is_difficult(r) {
        a += STREAK_ATTACK;
    }
    a += COMBO_ATTACK.get(r.combo as usize).copied().unwrap_or(COMBO_ATTACK_MAX);
    if r.clean_board {
        a += CLEAN_BOARD_ATTACK;
    }
    a
}

// ---- The expert trial (Catrina) ----

/// The highest grade a run can climb to; the title is one above.
pub const GRADE_MAX: u8 = 18;
/// The Catrina title.
pub const TITLE: Grade = Grade(GRADE_MAX + 1);
/// Points that make a grade.
pub const GRADE_POINTS: u32 = 100;
/// Lines of the trial; clearing them all ends it.
pub const TRIAL_LINES: u32 = 200;
/// Lines in a section (timing and the grade multiplier change by section).
pub const SECTION_LINES: u32 = 20;
/// All 200 lines at grade 18 within this play time earns the title.
pub const TITLE_TIME: Micros = 8 * 60 * SECOND;
/// Grade points for a clear of 1 to 4 lines.
pub const GRADE_BASE: [u32; 4] = [10, 25, 40, 60];
/// Grade points per combo step.
pub const GRADE_COMBO: u32 = 5;
/// How many milliseconds a grade point lasts while a piece is in play, for grades 1 to 18.
pub const DECAY_MS: [u32; 18] =
    [1200, 1000, 900, 800, 700, 650, 600, 550, 500, 450, 400, 360, 320, 290, 260, 230, 200, 180];

/// The grade points a clear earns: `(base + 5 * combo) * (1 + section / 2)`, the base doubled for a twist and
/// times 3/2 for a mini twist, `section` the lines before the clear over 20. Nothing for a lock without lines.
pub fn grade_points(r: &LockReport, lines_before: u32) -> u32 {
    if r.lines == 0 {
        return 0;
    }
    let mut base = GRADE_BASE[(r.lines.min(4) - 1) as usize];
    base = match r.spin {
        Spin::Full => base * 2,
        Spin::Mini => base * 3 / 2,
        Spin::None => base,
    };
    let section = lines_before / SECTION_LINES;
    (base + GRADE_COMBO * r.combo as u32) * (1 + section / 2)
}

/// The decay interval of a grade (1..=18; the title decays as 18).
pub fn decay(grade: Grade) -> Micros {
    let i = grade.0.clamp(1, GRADE_MAX) as usize - 1;
    DECAY_MS[i] as Micros * MS
}

/// A grade and the points toward the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GradeMeter {
    pub grade: Grade,
    /// 0..=99 below grade 18; at 18 the points stop at 99.
    pub points: u32,
}

impl Default for GradeMeter {
    fn default() -> GradeMeter {
        GradeMeter { grade: Grade(1), points: 0 }
    }
}

impl GradeMeter {
    /// Adds points; every 100 raise the grade (the rest carries), at most to 18.
    pub fn add(&mut self, points: u32) {
        self.points = self.points.saturating_add(points);
        while self.points >= GRADE_POINTS && self.grade.0 < GRADE_MAX {
            self.points -= GRADE_POINTS;
            self.grade.0 += 1;
        }
        if self.grade.0 >= GRADE_MAX {
            self.points = self.points.min(GRADE_POINTS - 1);
        }
    }

    /// One point falls (never below 0).
    pub fn decay(&mut self) {
        self.points = self.points.saturating_sub(1);
    }
}

/// One section's timing in the expert trial.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Section {
    pub gravity: Gravity,
    pub lock_ms: u32,
    pub entry_ms: u32,
    pub clear_ms: u32,
    pub clear_entry_ms: u32,
}

const fn sec(gravity: Gravity, lock_ms: u32, entry_ms: u32, clear_ms: u32, clear_entry_ms: u32) -> Section {
    Section { gravity, lock_ms, entry_ms, clear_ms, clear_entry_ms }
}

const fn every_ms(ms: u64) -> Gravity {
    Gravity::Every(ms * MS)
}

/// The expert trial's timing by section of 20 lines (DESIGN.md 7.4).
pub const SECTIONS: [Section; 10] = [
    sec(every_ms(1000), 500, 200, 300, 200),
    sec(every_ms(250), 500, 200, 300, 200),
    sec(every_ms(60), 500, 200, 250, 200),
    sec(every_ms(16), 500, 200, 250, 150),
    sec(every_ms(4), 500, 150, 200, 150),
    sec(Gravity::Instant, 500, 150, 200, 150),
    sec(Gravity::Instant, 450, 150, 150, 100),
    sec(Gravity::Instant, 400, 120, 120, 100),
    sec(Gravity::Instant, 350, 100, 100, 80),
    sec(Gravity::Instant, 300, 100, 80, 80),
];

/// Move resets throughout the trial.
pub const TRIAL_MOVE_RESETS: u8 = 15;

/// The section of a line count (0..=9).
pub fn section_of(lines: u32) -> usize {
    ((lines / SECTION_LINES) as usize).min(SECTIONS.len() - 1)
}

/// The trial's timing at a line count.
pub fn section_timing(lines: u32) -> Timing {
    let s = SECTIONS[section_of(lines)];
    let ms = |v: u32| v as Micros * MS;
    Timing {
        gravity: s.gravity,
        lock_delay: ms(s.lock_ms),
        move_resets: MoveResets::Limit(TRIAL_MOVE_RESETS),
        entry_delay: ms(s.entry_ms),
        clear_entry_delay: ms(s.clear_entry_ms),
        clear_delay: ms(s.clear_ms),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use game_core::Piece;

    fn lock(lines: u8, spin: Spin) -> LockReport {
        LockReport {
            piece: Piece::T,
            at: 0,
            lines,
            cleared: 0,
            garbage_cleared: 0,
            spin,
            combo: 0,
            streak: 0,
            streak_bonus: false,
            clean_board: false,
            soft_rows: 0,
            hard_rows: 0,
        }
    }

    #[test]
    fn plain_clears_times_the_level() {
        for (lines, p) in [(0, 0), (1, 100), (2, 300), (3, 500), (4, 800)] {
            assert_eq!(points(&lock(lines, Spin::None), 1), p);
            assert_eq!(points(&lock(lines, Spin::None), 3), 3 * p);
        }
        // (a level of 0 counts as 1)
        assert_eq!(points(&lock(1, Spin::None), 0), 100);
    }

    #[test]
    fn twists_and_mini_twists() {
        for (lines, p) in [(0, 400), (1, 800), (2, 1200), (3, 1600)] {
            assert_eq!(points(&lock(lines, Spin::Full), 1), p);
        }
        for (lines, p) in [(0, 100), (1, 200), (2, 400), (3, 500), (4, 800)] {
            assert_eq!(points(&lock(lines, Spin::Mini), 1), p);
        }
    }

    #[test]
    fn streak_bonus_on_difficult_clears_only() {
        let quad = LockReport { streak_bonus: true, streak: 2, ..lock(4, Spin::None) };
        assert_eq!(points(&quad, 1), 1200);
        assert_eq!(points(&quad, 2), 2400);
        let twist = LockReport { streak_bonus: true, ..lock(2, Spin::Full) };
        assert_eq!(points(&twist, 1), 1800);
        let mini = LockReport { streak_bonus: true, ..lock(1, Spin::Mini) };
        assert_eq!(points(&mini, 1), 300);
        // (an easy clear never has the bonus, but a stray flag does not count either)
        let single = LockReport { streak_bonus: true, ..lock(1, Spin::None) };
        assert_eq!(points(&single, 1), 100);
    }

    #[test]
    fn combo_clean_board_and_drops() {
        let r = LockReport { combo: 3, ..lock(1, Spin::None) };
        assert_eq!(points(&r, 2), (100 + 150) * 2);
        // (a combo only counts on a clear)
        let r = LockReport { combo: 3, ..lock(0, Spin::None) };
        assert_eq!(points(&r, 1), 0);
        for (lines, bonus) in [(1u8, 800u64), (2, 1200), (3, 1800), (4, 2000)] {
            let r = LockReport { clean_board: true, ..lock(lines, Spin::None) };
            assert_eq!(points(&r, 1), CLEAR_POINTS[lines as usize] + bonus);
        }
        let r = LockReport { clean_board: true, streak_bonus: true, streak: 2, ..lock(4, Spin::None) };
        assert_eq!(points(&r, 1), 1200 + 3200);
        let r = LockReport { soft_rows: 5, hard_rows: 10, ..lock(0, Spin::None) };
        assert_eq!(points(&r, 7), 25);
    }

    #[test]
    fn attack_table() {
        for (lines, a) in [(0, 0), (1, 0), (2, 1), (3, 2), (4, 4)] {
            assert_eq!(attack(&lock(lines, Spin::None)), a);
        }
        for (lines, a) in [(0, 0), (1, 2), (2, 4), (3, 6)] {
            assert_eq!(attack(&lock(lines, Spin::Full)), a);
        }
        for (lines, a) in [(0, 0), (1, 0), (2, 1)] {
            assert_eq!(attack(&lock(lines, Spin::Mini)), a);
        }
        assert_eq!(attack(&LockReport { streak_bonus: true, ..lock(4, Spin::None) }), 5);
        let combos: [u32; 14] = [0, 0, 1, 1, 1, 2, 2, 3, 3, 4, 4, 4, 5, 5];
        for (c, a) in combos.iter().enumerate() {
            assert_eq!(attack(&LockReport { combo: c as u16, ..lock(1, Spin::None) }), *a, "combo {c}");
        }
        assert_eq!(attack(&LockReport { combo: 400, ..lock(1, Spin::None) }), 5);
        assert_eq!(attack(&LockReport { clean_board: true, ..lock(2, Spin::None) }), 6);
    }

    #[test]
    fn grade_points_by_section_and_combo() {
        assert_eq!(grade_points(&lock(1, Spin::None), 0), 10);
        assert_eq!(grade_points(&lock(4, Spin::None), 0), 60);
        assert_eq!(grade_points(&lock(2, Spin::Full), 0), 50);
        assert_eq!(grade_points(&lock(2, Spin::Mini), 0), 37);
        assert_eq!(grade_points(&LockReport { combo: 2, ..lock(3, Spin::None) }, 0), 50);
        // Sections 0 and 1 count once, 2 and 3 twice, ... 8 and 9 five times.
        for (before, mult) in [(19, 1), (20, 1), (39, 1), (40, 2), (79, 2), (80, 3), (160, 5), (199, 5)] {
            assert_eq!(grade_points(&lock(4, Spin::None), before), 60 * mult, "{before}");
        }
        assert_eq!(grade_points(&lock(0, Spin::Full), 0), 0);
    }

    #[test]
    fn the_meter_rises_carries_and_stops_at_18() {
        let mut m = GradeMeter::default();
        m.add(250);
        assert_eq!((m.grade, m.points), (Grade(3), 50));
        m.decay();
        assert_eq!(m.points, 49);
        for _ in 0..60 {
            m.decay();
        }
        assert_eq!((m.grade, m.points), (Grade(3), 0));
        m.add(100_000);
        assert_eq!((m.grade, m.points), (Grade(18), 99));
        m.add(5);
        assert_eq!(m.points, 99);
    }

    #[test]
    fn decay_and_sections() {
        assert_eq!(decay(Grade(1)), 1200 * MS);
        assert_eq!(decay(Grade(18)), 180 * MS);
        assert_eq!(decay(TITLE), 180 * MS);
        assert_eq!(DECAY_MS.windows(2).filter(|w| w[0] <= w[1]).count(), 0, "decay shortens every grade");
        assert_eq!(section_timing(0).gravity, Gravity::Every(SECOND));
        assert_eq!(section_timing(19).gravity, Gravity::Every(SECOND));
        assert_eq!(section_timing(20).gravity, Gravity::Every(250 * MS));
        assert_eq!(section_timing(99).gravity, Gravity::Every(4 * MS));
        assert_eq!(section_timing(100).gravity, Gravity::Instant);
        let last = section_timing(250);
        assert_eq!((last.lock_delay, last.entry_delay, last.clear_delay), (300 * MS, 100 * MS, 80 * MS));
        assert_eq!(last.clear_entry_delay, 80 * MS);
        assert_eq!(section_timing(65).clear_entry_delay, 150 * MS);
        assert_eq!(section_timing(0).move_resets, MoveResets::Limit(15));
    }
}
