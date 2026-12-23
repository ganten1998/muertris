//! A run: the game, handling and the mode together on one clock (DESIGN.md 7.2).
//!
//! `advance(t)` steps from one deadline to the next (the game's, the mode's, handling's), and at each moment runs
//! the game, then the mode, then handling. The game's events go to the statistics, to the mode (which answers with
//! effects applied at the same moment) and as notices to handling, whose outputs become the game's commands at
//! that moment. Stepping deadline by deadline is what makes a run the same however often the caller advances: the
//! mode always reacts at the moment of the lock, never at the caller's `t`.

use alloc::collections::VecDeque;
use alloc::vec::Vec;

use game_core::{
    counts_frames, enters_above, keeps_early_shift, knows_arcade, locks_out_whole, Active, Board, Command, Dir, Event,
    Game, HeldInput, Micros, Phase, Piece, RowMask, Sink, SoftDrop, Spin, Turn, ENGINE_OLDEST, ENGINE_VERSION, MS,
    PREVIEW_MAX,
};
use game_handling::{Action, Handler, Notice, Output, Outputs, Side, SoftSpeed, Timing};

use crate::codec::{put_u16, put_u32, put_u64, put_varint, Reader};
use crate::finesse::{self, CoachRun, Drill, Keys, Program, Solution};
use crate::modes::{mode, Metric, ModeId};
use crate::replay::{decode_events, encode_events, InputEvent, Replay, ReplayHeader, KEEP_MAX};
use crate::run::{Effect, ModeRun};
use crate::score;
use crate::settings::{Bindings, SettingId, Settings};
use crate::stats::Stats;

#[derive(Clone, Debug)]
pub struct Start {
    pub mode: ModeId,
    pub variant: u8,
    pub seed: u64,
    /// A copy of the settings at the start: handling, rules, the mode's options.
    pub settings: Settings,
    /// A 1 s "ready" before the first piece (DAS may charge during it).
    pub countdown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Countdown,
    Playing,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Goal,
    TimeUp,
    ToppedOut,
    Quit,
}

impl End {
    const fn from_index(i: u8) -> Option<End> {
        match i {
            0 => Some(End::Goal),
            1 => Some(End::TimeUp),
            2 => Some(End::ToppedOut),
            3 => Some(End::Quit),
            _ => None,
        }
    }
}

/// A grade of the expert trial: 1..=18, and 19 for the Catrina title.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Grade(pub u8);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    pub mode: ModeId,
    pub variant: u8,
    pub end: End,
    /// Play time, the countdown excluded.
    pub time: Micros,
    pub score: u64,
    pub lines: u32,
    pub grade: Option<Grade>,
    /// All rule settings and mode options at their defaults: the run counts on the standard board.
    pub standard: bool,
    /// Whether this run may enter the records at all (not a quit, a mode with records).
    pub ranked: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClearNotice {
    pub lines: u8,
    pub spin: Spin,
    pub piece: Piece,
    pub combo: u16,
    pub streak: u16,
    pub clean_board: bool,
    pub at: Micros,
    /// Counts notices, so a repeat of the same words shows again.
    pub serial: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Hud {
    pub time: Micros,
    pub time_left: Option<Micros>,
    pub lines: u32,
    pub lines_goal: Option<u32>,
    pub level: Option<u16>,
    pub score: Option<u64>,
    pub pieces: u32,
    /// Pieces per second x 100.
    pub pps_x100: u32,
    /// Key presses per piece x 100.
    pub kpp_x100: u32,
    /// Attack per minute x 10.
    pub apm_x10: u32,
    pub attack: u32,
    pub grade: Option<Grade>,
    /// 0..=99 toward the next grade.
    pub grade_points: Option<u8>,
    pub rubble_left: Option<u32>,
    /// Calm modes: boards restarted.
    pub falls: Option<u32>,
    /// The coach: the drill in play (from 1), the program's drills, and the drills done with the fewest keys.
    pub drill: Option<u16>,
    pub drills: Option<u16>,
    pub fewest: Option<u16>,
}

/// What a screen draws. Its times (`now`, `lock_due`, the notice's `at`) are the game's own clock, which is the
/// session's except in practice after an undo (the game goes back to the moment a piece entered, the caller's clock
/// does not).
pub struct View<'a> {
    pub board: &'a Board,
    pub visible_rows: u8,
    pub active: Option<Active>,
    pub ghost: Option<Active>,
    pub hold: Option<Piece>,
    pub hold_enabled: bool,
    pub hold_available: bool,
    /// The previews the settings show (Looks::previews of them), next first.
    pub next: [Option<Piece>; PREVIEW_MAX],
    pub clearing: RowMask,
    pub countdown_left: Option<Micros>,
    pub notice: Option<ClearNotice>,
    pub hud: Hud,
    pub status: Status,
    pub lock_due: Option<Micros>,
    pub now: Micros,
    /// The coach's drill (Escuela only).
    pub coach: Option<CoachView>,
}

