//! Silkscreen of our own CC0 exports (F9 and the part reference texts), read through the public
//! API; expected values are the source boards' README numbers, as the IPC-2581 reader's tests.
use board_model::{Graphic, LayerKind, ReadError, ReadOutcome, Segment, Side};
use odbpp::{read_job, Tree, INFO_PATH, MATRIX_PATH};
use std::path::{Path, PathBuf};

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

type Failure = Box<dyn std::error::Error>;

fn root(board: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(board)
}

fn read(board: &str) -> Result<ReadOutcome, Failure> {
    let root = root(board);
    let job = read_job(
        &std::fs::read(root.join(INFO_PATH))?,
        &std::fs::read(root.join(MATRIX_PATH))?,
    )?;
    Ok(job.read(&Folder(root))?)
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 0.001, "{a} != {b}");
}

fn layer_of(out: &ReadOutcome, side: Side) -> Result<usize, Failure> {
    out.board
        .layers
        .iter()
        .position(|l| l.kind == LayerKind::Silkscreen && l.side == Some(side))
        .ok_or_else(|| "no silkscreen layer".into())
}

fn on(g: &Graphic) -> usize {
    match g {
        Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. } => *layer,
    }
}

/// F9: a line, an arc, a circle, a triangle and the text HELLO, all on the top silkscreen.
#[test]
fn f9_lines_arc_circle_triangle_and_text() -> Result<(), Failure> {
    let out = read("k10-silkscreen")?;
    let top = layer_of(&out, Side::Top)?;
    let bottom = layer_of(&out, Side::Bottom)?;
    let g = &out.board.graphics;
    assert_eq!(g.len(), 33);
    assert!(g.iter().all(|x| on(x) == top));
    assert_eq!(out.board.layers.get(top).and_then(|l| l.pair), Some(bottom));
    // Line (5,5)-(15,5), width 0.15.
    assert!(g
        .iter()
        .any(|x| matches!(x, Graphic::Line { from, to, width, .. }
        if (from.x - 105.0).abs() < 0.001 && (from.y + 105.0).abs() < 0.001
            && (to.x - 115.0).abs() < 0.001 && (to.y + 105.0).abs() < 0.001
            && (*width - 0.15).abs() < 0.001)));
    // Arc of radius 3 about (20,8), width 0.2: a quarter turn, 0 to 90 degrees counter-clockwise.
    let arcs: Vec<_> = g
        .iter()
        .filter_map(|x| match x {
            Graphic::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => Some((*center, *radius, *start_deg, *end_deg, *width)),
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 1);
    let (center, radius, start, end, width) = arcs.first().copied().ok_or("no arc")?;
    close(center.x, 120.0);
    close(center.y, -108.0);
    close(radius, 3.0);
    close(start, 0.0);
    close(end, 90.0);
    close(width, 0.2);
    // Circle of radius 2 about (35,8), width 0.15.
    let circles: Vec<_> = g
        .iter()
        .filter_map(|x| match x {
            Graphic::Path { contour, width, .. } => Some((contour, *width)),
            _ => None,
        })
        .collect();
    assert_eq!(circles.len(), 1);
    let (contour, width) = circles.first().copied().ok_or("no circle")?;
    close(width, 0.15);
    assert_eq!(contour.segments.len(), 4);
    for s in &contour.segments {
        let Segment::Arc { center, radius, .. } = s else {
            return Err("circle piece is not an arc".into());
        };
        close(center.x, 135.0);
        close(center.y, -108.0);
        close(*radius, 2.0);
    }
    // Triangle (5,20), (12,20), (8.5,26): three lines of width 0.15 with those corners.
    let corners = [(105.0, -120.0), (112.0, -120.0), (108.5, -126.0)];
    for (x, y) in corners {
        assert!(
            g.iter()
                .any(|v| matches!(v, Graphic::Line { from, width, .. }
                if (from.x - x).abs() < 0.001 && (from.y - y).abs() < 0.001
                    && (*width - 0.15).abs() < 0.001)),
            "corner {x},{y}"
        );
    }
    // HELLO: 27 strokes of width 0.2, 1.5 mm tall, starting at x = 126.892856.
    let mut points = Vec::new();
    let mut strokes = 0;
    for x in g {
        if let Graphic::Line {
            from, to, width, ..
        } = x
        {
            if (*width - 0.2).abs() < 0.001 {
                strokes += 1;
                points.extend([*from, *to]);
            }
        }
    }
    assert_eq!(strokes, 27);
    let min =
        |f: fn(&board_model::Point) -> f64| points.iter().map(f).fold(f64::INFINITY, f64::min);
    let max =
        |f: fn(&board_model::Point) -> f64| points.iter().map(f).fold(f64::NEG_INFINITY, f64::max);
    close(max(|p| p.y) - min(|p| p.y), 1.5);
    close(min(|p| p.x), 126.892856);
    // The text's center line is KiCad's (30,22) as (130,-122); the letters span 126.89 to 133.18.
    close(max(|p| p.x), 133.178572);
    let notes: Vec<&str> = out.notes.iter().map(|n| n.message.as_str()).collect();
    assert!(
        notes
            .iter()
            .any(|n| n.contains("27 silkscreen stroke(s) spell text (HELLO)")),
        "{notes:?}"
    );
    assert!(!notes.iter().any(|n| n.contains("silkscreen feature(s)")));
    // The counts of the layer: 31 lines, one arc, one pad (the circle's ring).
    let counts = out
        .board
        .layers
        .get(top)
        .and_then(|l| l.counts)
        .ok_or("no counts")?;
    assert_eq!((counts.lines, counts.arcs, counts.pads), (31, 1, 1));
    Ok(())
}

/// Text is stroked into lines in the export itself: the part references of the other exports
/// are strokes with a `.string` attribute, on the layer of their part's side.
#[test]
fn part_references_are_strokes_on_the_side_of_their_part() -> Result<(), Failure> {
    for (board, side, count) in [
        ("k10-one-resistor", Side::Top, 16),
        ("k10-one-bottom-resistor", Side::Bottom, 16),
        ("k10-one-thru-hole-pads", Side::Top, 10),
    ] {
        let out = read(board)?;
        let layer = layer_of(&out, side)?;
        let on_layer: Vec<_> = out
            .board
            .graphics
            .iter()
            .filter(|g| on(g) == layer)
            .collect();
        assert_eq!(on_layer.len(), count, "{board}");
        // The only other graphics are the paste openings.
        let elsewhere = out.board.graphics.iter().filter(|g| {
            out.board
                .layers
                .get(on(g))
                .is_none_or(|l| l.kind != LayerKind::Paste)
        });
        assert_eq!(elsewhere.count(), count, "{board}");
        assert!(
            on_layer.iter().all(
                |g| matches!(g, Graphic::Line { width, .. } if (*width - 0.15875).abs() < 0.0001)
            ),
            "{board}"
        );
        assert!(out
            .notes
            .iter()
            .any(|n| n.message.contains("silkscreen stroke(s) spell text")));
    }
    // The strokes of R1 belong to the part R1 (the text spells its designator).
    let out = read("k10-one-resistor")?;
    let layer = layer_of(&out, Side::Top)?;
    assert!(out
        .board
        .graphics
        .iter()
        .filter(|g| on(g) == layer)
        .all(|g| matches!(g, Graphic::Line { owner: Some(o), .. } if o == "R1")));
    // R1 of the top resistor starts at (124.788333, -115.579271), as the IPC-2581 reader has it.
    let out = read("k10-one-resistor")?;
    assert!(out
        .board
        .graphics
        .iter()
        .any(|g| matches!(g, Graphic::Line { from, .. }
        if (from.x - 124.788333).abs() < 0.001 && (from.y + 115.579271).abs() < 0.001)));
    Ok(())
}

/// Both silkscreen layers of a part-less board are empty, and say nothing about silkscreen.
#[test]
fn an_empty_board_has_two_empty_silkscreen_layers() -> Result<(), Failure> {
    let out = read("k10-empty-outline")?;
    assert!(out.board.graphics.is_empty());
    let n = out
        .board
        .layers
        .iter()
        .filter(|l| l.kind == LayerKind::Silkscreen)
        .count();
    assert_eq!(n, 2);
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.to_lowercase().contains("silkscreen")));
    Ok(())
}

