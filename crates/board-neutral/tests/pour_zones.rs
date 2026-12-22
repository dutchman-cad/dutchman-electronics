//! Designed pours arrive as zones whose saved fill is the copper that was a region before. The
//! numbers are those of the README.txt of our CC0 boards.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Board, Contour, CopperItem, InputFormat, Point, Pour, PourFill, Segment};
use dutchman_board_core::Budget;
use dutchman_board_model::{self as n, Curve, Document, FillStyle, FillValidity, NetRef};
use std::collections::BTreeSet;
use std::path::Path;

fn read(name: &str) -> Board {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    altium_pcbdoc::Altium
        .read(&std::fs::read(root.join(name)).unwrap())
        .unwrap()
        .board
}

fn convert(board: &Board) -> Document {
    board_neutral::convert(board, &[]).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

/// The corners of a zone's boundary, which has only straight edges.
fn corners(zone: &n::Zone) -> Vec<(f64, f64)> {
    let [region] = zone.boundary.as_slice() else {
        panic!("{:?}", zone.boundary)
    };
    assert!(region.holes.is_empty());
    let mut corners: Vec<(f64, f64)> = region
        .outer
        .iter()
        .map(|used| match &used.curve {
            Curve::Line { start, .. } => (start.x, start.y),
            other => panic!("{other:?}"),
        })
        .collect();
    corners.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    corners
}

/// The zones of a board hold exactly the areas that were copper regions without the pours, on the
/// same layers and nets, and no other copper region changes.
fn assert_same_copper(source: &Board) {
    let mut plain = source.clone();
    plain.pours.clear();
    let plain = convert(&plain);
    let mut expected = plain.boards["board"].copper_regions.clone();
    let doc = convert(source);
    let board = &doc.boards["board"];
    assert_eq!(board.zones.len(), source.pours.len());
    for (k, pour) in source.pours.iter().enumerate() {
        let zone = &board.zones[&format!("pour-{k}")];
        let fill = zone.fill.as_ref().unwrap();
        assert_eq!(fill.validity, FillValidity::Current);
        assert_eq!(zone.fill_style, Some(FillStyle::Solid));
        for (layer, regions) in &fill.regions {
            assert!(zone.layers.contains(layer));
            let mut before = Vec::new();
            for &i in &pour.copper {
                let area = expected.remove(&format!("copper-{i}")).unwrap();
                assert_eq!((&area.layer, &area.net), (layer, &zone.net));
                before.extend(area.regions);
            }
            assert_eq!(regions, &before);
        }
    }
    assert_eq!(board.copper_regions, expected);
}

#[test]
fn pours_keep_their_outlines_nets_and_copper() {
    // README.txt, one-pour: (5, 5) to (45, 25), no net.
    let source = read("one-pour.PcbDoc");
    assert_same_copper(&source);
    let doc = convert(&source);
    let zone = doc.boards["board"].zones.values().next().unwrap();
    assert_eq!(zone.net, NetRef::Unconnected);
    let found = corners(zone);
    let expected = [(5.0, 5.0), (5.0, 25.0), (45.0, 5.0), (45.0, 25.0)];
    for (a, b) in found.iter().zip(expected) {
        assert!(near(a.0, b.0) && near(a.1, b.1), "{found:?}");
    }
    assert_eq!(found.len(), 4);
    for name in [
        "pour-modes.PcbDoc",
        "dense-board.PcbDoc",
        "all-features.PcbDoc",
        "plane-polygon-connect.PcbDoc",
    ] {
        assert_same_copper(&read(name));
    }
}

#[test]
fn two_pours_on_one_net_are_two_zones() {
    // README.txt, small-board: GND pours on both faces, outline (2, 2) to (48, 28).
    let source = read("small-board.PcbDoc");
    assert_same_copper(&source);
    let doc = convert(&source);
    let zones: Vec<_> = doc.boards["board"].zones.values().collect();
    let [top, bottom] = zones.as_slice() else {
        panic!("{zones:?}")
    };
    assert_ne!(top.layers, bottom.layers);
    for zone in zones {
        assert_eq!(
            zone.net,
            NetRef::Net {
                id: "net-GND".into()
            }
        );
        let found = corners(zone);
        assert!(near(found[0].0, 2.0) && near(found[0].1, 2.0), "{found:?}");
        assert!(
            near(found[3].0, 48.0) && near(found[3].1, 28.0),
            "{found:?}"
        );
        assert!(near(zone.clearance.unwrap(), 0.254));
        let thermal = zone.thermal.as_ref().unwrap();
        assert!(near(thermal.gap.unwrap(), 0.254));
        assert!(near(thermal.spoke_width.unwrap(), 0.254));
    }
}

fn square(x: f64, y: f64, side: f64) -> Contour {
    let at = [
        Point { x, y },
        Point { x: x + side, y },
        Point {
            x: x + side,
            y: y + side,
        },
        Point { x, y: y + side },
    ];
    Contour {
        segments: (0..4)
            .map(|i| Segment::Line {
                from: at[i],
                to: at[(i + 1) % 4],
            })
            .collect(),
    }
}

/// four-layer with one more region on its first inner layer, and a pour that it fills.
fn inner() -> (Board, usize) {
    let mut board = read("four-layer.PcbDoc");
    let layer = board
        .layers
        .iter()
        .position(|l| l.name == "Layer 1")
        .unwrap();
    let item = board.copper.len();
    board.copper.push(CopperItem::Region {
        layer,
        contour: square(11.0, 11.0, 8.0),
        holes: vec![square(13.0, 13.0, 2.0)],
        net: None,
    });
    board.pours = vec![Pour {
        outline: square(10.0, 10.0, 10.0),
        layers: BTreeSet::from([layer]),
        net: None,
        fill: PourFill::Solid,
        copper: vec![item],
        clearance: None,
        thermal: None,
    }];
    (board, layer)
}

#[test]
fn a_pour_on_an_inner_layer_is_a_zone_on_that_layer() {
    let (source, layer) = inner();
    assert_same_copper(&source);
    let doc = convert(&source);
    let zone = &doc.boards["board"].zones["pour-0"];
    assert_eq!(zone.layers, BTreeSet::from([format!("layer-{layer}")]));
}

#[test]
fn a_pour_that_does_not_fit_its_copper_leaves_the_copper_as_it_was() {
    let (good, _) = inner();
    let item = good.pours[0].copper[0];
    let mut plain = good.clone();
    plain.pours.clear();
    let plain = convert(&plain);
    let broken: [fn(&mut Pour); 5] = [
        |p| p.copper = vec![usize::MAX],
        |p| p.copper.push(0),
        |p| p.copper.clear(),
        |p| p.layers = BTreeSet::from([usize::MAX]),
        |p| p.net = Some("OTHER".into()),
    ];
    for (case, change) in broken.iter().enumerate() {
        let mut source = good.clone();
        // Item 0 is not a region.
        assert!(!matches!(source.copper[0], CopperItem::Region { .. }));
        change(&mut source.pours[0]);
        let doc = convert(&source);
        let board = &doc.boards["board"];
        assert!(board.zones.is_empty(), "case {case}");
        assert_eq!(
            board.copper_regions, plain.boards["board"].copper_regions,
            "case {case}"
        );
        assert!(
            doc.notes.iter().any(|n| n.message.contains("does not fit")),
            "case {case}"
        );
    }
    // Two pours cannot share a piece of copper.
    let mut source = good.clone();
    source.pours.push(source.pours[0].clone());
    let doc = convert(&source);
    assert_eq!(doc.boards["board"].zones.len(), 1);
    assert!(!doc.boards["board"]
        .copper_regions
        .contains_key(&format!("copper-{item}")));
}

#[test]
fn an_outline_that_crosses_itself_gives_up_the_zone_and_keeps_the_copper() {
    let (mut source, _) = inner();
    let at = |x, y| Point { x, y };
    let bow = [
        at(10.0, 10.0),
        at(20.0, 20.0),
        at(20.0, 10.0),
        at(10.0, 20.0),
    ];
    source.pours[0].outline = Contour {
        segments: (0..4)
            .map(|i| Segment::Line {
                from: bow[i],
                to: bow[(i + 1) % 4],
            })
            .collect(),
    };
    let item = source.pours[0].copper[0];
    let doc = convert(&source);
    let board = &doc.boards["board"];
    assert!(board.zones.is_empty());
    assert!(board.copper_regions.contains_key(&format!("copper-{item}")));
}

#[test]
fn kicad_gets_zones_with_the_saved_fill_and_circuit_json_the_same_pours() {
    let source = read("small-board.PcbDoc");
    let mut plain = source.clone();
    plain.pours.clear();
    let (doc, plain) = (convert(&source), convert(&plain));
    let kicad = |doc: &Document| {
        let written = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
        String::from_utf8(written.bytes).unwrap()
    };
    let (text, before) = (kicad(&doc), kicad(&plain));
    let count = |text: &str, start: &str| text.lines().filter(|l| l.starts_with(start)).count();
    assert_eq!(count(&text, "(zone "), 2);
    assert_eq!(count(&text, "(filled_polygon "), 2);
    assert_eq!(count(&text, "(gr_poly "), 0);
    assert_eq!(count(&before, "(gr_poly "), 2);
    assert!(text.contains("(filled_areas_thickness no)"));
    let pours = |doc: &Document| {
        let written =
            dutchman_board_format_tscircuit::encode(doc, &Budget::default(), false).unwrap();
        let elements: Vec<serde_json::Value> = serde_json::from_slice(&written.bytes).unwrap();
        let mut pours: Vec<String> = elements
            .into_iter()
            .filter(|e| e["type"] == "pcb_copper_pour")
            .map(|mut e| {
                // The name of the element follows its object.
                e.as_object_mut().unwrap().remove("pcb_copper_pour_id");
                e.to_string()
            })
            .collect();
        pours.sort();
        pours
    };
    assert_eq!(pours(&doc), pours(&plain));
}
