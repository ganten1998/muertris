//! The package kit's sizes and layout rules in the Gothic theme (docs/KIT.md, Metrics, Text, Elements), and the
//! simulator's answers where Grimoire's come from its fonts: a line's height and a text's width follow the
//! simulator's own font (font.rs), so what the app lays out with matches what the frame shows.
//!
//! The metric ids (`M_*`) and text roles (`ROLE_*`) are copied from Grimoire at `cd1f52b0` (`rust/src/kithost.rs`,
//! GPL-3.0-or-later, as this repository).

use crate::charges::Face;
use crate::font;

pub const M_TEXT_BODY: i32 = 1;
pub const M_TEXT_SMALL: i32 = 2;
pub const M_TEXT_TITLE: i32 = 3;
pub const M_TEXT_DISPLAY: i32 = 4;
pub const M_LINE_BODY: i32 = 5;
pub const M_LINE_SMALL: i32 = 6;
pub const M_LINE_TITLE: i32 = 7;
pub const M_LINE_DISPLAY: i32 = 8;
pub const M_LINE_MONO: i32 = 9;
/// The least time the host lets an app ask for a pass at (Grimoire #542, after `cd1f52b0`): answered by the host's
/// options (`HostState::redraw_min`), -1 by default as `cd1f52b0` answers it.
pub const M_REDRAW_MIN: i32 = 52;
/// Whether a key's pass is refreshed fast while the app animates, and whether the clean waits for the app's next pass:
/// answered by which Grimoire the options name (`refresh::Grimoire`), -1 on an older one.
pub const M_KEYS_FAST: i32 = 50;
pub const M_HOLDS_CLEAN: i32 = 53;

/// Gothic's sizes (KIT.md, Metrics).
pub const TEXT_BODY: i32 = 44;
pub const TEXT_SMALL: i32 = 34;
pub const TEXT_TITLE: i32 = 64;
pub const TEXT_DISPLAY: i32 = 112;
pub const ROW_H: i32 = 118;
pub const ROW_MIN_H: i32 = 90;
pub const BUTTON_H: i32 = 96;
pub const CHIP_H: i32 = 88;
pub const FIELD_H: i32 = 112;
pub const ICON: i32 = 60;
pub const ICON_BUTTON: i32 = 96;
pub const TOUCH_MIN: i32 = 90;
pub const HEADER_H: i32 = 150;
pub const SELECT_H: i32 = 88;
pub const MARGIN: i32 = 50;
pub const GAP: i32 = 24;
pub const ROW_GAP: i32 = 16;
pub const PAD: i32 = 30;
pub const RADIUS: i32 = 16;
pub const LINE: i32 = 3;
pub const GRAY_MUTED: i32 = 100;
pub const GRAY_DISABLED: i32 = 170;
pub const GRAY_RULE: i32 = 140;
/// The status bar at its medium size, when an app shows it.
pub const STATUS_BAR_H: i32 = 78;
/// A pager's arrows, each (Settings' `ui_row_pager_button`), and the strip a paged list keeps for them.
pub const PAGER_W: i32 = 130;
pub const PAGER_H: i32 = 90;
pub const PAGER_STRIP: i32 = 110;

pub const ROLE_BODY: i32 = 0;
pub const ROLE_SMALL: i32 = 1;
pub const ROLE_LABEL: i32 = 2;
pub const ROLE_CAPTION: i32 = 3;
pub const ROLE_TITLE: i32 = 4;
pub const ROLE_MONO: i32 = 5;
pub const ROLE_MONO_SMALL: i32 = 6;
pub const ROLE_DISPLAY: i32 = 7;

pub const FLAG_ALIGN: i32 = 3;
pub const FLAG_WRAP: i32 = 4;
pub const FLAG_FIT: i32 = 8;

/// A role's face and size; another role is BODY.
pub fn role_face(role: i32) -> (Face, f32) {
    match role {
        ROLE_SMALL => (Face::Regular, TEXT_SMALL as f32),
        ROLE_LABEL => (Face::Bold, TEXT_BODY as f32),
        ROLE_CAPTION => (Face::Bold, TEXT_SMALL as f32),
        ROLE_TITLE => (Face::Title, TEXT_TITLE as f32),
        ROLE_MONO => (Face::Fixed, TEXT_BODY as f32),
        ROLE_MONO_SMALL => (Face::Fixed, TEXT_SMALL as f32),
        ROLE_DISPLAY => (Face::Title, TEXT_DISPLAY as f32),
        _ => (Face::Regular, TEXT_BODY as f32),
    }
}

/// The gray of a tone: ink, muted, disabled, paper.
pub fn tone_gray(tone: i32) -> u8 {
    match tone {
        1 => GRAY_MUTED as u8,
        2 => GRAY_DISABLED as u8,
        3 => 255,
        _ => 0,
    }
}

