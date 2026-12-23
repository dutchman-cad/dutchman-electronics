//! Converts one board into the neutral document and the written targets, for the scripts that
//! check what we write: `scripts/kicad_acceptance.py` and `scripts/circuit_json_acceptance.py`.
//!
//!   cargo run -p board-neutral --example board_to_targets -- <board> <out-dir>
//!
//! The board is an Altium `.PcbDoc`, a KiCad `.kicad_pcb`, or a Fusion `.brd` file. We write
//! NAME.circuit.json, NAME.neutral.json, NAME.source.json, and NAME.notes.json, where NAME is the
//! input's file name without its extension. NAME.source.json is the board as our reader read it,
//! before any conversion. An Altium board also becomes NAME.kicad_pcb, and when a project file
//! (.PrjPcb) in the same folder lists the board, the project's assembly variants go with it.

use std::path::Path;

use board_model::{InputFormat, ReadError, ReadOutcome};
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
                "error_bound": n.error_bound,
                "message": n.message,
            })
        })
        .collect()
}

/// The assembly variants of the project beside the board that lists it; none without one.
fn variants(input: &Path) -> Result<Vec<board_model::Variant>, String> {
    let folder = input
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let board = input.file_name().and_then(|n| n.to_str());
    let entries =
        std::fs::read_dir(folder).map_err(|e| format!("cannot list {}: {e}", folder.display()))?;
    let mut projects: Vec<_> = entries
        .filter_map(|e| Some(e.ok()?.path()))
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("PrjPcb"))
        })
        .collect();
    projects.sort();
    for path in projects {
        let show = |e: String| format!("cannot read {}: {e}", path.display());
        let bytes = std::fs::read(&path).map_err(|e| show(e.to_string()))?;
        let project = altium_pcbdoc::project::read(&bytes).map_err(|e| show(e.to_string()))?;
        if project.boards.iter().any(|b| Some(b.as_str()) == board) {
            return Ok(project.variants);
        }
    }
    Ok(Vec::new())
}

fn write(dir: &Path, name: &str, extension: &str, bytes: &[u8]) -> Result<(), String> {
    let path = dir.join(format!("{name}.{extension}"));
    std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// Reads the board with the reader for its file name's extension. The flag is set for Altium.
fn read(input: &Path) -> Result<(ReadOutcome, bool), String> {
    let show = |e: &dyn std::fmt::Display| format!("cannot read {}: {e}", input.display());
    let extension = input.extension().and_then(|e| e.to_str()).unwrap_or("");
    let bytes = std::fs::read(input).map_err(|e| show(&e))?;
    let altium = extension.eq_ignore_ascii_case("PcbDoc");
    let read: Result<ReadOutcome, ReadError> = if altium {
        // As the `convert` command reads it: with what is drawn on the mechanical layers.
        altium_pcbdoc::Altium.read_with_mechanical(&bytes)
    } else if extension.eq_ignore_ascii_case("kicad_pcb") {
        kicad_pcb::KiCad.read(&bytes)
    } else if extension.eq_ignore_ascii_case("brd") {
        eagle_brd::Eagle.read(&bytes)
    } else {
        return Err(show(&"it is not a .PcbDoc, .kicad_pcb, or .brd file"));
    };
    let mut source = read.map_err(|e| show(&e))?;
    if altium {
        source.board.variants = variants(input)?;
    }
    Ok((source, altium))
}

fn main() -> Result<(), String> {
    let mut args = std::env::args_os().skip(1);
    let (Some(input), Some(out), None) = (args.next(), args.next(), args.next()) else {
        return Err("usage: board_to_targets <board> <out-dir>".into());
    };
    let (input, out) = (Path::new(&input), Path::new(&out));
    let name = input
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or("the input has no readable file name")?;
    let (source, altium) = read(input)?;
    let document = board_neutral::convert_read(&source).map_err(|e| format!("{name}: {e}"))?;

    let budget = Budget::default();
    let neutral = dutchman_board_format_neutral::encode(&document, &budget)
        .map_err(|e| format!("{name}: neutral document: {e}"))?;
    let kicad = altium
        .then(|| dutchman_board_format_kicad::encode(&document, &budget, false))
        .transpose()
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
        "kicad": listed(kicad.as_ref().map(|k| k.notes.as_slice()).unwrap_or_default()),
        "circuit_json": listed(circuit_notes),
    });
    let notes = serde_json::to_vec_pretty(&notes).map_err(|e| format!("{name}: notes: {e}"))?;
    // The JSON of a board does not say whether a missing net name means no net, and it leaves out
    // the solder paste of the pads. A TrueType text's size depends on its font's file.
    let fonts: Vec<Value> = source
        .fonts
        .iter()
        .map(|f| json!({"family": f.family, "bold": f.bold, "italic": f.italic, "data": f.data}))
        .collect();
    let mut read =
        json!({"board": source.board, "nets_stated": source.board.nets_stated, "fonts": fonts});
    if let Some(board) = read.get_mut("board").and_then(Value::as_object_mut) {
        board.insert("pad_paste".into(), json!(source.board.pad_paste));
        board.insert("hole_paste".into(), json!(source.board.hole_paste));
    }
    let read = serde_json::to_vec(&read).map_err(|e| format!("{name}: source board: {e}"))?;

    std::fs::create_dir_all(out).map_err(|e| format!("cannot make {}: {e}", out.display()))?;
    write(out, name, "source.json", &read)?;
    write(out, name, "neutral.json", &neutral.bytes)?;
    if let Some(kicad) = &kicad {
        write(out, name, "kicad_pcb", &kicad.bytes)?;
    }
    write(out, name, "circuit.json", &circuit.bytes)?;
    write(out, name, "notes.json", &notes)
}
