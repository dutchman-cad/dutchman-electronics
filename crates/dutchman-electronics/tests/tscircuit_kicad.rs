//! tscircuit boards written as KiCad boards: one small hand-written Circuit JSON for each topic,
//! through the design read and the KiCad writer. The element and field names are those of
//! `third_party/circuit-json`. KiCad's Y axis points down, so a point (x, y) is written
//! (x, -y).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{Board, CopperItem, PadShape};
use dutchman_board_core::Budget;
use kicad_pcb::sexpr::{parse, Node};
use serde_json::{json, Value};
use tscircuit_json::CircuitJson;

/// One board as it was read and written.
struct Written {
    tree: Node,
    /// The written file as our KiCad reader takes it.
    back: Board,
    /// The messages of the reader, the conversion, and the writer.
    notes: Vec<String>,
}

/// A board of 20 mm by 20 mm around the origin with these elements.
fn write(layers: u64, more: Value) -> Written {
    let mut elements = vec![
        json!({"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},
        "width":20,"height":20,"thickness":1.6,"num_layers":layers}),
    ];
    elements.extend(more.as_array().unwrap().iter().cloned());
    let source = CircuitJson
        .read_design(&serde_json::to_vec(&elements).unwrap(), None)
        .unwrap();
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let notes = source
        .notes
        .iter()
        .map(|n| n.message.clone())
        .chain(doc.notes.iter().map(|n| n.message.clone()))
        .chain(written.notes.iter().map(|n| n.message.clone()))
        .collect();
    Written {
        tree: parse(std::str::from_utf8(&written.bytes).unwrap()).unwrap(),
        back: kicad_pcb::read_with(&written.bytes, &Default::default())
            .unwrap()
            .board,
        notes,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

impl Written {
    fn noted(&self, part: &str) -> bool {
        self.notes.iter().any(|n| n.contains(part))
    }

    /// The drawings of this kind (`line`, `poly`, ...) on a layer, on the board or in a
    /// footprint.
    fn drawings(&self, kind: &'static str, layer: &str) -> Vec<&Node> {
        let on = |n: &&Node| n.child("layer").and_then(|l| l.str_at(0)) == Some(layer);
        let (board, footprint) = match kind {
            "line" => ("gr_line", "fp_line"),
            "arc" => ("gr_arc", "fp_arc"),
            "circle" => ("gr_circle", "fp_circle"),
            "poly" => ("gr_poly", "fp_poly"),
            _ => panic!("{kind}"),
        };
        self.tree
            .children(board)
            .filter(on)
            .chain(
                self.tree
                    .children("footprint")
                    .flat_map(|f| f.children(footprint))
                    .filter(on),
            )
            .collect()
    }

    fn pads(&self) -> Vec<&Node> {
        self.tree
            .children("footprint")
            .flat_map(|f| f.children("pad"))
            .collect()
    }

    fn layer(&self, index: usize) -> &str {
        &self.back.layers[index].name
    }

    /// Every track: its layer, ends, width, and net.
    fn tracks(&self) -> Vec<(&str, [f64; 4], f64, Option<&str>)> {
        self.back
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Track {
                    layer,
                    from,
                    to,
                    width,
                    net,
                } => Some((
                    self.layer(*layer),
                    [from.x, from.y, to.x, to.y],
                    *width,
                    net.as_deref(),
                )),
                _ => None,
            })
            .collect()
    }
}

fn has_track(written: &Written, layer: &str, ends: [f64; 4]) -> bool {
    written.tracks().iter().any(|(on, at, _, _)| {
        *on == layer
            && (at.iter().zip(ends).all(|(a, b)| near(*a, b))
                || near(at[0], ends[2])
                    && near(at[1], ends[3])
                    && near(at[2], ends[0])
                    && near(at[3], ends[1]))
    })
}

