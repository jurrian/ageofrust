//! Unit headers (their tasks), civilisations and the units of *The Age of Kings*.

use super::world::name;
use crate::reader::{Field, Reader, Result};
use crate::record;

record! {
    /// A task a unit can carry out: gather, build, attack and so on.
    pub struct Task {
        pub task_type: i16,
        pub id: i16,
        pub is_default: u8,
        pub action_type: i16,
        pub class_id: i16,
        pub unit_id: i16,
        pub terrain_id: i16,
        pub resource_in: i16,
        pub resource_multiplier: i16,
        pub resource_out: i16,
        pub unused_resource: i16,
        pub work_value1: f32,
        pub work_value2: f32,
        pub work_range: f32,
        pub auto_search_targets: u8,
        pub search_wait_time: f32,
        pub enable_targeting: u8,
        pub combat_level_flag: u8,
        pub gather_type: i16,
        pub work_flag2: i16,
        pub target_diplomacy: u8,
        pub carry_check: u8,
        pub pick_for_construction: u8,
        pub moving_graphic: i16,
        pub proceeding_graphic: i16,
        pub working_graphic: i16,
        pub carrying_graphic: i16,
        pub resource_gathering_sound: i16,
        pub resource_deposit_sound: i16,
    }
}

/// The tasks of each unit id, shared by all civilisations; `None` where the
/// unit does not exist.
pub fn read_unit_headers(r: &mut Reader<'_>) -> Result<Vec<Option<Vec<Task>>>> {
    let n = r.i32("unit_header_count")?;
    let n = r.count(i64::from(n), "unit_header_count")?;
    r.array(n, |r| {
        if r.u8("UnitHeader.exists")? == 0 {
            return Ok(None);
        }
        let count = r.i16("UnitHeader.task_count")?;
        let count = r.count(i64::from(count), "UnitHeader.task_count")?;
        r.array(count, |r| Task::read(r, "Task")).map(Some)
    })
}

record! {
    /// An amount of a resource a unit carries or gives.
    pub struct ResourceStorage {
        pub kind: i16,
        pub amount: f32,
        pub flag: u8,
    }
}

record! {
    /// An amount of a resource something costs.
    pub struct ResourceCost {
        pub kind: i16,
        pub amount: i16,
        pub flag: i16,
    }
}

record! {
    /// A graphic a unit shows once it has lost some of its hit points.
    pub struct DamageGraphic {
        pub graphic_id: i16,
        pub damage_percent: i16,
        pub apply_mode: u8,
    }
}

record! {
    /// An amount of attack or armour of one class.
    pub struct AttackOrArmor {
        pub class: i16,
        pub amount: i16,
    }
}

record! {
    /// What moves: how it turns and what it tracks.
    pub struct DeadFish {
        pub walking_graphic: i16,
        pub running_graphic: i16,
        pub rotation_speed: f32,
        pub old_size_class: u8,
        pub tracking_unit: i16,
        pub tracking_unit_mode: u8,
        pub tracking_unit_density: f32,
        pub old_move_algorithm: u8,
        pub turn_radius: f32,
        pub turn_radius_speed: f32,
        pub max_yaw_per_second_moving: f32,
        pub stationary_yaw_revolution_time: f32,
        pub max_yaw_per_second_stationary: f32,
    }
}

record! {
    /// What works: its default task, its work rate and where it delivers.
    pub struct Bird {
        pub default_task_id: i16,
        pub search_radius: f32,
        pub work_rate: f32,
        pub drop_sites: [i16; 2],
        pub task_swap_group: u8,
        pub attack_sound: i16,
        pub move_sound: i16,
        pub run_pattern: u8,
    }
}

/// What fights: attack, armour, range and reload.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Combat {
    pub base_armor: u8,
    pub attacks: Vec<AttackOrArmor>,
    pub armours: Vec<AttackOrArmor>,
    pub defense_terrain_bonus: i16,
    pub max_range: f32,
    pub blast_width: f32,
    pub reload_time: f32,
    pub projectile_unit_id: i16,
    pub accuracy_percent: i16,
    pub break_off_combat: u8,
    pub frame_delay: i16,
    pub graphic_displacement: [f32; 3],
    pub blast_attack_level: u8,
    pub min_range: f32,
    pub accuracy_dispersion: f32,
    pub attack_graphic: i16,
    pub displayed_melee_armour: i16,
    pub displayed_attack: i16,
    pub displayed_range: f32,
    pub displayed_reload_time: f32,
}

