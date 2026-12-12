//! The app's own 1-bit pixel digits (DESIGN.md 8.4): a 5 x 7 design grid for 0 to 9 and `:` `.` `/` `-` `x`,
//! merged into runs of rectangles as the ornaments are, so a number that changes during play is pure black and
//! white under a fast refresh (kit text has gray edges).

use crate::abi::Host;
use crate::render::ornaments::draw_art;

/// A glyph: its art (`#` ink) and how many design pixels it moves the pen on (its width and one of space).
struct Glyph {
    art: [&'static [u8; 5]; 7],
    advance: i32,
}

const fn g(art: [&'static [u8; 5]; 7]) -> Glyph {
    Glyph { art, advance: 6 }
}

const fn narrow(art: [&'static [u8; 5]; 7]) -> Glyph {
    Glyph { art, advance: 3 }
}

static DIGITS: [Glyph; 10] = [
    g([b".###.", b"#...#", b"#...#", b"#...#", b"#...#", b"#...#", b".###."]),
    g([b"..#..", b".##..", b"..#..", b"..#..", b"..#..", b"..#..", b".###."]),
    g([b".###.", b"#...#", b"....#", b"...#.", b"..#..", b".#...", b"#####"]),
    g([b"####.", b"....#", b"....#", b".###.", b"....#", b"....#", b"####."]),
    g([b"...#.", b"..##.", b".#.#.", b"#..#.", b"#####", b"...#.", b"...#."]),
    g([b"#####", b"#....", b"####.", b"....#", b"....#", b"#...#", b".###."]),
    g([b".###.", b"#....", b"#....", b"####.", b"#...#", b"#...#", b".###."]),
    g([b"#####", b"....#", b"...#.", b"..#..", b"..#..", b"..#..", b"..#.."]),
    g([b".###.", b"#...#", b"#...#", b".###.", b"#...#", b"#...#", b".###."]),
    g([b".###.", b"#...#", b"#...#", b".####", b"....#", b"....#", b".###."]),
];

static COLON: Glyph = narrow([b".....", b".....", b"##...", b"##...", b".....", b"##...", b"##..."]);
static DOT: Glyph = narrow([b".....", b".....", b".....", b".....", b".....", b"##...", b"##..."]);
static SLASH: Glyph = g([b"....#", b"....#", b"...#.", b"..#..", b".#...", b"#....", b"#...."]);
static DASH: Glyph = g([b".....", b".....", b".....", b"#####", b".....", b".....", b"....."]);
static TIMES: Glyph = g([b".....", b".....", b"#...#", b".#.#.", b"..#..", b".#.#.", b"#...#"]);
static SPACE: Glyph = narrow([b".....", b".....", b".....", b".....", b".....", b".....", b"....."]);

fn glyph(c: u8) -> &'static Glyph {
    match c {
        b'0'..=b'9' => &DIGITS[(c - b'0') as usize],
        b':' => &COLON,
        b'.' => &DOT,
        b'/' => &SLASH,
        b'-' => &DASH,
        b'x' => &TIMES,
        _ => &SPACE,
    }
}

/// The design pixels of a glyph's height.
pub const HEIGHT: i32 = 7;

/// A text's width in design pixels (no space after its last glyph).
pub fn width(s: &[u8]) -> i32 {
    let w: i32 = s.iter().map(|&c| glyph(c).advance).sum();
    (w - 1).max(0)
}

/// Draws `s` with its top left at (x, y), each design pixel `px` screen pixels of `gray`. Returns the width it
/// took in screen pixels.
pub fn draw(host: &mut dyn Host, s: &[u8], x: i32, y: i32, px: i32, gray: i32) -> i32 {
    let mut pen = x;
    for &c in s {
        let gl = glyph(c);
        draw_art(host, &gl.art, pen, y, px, gray);
        pen += gl.advance * px;
    }
    width(s) * px
}

/// A small text buffer for numbers, so a pass formats its numbers without allocating.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Num {
    buf: [u8; 14],
    len: u8,
}

impl Num {
    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len as usize]
    }

    pub fn push(&mut self, c: u8) {
        if (self.len as usize) < self.buf.len() {
            self.buf[self.len as usize] = c;
            self.len += 1;
        }
    }

    pub fn push_str(&mut self, s: &[u8]) {
        for &c in s {
            self.push(c);
        }
    }

    /// Appends `v` in decimal, at least `min_digits` digits (zeros before).
    pub fn push_u64(&mut self, v: u64, min_digits: usize) {
        let mut tmp = [0u8; 20];
        let mut n = 0;
        let mut v = v;
        loop {
            tmp[n] = b'0' + (v % 10) as u8;
            n += 1;
            v /= 10;
            if v == 0 {
                break;
            }
        }
        while n < min_digits && n < tmp.len() {
            tmp[n] = b'0';
            n += 1;
        }
        for i in (0..n).rev() {
            self.push(tmp[i]);
        }
    }

    pub fn of_u64(v: u64) -> Num {
        let mut n = Num::default();
        n.push_u64(v, 1);
        n
    }

    /// `v / 100` with two decimals ("1.92").
    pub fn hundredths(v: u32) -> Num {
        let mut n = Num::default();
        n.push_u64(v as u64 / 100, 1);
        n.push(b'.');
        n.push_u64(v as u64 % 100, 2);
        n
    }

    /// `v / 10` with one decimal ("23.4").
    pub fn tenths(v: u32) -> Num {
        let mut n = Num::default();
        n.push_u64(v as u64 / 10, 1);
        n.push(b'.');
        n.push_u64(v as u64 % 10, 1);
        n
    }

    /// A time in microseconds as m:ss (play), rounded down to the second.
    pub fn clock(us: u64) -> Num {
        let s = us / 1_000_000;
        let mut n = Num::default();
        n.push_u64(s / 60, 1);
        n.push(b':');
        n.push_u64(s % 60, 2);
        n
    }

    /// A time in microseconds as m:ss.mmm (the results).
    pub fn clock_ms(us: u64) -> Num {
        let ms = us / 1_000;
        let mut n = Num::clock(us);
        n.push(b'.');
        n.push_u64(ms % 1_000, 3);
        n
    }

    /// A time left in microseconds as m:ss, rounded up (the candle shows 0:00 only when it is out).
    pub fn clock_up(us: u64) -> Num {
        Num::clock(us.div_ceil(1_000_000) * 1_000_000)
    }

    pub fn as_str(&self) -> &str {
        // (only ASCII is ever pushed)
        core::str::from_utf8(self.as_bytes()).unwrap_or("")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::abi::{Cmd, RecHost};

    #[test]
    fn numbers_format() {
        assert_eq!(Num::clock(83_400_000).as_str(), "1:23");
        assert_eq!(Num::clock_ms(83_456_789).as_str(), "1:23.456");
        assert_eq!(Num::clock_up(59_000_001).as_str(), "1:00");
        assert_eq!(Num::clock_up(0).as_str(), "0:00");
        assert_eq!(Num::hundredths(192).as_str(), "1.92");
        assert_eq!(Num::hundredths(5).as_str(), "0.05");
        assert_eq!(Num::tenths(234).as_str(), "23.4");
        assert_eq!(Num::of_u64(1_234_567).as_str(), "1234567");
        let mut n = Num::default();
        n.push_u64(37, 1);
        n.push(b'/');
        n.push_u64(40, 1);
        assert_eq!(n.as_str(), "37/40");
    }

    #[test]
    fn digits_are_pure_and_few() {
        let mut h = RecHost::new(2000, 200);
        let w = draw(&mut h, b"0123456789:./-x", 0, 0, 4, 0);
        assert_eq!(w, width(b"0123456789:./-x") * 4);
        assert!(h.commands.iter().all(|c| matches!(c, Cmd::FillRect { gray: 0, .. })));
        // (the runs merge: about five rectangles a glyph)
        assert!(h.commands.len() <= 15 * 7, "{}", h.commands.len());
        for d in DIGITS.iter() {
            assert!(d.art.iter().all(|r| r.iter().all(|&b| b == b'#' || b == b'.')));
        }
    }
}