#[test]
fn pad_shapes_layers_and_turns() {
    let written = write(
        2,
        json!([
            {"type":"pcb_smtpad","pcb_smtpad_id":"a","layer":{"name":"bottom"},"shape":"rect","x":1,"y":2,"width":"0.1cm","height":"500um"},
            {"type":"pcb_smtpad","pcb_smtpad_id":"b","layer":"top","shape":"rotated_rect","x":-1,"y":0,"width":2,"height":1,"ccw_rotation":"1.5707963267948966rad"},
            {"type":"pcb_smtpad","pcb_smtpad_id":"c","layer":"top","shape":"pill","x":3,"y":3,"width":2,"height":1,"radius":0.2},
            {"type":"pcb_smtpad","pcb_smtpad_id":"d","layer":"top","shape":"pill","x":-3,"y":3,"width":2,"height":1,"radius":0.5}
        ]),
    );
    let pads: Vec<_> = written
        .back
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad {
                layer,
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                ..
            } => Some((
                written.layer(*layer),
                (at.x, at.y),
                *shape,
                (*size_x, *size_y),
                *rotation_deg,
            )),
            _ => None,
        })
        .collect();
    let at = |x: f64, y: f64| {
        *pads
            .iter()
            .find(|p| near(p.1 .0, x) && near(p.1 .1, y))
            .unwrap()
    };
    let a = at(1.0, 2.0);
    assert_eq!(a.0, "B.Cu");
    assert!(near(a.3 .0, 1.0) && near(a.3 .1, 0.5), "{a:?}");
    let b = at(-1.0, 0.0);
    assert!(near(b.4.rem_euclid(180.0), 90.0), "{b:?}");
    let PadShape::RoundedRectangle { radius_ratio } = at(3.0, 3.0).2 else {
        panic!("{:?}", at(3.0, 3.0))
    };
    assert!(near(radius_ratio, 0.2));
    assert_eq!(at(-3.0, 3.0).2, PadShape::Oval);
}

#[test]
fn holes_slots_and_cutouts() {
    let written = write(
        2,
        json!([
            {"type":"pcb_plated_hole","shape":"circle","x":1,"y":1,"outer_diameter":2,"hole_diameter":1,"layers":["top","bottom"]},
            {"type":"pcb_hole","hole_shape":"circle","x":-4,"y":-4,"hole_diameter":3},
            {"type":"pcb_hole","hole_shape":"pill","x":4,"y":-4,"hole_width":3,"hole_height":1},
            {"type":"pcb_cutout","shape":"rect","center":{"x":0,"y":5},"width":4,"height":2},
            {"type":"pcb_cutout","shape":"path","route":[{"x":0,"y":0},{"x":1,"y":0}],"slot_width":1}
        ]),
    );
    let pads = written.pads();
    assert_eq!(pads.len(), 3);
    let plain: Vec<_> = pads
        .iter()
        .filter(|p| p.str_at(1) == Some("np_thru_hole"))
        .collect();
    assert_eq!(plain.len(), 2);
    let drill = |kind: &str| {
        plain
            .iter()
            .filter_map(|p| p.child("drill"))
            .find(|d| (d.str_at(0) == Some("oval")) == (kind == "oval"))
            .unwrap()
    };
    assert!(near(drill("round").num(0).unwrap(), 3.0));
    let slot = drill("oval");
    let (w, h) = (slot.num(1).unwrap(), slot.num(2).unwrap());
    assert!(near(w.max(h), 3.0) && near(w.min(h), 1.0), "{w} {h}");
    // The outline and the rectangular cutout are the only edges: a hole is drilled.
    assert_eq!(written.back.outline.cutouts.len(), 1);
    assert!(written.noted("path cutout(s) omitted"));
}

