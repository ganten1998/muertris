//! Grimoire's app ABI: the calls this app makes (DESIGN.md 2.2) behind one trait, `Host`.
//!
//! `WasmHost` calls the real imports (only when built for wasm32). `RecHost` records what a pass draws, answers
//! the kit's metrics as KIT.md's table gives them, measures text as `bytes * px * 55 / 100` and charges each call
//! from a budget, so screens, budgets and the pacer are tested natively.
//!
//! Import only what DESIGN.md 2.2 lists (`IMPORTS`): a module that imports a kit call this Grimoire lacks does not
//! open, and `tools/pack` refuses a module that imports anything else.

#![allow(clippy::too_many_arguments)]

/// Every import this app may have, as (module, name): DESIGN.md 2.2.
pub const IMPORTS: &[(&str, &str)] = &[
    ("grimoire", "fill_rect"),
    ("grimoire", "outline_rect"),
    ("grimoire", "text"),
    ("grimoire", "text_width"),
    ("grimoire", "text_height"),
    ("grimoire", "state_get"),
    ("grimoire", "state_set"),
    ("grimoire", "request_redraw"),
    ("grimoire", "close"),
    ("grimoire", "toast"),
    ("grimoire", "now"),
    ("grimoire", "time_text"),
    ("grimoire", "battery_percent"),
    ("grimoire", "status"),
    ("grimoire_kit", "level"),
    ("grimoire_kit", "version"),
    ("grimoire_kit", "metric"),
    ("grimoire_kit", "clock_ms"),
    ("grimoire_kit", "text"),
    ("grimoire_kit", "measure_width"),
    ("grimoire_kit", "button"),
    ("grimoire_kit", "icon_button"),
    ("grimoire_kit", "row"),
    ("grimoire_kit", "chip"),
    ("grimoire_kit", "field"),
    ("grimoire_kit", "select"),
    ("grimoire_kit", "checkbox"),
    ("grimoire_kit", "card"),
    ("grimoire_kit", "divider"),
    ("grimoire_kit", "icon"),
    ("grimoire_kit", "fill"),
    ("grimoire_kit", "frame"),
    ("grimoire_kit", "clip"),
    ("grimoire_kit", "clip_clear"),
    ("grimoire_kit", "hit"),
    ("grimoire_kit", "list_page"),
    ("grimoire_kit", "pager"),
    ("grimoire_kit", "key_char"),
];

/// The kit's metric ids (KIT.md, Metrics).
pub mod metric {
    pub const TEXT_BODY: i32 = 1;
    pub const TEXT_SMALL: i32 = 2;
    pub const TEXT_TITLE: i32 = 3;
    pub const TEXT_DISPLAY: i32 = 4;
    pub const LINE_BODY: i32 = 5;
    pub const LINE_SMALL: i32 = 6;
    pub const LINE_TITLE: i32 = 7;
    pub const LINE_DISPLAY: i32 = 8;
    pub const LINE_MONO: i32 = 9;
    pub const ROW_H: i32 = 10;
    pub const ROW_MIN_H: i32 = 11;
    pub const BUTTON_H: i32 = 12;
    pub const CHIP_H: i32 = 13;
    pub const FIELD_H: i32 = 14;
    pub const ICON: i32 = 15;
    pub const ICON_BUTTON: i32 = 16;
    pub const TOUCH_MIN: i32 = 17;
    pub const HEADER_H: i32 = 18;
    pub const SELECT_H: i32 = 19;
    pub const MARGIN: i32 = 20;
    pub const GAP: i32 = 21;
    pub const ROW_GAP: i32 = 22;
    pub const PAD: i32 = 23;
    pub const RADIUS: i32 = 24;
    pub const LINE: i32 = 25;
    pub const SCALE_MILLI: i32 = 30;
    pub const DPI: i32 = 31;
    pub const THEME: i32 = 32;
    pub const FONT: i32 = 33;
    pub const STATUS_BAR_H: i32 = 34;
    pub const KEYBOARD_TOP: i32 = 35;
    pub const BODY_W: i32 = 36;
    pub const BODY_H: i32 = 37;
    pub const GRAY_INK: i32 = 40;
    pub const GRAY_PAPER: i32 = 41;
    pub const GRAY_MUTED: i32 = 42;
    pub const GRAY_DISABLED: i32 = 43;
    pub const GRAY_RULE: i32 = 44;
    /// 1 on a Grimoire that refreshes a key's pass fast while the app animates (its passes chained), so a game
    /// can draw a key at once; -1 (an id it does not have) on one that refreshes it as the UI is.
    pub const KEYS_FAST: i32 = 50;
    /// The least time, in ms, the host lets an app ask for a pass at (`request_redraw` holds a shorter request to
    /// it): 50 on a Grimoire that allows 50 (the Supernote port, Grimoire #542), 100 elsewhere; -1 (an id it does
    /// not have) on an older one, whose floor is 100. `render::pacer::host_floor` reads it.
    pub const REDRAW_MIN: i32 = 52;
    /// 1 on a Grimoire that holds the clean of this app's fast refreshes back while the app's next pass is due within
    /// its pause, whether the passes change anything or not (Grimoire #651): play then sends no pulse marks but those
    /// that start its fast refreshes. -1 (an id it does not have) on one where a pass that changes nothing lets the
    /// clean out.
    pub const HOLDS_CLEAN: i32 = 53;
}

/// The kit's text roles (KIT.md, Text).
pub mod role {
    pub const BODY: i32 = 0;
    pub const SMALL: i32 = 1;
    pub const LABEL: i32 = 2;
    pub const CAPTION: i32 = 3;
    pub const TITLE: i32 = 4;
    pub const MONO: i32 = 5;
    pub const MONO_SMALL: i32 = 6;
    pub const DISPLAY: i32 = 7;
}

/// A kit text's flags (KIT.md, Text).
pub mod flags {
    pub const LEFT: i32 = 0;
    pub const CENTER: i32 = 1;
    pub const RIGHT: i32 = 2;
    pub const WRAP: i32 = 4;
    pub const FIT: i32 = 8;
    pub const TONE_MUTED: i32 = 1 << 4;
    pub const TONE_DISABLED: i32 = 2 << 4;
    pub const TONE_PAPER: i32 = 3 << 4;
}

/// An element's style (KIT.md, Elements).
pub mod style {
    pub const PLAIN: i32 = 0;
    pub const SELECTED: i32 = 1;
    pub const DISABLED: i32 = 2;
    pub const PRIMARY: i32 = 3;
}

