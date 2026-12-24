//! Keepouts, from `third_party/circuit-json/src/pcb/pcb_keepout.ts`. A keepout blocks routing
//! and copper unless `warning_only` is true; `allow_traces` lets tracks cross it, and
//! `allow_placements` lets parts and their pads in. Copper pours stay out of it.
use super::*;
use board_model::Keepout;

pub(super) struct Read {
    pub(super) keepout: Keepout,
    /// What the element says that the board model does not hold.
    pub(super) lost: Vec<&'static str>,
}

/// The most layer names one keepout may list.
const MAX_NAMES: usize = 64;

/// A rectangle or circle keepout; `None` for another shape or an unusable field. An `outline`
/// keepout has a stroke width, and the definitions do not say whether it is the area inside or
/// the stroked line.
pub(super) fn read(e: &Value, layer_of: &dyn Fn(Option<&str>) -> Option<usize>) -> Option<Read> {
    let contour = match text(e, "shape")? {
        "rect" => {
            let (w, h) = (length(e, "width")?, length(e, "height")?);
            if w <= 0.0 || h <= 0.0 {
                return None;
            }
            rect(point(e, "center")?, w, h, 0.0, 0.0)
        }
        "circle" => {
            let radius = length(e, "radius").filter(|r| *r > 0.0)?;
            circle(point(e, "center")?, radius)
        }
        _ => return None,
    };
    let names = e.get("layers")?.as_array()?;
    if names.len() > MAX_NAMES {
        return None;
    }
    let mut lost = Vec::new();
    let mut layers = Vec::new();
    for name in names {
        match layer_of(name.as_str()) {
            Some(layer) if !layers.contains(&layer) => layers.push(layer),
            Some(_) => {}
            None => lost.push("keepout layer(s) the board does not have, omitted"),
        }
    }
    if e.get("excluded_pcb_component_ids")
        .and_then(Value::as_array)
        .is_some_and(|list| !list.is_empty())
    {
        lost.push("keepout exception(s) for named parts, omitted");
    }
    if given(e, "description").is_some_and(|v| !v.is_string()) {
        lost.push("keepout description(s) that are not text, omitted");
    }
    let flag = |key: &str| e.get(key).and_then(Value::as_bool) == Some(true);
    let blocks = !flag("warning_only");
    let parts = blocks && !flag("allow_placements");
    Some(Read {
        keepout: Keepout {
            contour,
            holes: Vec::new(),
            layers,
            tracks: Some(blocks && !flag("allow_traces")),
            vias: Some(blocks),
            pads: Some(parts),
            pours: Some(blocks),
            parts: Some(parts),
            owner: None,
            name: text(e, "description")
                .filter(|name| !name.is_empty())
                .map(str::to_owned),
        },
        lost,
    })
}
