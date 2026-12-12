//! A run: the game, handling and the mode together on one clock (DESIGN.md 7.2).

use alloc::vec::Vec;

use game_core::{
    Active, Board, Command, Dir, Event, Game, HeldInput, Micros, MoveResets, Piece, RowMask, Sink, SoftDrop, Spin,
    Timing, Turn, ENGINE_VERSION, MS, PREVIEW_MAX,
};
use game_handling::{Action, Handler, Notice, Output, Outputs, Side, SoftSpeed};

use crate::modes::ModeId;
use crate::replay::{InputEvent, Replay, ReplayHeader};
use crate::settings::{SettingId, Settings};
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
}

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
}

pub struct Session {
    start: Start,
    game: Game,
    handler: Handler,
    stats: Stats,
    replay: Replay,
    outcome: Option<Outcome>,
    notice: Option<ClearNotice>,
    now: Micros,
}

/// Handling's outputs, gathered to become commands.
struct Gathered(Vec<(Micros, Output)>);

impl Outputs for Gathered {
    fn output(&mut self, t: Micros, o: Output) {
        self.0.push((t, o));
    }
}

/// The game's events, gathered to become notices and statistics.
struct Heard(Vec<Event>);

impl Sink for Heard {
    fn event(&mut self, e: &Event) {
        self.0.push(*e);
    }
}

const fn dir(s: Side) -> Dir {
    match s {
        Side::Left => Dir::Left,
        Side::Right => Dir::Right,
    }
}

/// Handling's output as the game's command (DESIGN.md 7.2: one to one).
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

/// The timing the player's rule settings give (a mode may replace any part of it).
fn timing_of(s: &Settings) -> Timing {
    let ms = |id| s.get(id) as Micros * MS;
    let resets = s.get(SettingId::MoveResets);
    Timing {
        lock_delay: ms(SettingId::LockDelay),
        move_resets: if resets >= 31 { MoveResets::Unlimited } else { MoveResets::Limit(resets as u8) },
        entry_delay: ms(SettingId::EntryDelay),
        clear_entry_delay: ms(SettingId::EntryDelay),
        clear_delay: ms(SettingId::ClearDelay),
        ..Timing::default()
    }
}

impl Session {
    pub const COUNTDOWN: Micros = 1_000 * MS;

    pub fn new(start: Start) -> Session {
        let first = if start.countdown { Self::COUNTDOWN } else { 0 };
        // Placeholder (lane L3): each mode's gravity, timing, board and state (ModeRun).
        let game = Game::new(start.settings.rules(), timing_of(&start.settings), start.seed, first);
        let handler = Handler::new(start.settings.handling());
        let header = ReplayHeader {
            engine: ENGINE_VERSION,
            mode: start.mode,
            variant: start.variant,
            seed: start.seed,
            settings: start.settings.clone(),
            countdown: start.countdown,
            end_time: 0,
            digest: 0,
        };
        Session {
            start,
            game,
            handler,
            stats: Stats::default(),
            replay: Replay { header, events: Vec::new() },
            outcome: None,
            notice: None,
            now: 0,
        }
    }

