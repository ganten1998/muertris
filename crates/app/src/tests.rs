//! The app driven through `RecHost` as Grimoire drives it: passes, keys and taps, the clock moved by the test.
//! Navigation through every screen, key routing, the pacer in play, the budgets of DESIGN.md 2.6, the layouts at
//! the body sizes of 8.4, and the save rules of 8.6.

use game_core::{Piece, PREVIEW_MAX};
use game_play::modes::ModeId;
use game_play::records::RuleSet;
use game_play::session::{Session, Start};
use game_play::settings::{PlayAction, SettingId, Settings};

use crate::abi::{event, Cmd, RecHost};
use crate::keys::{self, MenuKey};
use crate::render::board::{EndWord, GARBAGE, GHOST};
use crate::render::digits::Num;
use crate::render::pacer;
use crate::render::shots::{NoticeShot, Shots, Stat};
use crate::screens::play::{self, Driver, Run, PAUSE_ID};
use crate::screens::{self, keypad, settings, Screen};
use crate::ui::{self, BACK_ID};
use crate::App;
use game_play::settings::setting_def;

/// The body sizes of DESIGN.md 8.4: Kindle Scribe both ways, Supernote, a small Kindle, a small window.
const BODIES: [(i32, i32); 5] = [(1860, 2480), (2480, 1860), (1920, 2560), (1404, 1872), (1200, 900)];

/// The budgets of DESIGN.md 2.6 for one call.
const PLAY_COMMANDS: usize = 2_500;
const PLAY_FUEL: u64 = 6_000_000;
const MENU_FUEL: u64 = 9_000_000;

struct Rig {
    app: App,
    h: RecHost,
    w: i32,
    ht: i32,
}

impl Rig {
    fn new(w: i32, h: i32) -> Rig {
        let mut r = Rig { app: App::new(), h: RecHost::new(w, h), w, ht: h };
        r.h.clock = 10_000;
        r.h.wall = 1_797_033_600;
        r.pass();
        r
    }

    /// A drawing pass, held to the host's limits and the menu budget.
    fn pass(&mut self) -> (usize, u64) {
        self.h.begin_call();
        self.app.draw(&mut self.h, self.w, self.ht);
        assert_eq!(self.h.stopped, None, "{} passed a host limit", self.screen());
        let fuel = self.h.fuel;
        assert!(fuel < MENU_FUEL, "{}: {fuel} fuel", self.screen());
        (self.h.commands.len(), fuel)
    }

    fn event(&mut self, kind: i32, id: i32, a: i32, b: i32) -> i32 {
        self.h.begin_call();
        let r = self.app.event(&mut self.h, kind, id, a, b, 0);
        assert_eq!(self.h.stopped, None);
        r
    }

    fn down(&mut self, code: u16) -> i32 {
        self.event(event::KEY, code as i32, 0, 1)
    }

    fn up(&mut self, code: u16) -> i32 {
        self.event(event::KEY, code as i32, 0, 0)
    }

    /// A key pressed or let go that the host timed itself: `at` ms on the app's clock (KEY's c).
    fn key_at(&mut self, code: u16, down: bool, at: i64) -> i32 {
        self.h.begin_call();
        let r = self.app.event(&mut self.h, event::KEY, code as i32, 0, down as i32, at as u32 as i32);
        assert_eq!(self.h.stopped, None);
        r
    }

    /// A key pressed and let go; a pass when the press owed one (as the host does).
    fn press(&mut self, code: u16) -> i32 {
        let r = self.down(code);
        self.up(code);
        if r != 0 {
            self.pass();
        }
        r
    }

    fn tap(&mut self, id: i32) -> i32 {
        assert!(self.h.hit(id).is_some(), "{}: no hit region {id}", self.screen());
        let r = self.event(event::TAP, id, 0, 0);
        if r != 0 {
            self.pass();
        }
        r
    }

    fn menu(&mut self, k: MenuKey) -> i32 {
        let code = match k {
            MenuKey::Up => keys::UP,
            MenuKey::Down => keys::DOWN,
            MenuKey::Left => keys::LEFT,
            MenuKey::Right => keys::RIGHT,
            MenuKey::PageUp => keys::PAGE_UP,
            MenuKey::PageDown => keys::PAGE_DOWN,
            MenuKey::Act => keys::ENTER,
            MenuKey::Back => keys::BACKSPACE,
        };
        self.press(code)
    }

    /// Moves the focus down until `label` is focused (the focused element is drawn with the selected style).
    fn focus_on(&mut self, i: usize) {
        for _ in 0..40 {
            if self.app.focus() == i {
                return;
            }
            let k = if self.app.focus() < i { MenuKey::Down } else { MenuKey::Up };
            let items = screens::items(&self.app, &mut self.h);
            assert_eq!(self.menu(k), 1, "{}: focus stuck at {} of {items:?}", self.screen(), self.app.focus());
        }
        panic!("{}: cannot reach item {i}", self.screen());
    }

    fn screen(&self) -> &str {
        let s = &self.h.status_line;
        s.strip_prefix("screen=").and_then(|s| s.split(' ').next()).unwrap_or("")
    }

    fn status_field(&self, name: &str) -> String {
        self.h
            .status_line
            .split(' ')
            .find_map(|f| f.strip_prefix(name).and_then(|v| v.strip_prefix('=')))
            .unwrap_or("")
            .to_string()
    }

    fn advance(&mut self, ms: i64) {
        self.h.clock += ms;
    }

    /// The index of the item whose label is `label` on the screen open.
    fn item(&mut self, label: &str) -> usize {
        let items = screens::items(&self.app, &mut self.h);
        items.iter().position(|i| i.label == label).unwrap_or_else(|| panic!("{}: no item {label}", self.screen()))
    }
}

fn from_title_to_play(r: &mut Rig) {
    assert_eq!(r.screen(), "title");
    // (no run is kept: Play is the first row)
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "mode-select");
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "mode-intro");
    // (the intro opens on Start)
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "play");
}

#[test]
fn every_screen_is_reached_by_keys() {
    let mut r = Rig::new(1860, 2480);
    let mut seen = std::collections::BTreeSet::new();
    seen.insert(r.screen().to_string());
    from_title_to_play(&mut r);
    // (from_title_to_play passes through these two and checks each)
    seen.insert("mode-select".to_string());
    seen.insert("mode-intro".to_string());
    seen.insert(r.screen().to_string());
    r.advance(100);
    r.pass();
    // Pause, and back with Pause; pause again and quit.
    assert_eq!(r.press(keys::F1), 1);
    assert_eq!(r.screen(), "pause");
    seen.insert(r.screen().to_string());
    assert_eq!(r.press(keys::F1), 1);
    assert_eq!(r.screen(), "play");
    r.press(25); // P
    assert_eq!(r.screen(), "pause");
    r.menu(MenuKey::Down);
    r.menu(MenuKey::Down);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "mode-intro");
    assert!(r.app.run.is_none() && r.app.save.suspended.is_none());
    r.menu(MenuKey::Back);
    r.menu(MenuKey::Back);
    assert_eq!(r.screen(), "title");

    // Records, from the title (its rows: Play, Records, Settings, Help, Leave).
    r.focus_on(1);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "records");
    seen.insert(r.screen().to_string());
    // (Right on the mode chips steps the board)
    let before = r.app.board;
    r.menu(MenuKey::Right);
    assert_ne!(r.app.board, before);
    r.menu(MenuKey::Back);
    assert_eq!(r.screen(), "title");

    // Settings and every page.
    r.focus_on(2);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "settings");
    seen.insert(r.screen().to_string());
    for row in [0, 1, 2, 3, 5] {
        r.focus_on(row);
        r.menu(MenuKey::Act);
        assert_eq!(r.screen(), "settings-page");
        seen.insert(r.screen().to_string());
        if row == 0 {
            // (Handling opens on DAS, a field: Enter opens the number pad, Esc leaves it)
            r.menu(MenuKey::Act);
            assert_eq!(r.screen(), "keypad");
            seen.insert(r.screen().to_string());
            assert_eq!(r.press(keys::ESC), 1);
            assert_eq!(r.screen(), "settings-page");
            // (the tap meter's row under DAS's help; Esc leaves it too)
            let meter = r.item(crate::text::text(r.app.lang, crate::text::Str::TapMeter));
            r.focus_on(meter);
            r.menu(MenuKey::Act);
            assert_eq!(r.screen(), "meter");
            seen.insert(r.screen().to_string());
            assert_eq!(r.press(keys::ESC), 1);
            assert_eq!(r.screen(), "settings-page");
        }
        // (walk the whole page, past its pager)
        while r.menu(MenuKey::Down) == 1 {}
        r.menu(MenuKey::Back);
        assert_eq!(r.screen(), "settings");
    }
    // Controls, a capture, back.
    r.focus_on(4);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "controls");
    seen.insert(r.screen().to_string());
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "capture");
    seen.insert(r.screen().to_string());
    assert_eq!(r.press(47), 1); // V
    assert_eq!(r.screen(), "controls");
    assert_eq!(r.app.save.settings.bindings.slots[PlayAction::Left as usize][0], 47);
    r.menu(MenuKey::Back);
    assert_eq!(r.screen(), "settings");
    // About.
    r.focus_on(6);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "about");
    seen.insert(r.screen().to_string());
    r.menu(MenuKey::Back);
    assert_eq!(r.screen(), "settings");
    r.menu(MenuKey::Back);
    assert_eq!(r.screen(), "title");

    // Help, and About from it.
    r.focus_on(3);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "help");
    seen.insert(r.screen().to_string());
    while r.menu(MenuKey::Down) == 1 {}
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "about");
    r.menu(MenuKey::Back);
    assert_eq!(r.screen(), "help");
    r.menu(MenuKey::Back);
    assert_eq!(r.screen(), "title");

    // Results and the replay: from a run that ended.
    end_a_run(&mut r);
    assert_eq!(r.screen(), "results");
    seen.insert(r.screen().to_string());
    let watch = r.item(crate::text::text(r.app.lang, crate::text::Str::WatchReplay));
    r.focus_on(watch);
    r.menu(MenuKey::Act);
    if r.screen() == "replay" {
        seen.insert(r.screen().to_string());
        r.menu(MenuKey::Back);
    }
    assert_eq!(r.screen(), "results");
    let again = r.item(crate::text::text(r.app.lang, crate::text::Str::Again));
    r.focus_on(again);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "play");

    for s in [
        "title",
        "mode-select",
        "mode-intro",
        "play",
        "pause",
        "results",
        "records",
        "settings",
        "settings-page",
        "controls",
        "capture",
        "help",
        "about",
        "keypad",
        "meter",
    ] {
        assert!(seen.contains(s), "{s} was never reached");
    }
    assert_eq!(Screen::COUNT, 16, "every screen is in the list above but the replay's");
}

/// Ends the run in play as a quit would, then opens its results as a finished run does.
fn end_a_run(r: &mut Rig) {
    if r.screen() == "title" {
        r.focus_on(0);
        from_title_to_play(r);
    }
    r.advance(1_500);
    r.pass();
    // (a key or two, so the run has a replay to watch)
    r.down(keys::SPACE);
    r.up(keys::SPACE);
    let t = r.app.run.as_mut().map(|run| run.time(r.h.clock as u32)).unwrap_or(0);
    let run = r.app.run.as_mut().expect("a run");
    let Driver::Live(s) = &mut run.driver else { panic!("a live run") };
    s.quit(t);
    let outcome = s.outcome().cloned().expect("ended");
    let stats = *s.stats();
    let replay = s.replay().clone();
    run.ended = Some((r.h.clock as u32, EndWord::Over));
    r.app.result =
        Some(screens::results::Finished { outcome, stats, rank: Some(0), replay: Some(replay), coach: None });
    r.app.go(Screen::Results);
    r.pass();
}

#[test]
fn every_screen_is_reached_by_taps() {
    let mut r = Rig::new(1404, 1872);
    // Title rows are hit regions numbered from 0: Play is 0 with no run kept.
    r.tap(0);
    assert_eq!(r.screen(), "mode-select");
    r.tap(BACK_ID);
    assert_eq!(r.screen(), "title");
    r.tap(0);
    // (each mode's row is item 2k)
    r.tap(2);
    assert_eq!(r.screen(), "mode-intro");
    assert_eq!(r.app.mode, ModeId::Carrera);
    let start = r.item(crate::text::text(r.app.lang, crate::text::Str::Start));
    r.tap(start as i32);
    assert_eq!(r.screen(), "play");
    r.advance(100);
    r.pass();
    assert_eq!(r.tap(PAUSE_ID), 1);
    assert_eq!(r.screen(), "pause");
    r.tap(0);
    assert_eq!(r.screen(), "play");
    r.tap(PAUSE_ID);
    r.tap(2);
    assert_eq!(r.screen(), "mode-intro");
    r.tap(BACK_ID);
    r.tap(BACK_ID);
    // Settings > Handling: DAS's field opens the pad, whose keys type 185 and set it; a number's "+"; back.
    r.tap(2);
    assert_eq!(r.screen(), "settings");
    r.tap(0);
    assert_eq!(r.screen(), "settings-page");
    r.tap(0);
    assert_eq!(r.screen(), "keypad");
    for key in [0, 7, 4] {
        r.tap(key);
    }
    r.tap(keypad::OK_ID);
    assert_eq!(r.screen(), "settings-page");
    assert_eq!(r.app.save.settings.get(SettingId::Das), 185);
    let sdf_label = settings::setting_label(r.app.lang, setting_def(SettingId::Sdf));
    let sdf = r.item(&sdf_label);
    let before = r.app.save.settings.get(SettingId::Sdf);
    r.tap(ui::sub_id(sdf, 2));
    assert!(r.app.save.settings.get(SettingId::Sdf) > before);
    let sets = r.h.state_sets;
    r.tap(BACK_ID);
    assert_eq!(r.h.state_sets, sets + 1, "leaving a changed page writes the save");
    // Controls: tap a chip, then Cancel.
    r.tap(4);
    assert_eq!(r.screen(), "controls");
    r.tap(ui::sub_id(3, 1));
    assert_eq!(r.screen(), "capture");
    r.tap(crate::screens::controls::CANCEL_ID);
    assert_eq!(r.screen(), "controls");
    // (Clear empties the slot)
    r.tap(ui::sub_id(3, 0));
    r.tap(crate::screens::controls::CLEAR_ID);
    assert_eq!(r.screen(), "controls");
    assert_eq!(r.app.save.settings.bindings.slots[3][0], 0);
    r.tap(BACK_ID);
    r.tap(BACK_ID);
    // Records, Help, and Leave closing the app.
    r.tap(1);
    assert_eq!(r.screen(), "records");
    r.tap(ui::sub_id(0, 4));
    assert_eq!(r.app.board.mode, ModeId::Cripta);
    r.tap(BACK_ID);
    r.tap(3);
    assert_eq!(r.screen(), "help");
    r.tap(BACK_ID);
    assert_eq!(r.tap(4), 0);
    assert!(r.h.closed);
}

#[test]
fn play_keys_go_to_the_session_and_owe_no_pass() {
    let mut r = Rig::new(1860, 2480);
    from_title_to_play(&mut r);
    r.advance(1_200);
    r.pass();
    let events = |r: &Rig| match &r.app.run.as_ref().unwrap().driver {
        Driver::Live(s) => s.replay().events.len(),
        Driver::Replay(_) => 0,
    };
    // Bound game keys: a press and a release each, and 0 (the pass comes on the run's own clock).
    for code in [keys::LEFT, keys::RIGHT, keys::DOWN, keys::SPACE, keys::UP, 44, 45, 30, 46] {
        let n = events(&r);
        assert_eq!(r.down(code), 0, "{code}");
        assert_eq!(r.up(code), 0, "{code}");
        assert_eq!(events(&r), n + 2, "{code}");
        r.advance(30);
    }
    // The pad's too.
    let n = events(&r);
    assert_eq!(r.down(keys::PAD_LEFT), 0);
    assert_eq!(r.up(keys::PAD_LEFT), 0);
    assert_eq!(events(&r), n + 2);
    // A key bound to nothing, and the menu keys not bound in play, do nothing.
    let n = events(&r);
    assert_eq!(r.down(keys::ENTER), 0);
    assert_eq!(r.up(keys::ENTER), 0);
    assert_eq!(r.down(keys::BACKSPACE), 0);
    assert_eq!(r.down(400), 0);
    assert_eq!(events(&r), n);
    assert_eq!(r.screen(), "play");
    // Undo outside the practice mode does nothing.
    assert_eq!(r.down(22), 0);
    // A game key held into the pause comes up on the pause screen: nothing happens.
    r.down(keys::LEFT);
    assert_eq!(r.down(keys::F1), 1);
    r.pass();
    assert_eq!(r.screen(), "pause");
    assert_eq!(r.up(keys::LEFT), 0);
    assert_eq!(r.up(keys::F1), 0);
    assert_eq!(r.screen(), "pause");
    // (the pause let the held key go in the session)
    let Driver::Live(s) = &r.app.run.as_ref().unwrap().driver else { unreachable!() };
    let last = s.replay().events.last().unwrap();
    assert!(!last.down);
}

/// A release the host lost (the device asleep, a pad switched off) does not leave an action held for good: the key
/// pressed again counts as its release and a new press. And two keys on one action, held into a pause, are both
/// let go, so their real releases on the pause screen leave nothing held after Resume (DESIGN.md 2.3).
#[test]
fn a_lost_release_is_mended_by_the_next_press_and_a_pause_lets_every_key_go() {
    use game_handling::Action;
    let held = |r: &Rig, a: Action| match &r.app.run.as_ref().unwrap().driver {
        Driver::Live(s) => s.held().contains(a),
        Driver::Replay(_) => false,
    };
    let mut r = Rig::new(1860, 2480);
    from_title_to_play(&mut r);
    r.advance(1_200);
    r.pass();
    // Left goes down, and its release is lost.
    r.down(keys::LEFT);
    assert!(held(&r, Action::Left));
    for _ in 0..25 {
        r.advance(100);
        r.pass();
    }
    // Pressed again (later than any auto repeat comes): the lost release, then a new press (a new shift and a new
    // DAS); let go, nothing is held.
    r.down(keys::LEFT);
    assert!(held(&r, Action::Left));
    r.up(keys::LEFT);
    assert!(!held(&r, Action::Left));
    // A release lost again and the key pressed again soon (inside REPEAT_MS): that down is taken as a repeat, but
    // its up lets go all the same, so one press and release of the key mends it whenever it comes.
    r.down(keys::LEFT);
    r.advance(300);
    r.pass();
    r.down(keys::LEFT);
    assert!(held(&r, Action::Left));
    r.up(keys::LEFT);
    assert!(!held(&r, Action::Left), "the quick press's release mended the lost one");
    assert!(r.app.run.as_ref().unwrap().keys.is_empty());
    // An up of a key never seen down is nothing.
    let n = match &r.app.run.as_ref().unwrap().driver {
        Driver::Live(s) => s.replay().events.len(),
        Driver::Replay(_) => 0,
    };
    r.up(keys::RIGHT);
    let Driver::Live(s) = &r.app.run.as_ref().unwrap().driver else { unreachable!() };
    assert_eq!(s.replay().events.len(), n);
    // Soft drop on two keys (Down, and the pad's Down), both held into the pause.
    r.down(keys::DOWN);
    r.down(keys::PAD_DOWN);
    assert!(held(&r, Action::SoftDrop));
    assert_eq!(r.down(keys::F1), 1);
    r.pass();
    assert_eq!(r.screen(), "pause");
    assert!(!held(&r, Action::SoftDrop), "the pause let both go");
    // Their real releases reach the pause screen; Resume, and nothing is held.
    r.up(keys::DOWN);
    r.up(keys::PAD_DOWN);
    r.up(keys::F1);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "play");
    let Driver::Live(s) = &r.app.run.as_ref().unwrap().driver else { unreachable!() };
    assert!(s.view().status != game_play::session::Status::Finished);
    assert!(!held(&r, Action::SoftDrop));
    assert!(r.app.run.as_ref().unwrap().keys.is_empty());
}

/// A host that passed the system's auto repeat on as presses (the Kindle and the Supernote drop repeats; another
/// host might not) slid a held piece a column at each repeat, whatever DAS and ARR said: each down of a key already
/// down was taken as its lost release and a new press. Now a down that comes within REPEAT_MS of the key's last
/// one is a repeat and changes nothing, so DAS and ARR alone move a held piece.
#[test]
fn a_hosts_auto_repeat_moves_a_piece_no_more_than_das_and_arr_do() {
    use crate::screens::play::REPEAT_MS;
    const _: () = assert!(REPEAT_MS >= 1_000);
    let mut r = Rig::new(1860, 2480);
    // (the slowest handling: a press held 450 ms is one column)
    r.app.save.settings.set(SettingId::Das, 500);
    r.app.save.settings.set(SettingId::Arr, 200);
    from_title_to_play(&mut r);
    r.advance(1_200);
    r.pass();
    let x = |r: &Rig| match &r.app.run.as_ref().unwrap().driver {
        Driver::Live(s) => s.view().active.map(|a| a.x),
        Driver::Replay(_) => None,
    };
    let events = |r: &Rig| match &r.app.run.as_ref().unwrap().driver {
        Driver::Live(s) => s.replay().events.len(),
        Driver::Replay(_) => 0,
    };
    let (x0, n) = (x(&r).unwrap(), events(&r));
    // Left held 450 ms; the system repeats it from 250 ms, every 33 ms (a fast desktop setting).
    r.down(keys::LEFT);
    r.advance(250);
    for _ in 0..6 {
        r.down(keys::LEFT);
        r.advance(33);
    }
    r.pass();
    r.up(keys::LEFT);
    assert_eq!(x(&r), Some(x0 - 1), "one column: DAS 500 was never reached");
    assert_eq!(events(&r), n + 2, "the session heard one press and one release");
    // Held past DAS with repeats all along: the moves are DAS's and ARR's (one, then one every 200 ms).
    r.advance(100);
    let x1 = x(&r).unwrap();
    r.down(keys::RIGHT);
    for _ in 0..21 {
        r.advance(33);
        r.down(keys::RIGHT);
    }
    r.pass();
    r.up(keys::RIGHT);
    // (693 ms held: the press, the charge at 500 ms; 1 + 1 columns)
    assert_eq!(x(&r), Some(x1 + 2));
}

