//! Global keyboard observation through the Quartz CGEventTap API.
//!
//! The tap is listen-only: events are passed through unchanged. It installs a
//! mach port source on the current thread's run loop, so [`EventTap::run`]
//! returns when that run loop is stopped, which is not necessarily when the
//! process terminates. Most users should prefer the higher-level
//! [`crate::Engine`] API; this module is exposed for direct tap control.
//!
//! # Thread affinity
//!
//! An [`EventTap`] must be created, run, and dropped on the **same thread**:
//! the run loop source belongs to that thread and the C callback borrows state
//! owned by the tap. A [`PhantomData`] marker keeps the type `!Send`/`!Sync`.
//!
//! Handlers run synchronously on the run-loop thread inside the CGEventTap
//! callback. They must return quickly, or macOS may disable the tap (the
//! engine re-enables it automatically). Panics are caught where possible, but
//! `catch_unwind` cannot help when the crate is built with `panic = "abort"`.
//!
//! Holding a key down produces repeated key-down events. Every repeat emits a
//! [`crate::EngineEvent::KeyDown`], but duplicate
//! [`crate::EngineEvent::Shortcut`] events are suppressed until the key is
//! released.

use crate::{
    config::{RuntimeConfig, TapLocation},
    engine::EngineEvent,
    keymap::{self, Modifiers},
};
use core_foundation::{
    base::TCFType,
    mach_port::{CFMachPort, CFMachPortRef},
    runloop::{CFRunLoop, CFRunLoopSource, kCFRunLoopCommonModes},
};
use std::{
    ffi::c_void,
    fmt,
    marker::PhantomData,
    sync::Mutex,
    time::{Duration, Instant},
};

type CGEventRef = *mut c_void;
type CGEventTapProxy = *mut c_void;
type CGEventMask = u64;
type CGEventTapCallback =
    unsafe extern "C" fn(CGEventTapProxy, u32, CGEventRef, *mut c_void) -> CGEventRef;
type EventHandler = Box<dyn FnMut(EngineEvent) + 'static>;

// Values from CGEventTypes.h in the macOS SDK.
const K_CG_HID_EVENT_TAP: u32 = 0;
const K_CG_SESSION_EVENT_TAP: u32 = 1;
const K_CG_ANNOTATED_SESSION_EVENT_TAP: u32 = 2;
const K_CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
const K_CG_EVENT_TAP_OPTION_LISTEN_ONLY: u32 = 1;

const K_CG_EVENT_KEY_DOWN: u32 = 10;
const K_CG_EVENT_FLAGS_CHANGED: u32 = 12;
const K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
const K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;
const K_CG_KEYBOARD_EVENT_KEYCODE: u32 = 9;
/// `kCGKeyboardEventAutorepeat`: non-zero when a key-down is an auto-repeat.
const K_CG_KEYBOARD_EVENT_AUTOREPEAT: u32 = 8;

/// Avoid flooding stderr if a tap is repeatedly disabled and re-enabled.
const REENABLE_LOG_INTERVAL: Duration = Duration::from_secs(60);

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventTapCreate(
        tap: u32,
        place: u32,
        options: u32,
        events_of_interest: CGEventMask,
        callback: CGEventTapCallback,
        user_info: *mut c_void,
    ) -> CFMachPortRef;

    fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
    fn CGEventGetFlags(event: CGEventRef) -> u64;
    fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
    /// `CFMachPortInvalidate` is not exposed by core-foundation 0.10's
    /// high-level API, so declare it here. Invalidation is required to stop
    /// the tap from calling back into state that is about to be freed.
    fn CFMachPortInvalidate(port: CFMachPortRef);
}

/// Failures while installing a [`EventTap`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EventTapError {
    /// macOS refused to create the tap, usually because Input Monitoring has
    /// not been granted to this executable. HID-level taps may additionally
    /// require elevated privileges.
    Creation,
    /// The tap was created but a CFRunLoop source could not be made for it.
    RunLoopSource,
}

impl fmt::Display for EventTapError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Creation => f.write_str(
                "could not create an event tap. Grant Input Monitoring permission to this \
                 executable in System Settings > Privacy & Security > Input Monitoring, then \
                 relaunch. HID-level taps may also require elevated privileges",
            ),
            Self::RunLoopSource => {
                f.write_str("could not create a run loop source for the event tap")
            }
        }
    }
}

