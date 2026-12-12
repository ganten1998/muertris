//! The play screen (DESIGN.md 8.4 to 8.7): a run on its game clock, its keys, and its passes.
//!
//! - Keys reach `kit_event` at once; a game action goes to the session at `t = clock.read(clock_ms())` and the
//!   call returns 0 (no pass owed), so the picture follows on the passes the screen asks for: `request_redraw(100)`
//!   in every pass while the run is live, each refreshed fast. Pause and a restart return 1.
//! - Each pass runs the session to the clock, builds every zone's target, and draws as the pacer plans
//!   (`render::pacer`): one zone sent at most, the rest as shown, or a pulse mark.
//! - Rests (pause, the end of a run, the optional cleaning rest) change nothing and ask for nothing, so the host
//!   cleans what the fast refreshes left.
//! - The save is never written while a run is live: at its end, at a pause, and when the app leaves.

use game_core::Micros;
use game_play::clock::GameClock;
use game_play::modes::ModeId;
use game_play::replay::ReplayPlayer;
use game_play::session::{End, Session, Start, Status};
use game_play::settings::{PlayAction, SettingId, Settings};

use crate::abi::Host;
use crate::keys::{self, MenuKey};
use crate::render::board::{BoardLooks, EndWord, Paint};
use crate::render::layout::{layout, Layout, Metrics};
use crate::render::pacer::{self, Pacer, Plan, Zone};
use crate::render::shots::{self, Scene, Shots};
use crate::screens::Screen;
use crate::text::{play_or, text, Str};
use crate::App;

/// How long Restart is held before a run restarts (unless "Restart by holding" is off).
pub const RESTART_HOLD_MS: u32 = 400;
/// The cleaning rest's length: the game clock stops, the host cleans.
pub const REST_MS: u32 = 500;
/// How long the ended board stays before the results.
pub const ENDED_MS: u32 = 2_500;
/// The pass a live run asks for.
pub const FRAME_MS: i32 = 100;
/// The pass after one that drew everything: a whole-screen refresh (Ui, 271 ms on the panel) must end first, or
/// the next passes' small refreshes queue behind it.
pub const SETTLE_MS: i32 = 300;

/// What drives a run's picture: the player's session, or a replay.
pub enum Driver {
    Live(Box<Session>),
    Replay(Box<ReplayPlayer>),
}

impl Driver {
    pub fn session(&self) -> &Session {
        match self {
            Driver::Live(s) => s,
            Driver::Replay(p) => p.session(),
        }
    }
}

/// A run on screen: the session or replay, its clock, and what its zones show.
pub struct Run {
    pub driver: Driver,
    pub clock: GameClock,
    /// Game time when this clock started: 0 for a new run, the suspended run's time for one resumed.
    pub base: Micros,
    pub pacer: Pacer,
    pub shown: Shots,
    pub layout: Option<Layout>,
    /// The next pass draws everything (a screen entered, a new layout, the end).
    pub first: bool,
    /// When Restart went down (the app's clock), while it is held.
    pub restart_down: Option<u32>,
    /// A cleaning rest runs until then.
    pub rest_until: Option<u32>,
    /// Lines at the last cleaning rest.
    pub cleaned_lines: u32,
    /// When the run ended, and how.
    pub ended: Option<(u32, EndWord)>,
    /// A replay paused by its watcher.
    pub held: bool,
}

impl Run {
    pub fn new(driver: Driver, now_ms: u32, base: Micros) -> Run {
        Run {
            driver,
            clock: GameClock::new(now_ms),
            base,
            pacer: Pacer::default(),
            shown: Shots::default(),
            layout: None,
            first: true,
            restart_down: None,
            rest_until: None,
            cleaned_lines: 0,
            ended: None,
            held: false,
        }
    }

    pub fn session(&self) -> &Session {
        self.driver.session()
    }

    pub fn is_replay(&self) -> bool {
        matches!(self.driver, Driver::Replay(_))
    }

    /// The run's settings (what it started with).
    pub fn settings(&self) -> &Settings {
        &self.session().start().settings
    }