/// The Kindle reads keys between passes, and a pass there takes about 50 ms: a quick tap's release comes a pass
/// late. Read right after a call longer than the wait since, a release is played at the session's time, so the tap
/// is not a hold (owner's report, 2026-12-17: double and triple taps shifted as holds with DAS 80 and 100).
#[test]
fn a_tap_read_late_after_a_long_pass_is_not_a_hold() {
    let x = |r: &Rig| match &r.app.run.as_ref().unwrap().driver {
        Driver::Live(s) => s.view().active.map(|a| a.x),
        Driver::Replay(_) => None,
    };
    // A pass that took `ms` (RecHost's clock stands still in a call, the Kindle's does not).
    let slow_pass = |r: &mut Rig, ms: u32| {
        r.pass();
        let start = r.h.clock as u32;
        r.app.last_call = Some((start, start + ms));
        r.advance(ms as i64);
    };
    let mut r = Rig::new(1860, 2480);
    r.app.save.settings.set(SettingId::Das, 80);
    r.app.save.settings.set(SettingId::Arr, 10);
    from_title_to_play(&mut r);
    r.advance(1_200);
    r.pass();
    let x0 = x(&r).unwrap();
    // Three taps, each press's pass 100 ms long and the release read 6 ms after it: three columns, no auto shift.
    for i in 1..=3 {
        r.down(keys::LEFT);
        r.advance(2);
        slow_pass(&mut r, 100);
        r.advance(6);
        r.up(keys::LEFT);
        assert_eq!(x(&r), Some(x0 - i), "tap {i} moved one column");
        r.advance(20);
    }
    // The same taps read at once, after the host waited longer than the pass took: their time is theirs.
    r.advance(500);
    r.pass();
    let x1 = x(&r).unwrap();
    r.down(keys::RIGHT);
    r.advance(2);
    slow_pass(&mut r, 30);
    r.advance(68);
    r.up(keys::RIGHT);
    assert!(x(&r).unwrap() > x1 + 1, "held 100 ms, read at once: DAS 80 charged");
}

/// A key the host timed (KEY's c, Grimoire 2.5.0) is played at its own time, however late it was read: a tap read
/// after a long wait is a tap, and a press read late counts its hold from when it went down. A time older than the
/// clock's longest gap is not the app's clock, and the time the key was read is taken (owner's report, 2026-12-17:
/// a sequence of inputs must come out the same however the host was busy).
#[test]
fn a_key_the_host_timed_is_played_at_its_own_time() {
    let x = |r: &Rig| match &r.app.run.as_ref().unwrap().driver {
        Driver::Live(s) => s.view().active.map(|a| a.x),
        Driver::Replay(_) => None,
    };
    let mut r = Rig::new(1860, 2480);
    r.app.save.settings.set(SettingId::Das, 80);
    r.app.save.settings.set(SettingId::Arr, 10);
    from_title_to_play(&mut r);
    r.advance(1_200);
    r.pass();
    let x0 = x(&r).unwrap();
    // A 40 ms tap whose release was read 100 ms after its press, at once after a short call: by its read time a
    // hold past DAS 80 (release_time keeps a key read at once), by its own a tap.
    let t0 = r.h.clock;
    r.key_at(keys::LEFT, true, t0);
    r.advance(2);
    r.pass();
    let start = r.h.clock as u32;
    r.app.last_call = Some((start, start + 30));
    r.advance(98);
    r.key_at(keys::LEFT, false, t0 + 40);
    assert_eq!(x(&r), Some(x0 - 1), "a 40 ms tap: one column");
    // A press read 50 ms late, let go 90 ms after it went down: a hold past DAS 80, though read 40 ms apart.
    r.advance(500);
    r.pass();
    let x1 = x(&r).unwrap();
    let t1 = r.h.clock;
    r.advance(50);
    r.key_at(keys::RIGHT, true, t1);
    r.advance(40);
    r.key_at(keys::RIGHT, false, t1 + 90);
    assert!(x(&r).unwrap() > x1 + 1, "held 90 ms by its own times: DAS 80 charged");
    // A time from another clock (older than the gap): the key's read time, a 30 ms tap.
    r.advance(500);
    r.pass();
    let x2 = x(&r).unwrap();
    r.key_at(keys::LEFT, true, r.h.clock - 10_000);
    r.advance(30);
    r.key_at(keys::LEFT, false, r.h.clock - 10_000);
    assert_eq!(x(&r), Some(x2 - 1), "a stale time is not taken");
}

/// A direction already charged when its release is read late was held, and seen held: its auto shifts run on to
/// the release as read, as a key read at once does.
#[test]
fn a_charged_direction_read_late_runs_to_its_release() {
    let x = |r: &Rig| match &r.app.run.as_ref().unwrap().driver {
        Driver::Live(s) => s.view().active.map(|a| a.x),
        Driver::Replay(_) => None,
    };
    let mut r = Rig::new(1860, 2480);
    r.app.save.settings.set(SettingId::Das, 80);
    r.app.save.settings.set(SettingId::Arr, 50);
    from_title_to_play(&mut r);
    r.advance(1_200);
    r.pass();
    let x0 = x(&r).unwrap();
    r.down(keys::RIGHT);
    // (a pass at 100 ms: the press's column, the charge's at 80)
    r.advance(100);
    r.pass();
    assert_eq!(x(&r), Some(x0 + 2));
    let start = r.h.clock as u32;
    r.app.last_call = Some((start, start + 60));
    r.advance(65);
    r.up(keys::RIGHT);
    // (released at 165: ARR 50's column at 130 too)
    assert_eq!(x(&r), Some(x0 + 3));
}

#[test]
fn restart_waits_for_its_hold() {
    let mut r = Rig::new(1860, 2480);
    from_title_to_play(&mut r);
    r.advance(1_200);
    r.pass();
    let seed = |r: &Rig| r.app.run.as_ref().unwrap().session().start().seed;
    let first = seed(&r);
    // A short press: no restart.
    assert_eq!(r.down(19), 0);
    r.advance(200);
    r.pass();
    assert_eq!(r.up(19), 0);
    r.advance(300);
    r.pass();
    assert_eq!(seed(&r), first);
    // Held 0.4 s: a new run.
    assert_eq!(r.down(19), 0);
    r.advance(300);
    r.pass();
    assert_eq!(seed(&r), first);
    r.advance(100);
    r.pass();
    assert_ne!(seed(&r), first, "held past 0.4 s restarts");
    let mode = r.app.run.as_ref().unwrap().session().start().mode;
    assert_eq!(r.app.save.lifetime.games[mode as usize], 1, "the run restarted counts as played");
    r.up(19);
    // With the hold off, the press restarts at once.
    r.app.save.settings.set(SettingId::RestartHold, 0);
    let next = r.app.run.as_ref().unwrap().session().start().clone();
    let mut start = next.clone();
    start.settings.set(SettingId::RestartHold, 0);
    r.app.run = Some(Run::new(Driver::Live(Box::new(Session::new(start))), r.h.clock as u32, 0));
    r.pass();
    let before = seed(&r);
    assert_eq!(r.down(19), 1);
    assert_ne!(seed(&r), before);
}

#[test]
fn menus_ignore_releases_and_unbound_keys() {
    let mut r = Rig::new(1200, 900);
    r.focus_on(1);
    assert_eq!(r.up(keys::DOWN), 0);
    assert_eq!(r.app.focus(), 1);
    assert_eq!(r.down(400), 0);
    assert_eq!(r.down(keys::LEFT_SHIFT), 0);
    // (the controller moves menus too)
    assert_eq!(r.press(keys::PAD_DOWN), 1);
    assert_eq!(r.app.focus(), 2);
    assert_eq!(r.press(keys::PAD_SOUTH), 1);
    assert_eq!(r.screen(), "settings");
    assert_eq!(r.press(keys::PAD_EAST), 1);
    assert_eq!(r.screen(), "title");
    // Settings > Handling: Left and Right leave a field be (it is typed); they step a number, Page Up and Page Down
    // the big step.
    r.focus_on(2);
    r.menu(MenuKey::Act);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "settings-page");
    let das = r.app.save.settings.get(SettingId::Das);
    assert_eq!(r.menu(MenuKey::Right), 0);
    assert_eq!(r.menu(MenuKey::Left), 0);
    assert_eq!(r.app.save.settings.get(SettingId::Das), das);
    let sdf_label = settings::setting_label(r.app.lang, setting_def(SettingId::Sdf));
    let sdf = r.item(&sdf_label);
    r.focus_on(sdf);
    let before = r.app.save.settings.get(SettingId::Sdf);
    r.menu(MenuKey::Right);
    let one = r.app.save.settings.get(SettingId::Sdf);
    assert!(one > before);
    r.menu(MenuKey::PageDown);
    assert!(r.app.save.settings.get(SettingId::Sdf) > one);
    r.menu(MenuKey::PageUp);
    r.menu(MenuKey::Left);
    assert_eq!(r.app.save.settings.get(SettingId::Sdf), before);
}

#[test]
fn a_capture_clears_with_its_own_key_moves_a_key_and_times_out() {
    let mut r = Rig::new(1860, 2480);
    r.app.go(Screen::Controls);
    r.pass();
    // Rotate left's first slot (Z): Z again clears it.
    r.focus_on(PlayAction::RotateCcw as usize);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "capture");
    r.press(44);
    assert_eq!(r.app.save.settings.bindings.slots[PlayAction::RotateCcw as usize][0], 0);
    // Space onto Hold's second slot: it leaves Hard drop, with a toast.
    r.focus_on(PlayAction::Hold as usize);
    r.menu(MenuKey::Right);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "capture");
    r.press(keys::SPACE);
    assert_eq!(r.app.save.settings.bindings.lookup(keys::SPACE), Some(PlayAction::Hold));
    assert_eq!(r.app.save.settings.bindings.slots[PlayAction::HardDrop as usize][0], 0);
    assert_eq!(r.h.toasts.len(), 1);
    // Six seconds without a key: back, nothing changed.
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "capture");
    assert!(r.h.redraw.is_some_and(|ms| ms <= 6_000));
    let b = r.app.save.settings.bindings.clone();
    r.advance(6_000);
    r.pass();
    assert_eq!(r.screen(), "controls");
    assert_eq!(r.app.save.settings.bindings, b);
    // Reset puts the defaults back; leaving writes the save.
    let reset = PlayAction::COUNT + 1;
    r.focus_on(reset);
    r.menu(MenuKey::Act);
    assert_eq!(r.app.save.settings.bindings, game_play::settings::Bindings::defaults());
    let sets = r.h.state_sets;
    r.menu(MenuKey::Back);
    assert_eq!(r.h.state_sets, sets + 1);
}

/// A live run asks for a pass a frame on in every pass (100 ms, or the pace when it is shorter) and sends one zone at
/// a time, each at its pace, on a host whose floor for asked-for passes is 50 (metric `REDRAW_MIN` answers 50) and
/// on an older one (it answers -1: its floor is 100, so a pace of 50 is a pace of 100 there).
#[test]
fn play_asks_for_passes_and_sends_one_zone_at_its_pace() {
    for answer in [50, -1] {
        for pace in [50u32, 73, 100, 137, 200, 400] {
            let mut r = Rig::new(1860, 2480);
            r.h.redraw_min = answer;
            r.app.save.settings.set(SettingId::Pace, pace);
            // (what the run keeps: the pace held to the host's floor, and a frame of 100 or that pace)
            let kept = pacer::effective_pace(pace, pacer::host_floor(answer));
            let frame = pacer::frame_ms(kept) as i32;
            assert_eq!(frame, if answer == 50 { pace.min(100) as i32 } else { 100 });
            from_title_to_play(&mut r);
            assert_eq!(r.status_field("sent"), "all", "the first pass draws everything");
            assert_eq!(r.h.redraw, Some(play::SETTLE_MS), "after a whole pass, the next waits for its refresh");
            let mut last: std::collections::BTreeMap<String, i64> = Default::default();
            let mut sends = 0;
            for k in 0..200 {
                // (the next pass comes when the last asked for it, as the host brings it)
                let asked = r.h.redraw.unwrap();
                r.advance(asked as i64);
                if k % 7 == 3 {
                    r.down(keys::LEFT);
                    r.up(keys::LEFT);
                }
                r.pass();
                let sent = r.status_field("sent");
                let want = if sent == "all" { play::SETTLE_MS } else { frame };
                assert_eq!(r.h.redraw, Some(want), "a live run asks for its next pass (host {answer}, pace {pace})");
                // (and asks before it paints: nothing drawn yet, a small part of the pass's fuel spent; 8.5 rule 1)
                let (drawn, fuel) = r.h.redraw_asked.unwrap();
                assert_eq!(drawn, 0, "the request comes before the first drawing command");
                assert!(fuel * 10 < r.h.fuel, "asked after {fuel} of {} fuel", r.h.fuel);
                assert_eq!(r.status_field("gap"), asked.to_string());
                assert!(["all", "board", "notice", "next", "hold", "stats", "pulse", "still"].contains(&sent.as_str()));
                if !["pulse", "still", "all"].contains(&sent.as_str()) {
                    sends += 1;
                    if let Some(&at) = last.get(&sent) {
                        assert!(r.h.clock - at >= kept as i64, "{sent} sent again within {kept} ms (pace {pace})");
                    }
                    last.insert(sent, r.h.clock);
                }
            }
            assert!(sends > 0, "the clock in the stats changes and is sent");
        }
    }
}

/// A computer's screen (metric `REDRAW_MIN` answers under 50: its refresh, 8 ms at 120 Hz, 16 at 60): a live run
/// asks for its next pass at that floor whatever Screen pace says, and each pass sends every zone that changed
/// (`every`), nothing settling after the first and no mark pulsing. A menu after play draws its grays at once
/// (nothing on such a screen is refreshed fast). (Screen clean rests nothing: bot.rs.)
#[test]
fn a_computer_screen_plays_at_its_refresh_and_sends_every_change() {
    for answer in [8, 16] {
        for pace in [50u32, 200, 400] {
            let mut r = Rig::new(1860, 2480);
            r.h.redraw_min = answer;
            r.app.save.settings.set(SettingId::Pace, pace);
            from_title_to_play(&mut r);
            assert_eq!(r.status_field("sent"), "every", "the first pass draws everything");
            assert_eq!(r.h.redraw, Some(answer), "and asks for the next at the floor, no settle (pace {pace})");
            let mut moved = 0;
            for k in 0..400 {
                let asked = r.h.redraw.unwrap();
                assert_eq!(asked, answer, "a live run asks for its next pass at the floor (pace {pace})");
                r.advance(asked as i64);
                // (a tap one way, then the other, while playing: each moves the piece, and the pass after it sends
                // the move)
                let playing = r.status_field("phase") == "playing";
                let tap = playing && (k % 10 == 2 || k % 10 == 7);
                if tap {
                    let key = if k % 10 == 2 { keys::LEFT } else { keys::RIGHT };
                    r.down(key);
                    r.up(key);
                }
                r.pass();
                let sent = r.status_field("sent");
                assert!(["every", "still"].contains(&sent.as_str()), "{sent} (pace {pace})");
                if tap {
                    assert_eq!(sent, "every", "the pass after a tap sends its move (pace {pace}, pass {k})");
                    moved += 1;
                }
            }
            assert!(moved >= 50, "{moved} taps while playing");
            // (no mark pulses: an instant screen has no flash to avoid)
            assert_eq!(r.app.run.as_ref().unwrap().pacer.marks, 0);
            // A menu after play draws every gray and asks for no pass to add them.
            r.press(keys::ESC);
            assert_eq!(r.screen(), "pause");
            r.h.redraw = None;
            r.menu(MenuKey::Back);
            r.advance(100);
            r.pass();
            assert!(!r.app.chained);
            assert_eq!(r.app.fast_at, None, "nothing on a computer's screen is refreshed fast");
        }
    }
}

/// A pass `host_loop` brought: when, its status line, the request it made and what it drew, and whether a key
/// was read at that moment and owed it.
#[derive(Clone, Debug, PartialEq)]
struct Pass {
    at: i64,
    status: String,
    asked: Option<i32>,
    commands: Vec<Cmd>,
    keyed: bool,
}

/// Grimoire's loop with an app open, as host-sim models it (DESIGN.md 2.5, 9): with no input it wakes 30 ms after
/// an iteration ends, and a key is read at once; the tick follows either. It draws a pass when a key owed one or
/// the request standing is due, one pass answering both. One request stands, the soonest, held to the host's
/// floor (`RecHost`); a pass takes no time here, and the panel holds nothing back. Plays `keys` (ms from now, code,
/// down) for `ms`.
fn host_loop(r: &mut Rig, ms: i64, keys: &[(i64, u16, bool)]) -> Vec<Pass> {
    host_loop_with(r, ms, keys, |_| {})
}

/// `host_loop`, with a look (`see`) at the game after each pass.
fn host_loop_with(r: &mut Rig, ms: i64, keys: &[(i64, u16, bool)], mut see: impl FnMut(&Rig)) -> Vec<Pass> {
    const POLL_MS: i64 = 30;
    let start = r.h.clock;
    let mut due = r.h.redraw.map(|a| start + a as i64);
    let mut wake = start + POLL_MS;
    let mut keys = keys.iter().peekable();
    let mut out = Vec::new();
    while wake <= start + ms {
        let mut owed = false;
        match keys.peek() {
            Some(&&(at, code, down)) if start + at <= wake => {
                keys.next();
                r.h.clock = start + at;
                owed = if down { r.down(code) } else { r.up(code) } != 0;
            }
            _ => r.h.clock = wake,
        }
        let now = r.h.clock;
        let answers = due.is_some_and(|d| d <= now);
        if owed || answers {
            r.pass();
            let asked = r.h.redraw.map(|a| now + a as i64);
            // (the request this pass answers goes; one not yet due stands, unless this pass asked for a sooner one)
            due = if answers { asked } else { [due, asked].into_iter().flatten().min() };
            let status = r.h.status_line.clone();
            out.push(Pass { at: now, status, asked: r.h.redraw, commands: r.h.commands.clone(), keyed: owed });
            see(r);
        }
        wake = now + POLL_MS;
    }
    out
}

/// What each pass sent, from its status line.
fn sent_of(status: &str) -> &str {
    status.split(' ').find_map(|f| f.strip_prefix("sent=")).unwrap_or("")
}

/// Pace 50 on a host whose floor is 50: the run asks for a pass 50 ms on and the loop's 30 ms wake brings it at the
/// first wake after, 60 ms on, so every pass comes well within the 150 ms that keeps the refreshes fast; no zone
/// goes again within 50 ms, and a held soft drop sends the board in passes 60 ms apart. Pace 100 on the same host
/// keeps its frame of 100: passes 120 ms apart, the board at most every 120 ms.
#[test]
fn pace_50_on_a_host_whose_floor_is_50_brings_a_pass_every_60_ms() {
    for (pace, gap) in [(50u32, 60i64), (100, 120)] {
        let mut r = Rig::new(1920, 2560);
        r.h.redraw_min = 50;
        r.app.save.settings.set(SettingId::Pace, pace);
        from_title_to_play(&mut r);
        // (past the countdown and the settle, the soft drop held 2 s and let go)
        let keys = [(1_500, keys::DOWN, true), (3_500, keys::DOWN, false)];
        let key_at: Vec<i64> = keys.iter().map(|k| r.h.clock + k.0).collect();
        let passes = host_loop(&mut r, 5_000, &keys);
        let live: Vec<&Pass> = passes.iter().skip_while(|p| !p.status.contains("phase=playing")).skip(1).collect();
        assert!(live.len() >= 3_000 / gap as usize, "pace {pace}: {} passes", live.len());
        let mut beats = 0;
        for w in live.windows(2) {
            let (a, b) = (w[0].at, w[1].at);
            assert_eq!(w[0].asked, Some(pacer::frame_ms(pace) as i32), "pace {pace}: the request at {a}");
            assert!(b - a < 150, "pace {pace}: a pass at {b} after one at {a}");
            // (with no key read between them, a pass comes at the first wake after the frame it asked for)
            if !key_at.iter().any(|&k| (a..=b).contains(&k)) {
                assert_eq!(b - a, gap, "pace {pace}: a pass at {b} after one at {a}");
                beats += 1;
            }
        }
        assert!(beats >= 2_500 / gap as usize, "pace {pace}: {beats}");
        let mut last: std::collections::BTreeMap<&str, i64> = Default::default();
        let mut board_gaps = Vec::new();
        for p in &live {
            let sent = sent_of(&p.status);
            if ["pulse", "still", "all", "piece"].contains(&sent) {
                continue;
            }
            if let Some(&at) = last.get(sent) {
                assert!(p.at - at >= pace as i64, "pace {pace}: {sent} at {} after {at}", p.at);
                if sent == "board" {
                    board_gaps.push(p.at - at);
                }
            }
            last.insert(sent, p.at);
        }
        // (while the piece dropped the board went in passes one after the other: at 50, 60 ms apart)
        assert!(board_gaps.iter().filter(|&&g| g == gap).count() >= 5, "pace {pace}: {board_gaps:?}");
    }
}

/// Screen pace 50 on a host that holds requests to 100 (one whose metric `REDRAW_MIN` answers 100, an older one
/// that answers -1, and ones whose answers are out of 4..=100) is pace 100: pass for pass the same moments, the
/// same requests, the same plans and the same drawing, whether the host draws a key's pass at once or not.
#[test]
fn pace_50_plays_as_100_on_a_host_whose_floor_is_100() {
    // (taps and holds, some a few ms after a pass: a key's pass and the asked-for pass after it closer than a frame)
    let keys: Vec<(i64, u16, bool)> = [
        (1_210, keys::LEFT),
        (1_390, keys::UP),
        (1_455, keys::RIGHT),
        (1_640, keys::SPACE),
        (1_700, keys::LEFT),
        (1_725, keys::LEFT),
        (2_015, keys::UP),
        (2_380, keys::SPACE),
        (2_430, keys::RIGHT),
        (2_445, keys::RIGHT),
        (2_910, keys::SPACE),
        (3_333, keys::LEFT),
        (3_350, keys::SPACE),
    ]
    .iter()
    .flat_map(|&(at, code)| [(at, code, true), (at + 40, code, false)])
    .chain([
        (3_600, keys::RIGHT, true),
        (4_300, keys::RIGHT, false),
        (4_500, keys::DOWN, true),
        (5_400, keys::DOWN, false),
    ])
    .collect();
    let mut keys = keys;
    keys.sort_by_key(|k| k.0);
    for answer in [100, -1, 0, 3, 101] {
        for keys_fast in [-1, 1] {
            let run = |pace: u32| {
                let mut r = Rig::new(1920, 2560);
                r.h.redraw_min = answer;
                r.h.keys_fast = keys_fast;
                r.app.save.settings.set(SettingId::Pace, pace);
                from_title_to_play(&mut r);
                host_loop(&mut r, 6_000, &keys)
            };
            let (at_50, at_100) = (run(50), run(100));
            assert!(at_50.len() > 40);
            for (k, (a, b)) in at_50.iter().zip(&at_100).enumerate() {
                assert_eq!(a, b, "host {answer}, keys fast {keys_fast}: pass {k}");
            }
            assert_eq!(at_50.len(), at_100.len());
            // (asked-for passes a frame of 100 on, as at 100: none sooner than 100 ms after the one before)
            let asked: Vec<&Pass> = at_50.iter().filter(|p| !p.keyed).collect();
            assert!(asked.windows(2).all(|w| w[1].at - w[0].at >= 100), "host {answer}");
            assert!(at_50.iter().all(|p| p.asked.is_none_or(|a| a >= 100)), "host {answer}");
            // (the runs drew the piece at a key and held a pass that came sooner than a frame after it)
            let sent: Vec<&str> = at_50.iter().map(|p| sent_of(&p.status)).collect();
            assert!(sent.contains(&"board") && sent.contains(&"pulse"));
            if keys_fast == 1 {
                assert!(sent.contains(&"piece") && sent.contains(&"still"), "{sent:?}");
            }
        }
    }
}

