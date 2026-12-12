//! The app run outside Grimoire (DESIGN.md 9): `app.wasm` loaded with Grimoire's interpreter and config, fake
//! `grimoire` and `grimoire_kit` imports with their exact signatures, the instruction budget of a call with a
//! charge for each import, the limits of a call, a gray canvas and PNG frames.
//!
//! Skeleton: every import of the app host (`grimoire`) and of kit level 1 (`grimoire_kit`) links, with its exact
//! signature; fills and outlines are drawn exactly, text and kit elements as placeholder boxes; the charges are
//! the fixed 500 a call plus 1 for every 32 pixels of a rectangle and 32 per byte and pixel of a text's height.
//! Lane L2 brings the charges to APPS.md's and KIT.md's tables, adds the 8 x 8 font, the host's refresh model
//! and the panel model, and the word check.

pub mod script;

use std::path::Path;

use wasmi::{
    Caller, Config, Engine, Extern, FuncType, Instance, Linker, Module, Store, StoreLimits, StoreLimitsBuilder,
    TrapCode, Val, ValType,
};

/// A call's instruction budget (APPS.md, Limits).
pub const CALL_FUEL: u64 = 30_000_000;
/// The module's one memory, at most (48 MiB).
pub const MEMORY_MAX: usize = 48 << 20;
pub const TABLE_MAX: usize = 65_536;
pub const COMMANDS_MAX: usize = 4_096;
pub const HITS_MAX: usize = 512;
pub const TEXT_MAX: usize = 1_024;
pub const STATE_MAX: usize = 256 * 1024;
/// The soonest a redraw may be asked for, and the latest (APPS.md, Limits).
pub const REDRAW_MIN_MS: u32 = 100;
pub const REDRAW_MAX_MS: u32 = 86_400_000;

/// The fixed charge of every import.
const CHARGE_CALL: u64 = 500;

/// Every call of the app host's own module, `grimoire`: name, parameter types (`i` i32, `f` f32), result
/// (`v` none, `i` i32, `l` i64). From Grimoire's `apphost.rs` `install_imports`.
pub const GRIMOIRE_CALLS: [(&str, &str, char); 48] = [
    ("fill_rect", "iiiii", 'v'),
    ("outline_rect", "iiiiii", 'v'),
    ("round_rect", "iiiiiiii", 'v'),
    ("line", "fffffi", 'v'),
    ("text", "iiiiiiiiii", 'v'),
    ("text_at", "iiiiiii", 'v'),
    ("text_width", "iiii", 'i'),
    ("text_height", "ii", 'i'),
    ("icon", "iiiiiii", 'v'),
    ("button", "iiiiiiiii", 'v'),
    ("chip", "iiiiiii", 'v'),
    ("row", "iiiiiiiiii", 'v'),
    ("surface", "iiiiii", 'v'),
    ("select", "iiiiiiii", 'v'),
    ("app_tile", "iiiiiiiii", 'v'),
    ("fab", "iiiiii", 'v'),
    ("card", "iiiii", 'v'),
    ("text_field", "iiiiiiiiii", 'v'),
    ("clip", "iiii", 'v'),
    ("clip_clear", "", 'v'),
    ("state_get", "ii", 'i'),
    ("state_set", "ii", 'v'),
    ("setting", "iiii", 'i'),
    ("status", "ii", 'v'),
    ("request_redraw", "i", 'v'),
    ("close", "", 'v'),
    ("show_status_bar", "i", 'v'),
    ("toast", "iii", 'v'),
    ("now", "", 'l'),
    ("now_ms", "", 'l'),
    ("time_text", "ii", 'i'),
    ("date_text", "ii", 'i'),
    ("battery_percent", "", 'i'),
    ("battery_charging", "", 'i'),
    ("wifi_connected", "", 'i'),
    ("wifi_ssid", "ii", 'i'),
    ("screen_width", "", 'i'),
    ("screen_height", "", 'i'),
    ("ui_scale_milli", "", 'i'),
    ("theme", "", 'i'),
    ("status_bar_height", "", 'i'),
    ("http_start", "iiiiiiii", 'i'),
    ("http_poll", "", 'i'),
    ("http_status", "", 'i'),
    ("http_body_len", "", 'i'),
    ("http_body", "ii", 'i'),
    ("http_error", "ii", 'i'),
    ("http_cancel", "", 'v'),
];

