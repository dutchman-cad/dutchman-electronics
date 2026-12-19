//! The JSON Schema (Draft 2020-12) generated from the public document types.

use dutchman_board_model::{Document, FORMAT_VERSION, SCHEMA_ID};
use serde_json::Value;

/// The schema of the supported version, with its stable identifier. Core fields are closed
/// (`additionalProperties: false`). The schema checks shape only; references, geometry, and
/// numeric ranges are semantic validation's job.
pub fn schema() -> Value {
    let generated = schemars::generate::SchemaSettings::draft2020_12()
        .into_generator()
        .into_root_schema_for::<Document>();
    let mut value = serde_json::to_value(&generated).unwrap_or(Value::Null);
    if let Value::Object(map) = &mut value {
        map.insert("$id".into(), Value::String(SCHEMA_ID.to_string()));
        map.insert(
            "title".into(),
            Value::String(format!("name.pcb document, version {FORMAT_VERSION}")),
        );
    }
    value
}
