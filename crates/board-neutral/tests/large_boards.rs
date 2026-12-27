//! Large reader boards built in code, from the reader model through the neutral document to both
//! writers. The work grows with the number of objects, not with its square, and a spent budget
//! refuses with a stable code. No test measures time.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Board, Contour, CopperItem, Layer, LayerKind, Outline, PadShape, Placement, Point, ReadError,
    Segment, Severity, Side, StackPosition, ViaProtection,
};
use board_neutral::{convert, convert_within};
use dutchman_board_core::{Budget, RefusalKind};

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn rectangle(x: f64, y: f64, width: f64, height: f64) -> Contour {
    let corners = [
        p(x, y),
        p(x + width, y),
        p(x + width, y + height),
        p(x, y + height),
    ];
    let segments = (0..4)
        .map(|i| Segment::Line {
            from: corners[i],
            to: corners[(i + 1) % 4],
        })
        .collect();
    Contour { segments }
}

fn circle(x: f64, y: f64, radius: f64) -> Contour {
    Contour {
        segments: vec![Segment::Arc {
            center: p(x, y),
            radius,
            start_deg: 0.0,
            end_deg: 360.0,
            clockwise: false,
        }],
    }
}

/// A copper layer; `depth` is where it lies in the stack.
fn layer(name: &str, side: Option<Side>, depth: Option<f64>) -> Layer {
    Layer {
        name: name.into(),
        kind: LayerKind::Copper,
        side,
        position: depth.map(|depth| StackPosition {
            depth,
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    }
}

/// A board of 300 mm by 300 mm: top copper, bottom copper, and the layer for all copper.
fn board() -> Board {
    Board {
        name: "large".into(),
        thickness: Some(1.6),
        layers: vec![
            layer("Top", Some(Side::Top), Some(0.0)),
            layer("Bottom", Some(Side::Bottom), Some(1.565)),
            layer("All", None, None),
        ],
        outline: Outline {
            outer: rectangle(0.0, 0.0, 300.0, 300.0),
            cutouts: Vec::new(),
        },
        ..Board::default()
    }
}

/// `count` parts of one through-hole pad, each with a track and a via on a net of its own.
fn crowded(count: usize) -> Board {
    let mut board = board();
    for i in 0..count {
        let at = p((i % 100) as f64 * 2.0 + 2.0, (i / 100) as f64 * 2.0 + 2.0);
        let net = Some(format!("N{i}"));
        board.components.push(Placement {
            designator: format!("R{i}"),
            footprint: "one-pad".into(),
            at,
            rotation_deg: 0.0,
            side: Side::Top,
            models: Vec::new(),
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            comment: String::new(),
            fitted: true,
            height: None,
            properties: Default::default(),
        });
        board.copper.push(CopperItem::Pad {
            number: Some("1".into()),
            net: net.clone(),
            inner: Vec::new(),
            layer: 2,
            at,
            shape: PadShape::Round,
            size_x: 1.0,
            size_y: 1.0,
            bottom: None,
            rotation_deg: 0.0,
            hole: Some(board_model::Hole::Round { diameter: 0.5 }),
            plated: true,
            owner: Some(format!("R{i}")),
            tented: [None; 2],
            mask_expansion: [None; 2],
        });
        board.copper.push(CopperItem::Track {
            layer: 1,
            from: at,
            to: p(at.x + 1.0, at.y),
            width: 0.2,
            net: net.clone(),
        });
        board.copper.push(CopperItem::Via {
            protection: ViaProtection::default(),
            net,
            at: p(at.x + 1.0, at.y),
            diameter: 0.6,
            drill: 0.3,
            tented: [None; 2],
            mask_expansion: [None; 2],
            layers: None,
        });
    }
    board
}

/// One plane with the holes that `shape` gives for each of `count` places on a grid.
fn plane(count: usize, shape: impl Fn(f64, f64) -> Vec<Contour>) -> Board {
    let mut board = board();
    board.copper.push(CopperItem::Region {
        layer: 0,
        contour: rectangle(1.0, 1.0, 298.0, 298.0),
        holes: (0..count)
            .flat_map(|i| shape((i % 100) as f64 * 2.0 + 3.0, (i / 100) as f64 * 2.0 + 3.0))
            .collect(),
        net: Some("GND".into()),
    });
    board
}

/// Two clearances that overlap, as around two vias that lie close together.
fn pair(x: f64, y: f64) -> Vec<Contour> {
    vec![circle(x, y, 0.4), circle(x + 0.5, y, 0.4)]
}

fn work(max_work_units: u64) -> Budget {
    Budget {
        max_work_units,
        ..Budget::default()
    }
}

#[test]
fn a_crowded_board_goes_through_both_writers_within_a_small_budget() {
    let n = 2000;
    let budget = work(600_000);
    let doc = convert_within(&crowded(n), &[], &budget).unwrap();
    let board = &doc.boards["board"];
    assert_eq!(board.components.len(), n);
    assert_eq!(board.routes.len(), n);
    assert_eq!(board.vias.len(), n);
    assert_eq!(board.nets.len(), n);
    // Every pad found the part that owns it, by its designator.
    for i in 0..n {
        assert_eq!(board.footprints[&format!("footprint-{i}")].pads.len(), 1);
    }
    let kicad = dutchman_board_format_kicad::encode(&doc, &budget, false).unwrap();
    let text = String::from_utf8(kicad.bytes).unwrap();
    assert_eq!(text.matches("(footprint ").count(), n);
    assert_eq!(text.matches("(segment ").count(), n);
    assert_eq!(text.matches("(via ").count(), n);
    let circuit = dutchman_board_format_tscircuit::encode(&doc, &budget, false).unwrap();
    let elements: Vec<serde_json::Value> = serde_json::from_slice(&circuit.bytes).unwrap();
    for kind in ["pcb_plated_hole", "pcb_trace", "pcb_via", "pcb_port"] {
        let found = elements.iter().filter(|e| e["type"] == kind).count();
        assert_eq!(found, n, "{kind}");
    }
}

#[test]
fn thousands_of_overlapping_holes_are_joined_in_near_linear_work() {
    // 5,000 holes; every one against every other would be 12,500,000 pairs of contours.
    let doc = convert_within(&plane(2500, pair), &[], &work(10_000_000)).unwrap();
    let regions = &doc.boards["board"].copper_regions["copper-0"].regions;
    assert_eq!(regions.len(), 1);
    assert_eq!(regions[0].holes.len(), 2500);
}

#[test]
fn a_part_of_the_plane_that_a_ring_of_holes_cuts_off_is_an_area_of_its_own() {
    // Four strips around each place leave an island of 0.6 mm by 0.6 mm inside them.
    let frame = |x: f64, y: f64| {
        vec![
            rectangle(x, y, 1.0, 0.2),
            rectangle(x, y + 0.8, 1.0, 0.2),
            rectangle(x, y, 0.2, 1.0),
            rectangle(x + 0.8, y, 0.2, 1.0),
        ]
    };
    let doc = convert_within(&plane(500, frame), &[], &work(10_000_000)).unwrap();
    let regions = &doc.boards["board"].copper_regions["copper-0"].regions;
    assert_eq!(regions.len(), 501);
    assert_eq!(regions[0].holes.len(), 500);
    assert!(regions[1..].iter().all(|r| r.holes.is_empty()));
}

#[test]
fn a_spent_work_budget_refuses_with_a_stable_code() {
    for board in [crowded(1000), plane(1000, pair)] {
        let refusal = convert_within(&board, &[], &work(500)).unwrap_err();
        assert_eq!(refusal.code, "budget.max_work_units");
        assert_eq!(refusal.kind, RefusalKind::Budget);
    }
}

#[test]
fn many_notes_refuse_when_the_report_is_too_long() {
    let notes = vec![
        board_model::Note {
            severity: Severity::Dropped,
            message: "An object was left out".into(),
        };
        5000
    ];
    let doc = convert_within(&board(), &notes, &Budget::default()).unwrap();
    assert!(doc.notes.len() >= 5000);
    // From the reader's notes, and from the note that each filled via gets.
    let mut filled = crowded(1000);
    for item in &mut filled.copper {
        if let CopperItem::Via { protection, .. } = item {
            protection.filled = Some(true);
        }
    }
    let small = Budget {
        max_output_bytes: 100_000,
        ..Budget::default()
    };
    for (board, notes) in [(board(), notes.as_slice()), (filled, &notes[..0])] {
        let refusal = convert_within(&board, notes, &small).unwrap_err();
        assert_eq!(refusal.code, "budget.max_output_bytes");
        assert_eq!(refusal.kind, RefusalKind::Budget);
    }
}

#[test]
fn an_invalid_board_names_a_few_findings_and_counts_them_all() {
    // Cutouts around the whole board: they leave no board, so none can be left out.
    let mut board = crowded(10);
    board.outline.cutouts = (1..=1000)
        .map(|i| {
            let out = f64::from(i) * 0.1;
            rectangle(-out, -out, 300.0 + 2.0 * out, 300.0 + 2.0 * out)
        })
        .collect();
    let refusal = convert_within(&board, &[], &Budget::default()).unwrap_err();
    assert_eq!(refusal.code, "convert.invalid");
    assert_eq!(refusal.kind, RefusalKind::Invalid);
    assert!(refusal.message.contains("1000 findings"), "{refusal}");
    assert!(refusal.message.len() < 4000, "{}", refusal.message.len());
    let ReadError::Invalid(message) = convert(&board, &[]).unwrap_err() else {
        panic!("another kind of error");
    };
    assert_eq!(message, refusal.message);
}

#[test]
fn thousands_of_bad_tracks_are_each_left_out_with_a_note() {
    let mut board = crowded(1000);
    for item in &mut board.copper {
        if let CopperItem::Track { width, .. } = item {
            *width = -1.0;
        }
    }
    let doc = convert_within(&board, &[], &work(600_000)).unwrap();
    let out = &doc.boards["board"];
    assert_eq!((out.routes.len(), out.vias.len()), (0, 1000));
    let named = |path: &String| path.starts_with("/boards/board/routes/copper-");
    let paths = doc.notes.iter().flat_map(|n| &n.field_paths);
    assert_eq!(paths.filter(|p| named(p)).count(), 1000);
}

#[test]
fn the_outline_widths_count_on_every_outline_layer() {
    // An outline of 200 lines, each with a width of 15 characters.
    let step = |i: u32| (f64::from(i) * 1.8).to_radians().sin_cos();
    let corner = |i: u32| p(150.0 + 100.0 * step(i).1, 150.0 + 100.0 * step(i).0);
    let outer = Contour {
        segments: (0..200)
            .map(|i| Segment::Line {
                from: corner(i),
                to: corner((i + 1) % 200),
            })
            .collect(),
    };
    let with_layers = |count: usize| {
        let mut board = board();
        board.outline.outer = outer.clone();
        board.outline_segment_widths = vec![vec![0.1234567890123; 200]];
        for i in 0..count {
            let mut edge = layer(&format!("Edge {i}"), None, None);
            edge.kind = LayerKind::Outline;
            board.layers.push(edge);
        }
        board
    };
    let doc = convert_within(&with_layers(1), &[], &work(1_500_000)).unwrap();
    let widths = &doc.boards["board"].layers["layer-3"].attributes["outline_widths"];
    assert_eq!(widths.len(), 200 * 16 - 1);
    // 1,000 layers would hold 3,199,000 bytes.
    let refusal = convert_within(&with_layers(1000), &[], &work(1_500_000)).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
}
