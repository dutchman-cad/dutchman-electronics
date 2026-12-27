//! What `convert` shows its caller and prints, on our CC0 boards: the lines of a framed text,
//! the document its writer got, and every note in the report.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "altium", feature = "kicad", feature = "tscircuit"))]

use std::path::{Path, PathBuf};

use board_model::InputFormat;
use dutchman_board_core::{CommandReport, Severity};
use dutchman_electronics::convert::{self, Request, Target};
use dutchman_electronics::overlay::frame_layout;

fn altium(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../altium-pcbdoc/tests/boards")
        .join(name)
}

#[test]
fn a_frame_gives_its_lines_and_a_text_without_one_gives_none() {
    let bytes = std::fs::read(altium("text-frames.PcbDoc")).unwrap();
    let read = altium_pcbdoc::Altium.read(&bytes).unwrap();
    // README.txt: eight framed texts, stroke and TrueType; SAMPLE TEXT wraps into two lines,
    // and SAMPLETEXTWORD stays whole.
    let mut lines: Vec<String> = read
        .board
        .texts
        .iter()
        .map(|t| frame_layout(t, &read.fonts).unwrap().0.join("/"))
        .collect();
    lines.sort();
    assert_eq!(lines.iter().filter(|l| *l == "SAMPLE/TEXT").count(), 6);
    assert_eq!(lines.iter().filter(|l| *l == "SAMPLETEXTWORD").count(), 2);
    let mut plain = read.board.texts[0].clone();
    plain.wrap_width = None;
    assert_eq!(frame_layout(&plain, &read.fonts), None);
}

#[test]
fn the_report_has_every_note_of_the_document_and_of_the_writer() {
    for (target, name) in [
        (Target::Kicad, "r.kicad_pcb"),
        (Target::Tscircuit, "r.circuit.json"),
    ] {
        let folder = std::env::temp_dir().join(format!("de-report-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&folder).ok();
        std::fs::create_dir_all(&folder).unwrap();
        let request = Request {
            input: altium("all-features.PcbDoc"),
            target,
            out: folder.join(name),
            notes: true,
            strict: false,
            force: false,
            board: None,
            project: None,
            entry: None,
            layer_map: Default::default(),
            look: Default::default(),
            model_map: None,
            module_map: None,
            heatsink_map: None,
            layer_map: Default::default(),
        };
        let mut seen = None;
        let outcome = convert::run_seen(&request, &mut |made| {
            seen = Some((made.document.notes.clone(), made.notes.to_vec()));
        });
        outcome.written.unwrap();
        let (document, notes) = seen.unwrap();
        let bytes = std::fs::read(folder.join(format!("{name}.notes.json"))).unwrap();
        let report: CommandReport = serde_json::from_slice(&bytes).unwrap();
        std::fs::remove_dir_all(&folder).unwrap();
        // A KiCad board holds a board rule as its own setting and keeps the purpose of some
        // layers, so the report leaves out the document's notes that say otherwise.
        let mut document = document;
        document.retain(|n| {
            let untrue = target == Target::Kicad
                && !notes.contains(n)
                && (n.message.starts_with("The board's ") || n.message.contains("its purpose ("));
            !untrue
        });
        // The document's notes first, then the writer's, and the file has them all.
        assert!(notes.len() > document.len(), "no note of the writer");
        assert_eq!(notes[..document.len()], document[..]);
        // What the board data leaves unknown comes last.
        let (converted, data) = report.notes.split_at(notes.len());
        assert_eq!(converted, notes);
        assert!(
            data.iter().all(|n| n.message.starts_with("Board data: ")),
            "{data:?}"
        );
        // What a note without an object says is printed, and so is what a note only tells.
        for note in &notes {
            if note.field_paths.is_empty() || note.severity == Severity::Info {
                let said: String = note.message.chars().take(100).collect();
                assert!(outcome.losses.contains(&said), "{said}: {}", outcome.losses);
            }
        }
        assert!(!outcome.losses.contains("more kinds"), "{}", outcome.losses);
    }
}

#[test]
#[cfg(feature = "eagle")]
fn display_and_motion_board_data_notes_reach_the_conversion_report() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/displays");
    for name in ["displays.kicad_pcb", "displays-eagle.brd"] {
        let folder =
            std::env::temp_dir().join(format!("de-display-report-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let request = Request {
            input: root.join(name),
            target: Target::Kicad,
            out: folder.join("board.kicad_pcb"),
            notes: true,
            strict: false,
            force: true,
            board: None,
            project: None,
            entry: None,
            layer_map: Default::default(),
            look: Default::default(),
            model_map: None,
            module_map: None,
            heatsink_map: None,
        };
        let outcome = convert::run_seen(&request, &mut |_| {});
        outcome.written.unwrap();
        let bytes = std::fs::read(folder.join("board.kicad_pcb.notes.json")).unwrap();
        let report: CommandReport = serde_json::from_slice(&bytes).unwrap();
        assert!(report.notes.iter().any(|n| n
            .message
            .contains("display window and active area are not stated")));
        assert!(report
            .notes
            .iter()
            .any(|n| n.message.contains("what switches the haptic on is unknown")));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
