//! Unit headers, and civilisations with their units.

use crate::reader::{ErrorKind, Field, Reader, Result};
use crate::record;

record! {
    /// A task a unit can carry out: gather, build, attack and so on.
    pub struct UnitCommand {
        pub command_used: i16,
        pub command_id: i16,
        pub is_default: i8,
        pub kind: i16,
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
        pub search_mode: i8,
        pub search_time: f32,
        pub enable_targeting: i8,
        pub combat_level_flag: i8,
        pub gather_type: i16,
        pub work_mode2: i16,
        pub owner_type: i8,
        pub carry_check: i8,
        pub state_build: i8,
        pub move_sprite_id: i16,
        pub proceed_sprite_id: i16,
        pub work_sprite_id: i16,
        pub carry_sprite_id: i16,
        pub resource_gather_sound_id: i16,
        pub resource_deposit_sound_id: i16,
        pub wwise_resource_gather_sound_id: u32,
        pub wwise_resource_deposit_sound_id: u32,
        pub enabled: i16,
    }
}

fn commands(r: &mut Reader<'_>, count: u16) -> Result<Vec<UnitCommand>> {
    r.array(usize::from(count), |r| UnitCommand::read(r, "UnitCommand"))
}

/// The tasks shared by all civilisations' copies of each unit; `None` where
/// the unit does not exist.
pub fn read_unit_headers(r: &mut Reader<'_>) -> Result<Vec<Option<Vec<UnitCommand>>>> {
    let n = r.u32("unit_count")?;
    let n = r.count(i64::from(n), "unit_count")?;
    r.array(n, |r| {
        if r.u8("UnitHeader.exists")? == 0 {
            return Ok(None);
        }
        let count = r.u16("UnitHeader.unit_command_count")?;
        commands(r, count).map(Some)
    })
}

record! {
    /// A resource a unit holds or gives.
    pub struct ResourceStorage {
        pub kind: i16,
        pub amount: f32,
        pub used_mode: i8,
    }
}

record! {
    /// A graphic drawn over a damaged unit.
    pub struct DamageGraphic {
        pub graphic_id: i16,
        pub damage_percent: i8,
        pub old_apply_mode: i8,
        pub apply_mode: i8,
    }
}

record! {
    /// The fixed start of every unit.
    pub struct ObjectHead {
        pub id0: i16,
        pub language_dll_name: u32,
        pub language_dll_creation: u32,
        pub unit_class: i16,
        pub idle_graphic0: i16,
        pub idle_graphic1: i16,
        pub dying_graphic: i16,
        pub undead_graphic: i16,
        pub death_mode: i8,
        pub hit_points: i16,
        pub line_of_sight: f32,
        pub garrison_capacity: i8,
        pub radius_x: f32,
        pub radius_y: f32,
        pub radius_z: f32,
        pub train_sound_id: i16,
        pub damage_sound_id: i16,
        pub dead_unit_id: i16,
        pub blood_unit_id: i16,
        pub placement_mode: i8,
        pub can_be_built_on: i8,
        pub icon_id: i16,
        pub hidden_in_editor: i8,
        pub old_portrait_icon_id: i16,
        pub enabled: i8,
        pub disabled: i8,
        pub placement_side_terrain0: i16,
        pub placement_side_terrain1: i16,
        pub placement_terrain0: i16,
        pub placement_terrain1: i16,
        pub clearance_size_x: f32,
        pub clearance_size_y: f32,
        pub elevation_mode: i8,
        pub visible_in_fog: i8,
        pub terrain_restriction: i16,
        pub fly_mode: i8,
        pub resource_capacity: i16,
        pub resource_decay: f32,
        pub blast_defense_level: i8,
        pub combat_level: i8,
        pub interaction_mode: i8,
        pub map_draw_level: i8,
        pub unit_level: i8,
        pub attack_reaction: f32,
        pub minimap_color: i8,
        pub language_dll_help: i32,
        pub language_dll_hotkey_text: i32,
        pub hot_keys: i32,
        pub recyclable: i8,
        pub enable_auto_gather: i8,
        pub doppelgaenger_on_death: i8,
        pub resource_gather_drop: i8,
        pub occlusion_mode: u8,
        pub obstruction_type: i8,
        pub obstruction_class: i8,
        pub selection_effect: i8,
        pub editor_selection_color: u8,
        pub selection_shape_x: f32,
        pub selection_shape_y: f32,
        pub selection_shape_z: f32,
        pub scenario_trigger_data0: u32,
        pub scenario_trigger_data1: u32,
        pub resource_storage: [ResourceStorage; 3],
        pub damage_graphic_count: i8,
    }
}

