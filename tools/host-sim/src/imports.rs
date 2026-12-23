//! The imports, `grimoire` and `grimoire_kit`, as Grimoire's `apphost.rs` `install_imports` and `kithost.rs`
//! work them: every call pays the fixed charge first, a drawing call needs room for one more command, a text's
//! length is checked against the limits before it is read, the work is paid for, and a drawing call records its
//! command. Nothing is drawn during a call: the commands of a drawing pass that ended well are drawn after it
//! (render.rs), as the host draws them.

use wasmi::{Caller, Extern, StoreLimits, TrapCode, Val};

use crate::charges::{self, Face, CHARGE_BYTE, CHARGE_CALL, CHARGE_CORNER, CHARGE_MEASURE, CHARGE_SMALL_ICON_PX};
use crate::font;
use crate::geom::{drawn, Rect};
use crate::kit;
use crate::refresh::Grimoire;

/// The limits of a call and of the module (APPS.md, Limits).
pub const MEMORY_MAX: usize = 48 << 20;
pub const TABLE_MAX: usize = 65_536;
pub const COMMANDS_MAX: usize = 4_096;
pub const HITS_MAX: usize = 512;
pub const TEXT_MAX: usize = 1_024;
pub const CALL_TEXT_MAX: usize = 64 * 1024;
pub const STATE_MAX: usize = 256 * 1024;
pub const CALL_STATE_MAX: usize = 16 * STATE_MAX;
pub const ICON_NAME_MAX: usize = 64;
pub const STATUS_MAX: usize = 256;
pub const TOAST_MAX: usize = 256;
pub const SETTING_KEY_MAX: usize = 64;
pub const VERSION_MAX: usize = 32;
pub const REDRAW_MIN_MS: i32 = 100;
pub const REDRAW_MAX_MS: i32 = 86_400_000;
/// The least floor a host may have for asked-for passes: a computer's screen of 250 Hz (a panel's least is the
/// Supernote port's 50, Grimoire #542).
pub const REDRAW_FLOOR_LEAST_MS: i32 = 4;

/// A host's floor for asked-for passes from what it answers for the kit's metric `REDRAW_MIN` (52): the answer from
/// 4 to 100 ms; an older Grimoire answers -1 and holds requests to `REDRAW_MIN_MS`, as does anything else.
pub fn redraw_floor(answer: i32) -> i32 {
    if (REDRAW_FLOOR_LEAST_MS..=REDRAW_MIN_MS).contains(&answer) {
        answer
    } else {
        REDRAW_MIN_MS
    }
}
pub const LINE_WIDTH_MAX: f32 = 4096.0;
pub const THICK_REACH: i32 = 1 << 17;
pub const KIT_THICKNESS_MAX: i32 = 4096;
pub const KIT_LEVEL: i32 = 1;
pub const POINT_BYTES: usize = 8;

/// What `version` answers: the simulator stands for a Grimoire with kit level 1.
pub const VERSION: &str = "2.3.1-host-sim";

/// A redraw request: asked at `asked` by the app's clock for `after` ms later. One stands, the soonest asked for
/// (`wasmhost::Redraw`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Redraw {
    pub asked: u32,
    pub after: u32,
}

impl Redraw {
    pub fn asked(was: Option<Redraw>, now: u32, after: u32) -> Redraw {
        match was {
            Some(w) if w.left(now) <= after => w,
            _ => Redraw { asked: now, after },
        }
    }

    pub fn due(&self, now: u32) -> bool {
        now.wrapping_sub(self.asked) >= self.after
    }

    pub fn left(&self, now: u32) -> u32 {
        self.after.saturating_sub(now.wrapping_sub(self.asked))
    }
}

/// A drawing command, as recorded during a call, its numbers as the module gave them.
#[derive(Clone, Debug, PartialEq)]
pub enum Cmd {
    Fill(Rect, u8),
    Outline(Rect, i32, u8),
    Round(Rect, i32, u8, bool, i32),
    Line(f32, f32, f32, f32, f32, u8),
    Text(Rect, String, f32, Face, bool, u8),
    TextAt(i32, i32, String, f32, Face, u8),
    Icon(String, Rect, u8),
    Button(Rect, String, String, i32),
    Chip(Rect, String, bool),
    Row(Rect, String, String, i32, i32),
    Surface(Rect, bool, i32),
    Select(Rect, String, String),
    AppTile(Rect, String, String, bool),
    Fab(Rect, String),
    Card(Rect, i32),
    TextField(Rect, String, String, String),
    Clip(Rect),
    ClipClear,
    KitText(Rect, String, i32, i32),
    KitLines(Rect, Vec<String>, i32, i32),
    KitButton(Rect, String, String, i32),
    KitIconButton(Rect, String, i32),
    KitRow(Rect, String, String, i32, i32),
    KitChip(Rect, String, bool),
    KitField(Rect, String, String, String, bool),
    KitSelect(Rect, String, String),
    KitCheckbox(Rect, String, bool),
    KitCard(Rect, i32),
    KitDivider(Rect),
    KitIcon(Rect, String, u8),
    KitFill(Rect, u8),
    KitFrame(Rect, u8, bool, i32),
    KitPager(Rect, i32, i32),
}

