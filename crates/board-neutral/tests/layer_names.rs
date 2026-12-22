//! Copper layers with crossed, repeated, and empty names stay apart in the neutral document and in
//! the written KiCad and Circuit JSON files. We change the layer names of our own four-layer
//! boards in memory; the numbers are those of the boards' README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::InputFormat;
use dutchman_board_core::Budget;
use dutchman_board_model::{Document, LayerKind};
use std::collections::BTreeSet;
use std::io::{Cursor, Read, Write};
use std::path::Path;

/// The names of the four copper layers, top to bottom, as the stack and the layer table give them,
/// for a board whose inner layers have the layer bytes `inner`. The unused layers `unused` get
/// the inner names the other way around.
fn document(board: &str, names: [&str; 4], inner: [u8; 2], unused: [u8; 2]) -> Document {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let bytes = std::fs::read(root.join(format!("{board}.PcbDoc"))).unwrap();
    let mut container = cfb::CompoundFile::open(Cursor::new(bytes)).unwrap();
    let mut data = Vec::new();
    container
        .open_stream("/Board6/Data")
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    let [top, upper, lower, bottom] = names;
    let mut text = data[4..].to_vec();
    for (key, value) in [
        ("V9_STACK_LAYER3_NAME".to_string(), top),
        ("V9_STACK_LAYER5_NAME".to_string(), upper),
        ("V9_STACK_LAYER7_NAME".to_string(), lower),
        ("V9_STACK_LAYER9_NAME".to_string(), bottom),
        ("LAYER1NAME".to_string(), top),
        ("LAYER32NAME".to_string(), bottom),
        (format!("LAYER{}NAME", inner[0]), upper),
        (format!("LAYER{}NAME", inner[1]), lower),
        (format!("LAYER{}NAME", unused[0]), lower),
        (format!("LAYER{}NAME", unused[1]), upper),
    ] {
        let start = format!("|{key}=").into_bytes();
        let at = text
            .windows(start.len())
            .position(|bytes| bytes == start)
            .unwrap_or_else(|| panic!("{key}"))
            + start.len();
        let length = text[at..].iter().position(|b| *b == b'|').unwrap();
        drop(text.splice(at..at + length, value.bytes()));
    }
    let mut data = u32::try_from(text.len()).unwrap().to_le_bytes().to_vec();
    data.extend_from_slice(&text);
    container
        .create_stream("/Board6/Data")
        .unwrap()
        .write_all(&data)
        .unwrap();
    container.flush().unwrap();
    let read = altium_pcbdoc::Altium
        .read(&container.into_inner().into_inner())
        .unwrap();
    board_neutral::convert(&read.board, &read.notes).unwrap()
}

/// The board as Altium saved it, and with its copper names crossed, repeated, and empty.
fn documents(board: &str, inner: [u8; 2], unused: [u8; 2]) -> Vec<Document> {
    [
        ["Top Layer", "Layer 1", "Layer 2", "Bottom Layer"],
        ["Top Layer", "Layer 2", "Layer 1", "Bottom Layer"],
        ["Bottom Layer", "Mid Layer 1", "Mid Layer 2", "Top Layer"],
        ["Copper"; 4],
        [""; 4],
    ]
    .map(|names| document(board, names, inner, unused))
    .into()
}

fn kicad(doc: &Document) -> String {
    let written = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
    String::from_utf8(written.bytes).unwrap()
}

fn circuit_json(doc: &Document) -> Vec<u8> {
    dutchman_board_format_tscircuit::encode(doc, &Budget::default(), false)
        .unwrap()
        .bytes
}

