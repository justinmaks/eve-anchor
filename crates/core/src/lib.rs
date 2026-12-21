//! Pure decision logic for Anchor. No Win32, no I/O, fully unit tested.
//!
//! Window handles appear here only as an opaque [`ClientId`]; the `app` crate
//! maps them to real HWNDs.
#![forbid(unsafe_code)]

pub mod cycle;
pub mod geom;
pub mod hotkey;
pub mod place;
pub mod registry;
pub mod title;

pub use cycle::{Direction, next_in_cycle};
pub use hotkey::{Hotkey, HotkeyParseError, Modifiers};
pub use registry::{ClientEvent, ClientId, ClientRegistry};
pub use title::{ClientTitle, parse_title};
