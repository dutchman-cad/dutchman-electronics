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

/// The name of a sheet of the stack, its copper layer, and its kind, material, permittivity, and
/// loss tangent.
type Sheet<'a> = (
    &'a str,
    Option<usize>,
    Option<&'a str>,
    Option<&'a str>,
    Option<f64>,
    Option<f64>,
);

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
    assert_eq!(count, 12);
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
    // Every sheet, with what the source board's file says of it (the job writes its FR4 as fr4).
    let sheets: Vec<Sheet> = (b.strata.iter())
        .map(|s| {
            (
                s.name.as_str(),
                s.layer,
                s.dielectric_type.as_deref(),
                s.material.as_deref(),
                s.dielectric_constant,
                s.loss_tangent,
            )
        })
        .collect();
    let copper = |name, layer| -> Sheet<'static> { (name, Some(layer), None, None, None, None) };
    let mask = |name| -> Sheet<'static> { (name, None, None, None, Some(3.3), None) };
    let fr4 = |name, sort| -> Sheet<'static> {
        (name, None, Some(sort), Some("fr4"), Some(4.5), Some(0.02))
    };
    assert_eq!(
        sheets,
        [
            mask("F.MASK"),
            copper("F.CU", 0),
            fr4("DIELECTRIC_1", "prepreg"),
            copper("IN1.CU", 1),
            fr4("DIELECTRIC_2", "core"),
            copper("IN2.CU", 2),
            fr4("DIELECTRIC_3", "prepreg"),
            copper("B.CU", 3),
            mask("B.MASK"),
        ]
    );
    let thick = [0.01, 0.035, 0.2, 0.0175, 1.075, 0.0175, 0.2, 0.035, 0.01];
    for (sheet, wanted) in b.strata.iter().zip(thick) {
        close(sheet.thickness, wanted);
    }
    // Nothing of the stack is left out.
    assert!(!out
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
        // k10-via-fill's export rounds each stack layer to 0.01 mm (copper 0.03, dielectrics
        // 0.48, masks 0.01), so its layers add up to 1.58 mm for the 1.6 mm board.
        let expected = if name == "k10-via-fill" { 1.58 } else { 1.6 };
        close(out.board.thickness.ok_or("no thickness")?, expected);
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
        // Copper and drills are read, so a board with only those leaves nothing counted.
        assert!(has_content || !left, "{name}: {:?}", out.notes);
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
    // Each via takes its 0.8 mm ring from the via pads at its center, and its 0.4 mm drill and its
    // span from the drill layer: the numbers our IPC-2581 reader gives for the same boards.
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
        let vias = out
            .board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Via { .. }))
            .count();
        assert_eq!(vias, expected.len(), "{name}");
        for (x, y, span) in expected {
            assert!(out.board.copper.iter().any(|v| matches!(v, CopperItem::Via { at, diameter, drill, layers, .. } if (at.x-x).abs()<0.001 && (at.y-y).abs()<0.001 && (*diameter-0.8).abs()<0.001 && (*drill-0.4).abs()<0.001 && *layers==Some(span))), "{name} {x}");
        }
        // The via pads are matched and the drill layers are read: neither is left as a note.
        let notes = copper_notes(&out);
        assert!(!notes.iter().any(|n| n.contains("via pad(s)")), "{notes:?}");
        assert!(!notes.iter().any(|n| n.contains("drill feature(s)")));
        assert!(!notes.iter().any(|n| n.contains("finished hole sizes")));
    }
    // F7: the pads on both copper layers carry their plated holes; the unplated 2.0 mm hole has no
    // copper pad and is one round pad of its own size.
    let out = read("k10-one-thru-hole-pads")?;
    let pads: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad {
                layer,
                at,
                size_x,
                size_y,
                hole: Some(Hole::Round { diameter }),
                plated,
                ..
            } => Some((*layer, at.x, at.y, *size_x, *size_y, *diameter, *plated)),
            _ => None,
        })
        .collect();
    assert_eq!(out.board.copper.len(), 5);
    assert_eq!(pads.len(), 5);
    for layer in [0, 1] {
        for (x, w, h, d) in [(120., 1.8, 1.8, 1.0), (125., 2.0, 1.4, 0.8)] {
            assert!(
                pads.iter().any(|p| p.0 == layer
                    && (p.1 - x).abs() < 0.001
                    && (p.2 + 115.).abs() < 0.001
                    && (p.3 - w).abs() < 0.001
                    && (p.4 - h).abs() < 0.001
                    && (p.5 - d).abs() < 0.001
                    && p.6),
                "{layer} {x}: {pads:?}"
            );
        }
    }
    assert_eq!(
        pads.iter()
            .filter(|p| (p.1 - 130.).abs() < 0.001
                && (p.2 + 115.).abs() < 0.001
                && (p.3 - 2.0).abs() < 0.001
                && (p.5 - 2.0).abs() < 0.001
                && !p.6)
            .count(),
        1,
        "{pads:?}"
    );
    Ok(())
}

