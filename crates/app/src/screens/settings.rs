//! Settings (DESIGN.md 7.10, 8.3): the pages, and each page made from `setting_defs()`: a toggle is a row with a
//! switch, a choice a select that steps, a number a select with "-" and "+" (Left and Right a step, Page Up and
//! Page Down the big step). Each setting's help is under it. The save is written on leaving a page.

use game_play::i18n::{self, Lang};
use game_play::settings::{page_label, setting_def, setting_defs, unit_label, Kind, Page, SettingDef, SettingId};

use crate::abi::Host;
use crate::render::digits::Num;
use crate::screens::Screen;
use crate::text::{play_or, text, Str};
use crate::ui::{Ev, Item, Pos};
use crate::App;

/// The rows of the Settings screen, in order.
const ROWS: [(Str, &str); 7] = [
    (Str::Handling, "gamepad"),
    (Str::Rules, "notebook"),
    (Str::Looks, "image"),
    (Str::Screen, "eye"),
    (Str::Controls, "gamepad"),
    (Str::General, "language"),
    (Str::About, "package"),
];

pub fn items(app: &App) -> Vec<Item> {
    ROWS.iter().map(|&(s, icon)| Item::row(icon, text(app.lang, s))).collect()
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

/// The item for a setting, with its value now.
pub fn setting_item(app: &App, d: &SettingDef) -> Item {
    let lang = app.lang;
    let v = app.save.settings.get(d.id);
    let label = setting_label(lang, d);
    match d.kind {
        Kind::Toggle => Item::toggle(label, v != 0),
        Kind::Choice(_) => Item::choice(label, value_words(lang, d, v)),
        Kind::Number { .. } => Item::number(label, value_words(lang, d, v)),
    }
}

/// A menu event on a setting's item: steps its value. True when it changed.
pub fn setting_step(app: &mut App, id: SettingId, ev: Ev) -> bool {
    let d = setting_def(id);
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
    Help,
    Reset,
}

fn parts(app: &App) -> Vec<Part> {
    let mut v = Vec::new();
    for d in setting_defs().iter().filter(|d| d.page == app.page) {
        v.push(Part::Setting(d.id));
        if !play_or(app.lang, d.help, "").is_empty() {
            v.push(Part::Help);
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
            Part::Help => Item::small(last.map_or("", |d| play_or(lang, d.help, ""))),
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
            Some(Part::Setting(id)) => {
                if setting_step(app, *id, ev) {
                    app.dirty = true;
                    1
                } else {
                    0
                }
            }
            Some(Part::Reset) if matches!(ev, Ev::Act(_)) => {
                app.save.settings.reset_page(app.page);
                app.relang();
                app.dirty = true;
                1
            }
            _ => 0,
        },
        _ => 0,
    }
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
            assert_eq!(items.iter().filter(|i| i.focusable()).count(), n + 1, "{page:?}");
        }
    }

    #[test]
    fn steps_follow_the_kind() {
        let mut app = App::new();
        let das = app.save.settings.get(SettingId::Das);
        assert!(setting_step(&mut app, SettingId::Das, Ev::Step(0, 1)));
        assert!(app.save.settings.get(SettingId::Das) > das);
        assert!(setting_step(&mut app, SettingId::Das, Ev::Big(0, -1)));
        let ghost = app.save.settings.get(SettingId::Ghost);
        assert!(setting_step(&mut app, SettingId::Ghost, Ev::Act(0)));
        assert_ne!(app.save.settings.get(SettingId::Ghost), ghost);
        // (the language changes the app's at once)
        assert!(setting_step(&mut app, SettingId::Language, Ev::Act(0)));
        assert_eq!(app.lang, Lang::Es);
    }
}
