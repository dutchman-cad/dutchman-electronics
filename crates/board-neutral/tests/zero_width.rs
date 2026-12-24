//! Drawings and tracks of width zero, on boards built in code. The document has no line without a
//! width: silkscreen and mechanical lines get a stated one, and the others are left out.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Board, Contour, CopperItem, Graphic, Layer, LayerKind, Outline, Point, Segment, Side,
    StackPosition,
};
use board_neutral::convert;
use dutchman_board_core::{Budget, Disposition, Note};
use dutchman_board_model::{validate, Curve, CurveUse, Document, GraphicGeometry, NetRef};

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn square(x0: f64, y0: f64, side: f64) -> Contour {
    let corners = [
        p(x0, y0),
        p(x0 + side, y0),
        p(x0 + side, y0 + side),
        p(x0, y0 + side),
    ];
    let next = corners.iter().cycle().skip(1);
    Contour {
        segments: corners
            .iter()
            .zip(next)
            .map(|(from, to)| Segment::Line {
                from: *from,
                to: *to,
            })
            .collect(),
    }
}

fn layer(name: &str, kind: LayerKind, side: Option<Side>) -> Layer {
    Layer {
        name: name.into(),
        kind,
        side,
        position: (kind == LayerKind::Copper).then_some(StackPosition {
            depth: if side == Some(Side::Top) { 0.0 } else { 1.565 },
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    }
}

const COPPER: usize = 0;
const SILK: usize = 2;
const MECHANICAL: usize = 3;
const MASK: usize = 4;
const PASTE: usize = 5;
const OUTLINE: usize = 6;

fn board(graphics: Vec<Graphic>, copper: Vec<CopperItem>) -> Board {
    let top = Some(Side::Top);
    Board {
        name: "zero-width".into(),
        thickness: Some(1.6),
        layers: vec![
            layer("Top", LayerKind::Copper, top),
            layer("Bottom", LayerKind::Copper, Some(Side::Bottom)),
            layer("Silk", LayerKind::Silkscreen, top),
            layer("Mech", LayerKind::Other, None),
            layer("Mask", LayerKind::SolderMask, top),
            layer("Stencil", LayerKind::Paste, top),
            layer("Edge", LayerKind::Outline, None),
        ],
        outline: Outline {
            outer: square(0.0, 0.0, 20.0),
            cutouts: Vec::new(),
        },
        graphics,
        copper,
        ..Board::default()
    }
}

fn line(layer: usize, width: f64) -> Graphic {
    Graphic::Line {
        layer,
        from: p(1.0, 2.0),
        to: p(5.0, 2.0),
        width,
        owner: None,
    }
}

fn arc(layer: usize, width: f64) -> Graphic {
    Graphic::Arc {
        layer,
        center: p(10.0, 10.0),
        radius: 2.0,
        start_deg: 0.0,
        end_deg: 90.0,
        width,
        owner: None,
    }
}

fn area(layer: usize) -> Graphic {
    Graphic::Area {
        layer,
        contour: square(3.0, 3.0, 2.0),
        holes: Vec::new(),
        owner: None,
    }
}

fn converted(board: &Board) -> Document {
    let doc = convert(board, &[]).unwrap();
    let findings = validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    doc
}

fn width(doc: &Document, i: usize) -> Option<f64> {
    let graphic = doc.boards["board"].graphics.get(&format!("graphic-{i}"))?;
    graphic.stroke.as_ref().map(|s| s.width)
}

fn at<'a>(doc: &'a Document, path: &str) -> &'a Note {
    let found: Vec<_> = doc
        .notes
        .iter()
        .filter(|n| n.field_paths.iter().any(|p| p == path))
        .collect();
    let [note] = found[..] else {
        panic!("not one note at {path}: {:?}", doc.notes)
    };
    note
}

#[test]
fn silkscreen_and_mechanical_lines_get_a_stated_width_with_one_note() {
    let doc = converted(&board(
        vec![
            line(SILK, 0.0),
            arc(SILK, 0.0),
            line(MECHANICAL, 0.0),
            arc(MECHANICAL, 0.0),
            line(SILK, 0.25),
        ],
        Vec::new(),
    ));
    for i in 0..4 {
        assert_eq!(width(&doc, i), Some(0.1), "{i}");
    }
    assert_eq!(width(&doc, 4), Some(0.25));
    let note = at(&doc, "/graphics/0");
    assert_eq!(note.code, "geometry.approximated");
    assert_eq!(note.disposition, Disposition::Approximated);
    assert_eq!(note.count, 4);
    assert_eq!(
        note.field_paths,
        ["/graphics/0", "/graphics/1", "/graphics/2", "/graphics/3"]
    );
    assert!(note.message.contains("4 drawing(s)"), "{}", note.message);
    assert!(note.message.contains("0.1 mm"), "{}", note.message);
}

