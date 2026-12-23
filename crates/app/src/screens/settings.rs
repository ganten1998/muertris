//! Settings (DESIGN.md 7.10, 8.3): the pages, and each page made from `setting_defs()`: a toggle is a row with a
//! switch, a choice a select that steps, a number a select with "-" and "+" (Left and Right a step, Page Up and
//! Page Down the big step), and a number in milliseconds a field typed in on the number pad (`keypad`: Enter or a
//! tap opens it, a digit typed on the field opens it with that digit). Each setting's help is under it. DAS, ARR
//! and DCD show the frames they count (DESIGN.md 6.2), and the tap meter's row is under DAS's help. With the Arcade
//! control style, 180 rotation and Kicks are each a line of words that says what that style does (7.10). The save is
//! written on leaving a page.

use game_play::i18n::{self, Lang};
use game_play::settings::{page_label, setting_def, setting_defs, unit_label, Kind, Page, SettingDef, SettingId};

use crate::abi::Host;
use crate::render::digits::Num;
use crate::screens::{keypad, meter, Screen};
use crate::text::{play_or, text, Str};
use crate::ui::{Ev, Item, Pos};
use crate::App;

/// The rows of the Settings screen, in order.
const ROWS: [Str; 7] = [Str::Handling, Str::Rules, Str::Looks, Str::Screen, Str::Controls, Str::General, Str::About];

pub fn items(app: &App) -> Vec<Item> {
    ROWS.iter().map(|&s| Item::row(text(app.lang, s))).collect()
}

pub fn on(app: &mut App, _host: &mut dyn Host, ev: Ev) -> i32 {
    let page = match ev {
        Ev::Back => {
            app.go(Screen::Title);
            return 1;
        }
        Ev::Act(0) => Page::Handling,
        Ev::Act(1) => Page::Rules,
        Ev::Act(2) => Page::Looks,
        Ev::Act(3) => Page::Screen,
        Ev::Act(4) => {
            app.go(Screen::Controls);
            return 1;
        }
        Ev::Act(5) => Page::General,
        Ev::Act(6) => {
            app.about_from = Screen::Settings;
            app.go(Screen::About);
            return 1;
        }
        _ => return 0,
    };
    app.page = page;
    app.pos[Screen::SettingsPage as usize] = Pos::default();
    app.go(Screen::SettingsPage);
    1
}

/// A setting's name.
pub fn setting_label(lang: Lang, d: &SettingDef) -> String {
    let s = play_or(lang, d.label, "");
    if s.is_empty() {
        format!("{:?}", d.id)
    } else {
        s.to_string()
    }
}

/// A setting's value in words: "On", "Corners", "167 ms", "Instant".
pub fn value_words(lang: Lang, d: &SettingDef, v: u32) -> String {
    match d.kind {
        Kind::Toggle => text(lang, if v != 0 { Str::On } else { Str::Off }).to_string(),
        Kind::Choice(labels) => {
            let s = labels.get(v as usize).map_or("", |&t| play_or(lang, t, ""));
            if s.is_empty() {
                Num::of_u64(v as u64 + 1).as_str().to_string()
            } else {
                s.to_string()
            }
        }
        Kind::Number { unit, special, .. } => {
            if let Some((sv, t)) = special {
                if sv == v {
                    let s = play_or(lang, t, "");
                    if !s.is_empty() {
                        return s.to_string();
                    }
                }
            }
            match unit_label(unit).map(|t| i18n::text(lang, t)) {
                Some(u) if !u.is_empty() => format!("{v} {u}"),
                _ => format!("{v}"),
            }
        }
    }
}

/// A typed setting's value in its field: the number and "ms", and the word a special value has ("0 ms
/// (Instant)"), or the frames DAS, ARR and DCD count ("100 ms (6 frames)").
pub fn field_words(lang: Lang, d: &SettingDef, v: u32) -> String {
    let ms = unit_label(game_play::settings::Unit::Ms).map_or("ms", |t| i18n::text(lang, t));
    let words = value_words(lang, d, v);
    let frames = game_handling::frames_of(v as u64 * 1_000);
    if !words.starts_with(|c: char| c.is_ascii_digit()) {
        format!("{v} {ms} ({words})")
    } else if counts_frames(d.id) && frames > 0 {
        format!("{v} {ms} ({frames} {})", text(lang, if frames == 1 { Str::Frame } else { Str::Frames }))
    } else {
        format!("{v} {ms}")
    }
}

