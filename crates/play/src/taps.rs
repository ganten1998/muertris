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
//!
//! A run whose keys came in **steps** (`in_steps`), all or a part of them, is left out: a keyboard read ten times a
//! second gives every key the time of a reading, so a tap reads as nothing or as a whole step, and its true length is
//! not in the run. Read as any other, such a run offers a DAS longer than its step, for as long as it is kept, whatever
//! reads the keys now.

use alloc::vec::Vec;

use game_core::{counts_frames, plays, Micros, MS};
use game_handling::{frames_after, frames_of, Action};

use crate::replay::Replay;
use crate::settings::SettingId;

/// A hold let go within this long after it charged, then taken back, was meant as a tap.
pub const SLIP_AFTER_MS: Micros = 50;
/// How soon after a slip's release the press the other way comes.
pub const BACK_MS: Micros = 600;

/// The shortest step `in_steps` tells, in ms: under it the times are as good as a hold needs (a keyboard's own link
/// gives steps of 7 to 30 ms).
pub const STEP_MIN_MS: u32 = 40;
/// The fewest gaps between keys that tell a step (some ten pieces).
pub const STEP_GAPS: usize = 20;
/// How many keys of a run `in_steps` looks at together: a run gone on with after its keyboard was mended (Continue) has
/// steps in a part of it alone.
pub const STEP_KEYS: usize = 40;
/// Two keys no further apart than this may be of one reading, and in steps one gap in `STEP_ONE_IN` at least is of two
/// such: a tap shorter than the step is let go in the reading it was pressed in as often as not. A slow player's even
/// taps are all about as long as each other, but a press and its release are never this near. (In the owner's kept runs
/// in steps 3 to 18 gaps of any 39.)
const STEP_ONE_MS: u32 = 5;
const STEP_ONE_IN: usize = 15;
/// Two keys further apart than one reading's and no further than this: a player pressing one key as another is let go.
const STEP_NEAR_MS: u32 = 24;
/// A gap longer than this is the player's wait, and says nothing of a step.
const STEP_WAIT_MS: u32 = 1_000;

/// Whether the times `ts` (ms, in order), or a stretch of `STEP_KEYS` of them, came in steps of `STEP_MIN_MS` or more.
/// None when the keys are too few to tell. Of the owner's kept runs in steps, 1,592 of the 1,617 stretches of `STEP_KEYS`
/// are told, and of the others none of 32,677.
pub fn in_steps(ts: impl IntoIterator<Item = u32>) -> Option<bool> {
    let ts: Vec<u32> = ts.into_iter().collect();
    let last = ts.len().saturating_sub(STEP_KEYS);
    let mut told = None;
    for at in (0..last).step_by(STEP_KEYS / 2).chain([last]) {
        match stretch_in_steps(&ts[at..ts.len().min(at + STEP_KEYS)]) {
            Some(true) => return Some(true),
            Some(false) => told = Some(false),
            None => {}
        }
    }
    // (no stretch of it could be told, half its keys sharing a reading or a long wait after each: all of it together)
    told.or_else(|| stretch_in_steps(&ts))
}

/// Whether one stretch of keys came in steps: no two of them nearer than a step but those of one reading, some of those
/// (`STEP_ONE_IN`; a player who presses one key as another is let go leaves as many gaps of 6 to 24 ms), and nine gaps of
/// ten within a fifth of a whole number of steps (keys without steps leave four of ten there).
fn stretch_in_steps(ts: &[u32]) -> Option<bool> {
    let all = ts.windows(2).map(|w| w[1].saturating_sub(w[0]));
    // (gaps of two keys of one reading, those as short that no reading makes, those shorter than a step, and the others;
    // over a second, a wait that says nothing. Counted first: they refuse nearly every stretch without steps)
    let (mut one, mut near, mut under, mut n) = (0, 0, 0, 0);
    for g in all.clone() {
        if g <= STEP_ONE_MS {
            one += 1;
        } else if g <= STEP_NEAR_MS {
            near += 1;
        } else if g < STEP_MIN_MS {
            under += 1;
        } else if g <= STEP_WAIT_MS {
            n += 1;
        }
    }
    if n + under < STEP_GAPS {
        return None;
    }
    if under > 0 || one * STEP_ONE_IN < n || near * 2 > one {
        return Some(false);
    }
    let mut gaps: Vec<u32> = Vec::with_capacity(n);
    for g in all.filter(|g| (STEP_MIN_MS..=STEP_WAIT_MS).contains(g)) {
        gaps.insert(gaps.partition_point(|&o| o < g), g);
    }
    let within = |ms: u32| gaps.partition_point(|&g| g <= ms);
    // The step: the middle one of the gaps about as long as the shortest.
    let step = gaps[within(gaps[0] * 7 / 5) / 2];
    let short = &gaps[..within(step * 5)];
    let on = short.iter().filter(|&g| (g % step).min(step - g % step) * 5 <= step).count();
    Some(on * 10 >= short.len() * 9)
}

