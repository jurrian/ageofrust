//! The game's English strings, and the names given to converted things.

use std::collections::{BTreeMap, BTreeSet};

/// The string table: language id to text.
#[derive(Clone, Debug, Default)]
pub struct Strings(BTreeMap<u32, String>);

impl Strings {
    /// Parses lines of `ID "text"`; anything else is skipped.
    pub fn parse(text: &str) -> Strings {
        let mut table = BTreeMap::new();
        for line in text.lines() {
            let Some((id, rest)) = line.trim().split_once(' ') else {
                continue;
            };
            let Ok(id) = id.parse::<u32>() else { continue };
            let mut quoted = rest.split('"');
            if let (Some(""), Some(text)) = (quoted.next().map(str::trim), quoted.next()) {
                table.insert(id, text.to_string());
            }
        }
        Strings(table)
    }

    /// The text for an id.
    pub fn get(&self, id: u32) -> Option<&str> {
        self.0.get(&id).map(String::as_str)
    }
}

/// Lowercase words joined by underscores.
pub fn snake_case(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("_")
}

/// Gives things unique snake-case names.
pub struct Names<'a> {
    strings: &'a Strings,
    taken: BTreeSet<String>,
}

impl<'a> Names<'a> {
    /// No names taken yet.
    pub fn new(strings: &'a Strings) -> Self {
        Names {
            strings,
            taken: BTreeSet::new(),
        }
    }

    /// The English name for `lang` without a trailing parenthesis, else the
    /// internal name, else `unit_<id>`; `_<id>` is added if already taken.
    pub fn name(&mut self, lang: u32, internal: &str, id: usize) -> String {
        let english = self.strings.get(lang).map(|t| match t.rfind(" (") {
            Some(at) if t.ends_with(')') => &t[..at],
            _ => t,
        });
        let mut name = snake_case(english.unwrap_or(internal));
        if name.is_empty() {
            name = format!("unit_{id}");
        }
        if self.taken.contains(&name) {
            name = format!("{name}_{id}");
        }
        self.taken.insert(name.clone());
        name
    }
}

#[cfg(test)]
mod tests {
    use super::{Names, Strings, snake_case};

    #[test]
    fn strings_are_id_and_quoted_text() {
        let s = Strings::parse(
            "// comment\n5079 \"Militia\"\n\n5326 \"Scout Cavalry\"\nbad line\n7022 \"Loom\" // note\n",
        );
        assert_eq!(s.get(5079), Some("Militia"));
        assert_eq!(s.get(7022), Some("Loom"));
        assert_eq!(s.get(1), None);
    }

    #[test]
    fn names_are_snake_case() {
        assert_eq!(snake_case("Scout Cavalry"), "scout_cavalry");
        assert_eq!(snake_case("Man-at-Arms"), "man_at_arms");
        assert_eq!(snake_case("Villager (Male)"), "villager_male");
        assert_eq!(snake_case("  Town Center!! "), "town_center");
    }

    #[test]
    fn names_stay_unique() {
        let strings = Strings::parse("1 \"Archer\"\n2 \"Archer\"\n");
        let mut names = Names::new(&strings);
        assert_eq!(names.name(1, "ARCHR", 4), "archer");
        assert_eq!(names.name(2, "ARCHR2", 24), "archer_24");
        assert_eq!(names.name(99, "VMBAS", 83), "vmbas");
        assert_eq!(names.name(99, "", 7), "unit_7");
        let strings = Strings::parse("5121 \"Villager (Male)\"\n");
        assert_eq!(Names::new(&strings).name(5121, "VMBAS", 83), "villager");
    }
}
