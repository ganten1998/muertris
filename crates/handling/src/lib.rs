//! Held inputs over time: delayed auto shift (DAS), the auto repeat rate (ARR), the wait after a turn or a new
//! piece (DCD) and soft drop. Pure and integer-only, stepped at the times the caller passes (DESIGN.md 6).
//!
//! It knows nothing of the rules: it turns presses and releases into outputs at moments, and the game's notices
//! back into repeats. `game-play` maps one onto the other.
//!
//! The rules, in short (DESIGN.md 6.2):
//!
//! - HardDrop, the three turns and Hold go out on every input's press, a second key's press while the first is
//!   still down included (two keys rolled for two turns turn twice). SoftDrop is `SoftOn` on its press and
//!   `SoftOff` on its release; a direction and soft drop held by two inputs count once.
//! - A direction's press shifts at once and starts its DAS; at the charge moment it goes to the wall (ARR 0) or
//!   shifts and then repeats every ARR.
//! - The newest held direction wins. Letting it go hands auto shift to the other one, if still held, whose DAS
//!   starts again at the release, with no shift.
//! - A charged direction follows the piece: with ARR 0 every `Spawned`, `Rotated`, `Held` and `Fell` sends it to
//!   the wall again; with ARR above 0 a `Spawned` shifts at once and the repeats run on from there.
//! - `Spawned`, `Rotated` and `Held` start a DCD wait: an auto shift due inside it goes out at its end. A fresh
//!   press never waits.
//! - From engine 5 on, DAS, ARR and DCD count whole frames of a 60th of a second (`Timing::Frames`): a wait starts
//!   at the first frame at or after the moment that starts it and ends that many frames later, on one grid from
//!   time 0. So a tap shorter than DAS never charges, whatever part of a frame it began in. Engines 2 to 4 count
//!   microseconds (`Timing::Exact`), and their replays play back as they were recorded.
//!
//! Every output carries its own moment, never the caller's: a repeat due at 166 ms is sent at 166 ms whether the
//! caller advances at 170 ms or at 1 s. So the same inputs at the same times give the same outputs however often
//! the caller advances in between (the determinism contract, DESIGN.md 3).

#![no_std]
#![forbid(unsafe_code)]

pub type Micros = u64;
pub const MS: Micros = 1_000;
/// Frames a second, for `Timing::Frames`.
pub const FRAME_HZ: u64 = 60;

/// The moment frame `k` starts: frames are counted from time 0, the session's start.
pub const fn frame_time(k: u64) -> Micros {
    k * 1_000_000 / FRAME_HZ
}

/// The first frame that starts at or after `t`.
pub const fn frame_at_or_after(t: Micros) -> u64 {
    (t * FRAME_HZ).div_ceil(1_000_000)
}

/// The whole frames a wait of `us` takes: the fewest that last at least `us`, give or take half a millisecond, so
/// a setting in whole milliseconds counts the frames it names (67 ms is 4 frames, 68 to 83 ms are 5, 100 ms is 6).
pub const fn frames_of(us: Micros) -> u64 {
    (us * FRAME_HZ).saturating_sub(30_000).div_ceil(1_000_000)
}

/// When a wait of `n` frames that starts at `t` ends: `n` frames after the first frame that starts at or after `t`.
pub const fn frames_after(t: Micros, n: u64) -> Micros {
    frame_time(frame_at_or_after(t) + n)
}

/// How DAS, ARR and DCD are counted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Timing {
    /// In microseconds from the moment that starts the wait (engines 2 to 4).
    Exact,
    /// In whole frames of a 60th of a second (`frames_of`), from the first frame at or after the moment that starts
    /// the wait (`frames_after`); a wait of no frames ends at that moment (engine 5 on).
    Frames,
}

/// The game actions a player holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Action {
    Left = 0,
    Right = 1,
    SoftDrop = 2,
    HardDrop = 3,
    RotateCw = 4,
    RotateCcw = 5,
    Rotate180 = 6,
    Hold = 7,
}