/// `kit_event`'s kinds (KIT.md, Events).
pub mod event {
    pub const TAP: i32 = 1;
    pub const PRESS: i32 = 2;
    pub const DRAG_START: i32 = 3;
    pub const DRAG_MOVE: i32 = 4;
    pub const DRAG_END: i32 = 5;
    pub const KEY: i32 = 6;
    pub const SETTINGS: i32 = 9;
}

/// No hit region (an element's id).
pub const NO_ID: i32 = -1;

/// Every call the app makes of Grimoire. Strings are passed as `&str`; buffers to fill as `&mut [u8]`, and the
/// call returns the bytes written.
pub trait Host {
    // ---- grimoire ----
    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, gray: i32);
    fn outline_rect(&mut self, x: i32, y: i32, w: i32, h: i32, thickness: i32, gray: i32);
    fn text(&mut self, x: i32, y: i32, w: i32, h: i32, s: &str, px_milli: i32, face: i32, center: bool, gray: i32);
    fn text_width(&mut self, s: &str, px_milli: i32, face: i32) -> i32;
    fn text_height(&mut self, px_milli: i32, face: i32) -> i32;
    fn state_get(&mut self, buf: &mut [u8]) -> usize;
    fn state_set(&mut self, bytes: &[u8]);
    fn request_redraw(&mut self, after_ms: i32);
    fn close(&mut self);
    fn toast(&mut self, s: &str, ms: i32);
    /// The wall clock, epoch seconds (dates records).
    fn now(&mut self) -> i64;
    fn time_text(&mut self, buf: &mut [u8]) -> usize;
    fn battery_percent(&mut self) -> i32;
    /// A line tests read.
    fn status(&mut self, s: &str);

    // ---- grimoire_kit, level 1 ----
    fn kit_level(&mut self) -> i32;
    fn kit_version(&mut self, buf: &mut [u8]) -> usize;
    fn metric(&mut self, id: i32) -> i32;
    /// The app's clock (CLOCK_MONOTONIC ms, wraps as a u32): the game clock is built on it.
    fn clock_ms(&mut self) -> i64;
    /// Returns the height it took.
    fn kit_text(&mut self, x: i32, y: i32, w: i32, h: i32, s: &str, role: i32, flags: i32) -> i32;
    fn measure_width(&mut self, s: &str, role: i32) -> i32;
    /// Returns its width.
    fn button(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, icon: &str, style: i32) -> i32;
    /// Returns its width.
    fn icon_button(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, icon: &str, style: i32) -> i32;
    /// Returns its height. `switch`: -1 none, 0 off, 1 on.
    fn row(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, icon: &str, label: &str, style: i32, switch: i32)
        -> i32;
    /// Returns its width.
    fn chip(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, selected: bool) -> i32;
    /// A text field (no icon): its text, or its hint when the text is empty, and the mark that clears it. Returns
    /// its height.
    fn field(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, text: &str, hint: &str) -> i32;
    /// Returns its height.
    fn select(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, caption: &str, value: &str) -> i32;
    /// Returns its height.
    fn checkbox(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, checked: bool) -> i32;
    fn card(&mut self, x: i32, y: i32, w: i32, h: i32, style: i32);
    fn divider(&mut self, x: i32, y: i32, w: i32);
    fn icon(&mut self, x: i32, y: i32, w: i32, h: i32, name: &str, tone: i32);
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, gray: i32);
    fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, gray: i32, filled: bool, thickness: i32);
    fn clip(&mut self, x: i32, y: i32, w: i32, h: i32);
    fn clip_clear(&mut self);
    fn hit(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32);
    /// `rows | height << 16 | gap << 32 | pages << 48`.
    fn list_page(&mut self, n: i32, page: i32, area_h: i32, pref_h: i32, min_h: i32) -> i64;
    /// Returns its height.
    fn pager(&mut self, prev_id: i32, next_id: i32, x: i32, y: i32, w: i32, page: i32, pages: i32) -> i32;
    fn key_char(&mut self, code: i32, mods: i32) -> i32;
}

// ---------------------------------------------------------------------------------------------------------------
// WasmHost: the real imports.

#[cfg(target_arch = "wasm32")]
mod ffi {
    #[link(wasm_import_module = "grimoire")]
    unsafe extern "C" {
        pub fn fill_rect(x: i32, y: i32, w: i32, h: i32, gray: i32);
        pub fn outline_rect(x: i32, y: i32, w: i32, h: i32, thickness: i32, gray: i32);
        pub fn text(
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            ptr: i32,
            len: i32,
            px_milli: i32,
            face: i32,
            center: i32,
            gray: i32,
        );
        pub fn text_width(ptr: i32, len: i32, px_milli: i32, face: i32) -> i32;
        pub fn text_height(px_milli: i32, face: i32) -> i32;
        pub fn state_get(ptr: i32, cap: i32) -> i32;
        pub fn state_set(ptr: i32, len: i32);
        pub fn request_redraw(after_ms: i32);
        pub fn close();
        pub fn toast(ptr: i32, len: i32, ms: i32);
        pub fn now() -> i64;
        pub fn time_text(ptr: i32, cap: i32) -> i32;
        pub fn battery_percent() -> i32;
        pub fn status(ptr: i32, len: i32);
    }

