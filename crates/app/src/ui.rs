//! Menus with the package kit (DESIGN.md 8.8): a screen describes its items, and this module lays them out in
//! pages under a header, draws them as Grimoire's own elements (rows with switches, selects, chips, fields,
//! buttons, words) and turns the fixed menu keys and taps into what the screen should do.
//!
//! Every menu and panel is one block centred on the body both ways (`block`): its header, its page of items and
//! its pager, inside the ornate frame, with the wallpaper the settings choose around it and the screen border along
//! the body's edges (`Deco`).
//!
//! Hit regions: item `i` is id `i`; a part of it (a "-" or "+" beside a number, one chip of a line) is
//! `SUB + i * 16 + part`; the header's Back and the pager's arrows have ids of their own.

use game_play::settings::{Border, Wallpaper};

use crate::abi::{flags, metric, role, style, Host};
use crate::keys::MenuKey;
use crate::render::layout::Rect;
use crate::render::{border, ornaments};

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
    Row { switch: Option<bool> },
    /// A choice: Enter or a tap steps on, Left and Right step either way.
    Choice { value: String },
    /// A number, with "-" and "+" beside it: Left and Right a step, Page Up and Page Down the big step.
    Number { value: String },
    /// A number typed in (every setting in milliseconds): its label at the left and a text field with the value
    /// at the right. Enter or a tap opens the number pad (`screens::keypad`); a digit typed on it opens the pad
    /// with that digit.
    Field { value: String },
    /// A line of chips after its label. `sel`: the chip filled (the value chosen). `cursor`: Left and Right move
    /// among the chips (Enter acts on the one under the cursor) instead of choosing.
    Chips { chips: Vec<String>, sel: Option<usize>, cursor: bool },
    /// A button. `primary`: the screen's main action (Resume, Start, Again), where a focus put on the screen's
    /// primary (`Pos::PRIMARY`) goes; it is drawn as every button is, filled only while it has the focus.
    Button { primary: bool },
    /// Words, never focused. `role` is the kit's text role; `center` centres its lines in the column.
    Note { role: i32, muted: bool, center: bool },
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
    pub fn field(label: impl Into<String>, value: impl Into<String>) -> Item {
        Item { kind: Kind::Field { value: value.into() }, label: label.into(), enabled: true }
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

impl Pos {
    /// The focus on the screen's primary button (else its last item that can be focused), once it is drawn.
    pub const PRIMARY: Pos = Pos { focus: usize::MAX, sub: 0, browsing: false };
    /// The focus on the primary as `PRIMARY`, but the first page shown when the primary is on a later one and
    /// nothing before it can be focused: the words above it come first (a run's result on a small screen), and
    /// Enter still acts on the primary (`key`).
    pub const WORDS_FIRST: Pos = Pos { focus: usize::MAX, sub: 0, browsing: true };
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

/// Puts the focus on a focusable item (the nearest after it, else before), for a list that changed; a focus put
/// on the primary (`Pos::PRIMARY`) goes to the primary button.
pub fn settle(items: &[Item], pos: &mut Pos) {
    if pos.browsing {
        pos.focus = pos.focus.min(items.len().saturating_sub(1));
        return;
    }
    if pos.focus == usize::MAX {
        if let Some(p) = items.iter().position(|it| it.enabled && matches!(it.kind, Kind::Button { primary: true })) {
            pos.focus = p;
        }
    }
    let f = pos.focus.min(items.len().saturating_sub(1)) as isize;
    pos.focus = next_focusable(items, f, 1).or_else(|| next_focusable(items, f, -1)).unwrap_or(0);
    if let Some(Item { kind: Kind::Chips { chips, .. }, .. }) = items.get(pos.focus) {
        pos.sub = pos.sub.min(chips.len().saturating_sub(1));
    }
}

/// Up or Down (`d` -1 or 1) where a paged list's words alone would be passed over: the page next to `page` that
/// way, shown as the pager shows it (`Pos::browsing`), when the item that can be focused next that way (`to`) is not
/// on it or on the page before it, so every page can be read with keys alone (a run's result above Again on a small
/// screen, help's pages of words). None when the focus should move to `to` as it would on one page.
fn page_of_words(pages: &Pages, page: usize, to: Option<usize>, d: isize, pos: &mut Pos) -> Option<Ev> {
    let next = page as isize + d;
    if next < 0 || next as usize >= pages.count() {
        return None;
    }
    let next = next as usize;
    if to.is_some_and(|t| pages.page_of(t) == next || pages.page_of(t) == page) {
        return None;
    }
    pos.focus = pages.starts[next];
    pos.browsing = true;
    Some(Ev::Moved)
}

/// A menu key on a list of items. `pages` is how the last pass laid them out (taken as one page when it is not
/// this list's): Up and Down move among the items that can be focused, and stop on a page of words alone on the
/// way, or before the first such item or after the last (`page_of_words`).
pub fn key(items: &[Item], pos: &mut Pos, pages: &Pages, k: MenuKey) -> Ev {
    let paged = pages.heights.len() == items.len() && pages.count() > 1;
    if pos.browsing {
        let page = pages.page_of(pos.focus);
        let d: isize = if k == MenuKey::Up { -1 } else { 1 };
        // (on a page of words alone, Up and Down go on to the next page that way, or the item that can be focused
        // next that way when it is on that page)
        let words_alone = paged && !pages.range(page, items.len()).any(|i| items.get(i).is_some_and(Item::focusable));
        if words_alone && matches!(k, MenuKey::Up | MenuKey::Down) {
            let from = if d < 0 { pages.starts[page] as isize - 1 } else { pages.starts[page] as isize };
            let to = next_focusable(items, from, d);
            if let Some(ev) = page_of_words(pages, page, to, d, pos) {
                return ev;
            }
            return match to {
                Some(t) => {
                    pos.focus = t;
                    pos.browsing = false;
                    Ev::Moved
                }
                None => Ev::None,
            };
        }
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
    let step = |pos: &mut Pos, d: isize| {
        let to = next_focusable(items, i as isize + d, d);
        if paged {
            if let Some(ev) = page_of_words(pages, pages.page_of(i), to, d, pos) {
                return ev;
            }
        }
        moved(pos, to)
    };
    match k {
        MenuKey::Up => step(pos, -1),
        MenuKey::Down => step(pos, 1),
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
            // (a field opens the number pad: Act)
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
    pub field_h: i32,
    pub line_body: i32,
    pub line_small: i32,
    pub line_title: i32,
    pub line_display: i32,
    pub ink: i32,
    pub paper: i32,
    /// The wallpaper's gray: the kit's disabled gray, the lightest it names.
    pub wall: i32,
    /// How far the screen border reaches in from the body's edges, at the sides and at the top and the foot: room
    /// a menu's block keeps out of (`Deco::inset`; none from `read`). The band stands where the margins would:
    /// the block keeps a gap from it (`edge`).
    pub inset: (i32, i32),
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
            field_h: m(host, metric::FIELD_H, 112),
            line_body: m(host, metric::LINE_BODY, 52),
            line_small: m(host, metric::LINE_SMALL, 40),
            line_title: m(host, metric::LINE_TITLE, 76),
            line_display: m(host, metric::LINE_DISPLAY, 132),
            ink: host.metric(metric::GRAY_INK).clamp(0, 255),
            paper: m(host, metric::GRAY_PAPER, 255).clamp(0, 255),
            wall: m(host, metric::GRAY_DISABLED, 170).clamp(0, 255),
            inset: (0, 0),
        }
    }

    /// The sizes for a block inside a screen border that reaches `inset` in from the body's edges.
    pub fn inside(self, inset: (i32, i32)) -> Sizes {
        Sizes { inset: (inset.0.max(0), inset.1.max(0)), ..self }
    }

    /// How far a menu's column and its block's ornaments keep from the body's edges, at the sides and at the top
    /// and the foot: the margins; inside a screen border, the band's reach and a gap, or the margins where they are
    /// more (the band keeps the block from the edge as the margin did, so a block loses only the band's thickness
    /// past the margin, and the Title's wordmark keeps its size on a small window).
    pub fn edge(&self) -> (i32, i32) {
        let e = |inset: i32| if inset > 0 { self.margin.max(inset + self.gap) } else { self.margin };
        (e(self.inset.0), e(self.inset.1))
    }
}

/// The column a menu screen stands in: the body less its margins (and the screen border), at most eleven rows'
/// height wide (about 1300 px on the panels), centred. Returns its x and width.
pub fn column(w: i32, s: &Sizes) -> (i32, i32) {
    let cw = (w - 2 * s.edge().0).min(s.row_h * 11).max(1);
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

/// The joint between the parts of a note that lists them (the results' statistics). A note that holds it is laid
/// out in lines of whole parts (`packed`): no part is broken between two lines, and no line starts or ends with
/// the dot.
pub const SEP: &str = "  \u{b7}  ";

/// A note's words as the kit is given them: as they are, or for a note of parts (`SEP`), the parts packed into
/// lines that fit `w` by the kit's own measure (less the tenth a wrapped paragraph is given in `height`), one
/// paragraph a line. A part wider than that alone is a line of its own, which the kit wraps.
fn packed(host: &mut dyn Host, label: &str, r: i32, w: i32) -> String {
    if !label.contains(SEP) {
        return label.to_string();
    }
    let room = w * 10 / 11;
    let mut out = String::with_capacity(label.len());
    let mut line = String::new();
    for part in label.split(SEP) {
        if !line.is_empty() {
            let joined = format!("{line}{SEP}{part}");
            if host.measure_width(&joined, r) <= room {
                line = joined;
                continue;
            }
            out.push_str(&line);
            out.push('\n');
        }
        line = part.to_string();
    }
    out.push_str(&line);
    out
}

/// An item's height at width `w`.
pub fn height(host: &mut dyn Host, it: &Item, w: i32, s: &Sizes) -> i32 {
    match &it.kind {
        Kind::Row { .. } => s.row_h,
        Kind::Choice { .. } | Kind::Number { .. } => s.select_h,
        Kind::Field { .. } => s.field_h.max(s.select_h),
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
            for para in packed(host, &it.label, *r, w).split('\n') {
                let pw = host.measure_width(para, *r).max(1);
                // (a word-wrapped paragraph takes a little more than its width over the line's)
                lines += (pw * 11 / 10 + w - 1) / w.max(1);
            }
            lines.max(1) * line
        }
    }
}

/// Lays `items` out in pages from `top` to `bottom` (a pager's room kept at the foot when there is more than one).
/// A note right under a control (a row, a choice, a number, a field, chips, a button) is about it, as a setting's
/// help is: the two stand on one page, the page broken before the control where they do not both fit on it.
pub fn paginate(host: &mut dyn Host, items: &[Item], w: i32, top: i32, bottom: i32, s: &Sizes) -> Pages {
    let heights: Vec<i32> = items.iter().map(|it| height(host, it, w, s)).collect();
    let fits_one = heights.iter().map(|h| h + s.row_gap).sum::<i32>() <= bottom - top + s.row_gap;
    let room = if fits_one { bottom - top } else { bottom - top - 110 - s.gap };
    let mut starts = vec![0];
    let mut used = 0;
    for (i, h) in heights.iter().enumerate() {
        let words = |it: &Item| matches!(it.kind, Kind::Note { .. } | Kind::Big);
        let help = match items.get(i + 1) {
            Some(next) if !words(&items[i]) && matches!(next.kind, Kind::Note { .. }) => s.row_gap + heights[i + 1],
            _ => 0,
        };
        if used > 0 && used + h + help > room {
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
        Kind::Field { value } => {
            // (the label at the left, inset as a select's caption is so the focus ring clears it, and a tap on it
            // as on the field; the field at the right, as tall as the kit's)
            let fw = field_w(w);
            let lw = (w - fw - s.gap).max(1);
            let inset = s.gap.min(lw / 4);
            host.kit_text(x + inset, y, lw - inset, h, &it.label, role::BODY, flags::FIT);
            if id >= 0 {
                host.hit(id, x, y, lw, h);
            }
            host.field(id, x + w - fw, y + (h - s.field_h) / 2, fw, s.field_h, value, "");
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
                // the buttons are. Only the focus is filled: the chosen chip is filled while its line has the
                // focus, as a cursor chip is, and is otherwise drawn plain with a bar under its label)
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
                        let chosen = *sel == Some(k);
                        host.chip(sub_id(i, k), cx, cy, widths[k], s.chip_h, &chips[k], chosen && focused);
                        if chosen && !focused {
                            chosen_bar(host, cx, cy, widths[k], s.chip_h, s);
                        }
                        cx += widths[k] + s.gap / 2;
                    }
                    cy += s.chip_h + s.row_gap;
                }
            }
            // (a line with no chip chosen shows its focus by the ring)
            if focused && !*cursor && !sel.is_some_and(|k| k < chips.len()) {
                ring(host, x, y, w, h, s);
            }
        }
        // (the focus alone fills a button: a primary one without the focus is drawn plain, so a screen never shows
        // two filled buttons, the kit drawing its primary style as it draws the selected one)
        Kind::Button { .. } => {
            host.button(id, x, y, w, h, &it.label, "", st);
        }
        Kind::Note { role: r, muted, center } => {
            let f = flags::WRAP
                | if *muted { flags::TONE_MUTED } else { 0 }
                | if *center { flags::CENTER } else { flags::LEFT };
            let words = packed(host, &it.label, *r, w);
            host.kit_text(x, y, w, h, &words, *r, f);
        }
        Kind::Big => {
            host.kit_text(x, y, w, h, &it.label, role::DISPLAY, flags::CENTER);
        }
    }
}

