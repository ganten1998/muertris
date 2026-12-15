//! The play screen's layout from the body's size (DESIGN.md 8.4): the board in the middle, hold and the
//! statistics on its left, the next pieces and the clear words on its right, the header across the top. Hold's size
//! and place are the player's (Settings > Looks): at the top or the foot of the left column, or in the right column
//! above or below the next pieces. Each zone of the refresh plan (8.5) is a rectangle of its own, apart from the
//! others wherever hold sits, so a pass that sends one zone changes pixels inside that rectangle alone.

use game_play::settings::{HoldPlace, HoldSize};

use crate::render::digits;

/// A rectangle in body pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
    pub const fn right(&self) -> i32 {
        self.x + self.w
    }
    pub const fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub const fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }
    /// Whether the two share a pixel.
    pub const fn overlaps(&self, o: &Rect) -> bool {
        !self.is_empty()
            && !o.is_empty()
            && self.x < o.right()
            && o.x < self.right()
            && self.y < o.bottom()
            && o.y < self.bottom()
    }
    /// Whether `o` lies wholly inside this one.
    pub const fn holds(&self, o: &Rect) -> bool {
        o.x >= self.x && o.y >= self.y && o.right() <= self.right() && o.bottom() <= self.bottom()
    }
    pub const fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    /// The least rectangle that holds both.
    pub fn union(&self, o: &Rect) -> Rect {
        let (x, y) = (self.x.min(o.x), self.y.min(o.y));
        Rect::new(x, y, self.right().max(o.right()) - x, self.bottom().max(o.bottom()) - y)
    }
}

/// The theme's sizes the layout reads (the kit's metrics, read once a pass).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    pub margin: i32,
    pub gap: i32,
    pub header_h: i32,
    /// A caption's line (the kit's SMALL line): the height of a label above a number.
    pub caption_line: i32,
    /// A title's line (the kit's TITLE line): the end banner's word.
    pub title_line: i32,
    /// The header's pause mark, the size of the header's round buttons.
    pub button: i32,
}

impl Metrics {
    /// KIT.md's Gothic values (tests and a host that answers -1).
    pub const STANDARD: Metrics =
        Metrics { margin: 50, gap: 24, header_h: 150, caption_line: 40, title_line: 76, button: 96 };
}

/// Room around the well for the thick-and-thin frame: 2 px of paper, the thin rule (1 px), 4 px, the thick rule
/// (3 px), and the lozenges at the corners beyond it.
pub const FRAME: i32 = 14;

/// Hold's size and place (Settings > Looks).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HoldLook {
    pub size: HoldSize,
    pub place: HoldPlace,
}

impl HoldLook {
    /// 3/5 of a cell at the top of the left column: the defaults, and hold before 0.3.0.
    pub const STANDARD: HoldLook = HoldLook { size: HoldSize::Standard, place: HoldPlace::LeftTop };
}

/// The size the pulse marks take: 4 x 4 px squares, 12 px apart.
pub const PULSE_MARK: i32 = 4;
pub const PULSE_STEP: i32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    pub body: (i32, i32),
    pub rows: u8,
    /// A board cell's side, in pixels.
    pub cell: i32,
    /// The board's cells: the Board zone.
    pub well: Rect,
    pub header: Rect,
    /// The pause mark in the header (a hit region).
    pub pause: Rect,
    pub hold: Rect,
    pub next: Rect,
    pub stats: Rect,
    pub notice: Rect,
    /// Where the pulse marks sit, under the statistics.
    pub pulse: Rect,
    /// The preview cell of the first next piece (3/5 of a cell), and of the others (1/2).
    pub small: i32,
    pub tiny: i32,
    /// Hold's preview cell: its size's share of a cell, held to a quarter of its column.
    pub hold_cell: i32,
    /// The design pixel of the pixel digits.
    pub dpx: i32,
    /// The height of a label line over a number.
    pub caption_line: i32,
    /// The kit's title line (the end banner's word).
    pub title_line: i32,
    /// One statistic: its label and its number.
    pub stat_h: i32,
}

impl Layout {
    /// The zones, in the refresh plan's order: Board, Notice, Next, Hold, Stats.
    pub fn zones(&self) -> [Rect; 5] {
        [self.well, self.notice, self.next, self.hold, self.stats]
    }

