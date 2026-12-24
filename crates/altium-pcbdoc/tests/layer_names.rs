//! Copper layers are matched by their number, never by their name. We change the layer names of
//! our own four-layer boards in memory so that they cross, repeat, or are empty, and check the
//! board against the numbers in tests/boards/README.txt (to 0.001 mm).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use altium_pcbdoc::Altium;
use board_model::{Board, CopperItem, InputFormat, Layer, LayerKind, ReadOutcome, Severity, Side};
use std::io::{Cursor, Read, Write};
use std::path::Path;

/// New values of keys in `/Board6/Data`.
type Names = [(&'static str, &'static str)];

/// On `four-layer-planes`: the stack calls plane 1 "Mid Layer 1" and plane 2 "Mid Layer 2", and
/// the unused layers Mid-Layer 1 and 2 have those names the other way around.
const PLANES_CROSS: &Names = &[
    ("V9_STACK_LAYER5_NAME", "Mid Layer 1"),
    ("LAYER39NAME", "Mid Layer 1"),
    ("LAYER3NAME", "Mid Layer 1"),
    ("V9_STACK_LAYER7_NAME", "Mid Layer 2"),
    ("LAYER40NAME", "Mid Layer 2"),
    ("LAYER2NAME", "Mid Layer 2"),
];
/// On `four-layer` and `vias-blind-buried`: the two inner signal layers have each other's names,
/// and so do two unused planes.
const SIGNALS_CROSS: &Names = &[
    ("V9_STACK_LAYER5_NAME", "Layer 2"),
    ("LAYER2NAME", "Layer 2"),
    ("LAYER39NAME", "Layer 2"),
    ("V9_STACK_LAYER7_NAME", "Layer 1"),
    ("LAYER3NAME", "Layer 1"),
    ("LAYER40NAME", "Layer 1"),
];

/// Every copper layer, and the first unused ones, called `name`.
fn all_called(name: &'static str) -> Vec<(&'static str, &'static str)> {
    [
        "V9_STACK_LAYER3_NAME",
        "V9_STACK_LAYER5_NAME",
        "V9_STACK_LAYER7_NAME",
        "V9_STACK_LAYER9_NAME",
        "LAYER1NAME",
        "LAYER2NAME",
        "LAYER3NAME",
        "LAYER4NAME",
        "LAYER32NAME",
        "LAYER39NAME",
        "LAYER40NAME",
        "LAYER41NAME",
    ]
    .map(|key| (key, name))
    .into()
}

fn file(name: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    std::fs::read(root.join(format!("{name}.PcbDoc"))).unwrap()
}

/// The file with `change` applied to one stream.
fn changed(file: Vec<u8>, stream: &str, change: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let mut container = cfb::CompoundFile::open(Cursor::new(file)).unwrap();
    let mut data = Vec::new();
    container
        .open_stream(stream)
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    change(&mut data);
    container
        .create_stream(stream)
        .unwrap()
        .write_all(&data)
        .unwrap();
    container.flush().unwrap();
    container.into_inner().into_inner()
}

/// The file with other values for these keys: `/Board6/Data` is a `u32` length and the text.
fn renamed(file: Vec<u8>, names: &Names) -> Vec<u8> {
    changed(file, "/Board6/Data", |data| {
        let mut text = data[4..].to_vec();
        for (key, value) in names {
            let start = format!("|{key}=").into_bytes();
            let at = text
                .windows(start.len())
                .position(|bytes| bytes == start)
                .unwrap_or_else(|| panic!("{key}"))
                + start.len();
            let length = text[at..].iter().position(|b| *b == b'|').unwrap();
            drop(text.splice(at..at + length, value.bytes()));
        }
        *data = u32::try_from(text.len()).unwrap().to_le_bytes().to_vec();
        data.extend_from_slice(&text);
    })
}