/// What the host keeps for the module, as the imports see it.
pub struct HostState {
    /// The body the app draws on: the screen under the status bar when it shows.
    pub body: (i32, i32),
    pub screen: (i32, i32),
    /// The status bar shown (`show_status_bar`, `app_status_bar`).
    pub status_bar: bool,
    /// The current call's commands and hit regions, and what it has read and moved against the limits.
    pub commands: Vec<Cmd>,
    pub hits: Vec<(i32, Rect)>,
    pub text_bytes: usize,
    pub state_bytes: usize,
    /// The limit a call went past, when that is why it was stopped.
    pub past: Option<String>,
    /// `storage:app-local`, and the state (written to the state file after a call that changed it).
    pub storage: bool,
    pub state: Vec<u8>,
    pub state_dirty: bool,
    /// The app's settings, as its settings page saved them: (key, value).
    pub settings: Vec<(String, String)>,
    pub close_requested: bool,
    pub status: String,
    pub toast: Option<(String, u32)>,
    pub redraw: Option<Redraw>,
    /// What the host answers for the kit's metric `REDRAW_MIN` (52): -1 as Grimoire before #542 (its floor is 100
    /// ms), or the host's floor for asked-for passes, which `request_redraw` holds a request to (`redraw_floor`).
    pub redraw_min: i32,
    /// Which Grimoire it is: what it answers for `KEYS_FAST` (50) and `HOLDS_CLEAN` (53), 1 or -1.
    pub grimoire: Grimoire,
    /// The app's clock (`clock_ms`), and the wall clock in ms since the epoch (`now`, `now_ms`, the time and date),
    /// at the start of the call.
    pub clock: u32,
    pub wall_ms: i64,
    /// How fast the device runs the module, in fuel a millisecond; 0: a call takes no time. Otherwise the clocks
    /// move on through a call with the fuel it has used (`Sim::fuel_per_ms`).
    pub fuel_per_ms: u64,
    /// The points of the DRAG_MOVE being handled.
    pub points: Vec<(i32, i32)>,
    pub limits: StoreLimits,
}

type Res<T> = Result<T, wasmi::Error>;

fn out_of_fuel() -> wasmi::Error {
    wasmi::Error::from(TrapCode::OutOfFuel)
}

/// Takes `n` from the call's budget; a call that cannot pay ends as one that used up its instructions
/// (`wasmhost::charge`).
fn charge(caller: &mut Caller<'_, HostState>, n: u64) -> Res<()> {
    let left = caller.get_fuel().unwrap_or(0);
    if n > left {
        let _ = caller.set_fuel(0);
        return Err(out_of_fuel());
    }
    let _ = caller.set_fuel(left - n);
    Ok(())
}

/// A call that went past a limit ends as one out of instructions, the limit kept for the report (`past`).
fn past(st: &mut HostState, limit: &str, max: usize) -> wasmi::Error {
    st.past = Some(format!("{limit} ({max})"));
    out_of_fuel()
}

fn called(caller: &mut Caller<'_, HostState>) -> Res<()> {
    charge(caller, CHARGE_CALL)
}

/// How long the call has run so far, in ms, by the fuel it has used (0 when calls take no time).
fn spent_ms(caller: &Caller<'_, HostState>) -> u64 {
    let spent = charges::CALL_FUEL.saturating_sub(caller.get_fuel().unwrap_or(0));
    spent.checked_div(caller.data().fuel_per_ms).unwrap_or(0)
}

/// The app's clock now, at this point of the call (as Grimoire reads its clock when the import runs).
fn clock_now(caller: &Caller<'_, HostState>) -> u32 {
    caller.data().clock.wrapping_add(spent_ms(caller) as u32)
}

/// The wall clock now, at this point of the call.
fn wall_now(caller: &Caller<'_, HostState>) -> i64 {
    caller.data().wall_ms + spent_ms(caller) as i64
}

fn asked_of_the_system(caller: &mut Caller<'_, HostState>) -> Res<()> {
    charge(caller, CHARGE_CALL + charges::CHARGE_SYSTEM)
}

fn room_for_command(st: &mut HostState) -> Res<()> {
    if st.commands.len() >= COMMANDS_MAX {
        return Err(past(st, "the drawing commands of a call", COMMANDS_MAX));
    }
    Ok(())
}

fn drawing(caller: &mut Caller<'_, HostState>) -> Res<()> {
    called(caller)?;
    room_for_command(caller.data_mut())
}

fn hit_room(st: &mut HostState, id: i32) -> Res<()> {
    if id >= 0 && st.hits.len() >= HITS_MAX {
        return Err(past(st, "the hit regions of a call", HITS_MAX));
    }
    Ok(())
}

/// `read_mem` and `write_mem` are copied from Grimoire at `cd1f52b0` (`rust/src/wasmhost.rs`, GPL-3.0-or-later, as
/// this repository): the same reads and writes, so an app's bad pointer fails here as there.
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

/// A text of the call: its length checked against the limit of one text and of the call's texts, `cost` of its
/// length paid, then read (`call_text`, `text_of`).
fn text(caller: &mut Caller<'_, HostState>, ptr: i32, len: i32, cost: impl FnOnce(usize) -> u64) -> Res<String> {
    let n = len.max(0) as usize;
    let st = caller.data_mut();
    if n > TEXT_MAX {
        return Err(past(st, "the bytes of one text", TEXT_MAX));
    }
    if st.text_bytes + n > CALL_TEXT_MAX {
        return Err(past(st, "the bytes of the texts of a call", CALL_TEXT_MAX));
    }
    st.text_bytes += n;
    charge(caller, cost(n))?;
    Ok(String::from_utf8_lossy(&read_mem(caller, ptr, len)).into_owned())
}

/// An icon's name: one longer than any is not read (and not paid for), and draws as a name of no icon.
fn icon_name(caller: &mut Caller<'_, HostState>, ptr: i32, len: i32) -> Res<String> {
    if len.max(0) as usize > ICON_NAME_MAX {
        return Ok("?".to_string());
    }
    charge(caller, len.max(0) as u64 * CHARGE_BYTE)?;
    Ok(String::from_utf8_lossy(&read_mem(caller, ptr, len)).into_owned())
}