    /// How many statistics fit the column.
    pub fn stat_lines(&self) -> usize {
        if self.stat_h <= 0 {
            return 0;
        }
        (self.stats.h / self.stat_h).max(0) as usize
    }

    /// The place of pulse mark `i`.
    pub fn pulse_mark(&self, i: usize) -> Rect {
        Rect::new(self.pulse.x + i as i32 * PULSE_STEP, self.pulse.y, PULSE_MARK, PULSE_MARK)
    }
}

/// The play screen's layout for a body of `body`, a field `rows` high, the board at `scale_pct` of the largest that
/// fits (60 to 100) and hold as `hold` says.
pub fn layout(body: (i32, i32), rows: u8, scale_pct: u8, hold: HoldLook, m: &Metrics) -> Layout {
    let (w, h) = (body.0.max(1), body.1.max(1));
    let rows_i = rows.max(1) as i32;
    let header = Rect::new(0, 0, w, m.header_h);
    let avail_h = (h - m.header_h - 2 * m.margin - 2 * FRAME).max(rows_i);
    // (each side keeps 4.5 preview cells of 3/5 of a cell and a margin: W - 2 FRAME - 2 MARGIN >= 15.4 c)
    let by_h = avail_h / rows_i;
    let by_w = ((w - 2 * FRAME - 2 * m.margin - 2 * m.gap).max(10) as i64 * 10 / 154) as i32;
    let cell = (by_h.min(by_w) * scale_pct.clamp(60, 100) as i32 / 100).max(4);
    let well_w = 10 * cell;
    let well_h = rows_i * cell;
    let well = Rect::new((w - well_w) / 2, m.header_h + m.margin + FRAME + (avail_h - well_h) / 2, well_w, well_h);
    let small = (cell * 3 / 5).max(2);
    let tiny = (cell / 2).max(2);
    let top = well.y - FRAME;
    let bottom = h - m.margin;
    let left = Rect::new(m.margin, top, (well.x - FRAME - m.gap - m.margin).max(0), (bottom - top).max(0));
    let rx = well.right() + FRAME + m.gap;
    let right = Rect::new(rx, top, (w - m.margin - rx).max(0), (bottom - top).max(0));
    let cap = m.caption_line;
    // Hold: its label, and a box of 4 x 2 of its preview cells (its share of a cell, at most a quarter of the
    // narrower column, so four always fit).
    let (num, den) = hold.size.of_cell();
    let hold_cell = (cell * num / den).min(left.w.min(right.w) / 4).max(2);
    let hold_h = cap + 2 * hold_cell + m.gap / 2;
    // The pulse marks at the foot of the left column.
    let pulse = Rect::new(left.x, bottom - PULSE_MARK, left.w, PULSE_MARK);
    let foot = pulse.y - m.gap;
    // Next: its label, the first piece in preview cells, five more in small cells, always room for six.
    let next_h = cap + 2 * small + m.gap / 2 + 5 * (2 * tiny + tiny / 2);
    let part = |x: i32, y: i32, w: i32, h: i32, to: i32| Rect::new(x, y, w, h.min((to - y).max(0)));
    // The left column: hold and the statistics (hold at its top or its foot, or the statistics alone); the right
    // column: hold and the next pieces in their order, the clear notice under them.
    let (hold_r, stats, next) = match hold.place {
        HoldPlace::LeftTop => {
            let h = part(left.x, left.y, left.w, hold_h, foot);
            let sy = h.bottom() + m.gap;
            (h, part(left.x, sy, left.w, foot - sy, foot), part(right.x, right.y, right.w, next_h, bottom))
        }
        HoldPlace::LeftBottom => {
            let h = part(left.x, (foot - hold_h).max(left.y), left.w, hold_h, foot);
            let st = part(left.x, left.y, left.w, h.y - m.gap - left.y, h.y);
            (h, st, part(right.x, right.y, right.w, next_h, bottom))
        }
        HoldPlace::RightAboveNext => {
            let h = part(right.x, right.y, right.w, hold_h, bottom);
            let n = part(right.x, h.bottom() + m.gap, right.w, next_h, bottom);
            (h, part(left.x, left.y, left.w, foot - left.y, foot), n)
        }
        HoldPlace::RightBelowNext => {
            let n = part(right.x, right.y, right.w, next_h, bottom);
            let h = part(right.x, n.bottom() + m.gap, right.w, hold_h, bottom);
            (h, part(left.x, left.y, left.w, foot - left.y, foot), n)
        }
    };
    // (pixel digits: nine glyphs of six design pixels fit the column, and no taller than a cell)
    let dpx = (left.w / 54).min(cell / 7).clamp(2, 12);
    // The clear notice under what the right column holds: five lines of pixel words (their marks, letters and a
    // gap) at the digits' size, four and one a long clear word may be broken into.
    let above = if hold.place == HoldPlace::RightBelowNext { hold_r.bottom() } else { next.bottom() };
    let notice_y = above + m.gap;
    let notice_h = 5 * (digits::MARK_ROOM + digits::HEIGHT + 1) * dpx;
    let notice = Rect::new(right.x, notice_y, right.w, notice_h.min((bottom - notice_y).max(0)));
    let stat_h = cap + 7 * dpx + m.gap / 2;
    let pause = Rect::new(w - m.margin - m.button, (m.header_h - m.button) / 2, m.button, m.button);
    Layout {
        body: (w, h),
        rows,
        cell,
        well,
        header,
        pause,
        hold: hold_r,
        next,
        stats,
        notice,
        pulse,
        small,
        tiny,
        hold_cell,
        dpx,
        caption_line: cap,
        title_line: m.title_line,
        stat_h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(i32, i32); 5] = [(1860, 2480), (2480, 1860), (1920, 2560), (1404, 1872), (1200, 900)];

    /// Every hold size and place there is.
    fn hold_looks() -> Vec<HoldLook> {
        let sizes = [HoldSize::Small, HoldSize::Standard, HoldSize::Large, HoldSize::BoardCell];
        let places = [HoldPlace::LeftTop, HoldPlace::LeftBottom, HoldPlace::RightAboveNext, HoldPlace::RightBelowNext];
        sizes.iter().flat_map(|&size| places.iter().map(move |&place| HoldLook { size, place })).collect()
    }

    /// At every body size, both field heights, the smallest and the largest board, and every hold size and place:
    /// every zone inside the body and apart from the others and from the board's frame, hold's box whole with four
    /// of its cells across, the next pieces' whole, room for four statistics and the notice's five lines.
    #[test]
    fn every_body_size_lays_out_apart_and_inside() {
        let m = Metrics::STANDARD;
        for &(w, h) in &SIZES {
            for rows in [22u8, 24] {
                for pct in [60u8, 100] {
                    for hold in hold_looks() {
                        let l = layout((w, h), rows, pct, hold, &m);
                        let at = format!("{w}x{h} rows {rows} {pct}% {hold:?}");
                        let body = Rect::new(0, 0, w, h);
                        let mut all = l.zones().to_vec();
                        all.push(l.header);
                        all.push(l.pulse);
                        for r in &all {
                            assert!(body.holds(r), "{at}: {r:?} outside");
                        }
                        for (i, a) in all.iter().enumerate() {
                            for b in &all[i + 1..] {
                                assert!(!a.overlaps(b), "{at}: {a:?} and {b:?} overlap");
                            }
                        }
                        // (the frame around the well stays clear of the side columns)
                        let framed =
                            Rect::new(l.well.x - FRAME, l.well.y - FRAME, l.well.w + 2 * FRAME, l.well.h + 2 * FRAME);
                        for r in [l.hold, l.stats, l.next, l.notice, l.pulse, l.header] {
                            assert!(!framed.overlaps(&r), "{at}: the frame meets {r:?}");
                        }
                        assert!(body.holds(&framed));
                        assert!(body.holds(&l.pause) && l.header.holds(&l.pause));
                        // (hold's box whole, four of its cells across; the first next piece fits its column)
                        assert_eq!(l.hold.h, l.caption_line + 2 * l.hold_cell + m.gap / 2, "{at}");
                        assert!(4 * l.hold_cell <= l.hold.w && 4 * l.small <= l.next.w, "{at}: {l:?}");
                        let (num, den) = hold.size.of_cell();
                        assert!(l.hold_cell <= l.cell * num / den, "{at}");
                        let next_h = l.caption_line + 2 * l.small + m.gap / 2 + 5 * (2 * l.tiny + l.tiny / 2);
                        assert_eq!(l.next.h, next_h, "{at}: the six next pieces");
                        assert!(l.stat_lines() >= 4, "{at}: {} statistics", l.stat_lines());
                        assert!(9 * 6 * l.dpx <= l.stats.w);
                        let notice_h = 5 * (digits::MARK_ROOM + digits::HEIGHT + 1) * l.dpx;
                        assert_eq!(l.notice.h, notice_h, "{at}: the notice's five lines");
                        assert_eq!(l.well.w, 10 * l.cell);
                        assert_eq!(l.well.h, rows as i32 * l.cell);
                    }
                }
            }
        }
    }

    /// Hold where the setting says: the left column's top or foot, or the right column above or below the next
    /// pieces; at the standard look exactly where it was before 0.3.0 (3/5 of a cell at the left column's top).
    #[test]
    fn hold_sits_where_its_place_says() {
        let m = Metrics::STANDARD;
        let at = |size, place| layout((1860, 2480), 22, 100, HoldLook { size, place }, &m);
        let std = at(HoldSize::Standard, HoldPlace::LeftTop);
        assert_eq!((std.hold.x, std.hold.y), (std.stats.x, std.well.y - FRAME));
        assert_eq!(std.hold_cell, std.small);
        assert!(std.stats.y > std.hold.bottom());
        let foot = at(HoldSize::Standard, HoldPlace::LeftBottom);
        assert_eq!(foot.hold.x, foot.stats.x);
        assert!(foot.hold.y > foot.stats.bottom() && foot.hold.bottom() < foot.pulse.y);
        let above = at(HoldSize::Standard, HoldPlace::RightAboveNext);
        assert_eq!(above.hold.x, above.next.x);
        assert!(above.hold.bottom() < above.next.y && above.next.bottom() < above.notice.y);
        let below = at(HoldSize::Standard, HoldPlace::RightBelowNext);
        assert_eq!(below.hold.x, below.next.x);
        assert!(below.next.bottom() < below.hold.y && below.hold.bottom() < below.notice.y);
        // (with hold on the right the statistics take the whole left column)
        assert!(above.stat_lines() > std.stat_lines());
        // (the sizes: half, 3/5, 4/5 and a whole cell, as far as the column holds four)
        let cell = std.cell;
        assert_eq!(at(HoldSize::Small, HoldPlace::LeftTop).hold_cell, cell / 2);
        assert_eq!(at(HoldSize::Large, HoldPlace::LeftTop).hold_cell, cell * 4 / 5);
        let full = at(HoldSize::BoardCell, HoldPlace::LeftTop);
        assert_eq!(full.hold_cell, cell.min(full.hold.w / 4));
        let wide = layout((2480, 1860), 22, 100, HoldLook { size: HoldSize::BoardCell, place: HoldPlace::LeftTop }, &m);
        assert_eq!(wide.hold_cell, wide.cell, "landscape has room for a whole cell");
    }

    #[test]
    fn cells_are_the_sizes_design_expects() {
        let c = |w, h| layout((w, h), 22, 100, HoldLook::STANDARD, &Metrics::STANDARD).cell;
        // (DESIGN.md 8.4: about 96 on the Scribe in portrait, 76 in landscape, 100 on the Manta, 74 on the Nomad;
        // this layout keeps the header and a margin above and below the board)
        assert!((90..=105).contains(&c(1860, 2480)), "{}", c(1860, 2480));
        assert!((68..=80).contains(&c(2480, 1860)), "{}", c(2480, 1860));
        assert!((95..=110).contains(&c(1920, 2560)), "{}", c(1920, 2560));
        assert!((68..=80).contains(&c(1404, 1872)), "{}", c(1404, 1872));
        assert!((25..=35).contains(&c(1200, 900)), "{}", c(1200, 900));
        // (the board size setting scales the cell)
        assert_eq!(layout((1860, 2480), 22, 60, HoldLook::STANDARD, &Metrics::STANDARD).cell, c(1860, 2480) * 60 / 100);
        // (a taller field gives smaller cells)
        assert!(layout((1860, 2480), 24, 100, HoldLook::STANDARD, &Metrics::STANDARD).cell < c(1860, 2480));
    }
}
