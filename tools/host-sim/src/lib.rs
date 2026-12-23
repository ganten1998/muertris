//! The app run outside Grimoire (DESIGN.md 9): `app.wasm` loaded with Grimoire's interpreter and config, fake
//! `grimoire` and `grimoire_kit` imports with their exact signatures and charges (imports.rs, charges.rs), the
//! limits of a call, the host's loop and its refresh rules (refresh.rs), a panel that is busy while a refresh
//! shows, a gray screen and PNG frames.
//!
//! The loop is Grimoire's main loop with an app open: input is read in batches, each followed at once by the
//! host's tick (`apphost_tick`) and the flush of what the tick drew (`app_flush_in`); with no input the loop wakes
//! every 30 ms (its poll's timeout) to tick. A drawing pass runs `app_draw`, draws its commands into the body after
//! it ended well, compares the screen with a copy kept before and refreshes the box of what changed.

pub mod canvas;
pub mod charges;
pub mod font;
pub mod geom;
pub mod imports;
pub mod kit;
pub mod refresh;
pub mod render;
pub mod script;

use std::path::{Path, PathBuf};

use wasmi::{Caller, Config, Engine, FuncType, Instance, Linker, Module, Store, StoreLimitsBuilder, Val, ValType};

pub use canvas::Canvas;
pub use charges::CALL_FUEL;
pub use geom::Rect;
pub use imports::{
    redraw_floor, HostState, Redraw, CALL_STATE_MAX, CALL_TEXT_MAX, COMMANDS_MAX, HITS_MAX, MEMORY_MAX,
    REDRAW_FLOOR_LEAST_MS, REDRAW_MAX_MS, REDRAW_MIN_MS, STATE_MAX, STATUS_MAX, TABLE_MAX, TEXT_MAX,
};
pub use refresh::{Grimoire, HostModel, Mode, Panel, Refresh};

/// Every call of the app host's own module, `grimoire`: name, parameter types (`i` i32, `f` f32), result
/// (`v` none, `i` i32, `l` i64). From Grimoire's `apphost.rs` `install_imports`; this table and `KIT_CALLS` below
/// are copied from Grimoire at `cd1f52b0` (GPL-3.0-or-later, as this repository).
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

/// The kit's events (KIT.md, Events).
pub const EV_TAP: i32 = 1;
pub const EV_KEY: i32 = 6;
pub const EV_SETTINGS: i32 = 9;

/// The wall clock when a run starts: 2026-12-12 09:00 UTC, so every run sees the same dates.
pub const WALL_START_MS: i64 = 1_797_066_000_000;
/// How long the loop waits for input before it ticks anyway (mainloop.rs, its poll's timeout).
pub const POLL_MS: u64 = 30;
/// The most input events one batch reads before the tick (`INPUT_BATCH_MAX`).
pub const INPUT_BATCH_MAX: usize = 64;

/// What one call of the module did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CallReport {
    pub export: &'static str,
    /// When, by the simulator's clock, and the script line it ran for (0 outside a script).
    pub at: u64,
    pub line: usize,
    /// Instructions and charges taken from the call's budget.
    pub fuel: u64,
    /// The drawing commands it recorded (a drawing pass draws them all).
    pub commands: usize,
    /// The module's linear memory when the call ended, in bytes (Grimoire gives at most 48 MiB).
    pub memory: usize,
    /// The export's i32 result, if it has one.
    pub result: Option<i32>,
    /// Why the call was stopped, if it was.
    pub error: Option<String>,
    /// A drawing pass's status line (`status`); empty for the other calls.
    pub status: String,
}

impl CallReport {
    /// The share of the budget used, in percent.
    pub fn fuel_pct(&self) -> u64 {
        self.fuel * 100 / CALL_FUEL
    }
}

impl std::fmt::Display for CallReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} at={} fuel={} ({}%) commands={}",
            self.export,
            self.at,
            self.fuel,
            self.fuel_pct(),
            self.commands
        )?;
        if let Some(r) = self.result {
            write!(f, " result={r}")?;
        }
        if let Some(e) = &self.error {
            write!(f, " STOPPED: {e}")?;
        }
        Ok(())
    }
}

/// What happened, in order: the module's calls and the panel's refreshes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Call(CallReport),
    Refresh(Refresh, usize),
}