impl std::error::Error for EventTapError {}

/// Pure mapping from a configured tap location to its CGEventTap constant.
fn tap_location_raw(location: TapLocation) -> u32 {
    match location {
        TapLocation::Hid => K_CG_HID_EVENT_TAP,
        TapLocation::Session => K_CG_SESSION_EVENT_TAP,
        TapLocation::Annotations => K_CG_ANNOTATED_SESSION_EVENT_TAP,
    }
}

/// Pure event mask: key-down and modifier-flag changes.
fn event_mask() -> CGEventMask {
    (1 << K_CG_EVENT_KEY_DOWN) | (1 << K_CG_EVENT_FLAGS_CHANGED)
}

/// Pure classification of the two event types sent when macOS disables a tap.
fn should_reenable(event_type: u32) -> bool {
    matches!(
        event_type,
        K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT | K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT
    )
}

/// Pure interpretation of the raw `kCGKeyboardEventAutorepeat` field.
fn autorepeat_field_is_set(value: i64) -> bool {
    value != 0
}

/// Read the auto-repeat field from a CGEvent.
fn event_is_autorepeat(event: CGEventRef) -> bool {
    autorepeat_field_is_set(unsafe {
        CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_AUTOREPEAT)
    })
}

/// Pure decode of a tap event into handler events.
///
/// `keycode` and `autorepeat` are only meaningful for key-down events. Exact
/// shortcut matching (ignoring Caps Lock/Fn) is delegated to
/// [`crate::Shortcut::matches`]. Auto-repeats still emit [`EngineEvent::KeyDown`]
/// but never re-fire a shortcut.
fn decode_events(
    event_type: u32,
    keycode: u16,
    flags: u64,
    autorepeat: bool,
    config: &RuntimeConfig,
) -> Vec<EngineEvent> {
    let modifiers = Modifiers::from_cg_flags(flags);

    match event_type {
        K_CG_EVENT_KEY_DOWN => {
            let key = crate::engine::KeyEvent {
                keycode,
                key: keymap::key_name(keycode),
                modifiers,
                flags,
            };
            let mut events = Vec::with_capacity(1 + config.shortcuts.len());
            events.push(EngineEvent::KeyDown(key.clone()));

            if !autorepeat {
                for shortcut in &config.shortcuts {
                    if shortcut.matches(keycode, flags) {
                        events.push(EngineEvent::Shortcut {
                            shortcut: shortcut.clone(),
                            key: key.clone(),
                        });
                    }
                }
            }
            events
        }
        K_CG_EVENT_FLAGS_CHANGED => vec![EngineEvent::ModifiersChanged { modifiers, flags }],
        _ => Vec::new(),
    }
}

/// State borrowed by the C callback for the lifetime of the tap.
struct TapState {
    config: RuntimeConfig,
    handler: Mutex<EventHandler>,
    /// Non-owning: the matching `CFMachPort` is owned by `EventTap::port`.
    /// SAFETY: this pointer stays valid until the tap is disabled and
    /// invalidated in `EventTap::drop`, which happens before `state` is freed.
    tap_port: CFMachPortRef,
    /// Last time the re-enable diagnostic was printed.
    last_reenable_log: Mutex<Option<Instant>>,
}

/// Disables and invalidates a newly created tap unless ownership is committed.
///
/// `CGEventTapCreate` returns an *enabled* tap. If setup fails after creation,
/// the port must be disabled and invalidated before it is released: otherwise
/// macOS may still call the callback with a pointer to freed state. This guard
/// owns the create-rule reference so both invalidation and release happen.
struct PortCleanup {
    port: Option<CFMachPort>,
}

impl PortCleanup {
    fn new(port: CFMachPort) -> Self {
        Self { port: Some(port) }
    }

    /// Borrow the guarded port while setting up the run loop source.
    fn port(&self) -> &CFMachPort {
        self.port.as_ref().expect("port cleanup must own a port")
    }

