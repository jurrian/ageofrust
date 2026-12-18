//! Exports the sounds units play: selection, orders, creation and death.
//!
//! Units name Wwise events; [`events::Hierarchy`] follows them to media,
//! per civilisation where the voice differs. Wwise Vorbis media become Ogg
//! Vorbis and PCM media WAV files, both of which the game plays. Opus media
//! are counted in the report and left out.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use oar_data::{SoundManifest, SoundSet, UnitSounds};

use crate::dat::Dat;
use crate::map::Report;
use crate::wwise::akpk::Package;
use crate::wwise::bank::Bank;
use crate::wwise::events::{Hierarchy, Resolved, fnv1};
use crate::wwise::vorbis::{self, Codebooks};

/// Converted civilisation names whose Wwise switch state is named otherwise.
const STATE_ALIASES: &[(&str, &str)] = &[("british", "britons"), ("french", "franks")];

/// Format tags of the media a wem can hold.
const VORBIS: u16 = 0xFFFF;
const PCM: u16 = 0x0001;
const PCM_EXTENSIBLE: u16 = 0xFFFE;

/// The Wwise switch states that stand for each civilisation, by state id.
pub fn civ_states(civs: &[String]) -> BTreeMap<u32, String> {
    let mut out = BTreeMap::new();
    for civ in civs {
        let alias = STATE_ALIASES
            .iter()
            .find(|(c, _)| c == civ)
            .map(|(_, s)| *s);
        for state in alias
            .into_iter()
            .map(String::from)
            .chain([civ.clone(), format!("{civ}s")])
        {
            out.entry(fnv1(&state)).or_insert_with(|| civ.clone());
        }
    }
    out
}

/// A wem holding plain PCM as a standard WAV file.
pub fn pcm_to_wav(wem: &[u8]) -> Result<Vec<u8>, String> {
    let chunks = crate::wwise::ogg::chunks(wem)?;
    let find = |id: &[u8]| chunks.iter().find(|(c, _)| *c == id).map(|(_, b)| *b);
    let fmt = find(b"fmt ")
        .filter(|f| f.len() >= 16)
        .ok_or("no fmt chunk")?;
    let data = find(b"data").ok_or("no data chunk")?;
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(PCM.to_le_bytes());
    out.extend(&fmt[2..16]);
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    Ok(out)
}

/// The package files of the game's `wwise` folder, language last.
fn packages(game: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = Vec::new();
    for dir in [game.join("wwise"), game.join("wwise/en")] {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        let mut files: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "pck"))
            .collect();
        files.sort();
        out.extend(files);
    }
    if out.is_empty() {
        return Err(format!(
            "no sound packages in {}",
            game.join("wwise").display()
        ));
    }
    Ok(out)
}

/// The event ids of each unit type: selection, command, creation, death.
fn unit_events(dat: &Dat, units: &BTreeMap<usize, String>) -> BTreeMap<String, [u32; 4]> {
    let mut out = BTreeMap::new();
    for (&id, name) in units {
        let Some(unit) = dat
            .civs
            .iter()
            .find_map(|c| c.units.get(id).and_then(Option::as_ref))
        else {
            continue;
        };
        let tail = &unit.object.tail;
        let command = unit
            .action
            .as_ref()
            .map_or(0, |a| a.tail.wwise_command_sound_id);
        let dying_graphic = usize::try_from(unit.object.head.dying_graphic)
            .ok()
            .and_then(|g| dat.graphics.get(g))
            .and_then(Option::as_ref)
            .map_or(0, |g| g.head.wwise_sound_id);
        let death = if tail.wwise_dying_sound_id != 0 {
            tail.wwise_dying_sound_id
        } else {
            dying_graphic
        };
        let events = [
            tail.wwise_selection_sound_id,
            command,
            tail.wwise_creation_sound_id,
            death,
        ];
        if events.iter().any(|&e| e != 0) {
            out.insert(name.clone(), events);
        }
    }
    out
}

