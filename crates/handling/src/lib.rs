//! Held inputs over time: delayed auto shift (DAS), the auto repeat rate (ARR), the wait after a turn or a new
//! piece (DCD) and soft drop. Pure and integer-only, stepped at the times the caller passes (DESIGN.md 6).
//!
//! It knows nothing of the rules: it turns presses and releases into outputs at moments, and the game's notices
//! back into repeats. `game-play` maps one onto the other.
//!
//! Skeleton: every public type and signature of DESIGN.md 6.1 is here. `Handler` already sends one-shot actions,
//! soft drop and the first shift of a direction on their press; DAS, ARR, DCD and the charged rules are lane L2's.

#![no_std]
#![forbid(unsafe_code)]

pub type Micros = u64;
pub const MS: Micros = 1_000;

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Side {
    Left = 0,
    Right = 1,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Handler {
    cfg: HandlingConfig,
    /// How many inputs hold each action (two keys bound to one action count once).
    holders: [u8; Action::COUNT],
    held: HeldSet,
    /// The direction auto shift follows: the newest held.
    direction: Option<Side>,
    presses: u32,
}

impl Handler {
    pub fn new(cfg: HandlingConfig) -> Handler {
        Handler { cfg: cfg.clamped(), holders: [0; Action::COUNT], held: HeldSet(0), direction: None, presses: 0 }
    }

    pub fn config(&self) -> HandlingConfig {
        self.cfg
    }

    pub fn set_config(&mut self, cfg: HandlingConfig) {
        self.cfg = cfg.clamped();
    }

    /// An input began holding `a` at `t`. Several inputs holding one action count once.
    pub fn press(&mut self, t: Micros, a: Action, out: &mut dyn Outputs) {
        self.advance(t, out);
        let k = a.index();
        self.holders[k] = self.holders[k].saturating_add(1);
        if self.holders[k] > 1 {
            return;
        }
        self.held.0 |= 1 << k;
        self.presses = self.presses.wrapping_add(1);
        let o = match a {
            Action::Left | Action::Right => {
                let side = if a == Action::Left { Side::Left } else { Side::Right };
                self.direction = Some(side);
                // Placeholder (lane L2): the DAS charge and its repeats are not scheduled yet.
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
        let k = a.index();
        if self.holders[k] == 0 {
            return;
        }
        self.holders[k] -= 1;
        if self.holders[k] > 0 {
            return;
        }
        self.held.0 &= !(1 << k);
        match a {
            Action::SoftDrop => out.output(t, Output::SoftOff),
            Action::Left | Action::Right => {
                // (auto shift goes to the other direction, still held, if any)
                let other = if a == Action::Left { Action::Right } else { Action::Left };
                self.direction = if self.held.contains(other) {
                    Some(if other == Action::Left { Side::Left } else { Side::Right })
                } else {
                    None
                };
            }
            _ => {}
        }
    }

    /// Everything let go at `t` (pause, the app leaving).
    pub fn release_all(&mut self, t: Micros, out: &mut dyn Outputs) {
        for a in Action::ALL {
            while self.holders[a.index()] > 0 {
                self.release(t, a, out);
            }
        }
    }

    pub fn notice(&mut self, t: Micros, n: Notice, out: &mut dyn Outputs) {
        // Placeholder (lane L2): charged directions and DCD do not react to notices yet.
        let _ = n;
        self.advance(t, out);
    }

    /// The next repeat (or the end of a DCD wait that has one waiting), if any.
    pub fn next_deadline(&self) -> Option<Micros> {
        // Placeholder (lane L2): no repeats are scheduled yet.
        None
    }

    /// Emits every repeat due at or before `t`, each at its own time.
    pub fn advance(&mut self, t: Micros, out: &mut dyn Outputs) {
        // Placeholder (lane L2).
        let _ = (t, out);
    }

    pub fn held(&self) -> HeldSet {
        self.held
    }

    /// The direction auto shift follows (the newest held), if any.
    pub fn direction(&self) -> Option<Side> {
        self.direction
    }

    /// Whether that direction has been held past DAS.
    pub fn charged(&self) -> bool {
        // Placeholder (lane L2).
        false
    }

    /// Presses counted so far (0 to 1 transitions of any action), for keys per piece.
    pub fn presses(&self) -> u32 {
        self.presses
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    struct Log(Vec<(Micros, Output)>);

    impl Outputs for Log {
        fn output(&mut self, t: Micros, o: Output) {
            self.0.push((t, o));
        }
    }

    #[test]
    fn one_shots_on_their_press() {
        let mut h = Handler::new(HandlingConfig::default());
        let mut log = Log(Vec::new());
        h.press(5 * MS, Action::HardDrop, &mut log);
        h.press(6 * MS, Action::SoftDrop, &mut log);
        h.release(9 * MS, Action::SoftDrop, &mut log);
        assert_eq!(
            log.0,
            [(5 * MS, Output::HardDrop), (6 * MS, Output::SoftOn(SoftSpeed::Factor(20))), (9 * MS, Output::SoftOff)]
        );
        assert_eq!(h.presses(), 2);
    }

    #[test]
    fn two_inputs_hold_one_action_once() {
        let mut h = Handler::new(HandlingConfig::default());
        let mut log = Log(Vec::new());
        h.press(0, Action::Left, &mut log);
        h.press(1, Action::Left, &mut log);
        h.release(2, Action::Left, &mut log);
        assert!(h.held().contains(Action::Left));
        h.release(3, Action::Left, &mut log);
        assert!(h.held().is_empty());
        assert_eq!(log.0, [(0, Output::Shift(Side::Left))]);
    }

    #[test]
    fn clamped_moves_into_range() {
        let c = HandlingConfig { das: 0, arr: 999 * MS, dcd: 0, soft: SoftSpeed::Factor(0) }.clamped();
        assert_eq!((c.das, c.arr, c.soft), (50 * MS, 200 * MS, SoftSpeed::Factor(1)));
    }

    #[test]
    #[ignore = "pending: lane L2 writes DAS and ARR (DESIGN.md 6.2)"]
    fn das_then_arr_zero_goes_to_the_wall() {
        let mut h = Handler::new(HandlingConfig::default());
        let mut log = Log(Vec::new());
        h.press(0, Action::Right, &mut log);
        h.advance(133 * MS, &mut log);
        assert_eq!(log.0, [(0, Output::Shift(Side::Right)), (133 * MS, Output::ShiftToWall(Side::Right))]);
    }
}
