//! The finesse audit's own tools (DESIGN.md 7.15). A search of the fewest moves written from the engine's calls
//! alone (`Board::new`, `Board::fits`, `Rules::fits`, `Rules::turned`, `Rules::turned_in_place`, `Rules::entry_place`,
//! `Rules::entry_rot`, `Rules::entry_drop`), never the coach's solver or its moves; the coach's settings that can
//! change where a piece goes; and plays of key lists through real sessions, with real timed presses.

#![allow(dead_code)]

use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

use game_core::{Active, Board, Kicks, Micros, Phase, Piece, Queue, Randomizer, Rules, Turn};
use game_core::{MS, SECOND};
use game_handling::{frame_at_or_after, frame_time, frames_of, Action};
use game_play::finesse::{self, Drill, Keys, Move, Step};
use game_play::modes::ModeId;
use game_play::session::Session;
use game_play::settings::SettingId;

/// The cells of a piece at rest on the floor of the empty field, sorted: a place, read off the board.
pub type Cells = [(i8, i8); 4];

/// What the player may do besides pressing keys, and the control style. A move (a direction pressed, a turn) is one;
/// what a key does while it is held is free; the drop keys are the style's own (`drop_allowed`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Freedom {
    /// The Arcade style: the drop key takes the piece down without locking it, and soft drop held locks a piece
    /// that rests (as it lands, or when pressed on it).
    pub arcade: bool,
    /// The lock delay may lock a piece that rests: a lock without a key.
    pub lock_wait: bool,
    /// Gravity may bring the piece down without a key (the coach's Slow choice).
    pub gravity: bool,
    /// A held direction may stop short of the wall, one column at a time (ARR above 0: let go between repeats).
    pub partial: bool,
    /// The way of dropping a lock must take (DESIGN.md 7.13): Some(true), the drop key pressed (the hard drop in the
    /// Standard style; in the Arcade style the drop key, which moves may follow); Some(false), never pressed; None,
    /// either.
    pub drop_key: Option<bool>,
}

impl Freedom {
    /// Keys alone: nothing waits for the lock delay or gravity, and a hold goes to the wall (ARR 0). The coach's
    /// claim (DESIGN.md 7.13, 7.15).
    pub const fn keys(arcade: bool) -> Freedom {
        Freedom { arcade, lock_wait: false, gravity: false, partial: false, drop_key: None }
    }

    /// The same, with a lock dropped this way (`drop_key`).
    pub const fn way(self, drop_key: bool) -> Freedom {
        Freedom { drop_key: Some(drop_key), ..self }
    }
}

/// The drops each style allows a piece (the owner's rule, DESIGN.md 7.13), as the audit writes it on its own:
/// Standard, one press of the hard drop or soft drop at most; Arcade, one press of the drop key and one of soft
/// drop at most.
pub const fn drop_allowed(arcade: bool, hard: u32, soft: u32) -> bool {
    if arcade {
        hard <= 1 && soft <= 1
    } else {
        hard + soft <= 1
    }
}

/// A place's least: the fewest moves, and the fewest drop presses with them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Least {
    pub moves: u8,
    pub drops: u8,
}

impl Least {
    pub const NONE: Least = Least { moves: u8::MAX, drops: u8::MAX };

    pub const fn presses(self) -> u32 {
        self.moves as u32 + self.drops as u32
    }
}

/// What a state holds down (soft drop, left, right) and the drop presses it has used (the drop key, soft drop). A
/// direction held is a free trip to its wall (or, `partial`, a free column toward it) at any moment after its press:
/// its DAS charge, its repeats, the trip again after a turn or a fall, and the hand-over to it when the other
/// direction is let go are all of these. Letting go is free.
const SOFT: u8 = 1;
const LEFT: u8 = 2;
const RIGHT: u8 = 4;
const USED_HARD: u8 = 8;
const USED_SOFT: u8 = 16;
const MODES: usize = 32;

/// Box places the search keeps apart: x from -3, y from -3, 16 by 48 a rotation.
const XS: i32 = 16;
const YS: i32 = 48;

fn slot(a: &Active, mode: u8) -> usize {
    let (x, y) = (a.x as i32 + 3, a.y as i32 + 3);
    assert!((0..XS).contains(&x) && (0..YS).contains(&y), "a box outside the search's grid: {a:?}");
    (((a.rot.index() as i32 * XS + x) * YS + y) as usize) * MODES + mode as usize
}

