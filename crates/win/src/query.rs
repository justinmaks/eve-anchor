//! Read-only questions about other windows. Nothing here sends a message to,
//! or opens with more than "query limited information", another process.

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GA_ROOT, GW_OWNER, GetAncestor, GetClientRect, GetForegroundWindow, GetWindow,
    GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible,
};
use windows::core::{BOOL, PWSTR};

use crate::Hwnd;

/// All top-level windows, in z-order.
pub fn top_level_windows() -> Vec<Hwnd> {
    extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        // SAFETY: lparam is the &mut Vec passed below, alive for the whole
        // synchronous EnumWindows call and not aliased elsewhere.
        let out = unsafe { &mut *(lparam.0 as *mut Vec<Hwnd>) };
        out.push(Hwnd::from_raw(hwnd));
        BOOL(1)
    }
    let mut out: Vec<Hwnd> = Vec::new();
    // SAFETY: the callback only touches `out`, which outlives the call.
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut out as *mut Vec<Hwnd> as isize));
    }
    out
}

/// The window's title. For a window of another process this reads the
/// caption text the system already holds; it does not send WM_GETTEXT, so a
/// hung client cannot hang Anchor.
pub fn window_title(h: Hwnd) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: buffer is valid for its full length; returns chars written.
    let n = unsafe { GetWindowTextW(h.raw(), &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub fn window_pid(h: Hwnd) -> Option<u32> {
    let mut pid = 0u32;
    // SAFETY: valid out-pointer; returns 0 thread id for a dead window.
    let tid = unsafe { GetWindowThreadProcessId(h.raw(), Some(&mut pid)) };
    (tid != 0 && pid != 0).then_some(pid)
}

/// File name (e.g. `exefile.exe`) of a process's image, using the minimum
/// access right Windows offers. Never reads the process's memory.
pub fn process_image_name(pid: u32) -> Option<String> {
    // SAFETY: requests only PROCESS_QUERY_LIMITED_INFORMATION; handle is
    // closed below on every path.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? };
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: buffer and length describe valid writable storage.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
    };
    // SAFETY: handle came from OpenProcess above and is used no further.
    unsafe {
        let _ = CloseHandle(handle);
    }
    ok.ok()?;
    let path = String::from_utf16_lossy(&buf[..len as usize]);
    path.rsplit(['\\', '/']).next().map(str::to_owned)
}

/// A visible, unowned top-level window (what shows on the taskbar).
pub fn is_top_level_app_window(h: Hwnd) -> bool {
    // SAFETY: all three calls are read-only queries tolerant of dead handles.
    unsafe {
        IsWindowVisible(h.raw()).as_bool()
            && GetAncestor(h.raw(), GA_ROOT) == h.raw()
            && GetWindow(h.raw(), GW_OWNER).is_err()
    }
}

pub fn is_window(h: Hwnd) -> bool {
    // SAFETY: read-only query.
    unsafe { IsWindow(Some(h.raw())).as_bool() }
}

pub fn is_iconic(h: Hwnd) -> bool {
    // SAFETY: read-only query.
    unsafe { IsIconic(h.raw()).as_bool() }
}

pub fn foreground_window() -> Hwnd {
    // SAFETY: no preconditions.
    Hwnd::from_raw(unsafe { GetForegroundWindow() })
}

/// Size of a window's client area (also works for other processes' windows).
pub fn client_size(h: Hwnd) -> Option<(i32, i32)> {
    let mut r = RECT::default();
    // SAFETY: valid out-pointer; read-only.
    unsafe { GetClientRect(h.raw(), &mut r).ok()? };
    Some((r.right - r.left, r.bottom - r.top))
}

/// CPU time used so far (user + kernel, in milliseconds) and the current
/// working set (bytes) of a process. Used by the performance tests to
/// measure Anchor itself. Same minimum access right as above.
pub fn process_stats(pid: u32) -> Option<(u64, usize)> {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows::Win32::System::Threading::GetProcessTimes;
    // SAFETY: requests only PROCESS_QUERY_LIMITED_INFORMATION; handle is
    // closed below on every path.
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()? };
    let (mut created, mut exited, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    let mut mem = PROCESS_MEMORY_COUNTERS {
        cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    // SAFETY: all out-pointers are valid locals; `cb` holds the struct size.
    let (times, memory) = unsafe {
        (
            GetProcessTimes(handle, &mut created, &mut exited, &mut kernel, &mut user),
            GetProcessMemoryInfo(handle, &mut mem, mem.cb),
        )
    };
    // SAFETY: handle came from OpenProcess above and is used no further.
    unsafe {
        let _ = CloseHandle(handle);
    }
    times.ok()?;
    memory.ok()?;
    let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
    Some(((ticks(kernel) + ticks(user)) / 10_000, mem.WorkingSetSize))
}