/// The mark of a line's chosen chip while the focus is elsewhere: a bar in ink under its label, clear of the chip's
/// rounded ends. The value chosen shows, and the kit's fill, which reads as the focus, stays the focus's alone.
fn chosen_bar(host: &mut dyn Host, x: i32, y: i32, w: i32, h: i32, s: &Sizes) {
    let t = (h / 14).max(3);
    let bw = (w - h).max(w / 3);
    host.fill_rect(x + (w - bw) / 2, y + h - h / 6 - t, bw, t, s.ink);
}

/// A field's width in a row `w` wide: two fifths of it, 300 to 520 px.
fn field_w(w: i32) -> i32 {
    (w * 2 / 5).clamp(300.min(w), 520.min(w))
}

// ---- the centred block, its frame and the wallpaper ----

/// The grays a pass drew (DESIGN.md 8.8): the next pass, if the host may refresh it fast, draws none but these.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Grays {
    /// The wallpaper.
    pub wall: Option<Wall>,
    /// The logo's shades: where the Title drew its banner, and the cell (`title::draw`).
    pub shades: Option<(i32, i32, i32)>,
    /// The screen border's shades along the body's edges: the border, on a body.
    pub band: Option<(Border, (i32, i32))>,
    /// The shades of the border's ornaments at the block's corners: the border, the frame, their cell.
    pub corners: Option<(Border, Rect, i32)>,
}

