//! The source's dimensions, beside the drawings and texts that show them, so that a target with
//! dimensions of its own can write them again.
use dutchman_board_model as n;
use serde_json::{json, Value};

/// The document extension that holds the dimensions.
pub const DIMENSIONS: &str = "board_neutral.dimensions";

/// The record of each dimension whose drawings and text are all in the document.
pub(crate) fn extension(board: &board_model::Board, out: &n::Board, doc: &mut n::Document) {
    let records: Vec<Value> = board
        .dimensions
        .iter()
        .filter_map(|d| record(board, out, d))
        .collect();
    if records.is_empty() {
        return;
    }
    doc.extensions.insert(
        DIMENSIONS.into(),
        n::Extension {
            version: "1".into(),
            required: false,
            value: json!({ "dimensions": records }),
        },
    );
}

fn record(board: &board_model::Board, out: &n::Board, d: &board_model::Dimension) -> Option<Value> {
    use board_model::DimensionKind as K;
    let mut graphics = Vec::new();
    let mut lines = Vec::new();
    for &i in &d.graphics {
        let id = format!("graphic-{i}");
        out.graphics.get(&id)?;
        let board_model::Graphic::Line { from, to, .. } = board.graphics.get(i)? else {
            return None;
        };
        graphics.push(id);
        lines.push([from.x, from.y, to.x, to.y]);
    }
    let text = match d.text {
        Some(i) => {
            let id = format!("text-{i}");
            out.texts.get(&id)?;
            Some(id)
        }
        None => None,
    };
    let kind = match d.kind {
        K::Aligned => "aligned",
        K::Orthogonal => "orthogonal",
        K::Leader => "leader",
        K::Center => "center",
        K::Radial => "radial",
    };
    let format = d.format.as_ref().map(|f| {
        json!({
            "prefix": f.prefix,
            "suffix": f.suffix,
            "units": f.units,
            "units_format": f.units_format,
            "precision": f.precision,
            "suppress_zeroes": f.suppress_zeroes,
            "override_value": f.override_value,
        })
    });
    Some(json!({
        "kind": kind,
        "layer": format!("layer-{}", d.layer),
        "from": [d.from.x, d.from.y],
        "to": [d.to.x, d.to.y],
        "height": d.height,
        "vertical": d.vertical,
        "leader_length": d.leader_length,
        "line_width": d.line_width,
        "arrow_length": d.arrow_length,
        "arrows_inward": d.arrows_inward,
        "extension_offset": d.extension_offset,
        "extension_height": d.extension_height,
        "keep_text_aligned": d.keep_text_aligned,
        "text_position_mode": d.text_position_mode,
        "text_frame": d.text_frame,
        "format": format,
        "graphics": graphics,
        "lines": lines,
        "text": text,
    }))
}
