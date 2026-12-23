//! What each difficulty level changes, as The Age of Kings' AI scripts do:
//! the `.per` rules in `gamedata.drs` (the "petersen" files), under their
//! `DIFFICULTY-*` loads and `difficulty` facts.

use oar_sim::Difficulty;

/// The ages, as counted by the rules below.
pub const DARK: u8 = 0;
pub const FEUDAL: u8 = 1;
pub const CASTLE: u8 = 2;
pub const IMPERIAL: u8 = 3;

/// The techs that start the ages after the Dark Age, in order.
pub const AGES: [&str; 3] = ["feudal_age", "castle_age", "imperial_age"];

/// What a level does.
pub struct Level {
    /// `unit-max`: military units are trained below this population, at the
    /// 200 population limit.
    pub unit_max: u32,
    /// `sn-percent-enemy-sighted-response`: the share of soldiers that answer
    /// an enemy seen at home.
    pub response: usize,
    /// The attack waves (`t-attackgroup`): seconds between two, and the game
    /// time and age they start at.
    pub wave_every: u64,
    pub wave_after: u64,
    pub wave_age: u8,
    /// Whether the waves wait for every human player to be in the Castle Age.
    pub waves_wait_for_humans: bool,
    /// Easiest attacks with one soldier in a hundred; the others with all.
    pub wave_percent: usize,
    /// Houses are built only below this many soldiers.
    pub houses_below: usize,
}

pub fn level(difficulty: Difficulty) -> Level {
    let easiest = Level {
        unit_max: 130,
        response: 10,
        wave_every: 900,
        wave_after: 1800,
        wave_age: DARK,
        waves_wait_for_humans: true,
        wave_percent: 1,
        houses_below: 10,
    };
    match difficulty {
        Difficulty::Easiest => easiest,
        Difficulty::Easy => Level {
            response: 25,
            wave_every: 600,
            wave_after: 1200,
            wave_percent: 100,
            houses_below: 20,
            ..easiest
        },
        Difficulty::Moderate => Level {
            unit_max: 160,
            response: 75,
            wave_every: 300,
            wave_after: 0,
            wave_age: CASTLE,
            waves_wait_for_humans: false,
            wave_percent: 100,
            houses_below: usize::MAX,
        },
        Difficulty::Hard => Level {
            unit_max: 190,
            response: 99,
            wave_every: 120,
            wave_after: 0,
            wave_age: FEUDAL,
            waves_wait_for_humans: false,
            wave_percent: 100,
            houses_below: usize::MAX,
        },
        // Hardest differs from Hard in what it is given, which the
        // simulation does.
        Difficulty::Hardest => level(Difficulty::Hard),
    }
}

/// The lowest level that researches `tech`, for those the scripts gate by
/// difficulty; `None` for a tech the AI never researches. Upgrades of a unit
/// line are not gated.
pub fn researches_from(tech: &str) -> Option<Difficulty> {
    use Difficulty::{Easiest, Hard, Moderate};
    Some(match tech {
        "man_at_arms_222"
        | "long_swordsman_207"
        | "pikeman_197"
        | "elite_skirmisher_98"
        | "crossbow"
        | "light_cavalry_254"
        | "cavalier_209" => Easiest,
        "double_bit_axe"
        | "bow_saw"
        | "horse_collar"
        | "heavy_plow"
        | "wheelbarrow"
        | "gold_mining"
        | "scale_mail_armor"
        | "chain_mail_armor"
        | "scale_barding_armor"
        | "chain_barding_armor"
        | "padded_archer_armor"
        | "leather_archer_armor"
        | "forging"
        | "iron_casting"
        | "fletching"
        | "bodkin_arrow"
        | "arbalest_237" => Moderate,
        "two_man_saw"
        | "crop_rotation"
        | "hand_cart"
        | "gold_shaft_mining"
        | "plate_mail_armor"
        | "plate_barding_armor"
        | "ring_archer_armor"
        | "blast_furnace"
        | "bracer" => Hard,
        _ => return None,
    })
}
