//! The Title (DESIGN.md 8.3): the wordmark (`brand::LOGO`, drawn by the cell banner), a double rule and the main
//! rows, short and centred as every menu's buttons are, the whole one block centred on the body in the ornate
//! frame, the wallpaper and the screen border around it.

use crate::abi::{style, Host};
use crate::brand;
use crate::keys::MenuKey;
use crate::render::layout::Rect;
use crate::render::{banner, ornaments};
use crate::screens::{play, Screen};
use crate::text::{text, Str};
use crate::ui::{self, Deco};
use crate::App;

/// The largest cell of the wordmark: Grimoire's Grimacs banner's.
pub const LOGO_CELL: i32 = 24;
/// The smallest cell the wordmark keeps before the rows give up their height for it.
const LOGO_CELL_MIN: i32 = 10;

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

/// The Title's pass; returns its block's frame.
pub fn draw(app: &mut App, host: &mut dyn Host, w: i32, h: i32, deco: Deco) -> Rect {
    let s = ui::Sizes::read(host).inside(deco.inset(w, h));
    let rows = items(app);
    let cw = ui::block_w(w, h, &s);
    let (_, room) = ui::block_room(w, h, cw, &s);
    // (the rows as short as every menu's buttons, centred, their labels centred: ui::button_w)
    let bw = ui::button_w(host, rows.iter().map(|it| text(app.lang, it.label())), cw, &s);
    let bx = (w - bw) / 2;
    let pos = &mut app.pos[Screen::Title as usize];
    pos.focus = pos.focus.min(rows.len() - 1);
    let focus = pos.focus;
    let t = ornaments::frame_unit(w, h).min(4);
    let between = s.gap + 3 * t + 2 * s.gap;
    let n = rows.len() as i32;
    // The rows as tall as the kit's, else lower on a short body; the wordmark as large as the rest leaves it.
    let mut fit = (s.row_h, s.row_gap, 2);
    for (each, gap) in [(s.row_h, s.row_gap), (s.row_h.min(90), s.row_gap), (s.row_h.min(80), s.row_gap / 2)] {
        let rows_h = n * each + (n - 1) * gap;
        let cell = banner::fit(brand::LOGO, cw, room - rows_h - between, LOGO_CELL);
        fit = (each, gap, cell);
        if cell >= LOGO_CELL_MIN {
            break;
        }
    }
    let (each, gap, cell) = fit;
    let (lw, lh) = banner::size(brand::LOGO, cell);
    let rows_h = n * each + (n - 1) * gap;
    let b = ui::block(w, h, cw, lh + between + rows_h, &s);
    ui::draw_block(host, &b, deco, false, &s);
    let mut y = b.inner.y;
    // (its axis, the centre jewel, on the body's middle: `brand::LOGO_AXIS`. Where the wordmark is as wide as the
    // block's room, the swash's last column, which reaches a cell further right than the word, may stand up to half
    // a cell into the block's padding for it; its shades at full depth, or where the last pass drew them:
    // `screens::draw` keeps where the banner went)
    let most = (b.inner.right() - lw + (cell + 1) / 2).max(b.inner.x);
    let x = (w / 2 - brand::LOGO_AXIS * cell / 2).clamp(b.inner.x, most);
    let at = (x, y, cell);
    app.logo_at = Some(at);
    banner::draw(host, brand::LOGO, at.0, at.1, cell, deco.shades(at));
    y += lh + s.gap;
    // (a rule as wide as the rows, under the wordmark)
    y += ornaments::rule(host, bx, y, bw, t, s.ink) + 2 * s.gap;
    // (each a kit button with its label alone, which both themes centre, as every menu's plain rows are drawn)
    for (i, item) in rows.into_iter().enumerate() {
        let st = if i == focus { style::SELECTED } else { style::PLAIN };
        host.button(i as i32, bx, y, bw, each, text(app.lang, item.label()), "", st);
        y += each + gap;
    }
    b.frame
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
        // (Back on the Title is Leave: the app's first screen has nothing behind it but Grimoire)
        MenuKey::Back => return act(app, host, Item::Leave),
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
