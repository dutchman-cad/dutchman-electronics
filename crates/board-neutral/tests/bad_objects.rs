//! Boards with one object that is not valid, built in code: the rest of the board converts, and
//! a note says what became of the object. Only an outline that is not certain refuses a board.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Board, Contour, CopperItem, DesignRule, Graphic, Hole, Keepout, Layer, LayerKind, Outline,
    PadPaste, PadShape, Placement, Point, RuleConstraint, Segment, Side, StackPosition, Variant,
    ViaProtection,
};
use board_neutral::{convert, convert_within, SOURCE_RULES};
use dutchman_board_core::{Budget, Note};
use dutchman_board_model::{
    sample_path, signed_area, validate, Document, DrillProfile, GraphicGeometry, LayerShape,
    NetRef, Region, Shape,
};

/// Millimeters: how close every number must be.
const TOL: f64 = 0.001;

fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= TOL, "{a} != {b}");
}

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn line(from: Point, to: Point) -> Segment {
    Segment::Line { from, to }
}

/// The closed contour through these corners.
fn polygon(corners: &[(f64, f64)]) -> Contour {
    let next = corners.iter().cycle().skip(1);
    let pairs = corners.iter().zip(next);
    Contour {
        segments: pairs.map(|(a, b)| line(p(a.0, a.1), p(b.0, b.1))).collect(),
    }
}

