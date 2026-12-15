//! The Día de Muertos touch, as 1-bit art drawn with axis-aligned rectangles only (DESIGN.md 8.4, 8.8):
//!
//! - the marigold (cempasúchil) mark: the play header, the countdown, the end's curtain, the package's icon;
//! - plain double rules;
//! - the menus' ornate frame: a thick and a thin rule, a Talavera tile at each corner, papel picado scallops along
//!   the top and the foot, a marigold at the middle of each. Pure ink and paper, so it shows the same under a fast
//!   refresh (the pause card's and the results' first pass may be one);
//! - the menus' wallpapers: quiet motifs in the margins around a centred block, in the kit's light gray, drawn only
//!   in passes refreshed at full depth (`ui::Deco`).
//!
//! `tools/pack` draws the package's icon from the marigold.

use game_play::settings::Wallpaper;

use crate::abi::Host;
use crate::render::layout::Rect;

/// The marigold (cempasúchil) on a 12 x 12 design grid: `#` ink, `.` paper. Petals that open out from a ring
/// around its heart, a flower seen from above (0.3.0: the first drawing, a ring with a notched edge, read as a cog).
pub const MARIGOLD: [&[u8; 12]; 12] = [
    b"....#..#....",
    b"..#.#..#.#..",
    b".###.##.###.",
    b"..#.####.#..",
    b"##.######.##",
    b"..###..###..",
    b"..###..###..",
    b"##.######.##",
    b"..#.####.#..",
    b".###.##.###.",
    b"..#.#..#.#..",
    b"....#..#....",
];

/// A Talavera tile at a frame's corner, 9 x 9: a square with a lozenge in it.
const TILE: [&[u8; 9]; 9] = [
    b"#########",
    b"#.......#",
    b"#...#...#",
    b"#..###..#",
    b"#.##.##.#",
    b"#..###..#",
    b"#...#...#",
    b"#.......#",
    b"#########",
];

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

/// The marigold mark, 12 `px` squares a side.
pub fn marigold(host: &mut dyn Host, x: i32, y: i32, px: i32, gray: i32) {
    draw_art(host, &MARIGOLD, x, y, px, gray);
}

/// A double rule across `w` from (x, y): two lines `t` thick, `t` apart. Returns its height.
pub fn rule(host: &mut dyn Host, x: i32, y: i32, w: i32, t: i32, gray: i32) -> i32 {
    let t = t.max(1);
    host.fill_rect(x, y, w, t, gray);
    host.fill_rect(x, y + 2 * t, w, t, gray);
    3 * t
}

// ---- the ornate frame ----

/// The frame's design pixel for a body: a four-hundredth of its short side, 2 to 6 px, so the frame is as crisp
/// (whole pixels) and as heavy at every size.
pub fn frame_unit(w: i32, h: i32) -> i32 {
    (w.min(h) / 400).clamp(2, 6)
}

/// How far the frame reaches inside its rectangle: the rules (5 units) and the scallops (2).
pub const fn frame_inner(u: i32) -> i32 {
    7 * u
}

/// How far the marigolds at the middle of the top and the foot stand out of the frame's rectangle (with their ring
/// of paper).
pub const fn frame_outer(u: i32) -> i32 {
    5 * u
}

/// The ornate frame along the inside of `r` in ink on paper, `u` its design pixel (`frame_unit`): the thick rule
/// (2 units) at the edge, the thin one (1 unit) 2 units in, a Talavera tile at each corner, a fringe of papel picado
/// scallops hanging from the thin rule at the top and standing on it at the foot, and a marigold over the middle
/// of the top and of the foot (reaching `frame_outer` out of `r`). Every rectangle is pure ink or paper, and none
/// depends on anything but `r` and `u`, so a pass that moves the focus inside leaves the frame's pixels as they
/// were. Returns how many rectangles it drew.
pub fn frame(host: &mut dyn Host, r: Rect, u: i32, ink: i32, paper: i32) -> usize {
    frame_with(host, r, u, ink, paper, true)
}