/// What the coach shows (DESIGN.md 7.13): the drill in play, where its piece must rest and the fewest keys that put
/// it there, and how the last drill went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CoachView {
    /// The drill in play (or next to come), from 0, and the program's drills.
    pub drill: u16,
    pub drills: u16,
    /// The drill's place: its piece's cells at rest, and its fewest keys as pressed. None once the program is done.
    pub target: Option<([(i8, i8); 4], Keys)>,
    /// The last drill done, and the fewest keys of its place.
    pub last: Option<(Drill, Keys)>,
}

/// A moment practice can go back to: the state as a piece entered.
#[derive(Clone)]
struct Snapshot {
    game: Game,
    run: ModeRun,
    stats: Stats,
    revision: u32,
}

/// How many piece entries practice keeps for undo.
const UNDO_DEPTH: usize = 32;
/// Steps at one moment past which the loop stops trusting it (a guard against a rules bug turning into a hang).
const SAME_MOMENT_MAX: u32 = 10_000;
/// The version of `Session::encode`'s own layout (beside ENGINE_VERSION, which covers the rules).
const SESSION_FORMAT: u8 = 1;

pub struct Session {
    start: Start,
    game: Game,
    handler: Handler,
    run: ModeRun,
    stats: Stats,
    replay: Replay,
    /// Whether `replay` plays this run back: not in practice, not after an undo.
    replay_valid: bool,
    outcome: Option<Outcome>,
    notice: Option<ClearNotice>,
    serial: u32,
    /// The caller's clock: the latest `t` it passed.
    now: Micros,
    /// The caller's clock less the game's (0 until practice undoes a piece).
    shift: Micros,
    /// Presses counted by handlers this run replaced (an undo, a resume).
    presses_base: u32,
    standard: bool,
    undo: VecDeque<Snapshot>,
    /// Engine 4: a direction pressed while no piece was in play, still the one held, whose press has moved nothing
    /// yet; the next piece to enter takes that column if the direction is still held and not past DAS by then.
    early: Option<Side>,
    /// Whether the run's engine keeps `early` (engine 4 on).
    keeps_early: bool,
    /// The Arcade control style (engine 4 on): the hard drop key drops without locking, and while soft drop is
    /// held a piece on the stack locks at once.
    arcade: bool,
    /// The coach (Escuela): the fewest keys to every place by this run's rules.
    solution: Option<Solution>,
}

/// Where handling's outputs gather to become commands.
struct Gathered<'a>(&'a mut VecDeque<(Micros, Output)>);

impl Outputs for Gathered<'_> {
    fn output(&mut self, t: Micros, o: Output) {
        self.0.push_back((t, o));
    }
}

/// The game's events, gathered to become statistics, the mode's reactions and notices.
struct Heard<'a>(&'a mut VecDeque<Event>);

impl Sink for Heard<'_> {
    fn event(&mut self, e: &Event) {
        self.0.push_back(*e);
    }
}

const fn dir(s: Side) -> Dir {
    match s {
        Side::Left => Dir::Left,
        Side::Right => Dir::Right,
    }
}

/// The side a direction action moves to.
const fn side_of(a: Action) -> Option<Side> {
    match a {
        Action::Left => Some(Side::Left),
        Action::Right => Some(Side::Right),
        _ => None,
    }
}

/// Handling's output as the game's command (DESIGN.md 7.2: one to one; the Arcade style's hard drop is the
/// `absorb` exception).
const fn command_of(o: Output) -> Command {
    match o {
        Output::Shift(s) => Command::Shift(dir(s)),
        Output::ShiftToWall(s) => Command::ShiftToWall(dir(s)),
        Output::SoftOn(SoftSpeed::Factor(f)) => Command::SoftDrop(Some(SoftDrop::Factor(f))),
        Output::SoftOn(SoftSpeed::Instant) => Command::SoftDrop(Some(SoftDrop::Instant)),
        Output::SoftOff => Command::SoftDrop(None),
        Output::HardDrop => Command::HardDrop,
        Output::RotateCw => Command::Rotate(Turn::Cw),
        Output::RotateCcw => Command::Rotate(Turn::Ccw),
        Output::Rotate180 => Command::Rotate(Turn::Half),
        Output::Hold => Command::Hold,
    }
}

/// The game's event as a notice for handling, if it is one.
const fn notice_of(e: &Event) -> Option<Notice> {
    match e {
        Event::Spawned { .. } => Some(Notice::Spawned),
        Event::Rotated { .. } => Some(Notice::Rotated),
        Event::Held { .. } => Some(Notice::Held),
        Event::Fell { .. } => Some(Notice::Fell),
        _ => None,
    }
}

const fn spin_from(i: u8) -> Option<Spin> {
    match i {
        0 => Some(Spin::None),
        1 => Some(Spin::Mini),
        2 => Some(Spin::Full),
        _ => None,
    }
}

/// `t` as a whole millisecond no earlier than `floor`: inputs are logged in whole milliseconds (DESIGN.md 7.9).
fn whole_ms(t: Micros, floor: Micros) -> Micros {
    let t = t - t % MS;
    if t >= floor {
        t
    } else {
        floor.div_ceil(MS) * MS
    }
}