/// The kit's metric `id` for a body of `body` under a status bar `status_bar_h` high; -1 for an id level 1 does
/// not have.
pub fn metric(id: i32, body: (i32, i32), status_bar_h: i32) -> i32 {
    let line = |role: i32| font::line_h(role_face(role).1);
    match id {
        M_TEXT_BODY => TEXT_BODY,
        M_TEXT_SMALL => TEXT_SMALL,
        M_TEXT_TITLE => TEXT_TITLE,
        M_TEXT_DISPLAY => TEXT_DISPLAY,
        M_LINE_BODY => line(ROLE_BODY),
        M_LINE_SMALL => line(ROLE_SMALL),
        M_LINE_TITLE => line(ROLE_TITLE),
        M_LINE_DISPLAY => line(ROLE_DISPLAY),
        M_LINE_MONO => line(ROLE_MONO),
        10 => ROW_H,
        11 | 17 => ROW_MIN_H,
        12 => BUTTON_H,
        13 => CHIP_H,
        14 => FIELD_H,
        15 => ICON,
        16 => ICON_BUTTON,
        18 => HEADER_H,
        19 => SELECT_H,
        20 => MARGIN,
        21 => GAP,
        22 => ROW_GAP,
        23 => PAD,
        24 => RADIUS,
        25 => LINE,
        30 => 1000,
        31 => 300,
        // (Gothic, and Gothic's faces)
        32 => 0,
        33 => 5,
        34 => status_bar_h,
        35 => -1,
        36 => body.0,
        37 => body.1,
        40 => 0,
        41 => 255,
        42 => GRAY_MUTED,
        43 => GRAY_DISABLED,
        44 => GRAY_RULE,
        _ => -1,
    }
}

/// A text broken into lines for a width `w`: at its own line breaks, then as many whole words as fit each line,
/// and a word wider than the line between its characters (KIT.md, WRAP).
pub fn lines(px: f32, text: &str, w: i32) -> Vec<String> {
    let mut out = Vec::new();
    for para in text.split('\n') {
        let mut line = String::new();
        for word in para.split(' ') {
            let joined = if line.is_empty() { word.to_string() } else { format!("{line} {word}") };
            if font::measure(px, &joined) <= w {
                line = joined;
                continue;
            }
            if !line.is_empty() {
                out.push(std::mem::take(&mut line));
            }
            // (a word wider than the line, between its characters)
            let mut piece = String::new();
            for c in word.chars() {
                piece.push(c);
                if font::measure(px, &piece) > w && piece.chars().count() > 1 {
                    piece.pop();
                    out.push(std::mem::take(&mut piece));
                    piece.push(c);
                }
            }
            line = piece;
        }
        out.push(line);
    }
    out
}

/// FIT's one line: the role's size, else the largest smaller one down to the small size that holds the text on
/// one line; None when even the small size does not.
pub fn fit_px(px: f32, text: &str, w: i32) -> Option<f32> {
    let small = (TEXT_SMALL as f32).min(px);
    let mut p = px;
    loop {
        if font::measure(p, text) <= w {
            return Some(p);
        }
        if p <= small {
            return None;
        }
        p = (p - 1.0).max(small);
    }
}

/// The width a button `h` high takes for its label and icon given no width: its label in the bold face, its icon
/// as tall as it, padded at both ends, at least a square (this simulator's measure of Gothic's button).
pub fn button_need_w(h: i32, icon: bool, label: &str) -> i32 {
    let label_w = if label.is_empty() { 0 } else { font::measure(TEXT_BODY as f32, label) };
    let icon_w = if icon { h - 24 } else { 0 };
    let gap = if icon && !label.is_empty() { 18 } else { 0 };
    (label_w + icon_w + gap + 2 * 36).max(h)
}

/// A chip's width given none: its label in the bold face and 78 px, at least 170 (`gui_chip_w`).
pub fn chip_w(label: &str) -> i32 {
    (font::measure(TEXT_BODY as f32, label) + 78).max(170)
}

/// The C's clamp, which Grimoire keeps: `lo` when below it, else `hi` when above it (so `lo` wins a clash).
fn clampi(v: i32, lo: i32, hi: i32) -> i32 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

fn row_fit(h: i32, n: usize, pref_h: i32, min_h: i32) -> (i32, i32, usize) {
    if n == 0 {
        return (pref_h.max(1), ROW_GAP, 1);
    }
    let n = n as i32;
    let min_h = clampi(min_h, 72, pref_h.max(1));
    let mut rh = pref_h.max(1);
    let mut gap = ROW_GAP;
    if n * (rh + gap) > h {
        rh = clampi(h / n - gap, min_h, rh);
    }
    if n * (rh + gap) > h {
        gap = clampi(h / n - rh, 10, gap);
    }
    let per = ((h + gap) / (rh + gap)).max(1) as usize;
    (rh, gap, per)
}

fn row_pages(n: usize, per: usize) -> i32 {
    if n == 0 {
        1
    } else {
        n.div_ceil(per.max(1)) as i32
    }
}