/// The ornate frame (`frame`), its corner tiles left out without `tiles`: a screen border's corner ornament takes
/// the corners (`render::border::draw_corners`), over the rules, which run on into the corners.
pub fn frame_with(host: &mut dyn Host, r: Rect, u: i32, ink: i32, paper: i32, tiles: bool) -> usize {
    let u = u.max(1);
    if r.w < 24 * u || r.h < 24 * u {
        host.outline_rect(r.x, r.y, r.w, r.h, u, ink);
        return 1;
    }
    let mut n = 0;
    host.outline_rect(r.x, r.y, r.w, r.h, 2 * u, ink);
    host.outline_rect(r.x + 4 * u, r.y + 4 * u, r.w - 8 * u, r.h - 8 * u, u, ink);
    n += 2;
    // The scallops: a tooth 5 units wide and a step 3 wide under (over, at the foot) it, 8 units apart, from tile
    // to tile, the middle left to the marigold.
    let tile = 9 * u;
    let mid = r.x + r.w / 2;
    let medal = 12 * u;
    let (first, last) = (r.x + tile + u, r.right() - tile - u);
    let teeth = ((last - first + 3 * u) / (8 * u)).max(0);
    // (the row of teeth centred between the tiles)
    let x0 = first + (last - first - (teeth * 8 * u - 3 * u)) / 2;
    for k in 0..teeth {
        let tx = x0 + k * 8 * u;
        if tx + 5 * u > mid - medal / 2 - u && tx < mid + medal / 2 + u {
            continue;
        }
        let (top, foot) = (r.y + 5 * u, r.bottom() - 5 * u);
        host.fill_rect(tx, top, 5 * u, u, ink);
        host.fill_rect(tx + u, top + u, 3 * u, u, ink);
        host.fill_rect(tx, foot - u, 5 * u, u, ink);
        host.fill_rect(tx + u, foot - 2 * u, 3 * u, u, ink);
        n += 4;
    }
    // The corner tiles, on paper that cuts the rules.
    let corners =
        [(r.x, r.y), (r.right() - tile, r.y), (r.x, r.bottom() - tile), (r.right() - tile, r.bottom() - tile)];
    for (tx, ty) in corners.into_iter().filter(|_| tiles) {
        host.fill_rect(tx, ty, tile, tile, paper);
        n += 1 + draw_art(host, &TILE, tx, ty, u, ink);
    }
    // The marigolds, on a paper ring, over the middle of the top and the foot.
    for cy in [r.y + 5 * u / 2, r.bottom() - 5 * u / 2] {
        let (mx, my) = (mid - medal / 2, cy - medal / 2);
        host.fill_rect(mx - u, my - u, medal + 2 * u, medal + 2 * u, paper);
        n += 1 + draw_art(host, &MARIGOLD, mx, my, u, ink);
    }
    n
}

// ---- the wallpapers ----

/// The most motifs a wallpaper draws in one pass, whatever the body: with at most three rectangles each, a
/// wallpaper stays under 900 of the pass's commands (DESIGN.md 2.6, 8.8).
pub const WALLPAPER_MOTIFS: usize = 300;
/// The most rectangles a motif takes.
pub const MOTIF_RECTS: usize = 3;

/// The distance between motifs for a body: an eleventh of its short side, or more when the body's area would hold
/// more than about 200 motifs.
pub fn motif_step(w: i32, h: i32) -> i32 {
    let (w, h) = (w.max(1) as i64, h.max(1) as i64);
    let by_area = (((w * h) / 200) as f64).sqrt().ceil() as i64;
    (w.min(h) / 11).max(by_area).max(24) as i32
}