    /// Game time now.
    pub fn time(&mut self, now_ms: u32) -> Micros {
        self.base + self.clock.read(now_ms)
    }

    /// Counting down or playing, not at a rest and not ended.
    pub fn live(&self) -> bool {
        self.ended.is_none() && self.rest_until.is_none() && !self.held && self.session().status() != Status::Finished
    }

    fn advance(&mut self, t: Micros) {
        match &mut self.driver {
            Driver::Live(s) => s.advance(t),
            Driver::Replay(p) => p.advance(t),
        }
    }

    fn finished(&self) -> Option<EndWord> {
        match &self.driver {
            Driver::Live(s) => s.outcome().map(|o| match o.end {
                End::Goal => EndWord::Goal,
                End::TimeUp => EndWord::TimeUp,
                End::ToppedOut | End::Quit => EndWord::Over,
            }),
            Driver::Replay(p) => {
                if let Some(o) = p.session().outcome() {
                    return Some(match o.end {
                        End::Goal => EndWord::Goal,
                        End::TimeUp => EndWord::TimeUp,
                        _ => EndWord::Over,
                    });
                }
                p.done().then_some(EndWord::Over)
            }
        }
    }
}

/// A seed from the wall clock, the app's clock and a counter (splitmix64), so two runs started in one second differ.
pub fn seed(host: &mut dyn Host, counter: &mut u64) -> u64 {
    *counter = counter.wrapping_add(1);
    let mut z =
        (host.now() as u64) ^ (host.clock_ms() as u64).rotate_left(32) ^ counter.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

/// The variant setting of a mode, for the modes that have one (DESIGN.md 7.10).
pub const fn variant_setting(mode: ModeId) -> Option<SettingId> {
    game_play::modes::variant_setting(mode)
}

/// The variant a run of `mode` takes: the one last chosen on its intro page.
pub fn variant_of(settings: &Settings, mode: ModeId) -> u8 {
    let n = game_play::modes::mode(mode).variants.len().max(1);
    settings.variant(mode).min(n as u8 - 1)
}

/// Title's Continue: the run paused in memory, else the run the save keeps, on the pause screen with a fresh
/// clock (DESIGN.md 8.6).
pub fn continue_run(app: &mut App, host: &mut dyn Host) {
    if app.run.as_ref().is_some_and(|r| r.ended.is_none()) {
        app.go(Screen::Pause);
        return;
    }
    let decoded = app.save.suspended.as_deref().and_then(Session::decode);
    match decoded {
        Some(s) => {
            let now = host.clock_ms() as u32;
            // (the clock goes on from where the run left off, paused until Resume)
            let clock = GameClock::continuing(now, s.now());
            app.mode = s.start().mode;
            let mut run = Run::new(Driver::Live(Box::new(s)), now, 0);
            run.clock = clock;
            app.run = Some(run);
            app.result = None;
            app.go(Screen::Pause);
        }
        None => {
            host.toast(text(app.lang, Str::CannotResume), 3_000);
            app.save.suspended = None;
            app.dirty = true;
        }
    }
}

/// Starts a new run of `mode` with the settings as they are now, and opens the play screen.
pub fn start(app: &mut App, host: &mut dyn Host, mode: ModeId) {
    let settings = app.save.settings.clone();
    let start = Start {
        mode,
        variant: variant_of(&settings, mode),
        seed: seed(host, &mut app.seeds),
        countdown: settings.general().countdown,
        settings,
    };
    let now = host.clock_ms() as u32;
    app.run = Some(Run::new(Driver::Live(Box::new(Session::new(start))), now, 0));
    app.mode = mode;
    app.result = None;
    app.go(Screen::Play);
}

/// Restarts the run in play: the same mode and variant, the settings it started with, a new seed.
pub fn restart(app: &mut App, host: &mut dyn Host) {
    let Some(run) = &app.run else { return };
    let mut start = run.session().start().clone();
    start.seed = seed(host, &mut app.seeds);
    // (a restart counts the run it ends as a game played, as a quit does)
    let date = host.now().clamp(0, u32::MAX as i64) as u32;
    if let Some(run) = &mut app.run {
        let now = host.clock_ms() as u32;
        let t = run.time(now);
        if let Driver::Live(s) = &mut run.driver {
            if s.outcome().is_none() {
                s.quit(t);
                count_quit(app, date);
            }
        }
    }
    let now = host.clock_ms() as u32;
    app.run = Some(Run::new(Driver::Live(Box::new(Session::new(start))), now, 0));
    app.result = None;
    app.go(Screen::Play);
}

/// A run ended by a quit (or a restart): its lifetime counts and its replay, as `game-play` keeps them; no record.
fn count_quit(app: &mut App, date: u32) {
    let Some(run) = &app.run else { return };
    if let Driver::Live(s) = &run.driver {
        app.save.finish_run(s, date);
    }
}

/// Pauses the run in play: the held actions let go, the clock stopped, the run suspended into the save (so a
/// battery that dies keeps it), and the pause screen.
pub fn pause(app: &mut App, host: &mut dyn Host) {
    let now = host.clock_ms() as u32;
    let Some(run) = &mut app.run else { return };
    if run.ended.is_some() {
        return;
    }
    let t = run.time(now);
    if let Driver::Live(s) = &mut run.driver {
        s.release_all(t);
    }
    run.clock.pause(now);
    run.restart_down = None;
    run.rest_until = None;
    suspend(app);
    crate::persist::write(host, &mut app.save);
    app.go(Screen::Pause);
}

/// Keeps the run in play in the save, to be resumed (pause, the app leaving).
pub fn suspend(app: &mut App) {
    if let Some(run) = &app.run {
        if let Driver::Live(s) = &run.driver {
            if s.outcome().is_none() {
                app.save.suspended = Some(s.encode());
            }
        }
    }
}

/// Back to play from the pause screen.
pub fn resume(app: &mut App, host: &mut dyn Host) {
    let now = host.clock_ms() as u32;
    if let Some(run) = &mut app.run {
        run.clock.resume(now);
        run.first = true;
        app.go(Screen::Play);
    }
}

/// Ends the run from the pause screen: a quit, no record, back to the mode's page.
pub fn quit(app: &mut App, host: &mut dyn Host) {
    let now = host.clock_ms() as u32;
    let date = host.now().clamp(0, u32::MAX as i64) as u32;
    if let Some(run) = &mut app.run {
        let t = run.time(now);
        if let Driver::Live(s) = &mut run.driver {
            if s.outcome().is_none() {
                s.quit(t);
                count_quit(app, date);
            }
        }
    }
    app.run = None;
    app.save.suspended = None;
    crate::persist::write(host, &mut app.save);
    app.go(Screen::ModeIntro);
}

/// A run that ended by itself: its records, its replay, the lifetime counts, the save (no longer live).
fn finish(app: &mut App, host: &mut dyn Host) {
    let date = host.now().clamp(0, u32::MAX as i64) as u32;
    let Some(run) = &app.run else { return };
    let Driver::Live(s) = &run.driver else { return };
    let Some(outcome) = s.outcome().cloned() else { return };
    let stats = *s.stats();
    let replay = s.replay_valid().then(|| s.replay().clone());
    // (the lifetime counts, the replay kept, the records and the replays they hold: game-play's, in one call)
    let saved = app.save.finish_run(s, date);
    app.save.suspended = None;
    crate::persist::write(host, &mut app.save);
    app.result = Some(crate::screens::results::Finished { outcome, stats, rank: saved.rank, replay });
}

/// The words for the end of a run that the curtain shows, for a replay watched or a live run.
fn end_word(run: &Run) -> Option<EndWord> {
    run.ended.map(|(_, w)| w)
}

/// A pass of the play screen (and of the replay screen, whose run is `app.replay`).
pub fn draw(app: &mut App, host: &mut dyn Host, w: i32, h: i32) {
    let replay = app.screen == Screen::Replay;
    let now = host.clock_ms() as u32;
    let lang = app.lang;
    let gap = {
        let Some(run) = (if replay { app.replay.as_mut() } else { app.run.as_mut() }) else {
            app.go(if replay { Screen::Records } else { Screen::Title });
            return crate::screens::draw(app, host, w, h);
        };
        // A cleaning rest ends: the clock goes on.
        if let Some(until) = run.rest_until {
            if now.wrapping_sub(until) as i32 >= 0 {
                run.rest_until = None;
                run.clock.resume(now);
            }
        }
        let t = run.time(now);
        // (the device slept or the host stalled: the run waits on the pause screen)
        let gap = run.clock.take_gap() && !replay && run.ended.is_none();
        if !gap && !run.held {
            run.advance(t);
        }
        gap
    };
    if gap {
        pause(app, host);
        return crate::screens::draw(app, host, w, h);
    }
    // Restart held long enough.
    if !replay {
        if let Some(run) = &app.run {
            if let Some(d) = run.restart_down {
                if now.wrapping_sub(d) >= RESTART_HOLD_MS {
                    restart(app, host);
                }
            }
        }
    }
    // The end of a run: once.
    let ended_now = {
        let run = if replay { app.replay.as_mut() } else { app.run.as_mut() };
        match run {
            Some(run) if run.ended.is_none() => match run.finished() {
                Some(word) => {
                    run.ended = Some((now, word));
                    run.first = true;
                    true
                }
                None => false,
            },
            _ => false,
        }
    };
    if ended_now && !replay {
        finish(app, host);
    }
    // After the ended board has shown a while: the results (or, for a replay, where it was opened from).
    let leave = {
        let run = if replay { app.replay.as_ref() } else { app.run.as_ref() };
        run.and_then(|r| r.ended).is_some_and(|(at, _)| now.wrapping_sub(at) >= ENDED_MS)
    };
    if leave {
        if replay {
            app.replay = None;
            app.go(app.replay_from);
        } else {
            app.go(Screen::Results);
        }
        return crate::screens::draw(app, host, w, h);
    }
    let metrics = read_metrics(host);
    let Some(run) = (if replay { app.replay.as_mut() } else { app.run.as_mut() }) else { return };
    // A cleaning rest after the clear that passes a multiple of N lines.
    let prefs = run.settings().screen();
    let lines = run.session().stats().lines;
    if !replay && prefs.clean_every_lines > 0 && run.live() && run.session().status() == Status::Playing {
        let n = prefs.clean_every_lines as u32;
        if lines / n > run.cleaned_lines / n {
            let t = run.time(now);
            if let Driver::Live(s) = &mut run.driver {
                s.release_all(t);
            }
            run.clock.pause(now);
            run.rest_until = Some(now.wrapping_add(REST_MS));
        }
        run.cleaned_lines = lines;
    } else {
        run.cleaned_lines = lines;
    }
    let looks = run.settings().looks();
    let rows = run.session().view().visible_rows;
    let lay = layout((w, h), rows, looks.board_scale_pct, &metrics);
    if run.layout != Some(lay) {
        run.layout = Some(lay);
        run.first = true;
    }
    let target = {
        let view = run.session().view();
        shots::target(&view, &looks, lay.stat_lines(), end_word(run))
    };
    let pace = prefs.pace_ms as u32;
    let plan = pacer::plan(
        &run.pacer,
        &pacer::Input {
            differs: target.differs(&run.shown),
            now,
            pace,
            live: run.live(),
            first: run.first,
            pulse: prefs.pulse,
        },
    );
    run.pacer.apply(plan, now, pace);
    match plan {
        Plan::All => run.shown = target.clone(),
        Plan::Send(z) => run.shown.take(z, &target),
        _ => {}
    }
    run.first = false;
    let title = header_title(app, replay);
    let Some(run) = (if replay { app.replay.as_ref() } else { app.run.as_ref() }) else { return };
    paint(host, run, &title, lang);
    // What the pass asks for next.
    if let Some(until) = run.rest_until {
        host.request_redraw((until.wrapping_sub(now) as i32).max(FRAME_MS));
    } else if let Some((at, _)) = run.ended {
        host.request_redraw((ENDED_MS - now.wrapping_sub(at).min(ENDED_MS)) as i32);
    } else if run.live() {
        host.request_redraw(if plan == Plan::All { SETTLE_MS } else { FRAME_MS });
    }
    let v = run.session().view();
    let phase = match v.status {
        Status::Countdown => "countdown",
        Status::Playing if run.rest_until.is_some() => "rest",
        Status::Playing => "playing",
        Status::Finished => "ended",
    };
    let sent = match plan {
        Plan::All => "all",
        Plan::Send(Zone::Board) => "board",
        Plan::Send(Zone::Notice) => "notice",
        Plan::Send(Zone::Next) => "next",
        Plan::Send(Zone::Hold) => "hold",
        Plan::Send(Zone::Stats) => "stats",
        Plan::Pulse(_) => "pulse",
        Plan::Still => "still",
    };
    let mut line = format!(
        "screen={} focus=0 phase={phase} sent={sent} lines={} pieces={}",
        app.screen.name(),
        v.hud.lines,
        v.hud.pieces
    );
    if let Some(level) = v.hud.level {
        line.push_str(&format!(" level={level}"));
    }
    if let Some(left) = v.hud.rubble_left {
        line.push_str(&format!(" rubble={left}"));
    }
    if let Some(falls) = v.hud.falls {
        line.push_str(&format!(" falls={falls}"));
    }
    if let Some(grade) = v.hud.grade {
        line.push_str(&format!(" grade={}", grade.0));
    }
    host.status(&line);
}

/// For a screen that shows the run without playing it (the pause card): the layout for this body and, when it is
/// new, every zone from the session as it is.
pub fn still(run: &mut Run, host: &mut dyn Host, w: i32, h: i32) {
    let metrics = read_metrics(host);
    let looks = run.settings().looks();
    let rows = run.session().view().visible_rows;
    let lay = layout((w, h), rows, looks.board_scale_pct, &metrics);
    if run.layout != Some(lay) {
        run.layout = Some(lay);
        let target = {
            let view = run.session().view();
            shots::target(&view, &looks, lay.stat_lines(), end_word(run))
        };
        run.shown = target;
        run.first = true;
    }
}

/// The header's words: the mode's name, or "Replay" and the mode's name.
fn header_title(app: &App, replay: bool) -> String {
    let run = if replay { app.replay.as_ref() } else { app.run.as_ref() };
    let mode = run.map_or(app.mode, |r| r.session().start().mode);
    let name = mode_name(app.lang, mode).to_uppercase();
    if replay {
        format!("{} {}", text(app.lang, Str::ReplayHeader).to_uppercase(), name)
    } else {
        name
    }
}

/// A mode's name (from `game-play`'s strings).
pub fn mode_name(lang: game_play::i18n::Lang, mode: ModeId) -> &'static str {
    let fallback = match mode {
        ModeId::Vigilia => "Vigilia",
        ModeId::Carrera => "Carrera",
        ModeId::Vela => "Vela",
        ModeId::Ofrenda => "Ofrenda",
        ModeId::Cripta => "Cripta",
        ModeId::Catrina => "Catrina",
        ModeId::Tierra => "Tierra",
        ModeId::Taller => "Taller",
    };
    play_or(lang, game_play::modes::mode(mode).name, fallback)
}

