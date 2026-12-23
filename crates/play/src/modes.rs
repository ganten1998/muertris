//! The modes: their catalogue (names, variants, record metric, options) and the gravity curves (DESIGN.md 7.4,
//! 7.5). Each mode's rules during a run live in `run.rs` (private), beside the session that drives them.

use game_core::{Gravity, Micros, SECOND};

use crate::i18n::TextId;
use crate::settings::SettingId;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum ModeId {
    Vigilia = 0,
    Carrera = 1,
    Vela = 2,
    Ofrenda = 3,
    Cripta = 4,
    Catrina = 5,
    Tierra = 6,
    Taller = 7,
    /// The finesse coach (0.3.10).
    Escuela = 8,
}

impl ModeId {
    pub const ALL: [ModeId; 9] = [
        ModeId::Vigilia,
        ModeId::Carrera,
        ModeId::Vela,
        ModeId::Ofrenda,
        ModeId::Cripta,
        ModeId::Catrina,
        ModeId::Tierra,
        ModeId::Taller,
        ModeId::Escuela,
    ];

    pub const fn from_index(i: u8) -> Option<ModeId> {
        if (i as usize) < ModeId::ALL.len() {
            Some(ModeId::ALL[i as usize])
        } else {
            None
        }
    }
}

/// How a board's records are ordered.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Metric {
    TimeLow,
    ScoreHigh,
    GradeHigh,
    SurvivalHigh,
    None,
}

#[derive(Clone, Copy, Debug)]
pub struct VariantInfo {
    pub label: TextId,
}

#[derive(Clone, Copy, Debug)]
pub struct ModeInfo {
    pub id: ModeId,
    /// The Spanish name, the same in both languages.
    pub name: TextId,
    /// A plain description, in each language.
    pub description: TextId,
    /// At least one.
    pub variants: &'static [VariantInfo],
    pub default_variant: u8,
    pub metric: Metric,
    /// The settings shown on the mode's intro page (its own options, ids 70 and up).
    pub options: &'static [SettingId],
    /// The settings this mode sets itself (shown as "set by this mode" and not applied): rule settings, and the
    /// coach's ghost (Look), which it never shows.
    pub fixed: &'static [SettingId],
}

const fn v(label: TextId) -> VariantInfo {
    VariantInfo { label }
}

static MODES: [ModeInfo; 9] = [
    ModeInfo {
        id: ModeId::Vigilia,
        name: TextId::VIGILIA,
        description: TextId::VIGILIA_DESC,
        variants: &[v(TextId::V_150_LINES), v(TextId::V_ENDLESS)],
        default_variant: 0,
        metric: Metric::ScoreHigh,
        options: &[SettingId::VigiliaGoal, SettingId::VigiliaStartLevel, SettingId::VigiliaCurve],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Carrera,
        name: TextId::CARRERA,
        description: TextId::CARRERA_DESC,
        variants: &[v(TextId::V_20_LINES), v(TextId::V_40_LINES), v(TextId::V_100_LINES)],
        default_variant: 1,
        metric: Metric::TimeLow,
        options: &[SettingId::CarreraLines, SettingId::CarreraGravity],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Vela,
        name: TextId::VELA,
        description: TextId::VELA_DESC,
        variants: &[v(TextId::V_2_MINUTES), v(TextId::V_3_MINUTES)],
        default_variant: 1,
        metric: Metric::ScoreHigh,
        options: &[SettingId::VelaMinutes],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Ofrenda,
        name: TextId::OFRENDA,
        description: TextId::OFRENDA_DESC,
        variants: &[v(TextId::V_CALM)],
        default_variant: 0,
        metric: Metric::None,
        options: &[SettingId::OfrendaGravity],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Cripta,
        name: TextId::CRIPTA,
        description: TextId::CRIPTA_DESC,
        variants: &[v(TextId::V_10_ROWS), v(TextId::V_18_ROWS), v(TextId::V_100_ROWS)],
        default_variant: 0,
        metric: Metric::TimeLow,
        options: &[SettingId::CriptaRows],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Catrina,
        name: TextId::CATRINA,
        description: TextId::CATRINA_DESC,
        variants: &[v(TextId::V_200_LINES)],
        default_variant: 0,
        metric: Metric::GradeHigh,
        options: &[],
        fixed: &[SettingId::LockDelay, SettingId::MoveResets, SettingId::EntryDelay, SettingId::ClearDelay],
    },
    ModeInfo {
        id: ModeId::Tierra,
        name: TextId::TIERRA,
        description: TextId::TIERRA_DESC,
        variants: &[v(TextId::V_GENTLE_PACE), v(TextId::V_STANDARD_PACE), v(TextId::V_FIERCE_PACE)],
        default_variant: 1,
        metric: Metric::SurvivalHigh,
        options: &[SettingId::TierraPace],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Taller,
        name: TextId::TALLER,
        description: TextId::TALLER_DESC,
        variants: &[v(TextId::V_FREE)],
        default_variant: 0,
        metric: Metric::None,
        options: &[SettingId::TallerGravity, SettingId::TallerLevel, SettingId::TallerRubble, SettingId::TallerUndo],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Escuela,
        name: TextId::ESCUELA,
        description: TextId::ESCUELA_DESC,
        variants: &[v(TextId::V_DRILLS)],
        default_variant: 0,
        metric: Metric::None,
        options: &[SettingId::EscuelaGravity],
        // (no hold: each drill is the piece shown; the program deals the pieces; no ghost: the place's outline is
        // what the piece is read against)
        fixed: &[SettingId::Hold, SettingId::InitialHold, SettingId::Randomizer, SettingId::Ghost, SettingId::Finesse],
    },
];

