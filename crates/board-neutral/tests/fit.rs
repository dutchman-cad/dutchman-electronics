//! What the adapter does with a variant that names no part, or contradicts itself. The parts are
//! those of `variants-project`, whose README.txt gives R1 (10k) and R2 (4k7).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Board, InputFormat, Variant, VariantValue};
use dutchman_board_model::Document;
use std::path::Path;

fn board() -> Board {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../altium-pcbdoc/tests/boards/variants-project/variants-board.PcbDoc");
    altium_pcbdoc::Altium
        .read(&std::fs::read(path).unwrap())
        .unwrap()
        .board
}

fn convert(board: &Board) -> Document {
    board_neutral::convert(board, &[]).unwrap()
}

fn noted(doc: &Document, path: &str) -> bool {
    let mut paths = doc.notes.iter().flat_map(|n| &n.field_paths);
    paths.any(|p| p == path)
}

#[test]
fn contradictions_and_unknown_parts_get_a_note_at_their_place() {
    let mut source = board();
    let value = |designator: &str, comment: &str| VariantValue {
        designator: designator.into(),
        comment: comment.into(),
    };
    source.variants = vec![Variant {
        name: "Odd".into(),
        not_fitted: vec!["R1".into(), "R9".into()],
        fitted: vec!["R1".into(), "R2".into(), "R8".into()],
        values: vec![value("R2", "1k"), value("R7", "2k"), value("R2", "3k")],
    }];
    let doc = convert(&source);
    let overrides = &doc.boards["board"].variants["variant-0"].overrides;
    let of = |designator: &str| {
        let i = source
            .components
            .iter()
            .position(|c| c.designator == designator);
        &overrides[&format!("component-{}", i.unwrap())]
    };
    assert_eq!(overrides.len(), 2);
    assert_eq!(of("R1").fitted, Some(false));
    assert_eq!(of("R2").fitted, Some(true));
    assert_eq!(of("R2").value.as_deref(), Some("3k"));
    for path in [
        "/variants/0/not_fitted/1",
        "/variants/0/fitted/0",
        "/variants/0/fitted/2",
        "/variants/0/values/0",
        "/variants/0/values/1",
    ] {
        assert!(noted(&doc, path), "{path}");
    }
    assert!(!noted(&doc, "/variants/0/not_fitted/0"));
    assert!(!noted(&doc, "/variants/0/values/2"));
}

#[test]
fn a_part_that_is_not_fitted_needs_no_note() {
    let mut source = board();
    for part in &mut source.components {
        part.models.clear();
        part.height = None;
        part.fitted = part.designator != "R2";
        part.source_kind = "simple_resistor".into();
    }
    let doc = convert(&source);
    for part in doc.boards["board"].components.values() {
        assert_eq!(part.fitted, Some(part.designator != "R2"));
        assert_eq!(
            part.properties[board_neutral::SOURCE_KIND],
            "simple_resistor"
        );
    }
    for i in 0..source.components.len() {
        assert!(!noted(&doc, &format!("/components/{i}")));
    }
}