/// The handling of `engine`'s runs: DAS, ARR and DCD in whole frames from engine 5 on, in microseconds before, so an
/// older replay or suspended run plays as it was recorded.
fn handler_of(settings: &Settings, engine: u16) -> Handler {
    let timing = if counts_frames(engine) { Timing::Frames } else { Timing::Exact };
    Handler::with_timing(settings.handling(), timing)
}

impl Session {
    pub const COUNTDOWN: Micros = 1_000 * MS;

    pub fn new(start: Start) -> Session {
        Session::with_engine(start, ENGINE_VERSION)
    }

    /// A run of an engine from ENGINE_OLDEST to ENGINE_VERSION, played by that engine's rules: a replay or a
    /// suspended run of engine 2 enters its pieces as it did when it was recorded (`Rules::enter_above` off), so it
    /// plays back exactly. Its replay keeps that engine.
    pub fn with_engine(start: Start, engine: u16) -> Session {
        let engine = engine.clamp(ENGINE_OLDEST, ENGINE_VERSION);
        let play_start = if start.countdown { Self::COUNTDOWN } else { 0 };
        let mut run = ModeRun::new(&start, play_start);
        let board = run.initial_board();
        let mut rules = game_core::Rules {
            enter_above: enters_above(engine),
            whole_lock_out: locks_out_whole(engine),
            ..start.settings.rules_of(engine)
        };
        let coach = start.mode == ModeId::Escuela;
        if coach {
            // (each drill is the piece shown: no hold; the program deals the pieces)
            rules.hold = false;
            rules.initial_hold = false;
        }
        let game = Game::with_board(rules, run.timing(), start.seed, play_start, board);
        let solution = coach.then(|| finesse::solve(&rules));
        let handler = handler_of(&start.settings, engine);
        let mut header_settings = start.settings.clone();
        // (a replay keeps what plays the run back; key bindings do not)
        header_settings.bindings = Bindings::defaults();
        let header = ReplayHeader {
            engine,
            mode: start.mode,
            variant: run.variant,
            seed: start.seed,
            settings: header_settings,
            countdown: start.countdown,
            end_time: 0,
            digest: 0,
        };
        let standard = start.settings.is_standard_for(start.mode);
        let arcade = knows_arcade(engine) && start.settings.arcade();
        // (practice's undo and the coach's program, which comes from the save, are not in a replay)
        let replay_valid = !matches!(start.mode, ModeId::Taller | ModeId::Escuela);
        let mut s = Session {
            start,
            game,
            handler,
            run,
            stats: Stats::default(),
            replay: Replay { header, events: Vec::new() },
            replay_valid,
            outcome: None,
            notice: None,
            serial: 0,
            now: 0,
            shift: 0,
            presses_base: 0,
            standard,
            undo: VecDeque::new(),
            early: None,
            keeps_early: keeps_early_shift(engine),
            arcade,
            solution,
        };
        s.deal_drills();
        s
    }

    /// The coach: the player's own program (`Program::next_for` of the save's book) in the place of every place in
    /// order, before the first piece enters. False when it is too late (a piece has entered), the run is not the
    /// coach's, or the program is empty.
    pub fn set_program(&mut self, program: Program) -> bool {
        let fresh = self.game.spawns() == 0 && self.outcome.is_none();
        match &mut self.run.coach {
            Some(c) if fresh && c.done.is_empty() && !program.drills.is_empty() => {
                *c = CoachRun::new(program);
                self.deal_drills();
                true
            }
            _ => false,
        }
    }

    /// The coach's drills to come as the game's next pieces: the queue's first is the drill after those that
    /// have entered.
    fn deal_drills(&mut self) {
        let Some(c) = &self.run.coach else { return };
        let from = self.game.spawns() as usize;
        for i in 0..PREVIEW_MAX {
            let Some(&spot) = c.program.drills.get(from + i) else { break };
            if let Some((piece, _)) = finesse::spot(spot) {
                self.game.put_next(i, piece);
            }
        }
    }

    /// The coach's book of the run: its program and drills (Escuela only).
    pub fn coach(&self) -> Option<&CoachRun> {
        self.run.coach.as_ref()
    }

    /// The fewest keys to every place by this run's rules (Escuela only).
    pub fn solution(&self) -> Option<&Solution> {
        self.solution.as_ref()
    }

    /// The fewest keys of place `i` as this run presses them (its control style, initial rotation).
    pub fn coach_keys(&self, i: u8) -> Option<Keys> {
        let sol = self.solution.as_ref()?;
        Some(sol.keys(i, self.arcade, self.game.rules().initial_rotation))
    }

    pub fn press(&mut self, t: Micros, a: Action) {
        self.input(t, a, true);
    }

    pub fn release(&mut self, t: Micros, a: Action) {
        self.input(t, a, false);
    }

