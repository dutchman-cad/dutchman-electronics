//! A six-layer board written as KiCad reads back with its stack, inner tracks, vias, and plane.
//! The numbers are those of `six-layer-board.json` in the neutral examples README.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(feature = "kicad")]
use board_model::{Board, CopperItem, LayerKind, Point};
use dutchman_board_core::Budget;
use dutchman_board_model::{Document, ViaType};

const NAMES: [&str; 6] = ["F.Cu", "In1.Cu", "In2.Cu", "In3.Cu", "In4.Cu", "B.Cu"];

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn at(p: &Point, x: f64, y: f64) -> bool {
    near(p.x, x) && near(p.y, y)
}

fn written() -> Vec<u8> {
    let doc: Document = serde_json::from_str(include_str!(
        "../../../board-format/examples/valid/six-layer-board.json"
    ))
    .unwrap();
    dutchman_board_format_kicad::encode(&doc, &Budget::default(), false)
        .unwrap()
        .bytes
}

fn read_back() -> Board {
    kicad_pcb::read_with(&written(), &Default::default())
        .unwrap()
        .board
}

#[test]
fn the_stack_survives_readback() {
    let board = read_back();
    assert!(near(board.thickness.unwrap(), 1.6));
    let copper: Vec<_> = board
        .layers
        .iter()
        .filter(|l| l.kind == LayerKind::Copper && l.name != "*.Cu")
        .collect();
    assert_eq!(copper.len(), 6);
    // Depth of each layer's top below the laminate, and its thickness.
    for (name, depth, thickness) in [
        ("F.Cu", -0.035, 0.035),
        ("In1.Cu", 0.1, 0.0175),
        ("In2.Cu", 0.5175, 0.0175),
        ("In3.Cu", 0.995, 0.0175),
        ("In4.Cu", 1.4125, 0.0175),
        ("B.Cu", 1.53, 0.035),
    ] {
        let layer = copper.iter().find(|l| l.name == name).unwrap();
        let position = layer.position.unwrap();
        assert!(near(position.depth, depth), "{name}: {position:?}");
        assert!(near(position.thickness, thickness), "{name}: {position:?}");
    }
}

#[test]
fn inner_tracks_and_the_plane_survive_readback() {
    let board = read_back();
    let mut tracks = 0;
    let mut planes = 0;
    for item in &board.copper {
        match item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            } => {
                tracks += 1;
                let (name, start, end, wide) = match net.as_deref() {
                    Some("SIG") => ("In3.Cu", (5.0, 12.0), (35.0, 12.0), 0.25),
                    Some("VCC") => ("In4.Cu", (5.0, 16.0), (5.0, 22.0), 0.4),
                    other => panic!("unexpected net {other:?}"),
                };
                assert_eq!(board.layers[*layer].name, name);
                assert!(at(from, start.0, start.1), "{from:?}");
                assert!(at(to, end.0, end.1), "{to:?}");
                assert!(near(*width, wide));
            }
            CopperItem::Region {
                layer,
                contour,
                holes,
                net,
            } => {
                planes += 1;
                assert_eq!(board.layers[*layer].name, "In1.Cu");
                assert_eq!(net.as_deref(), Some("GND"));
                assert!(holes.is_empty());
                assert_eq!(contour.segments.len(), 4);
                for (x, y) in [(5.0, 2.0), (35.0, 2.0), (35.0, 8.0), (5.0, 8.0)] {
                    assert!(contour.segments.iter().any(|s| matches!(s,
                        board_model::Segment::Line { from, .. } if at(from, x, y))));
                }
            }
            _ => {}
        }
    }
    assert_eq!((tracks, planes), (2, 1));
}

#[test]
fn vias_of_every_span_survive_readback() {
    let board = read_back();
    let vias: Vec<_> = board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Via {
                at,
                diameter,
                drill,
                net,
                layers,
                ..
            } => Some((at, *diameter, *drill, net.as_deref(), *layers)),
            _ => None,
        })
        .collect();
    assert_eq!(vias.len(), 4);
    for (x, size, bore, net, span) in [
        // The reader gives a through via no span.
        (10.0, 0.8, 0.4, "GND", None),
        (15.0, 0.8, 0.4, "SIG", Some((0, 2))),
        (20.0, 0.8, 0.4, "GND", Some((1, 4))),
        (25.0, 0.5, 0.2, "VCC", Some((4, 5))),
    ] {
        let found = vias.iter().find(|(p, ..)| at(p, x, 25.0)).unwrap();
        assert!(near(found.1, size) && near(found.2, bore), "via at {x}");
        assert_eq!(found.3, Some(net), "via at {x}");
        let mut names = found
            .4
            .map(|(a, b)| [a, b].map(|l| board.layers[l].name.as_str()));
        let mut wanted = span.map(|(a, b): (usize, usize)| [NAMES[a], NAMES[b]]);
        for ends in [&mut names, &mut wanted].into_iter().flatten() {
            ends.sort_unstable();
        }
        assert_eq!(names, wanted, "via at {x}");
    }
}

#[test]
fn each_via_keeps_its_kind_in_the_file_and_its_span_in_the_document() {
    // The word that KiCad has for each kind, by the x of the via.
    let text = String::from_utf8(written()).unwrap();
    let tree = kicad_pcb::sexpr::parse(&text).unwrap();
    let words: Vec<_> = tree
        .children("via")
        .map(|via| {
            let word = ["blind", "buried", "micro"]
                .into_iter()
                .find(|word| via.has_flag(word));
            (via.child("at").unwrap().num(0).unwrap(), word)
        })
        .collect();
    let back = board_neutral::convert(&read_back(), &[]).unwrap();
    let vias = &back.boards["board"].vias;
    assert_eq!((words.len(), vias.len()), (4, 4));
    for (x, word, kind) in [
        (10.0, None, ViaType::Through),
        (15.0, Some("blind"), ViaType::Blind),
        (20.0, Some("buried"), ViaType::Buried),
        // The board model has only the span, so a microvia ends as a blind via.
        (25.0, Some("micro"), ViaType::Blind),
    ] {
        assert!(words.iter().any(|w| near(w.0, x) && w.1 == word), "{x}");
        let via = vias.values().find(|v| near(v.position.x, x)).unwrap();
        assert!(near(via.position.y, 25.0));
        assert_eq!(via.via_type, kind, "via at {x}");
    }
}
