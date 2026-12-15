//! The cell banner (DESIGN.md 8.3): a wordmark of block characters drawn as pixel cells, never as font glyphs (the
//! kit's faces lack them), by the rules Grimoire's Grimacs banner draws its own with. A cell is `cell` px wide and
//! twice as tall, and falls into four quarters (the left ones `cell / 2` wide):
//!
//! - `█` (or `X`) all ink; `▀` its top half, `▄` its bottom half, `▌` its left half, `▐` its right half;
//! - `▘` `▝` `▖` `▗` one quarter in ink: upper left, upper right, lower left, lower right;
//! - `▓` `▒` `░` the whole cell in gray 0x40, 0x80 and 0xC0, the shades;
//! - a space, or any other character, paper.
//!
//! The Title's wordmark is `brand::LOGO`, rows of these characters, so the take the owner chooses drops in as
//! data. Shades are drawn only in a pass refreshed at full depth (a fast refresh shows a gray as black or white):
//! a pass that may be refreshed fast leaves them out and asks for one that adds them (`ui::Deco`).
//!
//! The quarters of one gray that follow each other along a half-row are one rectangle, and a run the same in both
//! halves of a row one rectangle twice as tall.

use crate::abi::Host;

/// A quarter of paper.
pub const PAPER: u8 = 255;

/// The grays of a cell's quarters: upper left, upper right, lower left, lower right (`PAPER` for paper).
pub const fn quarters(c: char) -> [u8; 4] {
    const K: u8 = 0;
    const P: u8 = PAPER;
    match c {
        '█' | 'X' => [K, K, K, K],
        '▀' => [K, K, P, P],
        '▄' => [P, P, K, K],
        '▌' => [K, P, K, P],
        '▐' => [P, K, P, K],
        '▘' => [K, P, P, P],
        '▝' => [P, K, P, P],
        '▖' => [P, P, K, P],
        '▗' => [P, P, P, K],
        '▓' => [0x40; 4],
        '▒' => [0x80; 4],
        '░' => [0xC0; 4],
        _ => [P; 4],
    }
}

/// Whether a quarter's gray is a shade (neither ink nor paper).
const fn is_shade(g: u8) -> bool {
    g != 0 && g != PAPER
}

/// The banner's size in cells: (columns, rows), its widest row setting the columns.
pub fn cells(rows: &[&str]) -> (i32, i32) {
    let cols = rows.iter().map(|r| r.chars().count()).max().unwrap_or(0);
    (cols as i32, rows.len() as i32)
}

/// The banner's size in px at `cell`.
pub fn size(rows: &[&str], cell: i32) -> (i32, i32) {
    let (c, r) = cells(rows);
    (c * cell, r * 2 * cell)
}

/// The widest cell, from 2 px to `max_cell`, at which the banner fits `w` x `h`.
pub fn fit(rows: &[&str], w: i32, h: i32, max_cell: i32) -> i32 {
    let (c, r) = cells(rows);
    (w / c.max(1)).min(h / (2 * r).max(1)).min(max_cell).max(2)
}

/// Whether any cell of the banner is a shade.
pub fn has_shades(rows: &[&str]) -> bool {
    rows.iter().any(|r| r.chars().any(|c| is_shade(quarters(c)[0])))
}

/// The runs of one half (0 top, 1 bottom) of a row: (from, to, gray), in px from the banner's left, paper left out.
fn runs(row: &str, half: usize, cell: i32, shades: bool) -> Vec<(i32, i32, u8)> {
    let hw = cell / 2;
    let mut out: Vec<(i32, i32, u8)> = Vec::new();
    let mut cur: Option<(i32, i32, u8)> = None;
    for (c, ch) in row.chars().enumerate() {
        let q = quarters(ch);
        for side in 0..2 {
            let mut g = q[half * 2 + side];
            if !shades && is_shade(g) {
                g = PAPER;
            }
            let x0 = c as i32 * cell + if side == 0 { 0 } else { hw };
            let x1 = c as i32 * cell + if side == 0 { hw } else { cell };
            if x1 <= x0 {
                continue;
            }
            match &mut cur {
                Some((_, to, cg)) if *cg == g && *to == x0 => *to = x1,
                _ => {
                    if let Some(run) = cur.take().filter(|r| r.2 != PAPER) {
                        out.push(run);
                    }
                    cur = Some((x0, x1, g));
                }
            }
        }
    }
    if let Some(run) = cur.filter(|r| r.2 != PAPER) {
        out.push(run);
    }
    out
}