    fn input(&mut self, t: Micros, a: Action, down: bool) {
        if self.outcome.is_some() {
            return;
        }
        let t = whole_ms(t, self.now);
        self.advance(t);
        // (a release of an action not held changes nothing, and is not worth a byte of the replay)
        if self.outcome.is_some() || (!down && !self.handler.held().contains(a)) {
            return;
        }
        self.replay.events.push(InputEvent { t, action: a, down });
        let tg = t - self.shift;
        let mut outs = VecDeque::new();
        if down {
            self.handler.press(tg, a, &mut Gathered(&mut outs));
        } else {
            self.handler.release(tg, a, &mut Gathered(&mut outs));
            if let Some(c) = &mut self.run.coach {
                // (a turn let go is no longer held from before the last lock)
                if !self.handler.held().contains(a) {
                    c.held_at_lock &= !(1 << a.index());
                }
            }
        }
        self.absorb(VecDeque::new(), outs);
        if let (true, Some(side)) = (self.keeps_early, side_of(a)) {
            if down {
                // (the newest press wins; it waits for a piece only when there was none to move)
                self.early = self.game.active().is_none().then_some(side);
            } else if self.early == Some(side) {
                self.early = None;
            }
        }
        self.count_presses();
        // (a run this input ended keeps the game as it was at its end: the replay's digest)
        if self.outcome.is_none() {
            let held = self.held_input();
            self.game.set_held_input(held);
            self.update_time();
        }
    }

    /// Everything let go at `t`: each held action released once for every input that holds it (two keys on one
    /// action are two releases, as the replay logs them), so nothing stays held whatever the caller saw.
    pub fn release_all(&mut self, t: Micros) {
        for a in Action::ALL {
            while self.outcome.is_none() && self.handler.held().contains(a) {
                self.release(t, a);
            }
        }
    }

    /// What the player holds for the next piece to enter: a turn (right, else left, else a half turn) and hold.
    fn held_input(&self) -> HeldInput {
        let held = self.handler.held();
        let turn = if held.contains(Action::RotateCw) {
            Some(Turn::Cw)
        } else if held.contains(Action::RotateCcw) {
            Some(Turn::Ccw)
        } else if held.contains(Action::Rotate180) {
            Some(Turn::Half)
        } else {
            None
        };
        HeldInput { turn, hold: held.contains(Action::Hold) }
    }

    fn count_presses(&mut self) {
        self.stats.presses = self.presses_base.saturating_add(self.handler.presses());
    }

    /// The game's clock.
    fn game_now(&self) -> Micros {
        self.now.saturating_sub(self.shift)
    }

    fn update_time(&mut self) {
        if self.outcome.is_none() {
            self.stats.time = self.now.saturating_sub(self.run.play_start);
        }
    }

    /// Runs the game, handling and the mode to `t` (7.2).
    pub fn advance(&mut self, t: Micros) {
        if t < self.now {
            return;
        }
        self.now = t;
        if self.outcome.is_some() {
            return;
        }
        let tg = t - self.shift;
        let mut last = None;
        let mut same = 0u32;
        loop {
            let next = [self.game.next_deadline(), self.run.next_deadline(), self.handler.next_deadline()]
                .into_iter()
                .flatten()
                .min()
                .filter(|&n| n <= tg);
            let Some(next) = next else { break };
            if last == Some(next) {
                same += 1;
                if same > SAME_MOMENT_MAX {
                    break;
                }
            } else {
                (last, same) = (Some(next), 0);
            }
            // The game first.
            let mut events = VecDeque::new();
            self.game.advance(next, &mut Heard(&mut events));
            self.absorb(events, VecDeque::new());
            if self.outcome.is_some() {
                return;
            }
            // Then the mode.
            if self.run.next_deadline().is_some_and(|d| d <= next) {
                let mut fx = Vec::new();
                self.run.on_deadline(next, &mut fx);
                let mut events = VecDeque::new();
                for f in fx {
                    self.apply(next, f, &mut events);
                    if self.outcome.is_some() {
                        return;
                    }
                }
                self.absorb(events, VecDeque::new());
                if self.outcome.is_some() {
                    return;
                }
            }
            // Then handling.
            let mut outs = VecDeque::new();
            self.handler.advance(next, &mut Gathered(&mut outs));
            self.absorb(VecDeque::new(), outs);
            if self.outcome.is_some() {
                return;
            }
        }
        let mut events = VecDeque::new();
        self.game.advance(tg, &mut Heard(&mut events));
        let mut outs = VecDeque::new();
        self.handler.advance(tg, &mut Gathered(&mut outs));
        self.absorb(events, outs);
        self.update_time();
    }

    /// Drains events and outputs at the current moment: each event goes to the statistics, the mode (whose effects
    /// apply at once) and handling; each output becomes a command whose events join the queue. Events before
    /// commands, each in the order it came.
    fn absorb(&mut self, mut events: VecDeque<Event>, mut outs: VecDeque<(Micros, Output)>) {
        loop {
            if let Some(e) = events.pop_front() {
                let t = self.game.now();
                self.observe(t, &e, &mut events);
                if self.outcome.is_some() {
                    return;
                }
                if let Some(n) = notice_of(&e) {
                    self.handler.notice(t, n, &mut Gathered(&mut outs));
                }
                if matches!(e, Event::Spawned { .. }) {
                    // The press made before the piece entered moves it now, as it would have had the piece been
                    // there; past DAS, auto shift has taken the piece on already.
                    if let Some(side) = self.early.take() {
                        if self.handler.direction() == Some(side) && !self.handler.charged() {
                            outs.push_back((t, Output::Shift(side)));
                        }
                    }
                }
            } else if let Some((t, o)) = outs.pop_front() {
                let c = match o {
                    Output::HardDrop if self.arcade => Command::Drop,
                    o => command_of(o),
                };
                self.game.command(t, c, &mut Heard(&mut events));
            } else if self.arcade_lock_due() {
                // Arcade: soft drop held, the piece on the stack locks (as it lands, or as soft drop is pressed)
                if !self.game.command(self.game.now(), Command::Lock, &mut Heard(&mut events)) {
                    return;
                }
            } else {
                return;
            }
        }
    }

