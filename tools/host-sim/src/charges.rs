//! What the host's work for each import takes from a call's budget: Grimoire's `apphost.rs` charges and
//! `kithost.rs` charge functions, number for number (docs/APPS.md and docs/KIT.md, "What a call's budget pays
//! for"). The simulator takes them from the same budget wasmi counts the module's instructions in, so a pass
//! costs here what it costs on a device, up to the widths of the simulator's font.

use crate::geom::{drawn, in_body, line_in_reach, rect_from_points, Rect};

/// A call's budget (APPS.md, Limits).
pub const CALL_FUEL: u64 = 30_000_000;

pub const CHARGE_CALL: u64 = 500;
pub const CHARGE_FILL_PX: u64 = 32;
pub const CHARGE_EDGE_PX: u64 = 2;
pub const CHARGE_CORNER: i64 = 32;
pub const CHARGE_LINE_ROW: u64 = 16;
pub const CHARGE_TEXT: u64 = 32;
pub const CHARGE_TALL_PX: u64 = 64;
pub const CHARGE_BOLD: u64 = 128;
pub const CHARGE_ICON_PX: u64 = 2;
pub const CHARGE_SQUARE: u64 = 16;
pub const CHARGE_SQUARE_BYTES: u64 = 256;
pub const CHARGE_LABEL_PX: i64 = 48;
pub const CHARGE_SMALL_ICON_PX: i64 = 64;
pub const CHARGE_SWITCH: u64 = 30_000;
pub const CHARGE_MEASURE: u64 = 32;
pub const CHARGE_BYTE: u64 = 4;
pub const CHARGE_COPY_BYTES: u64 = 4;
pub const CHARGE_SYSTEM: u64 = 20_000;
pub const CHARGE_REQUEST: u64 = 7_500_000;
/// The kit's own: a text broken into lines (WRAP, `text_lines`) and `measure_height`, for each byte.
pub const KIT_CHARGE_WRAP: u64 = 384;
pub const KIT_CHARGE_MEASURE_LINES: u64 = 1024;

/// The greatest text height and icon side the host draws at (APPS.md, Limits).
pub const TEXT_PX_MAX: i64 = 768;
pub const ICON_PX_MAX: i64 = 1024;

/// A text's face (`grimoire.text`'s `face`; the kit's roles map onto these).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Regular,
    Bold,
    Title,
    Caps,
    Fixed,
    FixedBold,
}

impl Face {
    /// `grimoire.text`'s face number: 0 regular, 1 bold, 2 title, 3 caps, 4 fixed, 5 fixed bold.
    pub fn of(v: i32) -> Face {
        match v {
            1 => Face::Bold,
            2 => Face::Title,
            3 => Face::Caps,
            4 => Face::Fixed,
            5 => Face::FixedBold,
            _ => Face::Regular,
        }
    }
}

/// `wasmhost::TextCharge::of` with the app host's numbers: for each byte, 32 for each pixel of the height up to
/// 64, by the square above; and 16 for the square of the bytes, counted to `square_max`.
pub fn text_charge(bytes: usize, px: i64, square_max: u64) -> u64 {
    let (n, h) = (bytes as u64, px.clamp(1, TEXT_PX_MAX) as u64);
    let m = n.min(square_max);
    n * h * h.max(CHARGE_TALL_PX) * CHARGE_TEXT / CHARGE_TALL_PX + CHARGE_SQUARE * m * m
}

/// A text of `bytes` bytes drawn `px` high in `face` (`kithost::drawn_text_charge`): a part of a pixel counts as
/// one, and a face that may be printed over pays the cube of its height over 128 more for each byte.
pub fn drawn_text_charge(bytes: usize, px: f32, face: Face) -> u64 {
    let h = (px.ceil() as i64).clamp(1, TEXT_PX_MAX);
    let n = text_charge(bytes, h, 0);
    match face {
        Face::Bold | Face::Title | Face::Caps => n + bytes as u64 * (h * h * h) as u64 / CHARGE_BOLD,
        _ => n,
    }
}

/// A text cut short to fit its room: the square of its bytes, counted to 256.
pub fn cut_text_charge(bytes: usize) -> u64 {
    let m = (bytes as u64).min(CHARGE_SQUARE_BYTES);
    CHARGE_SQUARE * m * m
}

