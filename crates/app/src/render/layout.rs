//! The play screen's layout from the body's size (DESIGN.md 8.4): the board in the middle, hold and the
//! statistics on its left, the next pieces and the clear words on its right, the header across the top. Each
//! zone of the refresh plan (8.5) is a rectangle of its own, apart from the others, so a pass that sends one zone
//! changes pixels inside that rectangle alone.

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
}

/// The theme's sizes the layout reads (the kit's metrics, read once a pass).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Metrics {
    pub margin: i32,
    pub gap: i32,
    pub header_h: i32,
    /// A caption's line (the kit's SMALL line): the height of a label above a number.
    pub caption_line: i32,
    /// The header's pause mark, the size of the header's round buttons.
    pub button: i32,
}

impl Metrics {
    /// KIT.md's Gothic values (tests and a host that answers -1).
    pub const STANDARD: Metrics = Metrics { margin: 50, gap: 24, header_h: 150, caption_line: 40, button: 96 };
}

/// Room around the well for the thick-and-thin frame: 2 px of paper, the thin rule (1 px), 4 px, the thick rule
/// (3 px), and the lozenges at the corners beyond it.
pub const FRAME: i32 = 14;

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
    /// The preview cell of hold and of the first next piece (3/5 of a cell), and of the others (1/2).
    pub small: i32,
    pub tiny: i32,
    /// The design pixel of the pixel digits.
    pub dpx: i32,
    /// The height of a label line over a number.
    pub caption_line: i32,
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

/// The play screen's layout for a body of `body`, a field `rows` high and the board at `scale_pct` of the
/// largest that fits (60 to 100).
pub fn layout(body: (i32, i32), rows: u8, scale_pct: u8, m: &Metrics) -> Layout {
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
    // Hold: its label, and a box of 4 x 2 preview cells.
    let hold = Rect::new(left.x, left.y, left.w, cap + 2 * small + m.gap / 2);
    // The pulse marks at the foot of the left column; the statistics between.
    let pulse = Rect::new(left.x, bottom - PULSE_MARK, left.w, PULSE_MARK);
    let stats_y = hold.bottom() + m.gap;
    let stats = Rect::new(left.x, stats_y, left.w, (pulse.y - m.gap - stats_y).max(0));
    // Next: its label, the first piece in preview cells, five more in small cells, always room for six.
    let next_h = cap + 2 * small + m.gap / 2 + 5 * (2 * tiny + tiny / 2);
    let next = Rect::new(right.x, right.y, right.w, next_h.min(right.h));
    // (pixel digits: nine glyphs of six design pixels fit the column, and no taller than a cell)
    let dpx = (left.w / 54).min(cell / 7).clamp(2, 12);
    // The clear notice: five lines of pixel words (their marks, letters and a gap) at the digits' size, four and
    // one a long clear word may be broken into.
    let notice_y = next.bottom() + m.gap;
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
        hold,
        next,
        stats,
        notice,
        pulse,
        small,
        tiny,
        dpx,
        caption_line: cap,
        stat_h,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(i32, i32); 5] = [(1860, 2480), (2480, 1860), (1920, 2560), (1404, 1872), (1200, 900)];

    #[test]
    fn every_body_size_lays_out_apart_and_inside() {
        for &(w, h) in &SIZES {
            for rows in [22u8, 24] {
                for pct in [60u8, 100] {
                    let l = layout((w, h), rows, pct, &Metrics::STANDARD);
                    let body = Rect::new(0, 0, w, h);
                    let mut all = l.zones().to_vec();
                    all.push(l.header);
                    all.push(l.pulse);
                    for r in &all {
                        assert!(body.holds(r), "{w}x{h} {rows} {pct}: {r:?} outside");
                    }
                    for (i, a) in all.iter().enumerate() {
                        for b in &all[i + 1..] {
                            assert!(!a.overlaps(b), "{w}x{h}: {a:?} and {b:?} overlap");
                        }
                    }
                    // (the frame around the well stays clear of the side columns)
                    let framed =
                        Rect::new(l.well.x - FRAME, l.well.y - FRAME, l.well.w + 2 * FRAME, l.well.h + 2 * FRAME);
                    for r in [l.hold, l.stats, l.next, l.notice, l.pulse, l.header] {
                        assert!(!framed.overlaps(&r), "{w}x{h}: the frame meets {r:?}");
                    }
                    assert!(body.holds(&framed));
                    assert!(body.holds(&l.pause) && l.header.holds(&l.pause));
                    // (hold's box and the first next piece fit their columns)
                    assert!(4 * l.small <= l.hold.w && 4 * l.small <= l.next.w, "{w}x{h}: {l:?}");
                    assert!(l.stat_lines() >= 4, "{w}x{h} {rows} {pct}: {} statistics", l.stat_lines());
                    assert!(9 * 6 * l.dpx <= l.stats.w);
                    assert_eq!(l.well.w, 10 * l.cell);
                    assert_eq!(l.well.h, rows as i32 * l.cell);
                }
            }
        }
    }

    #[test]
    fn cells_are_the_sizes_design_expects() {
        let c = |w, h| layout((w, h), 22, 100, &Metrics::STANDARD).cell;
        // (DESIGN.md 8.4: about 96 on the Scribe in portrait, 76 in landscape, 100 on the Manta, 74 on the Nomad;
        // this layout keeps the header and a margin above and below the board)
        assert!((90..=105).contains(&c(1860, 2480)), "{}", c(1860, 2480));
        assert!((68..=80).contains(&c(2480, 1860)), "{}", c(2480, 1860));
        assert!((95..=110).contains(&c(1920, 2560)), "{}", c(1920, 2560));
        assert!((68..=80).contains(&c(1404, 1872)), "{}", c(1404, 1872));
        assert!((25..=35).contains(&c(1200, 900)), "{}", c(1200, 900));
        // (the board size setting scales the cell)
        assert_eq!(layout((1860, 2480), 22, 60, &Metrics::STANDARD).cell, c(1860, 2480) * 60 / 100);
        // (a taller field gives smaller cells)
        assert!(layout((1860, 2480), 24, 100, &Metrics::STANDARD).cell < c(1860, 2480));
    }
}
