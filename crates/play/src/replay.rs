//! Replays: the seed, the settings and the input events of a run, played again deterministically (DESIGN.md 7.9).

use alloc::vec::Vec;

use game_core::{carries_outside, plays, Micros, COLS, MS, ROWS};
use game_handling::Action;

use crate::codec::{put_u16, put_u32, put_u64, put_varint, Reader};
use crate::modes::ModeId;
use crate::session::{Session, Start};
use crate::settings::Settings;
use crate::versus::VersusStart;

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

/// Rubble given to the run from outside (engine 7 on, DESIGN.md 17.2): at `t`, after `after` key events were logged,
/// `rows` rows with their hole column `hole`. `number` counts them: the run's own count for rubble that enters at
/// once, the sender's number for an attack that arrives in a versus run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutsideEvent {
    pub t: Micros,
    pub after: u32,
    pub number: u32,
    pub rows: u8,
    pub hole: u8,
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
    /// A seat's part of a versus round (engine 7 on, DESIGN.md 17.2); None for a run played alone.
    pub versus: Option<VersusStart>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Replay {
    pub header: ReplayHeader,
    pub events: Vec<InputEvent>,
    /// Rubble from outside, in the order it came (engine 7 on; empty before).
    pub outside: Vec<OutsideEvent>,
}

