//! TOML configuration loading and compilation into runtime shortcuts.

use crate::{
    engine::Engine,
    keymap::{self, MOD_COMMAND, MOD_CONTROL, MOD_OPTION, MOD_SHIFT, Modifiers},
};
use serde::Deserialize;
use std::{collections::BTreeMap, fmt, fs, path::Path};

/// Parsed TOML configuration, before validation and compilation.
#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// Engine-wide settings.
    pub engine: EngineConfig,
    /// Map of `"modifiers+key"` to a label that is printed when it fires.
    pub shortcuts: BTreeMap<String, String>,
}

/// Where the `CGEventTap` is installed.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum TapLocation {
    /// Lowest-level tap: sees events before they are delivered to any app.
    ///
    /// Available for advanced use, but Apple restricts HID-level taps, so
    /// this may require elevated privileges.
    Hid,
    /// Session-level tap: the default, suitable for ordinary users.
    #[default]
    Session,
    /// Session tap annotated with the target application.
    Annotations,
}

/// Engine-wide settings from the `[engine]` TOML table.
#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq)]
#[serde(default, deny_unknown_fields)]
pub struct EngineConfig {
    /// Make the built-in logger print raw key events too. Custom handlers
    /// registered with `Engine::on_event` always receive them.
    pub log_all_keys: bool,
    /// Location at which the event tap is installed.
    pub tap_location: TapLocation,
}

/// A validated shortcut, ready for matching against key events.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shortcut {
    /// Canonical form of the combo (e.g. `cmd+shift+k`).
    pub combo: String,
    /// Text printed when the shortcut fires; falls back to [`Shortcut::combo`].
    pub label: String,
    /// Exact modifiers required for a match.
    pub modifiers: Modifiers,
    /// macOS virtual keycode of the key.
    pub keycode: u16,
}

impl Shortcut {
    /// Matching is exact: extra modifiers (e.g. holding Option as well)
    /// prevent a shortcut from firing. Unrelated flag bits (Caps Lock, Fn,
    /// numeric pad) are ignored.
    pub fn matches(&self, keycode: u16, flags: u64) -> bool {
        const RELEVANT: u64 = MOD_SHIFT | MOD_CONTROL | MOD_OPTION | MOD_COMMAND;
        self.keycode == keycode && self.modifiers.to_cg_flags() == flags & RELEVANT
    }
}

/// Validated configuration used by the engine at runtime.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RuntimeConfig {
    /// Whether the built-in logger prints raw key events.
    pub log_all_keys: bool,
    /// Location at which the event tap is installed.
    pub tap_location: TapLocation,
    /// Compiled shortcuts in sorted config order.
    pub shortcuts: Vec<Shortcut>,
}

