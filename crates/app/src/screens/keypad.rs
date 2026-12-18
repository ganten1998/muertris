//! The number pad (DESIGN.md 8.3, 8.8): a setting in milliseconds typed in, any whole number in its range.
//!
//! A centred panel: the setting's name, a field with the digits typed, the range under it, the keys 1 to 9,
//! Delete, 0 and OK in a grid of three, and Cancel across the foot. It opens on the value as it is, whose digits
//! the first digit typed replaces.
//!
//! - A paired keyboard types digits (`key_char`, so the row of digits and the keypad both), Backspace deletes,
//!   Enter sets the value, Esc cancels.
//! - Touch: a tap on a key presses it; a tap on the field empties it.
//! - The arrows or a controller's D-pad move the focus over the keys; Space or the controller's A (South)
//!   presses the focused key, B (East) cancels, X (West) deletes and Start sets the value.
//!
//! A value out of the setting's range (or none) is refused: the line under the field says the range, and the pad
//! stays open. A value in range is set (the save is written when the settings page is left), and the pad goes
//! back where it was opened from.

use game_play::settings::{setting_def, SettingId};

use crate::abi::{flags, role, style, Host};
use crate::keys::{self, MenuKey};
use crate::render::layout::Rect;
use crate::screens::settings::setting_label;
use crate::screens::Screen;
use crate::text::{text, Str};
use crate::ui::{self, Deco, Item, Pos, Sizes};
use crate::App;

/// The keys' hit regions (and focus) in order: the digits 1 to 9 (0 to 8), Delete, 0, OK, Cancel.
pub const DELETE_ID: i32 = 9;
pub const ZERO_ID: i32 = 10;
pub const OK_ID: i32 = 11;
pub const CANCEL_ID: i32 = 12;
/// The field's hit region: a tap empties it.
pub const FIELD_ID: i32 = 13;
/// How many keys the pad has.
pub const KEYS: usize = 13;
/// The widest a key is.
const KEY_W: i32 = 300;
/// The lowest a key is: on a short body (a small window inside a screen border) the keys give up their height
/// before the pad leaves the room it has.
const KEY_H_MIN: i32 = 48;

/// A value being typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub id: SettingId,
    pub digits: String,
    /// The digits are the value as it was: the first digit typed takes their place.
    pub fresh: bool,
    /// The last OK was refused: the value is out of the range, or there is none.
    pub refused: bool,
    /// Where the pad goes back to.
    pub from: Screen,
}

impl Entry {
    pub fn new(id: SettingId, value: u32, from: Screen) -> Entry {
        Entry { id, digits: value.to_string(), fresh: true, refused: false, from }
    }

    /// The setting's range: (least, most).
    pub fn range(&self) -> (u32, u32) {
        setting_def(self.id).typed().unwrap_or((0, 9_999))
    }

    /// The most digits the value takes: as many as the most it may be (so a value past it can be typed, to be
    /// refused, but never an endless one).
    fn max_digits(&self) -> usize {
        self.range().1.to_string().len()
    }

    /// A digit typed or pressed.
    pub fn digit(&mut self, d: u8) {
        if self.fresh || self.digits == "0" {
            self.digits.clear();
        }
        self.fresh = false;
        self.refused = false;
        if self.digits.len() < self.max_digits() {
            self.digits.push(char::from(b'0' + d.min(9)));
        }
    }

    /// The last digit taken back (all of them, while they are the value as it was).
    pub fn delete(&mut self) {
        if self.fresh {
            self.digits.clear();
        } else {
            self.digits.pop();
        }
        self.fresh = false;
        self.refused = false;
    }

    pub fn clear(&mut self) {
        self.digits.clear();
        self.fresh = false;
        self.refused = false;
    }

    /// The value typed, when it is in the range.
    pub fn value(&self) -> Option<u32> {
        let v: u32 = self.digits.parse().ok()?;
        let (lo, hi) = self.range();
        (lo..=hi).contains(&v).then_some(v)
    }
}