impl Grays {
    pub const NONE: Grays = Grays { wall: None, shades: None, band: None, corners: None };
}

/// A wallpaper as a pass drew it: its kind on a body, a motif wherever it keeps clear of `clear` and of a band
/// `inset` in from the body's edges (the screen border's: `ornaments::wallpaper`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wall {
    pub kind: Wallpaper,
    pub body: (i32, i32),
    pub clear: Rect,
    pub inset: (i32, i32),
}

/// The rectangles a wallpaper keeps clear of: the two `Deco::wall` gives, and the band `inset` in from the edges of
/// the body `w` x `h` (none for no inset).
pub fn wall_clear(keep: [Rect; 2], inset: (i32, i32), w: i32, h: i32) -> [Rect; 6] {
    let (x, y) = (inset.0.max(0), inset.1.max(0));
    [
        keep[0],
        keep[1],
        Rect::new(0, 0, w, y),
        Rect::new(0, h - y, w, y),
        Rect::new(0, 0, x, h),
        Rect::new(w - x, 0, x, h),
    ]
}

/// What a menu screen's block is drawn with besides its items: the ornate frame always, the wallpaper the settings
/// choose around it, and the screen border they choose along the body's edges, whose corner ornament takes the
/// frame's corners (DESIGN.md 8.8). A pass at full depth draws all of its grays (the wallpaper, the logo's shades,
/// the border's). A pass the host may refresh fast, which shows a gray it adds as black or white, adds none: it
/// draws only those of the last pass that it still has room for (`screens::draw` decides, and asks for a pass that
/// adds the rest later).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deco {
    pub wallpaper: Wallpaper,
    /// The screen border: its band along the body's edges (`band`), and its ornament at the frame's corners in place
    /// of the Talavera tiles. None: the frame as it is.
    pub border: Border,
    /// Whether the border's band is drawn: on every menu screen, never in play or on the pause card.
    pub band: bool,
    /// Whether the pass may add grays: false in a pass the host may refresh fast.
    pub grays: bool,
    /// The grays the last pass drew, which a pass that may add none keeps where it still has room for them.
    pub kept: Grays,
}

impl Deco {
    /// The frame alone.
    pub const FRAME: Deco =
        Deco { wallpaper: Wallpaper::None, border: Border::None, band: false, grays: true, kept: Grays::NONE };

    /// The border's take, when it has one.
    pub fn take(&self) -> Option<&'static border::Take> {
        border::take(self.border)
    }

    /// How far in from the body's edges the border's band reaches, when the pass draws it.
    pub fn inset(&self, w: i32, h: i32) -> (i32, i32) {
        match border::layout(self.border, w, h) {
            Some(l) if self.band => l.inset,
            _ => (0, 0),
        }
    }

    /// The deco a block with this `frame` (`unit` its design pixel) on `body` is drawn with: without the border's
    /// band where the block and its ornaments would reach into it (a short window's page too long for the room
    /// inside the band, laid out as without a border: `menu_inset`).
    pub fn for_block(self, frame: Rect, unit: i32, body: (i32, i32)) -> Deco {
        let (ix, iy) = self.inset(body.0, body.1);
        let out = ornaments::frame_outer(unit);
        let inside = Rect::new(ix, iy, body.0 - 2 * ix, body.1 - 2 * iy);
        let reach = Rect::new(frame.x - out, frame.y - out, frame.w + 2 * out, frame.h + 2 * out);
        if self.band && !inside.holds(&reach) {
            Deco { band: false, ..self }
        } else {
            self
        }
    }

    /// The border's ornament at the corners of a block on `body` (`unit` the frame's design pixel), and its cell:
    /// the band's, held to the frame's ornaments' reach. None without a border.
    pub fn corners(&self, body: (i32, i32), unit: i32) -> Option<(&'static border::Take, i32)> {
        let t = self.take()?;
        let l = border::layout(self.border, body.0, body.1)?;
        Some((t, border::corner_cell(t, l.cell, ornaments::frame_outer(unit))))
    }

    /// The wallpaper around a block's `frame` (`unit` its design pixel) on `body`, as this pass draws it: its kind,
    /// the two rectangles its motifs keep clear of, and how far in from the body's edges they keep clear (the
    /// border's band). One rectangle is the block with its ornaments. In a pass that may add no gray the other is
    /// what the last pass's motifs kept clear of, and the band reaches as far in as the last pass's did, so it draws
    /// none the last did not; such a pass draws no wallpaper when the last drew none, or another, or on another body.
    /// None when it draws none.
    pub fn wall(&self, frame: Rect, unit: i32, body: (i32, i32)) -> Option<(Wallpaper, [Rect; 2], (i32, i32))> {
        if self.wallpaper == Wallpaper::None {
            return None;
        }
        let out = ornaments::frame_outer(unit);
        let keep = Rect::new(frame.x - out, frame.y - out, frame.w + 2 * out, frame.h + 2 * out);
        let inset = self.inset(body.0, body.1);
        if self.grays {
            return Some((self.wallpaper, [keep, keep], inset));
        }
        let last = self.kept.wall.filter(|l| l.kind == self.wallpaper && l.body == body)?;
        Some((self.wallpaper, [keep, last.clear], (inset.0.max(last.inset.0), inset.1.max(last.inset.1))))
    }

    /// Whether the logo's shades are drawn with the banner at `at` (its place and cell): at full depth, or where the
    /// last pass drew them.
    pub fn shades(&self, at: (i32, i32, i32)) -> bool {
        self.grays || self.kept.shades == Some(at)
    }

    /// Whether the band's shades are drawn on `body`: at full depth, or where the last pass drew the same.
    pub fn band_shades(&self, body: (i32, i32)) -> bool {
        self.grays || self.kept.band == Some((self.border, body))
    }

    /// Whether the shades of the ornaments at the corners of `frame` are drawn at `cell`: at full depth, or where
    /// the last pass drew the same.
    pub fn corner_shades(&self, frame: Rect, cell: i32) -> bool {
        self.grays || self.kept.corners == Some((self.border, frame, cell))
    }
}