/// A text fitted on up to two lines (FIT): the square of all its bytes.
pub fn fit_text_charge(bytes: usize) -> u64 {
    CHARGE_SQUARE * bytes as u64 * bytes as u64
}

/// A label, caption, value, text or hint of an element: a text 48 px high fitted to its room, its bytes counted
/// in the square to 256 on one line, all of them where it may take two.
pub fn label_charge(bytes: usize, two_lines: bool) -> u64 {
    text_charge(bytes, CHARGE_LABEL_PX, if two_lines { u64::MAX } else { CHARGE_SQUARE_BYTES })
}

/// An icon `side` pixels each way (1 to 1,024): by the square of its side.
pub fn icon_charge(side: i64) -> u64 {
    let s = side.clamp(1, ICON_PX_MAX) as u64;
    s * s * CHARGE_ICON_PX
}

/// An icon as large as the smaller side of `r` as drawn, or its `part`th.
pub fn icon_in(body: (i32, i32), r: Rect, part: i32) -> u64 {
    let r = drawn(body, r);
    icon_charge((r.w.min(r.h) / part) as i64)
}

/// How far from its sides an element with round ends is worked out pixel by pixel (`kithost::round_end`).
pub fn round_end(body: (i32, i32), r: Rect) -> i64 {
    let r = drawn(body, r);
    (r.w.min(r.h).max(0) / 2) as i64 + CHARGE_CORNER
}

/// One frame of a shape (`kithost::shape_charge`): 1 for every 32 of its pixels inside the body, and 2 for each of
/// those within `edge` of its left and right sides.
pub fn shape_charge(body: (i32, i32), r: Rect, edge: i64) -> u64 {
    let Some(r) = in_body(body, r) else { return 0 };
    let (w, h) = (r.w as u64, r.h as u64);
    w * h / CHARGE_FILL_PX + h * w.min(2 * edge.max(0) as u64) * CHARGE_EDGE_PX
}

/// A line `width` wide (`kithost::line_charge`): for each row of the body it crosses, 16 and 2 for each pixel of
/// its width along that row. Copied from Grimoire at cd1f52b0 (GPL-3.0-or-later, as this repository), `rust/src/kithost.rs`
/// `line_charge`.
pub fn line_charge(body: (i32, i32), x0: f32, y0: f32, x1: f32, y1: f32, width: f32) -> u64 {
    let Some((x0, y0, x1, y1)) = line_in_reach(body, x0, y0, x1, y1) else { return 0 };
    let b = rect_from_points(x0, y0, x1, y1, width * 0.5 + 1.0).intersect(Rect::new(0, 0, body.0, body.1));
    if b.is_empty() {
        return 0;
    }
    let (dx, dy) = ((x1 - x0) as f64, (y1 - y0) as f64);
    let along = if dy != 0.0 {
        ((width as f64 + 1.0) * (dx * dx + dy * dy).sqrt() / dy.abs()).ceil() + 4.0
    } else {
        b.w as f64
    };
    b.h as u64 * (CHARGE_LINE_ROW + (b.w as f64).min(along) as u64 * CHARGE_EDGE_PX)
}