/// The turns the rules give a player.
pub fn turns(rules: &Rules) -> Vec<Turn> {
    if rules.half_turns {
        vec![Turn::Cw, Turn::Ccw, Turn::Half]
    } else {
        vec![Turn::Cw, Turn::Ccw]
    }
}

/// The piece at `a` moved down until the next row is taken: where a hard drop puts it (the game's ghost).
pub fn rest(board: &Board, mut a: Active) -> Active {
    while board.fits(&a.moved(0, -1)) {
        a = a.moved(0, -1);
    }
    a
}

pub fn cells_of(a: &Active) -> Cells {
    let mut c = a.cells();
    c.sort_unstable();
    c
}

fn grounded(board: &Board, a: &Active) -> bool {
    !board.fits(&a.moved(0, -1))
}

/// A move costs this much in the search, a drop press one: fewest moves first, then fewest drop presses.
const MOVE: u16 = 4;

/// The fewest moves that lock `piece` in each place it can rest on the empty field with a drop of the style's own
/// (`drop_allowed`), and the fewest drop presses with them, by `rules` and what `free` allows: a search over (piece,
/// what is held, the drops used) from before the piece enters. Moves: a direction pressed (one column at once, then
/// held), a turn (the engine's `turned`, its kicks), a turn held while the piece enters (initial rotation: turned
/// where it enters if that fits, no kicks, then the entry drop). Drops: soft drop pressed (then held: the piece may
/// go down a row at any moment), the drop key (Standard: to the floor and locked; Arcade: to the floor). Free:
/// letting a key go, what a held key does (the Arcade style's drop key, that once pressed may be held all along: to the
/// floor again), and what `free` allows. Arcade: soft drop held on a piece that rests locks it at once, whatever else
/// the player would do.
pub fn fewest(rules: &Rules, piece: Piece, free: Freedom) -> BTreeMap<Cells, Least> {
    let board = Board::new();
    let mut dist = vec![u16::MAX; 4 * (XS * YS) as usize * MODES];
    let mut best: BTreeMap<Cells, u16> = BTreeMap::new();
    // (states by number, the heap ordered by cost: fewest moves, then fewest drop presses)
    let mut states: Vec<(Active, u8)> = Vec::new();
    let mut heap: BinaryHeap<Reverse<(u16, usize)>> = BinaryHeap::new();
    // (a lock of the way `free` asks for: the drop key used, by the state's mode)
    let lock = |best: &mut BTreeMap<Cells, u16>, a: &Active, mode: u8, cost: u16| {
        if free.drop_key.is_some_and(|k| k != (mode & USED_HARD != 0)) {
            return;
        }
        let e = best.entry(cells_of(a)).or_insert(u16::MAX);
        *e = (*e).min(cost);
    };
    // (a state reached: Arcade's soft drop held on a resting piece locks it there and then)
    let reach = |heap: &mut BinaryHeap<Reverse<(u16, usize)>>,
                 states: &mut Vec<(Active, u8)>,
                 best: &mut BTreeMap<Cells, u16>,
                 dist: &mut [u16],
                 a: Active,
                 mode: u8,
                 cost: u16| {
        if free.arcade && mode & SOFT != 0 && grounded(&board, &a) {
            lock(best, &a, mode, cost);
            return;
        }
        let s = slot(&a, mode);
        if cost < dist[s] {
            dist[s] = cost;
            states.push((a, mode));
            heap.push(Reverse((cost, states.len() - 1)));
        }
    };
    let (x, y) = rules.entry_place(piece);
    let plain = Active { piece, rot: rules.entry_rot(piece), x, y };
    reach(&mut heap, &mut states, &mut best, &mut dist, rules.entry_drop(&board, plain), 0, 0);
    if rules.initial_rotation {
        for t in turns(rules) {
            let turned = rules.turned_in_place(plain, t);
            if rules.fits(&board, &turned) {
                reach(&mut heap, &mut states, &mut best, &mut dist, rules.entry_drop(&board, turned), 0, MOVE);
            }
        }
    }
    while let Some(Reverse((cost, k))) = heap.pop() {
        let (a, mode) = states[k];
        if dist[slot(&a, mode)] < cost {
            continue;
        }
        let used = |bit: u8| mode & bit != 0;
        // Locks.
        if free.lock_wait && grounded(&board, &a) {
            lock(&mut best, &a, mode, cost);
        }
        let ghost = rest(&board, a);
        if !free.arcade {
            if !used(USED_HARD) && !used(USED_SOFT) {
                lock(&mut best, &ghost, mode | USED_HARD, cost + 1);
            }
        } else if ghost != a {
            let press = !used(USED_HARD) as u16;
            reach(&mut heap, &mut states, &mut best, &mut dist, ghost, mode | USED_HARD, cost + press);
        }
        // Free: let a key go; what a held key does; gravity.
        for bit in [SOFT, LEFT, RIGHT] {
            if mode & bit != 0 {
                reach(&mut heap, &mut states, &mut best, &mut dist, a, mode & !bit, cost);
            }
        }
        for (bit, dx) in [(LEFT, -1i8), (RIGHT, 1)] {
            if mode & bit == 0 || !rules.fits(&board, &a.moved(dx, 0)) {
                continue;
            }
            let mut b = a.moved(dx, 0);
            while !free.partial && rules.fits(&board, &b.moved(dx, 0)) {
                b = b.moved(dx, 0);
            }
            reach(&mut heap, &mut states, &mut best, &mut dist, b, mode, cost);
        }
        if (mode & SOFT != 0 || free.gravity) && board.fits(&a.moved(0, -1)) {
            reach(&mut heap, &mut states, &mut best, &mut dist, a.moved(0, -1), mode, cost);
        }
        // One press each.
        for (bit, dx) in [(LEFT, -1i8), (RIGHT, 1)] {
            if mode & bit == 0 {
                let b = if rules.fits(&board, &a.moved(dx, 0)) { a.moved(dx, 0) } else { a };
                reach(&mut heap, &mut states, &mut best, &mut dist, b, mode | bit, cost + MOVE);
            }
        }
        // (soft drop pressed once at most; in Standard not after the drop key, which has locked the piece)
        if !used(USED_SOFT) && (free.arcade || !used(USED_HARD)) {
            reach(&mut heap, &mut states, &mut best, &mut dist, a, mode | SOFT | USED_SOFT, cost + 1);
        }
        for t in turns(rules) {
            if let Some((b, _)) = rules.turned(&board, a, t) {
                reach(&mut heap, &mut states, &mut best, &mut dist, b, mode, cost + MOVE);
            }
        }
    }
    best.into_iter().map(|(c, k)| (c, Least { moves: (k / MOVE) as u8, drops: (k % MOVE) as u8 })).collect()
}

