//! The board and its pieces (DESIGN.md 8.4): the thick-and-thin frame, the cells in a skin, the ghost, the grid,
//! clearing rows, the countdown's marigold and the end's curtain. Only axis-aligned `fill_rect` and `outline_rect` in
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
    /// A piece's block: the piece's index (`Piece as u8`), which the Tones skin shades it by.
    Piece(u8),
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

/// The Tones skin's shade of each piece (by `Piece as u8`: I O T S Z J L), 0 the lightest to 6 the darkest.
pub const TONE_OF: [u8; 7] = [0, 3, 1, 6, 2, 5, 4];

/// The colour of each piece (by `Piece as u8`) for a colour screen, 0xRRGGBB: the Tones skin's shades are these
/// colours' lightness in order, so a colour port and the e-ink skin agree. Our own palette (marigold, turquoise,
/// nopal green, rosa, indigo, grana red, purple): never the scheme of the genre's best-known games (LEGAL.md).
pub const TONE_RGB: [u32; 7] = [0xF5B800, 0xE83E8C, 0x1FB5AC, 0x4B1F6F, 0x5E9A3A, 0xB3122E, 0x3D5BC4];
/// Rubble's colour for a colour screen: a warm stone gray.
pub const GARBAGE_RGB: u32 = 0x9A9486;

/// The Tones skin's pattern for shade `t` inside a block's square (bx, by, s), the outline `line` thick: from an
/// outline with dots to solid ink, each a different shape as well as a different amount of ink, none an outline
/// alone (the ghost's look). At most five rectangles.
fn tone(host: &mut dyn Host, bx: i32, by: i32, s: i32, line: i32, t: u8, p: Paint) {
    match t {
        // an outline and four dots (an outline alone would read as the ghost)
        0 => {
            host.outline_rect(bx, by, s, s, line, p.ink);
            let d = (s / 8).max(1);
            for (fx, fy) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
                host.fill_rect(bx + fx * s / 4 - d / 2, by + fy * s / 4 - d / 2, d, d, p.ink);
            }
        }
        // an outline and a square in the middle
        1 => {
            host.outline_rect(bx, by, s, s, line, p.ink);
            let q = (s / 3).max(1);
            host.fill_rect(bx + (s - q) / 2, by + (s - q) / 2, q, q, p.ink);
        }
        // an outline and two bars across
        2 => {
            host.outline_rect(bx, by, s, s, line, p.ink);
            let b = (s / 7).max(1);
            for k in [1, 2] {
                host.fill_rect(bx + line, by + k * s / 3 - b / 2, s - 2 * line, b, p.ink);
            }
        }
        // an outline and two quarters, a checker
        3 => {
            host.outline_rect(bx, by, s, s, line, p.ink);
            let h = s / 2;
            host.fill_rect(bx, by, h, h, p.ink);
            host.fill_rect(bx + h, by + h, s - h, s - h, p.ink);
        }
        // a wide frame
        4 => host.outline_rect(bx, by, s, s, (s / 4).max(1), p.ink),
        // ink with an upright slit
        5 => {
            host.fill_rect(bx, by, s, s, p.ink);
            let (sw, sh) = ((s / 6).max(1), s * 2 / 3);
            host.fill_rect(bx + (s - sw) / 2, by + (s - sh) / 2, sw, sh, p.paper);
        }
        // ink
        _ => host.fill_rect(bx, by, s, s, p.ink),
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
    if let (Skin::Tones, Block::Piece(i)) = (skin, kind) {
        tone(host, bx, by, s, line, TONE_OF[i as usize % 7], p);
        return;
    }
    // The frame of the block: filled for Solid, an outline for the rest.
    let solid = skin == Skin::Solid;
    match skin {
        Skin::Solid => host.fill_rect(bx, by, s, s, p.ink),
        Skin::Hollow => host.outline_rect(bx, by, s, s, (c / 8).max(1), p.ink),
        Skin::Tones | Skin::Dotted | Skin::Symbols => host.outline_rect(bx, by, s, s, line, p.ink),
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
        Skin::Symbols => {
            if let Block::Piece(i) = kind {
                symbol(host, bx, by, s, line, i, p);
            }
        }
        _ => {}
    }
}