record! {
    /// The end of every unit, after its damage graphics.
    pub struct ObjectTail {
        pub selection_sound_id: i16,
        pub dying_sound_id: i16,
        pub wwise_creation_sound_id: u32,
        pub wwise_damage_sound_id: u32,
        pub wwise_selection_sound_id: u32,
        pub wwise_dying_sound_id: u32,
        pub old_attack_mode: i8,
        pub convert_terrain: i8,
        pub name: String,
        pub id1: i16,
        pub id2: i16,
    }
}

/// What every unit has.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnitObject {
    pub head: ObjectHead,
    pub damage_graphics: Vec<DamageGraphic>,
    pub tail: ObjectTail,
}

record! {
    /// What moving units add.
    pub struct MovingPart {
        pub move_graphics: i16,
        pub run_graphics: i16,
        pub turn_speed: f32,
        pub old_size_class: i8,
        pub trail_unit_id: i16,
        pub trail_options: u8,
        pub trail_spacing: f32,
        pub old_move_algorithm: i8,
        pub turn_radius: f32,
        pub turn_radius_speed: f32,
        pub max_yaw_per_sec_moving: f32,
        pub stationary_yaw_revolution_time: f32,
        pub max_yaw_per_sec_stationary: f32,
        pub min_collision_size_multiplier: f32,
    }
}

record! {
    /// The start of what acting units add, up to their drop sites.
    pub struct ActionHead {
        pub default_task_id: i16,
        pub search_radius: f32,
        pub work_rate: f32,
        pub drop_sites_count: i16,
    }
}

record! {
    /// The rest of what acting units add, up to their tasks.
    pub struct ActionTail {
        pub task_group: i8,
        pub command_sound_id: i16,
        pub stop_sound_id: i16,
        pub wwise_command_sound_id: u32,
        pub wwise_stop_sound_id: u32,
        pub run_pattern: i8,
        pub unit_command_count: u16,
    }
}

/// What acting units add.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ActionPart {
    pub head: ActionHead,
    pub drop_sites: Vec<i16>,
    pub tail: ActionTail,
    pub commands: Vec<UnitCommand>,
}

record! {
    /// An attack or armour value against one class.
    pub struct HitType {
        pub class: i16,
        pub amount: i16,
    }
}

record! {
    /// The rest of what fighting units add, after attacks and armours.
    pub struct CombatTail {
        pub boundary_id: i16,
        pub bonus_damage_resistance: f32,
        pub weapon_range_max: f32,
        pub blast_range: f32,
        pub attack_speed: f32,
        pub projectile_id0: i16,
        pub accuracy: i16,
        pub break_off_combat: i8,
        pub frame_delay: i16,
        pub weapon_offset: [f32; 3],
        pub blast_level_offence: u8,
        pub weapon_range_min: f32,
        pub accuracy_dispersion: f32,
        pub attack_sprite_id: i16,
        pub melee_armor_displayed: i16,
        pub attack_displayed: i16,
        pub range_displayed: f32,
        pub reload_time_displayed: f32,
        pub blast_damage: f32,
        pub damage_reflection: f32,
        pub friendly_fire_damage: f32,
        pub interrupt_frame: i16,
        pub garrison_firepower: f32,
        pub attack_graphic2: i16,
    }
}

/// What fighting units and projectiles add.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CombatPart {
    pub default_armor: i16,
    pub attacks: Vec<HitType>,
    pub armors: Vec<HitType>,
    pub tail: CombatTail,
}

record! {
    /// What projectiles add.
    pub struct MissilePart {
        pub projectile_type: i8,
        pub smart_mode: i8,
        pub drop_animation_mode: i8,
        pub penetration_mode: i8,
        pub area_of_effect_special: i8,
        pub projectile_arc: f32,
    }
}

record! {
    /// One resource of a unit's cost.
    pub struct ResourceCost {
        pub kind: i16,
        pub amount: i16,
        pub enabled: i16,
    }
}

record! {
    /// The start of what trainable units add, up to their train locations.
    pub struct CreatableHead {
        pub resource_cost: [ResourceCost; 3],
        pub train_location_count: i16,
    }
}