/// The coach's rules for a run with these settings (`Session::build`: hold and initial hold off; every new run
/// enters above the field and locks out wholly above it).
pub fn coach_rules(visible_rows: u8, kicks: Kicks, half_turns: bool, initial_rotation: bool) -> Rules {
    Rules { visible_rows, kicks, half_turns, initial_rotation, hold: false, initial_hold: false, ..Rules::default() }
}

/// The Arcade style's in the coach: `rules` but for the two rows it decides itself.
pub fn in_arcade(rules: Rules) -> Rules {
    Rules { arcade: true, ..rules }.settled()
}

/// Every combination of the Arcade style's: the height and initial rotation.
pub fn every_arcade_rules() -> Vec<Rules> {
    let of = |v| [false, true].map(|ir| in_arcade(coach_rules(v, Kicks::Standard, true, ir)));
    [22, 24].into_iter().flat_map(of).collect()
}

/// Every combination of the Standard style's rules that can move a piece on the coach's empty field: the height (22 and
/// 24 rows, and 20 for a suspended run of engine 6), kicks, half turns, initial rotation.
pub fn every_rules() -> Vec<Rules> {
    let mut out = Vec::new();
    for v in [20, 22, 24] {
        for kicks in [Kicks::Standard, Kicks::None] {
            for half in [false, true] {
                for ir in [false, true] {
                    out.push(coach_rules(v, kicks, half, ir));
                }
            }
        }
    }
    out
}

// ---- Real sessions

/// The first piece enters at the end of the countdown.
pub const ENTRY: Micros = Session::COUNTDOWN;
/// A tap: pressed and let go this much later, under the shortest DAS (50 ms, 3 frames).
pub const TAP: Micros = 20 * MS;
/// An ordinary press of soft drop: a row's time and more at the default factor with no gravity.
pub const PRESSED: Micros = 80 * MS;

/// The settings of a run that can change where a piece goes after a key, or what the drop does: the control style,
/// the rules (height, kicks, half turns, initial rotation) and handling, the coach's gravity, the delays. In the Arcade
/// style kicks and half turns do nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub arcade: bool,
    /// 24 rows (else 22).
    pub tall: bool,
    pub no_kicks: bool,
    pub half: bool,
    pub ir: bool,
    pub das: u32,
    pub arr: u32,
    pub dcd: u32,
    /// Soft drop's factor, 41 for instant.
    pub sdf: u32,
    /// The coach's Slow gravity (else None).
    pub slow: bool,
    pub entry_delay: u32,
    pub lock_delay: u32,
    /// Move resets, 31 for no limit.
    pub resets: u32,
}

