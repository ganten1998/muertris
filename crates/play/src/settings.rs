//! The settings model: every setting is one id and one row of `setting_defs()`; pages, storage and clamping follow
//! from the table (DESIGN.md 7.10). Also the key bindings.

use game_core::{Kicks, Randomizer, Rules, SpinRule, MS};
use game_handling::{Action, HandlingConfig, SoftSpeed};

use crate::i18n::{Lang, TextId};
use crate::modes::{mode, ModeId};

/// Everything bindable in play: the eight game actions, then the app's own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum PlayAction {
    Left = 0,
    Right = 1,
    SoftDrop = 2,
    HardDrop = 3,
    RotateCw = 4,
    RotateCcw = 5,
    Rotate180 = 6,
    Hold = 7,
    Pause = 8,
    Restart = 9,
    Undo = 10,
}

impl PlayAction {
    pub const COUNT: usize = 11;
    pub const ALL: [PlayAction; 11] = [
        PlayAction::Left,
        PlayAction::Right,
        PlayAction::SoftDrop,
        PlayAction::HardDrop,
        PlayAction::RotateCw,
        PlayAction::RotateCcw,
        PlayAction::Rotate180,
        PlayAction::Hold,
        PlayAction::Pause,
        PlayAction::Restart,
        PlayAction::Undo,
    ];

    pub const fn game(self) -> Option<Action> {
        Action::from_index(self as u8)
    }

    pub const fn from_index(i: u8) -> Option<PlayAction> {
        if (i as usize) < PlayAction::COUNT {
            Some(PlayAction::ALL[i as usize])
        } else {
            None
        }
    }

    pub fn label(self) -> TextId {
        // Placeholder (lane L3): the string table.
        TextId(0)
    }
}

/// Two keyboard slots and two controller slots per action: [key 1, key 2, pad 1, pad 2]; 0 is empty.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bindings {
    pub slots: [[u16; 4]; PlayAction::COUNT],
}

impl Bindings {
    /// DESIGN.md 7.10's table, in evdev codes. Left Ctrl (29) and Left Shift (42) reach no app under Grimoire 2.5
    /// (a lone modifier makes no event); their slots are kept for the day they do.
    pub fn defaults() -> Bindings {
        Bindings {
            slots: [
                [105, 0, 546, 0],    // Left: Left, D-pad Left
                [106, 0, 547, 0],    // Right: Right, D-pad Right
                [108, 0, 545, 0],    // Soft drop: Down, D-pad Down
                [57, 0, 544, 0],     // Hard drop: Space, D-pad Up
                [103, 45, 305, 307], // Rotate right: Up, X, East, North
                [44, 29, 304, 0],    // Rotate left: Z, Left Ctrl, South
                [30, 0, 308, 0],     // Rotate 180: A, West
                [46, 42, 310, 311],  // Hold: C, Left Shift, L1, R1
                [59, 25, 315, 0],    // Pause: F1, P, Start
                [19, 0, 314, 0],     // Restart: R, Select
                [22, 0, 312, 0],     // Undo (practice): U, L2
            ],
        }
    }

    /// The action a code is bound to, if any (a code is bound to at most one slot).
    pub fn lookup(&self, code: u16) -> Option<PlayAction> {
        if code == 0 {
            return None;
        }
        let at = self.slots.iter().position(|s| s.contains(&code))?;
        PlayAction::from_index(at as u8)
    }

    /// Binds `code` to a slot. A code bound elsewhere moves here: returns the slot it left.
    pub fn bind(&mut self, a: PlayAction, slot: usize, code: u16) -> Option<(PlayAction, usize)> {
        if slot >= 4 {
            return None;
        }
        let mut left = None;
        if code != 0 {
            for (i, slots) in self.slots.iter_mut().enumerate() {
                for (s, c) in slots.iter_mut().enumerate() {
                    if *c == code && (i, s) != (a as usize, slot) {
                        *c = 0;
                        left = PlayAction::from_index(i as u8).map(|b| (b, s));
                    }
                }
            }
        }
        self.slots[a as usize][slot] = code;
        left
    }

    pub fn clear(&mut self, a: PlayAction, slot: usize) {
        if slot < 4 {
            self.slots[a as usize][slot] = 0;
        }
    }
}

