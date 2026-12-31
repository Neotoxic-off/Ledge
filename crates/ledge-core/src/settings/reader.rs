//! Tolerant reading of a JSON object: what is invalid keeps its default and leaves a warning.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde_json::{Map, Value};

use crate::text::{CharLimit, sanitize};

const MAX_FIELD: CharLimit = CharLimit(80);
const MAX_MESSAGE: CharLimit = CharLimit(200);
const BYTE_ORDER_MARK: char = '\u{feff}';

/// A part of the settings file that was not used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// Such as `edge` or `shortcuts.mail`; empty for the whole file.
    pub field: String,
    pub message: String,
}

/// Takes the fields out of an object one by one; what is left at the end is unknown.
pub(super) struct Reader {
    /// Where the object is in the file, such as `look.`.
    prefix: String,
    fields: Map<String, Value>,
    warnings: Vec<Warning>,
}

impl Reader {
    pub(super) fn new(text: &str) -> Self {
        let mut reader = Self {
            prefix: String::new(),
            fields: Map::new(),
            warnings: Vec::new(),
        };
        match serde_json::from_str(text.trim_start_matches(BYTE_ORDER_MARK)) {
            Ok(Value::Object(fields)) => reader.fields = fields,
            Ok(_) => reader.warn("", "the file does not hold settings"),
            Err(error) => reader.warn("", &error.to_string()),
        }
        reader
    }

    pub(super) fn warn(&mut self, field: &str, message: &str) {
        self.warnings.push(Warning {
            field: sanitize(&format!("{}{field}", self.prefix), MAX_FIELD),
            message: sanitize(message, MAX_MESSAGE),
        });
    }

    fn parse<T: DeserializeOwned>(&mut self, field: &str, value: Value) -> Option<T> {
        match serde_json::from_value(value) {
            Ok(parsed) => Some(parsed),
            Err(error) => {
                self.warn(field, &error.to_string());
                None
            }
        }
    }

    fn take<T: DeserializeOwned>(&mut self, field: &str) -> Option<T> {
        let value = self.fields.remove(field)?;
        self.parse(field, value)
    }

    pub(super) fn value<T: DeserializeOwned>(&mut self, field: &str, target: &mut T) {
        if let Some(value) = self.take(field) {
            *target = value;
        }
    }

    /// Keeps the valid items of a list, once each.
    pub(super) fn list<T: DeserializeOwned + PartialEq>(
        &mut self,
        field: &str,
        target: &mut Vec<T>,
    ) {
        let Some(values) = self.take::<Vec<Value>>(field) else {
            return;
        };
        target.clear();
        for (index, value) in values.into_iter().enumerate() {
            let name = format!("{field}[{index}]");
            match self.parse(&name, value) {
                Some(item) if target.contains(&item) => self.warn(&name, "listed twice"),
                Some(item) => target.push(item),
                None => {}
            }
        }
    }

    /// Adds the valid entries of an object to `target`.
    pub(super) fn map<K, V>(&mut self, field: &str, target: &mut BTreeMap<K, V>)
    where
        K: DeserializeOwned + Ord,
        V: DeserializeOwned,
    {
        let Some(values) = self.take::<Map<String, Value>>(field) else {
            return;
        };
        for (key, value) in values {
            let name = format!("{field}.{key}");
            if let Some(known_key) = self.parse(&name, Value::String(key))
                && let Some(valid_value) = self.parse(&name, value)
            {
                target.insert(known_key, valid_value);
            }
        }
    }

    /// Reads a nested object with the same tolerance.
    pub(super) fn section(&mut self, field: &str, read: impl FnOnce(&mut Self)) {
        let Some(fields) = self.take(field) else {
            return;
        };
        let mut nested = Self {
            prefix: format!("{}{field}.", self.prefix),
            fields,
            warnings: Vec::new(),
        };
        read(&mut nested);
        self.warnings.append(&mut nested.finish());
    }

    /// Reports the fields that nobody asked for.
    pub(super) fn finish(mut self) -> Vec<Warning> {
        for name in std::mem::take(&mut self.fields).keys() {
            self.warn(name, "unknown setting");
        }
        self.warnings
    }
}
