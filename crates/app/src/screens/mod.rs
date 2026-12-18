//! The screens (DESIGN.md 8.3), one module each, and the routing of passes, keys and taps to them.
//!
//! Menus use the fixed menu keys (`keys::menu_key`), never the bindings; play uses the bindings. A key in a menu
//! returns 1 (a pass is owed); a key in play returns 0 but for Pause and a restart.
//!
//! Grays (DESIGN.md 8.8): a fast refresh shows a gray it adds as black or white, so a menu pass that may be
//! refreshed fast adds none. It draws only the grays the last pass drew that it still has room for (the wallpaper's
//! motifs, the logo's shades, the screen border's), which are pixels it does not change, and asks for a pass that
//! adds the rest `GRAYS_WAIT_MS` later. A pass may be refreshed fast when a play pass left for it in the same call
//! (play's passes are chained), or, on a host that refreshes a key's pass fast while the app animates
//! (`metric::KEYS_FAST`), when it comes within `GRAYS_WAIT_MS` of a pass that may have been, or of a pass that
//! answered one a menu asked for (`ask`): the host counts that one, when it refreshed anything, whatever its depth.
//! Past the editor's longest pause before a clean (1.5 s with the pen near), a pass is refreshed at full depth.

pub mod about;
pub mod controls;
pub mod help;
pub mod keypad;
pub mod meter;
pub mod modes;
pub mod pause;
pub mod play;
pub mod records;
pub mod results;
pub mod settings;
pub mod title;

use crate::abi::{metric, Host};
use crate::keys::{menu_key, MenuKey};
use crate::render::{banner, ornaments, pacer};
use crate::text::{text, Str};
use crate::ui::{self, Deco, Ev, Item};
use crate::App;

/// How long after a pass that may have been refreshed fast, or may have made the next passes fast, a menu waits
/// to add grays.
pub const GRAYS_WAIT_MS: u32 = 2_000;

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
    Keypad,
    Meter,
}

impl Screen {
    pub const COUNT: usize = 16;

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
            Screen::Keypad => "keypad",
            Screen::Meter => "meter",
        }
    }
}

/// The items of a menu screen, as its module lists them, and the tap meter's; empty for the other screens that draw
/// themselves.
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
        Screen::Meter => meter::items(app),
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
    let chained = core::mem::take(&mut app.chained);
    if matches!(app.screen, Screen::Play | Screen::Replay) {
        // (play draws no gray, and its passes answer whatever a menu asked for)
        app.grays = ui::Grays::NONE;
        app.asked = None;
        return play::draw(app, host, w, h);
    }
    let now = host.clock_ms() as u32;
    app.keys_fast = host.metric(metric::KEYS_FAST) == 1;
    // (a pass at or after the time a menu's request comes due answers it, whatever brought the pass: the host
    // takes it as the pass asked for)
    let answers = app.asked.is_some_and(|due| now.wrapping_sub(due) as i32 >= 0);
    if answers {
        app.asked = None;
    }
    // (an instant screen, a computer's, shows every gray: no pass of it is fast)
    let instant = pacer::instant(pacer::host_floor(host.metric(metric::REDRAW_MIN)));
    let fast =
        !instant && (chained || (app.keys_fast && app.fast_at.is_some_and(|t| now.wrapping_sub(t) < GRAYS_WAIT_MS)));
    if fast {
        app.fast_at = Some(now);
    }
    // (the screen border's band on every menu screen; the pause card, over the board, draws its own frame alone)
    let deco = Deco {
        wallpaper: app.save.settings.wallpaper(),
        border: app.save.settings.border(),
        band: true,
        grays: !fast,
        kept: app.grays,
    };
    // (a screen that leaves for another draws that one in this pass, judged as this one is)
    app.chained = fast;
    app.block = match app.screen {
        Screen::Title => Some(title::draw(app, host, w, h, deco)),
        Screen::Play | Screen::Replay => None,
        Screen::Pause => pause::draw(app, host, w, h),
        Screen::Capture => controls::capture_draw(app, host, w, h, deco),
        Screen::Keypad => keypad::draw(app, host, w, h, deco),
        Screen::Meter => meter::draw(app, host, w, h, deco),
        _ => {
            let items = items(app, host);
            let t = title(app);
            let back = text(app.lang, Str::Back);
            let s = app.screen as usize;
            // (the results are a card of centred lines: where they page, each page is centred in the frame)
            let align = if app.screen == Screen::Results { ui::PageAlign::Centre } else { ui::PageAlign::Top };
            let (pages, block) = ui::draw_menu_aligned(host, &t, back, &items, &mut app.pos[s], w, h, deco, align);
            app.pages = pages;
            Some(block)
        }
    };
    app.chained = false;
    // (a screen that left a screen for another drew that one, and said so)
    if matches!(app.screen, Screen::Play | Screen::Replay) {
        return;
    }
    // What the pass drew of its grays, which the next keeps if it may be fast; one that held some back asks for a
    // pass that adds them.
    app.grays = drawn(app, deco, w, h);
    if app.grays != drawn(app, Deco { grays: true, ..deco }, w, h) {
        ask(app, host, GRAYS_WAIT_MS);
    }
    // (the host counts a pass that answered one asked for, when it refreshed anything, whatever its depth: a key's
    // pass soon after it is refreshed fast)
    if answers {
        app.fast_at = Some(now);
    }
    host.status(&format!("screen={} focus={}", app.screen.name(), app.focus()));
}