#[test]
fn vias_with_layers_and_route_vias() {
    let written = write(
        4,
        json!([
            {"type":"source_net","source_net_id":"n","name":"SIG"},
            {"type":"source_trace","source_trace_id":"t","connected_source_net_ids":["n"]},
            {"type":"pcb_via","x":1,"y":0,"topmost_drill_layer":"top","bottommost_drill_layer":"inner1"},
            {"type":"pcb_trace","source_trace_id":"t","route":[
                {"route_type":"wire","x":-5,"y":0,"width":0.2,"layer":"top"},
                {"route_type":"via","x":-3,"y":0,"from_layer":"top","to_layer":"bottom","outer_diameter":0.8,"hole_diameter":0.4},
                {"route_type":"wire","x":1,"y":0,"width":0.2,"layer":{"name":"bottom"}},
                {"route_type":"through_pad","start":{"x":2,"y":0},"end":{"x":3,"y":0},"width":0.3,"start_layer":"bottom","end_layer":"bottom"},
                {"route_type":"wire","x":5,"y":0,"width":0.2,"layer":"bottom"}
            ]}
        ]),
    );
    assert!(has_track(&written, "F.Cu", [-5.0, 0.0, -3.0, 0.0]));
    assert!(has_track(&written, "B.Cu", [-3.0, 0.0, 1.0, 0.0]));
    assert!(has_track(&written, "B.Cu", [1.0, 0.0, 2.0, 0.0]));
    assert!(has_track(&written, "B.Cu", [2.0, 0.0, 3.0, 0.0]));
    assert!(has_track(&written, "B.Cu", [3.0, 0.0, 5.0, 0.0]));
    assert!(written.tracks().iter().all(|t| t.3 == Some("SIG")));
    let vias: Vec<&Node> = written.tree.children("via").collect();
    assert_eq!(vias.len(), 2);
    let via = |x: f64| {
        *vias
            .iter()
            .find(|v| near(v.child("at").and_then(|a| a.num(0)).unwrap(), x))
            .unwrap()
    };
    let value = |x: f64, key: &str| via(x).child(key).and_then(|c| c.num(0)).unwrap();
    assert!(near(value(-3.0, "size"), 0.8) && near(value(-3.0, "drill"), 0.4));
    // The definitions' own default sizes.
    assert!(near(value(1.0, "size"), 0.6) && near(value(1.0, "drill"), 0.25));
    let span = via(1.0).child("layers").unwrap();
    assert_eq!(
        (span.str_at(0), span.str_at(1)),
        (Some("F.Cu"), Some("In1.Cu"))
    );
}

#[test]
fn net_names_follow_the_joined_source_traces() {
    let port = |n: u32, x: f64| {
        json!([
            {"type":"pcb_port","pcb_port_id":format!("p{n}"),"source_port_id":format!("s{n}"),"x":x,"y":0},
            {"type":"pcb_smtpad","pcb_smtpad_id":format!("pad{n}"),"pcb_port_id":format!("p{n}"),"layer":"top","shape":"rect","x":x,"y":0,"width":1,"height":1}
        ])
    };
    let mut elements = vec![
        json!({"type":"source_net","source_net_id":"g","name":"GND"}),
        // s1 is on GND through one trace and joined to s2 by another.
        json!({"type":"source_trace","source_trace_id":"a","connected_source_port_ids":["s1"],"connected_source_net_ids":["g"]}),
        json!({"type":"source_trace","source_trace_id":"b","connected_source_port_ids":["s1","s2"],"connected_source_net_ids":[]}),
        // s3 and s4 are joined with no named net.
        json!({"type":"source_trace","source_trace_id":"c","connected_source_port_ids":["s3","s4"],"connected_source_net_ids":[],"display_name":"R1.pin1 to R2.pin1"}),
    ];
    for (n, x) in [(1, -6.0), (2, -2.0), (3, 2.0), (4, 6.0)] {
        elements.extend(port(n, x).as_array().unwrap().iter().cloned());
    }
    let written = write(2, Value::Array(elements));
    let mut nets: Vec<_> = written
        .back
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad { at, net, .. } => Some((at.x, net.as_deref())),
            _ => None,
        })
        .collect();
    nets.sort_by(|a, b| a.0.total_cmp(&b.0));
    let nets: Vec<_> = nets.into_iter().map(|n| n.1).collect();
    assert_eq!(
        nets,
        [
            Some("GND"),
            Some("GND"),
            Some("R1.pin1 to R2.pin1"),
            Some("R1.pin1 to R2.pin1")
        ]
    );
}

#[test]
fn a_trace_between_two_nets_leaves_both_their_names() {
    let mut elements = vec![
        json!({"type":"source_net","source_net_id":"g","name":"GND"}),
        json!({"type":"source_net","source_net_id":"a","name":"AGND"}),
        json!({"type":"source_trace","source_trace_id":"t1","connected_source_port_ids":["s1"],"connected_source_net_ids":["g"]}),
        json!({"type":"source_trace","source_trace_id":"t2","connected_source_port_ids":["s2"],"connected_source_net_ids":["a"]}),
        json!({"type":"source_trace","source_trace_id":"tie","connected_source_port_ids":["s3"],"connected_source_net_ids":["g","a"]}),
    ];
    for (n, x) in [(1, -4.0), (2, 0.0), (3, 4.0)] {
        elements.push(json!({"type":"pcb_port","pcb_port_id":format!("p{n}"),"source_port_id":format!("s{n}"),"x":x,"y":0}));
        elements.push(json!({"type":"pcb_smtpad","pcb_smtpad_id":format!("pad{n}"),"pcb_port_id":format!("p{n}"),"layer":"top","shape":"rect","x":x,"y":0,"width":1,"height":1}));
    }
    let written = write(2, Value::Array(elements));
    let net = |x: f64| {
        written.back.copper.iter().find_map(|c| match c {
            CopperItem::Pad { at, net, .. } if near(at.x, x) => Some(net.as_deref()),
            _ => None,
        })
    };
    assert_eq!(net(-4.0), Some(Some("GND")));
    assert_eq!(net(0.0), Some(Some("AGND")));
    // The tie itself is on neither, and a note says so.
    assert_eq!(net(4.0), Some(None));
    assert!(written.noted("net link could not be resolved"));
}

