//! Pads without a hole and their solder paste. A `pcb_smtpad` lies on one layer, so a pad with
//! copper on several layers is several of them. Their solder paste is in `paste.rs`.
use super::growth::Growth;
use super::{areas::Copper, loss, pieces};
use dutchman_board_core::{Note, Refusal, Stage, WorkMeter};
use dutchman_board_model::*;
use serde_json::{json, Value};

/// The copper of one pad on one layer, and where it lies on the board.
pub(super) struct Face<'a> {
    pub(super) id: &'a str,
    pub(super) shape: &'a Shape,
    /// The layer's name for the part on its own side of the board.
    pub(super) layer: &'static str,
    /// The side of the footprint before it is placed, `None` for an inner layer.
    pub(super) local: Option<Side>,
    pub(super) angle: f64,
}

/// The outer layers first, then the inner ones from the top down: the names sort that way.
fn rank(layer: &str) -> (u8, &str) {
    match layer {
        "top" => (0, layer),
        "bottom" => (1, layer),
        _ => (2, layer),
    }
}

pub(super) fn sort(faces: &mut [Face]) {
    faces.sort_by_key(|face| rank(face.layer));
}

/// The ID of the pad's element for one piece of its copper on a layer. On the first layer the first
/// piece has the pad's own ID.
pub(super) fn id(pad: &str, layer: &str, first: bool, piece: usize) -> String {
    match (first, piece) {
        (true, 0) => pad.to_string(),
        (false, 0) => format!("{pad}/{layer}"),
        _ => format!("{pad}/{layer}/{piece}"),
    }
}

/// The elements for the copper of one face, one for each piece.
pub(super) struct Written {
    /// Each element with the corners of its polygon on the board, which are not in the element: as
    /// JSON values they would take many times the room of their text.
    pub(super) elements: Vec<(Value, Vec<Point>)>,
    /// Says that arcs became chords.
    pub(super) chords: Option<Note>,
}

/// The copper of one face. `None` for a shape outside the envelope. A gap that is joined to the
/// edge gets its note here.
pub(super) fn copper(
    face: &Face,
    on_board: impl Fn(&Point) -> Point,
    (path, notes): (&str, &mut Vec<Note>),
    limits: (&mut Growth, &mut WorkMeter),
) -> Result<Option<Written>, Refusal> {
    if let Some(element) = plain(face) {
        return Ok(Some(Written {
            elements: vec![(element, Vec::new())],
            chords: None,
        }));
    }
    let Some(drawing) = pieces::drawing(face.shape, path, notes, limits)? else {
        return Ok(None);
    };
    if drawing.cut {
        let message =
            "Circuit JSON pads cannot have holes, so a cut with no width joins the gap in this \
         copper to its edge. The copper is the same";
        notes.push(
            Note::new("target.intent_flattened", Stage::Encode, message).with_path(object_path(
                path,
                "padstack/layers",
                face.id,
            )),
        );
    }
    let polygon = |points: &Vec<Point>| {
        let points: Vec<_> = points.iter().map(&on_board).collect();
        let element = json!({"type":"pcb_smtpad","shape":"polygon","points":[]});
        (element, points)
    };
    Ok(Some(Written {
        elements: drawing.pieces.iter().map(polygon).collect(),
        chords: drawing.chords,
    }))
}

/// The element for a shape that has fields of its own.
fn plain(face: &Face) -> Option<Value> {
    let angle = face.angle;
    Some(match face.shape {
        Shape::Circle { diameter } => {
            json!({"type":"pcb_smtpad","shape":"circle","radius":diameter/2.0})
        }
        Shape::Rectangle { width, height } => {
            json!({"type":"pcb_smtpad","shape":"rotated_rect","width":width,"height":height,"ccw_rotation":angle})
        }
        Shape::RoundedRectangle {
            width,
            height,
            corner_radius,
            corner_radius_ratio,
            corners,
        } if corners.is_none() && (corner_radius.is_some() || corner_radius_ratio.is_some()) => {
            let radius =
                corner_radius.or_else(|| corner_radius_ratio.map(|r| r * width.min(*height)));
            json!({"type":"pcb_smtpad","shape":"rotated_rect","width":width,"height":height,"ccw_rotation":angle,"corner_radius":radius})
        }
        Shape::Oval { width, height } => {
            json!({"type":"pcb_smtpad","shape":"rotated_pill","width":width,"height":height,"radius":width.min(*height)/2.0,"ccw_rotation":angle})
        }
        _ => return None,
    })
}

/// Notes what a padstack draws that is neither the copper of its elements, their paste, nor their
/// mask openings (those are `mask.rs`'s): paste that is stated for a face without copper, and copper on a layer
/// that the stack does not have. Other copper without an element has its note already.
pub(super) fn unheld(
    copper: &Copper,
    stack: &Padstack,
    faces: &[Face],
    path: &str,
    notes: &mut Vec<Note>,
) {
    let has = |side| faces.iter().any(|face| face.local == Some(side));
    let (top, bottom) = (has(Side::Top), has(Side::Bottom));
    // Paste and mask on a face with copper.
    let on_face = |id: &str| {
        copper.board.layers.get(id).is_some_and(|l| {
            matches!(l.kind, LayerKind::Paste | LayerKind::SolderMask)
                && ((top && l.side == Side::Top) || (bottom && l.side == Side::Bottom))
        })
    };
    for (id, drawn) in &stack.layers {
        if matches!(drawn, LayerShape::Shape { .. }) && !copper.in_stack(id) && !on_face(id) {
            loss(notes, &object_path(path, "padstack/layers", id));
        }
    }
    for (id, margin) in &stack.margins {
        let paste = copper.board.layers.get(id).map(|l| l.kind) == Some(LayerKind::Paste);
        // The rule of the board says nothing about a face without copper.
        if paste && !on_face(id) && margin.inherited_from != Some(Inheritance::BoardRule) {
            loss(notes, &object_path(path, "padstack/margins", id));
        }
    }
}

/// Says that one pad became several elements, `count` on so many layers. `drilled` is for a pad
/// with an unplated hole.
pub(super) fn split(
    (count, layers): (usize, usize),
    drilled: bool,
    path: &str,
    notes: &mut Vec<Note>,
) {
    if count > 1 {
        let hole = if drilled {
            "an unplated hole"
        } else {
            "no hole"
        };
        let copper = if count == layers {
            format!("copper on {count} layers")
        } else {
            let plural = if layers == 1 { "" } else { "s" };
            format!("{count} separate pieces of copper on {layers} layer{plural}")
        };
        notes.push(
            Note::new(
                "target.intent_flattened",
                Stage::Encode,
                format!(
                    "The pad has {copper} and {hole}, so it becomes {count} pads that share a port"
                ),
            )
            .with_path(format!("{path}/padstack/layers")),
        );
    }
}

/// Says that a plated pad became a plated hole with `count` surface pads over it.
pub(super) fn stacked(count: usize, path: &str, notes: &mut Vec<Note>) {
    if count == 0 {
        return;
    }
    let plural = if count == 1 { "" } else { "s" };
    let message = format!(
        "The pad has more copper on {count} layer{plural} than on the others, so it becomes a \
         plated hole with {count} surface pad{plural} over it that share its port and number"
    );
    notes.push(
        Note::new("target.intent_flattened", Stage::Encode, message)
            .with_path(format!("{path}/padstack/layers")),
    );
}
