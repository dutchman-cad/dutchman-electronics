//! Deterministic CC0 scaling inputs, based on our existing test boards.
use serde_json::json;
use std::fmt::Write;

pub fn kicad() -> Result<String, std::fmt::Error> {
    let mut s = String::from("(kicad_pcb (version 20241229) (generator stress) (general (thickness 1.6)) (layers (0 \"F.Cu\" signal) (4 \"In1.Cu\" signal) (6 \"In2.Cu\" signal) (8 \"In3.Cu\" signal) (10 \"In4.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (25 \"Edge.Cuts\" user)) (net 0 \"\") (gr_rect (start 0 0) (end 160 100) (stroke (width 0.1) (type default)) (fill no) (layer \"Edge.Cuts\"))\n");
    for i in 0..2000 {
        let (x, y) = (2.0 + f64::from(i % 80) * 1.9, 2.0 + f64::from(i / 80) * 1.5);
        writeln!(s, "(footprint \"stress\" (layer \"F.Cu\") (at {x} {y}) (pad \"1\" smd rect (at 0 0) (size 0.8 0.6) (layers \"F.Cu\" \"F.Mask\")))")?;
    }
    for i in 0..10000 {
        let (x, y) = (
            2.0 + f64::from(i % 100) * 1.5,
            42.0 + f64::from(i / 100) * 0.45,
        );
        if i % 10 == 0 {
            writeln!(s, "(arc (start {x} {y}) (mid {} {}) (end {} {y}) (width 0.12) (layer \"F.Cu\") (net 0))", x + 0.3, y + 0.2, x + 0.6)?;
        } else {
            writeln!(
                s,
                "(segment (start {x} {y}) (end {} {y}) (width 0.12) (layer \"F.Cu\") (net 0))",
                x + 0.6
            )?;
        }
    }
    for i in 0..500 {
        writeln!(
            s,
            "(via (at {} {}) (size 0.7) (drill 0.3) (layers \"F.Cu\" \"B.Cu\") (net 0))",
            2.0 + f64::from(i % 100) * 1.5,
            88.0 + f64::from(i / 100) * 1.5
        )?;
    }
    for i in 0..300 {
        writeln!(s, "(gr_text \"R{i}\" (at {} {}) (layer \"F.SilkS\") (effects (font (size 0.6 0.6) (thickness 0.1))))", 3.0 + f64::from(i % 60) * 2.5, 94.0 + f64::from(i / 60))?;
    }
    // A pre-poured rectangle exercises a large continuous copper face.
    s.push_str("(zone (net 0) (net_name \"\") (layer \"B.Cu\") (hatch edge 0.5) (connect_pads (clearance 0.2)) (min_thickness 0.1) (fill yes (thermal_gap 0.3) (thermal_bridge_width 0.3)) (polygon (pts (xy 1 1) (xy 159 1) (xy 159 99) (xy 1 99))) (filled_polygon (layer \"B.Cu\") (pts (xy 1 1) (xy 159 1) (xy 159 85) (xy 1 85))))\n)");
    Ok(s)
}