/// The ids of 7.10. A value is never reused, even when a setting goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum SettingId {
    Das = 1,
    Arr = 2,
    Sdf = 3,
    Dcd = 4,
    LockDelay = 10,
    MoveResets = 11,
    EntryDelay = 12,
    ClearDelay = 13,
    Hold = 14,
    Previews = 15,
    InitialRotation = 16,
    InitialHold = 17,
    HalfTurns = 18,
    Kicks = 19,
    Randomizer = 20,
    Twists = 21,
    FieldHeight = 22,
    Ghost = 30,
    GhostStyle = 31,
    Skin = 32,
    Grid = 33,
    BoardSize = 34,
    Invert = 35,
    ShowTime = 36,
    ShowLines = 37,
    ShowPps = 38,
    ShowKpp = 39,
    ShowAttack = 40,
    ShowLevelScore = 41,
    ShowNotice = 42,
    Pace = 50,
    CleanEvery = 51,
    Pulse = 52,
    Language = 60,
    Countdown = 61,
    RestartHold = 62,
    VigiliaGoal = 70,
    VigiliaStartLevel = 71,
    VigiliaCurve = 72,
    CarreraLines = 73,
    CarreraGravity = 74,
    VelaMinutes = 75,
    OfrendaGravity = 76,
    CriptaRows = 77,
    TierraPace = 78,
    TallerGravity = 79,
    TallerLevel = 80,
    TallerRubble = 81,
    TallerUndo = 82,
}

impl SettingId {
    pub const fn from_u8(v: u8) -> Option<SettingId> {
        use SettingId::*;
        Some(match v {
            1 => Das,
            2 => Arr,
            3 => Sdf,
            4 => Dcd,
            10 => LockDelay,
            11 => MoveResets,
            12 => EntryDelay,
            13 => ClearDelay,
            14 => Hold,
            15 => Previews,
            16 => InitialRotation,
            17 => InitialHold,
            18 => HalfTurns,
            19 => Kicks,
            20 => Randomizer,
            21 => Twists,
            22 => FieldHeight,
            30 => Ghost,
            31 => GhostStyle,
            32 => Skin,
            33 => Grid,
            34 => BoardSize,
            35 => Invert,
            36 => ShowTime,
            37 => ShowLines,
            38 => ShowPps,
            39 => ShowKpp,
            40 => ShowAttack,
            41 => ShowLevelScore,
            42 => ShowNotice,
            50 => Pace,
            51 => CleanEvery,
            52 => Pulse,
            60 => Language,
            61 => Countdown,
            62 => RestartHold,
            70 => VigiliaGoal,
            71 => VigiliaStartLevel,
            72 => VigiliaCurve,
            73 => CarreraLines,
            74 => CarreraGravity,
            75 => VelaMinutes,
            76 => OfrendaGravity,
            77 => CriptaRows,
            78 => TierraPace,
            79 => TallerGravity,
            80 => TallerLevel,
            81 => TallerRubble,
            82 => TallerUndo,
            _ => return None,
        })
    }

