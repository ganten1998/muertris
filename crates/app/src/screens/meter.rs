//! The tap meter (Settings > Handling, DESIGN.md 6.2): how long the player's taps of Left and Right last, beside
//! DAS. Counted in frames, a tap shorter than DAS never slides, so the meter shows the newest taps, the longest, how
//! many are as long as DAS, and offers the shortest DAS longer than every one (Set DAS to). The keys bound to Left
//! and Right measure, timed as play times its keys (the host's time of each key when it gives one); Esc and the
//! other menu keys work the panel. The taps are kept until Clear or the app quits.

use game_play::clock::GameClock;
use game_play::settings::{setting_def, PlayAction, SettingId};

use crate::abi::{role, Host};
use crate::keys::{self, menu_key, MenuKey};
use crate::render::layout::Rect;
use crate::screens::settings::{field_words, setting_label};
use crate::screens::Screen;
use crate::text::{text, Str};
use crate::ui::{self, Deco, Ev, Item, Kind, Pos};
use crate::App;

/// How many taps the meter keeps, the newest.
pub const TAPS: usize = 20;
/// How many of them it shows.
const SHOWN: usize = 8;
/// The widest the panel is.
const METER_W: i32 = 1_000;

/// The taps measured, and the keys of Left and Right down now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meter {
    /// Each key down now and when it went down (the app's clock, ms).
    down: Vec<(u16, u32)>,
    /// The newest taps' lengths in ms, oldest first.
    pub taps: Vec<u32>,
}

impl Meter {
    /// A key of Left or Right went down or came up at `t` (the app's clock, ms). True when a tap ended. A key
    /// already down does not go down again (a keyboard's repeats), and a key let go that the meter did not see go
    /// down (the key that opened it) is no tap; nor is a press longer than the clock's longest gap.
    pub fn key(&mut self, code: u16, down: bool, t: u32) -> bool {
        if down {
            if !self.down.iter().any(|k| k.0 == code) {
                self.down.push((code, t));
            }
            return false;
        }
        let Some(i) = self.down.iter().position(|k| k.0 == code) else { return false };
        let (_, t0) = self.down.swap_remove(i);
        let held = t.wrapping_sub(t0);
        if held > GameClock::MAX_GAP_MS {
            return false;
        }
        if self.taps.len() == TAPS {
            self.taps.remove(0);
        }
        self.taps.push(held);
        true
    }

    pub fn longest(&self) -> Option<u32> {
        self.taps.iter().copied().max()
    }

    /// How many taps are as long as a DAS of `das_ms`, counted in frames: those that may slide.
    pub fn reaching(&self, das_ms: u32) -> usize {
        let frames = game_handling::frames_of(das_ms as u64 * 1_000);
        self.taps.iter().filter(|&&t| t as u64 * game_handling::FRAME_HZ >= frames * 1_000).count()
    }
}

/// The shortest DAS, in whole milliseconds, longer than a tap of `ms` counted in frames: the fewest frames that
/// last longer than the tap, as the setting names them (100 ms is six frames), held to DAS's range. A tap of `ms`
/// never charges it.
pub fn das_over(ms: u32) -> u32 {
    let frames = ms as u64 * game_handling::FRAME_HZ / 1_000 + 1;
    let v = (frames * 1_000 + game_handling::FRAME_HZ / 2) / game_handling::FRAME_HZ;
    let (lo, hi) = setting_def(SettingId::Das).typed().unwrap_or((50, 500));
    (v as u32).clamp(lo, hi)
}

/// What each item of the panel is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Title,
    Help,
    Taps,
    Longest,
    Verdict,
    Set(u32),
    Clear,
    Back,
}

fn parts(app: &App) -> Vec<Part> {
    let mut v = vec![Part::Title, Part::Help, Part::Taps];
    if let Some(max) = app.meter.longest() {
        v.extend([Part::Longest, Part::Verdict]);
        let to = das_over(max);
        if to != app.save.settings.get(SettingId::Das) {
            v.push(Part::Set(to));
        }
        v.push(Part::Clear);
    }
    v.push(Part::Back);
    v
}

/// The panel's items (`screens::items` lists them for tests and the bot; the meter draws itself).
pub fn items(app: &App) -> Vec<Item> {
    let lang = app.lang;
    let m = &app.meter;
    let das_def = setting_def(SettingId::Das);
    let das = app.save.settings.get(SettingId::Das);
    let das_words = format!("{} {}", setting_label(lang, das_def), field_words(lang, das_def, das));
    parts(app)
        .into_iter()
        .map(|p| match p {
            Part::Title => Item {
                kind: Kind::Note { role: role::TITLE, muted: false, center: true },
                label: text(lang, Str::TapMeter).to_string(),
                enabled: true,
            },
            Part::Help => Item::small(text(lang, Str::MeterHelp)).centred(),
            Part::Taps if m.taps.is_empty() => Item::note(text(lang, Str::MeterNone)).centred(),
            Part::Taps => {
                let shown: Vec<String> = m.taps.iter().rev().take(SHOWN).rev().map(|t| t.to_string()).collect();
                Item::note(format!("{} {} ms", text(lang, Str::MeterTaps), shown.join(" "))).centred()
            }
            Part::Longest => {
                let max = m.longest().unwrap_or(0);
                Item::note(format!("{} {}: {max} ms", text(lang, Str::MeterLongest), m.taps.len())).centred()
            }
            Part::Verdict => {
                let reach = m.reaching(das);
                let words = if reach == 0 {
                    format!("{das_words} {}", text(lang, Str::MeterUnder))
                } else {
                    format!("{} {das_words}: {reach} / {}", text(lang, Str::MeterReach), m.taps.len())
                };
                Item::note(words).centred()
            }
            Part::Set(to) => {
                Item::button(format!("{} {}", text(lang, Str::MeterSet), field_words(lang, das_def, to)), true)
            }
            Part::Clear => Item::button(text(lang, Str::MeterClear), false),
            Part::Back => Item::button(text(lang, Str::Back), false),
        })
        .collect()
}

