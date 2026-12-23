//! The Age of Kings' own sounds: the WAV files of `sounds.drs`, found
//! through the sound table of its data file. A unit names its sounds by
//! number (selection, command, training, dying), a graphic names the sound it
//! plays at a frame, and each sound lists the files it may play, some for one
//! civilisation only.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use oar_data::{GraphicSound, SoundManifest, SoundSet, UnitSounds};

use super::drs;
use crate::dat::Dat;
use crate::map::Report;

/// The sounds that are named by what they say: events of the game whose file
/// the data file names (`U-SND-1`; the other events' files are named only in
/// the executable and are left out until read there).
const EVENTS: [(&str, &str); 1] = [("tech_researched", "ready.wav")];
/// The sounds the executable names by their number in `interfac.drs`: the
/// bell (`townbell.wav`) and the call back to work (`townrcal.wav`).
const INTERFACE_EVENTS: [(&str, i32); 2] = [("town_bell", 50357), ("town_recall", 50358)];

/// The set of files sound `id` may play; `civs` are the converted civilisation
/// names in the order of the data file, without Gaia.
fn set(dat: &Dat, id: i16, civs: &[String], wanted: &mut BTreeSet<i32>) -> SoundSet {
    let mut out = SoundSet::default();
    if id < 0 {
        return out;
    }
    let Some(sound) = dat.sounds.iter().find(|s| s.sound_id == id) else {
        return out;
    };
    for item in &sound.items {
        wanted.insert(item.resource_id);
        let file = format!("{}.wav", item.resource_id);
        let chance = u16::try_from(item.probability).unwrap_or(0);
        if chance != 100 {
            out.chances.insert(file.clone(), chance);
        }
        let civ = usize::try_from(item.civilization_id)
            .ok()
            .filter(|&c| c >= 1)
            .and_then(|c| civs.get(c - 1));
        match civ {
            Some(name) => out.civs.entry(name.clone()).or_default().push(file),
            None => out.any.push(file),
        }
    }
    out
}

/// Writes the WAV files the sounds of `units` (converted names by unit id)
/// use into `out`, and returns the manifest the game plays them by with how
/// many files were written.
pub fn export(
    aok: &Path,
    dat: &Dat,
    civs: &[String],
    units: &BTreeMap<usize, String>,
    out: &Path,
    report: &mut Report,
) -> Result<(SoundManifest, usize), String> {
    let mut wanted = BTreeSet::new();
    let mut manifest = SoundManifest::default();
    for (&id, name) in units {
        let Some(unit) = dat
            .civs
            .iter()
            .find_map(|c| c.units.get(id).and_then(Option::as_ref))
        else {
            continue;
        };
        let command = unit.action.as_ref().map_or(-1, |a| {
            if a.tail.command_sound_id >= 0 {
                a.tail.command_sound_id
            } else {
                a.tail.stop_sound_id
            }
        });
        let sounds = UnitSounds {
            select: set(dat, unit.object.tail.selection_sound_id, civs, &mut wanted),
            command: set(dat, command, civs, &mut wanted),
            create: set(dat, unit.object.head.train_sound_id, civs, &mut wanted),
            death: set(dat, unit.object.tail.dying_sound_id, civs, &mut wanted),
        };
        if sounds != UnitSounds::default() {
            manifest.units.insert(name.clone(), sounds);
        }
    }
    for g in crate::sprites::graphics_of(dat, units) {
        let Some(Some(graphic)) = dat.graphics.get(g) else {
            continue;
        };
        let last = graphic.head.frame_count.saturating_sub(1);
        let frame = |delay: i16| u16::try_from(delay).unwrap_or(0).min(last);
        let mut ids: Vec<(u16, i16)> = Vec::new();
        if graphic.head.attack_sound_used != 0
            && let Some(a) = graphic.attack_sounds.first()
        {
            ids.extend([
                (frame(a.sound_delay0), a.sound_id0),
                (frame(a.sound_delay1), a.sound_id1),
                (frame(a.sound_delay2), a.sound_id2),
            ]);
        }
        if ids.iter().all(|&(_, s)| s < 0) && graphic.head.sound_id >= 0 {
            ids = vec![(0, graphic.head.sound_id)];
        }
        let list: Vec<GraphicSound> = ids
            .into_iter()
            .filter(|&(_, s)| s >= 0)
            .map(|(frame, s)| GraphicSound {
                frame,
                files: set(dat, s, civs, &mut wanted),
            })
            .filter(|g| !g.files.is_empty())
            .collect();
        if !list.is_empty() {
            manifest.graphics.insert(graphic.filename.clone(), list);
        }
    }
    for (key, file) in EVENTS {
        let found = dat.sounds.iter().find_map(|s| {
            s.items
                .iter()
                .find(|i| i.name.eq_ignore_ascii_case(file))
                .map(|i| i.resource_id)
        });
        if let Some(resource) = found {
            wanted.insert(resource);
            manifest.events.insert(
                key.to_string(),
                SoundSet {
                    any: vec![format!("{resource}.wav")],
                    ..SoundSet::default()
                },
            );
        }
    }
    // The archive is read once and each wanted file written once.
    let archive = drs::files(&drs::read(aok, "sounds.drs")?)?;
    std::fs::create_dir_all(out).map_err(|e| format!("cannot create {}: {e}", out.display()))?;
    let mut written = BTreeSet::new();
    for resource in wanted {
        match archive.get(&resource) {
            Some(wav) if wav.starts_with(b"RIFF") => {
                std::fs::write(out.join(format!("{resource}.wav")), wav)
                    .map_err(|e| format!("cannot write sound {resource}: {e}"))?;
                written.insert(resource);
            }
            _ => report.note("sound files missing from sounds.drs"),
        }
    }
    let interface = drs::files(&drs::read(aok, "interfac.drs")?)?;
    for (key, resource) in INTERFACE_EVENTS {
        match interface.get(&resource) {
            Some(wav) if wav.starts_with(b"RIFF") => {
                std::fs::write(out.join(format!("{resource}.wav")), wav)
                    .map_err(|e| format!("cannot write sound {resource}: {e}"))?;
                written.insert(resource);
                manifest.events.insert(
                    key.to_string(),
                    SoundSet {
                        any: vec![format!("{resource}.wav")],
                        ..SoundSet::default()
                    },
                );
            }
            _ => report.note("sound files missing from interfac.drs"),
        }
    }
    let has = |f: &String| {
        f.strip_suffix(".wav")
            .and_then(|n| n.parse::<i32>().ok())
            .is_some_and(|n| written.contains(&n))
    };
    let prune = |s: &mut SoundSet| {
        s.any.retain(has);
        s.civs.values_mut().for_each(|l| l.retain(has));
        s.civs.retain(|_, l| !l.is_empty());
    };
    for u in manifest.units.values_mut() {
        for s in [&mut u.select, &mut u.command, &mut u.create, &mut u.death] {
            prune(s);
        }
    }
    for list in manifest.graphics.values_mut() {
        list.iter_mut().for_each(|g| prune(&mut g.files));
        list.retain(|g| !g.files.is_empty());
    }
    manifest.graphics.retain(|_, l| !l.is_empty());
    for s in manifest.events.values_mut() {
        prune(s);
    }
    manifest.events.retain(|_, s| !s.is_empty());
    manifest.units.retain(|_, u| *u != UnitSounds::default());
    Ok((manifest, written.len()))
}
