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

/// The nearest screen position to `p` that lies on a map of `width` by
/// `height` tiles: each axis from 0 to the start of the last tile.
pub fn on_map(p: Vec2, width: u16, height: u16) -> Vec2 {
    let (ne, se) = screen_to_phys(p);
    let last = |tiles: u16| f32::from(tiles.saturating_sub(1));
    phys_to_screen(ne.clamp(0.0, last(width)), se.clamp(0.0, last(height)))
}

/// Screen position of a simulation position.
pub fn screen_of(p: Phys2) -> Vec2 {
    phys_to_screen(p.ne.to_f32(), p.se.to_f32())
}

/// Simulation position of a screen position, rounded down to the fixed-point grid.
pub fn phys_of(screen: Vec2) -> Phys2 {
    let (ne, se) = screen_to_phys(screen);
    phys_at(ne, se)
}

/// The simulation position at `ne`, `se` tiles, rounded down to the fixed-point grid.
pub fn phys_at(ne: f32, se: f32) -> Phys2 {
    let fixed = |v: f32| {
        Fixed::from_raw((f64::from(v) * f64::from(1u32 << Fixed::FRAC_BITS)).floor() as i64)
    };
    Phys2::new(fixed(ne), fixed(se))
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_viewport_shows_what_is_on_screen_and_near_it() {
        let v = super::Viewport {
            center: bevy::math::Vec2::new(100.0, 0.0),
            half: bevy::math::Vec2::new(50.0, 20.0),
        };
        assert!(v.shows(bevy::math::Vec2::new(140.0, 10.0), 0.0));
        assert!(!v.shows(bevy::math::Vec2::new(160.0, 0.0), 0.0));
        assert!(
            v.shows(bevy::math::Vec2::new(160.0, 0.0), 20.0),
            "within the margin"
        );
        assert!(!v.shows(bevy::math::Vec2::new(100.0, -50.0), 20.0));
        assert!(super::Viewport::default().shows(bevy::math::Vec2::new(1e9, -1e9), 0.0));
    }

    use super::{TILE_W, phys_to_screen, screen_to_phys};
    use bevy::math::Vec2;

    #[test]
    fn the_view_centre_stays_on_the_map() {
        use super::{on_map, phys_to_screen};
        let inside = phys_to_screen(10.0, 20.0);
        assert!(on_map(inside, 120, 120).distance(inside) < 0.01);
        let past = on_map(phys_to_screen(-5.0, 200.0), 120, 120);
        assert!(past.distance(phys_to_screen(0.0, 119.0)) < 0.01);
    }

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

/// How far beyond the screen's edge, in world units, sprites are still
/// animated, so tall sprites standing just outside do not pop in.
pub const CULL_MARGIN: f32 = 256.0;

/// What the camera shows: the view's centre and half size in world units.
#[derive(bevy::prelude::Resource, Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub center: Vec2,
    pub half: Vec2,
}

impl Default for Viewport {
    /// Everything, until the camera has been seen.
    fn default() -> Self {
        Viewport {
            center: Vec2::ZERO,
            half: Vec2::splat(f32::MAX),
        }
    }
}

impl Viewport {
    /// Whether `p` is on screen or within `margin` of its edge.
    pub fn shows(&self, p: Vec2, margin: f32) -> bool {
        let d = (p - self.center).abs();
        d.x <= self.half.x + margin && d.y <= self.half.y + margin
    }
}

/// Keeps [`Viewport`] on what the 2D camera shows.
pub fn track_viewport(
    windows: bevy::prelude::Query<&bevy::window::Window>,
    camera: bevy::prelude::Query<
        (&bevy::prelude::Transform, &bevy::prelude::Projection),
        bevy::prelude::With<bevy::prelude::Camera2d>,
    >,
    mut viewport: bevy::prelude::ResMut<Viewport>,
) {
    let Ok((transform, projection)) = camera.single() else {
        return;
    };
    let (scale, origin) = match projection {
        bevy::prelude::Projection::Orthographic(ortho) => (ortho.scale, ortho.viewport_origin),
        _ => (1.0, Vec2::splat(0.5)),
    };
    let Some(size) = windows.iter().next().map(|w| w.size()) else {
        return;
    };
    // The camera's point of view may be off the middle of the window (the
    // Age of Kings' bottom panel hides the lower part).
    let half = (size * scale / 2.0).max(Vec2::splat(1.0));
    let wanted = Viewport {
        center: transform.translation.truncate() + (Vec2::splat(0.5) - origin) * 2.0 * half,
        half,
    };
    if *viewport != wanted {
        *viewport = wanted;
    }
}
