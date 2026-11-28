//! macOS TCC permission checks for event observation.
//!
//! A listen-only `CGEventTap` requires **Input Monitoring** on macOS 10.15+,
//! not Accessibility. [`InputMonitoringManager`] wraps the corresponding
//! preflight/request APIs. [`AccessibilityManager`] remains available for
//! callers that separately need Accessibility (for example, to filter or post
//! events), but this crate does not require it.
//!
//! Both permissions are TCC grants managed in System Settings; neither is a
//! code-signing entitlement. Checking a permission never prompts unless the
//! corresponding request method is called with `prompt = true`.

use core_foundation::{
    base::TCFType,
    boolean::CFBoolean,
    dictionary::{CFDictionary, CFDictionaryRef},
    string::{CFString, CFStringRef},
};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    unsafe static kAXTrustedCheckOptionPrompt: CFStringRef;

    // The HIToolbox `Boolean` used by the AX APIs is an unsigned char. Model
    // it as `u8` so non-0/1 values cannot become an invalid Rust `bool`.
    unsafe fn AXIsProcessTrusted() -> u8;
    unsafe fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> u8;

    // These CGEvent access APIs return C `bool` (a byte-sized 0/1 value).
    unsafe fn CGPreflightListenEventAccess() -> bool;
    unsafe fn CGRequestListenEventAccess() -> bool;
}

/// Queries and, optionally, requests macOS Input Monitoring permission.
///
/// This is the permission required by this crate's listen-only event tap.
#[derive(Clone, Copy, Debug, Default)]
pub struct InputMonitoringManager;

impl InputMonitoringManager {
    /// Create a manager; the type is a stateless handle to system APIs.
    pub fn new() -> Self {
        Self
    }

    /// Whether Input Monitoring is already granted (never prompts).
    pub fn is_granted(&self) -> bool {
        unsafe { CGPreflightListenEventAccess() }
    }

    /// Check Input Monitoring and optionally request it.
    ///
    /// When `prompt = false`, this only rechecks the current TCC state and
    /// never shows the system dialog. With `prompt = true`, a missing grant
    /// triggers the system prompt. Returns the resulting grant status.
    pub fn request_if_needed(&self, prompt: bool) -> bool {
        if self.is_granted() {
            return true;
        }
        if prompt {
            unsafe { CGRequestListenEventAccess() }
        } else {
            // Recheck without prompting (the state may have changed).
            self.is_granted()
        }
    }
}

/// Queries and, optionally, requests macOS Accessibility permission.
///
/// Kept for callers with independent AX needs; it is *not* required for this
/// crate's listen-only event tap.
#[derive(Clone, Copy, Debug, Default)]
pub struct AccessibilityManager;

impl AccessibilityManager {
    /// Create a manager; the type is a stateless handle to system APIs.
    pub fn new() -> Self {
        Self
    }

    /// Whether the current process is already trusted (never prompts).
    pub fn is_trusted(&self) -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
    }

    /// Check trust and optionally prompt for it.
    ///
    /// With `prompt = false` this only queries the TCC state and never shows
    /// the system dialog. Returns the resulting trust status.
    pub fn request_trust_if_needed(&self, prompt: bool) -> bool {
        unsafe {
            if self.is_trusted() {
                return true;
            }

            let key: CFString = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
            let value: CFBoolean = CFBoolean::from(prompt);

            let options = CFDictionary::from_CFType_pairs(&[(key.as_CFType(), value.as_CFType())]);

            AXIsProcessTrustedWithOptions(options.as_concrete_TypeRef()) != 0
        }
    }
}
