//! What a part is: its kind, its value, its manufacturer part number, and its footprint name,
//! where a field of the vendored `source_component` or `cad_component` definitions means the
//! same.
use dutchman_board_core::{Note, Stage};
use dutchman_board_model::{Component, Footprint};
use serde_json::{json, Map, Value};

/// The component property that names the kind of part, such as `simple_resistor`.
const KIND: &str = "source_kind";
/// The field of a `source_component` for a manufacturer part number.
const PART_NUMBER: &str = "manufacturer_part_number";
/// The component properties whose names state a manufacturer part number as such, the first
/// that holds text winning: the field's own name, and the names CAD libraries give it.
const PART_NUMBER_NAMES: [&str; 3] = [PART_NUMBER, "MANUFACTURER_PART_NUMBER", "MPN"];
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

/// Henries, such as `10uH`. Without the H, we do not know what the number counts.
const INDUCTANCE: Quantity = Quantity {
    ftype: "simple_inductor",
    field: "inductance",
    display: "display_inductance",
    units: &["H"],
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

/// Writes what the part states into its `source_component`: the value text of every part in
/// `display_value`, a stated manufacturer part number, and the typed part its kind and value
/// make. Returns the properties it wrote.
pub(super) fn describe(component: &Component, element: &mut Value) -> Vec<&'static str> {
    let mut written = Vec::new();
    let Some(fields) = element.as_object_mut() else {
        return written;
    };
    if let Some(text) = component.value.as_deref() {
        fields.insert("display_value".into(), json!(text));
    }
    let stated = PART_NUMBER_NAMES.into_iter().find_map(|name| {
        let number = component.properties.get(name)?;
        (!number.is_empty()).then_some((name, number))
    });
    if let Some((name, number)) = stated {
        fields.insert(PART_NUMBER.into(), json!(number));
        written.push(name);
    }
    if typed(component, fields) {
        written.push(KIND);
    }
    written.extend(control(component, fields));
    written
}

/// The property that says which kind of control a part is, when the board data of a conversion's
/// source lists it as one.
const CONTROL: &str = "board_data_kind";

/// Makes a `source_component` a push button or a switch, when a property of the part says so
/// (`source_simple_push_button.ts` and `source_simple_switch.ts` add no other field). Returns the
/// property it wrote.
fn control(component: &Component, fields: &mut Map<String, Value>) -> Option<&'static str> {
    [CONTROL, KIND].into_iter().find(|name| {
        let kind = component.properties.get(*name);
        kind.filter(|k| matches!(k.as_str(), "simple_push_button" | "simple_switch"))
            .map(|kind| fields.insert("ftype".into(), json!(kind)))
            .is_some()
    })
}

/// Makes a `source_component` a resistor, a capacitor, or an inductor when the part states that
/// kind and its value is a complete quantity of it. We never guess the kind from the designator. Returns
/// whether it did.
fn typed(component: &Component, fields: &mut Map<String, Value>) -> bool {
    let Some(kind) = component.properties.get(KIND) else {
        return false;
    };
    let Some(quantity) = [RESISTANCE, CAPACITANCE, INDUCTANCE]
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
    // A capacitor or an inductor of nothing is none; a resistor of 0 ohms is a jumper.
    if n == 0.0 && quantity.needs_unit {
        return false;
    }
    fields.insert("ftype".into(), json!(quantity.ftype));
    fields.insert(quantity.field.into(), json!(n));
    fields.insert(quantity.display.into(), json!(text));
    true
}

/// Writes the footprint name the document states, as it is, into
/// `metadata.kicad_footprint.footprintName` of the part's `pcb_component`, and nothing else
/// there. Returns false for a stated name that it did not write.
pub(super) fn footprint_name(footprint: Option<&Footprint>, element: &mut Value) -> bool {
    let name = footprint.and_then(|f| f.name.as_deref());
    let Some(name) = name.filter(|n| !n.is_empty()) else {
        return true;
    };
    if name.len() > NAME_BYTES {
        return false;
    }
    let Some(fields) = element.as_object_mut() else {
        return false;
    };
    let metadata = json!({"kicad_footprint": {"footprintName": name}});
    fields.insert("metadata".into(), metadata);
    true
}

/// The note for a footprint name that is not written.
pub(super) fn name_left_out(path: &str) -> Note {
    let message = "The footprint name is not written: we write a name of at most 256 bytes";
    Note::new("target.feature_dropped", Stage::Encode, message).with_path(path)
}

/// The `cad_component` that names the part's footprint in `footprinter_string`. tscircuit
/// generates the body from that name, so a library name of another program does not go there: we
/// write it only for a part that names its tscircuit kind. `surface` is the board's thickness.
/// Our test board shows how a part on the bottom is turned only at a rotation of 0.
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
        "anchor_alignment": "center_of_component_on_board_surface",
        "model_origin_alignment": "center_of_component_on_board_surface",
    }))
}
