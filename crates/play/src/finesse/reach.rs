//! The fewest moves with the clock in them, for the tests of a judged piece's room (DESIGN.md 7.14): what a player
//! can really do with a piece that falls as it is moved, under a handling of their own.

extern crate std;

use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use std::collections::HashMap;

use game_core::{Active, Board, Micros, Piece, Rules, Turn};
use game_handling::{frame_time, frames_after, frames_of, Action, Handler, HandlingConfig, Notice, Output, Outputs};
use game_handling::{Side, Timing};

/// A place: a piece's cells at rest, sorted.
pub(super) type Cells = [(i8, i8); 4];

#[derive(Default)]
struct Outs(Vec<(Micros, Output)>);

impl Outputs for Outs {
    fn output(&mut self, t: Micros, o: Output) {
        self.0.push((t, o));
    }
}

/// A piece in play and the keys on it, at a moment.
#[derive(Clone)]
struct Play {
    a: Active,
    fall_at: Option<Micros>,
    landed: Option<Micros>,
    keys: Handler,
    /// When a DCD wait of now ends.
    wait: Micros,
}

/// What two plays at one moment must share to go on alike.
type Key = (i8, i8, usize, Option<Micros>, Option<Micros>, Option<Side>, bool, Option<Micros>, Micros);

/// A board, the rules, a row's time to fall and the player's handling.
pub(super) struct Reach<'a> {
    pub rules: &'a Rules,
    pub board: &'a Board,
    pub row: Micros,
    pub keys: HandlingConfig,
    /// The lock delay (no reset is counted on).
    pub lock: Micros,
}

