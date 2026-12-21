//! Creating and moving Anchor's own windows.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{BLACK_BRUSH, GetStockObject, HBRUSH, InvalidateRect};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForSystem, GetDpiForWindow,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DestroyWindow, GetCursorPos,
    GetSystemMetrics, GetWindowRect, HWND_TOPMOST, IDC_ARROW, LoadCursorW, RegisterClassExW,
    SM_CXDRAG, SPI_GETWORKAREA, SW_SHOWNA, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SetWindowPos, SetWindowTextW, ShowWindow,
    SystemParametersInfoW, WINDOW_EX_STYLE, WINDOW_STYLE, WNDCLASSEXW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_OVERLAPPEDWINDOW, WS_POPUP,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::Hwnd;
use crate::dispatch::wndproc;

/// Rectangle in physical (screen) pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl From<RECT> for Rect {
    fn from(r: RECT) -> Self {
        Rect {
            x: r.left,
            y: r.top,
            w: r.right - r.left,
            h: r.bottom - r.top,
        }
    }
}

/// What kind of Anchor-owned window this is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindowKind {
    /// Topmost, non-activating tool popup hosting one DWM thumbnail.
    Thumbnail,
    /// Invisible top-level window: hotkeys, timers, tray, menus, broadcasts.
    Hidden,
    /// Topmost, non-activating, click-through popup for the hover zoom
    /// (F10): mouse input passes through to the thumbnail underneath.
    Zoom,
    /// Ordinary top-level window (used by the fake-EVE test harness).
    App,
}

thread_local! {
    static KINDS: RefCell<HashMap<Hwnd, WindowKind>> = RefCell::new(HashMap::new());
    static REGISTERED: RefCell<bool> = const { RefCell::new(false) };
}

pub(crate) fn kind_of(h: Hwnd) -> Option<WindowKind> {
    KINDS.with(|k| k.borrow().get(&h).copied())
}

const CLASS: PCWSTR = w!("Anchor.Window");

fn ensure_class() -> crate::Result<()> {
    if REGISTERED.with(|r| *r.borrow()) {
        return Ok(());
    }
    // SAFETY: null module name = this executable; always valid.
    let instance = unsafe { GetModuleHandleW(None)? };
    // SAFETY: loads a predefined system cursor; no module handle needed.
    let cursor = unsafe { LoadCursorW(None, IDC_ARROW)? };
    let class = WNDCLASSEXW {
        cbSize: size_of::<WNDCLASSEXW>() as u32,
        style: CS_HREDRAW | CS_VREDRAW,
        lpfnWndProc: Some(wndproc),
        hInstance: instance.into(),
        hCursor: cursor,
        // SAFETY: stock objects are process-global and never freed.
        hbrBackground: HBRUSH(unsafe { GetStockObject(BLACK_BRUSH) }.0),
        lpszClassName: CLASS,
        ..Default::default()
    };
    // SAFETY: `class` is fully initialised and CLASS is a static string.
    let atom = unsafe { RegisterClassExW(&class) };
    if atom == 0 {
        return Err(crate::Error::from_thread());
    }
    REGISTERED.with(|r| *r.borrow_mut() = true);
    Ok(())
}

/// Create one of Anchor's own windows. `Thumbnail` and `App` windows are
/// created hidden; call [`show_no_activate`] to show them.
pub fn create_window(kind: WindowKind, title: &str, rect: Rect) -> crate::Result<Hwnd> {
    ensure_class()?;
    let (ex, style, parent): (WINDOW_EX_STYLE, WINDOW_STYLE, Option<HWND>) = match kind {
        WindowKind::Thumbnail => (
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            WS_POPUP,
            None,
        ),
        // A never-shown top-level window (not message-only): it receives the
        // broadcasts Anchor needs (display changes, TaskbarCreated) and can
        // own popup menus.
        WindowKind::Hidden => (WS_EX_TOOLWINDOW, WS_POPUP, None),
        WindowKind::Zoom => (
            WS_EX_TOOLWINDOW
                | WS_EX_TOPMOST
                | WS_EX_NOACTIVATE
                | windows::Win32::UI::WindowsAndMessaging::WS_EX_TRANSPARENT
                | windows::Win32::UI::WindowsAndMessaging::WS_EX_LAYERED,
            WS_POPUP,
            None,
        ),
        WindowKind::App => (WINDOW_EX_STYLE(0), WS_OVERLAPPEDWINDOW, None),
    };
    let (x, y, w, h) = if kind == WindowKind::App && rect == Rect::default() {
        (CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT, CW_USEDEFAULT)
    } else {
        (rect.x, rect.y, rect.w, rect.h)
    };
    let title = HSTRING::from(title);
    // SAFETY: null module name = this executable.
    let instance = unsafe { GetModuleHandleW(None)? };
    // SAFETY: the class is registered, strings outlive the call, no create
    // params are passed.
    let hwnd = unsafe {
        CreateWindowExW(
            ex,
            CLASS,
            PCWSTR(title.as_ptr()),
            style,
            x,
            y,
            w,
            h,
            parent,
            None,
            Some(instance.into()),
            None,
        )?
    };
    let h = Hwnd::from_raw(hwnd);
    if kind == WindowKind::Zoom {
        use windows::Win32::UI::WindowsAndMessaging::{LWA_ALPHA, SetLayeredWindowAttributes};
        // SAFETY: our own layered window; fully opaque, layered only so that
        // WS_EX_TRANSPARENT makes it click-through.
        unsafe {
            let _ = SetLayeredWindowAttributes(
                hwnd,
                windows::Win32::Foundation::COLORREF(0),
                255,
                LWA_ALPHA,
            );
        }
    }
    KINDS.with(|k| k.borrow_mut().insert(h, kind));
    Ok(h)
}

