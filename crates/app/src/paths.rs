//! Where Anchor keeps its files.
//!
//! Order: `--config-dir <dir>` > portable mode (an `anchor.toml` next to the
//! exe) > `%APPDATA%\Anchor`.

use std::path::{Path, PathBuf};

use anchor_config::{LAYOUT_FILE, SETTINGS_FILE};

#[derive(Debug, Clone)]
pub struct Paths {
    pub dir: PathBuf,
    pub settings: PathBuf,
    pub layout: PathBuf,
    pub logs: PathBuf,
    pub portable: bool,
}

impl Paths {
    fn in_dir(dir: PathBuf, portable: bool) -> Self {
        Paths {
            settings: dir.join(SETTINGS_FILE),
            layout: dir.join(LAYOUT_FILE),
            logs: dir.join("logs"),
            dir,
            portable,
        }
    }

    pub fn resolve(explicit: Option<&Path>) -> Result<Paths, String> {
        if let Some(d) = explicit {
            return Ok(Paths::in_dir(d.to_path_buf(), false));
        }
        if let Some(exe_dir) = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            && exe_dir.join(SETTINGS_FILE).is_file()
        {
            return Ok(Paths::in_dir(exe_dir, true));
        }
        let appdata = std::env::var_os("APPDATA").ok_or("APPDATA is not set; use --config-dir")?;
        Ok(Paths::in_dir(PathBuf::from(appdata).join("Anchor"), false))
    }

    /// Stable short id for this config dir, so two Anchors with different
    /// config folders (e.g. tests) don't block each other.
    pub fn instance_id(&self) -> String {
        // FNV-1a over the lowercased path: deterministic, no dependency.
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for b in self.dir.to_string_lossy().to_lowercase().bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        format!("{h:016x}")
    }
}
