#![allow(clippy::unwrap_used)]
#[path = "layer_list.rs"]
mod snippets;
use board_model::{InputFormat, LayerKind, LayerMap};
use eagle_brd::Eagle;
#[test]
fn names_values_can_be_dropped_and_documentation_drawn() {
    let xml = snippets::xml();
    let map = LayerMap::parse(
        "tNames=none\nbNames=none\ntValues=none\nbValues=none\nDocument=silkscreen-top",
    )
    .unwrap();
    let out = Eagle.read_mapped(xml.as_bytes(), &map).unwrap();
    assert!(out.board.texts.is_empty());
    assert_eq!(out.board.graphics.len(), 1);
    let doc = out
        .board
        .layers
        .iter()
        .find(|l| l.name == "Document")
        .unwrap();
    assert_eq!(doc.kind, LayerKind::Silkscreen);
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("text on layer 25")));
}
