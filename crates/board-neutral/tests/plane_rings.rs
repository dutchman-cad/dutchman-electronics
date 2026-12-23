//! Vias and plated pads on internal planes, where Altium draws no ring. The numbers are those of
//! the README.txt of our CC0 boards; its notes on Altium's own Gerber files say what each plane has.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::InputFormat;
use dutchman_board_core::Budget;
use dutchman_board_model::{
    Board, Document, DrillProfile, LayerShape, NetRef, Padstack, Plating, Shape,
};
use serde_json::{json, Value};
use std::path::Path;

/// Each board's layers as README.txt names them, top to bottom; the middle two are planes.
const LAYERS: [&str; 4] = ["Top Layer", "Layer 1", "Layer 2", "Bottom Layer"];

fn document(name: &str) -> Document {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let read = altium_pcbdoc::Altium
        .read(&std::fs::read(root.join(name)).unwrap())
        .unwrap();
    board_neutral::convert(&read.board, &read.notes).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

/// The round ring on each layer of the README, or `None` where the document says there is none.
fn rings(board: &Board, stack: &Padstack) -> Vec<Option<f64>> {
    LAYERS
        .iter()
        .map(|name| {
            let named = |l: &&String| board.layers[*l].name.as_deref() == Some(*name);
            let id = board.layers.keys().find(named).unwrap();
            match &stack.layers[id] {
                LayerShape::NoCopper => None,
                LayerShape::Shape {
                    shape: Shape::Circle { diameter },
                    ..
                } => Some(*diameter),
                other => panic!("{name}: {other:?}"),
            }
        })
        .collect()
}

/// Rings of this size on the signal layers, and none on the planes.
fn only_on_signal_layers(found: &[Option<f64>], size: f64) -> bool {
    matches!(found, [Some(top), None, None, Some(bottom)] if near(*top, size) && near(*bottom, size))
}

fn net(board: &Board, net: &NetRef) -> Option<String> {
    match net {
        NetRef::Net { id } => Some(board.nets[id].net_name.clone()),
        _ => None,
    }
}

#[test]
fn a_via_has_no_ring_on_a_plane_whether_the_plane_joins_it_or_not() {
    let doc = document("four-layer-planes.PcbDoc");
    let board = &doc.boards["board"];
    assert_eq!(board.vias.len(), 3);
    // Layer 1 joins the first via by a relief and Layer 2 the second; no plane joins the third.
    for (x, y, name) in [
        (10.0, 10.0, Some("GND")),
        (10.0, 20.0, Some("VCC")),
        (35.0, 20.0, None),
    ] {
        let via = board
            .vias
            .values()
            .find(|v| near(v.position.x, x) && near(v.position.y, y))
            .unwrap();
        let found = rings(board, &via.padstack);
        assert!(only_on_signal_layers(&found, 0.6), "({x}, {y}): {found:?}");
        assert_eq!(net(board, &via.net).as_deref(), name);
        // The span and the hole stay.
        let span = via.span.as_ref().unwrap();
        assert_eq!(board.layers[&span.start].name.as_deref(), Some(LAYERS[0]));
        assert_eq!(board.layers[&span.end].name.as_deref(), Some(LAYERS[3]));
        let [drill] = via.drills.as_slice() else {
            panic!("{:?}", via.drills)
        };
        let DrillProfile::Round { diameter } = drill.profile else {
            panic!("{:?}", drill.profile)
        };
        assert!(near(diameter, 0.3), "{diameter}");
    }
}

/// `plane-polygon-connect` has the pad of `four-layer-planes`, and the pads R, D, and N, which
/// Layer 1 joins by a relief, joins directly, and keeps away from. Layer 2 joins none of them.
#[test]
fn a_plated_pad_has_no_ring_on_a_plane_however_the_plane_joins_it() {
    let doc = document("plane-polygon-connect.PcbDoc");
    let board = &doc.boards["board"];
    let mut seen = Vec::new();
    for part in board.components.values() {
        for (id, pad) in &board.footprints[&part.footprint].pads {
            let number = pad.number.clone().unwrap();
            let (x, y, size, hole) = match number.as_str() {
                "1" => (40.0, 10.0, 1.6, 0.9),
                "R" => (6.0, 25.0, 1.6, 0.8),
                "D" => (12.0, 25.0, 1.6, 0.8),
                "N" => (18.0, 25.0, 1.6, 0.8),
                other => panic!("{other}"),
            };
            assert!(
                near(pad.position.x, x) && near(pad.position.y, y),
                "{number}"
            );
            let found = rings(board, &pad.padstack);
            assert!(only_on_signal_layers(&found, size), "{number}: {found:?}");
            let DrillProfile::Round { diameter } = pad.drills[0].profile else {
                panic!("{:?}", pad.drills)
            };
            assert!(near(diameter, hole), "{number}: {diameter}");
            assert_eq!(net(board, &part.pad_nets[id]).as_deref(), Some("GND"));
            seen.push(number);
        }
    }
    seen.sort();
    assert_eq!(seen, ["1", "D", "N", "R"]);
}

#[test]
fn kicad_gets_the_rings_of_the_faces_only() {
    let doc = document("plane-polygon-connect.PcbDoc");
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    let form = "(remove_unused_layers yes) (keep_end_layers yes) (zone_layer_connections)";
    let lines = |start: &str| {
        text.lines()
            .filter(|l| l.starts_with(start))
            .collect::<Vec<_>>()
    };
    let (vias, pads) = (lines("(via "), lines("(pad "));
    assert_eq!((vias.len(), pads.len()), (3, 4));
    for line in vias.iter().chain(&pads) {
        assert!(line.contains(form), "{line}");
    }
    // Every inner layer is a plane without tracks, so KiCad's rule and the document agree.
    assert!(!written.notes.iter().any(|n| {
        n.code == "target.intent_flattened"
            && n.field_paths
                .iter()
                .any(|p| p.ends_with("/padstack/layers"))
    }));
}

/// The `layers` of the via or plated hole at this place.
fn listed(elements: &[Value], x: f64, y: f64) -> Value {
    let at = |e: &Value, key: &str, want: f64| e[key].as_f64().is_some_and(|v| near(v, want));
    let holes = ["pcb_via", "pcb_plated_hole"];
    let found: Vec<_> = elements
        .iter()
        .filter(|e| holes.iter().any(|h| e["type"] == *h) && at(e, "x", x) && at(e, "y", y))
        .collect();
    let [only] = found.as_slice() else {
        panic!("({x}, {y}): {found:?}")
    };
    only["layers"].clone()
}

#[test]
fn circuit_json_lists_a_plane_only_where_it_joins_the_hole() {
    let doc = document("plane-polygon-connect.PcbDoc");
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&written.bytes).unwrap();
    for (what, x, y, layers) in [
        ("GND via", 10.0, 10.0, json!(["top", "bottom", "inner1"])),
        ("VCC via", 10.0, 20.0, json!(["top", "bottom", "inner2"])),
        ("via on no net", 35.0, 20.0, json!(["top", "bottom"])),
        (
            "pad 1, a relief",
            40.0,
            10.0,
            json!(["top", "bottom", "inner1"]),
        ),
        (
            "pad R, a relief",
            6.0,
            25.0,
            json!(["top", "bottom", "inner1"]),
        ),
        (
            "pad D, direct",
            12.0,
            25.0,
            json!(["top", "bottom", "inner1"]),
        ),
        ("pad N, kept away", 18.0, 25.0, json!(["top", "bottom"])),
    ] {
        assert_eq!(listed(&elements, x, y), layers, "{what}");
    }
    let noted = written.notes.iter().filter(|n| {
        n.code == "target.intent_flattened"
            && n.field_paths
                .iter()
                .any(|p| p.ends_with("/padstack/layers"))
    });
    // Every listed ring lies inside the copper of its own net, so listing it adds no copper.
    assert_eq!(noted.count(), 0);
}

