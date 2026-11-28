//! A config-driven global keyboard shortcut listener for macOS.
//!
//! `shortcut-engine` watches keyboard events with a listen-only `CGEventTap`
//! and reports key presses, modifier changes, and configured shortcuts. It is
//! the capture/logging foundation that action handlers can be built on.
//!
//! # Quick start
//!
//! ```no_run
//! use shortcut_engine::{Config, EngineEvent};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let engine = Config::parse(r#"
//!     [shortcuts]
//!     "cmd+shift+k" = "Quick search"
//! "#)?
//! .into_engine()?
//! .on_event(|event| {
//!     if let EngineEvent::Shortcut { shortcut, .. } = event {
//!         println!("fired: {}", shortcut.label);
//!     }
//! });
//!
//! // Checks Input Monitoring permission (prompting if needed), installs the
//! // event tap, and runs the current thread's run loop.
//! engine.run()?;
//! # Ok(())
//! # }
//! ```
//!
//! Without [`Engine::on_event`], a built-in logger prints matched shortcuts,
//! and also every key event when `engine.log_all_keys = true` in the config.
//! Custom handlers receive all raw key events regardless of that setting.
//!
//! Custom handlers run synchronously on the run-loop thread, must return
//! quickly, and should not panic (`catch_unwind` cannot help with
//! `panic = "abort"`). Holding a key down emits repeated
//! [`EngineEvent::KeyDown`] events, but shortcuts fire only on the initial
//! press.
//!
//! A listen-only event tap needs macOS **Input Monitoring** permission on
//! macOS 10.15+, not Accessibility. [`Engine::run`] checks it and requests it
//! when needed; grant it in System Settings > Privacy & Security > Input
//! Monitoring and relaunch the application. If your own code needs
//! Accessibility for other purposes, [`AccessibilityManager`] exposes that
//! separate trust check. Neither permission is a signing entitlement.

#![warn(missing_docs)]

pub mod accessibility;
pub mod config;
mod engine;
mod event_tap;
pub mod keymap;

pub use accessibility::{AccessibilityManager, InputMonitoringManager};
pub use config::{Config, ConfigError, EngineConfig, RuntimeConfig, Shortcut, TapLocation};
pub use engine::{Engine, EngineError, EngineEvent, KeyEvent};
pub use event_tap::{EventTap, EventTapError};
pub use keymap::{
    ComboParseError, KEYCODES, MOD_COMMAND, MOD_CONTROL, MOD_OPTION, MOD_SHIFT, Modifiers,
    key_name, parse_combo, parse_key,
};