/// A bank cut down to its object hierarchy.
fn hierarchy_only(bank: &[u8]) -> Vec<u8> {
    let mut at = 0;
    while at + 8 <= bank.len() {
        let len = u32::from_le_bytes(bank[at + 4..at + 8].try_into().expect("4 bytes")) as usize;
        if &bank[at..at + 4] == b"HIRC" {
            return bank
                .get(at..at + 8 + len)
                .map_or_else(Vec::new, <[u8]>::to_vec);
        }
        at += 8 + len;
    }
    Vec::new()
}

/// Converts one wem to a file the game plays: its extension and bytes.
fn convert_media(wem: &[u8], books: &Codebooks<'_>) -> Result<(&'static str, Vec<u8>), String> {
    let tag = wem
        .get(20..22)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or("media too short")?;
    match tag {
        VORBIS => Ok(("ogg", vorbis::wem_to_ogg(wem, books)?)),
        PCM | PCM_EXTENSIBLE => Ok(("wav", pcm_to_wav(wem)?)),
        _ => Err(format!("format {tag:#06x}")),
    }
}

/// Exports the sounds of `units` (converted names by unit id) into `out`
/// and returns their manifest and how many files were written.
pub fn export(
    dat: &Dat,
    units: &BTreeMap<usize, String>,
    game: &Path,
    out: &Path,
    report: &mut Report,
) -> Result<(SoundManifest, usize), String> {
    let civs = crate::map::civ_names(dat);
    let states = civ_states(&civs);
    let state_ids: BTreeSet<u32> = states.keys().copied().collect();
    let packages = packages(game)?;

    // Pass 1: the object hierarchies, and which media are streamed.
    let mut hierarchies = Vec::new();
    let mut streamed = BTreeSet::new();
    for path in &packages {
        let bytes =
            std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let package = Package::read(&bytes)?;
        streamed.extend(package.stream_ids());
        for id in package.bank_ids() {
            hierarchies.push(hierarchy_only(package.bank(id).expect("listed")));
        }
    }
    let banks: Vec<Bank<'_>> = hierarchies
        .iter()
        .map(|h| Bank::read(h))
        .collect::<Result<_, _>>()?;
    let mut hierarchy = Hierarchy::default();
    for bank in &banks {
        hierarchy.add(&bank.objects);
    }

    let mut resolved: BTreeMap<String, [Resolved; 4]> = BTreeMap::new();
    let mut wanted = BTreeSet::new();
    for (name, events) in unit_events(dat, units) {
        let sets = events.map(|e| {
            if e == 0 {
                Resolved::default()
            } else {
                hierarchy.resolve(e, &state_ids)
            }
        });
        for set in &sets {
            wanted.extend(&set.any);
            wanted.extend(set.states.values().flatten());
        }
        resolved.insert(name, sets);
    }

    // Pass 2: convert the wanted media, streamed copies first since
    // prefetched sounds embed only their start.
    std::fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    let books = Codebooks::aotuv();
    let mut files: BTreeMap<u32, String> = BTreeMap::new();
    let mut attempted = BTreeSet::new();
    let mut write =
        |id: u32, wem: &[u8], files: &mut BTreeMap<u32, String>, report: &mut Report| {
            attempted.insert(id);
            match convert_media(wem, &books) {
                Ok((ext, bytes)) => {
                    let file = format!("{id}.{ext}");
                    match std::fs::write(out.join(&file), bytes) {
                        Ok(()) => {
                            files.insert(id, file);
                        }
                        Err(e) => report.note(format!("sound {id} not written: {e}")),
                    }
                }
                Err(e) => report.note(format!("sound media left out: {e}")),
            }
        };
    for path in &packages {
        let bytes =
            std::fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        let package = Package::read(&bytes)?;
        for id in package.stream_ids() {
            if let Ok(id32) = u32::try_from(id)
                && wanted.contains(&id32)
                && !files.contains_key(&id32)
            {
                write(
                    id32,
                    package.stream(id).expect("listed"),
                    &mut files,
                    report,
                );
            }
        }
        for bank_id in package.bank_ids() {
            let bank = Bank::read(package.bank(bank_id).expect("listed"))?;
            for (&id, wem) in &bank.media {
                if wanted.contains(&id)
                    && !files.contains_key(&id)
                    && !streamed.contains(&u64::from(id))
                {
                    write(id, wem, &mut files, report);
                }
            }
        }
    }
    for _ in wanted.iter().filter(|id| !attempted.contains(id)) {
        report.note("sound media not found");
    }

    let set = |r: &Resolved| SoundSet {
        any: r.any.iter().filter_map(|m| files.get(m).cloned()).collect(),
        civs: r
            .states
            .iter()
            .filter_map(|(s, media)| {
                let list: Vec<String> =
                    media.iter().filter_map(|m| files.get(m).cloned()).collect();
                (!list.is_empty()).then(|| (states[s].clone(), list))
            })
            .collect(),
    };
    let mut manifest = SoundManifest::default();
    for (name, [select, command, create, death]) in &resolved {
        let sounds = UnitSounds {
            select: set(select),
            command: set(command),
            create: set(create),
            death: set(death),
        };
        if sounds != UnitSounds::default() {
            manifest.units.insert(name.clone(), sounds);
        }
    }
    Ok((manifest, files.len()))
}

