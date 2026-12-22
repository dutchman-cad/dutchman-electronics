//! Via spans and pad nets written as Circuit JSON and read back within 0.001 mm. The numbers
//! are those of two hand-made examples, listed in `board-format/examples/README.md`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "tscircuit")]
use board_model::{Board, CopperItem, InputFormat};
use dutchman_board_core::Budget;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn read_back(document: &dutchman_board_model::Document) -> Board {
    let written =
        dutchman_board_format_tscircuit::encode(document, &Budget::default(), false).unwrap();
    let read = tscircuit_json::CircuitJson.read(&written.bytes).unwrap();
    assert!(
        !read
            .notes
            .iter()
            .any(|n| n.message.contains("pcb_via") || n.message.contains("drill layer")),
        "{:?}",
        read.notes
    );
    read.board
}

fn example(bytes: &[u8]) -> dutchman_board_model::Document {
    dutchman_board_format_neutral::decode(bytes, &Budget::default())
        .unwrap()
        .document
}

#[test]
fn blind_and_buried_vias_keep_place_size_net_and_span() {
    let board = read_back(&example(include_bytes!(
        "../../../board-format/examples/valid/four-layer-vias.json"
    )));
    let vias: Vec<_> = board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                at,
                diameter,
                drill,
                net,
                layers: Some((from, to)),
                ..
            } => Some((
                *at,
                *diameter,
                *drill,
                net.as_deref(),
                board.layers[*from].name.as_str(),
                board.layers[*to].name.as_str(),
            )),
            _ => None,
        })
        .collect();
    let expected = [
        (130.0, -115.0, 0.8, 0.4, "top", "inner1"),
        (135.0, -115.0, 0.8, 0.4, "inner1", "inner2"),
        (130.0, -150.0, 0.5, 0.2, "top", "inner1"),
    ];
    assert_eq!(board.copper.len(), expected.len());
    assert_eq!(vias.len(), expected.len());
    for (x, y, size, hole, first, last) in expected {
        assert!(
            vias.iter().any(|(at, diameter, drill, net, from, to)| {
                near(at.x, x)
                    && near(at.y, y)
                    && near(*diameter, size)
                    && near(*drill, hole)
                    && *net == Some("SIG")
                    && (*from, *to) == (first, last)
            }),
            "({x}, {y}): {vias:?}"
        );
    }
}

#[test]
fn a_pad_without_a_number_keeps_its_net() {
    let mut document = example(include_bytes!(
        "../../../board-format/examples/valid/tscircuit-connectivity.json"
    ));
    let board = document.boards.get_mut("b").unwrap();
    for pad in board.footprints.get_mut("fp").unwrap().pads.values_mut() {
        pad.number = None;
    }
    let board = read_back(&document);
    // The surface pad is at (-11, 0) and the plated one at (-9, 0).
    for x in [-11.0, -9.0] {
        assert!(
            board.copper.iter().any(|c| matches!(c,
                CopperItem::Pad { at, net, owner, .. }
                if near(at.x, x) && near(at.y, 0.0)
                    && net.as_deref() == Some("SIGNAL") && owner.as_deref() == Some("R1"))),
            "{x}: {:?}",
            board.copper
        );
    }
}