/// Opens the pad for `id` from the screen `from`, on the value as it is.
pub fn open(app: &mut App, id: SettingId, from: Screen) {
    let v = app.save.settings.get(id);
    app.keypad = Some(Entry::new(id, v, from));
    app.pos[Screen::Keypad as usize] = Pos::default();
    app.go(Screen::Keypad);
}

/// Opens the pad for `id` with `d` typed in it: a digit typed on a setting's field.
pub fn open_typing(app: &mut App, id: SettingId, from: Screen, d: u8) {
    open(app, id, from);
    if let Some(e) = &mut app.keypad {
        e.digit(d);
    }
}

/// A key's label.
fn label(lang: game_play::i18n::Lang, k: usize) -> String {
    match k {
        0..=8 => (k + 1).to_string(),
        9 => text(lang, Str::Delete).to_string(),
        10 => "0".to_string(),
        11 => text(lang, Str::Ok).to_string(),
        _ => text(lang, Str::Cancel).to_string(),
    }
}

/// The line under the field: the range, or that the value is out of it.
pub fn range_line(lang: game_play::i18n::Lang, e: &Entry) -> String {
    let (lo, hi) = e.range();
    let to = text(lang, Str::RangeTo);
    let head = text(lang, if e.refused { Str::OutOfRange } else { Str::RangeFrom });
    format!("{head} {lo} {to} {hi} ms")
}

/// The field's words: the digits as the setting's field shows a value (with the frames DAS counts), or none (the
/// hint, the value as it was, shows).
fn field_text(lang: game_play::i18n::Lang, e: &Entry) -> String {
    match e.digits.parse::<u32>() {
        _ if e.digits.is_empty() => String::new(),
        Ok(v) => crate::screens::settings::field_words(lang, setting_def(e.id), v),
        Err(_) => format!("{} ms", e.digits),
    }
}

pub fn draw(app: &mut App, host: &mut dyn Host, w: i32, h: i32, deco: Deco) -> Option<Rect> {
    let Some(e) = app.keypad.clone() else {
        app.go(Screen::SettingsPage);
        crate::screens::draw(app, host, w, h);
        return app.block;
    };
    let lang = app.lang;
    let s = Sizes::read(host).inside(deco.inset(w, h));
    let focus = app.pos[Screen::Keypad as usize].focus.min(KEYS - 1);
    let d = setting_def(e.id);
    // The panel: three keys across at most KEY_W each.
    let cw = ui::block_w(w, h, &s).min(3 * KEY_W + 2 * s.gap);
    let (_, room) = ui::block_room(w, h, cw, &s);
    let key_w = (cw - 2 * s.gap) / 3;
    let help = Item::small(text(lang, Str::KeypadKeys)).centred();
    let help_h = ui::height(host, &help, cw, &s);
    let top = s.line_title + s.gap + s.field_h + s.row_gap + s.line_body + s.gap;
    // (five rows of keys as tall as the kit's rows, shorter on a short body; the help under them when it fits)
    let keys_room = room - top;
    let key_h = ((keys_room - 4 * s.row_gap) / 5).clamp(KEY_H_MIN, s.row_h);
    let keys_h = 5 * key_h + 4 * s.row_gap;
    let with_help = top + keys_h + s.gap + help_h <= room;
    let ch = top + keys_h + if with_help { s.gap + help_h } else { 0 };
    let b = ui::block(w, h, cw, ch, &s);
    ui::draw_block(host, &b, deco, false, &s);
    let (x, mut y) = (b.inner.x, b.inner.y);
    host.kit_text(x, y, cw, s.line_title, &setting_label(lang, d), role::TITLE, flags::CENTER | flags::FIT);
    y += s.line_title + s.gap;
    let was = crate::screens::settings::field_words(lang, d, app.save.settings.get(e.id));
    host.field(FIELD_ID, x, y, cw, s.field_h, &field_text(lang, &e), &was);
    y += s.field_h + s.row_gap;
    let tone = if e.refused { 0 } else { flags::TONE_MUTED };
    host.kit_text(x, y, cw, s.line_body, &range_line(lang, &e), role::BODY, flags::CENTER | tone);
    y += s.line_body + s.gap;
    for k in 0..KEYS {
        let st = if k == focus { style::SELECTED } else { style::PLAIN };
        let (kx, kw) = if k == CANCEL_ID as usize { (x, cw) } else { (x + (k as i32 % 3) * (key_w + s.gap), key_w) };
        let ky = y + (k as i32 / 3) * (key_h + s.row_gap);
        host.button(k as i32, kx, ky, kw, key_h, &label(lang, k), "", st);
    }
    y += keys_h + s.gap;
    if with_help {
        host.kit_text(x, y, cw, help_h, &help.label, role::SMALL, flags::CENTER | flags::WRAP | flags::TONE_MUTED);
    }
    Some(b.frame)
}

