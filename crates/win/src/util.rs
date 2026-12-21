use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
use windows::core::{HSTRING, PCWSTR};

/// Held for the life of the process; a second instance sees the mutex exists.
#[derive(Debug)]
pub struct SingleInstance(HANDLE);

impl SingleInstance {
    /// Returns `Ok(None)` if another instance (same user session) is running.
    pub fn acquire(name: &str) -> crate::Result<Option<Self>> {
        let name = HSTRING::from(format!("Local\\{name}"));
        // SAFETY: `name` outlives the call; no security attributes (default
        // ACL, current user's session namespace). The returned handle is
        // owned by `SingleInstance` and closed exactly once in Drop.
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(name.as_ptr()))? };
        // SAFETY: reads this thread's last-error value, set by CreateMutexW.
        let already = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        if already {
            // SAFETY: handle came from CreateMutexW above and is not used again.
            unsafe {
                let _ = CloseHandle(handle);
            }
            return Ok(None);
        }
        Ok(Some(SingleInstance(handle)))
    }
}

impl Drop for SingleInstance {
    fn drop(&mut self) {
        // SAFETY: we own this handle; it is closed only here.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Anchor is a windows-subsystem app (no console window when started from
/// Explorer). When started from a terminal, attach to that terminal so
/// `--list`, `--help` and log lines are visible. Does nothing if output is
/// already redirected (pipes, files).
pub fn attach_parent_console() {
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE,
    };
    // SAFETY: GetStdHandle/AttachConsole have no memory preconditions.
    unsafe {
        let redirected =
            GetStdHandle(STD_ERROR_HANDLE).is_ok_and(|h| !h.is_invalid() && !h.0.is_null());
        if !redirected {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}

pub fn current_process_id() -> u32 {
    // SAFETY: no preconditions.
    unsafe { windows::Win32::System::Threading::GetCurrentProcessId() }
}

/// "2026-12-21 14:03:07.123" in local time.
pub fn local_timestamp() -> String {
    // SAFETY: GetLocalTime has no preconditions and returns by value.
    let t = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds
    )
}

/// Blocking error dialog for fatal startup problems. Do not call from inside
/// a window or event handler (it runs a modal loop).
pub fn error_box(title: &str, text: &str) {
    let title = HSTRING::from(title);
    let text = HSTRING::from(text);
    // SAFETY: both strings outlive the call; no owner window.
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}