fn rectangle(x0: f64, y0: f64, x1: f64, y1: f64) -> Contour {
    polygon(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
}

/// Two triangles of 4 mm² each that meet at (4, 4).
fn eight() -> Contour {
    polygon(&[(2.0, 2.0), (6.0, 6.0), (6.0, 2.0), (2.0, 6.0)])
}

/// A contour that goes twice around the square from (4, 4) to (5, 5), and crosses itself at
/// (5, 5). The even-odd rule leaves that square open, and the nonzero rule fills it.
fn twice() -> Contour {
    polygon(&[
        (2.0, 2.0),
        (6.0, 2.0),
        (6.0, 5.0),
        (4.0, 5.0),
        (4.0, 4.0),
        (5.0, 4.0),
        (5.0, 6.0),
        (2.0, 6.0),
    ])
}

fn layer(name: &str, side: Side, depth: f64) -> Layer {
    Layer {
        name: name.into(),
        kind: LayerKind::Copper,
        side: Some(side),
        position: Some(StackPosition {
            depth,
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    }
}

/// A board of 20 mm by 10 mm with two copper layers, a layer for all copper, and this copper.
fn board(copper: Vec<CopperItem>) -> Board {
    let mut all = layer("All", Side::Top, 0.0);
    (all.side, all.position) = (None, None);
    Board {
        name: "bad-object".into(),
        thickness: Some(1.6),
        layers: vec![
            layer("Top", Side::Top, 0.0),
            layer("Bottom", Side::Bottom, 1.565),
            all,
        ],
        outline: Outline {
            outer: rectangle(0.0, 0.0, 20.0, 10.0),
            cutouts: Vec::new(),
        },
        copper,
        ..Board::default()
    }
}

fn track(layer: usize, width: f64) -> CopperItem {
    CopperItem::Track {
        layer,
        from: p(1.0, 1.0),
        to: p(5.0, 1.0),
        width,
        net: None,
    }
}

fn region(contour: Contour, holes: Vec<Contour>) -> CopperItem {
    CopperItem::Region {
        layer: 0,
        contour,
        holes,
        net: Some("GND".into()),
    }
}

/// Pin 1 of J1 at (4, 6), on all copper, with an unplated round hole of 1.2 mm.
fn pad(size_x: f64, size_y: f64) -> CopperItem {
    CopperItem::Pad {
        number: Some("1".into()),
        net: Some("GND".into()),
        inner: Vec::new(),
        layer: 2,
        at: p(4.0, 6.0),
        shape: PadShape::Round,
        size_x,
        size_y,
        bottom: None,
        rotation_deg: 0.0,
        hole: Some(Hole::Round { diameter: 1.2 }),
        plated: false,
        owner: Some("J1".into()),
        tented: [Some(true), Some(false)],
        mask_expansion: [None, Some(0.1)],
    }
}

fn part(x: f64) -> Placement {
    Placement {
        designator: "J1".into(),
        footprint: "Header".into(),
        at: p(x, 6.0),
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
    }
}

/// Converts a board and checks that the result is valid, with its notes.
fn converted(board: &Board) -> Document {
    let doc = convert(board, &[]).unwrap();
    let findings = validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    doc
}

/// The one note with this path.
fn note<'a>(doc: &'a Document, path: &str) -> &'a Note {
    let mut found = doc
        .notes
        .iter()
        .filter(|n| n.field_paths.iter().any(|p| p == path));
    match (found.next(), found.next()) {
        (Some(note), None) => note,
        _ => panic!("not one note at {path}: {:?}", doc.notes),
    }
}

/// Checks the note at `path`: its code, and the pieces of text it must hold.
fn says(doc: &Document, path: &str, code: &str, words: &[&str]) {
    let note = note(doc, path);
    assert_eq!(note.code, code);
    for word in words {
        assert!(note.message.contains(word), "{word}: {}", note.message);
    }
}

/// The area of an outer contour, and of each of its holes.
fn areas(region: &Region) -> (f64, Vec<f64>) {
    let area = |path: &[dutchman_board_model::CurveUse]| signed_area(&sample_path(path, 64)).abs();
    (
        area(&region.outer),
        region.holes.iter().map(|h| area(h)).collect(),
    )
}

const DROPPED: &str = "target.feature_dropped";
const REPAIRED: &str = "source.recovery_applied";
const CROSSES: &str = "region.self_intersecting";
const COPPER: &str = "/boards/board/copper_regions/copper-0";

#[test]
fn segments_without_a_length_are_left_out_of_every_contour() {
    // Each corner twice, and an arc of no radius at the last one.
    let still = |corners: &[(f64, f64)]| {
        let twice: Vec<_> = corners.iter().flat_map(|c| [*c, *c]).collect();
        let mut contour = polygon(&twice);
        let last = corners[corners.len() - 1];
        let at = contour.segments.len() - 1;
        contour.segments.insert(
            at,
            Segment::Arc {
                center: p(last.0, last.1),
                radius: 0.0,
                start_deg: 0.0,
                end_deg: 90.0,
                clockwise: false,
            },
        );
        contour
    };
    let square = |x: f64, y: f64, size: f64| {
        still(&[(x, y), (x + size, y), (x + size, y + size), (x, y + size)])
    };
    let mut source = board(vec![region(
        square(1.0, 1.0, 8.0),
        vec![square(2.0, 2.0, 3.0)],
    )]);
    source.outline.outer = still(&[(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)]);
    source.outline.cutouts = vec![square(15.0, 5.0, 2.0)];
    source.graphics = vec![Graphic::Area {
        layer: 0,
        contour: square(11.0, 2.0, 1.0),
        holes: Vec::new(),
        owner: None,
    }];
    let doc = converted(&source);
    let out = &doc.boards["board"];
    let GraphicGeometry::Area { region: drawn } = &out.graphics["graphic-0"].geometry else {
        panic!("not an area");
    };
    let copper = &out.copper_regions["copper-0"].regions;
    assert_eq!(copper.len(), 1);
    for (region, outer, hole) in [
        (&out.boundary[0], 200.0, Some(4.0)),
        (&copper[0], 64.0, Some(9.0)),
        (drawn, 1.0, None),
    ] {
        assert_eq!(region.outer.len(), 4);
        assert!(region.holes.iter().all(|h| h.len() == 4));
        let (area, holes) = areas(region);
        near(area, outer);
        assert_eq!(holes.len(), usize::from(hole.is_some()));
        near(holes.iter().sum(), hole.unwrap_or(0.0));
    }
    // Nothing is lost, so no note names one of these objects.
    let named = |n: &&Note| n.field_paths.iter().any(|p| p.starts_with("/boards/"));
    assert_eq!(doc.notes.iter().filter(named).count(), 0);
}

#[test]
fn a_contour_with_nothing_left_is_an_object_left_out() {
    let nothing = || polygon(&[(3.0, 3.0), (3.0, 3.0), (3.0, 3.0)]);
    let mut source = board(vec![
        region(nothing(), Vec::new()),
        region(rectangle(1.0, 1.0, 9.0, 9.0), vec![nothing()]),
    ]);
    source.graphics = vec![Graphic::Path {
        layer: 0,
        contour: nothing(),
        width: 0.2,
        owner: None,
    }];
    let doc = converted(&source);
    let out = &doc.boards["board"];
    assert!(out.graphics.is_empty());
    assert_eq!(out.copper_regions.len(), 1);
    says(&doc, COPPER, DROPPED, &["path.empty"]);
    let drawing = "/boards/board/graphics/graphic-0";
    says(&doc, drawing, DROPPED, &["path.empty"]);
    // A hole that is nothing cuts nothing, so its area stays.
    let (area, holes) = areas(&out.copper_regions["copper-1"].regions[0]);
    near(area, 64.0);
    assert!(holes.is_empty());
    let hole = "/boards/board/copper_regions/copper-1/regions/0/holes/0";
    says(&doc, hole, DROPPED, &["encloses nothing"]);
}

#[test]
fn a_pad_with_a_size_of_zero_keeps_its_hole_and_has_no_copper() {
    for (size_y, noted) in [(0.0, false), (1.0, true)] {
        let mut source = board(vec![pad(0.0, size_y)]);
        source.components = vec![part(4.0)];
        let doc = converted(&source);
        let out = &doc.boards["board"];
        let own = &out.footprints["footprint-0"].pads["pad-0"];
        for layer in ["layer-0", "layer-1"] {
            assert_eq!(own.padstack.layers[layer], LayerShape::NoCopper);
        }
        let [drill] = own.drills.as_slice() else {
            panic!("{:?}", own.drills);
        };
        let DrillProfile::Round { diameter } = drill.profile else {
            panic!("{:?}", drill.profile);
        };
        near(diameter, 1.2);
        assert_eq!(own.number.as_deref(), Some("1"));
        assert!(own.padstack.tenting["mask-Top"]);
        near(own.padstack.margins["mask-Bottom"].absolute.unwrap(), 0.1);
        let net = NetRef::Net {
            id: "net-GND".into(),
        };
        assert_eq!(out.components["component-0"].pad_nets["pad-0"], net);
        // A size of zero in one direction only is not something our boards explain.
        let sizes = doc
            .notes
            .iter()
            .filter(|n| n.field_paths.contains(&"/copper/0/size".to_string()));
        assert_eq!(sizes.count(), usize::from(noted));
        if noted {
            let words = ["2 layer(s)", "one direction only"];
            says(&doc, "/copper/0/size", DROPPED, &words);
        }
        let kicad = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
        let text = String::from_utf8(kicad.bytes).unwrap();
        assert!(text.contains("np_thru_hole"), "{text}");
    }
}

#[test]
fn a_figure_eight_is_two_areas_that_share_out_its_holes() {
    let hole = rectangle(5.1, 3.8, 5.5, 4.2);
    let doc = converted(&board(vec![region(eight(), vec![hole]), track(1, 0.2)]));
    let out = &doc.boards["board"];
    let regions = &out.copper_regions["copper-0"].regions;
    assert_eq!(regions.len(), 2);
    let mut cut = 0;
    for part in regions {
        let (area, holes) = areas(part);
        near(area, 4.0);
        let right = sample_path(&part.outer, 1).iter().all(|q| q.x > 3.999);
        assert_eq!(holes.len(), usize::from(right));
        for hole in holes {
            near(hole, 0.16);
            cut += 1;
        }
    }
    assert_eq!(cut, 1);
    assert_eq!(out.routes.len(), 1);
    let path = format!("{COPPER}/regions/0");
    let words = [CROSSES, &path, "(4.0000, 4.0000) mm", "2 contour(s)"];
    says(&doc, &path, REPAIRED, &words);
}

#[test]
fn a_hole_in_the_smaller_part_of_a_crossing_area_is_not_lost() {
    // The lines y = x and y = (8 - x) * 5 / 6 cross at x = 40 / 11.
    let contour = polygon(&[(2.0, 2.0), (8.0, 8.0), (8.0, 0.0), (2.0, 5.0)]);
    let hole = rectangle(2.2, 3.2, 2.5, 3.6);
    let doc = converted(&board(vec![region(contour, vec![hole])]));
    let regions = &doc.boards["board"].copper_regions["copper-0"].regions;
    let mut found: Vec<_> = regions.iter().map(areas).collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(found.len(), 2);
    near(found[0].0, 27.0 / 11.0);
    near(found[0].1.iter().sum(), 0.12);
    near(found[1].0, 192.0 / 11.0);
    assert!(found[1].1.is_empty());
}

#[test]
fn an_area_that_overlaps_itself_is_left_out_with_a_note() {
    let doc = converted(&board(vec![region(twice(), Vec::new()), track(0, 0.2)]));
    let out = &doc.boards["board"];
    assert!(out.copper_regions.is_empty());
    assert_eq!(out.routes.len(), 1);
    let named = format!("{COPPER}/regions/0");
    let words = [
        CROSSES,
        &named,
        "(5.0000, 5.0000) mm",
        "which part is filled",
    ];
    says(&doc, COPPER, DROPPED, &words);
}

/// The contour of [`twice`] with the square that it goes around twice 0.004 mm high.
fn barely_twice() -> Contour {
    polygon(&[
        (2.0, 2.0),
        (6.0, 2.0),
        (6.0, 5.0),
        (4.0, 5.0),
        (4.0, 4.996),
        (5.0, 4.996),
        (5.0, 6.0),
        (2.0, 6.0),
    ])
}

#[test]
fn a_sliver_that_is_gone_around_twice_does_not_cost_the_area() {
    let doc = converted(&board(vec![region(barely_twice(), Vec::new())]));
    let regions = &doc.boards["board"].copper_regions["copper-0"].regions;
    // 4 x 3 below y = 5 and 3 x 1 above it, as the nonzero rule filled it before.
    near(regions.iter().map(|r| areas(r).0).sum(), 15.0);
    let named = format!("{COPPER}/regions/0");
    let words = [CROSSES, "1 sliver(s) of 0.004000 mm2", "count once"];
    says(&doc, &named, REPAIRED, &words);
}

#[test]
fn a_crossing_drawing_becomes_one_drawing_for_each_area() {
    let mut source = board(Vec::new());
    source.graphics = vec![Graphic::Area {
        layer: 0,
        contour: eight(),
        holes: Vec::new(),
        owner: None,
    }];
    let doc = converted(&source);
    let graphics = &doc.boards["board"].graphics;
    assert_eq!(graphics.len(), 2);
    for id in ["graphic-0", "graphic-0-part-2"] {
        let GraphicGeometry::Area { region } = &graphics[id].geometry else {
            panic!("not an area");
        };
        near(areas(region).0, 4.0);
        assert_eq!(graphics[id].layer, "layer-0");
    }
    let path = "/boards/board/graphics/graphic-0/geometry/region";
    says(&doc, path, REPAIRED, &[CROSSES]);
}

#[test]
fn a_crossing_hole_becomes_the_holes_it_is_made_of() {
    let plane = rectangle(1.0, 1.0, 9.0, 9.0);
    let doc = converted(&board(vec![region(plane, vec![eight()])]));
    let regions = &doc.boards["board"].copper_regions["copper-0"].regions;
    assert_eq!(regions.len(), 1);
    let (area, holes) = areas(&regions[0]);
    near(area, 64.0);
    assert_eq!(holes.len(), 2);
    near(holes.iter().sum(), 8.0);
    let path = format!("{COPPER}/regions/0/holes/0");
    let words = [CROSSES, &path, "(4.0000, 4.0000) mm"];
    says(&doc, &path, REPAIRED, &words);
}

#[test]
fn a_hole_that_is_not_certain_is_left_out_and_the_note_says_that_copper_was_added() {
    let plane = rectangle(1.0, 1.0, 9.0, 9.0);
    let square = rectangle(7.0, 7.0, 8.0, 8.0);
    let doc = converted(&board(vec![region(plane, vec![twice(), square])]));
    let regions = &doc.boards["board"].copper_regions["copper-0"].regions;
    assert_eq!(regions.len(), 1);
    let (area, holes) = areas(&regions[0]);
    near(area, 64.0);
    assert_eq!(holes.len(), 1);
    near(holes[0], 1.0);
    let path = format!("{COPPER}/regions/0/holes/0");
    let place = "(5.0000, 5.0000) mm";
    let words = [CROSSES, &path, place, "copper was added there"];
    says(&doc, &path, DROPPED, &words);
}

#[test]
fn a_custom_pad_that_crosses_itself_is_the_union_of_its_areas() {
    let item = CopperItem::PolygonPad {
        number: Some("1".into()),
        net: None,
        inner: Vec::new(),
        layer: 0,
        at: p(4.0, 4.0),
        shapes: vec![eight()],
        bottom: None,
        hole: None,
        plated: false,
        owner: None,
        tented: [None; 2],
        mask_expansion: [None; 2],
    };
    let doc = converted(&board(vec![item]));
    let own = &doc.boards["board"].footprints["loose-footprint-0"].pads["pad-0"];
    let LayerShape::Shape {
        shape: Shape::Custom { operations },
        ..
    } = &own.padstack.layers["layer-0"]
    else {
        panic!("{:?}", own.padstack);
    };
    assert_eq!(operations.len(), 2);
    for operation in operations {
        near(areas(&operation.region).0, 4.0);
    }
    let shape =
        "/boards/board/footprints/loose-footprint-0/pads/pad-0/padstack/layers/layer-0/shape";
    let path = format!("{shape}/operations/0/region");
    // The pad's frame has its origin at (4, 4) on the board.
    let words = [CROSSES, "(0.0000, 0.0000) mm in the pad's own frame"];
    says(&doc, &path, REPAIRED, &words);
}

#[test]
fn a_step_back_of_rounding_in_the_outline_is_repaired() {
    // The lower edge runs 0.004 mm too far and steps back to the corner.
    let mut source = board(Vec::new());
    source.outline.outer = polygon(&[
        (0.0, 0.0),
        (20.004, 0.0),
        (20.0, 0.000004),
        (20.0, -0.000001),
        (20.0, 10.0),
        (0.0, 10.0),
    ]);
    source.outline.cutouts = vec![rectangle(4.0, 4.0, 6.0, 6.0)];
    let doc = converted(&source);
    let boundary = &doc.boards["board"].boundary;
    assert_eq!(boundary.len(), 1);
    let (area, holes) = areas(&boundary[0]);
    near(area, 200.0);
    assert_eq!(holes.len(), 1);
    near(holes[0], 4.0);
    let points = sample_path(&boundary[0].outer, 1);
    let widest = points.iter().map(|q| q.x).fold(0.0, f64::max);
    near(widest, 20.0);
    let path = "/boards/board/boundary/0";
    let words = [CROSSES, path, "(20.0000, 0.0000) mm", "enclose nothing"];
    says(&doc, path, REPAIRED, &words);
}

#[test]
fn a_cutout_outside_the_board_is_left_out() {
    // A 20 mm by 10 mm board, one 1 mm square cutout to its right and one inside it.
    let mut source = board(Vec::new());
    source.outline.cutouts = vec![
        rectangle(30.0, 2.0, 31.0, 3.0),
        rectangle(4.0, 4.0, 5.0, 5.0),
    ];
    let doc = converted(&source);
    let (outer, holes) = areas(&doc.boards["board"].boundary[0]);
    near(outer, 200.0);
    assert_eq!(holes.len(), 1);
    near(holes[0], 1.0);
    let path = "/boards/board/boundary/0/holes/0";
    says(
        &doc,
        path,
        DROPPED,
        &["outside the board outline", "cuts nothing"],
    );
}

#[test]
fn a_cutout_around_the_whole_board_is_not_left_out() {
    let mut source = board(Vec::new());
    source.outline.cutouts = vec![rectangle(-1.0, -1.0, 21.0, 11.0)];
    let refusal = convert_within(&source, &[], &Budget::default()).unwrap_err();
    assert_eq!(refusal.code, "convert.invalid");
    assert!(refusal.message.contains("region.hole_outside"), "{refusal}");
}

/// An outline with steps shorter than a hair, which crosses itself because of them. It is a
/// rectangle of 12 by 8 mm with a quarter circle and a cut corner.
fn hairs() -> Vec<Segment> {
    let arc = |start_deg: f64, end_deg: f64| Segment::Arc {
        center: p(1.0, 1.0),
        radius: 1.0,
        start_deg,
        end_deg,
        clockwise: false,
    };
    let a = 0.0008;
    // The arc's own end, `a` before its lowest point, and there the outline goes to the lowest
    // point and back. At the right it steps back under the line that it came along, so the line
    // that comes next crosses that one.
    let stop = 270.0 - f64::to_degrees(a);
    let low = p(1.0 - f64::sin(a), 1.0 - f64::cos(a));
    vec![
        arc(180.0, stop),
        arc(stop, 270.0),
        line(p(1.0, 0.0), low),
        arc(stop, 270.0),
        line(p(1.0, 0.0), p(9.0, 0.0)),
        line(p(9.0, 0.0), p(9.0 - 0.9 * a, -0.8 * a)),
        line(p(9.0 - 0.9 * a, -0.8 * a), p(12.0, 4.0 - a)),
        line(p(12.0, 4.0 - a), p(12.0, 8.0)),
        line(p(12.0, 8.0), p(0.0, 8.0)),
        line(p(0.0, 8.0), p(0.0, 1.0)),
    ]
}

#[test]
fn steps_shorter_than_a_hair_leave_an_outline_that_crosses_itself() {
    let mut source = board(vec![track(0, 0.2)]);
    source.outline.outer = Contour { segments: hairs() };
    let doc = converted(&source);
    let outer = &doc.boards["board"].boundary[0].outer;
    assert!(outer.len() < 10, "{outer:?}");
    // The rectangle of 12 by 8 mm, less the corner at the lower right (6 square millimeters)
    // and what the quarter circle leaves out of the lower left one.
    let area = signed_area(&sample_path(outer, 200));
    let wanted = 96.0 - 6.0 - (1.0 - std::f64::consts::FRAC_PI_4);
    assert!((area - wanted).abs() < 0.02, "{area} != {wanted}");
    says(
        &doc,
        "/boards/board/boundary/0",
        "target.setting_derived",
        &["crossed itself", "0.01 mm", "moved by more than"],
    );
}

/// The same outline with its upper right corner rounded by 181 lines of 0.0087 mm. Those lines
/// are what was drawn, so they stay.
#[test]
fn a_corner_drawn_as_short_lines_keeps_them_when_steps_are_taken_out() {
    let count = 181;
    let corner: Vec<_> = (0..=count)
        .map(|i| {
            let turn = std::f64::consts::FRAC_PI_2 * f64::from(i) / f64::from(count);
            p(11.0 + turn.cos(), 7.0 + turn.sin())
        })
        .collect();
    let mut segments = hairs();
    // The last three lines are the right, the upper, and the left edge.
    segments.truncate(segments.len() - 3);
    segments.push(line(p(12.0, 4.0 - 0.0008), corner[0]));
    segments.extend(corner.windows(2).map(|w| line(w[0], w[1])));
    segments.push(line(corner[corner.len() - 1], p(0.0, 8.0)));
    segments.push(line(p(0.0, 8.0), p(0.0, 1.0)));
    let mut source = board(vec![track(0, 0.2)]);
    source.outline.outer = Contour { segments };
    let doc = converted(&source);
    let outer = &doc.boards["board"].boundary[0].outer;
    assert!(outer.len() >= 181 + 3, "{}", outer.len());
    says(
        &doc,
        "/boards/board/boundary/0",
        "target.setting_derived",
        &["crossed itself", "moved by more than"],
    );
}

#[test]
fn steps_shorter_than_a_hair_are_taken_out_of_a_cutout() {
    let mut source = board(Vec::new());
    source.outline.outer = rectangle(-5.0, -5.0, 20.0, 15.0);
    source.outline.cutouts = vec![Contour { segments: hairs() }];
    let doc = converted(&source);
    let (_, holes) = areas(&doc.boards["board"].boundary[0]);
    assert_eq!(holes.len(), 1);
    let wanted = 96.0 - 6.0 - (1.0 - std::f64::consts::FRAC_PI_4);
    assert!((holes[0].abs() - wanted).abs() < 0.02, "{holes:?}");
    says(
        &doc,
        "/boards/board/boundary/0/holes/0",
        "target.setting_derived",
        &["A cutout of the board outline", "moved by more than"],
    );
}

#[test]
fn an_outline_that_is_not_certain_refuses_and_says_where_it_crosses() {
    let mut hourglass = board(Vec::new());
    hourglass.outline.outer = polygon(&[(0.0, 0.0), (20.0, 10.0), (20.0, 0.0), (0.0, 10.0)]);
    let mut cutout = board(Vec::new());
    cutout.outline.cutouts = vec![twice()];
    for (source, words) in [
        (
            hourglass,
            ["The board outline crosses", "(10.0000, 5.0000) mm"],
        ),
        (
            cutout,
            ["A cutout of the board outline", "(5.0000, 5.0000) mm"],
        ),
    ] {
        let refusal = convert_within(&source, &[], &Budget::default()).unwrap_err();
        assert_eq!(refusal.code, "convert.invalid");
        for word in words.into_iter().chain([CROSSES]) {
            assert!(refusal.message.contains(word), "{word}: {refusal}");
        }
    }
}

#[test]
fn what_validation_refuses_in_one_object_leaves_that_object_out() {
    let mut via = CopperItem::Via {
        protection: ViaProtection::default(),
        net: None,
        at: p(12.0, 5.0),
        diameter: 0.6,
        drill: 0.3,
        tented: [None; 2],
        mask_expansion: [None; 2],
        layers: None,
    };
    let good = via.clone();
    if let CopperItem::Via { drill, .. } = &mut via {
        *drill = 0.0;
    }
    let mut slot = pad(2.0, 2.0);
    if let CopperItem::Pad { hole, .. } = &mut slot {
        *hole = Some(Hole::Slot {
            width: 1.0,
            length: 0.5,
            rotation_deg: 0.0,
        });
    }
    let copper = vec![
        track(0, -1.0),
        track(9, 0.2),
        via,
        slot,
        track(1, 0.2),
        good,
    ];
    let mut source = board(copper);
    source.components = vec![part(4.0)];
    let doc = converted(&source);
    let out = &doc.boards["board"];
    assert_eq!(out.routes.keys().collect::<Vec<_>>(), ["copper-4"]);
    assert_eq!(out.vias.keys().collect::<Vec<_>>(), ["copper-5"]);
    // The pad goes, and its part stays without it.
    assert!(out.footprints["footprint-0"].pads.is_empty());
    assert!(out.components["component-0"].pad_nets.is_empty());
    let own = "footprints/footprint-0/pads/pad-3";
    for (object, code, field) in [
        ("routes/copper-0", "dimension.not_positive", "width"),
        ("routes/copper-1", "ref.missing", "layer"),
        (
            "vias/copper-2",
            "dimension.not_positive",
            "drills/0/profile",
        ),
        (own, "drill.invalid", "drills/0/profile"),
    ] {
        let path = format!("/boards/board/{object}");
        let named = format!("{code} at {path}/{field}");
        says(&doc, &path, DROPPED, &[&named]);
    }
}

#[test]
fn a_part_that_is_not_valid_goes_with_its_pads_and_variant_entries() {
    let mut source = board(vec![pad(2.0, 2.0), track(0, 0.2)]);
    // Farther out than any coordinate of the document may be.
    source.components = vec![part(200_000.0)];
    source.variants = vec![Variant {
        name: "Lite".into(),
        not_fitted: vec!["J1".into()],
        ..Variant::default()
    }];
    // Its keepout stays, without it.
    source.keepouts = vec![Keepout {
        contour: rectangle(8.0, 2.0, 10.0, 4.0),
        layers: vec![0],
        tracks: Some(true),
        vias: Some(true),
        pads: Some(true),
        pours: Some(true),
        parts: Some(true),
        owner: Some("J1".into()),
        ..Keepout::default()
    }];
    let doc = converted(&source);
    let out = &doc.boards["board"];
    assert_eq!(out.keepouts["keepout-0"].owner, None);
    says(
        &doc,
        "/boards/board/keepouts/keepout-0/owner",
        DROPPED,
        &["The part this belongs to was left out"],
    );
    assert!(out.components.is_empty() && out.footprints.is_empty());
    assert_eq!(out.routes.len(), 1);
    assert_eq!(out.variants.len(), 1);
    assert!(out.variants.values().all(|v| v.overrides.is_empty()));
    let words = ["coordinate.range", "Its pads are left out with it."];
    says(
        &doc,
        "/boards/board/components/component-0",
        DROPPED,
        &words,
    );
}

/// A source that gives its copper 0 mm does not know the thickness. The board still converts.
#[test]
fn copper_of_zero_thickness_has_an_unknown_thickness() {
    let mut source = board(vec![track(0, 0.2)]);
    if let Some(position) = &mut source.layers[0].position {
        position.thickness = 0.0;
    }
    let doc = converted(&source);
    let stack = doc.boards["board"].stackup.as_ref().unwrap();
    near(stack.nominal_thickness.unwrap(), 1.6);
    let of = |id: &str| {
        let mut found = stack.strata.iter();
        found.find(|s| s.layer.as_deref() == Some(id)).unwrap()
    };
    let top = of("layer-0");
    assert_eq!((top.thickness, top.z_bottom), (None, None));
    near(top.z_top.unwrap(), 0.0);
    near(of("layer-1").thickness.unwrap(), 0.035);
    let path = "/layers/0/position/thickness";
    says(&doc, path, DROPPED, &["\"Top\"", "0 mm", "unknown"]);
    let kicad = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false);
    assert!(kicad.is_ok());
}