/// Taps, turns, drops, and two holds past DAS (each way), from a run's first pass on: (ms, code, down), in order.
fn a_few_pieces() -> Vec<(i64, u16, bool)> {
    let tap = |at: i64, code: u16| [(at, code, true), (at + 40, code, false)];
    let hold = |at: i64, code: u16, ms: i64| [(at, code, true), (at + ms, code, false)];
    let mut keys: Vec<(i64, u16, bool)> = [
        tap(1_510, keys::LEFT),
        tap(1_690, keys::UP),
        hold(1_830, keys::LEFT, 330),
        tap(2_300, keys::SPACE),
        hold(2_470, keys::RIGHT, 300),
        tap(2_900, keys::SPACE),
        tap(3_010, keys::RIGHT),
        tap(3_120, keys::RIGHT),
        hold(3_300, keys::DOWN, 500),
        tap(3_950, keys::SPACE),
    ]
    .concat();
    keys.sort_by_key(|k| k.0);
    keys
}

/// What each pass of a new run of the first mode sent through `a_few_pieces` and after, a letter each: (a)ll,
/// (b)oard, (p)iece, (n)otice, ne(x)t, (h)old, (s)tats, p(u)lse, and `.` for nothing.
fn sent_letters(r: &mut Rig) -> String {
    from_title_to_play(r);
    let first = r.status_field("sent");
    let passes = host_loop(r, 5_500, &a_few_pieces());
    std::iter::once(first.as_str())
        .chain(passes.iter().map(|p| sent_of(&p.status)))
        .map(|s| match s {
            "still" => '.',
            "next" => 'x',
            "pulse" => 'u',
            s => s.chars().next().unwrap_or('?'),
        })
        .collect()
}

/// A host whose metric HOLDS_CLEAN answers no is played to as 0.3.13 played to it, pass for pass: these are the passes
/// 0.3.13 sent there, by whether the host draws a key's pass fast and by Screen pace.
#[test]
fn a_host_that_does_not_hold_the_clean_gets_the_passes_it_always_got() {
    for (keys_fast, pace, want) in [
        (-1, 200, "auuuuuubxuuubububsubxbsubxbsbsbsbxbsususubsusu"),
        (-1, 100, "auuuuuubxuuubbubbsubbbxsbbbxbbbbbbsxsssssbssss"),
        (1, 200, "auuuuuubxuuupup.up.bsupxp.sbsp.p.p.xbsbsbp.xsususubsusu"),
        (1, 100, "auuuuuubxuuupup.up.bsupxp.bssp.p.p.xbbbbbp.sxsssssbssss"),
    ] {
        for holds in [-1, 0] {
            let mut r = Rig::new(1860, 2480);
            r.h.keys_fast = keys_fast;
            r.h.holds_clean = holds;
            r.app.save.settings.set(SettingId::Pace, pace);
            assert_eq!(sent_letters(&mut r), want, "keys fast {keys_fast}, pace {pace}, answer {holds}");
        }
    }
}

/// A Grimoire that holds the clean while the app's next pass is due (metric HOLDS_CLEAN answers 1, as one that draws a
/// key's pass fast): two marks start the chain, and then nothing pulses while the passes come, however long nothing
/// changes. The passes that send something are the others' own.
#[test]
fn on_a_host_that_holds_the_clean_marks_only_start_the_chain() {
    for pace in [100, 200] {
        let rig = |holds: i32| {
            let mut r = Rig::new(1860, 2480);
            r.h.keys_fast = 1;
            r.h.holds_clean = holds;
            r.app.save.settings.set(SettingId::Pace, pace);
            r
        };
        let (was, now) = (sent_letters(&mut rig(-1)), sent_letters(&mut rig(1)));
        // (the whole screen, a settle, and the countdown's first two asked-for passes)
        assert!(now.starts_with("auu"), "{now}");
        assert_eq!(now.matches('u').count(), 2, "{now}");
        assert!(was.matches('u').count() > 10, "{was}");
        // Ten seconds on with no key: still the two.
        let mut r = rig(1);
        r.app.save.settings.set(SettingId::ShowTime, 0);
        sent_letters(&mut r);
        let marks = r.app.run.as_ref().unwrap().pacer.marks;
        let passes = host_loop(&mut r, 10_000, &[]);
        assert!(passes.len() > 80 && passes.iter().all(|p| p.asked == Some(100)), "the run asks as it always did");
        assert_eq!(r.app.run.as_ref().unwrap().pacer.marks, marks);
        // A pause cleans the screen; the resumed run starts its chain again.
        r.press(keys::F1);
        r.pass();
        r.advance(1_000);
        r.press(keys::F1);
        assert_eq!(r.status_field("sent"), "all");
        let sent: Vec<String> = host_loop(&mut r, 3_000, &[]).iter().map(|p| sent_of(&p.status).to_string()).collect();
        assert_eq!(sent[0], "pulse", "{sent:?}");
        assert!(sent.iter().filter(|s| *s == "pulse").count() <= 2, "{sent:?}");
    }
}

/// A direction held past DAS slides the piece, and no key brings the pass that shows it. At a Screen pace above a frame
/// on a host that holds the clean, that pass sends the board at once, as a key's does; where the host's floor allows it,
/// it comes as the direction charges. At pace 100, or on any other host, the slide waits its turn as it always did.
/// (How late it may be: a frame and the loop's wake, or a floor of 50 and the wake.)
#[test]
fn a_slide_is_shown_at_once_at_a_pace_above_a_frame_on_a_host_that_holds_the_clean() {
    let das = i64::from(game_play::settings::Settings::defaults().get(SettingId::Das));
    for (holds, pace, floor, late) in [
        (1, 200, -1, Some(120)),
        (1, 200, 50, Some(80)),
        (1, 150, -1, Some(120)),
        (1, 100, -1, None),
        (1, 100, 50, None),
        (1, 50, 50, None),
        (-1, 200, -1, None),
        (0, 200, 50, None),
    ] {
        let case = format!("answer {holds}, pace {pace}, floor {floor}");
        let mut r = Rig::new(1860, 2480);
        r.h.keys_fast = 1;
        r.h.holds_clean = holds;
        r.h.redraw_min = floor;
        r.app.save.settings.set(SettingId::Pace, pace);
        from_title_to_play(&mut r);
        let start = r.h.clock;
        // (the two holds of `a_few_pieces`)
        let charges = [1_830 + das, 2_470 + das].map(|at| start + at);
        let passes = host_loop(&mut r, 5_500, &a_few_pieces());
        let slides: Vec<i64> =
            passes.iter().filter(|p| !p.keyed && sent_of(&p.status) == "piece").map(|p| p.at).collect();
        let Some(late) = late else {
            assert_eq!(slides, [] as [i64; 0], "{case}");
            continue;
        };
        assert_eq!(slides.len(), 2, "{case}: {slides:?}, charged at {charges:?}");
        for (at, charge) in slides.iter().zip(charges) {
            let first = passes.iter().map(|p| p.at).find(|&t| t >= charge).unwrap();
            assert_eq!(*at, first, "{case}: the first pass from {charge} on");
            assert!(at - charge <= late, "{case}: {} ms after the charge", at - charge);
        }
    }
}

/// Left held from a still board, then a drop with it held on: when a pass has shown the first piece at the wall, and when
/// the next one, at every part of a frame's wait. With an ARR over 0 a slide takes some passes, and a host that holds the
/// clean shows its end no later than any other.
#[test]
fn a_slide_with_an_arr_is_not_shown_at_the_wall_later() {
    const DROP: i64 = 1_200;
    // (ms from the press, and from the drop, to the pass that sends the board with the piece at the wall)
    let at_wall = |holds: i32, pace: u32, floor: i32, arr: u32, entry: u32, phase: i64| {
        let mut r = Rig::new(1860, 2480);
        r.h.keys_fast = 1;
        r.h.holds_clean = holds;
        r.h.redraw_min = floor;
        for (id, v) in [(SettingId::Pace, pace), (SettingId::Arr, arr), (SettingId::EntryDelay, entry)] {
            r.app.save.settings.set(id, v);
        }
        from_title_to_play(&mut r);
        host_loop(&mut r, 1_700 + phase, &[]);
        let start = r.h.clock;
        let keys = [(0, keys::LEFT, true), (DROP, keys::SPACE, true), (DROP + 40, keys::SPACE, false)];
        let mut at = [None; 2];
        host_loop_with(&mut r, 3_000, &keys, |r| {
            let run = r.app.run.as_ref().unwrap();
            let piece = run.session().view().hud.pieces as usize;
            if piece < 2 && at[piece].is_none() && run.slid == Some(0) {
                at[piece] = Some(r.h.clock - start - piece as i64 * DROP);
            }
        });
        at.map(|t| t.expect("shown at the wall"))
    };
    let mut sooner = 0;
    for (pace, floor) in [(150, -1), (200, -1), (200, 50)] {
        for (arr, entry) in [(0, 0), (10, 0), (17, 0), (33, 0), (50, 0), (17, 200), (33, 500)] {
            for phase in (0..120).step_by(15) {
                let (was, is) =
                    (at_wall(-1, pace, floor, arr, entry, phase), at_wall(1, pace, floor, arr, entry, phase));
                let case = format!("pace {pace}, floor {floor}, ARR {arr}, entry {entry}, phase {phase}");
                assert!(is[0] <= was[0] && is[1] <= was[1], "{case}: {was:?} -> {is:?} ms");
                sooner += usize::from(is[0] < was[0]);
            }
        }
    }
    assert!(sooner > 40, "{sooner}");
}

/// A direction pressed while a whole-screen refresh settles does not bring a pass into it, its slide due or not.
#[test]
fn a_slide_waits_for_the_whole_refresh_to_settle() {
    let mut r = Rig::new(1860, 2480);
    r.h.keys_fast = 1;
    r.h.holds_clean = 1;
    r.h.redraw_min = 50;
    from_title_to_play(&mut r);
    host_loop(&mut r, 2_000, &[]);
    r.press(keys::F1);
    r.pass();
    r.advance(1_000);
    r.press(keys::F1);
    assert_eq!(r.status_field("sent"), "all");
    let start = r.h.clock;
    let passes = host_loop(&mut r, 1_000, &[(20, keys::LEFT, true), (900, keys::LEFT, false)]);
    let own: Vec<&Pass> = passes.iter().filter(|p| !p.keyed).collect();
    assert!(own[0].at - start >= 300, "{} ms after the whole refresh", own[0].at - start);
    assert!(own.iter().any(|p| sent_of(&p.status) == "piece" && p.at - start < 700), "the slide goes after it");
}

/// "Keep the board fast" off lets the host clean where nothing changes. A host that holds the clean while passes come
/// would never: the run asks once, after two frames without a change, for a pass past the host's pause of 150 ms, and
/// goes on as before.
#[test]
fn with_keep_the_board_fast_off_a_host_that_holds_the_clean_is_let_clean() {
    for (holds, pulse, waits) in [(1, 0, true), (1, 1, false), (-1, 0, false)] {
        let mut r = Rig::new(1860, 2480);
        r.h.keys_fast = 1;
        r.h.holds_clean = holds;
        r.app.save.settings.set(SettingId::Pulse, pulse);
        r.app.save.settings.set(SettingId::ShowTime, 0);
        from_title_to_play(&mut r);
        let passes = host_loop(&mut r, 5_500, &a_few_pieces());
        let long: Vec<usize> =
            (0..passes.len()).filter(|&k| passes[k].asked == Some(pacer::LET_CLEAN_MS as i32)).collect();
        assert_eq!(!long.is_empty(), waits, "holds {holds}, pulse {pulse}: {long:?}");
        for k in long {
            // (nothing changed in the pass before, and the next one comes past the pause)
            assert_eq!(sent_of(&passes[k - 1].status), "still", "{k}");
            let Some(next) = passes.get(k + 1) else { continue };
            assert!(next.keyed || next.at - passes[k].at >= i64::from(pacer::LET_CLEAN_MS), "{k}");
            assert_eq!(next.asked, Some(100), "once");
        }
    }
}

/// A key whose pass comes into that wait is refreshed fast and leaves the clean owed: the run asks again when nothing
/// changes any more. Without one it asks once: a fall now and then is refreshed at full depth and owes nothing.
#[test]
fn a_key_in_the_wait_for_the_clean_brings_another_wait() {
    // When the run asked for the wait, in ms after a drop, a key read at each of `at` besides.
    let waits = |at: &[i64]| -> Vec<i64> {
        let mut r = Rig::new(1860, 2480);
        r.h.keys_fast = 1;
        r.h.holds_clean = 1;
        for id in [SettingId::Pulse, SettingId::ShowTime, SettingId::ShowPps] {
            r.app.save.settings.set(id, 0);
        }
        from_title_to_play(&mut r);
        host_loop(&mut r, 2_000, &[]);
        let start = r.h.clock;
        let mut keys = vec![(0, keys::SPACE, true), (40, keys::SPACE, false)];
        keys.extend(at.iter().flat_map(|&t| [(t, keys::LEFT, true), (t + 40, keys::LEFT, false)]));
        let passes = host_loop(&mut r, 4_000, &keys);
        passes.iter().filter(|p| p.asked == Some(pacer::LET_CLEAN_MS as i32)).map(|p| p.at - start).collect()
    };
    let alone = waits(&[]);
    let [once] = alone[..] else { panic!("{alone:?}") };
    let with_key = waits(&[once + 60]);
    assert_eq!(with_key[0], once);
    assert!(with_key.len() == 2 && with_key[1] - once <= 60 + 360, "{once} {with_key:?}");
}

/// The wait that lets such a host clean makes nothing show late. What the game does by itself (a fall, a lock, a
/// piece's entry after its delay) has its pass within a frame and the loop's wake, whatever the entry delay and the
/// speed, as on a host that is asked for no such wait.
#[test]
fn with_keep_the_board_fast_off_nothing_waits_for_the_clean() {
    let (mut dues, mut waits) = (0, 0);
    for (holds, entry, level) in
        [(-1, 500, 1), (1, 0, 1), (1, 200, 3), (1, 300, 5), (1, 400, 1), (1, 500, 1), (1, 500, 7)]
    {
        for phase in (0..120).step_by(30) {
            let mut r = Rig::new(1860, 2480);
            r.h.keys_fast = 1;
            r.h.holds_clean = holds;
            for (id, v) in [
                (SettingId::Pulse, 0),
                (SettingId::ShowTime, 0),
                (SettingId::ShowPps, 0),
                (SettingId::EntryDelay, entry),
                (SettingId::VigiliaStartLevel, level),
            ] {
                r.app.save.settings.set(id, v);
            }
            from_title_to_play(&mut r);
            host_loop(&mut r, 1_500 + phase, &[]);
            let keys: Vec<(i64, u16, bool)> = (0..5)
                .flat_map(|k| [(k * 1_700, keys::UP), (k * 1_700 + 130, keys::UP), (k * 1_700 + 260, keys::SPACE)])
                .flat_map(|(at, code)| [(at, code, true), (at + 40, code, false)])
                .collect();
            // (when the game does its next thing, as of the pass before)
            let mut due = None;
            let passes = host_loop_with(&mut r, 8_500, &keys, |r| {
                let session = r.app.run.as_ref().unwrap().session();
                if let Some(at) = due.filter(|&at| at <= session.now()) {
                    let late = (session.now() - at) / game_core::MS;
                    assert!(late <= 120, "holds {holds}, entry {entry}, level {level}, phase {phase}: {late} ms late");
                    dues += 1;
                }
                due = session.next_deadline();
            });
            waits += passes.iter().filter(|p| p.asked == Some(pacer::LET_CLEAN_MS as i32)).count();
        }
    }
    assert!(dues > 300 && waits > 100, "{dues} {waits}");
}

#[test]
fn rests_ask_for_nothing_and_the_pause_screen_is_still() {
    let mut r = Rig::new(1860, 2480);
    from_title_to_play(&mut r);
    r.advance(100);
    r.pass();
    r.press(keys::F1);
    assert_eq!(r.screen(), "pause");
    r.pass();
    assert_eq!(r.h.redraw, None, "the pause asks for no pass, so the host cleans");
}

#[test]
fn the_save_is_never_written_while_a_run_is_live() {
    let mut r = Rig::new(1860, 2480);
    from_title_to_play(&mut r);
    let sets = r.h.state_sets;
    for k in 0..60 {
        r.advance(100);
        if k % 5 == 0 {
            r.down(keys::SPACE);
            r.up(keys::SPACE);
            r.down(keys::RIGHT);
            r.up(keys::RIGHT);
        }
        r.pass();
    }
    assert_eq!(r.h.state_sets, sets, "no state_set while the run is live");
    // The pause writes it (the run suspended).
    r.press(keys::F1);
    assert_eq!(r.h.state_sets, sets + 1);
    assert!(r.app.save.suspended.is_some());
    // Leaving: app_stop writes it again; Leave itself only closes.
    r.h.begin_call();
    r.app.stop(&mut r.h);
    assert_eq!(r.h.state_sets, sets + 2);
}

#[test]
fn stop_in_play_suspends_the_run() {
    let mut r = Rig::new(1860, 2480);
    from_title_to_play(&mut r);
    r.advance(500);
    r.pass();
    r.down(keys::LEFT);
    r.h.begin_call();
    r.app.stop(&mut r.h);
    assert!(r.app.save.suspended.is_some());
    assert_eq!(r.h.state_sets, 1);
    // A fresh app reads the save at its first call; the title offers Continue.
    let mut h2 = RecHost::new(1860, 2480);
    h2.state = r.h.state.clone();
    let mut app = App::new();
    h2.begin_call();
    app.draw(&mut h2, 1860, 2480);
    let _ = app;
}

#[test]
fn leave_closes_and_stop_writes() {
    let mut r = Rig::new(1860, 2480);
    r.focus_on(4);
    assert_eq!(r.menu(MenuKey::Act), 0);
    assert!(r.h.closed);
    assert_eq!(r.h.state_sets, 0);
    r.h.begin_call();
    r.app.stop(&mut r.h);
    assert_eq!(r.h.state_sets, 1);
}

/// A run's zones at their fullest: every cell a block (some garbage), the ghost, two clearing rows, the notice
/// with every line, six previews, hold, and twelve statistics.
fn worst_shots(rows: u8, stat_lines: usize) -> Shots {
    let mut s = Shots::default();
    s.board.rows = rows;
    for y in 0..rows as usize {
        for x in 0..10 {
            s.board.cells[y][x] = match (x + y) % 5 {
                0 => GARBAGE,
                1 => GHOST,
                _ => 1 + ((x + y) % 7) as u8,
            };
        }
    }
    s.board.clearing = 0b101;
    s.notice = NoticeShot { lines: 4, spin: 2, combo: 12, streak: 9, clean: true, serial: 1, shown: true, coach: None };
    s.next.pieces = [Some(Piece::I); PREVIEW_MAX];
    s.hold.enabled = true;
    s.hold.piece = Some(Piece::T);
    s.hold.available = true;
    for st in [
        Stat::TimeLeft,
        Stat::Rubble,
        Stat::Grade,
        Stat::Points,
        Stat::Falls,
        Stat::Time,
        Stat::Lines,
        Stat::Level,
        Stat::Score,
        Stat::Pps,
        Stat::Kpp,
        Stat::Apm,
    ] {
        s.stats.push(st, Num::clock_ms(3_599_999_000), stat_lines);
    }
    s
}

/// The heaviest play pass there is, at every body size and every well height, both inks, in every skin and grid.
#[test]
fn the_worst_play_pass_is_within_budget_everywhere() {
    let mut worst = (0usize, 0u64);
    for (w, h) in BODIES {
        for (skin, grid, ghost, invert) in [(3, 1, 1, false), (3, 2, 2, true), (2, 1, 0, false), (0, 2, 1, true)] {
            // (the height setting's choices, 22 and 24 rows, and 20 rows, an engine 6 replay's: 0.3.9 and 0.3.10)
            for (engine, choice, rows) in [(6u16, 0u32, 20u8), (7, 0, 22), (7, 1, 24)] {
                let mut settings = Settings::defaults();
                settings.set(SettingId::Skin, skin);
                settings.set(SettingId::Grid, grid);
                settings.set(SettingId::GhostStyle, ghost);
                settings.set(SettingId::Invert, invert as u32);
                settings.set(SettingId::Previews, 6);
                settings.set(SettingId::FieldHeight, choice);
                let start = Start { mode: ModeId::Catrina, variant: 0, seed: 7, settings, countdown: true };
                let session = Session::with_engine(start, engine);
                assert_eq!(session.view().visible_rows, rows);
                let mut run = Run::new(Driver::Live(Box::new(session)), 0, 0);
                let mut host = RecHost::new(w, h);
                host.begin_call();
                play::still(&mut run, &mut host, w, h);
                let fit = run.layout.map_or(0, |l| l.stat_lines());
                run.shown = worst_shots(rows, fit);
                run.shown.board.end = Some(EndWord::Over);
                host.begin_call();
                play::paint(&mut host, &run, "CATRINA", game_play::i18n::Lang::Es);
                let n = host.commands.len();
                assert_eq!(host.stopped, None);
                assert!(n < PLAY_COMMANDS, "{w}x{h} skin {skin}: {n} commands");
                assert!(host.fuel < PLAY_FUEL, "{w}x{h} skin {skin}: {} fuel", host.fuel);
                // (1-bit: the play screen draws black and white rectangles and the kit's text, nothing else)
                for c in &host.commands {
                    match c {
                        Cmd::FillRect { gray, x, y, w: cw, h: ch } => {
                            assert!(*gray == 0 || *gray == 255, "gray {gray}");
                            assert!(
                                *x >= 0 && *y >= 0 && x + cw <= w && y + ch <= h,
                                "{w}x{h} rows {rows} skin {skin}: {c:?} outside the body"
                            );
                        }
                        Cmd::OutlineRect { gray, .. } => assert!(*gray == 0 || *gray == 255),
                        Cmd::KitText { .. } => {}
                        other => panic!("play drew {other:?}"),
                    }
                }
                // (nothing but the pause mark itself is drawn on the pause mark)
                let pm = run.layout.unwrap().pause;
                for c in &host.commands {
                    let r = match c {
                        Cmd::FillRect { x, y, w, h, .. } | Cmd::OutlineRect { x, y, w, h, .. } => (*x, *y, *w, *h),
                        Cmd::KitText { x, y, w, h, .. } => (*x, *y, *w, *h),
                        _ => continue,
                    };
                    let r = crate::render::layout::Rect::new(r.0, r.1, r.2, r.3);
                    // (the paper under everything holds it whole)
                    assert!(pm.holds(&r) || r.holds(&pm) || !pm.overlaps(&r), "{w}x{h}: {c:?} over the pause mark");
                }
                if host.fuel > worst.1 {
                    worst = (n, host.fuel);
                }
            }
        }
    }
    println!("worst play pass: {} commands, {} fuel", worst.0, worst.1);
}

