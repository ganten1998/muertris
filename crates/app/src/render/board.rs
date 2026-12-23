//! The board and its pieces (DESIGN.md 8.4): the thick-and-thin frame, the cells in a skin, the ghost, the grid,
//! clearing rows, the rows over the well where a piece enters, and the end's banner. The well has no background:
//! nothing else is ever drawn in it (no mark while the run counts down). Only axis-aligned `fill_rect` and `outline_rect` in ink or paper, so every pixel is pure
//! black or white under a fast refresh.
//!
//! A skin is at most six rectangles a block, a ghost style at most eight a cell, so a full board of the busiest
//! skin stays far under the host's 4,096 commands (`tests::the_worst_board_is_within_budget`).

use game_core::{Piece, Rot, ABOVE_ROWS, VISIBLE_DEFAULT};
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

/// The end of a run, as the end banner's word says it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EndWord {
    /// The goal reached.
    Goal,
    TimeUp,
    /// A top out (or a quit).
    Over,
}

/// The rows over the well the Board zone shows (`ABOVE_ROWS`).
pub const ABOVE: usize = ABOVE_ROWS as usize;

/// The board as a pass shows it (the Board zone's content).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardShot {
    pub rows: u8,
    /// Row 0 at the bottom; the visible rows only.
    pub cells: [[u8; 10]; 24],
    /// The rows over the well, the first over its top row first: the piece in play as it enters above the field,
    /// its ghost when it would land there, and any of the stack that rubble pushed there.
    pub above: [[u8; 10]; ABOVE],
    /// The visible rows waiting to collapse.
    pub clearing: u32,
    /// The run has ended: the banner and its word.
    pub end: Option<EndWord>,
    /// The coach's place for the piece in play: its cells, outlined (`target`).
    pub target: Option<[(i8, i8); 4]>,
}

impl Default for BoardShot {
    fn default() -> BoardShot {
        BoardShot {
            rows: VISIBLE_DEFAULT,
            cells: [[0; 10]; 24],
            above: [[0; 10]; ABOVE],
            clearing: 0,
            end: None,
            target: None,
        }
    }
}

/// What a pass draws the board with besides its shot: the looks of the run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoardLooks {
    pub skin: Skin,
    pub ghost: GhostStyle,
    pub grid: Grid,
}

/// The well: the grid's lines or dots, blocks, the ghost, clearing rows and, once the run has ended, the banner;
/// nothing else, ever (the owner's ruling: the well has no background). The well is paper already (the pass fills
/// the body first).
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
    // The rows over the well: each cell that holds something on a square of paper, so the frame's top rules, which
    // cross the first of these rows, stop under it and the piece reads whole across the well's edge. No grid there.
    for (k, row) in shot.above.iter().enumerate() {
        let cy = l.well.y - (k as i32 + 1) * c;
        for (x, &v) in row.iter().enumerate() {
            if v == 0 {
                continue;
            }
            let cx = l.well.x + x as i32 * c;
            host.fill_rect(cx, cy, c, c, p.paper);
            match v {
                GHOST => ghost(host, cx, cy, c, looks.ghost, p),
                GARBAGE => block(host, cx, cy, c, Block::Garbage, looks.skin, p),
                _ => block(host, cx, cy, c, Block::Piece(v.wrapping_sub(1)), looks.skin, p),
            }
        }
    }
    if let Some(cells) = shot.target {
        target(host, l, rows, &cells, p);
    }
    if shot.end.is_some() {
        curtain(host, l, p);
    }
}

/// The coach's place for the piece (DESIGN.md 7.13): a dashed line in ink around the whole shape, on the edges
/// between its cells and the rest, two dashes an edge each a quarter of a cell long, so it reads as one outline of a
/// piece and never as the ghost (which marks each cell inside it). At most 20 rectangles.
pub fn target(host: &mut dyn Host, l: &Layout, rows: i32, cells: &[(i8, i8); 4], p: Paint) {
    let c = l.cell;
    let t = (c / 12).max(2);
    let dash = (c / 4).max(2);
    let has = |x: i8, y: i8| cells.contains(&(x, y));
    for &(x, y) in cells {
        if !(0..10).contains(&x) || !(0..rows as i8).contains(&y) {
            continue;
        }
        let cx = l.well.x + x as i32 * c;
        let cy = l.well.y + (rows - 1 - y as i32) * c;
        // (each edge with no cell of the shape beyond it: the dashes at an eighth and five eighths of its length, on
        // the inside of the line between the cells)
        for (dx, dy) in [(-1i8, 0i8), (1, 0), (0, 1), (0, -1)] {
            if has(x + dx, y + dy) {
                continue;
            }
            for k in [c / 8, 5 * c / 8] {
                match (dx, dy) {
                    (-1, _) => host.fill_rect(cx, cy + k, t, dash, p.ink),
                    (1, _) => host.fill_rect(cx + c - t, cy + k, t, dash, p.ink),
                    (_, 1) => host.fill_rect(cx + k, cy, dash, t, p.ink),
                    _ => host.fill_rect(cx + k, cy + c - t, dash, t, p.ink),
                }
            }
        }
    }
}

