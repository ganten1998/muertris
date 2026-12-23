//! The host's refresh rules and the panel (DESIGN.md 2.5): Grimoire's `apphost_tick`, `KitInput`,
//! `apphost_wear_tick` and `app_flush_in`, and a panel whose refreshes are busy for as long as the Scribe's
//! waveforms take, a refresh overlapping a busy one queued behind it. Times here are the simulator's clock in ms,
//! which does not wrap; the app sees it as a u32 that does.

use crate::geom::Rect;

/// A refresh's waveform, weakest first (`display.rs` RefreshMode and its strength).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Mode {
    /// DU: black and white only, no flash.
    Fast,
    /// GL16: grays, no flash.
    Ui,
    /// GC16 of the rectangle: grays, a flash of that part.
    Clean,
    /// GC16 of the whole screen: the cleaning flash.
    Full,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Fast => "Fast",
            Mode::Ui => "Ui",
            Mode::Clean => "Clean",
            Mode::Full => "Full",
        }
    }

    pub fn parse(s: &str) -> Option<Mode> {
        [Mode::Fast, Mode::Ui, Mode::Clean, Mode::Full].into_iter().find(|m| m.name().eq_ignore_ascii_case(s))
    }

    /// How long the panel is busy with a refresh of this mode (the Scribe at room temperature, BRIEF.md).
    pub fn busy_ms(self) -> u64 {
        match self {
            Mode::Fast => 188,
            Mode::Ui => 271,
            Mode::Clean | Mode::Full => 341,
        }
    }
}

/// The editor's pause: what the clean of fast refreshes waits, and what tells a requested pass chained to the last
/// from one after a rest (`SETTLE_LEFT_MS` with the pen away, `SETTLE_NEAR_MS` with it near).
pub const PAUSE_MS: u64 = 150;
pub const PAUSE_NEAR_MS: u64 = 1_500;
/// The cleaning Full comes in place of every 30th Ui refresh (`app_flush_in`).
pub const UI_PER_FULL: u32 = 30;

/// One refresh sent to the panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refresh {
    pub mode: Mode,
    /// The part of the screen it drives (all of it for a Full).
    pub rect: Rect,
    /// When the host sent it, when the panel started it, when it ended.
    pub sent: u64,
    pub start: u64,
    pub end: u64,
}

impl Refresh {
    /// How long it waited behind a busy refresh it overlaps.
    pub fn wait(&self) -> u64 {
        self.start - self.sent
    }
}

impl std::fmt::Display for Refresh {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "refresh {} {} at={} start={} wait={} end={}",
            self.mode.name(),
            self.rect,
            self.sent,
            self.start,
            self.wait(),
            self.end
        )
    }
}

/// The panel: every refresh sent, in order.
#[derive(Clone, Debug, Default)]
pub struct Panel {
    pub screen: Rect,
    pub log: Vec<Refresh>,
    /// A computer's screen: a refresh shows at once and is never busy, so nothing queues.
    pub instant: bool,
}

impl Panel {
    pub fn new(screen: Rect) -> Panel {
        Panel { screen, log: Vec::new(), instant: false }
    }

    /// Sends a refresh of `rect` in `mode` at `now`: it starts once every refresh it overlaps that is still busy has
    /// ended (the driver's queue), and is busy for its mode's time (none on an instant screen).
    pub fn send(&mut self, rect: Rect, mode: Mode, now: u64) -> Refresh {
        let rect = if mode == Mode::Full { self.screen } else { rect.intersect(self.screen) };
        let start =
            self.log.iter().filter(|r| r.end > now && r.rect.overlaps(rect)).map(|r| r.end).max().unwrap_or(now);
        let busy = if self.instant { 0 } else { mode.busy_ms() };
        let r = Refresh { mode, rect, sent: now, start, end: start + busy };
        self.log.push(r);
        r
    }