/// A block centred on the body: its frame's rectangle and the room inside for its content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub frame: Rect,
    pub inner: Rect,
    /// The frame's design pixel.
    pub unit: i32,
    /// The body it is centred on.
    pub body: (i32, i32),
}

/// The frame's design pixel and how far its content sits inside it, for a body `w` x `h`.
pub fn frame_pad(w: i32, h: i32, s: &Sizes) -> (i32, i32) {
    let u = ornaments::frame_unit(w, h);
    (u, ornaments::frame_inner(u) + s.gap)
}

/// The most room a block's content has on a body `w` x `h`, its width at most `max_w`: the body less the screen
/// border and its margins, the frame's ornaments outside it and its padding inside.
pub fn block_room(w: i32, h: i32, max_w: i32, s: &Sizes) -> (i32, i32) {
    let (u, pad) = frame_pad(w, h, s);
    let out = ornaments::frame_outer(u);
    let (ex, ey) = s.edge();
    let rw = (w - 2 * ex - 2 * out - 2 * pad).min(max_w);
    let rh = h - 2 * ey - 2 * out - 2 * pad;
    (rw.max(1), rh.max(1))
}

/// The block for content `cw` x `ch`, centred on the body both ways (content laid out within `block_room` keeps
/// the margins and the frame's ornaments inside the body).
pub fn block(w: i32, h: i32, cw: i32, ch: i32, s: &Sizes) -> Block {
    let (u, pad) = frame_pad(w, h, s);
    let (fw, fh) = (cw + 2 * pad, ch + 2 * pad);
    let frame = Rect::new((w - fw) / 2, ((h - fh) / 2).max(0), fw, fh);
    let inner = Rect::new(frame.x + pad, frame.y + pad, cw, ch);
    Block { frame, inner, unit: u, body: (w, h) }
}

/// The width of the column a menu's block holds: the body's column (`column`) less the frame's padding.
pub fn block_w(w: i32, h: i32, s: &Sizes) -> i32 {
    let (_, cw) = column(w, s);
    let (_, pad) = frame_pad(w, h, s);
    let (room, _) = block_room(w, h, i32::MAX, s);
    (cw - 2 * pad).min(room).max(1)
}

/// Draws a block's frame on paper, and around it the wallpaper as the pass may draw it (`Deco::wall`) and the
/// screen border's band along the body's edges, under the block (where the block leaves it room: `Deco::for_block`);
/// with a border, its corner ornament takes the frame's corners in place of the Talavera tiles. `paper` fills the
/// block first (the pause card's, over the board).
pub fn draw_block(host: &mut dyn Host, b: &Block, deco: Deco, paper: bool, s: &Sizes) {
    let (w, h) = b.body;
    let deco = deco.for_block(b.frame, b.unit, b.body);
    if let Some((kind, keep, inset)) = deco.wall(b.frame, b.unit, b.body) {
        ornaments::wallpaper(host, kind, w, h, &wall_clear(keep, inset, w, h), s.wall, s.paper);
    }
    if let Some(l) = border::layout(deco.border, w, h).filter(|_| deco.band) {
        border::draw(host, &l, deco.band_shades(b.body), s.ink, s.paper);
    }
    if paper {
        host.fill_rect(b.frame.x, b.frame.y, b.frame.w, b.frame.h, s.paper);
    }
    let corners = deco.corners(b.body, b.unit);
    ornaments::frame_with(host, b.frame, b.unit, s.ink, s.paper, corners.is_none());
    if let Some((t, cell)) = corners {
        border::draw_corners(host, t, b.frame, cell, deco.corner_shades(b.frame, cell), s.ink, s.paper);
    }
}

/// The room a menu keeps from the body's edges for the screen border: the band's, when the tallest page of its
/// items fits inside it with the header and the pager, as `draw_menu` lays them out; else none, the block laid out as
/// without a border (a short window's page of words too long for the room inside the band), and the band drawn only
/// where the block leaves it room (`Deco::for_block`).
fn menu_inset(host: &mut dyn Host, items: &[Item], w: i32, h: i32, deco: &Deco, s: &Sizes) -> (i32, i32) {
    let inset = deco.inset(w, h);
    if inset == (0, 0) {
        return inset;
    }
    let s = s.inside(inset);
    let cw = block_w(w, h, &s);
    let (_, room) = block_room(w, h, cw, &s);
    let head_h = s.button_h + s.gap + 10 + s.gap;
    let pages = paginate(host, items, cw, 0, room - head_h, &s);
    let tallest = (0..pages.count()).map(|p| page_h(&pages, p, items.len(), &s)).max().unwrap_or(0);
    let pager_h = if pages.count() > 1 { s.gap + PAGER_H } else { 0 };
    if head_h + tallest + pager_h <= room {
        inset
    } else {
        (0, 0)
    }
}

/// The height of page `p`'s items, their gaps between.
fn page_h(pages: &Pages, p: usize, n: usize, s: &Sizes) -> i32 {
    let r = pages.range(p, n);
    let k = r.len() as i32;
    r.map(|i| pages.heights[i]).sum::<i32>() + (k - 1).max(0) * s.row_gap
}

/// The pager's room under a page.
const PAGER_H: i32 = 90;

/// Where a page shorter than its block stands in it, when a list pages (the block is as tall as its tallest page).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageAlign {
    /// At the top of the items' room, under the divider: a list read from its top (settings, help, records).
    Top,
    /// Centred between the divider and the pager: a card of centred lines (the results), so a page of words alone
    /// or of buttons alone sits in the middle of the frame as the tallest page does.
    Centre,
}

/// A whole menu screen as one centred block: the header (the title centred, Back at its right, a rule under),
/// the items in pages and the pager, in the ornate frame, the wallpaper around. Returns the pages it laid out and
/// the block's frame. A page shorter than the block stands at its top (`draw_menu_aligned` for the other way).
#[allow(clippy::too_many_arguments)]
pub fn draw_menu(
    host: &mut dyn Host,
    title: &str,
    back: &str,
    items: &[Item],
    pos: &mut Pos,
    w: i32,
    h: i32,
    deco: Deco,
) -> (Pages, Rect) {
    draw_menu_aligned(host, title, back, items, pos, w, h, deco, PageAlign::Top)
}

