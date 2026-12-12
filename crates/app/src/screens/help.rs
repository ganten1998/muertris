//! Help (DESIGN.md 8.3): how to leave, the keys and the controller, what a Kindle needs, which Grimoire pairs some
//! Bluetooth keyboards, why Shift and Ctrl are not the defaults, the modes in a line each, and that there is no
//! sound.

use game_play::modes::{modes, short_description};

use crate::abi::Host;
use crate::screens::{play, Screen};
use crate::text::{play_or, text, Str};
use crate::ui::{Ev, Item};
use crate::App;

pub fn items(app: &App) -> Vec<Item> {
    let l = app.lang;
    let mut v = Vec::with_capacity(24);
    for s in [Str::HelpLeave, Str::HelpKeys, Str::HelpPad, Str::HelpKindle, Str::HelpBluetooth, Str::HelpModifiers] {
        v.push(Item::note(text(l, s)));
    }
    v.push(Item::heading(text(l, Str::Modes)));
    for m in modes() {
        let d = play_or(l, short_description(m.id), "");
        v.push(Item::small(format!("{}: {}", play::mode_name(l, m.id), d)));
    }
    v.push(Item::note(text(l, Str::HelpSound)));
    v.push(Item::row("package", text(l, Str::About)));
    v
}

pub fn on(app: &mut App, _host: &mut dyn Host, ev: Ev) -> i32 {
    match ev {
        Ev::Back => {
            app.go(Screen::Title);
            1
        }
        Ev::Act(_) => {
            app.about_from = Screen::Help;
            app.go(Screen::About);
            1
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_says_what_design_asks() {
        let app = App::new();
        let all: String = items(&app).iter().map(|i| i.label.clone()).collect::<Vec<_>>().join(" ");
        assert!(all.contains("Settings > Shortcuts"));
        assert!(all.contains("Shift and Ctrl"));
        assert!(all.contains("C and Z"));
        assert!(all.contains("Esc"));
        assert!(all.contains("two-finger"));
        assert!(all.to_lowercase().contains("no sound"));
        assert!(all.contains("Bluetooth") && all.contains("Grimoire 2.4"));
        assert!(all.contains("hold Select to restart"));
    }
}
