//! The play screen (DESIGN.md 8.4 to 8.7): a run on its game clock, its keys, and its passes.
//!
//! - Keys reach `kit_event` at once; a game action goes to the session at `t = clock.read(clock_ms())`, but a release
//!   read right after a long call of the app's at the session's time (`Run::release_time`: a tap a busy host read late
//!   is not a hold). On a
//!   Grimoire that refreshes a key's pass fast while the app animates (`metric::KEYS_FAST`) a press returns 1 and
//!   its pass draws the piece and its ghost at once (`Plan::Piece`); elsewhere it returns 0 (no pass owed) and the picture
//!   follows on the passes the screen asks for: a frame on (`request_redraw(100)`, or the pace when it is shorter:
//!   50 on a host whose floor is 50) in every pass while the run is live, each refreshed fast. Pause and a restart
//!   return 1.
//! - Each pass runs the session to the clock, builds every zone's target, and draws as the pacer plans
//!   (`render::pacer`): one zone sent at most, the rest as shown, or a pulse mark. On an instant screen (a
//!   computer's: `pacer::instant`) every zone that changed goes at every pass, asked for at the host's floor, the
//!   screen's own refresh, whatever Screen pace says.
//! - Rests (pause, the end of a run, the optional cleaning rest) change nothing and ask for nothing, so the host
//!   cleans what the fast refreshes left.
//! - The save is never written while a run is live: at its end, at a pause, and when the app leaves.

use game_core::{Micros, MS};
use game_handling::Action;
use game_play::clock::GameClock;
use game_play::modes::ModeId;
use game_play::replay::ReplayPlayer;
use game_play::session::{End, Session, Start, Status};
use game_play::settings::{FinesseShown, Looks, PlayAction, SettingId, Settings};

use crate::abi::Host;
use crate::keys::{self, MenuKey};
use crate::render::board::{BoardLooks, EndWord, Paint};
use crate::render::layout::{layout, HoldLook, Layout, Metrics, NextLook};
use crate::render::pacer::{self, Pacer, Plan, Zone};
use crate::render::shots::{self, Scene, Shots};
use crate::screens::Screen;
use crate::text::{play_or, text, Str};
use crate::App;

/// How long Restart is held before a run restarts (unless "Restart by holding" is off).
pub const RESTART_HOLD_MS: u32 = 400;
/// How soon after a key's last down another down of it is the system's auto repeat, not a new press: longer than
/// any system's delay before its first repeat (Android 500 ms, the longest desktop settings under 2 s), shorter
/// than switching a pad off and on again to mend a lost release.
pub const REPEAT_MS: u32 = 2_000;
/// The cleaning rest's length: the game clock stops, the host cleans.
pub const REST_MS: u32 = 500;
/// How long the ended board stays before the results.
pub const ENDED_MS: u32 = 2_500;
/// The pass after one that drew everything: a whole-screen refresh (Ui, 271 ms on the panel) must end first, or
/// the next passes' small refreshes queue behind it.
pub const SETTLE_MS: i32 = pacer::SETTLE_MS as i32;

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
    /// The pace the passes keep: Screen pace held to the host's floor for asked-for passes
    /// (`pacer::effective_pace`), as the last play pass read the floor (before one, an older host's 100).
    pub pace: u32,
    pub shown: Shots,
    pub layout: Option<Layout>,
    /// The next pass draws everything (a screen entered, a new layout, the end).
    pub first: bool,
    /// When Restart went down (the app's clock), while it is held.
    pub restart_down: Option<u32>,
    /// A cleaning rest runs until then.
    pub rest_until: Option<u32>,
    /// The host's screen shows each frame as soon as it is sent (`pacer::instant`), as of the last pass: it needs no
    /// clean.
    pub instant: bool,
    /// The host holds the clean while the run's passes come (`metric::HOLDS_CLEAN`), as of the last pass.
    pub holds: bool,
    /// The column of the piece (its leftmost) in the board last sent, if it held one: where a charged direction has it
    /// elsewhere now, its slide is not all shown (`slides`).
    pub slid: Option<i8>,
    /// Lines at the last cleaning rest.
    pub cleaned_lines: u32,
    /// When the run ended, and how.
    pub ended: Option<(u32, EndWord)>,
    /// A replay paused by its watcher.
    pub held: bool,
    /// The keys the play screen saw go down for game actions and not yet come up, with their actions and the game
    /// time of their last down: a second down of one of these within `REPEAT_MS` is the system's auto repeat
    /// passed on by a host, and changes nothing; after longer it is the key's lost release and a new press
    /// (DESIGN.md 2.3).
    pub keys: Vec<(u16, Action, Micros)>,
    /// The app's clock at the start of the last pass, and the time between the last two passes (ms): the status
    /// line shows it, so a device run can see whether its passes come close enough to stay fast (8.5).
    pub last_pass: Option<u32>,
    pub pass_gap: u32,
    /// A key since the last pass moved the game, on a host that refreshes a key's pass fast: the pass it owes
    /// sends the piece and its ghost at once (`Plan::Piece`).
    pub keyed: bool,
    /// The last game key came from a controller (a button's code): the coach names the controller's keys.
    pub pad: bool,
    /// The piece and its ghost wait for a pass after the one at full depth (DESIGN.md 8.4, "The first pass"): a
    /// pass that draws everything while the run plays (a resume, a start without the countdown, a new layout)
    /// draws the well without them, and the clock stands until the pass that sends the board with them.
    pub unseen: bool,
    /// What finesse shows (Looks > Finesse): the watcher's choice, which neither a replay nor a suspended run
    /// carries (DESIGN.md 7.14), so it is the app's settings' and not the run's.
    pub finesse: FinesseShown,
}

