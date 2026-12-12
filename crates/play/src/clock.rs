//! Game time from the app's clock.

use game_core::{Micros, MS};

/// Game time from the app's clock (`clock_ms`, a u32 that wraps): whole milliseconds as Micros, stopped while
/// paused. A jump of more than MAX_GAP_MS while running (the device slept, the host stalled) is not counted:
/// the clock pauses at the reading before it, and `take_gap` says so once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameClock {
    /// The app's clock at the last reading (or at the resume).
    last_app: u32,
    /// Game time counted so far, in ms.
    game_ms: u64,
    paused: bool,
    gap: bool,
}

impl GameClock {
    pub const MAX_GAP_MS: u32 = 2_000;

    /// Game time 0 at `app_ms`, running.
    pub fn new(app_ms: u32) -> GameClock {
        GameClock { last_app: app_ms, game_ms: 0, paused: false, gap: false }
    }

    /// Game time `from` (in whole ms, rounded down) at `app_ms`, paused: for a run resumed from a suspend
    /// (`Session::decode`), which starts on the pause screen and goes on from its `now()`. A fresh clock would
    /// read 0, and the session would wait for the clock to catch up.
    pub fn continuing(app_ms: u32, from: Micros) -> GameClock {
        GameClock { last_app: app_ms, game_ms: from / MS, paused: true, gap: false }
    }

    pub fn read(&mut self, app_ms: u32) -> Micros {
        if !self.paused {
            // (a duration on the u32 clock: the same across its wrap)
            let d = app_ms.wrapping_sub(self.last_app);
            if d > Self::MAX_GAP_MS {
                self.paused = true;
                self.gap = true;
            } else {
                self.game_ms += d as u64;
                self.last_app = app_ms;
            }
        }
        self.game_ms * MS
    }

    pub fn pause(&mut self, app_ms: u32) {
        self.read(app_ms);
        self.paused = true;
    }

    pub fn resume(&mut self, app_ms: u32) {
        self.last_app = app_ms;
        self.paused = false;
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn take_gap(&mut self) -> bool {
        core::mem::take(&mut self.gap)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_across_the_wrap_and_stops_at_a_gap() {
        let mut c = GameClock::new(u32::MAX - 10);
        assert_eq!(c.read(5), 16 * MS);
        assert_eq!(c.read(5 + 3_000), 16 * MS);
        assert!(c.is_paused() && c.take_gap() && !c.take_gap());
        c.resume(10_000);
        assert_eq!(c.read(10_100), 116 * MS);
    }

    #[test]
    fn a_pause_freezes_it_and_a_resume_counts_from_then() {
        let mut c = GameClock::new(1_000);
        assert_eq!(c.read(1_000), 0);
        assert_eq!(c.read(1_500), 500 * MS);
        c.pause(1_700);
        assert!(c.is_paused());
        assert_eq!(c.read(1_800), 700 * MS);
        // (a long pause is not a gap)
        assert_eq!(c.read(90_000), 700 * MS);
        assert!(!c.take_gap());
        c.resume(100_000);
        assert!(!c.is_paused());
        assert_eq!(c.read(100_250), 950 * MS);
        // A pause across the wrap.
        let mut c = GameClock::new(u32::MAX - 100);
        c.pause(u32::MAX - 50);
        c.resume(30);
        assert_eq!(c.read(130), 150 * MS);
    }

    #[test]
    fn steps_up_to_the_gap_count_and_the_reading_after_one_does_not() {
        let mut c = GameClock::new(0);
        let mut app = 0u32;
        for _ in 0..100 {
            app += GameClock::MAX_GAP_MS;
            c.read(app);
        }
        assert_eq!(c.read(app), 200_000 * MS);
        assert!(!c.take_gap());
        assert_eq!(c.read(app + GameClock::MAX_GAP_MS + 1), 200_000 * MS);
        assert!(c.is_paused() && c.take_gap());
        // The reading before the gap stands; the clock goes on from the resume.
        c.resume(app + 5_000);
        assert_eq!(c.read(app + 5_016), 200_016 * MS);
        // An app clock that runs backwards reads as a huge jump: a gap, not time running backwards.
        assert_eq!(c.read(app + 5_000), 200_016 * MS);
        assert!(c.take_gap());
    }

    #[test]
    fn a_resumed_run_goes_on_from_where_it_was() {
        let mut c = GameClock::continuing(u32::MAX - 5, 45_678 * MS + 999);
        assert!(c.is_paused());
        assert_eq!(c.read(1_000), 45_678 * MS);
        c.resume(2_000);
        assert_eq!(c.read(2_010), 45_688 * MS);
    }
}
