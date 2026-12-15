//! The menus' screen borders (DESIGN.md 8.8): an ornate band along the body's edges on every menu screen, over the
//! wallpaper and under the centred block, and the border's corner ornament on the block's frame in place of its
//! Talavera tiles. Never in play, nor on the pause card (play's margins are its pacer zones).
//!
//! A border is data: a take (`takes/border-*.txt`, in the format `render::take` describes and parses), baked into
//! the app by the build script as runs of cells, so a pass parses nothing. The cell is the largest whole number of px
//! that keeps the corner within 6% of the body's short side each way (2 px at least). The corners stand in the
//! body's corners, the units of each edge between them in a row centred on it, what they leave filled with the
//! fill's columns (rows down the sides) split between both ends, the last one cut where its end's share ends; a
//! medallion stands in the middle of its edge over its box cleared to paper.
//!
//! An edge is drawn as one strip: the runs of one gray along each half-row merged across its units, and a run the
//! same in the half-rows under it one rectangle as tall as all of them, so a rail or a post running the whole edge
//! is one rectangle. A border is laid out once for a body (`layout`) and drawn the same in every pass on it, so a
//! pass that moves the focus changes none of its pixels. Its shades are drawn only where the pass may add grays (a
//! pass that may be refreshed fast adds none: `ui::Deco`).

use std::cell::RefCell;
use std::rc::Rc;

use game_play::settings::Border;

use crate::abi::Host;
use crate::render::layout::Rect;
use crate::render::take::{Run, PAPER};

/// The share of the body's short side a corner takes at most, in hundredths.
pub const CORNER_PCT: i32 = 6;

/// Cell art baked from a take (`render::take::Art`): its size in cells, and the runs of one gray along each of its
/// half-rows, in quarters from its left (paper left out).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Art {
    pub cols: usize,
    pub rows: usize,
    pub runs: &'static [&'static [Run]],
}

impl Art {
    /// Its size in px at `cell`.
    pub const fn size(&self, cell: i32) -> (i32, i32) {
        (self.cols as i32 * cell, self.rows as i32 * 2 * cell)
    }
}

/// A border's take as the build script bakes it (`build.rs`, from `takes/border-*.txt`): its parts, the mirrors
/// made (`render::take::Take`).
#[derive(Debug)]
pub struct Take {
    pub border: Border,
    pub name: &'static str,
    /// The corners: top left, top right, bottom left, bottom right.
    pub corners: [Art; 4],
    pub top: Art,
    pub bottom: Art,
    pub left: Art,
    pub right: Art,
    pub top_fill: Art,
    pub bottom_fill: Art,
    pub left_fill: Art,
    pub right_fill: Art,
    /// The medallions: top, bottom, left, right.
    pub mids: [Option<Art>; 4],
    /// The block's corner ornament at its four corners, as `corners`.
    pub block_corners: Option<[Art; 4]>,
    /// The paper each of them closes in, when it closes any in (a ring's hollow): cleared to paper before it, so
    /// the frame's rules under it do not show through.
    pub block_hollows: Option<[Art; 4]>,
    /// Whether the band has a shade (a gray a pass that may be refreshed fast holds back).
    pub band_shades: bool,
    /// Whether the block's corner ornament has one.
    pub corner_shades: bool,
}

// The takes the Looks setting offers after None, in its order (the judge's 1, 2 and 3 of the eight): `TAKES`.
include!(concat!(env!("OUT_DIR"), "/border_takes.rs"));

/// The take of a border; None for None.
pub fn take(b: Border) -> Option<&'static Take> {
    TAKES.iter().find(|t| t.border == b)
}

impl Take {
    /// The corner's size in cells: (columns, rows).
    pub const fn corner_cells(&self) -> (i32, i32) {
        (self.corners[0].cols as i32, self.corners[0].rows as i32)
    }

    /// The cell on a body `w` x `h` by the corner's share: the largest whole px with the corner at most
    /// `CORNER_PCT` of the short side each way, 2 at least (`lay_out` may take a larger one).
    pub fn base_cell(&self, w: i32, h: i32) -> i32 {
        let (cw, ch) = self.corner_cells();
        (CORNER_PCT * w.min(h).max(0) / 100 / cw.max(2 * ch).max(1)).max(2)
    }

    /// The band's thickness at `cell`: (at the sides, at the top and the foot).
    pub const fn band_at(&self, cell: i32) -> (i32, i32) {
        let (cw, ch) = self.corner_cells();
        (cw * cell, ch * 2 * cell)
    }

    /// How far in from the body's edges the border reaches at `cell`: its band, or a medallion that stands further
    /// in.
    pub fn inset_at(&self, cell: i32) -> (i32, i32) {
        let (mut x, mut y) = self.band_at(cell);
        for (k, m) in self.mids.iter().enumerate() {
            if let Some(a) = m {
                let (mw, mh) = a.size(cell);
                if k < 2 {
                    y = y.max(mh);
                } else {
                    x = x.max(mw);
                }
            }
        }
        (x, y)
    }