/// `list_page`'s answer, as Settings pages its lists (`ui_row_page_fit`): the rows a page holds, the rows' height,
/// the gap and the pages, each in 16 bits, the first lowest.
pub fn list_page(n: i32, area_h: i32, pref_h: i32, min_h: i32) -> i64 {
    let n = n.clamp(0, 10_000) as usize;
    let (area_h, pref_h, min_h) = (area_h.clamp(0, 32_767), pref_h.clamp(1, 32_767), min_h.clamp(0, 32_767));
    let (mut rh, mut gap, mut per) = row_fit(area_h, n, pref_h, min_h);
    let mut pages = row_pages(n, per);
    if pages > 1 {
        let (rh2, gap2, per2) = row_fit((area_h - PAGER_STRIP).max(1), n, pref_h, min_h);
        (rh, gap, per) = (rh2, gap2, per2);
        pages = row_pages(n, per);
    }
    let field = |v: i64| v.clamp(0, 0xffff);
    field(per as i64) | field(rh as i64) << 16 | field(gap as i64) << 32 | field(pages as i64) << 48
}

/// The character a key types (`key_char`): Grimoire's hardware keyboard, the US layout with Shift (modifier bit 2),
/// or 0 for a key that types none or for any key with Ctrl, Alt or Meta held (bits 1, 4 and 8).
pub fn key_char(code: i32, mods: i32) -> i32 {
    if mods & (1 | 4 | 8) != 0 {
        return 0;
    }
    // (the main block by code from 2 to 53, a zero where a code types nothing: Backspace, Tab, Enter, Ctrl, Shift)
    const PLAIN: &[u8; 52] = b"1234567890-=\0\0qwertyuiop[]\0\0asdfghjkl;'`\0\\zxcvbnm,./";
    const SHIFTED: &[u8; 52] = b"!@#$%^&*()_+\0\0QWERTYUIOP{}\0\0ASDFGHJKL:\"~\0|ZXCVBNM<>?";
    let c = match code {
        2..=53 => (if mods & 2 != 0 { SHIFTED } else { PLAIN })[(code - 2) as usize],
        57 => b' ',
        55 => b'*',
        71..=73 => b'7' + (code - 71) as u8,
        74 => b'-',
        75..=77 => b'4' + (code - 75) as u8,
        78 => b'+',
        79..=81 => b'1' + (code - 79) as u8,
        82 => b'0',
        83 => b'.',
        98 => b'/',
        _ => 0,
    };
    c as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn metrics_are_gothics() {
        let body = (1860, 2480);
        assert_eq!(
            (metric(1, body, 0), metric(4, body, 0), metric(10, body, 0), metric(20, body, 0)),
            (44, 112, 118, 50)
        );
        assert_eq!((metric(36, body, 0), metric(37, body, 0), metric(34, body, 78)), (1860, 2480, 78));
        assert_eq!((metric(26, body, 0), metric(99, body, 0)), (-1, -1));
        assert_eq!(metric(M_LINE_BODY, body, 0), font::line_h(44.0));
    }

    #[test]
    fn a_long_list_is_paged_as_settings_pages_it() {
        let unpack = |v: i64| (v & 0xffff, v >> 16 & 0xffff, v >> 32 & 0xffff, v >> 48 & 0xffff);
        // Eight rows of 118 and gaps of 16 fit in 1,072: one page.
        assert_eq!(unpack(list_page(8, 1_072, 118, 90)), (8, 118, 16, 1));
        // Forty rows in 1,500: paged, so 110 px are kept for the arrows; the rows shrink to 90 and the gaps to 10,
        // and 14 fit a page: three pages.
        assert_eq!(unpack(list_page(40, 1_500, 118, 90)), (14, 90, 10, 3));
        // (a preferred height under the least of 72: the least wins, as Grimoire's clamp has it)
        assert_eq!(unpack(list_page(30, 1_000, 60, 0)).1, 72);
        assert_eq!(unpack(list_page(0, 500, 118, 90)), (1, 118, 16, 1));
    }

    #[test]
    fn wrapping_breaks_at_words_then_letters() {
        // (at 8 px a letter is 6 wide)
        assert_eq!(lines(8.0, "ab cd ef", 30), ["ab cd", "ef"]);
        assert_eq!(lines(8.0, "abcdefgh", 30), ["abcde", "fgh"]);
        assert_eq!(lines(8.0, "a\nb", 300), ["a", "b"]);
        assert_eq!(fit_px(44.0, "abc", 1_000), Some(44.0));
        assert_eq!(fit_px(44.0, "abcdefgh", 8 * 30), Some(40.0));
        assert_eq!(fit_px(44.0, "abcdefghijklmnop", 100), None);
    }

    #[test]
    fn keys_type_the_us_layout() {
        assert_eq!(key_char(30, 0), 'a' as i32);
        assert_eq!(key_char(30, 2), 'A' as i32);
        assert_eq!(key_char(2, 0), '1' as i32);
        assert_eq!(key_char(2, 2), '!' as i32);
        assert_eq!(key_char(57, 0), ' ' as i32);
        assert_eq!(key_char(30, 1), 0);
        assert_eq!(key_char(28, 0), 0);
        assert_eq!(key_char(103, 0), 0);
        assert_eq!((key_char(41, 0), key_char(41, 2), key_char(43, 0), key_char(40, 2)), (96, 126, 92, 34));
    }
}
