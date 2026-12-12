//! The screens (DESIGN.md 8.3): one module each. Skeleton: the Title is drawn; every other screen is a stub with
//! its name and Back, which lane L4 replaces.

pub mod title;

use crate::abi::{flags, metric, role, style, Host};
use crate::text::{text, Str};
use crate::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Title,
    ModeSelect,
    ModeIntro,
    Play,
    Pause,
    Results,
    Records,
    Replay,
    Settings,
    SettingsPage,
    Controls,
    Capture,
    Help,
    About,
}

impl Screen {
    /// The screen's name in the status line tests read.
    pub fn name(self) -> &'static str {
        match self {
            Screen::Title => "title",
            Screen::ModeSelect => "mode-select",
            Screen::ModeIntro => "mode-intro",
            Screen::Play => "play",
            Screen::Pause => "pause",
            Screen::Results => "results",
            Screen::Records => "records",
            Screen::Replay => "replay",
            Screen::Settings => "settings",
            Screen::SettingsPage => "settings-page",
            Screen::Controls => "controls",
            Screen::Capture => "capture",
            Screen::Help => "help",
            Screen::About => "about",
        }
    }
}

/// The hit region of a stub's Back row.
pub const STUB_BACK: i32 = 0;

/// A screen not built yet: its name, a line saying so, and Back.
pub fn draw_stub(app: &App, host: &mut dyn Host, w: i32) {
    let m = host.metric(metric::MARGIN);
    let gap = host.metric(metric::GAP);
    let mut y = m;
    y += host.kit_text(m, y, w - 2 * m, 0, app.screen.name(), role::TITLE, flags::LEFT) + gap;
    y += host.kit_text(m, y, w - 2 * m, 0, text(app.lang, Str::NotYet), role::BODY, flags::WRAP) + gap;
    host.row(STUB_BACK, m, y, w - 2 * m, 0, "", text(app.lang, Str::Back), style::SELECTED, -1);
}