/// Every call of the package kit at level 1, `grimoire_kit`, as Grimoire's `kithost.rs` `KIT_CALLS`.
pub const KIT_CALLS: [(&str, &str, char); 28] = [
    ("level", "", 'i'),
    ("version", "ii", 'i'),
    ("metric", "i", 'i'),
    ("clock_ms", "", 'l'),
    ("text", "iiiiiiii", 'i'),
    ("text_lines", "iiiiiiiii", 'i'),
    ("measure_width", "iii", 'i'),
    ("measure_height", "iiii", 'i'),
    ("button", "iiiiiiiiii", 'i'),
    ("icon_button", "iiiiiiii", 'i'),
    ("row", "iiiiiiiiiii", 'i'),
    ("chip", "iiiiiiii", 'i'),
    ("field", "iiiiiiiiiiii", 'i'),
    ("select", "iiiiiiiii", 'i'),
    ("checkbox", "iiiiiiii", 'i'),
    ("card", "iiiii", 'v'),
    ("divider", "iii", 'v'),
    ("icon", "iiiiiii", 'v'),
    ("fill", "iiiii", 'v'),
    ("frame", "iiiiiii", 'v'),
    ("line", "fffffi", 'v'),
    ("clip", "iiii", 'v'),
    ("clip_clear", "", 'v'),
    ("hit", "iiiii", 'v'),
    ("list_page", "iiiii", 'l'),
    ("pager", "iiiiiii", 'i'),
    ("event_points", "ii", 'i'),
    ("key_char", "ii", 'i'),
];

/// An 8-bit gray canvas: 0 black, 255 white.
#[derive(Clone, Debug)]
pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub px: Vec<u8>,
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Canvas {
        Canvas { w, h, px: vec![255; (w.max(0) * h.max(0)) as usize] }
    }

    pub fn clear(&mut self, gray: u8) {
        self.px.fill(gray);
    }

    pub fn get(&self, x: i32, y: i32) -> Option<u8> {
        (x >= 0 && y >= 0 && x < self.w && y < self.h).then(|| self.px[(y * self.w + x) as usize])
    }

    /// Fills a rectangle, cut to the canvas and to `clip`.
    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, gray: u8, clip: Option<[i32; 4]>) {
        let [cx, cy, cw, ch] = clip.unwrap_or([0, 0, self.w, self.h]);
        let x0 = (x as i64).max(cx as i64).max(0);
        let y0 = (y as i64).max(cy as i64).max(0);
        let x1 = (x as i64 + w as i64).min(cx as i64 + cw as i64).min(self.w as i64);
        let y1 = (y as i64 + h as i64).min(cy as i64 + ch as i64).min(self.h as i64);
        for yy in y0..y1.max(y0) {
            let row = (yy * self.w as i64) as usize;
            self.px[row + x0 as usize..row + x1.max(x0) as usize].fill(gray);
        }
    }

    /// An outline `t` pixels thick, inside the rectangle.
    #[allow(clippy::too_many_arguments)]
    pub fn outline(&mut self, x: i32, y: i32, w: i32, h: i32, t: i32, gray: u8, clip: Option<[i32; 4]>) {
        let t = t.clamp(1, w.min(h).max(1));
        self.fill(x, y, w, t, gray, clip);
        self.fill(x, y + h - t, w, t, gray, clip);
        self.fill(x, y, t, h, gray, clip);
        self.fill(x + w - t, y, t, h, gray, clip);
    }

    pub fn write_png(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let file = std::fs::File::create(path).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), self.w as u32, self.h as u32);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| e.to_string())?;
        writer.write_image_data(&self.px).map_err(|e| e.to_string())
    }
}

/// A redraw request: asked at `asked` (the app's clock) for `after` ms later. One stands, the soonest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Redraw {
    pub asked: u32,
    pub after: u32,
}

impl Redraw {
    pub fn due(&self, now: u32) -> bool {
        now.wrapping_sub(self.asked) >= self.after
    }

    pub fn left(&self, now: u32) -> u32 {
        self.after.saturating_sub(now.wrapping_sub(self.asked))
    }
}

/// What the host keeps for the module.
pub struct HostState {
    pub body: (i32, i32),
    pub canvas: Canvas,
    /// The app's clock (`clock_ms`), in ms; wraps as a u32.
    pub clock: u32,
    /// The wall clock, epoch seconds (`now`).
    pub wall: i64,
    pub storage: bool,
    pub state: Vec<u8>,
    pub state_sets: u32,
    pub status: String,
    pub toasts: Vec<String>,
    pub closed: bool,
    pub redraw: Option<Redraw>,
    /// The current call's drawing commands and hit regions.
    pub commands: usize,
    pub hits: Vec<(i32, [i32; 4])>,
    clip: Option<[i32; 4]>,
    limits: StoreLimits,
}