    /// Arcade only: soft drop is held and the piece in play rests on the stack.
    fn arcade_lock_due(&self) -> bool {
        self.arcade
            && self.outcome.is_none()
            && self.game.phase() == Phase::Falling
            && self.handler.held().contains(Action::SoftDrop)
            && self.game.grounded()
    }

    /// One event: statistics, the notice, practice's snapshots and the mode's reaction.
    fn observe(&mut self, t: Micros, e: &Event, events: &mut VecDeque<Event>) {
        let mut fx = Vec::new();
        match e {
            Event::Spawned { initial_turn, .. } => {
                self.run.on_spawn(t);
                self.coach_spawned(*initial_turn);
                if self.undo_enabled() {
                    if self.undo.len() == UNDO_DEPTH {
                        self.undo.pop_front();
                    }
                    let revision = self.game.revision();
                    self.undo.push_back(Snapshot {
                        game: self.game.clone(),
                        run: self.run.clone(),
                        stats: self.stats,
                        revision,
                    });
                }
            }
            Event::Locked(r) => {
                self.count_lock(r);
                self.run.on_lock(t, r, &mut fx);
                self.stats.score = self.run.score();
                self.judge_drill(r, &mut fx);
            }
            Event::ToppedOut(_) => self.run.on_top_out(&mut fx),
            _ => {}
        }
        for f in fx {
            self.apply(t, f, events);
            if self.outcome.is_some() {
                return;
            }
        }
    }

    /// The coach: a drill's piece entered. The drills after it go into the queue; a turn held from before the last
    /// lock into this entry (initial rotation) counts for this drill as the turn it replaces (DESIGN.md 7.13).
    fn coach_spawned(&mut self, initial_turn: Option<Turn>) {
        let Some(c) = &mut self.run.coach else { return };
        let held = match initial_turn {
            Some(Turn::Cw) => Action::RotateCw,
            Some(Turn::Ccw) => Action::RotateCcw,
            Some(Turn::Half) => Action::Rotate180,
            None => Action::Hold,
        };
        if initial_turn.is_some() && c.held_at_lock & (1 << held.index()) != 0 {
            c.credit = 1;
        }
        c.held_at_lock = 0;
        self.deal_drills();
    }

    /// The coach: a drill's piece locked. Its keys are the presses since the last drill locked (a held direction
    /// once, every turn, the drop's), and it is right when the piece rests in the drill's place with no more keys
    /// than the fewest. Then the board is emptied for the next drill, or the program is done.
    fn judge_drill(&mut self, r: &game_core::LockReport, fx: &mut Vec<Effect>) {
        let Some(sol) = &self.solution else { return };
        let presses = self.presses_base.saturating_add(self.handler.presses());
        let held = self.handler.held();
        let turns_held = [Action::RotateCw, Action::RotateCcw, Action::Rotate180]
            .into_iter()
            .filter(|&a| held.contains(a))
            .fold(0u16, |b, a| b | 1 << a.index());
        // (each drill locks on an empty field: the board holds its piece alone)
        let board = self.game.board();
        let mut cells = [(0i8, 0i8); 4];
        let mut n = 0;
        for y in 0..board.height() as i8 {
            for x in 0..game_core::COLS as i8 {
                if !board.get(x, y).is_empty() {
                    if n < 4 {
                        cells[n] = (x, y);
                    }
                    n += 1;
                }
            }
        }
        let Some(c) = &mut self.run.coach else { return };
        let Some(spot) = c.in_play() else { return };
        let right_spot = n == 4 && finesse::spot_of(r.piece, &cells) == Some(spot);
        let keys = presses.saturating_sub(c.mark).saturating_add(c.credit as u32).min(u8::MAX as u32) as u8;
        c.done.push(Drill { spot, keys, fewest: sol.fewest(spot, self.arcade), right_spot });
        c.mark = presses;
        c.credit = 0;
        c.held_at_lock = turns_held;
        if c.done.len() >= c.program.drills.len() {
            fx.push(Effect::Finish(End::Goal));
        } else {
            fx.push(Effect::ClearBoard);
        }
    }

