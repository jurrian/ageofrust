//! Save files: a versioned RON text with a flat header, the simulation state
//! and the client state.
//!
//! # Adding format N+1
//!
//! 1. Copy `schema.rs` to `v<N>.rs` and never edit that copy again.
//! 2. Change `schema.rs` to the new shape and raise `SAVE_FORMAT`.
//! 3. Add a migration from the typed `v<N>` structs to the current schema, and
//!    a `v<N>` arm in `from_text`.
//! 4. Add a fixture save of the old format that must keep loading.
//! 5. Add a changelog line.
//!
//! The fixture test writes the current-format fixture back and compares it
//! byte for byte, so it catches a change of shape (a field added, removed or
//! renamed). It cannot catch a change of meaning with the same shape, such as
//! a value that now counts in other units: review must catch that.

pub mod compat;
pub mod schema;
mod sim;
mod v1;
mod v10;
mod v11;
mod v12;
mod v13;
mod v14;
mod v15;
mod v16;
mod v17;
mod v2;
mod v3;
mod v4;
mod v5;
mod v6;
mod v7;
mod v8;
mod v9;

use std::fmt;

use oar_core::Checksum;
use serde::{Deserialize, Serialize};

pub use compat::{Compat, check};
pub use schema::*;

/// The save file format written by this game.
pub const SAVE_FORMAT: u32 = 18;
/// The game version, written into every save.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// What a save list needs, read without parsing the rest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    pub format: u32,
    pub version: String,
    pub name: String,
    pub saved_at: u64,
    pub tick: u64,
    /// The rules the game is played by: `aok` or `de`. A save from before
    /// rulesets existed has none, and is a Definitive Edition game.
    #[serde(default = "de_ruleset")]
    pub ruleset: String,
}

/// What a save without a ruleset is: the only data there was, DE's.
fn de_ruleset() -> String {
    oar_data::Ruleset::BEFORE_RULESETS.id().to_string()
}

/// A whole save file. The header fields come first and are flat so `peek`
/// can read just them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SaveFile {
    pub format: u32,
    pub version: String,
    pub name: String,
    pub saved_at: u64,
    pub tick: u64,
    /// The rules the game is played by: `aok` or `de`.
    pub ruleset: String,
    pub data: Checksum,
    pub state: Checksum,
    pub sim: SimSave,
    pub client: ClientSave,
}

impl SaveFile {
    pub fn header(&self) -> Header {
        Header {
            format: self.format,
            version: self.version.clone(),
            name: self.name.clone(),
            saved_at: self.saved_at,
            tick: self.tick,
            ruleset: self.ruleset.clone(),
        }
    }
}

/// Why a save could not be read or used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SaveError {
    Parse(String),
    Unsupported {
        format: u32,
    },
    TooNew {
        format: u32,
    },
    UnknownName {
        kind: &'static str,
        name: String,
    },
    /// Made under the rules of one game and loaded under another's.
    WrongRuleset {
        saved: String,
        running: String,
    },
    Invalid(String),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::Parse(e) => write!(f, "The save file could not be read: {e}"),
            SaveError::Unsupported { format } => {
                write!(f, "Save format {format} is no longer supported.")
            }
            SaveError::TooNew { format } => write!(
                f,
                "This save uses format {format}, which is newer than this game understands."
            ),
            SaveError::UnknownName { kind, name } => {
                write!(
                    f,
                    "The save refers to a {kind} called \"{name}\" that this game does not have."
                )
            }
            SaveError::WrongRuleset { saved, running } => write!(
                f,
                "This save was made under the rules of \"{saved}\", and this game is playing the rules of \"{running}\"."
            ),
            SaveError::Invalid(e) => write!(f, "The save is not valid: {e}"),
        }
    }
}

impl std::error::Error for SaveError {}

/// Writes a save as text. Newlines are `\n` on every OS.
pub fn to_text(file: &SaveFile) -> Result<String, SaveError> {
    let config = ron::ser::PrettyConfig::default().new_line("\n");
    ron::ser::to_string_pretty(file, config).map_err(|e| SaveError::Parse(e.to_string()))
}

/// Reads only the header, ignoring the rest of the file.
pub fn peek(text: &str) -> Result<Header, SaveError> {
    ron::from_str(text).map_err(|e| SaveError::Parse(e.to_string()))
}