/// The clear words are pixel capitals, pure black or white, inside the notice zone, every line of the fullest
/// notice shown at every body size in both languages (kit text's gray edges smear under the fast refreshes of play).
#[test]
fn the_clear_notice_is_pure_pixels_inside_its_zone() {
    use crate::render::board::{BoardLooks, Paint};
    use crate::render::pacer::Zone;
    use crate::render::shots::{self, Scene};
    for (w, h) in BODIES {
        for lang in [game_play::i18n::Lang::En, game_play::i18n::Lang::Es] {
            for invert in [false, true] {
                let mut settings = Settings::defaults();
                settings.set(SettingId::Invert, invert as u32);
                let start = Start { mode: ModeId::Carrera, variant: 1, seed: 7, settings, countdown: true };
                let mut run = Run::new(Driver::Live(Box::new(Session::new(start))), 0, 0);
                let mut host = RecHost::new(w, h);
                host.begin_call();
                play::still(&mut run, &mut host, w, h);
                let l = run.layout.unwrap();
                let mut shot = worst_shots(22, l.stat_lines());
                // (the widest words there are: a mini twist of four lines, "Minigiro cuádruple" in Spanish)
                shot.notice.spin = 1;
                let lk = run.settings().looks();
                let looks =
                    BoardLooks { skin: lk.skin, ghost: game_play::settings::GhostStyle::Outline, grid: lk.grid };
                let paint = Paint::new(invert);
                let bindings = game_play::settings::Bindings::defaults();
                let rules = game_core::Rules::default();
                let scene = Scene { layout: &l, paint, looks, lang, bindings: &bindings, rules: &rules };
                host.begin_call();
                shots::draw_zone(&mut host, Zone::Notice, &shot, &scene);
                for c in &host.commands {
                    let Cmd::FillRect { gray, x, y, w: cw, h: ch } = *c else { panic!("the notice drew {c:?}") };
                    assert_eq!(gray, paint.ink, "{w}x{h}");
                    let r = crate::render::layout::Rect::new(x, y, cw, ch);
                    assert!(l.notice.holds(&r), "{w}x{h} {lang:?}: {c:?} outside {:?}", l.notice);
                }
                // (all four lines, the clear, the streak, the combo and the clean board, the smallest body aside;
                // none smaller than three screen pixels a design pixel there)
                let lines = shots::notice_lines(lang, &shot.notice);
                assert_eq!(lines.len(), 4);
                let placed = shots::notice_place(&l, &lines, l.notice.y, usize::MAX);
                if (w, h) != (1200, 900) {
                    let last = placed.last().map(|p| p.0.as_str());
                    assert_eq!(last, Some(lines[3].as_str()), "{w}x{h} {lang:?}: {placed:?} in {:?}", l.notice);
                    assert!(placed.iter().all(|p| p.2 >= 3), "{w}x{h} {lang:?}: {placed:?}");
                }
            }
        }
    }
}

/// Every menu at its heaviest stays inside the body and the budget at every size.
#[test]
fn every_menu_pass_is_within_budget_at_every_size() {
    let mut worst = (String::new(), 0u64);
    for (w, h) in BODIES {
        let mut r = Rig::new(w, h);
        // A board with five records to list.
        for screen in [
            Screen::Title,
            Screen::ModeSelect,
            Screen::ModeIntro,
            Screen::Records,
            Screen::Settings,
            Screen::SettingsPage,
            Screen::Controls,
            Screen::Help,
            Screen::About,
        ] {
            let pages: Vec<game_play::settings::Page> = if screen == Screen::SettingsPage {
                use game_play::settings::Page;
                vec![Page::Handling, Page::Rules, Page::Looks, Page::Screen, Page::General]
            } else {
                vec![game_play::settings::Page::Handling]
            };
            for page in pages {
                r.app.page = page;
                for m in ModeId::ALL {
                    r.app.mode = m;
                    r.app.go(screen);
                    r.app.pos[screen as usize] = ui::Pos::default();
                    for turn in 0.. {
                        assert!(turn < 40, "{screen:?}: the pager never reaches the last page");
                        let (_, fuel) = r.pass();
                        for &(id, x, y, hw, hh) in &r.h.hits {
                            assert!(
                                x >= 0 && y >= 0 && x + hw <= w && y + hh <= h,
                                "{screen:?} {w}x{h}: hit {id} outside"
                            );
                        }
                        if fuel > worst.1 {
                            worst = (format!("{screen:?} {w}x{h}"), fuel);
                        }
                        // (every page of the list)
                        if r.h.hit(ui::NEXT_ID).is_none() {
                            break;
                        }
                        assert_eq!(r.tap(ui::NEXT_ID), 1, "{screen:?}: the pager turns");
                    }
                    if !matches!(screen, Screen::ModeIntro) {
                        break;
                    }
                }
            }
        }
        // The pause card and the capture too.
        from_title_to_play_any(&mut r);
        r.press(keys::F1);
        let (_, fuel) = r.pass();
        assert_eq!(r.screen(), "pause");
        assert!(fuel < MENU_FUEL);
    }
    println!("worst menu pass: {} at {} fuel", worst.0, worst.1);
}

fn from_title_to_play_any(r: &mut Rig) {
    r.app.go(Screen::Title);
    r.app.pos[Screen::Title as usize] = ui::Pos::default();
    r.pass();
    from_title_to_play(r);
    r.advance(100);
    r.pass();
}

#[test]
fn a_mode_intro_remembers_its_variant_and_options() {
    let mut r = Rig::new(1860, 2480);
    r.menu(MenuKey::Act);
    // Vigilia (item 0): its goal chips are the first focusable item.
    r.focus_on(0);
    r.menu(MenuKey::Act);
    assert_eq!(r.app.mode, ModeId::Vigilia);
    let start = r.app.focus();
    r.menu(MenuKey::Up);
    while r.app.focus() > 1 {
        r.menu(MenuKey::Up);
    }
    let v = r.app.save.settings.variant(ModeId::Vigilia);
    r.menu(MenuKey::Right);
    assert_ne!(r.app.save.settings.variant(ModeId::Vigilia), v);
    // Start writes the changed settings before the run is live.
    r.focus_on(start);
    let sets = r.h.state_sets;
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "play");
    assert_eq!(r.h.state_sets, sets + 1);
    assert_eq!(r.app.run.as_ref().unwrap().session().start().variant, r.app.save.settings.variant(ModeId::Vigilia));
}

#[test]
fn the_seed_differs_between_runs_started_together() {
    let mut h = RecHost::new(100, 100);
    let mut n = 0;
    let a = play::seed(&mut h, &mut n);
    let b = play::seed(&mut h, &mut n);
    assert_ne!(a, b);
}

/// A level climb played to its top out: the ended board, the results with a new best, the record on its board
/// with its replay, and the replay watched to its end.
#[test]
fn a_run_ends_into_results_records_and_its_replay() {
    let mut r = Rig::new(1860, 2480);
    r.menu(MenuKey::Act);
    r.focus_on(0);
    r.menu(MenuKey::Act);
    assert_eq!(r.app.mode, ModeId::Vigilia);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "play");
    let sets = r.h.state_sets;
    // Hard drops in the middle until the stack reaches the top.
    let mut steps = 0;
    while r.app.run.as_ref().is_some_and(|run| run.ended.is_none()) {
        steps += 1;
        assert!(steps < 2_000, "the run never ended");
        r.advance(100);
        r.down(keys::SPACE);
        r.up(keys::SPACE);
        r.pass();
        if r.app.run.as_ref().is_some_and(|run| run.ended.is_none()) {
            assert_eq!(r.h.state_sets, sets, "no save while live");
        }
    }
    assert_eq!(r.screen(), "play");
    assert_eq!(r.status_field("phase"), "ended");
    assert_eq!(r.h.state_sets, sets + 1, "the end writes the save once");
    // Keys still hammered at the end (hard drop is Space) do not skip the ended board.
    assert_eq!(r.down(keys::SPACE), 0);
    r.up(keys::SPACE);
    r.pass();
    assert_eq!(r.screen(), "play");
    // The ended board waits, then the results.
    r.advance(play::ENDED_MS as i64);
    r.pass();
    assert_eq!(r.screen(), "results");
    let f = r.app.result.as_ref().expect("results");
    assert_eq!(f.rank, Some(0), "the first run is the best");
    assert!(f.replay.is_some());
    let key =
        game_play::records::BoardKey { mode: ModeId::Vigilia, variant: f.outcome.variant, rules: RuleSet::Standard };
    let board = r.app.save.records.board(key);
    assert_eq!(board.len(), 1);
    let id = board[0].replay.expect("the best keeps its replay");
    assert!(r.app.save.replays.get(id).is_some());
    assert_eq!(r.app.save.lifetime.games[ModeId::Vigilia as usize], 1);
    // The save reads back with the record.
    let back = game_play::save::SaveFile::decode(&r.h.state);
    assert_eq!(back.records.board(key).len(), 1);
    // Watch replay: the replay screen plays the run to its end and goes back to the results.
    let watch = r.item(crate::text::text(r.app.lang, crate::text::Str::WatchReplay));
    r.focus_on(watch);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "replay");
    let mut steps = 0;
    while r.screen() == "replay" {
        steps += 1;
        assert!(steps < 3_000, "the replay never ended");
        r.advance(100);
        r.pass();
    }
    assert_eq!(r.screen(), "results");
    // Records lists it, and opens it.
    let records = r.item(crate::text::text(r.app.lang, crate::text::Str::Records));
    r.focus_on(records);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "records");
    while r.menu(MenuKey::Down) == 1 {}
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "replay");
    r.menu(MenuKey::Back);
    assert_eq!(r.screen(), "records");
    // Again from the results plays the mode again.
    r.menu(MenuKey::Back);
    assert_eq!(r.screen(), "results");
    assert_eq!(r.press(19), 1);
    assert_eq!(r.screen(), "play");
}

#[test]
fn a_suspended_run_comes_back_on_the_pause_screen() {
    let mut r = Rig::new(1860, 2480);
    from_title_to_play(&mut r);
    // (a few drops, far from the top)
    for _ in 0..16 {
        r.advance(100);
        r.down(keys::SPACE);
        r.up(keys::SPACE);
        r.pass();
    }
    let (pieces, now) = {
        let s = r.app.run.as_ref().unwrap().session();
        (s.stats().pieces, s.now())
    };
    assert!(pieces > 0, "{} {:?}", r.h.status_line, r.app.run.as_ref().unwrap().session().stats());
    r.h.begin_call();
    r.app.stop(&mut r.h);
    // A new app over the same save: Continue is the Title's first row and opens the pause screen.
    let mut h = RecHost::new(1860, 2480);
    h.state = r.h.state.clone();
    h.clock = 500;
    let mut r2 = Rig { app: App::new(), h, w: 1860, ht: 2480 };
    r2.pass();
    assert_eq!(r2.screen(), "title");
    assert!(r2.app.save.suspended.is_some());
    r2.menu(MenuKey::Act);
    assert_eq!(r2.screen(), "pause");
    let s = r2.app.run.as_ref().unwrap().session();
    assert_eq!(s.stats().pieces, pieces);
    assert_eq!(s.now(), now);
    // Resume: the pass at full depth leaves the piece and its ghost out and the clock stands (DESIGN.md 8.4, "The
    // first pass"); the settle's pulse, then the pass that sends the board shows them, and play goes on from there,
    // from where it was, on the new app's clock.
    r2.menu(MenuKey::Act);
    assert_eq!(r2.screen(), "play");
    assert!(r2.app.run.as_ref().unwrap().unseen);
    r2.advance(crate::screens::play::SETTLE_MS as i64);
    r2.pass();
    assert_eq!(r2.status_field("sent"), "pulse");
    assert!(r2.app.run.as_ref().unwrap().unseen);
    assert_eq!(r2.app.run.as_ref().unwrap().session().now(), now, "the clock stands while the piece is unseen");
    r2.advance(100);
    r2.pass();
    assert_eq!(r2.status_field("sent"), "board");
    assert!(!r2.app.run.as_ref().unwrap().unseen);
    assert_eq!(r2.app.run.as_ref().unwrap().session().now(), now);
    r2.advance(500);
    r2.pass();
    let s = r2.app.run.as_ref().unwrap().session();
    assert!(s.now() >= now + 400_000 && s.now() <= now + 600_000, "{} from {now}", s.now());
}

#[test]
fn esc_is_back_everywhere() {
    let mut r = Rig::new(1920, 2560);
    // A menu: Back.
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "mode-select");
    assert_eq!(r.press(keys::ESC), 1);
    assert_eq!(r.screen(), "title");
    // Play: the pause, and Esc again goes on playing.
    from_title_to_play(&mut r);
    r.advance(1_200);
    r.pass();
    assert_eq!(r.press(keys::ESC), 1);
    assert_eq!(r.screen(), "pause");
    assert_eq!(r.press(keys::ESC), 1);
    assert_eq!(r.screen(), "play");
    // The capture: Esc cancels and binds nothing.
    let mut c = Rig::new(1920, 2560);
    c.app.capture =
        Some(crate::screens::controls::Capture { action: PlayAction::Hold, slot: 3, since: c.h.clock as u32 });
    c.app.go(Screen::Capture);
    c.pass();
    let before = c.app.save.settings.bindings.clone();
    assert_eq!(c.press(keys::ESC), 1);
    assert_eq!(c.app.save.settings.bindings, before);
    assert!(c.app.capture.is_none());
    // The Title: Leave.
    let mut t = Rig::new(1920, 2560);
    t.press(keys::ESC);
    assert!(t.h.closed);
}

#[test]
fn a_key_draws_the_piece_at_once_on_a_host_that_refreshes_keys_fast() {
    for fast in [false, true] {
        let mut r = Rig::new(1920, 2560);
        r.h.keys_fast = if fast { 1 } else { -1 };
        from_title_to_play(&mut r);
        // (past the countdown, and a pass after the whole-screen settle)
        r.advance(1_200);
        r.pass();
        r.advance(400);
        r.pass();
        assert_eq!(r.status_field("phase"), "playing");
        r.advance(20);
        let owed = r.down(keys::LEFT);
        r.up(keys::LEFT);
        if !fast {
            assert_eq!(owed, 0, "a host that refreshes keys as the UI owes nothing for a key");
            continue;
        }
        assert_eq!(owed, 1);
        let (cmds, _) = r.pass();
        assert_eq!(r.status_field("sent"), "piece");
        assert!(cmds < PLAY_COMMANDS);
        // (the ghost went with the piece: the board shows its target whole, nothing of it left for a later pass)
        let run = r.app.run.as_ref().unwrap();
        let target = {
            let view = run.session().view();
            crate::render::shots::target(&view, &run.settings().looks(), 9, None, false)
        };
        assert_eq!(run.shown.board, target.board, "the ghost moves with the piece");
        r.advance(400);
        r.pass();
        assert_ne!(r.status_field("sent"), "piece");
    }
}

/// Each key of an Arcade run has acted in the run and on the screen in its own pass, as the Standard style's (8.5).
#[test]
fn an_arcade_keys_own_pass_shows_what_it_did() {
    let mut r = arcade_rig(0);
    let at = |r: &Rig| r.app.run.as_ref().unwrap().session().view().active.expect("a piece in play");
    let shown = |r: &Rig| r.app.run.as_ref().unwrap().shown.board.clone();
    let entered = at(&r);
    assert_eq!(entered.rot, game_core::Rot::Half, "flat side up");
    for (code, x, turned) in
        [(keys::LEFT, -1, false), (keys::RIGHT, 0, false), (keys::UP, 0, true), (keys::RIGHT, 1, true)]
    {
        r.advance(200);
        r.pass();
        let before = shown(&r);
        assert_eq!(r.down(code), 1);
        r.up(code);
        let a = at(&r);
        assert_eq!((a.x, a.rot != entered.rot), (entered.x + x, turned), "key {code}");
        r.pass();
        assert_eq!(r.status_field("sent"), "piece");
        assert_ne!(shown(&r), before, "key {code}: the screen shows it");
    }
}

/// The player's own rows with the Arcade style chosen, DAS and ARR typed in as a player types them: each changes what
/// the next run does, as in the Standard style.
#[test]
fn with_arcade_chosen_each_row_changes_the_next_run() {
    // When the piece moves a column more with left held, by the milliseconds since the press.
    let columns = |r: &mut Rig| {
        let x = |r: &Rig| r.app.run.as_ref().unwrap().session().view().active.expect("a piece in play").x;
        let mut was = x(r);
        r.down(keys::LEFT);
        let mut moved = Vec::new();
        for ms in 0..800 {
            if x(r) != was {
                moved.push((ms, was - x(r)));
                was = x(r);
            }
            r.advance(1);
            r.pass();
        }
        r.up(keys::LEFT);
        moved
    };
    for style in [1, 0] {
        for (das, arr) in [(100u32, 0u32), (300, 0), (50, 0), (100, 100), (200, 50)] {
            let mut r = Rig::new(1860, 2480);
            r.h.keys_fast = 1;
            r.app.save.settings.set(SettingId::ControlStyle, style);
            r.app.save.settings.set(SettingId::CarreraGravity, 0);
            for i in [2, 0] {
                r.focus_on(i);
                r.menu(MenuKey::Act);
            }
            for (label, v) in [("DAS", das), ("ARR", arr)] {
                let row = r.item(label);
                r.focus_on(row);
                for digit in v.to_string().bytes() {
                    // (the row of digits: 1 is key 2, 0 is key 11)
                    r.press(if digit == b'0' { 11 } else { (digit - b'0') as u16 + 1 });
                }
                r.press(keys::ENTER);
            }
            assert_eq!([SettingId::Das, SettingId::Arr].map(|id| r.app.save.settings.get(id)), [das, arr]);
            play::start(&mut r.app, &mut r.h, ModeId::Carrera);
            for ms in [0, 1_300, 400] {
                r.advance(ms);
                r.pass();
            }
            let moved = columns(&mut r);
            let what = format!("style {style}, DAS {das}, ARR {arr}: {moved:?}");
            assert_eq!(moved[0], (0, 1), "{what}: at the press");
            // (counted in frames: up to two late)
            let near = |at: u32, want: u32| (want..=want + 34).contains(&at);
            assert!(near(moved[1].0, das), "{what}");
            if arr == 0 {
                assert!(moved.len() == 2 && moved[1].1 > 1, "{what}: to the wall");
            } else {
                assert!(moved[1..].iter().all(|m| m.1 == 1) && near(moved[2].0, das + arr), "{what}");
            }
        }
    }
    // The rest, as the run has them.
    let start = |set: &[(SettingId, u32)]| {
        let mut r = Rig::new(1860, 2480);
        r.app.save.settings.set(SettingId::ControlStyle, 1);
        set.iter().for_each(|&(id, v)| r.app.save.settings.set(id, v));
        play::start(&mut r.app, &mut r.h, ModeId::Carrera);
        r.pass();
        let s = r.app.run.as_ref().unwrap().session();
        (*s.game().rules(), *s.game().timing(), s.start().settings.handling())
    };
    let usual = start(&[]);
    for (id, v) in [
        (SettingId::Dcd, 150),
        (SettingId::Sdf, 41),
        (SettingId::LockDelay, 900),
        (SettingId::MoveResets, 3),
        (SettingId::EntryDelay, 250),
        (SettingId::ClearDelay, 350),
        (SettingId::Hold, 0),
        (SettingId::InitialRotation, 1),
        (SettingId::InitialHold, 1),
        (SettingId::Randomizer, 1),
        (SettingId::Twists, 1),
        (SettingId::FieldHeight, 1),
    ] {
        assert_ne!(start(&[(id, v)]), usual, "{id:?}");
    }
    for (id, v) in [(SettingId::HalfTurns, 0), (SettingId::Kicks, 1)] {
        assert_eq!(start(&[(id, v)]), usual, "{id:?}: the style's own");
    }
}

/// "Reset this page" on Rules with the Arcade style chosen, by the app's keys: the two rows it does not show keep the
/// player's own values, and the rest go to their defaults.
#[test]
fn a_page_reset_in_arcade_leaves_what_it_does_not_show() {
    let own = [(SettingId::HalfTurns, 0), (SettingId::Kicks, 1)];
    let rest = [(SettingId::LockDelay, 900), (SettingId::InitialRotation, 1), (SettingId::Previews, 3)];
    let mut r = Rig::new(1860, 2480);
    for (id, v) in own.into_iter().chain(rest).chain([(SettingId::ControlStyle, 1)]) {
        r.app.save.settings.set(id, v);
    }
    let values = |r: &Rig, of: &[(SettingId, u32)]| -> Vec<_> {
        of.iter().map(|&(id, _)| (id, r.app.save.settings.get(id))).collect()
    };
    for i in [2, 1] {
        r.focus_on(i);
        r.menu(MenuKey::Act);
    }
    for style in [1, 0] {
        r.app.save.settings.set(SettingId::ControlStyle, style);
        let reset = r.item("Reset this page");
        r.focus_on(reset);
        r.menu(MenuKey::Act);
        assert_eq!(r.app.focus(), r.item("Reset this page"));
        assert_eq!(values(&r, &own) == own, style == 1);
        assert_eq!(values(&r, &rest), [500, 0, 5].iter().zip(rest).map(|(&v, r)| (r.0, v)).collect::<Vec<_>>());
    }
}

/// Rotate left's letter.
const Z: u16 = 44;