/// The end's banner, centred on the well both ways and inside it (never over the header or the side columns): a
/// band of paper as wide as the well and whole rows high, a double rule near its top and its foot, each with the
/// marigold on a square of paper over its middle (as the menus' frame wears it), a margin of paper between each
/// marigold and the band's edge, and between them the word, centred, drawn by the play screen in kit text in
/// `curtain_word`.
pub fn curtain(host: &mut dyn Host, l: &Layout, p: Paint) {
    let g = Curtain::of(l);
    let band = g.band;
    host.fill_rect(band.x, band.y, band.w, band.h, p.paper);
    let mx = band.x + (band.w - g.medal) / 2;
    for y in g.medals {
        // (the rule through the medallion's middle, the medallion's paper over it, the marigold on that)
        ornaments::rule(host, band.x, y + (g.medal - 3 * g.rule) / 2, band.w, g.rule, p.ink);
        host.fill_rect(mx, y, g.medal, g.medal, p.paper);
        ornaments::marigold(host, mx + g.px, y + g.px, g.px, p.ink);
    }
}

/// The banner's geometry for a layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Curtain {
    /// The band of paper: the well's width, centred on the well's height, an even number of rows high.
    pub band: Rect,
    /// A double rule's line (the rule is three of these: line, paper, line).
    pub rule: i32,
    /// The marigold's design pixel, and its medallion's side (the marigold's 12 and one of paper round it).
    pub px: i32,
    pub medal: i32,
    /// The top of each medallion, the top's and the foot's: each stands in from the band's edge (`edge`), so its
    /// petals keep clear of the blocks beyond the band, with its rule through its middle.
    pub medals: [i32; 2],
    /// The paper between a medallion and the band's edge.
    pub edge: i32,
    /// Where the word goes: centred in the band between the medallions.
    pub word: Rect,
}

impl Curtain {
    pub fn of(l: &Layout) -> Curtain {
        let c = l.cell;
        let rule = (c / 16).max(2);
        let px = (c / 12).max(2);
        let medal = 14 * px;
        let gap = (c / 4).max(2 * rule);
        // (the word's row: the kit's title line, or the two small lines FIT falls back to on a narrow well)
        let word_h = l.title_line.max(2 * l.caption_line);
        // (from the top: paper, at least half a gap, so a marigold's petals keep clear of the blocks beyond the band;
        // the medallion; a gap; the word; a gap; the medallion; paper)
        let least = gap / 2;
        let need = 2 * least + 2 * medal + 2 * gap + word_h;
        // (whole rows, an even number of them: the well's middle falls between two rows, its rows being 20, 22 or 24,
        // so the band's edges fall between rows too and no sliver of a block shows along them)
        let pair = 2 * c;
        let h = ((need + pair - 1) / pair * pair).min(l.well.h);
        let band = Rect::new(l.well.x, l.well.y + (l.well.h - h) / 2, l.well.w, h);
        // (what the whole rows add over that is shared by the four spaces: a quarter to each edge, and the word,
        // centred, keeps a quarter on each side)
        let edge = (least + (h - need).max(0) / 4).min(((h - 2 * medal) / 2).max(0));
        let medals = [band.y + edge, band.bottom() - edge - medal];
        let inset = (c / 4).max(px);
        let word = Rect::new(band.x + inset, band.y + (h - word_h) / 2, (band.w - 2 * inset).max(1), word_h);
        Curtain { band, rule, px, medal, medals, edge, word }
    }
}

/// Where the banner's word goes: centred in the band, so on the well.
pub fn curtain_word(l: &Layout) -> Rect {
    Curtain::of(l).word
}