impl std::fmt::Display for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Event::Call(c) => write!(f, "{}: {c}", c.line),
            Event::Refresh(r, line) => write!(f, "{line}: {r}"),
        }
    }
}

/// How the simulator stands in for an installed app.
#[derive(Clone, Debug)]
pub struct Options {
    /// The screen, in pixels.
    pub size: (i32, i32),
    /// The manifest's `status_bar`.
    pub status_bar: bool,
    /// `storage:app-local`, and the state file (none: kept in memory only).
    pub storage: bool,
    pub state_file: Option<PathBuf>,
    /// The app's settings, as its settings page saved them.
    pub settings: Vec<(String, String)>,
    /// The device's speed (DESIGN.md 9, "Time in a pass"): the host's own work in a drawing pass before the app
    /// draws (its copy of the screen and the white fill), in ms, and the fuel the device runs a millisecond (0: a
    /// call takes no time). With both 0 the passes take no time, as on a very fast host.
    pub host_ms: u64,
    pub fuel_per_ms: u64,
    /// What the host answers for the kit's metric `REDRAW_MIN` (52), and so its floor for asked-for passes
    /// (`redraw_floor`): -1, as Grimoire before #542, holds requests to 100 ms; 50 is the Supernote port's floor
    /// after #542, 100 a Kindle's, and under 50 a computer's screen's refresh (8 at 120 Hz).
    pub redraw_min: i32,
    /// Which Grimoire's loop it is, and so what it answers for the metrics `KEYS_FAST` (50) and `HOLDS_CLEAN` (53).
    pub grimoire: Grimoire,
}

impl Options {
    pub fn new(size: (i32, i32)) -> Options {
        Options {
            size,
            status_bar: false,
            storage: true,
            state_file: None,
            settings: Vec::new(),
            host_ms: 0,
            fuel_per_ms: 0,
            redraw_min: -1,
            grimoire: Grimoire::Older,
        }
    }
}