/// A wallpaper over the body `w` x `h` in `gray`, a motif wherever its square keeps clear of every rectangle in
/// `clear` (the centred block and its frame, the screen border's band) and inside the body, and so do its mirror
/// images across the body's middles. Returns how many rectangles it drew (at most `WALLPAPER_MOTIFS *
/// MOTIF_RECTS`).
pub fn wallpaper(host: &mut dyn Host, kind: Wallpaper, w: i32, h: i32, clear: &[Rect], gray: i32, paper: i32) -> usize {
    if kind == Wallpaper::None {
        return 0;
    }
    let step = motif_step(w, h);
    // (the motif's design pixel)
    let m = (step / 24).max(2);
    // Half-drop rows (each other column half a step lower) for the flowers, candles and petals; the tiles and the
    // strings of flags stand in straight rows.
    let drop = !matches!(kind, Wallpaper::Talavera | Wallpaper::PapelPicado);
    // The grid is centred on the body: a motif at its middle, and in a half-drop column the rows half a step below
    // and above it, then a step apart, so they mirror (a step an odd number of px long has no exact half).
    let (mid_x, mid_y) = (w / 2, h / 2);
    let at = |col: i32, row: i32| {
        let cy = match (drop && col.rem_euclid(2) == 1, row >= 0) {
            (true, true) => mid_y + step / 2 + row * step,
            (true, false) => mid_y - step / 2 + (row + 1) * step,
            (false, _) => mid_y + row * step,
        };
        (mid_x + col * step, cy)
    };
    // (what the motif draws, and around it a quarter of a step of room each way, so no motif touches a block; a
    // flag's string reaches its neighbours', so the strings run on)
    let (reach, pad) = if kind == Wallpaper::PapelPicado { (step / 2, m) } else { (3 * m, step / 4) };
    let body = Rect::new(0, 0, w, h);
    let keeps_clear = |col: i32, row: i32| {
        let (cx, cy) = at(col, row);
        let drawn = Rect::new(cx - reach, cy - 3 * m, 2 * reach, 6 * m);
        let room = Rect::new(drawn.x - pad, drawn.y - step / 4, drawn.w + 2 * pad, drawn.h + 2 * (step / 4));
        body.holds(&drawn) && !clear.iter().any(|c| c.overlaps(&room))
    };
    let cols = w / 2 / step + 1;
    let rows = h / 2 / step + 2;
    let mut motifs = 0;
    let mut n = 0;
    'grid: for row in -rows..=rows {
        for col in -cols..=cols {
            // A motif is drawn only where its mirror images keep clear too: the same row on the other side, and the
            // row that mirrors it on the other side of the middle (a half-drop column's counted from its first row
            // below the middle). The pattern is then the same on all four sides of a centred block, which a block
            // an odd number of px across, half a px off the body's middle, would otherwise break by a motif on one
            // side.
            let flip = if drop && col.rem_euclid(2) == 1 { -row - 1 } else { -row };
            if ![(col, row), (-col, row), (col, flip), (-col, flip)].into_iter().all(|(c, r)| keeps_clear(c, r)) {
                continue;
            }
            if motifs >= WALLPAPER_MOTIFS {
                break 'grid;
            }
            motifs += 1;
            let (cx, cy) = at(col, row);
            n += motif(host, kind, cx, cy, m, step, (col + row).rem_euclid(2), gray, paper);
        }
    }
    n
}

/// One motif centred at (cx, cy), `m` its design pixel: at most `MOTIF_RECTS` rectangles.
#[allow(clippy::too_many_arguments)]
fn motif(
    host: &mut dyn Host,
    kind: Wallpaper,
    cx: i32,
    cy: i32,
    m: i32,
    step: i32,
    k: i32,
    gray: i32,
    paper: i32,
) -> usize {
    match kind {
        Wallpaper::None => 0,
        // A small cempasúchil: a cross of petals around a paper heart.
        Wallpaper::Marigolds => {
            host.fill_rect(cx - 2 * m, cy - m, 4 * m, 2 * m, gray);
            host.fill_rect(cx - m, cy - 2 * m, 2 * m, 4 * m, gray);
            host.fill_rect(cx - m / 2, cy - m / 2, m, m, paper);
            3
        }
        // Strings of cut-paper flags: the string across the step, a flag hung from it with its notch cut out.
        Wallpaper::PapelPicado => {
            let t = (m / 3).max(1);
            host.fill_rect(cx - step / 2, cy - 2 * m, step, t, gray);
            host.fill_rect(cx - 3 * m / 2, cy - 2 * m, 3 * m, 4 * m, gray);
            host.fill_rect(cx - m / 2, cy + m, m, m, paper);
            3
        }
        // A candle: a stout body, and a gap above it (the wick) a flame that narrows to its tip.
        Wallpaper::Candles => {
            let tip = (m / 2).max(1);
            host.fill_rect(cx - m, cy - m / 2, 2 * m, 3 * m + m / 2, gray);
            host.fill_rect(cx - m / 2, cy - 2 * m, m, m, gray);
            host.fill_rect(cx - m / 2 + (m - tip) / 2, cy - 3 * m, tip, m, gray);
            3
        }
        // Tiles: a square and its dot.
        Wallpaper::Talavera => {
            host.outline_rect(cx - 2 * m, cy - 2 * m, 4 * m, 4 * m, (m / 2).max(1), gray);
            host.fill_rect(cx - m / 2, cy - m / 2, m, m, gray);
            2
        }
        // A fallen petal: three squares overlapping on a diagonal, a slanted leaf, leaning one way and the other.
        Wallpaper::Petals => {
            for i in 0..3 {
                let x = if k == 0 { cx - 2 * m + i * m } else { cx - i * m };
                host.fill_rect(x, cy - i * m, 2 * m, 2 * m, gray);
            }
            3
        }
    }
}

/// A motif's box: (left, top, right, bottom). For the tests.
#[cfg(test)]
pub(crate) type MotifBox = (i32, i32, i32, i32);