/// The Symbols skin's mark of each piece (by `Piece as u8`: I O T S Z J L) inside its block's outline: stripes, a
/// ring, a plus, a diamond, a triangle, checks and dots, each its own shape, so the pieces are told apart without
/// colour or shade. At most five rectangles (the outline makes six).
fn symbol(host: &mut dyn Host, bx: i32, by: i32, s: i32, line: i32, piece: u8, p: Paint) {
    // (a ninth of the block: the marks are drawn in whole units of it, centred)
    let u = (s / 9).max(1);
    let (cx, cy) = (bx + s / 2, by + s / 2);
    match piece % 7 {
        // I: three stripes across
        0 => {
            for k in 1..=3 {
                host.fill_rect(bx + line, by + k * s / 4 - u / 2, s - 2 * line, u, p.ink);
            }
        }
        // O: a ring
        1 => {
            let r = 2 * u;
            host.outline_rect(cx - r, cy - r, 2 * r, 2 * r, (u * 2 / 3).max(1), p.ink);
        }
        // T: a plus
        2 => {
            host.fill_rect(cx - 5 * u / 2, cy - u / 2, 5 * u, u, p.ink);
            host.fill_rect(cx - u / 2, cy - 5 * u / 2, u, 5 * u, p.ink);
        }
        // S: a diamond, five bars 1, 3, 5, 3 and 1 units wide
        3 => {
            for (k, wide) in [1, 3, 5, 3, 1].into_iter().enumerate() {
                host.fill_rect(cx - wide * u / 2, cy - 5 * u / 2 + k as i32 * u, wide * u, u, p.ink);
            }
        }
        // Z: a triangle pointing up, three bars 1, 3 and 5 units wide
        4 => {
            for (k, wide) in [1, 3, 5].into_iter().enumerate() {
                host.fill_rect(cx - wide * u / 2, cy - 3 * u / 2 + k as i32 * u, wide * u, u, p.ink);
            }
        }
        // J: checks, the upper left and lower right quarters
        5 => {
            let h = s / 2;
            host.fill_rect(bx, by, h, h, p.ink);
            host.fill_rect(bx + h, by + h, s - h, s - h, p.ink);
        }
        // L: four dots
        _ => {
            let d = (s / 8).max(1);
            for (fx, fy) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
                host.fill_rect(bx + fx * s / 4 - d / 2, by + fy * s / 4 - d / 2, d, d, p.ink);
            }
        }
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
                _ => block(host, cx, cy, c, Block::Piece(v.wrapping_sub(1)), looks.skin, p),
            }
        }
    }
    if shot.countdown {
        // (the marigold in the middle of the well while the run counts down)
        let px = (c / 3).max(2);
        let side = 12 * px;
        let (x, y) = (l.well.x + (l.well.w - side) / 2, l.well.y + (l.well.h - side) / 2);
        host.fill_rect(x - px, y - px, side + 2 * px, side + 2 * px, p.paper);
        ornaments::marigold(host, x, y, px, p.ink);
    }
    if shot.end.is_some() {
        curtain(host, l, p);
    }
}

/// The end's curtain across the top of the well: paper between two double rules, the marigold, and under it the
/// word (drawn by the play screen, in kit text, in `curtain_word`).
pub fn curtain(host: &mut dyn Host, l: &Layout, p: Paint) {
    let band = curtain_band(l);
    let t = curtain_rule(l);
    host.fill_rect(band.x, band.y, band.w, band.h, p.paper);
    ornaments::rule(host, band.x, band.y + t, band.w, t, p.ink);
    ornaments::rule(host, band.x, band.bottom() - 4 * t, band.w, t, p.ink);
    let px = curtain_px(l);
    ornaments::marigold(host, band.x + (band.w - 12 * px) / 2, band.y + 6 * t, px, p.ink);
}