record! {
    /// A building (or unit) that trains this unit, with its own time and button.
    /// DE lists several for units trained in more than one building.
    pub struct TrainLocation {
        pub train_time: i16,
        /// Unit id of the building; -1 for an unused slot.
        pub building_id: i16,
        pub button_id: i8,
        pub hotkey_id: i32,
    }
}

record! {
    /// The rest of what trainable units add.
    pub struct CreatableTail {
        pub rear_attack_modifier: f32,
        pub flank_attack_modifier: f32,
        pub creatable_type: u8,
        pub hero_mode: i8,
        pub garrison_graphic: i32,
        pub spawn_graphic_id: i16,
        pub upgrade_graphic_id: i16,
        pub hero_glow_graphic_id: i16,
        pub idle_attack_graphic: i16,
        pub max_charge: f32,
        pub charge_regen_rate: f32,
        pub charge_event: i16,
        pub charge_type: i16,
        pub charge_target: i16,
        pub charge_projectile_unit: i32,
        pub attack_priority: u8,
        pub invulnerability_level: f32,
        pub button_icon_id: i16,
        pub button_short_tooltip_id: i32,
        pub button_extended_tooltip_id: i32,
        pub button_hotkey_action: i16,
        pub min_conversion_time_mod: f32,
        pub max_conversion_time_mod: f32,
        pub conversion_chance_mod: f32,
        pub projectile_min_count: f32,
        pub projectile_max_count: i8,
        pub projectile_spawning_area_width: f32,
        pub projectile_spawning_area_length: f32,
        pub projectile_spawning_area_randomness: f32,
        pub projectile_id1: i32,
        pub special_graphic_id: i32,
        pub special_activation: i8,
        pub pierce_armor_displayed: i16,
    }
}

/// What trainable units add.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CreatablePart {
    pub head: CreatableHead,
    pub train_locations: Vec<TrainLocation>,
    pub tail: CreatableTail,
}

impl CreatablePart {
    /// The train locations in use (a building id of -1 marks an unused slot).
    pub fn locations(&self) -> impl Iterator<Item = &TrainLocation> {
        self.train_locations.iter().filter(|l| l.building_id >= 0)
    }

    /// The first train location in use: its time is the unit's train time.
    pub fn first_location(&self) -> Option<&TrainLocation> {
        self.locations().next()
    }
}

record! {
    /// A unit placed with a building.
    pub struct BuildingAnnex {
        pub unit_id: i16,
        pub misplaced0: f32,
        pub misplaced1: f32,
    }
}

record! {
    /// What buildings add.
    pub struct BuildingPart {
        pub construction_graphic_id: i16,
        pub snow_graphic_id: i16,
        pub destruction_graphic_id: i16,
        pub destruction_rubble_graphic_id: i16,
        pub research_graphic_id: i16,
        pub research_complete_graphic_id: i16,
        pub adjacent_mode: i8,
        pub graphics_angle: i16,
        pub disappears_when_built: i8,
        pub stack_unit_id: i16,
        pub foundation_terrain_id: i16,
        pub old_overlay_id: i16,
        pub research_id: i16,
        pub can_burn: i8,
        pub building_annex: [BuildingAnnex; 4],
        pub head_unit_id: i16,
        pub transform_unit_id: i16,
        pub transform_sound_id: i16,
        pub construction_sound_id: i16,
        pub wwise_construction_sound_id: u32,
        pub wwise_transform_sound_id: u32,
        pub garrison_type: i8,
        pub garrison_heal_rate: f32,
        pub garrison_repair_rate: f32,
        pub salvage_unit_id: i16,
        pub salvage_attributes: [i8; 6],
    }
}

/// A unit as one civilisation has it. The parts present depend on its type:
/// 10 object, 20 animated, 25 doppelganger, 30 moving, 40 action,
/// 60 projectile, 70 creatable, 80 building, 90 tree.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unit {
    pub unit_type: i8,
    pub object: UnitObject,
    /// From type 20.
    pub speed: Option<f32>,
    /// From type 30.
    pub moving: Option<MovingPart>,
    /// From type 40.
    pub action: Option<ActionPart>,
    /// From type 60.
    pub combat: Option<CombatPart>,
    /// Type 60 only.
    pub missile: Option<MissilePart>,
    /// From type 70.
    pub creatable: Option<CreatablePart>,
    /// Type 80.
    pub building: Option<BuildingPart>,
}

