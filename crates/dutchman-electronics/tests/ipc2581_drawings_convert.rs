#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! `convert` keeps the drawings and package outlines of an IPC-2581 board. The numbers are those of
//! `crates/ipc2581/tests/twins/k10-drawings.README.txt`.
#![cfg(all(feature = "ipc2581", feature = "kicad", feature = "tscircuit"))]

use board_model::{Board, Graphic, Point};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Converts the board and gives the text of the new file and of its notes.
fn converted(name: &str, target: &str, extra: &[&str]) -> (String, String) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let folder: PathBuf = root
        .join("../../.lane")
        .join(format!("ipc2581-drawings-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    let out = folder.join(name);
    let run = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_ELECTRONICS_KICAD", "none")
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .arg("convert")
        .arg(root.join("../ipc2581/tests/twins/k10-drawings.C.mm.xml"))
        .args(["--to", target, "--notes", "--out"])
        .arg(&out)
        .args(extra)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&run.stderr);
    assert!(run.status.success(), "{said}");
    let text = std::fs::read_to_string(&out).unwrap();
    let notes = std::fs::read_to_string(folder.join(format!("{name}.notes.json"))).unwrap();
    let _ = std::fs::remove_dir_all(folder);
    (text, notes)
}

fn kicad(text: &str) -> Board {
    kicad_pcb::read_for_design(text.as_bytes(), &kicad_pcb::Variables::default())
        .unwrap()
        .board
}

/// The name of the layer of a drawing, and the part it belongs to.
fn place<'a>(board: &'a Board, graphic: &'a Graphic) -> (&'a str, Option<&'a str>) {
    let (Graphic::Line { layer, owner, .. }
    | Graphic::Arc { layer, owner, .. }
    | Graphic::Path { layer, owner, .. }
    | Graphic::Area { layer, owner, .. }) = graphic;
    (board.layers[*layer].name.as_str(), owner.as_deref())
}

/// Whether the layer has an arc of the part with this center.
fn has_arc(board: &Board, layer: &str, part: Option<&str>, x: f64, y: f64) -> bool {
    board.graphics.iter().any(|g| {
        place(board, g) == (layer, part)
            && matches!(g, Graphic::Arc { center, .. }
                if (center.x - x).hypot(center.y - y) <= 0.001)
    })
}

#[test]
fn a_kicad_board_has_every_drawing_on_its_own_layer() {
    let (text, _) = converted("a.kicad_pcb", "kicad", &[]);
    let board = kicad(&text);
    // The arc of the fabrication drawing of R1, and the one drawn free.
    assert!(has_arc(&board, "F.Fab", Some("R1"), 112.0, -111.0));
    assert!(has_arc(&board, "Dwgs.User", None, 120.0, -137.5));
    for (layer, part) in [
        ("F.CrtYd", "R2"),
        ("B.CrtYd", "R4"),
        ("B.Fab", "R5"),
        ("Cmts.User", "R1"),
    ] {
        let mut all = board.graphics.iter();
        assert!(
            all.any(|g| place(&board, g) == (layer, Some(part))),
            "{layer} {part}"
        );
    }
    let line = board.graphics.iter().any(|g| {
        let end = |p: &Point| (p.x - 104.0).hypot(p.y + 135.0) <= 0.001;
        place(&board, g).0 == "Dwgs.User"
            && matches!(g, Graphic::Line { from, to, .. } if end(from) || end(to))
    });
    assert!(line);
    let mut shown: Vec<_> = board.shown_names.values().map(String::as_str).collect();
    shown.retain(|name| {
        [
            "Build notes",
            "Top component outlines",
            "Bottom component outlines",
        ]
        .contains(name)
    });
    assert_eq!(shown.len(), 3, "{:?}", board.shown_names);
}

#[test]
fn a_mapped_layer_moves_and_the_others_stay() {
    let (text, _) = converted("m.kicad_pcb", "kicad", &["--layer", "F.Fab=silkscreen-top"]);
    let board = kicad(&text);
    assert!(has_arc(&board, "F.SilkS", Some("R1"), 112.0, -111.0));
    assert!(!has_arc(&board, "F.Fab", Some("R1"), 112.0, -111.0));
    assert!(has_arc(&board, "Dwgs.User", None, 120.0, -137.5));
}

#[test]
fn circuit_json_has_the_drawings_with_a_side_and_names_the_others() {
    let (text, notes) = converted("a.circuit.json", "tscircuit", &[]);
    let elements: serde_json::Value = serde_json::from_str(&text).unwrap();
    let elements = elements.as_array().unwrap();
    for kind in ["pcb_courtyard_", "pcb_fabrication_note_"] {
        for side in ["top", "bottom"] {
            let found = elements.iter().any(|e| {
                e["type"].as_str().is_some_and(|t| t.starts_with(kind)) && e["layer"] == side
            });
            assert!(found, "{kind} {side}");
        }
    }
    let outlines = elements
        .iter()
        .any(|e| e["name"] == "Bottom component outlines");
    assert!(outlines);
    assert!(notes.contains("User.Drawings"));
    assert!(notes.contains("is not in the file: it is on neither the top nor the bottom"));
}