pub fn modes() -> &'static [ModeInfo; 9] {
    &MODES
}

pub fn mode(id: ModeId) -> &'static ModeInfo {
    &MODES[id as usize]
}

/// The mode's few words for the mode list ("Line race").
pub const fn short_description(id: ModeId) -> TextId {
    match id {
        ModeId::Vigilia => TextId::VIGILIA_SHORT,
        ModeId::Carrera => TextId::CARRERA_SHORT,
        ModeId::Vela => TextId::VELA_SHORT,
        ModeId::Ofrenda => TextId::OFRENDA_SHORT,
        ModeId::Cripta => TextId::CRIPTA_SHORT,
        ModeId::Catrina => TextId::CATRINA_SHORT,
        ModeId::Tierra => TextId::TIERRA_SHORT,
        ModeId::Taller => TextId::TALLER_SHORT,
        ModeId::Escuela => TextId::ESCUELA_SHORT,
    }
}

/// The setting that remembers the variant last chosen on the mode's intro page, for modes with more than one.
/// Its value is the variant's index.
pub const fn variant_setting(id: ModeId) -> Option<SettingId> {
    match id {
        ModeId::Vigilia => Some(SettingId::VigiliaGoal),
        ModeId::Carrera => Some(SettingId::CarreraLines),
        ModeId::Vela => Some(SettingId::VelaMinutes),
        ModeId::Cripta => Some(SettingId::CriptaRows),
        ModeId::Tierra => Some(SettingId::TierraPace),
        ModeId::Ofrenda | ModeId::Catrina | ModeId::Taller | ModeId::Escuela => None,
    }
}

// ---- Gravity curves (DESIGN.md 7.5) ----

/// The highest level a curve has; beyond it the speed stays.
pub const LEVEL_MAX: u16 = 20;

/// The standard curve: the time per row at levels 1 to 20, `(0.8 - (L - 1) * 0.007) ^ (L - 1)` seconds rounded
/// to the microsecond (a test computes the formula and compares).
pub const STANDARD_CURVE: [Micros; 20] = [
    1_000_000, 793_000, 617_796, 472_729, 355_197, 262_004, 189_677, 134_735, 93_882, 64_152, 42_976, 28_218, 18_153,
    11_439, 7_059, 4_264, 2_520, 1_457, 824, 455,
];

/// "Slow": one row a second.
pub const SLOW: Gravity = Gravity::Every(SECOND);

/// The level climb's curve option.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Curve {
    Standard = 0,
    /// The standard curve at `(L + 1) / 2`.
    Gentle = 1,
    /// The standard curve at `min(20, L + L / 2)`.
    Steep = 2,
}

impl Curve {
    pub const fn from_index(i: u32) -> Curve {
        match i {
            1 => Curve::Gentle,
            2 => Curve::Steep,
            _ => Curve::Standard,
        }
    }