fn read_combat(r: &mut Reader<'_>) -> Result<Combat> {
    let base_armor = r.u8("Combat.base_armor")?;
    let attacks = r.i16("Combat.attack_count")?;
    let attacks = r.count(i64::from(attacks), "Combat.attack_count")?;
    let attacks = r.array(attacks, |r| AttackOrArmor::read(r, "Combat.attack"))?;
    let armours = r.i16("Combat.armour_count")?;
    let armours = r.count(i64::from(armours), "Combat.armour_count")?;
    let armours = r.array(armours, |r| AttackOrArmor::read(r, "Combat.armour"))?;
    Ok(Combat {
        base_armor,
        attacks,
        armours,
        defense_terrain_bonus: r.i16("Combat.defense_terrain_bonus")?,
        max_range: r.f32("Combat.max_range")?,
        blast_width: r.f32("Combat.blast_width")?,
        reload_time: r.f32("Combat.reload_time")?,
        projectile_unit_id: r.i16("Combat.projectile_unit_id")?,
        accuracy_percent: r.i16("Combat.accuracy_percent")?,
        break_off_combat: r.u8("Combat.break_off_combat")?,
        frame_delay: r.i16("Combat.frame_delay")?,
        graphic_displacement: <[f32; 3]>::read(r, "Combat.graphic_displacement")?,
        blast_attack_level: r.u8("Combat.blast_attack_level")?,
        min_range: r.f32("Combat.min_range")?,
        accuracy_dispersion: r.f32("Combat.accuracy_dispersion")?,
        attack_graphic: r.i16("Combat.attack_graphic")?,
        displayed_melee_armour: r.i16("Combat.displayed_melee_armour")?,
        displayed_attack: r.i16("Combat.displayed_attack")?,
        displayed_range: r.f32("Combat.displayed_range")?,
        displayed_reload_time: r.f32("Combat.displayed_reload_time")?,
    })
}

record! {
    /// How a missile flies.
    pub struct Projectile {
        pub projectile_type: u8,
        pub smart_mode: u8,
        pub hit_mode: u8,
        pub vanish_mode: u8,
        pub area_effect_specials: u8,
        pub projectile_arc: f32,
    }
}

record! {
    /// Where one unit is trained and how long it takes.
    pub struct TrainLocation {
        pub train_time: i16,
        pub unit_id: i16,
        pub button_id: u8,
    }
}

/// What can be trained: its cost, where, and how it fights and fires.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Creatable {
    pub costs: [ResourceCost; 3],
    pub train_location: TrainLocation,
    pub rear_attack_modifier: f32,
    pub flank_attack_modifier: f32,
    pub creatable_type: u8,
    pub hero_mode: u8,
    pub garrison_graphic: i32,
    pub total_projectiles: f32,
    pub max_total_projectiles: u8,
    pub projectile_spawning_area: [f32; 3],
    pub secondary_projectile_unit: i32,
    pub special_graphic: i32,
    pub special_ability: u8,
    pub displayed_pierce_armour: i16,
}

fn read_creatable(r: &mut Reader<'_>) -> Result<Creatable> {
    Ok(Creatable {
        costs: <[ResourceCost; 3]>::read(r, "Creatable.costs")?,
        train_location: TrainLocation::read(r, "Creatable.train_location")?,
        rear_attack_modifier: r.f32("Creatable.rear_attack_modifier")?,
        flank_attack_modifier: r.f32("Creatable.flank_attack_modifier")?,
        creatable_type: r.u8("Creatable.creatable_type")?,
        hero_mode: r.u8("Creatable.hero_mode")?,
        garrison_graphic: r.i32("Creatable.garrison_graphic")?,
        total_projectiles: r.f32("Creatable.total_projectiles")?,
        max_total_projectiles: r.u8("Creatable.max_total_projectiles")?,
        projectile_spawning_area: <[f32; 3]>::read(r, "Creatable.projectile_spawning_area")?,
        secondary_projectile_unit: r.i32("Creatable.secondary_projectile_unit")?,
        special_graphic: r.i32("Creatable.special_graphic")?,
        special_ability: r.u8("Creatable.special_ability")?,
        displayed_pierce_armour: r.i16("Creatable.displayed_pierce_armour")?,
    })
}

