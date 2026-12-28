//! A text in a TrueType font keeps the font's name, bold, and italic from an Altium or a KiCad board
//! to the KiCad file. The boards are our own CC0 boards, and the numbers are those of their
//! README.txt: each Altium text is 2.000 mm high at (10, 10), and the KiCad texts are 2 x 2 mm.
//!
//! DejaVu Sans Mono has 2048 units per em and a Windows cell of 2384, so an Altium height of 2 is an
//! em of 1.7181 and a KiCad size of 1.228. A font whose file the board does not give is taken at
//! 0.819 em per height: a KiCad size of 1.171. KiCad's bottom anchor is 0.17 sizes under the
//! baseline.
#![cfg(all(feature = "altium", feature = "kicad"))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{ReadOutcome, Text, TextFont};
use dutchman_board_core::{Budget, Note};
use std::path::Path;

/// Millimeters: how close every number must be.
const TOL: f64 = 0.001;

struct Written {
    back: ReadOutcome,
    notes: Vec<Note>,
    text: String,
}

fn altium(name: &str) -> ReadOutcome {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let bytes = std::fs::read(root.join(format!("{name}.PcbDoc"))).unwrap();
    altium_pcbdoc::Altium.read_with_mechanical(&bytes).unwrap()
}

/// Converts a board to KiCad as `convert` does, and reads the file back.
fn written(read: &ReadOutcome) -> Written {
    let doc = board_neutral::convert_read(read).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let mut notes = doc.notes;
    notes.extend(written.notes);
    Written {
        back: kicad_pcb::read_with(&written.bytes, &Default::default()).unwrap(),
        notes,
        text: String::from_utf8(written.bytes).unwrap(),
    }
}

fn only(w: &Written) -> &Text {
    let [text] = w.back.board.texts.as_slice() else {
        panic!("{:?}", w.back.board.texts)
    };
    text
}

/// The messages of the adapter's notes on a changed detail of the text.
fn changed(w: &Written, path: &str) -> String {
    let at =
        |n: &&Note| n.code == "target.intent_flattened" && n.field_paths.iter().any(|p| p == path);
    let found: Vec<_> = w
        .notes
        .iter()
        .filter(at)
        .map(|n| n.message.as_str())
        .collect();
    found.join(" ")
}

/// The messages of the loss notes at this path.
fn lost(w: &Written, path: &str) -> String {
    let at =
        |n: &&Note| n.code == "target.feature_dropped" && n.field_paths.iter().any(|p| p == path);
    let found: Vec<_> = w
        .notes
        .iter()
        .filter(at)
        .map(|n| n.message.as_str())
        .collect();
    found.join(" ")
}

const FONT: &str = "/boards/board/texts/text-0/font";
const PEN: &str = "/boards/board/texts/text-0/pen_width";
const PLACE: &str = "/boards/board/texts/text-0/position";

#[test]
fn an_altium_truetype_text_keeps_its_font_style_and_ink() {
    for (board, content, family, bold, italic) in [
        (
            "one-dejavu-text",
            "DejaVu",
            "DejaVu Sans Mono",
            false,
            false,
        ),
        (
            "one-dejavu-bold-text",
            "Bold",
            "DejaVu Sans Mono",
            true,
            false,
        ),
        (
            "one-dejavu-italic-text",
            "Italic",
            "DejaVu Sans Mono",
            false,
            true,
        ),
        ("one-ttf-text", "TTF", "Arial", false, false),
    ] {
        let w = written(&altium(board));
        let text = only(&w);
        assert_eq!(text.content, content, "{board}");
        assert_eq!(
            text.font,
            TextFont::TrueType {
                name: family.into(),
                bold,
                italic
            },
            "{board}"
        );
        assert!(
            w.text.contains(&format!("(face \"{family}\") (size ")),
            "{board}"
        );
        let known = family == "DejaVu Sans Mono";
        let size = if known { 1.228 } else { 1.171 };
        assert!(
            (text.height - size).abs() <= TOL,
            "{board}: {}",
            text.height
        );
        // The baseline stays at y = 10.
        let y = 10.0 - 0.17 * size;
        assert!((text.at.x - 10.0).abs() <= TOL, "{board}: {}", text.at.x);
        assert!((text.at.y - y).abs() <= TOL, "{board}: {}", text.at.y);
        assert!(
            lost(&w, FONT).contains("only where it is installed"),
            "{board}"
        );
        assert_eq!(lost(&w, "/texts/0"), "", "{board}");
        let note = changed(&w, PLACE);
        assert!(note.contains("empty space beside"), "{board}: {note}");
        assert!(!note.contains("letters stand on"), "{board}: {note}");
        let estimated = w.notes.iter().find(|n| n.code == "geometry.approximated");
        assert_eq!(estimated.is_none(), known, "{board}");
        if let Some(note) = estimated {
            assert!(note.message.contains("up to 9 percent"), "{}", note.message);
        }
        // Outline letters have no pen to lose.
        assert_eq!(lost(&w, PEN), "", "{board}");
    }
}

