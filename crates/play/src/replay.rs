//! Replays: the seed, the settings and the input events of a run, played again deterministically (DESIGN.md 7.9).

use alloc::vec::Vec;

use game_core::{Micros, ENGINE_OLDEST, ENGINE_VERSION, MS};
use game_handling::Action;

use crate::codec::{put_u16, put_u32, put_u64, put_varint, Reader};
use crate::modes::ModeId;
use crate::session::{Session, Start};
use crate::settings::Settings;

/// The longest replay the app keeps (DESIGN.md 7.9).
pub const KEEP_MAX: usize = 32 * 1024;

/// Where the mode byte sits in an encoded replay (after the engine version), so the store can sort replays by
/// mode without decoding them.
pub(crate) const MODE_AT: usize = 2;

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
    /// The header (engine u16, mode u8, variant u8, seed u64, countdown u8, end time varint in microseconds, digest
    /// u32, the settings away from their defaults), then the events: their count, and each as a varint of the
    /// milliseconds since the one before and one byte `action << 1 | down` (DESIGN.md 7.9). Event times are whole
    /// milliseconds (the session makes them so).
    pub fn encode(&self, out: &mut Vec<u8>) {
        let h = &self.header;
        put_u16(out, h.engine);
        out.push(h.mode as u8);
        out.push(h.variant);
        put_u64(out, h.seed);
        out.push(h.countdown as u8);
        put_varint(out, h.end_time);
        put_u32(out, h.digest);
        h.settings.encode_values(out, true);
        encode_events(&self.events, out);
    }

    pub fn decode(bytes: &[u8]) -> Option<Replay> {
        let mut r = Reader::new(bytes);
        let engine = r.u16()?;
        let mode = ModeId::from_index(r.u8()?)?;
        let variant = r.u8()?;
        let seed = r.u64()?;
        let countdown = r.flag()?;
        let end_time = r.varint()?;
        let digest = r.u32()?;
        let mut settings = Settings::replay_base();
        settings.decode_values(&mut r)?;
        let events = decode_events(&mut r)?;
        if !r.is_empty() {
            return None;
        }
        let header = ReplayHeader { engine, mode, variant, seed, settings, countdown, end_time, digest };
        Some(Replay { header, events })
    }

    /// The encoded size, for the 32 KiB rule.
    pub fn encoded_len(&self) -> usize {
        let mut out = Vec::new();
        self.encode(&mut out);
        out.len()
    }

    /// Plays it again from the start, by its own engine's rules (an engine 2 replay enters its pieces as it did
    /// then); None for an engine older than ENGINE_OLDEST or newer than this one.
    pub fn player(&self) -> Option<ReplayPlayer> {
        if !(ENGINE_OLDEST..=ENGINE_VERSION).contains(&self.header.engine) {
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
        Some(ReplayPlayer {
            session: Session::with_engine(start, h.engine),
            events: self.events.clone(),
            next: 0,
            end: h.end_time,
        })
    }

    /// Runs it to its end and compares the digest.
    pub fn verify(&self) -> bool {
        let Some(mut p) = self.player() else { return false };
        p.advance(self.header.end_time);
        p.session().game().digest() == self.header.digest
    }
}

/// The events as their count, then each as a varint of the milliseconds since the last and `action << 1 | down`.
pub(crate) fn encode_events(events: &[InputEvent], out: &mut Vec<u8>) {
    put_varint(out, events.len() as u64);
    let mut last = 0;
    for e in events {
        put_varint(out, (e.t.saturating_sub(last)) / MS);
        last = e.t;
        out.push((e.action as u8) << 1 | e.down as u8);
    }
}

