//! The tap meter (Settings > Handling, DESIGN.md 6.2): how long the player's taps of Left and Right last, beside
//! DAS. Counted in frames, a tap shorter than DAS never slides. Taps made on their own run shorter than taps in play
//! (the owner's, 2026-12-17: often under 30 ms here, 45 to 107 ms in play), so the meter reads play: the saved runs'
//! taps, slips counted with them (`game_play::taps`), at the moment it opens. It shows the longest of them, how many
//! are as long as DAS, and offers the shortest DAS longer than every one (Set DAS to). A run whose keys came in steps
//! does not hold its taps' lengths: it is left out, and one line says how many were. Taps made here, by the keys
//! bound to Left and Right timed as play times its keys (the host's time of each key when it gives one), only show:
//! they are kept until Clear or the app quits. Esc and the other menu keys work the panel.

use game_play::clock::GameClock;
use game_play::settings::{setting_def, PlayAction, SettingId};
use game_play::taps::Taps;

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
/// The same on a body wider than tall, when it says that runs were left out: a line more than such a body's height
/// holds at `METER_W`.
const METER_WIDE: i32 = 1_400;

/// The most of the saved runs the meter reads, in bytes: a save may keep 256 KiB, and reading a KiB of a run takes some
/// 300,000 of the 30,000,000 instructions the host gives a call. (The longest single run a save keeps is 32 KiB.)
const READ_MAX: usize = 44 * 1024;

/// What the panel goes without on a body too short for all of it, the first of these first: its buttons must stand in it.
const LEAST: [Part; 4] = [Part::Help, Part::Slips, Part::Here, Part::Verdict];

/// The taps measured here, the keys of Left and Right down now, and the taps in play.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meter {
    /// Each key down now and when it went down (the app's clock, ms).
    down: Vec<(u16, u32)>,
    /// The newest taps' lengths in ms, oldest first.
    pub taps: Vec<u32>,
    /// The saved runs' taps, read when the meter opened.
    pub play: Taps,
    /// How many of `LEAST` the panel goes without on the body it was last drawn on.
    without: usize,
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

    /// The DAS offered: the shortest longer than every tap in play, slips included (none before a run is saved).
    pub fn offer(&self) -> Option<u32> {
        self.play.longest().map(das_over)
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
    /// No run saved yet.
    NoPlay,
    /// The longest tap in play, of how many.
    Play,
    /// The slips: how many, the longest.
    Slips,
    Verdict,
    /// How many saved runs are left out, their keys come in steps (`Taps::stepped`), and why.
    Stepped,
    Set(u32),
    /// The taps made here.
    Here,
    Clear,
    Back,
}

fn parts(app: &App) -> Vec<Part> {
    let m = &app.meter;
    let mut v = vec![Part::Title, Part::Help];
    match m.offer() {
        // (runs are saved, and none can be read: the line that says so stands alone)
        None if m.play.stepped > 0 => v.push(Part::Stepped),
        None => v.push(Part::NoPlay),
        Some(to) => {
            v.push(Part::Play);
            if !m.play.slips.is_empty() {
                v.push(Part::Slips);
            }
            v.push(Part::Verdict);
            if m.play.stepped > 0 {
                v.push(Part::Stepped);
            }
            if to != app.save.settings.get(SettingId::Das) {
                v.push(Part::Set(to));
            }
        }
    }
    v.push(Part::Here);
    if !m.taps.is_empty() {
        v.push(Part::Clear);
    }
    v.push(Part::Back);
    v.retain(|p| !LEAST[..m.without].contains(p));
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
            Part::NoPlay => Item::note(text(lang, Str::MeterNoPlay)).centred(),
            Part::Play => {
                let max = m.play.longest().unwrap_or(0);
                let n = m.play.count();
                Item::note(format!("{} {n} {}: {max} ms", text(lang, Str::MeterPlay), text(lang, Str::MeterTapsNoun)))
                    .centred()
            }
            Part::Slips => {
                let max = m.play.longest_slip().unwrap_or(0);
                let n = m.play.slips.len();
                Item::note(format!(
                    "{} {n}, {} {max} ms",
                    text(lang, Str::MeterSlips),
                    text(lang, Str::MeterSlipLongest)
                ))
                .centred()
            }
            Part::Verdict => {
                let reach = m.play.reaching(das);
                let words = if reach == 0 {
                    format!("{das_words} {}", text(lang, Str::MeterUnder))
                } else {
                    format!("{} {das_words}: {reach} / {}", text(lang, Str::MeterReach), m.play.count())
                };
                Item::note(words).centred()
            }
            Part::Stepped => {
                let mut words = format!(
                    "{} {}. {}",
                    text(lang, Str::MeterStepped),
                    m.play.stepped,
                    text(lang, Str::MeterSteppedWhy)
                );
                // (nothing is offered: what brings an offer)
                if m.offer().is_none() {
                    words.push(' ');
                    words.push_str(text(lang, Str::MeterPlayOn));
                }
                Item::small(words).centred()
            }
            Part::Here if m.taps.is_empty() => Item::small(text(lang, Str::MeterNone)).centred(),
            Part::Here => {
                let shown: Vec<String> = m.taps.iter().rev().take(SHOWN).rev().map(|t| t.to_string()).collect();
                Item::small(format!("{} {} ms", text(lang, Str::MeterTaps), shown.join(" "))).centred()
            }
            Part::Set(to) => {
                Item::button(format!("{} {}", text(lang, Str::MeterSet), field_words(lang, das_def, to)), true)
            }
            Part::Clear => Item::button(text(lang, Str::MeterClear), false),
            Part::Back => Item::button(text(lang, Str::Back), false),
        })
        .collect()
}

