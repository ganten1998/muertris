//! Draws a pass's commands on the screen, as the host does after a drawing pass that ended well
//! (`AppRuntime::draw`): inside the body only, each rectangle held near the body (`on_screen`), the clip the
//! body's or a part of it. Fills and outlines are exact; text is the simulator's font; Grimoire's and the kit's
//! elements are drawn as their frames and labels, in black and white as Gothic draws them (a selected or primary
//! element filled, a disabled one in the disabled gray), so a frame shows what the app laid out where.
//! The texts each command shows are kept, in order, as the host keeps them for its probes.

use crate::canvas::Canvas;
use crate::font;
use crate::geom::{drawn, line_in_reach, Rect};
use crate::imports::{Cmd, THICK_REACH};
use crate::kit;

const INK: u8 = 0;
const PAPER: u8 = 255;
const DISABLED: u8 = kit::GRAY_DISABLED as u8;
const MUTED: u8 = kit::GRAY_MUTED as u8;
/// Gothic's line.
const LINE: i32 = kit::LINE;

struct Pen<'a> {
    c: &'a mut Canvas,
    /// The body on the screen, and the clip in use (the body, or a part of it).
    body: Rect,
    clip: Rect,
    texts: &'a mut Vec<String>,
}

impl Pen<'_> {
    /// A command's rectangle on the screen.
    fn at(&self, r: Rect) -> Rect {
        drawn((self.body.w, self.body.h), r).offset(self.body.x, self.body.y)
    }

    fn fill(&mut self, r: Rect, g: u8) {
        self.c.fill(r, g, self.clip);
    }

    fn outline(&mut self, r: Rect, t: i32, g: u8) {
        self.c.outline(r, t, g, self.clip);
    }

    /// One line of text in `r`: cut short to its width, centred on its height, aligned 0 left, 1 centre, 2 right.
    fn text(&mut self, r: Rect, s: &str, px: f32, align: i32, g: u8) {
        let s = font::cut(px, s, r.w.max(0));
        let w = font::measure(px, &s);
        let x = match align {
            1 => r.x + (r.w - w) / 2,
            2 => r.x + r.w - w,
            _ => r.x,
        };
        let y = r.y + (r.h - px.ceil() as i32) / 2;
        font::draw(self.c, x, y, px, &s, g, self.clip);
    }

    /// An icon: its box and the first letter of its name (the simulator has no icon set).
    fn icon(&mut self, r: Rect, name: &str, g: u8) {
        let side = r.w.min(r.h).max(0);
        let b = Rect::new(r.x + (r.w - side) / 2, r.y + (r.h - side) / 2, side, side);
        self.outline(b, (side / 16).max(1), g);
        let letter: String = name.chars().take(1).collect::<String>().to_uppercase();
        let px = (side as f32 * 0.6).max(1.0);
        self.text(b, &letter, px, 1, g);
    }

    /// A frame with a label, in a style: 0 plain, 1 selected (filled), 2 disabled, 3 primary (filled).
    fn element(&mut self, r: Rect, style: i32, label: &str, align: i32) {
        let (ink, paper) = match style {
            1 | 3 => (PAPER, INK),
            2 => (DISABLED, PAPER),
            _ => (INK, PAPER),
        };
        self.fill(r, paper);
        self.outline(r, LINE, if style == 2 { DISABLED } else { INK });
        let pad = (r.h / 3).min(36);
        let inner = Rect::new(r.x + pad, r.y, (r.w - 2 * pad).max(0), r.h);
        self.text(inner, label, kit::TEXT_BODY as f32, align, ink);
    }

    fn draw(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Fill(r, g) | Cmd::KitFill(r, g) => {
                let r = self.at(r);
                self.fill(r, g);
            }
            Cmd::Outline(r, t, g) => {
                let r = self.at(r);
                self.outline(r, t.clamp(-THICK_REACH, THICK_REACH), g);
            }
            Cmd::Round(r, _, g, filled, t) => {
                let r = self.at(r);
                if filled {
                    self.fill(r, g);
                } else {
                    self.outline(r, t.clamp(-THICK_REACH, THICK_REACH), g);
                }
            }
            Cmd::KitFrame(r, g, filled, t) => {
                let r = self.at(r);
                if filled {
                    self.fill(r, g);
                } else {
                    self.outline(r, t, g);
                }
            }
            Cmd::Line(x0, y0, x1, y1, width, g) => {
                if let Some((x0, y0, x1, y1)) = line_in_reach((self.body.w, self.body.h), x0, y0, x1, y1) {
                    let (bx, by) = (self.body.x as f32, self.body.y as f32);
                    self.c.line(bx + x0, by + y0, bx + x1, by + y1, width, g, self.clip);
                }
            }
            Cmd::Text(r, s, px, _, center, g) => {
                let r = self.at(r);
                self.text(r, &s, px, center as i32, g);
                self.texts.push(s);
            }
            Cmd::TextAt(x, baseline, s, px, _, g) => {
                let p = self.at(Rect::new(x, baseline, 0, 0));
                let top = p.y - (px * 7.0 / 8.0).round() as i32;
                font::draw(self.c, p.x, top, px, &s, g, self.clip);
                self.texts.push(s);
            }
            Cmd::Icon(name, r, g) => {
                let r = self.at(r);
                self.icon(r, &name, g);
            }
            Cmd::Button(r, label, icon, style) | Cmd::KitButton(r, label, icon, style) => {
                let r = self.at(r);
                let label = if label.is_empty() { icon.clone() } else { label };
                self.element(r, style, &label, 1);
                self.texts.push(label);
            }
            Cmd::KitIconButton(r, icon, style) => {
                let r = self.at(r);
                self.element(r, style, "", 1);
                let side = r.w.min(r.h) * 2 / 3;
                let ink = if matches!(style, 1 | 3) { PAPER } else { INK };
                self.icon(Rect::new(r.x + (r.w - side) / 2, r.y + (r.h - side) / 2, side, side), &icon, ink);
            }
            Cmd::Chip(r, label, selected) | Cmd::KitChip(r, label, selected) => {
                let r = self.at(r);
                self.element(r, selected as i32, &label, 1);
                self.texts.push(label);
            }
            Cmd::Row(r, _, label, style, switch) | Cmd::KitRow(r, _, label, style, switch) => {
                let r = self.at(r);
                self.element(r, style, &label, 0);
                if switch >= 0 {
                    // (the switch: a track at the right end, its knob at the right when it is on)
                    let (tw, th) = (110.min(r.w / 3), 56.min(r.h - 8).max(1));
                    let track = Rect::new(r.x + r.w - tw - 30, r.y + (r.h - th) / 2, tw, th);
                    let ink = if matches!(style, 1 | 3) { PAPER } else { INK };
                    self.outline(track, LINE, ink);
                    let knob = Rect::new(if switch != 0 { track.x + tw - th } else { track.x }, track.y, th, th);
                    self.fill(knob, ink);
                }
                self.texts.push(label);
            }
            Cmd::Surface(r, filled, t) => {
                let r = self.at(r);
                if filled {
                    self.fill(r, INK);
                } else {
                    self.outline(r, t.clamp(1, THICK_REACH), INK);
                }
            }
            Cmd::Select(r, caption, value) | Cmd::KitSelect(r, caption, value) => {
                let r = self.at(r);
                self.element(r, 0, "", 0);
                let half = Rect::new(r.x + 30, r.y, (r.w - 60) / 2, r.h);
                self.text(half, &caption, kit::TEXT_SMALL as f32, 0, MUTED);
                self.text(half.offset(half.w, 0), &format!("{value} v"), kit::TEXT_BODY as f32, 2, INK);
                self.texts.push(value);
            }
            Cmd::AppTile(r, icon, label, selected) => {
                let r = self.at(r);
                self.element(r, selected as i32, "", 1);
                let side = r.w.min(r.h) / 2;
                let ink = if selected { PAPER } else { INK };
                self.icon(Rect::new(r.x + (r.w - side) / 2, r.y + 10, side, side), &icon, ink);
                self.text(Rect::new(r.x, r.y + r.h - 60, r.w, 60), &label, kit::TEXT_SMALL as f32, 1, ink);
                self.texts.push(label);
            }
            Cmd::Fab(r, icon) => {
                let r = self.at(r);
                self.fill(r, INK);
                let side = r.w.min(r.h) / 2;
                self.icon(Rect::new(r.x + (r.w - side) / 2, r.y + (r.h - side) / 2, side, side), &icon, PAPER);
            }
            Cmd::Card(r, style) | Cmd::KitCard(r, style) => {
                let r = self.at(r);
                self.element(r, style, "", 0);
            }
            Cmd::TextField(r, _, text, hint) => {
                let r = self.at(r);
                self.element(r, 0, "", 0);
                let inner = Rect::new(r.x + 30, r.y, (r.w - 60).max(0), r.h);
                if text.is_empty() {
                    self.text(inner, &hint, kit::TEXT_BODY as f32, 0, MUTED);
                } else {
                    self.text(inner, &text, kit::TEXT_BODY as f32, 0, INK);
                }
                self.texts.push(text);
                self.texts.push(hint);
            }
            Cmd::KitField(r, _, text, hint, masked) => {
                let r = self.at(r);
                self.element(r, 0, "", 0);
                let inner = Rect::new(r.x + 30, r.y, (r.w - 60).max(0), r.h);
                if text.is_empty() {
                    self.text(inner, &hint, kit::TEXT_BODY as f32, 0, MUTED);
                } else {
                    let shown = if masked { "*".repeat(text.chars().count()) } else { text.clone() };
                    self.text(inner, &shown, kit::TEXT_BODY as f32, 0, INK);
                }
                self.texts.push(text);
                self.texts.push(hint);
            }
            Cmd::KitCheckbox(r, label, checked) => {
                let r = self.at(r);
                self.fill(r, PAPER);
                let side = 64.min(r.h);
                let b = Rect::new(r.x, r.y + (r.h - side) / 2, side, side);
                if checked {
                    self.fill(b, INK);
                } else {
                    self.outline(b, LINE, INK);
                }
                self.text(
                    Rect::new(r.x + side + 24, r.y, (r.w - side - 24).max(0), r.h),
                    &label,
                    kit::TEXT_BODY as f32,
                    0,
                    INK,
                );
                self.texts.push(label);
            }
            Cmd::KitDivider(r) => {
                let r = self.at(r);
                self.fill(Rect::new(r.x, r.y, r.w, LINE), INK);
                self.fill(Rect::new(r.x, r.y + r.h - 1, r.w, 1), INK);
            }
            Cmd::KitIcon(r, name, g) => {
                let r = self.at(r);
                self.icon(r, &name, g);
            }
            // (a text is one line, or FIT's two, vertically centred in its rectangle: KIT.md, "Text")
            Cmd::KitText(r, s, role, flags) => {
                let r = self.at(r);
                let (_, px) = kit::role_face(role);
                let g = kit::tone_gray((flags >> 4) & 3);
                let align = flags & kit::FLAG_ALIGN;
                if flags & kit::FLAG_FIT != 0 {
                    match kit::fit_px(px, &s, r.w) {
                        Some(p) => {
                            self.text(Rect::new(r.x, middle(r, font::line_h(p)), r.w, font::line_h(p)), &s, p, align, g)
                        }
                        None => {
                            let small = px.min(kit::TEXT_SMALL as f32);
                            let line = font::line_h(small);
                            let lines = kit::lines(small, &s, r.w);
                            let n = lines.len().min(2) as i32;
                            let top = middle(r, n * line);
                            for (k, l) in lines.iter().take(2).enumerate() {
                                self.text(Rect::new(r.x, top + k as i32 * line, r.w, line), l, small, align, g);
                            }
                        }
                    }
                } else {
                    self.text(Rect::new(r.x, middle(r, font::line_h(px)), r.w, font::line_h(px)), &s, px, align, g);
                }
                self.texts.push(s);
            }
            // (a wrapped text's lines are centred as a block in its rectangle; `text_lines` draws from the top)
            Cmd::KitLines(r, lines, role, flags) => {
                let r = self.at(r);
                let (_, px) = kit::role_face(role);
                let line = font::line_h(px);
                let g = kit::tone_gray((flags >> 4) & 3);
                let top = if flags & kit::FLAG_WRAP != 0 { middle(r, lines.len() as i32 * line) } else { r.y };
                let clip = self.clip;
                self.clip = clip.intersect(r);
                for (k, l) in lines.iter().enumerate() {
                    self.text(Rect::new(r.x, top + k as i32 * line, r.w, line), l, px, flags & kit::FLAG_ALIGN, g);
                }
                self.clip = clip;
                self.texts.push(lines.join("\n"));
            }
            Cmd::KitPager(r, page, pages) => {
                let r = self.at(r);
                let prev = Rect::new(r.x, r.y, kit::PAGER_W, kit::PAGER_H);
                let next = Rect::new(r.x + r.w - kit::PAGER_W, r.y, kit::PAGER_W, kit::PAGER_H);
                self.element(prev, if page > 0 { 0 } else { 2 }, "<", 1);
                self.element(next, if page + 1 < pages { 0 } else { 2 }, ">", 1);
                let count = format!("{}/{}", page + 1, pages);
                self.text(r, &count, kit::TEXT_SMALL as f32, 1, INK);
                self.texts.push(count);
            }
            Cmd::Clip(r) => {
                let r = self.at(r);
                self.clip = r.intersect(self.body);
            }
            Cmd::ClipClear => self.clip = self.body,
        }
    }
}