// ---- Copper (step 3) -----------------------------------------------------------------------

use board_model::{Board, CopperItem, PadShape};

fn layer_index(b: &Board, name: &str) -> Result<usize, String> {
    b.layers
        .iter()
        .position(|l| l.kind == LayerKind::Copper && l.name == name)
        .ok_or_else(|| format!("no copper layer {name}"))
}

type Pads = Vec<(usize, f64, f64, PadShape, f64, f64, f64)>;

/// Every pad as (layer, x, y, shape, size_x, size_y, rotation), in file order.
fn pads(b: &Board) -> Pads {
    b.copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad {
                layer,
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                ..
            } => Some((*layer, at.x, at.y, *shape, *size_x, *size_y, *rotation_deg)),
            _ => None,
        })
        .collect()
}

fn copper_notes(out: &ReadOutcome) -> Vec<String> {
    out.notes.iter().map(|n| n.message.clone()).collect()
}

#[test]
fn f3_track_arc_and_via_pads() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-one-track-arc-via")?;
    let b = &out.board;
    let (top, bottom) = (layer_index(b, "F.CU")?, layer_index(b, "B.CU")?);
    // Two tracks, an arc and the via, which takes its ring from the two via pads.
    assert_eq!(b.copper.len(), 4);
    let mut found = (0, 0, 0);
    for c in &b.copper {
        match c {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            } if *layer == top => {
                close(from.x, 110.0);
                close(from.y, -110.0);
                close(to.x, 120.0);
                close(to.y, -110.0);
                close(*width, 0.5);
                assert_eq!(net.as_deref(), Some("SIG"));
                found.0 += 1;
            }
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            } if *layer == bottom => {
                close(from.x, 110.0);
                close(from.y, -120.0);
                close(to.x, 130.0);
                close(to.y, -120.0);
                close(*width, 0.4);
                assert_eq!(net.as_deref(), Some("GND"));
                found.1 += 1;
            }
            CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                net,
            } if *layer == top => {
                close(center.x, 130.0);
                close(center.y, -115.0);
                close(*radius, 5.0);
                // Clockwise from (130,-110) to (135,-115) is counter-clockwise from 0 to 90.
                close(*start_deg, 0.0);
                close(*end_deg, 90.0);
                close(*width, 0.3);
                assert_eq!(net.as_deref(), Some("SIG"));
                found.2 += 1;
            }
            CopperItem::Via {
                diameter, drill, ..
            } => {
                close(*diameter, 0.8);
                close(*drill, 0.4);
            }
            other => return Err(format!("unexpected copper {other:?}").into()),
        }
    }
    assert_eq!(found, (1, 1, 1));
    let counts = |name: &str| -> Result<_, String> {
        b.layers
            .get(layer_index(b, name)?)
            .and_then(|l| l.counts)
            .ok_or_else(|| "no counts".to_string())
    };
    let (t, u) = (counts("F.CU")?, counts("B.CU")?);
    assert_eq!((t.lines, t.arcs, t.pads, t.vias, t.areas), (1, 1, 0, 1, 0));
    assert_eq!((u.lines, u.arcs, u.pads, u.vias, u.areas), (1, 0, 0, 1, 0));
    let notes = copper_notes(&out);
    // The via pads are matched to the drill hit; neither copper nor drills are counted as unread.
    assert!(!notes.iter().any(|n| n.contains("via pad(s)")), "{notes:?}");
    assert!(!notes.iter().any(|n| n.contains("copper feature(s)")));
    assert!(!notes.iter().any(|n| n.contains("drill feature(s)")));
    Ok(())
}

