//! The Grimoire app: the exports Grimoire's app host calls, the one global `App`, its screens and renderer
//! (DESIGN.md 8). Built for `wasm32-unknown-unknown` as `app.wasm`; built natively as an rlib, its screens are
//! tested with `RecHost` and `tools/pack` reads `brand`.

pub mod abi;
pub mod brand;
pub mod coach;
pub mod keys;
pub mod persist;
pub mod render;
pub mod screens;
pub mod text;
pub mod ui;

use game_play::i18n::Lang;
use game_play::modes::ModeId;
use game_play::records::{BoardKey, RuleSet};
use game_play::save::SaveFile;
use game_play::settings::Page;

use abi::{event, Host};
use render::layout::Rect;
use screens::controls::Capture;
use screens::keypad::Entry;
use screens::play::Run;
use screens::results::Finished;
use screens::Screen;

/// The app's whole state between calls.
pub struct App {
    pub save: SaveFile,
    pub screen: Screen,
    /// The body's size at the last pass.
    pub body: (i32, i32),
    pub lang: Lang,
    /// Whether the save has been read (at the first call).
    loaded: bool,
    /// Where each menu's focus is.
    pub pos: [ui::Pos; Screen::COUNT],
    /// How the last menu pass fell into pages (for the pager's taps).
    pub pages: ui::Pages,
    /// The mode chosen on Mode select.
    pub mode: ModeId,
    /// The settings page open.
    pub page: Page,
    /// The run in play, paused or just ended.
    pub run: Option<Run>,
    /// A replay being watched.
    pub replay: Option<Run>,
    /// Where the replay screen goes back to.
    pub replay_from: Screen,
    /// Where the records screen goes back to.
    pub records_from: Screen,
    /// The records board shown.
    pub board: BoardKey,
    /// The last run's end, for the results.
    pub result: Option<Finished>,
    /// A key being captured for the Controls page.
    pub capture: Option<Capture>,
    /// The seeds' counter.
    pub seeds: u64,
    /// Settings or bindings changed since the save was last written.
    pub dirty: bool,
    /// Where About goes back to.
    pub about_from: Screen,
    /// The host refreshes a key's pass fast while the app animates (`metric::KEYS_FAST`), read at each pass.
    pub keys_fast: bool,
    /// A setting being typed on the number pad.
    pub keypad: Option<Entry>,
    /// The tap meter's taps (Settings > Handling).
    pub meter: screens::meter::Meter,
    /// The modifiers of the key being handled (`kit_event`'s `a`), for the character it types.
    pub mods: i32,
    /// When the last pass that may have been refreshed fast, or may have made the host's next passes fast, was
    /// drawn (the app's clock): every play pass, a menu's soon after one (`screens::GRAYS_WAIT_MS`), and one that
    /// answered a pass a menu asked for (`screens::ask`).
    pub fast_at: Option<u32>,
    /// The pass being drawn may be refreshed fast as play's are: it follows a play pass in the same call
    /// (`screens::draw_chained`), or a screen drawn in such a pass left for another.
    pub chained: bool,
    /// The centred block the last pass of a menu drew (its frame), for tests.
    pub block: Option<Rect>,
    /// When the pass a menu asked for comes due (the app's clock; `screens::ask`), until a pass answers it.
    pub asked: Option<u32>,
    /// The grays the last pass drew, which a pass the host may refresh fast keeps and adds none to.
    pub grays: ui::Grays,
    /// Where the Title drew its banner, and the cell, in its last pass.
    pub logo_at: Option<(i32, i32, i32)>,
    /// When the app's last call (`app_draw` or `kit_event`) began and when it returned (the app's clock).
    pub last_call: Option<(u32, u32)>,
    /// `last_call` as it stood when the call being handled began: the call before this one, which tells a key
    /// read late (it came right after a long call) from one read at once (`screens::play::Run::release_time`).
    pub call_before: Option<(u32, u32)>,
}

impl Default for App {
    fn default() -> App {
        App::new()
    }
}

