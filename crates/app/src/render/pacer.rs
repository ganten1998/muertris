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
//!   (nothing is cleaned in play), the marks taken in turn so each also waits a pace. On a host that holds the
//!   clean for as long as the passes come (`metric::HOLDS_CLEAN`), a mark only starts the chain (`Pacer::follow`),
//!   each being a refresh the next key would wait behind, and goes again where the host would hold it no longer
//!   (`Pacer::hold_ends`);
//! - draws everything at the first pass of a screen, and changes nothing at a rest;
//! - on a pass a key brought (a host that refreshes keys fast while the app animates: `metric::KEYS_FAST`), sends
//!   the board at once, whatever the pace: the piece and its ghost together, so the ghost never trails the piece.
//!   Their change is two small bands far apart (the piece's rows and the ghost's), which a host whose small fast
//!   refreshes are quicker than its large ones refreshes apart (Grimoire #542: the Manta), and the Kindle and a
//!   computer refresh in the same time whatever the box. The board counts as sent, so the pace holds the next
//!   send of it. The host holds a key's pass while the panel's last fast refresh still shows, so these cannot
//!   queue.
//!
//! The pace is Screen pace held to the host's floor for asked-for passes (`effective_pace`: 50 on a host whose
//! floor is 100 is 100 in every respect), and a live run asks for its passes a frame apart: 100 ms, or the pace
//! when that is shorter (`frame_ms`: 50 on a host whose floor is 50), so a zone due at its pace has a pass to go in.
//!
//! All of that is for a panel. On a screen that shows each frame as soon as it is sent (a computer's: a host whose
//! floor is under `FLOOR_MIN_MS`, `instant`), every pass sends every zone that changed (`Plan::Every`), nothing
//! settles and no mark pulses, and a live run asks for its passes at the host's floor, Screen pace aside: the
//! screen's own refresh (8 ms at 120 Hz). The owner, 2026-12-17: "we need desktop to be unfettered".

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
    /// Every zone from its target, on an instant screen: nothing settles after it.
    Every,
    /// This zone from its target, the others as shown.
    Send(Zone),
    /// The board from its target (the piece with its ghost), the other zones as shown: a pass a key brought.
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
    /// The host's screen shows each frame as soon as it is sent (`instant`).
    pub instant: bool,
    /// The host holds the clean while the app's next pass is due within its pause, whether the passes change
    /// anything or not (`metric::HOLDS_CLEAN`): once the chain runs (`Pacer::chained`) no mark pulses, until its
    /// hold is about to end (`Pacer::hold_ends`).
    pub holds: bool,
}

/// The pass a live run asks for at a pace of 100 ms or more (a frame), and the one after a pass that drew
/// everything: a whole-screen refresh (Ui, 271 ms on the panel) must end first, or the next passes' small refreshes
/// queue behind it.
pub const FRAME_MS: u32 = 100;
pub const SETTLE_MS: u32 = 300;
/// How soon after the last fast refresh a pass must come to be sure of its own (`Pacer::follow`): the host's pause of
/// 150 ms, less what its clock and the app's may be apart in two passes.
pub const CHAIN_MS: u32 = 140;
/// Passes further apart than this are no longer one chain, whatever the host held in between: past the longest a pass
/// waits in play, for a fast refresh still showing (some 200 ms) and the loop's wake.
pub const CHAIN_GAP_MS: u32 = 400;
/// Such a host holds the clean for 10 s while nothing changes, then it goes, in the middle of play too (docs/KIT.md
/// there, "How a pass follows input"). A little before, a mark puts it off.
pub const HOLD_STILL_MS: u32 = 9_000;
/// The one longer wait a run asks for with "Keep the board fast" off, on a host that holds the clean while passes
/// come: past the host's pause of 150 ms, which lets the clean go, by one of the loop's wakes of 30 ms. A key's
/// pass still comes at once.
pub const LET_CLEAN_MS: u32 = 180;

