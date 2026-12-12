//! The screens (DESIGN.md 8.3), one module each, and the routing of passes, keys and taps to them.
//!
//! Menus use the fixed menu keys (`keys::menu_key`), never the bindings; play uses the bindings. A key in a menu
//! returns 1 (a pass is owed); a key in play returns 0 but for Pause and a restart.

pub mod about;
pub mod controls;
pub mod help;
pub mod modes;
pub mod pause;
pub mod play;
pub mod records;
pub mod results;
pub mod settings;
pub mod title;

use crate::abi::Host;
use crate::keys::{menu_key, MenuKey};
use crate::text::{text, Str};
use crate::ui::{self, Ev, Item};
use crate::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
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
    pub const COUNT: usize = 14;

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

/// The items of a menu screen, as its module lists them; empty for the screens that draw themselves.
pub fn items(app: &App, host: &mut dyn Host) -> Vec<Item> {
    match app.screen {
        Screen::ModeSelect => modes::select_items(app),
        Screen::ModeIntro => modes::intro_items(app),
        Screen::Pause => pause::items(app),
        Screen::Results => results::items(app),
        Screen::Records => records::items(app),
        Screen::Settings => settings::items(app),
        Screen::SettingsPage => settings::page_items(app),
        Screen::Controls => controls::items(app),
        Screen::Help => help::items(app),
        Screen::About => about::items(app, host),
        _ => Vec::new(),
    }
}

/// A menu screen's title.
fn title(app: &App) -> String {
    let l = app.lang;
    match app.screen {
        Screen::ModeSelect => text(l, Str::Modes).to_string(),
        Screen::ModeIntro => play::mode_name(l, app.mode).to_string(),
        Screen::Results => results::title(app),
        Screen::Records => text(l, Str::Records).to_string(),
        Screen::Settings => text(l, Str::Settings).to_string(),
        Screen::SettingsPage => settings::page_title(app),
        Screen::Controls => text(l, Str::Controls).to_string(),
        Screen::Help => text(l, Str::Help).to_string(),
        Screen::About => text(l, Str::About).to_string(),
        _ => String::new(),
    }
}

/// What a menu event does on the screen open; nonzero when a pass is owed.
fn on(app: &mut App, host: &mut dyn Host, ev: Ev, items: &[Item]) -> i32 {
    if ev == Ev::Moved {
        return 1;
    }
    if ev == Ev::None {
        return 0;
    }
    match app.screen {
        Screen::ModeSelect => modes::select_on(app, host, ev),
        Screen::ModeIntro => modes::intro_on(app, host, ev),
        Screen::Pause => pause::on(app, host, ev),
        Screen::Results => results::on(app, host, ev),
        Screen::Records => records::on(app, host, ev, items),
        Screen::Settings => settings::on(app, host, ev),
        Screen::SettingsPage => settings::page_on(app, host, ev),
        Screen::Controls => controls::on(app, host, ev),
        Screen::Help => help::on(app, host, ev),
        Screen::About => about::on(app, host, ev),
        _ => 0,
    }
}

/// A drawing pass of the screen open.
pub fn draw(app: &mut App, host: &mut dyn Host, w: i32, h: i32) {
    match app.screen {
        Screen::Title => title::draw(app, host, w, h),
        Screen::Play | Screen::Replay => return play::draw(app, host, w, h),
        Screen::Pause => pause::draw(app, host, w, h),
        Screen::Capture => controls::capture_draw(app, host, w, h),
        _ => {
            let items = items(app, host);
            let t = title(app);
            let back = text(app.lang, Str::Back);
            let s = app.screen as usize;
            app.pages = ui::draw_menu(host, &t, back, &items, &mut app.pos[s], w, h);
        }
    }
    host.status(&format!("screen={} focus={}", app.screen.name(), app.focus()));
}

/// A key (`kit_event` KEY): `down` pressed, else let go.
pub fn key(app: &mut App, host: &mut dyn Host, code: u16, down: bool) -> i32 {
    match app.screen {
        Screen::Play => return play::key(app, host, code, down),
        Screen::Replay => return play::replay_key(app, host, code, down),
        Screen::Capture => return controls::capture_key(app, host, code, down),
        _ => {}
    }
    // (a menu acts on presses; a release, or a key pressed in play and let go here, does nothing)
    if !down {
        return 0;
    }
    if let Some(r) = before_menu(app, host, code) {
        return r;
    }
    let Some(k) = menu_key(code) else { return 0 };
    menu(app, host, k)
}

/// The bound keys some menus take before the menu keys: Pause resumes from the pause screen, Restart plays again
/// from the results.
fn before_menu(app: &mut App, host: &mut dyn Host, code: u16) -> Option<i32> {
    use game_play::settings::PlayAction;
    let bound = app.save.settings.bindings.lookup(code);
    match (app.screen, bound) {
        (Screen::Pause, Some(PlayAction::Pause)) => {
            play::resume(app, host);
            Some(1)
        }
        (Screen::Results, Some(PlayAction::Restart)) => {
            results::again(app, host);
            Some(1)
        }
        _ => None,
    }
}

/// A menu key on the screen open.
pub fn menu(app: &mut App, host: &mut dyn Host, k: MenuKey) -> i32 {
    if app.screen == Screen::Title {
        return title::key(app, host, k);
    }
    let items = items(app, host);
    let s = app.screen as usize;
    let ev = ui::key(&items, &mut app.pos[s], k);
    on(app, host, ev, &items)
}

/// A tap (`kit_event` TAP) on a hit region of the last pass.
pub fn tap(app: &mut App, host: &mut dyn Host, id: i32) -> i32 {
    match app.screen {
        Screen::Play | Screen::Replay => play::tap(app, host, id),
        Screen::Capture => controls::capture_tap(app, host, id),
        Screen::Title => title::tap(app, host, id),
        _ => {
            let items = items(app, host);
            let s = app.screen as usize;
            let ev = ui::tap(&items, &mut app.pos[s], &app.pages, id);
            on(app, host, ev, &items)
        }
    }
}