/// What the Arcade style does where the player's setting `d` is not read (`SettingId::set_by_arcade`): "180 rotation: a
/// left turn (Arcade)".
fn arcade_words(lang: Lang, d: &SettingDef) -> String {
    let words = text(lang, if d.id == SettingId::Kicks { Str::ArcadeKicks } else { Str::ArcadeLeftTurn });
    format!("{}: {words} ({})", setting_label(lang, d), text(lang, Str::Arcade))
}

/// Whether a setting is counted in frames in play: DAS, ARR and DCD (engine 5 on).
fn counts_frames(id: SettingId) -> bool {
    matches!(id, SettingId::Das | SettingId::Arr | SettingId::Dcd)
}

/// The item for a setting, with its value now.
pub fn setting_item(app: &App, d: &SettingDef) -> Item {
    let lang = app.lang;
    let v = app.save.settings.get(d.id);
    let label = setting_label(lang, d);
    match d.kind {
        Kind::Toggle => Item::toggle(label, v != 0),
        Kind::Choice(_) => Item::choice(label, value_words(lang, d, v)),
        Kind::Number { .. } if d.typed().is_some() => Item::field(label, field_words(lang, d, v)),
        Kind::Number { .. } => Item::number(label, value_words(lang, d, v)),
    }
}

/// A menu event on a typed setting's field: Act opens the number pad, from `from`. True when it did.
pub fn setting_open(app: &mut App, id: SettingId, ev: Ev, from: Screen) -> bool {
    if setting_def(id).typed().is_none() || !matches!(ev, Ev::Act(_)) {
        return false;
    }
    keypad::open(app, id, from);
    true
}

/// A menu event on a setting's item: steps its value (a typed one never steps: it is typed). True when it
/// changed.
pub fn setting_step(app: &mut App, id: SettingId, ev: Ev) -> bool {
    let d = setting_def(id);
    if d.typed().is_some() {
        return false;
    }
    let v = app.save.settings.get(id);
    let to = match (d.kind, ev) {
        (Kind::Toggle, Ev::Act(_) | Ev::Step(..)) => d.stepped(v, true, false),
        (_, Ev::Act(_)) => d.stepped(v, true, false),
        (_, Ev::Step(_, s)) => d.stepped(v, s > 0, false),
        (_, Ev::Big(_, s)) => d.stepped(v, s > 0, true),
        _ => return false,
    };
    if to == v {
        return false;
    }
    app.save.settings.set(id, to);
    if id == SettingId::Language {
        app.relang();
    }
    true
}

/// What each item of a settings page is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Setting(SettingId),
    /// A setting the Arcade style decides, while it is chosen.
    Arcade(SettingId),
    Help,
    Meter,
    Reset,
}

fn parts(app: &App) -> Vec<Part> {
    let mut v = Vec::new();
    let arcade = app.save.settings.arcade();
    for d in setting_defs().iter().filter(|d| d.page == app.page) {
        if arcade && d.id.set_by_arcade() {
            v.push(Part::Arcade(d.id));
            continue;
        }
        v.push(Part::Setting(d.id));
        if !play_or(app.lang, d.help, "").is_empty() {
            v.push(Part::Help);
        }
        if d.id == SettingId::Das {
            v.push(Part::Meter);
        }
    }
    v.push(Part::Reset);
    v
}

pub fn page_title(app: &App) -> String {
    let s = play_or(app.lang, page_label(app.page), "");
    if s.is_empty() {
        format!("{:?}", app.page)
    } else {
        s.to_string()
    }
}

pub fn page_items(app: &App) -> Vec<Item> {
    let lang = app.lang;
    let mut last: Option<&SettingDef> = None;
    parts(app)
        .into_iter()
        .map(|p| match p {
            Part::Setting(id) => {
                let d = setting_def(id);
                last = Some(d);
                setting_item(app, d)
            }
            Part::Arcade(id) => Item::note(arcade_words(lang, setting_def(id))),
            Part::Help => Item::small(last.map_or("", |d| play_or(lang, d.help, ""))),
            Part::Meter => Item::row(text(lang, Str::TapMeter)),
            Part::Reset => Item::button(text(lang, Str::ResetPage), false),
        })
        .collect()
}

