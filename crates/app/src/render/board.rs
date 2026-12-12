//! The board and its pieces (DESIGN.md 8.4): the thick-and-thin frame, the cells in a skin, the ghost, the grid,
//! clearing rows, the countdown mark and the end's curtain. Only axis-aligned `fill_rect` and `outline_rect` in
//! ink or paper, so every pixel is pure black or white under a fast refresh.
//!
//! A skin is at most six rectangles a block, a ghost style at most eight a cell, so a full board of the busiest
//! skin stays far under the host's 4,096 commands (`tests::the_worst_board_is_within_budget`).

use game_core::{Piece, Rot};
use game_play::settings::{GhostStyle, Grid, Skin};

use crate::abi::Host;
use crate::render::layout::{Layout, Rect, FRAME};
use crate::render::ornaments;

/// Ink and paper: black on white, or white on black with "Light on dark".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint {
    pub ink: i32,
    pub paper: i32,
}

impl Paint {
    pub const fn new(invert: bool) -> Paint {
        if invert {
            Paint { ink: 255, paper: 0 }
        } else {
            Paint { ink: 0, paper: 255 }
        }
    }
}

/// A board cell as a shot holds it: 0 empty, 1 to 7 a piece's block (its index + 1), 8 garbage, `GHOST` an empty
/// cell under the ghost.
pub const GHOST: u8 = 16;
pub const GARBAGE: u8 = 8;

/// How a block is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Block {
    Piece,
    Garbage,
    /// The hold piece while hold is used up: an outline whatever the skin.
    Spent,
}

/// The gap around a block: one pixel per 12 of the cell, at least one.
pub const fn block_gap(c: i32) -> i32 {
    let g = c / 12;
    if g < 1 {
        1
    } else {
        g
    }
}

/// One block in a cell of side `c` at (x, y). At most six rectangles.
pub fn block(host: &mut dyn Host, x: i32, y: i32, c: i32, kind: Block, skin: Skin, p: Paint) {
    let g = block_gap(c);
    let s = (c - g).max(1);
    let (bx, by) = (x + g / 2, y + g / 2);
    if s < 6 {
        host.fill_rect(bx, by, s, s, p.ink);
        return;
    }
    let line = (c / 10).max(1);
    if kind == Block::Spent {
        host.outline_rect(bx, by, s, s, line, p.ink);
        return;
    }
    // The frame of the block: filled for Solid, an outline for the rest.
    let solid = skin == Skin::Solid;
    match skin {
        Skin::Solid => host.fill_rect(bx, by, s, s, p.ink),
        Skin::Hollow => host.outline_rect(bx, by, s, s, (c / 8).max(1), p.ink),
        Skin::Dotted | Skin::Calavera => host.outline_rect(bx, by, s, s, line, p.ink),
    }
    if kind == Block::Garbage {
        // (rubble reads as rubble in every skin: a diagonal of three small squares)
        let q = (s / 7).max(1);
        let mark = if solid { p.paper } else { p.ink };
        for k in 1..=3 {
            host.fill_rect(bx + k * s / 4 - q / 2, by + k * s / 4 - q / 2, q, q, mark);
        }
        return;
    }
    match skin {
        Skin::Dotted => {
            let d = (s / 8).max(1);
            for (fx, fy) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
                host.fill_rect(bx + fx * s / 4 - d / 2, by + fy * s / 4 - d / 2, d, d, p.ink);
            }
        }
        Skin::Calavera => {
            // (two eyes and a row of teeth)
            let e = (s / 6).max(1);
            let ey = by + s * 3 / 8 - e / 2;
            host.fill_rect(bx + s * 5 / 16 - e / 2, ey, e, e, p.ink);
            host.fill_rect(bx + s * 11 / 16 - e / 2, ey, e, e, p.ink);
            let t = (s / 12).max(1);
            host.fill_rect(bx + s / 3, by + s * 3 / 4 - t / 2, s / 3, t, p.ink);
        }
        _ => {}
    }
}

