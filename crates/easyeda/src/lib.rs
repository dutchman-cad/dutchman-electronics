//! EasyEDA Standard reader: the board outline and cutouts of an EasyEDA Standard PCB document
//! (a JSON file) into the neutral board model.
//!
//! This reader is derived only from three openly licensed boards committed under
//! `tests/boards/` (see `docs/easyeda/sources.md` and `docs/easyeda/plan.md`). It reads what
//! those boards show: the unit, the origin, the Y direction, and the outline drawn on layer 10
//! as lines and arcs. Everything else in the file is counted in a [`Note`]; nothing is dropped
//! silently.

use board_model::{
    Board, Detection, InputFormat, Note, Outline, Point, ReadError, ReadOutcome, Severity,
};
use serde_json::Value;

mod outline;

/// Millimeters in one file unit (10 mil), shown from the three boards in `docs/easyeda/plan.md`.
pub const MM_PER_UNIT: f64 = 0.254;
/// The layer number the three boards draw their outline on.
pub const OUTLINE_LAYER: &str = "10";
/// Coordinates larger than this many file units are refused as not a real board.
const MAX_COORD: f64 = 10_000_000.0;
/// The most outline pieces a file may hold before it is refused as hostile.
const MAX_OUTLINE_PIECES: usize = 10_000;

/// The EasyEDA Standard PCB document format.
#[derive(Clone, Copy, Debug, Default)]
pub struct EasyEda;

impl InputFormat for EasyEda {
    fn id(&self) -> &'static str {
        "easyeda_std"
    }

    fn name(&self) -> &'static str {
        "EasyEDA Standard PCB (.json)"
    }

    fn extensions(&self) -> &'static [&'static str] {
        &["json"]
    }

    fn detect(&self, head: &[u8], extension: Option<&str>) -> Detection {
        let named = extension.is_some_and(|e| e.eq_ignore_ascii_case("json"));
        let text = String::from_utf8_lossy(head);
        let looks = text.trim_start().starts_with('{')
            && text.contains("\"head\"")
            && text.contains("\"docType\"")
            && text.contains("\"editorVersion\"");
        match (looks, named) {
            (true, _) => Detection::Yes,
            (false, true) => Detection::MaybeByName,
            (false, false) => Detection::No,
        }
    }

    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        board_model::input_limits::check_json(bytes)?;
        let doc: Value = serde_json::from_slice(bytes)
            .map_err(|e| ReadError::Invalid(format!("not JSON: {e}")))?;
        let doc = doc
            .as_object()
            .ok_or_else(|| ReadError::Invalid("the document is not a JSON object".into()))?;
        let head = doc
            .get("head")
            .and_then(Value::as_object)
            .ok_or_else(|| ReadError::Invalid("no \"head\" object".into()))?;
        let doc_type = head.get("docType").and_then(as_text);
        if doc_type.as_deref() != Some("3") {
            return Err(ReadError::NotYet(format!(
                "document type {}: only PCB documents (docType 3) are read",
                doc_type.as_deref().unwrap_or("missing")
            )));
        }
        let origin = Point {
            x: number(head.get("x"), "head x")?,
            y: number(head.get("y"), "head y")?,
        };
        let shapes = doc
            .get("shape")
            .and_then(Value::as_array)
            .ok_or_else(|| ReadError::Invalid("no \"shape\" list".into()))?;

        let mut notes = Vec::new();
        let drawn = outline::collect(shapes, origin, &mut notes)?;
        let Outline { outer, cutouts } = outline::close(drawn, &mut notes)?;
        notes.push(note(
            Severity::Dropped,
            "EasyEDA: the layer table, design rules, panel settings, and net colors were not read; \
             the board has no layers and no stack-up",
        ));
        notes.push(note(
            Severity::Info,
            "EasyEDA: the file states no board thickness",
        ));
        Ok(ReadOutcome {
            board: Board {
                outline: Outline { outer, cutouts },
                ..Board::default()
            },
            notes,
            ..ReadOutcome::default()
        })
    }
}

pub(crate) fn note(severity: Severity, message: impl Into<String>) -> Note {
    Note {
        severity,
        message: message.into(),
    }
}

/// A JSON string or number as text.
fn as_text(v: &Value) -> Option<String> {
    match v {
        Value::String(s) => Some(s.trim().to_owned()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// A coordinate given as a JSON string or number, in file units.
fn number(v: Option<&Value>, what: &str) -> Result<f64, ReadError> {
    let text = v
        .and_then(as_text)
        .ok_or_else(|| ReadError::Invalid(format!("{what} is missing")))?;
    coordinate(&text, what)
}

pub(crate) fn coordinate(text: &str, what: &str) -> Result<f64, ReadError> {
    match text.parse::<f64>() {
        Ok(v) if v.is_finite() && v.abs() <= MAX_COORD => Ok(v),
        _ => Err(ReadError::Invalid(format!(
            "{what} is not a usable number: {text:?}"
        ))),
    }
}

/// A point in millimeters from one in file units: the unit is 0.254 mm, the origin is the
/// head's x and y, and the file's Y runs downward, so it is flipped.
pub(crate) fn to_mm(x: f64, y: f64, origin: Point) -> Point {
    Point {
        x: (x - origin.x) * MM_PER_UNIT,
        y: (origin.y - y) * MM_PER_UNIT,
    }
}
