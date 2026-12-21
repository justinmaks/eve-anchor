//! `anchor.toml`: the user's settings.

use std::collections::HashMap;

use crate::Errors;
use crate::reader::{Obj, Table, Value, parse, strings, tables};
use anchor_core::Hotkey;
use anchor_core::place::Placement;

/// Current settings schema. Bump only with a migration in `migrate`.
pub const SCHEMA_VERSION: i64 = 1;

/// Longest EVE character name is 37; same limit as title parsing.
const MAX_NAME: usize = 64;

/// sRGB colour parsed from `"#RRGGBB"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Color(pub u8, pub u8, pub u8);

impl std::fmt::Display for Color {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "#{:02X}{:02X}{:02X}", self.0, self.1, self.2)
    }
}

impl Color {
    pub fn parse(s: &str) -> Option<Color> {
        let hex = s.strip_prefix('#')?;
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let v = u32::from_str_radix(hex, 16).ok()?;
        Some(Color((v >> 16) as u8, (v >> 8) as u8, v as u8))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct General {
    /// F22: restore a minimized client when switching to it.
    pub restore_minimized: bool,
    /// F9: hide the thumbnail of the client you are currently playing.
    pub hide_active_thumb: bool,
    /// F9: hide all thumbnails while no EVE client (or Anchor) is in front.
    pub hide_when_eve_not_focused: bool,
    /// F11: move a client to its saved window position when that character
    /// logs in (or when Anchor starts).
    pub restore_layout_on_login: bool,
    /// F13: minimize the other EVE clients when switching to one.
    pub minimize_inactive: bool,
    /// F19: move the client you switch to into the saved main-slot rect.
    pub main_slot: bool,
    /// F15: cycle groups without members skip clients at the login screen.
    pub cycle_skip_logged_out: bool,
}

/// F20: audio of clients that are not in front.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Audio {
    /// Volume in percent for EVE clients other than the active one.
    /// 100 = Anchor leaves audio alone; 0 = muted.
    pub background_volume: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Border {
    pub color: Color,
    pub width: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LabelAnchor {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    BottomRight,
}

impl LabelAnchor {
    pub const ALL: [LabelAnchor; 6] = [
        Self::TopLeft,
        Self::TopCenter,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomCenter,
        Self::BottomRight,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::TopLeft => "top-left",
            Self::TopCenter => "top-center",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomCenter => "bottom-center",
            Self::BottomRight => "bottom-right",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "top-left" => Self::TopLeft,
            "top-center" => Self::TopCenter,
            "top-right" => Self::TopRight,
            "bottom-left" => Self::BottomLeft,
            "bottom-center" => Self::BottomCenter,
            "bottom-right" => Self::BottomRight,
            _ => return None,
        })
    }
    pub fn is_top(self) -> bool {
        matches!(self, Self::TopLeft | Self::TopCenter | Self::TopRight)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub font: String,
    /// Points.
    pub size: i32,
    pub color: Color,
    pub anchor: LabelAnchor,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Thumbnails {
    /// At 100% display scale.
    pub default_size: (i32, i32),
    pub snap_grid: i32,
    pub snap_distance: i32,
    pub border_active: Border,
    pub border_inactive: Border,
    pub label: Label,
    /// F10: show a larger preview while hovering a thumbnail. 0 = off,
    /// otherwise the scale factor (1.25 to 4).
    pub zoom_on_hover: f64,
}

impl Eq for Thumbnails {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    pub name: String,
    pub hotkey: Option<Hotkey>,
    /// F22: where to put the client window when restoring it from minimized.
    pub client_rect: Option<Placement>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub next: Option<Hotkey>,
    pub prev: Option<Hotkey>,
    /// Character names in cycle order. Empty = every logged-in client.
    pub members: Vec<String>,
}

/// F12: a named set of active cycle groups with its own thumbnail and client
/// window layout. There is always an implicit profile called "Default".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    /// Switches to this profile.
    pub hotkey: Option<Hotkey>,
    /// Group names active in this profile. Empty = all groups.
    pub groups: Vec<String>,
}

/// Name of the profile that always exists.
pub const DEFAULT_PROFILE: &str = "Default";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub general: General,
    pub thumbnails: Thumbnails,
    pub audio: Audio,
    pub characters: Vec<Character>,
    pub groups: Vec<Group>,
    pub profiles: Vec<Profile>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings::parse(DEFAULT_SETTINGS).expect("built-in default settings are valid")
    }
}

