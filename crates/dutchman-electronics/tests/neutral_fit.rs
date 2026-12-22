//! Fitted state, properties, and assembly variants of parts: from our CC0 Altium, KiCad, and
//! Circuit JSON boards into the neutral document, out through both writers, and read back. The
//! names and numbers come from the boards' README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "altium", feature = "kicad", feature = "tscircuit"))]
use board_model::{Board, InputFormat, Side, Variant, VariantValue};
use dutchman_board_core::{Budget, Note};
use dutchman_board_model as n;
use std::path::{Path, PathBuf};

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn kicad_board(name: &str) -> Board {
    let path = crates()
        .join("kicad-pcb/tests/boards")
        .join(name)
        .with_extension("kicad_pcb");
    kicad_pcb::KiCad
        .read(&std::fs::read(path).unwrap())
        .unwrap()
        .board
}

/// The Altium board of `variants-project`, with the variants of its project file.
fn altium_project() -> Board {
    let folder = crates().join("altium-pcbdoc/tests/boards/variants-project");
    let bytes = std::fs::read(folder.join("variants-board.PcbDoc")).unwrap();
    let mut board = altium_pcbdoc::Altium.read(&bytes).unwrap().board;
    let project = std::fs::read(folder.join("variants-project.PrjPcb")).unwrap();
    board.variants = altium_pcbdoc::project::read(&project).unwrap().variants;
    board
}

fn neutral(board: &Board) -> n::Document {
    board_neutral::convert(board, &[]).unwrap()
}

fn to_kicad(doc: &n::Document) -> (String, Board, Vec<Note>) {
    let out = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
    let back = kicad_pcb::KiCad.read(&out.bytes).unwrap().board;
    (String::from_utf8(out.bytes).unwrap(), back, out.notes)
}

fn to_circuit(doc: &n::Document) -> (Board, Vec<Note>) {
    let out = dutchman_board_format_tscircuit::encode(doc, &Budget::default(), false).unwrap();
    let back = tscircuit_json::CircuitJson.read(&out.bytes).unwrap().board;
    (back, out.notes)
}

fn lost(notes: &[Note], path: &str) -> bool {
    notes.iter().any(|note| {
        note.code == "target.feature_dropped" && note.field_paths.iter().any(|p| p == path)
    })
}

/// Designator, place, fitted state, and value of each part, by designator.
fn parts(board: &Board) -> Vec<(String, f64, f64, bool, String)> {
    let mut parts: Vec<_> = board
        .components
        .iter()
        .map(|c| {
            assert_eq!(c.side, Side::Top);
            (
                c.designator.clone(),
                c.at.x,
                c.at.y,
                c.fitted,
                c.comment.clone(),
            )
        })
        .collect();
    parts.sort_by(|a, b| a.0.cmp(&b.0));
    parts
}

fn same_parts(board: &Board, want: &[(&str, f64, f64, bool, &str)], label: &str) {
    let found = parts(board);
    assert_eq!(found.len(), want.len(), "{label}: {found:?}");
    for (found, want) in found.iter().zip(want) {
        assert_eq!(found.0, want.0, "{label}");
        assert!((found.1 - want.1).abs() <= 0.001, "{label}: {found:?}");
        assert!((found.2 - want.2).abs() <= 0.001, "{label}: {found:?}");
        assert_eq!(found.3, want.3, "{label}: {found:?}");
        assert_eq!(found.4, want.4, "{label}: {found:?}");
    }
}

/// README.txt of `variants-project`: R1 10k at (20, 15) and R2 4k7 at (30, 15); Lite does not
/// fit R2, and Alt gives R1 the value 22k.
#[test]
fn altium_variants_reach_kicad() {
    let source = altium_project();
    let doc = neutral(&source);
    let board = &doc.boards["board"];
    let id = |designator: &str| {
        let found = board
            .components
            .iter()
            .find(|c| c.1.designator == designator);
        found.unwrap().0.clone()
    };
    assert!(board.components.values().all(|c| c.fitted == Some(true)));
    assert_eq!(board.variants.len(), 2);
    let lite = &board.variants["variant-0"];
    assert_eq!(lite.name.as_deref(), Some("Lite"));
    assert_eq!(lite.overrides.len(), 1);
    assert_eq!(lite.overrides[&id("R2")].fitted, Some(false));
    assert_eq!(lite.overrides[&id("R2")].value, None);
    let alt = &board.variants["variant-1"];
    assert_eq!(alt.name.as_deref(), Some("Alt"));
    assert_eq!(alt.overrides.len(), 1);
    assert_eq!(alt.overrides[&id("R1")].fitted, None);
    assert_eq!(alt.overrides[&id("R1")].value.as_deref(), Some("22k"));
    assert!(!lost(&doc.notes, "/variants"));

    let (_, back, notes) = to_kicad(&doc);
    let want = [
        ("R1", 20.0, 15.0, true, "10k"),
        ("R2", 30.0, 15.0, true, "4k7"),
    ];
    same_parts(&back, &want, "KiCad");
    assert_eq!(
        back.variants,
        [
            Variant {
                name: "Lite".into(),
                not_fitted: vec!["R2".into()],
                ..Variant::default()
            },
            Variant {
                name: "Alt".into(),
                values: vec![VariantValue {
                    designator: "R1".into(),
                    comment: "22k".into(),
                }],
                ..Variant::default()
            },
        ]
    );
    assert!(!notes
        .iter()
        .flat_map(|note| &note.field_paths)
        .any(|p| p.contains("/variants") || p.ends_with("/fitted")));
}

