//! Follows Wwise events down the object hierarchy to the media they play.
//!
//! An event lists actions; a play action targets a sound or a container;
//! containers hold sounds and further containers. Children are found by
//! their parent pointer, which sits at a fixed place in each object type
//! of DE's bank version. Switch containers choose between children by a
//! switch state; DE switches voices by civilisation, and a state's id is
//! the FNV-1 hash of its lowercased name.

use std::collections::{BTreeMap, BTreeSet};

use super::bank::{Object, kind};

/// Where a sound's parent id sits in its body.
const SOUND_PARENT: usize = 26;
/// Where a container's parent id sits in its body.
const CONTAINER_PARENT: usize = 8;
/// Where a sound's media id sits in its body.
const SOUND_MEDIA: usize = 5;
/// Where a music track's first media id sits in its body.
const TRACK_MEDIA: usize = 9;
/// The play action type.
const PLAY: u16 = 0x0403;
/// How deep resolution goes before giving up on a branch.
const MAX_DEPTH: usize = 12;

/// The 32-bit FNV-1 hash Wwise names things by, of the lowercased name.
pub fn fnv1(name: &str) -> u32 {
    name.to_lowercase().bytes().fold(2_166_136_261u32, |h, b| {
        h.wrapping_mul(16_777_619) ^ u32::from(b)
    })
}

/// The u32 at `at`, if the body holds it.
fn word(body: &[u8], at: usize) -> Option<u32> {
    body.get(at..at + 4)
        .map(|b| u32::from_le_bytes(b.try_into().expect("4 bytes")))
}

/// The media an event plays: for any civilisation, and per switch state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Resolved {
    pub any: BTreeSet<u32>,
    pub states: BTreeMap<u32, BTreeSet<u32>>,
}

/// Every object of the loaded banks, with children by parent.
#[derive(Default)]
pub struct Hierarchy<'a> {
    objects: BTreeMap<u32, Object<'a>>,
    children: BTreeMap<u32, Vec<u32>>,
}

impl<'a> Hierarchy<'a> {
    /// Adds a bank's objects.
    pub fn add(&mut self, objects: &BTreeMap<u32, Object<'a>>) {
        for (&id, &object) in objects {
            let parent = match object.kind {
                kind::SOUND => word(object.body, SOUND_PARENT),
                kind::RANDOM | kind::SWITCH | kind::ACTOR_MIXER | kind::LAYER => {
                    word(object.body, CONTAINER_PARENT)
                }
                _ => None,
            };
            if self.objects.insert(id, object).is_none()
                && let Some(parent) = parent.filter(|&p| p != 0 && p != id)
            {
                self.children.entry(parent).or_default().push(id);
            }
        }
    }

    /// The ids of every object of `kind`.
    pub fn ids_of(&self, kind: u8) -> Vec<u32> {
        self.objects
            .iter()
            .filter(|(_, o)| o.kind == kind)
            .map(|(&id, _)| id)
            .collect()
    }

    /// A music switch's (state, node) entries, in order.
    pub fn music_states(&self, switch: u32) -> Vec<(u32, u32)> {
        let Some(object) = self.objects.get(&switch) else {
            return Vec::new();
        };
        let body = object.body;
        let music = |id: u32| {
            self.objects.get(&id).is_some_and(|o| {
                matches!(
                    o.kind,
                    kind::MUSIC_SEGMENT | kind::MUSIC_SWITCH | kind::MUSIC_PLAYLIST
                )
            }) && id != switch
        };
        let mut out = Vec::new();
        let mut at = 0;
        while at + 12 <= body.len() {
            let state = word(body, at).expect("in bounds");
            let node = word(body, at + 4).expect("in bounds");
            if state != 0 && music(node) {
                out.push((state, node));
                at += 12;
            } else {
                at += 1;
            }
        }
        out
    }

