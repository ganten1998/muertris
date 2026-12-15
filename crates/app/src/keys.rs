//! Key codes (Linux evdev, as Grimoire passes them: DESIGN.md 2.3), their names for display, and the fixed keys
//! menus use.

pub const ESC: u16 = 1;
pub const BACKSPACE: u16 = 14;
pub const TAB: u16 = 15;
pub const ENTER: u16 = 28;
pub const LEFT_CTRL: u16 = 29;
pub const LEFT_SHIFT: u16 = 42;
pub const SPACE: u16 = 57;
pub const F1: u16 = 59;
pub const KP_ENTER: u16 = 96;
pub const UP: u16 = 103;
pub const PAGE_UP: u16 = 104;
pub const LEFT: u16 = 105;
pub const RIGHT: u16 = 106;
pub const DOWN: u16 = 108;
pub const PAGE_DOWN: u16 = 109;
pub const DELETE: u16 = 111;

// A controller's buttons (codes 288 to 767; the hat decodes to the D-pad codes).
pub const PAD_SOUTH: u16 = 304;
pub const PAD_EAST: u16 = 305;
pub const PAD_NORTH: u16 = 307;
pub const PAD_WEST: u16 = 308;
pub const PAD_L1: u16 = 310;
pub const PAD_R1: u16 = 311;
pub const PAD_L2: u16 = 312;
pub const PAD_R2: u16 = 313;
pub const PAD_SELECT: u16 = 314;
pub const PAD_START: u16 = 315;
pub const PAD_UP: u16 = 544;
pub const PAD_DOWN: u16 = 545;
pub const PAD_LEFT: u16 = 546;
pub const PAD_RIGHT: u16 = 547;
pub const PAD_LT: u16 = 766;
pub const PAD_RT: u16 = 767;

/// What a key means in a menu. Menus use these fixed keys, never the bindings (DESIGN.md 8.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    Act,
    Back,
}

pub fn menu_key(code: u16) -> Option<MenuKey> {
    Some(match code {
        UP | PAD_UP => MenuKey::Up,
        DOWN | PAD_DOWN => MenuKey::Down,
        LEFT | PAD_LEFT => MenuKey::Left,
        RIGHT | PAD_RIGHT => MenuKey::Right,
        PAGE_UP => MenuKey::PageUp,
        PAGE_DOWN => MenuKey::PageDown,
        ENTER | KP_ENTER | SPACE | PAD_SOUTH | PAD_START => MenuKey::Act,
        // (Esc reaches the app only on a Grimoire that passes it to apps that ask: package.yaml's spec)
        ESC | BACKSPACE | PAD_EAST => MenuKey::Back,
        _ => return None,
    })
}

/// A code's name for the Controls page: the keys of a keyboard and a controller's buttons; anything else is
/// "Key" and its number (see `label`).
pub fn name(code: u16) -> Option<&'static str> {
    const ROW1: [&str; 12] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "-", "="];
    const ROW2: [&str; 12] = ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P", "[", "]"];
    const ROW3: [&str; 12] = ["A", "S", "D", "F", "G", "H", "J", "K", "L", ";", "'", "`"];
    const ROW4: [&str; 11] = ["\\", "Z", "X", "C", "V", "B", "N", "M", ",", ".", "/"];
    const FKEYS: [&str; 10] = ["F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10"];
    const KEYPAD: [&str; 13] =
        ["KP 7", "KP 8", "KP 9", "KP -", "KP 4", "KP 5", "KP 6", "KP +", "KP 1", "KP 2", "KP 3", "KP 0", "KP ."];
    Some(match code {
        0 => "-",
        ESC => "Esc",
        2..=13 => ROW1[(code - 2) as usize],
        BACKSPACE => "Backspace",
        TAB => "Tab",
        16..=27 => ROW2[(code - 16) as usize],
        ENTER => "Enter",
        LEFT_CTRL => "Ctrl",
        30..=41 => ROW3[(code - 30) as usize],
        LEFT_SHIFT => "Shift",
        43..=53 => ROW4[(code - 43) as usize],
        54 => "Right Shift",
        55 => "KP *",
        56 => "Alt",
        SPACE => "Space",
        58 => "Caps Lock",
        59..=68 => FKEYS[(code - 59) as usize],
        69 => "Num Lock",
        70 => "Scroll Lock",
        71..=83 => KEYPAD[(code - 71) as usize],
        87 => "F11",
        88 => "F12",
        KP_ENTER => "KP Enter",
        97 => "Right Ctrl",
        98 => "KP /",
        100 => "Right Alt",
        102 => "Home",
        UP => "Up",
        PAGE_UP => "Page Up",
        LEFT => "Left",
        RIGHT => "Right",
        107 => "End",
        DOWN => "Down",
        PAGE_DOWN => "Page Down",
        110 => "Insert",
        DELETE => "Delete",
        119 => "Pause",
        125 => "Meta",
        126 => "Right Meta",
        127 => "Menu",
        PAD_SOUTH => "South",
        PAD_EAST => "East",
        306 => "C",
        PAD_NORTH => "North",
        PAD_WEST => "West",
        309 => "Z",
        PAD_L1 => "L1",
        PAD_R1 => "R1",
        PAD_L2 => "L2",
        PAD_R2 => "R2",
        PAD_SELECT => "Select",
        PAD_START => "Start",
        316 => "Home",
        317 => "L3",
        318 => "R3",
        PAD_UP => "D-pad Up",
        PAD_DOWN => "D-pad Down",
        PAD_LEFT => "D-pad Left",
        PAD_RIGHT => "D-pad Right",
        PAD_LT => "LT",
        PAD_RT => "RT",
        _ => return None,
    })
}