impl Replay {
    /// The header (engine u16, mode u8, variant u8, seed u64, countdown u8, end time varint in microseconds, digest
    /// u32, the settings away from their defaults), then the events: their count, and each as a varint of the
    /// milliseconds since the one before and one byte `action << 1 | down` (DESIGN.md 7.9). Event times are whole
    /// milliseconds (the session makes them so). From engine 7 on, then the outside events and the versus start
    /// (DESIGN.md 17.2); an older engine's replay is the same bytes as before.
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
        if carries_outside(h.engine) {
            encode_outside(&self.outside, out);
            match &h.versus {
                None => out.push(0),
                Some(vs) => {
                    out.push(1);
                    vs.encode(out);
                }
            }
        }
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
        settings.decode_values_of(&mut r, engine)?;
        let events = decode_events(&mut r)?;
        let (mut outside, mut versus) = (Vec::new(), None);
        if carries_outside(engine) {
            outside = decode_outside(&mut r, &events)?;
            if r.flag()? {
                let vs = VersusStart::decode(&mut r)?;
                // (a format that trades no rubble takes none from outside)
                if !vs.format.trades_rubble() && !outside.is_empty() {
                    return None;
                }
                versus = Some(vs);
            }
        }
        if !r.is_empty() {
            return None;
        }
        let header = ReplayHeader { engine, mode, variant, seed, settings, countdown, end_time, digest, versus };
        Some(Replay { header, events, outside })
    }

    /// The encoded size, for the 32 KiB rule.
    pub fn encoded_len(&self) -> usize {
        let mut out = Vec::new();
        self.encode(&mut out);
        out.len()
    }

    /// Plays it again from the start, by its own engine's rules (an engine 2 replay enters its pieces as it did
    /// then); None for an engine whose runs no longer play, or not yet (`game_core::plays`).
    pub fn player(&self) -> Option<ReplayPlayer> {
        if !plays(self.header.engine) {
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
            session: Session::build(start, h.engine, h.versus),
            events: self.events.clone(),
            outside: self.outside.clone(),
            next: 0,
            next_outside: 0,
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

/// The outside events as their count, then each as varints of `after` and of the milliseconds since the one before
/// (each from the last event's), its number, then `rows` u8 and `hole` u8 (DESIGN.md 17.2).
pub(crate) fn encode_outside(outside: &[OutsideEvent], out: &mut Vec<u8>) {
    put_varint(out, outside.len() as u64);
    let (mut after, mut t) = (0, 0);
    for e in outside {
        put_varint(out, e.after.saturating_sub(after) as u64);
        put_varint(out, e.t.saturating_sub(t) / MS);
        (after, t) = (e.after, e.t);
        put_varint(out, e.number as u64);
        out.push(e.rows);
        out.push(e.hole);
    }
}

/// Reads `encode_outside` for a run whose key events are `events`: None for a hole outside the field, rows outside
/// 1..=ROWS, or an event out of time order with the key events around it.
pub(crate) fn decode_outside(r: &mut Reader<'_>, events: &[InputEvent]) -> Option<Vec<OutsideEvent>> {
    let n = r.varint()?;
    let mut outside = Vec::with_capacity(n.min(4_096) as usize);
    let (mut after, mut t) = (0u32, 0 as Micros);
    for _ in 0..n {
        after = after.checked_add(u32::try_from(r.varint()?).ok()?)?;
        t = t.checked_add(r.varint()?.checked_mul(MS)?)?;
        let number = r.varint32()?;
        let (rows, hole) = (r.u8()?, r.u8()?);
        let i = after as usize;
        let in_order = i <= events.len() && (i == 0 || events[i - 1].t <= t) && events.get(i).is_none_or(|e| t <= e.t);
        if !in_order || rows == 0 || rows as usize > ROWS || hole as usize >= COLS {
            return None;
        }
        outside.push(OutsideEvent { t, after, number, rows, hole });
    }
    Some(outside)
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
    outside: Vec<OutsideEvent>,
    /// The first event not yet played, and the first outside event.
    next: usize,
    next_outside: usize,
    end: Micros,
}

impl ReplayPlayer {
    pub fn advance(&mut self, t: Micros) {
        let t = t.min(self.end);
        loop {
            // (an outside event goes before the key event it was logged before: the order they came in)
            if let Some(o) = self.outside.get(self.next_outside).copied() {
                if o.after as usize <= self.next {
                    if o.t > t {
                        break;
                    }
                    self.session.deliver(o);
                    self.next_outside += 1;
                    continue;
                }
            }
            let Some(e) = self.events.get(self.next).copied().filter(|e| e.t <= t) else { break };
            if e.down {
                self.session.press(e.t, e.action);
            } else {
                self.session.release(e.t, e.action);
            }
            self.next += 1;
        }
        self.session.advance(t);
        // A run the player left ends at its end time as a quit, as it did when it was played.
        let played = self.next >= self.events.len() && self.next_outside >= self.outside.len();
        if t >= self.end && played && self.session.outcome().is_none() {
            self.session.quit(self.end);
        }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn done(&self) -> bool {
        self.next >= self.events.len() && self.next_outside >= self.outside.len() && self.session.now() >= self.end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::SettingId;
    use alloc::vec;
    use game_core::{ENGINE_OLDEST, ENGINE_VERSION};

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
            versus: None,
        };
        let events = vec![
            InputEvent { t: 1_000 * MS, action: Action::Left, down: true },
            InputEvent { t: 1_000 * MS, action: Action::RotateCw, down: true },
            InputEvent { t: 1_133 * MS, action: Action::Left, down: false },
            InputEvent { t: 60_000 * MS, action: Action::Hold, down: true },
            InputEvent { t: 60_001 * MS, action: Action::Hold, down: false },
        ];
        Replay { header, events, outside: Vec::new() }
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
        // (engine 8 was never published)
        for engine in [ENGINE_VERSION + 1, 8, ENGINE_OLDEST - 1] {
            r.header.engine = engine;
            assert!(r.player().is_none());
            assert!(!r.verify());
        }
    }

    /// Where the value of the field height's pair (id 22) sits in settings encoded at `at` (`encode_values`).
    fn height_value_at(bytes: &[u8], at: usize) -> usize {
        let varint_len = |i: usize| bytes[i..].iter().position(|b| b & 0x80 == 0).unwrap() + 1;
        assert!(bytes[at] < 0x80, "a count of one byte");
        let mut i = at + 1;
        for _ in 0..bytes[at] {
            let id = bytes[i];
            i += 1;
            if id == SettingId::FieldHeight as u8 {
                return i;
            }
            i += varint_len(i);
        }
        panic!("no field height in the settings");
    }

    /// Engine 6 (0.3.9 and 0.3.10) offered 20, 24 and 22 rows; engine 7 offers 22 and 24. A replay and a suspended
    /// run of engine 6 keep their choice to the bit: written back byte for byte, played on their own field.
    #[test]
    fn an_engine_6_run_keeps_its_field_height_to_the_bit() {
        let cases = [(6, 1, 24), (6, 2, 22), (5, 1, 24), (5, 2, 22), (7, 1, 24), (7, 2, 24)];
        for (engine, choice, rows) in cases {
            let mut r = sample();
            r.header.engine = engine;
            r.header.settings.set(SettingId::FieldHeight, 1);
            let mut bytes = Vec::new();
            r.encode(&mut bytes);
            let mut head = Vec::new();
            put_varint(&mut head, r.header.end_time);
            let at = height_value_at(&bytes, 2 + 1 + 1 + 8 + 1 + head.len() + 4);
            bytes[at] = choice;
            let back = Replay::decode(&bytes).expect("it decodes");
            assert_eq!(back.header.settings.rules_of(engine).visible_rows, rows, "engine {engine}, choice {choice}");
            assert_eq!(back.player().unwrap().session().game().rules().visible_rows, rows);
            let mut again = Vec::new();
            back.encode(&mut again);
            if engine <= 6 {
                assert_eq!(again, bytes, "engine {engine}, choice {choice}: written back to the bit");
            } else {
                // (engine 7 has two choices: a third is out of its range, and is clamped as any value is)
                assert_eq!(back.header.settings.get(SettingId::FieldHeight), 1);
            }
        }
        // (at the first choice, which a replay leaves out as the default: 20 rows in engine 6, 22 in the others)
        for (engine, rows) in [(5, 22), (6, 20), (7, 22)] {
            let mut r = sample();
            r.header.engine = engine;
            assert_eq!(r.player().unwrap().session().game().rules().visible_rows, rows, "engine {engine}");
        }
        // A suspended run of engine 6 at 22 rows (the settings of such a replay) comes back at 22 rows, its bytes
        // as they were.
        let mut r = sample();
        r.header.engine = 6;
        r.header.settings.set(SettingId::FieldHeight, 1);
        let mut bytes = Vec::new();
        r.encode(&mut bytes);
        let mut head = Vec::new();
        put_varint(&mut head, r.header.end_time);
        let at = height_value_at(&bytes, 2 + 1 + 1 + 8 + 1 + head.len() + 4);
        bytes[at] = 2;
        let settings = Replay::decode(&bytes).unwrap().header.settings;
        let start = Start { mode: ModeId::Carrera, variant: 1, seed: 9, settings, countdown: true };
        let mut s = Session::with_engine(start, 6);
        s.advance(1_500 * MS);
        let bytes = s.encode();
        let back = Session::decode(&bytes).expect("it resumes");
        assert_eq!((s.game().rules().visible_rows, back.game().rules().visible_rows), (22, 22));
        assert_eq!(back.encode(), bytes);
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

    #[test]
    fn a_versus_start_rides_in_an_engine_7_replay_alone() {
        use crate::versus::{DuelRules, Format};
        let vs = VersusStart { format: Format::Duel, seat: 1, match_seed: 99, round: 4, rules: DuelRules::default() };
        let mut r = sample();
        r.header.mode = ModeId::Tierra;
        r.header.variant = 1;
        r.header.versus = Some(vs);
        r.outside = vec![OutsideEvent { t: 1_100 * MS, after: 2, number: 0, rows: 3, hole: 6 }];
        let mut out = Vec::new();
        r.encode(&mut out);
        assert_eq!(Replay::decode(&out), Some(r.clone()));
        // A seat other than 0 or 1 is refused; so is a cut anywhere in the versus start.
        let mut tail = Vec::new();
        vs.encode(&mut tail);
        let at = out.len() - tail.len() + 1;
        assert_eq!((out[at - 2], out[at - 1], out[at]), (1, Format::Duel as u8, 1), "the flag, the format, the seat");
        let mut bad = out.clone();
        bad[at] = 2;
        assert_eq!(Replay::decode(&bad), None);
        for cut in at - 2..out.len() {
            assert_eq!(Replay::decode(&out[..cut]), None, "cut at {cut}");
        }
        // A format that trades no rubble takes none from outside.
        let mut race = r.clone();
        race.header.versus = Some(VersusStart { format: Format::Race, ..vs });
        let mut out = Vec::new();
        race.encode(&mut out);
        assert_eq!(Replay::decode(&out), None);
        race.outside.clear();
        let mut out = Vec::new();
        race.encode(&mut out);
        assert_eq!(Replay::decode(&out), Some(race));
        // An older engine has no place for it: its bytes are as before, and it reads back without one.
        let mut old = r.clone();
        old.header.engine = 6;
        old.outside.clear();
        let mut out = Vec::new();
        old.encode(&mut out);
        let mut alone = old.clone();
        alone.header.versus = None;
        let mut same = Vec::new();
        alone.encode(&mut same);
        assert_eq!(out, same);
        assert_eq!(Replay::decode(&out), Some(alone));
    }
}
