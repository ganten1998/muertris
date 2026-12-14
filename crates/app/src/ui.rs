//! Menus with the package kit (DESIGN.md 8.8): a screen describes its items, and this module lays them out in
//! pages under a header, draws them as Grimoire's own elements (rows with switches, selects, chips, buttons, words)
//! and turns the fixed menu keys and taps into what the screen should do.
//!
//! Hit regions: item `i` is id `i`; a part of it (a "-" or "+" beside a number, one chip of a line) is
//! `SUB + i * 16 + part`; the header's Back and the pager's arrows have ids of their own.

use crate::abi::{flags, metric, role, style, Host};
use crate::keys::MenuKey;

pub const BACK_ID: i32 = 990;
pub const PREV_ID: i32 = 991;
pub const NEXT_ID: i32 = 992;
pub const SUB: i32 = 1_000;

/// The id of part `part` of item `i`.
pub const fn sub_id(i: usize, part: usize) -> i32 {
    SUB + (i as i32) * 16 + part as i32
}

/// What an item is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A row that opens or does something, drawn as a short button with its label centred (the Title's rows, the
    /// mode list, the settings' pages, a record); with a switch, a toggle as long as the column, its label at the
    /// left and the switch at the right.
    Row {
        switch: Option<bool>,
    },
    /// A choice: Enter or a tap steps on, Left and Right step either way.
    Choice {
        value: String,
    },
    /// A number, with "-" and "+" beside it: Left and Right a step, Page Up and Page Down the big step.
    Number {
        value: String,
    },
    /// A line of chips after its label. `sel`: the chip filled (the value chosen). `cursor`: Left and Right move
    /// among the chips (Enter acts on the one under the cursor) instead of choosing.
    Chips {
        chips: Vec<String>,
        sel: Option<usize>,
        cursor: bool,
    },
    Button {
        primary: bool,
    },
    /// Words, never focused. `role` is the kit's text role; `center` centres its lines in the column.
    Note {
        role: i32,
        muted: bool,
        center: bool,
    },
    /// A big number or word, centred (the results).
    Big,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub kind: Kind,
    pub label: String,
    pub enabled: bool,
}

impl Item {
    pub fn row(label: impl Into<String>) -> Item {
        Item { kind: Kind::Row { switch: None }, label: label.into(), enabled: true }
    }
    pub fn toggle(label: impl Into<String>, on: bool) -> Item {
        Item { kind: Kind::Row { switch: Some(on) }, label: label.into(), enabled: true }
    }
    pub fn choice(label: impl Into<String>, value: impl Into<String>) -> Item {
        Item { kind: Kind::Choice { value: value.into() }, label: label.into(), enabled: true }
    }
    pub fn number(label: impl Into<String>, value: impl Into<String>) -> Item {
        Item { kind: Kind::Number { value: value.into() }, label: label.into(), enabled: true }
    }
    pub fn chips(label: impl Into<String>, chips: Vec<String>, sel: Option<usize>) -> Item {
        Item { kind: Kind::Chips { chips, sel, cursor: false }, label: label.into(), enabled: true }
    }
    pub fn cursor_chips(label: impl Into<String>, chips: Vec<String>) -> Item {
        Item { kind: Kind::Chips { chips, sel: None, cursor: true }, label: label.into(), enabled: true }
    }
    pub fn button(label: impl Into<String>, primary: bool) -> Item {
        Item { kind: Kind::Button { primary }, label: label.into(), enabled: true }
    }
    pub fn note(label: impl Into<String>) -> Item {
        Item { kind: Kind::Note { role: role::BODY, muted: false, center: false }, label: label.into(), enabled: true }
    }
    pub fn small(label: impl Into<String>) -> Item {
        Item { kind: Kind::Note { role: role::SMALL, muted: true, center: false }, label: label.into(), enabled: true }
    }
    pub fn heading(label: impl Into<String>) -> Item {
        Item { kind: Kind::Note { role: role::LABEL, muted: false, center: false }, label: label.into(), enabled: true }
    }
    pub fn big(label: impl Into<String>) -> Item {
        Item { kind: Kind::Big, label: label.into(), enabled: true }
    }
    pub fn disabled(mut self) -> Item {
        self.enabled = false;
        self
    }
    /// Words centred in the column, as the buttons are (a mode's line under its row, the results).
    pub fn centred(mut self) -> Item {
        if let Kind::Note { center, .. } = &mut self.kind {
            *center = true;
        }
        self
    }

