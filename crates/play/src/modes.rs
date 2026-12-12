//! The modes: their catalogue (names, variants, record metric, options) and, with lane L3, their rules and the
//! gravity curves (DESIGN.md 7.4, 7.5).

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
}

impl ModeId {
    pub const ALL: [ModeId; 8] = [
        ModeId::Vigilia,
        ModeId::Carrera,
        ModeId::Vela,
        ModeId::Ofrenda,
        ModeId::Cripta,
        ModeId::Catrina,
        ModeId::Tierra,
        ModeId::Taller,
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
    /// The rule settings this mode sets itself (shown as "set by this mode" and not applied).
    pub fixed: &'static [SettingId],
}

// Placeholder (lane L3): every TextId below is 0 until the string table exists.
const T: TextId = TextId(0);
const V: VariantInfo = VariantInfo { label: T };

static MODES: [ModeInfo; 8] = [
    ModeInfo {
        id: ModeId::Vigilia,
        name: T,
        description: T,
        variants: &[V, V], // 150 lines, Endless
        default_variant: 0,
        metric: Metric::ScoreHigh,
        options: &[SettingId::VigiliaGoal, SettingId::VigiliaStartLevel, SettingId::VigiliaCurve],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Carrera,
        name: T,
        description: T,
        variants: &[V, V, V], // 20, 40, 100 lines
        default_variant: 1,
        metric: Metric::TimeLow,
        options: &[SettingId::CarreraLines, SettingId::CarreraGravity],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Vela,
        name: T,
        description: T,
        variants: &[V, V], // 2 minutes, 3 minutes
        default_variant: 1,
        metric: Metric::ScoreHigh,
        options: &[SettingId::VelaMinutes],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Ofrenda,
        name: T,
        description: T,
        variants: &[V],
        default_variant: 0,
        metric: Metric::None,
        options: &[SettingId::OfrendaGravity],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Cripta,
        name: T,
        description: T,
        variants: &[V, V, V], // 10, 18, 100 rows
        default_variant: 0,
        metric: Metric::TimeLow,
        options: &[SettingId::CriptaRows],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Catrina,
        name: T,
        description: T,
        variants: &[V],
        default_variant: 0,
        metric: Metric::GradeHigh,
        options: &[],
        fixed: &[SettingId::LockDelay, SettingId::MoveResets, SettingId::EntryDelay, SettingId::ClearDelay],
    },
    ModeInfo {
        id: ModeId::Tierra,
        name: T,
        description: T,
        variants: &[V, V, V], // Calm, Standard, Fierce
        default_variant: 1,
        metric: Metric::SurvivalHigh,
        options: &[SettingId::TierraPace],
        fixed: &[],
    },
    ModeInfo {
        id: ModeId::Taller,
        name: T,
        description: T,
        variants: &[V],
        default_variant: 0,
        metric: Metric::None,
        options: &[SettingId::TallerGravity, SettingId::TallerLevel, SettingId::TallerRubble, SettingId::TallerUndo],
        fixed: &[],
    },
];

pub fn modes() -> &'static [ModeInfo; 8] {
    &MODES
}

pub fn mode(id: ModeId) -> &'static ModeInfo {
    &MODES[id as usize]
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
}