    #[link(wasm_import_module = "grimoire_kit")]
    unsafe extern "C" {
        pub fn level() -> i32;
        pub fn version(ptr: i32, cap: i32) -> i32;
        pub fn metric(id: i32) -> i32;
        pub fn clock_ms() -> i64;
        #[link_name = "text"]
        pub fn kit_text(x: i32, y: i32, w: i32, h: i32, ptr: i32, len: i32, role: i32, flags: i32) -> i32;
        pub fn measure_width(ptr: i32, len: i32, role: i32) -> i32;
        pub fn button(id: i32, x: i32, y: i32, w: i32, h: i32, lp: i32, ll: i32, ip: i32, il: i32, style: i32) -> i32;
        pub fn icon_button(id: i32, x: i32, y: i32, w: i32, h: i32, ip: i32, il: i32, style: i32) -> i32;
        pub fn row(
            id: i32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            ip: i32,
            il: i32,
            lp: i32,
            ll: i32,
            style: i32,
            switch: i32,
        ) -> i32;
        pub fn chip(id: i32, x: i32, y: i32, w: i32, h: i32, lp: i32, ll: i32, selected: i32) -> i32;
        pub fn field(
            id: i32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            ip: i32,
            il: i32,
            tp: i32,
            tl: i32,
            hp: i32,
            hl: i32,
            flags: i32,
        ) -> i32;
        pub fn select(id: i32, x: i32, y: i32, w: i32, h: i32, cp: i32, cl: i32, vp: i32, vl: i32) -> i32;
        pub fn checkbox(id: i32, x: i32, y: i32, w: i32, h: i32, lp: i32, ll: i32, checked: i32) -> i32;
        pub fn card(x: i32, y: i32, w: i32, h: i32, style: i32);
        pub fn divider(x: i32, y: i32, w: i32);
        pub fn icon(x: i32, y: i32, w: i32, h: i32, np: i32, nl: i32, tone: i32);
        pub fn fill(x: i32, y: i32, w: i32, h: i32, gray: i32);
        pub fn frame(x: i32, y: i32, w: i32, h: i32, gray: i32, filled: i32, thickness: i32);
        pub fn clip(x: i32, y: i32, w: i32, h: i32);
        pub fn clip_clear();
        pub fn hit(id: i32, x: i32, y: i32, w: i32, h: i32);
        pub fn list_page(n: i32, page: i32, area_h: i32, pref_h: i32, min_h: i32) -> i64;
        pub fn pager(prev_id: i32, next_id: i32, x: i32, y: i32, w: i32, page: i32, pages: i32) -> i32;
        pub fn key_char(code: i32, mods: i32) -> i32;
    }
}

/// The real host. Every method is one import call.
#[cfg(target_arch = "wasm32")]
pub struct WasmHost;

#[cfg(target_arch = "wasm32")]
mod wasm_host {
    use super::{ffi, Host, WasmHost};

    /// A string as the ABI's (ptr, len) in this module's memory.
    fn s(v: &str) -> (i32, i32) {
        (v.as_ptr() as i32, v.len() as i32)
    }

    /// A buffer as the ABI's (ptr, cap).
    fn b(v: &mut [u8]) -> (i32, i32) {
        (v.as_mut_ptr() as i32, v.len() as i32)
    }

    // SAFETY (every block below): the imports take plain numbers; the (ptr, len) pairs name live memory of this
    // module that outlives the call, and the host never keeps them past it.
    impl Host for WasmHost {
        fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, gray: i32) {
            unsafe { ffi::fill_rect(x, y, w, h, gray) }
        }
        fn outline_rect(&mut self, x: i32, y: i32, w: i32, h: i32, thickness: i32, gray: i32) {
            unsafe { ffi::outline_rect(x, y, w, h, thickness, gray) }
        }
        fn text(&mut self, x: i32, y: i32, w: i32, h: i32, t: &str, px_milli: i32, face: i32, center: bool, gray: i32) {
            let (p, l) = s(t);
            unsafe { ffi::text(x, y, w, h, p, l, px_milli, face, center as i32, gray) }
        }
        fn text_width(&mut self, t: &str, px_milli: i32, face: i32) -> i32 {
            let (p, l) = s(t);
            unsafe { ffi::text_width(p, l, px_milli, face) }
        }
        fn text_height(&mut self, px_milli: i32, face: i32) -> i32 {
            unsafe { ffi::text_height(px_milli, face) }
        }
        fn state_get(&mut self, buf: &mut [u8]) -> usize {
            let (p, c) = b(buf);
            unsafe { ffi::state_get(p, c) }.max(0) as usize
        }
        fn state_set(&mut self, bytes: &[u8]) {
            unsafe { ffi::state_set(bytes.as_ptr() as i32, bytes.len() as i32) }
        }
        fn request_redraw(&mut self, after_ms: i32) {
            unsafe { ffi::request_redraw(after_ms) }
        }
        fn close(&mut self) {
            unsafe { ffi::close() }
        }
        fn toast(&mut self, t: &str, ms: i32) {
            let (p, l) = s(t);
            unsafe { ffi::toast(p, l, ms) }
        }
        fn now(&mut self) -> i64 {
            unsafe { ffi::now() }
        }
        fn time_text(&mut self, buf: &mut [u8]) -> usize {
            let (p, c) = b(buf);
            unsafe { ffi::time_text(p, c) }.max(0) as usize
        }
        fn battery_percent(&mut self) -> i32 {
            unsafe { ffi::battery_percent() }
        }
        fn status(&mut self, t: &str) {
            let (p, l) = s(t);
            unsafe { ffi::status(p, l) }
        }
        fn kit_level(&mut self) -> i32 {
            unsafe { ffi::level() }
        }
        fn kit_version(&mut self, buf: &mut [u8]) -> usize {
            let (p, c) = b(buf);
            unsafe { ffi::version(p, c) }.max(0) as usize
        }
        fn metric(&mut self, id: i32) -> i32 {
            unsafe { ffi::metric(id) }
        }
        fn clock_ms(&mut self) -> i64 {
            unsafe { ffi::clock_ms() }
        }
        fn kit_text(&mut self, x: i32, y: i32, w: i32, h: i32, t: &str, role: i32, flags: i32) -> i32 {
            let (p, l) = s(t);
            unsafe { ffi::kit_text(x, y, w, h, p, l, role, flags) }
        }
        fn measure_width(&mut self, t: &str, role: i32) -> i32 {
            let (p, l) = s(t);
            unsafe { ffi::measure_width(p, l, role) }
        }
        fn button(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, icon: &str, style: i32) -> i32 {
            let ((lp, ll), (ip, il)) = (s(label), s(icon));
            unsafe { ffi::button(id, x, y, w, h, lp, ll, ip, il, style) }
        }
        fn icon_button(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, icon: &str, style: i32) -> i32 {
            let (ip, il) = s(icon);
            unsafe { ffi::icon_button(id, x, y, w, h, ip, il, style) }
        }
        fn row(
            &mut self,
            id: i32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            icon: &str,
            label: &str,
            style: i32,
            switch: i32,
        ) -> i32 {
            let ((ip, il), (lp, ll)) = (s(icon), s(label));
            unsafe { ffi::row(id, x, y, w, h, ip, il, lp, ll, style, switch) }
        }
        fn chip(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, selected: bool) -> i32 {
            let (lp, ll) = s(label);
            unsafe { ffi::chip(id, x, y, w, h, lp, ll, selected as i32) }
        }
        fn field(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, text: &str, hint: &str) -> i32 {
            let ((tp, tl), (hp, hl)) = (s(text), s(hint));
            unsafe { ffi::field(id, x, y, w, h, 0, 0, tp, tl, hp, hl, 0) }
        }
        fn select(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, caption: &str, value: &str) -> i32 {
            let ((cp, cl), (vp, vl)) = (s(caption), s(value));
            unsafe { ffi::select(id, x, y, w, h, cp, cl, vp, vl) }
        }
        fn checkbox(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, checked: bool) -> i32 {
            let (lp, ll) = s(label);
            unsafe { ffi::checkbox(id, x, y, w, h, lp, ll, checked as i32) }
        }
        fn card(&mut self, x: i32, y: i32, w: i32, h: i32, style: i32) {
            unsafe { ffi::card(x, y, w, h, style) }
        }
        fn divider(&mut self, x: i32, y: i32, w: i32) {
            unsafe { ffi::divider(x, y, w) }
        }
        fn icon(&mut self, x: i32, y: i32, w: i32, h: i32, name: &str, tone: i32) {
            let (np, nl) = s(name);
            unsafe { ffi::icon(x, y, w, h, np, nl, tone) }
        }
        fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, gray: i32) {
            unsafe { ffi::fill(x, y, w, h, gray) }
        }
        fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, gray: i32, filled: bool, thickness: i32) {
            unsafe { ffi::frame(x, y, w, h, gray, filled as i32, thickness) }
        }
        fn clip(&mut self, x: i32, y: i32, w: i32, h: i32) {
            unsafe { ffi::clip(x, y, w, h) }
        }
        fn clip_clear(&mut self) {
            unsafe { ffi::clip_clear() }
        }
        fn hit(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32) {
            unsafe { ffi::hit(id, x, y, w, h) }
        }
        fn list_page(&mut self, n: i32, page: i32, area_h: i32, pref_h: i32, min_h: i32) -> i64 {
            unsafe { ffi::list_page(n, page, area_h, pref_h, min_h) }
        }
        fn pager(&mut self, prev_id: i32, next_id: i32, x: i32, y: i32, w: i32, page: i32, pages: i32) -> i32 {
            unsafe { ffi::pager(prev_id, next_id, x, y, w, page, pages) }
        }
        fn key_char(&mut self, code: i32, mods: i32) -> i32 {
            unsafe { ffi::key_char(code, mods) }
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------
// RecHost: a recording stand-in for tests.

/// One drawing command a pass issued, as `RecHost` keeps it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Cmd {
    FillRect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        gray: i32,
    },
    OutlineRect {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        thickness: i32,
        gray: i32,
    },
    Text {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        text: String,
        px_milli: i32,
    },
    KitText {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        text: String,
        role: i32,
        flags: i32,
    },
    /// A kit element (button, row, chip, field, select, checkbox, card, divider, icon, frame, pager), by name.
    /// `style` is a button's or a row's style, a chip's 1 when selected, a filled frame's 1; else 0.
    Element {
        kind: &'static str,
        id: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        label: String,
        style: i32,
    },
    Fill {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        gray: i32,
    },
    Clip {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    },
    ClipClear,
}

