//! Bringing a client to the foreground (F3, F5, F22; plan section 3.5).
//!
//! This is exactly what clicking a taskbar button does: the window becomes
//! the foreground window and gets keyboard focus. No input is sent to it.
//!
//! Why there is no "check right after": for a window on another thread,
//! Windows completes activation asynchronously, so `GetForegroundWindow()`
//! can still return the old window for a moment after a successful
//! `SetForegroundWindow`. M0 checked immediately and so took the fallback on
//! every switch. Now a `true` return is trusted, and the app confirms the
//! switch when the EVENT_SYSTEM_FOREGROUND notification arrives.

use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsIconic, SW_RESTORE,
    SetForegroundWindow, ShowWindowAsync,
};

use crate::Hwnd;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusOutcome {
    AlreadyForeground,
    /// Windows accepted the request (the normal path). Confirm via the
    /// foreground event.
    Requested,
    /// Needed the AttachThreadInput fallback, and Windows then accepted it.
    RequestedViaFallback,
    /// Windows refused both ways.
    Refused,
}

/// Make `target` the foreground window, restoring it first if it is
/// minimized and `restore` is set. Call this only directly in response to
/// the user's hotkey or click, which is what grants Anchor the right to
/// change the foreground window.
pub fn focus_window(target: Hwnd, restore: bool) -> FocusOutcome {
    let t = target.raw();
    // SAFETY: read-only queries and standard window-management calls on a
    // window handle; all fail cleanly if the window has gone away.
    unsafe {
        if restore && IsIconic(t).as_bool() {
            // Async: never block on a busy client.
            let _ = ShowWindowAsync(t, SW_RESTORE);
        } else if GetForegroundWindow() == t {
            return FocusOutcome::AlreadyForeground;
        }
        if SetForegroundWindow(t).as_bool() {
            return FocusOutcome::Requested;
        }
    }
    // Fallback: briefly share input state with the current foreground thread
    // so Windows accepts the switch, then detach again.
    // SAFETY: attach/detach is paired on every path; thread ids come from
    // the system. Only the foreground decision is affected.
    unsafe {
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        let attached =
            fg_thread != 0 && fg_thread != me && AttachThreadInput(me, fg_thread, true).as_bool();
        let ok = SetForegroundWindow(t).as_bool();
        let _ = BringWindowToTop(t);
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
        if ok {
            FocusOutcome::RequestedViaFallback
        } else {
            FocusOutcome::Refused
        }
    }
}