/// A cutout needs an outline to cut.
#[test]
fn cutouts_without_an_outline_are_noted() {
    let mut source = board(vec![track(0, 0.2)]);
    source.outline.outer = Contour {
        segments: Vec::new(),
    };
    source.outline.cutouts = vec![rectangle(2.0, 2.0, 4.0, 4.0)];
    let doc = converted(&source);
    assert!(doc.boards["board"].boundary.is_empty());
    says(&doc, "/outline/cutouts", DROPPED, &["1 cutout(s)"]);
}

/// The first contours for a layer count, and others for it are not lost in silence.
#[test]
fn a_second_shape_for_one_inner_layer_is_noted() {
    let mut twice = pad(1.5, 1.5);
    if let CopperItem::Pad { inner, .. } = &mut twice {
        *inner = vec![
            (1, vec![rectangle(3.0, 5.0, 5.0, 7.0)]),
            (1, vec![rectangle(3.0, 5.0, 5.0, 7.0)]),
            (1, vec![rectangle(3.5, 5.5, 4.5, 6.5)]),
        ];
    }
    let mut source = board(vec![twice]);
    source.components = vec![part(4.0)];
    let doc = converted(&source);
    says(&doc, "/copper/0/inner", DROPPED, &["1 more shape(s)"]);
}

