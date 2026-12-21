//! Hotkey strings like `"Ctrl+Alt+1"` or `"Shift+F13"` (F5, F6).
//!
//! Keys are stored as Windows virtual-key codes, which are just numbers, so
//! this stays Win32-free. Modifier bits match `RegisterHotKey`'s `MOD_*`.

use std::fmt;

/// Modifier bit set, values identical to Win32 `MOD_ALT` etc.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers(pub u32);

impl Modifiers {
    pub const ALT: u32 = 0x1;
    pub const CTRL: u32 = 0x2;
    pub const SHIFT: u32 = 0x4;
    pub const WIN: u32 = 0x8;

    pub fn has(self, bit: u32) -> bool {
        self.0 & bit != 0
    }
}

/// A parsed global hotkey.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hotkey {
    pub modifiers: Modifiers,
    /// Windows virtual-key code.
    pub vk: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HotkeyParseError {
    Empty,
    UnknownKey(String),
    NoKey,
    MultipleKeys,
    DuplicateModifier(String),
    /// Bare letters, digits etc. would swallow normal typing system-wide.
    NeedsModifier(String),
}

impl fmt::Display for HotkeyParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "hotkey is empty"),
            Self::UnknownKey(k) => write!(f, "unknown key {k:?}"),
            Self::NoKey => write!(f, "hotkey has modifiers but no key"),
            Self::MultipleKeys => write!(f, "hotkey has more than one non-modifier key"),
            Self::DuplicateModifier(m) => write!(f, "modifier {m:?} given twice"),
            Self::NeedsModifier(k) => write!(
                f,
                "key {k:?} needs Ctrl, Alt, Shift or Win (on its own it would block normal typing)"
            ),
        }
    }
}

impl std::error::Error for HotkeyParseError {}

/// Keys that are reasonable as a bare global hotkey (no modifier).
fn bare_ok(vk: u32) -> bool {
    matches!(
        vk,
        0x70..=0x87 /* F1-F24 */ | 0x13 /* Pause */ | 0x2D /* Insert */
    )
}

const NAMED: &[(&str, u32)] = &[
    ("Space", 0x20),
    ("Tab", 0x09),
    ("Pause", 0x13),
    ("PageUp", 0x21),
    ("PageDown", 0x22),
    ("End", 0x23),
    ("Home", 0x24),
    ("Left", 0x25),
    ("Up", 0x26),
    ("Right", 0x27),
    ("Down", 0x28),
    ("Insert", 0x2D),
    ("Delete", 0x2E),
    ("Multiply", 0x6A),
    ("Add", 0x6B),
    ("Subtract", 0x6D),
    ("Decimal", 0x6E),
    ("Divide", 0x6F),
    (";", 0xBA),
    ("=", 0xBB),
    (",", 0xBC),
    ("-", 0xBD),
    (".", 0xBE),
    ("/", 0xBF),
    ("`", 0xC0),
    ("[", 0xDB),
    ("\\", 0xDC),
    ("]", 0xDD),
    ("'", 0xDE),
];

fn key_from_name(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    let b = upper.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_uppercase() || b[0].is_ascii_digit()) {
        return Some(u32::from(b[0])); // 'A'..'Z' = 0x41.., '0'..'9' = 0x30..
    }
    if let Some(n) = upper.strip_prefix('F').and_then(|d| d.parse::<u32>().ok())
        && (1..=24).contains(&n)
    {
        return Some(0x70 + n - 1);
    }
    if let Some(n) = upper
        .strip_prefix("NUM")
        .and_then(|d| d.parse::<u32>().ok())
        && n <= 9
    {
        return Some(0x60 + n);
    }
    NAMED
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|&(_, vk)| vk)
}

fn name_from_key(vk: u32) -> String {
    match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from_u32(vk).map(String::from).unwrap_or_default(),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        0x60..=0x69 => format!("Num{}", vk - 0x60),
        _ => NAMED
            .iter()
            .find(|&&(_, v)| v == vk)
            .map(|(k, _)| (*k).to_owned())
            .unwrap_or_else(|| format!("VK{vk:#04X}")),
    }
}