    /// Whether the focus can rest on it.
    pub fn focusable(&self) -> bool {
        self.enabled && !matches!(self.kind, Kind::Note { .. } | Kind::Big)
    }
}

/// Where a menu's focus is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Pos {
    pub focus: usize,
    /// The chip under the cursor in a line of cursor chips.
    pub sub: usize,
    /// The pager turned to a page: `focus` is that page's first item, focusable or not (a page of words alone
    /// can be shown). The next key puts the focus on a focusable item again.
    pub browsing: bool,
}

/// What a key or a tap asks of the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ev {
    /// Nothing to do, nothing to draw.
    None,
    /// The focus moved: draw again.
    Moved,
    /// Act on item i (Enter, a tap).
    Act(usize),
    /// Part `p` of item i: a chip, or a "-" (1) or "+" (2) beside a number.
    Part(usize, usize),
    /// Step item i by a step either way.
    Step(usize, i32),
    /// Step item i by the big step either way.
    Big(usize, i32),
    Back,
}

/// The first focusable item at or after `from` going `dir` (1 or -1), if any.
fn next_focusable(items: &[Item], from: isize, dir: isize) -> Option<usize> {
    let mut i = from;
    while i >= 0 && (i as usize) < items.len() {
        if items[i as usize].focusable() {
            return Some(i as usize);
        }
        i += dir;
    }
    None
}

/// Puts the focus on a focusable item (the nearest after it, else before), for a list that changed.
pub fn settle(items: &[Item], pos: &mut Pos) {
    if pos.browsing {
        pos.focus = pos.focus.min(items.len().saturating_sub(1));
        return;
    }
    let f = pos.focus.min(items.len().saturating_sub(1)) as isize;
    pos.focus = next_focusable(items, f, 1).or_else(|| next_focusable(items, f, -1)).unwrap_or(0);
    if let Some(Item { kind: Kind::Chips { chips, .. }, .. }) = items.get(pos.focus) {
        pos.sub = pos.sub.min(chips.len().saturating_sub(1));
    }
}

/// A menu key on a list of items.
pub fn key(items: &[Item], pos: &mut Pos, k: MenuKey) -> Ev {
    if pos.browsing {
        // (from a page the pager turned to: the first item that can be focused from its top)
        pos.browsing = false;
        settle(items, pos);
        if matches!(k, MenuKey::Up | MenuKey::Down) {
            return Ev::Moved;
        }
    }
    settle(items, pos);
    let Some(item) = items.get(pos.focus) else {
        return if k == MenuKey::Back { Ev::Back } else { Ev::None };
    };
    let i = pos.focus;
    let moved = |pos: &mut Pos, to: Option<usize>| match to {
        Some(t) if t != pos.focus => {
            pos.focus = t;
            Ev::Moved
        }
        _ => Ev::None,
    };
    match k {
        MenuKey::Up => moved(pos, next_focusable(items, i as isize - 1, -1)),
        MenuKey::Down => moved(pos, next_focusable(items, i as isize + 1, 1)),
        MenuKey::Left | MenuKey::Right => {
            let d = if k == MenuKey::Left { -1 } else { 1 };
            match &item.kind {
                Kind::Choice { .. } | Kind::Number { .. } => Ev::Step(i, d),
                Kind::Chips { chips, cursor: true, .. } => {
                    let to = (pos.sub as i32 + d).clamp(0, chips.len().saturating_sub(1) as i32) as usize;
                    if to == pos.sub {
                        Ev::None
                    } else {
                        pos.sub = to;
                        Ev::Moved
                    }
                }
                Kind::Chips { .. } => Ev::Step(i, d),
                Kind::Row { switch: Some(on), .. } => {
                    // (Right turns a switch on, Left off)
                    if (d > 0) != *on {
                        Ev::Act(i)
                    } else {
                        Ev::None
                    }
                }
                _ => Ev::None,
            }
        }
        MenuKey::PageUp | MenuKey::PageDown => {
            let d = if k == MenuKey::PageUp { -1 } else { 1 };
            match &item.kind {
                Kind::Number { .. } => Ev::Big(i, d),
                _ => {
                    // (a page's worth of focus: five items on)
                    let mut to = i as isize;
                    for _ in 0..5 {
                        match next_focusable(items, to + d as isize, d as isize) {
                            Some(t) => to = t as isize,
                            None => break,
                        }
                    }
                    moved(pos, Some(to as usize))
                }
            }
        }
        MenuKey::Act => match &item.kind {
            Kind::Chips { cursor: true, .. } => Ev::Part(i, pos.sub),
            Kind::Chips { .. } => Ev::Step(i, 1),
            Kind::Number { .. } => Ev::Step(i, 1),
            _ => Ev::Act(i),
        },
        MenuKey::Back => Ev::Back,
    }
}

