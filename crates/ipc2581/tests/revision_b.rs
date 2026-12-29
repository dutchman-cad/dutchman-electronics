#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Revision B behavior measured in our original CC0 export twins.

use board_model::{Board, InputFormat, ReadOutcome};
use ipc2581::Ipc2581;

const BOARDS: [&str; 7] = [
    "k10-oval-drills",
    "k10-model-placements",
    "k10-four-layer-stackup",
    "k10-one-zone",
    "k10-via-fill",
    "k10-outline-shapes",
    "k10-drawings",
];

fn text(name: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/twins")
        .join(format!("{name}.xml"));
    std::fs::read_to_string(path).unwrap()
}

fn read(xml: &str) -> ReadOutcome {
    Ipc2581.read(xml.as_bytes()).unwrap()
}

/// Every field of a board, one to a line.
fn lines(board: &Board) -> Vec<String> {
    format!("{board:#?}").lines().map(str::to_string).collect()
}

/// The number at the end of a line such as `x: 1.5,`, and what stands before it.
fn number(line: &str) -> Option<(&str, f64)> {
    let line = line.trim_end_matches(',');
    let at = line.rfind(' ').map_or(0, |i| i + 1);
    Some((&line[..at], line[at..].parse().ok()?))
}

/// Every length agrees within 0.001 mm, every angle within 0.02 degrees (0.001 mm on an arc of 3 mm),
/// and everything else is the same.
fn same(what: &str, a: &Board, b: &Board) {
    let (a, b) = (lines(a), lines(b));
    assert_eq!(a.len(), b.len(), "{what}");
    for (i, (a, b)) in a.iter().zip(&b).enumerate() {
        match (number(a), number(b)) {
            (Some((name, x)), Some((other, y))) => {
                assert_eq!(name, other, "{what}, line {i}");
                let apart = if name.contains("_deg") {
                    let turn = (x - y).rem_euclid(360.0);
                    turn.min(360.0 - turn) / 20.0
                } else {
                    (x - y).abs()
                };
                assert!(apart <= 0.001, "{what}, line {i}: {a} != {b}");
            }
            _ => assert_eq!(a, b, "{what}, line {i}"),
        }
    }
}