    /// The distinct ids in `body` of objects of one of `kinds`, other than `id`.
    fn listed(&self, id: u32, body: &[u8], kinds: &[u8]) -> Vec<u32> {
        let mut out = Vec::new();
        for at in 0..body.len().saturating_sub(3) {
            let v = word(body, at).expect("in bounds");
            if v != id
                && !out.contains(&v)
                && self
                    .objects
                    .get(&v)
                    .is_some_and(|o| kinds.contains(&o.kind))
            {
                out.push(v);
            }
        }
        out
    }

    /// The media `event` plays. Switch entries whose state is in `states`
    /// are kept apart; everything else counts for any state.
    pub fn resolve(&self, event: u32, states: &BTreeSet<u32>) -> Resolved {
        let mut out = Resolved::default();
        let mut path = Vec::new();
        self.walk(event, None, states, &mut path, &mut out);
        out
    }

    fn walk(
        &self,
        id: u32,
        state: Option<u32>,
        states: &BTreeSet<u32>,
        path: &mut Vec<u32>,
        out: &mut Resolved,
    ) {
        let Some(object) = self.objects.get(&id) else {
            return;
        };
        if path.len() >= MAX_DEPTH || path.contains(&id) {
            return;
        }
        path.push(id);
        let body = object.body;
        match object.kind {
            kind::SOUND => {
                if let Some(media) = word(body, SOUND_MEDIA) {
                    match state {
                        Some(s) => out.states.entry(s).or_default().insert(media),
                        None => out.any.insert(media),
                    };
                }
            }
            kind::EVENT => {
                let count = body.get(7).copied().unwrap_or(0);
                for i in 0..usize::from(count) {
                    if let Some(action) = word(body, 8 + 4 * i) {
                        self.walk(action, state, states, path, out);
                    }
                }
            }
            kind::ACTION => {
                let kind = body.get(..2).map(|b| u16::from_le_bytes([b[0], b[1]]));
                if kind == Some(PLAY)
                    && let Some(target) = word(body, 2)
                {
                    self.walk(target, state, states, path, out);
                }
            }
            kind::MUSIC_TRACK => {
                if let Some(media) = word(body, TRACK_MEDIA) {
                    match state {
                        Some(s) => out.states.entry(s).or_default().insert(media),
                        None => out.any.insert(media),
                    };
                }
            }
            kind::MUSIC_PLAYLIST => {
                for child in self.listed(id, body, &[kind::MUSIC_SEGMENT, kind::MUSIC_PLAYLIST]) {
                    self.walk(child, state, states, path, out);
                }
            }
            kind::MUSIC_SEGMENT => {
                for child in self.listed(id, body, &[kind::MUSIC_TRACK]) {
                    self.walk(child, state, states, path, out);
                }
            }
            kind::MUSIC_SWITCH => {
                for (switch_state, node) in self.music_states(id) {
                    let tagged = (state.is_none() && states.contains(&switch_state))
                        .then_some(switch_state)
                        .or(state);
                    self.walk(node, tagged, states, path, out);
                }
            }
            kind::SWITCH => {
                let children = self.children.get(&id).map_or(&[][..], Vec::as_slice);
                let entries = switch_entries(body, children);
                for &child in children {
                    let mut tagged = false;
                    for (switch_state, members) in &entries {
                        if state.is_none()
                            && states.contains(switch_state)
                            && members.contains(&child)
                        {
                            self.walk(child, Some(*switch_state), states, path, out);
                            tagged = true;
                        }
                    }
                    if !tagged {
                        self.walk(child, state, states, path, out);
                    }
                }
            }
            _ => {
                for &child in self.children.get(&id).map_or(&[][..], Vec::as_slice) {
                    self.walk(child, state, states, path, out);
                }
            }
        }
        path.pop();
    }
}