/// A host for native tests: records every command, keeps the saved state in memory, runs its clock where the
/// test sets it, and charges each call from a budget with the app host's charges (APPS.md and KIT.md, "What a
/// call's budget pays for"; `apphost.rs` and `kithost.rs` for the numbers), so a test can hold a pass to the
/// budgets of DESIGN.md 2.6. It cannot count the module's own instructions: `tools/host-sim` does, on app.wasm.
///
/// A call that passes one of the host's limits (commands, hit regions, texts, the budget) is not stopped here, as
/// Grimoire would stop it; `stopped` says which limit it passed, and tests assert it stays `None`.
#[derive(Clone, Debug, Default)]
pub struct RecHost {
    /// The body the pass draws on (BODY_W, BODY_H).
    pub body: (i32, i32),
    pub commands: Vec<Cmd>,
    pub hits: Vec<(i32, i32, i32, i32, i32)>,
    pub state: Vec<u8>,
    /// How many times `state_set` was called.
    pub state_sets: u32,
    /// The app's clock (`clock_ms`), which a test moves.
    pub clock: i64,
    /// The wall clock (`now`, epoch seconds).
    pub wall: i64,
    /// The soonest redraw asked for in this call, in ms after it.
    pub redraw: Option<i32>,
    /// When in the call the first redraw was asked for: the commands drawn and the fuel charged before it.
    pub redraw_asked: Option<(usize, u64)>,
    pub closed: bool,
    pub toasts: Vec<String>,
    pub status_line: String,
    /// What the calls since `begin_call` took from their budget.
    pub fuel: u64,
    /// The bytes of every text this call read.
    pub text_bytes: usize,
    /// The first of the host's limits this call passed, if any.
    pub stopped: Option<String>,
    /// What `metric(KEYS_FAST)` answers: 1 on a host that draws keys fast while the app animates, else -1.
    pub keys_fast: i32,
    /// What `metric(REDRAW_MIN)` answers (-1 by `new`, as an older Grimoire); `request_redraw` holds a request to
    /// the floor it gives (`pacer::host_floor`: the answer from 4 to 100 ms, else 100), as such a host does.
    pub redraw_min: i32,
    /// What `metric(HOLDS_CLEAN)` answers: 1 on a host whose passes alone hold the clean, else 0 or -1.
    pub holds_clean: i32,
    /// The theme `metric(THEME)` answers: 0 Gothic, 1 Classic.
    pub theme: i32,
}

/// The budget of one call of the module (APPS.md, Limits).
pub const CALL_FUEL: u64 = 30_000_000;
/// Drawing commands in one call (APPS.md, Limits).
pub const COMMANDS_MAX: usize = 4_096;
/// Hit regions in one call.
pub const HITS_MAX: usize = 512;
/// Bytes of one text, and of all the texts of one call.
pub const TEXT_MAX: usize = 1_024;
pub const TEXTS_MAX: usize = 65_536;

