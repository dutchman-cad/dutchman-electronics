//! Blind, buried, and micro vias, from the drill layer fields of the vendored `pcb_via.ts`.
use super::{areas::Copper, extras, layer, loss, mask, serialized};
use dutchman_board_core::Note;
use dutchman_board_model::*;
use serde_json::{json, Value};

/// The element of a via whose span stops short of an outer layer. `None` when the source does
/// not state such a span, or when two of its statements disagree.
fn element(copper: &Copper, via: &Via, joined: &[&str], path: &str) -> Option<Value> {
    let span = via.span.as_ref()?;
    let (layers, whole) = copper.between(&span.start, &span.end)?;
    let (_, from) = *layers.first()?;
    let (_, to) = *layers.last()?;
    let outer = from == "top" || to == "bottom";
    let agrees = match via.via_type {
        ViaType::Through => false,
        ViaType::Blind => outer,
        ViaType::Buried => !outer,
        ViaType::Micro | ViaType::Unknown => true,
    };
    if whole || !agrees {
        return None;
    }
    let [drill] = via.drills.as_slice() else {
        return None;
    };
    let DrillProfile::Round { diameter: hole } = drill.profile else {
        return None;
    };
    let same_span = matches!(&drill.span, DrillSpan::Layers { start, end }
        if *start == span.start && *end == span.end);
    if !same_span
        || drill.plating != Plating::Plated
        || drill.backdrill.is_some()
        || drill.offset != Point::default()
    {
        return None;
    }
    // One round shape on every layer that has copper, and no copper outside the span.
    let mut size: Option<f64> = None;
    for (id, shape) in &via.padstack.layers {
        // Copper on a layer that the target cannot name is left out, so it decides nothing.
        if !copper.in_stack(id) || copper.is_beyond(id) || *shape == LayerShape::NoCopper {
            continue;
        }
        let LayerShape::Shape {
            shape: Shape::Circle { diameter },
            offset,
            ..
        } = shape
        else {
            return None;
        };
        if *offset != Point::default()
            || !layers.iter().any(|(l, _)| l == id)
            || size.is_some_and(|s| s != *diameter)
        {
            return None;
        }
        size = Some(*diameter);
    }
    // Without a ring on any layer, the copper of the via ends at its hole.
    let bare = |(id, _): &(&str, &str)| via.padstack.layers.get(*id) == Some(&LayerShape::NoCopper);
    let size = size.or_else(|| layers.iter().all(bare).then_some(hole))?;
    let on: Vec<&str> = layers
        .iter()
        .filter(|(id, name)| {
            matches!(via.padstack.layers.get(*id), Some(LayerShape::Shape { .. }))
                || joined.contains(name)
        })
        .map(|(_, name)| *name)
        .collect();
    // The older pair of layer fields is deprecated, but it is what our tscircuit exports hold.
    Some(json!({
        "type": "pcb_via",
        "pcb_via_id": path,
        "x": via.position.x,
        "y": via.position.y,
        "outer_diameter": size,
        "hole_diameter": hole,
        "topmost_drill_layer": from,
        "bottommost_drill_layer": to,
        "from_layer": from,
        "to_layer": to,
        "layers": on,
        "through_hole": false,
    }))
}

/// Writes a via with a partial span, and notes what the element cannot hold. Returns false, and
/// writes nothing, for any other via.
pub(super) fn via(
    copper: &Copper,
    (via, joined): (&Via, &[&str]),
    path: &str,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
) -> bool {
    let Some(mut element) = element(copper, via, joined, path) else {
        return false;
    };
    // `element` takes only one centered circle, on layers inside the span, all of which it lists.
    for (id, shape) in &via.padstack.layers {
        if !copper.in_stack(id) && *shape != LayerShape::NoCopper {
            loss(notes, &object_path(path, "padstack/layers", id));
        }
    }
    details(copper, via, &mut element, path, notes);
    out.push(element);
    true
}

/// Completes the element of a via, and notes what it cannot hold.
pub(super) fn details(
    copper: &Copper,
    via: &Via,
    element: &mut Value,
    path: &str,
    notes: &mut Vec<Note>,
) {
    mask::via(copper.board, &via.padstack, element, path, notes);
    if matches!(via.net, NetRef::Unknown) {
        loss(notes, &format!("{path}/net"));
    }
    // The element says how far the drill goes, not how it is made.
    if via.via_type == ViaType::Micro {
        loss(notes, &format!("{path}/via_type"));
    }
    // A through via goes from the top to the bottom, whatever a stated span says.
    let ends = |s: &LayerSpan| [&s.start, &s.end].map(|id| layer(copper.board, id));
    if via.via_type == ViaType::Through
        && via.span.as_ref().is_some_and(|s| {
            !matches!(
                ends(s),
                [Some("top"), Some("bottom")] | [Some("bottom"), Some("top")]
            )
        })
    {
        loss(notes, &format!("{path}/span"));
    }
    let mut held = vec![
        "net",
        "position",
        "via_type",
        "padstack",
        "drills",
        "span",
        "protection",
    ];
    // The board element says that every via is plugged. No element says that one via is, or that it
    // is filled, capped, or covered, or that it is not: each of these gets a note of its own.
    let mut protection = Vec::new();
    if copper.plugged {
        protection.push("plugged");
        if via.fill == Some(ViaFill::Plugged) {
            held.push("fill");
        }
    }
    extras(&serialized(via), &held, path, notes);
    extras(
        &serialized(&via.protection),
        &protection,
        &format!("{path}/protection"),
        notes,
    );
    extras(
        &serialized(&via.padstack),
        &["layers", "margins", "tenting"],
        &format!("{path}/padstack"),
        notes,
    );
    for (i, drill) in via.drills.iter().enumerate() {
        extras(
            &serialized(drill),
            &["id", "profile", "offset", "plating", "span"],
            &format!("{path}/drills/{i}"),
            notes,
        );
    }
}