/// A tap on a hit region of the last pass.
pub fn tap(items: &[Item], pos: &mut Pos, pages: &Pages, id: i32) -> Ev {
    match id {
        BACK_ID => Ev::Back,
        PREV_ID | NEXT_ID => {
            let page = pages.page_of(pos.focus);
            let to = if id == PREV_ID { page.saturating_sub(1) } else { page + 1 };
            if let Some(&first) = pages.starts.get(to).filter(|_| to != page) {
                pos.focus = first;
                pos.browsing = true;
                Ev::Moved
            } else {
                Ev::None
            }
        }
        id if id >= SUB => {
            let i = ((id - SUB) / 16) as usize;
            let part = ((id - SUB) % 16) as usize;
            let Some(item) = items.get(i) else { return Ev::None };
            if !item.focusable() {
                return Ev::None;
            }
            pos.focus = i;
            pos.browsing = false;
            match &item.kind {
                Kind::Number { .. } => Ev::Step(i, if part == 1 { -1 } else { 1 }),
                Kind::Chips { cursor, .. } => {
                    if *cursor {
                        pos.sub = part;
                    }
                    Ev::Part(i, part)
                }
                _ => Ev::Act(i),
            }
        }
        id if id >= 0 => {
            let i = id as usize;
            match items.get(i) {
                Some(item) if item.focusable() => {
                    pos.focus = i;
                    pos.browsing = false;
                    match &item.kind {
                        Kind::Number { .. } | Kind::Chips { .. } => Ev::Step(i, 1),
                        _ => Ev::Act(i),
                    }
                }
                _ => Ev::None,
            }
        }
        _ => Ev::None,
    }
}

/// The theme's sizes a menu lays out with.
#[derive(Clone, Copy, Debug)]
pub struct Sizes {
    pub margin: i32,
    pub gap: i32,
    pub row_gap: i32,
    pub row_h: i32,
    pub select_h: i32,
    pub chip_h: i32,
    pub button_h: i32,
    pub line_body: i32,
    pub line_small: i32,
    pub line_title: i32,
    pub line_display: i32,
    pub ink: i32,
}

impl Sizes {
    pub fn read(host: &mut dyn Host) -> Sizes {
        let m = |host: &mut dyn Host, id: i32, d: i32| {
            let v = host.metric(id);
            if v > 0 {
                v
            } else {
                d
            }
        };
        Sizes {
            margin: m(host, metric::MARGIN, 50),
            gap: m(host, metric::GAP, 24),
            row_gap: m(host, metric::ROW_GAP, 16),
            row_h: m(host, metric::ROW_H, 118),
            select_h: m(host, metric::SELECT_H, 88),
            chip_h: m(host, metric::CHIP_H, 88),
            button_h: m(host, metric::BUTTON_H, 96),
            line_body: m(host, metric::LINE_BODY, 52),
            line_small: m(host, metric::LINE_SMALL, 40),
            line_title: m(host, metric::LINE_TITLE, 76),
            line_display: m(host, metric::LINE_DISPLAY, 132),
            ink: host.metric(metric::GRAY_INK).clamp(0, 255),
        }
    }
}