/// What one call of the module did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallReport {
    pub export: &'static str,
    /// Instructions and charges taken from the call's budget.
    pub fuel: u64,
    pub commands: usize,
    /// The export's i32 result, if it has one.
    pub result: Option<i32>,
    /// Why the call was stopped, if it was.
    pub error: Option<String>,
}

impl CallReport {
    /// The share of the budget used, in percent.
    pub fn fuel_pct(&self) -> u64 {
        self.fuel * 100 / CALL_FUEL
    }
}

/// The app, loaded.
pub struct Sim {
    store: Store<HostState>,
    instance: Instance,
    /// The app's clock at the last drawing pass.
    last_draw: u32,
}

fn func_type(params: &str, result: char) -> FuncType {
    let ty = |c: char| match c {
        'f' => ValType::F32,
        'l' => ValType::I64,
        _ => ValType::I32,
    };
    let results: Vec<ValType> = if result == 'v' { Vec::new() } else { vec![ty(result)] };
    FuncType::new(params.chars().map(ty).collect::<Vec<_>>(), results)
}

/// Takes `n` from the call's budget; a call that cannot pay ends as one out of instructions.
fn charge(caller: &mut Caller<'_, HostState>, n: u64) -> Result<(), wasmi::Error> {
    let left = caller.get_fuel().unwrap_or(0);
    if n > left {
        let _ = caller.set_fuel(0);
        return Err(wasmi::Error::from(TrapCode::OutOfFuel));
    }
    let _ = caller.set_fuel(left - n);
    Ok(())
}

fn read_mem(caller: &Caller<'_, HostState>, ptr: i32, len: i32) -> Vec<u8> {
    if ptr < 0 || len <= 0 {
        return Vec::new();
    }
    let Some(memory) = caller.get_export("memory").and_then(Extern::into_memory) else { return Vec::new() };
    let data = memory.data(caller);
    let start = ptr as usize;
    let end = start.saturating_add(len as usize).min(data.len());
    if start >= end {
        return Vec::new();
    }
    data[start..end].to_vec()
}

fn write_mem(caller: &mut Caller<'_, HostState>, ptr: i32, cap: i32, bytes: &[u8]) -> i32 {
    if ptr < 0 || cap <= 0 {
        return 0;
    }
    let Some(memory) = caller.get_export("memory").and_then(Extern::into_memory) else { return 0 };
    let data = memory.data_mut(caller);
    let start = ptr as usize;
    if start >= data.len() {
        return 0;
    }
    let n = bytes.len().min(cap as usize).min(data.len() - start);
    data[start..start + n].copy_from_slice(&bytes[..n]);
    n as i32
}

/// A string argument: its length checked against the limit before memory is read.
fn read_text(caller: &Caller<'_, HostState>, ptr: i32, len: i32) -> Result<String, wasmi::Error> {
    if len as i64 > TEXT_MAX as i64 {
        return Err(wasmi::Error::new(format!("a text of {len} bytes is past the limit of {TEXT_MAX}")));
    }
    Ok(String::from_utf8_lossy(&read_mem(caller, ptr, len)).into_owned())
}

/// The part of a rectangle inside the body, in pixels.
fn area(body: (i32, i32), x: i32, y: i32, w: i32, h: i32) -> u64 {
    let x0 = (x as i64).max(0);
    let y0 = (y as i64).max(0);
    let x1 = (x as i64 + w as i64).min(body.0 as i64);
    let y1 = (y as i64 + h as i64).min(body.1 as i64);
    if x1 > x0 && y1 > y0 {
        ((x1 - x0) * (y1 - y0)) as u64
    } else {
        0
    }
}

/// One more drawing command in this call, within the limit.
fn command(caller: &mut Caller<'_, HostState>) -> Result<(), wasmi::Error> {
    let st = caller.data_mut();
    if st.commands >= COMMANDS_MAX {
        return Err(wasmi::Error::new(format!("more than {COMMANDS_MAX} drawing commands in one call")));
    }
    st.commands += 1;
    Ok(())
}

fn add_hit(caller: &mut Caller<'_, HostState>, id: i32, r: [i32; 4]) -> Result<(), wasmi::Error> {
    if id < 0 {
        return Ok(());
    }
    let st = caller.data_mut();
    if st.hits.len() >= HITS_MAX {
        return Err(wasmi::Error::new(format!("more than {HITS_MAX} hit regions in one call")));
    }
    st.hits.push((id, r));
    Ok(())
}

