#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
//! The read for another program's design: drawings of every layer, and package outlines. The board is
//! `twins/k10-drawings.kicad_pcb`, whose numbers are in `twins/k10-drawings.README.txt`.

use board_model::{
    Board, Contour, Graphic, InputFormat, LayerKind, LayerMap, LayerPurpose, LineStyle, Point,
    ReadOutcome, Segment, Side,
};
use ipc2581::Ipc2581;

const C: &str = include_str!("twins/k10-drawings.C.mm.xml");
const FILES: [&str; 2] = [C, include_str!("twins/k10-drawings.C.in.xml")];
const TOP: &str = "Top component outlines";
const BOTTOM: &str = "Bottom component outlines";

fn design(xml: &str) -> ReadOutcome {
    Ipc2581
        .read_for_design(xml.as_bytes(), &LayerMap::default())
        .unwrap()
}

fn says(out: &ReadOutcome, text: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(text))
}

fn place(graphic: &Graphic) -> (usize, Option<&str>) {
    let (Graphic::Line { layer, owner, .. }
    | Graphic::Arc { layer, owner, .. }
    | Graphic::Path { layer, owner, .. }
    | Graphic::Area { layer, owner, .. }) = graphic;
    (*layer, owner.as_deref())
}

/// The ends of the lines, and the centers of the arcs and circles.
fn points(graphic: &Graphic) -> (Vec<Point>, Vec<Point>) {
    let of = |contour: &Contour| {
        let (mut ends, mut centers) = (Vec::new(), Vec::new());
        for segment in &contour.segments {
            match segment {
                Segment::Line { from, to } => ends.extend([*from, *to]),
                Segment::Arc { center, .. } => centers.push(*center),
            }
        }
        (ends, centers)
    };
    match graphic {
        Graphic::Line { from, to, .. } => (vec![*from, *to], Vec::new()),
        Graphic::Arc { center, .. } => (Vec::new(), vec![*center]),
        Graphic::Path { contour, .. } | Graphic::Area { contour, .. } => of(contour),
    }
}

/// What a board has on the layer of this name, one entry for each drawing.
fn on<'a>(board: &'a Board, name: &str) -> Vec<&'a Graphic> {
    let layer = board.layers.iter().position(|l| l.name == name);
    let layer = layer.unwrap_or_else(|| panic!("no layer {name}"));
    let all = board.graphics.iter();
    all.filter(|g| place(g).0 == layer).collect()
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= 0.001
}

