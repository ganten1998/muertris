//! The play screen's layout from the body's size (DESIGN.md 8.4): the board in the middle with the rows over it
//! where a piece enters, hold and the statistics on its left, the next pieces and the clear words on its right, the
//! header across the top. Hold's size and place and the next pieces' size are the player's (Settings > Looks): hold
//! at the top or the foot of the left column, or in the right column above or below the next pieces. Each zone of
//! the refresh plan (8.5) is a rectangle of its own, apart from the others wherever hold sits, so a pass that sends
//! one zone changes pixels inside that rectangle alone.

use game_core::{ABOVE_ROWS, PREVIEW_MAX};
use game_play::settings::{HoldPlace, HoldSize, NextSize};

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

/// The next pieces' size (Settings > Looks) and how many the rules show (Settings > Rules > Previews).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NextLook {
    pub size: NextSize,
    pub count: u8,
}

impl NextLook {
    /// The first 3/5 of a cell, the others 1/2, five of them: the defaults, and Next before 0.3.2.
    pub const STANDARD: NextLook = NextLook { size: NextSize::Standard, count: 5 };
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
    /// The board's visible cells.
    pub well: Rect,
    /// The rows over the well (`ABOVE_ROWS` of them, on its top edge and over its frame's top rules) where the
    /// piece in play shows as it enters above the field; part of the Board zone.
    pub above: Rect,
    pub header: Rect,
    /// The pause mark in the header (a hit region).
    pub pause: Rect,
    pub hold: Rect,
    pub next: Rect,
    pub stats: Rect,
    pub notice: Rect,
    /// Where the pulse marks sit, under the statistics.
    pub pulse: Rect,
    /// The preview cell of the first next piece (3/5 of a cell at the standard size), and of the others (1/2), as
    /// Next size asks and the column holds (`next_cells`).
    pub small: i32,
    pub tiny: i32,
    /// How many next pieces the zone shows: the previews asked for, unless even the smallest sizes cannot hold
    /// them (no body size of 8.4 comes to that).
    pub next_shown: u8,
    /// Hold's preview cell: its size's share of a cell, held to a quarter of its column.
    pub hold_cell: i32,
    /// The design pixel of the pixel digits.
    pub dpx: i32,
    /// The height of a label line over a number.
    pub caption_line: i32,
    /// The kit's title line (the end banner's word).
    pub title_line: i32,
    /// One statistic: its label and its number, then half a gap.
    pub stat_h: i32,
    /// One statistic with no space after it: its label and its number.
    pub stat_min: i32,
}

impl Layout {
    /// The zones, in the refresh plan's order: Board (the well and the rows over it), Notice, Next, Hold, Stats.
    pub fn zones(&self) -> [Rect; 5] {
        [self.board(), self.notice, self.next, self.hold, self.stats]
    }

    /// The Board zone: the well and the rows over it.
    pub fn board(&self) -> Rect {
        self.well.union(&self.above)
    }

    /// How many statistics fit the column: as many as half a gap after each leaves room for, or, where that is
    /// fewer than STATS_SHOWN, up to that many with less after each (DESIGN.md 8.4).
    pub fn stat_lines(&self) -> usize {
        if self.stat_h <= 0 || self.stat_min <= 0 {
            return 0;
        }
        let roomy = self.stats.h / self.stat_h;
        let close = (self.stats.h / self.stat_min).min(STATS_SHOWN);
        roomy.max(close).max(0) as usize
    }

    /// From one statistic to the next when `n` are shown: half a gap after each where they fit so, else as much as
    /// leaves room for them all (down to none: the caption line's own leading stays between a number and the next
    /// caption).
    pub fn stat_step(&self, n: usize) -> i32 {
        let n = (n as i32).max(1);
        if n * self.stat_h <= self.stats.h {
            self.stat_h
        } else {
            (self.stats.h / n).clamp(self.stat_min.min(self.stat_h), self.stat_h)
        }
    }

    /// The place of pulse mark `i`.
    pub fn pulse_mark(&self, i: usize) -> Rect {
        Rect::new(self.pulse.x + i as i32 * PULSE_STEP, self.pulse.y, PULSE_MARK, PULSE_MARK)
    }
}

/// The statistics the column keeps room for, where a tighter spacing makes it (DESIGN.md 8.4): the most a mode shows
/// with the default looks, Vela's time left, time, lines, level, score, pieces per second and finesse.
pub const STATS_SHOWN: i32 = 7;

/// The height the next pieces take: their label, then each piece's two cells and half a cell after it but the last.
fn next_extent(cap: i32, cells: &[i32]) -> i32 {
    cap + cells.iter().map(|&c| 2 * c + c / 2).sum::<i32>() - cells.last().map_or(0, |&c| c / 2)
}

