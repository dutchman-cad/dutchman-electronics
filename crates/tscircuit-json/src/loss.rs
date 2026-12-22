//! Specific design instructions that have no neutral-model counterpart.
use std::collections::BTreeMap;

use board_model::{Note, Severity};
use serde_json::Value;

pub(crate) fn notes(elements: &[Value]) -> Vec<Note> {
    let mut counts = BTreeMap::<String, usize>::new();
    for e in elements {
        let Some(kind) = e.get("type").and_then(Value::as_str) else {
            continue;
        };
        if (kind.starts_with("source_") || kind.starts_with("schematic_"))
            && kind != "source_component"
            && !kind.ends_with("_error")
        {
            let n = counts.entry(format!("{kind} element(s) (source or schematic data is not retained in the board model)")).or_default();
            *n = n.saturating_add(1);
            continue;
        }
        // Identifiers and lookup fields are bookkeeping. Only report known design intent.
        if let Some(fields) = e.as_object() {
            for key in fields.keys().filter(|key| {
                // A component's own mark becomes its fitted state.
                if kind == "pcb_component" && key.as_str() == "do_not_place" {
                    return false;
                }
                key.starts_with("min_")
                    || matches!(
                        key.as_str(),
                        "do_not_place"
                            | "clearance"
                            | "solder_paste_margin"
                            | "is_allowed_to_be_off_board"
                            | "obstructs_within_bounds"
                            | "insertion_direction"
                            | "position_mode"
                    )
            }) {
                if fields
                    .get(key)
                    .is_none_or(|v| v.is_null() || v == &Value::Bool(false))
                {
                    continue;
                }
                let n = counts
                    .entry(format!(
                        "{kind} field(s) {key} (not retained in the board model)"
                    ))
                    .or_default();
                *n = n.saturating_add(1);
            }
        }
    }
    counts
        .into_iter()
        .map(|(what, n)| Note {
            severity: Severity::Info,
            message: format!("{n} {what}"),
        })
        .collect()
}
