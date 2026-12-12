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
        BACKSPACE | PAD_EAST => MenuKey::Back,
        _ => return None,
    })
}

/// A code's name for the Controls page. Placeholder (lane L4): the common keys only; others show as a number.
pub fn name(code: u16) -> Option<&'static str> {
    Some(match code {
        0 => "-",
        ESC => "Esc",
        BACKSPACE => "Backspace",
        TAB => "Tab",
        ENTER => "Enter",
        LEFT_CTRL => "Ctrl",
        LEFT_SHIFT => "Shift",
        SPACE => "Space",
        F1 => "F1",
        UP => "Up",
        LEFT => "Left",
        RIGHT => "Right",
        DOWN => "Down",
        16 => "Q",
        17 => "W",
        18 => "E",
        19 => "R",
        20 => "T",
        21 => "Y",
        22 => "U",
        23 => "I",
        24 => "O",
        25 => "P",
        30 => "A",
        31 => "S",
        32 => "D",
        33 => "F",
        34 => "G",
        35 => "H",
        36 => "J",
        37 => "K",
        38 => "L",
        44 => "Z",
        45 => "X",
        46 => "C",
        47 => "V",
        48 => "B",
        49 => "N",
        50 => "M",
        PAD_SOUTH => "South",
        PAD_EAST => "East",
        PAD_NORTH => "North",
        PAD_WEST => "West",
        PAD_L1 => "L1",
        PAD_R1 => "R1",
        PAD_L2 => "L2",
        PAD_R2 => "R2",
        PAD_SELECT => "Select",
        PAD_START => "Start",
        PAD_UP => "Pad Up",
        PAD_DOWN => "Pad Down",
        PAD_LEFT => "Pad Left",
        PAD_RIGHT => "Pad Right",
        PAD_LT => "LT",
        PAD_RT => "RT",
        _ => return None,
    })
}
