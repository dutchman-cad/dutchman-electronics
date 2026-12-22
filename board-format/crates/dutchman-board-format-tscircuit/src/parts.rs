//! What a part is: its kind, its value, and its footprint name, where an element has a field that
//! means the same. Our CC0 board `components.circuit.json` shows each field we write here.
use dutchman_board_model::{Component, Footprint};
use serde_json::{json, Value};

/// The component property that names the kind of part, such as `simple_resistor`.
pub(super) const KIND: &str = "source_kind";
/// A longer text is not a quantity we read.
const QUANTITY_BYTES: usize = 32;
/// A longer footprint name is not written.
const NAME_BYTES: usize = 256;

/// The unit and the prefixes, as powers of ten, of one kind of quantity.
struct Quantity {
    ftype: &'static str,
    field: &'static str,
    display: &'static str,
    units: &'static [&'static str],
    needs_unit: bool,
    prefixes: &'static [(char, i8)],
}
/// Ohms: `10k`, `10kΩ` (with either omega), or `4.7ohm`.
const RESISTANCE: Quantity = Quantity {
    ftype: "simple_resistor",
    field: "resistance",
    display: "display_resistance",
    units: &["\u{3a9}", "\u{2126}", "ohm"],
    needs_unit: false,
    prefixes: &[('m', -3), ('k', 3), ('M', 6), ('G', 9)],
};
/// Farads, such as `100nF`. Without the F, we do not know what the number counts.
const CAPACITANCE: Quantity = Quantity {
    ftype: "simple_capacitor",
    field: "capacitance",
    display: "display_capacitance",
    units: &["F"],
    needs_unit: true,
    prefixes: &[
        ('p', -12),
        ('n', -9),
        ('u', -6),
        ('\u{b5}', -6),
        ('\u{3bc}', -6),
        ('m', -3),
    ],
};

/// The number a whole text states, in the base unit. A text with anything more states none.
fn number(text: &str, quantity: &Quantity) -> Option<f64> {
    if text.len() > QUANTITY_BYTES {
        return None;
    }
    let bare = quantity
        .units
        .iter()
        .find_map(|unit| text.strip_suffix(unit));
    if bare.is_none() && quantity.needs_unit {
        return None;
    }
    let bare = bare.unwrap_or(text);
    let (digits, power) = quantity
        .prefixes
        .iter()
        .find_map(|(prefix, power)| Some((bare.strip_suffix(*prefix)?, *power)))
        .unwrap_or((bare, 0));
    let whole = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    if digits.split('.').count() > 2 || !digits.split('.').all(whole) {
        return None;
    }
    // Reading the power with the digits rounds once, so 100n is the number 1e-7.
    format!("{digits}e{power}")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

/// Makes a `source_component` a resistor or a capacitor when the part states that kind and its
/// value is a complete quantity of it. We never guess the kind from the designator. Returns
/// whether it did, so the kind and the value are written.
pub(super) fn typed(component: &Component, element: &mut Value) -> bool {
    let Some(kind) = component.properties.get(KIND) else {
        return false;
    };
    let Some(quantity) = [RESISTANCE, CAPACITANCE]
        .into_iter()
        .find(|q| q.ftype == kind)
    else {
        return false;
    };
    let Some(text) = component.value.as_deref() else {
        return false;
    };
    let Some(n) = number(text, &quantity) else {
        return false;
    };
    // A capacitor of nothing is no capacitor; a resistor of 0 ohms is a jumper.
    if n == 0.0 && quantity.needs_unit {
        return false;
    }
    let Some(fields) = element.as_object_mut() else {
        return false;
    };
    fields.insert("ftype".into(), json!(quantity.ftype));
    fields.insert(quantity.field.into(), json!(n));
    fields.insert(quantity.display.into(), json!(text));
    true
}

/// The `cad_component` that names the part's footprint in `footprinter_string`. That field holds a
/// name of tscircuit's own footprint language, so we write it only for a part that names its
/// tscircuit kind. `surface` is the board's thickness. Our test board shows how a part on the
/// bottom is turned only at a rotation of 0.
pub(super) fn body(
    component: &Component,
    footprint: Option<&Footprint>,
    owner: &str,
    side: &str,
    surface: Option<f64>,
) -> Option<Value> {
    component.properties.get(KIND)?;
    let name = footprint?.name.as_deref()?;
    if name.trim().is_empty() || name.len() > NAME_BYTES {
        return None;
    }
    let place = &component.placement;
    let half = surface? / 2.0;
    let (z, flip) = match side {
        "top" => (half, 0.0),
        "bottom" if place.rotation == 0.0 => (-half, 180.0),
        _ => return None,
    };
    Some(json!({
        "type": "cad_component",
        "cad_component_id": owner,
        "pcb_component_id": owner,
        "source_component_id": owner,
        "position": {"x": place.position.x, "y": place.position.y, "z": z},
        "rotation": {"x": 0.0, "y": flip, "z": place.rotation},
        "footprinter_string": name,
    }))
}
