//! Mapping between human-readable shortcut strings and macOS virtual keycodes.
//!
//! Keycodes are the USB/ANSI virtual keycodes used by `CGEvent` (see
//! `CGEventGetIntegerValueField` with `kCGKeyboardEventKeycode`). They describe
//! physical keys, so the same keycode can produce different characters on
//! different keyboard layouts.

use std::fmt;

/// Modifier bit for Shift in raw `CGEventFlags`.
pub const MOD_SHIFT: u64 = 0x0002_0000;
/// Modifier bit for Control in raw `CGEventFlags`.
pub const MOD_CONTROL: u64 = 0x0004_0000;
/// Modifier bit for Option (Alt) in raw `CGEventFlags`.
pub const MOD_OPTION: u64 = 0x0008_0000;
/// Modifier bit for Command in raw `CGEventFlags`.
pub const MOD_COMMAND: u64 = 0x0010_0000;

/// The four modifiers the engine cares about. Caps Lock, Fn, and numeric-pad
/// bits are deliberately ignored.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct Modifiers {
    /// Command (⌘) is held.
    pub command: bool,
    /// Control (⌃) is held.
    pub control: bool,
    /// Option / Alt (⌥) is held.
    pub option: bool,
    /// Shift (⇧) is held.
    pub shift: bool,
}

impl Modifiers {
    /// Extract the four tracked modifiers from raw `CGEventFlags`.
    pub fn from_cg_flags(flags: u64) -> Self {
        Self {
            command: flags & MOD_COMMAND != 0,
            control: flags & MOD_CONTROL != 0,
            option: flags & MOD_OPTION != 0,
            shift: flags & MOD_SHIFT != 0,
        }
    }

    /// Convert the four tracked modifiers into raw `CGEventFlags` bits.
    pub fn to_cg_flags(self) -> u64 {
        let mut flags = 0;
        if self.command {
            flags |= MOD_COMMAND;
        }
        if self.control {
            flags |= MOD_CONTROL;
        }
        if self.option {
            flags |= MOD_OPTION;
        }
        if self.shift {
            flags |= MOD_SHIFT;
        }
        flags
    }

    /// Parse a single modifier token such as `cmd`, `control`, or `alt`.
    pub fn parse(token: &str) -> Option<Self> {
        let mut mods = Self::default();
        match token.to_ascii_lowercase().as_str() {
            "cmd" | "command" | "super" | "meta" => mods.command = true,
            "ctrl" | "control" => mods.control = true,
            "alt" | "opt" | "option" | "alternate" => mods.option = true,
            "shift" => mods.shift = true,
            _ => return None,
        }
        Some(mods)
    }
}

impl fmt::Display for Modifiers {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = Vec::with_capacity(4);
        if self.command {
            parts.push("cmd");
        }
        if self.control {
            parts.push("ctrl");
        }
        if self.option {
            parts.push("alt");
        }
        if self.shift {
            parts.push("shift");
        }
        f.write_str(&parts.join("+"))
    }
}

