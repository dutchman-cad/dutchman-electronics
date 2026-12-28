//! What a conversion reads beside the finished board: the drawings on documentation layers and the
//! outlines of the packages. `fab-layers` is our own CC0 board with a drawing on each such layer;
//! its numbers are in crates/kicad-pcb/tests/boards/fab-layers.README.txt (Y down there, up here).
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Graphic, LayerKind, LayerMap, LayerPurpose, Point, ReadError, ReadOutcome};
use board_model::{Segment, Side};
use odbpp::{read_job, Tree, INFO_PATH, MATRIX_PATH};
use std::path::PathBuf;

/// A folder, with one file of it replaced.
struct Folder(PathBuf, Option<(&'static str, Vec<u8>)>);

impl Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        if let Some((_, bytes)) = self.1.as_ref().filter(|(p, _)| *p == path) {
            return Ok(Some(bytes.clone()));
        }
        match std::fs::read(self.0.join(path)) {
            Ok(b) if b.len() > most => Err(ReadError::TooLarge { bytes: b.len() }),
            Ok(b) => Ok(Some(b)),
            Err(_) => Ok(None),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut b| {
            b.truncate(most);
            b
        }))
    }
}

fn read(tree: &Folder, design: bool) -> ReadOutcome {
    let job = read_job(
        &std::fs::read(tree.0.join(INFO_PATH)).unwrap(),
        &std::fs::read(tree.0.join(MATRIX_PATH)).unwrap(),
    )
    .unwrap();
    if design {
        job.read_for_design(tree, &LayerMap::default()).unwrap()
    } else {
        job.read(tree).unwrap()
    }
}

fn folder(path: &str) -> Folder {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests");
    Folder(root.join(path), None)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

fn at(p: Point, x: f64, y: f64) -> bool {
    close(p.x, x) && close(p.y, y)
}

/// What is drawn on the layer of this name.
fn drawn<'a>(out: &'a ReadOutcome, name: &str) -> Vec<&'a Graphic> {
    let index = out
        .board
        .layers
        .iter()
        .position(|l| l.name == name)
        .unwrap();
    let on = |g: &&Graphic| {
        let (Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }) = g;
        *layer == index
    };
    out.board.graphics.iter().filter(on).collect()
}

fn has_line(all: &[&Graphic], ends: [(f64, f64); 2], wide: f64) -> bool {
    all.iter().any(|g| {
        matches!(g, Graphic::Line { from, to, width, .. }
            if at(*from, ends[0].0, ends[0].1) && at(*to, ends[1].0, ends[1].1)
                && close(*width, wide))
    })
}

#[test]
fn every_documentation_layer_keeps_its_drawings_name_and_side() {
    let out = read(&folder("cases/fab-layers"), true);
    // The row of each layer, whether a purpose is in its name, and its side then.
    for (name, y, purpose) in [
        ("TOP_ASSEMBLY", -3.0, None),
        ("B.FAB", -5.0, Some((LayerPurpose::Assembly, Side::Bottom))),
        (
            "F.COURTYARD",
            -7.0,
            Some((LayerPurpose::Courtyard, Side::Top)),
        ),
        (
            "B.COURTYARD",
            -9.0,
            Some((LayerPurpose::Courtyard, Side::Bottom)),
        ),
        ("USER.COMMENTS", -11.0, None),
        ("USER.DRAWINGS", -13.0, None),
        ("USER.ECO1", -15.0, None),
        ("USER.ECO2", -17.0, None),
        ("MARGIN", -19.0, None),
        ("USER.1", -21.0, None),
        ("BUILD_NOTES", -23.0, None),
    ] {
        let layer = out.board.layers.iter().find(|l| l.name == name).unwrap();
        assert_eq!(layer.kind, LayerKind::Other, "{name}");
        let (words, side) = purpose.unzip();
        assert_eq!(layer.purpose, words, "{name}");
        assert_eq!(layer.side, side, "{name}");
        let all = drawn(&out, name);
        assert!(has_line(&all, [(2.0, y), (10.0, y)], 0.12), "{name}");
    }
    let pair = |name: &str| {
        let layer = out.board.layers.iter().find(|l| l.name == name).unwrap();
        layer.pair.map(|i| out.board.layers[i].name.clone())
    };
    assert_eq!(pair("F.COURTYARD").as_deref(), Some("B.COURTYARD"));
    assert_eq!(pair("B.FAB"), None);
}

