//! Dielectrics that touch are written as the sublayers of one KiCad dielectric, and the written
//! board reads back with the same heights. The sheets are 0.11, 0.13, and 0.17 mm, and they stand
//! in place of the first 0.1 mm dielectric of `six-layer-board.json`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]
use board_model::{Board, LayerKind};
use dutchman_board_core::Budget;
use dutchman_board_model::Document;
use serde_json::{json, Value};

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

/// The written board, with the first dielectric as `sheets`.
fn written(sheets: &[Value]) -> Vec<u8> {
    let mut doc: Value = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/six-layer-board.json"
    ))
    .unwrap();
    let board = doc["boards"]
        .as_object_mut()
        .unwrap()
        .values_mut()
        .next()
        .unwrap();
    let first = board["stackup"]["strata"]
        .as_array()
        .unwrap()
        .iter()
        .position(|s| s["layer"].is_null())
        .unwrap();
    // The sheets are 0.41 mm in place of 0.1 mm.
    board["stackup"]["nominal_thickness"] = json!(1.91);
    board["stackup"]["strata"]
        .as_array_mut()
        .unwrap()
        .splice(first..=first, sheets.iter().cloned());
    let doc: Document = serde_json::from_value(doc).unwrap();
    dutchman_board_format_kicad::encode(&doc, &Budget::default(), false)
        .unwrap()
        .bytes
}

fn read(bytes: &[u8]) -> Board {
    kicad_pcb::read_with(bytes, &Default::default())
        .unwrap()
        .board
}

/// The numbers of k10-sublayers.README.txt, and of the board it was made from.
#[test]
fn a_saved_board_keeps_each_sheet_through_the_neutral_document() {
    let source = read(include_bytes!(
        "../../../board-format/crates/dutchman-board-format-kicad/tests/data/k10-sublayers.kicad_pcb"
    ));
    let sheets: Vec<_> = source
        .strata
        .iter()
        .filter(|s| s.name == "dielectric 1")
        .collect();
    let wanted = [
        (0.11, "MatA", 4.1, 0.011),
        (0.13, "MatB", 3.3, 0.013),
        (0.17, "MatC", 3.7, 0.017),
    ];
    assert_eq!(sheets.len(), wanted.len());
    for (sheet, (thickness, material, constant, tangent)) in sheets.iter().zip(wanted) {
        assert!(near(sheet.thickness, thickness), "{sheet:?}");
        assert_eq!(sheet.material.as_deref(), Some(material));
        assert!(near(sheet.dielectric_constant.unwrap(), constant));
        assert!(near(sheet.loss_tangent.unwrap(), tangent));
    }
    assert_eq!(source.strata.len(), 11);
    assert_eq!(source.strata[1].finish.as_deref(), Some("None"));
    assert_eq!(source.strata[9].finish.as_deref(), Some("None"));
    assert_eq!(source.strata[10].finish, None);

    let doc = board_neutral::convert(&source, &[]).unwrap();
    let neutral = &doc.boards["board"].stackup.as_ref().unwrap().strata;
    assert_eq!(neutral.len(), 11);
    assert!(near(neutral[3].thickness.unwrap(), 0.13));
    assert!(near(neutral[3].loss_tangent.unwrap(), 0.013));
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let lost: Vec<_> = written
        .notes
        .iter()
        .flat_map(|n| &n.field_paths)
        .filter(|p| p.contains("/strata/"))
        .collect();
    assert!(lost.is_empty(), "{lost:?}");
    let back = read(&written.bytes);
    // The two files list their layers in another order, so we compare the names of the layers.
    let sheets = |board: &Board| -> Vec<_> {
        let mut sheets = board.strata.clone();
        let names: Vec<_> = sheets
            .iter_mut()
            .map(|s| s.layer.take().map(|i| board.layers[i].name.clone()))
            .collect();
        sheets.into_iter().zip(names).collect()
    };
    assert_eq!(sheets(&back), sheets(&source));
}

#[test]
fn sublayers_read_back_with_the_height_of_each() {
    let bytes = written(&[
        json!({"id":"sheet1","thickness":0.11,"material":"MatA","dielectric_constant":4.1,
            "loss_tangent":0.011}),
        json!({"id":"sheet2","thickness":0.13,"material":"MatB","dielectric_constant":3.3,
            "loss_tangent":0.013}),
        json!({"id":"sheet3","thickness":0.17,"material":"MatC","dielectric_constant":3.7,
            "loss_tangent":0.017}),
    ]);
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert_eq!(
        text.matches(" addsublayer (thickness ").count(),
        2,
        "{text}"
    );
    let board = read(&bytes);
    // 1.6 mm, and 0.11 + 0.13 + 0.17 mm in place of 0.1 mm.
    assert!(
        near(board.thickness.unwrap(), 1.91),
        "{:?}",
        board.thickness
    );
    let inner = board
        .layers
        .iter()
        .find(|l| l.kind == LayerKind::Copper && l.name == "In1.Cu")
        .unwrap();
    // The top of In1.Cu lies under the three sheets.
    let position = inner.position.unwrap();
    assert!(near(position.depth, 0.41), "{position:?}");
}
