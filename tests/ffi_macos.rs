#![cfg(target_os = "macos")]

//! Manual macOS FFI checks.
//!
//! These tests install a real `CGEventTap` and post real Quartz events. They
//! are ignored by default and additionally return immediately unless
//! `SHORTCUT_ENGINE_FFI_TESTS=1` is set, so CI never exercises the macOS input
//! monitoring path.
//!
//! Input Monitoring must be granted to this specific test binary, not merely
//! to the crate or the terminal. On macOS versions that still use the legacy
//! Accessibility permission for event taps, Accessibility trust for the same
//! binary is a secondary fallback; do not rely on it on newer systems.
//!
//! Manual steps:
//! 1. Build the test binary with `cargo test --test ffi_macos --no-run`.
//! 2. In System Settings > Privacy & Security > Input Monitoring, add the
//!    exact `ffi_macos-*` executable under `target/debug/deps/` (or the
//!    release path). If the tap is still refused, also add that same binary
//!    under Accessibility as a legacy fallback.
//! 3. Run:
//!    `SHORTCUT_ENGINE_FFI_TESTS=1 cargo test --test ffi_macos -- --ignored --nocapture --test-threads=1`
//! 4. Keep the terminal focused while the synthetic event is posted.

use shortcut_engine::{
    EngineEvent, EventTap, InputMonitoringManager, MOD_COMMAND, Modifiers, RuntimeConfig, Shortcut,
    TapLocation,
};
use std::{
    ffi::c_void,
    sync::{Arc, Mutex},
    time::Duration,
};

type CGEventRef = *mut c_void;
type CGEventSourceRef = *mut c_void;
type CFTypeRef = *const c_void;
type CFStringRef = *const c_void;

const K_CG_SESSION_EVENT_TAP: u32 = 1;
const K_CG_KEYBOARD_EVENT_KEYCODE: u32 = 9;
const K_TEST_KEYCODE: u16 = 40; // kVK_ANSI_K

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn CGEventCreateKeyboardEvent(
        source: CGEventSourceRef,
        virtual_key: u16,
        key_down: bool,
    ) -> CGEventRef;
    fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
    fn CGEventSetFlags(event: CGEventRef, flags: u64);
    fn CGEventPost(tap: u32, event: CGEventRef);
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    #[allow(non_upper_case_globals)]
    static kCFRunLoopDefaultMode: CFStringRef;
    fn CFRunLoopRunInMode(mode: CFStringRef, seconds: f64, return_after_source_handled: u8) -> i32;
    fn CFRelease(cf: CFTypeRef);
}

fn ffi_tests_enabled() -> bool {
    matches!(std::env::var("SHORTCUT_ENGINE_FFI_TESTS"), Ok(value) if value == "1")
}

fn require_input_monitoring() {
    let manager = InputMonitoringManager::new();
    assert!(
        manager.is_granted() || manager.request_if_needed(false),
        "grant Input Monitoring to this specific `ffi_macos` test binary in \
         System Settings > Privacy & Security > Input Monitoring before \
         running the manual FFI tests (Accessibility is only a legacy fallback)"
    );
}

fn manual_config() -> RuntimeConfig {
    RuntimeConfig {
        log_all_keys: false,
        tap_location: TapLocation::Session,
        shortcuts: vec![Shortcut {
            combo: "cmd+k".to_string(),
            label: "Manual FFI test".to_string(),
            modifiers: Modifiers {
                command: true,
                ..Default::default()
            },
            keycode: K_TEST_KEYCODE,
        }],
    }
}

/// Posts a real Command+K key-down into the current session.
///
/// # Safety
///
/// The Quartz functions require a valid event reference; this helper creates
/// one, configures it, posts it, and releases it. The specific test binary
/// must have Input Monitoring granted (or legacy Accessibility trust as a
/// fallback) for an event tap to observe the event.
unsafe fn post_command_k() {
    unsafe {
        let event = CGEventCreateKeyboardEvent(std::ptr::null_mut(), K_TEST_KEYCODE, true);
        assert!(!event.is_null(), "CGEventCreateKeyboardEvent returned null");
        CGEventSetIntegerValueField(
            event,
            K_CG_KEYBOARD_EVENT_KEYCODE,
            i64::from(K_TEST_KEYCODE),
        );
        CGEventSetFlags(event, MOD_COMMAND);
        CGEventPost(K_CG_SESSION_EVENT_TAP, event);
        CFRelease(event.cast_const());
    }
}

/// Installs a real tap and checks that a synthetic Command+K reaches both the
/// raw key-down and shortcut paths of a handler collecting `EngineEvent`s.
#[test]
#[ignore = "manual macOS FFI test; requires SHORTCUT_ENGINE_FFI_TESTS=1 and Input Monitoring for this test binary (Accessibility only as a legacy fallback)"]
fn synthetic_key_event_is_delivered_to_handler() {
    if !ffi_tests_enabled() {
        return;
    }
    require_input_monitoring();

    let collected = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&collected);
    let tap = EventTap::new(manual_config(), move |event: EngineEvent| {
        sink.lock().expect("event sink mutex poisoned").push(event);
    })
    .expect("create a real session-level event tap");

    // SAFETY: the event is created and released entirely inside the helper.
    unsafe { post_command_k() };

    // The tap installs its source in the common modes, which include the
    // default mode. A bounded run keeps this manual test from blocking.
    let _ = unsafe {
        CFRunLoopRunInMode(
            kCFRunLoopDefaultMode,
            Duration::from_millis(500).as_secs_f64(),
            0,
        )
    };

    let events = collected
        .lock()
        .expect("event sink mutex should not be poisoned");
    assert!(
        events.iter().any(|event| matches!(
            event,
            EngineEvent::KeyDown(key) if key.keycode == K_TEST_KEYCODE
        )),
        "no KeyDown event was delivered: {events:?}"
    );
    assert!(
        events.iter().any(|event| matches!(
            event,
            EngineEvent::Shortcut { shortcut, .. } if shortcut.combo == "cmd+k"
        )),
        "no Shortcut event was delivered: {events:?}"
    );

    drop(events);
    drop(tap);
}

/// Lightweight manual probe: verifies Input Monitoring permission for this
/// specific test binary and that a real tap can be installed, without
/// synthesizing events or running the run loop.
#[test]
#[ignore = "manual macOS FFI probe; requires SHORTCUT_ENGINE_FFI_TESTS=1 and Input Monitoring for this test binary (Accessibility only as a legacy fallback)"]
fn trusted_process_can_create_real_event_tap() {
    if !ffi_tests_enabled() {
        return;
    }
    require_input_monitoring();

    let mut config = manual_config();
    config.shortcuts.clear();
    let collected = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&collected);
    let tap = EventTap::new(config, move |event: EngineEvent| {
        sink.lock().expect("event sink mutex poisoned").push(event);
    })
    .expect("create a real session-level event tap");

    assert!(
        collected
            .lock()
            .expect("event sink mutex should not be poisoned")
            .is_empty(),
        "no events were posted, so the handler should stay empty"
    );
    drop(tap);
}