impl Setup {
    /// The defaults of a new save.
    pub const DEFAULT: Setup = Setup {
        arcade: false,
        tall: false,
        no_kicks: false,
        half: true,
        ir: false,
        das: 100,
        arr: 0,
        dcd: 0,
        sdf: 20,
        slow: false,
        entry_delay: 0,
        lock_delay: 500,
        resets: 15,
    };

    pub fn settings(&self) -> Vec<(SettingId, u32)> {
        vec![
            (SettingId::ControlStyle, self.arcade as u32),
            (SettingId::FieldHeight, self.tall as u32),
            (SettingId::Kicks, self.no_kicks as u32),
            (SettingId::HalfTurns, self.half as u32),
            (SettingId::InitialRotation, self.ir as u32),
            (SettingId::Das, self.das),
            (SettingId::Arr, self.arr),
            (SettingId::Dcd, self.dcd),
            (SettingId::Sdf, self.sdf),
            (SettingId::EscuelaGravity, self.slow as u32),
            (SettingId::EntryDelay, self.entry_delay),
            (SettingId::LockDelay, self.lock_delay),
            (SettingId::MoveResets, self.resets),
        ]
    }

    pub fn rules(&self) -> Rules {
        let kicks = if self.no_kicks { Kicks::None } else { Kicks::Standard };
        let rules = coach_rules(if self.tall { 24 } else { 22 }, kicks, self.half, self.ir);
        if self.arcade {
            in_arcade(rules)
        } else {
            rules
        }
    }

    /// What a run with this setup lets the player do besides keys: the lock delay is always there; gravity with
    /// Slow; a hold that stops short with ARR above 0 (a frame or more).
    pub fn freedom(&self) -> Freedom {
        Freedom {
            arcade: self.arcade,
            lock_wait: true,
            gravity: self.slow,
            partial: self.arr_frames() > 0,
            drop_key: None,
        }
    }

    /// Frames from a direction's press to its next column, and from each column to the next.
    fn das_frames(&self) -> u64 {
        frames_of(self.das as Micros * MS)
    }

    fn arr_frames(&self) -> u64 {
        frames_of(self.arr as Micros * MS)
    }

    /// Whether a turn can be pressed after a lock and held as the next piece enters: with an entry delay that leaves
    /// a player the time.
    pub const fn waits_for_a_piece(&self) -> bool {
        self.entry_delay >= 200
    }

    /// A coach run (Escuela) with this setup: its first drill enters at ENTRY.
    pub fn coach(&self) -> Session {
        Session::new(crate::common::start(ModeId::Escuela, 0, 7, &self.settings()))
    }

    /// A practice run (Taller: the same session, no solver to build) whose first piece is `piece`, hold off, no undo,
    /// the coach's gravity: one piece's play through the real session, for the timed search.
    pub fn practice(&self, piece: Piece) -> Session {
        let seed = (0u64..).find(|&s| Queue::new(Randomizer::Bag7, s).peek(0) == piece).unwrap();
        let mut set = self.settings();
        set.extend([
            (SettingId::Hold, 0),
            (SettingId::InitialHold, 0),
            (SettingId::TallerUndo, 0),
            (SettingId::TallerGravity, self.slow as u32),
        ]);
        Session::new(crate::common::start(ModeId::Taller, 0, seed, &set))
    }

    /// How long a hold takes to bring the piece to the wall from anywhere: DAS (after any DCD wait), nine repeats,
    /// and two frames more.
    pub fn hold_time(&self) -> Micros {
        (self.das.max(self.dcd) as Micros + 9 * self.arr as Micros) * MS + 34 * MS
    }
}

/// A key pressed at `t` and let go at `until`.
pub fn key(s: &mut Session, t: Micros, a: Action, until: Micros) {
    s.press(t, a);
    s.release(until, a);
}

/// The drill in play's piece, once it is in play.
fn in_play(s: &Session) -> bool {
    s.game().phase() == Phase::Falling && s.game().active().is_some()
}