    /// The border laid out on a body `w` x `h`: at the cell by the corner's share (`base_cell`), or, where its
    /// rectangles would be more than `BAND_MAX` (a window about three times longer one way than the other, with
    /// more units along its long edges than any screen has), at the least larger cell that keeps to it.
    pub fn lay_out(&self, w: i32, h: i32) -> Layout {
        let base = self.base_cell(w, h);
        let mut cell = base;
        let mut fills = fills_at(self, w, h, cell);
        // (the rectangles go about as the cell goes down: a first guess, then a cell at a time)
        if fills.len() > BAND_MAX {
            cell = (base * fills.len() as i32 / BAND_MAX as i32).max(base + 1);
            fills = fills_at(self, w, h, cell);
            while fills.len() <= BAND_MAX && cell > base + 1 {
                let fewer = fills_at(self, w, h, cell - 1);
                if fewer.len() > BAND_MAX {
                    break;
                }
                (cell, fills) = (cell - 1, fewer);
            }
            while fills.len() > BAND_MAX && cell < 8 * base {
                cell += 1;
                fills = fills_at(self, w, h, cell);
            }
        }
        Layout { cell, band: self.band_at(cell), inset: self.inset_at(cell), fills }
    }
}

/// The most rectangles a border's band takes on a body: with the busiest menu pass besides (about 800 commands, its
/// wallpaper's among them) a pass keeps under the 2,500 the simulator allows a call (DESIGN.md 2.6), far under the
/// kit's 4,096. The screens there are take 950 at most.
pub const BAND_MAX: usize = 1_200;

/// A border laid out on a body (`Take::lay_out`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The cell, px.
    pub cell: i32,
    /// The band's thickness: at the sides, at the top and the foot.
    pub band: (i32, i32),
    /// How far in from the body's edges the border reaches: the band, or a medallion that stands further in.
    pub inset: (i32, i32),
    /// Its rectangles, in drawing order, ink as 0, its shades with them.
    pub fills: Vec<Fill>,
}

/// The borders laid out lately: each on a body, and its layout.
type Laid = Vec<((Border, i32, i32), Rc<Layout>)>;

/// A border laid out on a body `w` x `h`, kept for the passes after (each menu pass draws the same band on the same
/// body, and asks where it reaches more than once). None for None.
pub fn layout(b: Border, w: i32, h: i32) -> Option<Rc<Layout>> {
    thread_local! {
        static LAID: RefCell<Laid> = const { RefCell::new(Vec::new()) };
    }
    let t = take(b)?;
    LAID.with(|laid| {
        let mut laid = laid.borrow_mut();
        if let Some((_, l)) = laid.iter().find(|(k, _)| *k == (b, w, h)) {
            return Some(l.clone());
        }
        let l = Rc::new(t.lay_out(w, h));
        // (the last few bodies: a resize, a turn of the device, another border chosen)
        if laid.len() >= 4 {
            laid.remove(0);
        }
        laid.push(((b, w, h), l.clone()));
        Some(l)
    })
}

/// One rectangle of a border: where, and its gray (0 ink, a shade, or `PAPER` for a medallion's cleared box).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fill {
    pub r: Rect,
    pub gray: u8,
}

/// What a part of an edge holds: a unit of the edge's art, or one column (or row) of its fill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Piece {
    Unit,
    Fill,
}

/// How an edge between two corners falls into pieces, along it from `from` to `to` (px): the fill's share before
/// the whole units, the units (each `unit` px long), the fill's share after; each piece as (start, end, what), the
/// fill's last piece on each side cut where its share ends.
pub fn pieces(from: i32, to: i32, unit: i32, cell: i32) -> Vec<(i32, i32, Piece)> {
    let avail = to - from;
    if avail <= 0 || unit <= 0 || cell <= 0 {
        return Vec::new();
    }
    let n = avail / unit;
    let before = (avail - n * unit) / 2;
    let mut out = Vec::with_capacity(n as usize + 2 * (before / cell) as usize + 4);
    let fill = |out: &mut Vec<(i32, i32, Piece)>, a: i32, b: i32| {
        let mut x = a;
        while x < b {
            out.push((x, (x + cell).min(b), Piece::Fill));
            x += cell;
        }
    };
    fill(&mut out, from, from + before);
    for k in 0..n {
        let x = from + before + k * unit;
        out.push((x, x + unit, Piece::Unit));
    }
    fill(&mut out, from + before + n * unit, to);
    out
}

/// The px a quarter's left edge stands at in cells `c` wide, `q` quarters from the art's left.
const fn quarter_x(q: u8, c: i32) -> i32 {
    (q as i32 / 2) * c + (q as i32 % 2) * (c / 2)
}

/// A drawing laid half-row by half-row, in order down, into rectangles: the runs of one gray along each half-row,
/// and a run the same in the touching half-rows under it one rectangle as tall as all of them.
struct Strip<'a> {
    out: &'a mut Vec<Fill>,
    /// The half-row being laid: its runs (x0, x1, gray), paper left out.
    row: Vec<(i32, i32, u8)>,
    /// The rectangles still open, as runs with the top they started at; and the next half-row's.
    open: Vec<(i32, i32, u8, i32)>,
    next: Vec<(i32, i32, u8, i32)>,
    /// Where the last half-row ended.
    last_y1: i32,
}