/// Paste belongs to the face its pad is on. A pad on all copper has no such face.
#[test]
fn paste_without_a_face_is_noted() {
    let mut source = board(vec![pad(1.5, 1.5)]);
    source.components = vec![part(4.0)];
    source.pad_paste.insert(0, PadPaste::Own(0.1));
    let doc = converted(&source);
    says(&doc, "/pad_paste", DROPPED, &["1 pad(s)"]);
}

#[test]
fn a_rule_that_is_not_valid_keeps_only_its_source_record() {
    let mut source = board(vec![track(0, 0.2)]);
    source.design_rules = vec![DesignRule {
        name: "Width".into(),
        kind: "Width".into(),
        scopes: vec!["All".into()],
        board_wide: true,
        enabled: true,
        priority: Some(1),
        least_clearance: None,
        constraint: Some(RuleConstraint::TrackWidth {
            min: Some(0.5),
            preferred: Some(0.3),
            max: Some(0.1),
        }),
        ..DesignRule::default()
    }];
    let doc = converted(&source);
    assert!(doc.boards["board"].rules.is_empty());
    let record = &doc.extensions[SOURCE_RULES].value["rules"][0];
    assert_eq!(record["name"], "Width");
    assert!(record.get("rule").is_none());
    let path = "/boards/board/rules/rule-0";
    says(&doc, path, DROPPED, &["number.out_of_range"]);
}

