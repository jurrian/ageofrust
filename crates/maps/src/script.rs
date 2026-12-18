//! The random map script language: a preprocessor over sections of
//! commands with arguments and attribute blocks.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use oar_core::{Fixed, Rng};

/// What the engine defines before the script runs.
#[derive(Clone, Debug, Default)]
pub struct Context {
    /// Labels that are set, such as `2_PLAYER_GAME` or `MAPSIZE_TINY`.
    pub labels: BTreeSet<String>,
}

impl Context {
    /// What the engine sets for a game of `players` without teams in the
    /// Dark Age, on the map size it gives that many players.
    pub fn standard(players: u8) -> Context {
        let size = match players {
            0..=2 => "MAPSIZE_TINY",
            3 => "MAPSIZE_SMALL",
            4 => "MAPSIZE_MEDIUM",
            5..=6 => "MAPSIZE_NORMAL",
            _ => "MAPSIZE_LARGE",
        };
        let mut labels: BTreeSet<String> = [
            format!("{players}_PLAYER_GAME"),
            size.into(),
            "0_TEAM_GAME".into(),
            "DARK_AGE_START".into(),
        ]
        .into();
        labels.extend((1..=players).map(|p| format!("PLAYER{p}_TEAM0")));
        Context { labels }
    }
}

/// An argument: a number, or a name the script did not define.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Number(Fixed),
    Name(String),
}

impl Value {
    /// The number, if this is one.
    pub fn number(&self) -> Option<Fixed> {
        match self {
            Value::Number(n) => Some(*n),
            Value::Name(_) => None,
        }
    }
}

/// An attribute inside a command's block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Attribute {
    pub name: String,
    pub args: Vec<Value>,
}

/// A command with its arguments and its block's attributes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Command {
    pub name: String,
    pub args: Vec<Value>,
    pub attributes: Vec<Attribute>,
}

impl Command {
    /// The first attribute with this name.
    pub fn attribute(&self, name: &str) -> Option<&Attribute> {
        self.attributes.iter().find(|a| a.name == name)
    }
}

/// A `<SECTION>` and its commands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub name: String,
    pub commands: Vec<Command>,
}

/// A preprocessed and parsed script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Script {
    pub sections: Vec<Section>,
    pub constants: BTreeMap<String, Value>,
    /// Included files that do not exist; the game skips them too.
    pub missing_includes: Vec<String>,
}

/// Why a script could not be read: the file, line and problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScriptError {
    pub file: String,
    pub line: usize,
    pub message: String,
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} line {}: {}", self.file, self.line, self.message)
    }
}

impl std::error::Error for ScriptError {}

/// A token with the line it starts on.
struct Token {
    text: String,
    line: usize,
}

/// Splits a file into tokens without comments; parenthesised expressions
/// stay one token.
fn tokenize(text: &str, file: &str) -> Result<Vec<Token>, ScriptError> {
    let mut clean = String::with_capacity(text.len());
    let mut rest = text;
    let mut line = 1;
    while let Some(start) = rest.find("/*") {
        clean.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find("*/") else {
            line += rest[..start].matches('\n').count();
            return Err(ScriptError {
                file: file.into(),
                line,
                message: "unterminated comment".into(),
            });
        };
        // Keep the comment's line breaks so line numbers stay right.
        clean.extend(after[..end].chars().filter(|&c| c == '\n'));
        clean.push(' ');
        line += rest[..start].matches('\n').count() + after[..end].matches('\n').count();
        rest = &after[end + 2..];
    }
    clean.push_str(rest);
    let mut tokens: Vec<Token> = Vec::new();
    let mut depth = 0;
    for (number, content) in clean.lines().enumerate() {
        for word in content.split_whitespace() {
            if depth > 0 {
                let last = tokens.last_mut().expect("an open expression has a token");
                last.text.push(' ');
                last.text.push_str(word);
            } else {
                tokens.push(Token {
                    text: word.to_string(),
                    line: number + 1,
                });
            }
            depth += word.matches('(').count() as i32 - word.matches(')').count() as i32;
            depth = depth.max(0);
        }
    }
    Ok(tokens)
}