fn state_moved(st: &mut HostState, n: usize) -> Res<()> {
    if st.state_bytes + n > CALL_STATE_MAX {
        return Err(past(st, "the bytes of state moved in a call", CALL_STATE_MAX));
    }
    st.state_bytes += n;
    Ok(())
}

fn thick(t: i32) -> i32 {
    t.clamp(-THICK_REACH, THICK_REACH)
}

fn text_px(px_milli: i32) -> f32 {
    px_milli.clamp(1, charges::TEXT_PX_MAX as i32 * 1000) as f32 / 1000.0
}

fn gray(v: i32) -> u8 {
    v.clamp(0, 255) as u8
}

fn rest_w(st: &HostState, x: i32, w: i32) -> i32 {
    if w > 0 {
        return w;
    }
    (st.body.0 as i64 - x as i64).clamp(0, i32::MAX as i64) as i32
}

fn or(v: i32, standard: i32) -> i32 {
    if v > 0 {
        v
    } else {
        standard
    }
}

fn push(st: &mut HostState, cmd: Cmd) {
    st.commands.push(cmd);
}

fn push_hit(st: &mut HostState, cmd: Option<Cmd>, id: i32, r: Rect) {
    st.commands.extend(cmd);
    if id >= 0 {
        st.hits.push((id, r));
    }
}

/// The arguments of a call, by position.
struct Args<'a>(&'a [Val]);

impl Args<'_> {
    fn i(&self, k: usize) -> i32 {
        self.0.get(k).and_then(Val::i32).unwrap_or(0)
    }

    fn f(&self, k: usize) -> f32 {
        self.0.get(k).and_then(Val::f32).map_or(0.0, |v| v.to_float())
    }

    fn rect(&self, k: usize) -> Rect {
        Rect::new(self.i(k), self.i(k + 1), self.i(k + 2), self.i(k + 3))
    }
}

/// Days since 1970-01-01 as a civil date (the proleptic Gregorian calendar).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// The wall clock's time, "HH:MM" (24 hours, UTC: the simulator has no time zone).
pub fn time_text(wall_ms: i64) -> String {
    let s = wall_ms.div_euclid(1000).rem_euclid(86_400);
    format!("{:02}:{:02}", s / 3600, s % 3600 / 60)
}

pub fn date_text(wall_ms: i64) -> String {
    let (y, m, d) = civil(wall_ms.div_euclid(86_400_000));
    format!("{y:04}-{m:02}-{d:02}")
}

