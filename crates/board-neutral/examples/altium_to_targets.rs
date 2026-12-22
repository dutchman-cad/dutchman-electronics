//! Converts one Altium board into the neutral document and both written targets, for
//! `scripts/kicad_acceptance.py`, which checks the KiCad board with KiCad itself.
//!
//!   cargo run -p board-neutral --example altium_to_targets -- <in.PcbDoc> <out-dir>
//!
//! It writes NAME.kicad_pcb, NAME.circuit.json, NAME.neutral.json, and NAME.notes.json, where
//! NAME is the input's file name without its extension.

use std::path::Path;

use board_model::InputFormat;
use dutchman_board_core::{Budget, Note};
use serde_json::{json, Value};

/// Every note of one conversion step, in order: its code, stage, and field paths.
fn listed(notes: &[Note]) -> Vec<Value> {
    notes
        .iter()
        .map(|n| {
            json!({
                "code": n.code,
                "stage": n.stage,
                "paths": n.field_paths,
                "count": n.count,
                "message": n.message,
            })
        })
        .collect()
}

fn write(dir: &Path, name: &str, extension: &str, bytes: &[u8]) -> Result<(), String> {
    let path = dir.join(format!("{name}.{extension}"));
    std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let (Some(input), Some(out), None) = (args.next(), args.next(), args.next()) else {
        return Err("usage: altium_to_targets <in.PcbDoc> <out-dir>".into());
    };
    let (input, out) = (Path::new(&input), Path::new(&out));
    let name = input
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("the input has no readable file name")?;
    let bytes =
        std::fs::read(input).map_err(|e| format!("cannot read {}: {e}", input.display()))?;
    let source = altium_pcbdoc::Altium
        .read(&bytes)
        .map_err(|e| format!("{name}: {e}"))?;
    let document =
        board_neutral::convert(&source.board, &source.notes).map_err(|e| format!("{name}: {e}"))?;

    let budget = Budget::default();
    let neutral = dutchman_board_format_neutral::encode(&document, &budget)
        .map_err(|e| format!("{name}: neutral document: {e}"))?;
    let kicad = dutchman_board_format_kicad::encode(&document, &budget, false)
        .map_err(|e| format!("{name}: KiCad board: {e}"))?;
    let circuit = dutchman_board_format_tscircuit::encode(&document, &budget, false)
        .map_err(|e| format!("{name}: Circuit JSON: {e}"))?;

    // The Circuit JSON writer repeats the document's own notes first; we list them once.
    let circuit_notes = circuit
        .notes
        .strip_prefix(document.notes.as_slice())
        .unwrap_or(&circuit.notes);
    let notes = json!({
        "document": listed(&document.notes),
        "kicad": listed(&kicad.notes),
        "circuit_json": listed(circuit_notes),
    });
    let notes = serde_json::to_vec_pretty(&notes).map_err(|e| format!("{name}: notes: {e}"))?;

    std::fs::create_dir_all(out).map_err(|e| format!("cannot make {}: {e}", out.display()))?;
    write(out, name, "neutral.json", &neutral.bytes)?;
    write(out, name, "kicad_pcb", &kicad.bytes)?;
    write(out, name, "circuit.json", &circuit.bytes)?;
    write(out, name, "notes.json", &notes)
}