/// The ghost on one cell. At most eight rectangles.
pub fn ghost(host: &mut dyn Host, x: i32, y: i32, c: i32, style: GhostStyle, p: Paint) {
    match style {
        GhostStyle::Outline => {
            let inset = 3.min(c / 4);
            host.outline_rect(x + inset, y + inset, c - 2 * inset, c - 2 * inset, 2.min(c / 6).max(1), p.ink);
        }
        GhostStyle::Dots => {
            let d = (c / 10).max(2);
            for (fx, fy) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
                host.fill_rect(x + fx * c / 4 - d / 2, y + fy * c / 4 - d / 2, d, d, p.ink);
            }
        }
        GhostStyle::Corners => {
            let len = (c / 4).max(2);
            let t = (c / 16).max(1);
            let inset = block_gap(c);
            let (x0, y0, x1, y1) = (x + inset, y + inset, x + c - inset, y + c - inset);
            host.fill_rect(x0, y0, len, t, p.ink);
            host.fill_rect(x0, y0, t, len, p.ink);
            host.fill_rect(x1 - len, y0, len, t, p.ink);
            host.fill_rect(x1 - t, y0, t, len, p.ink);
            host.fill_rect(x0, y1 - t, len, t, p.ink);
            host.fill_rect(x0, y1 - len, t, len, p.ink);
            host.fill_rect(x1 - len, y1 - t, len, t, p.ink);
            host.fill_rect(x1 - t, y1 - len, t, len, p.ink);
        }
    }
}

/// The thick-and-thin double rule around the well, with a small lozenge at each corner: static in play.
pub fn frame(host: &mut dyn Host, well: Rect, p: Paint) {
    let thin = Rect::new(well.x - 3, well.y - 3, well.w + 6, well.h + 6);
    host.outline_rect(thin.x, thin.y, thin.w, thin.h, 1, p.ink);
    let thick = Rect::new(well.x - 10, well.y - 10, well.w + 20, well.h + 20);
    host.outline_rect(thick.x, thick.y, thick.w, thick.h, 3, p.ink);
    // (a lozenge: three stacked bars, centred on each corner of the thick rule)
    for (cx, cy) in [
        (thick.x + 1, thick.y + 1),
        (thick.right() - 2, thick.y + 1),
        (thick.x + 1, thick.bottom() - 2),
        (thick.right() - 2, thick.bottom() - 2),
    ] {
        host.fill_rect(cx - 2, cy - 4, 4, 8, p.ink);
        host.fill_rect(cx - 4, cy - 2, 8, 4, p.ink);
    }
    const { assert!(FRAME >= 14) };
}

/// The end of a run, as the curtain's word says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EndWord {
    /// The goal reached.
    Goal,
    TimeUp,
    /// A top out (or a quit).
    Over,
}

/// The board as a pass shows it (the Board zone's content).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardShot {
    pub rows: u8,
    /// Row 0 at the bottom; the visible rows only.
    pub cells: [[u8; 10]; 24],
    /// The visible rows waiting to collapse.
    pub clearing: u32,
    /// The run's countdown is on.
    pub countdown: bool,
    /// The run has ended: the curtain and its word.
    pub end: Option<EndWord>,
}

impl Default for BoardShot {
    fn default() -> BoardShot {
        BoardShot { rows: 22, cells: [[0; 10]; 24], clearing: 0, countdown: false, end: None }
    }
}

/// What a pass draws the board with besides its shot: the looks of the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardLooks {
    pub skin: Skin,
    pub ghost: GhostStyle,
    pub grid: Grid,
}