/// Advances in steps of a millisecond from `t` until `done` holds (at most `limit` later); the moment it did.
pub fn until(s: &mut Session, mut t: Micros, limit: Micros, done: impl Fn(&Session) -> bool) -> Micros {
    let end = t + limit;
    while !done(s) {
        assert!(t < end, "nothing came in {} ms", limit / MS);
        t = s.next_deadline().filter(|&d| d > t).map_or(t + MS, |d| d.min(t + 50 * MS));
        s.advance(t);
    }
    t
}

/// One drill played with its shown keys.
#[derive(Clone, Copy, Debug)]
pub struct Played {
    pub drill: Drill,
    pub keys: Keys,
    /// The piece just before its drop key.
    pub before_drop: Active,
    /// A moment after the drill locked.
    pub after: Micros,
}

/// Plays the drill whose piece is in play (or about to enter, its keys shown), from `t`, with the keys the coach
/// shows for it, as a player presses them: a tap is let go TAP later; a direction held to the wall is held until
/// the piece stands at that wall; a turn the coach marks as held while the piece enters is pressed at `held_from`
/// (before the piece enters) and let go once the piece is in play; the drop key is tapped; the Arcade style's soft
/// drop after it is let go PRESSED after it locks the piece, with the next one in play already.
pub fn play_shown(s: &mut Session, setup: &Setup, mut t: Micros, held_from: Option<Micros>) -> Played {
    let done = s.coach().unwrap().done.len();
    let target = s.view().coach.unwrap().target;
    let keys = target.unwrap_or_else(|| panic!("no keys shown, {done} drills done: {setup:?} {:?}", s.coach())).1;
    let mut steps = keys.steps().to_vec();
    let rules = setup.rules();
    if let (Some(at), true) = (held_from, keys.held_turn) {
        let Step::Move(m) = steps.remove(0) else { panic!("a held turn is a turn") };
        let a = action(m);
        s.press(at, a);
        t = until(s, at.max(t), 10 * SECOND, in_play);
        s.release(t + TAP, a);
        t += TAP + 40 * MS;
    } else {
        t = until(s, t, 10 * SECOND, in_play);
    }
    let mut before_drop = None;
    for step in steps {
        if !matches!(step, Step::Move(_)) && before_drop.is_none() {
            before_drop = s.game().active();
        }
        match step {
            Step::Move(m @ (Move::LeftWall | Move::RightWall)) => {
                let a = action(m);
                s.press(t, a);
                let end = t + setup.hold_time();
                s.advance(end);
                let p = s.game().active().unwrap();
                let dx = if m == Move::LeftWall { -1 } else { 1 };
                assert!(!rules.fits(s.game().board(), &p.moved(dx, 0)), "held to the wall: {m:?} {p:?}");
                s.release(end, a);
                t = end + 40 * MS;
            }
            Step::Move(m) => {
                key(s, t, action(m), t + TAP);
                t += TAP + 40 * MS;
            }
            Step::Drop => {
                key(s, t, Action::HardDrop, t + TAP);
                t += TAP + 5 * MS;
            }
            Step::Lock => {
                s.press(t, Action::SoftDrop);
                t = until(s, t, 60 * SECOND, |s| s.coach().unwrap().done.len() > done) + PRESSED;
                s.release(t, Action::SoftDrop);
                t += 40 * MS;
            }
        }
    }
    t = until(s, t, 10 * SECOND, |s| s.coach().unwrap().done.len() > done);
    let drill = *s.coach().unwrap().done.last().unwrap();
    Played { drill, keys, before_drop: before_drop.expect("a drop key"), after: t }
}

/// A whole coach run of every place in order with `setup`, each drill played with its shown keys (a turn the coach
/// marks as held while the piece enters is held into the entry whenever the entry delay leaves time to press it
/// first: the countdown for the first drill, the entry delay for the rest).
pub fn play_program(setup: &Setup) -> Vec<Played> {
    let mut s = setup.coach();
    let mut t = ENTRY - 300 * MS;
    let mut out = Vec::new();
    for i in 0..finesse::SPOTS {
        let held_from = (i == 0 || setup.waits_for_a_piece()).then_some(t);
        let p = play_shown(&mut s, setup, t, held_from);
        t = p.after;
        out.push(p);
    }
    assert!(s.outcome().is_some(), "the run ends at its last drill");
    out
}

pub const fn action(m: Move) -> Action {
    match m {
        Move::Cw => Action::RotateCw,
        Move::Ccw => Action::RotateCcw,
        Move::Half => Action::Rotate180,
        Move::Left | Move::LeftWall => Action::Left,
        Move::Right | Move::RightWall => Action::Right,
    }
}

