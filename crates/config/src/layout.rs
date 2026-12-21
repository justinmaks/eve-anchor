//! `layout.toml`: thumbnail positions per character (F7). Written by Anchor.

use std::collections::BTreeMap;

use anchor_core::place::Placement;

use crate::Errors;
use crate::reader::{Obj, Table, parse};
use crate::settings::placement;

const LAYOUT_VERSION: i64 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Layout {
    /// Thumbnail placement by character name.
    pub thumbs: BTreeMap<String, Placement>,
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
        r.int(
            &mut e,
            "schema_version",
            LAYOUT_VERSION,
            LAYOUT_VERSION..=LAYOUT_VERSION,
        );
        let mut thumbs = BTreeMap::new();
        if let Some(mut t) = r.table(&mut e, "thumbs") {
            // Character names are the keys, so read them dynamically.
            for name in t.keys() {
                if let Some(p) = placement(&mut t, &mut e, &name) {
                    thumbs.insert(name, p);
                }
            }
            t.finish(&mut e);
        }
        r.finish(&mut e);
        if e.is_empty() {
            Ok(Layout { thumbs })
        } else {
            Err(e)
        }
    }

    pub fn to_toml(&self) -> String {
        use toml_edit::{DocumentMut, Item, Table as TTable, value};
        let mut thumbs = TTable::new();
        thumbs.set_implicit(true);
        for (name, p) in &self.thumbs {
            let mut t = TTable::new();
            t.insert("monitor", value(p.monitor.clone()));
            for (k, v) in [("x", p.x), ("y", p.y), ("w", p.w), ("h", p.h)] {
                t.insert(k, value(i64::from(v)));
            }
            thumbs.insert(name, Item::Table(t));
        }
        let mut doc = DocumentMut::new();
        doc.insert("schema_version", value(LAYOUT_VERSION));
        doc.insert("thumbs", Item::Table(thumbs));
        format!(
            "# Thumbnail positions, written by Anchor when you move or resize one.\n\
             # x/y are pixels from the top-left of the named monitor.\n{doc}"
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
    fn round_trip_including_awkward_names() {
        let mut l = Layout::default();
        l.thumbs.insert("Main Pilot".into(), p(r"\\.\DISPLAY2", 20));
        l.thumbs
            .insert("Søren \"Q\" Ålesund".into(), p(r"\\.\DISPLAY1", -100));
        let text = l.to_toml();
        assert_eq!(Layout::parse(&text).unwrap(), l);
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
