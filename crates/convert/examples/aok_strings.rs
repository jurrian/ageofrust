//! Prints The Age of Kings' language strings matching a word: `aok_strings AOK_DIR WORD`.
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let pe = std::fs::read(std::path::Path::new(&a[0]).join("GAME/LANGUAGE.DLL")).unwrap();
    for (id, s) in oar_convert::aok::language::read_strings(&pe).unwrap() {
        if s.to_lowercase().contains(&a[1].to_lowercase()) {
            println!("{id}\t{}", s.replace('\n', " | "));
        }
    }
}