/// Draws the banner `rows` at (x, y), each cell `cell` px wide and twice as tall; with `shades` false, its shades
/// are left as paper. Returns how many rectangles it drew.
pub fn draw(host: &mut dyn Host, rows: &[&str], x: i32, y: i32, cell: i32, shades: bool) -> usize {
    let cell = cell.max(1);
    let mut n = 0;
    for (r, row) in rows.iter().enumerate() {
        let y0 = y + r as i32 * 2 * cell;
        let mut bottom = runs(row, 1, cell, shades);
        for t in runs(row, 0, cell, shades) {
            let tall = bottom.iter().position(|b| *b == t);
            if let Some(k) = tall {
                bottom.remove(k);
            }
            let h = if tall.is_some() { 2 * cell } else { cell };
            host.fill_rect(x + t.0, y0, t.1 - t.0, h, t.2 as i32);
            n += 1;
        }
        for b in bottom {
            host.fill_rect(x + b.0, y0 + cell, b.1 - b.0, cell, b.2 as i32);
            n += 1;
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::{Cmd, RecHost};

    /// Every kind of cell, in a row, and a row of each shade: the banner a take could be.
    const EVERY: [&str; 3] = ["█▀▄▌▐▘▝▖▗▓▒░ X", "▓▓▒▒░░████", " ▀▄ ░▒▓ ▗▖▝▘"];

    /// The banner's pixels as the cells say, quarter by quarter (as the logo lane's render.py draws a take).
    fn by_quarters(rows: &[&str], cell: i32, shades: bool) -> Vec<u8> {
        let (c, r) = cells(rows);
        let (w, h) = (c * cell, r * 2 * cell);
        let mut px = vec![PAPER; (w * h) as usize];
        let hw = cell / 2;
        for (ry, row) in rows.iter().enumerate() {
            for (cx, ch) in row.chars().enumerate() {
                let q = quarters(ch);
                for (k, (qx, qy, qw)) in
                    [(0, 0, hw), (hw, 0, cell - hw), (0, cell, hw), (hw, cell, cell - hw)].iter().enumerate()
                {
                    let g = if !shades && is_shade(q[k]) { PAPER } else { q[k] };
                    for y in 0..cell {
                        for x in 0..*qw {
                            let (px_x, px_y) = (cx as i32 * cell + qx + x, ry as i32 * 2 * cell + qy + y);
                            px[(px_y * w + px_x) as usize] = g;
                        }
                    }
                }
            }
        }
        px
    }

    /// The banner's pixels as `draw` fills them.
    fn by_draw(rows: &[&str], cell: i32, shades: bool) -> (Vec<u8>, usize) {
        let (c, r) = cells(rows);
        let (w, h) = (c * cell, r * 2 * cell);
        let mut host = RecHost::new(w, h);
        let n = draw(&mut host, rows, 0, 0, cell, shades);
        let mut px = vec![PAPER; (w * h) as usize];
        for cmd in &host.commands {
            let Cmd::FillRect { x, y, w: rw, h: rh, gray } = *cmd else { panic!("{cmd:?}") };
            for yy in y..y + rh {
                for xx in x..x + rw {
                    assert!(xx < w && yy < h, "{cmd:?} outside the banner");
                    px[(yy * w + xx) as usize] = gray as u8;
                }
            }
        }
        (px, n)
    }

    #[test]
    fn cells_are_the_grimacs_banner_s() {
        // (Grimacs's halves: top and bottom of each cell)
        let half = |c: char| {
            let q = quarters(c);
            (q[0], q[2])
        };
        assert_eq!(half('█'), (0, 0));
        assert_eq!(half('▀'), (0, 255));
        assert_eq!(half('▄'), (255, 0));
        assert_eq!(half('▓'), (0x40, 0x40));
        assert_eq!(half('▒'), (0x80, 0x80));
        assert_eq!(half('░'), (0xC0, 0xC0));
        assert_eq!(half(' '), (255, 255));
        assert_eq!(quarters('▐'), [255, 0, 255, 0]);
        assert_eq!(quarters('▖'), [255, 255, 0, 255]);
        assert_eq!(quarters('X'), quarters('█'));
    }

    #[test]
    fn the_drawing_is_the_cells_exactly() {
        for rows in [&EVERY[..], crate::brand::LOGO] {
            for cell in [2, 3, 8, 17, 24] {
                for shades in [true, false] {
                    let (px, n) = by_draw(rows, cell, shades);
                    assert_eq!(px, by_quarters(rows, cell, shades), "cell {cell} shades {shades}");
                    assert!(n > 0);
                }
            }
        }
        // (no shade without `shades`)
        let mut h = RecHost::new(400, 100);
        draw(&mut h, &EVERY, 0, 0, 8, false);
        assert!(h.commands.iter().all(|c| matches!(c, Cmd::FillRect { gray: 0, .. })));
        assert!(has_shades(&EVERY) && !has_shades(&["█▀▄ "]));
    }

    /// The wordmark at the Title's largest cell stays a small share of the pass: runs merge.
    #[test]
    fn the_logo_is_a_few_hundred_rectangles_at_most() {
        let (_, n) = by_draw(crate::brand::LOGO, 24, true);
        assert!(n <= 400, "{n}");
        let (c, r) = cells(crate::brand::LOGO);
        assert!(c > 0 && r > 0);
        assert_eq!(fit(crate::brand::LOGO, c * 30, r * 60, 24), 24);
        assert_eq!(fit(crate::brand::LOGO, c * 10, r * 60, 24), 10);
        assert_eq!(size(crate::brand::LOGO, 10), (c * 10, r * 20));
    }
}
