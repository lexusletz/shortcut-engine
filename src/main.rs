use shortcut_engine::{Config, ConfigError, EngineError, TapLocation};
use std::{
    env,
    error::Error,
    fmt, fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

const DEFAULT_CONFIG: &str = include_str!("../config.example.toml");

#[derive(Debug)]
enum CliError {
    Arg(String),
    Config(ConfigError),
    Engine(EngineError),
    Io {
        context: String,
        source: std::io::Error,
    },
    Home,
}

impl fmt::Display for CliError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Arg(message) => formatter.write_str(message),
            Self::Config(error) => write!(formatter, "{error}"),
            Self::Engine(error) => write!(formatter, "{error}"),
            Self::Io { context, source } => write!(formatter, "{context}: {source}"),
            Self::Home => formatter.write_str("HOME is not set; pass --config <path>"),
        }
    }
}

impl Error for CliError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Config(error) => Some(error),
            Self::Engine(error) => Some(error),
            Self::Io { source, .. } => Some(source),
            Self::Arg(_) | Self::Home => None,
        }
    }
}

impl From<ConfigError> for CliError {
    fn from(error: ConfigError) -> Self {
        Self::Config(error)
    }
}

impl From<EngineError> for CliError {
    fn from(error: EngineError) -> Self {
        Self::Engine(error)
    }
}

#[derive(Debug, Default)]
struct CliArgs {
    config: Option<PathBuf>,
    help: bool,
    version: bool,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), CliError> {
    let args: Vec<String> = env::args().skip(1).collect();

    // Validate everything before acting on help/version so typos still fail.
    let cli = parse_args(&args)?;
    if cli.help {
        print_usage();
        return Ok(());
    }
    if cli.version {
        print_version();
        return Ok(());
    }

    let config_path = config_path_from_environment(&args, &cli)?;
    let engine = Config::load(&config_path)?.into_engine()?;

    println!(
        "Loaded {} shortcut(s) from {}",
        engine.shortcuts().len(),
        config_path.display()
    );
    for shortcut in engine.shortcuts() {
        println!("  {:<24} {}", shortcut.combo, shortcut.label);
    }

    let tap_location = match engine.tap_location() {
        TapLocation::Hid => "HID",
        TapLocation::Session => "session",
        TapLocation::Annotations => "annotated session",
    };
    println!("Listening at the {tap_location} level. Press Ctrl+C to quit.");

    engine.run()?;
    Ok(())
}

fn parse_args(args: &[String]) -> Result<CliArgs, CliError> {
    let mut parsed = CliArgs::default();
    let mut index = 0;
    let mut options_ended = false;

    while index < args.len() {
        let arg = &args[index];
        if options_ended {
            return Err(CliError::Arg(format!(
                "unexpected argument `{arg}` after `--` (this program takes no positional arguments)"
            )));
        }

        match arg.as_str() {
            "--" => options_ended = true,
            "-h" | "--help" => parsed.help = true,
            "-V" | "--version" => parsed.version = true,
            "-c" | "--config" => {
                index += 1;
                let value = args
                    .get(index)
                    .filter(|value| !value.is_empty() && !value.starts_with('-'))
                    .ok_or_else(|| CliError::Arg(format!("{arg} requires a file path")))?;
                set_config_path(&mut parsed, value)?;
            }
            _ => {
                if let Some(value) = arg.strip_prefix("--config=") {
                    if value.is_empty() {
                        return Err(CliError::Arg("--config requires a file path".to_string()));
                    }
                    set_config_path(&mut parsed, value)?;
                } else if let Some(value) = arg.strip_prefix("-c") {
                    set_config_path(&mut parsed, value)?;
                } else {
                    return Err(CliError::Arg(format!(
                        "unknown argument `{arg}` (try --help)"
                    )));
                }
            }
        }
        index += 1;
    }

    Ok(parsed)
}

fn set_config_path(parsed: &mut CliArgs, value: &str) -> Result<(), CliError> {
    if parsed.config.is_some() {
        return Err(CliError::Arg(
            "config specified more than once; use --config <path> once".to_string(),
        ));
    }
    parsed.config = Some(PathBuf::from(value));
    Ok(())
}

/// Resolve which config file to use without reading the environment or writing
/// to disk. Callers supply `cwd` and `home` explicitly so discovery is testable.
fn resolve_config_path(args: &[String], cwd: &Path, home: &Path) -> Result<PathBuf, CliError> {
    let cli = parse_args(args)?;
    if let Some(path) = cli.config {
        return Ok(path);
    }

    let local = cwd.join("config.toml");
    if local.is_file() {
        return Ok(local);
    }

    Ok(home.join(".config/shortcut-engine/config.toml"))
}