/// Known key names and their macOS virtual keycodes. Multiple aliases can map
/// to the same keycode; the first entry for a keycode is its canonical name
/// (used by [`key_name`]), and later entries are accepted as aliases.
///
/// Entries are ordered by keycode; aliases are kept next to their canonical
/// name. The function keys are spread across the keycode space and are marked
/// with comments where they appear.
pub const KEYCODES: &[(&str, u16)] = &[
    // Letters.
    ("a", 0),
    ("s", 1),
    ("d", 2),
    ("f", 3),
    ("h", 4),
    ("g", 5),
    ("z", 6),
    ("x", 7),
    ("c", 8),
    ("v", 9),
    ("section", 10), // ISO keyboards only
    ("b", 11),
    ("q", 12),
    ("w", 13),
    ("e", 14),
    ("r", 15),
    ("y", 16),
    ("t", 17),
    // Digits and punctuation.
    ("1", 18),
    ("2", 19),
    ("3", 20),
    ("4", 21),
    ("6", 22),
    ("5", 23),
    ("equal", 24),
    ("plus", 24),
    ("9", 25),
    ("7", 26),
    ("minus", 27),
    ("8", 28),
    ("0", 29),
    ("rightbracket", 30),
    ("o", 31),
    ("u", 32),
    ("leftbracket", 33),
    ("i", 34),
    ("p", 35),
    // Return, editing keys, and modifiers.
    ("return", 36),
    ("enter", 36),
    ("l", 37),
    ("j", 38),
    ("quote", 39),
    ("k", 40),
    ("semicolon", 41),
    ("backslash", 42),
    ("comma", 43),
    ("slash", 44),
    ("n", 45),
    ("m", 46),
    ("period", 47),
    ("tab", 48),
    ("space", 49),
    ("grave", 50),
    ("delete", 51),
    ("backspace", 51),
    ("escape", 53),
    ("esc", 53),
    ("rightcmd", 54),
    ("cmd", 55),
    ("shift", 56),
    ("capslock", 57),
    ("alt", 58),
    ("ctrl", 59),
    ("rightshift", 60),
    ("rightalt", 61),
    ("rightctrl", 62),
    ("fn", 63),
    // Function keys, keypad, and media keys.
    ("f17", 64),
    ("keypad.", 65),
    ("keypaddecimal", 65),
    ("keypad*", 67),
    ("keypadmultiply", 67),
    ("keypad+", 69),
    ("keypadplus", 69),
    ("keypadclear", 71),
    ("volumeup", 72),
    ("volumedown", 73),
    ("mute", 74),
    ("keypad/", 75),
    ("keypaddivide", 75),
    ("keypadenter", 76),
    ("keypad-", 78),
    ("keypadminus", 78),
    ("f18", 79),
    ("f19", 80),
    ("keypad=", 81),
    ("keypadequals", 81),
    ("keypad0", 82),
    ("keypad1", 83),
    ("keypad2", 84),
    ("keypad3", 85),
    ("keypad4", 86),
    ("keypad5", 87),
    ("keypad6", 88),
    ("keypad7", 89),
    ("f20", 90),
    ("keypad8", 91),
    ("keypad9", 92),
    ("f5", 96),
    ("f6", 97),
    ("f7", 98),
    ("f3", 99),
    ("f8", 100),
    ("f9", 101),
    ("f11", 103),
    ("f13", 105),
    ("f16", 106),
    ("f14", 107),
    ("f10", 109),
    ("contextualmenu", 110),
    ("f12", 111),
    ("f15", 113),
    ("help", 114),
    // Navigation keys and remaining function keys.
    ("home", 115),
    ("pageup", 116),
    ("forwarddelete", 117),
    ("f4", 118),
    ("end", 119),
    ("f2", 120),
    ("pagedown", 121),
    ("f1", 122),
    ("left", 123),
    ("right", 124),
    ("down", 125),
    ("up", 126),
];

/// Look up a key by name. `keycode:N` accepts any raw virtual keycode from 0
/// through [`u16::MAX`], which is useful for keys not covered by [`KEYCODES`].
pub fn parse_key(name: &str) -> Option<u16> {
    let lower = name.to_ascii_lowercase();
    if let Some(raw) = lower.strip_prefix("keycode:") {
        return raw.parse::<u16>().ok();
    }
    KEYCODES
        .iter()
        .find(|(key, _)| *key == lower)
        .map(|(_, code)| *code)
}

/// Human-readable name for a virtual keycode, or `#N` when unknown.
pub fn key_name(keycode: u16) -> String {
    KEYCODES
        .iter()
        .find(|(_, code)| *code == keycode)
        .map(|(name, _)| (*name).to_string())
        .unwrap_or_else(|| format!("#{keycode}"))
}

/// Reason a shortcut string could not be parsed as modifiers plus one key.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ComboParseError {
    /// The shortcut contains an empty token, for example `cmd++k`.
    EmptyToken {
        /// The shortcut string that was parsed.
        combo: String,
    },
    /// More than one non-modifier token was supplied, for example `a+k`.
    MultipleKeys {
        /// The shortcut string that was parsed.
        combo: String,
    },
    /// A key token is neither a known name nor a valid `keycode:N` value.
    UnknownKey {
        /// The shortcut string that was parsed.
        combo: String,
        /// The unrecognized key token.
        key: String,
    },
    /// Only modifiers were supplied; a shortcut needs exactly one key.
    ModifierOnly {
        /// The shortcut string that was parsed.
        combo: String,
    },
}

impl fmt::Display for ComboParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyToken { combo } => write!(f, "empty token in shortcut `{combo}`"),
            Self::MultipleKeys { combo } => write!(f, "more than one key in shortcut `{combo}`"),
            Self::UnknownKey { combo, key } => {
                write!(f, "unknown key `{key}` in shortcut `{combo}`")
            }
            Self::ModifierOnly { combo } => {
                write!(f, "modifier-only shortcuts are not supported: `{combo}`")
            }
        }
    }
}