/// A run in the Arcade style on a host that draws a key's pass at once: Carrera, by its gravity option, its first piece
/// (a T, whose every turn shows) in play and the whole screen settled.
fn arcade_rig(gravity: u32) -> Rig {
    for wall in 0.. {
        let mut r = Rig::new(1920, 2560);
        r.h.wall += wall;
        r.h.keys_fast = 1;
        r.app.save.settings.set(SettingId::ControlStyle, 1);
        r.app.save.settings.set(SettingId::CarreraGravity, gravity);
        play::start(&mut r.app, &mut r.h, ModeId::Carrera);
        for ms in [0, 1_300, 400] {
            r.advance(ms);
            r.pass();
        }
        if r.app.run.as_ref().unwrap().session().view().active.is_some_and(|a| a.piece == Piece::T) {
            return r;
        }
    }
    unreachable!()
}

/// The same keys at the same times give the same run whether the host draws after each or not until the piece has
/// landed (DESIGN.md 2.3): a turn or the drop key and a direction rolled within 8, 25 and 60 ms of each other.
#[test]
fn drawing_changes_nothing_of_a_run() {
    for (style, gravity) in [(0u32, 1u32), (1, 1), (1, 3)] {
        for close in [8u32, 25, 60] {
            for seed in 0..if style == 1 { 150u32 } else { 20 } {
                let [a, b] = [true, false].map(|passes| rolled(style, gravity, close, seed, passes));
                let n = a.len().min(b.len());
                assert!(n > 2 && a[..n] == b[..n], "style {style}, gravity {gravity}, {close} ms, seed {seed}");
            }
        }
    }
}

/// The board after each of up to 12 pieces played by those keys.
fn rolled(style: u32, gravity: u32, close: u32, seed: u32, passes: bool) -> Vec<game_core::Board> {
    let mut r = Rig::new(1920, 2560);
    r.h.keys_fast = 1;
    r.app.save.settings.set(SettingId::ControlStyle, style);
    r.app.save.settings.set(SettingId::CarreraGravity, gravity);
    r.h.wall += seed as i64;
    r.app.mode = ModeId::Carrera;
    play::start(&mut r.app, &mut r.h, ModeId::Carrera);
    r.pass();
    r.advance(1_300);
    r.pass();
    let mut k = seed.wrapping_mul(2_654_435_761) | 1;
    let mut rnd = move |n: u32| {
        k ^= k << 13;
        k ^= k >> 17;
        k ^= k << 5;
        k % n
    };
    let mut boards = Vec::new();
    for _ in 0..12 {
        for _ in 0..2 {
            let mut pair = [[Z, keys::UP][rnd(2) as usize], [keys::LEFT, keys::RIGHT][rnd(2) as usize]];
            if style == 1 && rnd(2) == 1 {
                pair[0] = keys::SPACE;
            }
            if rnd(2) == 1 {
                pair.swap(0, 1);
            }
            let gap = 1 + rnd(close) as i64;
            let t = r.h.clock;
            for (code, at, wait) in [(pair[0], 0, gap), (pair[1], gap, 50)] {
                r.key_at(code, true, t + at);
                if passes {
                    r.pass();
                }
                r.advance(wait);
            }
            r.key_at(pair[0], false, t + gap + 50);
            r.advance(3);
            r.key_at(pair[1], false, t + gap + 53);
            r.advance(60 + rnd(17) as i64);
        }
        for (code, wait) in [(keys::SPACE, 20), (keys::DOWN, 1_000 + rnd(17) as i64)] {
            let t = r.h.clock;
            r.key_at(code, true, t);
            r.advance(50);
            r.key_at(code, false, t + 50);
            r.advance(wait);
        }
        r.pass();
        let s = r.app.run.as_ref().unwrap().session();
        if s.outcome().is_some() {
            break;
        }
        boards.push(s.view().board.clone());
    }
    boards
}

/// Next and Hold show a piece as it enters: in the Arcade style the T, J, L, S and Z flat side up.
#[test]
fn next_and_hold_show_a_piece_as_it_enters() {
    use crate::render::board::{piece, Block, Paint};
    let rects = |f: &mut dyn FnMut(&mut RecHost)| {
        let mut h = RecHost::new(1000, 1000);
        h.begin_call();
        f(&mut h);
        h.commands.clone()
    };
    let paint = Paint::new(false);
    for style in [0, 1] {
        let mut settings = Settings::defaults();
        settings.set(SettingId::ControlStyle, style);
        let start = Start { mode: ModeId::Vigilia, variant: 0, seed: 3, settings, countdown: true };
        let mut run = Run::new(Driver::Live(Box::new(Session::new(start))), 0, 0);
        let mut h = RecHost::new(1404, 1872);
        h.begin_call();
        play::still(&mut run, &mut h, 1404, 1872);
        let l = run.layout.unwrap();
        run.shown.hold.piece = Some(Piece::T);
        run.shown.hold.available = true;
        run.shown.next.pieces[0] = Some(Piece::J);
        h.begin_call();
        play::paint(&mut h, &run, "", game_play::i18n::Lang::En);
        let up = if style == 1 { game_core::Rot::Half } else { game_core::Rot::Spawn };
        let skin = run.settings().looks().skin;
        for (pc, x, y, cell) in [
            (Piece::T, l.hold.x, l.hold.y + l.caption_line, l.hold_cell),
            (Piece::J, l.next.x, l.next.y + l.caption_line, l.small),
        ] {
            let want = rects(&mut |h| piece(h, (pc, up), x, y, cell, skin, Block::Piece(pc as u8), paint));
            assert!(h.commands.windows(want.len()).any(|w| w == want), "style {style}: {pc:?}");
        }
    }
}

#[test]
fn the_title_is_centred_on_the_body() {
    for (w, h) in BODIES {
        let r = Rig::new(w, h);
        // (inside the screen border, which runs along the body's edges)
        let (ix, iy) = crate::render::border::layout(r.app.save.settings.border(), w, h).map_or((0, 0), |l| l.inset);
        assert!(ix > 0 && iy > 0, "a border by default");
        let inside = crate::render::layout::Rect::new(ix, iy, w - 2 * ix, h - 2 * iy);
        let (mut top, mut bottom) = (i32::MAX, 0);
        for c in &r.h.commands {
            let (x, y, ww, hh) = match c {
                Cmd::FillRect { x, y, w, h, .. }
                | Cmd::KitText { x, y, w, h, .. }
                | Cmd::Element { x, y, w, h, .. } => (*x, *y, *w, *h),
                _ => continue,
            };
            if !inside.overlaps(&crate::render::layout::Rect::new(x, y, ww, hh)) {
                continue;
            }
            top = top.min(y);
            bottom = bottom.max(y + hh);
        }
        let (above, below) = (top, h - bottom);
        assert!((above - below).abs() <= h / 10 || above <= 60, "{w}x{h}: {above} above, {below} below");
    }
}

/// The wordmark's centre jewel stands on the body's middle at every body size, with every screen border, to half a
/// px (an odd cell has no exact middle; `brand::LOGO_AXIS`): also where the wordmark is as wide as the block's room
/// (the Manta's and the Scribe's, either way up), where its swash's last column stands up to half a cell into the
/// block's padding, never further.
#[test]
fn the_logo_s_jewel_is_on_the_body_s_middle() {
    for (w, h) in BODIES {
        for border in 0..4u32 {
            let mut r = Rig::new(w, h);
            r.app.save.settings.set(SettingId::ScreenBorder, border);
            r.pass();
            let (x, _, cell) = r.app.logo_at.expect("the Title drew its wordmark");
            let jewel = 2 * x + crate::brand::LOGO_AXIS * cell;
            assert!((jewel - w).abs() <= 1, "{w}x{h} border {border}: the jewel's middle at {}/2", jewel);
            let frame = r.app.block.expect("the Title's block");
            let s = ui::Sizes::read(&mut r.h);
            let (_, pad) = ui::frame_pad(w, h, &s);
            let (lw, _) = crate::render::banner::size(crate::brand::LOGO, cell);
            assert!(x >= frame.x + pad, "{w}x{h} border {border}: {x} left of the block's room");
            let over = x + lw - (frame.right() - pad);
            assert!(over <= (cell + 1) / 2, "{w}x{h} border {border}: {over} px into the padding at cell {cell}");
        }
    }
}

/// The menus' plain rows and buttons stand in one short centred stack, each label centred: the Title's rows, the
/// mode list and the settings' pages are drawn as kit buttons (a button's lone label is centred in both themes; a
/// kit row sets its label at the left beside an icon), all one width per screen, centred on the body.
#[test]
fn menu_rows_are_short_centred_buttons() {
    for (w, h) in BODIES {
        let mut r = Rig::new(w, h);
        for (screen, then) in [("title", None), ("mode-select", Some(0)), ("settings", Some(2))] {
            if let Some(row) = then {
                r = Rig::new(w, h);
                r.focus_on(row);
                r.menu(MenuKey::Act);
            }
            assert_eq!(r.screen(), screen);
            let mut widths = Vec::new();
            for c in &r.h.commands {
                let Cmd::Element { kind, id, x, w: ew, .. } = c else { continue };
                assert_ne!(*kind, "row", "{w}x{h} {screen}: a plain row is drawn as a button");
                if *kind == "button" && *id >= 0 && *id != BACK_ID {
                    assert!((x + ew / 2 - w / 2).abs() <= 1, "{w}x{h} {screen}: {x} + {ew} is not centred");
                    widths.push(*ew);
                }
            }
            // (two at least: the small window's mode list holds two modes a page in its frame)
            assert!(widths.len() >= 2, "{w}x{h} {screen}: {widths:?}");
            assert!(widths.iter().all(|&bw| bw == widths[0]), "{w}x{h} {screen}: one width a screen, {widths:?}");
            assert!(widths[0] <= 1_000.min(w - 100), "{w}x{h} {screen}: {} is not short", widths[0]);
        }
    }
}

#[test]
fn a_focused_toggle_is_ringed_not_filled() {
    let mut h = RecHost::new(1920, 2560);
    let items = vec![ui::Item::toggle("A", true), ui::Item::toggle("B", false)];
    let pos = ui::Pos::default();
    let s = ui::Sizes::read(&mut h);
    let pages = ui::paginate(&mut h, &items, 1800, 0, 2400, &s);
    h.begin_call();
    ui::draw_items(&mut h, &items, &pos, &pages, 50, 50, 1800, &s);
    let kinds: Vec<&str> =
        h.commands.iter().filter_map(|c| if let Cmd::Element { kind, .. } = c { Some(*kind) } else { None }).collect();
    assert_eq!(kinds, ["row", "frame", "row"], "the focused toggle's ring follows it");
}

// ---- 0.3.0: typed milliseconds and the number pad, centred framed menus, wallpapers and grays, the focus ----

/// Opens Settings > Handling from the Title, its first item (DAS, a field) focused.
fn to_handling(r: &mut Rig) {
    assert_eq!(r.screen(), "title");
    r.focus_on(2);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "settings");
    r.focus_on(0);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "settings-page");
    assert_eq!(r.app.focus(), 0);
}

/// The digits typed on a keyboard's row of digits: '1' is code 2, '9' is 10 and '0' is 11.
fn type_digits(r: &mut Rig, digits: &str) {
    for d in digits.bytes().map(|c| c - b'0') {
        let code = if d == 0 { 11 } else { 1 + d as u16 };
        assert_eq!(r.press(code), 1, "{}: digit {d}", r.screen());
    }
}

fn typed(r: &Rig) -> String {
    r.app.keypad.as_ref().map(|e| e.digits.clone()).unwrap_or_default()
}

#[test]
fn ms_fields_are_typed_on_a_paired_keyboard() {
    let mut r = Rig::new(1860, 2480);
    to_handling(&mut r);
    // The field shows the value with its unit and the frames it counts; Enter opens the pad on it, whose digits the
    // first digit replaces.
    assert!(r.h.texts().contains(&"100 ms (6 frames)"));
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "keypad");
    assert_eq!(typed(&r), "100");
    // (DAS is 50 to 500 ms: three digits at most; the frames show as the digits are typed)
    type_digits(&mut r, "1234");
    assert_eq!(typed(&r), "123");
    assert!(r.h.texts().contains(&"123 ms (8 frames)"), "{:?}", r.h.texts());
    assert_eq!(r.press(keys::BACKSPACE), 1);
    type_digits(&mut r, "7");
    assert_eq!(r.press(keys::ENTER), 1);
    assert_eq!(r.screen(), "settings-page");
    assert_eq!(r.app.save.settings.get(SettingId::Das), 127);
    assert!(r.h.texts().contains(&"127 ms (8 frames)"));
    // A digit typed on the focused field opens the pad with that digit; Esc cancels and changes nothing.
    type_digits(&mut r, "2");
    assert_eq!(r.screen(), "keypad");
    assert_eq!(typed(&r), "2");
    type_digits(&mut r, "64");
    assert_eq!(r.press(keys::ESC), 1);
    assert_eq!(r.screen(), "settings-page");
    assert_eq!(r.app.save.settings.get(SettingId::Das), 127);
    // The keypad's digits and its Enter type too (KP 2, KP 0, KP 0); a digit with a modifier types nothing.
    r.menu(MenuKey::Act);
    assert_eq!(r.event(event::KEY, 3, 1, 1), 0);
    assert_eq!(typed(&r), "127");
    for code in [80, 82, 82] {
        r.press(code);
    }
    assert_eq!(r.press(keys::KP_ENTER), 1);
    assert_eq!(r.app.save.settings.get(SettingId::Das), 200);
    // Any whole value in range, no steps: ARR 37, then the page left writes the save, and it reads back the same.
    let arr = r.item(&settings::setting_label(r.app.lang, setting_def(SettingId::Arr)));
    r.focus_on(arr);
    r.menu(MenuKey::Act);
    type_digits(&mut r, "37");
    r.press(keys::ENTER);
    assert_eq!(r.app.save.settings.get(SettingId::Arr), 37);
    r.menu(MenuKey::Back);
    assert_eq!(r.screen(), "settings");
    let saved = r.app.save.settings.clone();
    let mut again = App::new();
    r.h.begin_call();
    again.draw(&mut r.h, 1860, 2480);
    assert_eq!(again.save.settings, saved, "the values typed are the values saved");
    assert_eq!((again.save.settings.get(SettingId::Das), again.save.settings.get(SettingId::Arr)), (200, 37));
}