/// Written when no `anchor.toml` exists. After that, Anchor only writes the
/// file when you click Save in the settings window (keeping your comments).
pub const DEFAULT_SETTINGS: &str = r##"# Anchor settings. Edit here or in the settings window (tray menu).
# Anchor reloads this file as soon as you save it. If something is wrong,
# it keeps the previous settings and tells you what to fix (tray balloon and
# log). The settings window keeps your comments when it saves.
#
# Anchor switches and arranges EVE clients. It never sends input to a client.

schema_version = 1

[general]
restore_minimized = true           # switching to a minimized client restores it
hide_active_thumb = false          # hide the thumbnail of the client you are playing
hide_when_eve_not_focused = false  # hide all thumbnails while EVE is not in front
restore_layout_on_login = false    # move clients to their saved window positions on login
minimize_inactive = false          # minimize the other clients when switching (minimized clients stop rendering)
main_slot = false                  # move the client you switch to into the main slot (set it from a thumbnail's menu)
cycle_skip_logged_out = true       # groups without members skip clients at the login screen

[audio]
background_volume = 0              # volume % of clients not in front; 0 = muted, 100 = leave audio alone

[thumbnails]
default_size = [384, 216]          # new thumbnails, at 100% display scale
snap_grid = 8                      # snap while dragging; 0 = off
snap_distance = 12                 # snap to other thumbnails' edges; 0 = off
border_active = { color = "#3FA9F5", width = 3 }
border_inactive = { color = "#303030", width = 3 }
label = { font = "Segoe UI", size = 10, color = "#FFFFFF", anchor = "top-left" }
# label anchors: top-left, top-center, top-right, bottom-left, bottom-center, bottom-right
zoom_on_hover = 0                  # larger preview while hovering, e.g. 2; 0 = off

# Per-character hotkeys. No hotkeys are bound until you add them.
# Modifiers: Ctrl, Alt, Shift, Win. Keys: A-Z, 0-9, F1-F24, Num0-Num9, ...
#
# [[characters]]
# name = "Main Pilot"
# hotkey = "Ctrl+Alt+1"
# # Optional: where the client window goes when it is restored from minimized.
# # client_rect = { monitor = '\\.\DISPLAY1', x = 0, y = 0, w = 2560, h = 1440 }

# Cycle groups: next/prev step through the members in order, skipping
# characters that are not logged in. An empty members list means every
# logged-in client.
#
# [[groups]]
# name = "PvP"
# next = "Ctrl+Alt+F1"
# prev = "Ctrl+Alt+F2"
# members = ["Main Pilot", "Tackle Alt", "Scout Alt"]

# Profiles: switch between sets of cycle groups, each with its own
# thumbnail and client window layout (tray menu or hotkey). "Default"
# always exists. An empty groups list means every group.
#
# [[profiles]]
# name = "Mining"
# hotkey = "Ctrl+Alt+F12"
# groups = ["Mining"]
"##;

/// Every known key per section, to point a misplaced setting at its home.
const KNOWN_KEYS: &[(&str, &[&str])] = &[
    (
        "general",
        &[
            "restore_minimized",
            "hide_active_thumb",
            "hide_when_eve_not_focused",
            "restore_layout_on_login",
            "minimize_inactive",
            "main_slot",
            "cycle_skip_logged_out",
        ],
    ),
    ("audio", &["background_volume"]),
    (
        "thumbnails",
        &[
            "default_size",
            "snap_grid",
            "snap_distance",
            "border_active",
            "border_inactive",
            "label",
            "zoom_on_hover",
        ],
    ),
    ("characters", &["name", "hotkey", "client_rect"]),
    ("groups", &["name", "next", "prev", "members"]),
    ("profiles", &["name", "hotkey", "groups"]),
];