#[test]
fn shapes_and_strokes_are_where_the_board_has_them() {
    let out = read(&folder("cases/fab-layers"), true);
    // R1's fabrication rectangle, 6 by 4 around (12, 32), and R2's courtyard, 8 by 6.
    let front = drawn(&out, "TOP_ASSEMBLY");
    assert!(has_line(&front, [(9.0, -30.0), (15.0, -30.0)], 0.1));
    let back = drawn(&out, "B.COURTYARD");
    let corner = |g: &&&Graphic| matches!(g, Graphic::Line { from, .. } if at(*from, 26.0, -29.0));
    assert!(back.iter().any(|g| corner(&g)));
    // Its filled dot of radius 0.4 with a 0.1 line around it.
    let dot = front.iter().find_map(|g| match g {
        Graphic::Area { contour, .. } => match contour.segments.first() {
            Some(Segment::Arc { center, radius, .. }) => Some((*center, *radius)),
            _ => None,
        },
        _ => None,
    });
    assert!(dot.is_some_and(|(center, radius)| at(center, 10.0, -31.0) && close(radius, 0.45)));
    // The arc from (42, 5) through (44, 4) to (46, 5): center (44, 6.5), radius 2.5.
    let arc = drawn(&out, "USER.ECO1").into_iter().find_map(|g| match g {
        Graphic::Arc {
            center,
            radius,
            width,
            ..
        } => Some((*center, *radius, *width)),
        _ => None,
    });
    assert!(arc.is_some_and(|(c, r, w)| at(c, 44.0, -6.5) && close(r, 2.5) && close(w, 0.15)));
    // The open circle of radius 1.5 with a 0.1 line, a ring in the file.
    let ring = drawn(&out, "USER.COMMENTS")
        .into_iter()
        .find_map(|g| match g {
            Graphic::Path { contour, width, .. } => match contour.segments.first() {
                Some(Segment::Arc { center, radius, .. }) => Some((*center, *radius, *width)),
                _ => None,
            },
            _ => None,
        });
    assert!(ring.is_some_and(|(c, r, w)| at(c, 38.0, -4.0) && close(r, 1.5) && close(w, 0.1)));
    // The filled triangle.
    let triangle = drawn(&out, "USER.ECO2").into_iter().any(|g| {
        matches!(g, Graphic::Area { contour, .. } if contour.segments.len() == 3
            && matches!(contour.segments[0], Segment::Line { from, .. } if at(from, 52.0, -3.0)))
    });
    assert!(triangle);
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("on documentation layers spell text")));
    let counted = |out: &ReadOutcome| {
        let mut notes = out.notes.iter();
        notes.any(|n| n.message.contains("documentation feature(s)"))
    };
    assert!(!counted(&out));
    // The finished board has none of this, and counts it.
    let plain = read(&folder("cases/fab-layers"), false);
    assert!(counted(&plain));
    assert!(plain
        .board
        .layers
        .iter()
        .all(|l| l.kind != LayerKind::Other));
}

