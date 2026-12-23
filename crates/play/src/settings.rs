//! The settings model: every setting is one id and one row of `setting_defs()`; pages, storage and clamping follow
//! from the table (DESIGN.md 7.10). Also the key bindings.

use alloc::vec::Vec;

use game_core::{first_height, turns_arcade, Kicks, Randomizer, Rules, SpinRule, ENGINE_VERSION, MS};
use game_handling::{Action, HandlingConfig, SoftSpeed};

use crate::codec::{put_u16, put_varint, Reader};
use crate::i18n::{Lang, TextId};
use crate::modes::{mode, variant_setting, ModeId};
use crate::records::RuleSet;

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
        match self {
            PlayAction::Left => TextId::A_LEFT,
            PlayAction::Right => TextId::A_RIGHT,
            PlayAction::SoftDrop => TextId::A_SOFT_DROP,
            PlayAction::HardDrop => TextId::A_HARD_DROP,
            PlayAction::RotateCw => TextId::A_ROTATE_RIGHT,
            PlayAction::RotateCcw => TextId::A_ROTATE_LEFT,
            PlayAction::Rotate180 => TextId::A_ROTATE_180,
            PlayAction::Hold => TextId::A_HOLD,
            PlayAction::Pause => TextId::A_PAUSE,
            PlayAction::Restart => TextId::A_RESTART,
            PlayAction::Undo => TextId::A_UNDO,
        }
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
    ControlStyle = 5,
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
    HoldSize = 43,
    HoldPlace = 44,
    Wallpaper = 45,
    ScreenBorder = 46,
    NextSize = 47,
    /// Finesse in every mode, shown (0.3.11, DESIGN.md 7.14).
    Finesse = 48,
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
    EscuelaGravity = 83,
}

impl SettingId {
    pub const fn from_u8(v: u8) -> Option<SettingId> {
        use SettingId::*;
        Some(match v {
            1 => Das,
            2 => Arr,
            3 => Sdf,
            4 => Dcd,
            5 => ControlStyle,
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
            43 => HoldSize,
            44 => HoldPlace,
            45 => Wallpaper,
            46 => ScreenBorder,
            47 => NextSize,
            48 => Finesse,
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
            83 => EscuelaGravity,
            _ => return None,
        })
    }

    /// The settings the Arcade style decides itself, its turns' (DESIGN.md 6.3): its runs read neither, and the
    /// player's own values wait for the Standard style. Every other one is the player's in both.
    pub const fn set_by_arcade(self) -> bool {
        matches!(self, SettingId::HalfTurns | SettingId::Kicks)
    }

