//! Converts one board as the `convert` command does, for the scripts that check what we write:
//! `scripts/kicad_acceptance.py` and `scripts/circuit_json_acceptance.py`.
//!
//!   cargo run -p dutchman-electronics --example board_to_targets -- <board> <out-dir>
//!
//! The board is an Altium `.PcbDoc`, a KiCad `.kicad_pcb`, or a Fusion `.brd` file. The files
//! NAME.circuit.json and, for an Altium board, NAME.kicad_pcb with its project file and 3D
//! models are those of the command, run with `--notes`, where NAME is the input's file name
//! without its extension. When a project file (`.PrjPcb`) in the same folder lists the board,
//! the command gets it as `--project`, so the project's assembly variants go with the board.
//!
//! For the checks we also write NAME.source.json, the board as our reader read it, with the
//! lines of each framed text; NAME.neutral.json, the neutral document as the writer got it (the
//! KiCad writer's for an Altium board); and NAME.notes.json, the notes of each writer and of the
//! document it got (`kicad_document` for KiCad, `document` for Circuit JSON).

use std::path::{Path, PathBuf};

use board_model::ReadOutcome;
use dutchman_board_core::Note;
use dutchman_electronics::convert::{self, Request, Seen, Target};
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

/// The project file beside the board that lists it; none without one.
fn project(input: &Path) -> Result<Option<PathBuf>, String> {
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
        let read = dutchman_electronics::altium_pcbdoc::project::read(&bytes)
            .map_err(|e| show(e.to_string()))?;
        if read.boards.iter().any(|b| Some(b.as_str()) == board) {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

fn write(dir: &Path, name: &str, extension: &str, bytes: &[u8]) -> Result<(), String> {
    let path = dir.join(format!("{name}.{extension}"));
    std::fs::write(&path, bytes).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

/// The board as the reader gave it, with what its JSON alone would not say.
fn source_json(source: &ReadOutcome, altium: bool) -> Result<Vec<u8>, serde_json::Error> {
    // A TrueType text's size depends on its font's file.
    let fonts: Vec<Value> = source
        .fonts
        .iter()
        .map(|f| json!({"family": f.family, "bold": f.bold, "italic": f.italic, "data": f.data}))
        .collect();
    let mut read =
        json!({"board": source.board, "nets_stated": source.board.nets_stated, "fonts": fonts});
    // The JSON of a board does not say whether a missing net name means no net, and it leaves
    // out the solder paste of the pads.
    if let Some(board) = read.get_mut("board").and_then(Value::as_object_mut) {
        board.insert("pad_paste".into(), json!(source.board.pad_paste));
        board.insert("hole_paste".into(), json!(source.board.hole_paste));
        let texts = board.get_mut("texts").and_then(Value::as_array_mut);
        for (text, out) in source.board.texts.iter().zip(texts.into_iter().flatten()) {
            let frame = dutchman_electronics::overlay::frame_layout(text, &source.fonts);
            if let (Some((lines, extension)), Some(out)) = (frame, out.as_object_mut()) {
                out.insert(
                    "frame".into(),
                    json!({"lines": lines, "extension": extension}),
                );
            }
            // How large the letters are, for the texts whose size Circuit JSON follows.
            let measured = (altium || text.line_pitch.is_some())
                .then(|| dutchman_electronics::overlay::letter_measures(text, &source.fonts))
                .flatten();
            if let (Some(of), Some(out)) = (measured, out.as_object_mut()) {
                out.insert(
                    "letters".into(),
                    json!({"capital": of.capital, "length": of.length, "block": of.block}),
                );
            }
        }
    }
    serde_json::to_vec(&read)
}

/// What one run of the command gave the checks.
struct Converted {
    source: Vec<u8>,
    neutral: Vec<u8>,
    /// The document's notes, and those of the writer.
    document: Vec<Value>,
    writer: Vec<Value>,
}

fn kept(made: Seen<'_>, target: Target, altium: bool) -> Result<Converted, String> {
    let neutral = dutchman_board_format_neutral::encode(made.document, &convert::limits(target))
        .map_err(|e| format!("neutral document: {e}"))?;
    // A writer's notes begin with the document's own, which we list once.
    let writer = made
        .notes
        .strip_prefix(made.document.notes.as_slice())
        .unwrap_or(made.notes);
    Ok(Converted {
        source: source_json(made.source, altium).map_err(|e| format!("source board: {e}"))?,
        neutral: neutral.bytes,
        document: listed(&made.document.notes),
        writer: listed(writer),
    })
}

/// Runs `convert` on the board, and keeps what its writer got and noted.
fn run(
    input: &Path,
    project: Option<&Path>,
    target: Target,
    out: PathBuf,
) -> Result<Converted, String> {
    let request = Request {
        input: input.to_path_buf(),
        target,
        out,
        notes: true,
        strict: false,
        force: true,
        board: None,
        project: project.map(Path::to_path_buf),
        entry: None,
        layer_map: Default::default(),
        look: Default::default(),
        model_map: None,
        module_map: None,
        heatsink_map: None,
        layer_map: Default::default(),
    };
    let altium = input
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("PcbDoc"));
    let mut seen = None;
    let outcome = convert::run_seen(&request, &mut |made| {
        seen = Some(kept(made, target, altium));
    });
    outcome.written?;
    seen.ok_or("the command showed no document")?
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
    let altium = input
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("PcbDoc"));
    let project = if altium { project(input)? } else { None };
    let project = project.as_deref();
    std::fs::create_dir_all(out).map_err(|e| format!("cannot make {}: {e}", out.display()))?;
    let converted = |target: Target, ending: &str| {
        let written = out.join(format!("{name}.{ending}"));
        run(input, project, target, written).map_err(|e| format!("{name}: {e}"))
    };
    let kicad = altium
        .then(|| converted(Target::Kicad, "kicad_pcb"))
        .transpose()?;
    let circuit = converted(Target::Tscircuit, "circuit.json")?;

    let notes = json!({
        "document": circuit.document,
        "kicad_document": kicad.as_ref().map_or(&[][..], |k| k.document.as_slice()),
        "kicad": kicad.as_ref().map_or(&[][..], |k| k.writer.as_slice()),
        "circuit_json": circuit.writer,
    });
    let notes = serde_json::to_vec_pretty(&notes).map_err(|e| format!("{name}: notes: {e}"))?;
    let checked = kicad.as_ref().unwrap_or(&circuit);
    write(out, name, "source.json", &circuit.source)?;
    write(out, name, "neutral.json", &checked.neutral)?;
    write(out, name, "notes.json", &notes)
}