impl Run {
    pub fn new(driver: Driver, now_ms: u32, base: Micros) -> Run {
        let pace = pacer::effective_pace(driver.session().start().settings.screen().pace_ms as u32, pacer::FLOOR_MS);
        let finesse = driver.session().start().settings.looks().finesse;
        Run {
            driver,
            clock: GameClock::new(now_ms),
            base,
            pacer: Pacer::default(),
            pace,
            shown: Shots::default(),
            layout: None,
            first: true,
            restart_down: None,
            rest_until: None,
            instant: false,
            holds: false,
            slid: None,
            cleaned_lines: 0,
            ended: None,
            held: false,
            keys: Vec::new(),
            last_pass: None,
            pass_gap: 0,
            keyed: false,
            pad: false,
            unseen: false,
            finesse,
        }
    }

    /// The run's looks, finesse's as the one watching has chosen (`finesse`).
    pub fn looks(&self) -> Looks {
        Looks { finesse: self.finesse, ..self.settings().looks() }
    }

    /// The run as `settings` (the app's own) show it: what finesse shows.
    pub fn watched_with(mut self, settings: &Settings) -> Run {
        self.finesse = settings.looks().finesse;
        self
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

    /// Whether a slide is shown at once, as a key's move is: on a host that holds the clean itself, at a Screen pace
    /// above a frame. (At a frame or less the board goes in the next pass anyway.)
    pub fn slides(&self) -> bool {
        self.holds && self.pace > pacer::FRAME_MS
    }

    /// In how many ms from `now` the direction held charges, if one is held that has not.
    fn charge_in(&mut self, now: u32) -> Option<i32> {
        let at = self.session().charges_at()?;
        let t = self.time(now);
        Some(at.saturating_sub(t).div_ceil(MS) as i32)
    }

    /// Whether the pass at `now` asks for the next past the host's pause, so a host that holds the clean lets it go
    /// (`Pacer::lets_clean`): with "Keep the board fast" off, never in a key's pass, and never past what the game
    /// has due (a fall, a piece's entry), which would show late.
    fn lets_clean(&mut self, now: u32) -> bool {
        if !self.holds || self.settings().screen().pulse || self.keyed {
            return false;
        }
        let t = self.time(now);
        let wait = Micros::from(pacer::LET_CLEAN_MS) * MS;
        self.session().next_deadline().is_none_or(|at| at >= t + wait) && self.pacer.lets_clean(now)
    }

    /// Counting down or playing, not at a rest and not ended.
    pub fn live(&self) -> bool {
        self.ended.is_none() && self.rest_until.is_none() && !self.held && self.session().status() != Status::Finished
    }

    /// Everything let go at game time `t` (a pause, a rest, the app leaving): the session's held actions, each
    /// as often as keys hold it, and the keys seen down, whose real releases are then nothing.
    pub fn release_all(&mut self, t: Micros) {
        if let Driver::Live(s) = &mut self.driver {
            s.release_all(t);
        }
        self.keys.clear();
    }

    /// A key bound to a game action went down (`down`) or up at game time `t`. The session hears every key's
    /// press and release once, so DAS and ARR alone make a held key's moves, whatever the host sends:
    ///
    /// - a down of a key already down within `REPEAT_MS` of its last down is a repeat (a host that passes the
    ///   system's auto repeat on as presses): nothing, as the key is still held;
    /// - a down of a key already down after longer is its lost release and a new press;
    /// - an up of a key not seen down (let go at a pause or rest, or pressed elsewhere) is nothing.
    fn game_key(&mut self, t: Micros, code: u16, action: Action, down: bool) {
        let Driver::Live(s) = &mut self.driver else { return };
        if down {
            match self.keys.iter_mut().find(|k| k.0 == code) {
                Some(k) if k.1 == action && t.saturating_sub(k.2) < REPEAT_MS as Micros * game_core::MS => {
                    k.2 = t;
                    return;
                }
                Some(k) => {
                    s.release(t, k.1);
                    k.1 = action;
                    k.2 = t;
                }
                None => self.keys.push((code, action, t)),
            }
            s.press(t, action);
        } else if let Some(i) = self.keys.iter().position(|k| k.0 == code) {
            let (_, a, _) = self.keys.swap_remove(i);
            s.release(t, a);
        }
    }

    /// The game time a release of `code`, read at `now`, is played at. A key read right after a call of the app's
    /// at least as long as the wait since it returned (`before`: a host busy with that call, as a drawing pass keeps
    /// the Kindle for about 50 ms, reads no keys until it is done) may have gone up at any moment since that call
    /// began, so it is played as early as the game allows, at the session's time: a quick tap read late is not a hold,
    /// and DAS never charges on time the key may not have been down. Two cases keep `now`: a key read at once (the
    /// host waited longer than the call took), and a direction already charged when it is read (its auto shifts were
    /// drawn as it was held, and run on until it is let go).
    pub fn release_time(&mut self, now: u32, code: u16, before: Option<(u32, u32)>) -> Micros {
        // (for a host that does not time its keys: key_time comes first)
        let t = self.time(now);
        let Some((start, end)) = before else { return t };
        let (took, since) = (end.wrapping_sub(start), now.wrapping_sub(end));
        // (a wait past half the clock's span is a clock read before the call returned: nothing to go by)
        if since > took || since > u32::MAX / 2 {
            return t;
        }
        let Driver::Live(s) = &self.driver else { return t };
        let Some(&(_, action, _)) = self.keys.iter().find(|k| k.0 == code) else { return t };
        let side = match action {
            Action::Left => Some(game_handling::Side::Left),
            Action::Right => Some(game_handling::Side::Right),
            _ => None,
        };
        if side.is_some() && s.charged() == side {
            return t;
        }
        s.now().min(t)
    }

    /// The game time of a key the host timed itself (KEY's `c`: when the kernel or the OS saw it, on the app's clock):
    /// `now`'s, less how long before `now` it came. So a key read late, after a drawing pass or a panel refresh, is
    /// played when it was pressed or let go, and a tap is as long as the finger made it, read late or not. The session
    /// plays nothing before its own time (a key the game already went past is played at that time). None when the host
    /// gave no time (0), or one ahead of `now` or older than the clock's longest gap (not the app's clock): then the
    /// time it was read, and `release_time`'s rule for a release.
    pub fn key_time(&mut self, now: u32, at: u32) -> Option<Micros> {
        if at == 0 {
            return None;
        }
        // (ahead of now wraps to past the gap)
        let age = now.wrapping_sub(at);
        if age > GameClock::MAX_GAP_MS {
            return None;
        }
        Some(self.time(now).saturating_sub(age as Micros * MS))
    }

    fn advance(&mut self, t: Micros) {
        match &mut self.driver {
            Driver::Live(s) => s.advance(t),
            Driver::Replay(p) => p.advance(t),
        }
    }

    /// A cleaning rest starts when the lines have passed a multiple of the setting's N since the last look (a live
    /// run that is playing, not a replay, on e-ink: never on an instant screen): every key is let go, the game clock
    /// stops and the rest runs `REST_MS` from `now`. Looked at before each game key is played and in each pass, so the rest begins with the first
    /// event after the clear, not with the next pass a key later. True when one started.
    fn start_clean_rest(&mut self, now: u32) -> bool {
        let lines = self.session().stats().lines;
        let n = self.settings().screen().clean_every_lines as u32;
        let due = !self.is_replay()
            && !self.instant
            && n > 0
            && self.live()
            && self.session().status() == Status::Playing
            && lines / n > self.cleaned_lines / n;
        self.cleaned_lines = lines;
        if due {
            let t = self.time(now);
            self.release_all(t);
            self.clock.pause(now);
            self.rest_until = Some(now.wrapping_add(REST_MS));
        }
        due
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
            let mut run = Run::new(Driver::Live(Box::new(s)), now, 0).watched_with(&app.save.settings);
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

/// A new live run's session: the coach's plays the next program of the player's book (DESIGN.md 7.13).
fn new_session(save: &game_play::save::SaveFile, start: Start) -> Session {
    let seed = start.seed;
    let mut s = Session::new(start);
    if s.coach().is_some() {
        let book = save.coach.book(s.game().rules());
        s.set_program(game_play::finesse::Program::next_for(book, seed));
    }
    s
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
    let run = Run::new(Driver::Live(Box::new(new_session(&app.save, start))), now, 0);
    app.run = Some(run.watched_with(&app.save.settings));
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
    // (the run it ended is in the book already: count_quit)
    let run = Run::new(Driver::Live(Box::new(new_session(&app.save, start))), now, 0);
    app.run = Some(run.watched_with(&app.save.settings));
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
    run.release_all(t);
    run.clock.pause(now);
    run.restart_down = None;
    run.rest_until = None;
    suspend(app);
    crate::persist::write(host, &mut app.save);
    app.go(Screen::Pause);
}

/// Keeps the run in play in the save, to be resumed (pause, the app leaving); what it taught the coach so far goes
/// into the book now (a suspended run carries none of it: DESIGN.md 7.14).
pub fn suspend(app: &mut App) {
    if let Some(run) = &mut app.run {
        if let Driver::Live(s) = &mut run.driver {
            if s.outcome().is_none() {
                let learned = s.take_learned();
                app.save.learn(s.game().rules(), learned.as_ref());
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
    let coach = crate::screens::results::CoachResult::of(s, run.pad);
    app.result = Some(crate::screens::results::Finished { outcome, stats, rank: saved.rank, replay, coach });
    // (a new result opens on Again, never on the place the last results were left at: the lines above the buttons
    // differ from run to run; where the results page, on the result's page, Enter there acting on Again. A return
    // from Records or a replay keeps its place)
    app.pos[Screen::Results as usize] = crate::ui::Pos::WORDS_FIRST;
}

/// The words for the end of a run that the end banner shows, for a replay watched or a live run.
fn end_word(run: &Run) -> Option<EndWord> {
    run.ended.map(|(_, w)| w)
}

/// A pass of the play screen (and of the replay screen, whose run is `app.replay`).
pub fn draw(app: &mut App, host: &mut dyn Host, w: i32, h: i32) {
    let replay = app.screen == Screen::Replay;
    let now = host.clock_ms() as u32;
    app.keys_fast = host.metric(crate::abi::metric::KEYS_FAST) == 1;
    // (the least time the host lets the app ask for a pass at: 50 where it allows it, else 100; under 50 the
    // screen's own refresh, a computer's)
    let floor = pacer::host_floor(host.metric(crate::abi::metric::REDRAW_MIN));
    let instant = pacer::instant(floor);
    // (a play pass may be refreshed fast: the menus after it wait to draw their grays, `screens::GRAYS_WAIT_MS`;
    // an instant screen shows every gray)
    app.fast_at = if instant { None } else { Some(now) };
    let lang = app.lang;
    let gap = {
        let Some(run) = (if replay { app.replay.as_mut() } else { app.run.as_mut() }) else {
            app.go(if replay { Screen::Records } else { Screen::Title });
            return crate::screens::draw_chained(app, host, w, h);
        };
        // A cleaning rest ends: the clock goes on (unless the piece is still to be shown).
        if let Some(until) = run.rest_until {
            if now.wrapping_sub(until) as i32 >= 0 {
                run.rest_until = None;
                if !run.unseen {
                    run.clock.resume(now);
                }
            }
        }
        if let Some(last) = run.last_pass {
            run.pass_gap = now.wrapping_sub(last);
        }
        run.last_pass = Some(now);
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
        return crate::screens::draw_chained(app, host, w, h);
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
        return crate::screens::draw_chained(app, host, w, h);
    }
    let metrics = read_metrics(host);
    let Some(run) = (if replay { app.replay.as_mut() } else { app.run.as_mut() }) else { return };
    // A cleaning rest after the clear that passes a multiple of N lines (if no key since has started it), on e-ink.
    run.instant = instant;
    run.holds = !instant && host.metric(crate::abi::metric::HOLDS_CLEAN) == 1;
    run.start_clean_rest(now);
    let prefs = run.settings().screen();
    // (Screen pace held to the host's floor: 50 on a host that holds requests to 100 plays as 100. An instant
    // screen plays at its floor, whatever the pace)
    run.pace = if instant { floor } else { pacer::effective_pace(prefs.pace_ms as u32, floor) };
    let looks = run.looks();
    let rows = run.session().view().visible_rows;
    let lay = layout((w, h), rows, looks.board_scale_pct, hold_look(&looks), next_look(&looks), &metrics);
    if run.layout != Some(lay) {
        run.layout = Some(lay);
        run.first = true;
    }
    // What the pass asks for next, asked before the targets are built and painted: the host stamps a request with
    // the moment it is made and counts a pass as chained (refreshed fast) only when it comes within 150 ms of
    // the start of the tick before it, so every millisecond this pass spends before asking delays the next and
    // can cost it its fast refresh (DESIGN.md 8.5, rule 1).
    if let Some(ms) = next_pass(run, now, instant) {
        host.request_redraw(ms);
    }
    // The first pass (DESIGN.md 8.4): a pass at full depth while the run plays draws the well without the piece and
    // its ghost, so no fast refresh moves what one at full depth drew; the clock stands from here until a pass sends
    // them. (An instant screen has no depth: nothing waits.)
    let playing = run.live() && run.session().status() == Status::Playing;
    if run.first && playing && !instant {
        run.unseen = true;
        run.clock.pause(now);
    }
    let (target, column) = {
        let mut view = run.session().view();
        if run.unseen && run.first {
            view.active = None;
            view.ghost = None;
        }
        let column = view.active.and_then(|a| a.cells().iter().map(|c| c.0).min());
        (shots::target(&view, &looks, lay.stat_lines(), end_word(run), run.pad), column)
    };
    let pace = run.pace;
    let keyed = core::mem::take(&mut run.keyed);
    // (a charged direction has moved the piece since the board was last sent: its slide is the player's move, and goes as a
    // key's does. At an ARR over 0 it takes some passes, and each shows how far it came: were only the charge's sent so, the
    // next would wait a pace, and the piece reach the wall later than by its turns alone)
    let slid = run.slides() && run.session().charged().is_some() && column.is_some() && column != run.slid;
    let plan = pacer::plan(
        &run.pacer,
        &pacer::Input {
            differs: target.differs(&run.shown),
            now,
            pace,
            live: run.live(),
            first: run.first,
            pulse: prefs.pulse,
            keyed: keyed || slid,
            instant,
            holds: run.holds,
        },
    );
    run.pacer.apply(plan, now, pace);
    run.pacer.follow(plan, now, keyed, run.live(), run.pass_gap < pacer::CHAIN_GAP_MS);
    let board_sent = matches!(plan, Plan::All | Plan::Every | Plan::Send(Zone::Board) | Plan::Piece);
    if board_sent {
        run.slid = column;
    }
    // (the piece shown, or nothing to show, or play stopped (a rest, a held replay, the end: what ends those goes on
    // with the clock): the clock goes on from this pass. Not the full pass's own sending, which left them out)
    if run.unseen && !run.first && (board_sent || !target.differs(&run.shown)[Zone::Board as usize] || !playing) {
        run.unseen = false;
        if playing {
            run.clock.resume(now);
        }
    }
    match plan {
        Plan::All | Plan::Every => run.shown = target.clone(),
        Plan::Send(z) => run.shown.take(z, &target),
        Plan::Piece => run.shown.take(Zone::Board, &target),
        _ => {}
    }
    run.first = false;
    let title = header_title(app, replay);
    let Some(run) = (if replay { app.replay.as_ref() } else { app.run.as_ref() }) else { return };
    paint(host, run, &title, lang);
    let v = run.session().view();
    let phase = match v.status {
        Status::Countdown => "countdown",
        Status::Playing if run.rest_until.is_some() => "rest",
        Status::Playing => "playing",
        Status::Finished => "ended",
    };
    let sent = match plan {
        Plan::All => "all",
        Plan::Every => "every",
        Plan::Send(Zone::Board) => "board",
        Plan::Send(Zone::Notice) => "notice",
        Plan::Send(Zone::Next) => "next",
        Plan::Send(Zone::Hold) => "hold",
        Plan::Send(Zone::Stats) => "stats",
        Plan::Piece => "piece",
        Plan::Pulse(_) => "pulse",
        Plan::Still => "still",
    };
    let mut line = format!(
        "screen={} focus=0 phase={phase} sent={sent} gap={} lines={} pieces={}",
        app.screen.name(),
        run.pass_gap,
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
    if let (Some(c), Some(f)) = (v.coach, v.hud.fewest) {
        // (the coach: drills done, and of them with the fewest keys)
        line.push_str(&format!(" drills={} fewest={f}", c.drill));
    }
    host.status(&line);
}

/// The pass a play pass asks for next, if any: the rest's end, the results' moment, the settling pass after one
/// that draws everything (the pass whose `first` is set, or what is left of its settle), else the next frame while
/// the run is live (100 ms, or the run's pace when it is shorter: `pacer::frame_ms`). On an instant screen nothing
/// settles: the next frame is the run's pace, the host's floor.
///
/// A direction held at a pace above a frame brings the pass that shows its slide (`Run::slides`) as soon as it
/// charges, where the host's floor allows it. With "Keep the board fast" off the host's clean is let out where
/// nothing changes: one that holds it while the run's passes come would keep it, so there the run asks once for a
/// pass past the host's pause (`Run::lets_clean`).
fn next_pass(run: &mut Run, now: u32, instant: bool) -> Option<i32> {
    if let Some(until) = run.rest_until {
        Some((until.wrapping_sub(now) as i32).max(pacer::frame_ms(run.pace) as i32))
    } else if let Some((at, _)) = run.ended {
        Some((ENDED_MS - now.wrapping_sub(at).min(ENDED_MS)) as i32)
    } else if run.live() {
        Some(if instant {
            run.pace as i32
        } else if run.first {
            SETTLE_MS
        } else if let Some(ms) = run.charge_in(now).filter(|_| run.slides() && !run.pacer.settling) {
            // (a direction held that has yet to charge: the pass that shows its slide, if it can come sooner than a
            // frame. The host holds the request to its floor)
            (run.pacer.next_ms(now, run.pace) as i32).min(ms)
        } else if run.lets_clean(now) {
            pacer::LET_CLEAN_MS as i32
        } else {
            run.pacer.next_ms(now, run.pace) as i32
        })
    } else {
        None
    }
}

/// Hold's size and place from a run's looks.
pub fn hold_look(looks: &game_play::settings::Looks) -> HoldLook {
    HoldLook { size: looks.hold_size, place: looks.hold_place }
}

/// The next pieces' size and count from a run's looks.
pub fn next_look(looks: &game_play::settings::Looks) -> NextLook {
    NextLook { size: looks.next_size, count: looks.previews }
}

/// For a screen that shows the run without playing it (the pause card): the layout for this body and, when it is
/// new, every zone from the session as it is.
pub fn still(run: &mut Run, host: &mut dyn Host, w: i32, h: i32) {
    let metrics = read_metrics(host);
    let looks = run.looks();
    let rows = run.session().view().visible_rows;
    let lay = layout((w, h), rows, looks.board_scale_pct, hold_look(&looks), next_look(&looks), &metrics);
    if run.layout != Some(lay) {
        run.layout = Some(lay);
        let target = {
            let view = run.session().view();
            shots::target(&view, &looks, lay.stat_lines(), end_word(run), run.pad)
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
        ModeId::Escuela => "Escuela",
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
        title_line: get(host, metric::LINE_TITLE, s.title_line),
        button: get(host, metric::ICON_BUTTON, s.button),
    }
}

/// Draws the play screen as its zones show it now (and the pulse marks), with the pause mark's hit region.
pub fn paint(host: &mut dyn Host, run: &Run, title: &str, lang: game_play::i18n::Lang) {
    let Some(l) = run.layout else { return };
    let looks = run.looks();
    let scene = Scene {
        layout: &l,
        paint: Paint::new(looks.invert),
        looks: BoardLooks {
            skin: looks.skin,
            ghost: looks.ghost.unwrap_or(game_play::settings::GhostStyle::Outline),
            grid: looks.grid,
        },
        lang,
        bindings: &run.settings().bindings,
        rules: run.session().game().rules(),
    };
    shots::draw_static(host, &scene, title);
    for z in Zone::ALL {
        shots::draw_zone(host, z, &run.shown, &scene);
    }
    shots::draw_pulse(host, &l, &run.pacer, run.pace, scene.paint);
    host.hit(PAUSE_ID, l.pause.x, l.pause.y, l.pause.w, l.pause.h);
}

/// The hit region of the header's pause mark.
pub const PAUSE_ID: i32 = 0;

/// A key on the play screen.
pub fn key(app: &mut App, host: &mut dyn Host, code: u16, down: bool, at: u32) -> i32 {
    let now = host.clock_ms() as u32;
    let before = app.call_before;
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
        // (a key the host timed is played at its own time, Run::key_time; else a release read late is played as early
        // as it may have come, Run::release_time)
        let t = match run.key_time(now, at) {
            Some(t) => t,
            None if down => run.time(now),
            None => run.release_time(now, code, before),
        };
        // (the game up to this key first: a clear since the last pass that is due a rest starts it now, and
        // this key, after the clear, is not played)
        if !run.is_replay() && run.settings().screen().clean_every_lines > 0 {
            run.advance(t);
            if run.start_clean_rest(now) {
                return 0;
            }
        }
        if down {
            // (evdev's buttons start at 0x100: a controller's)
            run.pad = code >= 0x100;
        }
        run.game_key(t, code, action, down);
        // (a press on a host that draws a key's pass fast while the run animates owes that pass: the piece goes
        // at once; elsewhere the picture follows on the frames the screen asks for, and a key owes nothing, since
        // its pass would be refreshed as the UI is, slowly, and every thirtieth with a whole-screen flash)
        if down && app.keys_fast {
            run.keyed = true;
            return 1;
        }
        return 0;
    }
    match bound {
        Some(PlayAction::Pause) if down => {
            pause(app, host);
            1
        }
        // (Esc, unbound, is Back: in play that is the pause)
        None if down && code == keys::ESC => {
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
                        // (the undo let everything go; the keys still down are nothing to it now)
                        run.keys.clear();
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