    /// Transfer ownership of the port to the final `EventTap`.
    fn disarm(mut self) -> CFMachPort {
        self.port.take().expect("port cleanup must own a port")
    }
}

impl Drop for PortCleanup {
    fn drop(&mut self) {
        if let Some(port) = &self.port {
            // SAFETY: this is the non-null port returned by
            // `CGEventTapCreate`, and the guard still owns its reference.
            let port_ref = port.as_concrete_TypeRef();
            unsafe {
                CGEventTapEnable(port_ref, false);
                CFMachPortInvalidate(port_ref);
            }
        }
        // `self.port` is dropped here, releasing the create-rule reference.
    }
}

/// Owns the event tap, its run loop source, and the callback state.
///
/// Field order matters: `state` is declared last so it is dropped after the
/// port and source. Create, run, and drop an `EventTap` on the same thread.
pub struct EventTap {
    /// Owns the create-rule reference to the CGEventTap mach port.
    port: CFMachPort,
    /// Kept alive while it is installed on the run loop.
    source: CFRunLoopSource,
    /// SAFETY: the C callback receives a pointer to this boxed state as
    /// `user_info`. Its lifetime is tied to the tap: the port is disabled and
    /// invalidated before the state is dropped.
    #[allow(dead_code)] // kept alive for the callback; never read directly
    state: Box<TapState>,
    /// Makes `EventTap` thread-affine (`!Send`/`!Sync`).
    not_thread_safe: PhantomData<*const ()>,
}

impl EventTap {
    /// Install a listen-only tap using a compiled config and an event handler.
    ///
    /// Must be called on the same thread that will call [`EventTap::run`] and
    /// drop the tap. Returns [`EventTapError`] if macOS refuses to create the
    /// tap (usually missing Input Monitoring permission; HID-level taps can
    /// also require elevated privileges) or if its run loop source cannot be
    /// created. The caller must ensure the required permission is granted
    /// before calling this.
    ///
    /// The handler need not be `Send`: it runs only on this run-loop thread.
    pub fn new<F>(config: RuntimeConfig, handler: F) -> Result<Self, EventTapError>
    where
        F: FnMut(EngineEvent) + 'static,
    {
        let mut state = Box::new(TapState {
            config,
            handler: Mutex::new(Box::new(handler)),
            tap_port: std::ptr::null_mut(),
            last_reenable_log: Mutex::new(None),
        });

        let port_ref = unsafe {
            CGEventTapCreate(
                tap_location_raw(state.config.tap_location),
                K_CG_HEAD_INSERT_EVENT_TAP,
                K_CG_EVENT_TAP_OPTION_LISTEN_ONLY,
                event_mask(),
                event_callback,
                state.as_mut() as *mut TapState as *mut c_void,
            )
        };

        if port_ref.is_null() {
            return Err(EventTapError::Creation);
        }
        // SAFETY: the boxed `state` outlives the tap; the callback's
        // `user_info` pointer is only used until `drop` invalidates the port.
        state.tap_port = port_ref;

        // Any error from here on must disable + invalidate the port created
        // above. `PortCleanup` owns the create-rule reference and does both
        // until ownership is committed below.
        let port = unsafe { CFMachPort::wrap_under_create_rule(port_ref) };
        let cleanup = PortCleanup::new(port);
        let source = cleanup
            .port()
            .create_runloop_source(0)
            .map_err(|_| EventTapError::RunLoopSource)?;

        let run_loop = CFRunLoop::get_current();
        // Common modes keep the callback alive during modal tracking loops.
        run_loop.add_source(&source, unsafe { kCFRunLoopCommonModes });
        unsafe { CGEventTapEnable(cleanup.port().as_concrete_TypeRef(), true) };
        let port = cleanup.disarm();

        Ok(Self {
            port,
            source,
            state,
            not_thread_safe: PhantomData,
        })
    }

    /// Run the current thread's run loop, dispatching keyboard events from the
    /// tap until the run loop is stopped.
    ///
    /// This does not necessarily run until process termination: stopping the
    /// current run loop from this thread makes `run` return.
    pub fn run(&self) {
        CFRunLoop::run_current();
    }
}