pub fn tscircuit() -> Vec<serde_json::Value> {
    let mut rows = vec![
        json!({"type":"pcb_board", "pcb_board_id":"board", "center":{"x":80,"y":50}, "width":160,"height":100,"thickness":1.6,"num_layers":6}),
    ];
    for i in 0..2000 {
        rows.push(json!({"type":"pcb_smtpad","pcb_smtpad_id":format!("p{i}"),"shape":"rect","layer":"top","x":2.0+f64::from(i%80)*1.9,"y":2.0+f64::from(i/80)*1.5,"width":0.8,"height":0.6}));
    }
    for i in 0..10000 {
        let (x, y) = (
            2.0 + f64::from(i % 100) * 1.5,
            42.0 + f64::from(i / 100) * 0.45,
        );
        rows.push(json!({"type":"pcb_trace","pcb_trace_id":format!("t{i}"),"route":[{"route_type":"wire","x":x,"y":y,"width":0.12,"layer":"top"},{"route_type":"wire","x":x+0.6,"y":y,"width":0.12,"layer":"top"}]}));
    }
    for i in 0..500 {
        rows.push(json!({"type":"pcb_via","pcb_via_id":format!("v{i}"),"x":2.0+f64::from(i%100)*1.5,"y":88.0+f64::from(i/100)*1.5,"outer_diameter":0.7,"hole_diameter":0.3,"layers":["top","bottom"]}));
    }
    for i in 0..300 {
        rows.push(json!({"type":"pcb_silkscreen_text","pcb_silkscreen_text_id":format!("s{i}"),"text":format!("R{i}"),"layer":"top","font":"tscircuit2024","font_size":0.6,"anchor_alignment":"center","anchor_position":{"x":3.0+f64::from(i%60)*2.5,"y":94.0+f64::from(i/60)}}));
    }
    let mut gaps = Vec::new();
    for i in 0..500 {
        let (x, y) = (
            2.0 + f64::from(i % 100) * 1.5,
            88.0 + f64::from(i / 100) * 1.5,
        );
        for (dx, dy) in [(-0.55, -0.55), (0.1, -0.55), (-0.55, 0.1), (0.1, 0.1)] {
            gaps.push(json!({"vertices":[{"x":x+dx,"y":y+dy},{"x":x+dx+0.45,"y":y+dy},{"x":x+dx+0.45,"y":y+dy+0.45},{"x":x+dx,"y":y+dy+0.45}]}));
        }
    }
    // Four quadrant gaps leave 0.2 mm cross spokes at each via.
    rows.push(json!({"type":"pcb_copper_pour","pcb_copper_pour_id":"plane","layer":"bottom","shape":"brep","covered_with_solder_mask":true,"brep_shape":{"outer_ring":{"vertices":[{"x":1,"y":1},{"x":159,"y":1},{"x":159,"y":99},{"x":1,"y":99}]},"inner_rings":gaps}}));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use board_model::{CopperItem, InputFormat};
    #[test]
    fn generated_inputs_retain_known_counts() -> Result<(), Box<dyn std::error::Error>> {
        for (is_kicad, outcome) in [
            (true, kicad_pcb::KiCad.read(kicad()?.as_bytes())?),
            (
                false,
                tscircuit_json::CircuitJson.read(&serde_json::to_vec(&tscircuit())?)?,
            ),
        ] {
            let b = outcome.board;
            assert_eq!(b.thickness, Some(1.6));
            assert_eq!(
                b.copper
                    .iter()
                    .filter(|c| matches!(c, CopperItem::Pad { .. }))
                    .count(),
                2000
            );
            assert_eq!(
                b.copper
                    .iter()
                    .filter(|c| matches!(c, CopperItem::Via { .. }))
                    .count(),
                500
            );
            let names = if is_kicad {
                ["F.Cu", "In1.Cu", "In2.Cu", "In3.Cu", "In4.Cu", "B.Cu"]
            } else {
                ["top", "inner1", "inner2", "inner3", "inner4", "bottom"]
            };
            for name in names {
                assert!(b
                    .layers
                    .iter()
                    .any(|l| l.name == name && l.kind == board_model::LayerKind::Copper));
            }
            if is_kicad {
                assert_eq!(b.texts.len(), 300);
                assert_eq!(
                    b.copper
                        .iter()
                        .filter(|c| matches!(c, CopperItem::TrackArc { .. }))
                        .count(),
                    1000
                );
            } else {
                assert!(b
                    .copper
                    .iter()
                    .any(|c| matches!(c, CopperItem::Region { holes, .. } if holes.len() == 2000)));
                // Circuit JSON's labels enter the neutral model as pen lines.
                assert!(!b.graphics.is_empty());
                assert_eq!(
                    tscircuit()
                        .iter()
                        .filter(|r| r["type"] == "pcb_silkscreen_text")
                        .count(),
                    300
                );
            }
            assert_eq!(
                b.copper
                    .iter()
                    .filter(|c| matches!(c, CopperItem::Track { .. } | CopperItem::TrackArc { .. }))
                    .count(),
                10000
            );
        }
        Ok(())
    }
}
