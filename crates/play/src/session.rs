//! A run: the game, handling and the mode together on one clock (DESIGN.md 7.2).
//!
//! `advance(t)` steps from one deadline to the next (the game's, the mode's, handling's), and at each moment runs
//! the game, then the mode, then handling. The game's events go to the statistics, to the mode (which answers with
//! effects applied at the same moment) and as notices to handling, whose outputs become the game's commands at
//! that moment. Stepping deadline by deadline is what makes a run the same however often the caller advances: the
//! mode always reacts at the moment of the lock, never at the caller's `t`.

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;

use game_core::{
    carries_outside, counts_frames, enters_above, keeps_early_shift, knows_arcade, locks_out_whole, plays,
    turns_arcade, Active, Board, Command, Dir, Event, Game, HeldInput, Micros, Phase, Piece, RowMask, Sink, SoftDrop,
    Spin, Turn, COLS, ENGINE_OLDEST, ENGINE_VERSION, MS, PREVIEW_MAX, ROWS,
};
use game_handling::{Action, Handler, HeldSet, Notice, Output, Outputs, Side, SoftSpeed, Timing};

use crate::codec::{put_u16, put_u32, put_u64, put_varint, Reader};
use crate::finesse::{
    self, room, CoachRun, Drill, Finesse, Judge, KeyCount, Keys, Lessons, LockPresses, Program, Solution,
};
use crate::modes::{mode, Metric, ModeId};
use crate::records::RuleSet;
use crate::replay::{
    decode_events, decode_outside, encode_events, encode_outside, InputEvent, OutsideEvent, Replay, ReplayHeader,
    KEEP_MAX,
};
use crate::run::{Effect, ModeRun};
use crate::score;
use crate::settings::{Bindings, SettingId, Settings};
use crate::stats::Stats;
use crate::versus::{Attack, Format, SeatRun, VersusStart};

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
    /// Whose board the run counts on.
    pub rules: RuleSet,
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
    /// Finesse in every mode (DESIGN.md 7.14), where it is counted.
    pub finesse: Option<Finesse>,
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
/// The latest a suspended run's clock may be (a thousand years): a damaged one past it would overflow the frame grid's
/// sums.
const NOW_MAX: Micros = 1 << 55;
/// Steps at one moment past which the loop stops trusting it (a guard against a rules bug turning into a hang).
const SAME_MOMENT_MAX: u32 = 10_000;
/// Locks at one moment past which the Arcade style waits for the next (`Session::absorb`). With soft drop held where a
/// piece is on the stack as it enters, a mode that a full field only restarts would lock for ever in engines 4 to 7; a
/// moment that ends has fewer (they fill the field once at most, and the rows that go need cells that were there).
const SAME_MOMENT_LOCKS: u32 = 300;
/// An ordinary press at its longest: soft drop held no longer locks one Arcade piece (`Session::at_once`).
const PRESS: Micros = 100 * MS;
/// The version of `Session::encode`'s own layout (beside ENGINE_VERSION, which covers the rules).
const SESSION_FORMAT: u8 = 1;

#[derive(Clone)]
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
    /// Every rule setting left to the player and every option at its default.
    standard: bool,
    undo: VecDeque<Snapshot>,
    /// Engine 4: a direction pressed while no piece was in play, still the one held, whose press has moved nothing
    /// yet; the next piece to enter takes that column if the direction is still held and not past DAS by then.
    early: Option<Side>,
    /// Whether the run's engine keeps `early` (engine 4 on).
    keeps_early: bool,
    /// The Arcade control style (engine 4 on): the hard drop key drops without locking, and while soft drop is held a
    /// piece on the stack locks at once. (Its turns, engine 9 on, are the game's own rules: `Rules::arcade`.)
    arcade: bool,
    /// Arcade from engine 9 on: soft drop has been held since before the last lock (`guarded`).
    soft_spent: bool,
    /// The coach (Escuela): the fewest keys to every place by this run's rules. (None for the Arcade style up to engine
    /// 7, `counts_finesse`.)
    solution: Option<Solution>,
    /// Finesse in every mode (DESIGN.md 7.14): every mode's run of engine 7 on but the coach's, a versus seat's too
    /// (its own locks, nothing of it sent or in a round's proof).
    judge: Option<Box<Judge>>,
    /// A seat's part of a versus round (DESIGN.md 17.3): its queue of rubble and the attacks it sent.
    versus: Option<SeatRun>,
    /// Every event of the game so far, by the caller's clock.
    #[cfg(test)]
    heard: Vec<(Micros, Event)>,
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

/// Handling's output as the game's command (DESIGN.md 7.2: one to one; the Arcade style's exceptions are
/// `Session::absorb`'s).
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