// The app host's charges (apphost.rs, `APP_CHARGE_*`).
const CHARGE_CALL: u64 = 500;
const CHARGE_FILL_PX: u64 = 32;
const CHARGE_EDGE_PX: u64 = 2;
const CHARGE_CORNER: i64 = 32;
const CHARGE_TEXT: u64 = 32;
const CHARGE_TALL_PX: u64 = 64;
const CHARGE_BOLD: u64 = 128;
const CHARGE_ICON_PX: u64 = 2;
const CHARGE_SQUARE: u64 = 16;
const CHARGE_SQUARE_BYTES: u64 = 256;
const CHARGE_LABEL_PX: u64 = 48;
const CHARGE_SMALL_ICON_PX: u64 = 64;
const CHARGE_SWITCH: u64 = 30_000;
const CHARGE_MEASURE: u64 = 32;
const CHARGE_BYTE: u64 = 4;
const CHARGE_COPY_BYTES: u64 = 4;
const CHARGE_SYSTEM: u64 = 20_000;
const CHARGE_WRAP: u64 = 384;
const TEXT_PX_MAX: u64 = 768;

/// A text's charge by its bytes and height (`wasmhost::TextCharge::of`), with `square_max` bytes in the square.
fn text_charge(bytes: usize, px: u64, square_max: u64) -> u64 {
    let (n, h) = (bytes as u64, px.clamp(1, TEXT_PX_MAX));
    let m = n.min(square_max);
    n * h * h.max(CHARGE_TALL_PX) * CHARGE_TEXT / CHARGE_TALL_PX + CHARGE_SQUARE * m * m
}

/// A drawn text's charge (`kithost::drawn_text_charge`): the bold, title and caps faces pay the cube more.
fn drawn_text_charge(bytes: usize, px: u64, bold: bool) -> u64 {
    let h = px.clamp(1, TEXT_PX_MAX);
    text_charge(bytes, h, 0) + if bold { bytes as u64 * h * h * h / CHARGE_BOLD } else { 0 }
}

/// An element's label (`kithost::label_charge`).
fn label_charge(bytes: usize, two_lines: bool) -> u64 {
    text_charge(bytes, CHARGE_LABEL_PX, if two_lines { u64::MAX } else { CHARGE_SQUARE_BYTES })
}

fn icon_charge(side: i64) -> u64 {
    let s = side.clamp(1, 1_024) as u64;
    s * s * CHARGE_ICON_PX
}

impl RecHost {
    pub fn new(w: i32, h: i32) -> RecHost {
        RecHost { body: (w, h), redraw_min: -1, ..RecHost::default() }
    }

    /// Starts a call of the module: nothing recorded, nothing charged.
    pub fn begin_call(&mut self) {
        self.commands.clear();
        self.hits.clear();
        self.fuel = 0;
        self.text_bytes = 0;
        self.redraw = None;
        self.redraw_asked = None;
        self.stopped = None;
    }

    fn stop(&mut self, why: String) {
        if self.stopped.is_none() {
            self.stopped = Some(why);
        }
    }

    fn charge(&mut self, n: u64) {
        self.fuel += n;
        if self.fuel > CALL_FUEL {
            self.stop(format!("all fuel consumed ({})", self.fuel));
        }
    }

    /// A text of `n` bytes the call reads, against the limits of one text and of all of them.
    fn read_text(&mut self, n: usize) {
        self.text_bytes += n;
        if n > TEXT_MAX {
            self.stop(format!("a text of {n} bytes"));
        }
        if self.text_bytes > TEXTS_MAX {
            self.stop(format!("{} bytes of text in one call", self.text_bytes));
        }
    }

    /// Records a drawing command, against the call's limit.
    fn draw(&mut self, cmd: Cmd) {
        self.commands.push(cmd);
        if self.commands.len() > COMMANDS_MAX {
            self.stop(format!("{} drawing commands", self.commands.len()));
        }
    }

    fn hit_region(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32) {
        if id >= 0 {
            self.hits.push((id, x, y, w, h));
            if self.hits.len() > HITS_MAX {
                self.stop(format!("{} hit regions", self.hits.len()));
            }
        }
    }

    /// The part of a rectangle inside the body, as (w, h).
    fn inside(&self, x: i32, y: i32, w: i32, h: i32) -> (u64, u64) {
        let x0 = (x as i64).max(0);
        let y0 = (y as i64).max(0);
        let x1 = (x as i64 + w as i64).min(self.body.0 as i64);
        let y1 = (y as i64 + h as i64).min(self.body.1 as i64);
        if x1 > x0 && y1 > y0 {
            ((x1 - x0) as u64, (y1 - y0) as u64)
        } else {
            (0, 0)
        }
    }

    /// One frame of a shape (`kithost::shape_charge`): by its pixels, and by those within `edge` of its sides.
    fn shape_charge(&self, x: i32, y: i32, w: i32, h: i32, edge: i64) -> u64 {
        let (w, h) = self.inside(x, y, w, h);
        w * h / CHARGE_FILL_PX + h * w.min(2 * edge.max(0) as u64) * CHARGE_EDGE_PX
    }

    /// How far an element with round ends is worked out by pixels (`kithost::round_end`).
    fn round_end(&self, x: i32, y: i32, w: i32, h: i32) -> i64 {
        let (w, h) = self.inside(x, y, w, h);
        (w.min(h) / 2) as i64 + CHARGE_CORNER
    }

    /// A text's height in pixels for a role, and whether its face pays as a bold one (KIT.md, Text: Gothic).
    pub fn role_px(role: i32) -> (i32, bool) {
        match role {
            role::SMALL | role::MONO_SMALL => (34, false),
            role::LABEL => (44, true),
            role::CAPTION => (34, true),
            role::TITLE => (64, true),
            role::DISPLAY => (112, true),
            _ => (44, false),
        }
    }

    /// A text's width as this stand-in measures it: `bytes * px * 55 / 100`.
    pub fn width_of(s: &str, px: i32) -> i32 {
        (s.len() as i64 * px as i64 * 55 / 100) as i32
    }

    #[allow(clippy::too_many_arguments)]
    fn element(
        &mut self,
        kind: &'static str,
        id: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        label: &str,
        style: i32,
        charge: u64,
    ) {
        self.charge(CHARGE_CALL + charge);
        self.hit_region(id, x, y, w, h);
        self.draw(Cmd::Element { kind, id, x, y, w, h, label: label.to_string(), style });
    }

    /// A width given 0 or less: the rest of the body from `x`.
    fn rest_w(&self, x: i32, w: i32) -> i32 {
        if w > 0 {
            w
        } else {
            (self.body.0 - x).max(0)
        }
    }

