//! Rectangles, as Grimoire's `util.rs` and `wasmhost.rs` work them out, so the simulator cuts, unites and holds
//! a module's numbers exactly as the host does.

/// A rectangle in pixels: its top left and its size. Empty when its width or height is not positive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const EMPTY: Rect = Rect { x: 0, y: 0, w: 0, h: 0 };

    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    pub const fn is_empty(self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    /// The smallest rectangle holding both; an empty one is ignored (`rect_union`).
    pub fn union(self, b: Rect) -> Rect {
        if self.is_empty() {
            return b;
        }
        if b.is_empty() {
            return self;
        }
        let x0 = self.x.min(b.x);
        let y0 = self.y.min(b.y);
        let x1 = (self.x + self.w).max(b.x + b.w);
        let y1 = (self.y + self.h).max(b.y + b.h);
        Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
    }

    /// The part both hold; EMPTY when they are apart (`rect_intersect`).
    pub fn intersect(self, b: Rect) -> Rect {
        let x0 = self.x.max(b.x);
        let y0 = self.y.max(b.y);
        let x1 = (self.x as i64 + self.w as i64).min(b.x as i64 + b.w as i64);
        let y1 = (self.y as i64 + self.h as i64).min(b.y as i64 + b.h as i64);
        if x1 <= x0 as i64 || y1 <= y0 as i64 {
            return Rect::EMPTY;
        }
        Rect { x: x0, y: y0, w: (x1 - x0 as i64) as i32, h: (y1 - y0 as i64) as i32 }
    }

    pub fn overlaps(self, b: Rect) -> bool {
        !self.intersect(b).is_empty()
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x
            && y >= self.y
            && (x as i64) < self.x as i64 + self.w as i64
            && (y as i64) < self.y as i64 + self.h as i64
    }

    /// The same rectangle moved by (dx, dy).
    pub fn offset(self, dx: i32, dy: i32) -> Rect {
        Rect { x: self.x.saturating_add(dx), y: self.y.saturating_add(dy), ..self }
    }
}

impl std::fmt::Display for Rect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}x{}+{}+{}", self.w, self.h, self.x, self.y)
    }
}

/// How far outside the body an edge of a command's rectangle is kept as given (`wasmhost::DRAW_REACH`).
pub const DRAW_REACH: i64 = 1 << 16;