    fn count_lock(&mut self, r: &game_core::LockReport) {
        let s = &mut self.stats;
        s.pieces = s.pieces.saturating_add(1);
        s.lines = s.lines.saturating_add(r.lines as u32);
        match r.lines {
            0 => {}
            1 => s.singles += 1,
            2 => s.doubles += 1,
            3 => s.triples += 1,
            _ => s.quads += 1,
        }
        match r.spin {
            Spin::Full => s.twists += 1,
            Spin::Mini => s.mini_twists += 1,
            Spin::None => {}
        }
        if r.lines > 0 {
            s.max_combo = s.max_combo.max(r.combo);
        }
        s.max_streak = s.max_streak.max(r.streak);
        if r.clean_board {
            s.clean_boards += 1;
        }
        s.attack = s.attack.saturating_add(score::attack(r));
        // A lock worth words: a quad, any twist, a combo, a streak, a clean board.
        let notable =
            r.lines >= 4 || r.spin != Spin::None || (r.lines > 0 && r.combo > 0) || r.streak >= 2 || r.clean_board;
        if notable {
            self.serial = self.serial.wrapping_add(1);
            self.notice = Some(ClearNotice {
                lines: r.lines,
                spin: r.spin,
                piece: r.piece,
                combo: if r.lines > 0 { r.combo } else { 0 },
                streak: r.streak,
                clean_board: r.clean_board,
                at: r.at,
                serial: self.serial,
            });
        }
    }

    /// Applies a mode's effect at game time `t`; the events it makes join the queue.
    fn apply(&mut self, t: Micros, f: Effect, events: &mut VecDeque<Event>) {
        match f {
            Effect::Timing(timing) => self.game.set_timing(t, timing, &mut Heard(events)),
            Effect::Garbage(holes) => self.game.add_garbage(t, &holes, &mut Heard(events)),
            Effect::RestartBoard => self.game.restart_board(t, Board::new(), &mut Heard(events)),
            Effect::ClearBoard => self.game.clear_board(t, &mut Heard(events)),
            Effect::Finish(end) => self.finish(t, end),
        }
    }

    /// Ends the run at game time `t`.
    fn finish(&mut self, t: Micros, end: End) {
        if self.outcome.is_some() {
            return;
        }
        if !matches!(self.game.phase(), Phase::Over(_) | Phase::Stopped) {
            self.game.stop(t);
        }
        let at = t + self.shift;
        self.stats.time = at.saturating_sub(self.run.play_start);
        self.count_presses();
        self.replay.header.end_time = at;
        self.replay.header.digest = self.game.digest();
        let metric = mode(self.start.mode).metric;
        let ranked = end != End::Quit && metric != Metric::None && (metric != Metric::TimeLow || end == End::Goal);
        self.outcome = Some(Outcome {
            mode: self.start.mode,
            variant: self.run.variant,
            end,
            time: self.stats.time,
            score: self.stats.score,
            lines: self.stats.lines,
            grade: self.run.grade(),
            standard: self.standard,
            ranked,
        });
    }

    pub fn next_deadline(&self) -> Option<Micros> {
        if self.outcome.is_some() {
            return None;
        }
        [self.game.next_deadline(), self.run.next_deadline(), self.handler.next_deadline()]
            .into_iter()
            .flatten()
            .min()
            .map(|d| d + self.shift)
    }

    pub fn now(&self) -> Micros {
        self.now
    }

    /// The direction held past DAS, its auto shifts running, if one is.
    pub fn charged(&self) -> Option<Side> {
        self.handler.direction().filter(|_| self.handler.charged())
    }

    pub fn status(&self) -> Status {
        if self.outcome.is_some() {
            Status::Finished
        } else if self.game_now() < self.run.play_start {
            Status::Countdown
        } else {
            Status::Playing
        }
    }

    fn hud(&self) -> Hud {
        let s = &self.stats;
        let mut h = Hud {
            time: s.time,
            lines: s.lines,
            pieces: s.pieces,
            pps_x100: s.pps_x100(),
            kpp_x100: s.kpp_x100(),
            apm_x10: s.apm_x10(),
            attack: s.attack,
            ..Hud::default()
        };
        self.run.hud(&mut h, self.game_now());
        h
    }

