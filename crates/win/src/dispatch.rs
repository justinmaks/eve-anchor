//! One handler per UI thread receives window messages, window events and
//! signalled wait handles (file-change notifications).
//!
//! Re-entrancy: Win32 can call back into our window procedure while a handler
//! is already running (e.g. `SetWindowPos` sends `WM_WINDOWPOSCHANGING`, and
//! a popup menu runs its own modal loop). The handler is held in a
//! `RefCell`; a nested window message while it is borrowed goes to
//! `DefWindowProcW`, and nested window events / wait signals are queued and
//! delivered as soon as the outer call returns. Nothing ever panics on a
//! double borrow.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use windows::Win32::Foundation::{HANDLE, HWND, LPARAM, LRESULT, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::INFINITE;
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DispatchMessageW, HTCLIENT, MA_NOACTIVATE, MSG, MWMO_INPUTAVAILABLE,
    MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, PostQuitMessage, QS_ALLINPUT,
    RegisterWindowMessageW, TranslateMessage, WM_APP, WM_CAPTURECHANGED, WM_CLOSE, WM_CONTEXTMENU,
    WM_DESTROY, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_HOTKEY, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_PAINT, WM_QUIT, WM_RBUTTONUP, WM_SETCURSOR, WM_TIMER,
};
use windows::core::w;

use crate::window::{Rect, WindowKind, kind_of};
use crate::{Hwnd, WinEvent};

/// Callback message id used by the tray icon.
pub(crate) const WM_TRAY: u32 = WM_APP + 1;
const NIN_SELECT: u32 = 0x400; // WM_USER
const NIN_KEYSELECT: u32 = 0x401;
const WM_MOUSEHOVER: u32 = 0x02A1;
const WM_MOUSELEAVE: u32 = 0x02A3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    /// Left click or Enter on the icon.
    Select,
    /// Right click or the menu key.
    ContextMenu,
}

/// The messages Anchor cares about, already decoded.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindowMessage {
    Paint,
    /// Client coordinates.
    LButtonDown {
        x: i32,
        y: i32,
    },
    LButtonUp {
        x: i32,
        y: i32,
    },
    MouseMove {
        x: i32,
        y: i32,
    },
    /// The mouse rested on the window (see [`crate::track_mouse`]).
    MouseHover,
    /// The mouse left the window (see [`crate::track_mouse`]).
    MouseLeave,
    RButtonUp {
        x: i32,
        y: i32,
    },
    CaptureLost,
    /// Cursor over the client area: call [`crate::set_cursor`] and return `Some(1)`.
    SetCursor,
    Hotkey {
        id: i32,
    },
    Timer {
        id: usize,
    },
    DpiChanged {
        dpi: u32,
        suggested: Rect,
    },
    /// Monitors were added, removed or changed resolution.
    DisplayChange,
    /// Explorer restarted: re-add the tray icon.
    TaskbarCreated,
    /// `x`, `y` are screen coordinates for the menu.
    Tray {
        event: TrayEvent,
        x: i32,
        y: i32,
    },
    /// A settings-dialog control was used (`id`, notification `code`).
    Command {
        id: u16,
        code: u16,
    },
    Close,
    Destroy,
}

/// Implemented by the app (and the fake-EVE harness).
pub trait Handler {
    /// Return `Some(result)` if handled, `None` for default processing.
    /// For `Paint`, call [`crate::paint_frame`] and return `Some(0)`.
    fn on_message(&mut self, hwnd: Hwnd, msg: WindowMessage) -> Option<isize>;
    fn on_win_event(&mut self, _event: WinEvent) {}
    /// A handle registered with a token (e.g. a [`crate::DirWatch`]) fired.
    fn on_signal(&mut self, _token: u32) {}
}

#[derive(Debug, Clone, Copy)]
enum Pending {
    Event(WinEvent),
    Signal(u32),
}

thread_local! {
    static HANDLER: RefCell<Option<Box<dyn Handler>>> = const { RefCell::new(None) };
    static PENDING: RefCell<VecDeque<Pending>> = const { RefCell::new(VecDeque::new()) };
    /// Raw handles to wait on, with their tokens.
    static WAITS: RefCell<Vec<(isize, u32)>> = const { RefCell::new(Vec::new()) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
}

pub(crate) fn add_wait(handle: isize, token: u32) {
    WAITS.with(|w| w.borrow_mut().push((handle, token)));
}

pub(crate) fn remove_wait(handle: isize) {
    WAITS.with(|w| w.borrow_mut().retain(|&(h, _)| h != handle));
}

/// Install the handler for this thread (replaces any previous one).
pub fn install_handler(handler: Box<dyn Handler>) {
    HANDLER.with(|h| *h.borrow_mut() = Some(handler));
}

/// Deliver queued events while the handler is free.
fn drain_pending() {
    loop {
        let Some(p) = PENDING.with(|q| q.borrow_mut().pop_front()) else {
            return;
        };
        let delivered = HANDLER.with(|h| match h.try_borrow_mut() {
            Ok(mut slot) => {
                if let Some(handler) = slot.as_mut() {
                    guard(|| match p {
                        Pending::Event(ev) => handler.on_win_event(ev),
                        Pending::Signal(t) => handler.on_signal(t),
                    });
                }
                true
            }
            Err(_) => false,
        });
        if !delivered {
            // Still busy: put it back; the outer call will drain on return.
            PENDING.with(|q| q.borrow_mut().push_front(p));
            return;
        }
    }
}

/// A panic must not unwind across the FFI boundary. The panic hook has
/// already logged it; exit at once (all Anchor windows die with the process).
fn guard<R>(f: impl FnOnce() -> R) -> R {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f))
        .unwrap_or_else(|_| std::process::abort())
}