/// The work of a `grimoire` call. Returns its result, if it has one.
pub fn grimoire_call(caller: &mut Caller<'_, HostState>, name: &str, args: &[Val]) -> Res<Option<Val>> {
    let a = Args(args);
    let i = |v: i32| Ok(Some(Val::I32(v)));
    match name {
        "fill_rect" | "outline_rect" => {
            drawing(caller)?;
            let r = a.rect(0);
            let n = charges::shape_charge(caller.data().body, r, 0);
            charge(caller, n)?;
            let cmd =
                if name == "fill_rect" { Cmd::Fill(r, gray(a.i(4))) } else { Cmd::Outline(r, a.i(4), gray(a.i(5))) };
            push(caller.data_mut(), cmd);
            Ok(None)
        }
        "round_rect" => {
            drawing(caller)?;
            let (r, radius, t) = (a.rect(0), a.i(4), a.i(7));
            let body = caller.data().body;
            let d = drawn(body, r);
            let edge = radius.clamp(0, (d.w.min(d.h) / 2).max(0)).max(thick(t)) as i64 + 2;
            charge(caller, charges::shape_charge(body, r, edge))?;
            push(caller.data_mut(), Cmd::Round(r, radius, gray(a.i(5)), a.i(6) != 0, t));
            Ok(None)
        }
        "line" => {
            drawing(caller)?;
            let (x0, y0, x1, y1) = (a.f(0), a.f(1), a.f(2), a.f(3));
            #[allow(clippy::manual_clamp)]
            let width = a.f(4).max(0.1).min(LINE_WIDTH_MAX);
            charge(caller, charges::line_charge(caller.data().body, x0, y0, x1, y1, width))?;
            push(caller.data_mut(), Cmd::Line(x0, y0, x1, y1, width, gray(a.i(5))));
            Ok(None)
        }
        "text" => {
            drawing(caller)?;
            let (r, len, px, face) = (a.rect(0), a.i(5), text_px(a.i(6)), Face::of(a.i(7)));
            let s = text(caller, a.i(4), len, |n| charges::drawn_text_charge(n, px, face))?;
            // (a text wider than its room is cut short, by steps that each measure it again)
            if font::measure(px, &s) > drawn(caller.data().body, r).w {
                charge(caller, charges::cut_text_charge(len.max(0) as usize))?;
            }
            push(caller.data_mut(), Cmd::Text(r, s, px, face, a.i(8) != 0, gray(a.i(9))));
            Ok(None)
        }
        "text_at" => {
            drawing(caller)?;
            let (px, face) = (text_px(a.i(4)), Face::of(a.i(5)));
            let s = text(caller, a.i(2), a.i(3), |n| charges::drawn_text_charge(n, px, face))?;
            push(caller.data_mut(), Cmd::TextAt(a.i(0), a.i(1), s, px, face, gray(a.i(6))));
            Ok(None)
        }
        "text_width" => {
            called(caller)?;
            let s = text(caller, a.i(0), a.i(1), |n| n as u64 * CHARGE_MEASURE)?;
            i(font::measure(text_px(a.i(2)), &s))
        }
        "text_height" => {
            called(caller)?;
            // (the font's ascent and descent: this font's cell)
            i(text_px(a.i(0)).ceil() as i32)
        }
        "icon" => {
            drawing(caller)?;
            let name = icon_name(caller, a.i(0), a.i(1))?;
            let r = a.rect(2);
            charge(caller, charges::icon_in(caller.data().body, r, 1))?;
            push(caller.data_mut(), Cmd::Icon(name, r, gray(a.i(6))));
            Ok(None)
        }
        "button" => {
            drawing(caller)?;
            let r = a.rect(0);
            charge(caller, 3 * charges::shape_charge(caller.data().body, r, CHARGE_CORNER))?;
            let label = text(caller, a.i(4), a.i(5), |n| charges::label_charge(n, true))?;
            let icon = icon_name(caller, a.i(6), a.i(7))?;
            if !icon.is_empty() {
                charge(caller, charges::icon_in(caller.data().body, r, 1))?;
            }
            push(caller.data_mut(), Cmd::Button(r, label, icon, a.i(8)));
            Ok(None)
        }
        "chip" => {
            drawing(caller)?;
            let r = a.rect(0);
            let body = caller.data().body;
            charge(caller, 2 * charges::shape_charge(body, r, charges::round_end(body, r)))?;
            let label = text(caller, a.i(4), a.i(5), |n| charges::label_charge(n, false))?;
            push(caller.data_mut(), Cmd::Chip(r, label, a.i(6) != 0));
            Ok(None)
        }
        "row" => {
            drawing(caller)?;
            let (r, switch) = (a.rect(0), a.i(9));
            charge(caller, charges::shape_charge(caller.data().body, r, CHARGE_CORNER))?;
            let icon = icon_name(caller, a.i(4), a.i(5))?;
            let small = if icon.is_empty() { 0 } else { charges::icon_charge(CHARGE_SMALL_ICON_PX) }
                + if switch >= 0 { charges::CHARGE_SWITCH } else { 0 };
            charge(caller, small)?;
            let label = text(caller, a.i(6), a.i(7), |n| charges::label_charge(n, true))?;
            push(caller.data_mut(), Cmd::Row(r, icon, label, a.i(8), switch));
            Ok(None)
        }
        "surface" => {
            drawing(caller)?;
            let (r, filled, t) = (a.rect(0), a.i(4) != 0, a.i(5));
            let body = caller.data().body;
            charge(caller, charges::shape_charge(body, r, CHARGE_CORNER))?;
            let edge = CHARGE_CORNER + if filled { 0 } else { thick(t).max(0) as i64 };
            charge(caller, charges::shape_charge(body, r, edge))?;
            push(caller.data_mut(), Cmd::Surface(r, filled, t));
            Ok(None)
        }
        "select" => {
            drawing(caller)?;
            let r = a.rect(0);
            let body = caller.data().body;
            charge(caller, 2 * charges::shape_charge(body, r, charges::round_end(body, r)))?;
            charge(caller, charges::icon_charge(CHARGE_SMALL_ICON_PX))?;
            let caption = text(caller, a.i(4), a.i(5), |n| charges::label_charge(n, false))?;
            let value = text(caller, a.i(6), a.i(7), |n| charges::label_charge(n, false))?;
            push(caller.data_mut(), Cmd::Select(r, caption, value));
            Ok(None)
        }
        "app_tile" => {
            drawing(caller)?;
            let r = a.rect(0);
            charge(caller, 2 * charges::shape_charge(caller.data().body, r, CHARGE_CORNER))?;
            let icon = icon_name(caller, a.i(4), a.i(5))?;
            charge(caller, charges::icon_in(caller.data().body, r, 1))?;
            let label = text(caller, a.i(6), a.i(7), |n| charges::label_charge(n, false))?;
            push(caller.data_mut(), Cmd::AppTile(r, icon, label, a.i(8) != 0));
            Ok(None)
        }
        "fab" => {
            drawing(caller)?;
            let r = a.rect(0);
            let body = caller.data().body;
            charge(caller, charges::shape_charge(body, r, charges::round_end(body, r)))?;
            let icon = icon_name(caller, a.i(4), a.i(5))?;
            charge(caller, charges::icon_in(body, r, 2))?;
            push(caller.data_mut(), Cmd::Fab(r, icon));
            Ok(None)
        }
        "card" => {
            drawing(caller)?;
            let r = a.rect(0);
            charge(caller, charges::shape_charge(caller.data().body, r, CHARGE_CORNER))?;
            push(caller.data_mut(), Cmd::Card(r, a.i(4)));
            Ok(None)
        }
        "text_field" => {
            drawing(caller)?;
            let r = a.rect(0);
            let body = caller.data().body;
            charge(caller, 2 * charges::shape_charge(body, r, charges::round_end(body, r)))?;
            let icon = icon_name(caller, a.i(4), a.i(5))?;
            if !icon.is_empty() {
                let tall = drawn(body, r).h as i64;
                charge(caller, charges::icon_charge(tall.max(CHARGE_SMALL_ICON_PX)))?;
            }
            charge(caller, charges::icon_charge(CHARGE_SMALL_ICON_PX))?;
            let t = text(caller, a.i(6), a.i(7), |n| charges::label_charge(n, false))?;
            let hint = text(caller, a.i(8), a.i(9), |n| charges::label_charge(n, false))?;
            push(caller.data_mut(), Cmd::TextField(r, icon, t, hint));
            Ok(None)
        }
        "clip" => {
            drawing(caller)?;
            push(caller.data_mut(), Cmd::Clip(a.rect(0)));
            Ok(None)
        }
        "clip_clear" => {
            drawing(caller)?;
            push(caller.data_mut(), Cmd::ClipClear);
            Ok(None)
        }
        "state_get" => {
            called(caller)?;
            if !caller.data().storage {
                return i(0);
            }
            let n = caller.data().state.len().min(a.i(1).max(0) as usize);
            state_moved(caller.data_mut(), n)?;
            charge(caller, charges::copy_charge(n))?;
            let state = caller.data().state[..n].to_vec();
            i(write_mem(caller, a.i(0), a.i(1), &state))
        }
        "state_set" => {
            called(caller)?;
            if !caller.data().storage {
                return Ok(None);
            }
            // (the first STATE_MAX bytes are the state: no more than those are read)
            let n = (a.i(1).max(0) as usize).min(STATE_MAX);
            state_moved(caller.data_mut(), n)?;
            charge(caller, charges::copy_charge(n))?;
            let state = read_mem(caller, a.i(0), n as i32);
            let st = caller.data_mut();
            st.state = state;
            st.state_dirty = true;
            Ok(None)
        }
        "setting" => {
            called(caller)?;
            let key_len = a.i(1);
            if key_len.max(0) as usize > SETTING_KEY_MAX {
                return i(0);
            }
            charge(caller, key_len.max(0) as u64 * CHARGE_BYTE)?;
            let key = read_mem(caller, a.i(0), key_len);
            let value = caller
                .data()
                .settings
                .iter()
                .find(|(k, _)| k.as_bytes() == key.as_slice())
                .map(|(_, v)| v.as_bytes().to_vec())
                .unwrap_or_default();
            charge(caller, value.len().min(a.i(3).max(0) as usize) as u64 * CHARGE_BYTE)?;
            i(write_mem(caller, a.i(2), a.i(3), &value))
        }
        "status" => {
            called(caller)?;
            let len = a.i(1);
            if len.max(0) as usize > STATUS_MAX {
                return Err(past(caller.data_mut(), "the bytes of the status line", STATUS_MAX));
            }
            charge(caller, len.max(0) as u64 * CHARGE_BYTE)?;
            caller.data_mut().status = String::from_utf8_lossy(&read_mem(caller, a.i(0), len)).into_owned();
            Ok(None)
        }
        "request_redraw" => {
            called(caller)?;
            let floor = redraw_floor(caller.data().redraw_min);
            let after = a.i(0).clamp(floor, REDRAW_MAX_MS) as u32;
            // (stamped with the clock when the call is made, as the host's `now_ms()` is, not the call's start)
            let at = clock_now(caller);
            let st = caller.data_mut();
            st.redraw = Some(Redraw::asked(st.redraw, at, after));
            Ok(None)
        }
        "close" => {
            called(caller)?;
            caller.data_mut().close_requested = true;
            Ok(None)
        }
        "show_status_bar" => {
            called(caller)?;
            caller.data_mut().status_bar = a.i(0) != 0;
            Ok(None)
        }
        "toast" => {
            called(caller)?;
            let n = a.i(1).clamp(0, TOAST_MAX as i32);
            charge(caller, n as u64 * CHARGE_BYTE)?;
            let t = String::from_utf8_lossy(&read_mem(caller, a.i(0), n)).into_owned();
            caller.data_mut().toast = Some((t, a.i(2).clamp(500, 30_000) as u32));
            Ok(None)
        }
        "now" => {
            called(caller)?;
            Ok(Some(Val::I64(wall_now(caller).div_euclid(1000))))
        }
        "now_ms" => {
            called(caller)?;
            Ok(Some(Val::I64(wall_now(caller))))
        }
        "time_text" | "date_text" => {
            asked_of_the_system(caller)?;
            let wall = wall_now(caller);
            let s = if name == "time_text" { time_text(wall) } else { date_text(wall) };
            i(write_mem(caller, a.i(0), a.i(1), s.as_bytes()))
        }
        "battery_percent" => {
            asked_of_the_system(caller)?;
            i(80)
        }
        "battery_charging" => {
            asked_of_the_system(caller)?;
            i(0)
        }
        "wifi_connected" | "wifi_ssid" | "theme" => {
            called(caller)?;
            i(0)
        }
        "screen_width" => {
            called(caller)?;
            i(caller.data().screen.0)
        }
        "screen_height" => {
            called(caller)?;
            i(caller.data().screen.1)
        }
        "ui_scale_milli" => {
            called(caller)?;
            i(1000)
        }
        "status_bar_height" => {
            called(caller)?;
            i(kit::STATUS_BAR_H)
        }
        // (no `network:http` here: the calls answer as they do for a module without it, with no request made)
        "http_start" => {
            called(caller)?;
            i(-2)
        }
        "http_poll" => {
            asked_of_the_system(caller)?;
            i(-1)
        }
        "http_status" => {
            called(caller)?;
            i(-1)
        }
        "http_body_len" | "http_body" | "http_error" => {
            called(caller)?;
            i(0)
        }
        "http_cancel" => {
            called(caller)?;
            Ok(None)
        }
        _ => {
            called(caller)?;
            Ok(None)
        }
    }
}