/// `draw_menu`, a page shorter than the block standing in it as `align` says.
#[allow(clippy::too_many_arguments)]
pub fn draw_menu_aligned(
    host: &mut dyn Host,
    title: &str,
    back: &str,
    items: &[Item],
    pos: &mut Pos,
    w: i32,
    h: i32,
    deco: Deco,
    align: PageAlign,
) -> (Pages, Rect) {
    let s = Sizes::read(host);
    let words_first = *pos == Pos::WORDS_FIRST;
    if words_first {
        *pos = Pos::PRIMARY;
    }
    settle(items, pos);
    let s = s.inside(menu_inset(host, items, w, h, &deco, &s));
    let cw = block_w(w, h, &s);
    let (_, room) = block_room(w, h, cw, &s);
    let head_h = s.button_h + s.gap + 10 + s.gap;
    let pages = paginate(host, items, cw, 0, room - head_h, &s);
    let paged = pages.count() > 1;
    // (`Pos::WORDS_FIRST`: the first page, when the primary is on a later one with nothing before it that can be
    // focused)
    if words_first && pages.page_of(pos.focus) > 0 && next_focusable(items, 0, 1) == Some(pos.focus) {
        pos.focus = 0;
        pos.browsing = true;
    }
    let page = pages.page_of(pos.focus);
    // (a paged list's block is as tall as its tallest page, so the frame stands still as the pages turn)
    let items_h = if paged {
        (0..pages.count()).map(|p| page_h(&pages, p, items.len(), &s)).max().unwrap_or(0)
    } else {
        page_h(&pages, 0, items.len(), &s)
    };
    let pager_h = if paged { s.gap + PAGER_H } else { 0 };
    let b = block(w, h, cw, head_h + items_h + pager_h, &s);
    draw_block(host, &b, deco, false, &s);
    let (x, mut y) = (b.inner.x, b.inner.y);
    // The header: Back at the right, the title centred on the block (as far from its left as Back's from its
    // right), a rule under.
    let bw = (host.measure_width(back, role::BODY) + 2 * 30 + 20).min(cw / 3);
    host.button(BACK_ID, x + cw - bw, y, bw, s.button_h, back, "", style::PLAIN);
    let tw = (cw - 2 * (bw + s.gap)).max(1);
    host.kit_text(x + bw + s.gap, y, tw, s.button_h, title, role::TITLE, flags::CENTER | flags::FIT);
    y += s.button_h + s.gap;
    host.divider(x, y, cw);
    y += 10 + s.gap;
    // (a page shorter than the tallest: at the top of the items' room, or centred in it, so as far under the
    // divider as over the pager; the frame and the pager stand still either way)
    let spare = items_h - page_h(&pages, page, items.len(), &s);
    let top = if align == PageAlign::Centre { y + spare.max(0) / 2 } else { y };
    draw_items(host, items, pos, &pages, x, top, cw, &s);
    if paged {
        host.pager(PREV_ID, NEXT_ID, x, b.inner.bottom() - PAGER_H, cw, page as i32, pages.count() as i32);
    }
    (pages, b.frame)
}

/// The room a menu pass left around the page it drew, where its list pages: from the divider's foot to the top of
/// the first item drawn under it, and from the foot of the last to the pager. None when the pass drew no pager.
#[cfg(test)]
pub(crate) fn page_margins(commands: &[crate::abi::Cmd]) -> Option<(i32, i32)> {
    use crate::abi::Cmd;
    let divider = commands.iter().find_map(|c| match *c {
        Cmd::Element { kind: "divider", y, h, .. } => Some(y + h),
        _ => None,
    })?;
    let pager = commands.iter().find_map(|c| match *c {
        Cmd::Element { kind: "pager", y, .. } => Some(y),
        _ => None,
    })?;
    let (mut top, mut bottom) = (i32::MAX, i32::MIN);
    for c in commands {
        let (y, h) = match *c {
            Cmd::KitText { y, h, .. } => (y, h),
            Cmd::Element { kind, y, h, .. } if kind != "divider" && kind != "pager" => (y, h),
            _ => continue,
        };
        if y >= divider && y + h <= pager {
            top = top.min(y);
            bottom = bottom.max(y + h);
        }
    }
    (top <= bottom).then_some((top - divider, pager - bottom))
}

/// A panel: items alone (no header, one page) as one centred block `max_w` wide at most, in the ornate frame,
/// the wallpaper around. The focus is drawn where `pos` has it (none for a focus past the items). Returns the
/// block's frame.
#[allow(clippy::too_many_arguments)]
pub fn draw_panel(host: &mut dyn Host, items: &[Item], pos: &Pos, w: i32, h: i32, max_w: i32, deco: Deco) -> Rect {
    let (s, cw, room) = panel_room(host, w, h, max_w, deco);
    let mut pages = paginate(host, items, cw, 0, room, &s);
    // (a panel is one page: what does not fit is cut at the foot)
    pages.starts.truncate(1);
    let b = block(w, h, cw, page_h(&pages, 0, items.len(), &s).min(room), &s);
    draw_block(host, &b, deco, false, &s);
    draw_items(host, items, pos, &pages, b.inner.x, b.inner.y, cw, &s);
    b.frame
}

/// A panel's sizes, and the width and height its items may take.
fn panel_room(host: &mut dyn Host, w: i32, h: i32, max_w: i32, deco: Deco) -> (Sizes, i32, i32) {
    let s = Sizes::read(host).inside(deco.inset(w, h));
    let cw = block_w(w, h, &s).min(max_w);
    let (_, room) = block_room(w, h, cw, &s);
    (s, cw, room)
}