/// A `100`, `-3` or `1.25`.
fn parse_number(text: &str) -> Option<Fixed> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, text),
    };
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, ""));
    if whole.is_empty() && fraction.is_empty()
        || !whole
            .chars()
            .chain(fraction.chars())
            .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let scale = 10i64.checked_pow(u32::try_from(fraction.len()).ok()?)?;
    let value = whole.parse::<i64>().unwrap_or(0).checked_mul(scale)?
        + fraction.parse::<i64>().unwrap_or(0);
    let value = Fixed::from_ratio(value, scale);
    Some(if negative { Fixed::ZERO - value } else { value })
}

fn is_word(token: &str) -> bool {
    token
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_lowercase() || c == '_')
        && token
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// A conditional's state.
struct Cond {
    parent: bool,
    active: bool,
    taken: bool,
}

/// A random block's state.
struct Random {
    parent: bool,
    roll: u32,
    sum: u32,
    active: bool,
}

/// The reading state across files.
struct Reader<'a> {
    context: &'a Context,
    rng: &'a mut Rng,
    loader: &'a dyn Fn(&str) -> Option<String>,
    constants: BTreeMap<String, Value>,
    defines: BTreeSet<String>,
    conds: Vec<Cond>,
    randoms: Vec<Random>,
    sections: Vec<Section>,
    /// Open block depth, and whether the open block takes attributes.
    blocks: usize,
    in_block: bool,
    includes: Vec<String>,
    missing: Vec<String>,
}

