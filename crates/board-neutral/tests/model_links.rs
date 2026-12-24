//! A KiCad board's links to model files that it does not hold reach the new KiCad board as the
//! source has them. The board is our own `k10-model-links`; the numbers are those of its README.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use board_model as b;
use board_model::InputFormat;
use dutchman_board_core::{Budget, Note};

const BOARD: &str = include_str!("../../kicad-pcb/tests/boards/k10-model-links.kicad_pcb");

/// The `model` lines that the source board comes to: the shown ones in its order, then the hidden.
const LINES: [&str; 5] = [
    "(model \"${KICAD10_3DMODEL_DIR}/Resistor_SMD.3dshapes/R_0603_1608Metric.step\" \
     (offset (xyz 0.5 0.25 0.1)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 30)))",
    "(model \"${KISYS3DMOD}/Resistor_SMD.3dshapes/R_0603.wrl\" (opacity 0.5) \
     (offset (xyz 0 0 0)) (scale (xyz 2 1 1)) (rotate (xyz 0 0 0)))",
    "(model \"${KIPRJMOD}/shapes/box.step\" \
     (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 90 0 0)))",
    "(model \"shapes/other box.step\" \
     (offset (xyz 0 2 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))",
    "(model \"${MY_SHAPES}/box.step\" (hide yes) \
     (offset (xyz 1 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0)))",
];

fn source(text: &str) -> b::ReadOutcome {
    kicad_pcb::KiCad.read(text.as_bytes()).unwrap()
}

/// The written board and every note, of the document and of the writer.
fn written(read: &b::ReadOutcome) -> (String, Vec<Note>) {
    let budget = Budget::default();
    let document = board_neutral::convert_read_keeping_links(read, &budget, true).unwrap();
    let (board, files) =
        dutchman_board_format_kicad::encode_with_models(&document, &budget, false).unwrap();
    assert!(files.is_empty());
    let mut notes = document.notes;
    notes.extend(board.notes);
    (String::from_utf8(board.bytes).unwrap(), notes)
}

fn lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.starts_with("(model "))
        .collect()
}

fn said<'a>(notes: &'a [Note], part: &str) -> Vec<&'a Note> {
    notes.iter().filter(|n| n.message.contains(part)).collect()
}

#[test]
fn every_kind_of_link_stays_also_the_second_time() {
    let (text, notes) = written(&source(BOARD));
    assert_eq!(lines(&text), LINES);
    let copy = said(&notes, "Copy them");
    assert_eq!(copy.len(), 1, "{notes:?}");
    for part in [
        "\"${KIPRJMOD}/shapes/box.step\", \"shapes/other box.step\"",
        "\"MY_SHAPES\"",
    ] {
        assert!(copy[0].message.contains(part), "{}", copy[0].message);
    }
    assert!(!copy[0].message.contains("KICAD10"));
    for untrue in ["linked, not stored in the board, and", "hidden 3D model"] {
        assert!(said(&notes, untrue).is_empty(), "{untrue}: {notes:?}");
    }
    let (again, _) = written(&source(&text));
    assert_eq!(lines(&again), LINES);
}

#[test]
fn a_conversion_for_another_target_leaves_the_links_out_with_a_note() {
    let document = board_neutral::convert_read_within(&source(BOARD), &Budget::default()).unwrap();
    assert!(document.resources.is_empty());
    assert_eq!(
        said(&document.notes, "linked, not stored in the board, and").len(),
        4
    );
    assert_eq!(said(&document.notes, "hidden 3D model").len(), 1);
}