/// A pass of the screen a play pass left for, in the same call: refreshed as play's are, so it may be fast.
pub fn draw_chained(app: &mut App, host: &mut dyn Host, w: i32, h: i32) {
    app.chained = true;
    draw(app, host, w, h);
}

/// The grays a pass of the screen open drew with `deco` around its block (`app.block`): the wallpaper and the
/// screen border's on every menu but the pause card, which shows the board; the logo's shades on the Title, when
/// the logo has any.
fn drawn(app: &App, deco: Deco, w: i32, h: i32) -> ui::Grays {
    let frame = app.block.filter(|_| app.screen != Screen::Pause);
    let unit = ornaments::frame_unit(w, h);
    // (the band where the block left it room, as `ui::draw_block` drew it)
    let deco = frame.map_or(deco, |f| deco.for_block(f, unit, (w, h)));
    let wall = frame.and_then(|frame| deco.wall(frame, unit, (w, h))).map(|(kind, [a, b], inset)| ui::Wall {
        kind,
        body: (w, h),
        clear: a.union(&b),
        inset,
    });
    let shades = app
        .logo_at
        .filter(|&at| app.screen == Screen::Title && banner::has_shades(crate::brand::LOGO) && deco.shades(at));
    // (a border's shades: Catedral's glass and columns)
    let band = deco
        .take()
        .filter(|t| frame.is_some() && deco.band && t.band_shades && deco.band_shades((w, h)))
        .map(|_| (deco.border, (w, h)));
    let corners = match (deco.corners((w, h), unit), frame) {
        (Some((t, cell)), Some(frame)) if t.corner_shades && deco.corner_shades(frame, cell) => {
            Some((deco.border, frame, cell))
        }
        _ => None,
    };
    ui::Grays { wall, shades, band, corners }
}

/// Asks the host for a pass `ms` from now (held to its floor) and keeps when it comes due: the host keeps one
/// request, the soonest, and the pass that answers it may make the passes after it fast (`draw`).
pub fn ask(app: &mut App, host: &mut dyn Host, ms: u32) {
    let now = host.clock_ms() as u32;
    let ms = ms.max(pacer::host_floor(host.metric(metric::REDRAW_MIN)));
    host.request_redraw(ms as i32);
    app.asked = Some(match app.asked {
        Some(due) if due.wrapping_sub(now) as i32 <= ms as i32 => due,
        _ => now.wrapping_add(ms),
    });
}

/// A key (`kit_event` KEY): `down` pressed, else let go; `at` its own time on the app's clock, 0 when the host does not
/// say (play and the tap meter time their keys).
pub fn key(app: &mut App, host: &mut dyn Host, code: u16, down: bool, at: u32) -> i32 {
    match app.screen {
        Screen::Play => return play::key(app, host, code, down, at),
        Screen::Replay => return play::replay_key(app, host, code, down),
        Screen::Capture => return controls::capture_key(app, host, code, down),
        Screen::Keypad => return keypad::key(app, host, code, down),
        Screen::Meter => return meter::key(app, host, code, down, at),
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
    if app.screen == Screen::SettingsPage && menu_key(code).is_none() {
        return settings::page_digit(app, host, code);
    }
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
    let ev = ui::key(&items, &mut app.pos[s], &app.pages, k);
    on(app, host, ev, &items)
}

/// A tap (`kit_event` TAP) on a hit region of the last pass.
pub fn tap(app: &mut App, host: &mut dyn Host, id: i32) -> i32 {
    match app.screen {
        Screen::Play | Screen::Replay => play::tap(app, host, id),
        Screen::Capture => controls::capture_tap(app, host, id),
        Screen::Keypad => keypad::tap(app, host, id),
        Screen::Meter => meter::tap(app, host, id),
        Screen::Title => title::tap(app, host, id),
        _ => {
            let items = items(app, host);
            let s = app.screen as usize;
            let ev = ui::tap(&items, &mut app.pos[s], &app.pages, id);
            on(app, host, ev, &items)
        }
    }
}