fn read(file: &[u8]) -> ReadOutcome {
    Altium.read(file).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

fn copper(board: &Board) -> Vec<&Layer> {
    board
        .layers
        .iter()
        .filter(|l| {
            matches!(l.kind, LayerKind::Copper | LayerKind::Plane) && l.name != "Multi-Layer"
        })
        .collect()
}

/// The board with the layer and sheet names of `other`, whose layers it must have.
fn named_like(mut board: Board, other: &Board) -> Board {
    assert_eq!(board.layers.len(), other.layers.len());
    assert_eq!(board.strata.len(), other.strata.len());
    for (layer, own) in board.layers.iter_mut().zip(&other.layers) {
        layer.name.clone_from(&own.name);
    }
    for (sheet, own) in board.strata.iter_mut().zip(&other.strata) {
        sheet.name.clone_from(&own.name);
    }
    board
}

/// README.txt: the copper of a four-layer board starts at these depths and is 0.035 thick.
fn depths() -> [f64; 4] {
    let prepreg = 2.8 * 0.0254;
    let first = 0.010;
    let second = first + 0.035 + prepreg;
    let third = second + 0.035 + 1.510;
    [first, second, third, third + 0.035 + prepreg]
}

/// Checks the four copper layers and the copper sheets of the stack, which must be the same
/// layers in the same order.
fn check_stack(board: &Board, inner: LayerKind) {
    let mut layers = copper(board);
    assert_eq!(layers.len(), 4, "{:?}", board.layers);
    layers.sort_by(|a, b| {
        let depth = |l: &Layer| l.position.unwrap().depth;
        depth(a).total_cmp(&depth(b))
    });
    let sheets: Vec<_> = board.strata.iter().filter_map(|s| s.layer).collect();
    assert_eq!(sheets.len(), 4);
    let kinds = [LayerKind::Copper, inner, inner, LayerKind::Copper];
    let sides = [Some(Side::Top), None, None, Some(Side::Bottom)];
    for (i, layer) in layers.iter().enumerate() {
        let place = layer.position.unwrap();
        assert!(near(place.depth, depths()[i]), "{i}: {place:?}");
        assert!(near(place.thickness, 0.035), "{i}: {place:?}");
        assert_eq!((layer.kind, layer.side), (kinds[i], sides[i]), "{i}");
        assert_eq!(&board.layers[sheets[i]], *layer, "{i}");
    }
}

#[test]
fn planes_keep_place_net_and_copper_whatever_they_are_called() {
    let plain = read(&file("four-layer-planes")).board;
    check_stack(&plain, LayerKind::Plane);
    for names in [
        PLANES_CROSS.to_vec(),
        all_called("Copper"),
        all_called(""),
        all_called("Multi-Layer X"),
    ] {
        let out = read(&renamed(file("four-layer-planes"), &names));
        let board = out.board;
        check_stack(&board, LayerKind::Plane);
        // README.txt: GND on the upper plane, VCC and no net on the lower one.
        let mut regions: Vec<(f64, Option<&str>)> = board
            .copper
            .iter()
            .filter_map(|item| match item {
                CopperItem::Region { layer, net, .. } => {
                    let place = board.layers[*layer].position.unwrap();
                    Some((place.depth, net.as_deref()))
                }
                _ => None,
            })
            .collect();
        regions.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let wanted = [
            (depths()[1], Some("GND")),
            (depths()[2], None),
            (depths()[2], Some("VCC")),
        ];
        assert_eq!(regions.len(), 3, "{names:?}");
        for (found, wanted) in regions.iter().zip(wanted) {
            assert!(near(found.0, wanted.0), "{found:?}");
            assert_eq!(found.1, wanted.1);
        }
        // The three vias of README.txt run through the whole board.
        let through = |c: &&CopperItem| matches!(c, CopperItem::Via { layers: None, .. });
        assert_eq!(board.copper.iter().filter(through).count(), 3);
        // Nothing but the names differs.
        assert_eq!(named_like(board, &plain), plain, "{names:?}");
    }
}

#[test]
fn inner_signal_layers_keep_their_tracks_and_via_spans() {
    let plain = read(&file("vias-blind-buried")).board;
    for names in [SIGNALS_CROSS.to_vec(), all_called("Copper"), all_called("")] {
        let out = read(&renamed(file("vias-blind-buried"), &names));
        let board = out.board;
        check_stack(&board, LayerKind::Copper);
        let depth = |layer: usize| board.layers[layer].position.unwrap().depth;
        let mut tracks = Vec::new();
        let mut vias = Vec::new();
        for item in &board.copper {
            match item {
                CopperItem::Track {
                    layer, from, width, ..
                } => tracks.push((from.y, depth(*layer), *width)),
                CopperItem::Via { at, layers, .. } => {
                    let (from, to) = layers.map_or((depths()[0], depths()[3]), |(a, b)| {
                        (depth(a).min(depth(b)), depth(a).max(depth(b)))
                    });
                    vias.push((at.x, at.y, from, to));
                }
                _ => {}
            }
        }
        // README.txt: a track at y 10 on the upper inner layer and one at y 20 on the lower one.
        tracks.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(tracks.len(), 2);
        for (track, (y, at)) in tracks.iter().zip([(10.0, 1), (20.0, 2)]) {
            assert!(near(track.0, y) && near(track.1, depths()[at]), "{track:?}");
            assert!(near(track.2, 0.25), "{track:?}");
        }
        vias.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let wanted = [
            (10.0, 25.0, 0, 1),
            (20.0, 25.0, 2, 3),
            (30.0, 15.0, 0, 3),
            (30.0, 25.0, 1, 2),
            (40.0, 25.0, 0, 2),
        ];
        assert_eq!(vias.len(), wanted.len());
        for (via, (x, y, from, to)) in vias.iter().zip(wanted) {
            assert!(near(via.0, x) && near(via.1, y), "{via:?}");
            assert!(near(via.2, depths()[from]), "{via:?}");
            assert!(near(via.3, depths()[to]), "{via:?}");
        }
        assert_eq!(named_like(board, &plain), plain, "{names:?}");
    }
}

/// The name shown is the file's, and an empty one becomes the number of the layer.
#[test]
fn names_are_shown_as_the_file_gives_them() {
    let names = |names: &Names| -> Vec<String> {
        let board = read(&renamed(file("four-layer-planes"), names)).board;
        copper(&board).iter().map(|l| l.name.clone()).collect()
    };
    assert_eq!(
        names(PLANES_CROSS),
        ["Top Layer", "Bottom Layer", "Mid Layer 1", "Mid Layer 2"]
    );
    assert_eq!(
        names(&all_called("")),
        ["layer 1", "layer 32", "layer 39", "layer 40"]
    );
}

#[test]
fn the_layer_list_has_every_layer_once_with_its_own_counts() {
    let plain = Altium.layers(&file("vias-blind-buried")).unwrap();
    let crossed = renamed(file("vias-blind-buried"), &all_called("Copper"));
    let listed = Altium.layers(&crossed).unwrap();
    assert_eq!(listed.len(), plain.len());
    for (layer, own) in listed.iter().zip(&plain) {
        assert_eq!(layer.drawn_as, own.drawn_as, "{}", own.name);
        assert_eq!(layer.counts, own.counts, "{}", own.name);
        assert_eq!(layer.side, own.side, "{}", own.name);
    }
    assert_eq!(listed.iter().filter(|l| l.name == "Copper").count(), 4);
}

/// Two tracks moved in memory to a plane and a signal layer that the stack does not have: they
/// are left out with a note, and the board keeps its four copper layers.
#[test]
fn objects_on_a_layer_outside_the_stack_are_left_out_and_counted() {
    for (number, name, words) in [
        (40u8, "Layer 1", "internal plane 2"),
        (5, "Mid-Layer 4", "mid-layer 4"),
    ] {
        let moved = changed(
            renamed(file("four-layer"), SIGNALS_CROSS),
            "/Tracks6/Data",
            |data| {
                // A record is a type byte, a `u32` length, and a body that starts with the layer.
                let mut at = 0;
                while at < data.len() {
                    data[at + 5] = number;
                    let length = u32::from_le_bytes(data[at + 1..at + 5].try_into().unwrap());
                    at += 5 + usize::try_from(length).unwrap();
                }
            },
        );
        let out = read(&moved);
        check_stack(&out.board, LayerKind::Copper);
        assert!(!out
            .board
            .copper
            .iter()
            .any(|c| matches!(c, CopperItem::Track { .. })));
        let wanted = format!("2 track(s) on {name} ({words}, not in the layer stack) not read yet");
        assert!(
            out.notes
                .iter()
                .any(|n| n.severity == Severity::Dropped && n.message == wanted),
            "{wanted}: {:?}",
            out.notes
        );
    }
}

/// The place of the layer byte in the one pad of `one-plated-pad`: a type byte, then blocks of a
/// `u32` length and that many bytes. The fifth block starts with the layer.
fn pad_layer_at(data: &[u8]) -> usize {
    let mut at = 1;
    for _ in 0..4 {
        let length = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        at += 4 + usize::try_from(length).unwrap();
    }
    at + 4
}

/// The arc, fill, region, pad, and text of our one-object boards, moved in memory to a mid layer
/// that the stack does not have. Each is left out with a note that counts it and names the layer.
#[test]
fn every_kind_of_object_outside_the_stack_is_counted() {
    for (board, streams, what) in [
        ("one-arc", &["/Arcs6/Data"][..], "arc(s)"),
        ("one-fill", &["/Fills6/Data"][..], "fill(s)"),
        (
            "one-region",
            &["/Regions6/Data", "/ShapeBasedRegions6/Data"][..],
            "region(s) of KIND 0",
        ),
        ("one-plated-pad", &["/Pads6/Data"][..], "pad(s)"),
        ("one-text", &["/Texts6/Data"][..], "text(s)"),
    ] {
        let mut moved = file(board);
        for stream in streams {
            moved = changed(moved, stream, |data| {
                let at = if *stream == "/Pads6/Data" {
                    pad_layer_at(data)
                } else {
                    5
                };
                data[at] = 5;
            });
        }
        let out = read(&moved);
        assert!(out.board.copper.is_empty(), "{board}");
        assert!(out.board.texts.is_empty(), "{board}");
        let wanted =
            format!("1 {what} on Mid-Layer 4 (mid-layer 4, not in the layer stack) not read yet");
        let found = out.notes.iter().filter(|n| n.message == wanted);
        assert_eq!(
            found.map(|n| n.severity).collect::<Vec<_>>(),
            [Severity::Dropped],
            "{board}: {:?}",
            out.notes
        );
    }
}
