#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{
    map_board, settle_layers, Board, Graphic, Layer, LayerKind, LayerMap, LayerPurpose, Point, Side,
};

fn layer(name: &str, purpose: Option<LayerPurpose>) -> Layer {
    Layer {
        name: name.into(),
        kind: LayerKind::Other,
        side: Some(Side::Top),
        position: None,
        purpose,
        pair: None,
        counts: None,
    }
}

fn board() -> Board {
    Board {
        layers: vec![layer("Artwork", None), layer("Notes", None)],
        graphics: vec![Graphic::Line {
            layer: 0,
            from: Point { x: 1.0, y: 2.0 },
            to: Point { x: 3.0, y: 4.0 },
            width: 0.15,
            owner: None,
        }],
        ..Board::default()
    }
}

#[test]
fn courtyard_destinations_keep_drawings_and_assign_the_requested_side() {
    for (role, side) in [
        ("courtyard", None),
        ("courtyard-top", Some(Side::Top)),
        ("courtyard-bottom", Some(Side::Bottom)),
    ] {
        let mut out = board();
        let map = LayerMap::parse(&format!("Artwork={role}")).unwrap();
        assert!(map.draws(&out.layers[0]));
        let mut notes = Vec::new();
        let mapped = map_board(&mut out, &[], &map, &mut notes).unwrap();
        assert_eq!(out.graphics, board().graphics);
        assert_eq!(out.layers[0].kind, LayerKind::Other);
        assert_eq!(out.layers[0].purpose, Some(LayerPurpose::Courtyard));
        assert_eq!(out.layers[0].side, side);
        settle_layers(&mut out, &mapped, &mut notes).unwrap();
        // An unrelated drawing layer is not a courtyard destination.
        assert_eq!(&out.layers[..2], board().layers);
        assert_eq!(out.layers[2].purpose, Some(LayerPurpose::Courtyard));
        assert_eq!(out.layers[2].side, side);
        assert_eq!(out.layers[2].name, role);
        assert!(matches!(out.graphics[0], Graphic::Line { layer: 2, .. }));
        assert!(!notes.iter().any(|n| n.message.contains("omitted")));
    }
}

#[test]
fn omission_still_wins_over_an_existing_courtyard_purpose() {
    let mut out = board();
    out.layers[0].purpose = Some(LayerPurpose::Courtyard);
    let map = LayerMap::parse("purpose:Courtyard=courtyard-bottom\nArtwork=none").unwrap();
    assert!(!map.draws(&out.layers[0]));
    let mapped = map_board(&mut out, &[], &map, &mut Vec::new()).unwrap();
    assert!(mapped.retained_drawings.is_empty());
    assert!(out.graphics.is_empty());
}

#[test]
fn courtyard_identity_and_empty_mappings_preserve_the_board() {
    let mut plain = board();
    map_board(&mut plain, &[], &LayerMap::default(), &mut Vec::new()).unwrap();
    assert_eq!(plain, board());
    plain.layers[0].purpose = Some(LayerPurpose::Courtyard);
    let original = plain.clone();
    let map = LayerMap::parse("Artwork=courtyard-top").unwrap();
    let mapped = map_board(&mut plain, &[], &map, &mut Vec::new()).unwrap();
    settle_layers(&mut plain, &mapped, &mut Vec::new()).unwrap();
    assert_eq!(plain, original);
}