/// `four-layer` has two inner signal layers, and `small-board` only the two faces.
#[test]
fn a_board_without_planes_keeps_every_ring() {
    for name in ["four-layer.PcbDoc", "small-board.PcbDoc"] {
        let doc = document(name);
        let board = &doc.boards["board"];
        assert!(!board.vias.is_empty(), "{name}");
        let pads = board.footprints.values().flat_map(|f| f.pads.values());
        let stacks = pads
            .map(|p| &p.padstack)
            .chain(board.vias.values().map(|v| &v.padstack));
        for stack in stacks {
            assert!(!stack.layers.values().any(|l| *l == LayerShape::NoCopper));
        }
        let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
        let text = String::from_utf8(written.bytes).unwrap();
        assert!(!text.contains("unused_layers"), "{name}");
    }
}

/// The lines of a written KiCad board that join a pad to no zone.
fn joined_by_no_zone(doc: &Document) -> Vec<String> {
    let written = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
    String::from_utf8(written.bytes)
        .unwrap()
        .lines()
        .filter(|line| line.contains("(zone_connect 0)"))
        .map(str::to_string)
        .collect()
}

/// `plane-polygon-connect` pours GND around pads R, D, and N, and its rules join the pour to R and
/// D only. KiCad joined N too when it filled a written zone again. The reader states no minimum
/// width or pad connection for the pour, so it is written as filled shapes, which KiCad never
/// fills again. With every setting stated it is a zone, and N is kept off it.
#[test]
fn a_pad_that_the_saved_pour_stays_away_from_is_joined_by_no_zone() {
    let mut doc = document("plane-polygon-connect.PcbDoc");
    assert_eq!(joined_by_no_zone(&doc), Vec::<String>::new());
    let board = doc.boards.get_mut("board").unwrap();
    assert_eq!(board.zones.len(), 1);
    for zone in board.zones.values_mut() {
        let mut stated = serde_json::to_value(&*zone).unwrap();
        let fields = stated.as_object_mut().unwrap();
        fields.insert("min_width".into(), json!(0.254));
        fields.insert(
            "thermal".into(),
            json!({"mode": "relief", "gap": 0.254, "spoke_width": 0.254}),
        );
        *zone = serde_json::from_value(stated).unwrap();
    }
    let alone = joined_by_no_zone(&doc);
    assert!(
        matches!(alone.as_slice(), [pad] if pad.starts_with(r#"(pad "N" "#)),
        "{alone:?}"
    );
}

/// A made-up board: two planes, the first on GND and the second on no net, and three unplated
/// pads with a 3 mm hole and 4.5 mm of copper. The pads are on GND, on VCC, and on no net, so a
/// ring on a plane would short each plane to one of them. No board of ours has an unplated pad
/// over a plane.
#[test]
fn an_unplated_pad_has_no_ring_on_a_plane() {
    let pads = [(10.0, Some("GND")), (20.0, Some("VCC")), (30.0, None)];
    let doc = document_of(made_up(&pads));
    // The same planes, with their holes, and no pads.
    let mut planes = made_up(&pads);
    planes
        .copper
        .retain(|item| matches!(item, board_model::CopperItem::Region { .. }));
    let bare = document_of(planes);
    let board = &doc.boards["board"];
    let pads: Vec<_> = board
        .footprints
        .values()
        .flat_map(|f| f.pads.values())
        .collect();
    assert_eq!(pads.len(), 3);
    for pad in pads {
        assert_eq!(pad.drills[0].plating, Plating::Unplated);
        let found = rings(board, &pad.padstack);
        assert!(only_on_signal_layers(&found, 4.5), "{found:?}");
    }

    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    let lines: Vec<_> = text.lines().filter(|l| l.starts_with("(pad ")).collect();
    // The hole with the front ring, and the back ring as a pad of its own without a hole:
    // KiCad keeps both on their own layer when it saves the board.
    assert_eq!(lines.len(), 6);
    let count = |kind: &str, layer: &str| {
        let layers = format!("(layers \"{layer}\"");
        let found = lines
            .iter()
            .filter(|l| l.contains(kind) && l.contains(&layers));
        found.count()
    };
    assert_eq!(count("np_thru_hole", "F.Cu"), 3, "{text}");
    assert_eq!(count(" smd ", "B.Cu"), 3, "{text}");

    // The inner copper of the Circuit JSON is the planes' own, with and without the pads.
    let inner = |doc: &Document| {
        let written =
            dutchman_board_format_tscircuit::encode(doc, &Budget::default(), false).unwrap();
        let elements: Vec<Value> = serde_json::from_slice(&written.bytes).unwrap();
        let found: Vec<Value> = elements
            .into_iter()
            .filter(|e| e.to_string().contains("\"inner"))
            .map(|mut e| {
                // IDs count the elements written before.
                let fields = e.as_object_mut().unwrap();
                fields.retain(|key, _| !key.ends_with("_id"));
                e
            })
            .collect();
        found
    };
    assert!(!inner(&bare).is_empty());
    assert_eq!(inner(&doc), inner(&bare));
}

fn document_of(board: board_model::Board) -> Document {
    board_neutral::convert(&board, &[]).unwrap()
}

/// A board of 40 mm by 20 mm with `LAYERS`, and an unplated pad at (x, 10) for each entry, the
/// plane copper cut 0.3 mm around its hole.
fn made_up(pads: &[(f64, Option<&str>)]) -> board_model::Board {
    use board_model::{
        Contour, CopperItem, Hole, Layer, LayerKind, Outline, PadShape, Point, Segment, Side,
        StackPosition,
    };
    let layer = |name: &str, kind, side, depth| Layer {
        name: name.into(),
        kind,
        side,
        position: Some(StackPosition {
            depth,
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    };
    let all = Layer {
        position: None,
        ..layer("Multi-Layer", LayerKind::Copper, None, 0.0)
    };
    let corners = [(0.0, 0.0), (40.0, 0.0), (40.0, 20.0), (0.0, 20.0)];
    let outline = Contour {
        segments: (0..4)
            .map(|i| {
                let [from, to] = [i, i + 1].map(|i| {
                    let (x, y) = corners[i % 4];
                    Point { x, y }
                });
                Segment::Line { from, to }
            })
            .collect(),
    };
    let hole = |x: f64| Contour {
        segments: [(0.0, 180.0), (180.0, 360.0)]
            .map(|(start_deg, end_deg)| Segment::Arc {
                center: Point { x, y: 10.0 },
                radius: 1.8,
                start_deg,
                end_deg,
                clockwise: false,
            })
            .to_vec(),
    };
    let plane = |layer: usize, net: Option<&str>| CopperItem::Region {
        layer,
        contour: outline.clone(),
        holes: pads.iter().map(|&(x, _)| hole(x)).collect(),
        net: net.map(str::to_string),
    };
    let mut copper = vec![plane(1, Some("GND")), plane(2, None)];
    copper.extend(pads.iter().map(|&(x, net)| CopperItem::Pad {
        number: None,
        net: net.map(str::to_string),
        inner: Vec::new(),
        layer: 4,
        at: Point { x, y: 10.0 },
        shape: PadShape::Round,
        size_x: 4.5,
        size_y: 4.5,
        bottom: None,
        rotation_deg: 0.0,
        hole: Some(Hole::Round { diameter: 3.0 }),
        plated: false,
        owner: None,
        tented: [None; 2],
        mask_expansion: [None; 2],
    }));
    board_model::Board {
        thickness: Some(1.6),
        layers: vec![
            layer(LAYERS[0], LayerKind::Copper, Some(Side::Top), 0.0),
            layer(LAYERS[1], LayerKind::Plane, None, 0.5),
            layer(LAYERS[2], LayerKind::Plane, None, 1.0),
            layer(LAYERS[3], LayerKind::Copper, Some(Side::Bottom), 1.565),
            all,
        ],
        outline: Outline {
            outer: outline,
            cutouts: Vec::new(),
        },
        copper,
        ..board_model::Board::default()
    }
}