    /// Whether the newest fast refresh is still showing at `now` (`display_fast_busy`).
    pub fn fast_busy(&self, now: u64) -> bool {
        self.log.iter().rev().find(|r| r.mode == Mode::Fast).is_some_and(|r| r.end > now)
    }
}

/// What the host keeps for an open app's refreshes between ticks: `AppRun`'s `worn` and `quick_at`, `KitInput`'s
/// owed pass and fast-refreshed part, and the screen's dirty part and Ui count (`App`).
#[derive(Clone, Debug, Default)]
pub struct HostModel {
    /// A call for input changed the app's picture: a pass is owed (`KitInput::owe`).
    pub owed: bool,
    /// What input passes refreshed fast since it was last taken (`KitInput::worn`). The simulator's contacts are
    /// taps, never held across a tick, so input passes are Ui and this only joins `worn` at once.
    pub input_worn: Rect,
    /// What the fast refreshes covered: owed one Clean.
    pub worn: Option<Worn>,
    /// The app goes on (`AppRun::going`), on a Grimoire that holds the clean: a pass of its was refreshed fast, and at
    /// the end of every iteration since, its next was due within the pause.
    pub going: bool,
    /// When a requested pass last refreshed something, or the app last sent a fast refresh.
    pub quick_at: Option<u64>,
    /// The part of the screen to refresh at the end of this loop iteration, and the strongest mode asked for it.
    pub dirty: Rect,
    pub dirty_mode: Option<Mode>,
    pub ui_since_full: u32,
    /// The pen near the screen (the status corner busy): the longer pause.
    pub pen_near: bool,
    /// Which Grimoire this is.
    pub grimoire: Grimoire,
}

/// What fast refreshes left for one Clean (`Worn`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Worn {
    /// What they covered.
    pub rect: Rect,
    /// When the last of them was, or what held the clean back since: the pause runs from here.
    pub at: u64,
}

/// How long a Grimoire that holds the clean holds it while nothing changes (`HOLDS_CLEAN_STILL_MS`).
pub const HOLDS_STILL_MS: u64 = 10_000;

/// The Grimoires whose loops differ for a game, each with what the ones before it do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grimoire {
    /// Before 2.5.0: a key's pass is refreshed Ui, and a requested pass does not wait for the panel.
    #[default]
    Older,
    /// 2.5.0: a key's pass is refreshed Fast while the app animates (`KEYS_FAST` answers 1, #520), and a requested
    /// pass waits, as a key's does, while the last fast refresh shows (#567).
    KeysFast,
    /// One whose `HOLDS_CLEAN` answers 1 (#651, as at `23a2c15d`): the clean waits while the app's next pass is due
    /// within the pause, whether the passes change anything or not, until nothing has changed for
    /// `HOLDS_STILL_MS`.
    HoldsClean,
}

impl HostModel {
    pub fn pause(&self) -> u64 {
        if self.pen_near {
            PAUSE_NEAR_MS
        } else {
            PAUSE_MS
        }
    }

    /// A part of the screen to refresh in `mode` with this iteration's flush (`app_invalidate`).
    pub fn invalidate(&mut self, r: Rect, mode: Mode, screen: Rect) {
        let r = r.intersect(screen);
        if r.is_empty() {
            return;
        }
        if self.dirty.is_empty() || self.dirty_mode.is_none_or(|m| mode > m) {
            self.dirty_mode = Some(mode);
        }
        self.dirty = self.dirty.union(r);
    }

    /// The end of a loop iteration (`app_flush_in`): what is dirty goes to the panel as one refresh, a Ui one counted
    /// and every 30th of them a Full.
    pub fn flush(&mut self, panel: &mut Panel, now: u64) -> Option<Refresh> {
        if self.dirty.is_empty() {
            return None;
        }
        let mut m = self.dirty_mode.take().unwrap_or(Mode::Ui);
        if m == Mode::Ui {
            self.ui_since_full += 1;
            if self.ui_since_full >= UI_PER_FULL {
                m = Mode::Full;
            }
        }
        if m == Mode::Full {
            self.ui_since_full = 0;
        }
        let r = panel.send(std::mem::replace(&mut self.dirty, Rect::EMPTY), m, now);
        Some(r)
    }

