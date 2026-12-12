//! The Title: the calavera, the name, a papel picado rule and the main rows (DESIGN.md 8.3).

use crate::abi::{flags, metric, role, style, Host};
use crate::brand;
use crate::keys::MenuKey;
use crate::render::ornaments;
use crate::screens::{play, Screen};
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
            Item::Leave => "",
        }
    }
}

/// The rows, in order: Continue only when a run is suspended.
pub fn items(app: &App) -> Vec<Item> {
    let mut v = Vec::with_capacity(6);
    if app.save.suspended.is_some() || app.run.as_ref().is_some_and(|r| r.ended.is_none()) {
        v.push(Item::Continue);
    }
    v.extend([Item::Play, Item::Records, Item::Settings, Item::Help, Item::Leave]);
    v
}

pub fn draw(app: &mut App, host: &mut dyn Host, w: i32, h: i32) {
    let m = host.metric(metric::MARGIN);
    let gap = host.metric(metric::GAP);
    let row_gap = host.metric(metric::ROW_GAP);
    let ink = host.metric(metric::GRAY_INK);
    let rows = items(app);
    let pos = &mut app.pos[Screen::Title as usize];
    pos.focus = pos.focus.min(rows.len() - 1);
    // (the mark about a twentieth of the body's width, in whole design pixels)
    let px = (w.min(h) / 20 / 12).max(2);
    let mut y = m;
    ornaments::calavera(host, (w - 12 * px) / 2, y, px, ink);
    y += 12 * px + gap;
    y += host.kit_text(m, y, w - 2 * m, 0, brand::NAME, role::DISPLAY, flags::CENTER) + gap;
    y += ornaments::papel_picado(host, m, y, w - 2 * m, px, ink) + 2 * gap;
    // (on a short body the rows are lower)
    let row_h = if y + rows.len() as i32 * (118 + row_gap) > h - m { 90 } else { 0 };
    for (i, item) in rows.into_iter().enumerate() {
        let st = if i == pos.focus { style::SELECTED } else { style::PLAIN };
        y += host.row(i as i32, m, y, w - 2 * m, row_h, item.icon(), text(app.lang, item.label()), st, -1) + row_gap;
    }
}

/// A menu key on the Title.
pub fn key(app: &mut App, host: &mut dyn Host, k: MenuKey) -> i32 {
    let rows = items(app);
    let pos = &mut app.pos[Screen::Title as usize];
    match k {
        MenuKey::Up if pos.focus > 0 => pos.focus -= 1,
        MenuKey::Down if pos.focus + 1 < rows.len() => pos.focus += 1,
        MenuKey::Act => {
            let Some(&item) = rows.get(pos.focus) else { return 0 };
            return act(app, host, item);
        }
        _ => return 0,
    }
    1
}

/// A tap on a row of the Title.
pub fn tap(app: &mut App, host: &mut dyn Host, id: i32) -> i32 {
    let rows = items(app);
    let Some(&item) = usize::try_from(id).ok().and_then(|i| rows.get(i)) else { return 0 };
    app.pos[Screen::Title as usize].focus = id as usize;
    act(app, host, item)
}

/// What acting on a row does; nonzero when a pass is owed (Leave closes the app, which saves at `app_stop`).
pub fn act(app: &mut App, host: &mut dyn Host, item: Item) -> i32 {
    match item {
        Item::Continue => play::continue_run(app, host),
        Item::Play => app.go(Screen::ModeSelect),
        Item::Records => {
            app.records_from = Screen::Title;
            app.go(Screen::Records);
        }
        Item::Settings => app.go(Screen::Settings),
        Item::Help => app.go(Screen::Help),
        Item::Leave => {
            host.close();
            return 0;
        }
    }
    1
}