record! {
    /// A part built beside a building.
    pub struct BuildingAnnex {
        pub unit_id: i16,
        pub misplacement: [f32; 2],
    }
}

/// What is built: its graphics, annexes, garrison and what it loots.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Building {
    pub construction_graphic: i16,
    pub adjacent_mode: u8,
    pub graphics_angle: i16,
    pub disappears_when_built: u8,
    pub stack_unit_id: i16,
    pub foundation_terrain_id: i16,
    pub old_overlay_id: i16,
    pub tech_id: i16,
    pub can_burn: u8,
    pub annexes: [BuildingAnnex; 4],
    pub head_unit: i16,
    pub transform_unit: i16,
    pub transform_sound: i16,
    pub construction_sound: i16,
    pub garrison_type: u8,
    pub garrison_heal_rate: f32,
    pub garrison_repair_rate: f32,
    pub pile_unit: i16,
    pub looting_table: [u8; 6],
}

fn read_building(r: &mut Reader<'_>) -> Result<Building> {
    Ok(Building {
        construction_graphic: r.i16("Building.construction_graphic")?,
        adjacent_mode: r.u8("Building.adjacent_mode")?,
        graphics_angle: r.i16("Building.graphics_angle")?,
        disappears_when_built: r.u8("Building.disappears_when_built")?,
        stack_unit_id: r.i16("Building.stack_unit_id")?,
        foundation_terrain_id: r.i16("Building.foundation_terrain_id")?,
        old_overlay_id: r.i16("Building.old_overlay_id")?,
        tech_id: r.i16("Building.tech_id")?,
        can_burn: r.u8("Building.can_burn")?,
        annexes: <[BuildingAnnex; 4]>::read(r, "Building.annexes")?,
        head_unit: r.i16("Building.head_unit")?,
        transform_unit: r.i16("Building.transform_unit")?,
        transform_sound: r.i16("Building.transform_sound")?,
        construction_sound: r.i16("Building.construction_sound")?,
        garrison_type: r.u8("Building.garrison_type")?,
        garrison_heal_rate: r.f32("Building.garrison_heal_rate")?,
        garrison_repair_rate: r.f32("Building.garrison_repair_rate")?,
        pile_unit: r.i16("Building.pile_unit")?,
        looting_table: <[u8; 6]>::read(r, "Building.looting_table")?,
    })
}

/// One unit, building or object, as one civilisation has it. `kind` is the
/// type byte: 10 scenery, 15 trees, 20 flags, 30 moving, 40 working, 50
/// fighting, 60 missiles, 70 trainable, 80 buildings.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unit {
    pub kind: u8,
    pub id: i16,
    pub language_dll_name: i16,
    pub language_dll_creation: i16,
    pub class: i16,
    pub standing_graphic: [i16; 2],
    pub dying_graphic: i16,
    pub undead_graphic: i16,
    pub undead_mode: u8,
    pub hit_points: i16,
    pub line_of_sight: f32,
    pub garrison_capacity: u8,
    pub collision_size: [f32; 3],
    pub train_sound: i16,
    pub damage_sound: i16,
    pub dead_unit_id: i16,
    pub sort_number: u8,
    pub can_be_built_on: u8,
    pub icon_id: i16,
    pub hide_in_editor: u8,
    pub old_portrait_pict: i16,
    pub enabled: u8,
    pub disabled: u8,
    pub placement_side_terrain: [i16; 2],
    pub placement_terrain: [i16; 2],
    pub clearance_size: [f32; 2],
    pub hill_mode: u8,
    pub fog_visibility: u8,
    pub terrain_restriction: i16,
    pub fly_mode: u8,
    pub resource_capacity: i16,
    pub resource_decay: f32,
    pub blast_defense_level: u8,
    pub combat_level: u8,
    pub interaction_mode: u8,
    pub minimap_mode: u8,
    pub interface_kind: u8,
    pub multiple_attribute_mode: f32,
    pub minimap_color: u8,
    pub language_dll_help: i32,
    pub language_dll_hotkey_text: i32,
    pub hotkey: i32,
    pub recyclable: u8,
    pub enable_auto_gather: u8,
    pub create_doppelganger_on_death: u8,
    pub resource_gather_group: u8,
    pub occlusion_mode: u8,
    pub obstruction_type: u8,
    pub obstruction_class: u8,
    pub selection_effect: u8,
    pub editor_selection_colour: u8,
    pub outline_size: [f32; 3],
    pub resource_storages: [ResourceStorage; 3],
    pub damage_graphics: Vec<DamageGraphic>,
    pub selection_sound: i16,
    pub dying_sound: i16,
    pub old_attack_reaction: u8,
    pub convert_terrain: u8,
    pub name: String,
    pub copy_id: i16,
    pub base_id: i16,
    pub speed: f32,
    pub moving: Option<DeadFish>,
    pub working: Option<Bird>,
    pub combat: Option<Combat>,
    pub projectile: Option<Projectile>,
    pub creatable: Option<Creatable>,
    pub building: Option<Building>,
}

