//! An 8-bit gray canvas (0 black, 255 white): exact fills and outlines, as Grimoire's `canvas.rs` draws them, the
//! box of what changed between two pictures, and PNG frames.

use std::path::Path;

use crate::geom::Rect;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        Canvas { w: w.max(0), h: h.max(0), px: vec![255; (w.max(0) as usize) * (h.max(0) as usize)] }
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }

    pub fn clear(&mut self, gray: u8) {
        self.px.fill(gray);
    }

    pub fn get(&self, x: i32, y: i32) -> Option<u8> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h).then(|| self.px[(y * self.w + x) as usize])
    }

    /// Fills `r`, cut to `clip` and the canvas (`canvas_fill`).
    pub fn fill(&mut self, r: Rect, gray: u8, clip: Rect) {
        let r = r.intersect(clip).intersect(self.bounds());
        if r.is_empty() {
            return;
        }
        for y in r.y..r.y + r.h {
            let at = (y * self.w + r.x) as usize;
            self.px[at..at + r.w as usize].fill(gray);
        }
    }

    /// An outline `t` thick drawn inside `r`; filled whole when `t` reaches its middle, nothing when `t` is not
    /// positive (`canvas_rect_outline`).
    pub fn outline(&mut self, r: Rect, t: i32, gray: u8, clip: Rect) {
        if t as i64 * 2 >= r.w as i64 || t as i64 * 2 >= r.h as i64 {
            self.fill(r, gray, clip);
            return;
        }
        if t <= 0 {
            return;
        }
        self.fill(Rect::new(r.x, r.y, r.w, t), gray, clip);
        self.fill(Rect::new(r.x, r.y + r.h - t, r.w, t), gray, clip);
        self.fill(Rect::new(r.x, r.y + t, t, r.h - 2 * t), gray, clip);
        self.fill(Rect::new(r.x + r.w - t, r.y + t, t, r.h - 2 * t), gray, clip);
    }

    /// A line `width` wide from (x0, y0) to (x1, y1), as squares stepped along it. Grimoire's is anti-aliased;
    /// this one is not, which is all a preview needs (the play screen draws no lines).
    #[allow(clippy::too_many_arguments)]
    pub fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, gray: u8, clip: Rect) {
        let (dx, dy) = (x1 - x0, y1 - y0);
        let steps = dx.abs().max(dy.abs()).ceil().clamp(1.0, 20_000.0) as i32;
        let side = width.round().max(1.0) as i32;
        let half = side / 2;
        for k in 0..=steps {
            let f = k as f32 / steps as f32;
            let (x, y) = ((x0 + dx * f).round() as i32, (y0 + dy * f).round() as i32);
            self.fill(Rect::new(x - half, y - half, side, side), gray, clip);
        }
    }

    /// The box of every pixel that differs between `was`, a copy kept before a pass, and `now` (`canvas_changed_rect`):
    /// what the host refreshes. EMPTY when nothing changed; the whole of `now` when the sizes differ.
    pub fn changed_rect(was: &Canvas, now: &Canvas) -> Rect {
        if (was.w, was.h) != (now.w, now.h) {
            return now.bounds();
        }
        let w = now.w as usize;
        fn row(c: &Canvas, w: usize, y: usize) -> &[u8] {
            &c.px[y * w..(y + 1) * w]
        }
        let differs = |y: &usize| row(was, w, *y) != row(now, w, *y);
        let Some(y0) = (0..now.h as usize).find(differs) else { return Rect::EMPTY };
        let y1 = (y0..now.h as usize).rev().find(differs).unwrap_or(y0);
        let (mut x0, mut x1) = (w, 0);
        for y in y0..=y1 {
            let (a, b) = (row(was, w, y), row(now, w, y));
            if let Some(l) = (0..w).find(|&x| a[x] != b[x]) {
                x0 = x0.min(l);
                let r = (l..w).rev().find(|&x| a[x] != b[x]).unwrap_or(l);
                x1 = x1.max(r);
            }
        }
        Rect::new(x0 as i32, y0 as i32, (x1 - x0 + 1) as i32, (y1 - y0 + 1) as i32)
    }

    /// The pixels not pure black or white inside `r` (a fast refresh shows them as one or the other).
    pub fn grays_in(&self, r: Rect) -> usize {
        let r = r.intersect(self.bounds());
        if r.is_empty() {
            return 0;
        }
        (r.y..r.y + r.h)
            .map(|y| {
                let at = (y * self.w + r.x) as usize;
                self.px[at..at + r.w as usize].iter().filter(|&&p| p != 0 && p != 255).count()
            })
            .sum()
    }

    pub fn write_png(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let file = std::fs::File::create(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&self.px).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_and_outlines_are_exact() {
        let mut c = Canvas::new(20, 20);
        let all = c.bounds();
        c.outline(Rect::new(2, 2, 10, 8), 2, 0, all);
        assert_eq!(
            (c.get(2, 2), c.get(3, 3), c.get(4, 4), c.get(11, 9), c.get(12, 9)),
            (Some(0), Some(0), Some(255), Some(0), Some(255))
        );
        // (an outline that reaches its middle fills it; none drawn for a thickness of 0)
        let mut d = Canvas::new(20, 20);
        d.outline(Rect::new(0, 0, 6, 6), 3, 0, all);
        assert_eq!(d.get(2, 3), Some(0));
        let mut e = Canvas::new(20, 20);
        e.outline(Rect::new(0, 0, 6, 6), 0, 0, all);
        assert_eq!(e, Canvas::new(20, 20));
        // (a fill is cut to the clip)
        e.fill(Rect::new(0, 0, 20, 20), 0, Rect::new(5, 5, 2, 2));
        assert_eq!(e.px.iter().filter(|&&p| p == 0).count(), 4);
    }

    #[test]
    fn the_changed_box_holds_every_changed_pixel() {
        let a = Canvas::new(30, 30);
        let mut b = a.clone();
        assert!(Canvas::changed_rect(&a, &b).is_empty());
        b.fill(Rect::new(3, 4, 1, 1), 0, b.bounds());
        b.fill(Rect::new(20, 25, 2, 1), 7, b.bounds());
        assert_eq!(Canvas::changed_rect(&a, &b), Rect::new(3, 4, 19, 22));
        assert_eq!(b.grays_in(b.bounds()), 2);
    }
}
