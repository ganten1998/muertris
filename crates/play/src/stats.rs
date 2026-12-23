//! What a run counts.

use game_core::{Micros, SECOND};

use crate::finesse::Finesse;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Stats {
    pub time: Micros,
    pub pieces: u32,
    pub lines: u32,
    pub presses: u32,
    pub attack: u32,
    pub score: u64,
    pub singles: u32,
    pub doubles: u32,
    pub triples: u32,
    pub quads: u32,
    pub twists: u32,
    pub mini_twists: u32,
    pub max_combo: u16,
    pub max_streak: u16,
    pub clean_boards: u32,
    /// Finesse in every mode (DESIGN.md 7.14); None where it is not counted (the coach, a run suspended before it
    /// was).
    pub finesse: Option<Finesse>,
}

impl Stats {
    /// Pieces per second, times 100.
    pub fn pps_x100(&self) -> u32 {
        if self.time == 0 {
            return 0;
        }
        (self.pieces as u64 * 100 * SECOND / self.time).min(u32::MAX as u64) as u32
    }

    /// Key presses per piece, times 100.
    pub fn kpp_x100(&self) -> u32 {
        if self.pieces == 0 {
            return 0;
        }
        (self.presses as u64 * 100 / self.pieces as u64).min(u32::MAX as u64) as u32
    }

    /// Attack per minute, times 10.
    pub fn apm_x10(&self) -> u32 {
        if self.time == 0 {
            return 0;
        }
        (self.attack as u64 * 10 * 60 * SECOND / self.time).min(u32::MAX as u64) as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates() {
        let s = Stats { time: 10 * SECOND, pieces: 25, presses: 50, attack: 5, ..Stats::default() };
        assert_eq!((s.pps_x100(), s.kpp_x100(), s.apm_x10()), (250, 200, 300));
        assert_eq!(Stats::default().pps_x100(), 0);
    }
}