/// The focus after an arrow: over the grid of three, Cancel under the middle column.
pub fn moved(focus: usize, k: MenuKey) -> usize {
    let cancel = CANCEL_ID as usize;
    let (row, col) = if focus >= cancel { (4, 1) } else { (focus / 3, focus % 3) };
    match k {
        MenuKey::Up if row == 4 => 3 * 3 + col,
        MenuKey::Up if row > 0 => focus - 3,
        MenuKey::Down if row == 3 => cancel,
        MenuKey::Down if row < 3 => focus + 3,
        MenuKey::Left if row < 4 && col > 0 => focus - 1,
        MenuKey::Right if row < 4 && col < 2 => focus + 1,
        _ => focus,
    }
}

/// Presses key `k` of the pad. Nonzero when a pass is owed.
fn press(app: &mut App, host: &mut dyn Host, k: usize) -> i32 {
    let Some(e) = &mut app.keypad else { return 0 };
    match k {
        0..=8 => e.digit(k as u8 + 1),
        9 => e.delete(),
        10 => e.digit(0),
        11 => return commit(app, host),
        _ => cancel(app),
    }
    1
}

/// OK: the value set and the pad closed, or refused and the pad left open.
pub fn commit(app: &mut App, _host: &mut dyn Host) -> i32 {
    let Some(e) = &mut app.keypad else { return 0 };
    match e.value() {
        Some(v) => {
            let (id, from) = (e.id, e.from);
            app.save.settings.set(id, v);
            app.dirty = true;
            app.keypad = None;
            app.go(from);
        }
        None => e.refused = true,
    }
    1
}

/// Cancel: nothing changes.
pub fn cancel(app: &mut App) {
    let from = app.keypad.take().map_or(Screen::SettingsPage, |e| e.from);
    app.go(from);
}

/// A key on the pad (`mods` the modifiers it came with, for the character it types).
pub fn key(app: &mut App, host: &mut dyn Host, code: u16, down: bool) -> i32 {
    if !down || app.keypad.is_none() {
        return 0;
    }
    let focus = app.pos[Screen::Keypad as usize].focus.min(KEYS - 1);
    match code {
        keys::ENTER | keys::KP_ENTER | keys::PAD_START => return commit(app, host),
        keys::ESC | keys::PAD_EAST => {
            cancel(app);
            return 1;
        }
        keys::BACKSPACE | keys::DELETE | keys::PAD_WEST => return press(app, host, DELETE_ID as usize),
        keys::SPACE | keys::PAD_SOUTH => return press(app, host, focus),
        _ => {}
    }
    let arrow = match code {
        keys::UP | keys::PAD_UP => Some(MenuKey::Up),
        keys::DOWN | keys::PAD_DOWN => Some(MenuKey::Down),
        keys::LEFT | keys::PAD_LEFT => Some(MenuKey::Left),
        keys::RIGHT | keys::PAD_RIGHT => Some(MenuKey::Right),
        _ => None,
    };
    if let Some(k) = arrow {
        let to = moved(focus, k);
        if to == focus {
            return 0;
        }
        app.pos[Screen::Keypad as usize].focus = to;
        return 1;
    }
    match digit_of(host, code, app.mods) {
        Some(d) => {
            if let Some(e) = &mut app.keypad {
                e.digit(d);
            }
            1
        }
        None => 0,
    }
}

