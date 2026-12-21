//! Anchor's two files, both in the config directory:
//!
//! - `anchor.toml`: **your** settings. Anchor creates it once with comments
//!   and defaults. After that it only writes it when you click Save in the
//!   settings window, editing it in place so your comments survive. It
//!   reloads it whenever you save it yourself.
//! - `layout.toml`: positions Anchor remembers (thumbnails, client windows,
//!   active profile). Anchor writes it as you move things.
//!
//! Keeping them apart means moving a thumbnail can never overwrite an edit
//! you just made to your settings.
#![forbid(unsafe_code)]

mod edit;
mod error;
mod layout;
mod reader;
mod settings;
mod write;

pub use edit::{Draft, DraftCharacter, DraftGroup, DraftProfile, render};
pub use error::{ConfigError, Errors};
pub use layout::{Layout, ProfileLayout};
pub use settings::{
    Border, Character, Color, DEFAULT_PROFILE, DEFAULT_SETTINGS, General, Group, Label,
    LabelAnchor, Profile, SCHEMA_VERSION, Settings, Thumbnails,
};
pub use write::write_atomic;

pub const SETTINGS_FILE: &str = "anchor.toml";
pub const LAYOUT_FILE: &str = "layout.toml";