/// A command's rectangle relative to the body's top left, its edges summed in 64 bits and held within DRAW_REACH
/// of a body of `body` (`wasmhost::on_screen` with the body at the origin, which is `kithost::drawn`). A width or
/// a height that is not positive stays so.
pub fn drawn(body: (i32, i32), r: Rect) -> Rect {
    fn edge(len: i32, at: i64) -> i32 {
        at.clamp(-DRAW_REACH, len.max(0) as i64 + DRAW_REACH) as i32
    }
    let (x0, x1) = (edge(body.0, r.x as i64), edge(body.0, r.x as i64 + r.w as i64));
    let (y0, y1) = (edge(body.1, r.y as i64), edge(body.1, r.y as i64 + r.h as i64));
    Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

/// The part of a rectangle (relative to the body's top left) inside a body of `body`, or None (`wasmhost::in_body`).
pub fn in_body(body: (i32, i32), r: Rect) -> Option<Rect> {
    let x0 = (r.x as i64).max(0);
    let y0 = (r.y as i64).max(0);
    let x1 = (r.x as i64 + r.w as i64).min(body.0 as i64);
    let y1 = (r.y as i64 + r.h as i64).min(body.1 as i64);
    (x1 > x0 && y1 > y0).then(|| Rect { x: x0 as i32, y: y0 as i32, w: (x1 - x0) as i32, h: (y1 - y0) as i32 })
}

/// The pixels of `r` inside a body of `body` (`wasmhost::area_in_body`).
pub fn area_in_body(body: (i32, i32), r: Rect) -> u64 {
    in_body(body, r).map_or(0, |r| r.w as u64 * r.h as u64)
}

/// The box of a line from (x0, y0) to (x1, y1) grown by `pad` on every side (`util.rs` `rect_from_points`).
pub fn rect_from_points(x0: f32, y0: f32, x1: f32, y1: f32, pad: f32) -> Rect {
    let lx = (if x0 < x1 { x0 } else { x1 }) - pad;
    let hx = (if x0 > x1 { x0 } else { x1 }) + pad;
    let ly = (if y0 < y1 { y0 } else { y1 }) - pad;
    let hy = (if y0 > y1 { y0 } else { y1 }) + pad;
    let ix = lx.floor() as i32;
    let iy = ly.floor() as i32;
    Rect { x: ix, y: iy, w: hx.ceil() as i32 - ix + 1, h: hy.ceil() as i32 - iy + 1 }
}

/// An end of a line farther from the body than this is first taken at this distance (`wasmhost::LINE_FAR`).
const LINE_FAR: f64 = (1u64 << 30) as f64;

/// A line's ends held within DRAW_REACH of a body `w` by `h` (`wasmhost::line_in_reach`): kept as given inside the
/// reach, cut where it leaves it otherwise. None for a line with no part in the reach, or an end that is no number.
/// Copied from Grimoire at cd1f52b0 (GPL-3.0-or-later, as this repository), `rust/src/wasmhost.rs` `line_in_reach`, with the body
/// as a pair in place of Grimoire's `Rect`.
pub fn line_in_reach(body: (i32, i32), x0: f32, y0: f32, x1: f32, y1: f32) -> Option<(f32, f32, f32, f32)> {
    if !(x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()) {
        return None;
    }
    let reach = DRAW_REACH as f64;
    let (far_x, far_y) = (body.0.max(0) as f64 + reach, body.1.max(0) as f64 + reach);
    let within = |x: f32, y: f32| (-reach..=far_x).contains(&(x as f64)) && (-reach..=far_y).contains(&(y as f64));
    if within(x0, y0) && within(x1, y1) {
        return Some((x0, y0, x1, y1));
    }
    let near = |v: f32| (v as f64).clamp(-LINE_FAR, LINE_FAR);
    let (ax, ay, bx, by) = (near(x0), near(y0), near(x1), near(y1));
    let (dx, dy) = (bx - ax, by - ay);
    let (mut t0, mut t1) = (0.0f64, 1.0f64);
    for (step, room) in [(-dx, ax + reach), (dx, far_x - ax), (-dy, ay + reach), (dy, far_y - ay)] {
        if step == 0.0 {
            if room < 0.0 {
                return None;
            }
        } else if step < 0.0 {
            t0 = t0.max(room / step);
        } else {
            t1 = t1.min(room / step);
        }
    }
    let at = |t: f64| {
        if t <= 0.0 {
            (ax as f32, ay as f32)
        } else if t >= 1.0 {
            (bx as f32, by as f32)
        } else {
            ((ax + t * dx) as f32, (ay + t * dy) as f32)
        }
    };
    (t0 <= t1).then(|| {
        let ((x0, y0), (x1, y1)) = (at(t0), at(t1));
        (x0, y0, x1, y1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn union_and_intersect_follow_grimoire() {
        let a = Rect::new(0, 0, 10, 10);
        let b = Rect::new(5, 5, 10, 10);
        assert_eq!(a.union(b), Rect::new(0, 0, 15, 15));
        assert_eq!(a.intersect(b), Rect::new(5, 5, 5, 5));
        assert_eq!(a.union(Rect::EMPTY), a);
        assert_eq!(Rect::EMPTY.union(b), b);
        assert!(a.intersect(Rect::new(10, 0, 5, 5)).is_empty());
    }

    #[test]
    fn far_numbers_are_held_near_the_body() {
        let r = drawn((100, 100), Rect::new(i32::MIN, 0, i32::MAX, 10));
        assert_eq!(r.x as i64, -DRAW_REACH);
        assert_eq!(in_body((100, 100), Rect::new(-5, -5, 10, 10)), Some(Rect::new(0, 0, 5, 5)));
        assert_eq!(in_body((100, 100), Rect::new(10, 10, -5, 10)), None);
        assert_eq!(area_in_body((100, 50), Rect::new(90, 40, 20, 20)), 100);
    }

    #[test]
    fn a_line_far_out_is_cut_at_the_reach() {
        assert_eq!(line_in_reach((100, 100), 0.0, 0.0, 10.0, 10.0), Some((0.0, 0.0, 10.0, 10.0)));
        assert_eq!(line_in_reach((100, 100), f32::NAN, 0.0, 1.0, 1.0), None);
        let (x0, _, x1, _) = line_in_reach((100, 100), -1e12, 50.0, 1e12, 50.0).unwrap();
        assert_eq!((x0 as i64, x1 as i64), (-DRAW_REACH, 100 + DRAW_REACH));
    }
}