#[test]
fn pours_with_bulges_stay_fixed_copper() {
    let written = write(
        2,
        json!([
            {"type":"source_net","source_net_id":"g","name":"GND"},
            {"type":"pcb_copper_pour","shape":"brep","layer":"top","source_net_id":"g","brep_shape":{
                "outer_ring":{"vertices":[{"x":-5,"y":-5},{"x":5,"y":-5,"bulge":1},{"x":5,"y":5},{"x":-5,"y":5}]},
                "inner_rings":[{"vertices":[{"x":-1,"y":-1},{"x":1,"y":-1},{"x":1,"y":1},{"x":-1,"y":1}]}]
            }}
        ]),
    );
    assert!(written.noted("fixed copper: Circuit JSON gives no fill settings"));
    let region = written.back.copper.iter().find_map(|c| match c {
        CopperItem::Region { net, .. } => Some(net.as_deref()),
        _ => None,
    });
    assert_eq!(region, Some(Some("GND")));
}

#[test]
fn courtyards_and_fabrication_drawings() {
    let written = write(
        2,
        json!([
            {"type":"pcb_courtyard_rect","layer":"top","center":{"x":0,"y":0},"width":4,"height":2},
            {"type":"pcb_courtyard_circle","layer":"bottom","center":{"x":5,"y":5},"radius":1},
            {"type":"pcb_fabrication_note_path","layer":"top","stroke_width":0.15,"route":[{"x":0,"y":1},{"x":2,"y":1},{"x":2,"y":3}]},
            {"type":"pcb_fabrication_note_rect","layer":"bottom","center":{"x":-4,"y":-4},"width":2,"height":1},
            {"type":"pcb_fabrication_note_text","layer":"top","text":"A","anchor_position":{"x":-5,"y":5},"anchor_alignment":"center","font_size":1}
        ]),
    );
    assert_eq!(written.drawings("line", "F.CrtYd").len(), 4);
    assert!(
        !written.drawings("circle", "B.CrtYd").is_empty()
            || !written.drawings("arc", "B.CrtYd").is_empty()
    );
    let fab = written.drawings("line", "F.Fab");
    let ends = |n: &Node| {
        let at = |key: &str, i: usize| n.child(key).and_then(|c| c.num(i)).unwrap();
        [at("start", 0), at("start", 1), at("end", 0), at("end", 1)]
    };
    assert!(fab.iter().any(|l| ends(l)
        .iter()
        .zip([0.0, -1.0, 2.0, -1.0])
        .all(|(a, b)| near(*a, b))));
    // The strokes of the letter, around its anchor.
    let letter = fab
        .iter()
        .map(|l| ends(l))
        .filter(|e| e[0] < -4.0 && e[1] < -4.0)
        .count();
    assert!(letter >= 3, "{letter}");
    assert_eq!(written.drawings("line", "B.Fab").len(), 4);
}

#[test]
fn silkscreen_text_anchor_side_and_turn() {
    let written = write(
        2,
        json!([
            {"type":"pcb_silkscreen_text","layer":"bottom","text":"I","anchor_position":{"x":2,"y":3},"anchor_alignment":"bottom_left","font_size":1,"ccw_rotation":90}
        ]),
    );
    let lines = written.drawings("line", "B.SilkS");
    assert!(!lines.is_empty());
    // A bottom text is mirrored, so from its bottom left anchor it runs towards -x before the
    // quarter turn, which takes -x to -y. Its ink is above and on one side of the anchor.
    for line in lines {
        for key in ["start", "end"] {
            let at = line.child(key).unwrap();
            let (x, y) = (at.num(0).unwrap(), -at.num(1).unwrap());
            assert!(x <= 2.0 + 0.001 && y <= 3.0 + 0.001, "{x} {y}");
        }
    }
}