/// Whether a run of `engine` counts finesse (DESIGN.md 7.13, 7.14): not the Arcade style as engines 4 to 7 have it,
/// whose fewest keys no table holds any more. Its runs play on as they did, and show none.
fn counts_finesse(settings: &Settings, engine: u16) -> bool {
    !(knows_arcade(engine) && settings.arcade()) || turns_arcade(engine)
}

/// The handler of `engine`'s runs: DAS, ARR and DCD in whole frames from engine 5 on, in microseconds before, so an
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
        Session::build(start, engine, None)
    }

    /// A run of `engine` that has `lines` already, on `board`: for a test of what a run comes to late.
    #[cfg(test)]
    pub(crate) fn late_in(engine: u16, start: Start, lines: u32, board: game_core::Board) -> Session {
        let mut s = Session::with_engine(start, engine);
        s.run.starts_at(lines);
        s.game = Game::with_board(*s.game.rules(), s.run.timing(), s.start.seed, s.run.play_start, board);
        s
    }

    /// A seat's run of a versus round (DESIGN.md 17.3), engine ENGINE_VERSION: `start` from `Format::start`.
    pub fn versus(start: Start, vs: VersusStart) -> Session {
        Session::build(start, ENGINE_VERSION, Some(vs))
    }

    /// A run of `engine`, a versus round's when `versus` is given (engine 7 on; an older engine plays alone).
    pub(crate) fn build(start: Start, engine: u16, versus: Option<VersusStart>) -> Session {
        let engine = engine.clamp(ENGINE_OLDEST, ENGINE_VERSION);
        let versus = versus.filter(|_| carries_outside(engine));
        let play_start = if start.countdown { Self::COUNTDOWN } else { 0 };
        let mut run = ModeRun::new(&start, play_start);
        if versus.is_some_and(|v| v.format == Format::Duel) {
            run.without_rise();
        }
        let handler = handler_of(&start.settings, engine);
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
        let arcade = knows_arcade(engine) && start.settings.arcade();
        let counts = counts_finesse(&start.settings, engine);
        let solution = (coach && counts).then(|| finesse::solve(&rules));
        // (runs of engine 7 on, which a suspended run carries it in; not the coach's)
        let judges = carries_outside(engine) && !coach && counts;
        let judge = judges.then(|| Box::new(Judge::new(&rules, &handler.config(), engine)));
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
            versus,
        };
        let standard = start.settings.rule_set(start.mode, engine) != RuleSet::Custom;
        let start_seed = start.seed;
        // (practice's undo and the coach's program, which comes from the save, are not in a replay)
        let replay_valid = !matches!(start.mode, ModeId::Taller | ModeId::Escuela);
        let mut s = Session {
            start,
            game,
            handler,
            run,
            stats: Stats { finesse: judge.is_some().then(Finesse::default), ..Stats::default() },
            replay: Replay { header, events: Vec::new(), outside: Vec::new() },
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
            soft_spent: false,
            solution,
            judge,
            versus: versus.map(|v| SeatRun::new(v, start_seed)),
            #[cfg(test)]
            heard: Vec::new(),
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

    /// What the places this run judged by the coach's table taught, not yet put in the coach's book (DESIGN.md
    /// 7.14): `SaveFile::finish_run` puts it there, and `take_learned` takes it for a run suspended.
    pub fn learned(&self) -> Option<&Lessons> {
        self.judge.as_ref().map(|j| &j.learned)
    }

    /// What play taught so far (`learned`), taken out of the run: for the book, as the run is suspended (a
    /// suspended run carries none of it).
    pub fn take_learned(&mut self) -> Option<Lessons> {
        self.judge.as_mut().map(|j| core::mem::take(&mut j.learned))
    }

    /// The fewest keys to every place by this run's rules (Escuela only).
    pub fn solution(&self) -> Option<&Solution> {
        self.solution.as_ref()
    }

    /// The fewest keys of place `i` as this run presses them.
    pub fn coach_keys(&self, i: u8) -> Option<Keys> {
        Some(self.solution.as_ref()?.keys(i, self.game.rules()))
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
        let again = down && self.handler.held().contains(a);
        if a == Action::SoftDrop {
            // (pressed again, on a second key too, or let go: what it is held for is no longer the last lock)
            self.soft_spent &= !down && self.handler.held().contains(a);
        }
        if down {
            let before = self.handler.presses();
            self.handler.press(tg, a, &mut Gathered(&mut outs));
            if a == Action::SoftDrop && again && self.game.soft_drop().is_none() {
                // (the coach's, done with at the last lock: a second key has it work again)
                outs.push_back((tg, Output::SoftOn(self.handler.config().soft)));
            }
            if self.handler.presses() > before {
                let hold = self.game.rules().hold;
                if let Some(k) = self.key_count() {
                    k.pressed(a, hold);
                }
            }
        } else {
            self.handler.release(tg, a, &mut Gathered(&mut outs));
            // (a key let go is no longer held from before the last lock)
            if !self.handler.held().contains(a) {
                if let Some(k) = self.key_count() {
                    k.released(a);
                }
                if a == Action::HardDrop && self.game.rules().arcade {
                    self.game.command(tg, Command::Drop(false), &mut ());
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

    /// Rubble from outside that enters at once (DESIGN.md 17.2): `rows` rows with their hole in column `hole`, from the
    /// bottom, at `t` (a whole millisecond, as inputs are), through the game's own `add_garbage`. Kept in the replay
    /// as an outside event. False when refused: an engine before 7, a versus run, a finished run, no rows, more than
    /// the board or a hole outside it.
    pub fn add_rubble(&mut self, t: Micros, rows: u8, hole: u8) -> bool {
        let engine = self.replay.header.engine;
        let refused = !carries_outside(engine) || self.versus.is_some() || self.outcome.is_some();
        if refused || rows == 0 || rows as usize > ROWS {
            return false;
        }
        if hole as usize >= COLS {
            return false;
        }
        let number = self.replay.outside.len() as u32;
        self.outside(OutsideEvent { t, after: 0, number, rows, hole })
    }

    /// An attack of the other seat that arrived at `t` (DESIGN.md 17.3): it waits in this seat's queue, with the hole
    /// the hole stream gives its number, and is kept in the replay as an outside event. False when refused: not a
    /// versus run of a format that trades rubble, a finished run, no rows or more than the board.
    pub fn receive(&mut self, t: Micros, number: u32, rows: u8) -> bool {
        let Some(v) = &mut self.versus else { return false };
        if !v.start.format.trades_rubble() || self.outcome.is_some() || rows == 0 || rows as usize > ROWS {
            return false;
        }
        let hole = v.hole(number);
        self.outside(OutsideEvent { t, after: 0, number, rows, hole })
    }

    /// The run's versus start, for a seat's run of a versus round.
    pub fn versus_start(&self) -> Option<&VersusStart> {
        self.versus.as_ref().map(|v| &v.start)
    }

    /// The attacks this seat has sent, in order (17.3); none for a run played alone.
    pub fn sent(&self) -> &[Attack] {
        self.versus.as_ref().map_or(&[], |v| &v.sent)
    }

    /// Rows waiting in this seat's queue (17.3).
    pub fn waiting(&self) -> u32 {
        self.versus.as_ref().map_or(0, |v| v.waiting())
    }

    /// An outside event of a replay, played back (`ReplayPlayer`): it does what it did when it was logged.
    pub(crate) fn deliver(&mut self, e: OutsideEvent) {
        if carries_outside(self.replay.header.engine) && self.outcome.is_none() {
            self.outside(e);
        }
    }

    /// Advances to the event's time, logs it after the key events so far, and lets its rows in (17.2), or, in a
    /// versus run, queues them (17.3).
    fn outside(&mut self, e: OutsideEvent) -> bool {
        let t = whole_ms(e.t, self.now);
        self.advance(t);
        if self.outcome.is_some() {
            return false;
        }
        let e = OutsideEvent { t, after: self.replay.events.len() as u32, ..e };
        self.replay.outside.push(e);
        if let Some(v) = &mut self.versus {
            v.arrive(t, e.number, e.rows, e.hole);
            return true;
        }
        let holes = alloc::vec![e.hole; e.rows as usize];
        let mut events = VecDeque::new();
        self.game.add_garbage(t - self.shift, &holes, &mut Heard(&mut events));
        self.absorb(events, VecDeque::new());
        self.update_time();
        true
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

    /// What the player holds for the next piece to enter: a turn (right, else left, else a half turn, which is a left
    /// one in the Arcade style) and hold.
    fn held_input(&self) -> HeldInput {
        let held = self.handler.held();
        let turn = if held.contains(Action::RotateCw) {
            Some(Turn::Cw)
        } else if held.contains(Action::RotateCcw) {
            Some(Turn::Ccw)
        } else if held.contains(Action::Rotate180) {
            Some(if self.game.rules().arcade { Turn::Ccw } else { Turn::Half })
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
        let mut locks = 0;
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
                // (Arcade: the hard drop key takes the piece down and keeps it there, once a press up to engine 7;
                // the 180 key is a second left key)
                let own_turns = self.game.rules().arcade;
                let c = match o {
                    Output::HardDrop if self.arcade => Command::Drop(true),
                    Output::Rotate180 if own_turns => Command::Rotate(Turn::Ccw),
                    o => command_of(o),
                };
                self.game.command(t, c, &mut Heard(&mut events));
                if matches!(c, Command::Drop(_)) && !own_turns {
                    self.game.command(t, Command::Drop(false), &mut Heard(&mut events));
                }
            } else if locks < SAME_MOMENT_LOCKS && self.arcade_lock_due() {
                locks += 1;
                // Arcade: soft drop held, the piece on the stack locks (as it lands, or as soft drop is pressed)
                self.key_acted(Action::SoftDrop);
                if self.run.coach.is_some() && self.game.rules().arcade && self.at_once() {
                    // (the coach: this press is still down as the next drill enters, and would have it on the floor
                    // before a key of its own, where an I cannot stand up. It is done with, until pressed again)
                    self.game.command(self.game.now(), Command::SoftDrop(None), &mut Heard(&mut events));
                }
                if !self.game.command(self.game.now(), Command::Lock, &mut Heard(&mut events)) {
                    return;
                }
            } else {
                return;
            }
        }
    }

    /// Arcade: soft drop is held and the piece in play rests on the stack.
    fn arcade_lock_due(&self) -> bool {
        self.arcade
            && self.outcome.is_none()
            && self.game.phase() == Phase::Falling
            && self.handler.held().contains(Action::SoftDrop)
            && self.game.grounded()
            && !self.guarded()
    }

    /// Arcade from engine 9 on: soft drop held from one piece into the next takes it down, but locks nothing until it
    /// is let go or pressed again. (In the coach it may be done with altogether: `absorb`.)
    fn guarded(&self) -> bool {
        self.soft_spent && (self.game.soft_drop().is_none() || self.at_once())
    }

    /// Whether a piece is on the stack so soon, by soft drop or gravity, that one ordinary press of soft drop would
    /// lock it and the next: its way down takes no longer than the press. And in all of the expert trial.
    fn at_once(&self) -> bool {
        let g = &self.game;
        self.start.mode == ModeId::Catrina || room(g.rules(), g.speed(), g.board()) <= PRESS
    }

    /// One event: statistics, the notice, practice's snapshots and the mode's reaction.
    fn observe(&mut self, t: Micros, e: &Event, events: &mut VecDeque<Event>) {
        #[cfg(test)]
        self.heard.push((t + self.shift, *e));
        let mut fx = Vec::new();
        match e {
            Event::Spawned { initial_turn, .. } => {
                self.run.on_spawn(t);
                let arcade = self.arcade;
                if let Some(k) = self.key_count() {
                    k.entered(*initial_turn, arcade);
                }
                self.deal_drills();
                if let Some(j) = &mut self.judge {
                    j.entered(self.game.rules(), self.game.timing().gravity, self.game.board(), t);
                }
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
                self.soft_spent = self.game.rules().arcade && self.handler.held().contains(Action::SoftDrop);
                // (the piece's presses, closed: the coach's drill or finesse in every mode judges them)
                let held = finesse::keys_held(self.handler.held());
                let presses = self.key_count().map(|k| k.close(held)).unwrap_or_default();
                self.count_lock(r);
                self.judge_lock(r, presses);
                self.run.on_lock(t, r, &mut fx);
                self.stats.score = self.run.score();
                self.judge_drill(r, presses, &mut fx);
                // (a versus seat's offset, attack and rubble in, after the mode's own reaction: 17.3)
                if let Some(v) = &mut self.versus {
                    v.on_lock(t + self.shift, r, &mut fx);
                }
            }
            Event::ToppedOut(_) => self.run.on_top_out(&mut fx),
            Event::Held { .. } => {
                // (a piece kept: its count ends, and it is not judged)
                let held = finesse::keys_held(self.handler.held());
                if let Some(k) = self.key_count() {
                    k.close(held);
                }
                if let Some(j) = &mut self.judge {
                    j.kept();
                }
            }
            Event::Garbage { .. } | Event::BoardRestarted => {
                if let Some(j) = &mut self.judge {
                    let g = &self.game;
                    j.board_changed(g.rules(), g.timing().gravity, g.board(), g.active(), t);
                }
            }
            Event::Shifted { dir: Dir::Left, .. } => self.key_acted(Action::Left),
            Event::Shifted { dir: Dir::Right, .. } => self.key_acted(Action::Right),
            // (not in the Arcade style, where soft drop's work is the lock, `absorb`: the press that locks a piece is
            // most often still down for the next one's first rows, which wants a drop of its own all the same)
            Event::Fell { soft: true, .. } if !self.game.rules().arcade => self.key_acted(Action::SoftDrop),
            _ => {}
        }
        for f in fx {
            self.apply(t, f, events);
            if self.outcome.is_some() {
                return;
            }
        }
    }

    /// The presses of the piece in play (DESIGN.md 7.13, 7.14): the one count of a run, the coach's drill's or, in
    /// every other mode, finesse's (a coach run judges nothing more: at most one of them).
    fn key_count(&mut self) -> Option<&mut KeyCount> {
        match (&mut self.run.coach, &mut self.judge) {
            (Some(c), _) => Some(&mut c.count),
            (None, Some(j)) => Some(&mut j.count),
            (None, None) => None,
        }
    }

    /// A key held from before the last lock into this piece's entry acted on the piece (a direction moved it; soft
    /// drop dropped it, or in the Arcade style locked it): it counts for this piece too, once (`KeyCount::acted`).
    fn key_acted(&mut self, a: Action) {
        if let Some(k) = self.key_count() {
            k.acted(a);
        }
    }

    /// Finesse in every mode: the piece in play locked after `presses` (DESIGN.md 7.14). Judged clean or at fault,
    /// or not judged.
    fn judge_lock(&mut self, r: &game_core::LockReport, presses: LockPresses) {
        let Some(j) = &mut self.judge else { return };
        let fault = j.locked(self.game.rules(), self.game.board(), r, presses);
        if let (Some(fault), Some(f)) = (fault, &mut self.stats.finesse) {
            f.judged = f.judged.saturating_add(1);
            f.faults = f.faults.saturating_add(fault as u32);
        }
    }

    /// The coach: a drill's piece locked. Its presses are those since the last drill locked, by kind, and it is right
    /// when the piece rests in the drill's place and the judge finds them clean (`finesse::clean`: no more moves than
    /// the place's fewest, a drop of the style's own). Then the board is emptied for the next drill, or the program
    /// is done.
    fn judge_drill(&mut self, r: &game_core::LockReport, presses: LockPresses, fx: &mut Vec<Effect>) {
        let Some(c) = &mut self.run.coach else { return };
        let Some(spot) = c.in_play() else { return };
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
        let right_spot = n == 4 && finesse::spot_of(r.piece, &cells) == Some(spot);
        // (a replay of the Arcade style up to engine 7 has no fewest to hold them to: any are)
        let fewest = self.solution.as_ref().map_or(presses.moves, |s| s.fewest_moves(spot));
        c.done.push(Drill::judged(spot, right_spot, presses, fewest, self.arcade));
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
        // (a versus run enters no record: 17.4)
        let ranked = end != End::Quit
            && metric != Metric::None
            && (metric != Metric::TimeLow || end == End::Goal)
            && self.versus.is_none();
        self.outcome = Some(Outcome {
            mode: self.start.mode,
            variant: self.run.variant,
            end,
            time: self.stats.time,
            score: self.stats.score,
            lines: self.stats.lines,
            grade: self.run.grade(),
            rules: self.rule_set(),
            ranked,
        });
    }

    fn rule_set(&self) -> RuleSet {
        match (self.standard, self.game.rules().arcade) {
            (false, _) => RuleSet::Custom,
            (true, true) => RuleSet::Arcade,
            (true, false) => RuleSet::Standard,
        }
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

    /// When the direction held now charges (session time), if one is held that has not.
    pub fn charges_at(&self) -> Option<Micros> {
        self.handler.charges_at().map(|at| at + self.shift)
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
            finesse: s.finesse,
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
    pub fn held(&self) -> HeldSet {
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
        // (the keys held as the piece entered are not held now: it is there as if none had been, and the next undo
        // goes back past it)
        self.game.let_go();
        if let Some(snap) = self.undo.back_mut() {
            (snap.game, snap.revision) = (self.game.clone(), self.game.revision());
        }
        self.run = snap.run;
        self.stats = snap.stats;
        self.presses_base = presses;
        self.handler = handler_of(&self.start.settings, self.replay.header.engine);
        self.count_presses();
        if let Some(j) = &mut self.judge {
            let g = &self.game;
            j.undone(g.rules(), g.timing().gravity, g.board(), g.active().is_some(), g.now());
        }
        self.shift = self.now - self.game.now();
        self.notice = None;
        self.replay_valid = false;
        self.update_time();
        true
    }

    /// For suspending a run when the app leaves (7.11), with the run's engine; `decode` refuses an engine it cannot
    /// play (`game_core::plays`).
    ///
    /// Everything but handling's state and practice's undo entries: a run is suspended paused, after
    /// `release_all`, when a fresh handler is the same as the old one. A run encoded with keys held comes back with
    /// none held and its replay no longer valid.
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
        // (engine 7 on: the outside events beside the key events, and whether the run is versus, which never resumes)
        if carries_outside(self.replay.header.engine) {
            if keep {
                encode_outside(&self.replay.outside, &mut out);
            }
            out.push(self.versus.is_some() as u8);
            // (0.3.11: finesse in every mode, its count and the piece in play's; a run suspended before carries
            // none, and resumes without it, and a versus seat's none, as it never resumes: DESIGN.md 7.14)
            if let (Some(j), Some(f), None) = (&self.judge, &self.stats.finesse, &self.versus) {
                put_varint(&mut out, f.judged as u64);
                put_varint(&mut out, f.faults as u64);
                j.encode(&mut out);
            }
        }
        out
    }

    pub fn decode(bytes: &[u8]) -> Option<Session> {
        let mut r = Reader::new(bytes);
        let engine = r.u16()?;
        if !plays(engine) || r.u8()? != SESSION_FORMAT {
            return None;
        }
        let mode = ModeId::from_index(r.u8()?)?;
        let variant = r.u8()?;
        let seed = r.u64()?;
        let countdown = r.flag()?;
        let mut settings = Settings::replay_base();
        settings.decode_values_of(&mut r, engine)?;
        let blen = r.varint()? as usize;
        settings.bindings = Bindings::decode(r.take(blen)?)?;
        let counts = counts_finesse(&settings, engine);
        if mode == ModeId::Escuela && !counts {
            return None;
        }
        let mut s = Session::with_engine(Start { mode, variant, seed, settings, countdown }, engine);

        s.now = r.varint()?;
        s.shift = r.varint()?;
        if s.shift > s.now || s.now > NOW_MAX {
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
                rules: s.rule_set(),
                ranked,
            });
        }

        let n = r.varint()? as usize;
        let fresh = *s.game.rules();
        s.game = Game::decode(r.take(n)?)?;
        // (the snapshot's entry and lock out rules are the engine's, and its style the settings' in that engine)
        let rules = s.game.rules();
        if (rules.enter_above, rules.whole_lock_out, rules.arcade)
            != (fresh.enter_above, fresh.whole_lock_out, fresh.arcade)
        {
            return None;
        }
        if s.game.now() > s.game_now() {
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
            finesse: None,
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

        // A fresh handler holds nothing, so the game does not either: no soft drop it could never let go of, nor an
        // Arcade drop key.
        s.game.set_held_input(HeldInput::default());
        if s.outcome.is_none() {
            let t = s.game.now();
            if s.game.soft_drop().is_some() {
                s.game.command(t, Command::SoftDrop(None), &mut ());
            }
            if fresh.arcade {
                s.game.command(t, Command::Drop(false), &mut ());
            }
        }
        s.replay_valid = r.flag()? && mode != ModeId::Taller;
        if s.replay_valid {
            s.replay.events = decode_events(&mut r)?;
        }
        if carries_outside(engine) {
            if s.replay_valid {
                s.replay.outside = decode_outside(&mut r, &s.replay.events)?;
            }
            if r.flag()? {
                return None;
            }
        }
        // (0.3.11 counted the Arcade style of its engine too: that count is read, and left behind)
        if (s.judge.is_some() || !counts) && !r.is_empty() {
            let f = Finesse { judged: r.varint32()?, faults: r.varint32()? };
            let piece = Judge::decode(&mut r)?;
            if f.faults > f.judged {
                return None;
            }
            if let Some(j) = &mut s.judge {
                j.resumed(piece, s.game.board());
                s.stats.finesse = Some(f);
            }
        } else {
            s.judge = None;
        }
        if !r.is_empty() {
            return None;
        }
        Some(s)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use crate::settings::{setting_defs, Kind, Scope};
    use game_core::{Gravity, Rng, SECOND};

    /// A run's settings and options at random, half of its rows at an end of their range: both styles' own but for the
    /// style, and half turns on (off, the Standard style's 180 key does nothing).
    fn any_start(rng: &mut Rng) -> Start {
        let mut settings = Settings::defaults();
        for d in setting_defs().iter().filter(|d| matches!(d.scope, Scope::Handling | Scope::Rule | Scope::ModeOption))
        {
            let (min, max) = match d.kind {
                Kind::Toggle => (0, 1),
                Kind::Choice(labels) => (0, labels.len() as u32 - 1),
                Kind::Number { min, max, .. } => (min, max),
            };
            let v = match rng.below(4) {
                0 => min,
                1 => max,
                _ => min + rng.below(max - min + 1),
            };
            settings.set(d.id, v);
        }
        settings.set(SettingId::ControlStyle, 0);
        settings.set(SettingId::HalfTurns, 1);
        // (the coach's program deals its own pieces)
        let modes: Vec<ModeId> = ModeId::ALL.into_iter().filter(|&m| m != ModeId::Escuela).collect();
        let mode = modes[rng.below(modes.len() as u32) as usize];
        let variant = settings.variant(mode);
        Start { mode, variant, seed: rng.next_u32() as u64, settings, countdown: rng.below(4) == 0 }
    }

    /// The same run in both styles, the Arcade one's second, under the same keys; its pieces are those `deal` makes of
    /// the randomizer's.
    struct Both {
        runs: [Session; 2],
        deal: fn(Piece) -> Piece,
    }

    impl Both {
        /// Every key and time goes through here: the pieces to come are dealt before `act` can bring one.
        fn each(&mut self, act: impl Fn(&mut Session)) {
            for s in &mut self.runs {
                for i in 0..PREVIEW_MAX {
                    let p = (self.deal)(s.game.next(i));
                    s.game.put_next(i, p);
                }
                act(s);
            }
        }

        fn advance(&mut self, t: Micros) {
            while let Some(d) = self.runs.iter().filter_map(|s| s.next_deadline()).min().filter(|&d| d < t) {
                self.each(|s| s.advance(d));
            }
            self.each(|s| s.advance(t));
        }
    }

    /// How long soft drop may be held from now with no piece coming to rest, whatever moves it sideways: under the time
    /// it takes to come down to the stack's highest cell, but for three rows the stack may rise.
    fn soft_in_the_air(s: &Session) -> Option<Micros> {
        let SoftSpeed::Factor(f) = s.start.settings.handling().soft else { return None };
        let row = match s.game.timing().gravity {
            Gravity::Every(g) => g,
            Gravity::None => SECOND,
            Gravity::Instant => return None,
        };
        let lowest = s.game.active()?.cells().iter().map(|c| c.1).min()?;
        let rows = lowest - s.game.board().height() as i8 - 3;
        Some((rows.max(0) as Micros * (row / f as Micros)).min(400 * MS))
    }

    /// The events of a short run of random keys in each style, and the runs.
    fn played(seed: u64, keys: &[Action], deal: fn(Piece) -> Piece) -> Both {
        let mut rng = Rng::new(seed, 13);
        let start = any_start(&mut rng);
        let mut arcade = start.clone();
        arcade.settings.set(SettingId::ControlStyle, 1);
        let mut b = Both { runs: [start, arcade].map(Session::new), deal };
        let end = if b.runs[0].start.countdown { SECOND } else { 0 } + (4 + rng.below(20)) as Micros * SECOND;
        let mut held: Vec<(Micros, Action)> = Vec::new();
        let mut t = 0;
        loop {
            t += if t < end { rng.below(220) as Micros * MS } else { SECOND };
            held.sort_by_key(|h| h.0);
            while held.first().is_some_and(|&(up, _)| up <= t) {
                let (up, a) = held.remove(0);
                b.advance(up);
                b.each(|s| s.release(up, a));
            }
            b.advance(t);
            if t >= end + SECOND {
                return b;
            }
            let a = keys[rng.below(keys.len() as u32) as usize];
            if held.iter().any(|h| h.1 == a) {
                continue;
            }
            let long = if rng.below(3) == 0 { 700 } else { 90 };
            let mut up = t + (1 + rng.below(long)) as Micros * MS;
            if a == Action::SoftDrop {
                let Some(most) = soft_in_the_air(&b.runs[0]).filter(|&m| m > 3 * MS) else { continue };
                up = up.min(whole_ms(t, 0) + most - 2 * MS);
            }
            b.each(|s| s.press(t, a));
            held.push((up, a));
        }
    }

    /// The first event two runs differ by, as `seen` has them, and how many they share.
    fn same_events(b: &Both, seed: u64, seen: fn(Event) -> Event) -> usize {
        let [standard, arcade] = &b.runs;
        let of = |s: &Session| s.heard.iter().map(|&(t, e)| (t, seen(e))).collect::<Vec<_>>();
        let (x, y) = (of(standard), of(arcade));
        let differ = (0..x.len().max(y.len())).find(|&i| x.get(i) != y.get(i));
        assert!(
            differ.is_none(),
            "{seed}: Standard {:?}, Arcade {:?}, {:?} {:?}",
            differ.and_then(|i| x.get(i)),
            differ.and_then(|i| y.get(i)),
            standard.start.mode,
            standard.start.settings.handling(),
        );
        let bare = |s: &Session| (Stats { finesse: None, ..s.stats }, s.outcome().map(|o| (o.end, o.time, o.score)));
        assert_eq!(bare(standard), bare(arcade), "{seed}");
        assert_eq!(standard.game.board(), arcade.game.board(), "{seed}");
        x.len()
    }

    /// `runs` seeds shared out over a few threads: what `run` counts, summed.
    fn over(runs: u64, run: impl Fn(u64) -> [usize; 4] + Sync) -> [usize; 4] {
        const THREADS: u64 = 8;
        std::thread::scope(|sc| {
            let some = (0..THREADS).map(|k| {
                let run = &run;
                sc.spawn(move || (0..runs / THREADS).map(|i| run(i * THREADS + k)).fold([0; 4], add))
            });
            some.collect::<Vec<_>>().into_iter().map(|t| t.join().expect("a run differs")).fold([0; 4], add)
        })
    }

    fn add(a: [usize; 4], b: [usize; 4]) -> [usize; 4] {
        core::array::from_fn(|i| a[i] + b[i])
    }

    fn count(s: &Session, what: fn(&Event) -> bool) -> usize {
        s.heard.iter().filter(|(_, e)| what(e)).count()
    }

    /// The Arcade style changes no speed and no delay of the player's (DESIGN.md 6.3): with neither a turn nor a piece
    /// that comes to rest under a drop key, a run of the O and the I, which enter as the Standard style's do, is the
    /// Standard style's event for event, whatever the settings.
    #[test]
    fn without_a_turn_or_a_drop_an_arcade_run_is_a_standard_run() {
        use Action::{Hold, Left, Right, SoftDrop};
        let keys = [Left, Right, Left, Right, Hold, SoftDrop, SoftDrop];
        let deal = |p: Piece| if (p as u8).is_multiple_of(2) { Piece::O } else { Piece::I };
        let n = over(10_000, |seed| {
            let b = played(seed, &keys, deal);
            let s = &b.runs[1];
            [
                same_events(&b, seed, |e| e),
                count(s, |e| matches!(e, Event::Locked(_))),
                count(s, |e| matches!(e, Event::Locked(r) if r.lines > 0)),
                count(s, |e| matches!(e, Event::Fell { soft: true, .. })),
            ]
        });
        std::println!("{n:?} events, locks, clears, soft drop rows");
        assert!(n[0] > 900_000 && n[1] > 20_000 && n[2] > 100 && n[3] > 80_000, "{n:?}");
    }

    /// With turns too, on O pieces alone, which no turn moves: the same events, but for which turn it was (the Arcade
    /// style's 180 key turns left).
    #[test]
    fn turning_an_o_an_arcade_run_is_a_standard_run() {
        use Action::{Hold, Left, Right, Rotate180, RotateCcw, RotateCw, SoftDrop};
        let keys = [Left, Right, Hold, SoftDrop, RotateCw, RotateCcw, Rotate180];
        let seen = |e: Event| match e {
            Event::Rotated { kick, .. } => Event::Rotated { turn: Turn::Cw, kick },
            Event::Spawned { piece, from_hold, initial_turn } => {
                Event::Spawned { piece, from_hold, initial_turn: initial_turn.map(|_| Turn::Cw) }
            }
            e => e,
        };
        let n = over(4_000, |seed| {
            let b = played(seed, &keys, |_| Piece::O);
            let s = &b.runs[1];
            [
                same_events(&b, seed, seen),
                count(s, |e| matches!(e, Event::Locked(_))),
                count(s, |e| matches!(e, Event::Rotated { .. })),
                count(s, |e| matches!(e, Event::Spawned { initial_turn: Some(_), .. })),
            ]
        });
        std::println!("{n:?} events, locks, turns, turns held into an entry");
        assert!(n[0] > 300_000 && n[1] > 5_000 && n[2] > 100_000 && n[3] > 1_000, "{n:?}");
    }

    /// One ordinary press of soft drop locks one Arcade piece, at every level and soft drop factor and over every
    /// stack: on a piece the drop key has put to rest, or from the moment one enters.
    #[test]
    fn one_ordinary_press_locks_one_piece() {
        let mut presses = 0;
        for (level, sdf) in (1..=20).flat_map(|l| [1, 10, 20, 40, 41].map(|f| (l, f))) {
            let mut settings = Settings::defaults();
            for (id, v) in [(SettingId::ControlStyle, 1), (SettingId::VigiliaStartLevel, level), (SettingId::Sdf, sdf)]
            {
                settings.set(id, v);
            }
            for (high, first) in [0, 5, 9, 12, 15, 17, 18].into_iter().flat_map(|h| [(h, true), (h, false)]) {
                let mut board = Board::new();
                for (x, y) in (2..8).flat_map(|x| (0..high).map(move |y| (x, y))) {
                    board.set(x, y, game_core::Cell::of(Piece::O));
                }
                let seed = (level + sdf) as u64;
                let start =
                    Start { mode: ModeId::Vigilia, variant: 0, seed, settings: settings.clone(), countdown: true };
                let mut s = Session::late_in(ENGINE_VERSION, start, 0, board);
                let t = SECOND + 20 * MS;
                if first {
                    s.press(t - 10 * MS, Action::HardDrop);
                    s.release(t - 5 * MS, Action::HardDrop);
                }
                s.press(t, Action::SoftDrop);
                s.release(t + PRESS, Action::SoftDrop);
                let pieces = s.stats().pieces;
                assert!(pieces == 1 || pieces == 0 && !first, "level {level}, {sdf} x, {high} rows: {pieces} locks");
                presses += 1;
            }
        }
        assert_eq!(presses, 20 * 5 * 14);
    }
}
