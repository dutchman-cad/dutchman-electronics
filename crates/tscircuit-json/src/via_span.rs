//! How far a via's drill goes, from `topmost_drill_layer` and `bottommost_drill_layer`.
//! Field evidence: the published ISC definition `third_party/circuit-json/src/pcb/pcb_via.ts`.
//! Our exported boards hold only through vias, and those carry neither field.
use super::*;

/// What a note says about vias whose drill layers cannot be used.
pub(super) const UNUSABLE: &str =
    "drill layer pairs of vias that name no span on this board (the vias are read as through)";

/// The first and last layer of a drill that stops short of an outer layer. `Some(None)` is a
/// through via: the fields are absent, or they name both outer layers. `None` means the fields
/// are there and give no span.
pub(super) fn read(
    e: &Value,
    layer_of: &dyn Fn(Option<&str>) -> Option<usize>,
) -> Option<Option<(usize, usize)>> {
    let stated = |key: &str| e.get(key).is_some_and(|v| !v.is_null());
    let (first, last) = ("topmost_drill_layer", "bottommost_drill_layer");
    if !stated(first) && !stated(last) {
        return Some(None);
    }
    let from = layer_of(text(e, first))?;
    let to = layer_of(text(e, last))?;
    // The reader lists copper from the top down.
    if from >= to {
        return None;
    }
    let whole = Some(from) == layer_of(Some("top")) && Some(to) == layer_of(Some("bottom"));
    let through = e.get("through_hole").and_then(Value::as_bool) == Some(true);
    match (whole, through) {
        (true, _) => Some(None),
        (false, false) => Some(Some((from, to))),
        // The element calls the same drill both partial and through.
        (false, true) => None,
    }
}
