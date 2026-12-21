//! Opening Anchor's own files and folders for the user.

use std::path::Path;

use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, PCWSTR, w};

fn shell_open(file: &HSTRING, params: Option<&HSTRING>) -> bool {
    let params = params.map_or(PCWSTR::null(), |p| PCWSTR(p.as_ptr()));
    // SAFETY: all strings outlive the call; "open" is a standard verb.
    let r = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(file.as_ptr()),
            params,
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    r.0 as isize > 32
}

/// Open a text file in Notepad (always present; .toml often has no
/// association).
pub fn open_in_notepad(path: &Path) -> bool {
    let arg = HSTRING::from(format!("\"{}\"", path.display()));
    shell_open(&HSTRING::from("notepad.exe"), Some(&arg))
}

/// Open a folder in File Explorer.
pub fn open_folder(path: &Path) -> bool {
    shell_open(&HSTRING::from(path.as_os_str()), None)
}