/// Reads a save, dispatching on its format number.
pub fn from_text(text: &str) -> Result<SaveFile, SaveError> {
    let format = peek(text)?.format;
    let parse_err = |e: ron::error::SpannedError| SaveError::Parse(e.to_string());
    // Each old format is read as itself, then migrated one format at a time.
    if format == SAVE_FORMAT {
        ron::from_str(text).map_err(parse_err)
    } else if format == 1 {
        let old: v1::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 2 {
        let old: v2::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 3 {
        let old: v3::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 4 {
        let old: v4::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 5 {
        let old: v5::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 6 {
        let old: v6::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 7 {
        let old: v7::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 8 {
        let old: v8::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 9 {
        let old: v9::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 10 {
        let old: v10::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 11 {
        let old: v11::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 12 {
        let old: v12::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate()
            .migrate())
    } else if format == 13 {
        let old: v13::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old.migrate().migrate().migrate().migrate().migrate())
    } else if format == 14 {
        let old: v14::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old.migrate().migrate().migrate().migrate())
    } else if format == 15 {
        let old: v15::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old.migrate().migrate().migrate())
    } else if format == 16 {
        let old: v16::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old.migrate().migrate())
    } else if format == 17 {
        let old: v17::SaveFile = ron::from_str(text).map_err(parse_err)?;
        Ok(old.migrate())
    } else if format > SAVE_FORMAT {
        Err(SaveError::TooNew { format })
    } else {
        Err(SaveError::Unsupported { format })
    }
}

/// Packs bits as hex, 8 per byte, the first in the top bit.
pub fn pack_bits(bits: &[bool]) -> String {
    bits.chunks(8)
        .map(|chunk| {
            let byte = chunk
                .iter()
                .enumerate()
                .fold(0u8, |b, (i, &on)| b | (u8::from(on) << (7 - i)));
            format!("{byte:02x}")
        })
        .collect()
}

/// Unpacks `len` bits from `pack_bits` text.
pub fn unpack_bits(text: &str, len: usize) -> Result<Vec<bool>, SaveError> {
    if text.len() != len.div_ceil(8) * 2 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(SaveError::Invalid(format!(
            "expected {} hex digits of map flags",
            len.div_ceil(8) * 2
        )));
    }
    let mut bits = Vec::with_capacity(len);
    for i in 0..len {
        let byte = u8::from_str_radix(&text[i / 8 * 2..i / 8 * 2 + 2], 16)
            .map_err(|e| SaveError::Invalid(e.to_string()))?;
        bits.push(byte >> (7 - i % 8) & 1 == 1);
    }
    Ok(bits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(id: u32, task: TaskSave, queue: Vec<ProductionSave>) -> UnitSave {
        UnitSave {
            id,
            owner: Some(1),
            unit_type: "villager".into(),
            pos: [-5, i64::MAX],
            hp: 25,
            supply_left: Some(7),
            carrying: Some((2, -300)),
            cooldown: 3,
            swing: 0,
            stroke: 0,
            construction: Some(i64::MIN),
            task,
            path: vec![[1, -2], [i64::MAX, 0]],
            queue,
            progress: -1,
            decay: Some(7),
            faith: 6_553_600,
            heal_progress: 12_345,
            trade_home: Some(9),
            gather_point: Some([65_536, 131_072]),
            unpacked: true,
            packing: 3,
            attacked: vec![(7, 1), (9, 3)],
            stance: 2,
            auto_target: true,
            home: Some([0, 65_536]),
            work: Some((Some(3), [1, 2])),
            bell: true,
            garrisoned: Vec::new(),
        }
    }

    fn file() -> SaveFile {
        let tasks = [
            TaskSave::Idle,
            TaskSave::Move,
            TaskSave::Gather { site: 4 },
            TaskSave::Deliver {
                site: 4,
                dropsite: 5,
            },
            TaskSave::Attack { target: 6 },
            TaskSave::Garrison { building: 7 },
            TaskSave::Build { site: 7 },
            TaskSave::Convert {
                target: 8,
                elapsed: 262_144,
                remaining: -3,
            },
            TaskSave::Heal { target: 9 },
            TaskSave::Repair { target: 10 },
            TaskSave::Trade { target: 11 },
        ];
        let units = tasks
            .into_iter()
            .enumerate()
            .map(|(i, t)| {
                let queue = if i == 0 {
                    vec![
                        ProductionSave::Unit("villager".into()),
                        ProductionSave::Tech("loom".into()),
                    ]
                } else {
                    vec![]
                };
                unit(i as u32, t, queue)
            })
            .collect();
        SaveFile {
            format: SAVE_FORMAT,
            version: "0.1.0".into(),
            name: "slot one".into(),
            saved_at: 1_700_000_000,
            tick: 42,
            ruleset: "de".into(),
            data: Checksum(u64::MAX),
            state: Checksum(7),
            sim: SimSave {
                tick: 42,
                rng: [1, 2, 3, u64::MAX],
                next_id: 9,
                defeated: vec![false, true],
                stockpiles: vec![[1, 2, 3, 4], [0; 4]],
                players: vec![PlayerSave {
                    civ: "britons".into(),
                    researched: vec!["loom".into()],
                    market: Some(([65_536, 67_501, 85_196], [1, 0, -2])),
                    computer: None,
                }],
                map: MapSave {
                    width: 2,
                    height: 1,
                    terrains: vec!["grass".into()],
                    tiles: vec![0, 0],
                },
                units,
                shots: vec![ShotSave {
                    shooter: 1,
                    target: 2,
                    owner: Some(1),
                    unit_type: "archer".into(),
                    hunting: false,
                    extra: true,
                    missed: true,
                    phase: ShotPhaseSave::Flying {
                        from: [1, 2],
                        aim: [i64::MAX, -3],
                        launched: 5,
                        arrives: 9,
                    },
                }],
            },
            client: ClientSave {
                player: 1,
                ai: vec![2],
                start_units: 3,
                fog: FogSave {
                    width: 2,
                    height: 1,
                    explored: pack_bits(&[true, false]),
                    seen: vec![1, 0],
                },
                camera: [1.5, -2.0, 1.0],
                selected: vec![0, 1],
            },
        }
    }

    #[test]
    fn text_round_trip_is_exact() {
        let f = file();
        assert_eq!(from_text(&to_text(&f).unwrap()).unwrap(), f);
    }

    #[test]
    fn text_has_no_carriage_returns() {
        assert!(!to_text(&file()).unwrap().contains('\r'));
    }

    #[test]
    fn peek_reads_only_the_header() {
        let f = file();
        let text = to_text(&f).unwrap();
        assert_eq!(peek(&text).unwrap(), f.header());
        let start = text.find("sim:").unwrap();
        let garbled = format!("{}sim: \"not a sim\", client: 5)", &text[..start]);
        assert_eq!(peek(&garbled).unwrap(), f.header());
    }

    #[test]
    fn a_newer_format_is_too_new() {
        let newer = SAVE_FORMAT + 1;
        let text =
            format!("(format: {newer}, version: \"9.0.0\", name: \"x\", saved_at: 0, tick: 0)");
        assert_eq!(from_text(&text), Err(SaveError::TooNew { format: newer }));
    }

    #[test]
    fn format_zero_is_unsupported() {
        let text = "(format: 0, version: \"0.0.1\", name: \"x\", saved_at: 0, tick: 0)";
        assert_eq!(from_text(text), Err(SaveError::Unsupported { format: 0 }));
    }

    #[test]
    fn bad_files_are_errors() {
        let valid = to_text(&file()).unwrap();
        assert!(from_text("").is_err());
        assert!(from_text("(").is_err());
        assert!(from_text(&valid[..valid.len() / 2]).is_err());
        assert!(from_text("\0\0\0").is_err());
        let mut f = file();
        f.sim.map.width = 65535;
        f.sim.map.height = 65535;
        f.sim.map.terrains.clear();
        f.sim.map.tiles.clear();
        let huge = to_text(&f).unwrap();
        let parsed = from_text(&huge).unwrap();
        assert_eq!(parsed.sim.map.width, 65535);
        assert!(parsed.sim.map.tiles.is_empty());
    }

    #[test]
    fn a_huge_length_is_an_error_not_a_panic() {
        assert!(unpack_bits("ff", usize::MAX).is_err());
        assert!(unpack_bits("zz", 8).is_err());
    }

    #[test]
    fn bits_round_trip() {
        for len in [0usize, 1, 7, 8, 9, 100] {
            for pattern in 0..3 {
                let bits: Vec<bool> = (0..len)
                    .map(|i| match pattern {
                        0 => false,
                        1 => true,
                        _ => i % 3 == 0,
                    })
                    .collect();
                assert_eq!(unpack_bits(&pack_bits(&bits), len).unwrap(), bits);
            }
        }
        assert_eq!(
            pack_bits(&[true, false, false, false, false, false, false, true]),
            "81"
        );
    }

    #[test]
    fn bit_order_is_first_tile_in_the_top_bit() {
        let nine = [true, false, true, true, false, false, false, false, true];
        assert_eq!(pack_bits(&[true]), "80");
        assert_eq!(pack_bits(&nine), "b080");
        assert_eq!(unpack_bits("80", 1).unwrap(), vec![true]);
        assert_eq!(unpack_bits("b080", 9).unwrap(), nine.to_vec());
    }

    #[test]
    fn unpack_rejects_wrong_length_and_non_hex() {
        assert!(unpack_bits("ff", 9).is_err());
        assert!(unpack_bits("ffff", 8).is_err());
        assert!(unpack_bits("zz", 8).is_err());
        assert!(unpack_bits("é", 8).is_err());
    }
}
