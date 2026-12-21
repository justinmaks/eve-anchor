//! Out-of-context window event hooks (plan section 3.3, spike 4).
//!
//! `SetWinEventHook` with `WINEVENT_OUTOFCONTEXT` is a *notification*
//! mechanism: Windows tells Anchor that a window was created, renamed,
//! destroyed or became foreground. Nothing is injected into any other
//! process and no input is intercepted.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    CHILDID_SELF, EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE,
    EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
    EVENT_SYSTEM_MINIMIZESTART, OBJID_WINDOW, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

use crate::Hwnd;
use crate::dispatch::dispatch_win_event;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinEventKind {
    Created,
    Destroyed,
    Shown,
    Hidden,
    NameChanged,
    Foreground,
    MinimizeStart,
    MinimizeEnd,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WinEvent {
    pub kind: WinEventKind,
    pub hwnd: Hwnd,
}

/// Active hooks; all are removed on drop.
#[derive(Debug)]
pub struct WinEventHooks(Vec<isize>);

extern "system" fn callback(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _thread: u32,
    _time: u32,
) {
    // Only whole-window events, not carets, cursors or child objects.
    if hwnd.is_invalid() || id_object != OBJID_WINDOW.0 || id_child != CHILDID_SELF as i32 {
        return;
    }
    let kind = match event {
        EVENT_OBJECT_CREATE => WinEventKind::Created,
        EVENT_OBJECT_DESTROY => WinEventKind::Destroyed,
        EVENT_OBJECT_SHOW => WinEventKind::Shown,
        EVENT_OBJECT_HIDE => WinEventKind::Hidden,
        EVENT_OBJECT_NAMECHANGE => WinEventKind::NameChanged,
        EVENT_SYSTEM_FOREGROUND => WinEventKind::Foreground,
        EVENT_SYSTEM_MINIMIZESTART => WinEventKind::MinimizeStart,
        EVENT_SYSTEM_MINIMIZEEND => WinEventKind::MinimizeEnd,
        _ => return,
    };
    // A panic must not unwind across the FFI boundary.
    let r = std::panic::catch_unwind(|| {
        dispatch_win_event(WinEvent {
            kind,
            hwnd: Hwnd::from_raw(hwnd),
        })
    });
    if r.is_err() {
        std::process::abort();
    }
}

impl WinEventHooks {
    /// Install the hooks on the calling (UI) thread. Events are delivered to
    /// the installed [`crate::Handler`] while that thread pumps messages.
    pub fn install() -> crate::Result<Self> {
        // Narrow ranges only: the 0x8000..0x800C object range also includes
        // high-frequency events (location changes) we do not want.
        let ranges = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_CREATE, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_NAMECHANGE),
        ];
        let mut hooks = WinEventHooks(Vec::with_capacity(ranges.len()));
        for (min, max) in ranges {
            // SAFETY: out-of-context hook with no module; `callback` is a
            // 'static function. The hook is removed in Drop.
            let h = unsafe {
                SetWinEventHook(
                    min,
                    max,
                    None,
                    Some(callback),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            if h.is_invalid() {
                return Err(crate::Error::from_thread());
            }
            hooks.0.push(h.0 as isize);
        }
        Ok(hooks)
    }
}

impl Drop for WinEventHooks {
    fn drop(&mut self) {
        for &h in &self.0 {
            // SAFETY: each handle came from SetWinEventHook and is unhooked once.
            unsafe {
                let _ = UnhookWinEvent(HWINEVENTHOOK(h as *mut core::ffi::c_void));
            }
        }
    }
}
