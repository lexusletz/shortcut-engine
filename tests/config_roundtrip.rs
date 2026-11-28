use shortcut_engine::{
    ComboParseError, Config, ConfigError, MOD_COMMAND, MOD_CONTROL, MOD_OPTION, MOD_SHIFT,
    TapLocation, parse_combo,
};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(0);

struct ConfigDirs {
    root: PathBuf,
}

impl ConfigDirs {
    fn new(label: &str) -> Self {
        let id = NEXT_TEST_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is before the epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "shortcut-engine-config-{label}-{}-{nanos}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp config dir");
        Self { root }
    }

    fn write(&self, name: &str, text: &str) -> PathBuf {
        let path = self.root.join(name);
        fs::write(&path, text).expect("write temp config");
        path
    }
}

impl Drop for ConfigDirs {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn loads_compiles_and_exposes_runtime_and_engine_state() {
    let dirs = ConfigDirs::new("roundtrip");
    let path = dirs.write(
        "shortcuts.toml",
        r#"
[engine]
log_all_keys = true
tap_location = "annotations"

[shortcuts]
"cmd+shift+k" = "  Quick search  "
"alt+space" = "Launcher"
"ctrl+opt+delete" = ""
"cmd+f11" = "Function key"
"plus" = "Plus key"
"return" = "Enter"
"#,
    );

    let config = Config::load(&path).expect("load temp config");
    let runtime = config
        .clone()
        .into_runtime()
        .expect("compile runtime config");
    let engine = config.into_engine().expect("build engine");

    assert!(runtime.log_all_keys);
    assert_eq!(runtime.tap_location, TapLocation::Annotations);
    assert_eq!(engine.log_all_keys(), runtime.log_all_keys);
    assert_eq!(engine.tap_location(), runtime.tap_location);
    assert_eq!(engine.shortcuts(), runtime.shortcuts.as_slice());
    assert_eq!(runtime.shortcuts.len(), 6);

    let find = |combo: &str| {
        runtime
            .shortcuts
            .iter()
            .find(|shortcut| shortcut.combo == combo)
            .unwrap_or_else(|| panic!("missing shortcut `{combo}`"))
    };

    let quick_search = find("cmd+shift+k");
    assert_eq!(quick_search.label, "Quick search");
    assert_eq!(quick_search.keycode, 40);
    assert_eq!(
        quick_search.modifiers.to_cg_flags(),
        MOD_COMMAND | MOD_SHIFT
    );
    assert!(quick_search.matches(40, MOD_COMMAND | MOD_SHIFT | 0x0001_0000));
    assert!(!quick_search.matches(40, MOD_COMMAND));

    assert_eq!(find("alt+space").label, "Launcher");
    let unlabeled = find("ctrl+alt+delete");
    assert_eq!(unlabeled.label, unlabeled.combo);
    assert_eq!(unlabeled.keycode, 51);
    assert_eq!(find("cmd+f11").label, "Function key");
    assert_eq!(find("cmd+f11").keycode, 103);
    assert_eq!(find("equal").label, "Plus key");
    assert_eq!(find("equal").keycode, 24);
    assert_eq!(find("return").label, "Enter");
}

#[test]
fn aliases_are_normalized_and_combo_errors_are_reexported() {
    let runtime = Config::parse(
        r#"
[shortcuts]
"command + shift + K" = "normalized"
"ctrl+opt+space" = "spaces"
"super+plus" = "plus alias"
"keycode:65535" = "raw keycode"
"#,
    )
    .expect("parse alias config")
    .into_runtime()
    .expect("compile alias config");

    assert_eq!(runtime.shortcuts.len(), 4);
    let find = |combo: &str| {
        runtime
            .shortcuts
            .iter()
            .find(|shortcut| shortcut.combo == combo)
            .unwrap_or_else(|| panic!("missing shortcut `{combo}`"))
    };

    assert_eq!(find("cmd+shift+k").label, "normalized");
    assert_eq!(
        find("cmd+shift+k").modifiers.to_cg_flags(),
        MOD_COMMAND | MOD_SHIFT
    );
    assert_eq!(find("ctrl+alt+space").label, "spaces");
    assert_eq!(
        find("ctrl+alt+space").modifiers.to_cg_flags(),
        MOD_CONTROL | MOD_OPTION
    );
    assert_eq!(find("cmd+equal").label, "plus alias");
    assert_eq!(find("#65535").keycode, u16::MAX);
    assert_eq!(find("#65535").label, "raw keycode");

    assert!(matches!(
        parse_combo("cmd"),
        Err(ComboParseError::ModifierOnly { .. })
    ));
}

#[test]
fn duplicate_normalized_shortcuts_are_rejected() {
    let error = Config::parse(
        "[shortcuts]\n\"cmd+shift+k\" = \"first\"\n\"command + shift + K\" = \"second\"\n",
    )
    .expect("parse duplicate config")
    .into_runtime()
    .expect_err("normalized duplicates must be rejected");

    let ConfigError::Shortcut { combo, reason } = &error else {
        panic!("unexpected error: {error}");
    };
    assert_eq!(combo, "command + shift + K");
    assert!(
        reason.contains("cmd+shift+k"),
        "reason should name the conflicting combo: {reason}"
    );
    assert!(
        error
            .to_string()
            .starts_with("invalid shortcut `command + shift + K`:")
    );
}

#[test]
fn unknown_fields_are_rejected_during_parse() {
    let error = Config::parse("[engine]\ntap_locaton = \"session\"\n")
        .expect_err("misspelled engine field must be rejected");
    assert!(matches!(error, ConfigError::Parse(_)));
    let message = error.to_string();
    assert!(message.starts_with("invalid TOML config:"));
    assert!(
        message.contains("tap_locaton"),
        "unexpected error: {message}"
    );

    let error = Config::parse("[shortcut]\n\"cmd+k\" = \"oops\"\n")
        .expect_err("unknown top-level table must be rejected");
    assert!(matches!(error, ConfigError::Parse(_)));
    assert!(
        error.to_string().contains("shortcut"),
        "unexpected error: {error}"
    );
}

#[test]
fn empty_configs_have_documented_defaults() {
    let dirs = ConfigDirs::new("empty");
    for (name, text) in [("empty.toml", ""), ("comment.toml", "# only a comment\n")] {
        let path = dirs.write(name, text);
        let config = Config::load(&path).expect("load empty config");
        assert_eq!(config, Config::default());

        let runtime = config.clone().into_runtime().expect("compile empty config");
        let engine = config.into_engine().expect("build empty engine");

        assert!(!runtime.log_all_keys);
        assert_eq!(runtime.tap_location, TapLocation::Session);
        assert!(runtime.shortcuts.is_empty());
        assert!(!engine.log_all_keys());
        assert_eq!(engine.tap_location(), TapLocation::Session);
        assert!(engine.shortcuts().is_empty());
    }
}
