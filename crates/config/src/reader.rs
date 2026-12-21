//! Strict, path-aware reading of TOML: every key is checked for type and
//! range, unknown keys (usually typos) are reported, and errors are collected
//! rather than stopping at the first one.
//!
//! The file is parsed with `toml_edit`, then turned into the small plain
//! tree below, so regular and inline tables (and `[[x]]` vs `x = [{..}]`)
//! read the same way.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use crate::Errors;

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Value {
    String(String),
    Integer(i64),
    Float(f64),
    Boolean(bool),
    Datetime,
    Array(Vec<Value>),
    Table(Table),
}

pub(crate) type Table = BTreeMap<String, Value>;

fn from_value(v: &toml_edit::Value) -> Value {
    use toml_edit::Value as V;
    match v {
        V::String(s) => Value::String(s.value().clone()),
        V::Integer(i) => Value::Integer(*i.value()),
        V::Float(f) => Value::Float(*f.value()),
        V::Boolean(b) => Value::Boolean(*b.value()),
        V::Datetime(_) => Value::Datetime,
        V::Array(a) => Value::Array(a.iter().map(from_value).collect()),
        V::InlineTable(t) => Value::Table(
            t.iter()
                .map(|(k, v)| (k.to_owned(), from_value(v)))
                .collect(),
        ),
    }
}

fn from_table(t: &toml_edit::Table) -> Table {
    t.iter()
        .filter_map(|(k, item)| from_item(item).map(|v| (k.to_owned(), v)))
        .collect()
}

fn from_item(item: &toml_edit::Item) -> Option<Value> {
    use toml_edit::Item;
    match item {
        Item::None => None,
        Item::Value(v) => Some(from_value(v)),
        Item::Table(t) => Some(Value::Table(from_table(t))),
        Item::ArrayOfTables(a) => Some(Value::Array(
            a.iter().map(|t| Value::Table(from_table(t))).collect(),
        )),
    }
}

/// Parse TOML text into a plain tree. The error includes line and column.
pub(crate) fn parse(text: &str) -> Result<Table, String> {
    let doc: toml_edit::DocumentMut = text
        .parse()
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    Ok(from_table(doc.as_table()))
}

pub(crate) struct Obj<'a> {
    table: &'a Table,
    path: String,
    used: Vec<String>,
}

fn type_name(v: &Value) -> &'static str {
    match v {
        Value::String(_) => "text",
        Value::Integer(_) => "a whole number",
        Value::Float(_) => "a decimal number",
        Value::Boolean(_) => "true/false",
        Value::Datetime => "a date",
        Value::Array(_) => "a list",
        Value::Table(_) => "a table",
    }
}

impl<'a> Obj<'a> {
    pub(crate) fn new(table: &'a Table, path: impl Into<String>) -> Self {
        Obj {
            table,
            path: path.into(),
            used: Vec::new(),
        }
    }

    pub(crate) fn key_path(&self, key: &str) -> String {
        if self.path.is_empty() {
            key.to_owned()
        } else {
            format!("{}.{key}", self.path)
        }
    }

    /// All keys of this table (for tables keyed by user data, like names).
    pub(crate) fn keys(&self) -> Vec<String> {
        self.table.keys().cloned().collect()
    }

    /// Look at a value without marking the key as read.
    pub(crate) fn peek(&self, key: &str) -> Option<&'a Value> {
        self.table.get(key)
    }

    fn get(&mut self, key: &str) -> Option<&'a Value> {
        self.used.push(key.to_owned());
        self.table.get(key)
    }

    fn wrong_type(&self, e: &mut Errors, key: &str, want: &str, got: &Value) {
        e.push(
            self.key_path(key),
            format!("expected {want}, found {}", type_name(got)),
        );
    }

    pub(crate) fn bool(&mut self, e: &mut Errors, key: &str, default: bool) -> bool {
        match self.get(key) {
            None => default,
            Some(Value::Boolean(b)) => *b,
            Some(v) => {
                self.wrong_type(e, key, "true/false", v);
                default
            }
        }
    }

    pub(crate) fn int(
        &mut self,
        e: &mut Errors,
        key: &str,
        default: i64,
        range: RangeInclusive<i64>,
    ) -> i64 {
        match self.get(key) {
            None => default,
            Some(Value::Integer(i)) if range.contains(i) => *i,
            Some(Value::Integer(i)) => {
                e.push(
                    self.key_path(key),
                    format!("{i} is out of range ({} to {})", range.start(), range.end()),
                );
                default
            }
            Some(v) => {
                self.wrong_type(e, key, "a whole number", v);
                default
            }
        }
    }

    /// A number that may be written as `2` or `2.5`.
    pub(crate) fn number(
        &mut self,
        e: &mut Errors,
        key: &str,
        default: f64,
        range: RangeInclusive<f64>,
    ) -> f64 {
        let v = match self.get(key) {
            None => return default,
            Some(Value::Integer(i)) => *i as f64,
            Some(Value::Float(f)) => *f,
            Some(v) => {
                self.wrong_type(e, key, "a number", v);
                return default;
            }
        };
        if range.contains(&v) {
            v
        } else {
            e.push(
                self.key_path(key),
                format!("{v} is out of range ({} to {})", range.start(), range.end()),
            );
            default
        }
    }

    /// Optional string; `None` if missing or of the wrong type (reported).
    pub(crate) fn string(&mut self, e: &mut Errors, key: &str) -> Option<String> {
        match self.get(key) {
            None => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(v) => {
                self.wrong_type(e, key, "text", v);
                None
            }
        }
    }

    pub(crate) fn required_string(&mut self, e: &mut Errors, key: &str) -> Option<String> {
        let had = self.table.contains_key(key);
        let s = self.string(e, key);
        if !had {
            e.push(self.key_path(key), "is required");
        }
        s
    }

    pub(crate) fn table(&mut self, e: &mut Errors, key: &str) -> Option<Obj<'a>> {
        let path = self.key_path(key);
        match self.get(key) {
            None => None,
            Some(Value::Table(t)) => Some(Obj::new(t, path)),
            Some(v) => {
                self.wrong_type(e, key, "a table", v);
                None
            }
        }
    }

    pub(crate) fn array(&mut self, e: &mut Errors, key: &str) -> Option<&'a Vec<Value>> {
        match self.get(key) {
            None => None,
            Some(Value::Array(a)) => Some(a),
            Some(v) => {
                self.wrong_type(e, key, "a list", v);
                None
            }
        }
    }

    /// Report keys that were never read: almost always typos.
    pub(crate) fn finish(self, e: &mut Errors) {
        for k in self.table.keys() {
            if !self.used.iter().any(|u| u == k) {
                e.push(self.key_path(k), "unknown setting (typo?)");
            }
        }
    }
}

/// Read a list of tables (`[[characters]]`) as `Obj`s with indexed paths.
pub(crate) fn tables<'a>(e: &mut Errors, path: &str, items: &'a [Value]) -> Vec<Obj<'a>> {
    let mut out = Vec::new();
    for (i, v) in items.iter().enumerate() {
        let p = format!("{path}[{i}]");
        match v {
            Value::Table(t) => out.push(Obj::new(t, p)),
            other => e.push(p, format!("expected a table, found {}", type_name(other))),
        }
    }
    out
}

/// Read a list of strings.
pub(crate) fn strings(e: &mut Errors, path: &str, items: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    for (i, v) in items.iter().enumerate() {
        match v {
            Value::String(s) => out.push(s.clone()),
            other => e.push(
                format!("{path}[{i}]"),
                format!("expected text, found {}", type_name(other)),
            ),
        }
    }
    out
}
