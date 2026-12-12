//! The Grimoire app: the exports Grimoire's app host calls, the one global `App`, its screens and renderer
//! (DESIGN.md 8). Built for `wasm32-unknown-unknown` as `app.wasm`; built natively as an rlib, its screens are
//! tested with `RecHost` and `tools/pack` reads `brand`.
//!
//! Skeleton: the Title screen draws and takes keys and taps; every other screen is a stub (lane L4).

pub mod abi;
pub mod brand;
pub mod keys;
pub mod persist;
pub mod render;
pub mod screens;
pub mod text;

use game_play::i18n::Lang;
use game_play::save::SaveFile;

use abi::{event, Host};
use keys::{menu_key, MenuKey};
use screens::{title, Screen};

/// The app's whole state between calls.
pub struct App {
    pub save: SaveFile,
    pub screen: Screen,
    /// The focused row of a menu.
    pub focus: usize,
    /// The body's size at the last pass.
    pub body: (i32, i32),
    pub lang: Lang,
    /// Whether the save has been read (at the first pass).
    loaded: bool,
}

impl Default for App {
    fn default() -> App {
        App::new()
    }
}

impl App {
    pub fn new() -> App {
        App { save: SaveFile::new(), screen: Screen::Title, focus: 0, body: (0, 0), lang: Lang::En, loaded: false }
    }

    /// Reads the save once, before anything is drawn or handled.
    fn load(&mut self, host: &mut dyn Host) {
        if !self.loaded {
            self.save = persist::load(host);
            self.lang = self.save.settings.general().lang;
            self.loaded = true;
        }
    }

    /// A drawing pass of the whole body (`app_draw`).
    pub fn draw(&mut self, host: &mut dyn Host, width: i32, height: i32) {
        self.load(host);
        self.body = (width, height);
        match self.screen {
            Screen::Title => title::draw(self, host, width, height),
            _ => screens::draw_stub(self, host, width),
        }
        host.status(&format!("screen={} focus={}", self.screen.name(), self.focus));
    }

    /// An event (`kit_event`): nonzero when the picture changed and a pass is owed.
    pub fn event(&mut self, host: &mut dyn Host, kind: i32, id: i32, a: i32, b: i32, c: i32) -> i32 {
        self.load(host);
        let _ = (a, c);
        match kind {
            event::KEY if b != 0 => match menu_key(id.clamp(0, u16::MAX as i32) as u16) {
                Some(k) => self.menu(host, k),
                None => 0,
            },
            event::TAP if id >= 0 => {
                self.focus = id as usize;
                self.menu(host, MenuKey::Act)
            }
            _ => 0,
        }
    }

    /// A menu key on the current screen. Placeholder (lane L4): the Title's rows and the stubs' Back.
    fn menu(&mut self, host: &mut dyn Host, k: MenuKey) -> i32 {
        if self.screen != Screen::Title {
            if matches!(k, MenuKey::Act | MenuKey::Back) {
                self.screen = Screen::Title;
                self.focus = 0;
                return 1;
            }
            return 0;
        }
        let items = title::items(self);
        match k {
            MenuKey::Up => self.focus = self.focus.saturating_sub(1),
            MenuKey::Down => self.focus = (self.focus + 1).min(items.len() - 1),
            MenuKey::Act => {
                let Some(&item) = items.get(self.focus) else { return 0 };
                if let Some(next) = title::act(self, host, item) {
                    self.screen = next;
                    self.focus = 0;
                }
            }
            _ => return 0,
        }
        1
    }

    /// The app leaves (`app_stop`): a run is suspended and the save written.
    pub fn stop(&mut self, host: &mut dyn Host) {
        if self.loaded {
            persist::write(host, &mut self.save);
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The exports (DESIGN.md 2.1) and the one global.

#[cfg(target_arch = "wasm32")]
mod exports {
    use core::cell::UnsafeCell;

    use crate::abi::WasmHost;
    use crate::App;

    struct Global(UnsafeCell<Option<App>>);

    // SAFETY: wasm32-unknown-unknown has one thread, and the host calls one export at a time.
    unsafe impl Sync for Global {}

    static APP: Global = Global(UnsafeCell::new(None));

    fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> R {
        // SAFETY: one thread, one export at a time, and no export calls another: no other reference to the
        // global lives while this one does.
        let app = unsafe { &mut *APP.0.get() };
        f(app.get_or_insert_with(App::new))
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn app_draw(width: i32, height: i32, _scale_milli: i32, _elapsed_ms: i32) {
        with_app(|app| app.draw(&mut WasmHost, width, height));
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn kit_event(kind: i32, id: i32, a: i32, b: i32, c: i32) -> i32 {
        with_app(|app| app.event(&mut WasmHost, kind, id, a, b, c))
    }

    /// No status bar: the game is full screen, and a status bar's minute would be a slow pass mid-play.
    #[unsafe(no_mangle)]
    pub extern "C" fn app_status_bar() -> i32 {
        0
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn app_stop() {
        with_app(|app| app.stop(&mut WasmHost));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use abi::{RecHost, CALL_FUEL};

    fn key(app: &mut App, h: &mut RecHost, code: u16) -> i32 {
        h.begin_call();
        app.event(h, event::KEY, code as i32, 0, 1, 0)
    }

    #[test]
    fn the_title_draws_within_budget() {
        let mut app = App::new();
        let mut h = RecHost::new(1860, 2480);
        h.begin_call();
        app.draw(&mut h, 1860, 2480);
        assert_eq!(h.status_line, "screen=title focus=0");
        assert!(h.commands.len() < 2_500, "{} commands", h.commands.len());
        assert!(h.fuel < CALL_FUEL * 3 / 10, "{} fuel", h.fuel);
        assert_eq!(h.hits.len(), 5);
        assert_eq!(h.state_sets, 0);
    }

    #[test]
    fn keys_move_the_focus_and_open_a_screen() {
        let mut app = App::new();
        let mut h = RecHost::new(1200, 900);
        assert_eq!(key(&mut app, &mut h, keys::DOWN), 1);
        assert_eq!(app.focus, 1);
        assert_eq!(key(&mut app, &mut h, keys::ENTER), 1);
        assert_eq!(app.screen, Screen::Records);
        assert_eq!(key(&mut app, &mut h, keys::BACKSPACE), 1);
        assert_eq!(app.screen, Screen::Title);
        // (a key no menu uses owes no pass)
        assert_eq!(key(&mut app, &mut h, 30), 0);
    }

    #[test]
    fn leave_writes_the_save_and_closes() {
        let mut app = App::new();
        let mut h = RecHost::new(1200, 900);
        for _ in 0..4 {
            key(&mut app, &mut h, keys::DOWN);
        }
        key(&mut app, &mut h, keys::ENTER);
        assert!(h.closed);
        assert_eq!(h.state_sets, 1);
    }
}