/// The column a menu screen stands in: the body less its margins, at most eleven rows' height wide (about 1300
/// px on the panels), centred. Returns its x and width.
pub fn column(w: i32, s: &Sizes) -> (i32, i32) {
    let cw = (w - 2 * s.margin).min(s.row_h * 11).max(1);
    ((w - cw) / 2, cw)
}

/// The width of a screen's buttons and plain rows (the Title's rows, the settings' rows, Start, Again, Resume):
/// six and a half rows' height (about 770 px), wider only for a label that needs it, at most `cw`. Each is
/// centred in its column with its label centred in it, so a screen's buttons stand in one short centred stack.
pub fn button_w<'a>(host: &mut dyn Host, labels: impl Iterator<Item = &'a str>, cw: i32, s: &Sizes) -> i32 {
    let mut w = s.row_h * 13 / 2;
    for label in labels {
        w = w.max(host.measure_width(label, role::LABEL) + 2 * s.gap + 40);
    }
    w.min(cw).max(1)
}

/// The labels `button_w` measures among a menu's items: its buttons and its rows without a switch.
fn button_labels(items: &[Item]) -> impl Iterator<Item = &str> {
    items.iter().filter_map(|it| match &it.kind {
        Kind::Button { .. } | Kind::Row { switch: None } => Some(it.label.as_str()),
        _ => None,
    })
}

/// How a list falls into pages: the first item of each.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Pages {
    pub starts: Vec<usize>,
    /// Each item's height.
    pub heights: Vec<i32>,
}

impl Pages {
    pub fn page_of(&self, i: usize) -> usize {
        self.starts.iter().rposition(|&s| s <= i).unwrap_or(0)
    }
    pub fn count(&self) -> usize {
        self.starts.len().max(1)
    }
    /// The items on page `p`.
    pub fn range(&self, p: usize, n: usize) -> core::ops::Range<usize> {
        let from = self.starts.get(p).copied().unwrap_or(0);
        let to = self.starts.get(p + 1).copied().unwrap_or(n);
        from..to
    }
}

/// The width of a chip for its label, as the kit's chip would take it (its label in the bold face, 78 px of
/// ends, at least 170).
fn chip_w(host: &mut dyn Host, label: &str) -> i32 {
    (host.measure_width(label, role::LABEL) + 78).max(170)
}

/// The room a line of chips' label takes on its left.
fn chips_label_w(w: i32) -> i32 {
    w * 3 / 10
}

/// An item's height at width `w`.
fn height(host: &mut dyn Host, it: &Item, w: i32, s: &Sizes) -> i32 {
    match &it.kind {
        Kind::Row { .. } => s.row_h,
        Kind::Choice { .. } | Kind::Number { .. } => s.select_h,
        Kind::Button { .. } => s.button_h,
        Kind::Big => s.line_display,
        Kind::Chips { chips, cursor, .. } => {
            if *cursor {
                return s.chip_h;
            }
            // (chips wrap onto more lines when they do not fit beside their label)
            let room = if it.label.is_empty() { w } else { w - chips_label_w(w) - s.gap };
            let mut lines = 1;
            let mut x = 0;
            for c in chips {
                let cw = chip_w(host, c);
                if x > 0 && x + cw > room {
                    lines += 1;
                    x = 0;
                }
                x += cw + s.gap / 2;
            }
            lines * s.chip_h + (lines - 1) * s.row_gap
        }
        Kind::Note { role: r, .. } => {
            let line = match *r {
                role::SMALL | role::CAPTION => s.line_small,
                role::TITLE => s.line_title,
                _ => s.line_body,
            };
            let mut lines = 0;
            for para in it.label.split('\n') {
                let pw = host.measure_width(para, *r).max(1);
                // (a word-wrapped paragraph takes a little more than its width over the line's)
                lines += (pw * 11 / 10 + w - 1) / w.max(1);
            }
            lines.max(1) * line
        }
    }
}