    /// A pass in `mode` refreshed `changed` (`AppRun::refreshed`): a fast one is kept for the clean, and is the app's
    /// latest fast refresh.
    pub fn refreshed(&mut self, changed: Rect, mode: Mode, now: u64) {
        if mode == Mode::Fast {
            self.input_worn = self.input_worn.union(changed);
            if !changed.is_empty() {
                self.quick_at = Some(now);
                self.going = self.grimoire >= Grimoire::HoldsClean;
            }
        }
    }

    /// Whether an app that goes on holds the clean of what it refreshed fast (`apphost_holds_clean`).
    fn holds_clean(&self, now: u64) -> bool {
        let within = |at: Option<u64>, ms: u64| at.is_some_and(|at| now.saturating_sub(at) < ms);
        self.going && within(self.quick_at, HOLDS_STILL_MS)
    }

    /// Whether the app animates at `now` (`apphost_animating`): a fast refresh within the pause, or a clean owed.
    pub fn animating(&self, now: u64) -> bool {
        self.requested_mode(now).0 == Mode::Fast
    }

    /// The clean owed waits for the pause again from `now` (`apphost_hold_clean`).
    pub fn hold_clean(&mut self, now: u64) {
        if let Some(w) = self.worn.as_mut() {
            w.at = now;
        }
    }

    /// The mode of a requested pass at `now`, and whether it is chained to the last (`apphost_tick`).
    pub fn requested_mode(&self, now: u64) -> (Mode, bool) {
        let chained = self.quick_at.is_some_and(|at| now.saturating_sub(at) < self.pause());
        let rested = self.worn.is_none() && self.input_worn.is_empty() && !chained && !self.going;
        (if rested { Mode::Ui } else { Mode::Fast }, chained)
    }

    /// After a requested pass in `mode` that changed `changed`: a change moves `quick_at`; a chained pass that
    /// changed nothing holds the owed clean back, and so does any of an app that goes on.
    pub fn after_requested(&mut self, changed: Rect, mode: Mode, chained: bool, now: u64) {
        self.refreshed(changed, mode, now);
        if !changed.is_empty() {
            self.quick_at = Some(now);
        } else if chained || self.holds_clean(now) {
            self.hold_clean(now);
        }
    }

