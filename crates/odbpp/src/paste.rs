//! Solder paste: the pads of each `SOLDER_PASTE` layer are the stencil's openings, read as filled
//! areas on a paste layer of the board. See docs/odbpp/format-notes.md for what each record means,
//! and the export it was read in.
use super::*;
use crate::copper::{parse_as, Shape};
use board_model::{Graphic, Layer, LayerKind};

/// The most paste openings of one job.
const MAX_OPENINGS: usize = 1_000_000;

const NOT_A_PAD: &str =
    "a line, an arc, or a surface, which a solder paste layer has in none of our exports";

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
        let parsed = parse_as(&bytes, false, true).map_err(|e| match e {
            ReadError::Invalid(s) => bad(format!("{}: {s}", matrix_layer.name)),
            other => other,
        })?;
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
            let Shape::Pad {
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
            } = shape
            else {
                let n = lost.entry(NOT_A_PAD).or_default();
                *n = n.saturating_add(1);
                continue;
            };
            openings = openings.saturating_add(1);
            if openings > MAX_OPENINGS {
                return Err(bad("the solder paste has too many openings"));
            }
            board.graphics.push(Graphic::Area {
                layer: index,
                contour: mask::pad_outline(shape, size_x, size_y, at, rotation_deg),
                holes: Vec::new(),
                owner: None,
            });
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
            message: format!("ODB++: {n} solder paste record(s) are not read: {why}"),
        })
        .collect();
    if unplaced > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "ODB++: {unplaced} solder paste layer(s) have no file or lie between copper \
                 layers (or the job has one copper layer) and are not read"
            ),
        });
    }
    Ok(notes)
}