// ---- The timed search

/// A press of `action` at `at`, let go at `until` (`at` for a tap).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Press {
    pub action: Action,
    pub at: Micros,
    pub until: Micros,
}

/// The end of a timed play: long enough for Slow gravity to bring a piece from the top of 24 rows to the floor
/// and the longest lock delay to lock it.
pub const END: Micros = ENTRY + 40 * SECOND;

/// A lock's presses by kind, each as the session counted it (6.1: a direction or soft drop pressed while it is held
/// already is no press).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counted {
    /// Left, right and the turns.
    pub moves: u32,
    /// The hard drop key (Arcade's drop key).
    pub hard: u32,
    pub soft: u32,
}

impl Counted {
    pub const fn total(self) -> u32 {
        self.moves + self.hard + self.soft
    }

    /// The drop is one of the style's own (`drop_allowed`).
    pub const fn drop_allowed(self, arcade: bool) -> bool {
        drop_allowed(arcade, self.hard, self.soft)
    }

    fn add(&mut self, a: Action) {
        match a {
            Action::HardDrop => self.hard += 1,
            Action::SoftDrop => self.soft += 1,
            _ => self.moves += 1,
        }
    }
}

/// A timed play under way: a practice run of one piece (`Setup::practice`), the keys pressed so far each at its
/// moment, and those still to be let go. Its entry delay is half a second, so the next piece enters well after the
/// first one's lock: the first enters at the countdown's end whatever the delay. Plays that begin alike share their
/// beginning (`walk` copies it), as does a run's start, which solves its rules for finesse (DESIGN.md 7.14).
#[derive(Clone)]
struct Play<'a> {
    setup: &'a Setup,
    s: Session,
    now: Micros,
    /// The keys held, each until when, in the order pressed.
    down: Vec<Press>,
    counted: Counted,
}