/// Thin environment-aware wrapper: supplies the real cwd/HOME and creates a
/// starter config on first run. HOME is only needed when the user config is
/// selected, so `--config` still works if HOME is unset.
fn config_path_from_environment(args: &[String], cli: &CliArgs) -> Result<PathBuf, CliError> {
    let cwd = env::current_dir().map_err(|source| CliError::Io {
        context: "could not determine current directory".to_string(),
        source,
    })?;
    let home = env::var_os("HOME").map(PathBuf::from);
    let needs_user_config = cli.config.is_none() && !cwd.join("config.toml").is_file();
    let path = resolve_config_path(args, &cwd, home.as_deref().unwrap_or(Path::new("")))?;

    if needs_user_config {
        if home.is_none() {
            return Err(CliError::Home);
        }
        if !path.exists() {
            create_starter_config(&path)?;
            eprintln!(
                "No config found; created {}. Edit this file to configure your shortcuts.",
                path.display()
            );
        }
    }

    Ok(path)
}

fn create_starter_config(path: &Path) -> Result<(), CliError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|source| CliError::Io {
            context: format!("could not create config directory {}", parent.display()),
            source,
        })?;
    }
    fs::write(path, DEFAULT_CONFIG).map_err(|source| CliError::Io {
        context: format!("could not create {}", path.display()),
        source,
    })
}

fn print_usage() {
    println!("{}", usage_text(&program_name()));
}

