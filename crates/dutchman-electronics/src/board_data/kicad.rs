//! What a KiCad schematic says about the parts of a board, from the parts and nets that
//! `kicad-sch` reads.

use std::path::Path;

use board_model::circuit::{CircuitFacts, PartFacts, PinFact, MAX_FACT_PARTS, MAX_FACT_PINS};
use kicad_sch::{field, Schematic};

/// The facts of the schematic at `path`, and the names of the files that were read.
pub(super) fn read(path: &Path) -> Result<(CircuitFacts, Vec<String>), String> {
    let schematic = kicad_sch::read_path(path).map_err(|e| e.to_string())?;
    let mut facts = CircuitFacts::default();
    for part in schematic.parts.iter().take(MAX_FACT_PARTS) {
        let mut found = PartFacts {
            symbols: [part.symbol.clone()].into(),
            names: vec![part.library.clone(), part.symbol.clone()],
            value: Some(part.value.clone()),
            // `library:name`; a board's footprint is the name alone.
            package: field(&part.fields, "Footprint")
                .map(|f| f.rsplit_once(':').map_or(f, |(_, name)| name))
                .filter(|f| !f.is_empty())
                .map(str::to_string),
            ..PartFacts::default()
        };
        found.names.retain(|n| !n.is_empty());
        found.colors = part
            .fields
            .iter()
            .filter(|f| {
                let name = f.name.to_ascii_lowercase();
                name.contains("color") || name.contains("colour")
            })
            .map(|f| f.value.clone())
            .collect();
        facts.parts.insert(part.reference.clone(), found);
    }
    for pin in schematic.nets.iter().flat_map(|n| &n.pins) {
        let Some(part) = facts.parts.get_mut(&pin.reference) else {
            continue;
        };
        if part.pins.len() < MAX_FACT_PINS {
            part.pins.insert(
                pin.number.clone(),
                PinFact {
                    name: pin.name.clone(),
                    kind: pin.kind.clone(),
                },
            );
        }
    }
    supplies(&schematic, &mut facts);
    facts.notes = schematic.notes;
    Ok((facts, schematic.files.into_keys().collect()))
}

/// The nets that power symbols name: the symbol's value, on every sheet for a global symbol,
/// and after its sheet's name for a local one.
fn supplies(schematic: &Schematic, facts: &mut CircuitFacts) {
    for (path, file) in &schematic.files {
        for symbol in &file.symbols {
            let power = file.library.get(symbol.library_key()).and_then(|l| l.power);
            let Some((scope, value)) = power.zip(field(&symbol.fields, "Value")) else {
                continue;
            };
            match scope {
                kicad_sch::PowerScope::Global => {
                    facts.supplies.insert(value.to_string());
                }
                kicad_sch::PowerScope::Local => {
                    for sheet in schematic.sheets.iter().filter(|s| &s.file == path) {
                        facts.supplies.insert(format!("{}{value}", sheet.name));
                    }
                }
            }
        }
    }
}
