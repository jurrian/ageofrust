//! Units by area, so a look for units near a point checks only those.

use oar_core::{Fixed, Tile};

/// The side of a bucket's square, in tiles.
const CELL: i32 = 8;

/// The indices of units, kept by the square of the map they stand in.
#[derive(Clone, Debug, Default)]
pub(crate) struct Buckets {
    columns: i32,
    rows: i32,
    cells: Vec<Vec<u32>>,
    /// Each unit's bucket, by unit index.
    cell_of: Vec<u32>,
    /// How far, in tiles, a unit's edge or footprint reaches past its tile.
    pub(crate) extent: i32,
}

impl Buckets {
    /// Buckets for a `width` by `height` map holding units at `tiles`, in
    /// unit order.
    pub(crate) fn new(
        width: u16,
        height: u16,
        extent: i32,
        tiles: impl Iterator<Item = Tile>,
    ) -> Buckets {
        let columns = (i32::from(width) + CELL - 1) / CELL;
        let rows = (i32::from(height) + CELL - 1) / CELL;
        let mut buckets = Buckets {
            columns,
            rows,
            cells: vec![Vec::new(); usize::try_from(columns * rows).expect("positive")],
            cell_of: Vec::new(),
            extent,
        };
        for (i, t) in tiles.enumerate() {
            let cell = buckets.cell(t);
            buckets.cells[cell as usize].push(u32::try_from(i).expect("unit index fits u32"));
            buckets.cell_of.push(cell);
        }
        buckets
    }

    fn column_row(&self, t: Tile) -> (i32, i32) {
        (
            (t.ne.div_euclid(CELL)).clamp(0, self.columns - 1),
            (t.se.div_euclid(CELL)).clamp(0, self.rows - 1),
        )
    }

    fn cell(&self, t: Tile) -> u32 {
        let (c, r) = self.column_row(t);
        u32::try_from(r * self.columns + c).expect("in range")
    }

    /// Unit `i` now stands on `t`.
    pub(crate) fn moved(&mut self, i: usize, t: Tile) {
        let Some(&old) = self.cell_of.get(i) else {
            return;
        };
        let new = self.cell(t);
        if new != old {
            let index = u32::try_from(i).expect("unit index fits u32");
            self.cells[old as usize].retain(|&j| j != index);
            self.cells[new as usize].push(index);
            self.cell_of[i] = new;
        }
    }

    /// Whether the buckets hold every unit, by index.
    pub(crate) fn hold(&self, units: usize) -> bool {
        self.cell_of.len() == units
    }

    /// The indices of the units whose tile is within `reach` tiles of `t`
    /// along both axes, and perhaps a few more.
    pub(crate) fn near(&self, t: Tile, reach: i32) -> impl Iterator<Item = usize> + '_ {
        let (c0, r0) = self.column_row(Tile::new(t.ne - reach, t.se - reach));
        let (c1, r1) = self.column_row(Tile::new(t.ne + reach, t.se + reach));
        (r0..=r1)
            .flat_map(move |r| (c0..=c1).map(move |c| (r * self.columns + c) as usize))
            .flat_map(move |cell| self.cells[cell].iter().map(|&i| i as usize))
    }
}

/// Whole tiles covering `v`, rounded up.
pub(crate) fn tiles_up(v: Fixed) -> i32 {
    let one = Fixed::ONE.raw();
    i32::try_from((v.raw() + one - 1).div_euclid(one)).expect("small distance")
}

#[cfg(test)]
mod tests {
    use oar_core::{Fixed, Tile};

    use super::{Buckets, tiles_up};

    #[test]
    fn every_unit_within_reach_is_near_even_after_moving() {
        let tiles: Vec<Tile> = (0..400)
            .map(|i| Tile::new((i * 7) % 50 - 3, (i * 13) % 45))
            .collect();
        let mut buckets = Buckets::new(48, 48, 0, tiles.iter().copied());
        let mut tiles = tiles;
        for (i, t) in tiles.iter_mut().enumerate().step_by(3) {
            *t = Tile::new(t.ne + 9, t.se - 11 + (i % 5) as i32);
            buckets.moved(i, *t);
        }
        for reach in [0, 1, 5, 9, 20] {
            for from in [
                Tile::new(0, 0),
                Tile::new(23, 31),
                Tile::new(47, 2),
                Tile::new(-2, 50),
            ] {
                let near: Vec<usize> = buckets.near(from, reach).collect();
                for (i, t) in tiles.iter().enumerate() {
                    if (t.ne - from.ne).abs() <= reach && (t.se - from.se).abs() <= reach {
                        assert!(
                            near.contains(&i),
                            "unit {i} at {t:?} within {reach} of {from:?}"
                        );
                    }
                }
                let mut unique = near.clone();
                unique.sort_unstable();
                unique.dedup();
                assert_eq!(unique.len(), near.len(), "each unit once");
            }
        }
        assert!(buckets.hold(400));
    }

    #[test]
    fn distances_round_up_to_whole_tiles() {
        assert_eq!(tiles_up(Fixed::from_int(3)), 3);
        assert_eq!(tiles_up(Fixed::from_ratio(31, 10)), 4);
        assert_eq!(tiles_up(Fixed::ZERO), 0);
    }
}