fn read_unit(r: &mut Reader<'_>) -> Result<Unit> {
    let unit_type = r.i8("unit type")?;
    if ![10, 20, 25, 30, 40, 60, 70, 80, 90].contains(&unit_type) {
        return Err(r.error("unit type", ErrorKind::Invalid(i64::from(unit_type))));
    }
    let head = ObjectHead::read(r, "ObjectHead")?;
    let damage = usize::try_from(head.damage_graphic_count).unwrap_or(0);
    let object = UnitObject {
        damage_graphics: r.array(damage, |r| DamageGraphic::read(r, "DamageGraphic"))?,
        head,
        tail: ObjectTail::read(r, "ObjectTail")?,
    };
    let at_least = |t: i8| unit_type >= t && unit_type != 90;
    let speed = if at_least(20) {
        Some(r.f32("speed")?)
    } else {
        None
    };
    let moving = if at_least(30) {
        Some(MovingPart::read(r, "MovingPart")?)
    } else {
        None
    };
    let action = if at_least(40) {
        let head = ActionHead::read(r, "ActionHead")?;
        let drops = r.count(
            i64::from(head.drop_sites_count),
            "ActionHead.drop_sites_count",
        )?;
        let drop_sites = r.array(drops, |r| r.i16("drop site"))?;
        let tail = ActionTail::read(r, "ActionTail")?;
        let commands = commands(r, tail.unit_command_count)?;
        Some(ActionPart {
            head,
            drop_sites,
            tail,
            commands,
        })
    } else {
        None
    };
    let combat = if at_least(60) {
        let default_armor = r.i16("default_armor")?;
        let attack_count = r.u16("attack_count")?;
        let attacks = r.array(usize::from(attack_count), |r| HitType::read(r, "attack"))?;
        let armor_count = r.u16("armor_count")?;
        let armors = r.array(usize::from(armor_count), |r| HitType::read(r, "armour"))?;
        Some(CombatPart {
            default_armor,
            attacks,
            armors,
            tail: CombatTail::read(r, "CombatTail")?,
        })
    } else {
        None
    };
    let missile = if unit_type == 60 {
        Some(MissilePart::read(r, "MissilePart")?)
    } else {
        None
    };
    let creatable = if at_least(70) {
        let head = CreatableHead::read(r, "CreatableHead")?;
        let count = usize::try_from(head.train_location_count).unwrap_or(0);
        Some(CreatablePart {
            head,
            train_locations: r.array(count, |r| TrainLocation::read(r, "TrainLocation"))?,
            tail: CreatableTail::read(r, "CreatableTail")?,
        })
    } else {
        None
    };
    let building = if unit_type == 80 {
        Some(BuildingPart::read(r, "BuildingPart")?)
    } else {
        None
    };
    Ok(Unit {
        unit_type,
        object,
        speed,
        moving,
        action,
        combat,
        missile,
        creatable,
        building,
    })
}

/// A civilisation: its starting resources and its copy of every unit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Civ {
    pub player_type: i8,
    pub name: String,
    pub tech_tree_id: i16,
    pub team_bonus_id: i16,
    pub resources: Vec<f32>,
    pub icon_set: i8,
    /// Indexed by unit id; `None` where the civilisation lacks the unit.
    pub units: Vec<Option<Unit>>,
}

