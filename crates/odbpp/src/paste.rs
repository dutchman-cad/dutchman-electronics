//! Solder paste: the pads, lines, arcs, rings, and surfaces of each `SOLDER_PASTE` layer are the stencil's
//! openings, read as drawings on a paste layer of the board. See docs/odbpp/format-notes.md for what each record means,
//! and the export it was read in.
use super::*;
use crate::copper::{contour, parse_as, Shape};
use board_model::{Contour, Graphic, Layer, LayerKind, PadShape, Point, Segment};

/// The most paste openings of one job.
const MAX_OPENINGS: usize = 1_000_000;

/// The solder paste layers of the matrix, in row order.
pub(super) fn layers(job: &Job) -> impl Iterator<Item = &MatrixLayer> {
    job.matrix
        .layers
        .iter()
        .filter(|l| l.kind == "SOLDER_PASTE" && l.context == "BOARD")
}

/// Reads the paste layers into `board`: a layer each, then one area for each opening. The layers
/// are added after all others, so no earlier layer index changes. Returns the notes for what was
/// left out.
pub(super) fn read(
    job: &Job,
    tree: &dyn Tree,
    step: &str,
    board: &mut Board,
) -> Result<Vec<Note>, ReadError> {
    let signals = job.signals();
    let mut lost: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut unplaced = 0usize;
    let mut openings = 0usize;
    for matrix_layer in layers(job) {
        let side = mask::side_of(matrix_layer.row, &signals);
        let bytes = match layer_path(step, &matrix_layer.name, "features") {
            Some(path) => tree.file(&path, MAX_FEATURE_BYTES)?,
            None => None,
        };
        let (Some(side), Some(bytes)) = (side, bytes) else {
            unplaced = unplaced.saturating_add(1);
            continue;
        };
        // A pad marked as a via's is an ordinary opening here, as on the solder mask.
        let parsed = parse_as(&bytes, job.info.units, true, true).map_err(|e| match e {
            ReadError::Invalid(s) => bad(format!("{}: {s}", matrix_layer.name)),
            other => other,
        })?;
        // The records hold copies of all they need from the file.
        drop(bytes);
        let index = board.layers.len();
        board.layers.push(Layer {
            name: matrix_layer.name.clone(),
            kind: LayerKind::Paste,
            side: Some(side),
            position: None,
            purpose: None,
            pair: None,
            counts: Some(parsed.counts),
        });
        for (_, shape) in parsed.found {
            let graphic = match shape {
                Shape::Pad {
                    at,
                    shape,
                    size_x,
                    size_y,
                    rotation_deg,
                } => Graphic::Area {
                    layer: index,
                    contour: mask::pad_outline(shape, size_x, size_y, at, rotation_deg),
                    holes: Vec::new(),
                    owner: None,
                },
                Shape::Outline { points, .. } => Graphic::Area {
                    layer: index,
                    contour: contour(&points),
                    holes: Vec::new(),
                    owner: None,
                },
                Shape::Region { outer, holes } => Graphic::Area {
                    layer: index,
                    contour: contour(&outer),
                    holes: holes.iter().map(|h| contour(h)).collect(),
                    owner: None,
                },
                Shape::Track { from, to, width } => Graphic::Path {
                    layer: index,
                    contour: Contour {
                        segments: vec![Segment::Line { from, to }],
                    },
                    width,
                    owner: None,
                },
                Shape::Ring { at, outer, inner } => Graphic::Area {
                    layer: index,
                    contour: mask::pad_outline(PadShape::Round, outer, outer, at, 0.0),
                    holes: vec![mask::pad_outline(PadShape::Round, inner, inner, at, 0.0)],
                    owner: None,
                },
                Shape::Arc {
                    from,
                    to,
                    center,
                    width,
                } => {
                    // The record runs clockwise from its start; our arcs run counter-clockwise.
                    let angle = |p: Point| (p.y - center.y).atan2(p.x - center.x).to_degrees();
                    Graphic::Arc {
                        layer: index,
                        center,
                        radius: (from.x - center.x).hypot(from.y - center.y),
                        start_deg: angle(to),
                        end_deg: angle(from),
                        width,
                        owner: None,
                    }
                }
            };
            openings = openings.saturating_add(1);
            if openings > MAX_OPENINGS {
                return Err(bad("the solder paste has too many openings"));
            }
            board.graphics.push(graphic);
        }
        for (why, n) in parsed.lost {
            let e = lost.entry(why).or_default();
            *e = e.saturating_add(n);
        }
    }
    let mut notes: Vec<Note> = lost
        .into_iter()
        .map(|(why, n)| Note {
            severity: Severity::Dropped,
            message: format!("ODB++: {n} solder paste record(s) are omitted: {why}"),
        })
        .collect();
    if unplaced > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "ODB++: {unplaced} solder paste layer(s) have no file or lie between copper \
                 layers (or the job has one copper layer) and are omitted"
            ),
        });
    }
    Ok(notes)
}