impl<'a> Play<'a> {
    fn new(setup: &'a Setup, piece: Piece) -> Play<'a> {
        let s = Setup { entry_delay: 500, ..*setup }.practice(piece);
        Play { setup, s, now: 0, down: Vec::new(), counted: Counted::default() }
    }

    /// Whether the piece has locked: no later key is its own.
    fn locked(&self) -> bool {
        self.s.stats().pieces > 0
    }

    /// Advances to `t`, stopping soon after the first lock.
    fn advance(&mut self, t: Micros) {
        // (in steps shorter than the entry delay, so no second piece locks within one)
        while !self.locked() && self.now < t {
            self.now = t.min(self.now + 400 * MS);
            self.s.advance(self.now);
        }
    }

    /// Lets go every key due before `t`, each at its moment (one due at `t` waits for the presses of that moment).
    fn let_go(&mut self, t: Micros) {
        while let Some((i, &p)) = self.down.iter().enumerate().filter(|(_, p)| p.until < t).min_by_key(|(_, p)| p.until)
        {
            self.advance(p.until);
            if self.locked() {
                return;
            }
            self.s.release(p.until, p.action);
            self.down.remove(i);
        }
    }

    fn press(&mut self, p: Press) {
        let before = self.s.stats().presses;
        self.s.press(p.at, p.action);
        if self.s.stats().presses > before {
            self.counted.add(p.action);
        }
        self.down.push(p);
    }

    /// The rest of the play, no key left to press: where its piece locks, None where it never does.
    fn end(mut self) -> Option<Cells> {
        self.let_go(END);
        let held = |a: Action| self.down.iter().any(|p| p.action == a);
        let sideways = held(Action::Left) || held(Action::Right);
        let soft = held(Action::SoftDrop);
        // (the last key has acted, and a direction still held has the piece at its wall)
        self.advance(self.now.max(ENTRY) + frame_time(3) + if sideways { self.setup.hold_time() } else { 0 });
        assert_eq!(self.counted.total(), self.s.stats().presses, "every press the session counted, by kind");
        let board = self.s.game().board();
        if !self.locked() && !soft {
            // Nothing but gravity moves the piece now, straight down: without it, one off the floor never locks.
            let a = self.s.game().active().expect("a piece in play");
            return (self.setup.slow || grounded(board, &a)).then(|| cells_of(&rest(board, a)));
        }
        self.advance(END);
        if !self.locked() {
            return None;
        }
        let board = self.s.game().board();
        let mut cells = Vec::new();
        for y in 0..8i8 {
            for x in 0..10i8 {
                if !board.get(x, y).is_empty() {
                    cells.push((x, y));
                }
            }
        }
        Some(cells.try_into().expect("one piece on the board"))
    }
}

/// The moments of the timed search for a piece entering at ENTRY with `setup`: before it enters (long enough
/// before for a direction to charge, and just before), as it enters, halfway through DAS, each column of a hold's
/// travel for a hold pressed as it enters (just after each of its repeats), and one row over the floor and on it,
/// by soft drop pressed as it enters and, with Slow gravity, by gravity alone. All in whole milliseconds.
pub fn moments(setup: &Setup) -> Vec<Micros> {
    let whole = |t: Micros| t.div_ceil(MS) * MS;
    let (das, arr) = (setup.das_frames(), setup.arr_frames());
    let das_time = setup.das as Micros * MS;
    let mut g = vec![ENTRY - whole(das_time) - 40 * MS, ENTRY - MS, ENTRY, ENTRY + whole(das_time / 2)];
    let charge = frame_at_or_after(ENTRY) + das;
    // (a hold from where a piece enters crosses at most five columns: its press's, then four repeats)
    for k in 0..if arr == 0 { 1 } else { 4 } {
        g.push(whole(frame_time(charge + k * arr)) + MS);
    }
    let rows = if setup.tall { 23 } else { 21 };
    let interval = if setup.sdf >= 41 { 0 } else { SECOND / setup.sdf as Micros };
    // (the Arcade style's T, J, L, S and Z enter with a cell in the row under their Standard selves')
    for n in rows - 1 - setup.arcade as Micros..=rows {
        g.push(ENTRY + n * interval + MS);
        if setup.slow {
            g.push(ENTRY + n * SECOND + MS);
        }
    }
    g.sort_unstable();
    g.dedup();
    g
}

/// Every press of the timed search at the moments `g`: a turn tapped (pressed before the piece enters, held until
/// just after it does: the initial rotation); the drop tapped once the piece is in play (the Arcade style's held to the
/// end too); a direction or soft drop tapped, held until each later moment, or held to the end.
pub fn presses(setup: &Setup, g: &[Micros]) -> Vec<Press> {
    let mut out = Vec::new();
    let turns: &[Action] = if setup.half && !setup.arcade {
        &[Action::RotateCw, Action::RotateCcw, Action::Rotate180]
    } else {
        &[Action::RotateCw, Action::RotateCcw]
    };
    for (k, &at) in g.iter().enumerate() {
        for &a in turns {
            out.push(Press { action: a, at, until: if at < ENTRY { ENTRY + MS } else { at } });
        }
        if at >= ENTRY {
            out.push(Press { action: Action::HardDrop, at, until: at });
            if setup.arcade {
                out.push(Press { action: Action::HardDrop, at, until: END });
            }
        }
        for a in [Action::Left, Action::Right, Action::SoftDrop] {
            out.push(Press { action: a, at, until: at });
            for &later in &g[k + 1..] {
                out.push(Press { action: a, at, until: later });
            }
            out.push(Press { action: a, at, until: END });
        }
    }
    out
}

/// A timed play and what it did: the place it locked in and the presses the session counted, by kind.
#[derive(Clone, Debug)]
pub struct Witness {
    pub piece: Piece,
    pub place: u8,
    pub counted: Counted,
    pub presses: Vec<Press>,
}

/// What a timed search found for one setup, over the plays whose drop is the style's own.
#[derive(Clone, Debug, Default)]
pub struct Searched {
    /// Timed plays run.
    pub plays: usize,
    /// The fewest moves a timed play locked each place with, and the fewest presses with them (none within the
    /// bound: `Least::NONE`).
    pub real: Vec<Least>,
    /// The same by the way of dropping: [with no press of the drop key, with it].
    pub real_by_way: [Vec<Least>; 2],
    /// A play for each place whose fewest moves are under the coach's fewest moves (the first found at that count).
    pub under_table: Vec<Witness>,
    /// Plays under the model's own bound (the model would not be a bound), either way or their own way of dropping:
    /// must stay empty.
    pub under_model: Vec<Witness>,
}

/// The model's bounds a timed search is held to, by place: either way of dropping, and each way's own ([with no
/// press of the drop key, with it]).
pub struct Bounds {
    pub either: Vec<Least>,
    pub by_way: [Vec<Least>; 2],
}

impl Bounds {
    pub fn of(rules: &Rules, free: Freedom) -> Bounds {
        Bounds {
            either: bound_of(rules, free),
            by_way: [bound_of(rules, free.way(false)), bound_of(rules, free.way(true))],
        }
    }
}

/// Every timed play of up to `most` presses (from `presses(setup, moments(setup))`, in time order, presses at one
/// moment in every order) of each piece with `setup`, against the coach's fewest moves `table` and the model's
/// bounds `bound` (all by place).
pub fn timed_search(setup: &Setup, most: usize, table: &[u8], bound: &Bounds) -> Searched {
    let g = moments(setup);
    let all = presses(setup, &g);
    let none = vec![Least::NONE; table.len()];
    let mut out = Searched { real: none.clone(), real_by_way: [none.clone(), none], ..Searched::default() };
    for piece in Piece::ALL {
        walk((piece, Play::new(setup, piece)), &all, most, &mut Vec::new(), table, bound, &mut out);
    }
    out
}

/// The play so far (`seq`) as it ends with no key more, then with each press that may come next.
fn walk(
    (piece, mut play): (Piece, Play),
    all: &[Press],
    depth: usize,
    seq: &mut Vec<Press>,
    table: &[u8],
    bound: &Bounds,
    out: &mut Searched,
) {
    out.plays += 1;
    let (counted, arcade) = (play.counted, play.setup.arcade);
    if let Some(cells) = counted.drop_allowed(arcade).then(|| play.clone().end()).flatten() {
        let place = finesse::spot_of(piece, &cells).expect("a piece at rest on the empty field is on a place");
        let i = place as usize;
        let w = || Witness { piece, place, counted, presses: seq.clone() };
        let way = (counted.hard > 0) as usize;
        if counted.moves < bound.either[i].moves as u32 || counted.moves < bound.by_way[way][i].moves as u32 {
            out.under_model.push(w());
        }
        let least = Least { moves: counted.moves as u8, drops: (counted.hard + counted.soft) as u8 };
        let by_way = &mut out.real_by_way[way][i];
        *by_way = (*by_way).min(least);
        if least < out.real[i] {
            if least.moves < out.real[i].moves && counted.moves < table[i] as u32 {
                out.under_table.retain(|x| x.place != place);
                out.under_table.push(w());
            }
            out.real[i] = least;
        }
    }
    if seq.len() == depth {
        return;
    }
    let from = seq.last().map_or(0, |p| p.at);
    for p in all.iter().filter(|p| p.at >= from) {
        // (the play runs on from one press's moment to the next's; once its piece has locked, no key is its own)
        play.let_go(p.at);
        play.advance(p.at);
        if play.locked() {
            return;
        }
        let mut with = play.clone();
        with.press(*p);
        seq.push(*p);
        walk((piece, with), all, depth, seq, table, bound, out);
        seq.pop();
    }
}

/// The model's bound for every place with `setup`'s rules and freedom, by place.
pub fn bound_of(rules: &Rules, free: Freedom) -> Vec<Least> {
    let mut out = vec![Least::NONE; finesse::SPOTS];
    for piece in Piece::ALL {
        for (cells, k) in fewest(rules, piece, free) {
            out[finesse::spot_of(piece, &cells).unwrap() as usize] = k;
        }
    }
    out
}

/// The same timed play in a coach run of the one drill `place` (its piece entering at ENTRY): the drill as the coach
/// judged and counted it, None when the piece did not lock by END.
pub fn coach_timed(setup: &Setup, place: u8, presses: &[Press]) -> Option<Drill> {
    let mut s = setup.coach();
    let program = finesse::Program { kind: finesse::ProgramKind::Weak, drills: vec![place] };
    assert!(s.set_program(program));
    let mut events: Vec<(Micros, usize, bool)> = Vec::new();
    for (i, p) in presses.iter().enumerate() {
        events.push((p.at, i, true));
        if p.until < END {
            events.push((p.until, i, false));
        }
    }
    events.sort_by_key(|&(t, i, down)| (t, !down, i));
    let done = |s: &Session| !s.coach().unwrap().done.is_empty();
    for (t, i, down) in events {
        s.advance(t);
        if done(&s) {
            break;
        }
        if down {
            s.press(t, presses[i].action);
        } else {
            s.release(t, presses[i].action);
        }
    }
    s.advance(END);
    s.coach().unwrap().done.first().copied()
}

/// The coach's fewest moves of every place by `rules` (the table under audit).
pub fn table(rules: &Rules) -> Vec<u8> {
    let sol = finesse::solve(rules);
    (0..finesse::SPOTS as u8).map(|i| sol.fewest_moves(i)).collect()
}