#[test]
fn solder_paste_and_mask() {
    let pad = |id: &str, x: f64| json!({"type":"pcb_smtpad","pcb_smtpad_id":id,"layer":"top","shape":"rect","x":x,"y":0,"width":1,"height":1});
    let written = write(
        2,
        json!([
            pad("a", -4.0),
            pad("b", 0.0),
            pad("c", 4.0),
            {"type":"pcb_solder_paste","layer":"top","shape":"rect","pcb_smtpad_id":"a","x":-4,"y":0,"width":0.8,"height":0.8},
            {"type":"pcb_solder_paste","layer":"top","shape":"rect","pcb_smtpad_id":"b","x":0.2,"y":0,"width":0.4,"height":0.6}
        ]),
    );
    let pad = |x: f64| {
        written
            .tree
            .children("footprint")
            .flat_map(|f| {
                let origin = f.child("at").and_then(|a| a.num(0)).unwrap();
                f.children("pad").map(move |p| (origin, p))
            })
            .find(|(origin, p)| near(origin + p.child("at").and_then(|a| a.num(0)).unwrap(), x))
            .unwrap()
            .1
    };
    let pastes = |x: f64| {
        pad(x)
            .child("layers")
            .unwrap()
            .args()
            .iter()
            .filter_map(Node::text)
            .any(|l| l == "F.Paste")
    };
    // Pad a's opening is its own, 0.1 smaller on each side. Pad b's opening is off center, so it
    // is drawn, and pad c has none in a file that lists its paste.
    assert!(pastes(-4.0) && !pastes(0.0) && !pastes(4.0));
    let margin = pad(-4.0)
        .child("solder_paste_margin")
        .and_then(|m| m.num(0));
    assert!(near(margin.unwrap(), -0.1), "{margin:?}");
    assert_eq!(written.drawings("poly", "F.Paste").len(), 1);
}

#[test]
fn parts_stackup_and_keepouts() {
    let written = write(
        4,
        json!([
            {"type":"source_component","source_component_id":"s","ftype":"simple_inductor","name":"L1","display_inductance":"10uH"},
            {"type":"pcb_component","pcb_component_id":"c","source_component_id":"s","center":{"x":1,"y":2},"rotation":90,"layer":"bottom","metadata":{"kicad_footprint":{"footprintName":"L_0603"}}},
            {"type":"pcb_smtpad","pcb_smtpad_id":"p","pcb_component_id":"c","layer":"bottom","shape":"rect","x":1,"y":2,"width":1,"height":1},
            {"type":"pcb_keepout","pcb_keepout_id":"k","shape":"rect","center":{"x":0,"y":0},"width":2,"height":2,"layers":["top"],"allow_placements":true}
        ]),
    );
    let part = written
        .tree
        .children("footprint")
        .find(|f| f.str_at(0) == Some("L_0603"))
        .unwrap();
    let at = part.child("at").unwrap();
    assert!(near(at.num(0).unwrap(), 1.0) && near(at.num(1).unwrap(), -2.0));
    assert_eq!(part.child("layer").and_then(|l| l.str_at(0)), Some("B.Cu"));
    let property = |name: &str| {
        part.children("property")
            .find(|p| p.str_at(0) == Some(name))
            .and_then(|p| p.str_at(1))
    };
    assert_eq!(property("Reference"), Some("L1"));
    assert_eq!(property("Value"), Some("10uH"));
    let thickness = written
        .tree
        .child("general")
        .and_then(|g| g.child("thickness"))
        .and_then(|t| t.num(0));
    assert!(near(thickness.unwrap(), 1.6));
    let table: Vec<_> = written
        .tree
        .child("layers")
        .unwrap()
        .args()
        .iter()
        .filter_map(|l| l.str_at(0))
        .collect();
    assert!(
        table.contains(&"In1.Cu") && table.contains(&"In2.Cu"),
        "{table:?}"
    );
    let keepout = written
        .tree
        .children("zone")
        .find_map(|z| z.child("keepout"))
        .unwrap();
    let rule = |key: &str| keepout.child(key).and_then(|c| c.str_at(0));
    assert_eq!(rule("tracks"), Some("not_allowed"));
    assert_eq!(rule("vias"), Some("not_allowed"));
    assert_eq!(rule("copperpour"), Some("not_allowed"));
    assert_eq!(rule("pads"), Some("allowed"));
    assert_eq!(rule("footprints"), Some("allowed"));
}