/// Unit kinds, by the type byte.
const FLAG: u8 = 20;
const DEAD_FISH: u8 = 30;
const BIRD: u8 = 40;
const COMBATANT: u8 = 50;
const PROJECTILE: u8 = 60;
const CREATABLE: u8 = 70;
const BUILDING: u8 = 80;
const AOE_TREES: u8 = 90;

fn read_unit(r: &mut Reader<'_>) -> Result<Unit> {
    let kind = r.u8("Unit.kind")?;
    let name_len = r.i16("Unit.name_length")?;
    let name_len = r.count(i64::from(name_len), "Unit.name_length")?;
    let mut u = Unit {
        kind,
        id: r.i16("Unit.id")?,
        language_dll_name: r.i16("Unit.language_dll_name")?,
        language_dll_creation: r.i16("Unit.language_dll_creation")?,
        class: r.i16("Unit.class")?,
        standing_graphic: <[i16; 2]>::read(r, "Unit.standing_graphic")?,
        dying_graphic: r.i16("Unit.dying_graphic")?,
        undead_graphic: r.i16("Unit.undead_graphic")?,
        undead_mode: r.u8("Unit.undead_mode")?,
        hit_points: r.i16("Unit.hit_points")?,
        line_of_sight: r.f32("Unit.line_of_sight")?,
        garrison_capacity: r.u8("Unit.garrison_capacity")?,
        collision_size: <[f32; 3]>::read(r, "Unit.collision_size")?,
        train_sound: r.i16("Unit.train_sound")?,
        damage_sound: r.i16("Unit.damage_sound")?,
        dead_unit_id: r.i16("Unit.dead_unit_id")?,
        sort_number: r.u8("Unit.sort_number")?,
        can_be_built_on: r.u8("Unit.can_be_built_on")?,
        icon_id: r.i16("Unit.icon_id")?,
        hide_in_editor: r.u8("Unit.hide_in_editor")?,
        old_portrait_pict: r.i16("Unit.old_portrait_pict")?,
        enabled: r.u8("Unit.enabled")?,
        disabled: r.u8("Unit.disabled")?,
        placement_side_terrain: <[i16; 2]>::read(r, "Unit.placement_side_terrain")?,
        placement_terrain: <[i16; 2]>::read(r, "Unit.placement_terrain")?,
        clearance_size: <[f32; 2]>::read(r, "Unit.clearance_size")?,
        hill_mode: r.u8("Unit.hill_mode")?,
        fog_visibility: r.u8("Unit.fog_visibility")?,
        terrain_restriction: r.i16("Unit.terrain_restriction")?,
        fly_mode: r.u8("Unit.fly_mode")?,
        resource_capacity: r.i16("Unit.resource_capacity")?,
        resource_decay: r.f32("Unit.resource_decay")?,
        blast_defense_level: r.u8("Unit.blast_defense_level")?,
        combat_level: r.u8("Unit.combat_level")?,
        interaction_mode: r.u8("Unit.interaction_mode")?,
        minimap_mode: r.u8("Unit.minimap_mode")?,
        interface_kind: r.u8("Unit.interface_kind")?,
        multiple_attribute_mode: r.f32("Unit.multiple_attribute_mode")?,
        minimap_color: r.u8("Unit.minimap_color")?,
        language_dll_help: r.i32("Unit.language_dll_help")?,
        language_dll_hotkey_text: r.i32("Unit.language_dll_hotkey_text")?,
        hotkey: r.i32("Unit.hotkey")?,
        recyclable: r.u8("Unit.recyclable")?,
        enable_auto_gather: r.u8("Unit.enable_auto_gather")?,
        create_doppelganger_on_death: r.u8("Unit.create_doppelganger_on_death")?,
        resource_gather_group: r.u8("Unit.resource_gather_group")?,
        occlusion_mode: r.u8("Unit.occlusion_mode")?,
        obstruction_type: r.u8("Unit.obstruction_type")?,
        obstruction_class: r.u8("Unit.obstruction_class")?,
        selection_effect: r.u8("Unit.selection_effect")?,
        editor_selection_colour: r.u8("Unit.editor_selection_colour")?,
        outline_size: <[f32; 3]>::read(r, "Unit.outline_size")?,
        resource_storages: <[ResourceStorage; 3]>::read(r, "Unit.resource_storages")?,
        ..Unit::default()
    };
    let damage_graphics = r.u8("Unit.damage_graphic_count")?;
    u.damage_graphics = r.array(usize::from(damage_graphics), |r| {
        DamageGraphic::read(r, "Unit.damage_graphic")
    })?;
    u.selection_sound = r.i16("Unit.selection_sound")?;
    u.dying_sound = r.i16("Unit.dying_sound")?;
    u.old_attack_reaction = r.u8("Unit.old_attack_reaction")?;
    u.convert_terrain = r.u8("Unit.convert_terrain")?;
    u.name = name(r, name_len, "Unit.name")?;
    u.copy_id = r.i16("Unit.copy_id")?;
    u.base_id = r.i16("Unit.base_id")?;
    if kind == AOE_TREES || kind < FLAG {
        return Ok(u);
    }
    u.speed = r.f32("Unit.speed")?;
    if kind >= DEAD_FISH {
        u.moving = Some(DeadFish::read(r, "Unit.moving")?);
    }
    if kind >= BIRD {
        u.working = Some(Bird::read(r, "Unit.working")?);
    }
    if kind >= COMBATANT {
        u.combat = Some(read_combat(r)?);
    }
    if kind == PROJECTILE {
        u.projectile = Some(Projectile::read(r, "Unit.projectile")?);
    }
    if kind >= CREATABLE {
        u.creatable = Some(read_creatable(r)?);
    }
    if kind == BUILDING {
        u.building = Some(read_building(r)?);
    }
    Ok(u)
}

