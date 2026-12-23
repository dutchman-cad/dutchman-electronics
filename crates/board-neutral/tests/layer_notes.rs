//! Which notes about the purpose of a layer are true of a KiCad board made from it.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Board, Contour, Graphic, InputFormat, Layer, LayerKind, LayerPurpose, Outline, Point, Segment,
};

fn layer(name: &str, kind: LayerKind, purpose: LayerPurpose) -> Layer {
    Layer {
        name: name.into(),
        kind,
        side: None,
        position: None,
        purpose: Some(purpose),
        pair: None,
        counts: None,
    }
}

fn outline() -> Outline {
    let p = |x, y| Point { x, y };
    let corners = [p(0.0, 0.0), p(20.0, 0.0), p(20.0, 20.0), p(0.0, 20.0)];
    let next = corners.iter().cycle().skip(1);
    Outline {
        outer: Contour {
            segments: corners
                .iter()
                .zip(next)
                .map(|(from, to)| Segment::Line {
                    from: *from,
                    to: *to,
                })
                .collect(),
        },
        cutouts: Vec::new(),
    }
}

fn line(layer: usize) -> Graphic {
    Graphic::Line {
        layer,
        from: Point { x: 0.0, y: 0.0 },
        to: Point { x: 1.0, y: 0.0 },
        width: 0.1,
        owner: None,
    }
}

/// The layers of the board's document whose purpose a note says is lost, and of those, the ones
/// whose note stays in the report of a KiCad board.
fn noted(board: &Board) -> (Vec<String>, Vec<String>) {
    let document = board_neutral::convert(board, &[]).unwrap();
    let notes = document
        .notes
        .iter()
        .filter(|n| n.message.contains("its purpose ("));
    let paths = |all: bool| {
        notes
            .clone()
            .filter(|n| all || !board_neutral::kicad_keeps_purpose(board, n))
            .flat_map(|n| n.field_paths.clone())
            .collect()
    };
    (paths(true), paths(false))
}

/// KiCad's layers of notes keep their purpose, as they stay the same layers, drawn on or not.
#[test]
fn kicads_own_layers_lose_no_purpose() {
    let text = "(kicad_pcb (version 20241229) (generator \"pcbnew\") (generator_version \"9.0\")\n\
        (general (thickness 1.6))\n\
        (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (17 \"Dwgs.User\" user)\n\
          (19 \"Cmts.User\" user) (21 \"Eco1.User\" user) (23 \"Eco2.User\" user)\n\
          (27 \"Margin\" user) (25 \"Edge.Cuts\" user))\n\
        (gr_line (start 1 1) (end 5 1) (stroke (width 0.1) (type default)) (layer \"Cmts.User\"))\n\
        (gr_rect (start 0 0) (end 40 30) (stroke (width 0.1) (type default)) (fill no)\n\
          (layer \"Edge.Cuts\")))\n";
    let board = kicad_pcb::KiCad.read(text.as_bytes()).unwrap().board;
    let (all, kept) = noted(&board);
    assert_eq!(all.len(), 5, "{all:?}");
    assert!(kept.is_empty(), "{kept:?}");
}

/// A layer that holds nothing has nothing to check, and KiCad has the centers of the parts in
/// their footprints. A layer of names or values that holds some has no layer of its own in KiCad.
#[test]
fn only_a_layer_whose_purpose_is_really_gone_is_noted() {
    let board = Board {
        outline: outline(),
        layers: vec![
            layer("tOrigins", LayerKind::Other, LayerPurpose::ComponentCenter),
            layer("tNames", LayerKind::Silkscreen, LayerPurpose::Designator),
            layer("bNames", LayerKind::Silkscreen, LayerPurpose::Designator),
            layer("tValues", LayerKind::Silkscreen, LayerPurpose::Value),
            layer("Drawings", LayerKind::Other, LayerPurpose::Coating),
        ],
        graphics: vec![line(0), line(1), line(4)],
        ..Board::default()
    };
    let (all, kept) = noted(&board);
    assert_eq!(all.len(), 5, "{all:?}");
    assert_eq!(kept, ["/layers/1", "/layers/4"]);
}