#[test]
fn f5_smd_pads() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-one-resistor")?;
    let b = &out.board;
    let top = layer_index(b, "F.CU")?;
    let found = pads(b);
    assert_eq!(found.len(), 2);
    assert_eq!(b.copper.len(), 2);
    for (want_x, p) in [124.2, 125.8].into_iter().zip(&found) {
        assert_eq!(p.0, top);
        close(p.1, want_x);
        close(p.2, -115.0);
        assert_eq!(p.3, PadShape::Rectangle);
        close(p.4, 0.9);
        close(p.5, 0.95);
        close(p.6, 0.0);
    }
    // SMD pads carry no hole.
    assert!(b.copper.iter().all(|c| matches!(
        c,
        CopperItem::Pad {
            hole: None,
            owner: Some(_),
            ..
        }
    )));
    let counts = |name: &str| -> Result<_, String> {
        b.layers
            .get(layer_index(b, name)?)
            .and_then(|l| l.counts)
            .ok_or_else(|| "no counts".to_string())
    };
    assert_eq!(counts("F.CU")?.pads, 2);
    assert_eq!(counts("B.CU")?.total(), 0);
    // The pads are marked `.smd`, so no note about unmarked pads.
    assert!(!copper_notes(&out)
        .iter()
        .any(|n| n.contains("not marked surface-mount")));
    Ok(())
}

#[test]
fn f6_and_f11_turned_pads_on_both_sides() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-one-bottom-resistor")?;
    let b = &out.board;
    let bottom = layer_index(b, "B.CU")?;
    let found = pads(b);
    assert_eq!(found.len(), 2);
    for (want_y, p) in [-115.8, -114.2].into_iter().zip(&found) {
        assert_eq!(p.0, bottom);
        close(p.1, 125.0);
        close(p.2, want_y);
        assert_eq!(p.3, PadShape::Rectangle);
        close(p.4, 0.9);
        close(p.5, 0.95);
        close(p.6, 90.0);
    }
    let out = read("k10-model-placements")?;
    let b = &out.board;
    let (top, bottom) = (layer_index(b, "F.CU")?, layer_index(b, "B.CU")?);
    // (layer, x, y, size_x, size_y, rotation), as the IPC-2581 reader gives them, in the
    // order we read them: top layer first.
    let want = [
        (top, 136.0, -115.5, 1.0, 1.0, 0.0),
        (top, 139.0, -113.5, 1.5, 0.8, 0.0),
        (top, 138.5, -127.0, 1.0, 1.0, 90.0),
        (top, 136.5, -124.0, 1.5, 0.8, 90.0),
        (bottom, 111.5, -117.0, 1.0, 1.0, 90.0),
        (bottom, 113.5, -114.0, 1.5, 0.8, 90.0),
        (bottom, 125.5, -113.0, 1.0, 1.0, 270.0),
        (bottom, 123.5, -116.0, 1.5, 0.8, 270.0),
    ];
    let found = pads(b);
    assert_eq!(found.len(), 8);
    for (w, p) in want.iter().zip(&found) {
        assert_eq!(w.0, p.0);
        close(w.1, p.1);
        close(w.2, p.2);
        close(w.3, p.4);
        close(w.4, p.5);
        close(w.5, p.6);
    }
    Ok(())
}

