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
    /// A kit element (button, row, chip, select, checkbox, card, divider, icon, frame, pager), by name.
    Element {
        kind: &'static str,
        id: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        label: String,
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
/// test sets it, and charges each call from a budget.
///
/// Skeleton: the charges are the fixed 500 a call plus 1 for every 32 pixels of a rectangle; lane L4 brings
/// them to APPS.md's whole table.
#[derive(Clone, Debug, Default)]
pub struct RecHost {
    /// The body the pass draws on (BODY_W, BODY_H).
    pub body: (i32, i32),
    pub commands: Vec<Cmd>,
    pub hits: Vec<(i32, i32, i32, i32, i32)>,
    pub state: Vec<u8>,
    /// How many times `state_set` was called.
    pub state_sets: u32,
    pub clock: i64,
    pub wall: i64,
    /// The soonest redraw asked for, in ms after the call that asked.
    pub redraw: Option<i32>,
    pub closed: bool,
    pub toasts: Vec<String>,
    pub status_line: String,
    /// What the calls since `begin_call` took from their budget.
    pub fuel: u64,
}

/// The budget of one call of the module (APPS.md, Limits).
pub const CALL_FUEL: u64 = 30_000_000;
/// The fixed charge of every import.
const CHARGE_CALL: u64 = 500;

impl RecHost {
    pub fn new(w: i32, h: i32) -> RecHost {
        RecHost { body: (w, h), ..RecHost::default() }
    }

    /// Starts a call of the module: nothing recorded, nothing charged.
    pub fn begin_call(&mut self) {
        self.commands.clear();
        self.hits.clear();
        self.fuel = 0;
        self.redraw = None;
    }

    fn charge(&mut self, n: u64) {
        self.fuel += n;
    }

    /// The part of a rectangle inside the body, in pixels.
    fn area(&self, x: i32, y: i32, w: i32, h: i32) -> u64 {
        let x0 = x.max(0) as i64;
        let y0 = y.max(0) as i64;
        let x1 = (x as i64 + w as i64).min(self.body.0 as i64);
        let y1 = (y as i64 + h as i64).min(self.body.1 as i64);
        if x1 > x0 && y1 > y0 {
            ((x1 - x0) * (y1 - y0)) as u64
        } else {
            0
        }
    }

    fn shape(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let n = CHARGE_CALL + self.area(x, y, w, h) / 32;
        self.charge(n);
    }

    /// A text's height in pixels for a role (KIT.md, Text: Gothic's sizes).
    fn role_px(role: i32) -> i32 {
        match role {
            role::SMALL | role::CAPTION | role::MONO_SMALL => 34,
            role::TITLE => 64,
            role::DISPLAY => 112,
            _ => 44,
        }
    }

    fn element(&mut self, kind: &'static str, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str) {
        self.shape(x, y, w, h);
        if id >= 0 {
            self.hits.push((id, x, y, w, h));
        }
        self.commands.push(Cmd::Element { kind, id, x, y, w, h, label: label.to_string() });
    }

    /// A width given 0 or less: the rest of the body from `x`.
    fn rest_w(&self, x: i32, w: i32) -> i32 {
        if w > 0 {
            w
        } else {
            (self.body.0 - x).max(0)
        }
    }
}

impl Host for RecHost {
    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, gray: i32) {
        self.shape(x, y, w, h);
        self.commands.push(Cmd::FillRect { x, y, w, h, gray });
    }
    fn outline_rect(&mut self, x: i32, y: i32, w: i32, h: i32, thickness: i32, gray: i32) {
        self.shape(x, y, w, h);
        self.commands.push(Cmd::OutlineRect { x, y, w, h, thickness, gray });
    }
    fn text(&mut self, x: i32, y: i32, w: i32, h: i32, s: &str, px_milli: i32, _face: i32, _center: bool, _gray: i32) {
        let px = (px_milli / 1000).clamp(1, 64) as u64;
        self.charge(CHARGE_CALL + s.len() as u64 * 32 * px);
        self.commands.push(Cmd::Text { x, y, w, h, text: s.to_string(), px_milli });
    }
    fn text_width(&mut self, s: &str, px_milli: i32, _face: i32) -> i32 {
        self.charge(CHARGE_CALL + 32 * s.len() as u64);
        (s.len() as i64 * px_milli as i64 / 1000 * 55 / 100) as i32
    }
    fn text_height(&mut self, px_milli: i32, _face: i32) -> i32 {
        self.charge(CHARGE_CALL);
        px_milli / 1000
    }
    fn state_get(&mut self, buf: &mut [u8]) -> usize {
        let n = self.state.len().min(buf.len());
        buf[..n].copy_from_slice(&self.state[..n]);
        self.charge(CHARGE_CALL + n as u64 / 4);
        n
    }
    fn state_set(&mut self, bytes: &[u8]) {
        self.state = bytes[..bytes.len().min(256 * 1024)].to_vec();
        self.state_sets += 1;
        self.charge(CHARGE_CALL + bytes.len() as u64 / 4);
    }
    fn request_redraw(&mut self, after_ms: i32) {
        self.charge(CHARGE_CALL);
        let after = after_ms.clamp(100, 86_400_000);
        self.redraw = Some(self.redraw.map_or(after, |r| r.min(after)));
    }
    fn close(&mut self) {
        self.charge(CHARGE_CALL);
        self.closed = true;
    }
    fn toast(&mut self, s: &str, _ms: i32) {
        self.charge(CHARGE_CALL + 4 * s.len() as u64);
        self.toasts.push(s.to_string());
    }
    fn now(&mut self) -> i64 {
        self.charge(CHARGE_CALL);
        self.wall
    }
    fn time_text(&mut self, buf: &mut [u8]) -> usize {
        self.charge(CHARGE_CALL + 20_000);
        let t = b"12:00";
        let n = t.len().min(buf.len());
        buf[..n].copy_from_slice(&t[..n]);
        n
    }
    fn battery_percent(&mut self) -> i32 {
        self.charge(CHARGE_CALL + 20_000);
        -1
    }
    fn status(&mut self, s: &str) {
        self.charge(CHARGE_CALL + 4 * s.len() as u64);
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
        self.charge(CHARGE_CALL + 4 * n as u64);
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
            metric::THEME => 0,
            metric::FONT => 5,
            metric::STATUS_BAR_H => 0,
            metric::KEYBOARD_TOP => -1,
            metric::BODY_W => self.body.0,
            metric::BODY_H => self.body.1,
            metric::GRAY_INK => 0,
            metric::GRAY_PAPER => 255,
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
        let px = RecHost::role_px(role);
        self.charge(CHARGE_CALL + s.len() as u64 * 32 * px.min(64) as u64);
        let w = self.rest_w(x, w);
        let h = if h > 0 { h } else { px * 6 / 5 };
        self.commands.push(Cmd::KitText { x, y, w, h, text: s.to_string(), role, flags });
        h
    }
    fn measure_width(&mut self, s: &str, role: i32) -> i32 {
        self.charge(CHARGE_CALL + 32 * s.len() as u64);
        s.len() as i32 * RecHost::role_px(role) * 55 / 100
    }
    fn button(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, _icon: &str, _style: i32) -> i32 {
        let h = if h > 0 { h } else { 96 };
        let w = if w > 0 { w } else { (label.len() as i32 * 44 * 55 / 100 + 2 * 30).max(h) };
        self.element("button", id, x, y, w, h, label);
        w
    }
    fn icon_button(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, icon: &str, _style: i32) -> i32 {
        let h = if h > 0 { h } else { 96 };
        let w = if w > 0 { w } else { h };
        self.element("icon_button", id, x, y, w, h, icon);
        w
    }
    fn row(
        &mut self,
        id: i32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        _icon: &str,
        label: &str,
        _style: i32,
        switch: i32,
    ) -> i32 {
        let h = if h > 0 { h } else { 118 };
        let w = self.rest_w(x, w);
        self.element("row", id, x, y, w, h, label);
        if switch >= 0 {
            self.charge(30_000);
        }
        h
    }
    fn chip(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, _selected: bool) -> i32 {
        let h = if h > 0 { h } else { 88 };
        let w = if w > 0 { w } else { (label.len() as i32 * 44 * 55 / 100 + 78).max(170) };
        self.element("chip", id, x, y, w, h, label);
        w
    }
    fn select(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, caption: &str, value: &str) -> i32 {
        let h = if h > 0 { h } else { 88 };
        let w = self.rest_w(x, w);
        let label = format!("{caption}: {value}");
        self.element("select", id, x, y, w, h, &label);
        h
    }
    fn checkbox(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32, label: &str, _checked: bool) -> i32 {
        let h = if h > 0 { h } else { 90 };
        let w = self.rest_w(x, w);
        self.element("checkbox", id, x, y, w, h, label);
        h
    }
    fn card(&mut self, x: i32, y: i32, w: i32, h: i32, _style: i32) {
        let h = if h > 0 { h } else { 118 };
        let w = self.rest_w(x, w);
        self.element("card", -1, x, y, w, h, "");
    }
    fn divider(&mut self, x: i32, y: i32, w: i32) {
        let w = self.rest_w(x, w);
        self.element("divider", -1, x, y, w, 10, "");
    }
    fn icon(&mut self, x: i32, y: i32, w: i32, h: i32, name: &str, _tone: i32) {
        let side = w.min(h).clamp(0, 1024) as u64;
        self.charge(CHARGE_CALL + 2 * side * side + 4 * name.len() as u64);
        self.commands.push(Cmd::Element { kind: "icon", id: -1, x, y, w, h, label: name.to_string() });
    }
    fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, gray: i32) {
        if h <= 0 {
            self.charge(CHARGE_CALL);
            return;
        }
        let w = self.rest_w(x, w);
        self.shape(x, y, w, h);
        self.commands.push(Cmd::Fill { x, y, w, h, gray });
    }
    fn frame(&mut self, x: i32, y: i32, w: i32, h: i32, _gray: i32, _filled: bool, _thickness: i32) {
        if h <= 0 {
            self.charge(CHARGE_CALL);
            return;
        }
        let w = self.rest_w(x, w);
        self.element("frame", -1, x, y, w, h, "");
    }
    fn clip(&mut self, x: i32, y: i32, w: i32, h: i32) {
        self.charge(CHARGE_CALL);
        self.commands.push(Cmd::Clip { x, y, w, h });
    }
    fn clip_clear(&mut self) {
        self.charge(CHARGE_CALL);
        self.commands.push(Cmd::ClipClear);
    }
    fn hit(&mut self, id: i32, x: i32, y: i32, w: i32, h: i32) {
        self.charge(CHARGE_CALL);
        if id >= 0 {
            self.hits.push((id, x, y, w, h));
        }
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
        if pages <= 1 {
            self.charge(CHARGE_CALL);
            return 0;
        }
        let w = self.rest_w(x, w);
        if page > 0 {
            self.element("pager", prev_id, x, y, 130, 90, "<");
        }
        if page + 1 < pages {
            self.element("pager", next_id, x + w - 130, y, 130, 90, ">");
        }
        90
    }
    fn key_char(&mut self, code: i32, mods: i32) -> i32 {
        self.charge(CHARGE_CALL);
        let _ = (code, mods);
        0
    }
}