/// KiCad 10.0.9 crashes when it saves a bar over letters of an outline font and the text states no
/// thickness (README.txt of `k10-font-overbar`).
#[test]
fn a_text_in_a_named_font_always_states_a_thickness() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad-pcb/tests/boards");
    let bytes = std::fs::read(root.join("k10-font-overbar.kicad_pcb")).unwrap();
    let w = written(&kicad_pcb::read_for_design(&bytes, &Default::default()).unwrap());
    let texts: Vec<_> = w
        .text
        .lines()
        .filter(|line| line.contains("(face \"DejaVu Sans\")"))
        .collect();
    assert_eq!(texts.len(), 3, "{texts:?}");
    // The size, and an eighth of it or a fifth for bold.
    for (content, pen) in [
        ("QSPI_~{CS}", "(size 1.6 1.6) (thickness 0.2)"),
        ("~{RST}", "(size 1 1) (thickness 0.2) (bold yes)"),
        ("~{EN}", "(size 1 1) (thickness 0.125)"),
    ] {
        assert!(
            texts
                .iter()
                .any(|line| line.contains(content) && line.contains(pen)),
            "{content}: {texts:?}"
        );
    }
}

#[test]
fn a_turned_text_moves_down_in_its_own_frame() {
    let mut read = altium("one-dejavu-text");
    read.board.texts[0].rotation_deg = 90.0;
    let w = written(&read);
    let text = only(&w);
    // Turned a quarter, "down" is toward +x.
    assert!(
        (text.at.x - (10.0 + 0.17 * 1.228)).abs() <= TOL,
        "{}",
        text.at.x
    );
    assert!((text.at.y - 10.0).abs() <= TOL, "{}", text.at.y);
}

#[test]
fn a_font_name_is_quoted_and_is_never_cut() {
    for name in ["A \"quoted\" \\ name".to_string(), "N".repeat(10_000)] {
        let mut read = altium("one-dejavu-text");
        read.board.texts[0].font = TextFont::TrueType {
            name: name.clone(),
            bold: false,
            italic: false,
        };
        let w = written(&read);
        assert_eq!(
            only(&w).font,
            TextFont::TrueType {
                name,
                bold: false,
                italic: false
            }
        );
        // A note repeats only the start of a long name.
        let note = changed(&w, FONT);
        assert!(note.contains("does not include it") && note.len() < 500);
    }
}

#[test]
fn a_truetype_font_without_a_name_states_no_font() {
    for name in ["", "  "] {
        let mut read = altium("one-dejavu-text");
        read.board.texts[0].font = TextFont::TrueType {
            name: name.into(),
            bold: true,
            italic: false,
        };
        let w = written(&read);
        assert!(!w.text.contains("(face"));
        assert_eq!(lost(&w, FONT), "");
        assert!(changed(&w, FONT).contains("has no name"));
        assert!(matches!(only(&w).font, TextFont::Stroke { .. }));
    }
}

#[test]
fn a_stroke_font_text_stays_as_it_is() {
    // one-text: one text in Altium's stroke font, 2.000 mm high with a pen of 0.200 mm.
    let w = written(&altium("one-text"));
    assert!(!w.text.contains("(face"));
    let text = only(&w);
    assert!(matches!(text.font, TextFont::Stroke { width, .. } if (width - 0.2).abs() <= TOL));
    assert!((text.height - 2.0).abs() <= TOL);
    assert!(!changed(&w, FONT).contains("TrueType"));
}

#[test]
fn a_kicad_truetype_text_keeps_its_font_without_a_height_note() {
    // embedded-font: "Regular 123" and "Bold 456", 2 x 2 mm, face "DejaVu Sans Mono".
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../kicad-pcb/tests/boards/embedded-font.kicad_pcb");
    let bytes = std::fs::read(path).unwrap();
    let w = written(&kicad_pcb::read_with(&bytes, &Default::default()).unwrap());
    for (content, bold) in [("Regular 123", false), ("Bold 456", true)] {
        let text = w.back.board.texts.iter().find(|t| t.content == content);
        let text = text.unwrap();
        assert_eq!(
            text.font,
            TextFont::TrueType {
                name: "DejaVu Sans Mono".into(),
                bold,
                italic: false
            }
        );
        assert!((text.height - 2.0).abs() <= TOL);
    }
    assert!(!w
        .notes
        .iter()
        .any(|n| n.message.contains("differ in size and place")));
}
