//! Checks the work of preserved records before they build strings or copy picture data.
use dutchman_board_core::{Budget, BudgetExceeded, WorkMeter};
use dutchman_board_model::{Document, ResourceData};
use serde_json::Value;

/// We visit each record once. A work unit covers one value or 64 bytes of text; the default
/// allows a hundred million values or over six gigabytes of text, far beyond an ordinary board.
/// Pictures name shared resources, so their expanded data counts for every placement.
pub(super) fn kept(document: &Document, budget: &Budget) -> Result<(), BudgetExceeded> {
    let mut meter = WorkMeter::new(budget);
    let mut pictures = 0u64;
    let mut text_bytes = 0u64;
    for (key, extension) in &document.extensions {
        if !super::kept::ours(key, extension) {
            continue;
        }
        value(&extension.value, budget, &mut meter, &mut text_bytes, 0)?;
        if key != "board_neutral.pictures" {
            continue;
        }
        let records = extension.value.get("pictures").and_then(Value::as_array);
        for record in records.into_iter().flatten() {
            meter.spend(1)?;
            let resource = record
                .get("resource")
                .and_then(Value::as_str)
                .and_then(|id| document.resources.get(id));
            if let Some(ResourceData::Embedded { base64 }) = resource.map(|r| &r.data) {
                // Quotes and a newline surround each line of 76 base64 bytes.
                let bytes = base64
                    .len()
                    .saturating_add(base64.len().div_ceil(76).saturating_mul(3));
                pictures = pictures.saturating_add(bytes as u64);
                budget.check("max_output_bytes", budget.max_output_bytes, pictures)?;
                meter.spend(base64.len().div_ceil(64) as u64)?;
            }
        }
    }
    Ok(())
}

/// Recursion is bounded before descending, even for a document built directly in memory.
fn value(
    item: &Value,
    budget: &Budget,
    meter: &mut WorkMeter,
    text_bytes: &mut u64,
    depth: u32,
) -> Result<(), BudgetExceeded> {
    budget.check(
        "max_depth",
        u64::from(budget.max_depth.min(64)),
        u64::from(depth),
    )?;
    meter.spend(1)?;
    match item {
        Value::String(text) => {
            meter.spend(text.len().div_ceil(64) as u64)?;
            // These words may become table cells, barcode texts, or variant fields. Bound their
            // working strings together, before constructing even the first table.
            *text_bytes = text_bytes.saturating_add(text.len() as u64);
            budget.check("max_output_bytes", budget.max_output_bytes, *text_bytes)?;
        }
        Value::Array(items) => {
            for item in items {
                value(item, budget, meter, text_bytes, depth.saturating_add(1))?;
            }
        }
        Value::Object(items) => {
            for (key, item) in items {
                meter.spend(key.len().div_ceil(64) as u64)?;
                value(item, budget, meter, text_bytes, depth.saturating_add(1))?;
            }
        }
        _ => {}
    }
    Ok(())
}
