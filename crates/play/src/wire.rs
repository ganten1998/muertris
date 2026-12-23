//! Versus messages (DESIGN.md 17.5): encoding and decoding, and nothing else. The host carries the bytes; the
//! rules of what is sent when are 17.5's, and the bench (crates/play/tests/bench) plays them.
//!
//! Each message is at most `MESSAGE_MAX` bytes: a tag byte, then its fields, integers as varints unless sized.
//! `Message::decode` never panics, whatever the bytes.

use alloc::vec::Vec;

use game_core::{Micros, ENGINE_VERSION, MS, ROWS};

use crate::codec::{fnv1a, put_u16, put_u32, put_u64, put_varint, Reader};
use crate::session::End;
use crate::settings::{setting_defs, Scope, Settings};
use crate::versus::{Attack, DuelRules, Format};

/// The longest message.
pub const MESSAGE_MAX: usize = 1_024;
/// The most bytes of a replay one Chunk carries.
pub const CHUNK_MAX: usize = 1_000;
/// The most chunks one replay may take (a guard for `Gather`: about a megabyte).
pub const CHUNKS_MAX: u32 = 1_024;
/// This build's version of the messages. Hello's layout is kept by every version, so that a device can always read
/// another's Hello and refuse it.
pub const WIRE_VERSION: u8 = 1;

const TAG_HELLO: u8 = 1;
const TAG_READY: u8 = 2;
const TAG_GO: u8 = 3;
const TAG_ATTACK: u8 = 4;
const TAG_SUMMARY: u8 = 5;
const TAG_END: u8 = 6;
const TAG_CHUNK: u8 = 7;
const TAG_REMATCH: u8 = 8;

/// What each seat says first, once a match: what it will play, by which rules. Mode and format stay raw bytes, so a
/// Hello of a newer build (a mode or format this one does not know) still reads, and is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hello {
    pub wire: u8,
    pub engine: u16,
    pub mode: u8,
    pub variant: u8,
    pub format: u8,
    /// `rules_hash` of the format, its variant and the rules.
    pub rules: u32,
}

/// Why two Hellos do not make a match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Another wire version or engine: one device needs an update.
    Engine,
    /// Another mode, variant, format or rules.
    Rules,
}

impl Hello {
    /// This build's Hello for a match of `format` and `variant` by `rules`.
    pub fn new(format: Format, variant: u8, rules: &DuelRules) -> Hello {
        Hello {
            wire: WIRE_VERSION,
            engine: ENGINE_VERSION,
            mode: format.mode() as u8,
            variant: format.variant(variant),
            format: format as u8,
            rules: rules_hash(format, variant, rules),
        }
    }

    /// Whether the two seats' Hellos make a match.
    pub fn agree(&self, other: &Hello) -> Result<(), Refusal> {
        if (self.wire, self.engine) != (other.wire, other.engine) {
            Err(Refusal::Engine)
        } else if self != other {
            Err(Refusal::Rules)
        } else {
            Ok(())
        }
    }

    pub fn format(&self) -> Option<Format> {
        Format::from_index(self.format)
    }
}

/// FNV-1a over the format, its mode and variant, every Rule setting and mode option of the format's start (id and
/// value), and the DuelRules' encoding (17.5).
pub fn rules_hash(format: Format, variant: u8, rules: &DuelRules) -> u32 {
    let start = format.start(variant, 0, &Settings::defaults());
    let mut b = alloc::vec![format as u8, start.mode as u8, start.variant];
    for d in setting_defs().iter().filter(|d| matches!(d.scope, Scope::Rule | Scope::ModeOption)) {
        b.push(d.id as u8);
        put_u32(&mut b, start.settings.get(d.id));
    }
    rules.encode(&mut b);
    fnv1a(&b)
}

/// For the other seat's display only, never for a result: sent at each lock.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    /// The stack's height in rows.
    pub height: u8,
    pub waiting: u32,
    pub lines: u32,
    pub score: u64,
}

/// Why a seat's run ended. `Stopped` is the quit of a seat still playing when the other's run ended (17.4), which is
/// no forfeit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Why {
    ToppedOut = 0,
    Goal = 1,
    TimeUp = 2,
    Quit = 3,
    Stopped = 4,
}

impl Why {
    pub const fn from_index(i: u8) -> Option<Why> {
        match i {
            0 => Some(Why::ToppedOut),
            1 => Some(Why::Goal),
            2 => Some(Why::TimeUp),
            3 => Some(Why::Quit),
            4 => Some(Why::Stopped),
            _ => None,
        }
    }