#[test]
fn the_tap_meter_offers_a_das_longer_than_every_tap_in_play_and_shows_taps_made_here() {
    use crate::text::{text, Str};
    use game_handling::Action;
    use game_play::replay::{InputEvent, Replay, ReplayHeader};
    let mut r = Rig::new(1860, 2480);
    to_handling(&mut r);
    let meter = r.item(text(r.app.lang, Str::TapMeter));
    r.focus_on(meter);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "meter");
    // No run saved: nothing offered.
    let texts = r.h.texts();
    assert!(texts.contains(&"No runs saved yet: play one, then come back."), "{texts:?}");
    assert!(texts.contains(&"Tap Left or Right here to see a tap's length."), "{texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with("Set DAS to")), "{texts:?}");
    let slot = |a: PlayAction| r.app.save.settings.bindings.slots[a as usize][0];
    let (left, right) = (slot(PlayAction::Left), slot(PlayAction::Right));
    // Two taps here the host timed (KEY's c), read late: 64 ms and 112 ms long, whenever they were read. A release
    // owes a pass; a press does not. They show, and offer nothing: taps made on their own run short.
    let now = r.h.clock;
    assert_eq!(r.key_at(left, true, now - 300), 0);
    assert_eq!(r.key_at(left, false, now - 236), 1);
    r.key_at(right, true, now - 150);
    assert_eq!(r.key_at(right, false, now - 38), 1);
    r.pass();
    assert_eq!(r.app.meter.taps, [64, 112]);
    let texts = r.h.texts();
    assert!(texts.contains(&"Taps here: 64 112 ms"), "{texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with("Set DAS to")), "{texts:?}");
    // A host that does not time its keys: the time each is read. A key down twice (a keyboard's repeat) is one tap.
    r.down(left);
    r.down(left);
    r.advance(40);
    assert_eq!(r.up(left), 1);
    r.pass();
    assert_eq!(r.app.meter.taps, [64, 112, 40]);
    // A saved run at DAS 100 (six frames): taps of 40 and 73 ms, then a slide let go 7 ms after it charged and taken
    // back by a tap of 30 ms. The meter reads it when it opens.
    let mut settings = r.app.save.settings.clone();
    settings.set(SettingId::Das, 100);
    let ev = |t: u64, action: Action, down: bool| InputEvent { t: t * 1_000, action, down };
    let run = Replay {
        header: ReplayHeader {
            engine: game_core::ENGINE_VERSION,
            mode: ModeId::Vigilia,
            variant: 0,
            seed: 1,
            settings,
            countdown: false,
            end_time: 4_000_000,
            digest: 0,
            versus: None,
        },
        events: vec![
            ev(1_000, Action::Left, true),
            ev(1_040, Action::Left, false),
            ev(2_000, Action::Right, true),
            ev(2_073, Action::Right, false),
            ev(3_000, Action::Left, true),
            ev(3_107, Action::Left, false),
            ev(3_300, Action::Right, true),
            ev(3_330, Action::Right, false),
            ev(3_500, Action::HardDrop, true),
            ev(3_520, Action::HardDrop, false),
        ],
        outside: vec![],
    };
    let mut bytes = Vec::new();
    run.encode(&mut bytes);
    r.app.save.replays.put(bytes, false);
    assert_eq!(r.press(keys::ESC), 1);
    meter_open_and_draw(&mut r);
    assert_eq!((r.app.meter.play.taps.clone(), r.app.meter.play.slips.clone()), (vec![40, 73, 30], vec![107]));
    let texts = r.h.texts();
    assert!(texts.contains(&"In play, the longest of 4 taps: 107 ms"), "{texts:?}");
    assert!(texts.contains(&"Slides let go at once and taken back: 1, the longest 107 ms"), "{texts:?}");
    assert!(texts.contains(&"Taps as long as DAS 100 ms (6 frames): 1 / 4"), "{texts:?}");
    // The shortest DAS over every one: 107 ms is under seven frames (116.7 ms), named 117 ms. Enter sets it.
    assert!(texts.contains(&"Set DAS to 117 ms (7 frames)"), "{texts:?}");
    assert_eq!(r.menu(MenuKey::Act), 1);
    assert_eq!(r.app.save.settings.get(SettingId::Das), 117);
    assert!(r.app.dirty);
    let texts = r.h.texts();
    assert!(texts.contains(&"DAS 117 ms (7 frames) is longer than every tap."), "{texts:?}");
    assert!(!texts.iter().any(|t| t.starts_with("Set DAS to")), "{texts:?}");
    // The taps made here are kept until Clear.
    assert!(texts.contains(&"Taps here: 64 112 40 ms"), "{texts:?}");
    let clear = r.item(text(r.app.lang, Str::MeterClear));
    r.tap(clear as i32);
    assert_eq!(r.app.meter.taps, [] as [u32; 0]);
    assert!(r.h.texts().contains(&"Tap Left or Right here to see a tap's length."));
    // Esc: back on the page, which shows the new DAS and writes the save when it is left.
    assert_eq!(r.press(keys::ESC), 1);
    assert_eq!(r.screen(), "settings-page");
    assert!(r.h.texts().contains(&"117 ms (7 frames)"));
    r.menu(MenuKey::Back);
    assert!(!r.app.dirty);
    // (in Spanish, at DAS 100 again)
    r.app.save.settings.set(SettingId::Language, 1);
    r.app.save.settings.set(SettingId::Das, 100);
    r.app.relang();
    meter_open_and_draw(&mut r);
    let texts = r.h.texts();
    assert!(texts.contains(&"En juego, el más largo de 4 toques: 107 ms"), "{texts:?}");
    assert!(texts.contains(&"Deslizamientos soltados enseguida y deshechos: 1, el más largo 107 ms"), "{texts:?}");
    assert!(texts.contains(&"Toques tan largos como el DAS 100 ms (6 fotogramas): 1 / 4"), "{texts:?}");
    assert!(texts.contains(&"Poner el DAS en 117 ms (7 fotogramas)"), "{texts:?}");
}

/// A saved run whose taps are `taps` (press, release: ms) of Left and Right in turn, a hard drop `after` ms after each.
fn saved_taps(settings: &game_play::settings::Settings, taps: &[(u64, u64)], after: u64) -> Vec<u8> {
    use game_handling::Action;
    use game_play::replay::{InputEvent, Replay, ReplayHeader};
    let ev = |t: u64, action: Action, down: bool| InputEvent { t: t * 1_000, action, down };
    let events: Vec<InputEvent> = taps
        .iter()
        .zip([Action::Left, Action::Right].into_iter().cycle())
        .flat_map(|(&(press, release), side)| {
            [ev(press, side, true), ev(release, side, false), ev(release + after, Action::HardDrop, true)]
        })
        .collect();
    let header = ReplayHeader {
        engine: game_core::ENGINE_VERSION,
        mode: ModeId::Vigilia,
        variant: 0,
        seed: 1,
        settings: settings.clone(),
        countdown: false,
        end_time: 60_000_000,
        digest: 0,
        versus: None,
    };
    let mut bytes = Vec::new();
    Replay { header, events, outside: vec![] }.encode(&mut bytes);
    bytes
}

/// An old run whose keys were read ten times a second says nothing of the player's taps: the meter leaves it out of
/// the DAS it offers, and one line says so, in both languages; alone, it says what brings an offer. (host-sim's `tests/meter.rs` holds the panel to its frame.)
#[test]
fn the_tap_meter_leaves_out_runs_whose_keys_came_in_steps_and_says_so() {
    // Taps of 40 to 71 ms, 300 ms and a little apart; and as a keyboard read every 100 ms gives such taps.
    let played: Vec<(u64, u64)> = (0..32).map(|k| (1_000 + k * 307, 1_040 + k * 307 + k)).collect();
    let read: Vec<(u64, u64)> = (0..32).map(|k| (1_000 + k * 300, 1_100 + k * 300)).collect();
    for size in [(1860, 2480), (1920, 2560)] {
        for (lang, line, set, none, next) in [
            (
                0,
                "Saved runs left out: 2. Their keys reached the game late and in groups",
                "Set DAS to",
                "No runs saved",
                "is not known. Play another run, then come back.",
            ),
            (
                1,
                "Partidas guardadas que no cuentan: 2. Sus teclas llegaron al juego tarde",
                "Poner el DAS",
                "Aún no hay",
                "duró cada toque. Juega otra partida y vuelve.",
            ),
        ] {
            let mut r = Rig::new(size.0, size.1);
            r.app.save.settings.set(SettingId::Language, lang);
            r.app.save.settings.set(SettingId::Das, 100);
            r.app.relang();
            to_handling(&mut r);
            let settings = r.app.save.settings.clone();
            let says = |r: &Rig, words: &str| {
                r.h.texts().iter().any(|t| t.split_whitespace().collect::<Vec<_>>().join(" ").contains(words))
            };
            // Two such runs alone: nothing is offered, and it does not say that no run is saved.
            for _ in 0..2 {
                r.app.save.replays.put(saved_taps(&settings, &read, 0), false);
            }
            meter_open_and_draw(&mut r);
            assert!(says(&r, line) && !says(&r, set) && !says(&r, none), "{size:?}: {:?}", r.h.texts());
            assert!(says(&r, next), "{size:?}: {:?}", r.h.texts());
            // A run since whose keys came as they were pressed: its taps alone are read, and offer their DAS.
            r.press(keys::ESC);
            r.app.save.replays.put(saved_taps(&settings, &played, 30), false);
            meter_open_and_draw(&mut r);
            assert_eq!((r.app.meter.play.longest(), r.app.meter.offer()), (Some(71), Some(83)));
            assert!(says(&r, line) && says(&r, set) && !says(&r, next), "{size:?}: {:?}", r.h.texts());
            // Without such runs the line goes.
            r.app.meter.play.stepped = 0;
            r.pass();
            assert!(!says(&r, line.split(':').next().unwrap()));
        }
    }
}

fn meter_open_and_draw(r: &mut Rig) {
    crate::screens::meter::open(&mut r.app);
    r.pass();
    assert_eq!(r.screen(), "meter");
}

#[test]
fn the_number_pad_works_by_touch_and_by_controller() {
    let mut r = Rig::new(1404, 1872);
    to_handling(&mut r);
    // Touch: the field opens the pad; a tap on its field empties it; the keys type; OK sets the value.
    r.tap(0);
    assert_eq!(r.screen(), "keypad");
    r.tap(keypad::FIELD_ID);
    assert_eq!(typed(&r), "");
    for key in [1, 4] {
        r.tap(key);
    }
    r.tap(keypad::ZERO_ID);
    r.tap(keypad::DELETE_ID);
    r.tap(keypad::ZERO_ID);
    assert_eq!(typed(&r), "250");
    r.tap(keypad::OK_ID);
    assert_eq!(r.screen(), "settings-page");
    assert_eq!(r.app.save.settings.get(SettingId::Das), 250);
    // Cancel by touch changes nothing.
    r.tap(0);
    r.tap(0);
    r.tap(keypad::CANCEL_ID);
    assert_eq!(r.screen(), "settings-page");
    assert_eq!(r.app.save.settings.get(SettingId::Das), 250);
    // A controller: A on the field opens the pad on its "1", the D-pad moves, A presses, Start sets the value.
    assert_eq!(r.press(keys::PAD_SOUTH), 1);
    assert_eq!(r.screen(), "keypad");
    assert_eq!(r.app.focus(), 0);
    r.press(keys::PAD_SOUTH);
    r.press(keys::PAD_RIGHT);
    r.press(keys::PAD_DOWN);
    r.press(keys::PAD_SOUTH);
    r.press(keys::PAD_DOWN);
    r.press(keys::PAD_DOWN);
    r.press(keys::PAD_SOUTH);
    assert_eq!(typed(&r), "150");
    // (the focused key alone is filled)
    let lit = filled(&r.h);
    assert_eq!(lit, ["0"]);
    r.press(keys::PAD_START);
    assert_eq!(r.screen(), "settings-page");
    assert_eq!(r.app.save.settings.get(SettingId::Das), 150);
    // B cancels; X deletes; OK reached by the D-pad and pressed with A sets the value.
    r.press(keys::PAD_SOUTH);
    r.press(keys::PAD_SOUTH);
    r.press(keys::PAD_EAST);
    assert_eq!(r.screen(), "settings-page");
    assert_eq!(r.app.save.settings.get(SettingId::Das), 150);
    r.press(keys::PAD_SOUTH);
    for _ in 0..4 {
        r.press(keys::PAD_SOUTH);
    }
    assert_eq!(typed(&r), "111");
    r.press(keys::PAD_WEST);
    assert_eq!(typed(&r), "11");
    r.press(keys::PAD_SOUTH);
    for k in [keys::PAD_DOWN, keys::PAD_DOWN, keys::PAD_DOWN, keys::PAD_RIGHT, keys::PAD_RIGHT] {
        r.press(k);
    }
    assert_eq!(r.app.focus(), keypad::OK_ID as usize);
    r.press(keys::PAD_SOUTH);
    assert_eq!(r.screen(), "settings-page");
    assert_eq!(r.app.save.settings.get(SettingId::Das), 111);
}

#[test]
fn a_value_out_of_range_is_refused_and_the_pad_stays_open() {
    let mut r = Rig::new(1860, 2480);
    to_handling(&mut r);
    r.menu(MenuKey::Act);
    assert!(r.h.texts().contains(&"From 50 to 500 ms"), "{:?}", r.h.texts());
    // Under the least: refused, the pad open, the line saying the range.
    type_digits(&mut r, "20");
    assert_eq!(r.press(keys::ENTER), 1);
    assert_eq!(r.screen(), "keypad");
    assert!(r.h.texts().contains(&"Out of range: 50 to 500 ms"), "{:?}", r.h.texts());
    assert_eq!(r.app.save.settings.get(SettingId::Das), game_play::settings::DAS_DEFAULT_MS);
    // (a digit typed after says the range again)
    type_digits(&mut r, "0");
    assert!(r.h.texts().contains(&"From 50 to 500 ms"));
    // Past the most, and nothing at all: refused.
    assert_eq!(typed(&r), "200");
    r.press(keys::BACKSPACE);
    r.press(keys::BACKSPACE);
    type_digits(&mut r, "99");
    assert_eq!(typed(&r), "299");
    r.tap(keypad::FIELD_ID);
    type_digits(&mut r, "999");
    r.press(keys::ENTER);
    assert_eq!(r.screen(), "keypad");
    r.tap(keypad::FIELD_ID);
    r.press(keys::ENTER);
    assert_eq!(r.screen(), "keypad");
    assert_eq!(r.app.save.settings.get(SettingId::Das), game_play::settings::DAS_DEFAULT_MS);
    // The ends themselves are in range.
    type_digits(&mut r, "50");
    r.press(keys::ENTER);
    assert_eq!(r.app.save.settings.get(SettingId::Das), 50);
    r.menu(MenuKey::Act);
    type_digits(&mut r, "500");
    r.press(keys::ENTER);
    assert_eq!(r.app.save.settings.get(SettingId::Das), 500);
    // In Spanish too.
    r.app.save.settings.set(SettingId::Language, 1);
    r.app.relang();
    r.menu(MenuKey::Act);
    type_digits(&mut r, "7");
    r.press(keys::ENTER);
    assert!(r.h.texts().contains(&"Fuera de rango: 50 a 500 ms"), "{:?}", r.h.texts());
}

/// The labels of the elements drawn filled in the last pass: buttons and rows drawn as buttons, selected or
/// primary, and chips drawn selected (the kit fills them all as it fills the focus).
fn filled(h: &RecHost) -> Vec<String> {
    h.commands
        .iter()
        .filter_map(|c| match c {
            Cmd::Element { kind: "button", label, style, .. }
                if *style == crate::abi::style::SELECTED || *style == crate::abi::style::PRIMARY =>
            {
                Some(label.clone())
            }
            Cmd::Element { kind: "chip", label, style: 1, .. } => Some(label.clone()),
            _ => None,
        })
        .collect()
}

/// The focus rings drawn in the last pass.
fn rings(h: &RecHost) -> usize {
    h.commands.iter().filter(|c| matches!(c, Cmd::Element { kind: "frame", .. })).count()
}

/// On the pause card, the intro, the results and the records, wherever the focus is, one thing alone shows it:
/// the button or chip it is on, filled, or the ring around an option. A primary button (Resume, Start, Again)
/// without the focus is plain, and a chosen chip without it (an intro's variant, a board) is plain with a bar.
#[test]
fn the_focus_alone_is_filled_on_pause_intro_and_results() {
    let text = |r: &Rig, s| crate::text::text(r.app.lang, s).to_string();
    let mut r = Rig::new(1860, 2480);
    from_title_to_play(&mut r);
    r.advance(100);
    r.pass();
    r.press(keys::F1);
    assert_eq!(r.screen(), "pause");
    assert_eq!(filled(&r.h), [text(&r, crate::text::Str::Resume)]);
    for (k, want) in [(1, crate::text::Str::Restart), (2, crate::text::Str::QuitToMenu)] {
        r.focus_on(k);
        assert_eq!(filled(&r.h), [text(&r, want)], "pause, focus on {k}");
        assert_eq!(rings(&r.h), 0);
    }
    // Resumed and paused again, the card opens on Resume, not on the row it was left on.
    r.press(keys::F1);
    assert_eq!(r.screen(), "play");
    r.advance(100);
    r.pass();
    r.press(keys::F1);
    assert_eq!(r.screen(), "pause");
    assert_eq!(filled(&r.h), [text(&r, crate::text::Str::Resume)], "a second pause");
    r.focus_on(2);
    // Quit to menu: the intro, on Start (the chosen variant chip plain); up onto an option: nothing filled, a
    // ring; up to the variants: their chosen chip filled, no ring.
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "mode-intro");
    let m = r.app.mode;
    let chosen = screens::modes::variant_label(&r.app, m, play::variant_of(&r.app.save.settings, m) as usize);
    assert_eq!(filled(&r.h), [text(&r, crate::text::Str::Start)]);
    r.menu(MenuKey::Up);
    assert!(filled(&r.h).is_empty(), "the intro with the focus on an option: {:?}", filled(&r.h));
    assert_eq!(rings(&r.h), 1);
    let items = screens::items(&r.app, &mut r.h);
    let variants = items.iter().position(|it| matches!(it.kind, ui::Kind::Chips { .. })).expect("the variants");
    r.focus_on(variants);
    assert_eq!(filled(&r.h), [chosen.as_str()], "the intro with the focus on the variants");
    assert_eq!(rings(&r.h), 0);
    r.menu(MenuKey::Back);
    r.menu(MenuKey::Back);
    // The results: on Again, then on each other button.
    end_a_run(&mut r);
    assert_eq!(r.screen(), "results");
    assert_eq!(filled(&r.h), [text(&r, crate::text::Str::Again)]);
    for s in [crate::text::Str::WatchReplay, crate::text::Str::Records, crate::text::Str::Menu] {
        let i = r.item(&text(&r, s));
        r.focus_on(i);
        assert_eq!(filled(&r.h), [text(&r, s)], "results, focus on {s:?}");
    }
    // The records: three lines of chips, each with a chip chosen; the focus on one fills that line's chosen chip
    // alone.
    let records = r.item(&text(&r, crate::text::Str::Records));
    r.focus_on(records);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "records");
    assert_eq!(r.app.board.mode, m);
    let mode = play::mode_name(r.app.lang, m).to_string();
    let standard = text(&r, crate::text::Str::Standard);
    for (k, want) in [(0, mode), (1, chosen), (2, standard)] {
        r.focus_on(k);
        assert_eq!(filled(&r.h), [want], "records, focus on line {k}");
        assert_eq!(rings(&r.h), 0);
    }
}

/// Every menu and panel is one block centred on the body both ways, at every body size and with every screen
/// border: the Title, the lists, each settings page, the pad, the capture, the pause card and the results. Inside
/// a border, the block and its frame's ornaments keep a gap from the band, or the body's margin from its edges
/// where that is more (the pause card, over the board, has no band); a page too long for the room inside it (Help's
/// first, in a small window) is laid out as without a border, and the band is drawn only where the block leaves it
/// room.
#[test]
fn every_menu_and_panel_is_one_centred_block() {
    // (every border in English, and Spanish, whose lines are longer, with none)
    let of = |(w, h)| (0..4u32).map(move |k| (w, h, k, 0)).chain([(w, h, 0, 1)]);
    for (w, h, border, lang) in BODIES.into_iter().flat_map(of) {
        let mut r = Rig::new(w, h);
        r.app.save.settings.set(SettingId::ScreenBorder, border);
        r.app.save.settings.set(SettingId::Language, lang);
        r.app.relang();
        r.pass();
        let (ix, iy) = crate::render::border::layout(r.app.save.settings.border(), w, h).map_or((0, 0), |l| l.inset);
        let out = crate::render::ornaments::frame_outer(crate::render::ornaments::frame_unit(w, h));
        let (ex, ey) = ui::Sizes::read(&mut r.h).inside((ix, iy)).edge();
        let check = |r: &Rig, what: &str| {
            let b = r.app.block.unwrap_or_else(|| panic!("{w}x{h} {what}: no block"));
            let (dx, dy) = (b.x + b.w / 2 - w / 2, b.y + b.h / 2 - h / 2);
            assert!(dx.abs() <= 2 && dy.abs() <= 2, "{w}x{h} {what}: {b:?} is {dx}, {dy} off the centre");
            assert!(b.x > 0 && b.y > 0 && b.right() < w && b.bottom() < h, "{w}x{h} {what}: {b:?}");
            if r.screen() != "pause" {
                let room = crate::render::layout::Rect::new(ex, ey, w - 2 * ex, h - 2 * ey);
                let reach = crate::render::layout::Rect::new(b.x - out, b.y - out, b.w + 2 * out, b.h + 2 * out);
                let inside = crate::render::layout::Rect::new(ix, iy, w - 2 * ix, h - 2 * iy);
                let band = band_drawn(r, w, h);
                assert!(
                    room.holds(&reach) || (border > 0 && w * h <= 1200 * 900 && (!band || inside.holds(&reach))),
                    "{w}x{h} border {border} {what}: {reach:?} reaches past {room:?}, the band drawn: {band}"
                );
                assert_eq!(band, border > 0 && (room.holds(&reach) || inside.holds(&reach)), "{w}x{h} {what}");
            }
            for &(id, x, y, hw, hh) in &r.h.hits {
                if r.screen() != "pause" {
                    let hit = crate::render::layout::Rect::new(x, y, hw, hh);
                    assert!(b.holds(&hit), "{w}x{h} {what}: hit {id} {hit:?} outside {b:?}");
                }
            }
        };
        check(&r, "title");
        r.menu(MenuKey::Act);
        check(&r, "mode-select");
        r.menu(MenuKey::Act);
        check(&r, "mode-intro");
        r.menu(MenuKey::Back);
        r.menu(MenuKey::Back);
        r.focus_on(1);
        r.menu(MenuKey::Act);
        check(&r, "records");
        r.menu(MenuKey::Back);
        r.focus_on(2);
        r.menu(MenuKey::Act);
        check(&r, "settings");
        for row in [0, 1, 2, 3, 5] {
            r.focus_on(row);
            r.menu(MenuKey::Act);
            check(&r, &format!("settings page {row}"));
            if row == 0 {
                r.menu(MenuKey::Act);
                assert_eq!(r.screen(), "keypad");
                check(&r, "keypad");
                type_digits(&mut r, "1");
                r.press(keys::ENTER);
                check(&r, "keypad refusing");
                r.press(keys::ESC);
            }
            r.menu(MenuKey::Back);
        }
        r.focus_on(4);
        r.menu(MenuKey::Act);
        check(&r, "controls");
        r.menu(MenuKey::Act);
        assert_eq!(r.screen(), "capture");
        check(&r, "capture");
        r.press(keys::ESC);
        r.menu(MenuKey::Back);
        r.focus_on(6);
        r.menu(MenuKey::Act);
        check(&r, "about");
        r.menu(MenuKey::Back);
        r.menu(MenuKey::Back);
        r.focus_on(3);
        r.menu(MenuKey::Act);
        check(&r, "help");
        r.menu(MenuKey::Back);
        r.focus_on(0);
        from_title_to_play(&mut r);
        r.advance(100);
        r.pass();
        r.press(keys::F1);
        assert_eq!(r.screen(), "pause");
        check(&r, "pause");
        r.press(keys::F1);
        end_a_run(&mut r);
        check(&r, "results");
    }
}

/// Whether the last pass drew the screen border's band: every rectangle of it, in its ink.
fn band_drawn(r: &Rig, w: i32, h: i32) -> bool {
    let Some(l) = crate::render::border::layout(r.app.save.settings.border(), w, h) else { return false };
    let fills: std::collections::HashSet<(i32, i32, i32, i32)> =
        r.h.commands
            .iter()
            .filter_map(|c| match *c {
                Cmd::FillRect { x, y, w, h, gray: 0 } => Some((x, y, w, h)),
                _ => None,
            })
            .collect();
    l.fills.iter().filter(|f| f.gray == 0).all(|f| fills.contains(&(f.r.x, f.r.y, f.r.w, f.r.h)))
}

/// The wallpaper's rectangles in the last pass (the kit's disabled gray, which nothing else of a menu fills).
fn wall_rects(h: &RecHost) -> usize {
    h.commands
        .iter()
        .filter(|c| matches!(c, Cmd::FillRect { gray: 170, .. } | Cmd::OutlineRect { gray: 170, .. }))
        .count()
}

/// Each wallpaper keeps a menu's pass within the kit's limits and this app's budget (2,500 commands, the menu
/// fuel) at every body size and the largest there are, counted on its busiest screens; None draws none. A
/// wallpaper shows wherever the block leaves room for a motif: a margin of two motif steps on some side (in a
/// 1200 x 900 window the Title's block takes nearly all of it, and there is none).
#[test]
fn every_wallpaper_stays_within_the_budget_at_the_largest_size() {
    use crate::render::ornaments::{motif_step, MOTIF_RECTS, WALLPAPER_MOTIFS};
    let mut worst = (0, 0, 0);
    for (w, h) in [(1920, 2560), (2560, 1920), (1860, 2480), (1404, 1872), (1200, 900), (2560, 2560)] {
        let step = motif_step(w, h);
        for k in 0..6u32 {
            let mut r = Rig::new(w, h);
            r.app.save.settings.set(SettingId::Wallpaper, k);
            let mut screens = Vec::new();
            let room = |r: &Rig| {
                let b = r.app.block.expect("a menu's block");
                [b.x, w - b.right(), b.y, h - b.bottom()].into_iter().max().unwrap_or(0)
            };
            let (n, fuel) = r.pass();
            screens.push(("title", n, fuel, wall_rects(&r.h), room(&r)));
            to_handling(&mut r);
            let (n, fuel) = r.pass();
            screens.push(("handling", n, fuel, wall_rects(&r.h), room(&r)));
            r.menu(MenuKey::Act);
            let (n, fuel) = r.pass();
            screens.push(("keypad", n, fuel, wall_rects(&r.h), room(&r)));
            for (what, n, fuel, wall, room) in screens {
                assert!(n <= PLAY_COMMANDS, "{w}x{h} wallpaper {k} {what}: {n} commands");
                assert!(fuel < MENU_FUEL, "{w}x{h} wallpaper {k} {what}: {fuel} fuel");
                assert!(wall <= WALLPAPER_MOTIFS * MOTIF_RECTS, "{w}x{h} wallpaper {k} {what}: {wall}");
                if k == 0 {
                    assert_eq!(wall, 0, "{w}x{h} no wallpaper {what}");
                } else if room >= 2 * step {
                    assert!(wall > 0, "{w}x{h} wallpaper {k} {what}: none in a margin of {room} px");
                }
                worst = worst.max((n, wall, fuel as usize));
            }
        }
    }
    println!(
        "the busiest menu pass with a wallpaper: {} commands, {} of them the wallpaper's, {} fuel",
        worst.0, worst.1, worst.2
    );
}

/// The wallpaper around the Title's block is the same above it and under it, and left and right of it, at every
/// body size, with every screen border and every wallpaper: each motif's mirror images have motifs
/// (`ornaments::unmirrored`), as many over the block as under it. The bordered Title at 1404 x 1872 drew one row of
/// marigolds over its block and two under it: the block, 1,305 px tall with its ornaments, stands half a px above
/// the body's middle, and the half-drop rows and their room were a px lopsided.
#[test]
fn the_title_s_wallpaper_is_the_same_above_and_below_the_block() {
    use crate::render::ornaments::{motif_boxes, unmirrored};
    for (w, h) in BODIES.into_iter().chain([(1201, 901), (1405, 1873)]) {
        for border in 0..4u32 {
            for k in 1..6u32 {
                let mut r = Rig::new(w, h);
                r.app.save.settings.set(SettingId::ScreenBorder, border);
                r.app.save.settings.set(SettingId::Wallpaper, k);
                r.pass();
                let kind = r.app.save.settings.wallpaper();
                let what = format!("{w}x{h} border {border} {kind:?}");
                let boxes = motif_boxes(&r.h.commands, kind, 170);
                let off = unmirrored(&boxes, w, h);
                assert!(off.is_empty(), "{what}: {} with no mirror image, the first {:?}", off.len(), off.first());
                let b = r.app.block.expect("the Title's block");
                let above = boxes.iter().filter(|m| m.3 <= b.y).count();
                let below = boxes.iter().filter(|m| m.1 >= b.bottom()).count();
                assert_eq!(above, below, "{what}: {above} motifs over the block, {below} under it");
                if (w, h) == (1404, 1872) {
                    assert!(above > 0, "{what}: no motif over the block");
                }
            }
        }
    }
}

/// A board of five records, each with a replay to watch, on the board Records opens on, from a run's outcome.
fn five_records(r: &mut Rig) {
    end_a_run(r);
    let f = r.app.result.clone().expect("a result");
    let key = r.app.board;
    for k in 0..5u32 {
        let mut o = f.outcome.clone();
        (o.mode, o.variant, o.rules, o.ranked) = (key.mode, key.variant, key.rules, true);
        o.score += u64::from(k) * 100;
        let made = r.app.save.records.insert(&o, &f.stats, 1_797_033_600 + k * 86_400, Some(k as u16));
        assert!(made.is_some(), "record {k} makes the board");
    }
}