    /// Hands handling's outputs to the game as commands, and the game's events back to handling as notices, until
    /// none are left (each notice gives at most one output, so it ends).
    fn run_outputs(&mut self, mut outs: Gathered) {
        while !outs.0.is_empty() {
            let mut heard = Heard(Vec::new());
            for (t, o) in core::mem::take(&mut outs.0) {
                self.game.command(t, command_of(o), &mut heard);
            }
            for e in &heard.0 {
                if let Some(n) = notice_of(e) {
                    self.handler.notice(self.game.now(), n, &mut outs);
                }
            }
        }
    }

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
        self.advance(t);
        self.replay.events.push(InputEvent { t, action: a, down });
        let mut outs = Gathered(Vec::new());
        if down {
            self.handler.press(t, a, &mut outs);
        } else {
            self.handler.release(t, a, &mut outs);
        }
        self.run_outputs(outs);
        let held = self.held_input();
        self.game.set_held_input(held);
        self.stats.presses = self.handler.presses();
    }

    pub fn release_all(&mut self, t: Micros) {
        for a in Action::ALL {
            if self.handler.held().contains(a) {
                self.release(t, a);
            }
        }
    }

    /// Runs the game, handling and the mode to `t` (7.2).
    pub fn advance(&mut self, t: Micros) {
        // Placeholder (lane L3): the deadline loop of 7.2 with the mode's deadlines and the statistics.
        if t < self.now {
            return;
        }
        let mut heard = Heard(Vec::new());
        self.game.advance(t, &mut heard);
        let mut outs = Gathered(Vec::new());
        self.handler.advance(t, &mut outs);
        self.run_outputs(outs);
        self.now = t;
        self.stats.time = t.saturating_sub(self.play_start());
        self.stats.pieces = self.game.pieces();
        self.stats.lines = self.game.lines();
    }

    /// Where play time starts: after the countdown, if there is one.
    fn play_start(&self) -> Micros {
        if self.start.countdown {
            Self::COUNTDOWN
        } else {
            0
        }
    }

    pub fn next_deadline(&self) -> Option<Micros> {
        match (self.game.next_deadline(), self.handler.next_deadline()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    pub fn now(&self) -> Micros {
        self.now
    }

    pub fn status(&self) -> Status {
        if self.outcome.is_some() {
            Status::Finished
        } else if self.now < self.play_start() {
            Status::Countdown
        } else {
            Status::Playing
        }
    }

    pub fn view(&self) -> View<'_> {
        let rules = self.game.rules();
        let looks = self.start.settings.looks();
        let mut next = [None; PREVIEW_MAX];
        for (i, slot) in next.iter_mut().enumerate().take(looks.previews as usize) {
            *slot = Some(self.game.next(i));
        }
        let s = &self.stats;
        View {
            board: self.game.board(),
            visible_rows: rules.visible_rows,
            active: self.game.active(),
            ghost: looks.ghost.and(self.game.ghost()),
            hold: self.game.hold(),
            hold_enabled: rules.hold,
            hold_available: self.game.hold_available(),
            next,
            clearing: self.game.clearing(),
            countdown_left: (self.status() == Status::Countdown).then(|| self.play_start() - self.now),
            notice: self.notice,
            hud: Hud {
                time: s.time,
                lines: s.lines,
                pieces: s.pieces,
                pps_x100: s.pps_x100(),
                kpp_x100: s.kpp_x100(),
                apm_x10: s.apm_x10(),
                attack: s.attack,
                ..Hud::default()
            },
            status: self.status(),
            lock_due: self.game.lock_due(),
            now: self.now,
        }
    }

    pub fn stats(&self) -> &Stats {
        &self.stats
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
        self.game.stop(t);
        self.replay.header.end_time = t;
        self.replay.header.digest = self.game.digest();
        self.outcome = Some(Outcome {
            mode: self.start.mode,
            variant: self.start.variant,
            end: End::Quit,
            time: self.stats.time,
            score: self.stats.score,
            lines: self.stats.lines,
            grade: None,
            standard: self.start.settings.is_standard_for(self.start.mode),
            ranked: false,
        });
    }

    pub fn replay(&self) -> &Replay {
        &self.replay
    }

    pub fn start(&self) -> &Start {
        &self.start
    }

    pub fn game(&self) -> &Game {
        &self.game
    }

    /// Practice only: back to the moment the last piece entered.
    pub fn can_undo(&self) -> bool {
        // Placeholder (lane L3).
        false
    }

    pub fn undo(&mut self, t: Micros) -> bool {
        // Placeholder (lane L3).
        let _ = t;
        false
    }

    /// For suspending a run when the app leaves (7.11); `decode` refuses another ENGINE_VERSION.
    pub fn encode(&self) -> Vec<u8> {
        // Placeholder (lane L3): the engine version alone.
        ENGINE_VERSION.to_le_bytes().to_vec()
    }

    pub fn decode(bytes: &[u8]) -> Option<Session> {
        // Placeholder (lane L3): refuses everything until `encode` holds a whole run.
        let _ = bytes;
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn start() -> Start {
        Start { mode: ModeId::Carrera, variant: 1, seed: 7, settings: Settings::defaults(), countdown: true }
    }

    #[test]
    fn a_session_counts_down_then_plays() {
        let mut s = Session::new(start());
        assert_eq!(s.status(), Status::Countdown);
        assert_eq!(s.view().countdown_left, Some(Session::COUNTDOWN));
        s.advance(Session::COUNTDOWN);
        assert_eq!(s.status(), Status::Playing);
        assert_eq!(s.view().next.iter().filter(|p| p.is_some()).count(), 5);
    }

    #[test]
    fn inputs_are_logged_and_a_quit_finishes() {
        let mut s = Session::new(start());
        s.press(1_200 * MS, Action::Left);
        s.release(1_300 * MS, Action::Left);
        assert_eq!(s.replay().events.len(), 2);
        s.quit(2_000 * MS);
        assert_eq!(s.status(), Status::Finished);
        assert_eq!(s.outcome().map(|o| (o.end, o.ranked)), Some((End::Quit, false)));
    }
}
