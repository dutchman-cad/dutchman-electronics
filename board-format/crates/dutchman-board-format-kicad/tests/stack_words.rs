//! The words of the stack: core or prepreg, and the colors of the solder mask and silkscreen.
//! The written lines are compared with `data/k10-stack-words.kicad_pcb`, which KiCad 10.0.9 saved.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note};
use dutchman_board_format_kicad::encode;
use serde_json::{json, Value};

/// A board with two copper layers, both masks and silkscreens, and a stack of
/// 0.01 + 0.035 + 1.51 + 0.035 + 0.01 = 1.6 mm. Nothing is drawn on a silkscreen.
fn plain() -> Value {
    let line = |a: [f64; 2], b: [f64; 2]| json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}});
    json!({"format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{"b":{
        "boundary":[{"outer":[line([0.0, 0.0], [20.0, 0.0]), line([20.0, 0.0], [20.0, 10.0]),
            line([20.0, 10.0], [0.0, 10.0]), line([0.0, 10.0], [0.0, 0.0])]}],
        "layers":{
            "top":{"kind":"copper","side":"top"},
            "bot":{"kind":"copper","side":"bottom"},
            "tm":{"kind":"solder_mask","side":"top"},
            "bm":{"kind":"solder_mask","side":"bottom"},
            "ts":{"kind":"silkscreen","side":"top"},
            "bs":{"kind":"silkscreen","side":"bottom"}
        },
        "stackup":{"nominal_thickness":1.6,"strata":[
            {"id":"s0","layer":"tm","thickness":0.01},
            {"id":"s1","layer":"top","thickness":0.035},
            {"id":"s2","thickness":1.51,"dielectric_type":"core"},
            {"id":"s3","layer":"bot","thickness":0.035},
            {"id":"s4","layer":"bm","thickness":0.01}
        ]}
    }}})
}

fn written(change: impl FnOnce(&mut Value)) -> (String, Vec<Note>) {
    let mut value = plain();
    change(&mut value["boards"]["b"]);
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    (String::from_utf8(encoded.bytes).unwrap(), encoded.notes)
}

fn paths(notes: &[Note]) -> Vec<&str> {
    let mut paths: Vec<&str> = notes
        .iter()
        .flat_map(|n| n.field_paths.iter().map(String::as_str))
        .collect();
    paths.sort_unstable();
    paths
}

/// Text without the differences of spacing.
fn packed(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace(" )", ")")
}

#[test]
fn each_word_is_written_where_kicad_saves_it() {
    let (text, notes) = written(|board| {
        board["appearance"] = json!({
            "solder_mask":{"top":{"source":"#33CC99CC"},"bottom":{"source":"Matte Black"}},
            "silkscreen":{
                "top":{"source":"White","rgba":[0.984313725490196,0.984313725490196,
                    0.984313725490196,1.0]},
                "bottom":{"source":"#FF8800"}}});
    });
    let saved = packed(include_str!("data/k10-stack-words.kicad_pcb"));
    let text = packed(&text);
    // The lines of the silkscreens have no thickness, so they are the saved ones in full.
    for line in [
        "(layer \"F.SilkS\" (type \"Top Silk Screen\") (color \"White\")",
        "(layer \"B.SilkS\" (type \"Bottom Silk Screen\") (color \"#FF8800\"))",
    ] {
        assert!(text.contains(line), "{line}: {text}");
        assert!(saved.contains(line), "{line}");
    }
    assert!(text.contains(
        "(layer \"F.Mask\" (type \"Top Solder Mask\") (color \"#33CC99CC\") (thickness 0.01))"
    ));
    assert!(text.contains(
        "(layer \"B.Mask\" (type \"Bottom Solder Mask\") (color \"Matte Black\") (thickness 0.01))"
    ));
    assert!(text.contains("(layer \"dielectric 1\" (type \"core\") (thickness 1.51))"));
    assert!(saved.contains("(type \"core\")"));
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_color_that_no_word_gives_is_noted() {
    let (text, notes) = written(|board| {
        board["appearance"] = json!({
            "solder_mask":{"top":{"source":"Green","rgba":[0.0,0.4,0.0,1.0]},
                "bottom":{"rgba":[1.0,0.0,0.0,1.0]}},
            "surface_finish":{"source":"ENIG"},
            "board_edge":{"source":"FR4"}});
    });
    // A color that no word gives is written by its numbers.
    assert!(text.contains("(color \"#006600FF\")"), "{text}");
    assert!(text.contains("(color \"#FF0000FF\")"), "{text}");
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/appearance/board_edge",
            "/boards/b/appearance/solder_mask/top/source",
            "/boards/b/appearance/surface_finish"
        ]
    );
}

#[test]
fn a_name_without_numbers_is_written_as_kicad_spells_it() {
    let (text, notes) = written(|board| {
        board["appearance"] = json!({"solder_mask":{"top":{"source":"red"}}});
    });
    assert!(text.contains("(color \"Red\")"), "{text}");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_color_without_a_stack_is_noted() {
    let (text, notes) = written(|board| {
        // A sheet of unknown thickness leaves the whole physical stack out.
        board["stackup"]["strata"] = json!([{"id":"s2"}]);
        board["appearance"] = json!({"solder_mask":{"top":{"source":"Red"}}});
    });
    assert!(!text.contains("(color "));
    assert!(paths(&notes).contains(&"/boards/b/appearance/solder_mask/top"));
}

#[test]
fn a_type_that_kicad_cannot_hold_is_noted() {
    // Two dielectrics that touch are one KiCad layer, which has one type.
    let (text, notes) = written(|board| {
        board["stackup"]["strata"] = json!([
            {"id":"s0","layer":"tm","thickness":0.01},
            {"id":"s1","layer":"top","thickness":0.035},
            {"id":"s2","thickness":0.5,"material":"A","dielectric_type":"prepreg"},
            {"id":"s3","thickness":1.01,"material":"B","dielectric_type":"core"},
            {"id":"s4","layer":"bot","thickness":0.035},
            {"id":"s5","layer":"bm","thickness":0.01}
        ]);
    });
    assert_eq!(text.matches("(type \"prepreg\")").count(), 1);
    assert!(!text.contains("(type \"core\")"));
    assert!(paths(&notes).contains(&"/boards/b/stackup/strata/3/dielectric_type"));
}