/// Errors produced while loading, parsing, or compiling configuration.
#[derive(Debug)]
pub enum ConfigError {
    /// The config file could not be read.
    Io(std::io::Error),
    /// The text is not valid TOML or does not match the expected schema.
    Parse(toml::de::Error),
    /// A shortcut is invalid or conflicts with another shortcut.
    Shortcut {
        /// The offending shortcut string.
        combo: String,
        /// Human-readable reason the shortcut was rejected.
        reason: String,
    },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "could not read config file: {error}"),
            Self::Parse(error) => write!(f, "invalid TOML config: {error}"),
            Self::Shortcut { combo, reason } => {
                write!(f, "invalid shortcut `{combo}`: {reason}")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

impl From<std::io::Error> for ConfigError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<toml::de::Error> for ConfigError {
    fn from(error: toml::de::Error) -> Self {
        Self::Parse(error)
    }
}

impl Config {
    /// Read and parse a config file from disk.
    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        Self::parse(&fs::read_to_string(path)?)
    }

    /// Parse configuration from TOML text. Unknown fields are rejected.
    pub fn parse(text: &str) -> Result<Self, ConfigError> {
        Ok(toml::from_str(text)?)
    }

    /// Validate the config and build a ready-to-run [`Engine`].
    pub fn into_engine(self) -> Result<Engine, ConfigError> {
        Engine::from_config(self)
    }

    /// Validate and compile all shortcut strings into keycodes.
    ///
    /// Shortcuts that normalize to the same modifiers and keycode (for example
    /// `cmd+shift+k` and `command + shift + K`) are rejected. Whitespace-only
    /// labels fall back to the canonical combo.
    pub fn into_runtime(self) -> Result<RuntimeConfig, ConfigError> {
        // Parse every combo first so malformed entries are reported before
        // duplicate detection runs.
        let mut parsed = Vec::with_capacity(self.shortcuts.len());
        for (combo, label) in self.shortcuts {
            let (modifiers, keycode) =
                keymap::parse_combo(&combo).map_err(|reason| ConfigError::Shortcut {
                    combo: combo.clone(),
                    reason: reason.to_string(),
                })?;
            parsed.push((combo, modifiers, keycode, label));
        }

        // Group in first-seen (sorted config) order so the reported conflict
        // is stable regardless of map iteration order.
        let mut groups: Vec<((Modifiers, u16), Vec<usize>)> = Vec::new();
        for (index, (_, modifiers, keycode, _)) in parsed.iter().enumerate() {
            let key = (*modifiers, *keycode);
            match groups.iter_mut().find(|(existing, _)| *existing == key) {
                Some((_, indices)) => indices.push(index),
                None => groups.push((key, vec![index])),
            }
        }
        if let Some((_, indices)) = groups.iter().find(|(_, indices)| indices.len() > 1) {
            let duplicate = parsed[indices[1]].0.clone();
            let others: Vec<&str> = indices
                .iter()
                .filter(|&&index| index != indices[1])
                .map(|&index| parsed[index].0.as_str())
                .collect();
            return Err(ConfigError::Shortcut {
                combo: duplicate,
                reason: format!(
                    "duplicate shortcut; the same key and modifiers are also defined as `{}`",
                    others.join("`, `")
                ),
            });
        }

        let mut shortcuts = Vec::with_capacity(parsed.len());
        for (_, modifiers, keycode, label) in parsed {
            let key = keymap::key_name(keycode);
            let canonical = if modifiers == Modifiers::default() {
                key
            } else {
                format!("{modifiers}+{key}")
            };
            let trimmed = label.trim();
            let label = if trimmed.is_empty() {
                canonical.clone()
            } else {
                trimmed.to_string()
            };

            shortcuts.push(Shortcut {
                combo: canonical,
                label,
                modifiers,
                keycode,
            });
        }

        Ok(RuntimeConfig {
            log_all_keys: self.engine.log_all_keys,
            tap_location: self.engine.tap_location,
            shortcuts,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
        [engine]
        log_all_keys = true
        tap_location = "session"

        [shortcuts]
        "cmd+shift+k" = "Quick search"
        "alt+space" = "Launcher"
        "ctrl+opt+delete" = ""
    "#;

    #[test]
    fn parses_and_compiles_config() {
        let runtime = Config::parse(SAMPLE).unwrap().into_runtime().unwrap();
        assert!(runtime.log_all_keys);
        assert_eq!(runtime.tap_location, TapLocation::Session);
        assert_eq!(runtime.shortcuts.len(), 3);

        let find = |combo: &str| {
            runtime
                .shortcuts
                .iter()
                .find(|shortcut| shortcut.combo == combo)
                .unwrap_or_else(|| panic!("missing shortcut `{combo}`"))
        };

        let quick_search = find("cmd+shift+k");
        assert_eq!(quick_search.label, "Quick search");
        let with_shift = Modifiers {
            command: true,
            shift: true,
            ..Default::default()
        };
        let without_shift = Modifiers {
            command: true,
            ..Default::default()
        };
        assert!(quick_search.matches(40, with_shift.to_cg_flags()));
        assert!(!quick_search.matches(40, without_shift.to_cg_flags()));
        assert!(quick_search.matches(40, with_shift.to_cg_flags() | 0x0001_0000)); // Caps Lock ignored

        assert_eq!(find("alt+space").label, "Launcher");

        let unlabeled = find("ctrl+alt+delete");
        assert_eq!(unlabeled.label, unlabeled.combo);
    }

    #[test]
    fn defaults_are_applied() {
        let runtime = Config::parse("").unwrap().into_runtime().unwrap();
        assert!(!runtime.log_all_keys);
        assert_eq!(runtime.tap_location, TapLocation::Session);
        assert!(runtime.shortcuts.is_empty());
    }

    #[test]
    fn empty_config_is_valid() {
        for text in ["", "# only a comment\n"] {
            let config = Config::parse(text).unwrap();
            assert_eq!(config, Config::default());
            let runtime = config.into_runtime().unwrap();
            assert_eq!(runtime.tap_location, TapLocation::Session);
            assert!(runtime.shortcuts.is_empty());
        }
    }

    #[test]
    fn invalid_shortcut_is_reported() {
        let error = Config::parse("[shortcuts]\n\"cmd+nope\" = \"x\"\n")
            .unwrap()
            .into_runtime()
            .unwrap_err();
        assert!(matches!(error, ConfigError::Shortcut { .. }));
        assert_eq!(
            error.to_string(),
            "invalid shortcut `cmd+nope`: unknown key `nope` in shortcut `cmd+nope`"
        );
    }

    #[test]
    fn unknown_fields_are_rejected() {
        let error = Config::parse("[engine]\ntap_locaton = \"session\"\n").unwrap_err();
        assert!(matches!(error, ConfigError::Parse(_)));
        assert!(error.to_string().contains("tap_locaton"));

        let error = Config::parse("[shortcut]\n\"cmd+k\" = \"oops\"\n").unwrap_err();
        assert!(matches!(error, ConfigError::Parse(_)));
        assert!(error.to_string().contains("shortcut"));
    }

    #[test]
    fn invalid_tap_location_is_rejected() {
        let error = Config::parse("[engine]\ntap_location = \"orbit\"\n").unwrap_err();
        assert!(matches!(error, ConfigError::Parse(_)));
        assert!(error.to_string().contains("orbit"));
    }

    #[test]
    fn duplicate_toml_key_is_rejected() {
        let error =
            Config::parse("[shortcuts]\n\"cmd+k\" = \"one\"\n\"cmd+k\" = \"two\"\n").unwrap_err();
        assert!(matches!(error, ConfigError::Parse(_)));
        assert!(
            error.to_string().to_ascii_lowercase().contains("duplicate"),
            "unexpected error: {error}"
        );
    }

    #[test]
    fn duplicate_normalized_shortcuts_are_rejected() {
        let error = Config::parse(
            "[shortcuts]\n\"cmd+shift+k\" = \"first\"\n\"command + shift + K\" = \"second\"\n",
        )
        .unwrap()
        .into_runtime()
        .unwrap_err();
        let ConfigError::Shortcut { combo, reason } = &error else {
            panic!("unexpected error: {error}");
        };
        assert_eq!(combo, "command + shift + K");
        assert!(reason.contains("cmd+shift+k"));
        assert!(
            error
                .to_string()
                .starts_with("invalid shortcut `command + shift + K`:")
        );
    }

    #[test]
    fn duplicate_normalized_shortcuts_name_all_conflicts() {
        let error = Config::parse(
            r#"
            [shortcuts]
            "cmd+shift+k" = "first"
            "command + shift + K" = "second"
            "cmd+shift+keycode:40" = "third"
            "#,
        )
        .unwrap()
        .into_runtime()
        .unwrap_err();
        let ConfigError::Shortcut { combo, reason } = &error else {
            panic!("unexpected error: {error}");
        };
        assert_eq!(combo, "cmd+shift+keycode:40");
        assert!(
            reason.contains("cmd+shift+k"),
            "unexpected reason: {reason}"
        );
        assert!(
            reason.contains("command + shift + K"),
            "unexpected reason: {reason}"
        );
        assert!(error.to_string().contains("cmd+shift+keycode:40"));
    }

    #[test]
    fn duplicate_normalized_shortcuts_report_first_conflict_deterministically() {
        const TWO_GROUPS: &str = r#"
            [shortcuts]
            "cmd+a" = "one"
            "command + A" = "two"
            "alt+b" = "three"
            "option + B" = "four"
        "#;

        // Repeat so a hash-order-dependent implementation would fail.
        for _ in 0..8 {
            let error = Config::parse(TWO_GROUPS)
                .unwrap()
                .into_runtime()
                .unwrap_err();
            let ConfigError::Shortcut { combo, reason } = &error else {
                panic!("unexpected error: {error}");
            };
            // `alt+b` sorts before `cmd+a`, so its conflict is reported first.
            assert_eq!(combo, "option + B");
            assert!(reason.contains("alt+b"), "unexpected reason: {reason}");
            assert!(!reason.contains("cmd+a"), "unexpected reason: {reason}");
        }
    }

    #[test]
    fn labels_are_trimmed_and_whitespace_only_labels_fall_back() {
        let runtime = Config::parse(
            "[shortcuts]\n\"cmd+shift+k\" = \"   \"\n\"alt+space\" = \"  Launcher  \"\n",
        )
        .unwrap()
        .into_runtime()
        .unwrap();

        let find = |combo: &str| {
            runtime
                .shortcuts
                .iter()
                .find(|shortcut| shortcut.combo == combo)
                .unwrap_or_else(|| panic!("missing shortcut `{combo}`"))
        };
        assert_eq!(find("cmd+shift+k").label, "cmd+shift+k");
        assert_eq!(find("alt+space").label, "Launcher");
    }

    #[test]
    fn raw_keycode_shortcuts_are_supported() {
        let runtime =
            Config::parse("[shortcuts]\n\"keycode:0\" = \"\"\n\"cmd+keycode:65535\" = \"raw\"\n")
                .unwrap()
                .into_runtime()
                .unwrap();

        assert_eq!(runtime.shortcuts.len(), 2);
        let find = |combo: &str| {
            runtime
                .shortcuts
                .iter()
                .find(|shortcut| shortcut.combo == combo)
                .unwrap_or_else(|| panic!("missing shortcut `{combo}`"))
        };
        assert_eq!(find("a").keycode, 0);
        assert_eq!(find("a").label, "a");
        assert_eq!(find("cmd+#65535").keycode, u16::MAX);
        assert_eq!(find("cmd+#65535").label, "raw");
    }
}