/// Bytes copied as they are: one for every 4.
pub fn copy_charge(bytes: usize) -> u64 {
    bytes as u64 / CHARGE_COPY_BYTES
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each against APPS.md's own sums, worked by hand.

    #[test]
    fn a_rectangle_over_the_body() {
        // "a rectangle over the whole body under the status bar (1860x2402): 500 + 139,616"
        assert_eq!(shape_charge((1860, 2402), Rect::new(0, 0, 1860, 2402), 0), 139_616);
        // (only the part inside the body is paid for)
        assert_eq!(shape_charge((100, 100), Rect::new(90, 90, 64, 64), 0), 100 / 32);
        assert_eq!(shape_charge((100, 100), Rect::new(200, 0, 64, 64), 0), 0);
    }

    #[test]
    fn a_line_of_ninety_letters() {
        // "a line of 90 letters 34 px high: 90 x 34 x 32 + 500 = 98,420"
        assert_eq!(drawn_text_charge(90, 34.0, Face::Regular), 90 * 34 * 32);
        // (a part of a pixel counts as one)
        assert_eq!(drawn_text_charge(1, 33.2, Face::Regular), 34 * 32);
    }

    #[test]
    fn a_clock_400_px_high() {
        // "5 x 400 x 400 / 2 + 500 = 400,500 in the regular face, and 5 x 400 x 400 x 400 / 128 = 2,500,000 more in
        // the bold one"
        assert_eq!(drawn_text_charge(5, 400.0, Face::Regular), 400_000);
        assert_eq!(drawn_text_charge(5, 400.0, Face::Bold), 400_000 + 2_500_000);
        assert_eq!(drawn_text_charge(5, 400.0, Face::FixedBold), 400_000);
        // (a height over 768 px is paid as 768)
        assert_eq!(drawn_text_charge(1, 5_000.0, Face::Regular), 768 * 768 / 2);
    }

    #[test]
    fn a_key_with_a_label() {
        // "a key of 160x160 with a label of 3 bytes: 500 + 3 x (800 + 20,480) + 3 x 48 x 32 + 16 x 9 = 69,092": three
        // frames of 800 by area and 20,480 within 32 px of the sides, and the label on two lines.
        let frame = shape_charge((1860, 2480), Rect::new(0, 0, 160, 160), CHARGE_CORNER);
        assert_eq!(frame, 800 + 20_480);
        assert_eq!(label_charge(3, true), 3 * 48 * 32 + 16 * 9);
        assert_eq!(500 + 3 * frame + label_charge(3, true), 69_092);
    }

    #[test]
    fn a_row_with_an_icon_and_a_switch() {
        // "a row 1,740 px wide and 120 high with an icon, a switch and a label of 20 bytes: about 97,700"
        let n = 500
            + shape_charge((1860, 2480), Rect::new(60, 0, 1740, 120), CHARGE_CORNER)
            + icon_charge(CHARGE_SMALL_ICON_PX)
            + CHARGE_SWITCH
            + label_charge(20, true);
        assert_eq!(n, 500 + (6_525 + 15_360) + 8_192 + 30_000 + (30_720 + 6_400));
        assert_eq!(n, 97_697);
    }

    #[test]
    fn icons_by_the_square_of_their_side() {
        // "an icon of 96 px: 500 + 96 x 96 x 2 = 18,932"
        assert_eq!(icon_charge(96), 18_432);
        assert_eq!(icon_charge(5_000), 1024 * 1024 * 2);
        assert_eq!(icon_charge(-3), 2);
        assert_eq!(icon_in((1860, 2480), Rect::new(0, 0, 300, 96), 1), 18_432);
        assert_eq!(icon_in((1860, 2480), Rect::new(0, 0, 96, 96), 2), 48 * 48 * 2);
    }

    #[test]
    fn texts_fitted_and_cut() {
        assert_eq!(cut_text_charge(10), 1_600);
        assert_eq!(cut_text_charge(1_000), 16 * 256 * 256);
        assert_eq!(fit_text_charge(300), 16 * 300 * 300);
        assert_eq!(label_charge(300, false), 300 * 48 * 32 + 16 * 256 * 256);
        assert_eq!(label_charge(300, true), 300 * 48 * 32 + 16 * 300 * 300);
    }

    #[test]
    fn round_ends_and_lines() {
        // (a chip 300 x 88: its ends worked out within 44 + 32 px of each side)
        assert_eq!(round_end((1860, 2480), Rect::new(0, 0, 300, 88)), 76);
        assert_eq!(shape_charge((1860, 2480), Rect::new(0, 0, 300, 88), 76), 300 * 88 / 32 + 88 * 152 * 2);
        // A level line 100 px long and 2 wide: its box is 105 x 5 (the width's half and a pixel more on every
        // side, both ends counted), and each of its 5 rows is paid 16 and 2 for each of its 105 pixels.
        assert_eq!(line_charge((1000, 1000), 10.0, 10.0, 110.0, 10.0, 2.0), 5 * (16 + 105 * 2));
        // A slanting one is paid for its width along each row, not the box's: from (0, 0) to (100, 50), 2 wide,
        // the box is 105 x 55 (103 x 53 of it in the body), and along a row the line is ceil(3 x 111.8 / 50) + 4
        // = 11 px.
        assert_eq!(line_charge((1000, 1000), 0.0, 0.0, 100.0, 50.0, 2.0), 53 * (16 + 11 * 2));
        assert_eq!(line_charge((1000, 1000), f32::NAN, 0.0, 1.0, 1.0, 1.0), 0);
        assert_eq!(copy_charge(4_097), 1_024);
    }
}