/// Lays `items` out in pages from `top` to `bottom` (a pager's room kept at the foot when there is more than one).
pub fn paginate(host: &mut dyn Host, items: &[Item], w: i32, top: i32, bottom: i32, s: &Sizes) -> Pages {
    let heights: Vec<i32> = items.iter().map(|it| height(host, it, w, s)).collect();
    let fits_one = heights.iter().map(|h| h + s.row_gap).sum::<i32>() <= bottom - top + s.row_gap;
    let room = if fits_one { bottom - top } else { bottom - top - 110 - s.gap };
    let mut starts = vec![0];
    let mut used = 0;
    for (i, h) in heights.iter().enumerate() {
        if used > 0 && used + h > room {
            starts.push(i);
            used = 0;
        }
        used += h + s.row_gap;
    }
    Pages { starts, heights }
}

/// Draws a page of items from (x, y) in a column `w` wide; returns the y below the last.
#[allow(clippy::too_many_arguments)]
pub fn draw_items(
    host: &mut dyn Host,
    items: &[Item],
    pos: &Pos,
    pages: &Pages,
    x: i32,
    y: i32,
    w: i32,
    s: &Sizes,
) -> i32 {
    let page = pages.page_of(pos.focus);
    // (one width for every button and plain row of the screen, on every page)
    let bw = button_w(host, button_labels(items), w, s);
    let mut y = y;
    for i in pages.range(page, items.len()) {
        let it = &items[i];
        let h = pages.heights[i];
        let focused = i == pos.focus && it.focusable();
        let short = matches!(it.kind, Kind::Button { .. } | Kind::Row { switch: None, .. });
        let (ix, iw) = if short { (x + (w - bw) / 2, bw) } else { (x, w) };
        draw_item(host, i, it, focused, pos.sub, ix, y, iw, h, s);
        y += h + s.row_gap;
    }
    y
}

/// The focus ring around an element that has no selected style of its own.
fn ring(host: &mut dyn Host, x: i32, y: i32, w: i32, h: i32, s: &Sizes) {
    host.frame(x - 8, y - 8, w + 16, h + 16, s.ink, false, 4);
}

