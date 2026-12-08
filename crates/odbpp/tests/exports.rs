//! Our own CC0 exports, read through the public API; expected values are in each export's files
//! and recorded in docs/odbpp/format-notes.md.
use board_model::{Contour, LayerKind, ReadError, ReadOutcome, Segment, Severity, Side};
use odbpp::{read_job, signed_area, Job, Tree, Units, INFO_PATH, MATRIX_PATH};
use std::path::{Path, PathBuf};

/// An export folder as a job tree.
struct Folder(PathBuf);

impl Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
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

fn read(board: &str) -> Result<ReadOutcome, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(board);
    Ok(job(board)?.read(&Folder(root))?)
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 0.001, "{a} != {b}");
}

fn job(board: &str) -> Result<Job, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(board);
    Ok(read_job(
        &std::fs::read(root.join(INFO_PATH))?,
        &std::fs::read(root.join(MATRIX_PATH))?,
    )?)
}

#[test]
fn one_track_arc_via() -> Result<(), Box<dyn std::error::Error>> {
    let job = job("k10-one-track-arc-via")?;
    assert_eq!(job.info.units, Units::Mm);
    assert_eq!(job.info.version, Some((8, 1)));
    assert_eq!(job.info.source.as_deref(), Some("KiCad EDA"));
    assert_eq!(job.info.save_app.as_deref(), Some("KiCad EDA 10.0.8"));
    assert_eq!(job.info.job_name.as_deref(), Some("job"));
    assert_eq!(job.matrix.steps.len(), 1);
    assert_eq!(
        job.matrix.steps.first().map(|s| s.name.as_str()),
        Some("PCB")
    );
    let listing = job.layer_listing();
    let names: Vec<&str> = listing.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names.join(","),
        "COMP_+_TOP,F.SILKSCREEN,F.PASTE,F.MASK,F.CU,DIELECTRIC_1,B.CU,B.MASK,B.PASTE,\
         B.SILKSCREEN,F.ADHESIVE,B.ADHESIVE,USER.DRAWINGS,USER.COMMENTS,USER.ECO1,USER.ECO2,\
         EDGE.CUTS,MARGIN,B.COURTYARD,F.COURTYARD,B.FAB,F.FAB,USER.1,USER.2,USER.3,USER.4,\
         DRILL_PLATED_F.CU-B.CU"
    );
    assert_eq!(listing.len(), 27);
    let kind = |n: usize| listing.get(n).and_then(|l| l.kind.as_deref());
    assert_eq!(kind(0), Some("COMPONENT"));
    assert_eq!(kind(4), Some("SIGNAL"));
    assert_eq!(kind(5), Some("DIELECTRIC"));
    assert_eq!(kind(26), Some("DRILL"));
    let drill = job.matrix.layers.last();
    assert_eq!(
        drill.and_then(|l| l.span.clone()),
        Some(("F.CU".into(), "B.CU".into()))
    );
    assert_eq!(drill.map(|l| l.row), Some(27));
    assert_eq!(
        job.matrix
            .layers
            .get(5)
            .and_then(|l| l.dielectric_type.as_deref()),
        Some("CORE")
    );
    assert_eq!((job.matrix.unknown_keys, job.matrix.unknown_blocks), (0, 0));
    assert_eq!(
        job.matrix.steps.first().map(|s| s.name.as_str()),
        Some("PCB")
    );
    Ok(())
}

#[test]
fn four_layer_stackup() -> Result<(), Box<dyn std::error::Error>> {
    let job = job("k10-four-layer-stackup")?;
    let layers = &job.matrix.layers;
    assert_eq!(layers.len(), 30);
    let copper: Vec<&str> = layers
        .iter()
        .filter(|l| l.kind == "SIGNAL")
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(copper, ["F.CU", "IN1.CU", "IN2.CU", "B.CU"]);
    let dielectrics: Vec<(&str, &str)> = layers
        .iter()
        .filter(|l| l.kind == "DIELECTRIC")
        .filter_map(|l| Some((l.name.as_str(), l.dielectric_type.as_deref()?)))
        .collect();
    assert_eq!(
        dielectrics,
        [
            ("DIELECTRIC_1", "PREPREG"),
            ("DIELECTRIC_2", "CORE"),
            ("DIELECTRIC_3", "PREPREG")
        ]
    );
    let rows: Vec<u32> = layers.iter().map(|l| l.row).collect();
    assert_eq!(rows, (1..=30).collect::<Vec<u32>>());
    assert!(layers.iter().all(|l| l.polarity == "POSITIVE"));
    assert!(layers
        .iter()
        .all(|l| l.context == "BOARD" || l.context == "MISC"));
    Ok(())
}