#[test]
fn f7_through_hole_pads_on_every_copper_layer() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-one-thru-hole-pads")?;
    let b = &out.board;
    let found = pads(b);
    // Two through pads on each layer, and the unplated hole's own pad on the first layer.
    assert_eq!(found.len(), 5);
    for (name, count) in [("F.CU", 3), ("B.CU", 2)] {
        let layer = layer_index(b, name)?;
        let mine: Vec<_> = found.iter().filter(|p| p.0 == layer).collect();
        assert_eq!(mine.len(), count, "{name}");
        let (round, oval) = (mine.first().ok_or("no pad")?, mine.get(1).ok_or("no pad")?);
        close(round.1, 120.0);
        close(round.2, -115.0);
        assert_eq!(round.3, PadShape::Round);
        close(round.4, 1.8);
        close(round.5, 1.8);
        close(oval.1, 125.0);
        close(oval.2, -115.0);
        assert_eq!(oval.3, PadShape::Oval);
        close(oval.4, 2.0);
        close(oval.5, 1.4);
        close(oval.6, 0.0);
    }
    // Every pad carries the hole of the drill hit at its center.
    assert!(b
        .copper
        .iter()
        .all(|c| matches!(c, CopperItem::Pad { hole: Some(_), .. })));
    let notes = copper_notes(&out);
    assert!(
        notes
            .iter()
            .any(|n| n.contains("4 pad(s) are not marked surface-mount")),
        "{notes:?}"
    );
    Ok(())
}

#[test]
fn f8_saved_pour_fill_and_its_clearance() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-one-zone")?;
    let b = &out.board;
    let top = layer_index(b, "F.CU")?;
    // One region on F.Cu, then the via, which takes its ring from the via's two pads.
    assert_eq!(b.copper.len(), 2);
    let Some(CopperItem::Region {
        layer,
        contour,
        holes,
        ..
    }) = b.copper.first()
    else {
        return Err("no region".into());
    };
    assert_eq!(*layer, top);
    assert!(holes.is_empty());
    let mut ring = 0;
    for s in &contour.segments {
        let Segment::Line { from, .. } = s else {
            return Err("an arc in the pour".into());
        };
        assert!((105.0..=145.0).contains(&from.x), "{from:?}");
        assert!((-125.0..=-105.0).contains(&from.y), "{from:?}");
        let radius = (from.x - 125.0).hypot(from.y + 115.0);
        if radius < 1.0 {
            // The gap around the via: radius 0.4 + 0.5, with the saved polygon 0.0005 wide of it.
            assert!((radius - 0.9).abs() < 0.006, "{radius}");
            ring += 1;
        }
    }
    assert!(ring > 40, "{ring}");
    // The contour is closed.
    let first = contour.segments.first().ok_or("empty")?;
    let last = contour.segments.last().ok_or("empty")?;
    let (Segment::Line { from: a, .. }, Segment::Line { to: z, .. }) = (first, last) else {
        return Err("not lines".into());
    };
    close(a.x, z.x);
    close(a.y, z.y);
    let counts = b
        .layers
        .get(top)
        .and_then(|l| l.counts)
        .ok_or("no counts")?;
    assert_eq!((counts.areas, counts.vias, counts.pads), (1, 1, 0));
    Ok(())
}

#[test]
fn inner_layers_are_read_and_counted() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-four-layer-stackup")?;
    let b = &out.board;
    assert!(b.copper.is_empty());
    for name in ["F.CU", "IN1.CU", "IN2.CU", "B.CU"] {
        let counts = b
            .layers
            .get(layer_index(b, name)?)
            .and_then(|l| l.counts)
            .ok_or("no counts")?;
        assert_eq!(counts.total(), 0, "{name}");
    }
    // Via pads on each of the four layers of the span export: 6, 7, 6, 5 (the IPC-2581 counts).
    let out = read("k10-via-tenting-spans")?;
    let b = &out.board;
    assert!(b.copper.iter().all(|c| matches!(c, CopperItem::Via { .. })));
    for (name, vias) in [("F.CU", 6), ("IN1.CU", 7), ("IN2.CU", 6), ("B.CU", 5)] {
        let counts = b
            .layers
            .get(layer_index(b, name)?)
            .and_then(|l| l.counts)
            .ok_or("no counts")?;
        assert_eq!((counts.vias, counts.pads), (vias, 0), "{name}");
    }
    // All 24 are matched to the seven drill hits.
    assert!(!copper_notes(&out).iter().any(|n| n.contains("via pad(s)")));
    Ok(())
}

