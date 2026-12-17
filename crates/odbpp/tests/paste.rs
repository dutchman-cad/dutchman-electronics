//! Solder paste of our own CC0 exports (F5, F6, and F11), read through the public API; expected
//! values are the pads of the source boards' README files, in the export's frame
//! (100 + X, -(100 + Y)). Also the notes each export gets for what is not read yet, the table in
//! docs/odbpp/format-notes.md.
use board_model::{Contour, Graphic, LayerKind, ReadError, ReadOutcome, Segment, Side};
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

fn read(board: &str) -> Result<ReadOutcome, Failure> {
    let root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(board);
    let job = read_job(
        &std::fs::read(root.join(INFO_PATH))?,
        &std::fs::read(root.join(MATRIX_PATH))?,
    )?;
    Ok(job.read(&Folder(root))?)
}

/// The center and size of each opening on one side, sorted by x, then y. Every opening of these
/// boards is a rectangle: four lines.
fn openings(out: &ReadOutcome, side: Side) -> Result<Vec<[f64; 4]>, Failure> {
    let layer = out
        .board
        .layers
        .iter()
        .position(|l| l.kind == LayerKind::Paste && l.side == Some(side))
        .ok_or("no paste layer")?;
    let mut found = Vec::new();
    for g in &out.board.graphics {
        let Graphic::Area {
            layer: on,
            contour: Contour { segments },
            holes,
            ..
        } = g
        else {
            continue;
        };
        if *on != layer {
            continue;
        }
        assert!(holes.is_empty());
        assert_eq!(segments.len(), 4);
        let (mut x0, mut y0) = (f64::INFINITY, f64::INFINITY);
        let (mut x1, mut y1) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        for s in segments {
            let Segment::Line { from, .. } = s else {
                return Err("an opening with an arc".into());
            };
            (x0, y0) = (x0.min(from.x), y0.min(from.y));
            (x1, y1) = (x1.max(from.x), y1.max(from.y));
        }
        found.push([(x0 + x1) / 2.0, (y0 + y1) / 2.0, x1 - x0, y1 - y0]);
    }
    found.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    Ok(found)
}

fn check(found: &[[f64; 4]], expected: &[[f64; 4]]) {
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (f, e) in found.iter().zip(expected) {
        assert!(
            f.iter().zip(e).all(|(a, b)| (a - b).abs() < 0.001),
            "{f:?} != {e:?}"
        );
    }
}

/// F5: two 0.9 x 0.95 pads at (24.2,15) and (25.8,15) on the top.
#[test]
fn f5_top_openings() -> Result<(), Failure> {
    let out = read("k10-one-resistor")?;
    check(
        &openings(&out, Side::Top)?,
        &[[124.2, -115.0, 0.9, 0.95], [125.8, -115.0, 0.9, 0.95]],
    );
    check(&openings(&out, Side::Bottom)?, &[]);
    Ok(())
}

/// F6: the same pads on the bottom, turned 90 degrees, at (25,15.8) and (25,14.2).
#[test]
fn f6_bottom_openings() -> Result<(), Failure> {
    let out = read("k10-one-bottom-resistor")?;
    check(&openings(&out, Side::Top)?, &[]);
    check(
        &openings(&out, Side::Bottom)?,
        &[[125.0, -115.8, 0.95, 0.9], [125.0, -114.2, 0.95, 0.9]],
    );
    Ok(())
}

/// F11: pads of 1.0 x 1.0 and 1.5 x 0.8, two parts on each side.
#[test]
fn f11_openings_of_both_sides() -> Result<(), Failure> {
    let out = read("k10-model-placements")?;
    check(
        &openings(&out, Side::Top)?,
        &[
            [136.0, -115.5, 1.0, 1.0],
            [136.5, -124.0, 0.8, 1.5],
            [138.5, -127.0, 1.0, 1.0],
            [139.0, -113.5, 1.5, 0.8],
        ],
    );
    check(
        &openings(&out, Side::Bottom)?,
        &[
            [111.5, -117.0, 1.0, 1.0],
            [113.5, -114.0, 0.8, 1.5],
            [123.5, -116.0, 0.8, 1.5],
            [125.5, -113.0, 1.0, 1.0],
        ],
    );
    Ok(())
}

/// The table of docs/odbpp/format-notes.md: the feature and copper notes of every export.
#[test]
fn each_export_notes_only_its_documentation_layers() -> Result<(), Failure> {
    let documentation = |features: usize, layers: usize| {
        vec![format!(
            "ODB++: {features} documentation feature(s) on {layers} layer(s) are omitted (not supported yet)"
        )]
    };
    for (board, expected) in [
        ("k10-empty-outline", vec![]),
        ("k10-four-layer-stackup", vec![]),
        ("k10-model-placements", vec![]),
        ("k10-one-bottom-resistor", documentation(28, 1)),
        ("k10-one-resistor", documentation(28, 1)),
        ("k10-one-thru-hole-pads", vec![]),
        ("k10-one-track-arc-via", vec![]),
        ("k10-one-zone", vec![]),
        ("k10-outline-shapes", vec![]),
        ("k10-silkscreen", vec![]),
        ("k10-via-tenting-spans", documentation(4, 2)),
    ] {
        let found: Vec<String> = read(board)?
            .notes
            .into_iter()
            .map(|n| n.message)
            .filter(|m| {
                m.contains("feature(s) on")
                    || m.contains("copper record(s)")
                    || m.contains("solder paste")
            })
            .collect();
        assert_eq!(found, expected, "{board}");
    }
    Ok(())
}
