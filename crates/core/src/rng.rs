//! Deterministic random numbers for the simulation.

use serde::{Deserialize, Serialize};

/// xoshiro256** seeded through splitmix64.
///
/// Implemented here rather than taken from a crate: the algorithm must never
/// change, or recorded replays stop reproducing.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rng {
    s: [u64; 4],
}

impl Rng {
    /// Creates a generator from a seed.
    pub fn new(seed: u64) -> Rng {
        let mut sm = seed;
        let mut splitmix = || {
            sm = sm.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut z = sm;
            z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            z ^ (z >> 31)
        };
        Rng {
            s: [splitmix(), splitmix(), splitmix(), splitmix()],
        }
    }

    /// Returns the next 64 random bits.
    pub fn next_u64(&mut self) -> u64 {
        let s = &mut self.s;
        let result = s[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = s[1] << 17;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= t;
        s[3] = s[3].rotate_left(45);
        result
    }

    /// Returns the next 32 random bits.
    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// Returns a uniformly distributed number in `0..n`.
    ///
    /// # Panics
    /// If `n` is zero.
    pub fn below(&mut self, n: u32) -> u32 {
        assert!(n != 0, "Rng::below(0) has no valid result");
        // Lemire's multiply-and-reject: unbiased without division in the common case.
        let threshold = n.wrapping_neg() % n;
        loop {
            let m = u64::from(self.next_u32()) * u64::from(n);
            if (m as u32) >= threshold {
                return (m >> 32) as u32;
            }
        }
    }

    /// The internal state, for checksums.
    pub fn state(&self) -> [u64; 4] {
        self.s
    }

    /// Restores a generator from its [`Rng::state`]; `None` for all zeros,
    /// which xoshiro256** never reaches.
    pub fn from_state(state: [u64; 4]) -> Option<Rng> {
        (state != [0; 4]).then_some(Rng { s: state })
    }
}

#[cfg(test)]
mod tests {
    use super::Rng;

    #[test]
    fn state_round_trips_and_zero_is_refused() {
        let mut a = Rng::new(7);
        a.next_u64();
        let mut b = Rng::from_state(a.state()).unwrap();
        assert_eq!(a.next_u64(), b.next_u64());
        assert!(Rng::from_state([0; 4]).is_none());
    }

    #[test]
    fn matches_reference_implementation() {
        // From the reference C code of splitmix64 and xoshiro256**.
        let mut rng = Rng::new(0);
        let expected = [
            0x99ec5f36cb75f2b4,
            0xbf6e1f784956452a,
            0x1a5f849d4933e6e0,
            0x6aa594f1262d2d2c,
            0xbba5ad4a1f842e59,
        ];
        for e in expected {
            assert_eq!(rng.next_u64(), e);
        }
    }

    #[test]
    fn same_seed_same_sequence() {
        let mut a = Rng::new(42);
        let mut b = Rng::new(42);
        for _ in 0..1000 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn different_seeds_differ() {
        let mut a = Rng::new(1);
        let mut b = Rng::new(2);
        assert!((0..10).any(|_| a.next_u64() != b.next_u64()));
    }

    #[test]
    fn next_u32_is_upper_half() {
        let mut a = Rng::new(7);
        let mut b = Rng::new(7);
        assert_eq!(u64::from(a.next_u32()), b.next_u64() >> 32);
    }

    #[test]
    fn below_one_is_always_zero() {
        let mut rng = Rng::new(3);
        assert!((0..1000).all(|_| rng.below(1) == 0));
    }

    #[test]
    #[should_panic(expected = "below(0)")]
    fn below_zero_panics() {
        Rng::new(3).below(0);
    }

    #[test]
    fn below_is_uniform() {
        let mut rng = Rng::new(5);
        let mut counts = [0u32; 6];
        for _ in 0..60_000 {
            counts[rng.below(6) as usize] += 1;
        }
        for c in counts {
            assert!((9_000..=11_000).contains(&c), "{counts:?}");
        }
    }

    #[test]
    fn below_max_stays_in_range() {
        let mut rng = Rng::new(9);
        assert!((0..1000).all(|_| rng.below(u32::MAX) < u32::MAX));
    }
}