#[test]
fn the_listing_counts_copper() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join("k10-one-track-arc-via");
    let listing = job("k10-one-track-arc-via")?.layer_listing_counted(&Folder(root));
    let top = listing.iter().find(|l| l.name == "F.CU").ok_or("no F.CU")?;
    assert_eq!(
        (top.counts.lines, top.counts.arcs, top.counts.vias),
        (1, 1, 1)
    );
    let mask = listing
        .iter()
        .find(|l| l.name == "F.MASK")
        .ok_or("no mask")?;
    assert_eq!(mask.counts.total(), 0);
    Ok(())
}

#[test]
fn every_export_reads_its_copper_without_warnings() -> Result<(), Box<dyn std::error::Error>> {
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
        for c in &out.board.copper {
            let layer = match c {
                CopperItem::Track { layer, .. }
                | CopperItem::TrackArc { layer, .. }
                | CopperItem::Pad { layer, .. }
                | CopperItem::Region { layer, .. } => *layer,
                CopperItem::Via { .. } => continue,
                other => return Err(format!("{name}: unexpected {other:?}").into()),
            };
            assert_eq!(
                out.board.layers.get(layer).map(|l| l.kind),
                Some(LayerKind::Copper),
                "{name}"
            );
        }
        // Every copper record was read; via pads go into the vias of the drill layers.
        assert!(
            !out.notes
                .iter()
                .any(|n| n.message.contains("copper record(s) are omitted")),
            "{name}: {:?}",
            out.notes
        );
    }
    Ok(())
}

#[test]
fn parts_f5_f6_f11() -> Result<(), Box<dyn std::error::Error>> {
    use board_model::CopperItem;
    for (fixture, expected) in [
        (
            "k10-one-resistor",
            vec![("R1", 125.0, -115.0, 0.0, Side::Top, "test_R_0603", "10k")],
        ),
        (
            "k10-one-bottom-resistor",
            vec![(
                "R1",
                125.0,
                -115.0,
                90.0,
                Side::Bottom,
                "test_R_0603",
                "10k",
            )],
        ),
        (
            "k10-model-placements",
            vec![
                ("U1", 112.0, -115.0, 90.0, Side::Bottom, "test_Part", ""),
                ("U2", 125.0, -115.0, -90.0, Side::Bottom, "test_Part", ""),
                ("U3", 138.0, -115.0, 0.0, Side::Top, "test_Part", ""),
                ("U4", 138.0, -125.0, 90.0, Side::Top, "test_Part", ""),
            ],
        ),
    ] {
        let out = read(fixture)?;
        assert_eq!(out.board.components.len(), expected.len());
        assert_eq!(
            out.board
                .copper
                .iter()
                .filter(|p| matches!(p, CopperItem::Pad { .. }))
                .count(),
            expected.len() * 2
        );
        for (reference, x, y, rotation, side, footprint, value) in expected {
            let c = out
                .board
                .components
                .iter()
                .find(|c| c.designator == reference)
                .ok_or("missing component")?;
            close(c.at.x, x);
            close(c.at.y, y);
            close(c.rotation_deg, rotation);
            assert_eq!(c.side, side);
            assert_eq!(c.footprint, footprint);
            assert_eq!(c.comment, value);
            assert_eq!(
                out.board
                    .copper
                    .iter()
                    .filter(
                        |p| matches!(p, CopperItem::Pad { owner: Some(o), .. } if o == reference)
                    )
                    .count(),
                2
            );
        }
        assert!(!out
            .notes
            .iter()
            .any(|n| n.message.contains("components are omitted")));
    }
    Ok(())
}

#[test]
fn parts_own_through_pads_but_not_a_bare_hole() -> Result<(), Box<dyn std::error::Error>> {
    use board_model::CopperItem;
    let out = read("k10-one-thru-hole-pads")?;
    let pads: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad { owner, hole, .. } => Some((owner.as_deref(), hole.is_some())),
            _ => None,
        })
        .collect();
    // Two through pads on each of two copper layers, plus the 2.0 mm unplated hole that has
    // no copper pad: the drill layer gives it a round pad of its own, which no part owns.
    assert_eq!(pads.len(), 5);
    assert_eq!(
        pads.iter().filter(|(o, h)| *o == Some("J1") && *h).count(),
        4
    );
    assert_eq!(pads.iter().filter(|(o, h)| o.is_none() && *h).count(), 1);
    // That bare hole is not an unexplained pad: the ownership note counts copper pads only.
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("no established component ownership")));
    Ok(())
}

