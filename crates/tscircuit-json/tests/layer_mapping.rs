use board_model::{CopperItem, Graphic, InputFormat, LayerKind, LayerMap, Side};
use tscircuit_json::CircuitJson;
const BOARD: &[u8] = include_bytes!("boards/feature-sweep/feature-sweep.circuit.json");
fn layer(g: &Graphic) -> usize {
    match g {
        Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Area { layer, .. }
        | Graphic::Path { layer, .. } => *layer,
    }
}
#[test]
fn empty_mapping_preserves_every_field() {
    assert_eq!(
        CircuitJson.read(BOARD).unwrap(),
        CircuitJson
            .read_mapped(BOARD, &LayerMap::default())
            .unwrap()
    );
}
#[test]
fn silk_can_be_omitted_or_moved() {
    let plain = CircuitJson.read(BOARD).unwrap();
    assert!(plain
        .board
        .graphics
        .iter()
        .any(|g| plain.board.layers[layer(g)].kind == LayerKind::Silkscreen));
    for (role, kind, side) in [
        ("left-out", LayerKind::Other, None),
        ("copper-1", LayerKind::Copper, Some(Side::Top)),
        (
            "silkscreen-bottom",
            LayerKind::Silkscreen,
            Some(Side::Bottom),
        ),
    ] {
        let out = CircuitJson
            .read_mapped(
                BOARD,
                &LayerMap::parse(&format!("silkscreen-top={role}")).unwrap(),
            )
            .unwrap();
        let i = out
            .board
            .layers
            .iter()
            .position(|l| l.name == "silkscreen-top")
            .unwrap();
        assert_eq!(out.board.layers[i].kind, kind);
        assert_eq!(out.board.layers[i].side, side);
        assert_eq!(
            out.board.graphics.iter().any(|g| layer(g) == i),
            role != "left-out"
        );
    }
}
#[test]
fn inner_pour_is_removed_and_unknown_names_list_choices() {
    let bytes = BOARD;
    let out = CircuitJson
        .read_mapped(bytes, &LayerMap::parse("inner1=left-out").unwrap())
        .unwrap();
    assert!(!out.board.copper.iter().any(
        |c| matches!(c, CopperItem::Region {layer,..} if out.board.layers[*layer].name == "inner1")
    ));
    let error = CircuitJson
        .read_mapped(BOARD, &LayerMap::parse("missing=none").unwrap())
        .unwrap_err()
        .to_string();
    assert!(error.contains("no layer named missing"));
    assert!(error.contains("silkscreen-top"));
}
