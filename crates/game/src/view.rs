//! Mapping between world coordinates and the isometric screen.

use bevy::math::Vec2;
use oar_core::{Fixed, Phys2};

/// Width of a tile diamond on screen, in pixels at zoom 1.
pub const TILE_W: f32 = 96.0;
/// Height of a tile diamond on screen, in pixels at zoom 1.
pub const TILE_H: f32 = 48.0;

/// Screen position of a world position given as floats (NE, SE).
pub fn phys_to_screen(ne: f32, se: f32) -> Vec2 {
    Vec2::new((ne + se) * TILE_W / 2.0, (ne - se) * TILE_H / 2.0)
}

/// World position (NE, SE) of a screen position; the inverse of [`phys_to_screen`].
pub fn screen_to_phys(p: Vec2) -> (f32, f32) {
    let sum = p.x * 2.0 / TILE_W;
    let diff = p.y * 2.0 / TILE_H;
    ((sum + diff) / 2.0, (sum - diff) / 2.0)
}

/// Screen position of a simulation position.
pub fn screen_of(p: Phys2) -> Vec2 {
    phys_to_screen(p.ne.to_f32(), p.se.to_f32())
}

/// Simulation position of a screen position, rounded down to the fixed-point grid.
pub fn phys_of(screen: Vec2) -> Phys2 {
    let (ne, se) = screen_to_phys(screen);
    let fixed = |v: f32| {
        Fixed::from_raw((f64::from(v) * f64::from(1u32 << Fixed::FRAC_BITS)).floor() as i64)
    };
    Phys2::new(fixed(ne), fixed(se))
}

#[cfg(test)]
mod tests {
    use super::{TILE_W, phys_to_screen, screen_to_phys};
    use bevy::math::Vec2;

    #[test]
    fn tile_origin_centre_is_half_a_tile_right() {
        assert_eq!(phys_to_screen(0.5, 0.5), Vec2::new(TILE_W / 2.0, 0.0));
    }

    #[test]
    fn north_east_is_up_right() {
        let p = phys_to_screen(1.0, 0.0);
        assert!(p.x > 0.0 && p.y > 0.0);
    }

    #[test]
    fn screen_to_phys_inverts_phys_to_screen() {
        for (ne, se) in [(0.0, 0.0), (3.25, 7.5), (-2.0, 11.75)] {
            let (a, b) = screen_to_phys(phys_to_screen(ne, se));
            assert!(
                (a - ne).abs() < 1e-4 && (b - se).abs() < 1e-4,
                "{ne},{se} -> {a},{b}"
            );
        }
    }
}
