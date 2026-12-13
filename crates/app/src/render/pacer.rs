//! The refresh plan (DESIGN.md 8.5) as a pure function: which zone a pass sends, or which pulse mark it toggles.
//!
//! Grimoire's host refreshes, after each pass, the bounding box of every pixel the pass changed: fast (DU) when
//! the pass is chained to the last fast one, and it cleans (a flash of that part) whatever was refreshed fast a
//! pause after the last pass that changed something. So during play the app:
//!
//! - sends at most **one** zone a pass, of those whose target differs from what it shows and whose last send is at
//!   least `pace` ago: the Board when it is due, else the one of the others (Notice, Next, Hold, Stats) sent
//!   longest ago, in that order on a tie. So a pass's changed box lies in one zone, no part of the panel is
//!   driven again before its last fast refresh has had `pace` to finish, and a zone that changes at every turn
//!   (Next, at five pieces a second or more) cannot keep another (Stats) waiting for good;
//! - draws every other zone as it shows it;
//! - when it sends nothing, toggles one 4 x 4 pulse mark, so every pass changes something and stays chained
//!   (nothing is cleaned in play), the marks taken in turn so each also waits a pace;
//! - draws everything at the first pass of a screen, and changes nothing at a rest;
//! - on a pass a key brought (a host that refreshes keys fast while the app animates: `metric::KEYS_FAST`), sends
//!   the board's piece at once, whatever the pace: the piece's cells alone, the ghost left as shown, so the
//!   change is the small box around the piece (a small fast update, which the panel takes at pen speed) and the
//!   ghost follows on the next frame. The host holds a key's pass while the panel's last fast refresh still shows,
//!   so these cannot queue.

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
    /// The board's piece from its target (its ghost as shown), the other zones as shown: a pass a key brought.
    Piece,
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
    /// The pass a key brought, on a host that refreshes it fast.
    pub keyed: bool,
    /// The board's piece (its cells other than the ghost's) differs from what it shows.
    pub piece_differs: bool,
}