#[test]
fn hostile_links_and_personal_folders_do_not_reach_the_new_board() {
    let mut read = source(BOARD);
    let part = &mut read.board.components[0];
    let links = [
        "/home/somebody/shapes/one.step".to_string(),
        "C:\\Users\\somebody\\two.step".to_string(),
        "${KIPRJMOD}/../../three.step".to_string(),
        format!("{}.step", "x".repeat(5000)),
    ];
    for (model, link) in part.models.iter_mut().zip(links) {
        model.source = b::ModelSource::External {
            file: link,
            checksum: None,
        };
    }
    part.hidden_models[0].source = b::ModelSource::External {
        file: "a\n(b).step".into(),
        checksum: None,
    };
    let (text, notes) = written(&read);
    let kept: Vec<&str> = lines(&text)
        .iter()
        .filter_map(|line| line.split('"').nth(1))
        .collect();
    assert_eq!(
        kept,
        [
            "${KIPRJMOD}/one.step",
            "${KIPRJMOD}/two.step",
            "${KIPRJMOD}/../../three.step",
        ]
    );
    assert!(!text.contains("somebody"));
    assert!(!said(&notes, "Copy them")
        .iter()
        .any(|n| n.message.contains("somebody")));
    assert_eq!(said(&notes, "The folders of 2 of these links").len(), 1);
    assert!(!said(&notes, "holds control characters").is_empty());
}

/// The links of the new board after the first shown ones of the source's part, and its hidden one,
/// are replaced, and the notes of omitted links.
fn relinked(shown: [&str; 4], hidden: &str) -> (Vec<String>, Vec<String>) {
    let mut read = source(BOARD);
    let part = &mut read.board.components[0];
    let models = part.models.iter_mut().chain(&mut part.hidden_models);
    for (model, link) in models.zip(shown.into_iter().chain([hidden])) {
        model.source = b::ModelSource::External {
            file: link.into(),
            checksum: None,
        };
    }
    let (text, notes) = written(&read);
    assert!(!text.contains("somebody"), "{text}");
    assert!(notes.iter().all(|n| !n.message.contains("somebody")));
    let kept = lines(&text)
        .iter()
        .filter_map(|line| line.split('"').nth(1))
        .map(String::from)
        .collect();
    let omitted = said(&notes, "a different link that ends in the same name")
        .iter()
        .map(|n| n.message.clone())
        .collect();
    (kept, omitted)
}

#[test]
fn two_different_links_never_become_one() {
    // Two folders hold an R.step, and a third S.step stands where a moved s.step would go. The
    // link that the source has in the project's folder stays, and so does the only one.step.
    let (kept, omitted) = relinked(
        [
            "/home/somebody/first/R.step",
            "/home/somebody/second/r.step",
            "${KIPRJMOD}/S.step",
            "/home/somebody/first/s.step",
        ],
        "/home/somebody/first/one.step",
    );
    assert_eq!(kept, ["${KIPRJMOD}/S.step", "${KIPRJMOD}/one.step"]);
    assert_eq!(omitted.len(), 3, "{omitted:?}");
    for name in ["\"R.step\"", "\"r.step\"", "\"s.step\""] {
        assert_eq!(omitted.iter().filter(|m| m.contains(name)).count(), 1);
    }
    // One link at two places is still one, also with the other separator.
    let (kept, omitted) = relinked(
        [
            "C:\\Users\\somebody\\R.step",
            "C:/Users/somebody/R.step",
            "shapes/R.step",
            "${MY_SHAPES}/R.step",
        ],
        "C:/Users/somebody/R.step",
    );
    assert_eq!(
        kept,
        [
            "${KIPRJMOD}/R.step",
            "${KIPRJMOD}/R.step",
            "shapes/R.step",
            "${MY_SHAPES}/R.step",
            "${KIPRJMOD}/R.step",
        ]
    );
    assert!(omitted.is_empty(), "{omitted:?}");
}

#[test]
fn hidden_links_past_the_64_of_a_footprint_are_counted() {
    // The board has one hidden model; 64 more before it make one too many.
    let more: String = (0..64)
        .map(|i| format!("(model \"shapes/h{i}.step\" (hide yes))\n\t\t"))
        .collect();
    let hidden = "(model \"${MY_SHAPES}/box.step\"";
    assert!(BOARD.contains(hidden));
    let read = source(&BOARD.replacen(hidden, &format!("{more}{hidden}"), 1));
    assert_eq!(read.board.components[0].hidden_models.len(), 64);
    let (_, notes) = written(&read);
    let past = said(&notes, "past the 64 read for each footprint");
    assert_eq!(past.len(), 1, "{notes:?}");
    assert!(past[0].message.starts_with("1 "), "{}", past[0].message);
}