/// Each motif's box in a pass's commands of a wallpaper of `kind` drawn in `gray` (its rectangles in that gray, a
/// motif's together). For the tests.
#[cfg(test)]
pub(crate) fn motif_boxes(commands: &[crate::abi::Cmd], kind: Wallpaper, gray: i32) -> Vec<MotifBox> {
    use crate::abi::Cmd;
    // (the rectangles of a motif in the wallpaper's gray: a marigold's heart and a flag's notch are paper)
    let per = match kind {
        Wallpaper::Candles | Wallpaper::Petals => 3,
        _ => 2,
    };
    let grays: Vec<MotifBox> = commands
        .iter()
        .filter_map(|c| match *c {
            Cmd::FillRect { x, y, w, h, gray: g } | Cmd::OutlineRect { x, y, w, h, gray: g, .. } if g == gray => {
                Some((x, y, x + w, y + h))
            }
            _ => None,
        })
        .collect();
    let union = |b: MotifBox, r: &MotifBox| (b.0.min(r.0), b.1.min(r.1), b.2.max(r.2), b.3.max(r.3));
    grays.chunks(per).map(|m| m.iter().fold((i32::MAX, i32::MAX, i32::MIN, i32::MIN), union)).collect()
}

/// The motifs in `boxes` (`motif_boxes`) whose mirror image across a middle of the body `w` x `h` has no motif:
/// each with "left and right" or "above and below". A box's middle counts by twice its value, so a half px counts:
/// a motif or a body an odd number of px across has no exact middle, and its mirror stands a px off. For the tests.
#[cfg(test)]
pub(crate) fn unmirrored(boxes: &[MotifBox], w: i32, h: i32) -> Vec<(MotifBox, &'static str)> {
    let mut out = Vec::new();
    for &b in boxes {
        let across = boxes.iter().any(|o| (o.1, o.3) == (b.1, b.3) && (2 * w - (b.0 + b.2) - (o.0 + o.2)).abs() <= 2);
        let down = boxes.iter().any(|o| (o.0, o.2) == (b.0, b.2) && (2 * h - (b.1 + b.3) - (o.1 + o.3)).abs() <= 2);
        if !across {
            out.push((b, "left and right"));
        }
        if !down {
            out.push((b, "above and below"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::{Cmd, RecHost};

    #[test]
    fn the_marigold_is_symmetric_and_pure() {
        for row in MARIGOLD {
            let mut m = *row;
            m.reverse();
            assert_eq!(&m, row);
            assert!(row.iter().all(|&b| b == b'#' || b == b'.'));
        }
        for (r, row) in MARIGOLD.iter().enumerate() {
            assert_eq!(*row, MARIGOLD[11 - r], "row {r} mirrors row {}", 11 - r);
        }
        let mut h = RecHost::new(400, 400);
        marigold(&mut h, 0, 0, 8, 0);
        assert!(h.commands.iter().all(|c| matches!(c, Cmd::FillRect { gray: 0, .. })));
        // (every ink pixel covered once: the rectangles' areas add up to the art's)
        let ink: usize = MARIGOLD.iter().map(|r| r.iter().filter(|&&b| b == b'#').count()).sum();
        let area: i32 = h.commands.iter().map(|c| if let Cmd::FillRect { w, h, .. } = c { w * h } else { 0 }).sum();
        assert_eq!(area, ink as i32 * 64);
        assert!(h.commands.len() <= 32, "{}", h.commands.len());
    }

    /// The frame is pure ink and paper, inside its rectangle but for the marigolds' `frame_outer`, and a few
    /// hundred rectangles at most at the largest panel there is.
    #[test]
    fn the_frame_is_pure_inside_and_bounded() {
        for (w, h) in [(1920, 2560), (1860, 2480), (1404, 1872), (2480, 1860), (1200, 900), (600, 400)] {
            let u = frame_unit(w, h);
            let r = Rect::new(60, 80, w - 120, h - 160);
            let mut host = RecHost::new(w, h);
            let n = frame(&mut host, r, u, 0, 255);
            assert_eq!(n, host.commands.len());
            assert!(n <= 400, "{w}x{h}: {n}");
            let out = frame_outer(u);
            let reach = Rect::new(r.x - out, r.y - out, r.w + 2 * out, r.h + 2 * out);
            for c in &host.commands {
                let (x, y, cw, ch, gray) = match *c {
                    Cmd::FillRect { x, y, w, h, gray } | Cmd::OutlineRect { x, y, w, h, gray, .. } => {
                        (x, y, w, h, gray)
                    }
                    ref other => panic!("{other:?}"),
                };
                assert!(gray == 0 || gray == 255, "{w}x{h}: {c:?}");
                assert!(reach.holds(&Rect::new(x, y, cw, ch)), "{w}x{h}: {c:?} outside {reach:?}");
            }
        }
    }

    /// Every wallpaper at every size, the largest the kit has and odd shapes too, keeps under its share of the
    /// pass (300 motifs of 3 rectangles), draws nothing on what it keeps clear, and stays in the body.
    #[test]
    fn wallpapers_stay_within_their_share_and_clear_of_the_block() {
        use game_play::settings::Wallpaper as W;
        let mut worst = 0;
        for (w, h) in [
            (1920, 2560),
            (2560, 1920),
            (1860, 2480),
            (1404, 1872),
            (1200, 900),
            (4096, 4096),
            (4096, 300),
            (300, 4096),
        ] {
            let block = Rect::new(w / 4, h / 4, w / 2, h / 2);
            for kind in [W::Marigolds, W::PapelPicado, W::Candles, W::Talavera, W::Petals] {
                let mut host = RecHost::new(w, h);
                let n = wallpaper(&mut host, kind, w, h, &[block], 170, 255);
                assert_eq!(n, host.commands.len());
                assert!(n <= WALLPAPER_MOTIFS * MOTIF_RECTS, "{kind:?} {w}x{h}: {n}");
                assert!(n > 0, "{kind:?} {w}x{h} drew nothing");
                worst = worst.max(n);
                for c in &host.commands {
                    let (x, y, cw, ch) = match *c {
                        Cmd::FillRect { x, y, w, h, .. } | Cmd::OutlineRect { x, y, w, h, .. } => (x, y, w, h),
                        ref other => panic!("{other:?}"),
                    };
                    let r = Rect::new(x, y, cw, ch);
                    assert!(!block.overlaps(&r), "{kind:?} {w}x{h}: {c:?} on the block");
                    assert!(Rect::new(0, 0, w, h).holds(&r), "{kind:?} {w}x{h}: {c:?} outside");
                }
                assert!(host.fuel < 400_000, "{kind:?} {w}x{h}: {}", host.fuel);
            }
        }
        let mut none = RecHost::new(100, 100);
        assert_eq!(wallpaper(&mut none, W::None, 100, 100, &[], 170, 255), 0);
        println!("the busiest wallpaper: {worst} rectangles");
    }

    /// The pattern is centred on the body: around a centred block every motif has its mirror images' places filled,
    /// left and right and above and below, as many rows above the block as under it. Also around a block an odd
    /// number of px across or tall, which `ui::block` sets half a px off the body's middle (the bordered Title at
    /// 1404 x 1872, 1,305 px tall with its ornaments, drew a row more under it than over it), inside a screen
    /// border's band too.
    #[test]
    fn wallpapers_are_centred_on_the_body() {
        use game_play::settings::Wallpaper as W;
        for (w, h) in [(1920, 2560), (1860, 2480), (1404, 1872), (2480, 1860), (1200, 900), (1201, 901), (777, 1111)] {
            for (bw, bh, band) in [
                (w / 2, h / 2, 0),
                (w / 2 + 1, h / 2 + 1, 0),
                (w / 2 + 1, h / 2 + 1, 80),
                ((w * 5 / 6) | 1, (h * 7 / 10) | 1, 80),
                ((w * 5 / 6) & !1, (h * 7 / 10) & !1, 100),
            ] {
                // (centred as `ui::block` centres a frame, the band as `ui::wall_clear` keeps it clear)
                let block = Rect::new((w - bw) / 2, (h - bh) / 2, bw, bh);
                let clear = [
                    block,
                    Rect::new(0, 0, w, band),
                    Rect::new(0, h - band, w, band),
                    Rect::new(0, 0, band, h),
                    Rect::new(w - band, 0, band, h),
                ];
                for kind in [W::Marigolds, W::PapelPicado, W::Candles, W::Talavera, W::Petals] {
                    let mut host = RecHost::new(w, h);
                    wallpaper(&mut host, kind, w, h, &clear, 170, 255);
                    let boxes = motif_boxes(&host.commands, kind, 170);
                    let what = format!("{kind:?} {w}x{h} around {block:?} in a band of {band}");
                    assert!(boxes.len() >= 2 || bh > h * 2 / 3, "{what}: {} motifs", boxes.len());
                    let off = unmirrored(&boxes, w, h);
                    assert!(off.is_empty(), "{what}: {} with no mirror image, the first {:?}", off.len(), off[0]);
                    // (and as many over the body's middle as under it, the row on the middle aside)
                    let above = boxes.iter().filter(|b| b.1 + b.3 < h - 2).count();
                    let below = boxes.iter().filter(|b| b.1 + b.3 > h + 2).count();
                    assert_eq!(above, below, "{what}: {above} motifs over the middle, {below} under it");
                }
            }
        }
    }
}