#[test]
fn every_drawing_is_where_the_source_board_has_it() {
    let source = kicad_pcb::read_for_design(
        include_bytes!("twins/k10-drawings.kicad_pcb"),
        &kicad_pcb::Variables::default(),
    )
    .unwrap()
    .board;
    for xml in FILES {
        let ours = design(xml).board;
        for (name, kicad, layers_purpose) in [
            ("F.Fab", "F.Fab", Some(LayerPurpose::Assembly)),
            ("B.Fab", "B.Fab", Some(LayerPurpose::Assembly)),
            ("F.Courtyard", "F.CrtYd", Some(LayerPurpose::Courtyard)),
            ("B.Courtyard", "B.CrtYd", Some(LayerPurpose::Courtyard)),
            ("User.Drawings", "Dwgs.User", None),
            ("User.Comments", "Cmts.User", None),
        ] {
            let layer = ours.layers.iter().find(|l| l.name == name).unwrap();
            assert_eq!(layer.kind, LayerKind::Other);
            if let Some(purpose) = layers_purpose {
                assert_eq!(layer.purpose, Some(purpose));
            }
            let there = on(&source, kicad);
            assert!(!there.is_empty(), "{kicad}");
            let here = on(&ours, name);
            for drawing in there {
                let owner = place(drawing).1;
                let (mut ends, mut centers) = (Vec::new(), Vec::new());
                for ours in here.iter().filter(|g| place(g).1 == owner) {
                    let (e, c) = points(ours);
                    ends.extend(e);
                    centers.extend(c);
                }
                let (wanted_ends, wanted_centers) = points(drawing);
                for (wanted, found) in [(wanted_ends, ends), (wanted_centers, centers)] {
                    for p in wanted {
                        assert!(
                            found.iter().any(|q| near(p, *q)),
                            "{name} {owner:?}: nothing at {p:?}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn free_drawings_keep_their_recorded_numbers() {
    let out = design(C);
    let dashed = Point {
        x: 104.0,
        y: -135.0,
    };
    let line = out.board.graphics.iter().position(
        |g| matches!(g, Graphic::Line { from, to, .. } if near(*from, dashed) || near(*to, dashed)),
    );
    let styles = &out.board.appearance.line_styles;
    assert_eq!(styles.get(&line.unwrap()), Some(&LineStyle::Dashed));
    let notes = on(&out.board, "Build notes");
    let filled = notes.iter().filter(|g| matches!(g, Graphic::Area { .. }));
    assert_eq!(filled.count(), 1, "the triangle; the rectangle is hollow");
    let corner = Point {
        x: 142.0,
        y: -133.0,
    };
    assert!(notes
        .iter()
        .any(|g| points(g).0.iter().any(|p| near(corner, *p))));
    // "Fit R3 last": the file has its strokes and, as an attribute, its words.
    assert!(notes.len() > 2);
    assert!(out.board.texts.is_empty());
    assert!(says(&out, "text records retained as strokes"));
}

/// The outlines come from the packages, in the frame of the pins. The corners were worked out from
/// the file: turned, mirrored left to right for a back part, and moved.
#[test]
fn package_outlines_are_drawn_at_their_parts() {
    for xml in FILES {
        let out = design(xml);
        for (name, side, parts) in [
            (TOP, Side::Top, &["R1", "R2"][..]),
            (BOTTOM, Side::Bottom, &["R3", "R4", "R5"][..]),
        ] {
            let layer = out.board.layers.iter().find(|l| l.name == name).unwrap();
            assert_eq!(layer.side, Some(side));
            assert_eq!(layer.purpose, Some(LayerPurpose::ComponentOutline));
            let owners: Vec<_> = on(&out.board, name).iter().map(|g| place(g).1).collect();
            assert_eq!(owners.len(), parts.len());
            assert!(parts.iter().all(|part| owners.contains(&Some(*part))));
        }
        assert!(!says(&out, "components and packages"));
        assert!(says(&out, "package assembly drawings"));
    }
    let board = design(C).board;
    for (name, part, corners) in [
        (
            TOP,
            "R2",
            [
                (129.9623, -105.4088),
                (132.4587, -109.7328),
                (132.0938, -111.0948),
                (126.0377, -114.5912),
                (123.0427, -109.4038),
            ],
        ),
        (
            BOTTOM,
            "R4",
            [
                (132.9573, -124.5962),
                (130.4608, -120.2722),
                (129.0988, -119.9073),
                (123.0427, -123.4038),
                (126.0377, -128.5912),
            ],
        ),
    ] {
        let drawn = on(&board, name);
        let outline = drawn.iter().find(|g| place(g).1 == Some(part)).unwrap();
        let Graphic::Path { contour, width, .. } = outline else {
            panic!("{outline:?}");
        };
        assert!((width - 0.05).abs() < 1e-9);
        assert_eq!(contour.segments.len(), corners.len());
        for (segment, (x, y)) in contour.segments.iter().zip(corners) {
            let Segment::Line { from, .. } = segment else {
                panic!("{segment:?}");
            };
            assert!(near(*from, Point { x, y }), "{part}: {from:?}");
        }
    }
}

#[test]
fn a_plain_read_has_none_of_it() {
    let plain = Ipc2581.read(C.as_bytes()).unwrap();
    let board = design(C).board;
    assert!(plain.board.appearance.line_styles.is_empty());
    assert!(says(&plain, "components and packages omitted"));
    let other = |g: &&Graphic| plain.board.layers[place(g).0].kind == LayerKind::Other;
    assert_eq!(plain.board.graphics.iter().filter(other).count(), 0);
    // The rest of the board is the same in both.
    assert_eq!(plain.board.components, board.components);
    assert_eq!(plain.board.copper, board.copper);
    assert_eq!(plain.board.mask_openings, board.mask_openings);
    assert_eq!(plain.board.layers, board.layers[..plain.board.layers.len()]);
}

#[test]
fn a_mapping_keeps_the_other_drawings_of_a_design() {
    let map = LayerMap::parse("F.Fab=silkscreen-top").unwrap();
    let out = Ipc2581.read_for_design(C.as_bytes(), &map).unwrap();
    // The drawings of the mapped layer are on the silkscreen, and the layer itself is as it was.
    let plain = design(C).board;
    let fab = plain.layers.iter().position(|l| l.name == "F.Fab").unwrap();
    assert_eq!(out.board.layers[fab], plain.layers[fab]);
    assert!(on(&out.board, "F.Fab").is_empty());
    let silk = plain
        .layers
        .iter()
        .find(|l| l.kind == LayerKind::Silkscreen && l.side == Some(Side::Top))
        .unwrap();
    assert_eq!(
        on(&out.board, &silk.name).len(),
        on(&plain, &silk.name).len() + on(&plain, "F.Fab").len()
    );
    for name in ["B.Fab", "F.Courtyard", "User.Drawings", TOP, BOTTOM] {
        assert!(!on(&out.board, name).is_empty(), "{name}");
    }
}

#[test]
fn line_patterns_are_kept() {
    let out = design(include_str!("twins/line-styles.C.mm.xml"));
    let style = |y: f64| {
        let (from, to) = (Point { x: 2.0, y }, Point { x: 14.0, y });
        let index = out.board.graphics.iter().position(
            |g| matches!(g, Graphic::Line { from: a, to: b, .. } if near(*a, from) && near(*b, to)),
        );
        out.board
            .appearance
            .line_styles
            .get(&index.unwrap())
            .copied()
    };
    assert_eq!(style(-2.0), Some(LineStyle::Dashed));
    assert_eq!(style(-4.0), Some(LineStyle::Dotted));
    assert_eq!(style(-6.0), Some(LineStyle::DashDot));
    assert_eq!(style(-8.0), Some(LineStyle::DashDotDot));
    assert_eq!(style(-10.0), None);
}

#[test]
fn an_outline_that_cannot_be_read_is_left_out_alone() {
    let (before, after) = C.split_once("<Package ").unwrap();
    let after = after.replacen("<PolyBegin x=\"3.9950\"", "<PolyBegin x=\"wide\"", 1);
    let out = design(&format!("{before}<Package {after}"));
    assert!(says(&out, "1 package outlines that cannot be read omitted"));
    // R1, R3, and R5 share that package.
    assert_eq!(on(&out.board, TOP).len(), 1);
    assert_eq!(on(&out.board, BOTTOM).len(), 1);
}

#[test]
fn a_board_without_documentation_or_parts_keeps_its_output() {
    for xml in [
        include_str!("boards/k10-empty-outline.xml"),
        include_str!("boards/k10-one-track-arc-via.xml"),
    ] {
        let plain = Ipc2581.read(xml.as_bytes()).unwrap();
        assert_eq!(design(xml), plain);
    }
}

#[test]
fn an_outline_with_an_unknown_line_description_is_left_out_alone() {
    let (before, after) = C.split_once("<Package ").unwrap();
    let after = after.replacen("<LineDescRef id=\"LINE_", "<LineDescRef id=\"MISSING_", 1);
    let out = design(&format!("{before}<Package {after}"));
    assert!(says(&out, "1 package outlines that cannot be read omitted"));
    assert_eq!(on(&out.board, TOP).len(), 1);
    assert_eq!(on(&out.board, BOTTOM).len(), 1);
}