impl Drop for EventTap {
    fn drop(&mut self) {
        // SAFETY: `state.tap_port` is the non-owning handle to `self.port`, and
        // the boxed state is still alive (it is declared last in `EventTap`).
        // Disabling, removing the source, and invalidating the port prevents
        // further callbacks before that state is freed. The caller is
        // responsible for dropping on the same thread the tap was created on.
        unsafe {
            CGEventTapEnable(self.port.as_concrete_TypeRef(), false);
            CFRunLoop::get_current().remove_source(&self.source, kCFRunLoopCommonModes);
            CFMachPortInvalidate(self.port.as_concrete_TypeRef());
        }
    }
}

/// Thin C callback: read raw fields, decode, and dispatch handler events.
unsafe extern "C" fn event_callback(
    _proxy: CGEventTapProxy,
    event_type: u32,
    event: CGEventRef,
    user_info: *mut c_void,
) -> CGEventRef {
    if event.is_null() || user_info.is_null() {
        return event;
    }
    // SAFETY: `user_info` points at the boxed `TapState` in `EventTap::state`,
    // which is not freed until the tap has been disabled and invalidated.
    let state = unsafe { &*(user_info as *const TapState) };

    if should_reenable(event_type) {
        // Apple does not promise that the tap proxy is a CFMachPortRef; use
        // the port handle captured when the tap was created instead.
        unsafe { CGEventTapEnable(state.tap_port, true) };
        log_tap_reenable(state);
        return event;
    }

    if event_type == K_CG_EVENT_KEY_DOWN || event_type == K_CG_EVENT_FLAGS_CHANGED {
        let flags = unsafe { CGEventGetFlags(event) };
        let keycode = if event_type == K_CG_EVENT_KEY_DOWN {
            unsafe { CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_KEYCODE) as u16 }
        } else {
            0
        };
        let autorepeat = event_type == K_CG_EVENT_KEY_DOWN && event_is_autorepeat(event);
        let events = decode_events(event_type, keycode, flags, autorepeat, &state.config);

        let mut handler = state
            .handler
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        for engine_event in events {
            dispatch(&mut *handler, engine_event);
        }
    }

    // Listen-only tap: always pass the event through untouched.
    event
}

/// Print a rate-limited diagnostic after a tap is re-enabled.
fn log_tap_reenable(state: &TapState) {
    let mut last = state
        .last_reenable_log
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let now = Instant::now();
    let due = match *last {
        Some(previous) => previous.elapsed() >= REENABLE_LOG_INTERVAL,
        None => true,
    };
    if due {
        *last = Some(now);
        eprintln!("[engine] event tap was disabled; re-enabled");
    }
}