/// Compare board fields after allowing the exported spelling differences in names.
fn plain_names(board: &Board) -> String {
    let mut quoted = false;
    format!("{board:#?}")
        .chars()
        .map(|c| {
            quoted ^= c == '"';
            if !quoted || c == '"' || c.is_ascii_alphanumeric() {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[test]
fn revision_b_reads_as_revision_c() {
    for name in BOARDS {
        let b = read(&text(&format!("{name}.B.mm")));
        let c = read(&text(&format!("{name}.C.mm")));
        if name == "k10-oval-drills" {
            // The one loss: revision B does not say where a slot is.
            assert!(
                b.notes.iter().any(|n| n.message.starts_with(
                    "9 slot cavities that cannot be read because the file does not say where",
                )),
                "{:?}",
                b.notes
            );
            let slotted = |o: &ReadOutcome| {
                let hole = |c: &board_model::CopperItem| {
                    matches!(
                        c,
                        board_model::CopperItem::Pad {
                            hole: Some(board_model::Hole::Slot { .. }),
                            ..
                        }
                    )
                };
                o.board.copper.iter().filter(|c| hole(c)).count()
            };
            assert_eq!(slotted(&b), 0);
            assert!(slotted(&c) > 0);
            assert_eq!(b.board.components.len(), c.board.components.len());
            continue;
        }
        assert_eq!(plain_names(&b.board), plain_names(&c.board), "{name}");
    }
    for name in ["k10-drawings", "k10-model-placements"] {
        let mm = read(&text(&format!("{name}.B.mm")));
        let inch = read(&text(&format!("{name}.B.in")));
        same(name, &mm.board, &inch.board);
        assert_eq!(mm.notes, inch.notes, "{name}");
    }
}

#[test]
fn both_revisions_count_their_texts() {
    for revision in ["B", "C"] {
        let notes = read(&text(&format!("k10-drawings.{revision}.mm"))).notes;
        assert!(
            notes.iter().any(|n| n
                .message
                .contains("text records retained as strokes; font and anchor unavailable")),
            "{revision}: {notes:?}"
        );
    }
}

#[test]
fn revision_c_must_say_that_its_step_is_a_board() {
    let b = text("k10-drawings.B.mm");
    let c = text("k10-drawings.C.mm");
    let typed = "<Step name=\"k10-drawings\" type=\"BOARD\">";
    let bare = "<Step name=\"k10-drawings\">";
    assert!(b.contains(bare) && c.contains(typed));
    assert!(Ipc2581.read(b.replace(bare, typed).as_bytes()).is_ok());
    let panel = typed.replace("BOARD", "PALLET");
    for xml in [
        c.replace(typed, bare),
        c.replace(typed, &panel),
        b.replace(bare, &panel),
    ] {
        assert!(Ipc2581.read(xml.as_bytes()).is_err());
    }
}

#[test]
fn revision_b_keeps_the_recorded_source_numbers() {
    // tests/twins/k10-drawings.README.txt records these dimensions and placements.
    for unit in ["mm", "in"] {
        let xml = text(&format!("k10-drawings.B.{unit}"));
        assert_eq!(
            Ipc2581.detect(xml.as_bytes(), None),
            board_model::Detection::Yes
        );
        let board = read(&xml).board;
        let close = |a: f64, b: f64| assert!((a - b).abs() <= 0.001, "{a} != {b}");
        close(board.thickness.unwrap(), 1.6);
        let part = board
            .components
            .iter()
            .find(|p| p.designator == "R2")
            .unwrap();
        close(part.at.x, 128.0);
        close(part.at.y, -110.0);
        close(part.rotation_deg, 30.0);
        let mut pads = 0;
        for item in &board.copper {
            if let board_model::CopperItem::Pad { size_x, size_y, .. } = item {
                close(*size_x, 1.0);
                close(*size_y, 0.6);
                pads += 1;
            }
        }
        assert_eq!(pads, 15);
    }
}

#[test]
fn damaged_revision_b_returns_an_error_without_panicking() {
    let xml = text("k10-drawings.B.mm");
    let damaged = [
        xml[..xml.len() - 20].to_string(),
        xml.replacen("</Profile>", "</Broken>", 1),
        xml.replacen("<Profile>", "<Profile>&unknown;", 1),
        xml.replacen("<Profile>", &format!("<Profile>{}", "<a>".repeat(64)), 1),
        xml.replacen("<PolyBegin x=\"160.0\"", "<PolyBegin x=\"NaN\"", 1),
    ];
    for broken in damaged {
        assert_ne!(broken, xml);
        let result = std::panic::catch_unwind(|| Ipc2581.read(broken.as_bytes()));
        assert!(result.is_ok(), "damaged XML panicked");
        assert!(result.unwrap().is_err(), "damaged XML was accepted");
    }
}

#[test]
fn revision_c_keeps_its_existing_text_notes() {
    let c = text("k10-drawings.C.mm");
    let without_attributes = c.replace("name=\"TEXT\"", "name=\"OTHER\"");
    let expected = read(&c);
    let actual = read(&without_attributes);
    assert_eq!(
        format!("{:?}", expected.board),
        format!("{:?}", actual.board)
    );
    assert_eq!(expected.notes, actual.notes);
}

#[test]
fn revision_b_layers_and_design_reading_keep_the_newer_paths() {
    let b = text("k10-drawings.B.mm");
    let layers = Ipc2581.layers(b.as_bytes()).unwrap();
    assert!(layers.iter().any(|l| l.name == "F.Cu"));
    let plain = read(&b);
    let design = Ipc2581
        .read_for_design(b.as_bytes(), &board_model::LayerMap::default())
        .unwrap();
    assert_eq!(
        format!("{:?}", plain.board.copper),
        format!("{:?}", design.board.copper)
    );
    assert!(design.board.graphics.len() > plain.board.graphics.len());
}