/// The digit a key types with those modifiers, if it types one.
pub fn digit_of(host: &mut dyn Host, code: u16, mods: i32) -> Option<u8> {
    let c = host.key_char(code as i32, mods);
    (i32::from(b'0')..=i32::from(b'9')).contains(&c).then(|| (c - i32::from(b'0')) as u8)
}

/// A tap on the pad: a key pressed (and focused), or the field emptied.
pub fn tap(app: &mut App, host: &mut dyn Host, id: i32) -> i32 {
    match id {
        FIELD_ID => {
            if let Some(e) = &mut app.keypad {
                e.clear();
            }
            1
        }
        0..=12 => {
            app.pos[Screen::Keypad as usize].focus = id as usize;
            press(app, host, id as usize)
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn digits_replace_the_value_then_add_up_to_its_width() {
        let mut e = Entry::new(SettingId::Das, 133, Screen::SettingsPage);
        assert_eq!(e.value(), Some(133));
        e.digit(2);
        assert_eq!(e.digits, "2");
        e.digit(0);
        e.digit(7);
        e.digit(9);
        // (DAS is 50 to 500: three digits at most)
        assert_eq!(e.digits, "207");
        assert_eq!(e.value(), Some(207));
        e.delete();
        assert_eq!(e.digits, "20");
        assert_eq!(e.value(), None, "20 is under 50");
        let mut z = Entry::new(SettingId::EntryDelay, 0, Screen::SettingsPage);
        z.digit(0);
        z.digit(7);
        assert_eq!(z.digits, "7", "no leading zero");
        let mut f = Entry::new(SettingId::LockDelay, 500, Screen::SettingsPage);
        f.delete();
        assert_eq!(f.digits, "", "the value as it was goes at once");
        assert_eq!(f.value(), None);
    }

    #[test]
    fn the_focus_moves_over_the_grid() {
        assert_eq!(moved(0, MenuKey::Up), 0);
        assert_eq!(moved(0, MenuKey::Right), 1);
        assert_eq!(moved(2, MenuKey::Right), 2);
        assert_eq!(moved(4, MenuKey::Down), 7);
        assert_eq!(moved(9, MenuKey::Down), 12);
        assert_eq!(moved(11, MenuKey::Down), 12);
        assert_eq!(moved(12, MenuKey::Up), 10);
        assert_eq!(moved(12, MenuKey::Left), 12);
        assert_eq!(moved(10, MenuKey::Left), 9);
    }

    /// The line under the keys names every controller button the pad takes (`key`): the D-pad, A, X, B and Start.
    #[test]
    fn the_help_names_every_controller_button() {
        use game_play::i18n::Lang;
        let en = text(Lang::En, Str::KeypadKeys);
        for w in ["D-pad moves", "A presses", "X deletes", "B cancels", "Start sets"] {
            assert!(en.contains(w), "{w}: {en}");
        }
        let es = text(Lang::Es, Str::KeypadKeys);
        for w in ["cruceta mueve", "A pulsa", "X borra", "B cancela", "Start fija"] {
            assert!(es.contains(w), "{w}: {es}");
        }
    }

    #[test]
    fn keys_are_labelled() {
        use game_play::i18n::Lang;
        let labels: Vec<String> = (0..KEYS).map(|k| label(Lang::En, k)).collect();
        assert_eq!(labels, ["1", "2", "3", "4", "5", "6", "7", "8", "9", "Delete", "0", "OK", "Cancel"]);
        assert_eq!(label(Lang::Es, 11), "Aceptar");
    }
}
