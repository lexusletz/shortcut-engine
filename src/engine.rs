//! High-level API: configuration, event handlers, and run-loop management.

use crate::{
    accessibility::InputMonitoringManager,
    config::{Config, ConfigError, RuntimeConfig, Shortcut, TapLocation},
    event_tap::{EventTap, EventTapError},
    keymap::Modifiers,
};
use std::fmt;

/// A key-down event from the event tap.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct KeyEvent {
    /// macOS virtual keycode (physical key, layout-independent).
    pub keycode: u16,
    /// Human-readable key name, e.g. `a`, `space`, `f1`, or `#255`.
    pub key: String,
    /// The four tracked modifiers held at the time of the event.
    pub modifiers: Modifiers,
    /// Raw `CGEventFlags`, including bits the engine ignores (Caps Lock, Fn).
    pub flags: u64,
}

/// An event delivered to a registered handler.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EngineEvent {
    /// Any key was pressed down (including auto-repeat events).
    KeyDown(KeyEvent),
    /// A modifier key was pressed or released.
    ModifiersChanged {
        /// The four tracked modifiers held at the time of the event.
        modifiers: Modifiers,
        /// Raw `CGEventFlags`, including bits the engine ignores.
        flags: u64,
    },
    /// A configured shortcut matched exactly; not emitted on auto-repeat.
    Shortcut {
        /// The shortcut whose combo matched.
        shortcut: Shortcut,
        /// The key-down event that completed the shortcut.
        key: KeyEvent,
    },
}

type EventHandler = Box<dyn FnMut(EngineEvent) + 'static>;

/// A configured shortcut listener with an optional event handler.
///
/// Build one with [`Config::into_engine`] or [`Engine::from_config`], then call
/// [`Engine::run`] to start observing keys.
pub struct Engine {
    config: RuntimeConfig,
    handler: Option<EventHandler>,
}

impl Engine {
    /// Build an engine from an already compiled runtime config.
    pub(crate) fn from_runtime(config: RuntimeConfig) -> Self {
        Self {
            config,
            handler: None,
        }
    }

    /// Validate and compile a config into an engine.
    pub fn from_config(config: Config) -> Result<Self, ConfigError> {
        Ok(Self::from_runtime(config.into_runtime()?))
    }

    /// Register a handler for all engine events. Calling this again replaces
    /// the previous handler.
    ///
    /// Handlers run synchronously on the run-loop thread inside the CGEventTap
    /// callback. They need not be `Send`: handlers are never moved off that
    /// thread. They must return quickly: macOS disables slow event taps (the
    /// engine re-enables them automatically). A panic is caught and reported
    /// to stderr where possible, but `catch_unwind` cannot help with
    /// `panic = "abort"` builds, so handlers should avoid panicking.
    pub fn on_event<F>(mut self, handler: F) -> Self
    where
        F: FnMut(EngineEvent) + 'static,
    {
        self.handler = Some(Box::new(handler));
        self
    }

    /// Compiled shortcuts, in sorted config order.
    pub fn shortcuts(&self) -> &[Shortcut] {
        &self.config.shortcuts
    }

    /// Whether the built-in logger prints raw key events.
    pub fn log_all_keys(&self) -> bool {
        self.config.log_all_keys
    }

    /// Where in the event stream the tap is installed.
    pub fn tap_location(&self) -> TapLocation {
        self.config.tap_location
    }

    /// Check Input Monitoring permission, prompting for it if needed, install
    /// the event tap, and run the current thread's run loop until it is stopped.
    ///
    /// Accessibility permission is not required for this listen-only tap.
    /// The run loop usually stops at process termination, but stopping it
    /// explicitly from the run-loop thread makes this return earlier.
    pub fn run(self) -> Result<(), EngineError> {
        self.run_with_prompt(true)
    }

    /// Like [`Engine::run`], but never shows a macOS permission prompt.
    /// Useful for apps that request permission through their own UI.
    ///
    /// Must be called on the same thread that will stop the run loop.
    pub fn run_with_prompt(self, prompt: bool) -> Result<(), EngineError> {
        let access = InputMonitoringManager::new();
        // `request_if_needed` performs the initial check itself.
        if !access.request_if_needed(prompt) {
            return Err(EngineError::InputMonitoringDenied);
        }

        let log_all_keys = self.config.log_all_keys;
        let handler = self
            .handler
            .unwrap_or_else(|| default_handler(log_all_keys));

        let tap = EventTap::new(self.config, handler).map_err(EngineError::EventTap)?;
        tap.run();
        Ok(())
    }
}

/// Failures reported by [`Engine::run`] and [`Engine::run_with_prompt`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EngineError {
    /// The process has not been granted macOS Input Monitoring permission.
    InputMonitoringDenied,
    /// The event tap could not be installed.
    EventTap(EventTapError),
}

impl fmt::Display for EngineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InputMonitoringDenied => write!(
                f,
                "Input Monitoring permission is required to observe global key events. \
                 Enable this executable under System Settings > Privacy & Security > \
                 Input Monitoring, then relaunch the application"
            ),
            Self::EventTap(error) => write!(f, "could not start the event tap: {error}"),
        }
    }
}

impl std::error::Error for EngineError {}

fn default_handler(log_all_keys: bool) -> EventHandler {
    Box::new(move |event| match event {
        EngineEvent::KeyDown(key) => {
            if log_all_keys {
                println!(
                    "[key] {} + {} (keycode {})",
                    format_modifiers(key.modifiers),
                    key.key,
                    key.keycode
                );
            }
        }
        EngineEvent::ModifiersChanged { modifiers, flags } => {
            if log_all_keys {
                println!(
                    "[modifiers] {} (flags 0x{flags:x})",
                    format_modifiers(modifiers)
                );
            }
        }
        EngineEvent::Shortcut { shortcut, .. } => {
            println!("[shortcut] {} -> {}", shortcut.combo, shortcut.label);
        }
    })
}

fn format_modifiers(modifiers: Modifiers) -> String {
    if modifiers == Modifiers::default() {
        "none".to_string()
    } else {
        modifiers.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_exposes_compiled_shortcuts() {
        let engine = Config::parse(
            "[engine]\nlog_all_keys = true\n\n[shortcuts]\n\"alt+space\" = \"Launcher\"\n",
        )
        .unwrap()
        .into_engine()
        .unwrap();

        assert_eq!(engine.shortcuts().len(), 1);
        assert_eq!(engine.shortcuts()[0].combo, "alt+space");
        assert_eq!(engine.shortcuts()[0].label, "Launcher");
        assert!(engine.log_all_keys());
        assert_eq!(engine.tap_location(), TapLocation::Session);
    }

    #[test]
    fn handler_can_be_replaced() {
        let engine = Config::parse("")
            .unwrap()
            .into_engine()
            .unwrap()
            .on_event(|_| {})
            .on_event(|_| {});
        assert!(engine.shortcuts().is_empty());
    }
}