#[test]
fn copper_on_layers_the_board_does_not_have_is_left_out() {
    let mut lost = pad(1.5, 1.5);
    if let CopperItem::Pad { layer, .. } = &mut lost {
        *layer = 9;
    }
    let via = CopperItem::Via {
        protection: ViaProtection::default(),
        net: None,
        at: p(12.0, 5.0),
        diameter: 0.6,
        drill: 0.3,
        tented: [None; 2],
        mask_expansion: [None; 2],
        layers: Some((0, 9)),
    };
    let doc = converted(&board(vec![lost, via, track(0, 0.2)]));
    let out = &doc.boards["board"];
    assert!(out.vias.is_empty() && out.components.is_empty());
    assert_eq!(out.routes.len(), 1);
    says(&doc, "/copper/0", DROPPED, &["does not have"]);
    says(
        &doc,
        "/copper/1",
        DROPPED,
        &["not copper layers of the board"],
    );
}

/// A rounded rectangle from (`x0`, `y0`), 60 by 40 mm with corners of 1.7 mm, in which the lower
/// edge meets the lower left corner with a step of 0.0008 mm to the wrong side: the corner arc's
/// end, a line that goes on, a piece of the arc that goes back, and a second step back on a small
/// arc. The centers and ends are a few millionths of a millimeter apart, as rounded numbers are.
/// A sliver of those steps is left when the contour is only cut where it meets itself.
fn slipped(x0: f64, y0: f64) -> Contour {
    let (x1, y1, r) = (x0 + 60.0, y0 + 40.0, 1.7);
    let (step, small, off, low) = (0.0008, 0.127, 0.000_005, 0.000_002_5);
    let (from, to) = (x0 + r, x0 + r + step);
    let center = to + off;
    let before = 270.0 - f64::asin((step + off) / r).to_degrees();
    let past = 270.0 - f64::asin(off / r).to_degrees();
    let arc = |x: f64, y: f64, radius: f64, start_deg: f64, end_deg: f64| Segment::Arc {
        center: p(x, y),
        radius,
        start_deg,
        end_deg,
        clockwise: end_deg < start_deg,
    };
    Contour {
        segments: vec![
            arc(center, y0 + r, r, 180.0, before),
            line(p(from, y0), p(to, y0)),
            arc(center, y0 + r, r, past, before),
            arc(
                to,
                y0 + small - low,
                small,
                270.0,
                270.0 - (step / small).to_degrees(),
            ),
            line(p(to, y0 - low), p(x1 - r, y0)),
            arc(x1 - r, y0 + r, r, 270.0, 360.0),
            line(p(x1, y0 + r), p(x1, y1 - r)),
            arc(x1 - r, y1 - r, r, 0.0, 90.0),
            line(p(x1 - r, y1), p(center, y1)),
            arc(center, y1 - r, r, 90.0, 180.0),
            line(p(center - r, y1 - r), p(center - r, y0 + r)),
        ],
    }
}