/// A text's height in pixels for a kit role (KIT.md, Text; Gothic's sizes).
fn role_px(role: i32) -> i32 {
    match role {
        1 | 3 | 6 => 34,
        4 => 64,
        7 => 112,
        _ => 44,
    }
}

/// The kit's metric `id` (KIT.md, Metrics; Gothic's values; the line heights are this simulator's round numbers).
pub fn metric(id: i32, body: (i32, i32)) -> i32 {
    match id {
        1 => 44,
        2 => 34,
        3 => 64,
        4 => 112,
        5 | 9 => 52,
        6 => 40,
        7 => 76,
        8 => 132,
        10 => 118,
        11 => 90,
        12 => 96,
        13 => 88,
        14 => 112,
        15 => 60,
        16 => 96,
        17 => 90,
        18 => 150,
        19 => 88,
        20 => 50,
        21 => 24,
        22 => 16,
        23 => 30,
        24 => 16,
        25 => 3,
        30 => 1000,
        31 => 300,
        32 => 0,
        33 => 5,
        34 => 0,
        35 => -1,
        36 => body.0,
        37 => body.1,
        40 => 0,
        41 => 255,
        42 => 100,
        43 => 170,
        44 => 140,
        _ => -1,
    }
}

/// The text charge: for each byte, 32 for each pixel of its height up to 64 px, half the square above.
fn text_charge(bytes: usize, px: i32) -> u64 {
    let h = px.clamp(1, 768) as u64;
    bytes as u64 * if h <= 64 { 32 * h } else { h * h / 2 }
}

/// Draws a placeholder for a text: a bar for its letters, `px` high, in `gray`.
#[allow(clippy::too_many_arguments)]
fn draw_text_bar(st: &mut HostState, x: i32, y: i32, w: i32, h: i32, bytes: usize, px: i32, gray: u8, align: i32) {
    let px = px.max(1);
    let width = (bytes as i32 * px * 55 / 100).min(if w > 0 { w } else { st.body.0 - x });
    let bar_h = (px * 3 / 5).max(1);
    let x = match align {
        1 => x + (w - width) / 2,
        2 => x + w - width,
        _ => x,
    };
    let h = if h > 0 { h } else { px * 6 / 5 };
    let clip = st.clip;
    st.canvas.fill(x, y + (h - bar_h) / 2, width, bar_h, gray.max(60), clip);
}

/// Draws a placeholder for a kit element: its frame, and its hit region.
fn draw_element(st: &mut HostState, x: i32, y: i32, w: i32, h: i32, thick: i32, filled: bool) {
    let clip = st.clip;
    if filled {
        st.canvas.fill(x, y, w, h, 0, clip);
    } else {
        st.canvas.outline(x, y, w, h, thick, 0, clip);
    }
}

/// The rest of the body from `x`, for a width given 0 or less.
fn rest_w(st: &HostState, x: i32, w: i32) -> i32 {
    if w > 0 {
        w
    } else {
        (st.body.0 - x).max(0)
    }
}

fn args_i32(args: &[Val]) -> [i32; 12] {
    let mut a = [0i32; 12];
    for (k, v) in args.iter().enumerate().take(12) {
        if let Val::I32(v) = v {
            a[k] = *v;
        }
    }
    a
}

