//! The library in front of a KiCad footprint's name: kept beside the name, and written in front
//! of it again.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![cfg(all(feature = "kicad", feature = "tscircuit"))]

use std::path::{Path, PathBuf};
use std::process::Command;

use board_model::InputFormat;
use kicad_pcb::KiCad;
use serde_json::{json, Value};

/// The forms a footprint's ID takes, with the library and the name of each. The same name comes
/// from two libraries.
const FORMS: [(&str, Option<&str>, &str); 5] = [
    ("one:R", Some("one"), "R"),
    ("two:R", Some("two"), "R"),
    ("a:b:R", Some("a:b"), "R"),
    (":R", Some(""), "R"),
    ("R", None, "R"),
];

/// A folder for one test, removed when it goes out of scope.
struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("de-library-{tag}-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Converts a board, and gives the written file and the notes report.
fn convert(scratch: &Scratch, input: &Path, to: &str, name: &str) -> (String, Value) {
    let out = scratch.0.join(name);
    let done = Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .env("DUTCHMAN_NO_DOWNLOADS", "1")
        .arg("convert")
        .arg(input)
        .args(["--to", to, "--notes", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    assert!(done.status.success(), "{done:?}");
    let notes = std::fs::read(scratch.0.join(format!("{name}.notes.json"))).unwrap();
    (
        std::fs::read_to_string(&out).unwrap(),
        serde_json::from_slice(&notes).unwrap(),
    )
}

/// A board with one footprint of each form.
fn board(scratch: &Scratch) -> PathBuf {
    let footprints: String = FORMS
        .iter()
        .enumerate()
        .map(|(i, (id, _, _))| {
            format!(
                "(footprint \"{id}\" (layer \"F.Cu\") (at {} 1)\n\
                 (property \"Reference\" \"R{}\" (at 0 0) (layer \"F.SilkS\") (hide yes))\n\
                 (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\")))\n",
                i * 5 + 1,
                i + 1
            )
        })
        .collect();
    let text = format!(
        "(kicad_pcb (version 20240108) (generator \"t\")\n\
         (layers (0 \"F.Cu\" signal) (31 \"B.Cu\" signal) (37 \"F.SilkS\" user) \
         (44 \"Edge.Cuts\" user))\n{footprints}\
         (gr_rect (start -3 -3) (end 30 6) (stroke (width 0.1) (type solid)) (fill none) \
         (layer \"Edge.Cuts\")))\n"
    );
    let path = scratch.0.join("libraries.kicad_pcb");
    std::fs::write(&path, text).unwrap();
    path
}

/// The footprint IDs of a KiCad board file, in the order of the file.
fn ids(text: &str) -> Vec<&str> {
    text.lines()
        .filter_map(|line| line.trim_start().strip_prefix("(footprint \""))
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

#[test]
fn the_reader_keeps_the_library_beside_the_name() {
    let scratch = Scratch::new("read");
    let bytes = std::fs::read(board(&scratch)).unwrap();
    let parts = KiCad.read(&bytes).unwrap().board.components;
    let read: Vec<_> = parts
        .iter()
        .map(|p| (p.footprint_library.as_deref(), p.footprint.as_str()))
        .collect();
    let expected: Vec<_> = FORMS.iter().map(|&(_, l, n)| (l, n)).collect();
    assert_eq!(read, expected);
    // A part without a library says nothing about one in its JSON.
    let json = |i: usize| serde_json::to_value(&parts[i]).unwrap();
    assert_eq!(json(0)["footprint_library"], "one");
    assert_eq!(json(3)["footprint_library"], "");
    assert!(json(4).get("footprint_library").is_none());
}

#[test]
fn a_kicad_board_comes_back_with_its_footprint_ids() {
    let scratch = Scratch::new("kicad");
    let (text, _) = convert(&scratch, &board(&scratch), "kicad", "o.kicad_pcb");
    let mut written = ids(&text);
    let mut expected: Vec<_> = FORMS.iter().map(|f| f.0).collect();
    written.sort_unstable();
    expected.sort_unstable();
    assert_eq!(written, expected);

    // Our one-resistor board names `test:R_0603`.
    let ours = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kicad-pcb/tests/boards/k10-one-resistor.kicad_pcb");
    let (text, notes) = convert(&scratch, &ours, "kicad", "r.kicad_pcb");
    assert_eq!(ids(&text), ["test:R_0603"]);
    let library_note = "/boards/board/footprints/footprint-0/attributes";
    assert!(!notes.to_string().contains(library_note));
}

#[test]
fn the_neutral_document_holds_the_library_and_circuit_json_says_it_does_not() {
    let scratch = Scratch::new("neutral");
    let input = board(&scratch);
    let (text, _) = convert(&scratch, &input, "neutral", "o.json");
    let document: Value = serde_json::from_str(&text).unwrap();
    for (i, (_, library, name)) in FORMS.iter().enumerate() {
        let footprint = &document["boards"]["board"]["footprints"][format!("footprint-{i}")];
        assert_eq!(footprint["name"], *name);
        let attributes = library.map_or_else(|| json!({}), |l| json!({ "library": l }));
        assert_eq!(footprint["attributes"], attributes);
    }

    let (text, notes) = convert(&scratch, &input, "tscircuit", "o.circuit.json");
    assert!(!text.contains("a:b"));
    let notes = notes.to_string();
    for (i, (_, library, _)) in FORMS.iter().enumerate() {
        let path = format!("/boards/board/footprints/footprint-{i}/attributes");
        assert_eq!(notes.contains(&path), library.is_some(), "{path}");
    }
}