#[test]
fn altium_variants_get_a_note_each_in_circuit_json() {
    let doc = neutral(&altium_project());
    let (back, notes) = to_circuit(&doc);
    // Circuit JSON keeps no value, which the writer notes.
    let want = [("R1", 20.0, 15.0, true, ""), ("R2", 30.0, 15.0, true, "")];
    same_parts(&back, &want, "Circuit JSON");
    assert!(back.variants.is_empty());
    for path in [
        "/boards/board/variants/variant-0",
        "/boards/board/variants/variant-1",
    ] {
        assert!(lost(&notes, path), "{path}");
    }
}

/// README.txt of `k10-dnp`: five 10k resistors, of which R2 is not populated. LITE leaves R1
/// out, gives it the value 1k, and fits R2.
#[test]
fn do_not_populate_survives_both_targets() {
    let source = kicad_board("k10-dnp");
    let places = [
        ("R1", 110.0, -110.0, true),
        ("R2", 120.0, -110.0, false),
        ("R3", 130.0, -110.0, true),
        ("R4", 140.0, -110.0, true),
        ("R5", 110.0, -120.0, true),
    ];
    let doc = neutral(&source);
    let (text, back, notes) = to_kicad(&doc);
    same_parts(
        &back,
        &places.map(|(name, x, y, fitted)| (name, x, y, fitted, "10k")),
        "KiCad",
    );
    assert_eq!(text.matches("(attr smd dnp)").count(), 1);
    assert!(!notes
        .iter()
        .flat_map(|note| &note.field_paths)
        .any(|p| p.ends_with("/fitted")));
    let lite = [Variant {
        name: "LITE".into(),
        not_fitted: vec!["R1".into()],
        fitted: vec!["R2".into()],
        values: vec![VariantValue {
            designator: "R1".into(),
            comment: "1k".into(),
        }],
    }];
    assert_eq!(back.variants, lite);

    let (back, notes) = to_circuit(&doc);
    same_parts(
        &back,
        &places.map(|(name, x, y, fitted)| (name, x, y, fitted, "")),
        "Circuit JSON",
    );
    assert!(lost(&notes, "/boards/board/variants/variant-0"));
}

/// The kinds that our Circuit JSON board names become properties, and hidden KiCad fields.
#[test]
fn source_kinds_become_properties_and_kicad_fields() {
    let path = crates().join("tscircuit-json/tests/boards/components.circuit.json");
    let mut source = tscircuit_json::CircuitJson
        .read(&std::fs::read(path).unwrap())
        .unwrap()
        .board;
    assert!(source
        .components
        .iter()
        .any(|c| c.source_kind == "simple_resistor"));
    // Only the parts are compared here, not the drawing.
    source.graphics.clear();
    let doc = neutral(&source);
    let (text, back, _) = to_kicad(&doc);
    let tree = kicad_pcb::sexpr::parse(&text).unwrap();
    let (_, circuit_notes) = to_circuit(&doc);
    for (i, part) in source.components.iter().enumerate() {
        let id = format!("component-{i}");
        let kept = doc.boards["board"].components[&id]
            .properties
            .get(board_neutral::SOURCE_KIND);
        assert_eq!(kept, Some(&part.source_kind), "{}", part.designator);
        let field = |footprint: &kicad_pcb::sexpr::Node, name: &str| {
            let found = footprint
                .children("property")
                .find(|p| p.str_at(0) == Some(name));
            found.and_then(|p| p.str_at(1)).map(str::to_string)
        };
        let footprint = tree
            .children("footprint")
            .find(|f| field(f, "Reference").as_deref() == Some(part.designator.as_str()))
            .unwrap();
        assert_eq!(field(footprint, "source_kind").as_ref(), kept);
        let path = format!("/boards/board/components/{id}/properties/source_kind");
        // A resistor or capacitor with a value is written as one, which keeps its kind.
        let typed = !part.comment.is_empty();
        assert_eq!(lost(&circuit_notes, &path), !typed, "{path}");
    }
    // The fields are hidden, so none of them is drawn.
    assert!(!back.texts.iter().any(|t| t.content.starts_with("simple_")));
}