    /// The texts of the last call, in order (the kit's and Grimoire's, and every element's label).
    pub fn texts(&self) -> Vec<&str> {
        self.commands
            .iter()
            .filter_map(|c| match c {
                Cmd::Text { text, .. } | Cmd::KitText { text, .. } | Cmd::Element { label: text, .. } => {
                    Some(text.as_str())
                }
                _ => None,
            })
            .collect()
    }

    /// The hit region with this id in the last pass, as (x, y, w, h).
    pub fn hit(&self, id: i32) -> Option<(i32, i32, i32, i32)> {
        self.hits.iter().find(|h| h.0 == id).map(|&(_, x, y, w, h)| (x, y, w, h))
    }
}

impl Host for RecHost {
    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, gray: i32) {
        let n = self.shape_charge(x, y, w, h, 0);
        self.charge(CHARGE_CALL + n);
        self.draw(Cmd::FillRect { x, y, w, h, gray });
    }
    fn outline_rect(&mut self, x: i32, y: i32, w: i32, h: i32, thickness: i32, gray: i32) {
        let n = self.shape_charge(x, y, w, h, 0);
        self.charge(CHARGE_CALL + n);
        self.draw(Cmd::OutlineRect { x, y, w, h, thickness, gray });
    }
    fn text(&mut self, x: i32, y: i32, w: i32, h: i32, s: &str, px_milli: i32, face: i32, _center: bool, _gray: i32) {
        self.read_text(s.len());
        let px = (px_milli.max(1) as u64).div_ceil(1000);
        let mut n = drawn_text_charge(s.len(), px, matches!(face, 1..=3));
        if RecHost::width_of(s, px as i32) > w {
            n += CHARGE_SQUARE * (s.len() as u64).min(CHARGE_SQUARE_BYTES).pow(2);
        }
        self.charge(CHARGE_CALL + n);
        self.draw(Cmd::Text { x, y, w, h, text: s.to_string(), px_milli });
    }
    fn text_width(&mut self, s: &str, px_milli: i32, _face: i32) -> i32 {
        self.read_text(s.len());
        self.charge(CHARGE_CALL + CHARGE_MEASURE * s.len() as u64);
        RecHost::width_of(s, px_milli / 1000)
    }
    fn text_height(&mut self, px_milli: i32, _face: i32) -> i32 {
        self.charge(CHARGE_CALL);
        px_milli / 1000 * 6 / 5
    }
    fn state_get(&mut self, buf: &mut [u8]) -> usize {
        let n = self.state.len().min(buf.len());
        buf[..n].copy_from_slice(&self.state[..n]);
        self.charge(CHARGE_CALL + n as u64 / CHARGE_COPY_BYTES);
        n
    }
    fn state_set(&mut self, bytes: &[u8]) {
        self.state = bytes[..bytes.len().min(256 * 1024)].to_vec();
        self.state_sets += 1;
        self.charge(CHARGE_CALL + bytes.len() as u64 / CHARGE_COPY_BYTES);
    }
    fn request_redraw(&mut self, after_ms: i32) {
        self.charge(CHARGE_CALL);
        let floor = crate::render::pacer::host_floor(self.redraw_min) as i32;
        let after = after_ms.clamp(floor, 86_400_000);
        self.redraw = Some(self.redraw.map_or(after, |r| r.min(after)));
        self.redraw_asked.get_or_insert((self.commands.len(), self.fuel));
    }
    fn close(&mut self) {
        self.charge(CHARGE_CALL);
        self.closed = true;
    }
    fn toast(&mut self, s: &str, _ms: i32) {
        self.charge(CHARGE_CALL + CHARGE_BYTE * s.len().min(256) as u64);
        self.toasts.push(s.to_string());
    }
    fn now(&mut self) -> i64 {
        self.charge(CHARGE_CALL);
        self.wall
    }
    fn time_text(&mut self, buf: &mut [u8]) -> usize {
        self.charge(CHARGE_CALL + CHARGE_SYSTEM);
        let t = b"12:00";
        let n = t.len().min(buf.len());
        buf[..n].copy_from_slice(&t[..n]);
        n
    }
    fn battery_percent(&mut self) -> i32 {
        self.charge(CHARGE_CALL + CHARGE_SYSTEM);
        -1
    }
    fn status(&mut self, s: &str) {
        if s.len() > 256 {
            self.stop(format!("a status line of {} bytes", s.len()));
        }
        self.charge(CHARGE_CALL + CHARGE_BYTE * s.len() as u64);
        self.status_line = s.to_string();
    }

    fn kit_level(&mut self) -> i32 {
        self.charge(CHARGE_CALL);
        1
    }
    fn kit_version(&mut self, buf: &mut [u8]) -> usize {
        let v = b"2.5.0";
        let n = v.len().min(buf.len());
        buf[..n].copy_from_slice(&v[..n]);
        self.charge(CHARGE_CALL + CHARGE_BYTE * n as u64);
        n
    }
    fn metric(&mut self, id: i32) -> i32 {
        self.charge(CHARGE_CALL);
        // (KIT.md's table, Gothic; the line heights are this stand-in's own round numbers)
        match id {
            metric::TEXT_BODY => 44,
            metric::TEXT_SMALL => 34,
            metric::TEXT_TITLE => 64,
            metric::TEXT_DISPLAY => 112,
            metric::LINE_BODY | metric::LINE_MONO => 52,
            metric::LINE_SMALL => 40,
            metric::LINE_TITLE => 76,
            metric::LINE_DISPLAY => 132,
            metric::ROW_H => 118,
            metric::ROW_MIN_H => 90,
            metric::BUTTON_H => 96,
            metric::CHIP_H => 88,
            metric::FIELD_H => 112,
            metric::ICON => 60,
            metric::ICON_BUTTON => 96,
            metric::TOUCH_MIN => 90,
            metric::HEADER_H => 150,
            metric::SELECT_H => 88,
            metric::MARGIN => 50,
            metric::GAP => 24,
            metric::ROW_GAP => 16,
            metric::PAD => 30,
            metric::RADIUS => 16,
            metric::LINE => 3,
            metric::SCALE_MILLI => 1000,
            metric::DPI => 300,
            metric::THEME => self.theme,
            metric::FONT => 5,
            metric::STATUS_BAR_H => 0,
            metric::KEYBOARD_TOP => -1,
            metric::BODY_W => self.body.0,
            metric::BODY_H => self.body.1,
            metric::GRAY_INK => 0,
            metric::GRAY_PAPER => 255,
            metric::KEYS_FAST => self.keys_fast,
            metric::REDRAW_MIN => self.redraw_min,
            metric::HOLDS_CLEAN => self.holds_clean,
            metric::GRAY_MUTED => 100,
            metric::GRAY_DISABLED => 170,
            metric::GRAY_RULE => 140,
            _ => -1,
        }
    }
    fn clock_ms(&mut self) -> i64 {
        self.charge(CHARGE_CALL);
        self.clock
    }
    fn kit_text(&mut self, x: i32, y: i32, w: i32, h: i32, s: &str, role: i32, flags: i32) -> i32 {
        self.read_text(s.len());
        let (px, bold) = RecHost::role_px(role);
        let w = self.rest_w(x, w);
        let wrap = flags & flags::WRAP != 0;
        let fit = !wrap && flags & flags::FIT != 0;
        let mut n = drawn_text_charge(s.len(), px as u64, bold);
        let line = px * 6 / 5;
        let taken = if wrap {
            n += CHARGE_WRAP * s.len() as u64;
            // (lines of whole words, as many as the width holds)
            let mut lines = 0;
            for para in s.split('\n') {
                let mut cur = 0;
                lines += 1;
                for word in para.split(' ') {
                    let ww = RecHost::width_of(word, px) + if cur > 0 { RecHost::width_of(" ", px) } else { 0 };
                    if cur > 0 && cur + ww > w {
                        lines += 1;
                        cur = RecHost::width_of(word, px);
                    } else {
                        cur += ww;
                    }
                }
            }
            lines * line
        } else if fit {
            n += CHARGE_SQUARE * (s.len() as u64).pow(2);
            if RecHost::width_of(s, px) > w {
                2 * 40
            } else {
                line
            }
        } else {
            if RecHost::width_of(s, px) > w {
                n += CHARGE_SQUARE * (s.len() as u64).min(CHARGE_SQUARE_BYTES).pow(2);
            }
            line
        };
        self.charge(CHARGE_CALL + n);
        let h = if h > 0 { h } else { taken };
        self.draw(Cmd::KitText { x, y, w, h, text: s.to_string(), role, flags });
        h
    }
    fn measure_width(&mut self, s: &str, role: i32) -> i32 {
        self.read_text(s.len());
        self.charge(CHARGE_CALL + CHARGE_MEASURE * s.len() as u64);
        RecHost::width_of(s, RecHost::role_px(role).0)
    }
    fn button(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, icon: &str, style: i32) -> i32 {
        self.read_text(label.len());
        let h = if h > 0 { h } else { 96 };
        let w = if w > 0 {
            w
        } else {
            (RecHost::width_of(label, 44) + 2 * 30 + if icon.is_empty() { 0 } else { 96 }).max(h)
        };
        let mut n = label_charge(label.len(), true) + CHARGE_BYTE * icon.len() as u64;
        n += 3 * self.shape_charge(x, y, w, h, CHARGE_CORNER);
        if !icon.is_empty() {
            let (iw, ih) = self.inside(x, y, w, h);
            n += icon_charge(iw.min(ih) as i64);
        }
        self.element("button", id, x, y, w, h, label, style, n);
        w
    }
    fn icon_button(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, icon: &str, style: i32) -> i32 {
        let h = if h > 0 { h } else { 96 };
        let w = if w > 0 { w } else { h };
        let (iw, ih) = self.inside(x, y, w, h);
        let n = CHARGE_BYTE * icon.len() as u64
            + 3 * self.shape_charge(x, y, w, h, CHARGE_CORNER)
            + icon_charge(iw.min(ih) as i64);
        self.element("icon_button", id, x, y, w, h, icon, style, n);
        w
    }
    fn row(
        &mut self,
        id: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        icon: &str,
        label: &str,
        style: i32,
        switch: i32,
    ) -> i32 {
        self.read_text(label.len());
        let h = if h > 0 { h } else { 118 };
        let w = self.rest_w(x, w);
        let mut n = CHARGE_BYTE * icon.len() as u64 + label_charge(label.len(), true);
        n += self.shape_charge(x, y, w, h, CHARGE_CORNER);
        if !icon.is_empty() {
            n += icon_charge(CHARGE_SMALL_ICON_PX as i64);
        }
        if switch >= 0 {
            n += CHARGE_SWITCH;
        }
        self.element("row", id, x, y, w, h, label, style, n);
        h
    }
    fn chip(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, selected: bool) -> i32 {
        self.read_text(label.len());
        let h = if h > 0 { h } else { 88 };
        let w = if w > 0 { w } else { (RecHost::width_of(label, 44) + 78).max(170) };
        let n = label_charge(label.len(), false) + 2 * self.shape_charge(x, y, w, h, self.round_end(x, y, w, h));
        self.element("chip", id, x, y, w, h, label, i32::from(selected), n);
        w
    }
    fn field(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, text: &str, hint: &str) -> i32 {
        self.read_text(text.len());
        self.read_text(hint.len());
        let h = if h > 0 { h } else { 112 };
        let w = self.rest_w(x, w);
        // (as the kit's: two frames with round ends, the texts on one line, the clearing mark of 64 px)
        let n = label_charge(text.len(), false)
            + label_charge(hint.len(), false)
            + 2 * self.shape_charge(x, y, w, h, self.round_end(x, y, w, h))
            + icon_charge(CHARGE_SMALL_ICON_PX as i64);
        let shown = if text.is_empty() { hint } else { text };
        self.element("field", id, x, y, w, h, shown, 0, n);
        h
    }
    fn select(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, caption: &str, value: &str) -> i32 {
        self.read_text(caption.len());
        self.read_text(value.len());
        let h = if h > 0 { h } else { 88 };
        let w = self.rest_w(x, w);
        let n = label_charge(caption.len(), false)
            + label_charge(value.len(), false)
            + 2 * self.shape_charge(x, y, w, h, self.round_end(x, y, w, h))
            + icon_charge(CHARGE_SMALL_ICON_PX as i64);
        self.element("select", id, x, y, w, h, &format!("{caption}: {value}"), 0, n);
        h
    }
    fn checkbox(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, checked: bool) -> i32 {
        self.read_text(label.len());
        let h = if h > 0 { h } else { 90 };
        let w = self.rest_w(x, w);
        let n = label_charge(label.len(), true)
            + self.shape_charge(x, y, w, h, 0)
            + 2 * (64 * 64 / 32 + 64 * 64 * 2)
            + icon_charge(64);
        self.element("checkbox", id, x, y, w, h, label, i32::from(checked), n);
        h
    }
    fn card(&mut self, x: i32, y: i32, w: i32, h: i32, style: i32) {
        let h = if h > 0 { h } else { 118 };
        let w = self.rest_w(x, w);
        let n = self.shape_charge(x, y, w, h, CHARGE_CORNER);
        self.element("card", -1, x, y, w, h, "", style, n);
    }
    fn divider(&mut self, x: i32, y: i32, w: i32) {
        let w = self.rest_w(x, w);
        let n = self.shape_charge(x, y, w, 10, 0);
        self.element("divider", -1, x, y, w, 10, "", 0, n);
    }
    fn icon(&mut self, x: i32, y: i32, w: i32, h: i32, name: &str, _tone: i32) {
        let (w, h) = (if w > 0 { w } else { 60 }, if h > 0 { h } else { 60 });
        let (iw, ih) = self.inside(x, y, w, h);
        self.charge(CHARGE_CALL + CHARGE_BYTE * name.len() as u64 + icon_charge(iw.min(ih) as i64));
        self.draw(Cmd::Element { kind: "icon", id: -1, x, y, w, h, label: name.to_string(), style: 0 });
    }
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, gray: i32) {
        let w = self.rest_w(x, w);
        let n = self.shape_charge(x, y, w, h.max(0), 0);
        self.charge(CHARGE_CALL + n);
        self.draw(Cmd::Fill { x, y, w, h, gray });
    }
    fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, _gray: i32, filled: bool, thickness: i32) {
        let w = self.rest_w(x, w);
        let t = if thickness > 0 { thickness } else { 3 };
        let (iw, ih) = self.inside(x, y, w, h.max(0));
        let edge = 16i64.clamp(0, (iw.min(ih) / 2) as i64).max(if filled { 0 } else { t as i64 }) + 2;
        let n = self.shape_charge(x, y, w, h.max(0), edge);
        self.element("frame", -1, x, y, w, h, "", i32::from(filled), n);
    }
    fn clip(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.charge(CHARGE_CALL);
        self.draw(Cmd::Clip { x, y, w, h });
    }
    fn clip_clear(&mut self) {
        self.charge(CHARGE_CALL);
        self.draw(Cmd::ClipClear);
    }
    fn hit(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32) {
        self.charge(CHARGE_CALL);
        self.hit_region(id, x, y, w, h);
    }
    fn list_page(&mut self, n: i32, _page: i32, area_h: i32, pref_h: i32, min_h: i32) -> i64 {
        self.charge(CHARGE_CALL);
        // (a simple stand-in for Settings' paging: rows of `pref_h` when all fit, else of `min_h` at least 72,
        // with 110 px kept for the pager)
        let n = n.clamp(0, 10_000) as i64;
        let gap = 16i64;
        let fits = |h: i64, area: i64| ((area + gap) / (h + gap)).max(1);
        let (rows, h) = if n * (pref_h as i64 + gap) <= area_h as i64 + gap {
            (n.max(1), pref_h as i64)
        } else {
            let h = (min_h as i64).max(72);
            (fits(h, area_h as i64 - 110), h)
        };
        let pages = if n == 0 { 0 } else { (n + rows - 1) / rows };
        rows | h << 16 | gap << 32 | pages << 48
    }
    fn pager(&mut self, prev_id: i32, next_id: i32, x: i32, y: i32, w: i32, page: i32, pages: i32) -> i32 {
        self.charge(CHARGE_CALL);
        if pages <= 1 {
            return 0;
        }
        let w = self.rest_w(x, w);
        let arrow = |s: &RecHost, ax: i32| 3 * s.shape_charge(ax, y, 130, 90, CHARGE_CORNER) + icon_charge(90);
        let n = arrow(self, x) + arrow(self, x + w - 130) + drawn_text_charge(5, 34, false);
        self.charge(n);
        if page > 0 {
            self.hit_region(prev_id, x, y, 130, 90);
        }
        if page + 1 < pages {
            self.hit_region(next_id, x + w - 130, y, 130, 90);
        }
        let label = format!("{}/{}", page + 1, pages);
        self.draw(Cmd::Element { kind: "pager", id: -1, x, y, w, h: 90, label, style: 0 });
        90
    }
    fn key_char(&mut self, code: i32, mods: i32) -> i32 {
        self.charge(CHARGE_CALL);
        // (the digits of Grimoire's hardware keyboard, the US layout: the top row and the keypad; with Ctrl, Alt
        // or Meta held, or on any other key, nothing this stand-in needs)
        if mods & (1 | 4 | 8) != 0 || mods & 2 != 0 {
            return 0;
        }
        let c = match code {
            2..=10 => b'1' + (code - 2) as u8,
            11 | 82 => b'0',
            71..=73 => b'7' + (code - 71) as u8,
            75..=77 => b'4' + (code - 75) as u8,
            79..=81 => b'1' + (code - 79) as u8,
            _ => return 0,
        };
        c as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn charges_follow_the_host_tables() {
        let mut h = RecHost::new(1860, 2402);
        h.begin_call();
        // (APPS.md: a rectangle over the whole body under the status bar, about 140,000)
        h.fill_rect(0, 0, 1860, 2402, 255);
        assert_eq!(h.fuel, 500 + 1860 * 2402 / 32);
        // (a row 1,740 px wide and 120 high with an icon, a switch and a label of 20 bytes: about 97,700)
        h.begin_call();
        h.row(0, 60, 0, 1740, 120, "gear", "abcdefghijklmnopqrst", 0, 1);
        assert!((90_000..105_000).contains(&h.fuel), "{}", h.fuel);
        // (a line of 90 letters 34 px high, not cut short: 98,420)
        h.begin_call();
        h.text(0, 0, 4000, 40, &"a".repeat(90), 34_000, 0, false, 0);
        assert_eq!(h.fuel, 98_420);
    }

    #[test]
    fn limits_are_reported() {
        let mut h = RecHost::new(100, 100);
        h.begin_call();
        for _ in 0..=COMMANDS_MAX {
            h.fill_rect(0, 0, 1, 1, 0);
        }
        assert!(h.stopped.is_some());
        h.begin_call();
        assert!(h.stopped.is_none());
        h.kit_text(0, 0, 10, 10, &"x".repeat(TEXT_MAX + 1), role::BODY, 0);
        assert!(h.stopped.is_some());
    }
}
