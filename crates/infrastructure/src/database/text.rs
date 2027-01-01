//! Enums are stored under the same names the UI uses.

use serde::{Serialize, de::DeserializeOwned};

pub fn to_text(value: &impl Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(serde_json::Value::String(text)) => text,
        other => unreachable!("not a plain enum: {other:?}"),
    }
}

/// `None` for values written by a newer version.
pub fn from_text<T: DeserializeOwned>(text: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(text.to_owned())).ok()
}

pub fn json(value: &impl Serialize) -> String {
    serde_json::json!(value).to_string()
}