pub(crate) fn dispatch_win_event(ev: WinEvent) {
    PENDING.with(|q| q.borrow_mut().push_back(Pending::Event(ev)));
    drain_pending();
}

fn taskbar_created_msg() -> u32 {
    TASKBAR_CREATED.with(|c| {
        if c.get() == 0 {
            // SAFETY: registers (or looks up) a well-known message name.
            c.set(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
        }
        c.get()
    })
}

fn decode(msg: u32, wparam: WPARAM, lparam: LPARAM) -> Option<WindowMessage> {
    let x = i32::from(lparam.0 as i16);
    let y = i32::from((lparam.0 >> 16) as i16);
    if msg == taskbar_created_msg() {
        return Some(WindowMessage::TaskbarCreated);
    }
    Some(match msg {
        WM_PAINT => WindowMessage::Paint,
        WM_LBUTTONDOWN => WindowMessage::LButtonDown { x, y },
        WM_LBUTTONUP => WindowMessage::LButtonUp { x, y },
        WM_MOUSEMOVE => WindowMessage::MouseMove { x, y },
        WM_RBUTTONUP => WindowMessage::RButtonUp { x, y },
        WM_MOUSEHOVER => WindowMessage::MouseHover,
        WM_MOUSELEAVE => WindowMessage::MouseLeave,
        WM_CAPTURECHANGED => WindowMessage::CaptureLost,
        WM_SETCURSOR if (lparam.0 & 0xFFFF) as u32 == HTCLIENT => WindowMessage::SetCursor,
        WM_HOTKEY => WindowMessage::Hotkey {
            id: wparam.0 as i32,
        },
        WM_TIMER => WindowMessage::Timer { id: wparam.0 },
        WM_DISPLAYCHANGE => WindowMessage::DisplayChange,
        WM_DPICHANGED => {
            // SAFETY: for WM_DPICHANGED, lParam points to a RECT owned by the
            // system for the duration of this message.
            let r = unsafe { *(lparam.0 as *const windows::Win32::Foundation::RECT) };
            WindowMessage::DpiChanged {
                dpi: (wparam.0 & 0xFFFF) as u32,
                suggested: Rect::from(r),
            }
        }
        WM_TRAY => {
            // NOTIFYICON_VERSION_4: event in LOWORD(lParam), anchor point
            // (screen coordinates) in wParam.
            let event = match (lparam.0 & 0xFFFF) as u32 {
                WM_CONTEXTMENU => TrayEvent::ContextMenu,
                NIN_SELECT | NIN_KEYSELECT => TrayEvent::Select,
                _ => return None,
            };
            WindowMessage::Tray {
                event,
                x: i32::from(wparam.0 as i16),
                y: i32::from((wparam.0 >> 16) as i16),
            }
        }
        WM_CLOSE => WindowMessage::Close,
        WM_DESTROY => WindowMessage::Destroy,
        _ => return None,
    })
}

/// Hand a decoded message to the handler. `None` if unhandled, or if the
/// handler is busy (re-entrant call).
pub(crate) fn deliver(hwnd: Hwnd, m: WindowMessage) -> Option<isize> {
    let r = guard(|| {
        HANDLER.with(|h| match h.try_borrow_mut() {
            Ok(mut slot) => slot
                .as_mut()
                .and_then(|handler| handler.on_message(hwnd, m)),
            Err(_) => None,
        })
    });
    drain_pending();
    r
}

pub(crate) extern "system" fn wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Thumbnail windows must never take activation from the game client.
    if msg == WM_MOUSEACTIVATE && kind_of(Hwnd::from_raw(hwnd)) == Some(WindowKind::Thumbnail) {
        return LRESULT(MA_NOACTIVATE as isize);
    }
    let result = decode(msg, wparam, lparam).and_then(|m| deliver(Hwnd::from_raw(hwnd), m));
    match result {
        Some(r) => LRESULT(r),
        // SAFETY: forwarding the unmodified message to the default procedure.
        None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
/// Run until [`post_quit`] is called. Returns the exit code.
///
/// Waits on window messages and on registered handles at once, so the
/// thread sleeps until something happens: no polling.
pub fn run_message_loop() -> i32 {
    let _ = taskbar_created_msg();
    let mut msg = MSG::default();
    loop {
        let waits: Vec<(isize, u32)> = WAITS.with(|w| w.borrow().clone());
        let handles: Vec<HANDLE> = waits.iter().map(|&(h, _)| HANDLE(h as *mut _)).collect();
        // SAFETY: `handles` outlives the call; all are live change-notification
        // handles owned by DirWatch objects on this thread.
        let r = unsafe {
            MsgWaitForMultipleObjectsEx(Some(&handles), INFINITE, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
        };
        let idx = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if idx < handles.len() {
            let (h, token) = waits[idx];
            crate::filewatch::rearm(h);
            PENDING.with(|q| q.borrow_mut().push_back(Pending::Signal(token)));
            drain_pending();
        }
        // Drain every queued message (this is also where out-of-context
        // window events are delivered).
        // SAFETY: `msg` is a valid out-pointer.
        while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
            if msg.message == WM_QUIT {
                return msg.wParam.0 as i32;
            }
            // Tab / Enter / Esc in the settings window.
            if crate::dialog::dialog_message(&msg) {
                continue;
            }
            // SAFETY: `msg` was just filled in by PeekMessageW.
            unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        drain_pending();
    }
}

/// Ask the message loop to exit with `code`.
pub fn post_quit(code: i32) {
    // SAFETY: no preconditions; posts WM_QUIT to this thread's own queue.
    unsafe { PostQuitMessage(code) }
}