impl Action {
    pub const COUNT: usize = 8;
    pub const ALL: [Action; 8] = [
        Action::Left,
        Action::Right,
        Action::SoftDrop,
        Action::HardDrop,
        Action::RotateCw,
        Action::RotateCcw,
        Action::Rotate180,
        Action::Hold,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(i: u8) -> Option<Action> {
        if (i as usize) < Action::COUNT {
            Some(Action::ALL[i as usize])
        } else {
            None
        }
    }

    /// The side a direction moves to; None for the other actions.
    const fn side(self) -> Option<Side> {
        match self {
            Action::Left => Some(Side::Left),
            Action::Right => Some(Side::Right),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Side {
    Left = 0,
    Right = 1,
}

impl Side {
    const fn action(self) -> Action {
        match self {
            Side::Left => Action::Left,
            Side::Right => Action::Right,
        }
    }

    const fn other(self) -> Side {
        match self {
            Side::Left => Side::Right,
            Side::Right => Side::Left,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SoftSpeed {
    Factor(u8),
    Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct HandlingConfig {
    /// Delayed auto shift: how long a direction is held before it repeats.
    pub das: Micros,
    /// Auto repeat rate: time between repeats; 0 sends the piece to the wall.
    pub arr: Micros,
    /// After a turn, a hold or a new piece, repeats wait this long (0: no wait).
    pub dcd: Micros,
    pub soft: SoftSpeed,
}

impl Default for HandlingConfig {
    fn default() -> HandlingConfig {
        HandlingConfig { das: 133 * MS, arr: 0, dcd: 0, soft: SoftSpeed::Factor(20) }
    }
}

impl HandlingConfig {
    pub const DAS_MS: (u32, u32) = (50, 500);
    pub const ARR_MS: (u32, u32) = (0, 200);
    pub const DCD_MS: (u32, u32) = (0, 200);
    pub const SDF: (u8, u8) = (1, 40);

    /// Every value moved into its range.
    pub fn clamped(self) -> HandlingConfig {
        let ms = |v: Micros, (lo, hi): (u32, u32)| v.clamp(lo as Micros * MS, hi as Micros * MS);
        HandlingConfig {
            das: ms(self.das, Self::DAS_MS),
            arr: ms(self.arr, Self::ARR_MS),
            dcd: ms(self.dcd, Self::DCD_MS),
            soft: match self.soft {
                SoftSpeed::Factor(f) => SoftSpeed::Factor(f.clamp(Self::SDF.0, Self::SDF.1)),
                SoftSpeed::Instant => SoftSpeed::Instant,
            },
        }
    }
}

/// What handling asks of the game, at a moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Output {
    Shift(Side),
    ShiftToWall(Side),
    SoftOn(SoftSpeed),
    SoftOff,
    HardDrop,
    RotateCw,
    RotateCcw,
    Rotate180,
    Hold,
}

/// What the game tells handling back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Notice {
    Spawned,
    Rotated,
    Held,
    Fell,
}

/// Where outputs go, in time order.
pub trait Outputs {
    fn output(&mut self, t: Micros, o: Output);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct HeldSet(u8);

impl HeldSet {
    pub const fn contains(self, a: Action) -> bool {
        self.0 & (1 << a as u8) != 0
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn bits(self) -> u8 {
        self.0
    }
}

/// What the next auto shift of a charged direction is: one column (ARR above 0) or the trip to the wall (ARR 0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Auto {
    Repeat,
    Wall,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handler {
    cfg: HandlingConfig,
    timing: Timing,
    /// How many inputs hold each action: a direction or soft drop held by two keys is held once, until the last
    /// lets go.
    holders: [u8; Action::COUNT],
    held: HeldSet,
    /// The direction auto shift follows: the newest held.
    direction: Option<Side>,
    /// The moment that direction charges: DAS after its press (or the hand-over to it). Kept when the config
    /// changes, so a running DAS is not moved.
    das_at: Micros,
    /// The direction has been held past `das_at`.
    charged: bool,
    /// The next auto shift of the charged direction: its own moment and what it is. It goes out at that moment,
    /// or at the end of a DCD wait that covers it. Only a charged direction has one.
    auto: Option<(Micros, Auto)>,
    /// Auto shifts due before this moment wait until it (DCD after a spawn, a turn or a hold).
    dcd_until: Micros,
    /// The latest moment handling has been told of. An earlier time passed later is taken as this one, so
    /// outputs never go back in time.
    now: Micros,
    presses: u32,
}

impl Handler {
    /// A handler that counts its waits in microseconds (`Timing::Exact`).
    pub fn new(cfg: HandlingConfig) -> Handler {
        Handler::with_timing(cfg, Timing::Exact)
    }

    pub fn with_timing(cfg: HandlingConfig, timing: Timing) -> Handler {
        Handler {
            cfg: cfg.clamped(),
            timing,
            holders: [0; Action::COUNT],
            held: HeldSet(0),
            direction: None,
            das_at: 0,
            charged: false,
            auto: None,
            dcd_until: 0,
            now: 0,
            presses: 0,
        }
    }

    pub fn config(&self) -> HandlingConfig {
        self.cfg
    }

    pub fn timing(&self) -> Timing {
        self.timing
    }

    /// The new values apply from the next scheduling: a running DAS keeps its charge moment and a repeat already
    /// due keeps its moment; the next repeat after it, the next notice and the next press use the new values.
    pub fn set_config(&mut self, cfg: HandlingConfig) {
        self.cfg = cfg.clamped();
    }

    /// An input began holding `a` at `t`. A direction or soft drop already held by another input changes
    /// nothing; a one-shot (a turn, hard drop, hold) acts on every input's press.
    pub fn press(&mut self, t: Micros, a: Action, out: &mut dyn Outputs) {
        // (repeats due at this moment go before the press: the caller's order at one moment)
        self.advance(t, out);
        let t = self.now;
        let k = a.index();
        self.holders[k] = self.holders[k].saturating_add(1);
        let held_state = matches!(a, Action::Left | Action::Right | Action::SoftDrop);
        if self.holders[k] > 1 && held_state {
            return;
        }
        self.held.0 |= 1 << k;
        self.presses = self.presses.wrapping_add(1);
        let o = match a {
            Action::Left | Action::Right => {
                let side = if a == Action::Left { Side::Left } else { Side::Right };
                // The newest press wins and starts its own DAS; a fresh press never waits for DCD.
                self.follow(side, t);
                Output::Shift(side)
            }
            Action::SoftDrop => Output::SoftOn(self.cfg.soft),
            Action::HardDrop => Output::HardDrop,
            Action::RotateCw => Output::RotateCw,
            Action::RotateCcw => Output::RotateCcw,
            Action::Rotate180 => Output::Rotate180,
            Action::Hold => Output::Hold,
        };
        out.output(t, o);
    }

    /// An input let `a` go at `t`; the action ends when its last input lets go. A release of an action
    /// that is not held is ignored.
    pub fn release(&mut self, t: Micros, a: Action, out: &mut dyn Outputs) {
        self.advance(t, out);
        let t = self.now;
        let k = a.index();
        if self.holders[k] == 0 {
            return;
        }
        self.holders[k] -= 1;
        if self.holders[k] > 0 {
            return;
        }
        self.held.0 &= !(1 << k);
        if a == Action::SoftDrop {
            out.output(t, Output::SoftOff);
        }
        let Some(side) = a.side() else { return };
        // Only letting go of the direction auto shift follows changes anything: an older one let go while a
        // newer one is held was not being followed.
        if self.direction != Some(side) {
            return;
        }
        let other = side.other();
        if self.held.contains(other.action()) {
            // The hand-over: the other direction's DAS starts again now, and nothing moves until it charges.
            self.follow(other, t);
        } else {
            self.stop_following();
        }
    }

    /// Everything let go at `t` (pause, the app leaving).
    pub fn release_all(&mut self, t: Micros, out: &mut dyn Outputs) {
        self.advance(t, out);
        let t = self.now;
        let soft = self.held.contains(Action::SoftDrop);
        self.holders = [0; Action::COUNT];
        self.held = HeldSet(0);
        self.stop_following();
        if soft {
            out.output(t, Output::SoftOff);
        }
    }

    pub fn notice(&mut self, t: Micros, n: Notice, out: &mut dyn Outputs) {
        self.advance(t, out);
        let t = self.now;
        if matches!(n, Notice::Spawned | Notice::Rotated | Notice::Held) {
            self.dcd_until = self.wait_end(t, self.cfg.dcd);
        }
        if self.charged() {
            if self.arr_instant() {
                // The piece moved, turned, fell or is new: it may have room toward the wall again. A trip to the
                // wall already waiting (for DCD) keeps its earlier moment; it is the same trip.
                if !matches!(self.auto, Some((_, Auto::Wall))) {
                    self.auto = Some((t, Auto::Wall));
                }
            } else if n == Notice::Spawned {
                // A charged direction moves a new piece at once, and the repeats run on from there.
                self.auto = Some((t, Auto::Repeat));
            }
        }
        // (what is due now goes out now: with no DCD, the trip to the wall comes with the notice)
        self.advance(t, out);
    }

    /// The next repeat (or the end of a DCD wait that has one waiting), if any.
    pub fn next_deadline(&self) -> Option<Micros> {
        self.direction?;
        let at = if self.charged { self.auto?.0 } else { self.das_at };
        Some(at.max(self.dcd_until))
    }

    /// Emits every repeat due at or before `t`, each at its own time.
    pub fn advance(&mut self, t: Micros, out: &mut dyn Outputs) {
        if t < self.now {
            return;
        }
        while let Some(side) = self.direction {
            if !self.charged {
                if self.das_at > t {
                    break;
                }
                // The charge moment: the first auto shift is due now (it may wait for DCD).
                self.charged = true;
                self.auto = Some((self.das_at, self.auto_kind()));
                continue;
            }
            let Some((at, kind)) = self.auto else { break };
            let due = at.max(self.dcd_until);
            if due > t {
                break;
            }
            match kind {
                Auto::Wall => {
                    // At the wall nothing more repeats until a notice says the piece may have room again.
                    self.auto = None;
                    out.output(due, Output::ShiftToWall(side));
                }
                Auto::Repeat => {
                    // (the next repeat with the config of now: ARR 0 since means the wall, at once)
                    self.auto = Some((self.wait_end(due, self.cfg.arr), self.auto_kind()));
                    out.output(due, Output::Shift(side));
                }
            }
        }
        self.now = t;
    }

    pub fn held(&self) -> HeldSet {
        self.held
    }

    /// The direction auto shift follows (the newest held), if any.
    pub fn direction(&self) -> Option<Side> {
        self.direction
    }

    /// When the held direction charges, while it has not: its first auto shift comes then.
    pub fn charges_at(&self) -> Option<Micros> {
        self.direction.filter(|_| !self.charged)?;
        Some(self.das_at)
    }

    /// Whether that direction has been held past DAS.
    pub fn charged(&self) -> bool {
        self.direction.is_some() && self.charged
    }

    /// Presses counted so far (a direction's or soft drop's 0 to 1 transitions, every press of a one-shot), for
    /// keys per piece.
    pub fn presses(&self) -> u32 {
        self.presses
    }

    /// Auto shift follows `side` from `t`: its DAS starts, nothing is charged and nothing is due before it charges.
    fn follow(&mut self, side: Side, t: Micros) {
        self.direction = Some(side);
        self.das_at = self.wait_end(t, self.cfg.das);
        self.charged = false;
        self.auto = None;
    }

    fn stop_following(&mut self) {
        self.direction = None;
        self.charged = false;
        self.auto = None;
    }

    fn auto_kind(&self) -> Auto {
        if self.arr_instant() {
            Auto::Wall
        } else {
            Auto::Repeat
        }
    }

    /// ARR sends the piece to the wall: it is 0, or counted in frames, under half a millisecond (no frames). A repeat
    /// is always at least a frame after the one before it.
    fn arr_instant(&self) -> bool {
        match self.timing {
            Timing::Exact => self.cfg.arr == 0,
            Timing::Frames => frames_of(self.cfg.arr) == 0,
        }
    }

    /// When a wait of `span` (DAS, ARR or DCD) that starts at `t` ends, as `timing` counts it.
    fn wait_end(&self, t: Micros, span: Micros) -> Micros {
        match (self.timing, frames_of(span)) {
            (Timing::Exact, _) => t + span,
            (Timing::Frames, 0) => t,
            (Timing::Frames, n) => frames_after(t, n),
        }
    }
}

#[cfg(test)]
mod tests;