impl Reader<'_> {
    fn active(&self) -> bool {
        self.conds.last().is_none_or(|c| c.active) && self.randoms.last().is_none_or(|r| r.active)
    }

    fn is_set(&self, label: &str) -> bool {
        self.context.labels.contains(label)
            || self.defines.contains(label)
            || self.constants.contains_key(label)
    }

    fn value(&mut self, token: &str, file: &str, line: usize) -> Result<Value, ScriptError> {
        let error = |message: String| ScriptError {
            file: file.into(),
            line,
            message,
        };
        if let Some(n) = parse_number(token) {
            return Ok(Value::Number(n));
        }
        if let Some(inner) = token.strip_prefix("rnd(").and_then(|t| t.strip_suffix(')')) {
            let (a, b) = inner
                .split_once(',')
                .ok_or_else(|| error(format!("bad {token}")))?;
            let (a, b) = (
                self.value(a.trim(), file, line)?,
                self.value(b.trim(), file, line)?,
            );
            let (Some(a), Some(b)) = (a.number(), b.number()) else {
                return Err(error(format!("bad {token}")));
            };
            let (low, high) = (a.raw() >> Fixed::FRAC_BITS, b.raw() >> Fixed::FRAC_BITS);
            let span = u32::try_from(high - low + 1)
                .map_err(|_| error(format!("empty range in {token}")))?;
            let roll = i32::try_from(low + i64::from(self.rng.below(span)))
                .map_err(|_| error(format!("range too large in {token}")))?;
            return Ok(Value::Number(Fixed::from_int(roll)));
        }
        // In expressions, a name that is not defined counts as zero, as in
        // the game: shared includes compute values for players that are absent.
        if let Some(inner) = token.strip_prefix('(').and_then(|t| t.strip_suffix(')')) {
            let parts: Vec<&str> = inner.split_whitespace().collect();
            let mut total = self
                .value(
                    parts
                        .first()
                        .ok_or_else(|| error("empty expression".into()))?,
                    file,
                    line,
                )?
                .number()
                .unwrap_or(Fixed::ZERO);
            for pair in parts[1..].chunks(2) {
                let [op, operand] = pair else {
                    return Err(error(format!("bad expression {token}")));
                };
                let v = self
                    .value(operand, file, line)?
                    .number()
                    .unwrap_or(Fixed::ZERO);
                total = match *op {
                    "+" => total + v,
                    "-" => total - v,
                    "*" => total * v,
                    "/" if v != Fixed::ZERO => total / v,
                    "/" => return Err(error(format!("division by zero in {token}"))),
                    other => return Err(error(format!("unknown operator {other} in {token}"))),
                };
            }
            return Ok(Value::Number(total));
        }
        Ok(self
            .constants
            .get(token)
            .cloned()
            .unwrap_or_else(|| Value::Name(token.to_string())))
    }

    fn read(&mut self, text: &str, file: &str) -> Result<(), ScriptError> {
        let tokens = tokenize(text, file)?;
        let mut i = 0;
        let mut target: Option<(usize, bool)> = None;
        while i < tokens.len() {
            let Token { text: token, line } = &tokens[i];
            let line = *line;
            let error = |message: String| ScriptError {
                file: file.into(),
                line,
                message,
            };
            let next = |n: usize| {
                tokens
                    .get(i + n)
                    .map(|t| t.text.as_str())
                    .ok_or_else(|| error(format!("{token} needs an argument")))
            };
            let active = self.active();
            match token.as_str() {
                "#const" => {
                    let (name, value) = (next(1)?.to_string(), next(2)?.to_string());
                    if active {
                        let value = self.value(&value, file, line)?;
                        self.constants.insert(name, value);
                    }
                    i += 3;
                    continue;
                }
                "#define" | "#undefine" => {
                    let label = next(1)?.to_string();
                    if active {
                        if token == "#define" {
                            self.defines.insert(label);
                        } else {
                            self.defines.remove(&label);
                        }
                    }
                    i += 2;
                    continue;
                }
                "#include_drs" | "#include" => {
                    let name = next(1)?.to_string();
                    i += 2;
                    if tokens
                        .get(i)
                        .is_some_and(|t| parse_number(&t.text).is_some())
                    {
                        i += 1;
                    }
                    if active {
                        if self.includes.contains(&name) {
                            return Err(error(format!("include cycle through {name}")));
                        }
                        let Some(included) = (self.loader)(&name) else {
                            self.missing.push(name);
                            continue;
                        };
                        self.includes.push(name.clone());
                        self.read(&included, &name)?;
                        self.includes.pop();
                    }
                    continue;
                }
                "if" => {
                    let label = next(1)?.to_string();
                    let on = active && self.is_set(&label);
                    self.conds.push(Cond {
                        parent: active,
                        active: on,
                        taken: on,
                    });
                    i += 2;
                    continue;
                }
                "elseif" => {
                    let label = next(1)?.to_string();
                    let set = self.is_set(&label);
                    let cond = self
                        .conds
                        .last_mut()
                        .ok_or_else(|| error("elseif without if".into()))?;
                    cond.active = cond.parent && !cond.taken && set;
                    cond.taken |= cond.active;
                    i += 2;
                    continue;
                }
                "else" => {
                    let cond = self
                        .conds
                        .last_mut()
                        .ok_or_else(|| error("else without if".into()))?;
                    cond.active = cond.parent && !cond.taken;
                    cond.taken = true;
                }
                "endif" => {
                    self.conds
                        .pop()
                        .ok_or_else(|| error("endif without if".into()))?;
                }
                "start_random" => {
                    let roll = if active { self.rng.below(100) } else { 0 };
                    self.randoms.push(Random {
                        parent: active,
                        roll,
                        sum: 0,
                        active: false,
                    });
                }
                "percent_chance" => {
                    let chance = parse_number(next(1)?)
                        .ok_or_else(|| error("percent_chance needs a number".into()))?;
                    let chance = u32::try_from(chance.raw() >> Fixed::FRAC_BITS).unwrap_or(0);
                    let random = self
                        .randoms
                        .last_mut()
                        .ok_or_else(|| error("percent_chance outside start_random".into()))?;
                    random.active = random.parent
                        && random.roll >= random.sum
                        && random.roll < random.sum + chance;
                    random.sum += chance;
                    i += 2;
                    continue;
                }
                "end_random" => {
                    self.randoms
                        .pop()
                        .ok_or_else(|| error("end_random without start_random".into()))?;
                }
                "{" => {
                    self.blocks += 1;
                    self.in_block = active && target.is_some();
                    if let Some((_, in_attrs)) = &mut target {
                        *in_attrs = true;
                    }
                }
                "}" => {
                    self.blocks = self
                        .blocks
                        .checked_sub(1)
                        .ok_or_else(|| error("} without {".into()))?;
                    self.in_block = false;
                    target = None;
                }
                t if t.starts_with('<') && t.ends_with('>') => {
                    if active {
                        self.sections.push(Section {
                            name: t[1..t.len() - 1].to_string(),
                            commands: Vec::new(),
                        });
                        target = None;
                    }
                }
                t if is_word(t) => {
                    if active {
                        // Commands before any section, such as `override_map_size`, go
                        // into an unnamed leading section.
                        if self.sections.is_empty() {
                            self.sections.push(Section {
                                name: String::new(),
                                commands: Vec::new(),
                            });
                        }
                        let section = self.sections.last_mut().expect("a section exists");
                        if self.in_block {
                            let command = section
                                .commands
                                .last_mut()
                                .ok_or_else(|| error(format!("{t} outside a command")))?;
                            command.attributes.push(Attribute {
                                name: t.to_string(),
                                args: Vec::new(),
                            });
                            target = Some((section.commands.len() - 1, true));
                        } else {
                            section.commands.push(Command {
                                name: t.to_string(),
                                args: Vec::new(),
                                attributes: Vec::new(),
                            });
                            target = Some((section.commands.len() - 1, false));
                        }
                    }
                }
                t => {
                    if active && let Some((index, in_attrs)) = target {
                        let value = self.value(t, file, line)?;
                        let command = &mut self
                            .sections
                            .last_mut()
                            .expect("a command is in a section")
                            .commands[index];
                        match command.attributes.last_mut() {
                            Some(attribute) if in_attrs && self.in_block => {
                                attribute.args.push(value)
                            }
                            _ => command.args.push(value),
                        }
                    }
                }
            }
            i += 1;
        }
        let last = tokens.last().map_or(1, |t| t.line);
        let error = |message: &str| ScriptError {
            file: file.into(),
            line: last,
            message: message.into(),
        };
        if self.includes.is_empty() {
            if !self.conds.is_empty() {
                return Err(error("unterminated if"));
            }
            if !self.randoms.is_empty() {
                return Err(error("unterminated start_random"));
            }
            if self.blocks > 0 {
                return Err(error("unterminated { block"));
            }
        }
        Ok(())
    }
}