    /// The settings that hold a mode's variant: remembered on the intro page, ignored by `rule_set`.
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

const fn def(
    id: SettingId,
    page: Page,
    scope: Scope,
    kind: Kind,
    default: u32,
    label: TextId,
    help: TextId,
) -> SettingDef {
    SettingDef { id, page, scope, kind, default, label, help }
}

const fn num(min: u32, max: u32, step: u32, big_step: u32, unit: Unit, special: Option<(u32, TextId)>) -> Kind {
    Kind::Number { min, max, step, big_step, unit, special }
}

const fn choice(labels: &'static [TextId]) -> Kind {
    Kind::Choice(labels)
}

// (Arcade, 0.3.4: the hard drop key drops without locking; soft drop locks a piece on the stack. Since engine 9 it has
// its own turns and kicks too: `SettingId::set_by_arcade`)
const CONTROL_STYLES: Kind = choice(&[TextId::C_STANDARD, TextId::C_ARCADE]);
const KICKS: Kind = choice(&[TextId::C_KICKS_STANDARD, TextId::C_KICKS_NONE]);
const RANDOMIZERS: Kind = choice(&[TextId::C_BAG7, TextId::C_BAG14, TextId::C_CLASSIC]);
const TWISTS: Kind = choice(&[TextId::C_T_PIECE, TextId::C_ALL_PIECES, TextId::OFF]);
// (engine 7, 0.3.11: 22 rows first again, the default, and 24. Engine 6, 0.3.9 and 0.3.10, offered 20, 24 and 22 rows:
// its replays and suspended runs keep their choice (`decode_values_of`, `rules_of`), and a save written then is
// carried over once, 20 rows to 22 (save.rs, HEIGHT_MARK))
const HEIGHTS: Kind = choice(&[TextId::C_22_ROWS, TextId::C_24_ROWS]);

/// How many choices the height setting had in the runs of `engine`: three up to engine 6 (engine 6's 20, 24 and 22
/// rows; an older engine's 22 and 24 read the third as 22 rows too), two from engine 7 (22 and 24).
pub(crate) const fn height_choices(engine: u16) -> u32 {
    if engine <= 6 {
        3
    } else {
        2
    }
}
const GHOSTS: Kind = choice(&[TextId::C_OUTLINE, TextId::C_DOTS, TextId::C_CORNERS]);
// (0 was Solid, the old default: a save at the default takes the new one; Solid moved to the end)
// (the fourth was Calavera until 0.3.0: a save holding it reads as Symbols, which took its number)
const SKINS: Kind = choice(&[TextId::C_TONES, TextId::C_HOLLOW, TextId::C_DOTTED, TextId::C_SYMBOLS, TextId::C_SOLID]);
const GRIDS: Kind = choice(&[TextId::C_NONE, TextId::C_DOTS, TextId::C_LINES]);
const HOLD_SIZES: Kind = choice(&[TextId::C_SMALL, TextId::C_STANDARD, TextId::C_LARGE, TextId::C_BOARD_CELL]);
// (the first next piece, then the others: 3/5 then 1/2 as before 0.3.2, 4/5 then 3/5, a whole cell then 4/5,
// all whole cells)
const NEXT_SIZES: Kind = choice(&[TextId::C_STANDARD, TextId::C_LARGE, TextId::C_LARGER, TextId::C_BOARD_CELL]);
const HOLD_PLACES: Kind =
    choice(&[TextId::C_LEFT_TOP, TextId::C_LEFT_BOTTOM, TextId::C_RIGHT_ABOVE_NEXT, TextId::C_RIGHT_BELOW_NEXT]);
const WALLPAPERS: Kind = choice(&[
    TextId::C_NONE,
    TextId::C_MARIGOLDS,
    TextId::C_PAPEL_PICADO,
    TextId::C_CANDLES,
    TextId::C_TALAVERA,
    TextId::C_PETALS,
]);
// (the judge's top three of the border takes, in the judge's order; the owner may make another the default)
const BORDERS: Kind = choice(&[TextId::C_NO_BORDER, TextId::C_VERJA, TextId::C_CATEDRAL, TextId::C_TRACERIA]);
const FINESSE_SHOWN: Kind =
    choice(&[TextId::C_FINESSE_BOTH, TextId::C_FINESSE_PERCENT, TextId::C_FINESSE_FAULTS, TextId::OFF]);
const CLEANS: Kind = choice(&[TextId::C_PAUSES_ONLY, TextId::C_EVERY_10, TextId::C_EVERY_20, TextId::C_EVERY_40]);
const LANGS: Kind = choice(&[TextId::C_ENGLISH, TextId::C_SPANISH]);
const CURVES: Kind = choice(&[TextId::C_STANDARD, TextId::C_GENTLE, TextId::C_STEEP]);
const RACE_GRAVITY: Kind = choice(&[TextId::C_NONE, TextId::C_SLOW, TextId::C_CLIMB, TextId::C_INSTANT]);
const CALM_GRAVITY: Kind = choice(&[TextId::C_NONE, TextId::C_SLOW, TextId::C_CLIMB]);
const PRACTICE_GRAVITY: Kind = choice(&[TextId::C_NONE, TextId::C_SLOW, TextId::C_LEVEL, TextId::C_INSTANT]);
const COACH_GRAVITY: Kind = choice(&[TextId::C_NONE, TextId::C_SLOW]);
// The variants' own labels, so the intro page's chips and these choices read the same.
const CLIMB_GOALS: Kind = choice(&[TextId::V_150_LINES, TextId::V_ENDLESS]);
const RACE_LINES: Kind = choice(&[TextId::V_20_LINES, TextId::V_40_LINES, TextId::V_100_LINES]);
const MINUTES: Kind = choice(&[TextId::V_2_MINUTES, TextId::V_3_MINUTES]);
const DIG_ROWS: Kind = choice(&[TextId::V_10_ROWS, TextId::V_18_ROWS, TextId::V_100_ROWS]);
const PACES: Kind = choice(&[TextId::V_GENTLE_PACE, TextId::V_STANDARD_PACE, TextId::V_FIERCE_PACE]);

/// The number of settings.
const DEF_COUNT: usize = 57;

static DEFS: [SettingDef; DEF_COUNT] = {
    use Page as P;
    use Scope as S;
    use SettingId as I;
    use TextId as X;
    const H: Page = P::Handling;
    const R: Page = P::Rules;
    const L: Page = P::Looks;
    const C: Page = P::Screen;
    const G: Page = P::General;
    const fn m(id: ModeId) -> Page {
        P::Mode(id)
    }
    const O: Scope = S::ModeOption;
    const TOGGLE: Kind = Kind::Toggle;
    [
        // (DAS and ARR suit e-ink: DAS_DEFAULT_MS and ARR_DEFAULT_MS say why)
        def(I::Das, H, S::Handling, num(50, 500, 1, 10, Unit::Ms, None), DAS_DEFAULT_MS, X::S_DAS, X::H_DAS),
        def(
            I::Arr,
            H,
            S::Handling,
            num(0, 200, 1, 10, Unit::Ms, Some((0, X::INSTANT))),
            ARR_DEFAULT_MS,
            X::S_ARR,
            X::H_ARR,
        ),
        def(I::Sdf, H, S::Handling, num(1, 41, 1, 5, Unit::Times, Some((41, X::INSTANT))), 20, X::S_SDF, X::H_SDF),
        def(I::Dcd, H, S::Handling, num(0, 200, 1, 10, Unit::Ms, None), 0, X::S_DCD, X::H_DCD),
        def(I::ControlStyle, H, S::Handling, CONTROL_STYLES, 0, X::S_CONTROL_STYLE, X::H_CONTROL_STYLE),
        def(I::LockDelay, R, S::Rule, num(100, 2000, 1, 10, Unit::Ms, None), 500, X::S_LOCK_DELAY, X::H_LOCK_DELAY),
        def(
            I::MoveResets,
            R,
            S::Rule,
            num(0, 31, 1, 5, Unit::None, Some((31, X::NO_LIMIT))),
            15,
            X::S_MOVE_RESETS,
            X::H_MOVE_RESETS,
        ),
        def(I::EntryDelay, R, S::Rule, num(0, 500, 1, 10, Unit::Ms, None), 0, X::S_ENTRY_DELAY, X::H_ENTRY_DELAY),
        def(I::ClearDelay, R, S::Rule, num(0, 1000, 1, 10, Unit::Ms, None), 0, X::S_CLEAR_DELAY, X::H_CLEAR_DELAY),
        def(I::Hold, R, S::Rule, TOGGLE, 1, X::S_HOLD, X::H_HOLD),
        def(I::Previews, R, S::Rule, num(0, 6, 1, 1, Unit::None, None), 5, X::S_PREVIEWS, X::H_PREVIEWS),
        def(I::InitialRotation, R, S::Rule, TOGGLE, 0, X::S_INITIAL_ROTATION, X::H_INITIAL_ROTATION),
        def(I::InitialHold, R, S::Rule, TOGGLE, 0, X::S_INITIAL_HOLD, X::H_INITIAL_HOLD),
        def(I::HalfTurns, R, S::Rule, TOGGLE, 1, X::S_HALF_TURNS, X::H_HALF_TURNS),
        def(I::Kicks, R, S::Rule, KICKS, 0, X::S_KICKS, X::H_KICKS),
        def(I::Randomizer, R, S::Rule, RANDOMIZERS, 0, X::S_RANDOMIZER, X::H_RANDOMIZER),
        def(I::Twists, R, S::Rule, TWISTS, 0, X::S_TWISTS, X::H_TWISTS),
        def(I::FieldHeight, R, S::Rule, HEIGHTS, 0, X::S_FIELD_HEIGHT, X::H_FIELD_HEIGHT),
        def(I::Ghost, L, S::Look, TOGGLE, 1, X::S_GHOST, X::H_GHOST),
        def(I::GhostStyle, L, S::Look, GHOSTS, 0, X::S_GHOST_STYLE, X::H_GHOST_STYLE),
        def(I::Skin, L, S::Look, SKINS, 0, X::S_SKIN, X::H_SKIN),
        def(I::Grid, L, S::Look, GRIDS, 1, X::S_GRID, X::H_GRID),
        def(I::BoardSize, L, S::Look, num(60, 100, 5, 10, Unit::Percent, None), 100, X::S_BOARD_SIZE, X::H_BOARD_SIZE),
        def(I::Invert, L, S::Look, TOGGLE, 0, X::S_INVERT, X::H_INVERT),
        def(I::ShowTime, L, S::Look, TOGGLE, 1, X::S_SHOW_TIME, X::H_SHOW_TIME),
        def(I::ShowLines, L, S::Look, TOGGLE, 1, X::S_SHOW_LINES, X::H_SHOW_LINES),
        def(I::ShowPps, L, S::Look, TOGGLE, 1, X::S_SHOW_PPS, X::H_SHOW_PPS),
        def(I::ShowKpp, L, S::Look, TOGGLE, 0, X::S_SHOW_KPP, X::H_SHOW_KPP),
        def(I::ShowAttack, L, S::Look, TOGGLE, 0, X::S_SHOW_ATTACK, X::H_SHOW_ATTACK),
        def(I::ShowLevelScore, L, S::Look, TOGGLE, 1, X::S_SHOW_LEVEL_SCORE, X::H_SHOW_LEVEL_SCORE),
        def(I::ShowNotice, L, S::Look, TOGGLE, 1, X::S_SHOW_NOTICE, X::H_SHOW_NOTICE),
        // (hold's preview: 3/5 of a board cell by default, as before 0.3.0; at the top of the left column)
        def(I::HoldSize, L, S::Look, HOLD_SIZES, 1, X::S_HOLD_SIZE, X::H_HOLD_SIZE),
        def(I::HoldPlace, L, S::Look, HOLD_PLACES, 0, X::S_HOLD_PLACE, X::H_HOLD_PLACE),
        // (the next pieces' size, 0.3.2: as before by default; larger for peripheral vision)
        def(I::NextSize, L, S::Look, NEXT_SIZES, 0, X::S_NEXT_SIZE, X::H_NEXT_SIZE),
        // (the menus' wallpaper, Marigolds by default: DESIGN.md 8.8)
        def(I::Wallpaper, L, S::Look, WALLPAPERS, 1, X::S_WALLPAPER, X::H_WALLPAPER),
        // (the menus' screen border, Verja by default: DESIGN.md 8.8)
        def(I::ScreenBorder, L, S::Look, BORDERS, 1, X::S_SCREEN_BORDER, X::H_SCREEN_BORDER),
        // (finesse in every mode, 0.3.11: the clean percent and the faults by default, the owner's ask of 2026-12-21;
        // the watcher's choice, which no replay or suspended run carries: DESIGN.md 7.14)
        def(I::Finesse, L, S::Look, FINESSE_SHOWN, 0, X::S_FINESSE, X::H_FINESSE),
        // (50 needs a host whose floor for asked-for passes allows it; the app holds the pace to that floor, so 50
        // on a host that holds requests to 100 plays as 100: DESIGN.md 8.5. Any whole pace from 50 to 400 is typed
        // in: the pacer works at every one)
        def(I::Pace, C, S::Screen, num(50, 400, 1, 10, Unit::Ms, None), 200, X::S_PACE, X::H_PACE),
        def(I::CleanEvery, C, S::Screen, CLEANS, 0, X::S_CLEAN_EVERY, X::H_CLEAN_EVERY),
        def(I::Pulse, C, S::Screen, TOGGLE, 1, X::S_PULSE, X::H_PULSE),
        def(I::Language, G, S::General, LANGS, 0, X::S_LANGUAGE, X::H_LANGUAGE),
        def(I::Countdown, G, S::General, TOGGLE, 1, X::S_COUNTDOWN, X::H_COUNTDOWN),
        def(I::RestartHold, G, S::General, TOGGLE, 1, X::S_RESTART_HOLD, X::H_RESTART_HOLD),
        def(I::VigiliaGoal, m(ModeId::Vigilia), O, CLIMB_GOALS, 0, X::S_VIGILIA_GOAL, X::H_VIGILIA_GOAL),
        def(
            I::VigiliaStartLevel,
            m(ModeId::Vigilia),
            O,
            num(1, 15, 1, 5, Unit::None, None),
            1,
            X::S_START_LEVEL,
            X::H_START_LEVEL,
        ),
        def(I::VigiliaCurve, m(ModeId::Vigilia), O, CURVES, 0, X::S_CURVE, X::H_CURVE),
        def(I::CarreraLines, m(ModeId::Carrera), O, RACE_LINES, 1, X::S_RACE_LINES, X::H_RACE_LINES),
        def(I::CarreraGravity, m(ModeId::Carrera), O, RACE_GRAVITY, 1, X::S_GRAVITY, X::H_RACE_GRAVITY),
        def(I::VelaMinutes, m(ModeId::Vela), O, MINUTES, 1, X::S_MINUTES, X::H_MINUTES),
        def(I::OfrendaGravity, m(ModeId::Ofrenda), O, CALM_GRAVITY, 1, X::S_GRAVITY, X::H_CALM_GRAVITY),
        def(I::CriptaRows, m(ModeId::Cripta), O, DIG_ROWS, 0, X::S_ROWS, X::H_DIG_ROWS),
        def(I::TierraPace, m(ModeId::Tierra), O, PACES, 1, X::S_RISE_PACE, X::H_RISE_PACE),
        def(I::TallerGravity, m(ModeId::Taller), O, PRACTICE_GRAVITY, 1, X::S_GRAVITY, X::H_PRACTICE_GRAVITY),
        def(
            I::TallerLevel,
            m(ModeId::Taller),
            O,
            num(1, 20, 1, 5, Unit::None, None),
            1,
            X::S_LEVEL,
            X::H_PRACTICE_LEVEL,
        ),
        def(
            I::TallerRubble,
            m(ModeId::Taller),
            O,
            num(0, 18, 1, 5, Unit::Rows, None),
            0,
            X::S_RUBBLE,
            X::H_PRACTICE_RUBBLE,
        ),
        def(I::TallerUndo, m(ModeId::Taller), O, TOGGLE, 1, X::S_UNDO, X::H_PRACTICE_UNDO),
        def(I::EscuelaGravity, m(ModeId::Escuela), O, COACH_GRAVITY, 0, X::S_GRAVITY, X::H_COACH_GRAVITY),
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

impl SettingDef {
    /// The value moved into this setting's range.
    pub fn clamp(&self, v: u32) -> u32 {
        self.kind.clamp(v)
    }

    /// The range of a setting the menus take typed in (a text field and the number pad, DESIGN.md 8.3) rather than
    /// stepped: every setting in milliseconds. Any whole number in the range is taken; none needs steps (the
    /// engine counts in microseconds, and the pacer works at every pace from 50 to 400).
    pub fn typed(&self) -> Option<(u32, u32)> {
        match self.kind {
            Kind::Number { min, max, unit: Unit::Ms, .. } => Some((min, max)),
            _ => None,
        }
    }

    /// The next value from `v` for a menu: a toggle flips; a choice steps to the next or the previous label and
    /// wraps; a number moves by its step (or its big step) and stops at its ends.
    pub fn stepped(&self, v: u32, forward: bool, big: bool) -> u32 {
        match self.kind {
            Kind::Toggle => (self.clamp(v) == 0) as u32,
            Kind::Choice(labels) => {
                let n = labels.len().max(1) as u32;
                let v = self.clamp(v);
                if forward {
                    (v + 1) % n
                } else {
                    (v + n - 1) % n
                }
            }
            Kind::Number { min, max, step, big_step, .. } => {
                let d = if big { big_step } else { step }.max(1);
                let v = self.clamp(v);
                if forward {
                    v.saturating_add(d).min(max)
                } else {
                    v.saturating_sub(d).max(min)
                }
            }
        }
    }
}

/// A settings page's title.
pub fn page_label(page: Page) -> TextId {
    match page {
        Page::Handling => TextId::PAGE_HANDLING,
        Page::Rules => TextId::PAGE_RULES,
        Page::Looks => TextId::PAGE_LOOKS,
        Page::Screen => TextId::PAGE_SCREEN,
        Page::General => TextId::PAGE_GENERAL,
        Page::Mode(id) => mode(id).name,
    }
}

/// The word after a number ("ms", "x", "rows"); None for a bare count.
pub const fn unit_label(unit: Unit) -> Option<TextId> {
    match unit {
        Unit::None => None,
        Unit::Ms => Some(TextId::U_MS),
        Unit::Times => Some(TextId::U_TIMES),
        Unit::Rows => Some(TextId::U_ROWS),
        Unit::Lines => Some(TextId::U_LINES),
        Unit::Percent => Some(TextId::U_PERCENT),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GhostStyle {
    Outline,
    Dots,
    Corners,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Skin {
    /// Each piece its own tone: a 1-bit pattern from light to dark (the default).
    Tones,
    Solid,
    Hollow,
    Dotted,
    /// Each piece its own symbol or pattern in an outline: stripes, a ring, a plus, a diamond, a triangle, checks,
    /// dots. It took the fourth choice, Calavera's until 0.3.0.
    Symbols,
}

/// How large hold's preview is: a share of a board cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldSize {
    /// 1/2 of a cell, as the later next pieces.
    Small,
    /// 3/5, as the first next piece (the default, and the size before 0.3.0).
    Standard,
    /// 4/5.
    Large,
    /// A whole cell, as far as the column holds four.
    BoardCell,
}

impl HoldSize {
    /// The share of a cell, as (numerator, denominator).
    pub const fn of_cell(self) -> (i32, i32) {
        match self {
            HoldSize::Small => (1, 2),
            HoldSize::Standard => (3, 5),
            HoldSize::Large => (4, 5),
            HoldSize::BoardCell => (1, 1),
        }
    }
}

/// How large the next pieces are: the first one's share of a board cell and the others' (0.3.2). The play
/// screen draws them smaller when their column cannot hold the previews asked for (DESIGN.md 8.4, Next).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextSize {
    /// The first 3/5 of a cell, the others 1/2: the default, and the look before 0.3.2.
    Standard,
    /// The first 4/5, the others 3/5.
    Large,
    /// The first a whole cell, the others 4/5.
    Larger,
    /// Every one a whole cell.
    BoardCell,
}

impl NextSize {
    /// The shares of a cell, smallest first, that the next pieces take: 1/2, 3/5, 4/5 and 1/1.
    pub const STEPS: [(i32, i32); 4] = [(1, 2), (3, 5), (4, 5), (1, 1)];

    /// The first piece's step and the others' (indexes into `STEPS`).
    pub const fn steps(self) -> (usize, usize) {
        match self {
            NextSize::Standard => (1, 0),
            NextSize::Large => (2, 1),
            NextSize::Larger => (3, 2),
            NextSize::BoardCell => (3, 3),
        }
    }
}

/// Where hold sits beside the board.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoldPlace {
    /// At the top of the left column, the statistics under it (the default, and the place before 0.3.0).
    LeftTop,
    /// At the foot of the left column, over the pulse marks; the statistics above it.
    LeftBottom,
    /// At the top of the right column, the next pieces under it.
    RightAboveNext,
    /// In the right column under the next pieces, the clear words under it.
    RightBelowNext,
}

/// The menus' wallpaper: none, or a quiet pattern in the margins around the centred block (DESIGN.md 8.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wallpaper {
    None,
    Marigolds,
    PapelPicado,
    Candles,
    Talavera,
    Petals,
}

/// The menus' screen border: none (the menus as in 0.3.0), or an ornate band around the body's edges whose corner
/// ornament also takes the corners of the centred block's frame (DESIGN.md 8.8). Never in play.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Border {
    None,
    /// A wrought-iron gate: spear and fleur-de-lis pickets under a scrolled crest (the default).
    Verja,
    /// A cathedral nave: lancet windows glazed like the logo's M, ringed columns, rose windows in the corners.
    Catedral,
    /// Gothic tracery: a black stone parapet pierced with quatrefoils, pinnacles at the corners.
    Traceria,
}

/// What the play screen and the results show of finesse in every mode (DESIGN.md 7.14).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinesseShown {
    /// The clean percent and the faults (the default).
    PercentAndFaults,
    Percent,
    Faults,
    Off,
}