pub(crate) fn decode_events(r: &mut Reader<'_>) -> Option<Vec<InputEvent>> {
    let n = r.varint()?;
    // (a count no file could hold is damage, not a reason to reserve memory)
    let mut events = Vec::with_capacity(n.min(65_536) as usize);
    let mut t: Micros = 0;
    for _ in 0..n {
        t = t.checked_add(r.varint()?.checked_mul(MS)?)?;
        let b = r.u8()?;
        let action = Action::from_index(b >> 1)?;
        events.push(InputEvent { t, action, down: b & 1 == 1 });
    }
    Some(events)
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
        // A run the player left ends at its end time as a quit, as it did when it was played.
        if t >= self.end && self.next >= self.events.len() && self.session.outcome().is_none() {
            self.session.quit(self.end);
        }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn done(&self) -> bool {
        self.next >= self.events.len() && self.session.now() >= self.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingId;
    use alloc::vec;

    fn sample() -> Replay {
        let mut settings = Settings::defaults();
        settings.set(SettingId::Das, 90);
        settings.set(SettingId::Previews, 2);
        let header = ReplayHeader {
            engine: ENGINE_VERSION,
            mode: ModeId::Carrera,
            variant: 2,
            seed: 0x0123_4567_89ab_cdef,
            settings,
            countdown: true,
            end_time: 61_234_567,
            digest: 0xdead_beef,
        };
        let events = vec![
            InputEvent { t: 1_000 * MS, action: Action::Left, down: true },
            InputEvent { t: 1_000 * MS, action: Action::RotateCw, down: true },
            InputEvent { t: 1_133 * MS, action: Action::Left, down: false },
            InputEvent { t: 60_000 * MS, action: Action::Hold, down: true },
            InputEvent { t: 60_001 * MS, action: Action::Hold, down: false },
        ];
        Replay { header, events }
    }

    #[test]
    fn a_replay_round_trips() {
        let r = sample();
        let mut out = Vec::new();
        r.encode(&mut out);
        assert_eq!(out[MODE_AT], ModeId::Carrera as u8);
        assert_eq!(Replay::decode(&out), Some(r.clone()));
        assert_eq!(r.encoded_len(), out.len());
    }

    #[test]
    fn events_cost_two_or_three_bytes() {
        let mut out = Vec::new();
        let events: Vec<InputEvent> = (0..100)
            .map(|i| InputEvent { t: i * 100 * MS, action: Action::ALL[(i % 8) as usize], down: i % 2 == 0 })
            .collect();
        encode_events(&events, &mut out);
        // (100 ms deltas are one varint byte each, plus the action byte)
        assert_eq!(out.len(), 1 + 100 * 2);
        assert_eq!(decode_events(&mut Reader::new(&out)), Some(events));
    }

    #[test]
    fn damaged_replays_are_refused() {
        let mut out = Vec::new();
        sample().encode(&mut out);
        for cut in [0, 1, 5, out.len() - 1] {
            assert_eq!(Replay::decode(&out[..cut]), None, "cut at {cut}");
        }
        let mut extra = out.clone();
        extra.push(0);
        assert_eq!(Replay::decode(&extra), None);
        let mut bad_mode = out.clone();
        bad_mode[MODE_AT] = ModeId::ALL.len() as u8;
        assert_eq!(Replay::decode(&bad_mode), None);
        let mut bad_action = out.clone();
        let last = bad_action.len() - 1;
        bad_action[last] = 8 << 1;
        assert_eq!(Replay::decode(&bad_action), None);
    }

    #[test]
    fn another_engine_does_not_play() {
        let mut r = sample();
        r.header.engine = ENGINE_VERSION + 1;
        assert!(r.player().is_none());
        assert!(!r.verify());
        r.header.engine = ENGINE_OLDEST - 1;
        assert!(r.player().is_none());
    }

    /// A replay of engine 2 (before 0.3.2) plays by the rule it was recorded under: pieces enter in the top visible
    /// rows (`Rules::enter_above` off). `tests/device_run.rs` plays a real one, recorded on the Manta, to its digest.
    #[test]
    fn an_engine_2_replay_plays_by_its_own_entry_rule() {
        let mut r = sample();
        assert!(r.player().unwrap().session().game().rules().enter_above);
        r.header.engine = ENGINE_OLDEST;
        let p = r.player().expect("engine 2 still plays");
        assert!(!p.session().game().rules().enter_above);
        assert_eq!(p.session().replay().header.engine, ENGINE_OLDEST, "and stays engine 2");
    }
}