/// The top of a block `h` high centred on `r`'s height (at `r`'s top when it is taller than `r`).
fn middle(r: Rect, h: i32) -> i32 {
    r.y + ((r.h - h) / 2).max(0)
}

/// Fills the body white and draws `commands` on it; returns the texts they show.
pub fn render(c: &mut Canvas, body: Rect, commands: Vec<Cmd>) -> Vec<String> {
    let mut texts = Vec::new();
    let body = body.intersect(c.bounds());
    c.fill(body, PAPER, body);
    let mut pen = Pen { c, body, clip: body, texts: &mut texts };
    for cmd in commands {
        pen.draw(cmd);
    }
    texts
}

/// The status bar the host draws over the top of the screen when an app shows it: the time at the right, a rule
/// under it.
pub fn status_bar(c: &mut Canvas, h: i32, time: &str) {
    let bar = Rect::new(0, 0, c.w, h);
    c.fill(bar, PAPER, bar);
    c.fill(Rect::new(0, h - 2, c.w, 2), INK, bar);
    let px = 34.0;
    let w = font::measure(px, time);
    font::draw(c, c.w - w - 30, (h - 34) / 2, px, time, INK, bar);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::charges::Face;

    #[test]
    fn nothing_is_drawn_outside_the_body() {
        let mut c = Canvas::new(100, 100);
        c.clear(7);
        let body = Rect::new(0, 20, 100, 80);
        let texts = render(
            &mut c,
            body,
            vec![
                Cmd::Fill(Rect::new(-50, -50, 500, 500), 0),
                Cmd::Text(Rect::new(0, 0, 100, 20), "Hi".into(), 16.0, Face::Regular, false, 0),
            ],
        );
        assert_eq!(texts, ["Hi"]);
        assert!((0..100).all(|x| (0..20).all(|y| c.get(x, y) == Some(7))));
        assert!((0..100).all(|x| (20..100).all(|y| c.get(x, y) == Some(0))));
    }

    #[test]
    fn a_clip_cuts_what_follows_until_cleared() {
        let mut c = Canvas::new(100, 100);
        let body = c.bounds();
        render(
            &mut c,
            body,
            vec![
                Cmd::Clip(Rect::new(0, 0, 10, 10)),
                Cmd::Fill(Rect::new(0, 0, 50, 50), 0),
                Cmd::ClipClear,
                Cmd::Fill(Rect::new(60, 60, 5, 5), 0),
            ],
        );
        assert_eq!(c.px.iter().filter(|&&p| p == 0).count(), 100 + 25);
    }
}