fn read_metrics(host: &mut dyn Host) -> Metrics {
    use crate::abi::metric;
    let get = |host: &mut dyn Host, id, d: i32| {
        let v = host.metric(id);
        if v > 0 {
            v
        } else {
            d
        }
    };
    let s = Metrics::STANDARD;
    Metrics {
        margin: get(host, metric::MARGIN, s.margin),
        gap: get(host, metric::GAP, s.gap),
        header_h: get(host, metric::HEADER_H, s.header_h),
        caption_line: get(host, metric::LINE_SMALL, s.caption_line),
        button: get(host, metric::ICON_BUTTON, s.button),
    }
}

/// Draws the play screen as its zones show it now (and the pulse marks), with the pause mark's hit region.
pub fn paint(host: &mut dyn Host, run: &Run, title: &str, lang: game_play::i18n::Lang) {
    let Some(l) = run.layout else { return };
    let looks = run.settings().looks();
    let scene = Scene {
        layout: &l,
        paint: Paint::new(looks.invert),
        looks: BoardLooks {
            skin: looks.skin,
            ghost: looks.ghost.unwrap_or(game_play::settings::GhostStyle::Outline),
            grid: looks.grid,
        },
        lang,
    };
    shots::draw_static(host, &scene, title);
    for z in Zone::ALL {
        shots::draw_zone(host, z, &run.shown, &scene);
    }
    shots::draw_pulse(host, &l, &run.pacer, run.settings().screen().pace_ms as u32, scene.paint);
    host.hit(PAUSE_ID, l.pause.x, l.pause.y, l.pause.w, l.pause.h);
}