/// Run a handler without letting a panic unwind across the C FFI boundary.
fn dispatch<F>(handler: &mut F, event: EngineEvent)
where
    F: FnMut(EngineEvent),
{
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handler(event))).is_err() {
        eprintln!("[engine] event handler panicked");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config::Shortcut,
        engine::KeyEvent,
        keymap::{MOD_COMMAND, MOD_OPTION, MOD_SHIFT},
    };

    fn config_with_shortcut(mods: Modifiers, keycode: u16) -> RuntimeConfig {
        RuntimeConfig {
            log_all_keys: false,
            tap_location: TapLocation::Hid,
            shortcuts: vec![Shortcut {
                combo: "cmd+k".to_string(),
                label: "test".to_string(),
                modifiers: mods,
                keycode,
            }],
        }
    }

    #[test]
    fn tap_location_constants_cover_every_variant() {
        assert_eq!(tap_location_raw(TapLocation::Hid), 0);
        assert_eq!(tap_location_raw(TapLocation::Session), 1);
        assert_eq!(tap_location_raw(TapLocation::Annotations), 2);
    }

    #[test]
    fn event_mask_covers_key_down_and_flags_changed() {
        assert_eq!(event_mask(), (1 << 10) | (1 << 12));
        assert_ne!(event_mask() & (1 << K_CG_EVENT_KEY_DOWN), 0);
        assert_ne!(event_mask() & (1 << K_CG_EVENT_FLAGS_CHANGED), 0);
        assert_eq!(event_mask() & (1 << 11), 0);
    }

    #[test]
    fn disabled_tap_events_are_recognized() {
        assert!(should_reenable(0xFFFF_FFFE));
        assert!(should_reenable(0xFFFF_FFFF));
        for other in [
            0,
            K_CG_EVENT_KEY_DOWN,
            K_CG_EVENT_FLAGS_CHANGED,
            0xFFFF_FFFD,
        ] {
            assert!(!should_reenable(other), "unexpected match: {other:#x}");
        }
    }

    #[test]
    fn autorepeat_field_is_nonzero() {
        assert!(!autorepeat_field_is_set(0));
        assert!(autorepeat_field_is_set(1));
        assert!(autorepeat_field_is_set(2));
        assert!(autorepeat_field_is_set(-1));
    }

    #[test]
    fn decode_key_down_and_shortcut_with_exact_modifiers() {
        let config = config_with_shortcut(
            Modifiers {
                command: true,
                ..Default::default()
            },
            40,
        );
        // Caps Lock and Fn bits must not affect exact shortcut matching.
        let flags = MOD_COMMAND | 0x0001_0000 | 0x8000_0000;
        let events = decode_events(K_CG_EVENT_KEY_DOWN, 40, flags, false, &config);

        assert_eq!(events.len(), 2);
        assert_eq!(
            events[0],
            EngineEvent::KeyDown(KeyEvent {
                keycode: 40,
                key: "k".to_string(),
                modifiers: Modifiers {
                    command: true,
                    ..Default::default()
                },
                flags,
            })
        );
        assert!(matches!(
            &events[1],
            EngineEvent::Shortcut { shortcut, key }
                if shortcut.keycode == 40 && key.keycode == 40
        ));
    }

    #[test]
    fn decode_rejects_extra_modifiers() {
        let config = config_with_shortcut(
            Modifiers {
                command: true,
                ..Default::default()
            },
            40,
        );
        let events = decode_events(
            K_CG_EVENT_KEY_DOWN,
            40,
            MOD_COMMAND | MOD_SHIFT,
            false,
            &config,
        );
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], EngineEvent::KeyDown(_)));
    }

    #[test]
    fn decode_auto_repeat_emits_key_down_but_no_shortcut() {
        let config = config_with_shortcut(
            Modifiers {
                option: true,
                ..Default::default()
            },
            49,
        );
        let events = decode_events(K_CG_EVENT_KEY_DOWN, 49, MOD_OPTION, true, &config);
        assert_eq!(events.len(), 1);
        assert!(matches!(events[0], EngineEvent::KeyDown(_)));

        let fresh = decode_events(K_CG_EVENT_KEY_DOWN, 49, MOD_OPTION, false, &config);
        assert_eq!(fresh.len(), 2);
    }

    #[test]
    fn decode_flags_changed_and_unrelated_events() {
        let config = config_with_shortcut(Modifiers::default(), 0);
        assert_eq!(
            decode_events(K_CG_EVENT_FLAGS_CHANGED, 0, MOD_SHIFT, false, &config),
            vec![EngineEvent::ModifiersChanged {
                modifiers: Modifiers {
                    shift: true,
                    ..Default::default()
                },
                flags: MOD_SHIFT,
            }]
        );
        assert!(decode_events(99, 0, 0, false, &config).is_empty());
    }

    #[test]
    fn dispatch_catches_panic_and_mutex_remains_usable() {
        let handler: Mutex<EventHandler> = Mutex::new(Box::new(|event| {
            if matches!(event, EngineEvent::ModifiersChanged { .. }) {
                panic!("handler failure");
            }
        }));

        {
            let mut guard = handler.lock().expect("mutex should not be poisoned");
            dispatch(
                &mut *guard,
                EngineEvent::ModifiersChanged {
                    modifiers: Modifiers::default(),
                    flags: 0,
                },
            );
        }

        // The panic was caught inside `dispatch`, so the guard was not
        // poisoned and the same mutex can serve the next event.
        let mut guard = handler.lock().expect("mutex should still be usable");
        dispatch(
            &mut *guard,
            EngineEvent::KeyDown(KeyEvent {
                keycode: 0,
                key: "a".to_string(),
                modifiers: Modifiers::default(),
                flags: 0,
            }),
        );
    }
}