/// Opens the meter from the Handling page, its focus on Set DAS to when it is offered (else Back), and reads the
/// saved runs' taps: the newest runs that fit in `READ_MAX` together.
pub fn open(app: &mut App) {
    let mut runs: Vec<&[u8]> = app.save.replays.ids().filter_map(|(id, _)| app.save.replays.get(id)).collect();
    let mut left = READ_MAX;
    let older = runs.iter().rposition(|r| {
        let fits = r.len() <= left;
        left = left.saturating_sub(r.len());
        !fits
    });
    runs.drain(..older.map_or(0, |k| k + 1));
    app.meter.play = Taps::of(runs);
    app.pos[Screen::Meter as usize] = Pos::PRIMARY;
    app.go(Screen::Meter);
}

fn leave(app: &mut App) {
    app.meter.down.clear();
    app.go(Screen::SettingsPage);
}

pub fn draw(app: &mut App, host: &mut dyn Host, w: i32, h: i32, deco: Deco) -> Option<Rect> {
    let max_w = if w > h && app.meter.play.stepped > 0 { METER_WIDE } else { METER_W };
    let was = core::mem::take(&mut app.meter.without);
    let mut items = items(app);
    while app.meter.without < LEAST.len() && !ui::panel_fits(host, &items, w, h, max_w, deco) {
        app.meter.without += 1;
        items = self::items(app);
    }
    let pos = &mut app.pos[Screen::Meter as usize];
    // (the items are counted anew: the focus goes back to the first button)
    if app.meter.without != was {
        *pos = Pos::PRIMARY;
    }
    ui::settle(&items, pos);
    Some(ui::draw_panel(host, &items, pos, w, h, max_w, deco))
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
        // (a new tap may bring Clear: the focus goes back to the first button)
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
                app.meter.taps.clear();
                app.meter.down.clear();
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
    fn the_das_offered_is_the_shortest_in_frames_longer_than_every_tap_in_play() {
        // (a tap under six frames, 100 ms, is under DAS 100; one of 100 ms needs seven, 117 ms. Five frames are
        // 83.3 ms, which the setting names 83)
        for (tap, das) in [(10, 50), (49, 50), (50, 67), (66, 67), (67, 83), (83, 83), (91, 100), (99, 100), (100, 117)]
        {
            assert_eq!(das_over(tap), das, "a tap of {tap} ms");
            let play = Taps { taps: vec![tap], slips: Vec::new(), slides: 0, stepped: 0 };
            assert_eq!(play.reaching(das), 0, "a tap of {tap} ms is under DAS {das}");
        }
        // (DAS's range holds it)
        assert_eq!(das_over(600), 500);
        // The offer reads play, slips included, never the taps made here.
        let mut m = Meter { taps: vec![20, 25], ..Meter::default() };
        assert_eq!(m.offer(), None);
        m.play = Taps { taps: vec![40, 73], slips: vec![107, 69], slides: 9, stepped: 0 };
        assert_eq!(m.offer(), Some(117));
    }
}