impl Script {
    /// Preprocesses and parses `text`; `loader` returns included files by
    /// name, and `rng` decides random choices.
    pub fn parse(
        text: &str,
        context: &Context,
        rng: &mut Rng,
        loader: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Script, ScriptError> {
        let mut reader = Reader {
            context,
            rng,
            loader,
            constants: BTreeMap::new(),
            defines: BTreeSet::new(),
            conds: Vec::new(),
            randoms: Vec::new(),
            sections: Vec::new(),
            blocks: 0,
            in_block: false,
            includes: Vec::new(),
            missing: Vec::new(),
        };
        reader.read(text, "script")?;
        Ok(Script {
            sections: reader.sections,
            constants: reader.constants,
            missing_includes: reader.missing,
        })
    }

    /// The first section with this name.
    pub fn section(&self, name: &str) -> Option<&Section> {
        self.sections.iter().find(|s| s.name == name)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use oar_core::{Fixed, Rng};

    use super::{Context, Script, Value};

    fn parse_with(
        text: &str,
        labels: &[&str],
        seed: u64,
        files: &[(&str, &str)],
    ) -> Result<Script, String> {
        let files: BTreeMap<String, String> = files
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let context = Context {
            labels: labels
                .iter()
                .map(|l| l.to_string())
                .collect::<BTreeSet<_>>(),
        };
        Script::parse(text, &context, &mut Rng::new(seed), &|name: &str| {
            files.get(name).cloned()
        })
        .map_err(|e| e.to_string())
    }

    fn parse(text: &str) -> Script {
        parse_with(text, &[], 1, &[]).unwrap()
    }

    fn first_args(script: &Script, section: &str) -> Vec<Value> {
        script.section(section).unwrap().commands[0].args.clone()
    }

    #[test]
    fn constants_expressions_and_decimals() {
        let s = parse(
            "#const A 3 #const B (A * 2) #const C 1.5 <LAND_GENERATION> base_terrain B C (B / 4) UNKNOWN",
        );
        assert_eq!(
            first_args(&s, "LAND_GENERATION"),
            vec![
                Value::Number(Fixed::from_int(6)),
                Value::Number(Fixed::from_ratio(3, 2)),
                Value::Number(Fixed::from_ratio(3, 2)),
                Value::Name("UNKNOWN".into())
            ]
        );
    }

    #[test]
    fn defines_and_conditions_choose_commands() {
        let s = parse_with(
            "#define X <LAND_GENERATION> if X create_land { terrain_type 1 } elseif ENGINE create_terrain else create_object endif if ENGINE base_terrain 2 endif /* if X ignored_in_comment endif */",
            &["ENGINE"],
            1,
            &[],
        )
        .unwrap();
        let names: Vec<&str> = s
            .section("LAND_GENERATION")
            .unwrap()
            .commands
            .iter()
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(names, vec!["create_land", "base_terrain"]);
        let land = &s.section("LAND_GENERATION").unwrap().commands[0];
        assert_eq!(land.attributes[0].name, "terrain_type");
        assert_eq!(land.attributes[0].args, vec![Value::Number(Fixed::ONE)]);
    }

    #[test]
    fn random_choices_depend_only_on_the_seed() {
        let text = "start_random percent_chance 50 #define A percent_chance 50 #define B end_random <PLAYER_SETUP> if A random_placement endif if B grouped_by_team endif";
        let pick = |seed| {
            parse_with(text, &[], seed, &[])
                .unwrap()
                .section("PLAYER_SETUP")
                .unwrap()
                .commands[0]
                .name
                .clone()
        };
        assert_eq!(pick(5), pick(5));
        let seen: BTreeSet<String> = (0..40).map(pick).collect();
        assert_eq!(seen.len(), 2, "both branches occur: {seen:?}");
        let none =
            parse("start_random percent_chance 0 #define A end_random <PLAYER_SETUP> if A x endif");
        assert!(none.section("PLAYER_SETUP").unwrap().commands.is_empty());
    }

    #[test]
    fn rnd_rolls_within_its_range() {
        for seed in 0..30 {
            let s = parse_with(
                "<OBJECTS_GENERATION> create_object GOLD { number_of_objects rnd(3,5) }",
                &[],
                seed,
                &[],
            )
            .unwrap();
            let n = &s.section("OBJECTS_GENERATION").unwrap().commands[0].attributes[0].args[0];
            let Value::Number(n) = n else { panic!("{n:?}") };
            assert!(
                *n >= Fixed::from_int(3) && *n <= Fixed::from_int(5),
                "{n:?}"
            );
        }
    }

    #[test]
    fn includes_are_read_and_cycles_refused() {
        let s = parse_with(
            "#include_drs a.inc <LAND_GENERATION> base_terrain FROM_A",
            &[],
            1,
            &[("a.inc", "#const FROM_A 7")],
        )
        .unwrap();
        assert_eq!(
            first_args(&s, "LAND_GENERATION"),
            vec![Value::Number(Fixed::from_int(7))]
        );
        let cycle = parse_with(
            "#include_drs a.inc",
            &[],
            1,
            &[
                ("a.inc", "#include_drs b.inc"),
                ("b.inc", "#include_drs a.inc"),
            ],
        );
        assert!(cycle.unwrap_err().contains("cycle"));
        let missing = parse_with("#include_drs missing.inc", &[], 1, &[]).unwrap();
        assert_eq!(
            missing.missing_includes,
            vec!["missing.inc"],
            "skipped, as the game does"
        );
    }

    #[test]
    fn unterminated_structures_are_errors_with_lines() {
        for (text, needle) in [
            ("if X\n<LAND_GENERATION>\n", "if"),
            ("<LAND_GENERATION>\ncreate_land {\nterrain_type 1\n", "{"),
            ("start_random percent_chance 10\n", "start_random"),
            ("endif", "endif"),
            ("/* open comment", "comment"),
        ] {
            let e = parse_with(text, &[], 1, &[]).unwrap_err();
            assert!(e.contains(needle) && e.contains("line"), "{text:?}: {e}");
        }
    }
}
