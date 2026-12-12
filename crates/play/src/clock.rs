//! Game time from the app's clock.

use game_core::{Micros, MS};

/// Game time from the app's clock (`clock_ms`, a u32 that wraps): whole milliseconds as Micros, frozen while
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
}
