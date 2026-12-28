//! Real KiCad dimensions, from the records the `board_neutral.dimensions` extension keeps beside
//! the lines and texts that show them. The tokens are those of KiCad's published s-expression
//! format (dev-docs.kicad.org, "Dimensions"). A record whose lines or text were changed since is
//! not used, and the lines and text are written as they are.
use super::{point, quoted};
use dutchman_board_core::Note;
use dutchman_board_model::{
    Board, Curve, Document, GraphicGeometry, LayerKind, Point, StrokeStyle,
};
use serde_json::Value;
use std::collections::BTreeSet;

pub(super) const EXTENSION: &str = "board_neutral.dimensions";
/// The most dimensions of one board that are written again.
const MAX_DIMENSIONS: usize = 10_000;
/// The most lines that draw one dimension.
const MAX_LINES: usize = 16;

/// One dimension that can be written.
pub(super) struct Dimension {
    pub(super) layer: String,
    pub(super) graphics: Vec<String>,
    pub(super) text: Option<String>,
    /// Everything before the text.
    head: String,
    points_at_text: bool,
}

impl Dimension {
    /// The whole form, around the already written `gr_text`, on KiCad's layer `layer`.
    pub(super) fn form(&self, layer: &str, text: &str) -> String {
        format!("{} (layer \"{layer}\") {})\n", self.head, text.trim_end())
    }
}

pub(super) fn number(v: &Value, key: &str) -> Option<f64> {
    v.get(key)?.as_f64().filter(|n| n.is_finite())
}

pub(super) fn flag(v: &Value, key: &str) -> Option<bool> {
    v.get(key)?.as_bool()
}

pub(super) fn pair(v: &Value) -> Option<Point> {
    let a = v.as_array()?;
    Some(Point::new(a.first()?.as_f64()?, a.get(1)?.as_f64()?))
}

pub(super) fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() < 1e-6 && (a.y - b.y).abs() < 1e-6
}

/// Whether the graphic is locked, when it still is the one line the record saw: at its place,
/// solid, and as wide as the dimension, whose own width KiCad draws it with.
pub(super) fn unchanged(
    board: &Board,
    id: &str,
    layer: &str,
    line: &Value,
    width: f64,
) -> Option<bool> {
    let graphic = board.graphics.get(id)?;
    if graphic.layer != layer || graphic.owner.is_some() {
        return None;
    }
    let stroke = graphic.stroke.as_ref()?;
    if (stroke.width - width).abs() >= 1e-6
        || !matches!(stroke.style, None | Some(StrokeStyle::Solid))
    {
        return None;
    }
    let GraphicGeometry::Path { path } = &graphic.geometry else {
        return None;
    };
    let [used] = path.as_slice() else {
        return None;
    };
    let Curve::Line { start, end } = &used.curve else {
        return None;
    };
    let line = line.as_array()?;
    let at = |i: usize| line.get(i)?.as_f64();
    (near(*start, Point::new(at(0)?, at(1)?)) && near(*end, Point::new(at(2)?, at(3)?)))
        .then_some(graphic.locked == Some(true))
}

fn format_words(f: &Value) -> Option<String> {
    let text = |key: &str| f.get(key)?.as_str();
    let code = |key: &str| f.get(key)?.as_u64();
    let mut out = format!(
        " (format (prefix {}) (suffix {}) (units {}) (units_format {}) (precision {})",
        quoted(text("prefix")?),
        quoted(text("suffix")?),
        code("units")?,
        code("units_format")?,
        code("precision")?
    );
    if let Some(value) = text("override_value") {
        out.push_str(&format!(" (override_value {})", quoted(value)));
    }
    if flag(f, "suppress_zeroes")? {
        out.push_str(" (suppress_zeroes yes)");
    }
    out.push(')');
    Some(out)
}