    /// The time per row at `level` (levels below 1 count as 1, above 20 as 20).
    pub const fn row_time(self, level: u16) -> Micros {
        let l = if level < 1 {
            1
        } else if level > LEVEL_MAX {
            LEVEL_MAX
        } else {
            level
        };
        let at = match self {
            Curve::Standard => l,
            Curve::Gentle => l.div_ceil(2),
            Curve::Steep => {
                let s = l + l / 2;
                if s > LEVEL_MAX {
                    LEVEL_MAX
                } else {
                    s
                }
            }
        };
        STANDARD_CURVE[at as usize - 1]
    }

    pub const fn gravity(self, level: u16) -> Gravity {
        Gravity::Every(self.row_time(level))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_is_in_id_order() {
        for (i, m) in modes().iter().enumerate() {
            assert_eq!(m.id as usize, i);
            assert_eq!(ModeId::from_index(i as u8), Some(m.id));
            assert!(!m.variants.is_empty() && (m.default_variant as usize) < m.variants.len());
        }
    }

    #[test]
    fn variant_settings_match_the_variants() {
        use crate::settings::{setting_def, Kind};
        for m in modes() {
            match variant_setting(m.id) {
                Some(id) => {
                    let d = setting_def(id);
                    assert!(m.options.contains(&id), "{:?}", m.id);
                    let Kind::Choice(labels) = d.kind else { panic!("{id:?} is a choice") };
                    assert_eq!(labels.len(), m.variants.len(), "{:?}", m.id);
                    assert_eq!(d.default, m.default_variant as u32, "{:?}", m.id);
                    for (l, v) in labels.iter().zip(m.variants) {
                        assert_eq!(*l, v.label, "{:?}", m.id);
                    }
                }
                None => assert_eq!(m.variants.len(), 1, "{:?}", m.id),
            }
            for id in m.options {
                assert_eq!(crate::settings::setting_def(*id).page, crate::settings::Page::Mode(m.id));
            }
        }
    }

    #[test]
    fn the_standard_curve_is_the_formula() {
        for (i, &us) in STANDARD_CURVE.iter().enumerate() {
            let l = (i + 1) as f64;
            let secs = libm_pow(0.8 - (l - 1.0) * 0.007, (l - 1.0) as i32);
            let want = (secs * 1_000_000.0 + 0.5) as u64;
            assert_eq!(us, want, "level {}", i + 1);
        }
        assert_eq!(STANDARD_CURVE[0], 1_000_000);
        assert_eq!(STANDARD_CURVE[1], 793_000);
        assert!(STANDARD_CURVE[19] < 1_000, "level 20 is under a millisecond");
        assert!(STANDARD_CURVE.windows(2).all(|w| w[0] > w[1]));
    }

    /// `x ^ n` for a whole `n` (no_std has no `powi`; tests may use floats).
    fn libm_pow(x: f64, n: i32) -> f64 {
        let mut r = 1.0;
        for _ in 0..n {
            r *= x;
        }
        r
    }

    #[test]
    fn gentle_and_steep() {
        assert_eq!(Curve::Standard.row_time(5), STANDARD_CURVE[4]);
        assert_eq!(Curve::Gentle.row_time(1), STANDARD_CURVE[0]);
        assert_eq!(Curve::Gentle.row_time(2), STANDARD_CURVE[0]);
        assert_eq!(Curve::Gentle.row_time(3), STANDARD_CURVE[1]);
        assert_eq!(Curve::Gentle.row_time(20), STANDARD_CURVE[9]);
        assert_eq!(Curve::Steep.row_time(1), STANDARD_CURVE[0]);
        assert_eq!(Curve::Steep.row_time(2), STANDARD_CURVE[2]);
        assert_eq!(Curve::Steep.row_time(10), STANDARD_CURVE[14]);
        assert_eq!(Curve::Steep.row_time(14), STANDARD_CURVE[19]);
        assert_eq!(Curve::Standard.row_time(0), STANDARD_CURVE[0]);
        assert_eq!(Curve::Standard.row_time(99), STANDARD_CURVE[19]);
        assert_eq!(Curve::from_index(2), Curve::Steep);
        assert_eq!(Curve::from_index(9), Curve::Standard);
    }
}
