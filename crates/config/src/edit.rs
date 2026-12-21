//! Writing `anchor.toml` from the settings window.
//!
//! The file is edited in place with `toml_edit`, so comments and layout the
//! user wrote survive: a value keeps its trailing comment, and keys keep
//! their position. Lists (`[[characters]]`, `[[groups]]`, `[[profiles]]`)
//! are rewritten as a whole. The caller validates the result with
//! [`crate::Settings::parse`] before saving it.

use anchor_core::place::Placement;
use toml_edit::{ArrayOfTables, DocumentMut, InlineTable, Item, Table, Value};

use crate::settings::{DEFAULT_SETTINGS, General, Settings};

/// Settings as text fields, the way the settings window holds them.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub general: General,
    pub default_size: (i64, i64),
    pub snap_grid: i64,
    pub snap_distance: i64,
    pub zoom_on_hover: f64,
    /// Percent, 0-100.
    pub background_volume: i64,
    /// (colour "#RRGGBB", width)
    pub border_active: (String, i64),
    pub border_inactive: (String, i64),
    pub label_font: String,
    pub label_size: i64,
    pub label_color: String,
    pub label_anchor: String,
    pub characters: Vec<DraftCharacter>,
    pub groups: Vec<DraftGroup>,
    pub profiles: Vec<DraftProfile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DraftCharacter {
    pub name: String,
    /// Empty = none.
    pub hotkey: String,
    /// Kept as is; edited in the file only.
    pub client_rect: Option<Placement>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DraftGroup {
    pub name: String,
    pub next: String,
    pub prev: String,
    pub members: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DraftProfile {
    pub name: String,
    pub hotkey: String,
    pub groups: Vec<String>,
}

fn hk(h: Option<anchor_core::Hotkey>) -> String {
    h.map(|h| h.to_string()).unwrap_or_default()
}

impl Draft {
    pub fn from_settings(s: &Settings) -> Draft {
        let t = &s.thumbnails;
        Draft {
            general: s.general.clone(),
            default_size: (t.default_size.0.into(), t.default_size.1.into()),
            snap_grid: t.snap_grid.into(),
            snap_distance: t.snap_distance.into(),
            zoom_on_hover: t.zoom_on_hover,
            background_volume: s.audio.background_volume.into(),
            border_active: (
                t.border_active.color.to_string(),
                t.border_active.width.into(),
            ),
            border_inactive: (
                t.border_inactive.color.to_string(),
                t.border_inactive.width.into(),
            ),
            label_font: t.label.font.clone(),
            label_size: t.label.size.into(),
            label_color: t.label.color.to_string(),
            label_anchor: t.label.anchor.as_str().to_owned(),
            characters: s
                .characters
                .iter()
                .map(|c| DraftCharacter {
                    name: c.name.clone(),
                    hotkey: hk(c.hotkey),
                    client_rect: c.client_rect.clone(),
                })
                .collect(),
            groups: s
                .groups
                .iter()
                .map(|g| DraftGroup {
                    name: g.name.clone(),
                    next: hk(g.next),
                    prev: hk(g.prev),
                    members: g.members.clone(),
                })
                .collect(),
            profiles: s
                .profiles
                .iter()
                .map(|p| DraftProfile {
                    name: p.name.clone(),
                    hotkey: hk(p.hotkey),
                    groups: p.groups.clone(),
                })
                .collect(),
        }
    }
}

/// Set `key` to `v`, keeping the key's position and the old value's
/// surrounding comment.
fn set(t: &mut Table, key: &str, v: impl Into<Value>) {
    let mut v: Value = v.into();
    match t.get_mut(key) {
        Some(item) => {
            if let Some(old) = item.as_value() {
                *v.decor_mut() = old.decor().clone();
            }
            *item = Item::Value(v);
        }
        None => {
            t.insert(key, Item::Value(v));
        }
    }
}

/// The table `key` of the document, created (or replaced, if it was not a
/// table) as needed.
fn section<'a>(doc: &'a mut DocumentMut, key: &str) -> &'a mut Table {
    if !doc.get(key).is_some_and(Item::is_table) {
        doc.insert(key, Item::Table(Table::new()));
    }
    doc[key].as_table_mut().expect("just ensured")
}

fn inline(pairs: &[(&str, Value)]) -> InlineTable {
    let mut t = InlineTable::new();
    for (k, v) in pairs {
        t.insert(*k, v.clone());
    }
    t
}

fn string_array(items: &[String]) -> toml_edit::Array {
    items.iter().map(String::as_str).collect()
}

fn placement(p: &Placement) -> InlineTable {
    inline(&[
        ("monitor", p.monitor.as_str().into()),
        ("x", i64::from(p.x).into()),
        ("y", i64::from(p.y).into()),
        ("w", i64::from(p.w).into()),
        ("h", i64::from(p.h).into()),
    ])
}

fn set_list(doc: &mut DocumentMut, key: &str, tables: Vec<Table>) {
    if tables.is_empty() {
        doc.remove(key);
        return;
    }
    let mut aot = ArrayOfTables::new();
    for t in tables {
        aot.push(t);
    }
    doc.insert(key, Item::ArrayOfTables(aot));
}