impl FinesseShown {
    pub const fn percent(self) -> bool {
        matches!(self, FinesseShown::PercentAndFaults | FinesseShown::Percent)
    }

    pub const fn faults(self) -> bool {
        matches!(self, FinesseShown::PercentAndFaults | FinesseShown::Faults)
    }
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
    pub hold_size: HoldSize,
    pub hold_place: HoldPlace,
    pub next_size: NextSize,
    pub finesse: FinesseShown,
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

/// DAS by default (0.3.7, the owner's ruling of 2026-12-17: 100 ms, six frames). Longer than about 99% of the
/// owner's desktop taps of 2026-12-17 and than the Manta taps of 2026-12-14 (53 to 91 ms); counted in frames, a tap
/// under 100 ms never slides. 0.3.4 to 0.3.6 had 70, 0.3.3 had 100, 0.2.1 to 0.3.2 had 300 (for a player who held a
/// direction until the panel showed the first step, a fast refresh of about 190 ms).
pub const DAS_DEFAULT_MS: u32 = 100;
/// ARR by default (0.3.4 on): instant, past DAS the piece goes to the wall. 0.3.3 had 10, 0.2.1 to 0.3.2 had 100.
pub const ARR_DEFAULT_MS: u32 = 0;
/// The handling defaults of 0.2.1 to 0.3.2 (DAS, ARR), the saves marked 1.
pub const HANDLING_0_2_1: (u32, u32) = (300, 100);
/// The handling defaults of 0.3.3 (DAS, ARR), the saves marked 2. A save still at exactly its own version's pair
/// takes this version's defaults once (save.rs, HANDLING_MARK).
pub const HANDLING_0_3_3: (u32, u32) = (100, 10);
/// The handling defaults of 0.3.4 to 0.3.6 (DAS, ARR), the saves marked 3.
pub const HANDLING_0_3_4: (u32, u32) = (70, 0);
/// The handling defaults of 0.2.0 and before (DAS 133 ms, ARR instant, soft drop 20 x, DCD 0): replays and
/// suspended runs written then left out the values at these.
const HANDLING_BEFORE_0_2_1: [(SettingId, u32); 4] =
    [(SettingId::Das, 133), (SettingId::Arr, 0), (SettingId::Sdf, 20), (SettingId::Dcd, 0)];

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