/// A civilisation: its start resources and its copy of every unit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Civ {
    pub player_type: u8,
    pub name: String,
    pub tech_tree_id: i16,
    pub team_bonus_id: i16,
    /// The player resource slots at the start.
    pub resources: Vec<f32>,
    pub icon_set: u8,
    /// Indexed by unit id; `None` where this civilisation lacks the unit.
    pub units: Vec<Option<Unit>>,
}

/// The civilisations.
pub fn read_civs(r: &mut Reader<'_>) -> Result<Vec<Civ>> {
    let n = r.i16("civ_count")?;
    let n = r.count(i64::from(n), "civ_count")?;
    r.array(n, |r| {
        let player_type = r.u8("Civ.player_type")?;
        let name = name(r, 20, "Civ.name")?;
        let resource_count = r.i16("Civ.resource_count")?;
        let resource_count = r.count(i64::from(resource_count), "Civ.resource_count")?;
        let tech_tree_id = r.i16("Civ.tech_tree_id")?;
        let team_bonus_id = r.i16("Civ.team_bonus_id")?;
        let resources = r.array(resource_count, |r| r.f32("Civ.resource"))?;
        let icon_set = r.u8("Civ.icon_set")?;
        let unit_count = r.i16("Civ.unit_count")?;
        let unit_count = r.count(i64::from(unit_count), "Civ.unit_count")?;
        let pointers = r.array(unit_count, |r| r.i32("Civ.unit pointer"))?;
        let units = pointers
            .into_iter()
            .map(|p| {
                if p == 0 {
                    Ok(None)
                } else {
                    read_unit(r).map(Some)
                }
            })
            .collect::<Result<Vec<_>>>()?;
        Ok(Civ {
            player_type,
            name,
            tech_tree_id,
            team_bonus_id,
            resources,
            icon_set,
            units,
        })
    })
}
