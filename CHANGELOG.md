# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- Full crate publishing metadata: MIT license, README, repository and
  documentation URLs, keywords/categories, and package exclusions.
- `[package.metadata.docs.rs]` builds only for `x86_64-apple-darwin`, since
  `ApplicationServices` cannot be linked on docs.rs' default Linux target.
- Contributor documentation: `CONTRIBUTING.md`, `SECURITY.md`, and this changelog.
- Expanded `.gitignore` for local config, editor state, logs, and profiling files.
- Named `f1`–`f20` key aliases, including `f2` and `f4`.
- Auto-repeat suppression: repeated key-down events are still delivered to
  handlers, but shortcuts fire only on the initial press.
- `InputMonitoringManager` in `shortcut_engine::accessibility` (also re-exported
  at the crate root) with `new()`, `is_granted()`, and `request_if_needed(prompt)`.
- `EngineError::InputMonitoringDenied` when the listen-only tap cannot be
  installed.

### Changed

- Minimum supported OS is macOS 10.15+. Listen-only taps require **Input
  Monitoring** for the specific executable/host app; Accessibility is not
  required by this crate and is only relevant for user-added filtering/posting.
- Default `tap_location` is now `"session"`; `"hid"` remains available but may
  require elevated privileges.
- `README.md` refreshed to match the final public API and runtime behavior,
  including Input Monitoring, `EngineError::InputMonitoringDenied`, `EventTap`
  thread affinity, and handler panic handling.
- `config.example.toml` is the single tracked starter config; the untracked
  local `config.toml` is no longer shipped or committed.

## [0.1.0]

Initial, unpublished release.

### Added

- `Engine` API with `on_event` handlers for shortcuts, key-down, and modifier
  change events.
- TOML config loading (`Config::load`, `Config::parse`) with validation and
  exact modifier matching.
- Listen-only `CGEventTap` with HID, session, and annotated session tap locations.
- CLI with `--config` / `-c` and a first-run user config fallback.
- Unit tests, a crate-level doc test, and a `custom_handler` example.

[Unreleased]: https://github.com/lexusletz/shortcut-engine/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/lexusletz/shortcut-engine/releases/tag/v0.1.0