/// `k10-model-placements`: four parts of one package, turned and on both sides. The package's box
/// goes from (-2.5, -1) to (1.75, 1.9) on the top and is mirrored in Y for the bottom.
#[test]
fn package_outlines_are_placed_turned_and_mirrored() {
    let out = read(&folder("boards/k10-model-placements"), true);
    let boxes = |name: &str| -> Vec<(String, [f64; 4])> {
        drawn(&out, name)
            .into_iter()
            .map(|g| {
                let Graphic::Path { contour, owner, .. } = g else {
                    return (String::new(), [0.0; 4]);
                };
                let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
                for s in &contour.segments {
                    if let Segment::Line { from, .. } = s {
                        b[0] = b[0].min(from.x);
                        b[1] = b[1].min(from.y);
                        b[2] = b[2].max(from.x);
                        b[3] = b[3].max(from.y);
                    }
                }
                (owner.clone().unwrap_or_default(), b)
            })
            .collect()
    };
    let find = |all: &[(String, [f64; 4])], name: &str| {
        all.iter().find(|(n, _)| n == name).map(|(_, b)| *b)
    };
    let top = boxes("package outlines top");
    let bottom = boxes("package outlines bottom");
    assert_eq!((top.len(), bottom.len()), (2, 2));
    // U3 lies at (138, -115), not turned. U4 at (138, -125) is turned 90 degrees.
    for (all, name, want) in [
        (&top, "U3", [135.5, -116.0, 139.75, -113.1]),
        (&top, "U4", [136.1, -127.5, 139.0, -123.25]),
        (&bottom, "U1", [111.0, -117.5, 113.9, -113.25]),
        (&bottom, "U2", [123.1, -116.75, 126.0, -112.5]),
    ] {
        let got = find(all, name).unwrap();
        assert!(
            got.iter().zip(want).all(|(a, b)| close(*a, b)),
            "{name}: {got:?}"
        );
    }
    let layer = |name: &str| out.board.layers.iter().find(|l| l.name == name).unwrap();
    let front = layer("package outlines top");
    assert_eq!(front.purpose, Some(LayerPurpose::ComponentOutline));
    assert_eq!(front.side, Some(Side::Top));
    // Every pin of these parts has a pad.
    assert!(out
        .notes
        .iter()
        .all(|n| !n.message.contains("have no copper pad")));
}

#[test]
fn a_pin_without_a_pad_is_reported() {
    let mut tree = folder("boards/k10-one-resistor");
    let path = "steps/pcb/eda/data";
    let data = String::from_utf8(std::fs::read(tree.0.join(path)).unwrap()).unwrap();
    // The second pad's link to copper goes.
    let cut = data.replacen("FID C 0 1\n", "", 1);
    assert_ne!(cut, data);
    tree.1 = Some((path, cut.into_bytes()));
    let bare = |out: &ReadOutcome| {
        let mut notes = out.notes.iter();
        notes.any(|n| {
            n.message
                .starts_with("ODB++: 1 pin(s) of parts have no copper pad")
        })
    };
    assert!(bare(&read(&tree, true)));
    assert!(!bare(&read(&folder("boards/k10-one-resistor"), true)));
}

#[test]
fn a_damaged_or_huge_drawing_layer_does_not_stop_the_read() {
    let mut tree = folder("cases/fab-layers");
    let path = "steps/pcb/layers/user.eco1/features";
    tree.1 = Some((path, b"UNITS=FURLONG\n".to_vec()));
    let out = read(&tree, true);
    let said = |out: &ReadOutcome, words: &str| out.notes.iter().any(|n| n.message.contains(words));
    assert!(said(&out, "the drawings on USER.ECO1 cannot be read"));
    assert!(!drawn(&out, "MARGIN").is_empty());

    let mut many = String::from("UNITS=MM\n$0 r100.0\n");
    for _ in 0..250_001 {
        many.push_str("L 0 0 1 1 0 P 0\n");
    }
    tree.1 = Some((path, many.into_bytes()));
    let out = read(&tree, true);
    assert!(said(&out, "the 250001 drawing(s) on USER.ECO1 are omitted"));
    assert!(out.board.layers.iter().all(|l| l.name != "USER.ECO1"));
    assert!(!drawn(&out, "MARGIN").is_empty());

    // Each cut-corner pad has eight outline points. Those points share the drawing budget.
    let mut many = String::from("UNITS=MM\n$0 rect3000.0x2000.0xc500.0x1234\n");
    for _ in 0..40_000 {
        many.push_str("P 0 0 0 P 0 8 0.0\n");
    }
    tree.1 = Some((path, many.into_bytes()));
    let out = read(&tree, true);
    assert!(said(&out, "the 40000 drawing(s) on USER.ECO1 are omitted"));
    assert!(out.board.layers.iter().all(|l| l.name != "USER.ECO1"));
    assert!(!drawn(&out, "MARGIN").is_empty());
}