fn program_name() -> String {
    env::args()
        .next()
        .as_deref()
        .and_then(|arg| {
            PathBuf::from(arg)
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| env!("CARGO_PKG_NAME").to_string())
}

fn usage_text(name: &str) -> String {
    format!(
        "Usage: {name} [--config <path>] [--help] [--version]\n\n\
         Global macOS shortcut listener. Loads a TOML config, watches keyboard\n\
         events with a listen-only CGEventTap, and prints matched shortcuts.\n\n\
         Config lookup order:\n\
           1. --config <path>\n\
           2. ./config.toml\n\
           3. ~/.config/shortcut-engine/config.toml (created on first run)\n\n\
         Options:\n\
           -c, --config <path>  Use a specific config file (also --config=path and -cpath)\n\
           -h, --help           Show this help\n\
           -V, --version        Show version\n\n\
         `--` ends option parsing; no positional arguments are accepted."
    )
}

fn print_version() {
    println!("{}", version_text());
}

fn version_text() -> String {
    format!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    static NEXT_TEST_ID: AtomicU64 = AtomicU64::new(0);

    /// Isolated cwd/home pair under the system temp directory. Tests never
    /// read or modify the real HOME.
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
            let root = env::temp_dir().join(format!(
                "shortcut-engine-cli-{label}-{}-{nanos}-{id}",
                std::process::id()
            ));
            let dirs = Self { root };
            let _ = fs::remove_dir_all(&dirs.root);
            fs::create_dir_all(dirs.cwd()).expect("create temp cwd");
            fs::create_dir_all(dirs.home()).expect("create temp home");
            dirs
        }

        fn cwd(&self) -> PathBuf {
            self.root.join("cwd")
        }

        fn home(&self) -> PathBuf {
            self.root.join("home")
        }

        fn local_config(&self) -> PathBuf {
            self.cwd().join("config.toml")
        }

        fn user_config(&self) -> PathBuf {
            self.home().join(".config/shortcut-engine/config.toml")
        }
    }

    impl Drop for TestDirs {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| (*value).to_string()).collect()
    }

    fn assert_arg_error<T: std::fmt::Debug>(result: Result<T, CliError>, expected: &str) {
        match result {
            Err(CliError::Arg(message)) => assert!(
                message.contains(expected),
                "unexpected error message: {message}"
            ),
            other => panic!("expected an argument error containing `{expected}`, got {other:?}"),
        }
    }

    #[test]
    fn help_and_version_flags_are_recognized() {
        let empty = parse_args(&args(&[])).unwrap();
        assert!(!empty.help);
        assert!(!empty.version);

        for flag in ["--help", "-h"] {
            let parsed = parse_args(&args(&[flag])).unwrap();
            assert!(parsed.help, "{flag} should request help");
            assert!(!parsed.version);
        }
        for flag in ["--version", "-V"] {
            let parsed = parse_args(&args(&[flag])).unwrap();
            assert!(parsed.version, "{flag} should request the version");
            assert!(!parsed.help);
        }

        let both = parse_args(&args(&["--help", "-V"])).unwrap();
        assert!(both.help);
        assert!(both.version);

        let after_separator = parse_args(&args(&["--help", "--"])).unwrap();
        assert!(after_separator.help);
    }

    #[test]
    fn version_text_uses_cargo_metadata() {
        assert_eq!(
            version_text(),
            format!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn usage_text_documents_all_supported_forms() {
        let usage = usage_text("shortcut-engine");
        assert!(usage.starts_with("Usage: shortcut-engine "));
        for fragment in [
            "--config <path>",
            "--config=path",
            "-cpath",
            "-h, --help",
            "-V, --version",
            "`--`",
        ] {
            assert!(usage.contains(fragment), "usage is missing `{fragment}`");
        }
    }

    #[test]
    fn every_config_form_is_accepted() {
        let forms = [
            (vec!["--config", "one.toml"], "one.toml"),
            (vec!["--config=two.toml"], "two.toml"),
            (vec!["-c", "three.toml"], "three.toml"),
            (vec!["-cfour.toml"], "four.toml"),
            (vec!["--config=five=six.toml"], "five=six.toml"),
            (vec!["--config", "seven.toml", "--"], "seven.toml"),
        ];

        for (form, expected) in forms {
            let parsed = parse_args(&args(&form))
                .unwrap_or_else(|error| panic!("{form:?} should parse successfully: {error}"));
            assert_eq!(parsed.config.as_deref(), Some(Path::new(expected)));
            assert!(!parsed.help);
            assert!(!parsed.version);
        }
    }

    #[test]
    fn unknown_arguments_are_rejected() {
        assert_arg_error(
            parse_args(&args(&["--verbose"])),
            "unknown argument `--verbose`",
        );
        assert_arg_error(parse_args(&args(&["-x"])), "unknown argument `-x`");
        assert_arg_error(
            parse_args(&args(&["config.toml"])),
            "unknown argument `config.toml`",
        );
        assert_arg_error(
            parse_args(&args(&["--", "extra"])),
            "unexpected argument `extra` after `--`",
        );
        assert_arg_error(parse_args(&args(&["--", "--help"])), "after `--`");
    }

    #[test]
    fn missing_config_values_are_rejected() {
        assert_arg_error(
            parse_args(&args(&["--config"])),
            "--config requires a file path",
        );
        assert_arg_error(parse_args(&args(&["-c"])), "-c requires a file path");
        assert_arg_error(
            parse_args(&args(&["--config="])),
            "--config requires a file path",
        );
        assert_arg_error(
            parse_args(&args(&["--config", "--help"])),
            "--config requires a file path",
        );
        assert_arg_error(
            parse_args(&args(&["-c", "--version"])),
            "-c requires a file path",
        );
    }

    #[test]
    fn repeated_config_is_rejected() {
        let combinations = [
            vec!["--config", "a.toml", "--config", "b.toml"],
            vec!["--config=a.toml", "-cb.toml"],
            vec!["-ca.toml", "--config=b.toml"],
            vec!["-ca.toml", "-cb.toml"],
            vec!["-c", "a.toml", "--config=b.toml"],
        ];

        for combination in combinations {
            assert_arg_error(
                parse_args(&args(&combination)),
                "config specified more than once",
            );
        }
    }

    #[test]
    fn explicit_config_wins_over_discovered_files() {
        let dirs = TestDirs::new("explicit");
        fs::write(dirs.local_config(), "local").unwrap();
        fs::create_dir_all(dirs.user_config().parent().unwrap()).unwrap();
        fs::write(dirs.user_config(), "user").unwrap();

        let explicit = dirs.cwd().join("explicit.toml");
        let path = resolve_config_path(
            &args(&["--config", explicit.to_str().unwrap()]),
            &dirs.cwd(),
            &dirs.home(),
        )
        .unwrap();
        assert_eq!(path, explicit);
    }

    #[test]
    fn discovery_prefers_local_config_then_user_config() {
        let dirs = TestDirs::new("discovery");

        // Nothing on disk: the user config path is returned for first-run
        // creation, but discovery itself creates nothing.
        assert_eq!(
            resolve_config_path(&[], &dirs.cwd(), &dirs.home()).unwrap(),
            dirs.user_config()
        );
        assert!(!dirs.user_config().parent().unwrap().exists());

        fs::create_dir_all(dirs.user_config().parent().unwrap()).unwrap();
        fs::write(dirs.user_config(), "user").unwrap();
        assert_eq!(
            resolve_config_path(&[], &dirs.cwd(), &dirs.home()).unwrap(),
            dirs.user_config()
        );

        fs::write(dirs.local_config(), "local").unwrap();
        assert_eq!(
            resolve_config_path(&[], &dirs.cwd(), &dirs.home()).unwrap(),
            dirs.local_config()
        );
    }

    #[test]
    fn discovery_does_not_create_files_or_read_arguments_destructively() {
        let dirs = TestDirs::new("pure");
        assert_arg_error(
            resolve_config_path(&args(&["--nope"]), &dirs.cwd(), &dirs.home()),
            "unknown argument",
        );
        assert!(!dirs.local_config().exists());
        assert!(!dirs.user_config().parent().unwrap().exists());
    }

    #[test]
    fn starter_config_matches_the_example_file() {
        let dirs = TestDirs::new("starter");
        let target = dirs.user_config();

        create_starter_config(&target).unwrap();

        assert_eq!(
            fs::read_to_string(&target).unwrap(),
            include_str!("../config.example.toml")
        );
        assert_eq!(DEFAULT_CONFIG, include_str!("../config.example.toml"));
    }

    #[test]
    fn explicit_config_is_independent_of_home() {
        let dirs = TestDirs::new("explicit-home");
        let path = resolve_config_path(
            &args(&["--config", "custom.toml"]),
            &dirs.cwd(),
            Path::new("/does/not/exist"),
        )
        .unwrap();
        assert_eq!(path, PathBuf::from("custom.toml"));
    }
}