    /// The Arcade control style: its own turns, and what the two drop keys do (DESIGN.md 6.3); in engines 4 to 7, the
    /// two keys alone.
    pub fn arcade(&self) -> bool {
        self.get(SettingId::ControlStyle) == 1
    }

    /// The rules of a new run.
    pub fn rules(&self) -> Rules {
        self.rules_of(ENGINE_VERSION)
    }

    /// The rules these settings give a run of `engine` (its own entry and lock out rules aside: `Session::
    /// with_engine`): the height setting's first choice is `first_height(engine)`, 20 rows in engine 6 and 22 in
    /// every other, and its third (engine 6's alone) 22 rows, so a replay of an older engine keeps its field.
    pub fn rules_of(&self, engine: u16) -> Rules {
        Rules {
            visible_rows: match self.get(SettingId::FieldHeight) {
                1 => 24,
                2 => 22,
                _ => first_height(engine),
            },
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
            // (every new run enters above the field and locks out only wholly above it; a replay or a suspended run
            // of an older engine is played by its own rules: `Session::with_engine`)
            enter_above: true,
            whole_lock_out: true,
            arcade: turns_arcade(engine) && self.arcade(),
        }
        .settled()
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
                3 => Skin::Symbols,
                4 => Skin::Solid,
                _ => Skin::Tones,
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
            hold_size: match self.get(SettingId::HoldSize) {
                0 => HoldSize::Small,
                2 => HoldSize::Large,
                3 => HoldSize::BoardCell,
                _ => HoldSize::Standard,
            },
            hold_place: match self.get(SettingId::HoldPlace) {
                1 => HoldPlace::LeftBottom,
                2 => HoldPlace::RightAboveNext,
                3 => HoldPlace::RightBelowNext,
                _ => HoldPlace::LeftTop,
            },
            next_size: match self.get(SettingId::NextSize) {
                1 => NextSize::Large,
                2 => NextSize::Larger,
                3 => NextSize::BoardCell,
                _ => NextSize::Standard,
            },
            finesse: match self.get(SettingId::Finesse) {
                1 => FinesseShown::Percent,
                2 => FinesseShown::Faults,
                3 => FinesseShown::Off,
                _ => FinesseShown::PercentAndFaults,
            },
        }
    }

    /// The menus' wallpaper.
    pub fn wallpaper(&self) -> Wallpaper {
        match self.get(SettingId::Wallpaper) {
            1 => Wallpaper::Marigolds,
            2 => Wallpaper::PapelPicado,
            3 => Wallpaper::Candles,
            4 => Wallpaper::Talavera,
            5 => Wallpaper::Petals,
            _ => Wallpaper::None,
        }
    }

    /// The menus' screen border.
    pub fn border(&self) -> Border {
        match self.get(SettingId::ScreenBorder) {
            1 => Border::Verja,
            2 => Border::Catedral,
            3 => Border::Traceria,
            _ => Border::None,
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

    /// Whose board a run of `mode` in `engine` counts on by these settings: Custom unless every Rule setting the mode
    /// and the control style leave to the player, and every option of the mode (but the variant), is at its default.
    /// (The Arcade style of engines 4 to 7 changed no rule: its runs count as the Standard style's.)
    pub fn rule_set(&self, mode_id: ModeId, engine: u16) -> RuleSet {
        let info = mode(mode_id);
        let arcade = turns_arcade(engine) && self.arcade();
        let rules_default = setting_defs()
            .iter()
            .filter(|d| d.scope == Scope::Rule && !info.fixed.contains(&d.id) && !(arcade && d.id.set_by_arcade()))
            .all(|d| self.get(d.id) == d.default);
        let options_default =
            info.options.iter().filter(|id| !id.is_variant()).all(|&id| self.get(id) == setting_def(id).default);
        match (rules_default && options_default, arcade) {
            (false, _) => RuleSet::Custom,
            (true, true) => RuleSet::Arcade,
            (true, false) => RuleSet::Standard,
        }
    }

    /// The variant last chosen on the mode's intro page (its variant setting), or the mode's only variant.
    pub fn variant(&self, mode_id: ModeId) -> u8 {
        match variant_setting(mode_id) {
            Some(id) => self.get(id) as u8,
            None => mode(mode_id).default_variant,
        }
    }

    /// Remembers a variant chosen on the intro page.
    pub fn set_variant(&mut self, mode_id: ModeId, variant: u8) {
        if let Some(id) = variant_setting(mode_id) {
            self.set(id, variant as u32);
        }
    }

    /// What a replay's or a suspended run's settings are read onto: the defaults, with the handling defaults of
    /// 0.2.0 and before, which wrote a handling value only when it was away from those (`encode_values` writes
    /// them always since).
    pub fn replay_base() -> Settings {
        let mut s = Settings::defaults();
        for (id, v) in HANDLING_BEFORE_0_2_1 {
            s.values[id as usize] = v;
        }
        s
    }

    /// Every setting of a page back to its default (the "Reset this page" row), but for those the Arcade style
    /// decides while it is chosen: the page shows no value of theirs, so the reset says nothing of them.
    pub fn reset_page(&mut self, page: Page) {
        let arcade = self.arcade();
        for d in setting_defs().iter().filter(|d| d.page == page && !(arcade && d.id.set_by_arcade())) {
            self.values[d.id as usize] = d.default;
        }
    }

    /// The values as (id, value) pairs, in table order: the save file's and the replay header's form.
    /// With `changed_only`, only those away from their default, and the handling values always: a replay or a
    /// suspended run then plays with the handling it was played with whatever the defaults become (they changed
    /// in 0.2.1; `replay_base` reads what was written before). Never Finesse there: what it shows is the
    /// watcher's choice, and a replay's bytes are what they were before it (DESIGN.md 7.14).
    pub(crate) fn encode_values(&self, out: &mut Vec<u8>, changed_only: bool) {
        let carried =
            |d: &SettingDef| d.scope == Scope::Handling || (self.get(d.id) != d.default && d.id != SettingId::Finesse);
        let rows: Vec<&SettingDef> = setting_defs().iter().filter(|d| !changed_only || carried(d)).collect();
        put_varint(out, rows.len() as u64);
        for d in rows {
            out.push(d.id as u8);
            put_varint(out, self.get(d.id) as u64);
        }
    }

    /// Reads `encode_values` onto these settings: unknown ids are skipped, values are clamped, missing ids keep
    /// what they had. None when the bytes are damaged.
    #[cfg(test)]
    pub(crate) fn decode_values(&mut self, r: &mut Reader<'_>) -> Option<()> {
        self.decode_values_of(r, ENGINE_VERSION)
    }

    /// `decode_values` for a replay or a suspended run of `engine`: its field height is clamped to the choices its
    /// engine had (`height_choices`), so an engine 6 run at 22 rows (its third choice) keeps them.
    pub(crate) fn decode_values_of(&mut self, r: &mut Reader<'_>, engine: u16) -> Option<()> {
        let n = r.varint()?;
        for _ in 0..n {
            let id = r.u8()?;
            let v = r.varint()?.min(u32::MAX as u64) as u32;
            match SettingId::from_u8(id) {
                Some(SettingId::FieldHeight) => {
                    self.values[SettingId::FieldHeight as usize] = v.min(height_choices(engine) - 1)
                }
                Some(id) => self.set(id, v),
                None => {}
            }
        }
        Some(())
    }
}

impl Bindings {
    /// Every slot as an (action u8, slot u8, code u16 LE) triple: the save file's BINDINGS section.
    pub(crate) fn encode(&self, out: &mut Vec<u8>) {
        for (a, slots) in self.slots.iter().enumerate() {
            for (i, &code) in slots.iter().enumerate() {
                out.push(a as u8);
                out.push(i as u8);
                put_u16(out, code);
            }
        }
    }

    /// Reads triples until the end: a missing triple keeps its default, an unknown action or slot is skipped, and a
    /// code met twice stays only where it was met last (a code is bound to at most one slot). None when the length
    /// is not whole triples.
    pub(crate) fn decode(bytes: &[u8]) -> Option<Bindings> {
        if !bytes.len().is_multiple_of(4) {
            return None;
        }
        let mut b = Bindings::defaults();
        let mut r = Reader::new(bytes);
        while !r.is_empty() {
            let (a, slot, code) = (r.u8()?, r.u8()?, r.u16()?);
            if let Some(a) = PlayAction::from_index(a) {
                if (slot as usize) < 4 {
                    b.bind(a, slot as usize, code);
                }
            }
        }
        Some(b)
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
        // (the game's handling defaults are e-ink's, not handling's own: DAS_DEFAULT_MS)
        let h = HandlingConfig { das: 100 * MS, arr: 0, ..HandlingConfig::default() };
        assert_eq!(s.handling(), h);
        assert_eq!(Settings::replay_base().handling(), HandlingConfig::default());
        assert_eq!(s.rules(), Rules::default());
        assert_eq!(s.rule_set(ModeId::Carrera, ENGINE_VERSION), RuleSet::Standard);
        s.set(SettingId::Das, 9);
        assert_eq!(s.get(SettingId::Das), 50);
        s.set(SettingId::Kicks, 7);
        assert_eq!(s.get(SettingId::Kicks), 1);
        assert_eq!(s.rule_set(ModeId::Carrera, ENGINE_VERSION), RuleSet::Custom);
    }

    /// Screen pace goes down to 50 (for a host whose floor allows it: the app holds the pace to the host's floor);
    /// the paces saved before 0.2.2 (100 to 400) read as they were, and less than 50 is held to 50. Since 0.3.0 it
    /// is typed in, and any whole pace from 50 to 400 is kept as typed.
    #[test]
    fn the_pace_goes_down_to_50_and_saved_paces_keep_their_value() {
        let mut s = Settings::defaults();
        for v in [50, 73, 100, 137, 150, 200, 399, 400] {
            s.set(SettingId::Pace, v);
            assert_eq!(s.screen().pace_ms as u32, v);
        }
        s.set(SettingId::Pace, 20);
        assert_eq!(s.get(SettingId::Pace), 50);
        let d = setting_def(SettingId::Pace);
        assert_eq!(d.typed(), Some((50, 400)));
        // (a settings section written at pace 100, as the owner's 0.2.1 save holds it, reads as 100)
        let mut old = Settings::defaults();
        old.set(SettingId::Pace, 100);
        let mut bytes = Vec::new();
        old.encode_values(&mut bytes, true);
        let mut back = Settings::defaults();
        assert_eq!(back.decode_values(&mut Reader::new(&bytes)), Some(()));
        assert_eq!(back.get(SettingId::Pace), 100);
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

    fn range(d: &SettingDef) -> (u32, u32) {
        match d.kind {
            Kind::Toggle => (0, 1),
            Kind::Choice(l) => (0, l.len() as u32 - 1),
            Kind::Number { min, max, .. } => (min, max),
        }
    }

    #[test]
    fn every_def_is_well_formed() {
        let mut last_page = 0;
        let page_rank = |p: Page| match p {
            Page::Handling => 0,
            Page::Rules => 1,
            Page::Looks => 2,
            Page::Screen => 3,
            Page::General => 4,
            Page::Mode(m) => 5 + m as u8,
        };
        for d in setting_defs() {
            let (lo, hi) = range(d);
            assert!(lo <= d.default && d.default <= hi, "{:?} default", d.id);
            assert!(d.label.0 < TextId::COUNT && d.help.0 < TextId::COUNT, "{:?} strings", d.id);
            if let Kind::Choice(labels) = d.kind {
                assert!(labels.len() >= 2, "{:?}", d.id);
                assert!(labels.iter().all(|l| l.0 < TextId::COUNT));
            }
            if let Kind::Number { step, big_step, special, .. } = d.kind {
                assert!(step >= 1 && big_step >= step, "{:?}", d.id);
                if let Some((v, t)) = special {
                    assert!(lo <= v && v <= hi && t.0 < TextId::COUNT, "{:?}", d.id);
                }
            }
            let scope_ok = match d.page {
                Page::Handling => d.scope == Scope::Handling,
                Page::Rules => d.scope == Scope::Rule,
                Page::Looks => d.scope == Scope::Look,
                Page::Screen => d.scope == Scope::Screen,
                Page::General => d.scope == Scope::General,
                Page::Mode(_) => d.scope == Scope::ModeOption && d.id as u8 >= 70,
            };
            assert!(scope_ok, "{:?} page and scope", d.id);
            assert!(page_rank(d.page) >= last_page, "{:?} is out of page order", d.id);
            last_page = page_rank(d.page);
        }
        assert_eq!(setting_defs().len(), DEF_COUNT);
    }

    #[test]
    fn every_setting_clamps_at_both_ends() {
        let mut s = Settings::defaults();
        for d in setting_defs() {
            let (lo, hi) = range(d);
            s.set(d.id, u32::MAX);
            assert_eq!(s.get(d.id), hi, "{:?}", d.id);
            s.set(d.id, 0);
            assert_eq!(s.get(d.id), lo, "{:?}", d.id);
        }
    }

    #[test]
    fn the_table_of_7_10() {
        let d = Settings::defaults();
        let want: [(SettingId, u32); 14] = [
            (SettingId::Das, 100),
            (SettingId::Arr, 0),
            (SettingId::Sdf, 20),
            (SettingId::Dcd, 0),
            (SettingId::ControlStyle, 0),
            (SettingId::LockDelay, 500),
            (SettingId::MoveResets, 15),
            (SettingId::Previews, 5),
            (SettingId::Hold, 1),
            (SettingId::HalfTurns, 1),
            (SettingId::Grid, 1),
            (SettingId::Pace, 200),
            (SettingId::CarreraLines, 1),
            (SettingId::TierraPace, 1),
        ];
        for (id, v) in want {
            assert_eq!(d.get(id), v, "{id:?}");
        }
        assert_eq!(d.looks().ghost, Some(GhostStyle::Outline));
        assert_eq!(d.looks().previews, 5);
        assert_eq!(d.screen(), ScreenPrefs { pace_ms: 200, clean_every_lines: 0, pulse: true });
        // (hold as before 0.3.0: 3/5 of a cell at the top of the left column; the menus' wallpaper Marigolds)
        assert_eq!((d.looks().hold_size, d.looks().hold_place), (HoldSize::Standard, HoldPlace::LeftTop));
        assert_eq!(d.looks().hold_size.of_cell(), (3, 5));
        // (the next pieces as before 0.3.2: the first 3/5 of a cell, the others 1/2)
        assert_eq!(d.looks().next_size, NextSize::Standard);
        let (first, rest) = d.looks().next_size.steps();
        assert_eq!((NextSize::STEPS[first], NextSize::STEPS[rest]), ((3, 5), (1, 2)));
        assert_eq!(d.wallpaper(), Wallpaper::Marigolds);
        // (the menus' screen border: the judge's first pick)
        assert_eq!(d.border(), Border::Verja);
        assert_eq!(d.general(), General { lang: Lang::En, countdown: true, restart_hold: true });
    }

    #[test]
    fn conversions() {
        let mut s = Settings::defaults();
        s.set(SettingId::Sdf, 41);
        s.set(SettingId::Arr, 33);
        s.set(SettingId::Dcd, 17);
        let h = s.handling();
        assert_eq!((h.soft, h.arr, h.dcd), (SoftSpeed::Instant, 33 * MS, 17 * MS));
        s.set(SettingId::FieldHeight, 1);
        s.set(SettingId::Randomizer, 2);
        s.set(SettingId::Twists, 2);
        s.set(SettingId::HalfTurns, 0);
        let r = s.rules();
        assert_eq!(
            (r.visible_rows, r.randomizer, r.spins, r.half_turns),
            (24, Randomizer::History, SpinRule::Off, false)
        );
        s.set(SettingId::Ghost, 0);
        s.set(SettingId::Skin, 3);
        s.set(SettingId::CleanEvery, 3);
        s.set(SettingId::Language, 1);
        assert_eq!(s.looks().ghost, None);
        assert_eq!(s.looks().skin, Skin::Symbols);
        s.set(SettingId::HoldSize, 3);
        s.set(SettingId::HoldPlace, 2);
        s.set(SettingId::Wallpaper, 4);
        assert_eq!((s.looks().hold_size, s.looks().hold_place), (HoldSize::BoardCell, HoldPlace::RightAboveNext));
        assert_eq!(s.wallpaper(), Wallpaper::Talavera);
        for (v, n) in [(0, NextSize::Standard), (1, NextSize::Large), (2, NextSize::Larger), (3, NextSize::BoardCell)] {
            s.set(SettingId::NextSize, v);
            assert_eq!(s.looks().next_size, n);
        }
        assert_eq!(NextSize::BoardCell.steps(), (3, 3));
        for (v, b) in [(0, Border::None), (1, Border::Verja), (2, Border::Catedral), (3, Border::Traceria)] {
            s.set(SettingId::ScreenBorder, v);
            assert_eq!(s.border(), b);
        }
        s.set(SettingId::ScreenBorder, 9);
        assert_eq!(s.border(), Border::Traceria, "held to the last choice");
        assert_eq!(s.screen().clean_every_lines, 40);
        assert_eq!(s.general().lang, Lang::Es);
    }

    #[test]
    fn standard_ignores_handling_looks_variants_and_fixed_rules() {
        let mut s = Settings::defaults();
        s.set(SettingId::Das, 80);
        s.set(SettingId::Skin, 2);
        s.set(SettingId::Ghost, 0);
        s.set(SettingId::CarreraLines, 2);
        s.set(SettingId::Language, 1);
        // (hold's size and place, the wallpaper and the screen border are looks)
        s.set(SettingId::HoldSize, 3);
        s.set(SettingId::HoldPlace, 3);
        s.set(SettingId::NextSize, 3);
        s.set(SettingId::Wallpaper, 0);
        s.set(SettingId::ScreenBorder, 2);
        for m in ModeId::ALL {
            assert_eq!(s.rule_set(m, ENGINE_VERSION), RuleSet::Standard, "{m:?}");
        }
        // Previews and field height are rules: they move a run to the custom board.
        s.set(SettingId::Previews, 3);
        assert_eq!(s.rule_set(ModeId::Carrera, ENGINE_VERSION), RuleSet::Custom);
        s.set(SettingId::Previews, 5);
        // The expert trial sets its own delays, so the player's do not make its runs custom.
        s.set(SettingId::LockDelay, 300);
        assert_eq!(s.rule_set(ModeId::Catrina, ENGINE_VERSION), RuleSet::Standard);
        assert_eq!(s.rule_set(ModeId::Vigilia, ENGINE_VERSION), RuleSet::Custom);
        s.set(SettingId::LockDelay, 500);
        // A mode's own option counts only for that mode.
        s.set(SettingId::VigiliaStartLevel, 5);
        assert_eq!(s.rule_set(ModeId::Vigilia, ENGINE_VERSION), RuleSet::Custom);
        assert_eq!(s.rule_set(ModeId::Carrera, ENGINE_VERSION), RuleSet::Standard);
    }

    #[test]
    fn the_arcade_styles_own_rows_make_no_run_custom() {
        let mut s = Settings::defaults();
        s.set(SettingId::ControlStyle, 1);
        // (the rows the style decides, away from their defaults)
        let own: Vec<&SettingDef> = setting_defs().iter().filter(|d| d.id.set_by_arcade()).collect();
        assert_eq!(own.len(), 2);
        for d in own {
            s.set(d.id, 1 - d.default);
            assert_ne!(s.get(d.id), d.default, "{:?}", d.id);
        }
        let mut plain = Settings::defaults();
        plain.set(SettingId::ControlStyle, 1);
        assert_eq!(s.rules(), plain.rules());
        for m in ModeId::ALL {
            assert_eq!(s.rule_set(m, ENGINE_VERSION), RuleSet::Arcade, "{m:?}");
            // (the old Arcade had the Standard style's turns, and counted on its boards)
            assert_eq!(plain.rule_set(m, 7), RuleSet::Standard, "{m:?}");
        }
        assert_eq!(s.rule_set(ModeId::Vigilia, 7), RuleSet::Custom);
        // Every other rule is the player's, and makes an Arcade run custom where it makes a Standard one.
        for d in setting_defs().iter().filter(|d| !d.id.set_by_arcade() && d.id != SettingId::ControlStyle) {
            let mut t = s.clone();
            t.set(
                d.id,
                if d.stepped(d.default, true, false) != d.default { d.stepped(d.default, true, false) } else { 0 },
            );
            assert_ne!(t.get(d.id), d.default, "{:?}", d.id);
            let mut standard = Settings::defaults();
            standard.set(d.id, t.get(d.id));
            for m in ModeId::ALL {
                let custom = |s: &Settings| s.rule_set(m, ENGINE_VERSION) == RuleSet::Custom;
                assert_eq!(custom(&t), custom(&standard), "{m:?} {:?}", d.id);
            }
        }
        s.set(SettingId::VigiliaStartLevel, 5);
        assert_eq!(s.rule_set(ModeId::Vigilia, ENGINE_VERSION), RuleSet::Custom);
        // The player's own two are there again in the Standard style.
        s.set(SettingId::ControlStyle, 0);
        assert_eq!(s.rule_set(ModeId::Carrera, ENGINE_VERSION), RuleSet::Custom);
    }

    #[test]
    fn variants_are_remembered() {
        let mut s = Settings::defaults();
        assert_eq!(s.variant(ModeId::Carrera), 1);
        assert_eq!(s.variant(ModeId::Catrina), 0);
        s.set_variant(ModeId::Carrera, 2);
        s.set_variant(ModeId::Catrina, 3);
        assert_eq!(s.variant(ModeId::Carrera), 2);
        assert_eq!(s.get(SettingId::CarreraLines), 2);
        assert_eq!(s.variant(ModeId::Catrina), 0);
        s.set_variant(ModeId::Tierra, 9);
        assert_eq!(s.variant(ModeId::Tierra), 2);
    }

    #[test]
    fn stepping_for_menus() {
        let das = setting_def(SettingId::Das);
        assert_eq!(das.stepped(133, true, false), 134);
        assert_eq!(das.stepped(133, false, true), 123);
        assert_eq!(das.stepped(495, true, true), 500);
        assert_eq!(das.stepped(55, false, true), 50);
        let skin = setting_def(SettingId::Skin);
        assert_eq!(skin.stepped(4, true, false), 0);
        assert_eq!(skin.stepped(0, false, false), 4);
        let hold = setting_def(SettingId::Hold);
        assert_eq!(hold.stepped(1, true, false), 0);
        assert_eq!(hold.stepped(0, false, true), 1);
    }

    /// Every setting in milliseconds is typed in, and keeps any whole value of its range as typed, through the
    /// save's form too; the others are stepped.
    #[test]
    fn every_ms_setting_is_typed_and_keeps_any_whole_value() {
        let typed: Vec<SettingId> = setting_defs().iter().filter(|d| d.typed().is_some()).map(|d| d.id).collect();
        assert_eq!(
            typed,
            [
                SettingId::Das,
                SettingId::Arr,
                SettingId::Dcd,
                SettingId::LockDelay,
                SettingId::EntryDelay,
                SettingId::ClearDelay,
                SettingId::Pace
            ]
        );
        for &id in &typed {
            let (lo, hi) = setting_def(id).typed().unwrap();
            for v in [lo, lo + 1, (lo + hi) / 2 + 3, hi - 1, hi] {
                let mut s = Settings::defaults();
                s.set(id, v);
                assert_eq!(s.get(id), v, "{id:?}");
                let mut out = Vec::new();
                s.encode_values(&mut out, true);
                let mut back = Settings::defaults();
                back.decode_values(&mut Reader::new(&out)).unwrap();
                assert_eq!(back.get(id), v, "{id:?}");
            }
        }
        assert_eq!(setting_def(SettingId::Sdf).typed(), None);
        assert_eq!(setting_def(SettingId::Skin).typed(), None);
    }

    /// A settings section saved by 0.2.2 reads as it was written: every value the same, the fourth skin (then
    /// Calavera) now Symbols, and the new looks at their defaults.
    #[test]
    fn settings_saved_before_0_3_0_read_unchanged() {
        // (ids and values as 0.2.2 wrote them: DAS 250, ARR 0, SDF 41, DCD 10, lock delay 700, entry delay 120,
        // clear delay 300, skin 3, pace 150, language 1)
        let bytes = [10, 1, 250, 1, 2, 0, 3, 41, 4, 10, 10, 188, 5, 12, 120, 13, 172, 2, 32, 3, 50, 150, 1, 60, 1];
        let mut s = Settings::defaults();
        assert_eq!(s.decode_values(&mut Reader::new(&bytes)), Some(()));
        let want = [
            (SettingId::Das, 250),
            (SettingId::Arr, 0),
            (SettingId::Sdf, 41),
            (SettingId::Dcd, 10),
            (SettingId::LockDelay, 700),
            (SettingId::EntryDelay, 120),
            (SettingId::ClearDelay, 300),
            (SettingId::Skin, 3),
            (SettingId::Pace, 150),
            (SettingId::Language, 1),
        ];
        for (id, v) in want {
            assert_eq!(s.get(id), v, "{id:?}");
        }
        assert_eq!(s.looks().skin, Skin::Symbols);
        assert_eq!((s.looks().hold_size, s.looks().hold_place), (HoldSize::Standard, HoldPlace::LeftTop));
        assert_eq!(s.wallpaper(), Wallpaper::Marigolds);
        assert_eq!(s.border(), Border::Verja);
        // (and written again, the same values come back)
        let mut out = Vec::new();
        s.encode_values(&mut out, true);
        let mut back = Settings::defaults();
        back.decode_values(&mut Reader::new(&out)).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn finesse_is_the_watchers_look_and_no_run_carries_it() {
        let mut s = Settings::defaults();
        assert_eq!(s.looks().finesse, FinesseShown::PercentAndFaults, "on by default, both numbers");
        for (v, f) in [(1, FinesseShown::Percent), (2, FinesseShown::Faults), (3, FinesseShown::Off)] {
            s.set(SettingId::Finesse, v);
            assert_eq!(s.looks().finesse, f);
        }
        assert!(FinesseShown::PercentAndFaults.percent() && FinesseShown::PercentAndFaults.faults());
        assert!(FinesseShown::Percent.percent() && !FinesseShown::Percent.faults());
        assert!(!FinesseShown::Faults.percent() && FinesseShown::Faults.faults());
        assert!(!FinesseShown::Off.percent() && !FinesseShown::Off.faults());
        let d = setting_def(SettingId::Finesse);
        assert_eq!((d.page, d.scope, d.default), (Page::Looks, Scope::Look, 0));
        // (the last row of the Looks page: no row before it moves)
        let looks: Vec<SettingId> = setting_defs().iter().filter(|d| d.page == Page::Looks).map(|d| d.id).collect();
        assert_eq!(looks.last(), Some(&SettingId::Finesse));
        assert_eq!(s.rule_set(ModeId::Vigilia, ENGINE_VERSION), RuleSet::Standard, "a Look: no record's board");
        // A replay's header and a suspended run leave it out: their bytes are the defaults'.
        let (mut a, mut b) = (Vec::new(), Vec::new());
        s.encode_values(&mut a, true);
        Settings::defaults().encode_values(&mut b, true);
        assert_eq!(a, b);
        // The save keeps it; a save written before it (no id 48) reads the default.
        let mut all = Vec::new();
        s.encode_values(&mut all, false);
        let mut back = Settings::defaults();
        back.decode_values(&mut Reader::new(&all)).unwrap();
        assert_eq!(back.get(SettingId::Finesse), 3);
        let older = [1, SettingId::Skin as u8, 2];
        let mut back = Settings::defaults();
        back.decode_values(&mut Reader::new(&older)).unwrap();
        assert_eq!(back.looks().finesse, FinesseShown::PercentAndFaults);
    }

    #[test]
    fn a_page_resets_alone() {
        let mut s = Settings::defaults();
        s.set(SettingId::Das, 90);
        s.set(SettingId::Skin, 1);
        s.reset_page(Page::Handling);
        assert_eq!(s.get(SettingId::Das), DAS_DEFAULT_MS);
        assert_eq!(s.get(SettingId::Skin), 1);
        // (with the Arcade style, what it decides keeps the player's own value; the style itself goes back)
        for d in setting_defs().iter().filter(|d| d.id.set_by_arcade()) {
            let other = if d.default == 0 { 1 } else { d.default - 1 };
            for page in [Page::Handling, Page::Rules] {
                let mut s = Settings::defaults();
                s.set(d.id, other);
                s.set(SettingId::ControlStyle, 1);
                s.set(SettingId::Previews, 3);
                let mine = s.get(d.id);
                assert_ne!(mine, d.default, "{:?}", d.id);
                s.reset_page(page);
                assert_eq!((s.get(d.id), s.arcade()), (mine, page == Page::Rules), "{:?}", d.id);
                assert_eq!(s.get(SettingId::Previews) == 3, page == Page::Handling);
            }
        }
    }

    #[test]
    fn values_and_bindings_round_trip() {
        let mut s = Settings::defaults();
        s.set(SettingId::Das, 77);
        s.set(SettingId::TallerRubble, 9);
        for changed_only in [true, false] {
            let mut out = Vec::new();
            s.encode_values(&mut out, changed_only);
            let mut back = Settings::defaults();
            back.decode_values(&mut Reader::new(&out)).unwrap();
            assert_eq!(back, s);
        }
        // (the defaults write the five handling values alone)
        let mut out = Vec::new();
        Settings::defaults().encode_values(&mut out, true);
        assert_eq!(out, [5, 1, 100, 2, 0, 3, 20, 4, 0, 5, 0]);
        assert!(!Settings::defaults().arcade());
        // An unknown id is skipped, an out-of-range value clamped.
        let bytes = [2, 200, 5, 1, 0xff, 0x7f];
        let mut back = Settings::defaults();
        back.decode_values(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(back.get(SettingId::Das), 500);

        let mut b = Bindings::defaults();
        b.bind(PlayAction::Hold, 1, 57);
        b.bind(PlayAction::Left, 3, 777);
        let mut out = Vec::new();
        b.encode(&mut out);
        assert_eq!(out.len(), PlayAction::COUNT * 4 * 4);
        assert_eq!(Bindings::decode(&out), Some(b));
        assert_eq!(Bindings::decode(&out[..5]), None);
        assert_eq!(Bindings::decode(&[]), Some(Bindings::defaults()));
    }

    #[test]
    fn default_keys_are_the_competitive_layout() {
        let b = Bindings::defaults();
        let key = |code| b.lookup(code);
        assert_eq!(key(105), Some(PlayAction::Left));
        assert_eq!(key(106), Some(PlayAction::Right));
        assert_eq!(key(108), Some(PlayAction::SoftDrop));
        assert_eq!(key(57), Some(PlayAction::HardDrop));
        assert_eq!(key(103), Some(PlayAction::RotateCw));
        assert_eq!(key(45), Some(PlayAction::RotateCw));
        assert_eq!(key(44), Some(PlayAction::RotateCcw));
        assert_eq!(key(29), Some(PlayAction::RotateCcw));
        assert_eq!(key(30), Some(PlayAction::Rotate180));
        assert_eq!(key(46), Some(PlayAction::Hold));
        assert_eq!(key(42), Some(PlayAction::Hold));
        assert_eq!(key(59), Some(PlayAction::Pause));
        assert_eq!(key(25), Some(PlayAction::Pause));
        assert_eq!(key(19), Some(PlayAction::Restart));
        assert_eq!(key(22), Some(PlayAction::Undo));
        assert_eq!(key(315), Some(PlayAction::Pause));
        // Every code appears once.
        let mut codes: Vec<u16> = b.slots.iter().flatten().copied().filter(|&c| c != 0).collect();
        let n = codes.len();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), n);
        for a in PlayAction::ALL {
            assert_eq!(PlayAction::from_index(a as u8), Some(a));
            assert_eq!(a.game().is_some(), (a as u8) < 8);
            assert!(a.label().0 < TextId::COUNT);
        }
    }
}