#[cfg(test)]
mod tests {
    use super::{civ_states, pcm_to_wav};
    use crate::wwise::events::fnv1;

    #[test]
    fn civilisations_find_their_switch_states() {
        let civs = ["british", "franks", "mayan", "puru"].map(String::from);
        let states = civ_states(&civs);
        assert_eq!(states[&fnv1("britons")], "british");
        assert_eq!(states[&fnv1("franks")], "franks");
        assert_eq!(states[&fnv1("mayans")], "mayan", "plural forms");
        assert_eq!(states[&fnv1("mayan")], "mayan");
        assert_eq!(states[&fnv1("puru")], "puru");
    }

    #[test]
    fn pcm_becomes_a_plain_wav() {
        let samples = [1u8, 0, 2, 0, 3, 0, 4, 0];
        let mut fmt = 0xFFFEu16.to_le_bytes().to_vec();
        fmt.extend(2u16.to_le_bytes());
        fmt.extend(48000u32.to_le_bytes());
        fmt.extend((48000u32 * 4).to_le_bytes());
        fmt.extend(4u16.to_le_bytes());
        fmt.extend(16u16.to_le_bytes());
        fmt.extend([6, 0, 0, 0, 3, 0, 0, 0]);
        let mut wem = b"RIFF".to_vec();
        wem.extend((4 + 8 + fmt.len() as u32 + 8 + samples.len() as u32).to_le_bytes());
        wem.extend(b"WAVEfmt ");
        wem.extend((fmt.len() as u32).to_le_bytes());
        wem.extend(&fmt);
        wem.extend(b"data");
        wem.extend((samples.len() as u32).to_le_bytes());
        wem.extend(samples);
        let wav = pcm_to_wav(&wem).unwrap();
        assert_eq!(&wav[..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(wav[16..20].try_into().unwrap()), 16);
        assert_eq!(u16::from_le_bytes([wav[20], wav[21]]), 1, "plain PCM");
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 2, "channels");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into().unwrap()), 48000);
        assert_eq!(u16::from_le_bytes([wav[34], wav[35]]), 16, "bits");
        assert_eq!(&wav[36..40], b"data");
        assert_eq!(&wav[44..], &samples);
        assert_eq!(
            u32::from_le_bytes(wav[4..8].try_into().unwrap()) as usize,
            wav.len() - 8
        );
        assert!(pcm_to_wav(b"RIFF").is_err());
    }
}