/// The contour mirrored left to right about `x = middle`, run the other way round, so that it
/// still turns as it did.
fn mirrored(contour: &Contour, middle: f64) -> Contour {
    let turned = |q: Point| p(2.0 * middle - q.x, q.y);
    let segments = contour.segments.iter().rev().map(|s| match *s {
        Segment::Line { from, to } => line(turned(to), turned(from)),
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            clockwise,
        } => Segment::Arc {
            center: turned(center),
            radius,
            start_deg: 180.0 - end_deg,
            end_deg: 180.0 - start_deg,
            clockwise,
        },
    });
    Contour {
        segments: segments.collect(),
    }
}

/// What [`slipped`] encloses, and its bounds as they come out: the rectangle less its corners.
const SLIPPED_AREA: f64 = 60.0 * 40.0 - (4.0 - std::f64::consts::PI) * 1.7 * 1.7;

/// The area is right and the box of the contour has these sides.
fn keeps_its_shape(contour: &[dutchman_board_model::CurveUse], sides: [f64; 4]) {
    let points = sample_path(contour, 256);
    let area = signed_area(&points).abs();
    // The step moves one straight side by 0.0008 mm, which is 0.032 square millimeters.
    assert!((area - SLIPPED_AREA).abs() < 0.05, "{area}");
    let least = |v: &dyn Fn(usize) -> f64| (0..points.len()).map(v).fold(f64::MAX, f64::min);
    near(least(&|i| points[i].x), sides[0]);
    near(least(&|i| points[i].y), sides[1]);
    near(-least(&|i| -points[i].x), sides[2]);
    near(-least(&|i| -points[i].y), sides[3]);
}

