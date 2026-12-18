//! The taps of Left and Right in recorded runs, for the tap meter (DESIGN.md 6.2). Taps made on their own, on the
//! meter, run shorter than taps in play (the owner's on 2026-12-17: often under 30 ms on the meter, 45 to 107 ms in
//! play), so the DAS the meter offers comes from play: from the saved runs' inputs, read here.
//!
//! Each hold of one direction, by its press and its release in a run, is one of three (a hold while the other
//! direction is held too is left out: auto shift follows the newer of the two, DESIGN.md 6.2):
//!
//! - a **tap**: let go before it charged (`charge_at`: DAS after the press, counted as the run's engine counts it);
//! - a **slip**: it charged, was let go within `SLIP_AFTER_MS` of the charge, and a press the other way followed
//!   within `BACK_MS` with no hard drop between: a tap that ran past DAS, the slide it made taken back. A player who
//!   means to slide holds past the slide, which shows at the charge; the owner's slips ended 18 to 40 ms after it;
//! - a **slide**: any other hold that charged.

use alloc::vec::Vec;

use game_core::{counts_frames, Micros, MS};
use game_handling::{frames_after, frames_of, Action};

use crate::replay::Replay;
use crate::settings::SettingId;

/// A hold let go within this long after it charged, then taken back, was meant as a tap.
pub const SLIP_AFTER_MS: Micros = 50;
/// How soon after a slip's release the press the other way comes.
pub const BACK_MS: Micros = 600;

/// What the runs read so far hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taps {
    /// The taps' lengths, in ms, in the order read.
    pub taps: Vec<u32>,
    /// The slips' lengths, in ms.
    pub slips: Vec<u32>,
    /// How many slides.
    pub slides: u32,
}

/// One hold of one direction in a run.
#[derive(Clone, Copy, Debug)]
struct Hold {
    side: usize,
    press: Micros,
    release: Micros,
    /// The other direction was held during it.
    both: bool,
}

/// The moment a direction pressed at `press` charges in a run of `engine` at a DAS of `das`.
pub fn charge_at(engine: u16, das: Micros, press: Micros) -> Micros {
    if counts_frames(engine) {
        frames_after(press, frames_of(das))
    } else {
        press + das
    }
}

impl Taps {
    /// Reads one run's holds.
    pub fn read(&mut self, r: &Replay) {
        let das = r.header.settings.get(SettingId::Das) as Micros * MS;
        let engine = r.header.engine;
        let mut down: [Option<(Micros, bool)>; 2] = [None, None];
        let mut holds: Vec<Hold> = Vec::new();
        let mut drops: Vec<Micros> = Vec::new();
        for e in &r.events {
            let k = match e.action {
                Action::Left => 0,
                Action::Right => 1,
                Action::HardDrop => {
                    if e.down {
                        drops.push(e.t);
                    }
                    continue;
                }
                _ => continue,
            };
            if e.down {
                if down[k].is_none() {
                    let both = down[1 - k].is_some();
                    if let Some(other) = down[1 - k].as_mut() {
                        other.1 = true;
                    }
                    down[k] = Some((e.t, both));
                }
            } else if let Some((press, both)) = down[k].take() {
                holds.push(Hold { side: k, press, release: e.t, both });
            }
        }
        // (a press of either side, by its moment: the presses that may take a slide back)
        let mut presses: Vec<(Micros, usize)> = holds.iter().map(|h| (h.press, h.side)).collect();
        presses.sort_unstable();
        for h in holds.iter().filter(|h| !h.both) {
            let len = ((h.release - h.press) / MS) as u32;
            let charge = charge_at(engine, das, h.press);
            if h.release < charge {
                self.taps.push(len);
                continue;
            }
            let soon = h.release - charge < SLIP_AFTER_MS * MS;
            let back = presses.iter().any(|&(at, side)| {
                side != h.side
                    && at >= h.release
                    && at - h.release <= BACK_MS * MS
                    && !drops.iter().any(|&d| d > h.release && d < at)
            });
            if soon && back {
                self.slips.push(len);
            } else {
                self.slides += 1;
            }
        }
    }