#[test]
fn via_protection_known_numbers() {
    let board = read("k10-via-fill").unwrap().board;

    let vias: Vec<_> = board
        .copper
        .iter()
        .filter_map(|item| {
            if let board_model::CopperItem::Via {
                at,
                diameter,
                drill,
                protection,
                layers,
                ..
            } = item
            {
                Some((at, diameter, drill, protection, layers))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(vias.len(), 5);
    for (x, y, filled, capped, plugged, blind) in [
        (110.0, -110.0, false, false, false, false),
        (120.0, -110.0, true, false, false, false),
        (130.0, -110.0, true, true, false, false),
        (110.0, -120.0, false, false, true, false),
        (120.0, -120.0, true, false, false, true),
    ] {
        let (_, diameter, drill, protection, layers) = vias
            .iter()
            .find(|(at, ..)| (at.x - x).abs() < 0.001 && (at.y - y).abs() < 0.001)
            .unwrap();
        assert!((**diameter - 0.6).abs() < 0.001);
        assert!((**drill - 0.3).abs() < 0.001);
        assert_eq!(protection.filled, filled.then_some(true));
        assert_eq!(protection.capped, capped.then_some(true));
        assert_eq!(protection.plugged, [plugged.then_some(true); 2]);
        assert_eq!(protection.covered, [None; 2]);
        if blind {
            assert_eq!(**layers, Some((0, 1)));
        }
    }
}

#[test]
fn the_saved_pour_carries_its_net() -> Result<(), Box<dyn std::error::Error>> {
    let out = read("k10-one-zone")?;
    let net = out.board.copper.iter().find_map(|c| match c {
        CopperItem::Region { net, .. } => Some(net.as_deref()),
        _ => None,
    });
    assert_eq!(net, Some(Some("GND")));
    Ok(())
}

#[test]
fn tracks_and_matched_vias_keep_their_feature_net() -> Result<(), Box<dyn std::error::Error>> {
    let b = read("k10-one-track-arc-via")?.board;
    assert!(b
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Track { net: Some(n), .. } if n == "SIG")));
    assert!(b
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Via { net: Some(n), .. } if n == "GND")));
    // The through-hole fixture explicitly assigns no net to its component pads.
    let b = read("k10-one-thru-hole-pads")?.board;
    assert!(b
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Pad { net: None, .. })));
    Ok(())
}

#[test]
fn file_units_arrive_as_millimeters_and_ccw_degrees() -> Result<(), Box<dyn std::error::Error>> {
    // k10-model-placements.README.txt records UNITS=MM and refers to the source README.
    // U4 is (38, 25) relative to page (100, 100); the export stores (138, -125), Y up.
    let board = read("k10-model-placements")?.board;
    let part = board
        .components
        .iter()
        .find(|c| c.designator == "U4")
        .ok_or("missing U4")?;
    close(part.at.x, 138.0);
    close(part.at.y, -125.0);
    close(part.rotation_deg, 90.0);
    Ok(())
}

#[test]
fn geometry_labels_are_counted_without_losing_the_via() {
    let out = read("k10-one-track-arc-via").unwrap();
    // The export names VIA_ROUNDD800000 through attribute 1=0 on F.CU,
    // B.CU, and the drill layer; the paired source places a 0.8/0.4 mm via.
    for layer in ["F.CU", "B.CU", "DRILL_PLATED_F.CU-B.CU"] {
        assert!(out.notes.iter().any(|n| n.severity == Severity::Dropped
            && n.message == format!("ODB++: 1 occurrence(s) of feature attribute .geometry on {layer} (features) are not read")));
    }
    assert!(out.board.copper.iter().any(|c| matches!(c,
        CopperItem::Via { diameter, drill, .. }
        if (*diameter - 0.8).abs() < 0.001 && (*drill - 0.4).abs() < 0.001)));
}