    /// A run's end as said: a quit is `Stopped` when the seat stopped itself (17.4).
    pub const fn of(end: End, stopped: bool) -> Why {
        match end {
            End::ToppedOut => Why::ToppedOut,
            End::Goal => Why::Goal,
            End::TimeUp => Why::TimeUp,
            End::Quit if stopped => Why::Stopped,
            End::Quit => Why::Quit,
        }
    }
}

/// A seat's run ended: why, its game's digest, and when on its match clock (whole milliseconds on the wire).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndNote {
    pub why: Why,
    pub digest: u32,
    pub t: Micros,
}

/// A piece of a replay: `index` of `total`, from 0.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub index: u32,
    pub total: u32,
    pub bytes: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    Hello(Hello),
    Ready,
    /// The host starts the round: the match seed, the round, and the milliseconds it held the joiner's Ready
    /// before answering (for the joiner's clock, 17.3).
    Go {
        match_seed: u64,
        round: u16,
        held_ms: u32,
    },
    /// An attack sent; its time goes as whole milliseconds.
    Attack(Attack),
    Summary(Summary),
    End(EndNote),
    Chunk(Chunk),
    Rematch,
}

impl Message {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        match self {
            Message::Hello(h) => {
                out.extend_from_slice(&[TAG_HELLO, h.wire]);
                put_u16(&mut out, h.engine);
                out.extend_from_slice(&[h.mode, h.variant, h.format]);
                put_u32(&mut out, h.rules);
            }
            Message::Ready => out.push(TAG_READY),
            Message::Go { match_seed, round, held_ms } => {
                out.push(TAG_GO);
                put_u64(&mut out, *match_seed);
                put_varint(&mut out, *round as u64);
                put_varint(&mut out, *held_ms as u64);
            }
            Message::Attack(a) => {
                out.push(TAG_ATTACK);
                put_varint(&mut out, a.number as u64);
                out.push(a.rows);
                put_varint(&mut out, a.t / MS);
            }
            Message::Summary(s) => {
                out.extend_from_slice(&[TAG_SUMMARY, s.height]);
                put_varint(&mut out, s.waiting as u64);
                put_varint(&mut out, s.lines as u64);
                put_varint(&mut out, s.score);
            }
            Message::End(e) => {
                out.extend_from_slice(&[TAG_END, e.why as u8]);
                put_u32(&mut out, e.digest);
                put_varint(&mut out, e.t / MS);
            }
            Message::Chunk(c) => {
                out.push(TAG_CHUNK);
                put_varint(&mut out, c.index as u64);
                put_varint(&mut out, c.total as u64);
                out.extend_from_slice(&c.bytes);
            }
            Message::Rematch => out.push(TAG_REMATCH),
        }
        debug_assert!(out.len() <= MESSAGE_MAX);
        out
    }

    /// None for a wrong tag, a value out of range, a message cut short, bytes left over, or more than MESSAGE_MAX.
    pub fn decode(bytes: &[u8]) -> Option<Message> {
        if bytes.len() > MESSAGE_MAX {
            return None;
        }
        let mut r = Reader::new(bytes);
        let ms = |v: u64| v.checked_mul(MS);
        let m = match r.u8()? {
            TAG_HELLO => {
                let (wire, engine) = (r.u8()?, r.u16()?);
                let (mode, variant, format) = (r.u8()?, r.u8()?, r.u8()?);
                Message::Hello(Hello { wire, engine, mode, variant, format, rules: r.u32()? })
            }
            TAG_READY => Message::Ready,
            TAG_GO => Message::Go { match_seed: r.u64()?, round: r.varint16()?, held_ms: r.varint32()? },
            TAG_ATTACK => {
                let number = r.varint32()?;
                let rows = r.u8()?;
                if rows == 0 || rows as usize > ROWS {
                    return None;
                }
                Message::Attack(Attack { number, rows, t: ms(r.varint()?)? })
            }
            TAG_SUMMARY => {
                let height = r.u8()?;
                if height as usize > ROWS {
                    return None;
                }
                Message::Summary(Summary { height, waiting: r.varint32()?, lines: r.varint32()?, score: r.varint()? })
            }
            TAG_END => {
                let why = Why::from_index(r.u8()?)?;
                Message::End(EndNote { why, digest: r.u32()?, t: ms(r.varint()?)? })
            }
            TAG_CHUNK => {
                let (index, total) = (r.varint32()?, r.varint32()?);
                let bytes = r.rest();
                if total == 0 || total > CHUNKS_MAX || index >= total || bytes.len() > CHUNK_MAX {
                    return None;
                }
                Message::Chunk(Chunk { index, total, bytes: bytes.to_vec() })
            }
            TAG_REMATCH => Message::Rematch,
            _ => return None,
        };
        r.is_empty().then_some(m)
    }
}