/// The well: grid, blocks, ghost, clearing rows, the countdown mark and the curtain. The well is paper already
/// (the pass fills the body first).
pub fn well(host: &mut dyn Host, l: &Layout, shot: &BoardShot, looks: &BoardLooks, p: Paint) {
    let c = l.cell;
    let rows = shot.rows.min(24) as i32;
    let at = |x: i32, y: i32| (l.well.x + x * c, l.well.y + (rows - 1 - y) * c);
    if looks.grid == Grid::Lines {
        for k in 1..10 {
            host.fill_rect(l.well.x + k * c, l.well.y, 1, l.well.h, p.ink);
        }
        for k in 1..rows {
            host.fill_rect(l.well.x, l.well.y + k * c, l.well.w, 1, p.ink);
        }
    }
    let dot = (c / 24).max(2);
    for y in 0..rows {
        if shot.clearing & (1 << y) != 0 {
            // (a row about to go: papel picado, ink with a cut-out a cell)
            let (x0, y0) = at(0, y);
            let g = block_gap(c);
            host.fill_rect(x0 + g / 2, y0 + g / 2, l.well.w - g, c - g, p.ink);
            let h = (c / 3).max(1);
            for x in 0..10 {
                let (cx, _) = at(x, y);
                let w = if x % 2 == 0 { c / 3 } else { c / 5 };
                host.fill_rect(cx + (c - w) / 2, y0 + (c - h) / 2, w.max(1), h, p.paper);
            }
            continue;
        }
        for x in 0..10 {
            let v = shot.cells[y as usize][x as usize];
            let (cx, cy) = at(x, y);
            match v {
                0 => {
                    if looks.grid == Grid::Dots {
                        host.fill_rect(cx + (c - dot) / 2, cy + (c - dot) / 2, dot, dot, p.ink);
                    }
                }
                GHOST => ghost(host, cx, cy, c, looks.ghost, p),
                GARBAGE => block(host, cx, cy, c, Block::Garbage, looks.skin, p),
                _ => block(host, cx, cy, c, Block::Piece, looks.skin, p),
            }
        }
    }
    if shot.countdown {
        // (the calavera in the middle of the well while the run counts down)
        let px = (c / 3).max(2);
        let side = 12 * px;
        let (x, y) = (l.well.x + (l.well.w - side) / 2, l.well.y + (l.well.h - side) / 2);
        host.fill_rect(x - px, y - px, side + 2 * px, side + 2 * px, p.paper);
        ornaments::calavera(host, x, y, px, p.ink);
    }
    if shot.end.is_some() {
        curtain(host, l, p);
    }
}

/// The end's papel picado curtain across the top of the well (its word is drawn by the play screen, in kit text,
/// over the band this leaves).
pub fn curtain(host: &mut dyn Host, l: &Layout, p: Paint) {
    let px = (l.cell / 8).max(2);
    let band = curtain_band(l);
    host.fill_rect(band.x, band.y, band.w, band.h, p.paper);
    let mut y = band.y + px;
    for _ in 0..3 {
        y += ornaments::papel_picado(host, band.x, y, band.w, px, p.ink) + px;
    }
    host.fill_rect(band.x, band.bottom() - 2, band.w, 2, p.ink);
}

/// The band of the curtain, and where its word goes: the top third of the well.
pub fn curtain_band(l: &Layout) -> Rect {
    Rect::new(l.well.x, l.well.y, l.well.w, (l.well.h / 3).max(1))
}

/// Where the curtain's word goes: under the flags, inside the band.
pub fn curtain_word(l: &Layout) -> Rect {
    let band = curtain_band(l);
    let px = (l.cell / 8).max(2);
    let flags = 3 * (7 * px + px) + px;
    Rect::new(band.x, band.y + flags, band.w, (band.h - flags - 2).max(0))
}

