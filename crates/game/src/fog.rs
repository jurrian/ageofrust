//! Fog of war: what the local player has explored and sees right now.
//!
//! Presentation only: the simulation does not depend on it.

use std::collections::BTreeSet;

use oar_core::{Fixed, Phys2, Tile};
use oar_sim::grid::footprint_tiles;
use oar_sim::save::{FogSave, SaveError, pack_bits, unpack_bits};
use oar_sim::{PlayerId, Sim, Unit, UnitId};

/// What the player knows of a tile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TileFog {
    /// Never seen: drawn black.
    Unexplored,
    /// Seen before but not now: drawn dimmed.
    Explored,
    /// Seen now.
    Visible,
}

/// The tiles of another player's (or nobody's) building or resource: where
/// it is drawn from memory once they are out of sight.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Site {
    anchor: Tile,
    size: u8,
}

/// What one player has explored and sees.
#[derive(Debug)]
pub struct Fog {
    width: u16,
    height: u16,
    explored: Vec<bool>,
    visible: Vec<bool>,
    /// Buildings and resources seen at least once.
    seen: BTreeSet<UnitId>,
    /// Whether the player sees everything, as when defeated.
    all: bool,
    /// Set by [`Fog::reveal_all`]: sees everything whatever the game says.
    revealed: bool,
    generation: u64,
}

impl Fog {
    /// A fog with nothing explored on a `width` × `height` map.
    pub fn new(width: u16, height: u16) -> Fog {
        let tiles = usize::from(width) * usize::from(height);
        Fog {
            width,
            height,
            explored: vec![false; tiles],
            visible: vec![false; tiles],
            seen: BTreeSet::new(),
            all: false,
            revealed: false,
            generation: 0,
        }
    }

    /// What a save keeps: the explored tiles and the buildings and resources
    /// seen. What is visible is recomputed by the next [`Fog::update`].
    pub fn to_save(&self) -> FogSave {
        FogSave {
            width: self.width,
            height: self.height,
            explored: pack_bits(&self.explored),
            seen: self.seen.iter().map(|id| id.0).collect(),
        }
    }

    /// Restores a fog from a save, for a map of `width` × `height` tiles.
    /// Nothing is visible until the next [`Fog::update`].
    pub fn from_save(save: &FogSave, width: u16, height: u16) -> Result<Fog, SaveError> {
        if save.width != width || save.height != height {
            return Err(SaveError::Invalid(format!(
                "the saved fog is {}x{} but the map is {width}x{height}",
                save.width, save.height
            )));
        }
        let tiles = usize::from(width) * usize::from(height);
        let mut fog = Fog::new(width, height);
        fog.explored = unpack_bits(&save.explored, tiles)?;
        fog.seen = save.seen.iter().map(|&id| UnitId(id)).collect();
        Ok(fog)
    }

    /// Recomputes what `player` sees in `sim`.
    pub fn update(&mut self, sim: &Sim, player: PlayerId) {
        let all = sim.is_defeated(player) || self.revealed;
        let mut visible = vec![all; self.visible.len()];
        if !all {
            // A building sees only once it is built, not while it is a foundation.
            for unit in sim
                .units()
                .iter()
                .filter(|u| u.owner == Some(player) && u.is_complete())
            {
                let t = sim.type_of(unit);
                let (eye, reach) = match t.footprint {
                    // Stand-in, see U-VIS-1 in `docs/de-unknowns.md`.
                    // From the footprint's centre, plus half its width.
                    Some(size) => {
                        let half = Fixed::from_int(i32::from(size) - 1) / Fixed::from_int(2);
                        let centre = Phys2::new(unit.pos.ne + half, unit.pos.se + half);
                        (
                            centre,
                            t.line_of_sight + Fixed::from_int(i32::from(size)) / Fixed::from_int(2),
                        )
                    }
                    None => (unit.pos, t.line_of_sight),
                };
                self.mark(&mut visible, eye, reach);
            }
        }
        if visible != self.visible || all != self.all {
            self.generation += 1;
        }
        for (explored, &v) in self.explored.iter_mut().zip(&visible) {
            *explored |= v;
        }
        self.visible = visible;
        self.all = all;
        for unit in sim.units() {
            if unit.owner != Some(player) && is_static(sim, unit) && self.in_sight(sim, unit) {
                self.seen.insert(unit.id);
            }
        }
    }

    /// Marks the tiles whose centre is within `reach` of `eye`.
    fn mark(&self, visible: &mut [bool], eye: Phys2, reach: Fixed) {
        let whole = reach.raw() >> Fixed::FRAC_BITS;
        let range = i32::try_from(whole).expect("sight ranges are small") + 1;
        let centre = eye.tile();
        let limit = reach * reach;
        for se in centre.se - range..=centre.se + range {
            for ne in centre.ne - range..=centre.ne + range {
                let tile = Tile::new(ne, se);
                let Some(i) = self.index(tile) else { continue };
                let c = tile.center();
                let (dne, dse) = (c.ne - eye.ne, c.se - eye.se);
                if dne * dne + dse * dse <= limit {
                    visible[i] = true;
                }
            }
        }
    }

