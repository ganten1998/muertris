//! The pieces to come.

use crate::game::PREVIEW_MAX;
use crate::piece::Piece;
use crate::rng::{streams, Rng};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum Randomizer {
    #[default]
    Bag7 = 0,
    Bag14 = 1,
    History = 2,
}

/// Room for the previews and one whole 14-bag behind them.
const AHEAD_MAX: usize = PREVIEW_MAX + 14;

/// The pieces to come, generated far enough ahead for every preview.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Queue {
    randomizer: Randomizer,
    rng: Rng,
    ahead: [Piece; AHEAD_MAX],
    len: usize,
}

impl Queue {
    pub fn new(randomizer: Randomizer, seed: u64) -> Queue {
        let mut q = Queue { randomizer, rng: Rng::new(seed, streams::PIECES), ahead: [Piece::I; AHEAD_MAX], len: 0 };
        q.fill();
        q
    }

    /// The i-th piece to come (0 = the next), for i < PREVIEW_MAX.
    pub fn peek(&self, i: usize) -> Piece {
        self.ahead[i.min(PREVIEW_MAX - 1)]
    }

    pub fn take(&mut self) -> Piece {
        let p = self.ahead[0];
        self.ahead.copy_within(1..self.len, 0);
        self.len -= 1;
        self.fill();
        p
    }

    pub fn randomizer(&self) -> Randomizer {
        self.randomizer
    }

    /// Tops the pieces ahead up to at least PREVIEW_MAX, a whole bag at a time.
    fn fill(&mut self) {
        while self.len < PREVIEW_MAX {
            // Placeholder (lane L1): the classic randomizer with history is drawn as a 7-bag until L1 writes it.
            let copies = if self.randomizer == Randomizer::Bag14 { 2 } else { 1 };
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
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_7_of_a_bag_holds_every_piece() {
        let mut q = Queue::new(Randomizer::Bag7, 1234);
        for _ in 0..20 {
            let mut seen = [false; 7];
            for _ in 0..7 {
                seen[q.take().index()] = true;
            }
            assert!(seen.iter().all(|&s| s));
        }
    }
}