/// The new file text: `existing` (the current anchor.toml) with `d` applied.
pub fn render(existing: &str, d: &Draft) -> String {
    let mut doc: DocumentMut = existing
        .parse()
        .unwrap_or_else(|_| DEFAULT_SETTINGS.parse().expect("template is valid TOML"));
    if doc.get("schema_version").is_none() {
        doc.insert(
            "schema_version",
            toml_edit::value(crate::settings::SCHEMA_VERSION),
        );
    }

    let g = section(&mut doc, "general");
    set(g, "restore_minimized", d.general.restore_minimized);
    set(g, "hide_active_thumb", d.general.hide_active_thumb);
    set(
        g,
        "hide_when_eve_not_focused",
        d.general.hide_when_eve_not_focused,
    );
    set(
        g,
        "restore_layout_on_login",
        d.general.restore_layout_on_login,
    );
    set(g, "minimize_inactive", d.general.minimize_inactive);
    set(g, "main_slot", d.general.main_slot);
    set(g, "cycle_skip_logged_out", d.general.cycle_skip_logged_out);

    let a = section(&mut doc, "audio");
    set(a, "background_volume", d.background_volume);

    let t = section(&mut doc, "thumbnails");
    let size: toml_edit::Array = [d.default_size.0, d.default_size.1].into_iter().collect();
    set(t, "default_size", size);
    set(t, "snap_grid", d.snap_grid);
    set(t, "snap_distance", d.snap_distance);
    for (key, (color, width)) in [
        ("border_active", &d.border_active),
        ("border_inactive", &d.border_inactive),
    ] {
        set(
            t,
            key,
            inline(&[("color", color.as_str().into()), ("width", (*width).into())]),
        );
    }
    set(
        t,
        "label",
        inline(&[
            ("font", d.label_font.as_str().into()),
            ("size", d.label_size.into()),
            ("color", d.label_color.as_str().into()),
            ("anchor", d.label_anchor.as_str().into()),
        ]),
    );
    if d.zoom_on_hover == 0.0 {
        set(t, "zoom_on_hover", 0i64);
    } else {
        set(t, "zoom_on_hover", d.zoom_on_hover);
    }

    let characters = d
        .characters
        .iter()
        .map(|c| {
            let mut t = Table::new();
            t.insert("name", toml_edit::value(c.name.as_str()));
            if !c.hotkey.is_empty() {
                t.insert("hotkey", toml_edit::value(c.hotkey.as_str()));
            }
            if let Some(p) = &c.client_rect {
                t.insert("client_rect", toml_edit::value(placement(p)));
            }
            t
        })
        .collect();
    set_list(&mut doc, "characters", characters);

    let groups = d
        .groups
        .iter()
        .map(|g| {
            let mut t = Table::new();
            t.insert("name", toml_edit::value(g.name.as_str()));
            if !g.next.is_empty() {
                t.insert("next", toml_edit::value(g.next.as_str()));
            }
            if !g.prev.is_empty() {
                t.insert("prev", toml_edit::value(g.prev.as_str()));
            }
            t.insert("members", toml_edit::value(string_array(&g.members)));
            t
        })
        .collect();
    set_list(&mut doc, "groups", groups);

    let profiles = d
        .profiles
        .iter()
        .map(|p| {
            let mut t = Table::new();
            t.insert("name", toml_edit::value(p.name.as_str()));
            if !p.hotkey.is_empty() {
                t.insert("hotkey", toml_edit::value(p.hotkey.as_str()));
            }
            t.insert("groups", toml_edit::value(string_array(&p.groups)));
            t
        })
        .collect();
    set_list(&mut doc, "profiles", profiles);

    doc.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_draft_keeps_the_file_byte_for_byte() {
        let s = Settings::parse(DEFAULT_SETTINGS).unwrap();
        let out = render(DEFAULT_SETTINGS, &Draft::from_settings(&s));
        assert_eq!(out, DEFAULT_SETTINGS);
    }

    #[test]
    fn changes_round_trip_and_comments_survive() {
        let user = "# my notes\nschema_version = 1\n\n[general]\nhide_active_thumb = false  # I like this\n";
        let mut d = Draft::from_settings(&Settings::parse(user).unwrap());
        d.general.hide_active_thumb = true;
        d.general.main_slot = true;
        d.background_volume = 30;
        d.zoom_on_hover = 2.5;
        d.characters.push(DraftCharacter {
            name: "Main Pilot".into(),
            hotkey: "Ctrl+Alt+1".into(),
            client_rect: None,
        });
        d.groups.push(DraftGroup {
            name: "PvP".into(),
            next: "F13".into(),
            prev: String::new(),
            members: vec!["Main Pilot".into()],
        });
        d.profiles.push(DraftProfile {
            name: "Fleet".into(),
            hotkey: String::new(),
            groups: vec!["PvP".into()],
        });
        let out = render(user, &d);
        assert!(out.starts_with("# my notes\n"), "{out}");
        assert!(
            out.contains("hide_active_thumb = true  # I like this"),
            "{out}"
        );
        let s = Settings::parse(&out).unwrap();
        assert!(s.general.hide_active_thumb && s.general.main_slot);
        assert_eq!(s.audio.background_volume, 30);
        assert_eq!(s.thumbnails.zoom_on_hover, 2.5);
        assert_eq!(s.characters[0].hotkey.unwrap().to_string(), "Ctrl+Alt+1");
        assert_eq!(s.groups[0].members, ["Main Pilot"]);
        assert_eq!(s.profiles[0].groups, ["PvP"]);
        // Removing the lists removes them from the file.
        let mut d2 = Draft::from_settings(&s);
        d2.characters.clear();
        d2.groups.clear();
        d2.profiles.clear();
        let out2 = render(&out, &d2);
        assert!(
            !out2.contains("[[characters]]") && !out2.contains("[[groups]]"),
            "{out2}"
        );
        assert!(Settings::parse(&out2).is_ok());
    }

    #[test]
    fn broken_file_is_replaced_by_template_plus_draft() {
        let d = Draft::from_settings(&Settings::default());
        let out = render("[general\n", &d);
        assert!(Settings::parse(&out).is_ok());
    }
}