fn read(board: &Board, record: &Value) -> Option<Dimension> {
    let kind = record.get("kind")?.as_str()?;
    if !matches!(
        kind,
        "aligned" | "orthogonal" | "leader" | "center" | "radial"
    ) {
        return None;
    }
    let across = matches!(kind, "aligned" | "orthogonal");
    let layer = record.get("layer")?.as_str()?;
    let drawn = board.layers.get(layer)?.kind;
    if !matches!(drawn, LayerKind::Silkscreen | LayerKind::Mechanical) {
        return None;
    }
    let ids = record.get("graphics")?.as_array()?;
    let lines = record.get("lines")?.as_array()?;
    if ids.is_empty() || ids.len() != lines.len() || ids.len() > MAX_LINES {
        return None;
    }
    let width = number(record, "line_width")?;
    let mut graphics = Vec::new();
    let mut locked = 0usize;
    for (id, line) in ids.iter().zip(lines) {
        let id = id.as_str()?;
        locked = locked.saturating_add(usize::from(unchanged(board, id, layer, line, width)?));
        graphics.push(id.to_string());
    }
    // KiCad locks a dimension whole.
    if locked != 0 && locked != graphics.len() {
        return None;
    }
    let lock = if locked == 0 { "" } else { " (locked yes)" };
    let text = match record.get("text")? {
        Value::Null => None,
        id => {
            let id = id.as_str()?;
            let text = board.texts.get(id)?;
            if text.layer != layer || text.owner.is_some() || text.visible == Some(false) {
                return None;
            }
            Some(id.to_string())
        }
    };
    // Only a center mark has no text.
    if text.is_none() && kind != "center" {
        return None;
    }
    let from = pair(record.get("from")?)?;
    let to = pair(record.get("to")?)?;
    let mut head = format!(
        "(dimension (type {kind}){lock} (pts (xy {}) (xy {}))",
        point(from),
        point(to)
    );
    if across {
        head.push_str(&format!(" (height {})", number(record, "height")?));
    }
    if kind == "orthogonal" {
        head.push_str(&format!(
            " (orientation {})",
            u8::from(flag(record, "vertical")?)
        ));
    }
    if kind == "radial" {
        head.push_str(&format!(
            " (leader_length {})",
            number(record, "leader_length")?
        ));
    }
    match record.get("format")? {
        Value::Null if kind == "center" => {}
        f => head.push_str(&format_words(f)?),
    }
    head.push_str(&format!(
        " (style (thickness {}) (arrow_length {}) (text_position_mode {})",
        width,
        number(record, "arrow_length")?,
        record.get("text_position_mode")?.as_u64()?
    ));
    if across {
        let direction = if flag(record, "arrows_inward")? {
            "inward"
        } else {
            "outward"
        };
        head.push_str(&format!(
            " (arrow_direction {direction}) (extension_height {})",
            number(record, "extension_height")?
        ));
    }
    if kind == "leader" {
        head.push_str(&format!(
            " (text_frame {})",
            record.get("text_frame")?.as_u64()?
        ));
    }
    head.push_str(&format!(
        " (extension_offset {})",
        number(record, "extension_offset")?
    ));
    if flag(record, "keep_text_aligned")? {
        head.push_str(" (keep_text_aligned yes)");
    }
    head.push(')');
    Some(Dimension {
        layer: layer.to_string(),
        graphics,
        text,
        head,
        points_at_text: matches!(kind, "leader" | "radial"),
    })
}

/// The dimensions of the document that can be written; no line or text is in two of them.
pub(super) fn dimensions(document: &Document, board: &Board) -> Vec<Dimension> {
    let records = document
        .extensions
        .get(EXTENSION)
        .and_then(|e| e.value.get("dimensions"))
        .and_then(Value::as_array);
    let mut used = BTreeSet::new();
    let mut texts = BTreeSet::new();
    records
        .into_iter()
        .flatten()
        .take(MAX_DIMENSIONS)
        .filter_map(|r| read(board, r))
        .filter(|d| {
            let fresh = d.graphics.iter().all(|id| !used.contains(id))
                && d.text.as_ref().is_none_or(|id| !texts.contains(id));
            if fresh {
                used.extend(d.graphics.iter().cloned());
                texts.extend(d.text.clone());
            }
            fresh
        })
        .collect()
}

/// How many dimensions of the document are written, and how many of those point at their text.
pub(super) fn counts(document: &Document) -> (usize, usize) {
    document.boards.values().next().map_or((0, 0), |board| {
        let written = dimensions(document, board);
        let pointing = written.iter().filter(|d| d.points_at_text).count();
        (written.len(), pointing)
    })
}

/// Whether a note of the source, that dimensions are only drawings now, is not true of the KiCad
/// board: every dimension it counts is written as a dimension. `written` gives [`counts`].
pub(super) fn keeps_the_link(note: &Note, written: impl FnOnce() -> (usize, usize)) -> bool {
    let all = note
        .message
        .contains("dimension(s) are drawn as lines, arrows, and text that do not follow");
    let pointing = note
        .message
        .contains("radial and leader dimension(s) are drawn without the line to their text");
    if !all && !pointing {
        return false;
    }
    let Some(counted) = note
        .message
        .split(|c: char| !c.is_ascii_digit())
        .find(|word| !word.is_empty())
        .and_then(|word| word.parse::<usize>().ok())
    else {
        return false;
    };
    let (every, with_line) = written();
    (if all { every } else { with_line }) >= counted
}
