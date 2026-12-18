//! The pieces to come.

use crate::game::PREVIEW_MAX;
use crate::piece::Piece;
use crate::rng::{streams, Rng};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Randomizer {
    /// Every piece once in each 7, in a shuffled order.
    #[default]
    Bag7 = 0,
    /// Every piece twice in each 14.
    Bag14 = 1,
    /// Classic random draws that avoid the last four pieces: up to six rolls each.
    History = 2,
}

impl Randomizer {
    pub(crate) const fn from_index(i: u8) -> Option<Randomizer> {
        match i {
            0 => Some(Randomizer::Bag7),
            1 => Some(Randomizer::Bag14),
            2 => Some(Randomizer::History),
            _ => None,
        }
    }
}

/// Room for the previews and one whole 14-bag behind them.
const AHEAD_MAX: usize = PREVIEW_MAX + 14;

/// How many recent pieces the history randomizer avoids, and how often it rolls before it gives in.
const HISTORY: usize = 4;
const ROLLS: u32 = 6;

/// The history before the first piece. S and Z there make them unlikely early, and the first piece itself is
/// drawn from I, T, J and L only, so a game never opens on a piece that leaves an overhang.
const HISTORY_START: [Piece; HISTORY] = [Piece::Z, Piece::S, Piece::Z, Piece::S];
const FIRST_PIECES: [Piece; 4] = [Piece::I, Piece::T, Piece::J, Piece::L];

/// The bytes `encode` writes.
pub(crate) const QUEUE_BYTES: usize = 1 + 16 + 1 + AHEAD_MAX + HISTORY + 1;

/// The pieces to come, generated far enough ahead for every preview.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Queue {
    randomizer: Randomizer,
    rng: Rng,
    ahead: [Piece; AHEAD_MAX],
    len: usize,
    /// The history randomizer's last pieces, oldest first.
    history: [Piece; HISTORY],
    /// Whether the history randomizer has drawn its first piece.
    dealt: bool,
}

impl Queue {
    pub fn new(randomizer: Randomizer, seed: u64) -> Queue {
        let mut q = Queue {
            randomizer,
            rng: Rng::new(seed, streams::PIECES),
            ahead: [Piece::I; AHEAD_MAX],
            len: 0,
            history: HISTORY_START,
            dealt: false,
        };
        q.fill();
        q
    }

    /// The i-th piece to come (0 = the next), for i < PREVIEW_MAX.
    pub fn peek(&self, i: usize) -> Piece {
        self.ahead[i.min(PREVIEW_MAX - 1)]
    }

    /// Puts `p` in the place of the i-th piece to come, for i < PREVIEW_MAX (`Game::put_next`).
    pub fn put(&mut self, i: usize, p: Piece) {
        if i < PREVIEW_MAX.min(self.len) {
            self.ahead[i] = p;
        }
    }

    pub fn take(&mut self) -> Piece {
        let p = self.ahead[0];
        self.ahead.copy_within(1..self.len, 0);
        self.len -= 1;
        // (the place left behind is cleared, so equal queues are equal byte for byte)
        self.ahead[self.len] = Piece::I;
        self.fill();
        p
    }

    pub fn randomizer(&self) -> Randomizer {
        self.randomizer
    }

    /// Tops the pieces ahead up to at least PREVIEW_MAX: a whole bag at a time, or one piece at a time.
    fn fill(&mut self) {
        while self.len < PREVIEW_MAX {
            match self.randomizer {
                Randomizer::Bag7 => self.deal_bag(1),
                Randomizer::Bag14 => self.deal_bag(2),
                Randomizer::History => {
                    let p = self.draw_with_history();
                    self.ahead[self.len] = p;
                    self.len += 1;
                }
            }
        }
    }

    /// Shuffles `copies` of every piece and puts them behind the pieces already dealt.
    fn deal_bag(&mut self, copies: usize) {
        let mut bag = [Piece::I; 14];
        let n = 7 * copies;
        for (k, slot) in bag.iter_mut().take(n).enumerate() {
            *slot = Piece::ALL[k % 7];
        }
        // (Fisher-Yates, from the last place down)
        let mut i = n;
        while i > 1 {
            let j = self.rng.below(i as u32) as usize;
            bag.swap(i - 1, j);
            i -= 1;
        }
        self.ahead[self.len..self.len + n].copy_from_slice(&bag[..n]);
        self.len += n;
    }

    /// One draw of the classic randomizer: roll up to ROLLS times for a piece outside the history, and take the
    /// last roll if every one was in it. A repeat stays possible, only rare.
    fn draw_with_history(&mut self) -> Piece {
        let p = if self.dealt {
            let mut p = Piece::I;
            for _ in 0..ROLLS {
                p = Piece::ALL[self.rng.below(7) as usize];
                if !self.history.contains(&p) {
                    break;
                }
            }
            p
        } else {
            self.dealt = true;
            FIRST_PIECES[self.rng.below(FIRST_PIECES.len() as u32) as usize]
        };
        self.history.rotate_left(1);
        self.history[HISTORY - 1] = p;
        p
    }

    /// Writes the queue as QUEUE_BYTES bytes.
    pub(crate) fn encode(&self, out: &mut [u8; QUEUE_BYTES]) {
        let (state, inc) = self.rng.to_parts();
        out[0] = self.randomizer as u8;
        out[1..9].copy_from_slice(&state.to_le_bytes());
        out[9..17].copy_from_slice(&inc.to_le_bytes());
        out[17] = self.len as u8;
        for (o, p) in out[18..18 + AHEAD_MAX].iter_mut().zip(self.ahead) {
            *o = p as u8;
        }
        for (o, p) in out[18 + AHEAD_MAX..18 + AHEAD_MAX + HISTORY].iter_mut().zip(self.history) {
            *o = p as u8;
        }
        out[QUEUE_BYTES - 1] = self.dealt as u8;
    }

