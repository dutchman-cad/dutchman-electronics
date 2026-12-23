//! The footprint name of a part, from `footprinter_string` of its `cad_component`, or else from
//! `metadata.kicad_footprint.footprintName` of its `pcb_component`.
//!
//! The elements are written by hand with the field names of
//! `third_party/circuit-json/src/common/kicadFootprintMetadata.ts`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::InputFormat;
use tscircuit_json::CircuitJson;

/// Reads a board with the part R1, whose `pcb_component` has the fields `metadata`, and then
/// the elements `more`. Returns the footprint name of R1.
fn footprint(metadata: &str, more: &str) -> String {
    let json = format!(
        r#"[{{"type":"pcb_board","width":40,"height":40,"center":{{"x":0,"y":0}},"num_layers":2}},
        {{"type":"source_component","source_component_id":"s1","name":"R1"}},
        {{"type":"pcb_component","pcb_component_id":"p1","source_component_id":"s1",
        "center":{{"x":10,"y":10}},"layer":"top"{metadata}}}{more}]"#
    );
    let read = CircuitJson.read(json.as_bytes()).unwrap();
    let [part] = &read.board.components[..] else {
        panic!("one part: {:?}", read.board.components);
    };
    assert_eq!(part.designator, "R1");
    part.footprint.clone()
}

const METADATA: &str =
    r#","metadata":{"kicad_footprint":{"footprintName":"Lib:\"0,1µF\" \\ 封装"}}"#;

#[test]
fn the_name_in_the_metadata_is_read_as_it_is() {
    assert_eq!(
        footprint(METADATA, ""),
        "Lib:\"0,1\u{b5}F\" \\ \u{5c01}\u{88c5}"
    );
}

#[test]
fn the_footprinter_string_comes_first() {
    let body = r#",{"type":"cad_component","cad_component_id":"c1","pcb_component_id":"p1",
        "source_component_id":"s1","footprinter_string":"res0603",
        "position":{"x":10,"y":10,"z":0.8}}"#;
    assert_eq!(footprint(METADATA, body), "res0603");
}

#[test]
fn a_part_without_a_name_has_none() {
    for metadata in [
        "",
        r#","metadata":null"#,
        r#","metadata":{"kicad_footprint":{}}"#,
        r#","metadata":{"kicad_footprint":{"footprintName":7}}"#,
    ] {
        assert_eq!(footprint(metadata, ""), "", "{metadata}");
    }
}
