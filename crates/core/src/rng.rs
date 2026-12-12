//! The game's only source of chance.

const MULTIPLIER: u64 = 6_364_136_223_846_793_005;

/// PCG32 (XSH-RR): 64-bit state, a stream per use. The game's only source of chance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Rng {
    state: u64,
    inc: u64,
}

impl Rng {
    pub const fn new(seed: u64, stream: u64) -> Rng {
        // (the reference seeding: one step from zero, the seed added, one more step)
        let inc = (stream << 1) | 1;
        let state = 0u64.wrapping_mul(MULTIPLIER).wrapping_add(inc);
        let state = state.wrapping_add(seed);
        let state = state.wrapping_mul(MULTIPLIER).wrapping_add(inc);
        Rng { state, inc }
    }

    pub fn next_u32(&mut self) -> u32 {
        let old = self.state;
        self.state = old.wrapping_mul(MULTIPLIER).wrapping_add(self.inc);
        let xorshifted = (((old >> 18) ^ old) >> 27) as u32;
        let rot = (old >> 59) as u32;
        xorshifted.rotate_right(rot)
    }

    /// Uniform in 0..n for n >= 1, without bias (rejection).
    pub fn below(&mut self, n: u32) -> u32 {
        if n <= 1 {
            return 0;
        }
        let threshold = n.wrapping_neg() % n;
        loop {
            let r = self.next_u32();
            if r >= threshold {
                return r % n;
            }
        }
    }

    pub const fn to_parts(self) -> (u64, u64) {
        (self.state, self.inc)
    }

    pub const fn from_parts(state: u64, inc: u64) -> Rng {
        Rng { state, inc }
    }
}

/// The streams: pieces, garbage holes, a mode's own chance.
pub mod streams {
    pub const PIECES: u64 = 1;
    pub const GARBAGE: u64 = 2;
    pub const MODE: u64 = 3;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_outputs() {
        let mut r = Rng::new(42, 54);
        let want = [0xa15c02b7, 0x7b47f409, 0xba1d3330, 0x83d2f293, 0xbfa4784b, 0xcbed606e];
        for w in want {
            assert_eq!(r.next_u32(), w);
        }
    }

    #[test]
    fn below_stays_below() {
        let mut r = Rng::new(7, streams::PIECES);
        for n in 1..50 {
            assert!(r.below(n) < n);
        }
        let (s, i) = r.to_parts();
        assert_eq!(Rng::from_parts(s, i), r);
    }
}