    /// Reads every run of `runs` (each replay's bytes; one that does not decode is skipped).
    pub fn of<'a>(runs: impl IntoIterator<Item = &'a [u8]>) -> Taps {
        let mut t = Taps::default();
        for bytes in runs {
            if let Some(r) = Replay::decode(bytes) {
                t.read(&r);
            }
        }
        t
    }

    /// How many taps and slips: the holds meant as taps.
    pub fn count(&self) -> usize {
        self.taps.len() + self.slips.len()
    }

    /// The longest hold meant as a tap, slips included.
    pub fn longest(&self) -> Option<u32> {
        self.taps.iter().chain(self.slips.iter()).copied().max()
    }

    /// The longest slip.
    pub fn longest_slip(&self) -> Option<u32> {
        self.slips.iter().copied().max()
    }

    /// How many holds meant as taps last as long as a DAS of `das_ms`, counted in frames: those that may slide at
    /// it, by the part of a frame they began in.
    pub fn reaching(&self, das_ms: u32) -> usize {
        let frames = frames_of(das_ms as Micros * MS);
        self.taps
            .iter()
            .chain(self.slips.iter())
            .filter(|&&t| t as u64 * game_handling::FRAME_HZ >= frames * 1_000)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modes::ModeId;
    use crate::replay::{InputEvent, ReplayHeader};
    use crate::settings::Settings;
    use alloc::vec;

    /// A run of engine `engine` at DAS `das` whose inputs are `events`: (ms, action, down).
    fn run(engine: u16, das: u32, events: &[(u64, Action, bool)]) -> Replay {
        let mut settings = Settings::defaults();
        settings.set(SettingId::Das, das);
        Replay {
            header: ReplayHeader {
                engine,
                mode: ModeId::Vigilia,
                variant: 0,
                seed: 1,
                settings,
                countdown: false,
                end_time: 60_000 * MS,
                digest: 0,
            },
            events: events.iter().map(|&(t, action, down)| InputEvent { t: t * MS, action, down }).collect(),
        }
    }

    use Action::{HardDrop as D, Left as L, Right as R};

    #[test]
    fn a_hold_let_go_before_it_charges_is_a_tap() {
        // (DAS 100 is six frames: a press at 1,000 ms, the start of frame 60, charges at frame 66, 1,100 ms)
        let r = run(5, 100, &[(1_000, L, true), (1_099, L, false), (2_000, R, true), (2_040, R, false)]);
        let mut t = Taps::default();
        t.read(&r);
        assert_eq!((t.taps, t.slips, t.slides), (vec![99, 40], vec![], 0));
        // (let go at the charge moment itself, it charged: the handler shifts at the moment, before the release)
        let mut t = Taps::default();
        t.read(&run(5, 100, &[(1_000, L, true), (1_100, L, false)]));
        assert_eq!((t.taps.len(), t.slides), (0, 1));
    }

    #[test]
    fn engines_before_5_charge_at_das_in_microseconds() {
        // (engine 4: a press at 1,005 ms charges at 1,105; engine 5 counts frames, so not before 1,116.7)
        let events = [(1_005, L, true), (1_110, L, false)];
        let mut t = Taps::default();
        t.read(&run(4, 100, &events));
        assert_eq!((t.taps.len(), t.slides), (0, 1));
        let mut t = Taps::default();
        t.read(&run(5, 100, &events));
        assert_eq!(t.taps, [105]);
    }

    #[test]
    fn a_slide_let_go_at_once_and_taken_back_is_a_slip_and_a_slide_held_on_is_not() {
        // DAS 67, four frames: a press at 1,000 ms charges at 1,066.7.
        let r = run(
            5,
            67,
            &[
                // let go 8 ms after the charge, taken back 200 ms later: a slip of 75 ms
                (1_000, L, true),
                (1_075, L, false),
                (1_275, R, true),
                (1_300, R, false),
                (1_500, D, true),
                (1_520, D, false),
                // held on past the slide, then taken back: a slide (the player saw it slide)
                (2_000, L, true),
                (2_300, L, false),
                (2_400, R, true),
                (2_420, R, false),
                // let go at once but never taken back (a hard drop came first): a slide
                (3_000, R, true),
                (3_080, R, false),
                (3_100, D, true),
                (3_120, D, false),
                (3_200, L, true),
                (3_230, L, false),
                // let go at once, the press the other way too late: a slide
                (5_000, L, true),
                (5_080, L, false),
                (5_700, R, true),
                (5_720, R, false),
            ],
        );
        let mut t = Taps::default();
        t.read(&r);
        assert_eq!(t.slips, [75]);
        assert_eq!(t.slides, 3);
        // (the presses the other way were taps: 25, 20, 30 and 20 ms)
        assert_eq!(t.taps, [25, 20, 30, 20]);
        assert_eq!((t.count(), t.longest(), t.longest_slip()), (5, Some(75), Some(75)));
    }

    #[test]
    fn a_hold_while_the_other_direction_is_held_is_left_out() {
        // (Right pressed while Left is down: auto shift follows Right; neither hold is read)
        let r = run(
            5,
            100,
            &[
                (1_000, L, true),
                (1_030, R, true),
                (1_060, L, false),
                (1_090, R, false),
                (2_000, R, true),
                (2_050, R, false),
            ],
        );
        let mut t = Taps::default();
        t.read(&r);
        assert_eq!((t.taps, t.slips, t.slides), (vec![50], vec![], 0));
    }

    #[test]
    fn reaching_counts_the_taps_as_long_as_das_in_frames() {
        let t = Taps { taps: vec![57, 64, 83, 84], slips: vec![99, 100, 101], slides: 4 };
        // (DAS 70 counts five frames, 83.3 ms: a tap of 84 reaches it, one of 83 does not)
        assert_eq!((t.reaching(70), t.reaching(84), t.reaching(100), t.reaching(117)), (4, 2, 2, 0));
        assert_eq!(Taps::default().longest(), None);
    }

    #[test]
    fn the_runs_are_read_from_their_bytes_and_a_broken_one_is_skipped() {
        let mut bytes = Vec::new();
        run(5, 100, &[(1_000, L, true), (1_050, L, false)]).encode(&mut bytes);
        let t = Taps::of([bytes.as_slice(), &[1, 2, 3][..], bytes.as_slice()]);
        assert_eq!(t.taps, [50, 50]);
    }
}
