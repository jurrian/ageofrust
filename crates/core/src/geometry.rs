//! World coordinates, following openage's `phys2` and `tile` systems.
//!
//! Axes point north-east (NE) and south-east (SE) in tiles; the origin is the
//! west corner of tile (0, 0), whose centre is at (0.5, 0.5).

use std::ops::{Add, Sub};

use serde::{Deserialize, Serialize};

use crate::{Fixed, Hasher, StateHash};

/// A position or offset in the world, in tiles.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Phys2 {
    /// North-east component.
    pub ne: Fixed,
    /// South-east component.
    pub se: Fixed,
}

/// Integer tile coordinates.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub struct Tile {
    /// North-east component.
    pub ne: i32,
    /// South-east component.
    pub se: i32,
}

impl Phys2 {
    /// Creates a vector.
    pub const fn new(ne: Fixed, se: Fixed) -> Phys2 {
        Phys2 { ne, se }
    }

    /// Multiplies both components by `f`.
    pub fn scale(self, f: Fixed) -> Phys2 {
        Phys2::new(self.ne * f, self.se * f)
    }

    /// Euclidean length, rounded down.
    pub fn length(self) -> Fixed {
        (self.ne * self.ne + self.se * self.se).sqrt()
    }

    /// The tile containing this position.
    pub fn tile(self) -> Tile {
        let floor = |v: Fixed| {
            i32::try_from(v.raw() >> Fixed::FRAC_BITS).expect("tile coordinate out of range")
        };
        Tile::new(floor(self.ne), floor(self.se))
    }
}

impl Tile {
    /// Creates tile coordinates.
    pub const fn new(ne: i32, se: i32) -> Tile {
        Tile { ne, se }
    }

    /// The centre of the tile.
    pub fn center(self) -> Phys2 {
        let half = Fixed::from_ratio(1, 2);
        Phys2::new(
            Fixed::from_int(self.ne) + half,
            Fixed::from_int(self.se) + half,
        )
    }
}

impl Add for Phys2 {
    type Output = Phys2;

    fn add(self, rhs: Phys2) -> Phys2 {
        Phys2::new(self.ne + rhs.ne, self.se + rhs.se)
    }
}

impl Sub for Phys2 {
    type Output = Phys2;

    fn sub(self, rhs: Phys2) -> Phys2 {
        Phys2::new(self.ne - rhs.ne, self.se - rhs.se)
    }
}

impl StateHash for Phys2 {
    fn hash_state(&self, h: &mut Hasher) {
        self.ne.hash_state(h);
        self.se.hash_state(h);
    }
}

impl StateHash for Tile {
    fn hash_state(&self, h: &mut Hasher) {
        self.ne.hash_state(h);
        self.se.hash_state(h);
    }
}

#[cfg(test)]
mod tests {
    use super::{Phys2, Tile};
    use crate::Fixed;

    fn p(ne: (i64, i64), se: (i64, i64)) -> Phys2 {
        Phys2::new(Fixed::from_ratio(ne.0, ne.1), Fixed::from_ratio(se.0, se.1))
    }

    #[test]
    fn length_of_3_4_is_5() {
        assert_eq!(p((3, 1), (4, 1)).length(), Fixed::from_int(5));
    }

    #[test]
    fn add_sub_scale() {
        let a = p((1, 1), (2, 1));
        let b = p((1, 2), (-1, 1));
        assert_eq!(a + b, p((3, 2), (1, 1)));
        assert_eq!(a - b, p((1, 2), (3, 1)));
        assert_eq!(a.scale(Fixed::from_ratio(1, 2)), p((1, 2), (1, 1)));
    }

    #[test]
    fn tile_rounds_down() {
        assert_eq!(p((3, 2), (-1, 2)).tile(), Tile::new(1, -1));
        assert_eq!(p((2, 1), (0, 1)).tile(), Tile::new(2, 0));
    }

    #[test]
    fn tile_center() {
        assert_eq!(Tile::new(2, 3).center(), p((5, 2), (7, 2)));
    }
}
