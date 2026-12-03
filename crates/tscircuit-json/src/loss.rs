//! Source fields that accompany the geometry but have no neutral-model counterpart.
use std::collections::BTreeMap;

use board_model::{Note, Severity};
use serde_json::Value;

pub(crate) fn notes(elements: &[Value]) -> Vec<Note> {
    let mut counts = BTreeMap::<(bool, String), usize>::new();
    for e in elements {
        let Some(kind) = e.get("type").and_then(Value::as_str) else {
            continue;
        };
        if (kind.starts_with("source_") || kind.starts_with("schematic_"))
            && kind != "source_component"
            && !kind.ends_with("_error")
        {
            let n = counts.entry((false, format!("{kind} element(s) (source or schematic data is not retained in the board model)"))).or_default();
            *n = n.saturating_add(1);
            continue;
        }
        if kind.starts_with("pcb_") || matches!(kind, "source_component" | "cad_component") {
            let message = format!("partially represented {kind} element(s) (only modeled geometry, appearance and placement lookup data are retained)");
            let n = counts.entry((false, message)).or_default();
            *n = n.saturating_add(1);
        }
        let retained: &[&str] = match kind {
            "pcb_board" => &[
                "center",
                "width",
                "height",
                "outline",
                "thickness",
                "num_layers",
                "name",
                "material",
                "copper_weight",
                "solder_mask_color",
                "silkscreen_color",
                "board_color",
                "default_via_tented_on_top",
                "default_via_tented_on_bottom",
            ],
            "pcb_component" => &["center", "rotation", "layer"],
            "pcb_port" | "source_component" | "cad_component" => continue,
            "pcb_hole" | "pcb_plated_hole" | "pcb_via" | "pcb_smtpad" => &[
                "x",
                "y",
                "shape",
                "hole_shape",
                "width",
                "height",
                "radius",
                "outer_diameter",
                "hole_diameter",
                "outer_width",
                "outer_height",
                "hole_width",
                "hole_height",
                "hole_offset_x",
                "hole_offset_y",
                "hole_ccw_rotation",
                "ccw_rotation",
                "rect_ccw_rotation",
                "rect_pad_width",
                "rect_pad_height",
                "rect_border_radius",
                "corner_radius",
                "layers",
                "layer",
                "is_covered_with_solder_mask",
                "soldermask_margin",
                "soldermask_margin_left",
                "soldermask_margin_right",
                "soldermask_margin_top",
                "soldermask_margin_bottom",
                "is_tented",
                "tented_on_top",
                "tented_on_bottom",
            ],
            "pcb_cutout" => &[
                "shape", "center", "width", "height", "radius", "rotation", "points",
            ],
            "pcb_trace" => &["route"],
            "pcb_copper_pour" => &[
                "shape",
                "layer",
                "points",
                "brep_shape",
                "covered_with_solder_mask",
            ],
            "pcb_silkscreen_text" => &[
                "layer",
                "text",
                "font_size",
                "anchor_position",
                "anchor_alignment",
                "ccw_rotation",
                "is_knockout",
            ],
            "pcb_silkscreen_line"
            | "pcb_silkscreen_path"
            | "pcb_silkscreen_rect"
            | "pcb_silkscreen_circle"
            | "pcb_silkscreen_oval"
            | "pcb_silkscreen_pill" => &[
                "layer",
                "x1",
                "y1",
                "x2",
                "y2",
                "center",
                "route",
                "width",
                "height",
                "radius",
                "radius_x",
                "radius_y",
                "ccw_rotation",
                "stroke_width",
                "is_filled",
            ],
            _ => continue, // The dispatch reports whole unrepresented elements.
        };
        if let Some(fields) = e.as_object() {
            for key in fields.keys() {
                if key == "type" || retained.contains(&key.as_str()) {
                    continue;
                }
                let what = if key.ends_with("_id") || key == "subcircuit_id" {
                    "source identifier field(s) (only lookup links are used; identifiers are not retained)".into()
                } else {
                    format!("{kind} field(s) {key} (not retained in the board model)")
                };
                let metadata = key.ends_with("_id")
                    || key.starts_with("min_")
                    || matches!(
                        key.as_str(),
                        "subcircuit_id"
                            | "port_hints"
                            | "connectsTo"
                            | "connection_name"
                            | "pcb_port_ids"
                            | "display_offset_x"
                            | "display_offset_y"
                            | "insertion_direction"
                            | "position_mode"
                            | "is_allowed_to_be_off_board"
                            | "obstructs_within_bounds"
                            | "pin1_location"
                            | "supplier_pin1_location_map"
                    );
                let n = counts.entry((!metadata, what)).or_default();
                *n = n.saturating_add(1);
            }
        }
    }
    counts
        .into_iter()
        .map(|((degraded, what), n)| Note {
            severity: if degraded {
                Severity::Warning
            } else {
                Severity::Info
            },
            message: format!("{n} {what}"),
        })
        .collect()
}