/// The curtain's rule thickness and its marigold's design pixel.
fn curtain_rule(l: &Layout) -> i32 {
    (l.cell / 16).max(2)
}
fn curtain_px(l: &Layout) -> i32 {
    (l.cell / 8).max(2)
}

/// The band of the curtain, and where its word goes: the top third of the well.
pub fn curtain_band(l: &Layout) -> Rect {
    Rect::new(l.well.x, l.well.y, l.well.w, (l.well.h / 3).max(1))
}

/// Where the curtain's word goes: under the marigold, inside the band.
pub fn curtain_word(l: &Layout) -> Rect {
    let band = curtain_band(l);
    let top = 6 * curtain_rule(l) + 12 * curtain_px(l);
    let bottom = 5 * curtain_rule(l);
    Rect::new(band.x, band.y + top, band.w, (band.h - top - bottom).max(0))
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
    // (a piece's blocks are shaded as that piece's, whatever index the caller gave)
    let kind = if let Block::Piece(_) = kind { Block::Piece(pc as u8) } else { kind };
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
    use crate::render::layout::{layout, HoldLook, Metrics};

    fn count(f: impl FnOnce(&mut RecHost)) -> usize {
        let mut h = RecHost::new(2000, 2000);
        f(&mut h);
        assert!(h.commands.iter().all(|c| matches!(c, Cmd::FillRect { .. } | Cmd::OutlineRect { .. })));
        h.commands.len()
    }

    #[test]
    fn skins_are_six_rectangles_at_most() {
        let p = Paint::new(false);
        for skin in [Skin::Tones, Skin::Solid, Skin::Hollow, Skin::Dotted, Skin::Symbols] {
            for kind in (0..7).map(Block::Piece).chain([Block::Garbage, Block::Spent]) {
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
    fn tones_give_every_piece_its_own_pattern_in_order_of_ink() {
        let p = Paint::new(false);
        let mut seen = Vec::new();
        let mut ink = [0i64; 7];
        for i in 0..7u8 {
            let mut h = RecHost::new(200, 200);
            block(&mut h, 0, 0, 96, Block::Piece(i), Skin::Tones, p);
            assert!(!seen.contains(&h.commands), "piece {i} looks like another");
            seen.push(h.commands.clone());
            // (the ink pixels, painted in order)
            let mut px = vec![false; 96 * 96];
            let mut paint = |x: i32, y: i32, w: i32, h: i32, on: bool| {
                for yy in y.max(0)..(y + h).min(96) {
                    for xx in x.max(0)..(x + w).min(96) {
                        px[(yy * 96 + xx) as usize] = on;
                    }
                }
            };
            for c in &h.commands {
                match *c {
                    Cmd::FillRect { x, y, w, h, gray } => paint(x, y, w, h, gray == 0),
                    Cmd::OutlineRect { x, y, w, h, thickness: t, .. } => {
                        paint(x, y, w, t, true);
                        paint(x, y + h - t, w, t, true);
                        paint(x, y, t, h, true);
                        paint(x + w - t, y, t, h, true);
                    }
                    _ => {}
                }
            }
            let area = px.iter().filter(|&&b| b).count() as i64;
            ink[TONE_OF[i as usize] as usize] = area;
        }
        assert!(ink.windows(2).all(|w| w[0] < w[1]), "{ink:?}");
        // (the colours' lightness falls in the same order, so a colour port and this skin agree)
        let luma = |c: u32| 2126 * (c >> 16) + 7152 * ((c >> 8) & 255) + 722 * (c & 255);
        let mut by_tone = [0u32; 7];
        for (i, &c) in TONE_RGB.iter().enumerate() {
            by_tone[TONE_OF[i] as usize] = luma(c);
        }
        assert!(by_tone.windows(2).all(|w| w[0] > w[1]), "{by_tone:?}");
        assert!(luma(GARBAGE_RGB) > 0);
    }

    /// The ink pixels of a block drawn alone in a cell of `c` at (0, 0).
    fn ink_of(kind: Block, skin: Skin, c: i32) -> Vec<bool> {
        let mut h = RecHost::new(200, 200);
        block(&mut h, 0, 0, c, kind, skin, Paint::new(false));
        let mut px = vec![false; (c * c) as usize];
        let mut paint = |x: i32, y: i32, w: i32, hh: i32, on: bool| {
            for yy in y.max(0)..(y + hh).min(c) {
                for xx in x.max(0)..(x + w).min(c) {
                    px[(yy * c + xx) as usize] = on;
                }
            }
        };
        for cmd in &h.commands {
            match *cmd {
                Cmd::FillRect { x, y, w, h, gray } => paint(x, y, w, h, gray == 0),
                Cmd::OutlineRect { x, y, w, h, thickness: t, .. } => {
                    paint(x, y, w, t, true);
                    paint(x, y + h - t, w, t, true);
                    paint(x, y, t, h, true);
                    paint(x + w - t, y, t, h, true);
                }
                _ => {}
            }
        }
        px
    }

    /// The Symbols skin gives each piece its own mark, apart from rubble and from the spent hold, at every cell the
    /// layouts give (8 on the smallest window, 30, 76 and 101 on the panels).
    #[test]
    fn symbols_tell_every_piece_apart() {
        for c in [8, 30, 76, 101] {
            let mut seen: Vec<Vec<bool>> = vec![ink_of(Block::Garbage, Skin::Symbols, c)];
            seen.push(ink_of(Block::Spent, Skin::Symbols, c));
            for i in 0..7 {
                let px = ink_of(Block::Piece(i), Skin::Symbols, c);
                assert!(!seen.contains(&px), "cell {c}: piece {i} looks like another, rubble or the spent hold");
                seen.push(px);
            }
        }
    }

    #[test]
    fn garbage_is_marked_in_every_skin() {
        let p = Paint::new(false);
        for skin in [Skin::Tones, Skin::Solid, Skin::Hollow, Skin::Dotted, Skin::Symbols] {
            let mut a = RecHost::new(200, 200);
            block(&mut a, 0, 0, 96, Block::Piece(0), skin, p);
            let mut b = RecHost::new(200, 200);
            block(&mut b, 0, 0, 96, Block::Garbage, skin, p);
            assert_ne!(a.commands, b.commands, "{skin:?}");
        }
    }

    #[test]
    fn blocks_stay_inside_their_cell_and_are_pure() {
        for invert in [false, true] {
            let p = Paint::new(invert);
            for skin in [Skin::Tones, Skin::Solid, Skin::Hollow, Skin::Dotted, Skin::Symbols] {
                let mut h = RecHost::new(200, 200);
                block(&mut h, 10, 10, 96, Block::Garbage, skin, p);
                for i in 0..7 {
                    block(&mut h, 10, 10, 96, Block::Piece(i), skin, p);
                }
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
        let l = layout((1860, 2480), 22, 100, HoldLook::STANDARD, &Metrics::STANDARD);
        let mut shot = BoardShot::default();
        for (y, row) in shot.cells.iter_mut().enumerate().take(22) {
            for (x, v) in row.iter_mut().enumerate() {
                *v = if (x + y) % 5 == 0 { GARBAGE } else { 1 + ((x + y) % 7) as u8 };
            }
        }
        let looks = BoardLooks { skin: Skin::Symbols, ghost: GhostStyle::Corners, grid: Grid::Dots };
        let mut h = RecHost::new(1860, 2480);
        well(&mut h, &l, &shot, &looks, Paint::new(false));
        assert!(h.commands.len() <= 220 * 6, "{}", h.commands.len());
        assert!(h.fuel < 1_500_000, "{}", h.fuel);
    }
}