#[test]
fn drill_classification_attributes_are_read() {
    let out = read("k10-one-thru-hole-pads").unwrap();
    // In the export, the two plated pad drills carry .drill=0 and the bare
    // unplated hole carries .drill=1, which the drill reader takes.
    assert!(!out.notes.iter().any(|n| n.message.contains(".drill ")));
}

#[test]
fn component_mount_type_is_counted() {
    let out = read("k10-one-resistor").unwrap();
    // The exported CMP for R1 carries ;0=0 with @0 .comp_mount_type.
    assert!(out.notes.iter().any(|n| n.severity == Severity::Dropped
        && n.message == "ODB++: 1 occurrence(s) of feature attribute .comp_mount_type on COMP_+_TOP (components) are not read"));
    assert_eq!(out.board.components.len(), 1);
    assert_eq!(out.board.components[0].designator, "R1");
}

#[test]
fn fabrication_text_attributes_are_counted_but_silkscreen_text_is_read() {
    let out = read("k10-one-resistor").unwrap();
    // The export repeats .string=0 on 28 F.FAB stroke records and 16
    // F.SILKSCREEN stroke records. Only silkscreen reconstructs text labels.
    assert!(out.notes.iter().any(|n| n.severity == Severity::Dropped
        && n.message == "ODB++: 28 occurrence(s) of feature attribute .string on F.FAB (features) are not read"));
    assert!(!out.notes.iter().any(|n| n
        .message
        .contains("feature attribute .string on F.SILKSCREEN")));
}

/// An export folder with one file's text changed.
struct Changed {
    folder: Folder,
    path: &'static str,
    bytes: Vec<u8>,
}

impl Tree for Changed {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        if path == self.path {
            return Ok(Some(self.bytes.clone()));
        }
        self.folder.file(path, most)
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        self.folder.head(path, most)
    }
}

/// `board` read with `from` replaced by `to` in one of its files.
fn read_changed(
    board: &str,
    path: &'static str,
    from: &str,
    to: &str,
) -> Result<ReadOutcome, Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(board);
    let text = std::fs::read_to_string(root.join(path))?;
    let changed = text.replace(from, to);
    assert_ne!(changed, text);
    let tree = Changed {
        folder: Folder(root),
        path,
        bytes: changed.into_bytes(),
    };
    Ok(job(board)?.read(&tree)?)
}

/// Empty `Datasheet` and `Description` properties, and a side without a components file, lose
/// nothing. A property with text is a field of its part.
#[test]
fn component_properties_are_kept_and_not_reported() -> Result<(), Box<dyn std::error::Error>> {
    for name in [
        "k10-one-resistor",
        "k10-empty-outline",
        "k10-model-placements",
    ] {
        let out = read(name)?;
        assert!(
            !out.notes
                .iter()
                .any(|n| n.message.contains("component records")
                    || n.message.contains("component property")),
            "{name}: {:?}",
            out.notes
        );
    }
    let out = read_changed(
        "k10-one-resistor",
        "steps/pcb/layers/comp_+_top/components",
        "PRP Datasheet ''",
        "PRP Datasheet 'see the maker'",
    )?;
    assert!(out
        .board
        .components
        .iter()
        .flat_map(|c| &c.properties)
        .any(|(name, value)| name == "Datasheet" && value == "see the maker"));
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("component property")));
    Ok(())
}

/// Both sides of a board may hold one reference. Each part is read, under a name of its own.
#[test]
fn a_reference_on_two_sides_names_two_parts() -> Result<(), Box<dyn std::error::Error>> {
    let out = read_changed(
        "k10-model-placements",
        "steps/pcb/layers/comp_+_bot/components",
        " U1 ",
        " U3 ",
    )?;
    let mut names: Vec<&str> = out
        .board
        .components
        .iter()
        .map(|c| c.designator.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["U2", "U3", "U3_1", "U4"]);
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("written twice")));
    Ok(())
}
