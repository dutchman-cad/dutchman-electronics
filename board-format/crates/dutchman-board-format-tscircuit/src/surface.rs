//! Pads without a hole and their solder paste. A `pcb_smtpad` lies on one layer, so a pad with
//! copper on several layers is several of them. The paste is a `pcb_solder_paste` with the fields
//! that tscircuit gives it in our board `feature-sweep`.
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
    pub(super) elements: Vec<Value>,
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
            elements: vec![element],
            chords: None,
        }));
    }
    let Some(drawing) = pieces::drawing(face.shape, path, notes, limits)? else {
        return Ok(None);
    };
    if drawing.cut {
        let message = "A polygon pad of Circuit JSON has no holes, so a cut without width joins \
                       the gap in this copper to its edge; the copper is the same";
        notes.push(
            Note::new("target.intent_flattened", Stage::Encode, message)
                .with_path(format!("{path}/padstack/layers/{}", face.id)),
        );
    }
    let polygon = |points: &Vec<Point>| {
        let points: Vec<_> = points.iter().map(&on_board).collect();
        json!({"type":"pcb_smtpad","shape":"polygon","points":points})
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

/// How far the paste reaches beyond the copper of a face. `Ok(None)` is no paste, or paste that
/// the document says nothing about; `Err` is paste that is not a margin around the copper.
fn margin(board: &Board, stack: &Padstack, face: &Face) -> Result<Option<f64>, ()> {
    let on_face = |id: &&String| {
        board
            .layers
            .get(*id)
            .is_some_and(|l| l.kind == LayerKind::Paste && Some(l.side) == face.local)
    };
    if let Some(id) = stack.layers.keys().find(on_face) {
        return match stack.layers.get(id) {
            Some(LayerShape::Shape {
                shape,
                offset,
                rotation,
            }) if shape == face.shape && *offset == Point::default() && *rotation == 0.0 => {
                Ok(Some(0.0))
            }
            Some(LayerShape::Shape { .. }) => Err(()),
            _ => Ok(None),
        };
    }
    let Some(margin) = stack
        .margins
        .keys()
        .find(on_face)
        .and_then(|id| stack.margins.get(id))
    else {
        return Ok(None);
    };
    match (margin.absolute, margin.ratio) {
        (Some(absolute), None) => Ok(Some(absolute)),
        _ => Err(()),
    }
}

/// The paste on one face, for the pad element `pad`. Paste that shrinks to nothing is not
/// written, and paste of a shape we have not seen gets a note.
pub(super) fn paste(
    board: &Board,
    stack: &Padstack,
    face: &Face,
    pad: &Value,
    path: &str,
    notes: &mut Vec<Note>,
) -> Option<Value> {
    let grown = match margin(board, stack, face) {
        Ok(margin) => margin?,
        Err(()) => {
            loss(notes, &format!("{path}/paste"));
            return None;
        }
    };
    let both = |width: f64, height: f64| {
        let size = (width + 2.0 * grown, height + 2.0 * grown);
        (size.0 > 0.0 && size.1 > 0.0).then_some(size)
    };
    let mut paste = match face.shape {
        Shape::Circle { diameter } => {
            let (diameter, _) = both(*diameter, *diameter)?;
            json!({"shape":"circle","radius":diameter/2.0})
        }
        Shape::Rectangle { width, height } => {
            let (width, height) = both(*width, *height)?;
            json!({"shape":"rotated_rect","width":width,"height":height,"ccw_rotation":face.angle})
        }
        Shape::Oval { width, height } => {
            let (width, height) = both(*width, *height)?;
            json!({"shape":"rotated_pill","width":width,"height":height,"radius":width.min(height)/2.0,"ccw_rotation":face.angle})
        }
        // Paste that shrinks to nothing is no loss, whatever the corners are.
        Shape::RoundedRectangle { width, height, .. } if both(*width, *height).is_none() => {
            return None;
        }
        _ if grown == 0.0 && pad.get("shape") == Some(&json!("polygon")) => {
            json!({"shape":"polygon","points":pad.get("points")})
        }
        _ => {
            loss(notes, &format!("{path}/paste"));
            return None;
        }
    };
    let id = pad.get("pcb_smtpad_id").and_then(Value::as_str)?;
    let fields = paste.as_object_mut()?;
    fields.insert("type".into(), json!("pcb_solder_paste"));
    fields.insert("pcb_solder_paste_id".into(), json!(format!("{id}/paste")));
    fields.insert("pcb_smtpad_id".into(), json!(id));
    for key in ["layer", "pcb_component_id", "x", "y"] {
        if let Some(value) = pad.get(key) {
            fields.insert(key.into(), value.clone());
        }
    }
    Some(paste)
}

/// Notes what a padstack draws that is neither the copper of its elements nor their paste: a mask
/// opening of its own shape, paste that is stated for a face without copper, and copper on a layer
/// that the stack does not have. Other copper without an element has its note already.
pub(super) fn unheld(
    copper: &Copper,
    stack: &Padstack,
    faces: &[Face],
    path: &str,
    notes: &mut Vec<Note>,
) {
    let pasted = |id: &str| {
        copper.board.layers.get(id).is_some_and(|l| {
            l.kind == LayerKind::Paste && faces.iter().any(|face| face.local == Some(l.side))
        })
    };
    for (id, drawn) in &stack.layers {
        if matches!(drawn, LayerShape::Shape { .. }) && !copper.in_stack(id) && !pasted(id) {
            loss(notes, &format!("{path}/padstack/layers/{id}"));
        }
    }
    for (id, margin) in &stack.margins {
        let paste = copper.board.layers.get(id).map(|l| l.kind) == Some(LayerKind::Paste);
        // The rule of the board says nothing about a face without copper.
        if paste && !pasted(id) && margin.inherited_from != Some(Inheritance::BoardRule) {
            loss(notes, &format!("{path}/padstack/margins/{id}"));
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
