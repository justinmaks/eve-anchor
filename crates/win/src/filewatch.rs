//! Watch a folder for changes (settings hot-reload) without a thread or
//! polling: the change-notification handle is waited on by the message loop.

use std::path::Path;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
};
use windows::core::HSTRING;

use crate::dispatch::{add_wait, remove_wait};

/// Watches one folder (not its subfolders). When anything in it changes,
/// the installed handler's `on_signal(token)` runs. Stops on drop.
#[derive(Debug)]
pub struct DirWatch(isize);

impl DirWatch {
    pub fn new(dir: &Path, token: u32) -> crate::Result<Self> {
        let path = HSTRING::from(dir.as_os_str());
        // SAFETY: `path` outlives the call; returns an owned handle that is
        // closed in Drop.
        let h = unsafe {
            FindFirstChangeNotificationW(
                &path,
                false,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_LAST_WRITE
                    | FILE_NOTIFY_CHANGE_SIZE,
            )?
        };
        add_wait(h.0 as isize, token);
        Ok(DirWatch(h.0 as isize))
    }
}

/// Re-arm after a signal so the next change is reported too.
pub(crate) fn rearm(h: isize) {
    // SAFETY: `h` is a live change-notification handle from DirWatch.
    unsafe {
        let _ = FindNextChangeNotification(HANDLE(h as *mut _));
    }
}

impl Drop for DirWatch {
    fn drop(&mut self) {
        remove_wait(self.0);
        // SAFETY: closes the handle opened in `new`, exactly once.
        unsafe {
            let _ = FindCloseChangeNotification(HANDLE(self.0 as *mut _));
        }
    }
}