impl<'a> Strip<'a> {
    fn new(out: &'a mut Vec<Fill>) -> Strip<'a> {
        Strip { out, row: Vec::with_capacity(64), open: Vec::new(), next: Vec::new(), last_y1: i32::MIN }
    }

    /// A run on the half-row being laid, merged with the one before when it goes on in the same gray.
    fn run(&mut self, x0: i32, x1: i32, g: u8) {
        if x1 <= x0 {
            return;
        }
        match self.row.last_mut() {
            Some(last) if last.2 == g && last.1 == x0 => last.1 = x1,
            _ => self.row.push((x0, x1, g)),
        }
    }

    /// Art's half-row `hr` on the half-row being laid, its left at `x`, `c` its cell, cut to [lo, hi).
    fn art(&mut self, art: &Art, hr: usize, x: i32, c: i32, lo: i32, hi: i32) {
        for &(q0, q1, g) in art.runs[hr] {
            self.run((x + quarter_x(q0, c)).max(lo), (x + quarter_x(q1, c)).min(hi), g);
        }
    }

    /// The rectangle of a run open from `top`, closed at `y1`.
    fn close(out: &mut Vec<Fill>, o: (i32, i32, u8, i32), y1: i32) {
        out.push(Fill { r: Rect::new(o.0, o.3, o.1 - o.0, y1 - o.3), gray: o.2 });
    }

    /// Ends the half-row laid, from `y0` to `y1`: a run the same as one open just above it goes on down; the open
    /// ones it does not go on are closed.
    fn end_row(&mut self, y0: i32, y1: i32) {
        if y1 <= y0 {
            self.row.clear();
            return;
        }
        let touching = y0 == self.last_y1;
        if !touching {
            for o in self.open.drain(..) {
                Strip::close(self.out, o, self.last_y1);
            }
        }
        self.next.clear();
        let (mut i, mut k) = (0, 0);
        while i < self.open.len() || k < self.row.len() {
            let o = self.open.get(i).copied();
            let r = self.row.get(k).copied();
            match (o, r) {
                (Some(o), Some(r)) if (o.0, o.1, o.2) == r => {
                    self.next.push(o);
                    (i, k) = (i + 1, k + 1);
                }
                (Some(o), Some(r)) if (o.0, o.1, o.2) < r => {
                    Strip::close(self.out, o, self.last_y1);
                    i += 1;
                }
                (Some(o), None) => {
                    Strip::close(self.out, o, self.last_y1);
                    i += 1;
                }
                (_, Some(r)) => {
                    self.next.push((r.0, r.1, r.2, y0));
                    k += 1;
                }
                (None, None) => break,
            }
        }
        core::mem::swap(&mut self.open, &mut self.next);
        self.row.clear();
        self.last_y1 = y1;
    }

    /// Closes what is open.
    fn finish(mut self) {
        for o in self.open.drain(..) {
            Strip::close(self.out, o, self.last_y1);
        }
    }
}

/// The rectangles of one piece of art at (x, y), `c` its cell.
fn art_fills(art: &Art, x: i32, y: i32, c: i32, out: &mut Vec<Fill>) {
    let mut s = Strip::new(out);
    for hr in 0..2 * art.rows {
        s.art(art, hr, x, c, i32::MIN, i32::MAX);
        let y0 = y + hr as i32 * c;
        s.end_row(y0, y0 + c);
    }
    s.finish();
}

/// The rectangles of a border around a body `w` x `h` at `c`, in the order they are drawn: the corners, the top
/// and the foot, the sides, then each medallion (its box cleared to paper, then its art). Ink is 0.
pub fn fills_at(t: &Take, w: i32, h: i32, c: i32) -> Vec<Fill> {
    let (tx, ty) = t.band_at(c);
    let mut out = Vec::with_capacity(1_024);
    for (k, x, y) in [(0, 0, 0), (1, w - tx, 0), (2, 0, h - ty), (3, w - tx, h - ty)] {
        art_fills(&t.corners[k], x, y, c, &mut out);
    }
    // The top and the foot: each half-row's runs across every piece, left to right.
    for (unit, fill, y) in [(&t.top, &t.top_fill, 0), (&t.bottom, &t.bottom_fill, h - ty)] {
        let parts = pieces(tx, w - tx, unit.cols as i32 * c, c);
        let mut s = Strip::new(&mut out);
        for hr in 0..2 * unit.rows {
            for &(a, b, what) in &parts {
                s.art(if what == Piece::Unit { unit } else { fill }, hr, a, c, a, b);
            }
            let y0 = y + hr as i32 * c;
            s.end_row(y0, y0 + c);
        }
        s.finish();
    }
    // The sides: each piece's half-rows down the edge, cut where the piece ends.
    for (unit, fill, x) in [(&t.left, &t.left_fill, 0), (&t.right, &t.right_fill, w - tx)] {
        let parts = pieces(ty, h - ty, unit.rows as i32 * 2 * c, 2 * c);
        let mut s = Strip::new(&mut out);
        for &(a, b, what) in &parts {
            let art = if what == Piece::Unit { unit } else { fill };
            for hr in 0..2 * art.rows {
                let y0 = a + hr as i32 * c;
                if y0 >= b {
                    break;
                }
                s.art(art, hr, x, c, i32::MIN, i32::MAX);
                s.end_row(y0, (y0 + c).min(b));
            }
        }
        s.finish();
    }
    // The medallions, each over its box cleared to paper.
    for (k, m) in t.mids.iter().enumerate() {
        let Some(art) = m else { continue };
        let (mw, mh) = art.size(c);
        let (x, y) = match k {
            0 => ((w - mw).div_euclid(2), 0),
            1 => ((w - mw).div_euclid(2), h - mh),
            2 => (0, (h - mh).div_euclid(2)),
            _ => (w - mw, (h - mh).div_euclid(2)),
        };
        out.push(Fill { r: Rect::new(x, y, mw, mh), gray: PAPER });
        art_fills(art, x, y, c, &mut out);
    }
    out
}

/// Whether a rectangle is drawn: its shades only with `shades` (a pass at full depth, `ui::Deco`).
const fn drawn(f: &Fill, shades: bool) -> bool {
    shades || f.gray == 0 || f.gray == PAPER
}

/// Draws a border laid out on the body, ink in `ink` and its medallions' boxes in `paper`, its shades only with
/// `shades`; returns how many rectangles it drew.
pub fn draw(host: &mut dyn Host, l: &Layout, shades: bool, ink: i32, paper: i32) -> usize {
    let mut n = 0;
    for f in l.fills.iter().filter(|f| drawn(f, shades)) {
        let g = match f.gray {
            PAPER => paper,
            0 => ink,
            g => g as i32,
        };
        host.fill_rect(f.r.x, f.r.y, f.r.w, f.r.h, g);
        n += 1;
    }
    n
}

/// The cell of the block's corner ornament: the border's (`c`), held so its third outside the frame reaches no
/// further than `reach` (the frame's own ornaments' reach).
pub fn corner_cell(t: &Take, c: i32, reach: i32) -> i32 {
    match &t.block_corners {
        Some(a) => {
            let (cols, rows) = (a[0].cols as i32, 2 * a[0].rows as i32);
            let most = cols.max(rows).max(1);
            // (a third of the ornament, cols * c / 3, stands outside)
            c.min((3 * reach + 2) / most).max(1)
        }
        None => c,
    }
}

/// The rectangles of the block's corner ornaments on the frame `r`, `cell` their cell (`corner_cell`): mirrored to
/// the four corners, a third of each outside the frame; each after the paper it closes in (`PAPER`). Ink is 0.
pub fn corner_fills(t: &Take, r: Rect, cell: i32) -> Vec<Fill> {
    let mut out = Vec::new();
    let Some(arts) = &t.block_corners else { return out };
    let (bw, bh) = arts[0].size(cell);
    let (ox, oy) = (bw / 3, bh / 3);
    let (left, right) = (r.x - ox, r.right() - bw + ox);
    let (top, foot) = (r.y - oy, r.bottom() - bh + oy);
    for (k, x, y) in [(0, left, top), (1, right, top), (2, left, foot), (3, right, foot)] {
        if let Some(hollows) = &t.block_hollows {
            let from = out.len();
            art_fills(&hollows[k], x, y, cell, &mut out);
            for f in &mut out[from..] {
                f.gray = PAPER;
            }
        }
        art_fills(&arts[k], x, y, cell, &mut out);
    }
    out
}

/// Draws the block's corner ornaments on the frame `r`, ink in `ink`, the paper they close in in `paper` (a ring
/// caps the rules' joint, its hollow clear), their shades only with `shades`; returns how many rectangles it drew.
/// The frame's rules show through the paper around an ornament, and run on into it.
pub fn draw_corners(host: &mut dyn Host, t: &Take, r: Rect, cell: i32, shades: bool, ink: i32, paper: i32) -> usize {
    let mut n = 0;
    for f in corner_fills(t, r, cell).iter().filter(|f| drawn(f, shades)) {
        let g = match f.gray {
            PAPER => paper,
            0 => ink,
            g => g as i32,
        };
        host.fill_rect(f.r.x, f.r.y, f.r.w, f.r.h, g);
        n += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::take::{self, flip_x, flip_y, mirror_char_x, mirror_char_y, quarters, KNOWN};

    /// The takes as written, with the border each is.
    const TEXTS: [(Border, &str); 3] = [
        (Border::Verja, include_str!("../takes/border-verja.txt")),
        (Border::Catedral, include_str!("../takes/border-catedral.txt")),
        (Border::Traceria, include_str!("../takes/border-traceria.txt")),
    ];

    /// Each take, parsed from its text and baked by the build script.
    fn all() -> Vec<(Border, take::Take, &'static Take)> {
        TEXTS
            .iter()
            .map(|&(b, text)| {
                let parsed = take::Take::parse(text).unwrap_or_else(|p| panic!("{b:?}: {p:?}"));
                (b, parsed, take(b).unwrap_or_else(|| panic!("{b:?} is not baked")))
            })
            .collect()
    }

    /// The bodies of DESIGN.md 8.4, the largest square and the widest there are, and odd ones.
    const SIZES: [(i32, i32); 12] = [
        (1920, 2560),
        (1860, 2480),
        (1404, 1872),
        (2480, 1860),
        (1200, 900),
        (2560, 2560),
        (2560, 1440),
        (1201, 901),
        (1999, 1333),
        (777, 1111),
        (1441, 2561),
        (640, 480),
    ];

    /// The three takes parse with no problem, and the app's are them exactly: every part's runs as the parser makes
    /// them from the text, the mirrors made, the shades known.
    #[test]
    fn the_baked_takes_are_the_takes_exactly() {
        let same = |what: &str, b: &Art, p: &take::Art| {
            assert_eq!((b.cols, b.rows), (p.cols, p.rows), "{what}");
            let runs: Vec<Vec<Run>> = b.runs.iter().map(|r| r.to_vec()).collect();
            assert_eq!(runs, p.runs, "{what}");
        };
        for (b, p, t) in all() {
            assert_eq!(t.name, p.name, "{b:?}");
            for k in 0..4 {
                same(&format!("{b:?} corner {k}"), &t.corners[k], &p.corners[k]);
            }
            for (what, x, y) in [
                ("top", &t.top, &p.top),
                ("bottom", &t.bottom, &p.bottom),
                ("left", &t.left, &p.left),
                ("right", &t.right, &p.right),
                ("top fill", &t.top_fill, &p.top_fill),
                ("bottom fill", &t.bottom_fill, &p.bottom_fill),
                ("left fill", &t.left_fill, &p.left_fill),
                ("right fill", &t.right_fill, &p.right_fill),
            ] {
                same(&format!("{b:?} {what}"), x, y);
            }
            for k in 0..4 {
                assert_eq!(t.mids[k].is_some(), p.mids[k].is_some(), "{b:?} medallion {k}");
                if let (Some(x), Some(y)) = (&t.mids[k], &p.mids[k]) {
                    same(&format!("{b:?} medallion {k}"), x, y);
                }
            }
            let (x, y) = (t.block_corners.as_ref().expect("a block corner"), p.block_corners.as_ref().expect("parsed"));
            for k in 0..4 {
                same(&format!("{b:?} block corner {k}"), &x[k], &y[k]);
            }
            assert_eq!(t.block_hollows.is_some(), p.block_hollows.is_some(), "{b:?} block hollows");
            if let (Some(x), Some(y)) = (&t.block_hollows, &p.block_hollows) {
                for k in 0..4 {
                    same(&format!("{b:?} block hollow {k}"), &x[k], &y[k]);
                }
            }
            assert_eq!((t.band_shades, t.corner_shades), (p.band_has_shades(), p.corners_have_shades()), "{b:?}");
            let (cw, ch) = t.corner_cells();
            assert_eq!((t.top.rows, t.left.cols), (ch as usize, cw as usize), "{b:?}");
            assert_eq!((t.top_fill.cols, t.left_fill.rows), (1, 1), "{b:?}");
        }
        let names: Vec<&str> = TAKES.iter().map(|t| t.name).collect();
        assert_eq!(names, ["Verja", "Catedral", "Tracería"]);
        assert!(take(Border::None).is_none());
        // (Catedral alone has shades: its glass and its columns)
        let shaded: Vec<bool> = TAKES.iter().map(|t| t.band_shades || t.corner_shades).collect();
        assert_eq!(shaded, [false, true, false]);
    }

    /// The format's problems are found and named, as the takes' renderer names them.
    #[test]
    fn a_take_with_problems_says_what_they_are() {
        let ok = "N\nidea\n---\n[corner]\n██\n▀▀\n[top]\n█\n▀\n[left]\n█▄\n";
        assert!(take::Take::parse(ok).is_ok());
        let cases = [
            ("N\nidea\n[corner]\n█\n", "no --- line"),
            ("N\ni\n---\n[top]\n█\n[left]\n█\n", "[corner] is missing"),
            ("N\ni\n---\n[corner]\n█a\n[top]\n█\n[left]\n██\n", "unknown characters"),
            ("N\ni\n---\n[corner]\n██\n██\n[top]\n█\n[left]\n██\n", "[top] has 1 rows, [corner] 2"),
            ("N\ni\n---\n[corner]\n██\n[top]\n█\n[left]\n█\n", "[left] is 1 columns wide, [corner] 2"),
            ("N\ni\n---\n[corner]\n██\n[top]\n█\n[left]\n██\n[top-fill]\n██\n", "[top-fill] must be"),
            ("N\ni\n---\n[corner]\n██\n[top]\n█\n[left]\n██\n[left-fill]\n█\n", "[left-fill] must be"),
            ("N\ni\n---\n[corner]\n██\n[top]\n█\n[left]\n██\n[bottom]\n█\n█\n", "[bottom] rows 2, want 1"),
        ];
        for (text, want) in cases {
            let err = take::Take::parse(text).expect_err(want);
            assert!(err.iter().any(|e| e.contains(want)), "{want}: {err:?}");
        }
        let wide = format!("N\ni\n---\n[corner]\n██\n[top]\n{}\n[left]\n██\n", "█".repeat(take::COLS_MAX + 1));
        assert!(take::Take::parse(&wide).expect_err("too wide").iter().any(|e| e.contains("wider than")));
        // (comments, empty lines at a section's ends, and a row of spaces, kept as a white row)
        let t =
            take::Take::parse("N\ni\n---\n# a note\n[corner]\n\n██\n  \n\n[top]\n█\n \n[left]\n█▌\n").expect("parses");
        assert_eq!((t.corners[0].cols, t.corners[0].rows), (2, 2));
        assert_eq!(t.corners[0].at(0, 1), [PAPER; 4]);
    }

    /// Mirroring every block character in quarters is mirroring its shape: the format's character mirrors and the
    /// quarters' agree, twice is the character back, and a row of every character mirrors as its characters do.
    #[test]
    fn every_block_character_mirrors() {
        for c in KNOWN.chars() {
            assert_eq!(quarters(mirror_char_x(c)), flip_x(quarters(c)), "{c:?} left to right");
            assert_eq!(quarters(mirror_char_y(c)), flip_y(quarters(c)), "{c:?} top to bottom");
            assert_eq!(mirror_char_x(mirror_char_x(c)), c);
            assert_eq!(mirror_char_y(mirror_char_y(c)), c);
        }
        // (the halves and quarters land where they should)
        let landed = (mirror_char_x('▌'), mirror_char_y('▀'), mirror_char_x('▘'), mirror_char_y('▘'));
        assert_eq!(landed, ('▐', '▄', '▝', '▖'));
        let rows = ["█▀▄▌▐▓▒░▖▗▘▝ .X", "▘▝▖▗░ ▄▀▐▌██.X▒"];
        let art = take::Art::from_rows(&rows);
        let by_chars_x: Vec<String> = rows.iter().map(|r| r.chars().rev().map(mirror_char_x).collect()).collect();
        let by_chars_y: Vec<String> = rows.iter().rev().map(|r| r.chars().map(mirror_char_y).collect()).collect();
        assert_eq!(art.mirror_x(), take::Art::from_rows(&by_chars_x));
        assert_eq!(art.mirror_y(), take::Art::from_rows(&by_chars_y));
        assert_eq!(art.mirror_x().mirror_x(), art);
        assert_eq!(art.mirror_y().mirror_y(), art);
        // (each take's three other corners, and its block corner's and their hollows, are the first's mirrors)
        for (b, p, _) in all() {
            let block = [p.block_corners.as_ref(), p.block_hollows.as_ref()];
            for c in [&p.corners].into_iter().chain(block.into_iter().flatten()) {
                assert_eq!(c[1].mirror_x(), c[0], "{b:?}");
                assert_eq!(c[2].mirror_y(), c[0], "{b:?}");
                assert_eq!(c[3].mirror_x().mirror_y(), c[0], "{b:?}");
            }
        }
    }

    /// Pixels: 255 paper, else the gray drawn last.
    struct Canvas {
        w: i32,
        h: i32,
        px: Vec<u8>,
    }

    impl Canvas {
        fn new(w: i32, h: i32) -> Canvas {
            Canvas { w, h, px: vec![PAPER; (w * h) as usize] }
        }
        fn fill(&mut self, r: Rect, g: u8) {
            let (x0, y0) = (r.x.max(0), r.y.max(0));
            let (x1, y1) = (r.right().min(self.w), r.bottom().min(self.h));
            for y in y0..y1 {
                self.px[(y * self.w + x0) as usize..(y * self.w + x1.max(x0)) as usize].fill(g);
            }
        }
        /// Cell art at (x, y), quarter by quarter (paper not drawn), cut to `clip`: the takes' renderer's way.
        fn art(&mut self, a: &take::Art, x: i32, y: i32, c: i32, clip: Rect, shades: bool) {
            let hw = c / 2;
            for r in 0..a.rows {
                for k in 0..a.cols {
                    let q = a.at(k, r);
                    let (cx, cy) = (x + k as i32 * c, y + r as i32 * 2 * c);
                    for (i, (qx, qy, qw)) in
                        [(0, 0, hw), (hw, 0, c - hw), (0, c, hw), (hw, c, c - hw)].into_iter().enumerate()
                    {
                        let g = q[i];
                        if g == PAPER || (!shades && g != 0) {
                            continue;
                        }
                        let part = Rect::new(cx + qx, cy + qy, qw, c);
                        let (x0, y0) = (part.x.max(clip.x), part.y.max(clip.y));
                        let (x1, y1) = (part.right().min(clip.right()), part.bottom().min(clip.bottom()));
                        if x1 > x0 && y1 > y0 {
                            self.fill(Rect::new(x0, y0, x1 - x0, y1 - y0), g);
                        }
                    }
                }
            }
        }
    }

    /// The border cell by cell from the parsed take, quarter by quarter as the takes' renderer (`borders.py`, the
    /// judge's slideshow) draws cells: the corners, the top and the foot (the fill's columns, the units, the fill's
    /// columns), the sides likewise, then each medallion over its box of paper. Each piece is cut to its share, as
    /// the app cuts it and the renderer does not: the renderer cuts a fill only at the band's ends, so the last
    /// column of a leading fill runs on under the first unit, where the unit's paper would show it. The same pixels
    /// while a take's fill matches the edge of its unit, as the three do; a take whose fill does not would look
    /// otherwise in the slideshow than in the app, and this would not tell.
    fn by_cells(t: &take::Take, w: i32, h: i32, c: i32, shades: bool) -> Canvas {
        let mut cv = Canvas::new(w, h);
        let (cw, ch) = (t.corners[0].cols as i32, t.corners[0].rows as i32);
        let (tx, ty) = (cw * c, ch * 2 * c);
        let all = Rect::new(0, 0, w, h);
        for (k, x, y) in [(0, 0, 0), (1, w - tx, 0), (2, 0, h - ty), (3, w - tx, h - ty)] {
            cv.art(&t.corners[k], x, y, c, all, shades);
        }
        for (unit, fill, y) in [(&t.top, &t.top_fill, 0), (&t.bottom, &t.bottom_fill, h - ty)] {
            for (a, b, what) in pieces(tx, w - tx, unit.cols as i32 * c, c) {
                let art = if what == Piece::Unit { unit } else { fill };
                cv.art(art, a, y, c, Rect::new(a, y, b - a, ty), shades);
            }
        }
        for (unit, fill, x) in [(&t.left, &t.left_fill, 0), (&t.right, &t.right_fill, w - tx)] {
            for (a, b, what) in pieces(ty, h - ty, unit.rows as i32 * 2 * c, 2 * c) {
                let art = if what == Piece::Unit { unit } else { fill };
                cv.art(art, x, a, c, Rect::new(x, a, tx, b - a), shades);
            }
        }
        for (k, m) in t.mids.iter().enumerate() {
            let Some(art) = m else { continue };
            let (mw, mh) = (art.cols as i32 * c, art.rows as i32 * 2 * c);
            let (x, y) = match k {
                0 => ((w - mw).div_euclid(2), 0),
                1 => ((w - mw).div_euclid(2), h - mh),
                2 => (0, (h - mh).div_euclid(2)),
                _ => (w - mw, (h - mh).div_euclid(2)),
            };
            cv.fill(Rect::new(x, y, mw, mh), PAPER);
            cv.art(art, x, y, c, all, shades);
        }
        cv
    }

    /// The drawing is the takes' cells exactly, at every size, odd ones too, with its shades and without: the
    /// strips' merged rectangles cover what the cells cover, pixel for pixel, inside the band alone.
    #[test]
    fn the_band_is_the_takes_cells_exactly() {
        for (b, p, t) in all() {
            for (w, h) in SIZES {
                let l = t.lay_out(w, h);
                assert_eq!(l.cell, t.base_cell(w, h), "{b:?} {w}x{h}: the cell by the corner's share");
                for shades in [true, false] {
                    let want = by_cells(&p, w, h, l.cell, shades);
                    let mut got = Canvas::new(w, h);
                    let (ix, iy) = l.inset;
                    let inner = Rect::new(ix, iy, w - 2 * ix, h - 2 * iy);
                    for f in l.fills.iter().copied().filter(|f| drawn(f, shades)) {
                        assert!(!f.r.is_empty(), "{b:?} {w}x{h}: an empty {f:?}");
                        assert!(Rect::new(0, 0, w, h).holds(&f.r), "{b:?} {w}x{h}: {f:?} outside the body");
                        assert!(!f.r.overlaps(&inner), "{b:?} {w}x{h}: {f:?} inside the band");
                        got.fill(f.r, f.gray);
                    }
                    if let Some(k) = (0..want.px.len()).find(|&k| want.px[k] != got.px[k]) {
                        let (x, y) = (k as i32 % w, k as i32 / w);
                        let (g, c) = (got.px[k], want.px[k]);
                        panic!("{b:?} {w}x{h} shades {shades}: at ({x}, {y}) {g} where the cells say {c}");
                    }
                }
            }
        }
    }

    /// An edge falls into pieces that tile it from corner to corner with no gap and no overlap, at any length: whole
    /// units, and a fill's columns at both ends (one share at most a cell more than the other), each a cell at most.
    /// And a border's rectangles overlap nowhere but under its medallions, whose boxes are cleared first.
    #[test]
    fn edges_tile_with_no_gap_and_no_overlap() {
        for unit in [3, 10, 48 * 5, 70 * 7] {
            for cell in [2, 5, 7] {
                for len in [0, 1, 2, cell, unit - 1, unit, unit + 1, 2 * unit + 3, 1000, 1001, 2399, 2400] {
                    let parts = pieces(100, 100 + len, unit, cell);
                    let mut x = 100;
                    for &(a, b, what) in &parts {
                        assert_eq!(a, x, "unit {unit} cell {cell} length {len}: a gap or an overlap at {x}");
                        assert!(b > a);
                        match what {
                            Piece::Unit => assert_eq!(b - a, unit),
                            Piece::Fill => assert!(b - a <= cell),
                        }
                        x = b;
                    }
                    assert_eq!(x, 100 + len.max(0), "unit {unit} cell {cell} length {len}: the edge is covered");
                    // (the units in a row from the end of the fill's first share, half of what they leave, the
                    // rest after them: no piece across either end of the row)
                    let units = len.max(0) / unit;
                    let from = 100 + (len.max(0) - units * unit) / 2;
                    let starts: Vec<i32> = parts.iter().filter(|p| p.2 == Piece::Unit).map(|p| p.0).collect();
                    assert_eq!(starts, (0..units).map(|k| from + k * unit).collect::<Vec<_>>());
                    for edge in [from, from + units * unit] {
                        assert!(parts.iter().all(|p| p.1 <= edge || p.0 >= edge), "a piece across {edge}");
                    }
                }
            }
        }
        for (b, _, t) in all() {
            for (w, h) in SIZES {
                let all = t.lay_out(w, h).fills;
                let boxes: Vec<Rect> = all.iter().filter(|f| f.gray == PAPER).map(|f| f.r).collect();
                let mut seen = vec![0u8; (w * h) as usize];
                for f in all.iter().filter(|f| f.gray != PAPER) {
                    let under = boxes.iter().any(|m| m.holds(&f.r));
                    for y in f.r.y..f.r.bottom() {
                        for x in f.r.x..f.r.right() {
                            let k = (y * w + x) as usize;
                            let in_box = under || boxes.iter().any(|m| m.contains(x, y));
                            assert!(seen[k] == 0 || in_box, "{b:?} {w}x{h}: ({x}, {y}) drawn twice");
                            seen[k] = 1;
                        }
                    }
                }
            }
        }
    }

    /// A border is a few hundred rectangles on the screens there are, and never more than `BAND_MAX` on any body
    /// from 400 to 2560 px each way: on a window about three times longer one way than the other (more units along
    /// its long edges than any screen has), a larger cell, the least that keeps to it.
    #[test]
    fn a_border_keeps_to_its_share_of_a_pass_on_any_body() {
        let mut worst = (0, String::new());
        let mut bodies: Vec<(i32, i32)> = SIZES.to_vec();
        for w in (400..=2560).step_by(180) {
            for h in (400..=2560).step_by(180) {
                bodies.push((w, h));
            }
        }
        // (the bodies where the cell by the corner's share would draw the most: a wide short window, a tall one)
        bodies.extend([(2480, 860), (2560, 640), (2560, 600), (740, 2540), (2560, 400), (400, 2560)]);
        for (b, _, t) in all() {
            for &(w, h) in &bodies {
                let l = t.lay_out(w, h);
                let n = l.fills.len();
                assert!(n <= BAND_MAX, "{b:?} {w}x{h}: {n}");
                // (the cell grows only where the base one would be more, and then by the least that keeps to it)
                if l.cell > t.base_cell(w, h) {
                    assert!(fills_at(t, w, h, l.cell - 1).len() > BAND_MAX, "{b:?} {w}x{h}: cell {}", l.cell);
                    assert!(w >= 2 * h || h >= 2 * w, "{b:?} {w}x{h}: cell {} for {}", l.cell, t.base_cell(w, h));
                }
                worst = worst.max((n, format!("{b:?} {w}x{h} cell {} of {}", l.cell, t.base_cell(w, h))));
            }
            // (the screens there are, and the largest: the corner's share, a few hundred)
            for (w, h) in
                [(1920, 2560), (1860, 2480), (1404, 1872), (2480, 1860), (1200, 900), (2560, 2560), (2560, 1440)]
            {
                let l = t.lay_out(w, h);
                assert_eq!(l.cell, t.base_cell(w, h), "{b:?} {w}x{h}");
                assert!(l.fills.len() < 950, "{b:?} {w}x{h}: {}", l.fills.len());
            }
        }
        println!("the busiest border: {} rectangles ({})", worst.0, worst.1);
    }

    /// A block corner ornament that closes paper in, Tracería's ring, clears it before its ink: the frame's rules
    /// under it do not show through its hollow, and the ring caps their joint. Verja's and Catedral's bosses close
    /// none in, and the rules show through the paper around them as before.
    #[test]
    fn a_ring_s_hollow_is_cleared_over_the_frame() {
        for (b, p, t) in all() {
            let ring = &p.block_corners.as_ref().expect("a block corner")[0];
            assert_eq!(ring.enclosed().has_ink(), b == Border::Traceria, "{b:?}");
            assert_eq!(t.block_hollows.is_some(), b == Border::Traceria, "{b:?}");
        }
        let (_, p, t) = all().into_iter().find(|(b, ..)| *b == Border::Traceria).expect("Tracería");
        let ring = &p.block_corners.as_ref().expect("its ring")[0];
        // (its middle row's four cells, and the halves over and under the middle two)
        assert_eq!(ring.enclosed(), take::Art::from_rows(&["  ▄▄  ", " ████ ", "  ▀▀  "]));
        for (w, h) in SIZES {
            // (at the cell the menus draw it at, `ui::Deco::corners`)
            let u = crate::render::ornaments::frame_unit(w, h);
            let cell = corner_cell(t, t.base_cell(w, h), crate::render::ornaments::frame_outer(u));
            let r = Rect::new(w / 4, h / 4, w / 2, h / 2);
            let fills = corner_fills(t, r, cell);
            // (the frame's two rules under the ornaments, as `ornaments::frame_with` draws them, then the corners)
            let mut cv = Canvas::new(w, h);
            for (inset, th) in [(0, 2 * u), (4 * u, u)] {
                let o = Rect::new(r.x + inset, r.y + inset, r.w - 2 * inset, r.h - 2 * inset);
                for side in [
                    Rect::new(o.x, o.y, o.w, th),
                    Rect::new(o.x, o.bottom() - th, o.w, th),
                    Rect::new(o.x, o.y, th, o.h),
                    Rect::new(o.right() - th, o.y, th, o.h),
                ] {
                    cv.fill(side, 0);
                }
            }
            for f in &fills {
                cv.fill(f.r, f.gray);
            }
            // (each corner's hollow, whole: 12 cells' worth of quarters, all paper)
            let hollows: Vec<Rect> = fills.iter().filter(|f| f.gray == PAPER).map(|f| f.r).collect();
            let area: i32 = hollows.iter().map(|r| r.w * r.h).sum();
            assert_eq!(area, 4 * 12 * cell * cell, "{w}x{h} cell {cell}");
            for hr in &hollows {
                for y in hr.y..hr.bottom() {
                    for x in hr.x..hr.right() {
                        assert_eq!(cv.px[(y * w + x) as usize], PAPER, "{w}x{h} cell {cell}: a rule at ({x}, {y})");
                    }
                }
            }
            // (drawn: the hollow in the pass's paper, the ring in its ink)
            let mut host = crate::abi::RecHost::new(w, h);
            let n = draw_corners(&mut host, t, r, cell, true, 0, 250);
            assert_eq!(n, fills.len());
            let grays: Vec<i32> = host
                .commands
                .iter()
                .filter_map(|c| if let crate::abi::Cmd::FillRect { gray, .. } = *c { Some(gray) } else { None })
                .collect();
            assert_eq!(grays.len(), n);
            assert!(grays.iter().all(|&g| g == 0 || g == 250), "{grays:?}");
            assert_eq!(grays.iter().filter(|&&g| g == 250).count(), hollows.len());
        }
    }

    /// The block's corner ornament is mirrored to the four corners of the frame, a third of it outside, and no
    /// further out than the reach it is held to.
    #[test]
    fn block_corners_stand_a_third_outside_the_frame() {
        for (b, _, t) in all() {
            for (w, h) in SIZES {
                let c = t.base_cell(w, h);
                for reach in [6, 20, 30] {
                    let cell = corner_cell(t, c, reach);
                    assert!(cell >= 1 && cell <= c);
                    let r = Rect::new(400, 300, 500, 360);
                    let fills = corner_fills(t, r, cell);
                    assert!(!fills.is_empty());
                    let out = Rect::new(r.x - reach, r.y - reach, r.w + 2 * reach, r.h + 2 * reach);
                    let (mut x0, mut y0) = (i32::MAX, i32::MAX);
                    for f in &fills {
                        assert!(out.holds(&f.r), "{b:?} {w}x{h} reach {reach}: {f:?}");
                        (x0, y0) = (x0.min(f.r.x), y0.min(f.r.y));
                    }
                    // (the four as mirrors: the ink's extent the same at each side)
                    let x1 = fills.iter().map(|f| f.r.right()).max().unwrap_or(0);
                    let y1 = fills.iter().map(|f| f.r.bottom()).max().unwrap_or(0);
                    assert_eq!(r.x - x0, x1 - r.right(), "{b:?} {w}x{h}");
                    assert_eq!(r.y - y0, y1 - r.bottom(), "{b:?} {w}x{h}");
                }
            }
        }
    }
}