    /// Reads what `encode` wrote; None for any value out of range.
    pub(crate) fn decode(b: &[u8; QUEUE_BYTES]) -> Option<Queue> {
        let randomizer = Randomizer::from_index(b[0])?;
        let state = u64::from_le_bytes(b[1..9].try_into().ok()?);
        let inc = u64::from_le_bytes(b[9..17].try_into().ok()?);
        // (every stream's increment is odd)
        if inc & 1 == 0 {
            return None;
        }
        let len = b[17] as usize;
        if !(PREVIEW_MAX..=AHEAD_MAX).contains(&len) {
            return None;
        }
        let mut ahead = [Piece::I; AHEAD_MAX];
        for (slot, &v) in ahead.iter_mut().zip(&b[18..18 + AHEAD_MAX]) {
            *slot = Piece::from_index(v)?;
        }
        if ahead[len..].iter().any(|&p| p != Piece::I) {
            return None;
        }
        let mut history = [Piece::I; HISTORY];
        for (slot, &v) in history.iter_mut().zip(&b[18 + AHEAD_MAX..18 + AHEAD_MAX + HISTORY]) {
            *slot = Piece::from_index(v)?;
        }
        let dealt = match b[QUEUE_BYTES - 1] {
            0 => false,
            1 => true,
            _ => return None,
        };
        Some(Queue { randomizer, rng: Rng::from_parts(state, inc), ahead, len, history, dealt })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_7_of_a_bag_holds_every_piece() {
        for seed in 0..50 {
            let mut q = Queue::new(Randomizer::Bag7, seed);
            for _ in 0..40 {
                let mut seen = [0u8; 7];
                for _ in 0..7 {
                    seen[q.take().index()] += 1;
                }
                assert_eq!(seen, [1; 7]);
            }
        }
    }

    #[test]
    fn each_14_of_a_double_bag_holds_every_piece_twice() {
        for seed in 0..50 {
            let mut q = Queue::new(Randomizer::Bag14, seed);
            for _ in 0..20 {
                let mut seen = [0u8; 7];
                for _ in 0..14 {
                    seen[q.take().index()] += 1;
                }
                assert_eq!(seen, [2; 7]);
            }
        }
    }

    #[test]
    fn peek_shows_what_take_gives() {
        for r in [Randomizer::Bag7, Randomizer::Bag14, Randomizer::History] {
            let mut q = Queue::new(r, 99);
            for _ in 0..200 {
                let ahead: [Piece; PREVIEW_MAX] = core::array::from_fn(|i| q.peek(i));
                for want in ahead {
                    assert_eq!(q.take(), want);
                }
            }
        }
    }

    #[test]
    fn the_history_randomizer_never_opens_on_s_z_or_o() {
        for seed in 0..2_000 {
            let q = Queue::new(Randomizer::History, seed);
            assert!(FIRST_PIECES.contains(&q.peek(0)), "seed {seed}: {:?}", q.peek(0));
        }
    }

    #[test]
    fn the_history_randomizer_seldom_repeats() {
        // Six rolls against a history of four leave a repeat of the last piece about once in a hundred draws
        // ((4/7)^6 / 4 at most); a plain random draw would repeat once in seven.
        let mut q = Queue::new(Randomizer::History, 2026);
        let mut last = q.take();
        let mut repeats = 0;
        let mut seen = [0u32; 7];
        for _ in 0..10_000 {
            let p = q.take();
            seen[p.index()] += 1;
            if p == last {
                repeats += 1;
            }
            last = p;
        }
        assert!(repeats < 200, "{repeats} repeats in 10,000");
        // (and every piece still comes about as often as the others)
        for n in seen {
            assert!((1_100..=1_800).contains(&n), "{seen:?}");
        }
    }

    #[test]
    fn the_history_randomizer_avoids_the_last_four() {
        let mut q = Queue::new(Randomizer::History, 7);
        let mut recent: [Option<Piece>; 4] = [None; 4];
        let mut inside = 0;
        for _ in 0..10_000 {
            let p = q.take();
            if recent.contains(&Some(p)) {
                inside += 1;
            }
            recent.rotate_left(1);
            recent[3] = Some(p);
        }
        // (a piece from the history only comes when six rolls all fell in it: about 3.5% of draws)
        assert!(inside < 600, "{inside} of 10,000 from the history");
    }

    #[test]
    fn encode_and_decode_agree() {
        for r in [Randomizer::Bag7, Randomizer::Bag14, Randomizer::History] {
            let mut q = Queue::new(r, 5);
            for _ in 0..37 {
                let mut b = [0u8; QUEUE_BYTES];
                q.encode(&mut b);
                assert_eq!(Queue::decode(&b).as_ref(), Some(&q));
                q.take();
            }
        }
        let mut b = [0u8; QUEUE_BYTES];
        Queue::new(Randomizer::Bag7, 5).encode(&mut b);
        let mut bad = b;
        bad[0] = 3;
        assert!(Queue::decode(&bad).is_none());
        let mut bad = b;
        bad[17] = AHEAD_MAX as u8 + 1;
        assert!(Queue::decode(&bad).is_none());
        let mut bad = b;
        bad[18] = 7;
        assert!(Queue::decode(&bad).is_none());
        let mut bad = b;
        bad[9] &= !1;
        assert!(Queue::decode(&bad).is_none());
    }
}
