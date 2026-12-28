//! Documentation: the drawings on the `DOCUMENT` layers of the matrix, for a conversion and for a
//! layer mapping that names one. A package draws none of them.
//!
//! The records are those of the silkscreen (`fab-layers`, an export of our own CC0 board with a
//! drawing on every such layer): lines, arcs, rings, pads, and surfaces, and the letters of a
//! text as strokes. See docs/odbpp/format-notes.md, "Documentation layers".
use super::*;
use board_model::{Graphic, Layer, LayerKind, LayerMap, LayerPurpose};

/// The most drawings and contour points of all documentation layers together. A layer that goes
/// past it is omitted with a note, so a job with huge drawings still converts.
const MAX_DRAWN: usize = 250_000;
/// The most texts, and characters of one, that a note shows.
const SHOWN_TEXTS: usize = 5;
const SHOWN_CHARS: usize = 32;
/// The most different texts kept for that note.
const MAX_TEXTS: usize = 1024;

/// What the name of a layer says it is for: the courtyard, fabrication, and adhesive layers of our
/// exports, whose names start with their side. No other name says a purpose.
pub(super) fn purpose(name: &str) -> Option<(LayerPurpose, Side)> {
    let (side, rest) = match name.split_once('.')? {
        ("F", rest) => (Side::Top, rest),
        ("B", rest) => (Side::Bottom, rest),
        _ => return None,
    };
    let purpose = match rest {
        "COURTYARD" => LayerPurpose::Courtyard,
        "FAB" => LayerPurpose::Assembly,
        "ADHESIVE" => LayerPurpose::GluePoints,
        _ => return None,
    };
    Some((purpose, side))
}

/// Whether the layer holds drawings: every `DOCUMENT` layer but the outline and those that hold
/// how vias are protected.
pub(super) fn is_drawing(layer: &MatrixLayer) -> bool {
    layer.kind == "DOCUMENT" && layer.name != OUTLINE_LAYER && !protection::recognized(layer)
}

/// The board layer of a documentation layer, before anything is on it.
fn board_layer(layer: &MatrixLayer) -> Layer {
    let meaning = purpose(&layer.name);
    Layer {
        name: layer.name.clone(),
        kind: LayerKind::Other,
        side: meaning.as_ref().map(|(_, side)| *side),
        position: None,
        purpose: meaning.map(|(purpose, _)| purpose),
        pair: None,
        counts: None,
    }
}

/// What the drawing layers held.
#[derive(Default)]
pub(super) struct Documents {
    /// The matrix rows read, which are then not counted as omitted.
    pub rows: BTreeSet<u32>,
    pub notes: Vec<Note>,
}

fn dropped(message: String) -> Note {
    Note {
        severity: Severity::Dropped,
        message,
    }
}

/// Reads the documentation layers into `board`: all of them, or those that `map` names.
pub(super) fn read(
    job: &Job,
    tree: &dyn Tree,
    step: &str,
    board: &mut Board,
    all: bool,
    map: &LayerMap,
) -> Result<Documents, ReadError> {
    let mut out = Documents::default();
    let mut lost: BTreeMap<&'static str, usize> = BTreeMap::new();
    let (mut strokes, mut texts) = (0usize, BTreeSet::<String>::new());
    let mut left = MAX_DRAWN;
    let mut names = Budget::new(
        MAX_PART_NAME_BYTES,
        "the drawings repeat too many bytes of part names",
    );
    // Each part's designator and whether it is on top.
    let parts: BTreeSet<(&str, bool)> = board
        .components
        .iter()
        .map(|c| (c.designator.as_str(), c.side == Side::Top))
        .collect();
    let mut indexes = Vec::new();
    for matrix_layer in job.matrix.layers.iter().filter(|l| is_drawing(l)) {
        let layer = board_layer(matrix_layer);
        if !all && !map.names(&layer) {
            continue;
        }
        let bytes = match layer_path(step, &matrix_layer.name, "features") {
            Some(path) => tree.file(&path, MAX_FEATURE_BYTES),
            None => Ok(None),
        };
        // A drawing that cannot be read must not keep the board from being read.
        let parsed = match bytes {
            Ok(Some(bytes)) => copper::parse_as(&bytes, job.info.units, true, true),
            Ok(None) => continue,
            Err(e) => Err(e),
        };
        out.rows.insert(matrix_layer.row);
        let parsed = match parsed {
            Ok(parsed) => parsed,
            Err(e) => {
                out.notes.push(dropped(format!(
                    "ODB++: the drawings on {} cannot be read and are omitted: {e}",
                    layer.name
                )));
                continue;
            }
        };
        let cost = parsed.found.iter().fold(0usize, |sum, (_, shape)| {
            let points = match shape {
                copper::Shape::Region { outer, holes } => holes
                    .iter()
                    .fold(outer.len(), |n, hole| n.saturating_add(hole.len())),
                copper::Shape::Outline { points, .. } => points.len(),
                _ => 0,
            };
            sum.saturating_add(1).saturating_add(points)
        });
        let Some(rest) = left.checked_sub(cost) else {
            out.notes.push(dropped(format!(
                "ODB++: the {} drawing(s) on {} are omitted: the documentation layers hold more \
                 than {MAX_DRAWN} drawings and points",
                parsed.found.len(),
                layer.name
            )));
            continue;
        };
        left = rest;
        let index = board.layers.len();
        let side = layer.side;
        indexes.push((index, layer.purpose.clone(), side));
        board.layers.push(Layer {
            counts: Some(parsed.counts),
            ..layer
        });
        for (record, shape) in &parsed.found {
            let mut owner = None;
            if let Some(text) = parsed.text_of.get(record) {
                strokes = strokes.saturating_add(1);
                let string = parsed.strings.get(text).map_or("?", String::as_str);
                if texts.len() < MAX_TEXTS {
                    texts.insert(string.chars().take(SHOWN_CHARS).collect());
                }
                // As on the silkscreen: a text that spells a part of this side is that part's.
                if side.is_some_and(|s| parts.contains(&(string, s == Side::Top))) {
                    owner = Some(names.copy(string)?);
                }
            }
            let graphic: Graphic = silk::graphic(index, shape, owner);
            board.graphics.push(graphic);
        }
        for (why, n) in parsed.lost {
            let e = lost.entry(why).or_default();
            *e = e.saturating_add(n);
        }
    }
    // A front layer and the back layer of the same purpose are each other's pair.
    for (index, purpose, side) in &indexes {
        let other = indexes
            .iter()
            .find(|(_, p, s)| purpose.is_some() && p == purpose && s != side);
        if let (Some((other, _, _)), Some(layer)) = (other, board.layers.get_mut(*index)) {
            layer.pair = Some(*other);
        }
    }
    if strokes > 0 {
        let shown: Vec<&str> = texts.iter().take(SHOWN_TEXTS).map(String::as_str).collect();
        out.notes.push(dropped(format!(
            "ODB++: {strokes} stroke(s) on documentation layers spell text ({}); they are kept as \
             strokes, and the text's font, height, and anchor are omitted",
            shown.join(", ")
        )));
    }
    for (why, n) in lost {
        out.notes.push(dropped(format!(
            "ODB++: {n} record(s) on documentation layers are omitted: {why}"
        )));
    }
    Ok(out)
}