/// A switch container's list of (state, children) entries: a state id, a
/// count and that many ids, all children of the switch. Found by scanning,
/// since the fields before it vary in size.
fn switch_entries(body: &[u8], children: &[u32]) -> Vec<(u32, Vec<u32>)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 8 <= body.len() {
        let state = word(body, at).expect("in bounds");
        let count = word(body, at + 4).expect("in bounds") as usize;
        let members: Option<Vec<u32>> = (count > 0 && count <= children.len())
            .then(|| (0..count).map(|i| word(body, at + 8 + 4 * i)).collect())
            .flatten();
        match members {
            Some(m) if m.iter().all(|c| children.contains(c)) => {
                out.push((state, m));
                at += 8 + 4 * count;
            }
            _ => at += 1,
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::super::bank::{Object, kind};
    use super::{Hierarchy, Resolved, fnv1};

    fn word(v: u32) -> [u8; 4] {
        v.to_le_bytes()
    }

    fn sound(media: u32, parent: u32) -> Vec<u8> {
        let mut b = vec![0; 40];
        b[..4].copy_from_slice(&word(0x0004_0001));
        b[5..9].copy_from_slice(&word(media));
        b[26..30].copy_from_slice(&word(parent));
        b
    }

    fn container(parent: u32, extra: &[u8]) -> Vec<u8> {
        let mut b = vec![0; 20];
        b[8..12].copy_from_slice(&word(parent));
        b.extend(extra);
        b
    }

    fn event(actions: &[u32]) -> Vec<u8> {
        let mut b = vec![0; 7];
        b.push(actions.len() as u8);
        for a in actions {
            b.extend(word(*a));
        }
        b
    }

    fn action(kind: u16, target: u32) -> Vec<u8> {
        let mut b = kind.to_le_bytes().to_vec();
        b.extend(word(target));
        b.extend([0; 8]);
        b
    }

    fn hierarchy(objects: &[(u32, u8, Vec<u8>)]) -> Hierarchy<'_> {
        let map: BTreeMap<u32, Object<'_>> = objects
            .iter()
            .map(|(id, kind, body)| (*id, Object { kind: *kind, body }))
            .collect();
        let mut h = Hierarchy::default();
        h.add(&map);
        h
    }

    #[test]
    fn fnv1_matches_wwise_names() {
        // DE's voice switch holds this value for the Khmer state.
        assert_eq!(fnv1("Khmer"), fnv1("khmer"));
        assert_eq!(fnv1(""), 2_166_136_261);
        assert_eq!(fnv1("a"), 0x050c_5d7e);
    }

    #[test]
    fn a_play_event_reaches_the_sounds_of_its_random_container() {
        let objects = vec![
            (1, kind::EVENT, event(&[2, 3])),
            (2, kind::ACTION, action(0x0403, 10)),
            (3, kind::ACTION, action(0x0102, 20)),
            (10, kind::RANDOM, container(0, &[])),
            (11, kind::SOUND, sound(111, 10)),
            (12, kind::SOUND, sound(112, 10)),
            (20, kind::SOUND, sound(120, 0)),
            (30, kind::SOUND, sound(130, 99)),
        ];
        let h = hierarchy(&objects);
        let resolved = h.resolve(1, &BTreeSet::new());
        assert_eq!(
            resolved.any,
            BTreeSet::from([111, 112]),
            "only play actions count"
        );
        assert!(resolved.states.is_empty());
        assert_eq!(h.resolve(404, &BTreeSet::new()), Resolved::default());
    }

    #[test]
    fn switch_entries_keep_their_states_apart() {
        let (britons, franks) = (fnv1("britons"), fnv1("franks"));
        let mut list = Vec::new();
        for (state, child) in [(britons, 21u32), (franks, 22), (777, 23)] {
            list.extend(word(state));
            list.extend(word(1));
            list.extend(word(child));
        }
        let objects = vec![
            (1, kind::EVENT, event(&[2])),
            (2, kind::ACTION, action(0x0403, 20)),
            (20, kind::SWITCH, container(0, &list)),
            (21, kind::RANDOM, container(20, &[])),
            (22, kind::RANDOM, container(20, &[])),
            (23, kind::RANDOM, container(20, &[])),
            (31, kind::SOUND, sound(131, 21)),
            (32, kind::SOUND, sound(132, 21)),
            (33, kind::SOUND, sound(133, 22)),
            (34, kind::SOUND, sound(134, 23)),
        ];
        let h = hierarchy(&objects);
        let resolved = h.resolve(1, &BTreeSet::from([britons, franks]));
        assert_eq!(resolved.states[&britons], BTreeSet::from([131, 132]));
        assert_eq!(resolved.states[&franks], BTreeSet::from([133]));
        assert_eq!(
            resolved.any,
            BTreeSet::from([134]),
            "states that are not civs"
        );
    }

    fn track(media: u32) -> Vec<u8> {
        let mut b = vec![0; 40];
        b[..4].copy_from_slice(&word(1));
        b[4..8].copy_from_slice(&word(0x0014_0001));
        b[8] = 1;
        b[9..13].copy_from_slice(&word(media));
        b
    }

    fn listing(ids: &[u32]) -> Vec<u8> {
        let mut b = vec![0; 16];
        b.extend(word(ids.len() as u32));
        for id in ids {
            b.extend(word(*id));
        }
        b
    }

    #[test]
    fn playlists_reach_their_tracks_through_segments() {
        let objects = vec![
            (50, kind::MUSIC_PLAYLIST, listing(&[60, 61])),
            (60, kind::MUSIC_SEGMENT, listing(&[70])),
            (61, kind::MUSIC_SEGMENT, listing(&[71, 72])),
            (70, kind::MUSIC_TRACK, track(170)),
            (71, kind::MUSIC_TRACK, track(171)),
            (72, kind::MUSIC_TRACK, track(172)),
            (73, kind::MUSIC_TRACK, track(173)),
        ];
        let h = hierarchy(&objects);
        assert_eq!(
            h.resolve(50, &BTreeSet::new()).any,
            BTreeSet::from([170, 171, 172])
        );
    }

    #[test]
    fn music_switches_name_their_playlists_by_state() {
        let (menu, game) = (fnv1("frontend"), fnv1("lobby"));
        let mut tree = vec![0; 30];
        for (state, node) in [(menu, 50u32), (game, 51)] {
            tree.extend(word(state));
            tree.extend(word(node));
            tree.extend(word(0x0064_0032));
        }
        let objects = vec![
            (40, kind::MUSIC_SWITCH, tree),
            (50, kind::MUSIC_PLAYLIST, listing(&[60])),
            (51, kind::MUSIC_PLAYLIST, listing(&[61])),
            (60, kind::MUSIC_SEGMENT, listing(&[70])),
            (61, kind::MUSIC_SEGMENT, listing(&[71])),
            (70, kind::MUSIC_TRACK, track(170)),
            (71, kind::MUSIC_TRACK, track(171)),
        ];
        let h = hierarchy(&objects);
        assert_eq!(h.music_states(40), vec![(menu, 50), (game, 51)]);
        let resolved = h.resolve(40, &BTreeSet::from([menu, game]));
        assert_eq!(resolved.states[&menu], BTreeSet::from([170]));
        assert_eq!(resolved.states[&game], BTreeSet::from([171]));
    }

    #[test]
    fn cycles_end() {
        let objects = vec![
            (1, kind::EVENT, event(&[2])),
            (2, kind::ACTION, action(0x0403, 10)),
            (10, kind::RANDOM, container(11, &[])),
            (11, kind::RANDOM, container(10, &[])),
            (12, kind::SOUND, sound(112, 11)),
        ];
        let h = hierarchy(&objects);
        assert_eq!(h.resolve(1, &BTreeSet::new()).any, BTreeSet::from([112]));
    }
}