#[allow(clippy::too_many_arguments)]
fn draw_item(
    host: &mut dyn Host,
    i: usize,
    it: &Item,
    focused: bool,
    sub: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    s: &Sizes,
) {
    let id = if it.focusable() { i as i32 } else { -1 };
    let st = if !it.enabled {
        style::DISABLED
    } else if focused {
        style::SELECTED
    } else {
        style::PLAIN
    };
    match &it.kind {
        // (a row with a switch is never drawn selected: the selected style fills the row black, over the switch;
        // its focus is the ring, as a choice's is)
        Kind::Row { switch: Some(on) } => {
            let st = if it.enabled { style::PLAIN } else { st };
            host.row(id, x, y, w, h, "", &it.label, st, i32::from(*on));
            if focused {
                ring(host, x, y, w, h, s);
            }
        }
        // (the kit's button, not its row: a button with a label alone centres it in both themes, where a row puts
        // its label at the left beside an icon)
        Kind::Row { switch: None } => {
            host.button(id, x, y, w, h, &it.label, "", st);
        }
        Kind::Choice { value } => {
            host.select(id, x, y, w, h, &it.label, value);
            if focused {
                ring(host, x, y, w, h, s);
            }
        }
        Kind::Number { value } => {
            let bw = s.button_h;
            let sw = w - 2 * (bw + s.gap / 2);
            host.select(id, x, y, sw, h, &it.label, value);
            host.button(sub_id(i, 1), x + sw + s.gap / 2, y, bw, h, "-", "", style::PLAIN);
            host.button(sub_id(i, 2), x + w - bw, y, bw, h, "+", "", style::PLAIN);
            if focused {
                ring(host, x, y, w, h, s);
            }
        }
        Kind::Chips { chips, sel, cursor } => {
            let mut cx = x;
            let mut room = w;
            if !it.label.is_empty() {
                let lw = chips_label_w(w);
                host.kit_text(x, y, lw, s.chip_h, &it.label, role::BODY, flags::FIT);
                cx = x + lw + s.gap;
                room = w - lw - s.gap;
            }
            let x0 = cx;
            let mut cy = y;
            if *cursor {
                let n = chips.len().max(1) as i32;
                let cw = (room - (n - 1) * (s.gap / 2)) / n;
                for (k, c) in chips.iter().enumerate() {
                    let on = focused && k == sub;
                    host.chip(sub_id(i, k), cx, cy, cw, s.chip_h, c, on);
                    cx += cw + s.gap / 2;
                }
            } else {
                // (the chips fall into lines as `height` counts them; a line of chips with no label is centred, as
                // the buttons are)
                let widths: Vec<i32> = chips.iter().map(|c| chip_w(host, c)).collect();
                let mut lines: Vec<(usize, usize, i32)> = Vec::new();
                let (mut from, mut lw) = (0, 0);
                for (k, &cw) in widths.iter().enumerate() {
                    if k > from && lw + cw > room {
                        lines.push((from, k, lw - s.gap / 2));
                        (from, lw) = (k, 0);
                    }
                    lw += cw + s.gap / 2;
                }
                lines.push((from, widths.len(), lw - s.gap / 2));
                for (from, to, lw) in lines {
                    cx = if it.label.is_empty() { x0 + ((room - lw) / 2).max(0) } else { x0 };
                    for k in from..to {
                        host.chip(sub_id(i, k), cx, cy, widths[k], s.chip_h, &chips[k], *sel == Some(k));
                        cx += widths[k] + s.gap / 2;
                    }
                    cy += s.chip_h + s.row_gap;
                }
            }
            if focused && !*cursor {
                ring(host, x, y, w, h, s);
            }
        }
        Kind::Button { primary } => {
            let st = if focused {
                style::SELECTED
            } else if *primary {
                style::PRIMARY
            } else {
                st
            };
            host.button(id, x, y, w, h, &it.label, "", st);
        }
        Kind::Note { role: r, muted, center } => {
            let f = flags::WRAP
                | if *muted { flags::TONE_MUTED } else { 0 }
                | if *center { flags::CENTER } else { flags::LEFT };
            host.kit_text(x, y, w, h, &it.label, *r, f);
        }
        Kind::Big => {
            host.kit_text(x, y, w, h, &it.label, role::DISPLAY, flags::CENTER);
        }
    }
}