#[test]
fn the_listing_draws_and_counts_silkscreen() -> Result<(), Failure> {
    let root = root("k10-silkscreen");
    let job = read_job(
        &std::fs::read(root.join(INFO_PATH))?,
        &std::fs::read(root.join(MATRIX_PATH))?,
    )?;
    let listing = job.layer_listing_counted(&Folder(root));
    let top = listing
        .iter()
        .find(|l| l.name == "F.SILKSCREEN")
        .ok_or("no F.SILKSCREEN")?;
    assert_eq!(top.drawn_as.name(), "silkscreen-top");
    assert_eq!(top.side, Some(Side::Top));
    assert_eq!(
        (top.counts.lines, top.counts.arcs, top.counts.pads),
        (31, 1, 1)
    );
    let bottom = listing
        .iter()
        .find(|l| l.name == "B.SILKSCREEN")
        .ok_or("no B.SILKSCREEN")?;
    assert_eq!(bottom.drawn_as.name(), "silkscreen-bottom");
    assert_eq!(bottom.counts.total(), 0);
    Ok(())
}

#[test]
fn mapped_courtyard_retains_export_graphics() -> Result<(), Failure> {
    let root = root("k10-silkscreen");
    let tree = Folder(root.clone());
    let mut job = read_job(
        &std::fs::read(root.join(INFO_PATH))?,
        &std::fs::read(root.join(MATRIX_PATH))?,
    )?;
    let original = job.read(&tree)?;
    for row in &mut job.matrix.layers {
        if row.name == "F.SILKSCREEN" {
            row.kind = "DOCUMENT".into();
        }
    }
    for role in ["courtyard", "courtyard-top", "courtyard-bottom"] {
        let mapping = board_model::LayerMap::parse(&format!("F.SILKSCREEN={role}"))?;
        let out = job.read_mapped(&tree, &mapping)?;
        let index = out
            .board
            .layers
            .iter()
            .position(|l| l.name == "F.SILKSCREEN")
            .ok_or("no mapped layer")?;
        assert_eq!(
            out.board.layers.get(index).and_then(|l| l.purpose.as_ref()),
            Some(&board_model::LayerPurpose::Courtyard)
        );
        // F9's README geometry is unchanged when we assign a purpose to its artwork.
        assert_eq!(out.board.graphics, original.board.graphics);
        assert!(out.board.graphics.iter().any(|g| on(g) == index));
        assert!(out.notes.iter().any(|n| n.message.contains("mapping")));
    }
    Ok(())
}