/// The host's floor for asked-for passes (`request_redraw` holds a shorter request to it) on a Grimoire that does
/// not say, and the most the game takes a host's answer for.
pub const FLOOR_MS: u32 = 100;
/// The least floor of a panel: the Supernote port's (Grimoire #542). A floor under it is an instant screen's.
pub const FLOOR_MIN_MS: u32 = 50;
/// The least floor the game takes a host's answer for: a screen of 250 Hz.
pub const FLOOR_INSTANT_MIN_MS: u32 = 4;

/// The host's floor from what its metric `REDRAW_MIN` (52) answers: the answer from 4 to 100 ms, else 100 (an
/// older Grimoire answers -1, and its floor is 100). Under 50 it is a computer's screen's refresh (`instant`).
pub const fn host_floor(answer: i32) -> u32 {
    if answer >= FLOOR_INSTANT_MIN_MS as i32 && answer <= FLOOR_MS as i32 {
        answer as u32
    } else {
        FLOOR_MS
    }
}

/// A host whose floor is under a panel's least shows each frame as soon as it is sent: a computer's screen, where
/// the game draws at the screen's own refresh, every zone that changed each pass.
pub const fn instant(floor: u32) -> bool {
    floor < FLOOR_MIN_MS
}

/// The pace play keeps: Screen pace, never under the host's floor. So a pace of 50 on a host that holds requests to
/// 100 is a pace of 100: the same frames, the same plans, the same pulse.
pub const fn effective_pace(pace: u32, floor: u32) -> u32 {
    if pace > floor {
        pace
    } else {
        floor
    }
}

/// How long after a pass a live run asks for the next, at an effective `pace`: a frame of 100 ms, or the pace when
/// it is shorter, so a zone due again at its pace finds a pass to go in.
pub const fn frame_ms(pace: u32) -> u32 {
    if pace < FRAME_MS {
        pace
    } else {
        FRAME_MS
    }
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
    /// When the last pass that changed something was (the app's clock).
    pub drawn_at: Option<u32>,
    /// The host's `quick_at`, as the app can know it: when an asked-for pass last changed something, or a key's pass
    /// did as a fast one.
    pub quick_at: Option<u32>,
    /// The chain runs: a fast refresh has gone out and its clean is owed, so every pass that changes something is
    /// refreshed fast until the passes stop (`follow`). Read only on a host that holds the clean (`Input::holds`).
    pub chained: bool,
    /// The last pass changed nothing.
    pub still: bool,
    /// When the run asked for the wait that lets the host clean (`lets_clean`), until the next pass.
    pub let_at: Option<u32>,
}

