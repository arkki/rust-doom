//! The configuration file model: every variable is a typed binding
//! (name → kind + range), ported from the vanilla `default_t` table in
//! `m_misc.c` with the Chocolate default-file versioning. Typed
//! accessors per variable (the Doom2Rust review's untyped-binding
//! corruption finding): out-of-range values clamp, unknown names
//! error, and reading a string variable as a number is a type error.

use std::fmt;

/// The persisted file's canonical path (vanilla `DEFAULT_PATH`:
/// `~/.doomrc` under the home directory; the exact location is the
/// platform's concern, the header records it).
pub const DEFAULT_PATH: &str = "~/.doomrc";

/// A variable's kind and range, from the vanilla `defaults[]` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VarKind {
    /// Integer with an inclusive clamp range (`screenblocks` 0..12,
    /// `mouse_sensitivity` 0..15, ...).
    Int { min: i32, max: i32 },
    /// Boolean (`show_messages`, ...).
    Bool,
    /// A chat macro string (`chatmacro0`..`chatmacro9`).
    Str,
}

/// One typed binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Binding {
    name: &'static str,
    kind: VarKind,
}

/// The vanilla variable table (the M5/M7-relevant subset; more arrive
/// with their slices).
const BINDINGS: &[Binding] = &[
    Binding {
        name: "mouse_sensitivity",
        kind: VarKind::Int { min: 0, max: 15 },
    },
    Binding {
        name: "sfx_volume",
        kind: VarKind::Int { min: 0, max: 15 },
    },
    Binding {
        name: "music_volume",
        kind: VarKind::Int { min: 0, max: 15 },
    },
    Binding {
        name: "screenblocks",
        kind: VarKind::Int { min: 0, max: 12 },
    },
    Binding {
        name: "show_messages",
        kind: VarKind::Bool,
    },
    Binding {
        name: "always_run",
        kind: VarKind::Bool,
    },
    Binding {
        name: "chatmacro0",
        kind: VarKind::Str,
    },
];

/// Parse failures.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigError {
    UnknownVariable,
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::UnknownVariable => write!(f, "unknown configuration variable"),
        }
    }
}

impl std::error::Error for ConfigError {}

/// The configuration store: binding name → string value as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    values: Vec<(&'static str, String)>,
}

impl Config {
    /// The vanilla default values (`defaults[]`'s initialisers).
    pub fn with_defaults() -> Config {
        let mut config = Config { values: Vec::new() };
        config.set("mouse_sensitivity", "5").expect("default");
        config.set("sfx_volume", "8").expect("default");
        config.set("music_volume", "8").expect("default");
        config.set("screenblocks", "10").expect("default");
        config.set("show_messages", "true").expect("default");
        config.set("always_run", "false").expect("default");
        config.set("chatmacro0", HU_STR_DEFAULT).expect("default");
        config
    }
}

impl Config {
    /// Sets a variable by name; clamps to the range, errors on unknown
    /// names.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), ConfigError> {
        let binding = BINDINGS
            .iter()
            .find(|b| b.name == name)
            .ok_or(ConfigError::UnknownVariable)?;
        let value = match binding.kind {
            VarKind::Int { min, max } => {
                let parsed: i32 = value.parse().unwrap_or(match value.strip_prefix('-') {
                    Some(_) => min,
                    None => max,
                });
                format!("{}", parsed.clamp(min, max))
            }
            VarKind::Bool => {
                let parsed = matches!(value, "true" | "TRUE" | "True" | "1" | "on" | "yes");
                format!("{}", parsed)
            }
            VarKind::Str => value.to_string(),
        };
        match self.values.iter_mut().find(|(n, _)| *n == name) {
            Some((_, slot)) => *slot = value,
            None => self.values.push((binding.name, value)),
        }
        Ok(())
    }

    /// The integer value of a variable, `None` for non-int bindings.
    pub fn get_i32(&self, name: &str) -> Option<i32> {
        let binding = BINDINGS.iter().find(|b| b.name == name)?;
        let (_, value) = self.values.iter().find(|(n, _)| *n == name)?;
        match binding.kind {
            VarKind::Int { .. } => value.parse().ok(),
            _ => None,
        }
    }

    /// The boolean value of a variable, `None` for non-bool bindings.
    pub fn get_bool(&self, name: &str) -> Option<bool> {
        let binding = BINDINGS.iter().find(|b| b.name == name)?;
        let (_, value) = self.values.iter().find(|(n, _)| *n == name)?;
        match binding.kind {
            VarKind::Bool => Some(value == "true"),
            _ => None,
        }
    }

    /// The string value of a variable, `None` for non-string bindings.
    pub fn get_str(&self, name: &str) -> Option<&str> {
        let binding = BINDINGS.iter().find(|b| b.name == name)?;
        let (_, value) = self.values.iter().find(|(n, _)| *n == name)?;
        match binding.kind {
            VarKind::Str => Some(value.as_str()),
            _ => None,
        }
    }
}

/// The default chat macro (`HUSTR_CHATMACRO0` in vanilla).
const HU_STR_DEFAULT: &str = "No information available";

/// The persisted file format: a header comment naming the path, then
/// one `name = value` line per set variable (vanilla's default file
/// layout).
impl fmt::Display for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "# DOOM configuration file: {}", DEFAULT_PATH)?;
        for (name, value) in &self.values {
            writeln!(f, "{} = {}", name, value)?;
        }
        Ok(())
    }
}

impl std::default::Default for Config {
    fn default() -> Config {
        Config::with_defaults()
    }
}

impl Config {
    /// Parses the persisted format. Unknown lines are ignored (the
    /// vanilla parser skips what it does not bind).
    pub fn parse(text: &str) -> Result<Config, ConfigError> {
        let mut config = Config { values: Vec::new() };
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((name, value)) = line.split_once('=') {
                let _ = config.set(name.trim(), value.trim());
            }
        }
        Ok(config)
    }
}