impl std::error::Error for ComboParseError {}

/// Rewrite the `keypad+` key name to its `+`-free alias before tokenization.
///
/// The canonical name for keycode 69 contains the token separator, so it must
/// be replaced before [`parse_combo`] splits the string on `+`.
fn normalize_keypad_plus(combo: &str) -> String {
    const KEY_NAME: &str = "keypad+";
    const ALIAS: &str = "keypadplus";

    let mut normalized = String::with_capacity(combo.len());
    let mut rest = combo;
    loop {
        match rest.to_ascii_lowercase().find(KEY_NAME) {
            Some(index) => {
                normalized.push_str(&rest[..index]);
                normalized.push_str(ALIAS);
                rest = &rest[index + KEY_NAME.len()..];
            }
            None => {
                normalized.push_str(rest);
                break;
            }
        }
    }
    normalized
}

/// Parse a shortcut such as `cmd+shift+k` into modifiers and a keycode.
///
/// Token order is irrelevant, whitespace around `+` is ignored, and modifier
/// aliases may be combined (for example `command + shift + K`). The key name
/// `keypad+` is accepted even though it contains `+`; it is normalized to the
/// `keypadplus` alias before tokenization. A shortcut must contain exactly one
/// key token; modifier-only combinations are an error.
pub fn parse_combo(combo: &str) -> Result<(Modifiers, u16), ComboParseError> {
    let normalized = normalize_keypad_plus(combo);
    let mut modifiers = Modifiers::default();
    let mut key = None;

    for raw in normalized.split('+') {
        let token = raw.trim();
        if token.is_empty() {
            return Err(ComboParseError::EmptyToken {
                combo: combo.to_string(),
            });
        }
        if let Some(mods) = Modifiers::parse(token) {
            modifiers.command |= mods.command;
            modifiers.control |= mods.control;
            modifiers.option |= mods.option;
            modifiers.shift |= mods.shift;
            continue;
        }
        if key.is_some() {
            return Err(ComboParseError::MultipleKeys {
                combo: combo.to_string(),
            });
        }
        key = Some(parse_key(token).ok_or_else(|| ComboParseError::UnknownKey {
            combo: combo.to_string(),
            key: token.to_string(),
        })?);
    }

    match key {
        Some(keycode) => Ok((modifiers, keycode)),
        None => Err(ComboParseError::ModifierOnly {
            combo: combo.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn parses_modifier_aliases() {
        let (mods, keycode) = parse_combo("command + shift + K").unwrap();
        assert_eq!(
            mods,
            Modifiers {
                command: true,
                shift: true,
                ..Default::default()
            }
        );
        assert_eq!(keycode, 40);

        let (mods, keycode) = parse_combo("ctrl+opt+space").unwrap();
        assert_eq!(
            mods,
            Modifiers {
                control: true,
                option: true,
                ..Default::default()
            }
        );
        assert_eq!(keycode, 49);
    }

    #[test]
    fn parses_special_keys_and_raw_keycodes() {
        assert_eq!(parse_combo("escape").unwrap().1, 53);
        assert_eq!(parse_combo("alt+f1").unwrap().1, 122);
        assert_eq!(parse_combo("cmd+keycode:117").unwrap().1, 117);
        assert_eq!(parse_combo("cmd+plus").unwrap().1, 24);
        assert_eq!(parse_key("keycode:0"), Some(0));
        assert_eq!(parse_key("keycode:65535"), Some(u16::MAX));
        assert_eq!(parse_key("keycode:65536"), None);
    }

    #[test]
    fn keypad_plus_shortcuts_parse() {
        for combo in ["keypad+", "cmd+keypad+", "KEYPAD+", "Cmd + Keypad+"] {
            let (modifiers, keycode) =
                parse_combo(combo).unwrap_or_else(|error| panic!("`{combo}` failed: {error}"));
            assert_eq!(keycode, 69, "`{combo}`");
            if combo.to_ascii_lowercase().contains("cmd") {
                assert_eq!(
                    modifiers,
                    Modifiers {
                        command: true,
                        ..Default::default()
                    },
                    "`{combo}` gained unexpected modifiers"
                );
            } else {
                assert_eq!(
                    modifiers,
                    Modifiers::default(),
                    "`{combo}` gained modifiers"
                );
            }
        }
        assert_eq!(key_name(69), "keypad+");
    }

    #[test]
    fn keypad_plus_and_keypadplus_are_equivalent() {
        assert_eq!(normalize_keypad_plus("cmd+Keypad+"), "cmd+keypadplus");
        assert_eq!(parse_combo("keypad+"), parse_combo("keypadplus"));
        assert_eq!(parse_combo("cmd+keypad+"), parse_combo("cmd+keypadplus"));
        assert_eq!(parse_key("KEYPAD+"), Some(69));
        assert_eq!(parse_key("keypadplus"), Some(69));
    }

    #[test]
    fn every_function_key_parses() {
        let expected = [
            122, // f1
            120, // f2
            99,  // f3
            118, // f4
            96,  // f5
            97,  // f6
            98,  // f7
            100, // f8
            101, // f9
            109, // f10
            103, // f11
            111, // f12
            105, // f13
            107, // f14
            113, // f15
            106, // f16
            64,  // f17
            79,  // f18
            80,  // f19
            90,  // f20
        ];
        for (index, keycode) in expected.iter().enumerate() {
            let name = format!("f{}", index + 1);
            assert_eq!(
                parse_key(&name),
                Some(*keycode),
                "`{name}` has the wrong keycode"
            );
            assert_eq!(parse_combo(&format!("cmd+{name}")).unwrap().1, *keycode);
        }
    }

    #[test]
    fn keycode_names_are_unique_and_first_alias_is_canonical() {
        let mut names = BTreeSet::new();
        for (name, _) in KEYCODES {
            assert_eq!(
                *name,
                name.to_ascii_lowercase(),
                "key name `{name}` is not lowercase"
            );
            assert!(names.insert(*name), "duplicate key name `{name}`");
        }

        for (_, keycode) in KEYCODES {
            let first = KEYCODES.iter().find(|(_, code)| code == keycode).unwrap().0;
            assert_eq!(
                key_name(*keycode),
                first,
                "first alias for keycode {keycode}"
            );
            assert_eq!(parse_key(first), Some(*keycode));
        }

        assert_eq!(key_name(24), "equal");
        assert_eq!(key_name(36), "return");
        assert_eq!(parse_key("plus"), Some(24));
        assert_eq!(parse_key("enter"), Some(36));
    }

    #[test]
    fn modifier_only_shortcuts_are_rejected() {
        for combo in ["cmd", "shift", "cmd+shift", "ctrl+alt+option"] {
            let error = parse_combo(combo).unwrap_err();
            assert_eq!(
                error,
                ComboParseError::ModifierOnly {
                    combo: combo.to_string()
                }
            );
            assert!(
                error
                    .to_string()
                    .contains("modifier-only shortcuts are not supported"),
                "unexpected message: {error}"
            );
        }
    }

    #[test]
    fn rejects_bad_shortcuts() {
        assert_eq!(
            parse_combo("cmd"),
            Err(ComboParseError::ModifierOnly {
                combo: "cmd".to_string()
            })
        );
        assert_eq!(
            parse_combo("cmd+"),
            Err(ComboParseError::EmptyToken {
                combo: "cmd+".to_string()
            })
        );
        assert_eq!(
            parse_combo("cmd+notakey"),
            Err(ComboParseError::UnknownKey {
                combo: "cmd+notakey".to_string(),
                key: "notakey".to_string(),
            })
        );
        assert_eq!(
            parse_combo("a+k"),
            Err(ComboParseError::MultipleKeys {
                combo: "a+k".to_string()
            })
        );
        assert_eq!(
            parse_combo("cmd+keycode:abc"),
            Err(ComboParseError::UnknownKey {
                combo: "cmd+keycode:abc".to_string(),
                key: "keycode:abc".to_string(),
            })
        );
    }

    #[test]
    fn flags_round_trip() {
        let mods = Modifiers {
            command: true,
            control: true,
            option: true,
            shift: true,
        };
        assert_eq!(Modifiers::from_cg_flags(mods.to_cg_flags()), mods);
        assert_eq!(mods.to_string(), "cmd+ctrl+alt+shift");
        assert_eq!(Modifiers::default().to_string(), "");
    }

    #[test]
    fn key_name_is_readable() {
        assert_eq!(key_name(0), "a");
        assert_eq!(key_name(49), "space");
        assert_eq!(key_name(2), "d");
        assert_eq!(key_name(122), "f1");
        assert_eq!(key_name(118), "f4");
        assert_eq!(key_name(120), "f2");
        assert_eq!(key_name(117), "forwarddelete");
        assert_eq!(key_name(255), "#255");
    }
}
