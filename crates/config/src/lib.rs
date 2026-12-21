//! Anchor's two files, both in the config directory:
//!
//! - `anchor.toml`: **your** settings. Anchor creates it once with comments
//!   and defaults, then only ever reads it (and reloads it when you save).
//! - `layout.toml`: thumbnail positions. Anchor writes it whenever you move
//!   or resize a thumbnail.
//!
//! Keeping them apart means Anchor can never overwrite an edit you just made
//! to your settings with its own stale copy.
#![forbid(unsafe_code)]

mod error;
mod layout;
mod reader;
mod settings;
mod write;

pub use error::{ConfigError, Errors};
pub use layout::Layout;
pub use settings::{
    Border, Character, Color, DEFAULT_SETTINGS, General, Group, Label, LabelAnchor, SCHEMA_VERSION,
    Settings, Thumbnails,
};
pub use write::write_atomic;

pub const SETTINGS_FILE: &str = "anchor.toml";
pub const LAYOUT_FILE: &str = "layout.toml";