impl Reach<'_> {
    fn fits(&self, a: &Active) -> bool {
        self.rules.fits(self.board, a)
    }

    fn falls(&self, p: &Play) -> bool {
        self.board.fits(&p.a.moved(0, -1))
    }

    /// The piece moved at `t`: on the stack its fall ends, off it the next row is a whole wait away.
    fn moved(&self, p: &mut Play, t: Micros) {
        if !self.falls(p) {
            p.fall_at = None;
            p.landed = p.landed.or(Some(t));
        } else if p.landed.take().is_some() || p.fall_at.is_none() {
            p.fall_at = Some(t + self.row);
        }
    }

    fn notice(&self, p: &mut Play, t: Micros, n: Notice, outs: &mut Outs) {
        if n != Notice::Fell {
            p.wait = match frames_of(self.keys.dcd) {
                0 => t,
                k => frames_after(t, k),
            };
        }
        p.keys.notice(t, n, outs);
    }

    /// Everything handling asked for, and what comes of it.
    fn obey(&self, p: &mut Play, outs: &mut Outs) {
        while !outs.0.is_empty() {
            let (t, o) = outs.0.remove(0);
            let turn = match o {
                Output::Shift(s) | Output::ShiftToWall(s) => {
                    let dx = if s == Side::Left { -1 } else { 1 };
                    let mut b = p.a;
                    while self.fits(&b.moved(dx, 0)) {
                        b = b.moved(dx, 0);
                        if o == Output::Shift(s) {
                            break;
                        }
                    }
                    if b != p.a {
                        p.a = b;
                        self.moved(p, t);
                    }
                    continue;
                }
                Output::RotateCw => Turn::Cw,
                Output::RotateCcw => Turn::Ccw,
                Output::Rotate180 => Turn::Half,
                _ => continue,
            };
            if let Some((b, _)) = self.rules.turned(self.board, p.a, turn) {
                p.a = b;
                self.moved(p, t);
                self.notice(p, t, Notice::Rotated, outs);
            }
        }
    }

    /// Runs `p` to `to`, the game before handling at each moment. False when it locks on the way.
    fn run(&self, p: &mut Play, to: Micros) -> bool {
        let mut outs = Outs::default();
        while let Some(t) = [p.fall_at, p.keys.next_deadline()].into_iter().flatten().min().filter(|&t| t <= to) {
            if p.fall_at == Some(t) {
                p.a = p.a.moved(0, -1);
                p.fall_at = Some(t + self.row);
                if !self.falls(p) {
                    (p.fall_at, p.landed) = (None, Some(t));
                }
                self.notice(p, t, Notice::Fell, &mut outs);
                self.obey(p, &mut outs);
            }
            p.keys.advance(t, &mut outs);
            self.obey(p, &mut outs);
        }
        p.landed.is_none_or(|t| t + self.lock > to)
    }

    fn press(&self, p: &mut Play, t: Micros, a: Action) {
        let mut outs = Outs::default();
        p.keys.press(t, a, &mut outs);
        self.obey(p, &mut outs);
    }

    fn key(&self, p: &Play, now: Micros) -> Key {
        let wait = if p.wait > now { p.wait } else { 0 };
        let next = p.keys.next_deadline();
        (p.a.x, p.a.y, p.a.rot.index(), p.fall_at, p.landed, p.keys.direction(), p.keys.charged(), next, wait)
    }

    /// Where the piece is as it enters at `at`, by what the player holds: nothing, or a direction pressed at each frame
    /// of DAS before it (one charged, too), and with initial rotation a turn; and the moves it took.
    fn entries(&self, piece: Piece, at: Micros) -> Vec<(Play, usize)> {
        let (x, y) = self.rules.entry_place(piece);
        let plain = Active { piece, rot: self.rules.entry_rot(piece), x, y };
        let mut places = Vec::from_iter(self.fits(&plain).then_some((plain, 0)));
        for turn in [Turn::Cw, Turn::Ccw, Turn::Half] {
            let a = self.rules.turned_in_place(plain, turn);
            if self.rules.initial_rotation && (turn != Turn::Half || self.rules.half_turns) && self.fits(&a) {
                places.push((a, 1));
            }
        }
        let das = frames_of(self.keys.das);
        let mut out = Vec::new();
        for (a, moves) in places {
            let a = self.rules.entry_drop(self.board, a);
            let holds =
                [Action::Left, Action::Right].into_iter().flat_map(|k| (1..=das + 2).map(move |n| Some((k, n))));
            for held in [None].into_iter().chain(holds) {
                let mut keys = Handler::with_timing(self.keys, Timing::Frames);
                let mut outs = Outs::default();
                if let Some((k, n)) = held {
                    keys.press(at - frame_time(n), k, &mut outs);
                }
                // (what is due as the piece enters is the piece's)
                keys.advance(at - 1, &mut outs);
                outs.0.clear();
                let mut p = Play { a, fall_at: None, landed: None, keys, wait: at };
                self.moved(&mut p, at);
                self.notice(&mut p, at, Notice::Spawned, &mut outs);
                // (a press the piece had not come for yet moves it as it comes)
                if let Some(side) = p.keys.direction().filter(|_| !p.keys.charged()) {
                    outs.0.push((at, Output::Shift(side)));
                }
                self.obey(&mut p, &mut outs);
                out.push((p, moves + held.is_some() as usize));
            }
        }
        out
    }

    /// The places of `want` that no play of `piece`, which enters at `at`, reaches in as few moves as `want` gives
    /// them, its presses a frame apart: a search over every play, frame by frame.
    pub fn missed(&self, piece: Piece, at: Micros, mut want: BTreeMap<Cells, usize>) -> BTreeMap<Cells, usize> {
        let mut now: HashMap<Key, (Play, usize)> = HashMap::new();
        let keep = |m: &mut HashMap<Key, (Play, usize)>, p: Play, moves: usize, t: Micros| {
            let key = self.key(&p, t);
            if m.get(&key).is_none_or(|e| moves < e.1) {
                m.insert(key, (p, moves));
            }
        };
        for (p, moves) in self.entries(piece, at) {
            keep(&mut now, p, moves, at);
        }
        let turns = [Action::RotateCw, Action::RotateCcw, Action::Rotate180];
        let low = |c: &Cells| c.iter().map(|c| c.1 as usize).min().unwrap_or(0);
        let mut lost = BTreeMap::new();
        for k in 0.. {
            let t = at + frame_time(k);
            let most = want.values().max().copied().unwrap_or(0);
            // (a place over every play's piece, and the two rows a kick may lift it, is lost)
            let high = now.values().map(|(p, moves)| low(&p.a.cells()) + 2 * most.saturating_sub(*moves)).max();
            lost.extend(want.iter().filter(|w| high.is_none_or(|h| low(w.0) > h)).map(|w| (*w.0, *w.1)));
            want.retain(|c, _| !lost.contains_key(c));
            if want.is_empty() {
                return lost;
            }
            let mut next = HashMap::new();
            for (p, moves) in now.into_values().filter(|p| p.1 <= most) {
                let up = p.keys.direction().map(|s| {
                    let mut p = p.clone();
                    let a = if s == Side::Left { Action::Left } else { Action::Right };
                    p.keys.release(t, a, &mut Outs::default());
                    p
                });
                let mut then = |p: &Play, a: Option<Action>| {
                    let mut p = p.clone();
                    let moves = moves + a.is_some() as usize;
                    if moves > most {
                        return;
                    }
                    if let Some(a) = a {
                        self.press(&mut p, t, a);
                    }
                    let mut c = p.a;
                    while self.board.fits(&c.moved(0, -1)) {
                        c = c.moved(0, -1);
                    }
                    let mut c = c.cells();
                    c.sort_unstable();
                    if want.get(&c).is_some_and(|&n| moves <= n) {
                        want.remove(&c);
                    }
                    if self.run(&mut p, at + frame_time(k + 1)) {
                        keep(&mut next, p, moves, at + frame_time(k + 1));
                    }
                };
                then(&p, None);
                turns.into_iter().for_each(|a| then(&p, Some(a)));
                let free = up.as_ref().unwrap_or(&p);
                if up.is_some() {
                    then(free, None);
                    turns.into_iter().for_each(|a| then(free, Some(a)));
                }
                then(free, Some(Action::Left));
                then(free, Some(Action::Right));
            }
            now = next;
        }
        lost
    }
}
