//! `schematic FILE [--json]`: the parts and nets of a KiCad schematic (`crates/kicad-sch`).

use board_model::{ReadError, Severity};
use kicad_sch::Schematic;
use serde_json::{json, Value};

/// The schema name of the JSON reply.
pub const SCHEMA: &str = "dutchman.schematic/1";

/// Reads the schematic at `path` with every sheet below it.
pub fn read(path: &str) -> Result<Schematic, String> {
    kicad_sch::read_path(std::path::Path::new(path)).map_err(|e| match e {
        // The error's own words speak of a board.
        ReadError::Invalid(why) => format!("not a readable schematic: {why}"),
        other => other.to_string(),
    })
}

fn severity(severity: Severity) -> &'static str {
    match severity {
        Severity::Dropped => "dropped",
        Severity::Warning => "warning",
        Severity::Info => "info",
    }
}

/// The JSON reply.
pub fn reply(schematic: &Schematic) -> Value {
    let sheets: Vec<Value> = schematic
        .sheets
        .iter()
        .map(|s| json!({ "name": s.name, "file": s.file, "page": s.page }))
        .collect();
    let parts: Vec<Value> = schematic
        .parts
        .iter()
        .map(|p| {
            // A list, so that the fields keep their order.
            let fields: Vec<Value> = p
                .fields
                .iter()
                .map(|f| json!({ "name": f.name, "value": f.value }))
                .collect();
            let units: Vec<Value> = p
                .units
                .iter()
                .map(|u| json!({ "unit": u.unit, "sheet": u.sheet, "uuid": u.uuid }))
                .collect();
            json!({
                "reference": p.reference,
                "value": p.value,
                "library": p.library,
                "symbol": p.symbol,
                "in_bom": p.in_bom,
                "dnp": p.dnp,
                "fields": fields,
                "units": units,
            })
        })
        .collect();
    let nets: Vec<Value> = schematic
        .nets
        .iter()
        .map(|n| {
            let pins: Vec<Value> = n
                .pins
                .iter()
                .map(|p| {
                    json!({
                        "reference": p.reference,
                        "pin": p.number,
                        "name": p.name,
                        "type": p.kind,
                    })
                })
                .collect();
            json!({ "name": n.name, "pins": pins })
        })
        .collect();
    let notes: Vec<Value> = schematic
        .notes
        .iter()
        .map(|n| json!({ "severity": severity(n.severity), "message": n.message }))
        .collect();
    json!({
        "schema": SCHEMA,
        "ok": true,
        "format": "kicad_sch",
        "sheets": sheets,
        "parts": parts,
        "nets": nets,
        "notes": notes,
    })
}

/// The same for people: one line for each part and net.
pub fn lines(schematic: &Schematic) -> Vec<String> {
    let mut out = vec![format!(
        "{} sheets, {} parts, {} nets",
        schematic.sheets.len(),
        schematic.parts.len(),
        schematic.nets.len()
    )];
    out.push("parts:".into());
    for part in &schematic.parts {
        let footprint = kicad_sch::field(&part.fields, "Footprint").unwrap_or("");
        let dnp = if part.dnp { "  (not populated)" } else { "" };
        out.push(
            format!("  {}  {}  {footprint}{dnp}", part.reference, part.value)
                .trim_end()
                .to_string(),
        );
    }
    out.push("nets:".into());
    for net in &schematic.nets {
        let pins: Vec<String> = net
            .pins
            .iter()
            .map(|p| format!("{}.{}", p.reference, p.number))
            .collect();
        out.push(format!("  {}: {}", net.name, pins.join(" ")));
    }
    if !schematic.notes.is_empty() {
        out.push("notes:".into());
    }
    for note in &schematic.notes {
        out.push(format!("  {}: {}", severity(note.severity), note.message));
    }
    out
}