/// A code's name, or "Key 123" for one without.
pub fn label(code: u16) -> String {
    match name(code) {
        Some(n) => n.to_string(),
        None => format!("Key {code}"),
    }
}

/// A code's name short enough for a chip of the Controls page, where four share a row: seven letters at most, so
/// "D-pad Right" does not end in an ellipsis. The capture screen and its toast keep the whole name (`label`).
pub fn chip(code: u16) -> String {
    let short = match code {
        BACKSPACE => "Bksp",
        54 => "R Shift",
        58 => "Caps",
        69 => "Num Lk",
        70 => "Scr Lk",
        KP_ENTER => "KP Ent",
        97 => "R Ctrl",
        100 => "R Alt",
        PAGE_UP => "Pg Up",
        PAGE_DOWN => "Pg Dn",
        126 => "R Meta",
        PAD_UP => "D-Up",
        PAD_DOWN => "D-Down",
        PAD_LEFT => "D-Left",
        PAD_RIGHT => "D-Right",
        _ => return label(code),
    };
    short.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cover_the_keyboard_and_the_pad() {
        assert_eq!(name(19), Some("R"));
        assert_eq!(name(2), Some("1"));
        assert_eq!(name(11), Some("0"));
        assert_eq!(name(44), Some("Z"));
        assert_eq!(name(53), Some("/"));
        assert_eq!(name(68), Some("F10"));
        assert_eq!(name(83), Some("KP ."));
        assert_eq!(name(PAD_LEFT), Some("D-pad Left"));
        assert_eq!(label(400), "Key 400");
        // (every default binding has a name)
        for slots in game_play::settings::Bindings::defaults().slots {
            for c in slots {
                assert!(name(c).is_some(), "{c}");
            }
        }
    }

    #[test]
    fn chip_names_are_seven_letters_at_most() {
        for code in 0..=767u16 {
            let c = chip(code);
            assert!(c.chars().count() <= 7, "{code}: {c}");
        }
        assert_eq!(chip(PAD_RIGHT), "D-Right");
        assert_eq!(chip(SPACE), "Space");
    }

    #[test]
    fn menus_use_fixed_keys() {
        assert_eq!(menu_key(ENTER), Some(MenuKey::Act));
        assert_eq!(menu_key(KP_ENTER), Some(MenuKey::Act));
        assert_eq!(menu_key(SPACE), Some(MenuKey::Act));
        assert_eq!(menu_key(ESC), Some(MenuKey::Back));
        assert_eq!(menu_key(BACKSPACE), Some(MenuKey::Back));
        assert_eq!(menu_key(PAD_EAST), Some(MenuKey::Back));
        assert_eq!(menu_key(PAD_START), Some(MenuKey::Act));
        assert_eq!(menu_key(PAGE_DOWN), Some(MenuKey::PageDown));
    }
}