/// What the runs read so far hold.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taps {
    /// The taps' lengths, in ms, in the order read.
    pub taps: Vec<u32>,
    /// The slips' lengths, in ms.
    pub slips: Vec<u32>,
    /// How many slides.
    pub slides: u32,
    /// How many runs were left out because their keys came in steps (`of`).
    pub stepped: u32,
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
    /// Reads one run's holds. (None of engine 8's: a DAS of the style's own was in some of them.)
    pub fn read(&mut self, r: &Replay) {
        if !plays(r.header.engine) {
            return;
        }
        let das = r.header.settings.get(SettingId::Das) as Micros * MS;
        let engine = r.header.engine;
        let mut down: [Option<(Micros, bool)>; 2] = [None, None];
        let mut holds: Vec<Hold> = Vec::new();
        // (the drops, and the presses of either side by their moment: those that may take a slide back)
        let mut drops: Vec<Micros> = Vec::new();
        let mut presses: Vec<(Micros, usize)> = Vec::new();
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
                    presses.push((e.t, k));
                }
            } else if let Some((press, both)) = down[k].take() {
                holds.push(Hold { side: k, press, release: e.t, both });
            }
        }
        // (one never let go is no hold)
        presses.retain(|&(at, k)| down[k].is_none_or(|d| d.0 != at));
        for h in holds.iter().filter(|h| !h.both) {
            let len = ((h.release - h.press) / MS) as u32;
            let charge = charge_at(engine, das, h.press);
            if h.release < charge {
                self.taps.push(len);
                continue;
            }
            let soon = h.release - charge < SLIP_AFTER_MS * MS;
            // (looked for only where it tells a slip, and from the release on: every slide held to every press of its run
            // took a long save past what a call of the module may take)
            let back = || {
                let from = presses.partition_point(|p| p.0 < h.release);
                let drop = drops.get(drops.partition_point(|&d| d <= h.release)).copied().unwrap_or(Micros::MAX);
                let by = drop.min(h.release + BACK_MS * MS);
                presses[from..].iter().take_while(|p| p.0 <= by).any(|p| p.1 != h.side)
            };
            if soon && back() {
                self.slips.push(len);
            } else {
                self.slides += 1;
            }
        }
    }

    /// Reads every run of `runs` (each replay's bytes, oldest first; one that does not decode is skipped) but those
    /// whose keys came in steps, which are only counted. A run too short to tell is taken as the last one told before
    /// it, or as the first told after it when none was.
    pub fn of<'a>(runs: impl IntoIterator<Item = &'a [u8]>) -> Taps {
        let mut read: Vec<(Option<bool>, Taps)> = Vec::new();
        for bytes in runs {
            if let Some(r) = Replay::decode(bytes).filter(|r| plays(r.header.engine)) {
                let mut one = Taps::default();
                one.read(&r);
                read.push((in_steps(r.events.iter().map(|e| (e.t / MS) as u32)), one));
            }
        }
        let mut steps = read.iter().find_map(|r| r.0).unwrap_or(false);
        let mut t = Taps::default();
        for (told, one) in read {
            steps = told.unwrap_or(steps);
            if steps {
                t.stepped += 1;
            } else {
                t.taps.extend(one.taps);
                t.slips.extend(one.slips);
                t.slides += one.slides;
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
    use alloc::{format, vec};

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
                versus: None,
            },
            events: events.iter().map(|&(t, action, down)| InputEvent { t: t * MS, action, down }).collect(),
            outside: vec![],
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
    fn an_arcade_run_is_read_as_any_other_but_engine_8s() {
        let taps = |engine: u16| {
            let mut r = run(engine, 100, &[(1_000, L, true), (1_050, L, false)]);
            r.header.settings.set(SettingId::ControlStyle, 1);
            let mut t = Taps::default();
            t.read(&r);
            t.taps
        };
        assert_eq!([7, 8, 9].map(taps), [vec![50], vec![], vec![50]]);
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
        let t = Taps { taps: vec![57, 64, 83, 84], slips: vec![99, 100, 101], slides: 4, stepped: 0 };
        // (DAS 70 counts five frames, 83.3 ms: a tap of 84 reaches it, one of 83 does not)
        assert_eq!((t.reaching(70), t.reaching(84), t.reaching(100), t.reaching(117)), (4, 2, 2, 0));
        assert_eq!(Taps::default().longest(), None);
    }

    /// Taps of Left and Right as a player makes them: 45 to 107 ms long, 105 to 304 ms from press to press (a fixed
    /// little generator).
    fn keys(n: usize) -> Vec<(u32, Action, bool)> {
        let (mut t, mut x, mut v) = (1_000u32, 7u32, Vec::new());
        for i in 0..n {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            let side = if i % 3 == 0 { L } else { R };
            v.push((t, side, true));
            v.push((t + 45 + (x >> 16) % 63, side, false));
            t += 105 + (x >> 8) % 200;
        }
        v.sort_by_key(|e| e.0);
        v
    }

    /// The same keys as a host that reads its keyboard every 102 ms gives them, each reading up to 6 ms late.
    fn read_in_steps(keys: &[(u32, Action, bool)]) -> Vec<(u32, Action, bool)> {
        keys.iter().map(|&(t, a, down)| ((t / 102 + 1) * 102 + (t / 102 * 5) % 7, a, down)).collect()
    }

    #[test]
    fn keys_read_ten_times_a_second_come_in_steps_and_keys_read_as_they_arrive_do_not() {
        let steps = |v: &[(u32, Action, bool)]| in_steps(v.iter().map(|e| e.0));
        let played = keys(120);
        assert_eq!(steps(&played), Some(false));
        // (a keyboard's link of 11.25 or 30 ms is no step)
        for link in [1_125u32, 3_000] {
            let ts = played.iter().map(|e| e.0 * 100 / link * link / 100 + link / 100);
            assert_eq!(in_steps(ts), Some(false));
        }
        assert_eq!(steps(&read_in_steps(&played)), Some(true));
        // Every stretch of a run long enough to tell is told right, and one too short tells nothing.
        for at in 0..100 {
            let part = &played[at..at + 60];
            assert_eq!((steps(part), steps(&read_in_steps(part))), (Some(false), Some(true)), "from key {at}");
        }
        assert_eq!(steps(&read_in_steps(&played[..12])), None);
        assert_eq!(in_steps([]), None);
    }

    #[test]
    fn a_run_whose_keys_came_in_steps_is_counted_and_not_read() {
        let bytes = |keys: &[(u32, Action, bool)]| {
            let events: Vec<_> = keys.iter().map(|&(t, a, down)| (t as u64, a, down)).collect();
            let mut b = Vec::new();
            run(9, 117, &events).encode(&mut b);
            b
        };
        let (good, short) = (keys(60), keys(4));
        let (stepped, short_stepped) = (read_in_steps(&good), read_in_steps(&short));
        let of = |runs: &[&[(u32, Action, bool)]]| {
            let all: Vec<Vec<u8>> = runs.iter().map(|k| bytes(k)).collect();
            Taps::of(all.iter().map(|b| b.as_slice()))
        };
        // Alone, the run as it was played: every tap under 108 ms. In steps its taps are 0 or some 102 ms: left out.
        let t = of(&[&good]);
        assert_eq!((t.count(), t.stepped), (60, 0));
        assert!(t.longest().unwrap() < 108);
        let t = of(&[&stepped]);
        assert_eq!((t.count(), t.slides, t.longest(), t.stepped), (0, 0, None, 1));
        // An old run in steps changes nothing of what the runs since say.
        assert_eq!(of(&[&stepped, &good]), Taps { stepped: 1, ..of(&[&good]) });
        // One too short to tell goes with the run told before it, or the first told after it; alone it is read.
        assert_eq!(of(&[&stepped, &short_stepped]).stepped, 2);
        assert_eq!(of(&[&short_stepped, &stepped, &good, &short]), Taps { stepped: 2, ..of(&[&good, &short]) });
        assert_eq!((of(&[&short]).count(), of(&[&short]).stepped), (4, 0));
    }

    /// A run paused while its keys were read ten times a second and gone on with after (Continue): its first keys are in
    /// steps, the others as they were made. The step's 102 ms are no tap of the player's, however the run is split.
    #[test]
    fn a_run_with_a_part_in_steps_is_left_out_whole() {
        let bytes = |keys: &[(u32, Action, bool)]| {
            let events: Vec<_> = keys.iter().map(|&(t, a, down)| (t as u64, a, down)).collect();
            let mut b = Vec::new();
            run(9, 117, &events).encode(&mut b);
            b
        };
        // (taps of 45 to 75 ms)
        let short: Vec<(u32, Action, bool)> =
            keys(120).chunks(2).flat_map(|c| [c[0], (c[0].0 + 45 + (c[1].0 - c[0].0) % 31, c[0].1, false)]).collect();
        let as_played = Taps::of([bytes(&short).as_slice()]);
        assert!(as_played.longest().unwrap() <= 75 && as_played.stepped == 0, "{as_played:?}");
        for part in [25, 50, 75, 90, 100] {
            let cut = short.len() * part / 200 * 2;
            for first in [true, false] {
                let (a, b) = short.split_at(if first { cut } else { short.len() - cut });
                let late = |v: &[(u32, Action, bool)]| v.iter().map(|&(t, a, d)| (t + 200, a, d)).collect::<Vec<_>>();
                let mixed = if first {
                    [read_in_steps(a), late(b)].concat()
                } else {
                    [a.to_vec(), late(&read_in_steps(b))].concat()
                };
                let t = Taps::of([bytes(&mixed).as_slice()]);
                assert_eq!((t.stepped, t.longest()), (1, None), "{part} of 100 keys in steps, the first {first}");
            }
        }
    }

    /// A player who taps once and looks (taps of 80 to 110 ms, half a second and more from each to the next) has keys that
    /// came as they were made. Nothing but the taps' own lengths is near a step there, and they are all about as long as
    /// each other: no two keys of one reading, no step. Nor is there one when the drop is pressed as the direction is let
    /// go, up to 20 ms before it or after. The same keys read in steps are told.
    #[test]
    fn a_slow_players_even_taps_are_no_steps() {
        for (long, wide, wait, more) in [(80, 31, 600, 400), (85, 21, 650, 150), (88, 5, 183, 5), (80, 31, 1_000, 900)]
        {
            for drops in [false, true] {
                let mut x = 7u32;
                let mut dice = |n: u32| {
                    x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                    (x >> 16) % n
                };
                let (mut t, mut v) = (1_000u32, Vec::new());
                for _ in 0..200 {
                    let up = t + long + dice(wide);
                    v.extend([(t, L, true), (up, L, false)]);
                    if drops {
                        let drop = up + dice(41) - 20;
                        v.extend([(drop, D, true), (drop + long + dice(wide), D, false)]);
                    }
                    t += wait + dice(more);
                }
                v.sort_by_key(|e| e.0);
                let case = format!("taps of {long} ms and {wide} more, {wait} apart and {more} more, drops {drops}");
                assert_eq!(in_steps(v.iter().map(|e| e.0)), Some(false), "{case}");
                assert_eq!(in_steps(read_in_steps(&v).iter().map(|e| e.0)), Some(true), "{case}");
            }
        }
    }

    #[test]
    fn the_runs_are_read_from_their_bytes_and_a_broken_one_is_skipped() {
        let mut bytes = Vec::new();
        run(5, 100, &[(1_000, L, true), (1_050, L, false)]).encode(&mut bytes);
        let t = Taps::of([bytes.as_slice(), &[1, 2, 3][..], bytes.as_slice()]);
        assert_eq!(t.taps, [50, 50]);
    }
}