/// The busiest menu pass keeps a margin under the kit's 4,096 drawing commands a call with every screen border,
/// in both languages: on the largest bodies there are (2560 x 2560, and 2560 x 1440 either way), the screens' and
/// a short window's, each with the wallpaper that draws the most there, on every page of the screens with the most
/// to draw (the Title and its wordmark, the modes and an intro, every settings page, Records with a full board,
/// Controls, Help, About, the results, the number pad). Held to the 2,500 the simulator allows a call, 1,596 under
/// the kit's limit; the worst printed.
#[test]
fn the_busiest_menu_pass_with_a_border_keeps_a_margin_under_the_kits_limit() {
    use game_play::settings::Page;
    let mut worst = (0, String::new());
    let bodies =
        [(2560, 2560), (2560, 1440), (1440, 2560), (1920, 2560), (1860, 2480), (2480, 1860), (1404, 1872), (1200, 900)];
    for (w, h) in bodies {
        // (the wallpaper with the most rectangles on this body's Title, with no border to take its margins)
        let heaviest = (1..6u32)
            .max_by_key(|&k| {
                let mut r = Rig::new(w, h);
                r.app.save.settings.set(SettingId::ScreenBorder, 0);
                r.app.save.settings.set(SettingId::Wallpaper, k);
                r.pass();
                wall_rects(&r.h)
            })
            .expect("a wallpaper");
        for (border, lang) in (0..4u32).flat_map(|b| [(b, 0u32), (b, 1)]) {
            let mut r = Rig::new(w, h);
            r.app.save.settings.set(SettingId::Wallpaper, heaviest);
            r.app.save.settings.set(SettingId::ScreenBorder, border);
            r.app.save.settings.set(SettingId::Language, lang);
            r.app.relang();
            five_records(&mut r);
            let mut each_page = |r: &mut Rig, what: &str| {
                for turn in 0..40 {
                    let n = r.h.commands.len();
                    assert!(n <= PLAY_COMMANDS, "{w}x{h} border {border} lang {lang} {what} page {turn}: {n} commands");
                    if n > worst.0 {
                        worst = (n, format!("{what}, page {}, {w}x{h}, border {border}, lang {lang}", turn + 1));
                    }
                    if r.h.hit(ui::NEXT_ID).is_none() {
                        return;
                    }
                    assert_eq!(r.tap(ui::NEXT_ID), 1, "{what}: the pager turns");
                }
                panic!("{what}: the pager never reaches the last page");
            };
            // (the results the records were made from, then each screen from its first page)
            assert_eq!(r.screen(), "results");
            each_page(&mut r, "results");
            for (screen, page) in [
                (Screen::Title, Page::Handling),
                (Screen::ModeSelect, Page::Handling),
                (Screen::ModeIntro, Page::Handling),
                (Screen::Records, Page::Handling),
                (Screen::Settings, Page::Handling),
                (Screen::SettingsPage, Page::Handling),
                (Screen::SettingsPage, Page::Rules),
                (Screen::SettingsPage, Page::Looks),
                (Screen::SettingsPage, Page::Screen),
                (Screen::SettingsPage, Page::General),
                (Screen::Controls, Page::Handling),
                (Screen::Help, Page::Handling),
                (Screen::About, Page::Handling),
            ] {
                r.app.page = page;
                r.app.mode = ModeId::Catrina;
                r.app.go(screen);
                r.app.pos[screen as usize] = ui::Pos::default();
                r.pass();
                each_page(&mut r, &format!("{screen:?} {page:?}"));
            }
            // (the number pad, from Handling's first number)
            r.app.page = Page::Handling;
            r.app.go(Screen::SettingsPage);
            r.app.pos[Screen::SettingsPage as usize] = ui::Pos::default();
            r.pass();
            r.menu(MenuKey::Act);
            assert_eq!(r.screen(), "keypad");
            each_page(&mut r, "keypad");
        }
    }
    println!("the busiest menu pass: {} commands ({})", worst.0, worst.1);
}

/// Moving the focus never redraws the screen border: with every border, at full depth and in a pass the host may
/// refresh fast, a key that moves the focus (on the Title, on a settings page, and on to a list's next page)
/// leaves every rectangle around the block's content as it was (the band, the block's corners and frame, the
/// wallpaper), so the host refreshes the focus alone.
#[test]
fn moving_the_focus_never_redraws_the_border() {
    use crate::render::layout::Rect;
    // (every rectangle that lies outside the block's content: the frame's padding in from its edges)
    let around = |r: &Rig, w: i32, h: i32| -> Vec<Cmd> {
        let f = r.app.block.expect("a block");
        let pad = ui::frame_pad(w, h, &ui::Sizes::read(&mut RecHost::new(w, h))).1;
        let content = Rect::new(f.x + pad, f.y + pad, f.w - 2 * pad, f.h - 2 * pad);
        r.h.commands
            .iter()
            .filter(|c| match **c {
                Cmd::FillRect { x, y, w, h, .. } | Cmd::OutlineRect { x, y, w, h, .. } => {
                    !content.overlaps(&Rect::new(x, y, w, h))
                }
                _ => false,
            })
            .cloned()
            .collect()
    };
    for (w, h) in [(1860, 2480), (2480, 1860), (1200, 900)] {
        for border in 1..4u32 {
            for fast in [false, true] {
                let mut r = Rig::new(w, h);
                r.app.save.settings.set(SettingId::ScreenBorder, border);
                r.h.keys_fast = i32::from(fast);
                r.advance(5_000);
                r.pass();
                let mut moves = 0;
                let mut step = |r: &mut Rig, k: MenuKey, what: &str| {
                    let before = around(r, w, h);
                    assert!(band_drawn(r, w, h), "{w}x{h} border {border} {what}: the band");
                    if fast {
                        r.app.fast_at = Some(r.h.clock as u32);
                    }
                    assert_eq!(r.menu(k), 1, "{what}");
                    assert_eq!(around(r, w, h), before, "{w}x{h} border {border} fast {fast}: {what}");
                    moves += 1;
                };
                step(&mut r, MenuKey::Down, "the Title's next row");
                step(&mut r, MenuKey::Down, "the Title's next row");
                r.focus_on(2);
                r.menu(MenuKey::Act);
                r.focus_on(2);
                r.menu(MenuKey::Act);
                assert_eq!(r.screen(), "settings-page");
                r.advance(5_000);
                r.pass();
                let last = screens::items(&r.app, &mut r.h).len() - 1;
                for _ in 0..last {
                    if r.app.focus() == last {
                        break;
                    }
                    step(&mut r, MenuKey::Down, "Looks' next row");
                }
                assert!(moves > 6, "{moves} moves");
            }
        }
    }
}

/// A pass that may be refreshed fast adds no gray: the results a play pass leaves for in the same call show no
/// wallpaper (play's pass had none) and ask for a pass, which, at full depth, adds it. On a host that refreshes keys
/// fast, a menu key's pass soon after play does the same; long after, it draws the wallpaper at once.
#[test]
fn grays_wait_for_a_pass_at_full_depth() {
    let mut r = Rig::new(1860, 2480);
    assert!(wall_rects(&r.h) > 0, "the Title at launch draws its wallpaper");
    assert_eq!(r.h.redraw, None);
    from_title_to_play(&mut r);
    r.advance(1_500);
    r.pass();
    r.down(keys::SPACE);
    r.up(keys::SPACE);
    // (the run ended long enough ago that this play pass leaves for the results)
    let t = r.app.run.as_mut().map(|run| run.time(r.h.clock as u32)).unwrap_or(0);
    let run = r.app.run.as_mut().expect("a run");
    let Driver::Live(s) = &mut run.driver else { panic!("a live run") };
    s.quit(t);
    let outcome = s.outcome().cloned().expect("ended");
    let stats = *s.stats();
    run.ended = Some((r.h.clock as u32 - play::ENDED_MS, EndWord::Over));
    r.app.result = Some(screens::results::Finished { outcome, stats, rank: None, replay: None, coach: None });
    r.pass();
    assert_eq!(r.screen(), "results");
    assert_eq!(wall_rects(&r.h), 0, "no gray in a pass chained to play's");
    assert_eq!(r.h.redraw, Some(screens::GRAYS_WAIT_MS as i32));
    r.advance(screens::GRAYS_WAIT_MS as i64);
    r.pass();
    assert!(wall_rects(&r.h) > 0, "the pass asked for adds the wallpaper");
    assert_eq!(r.h.redraw, None);
    // A host that refreshes a key's pass fast while the app animates.
    r.h.keys_fast = 1;
    let again = r.item(crate::text::text(r.app.lang, crate::text::Str::Again));
    r.focus_on(again);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "play");
    r.advance(500);
    r.pass();
    r.press(keys::F1);
    r.advance(300);
    r.menu(MenuKey::Down);
    r.menu(MenuKey::Down);
    r.menu(MenuKey::Act);
    assert_eq!(r.screen(), "mode-intro");
    assert_eq!(wall_rects(&r.h), 0, "a key's pass soon after play may be fast");
    assert_eq!(r.h.redraw, Some(screens::GRAYS_WAIT_MS as i32));
    r.advance(screens::GRAYS_WAIT_MS as i64);
    r.pass();
    assert!(wall_rects(&r.h) > 0);
    r.advance(5_000);
    // (a key on the intro: Mode select, nine modes since 0.3.10, leaves no room for the wallpaper at this size)
    r.menu(MenuKey::Up);
    assert!(wall_rects(&r.h) > 0, "long after play a key's pass is at full depth");
    assert_eq!(r.h.redraw, None);
    r.menu(MenuKey::Back);
    assert_eq!(r.h.redraw, None);
    // None: nothing to wait for, nothing asked (on Mode select: the Title's wordmark has shades of its own, which a
    // pass that may be fast holds back and asks for).
    assert_eq!(r.screen(), "mode-select");
    r.app.save.settings.set(SettingId::Wallpaper, 0);
    r.app.fast_at = Some(r.h.clock as u32);
    r.menu(MenuKey::Down);
    assert_eq!((wall_rects(&r.h), r.h.redraw), (0, None));
    r.menu(MenuKey::Back);
    assert_eq!(r.screen(), "title");
    assert!(shades_of(&r.h).is_empty(), "the wordmark's shades wait for a pass at full depth");
    assert_eq!(r.h.redraw, Some(screens::GRAYS_WAIT_MS as i32));
    r.advance(screens::GRAYS_WAIT_MS as i64);
    r.pass();
    assert!(!shades_of(&r.h).is_empty());
    assert_eq!(r.h.redraw, None);
}

/// The shades of a pass: its fills in the banner's and the borders' grays (0x40, 0x80, 0xC0).
fn shades_of(h: &RecHost) -> Vec<Cmd> {
    h.commands.iter().filter(|c| matches!(c, Cmd::FillRect { gray: 0x40 | 0x80 | 0xC0, .. })).cloned().collect()
}

/// A new result opens on Again, wherever the last results were left: a race that makes the board (Again under a
/// "New best" line), Enter on Again, and a race that tops out and makes no record (Again a line higher, Watch
/// replay where Again was). Enter there plays again, as DESIGN.md says.
#[test]
fn the_results_open_on_again_after_every_run() {
    use crate::bot::Bot;
    use crate::text::Str;
    let text = |b: &Bot, s| crate::text::text(b.app.lang, s).to_string();
    let again_at = |b: &mut Bot| {
        let label = crate::text::text(b.app.lang, Str::Again);
        screens::items(&b.app, &mut b.h).iter().position(|it| it.label == label).expect("Again")
    };
    let mut b = Bot::new("results");
    b.intro(ModeId::Carrera as usize);
    // (20 lines: up past the gravity option to the variant chips, Left)
    b.press(keys::UP);
    b.press(keys::UP);
    b.press(keys::LEFT);
    b.focus_last();
    b.begin();
    while b.piece() {}
    b.await_results();
    assert_eq!(b.app.result.as_ref().and_then(|f| f.rank), Some(0), "the first race makes the board");
    let first = again_at(&mut b);
    assert_eq!(b.app.focus(), first);
    assert_eq!(filled(&b.h), [text(&b, Str::Again)]);
    b.press(keys::ENTER);
    assert_eq!(b.screen(), Screen::Play);
    b.run(1_200);
    while b.drop_here() {}
    b.await_results();
    assert_eq!(b.app.result.as_ref().and_then(|f| f.rank), None, "a race that tops out makes no record");
    let second = again_at(&mut b);
    assert!(second < first, "Again is a line higher ({second}, was {first})");
    assert_eq!(b.app.focus(), second, "the results open on Again");
    assert_eq!(filled(&b.h), [text(&b, Str::Again)]);
    b.press(keys::ENTER);
    assert_eq!(b.screen(), Screen::Play, "Enter plays again");
}

/// Grimoire's refresh of an app's passes on a host whose KEYS_FAST is 1, with the pen near, the longest pause
/// (KIT.md, "How a pass follows input"; `apphost_tick`). While the app animates, a pass is refreshed fast, and a
/// gray it adds shows as black or white. The app animates within the pause of its last fast refresh, or of its
/// last asked-for pass that refreshed something, whatever that pass's depth, and while what fast refreshes covered
/// waits for its clean. `Panel::pass` asserts that no pass refreshed fast adds a gray.
#[derive(Default)]
struct Panel {
    /// The app's last fast refresh, or asked-for pass that refreshed something (the host's `quick_at`).
    quick_at: Option<i64>,
    /// What the clean of fast refreshes waits from: the last fast refresh, or a pass in the pause that changed
    /// nothing, which holds the clean back.
    worn_at: Option<i64>,
    /// When the pass the app asked for comes due.
    due: Option<i64>,
    /// The last pass's commands.
    last: Vec<Cmd>,
    /// The passes refreshed fast, and the passes asked for.
    fast: usize,
    asked: usize,
}

/// The editor's pause before a clean with the pen near: within it of a fast refresh, a pass is refreshed fast.
const PAUSE_NEAR_MS: i64 = 1_500;

/// The grays of a pass: every rectangle the app filled or outlined in neither ink nor paper (the wallpaper's
/// motifs, the logo's shades).
fn grays_of(commands: &[Cmd]) -> Vec<Cmd> {
    commands
        .iter()
        .filter(
            |c| matches!(c, Cmd::FillRect { gray, .. } | Cmd::OutlineRect { gray, .. } if *gray != 0 && *gray != 255),
        )
        .cloned()
        .collect()
}

impl Panel {
    /// The pass the rig just drew, one the app asked for (`asked`) or one input owed (`what` says which).
    fn pass(&mut self, r: &Rig, asked: bool, what: &str) {
        let now = r.h.clock;
        let within = |t: Option<i64>| t.is_some_and(|t| now - t < PAUSE_NEAR_MS);
        let (quick, owed) = (within(self.quick_at), within(self.worn_at));
        let fast = quick || owed;
        let changed = r.h.commands != self.last;
        if fast {
            self.fast += 1;
            let was = grays_of(&self.last);
            for g in grays_of(&r.h.commands) {
                assert!(was.contains(&g), "{what}, at {now} ms on {}, refreshed fast, adds {g:?}", r.screen());
            }
        }
        if changed {
            if fast || asked {
                self.quick_at = Some(now);
            }
            if fast {
                self.worn_at = Some(now);
            }
        } else if quick && owed {
            self.worn_at = Some(now);
        }
        self.asked += usize::from(asked);
        // (a pass answers the request that is due, whatever brought it; the pass may ask again, and the host keeps
        // the soonest request)
        if self.due.is_some_and(|d| d <= now) {
            self.due = None;
        }
        if let Some(ms) = r.h.redraw {
            let d = now + ms as i64;
            self.due = Some(self.due.map_or(d, |x| x.min(d)));
        }
        self.last = r.h.commands.clone();
    }

    /// Every pass asked for that comes due by `t`, drawn when it comes due; then the clock at `t`.
    fn until(&mut self, r: &mut Rig, t: i64) {
        while let Some(d) = self.due.filter(|&d| d <= t) {
            r.h.clock = d.max(r.h.clock);
            r.pass();
            self.pass(r, true, "a pass asked for");
        }
        r.h.clock = r.h.clock.max(t);
    }

    /// `until` `after` ms on.
    fn wait(&mut self, r: &mut Rig, after: i64) {
        self.until(r, r.h.clock + after);
    }

    /// A key pressed `after` ms on (and the passes asked for before it), and the pass it owes.
    fn key(&mut self, r: &mut Rig, after: i64, code: u16, what: &str) {
        self.wait(r, after);
        if r.press(code) != 0 {
            self.pass(r, false, what);
        }
    }

    /// A tap on hit region `id` `after` ms on, and the pass it owes.
    fn tap(&mut self, r: &mut Rig, after: i64, id: i32, what: &str) {
        self.wait(r, after);
        if r.tap(id) != 0 {
            self.pass(r, false, what);
        }
    }

    /// Up or Down, `after` ms apart, until the focus is on item `i`.
    fn focus(&mut self, r: &mut Rig, after: i64, i: usize) {
        for _ in 0..40 {
            if r.app.focus() == i {
                return;
            }
            let k = if r.app.focus() < i { keys::DOWN } else { keys::UP };
            self.key(r, after, k, "a focus moved");
        }
        panic!("{}: cannot reach item {i}", r.screen());
    }
}

/// No pass the host may refresh fast adds a gray, on a host that refreshes a key's pass fast while the app
/// animates (KEYS_FAST), the pen near. Here the run's end, Menu 1 s on, the passes asked for until the wallpaper is
/// drawn (a pass asked for that refreshed something, which makes the passes in the pause after it fast whatever its
/// own depth), and 100 ms after it a mode opened, its block smaller than Mode select's: the motifs Mode select's
/// block hid are held back, and a pass asked for adds them. Then keys 1.4 s apart; a capture that times out in a
/// pass asked for, and another opened 1 s after it; from there keys 300 ms apart to Looks, where the wallpaper
/// changes in a pass refreshed fast, and after the pass that draws it, the screen border (to one with shades). At the
/// end every gray is drawn and nothing more is asked for.
#[test]
fn a_pass_the_host_may_refresh_fast_adds_no_gray() {
    use crate::text::Str;
    let mut r = Rig::new(1860, 2480);
    // (no screen border until Looks, where one is chosen: the band takes the room the motifs of a page as long as
    // Looks would have)
    r.app.save.settings.set(SettingId::ScreenBorder, 0);
    r.h.keys_fast = 1;
    from_title_to_play(&mut r);
    r.advance(1_500);
    r.pass();
    // (from here the panel as Grimoire refreshes it: play's passes are fast)
    let mut p = Panel {
        quick_at: Some(r.h.clock),
        worn_at: Some(r.h.clock),
        due: r.h.redraw.map(|ms| r.h.clock + ms as i64),
        last: r.h.commands.clone(),
        ..Panel::default()
    };
    // The run ends; the results, in play's next pass, have no wallpaper yet.
    let t = r.app.run.as_mut().map(|run| run.time(r.h.clock as u32)).unwrap_or(0);
    let run = r.app.run.as_mut().expect("a run");
    let Driver::Live(s) = &mut run.driver else { panic!("a live run") };
    s.quit(t);
    let outcome = s.outcome().cloned().expect("ended");
    let stats = *s.stats();
    run.ended = Some((r.h.clock as u32 - play::ENDED_MS, EndWord::Over));
    r.app.result = Some(screens::results::Finished { outcome, stats, rank: None, replay: None, coach: None });
    let due = p.due.expect("play asks for its next pass");
    p.until(&mut r, due);
    assert_eq!(r.screen(), "results");
    assert_eq!(wall_rects(&r.h), 0);
    // Menu, tapped 1 s on: Mode select. The passes asked for, until one draws the wallpaper.
    let menu = r.item(crate::text::text(r.app.lang, Str::Menu));
    p.tap(&mut r, 1_000, menu as i32, "Menu");
    assert_eq!(r.screen(), "mode-select");
    let end = r.h.clock + 10_000;
    while wall_rects(&r.h) == 0 {
        let d = p.due.expect("a pass asked for, to draw the wallpaper");
        assert!(d < end, "the wallpaper never came");
        p.until(&mut r, d);
    }
    // 100 ms after that pass, Enter: an intro, refreshed fast, with no new gray, and fewer motifs than it has room
    // for; it asks for a pass that adds them.
    let fast = p.fast;
    p.key(&mut r, 100, keys::ENTER, "a mode opened 100 ms after the wallpaper's pass");
    assert_eq!(r.screen(), "mode-intro");
    assert_eq!(p.fast, fast + 1, "the host refreshes that pass fast");
    let kept = wall_rects(&r.h);
    assert!(r.h.redraw.is_some(), "the motifs held back are asked for");
    // Back and Enter 1.4 s apart: each within the pause of the last, fast too.
    p.key(&mut r, 1_400, keys::BACKSPACE, "Back to Mode select, 1.4 s on");
    p.key(&mut r, 1_400, keys::ENTER, "the mode again, 1.4 s on");
    p.wait(&mut r, 10_000);
    assert_eq!(p.due, None, "nothing more is asked for");
    assert!(wall_rects(&r.h) > kept, "the pass asked for adds the motifs held back ({kept} kept)");
    // Controls, every key 300 ms after the last (passes at full depth, so long after the last fast one): a capture
    // that times out in a pass asked for, and 1 s after it another, cancelled.
    p.key(&mut r, 2_100, keys::BACKSPACE, "Back to Mode select");
    p.key(&mut r, 300, keys::BACKSPACE, "Back to the Title");
    assert_eq!(r.screen(), "title");
    p.focus(&mut r, 300, 2);
    p.key(&mut r, 300, keys::ENTER, "Settings");
    p.focus(&mut r, 300, 4);
    p.key(&mut r, 300, keys::ENTER, "Controls");
    assert_eq!(r.screen(), "controls");
    p.key(&mut r, 300, keys::ENTER, "a capture");
    assert_eq!(r.screen(), "capture");
    let due = p.due.expect("the capture asks for a pass at its timeout");
    p.until(&mut r, due);
    assert_eq!(r.screen(), "controls", "the capture timed out");
    let fast = p.fast;
    p.key(&mut r, 1_000, keys::ENTER, "a capture 1 s after the last timed out");
    assert_eq!(r.screen(), "capture");
    assert_eq!(p.fast, fast + 1, "the host refreshes that pass fast");
    p.key(&mut r, 300, keys::ESC, "the capture cancelled");
    assert_eq!(r.screen(), "controls");
    // On to Looks in the same run of keys, all refreshed fast, and another wallpaper: none in that pass, which asks
    // for one at full depth that draws the new one.
    p.key(&mut r, 300, keys::BACKSPACE, "Back to Settings");
    p.focus(&mut r, 300, 2);
    p.key(&mut r, 300, keys::ENTER, "Looks");
    assert_eq!(r.screen(), "settings-page");
    let row = r.item(&settings::setting_label(r.app.lang, setting_def(SettingId::Wallpaper)));
    p.focus(&mut r, 300, row);
    let (was, fast) = (r.app.save.settings.get(SettingId::Wallpaper), p.fast);
    p.key(&mut r, 300, keys::RIGHT, "another wallpaper");
    assert_ne!(r.app.save.settings.get(SettingId::Wallpaper), was);
    assert_eq!(p.fast, fast + 1, "the host refreshes the new wallpaper's pass fast");
    assert_eq!(wall_rects(&r.h), 0, "a pass the host may refresh fast draws no new wallpaper");
    assert!(r.h.redraw.is_some());
    let due = p.due.expect("a pass at full depth asked for");
    p.until(&mut r, due);
    assert!(wall_rects(&r.h) > 0, "the new wallpaper is drawn at full depth");
    // A screen border with shades (Catedral's glass and columns), two choices on from None, in passes refreshed
    // fast (the pass asked for refreshed something): its ink at once, its shades and the motifs it no longer covers
    // held back for a pass at full depth.
    let row = r.item(&settings::setting_label(r.app.lang, setting_def(SettingId::ScreenBorder)));
    let fast = p.fast;
    p.focus(&mut r, 300, row);
    p.key(&mut r, 300, keys::RIGHT, "the Verja border");
    p.key(&mut r, 300, keys::RIGHT, "the Catedral border");
    assert_eq!(r.app.save.settings.border(), game_play::settings::Border::Catedral);
    assert!(p.fast >= fast + 3, "the host refreshes those passes fast");
    assert!(shades_of(&r.h).is_empty(), "a pass the host may refresh fast draws none of the border's shades");
    assert!(r.h.redraw.is_some());
    p.wait(&mut r, 10_000);
    assert!(!shades_of(&r.h).is_empty(), "the border's shades are drawn at full depth");
    p.wait(&mut r, 10_000);
    assert_eq!(p.due, None);
    let settled = grays_of(&r.h.commands);
    r.advance(5_000);
    r.pass();
    assert_eq!(grays_of(&r.h.commands), settled, "a pass at full depth adds nothing more");
    // (a key long after the last fast refresh is refreshed at full depth, and so are the keys after it until a pass
    // asked for refreshes something: here 30 of the passes are refreshed fast, and 8 are asked for)
    assert!(p.fast >= 25 && p.asked >= 6, "{} passes refreshed fast, {} asked for", p.fast, p.asked);
}