    /// What the player knows of a tile; off the map counts as unexplored.
    pub fn tile(&self, tile: Tile) -> TileFog {
        match self.index(tile) {
            Some(i) if self.visible[i] => TileFog::Visible,
            Some(i) if self.explored[i] => TileFog::Explored,
            _ => TileFog::Unexplored,
        }
    }

    /// Whether the point is on a tile the player sees now.
    pub fn sees(&self, at: oar_core::Phys2) -> bool {
        self.all || self.tile(at.tile()) == TileFog::Visible
    }

    /// Whether `player` sees `unit`: own units always, buildings and
    /// resources once seen, anything else only on visible tiles.
    pub fn shows(&self, sim: &Sim, player: PlayerId, unit: &Unit) -> bool {
        self.all
            || unit.owner == Some(player)
            || self.in_sight(sim, unit)
            || (is_static(sim, unit) && self.seen.contains(&unit.id))
    }

    /// The [`Site`] of `unit` if `player` can come to remember it.
    pub fn site(&self, sim: &Sim, player: PlayerId, unit: &Unit) -> Option<Site> {
        (unit.owner != Some(player) && is_static(sim, unit)).then(|| Site {
            anchor: unit.pos.tile(),
            size: sim.type_of(unit).footprint.unwrap_or(1),
        })
    }

    /// Whether the player sees any tile of `site` now.
    pub fn sees_site(&self, site: Site) -> bool {
        self.all
            || footprint_tiles(site.anchor, site.size).any(|t| self.tile(t) == TileFog::Visible)
    }

    /// Whether `player` sees `unit` only as remembered: it shows, frozen and
    /// dimmed, but nothing of it is in sight.
    pub fn remembers(&self, sim: &Sim, player: PlayerId, unit: &Unit) -> bool {
        self.seen.contains(&unit.id)
            && self
                .site(sim, player, unit)
                .is_some_and(|site| !self.sees_site(site))
    }

    /// Marks every tile explored (AoK's `marco`): the map shows as seen once,
    /// but only what a unit of the player sees is live.
    pub fn explore_all(&mut self) {
        self.explored.fill(true);
        self.generation += 1;
    }

    /// Shows the whole map, for tests and benchmarks and AoK's `polo`.
    pub fn reveal_all(&mut self) {
        self.revealed = true;
        self.all = true;
    }

    /// Whether any tile the unit stands on is visible.
    fn in_sight(&self, sim: &Sim, unit: &Unit) -> bool {
        let size = sim.type_of(unit).footprint.unwrap_or(1);
        footprint_tiles(unit.pos.tile(), size).any(|t| self.tile(t) == TileFog::Visible)
    }

    /// Changes whenever any tile's fog changes.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    fn index(&self, t: Tile) -> Option<usize> {
        let inside = (0..i32::from(self.width)).contains(&t.ne)
            && (0..i32::from(self.height)).contains(&t.se);
        inside.then(|| {
            usize::try_from(t.se).unwrap() * usize::from(self.width)
                + usize::try_from(t.ne).unwrap()
        })
    }
}