/// A piece at the rotation it enters at (`Rules::entry_rot`: flat, two rows at most), in a box `4 * cell` wide and
/// `2 * cell` high at (x, y), centred.
#[allow(clippy::too_many_arguments)]
pub fn piece(
    host: &mut dyn Host,
    (pc, rot): (Piece, Rot),
    x: i32,
    y: i32,
    cell: i32,
    skin: Skin,
    kind: Block,
    p: Paint,
) {
    let cells = pc.cells(rot);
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
    use crate::render::layout::{layout, HoldLook, Metrics, NextLook};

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
        let l = layout((1860, 2480), 22, 100, HoldLook::STANDARD, NextLook::STANDARD, &Metrics::STANDARD);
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

    /// A piece entering above the field draws in the rows over the well, each of its cells on a square of paper
    /// (the frame's top rules stop under it), and nothing of those rows is drawn when they are empty.
    #[test]
    fn a_piece_over_the_well_draws_in_the_rows_over_it() {
        let l = layout((1920, 2560), 22, 100, HoldLook::STANDARD, NextLook::STANDARD, &Metrics::STANDARD);
        let looks = BoardLooks { skin: Skin::Tones, ghost: GhostStyle::Corners, grid: Grid::None };
        let mut empty = RecHost::new(1920, 2560);
        well(&mut empty, &l, &BoardShot::default(), &looks, Paint::new(false));
        let mut shot = BoardShot::default();
        // (an O half over the top row, half in the first row over it)
        shot.cells[21][4] = 4;
        shot.cells[21][5] = 4;
        shot.above[0][4] = 4;
        shot.above[0][5] = 4;
        let mut h = RecHost::new(1920, 2560);
        well(&mut h, &l, &shot, &looks, Paint::new(false));
        let c = l.cell;
        let over: Vec<_> = h.commands[empty.commands.len()..]
            .iter()
            .filter_map(|cmd| match *cmd {
                Cmd::FillRect { x, y, w, h, gray } | Cmd::OutlineRect { x, y, w, h, gray, .. } if y < l.well.y => {
                    Some((x, y, w, h, gray))
                }
                _ => None,
            })
            .collect();
        assert_eq!(over[0], (l.well.x + 4 * c, l.well.y - c, c, c, 255), "a square of paper first");
        for &(x, y, w, hh, _) in &over {
            assert!(l.above.holds(&Rect::new(x, y, w, hh)), "{:?} in {:?}", (x, y, w, hh), l.above);
            assert!(y + hh <= l.well.y);
        }
        assert!(over.iter().any(|o| o.0 == l.well.x + 5 * c && o.4 == 255));
    }

    /// The well has no background: an empty board draws the grid's lines or dots and nothing else, the same before
    /// and after a run's countdown (no mark while it counts down), in every grid and both inks.
    #[test]
    fn an_empty_well_is_its_grid_alone() {
        let l = layout((1920, 2560), 22, 100, HoldLook::STANDARD, NextLook::STANDARD, &Metrics::STANDARD);
        for grid in [Grid::Lines, Grid::Dots, Grid::None] {
            for invert in [false, true] {
                let p = Paint::new(invert);
                let looks = BoardLooks { skin: Skin::Solid, ghost: GhostStyle::Outline, grid };
                let mut h = RecHost::new(1920, 2560);
                well(&mut h, &l, &BoardShot { rows: 22, ..BoardShot::default() }, &looks, p);
                let want = match grid {
                    Grid::Lines => 9 + 21,
                    Grid::Dots => 220,
                    Grid::None => 0,
                };
                assert_eq!(h.commands.len(), want, "{grid:?}");
                for c in &h.commands {
                    let Cmd::FillRect { gray, w, h: ch, .. } = *c else { panic!("{grid:?}: {c:?}") };
                    assert_eq!(gray, p.ink, "{grid:?}: nothing in paper over the well");
                    assert!(w <= 1 || ch <= 1 || (w == ch && w <= l.cell / 12), "{grid:?}: {c:?} is no line or dot");
                }
            }
        }
    }

    /// The end's banner is centred on the well both ways, its word centred in it, inside the well (so never over
    /// the header or the side columns), at every body size, both field heights, both board sizes and every hold
    /// place; a double rule and a marigold near its top and its foot, each in from the band's edge (paper between
    /// its petals and the blocks beyond the band), pure ink and paper.
    #[test]
    fn the_end_banner_is_centred_on_the_well() {
        use game_play::settings::{HoldPlace, HoldSize};
        let sizes = [(1860, 2480), (2480, 1860), (1920, 2560), (1404, 1872), (1200, 900)];
        let places = [HoldPlace::LeftTop, HoldPlace::LeftBottom, HoldPlace::RightAboveNext, HoldPlace::RightBelowNext];
        for (w, ht) in sizes {
            for rows in [22u8, 24] {
                for pct in [60u8, 100] {
                    for size in [HoldSize::Small, HoldSize::BoardCell] {
                        for place in places {
                            let l = layout(
                                (w, ht),
                                rows,
                                pct,
                                HoldLook { size, place },
                                NextLook::STANDARD,
                                &Metrics::STANDARD,
                            );
                            let at = format!("{w}x{ht} rows {rows} {pct}% {size:?} {place:?}");
                            let g = Curtain::of(&l);
                            let centre = |r: Rect| (2 * r.x + r.w, 2 * r.y + r.h);
                            let (wx, wy) = centre(l.well);
                            for r in [g.band, g.word] {
                                let (cx, cy) = centre(r);
                                assert!((cx - wx).abs() <= 4 && (cy - wy).abs() <= 4, "{at}: {r:?} off {:?}", l.well);
                            }
                            assert!(l.well.holds(&g.band) && g.band.holds(&g.word), "{at}: {g:?}");
                            assert_eq!((g.band.x, g.band.w), (l.well.x, l.well.w), "{at}: as wide as the well");
                            // (whole rows: its edges between rows, no sliver of a block along them)
                            assert_eq!((g.band.y - l.well.y) % l.cell, 0, "{at}: {g:?}");
                            assert_eq!(g.band.h % (2 * l.cell), 0, "{at}: {g:?}");
                            // (the medallions inside the band, in from its edges; the word's row clear of them by a
                            // gap at least and as far from each, and room for the title line)
                            let gap = (l.cell / 4).max(2 * g.rule);
                            assert!(g.medals[0] >= g.band.y + gap / 2, "{at}: {g:?}");
                            assert!(g.medals[1] + g.medal <= g.band.bottom() - gap / 2, "{at}: {g:?}");
                            let (above, below) = (g.word.y - g.medals[0] - g.medal, g.medals[1] - g.word.bottom());
                            assert!(above.min(below) >= gap.max(g.edge), "{at}: {above}, {below} in {g:?}");
                            assert!((above - below).abs() <= 1, "{at}: {above}, {below} in {g:?}");
                            assert!(g.word.h >= l.title_line && g.word.w > 0, "{at}");
                            for r in [l.header, l.hold, l.next, l.stats, l.notice, l.pulse, l.pause] {
                                assert!(!g.band.overlaps(&r), "{at}: the banner meets {r:?}");
                            }
                            // (what it draws: inside the band, pure ink or paper; the two marigolds there)
                            let mut h = RecHost::new(w, ht);
                            curtain(&mut h, &l, Paint::new(false));
                            for c in &h.commands {
                                let (r, gray) = match *c {
                                    Cmd::FillRect { x, y, w, h, gray } => (Rect::new(x, y, w, h), gray),
                                    _ => panic!("{at}: {c:?}"),
                                };
                                assert!(g.band.holds(&r), "{at}: {c:?} outside {:?}", g.band);
                                assert!(gray == 0 || gray == 255);
                            }
                            let ink = |y0: i32, y1: i32| {
                                h.commands.iter().any(|c| {
                                    matches!(*c, Cmd::FillRect { y, h: ch, gray: 0, .. }
                                    if y >= y0 && y + ch <= y1)
                                })
                            };
                            assert!(ink(g.medals[0], g.medals[0] + g.medal), "{at}: the top's rule and marigold");
                            assert!(ink(g.medals[1], g.medals[1] + g.medal), "{at}: the foot's");
                            assert!(!ink(g.word.y, g.word.bottom()), "{at}: the word's row is paper");
                            // (paper along the band's edges: the ink nearest each, a marigold's petals, half a gap
                            // and the medallion's own paper in at least, alike at the top and the foot, so no petal
                            // nearly meets a block beyond the band)
                            let (first, last) = h.commands.iter().fold((i32::MAX, i32::MIN), |(a, b), c| match *c {
                                Cmd::FillRect { y, h: ch, gray: 0, .. } => (a.min(y), b.max(y + ch)),
                                _ => (a, b),
                            });
                            let (top, foot) = (first - g.band.y, g.band.bottom() - last);
                            assert!(
                                top.min(foot) >= gap / 2 + g.px,
                                "{at}: the ink {top} px in from the top, {foot} from the foot"
                            );
                            assert!(
                                (top - foot).abs() <= 1,
                                "{at}: the ink {top} px in from the top, {foot} from the foot"
                            );
                        }
                    }
                }
            }
        }
    }
}
