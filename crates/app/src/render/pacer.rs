//! The refresh plan (DESIGN.md 8.5) as a pure function: which zone a pass sends, or which pulse mark it toggles.
//!
//! Grimoire's host refreshes, after each pass, the bounding box of every pixel the pass changed: fast (DU) when
//! the pass is chained to the last fast one, and it cleans (a flash of that part) whatever was refreshed fast a
//! pause after the last pass that changed something. So during play the app:
//!
//! - sends at most **one** zone a pass: the first, in the order Board, Notice, Next, Hold, Stats, whose target
//!   differs from what it shows and whose last send is at least `pace` ago, so a pass's changed box lies in one
//!   zone and no part of the panel is driven again before its last fast refresh has had `pace` to finish;
//! - draws every other zone as it shows it;
//! - when it sends nothing, toggles one 4 x 4 pulse mark, so every pass changes something and stays chained
//!   (nothing is cleaned in play), the marks taken in turn so each also waits a pace;
//! - draws everything at the first pass of a screen, and changes nothing at a rest.

/// The zones, in the order they are sent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Zone {
    Board = 0,
    Notice = 1,
    Next = 2,
    Hold = 3,
    Stats = 4,
}

pub const ZONES: usize = 5;

impl Zone {
    pub const ALL: [Zone; ZONES] = [Zone::Board, Zone::Notice, Zone::Next, Zone::Hold, Zone::Stats];
}

/// What a pass draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// Every zone from its target: the first pass of a screen, a new layout, the end of a run.
    All,
    /// This zone from its target, the others as shown.
    Send(Zone),
    /// No zone sent; this pulse mark toggles.
    Pulse(usize),
    /// Nothing changes: a rest, or nothing due with the pulse off.
    Still,
}

/// What a pass knows when it plans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Input {
    /// Whether each zone's target differs from what it shows.
    pub differs: [bool; ZONES],
    /// The app's clock (ms, wrapping).
    pub now: u32,
    /// Screen pace, in ms.
    pub pace: u32,
    /// A run is live (counting down or playing) and not at a rest.
    pub live: bool,
    /// The first pass of this screen (or of a new layout).
    pub first: bool,
    /// "Keep the board fast": the pulse.
    pub pulse: bool,
}

/// What the plan remembers between passes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Pacer {
    /// When each zone was last sent (the app's clock), or never.
    pub sent_at: [Option<u32>; ZONES],
    /// The pulse marks drawn: bit i for mark i.
    pub marks: u32,
    /// The mark the next pulse toggles.
    pub next_mark: usize,
    /// The last pass drew everything. The host refreshes the next asked-for pass `Ui` (a chain starts: 271 ms,
    /// not `Fast`'s 188), so it sends no zone, only a pulse mark: a zone sent then could not go again at its pace.
    pub settling: bool,
}

/// How many pulse marks take turns at a pace: enough that each waits a pace before it changes again, with passes
/// 100 ms apart.
pub const fn pulse_marks(pace_ms: u32) -> usize {
    let n = (pace_ms / 100 + 1) as usize;
    if n < 2 {
        2
    } else {
        n
    }
}

/// The plan of one pass: a pure function of what the pacer remembers and what the pass knows.
pub fn plan(p: &Pacer, i: &Input) -> Plan {
    if i.first {
        return Plan::All;
    }
    if !i.live {
        return Plan::Still;
    }
    if p.settling {
        return if i.pulse { Plan::Pulse(p.next_mark % pulse_marks(i.pace)) } else { Plan::Still };
    }
    for z in Zone::ALL {
        let k = z as usize;
        let due = match p.sent_at[k] {
            None => true,
            Some(at) => i.now.wrapping_sub(at) >= i.pace,
        };
        if i.differs[k] && due {
            return Plan::Send(z);
        }
    }
    if i.pulse {
        Plan::Pulse(p.next_mark % pulse_marks(i.pace))
    } else {
        Plan::Still
    }
}

impl Pacer {
    /// Remembers what a pass did.
    pub fn apply(&mut self, plan: Plan, now: u32, pace: u32) {
        // (a pass that changed nothing leaves the settling as it was)
        if plan != Plan::Still {
            self.settling = plan == Plan::All;
        }
        match plan {
            Plan::All => self.sent_at = [Some(now); ZONES],
            Plan::Send(z) => self.sent_at[z as usize] = Some(now),
            Plan::Pulse(m) => {
                self.marks ^= 1 << m;
                self.next_mark = (m + 1) % pulse_marks(pace);
            }
            Plan::Still => {}
        }
    }