/// The number after `start` in a line.
fn number(line: &str, start: &str) -> f64 {
    let (_, rest) = line.split_once(start).unwrap();
    let end = rest.find([' ', ')']).unwrap();
    rest[..end].parse().unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

#[test]
fn four_copper_layers_get_four_kicad_names() {
    for (board, inner, unused) in [
        ("four-layer-planes", [39, 40], [2, 3]),
        ("vias-blind-buried", [2, 3], [39, 40]),
    ] {
        let documents = documents(board, inner, unused);
        let first = (kicad(&documents[0]), circuit_json(&documents[0]));
        for doc in &documents {
            let layers = &doc.boards["board"].layers;
            let copper = layers.values().filter(|l| l.kind == LayerKind::Copper);
            // The four layers, and Multi-Layer, which is not in the stack.
            assert_eq!(copper.count(), 5, "{board}");
            let strata = &doc.boards["board"].stackup.as_ref().unwrap().strata;
            let sheets: BTreeSet<_> = strata
                .iter()
                .filter_map(|s| s.layer.as_ref())
                .filter(|id| layers[*id].kind == LayerKind::Copper)
                .collect();
            assert_eq!(sheets.len(), 4, "{board}");
            let text = kicad(doc);
            for name in ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"] {
                assert!(text.contains(&format!("\"{name}\" signal)")), "{name}");
            }
            assert!(!text.contains("In3.Cu"), "{board}");
            // A name is only shown, so it changes nothing that is written.
            assert_eq!(text, first.0, "{board}");
            assert_eq!(circuit_json(doc), first.1, "{board}");
        }
    }
}

/// README.txt: three through vias of 0.600 with a hole of 0.300, and three plane regions, one on
/// Layer 1 and two on Layer 2.
#[test]
fn vias_and_planes_reach_kicad_with_crossed_names() {
    for doc in documents("four-layer-planes", [39, 40], [2, 3]) {
        let text = kicad(&doc);
        let mut vias: Vec<(f64, f64)> = Vec::new();
        for line in text.lines().filter(|l| l.starts_with("(via ")) {
            assert!(line.contains("(layers \"F.Cu\" \"B.Cu\")"), "{line}");
            assert!(near(number(line, "(size "), 0.6), "{line}");
            assert!(near(number(line, "(drill "), 0.3), "{line}");
            let x = number(line, "(at ");
            let (_, rest) = line.split_once("(at ").unwrap();
            vias.push((x, number(rest, " ")));
        }
        vias.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let wanted = [(10.0, -20.0), (10.0, -10.0), (35.0, -20.0)];
        assert_eq!(vias.len(), 3);
        for (via, (x, y)) in vias.iter().zip(wanted) {
            assert!(near(via.0, x) && near(via.1, y), "{via:?}");
        }
        let board = &doc.boards["board"];
        let strata = &board.stackup.as_ref().unwrap().strata;
        let copper: Vec<_> = strata
            .iter()
            .filter_map(|s| s.layer.as_deref())
            .filter(|id| board.layers[*id].kind == LayerKind::Copper)
            .collect();
        let on = |id: &str| {
            let areas = board.copper_regions.values();
            areas.filter(|area| area.layer == id).count()
        };
        assert_eq!((on(copper[1]), on(copper[2])), (1, 2));
    }
}

/// README.txt: a track at y 10 on Layer 1 and one at y 20 on Layer 2, and five vias with their
/// spans.
#[test]
fn tracks_and_spans_reach_kicad_with_crossed_names() {
    for doc in documents("vias-blind-buried", [2, 3], [39, 40]) {
        let text = kicad(&doc);
        for (y, layer) in [(-10.0, "In1.Cu"), (-20.0, "In2.Cu")] {
            let found = text.lines().any(|line| {
                line.starts_with("(segment ")
                    && line.contains(&format!("(layer \"{layer}\")"))
                    && line
                        .split_once("(start ")
                        .is_some_and(|(_, rest)| near(number(rest, " "), y))
            });
            assert!(found, "{layer}");
        }
        for (x, from, to) in [
            (10.0, "F.Cu", "In1.Cu"),
            (20.0, "In2.Cu", "B.Cu"),
            (30.0, "In1.Cu", "In2.Cu"),
            (30.0, "F.Cu", "B.Cu"),
            (40.0, "F.Cu", "In2.Cu"),
        ] {
            let found = text.lines().any(|line| {
                line.starts_with("(via ")
                    && near(number(line, "(at "), x)
                    && line.contains(&format!("(layers \"{from}\" \"{to}\")"))
            });
            assert!(found, "{x} {from} {to}");
        }
    }
}
