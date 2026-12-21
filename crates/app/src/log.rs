//! Local-only log: stderr (when started from a terminal) plus
//! `<config dir>\logs\anchor.log`. Nothing is ever sent anywhere.
//! Rotates once at 5 MB.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

const MAX_BYTES: u64 = 5 * 1024 * 1024;

static FILE: OnceLock<Mutex<Option<File>>> = OnceLock::new();

pub fn init(dir: &Path) -> Option<PathBuf> {
    let path = fs::create_dir_all(dir)
        .ok()
        .map(|()| dir.join("anchor.log"));
    let file = path.as_ref().and_then(|p| {
        if fs::metadata(p)
            .map(|m| m.len() > MAX_BYTES)
            .unwrap_or(false)
        {
            let _ = fs::rename(p, p.with_extension("log.1"));
        }
        OpenOptions::new().create(true).append(true).open(p).ok()
    });
    let ok = file.is_some();
    let _ = FILE.set(Mutex::new(file));
    path.filter(|_| ok)
}

pub fn write(line: &str) {
    let line = format!("{} {line}", anchor_win::local_timestamp());
    eprintln!("{line}");
    if let Some(m) = FILE.get()
        && let Ok(mut f) = m.lock()
        && let Some(f) = f.as_mut()
    {
        let _ = writeln!(f, "{line}");
    }
}

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => { $crate::log::write(&format!($($arg)*)) };
}

/// Log panics (with location) before the process exits. Anchor's windows
/// are all owned by this process, so they disappear with it: a crash can
/// never leave an EVE window hidden or stuck topmost.
pub fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        write(&format!("PANIC: {info}"));
        default(info);
    }));
}