    /// The settings that hold a mode's variant: remembered on the intro page, ignored by `is_standard_for`.
    const fn is_variant(self) -> bool {
        matches!(
            self,
            SettingId::VigiliaGoal
                | SettingId::CarreraLines
                | SettingId::VelaMinutes
                | SettingId::CriptaRows
                | SettingId::TierraPace
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Handling,
    Rules,
    Looks,
    Screen,
    General,
    Mode(ModeId),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    Handling,
    Rule,
    Look,
    Screen,
    General,
    ModeOption,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    None,
    Ms,
    Times,
    Rows,
    Lines,
    Percent,
}

#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Toggle,
    /// One of these labels; the value is the index.
    Choice(&'static [TextId]),
    /// A number. `special` names one value in words ("Instant" for ARR 0, "No limit" for 31 resets).
    Number {
        min: u32,
        max: u32,
        step: u32,
        big_step: u32,
        unit: Unit,
        special: Option<(u32, TextId)>,
    },
}

impl Kind {
    /// The value moved into the kind's range.
    fn clamp(self, v: u32) -> u32 {
        match self {
            Kind::Toggle => v.min(1),
            Kind::Choice(labels) => v.min(labels.len().saturating_sub(1) as u32),
            Kind::Number { min, max, .. } => v.clamp(min, max),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct SettingDef {
    pub id: SettingId,
    pub page: Page,
    pub scope: Scope,
    pub kind: Kind,
    pub default: u32,
    pub label: TextId,
    pub help: TextId,
}

// Placeholder (lane L3): every TextId of the table is 0 until the string table exists; a Choice's labels are
// placeholders too, but their count is the choice's range.
const T: TextId = TextId(0);

const fn def(id: SettingId, page: Page, scope: Scope, kind: Kind, default: u32) -> SettingDef {
    SettingDef { id, page, scope, kind, default, label: T, help: T }
}

const fn num(min: u32, max: u32, step: u32, big_step: u32, unit: Unit, special: Option<(u32, TextId)>) -> Kind {
    Kind::Number { min, max, step, big_step, unit, special }
}

const TWO: Kind = Kind::Choice(&[T, T]);
const THREE: Kind = Kind::Choice(&[T, T, T]);
const FOUR: Kind = Kind::Choice(&[T, T, T, T]);

static DEFS: [SettingDef; 49] = {
    use Page as P;
    use Scope as S;
    use SettingId as I;
    const H: Page = P::Handling;
    const R: Page = P::Rules;
    const L: Page = P::Looks;
    const C: Page = P::Screen;
    const G: Page = P::General;
    const fn m(id: ModeId) -> Page {
        P::Mode(id)
    }
    const O: Scope = S::ModeOption;
    [
        def(I::Das, H, S::Handling, num(50, 500, 1, 10, Unit::Ms, None), 133),
        def(I::Arr, H, S::Handling, num(0, 200, 1, 10, Unit::Ms, Some((0, T))), 0),
        def(I::Sdf, H, S::Handling, num(1, 41, 1, 5, Unit::Times, Some((41, T))), 20),
        def(I::Dcd, H, S::Handling, num(0, 200, 1, 10, Unit::Ms, None), 0),
        def(I::LockDelay, R, S::Rule, num(100, 2000, 10, 100, Unit::Ms, None), 500),
        def(I::MoveResets, R, S::Rule, num(0, 31, 1, 5, Unit::None, Some((31, T))), 15),
        def(I::EntryDelay, R, S::Rule, num(0, 500, 10, 100, Unit::Ms, None), 0),
        def(I::ClearDelay, R, S::Rule, num(0, 1000, 10, 100, Unit::Ms, None), 0),
        def(I::Hold, R, S::Rule, Kind::Toggle, 1),
        def(I::Previews, R, S::Rule, num(0, 6, 1, 1, Unit::None, None), 5),
        def(I::InitialRotation, R, S::Rule, Kind::Toggle, 0),
        def(I::InitialHold, R, S::Rule, Kind::Toggle, 0),
        def(I::HalfTurns, R, S::Rule, Kind::Toggle, 1),
        def(I::Kicks, R, S::Rule, TWO, 0),
        def(I::Randomizer, R, S::Rule, THREE, 0),
        def(I::Twists, R, S::Rule, THREE, 0),
        def(I::FieldHeight, R, S::Rule, TWO, 0),
        def(I::Ghost, L, S::Look, Kind::Toggle, 1),
        def(I::GhostStyle, L, S::Look, THREE, 0),
        def(I::Skin, L, S::Look, FOUR, 0),
        def(I::Grid, L, S::Look, THREE, 1),
        def(I::BoardSize, L, S::Look, num(60, 100, 5, 10, Unit::Percent, None), 100),
        def(I::Invert, L, S::Look, Kind::Toggle, 0),
        def(I::ShowTime, L, S::Look, Kind::Toggle, 1),
        def(I::ShowLines, L, S::Look, Kind::Toggle, 1),
        def(I::ShowPps, L, S::Look, Kind::Toggle, 1),
        def(I::ShowKpp, L, S::Look, Kind::Toggle, 0),
        def(I::ShowAttack, L, S::Look, Kind::Toggle, 0),
        def(I::ShowLevelScore, L, S::Look, Kind::Toggle, 1),
        def(I::ShowNotice, L, S::Look, Kind::Toggle, 1),
        def(I::Pace, C, S::Screen, num(100, 400, 50, 50, Unit::Ms, None), 200),
        def(I::CleanEvery, C, S::Screen, FOUR, 0),
        def(I::Pulse, C, S::Screen, Kind::Toggle, 1),
        def(I::Language, G, S::General, TWO, 0),
        def(I::Countdown, G, S::General, Kind::Toggle, 1),
        def(I::RestartHold, G, S::General, Kind::Toggle, 1),
        def(I::VigiliaGoal, m(ModeId::Vigilia), O, TWO, 0),
        def(I::VigiliaStartLevel, m(ModeId::Vigilia), O, num(1, 15, 1, 5, Unit::None, None), 1),
        def(I::VigiliaCurve, m(ModeId::Vigilia), O, THREE, 0),
        def(I::CarreraLines, m(ModeId::Carrera), O, THREE, 1),
        def(I::CarreraGravity, m(ModeId::Carrera), O, FOUR, 1),
        def(I::VelaMinutes, m(ModeId::Vela), O, TWO, 1),
        def(I::OfrendaGravity, m(ModeId::Ofrenda), O, THREE, 1),
        def(I::CriptaRows, m(ModeId::Cripta), O, THREE, 0),
        def(I::TierraPace, m(ModeId::Tierra), O, THREE, 1),
        def(I::TallerGravity, m(ModeId::Taller), O, FOUR, 1),
        def(I::TallerLevel, m(ModeId::Taller), O, num(1, 20, 1, 5, Unit::None, None), 1),
        def(I::TallerRubble, m(ModeId::Taller), O, num(0, 18, 1, 5, Unit::Rows, None), 0),
        def(I::TallerUndo, m(ModeId::Taller), O, Kind::Toggle, 1),
    ]
};

/// Every setting, in page order. Settings pages are drawn from this table alone.
pub fn setting_defs() -> &'static [SettingDef] {
    &DEFS
}

pub fn setting_def(id: SettingId) -> &'static SettingDef {
    // (every id has a row: a test checks it, so the fallback is never taken)
    DEFS.iter().find(|d| d.id == id).unwrap_or(&DEFS[0])
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GhostStyle {
    Outline,
    Dots,
    Corners,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skin {
    Solid,
    Hollow,
    Dotted,
    Calavera,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grid {
    None,
    Dots,
    Lines,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShowStats {
    pub time: bool,
    pub lines: bool,
    pub pps: bool,
    pub kpp: bool,
    pub attack: bool,
    pub level_score: bool,
    pub notice: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Looks {
    pub ghost: Option<GhostStyle>,
    pub skin: Skin,
    pub grid: Grid,
    pub previews: u8,
    pub board_scale_pct: u8,
    pub invert: bool,
    pub show: ShowStats,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScreenPrefs {
    pub pace_ms: u16,
    pub clean_every_lines: u8,
    pub pulse: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct General {
    pub lang: Lang,
    pub countdown: bool,
    pub restart_hold: bool,
}

/// Room for every id a u8 can be: an id is an index.
const IDS: usize = 256;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    values: [u32; IDS],
    pub bindings: Bindings,
}

impl Settings {
    pub fn defaults() -> Settings {
        let mut values = [0; IDS];
        for d in setting_defs() {
            values[d.id as usize] = d.default;
        }
        Settings { values, bindings: Bindings::defaults() }
    }

    pub fn get(&self, id: SettingId) -> u32 {
        self.values[id as usize]
    }

    /// Sets a value, moved into its range.
    pub fn set(&mut self, id: SettingId, v: u32) {
        self.values[id as usize] = setting_def(id).kind.clamp(v);
    }

    fn on(&self, id: SettingId) -> bool {
        self.get(id) != 0
    }

    pub fn handling(&self) -> HandlingConfig {
        let sdf = self.get(SettingId::Sdf);
        HandlingConfig {
            das: self.get(SettingId::Das) as u64 * MS,
            arr: self.get(SettingId::Arr) as u64 * MS,
            dcd: self.get(SettingId::Dcd) as u64 * MS,
            soft: if sdf >= 41 { SoftSpeed::Instant } else { SoftSpeed::Factor(sdf as u8) },
        }
    }

    pub fn rules(&self) -> Rules {
        Rules {
            visible_rows: if self.get(SettingId::FieldHeight) == 1 { 24 } else { 22 },
            kicks: if self.get(SettingId::Kicks) == 1 { Kicks::None } else { Kicks::Standard },
            half_turns: self.on(SettingId::HalfTurns),
            hold: self.on(SettingId::Hold),
            initial_rotation: self.on(SettingId::InitialRotation),
            initial_hold: self.on(SettingId::InitialHold),
            randomizer: match self.get(SettingId::Randomizer) {
                1 => Randomizer::Bag14,
                2 => Randomizer::History,
                _ => Randomizer::Bag7,
            },
            spins: match self.get(SettingId::Twists) {
                1 => SpinRule::AllPieces,
                2 => SpinRule::Off,
                _ => SpinRule::TPiece,
            },
        }
    }

    pub fn looks(&self) -> Looks {
        Looks {
            ghost: self.on(SettingId::Ghost).then(|| match self.get(SettingId::GhostStyle) {
                1 => GhostStyle::Dots,
                2 => GhostStyle::Corners,
                _ => GhostStyle::Outline,
            }),
            skin: match self.get(SettingId::Skin) {
                1 => Skin::Hollow,
                2 => Skin::Dotted,
                3 => Skin::Calavera,
                _ => Skin::Solid,
            },
            grid: match self.get(SettingId::Grid) {
                1 => Grid::Dots,
                2 => Grid::Lines,
                _ => Grid::None,
            },
            previews: self.get(SettingId::Previews) as u8,
            board_scale_pct: self.get(SettingId::BoardSize) as u8,
            invert: self.on(SettingId::Invert),
            show: ShowStats {
                time: self.on(SettingId::ShowTime),
                lines: self.on(SettingId::ShowLines),
                pps: self.on(SettingId::ShowPps),
                kpp: self.on(SettingId::ShowKpp),
                attack: self.on(SettingId::ShowAttack),
                level_score: self.on(SettingId::ShowLevelScore),
                notice: self.on(SettingId::ShowNotice),
            },
        }
    }

    pub fn screen(&self) -> ScreenPrefs {
        ScreenPrefs {
            pace_ms: self.get(SettingId::Pace) as u16,
            clean_every_lines: [0, 10, 20, 40][self.get(SettingId::CleanEvery).min(3) as usize],
            pulse: self.on(SettingId::Pulse),
        }
    }

    pub fn general(&self) -> General {
        General {
            lang: if self.get(SettingId::Language) == 1 { Lang::Es } else { Lang::En },
            countdown: self.on(SettingId::Countdown),
            restart_hold: self.on(SettingId::RestartHold),
        }
    }

    /// Every Rule setting at its default and every option of `mode` (but the variant) at its default.
    pub fn is_standard_for(&self, mode_id: ModeId) -> bool {
        let info = mode(mode_id);
        let rules_default = setting_defs()
            .iter()
            .filter(|d| d.scope == Scope::Rule && !info.fixed.contains(&d.id))
            .all(|d| self.get(d.id) == d.default);
        let options_default =
            info.options.iter().filter(|id| !id.is_variant()).all(|&id| self.get(id) == setting_def(id).default);
        rules_default && options_default
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_id_has_one_def() {
        for v in 0..=255u8 {
            if let Some(id) = SettingId::from_u8(v) {
                assert_eq!(id as u8, v);
                assert_eq!(setting_defs().iter().filter(|d| d.id == id).count(), 1, "{id:?}");
            }
        }
        assert!(setting_defs().iter().all(|d| SettingId::from_u8(d.id as u8) == Some(d.id)));
    }

    #[test]
    fn defaults_and_clamping() {
        let mut s = Settings::defaults();
        assert_eq!(s.handling(), HandlingConfig::default());
        assert_eq!(s.rules(), Rules::default());
        assert!(s.is_standard_for(ModeId::Carrera));
        s.set(SettingId::Das, 9);
        assert_eq!(s.get(SettingId::Das), 50);
        s.set(SettingId::Kicks, 7);
        assert_eq!(s.get(SettingId::Kicks), 1);
        assert!(!s.is_standard_for(ModeId::Carrera));
    }

    #[test]
    fn a_code_moves_between_slots() {
        let mut b = Bindings::defaults();
        assert_eq!(b.lookup(57), Some(PlayAction::HardDrop));
        assert_eq!(b.bind(PlayAction::Hold, 1, 57), Some((PlayAction::HardDrop, 0)));
        assert_eq!(b.lookup(57), Some(PlayAction::Hold));
        assert_eq!(b.lookup(0), None);
        b.clear(PlayAction::Hold, 1);
        assert_eq!(b.lookup(57), None);
    }
}