/// Destroy one of our own windows.
pub fn destroy_window(h: Hwnd) {
    KINDS.with(|k| k.borrow_mut().remove(&h));
    // SAFETY: destroying a window created by this thread; failure (already
    // destroyed) is harmless.
    unsafe {
        let _ = DestroyWindow(h.raw());
    }
}

/// Show without activating (Anchor's windows never steal focus).
pub fn show_no_activate(h: Hwnd) {
    // SAFETY: plain show-state change of one of our windows.
    unsafe {
        let _ = ShowWindow(h.raw(), SW_SHOWNA);
    }
}

pub fn set_title(h: Hwnd, title: &str) {
    let title = HSTRING::from(title);
    // SAFETY: string outlives the call; only used on our own windows.
    unsafe {
        let _ = SetWindowTextW(h.raw(), PCWSTR(title.as_ptr()));
    }
}

/// Move one of our windows (keeps size and z-order).
pub fn move_window(h: Hwnd, x: i32, y: i32) {
    // SAFETY: repositions a window; never activates it.
    unsafe {
        let _ = SetWindowPos(
            h.raw(),
            None,
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Move and resize one of our topmost windows, keeping it topmost.
pub fn set_window_rect(h: Hwnd, r: Rect) {
    let after = if matches!(kind_of(h), Some(WindowKind::Thumbnail | WindowKind::Zoom)) {
        Some(HWND_TOPMOST)
    } else {
        None
    };
    let flags = if after.is_some() {
        SWP_NOACTIVATE
    } else {
        SWP_NOACTIVATE | SWP_NOZORDER
    };
    // SAFETY: repositions a window; never activates it.
    unsafe {
        let _ = SetWindowPos(h.raw(), after, r.x, r.y, r.w, r.h, flags);
    }
}

pub fn window_rect(h: Hwnd) -> Option<Rect> {
    let mut r = RECT::default();
    // SAFETY: valid out-pointer; fails cleanly for a dead window.
    unsafe { GetWindowRect(h.raw(), &mut r).ok()? };
    Some(r.into())
}

pub fn invalidate(h: Hwnd) {
    // SAFETY: schedules a repaint of the whole client area.
    unsafe {
        let _ = InvalidateRect(Some(h.raw()), None, false);
    }
}

pub fn set_capture(h: Hwnd) {
    // SAFETY: captures the mouse for one of our windows during a drag.
    unsafe {
        SetCapture(h.raw());
    }
}

pub fn release_capture() {
    // SAFETY: no preconditions.
    unsafe {
        let _ = ReleaseCapture();
    }
}

/// Cursor position in screen pixels.
pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    // SAFETY: valid out-pointer.
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

/// System drag threshold in pixels.
pub fn drag_threshold() -> i32 {
    // SAFETY: no preconditions.
    unsafe { GetSystemMetrics(SM_CXDRAG) }.max(2)
}

pub fn window_dpi(h: Hwnd) -> u32 {
    // SAFETY: returns 0 for an invalid window, which we map to 96.
    let dpi = unsafe { GetDpiForWindow(h.raw()) };
    if dpi == 0 { 96 } else { dpi }
}

/// Make the process Per-Monitor V2 DPI aware. Call first thing in `main`,
/// before any window exists. Returns false if it was already set (e.g. by a
/// manifest) or the OS refused; both are harmless.
///
/// Done in code rather than via an embedded manifest so the build needs no
/// build script: Smart App Control can block freshly compiled unsigned
/// build-script executables on developer machines.
pub fn enable_per_monitor_dpi_v2() -> bool {
    // SAFETY: process-wide setting with no pointer arguments.
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2).is_ok() }
}

pub fn system_dpi() -> u32 {
    // SAFETY: no preconditions.
    unsafe { GetDpiForSystem() }
}

/// Primary monitor work area (excludes the taskbar).
pub fn work_area() -> Rect {
    let mut r = RECT::default();
    // SAFETY: SPI_GETWORKAREA writes one RECT to the pointer we pass.
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut r as *mut RECT as *mut core::ffi::c_void),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    if ok.is_ok() {
        r.into()
    } else {
        Rect {
            x: 0,
            y: 0,
            w: 1920,
            h: 1080,
        }
    }
}