/// The app, loaded, and the host around it.
pub struct Sim {
    opts: Options,
    engine: Engine,
    module: Module,
    store: Store<HostState>,
    instance: Instance,
    /// The whole screen, the status bar's strip and the body.
    screen: Canvas,
    /// The status bar as the host shows it (`AppRun::status_bar`); the module's wish is `HostState::status_bar`.
    shown_bar: bool,
    /// The simulator's clock, in ms (the app's clock is this as a u32).
    now: u64,
    next_tick: u64,
    pub poll_ms: u64,
    /// When the last drawing pass was, by the app's clock.
    last_draw: u32,
    pub host: HostModel,
    pub panel: Panel,
    open: bool,
    /// Why the module was stopped, once a call of it failed.
    error: Option<String>,
    /// The last drawing pass's status line, texts, hit regions (inside the body) and commands drawn.
    status: String,
    texts: Vec<String>,
    hits: Vec<(i32, Rect)>,
    drawn: usize,
    pub toasts: Vec<String>,
    pub events: Vec<Event>,
    /// Input read since the last tick: a batch.
    batch: usize,
    minute: i64,
    /// The script line being run, for the events.
    pub line: usize,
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

fn linker(engine: &Engine) -> Result<Linker<HostState>, String> {
    let mut linker = Linker::new(engine);
    for &(name, params, result) in GRIMOIRE_CALLS.iter() {
        linker
            .func_new(
                "grimoire",
                name,
                func_type(params, result),
                move |mut caller: Caller<'_, HostState>, args: &[Val], out: &mut [Val]| {
                    if let (Some(v), Some(slot)) = (imports::grimoire_call(&mut caller, name, args)?, out.first_mut()) {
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
                    if let (Some(v), Some(slot)) = (imports::kit_call(&mut caller, name, args)?, out.first_mut()) {
                        *slot = v;
                    }
                    Ok(())
                },
            )
            .map_err(|e| e.to_string())?;
    }
    Ok(linker)
}

fn host_state(opts: &Options, status_bar: bool, clock: u32, wall_ms: i64) -> HostState {
    let bar = if status_bar { kit::STATUS_BAR_H } else { 0 };
    // (a state file left without the capability is not read, as Grimoire does not read it)
    let state = match (&opts.state_file, opts.storage) {
        (Some(p), true) => std::fs::read(p).map(|mut s| {
            s.truncate(STATE_MAX);
            s
        }),
        _ => Ok(Vec::new()),
    };
    HostState {
        body: (opts.size.0, (opts.size.1 - bar).max(0)),
        screen: opts.size,
        status_bar,
        commands: Vec::new(),
        hits: Vec::new(),
        text_bytes: 0,
        state_bytes: 0,
        past: None,
        storage: opts.storage,
        state: state.unwrap_or_default(),
        state_dirty: false,
        settings: opts.settings.clone(),
        close_requested: false,
        status: String::new(),
        toast: None,
        redraw: None,
        redraw_min: opts.redraw_min,
        grimoire: opts.grimoire,
        clock,
        wall_ms,
        fuel_per_ms: opts.fuel_per_ms,
        points: Vec::new(),
        limits: StoreLimitsBuilder::new()
            .memory_size(MEMORY_MAX)
            .memories(1)
            .tables(1)
            .table_elements(TABLE_MAX)
            .instances(1)
            .build(),
    }
}

/// Instantiates the module and runs its start section with a call's budget (`AppRuntime::new`).
fn instantiate(engine: &Engine, module: &Module, st: HostState) -> Result<(Store<HostState>, Instance, u64), String> {
    let mut store = Store::new(engine, st);
    store.limiter(|st| &mut st.limits);
    store.set_fuel(CALL_FUEL).map_err(|e| e.to_string())?;
    let instance = linker(engine)?
        .instantiate_and_start(&mut store, module)
        .map_err(|e| format!("The app could not start: {e}"))?;
    if instance.get_memory(&store, "memory").is_none() {
        return Err("The app has no memory export.".into());
    }
    let used = CALL_FUEL.saturating_sub(store.get_fuel().unwrap_or(0));
    Ok((store, instance, used))
}

impl Sim {
    /// The imports a module asks for, as (module, name).
    pub fn imports(bytes: &[u8]) -> Result<Vec<(String, String)>, String> {
        let engine = Engine::new(&Config::default());
        let module = Module::new(&engine, bytes).map_err(|e| e.to_string())?;
        Ok(module.imports().map(|i| (i.module().to_string(), i.name().to_string())).collect())
    }

    /// Loads a module on a screen of `size` with the other options at their defaults.
    pub fn load(bytes: &[u8], size: (i32, i32)) -> Result<Sim, String> {
        Sim::load_with(bytes, Options::new(size))
    }

    /// Loads a module as Grimoire's app host does (its engine setup in `rust/src/apphost.rs`, copied at `cd1f52b0`,
    /// GPL-3.0-or-later): wasmi's default config with fuel, one memory of at most
    /// 48 MiB, one table, every import linked, its start run with a call's budget. Not yet launched.
    pub fn load_with(bytes: &[u8], opts: Options) -> Result<Sim, String> {
        let mut config = Config::default();
        config.consume_fuel(true);
        let engine = Engine::new(&config);
        let module = Module::new(&engine, bytes).map_err(|e| format!("The app's WebAssembly is invalid: {e}"))?;
        if let Some(i) =
            module.imports().find(|i| i.module() == "grimoire_kit" && !KIT_CALLS.iter().any(|c| c.0 == i.name()))
        {
            return Err(format!("This app needs a newer Grimoire (grimoire_kit.{}).", i.name()));
        }
        let (store, instance, used) =
            instantiate(&engine, &module, host_state(&opts, opts.status_bar, 0, WALL_START_MS))?;
        let screen = Canvas::new(opts.size.0, opts.size.1);
        let panel = Panel::new(screen.bounds());
        let shown_bar = opts.status_bar;
        let host = HostModel { grimoire: opts.grimoire, ..HostModel::default() };
        let mut sim = Sim {
            opts,
            engine,
            module,
            store,
            instance,
            screen,
            shown_bar,
            now: 0,
            next_tick: POLL_MS,
            poll_ms: POLL_MS,
            last_draw: 0,
            host,
            panel,
            open: true,
            error: None,
            status: String::new(),
            texts: Vec::new(),
            hits: Vec::new(),
            drawn: 0,
            toasts: Vec::new(),
            events: Vec::new(),
            batch: 0,
            minute: WALL_START_MS / 60_000,
            line: 0,
        };
        sim.events.push(Event::Call(CallReport { export: "start", fuel: used, ..CallReport::default() }));
        Ok(sim)
    }