    /// Once no contact is down, what input and requested passes refreshed fast joins what is owed the clean
    /// (`take_worn`), and the clean goes out a pause after the last of them (`apphost_wear_tick`). `next_in`: in
    /// how many ms the app's next requested pass is due, if it asked for one: an app on a Grimoire that holds the
    /// clean goes on while that is within the pause.
    pub fn wear(&mut self, now: u64, screen: Rect, next_in: Option<u64>) {
        if !self.input_worn.is_empty() {
            let was = self.worn.map_or(Rect::EMPTY, |w| w.rect);
            let rect = was.union(std::mem::replace(&mut self.input_worn, Rect::EMPTY));
            self.worn = Some(Worn { rect, at: now });
        }
        self.going &= next_in.is_some_and(|ms| ms < self.pause());
        let Some(worn) = self.worn else { return };
        if self.owed || now.saturating_sub(worn.at) < self.pause() || self.holds_clean(now) {
            return;
        }
        self.worn = None;
        self.invalidate(worn.rect, Mode::Clean, screen);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(0, 0, 1000, 1000);

    #[test]
    fn an_overlapping_refresh_queues_and_one_apart_does_not() {
        let mut p = Panel::new(SCREEN);
        let a = p.send(Rect::new(0, 0, 100, 100), Mode::Fast, 0);
        assert_eq!((a.start, a.end), (0, 188));
        let b = p.send(Rect::new(50, 50, 100, 100), Mode::Ui, 100);
        assert_eq!((b.start, b.wait(), b.end), (188, 88, 188 + 271));
        let c = p.send(Rect::new(500, 500, 10, 10), Mode::Fast, 100);
        assert_eq!(c.wait(), 0);
        // (behind the last of those it overlaps: b, which waited for a)
        let d = p.send(Rect::new(0, 0, 60, 60), Mode::Fast, 120);
        assert_eq!(d.start, 188 + 271);
        // (a Full drives the whole screen, so it waits for everything still busy)
        let e = p.send(Rect::new(0, 0, 1, 1), Mode::Full, 200);
        assert_eq!((e.rect, e.start), (SCREEN, d.end));
        assert!(p.fast_busy(d.end - 1));
        assert!(!p.fast_busy(d.end));
    }

    /// A Grimoire that holds the clean, asked for a pass every 100 ms: it holds it until 10 s after the last change,
    /// however long the app goes on, and a request past its pause lets it go at once.
    #[test]
    fn the_clean_is_held_only_so_long() {
        let part = Rect::new(0, 0, 10, 10);
        // When the clean goes out, the passes changing something every `every` ms, and one asking for `long` at 2 s.
        let clean_at = |grimoire, every: u64, long: u64| {
            let mut h = HostModel { grimoire, ..Default::default() };
            let mut p = Panel::new(SCREEN);
            let mut now = 0;
            while now < 1_800_000 {
                let (mode, chained) = h.requested_mode(now);
                let changed = if now < 200 || now % every == 0 { part } else { Rect::EMPTY };
                h.invalidate(changed, mode, SCREEN);
                h.after_requested(changed, mode, chained, now);
                let next = if now == 2_000 { long } else { 100 };
                for t in (now..now + next).step_by(20) {
                    h.wear(t, SCREEN, Some(now + next - t));
                    if h.flush(&mut p, t).is_some_and(|r| r.mode == Mode::Clean) {
                        return Some(t);
                    }
                }
                now += next;
            }
            None
        };
        let holds = Grimoire::HoldsClean;
        assert!((10_000..10_500).contains(&clean_at(holds, u64::MAX, 100).unwrap()));
        assert_eq!(clean_at(holds, 500, 100), None, "half an hour with a change every half second");
        assert_eq!(clean_at(holds, 9_000, 100), None, "and one with a change every nine seconds");
        assert_eq!(clean_at(holds, 100, 100), None, "changing all the time");
        assert!((2_150..2_200).contains(&clean_at(holds, 3_000, 180).unwrap()));
        // (one before it cleans at the first pause)
        assert!(clean_at(Grimoire::KeysFast, 500, 100).unwrap() < 500);
    }

    #[test]
    fn the_flush_takes_the_strongest_mode_and_every_thirtieth_ui_is_full() {
        let mut h = HostModel::default();
        let mut p = Panel::new(SCREEN);
        h.invalidate(Rect::new(0, 0, 10, 10), Mode::Fast, SCREEN);
        h.invalidate(Rect::new(20, 20, 10, 10), Mode::Ui, SCREEN);
        let r = h.flush(&mut p, 0).unwrap();
        assert_eq!((r.mode, r.rect), (Mode::Ui, Rect::new(0, 0, 30, 30)));
        assert!(h.flush(&mut p, 0).is_none());
        for k in 2..UI_PER_FULL {
            h.invalidate(Rect::new(0, 0, 10, 10), Mode::Ui, SCREEN);
            assert_eq!(h.flush(&mut p, k as u64 * 1000).unwrap().mode, Mode::Ui, "{k}");
        }
        h.invalidate(Rect::new(0, 0, 10, 10), Mode::Ui, SCREEN);
        assert_eq!(h.flush(&mut p, 40_000).unwrap().mode, Mode::Full);
        h.invalidate(Rect::new(0, 0, 10, 10), Mode::Fast, SCREEN);
        assert_eq!(h.flush(&mut p, 41_000).unwrap().mode, Mode::Fast);
        assert_eq!(h.ui_since_full, 0);
    }
}