/// The work of a `grimoire_kit` call.
pub fn kit_call(caller: &mut Caller<'_, HostState>, name: &str, args: &[Val]) -> Res<Option<Val>> {
    let a = Args(args);
    let i = |v: i32| Ok(Some(Val::I32(v)));
    let body = caller.data().body;
    let shape = |r: Rect, edge: i64| charges::shape_charge(body, r, edge);
    match name {
        "level" => {
            called(caller)?;
            i(KIT_LEVEL)
        }
        "version" => {
            called(caller)?;
            let v = &VERSION.as_bytes()[..VERSION.len().min(VERSION_MAX)];
            charge(caller, v.len().min(a.i(1).max(0) as usize) as u64 * CHARGE_BYTE)?;
            i(write_mem(caller, a.i(0), a.i(1), v))
        }
        "metric" => {
            called(caller)?;
            let st = caller.data();
            let bar = if st.status_bar { kit::STATUS_BAR_H } else { 0 };
            // (the floor for asked-for passes is the host's, as its options say: -1 by default, as Grimoire before
            // #542 answers)
            if a.i(0) == kit::M_REDRAW_MIN {
                return i(st.redraw_min);
            }
            let since = match a.i(0) {
                kit::M_KEYS_FAST => Some(Grimoire::KeysFast),
                kit::M_HOLDS_CLEAN => Some(Grimoire::HoldsClean),
                _ => None,
            };
            if let Some(since) = since {
                return i(if st.grimoire >= since { 1 } else { -1 });
            }
            i(kit::metric(a.i(0), st.body, bar))
        }
        "clock_ms" => {
            called(caller)?;
            Ok(Some(Val::I64(clock_now(caller) as i64)))
        }
        "measure_width" => {
            called(caller)?;
            let s = text(caller, a.i(0), a.i(1), |n| n as u64 * CHARGE_MEASURE)?;
            i(font::measure(kit::role_face(a.i(2)).1, &s))
        }
        "measure_height" => {
            called(caller)?;
            let w = rest_w(caller.data(), 0, a.i(3));
            let s = text(caller, a.i(0), a.i(1), |n| n as u64 * charges::KIT_CHARGE_MEASURE_LINES)?;
            let px = kit::role_face(a.i(2)).1;
            i(kit::lines(px, &s, w).len() as i32 * font::line_h(px))
        }
        "text" => {
            drawing(caller)?;
            let (x, y, h, role, flags) = (a.i(0), a.i(1), a.i(3), a.i(6), a.i(7));
            let (face, px) = kit::role_face(role);
            let w = rest_w(caller.data(), x, a.i(2));
            let wrap = flags & kit::FLAG_WRAP != 0;
            let fit = !wrap && flags & kit::FLAG_FIT != 0;
            let s = text(caller, a.i(4), a.i(5), |n| {
                charges::drawn_text_charge(n, px, face)
                    + if wrap {
                        n as u64 * charges::KIT_CHARGE_WRAP
                    } else if fit {
                        charges::fit_text_charge(n)
                    } else {
                        0
                    }
            })?;
            if wrap {
                let lines = kit::lines(px, &s, w);
                let h = or(h, lines.len() as i32 * font::line_h(px));
                push(caller.data_mut(), Cmd::KitLines(Rect::new(x, y, w, h), lines, role, flags));
                return i(h);
            }
            if !fit && font::measure(px, &s) > w {
                charge(caller, charges::cut_text_charge(s.len()))?;
            }
            let standard = if fit && kit::fit_px(px, &s, w).is_none() {
                2 * font::line_h(px.min(kit::TEXT_SMALL as f32))
            } else {
                font::line_h(px)
            };
            let h = or(h, standard);
            push(caller.data_mut(), Cmd::KitText(Rect::new(x, y, w, h), s, role, flags));
            i(h)
        }
        "text_lines" => {
            drawing(caller)?;
            let (x, y, role, flags, first) = (a.i(0), a.i(1), a.i(6), a.i(7), a.i(8));
            let (face, px) = kit::role_face(role);
            let w = rest_w(caller.data(), x, a.i(2));
            let h = if a.i(3) > 0 { a.i(3) } else { (body.1 as i64 - y as i64).clamp(0, i32::MAX as i64) as i32 };
            let s = text(caller, a.i(4), a.i(5), |n| {
                charges::drawn_text_charge(n, px, face) + n as u64 * charges::KIT_CHARGE_WRAP
            })?;
            let lines = kit::lines(px, &s, w);
            let n = lines.len();
            let from = (first.max(0) as usize).min(n);
            let shown: Vec<String> =
                lines.into_iter().skip(from).take((h / font::line_h(px)).max(0) as usize).collect();
            push(caller.data_mut(), Cmd::KitLines(Rect::new(x, y, w, h), shown, role, flags & !kit::FLAG_WRAP));
            i(n as i32)
        }
        "button" => {
            drawing(caller)?;
            let id = a.i(0);
            hit_room(caller.data_mut(), id)?;
            let label = text(caller, a.i(5), a.i(6), |n| charges::label_charge(n, true))?;
            let icon = icon_name(caller, a.i(7), a.i(8))?;
            let h = or(a.i(4), kit::BUTTON_H);
            let w = if a.i(3) > 0 { a.i(3) } else { kit::button_need_w(h, !icon.is_empty(), &label) };
            let r = Rect::new(a.i(1), a.i(2), w, h);
            let icon_n = if icon.is_empty() { 0 } else { charges::icon_in(body, r, 1) };
            charge(caller, 3 * shape(r, CHARGE_CORNER) + icon_n)?;
            push_hit(caller.data_mut(), Some(Cmd::KitButton(r, label, icon, a.i(9))), id, r);
            i(w)
        }
        "icon_button" => {
            drawing(caller)?;
            let id = a.i(0);
            hit_room(caller.data_mut(), id)?;
            let icon = icon_name(caller, a.i(5), a.i(6))?;
            let h = or(a.i(4), kit::ICON_BUTTON);
            let w = or(a.i(3), h);
            let r = Rect::new(a.i(1), a.i(2), w, h);
            charge(caller, 3 * shape(r, CHARGE_CORNER) + charges::icon_in(body, r, 1))?;
            push_hit(caller.data_mut(), Some(Cmd::KitIconButton(r, icon, a.i(7))), id, r);
            i(w)
        }
        "row" => {
            drawing(caller)?;
            let (id, switch) = (a.i(0), a.i(10));
            hit_room(caller.data_mut(), id)?;
            let icon = icon_name(caller, a.i(5), a.i(6))?;
            let label = text(caller, a.i(7), a.i(8), |n| charges::label_charge(n, true))?;
            let (w, h) = (rest_w(caller.data(), a.i(1), a.i(3)), or(a.i(4), kit::ROW_H));
            let r = Rect::new(a.i(1), a.i(2), w, h);
            let small = if icon.is_empty() { 0 } else { charges::icon_charge(CHARGE_SMALL_ICON_PX) }
                + if switch >= 0 { charges::CHARGE_SWITCH } else { 0 };
            charge(caller, shape(r, CHARGE_CORNER) + small)?;
            push_hit(caller.data_mut(), Some(Cmd::KitRow(r, icon, label, a.i(9), switch)), id, r);
            i(h)
        }
        "chip" => {
            drawing(caller)?;
            let id = a.i(0);
            hit_room(caller.data_mut(), id)?;
            let label = text(caller, a.i(5), a.i(6), |n| charges::label_charge(n, false))?;
            let (w, h) = (or(a.i(3), kit::chip_w(&label)), or(a.i(4), kit::CHIP_H));
            let r = Rect::new(a.i(1), a.i(2), w, h);
            charge(caller, 2 * shape(r, charges::round_end(body, r)))?;
            push_hit(caller.data_mut(), Some(Cmd::KitChip(r, label, a.i(7) != 0)), id, r);
            i(w)
        }
        "field" => {
            drawing(caller)?;
            let id = a.i(0);
            hit_room(caller.data_mut(), id)?;
            let icon = icon_name(caller, a.i(5), a.i(6))?;
            let t = text(caller, a.i(7), a.i(8), |n| charges::label_charge(n, false))?;
            let hint = text(caller, a.i(9), a.i(10), |n| charges::label_charge(n, false))?;
            let (w, h) = (rest_w(caller.data(), a.i(1), a.i(3)), or(a.i(4), kit::FIELD_H));
            let r = Rect::new(a.i(1), a.i(2), w, h);
            let tall = if icon.is_empty() {
                0
            } else {
                charges::icon_charge((drawn(body, r).h as i64).max(CHARGE_SMALL_ICON_PX))
            };
            charge(
                caller,
                2 * shape(r, charges::round_end(body, r)) + tall + charges::icon_charge(CHARGE_SMALL_ICON_PX),
            )?;
            push_hit(caller.data_mut(), Some(Cmd::KitField(r, icon, t, hint, a.i(11) & 1 != 0)), id, r);
            i(h)
        }
        "select" => {
            drawing(caller)?;
            let id = a.i(0);
            hit_room(caller.data_mut(), id)?;
            let caption = text(caller, a.i(5), a.i(6), |n| charges::label_charge(n, false))?;
            let value = text(caller, a.i(7), a.i(8), |n| charges::label_charge(n, false))?;
            let (w, h) = (rest_w(caller.data(), a.i(1), a.i(3)), or(a.i(4), kit::SELECT_H));
            let r = Rect::new(a.i(1), a.i(2), w, h);
            charge(caller, 2 * shape(r, charges::round_end(body, r)) + charges::icon_charge(CHARGE_SMALL_ICON_PX))?;
            push_hit(caller.data_mut(), Some(Cmd::KitSelect(r, caption, value)), id, r);
            i(h)
        }
        "checkbox" => {
            drawing(caller)?;
            let id = a.i(0);
            hit_room(caller.data_mut(), id)?;
            let label = text(caller, a.i(5), a.i(6), |n| charges::label_charge(n, true))?;
            let (w, h) = (rest_w(caller.data(), a.i(1), a.i(3)), or(a.i(4), kit::ROW_MIN_H));
            let r = Rect::new(a.i(1), a.i(2), w, h);
            // (its rectangle filled white; its box of one size, filled and outlined, with its mark)
            let side = 64;
            let boxed = charges::shape_charge((side, side), Rect::new(0, 0, side, side), side as i64);
            charge(caller, shape(r, 0) + 2 * boxed + charges::icon_charge(side as i64))?;
            push_hit(caller.data_mut(), Some(Cmd::KitCheckbox(r, label, a.i(7) != 0)), id, r);
            i(h)
        }
        "card" => {
            drawing(caller)?;
            let r = Rect::new(a.i(0), a.i(1), rest_w(caller.data(), a.i(0), a.i(2)), or(a.i(3), kit::ROW_H));
            charge(caller, shape(r, CHARGE_CORNER))?;
            push(caller.data_mut(), Cmd::KitCard(r, a.i(4)));
            Ok(None)
        }
        "divider" => {
            drawing(caller)?;
            // (Gothic's rule: a thick line over a thin one, the room of both)
            let r = Rect::new(a.i(0), a.i(1), rest_w(caller.data(), a.i(0), a.i(2)), kit::LINE + 7);
            charge(caller, shape(r, 0))?;
            push(caller.data_mut(), Cmd::KitDivider(r));
            Ok(None)
        }
        "icon" => {
            drawing(caller)?;
            let name = icon_name(caller, a.i(4), a.i(5))?;
            let r = Rect::new(a.i(0), a.i(1), or(a.i(2), kit::ICON), or(a.i(3), kit::ICON));
            charge(caller, charges::icon_in(body, r, 1))?;
            push(caller.data_mut(), Cmd::KitIcon(r, name, kit::tone_gray(a.i(6))));
            Ok(None)
        }
        "fill" => {
            drawing(caller)?;
            let r = Rect::new(a.i(0), a.i(1), rest_w(caller.data(), a.i(0), a.i(2)), a.i(3).max(0));
            charge(caller, shape(r, 0))?;
            push(caller.data_mut(), Cmd::KitFill(r, gray(a.i(4))));
            Ok(None)
        }
        "frame" => {
            drawing(caller)?;
            let r = Rect::new(a.i(0), a.i(1), rest_w(caller.data(), a.i(0), a.i(2)), a.i(3).max(0));
            let filled = a.i(5) != 0;
            let t = if a.i(6) > 0 { a.i(6).min(KIT_THICKNESS_MAX) } else { kit::LINE };
            let d = drawn(body, r);
            let edge = kit::RADIUS.clamp(0, (d.w.min(d.h) / 2).max(0)).max(if filled { 0 } else { t }) as i64 + 2;
            charge(caller, shape(r, edge))?;
            push(caller.data_mut(), Cmd::KitFrame(r, gray(a.i(4)), filled, t));
            Ok(None)
        }
        "line" => {
            drawing(caller)?;
            let (x0, y0, x1, y1) = (a.f(0), a.f(1), a.f(2), a.f(3));
            #[allow(clippy::manual_clamp)]
            let width = a.f(4).max(0.1).min(LINE_WIDTH_MAX);
            charge(caller, charges::line_charge(body, x0, y0, x1, y1, width))?;
            push(caller.data_mut(), Cmd::Line(x0, y0, x1, y1, width, gray(a.i(5))));
            Ok(None)
        }
        "clip" => {
            drawing(caller)?;
            push(caller.data_mut(), Cmd::Clip(a.rect(0)));
            Ok(None)
        }
        "clip_clear" => {
            drawing(caller)?;
            push(caller.data_mut(), Cmd::ClipClear);
            Ok(None)
        }
        "hit" => {
            called(caller)?;
            let id = a.i(0);
            if id >= 0 {
                hit_room(caller.data_mut(), id)?;
                push_hit(caller.data_mut(), None, id, a.rect(1));
            }
            Ok(None)
        }
        "list_page" => {
            called(caller)?;
            Ok(Some(Val::I64(kit::list_page(a.i(0), a.i(2), a.i(3), a.i(4)))))
        }
        "pager" => {
            drawing(caller)?;
            let (prev_id, next_id) = (a.i(0), a.i(1));
            let pages = a.i(6).clamp(0, 10_000);
            if pages <= 1 {
                return i(0);
            }
            let page = a.i(5).clamp(0, pages - 1);
            let r = Rect::new(a.i(2), a.i(3), rest_w(caller.data(), a.i(2), a.i(4)), kit::PAGER_H);
            let next_x = (r.x as i64 + r.w as i64 - kit::PAGER_W as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32;
            let (prev, next) =
                (Rect::new(r.x, r.y, kit::PAGER_W, kit::PAGER_H), Rect::new(next_x, r.y, kit::PAGER_W, kit::PAGER_H));
            let arrow = |b: Rect| 3 * shape(b, CHARGE_CORNER) + charges::icon_in(body, b, 1);
            let count = format!("{}/{}", page + 1, pages);
            let n = arrow(prev)
                + arrow(next)
                + charges::drawn_text_charge(count.len(), kit::TEXT_SMALL as f32, Face::Fixed);
            charge(caller, n)?;
            let st = caller.data_mut();
            if page > 0 && prev_id >= 0 {
                hit_room(st, prev_id)?;
            }
            push_hit(st, Some(Cmd::KitPager(r, page, pages)), if page > 0 { prev_id } else { -1 }, prev);
            if page + 1 < pages && next_id >= 0 {
                hit_room(st, next_id)?;
                push_hit(st, None, next_id, next);
            }
            i(r.h)
        }
        "event_points" => {
            called(caller)?;
            let n = caller.data().points.len().min(a.i(1).max(0) as usize / POINT_BYTES);
            if n == 0 {
                return i(0);
            }
            charge(caller, charges::copy_charge(n * POINT_BYTES))?;
            let mut bytes = Vec::with_capacity(n * POINT_BYTES);
            for &(x, y) in &caller.data().points[..n] {
                bytes.extend_from_slice(&x.to_le_bytes());
                bytes.extend_from_slice(&y.to_le_bytes());
            }
            let wrote = write_mem(caller, a.i(0), bytes.len() as i32, &bytes);
            i(wrote / POINT_BYTES as i32)
        }
        "key_char" => {
            called(caller)?;
            i(kit::key_char(a.i(0), a.i(1)))
        }
        _ => {
            called(caller)?;
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wall_clock_reads_as_a_date_and_a_time() {
        // 2026-12-12 09:00 UTC
        let ms = 1_797_066_000_000;
        assert_eq!((date_text(ms), time_text(ms)), ("2026-12-12".to_string(), "09:00".to_string()));
        assert_eq!(date_text(0), "1970-01-01");
        assert_eq!(date_text(951_782_400_000), "2000-02-29");
    }

    #[test]
    fn the_soonest_redraw_stands() {
        let r = Redraw::asked(None, 1_000, 500);
        assert_eq!(Redraw::asked(Some(r), 1_100, 1_000), r);
        assert_eq!(Redraw::asked(Some(r), 1_100, 100), Redraw { asked: 1_100, after: 100 });
        // (across the clock's wrap)
        let w = Redraw { asked: u32::MAX - 50, after: 100 };
        assert!(!w.due(48));
        assert!(w.due(49));
        assert_eq!(w.left(0), 49);
    }
}
