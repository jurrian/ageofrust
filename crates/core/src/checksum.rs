//! Platform-independent checksums of simulation state, for desync detection.

use serde::{Deserialize, Serialize};

use crate::{Fixed, Rng};

/// A 64-bit checksum of simulation state.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Checksum(pub u64);

/// FNV-1a 64-bit hasher over explicitly written bytes and words.
///
/// Integers are mixed in as one 64-bit word each rather than byte by byte,
/// eight times fewer steps over the whole game state every tick. Words do
/// not depend on the platform's byte order.
///
/// Not `std::hash::Hasher`: std hashing writes `usize` lengths and native
/// byte orders and may change between Rust versions.
#[derive(Clone, Debug)]
pub struct Hasher {
    state: u64,
}

impl Hasher {
    /// Creates an empty hasher.
    pub fn new() -> Hasher {
        Hasher {
            state: 0xcbf2_9ce4_8422_2325,
        }
    }

    /// Adds bytes to the checksum.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.state ^= u64::from(b);
            self.state = self.state.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }

    /// Adds a 64-bit word to the checksum in one step.
    pub fn write_word(&mut self, word: u64) {
        self.state = (self.state ^ word).wrapping_mul(0x0000_0100_0000_01b3);
        self.state ^= self.state >> 29;
    }

    /// Returns the checksum of everything written so far.
    pub fn finish(&self) -> Checksum {
        Checksum(self.state)
    }
}

impl Default for Hasher {
    fn default() -> Hasher {
        Hasher::new()
    }
}

/// State that contributes to a checksum, written in a platform-independent byte order.
pub trait StateHash {
    /// Writes this value into the hasher.
    fn hash_state(&self, h: &mut Hasher);
}

macro_rules! impl_int {
    ($($t:ty),*) => {$(
        impl StateHash for $t {
            fn hash_state(&self, h: &mut Hasher) {
                // Signed values extend their sign, the same everywhere.
                h.write_word(i64::from(*self) as u64);
            }
        }
    )*};
}

impl_int!(u8, u16, u32, i32, i64);

impl StateHash for u64 {
    fn hash_state(&self, h: &mut Hasher) {
        h.write_word(*self);
    }
}

impl StateHash for bool {
    fn hash_state(&self, h: &mut Hasher) {
        u8::from(*self).hash_state(h);
    }
}

impl StateHash for Fixed {
    fn hash_state(&self, h: &mut Hasher) {
        self.raw().hash_state(h);
    }
}

impl StateHash for Rng {
    fn hash_state(&self, h: &mut Hasher) {
        for word in self.state() {
            word.hash_state(h);
        }
    }
}

impl<T: StateHash> StateHash for [T] {
    fn hash_state(&self, h: &mut Hasher) {
        (self.len() as u64).hash_state(h);
        for item in self {
            item.hash_state(h);
        }
    }
}

impl<T: StateHash> StateHash for Vec<T> {
    fn hash_state(&self, h: &mut Hasher) {
        self.as_slice().hash_state(h);
    }
}

impl<A: StateHash, B: StateHash> StateHash for (A, B) {
    fn hash_state(&self, h: &mut Hasher) {
        self.0.hash_state(h);
        self.1.hash_state(h);
    }
}

impl<T: StateHash> StateHash for Option<T> {
    fn hash_state(&self, h: &mut Hasher) {
        match self {
            None => 0u8.hash_state(h),
            Some(v) => {
                1u8.hash_state(h);
                v.hash_state(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Checksum, Hasher, StateHash};
    use crate::{Fixed, Rng};

    fn checksum_of<T: StateHash + ?Sized>(v: &T) -> Checksum {
        let mut h = Hasher::new();
        v.hash_state(&mut h);
        h.finish()
    }

    #[test]
    fn fnv1a_reference_values() {
        assert_eq!(Hasher::new().finish(), Checksum(0xcbf2_9ce4_8422_2325));
        let mut h = Hasher::new();
        h.write_bytes(b"a");
        assert_eq!(h.finish(), Checksum(0xaf63_dc4c_8601_ec8c));
    }

    #[test]
    fn integers_are_mixed_in_as_whole_words() {
        let mut h = Hasher::new();
        h.write_word(1);
        assert_eq!(checksum_of(&1u32), h.finish());
        assert_eq!(checksum_of(&-1i64), checksum_of(&u64::MAX));
        assert_eq!(
            checksum_of(&-1i32),
            checksum_of(&u64::MAX),
            "signed values extend their sign"
        );
        let mut reference = Hasher::new();
        reference.write_word(0x0123_4567_89ab_cdef);
        assert_eq!(
            reference.finish(),
            Checksum(0x2c83_63b1_657b_dcbe),
            "fixed on every platform"
        );
    }

    #[test]
    fn vec_includes_length() {
        let mut split = Hasher::new();
        vec![1u32].hash_state(&mut split);
        2u32.hash_state(&mut split);
        assert_ne!(checksum_of(&vec![1u32, 2]), split.finish());
    }

    #[test]
    fn tuples_hash_both_parts_in_order() {
        assert_eq!(checksum_of(&(1u8, 2u32)), {
            let mut h = Hasher::new();
            1u8.hash_state(&mut h);
            2u32.hash_state(&mut h);
            h.finish()
        });
        assert_ne!(checksum_of(&(1u8, 2u8)), checksum_of(&(2u8, 1u8)));
    }

    #[test]
    fn option_tags_differ() {
        assert_ne!(checksum_of(&Some(0u8)), checksum_of(&None::<u8>));
    }

    #[test]
    fn bool_and_fixed() {
        assert_ne!(checksum_of(&true), checksum_of(&false));
        assert_eq!(checksum_of(&Fixed::ONE), checksum_of(&65536i64));
    }

    #[test]
    fn rng_state_is_hashed() {
        let mut a = Rng::new(1);
        let b = Rng::new(1);
        assert_eq!(checksum_of(&a), checksum_of(&b));
        a.next_u64();
        assert_ne!(checksum_of(&a), checksum_of(&b));
    }
}
