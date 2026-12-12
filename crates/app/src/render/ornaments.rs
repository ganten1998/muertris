//! The Día de Muertos touch: a small calavera mark and papel picado rules, as 1-bit pixel art drawn with
//! axis-aligned rectangles only, so every pixel is pure black or white under a fast refresh (DESIGN.md 8.4).
//!
//! `tools/pack` draws the package's icon from the same art.

use crate::abi::Host;

/// The calavera on a 12 x 12 design grid: `#` ink, `.` paper.
pub const CALAVERA: [&[u8; 12]; 12] = [
    b"....####....",
    b"..########..",
    b".##########.",
    b".##########.",
    b"##...##...##",
    b"##...##...##",
    b"###.####.###",
    b".####..####.",
    b"..########..",
    b"..##.##.##..",
    b"..########..",
    b"...######...",
];

/// One papel picado flag, 8 x 6 design pixels, with its cut-outs.
pub const FLAG: [&[u8; 8]; 6] = [b"########", b"#.####.#", b"###..###", b"########", b".######.", b"..####.."];

/// Draws pixel art at (x, y), each design pixel `px` screen pixels of `gray`. The ink of a row is cut into runs,
/// and a run goes on down while the rows below have the same run, so each rectangle is as tall as it can be.
/// Returns how many rectangles it drew. Art is at most 32 design pixels wide.
pub fn draw_art<const W: usize>(host: &mut dyn Host, art: &[&[u8; W]], x: i32, y: i32, px: i32, gray: i32) -> usize {
    let ink: Vec<u32> = art
        .iter()
        .map(|row| row.iter().take(32).enumerate().fold(0, |m, (c, &b)| m | ((b == b'#') as u32) << c))
        .collect();
    let mut used = vec![0u32; ink.len()];
    let mut n = 0;
    for r in 0..ink.len() {
        let mut left = ink[r] & !used[r];
        while left != 0 {
            let from = left.trailing_zeros();
            let len = (left >> from).trailing_ones();
            let run = if len >= 32 { u32::MAX } else { ((1u32 << len) - 1) << from };
            let mut to = r + 1;
            while to < ink.len() && ink[to] & !used[to] & run == run {
                used[to] |= run;
                to += 1;
            }
            host.fill_rect(x + from as i32 * px, y + r as i32 * px, len as i32 * px, (to - r) as i32 * px, gray);
            left &= !run;
            n += 1;
        }
    }
    n
}

/// The calavera mark, 12 `px` squares a side.
pub fn calavera(host: &mut dyn Host, x: i32, y: i32, px: i32, gray: i32) {
    draw_art(host, &CALAVERA, x, y, px, gray);
}

/// A papel picado rule across `w` from (x, y): a string `px` thick with flags hanging from it. Returns its height.
pub fn papel_picado(host: &mut dyn Host, x: i32, y: i32, w: i32, px: i32, gray: i32) -> i32 {
    host.fill_rect(x, y, w, px, gray);
    let flag_w = 8 * px;
    let step = flag_w + 4 * px;
    let count = ((w + 4 * px) / step).max(0);
    // (the flags centred along the string)
    let left = x + (w - (count * step - 4 * px)) / 2;
    for k in 0..count {
        draw_art(host, &FLAG, left + k * step, y + px, px, gray);
    }
    7 * px
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::{Cmd, RecHost};

    #[test]
    fn the_calavera_is_symmetric_and_pure() {
        for row in CALAVERA {
            let mut m = *row;
            m.reverse();
            assert_eq!(&m, row);
            assert!(row.iter().all(|&b| b == b'#' || b == b'.'));
        }
        let mut h = RecHost::new(400, 400);
        calavera(&mut h, 0, 0, 8, 0);
        assert!(h.commands.iter().all(|c| matches!(c, Cmd::FillRect { gray: 0, .. })));
        // (every ink pixel covered once: the rectangles' areas add up to the art's)
        let ink: usize = CALAVERA.iter().map(|r| r.iter().filter(|&&b| b == b'#').count()).sum();
        let area: i32 = h.commands.iter().map(|c| if let Cmd::FillRect { w, h, .. } = c { w * h } else { 0 }).sum();
        assert_eq!(area, ink as i32 * 64);
        assert!(h.commands.len() <= 20, "{}", h.commands.len());
    }
}