/// Buildings and resources: units that never move.
fn is_static(sim: &Sim, unit: &Unit) -> bool {
    sim.type_of(unit).speed.is_none()
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use oar_core::Tile;
    use oar_data::{CivId, GameData, TerrainId, UnitTypeId};
    use oar_sim::{Command, CommandPayload, GameSetup, Map, PlayerId, Sim, StartUnit, UnitId};

    use super::{Fog, TileFog};

    const VILLAGER: UnitTypeId = UnitTypeId(0);
    const MILITIA: UnitTypeId = UnitTypeId(1);
    const TREE: UnitTypeId = UnitTypeId(3);
    const TOWN_CENTER: UnitTypeId = UnitTypeId(7);
    const HOUSE: UnitTypeId = UnitTypeId(8);
    const ME: PlayerId = PlayerId(0);
    const THEM: PlayerId = PlayerId(1);

    fn data() -> Arc<GameData> {
        Arc::new(GameData::from_ron(include_str!("../../../assets/sandbox.ron")).unwrap())
    }

    fn unit(owner: Option<PlayerId>, unit_type: UnitTypeId, ne: i32, se: i32) -> StartUnit {
        StartUnit {
            owner,
            unit_type,
            pos: Tile::new(ne, se).center(),
        }
    }

    fn sim(units: Vec<StartUnit>) -> Sim {
        let setup = GameSetup {
            seed: 3,
            players: 2,
            resources: [0; 4],
            civs: vec![CivId(0); 2],
            map: Map::new(40, 40, TerrainId(0)),
            units,
        };
        Sim::new(data(), &setup).unwrap()
    }

    fn seen(sim: &Sim) -> Fog {
        let mut fog = Fog::new(40, 40);
        fog.update(sim, ME);
        fog
    }

    #[test]
    fn fog_round_trips_explored_and_seen() {
        let mut f = Fog::new(13, 7);
        for i in [0, 5, 12, 13, 40, 90] {
            f.explored[i] = true;
        }
        f.seen.insert(UnitId(4));
        f.seen.insert(UnitId(9));
        let back = Fog::from_save(&f.to_save(), 13, 7).unwrap();
        assert_eq!(back.explored, f.explored);
        assert_eq!(back.seen, f.seen);
        assert!(back.visible.iter().all(|&v| !v));
    }

    #[test]
    fn fog_rejects_the_wrong_size() {
        let save = Fog::new(13, 7).to_save();
        assert!(Fog::from_save(&save, 7, 13).is_err());
        assert!(Fog::from_save(&save, 14, 7).is_err());
        let mut bad = save.clone();
        bad.explored.push_str("00");
        assert!(Fog::from_save(&bad, 13, 7).is_err());
        bad.explored = "zz".repeat(12);
        assert!(Fog::from_save(&bad, 13, 7).is_err());
    }

    #[test]
    fn exploring_the_map_shows_every_tile_as_explored_but_not_visible() {
        let mut fog = Fog::new(40, 40);
        fog.explore_all();
        assert_eq!(fog.tile(Tile::new(30, 30)), TileFog::Explored);
    }

    #[test]
    fn a_revealed_map_stays_revealed_after_the_fog_updates() {
        let sim = sim(vec![
            unit(Some(ME), VILLAGER, 10, 10),
            unit(Some(THEM), MILITIA, 30, 30),
        ]);
        let enemy = sim.units().iter().find(|u| u.owner == Some(THEM)).unwrap();
        let mut fog = Fog::new(40, 40);
        fog.reveal_all();
        for _ in 0..3 {
            fog.update(&sim, ME);
        }
        assert!(fog.shows(&sim, ME, enemy), "an enemy far from my units");
        assert_eq!(fog.tile(Tile::new(30, 30)), TileFog::Visible);
    }

    #[test]
    fn units_see_within_their_line_of_sight() {
        // Villager line of sight: 4 tiles.
        let fog = seen(&sim(vec![
            unit(Some(ME), VILLAGER, 10, 10),
            unit(Some(THEM), MILITIA, 30, 30),
        ]));
        assert_eq!(fog.tile(Tile::new(10, 10)), TileFog::Visible);
        assert_eq!(fog.tile(Tile::new(14, 10)), TileFog::Visible);
        assert_eq!(fog.tile(Tile::new(15, 10)), TileFog::Unexplored);
        assert_eq!(
            fog.tile(Tile::new(13, 13)),
            TileFog::Unexplored,
            "diagonal: 4.24 tiles away"
        );
        assert_eq!(
            fog.tile(Tile::new(-1, 10)),
            TileFog::Unexplored,
            "off the map"
        );
    }

    #[test]
    fn footprints_widen_the_range() {
        // A town centre at (10, 10) covers (10..14, 10..14); sight 8 from its centre (12, 12).
        let fog = seen(&sim(vec![
            unit(Some(ME), TOWN_CENTER, 10, 10),
            unit(Some(THEM), MILITIA, 30, 30),
        ]));
        assert_eq!(
            fog.tile(Tile::new(21, 12)),
            TileFog::Visible,
            "8.5 tiles from the centre, within 8 + 2"
        );
        assert_eq!(fog.tile(Tile::new(23, 12)), TileFog::Unexplored);
    }

    #[test]
    fn a_foundation_sees_nothing_until_it_is_built() {
        let mut sim = Sim::new(
            data(),
            &GameSetup {
                seed: 3,
                players: 2,
                resources: [1000; 4],
                civs: vec![CivId(0); 2],
                map: Map::new(40, 40, TerrainId(0)),
                units: vec![unit(Some(ME), VILLAGER, 10, 10)],
            },
        )
        .unwrap();
        sim.step(&[Command {
            tick: 0,
            player: ME,
            payload: CommandPayload::Build {
                units: vec![UnitId(0)],
                unit_type: TOWN_CENTER,
                at: Tile::new(25, 25),
            },
        }])
        .unwrap();
        let site = sim
            .units()
            .iter()
            .find(|u| u.unit_type == TOWN_CENTER)
            .unwrap();
        assert!(!site.is_complete());
        let fog = seen(&sim);
        assert_eq!(
            fog.tile(Tile::new(27, 27)),
            TileFog::Unexplored,
            "its sight of 8 stays off while it is a foundation"
        );
    }

    #[test]
    fn explored_tiles_stay_explored() {
        let mut fog = seen(&sim(vec![
            unit(Some(ME), VILLAGER, 10, 10),
            unit(Some(THEM), MILITIA, 30, 30),
        ]));
        let before = fog.generation();
        fog.update(
            &sim(vec![
                unit(Some(ME), VILLAGER, 25, 10),
                unit(Some(THEM), MILITIA, 30, 30),
            ]),
            ME,
        );
        assert_eq!(fog.tile(Tile::new(10, 10)), TileFog::Explored);
        assert_eq!(fog.tile(Tile::new(25, 10)), TileFog::Visible);
        assert_ne!(fog.generation(), before);
        let same = fog.generation();
        fog.update(
            &sim(vec![
                unit(Some(ME), VILLAGER, 25, 10),
                unit(Some(THEM), MILITIA, 30, 30),
            ]),
            ME,
        );
        assert_eq!(fog.generation(), same, "nothing changed");
    }

    #[test]
    fn the_fog_hides_moving_enemies_but_remembers_buildings() {
        let near = sim(vec![
            unit(Some(ME), VILLAGER, 10, 10),
            unit(Some(THEM), MILITIA, 12, 10),
            unit(Some(THEM), HOUSE, 10, 12),
            unit(None, TREE, 8, 10),
            unit(Some(THEM), MILITIA, 30, 30),
        ]);
        let mut fog = seen(&near);
        let shows = |fog: &Fog, sim: &Sim, id| fog.shows(sim, ME, sim.unit(UnitId(id)).unwrap());
        assert!(shows(&fog, &near, 0), "own unit");
        assert!(shows(&fog, &near, 1), "visible enemy");
        assert!(
            shows(&fog, &near, 2) && shows(&fog, &near, 3),
            "visible building and tree"
        );
        assert!(!shows(&fog, &near, 4), "enemy in the dark");

        // The villager walks away; the house and tree stay remembered, the militia does not.
        let away = sim(vec![
            unit(Some(ME), VILLAGER, 25, 25),
            unit(Some(THEM), MILITIA, 12, 10),
            unit(Some(THEM), HOUSE, 10, 12),
            unit(None, TREE, 8, 10),
            unit(Some(THEM), MILITIA, 30, 30),
        ]);
        fog.update(&away, ME);
        assert!(!shows(&fog, &away, 1));
        assert!(shows(&fog, &away, 2) && shows(&fog, &away, 3));
        assert!(shows(&fog, &away, 0), "own units always show");
    }

    #[test]
    fn what_left_sight_is_drawn_from_memory() {
        let house = |ne| {
            sim(vec![
                unit(Some(ME), VILLAGER, ne, ne),
                unit(Some(THEM), HOUSE, 10, 12),
            ])
        };
        let (near, away) = (house(10), house(30));
        let mut fog = seen(&near);
        let theirs = |sim: &Sim| sim.unit(UnitId(1)).unwrap().clone();
        let site = fog.site(&near, ME, &theirs(&near)).expect("their building");
        assert!(!fog.remembers(&near, ME, &theirs(&near)), "in sight");
        assert!(fog.sees_site(site));
        fog.update(&away, ME);
        assert!(fog.remembers(&away, ME, &theirs(&away)));
        assert!(!fog.sees_site(site), "what stood there stays unknown");
        let mine = away.unit(UnitId(0)).unwrap();
        assert!(fog.site(&away, ME, mine).is_none(), "own units are live");
    }

    #[test]
    fn buildings_partly_in_sight_show() {
        // The villager at (10, 10) sees 4 tiles. The town centre covers
        // (7..11, 13..17): its anchor (7, 13) is 4.24 tiles away, (10, 13) only 3.
        let near = sim(vec![
            unit(Some(ME), VILLAGER, 10, 10),
            unit(Some(THEM), TOWN_CENTER, 7, 13),
        ]);
        let fog = seen(&near);
        assert_eq!(fog.tile(Tile::new(7, 13)), TileFog::Unexplored);
        assert!(fog.shows(&near, ME, near.unit(UnitId(1)).unwrap()));
    }

    #[test]
    fn defeated_players_see_everything() {
        let mut lost = sim(vec![
            unit(Some(THEM), MILITIA, 30, 30),
            unit(Some(ME), VILLAGER, 2, 2),
        ]);
        let resign = Command {
            tick: 0,
            player: ME,
            payload: CommandPayload::Resign,
        };
        lost.step(&[resign]).unwrap();
        assert!(lost.is_defeated(ME));
        let fog = seen(&lost);
        assert_eq!(fog.tile(Tile::new(0, 0)), TileFog::Visible);
        assert!(fog.shows(&lost, ME, lost.unit(UnitId(0)).unwrap()));
    }
}
