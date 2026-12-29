#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Graphic, InputFormat, LayerKind, LayerMap, LayerPurpose, Side};
use ipc2581::Ipc2581;

const BOARD: &[u8] = include_bytes!("boards/k10-silkscreen.xml");

#[test]
fn explicit_courtyards_keep_exported_artwork_in_reads_and_designs() {
    // We relabel the CC0 export in memory; its README geometry stays the same.
    let xml = String::from_utf8(BOARD.to_vec())
        .unwrap()
        .replace("F.Silkscreen", "User.Artwork")
        .replace("layerFunction=\"SILKSCREEN\"", "layerFunction=\"DOCUMENT\"");
    let expected = Ipc2581.read(BOARD).unwrap();
    assert!(!expected.board.graphics.is_empty());
    for (role, side) in [
        ("courtyard", None),
        ("courtyard-top", Some(Side::Top)),
        ("courtyard-bottom", Some(Side::Bottom)),
    ] {
        let map = LayerMap::parse(&format!("User.Artwork={role}")).unwrap();
        for design in [false, true] {
            let out = if design {
                Ipc2581.read_for_design(xml.as_bytes(), &map)
            } else {
                Ipc2581.read_mapped(xml.as_bytes(), &map)
            }
            .unwrap();
            assert_eq!(out.board.copper, expected.board.copper);
            assert_eq!(out.board.outline, expected.board.outline);
            assert_eq!(out.board.thickness, expected.board.thickness);
            // A design keeps its own layers: the artwork moves to its courtyard of that side.
            let target = out
                .board
                .layers
                .iter()
                .position(|l| {
                    if design {
                        l.purpose == Some(LayerPurpose::Courtyard) && l.side == side
                    } else {
                        l.name == "User.Artwork"
                    }
                })
                .unwrap();
            let mut graphics = out.board.graphics.clone();
            let source = expected
                .board
                .layers
                .iter()
                .position(|l| l.name == "F.Silkscreen")
                .unwrap();
            for item in &mut graphics {
                let (Graphic::Line { layer, .. }
                | Graphic::Arc { layer, .. }
                | Graphic::Path { layer, .. }
                | Graphic::Area { layer, .. }) = item;
                assert_eq!(*layer, target);
                *layer = source;
            }
            assert_eq!(graphics, expected.board.graphics);
            let layer = &out.board.layers[target];
            assert_eq!(layer.kind, LayerKind::Other);
            assert_eq!(layer.purpose, Some(LayerPurpose::Courtyard));
            assert_eq!(layer.side, side);
            assert!(out.notes.iter().any(|n| n.message.contains("mapping")));
        }
    }
    let map = LayerMap::parse("User.Artwork=courtyard-top\nUser.Artwork=none").unwrap();
    assert!(Ipc2581
        .read_mapped(xml.as_bytes(), &map)
        .unwrap()
        .board
        .graphics
        .is_empty());
}