/// The work of a `grimoire` call, by name. Returns its result (if it has one).
fn grimoire_call(caller: &mut Caller<'_, HostState>, name: &str, args: &[Val]) -> Result<Option<Val>, wasmi::Error> {
    charge(caller, CHARGE_CALL)?;
    let a = args_i32(args);
    let body = caller.data().body;
    let i = |v: i32| Ok(Some(Val::I32(v)));
    match name {
        "fill_rect" | "outline_rect" | "round_rect" | "surface" | "card" | "button" | "chip" | "row" | "select"
        | "app_tile" | "fab" | "text_field" | "icon" => {
            command(caller)?;
            let (x, y, w, h) = if name == "icon" { (a[2], a[3], a[4], a[5]) } else { (a[0], a[1], a[2], a[3]) };
            charge(caller, area(body, x, y, w, h) / 32)?;
            let st = caller.data_mut();
            let clip = st.clip;
            match name {
                "fill_rect" => st.canvas.fill(x, y, w, h, a[4].clamp(0, 255) as u8, clip),
                "outline_rect" => st.canvas.outline(x, y, w, h, a[4], a[5].clamp(0, 255) as u8, clip),
                _ => draw_element(st, x, y, w, h, 2, false),
            }
            Ok(None)
        }
        "line" => {
            command(caller)?;
            Ok(None)
        }
        "text" | "text_at" => {
            command(caller)?;
            let (ptr, len, px_milli) = if name == "text" { (a[4], a[5], a[6]) } else { (a[2], a[3], a[4]) };
            let s = read_text(caller, ptr, len)?;
            let px = (px_milli / 1000).max(1);
            charge(caller, text_charge(s.len(), px))?;
            let st = caller.data_mut();
            if name == "text" {
                let gray = a[9].clamp(0, 255) as u8;
                draw_text_bar(st, a[0], a[1], a[2], a[3], s.len(), px, gray, if a[8] != 0 { 1 } else { 0 });
            } else {
                draw_text_bar(st, a[0], a[1] - px, 0, px, s.len(), px, a[6].clamp(0, 255) as u8, 0);
            }
            Ok(None)
        }
        "text_width" => {
            let s = read_text(caller, a[0], a[1])?;
            charge(caller, 32 * s.len() as u64)?;
            i((s.len() as i64 * (a[2] as i64 / 1000) * 55 / 100) as i32)
        }
        "text_height" => i((a[0] / 1000).max(1) * 6 / 5),
        "clip" => {
            command(caller)?;
            caller.data_mut().clip = Some([a[0], a[1], a[2].max(0), a[3].max(0)]);
            Ok(None)
        }
        "clip_clear" => {
            command(caller)?;
            caller.data_mut().clip = None;
            Ok(None)
        }
        "state_get" => {
            if !caller.data().storage {
                return i(0);
            }
            let state = caller.data().state.clone();
            charge(caller, state.len().min(a[1].max(0) as usize) as u64 / 4)?;
            i(write_mem(caller, a[0], a[1], &state))
        }
        "state_set" => {
            if !caller.data().storage {
                return Ok(None);
            }
            let bytes = read_mem(caller, a[0], a[1]);
            charge(caller, bytes.len() as u64 / 4)?;
            let st = caller.data_mut();
            st.state = bytes[..bytes.len().min(STATE_MAX)].to_vec();
            st.state_sets += 1;
            Ok(None)
        }
        "setting" => i(0),
        "status" => {
            let s = String::from_utf8_lossy(&read_mem(caller, a[0], a[1].min(256))).into_owned();
            charge(caller, 4 * s.len() as u64)?;
            caller.data_mut().status = s;
            Ok(None)
        }
        "request_redraw" => {
            let st = caller.data_mut();
            let after = (a[0].max(0) as u32).clamp(REDRAW_MIN_MS, REDRAW_MAX_MS);
            let now = st.clock;
            st.redraw = match st.redraw {
                Some(r) if r.left(now) <= after => Some(r),
                _ => Some(Redraw { asked: now, after }),
            };
            Ok(None)
        }
        "close" => {
            caller.data_mut().closed = true;
            Ok(None)
        }
        "show_status_bar" => Ok(None),
        "toast" => {
            let s = String::from_utf8_lossy(&read_mem(caller, a[0], a[1].min(256))).into_owned();
            charge(caller, 4 * s.len() as u64)?;
            caller.data_mut().toasts.push(s);
            Ok(None)
        }
        "now" => Ok(Some(Val::I64(caller.data().wall))),
        "now_ms" => Ok(Some(Val::I64(caller.data().wall * 1000))),
        "time_text" | "date_text" => {
            charge(caller, 20_000)?;
            let t: &[u8] = if name == "time_text" { b"12:00" } else { b"2026-12-12" };
            i(write_mem(caller, a[0], a[1], t))
        }
        "battery_percent" | "battery_charging" => {
            charge(caller, 20_000)?;
            i(if name == "battery_percent" { 80 } else { 0 })
        }
        "wifi_connected" => i(0),
        "wifi_ssid" => i(0),
        "screen_width" => i(body.0),
        "screen_height" => i(body.1),
        "ui_scale_milli" => i(1000),
        "theme" => i(0),
        "status_bar_height" => i(0),
        // (no `network:http` in this simulator: the calls answer as a module without the capability)
        "http_start" => i(-2),
        "http_poll" | "http_body_len" | "http_body" | "http_error" => i(0),
        "http_status" => i(-1),
        "http_cancel" => Ok(None),
        _ => Ok(None),
    }
}