/// "unknown setting" errors for a key that exists in another section get a
/// pointer to where it belongs.
fn add_hints(e: &mut Errors) {
    for err in &mut e.0 {
        if !err.message.starts_with("unknown setting") {
            continue;
        }
        let (section, key) = match err.path.rsplit_once('.') {
            Some((s, k)) => (s.split(['.', '[']).next().unwrap_or(""), k),
            None => ("", err.path.as_str()),
        };
        let home = KNOWN_KEYS
            .iter()
            .find(|(s, keys)| *s != section && keys.contains(&key));
        if let Some((s, _)) = home {
            let header = if matches!(*s, "characters" | "groups" | "profiles") {
                format!("[[{s}]]")
            } else {
                format!("[{s}]")
            };
            err.message = format!(
                "this setting belongs under {header}, not {}",
                if section.is_empty() {
                    "at the top of the file".to_owned()
                } else {
                    format!("[{section}]")
                }
            );
        }
    }
}

fn color(o: &mut Obj<'_>, e: &mut Errors, key: &str, default: Color) -> Color {
    match o.string(e, key) {
        None => default,
        Some(s) => Color::parse(&s).unwrap_or_else(|| {
            e.push(
                o.key_path(key),
                format!("{s:?} is not a colour like \"#3FA9F5\""),
            );
            default
        }),
    }
}

fn hotkey(o: &mut Obj<'_>, e: &mut Errors, key: &str) -> Option<Hotkey> {
    let s = o.string(e, key)?;
    match s.parse::<Hotkey>() {
        Ok(h) => Some(h),
        Err(err) => {
            e.push(o.key_path(key), format!("{s:?}: {err}"));
            None
        }
    }
}

fn valid_name(e: &mut Errors, path: &str, name: &str) -> bool {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > MAX_NAME || n.chars().any(char::is_control) || n != name
    {
        e.push(path, format!("{name:?} is not a valid character name"));
        false
    } else {
        true
    }
}

fn border(o: &mut Obj<'_>, e: &mut Errors, key: &str, default: Border) -> Border {
    let Some(mut b) = o.table(e, key) else {
        return default;
    };
    let out = Border {
        color: color(&mut b, e, "color", default.color),
        width: b.int(e, "width", default.width.into(), 0..=32) as i32,
    };
    b.finish(e);
    out
}

pub(crate) fn placement(o: &mut Obj<'_>, e: &mut Errors, key: &str) -> Option<Placement> {
    let mut t = o.table(e, key)?;
    let before = e.0.len();
    let monitor = t.required_string(e, "monitor");
    let x = t.int(e, "x", 0, -100_000..=100_000) as i32;
    let y = t.int(e, "y", 0, -100_000..=100_000) as i32;
    let w = t.int(e, "w", 0, 32..=16_384) as i32;
    let h = t.int(e, "h", 0, 32..=16_384) as i32;
    for k in ["w", "h"] {
        if !matches!(t.peek(k), Some(Value::Integer(_))) {
            e.push(t.key_path(k), "is required");
        }
    }
    t.finish(e);
    (e.0.len() == before).then(|| Placement {
        monitor: monitor.unwrap_or_default(),
        x,
        y,
        w,
        h,
    })
}

/// Upgrade older schema versions in place. Version 1 is the first, so this
/// only checks the number today; future versions add steps here.
fn migrate(root: &mut Table, e: &mut Errors) {
    match root.get("schema_version") {
        None => {
            root.insert("schema_version".into(), Value::Integer(SCHEMA_VERSION));
        }
        Some(Value::Integer(v)) if *v == SCHEMA_VERSION => {}
        Some(Value::Integer(v)) if *v > SCHEMA_VERSION => e.push(
            "schema_version",
            format!(
                "{v} is from a newer Anchor (this one understands {SCHEMA_VERSION}); update Anchor"
            ),
        ),
        Some(_) => e.push(
            "schema_version",
            "is not a valid schema version (expected 1)",
        ),
    }
}

