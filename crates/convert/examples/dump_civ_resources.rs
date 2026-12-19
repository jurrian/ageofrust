//! Prints each civilisation's resource array (player attributes, many of them
//! hidden mechanics) with DE's own names: `dump_civ_resources GAME_DIR`.

use std::collections::BTreeMap;

use oar_convert::dat::{Dat, inflate};
use oar_convert::game::DAT_PATH;

fn main() {
    let game = std::path::PathBuf::from(std::env::args().nth(1).expect("GAME_DIR"));
    let dat = Dat::read(&inflate(&std::fs::read(game.join(DAT_PATH)).unwrap()).unwrap()).unwrap();
    let text = std::fs::read_to_string(
        game.join("resources/en/strings/key-value/key-value-strings-utf8.txt"),
    )
    .unwrap();
    let names: BTreeMap<usize, String> = text
        .lines()
        .filter_map(|l| {
            let (id, rest) = l.split_once(char::is_whitespace)?;
            Some((id.parse().ok()?, rest.trim().trim_matches('"').to_string()))
        })
        .collect();
    // Resource i is named by string 15000 + i.
    let n = dat
        .civs
        .iter()
        .map(|c| c.resources.len())
        .max()
        .unwrap_or(0);
    for i in 0..n {
        let values: Vec<f32> = dat
            .civs
            .iter()
            .map(|c| c.resources.get(i).copied().unwrap_or(0.0))
            .collect();
        if values.iter().all(|v| *v == 0.0) {
            continue;
        }
        let name = names.get(&(15000 + i)).map_or("?", String::as_str);
        let first = values[1.min(values.len() - 1)];
        let varies = values.iter().skip(1).any(|v| *v != first);
        let spread = if varies {
            let mut by: BTreeMap<String, Vec<&str>> = BTreeMap::new();
            for (c, v) in dat.civs.iter().zip(&values).skip(1) {
                by.entry(v.to_string()).or_default().push(c.name.as_str());
            }
            let parts: Vec<String> = by
                .iter()
                .map(|(v, cs)| {
                    format!(
                        "{v}: {}",
                        if cs.len() > 4 {
                            format!("{} civs", cs.len())
                        } else {
                            cs.join("/")
                        }
                    )
                })
                .collect();
            format!("  BY CIV {}", parts.join("; "))
        } else {
            String::new()
        };
        println!(
            "{i:3} {name:<40} gaia={:<10} civ1={first:<10}{spread}",
            values[0]
        );
    }
}