/// Mouse cursor shapes for thumbnails (move vs resize zones).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorKind {
    Arrow,
    SizeWE,
    SizeNS,
    SizeNWSE,
}

/// Set the cursor while handling `WindowMessage::SetCursor`.
pub fn set_cursor(kind: CursorKind) {
    use windows::Win32::UI::WindowsAndMessaging::{
        IDC_SIZENS, IDC_SIZENWSE, IDC_SIZEWE, SetCursor,
    };
    let id = match kind {
        CursorKind::Arrow => IDC_ARROW,
        CursorKind::SizeWE => IDC_SIZEWE,
        CursorKind::SizeNS => IDC_SIZENS,
        CursorKind::SizeNWSE => IDC_SIZENWSE,
    };
    // SAFETY: loads a shared system cursor (never freed) and selects it.
    unsafe {
        if let Ok(c) = LoadCursorW(None, id) {
            SetCursor(Some(c));
        }
    }
}

/// Hide one of our windows.
pub fn hide_window(h: Hwnd) {
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    // SAFETY: plain show-state change of one of our windows.
    unsafe {
        let _ = ShowWindow(h.raw(), SW_HIDE);
    }
}

pub fn is_visible(h: Hwnd) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsWindowVisible;
    // SAFETY: read-only query.
    unsafe { IsWindowVisible(h.raw()).as_bool() }
}

/// Start (or restart) a timer on one of our windows; fires `WindowMessage::Timer`.
pub fn set_timer(h: Hwnd, id: usize, ms: u32) {
    use windows::Win32::UI::WindowsAndMessaging::SetTimer;
    // SAFETY: timer on our own window, no callback (delivered as WM_TIMER).
    unsafe {
        SetTimer(Some(h.raw()), id, ms, None);
    }
}

pub fn kill_timer(h: Hwnd, id: usize) {
    use windows::Win32::UI::WindowsAndMessaging::KillTimer;
    // SAFETY: stops a timer we started; harmless if not running.
    unsafe {
        let _ = KillTimer(Some(h.raw()), id);
    }
}

/// Minimize a client window (thumbnail menu). Async: never blocks on a busy
/// client. Window management only, like the title-bar button.
pub fn minimize_window(h: Hwnd) {
    use windows::Win32::UI::WindowsAndMessaging::{SW_MINIMIZE, ShowWindowAsync};
    // SAFETY: show-state request; fails cleanly for a dead window.
    unsafe {
        let _ = ShowWindowAsync(h.raw(), SW_MINIMIZE);
    }
}

/// Move/resize a client window (F22 saved rect). Async so a busy client can
/// never block Anchor; does not activate or change z-order.
pub fn place_client_window(h: Hwnd, r: Rect) {
    use windows::Win32::UI::WindowsAndMessaging::SWP_ASYNCWINDOWPOS;
    // SAFETY: window-management call on a handle; fails cleanly if dead.
    unsafe {
        let _ = SetWindowPos(
            h.raw(),
            None,
            r.x,
            r.y,
            r.w,
            r.h,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// Ask for `WindowMessage::MouseHover` (after the system hover delay) and
/// `WindowMessage::MouseLeave` for one of our windows. Call again after each
/// hover/leave to keep tracking.
pub fn track_mouse(h: Hwnd) {
    use windows::Win32::UI::Controls::HOVER_DEFAULT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        TME_HOVER, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
    };
    let mut t = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_HOVER | TME_LEAVE,
        hwndTrack: h.raw(),
        dwHoverTime: HOVER_DEFAULT,
    };
    // SAFETY: `t` is fully initialised and outlives the call; our own window.
    unsafe {
        let _ = TrackMouseEvent(&mut t);
    }
}

/// The monitor work area (excluding the taskbar) containing `r`'s centre.
pub fn work_area_for(r: Rect) -> Rect {
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
    };
    let p = POINT {
        x: r.x + r.w / 2,
        y: r.y + r.h / 2,
    };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: valid out-pointer; MONITOR_DEFAULTTONEAREST always returns a monitor.
    unsafe {
        let m = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        if GetMonitorInfoW(m, &mut info).as_bool() {
            return info.rcWork.into();
        }
    }
    work_area()
}