/// A replay's bytes as chunks, in order: at least one, each at most CHUNK_MAX bytes. None past CHUNKS_MAX.
pub fn chunks(bytes: &[u8]) -> Option<Vec<Chunk>> {
    let total = bytes.len().div_ceil(CHUNK_MAX).max(1);
    if total > CHUNKS_MAX as usize {
        return None;
    }
    let total = total as u32;
    let mut out: Vec<Chunk> =
        bytes.chunks(CHUNK_MAX).enumerate().map(|(i, b)| Chunk { index: i as u32, total, bytes: b.to_vec() }).collect();
    if out.is_empty() {
        out.push(Chunk { index: 0, total, bytes: Vec::new() });
    }
    Some(out)
}

/// A replay coming back from its chunks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gather {
    bytes: Vec<u8>,
    next: u32,
    total: u32,
}

/// A chunk `Gather` cannot take: out of order, or of another total than the first's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutOfOrder;

impl Gather {
    pub fn new() -> Gather {
        Gather::default()
    }

    /// Takes the next chunk: the whole replay's bytes once the last is in, then it starts again.
    pub fn add(&mut self, c: &Chunk) -> Result<Option<Vec<u8>>, OutOfOrder> {
        if c.index != self.next || (self.next > 0 && c.total != self.total) || c.index >= c.total {
            return Err(OutOfOrder);
        }
        self.total = c.total;
        self.bytes.extend_from_slice(&c.bytes);
        self.next += 1;
        if self.next < self.total {
            return Ok(None);
        }
        let whole = core::mem::take(&mut self.bytes);
        *self = Gather::new();
        Ok(Some(whole))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;
    use game_core::Rng;

    fn samples() -> Vec<Message> {
        vec![
            Message::Hello(Hello::new(Format::Duel, 0, &DuelRules::default())),
            Message::Ready,
            Message::Go { match_seed: u64::MAX, round: 3, held_ms: 17 },
            Message::Attack(Attack { number: 12, rows: 4, t: 61_234 * MS }),
            Message::Summary(Summary { height: 17, waiting: 6, lines: 40, score: 123_456 }),
            Message::End(EndNote { why: Why::Stopped, digest: 0xdead_beef, t: 90_101 * MS }),
            Message::Chunk(Chunk { index: 2, total: 3, bytes: vec![7; CHUNK_MAX] }),
            Message::Chunk(Chunk { index: 0, total: 1, bytes: vec![] }),
            Message::Rematch,
        ]
    }

    #[test]
    fn every_message_round_trips_within_its_limit() {
        for m in samples() {
            let b = m.encode();
            assert!(b.len() <= MESSAGE_MAX, "{m:?}");
            assert_eq!(Message::decode(&b), Some(m.clone()));
            // (cut short anywhere, or with a byte more, it is refused)
            for cut in 0..b.len() {
                if let Some(d) = Message::decode(&b[..cut]) {
                    // (a chunk cut short is still a chunk, of fewer bytes)
                    assert!(matches!(d, Message::Chunk(_)), "{m:?} cut at {cut}");
                }
            }
            let mut more = b.clone();
            more.push(0);
            if !matches!(m, Message::Chunk(_)) {
                assert_eq!(Message::decode(&more), None, "{m:?}");
            }
        }
    }

    #[test]
    fn values_out_of_range_are_refused() {
        let attack = |rows| Message::Attack(Attack { number: 0, rows, t: 0 }).encode();
        assert_eq!(Message::decode(&attack(0)), None);
        assert_eq!(Message::decode(&attack(ROWS as u8 + 1)), None);
        let mut end = Message::End(EndNote { why: Why::Goal, digest: 1, t: 0 }).encode();
        end[1] = 5;
        assert_eq!(Message::decode(&end), None);
        for (index, total) in [(1, 1), (0, 0), (0, CHUNKS_MAX + 1)] {
            let c = Message::Chunk(Chunk { index, total, bytes: vec![] }).encode();
            assert_eq!(Message::decode(&c), None, "{index} of {total}");
        }
        let mut big = Message::Chunk(Chunk { index: 0, total: 1, bytes: vec![1; CHUNK_MAX] }).encode();
        big.push(1);
        assert_eq!(Message::decode(&big), None);
        assert_eq!(Message::decode(&[0]), None);
        assert_eq!(Message::decode(&[9]), None);
        assert_eq!(Message::decode(&[]), None);
        let go = |round: &[u8]| {
            let mut b = vec![TAG_GO];
            put_u64(&mut b, 1);
            b.extend_from_slice(round);
            b.push(0);
            Message::decode(&b)
        };
        assert_eq!(go(&[0x84, 0x80, 0x01]), Some(Message::Go { match_seed: 1, round: 16_388, held_ms: 0 }));
        assert_eq!(go(&[0x84, 0x80, 0x04]), None, "a round past u16");
    }

    #[test]
    fn random_and_damaged_bytes_never_panic() {
        let mut rng = Rng::new(0x5eed, 9);
        let valid: Vec<Vec<u8>> = samples().iter().map(Message::encode).collect();
        let mut decoded = 0;
        for i in 0..40_000u32 {
            let bytes: Vec<u8> = if i % 2 == 0 {
                let n = rng.below(MESSAGE_MAX as u32 + 64) as usize;
                let n = if i % 4 == 0 { n % 24 } else { n };
                (0..n).map(|_| rng.next_u32() as u8).collect()
            } else {
                let mut b = valid[rng.below(valid.len() as u32) as usize].clone();
                for _ in 0..1 + rng.below(3) {
                    match rng.below(3) {
                        0 if !b.is_empty() => {
                            let at = rng.below(b.len() as u32) as usize;
                            b[at] ^= 1 << rng.below(8);
                        }
                        1 => b.truncate(rng.below(b.len() as u32 + 1) as usize),
                        _ => b.push(rng.next_u32() as u8),
                    }
                }
                b
            };
            if let Some(m) = Message::decode(&bytes) {
                decoded += 1;
                assert!(m.encode().len() <= MESSAGE_MAX);
            }
        }
        assert!(decoded > 1_000, "the damage left some messages whole: {decoded}");
    }

    #[test]
    fn hellos_agree_or_say_why_not() {
        let r = DuelRules::default();
        let a = Hello::new(Format::Duel, 0, &r);
        assert_eq!(a.agree(&a), Ok(()));
        assert_eq!(a.format(), Some(Format::Duel));
        assert_eq!(a.agree(&Hello { engine: 6, ..a }), Err(Refusal::Engine));
        assert_eq!(a.agree(&Hello { wire: 2, ..a }), Err(Refusal::Engine));
        assert_eq!(a.agree(&Hello::new(Format::LastStanding, 0, &r)), Err(Refusal::Rules));
        assert_eq!(a.agree(&Hello::new(Format::Duel, 0, &DuelRules { cap: 6, ..r })), Err(Refusal::Rules));
        let race = Hello::new(Format::Race, 1, &r);
        assert_eq!(race.agree(&Hello::new(Format::Race, 2, &r)), Err(Refusal::Rules));
        assert_ne!(race.rules, Hello::new(Format::Race, 2, &r).rules, "the variant is in the hash");
        // (the Duel's variant is Tierra's default whatever is asked: the same Hello)
        assert_eq!(a, Hello::new(Format::Duel, 2, &r));
        // A Hello of a newer build still reads, and is refused.
        let newer = Hello { wire: 9, format: 200, mode: 99, ..a };
        let back = Message::decode(&Message::Hello(newer).encode());
        assert_eq!(back, Some(Message::Hello(newer)));
        assert_eq!(a.agree(&newer), Err(Refusal::Engine));
    }

    #[test]
    fn a_replay_goes_in_chunks_and_comes_back_whole_and_in_order() {
        let bytes: Vec<u8> = (0..2_345u32).map(|i| (i * 7) as u8).collect();
        let cs = chunks(&bytes).unwrap();
        assert_eq!(cs.len(), 3);
        assert!(cs.iter().all(|c| c.total == 3 && c.bytes.len() <= CHUNK_MAX));
        let mut g = Gather::new();
        assert_eq!(g.add(&cs[1]), Err(OutOfOrder));
        assert_eq!(g.add(&cs[0]), Ok(None));
        assert_eq!(g.add(&Chunk { total: 4, ..cs[1].clone() }), Err(OutOfOrder));
        assert_eq!(g.add(&cs[0]), Err(OutOfOrder), "a chunk twice");
        assert_eq!(g.add(&cs[1]), Ok(None));
        assert_eq!(g.add(&cs[2]), Ok(Some(bytes.clone())));
        // (then it starts again)
        let one = chunks(&[]).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!(g.add(&one[0]), Ok(Some(vec![])));
        assert_eq!(chunks(&vec![0; CHUNK_MAX * CHUNKS_MAX as usize + 1]), None);
    }
}