/// The next pieces' cells for the room the right column leaves them (DESIGN.md 8.4, Next): `count` pieces at the
/// shares Next size asks, each held to a quarter of the column; while they do not fit `room`, the later pieces step
/// down a share (1/1, 4/5, 3/5, 1/2), then the first (to 3/5, the size before 0.3.2), and, should even that not
/// fit, the last pieces are left out. The first's cell, the others', and how many are shown.
fn next_cells(cell: i32, col_w: i32, cap: i32, look: NextLook, room: i32) -> (i32, i32, u8) {
    let at = |step: usize| {
        let (num, den) = NextSize::STEPS[step];
        (cell * num / den).min(col_w / 4).max(2)
    };
    let (mut first, mut rest) = look.size.steps();
    let mut n = (look.count as usize).min(PREVIEW_MAX);
    let fits = |first: usize, rest: usize, n: usize| {
        let mut cells = [at(rest); PREVIEW_MAX];
        cells[0] = at(first);
        next_extent(cap, &cells[..n]) <= room
    };
    while !fits(first, rest, n) {
        if rest > 0 {
            rest -= 1;
        } else if first > 1 {
            first -= 1;
        } else if n > 0 {
            n -= 1;
        } else {
            break;
        }
    }
    (at(first), at(rest), n as u8)
}