/// The hit region of the header's pause mark.
pub const PAUSE_ID: i32 = 0;

/// A key on the play screen.
pub fn key(app: &mut App, host: &mut dyn Host, code: u16, down: bool) -> i32 {
    let now = host.clock_ms() as u32;
    let Some(run) = &mut app.run else { return 0 };
    let bound = run.settings().bindings.lookup(code).or_else(|| app.save.settings.bindings.lookup(code));
    // An ended run waits for its results: Enter goes on at once, Restart plays again.
    if run.ended.is_some() {
        if !down {
            return 0;
        }
        if bound == Some(PlayAction::Restart) {
            restart(app, host);
            return 1;
        }
        // (a game key still hammered at the top out, Space for one, does not skip the ended board)
        if bound.is_none() && keys::menu_key(code) == Some(MenuKey::Act) {
            app.go(Screen::Results);
            return 1;
        }
        return 0;
    }
    if let Some(action) = bound.and_then(|a| a.game()) {
        if run.rest_until.is_some() {
            // (the game clock is stopped for the host's clean: a press now is not played)
            return 0;
        }
        let t = run.time(now);
        if let Driver::Live(s) = &mut run.driver {
            if down {
                s.press(t, action);
            } else {
                s.release(t, action);
            }
        }
        return 0;
    }
    match bound {
        Some(PlayAction::Pause) if down => {
            pause(app, host);
            1
        }
        Some(PlayAction::Restart) => {
            if !down {
                run.restart_down = None;
                return 0;
            }
            if run.settings().general().restart_hold {
                run.restart_down = Some(now);
                0
            } else {
                restart(app, host);
                1
            }
        }
        Some(PlayAction::Undo) if down => {
            let undo = run.session().start().mode == ModeId::Taller && run.settings().get(SettingId::TallerUndo) != 0;
            if undo {
                let t = run.time(now);
                if let Driver::Live(s) = &mut run.driver {
                    if s.can_undo() {
                        s.undo(t);
                    }
                }
            }
            0
        }
        _ => 0,
    }
}

/// A key on the replay screen: Pause holds and lets go, Back leaves.
pub fn replay_key(app: &mut App, host: &mut dyn Host, code: u16, down: bool) -> i32 {
    if !down {
        return 0;
    }
    let now = host.clock_ms() as u32;
    let bound = app.save.settings.bindings.lookup(code);
    let Some(run) = &mut app.replay else { return 0 };
    if bound == Some(PlayAction::Pause) {
        run.held = !run.held;
        if run.held {
            run.clock.pause(now);
        } else {
            run.clock.resume(now);
        }
        run.first = true;
        return 1;
    }
    if keys::menu_key(code) == Some(MenuKey::Back) {
        app.replay = None;
        app.go(app.replay_from);
        return 1;
    }
    0
}

/// A tap on the play screen: the pause mark.
pub fn tap(app: &mut App, host: &mut dyn Host, id: i32) -> i32 {
    if id != PAUSE_ID {
        return 0;
    }
    if app.screen == Screen::Replay {
        app.replay = None;
        app.go(app.replay_from);
        return 1;
    }
    match &app.run {
        Some(run) if run.ended.is_none() => {
            pause(app, host);
            1
        }
        Some(_) => {
            app.go(Screen::Results);
            1
        }
        None => 0,
    }
}