pub fn page_on(app: &mut App, host: &mut dyn Host, ev: Ev) -> i32 {
    let parts = parts(app);
    match ev {
        Ev::Back => {
            leave(app, host);
            app.go(Screen::Settings);
            1
        }
        Ev::Act(i) | Ev::Step(i, _) | Ev::Big(i, _) | Ev::Part(i, _) => match parts.get(i) {
            Some(Part::Setting(id)) if setting_open(app, *id, ev, Screen::SettingsPage) => 1,
            Some(Part::Setting(id)) if setting_step(app, *id, ev) => {
                app.dirty = true;
                // (the control style changes the rows over its own: the focus stays on it)
                if let Some(i) = self::parts(app).iter().position(|p| *p == Part::Setting(*id)) {
                    app.pos[Screen::SettingsPage as usize].focus = i;
                }
                1
            }
            Some(Part::Meter) if matches!(ev, Ev::Act(_)) => {
                meter::open(app);
                1
            }
            Some(Part::Reset) if matches!(ev, Ev::Act(_)) => {
                app.save.settings.reset_page(app.page);
                app.relang();
                app.dirty = true;
                // (the control style reset brings its rows back over this one: the focus stays on it)
                if let Some(i) = self::parts(app).iter().position(|p| *p == Part::Reset) {
                    app.pos[Screen::SettingsPage as usize].focus = i;
                }
                1
            }
            _ => 0,
        },
        _ => 0,
    }
}

/// A key on a settings page before the menu keys: a digit typed on a typed setting's field opens the number pad
/// with that digit.
pub fn page_digit(app: &mut App, host: &mut dyn Host, code: u16) -> Option<i32> {
    let parts = parts(app);
    let Some(Part::Setting(id)) = parts.get(app.focus()).copied() else { return None };
    setting_def(id).typed()?;
    let d = keypad::digit_of(host, code, app.mods)?;
    keypad::open_typing(app, id, Screen::SettingsPage, d);
    Some(1)
}

/// Leaving a page that changed: the save written (no run is live in a menu).
pub fn leave(app: &mut App, host: &mut dyn Host) {
    if app.dirty {
        crate::persist::write(host, &mut app.save);
        app.dirty = false;
    }
}