#[test]
fn every_export_reads() -> Result<(), Box<dyn std::error::Error>> {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let mut count = 0;
    for entry in std::fs::read_dir(boards)? {
        let path = entry?.path();
        if path.is_dir() {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            let job = job(name)?;
            assert_eq!(job.info.units, Units::Mm, "{name}");
            assert_eq!(job.matrix.steps.len(), 1, "{name}");
            let signals = job.matrix.layers.iter().filter(|l| l.kind == "SIGNAL");
            assert!(signals.count() >= 2, "{name}");
            count += 1;
        }
    }
    assert_eq!(count, 11);
    Ok(())
}

/// The frame is the exports' own: x = 100 + X and y = -(100 + Y) of the KiCad source board, the
/// frame the IPC-2581 reader's tests use for the same boards.
#[test]
fn empty_outline_is_the_rectangle_with_two_coppers() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-empty-outline")?;
    let b = &out.board;
    assert_eq!(b.name, "PCB");
    close(b.thickness.ok_or("no thickness")?, 1.6);
    assert!(b.outline.cutouts.is_empty());
    let corners: Vec<(f64, f64)> = b
        .outline
        .outer
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Line { from, .. } => Some((from.x, from.y)),
            Segment::Arc { .. } => None,
        })
        .collect();
    assert_eq!(corners.len(), 4);
    for (x, y) in [(100., -100.), (150., -100.), (150., -130.), (100., -130.)] {
        assert!(corners
            .iter()
            .any(|c| (c.0 - x).abs() < 0.001 && (c.1 - y).abs() < 0.001));
    }
    close(signed_area(&b.outline.outer), 1500.0);
    let copper: Vec<_> = b
        .layers
        .iter()
        .filter(|l| l.kind == LayerKind::Copper)
        .collect();
    assert_eq!(copper.len(), 2);
    assert_eq!(copper.first().map(|l| l.side), Some(Some(Side::Top)));
    assert_eq!(copper.get(1).map(|l| l.side), Some(Some(Side::Bottom)));
    let stack = b.stack.as_ref().ok_or("no stack")?;
    close(stack.body_top, 1.51);
    assert_eq!(stack.copper, [0.035; 2]);
    assert_eq!(stack.mask, [0.01; 2]);
    // Nothing else is read yet, and the notes say what is left.
    assert!(
        out.notes.iter().all(|n| n.severity != Severity::Warning),
        "{:?}",
        out.notes
    );
    Ok(())
}

fn circle_of(c: &Contour) -> Option<(f64, f64, f64)> {
    match c.segments.as_slice() {
        [Segment::Arc { center, radius, .. }] => Some((center.x, center.y, *radius)),
        _ => None,
    }
}

#[test]
fn outline_shapes_has_an_exact_arc_and_three_cutouts() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-outline-shapes")?;
    let b = &out.board;
    assert_eq!(b.outline.outer.segments.len(), 5);
    let arcs: Vec<_> = b
        .outline
        .outer
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Arc { center, radius, .. } => Some((*center, *radius, s.sweep_deg())),
            Segment::Line { .. } => None,
        })
        .collect();
    assert_eq!(arcs.len(), 1);
    let (center, radius, sweep) = arcs[0];
    close(radius, 4.0);
    close(center.x, 146.0);
    close(center.y, -104.0);
    // The board runs counter-clockwise, so its rounded corner turns the other way: a quarter turn.
    close(sweep.ok_or("no sweep")?.abs(), 90.0);
    close(signed_area(&b.outline.outer), 1496.566);
    assert_eq!(b.outline.cutouts.len(), 3);
    assert!(b.outline.cutouts.iter().all(|c| signed_area(c) < 0.0));
    let circles: Vec<_> = b.outline.cutouts.iter().filter_map(circle_of).collect();
    assert_eq!(circles.len(), 1);
    close(circles[0].0, 110.0);
    close(circles[0].1, -115.0);
    close(circles[0].2, 1.5);
    let mut areas: Vec<f64> = b
        .outline
        .cutouts
        .iter()
        .filter(|c| circle_of(c).is_none())
        .map(|c| -signed_area(c))
        .collect();
    areas.sort_by(f64::total_cmp);
    assert_eq!(areas.len(), 2);
    close(areas[0], 21.0); // the triangle (35,20), (42,20), (38.5,26)
    close(areas[1], 32.0); // the rectangle (20,10)-(28,14)
                           // Every contour is closed.
    for c in std::iter::once(&b.outline.outer).chain(&b.outline.cutouts) {
        if circle_of(c).is_none() {
            for w in c.segments.windows(2) {
                if let [Segment::Line { to, .. }, Segment::Line { from, .. }] = w {
                    close(to.x, from.x);
                    close(to.y, from.y);
                }
            }
        }
    }
    close(b.thickness.ok_or("no thickness")?, 1.6);
    Ok(())
}