/// A piece in a box `4 * cell` wide and `2 * cell` high at (x, y), centred, at its spawn rotation.
#[allow(clippy::too_many_arguments)]
pub fn piece(host: &mut dyn Host, pc: Piece, x: i32, y: i32, cell: i32, skin: Skin, kind: Block, p: Paint) {
    let cells = pc.cells(Rot::Spawn);
    let (mut x0, mut x1, mut y0, mut y1) = (i8::MAX, i8::MIN, i8::MAX, i8::MIN);
    for &(cx, cy) in &cells {
        x0 = x0.min(cx);
        x1 = x1.max(cx);
        y0 = y0.min(cy);
        y1 = y1.max(cy);
    }
    let (pw, ph) = ((x1 - x0 + 1) as i32, (y1 - y0 + 1) as i32);
    let ox = x + (4 - pw) * cell / 2;
    let oy = y + (2 - ph) * cell / 2;
    for &(cx, cy) in &cells {
        let bx = ox + (cx - x0) as i32 * cell;
        let by = oy + (y1 - cy) as i32 * cell;
        block(host, bx, by, cell, kind, skin, p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::{Cmd, RecHost};
    use crate::render::layout::{layout, Metrics};

    fn count(f: impl FnOnce(&mut RecHost)) -> usize {
        let mut h = RecHost::new(2000, 2000);
        f(&mut h);
        assert!(h.commands.iter().all(|c| matches!(c, Cmd::FillRect { .. } | Cmd::OutlineRect { .. })));
        h.commands.len()
    }

    #[test]
    fn skins_are_six_rectangles_at_most() {
        let p = Paint::new(false);
        for skin in [Skin::Solid, Skin::Hollow, Skin::Dotted, Skin::Calavera] {
            for kind in [Block::Piece, Block::Garbage, Block::Spent] {
                for c in [8, 30, 76, 101] {
                    let n = count(|h| block(h, 0, 0, c, kind, skin, p));
                    assert!(n <= 6, "{skin:?} {kind:?} {c}: {n}");
                }
            }
        }
        for style in [GhostStyle::Outline, GhostStyle::Dots, GhostStyle::Corners] {
            assert!(count(|h| ghost(h, 0, 0, 96, style, p)) <= 8);
        }
    }

    #[test]
    fn garbage_is_marked_in_every_skin() {
        let p = Paint::new(false);
        for skin in [Skin::Solid, Skin::Hollow, Skin::Dotted, Skin::Calavera] {
            let mut a = RecHost::new(200, 200);
            block(&mut a, 0, 0, 96, Block::Piece, skin, p);
            let mut b = RecHost::new(200, 200);
            block(&mut b, 0, 0, 96, Block::Garbage, skin, p);
            assert_ne!(a.commands, b.commands, "{skin:?}");
        }
    }

    #[test]
    fn blocks_stay_inside_their_cell_and_are_pure() {
        for invert in [false, true] {
            let p = Paint::new(invert);
            for skin in [Skin::Solid, Skin::Hollow, Skin::Dotted, Skin::Calavera] {
                let mut h = RecHost::new(200, 200);
                block(&mut h, 10, 10, 96, Block::Garbage, skin, p);
                block(&mut h, 10, 10, 96, Block::Piece, skin, p);
                ghost(&mut h, 10, 10, 96, GhostStyle::Corners, p);
                for cmd in &h.commands {
                    let (x, y, w, hh, g) = match *cmd {
                        Cmd::FillRect { x, y, w, h, gray } | Cmd::OutlineRect { x, y, w, h, gray, .. } => {
                            (x, y, w, h, gray)
                        }
                        _ => unreachable!(),
                    };
                    assert!(x >= 10 && y >= 10 && x + w <= 106 && y + hh <= 106, "{cmd:?}");
                    assert!(g == 0 || g == 255);
                }
            }
        }
    }

    #[test]
    fn the_worst_board_is_within_budget() {
        let l = layout((1860, 2480), 22, 100, &Metrics::STANDARD);
        let mut shot = BoardShot::default();
        for (y, row) in shot.cells.iter_mut().enumerate().take(22) {
            for (x, v) in row.iter_mut().enumerate() {
                *v = if (x + y) % 5 == 0 { GARBAGE } else { 1 + ((x + y) % 7) as u8 };
            }
        }
        let looks = BoardLooks { skin: Skin::Calavera, ghost: GhostStyle::Corners, grid: Grid::Dots };
        let mut h = RecHost::new(1860, 2480);
        well(&mut h, &l, &shot, &looks, Paint::new(false));
        assert!(h.commands.len() <= 220 * 6, "{}", h.commands.len());
        assert!(h.fuel < 1_500_000, "{}", h.fuel);
    }
}
