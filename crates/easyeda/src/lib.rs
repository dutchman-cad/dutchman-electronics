//! Reads an EasyEDA Standard board (a `.json` file whose `head.docType` is `"3"`) into the
//! neutral board model.
//!
//! What is read so far (steps 1 and 2 of `docs/easyeda/plan.md`): the board outline, from the
//! lines, arcs and circles on the file's board outline layer, and the copper on the two outer
//! layers: tracks, pads, and vias (`copper.rs`). Everything else in the file is counted in
//! a note, never dropped silently. The file states no board thickness, so [`Board::thickness`]
//! stays `None` and a note says so.
//!
//! Everything here was learned from openly licensed boards (`tests/boards`) and from the Gerber
//! files one of them was exported to, never from the vendor's documentation or any converter:
//! see `docs/easyeda/sources.md`.
//!
//! Units: a coordinate is 0.254 mm (10 mil). The origin is the point `head.x`, `head.y`, and Y
//! points down in the file; the model has Y up.

mod copper;
mod outline;

use board_model::{
    Board, Detection, InputFormat, Layer, LayerKind, Note, Outline, ReadError, ReadOutcome,
    Severity, Side,
};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Millimeters per file unit, from the board `alxlab-zone66x/Bourns-601-...` and its own Gerber
/// export: a 38 x 102 unit outline is 9.65199 x 25.90799 mm in that Gerber's outline layer.
pub const MM_PER_UNIT: f64 = 0.254;

/// The layer id of the board outline in every board we have seen; used when a file lists no
/// layer named like it.
const DEFAULT_OUTLINE_LAYER: &str = "10";

/// The EasyEDA Standard board reader.
pub struct EasyEda;

impl InputFormat for EasyEda {
    fn id(&self) -> &'static str {
        "easyeda_std"
    }

    fn name(&self) -> &'static str {
        "EasyEDA Standard board (.json)"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["json"]
    }

    /// A `.json` name alone never claims a file (other formats use it): the head must say it is
    /// a board document.
    fn detect(&self, head: &[u8], _extension: Option<&str>) -> Detection {
        let text = String::from_utf8_lossy(head);
        if text.trim_start().starts_with('{') && says_pcb(&text) {
            Detection::Yes
        } else {
            Detection::No
        }
    }

    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        read(bytes)
    }
}

/// Whether the text has `"docType"` followed by the PCB document type 3.
fn says_pcb(text: &str) -> bool {
    let Some(at) = text.find("\"docType\"") else {
        return false;
    };
    let rest = text.get(at + "\"docType\"".len()..).unwrap_or("");
    let rest = rest.trim_start().strip_prefix(':').unwrap_or("");
    let rest = rest.trim_start().trim_start_matches('"');
    rest.starts_with('3')
}

/// A JSON number, or a string holding one, that is finite.
fn number(value: Option<&Value>) -> Option<f64> {
    let n = match value? {
        Value::Number(n) => n.as_f64()?,
        Value::String(s) => s.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    n.is_finite().then_some(n)
}

/// The id of the layer the file names `BoardOutline` (a file spells it `BoardOutLine` too).
fn outline_layer(doc: &Map<String, Value>) -> String {
    doc.get("layers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find_map(|layer| {
            let mut fields = layer.split('~');
            let id = fields.next()?;
            let name = fields.next()?;
            name.eq_ignore_ascii_case("BoardOutline")
                .then(|| id.to_string())
        })
        .unwrap_or_else(|| DEFAULT_OUTLINE_LAYER.to_string())
}

/// The copper layer with the file's id, named as the file names it.
fn copper_layer(doc: &Map<String, Value>, id: &str, default: &str, side: Side) -> Layer {
    let name = doc
        .get("layers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .find_map(|layer| {
            let mut fields = layer.split('~');
            (fields.next()? == id).then(|| fields.next().map(str::to_string))?
        })
        .unwrap_or_else(|| default.to_string());
    Layer {
        name,
        kind: LayerKind::Copper,
        side: Some(side),
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    }
}

fn read(bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
    board_model::input_limits::check_json(bytes)?;
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|e| ReadError::Invalid(format!("not EasyEDA JSON: {e}")))?;
    let doc = value
        .as_object()
        .ok_or_else(|| ReadError::Invalid("the file is not a JSON object".into()))?;
    let head = doc
        .get("head")
        .and_then(Value::as_object)
        .ok_or_else(|| ReadError::Invalid("no head object: not an EasyEDA document".into()))?;
    let doc_type = match head.get("docType") {
        Some(Value::String(s)) => s.trim().to_string(),
        Some(Value::Number(n)) => n.to_string(),
        _ => return Err(ReadError::Invalid("the head has no docType".into())),
    };
    if doc_type != "3" {
        return Err(ReadError::Invalid(format!(
            "document type {doc_type} is not a board (the boards we read say 3)"
        )));
    }
    let (Some(ox), Some(oy)) = (number(head.get("x")), number(head.get("y"))) else {
        return Err(ReadError::Invalid(
            "the head has no origin (x and y)".into(),
        ));
    };
    let shapes = doc
        .get("shape")
        .and_then(Value::as_array)
        .ok_or_else(|| ReadError::Invalid("no shape list".into()))?;

    let layer = outline_layer(doc);
    let frame = outline::Frame { ox, oy };
    let mut found = outline::collect(shapes, &layer, frame)?;
    let copper = copper::read(shapes, frame)?;
    // What the copper reader handled is no longer unread.
    for (kind, handled) in &copper.handled {
        if let Some(n) = found.skipped.get_mut(kind) {
            *n = n.saturating_sub(*handled);
        }
    }
    found.skipped.retain(|_, n| *n > 0);
    let mut notes = Vec::new();
    let built = outline::build(found.pieces, found.circles, &mut notes)?;

    if found.unreadable > 0 {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{} outline object(s) could not be read (an arc that is not circular, or a damaged object)",
                found.unreadable
            ),
        });
    }
    if !found.other_on_outline.is_empty() {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "objects on the board outline layer that are not read: {}",
                counts(&found.other_on_outline)
            ),
        });
    }
    if !found.skipped.is_empty() {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "not read yet (only the board outline and the copper tracks, pads, and vias are): {}",
                counts(&found.skipped)
            ),
        });
    }
    notes.extend(copper.notes());
    notes.push(Note {
        severity: Severity::Info,
        message: "the file states no board thickness".into(),
    });

    let board = Board {
        thickness: None,
        layers: vec![
            copper_layer(doc, "1", "TopLayer", Side::Top),
            copper_layer(doc, "2", "BottomLayer", Side::Bottom),
        ],
        copper: copper.items,
        outline: Outline {
            outer: built.outer,
            cutouts: built.cutouts,
        },
        ..Board::default()
    };
    Ok(ReadOutcome {
        board,
        notes,
        models: Vec::new(),
        fonts: Vec::new(),
    })
}

/// "34 TRACK, 36 VIA": the counts in the file's own words.
fn counts(map: &BTreeMap<String, usize>) -> String {
    map.iter()
        .map(|(kind, n)| format!("{n} {kind}"))
        .collect::<Vec<_>>()
        .join(", ")
}
