//! `layout.toml`: positions Anchor remembers for you. Written by Anchor.
//!
//! ```toml
//! schema_version = 2
//! active_profile = "Mining"        # absent = Default
//!
//! [thumbs.'Main Pilot']            # Default profile: thumbnail positions (F7)
//! [clients.'Main Pilot']           # Default profile: client window rects (F11)
//! [main_slot]                      # Default profile: main-slot rect (F19)
//! [profiles.Mining.thumbs.'Main Pilot']
//! [profiles.Mining.clients.'Main Pilot']
//! ```
//!
//! Version 1 files (thumbs only) are read as the Default profile.

use std::collections::BTreeMap;

use anchor_core::place::Placement;

use crate::Errors;
use crate::reader::{Obj, Table, parse};
use crate::settings::{DEFAULT_PROFILE, placement};

const LAYOUT_VERSION: i64 = 2;

/// Saved positions for one profile, keyed by character name.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ProfileLayout {
    /// Thumbnail placement (F7).
    pub thumbs: BTreeMap<String, Placement>,
    /// Client window placement (F11).
    pub clients: BTreeMap<String, Placement>,
    /// Where the active client goes in main-slot mode (F19).
    pub main_slot: Option<Placement>,
}

impl ProfileLayout {
    pub fn is_empty(&self) -> bool {
        self.thumbs.is_empty() && self.clients.is_empty() && self.main_slot.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Layout {
    /// The Default profile.
    pub default: ProfileLayout,
    /// Other profiles by name.
    pub profiles: BTreeMap<String, ProfileLayout>,
    /// `None` = Default.
    pub active_profile: Option<String>,
}

fn read_map(o: &mut Obj<'_>, e: &mut Errors, key: &str, out: &mut BTreeMap<String, Placement>) {
    if let Some(mut t) = o.table(e, key) {
        // Character names are the keys, so read them dynamically.
        for name in t.keys() {
            if let Some(p) = placement(&mut t, e, &name) {
                out.insert(name, p);
            }
        }
        t.finish(e);
    }
}

fn read_profile(o: &mut Obj<'_>, e: &mut Errors) -> ProfileLayout {
    let mut p = ProfileLayout::default();
    read_map(o, e, "thumbs", &mut p.thumbs);
    read_map(o, e, "clients", &mut p.clients);
    p.main_slot = placement(o, e, "main_slot");
    p
}

impl Layout {
    pub fn parse(text: &str) -> Result<Layout, Errors> {
        let mut e = Errors::default();
        let root: Table = match parse(text) {
            Ok(t) => t,
            Err(err) => {
                e.push("", format!("not valid TOML: {err}"));
                return Err(e);
            }
        };
        let mut r = Obj::new(&root, "");
        r.int(&mut e, "schema_version", LAYOUT_VERSION, 1..=LAYOUT_VERSION);
        let active_profile = r
            .string(&mut e, "active_profile")
            .filter(|p| !p.eq_ignore_ascii_case(DEFAULT_PROFILE));
        let default = read_profile(&mut r, &mut e);
        let mut profiles = BTreeMap::new();
        if let Some(mut t) = r.table(&mut e, "profiles") {
            for name in t.keys() {
                if let Some(mut p) = t.table(&mut e, &name) {
                    let layout = read_profile(&mut p, &mut e);
                    p.finish(&mut e);
                    profiles.insert(name, layout);
                }
            }
            t.finish(&mut e);
        }
        r.finish(&mut e);
        if e.is_empty() {
            Ok(Layout {
                default,
                profiles,
                active_profile,
            })
        } else {
            Err(e)
        }
    }

    /// Layout of `profile` (None = Default), if anything is saved for it.
    pub fn get(&self, profile: Option<&str>) -> Option<&ProfileLayout> {
        match profile {
            None => Some(&self.default),
            Some(p) => self
                .profiles
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(p))
                .map(|(_, v)| v),
        }
    }

    /// Layout of `profile`, created if missing.
    pub fn get_mut(&mut self, profile: Option<&str>) -> &mut ProfileLayout {
        match profile {
            None => &mut self.default,
            Some(p) => {
                let key = self
                    .profiles
                    .keys()
                    .find(|k| k.eq_ignore_ascii_case(p))
                    .cloned()
                    .unwrap_or_else(|| p.to_owned());
                self.profiles.entry(key).or_default()
            }
        }
    }

    /// Thumbnail position for `name` in `profile`, falling back to the
    /// Default profile's.
    pub fn thumb(&self, profile: Option<&str>, name: &str) -> Option<&Placement> {
        self.get(profile)
            .and_then(|l| l.thumbs.get(name))
            .or_else(|| self.default.thumbs.get(name))
    }

    /// Main-slot rect of `profile`, falling back to the Default profile's.
    pub fn main_slot(&self, profile: Option<&str>) -> Option<&Placement> {
        self.get(profile)
            .and_then(|l| l.main_slot.as_ref())
            .or(self.default.main_slot.as_ref())
    }

    pub fn to_toml(&self) -> String {
        use toml_edit::{DocumentMut, Item, Table as TTable, value};
        fn rect(p: &Placement) -> Item {
            let mut t = TTable::new();
            t.insert("monitor", value(p.monitor.clone()));
            for (k, v) in [("x", p.x), ("y", p.y), ("w", p.w), ("h", p.h)] {
                t.insert(k, value(i64::from(v)));
            }
            Item::Table(t)
        }
        fn map(m: &BTreeMap<String, Placement>) -> Item {
            let mut out = TTable::new();
            out.set_implicit(true);
            for (name, p) in m {
                out.insert(name, rect(p));
            }
            Item::Table(out)
        }
        fn profile(t: &mut TTable, p: &ProfileLayout) {
            if !p.thumbs.is_empty() {
                t.insert("thumbs", map(&p.thumbs));
            }
            if !p.clients.is_empty() {
                t.insert("clients", map(&p.clients));
            }
            if let Some(m) = &p.main_slot {
                t.insert("main_slot", rect(m));
            }
        }
        let mut doc = DocumentMut::new();
        doc.insert("schema_version", value(LAYOUT_VERSION));
        if let Some(a) = &self.active_profile {
            doc.insert("active_profile", value(a.clone()));
        }
        profile(doc.as_table_mut(), &self.default);
        let mut profiles = TTable::new();
        profiles.set_implicit(true);
        for (name, p) in self.profiles.iter().filter(|(_, p)| !p.is_empty()) {
            let mut t = TTable::new();
            t.set_implicit(true);
            profile(&mut t, p);
            profiles.insert(name, Item::Table(t));
        }
        if !profiles.is_empty() {
            doc.insert("profiles", Item::Table(profiles));
        }
        format!(
            "# Positions Anchor remembers: thumbnails (when you move or resize one) and\n\
             # client windows (when you save them). x/y are pixels from the top-left of\n\
             # the named monitor. Delete a section, or this file, to forget positions.\n{doc}"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(m: &str, x: i32) -> Placement {
        Placement {
            monitor: m.into(),
            x,
            y: 40,
            w: 384,
            h: 216,
        }
    }

    #[test]
    fn round_trip_including_awkward_names_and_profiles() {
        let mut l = Layout::default();
        l.default
            .thumbs
            .insert("Main Pilot".into(), p(r"\\.\DISPLAY2", 20));
        l.default
            .thumbs
            .insert("Søren \"Q\" Ålesund".into(), p(r"\\.\DISPLAY1", -100));
        l.default
            .clients
            .insert("Main Pilot".into(), p(r"\\.\DISPLAY1", 0));
        l.get_mut(Some("Mining"))
            .thumbs
            .insert("Main Pilot".into(), p(r"\\.\DISPLAY1", 5));
        l.active_profile = Some("Mining".into());
        l.default.main_slot = Some(p(r"\\.\DISPLAY1", 0));
        l.get_mut(Some("Mining")).main_slot = Some(p(r"\\.\DISPLAY2", 7));
        let text = l.to_toml();
        assert_eq!(Layout::parse(&text).unwrap(), l);
        assert_eq!(l.thumb(Some("mining"), "Main Pilot").unwrap().x, 5);
        assert_eq!(l.main_slot(Some("Mining")).unwrap().x, 7);
        assert_eq!(l.main_slot(Some("Other")).unwrap().x, 0);
        // Falls back to the Default profile.
        assert_eq!(
            l.thumb(Some("Mining"), "Søren \"Q\" Ålesund").unwrap().x,
            -100
        );
    }

    #[test]
    fn reads_version_1() {
        let l = Layout::parse(
            "schema_version = 1\n[thumbs.A]\nmonitor = 'X'\nx = 1\ny = 2\nw = 300\nh = 200\n",
        )
        .unwrap();
        assert_eq!(l.default.thumbs["A"].x, 1);
        assert!(l.active_profile.is_none());
    }

    #[test]
    fn empty_and_errors() {
        assert_eq!(Layout::parse("").unwrap(), Layout::default());
        let e = Layout::parse("[thumbs.A]\nmonitor = 'X'\nx = 0\ny = 0\nw = 5\nh = 100\n")
            .unwrap_err()
            .to_string();
        assert!(e.contains("thumbs.A.w"), "{e}");
    }
}
