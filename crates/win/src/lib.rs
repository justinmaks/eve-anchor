//! Safe wrappers over the Win32 and DWM calls Anchor uses.
//!
//! This is the **only** crate in the workspace allowed to contain `unsafe`.
//! Every unsafe block carries a `// SAFETY:` comment (enforced by
//! `clippy::undocumented_unsafe_blocks`). Nothing here sends input to another
//! window, hooks input, or touches another process's memory: see
//! docs/COMPLIANCE.md and clippy.toml.
//!
//! What this crate does to *other* (EVE) windows, in full: read title,
//! owning process name and client size; show a DWM thumbnail; bring to the
//! foreground (restoring if minimized); minimize; move/resize (saved rect);
//! set the Windows mixer volume of its audio sessions (F20).
//!
//! Threading: everything here is meant to be called from the single UI
//! thread that runs [`run_message_loop`].

mod audio;
mod dialog;
mod dispatch;
mod dwm;
mod filewatch;
mod focus;
mod hotkey;
mod menu;
mod monitors;
mod paint;
mod query;
mod shell;
mod tray;
mod util;
mod window;
mod winevent;

pub use audio::{AudioSession, AudioSessions};
pub use dialog::{
    Control, ControlKind, DialogSpec, IDCANCEL, IDOK, choose_color, close_dialog, create_dialog,
    enable_control, focus_control, get_text, is_checked, set_checked, set_text, show_control,
    show_dialog,
};
pub use dispatch::{
    Handler, TrayEvent, WindowMessage, install_handler, post_quit, run_message_loop,
};
pub use dwm::Thumbnail;
pub use filewatch::DirWatch;
pub use focus::{FocusOutcome, focus_window};
pub use hotkey::HotkeyRegistration;
pub use menu::{MenuItem, popup_menu};
pub use monitors::{MonitorInfo, monitors};
pub use paint::{Frame, Rgb, TextAlign, TextArea, paint_frame};
pub use query::{
    client_size, foreground_window, is_iconic, is_top_level_app_window, is_window,
    process_image_name, process_stats, top_level_windows, window_pid, window_title,
};
pub use shell::{open_folder, open_in_notepad};
pub use tray::TrayIcon;
pub use util::{
    SingleInstance, attach_parent_console, current_process_id, error_box, local_timestamp,
};
pub use window::{
    CursorKind, Rect, WindowKind, create_window, cursor_pos, destroy_window, drag_threshold,
    enable_per_monitor_dpi_v2, hide_window, invalidate, is_visible, kill_timer, minimize_window,
    move_window, place_client_window, release_capture, set_capture, set_cursor, set_timer,
    set_title, set_window_rect, show_no_activate, system_dpi, track_mouse, window_dpi, window_rect,
    work_area, work_area_for,
};
pub use winevent::{WinEvent, WinEventHooks, WinEventKind};

pub use windows::core::Error;
pub type Result<T> = windows::core::Result<T>;

/// A window handle. Plain value, safe to copy and compare; it is only ever
/// turned back into an `HWND` inside this crate. A stale handle is harmless:
/// every API we call on it fails cleanly for a destroyed window.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Hwnd(pub isize);

impl Hwnd {
    pub(crate) fn raw(self) -> windows::Win32::Foundation::HWND {
        windows::Win32::Foundation::HWND(self.0 as *mut core::ffi::c_void)
    }
    pub(crate) fn from_raw(h: windows::Win32::Foundation::HWND) -> Self {
        Hwnd(h.0 as isize)
    }
    pub fn is_null(self) -> bool {
        self.0 == 0
    }
}

impl std::fmt::Debug for Hwnd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:#010x}", self.0)
    }
}