/// The pass a live run asks for, and the one after a pass that drew everything: a whole-screen refresh (Ui, 271
/// ms on the panel) must end first, or the next passes' small refreshes queue behind it.
pub const FRAME_MS: u32 = 100;
pub const SETTLE_MS: u32 = 300;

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
    /// When the last pass that changed something was (the app's clock).
    pub drawn_at: Option<u32>,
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
    // A key's pass: the piece at once. (Not while a whole-screen refresh settles: that one is not fast, and the
    // host does not hold the key's pass for it.)
    if i.keyed && i.piece_differs && !p.settling {
        return Plan::Piece;
    }
    // A pass the host brings sooner than a frame after the last that changed something changes nothing: its
    // refresh would queue behind that one's. (Grimoire takes a request the app made during a pass that input
    // owed as due in the same tick: DESIGN.md 12.10.)
    if p.drawn_at.is_some_and(|at| i.now.wrapping_sub(at) < FRAME_MS) {
        return Plan::Still;
    }
    if p.settling {
        return if i.pulse { Plan::Pulse(p.next_mark % pulse_marks(i.pace)) } else { Plan::Still };
    }
    // (how long ago a zone was last sent: never is longest)
    let age = |k: usize| p.sent_at[k].map_or(u32::MAX, |at| i.now.wrapping_sub(at));
    let ready = |k: usize| i.differs[k] && age(k) >= i.pace;
    // The board first: it is what the player watches. Then the zone kept waiting longest, so a fast player's Next,
    // which changes at each of its turns, still leaves the stats theirs.
    if ready(Zone::Board as usize) {
        return Plan::Send(Zone::Board);
    }
    let mut pick: Option<Zone> = None;
    for z in Zone::ALL[1..].iter().copied() {
        let k = z as usize;
        if ready(k) && pick.is_none_or(|q| age(k) > age(q as usize)) {
            pick = Some(z);
        }
    }
    if let Some(z) = pick {
        return Plan::Send(z);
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
            self.drawn_at = Some(now);
        }
        match plan {
            Plan::All => self.sent_at = [Some(now); ZONES],
            Plan::Send(z) => self.sent_at[z as usize] = Some(now),
            // (the board is not counted sent: its ghost is still to go, at the next frame)
            Plan::Piece => {}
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

    /// The pass a live run asks for at `now` before it plans: `SETTLE_MS` after a pass that drew everything (what is
    /// left of it, when the host brought this pass early), else a frame.
    pub fn next_ms(&self, now: u32) -> u32 {
        match self.drawn_at {
            Some(at) if self.settling => SETTLE_MS.saturating_sub(now.wrapping_sub(at)).max(FRAME_MS),
            _ => FRAME_MS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(differs: [bool; ZONES], now: u32) -> Input {
        Input { differs, now, pace: 200, live: true, first: false, pulse: true, keyed: false, piece_differs: false }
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
        // (Board at 200, then Notice, first of the others on a tie; Board is due again at 400 and comes first;
        // at 500 Next has waited longer than Notice)
        assert_eq!(sent, [Zone::Board, Zone::Notice, Zone::Board, Zone::Next, Zone::Board]);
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
        assert_eq!(plan(&p, &input(ALL, 200)), Plan::Send(Zone::Board));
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

    /// Grimoire takes a request made during a pass input owed (Resume) as due at once: the pass it brings, a few
    /// ms after the whole one, changes nothing and asks for the rest of the settle.
    #[test]
    fn a_pass_brought_early_changes_nothing_and_asks_for_the_rest() {
        let mut p = Pacer::default();
        p.apply(Plan::All, 1_000, 200);
        assert_eq!(p.next_ms(1_000), SETTLE_MS);
        assert_eq!(plan(&p, &input(ALL, 1_025)), Plan::Still);
        p.apply(Plan::Still, 1_025, 200);
        assert_eq!(p.next_ms(1_025), 275);
        // (on time it pulses, as the pass after a whole one does, and the frames go on)
        assert_eq!(plan(&p, &input(ALL, 1_300)), Plan::Pulse(0));
        assert_eq!(p.next_ms(1_300), FRAME_MS);
        p.apply(Plan::Pulse(0), 1_300, 200);
        assert_eq!(p.next_ms(1_400), FRAME_MS);
        // (and a pass sooner than a frame after one that drew is still)
        assert_eq!(plan(&p, &input(ALL, 1_350)), Plan::Still);
        assert_eq!(plan(&p, &input(ALL, 1_400)), Plan::Send(Zone::Board));
        // (across the wrap of the app's clock)
        let mut p = Pacer::default();
        p.apply(Plan::All, u32::MAX - 10, 200);
        assert_eq!(plan(&p, &input(ALL, 20)), Plan::Still);
        assert_eq!(p.next_ms(20), SETTLE_MS - 31);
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

    /// A fast player's Next changes at every one of its turns; the stats, which change every second, still go
    /// out within a few passes of each other (a run at ten pieces a second once showed 0:00 to the end).
    #[test]
    fn a_zone_that_always_changes_does_not_starve_the_others() {
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 200);
        p.apply(Plan::Pulse(0), 100, 200);
        let mut stats_at = Vec::new();
        let mut now = 200;
        for _ in 0..40 {
            // (the board, Next and the stats always differ; Notice and Hold never)
            let pl = plan(&p, &input([true, false, true, false, true], now));
            if pl == Plan::Send(Zone::Stats) {
                stats_at.push(now);
            }
            p.apply(pl, now, 200);
            now += 100;
        }
        assert!(stats_at.len() >= 9, "{stats_at:?}");
        assert!(stats_at.windows(2).all(|w| w[1] - w[0] <= 400), "{stats_at:?}");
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

    #[test]
    fn a_key_sends_the_piece_at_once_whatever_the_pace() {
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 200);
        p.apply(Plan::Pulse(0), 300, 200);
        p.apply(Plan::Send(Zone::Board), 400, 200);
        // (10 ms after the board went: a frame's guard and the pace would both hold it)
        let k = Input { keyed: true, piece_differs: true, ..input(ALL, 410) };
        assert_eq!(plan(&p, &k), Plan::Piece);
        p.apply(Plan::Piece, 410, 200);
        // (the board is not counted sent: once its pace is up, the ghost goes)
        assert_eq!(p.sent_at[Zone::Board as usize], Some(400));
        assert_eq!(plan(&p, &input(ALL, 600)), Plan::Send(Zone::Board));
        // (a key that moved nothing plans as any pass: here the frame's guard)
        let k = Input { keyed: true, piece_differs: false, ..input(ALL, 450) };
        assert_eq!(plan(&p, &k), Plan::Still);
        // (an ordinary pass never sends the piece alone)
        assert_ne!(plan(&p, &Input { piece_differs: true, ..input(ALL, 600) }), Plan::Piece);
    }

    #[test]
    fn a_key_waits_while_a_whole_screen_refresh_settles_and_at_rests() {
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 200);
        let k = Input { keyed: true, piece_differs: true, ..input(ALL, 150) };
        assert_ne!(plan(&p, &k), Plan::Piece);
        assert_eq!(plan(&p, &Input { live: false, ..k }), Plan::Still);
    }
}
