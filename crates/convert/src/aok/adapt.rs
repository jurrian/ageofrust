//! The data of *The Age of Kings* in the shape of the DE records, so that the
//! converter that turns a `Dat` into the game's data works on either.
//!
//! The numbers all come from the AoK file. What the DE records have and AoK
//! does not (hotkeys, Wwise sounds, charge attacks, extra research
//! locations and the like) is left empty, with "no id" as -1. Where DE's
//! records are laid out differently, the AoK values go to the field that
//! holds the same thing; each place is marked.

use super::units::{Civ, Creatable, Task, Unit};
use super::{AokDat, techs, world};
use crate::dat::{Dat, graphics, techs as dtechs, units as dunits, world as dworld};

/// A string number from AoK's data: -1 means none, which DE stores as 0.
fn string_id(id: i16) -> u32 {
    u32::try_from(id).unwrap_or(0)
}

fn latin(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

/// The unit kind DE's reader knows: its data has no trees of kind 15 (they
/// are scenery, kind 10) and no fighters that cannot be trained (kind 50);
/// those are trainable units without a place to train.
fn unit_kind(kind: u8) -> i8 {
    match kind {
        15 => 10,
        50 => 70,
        k => i8::try_from(k).unwrap_or(10),
    }
}

fn task(t: &Task) -> dunits::UnitCommand {
    dunits::UnitCommand {
        command_used: t.task_type,
        command_id: t.id,
        is_default: t.is_default as i8,
        kind: t.action_type,
        class_id: t.class_id,
        unit_id: t.unit_id,
        terrain_id: t.terrain_id,
        resource_in: t.resource_in,
        resource_multiplier: t.resource_multiplier,
        resource_out: t.resource_out,
        unused_resource: t.unused_resource,
        work_value1: t.work_value1,
        work_value2: t.work_value2,
        work_range: t.work_range,
        search_mode: t.auto_search_targets as i8,
        search_time: t.search_wait_time,
        enable_targeting: t.enable_targeting as i8,
        combat_level_flag: t.combat_level_flag as i8,
        gather_type: t.gather_type,
        work_mode2: t.work_flag2,
        owner_type: t.target_diplomacy as i8,
        carry_check: t.carry_check as i8,
        state_build: t.pick_for_construction as i8,
        move_sprite_id: t.moving_graphic,
        proceed_sprite_id: t.proceeding_graphic,
        work_sprite_id: t.working_graphic,
        carry_sprite_id: t.carrying_graphic,
        resource_gather_sound_id: t.resource_gathering_sound,
        resource_deposit_sound_id: t.resource_deposit_sound,
        enabled: -1,
        ..Default::default()
    }
}

fn hit(h: &super::units::AttackOrArmor) -> dunits::HitType {
    dunits::HitType {
        class: h.class,
        amount: h.amount,
    }
}

fn head(u: &Unit) -> dunits::ObjectHead {
    let [side0, side1] = u.placement_side_terrain;
    let [terrain0, terrain1] = u.placement_terrain;
    dunits::ObjectHead {
        id0: u.id,
        language_dll_name: string_id(u.language_dll_name),
        language_dll_creation: string_id(u.language_dll_creation),
        unit_class: u.class,
        idle_graphic0: u.standing_graphic[0],
        idle_graphic1: u.standing_graphic[1],
        dying_graphic: u.dying_graphic,
        undead_graphic: u.undead_graphic,
        death_mode: u.undead_mode as i8,
        hit_points: u.hit_points,
        line_of_sight: u.line_of_sight,
        garrison_capacity: u.garrison_capacity as i8,
        radius_x: u.collision_size[0],
        radius_y: u.collision_size[1],
        radius_z: u.collision_size[2],
        train_sound_id: u.train_sound,
        damage_sound_id: u.damage_sound,
        dead_unit_id: u.dead_unit_id,
        blood_unit_id: -1,
        placement_mode: u.sort_number as i8,
        can_be_built_on: u.can_be_built_on as i8,
        icon_id: u.icon_id,
        hidden_in_editor: u.hide_in_editor as i8,
        old_portrait_icon_id: u.old_portrait_pict,
        enabled: u.enabled as i8,
        disabled: u.disabled as i8,
        placement_side_terrain0: side0,
        placement_side_terrain1: side1,
        placement_terrain0: terrain0,
        placement_terrain1: terrain1,
        clearance_size_x: u.clearance_size[0],
        clearance_size_y: u.clearance_size[1],
        elevation_mode: u.hill_mode as i8,
        visible_in_fog: u.fog_visibility as i8,
        terrain_restriction: u.terrain_restriction,
        fly_mode: u.fly_mode as i8,
        resource_capacity: u.resource_capacity,
        resource_decay: u.resource_decay,
        blast_defense_level: u.blast_defense_level as i8,
        combat_level: u.combat_level as i8,
        interaction_mode: u.interaction_mode as i8,
        map_draw_level: u.minimap_mode as i8,
        unit_level: u.interface_kind as i8,
        attack_reaction: u.multiple_attribute_mode,
        minimap_color: u.minimap_color as i8,
        language_dll_help: u.language_dll_help,
        language_dll_hotkey_text: u.language_dll_hotkey_text,
        hot_keys: u.hotkey,
        recyclable: u.recyclable as i8,
        enable_auto_gather: u.enable_auto_gather as i8,
        doppelgaenger_on_death: u.create_doppelganger_on_death as i8,
        resource_gather_drop: u.resource_gather_group as i8,
        occlusion_mode: u.occlusion_mode,
        obstruction_type: u.obstruction_type as i8,
        obstruction_class: u.obstruction_class as i8,
        selection_effect: u.selection_effect as i8,
        editor_selection_color: u.editor_selection_colour,
        selection_shape_x: u.outline_size[0],
        selection_shape_y: u.outline_size[1],
        selection_shape_z: u.outline_size[2],
        resource_storage: u
            .resource_storages
            .clone()
            .map(|s| dunits::ResourceStorage {
                kind: s.kind,
                amount: s.amount,
                used_mode: s.flag as i8,
            }),
        damage_graphic_count: i8::try_from(u.damage_graphics.len()).unwrap_or(0),
        ..Default::default()
    }
}

fn creatable(c: &Creatable) -> dunits::CreatablePart {
    dunits::CreatablePart {
        head: dunits::CreatableHead {
            resource_cost: c.costs.clone().map(|k| dunits::ResourceCost {
                kind: k.kind,
                amount: k.amount,
                enabled: k.flag,
            }),
            train_location_count: 1,
        },
        train_locations: vec![dunits::TrainLocation {
            train_time: c.train_location.train_time,
            building_id: c.train_location.unit_id,
            button_id: c.train_location.button_id as i8,
            hotkey_id: 0,
        }],
        tail: dunits::CreatableTail {
            rear_attack_modifier: c.rear_attack_modifier,
            flank_attack_modifier: c.flank_attack_modifier,
            creatable_type: c.creatable_type,
            hero_mode: c.hero_mode as i8,
            garrison_graphic: c.garrison_graphic,
            spawn_graphic_id: -1,
            upgrade_graphic_id: -1,
            hero_glow_graphic_id: -1,
            idle_attack_graphic: -1,
            charge_target: -1,
            charge_projectile_unit: -1,
            button_icon_id: -1,
            projectile_min_count: c.total_projectiles,
            projectile_max_count: c.max_total_projectiles as i8,
            projectile_spawning_area_width: c.projectile_spawning_area[0],
            projectile_spawning_area_length: c.projectile_spawning_area[1],
            projectile_spawning_area_randomness: c.projectile_spawning_area[2],
            projectile_id1: c.secondary_projectile_unit,
            special_graphic_id: c.special_graphic,
            special_activation: c.special_ability as i8,
            pierce_armor_displayed: c.displayed_pierce_armour,
            ..Default::default()
        },
    }
}

fn unit(u: &Unit, tasks: &[Option<Vec<Task>>]) -> dunits::Unit {
    let commands: Vec<_> = tasks
        .get(usize::try_from(u.id).unwrap_or(usize::MAX))
        .and_then(|t| t.as_ref())
        .map(|t| t.iter().map(task).collect())
        .unwrap_or_default();
    dunits::Unit {
        unit_type: unit_kind(u.kind),
        object: dunits::UnitObject {
            head: head(u),
            damage_graphics: u
                .damage_graphics
                .iter()
                .map(|d| dunits::DamageGraphic {
                    graphic_id: d.graphic_id,
                    damage_percent: i8::try_from(d.damage_percent).unwrap_or(0),
                    old_apply_mode: d.apply_mode as i8,
                    apply_mode: d.apply_mode as i8,
                })
                .collect(),
            tail: dunits::ObjectTail {
                selection_sound_id: u.selection_sound,
                dying_sound_id: u.dying_sound,
                old_attack_mode: u.old_attack_reaction as i8,
                convert_terrain: u.convert_terrain as i8,
                name: u.name.clone(),
                id1: u.copy_id,
                id2: u.base_id,
                ..Default::default()
            },
        },
        speed: (unit_kind(u.kind) >= 20).then_some(u.speed),
        moving: u.moving.as_ref().map(|m| dunits::MovingPart {
            move_graphics: m.walking_graphic,
            run_graphics: m.running_graphic,
            turn_speed: m.rotation_speed,
            old_size_class: m.old_size_class as i8,
            trail_unit_id: m.tracking_unit,
            trail_options: m.tracking_unit_mode,
            trail_spacing: m.tracking_unit_density,
            old_move_algorithm: m.old_move_algorithm as i8,
            turn_radius: m.turn_radius,
            turn_radius_speed: m.turn_radius_speed,
            max_yaw_per_sec_moving: m.max_yaw_per_second_moving,
            stationary_yaw_revolution_time: m.stationary_yaw_revolution_time,
            max_yaw_per_sec_stationary: m.max_yaw_per_second_stationary,
            min_collision_size_multiplier: 1.0,
        }),
        action: u.working.as_ref().map(|b| {
            let drop_sites: Vec<i16> = b.drop_sites.iter().copied().filter(|&d| d >= 0).collect();
            dunits::ActionPart {
                head: dunits::ActionHead {
                    default_task_id: b.default_task_id,
                    search_radius: b.search_radius,
                    work_rate: b.work_rate,
                    drop_sites_count: i16::try_from(drop_sites.len()).unwrap_or(0),
                },
                drop_sites,
                tail: dunits::ActionTail {
                    task_group: b.task_swap_group as i8,
                    command_sound_id: b.attack_sound,
                    stop_sound_id: b.move_sound,
                    run_pattern: b.run_pattern as i8,
                    unit_command_count: u16::try_from(commands.len()).unwrap_or(0),
                    ..Default::default()
                },
                commands: commands.clone(),
            }
        }),
        combat: u.combat.as_ref().map(|c| dunits::CombatPart {
            default_armor: i16::from(c.base_armor),
            attacks: c.attacks.iter().map(hit).collect(),
            armors: c.armours.iter().map(hit).collect(),
            tail: dunits::CombatTail {
                boundary_id: c.defense_terrain_bonus,
                weapon_range_max: c.max_range,
                blast_range: c.blast_width,
                attack_speed: c.reload_time,
                projectile_id0: c.projectile_unit_id,
                accuracy: c.accuracy_percent,
                break_off_combat: c.break_off_combat as i8,
                frame_delay: c.frame_delay,
                weapon_offset: c.graphic_displacement,
                blast_level_offence: c.blast_attack_level,
                weapon_range_min: c.min_range,
                accuracy_dispersion: c.accuracy_dispersion,
                attack_sprite_id: c.attack_graphic,
                melee_armor_displayed: c.displayed_melee_armour,
                attack_displayed: c.displayed_attack,
                range_displayed: c.displayed_range,
                reload_time_displayed: c.displayed_reload_time,
                attack_graphic2: -1,
                ..Default::default()
            },
        }),
        missile: u.projectile.as_ref().map(|p| dunits::MissilePart {
            projectile_type: p.projectile_type as i8,
            smart_mode: p.smart_mode as i8,
            drop_animation_mode: p.hit_mode as i8,
            penetration_mode: p.vanish_mode as i8,
            area_of_effect_special: p.area_effect_specials as i8,
            projectile_arc: p.projectile_arc,
        }),
        creatable: match (&u.creatable, unit_kind(u.kind)) {
            (Some(c), _) => Some(creatable(c)),
            (None, 70) => Some(dunits::CreatablePart::default()),
            _ => None,
        },
        building: u.building.as_ref().map(|b| dunits::BuildingPart {
            construction_graphic_id: b.construction_graphic,
            snow_graphic_id: -1,
            destruction_graphic_id: -1,
            destruction_rubble_graphic_id: -1,
            research_graphic_id: -1,
            research_complete_graphic_id: -1,
            adjacent_mode: b.adjacent_mode as i8,
            graphics_angle: b.graphics_angle,
            disappears_when_built: b.disappears_when_built as i8,
            stack_unit_id: b.stack_unit_id,
            foundation_terrain_id: b.foundation_terrain_id,
            old_overlay_id: b.old_overlay_id,
            research_id: b.tech_id,
            can_burn: b.can_burn as i8,
            building_annex: b.annexes.clone().map(|a| dunits::BuildingAnnex {
                unit_id: a.unit_id,
                misplaced0: a.misplacement[0],
                misplaced1: a.misplacement[1],
            }),
            head_unit_id: b.head_unit,
            transform_unit_id: b.transform_unit,
            transform_sound_id: b.transform_sound,
            construction_sound_id: b.construction_sound,
            garrison_type: b.garrison_type as i8,
            garrison_heal_rate: b.garrison_heal_rate,
            garrison_repair_rate: b.garrison_repair_rate,
            salvage_unit_id: b.pile_unit,
            salvage_attributes: b.looting_table.map(|v| v as i8),
            ..Default::default()
        }),
    }
}

fn civ(c: &Civ, tasks: &[Option<Vec<Task>>]) -> dunits::Civ {
    dunits::Civ {
        player_type: c.player_type as i8,
        name: c.name.clone(),
        tech_tree_id: c.tech_tree_id,
        team_bonus_id: c.team_bonus_id,
        resources: c.resources.clone(),
        icon_set: c.icon_set as i8,
        units: c
            .units
            .iter()
            .map(|u| u.as_ref().map(|u| unit(u, tasks)))
            .collect(),
    }
}

/// The graphics, each with a file name of its own: AoK's file name field
/// is often a single letter (`W`, `F`, `M`) that many graphics share, so
/// its name (`BLAC2N1W`) stands in, with the id where two names match. The
/// sprites are found by SLP id, not by this name.
fn graphics_named(all: &[Option<world::Graphic>]) -> Vec<Option<graphics::Graphic>> {
    let mut count = std::collections::BTreeMap::<&str, usize>::new();
    for g in all.iter().flatten() {
        *count.entry(g.name.as_str()).or_default() += 1;
    }
    all.iter()
        .enumerate()
        .map(|(id, g)| {
            g.as_ref().map(|g| {
                let mut out = graphic(g);
                out.filename = if count[g.name.as_str()] > 1 || g.name.is_empty() {
                    format!("{}_{id}", g.name)
                } else {
                    g.name.clone()
                };
                out
            })
        })
        .collect()
}

fn graphic(g: &world::Graphic) -> graphics::Graphic {
    graphics::Graphic {
        name: g.name.clone(),
        filename: g.file_name.clone(),
        head: graphics::GraphicHead {
            slp_id: g.slp,
            layer: g.layer as i8,
            player_color_force_id: i8::try_from(g.player_color).unwrap_or(-1),
            transparent_selection: g.transparent_selection,
            coordinates: g.coordinates,
            delta_count: u16::try_from(g.deltas.len()).unwrap_or(0),
            sound_id: g.sound_id,
            attack_sound_used: g.angle_sounds_used,
            frame_count: u16::try_from(g.frame_count).unwrap_or(0),
            angle_count: u16::try_from(g.angle_count).unwrap_or(0),
            speed_adjust: g.speed_multiplier,
            frame_rate: g.frame_duration,
            replay_delay: g.replay_delay,
            sequence_type: g.sequence_type as i8,
            graphic_id: g.id,
            mirroring_mode: g.mirroring_mode as i8,
            editor_flag: g.editor_flag as i8,
            ..Default::default()
        },
        deltas: g
            .deltas
            .iter()
            .map(|d| graphics::GraphicDelta {
                graphic_id: d.graphic_id,
                padding_1: d.padding1,
                sprite_ptr: d.sprite_ptr,
                offset_x: d.offset_x,
                offset_y: d.offset_y,
                display_angle: d.display_angle,
                padding_2: d.padding2,
            })
            .collect(),
        attack_sounds: g
            .angle_sounds
            .iter()
            .map(|a| graphics::GraphicAttackSound {
                sound_delay0: a.frame,
                sound_id0: a.sound,
                sound_delay1: a.frame2,
                sound_id1: a.sound2,
                sound_delay2: a.frame3,
                sound_id2: a.sound3,
                ..Default::default()
            })
            .collect(),
    }
}

fn terrain(t: &world::Terrain) -> dworld::Terrain {
    dworld::Terrain {
        enabled: t.enabled as i8,
        random: t.random as i8,
        string_id: 0,
        internal_name: t.name.clone(),
        filename: t.file_name.clone(),
        slp_id: t.slp,
        shape_ptr: t.shape_ptr,
        sound_id: t.sound_id,
        blend_priority: t.blend_priority,
        blend_mode: t.blend_type,
        map_color_hi: t.colors[0],
        map_color_med: t.colors[1],
        map_color_low: t.colors[2],
        map_color_cliff_lt: t.cliff_colors[0],
        map_color_cliff_rt: t.cliff_colors[1],
        passable_terrain: t.passable_terrain as i8,
        impassable_terrain: t.impassable_terrain as i8,
        is_animated: t.is_animated as i8,
        animation_frame_count: t.animation_frames,
        pause_frame_count: t.pause_frames,
        interval: t.interval,
        pause_between_loops: t.pause_between_loops,
        terrain_to_draw0: t.terrain_to_draw,
        terrain_to_draw1: t.terrain_dimensions[0],
        // The trees a forest grows.
        terrain_unit_id: fill(&t.terrain_unit_id),
        terrain_unit_density: fill(&t.terrain_unit_density),
        terrain_units_used_count: t.number_of_terrain_units_used,
        ..Default::default()
    }
}

/// The first 30 of `v`, padded with zeros.
fn fill(v: &[i16]) -> [i16; 30] {
    let mut a = [0; 30];
    for (a, v) in a.iter_mut().zip(v) {
        *a = *v;
    }
    a
}

fn tech(t: &techs::Tech) -> dtechs::Tech {
    dtechs::Tech {
        head: dtechs::TechHead {
            required_techs: t.required_techs,
            research_costs: t.costs.clone().map(|c| dtechs::TechResourceCost {
                kind: c.kind,
                amount: c.amount,
                enabled: c.flag as i8,
            }),
            required_tech_count: t.required_tech_count,
            civilization_id: t.civ,
            full_tech_mode: t.full_tech_mode,
            language_dll_name: string_id(t.language_dll_name),
            language_dll_description: string_id(t.language_dll_description),
            tech_effect_id: t.effect_id,
            tech_type: t.kind,
            icon_id: t.icon_id,
            language_dll_help: t.language_dll_help,
            language_dll_techtree: t.language_dll_techtree,
        },
        name: t.name.clone(),
        repeatable: 0,
        location: dtechs::ResearchLocation {
            research_location_id: t.research_location,
            research_time: t.research_time,
            button_id: t.button_id as i8,
            hotkey: t.hotkey,
        },
        extra_locations: Vec::new(),
    }
}

/// Gives each terrain without art of its own (no SLP) the art of the terrain
/// it draws as (`terrain_to_draw`): AoK's Leaves, Pine and Oak Forest draw
/// as Forest, its Desert as Palm Desert.
pub fn borrow_terrain_art(dat: &mut Dat) {
    let terrains = dat.terrain_block.terrains.clone();
    for t in &mut dat.terrain_block.terrains {
        if t.slp_id >= 0 {
            continue;
        }
        if let Some(from) = usize::try_from(t.terrain_to_draw0)
            .ok()
            .and_then(|i| terrains.get(i))
            .filter(|f| f.slp_id >= 0)
        {
            t.filename = from.filename.clone();
            t.slp_id = from.slp_id;
        }
    }
}

/// The AoK data as DE records. Graphics keep AoK's own frame counts and
/// frame times, which is what the rules need (attack animation lengths); the
/// sprites themselves are DE's and come from another table.
pub fn to_dat(aok: &AokDat) -> Dat {
    Dat {
        version: aok.version.clone(),
        terrain_restrictions: aok.terrain_restrictions.clone(),
        player_colors: aok.player_colors.clone(),
        sounds: aok
            .sounds
            .iter()
            .map(|s| graphics::Sound {
                sound_id: s.id,
                play_delay: s.play_delay,
                cache_time: s.cache_time,
                total_probability: s.items.iter().map(|i| i.probability).sum(),
                items: s
                    .items
                    .iter()
                    .map(|i| graphics::SoundItem {
                        name: latin(&i.file_name),
                        resource_id: i.resource_id,
                        probability: i.probability,
                        civilization_id: i.civilization,
                        icon_set: i.icon_set,
                    })
                    .collect(),
            })
            .collect(),
        graphics: graphics_named(&aok.graphics),
        terrain_block: dworld::TerrainBlock {
            tile_sizes: std::array::from_fn(|i| {
                let [width, height, delta_z] = aok
                    .terrain_block
                    .tile_sizes
                    .get(i)
                    .copied()
                    .unwrap_or([0; 3]);
                dworld::TileSize {
                    width,
                    height,
                    delta_z,
                }
            }),
            terrains: aok.terrain_block.terrains.iter().map(terrain).collect(),
            tile_width: aok.terrain_block.tile_width,
            tile_height: aok.terrain_block.tile_height,
            tile_half_height: aok.terrain_block.tile_half_height,
            tile_half_width: aok.terrain_block.tile_half_width,
            elev_height: aok.terrain_block.elevation_height,
            ..Default::default()
        },
        random_maps: aok.random_maps.clone(),
        effect_bundles: aok
            .effect_bundles
            .iter()
            .map(|b| dworld::EffectBundle {
                name: b.name.clone(),
                effects: b
                    .effects
                    .iter()
                    .map(|e| dworld::Effect {
                        type_id: e.type_id,
                        attr_a: e.attr_a,
                        attr_b: e.attr_b,
                        attr_c: e.attr_c,
                        attr_d: e.attr_d,
                    })
                    .collect(),
            })
            .collect(),
        unit_tasks: aok
            .unit_tasks
            .iter()
            .map(|t| t.as_ref().map(|t| t.iter().map(task).collect()))
            .collect(),
        civs: aok.civs.iter().map(|c| civ(c, &aok.unit_tasks)).collect(),
        techs: aok.techs.iter().map(tech).collect(),
        tech_tree: aok.tech_tree.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::{to_dat, unit_kind};
    use crate::aok::units::{
        AttackOrArmor, Civ, Combat, Creatable, ResourceCost, TrainLocation, Unit,
    };
    use crate::aok::{AokDat, world};

    fn archer() -> Unit {
        Unit {
            kind: 70,
            id: 4,
            name: "ARCHR".into(),
            hit_points: 30,
            speed: 0.96,
            language_dll_name: 5003,
            language_dll_creation: -1,
            combat: Some(Combat {
                attacks: vec![AttackOrArmor {
                    class: 3,
                    amount: 4,
                }],
                max_range: 4.0,
                reload_time: 2.0,
                frame_delay: 5,
                attack_graphic: 70,
                ..Combat::default()
            }),
            creatable: Some(Creatable {
                costs: [
                    ResourceCost {
                        kind: 1,
                        amount: 25,
                        flag: 1,
                    },
                    ResourceCost {
                        kind: 3,
                        amount: 45,
                        flag: 1,
                    },
                    ResourceCost::default(),
                ],
                train_location: TrainLocation {
                    train_time: 27,
                    unit_id: 87,
                    button_id: 1,
                },
                ..Creatable::default()
            }),
            ..Unit::default()
        }
    }

    #[test]
    fn kinds_the_de_reader_lacks_become_ones_it_has() {
        assert_eq!(unit_kind(15), 10, "trees are scenery");
        assert_eq!(unit_kind(50), 70, "untrainable fighters are units");
        for kind in [10, 20, 30, 40, 60, 70, 80] {
            assert_eq!(unit_kind(kind), kind as i8);
        }
    }

    #[test]
    fn the_numbers_of_a_unit_arrive_where_the_converter_looks() {
        let aok = AokDat {
            civs: vec![
                Civ::default(),
                Civ {
                    name: "British".into(),
                    units: vec![None, None, None, None, Some(archer())],
                    ..Civ::default()
                },
            ],
            graphics: vec![Some(world::Graphic {
                frame_count: 8,
                frame_duration: 0.1,
                ..world::Graphic::default()
            })],
            ..AokDat::default()
        };
        let dat = to_dat(&aok);
        let unit = dat.civs[1].units[4].as_ref().unwrap();
        assert_eq!(unit.object.tail.name, "ARCHR");
        assert_eq!(unit.object.head.hit_points, 30);
        assert_eq!(unit.object.head.language_dll_name, 5003);
        assert_eq!(
            unit.object.head.language_dll_creation, 0,
            "AoK's -1 is DE's 0 for no string"
        );
        assert_eq!(unit.speed, Some(0.96));
        let combat = unit.combat.as_ref().unwrap();
        assert_eq!(combat.attacks[0].amount, 4);
        assert_eq!(
            (
                combat.tail.weapon_range_max,
                combat.tail.attack_speed,
                combat.tail.frame_delay
            ),
            (4.0, 2.0, 5)
        );
        let creatable = unit.creatable.as_ref().unwrap();
        let cost: Vec<_> = creatable
            .head
            .resource_cost
            .iter()
            .filter(|c| c.enabled != 0)
            .map(|c| (c.kind, c.amount))
            .collect();
        assert_eq!(cost, [(1, 25), (3, 45)]);
        assert_eq!(creatable.first_location().unwrap().train_time, 27);
        assert_eq!(creatable.first_location().unwrap().building_id, 87);
        assert_eq!(
            creatable.tail.spawn_graphic_id, -1,
            "no id is -1, not graphic 0"
        );
        let graphic = dat.graphics[0].as_ref().unwrap();
        assert_eq!(
            (graphic.head.frame_count, graphic.head.frame_rate),
            (8, 0.1),
            "the rules read AoK's animation timing"
        );
    }
}
