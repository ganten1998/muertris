//! The Title: the calavera, the name, a papel picado rule and the main rows (DESIGN.md 8.3).

use crate::abi::{flags, metric, role, style, Host};
use crate::brand;
use crate::render::ornaments;
use crate::screens::Screen;
use crate::text::{text, Str};
use crate::App;

/// What a Title row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Continue,
    Play,
    Records,
    Settings,
    Help,
    Leave,
}

impl Item {
    fn label(self) -> Str {
        match self {
            Item::Continue => Str::Continue,
            Item::Play => Str::Play,
            Item::Records => Str::Records,
            Item::Settings => Str::Settings,
            Item::Help => Str::Help,
            Item::Leave => Str::Leave,
        }
    }

    /// A Grimoire icon name for the row.
    fn icon(self) -> &'static str {
        match self {
            Item::Continue | Item::Play => "gamepad",
            Item::Records => "library",
            Item::Settings => "gear",
            Item::Help => "eye",
            Item::Leave => "home",
        }
    }
}

/// The rows, in order: Continue only when a run is suspended.
pub fn items(app: &App) -> Vec<Item> {
    let mut v = Vec::with_capacity(6);
    if app.save.suspended.is_some() {
        v.push(Item::Continue);
    }
    v.extend([Item::Play, Item::Records, Item::Settings, Item::Help, Item::Leave]);
    v
}

pub fn draw(app: &App, host: &mut dyn Host, w: i32, h: i32) {
    let m = host.metric(metric::MARGIN);
    let gap = host.metric(metric::GAP);
    let row_gap = host.metric(metric::ROW_GAP);
    let ink = host.metric(metric::GRAY_INK);
    // (the mark about a twentieth of the body's width, in whole design pixels)
    let px = (w.min(h) / 20 / 12).max(2);
    let mut y = m;
    ornaments::calavera(host, (w - 12 * px) / 2, y, px, ink);
    y += 12 * px + gap;
    y += host.kit_text(m, y, w - 2 * m, 0, brand::NAME, role::DISPLAY, flags::CENTER) + gap;
    y += ornaments::papel_picado(host, m, y, w - 2 * m, px, ink) + 2 * gap;
    for (i, item) in items(app).into_iter().enumerate() {
        let st = if i == app.focus { style::SELECTED } else { style::PLAIN };
        y += host.row(i as i32, m, y, w - 2 * m, 0, item.icon(), text(app.lang, item.label()), st, -1) + row_gap;
    }
}

/// What acting on a row does: the next screen, or None to stay (Leave closes the app).
pub fn act(app: &mut App, host: &mut dyn Host, item: Item) -> Option<Screen> {
    match item {
        Item::Continue => Some(Screen::Pause),
        Item::Play => Some(Screen::ModeSelect),
        Item::Records => Some(Screen::Records),
        Item::Settings => Some(Screen::Settings),
        Item::Help => Some(Screen::Help),
        Item::Leave => {
            crate::persist::write(host, &mut app.save);
            host.close();
            None
        }
    }
}