/// The work of a `grimoire_kit` call, by name.
fn kit_call(caller: &mut Caller<'_, HostState>, name: &str, args: &[Val]) -> Result<Option<Val>, wasmi::Error> {
    charge(caller, CHARGE_CALL)?;
    let a = args_i32(args);
    let body = caller.data().body;
    let i = |v: i32| Ok(Some(Val::I32(v)));
    match name {
        "level" => i(1),
        "version" => {
            let v = b"2.5.0";
            charge(caller, 4 * v.len() as u64)?;
            i(write_mem(caller, a[0], a[1], v))
        }
        "metric" => i(metric(a[0], body)),
        "clock_ms" => Ok(Some(Val::I64(caller.data().clock as i64))),
        "text" | "text_lines" => {
            command(caller)?;
            let s = read_text(caller, a[4], a[5])?;
            let px = role_px(a[6]);
            charge(caller, text_charge(s.len(), px))?;
            let st = caller.data_mut();
            let h = if a[3] > 0 { a[3] } else { px * 6 / 5 };
            let tone = [0u8, 100, 170, 255][((a[7] >> 4) & 3) as usize];
            let w = rest_w(st, a[0], a[2]);
            draw_text_bar(st, a[0], a[1], w, h, s.len(), px, tone, a[7] & 3);
            i(if name == "text" { h } else { 1 })
        }
        "measure_width" => {
            let s = read_text(caller, a[0], a[1])?;
            charge(caller, 32 * s.len() as u64)?;
            i(s.len() as i32 * role_px(a[2]) * 55 / 100)
        }
        "measure_height" => {
            let s = read_text(caller, a[0], a[1])?;
            charge(caller, 1024 * s.len() as u64)?;
            i(role_px(a[2]) * 6 / 5)
        }
        "button" | "icon_button" | "row" | "chip" | "field" | "select" | "checkbox" => {
            command(caller)?;
            let (id, x, y) = (a[0], a[1], a[2]);
            let std_h = match name {
                "button" | "icon_button" => 96,
                "row" => 118,
                "chip" | "select" => 88,
                "field" => 112,
                _ => 90,
            };
            let h = if a[4] > 0 { a[4] } else { std_h };
            let w = match name {
                "button" | "chip" | "icon_button" if a[3] <= 0 => {
                    let label = if name == "icon_button" { 0 } else { a[6].max(0) };
                    (label * 44 * 55 / 100 + 78).max(if name == "chip" { 170 } else { h })
                }
                _ => rest_w(caller.data(), x, a[3]),
            };
            charge(caller, area(body, x, y, w, h) / 32)?;
            if name == "row" && a[10] >= 0 {
                charge(caller, 30_000)?;
            }
            add_hit(caller, id, [x, y, w, h])?;
            // (the bytes of its label, drawn as a bar inside the frame)
            let label = match name {
                "row" | "field" => a[8],
                "select" => a[6] + a[8] + 2,
                "icon_button" => 0,
                _ => a[6],
            }
            .clamp(0, TEXT_MAX as i32) as usize;
            let st = caller.data_mut();
            let selected = (name == "row" && a[9] == 1) || (name == "chip" && a[7] != 0);
            draw_element(st, x, y, w, h, if selected { 6 } else { 2 }, false);
            let pad = h / 3;
            draw_text_bar(st, x + pad, y, w - 2 * pad, h, label, 44, 0, if name == "row" { 0 } else { 1 });
            let width = matches!(name, "button" | "icon_button" | "chip");
            i(if width { w } else { h })
        }
        "card" | "frame" | "fill" | "divider" | "icon" => {
            command(caller)?;
            let (x, y) = (a[0], a[1]);
            let st = caller.data();
            let (w, h) = match name {
                "divider" => (rest_w(st, x, a[2]), 3),
                "icon" => (if a[2] > 0 { a[2] } else { 60 }, if a[3] > 0 { a[3] } else { 60 }),
                "card" => (rest_w(st, x, a[2]), if a[3] > 0 { a[3] } else { 118 }),
                _ => (rest_w(st, x, a[2]), a[3]),
            };
            charge(caller, area(body, x, y, w, h) / 32)?;
            let st = caller.data_mut();
            let clip = st.clip;
            match name {
                "fill" => st.canvas.fill(x, y, w, h, a[4].clamp(0, 255) as u8, clip),
                "frame" if a[5] != 0 => st.canvas.fill(x, y, w, h, a[4].clamp(0, 255) as u8, clip),
                "frame" => {
                    st.canvas.outline(x, y, w, h, if a[6] > 0 { a[6] } else { 3 }, a[4].clamp(0, 255) as u8, clip)
                }
                "divider" => st.canvas.fill(x, y, w, 3, 0, clip),
                _ => draw_element(st, x, y, w, h, 2, false),
            }
            Ok(None)
        }
        "line" => {
            command(caller)?;
            Ok(None)
        }
        "clip" => {
            command(caller)?;
            caller.data_mut().clip = Some([a[0], a[1], a[2].max(0), a[3].max(0)]);
            Ok(None)
        }
        "clip_clear" => {
            command(caller)?;
            caller.data_mut().clip = None;
            Ok(None)
        }
        "hit" => {
            add_hit(caller, a[0], [a[1], a[2], a[3], a[4]])?;
            Ok(None)
        }
        "list_page" => {
            let (n, area_h, pref_h, min_h) = (a[0].clamp(0, 10_000) as i64, a[2] as i64, a[3] as i64, a[4] as i64);
            let gap = 16i64;
            let (rows, h) = if n * (pref_h + gap) <= area_h + gap {
                (n.max(1), pref_h)
            } else {
                let h = min_h.max(72);
                (((area_h - 110 + gap) / (h + gap)).max(1), h)
            };
            let pages = if n == 0 { 0 } else { (n + rows - 1) / rows };
            Ok(Some(Val::I64(rows | h << 16 | gap << 32 | pages << 48)))
        }
        "pager" => {
            if a[6] <= 1 {
                return i(0);
            }
            command(caller)?;
            let w = rest_w(caller.data(), a[2], a[4]);
            if a[5] > 0 {
                add_hit(caller, a[0], [a[2], a[3], 130, 90])?;
            }
            if a[5] + 1 < a[6] {
                add_hit(caller, a[1], [a[2] + w - 130, a[3], 130, 90])?;
            }
            let st = caller.data_mut();
            draw_element(st, a[2], a[3], 130, 90, 2, false);
            draw_element(st, a[2] + w - 130, a[3], 130, 90, 2, false);
            i(90)
        }
        "event_points" => i(0),
        "key_char" => i(0),
        _ => Ok(None),
    }
}