    // ---- what the scripts and tests look at ----

    pub fn now(&self) -> u64 {
        self.now
    }

    /// The app's clock (`clock_ms`).
    pub fn clock(&self) -> u32 {
        self.now as u32
    }

    pub fn state(&self) -> &HostState {
        self.store.data()
    }

    pub fn state_mut(&mut self) -> &mut HostState {
        self.store.data_mut()
    }

    pub fn screen(&self) -> &Canvas {
        &self.screen
    }

    /// The body on the screen.
    pub fn body(&self) -> Rect {
        let st = self.store.data();
        Rect::new(0, st.screen.1 - st.body.1, st.body.0, st.body.1)
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    /// The last drawing pass's status line.
    pub fn status(&self) -> &str {
        &self.status
    }

    /// How many bytes the app's saved state holds now (`state/runtime.bin`, at most 256 KiB).
    pub fn state_len(&self) -> usize {
        self.store.data().state.len()
    }

    pub fn texts(&self) -> &[String] {
        &self.texts
    }

    pub fn hits(&self) -> &[(i32, Rect)] {
        &self.hits
    }

    /// The commands the last drawing pass drew.
    pub fn drawn(&self) -> usize {
        self.drawn
    }

    pub fn redraw(&self) -> Option<Redraw> {
        if self.open {
            self.store.data().redraw
        } else {
            None
        }
    }

    pub fn redraw_due(&self) -> bool {
        self.redraw().is_some_and(|r| r.due(self.clock()))
    }

    /// The calls made, in order.
    pub fn calls(&self) -> impl Iterator<Item = &CallReport> {
        self.events.iter().filter_map(|e| if let Event::Call(c) = e { Some(c) } else { None })
    }

    /// The refreshes sent, in order.
    pub fn refreshes(&self) -> impl Iterator<Item = &Refresh> {
        self.events.iter().filter_map(|e| if let Event::Refresh(r, _) = e { Some(r) } else { None })
    }

    pub fn png(&self, path: &Path) -> Result<(), String> {
        self.screen.write_png(path)
    }

    /// Writes bytes into the module's memory (tests: arguments for a call).
    pub fn write_memory(&mut self, at: usize, bytes: &[u8]) -> Result<(), String> {
        let memory = self.instance.get_memory(&self.store, "memory").ok_or("no memory")?;
        memory.write(&mut self.store, at, bytes).map_err(|e| e.to_string())
    }

    pub fn read_memory(&self, at: usize, len: usize) -> Result<Vec<u8>, String> {
        let memory = self.instance.get_memory(&self.store, "memory").ok_or("no memory")?;
        let mut out = vec![0; len];
        memory.read(&self.store, at, &mut out).map_err(|e| e.to_string())?;
        Ok(out)
    }

    // ---- calls of the module ----

    /// Starts a call: its budget, and nothing recorded or counted yet (`begin_call`).
    fn begin(&mut self) {
        let st = self.store.data_mut();
        st.commands.clear();
        st.hits.clear();
        st.text_bytes = 0;
        st.state_bytes = 0;
        st.past = None;
        st.clock = self.now as u32;
        st.wall_ms = WALL_START_MS + self.now as i64;
        let _ = self.store.set_fuel(CALL_FUEL);
    }

    fn end(&mut self, export: &'static str, called: Result<Option<i32>, wasmi::Error>) -> CallReport {
        let fuel = CALL_FUEL.saturating_sub(self.store.get_fuel().unwrap_or(0));
        let at = self.now;
        // (the call took the time the device needs for its fuel: the clocks are past it when it returns)
        self.now += fuel.checked_div(self.opts.fuel_per_ms).unwrap_or(0);
        let memory = self.instance.get_memory(&self.store, "memory").map_or(0, |m| m.data_size(&self.store));
        let st = self.store.data();
        let (result, error) = match called {
            Ok(r) => (r, None),
            Err(e) => (
                None,
                Some(match &st.past {
                    Some(limit) => format!("went past a limit: {limit}"),
                    None if fuel >= CALL_FUEL => format!("used up its budget of {CALL_FUEL}"),
                    None => e.to_string(),
                }),
            ),
        };
        let status = if export == "app_draw" { st.status.clone() } else { String::new() };
        let r = CallReport {
            export,
            at,
            line: self.line,
            fuel,
            commands: st.commands.len(),
            memory,
            result,
            error,
            status,
        };
        if let Some(e) = &r.error {
            self.error.get_or_insert_with(|| format!("The app stopped in {export}: {e}"));
        }
        self.events.push(Event::Call(r.clone()));
        r
    }

    /// Writes the state file after a call that changed the state (`AppRuntime::save`).
    fn save(&mut self) {
        let st = self.store.data_mut();
        if !st.storage || !st.state_dirty {
            return;
        }
        st.state_dirty = false;
        if let Some(path) = &self.opts.state_file {
            if let Some(dir) = path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if std::fs::write(path, &st.state).is_err() {
                st.state_dirty = true;
            }
        }
    }

    /// Calls an export the module may not have: None when it has none (or the module was stopped).
    fn call<P: wasmi::WasmParams, R: wasmi::WasmResults>(
        &mut self,
        export: &'static str,
        params: P,
        result: impl FnOnce(R) -> Option<i32>,
    ) -> Option<CallReport> {
        if self.error.is_some() || !self.open {
            return None;
        }
        let f = self.instance.get_typed_func::<P, R>(&self.store, export).ok()?;
        self.begin();
        let wall = std::time::Instant::now();
        let called = f.call(&mut self.store, params).map(result);
        let us = wall.elapsed().as_micros();
        let r = self.end(export, called);
        // (HOST_SIM_WALL=1: what the call took on this machine, the module's run and its imports, for a device's
        // own numbers: `wall export fuel commands microseconds`)
        if std::env::var_os("HOST_SIM_WALL").is_some() {
            eprintln!("wall {export} {} {} {us}", r.fuel, r.commands);
        }
        if r.error.is_none() {
            self.save();
        }
        Some(r)
    }

    /// `app_status_bar`, as the host calls it once before the first frame. None for a module without it.
    pub fn status_bar(&mut self) -> Option<CallReport> {
        self.call("app_status_bar", (), |v: i32| Some(v))
    }

    /// `app_draw`, and its commands drawn into the body when it ended well (`AppRuntime::draw` and
    /// `AppRun::draw`): the pass answers the pass input owed and a redraw request whose time has come.
    fn app_draw(&mut self) -> CallReport {
        let now = self.clock();
        let elapsed = now.wrapping_sub(self.last_draw).min(i32::MAX as u32) as i32;
        self.last_draw = now;
        self.host.owed = false;
        if self.error.is_some() {
            return CallReport {
                export: "app_draw",
                at: self.now,
                line: self.line,
                error: self.error.clone(),
                ..CallReport::default()
            };
        }
        let st = self.store.data_mut();
        st.status.clear();
        if st.redraw.is_some_and(|r| r.due(now)) {
            st.redraw = None;
        }
        let body = self.body();
        let Ok(f) = self.instance.get_typed_func::<(i32, i32, i32, i32), ()>(&self.store, "app_draw") else {
            let r = CallReport {
                export: "app_draw",
                at: self.now,
                line: self.line,
                error: Some("The app has no app_draw export".into()),
                ..CallReport::default()
            };
            self.error = r.error.clone();
            self.events.push(Event::Call(r.clone()));
            return r;
        };
        self.begin();
        let wall = std::time::Instant::now();
        let called = f.call(&mut self.store, (body.w, body.h, 1000, elapsed)).map(|_| None);
        let us = wall.elapsed().as_micros();
        let r = self.end("app_draw", called);
        if std::env::var_os("HOST_SIM_WALL").is_some() {
            eprintln!("wall app_draw {} {} {us}", r.fuel, r.commands);
        }
        if r.error.is_some() {
            return r;
        }
        self.save();
        let st = self.store.data_mut();
        let commands = std::mem::take(&mut st.commands);
        self.drawn = commands.len();
        let local = Rect::new(0, 0, body.w, body.h);
        self.hits = std::mem::take(&mut st.hits)
            .into_iter()
            .filter_map(|(id, r)| geom::in_body((body.w, body.h), r).map(|r| (id, r.intersect(local))))
            .collect();
        self.status = std::mem::take(&mut st.status);
        let wall = std::time::Instant::now();
        self.texts = render::render(&mut self.screen, body, commands);
        if std::env::var_os("HOST_SIM_WALL").is_some() {
            eprintln!("wall render 0 0 {}", wall.elapsed().as_micros());
        }
        r
    }

    /// The host's whole picture (`apphost_draw`): the screen white, the status bar when it shows, the app's pass.
    fn host_draw(&mut self) -> CallReport {
        self.screen.clear(255);
        if self.shown_bar {
            let time = imports::time_text(WALL_START_MS + self.now as i64);
            render::status_bar(&mut self.screen, kit::STATUS_BAR_H, &time);
        }
        self.app_draw()
    }

    /// A drawing pass refreshed in `mode` (`apphost_pass`): the part of the screen it changed, refreshed with this
    /// iteration's flush.
    fn pass(&mut self, mode: Mode) -> (Rect, CallReport) {
        let kept = self.screen.clone();
        // (the host's copy of the screen and its white fill come before the app draws, and take their time)
        self.now += self.opts.host_ms;
        let r = self.host_draw();
        let changed = Canvas::changed_rect(&kept, &self.screen);
        self.host.invalidate(changed, mode, self.screen.bounds());
        (changed, r)
    }

    /// The app closed (`apphost_close`): `app_stop` runs (unless the module was stopped), the state is saved.
    fn close(&mut self) {
        if !self.open {
            return;
        }
        self.call("app_stop", (), |()| None);
        self.save();
        self.open = false;
    }

    /// A module stopped by a call is closed (`apphost_failed`). Whether it was.
    fn failed(&mut self) -> bool {
        if self.error.is_none() || !self.open {
            return false;
        }
        // (no app_stop for a stopped module; its state is saved as it stands)
        self.save();
        self.open = false;
        true
    }

    /// The end of a loop iteration: what the tick drew goes to the panel.
    fn flush(&mut self) {
        if let Some(r) = self.host.flush(&mut self.panel, self.now) {
            self.events.push(Event::Refresh(r, self.line));
        }
    }

    /// Opens the app (`apphost_launch`): `app_status_bar`, then the first pass, refreshed Full.
    pub fn launch(&mut self) -> CallReport {
        if let Some(want) = self.status_bar().and_then(|r| r.result) {
            self.set_status_bar(want != 0);
        }
        self.last_draw = self.clock();
        let (_, r) = self.pass(Mode::Ui);
        self.host.dirty = Rect::EMPTY;
        self.host.dirty_mode = None;
        if self.failed() {
            return r;
        }
        self.host.invalidate(self.screen.bounds(), Mode::Full, self.screen.bounds());
        self.flush();
        self.next_tick = self.now + self.poll_ms;
        r
    }

    /// The status bar shown or hidden: the body is the screen under it.
    fn set_status_bar(&mut self, on: bool) {
        self.shown_bar = on;
        let size = self.opts.size;
        let st = self.store.data_mut();
        st.status_bar = on;
        st.body = (size.0, (size.1 - if on { kit::STATUS_BAR_H } else { 0 }).max(0));
    }

    /// After calls for input: what they asked for besides drawing (the status bar, a toast, to close), and a call
    /// that stopped the module (`apphost_after_input`).
    fn after_input(&mut self) {
        let st = self.store.data_mut();
        let want_bar = st.status_bar;
        let toast = st.toast.take();
        let close = std::mem::take(&mut st.close_requested);
        if want_bar != self.shown_bar {
            self.set_status_bar(want_bar);
            self.host_draw();
            self.host.invalidate(self.screen.bounds(), Mode::Full, self.screen.bounds());
        }
        if let Some((t, _)) = toast {
            self.toasts.push(t);
        }
        if self.failed() {
            return;
        }
        if close {
            self.close();
        }
    }

    /// One input event read: the batch ends at its 64th, with the tick.
    fn read_input(&mut self) {
        self.batch += 1;
        if self.batch >= INPUT_BATCH_MAX {
            self.end_batch();
        }
    }

    /// A key pressed (`down`) or let go: `app_key`, and a KEY event for `kit_event`; either owes a pass (`apphost_key`).
    pub fn key(&mut self, code: i32, mods: i32, down: bool) -> Vec<CallReport> {
        if !self.open {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut owe = false;
        if let Some(r) = self.call("app_key", (code, mods, down as i32), |()| None) {
            owe = true;
            out.push(r);
        }
        if let Some(r) = self.call("kit_event", (EV_KEY, code, mods, down as i32, 0), |v: i32| Some(v)) {
            owe |= r.result.is_none_or(|v| v != 0);
            out.push(r);
        }
        self.host.owed |= owe;
        self.after_input();
        self.read_input();
        out
    }

    /// A finger put down and lifted at once at (x, y) of the body: `app_pointer` for both, and the TAP of the hit
    /// region there (`apphost_event`, `KitPointer`).
    pub fn touch(&mut self, x: i32, y: i32) -> Vec<CallReport> {
        if !self.open {
            return Vec::new();
        }
        let id = self.hits.iter().find(|(_, r)| r.contains(x, y)).map_or(-1, |(id, _)| *id);
        let mut out = Vec::new();
        for phase in [0, 2] {
            let mut owe = false;
            if let Some(r) = self.call("app_pointer", (phase, x, y, 0), |()| None) {
                owe = true;
                out.push(r);
            }
            if phase == 2 {
                if let Some(r) = self.call("kit_event", (EV_TAP, id, x, y, 0), |v: i32| Some(v)) {
                    owe |= r.result.is_none_or(|v| v != 0);
                    out.push(r);
                }
            }
            self.host.owed |= owe;
            self.after_input();
            self.read_input();
            if !self.open {
                break;
            }
        }
        out
    }

    /// A tap at the centre of the last pass's hit region `id`.
    pub fn tap(&mut self, id: i32) -> Result<Vec<CallReport>, String> {
        let Some(&(_, r)) = self.hits.iter().find(|(h, _)| *h == id) else {
            return Err(format!("the last pass has no hit region {id}"));
        };
        Ok(self.touch(r.x + r.w / 2, r.y + r.h / 2))
    }

    /// The app's settings page saved a value: the module reads it from now on and is told (`reload_settings`).
    pub fn set_setting(&mut self, key: &str, value: &str) -> Option<CallReport> {
        let st = self.store.data_mut();
        st.settings.retain(|(k, _)| k != key);
        st.settings.push((key.to_string(), value.to_string()));
        self.opts.settings = st.settings.clone();
        let r = self.call("kit_event", (EV_SETTINGS, 0, 0, 0, 0), |v: i32| Some(v))?;
        if r.result.is_none_or(|v| v != 0) {
            self.host.owed = true;
        }
        self.read_input();
        Some(r)
    }

    /// The host's tick (`apphost_tick`), then the flush.
    fn iteration(&mut self) {
        self.tick();
        self.flush();
    }

    fn tick(&mut self) {
        if !self.open || self.failed() {
            return;
        }
        let now = self.now;
        let keys_fast = self.host.grimoire >= Grimoire::KeysFast;
        // (the simulator's contacts are lifted within their batch: the pass input owes is drawn at once, unless the
        // panel's last fast refresh still shows: Ui, or Fast while the app animates on a Grimoire that does so)
        if self.host.owed && !self.panel.fast_busy(now) {
            let mode = if keys_fast && self.host.animating(now) { Mode::Fast } else { Mode::Ui };
            let chained = self.host.requested_mode(now).1;
            let (changed, _) = self.pass(mode);
            self.host.refreshed(changed, mode, now);
            if keys_fast && chained && changed.is_empty() {
                self.host.hold_clean(now);
            }
            if self.failed() {
                return;
            }
        }
        // (due by the tick's own moment, as `redraw_taken(now)`, however long the pass input owed took)
        let clock = now as u32;
        let due = self.store.data().redraw.is_some_and(|r| r.due(clock));
        if due && keys_fast && self.panel.fast_busy(now) {
            // (it waits for the panel, and holds the clean meanwhile)
            self.host.hold_clean(now);
        } else if due && self.error.is_none() {
            self.store.data_mut().redraw = None;
            let (mode, chained) = self.host.requested_mode(now);
            let (changed, _) = self.pass(mode);
            self.host.after_requested(changed, mode, chained, now);
        }
        let next_in = self.store.data().redraw.map(|r| r.left(clock) as u64);
        self.host.wear(now, self.screen.bounds(), next_in);
        // (the status bar's clock: its minute's pass)
        let minute = (WALL_START_MS + now as i64) / 60_000;
        if minute != self.minute {
            self.minute = minute;
            if self.shown_bar {
                self.pass(Mode::Ui);
            }
        }
    }

    /// Ends the input batch being read: the tick and the flush follow it at once.
    pub fn end_batch(&mut self) {
        if self.batch == 0 {
            return;
        }
        self.batch = 0;
        self.iteration();
        self.next_tick = self.now + self.poll_ms;
    }

    /// The clocks move on `ms` and nothing else happens: the host's loop is held (an input batch read before is
    /// ticked first).
    pub fn advance(&mut self, ms: u64) {
        self.end_batch();
        self.now += ms;
        self.next_tick = self.next_tick.max(self.now);
    }

    /// Sets the clocks forward to `ms` (the app's is this as a u32: set it near 2^32 to see the wrap); the host's
    /// loop is held across the jump, and the next pass's `elapsed_ms` counts from here, not across it.
    pub fn set_clock(&mut self, ms: u64) -> Result<(), String> {
        if ms < self.now {
            return Err(format!("the clock is at {} and only moves forward", self.now));
        }
        self.end_batch();
        self.now = ms;
        self.next_tick = ms + self.poll_ms;
        self.last_draw = ms as u32;
        Ok(())
    }

    /// The host's loop runs `ms`: with no input it wakes every `poll_ms` to tick and flush.
    pub fn run(&mut self, ms: u64) {
        self.end_batch();
        let end = self.now + ms;
        while self.next_tick <= end && self.open {
            // (the loop wakes a poll after the last iteration ended, however long that took)
            self.now = self.now.max(self.next_tick);
            self.iteration();
            self.next_tick = self.now + self.poll_ms.max(1);
        }
        self.now = self.now.max(end);
    }

    /// A drawing pass now, refreshed Ui (as the host's own reasons draw one: the status bar's minute, a guard's
    /// repaint), and the flush.
    pub fn draw(&mut self) -> CallReport {
        self.end_batch();
        if !self.open {
            return CallReport {
                export: "app_draw",
                at: self.now,
                line: self.line,
                error: Some("the app is closed".into()),
                ..CallReport::default()
            };
        }
        let (changed, r) = self.pass(Mode::Ui);
        self.host.refreshed(changed, Mode::Ui, self.now);
        self.failed();
        self.flush();
        r
    }

    /// `app_stop`, the state saved, the app closed: the user left it.
    pub fn stop(&mut self) -> Option<CallReport> {
        self.end_batch();
        let before = self.events.len();
        self.close();
        self.events[before..].iter().find_map(|e| if let Event::Call(c) = e { Some(c.clone()) } else { None })
    }

    /// The app left and opened again on the same screen and clock (a suspend and resume): `app_stop`, the state
    /// saved; a new instance from the same module, its state read back, launched.
    pub fn relaunch(&mut self) -> Result<CallReport, String> {
        self.stop();
        let st = self.store.data();
        let (state, status_bar) = (st.state.clone(), self.opts.status_bar);
        let mut fresh = host_state(&self.opts, status_bar, self.now as u32, WALL_START_MS + self.now as i64);
        if self.opts.state_file.is_none() && self.opts.storage {
            fresh.state = state;
        }
        let (store, instance, used) = instantiate(&self.engine, &self.module, fresh)?;
        self.store = store;
        self.instance = instance;
        self.shown_bar = status_bar;
        self.open = true;
        self.error = None;
        // (the screen's Ui count and the pen are the host's, not the app's)
        self.host = HostModel {
            ui_since_full: self.host.ui_since_full,
            pen_near: self.host.pen_near,
            grimoire: self.host.grimoire,
            ..HostModel::default()
        };
        self.events.push(Event::Call(CallReport {
            export: "start",
            at: self.now,
            line: self.line,
            fuel: used,
            ..CallReport::default()
        }));
        Ok(self.launch())
    }
}
