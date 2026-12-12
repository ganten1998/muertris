//! Replays: the seed, the settings and the input events of a run, played again deterministically (DESIGN.md 7.9).

use alloc::vec::Vec;

use game_core::{Micros, ENGINE_VERSION};
use game_handling::Action;

use crate::modes::ModeId;
use crate::session::{Session, Start};
use crate::settings::Settings;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InputEvent {
    pub t: Micros,
    pub action: Action,
    pub down: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReplayHeader {
    pub engine: u16,
    pub mode: ModeId,
    pub variant: u8,
    pub seed: u64,
    /// What the run used (handling, rules, mode options).
    pub settings: Settings,
    pub countdown: bool,
    pub end_time: Micros,
    /// Game::digest at the end.
    pub digest: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    pub header: ReplayHeader,
    pub events: Vec<InputEvent>,
}

impl Replay {
    pub fn encode(&self, out: &mut Vec<u8>) {
        // Placeholder (lane L3): the codec of 7.9 (varint times, one byte `action << 1 | down`).
        let _ = out;
    }

    pub fn decode(bytes: &[u8]) -> Option<Replay> {
        // Placeholder (lane L3).
        let _ = bytes;
        None
    }

    /// Plays it again from the start; None for another ENGINE_VERSION.
    pub fn player(&self) -> Option<ReplayPlayer> {
        if self.header.engine != ENGINE_VERSION {
            return None;
        }
        let h = &self.header;
        let start = Start {
            mode: h.mode,
            variant: h.variant,
            seed: h.seed,
            settings: h.settings.clone(),
            countdown: h.countdown,
        };
        Some(ReplayPlayer { session: Session::new(start), events: self.events.clone(), next: 0, end: h.end_time })
    }

    /// Runs it to its end and compares the digest.
    pub fn verify(&self) -> bool {
        let Some(mut p) = self.player() else { return false };
        p.advance(self.header.end_time);
        p.session().game().digest() == self.header.digest
    }
}

pub struct ReplayPlayer {
    session: Session,
    events: Vec<InputEvent>,
    /// The first event not yet played.
    next: usize,
    end: Micros,
}

impl ReplayPlayer {
    pub fn advance(&mut self, t: Micros) {
        let t = t.min(self.end);
        while let Some(e) = self.events.get(self.next).copied().filter(|e| e.t <= t) {
            if e.down {
                self.session.press(e.t, e.action);
            } else {
                self.session.release(e.t, e.action);
            }
            self.next += 1;
        }
        self.session.advance(t);
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn done(&self) -> bool {
        self.next >= self.events.len() && self.session.now() >= self.end
    }
}