impl Sim {
    /// The imports a module asks for, as (module, name).
    pub fn imports(bytes: &[u8]) -> Result<Vec<(String, String)>, String> {
        let engine = Engine::new(&Config::default());
        let module = Module::new(&engine, bytes).map_err(|e| e.to_string())?;
        Ok(module.imports().map(|i| (i.module().to_string(), i.name().to_string())).collect())
    }

    /// Loads a module as Grimoire's app host does: wasmi's default config with fuel, one memory of at most
    /// 48 MiB, one table, every import linked, its start run with a call's budget.
    pub fn load(bytes: &[u8], body: (i32, i32)) -> Result<Sim, String> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes).map_err(|e| format!("The app's WebAssembly is invalid: {e}"))?;
        if let Some(i) =
            module.imports().find(|i| i.module() == "grimoire_kit" && !KIT_CALLS.iter().any(|c| c.0 == i.name()))
        {
            return Err(format!("This app needs a newer Grimoire (grimoire_kit.{}).", i.name()));
        }
        let state = HostState {
            body,
            canvas: Canvas::new(body.0, body.1),
            clock: 0,
            wall: 1_797_000_000,
            storage: true,
            state: Vec::new(),
            state_sets: 0,
            status: String::new(),
            toasts: Vec::new(),
            closed: false,
            redraw: None,
            commands: 0,
            hits: Vec::new(),
            clip: None,
            limits: StoreLimitsBuilder::new()
                .memory_size(MEMORY_MAX)
                .memories(1)
                .tables(1)
                .table_elements(TABLE_MAX)
                .instances(1)
                .build(),
        };
        let mut store = Store::new(&engine, state);
        store.limiter(|st| &mut st.limits);
        store.set_fuel(CALL_FUEL).map_err(|e| e.to_string())?;
        let mut linker = Linker::new(&engine);
        for &(name, params, result) in GRIMOIRE_CALLS.iter() {
            linker
                .func_new(
                    "grimoire",
                    name,
                    func_type(params, result),
                    move |mut caller: Caller<'_, HostState>, args: &[Val], out: &mut [Val]| {
                        if let (Some(v), Some(slot)) = (grimoire_call(&mut caller, name, args)?, out.first_mut()) {
                            *slot = v;
                        }
                        Ok(())
                    },
                )
                .map_err(|e| e.to_string())?;
        }
        for &(name, params, result) in KIT_CALLS.iter() {
            linker
                .func_new(
                    "grimoire_kit",
                    name,
                    func_type(params, result),
                    move |mut caller: Caller<'_, HostState>, args: &[Val], out: &mut [Val]| {
                        if let (Some(v), Some(slot)) = (kit_call(&mut caller, name, args)?, out.first_mut()) {
                            *slot = v;
                        }
                        Ok(())
                    },
                )
                .map_err(|e| e.to_string())?;
        }
        let instance =
            linker.instantiate_and_start(&mut store, &module).map_err(|e| format!("The app could not start: {e}"))?;
        if instance.get_memory(&store, "memory").is_none() {
            return Err("The app has no memory export.".into());
        }
        Ok(Sim { store, instance, last_draw: 0 })
    }

    pub fn state(&self) -> &HostState {
        self.store.data()
    }

    pub fn state_mut(&mut self) -> &mut HostState {
        self.store.data_mut()
    }

    fn begin(&mut self) {
        let st = self.store.data_mut();
        st.commands = 0;
        st.hits.clear();
        st.clip = None;
        let _ = self.store.set_fuel(CALL_FUEL);
    }

    fn end(&mut self, export: &'static str, called: Result<Option<i32>, wasmi::Error>) -> CallReport {
        let fuel = CALL_FUEL.saturating_sub(self.store.get_fuel().unwrap_or(0));
        let (result, error) = match called {
            Ok(r) => (r, None),
            Err(e) => (None, Some(e.to_string())),
        };
        CallReport { export, fuel, commands: self.store.data().commands, result, error }
    }

    /// `app_status_bar`, as the host calls it once before the first frame.
    pub fn status_bar(&mut self) -> CallReport {
        self.begin();
        let called = match self.instance.get_typed_func::<(), i32>(&self.store, "app_status_bar") {
            Ok(f) => f.call(&mut self.store, ()).map(Some),
            Err(_) => Ok(None),
        };
        self.end("app_status_bar", called)
    }

    /// A drawing pass: the body filled white, then `app_draw`. A redraw request whose time has come is answered.
    pub fn draw(&mut self) -> CallReport {
        let now = self.store.data().clock;
        if self.store.data().redraw.is_some_and(|r| r.due(now)) {
            self.store.data_mut().redraw = None;
        }
        self.begin();
        self.store.data_mut().canvas.clear(255);
        let (w, h) = self.store.data().body;
        let elapsed = now.wrapping_sub(self.last_draw) as i32;
        self.last_draw = now;
        let called = match self.instance.get_typed_func::<(i32, i32, i32, i32), ()>(&self.store, "app_draw") {
            Ok(f) => f.call(&mut self.store, (w, h, 1000, elapsed)).map(|_| None),
            Err(e) => Err(wasmi::Error::new(format!("The app has no app_draw export: {e}"))),
        };
        self.end("app_draw", called)
    }

    /// `kit_event(kind, id, a, b, c)`.
    pub fn event(&mut self, kind: i32, id: i32, a: i32, b: i32, c: i32) -> CallReport {
        self.begin();
        let called = match self.instance.get_typed_func::<(i32, i32, i32, i32, i32), i32>(&self.store, "kit_event") {
            Ok(f) => f.call(&mut self.store, (kind, id, a, b, c)).map(Some),
            Err(_) => Ok(None),
        };
        self.end("kit_event", called)
    }

    /// A key pressed (`down`) or let go: a KEY event.
    pub fn key(&mut self, code: i32, mods: i32, down: bool) -> CallReport {
        self.event(6, code, mods, down as i32, 0)
    }

    /// A tap on the last pass's hit region `id`, at its centre (a TAP event).
    pub fn tap(&mut self, id: i32) -> CallReport {
        let r = self.store.data().hits.iter().find(|h| h.0 == id).map(|h| h.1).unwrap_or([0, 0, 0, 0]);
        self.event(1, id, r[0] + r[2] / 2, r[1] + r[3] / 2, 0)
    }

    /// `app_stop`.
    pub fn stop(&mut self) -> CallReport {
        self.begin();
        let called = match self.instance.get_typed_func::<(), ()>(&self.store, "app_stop") {
            Ok(f) => f.call(&mut self.store, ()).map(|_| None),
            Err(_) => Ok(None),
        };
        self.end("app_stop", called)
    }

    /// Moves the app's clock on.
    pub fn advance(&mut self, ms: u32) {
        let st = self.store.data_mut();
        st.clock = st.clock.wrapping_add(ms);
    }

    /// Whether a redraw request's time has come.
    pub fn redraw_due(&self) -> bool {
        let st = self.store.data();
        st.redraw.is_some_and(|r| r.due(st.clock))
    }

    pub fn png(&self, path: &Path) -> Result<(), String> {
        self.store.data().canvas.write_png(path)
    }
}
