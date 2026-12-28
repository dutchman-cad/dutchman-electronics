//! Specific design instructions that have no neutral-model counterpart.
use std::collections::BTreeMap;

use crate::json::Value;
use crate::{brief, MAX_KINDS, MAX_NOTE_NAME};
use board_model::{Note, Severity};

/// Counts one element or field. The file names both, so only so many of them get their own note.
fn count(counts: &mut BTreeMap<String, usize>, what: String) {
    let what = if counts.len() < MAX_KINDS || counts.contains_key(&what) {
        what
    } else {
        "other element(s) or field(s), omitted".into()
    };
    let n = counts.entry(what).or_default();
    *n = n.saturating_add(1);
}

pub(crate) fn notes(elements: &[Value]) -> Vec<Note> {
    let mut counts = BTreeMap::<String, usize>::new();
    for e in elements {
        let Some(kind) = e.get("type").and_then(Value::as_str) else {
            continue;
        };
        let name = brief(kind, MAX_NOTE_NAME);
        if (kind.starts_with("source_") || kind.starts_with("schematic_"))
            && kind != "source_component"
            && !kind.ends_with("_error")
        {
            count(&mut counts, format!("{name} element(s) (source or schematic data is not retained in the board model)"));
            continue;
        }
        // Identifiers and lookup fields are bookkeeping. Only report known design intent.
        if let Some(fields) = e.as_object() {
            for key in fields.keys().filter(|key| {
                // A component's own mark becomes its fitted state.
                if kind == "pcb_component" && *key == "do_not_place" {
                    return false;
                }
                // The preferred width becomes a design rule.
                if kind == "pcb_board"
                    && *key == "default_nominal_trace_width"
                    && crate::size(e, key).is_some()
                {
                    return false;
                }
                // Its part number becomes a field of the part.
                if kind == "source_component"
                    && *key == "manufacturer_part_number"
                    && fields.get(key).is_some_and(Value::is_string)
                {
                    return false;
                }
                key.starts_with("min_")
                    || matches!(
                        *key,
                        "do_not_place"
                            | "clearance"
                            | "solder_paste_margin"
                            | "is_allowed_to_be_off_board"
                            | "obstructs_within_bounds"
                            | "insertion_direction"
                            | "position_mode"
                            | "solderpaste_margin"
                            | "default_nominal_trace_width"
                            | "is_via_in_pad_allowed"
                            | "allow_blind_and_buried_vias"
                            | "footprint_origin"
                            | "pin1_location"
                            | "supplier_pin1_location_map"
                            | "cable_insertion_center"
                            | "manufacturer_part_number"
                            | "supplier_part_numbers"
                    )
            }) {
                if fields
                    .get(key)
                    .is_none_or(|v| v.is_null() || v == &Value::Bool(false))
                {
                    continue;
                }
                let key = brief(key, MAX_NOTE_NAME);
                count(
                    &mut counts,
                    format!("{name} field(s) {key} (not retained in the board model)"),
                );
            }
            // Of a part's KiCad footprint metadata we read its name only.
            let metadata = e.get("metadata");
            let footprint = metadata.and_then(|m| m.get("kicad_footprint"));
            if footprint
                .and_then(Value::as_object)
                .is_some_and(|f| f.keys().any(|key| key != "footprintName"))
            {
                count(
                    &mut counts,
                    format!(
                        "{name} field(s) metadata.kicad_footprint (only its name is retained in the board model)"
                    ),
                );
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
