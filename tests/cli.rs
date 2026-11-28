use std::{
    fs,
    path::PathBuf,
    process::{Command, Output},
    sync::atomic::{AtomicU64, Ordering},
    time::{SystemTime, UNIX_EPOCH},
};

const BIN: &str = env!("CARGO_BIN_EXE_shortcut-engine");
static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(0);

/// Isolated temp directory with its own HOME, so the CLI never touches the
/// real user config during these process-level tests.
struct TestDirs {
    root: PathBuf,
}

impl TestDirs {
    fn new(label: &str) -> Self {
        let id = NEXT_TEST_ID.fetch_add(1, Ordering::Relaxed);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock is before the epoch")
            .as_nanos();
        let root = std::env::temp_dir().join(format!(
            "shortcut-engine-cli-{label}-{}-{nanos}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("home")).expect("create temp home dir");
        Self { root }
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    fn file(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn write_config(&self, name: &str, text: &str) -> PathBuf {
        let path = self.file(name);
        fs::write(&path, text).expect("write temp config");
        path
    }
}

impl Drop for TestDirs {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn cli(dirs: &TestDirs) -> Command {
    let mut command = Command::new(BIN);
    command.current_dir(&dirs.root).env("HOME", dirs.home());
    command
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn assert_success(output: &Output) {
    assert_eq!(
        output.status.code(),
        Some(0),
        "expected success; stderr: {}",
        stderr(output)
    );
}

fn assert_failure(output: &Output, expected: &str) {
    assert_ne!(
        output.status.code(),
        Some(0),
        "expected a nonzero exit; stdout: {}",
        stdout(output)
    );
    let message = stderr(output);
    assert!(
        message.starts_with("error: "),
        "expected a clean CLI error on stderr, got: {message}"
    );
    assert!(
        message.contains(expected),
        "stderr did not contain `{expected}`: {message}"
    );
}

#[test]
fn help_flags_print_usage() {
    let dirs = TestDirs::new("help");
    for flag in ["--help", "-h"] {
        let output = cli(&dirs).arg(flag).output().expect("run shortcut-engine");
        assert_success(&output);
        let text = stdout(&output);
        assert!(
            text.starts_with("Usage: shortcut-engine "),
            "unexpected usage header for {flag}: {text}"
        );
        for fragment in [
            "--config <path>",
            "--config=path",
            "-cpath",
            "-h, --help",
            "-V, --version",
        ] {
            assert!(
                text.contains(fragment),
                "usage for {flag} is missing `{fragment}`: {text}"
            );
        }
    }
}

#[test]
fn version_flags_report_cargo_version() {
    let dirs = TestDirs::new("version");
    let expected = format!("shortcut-engine {}", env!("CARGO_PKG_VERSION"));
    for flag in ["--version", "-V"] {
        let output = cli(&dirs).arg(flag).output().expect("run shortcut-engine");
        assert_success(&output);
        assert_eq!(
            stdout(&output).trim(),
            expected,
            "unexpected output for {flag}"
        );
        assert!(
            stderr(&output).is_empty(),
            "{flag} should not write to stderr: {}",
            stderr(&output)
        );
    }
}

#[test]
fn unknown_argument_fails_cleanly() {
    let dirs = TestDirs::new("unknown-arg");
    let output = cli(&dirs)
        .arg("--definitely-unknown")
        .output()
        .expect("run shortcut-engine");
    assert_failure(&output, "unknown argument `--definitely-unknown`");
    assert!(
        stdout(&output).is_empty(),
        "errors should not be printed to stdout: {}",
        stdout(&output)
    );
}

#[test]
fn missing_config_value_fails_cleanly() {
    let dirs = TestDirs::new("missing-value");
    for flag in ["--config", "-c"] {
        let output = cli(&dirs).arg(flag).output().expect("run shortcut-engine");
        assert_failure(&output, &format!("{flag} requires a file path"));
    }
}

#[test]
fn invalid_toml_config_fails_before_starting_the_engine() {
    let dirs = TestDirs::new("invalid-toml");
    let path = dirs.write_config("invalid.toml", "[engine]\ntap_location = \"orbit\"\n");
    let output = cli(&dirs)
        .arg("--config")
        .arg(&path)
        .output()
        .expect("run shortcut-engine");

    assert_failure(&output, "invalid TOML config");
    assert!(
        stderr(&output).contains("orbit"),
        "the invalid value should be reported: {}",
        stderr(&output)
    );
    assert!(path.exists(), "the supplied config must not be modified");
}

#[test]
fn nonexistent_config_file_fails_cleanly_without_creating_it() {
    let dirs = TestDirs::new("missing-file");
    let missing = dirs.file("does-not-exist.toml");
    let output = cli(&dirs)
        .arg("--config")
        .arg(&missing)
        .output()
        .expect("run shortcut-engine");

    assert_failure(&output, "could not read config file");
    assert!(
        !stderr(&output).contains("panicked"),
        "expected a clean error, got: {}",
        stderr(&output)
    );
    assert!(
        !missing.exists(),
        "an explicit --config path must not be created by the CLI"
    );
}