/// The help string of a setting, for tests and the help screen.
pub fn help(lang: Lang, id: SettingId) -> &'static str {
    play_or(lang, setting_def(id).help, "")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_lists_its_settings_and_a_reset() {
        let mut app = App::new();
        for page in [Page::Handling, Page::Rules, Page::Looks, Page::Screen, Page::General] {
            app.page = page;
            let items = page_items(&app);
            let n = setting_defs().iter().filter(|d| d.page == page).count();
            assert!(n > 0, "{page:?}");
            // (and Reset, and on Handling the tap meter's row)
            let more = if page == Page::Handling { 2 } else { 1 };
            assert_eq!(items.iter().filter(|i| i.focusable()).count(), n + more, "{page:?}");
        }
    }

    /// With the Arcade style chosen, 180 rotation and Kicks are said in words, which nothing can focus or change; every
    /// other row is the player's, as in the Standard style, and the two come back with it as they were.
    #[test]
    fn arcade_decides_two_rows_and_the_rest_stay_the_players() {
        let mut app = App::new();
        app.save.settings.set(SettingId::HalfTurns, 0);
        let shown = |app: &mut App, page: Page| {
            app.page = page;
            page_items(app)
        };
        let before = [Page::Handling, Page::Rules].map(|p| shown(&mut app, p));
        for (lang, words) in [
            (Lang::En, ["180 rotation: a left turn (Arcade)", "Kicks: a column right, or else left (Arcade)"]),
            (
                Lang::Es,
                [
                    "Rotación de 180: una rotación a la izquierda (Arcade)",
                    "Rebotes: una columna a la derecha o, si no cabe, a la izquierda (Arcade)",
                ],
            ),
        ] {
            app.lang = lang;
            app.save.settings.set(SettingId::ControlStyle, 0);
            let theirs = [Page::Handling, Page::Rules].map(|p| shown(&mut app, p).len());
            app.save.settings.set(SettingId::ControlStyle, 1);
            let rows = shown(&mut app, Page::Rules);
            let said: Vec<_> = rows.iter().filter(|i| i.label.ends_with(" (Arcade)")).collect();
            assert_eq!(said.iter().map(|i| &i.label[..]).collect::<Vec<_>>(), words);
            assert!(said.iter().all(|i| !i.focusable()));
            for (page, n) in [(Page::Handling, theirs[0]), (Page::Rules, theirs[1] - 2)] {
                // (a row less for each help line that goes with the two)
                assert_eq!(shown(&mut app, page).len(), n, "{page:?}");
                let rows = parts(&app);
                let settings = setting_defs().iter().filter(|d| d.page == page && !d.id.set_by_arcade());
                for d in settings {
                    let at = rows.iter().position(|p| *p == Part::Setting(d.id)).expect("the player's own row");
                    let v = app.save.settings.get(d.id);
                    let mut h = crate::abi::RecHost::new(1404, 1872);
                    if d.typed().is_none() && d.id != SettingId::ControlStyle {
                        let by = if v == 0 { 1 } else { -1 };
                        page_on(&mut app, &mut h, Ev::Step(at, by));
                        assert_ne!(app.save.settings.get(d.id), v, "{:?}", d.id);
                        app.save.settings.set(d.id, v);
                    }
                }
            }
        }
        app.lang = Lang::En;
        app.save.settings.set(SettingId::ControlStyle, 0);
        assert_eq!([Page::Handling, Page::Rules].map(|p| shown(&mut app, p)), before);
    }

    #[test]
    fn steps_follow_the_kind() {
        let mut app = App::new();
        // (a setting in milliseconds is typed, never stepped)
        let das = app.save.settings.get(SettingId::Das);
        assert!(!setting_step(&mut app, SettingId::Das, Ev::Step(0, 1)));
        assert!(!setting_step(&mut app, SettingId::Das, Ev::Big(0, -1)));
        assert_eq!(app.save.settings.get(SettingId::Das), das);
        let sdf = app.save.settings.get(SettingId::Sdf);
        assert!(setting_step(&mut app, SettingId::Sdf, Ev::Step(0, 1)));
        assert!(app.save.settings.get(SettingId::Sdf) > sdf);
        assert!(setting_step(&mut app, SettingId::Sdf, Ev::Big(0, -1)));
        let ghost = app.save.settings.get(SettingId::Ghost);
        assert!(setting_step(&mut app, SettingId::Ghost, Ev::Act(0)));
        assert_ne!(app.save.settings.get(SettingId::Ghost), ghost);
        // (the language changes the app's at once)
        assert!(setting_step(&mut app, SettingId::Language, Ev::Act(0)));
        assert_eq!(app.lang, Lang::Es);
    }

    #[test]
    fn typed_settings_are_fields_with_their_milliseconds() {
        let mut app = App::new();
        app.page = Page::Handling;
        let items = page_items(&app);
        let fields: Vec<String> = items
            .iter()
            .filter_map(|i| match &i.kind {
                crate::ui::Kind::Field { value } => Some(value.clone()),
                _ => None,
            })
            .collect();
        // (DAS, ARR and DCD, at their defaults, with the frames they count)
        assert_eq!(fields, ["100 ms (6 frames)", "0 ms (Instant)", "0 ms"]);
        assert!(!items.iter().any(|i| matches!(&i.kind, crate::ui::Kind::Number { value } if value.ends_with("ms"))));
        // (ARR 0 says what 0 is; any whole value shows as it is)
        let arr = setting_def(SettingId::Arr);
        assert_eq!(field_words(Lang::En, arr, 0), "0 ms (Instant)");
        assert_eq!(field_words(Lang::En, arr, 37), "37 ms (3 frames)");
        assert_eq!(field_words(Lang::En, arr, 10), "10 ms (1 frame)");
        assert_eq!(field_words(Lang::Es, arr, 33), "33 ms (2 fotogramas)");
        assert_eq!(field_words(Lang::Es, setting_def(SettingId::Das), 70), "70 ms (5 fotogramas)");
        // (lock delay and the other rules count time as it is, not frames)
        assert_eq!(field_words(Lang::Es, setting_def(SettingId::LockDelay), 1234), "1234 ms");
    }
}