/// A whole menu screen: a title, Back, the items in pages, and the pager. Returns the pages it laid out.
pub fn draw_menu(host: &mut dyn Host, title: &str, back: &str, items: &[Item], pos: &mut Pos, w: i32, h: i32) -> Pages {
    let s = Sizes::read(host);
    settle(items, pos);
    // (the header, the items and the pager in one centred column)
    let (x, cw) = column(w, &s);
    let mut y = s.margin;
    // The header: the title, and Back at its right.
    let bw = host.measure_width(back, role::BODY) + 2 * 30 + 20;
    host.button(BACK_ID, x + cw - bw, y, bw, s.button_h, back, "", style::PLAIN);
    host.kit_text(x, y, cw - bw - s.gap, s.button_h, title, role::TITLE, flags::LEFT);
    y += s.button_h + s.gap;
    host.divider(x, y, cw);
    y += 10 + s.gap;
    let bottom = h - s.margin;
    let pages = paginate(host, items, cw, y, bottom, &s);
    draw_items(host, items, pos, &pages, x, y, cw, &s);
    if pages.count() > 1 {
        let page = pages.page_of(pos.focus);
        host.pager(PREV_ID, NEXT_ID, x, bottom - 90, cw, page as i32, pages.count() as i32);
    }
    pages
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::RecHost;

    fn items() -> Vec<Item> {
        vec![
            Item::note("words"),
            Item::row("A"),
            Item::number("B", "1"),
            Item::chips("C", vec!["x".into(), "y".into()], Some(0)),
            Item::cursor_chips("D", vec!["1".into(), "2".into(), "3".into()]),
            Item::button("E", true).disabled(),
            Item::button("F", false),
        ]
    }

    #[test]
    fn keys_move_over_what_cannot_be_focused() {
        let it = items();
        let mut p = Pos::default();
        settle(&it, &mut p);
        assert_eq!(p.focus, 1);
        assert_eq!(key(&it, &mut p, MenuKey::Up), Ev::None);
        assert_eq!(key(&it, &mut p, MenuKey::Down), Ev::Moved);
        assert_eq!(key(&it, &mut p, MenuKey::Right), Ev::Step(2, 1));
        assert_eq!(key(&it, &mut p, MenuKey::PageDown), Ev::Big(2, 1));
        key(&it, &mut p, MenuKey::Down);
        assert_eq!(key(&it, &mut p, MenuKey::Left), Ev::Step(3, -1));
        key(&it, &mut p, MenuKey::Down);
        assert_eq!(key(&it, &mut p, MenuKey::Right), Ev::Moved);
        assert_eq!(key(&it, &mut p, MenuKey::Act), Ev::Part(4, 1));
        // (the disabled button is passed over)
        assert_eq!(key(&it, &mut p, MenuKey::Down), Ev::Moved);
        assert_eq!(p.focus, 6);
        assert_eq!(key(&it, &mut p, MenuKey::Act), Ev::Act(6));
        assert_eq!(key(&it, &mut p, MenuKey::Back), Ev::Back);
    }

    #[test]
    fn taps_act_on_items_and_parts() {
        let it = items();
        let mut p = Pos::default();
        let pages = Pages { starts: vec![0], heights: vec![0; it.len()] };
        assert_eq!(tap(&it, &mut p, &pages, 1), Ev::Act(1));
        assert_eq!(tap(&it, &mut p, &pages, sub_id(2, 1)), Ev::Step(2, -1));
        assert_eq!(tap(&it, &mut p, &pages, sub_id(2, 2)), Ev::Step(2, 1));
        assert_eq!(tap(&it, &mut p, &pages, sub_id(3, 1)), Ev::Part(3, 1));
        assert_eq!(tap(&it, &mut p, &pages, 0), Ev::None);
        assert_eq!(tap(&it, &mut p, &pages, 5), Ev::None);
        assert_eq!(tap(&it, &mut p, &pages, BACK_ID), Ev::Back);
    }

    #[test]
    fn a_page_of_words_alone_can_be_shown() {
        let mut it: Vec<Item> = (0..30).map(|k| Item::note(format!("words {k}"))).collect();
        it.insert(0, Item::row("first"));
        it.push(Item::row("last"));
        let mut h = RecHost::new(1200, 900);
        let mut p = Pos::default();
        let pages = draw_menu(&mut h, "T", "Back", &it, &mut p, 1200, 900);
        assert!(pages.count() > 2);
        assert_eq!(tap(&it, &mut p, &pages, NEXT_ID), Ev::Moved);
        h.begin_call();
        let again = draw_menu(&mut h, "T", "Back", &it, &mut p, 1200, 900);
        assert_eq!(again.page_of(p.focus), 1, "the second page, words alone, is shown");
        // (a key from there goes to the next item that can be focused)
        assert_eq!(key(&it, &mut p, MenuKey::Down), Ev::Moved);
        assert_eq!(p.focus, it.len() - 1);
    }

    #[test]
    fn long_lists_page_and_the_pager_turns_them() {
        let it: Vec<Item> = (0..40).map(|k| Item::row(format!("row {k}"))).collect();
        let mut h = RecHost::new(1200, 900);
        let mut p = Pos::default();
        let pages = draw_menu(&mut h, "T", "Back", &it, &mut p, 1200, 900);
        assert!(pages.count() > 1);
        assert!(h.hit(NEXT_ID).is_some() && h.hit(PREV_ID).is_none());
        // (every row drawn is inside the body)
        for &(_, x, y, w, hh) in &h.hits {
            assert!(x >= 0 && y >= 0 && x + w <= 1200 && y + hh <= 900);
        }
        assert_eq!(tap(&it, &mut p, &pages, NEXT_ID), Ev::Moved);
        assert_eq!(p.focus, pages.starts[1]);
        assert!(p.browsing);
        h.begin_call();
        draw_menu(&mut h, "T", "Back", &it, &mut p, 1200, 900);
        assert!(h.hit(PREV_ID).is_some());
        assert!(h.hit(p.focus as i32).is_some());
    }
}