    /// Whether pulse mark `i` is drawn.
    pub fn mark(&self, i: usize) -> bool {
        self.marks & (1 << i) != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(differs: [bool; ZONES], now: u32) -> Input {
        Input { differs, now, pace: 200, live: true, first: false, pulse: true }
    }

    const ALL: [bool; ZONES] = [true; ZONES];
    const NONE: [bool; ZONES] = [false; ZONES];

    #[test]
    fn the_first_pass_sends_everything() {
        let p = Pacer::default();
        assert_eq!(plan(&p, &Input { first: true, ..input(NONE, 0) }), Plan::All);
        assert_eq!(plan(&p, &Input { first: true, live: false, ..input(NONE, 0) }), Plan::All);
        let mut p = Pacer::default();
        p.apply(Plan::All, 1_000, 200);
        assert_eq!(p.sent_at, [Some(1_000); ZONES]);
    }

    #[test]
    fn one_zone_a_pass_in_order_each_at_its_pace() {
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 200);
        // (100 ms on, everything differs but nothing is due: a pulse)
        assert_eq!(plan(&p, &input(ALL, 100)), Plan::Pulse(0));
        p.apply(Plan::Pulse(0), 100, 200);
        // (at the pace, the first in order)
        let mut now = 200;
        let mut sent = Vec::new();
        for _ in 0..5 {
            let pl = plan(&p, &input(ALL, now));
            let Plan::Send(z) = pl else { panic!("{pl:?}") };
            sent.push(z);
            p.apply(pl, now, 200);
            now += 100;
        }
        // (Board at 200, then Notice; Board is due again at 400 and comes first)
        assert_eq!(sent, [Zone::Board, Zone::Notice, Zone::Board, Zone::Notice, Zone::Board]);
        // (zones that do not differ are never sent)
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 200);
        p.apply(Plan::Pulse(0), 100, 200);
        assert_eq!(plan(&p, &input([false, false, false, true, true], 300)), Plan::Send(Zone::Hold));
    }

    #[test]
    fn a_zone_waits_its_pace_while_others_go() {
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 200);
        p.apply(Plan::Send(Zone::Board), 300, 200);
        // (the board changed again at 400, too soon: the stats go instead)
        assert_eq!(plan(&p, &input([true, false, false, false, true], 400)), Plan::Send(Zone::Stats));
        assert_eq!(plan(&p, &input([true, false, false, false, true], 500)), Plan::Send(Zone::Board));
        // (across the wrap of the app's clock)
        let mut p = Pacer::default();
        p.apply(Plan::All, u32::MAX - 50, 200);
        assert_eq!(plan(&p, &input(ALL, 100)), Plan::Pulse(0));
        p.apply(Plan::Pulse(0), 100, 200);
        assert_eq!(plan(&p, &input(ALL, 150)), Plan::Send(Zone::Board));
    }

    #[test]
    fn the_pass_after_a_whole_one_only_pulses() {
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 200);
        // (even with every zone due long after: the host refreshes this pass Ui, as a chain starts)
        assert_eq!(plan(&p, &input(ALL, 1_000)), Plan::Pulse(0));
        assert_eq!(plan(&p, &Input { pulse: false, ..input(ALL, 1_000) }), Plan::Still);
        // (a rest in between keeps it so)
        p.apply(Plan::Still, 500, 200);
        assert!(p.settling);
        p.apply(Plan::Pulse(0), 1_000, 200);
        assert_eq!(plan(&p, &input(ALL, 1_100)), Plan::Send(Zone::Board));
    }

    #[test]
    fn the_pulse_takes_its_marks_in_turn() {
        assert_eq!(pulse_marks(100), 2);
        assert_eq!(pulse_marks(150), 2);
        assert_eq!(pulse_marks(200), 3);
        assert_eq!(pulse_marks(400), 5);
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 200);
        let mut seen = Vec::new();
        for k in 1..=7u32 {
            let pl = plan(&p, &input(NONE, k * 100));
            let Plan::Pulse(m) = pl else { panic!("{pl:?}") };
            seen.push(m);
            p.apply(pl, k * 100, 200);
        }
        assert_eq!(seen, [0, 1, 2, 0, 1, 2, 0]);
        // (mark 0 toggled four times: drawn now)
        assert!(p.mark(0) && !p.mark(1) && !p.mark(2));
        // (no pulse when it is off)
        assert_eq!(plan(&p, &Input { pulse: false, ..input(NONE, 900) }), Plan::Still);
    }

    #[test]
    fn a_rest_changes_nothing() {
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 200);
        assert_eq!(plan(&p, &Input { live: false, ..input(ALL, 5_000) }), Plan::Still);
        let before = p;
        p.apply(Plan::Still, 5_000, 200);
        assert_eq!(p, before);
    }

    /// Property: over a long run of random changes, every pass changes at most one zone, never a zone within a
    /// pace of its last send, and a pass that sends none pulses.
    #[test]
    fn property_one_zone_never_within_its_pace() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for pace in [100u32, 150, 200, 250, 400] {
            let mut p = Pacer::default();
            p.apply(Plan::All, 0, pace);
            let mut last = [0u32; ZONES];
            let mut now = 0u32;
            for _ in 0..2_000 {
                now += 100 + (rnd() % 30) as u32;
                let r = rnd();
                let differs = core::array::from_fn(|k| r >> k & 1 == 1);
                let pl = plan(&p, &input_pace(differs, now, pace));
                match pl {
                    Plan::Send(z) => {
                        assert!(differs[z as usize]);
                        assert!(now - last[z as usize] >= pace);
                        last[z as usize] = now;
                    }
                    Plan::Pulse(m) => assert!(m < pulse_marks(pace)),
                    other => panic!("{other:?}"),
                }
                p.apply(pl, now, pace);
            }
        }
    }

    fn input_pace(differs: [bool; ZONES], now: u32, pace: u32) -> Input {
        Input { pace, ..input(differs, now) }
    }
}
