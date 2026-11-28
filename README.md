# shortcut-engine

[![CI](https://github.com/OWNER/shortcut-engine/actions/workflows/ci.yml/badge.svg)](https://github.com/OWNER/shortcut-engine/actions/workflows/ci.yml)
[![docs.rs](https://docs.rs/shortcut-engine/badge.svg)](https://docs.rs/shortcut-engine)
[![license: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

A config-driven global keyboard shortcut listener for **macOS**, usable as a
library or a CLI. It loads combinations from TOML, observes keyboard events with
a **listen-only** `CGEventTap`, and emits key presses, modifier changes, and
matched shortcuts. It does not modify or swallow events, and it ships no
built-in actions: actions live in your handler.

> Replace `OWNER` in the URLs above and below with the real GitHub owner when
> publishing.

## Requirements

- **macOS 10.15+ only** (the crate links Apple's `ApplicationServices`
  framework).
- **Rust 1.85+** — this is the minimum supported version for edition 2024.
- **Input Monitoring** permission for the specific executable or host app. See
  [Permissions](#permissions).

## Install and run the CLI

From a local checkout, or from Git (after replacing `OWNER`):

```sh
cargo install --path .
# or
cargo install --git https://github.com/OWNER/shortcut-engine
```

Then run it, optionally pointing at a config file:

```sh
shortcut-engine --config config.toml
shortcut-engine --help
# from a checkout: cargo run -- --config config.toml
```

Config lookup order:

1. `--config <path>` (or `-c <path>`)
2. `./config.toml` in the current directory
3. `~/.config/shortcut-engine/config.toml`

On first run with no config in those locations, the CLI creates
`~/.config/shortcut-engine/config.toml` with starter shortcuts and **continues
running with it** — it does not exit. Edit that file (or copy
`config.example.toml` over it) and restart to change shortcuts. Press `Ctrl+C`
to stop.

## Using it as a library

Depend on the crate by path or Git, then build an `Engine` from a config string
or file:

```rust
use shortcut_engine::{Config, EngineEvent};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let engine = Config::parse(r#"
        [shortcuts]
        "cmd+shift+k" = "Quick search"
    "#)?
    .into_engine()?
    .on_event(|event| match event {
        EngineEvent::Shortcut { shortcut, .. } => println!("fired: {}", shortcut.label),
        EngineEvent::KeyDown(key) => println!("key: {} ({})", key.key, key.keycode),
        EngineEvent::ModifiersChanged { modifiers, .. } => println!("mods: {modifiers}"),
    });

    // Checks Input Monitoring, installs the tap, and runs the current run loop.
    engine.run()?;
    Ok(())
}
```

- `Config::load(path)` reads a TOML file; `Config::parse(text)` parses a string.
  `Config::into_engine()` (or `Engine::from_config`) validates and compiles it.
- `Engine::on_event` accepts any `FnMut(EngineEvent) + 'static` and replaces a
  previously registered handler. Handlers run synchronously on the run-loop
  thread (and are thread-affine to it) inside the event tap callback: return
  quickly, since macOS disables slow taps (the engine re-enables them). A panic is caught with
  `catch_unwind` and reported to stderr where possible, but a `panic = "abort"`
  profile cannot be caught — handlers should not panic.
- Custom handlers receive **all** key-down, modifier-change, and shortcut
  events regardless of `log_all_keys`; that flag only controls the built-in
  logger. Without a custom handler, shortcuts are printed and raw keys only
  when `log_all_keys = true`.
- `Engine::shortcuts()`, `log_all_keys()`, and `tap_location()` expose the
  compiled configuration for display in your UI.
- Use `Engine::run_with_prompt(false)` when your app requests permission through
  its own UI; it never shows a permission prompt. In that case, check/request
  access with `InputMonitoringManager::new()`, `.is_granted()`, and
  `.request_if_needed(prompt)` (available in `shortcut_engine::accessibility`
  and re-exported at the crate root).
- If Input Monitoring is denied, `Engine::run()` returns
  `EngineError::InputMonitoringDenied`.
- `EventTap` is public for direct tap control; it takes a compiled
  `RuntimeConfig` from `Config::into_runtime()` and a handler. It is
  **thread-affine**: create, run, and drop it on the same thread, since the
  run-loop source and callback state belong to that thread. `EventTap::run()`
  returns when that thread's run loop is stopped.

See `examples/custom_handler.rs` for a complete runnable example
(`cargo run --example custom_handler`).

## Permissions

On macOS 10.15+, a **listen-only** `CGEventTap` requires **Input Monitoring** —
not Accessibility. `Engine::run()` checks this permission and shows the system
prompt once by default; `Engine::run_with_prompt(false)` suppresses the prompt
so your app can request it itself with `InputMonitoringManager`.

Grant Input Monitoring to the **specific executable or host app** you run (for
development, the binary under `target/`) under **System Settings → Privacy &
Security → Input Monitoring**, then **relaunch it** after granting — permission
changes usually require a new process. If access is denied, `Engine::run()`
returns `EngineError::InputMonitoringDenied`. The default session-level tap
uses this permission; the optional `"hid"` location may also need elevated
privileges.

**Accessibility is not required** for this crate's listen-only tap. It is only
needed if you add event filtering or posting features yourself.

## Configuration

`config.example.toml` is the tracked starter config. The `[engine]` table is
optional:

```toml
[engine]
log_all_keys = false          # built-in logger also prints raw key events
tap_location = "session"      # "hid" | "session" | "annotations"

[shortcuts]
"cmd+shift+k" = "Quick search"
"alt+space" = "Launcher"
"ctrl+opt+forwarddelete" = "Safe delete"
```

The default is `"session"`. `"hid"` remains available but may require elevated
privileges; both require Input Monitoring.

With `log_all_keys = true`, the built-in logger prints raw events, which is
useful for discovering key names on non-US layouts (custom handlers see these
events either way):

```text
[modifiers] cmd (flags 0x100000)
[key] cmd + k (keycode 40)
[shortcut] cmd+k -> Quick search
```

### Shortcut syntax

`modifier+modifier+key`, separated by `+`:

- Modifiers: `cmd` (`command`, `super`, `meta`), `ctrl` (`control`),
  `alt` (`opt`, `option`, `alternate`), and `shift`.
- Keys: `a`–`z`, `0`–`9`, `f1`–`f20` (including named `f2` and `f4`), arrows
  (`up`/`down`/`left`/`right`), `space`, `return` (`enter`), `escape` (`esc`),
  `tab`, `delete` (`backspace`), `forwarddelete`, `home`, `end`, `pageup`,
  `pagedown`, punctuation names such as `plus`, `minus`, and `slash`, and
  keypad names such as `keypad0` or `keypad+`.
- Anything not in the name table: `keycode:N`, e.g. `cmd+keycode:117`.
- Use `plus` for the `+` key; a bare `+` cannot be a token on its own.

Keycodes identify **physical keys** (US ANSI layout), not the characters they
produce. Matching is **exact**: holding an extra modifier prevents a shortcut
from firing. Caps Lock and Fn are ignored. Invalid shortcuts fail at startup
with the offending combination and reason.

**Auto-repeat suppression is enabled.** Holding a key still emits repeated
`EngineEvent::KeyDown` events, but a matching shortcut fires only on the
initial press; auto-repeat events never re-fire it. Handlers that want to
ignore repeats for their own actions must filter the repeated `KeyDown` events
themselves.

## How it works

| Module | Responsibility |
| --- | --- |
| `src/lib.rs` | Public crate API and re-exports |
| `src/engine.rs` | High-level `Engine`, `EngineEvent`, handler registration |
| `src/config.rs` | TOML deserialization, shortcut validation and compilation |
| `src/keymap.rs` | Modifier flags, key names, virtual keycodes, combo parsing |
| `src/event_tap.rs` | CGEventTap FFI, callback, event dispatch |
| `src/accessibility.rs` | `InputMonitoringManager` check/prompt wrapper |
| `src/main.rs` | Thin CLI wrapper around the library |

The tap is passive (`kCGEventTapOptionListenOnly`): every event is returned
unchanged. If macOS disables it after a slow callback or a permission change,
the callback re-enables it.

## Tests

```sh
cargo test
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
```

Unit tests cover combo parsing, modifier flags, keycode lookup, config
compilation, and the `Engine` API; the crate-level doc example is compiled as a
doc test. FFI tests that need a real event tap are ignored by default; see
`CONTRIBUTING.md` for the `SHORTCUT_ENGINE_FFI_TESTS=1` opt-in and permission
requirements.

## Limitations

- No built-in actions (shell commands, text insertion, etc.); implement them in
  an `Engine::on_event` handler.
- Modifier-only shortcuts are not supported.
- Key names follow the US ANSI layout; use `log_all_keys` or `keycode:N` for
  other layouts.
- Runs as a foreground process; no LaunchAgent service is installed.
- macOS 10.15+ only; docs.rs builds are limited to `x86_64-apple-darwin` because
  `ApplicationServices` cannot be linked on Linux.

## License

MIT — see [LICENSE](LICENSE). Copyright 2026 shortcut-engine contributors.