impl App {
    pub fn new() -> App {
        App {
            save: SaveFile::new(),
            screen: Screen::Title,
            body: (0, 0),
            lang: Lang::En,
            loaded: false,
            pos: [ui::Pos::default(); Screen::COUNT],
            pages: ui::Pages::default(),
            mode: ModeId::Carrera,
            page: Page::Handling,
            run: None,
            replay: None,
            replay_from: Screen::Records,
            records_from: Screen::Title,
            board: BoardKey { mode: ModeId::Carrera, variant: 1, rules: RuleSet::Standard },
            result: None,
            capture: None,
            seeds: 0,
            dirty: false,
            about_from: Screen::Settings,
            keys_fast: false,
            keypad: None,
            meter: screens::meter::Meter::default(),
            mods: 0,
            fast_at: None,
            chained: false,
            block: None,
            asked: None,
            grays: ui::Grays::NONE,
            logo_at: None,
            last_call: None,
            call_before: None,
        }
    }

    /// A call begins: the last one becomes the one before it.
    fn call_begins(&mut self) {
        self.call_before = self.last_call;
    }

    /// The call that began at `start` returns.
    fn call_returns(&mut self, host: &mut dyn Host, start: u32) {
        self.last_call = Some((start, host.clock_ms() as u32));
    }

    /// Reads the save once, before anything is drawn or handled.
    fn load(&mut self, host: &mut dyn Host) {
        if !self.loaded {
            self.save = persist::load(host);
            self.lang = self.save.settings.general().lang;
            self.loaded = true;
        }
    }

    /// The focused item of the screen open.
    pub fn focus(&self) -> usize {
        self.pos[self.screen as usize].focus
    }

    /// Opens a screen. The play screens draw everything at their first pass.
    pub fn go(&mut self, s: Screen) {
        self.screen = s;
        match s {
            // (the Title opens on its first row: Continue when a run is kept, else Play)
            Screen::Title => self.pos[Screen::Title as usize] = ui::Pos::default(),
            // (a pause opens on Resume, never on the row the last pause was left on: Enter there resumes)
            Screen::Pause => self.pos[Screen::Pause as usize] = ui::Pos::PRIMARY,
            Screen::Play => {
                if let Some(r) = &mut self.run {
                    r.first = true;
                }
            }
            Screen::Replay => {
                if let Some(r) = &mut self.replay {
                    r.first = true;
                }
            }
            _ => {}
        }
    }

    /// The language the settings say, after they change.
    pub fn relang(&mut self) {
        self.lang = self.save.settings.general().lang;
    }

    /// A drawing pass of the whole body (`app_draw`).
    pub fn draw(&mut self, host: &mut dyn Host, width: i32, height: i32) {
        let start = host.clock_ms() as u32;
        self.call_begins();
        self.load(host);
        self.body = (width, height);
        screens::draw(self, host, width, height);
        self.call_returns(host, start);
    }

    /// An event (`kit_event`): nonzero when the picture changed and a pass is owed.
    pub fn event(&mut self, host: &mut dyn Host, kind: i32, id: i32, a: i32, b: i32, c: i32) -> i32 {
        let start = host.clock_ms() as u32;
        self.call_begins();
        self.load(host);
        let owed = match kind {
            event::KEY => {
                self.mods = a;
                // (c: the key's own time on the app's clock, from the host's kernel or OS; 0 from a host that does not
                // know it, or one older than Grimoire 2.5.0)
                screens::key(self, host, id.clamp(0, u16::MAX as i32) as u16, b != 0, c as u32)
            }
            event::TAP => screens::tap(self, host, id),
            _ => 0,
        };
        self.call_returns(host, start);
        owed
    }

    /// The app leaves (`app_stop`): a run in play or paused is suspended, and the save written.
    pub fn stop(&mut self, host: &mut dyn Host) {
        if !self.loaded {
            return;
        }
        if let Some(run) = &mut self.run {
            if run.ended.is_none() {
                let now = host.clock_ms() as u32;
                let t = run.time(now);
                run.release_all(t);
                run.clock.pause(now);
                screens::play::suspend(self);
            }
        }
        persist::write(host, &mut self.save);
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
mod bot;
#[cfg(test)]
mod tests;