impl Settings {
    /// Parse and validate. On error, returns every problem found.
    pub fn parse(text: &str) -> Result<Settings, Errors> {
        let mut e = Errors::default();
        let mut root: Table = match parse(text) {
            Ok(t) => t,
            Err(err) => {
                e.push("", format!("not valid TOML: {err}"));
                return Err(e);
            }
        };
        migrate(&mut root, &mut e);
        if !e.is_empty() {
            return Err(e);
        }
        let mut r = Obj::new(&root, "");
        r.int(
            &mut e,
            "schema_version",
            SCHEMA_VERSION,
            SCHEMA_VERSION..=SCHEMA_VERSION,
        );

        let general = {
            let mut g = r.table(&mut e, "general");
            let mut get = |key, default| match g.as_mut() {
                Some(g) => g.bool(&mut e, key, default),
                None => default,
            };
            let out = General {
                restore_minimized: get("restore_minimized", true),
                hide_active_thumb: get("hide_active_thumb", false),
                hide_when_eve_not_focused: get("hide_when_eve_not_focused", false),
                restore_layout_on_login: get("restore_layout_on_login", false),
                minimize_inactive: get("minimize_inactive", false),
                main_slot: get("main_slot", false),
                cycle_skip_logged_out: get("cycle_skip_logged_out", true),
            };
            if let Some(g) = g {
                g.finish(&mut e);
            }
            out
        };

        let audio = match r.table(&mut e, "audio") {
            None => Audio {
                background_volume: 0,
            },
            Some(mut a) => {
                let v = a.int(&mut e, "background_volume", 0, 0..=100) as u8;
                a.finish(&mut e);
                Audio {
                    background_volume: v,
                }
            }
        };

        let thumbnails = {
            let defaults = Thumbnails {
                default_size: (384, 216),
                snap_grid: 8,
                snap_distance: 12,
                border_active: Border {
                    color: Color(0x3F, 0xA9, 0xF5),
                    width: 3,
                },
                border_inactive: Border {
                    color: Color(0x30, 0x30, 0x30),
                    width: 3,
                },
                label: Label {
                    font: "Segoe UI".into(),
                    size: 10,
                    color: Color(0xFF, 0xFF, 0xFF),
                    anchor: LabelAnchor::TopLeft,
                },
                zoom_on_hover: 0.0,
            };
            match r.table(&mut e, "thumbnails") {
                None => defaults,
                Some(mut t) => {
                    let default_size = match t.array(&mut e, "default_size") {
                        None => defaults.default_size,
                        Some(a) => match a.as_slice() {
                            [Value::Integer(w), Value::Integer(h)]
                                if (64..=4096).contains(w) && (36..=4096).contains(h) =>
                            {
                                (*w as i32, *h as i32)
                            }
                            _ => {
                                e.push(
                                    "thumbnails.default_size",
                                    "expected [width, height], width 64-4096, height 36-4096",
                                );
                                defaults.default_size
                            }
                        },
                    };
                    let snap_grid = t.int(&mut e, "snap_grid", 8, 0..=256) as i32;
                    let snap_distance = t.int(&mut e, "snap_distance", 12, 0..=256) as i32;
                    let mut zoom_on_hover = t.number(&mut e, "zoom_on_hover", 0.0, 0.0..=4.0);
                    if zoom_on_hover > 0.0 && zoom_on_hover < 1.25 {
                        e.push(
                            "thumbnails.zoom_on_hover",
                            "use 0 (off) or a scale from 1.25 to 4",
                        );
                        zoom_on_hover = 0.0;
                    }
                    let border_active =
                        border(&mut t, &mut e, "border_active", defaults.border_active);
                    let border_inactive =
                        border(&mut t, &mut e, "border_inactive", defaults.border_inactive);
                    let label = match t.table(&mut e, "label") {
                        None => defaults.label.clone(),
                        Some(mut l) => {
                            let font = l
                                .string(&mut e, "font")
                                .unwrap_or(defaults.label.font.clone());
                            if font.is_empty() || font.chars().count() > 31 {
                                e.push(
                                    "thumbnails.label.font",
                                    "font name must be 1-31 characters",
                                );
                            }
                            let size = l.int(&mut e, "size", 10, 6..=72) as i32;
                            let color = color(&mut l, &mut e, "color", defaults.label.color);
                            let anchor = match l.string(&mut e, "anchor") {
                                None => defaults.label.anchor,
                                Some(s) => LabelAnchor::parse(&s).unwrap_or_else(|| {
                                    e.push(
                                        "thumbnails.label.anchor",
                                        format!("{s:?}: use top-left, top-center, top-right, bottom-left, bottom-center or bottom-right"),
                                    );
                                    defaults.label.anchor
                                }),
                            };
                            l.finish(&mut e);
                            Label {
                                font,
                                size,
                                color,
                                anchor,
                            }
                        }
                    };
                    t.finish(&mut e);
                    Thumbnails {
                        default_size,
                        snap_grid,
                        snap_distance,
                        border_active,
                        border_inactive,
                        label,
                        zoom_on_hover,
                    }
                }
            }
        };

        let mut characters: Vec<Character> = Vec::new();
        if let Some(items) = r.array(&mut e, "characters") {
            for mut c in tables(&mut e, "characters", items) {
                let path = c.key_path("name");
                let name = c.required_string(&mut e, "name");
                let hotkey = hotkey(&mut c, &mut e, "hotkey");
                let client_rect = placement(&mut c, &mut e, "client_rect");
                c.finish(&mut e);
                if let Some(name) = name
                    && valid_name(&mut e, &path, &name)
                {
                    if characters
                        .iter()
                        .any(|x| x.name.eq_ignore_ascii_case(&name))
                    {
                        e.push(path, format!("{name:?} is listed twice"));
                    } else {
                        characters.push(Character {
                            name,
                            hotkey,
                            client_rect,
                        });
                    }
                }
            }
        }

        let mut groups: Vec<Group> = Vec::new();
        if let Some(items) = r.array(&mut e, "groups") {
            for mut g in tables(&mut e, "groups", items) {
                let path = g.key_path("name");
                let name = g.required_string(&mut e, "name");
                let next = hotkey(&mut g, &mut e, "next");
                let prev = hotkey(&mut g, &mut e, "prev");
                let members_path = g.key_path("members");
                let members = g
                    .array(&mut e, "members")
                    .map(|a| strings(&mut e, &members_path, a))
                    .unwrap_or_default();
                g.finish(&mut e);
                for (i, m) in members.iter().enumerate() {
                    valid_name(&mut e, &format!("{members_path}[{i}]"), m);
                    if members[..i].iter().any(|x| x.eq_ignore_ascii_case(m)) {
                        e.push(
                            format!("{members_path}[{i}]"),
                            format!("{m:?} is listed twice"),
                        );
                    }
                }
                if let Some(name) = name {
                    if name.trim().is_empty() {
                        e.push(path, "group name must not be empty");
                    } else if groups.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
                        e.push(path, format!("group {name:?} is listed twice"));
                    } else {
                        groups.push(Group {
                            name,
                            next,
                            prev,
                            members,
                        });
                    }
                }
            }
        }
        let mut profiles: Vec<Profile> = Vec::new();
        if let Some(items) = r.array(&mut e, "profiles") {
            for mut p in tables(&mut e, "profiles", items) {
                let path = p.key_path("name");
                let name = p.required_string(&mut e, "name");
                let hotkey = hotkey(&mut p, &mut e, "hotkey");
                let groups_path = p.key_path("groups");
                let pgroups = p
                    .array(&mut e, "groups")
                    .map(|a| strings(&mut e, &groups_path, a))
                    .unwrap_or_default();
                p.finish(&mut e);
                for (i, g) in pgroups.iter().enumerate() {
                    if !groups.iter().any(|x| x.name.eq_ignore_ascii_case(g)) {
                        e.push(
                            format!("{groups_path}[{i}]"),
                            format!("there is no group called {g:?}"),
                        );
                    }
                }
                let Some(name) = name else { continue };
                if name.trim().is_empty() || name.trim() != name || name.chars().count() > MAX_NAME
                {
                    e.push(path, format!("{name:?} is not a valid profile name"));
                } else if name.eq_ignore_ascii_case(DEFAULT_PROFILE) {
                    e.push(path, "\"Default\" always exists; pick another name");
                } else if profiles.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
                    e.push(path, format!("profile {name:?} is listed twice"));
                } else {
                    profiles.push(Profile {
                        name,
                        hotkey,
                        groups: pgroups,
                    });
                }
            }
        }
        r.finish(&mut e);

        // The same combination cannot do two things.
        let mut seen: HashMap<Hotkey, String> = HashMap::new();
        let mut claim = |hk: Option<Hotkey>, who: String, e: &mut Errors| {
            if let Some(hk) = hk {
                if let Some(first) = seen.get(&hk) {
                    e.push(who, format!("{hk} is already used by {first}"));
                } else {
                    seen.insert(hk, who);
                }
            }
        };
        for (i, c) in characters.iter().enumerate() {
            claim(c.hotkey, format!("characters[{i}].hotkey"), &mut e);
        }
        for (i, g) in groups.iter().enumerate() {
            claim(g.next, format!("groups[{i}].next"), &mut e);
            claim(g.prev, format!("groups[{i}].prev"), &mut e);
        }
        for (i, p) in profiles.iter().enumerate() {
            claim(p.hotkey, format!("profiles[{i}].hotkey"), &mut e);
        }

        if e.is_empty() {
            Ok(Settings {
                general,
                thumbnails,
                audio,
                characters,
                groups,
                profiles,
            })
        } else {
            add_hints(&mut e);
            Err(e)
        }
    }

    pub fn profile(&self, name: &str) -> Option<&Profile> {
        self.profiles
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// Is group `name` active in profile `profile` (None = Default)?
    pub fn group_active(&self, profile: Option<&str>, group: &str) -> bool {
        match profile.and_then(|p| self.profile(p)) {
            None => true,
            Some(p) => {
                p.groups.is_empty() || p.groups.iter().any(|g| g.eq_ignore_ascii_case(group))
            }
        }
    }

    pub fn character(&self, name: &str) -> Option<&Character> {
        self.characters
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_template_parses_to_defaults() {
        let s = Settings::parse(DEFAULT_SETTINGS).unwrap();
        assert!(s.general.restore_minimized);
        assert!(!s.general.hide_active_thumb);
        assert!(!s.general.hide_when_eve_not_focused);
        assert_eq!(s.thumbnails.default_size, (384, 216));
        assert_eq!(s.thumbnails.border_active.color, Color(0x3F, 0xA9, 0xF5));
        assert!(s.characters.is_empty() && s.groups.is_empty());
        // An empty file is also valid and means defaults.
        assert_eq!(Settings::parse("").unwrap(), s);
    }

    #[test]
    fn full_example() {
        let s = Settings::parse(
            r##"
schema_version = 1
[general]
hide_active_thumb = true
hide_when_eve_not_focused = true
[thumbnails]
label = { anchor = "bottom-right", color = "#00ff00" }
[[characters]]
name = "Main Pilot"
hotkey = "Ctrl+Alt+1"
client_rect = { monitor = '\\.\DISPLAY1', x = 0, y = 0, w = 2560, h = 1440 }
[[characters]]
name = "Scout Alt"
[[groups]]
name = "PvP"
next = "F13"
prev = "Shift+F13"
members = ["Main Pilot", "Scout Alt"]
"##,
        )
        .unwrap();
        assert!(s.general.hide_active_thumb && s.general.hide_when_eve_not_focused);
        assert_eq!(s.thumbnails.label.anchor, LabelAnchor::BottomRight);
        assert_eq!(s.thumbnails.label.color, Color(0, 0xFF, 0));
        assert_eq!(s.characters.len(), 2);
        assert_eq!(s.characters[0].hotkey.unwrap().to_string(), "Ctrl+Alt+1");
        assert_eq!(
            s.characters[0].client_rect.as_ref().unwrap().monitor,
            r"\\.\DISPLAY1"
        );
        assert_eq!(s.character("scout alt").unwrap().name, "Scout Alt");
        assert_eq!(s.groups[0].members.len(), 2);
    }

    fn errors(text: &str) -> String {
        Settings::parse(text).unwrap_err().to_string()
    }

    #[test]
    fn reports_typos_types_and_ranges_with_paths() {
        let e = errors(
            r#"
[general]
hide_activ_thumb = true
restore_minimized = "yes"
[thumbnails]
snap_grid = 9999
border_active = { color = "blue" }
"#,
        );
        assert!(
            e.contains("general.hide_activ_thumb: unknown setting"),
            "{e}"
        );
        assert!(
            e.contains("general.restore_minimized: expected true/false"),
            "{e}"
        );
        assert!(
            e.contains("thumbnails.snap_grid: 9999 is out of range"),
            "{e}"
        );
        assert!(e.contains("thumbnails.border_active.color"), "{e}");
    }

    #[test]
    fn rejects_bad_hotkeys_and_duplicates() {
        let e = errors(
            r#"
[[characters]]
name = "A"
hotkey = "Ctrl+Alt+1"
[[characters]]
name = "a"
[[characters]]
name = "B"
hotkey = "Q"
[[groups]]
name = "G"
next = "Ctrl+Alt+1"
"#,
        );
        assert!(
            e.contains(r#"characters[1].name: "a" is listed twice"#),
            "{e}"
        );
        assert!(e.contains("characters[2].hotkey"), "{e}");
        assert!(
            e.contains("groups[0].next: Ctrl+Alt+1 is already used by characters[0].hotkey"),
            "{e}"
        );
    }

    #[test]
    fn schema_versions() {
        assert!(errors("schema_version = 2").contains("newer Anchor"));
        assert!(errors("schema_version = \"x\"").contains("not a valid schema version"));
        assert!(Settings::parse("schema_version = 1").is_ok());
    }

    #[test]
    fn syntax_errors_are_reported() {
        assert!(errors("[general\n").contains("not valid TOML"));
    }

    #[test]
    fn misplaced_settings_point_to_their_section() {
        let e = errors("[thumbnails]\nhide_active_thumb = true\n");
        assert!(
            e.contains("thumbnails.hide_active_thumb: this setting belongs under [general], not [thumbnails]"),
            "{e}"
        );
        let e = errors("snap_grid = 4\n");
        assert!(
            e.contains("belongs under [thumbnails], not at the top"),
            "{e}"
        );
        // A real typo keeps the typo message.
        assert!(errors("[general]\nhide_activ_thumb = true\n").contains("unknown setting (typo?)"));
    }

    #[test]
    fn profiles_and_zoom() {
        let s = Settings::parse(
            r#"
[thumbnails]
zoom_on_hover = 2.5
[[groups]]
name = "Mining"
[[profiles]]
name = "Mine"
hotkey = "Ctrl+Alt+M"
groups = ["mining"]
"#,
        )
        .unwrap();
        assert_eq!(s.thumbnails.zoom_on_hover, 2.5);
        assert_eq!(s.profiles[0].name, "Mine");
        assert!(s.group_active(Some("mine"), "Mining"));
        assert!(s.group_active(None, "Anything"));
        let e = errors(
            "[thumbnails]\nzoom_on_hover = 1.1\n[[profiles]]\nname = \"Default\"\n[[profiles]]\nname = \"X\"\ngroups = [\"Nope\"]\n",
        );
        assert!(e.contains("zoom_on_hover: use 0 (off)"), "{e}");
        assert!(
            e.contains("profiles[0].name: \"Default\" always exists"),
            "{e}"
        );
        assert!(
            e.contains("profiles[1].groups[0]: there is no group called \"Nope\""),
            "{e}"
        );
    }

    #[test]
    fn m3_options() {
        let d = Settings::default();
        assert_eq!(d.audio.background_volume, 0);
        assert!(d.general.cycle_skip_logged_out);
        assert!(!d.general.minimize_inactive && !d.general.main_slot);
        // Files from M2 (no [audio], no new keys) still parse to the defaults.
        let old = Settings::parse("[general]\nrestore_minimized = true\n").unwrap();
        assert_eq!(old.audio, d.audio);
        let s = Settings::parse(
            "[general]\nminimize_inactive = true\nmain_slot = true\n[audio]\nbackground_volume = 25\n",
        )
        .unwrap();
        assert!(s.general.minimize_inactive && s.general.main_slot);
        assert_eq!(s.audio.background_volume, 25);
        assert!(errors("[audio]\nbackground_volume = 101\n").contains("out of range"));
        assert!(errors("[general]\nbackground_volume = 5\n").contains("belongs under [audio]"));
    }

    #[test]
    fn client_rect_needs_size() {
        let e =
            errors("[[characters]]\nname = \"A\"\nclient_rect = { monitor = 'X', x = 0, y = 0 }\n");
        assert!(
            e.contains("characters[0].client_rect.w: is required"),
            "{e}"
        );
    }
}