/// The well's pixels as a pass drew them, 1 for ink and 0 for paper, from the paper the host starts a pass on.
/// Nothing but rectangles may touch the well (no kit text, no element), but the end banner's word.
fn well_raster(l: &crate::render::layout::Layout, commands: &[Cmd], ink: i32, ended: bool) -> Vec<u8> {
    use crate::render::layout::Rect;
    let wr = l.well;
    let mut px = vec![0u8; (wr.w * wr.h) as usize];
    let mut fill = |x: i32, y: i32, w: i32, h: i32, v: u8| {
        let (x0, y0, x1, y1) = (x.max(wr.x), y.max(wr.y), (x + w).min(wr.right()), (y + h).min(wr.bottom()));
        if x0 >= x1 {
            return;
        }
        for yy in y0..y1 {
            let row = ((yy - wr.y) * wr.w) as usize;
            px[row + (x0 - wr.x) as usize..row + (x1 - wr.x) as usize].fill(v);
        }
    };
    for c in commands {
        match *c {
            Cmd::FillRect { x, y, w, h, gray } => fill(x, y, w, h, u8::from(gray == ink)),
            Cmd::OutlineRect { x, y, w, h, thickness: t, gray } => {
                let v = u8::from(gray == ink);
                fill(x, y, w, t, v);
                fill(x, y + h - t, w, t, v);
                fill(x, y, t, h, v);
                fill(x + w - t, y, t, h, v);
            }
            Cmd::KitText { x, y, w, h, .. } if ended => {
                let word = crate::render::board::curtain_word(l);
                assert!(!Rect::new(x, y, w, h).overlaps(&wr) || Rect::new(x, y, w, h) == word, "{c:?} in the well");
            }
            Cmd::KitText { x, y, w, h, .. } | Cmd::Element { x, y, w, h, .. } | Cmd::Fill { x, y, w, h, .. } => {
                assert!(!Rect::new(x, y, w, h).overlaps(&wr), "{c:?} in the well {wr:?}");
            }
            Cmd::Text { x, y, w, h, .. } => assert!(!Rect::new(x, y, w, h).overlaps(&wr), "{c:?} in the well"),
            _ => {}
        }
    }
    px
}

/// Each visible cell's pixels as a hash, bottom row first (as a shot's cells are).
fn cell_hashes(l: &crate::render::layout::Layout, px: &[u8]) -> Vec<u64> {
    let (c, rows, ww) = (l.cell, l.rows as i32, l.well.w);
    let mut out = Vec::with_capacity((rows * 10) as usize);
    for y in 0..rows {
        for x in 0..10 {
            let (x0, y0) = (x * c, (rows - 1 - y) * c);
            let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
            for yy in y0..y0 + c {
                let row = (yy * ww) as usize;
                for &v in &px[row + x0 as usize..row + (x0 + c) as usize] {
                    hash = (hash ^ u64::from(v)).wrapping_mul(0x0100_0000_01b3);
                }
            }
            out.push(hash);
        }
    }
    out
}

/// A board's cells read back from a pass's pixels: each cell matched against every value a cell can show (empty,
/// a piece's block, rubble, the ghost) and a clearing row, drawn alone in the same looks; None where a cell is
/// none of them (something else in the well).
struct CellReader {
    /// (value, each cell's hash with every cell that value), the clearing row as value 255.
    templates: Vec<(u8, Vec<u64>)>,
}

impl CellReader {
    fn new(
        l: &crate::render::layout::Layout,
        looks: &crate::render::board::BoardLooks,
        paint: crate::render::board::Paint,
    ) -> CellReader {
        use crate::render::board::{self, BoardShot};
        let mut templates = Vec::new();
        let values: Vec<u8> = [0u8, 1, 2, 3, 4, 5, 6, 7, GARBAGE, GHOST].into_iter().chain([255]).collect();
        for v in values {
            let mut shot = BoardShot { rows: l.rows, ..BoardShot::default() };
            if v == 255 {
                shot.clearing = (1u32 << l.rows) - 1;
            } else {
                shot.cells = [[v; 10]; 24];
            }
            let mut h = RecHost::new(l.body.0, l.body.1);
            board::well(&mut h, l, &shot, looks, paint);
            templates.push((v, cell_hashes(l, &well_raster(l, &h.commands, paint.ink, false))));
        }
        CellReader { templates }
    }

    fn read(&self, hashes: &[u64]) -> Vec<Option<u8>> {
        (0..hashes.len()).map(|i| self.templates.iter().find(|(_, t)| t[i] == hashes[i]).map(|(v, _)| *v)).collect()
    }
}

/// The well has no background (the owner's ruling, DESIGN.md 8.4). From Start through the countdown and two and a
/// half seconds of play with a few keys, a pause and its resume, at every play pass (the first, owed to a key and
/// refreshed at full depth, and the asked-for ones refreshed fast), at 1920x2560, 1404x1872 and the small window,
/// with the grid's lines, its dots and none: the well's pixels are exactly the grid and, cell by cell, a block, the
/// ghost or nothing. Every cell is empty while the run counts down, and the first pass that shows the piece changes
/// the piece's four cells and the ghost's four alone: nothing stood in the middle of the well (where the countdown's
/// mark stood until 0.3.0), so nothing there needs sending.
#[test]
fn the_well_is_its_grid_and_cells_alone() {
    use crate::render::board::{BoardLooks, Paint};
    use crate::render::layout::Rect;
    for (w, h) in [(1920, 2560), (1404, 1872), (1200, 900)] {
        for grid in [0u32, 1, 2] {
            let mut r = Rig::new(w, h);
            r.app.save.settings.set(SettingId::Grid, grid);
            from_title_to_play(&mut r);
            let first = Pass {
                at: r.h.clock,
                status: r.h.status_line.clone(),
                asked: r.h.redraw,
                commands: r.h.commands.clone(),
                keyed: true,
            };
            let mut passes = vec![first];
            let keys = [
                (1_250, keys::LEFT, true),
                (1_290, keys::LEFT, false),
                (1_600, keys::SPACE, true),
                (1_640, keys::SPACE, false),
                (1_900, keys::F1, true),
                (1_940, keys::F1, false),
                (2_200, keys::F1, true),
                (2_240, keys::F1, false),
            ];
            passes.extend(host_loop(&mut r, 2_600, &keys));
            let run = r.app.run.as_ref().expect("a run");
            let l = run.layout.expect("laid out");
            let lk = run.settings().looks();
            let paint = Paint::new(lk.invert);
            let looks = BoardLooks {
                skin: lk.skin,
                ghost: lk.ghost.unwrap_or(game_play::settings::GhostStyle::Outline),
                grid: lk.grid,
            };
            let reader = CellReader::new(&l, &looks, paint);
            let at = format!("{w}x{h} grid {grid}");
            let phase = |p: &Pass| p.status.split(' ').find_map(|f| f.strip_prefix("phase=")).unwrap_or("").to_string();
            let (mut counted, mut played, mut resumed) = (0, 0, false);
            let mut before: Option<(Vec<u8>, Vec<Option<u8>>)> = None;
            let mut shown_piece = false;
            for p in &passes {
                if !p.status.starts_with("screen=play") {
                    continue;
                }
                let px = well_raster(&l, &p.commands, paint.ink, false);
                let cells = reader.read(&cell_hashes(&l, &px));
                let what = format!("{at} at {} ({})", p.at, p.status);
                for (i, v) in cells.iter().enumerate() {
                    assert!(v.is_some(), "{what}: cell {} of row {} is no cell's look", i % 10, i / 10);
                }
                match phase(p).as_str() {
                    "countdown" => {
                        counted += 1;
                        assert!(cells.iter().all(|v| *v == Some(0)), "{what}: a cell drawn in the countdown");
                    }
                    "playing" => {
                        played += 1;
                        resumed |= p.keyed && sent_of(&p.status) == "all" && played > 1;
                    }
                    other => panic!("{what}: phase {other}"),
                }
                let full = cells.iter().filter(|v| !matches!(v, Some(0))).count();
                if !shown_piece && full > 0 {
                    // (the first pass with the piece: the cells of one piece in the well, the rest of it over the
                    // well as it enters above the field, the ghost's four under it, and every other pixel as the
                    // countdown left it, the middle of the well among them)
                    shown_piece = true;
                    let (was_px, was) = before.clone().expect("the countdown was drawn");
                    assert!(was.iter().all(|v| *v == Some(0)));
                    let piece: Vec<u8> = cells.iter().flatten().copied().filter(|v| (1..=7).contains(v)).collect();
                    let ghost = cells.iter().filter(|v| **v == Some(GHOST)).count();
                    assert!(
                        (1..=4).contains(&piece.len()) && piece.iter().all(|v| *v == piece[0]),
                        "{what}: {piece:?}"
                    );
                    let top = (l.rows as usize - 1) * 10;
                    let in_top = cells[top..].iter().filter(|v| (1..=7).contains(&v.unwrap_or(0))).count();
                    assert!(in_top > 0, "{what}: the piece reaches down into the top row");
                    assert_eq!((ghost, full), (4, piece.len() + 4), "{what}");
                    let c = l.cell;
                    let changed: Vec<usize> = (0..cells.len()).filter(|&i| cells[i] != was[i]).collect();
                    assert_eq!(changed.len(), piece.len() + 4, "{what}");
                    // (the old mark's square: 12 design pixels of a third of a cell, and one of paper round it)
                    let mpx = (c / 3).max(2);
                    let side = 14 * mpx;
                    let mark = Rect::new((l.well.w - side) / 2, (l.well.h - side) / 2, side, side);
                    for y in mark.y..mark.bottom() {
                        let row = (y * l.well.w) as usize;
                        let (a, b) = (row + mark.x as usize, row + mark.right() as usize);
                        assert_eq!(px[a..b], was_px[a..b], "{what}: the middle of the well changed");
                    }
                }
                before = Some((px, cells));
            }
            assert!(counted >= 2, "{at}: {counted} countdown passes");
            assert!(played >= 10 && shown_piece, "{at}: {played} play passes");
            assert!(resumed, "{at}: the resume's whole pass");
        }
    }
}

/// The results in every state, at every body size, are one block centred on the body: a new best, a place on the
/// board, no place, custom rules with the longest statistics (in Spanish), and no result at all (Menu alone, under
/// the mode's name). Where they page (the small window), they open on the result's page, Enter there plays again,
/// and Up and Down read every page with keys alone: the result, the statistics and every button; each page,
/// shorter than the frame or not, centred in it between the divider and the pager.
#[test]
fn the_results_are_centred_in_every_state_and_read_by_keys() {
    use crate::text::Str;
    for (w, h) in BODIES {
        for state in ["best", "place", "none", "custom-es", "no-result"] {
            let mut r = Rig::new(w, h);
            if state == "custom-es" {
                r.app.save.settings.set(SettingId::Language, 1);
                r.app.relang();
            }
            end_a_run(&mut r);
            let f = r.app.result.as_mut().expect("a result");
            match state {
                "place" => f.rank = Some(2),
                "none" => f.rank = None,
                "custom-es" => {
                    f.rank = None;
                    f.outcome.rules = RuleSet::Custom;
                }
                "no-result" => r.app.result = None,
                _ => {}
            }
            r.app.pos[Screen::Results as usize] = ui::Pos::WORDS_FIRST;
            r.pass();
            let at = format!("{w}x{h} {state}");
            assert_eq!(r.screen(), "results", "{at}");
            let text = |r: &Rig, s| crate::text::text(r.app.lang, s).to_string();
            let mode = play::mode_name(r.app.lang, r.app.mode).to_string();
            let titled = r.h.commands.iter().any(|c| matches!(c, Cmd::KitText { text, .. } if *text == mode));
            assert!(titled, "{at}: the mode's name over the results");
            let b = r.app.block.expect("a block");
            let (dx, dy) = (b.x + b.w / 2 - w / 2, b.y + b.h / 2 - h / 2);
            assert!(dx.abs() <= 2 && dy.abs() <= 2, "{at}: {b:?} is {dx}, {dy} off the centre");
            let items = screens::items(&r.app, &mut r.h);
            let drawn = |r: &Rig, label: &str| {
                r.h.commands.iter().any(|c| match c {
                    Cmd::KitText { text, .. } | Cmd::Element { label: text, .. } => text == label,
                    _ => false,
                })
            };
            if state == "no-result" {
                assert_eq!(items.len(), 1, "{at}");
                assert_eq!(filled(&r.h), [text(&r, Str::Menu)], "{at}");
                r.menu(MenuKey::Act);
                assert_eq!(r.screen(), "mode-select", "{at}");
                continue;
            }
            // (the result's words are on the page the results open on)
            assert!(drawn(&r, &items[0].label) && drawn(&r, &items[1].label), "{at}: the result is not shown");
            let pages = r.app.pages.clone();
            // (the small window pages them: the case the keys and the centring of each page are read on)
            assert!((w, h) != (1200, 900) || pages.count() > 1, "{at}: one page");
            if pages.count() == 1 {
                assert_eq!(filled(&r.h), [text(&r, Str::Again)], "{at}");
            } else {
                let pos = r.app.pos[Screen::Results as usize];
                assert!(pos.browsing && pages.page_of(pos.focus) == 0, "{at}: opened at {pos:?}");
                assert!(filled(&r.h).is_empty(), "{at}: nothing on the result's page is focused");
                // (each page centred in the frame, between the divider and the pager, the shorter ones too)
                let centred = |r: &Rig, page: usize| {
                    let (above, below) = ui::page_margins(&r.h.commands).expect("a page and its pager");
                    assert!((above - below).abs() <= 1, "{at}: page {page}: {above} px above, {below} below");
                };
                centred(&r, 0);
                // (Down: every page in turn, its block standing still; then Up back to the result)
                let mut seen = vec![0];
                for _ in 0..items.len() {
                    // (a key that moved nothing owes no pass: past Menu)
                    let drew = r.menu(MenuKey::Down) != 0;
                    assert_eq!(r.app.block, Some(b), "{at}: the block moved");
                    let p = r.app.pages.page_of(r.app.focus());
                    if drew {
                        centred(&r, p);
                    }
                    if seen.last() != Some(&p) {
                        seen.push(p);
                    }
                }
                assert_eq!(seen, (0..pages.count()).collect::<Vec<_>>(), "{at}: the pages Down shows");
                r.pass();
                assert_eq!(filled(&r.h), [text(&r, Str::Menu)], "{at}: Down ends on Menu");
                for _ in 0..items.len() {
                    r.menu(MenuKey::Up);
                }
                r.pass();
                assert_eq!(r.app.pages.page_of(r.app.focus()), 0, "{at}: Up comes back to the result");
                assert!(drawn(&r, &items[0].label) && drawn(&r, &items[1].label), "{at}");
            }
            // (Enter, wherever the results opened, plays again)
            r.app.pos[Screen::Results as usize] = ui::Pos::WORDS_FIRST;
            r.pass();
            r.menu(MenuKey::Act);
            assert_eq!(r.screen(), "play", "{at}: Enter on the results");
        }
    }
}

/// The first pass (DESIGN.md 8.4): a start with the countdown off, and a resume, draw the well at full depth without
/// the piece and its ghost, and the clock stands until the pass that sends them; so with Keep the board fast off,
/// where the board goes at the first pass after the settle (before 0.3.10 nothing went again: play stood still).
#[test]
fn the_piece_waits_for_the_pass_after_the_one_at_full_depth() {
    let marks = |r: &Rig| {
        let b = &r.app.run.as_ref().unwrap().shown.board;
        let all = b.cells.iter().chain(b.above.iter()).flatten();
        let ghost = all.clone().filter(|&&v| v == crate::render::board::GHOST).count();
        let piece = all.filter(|&&v| (1..=7).contains(&v)).count();
        (piece, ghost)
    };
    let unseen = |r: &Rig| r.app.run.as_ref().unwrap().unseen;
    let now = |r: &Rig| r.app.run.as_ref().unwrap().session().now();
    for pulse in [1, 0] {
        let mut r = Rig::new(1860, 2480);
        r.app.save.settings.set(SettingId::Countdown, 0);
        r.app.save.settings.set(SettingId::Pulse, pulse);
        from_title_to_play(&mut r);
        for k in 0..2 {
            let at = format!("pulse {pulse}, {}", ["the start", "the resume"][k]);
            let t0 = now(&r);
            assert_eq!(r.status_field("sent"), "all", "{at}");
            assert!(unseen(&r), "{at}");
            assert!(r.app.run.as_ref().unwrap().session().view().active.is_some(), "{at}");
            assert_eq!(marks(&r), (0, 0), "{at}: the pass at full depth draws no piece and no ghost");
            r.advance(crate::screens::play::SETTLE_MS as i64);
            r.pass();
            if pulse == 1 {
                // (the settle's pass: a pulse mark, refreshed Ui as a chain starts; the piece waits for the next)
                assert_eq!(r.status_field("sent"), "pulse", "{at}");
                assert!(unseen(&r), "{at}");
                assert_eq!(now(&r), t0, "{at}: the clock stands while the piece is unseen");
                r.advance(100);
                r.pass();
            }
            assert_eq!(r.status_field("sent"), "board", "{at}");
            assert!(!unseen(&r), "{at}");
            let (piece, ghost) = marks(&r);
            assert!(piece > 0 && ghost > 0, "{at}: {piece} cells of the piece, {ghost} of its ghost");
            assert_eq!(now(&r), t0, "{at}: the clock goes on from the pass that shows the piece");
            r.advance(400);
            r.pass();
            assert!((t0 + 350_000..=t0 + 450_000).contains(&now(&r)), "{at}: {} from {t0}", now(&r));
            // (Pause and Resume: the same again)
            assert_eq!(r.press(keys::F1), 1);
            assert_eq!(r.screen(), "pause");
            r.advance(1_000);
            r.menu(MenuKey::Act);
            assert_eq!(r.screen(), "play");
        }
    }
}

/// Finesse on the results (DESIGN.md 7.14): the clean percent and the faults as Looks > Finesse says, in the
/// player's language; none with Off.
#[test]
fn the_results_show_finesse_as_its_setting_says() {
    let results = |r: &mut Rig| {
        let items = screens::items(&r.app, &mut r.h);
        items.iter().map(|i| i.label.clone()).find(|l| l.contains(ui::SEP)).expect("the statistics")
    };
    let mut r = Rig::new(1860, 2480);
    end_a_run(&mut r);
    let f = r.app.result.as_mut().expect("a result");
    f.stats.finesse = Some(game_play::finesse::Finesse { judged: 40, faults: 3 });
    let line = results(&mut r);
    assert!(line.contains("finesse 92%") && line.contains("faults 3"), "{line}");
    for (shown, has, hasnt) in [(1, "finesse 92%", "faults"), (2, "faults 3", "finesse"), (3, "", "finesse")] {
        r.app.save.settings.set(SettingId::Finesse, shown);
        let line = results(&mut r);
        assert!(line.contains(has) && !line.contains(hasnt), "Finesse {shown}: {line}");
    }
    r.app.save.settings.set(SettingId::Finesse, 0);
    r.app.save.settings.set(SettingId::Language, 1);
    r.app.relang();
    let line = results(&mut r);
    assert!(line.contains("finesse 92%") && line.contains("fallos 3"), "{line}");
    // (a run with no count, as one resumed from before: no words for it)
    r.app.result.as_mut().unwrap().stats.finesse = None;
    assert!(!results(&mut r).contains("finesse"));
}

/// Where a mode keeps no records, nothing says a record goes to a board or is still to come: practice, calm and the
/// coach, before a run and after it, in the Arcade style too.
#[test]
fn a_mode_with_no_records_speaks_of_none() {
    use crate::text::{text, Str};
    use game_play::modes::{mode, Metric};
    use game_play::records::RuleSet;
    for lang in [0, 1] {
        for m in ModeId::ALL {
            let mut r = Rig::new(1860, 2480);
            r.app.save.settings.set(SettingId::Language, lang);
            r.app.save.settings.set(SettingId::ControlStyle, 1);
            r.app.relang();
            let l = r.app.lang;
            let said = |r: &mut Rig| {
                let labels: Vec<String> = screens::items(&r.app, &mut r.h).into_iter().map(|i| i.label).collect();
                [Str::ArcadeRules, Str::NoRecord].map(|s| labels.iter().any(|x| x.contains(text(l, s))))
            };
            let keeps = mode(m).metric != Metric::None;
            r.app.mode = m;
            r.app.go(Screen::ModeIntro);
            assert_eq!(said(&mut r), [keeps, keeps], "{m:?}: before");
            play::start(&mut r.app, &mut r.h, m);
            r.pass();
            end_a_run(&mut r);
            assert_eq!(r.app.result.as_ref().unwrap().outcome.rules, RuleSet::Arcade);
            assert_eq!(said(&mut r), [keeps, false], "{m:?}: after");
        }
    }
}