#[test]
fn a_filled_area_has_no_border_and_stays() {
    let doc = converted(&board(
        vec![area(SILK), area(MECHANICAL), area(COPPER)],
        vec![CopperItem::Region {
            layer: COPPER,
            contour: square(8.0, 3.0, 2.0),
            holes: Vec::new(),
            net: None,
        }],
    ));
    let out = &doc.boards["board"];
    for i in 0..3 {
        let graphic = &out.graphics[&format!("graphic-{i}")];
        assert!(matches!(graphic.geometry, GraphicGeometry::Area { .. }));
        assert!(graphic.stroke.is_none());
    }
    assert_eq!(out.copper_regions.len(), 1);
}

#[test]
fn lines_that_would_make_a_product_stay_out_and_name_the_layer_and_the_place() {
    for (layer, name) in [
        (COPPER, "\"Top\""),
        (MASK, "\"Mask\""),
        (PASTE, "\"Stencil\""),
        (OUTLINE, "\"Edge\""),
    ] {
        let doc = converted(&board(vec![line(layer, 0.0), arc(layer, 0.0)], Vec::new()));
        assert!(doc.boards["board"].graphics.is_empty(), "{name}");
        for (path, place) in [("/graphics/0", "(1.0000, 2.0000)"), ("/graphics/1", "(12")] {
            let note = at(&doc, path);
            assert_eq!(note.code, "target.feature_dropped");
            for words in [name, place, "width of zero", "omitted"] {
                assert!(note.message.contains(words), "{words}: {}", note.message);
            }
        }
    }
}

#[test]
fn a_copper_track_of_width_zero_is_left_out_in_plain_words() {
    let track = CopperItem::Track {
        layer: COPPER,
        from: p(1.0, 1.0),
        to: p(5.0, 1.0),
        width: 0.0,
        net: Some("GND".into()),
    };
    let arc = CopperItem::TrackArc {
        layer: COPPER,
        center: p(10.0, 10.0),
        radius: 2.0,
        start_deg: 0.0,
        end_deg: 90.0,
        width: 0.0,
        net: None,
    };
    let doc = converted(&board(Vec::new(), vec![track, arc]));
    assert!(doc.boards["board"].routes.is_empty());
    for path in ["/copper/0", "/copper/1"] {
        let note = at(&doc, path);
        for words in ["\"Top\"", "width of zero", "omitted"] {
            assert!(note.message.contains(words), "{words}: {}", note.message);
        }
    }
}

#[test]
fn a_line_or_a_track_of_no_length_is_a_dot_as_wide_as_its_pen() {
    let still = |layer: usize, width: f64| Graphic::Line {
        layer,
        from: p(4.0, 6.0),
        to: p(4.0, 6.0),
        width,
        owner: None,
    };
    let track = |width: f64| CopperItem::Track {
        layer: COPPER,
        from: p(7.0, 8.0),
        to: p(7.0, 8.0),
        width,
        net: Some("GND".into()),
    };
    let doc = converted(&board(
        vec![still(SILK, 0.3), still(SILK, 0.0)],
        vec![track(0.5), track(0.0)],
    ));
    let out = &doc.boards["board"];
    let dot = &out.graphics["graphic-0"];
    assert!(dot.stroke.is_none());
    assert_eq!(dot.filled, Some(true));
    let GraphicGeometry::Area { region } = &dot.geometry else {
        panic!("not an area: {:?}", dot.geometry)
    };
    assert_eq!(radius(&region.outer), 0.15);
    let copper = &out.copper_regions["copper-0"];
    assert!(matches!(&copper.net, NetRef::Net { id } if id == "net-GND"));
    assert_eq!(radius(&copper.regions[0].outer), 0.25);
    assert!(out.routes.is_empty());
    let note = at(&doc, "/graphics/0");
    assert_eq!(note.code, "target.intent_flattened");
    assert_eq!(note.field_paths, ["/graphics/0", "/copper/0"]);
    for path in ["/graphics/1", "/copper/1"] {
        assert!(at(&doc, path).message.contains("omitted"), "{path}");
    }
    assert_eq!(out.graphics.len(), 1);
    assert_eq!(out.copper_regions.len(), 1);
}

/// The radius of a path that goes round one circle.
fn radius(path: &[CurveUse]) -> f64 {
    let all: Vec<f64> = path
        .iter()
        .map(|used| match used.curve {
            Curve::Circle { radius, .. } | Curve::Arc { radius, .. } => radius,
            _ => panic!("not round: {used:?}"),
        })
        .collect();
    assert!(all.windows(2).all(|two| two[0] == two[1]), "{path:?}");
    *all.first().unwrap()
}

#[test]
fn a_width_that_is_negative_or_no_number_is_still_refused() {
    let doc = converted(&board(
        vec![
            line(SILK, -1.0),
            line(MECHANICAL, f64::NAN),
            line(SILK, 0.2),
        ],
        Vec::new(),
    ));
    assert_eq!(doc.boards["board"].graphics.len(), 1);
    assert_eq!(width(&doc, 2), Some(0.2));
    let negative = at(&doc, "/boards/board/graphics/graphic-0");
    assert!(
        negative.message.contains("dimension.not_positive"),
        "{}",
        negative.message
    );
    let no_number = at(&doc, "/graphics/1");
    assert!(
        no_number.message.contains("not a number"),
        "{}",
        no_number.message
    );
}
