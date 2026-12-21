//! EVE client window title parsing (F1, plan section 3.3).
//!
//! - `"EVE - Name"`: logged in as `Name` (everything after the prefix).
//! - `"EVE"`: login or character select screen.
//! - Anything else: not an EVE client window.

/// What an EVE client's title says about its state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientTitle {
    /// Login or character select screen (title is exactly "EVE").
    LoggedOut,
    /// Logged in as this character.
    LoggedIn(String),
}

impl ClientTitle {
    /// The character name, if logged in.
    pub fn character(&self) -> Option<&str> {
        match self {
            ClientTitle::LoggedIn(name) => Some(name),
            ClientTitle::LoggedOut => None,
        }
    }
}

const PREFIX: &str = "EVE - ";
/// Longest EVE character name is 37 characters; leave headroom, but reject
/// absurd titles so a hostile or broken window can't bloat config/labels.
const MAX_NAME_CHARS: usize = 64;

/// Parse a window title. Returns `None` if it is not an EVE client title.
///
/// Callers must still check the process image name first: a title alone is
/// not proof of an EVE client (any app can be titled "EVE").
pub fn parse_title(title: &str) -> Option<ClientTitle> {
    if title == "EVE" {
        return Some(ClientTitle::LoggedOut);
    }
    let name = title.strip_prefix(PREFIX)?.trim();
    if name.is_empty()
        || name.chars().count() > MAX_NAME_CHARS
        || name.chars().any(char::is_control)
    {
        return None;
    }
    Some(ClientTitle::LoggedIn(name.to_owned()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn logged_out() {
        assert_eq!(parse_title("EVE"), Some(ClientTitle::LoggedOut));
    }

    #[test]
    fn logged_in() {
        assert_eq!(
            parse_title("EVE - Main Pilot"),
            Some(ClientTitle::LoggedIn("Main Pilot".into()))
        );
    }

    #[test]
    fn name_keeps_inner_dashes_and_unicode() {
        assert_eq!(
            parse_title("EVE - Ab-Cd - Ef"),
            Some(ClientTitle::LoggedIn("Ab-Cd - Ef".into()))
        );
        assert_eq!(
            parse_title("EVE - Søren Ålesund"),
            Some(ClientTitle::LoggedIn("Søren Ålesund".into()))
        );
    }

    #[test]
    fn rejects_non_eve_titles() {
        for t in [
            "",
            "EVE -",
            "EVE - ",
            "EVE -   ",
            "eve - lowercase",
            "EVE Online Launcher",
            "EVE-O Preview",
            "Notepad - EVE - x",
            "EVEN",
        ] {
            assert_eq!(parse_title(t), None, "{t:?}");
        }
    }

    #[test]
    fn rejects_control_chars_and_overlong() {
        assert_eq!(parse_title("EVE - a\u{0007}b"), None);
        let long = format!("EVE - {}", "x".repeat(65));
        assert_eq!(parse_title(&long), None);
        let ok = format!("EVE - {}", "x".repeat(64));
        assert!(parse_title(&ok).is_some());
    }
}