/// The civilisations.
pub fn read_civs(r: &mut Reader<'_>) -> Result<Vec<Civ>> {
    let n = r.u16("civ_count")?;
    r.array(usize::from(n), |r| {
        let player_type = r.i8("Civ.player_type")?;
        let name = r.string("Civ.name")?;
        let resource_count = r.u16("Civ.resources_count")?;
        let tech_tree_id = r.i16("Civ.tech_tree_id")?;
        let team_bonus_id = r.i16("Civ.team_bonus_id")?;
        let resources = r.array(usize::from(resource_count), |r| r.f32("Civ.resources"))?;
        let icon_set = r.i8("Civ.icon_set")?;
        let unit_count = r.u16("Civ.unit_count")?;
        let offsets = r.array(usize::from(unit_count), |r| r.i32("Civ.unit_offsets"))?;
        let units = offsets
            .into_iter()
            .map(|offset| {
                if offset > 0 {
                    read_unit(r).map(Some)
                } else {
                    Ok(None)
                }
            })
            .collect::<Result<_>>()?;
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

#[cfg(test)]
mod tests {
    use super::{
        ActionHead, ActionTail, CombatTail, CreatableHead, CreatableTail, MovingPart, ObjectHead,
        UnitCommand, read_civs, read_unit_headers,
    };
    use crate::dat::bytes::Bytes;
    use crate::reader::{Field, Reader};

    /// The size of a record without strings, read from zeros.
    fn size<T: Field>() -> usize {
        let zeros = [0; 4096];
        let mut r = Reader::new(&zeros);
        T::read(&mut r, "zeros").unwrap();
        r.offset()
    }

    #[test]
    fn absent_unit_headers_stop_after_the_flag() {
        let b = Bytes::default()
            .i32(2)
            .i8(0)
            .i8(1)
            .i16(1)
            .zeros(size::<UnitCommand>());
        let mut r = Reader::new(&b.0);
        let headers = read_unit_headers(&mut r).unwrap();
        assert!(headers[0].is_none());
        assert_eq!(headers[1].as_ref().unwrap().len(), 1);
        assert_eq!(r.remaining(), 0);
    }

    fn object(b: Bytes, id: i16, name: &str) -> Bytes {
        let mut b = b.i16(id).zeros(size::<ObjectHead>() - 3).i8(0); // no damage graphics
        b = b.zeros(2 + 2 + 4 * 4 + 1 + 1).string(name).i16(id).i16(id);
        b
    }

    fn villager(b: Bytes) -> Bytes {
        let mut b = object(b.i8(70), 83, "VMBAS").f32(0.8);
        b = b.zeros(size::<MovingPart>());
        b = b.zeros(size::<ActionHead>() - 2).i16(2).i16(109).i16(621); // two drop sites
        b = b
            .zeros(size::<ActionTail>() - 2)
            .i16(1)
            .zeros(size::<UnitCommand>());
        b = b.i16(0).i16(1).i16(4).i16(3).i16(1).i16(0).i16(0); // armour, one attack, one armour
        b = b.zeros(size::<CombatTail>());
        b = b.zeros(size::<CreatableHead>() - 2).i16(3); // three train locations
        b = b.i16(25).i16(109).i8(1).i32(0); // town centre, 25 s
        b = b.i16(30).i16(-1).i8(2).i32(0); // unused slot
        b = b.i16(20).i16(1251).i8(3).i32(0); // a second building, 20 s
        b.zeros(size::<CreatableTail>())
    }

    #[test]
    fn civilisations_hold_their_units_by_type() {
        let mut b = Bytes::default()
            .i16(1)
            .i8(1)
            .string("British")
            .i16(2) // resources
            .i16(1)
            .i16(2)
            .f32(200.0)
            .f32(200.0)
            .i8(1)
            .i16(3) // units
            .i32(1)
            .i32(0)
            .i32(1);
        b = object(b.i8(10), 0, "FLAG");
        b = villager(b);
        let mut r = Reader::new(&b.0);
        let civs = read_civs(&mut r).unwrap();
        assert_eq!(r.remaining(), 0, "every byte read");
        let civ = &civs[0];
        assert_eq!((civ.name.as_str(), civ.resources.len()), ("British", 2));
        assert_eq!(civ.units.len(), 3);
        assert_eq!(civ.units[0].as_ref().unwrap().object.tail.name, "FLAG");
        assert!(civ.units[1].is_none());
        let villager = civ.units[2].as_ref().unwrap();
        assert_eq!(
            (villager.unit_type, villager.object.tail.name.as_str()),
            (70, "VMBAS")
        );
        assert_eq!(villager.speed, Some(0.8));
        assert_eq!(villager.action.as_ref().unwrap().drop_sites, vec![109, 621]);
        let combat = villager.combat.as_ref().unwrap();
        assert_eq!((combat.attacks.len(), combat.armors.len()), (1, 1));
        let creatable = villager.creatable.as_ref().unwrap();
        assert_eq!(creatable.train_locations.len(), 3);
        let used: Vec<(i16, i16)> = creatable
            .locations()
            .map(|l| (l.building_id, l.train_time))
            .collect();
        assert_eq!(used, vec![(109, 25), (1251, 20)]);
        assert_eq!(creatable.first_location().map(|l| l.building_id), Some(109));
        assert!(villager.building.is_none());
    }

    #[test]
    fn unknown_unit_types_are_errors() {
        let b = Bytes::default()
            .i16(1)
            .i8(1)
            .string("x")
            .i16(0)
            .i16(0)
            .i16(0)
            .i8(0)
            .i16(1)
            .i32(1)
            .i8(55);
        let e = read_civs(&mut Reader::new(&b.0)).unwrap_err();
        assert!(e.to_string().contains("unit type"), "{e}");
    }
}