/// Opens the meter from the Handling page, its focus on Back (or on Set DAS to, once there are taps).
pub fn open(app: &mut App) {
    app.pos[Screen::Meter as usize] = Pos::PRIMARY;
    app.go(Screen::Meter);
}

fn leave(app: &mut App) {
    app.meter.down.clear();
    app.go(Screen::SettingsPage);
}

pub fn draw(app: &mut App, host: &mut dyn Host, w: i32, h: i32, deco: Deco) -> Option<Rect> {
    let items = items(app);
    let pos = &mut app.pos[Screen::Meter as usize];
    ui::settle(&items, pos);
    Some(ui::draw_panel(host, &items, pos, w, h, METER_W, deco))
}

/// A key on the meter: a key bound to Left or Right measures (`at` its own time, 0 when the host does not say);
/// Esc leaves; the other keys work the panel as menu keys.
pub fn key(app: &mut App, host: &mut dyn Host, code: u16, down: bool, at: u32) -> i32 {
    if code == 0 {
        return 0;
    }
    if matches!(app.save.settings.bindings.lookup(code), Some(PlayAction::Left | PlayAction::Right)) {
        let now = host.clock_ms() as u32;
        // (the host's own time of the key when it gives one, as play takes it: `screens::play::Run::key_time`)
        let t = if at != 0 && now.wrapping_sub(at) <= GameClock::MAX_GAP_MS { at } else { now };
        if !app.meter.key(code, down, t) {
            return 0;
        }
        // (a new tap may bring Set DAS to: the focus goes to it)
        app.pos[Screen::Meter as usize] = Pos::PRIMARY;
        return 1;
    }
    if !down {
        return 0;
    }
    if code == keys::ESC {
        leave(app);
        return 1;
    }
    let Some(k) = menu_key(code) else { return 0 };
    let items = items(app);
    let pos = &mut app.pos[Screen::Meter as usize];
    ui::settle(&items, pos);
    let ev = if k == MenuKey::Back { Ev::Back } else { ui::key(&items, pos, &ui::Pages::default(), k) };
    on(app, ev)
}

/// A tap on one of the panel's buttons (its item's index).
pub fn tap(app: &mut App, _host: &mut dyn Host, id: i32) -> i32 {
    let items = items(app);
    let ev = ui::tap(&items, &mut app.pos[Screen::Meter as usize], &ui::Pages::default(), id);
    on(app, ev)
}

fn on(app: &mut App, ev: Ev) -> i32 {
    let parts = parts(app);
    match ev {
        Ev::Moved => 1,
        Ev::Back => {
            leave(app);
            1
        }
        Ev::Act(i) => match parts.get(i) {
            Some(&Part::Set(to)) => {
                app.save.settings.set(SettingId::Das, to);
                app.dirty = true;
                app.pos[Screen::Meter as usize] = Pos::PRIMARY;
                1
            }
            Some(Part::Clear) => {
                app.meter = Meter::default();
                app.pos[Screen::Meter as usize] = Pos::PRIMARY;
                1
            }
            Some(Part::Back) => {
                leave(app);
                1
            }
            _ => 0,
        },
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_is_a_press_and_its_release_and_the_newest_are_kept() {
        let mut m = Meter::default();
        // (a release the meter did not see go down is no tap; a key down again is a repeat)
        assert!(!m.key(105, false, 10));
        assert!(!m.key(105, true, 100));
        assert!(!m.key(105, true, 130));
        assert!(m.key(105, false, 164));
        assert_eq!(m.taps, [64]);
        // (two keys at once, each its own tap)
        m.key(105, true, 200);
        m.key(106, true, 220);
        assert!(m.key(106, false, 291));
        assert!(m.key(105, false, 300));
        assert_eq!(m.taps, [64, 71, 100]);
        // (a press longer than the clock's longest gap is not a tap)
        m.key(105, true, 1_000);
        assert!(!m.key(105, false, 4_000));
        for i in 0..TAPS as u32 {
            m.key(105, true, 10_000 + 1_000 * i);
            m.key(105, false, 10_050 + 1_000 * i);
        }
        assert_eq!(m.taps, [50; TAPS]);
    }

    #[test]
    fn the_das_offered_is_the_shortest_in_frames_longer_than_every_tap() {
        // (a tap under six frames, 100 ms, is under DAS 100; one of 100 ms needs seven, 117 ms. Five frames are
        // 83.3 ms, which the setting names 83)
        for (tap, das) in [(10, 50), (49, 50), (50, 67), (66, 67), (67, 83), (83, 83), (91, 100), (99, 100), (100, 117)]
        {
            assert_eq!(das_over(tap), das, "a tap of {tap} ms");
            let m = Meter { down: Vec::new(), taps: vec![tap] };
            assert_eq!(m.reaching(das), 0, "a tap of {tap} ms is under DAS {das}");
        }
        // (DAS's range holds it)
        assert_eq!(das_over(600), 500);
        // (DAS 70 counts five frames, 83.3 ms: a tap of 84 ms reaches it, one of 83 does not)
        let m = Meter { down: Vec::new(), taps: vec![57, 64, 83, 84, 99, 100, 101] };
        assert_eq!((m.reaching(70), m.reaching(84), m.reaching(100), m.reaching(117)), (4, 2, 2, 0));
    }
}