/// Whether `draw_panel` has the room for every one of `items`.
pub fn panel_fits(host: &mut dyn Host, items: &[Item], w: i32, h: i32, max_w: i32, deco: Deco) -> bool {
    let (s, cw, room) = panel_room(host, w, h, max_w, deco);
    paginate(host, items, cw, 0, room, &s).count() == 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::{Cmd, RecHost};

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
        let one = Pages::default();
        let mut p = Pos::default();
        settle(&it, &mut p);
        assert_eq!(p.focus, 1);
        assert_eq!(key(&it, &mut p, &one, MenuKey::Up), Ev::None);
        assert_eq!(key(&it, &mut p, &one, MenuKey::Down), Ev::Moved);
        assert_eq!(key(&it, &mut p, &one, MenuKey::Right), Ev::Step(2, 1));
        assert_eq!(key(&it, &mut p, &one, MenuKey::PageDown), Ev::Big(2, 1));
        key(&it, &mut p, &one, MenuKey::Down);
        assert_eq!(key(&it, &mut p, &one, MenuKey::Left), Ev::Step(3, -1));
        key(&it, &mut p, &one, MenuKey::Down);
        assert_eq!(key(&it, &mut p, &one, MenuKey::Right), Ev::Moved);
        assert_eq!(key(&it, &mut p, &one, MenuKey::Act), Ev::Part(4, 1));
        // (the disabled button is passed over)
        assert_eq!(key(&it, &mut p, &one, MenuKey::Down), Ev::Moved);
        assert_eq!(p.focus, 6);
        assert_eq!(key(&it, &mut p, &one, MenuKey::Act), Ev::Act(6));
        assert_eq!(key(&it, &mut p, &one, MenuKey::Back), Ev::Back);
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
        let (pages, _) = draw_menu(&mut h, "T", "Back", &it, &mut p, 1200, 900, Deco::FRAME);
        assert!(pages.count() > 2);
        assert_eq!(tap(&it, &mut p, &pages, NEXT_ID), Ev::Moved);
        h.begin_call();
        let (again, _) = draw_menu(&mut h, "T", "Back", &it, &mut p, 1200, 900, Deco::FRAME);
        assert_eq!(again.page_of(p.focus), 1, "the second page, words alone, is shown");
        // (Down from there shows each page of words in turn, then puts the focus on the last row, on its page)
        let last = pages.page_of(it.len() - 1);
        assert!(last > 2, "{} pages", pages.count());
        let mut seen = vec![1];
        for _ in 0..pages.count() {
            assert_eq!(key(&it, &mut p, &pages, MenuKey::Down), Ev::Moved);
            if !p.browsing {
                break;
            }
            seen.push(pages.page_of(p.focus));
        }
        assert_eq!((p.focus, p.browsing), (it.len() - 1, false));
        assert_eq!(seen, (1..last).collect::<Vec<_>>(), "every page of words on the way");
        assert_eq!(key(&it, &mut p, &pages, MenuKey::Down), Ev::None, "nothing after the last row");
        // (and Up goes back through them all to the first row)
        let mut back = Vec::new();
        for _ in 0..pages.count() {
            assert_eq!(key(&it, &mut p, &pages, MenuKey::Up), Ev::Moved);
            if !p.browsing {
                break;
            }
            back.push(pages.page_of(p.focus));
        }
        assert_eq!((p.focus, p.browsing), (0, false));
        assert_eq!(back, (1..last).rev().collect::<Vec<_>>());
        // (with pages that are not this list's, keys move as on one page)
        let stale = Pages { starts: vec![0, 3], heights: vec![0; 4] };
        let mut p = Pos::default();
        settle(&it, &mut p);
        assert_eq!(key(&it, &mut p, &stale, MenuKey::Down), Ev::Moved);
        assert_eq!(p.focus, it.len() - 1);
    }

    /// A screen opened on its primary button with words alone before it (a run's result on a small screen,
    /// `Pos::WORDS_FIRST`) opens on its first page; Down goes to the button, Up from it back to the words, and
    /// Enter there acts on it.
    #[test]
    fn a_primary_after_words_opens_on_the_words() {
        let mut it: Vec<Item> = (0..12).map(|k| Item::note(format!("words {k}"))).collect();
        it.push(Item::button("Again", true));
        it.push(Item::button("Menu", false));
        let mut h = RecHost::new(1200, 900);
        let mut p = Pos::PRIMARY;
        draw_menu(&mut h, "T", "Back", &it, &mut p, 1200, 900, Deco::FRAME);
        assert_eq!((p.focus, p.browsing), (12, false), "PRIMARY opens on the button's page");
        let mut p = Pos::WORDS_FIRST;
        let (pages, _) = draw_menu(&mut h, "T", "Back", &it, &mut p, 1200, 900, Deco::FRAME);
        assert!(pages.page_of(12) > 0, "the button is on a later page");
        assert_eq!((p.focus, p.browsing), (0, true), "the first page is shown");
        assert!(h
            .commands
            .iter()
            .any(|c| matches!(c, Cmd::Element { kind: "pager", label, .. } if label.starts_with("1/"))));
        let mut q = p;
        assert_eq!(key(&it, &mut q, &pages, MenuKey::Act), Ev::Act(12), "Enter acts on the primary");
        let mut q = p;
        assert_eq!(key(&it, &mut q, &pages, MenuKey::Up), Ev::None);
        // (Down: through the pages of words to the button; Up: back)
        let mut q = p;
        for _ in 0..pages.count() {
            key(&it, &mut q, &pages, MenuKey::Down);
            if !q.browsing {
                break;
            }
        }
        assert_eq!((q.focus, q.browsing), (12, false));
        assert_eq!(key(&it, &mut q, &pages, MenuKey::Up), Ev::Moved);
        assert!(q.browsing && pages.page_of(q.focus) == pages.page_of(12) - 1);
        // (a primary with something that can be focused before it opens on its own page, as with PRIMARY)
        let mut it2 = it.clone();
        it2.insert(0, Item::row("first"));
        let mut p = Pos::WORDS_FIRST;
        let (pages, _) = draw_menu(&mut h, "T", "Back", &it2, &mut p, 1200, 900, Deco::FRAME);
        assert_eq!((p.focus, p.browsing), (13, false));
        assert!(pages.page_of(13) > 0);
    }

    /// Where a list pages, its block is as tall as its tallest page. A shorter page stands at the top of the items'
    /// room (`PageAlign::Top`, a list read from its top), or centred between the divider and the pager
    /// (`PageAlign::Centre`, the results: a page of words alone or of buttons alone in the middle of the frame), as
    /// far under the one as over the other; on every page, the frame standing still.
    #[test]
    fn a_shorter_page_is_centred_where_the_menu_asks() {
        let mut it: Vec<Item> = vec![Item::heading("Goal reached").centred(), Item::big("0:05.600")];
        it.extend((0..8).map(|k| Item::small(format!("statistic {k}")).centred()));
        it.push(Item::button("Again", true));
        it.extend(["Watch", "Records", "Menu"].map(|l| Item::button(l, false)));
        let mut h = RecHost::new(1200, 900);
        let s = Sizes::read(&mut h);
        for align in [PageAlign::Top, PageAlign::Centre] {
            let mut p = Pos::WORDS_FIRST;
            let mut frame = None;
            let mut margins = Vec::new();
            loop {
                h.begin_call();
                let (pages, b) = draw_menu_aligned(&mut h, "T", "Back", &it, &mut p, 1200, 900, Deco::FRAME, align);
                assert!(pages.count() > 2, "{align:?}: {} pages", pages.count());
                assert_eq!(*frame.get_or_insert(b), b, "{align:?}: the frame moved with the page");
                let page = pages.page_of(p.focus);
                let (above, below) = page_margins(&h.commands).expect("a page between the divider and the pager");
                match align {
                    PageAlign::Top => assert_eq!(above, s.gap, "page {page}: {above} above, {below} below"),
                    PageAlign::Centre => {
                        assert!((above - below).abs() <= 1, "page {page}: {above} above, {below} below")
                    }
                }
                margins.push((above, below));
                if tap(&it, &mut p, &pages, NEXT_ID) == Ev::None {
                    break;
                }
            }
            // (and a page shorter than the tallest was among them)
            assert!(margins.iter().any(|&(a, b)| a + b > 2 * s.gap + 8), "{align:?}: {margins:?}");
        }
    }

    #[test]
    fn long_lists_page_and_the_pager_turns_them() {
        let it: Vec<Item> = (0..40).map(|k| Item::row(format!("row {k}"))).collect();
        let mut h = RecHost::new(1200, 900);
        let mut p = Pos::default();
        let (pages, _) = draw_menu(&mut h, "T", "Back", &it, &mut p, 1200, 900, Deco::FRAME);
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
        draw_menu(&mut h, "T", "Back", &it, &mut p, 1200, 900, Deco::FRAME);
        assert!(h.hit(PREV_ID).is_some());
        assert!(h.hit(p.focus as i32).is_some());
    }

    /// A note right under a control (a setting's help line) stands on the control's page: where both do not fit,
    /// the page breaks before the control, so no page opens on the help of a row that ended the page before. A page
    /// breaks only there: the next row and its help would not have fit on it. Every page height a list may have.
    #[test]
    fn a_control_and_the_note_under_it_stand_on_one_page() {
        let mut h = RecHost::new(1200, 900);
        let s = Sizes::read(&mut h);
        // (a settings page: rows and their help, now and then a help of three lines; "Reset this page" at the foot)
        let mut it = Vec::new();
        for k in 0..24 {
            it.push(Item::choice(format!("setting {k}"), "value"));
            it.push(Item::small(if k % 3 == 0 { "help ".repeat(20) } else { format!("help {k}") }));
        }
        it.push(Item::button("Reset this page", false));
        let n = it.len();
        for bottom in (400..1600).step_by(7) {
            let pages = paginate(&mut h, &it, 900, 0, bottom, &s);
            assert!(pages.count() > 1, "{bottom}");
            // (the room a page has where a list pages: the pager's kept at the foot)
            let room = bottom - 110 - s.gap;
            for p in 0..pages.count() {
                let used = pages.range(p, n).map(|i| pages.heights[i] + s.row_gap).sum::<i32>() - s.row_gap;
                assert!(used <= room, "{bottom}: page {p} is {used} px in {room}");
                if p + 1 == pages.count() {
                    continue;
                }
                let next = pages.starts[p + 1];
                let note = |i: usize| matches!(it.get(i).map(|x| &x.kind), Some(Kind::Note { .. }));
                // (but where a row and its help are taller than a page)
                let alone = |i: usize| pages.heights[i - 1] + s.row_gap + pages.heights[i] > room;
                assert!(!note(next) || alone(next), "{bottom}: page {} opens on the help of the row before it", p + 1);
                let pair = pages.heights[next] + if note(next + 1) { s.row_gap + pages.heights[next + 1] } else { 0 };
                assert!(used + s.row_gap + pair > room, "{bottom}: page {p} broke where the next row and its help fit");
            }
        }
        // (words after words, and a control after a control, break where they stop fitting, as before)
        let words: Vec<Item> = (0..40).map(|k| Item::note(format!("line {k}"))).collect();
        let pages = paginate(&mut h, &words, 900, 0, 600, &s);
        let per = (600 - 110 - s.gap + s.row_gap) / (pages.heights[0] + s.row_gap);
        assert_eq!(pages.starts[1], per as usize);
    }

    /// A field opens with Enter or a tap (on it or on its label), and Left and Right leave it be: no steps.
    #[test]
    fn a_field_opens_and_never_steps() {
        let it = vec![Item::field("DAS", "133 ms"), Item::row("A")];
        let one = Pages::default();
        let mut p = Pos::default();
        settle(&it, &mut p);
        assert_eq!(key(&it, &mut p, &one, MenuKey::Act), Ev::Act(0));
        assert_eq!(key(&it, &mut p, &one, MenuKey::Left), Ev::None);
        assert_eq!(key(&it, &mut p, &one, MenuKey::Right), Ev::None);
        let pages = Pages { starts: vec![0], heights: vec![0; it.len()] };
        assert_eq!(tap(&it, &mut p, &pages, 0), Ev::Act(0));
        // (drawn as the kit's field with the value, and its label a hit region too)
        let mut h = RecHost::new(1860, 2480);
        let mut p = Pos::default();
        draw_menu(&mut h, "T", "Back", &it, &mut p, 1860, 2480, Deco::FRAME);
        let field = h.commands.iter().find_map(|c| match c {
            Cmd::Element { kind: "field", label, h: fh, .. } => Some((label.clone(), *fh)),
            _ => None,
        });
        assert_eq!(field, Some(("133 ms".to_string(), 112)));
        assert_eq!(h.hits.iter().filter(|hit| hit.0 == 0).count(), 2);
        assert!(!h.commands.iter().any(|c| matches!(c, Cmd::Element { kind: "button", label, .. } if label == "+")));
    }

    /// The focus on the primary goes to the primary button; a primary button without the focus is drawn plain.
    #[test]
    fn only_the_focus_fills_a_button() {
        let it = vec![Item::button("Resume", true), Item::button("Restart", false), Item::button("Quit", false)];
        for focus in 0..3 {
            let mut h = RecHost::new(1404, 1872);
            let mut p = Pos { focus, ..Pos::default() };
            draw_menu(&mut h, "T", "Back", &it, &mut p, 1404, 1872, Deco::FRAME);
            let filled: Vec<&str> = h
                .commands
                .iter()
                .filter_map(|c| match c {
                    Cmd::Element { kind: "button", label, style: st, .. }
                        if *st == style::SELECTED || *st == style::PRIMARY =>
                    {
                        Some(label.as_str())
                    }
                    _ => None,
                })
                .collect();
            assert_eq!(filled, vec![it[focus].label.as_str()], "focus {focus}");
        }
        let mut p = Pos::PRIMARY;
        let it = vec![Item::row("A"), Item::button("Start", true), Item::button("B", false)];
        settle(&it, &mut p);
        assert_eq!(p.focus, 1);
    }

    /// A line of chips fills its chosen chip only while the line has the focus, as a line of cursor chips fills
    /// the chip under its cursor, and then has no ring. With the focus elsewhere the chosen chip is drawn plain,
    /// a bar in ink inside it under its label, so the screen's one filled element is the focus.
    #[test]
    fn only_the_focus_fills_a_chip() {
        let it = vec![
            Item::chips("", vec!["20 lines".into(), "40 lines".into(), "100 lines".into()], Some(1)),
            Item::button("Start", true),
        ];
        for (w, ht) in [(1860, 2480), (2480, 1860), (1404, 1872), (1200, 900)] {
            for focus in [0, 1] {
                let mut h = RecHost::new(w, ht);
                let mut p = Pos { focus, ..Pos::default() };
                draw_menu(&mut h, "T", "Back", &it, &mut p, w, ht, Deco::FRAME);
                let chips: Vec<(i32, Rect)> = h
                    .commands
                    .iter()
                    .filter_map(|c| match c {
                        Cmd::Element { kind: "chip", x, y, w, h, style: st, .. } => {
                            Some((*st, Rect::new(*x, *y, *w, *h)))
                        }
                        _ => None,
                    })
                    .collect();
                assert_eq!(chips.len(), 3);
                let filled: Vec<usize> = (0..3).filter(|&k| chips[k].0 == 1).collect();
                let bars: Vec<Rect> = h
                    .commands
                    .iter()
                    .filter_map(|c| match *c {
                        Cmd::FillRect { x, y, w, h, gray: 0 } => Some(Rect::new(x, y, w, h)),
                        _ => None,
                    })
                    .filter(|r| chips.iter().any(|(_, c)| c.overlaps(r)))
                    .collect();
                let rings = h.commands.iter().filter(|c| matches!(c, Cmd::Element { kind: "frame", .. })).count();
                let start_filled = h
                    .commands
                    .iter()
                    .any(|c| matches!(c, Cmd::Element { kind: "button", label, style: 1, .. } if label == "Start"));
                if focus == 0 {
                    assert_eq!((filled, bars.len(), rings, start_filled), (vec![1], 0, 0, false), "{w}x{ht}");
                } else {
                    assert_eq!((filled, bars.len(), rings, start_filled), (vec![], 1, 0, true), "{w}x{ht}");
                    // (the bar lies inside the chosen chip, under its middle, clear of its rounded ends)
                    let (c, b) = (chips[1].1, bars[0]);
                    assert!(c.holds(&b) && b.y > c.y + c.h / 2, "{w}x{ht}: {b:?} in {c:?}");
                    assert!(b.x >= c.x + c.h / 2 && b.right() <= c.right() - c.h / 2, "{w}x{ht}: {b:?} in {c:?}");
                }
            }
        }
        // (a line with no chip chosen shows its focus by the ring)
        let it = vec![Item::chips("", vec!["a".into(), "b".into()], None), Item::button("B", false)];
        let mut h = RecHost::new(1860, 2480);
        let mut p = Pos::default();
        draw_menu(&mut h, "T", "Back", &it, &mut p, 1860, 2480, Deco::FRAME);
        assert_eq!(h.commands.iter().filter(|c| matches!(c, Cmd::Element { kind: "frame", .. })).count(), 1);
    }

    /// A menu's block is centred both ways, at every body size, on one page and on each page of a long list (its
    /// frame standing still as they turn), inside the body with its ornaments.
    #[test]
    fn menus_are_one_centred_block() {
        let short: Vec<Item> = (0..4).map(|k| Item::row(format!("row {k}"))).collect();
        let long: Vec<Item> = (0..40).map(|k| Item::row(format!("row {k}"))).collect();
        for (w, ht) in [(1860, 2480), (2480, 1860), (1920, 2560), (1404, 1872), (1200, 900)] {
            for it in [&short, &long] {
                let mut h = RecHost::new(w, ht);
                let mut p = Pos::default();
                let (pages, b) = draw_menu(&mut h, "Title", "Back", it, &mut p, w, ht, Deco::FRAME);
                let (cx, cy) = (b.x + b.w / 2, b.y + b.h / 2);
                assert!((cx - w / 2).abs() <= 2 && (cy - ht / 2).abs() <= 2, "{w}x{ht}: {b:?}");
                let u = ornaments::frame_unit(w, ht);
                let out = ornaments::frame_outer(u);
                assert!(b.x - out >= 0 && b.y - out >= 0 && b.right() + out <= w && b.bottom() + out <= ht);
                for &(_, x, y, hw, hh) in &h.hits {
                    assert!(b.holds(&Rect::new(x, y, hw, hh)), "{w}x{ht}: a hit outside the block");
                }
                if pages.count() > 1 {
                    assert_eq!(tap(it, &mut p, &pages, NEXT_ID), Ev::Moved);
                    h.begin_call();
                    let (_, b2) = draw_menu(&mut h, "Title", "Back", it, &mut p, w, ht, Deco::FRAME);
                    assert_eq!(b2, b, "{w}x{ht}: the frame moved with the page");
                }
            }
        }
    }

    /// A note of parts (the results' statistics) is drawn in lines of whole parts that fit its column, the dot
    /// only between two parts on a line, and its height counts those lines; a note without the joint is drawn as
    /// it is.
    #[test]
    fn a_note_of_parts_never_breaks_a_part() {
        let parts: Vec<String> =
            ["time 0:28.200", "lines 20", "pieces 57", "pieces/s 2.02", "attack 3 (6.3/min)", "longest combo 1"]
                .iter()
                .map(|p| p.to_string())
                .collect();
        let it = Item::small(parts.join(SEP)).centred();
        for w in [120, 300, 520, 900, 4000] {
            let mut h = RecHost::new(1200, 900);
            let s = Sizes::read(&mut h);
            let tall = height(&mut h, &it, w, &s);
            draw_item(&mut h, 0, &it, false, 0, 0, 0, w, tall, &s);
            let words = h
                .commands
                .iter()
                .find_map(|c| match c {
                    Cmd::KitText { text, .. } => Some(text.clone()),
                    _ => None,
                })
                .expect("the note is drawn");
            let lines: Vec<&str> = words.split('\n').collect();
            let back: Vec<&str> = lines.iter().flat_map(|l| l.split(SEP)).collect();
            assert_eq!(back, parts, "{w}: every part whole, in order, once");
            for l in &lines {
                assert!(!l.starts_with(SEP.trim()) && !l.ends_with(SEP.trim()), "{w}: {l:?}");
                assert!(
                    !l.contains(SEP) || h.measure_width(l, role::SMALL) <= w * 10 / 11,
                    "{w}: {l:?} is wider than its column"
                );
            }
            // (lines that fit are a line each; a part too wide alone is wrapped by the kit, and counted so)
            let n = lines.len() as i32;
            if lines.iter().all(|l| h.measure_width(l, role::SMALL) <= w * 10 / 11) {
                assert_eq!(tall, n * s.line_small, "{w}: {lines:?}");
            } else {
                assert!(tall > n * s.line_small, "{w}: {lines:?}");
            }
            match w {
                120 => assert_eq!(lines.len(), parts.len(), "{w}: {lines:?}"),
                900 => assert!(lines.len() > 1 && lines.len() < parts.len(), "{w}: {lines:?}"),
                4000 => assert_eq!(lines.len(), 1, "{w}: {lines:?}"),
                _ => {}
            }
        }
        let mut h = RecHost::new(1200, 900);
        let s = Sizes::read(&mut h);
        let plain = Item::small("a \u{b7} b");
        draw_item(&mut h, 0, &plain, false, 0, 0, 0, 300, 40, &s);
        assert!(h.commands.iter().any(|c| matches!(c, Cmd::KitText { text, .. } if text == "a \u{b7} b")));
    }
}