impl std::str::FromStr for Hotkey {
    type Err = HotkeyParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        if s.is_empty() {
            return Err(HotkeyParseError::Empty);
        }
        // Split on '+', but allow "+" itself as a key name would be ambiguous,
        // so it is spelled "Add" instead.
        let mut mods = 0u32;
        let mut key: Option<u32> = None;
        for part in s.split('+').map(str::trim) {
            let bit = match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => Some(Modifiers::CTRL),
                "alt" => Some(Modifiers::ALT),
                "shift" => Some(Modifiers::SHIFT),
                "win" | "super" => Some(Modifiers::WIN),
                _ => None,
            };
            if let Some(bit) = bit {
                if mods & bit != 0 {
                    return Err(HotkeyParseError::DuplicateModifier(part.to_owned()));
                }
                mods |= bit;
                continue;
            }
            if part.is_empty() {
                return Err(HotkeyParseError::UnknownKey(s.to_owned()));
            }
            let vk =
                key_from_name(part).ok_or_else(|| HotkeyParseError::UnknownKey(part.to_owned()))?;
            if key.replace(vk).is_some() {
                return Err(HotkeyParseError::MultipleKeys);
            }
        }
        let vk = key.ok_or(HotkeyParseError::NoKey)?;
        if mods == 0 && !bare_ok(vk) {
            return Err(HotkeyParseError::NeedsModifier(name_from_key(vk)));
        }
        Ok(Hotkey {
            modifiers: Modifiers(mods),
            vk,
        })
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let m = self.modifiers;
        for (bit, name) in [
            (Modifiers::CTRL, "Ctrl+"),
            (Modifiers::ALT, "Alt+"),
            (Modifiers::SHIFT, "Shift+"),
            (Modifiers::WIN, "Win+"),
        ] {
            if m.has(bit) {
                f.write_str(name)?;
            }
        }
        f.write_str(&name_from_key(self.vk))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Result<Hotkey, HotkeyParseError> {
        s.parse()
    }

    #[test]
    fn parses_plan_examples() {
        let h = p("Ctrl+Alt+1").unwrap();
        assert_eq!(h.vk, 0x31);
        assert_eq!(h.modifiers.0, Modifiers::CTRL | Modifiers::ALT);
        assert_eq!(p("F13").unwrap().vk, 0x7C);
        let h = p("Shift+F13").unwrap();
        assert_eq!((h.modifiers.0, h.vk), (Modifiers::SHIFT, 0x7C));
    }

    #[test]
    fn case_and_spacing_insensitive_and_round_trips() {
        let h = p(" alt + shift + f2 ").unwrap();
        assert_eq!(h.to_string(), "Alt+Shift+F2");
        for s in [
            "Ctrl+Alt+1",
            "Ctrl+Shift+Win+Q",
            "Alt+Num5",
            "Ctrl+PageUp",
            "F24",
            "Alt+`",
        ] {
            assert_eq!(p(s).unwrap().to_string(), s);
        }
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(p(""), Err(HotkeyParseError::Empty));
        assert_eq!(p("Ctrl+Alt"), Err(HotkeyParseError::NoKey));
        assert_eq!(p("Ctrl+A+B"), Err(HotkeyParseError::MultipleKeys));
        assert!(matches!(
            p("Ctrl+Ctrl+A"),
            Err(HotkeyParseError::DuplicateModifier(_))
        ));
        assert!(matches!(
            p("Ctrl+Banana"),
            Err(HotkeyParseError::UnknownKey(_))
        ));
        assert!(matches!(p("Ctrl++"), Err(HotkeyParseError::UnknownKey(_))));
        assert!(matches!(p("F25"), Err(HotkeyParseError::UnknownKey(_))));
    }

    #[test]
    fn bare_typing_keys_need_modifier() {
        assert!(matches!(p("A"), Err(HotkeyParseError::NeedsModifier(_))));
        assert!(matches!(p("1"), Err(HotkeyParseError::NeedsModifier(_))));
        assert!(matches!(
            p("Space"),
            Err(HotkeyParseError::NeedsModifier(_))
        ));
        assert!(p("F1").is_ok());
        assert!(p("Pause").is_ok());
    }
}