#[test]
fn a_step_to_the_wrong_side_beside_a_corner_arc_is_taken_out_of_the_outline() {
    let slip = slipped(10.0, 20.0);
    for (outline, check_note) in [(slip.clone(), true), (mirrored(&slip, 40.0), false)] {
        let mut source = board(Vec::new());
        source.outline.outer = outline;
        let doc = converted(&source);
        keeps_its_shape(
            &doc.boards["board"].boundary[0].outer,
            [10.0, 20.0, 70.0, 60.0],
        );
        let path = "/boards/board/boundary/0";
        if check_note {
            let words = ["The board outline crossed itself", "moved by more than"];
            says(&doc, path, "target.setting_derived", &words);
        }
    }
}

#[test]
fn a_step_to_the_wrong_side_beside_a_corner_arc_is_taken_out_of_a_cutout() {
    let slip = slipped(10.0, 20.0);
    for (cutout, check_note) in [(mirrored(&slip, 40.0), true), (slip, false)] {
        let mut source = board(Vec::new());
        source.outline.outer = rectangle(0.0, 0.0, 100.0, 80.0);
        source.outline.cutouts = vec![cutout];
        let doc = converted(&source);
        let holes = &doc.boards["board"].boundary[0].holes;
        assert_eq!(holes.len(), 1);
        keeps_its_shape(&holes[0], [10.0, 20.0, 70.0, 60.0]);
        if check_note {
            let words = ["A cutout of the board outline", "moved by more than"];
            let path = "/boards/board/boundary/0/holes/0";
            says(&doc, path, "target.setting_derived", &words);
        }
    }
}

#[test]
fn a_real_crossing_of_a_twentieth_of_a_millimeter_beside_an_arc_is_refused() {
    let mut contour = slipped(10.0, 20.0);
    // A bow of 0.05 mm in place of the steps, which crosses itself and the edge after it.
    let corners = [
        p(11.7, 20.0),
        p(11.75, 20.05),
        p(11.75, 20.0),
        p(11.7, 20.05),
        p(68.3, 20.0),
    ];
    let bow = corners.windows(2).map(|w| line(w[0], w[1]));
    contour.segments.splice(1..5, bow);
    let mut source = board(Vec::new());
    source.outline.outer = contour;
    let refusal = convert_within(&source, &[], &Budget::default()).unwrap_err();
    assert_eq!(refusal.code, "convert.invalid");
    for word in ["The board outline crosses itself near", CROSSES] {
        assert!(refusal.message.contains(word), "{word}: {refusal}");
    }
}