/// The play screen's layout for a body of `body`, a field `rows` high, the board at `scale_pct` of the largest that
/// fits (60 to 100), hold as `hold` says and the next pieces as `next` does.
pub fn layout(body: (i32, i32), rows: u8, scale_pct: u8, hold: HoldLook, next: NextLook, m: &Metrics) -> Layout {
    let (w, h) = (body.0.max(1), body.1.max(1));
    let rows_i = rows.max(1) as i32;
    let above_rows = ABOVE_ROWS as i32;
    let header = Rect::new(0, 0, w, m.header_h);
    let avail_h = (h - m.header_h - 2 * m.margin - 2 * FRAME).max(rows_i);
    // The rows over the well, where a piece entering above the field shows (DESIGN.md 5.2, 8.4): they stand on the
    // well's top edge, over the frame's top rules, and keep half a gap under the header. They take the place of
    // the margin over the frame, and of the board's own size where that is not room enough.
    let sky_top = m.header_h + m.gap / 2;
    let sky_h = (h - sky_top - FRAME - m.margin).max(rows_i + above_rows);
    // (each side keeps 4.5 preview cells of 3/5 of a cell and a margin: W - 2 FRAME - 2 MARGIN >= 15.4 c)
    let by_h = (avail_h / rows_i).min(sky_h / (rows_i + above_rows));
    let by_w = ((w - 2 * FRAME - 2 * m.margin - 2 * m.gap).max(10) as i64 * 10 / 154) as i32;
    let cell = (by_h.min(by_w) * scale_pct.clamp(60, 100) as i32 / 100).max(4);
    let well_w = 10 * cell;
    let well_h = rows_i * cell;
    // (centred in the room under the header as before, and low enough for the rows over it)
    let centred = m.header_h + m.margin + FRAME + (avail_h - well_h) / 2;
    let well = Rect::new((w - well_w) / 2, centred.max(sky_top + above_rows * cell), well_w, well_h);
    let above = Rect::new(well.x, well.y - above_rows * cell, well_w, above_rows * cell);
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
    // (pixel digits: nine glyphs of six design pixels fit the column, and no taller than a cell)
    let dpx = (left.w / 54).min(cell / 7).clamp(2, 12);
    // The clear notice: five lines of pixel words (their marks, letters and a gap) at the digits' size, four and
    // one a long clear word may be broken into.
    let notice_h = 5 * (digits::MARK_ROOM + digits::HEIGHT + 1) * dpx;
    // Next: its label and the pieces. At the standard size (the first 3/5 of a cell, the others 1/2) it keeps room
    // for six, as it always has; a larger size takes what its pieces need, from the room the right column leaves
    // under hold (when hold is there, above Next) and over hold (below Next) and the notice.
    let std_h = cap + 2 * (cell * 3 / 5).max(2) + m.gap / 2 + 5 * (2 * (cell / 2).max(2) + (cell / 2).max(2) / 2);
    let next_top = if hold.place == HoldPlace::RightAboveNext { right.y + hold_h + m.gap } else { right.y };
    let under = if hold.place == HoldPlace::RightBelowNext { m.gap + hold_h } else { 0 };
    let room = bottom - next_top - under - m.gap - notice_h;
    let (small, tiny, next_shown) = next_cells(cell, right.w, cap, next, room);
    let mut cells = [tiny; PREVIEW_MAX];
    cells[0] = small;
    let extent = next_extent(cap, &cells[..next_shown as usize]);
    let next_h = extent.max(std_h.min(room));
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
    // The clear notice under what the right column holds.
    let last = if hold.place == HoldPlace::RightBelowNext { hold_r.bottom() } else { next.bottom() };
    let notice_y = last + m.gap;
    let notice = Rect::new(right.x, notice_y, right.w, notice_h.min((bottom - notice_y).max(0)));
    // One statistic: its caption over its digits, then half a gap (`Layout::stat_step` takes less where the
    // statistics shown need it).
    let stat_min = cap + 7 * dpx;
    let stat_h = stat_min + m.gap / 2;
    let pause = Rect::new(w - m.margin - m.button, (m.header_h - m.button) / 2, m.button, m.button);
    Layout {
        body: (w, h),
        rows,
        cell,
        well,
        above,
        header,
        pause,
        hold: hold_r,
        next,
        stats,
        notice,
        pulse,
        small,
        tiny,
        next_shown,
        hold_cell,
        dpx,
        caption_line: cap,
        title_line: m.title_line,
        stat_h,
        stat_min,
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

    const NEXT_SIZES: [NextSize; 4] = [NextSize::Standard, NextSize::Large, NextSize::Larger, NextSize::BoardCell];

    /// Every next size and every count of previews the rules allow (0 to 6).
    fn next_looks() -> Vec<NextLook> {
        NEXT_SIZES.iter().flat_map(|&size| (0..=PREVIEW_MAX as u8).map(move |count| NextLook { size, count })).collect()
    }

    /// The next pieces' cells as the zone draws them: the first, then the others.
    fn drawn_cells(l: &Layout) -> Vec<i32> {
        (0..l.next_shown as usize).map(|i| if i == 0 { l.small } else { l.tiny }).collect()
    }

    /// At every body size, both field heights, the smallest and the largest board, every hold size and place, and
    /// every next size with every count of previews: every zone inside the body and apart from the others and from
    /// the board's frame, the rows over the well on its top edge and under the header, hold's box whole with four
    /// of its cells across, every preview asked for shown whole inside Next, room for four statistics (seven with
    /// hold as it is by default) and the notice's five lines.
    #[test]
    fn every_body_size_lays_out_apart_and_inside() {
        let m = Metrics::STANDARD;
        for &(w, h) in &SIZES {
            for rows in [22u8, 24] {
                for pct in [60u8, 100] {
                    for (hold, next) in
                        hold_looks().into_iter().flat_map(|h| next_looks().into_iter().map(move |n| (h, n)))
                    {
                        let l = layout((w, h), rows, pct, hold, next, &m);
                        let at = format!("{w}x{h} rows {rows} {pct}% {hold:?} {next:?}");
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
                        // (the rows over the well: two of its cells high, on its top edge, under the header)
                        assert_eq!(l.above, Rect::new(l.well.x, l.well.y - 2 * l.cell, l.well.w, 2 * l.cell), "{at}");
                        assert!(l.above.y >= l.header.bottom() + m.gap / 2, "{at}: {:?} under the header", l.above);
                        assert_eq!(l.zones()[0], l.well.union(&l.above));
                        // (hold's box whole, four of its cells across; the first next piece fits its column)
                        assert_eq!(l.hold.h, l.caption_line + 2 * l.hold_cell + m.gap / 2, "{at}");
                        assert!(4 * l.hold_cell <= l.hold.w && 4 * l.small <= l.next.w, "{at}: {l:?}");
                        let (num, den) = hold.size.of_cell();
                        assert!(l.hold_cell <= l.cell * num / den, "{at}");
                        // (every preview asked for, whole inside the zone, none larger than its size asks)
                        assert_eq!(l.next_shown, next.count, "{at}: every preview shown");
                        assert!(next_extent(l.caption_line, &drawn_cells(&l)) <= l.next.h, "{at}: {l:?}");
                        let (first, rest) = next.size.steps();
                        let share = |step: usize| l.cell * NextSize::STEPS[step].0 / NextSize::STEPS[step].1;
                        assert!(l.small <= share(first).max(2) && l.tiny <= share(rest).max(2), "{at}");
                        assert!(l.tiny <= l.small, "{at}: the first is never the smaller");
                        if next.size == NextSize::Standard {
                            // (as before 0.3.2: 3/5 and 1/2 of a cell, room for six)
                            assert_eq!((l.small, l.tiny), ((l.cell * 3 / 5).max(2), (l.cell / 2).max(2)), "{at}");
                            let next_h = l.caption_line + 2 * l.small + m.gap / 2 + 5 * (2 * l.tiny + l.tiny / 2);
                            assert_eq!(l.next.h, next_h, "{at}: the six next pieces");
                        }
                        assert!(l.stat_lines() >= 4, "{at}: {} statistics", l.stat_lines());
                        // (with hold as it is by default, the most a mode shows with the default looks: Vela's six
                        // and finesse; the column holds nine glyphs, finesse's "99% 99999")
                        if hold == HoldLook::STANDARD {
                            assert!(l.stat_lines() >= STATS_SHOWN as usize, "{at}: {} statistics", l.stat_lines());
                        }
                        // (as many as it holds, each whole, none closer than its caption and number)
                        let n = l.stat_lines();
                        assert!(n as i32 * l.stat_step(n) <= l.stats.h && l.stat_step(n) >= l.stat_min, "{at}");
                        assert!(l.stat_step(1) == l.stat_h && l.stat_step(4) == l.stat_h, "{at}: half a gap");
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
        let at = |size, place| layout((1860, 2480), 22, 100, HoldLook { size, place }, NextLook::STANDARD, &m);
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
        let full_left = HoldLook { size: HoldSize::BoardCell, place: HoldPlace::LeftTop };
        let wide = layout((2480, 1860), 22, 100, full_left, NextLook::STANDARD, &m);
        assert_eq!(wide.hold_cell, wide.cell, "landscape has room for a whole cell");
    }

    #[test]
    fn cells_are_the_sizes_design_expects() {
        let at =
            |w, h, rows, pct| layout((w, h), rows, pct, HoldLook::STANDARD, NextLook::STANDARD, &Metrics::STANDARD);
        let c = |w, h| at(w, h, 22, 100).cell;
        // (DESIGN.md 8.4: 93 on the Scribe in portrait, 68 in landscape, 97 on the Manta, 68 on the Nomad, 28 in
        // the small window; this layout keeps the header, the two rows over the well and a margin under the board)
        assert_eq!([c(1860, 2480), c(2480, 1860), c(1920, 2560), c(1404, 1872), c(1200, 900)], [93, 68, 97, 68, 28]);
        // (the board size setting scales the cell)
        assert_eq!(at(1860, 2480, 22, 60).cell, c(1860, 2480) * 60 / 100);
        // (a taller field gives smaller cells)
        assert!(at(1860, 2480, 24, 100).cell < c(1860, 2480));
        // (a smaller board sits as before, centred under the header, with room over it to spare)
        let small = at(1920, 2560, 22, 60);
        assert_eq!(small.well.y, 150 + 50 + FRAME + (2560 - 150 - 100 - 2 * FRAME - small.well.h) / 2);
    }

    /// Next size: today's look by default; the larger sizes at their shares of a cell where the column holds them,
    /// the later pieces stepping down (then the first) where it does not, and every preview asked for shown.
    #[test]
    fn next_sizes_grow_and_step_down_to_fit() {
        let m = Metrics::STANDARD;
        let at = |body, size, count, place| {
            layout(body, 22, 100, HoldLook { size: HoldSize::Standard, place }, NextLook { size, count }, &m)
        };
        // The Manta in portrait, six previews: a whole cell for every piece is held to a quarter of the column,
        // and all six fit.
        let manta = at((1920, 2560), NextSize::BoardCell, 6, HoldPlace::LeftTop);
        let quarter = manta.next.w / 4;
        assert_eq!((manta.small, manta.tiny, manta.next_shown), (manta.cell.min(quarter), manta.cell.min(quarter), 6));
        let std = at((1920, 2560), NextSize::Standard, 6, HoldPlace::LeftTop);
        assert_eq!((std.small, std.tiny), (std.cell * 3 / 5, std.cell / 2));
        let large = at((1920, 2560), NextSize::Large, 6, HoldPlace::LeftTop);
        assert_eq!((large.small, large.tiny), (large.cell * 4 / 5, large.cell * 3 / 5));
        // (Next a whole cell over hold on the right, and the clear words' lines under them, step the later pieces
        // down in landscape, but never the first while the others can step)
        for body in SIZES {
            for place in [HoldPlace::LeftTop, HoldPlace::RightAboveNext, HoldPlace::RightBelowNext] {
                let l = at(body, NextSize::BoardCell, 6, place);
                assert_eq!(l.next_shown, 6);
                if l.tiny < l.small {
                    assert_eq!(l.small, l.cell.min(l.next.w / 4), "{body:?} {place:?}: the first keeps its size");
                }
            }
        }
        let wide = at((2480, 1860), NextSize::BoardCell, 6, HoldPlace::RightBelowNext);
        assert!(wide.tiny < wide.small, "landscape with hold under Next: the later pieces step down: {wide:?}");
        // (fewer previews leave room for larger ones)
        let few = at((2480, 1860), NextSize::BoardCell, 2, HoldPlace::RightBelowNext);
        assert_eq!(few.tiny, few.small);
    }
}