    pub fn view(&self) -> View<'_> {
        let rules = self.game.rules();
        let looks = self.start.settings.looks();
        let mut next = [None; PREVIEW_MAX];
        // (the coach's previews are its drills to come, and none past the program's end)
        let queued =
            self.run.coach.as_ref().map(|c| c.program.drills.len().saturating_sub(self.game.spawns() as usize));
        for (i, slot) in next.iter_mut().enumerate().take(looks.previews as usize) {
            if queued.is_none_or(|q| i < q) {
                *slot = Some(self.game.next(i));
            }
        }
        let now = self.game_now();
        let status = self.status();
        View {
            board: self.game.board(),
            visible_rows: rules.visible_rows,
            active: self.game.active(),
            // (the coach has no ghost, whatever the setting: the place's outline is what the piece is read against,
            // and a ghost on it hides how near the piece is; DESIGN.md 7.13, the owner's words of 2026-12-21)
            ghost: looks.ghost.filter(|_| self.run.coach.is_none()).and(self.game.ghost()),
            hold: self.game.hold(),
            hold_enabled: rules.hold,
            hold_available: self.game.hold_available(),
            next,
            clearing: self.game.clearing(),
            countdown_left: (status == Status::Countdown).then(|| self.run.play_start.saturating_sub(now)),
            notice: self.notice,
            hud: self.hud(),
            status,
            lock_due: self.game.lock_due(),
            now,
            coach: self.coach_view(),
        }
    }

    fn coach_view(&self) -> Option<CoachView> {
        let c = self.run.coach.as_ref()?;
        let target = match (c.in_play(), self.outcome.is_none()) {
            (Some(i), true) => finesse::spot(i).zip(self.coach_keys(i)).map(|((_, cells), k)| (cells, k)),
            _ => None,
        };
        let last = c.done.last().and_then(|d| Some((*d, self.coach_keys(d.spot)?)));
        Some(CoachView { drill: c.done.len() as u16, drills: c.program.drills.len() as u16, target, last })
    }

    pub fn stats(&self) -> &Stats {
        &self.stats
    }

    /// The actions held now, as handling counts them.
    pub fn held(&self) -> game_handling::HeldSet {
        self.handler.held()
    }

    pub fn outcome(&self) -> Option<&Outcome> {
        self.outcome.as_ref()
    }

    /// Ends the run as a quit at `t` (from the pause screen); a quit enters no record.
    pub fn quit(&mut self, t: Micros) {
        if self.outcome.is_some() {
            return;
        }
        self.advance(t);
        let tg = self.now - self.shift;
        self.finish(tg, End::Quit);
    }

    pub fn replay(&self) -> &Replay {
        &self.replay
    }

    /// Whether `replay` plays this run back: false in practice, after an undo, and for a run resumed while keys
    /// were held.
    pub fn replay_valid(&self) -> bool {
        self.replay_valid
    }

    pub fn start(&self) -> &Start {
        &self.start
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    fn undo_enabled(&self) -> bool {
        self.start.mode == ModeId::Taller && self.start.settings.get(SettingId::TallerUndo) != 0
    }

    /// The snapshot an undo now goes back to: the entry of the piece in play, or the one before when nothing has
    /// changed since this piece entered.
    fn undo_target(&self) -> Option<usize> {
        let top = self.undo.back()?;
        let n = self.undo.len();
        let unchanged = top.revision == self.game.revision()
            && top.game.board() == self.game.board()
            && top.game.active() == self.game.active()
            && top.game.hold() == self.game.hold();
        if unchanged {
            (n >= 2).then(|| n - 2)
        } else {
            Some(n - 1)
        }
    }

    /// Practice only: back to the moment the last piece entered.
    pub fn can_undo(&self) -> bool {
        self.undo_enabled() && self.outcome.is_none() && self.undo_target().is_some()
    }

    pub fn undo(&mut self, t: Micros) -> bool {
        if !self.undo_enabled() || self.outcome.is_some() {
            return false;
        }
        self.release_all(t);
        self.advance(t);
        let Some(i) = self.undo_target() else { return false };
        self.undo.truncate(i + 1);
        let Some(snap) = self.undo.back().cloned() else { return false };
        let presses = self.stats.presses;
        self.game = snap.game;
        self.run = snap.run;
        self.stats = snap.stats;
        self.presses_base = presses;
        self.handler = handler_of(&self.start.settings, self.replay.header.engine);
        self.count_presses();
        self.shift = self.now - self.game.now();
        self.notice = None;
        self.replay_valid = false;
        self.update_time();
        true
    }

    /// For suspending a run when the app leaves (7.11), with the run's engine; `decode` refuses an engine it cannot
    /// play (older than ENGINE_OLDEST, newer than ENGINE_VERSION).
    ///
    /// Everything but handling's state and practice's undo entries: a run is suspended paused, after
    /// `release_all`, when a fresh handler is the same as the old one. A run encoded with keys held comes back
    /// with none held and its replay no longer valid.
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        put_u16(&mut out, self.replay.header.engine);
        out.push(SESSION_FORMAT);
        let s = &self.start;
        out.push(s.mode as u8);
        out.push(s.variant);
        put_u64(&mut out, s.seed);
        out.push(s.countdown as u8);
        s.settings.encode_values(&mut out, true);
        let mut b = Vec::new();
        s.settings.bindings.encode(&mut b);
        put_varint(&mut out, b.len() as u64);
        out.extend_from_slice(&b);

        put_varint(&mut out, self.now);
        put_varint(&mut out, self.shift);
        put_varint(&mut out, self.presses_base as u64);
        put_varint(&mut out, self.serial as u64);
        out.push(self.standard as u8);

        match &self.outcome {
            None => out.push(0),
            Some(o) => {
                out.push(1);
                out.push(o.end as u8);
                put_varint(&mut out, o.time);
                put_varint(&mut out, o.score);
                put_varint(&mut out, o.lines as u64);
                out.push(o.grade.map_or(0, |g| g.0));
                out.push(o.ranked as u8);
                put_varint(&mut out, self.replay.header.end_time);
                put_u32(&mut out, self.replay.header.digest);
            }
        }

        let mut snap = [0u8; Game::SNAPSHOT_MAX];
        let n = self.game.encode(&mut snap).min(snap.len());
        put_varint(&mut out, n as u64);
        out.extend_from_slice(&snap[..n]);
        self.run.encode(&mut out);

        let st = &self.stats;
        for v in [
            st.time,
            st.pieces as u64,
            st.lines as u64,
            st.presses as u64,
            st.attack as u64,
            st.score,
            st.singles as u64,
            st.doubles as u64,
            st.triples as u64,
            st.quads as u64,
            st.twists as u64,
            st.mini_twists as u64,
            st.max_combo as u64,
            st.max_streak as u64,
            st.clean_boards as u64,
        ] {
            put_varint(&mut out, v);
        }

        match &self.notice {
            None => out.push(0),
            Some(n) => {
                out.push(1);
                out.extend_from_slice(&[n.lines, n.spin as u8, n.piece as u8, n.clean_board as u8]);
                put_varint(&mut out, n.combo as u64);
                put_varint(&mut out, n.streak as u64);
                put_varint(&mut out, n.at);
                put_varint(&mut out, n.serial as u64);
            }
        }

        // The replay so far, while it still plays the run back and is small enough to be kept.
        let mut events = Vec::new();
        encode_events(&self.replay.events, &mut events);
        // (a finished run's keys are as the end left them: its log is whole)
        let settled = self.outcome.is_some() || self.handler.held().is_empty();
        let keep = self.replay_valid && settled && events.len() <= KEEP_MAX;
        out.push(keep as u8);
        if keep {
            out.extend_from_slice(&events);
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Session> {
        let mut r = Reader::new(bytes);
        let engine = r.u16()?;
        if !(ENGINE_OLDEST..=ENGINE_VERSION).contains(&engine) || r.u8()? != SESSION_FORMAT {
            return None;
        }
        let mode = ModeId::from_index(r.u8()?)?;
        let variant = r.u8()?;
        let seed = r.u64()?;
        let countdown = r.flag()?;
        let mut settings = Settings::replay_base();
        settings.decode_values(&mut r)?;
        let blen = r.varint()? as usize;
        settings.bindings = Bindings::decode(r.take(blen)?)?;
        let mut s = Session::with_engine(Start { mode, variant, seed, settings, countdown }, engine);

        s.now = r.varint()?;
        s.shift = r.varint()?;
        if s.shift > s.now {
            return None;
        }
        s.presses_base = r.varint32()?;
        s.serial = r.varint32()?;
        s.standard = r.flag()?;

        if r.flag()? {
            let end = End::from_index(r.u8()?)?;
            let time = r.varint()?;
            let score = r.varint()?;
            let lines = r.varint32()?;
            let grade = match r.u8()? {
                0 => None,
                g => Some(Grade(g)),
            };
            let ranked = r.flag()?;
            s.replay.header.end_time = r.varint()?;
            s.replay.header.digest = r.u32()?;
            s.outcome = Some(Outcome {
                mode,
                variant: s.run.variant,
                end,
                time,
                score,
                lines,
                grade,
                standard: s.standard,
                ranked,
            });
        }

        let n = r.varint()? as usize;
        s.game = Game::decode(r.take(n)?)?;
        // (the snapshot's entry and lock out rules are the engine's)
        let rules = s.game.rules();
        if rules.enter_above != enters_above(engine) || rules.whole_lock_out != locks_out_whole(engine) {
            return None;
        }
        s.run = s.run.clone().decode(&mut r)?;

        let mut v = [0u64; 15];
        for x in v.iter_mut() {
            *x = r.varint()?;
        }
        let small = |x: u64| u32::try_from(x).ok();
        let tiny = |x: u64| u16::try_from(x).ok();
        s.stats = Stats {
            time: v[0],
            pieces: small(v[1])?,
            lines: small(v[2])?,
            presses: small(v[3])?,
            attack: small(v[4])?,
            score: v[5],
            singles: small(v[6])?,
            doubles: small(v[7])?,
            triples: small(v[8])?,
            quads: small(v[9])?,
            twists: small(v[10])?,
            mini_twists: small(v[11])?,
            max_combo: tiny(v[12])?,
            max_streak: tiny(v[13])?,
            clean_boards: small(v[14])?,
        };
        // A fresh handler has counted nothing: the presses so far carry over.
        s.presses_base = s.stats.presses;

        if r.flag()? {
            let lines = r.u8()?;
            let spin = spin_from(r.u8()?)?;
            let piece = Piece::from_index(r.u8()?)?;
            let clean_board = r.flag()?;
            let combo = r.varint16()?;
            let streak = r.varint16()?;
            let at = r.varint()?;
            let serial = r.varint32()?;
            s.notice = Some(ClearNotice { lines, spin, piece, combo, streak, clean_board, at, serial });
        }

        // A fresh handler holds nothing, so the game does not either: no soft drop it could never let go of.
        s.game.set_held_input(HeldInput::default());
        if s.outcome.is_none() && s.game.soft_drop().is_some() {
            let t = s.game.now();
            s.game.command(t, Command::SoftDrop(None), &mut ());
        }
        s.replay_valid = r.flag()? && mode != ModeId::Taller;
        if s.replay_valid {
            s.replay.events = decode_events(&mut r)?;
        }
        if !r.is_empty() {
            return None;
        }
        Some(s)
    }
}