/// How many pulse marks take turns at a pace: enough that each waits a pace before it changes again, with passes a
/// frame apart. At 100 ms and over a frame is 100 and the marks change every (pace / 100 + 1) frames, more than a
/// pace; at 50 (a frame of 50) the two marks change every other frame, 100 ms, twice the pace.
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
    // An instant screen: every zone that changed, at every pass (the first draws them all).
    if i.instant {
        return if i.first || i.differs.iter().any(|&d| d) { Plan::Every } else { Plan::Still };
    }
    if i.first {
        return Plan::All;
    }
    if !i.live {
        return Plan::Still;
    }
    // A key's pass: the piece and its ghost at once. (Not while a whole-screen refresh settles: that one is not fast, and the
    // host does not hold the key's pass for it.)
    if i.keyed && i.differs[Zone::Board as usize] && !p.settling {
        return Plan::Piece;
    }
    // A pass the host brings sooner than a frame after the last that changed something changes nothing: its
    // refresh would queue behind that one's. (Grimoire takes a request the app made during a pass that input
    // owed as due in the same tick: DESIGN.md 12.10.)
    if p.drawn_at.is_some_and(|at| i.now.wrapping_sub(at) < frame_ms(i.pace)) {
        return Plan::Still;
    }
    if p.settling {
        if i.pulse {
            return Plan::Pulse(p.next_mark % pulse_marks(i.pace));
        }
        // (no pulse to start the chain, Keep the board fast off: once the whole refresh has settled the zones go as
        // at any pass, the first of them refreshed Ui. Held Still for good, play would never be drawn again)
        if p.drawn_at.is_some_and(|at| i.now.wrapping_sub(at) < SETTLE_MS) {
            return Plan::Still;
        }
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
    if i.pulse && (!i.holds || !p.chained || p.hold_ends(i.now)) {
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
            Plan::All | Plan::Every => self.sent_at = [Some(now); ZONES],
            Plan::Send(z) => self.sent_at[z as usize] = Some(now),
            // (the board went whole, its ghost with its piece: the pace holds its next send)
            Plan::Piece => self.sent_at[Zone::Board as usize] = Some(now),
            Plan::Pulse(m) => {
                self.marks ^= 1 << m;
                self.next_mark = (m + 1) % pulse_marks(pace);
            }
            Plan::Still => {}
        }
    }

    /// Follows what the host makes of its fast refreshes (DESIGN.md 2.5) after a pass that did `plan` at `now`:
    /// `keyed`, a key brought it; `live`, the run is live; `near`, the pass came soon enough after the last
    /// (`CHAIN_GAP_MS`). An asked-for pass is refreshed fast within the pause of the last such refresh, or while a
    /// clean is owed; else it is refreshed at full depth, and the next is within its pause. A key's is fast in the
    /// same cases, and at full depth it starts nothing. So after a whole-screen refresh, or a rest, two passes in a
    /// row must change something before the host has a clean to hold. (A pass that comes late starts the chain
    /// anew, but the host may hold the same clean yet.)
    pub fn follow(&mut self, plan: Plan, now: u32, keyed: bool, live: bool, near: bool) {
        // (the wait for the clean is over, or a key's pass came before its end)
        let cleaned = self.let_at.filter(|&at| at != now).map(|at| now.wrapping_sub(at) >= LET_CLEAN_MS);
        if cleaned.is_some() {
            self.let_at = None;
        }
        let near = near && cleaned != Some(true);
        self.still = plan == Plan::Still;
        if !live || !near || plan == Plan::All {
            self.chained = false;
            self.quick_at = None;
        } else if plan != Plan::Still {
            self.chained |= self.quick_at.is_some_and(|at| now.wrapping_sub(at) < CHAIN_MS);
            if self.chained || !keyed {
                self.quick_at = Some(now);
            }
        }
    }

    /// Whether the host is about to hold the clean no longer (`HOLD_STILL_MS`), so that a mark is to put it off.
    pub fn hold_ends(&self, now: u32) -> bool {
        self.quick_at.is_some_and(|at| now.wrapping_sub(at) >= HOLD_STILL_MS)
    }

    /// With "Keep the board fast" off on a host that holds the clean while passes come: whether the pass at `now`
    /// is to ask for the next past the host's pause (`LET_CLEAN_MS`), so the clean goes out: once, when the pass
    /// before it changed nothing. (This one has yet to plan, and a clean right after a change would hold up the
    /// next.) The chain ends with the wait (`follow`), or goes on when a key brings a pass into it.
    pub fn lets_clean(&mut self, now: u32) -> bool {
        let lets = self.still && self.chained && self.let_at.is_none();
        if lets {
            self.let_at = Some(now);
        }
        lets
    }

    /// Whether pulse mark `i` is drawn.
    pub fn mark(&self, i: usize) -> bool {
        self.marks & (1 << i) != 0
    }

    /// The pass a live run asks for at `now` before it plans, at an effective `pace`: `SETTLE_MS` after a pass that
    /// drew everything (what is left of it, when the host brought this pass early), else a frame (`frame_ms`).
    pub fn next_ms(&self, now: u32, pace: u32) -> u32 {
        let frame = frame_ms(pace);
        match self.drawn_at {
            Some(at) if self.settling => SETTLE_MS.saturating_sub(now.wrapping_sub(at)).max(frame),
            _ => frame,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(differs: [bool; ZONES], now: u32) -> Input {
        Input {
            differs,
            now,
            pace: 200,
            live: true,
            first: false,
            pulse: true,
            keyed: false,
            instant: false,
            holds: false,
        }
    }

    #[test]
    fn an_instant_screen_sends_every_zone_that_changed_at_every_pass_and_nothing_settles() {
        // (a floor under 50 is a computer's screen's refresh; an answer outside 4..=100 is an older host's 100)
        for (answer, floor) in
            [(8, 8), (16, 16), (4, 4), (49, 49), (50, 50), (100, 100), (3, 100), (101, 100), (-1, 100)]
        {
            assert_eq!(host_floor(answer), floor, "an answer of {answer}");
        }
        assert!(instant(8) && instant(49) && !instant(50) && !instant(100));
        let mut p = Pacer::default();
        let i = |differs: [bool; ZONES], now: u32| Input { instant: true, pace: 8, ..input(differs, now) };
        // The first pass draws everything, and the next pass is due at the floor: nothing settles.
        assert_eq!(plan(&p, &Input { first: true, ..i(NONE, 0) }), Plan::Every);
        p.apply(Plan::Every, 0, 8);
        assert!(!p.settling);
        assert_eq!(p.next_ms(0, 8), 8);
        // Every zone that changed goes at every pass, however soon after the last; nothing pulses.
        let mut two = NONE;
        two[Zone::Board as usize] = true;
        two[Zone::Stats as usize] = true;
        assert_eq!(plan(&p, &i(two, 1)), Plan::Every);
        assert_eq!(plan(&p, &i(NONE, 9)), Plan::Still);
        assert_eq!(plan(&p, &Input { keyed: true, ..i(two, 10) }), Plan::Every);
        // (the end of a run, no longer live, still shows)
        assert_eq!(plan(&p, &Input { live: false, ..i(ALL, 20) }), Plan::Every);
        p.apply(Plan::Every, 20, 8);
        assert_eq!((p.marks, p.sent_at), (0, [Some(20); ZONES]));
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
        // (with the pulse off: still until the settle is over, then the board as at any pass)
        assert_eq!(plan(&p, &Input { pulse: false, ..input(ALL, SETTLE_MS - 1) }), Plan::Still);
        assert_eq!(plan(&p, &Input { pulse: false, ..input(ALL, 1_000) }), Plan::Send(Zone::Board));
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
        assert_eq!(p.next_ms(1_000, 200), SETTLE_MS);
        assert_eq!(plan(&p, &input(ALL, 1_025)), Plan::Still);
        p.apply(Plan::Still, 1_025, 200);
        assert_eq!(p.next_ms(1_025, 200), 275);
        // (on time it pulses, as the pass after a whole one does, and the frames go on)
        assert_eq!(plan(&p, &input(ALL, 1_300)), Plan::Pulse(0));
        assert_eq!(p.next_ms(1_300, 200), FRAME_MS);
        p.apply(Plan::Pulse(0), 1_300, 200);
        assert_eq!(p.next_ms(1_400, 200), FRAME_MS);
        // (and a pass sooner than a frame after one that drew is still)
        assert_eq!(plan(&p, &input(ALL, 1_350)), Plan::Still);
        assert_eq!(plan(&p, &input(ALL, 1_400)), Plan::Send(Zone::Board));
        // (across the wrap of the app's clock)
        let mut p = Pacer::default();
        p.apply(Plan::All, u32::MAX - 10, 200);
        assert_eq!(plan(&p, &input(ALL, 20)), Plan::Still);
        assert_eq!(p.next_ms(20, 200), SETTLE_MS - 31);
    }

    /// The host's floor is its metric's answer from 4 to 100 ms, else 100 (under 50, a computer's screen); the pace
    /// is held to it, and a frame is 100 ms or the pace when that is shorter.
    #[test]
    fn the_pace_is_held_to_the_host_s_floor_and_a_frame_to_the_pace() {
        assert_eq!([4, 8, 30, 49, 50, 75, 100].map(host_floor), [4, 8, 30, 49, 50, 75, 100]);
        assert_eq!([-1, 0, 3, 101, 1_000].map(host_floor), [FLOOR_MS; 5]);
        assert_eq!(effective_pace(50, host_floor(50)), 50);
        assert_eq!(effective_pace(50, host_floor(100)), 100);
        assert_eq!(effective_pace(50, host_floor(-1)), 100);
        assert_eq!(effective_pace(200, host_floor(50)), 200);
        assert_eq!([50, 75, 100, 150, 400].map(frame_ms), [50, 75, 100, 100, 100]);
        // (pace 50 asks for a pass 50 ms on, after the settle of a whole pass as at any pace)
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 50);
        assert_eq!(p.next_ms(0, 50), SETTLE_MS);
        p.apply(Plan::Pulse(0), 300, 50);
        assert_eq!(p.next_ms(300, 50), 50);
        assert_eq!(p.next_ms(300, 100), FRAME_MS);
    }

    /// At a pace of 50 the passes are 50 ms apart: the board goes in each pass it changed, a pass sooner than 50 ms
    /// after the last that drew changes nothing, and the two pulse marks each change every other pass.
    #[test]
    fn at_a_pace_of_50_the_board_goes_every_frame_of_50() {
        let i50 = |differs, now| input_pace(differs, now, 50);
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 50);
        p.apply(Plan::Pulse(0), 300, 50);
        let mut now = 350;
        for _ in 0..6 {
            assert_eq!(plan(&p, &i50(ALL, now)), Plan::Send(Zone::Board), "{now}");
            p.apply(Plan::Send(Zone::Board), now, 50);
            // (40 ms on: the frame's guard)
            assert_eq!(plan(&p, &i50(ALL, now + 40)), Plan::Still);
            now += 50;
        }
        // (the other zones go when the board does not differ, each at its pace of 50)
        assert_eq!(plan(&p, &i50([false, true, true, false, false], now)), Plan::Send(Zone::Notice));
        p.apply(Plan::Send(Zone::Notice), now, 50);
        assert_eq!(plan(&p, &i50([false, true, true, false, false], now + 50)), Plan::Send(Zone::Next));
        assert_eq!(pulse_marks(50), 2);
        let mut seen = Vec::new();
        for k in 1..=4u32 {
            let t = now + 50 + k * 50;
            let pl = plan(&p, &i50(NONE, t));
            let Plan::Pulse(m) = pl else { panic!("{pl:?}") };
            seen.push(m);
            p.apply(pl, t, 50);
        }
        // (mark 0 went at 300: mark 1 is next)
        assert_eq!(seen, [1, 0, 1, 0]);
    }

    #[test]
    fn the_pulse_takes_its_marks_in_turn() {
        assert_eq!(pulse_marks(50), 2);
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

    /// The chain as `follow` tells it: the host has a clean to hold once two passes within its pause have changed
    /// something, the first of them one the app asked for.
    #[test]
    fn a_host_that_holds_the_clean_gets_marks_until_the_chain_runs() {
        let i = |now: u32| Input { holds: true, ..input(NONE, now) };
        let step = |p: &mut Pacer, now: u32, keyed: bool, differs: [bool; ZONES]| {
            let pl = plan(p, &Input { differs, keyed, ..i(now) });
            p.apply(pl, now, 200);
            p.follow(pl, now, keyed, true, true);
            pl
        };
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 200);
        p.follow(Plan::All, 0, true, true, true);
        assert_eq!(step(&mut p, 300, false, NONE), Plan::Pulse(0));
        assert_eq!(step(&mut p, 420, false, NONE), Plan::Pulse(1));
        for now in [540, 660, 2_000, 2_120] {
            assert_eq!(step(&mut p, now, false, NONE), Plan::Still, "{now}");
        }
        // Zones and keys go as on any host.
        assert_eq!(step(&mut p, 2_240, false, ALL), Plan::Send(Zone::Board));
        assert_eq!(step(&mut p, 2_250, true, ALL), Plan::Piece);
        // A rest ends the chain: a mark starts it, and two passes too far apart do not.
        p.follow(Plan::Still, 2_400, false, false, true);
        assert_eq!(step(&mut p, 2_900, false, NONE), Plan::Pulse(2));
        assert_eq!(step(&mut p, 3_050, false, NONE), Plan::Pulse(0));
        assert_eq!(step(&mut p, 3_150, false, NONE), Plan::Pulse(1));
        assert_eq!(step(&mut p, 3_250, false, NONE), Plan::Still);
        // A key's pass at full depth (nothing fast before it) starts nothing: the asked-for one after it does.
        p.follow(Plan::Still, 3_300, false, false, true);
        assert_eq!(step(&mut p, 3_900, true, ALL), Plan::Piece);
        assert_eq!(step(&mut p, 4_000, false, NONE), Plan::Pulse(2));
        assert_eq!(step(&mut p, 4_100, false, NONE), Plan::Pulse(0));
        assert_eq!(step(&mut p, 4_200, false, NONE), Plan::Still);
        // (a host that does not hold the clean gets a mark in every pass that sends nothing, as ever)
        assert_eq!(plan(&p, &input(NONE, 4_300)), Plan::Pulse(1));
    }

    /// The host's hold ends after 10 s without a change: one mark in time puts that off, however long the run is. A
    /// pass that came late starts the chain anew, with its two marks.
    #[test]
    fn a_mark_goes_before_the_hold_ends() {
        let run = |late: Option<u32>| {
            let mut p = Pacer::default();
            p.apply(Plan::All, 0, 200);
            p.follow(Plan::All, 0, true, true, true);
            let (mut now, mut marks) = (300, Vec::new());
            while now < 1_800_000 {
                let near = late != Some(now);
                let pl = plan(&p, &Input { holds: true, ..input(NONE, now) });
                p.apply(pl, now, 200);
                p.follow(pl, now, false, true, near);
                if matches!(pl, Plan::Pulse(_)) {
                    marks.push(now);
                }
                now += 100;
            }
            (p, marks)
        };
        // (two to start; then one every nine seconds, to the end of half an hour)
        let (mut p, marks) = run(None);
        assert_eq!(marks[..4], [300, 400, 9_400, 18_400]);
        assert!(marks[1..].windows(2).all(|w| w[1] - w[0] == HOLD_STILL_MS), "{marks:?}");
        assert_eq!(marks.len(), 1 + 1_799_600_usize.div_ceil(9_000));
        let (_, marks) = run(Some(200_000));
        assert_eq!(marks.iter().filter(|m| (199_000..202_000).contains(*m)).count(), 2, "{marks:?}");
        // A rest cleans, and the chain is a new one.
        p.follow(Plan::Still, 1_800_000, false, false, true);
        assert!(!p.chained);
        // (a host that holds nothing is not asked)
        assert!(!Pacer::default().hold_ends(1_000_000));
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
    /// pace of its last send, and a pass that sends none pulses. Passes come a frame apart or a little more, as the
    /// host brings them: 100 ms, or 50 at a pace of 50.
    #[test]
    fn property_one_zone_never_within_its_pace() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        // (a pace is typed in: any whole number from 50 to 400 ms, the odd ones too)
        for pace in [50u32, 51, 73, 99, 100, 137, 150, 199, 200, 250, 333, 399, 400] {
            let mut p = Pacer::default();
            p.apply(Plan::All, 0, pace);
            let mut last = [0u32; ZONES];
            let mut now = 0u32;
            for _ in 0..2_000 {
                now += frame_ms(pace) + (rnd() % 30) as u32;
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
        let k = Input { keyed: true, ..input(ALL, 410) };
        assert_eq!(plan(&p, &k), Plan::Piece);
        p.apply(Plan::Piece, 410, 200);
        // (the board went whole, its ghost with it: counted sent, so its pace runs from the key's pass)
        assert_eq!(p.sent_at[Zone::Board as usize], Some(410));
        assert_ne!(plan(&p, &input(ALL, 600)), Plan::Send(Zone::Board));
        assert_eq!(plan(&p, &input(ALL, 610)), Plan::Send(Zone::Board));
        // (a key that moved nothing plans as any pass: here the frame's guard)
        let k = Input { keyed: true, ..input([false, true, true, true, true], 450) };
        assert_eq!(plan(&p, &k), Plan::Still);
        // (an ordinary pass is never a key's)
        assert_ne!(plan(&p, &input(ALL, 700)), Plan::Piece);
    }

    #[test]
    fn a_key_waits_while_a_whole_screen_refresh_settles_and_at_rests() {
        let mut p = Pacer::default();
        p.apply(Plan::All, 0, 200);
        let k = Input { keyed: true, ..input(ALL, 150) };
        assert_ne!(plan(&p, &k), Plan::Piece);
        assert_eq!(plan(&p, &Input { live: false, ..k }), Plan::Still);
    }
}