#[test]
fn four_layer_stackup_has_the_measured_thicknesses() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-four-layer-stackup")?;
    let b = &out.board;
    close(b.thickness.ok_or("no thickness")?, 1.6);
    let stack = b.stack.as_ref().ok_or("no stack")?;
    close(stack.body_top, 1.51);
    assert_eq!(stack.copper, [0.035; 2]);
    assert_eq!(stack.mask, [0.01; 2]);
    close(stack.part_plane[0], 1.595);
    close(stack.part_plane[1], -0.085);
    let copper: Vec<_> = b
        .layers
        .iter()
        .filter(|l| l.kind == LayerKind::Copper)
        .collect();
    let names: Vec<&str> = copper.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["F.CU", "IN1.CU", "IN2.CU", "B.CU"]);
    let positions: Vec<_> = copper.iter().filter_map(|l| l.position).collect();
    assert_eq!(positions.len(), 4);
    for (p, (depth, thickness)) in positions.iter().zip([
        (-0.035, 0.035),
        (0.2, 0.0175),
        (1.2925, 0.0175),
        (1.51, 0.035),
    ]) {
        close(p.depth, depth);
        close(p.thickness, thickness);
    }
    close(
        positions[2].depth - positions[1].depth - positions[1].thickness,
        1.075,
    );
    close(
        stack.body_top - positions[2].depth - positions[2].thickness,
        0.2,
    );
    assert!(copper.iter().all(|l| l.name != "DIELECTRIC_1"));
    // The outline layer is part of the board's layers; dielectrics are not.
    assert!(b
        .layers
        .iter()
        .any(|l| l.kind == LayerKind::Outline && l.name == "EDGE.CUTS"));
    assert!(b.layers.iter().all(|l| !l.name.starts_with("DIELECTRIC")));
    // Nothing from the stack attributes is lost silently.
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("stack attribute(s)")));
    Ok(())
}

#[test]
fn every_export_reads_a_1_6_mm_board_and_says_what_is_left(
) -> Result<(), Box<dyn std::error::Error>> {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    for entry in std::fs::read_dir(boards)? {
        let path = entry?.path();
        if !path.is_dir() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("")
            .to_string();
        let out = read(&name)?;
        close(out.board.thickness.ok_or("no thickness")?, 1.6);
        assert_eq!(
            out.board.outline.outer.segments.len(),
            4 + usize::from(name == "k10-outline-shapes"),
            "{name}"
        );
        let mut seen = std::collections::BTreeSet::new();
        assert!(out.notes.iter().all(|n| seen.insert(&n.message)), "{name}");
        assert!(
            out.notes.iter().all(|n| n.severity != Severity::Warning),
            "{name}: {:?}",
            out.notes
        );
        let has_content = !matches!(
            name.as_str(),
            "k10-empty-outline" | "k10-outline-shapes" | "k10-four-layer-stackup"
        );
        let left = out
            .notes
            .iter()
            .any(|n| n.severity == Severity::Dropped && n.message.contains("feature(s)"));
        assert_eq!(left, has_content, "{name}: {:?}", out.notes);
        let job = job(&name)?;
        let listing = job.layer_listing();
        assert!(listing
            .iter()
            .any(|l| l.name == "EDGE.CUTS" && l.drawn_as.name() == "outline"));
        let copper = listing
            .iter()
            .filter(|l| l.drawn_as.name().starts_with("copper-"))
            .count();
        assert_eq!(
            copper,
            out.board
                .layers
                .iter()
                .filter(|l| l.kind == LayerKind::Copper)
                .count(),
            "{name}"
        );
    }
    Ok(())
}

#[test]
fn finished_drills_and_spans_match_f3_f4_f7() -> Result<(), Box<dyn std::error::Error>> {
    use board_model::{CopperItem, Hole};
    for (name, expected) in [
        ("k10-one-track-arc-via", vec![(140., -120., (0, 1))]),
        (
            "k10-via-tenting-spans",
            vec![
                (105., -115., (0, 3)),
                (110., -115., (0, 3)),
                (115., -115., (0, 3)),
                (120., -115., (0, 3)),
                (125., -115., (0, 3)),
                (130., -115., (0, 1)),
                (135., -115., (1, 2)),
            ],
        ),
    ] {
        let out = read(name)?;
        assert_eq!(out.board.copper.len(), expected.len());
        for (x, y, span) in expected {
            assert!(out.board.copper.iter().any(|v| matches!(v, CopperItem::Via { at, drill, layers, .. } if (at.x-x).abs()<0.001 && (at.y-y).abs()<0.001 && (*drill-0.4).abs()<0.001 && *layers==Some(span))));
        }
        assert!(!out
            .notes
            .iter()
            .any(|n| n.message.contains("drill feature(s)")));
    }
    let out = read("k10-one-thru-hole-pads")?;
    assert_eq!(out.board.copper.len(), 3);
    for (x, d, p) in [(120., 1., true), (125., 0.8, true), (130., 2., false)] {
        assert!(out.board.copper.iter().any(|v| matches!(v, CopperItem::Pad { at, hole: Some(Hole::Round { diameter }), plated, .. } if (at.x-x).abs()<0.001 && (at.y+115.).abs()<0.001 && (*diameter-d).abs()<0.001 && *plated==p)));
    }
    Ok(())
}
