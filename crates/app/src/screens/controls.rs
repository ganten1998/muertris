//! Controls (DESIGN.md 8.3): each action with its four slots (two keys, two controller buttons) as chips; acting
//! on one opens the capture, which takes the next key pressed. The same key again clears the slot; a key bound
//! elsewhere moves here (a toast says from where); six seconds without a key go back. Reset puts the defaults back.
//! The save is written on leaving the page.

use game_play::i18n;
use game_play::settings::{Bindings, PlayAction};

use crate::abi::{role, Host};
use crate::keys;
use crate::render::layout::Rect;
use crate::screens::Screen;
use crate::text::{text, Str};
use crate::ui::{self, Deco, Ev, Item, Kind, Pos};
use crate::App;

/// How long the capture waits for a key.
pub const CAPTURE_MS: u32 = 6_000;
/// The capture's Clear and Cancel (its items 3 and 4, under its three lines).
pub const CLEAR_ID: i32 = 3;
pub const CANCEL_ID: i32 = 4;
/// The widest the capture's panel is.
const CAPTURE_W: i32 = 1_000;

/// A slot waiting for its key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capture {
    pub action: PlayAction,
    pub slot: usize,
    /// When it opened (the app's clock).
    pub since: u32,
}

/// An action's name.
pub fn action_name(lang: i18n::Lang, a: PlayAction) -> String {
    let s = i18n::text(lang, a.label());
    if s.is_empty() {
        format!("{a:?}")
    } else {
        s.to_string()
    }
}

/// A slot's name: "Key 1", "Pad 2".
fn slot_name(lang: i18n::Lang, slot: usize) -> &'static str {
    text(lang, [Str::Key1, Str::Key2, Str::Pad1, Str::Pad2][slot.min(3)])
}

pub fn items(app: &App) -> Vec<Item> {
    let lang = app.lang;
    let b = &app.save.settings.bindings;
    let mut v: Vec<Item> = PlayAction::ALL
        .iter()
        .map(|&a| {
            let chips = b.slots[a as usize].iter().map(|&c| keys::chip(c)).collect();
            Item::cursor_chips(action_name(lang, a), chips)
        })
        .collect();
    v.push(Item::small(text(lang, Str::HelpModifiers)));
    v.push(Item::button(text(lang, Str::ResetDefaults), false));
    v
}

pub fn on(app: &mut App, host: &mut dyn Host, ev: Ev) -> i32 {
    let n = PlayAction::COUNT;
    match ev {
        Ev::Back => {
            crate::screens::settings::leave(app, host);
            app.go(Screen::Settings);
            1
        }
        Ev::Part(i, slot) if i < n && slot < 4 => {
            let Some(action) = PlayAction::from_index(i as u8) else { return 0 };
            app.capture = Some(Capture { action, slot, since: host.clock_ms() as u32 });
            app.go(Screen::Capture);
            1
        }
        Ev::Act(i) if i == n + 1 => {
            app.save.settings.bindings = Bindings::defaults();
            app.dirty = true;
            1
        }
        _ => 0,
    }
}

/// Ends the capture, back on Controls.
fn done(app: &mut App) {
    app.capture = None;
    app.go(Screen::Controls);
}

/// The capture's panel: what it waits for, the slot's key now, what the capture does, Clear and Cancel.
fn capture_items(app: &App, c: Capture) -> Vec<Item> {
    let lang = app.lang;
    let head = format!("{} {}", text(lang, Str::PressFor), action_name(lang, c.action));
    let now_bound = app.save.settings.bindings.slots[c.action as usize][c.slot];
    let line = format!("{}: {}", slot_name(lang, c.slot), keys::label(now_bound));
    vec![
        Item { kind: Kind::Note { role: role::TITLE, muted: false, center: true }, label: head, enabled: true },
        Item::note(line).centred(),
        Item::small(text(lang, Str::CaptureHelp)).centred(),
        Item::button(text(lang, Str::Clear), false),
        Item::button(text(lang, Str::Cancel), false),
    ]
}

/// The capture: a centred panel. Every key binds, so no button has the focus. It asks for a pass when its time
/// runs out.
pub fn capture_draw(app: &mut App, host: &mut dyn Host, w: i32, h: i32, deco: Deco) -> Option<Rect> {
    let Some(c) = app.capture else {
        app.go(Screen::Controls);
        crate::screens::draw(app, host, w, h);
        return app.block;
    };
    let now = host.clock_ms() as u32;
    let gone = now.wrapping_sub(c.since);
    if gone >= CAPTURE_MS {
        done(app);
        crate::screens::draw(app, host, w, h);
        return app.block;
    }
    crate::screens::ask(app, host, CAPTURE_MS - gone);
    let items = capture_items(app, c);
    let none = Pos { focus: items.len(), ..Pos::default() };
    Some(ui::draw_panel(host, &items, &none, w, h, CAPTURE_W, deco))
}

/// A key while capturing: the slot takes it (or lets it go, for the key it holds). Releases are ignored, so the
/// key that opened the capture does not bind itself when it comes up.
pub fn capture_key(app: &mut App, host: &mut dyn Host, code: u16, down: bool) -> i32 {
    if !down || code == 0 {
        return 0;
    }
    let Some(c) = app.capture else { return 0 };
    // (Esc is Back everywhere: it cancels the capture, and is never bound)
    if code == keys::ESC {
        done(app);
        return 1;
    }
    let lang = app.lang;
    let b = &mut app.save.settings.bindings;
    if b.slots[c.action as usize][c.slot] == code {
        b.clear(c.action, c.slot);
    } else if let Some((from, slot)) = b.bind(c.action, c.slot, code) {
        let words = format!(
            "{} {} {} ({})",
            keys::label(code),
            text(lang, Str::MovedFrom),
            action_name(lang, from),
            slot_name(lang, slot)
        );
        host.toast(&words, 3_000);
    }
    app.dirty = true;
    done(app);
    1
}

pub fn capture_tap(app: &mut App, _host: &mut dyn Host, id: i32) -> i32 {
    match (id, app.capture) {
        (CLEAR_ID, Some(c)) => {
            app.save.settings.bindings.clear(c.action, c.slot);
            app.dirty = true;
        }
        (CANCEL_ID, _) => {}
        _ => return 0,
    }
    done(app);
    1
}
