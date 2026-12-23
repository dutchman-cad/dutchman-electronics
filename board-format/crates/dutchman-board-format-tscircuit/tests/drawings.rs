//! Courtyard, fabrication, and mechanical drawings as written, and the counted notes for what is
//! left out. The drawings lie around part `c` of `examples/valid/tscircuit-connectivity.json`,
//! which is at (-12, 0).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note};
use dutchman_board_format_tscircuit::encode;
use serde_json::{json, Map, Value};

fn written(change: impl Fn(&mut Value)) -> (Vec<Value>, Vec<Note>) {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap();
    let board = &mut value["boards"]["b"];
    for (id, kind, side, name) in [
        ("court", "courtyard", "top", "Courtyard"),
        ("fab", "fabrication", "bottom", "Assembly"),
        ("mech", "mechanical", "top", "Mechanical 5"),
        ("loose", "mechanical", "none", "Mechanical 1"),
        ("mask", "solder_mask", "top", "Top Solder"),
    ] {
        board["layers"][id] = json!({"kind":kind,"side":side,"name":name});
    }
    board["graphics"] = json!({});
    board["texts"] = json!({});
    change(board);
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    (
        serde_json::from_slice(&encoded.bytes).unwrap(),
        encoded.notes,
    )
}

fn line(a: (f64, f64), b: (f64, f64)) -> Value {
    json!({"curve":{"type":"line","start":{"x":a.0,"y":a.1},"end":{"x":b.0,"y":b.1}}})
}

fn stroked(layer: &str, a: (f64, f64), b: (f64, f64)) -> Value {
    json!({"layer":layer,"stroke":{"width":0.1},"geometry":{"type":"path","path":[line(a, b)]}})
}

fn area(layer: &str, corners: &[(f64, f64)]) -> Value {
    let outer: Vec<Value> = corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .map(|(a, b)| line(*a, *b))
        .collect();
    json!({"layer":layer,"geometry":{"type":"area","region":{"outer":outer}}})
}

const RECT: [(f64, f64); 4] = [(-14.0, -1.0), (-10.0, -1.0), (-10.0, 1.0), (-14.0, 1.0)];

fn owned(mut object: Value) -> Value {
    object["owner"] = json!({"kind":"component","id":"c"});
    object
}

fn of<'a>(elements: &'a [Value], kind: &str) -> Vec<&'a Value> {
    elements.iter().filter(|e| e["type"] == kind).collect()
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

fn noted(notes: &[Note], path: &str) -> bool {
    notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p == path))
}

#[test]
fn a_courtyard_is_written_for_its_part_only() {
    let (elements, notes) = written(|board| {
        let half = |start: f64| {
            json!({"curve":{"type":"arc","center":{"x":-12,"y":0},"radius":3,
                "start_angle":start,"sweep":180}})
        };
        let mut rect = area("court", &RECT);
        rect["filled"] = json!(false);
        rect["stroke"] = json!({"width":0.05});
        board["graphics"] = json!({
            "circle": owned(json!({"layer":"court","stroke":{"width":0.05},
                "geometry":{"type":"path","path":[half(0.0), half(180.0)]}})),
            "free": stroked("court", (0.0, 0.0), (1.0, 0.0)),
            "line": owned(stroked("court", (-13.0, 2.0), (-11.0, 2.0))),
            "rect": owned(rect),
        });
    });
    let [circle] = of(&elements, "pcb_courtyard_circle")[..] else {
        panic!("one circle");
    };
    near(&circle["center"]["x"], -12.0);
    near(&circle["radius"], 3.0);
    let [rect] = of(&elements, "pcb_courtyard_rect")[..] else {
        panic!("one rectangle");
    };
    near(&rect["center"]["x"], -12.0);
    near(&rect["width"], 4.0);
    near(&rect["height"], 2.0);
    let [edge] = of(&elements, "pcb_courtyard_outline")[..] else {
        panic!("one outline");
    };
    near(&edge["outline"][0]["x"], -13.0);
    near(&edge["outline"][1]["y"], 2.0);
    for element in [circle, rect, edge] {
        assert_eq!(element["pcb_component_id"], "b/c");
        assert_eq!(element["layer"], "top");
    }
    assert!(noted(&notes, "/boards/b/graphics/free"));
    let pens = notes.iter().find(|n| n.message.contains("pen width"));
    assert_eq!(pens.unwrap().count, 3);
}

#[test]
fn fabrication_and_mechanical_drawings_keep_their_places() {
    let (elements, notes) = written(|board| {
        let mut rect = area("fab", &RECT);
        rect["filled"] = json!(true);
        let mut dashed = stroked("mech", (1.0, 2.0), (4.0, 2.0));
        dashed["stroke"]["style"] = json!("dashed");
        let mut triangle = area("mech", &[(0.0, 0.0), (2.0, 0.0), (0.0, 2.0)]);
        triangle["filled"] = json!(true);
        board["graphics"] = json!({
            "dashed": dashed,
            "line": stroked("fab", (5.0, 6.0), (7.0, 6.0)),
            "rect": owned(rect),
            "triangle": triangle,
        });
    });
    let [rect] = of(&elements, "pcb_fabrication_note_rect")[..] else {
        panic!("one rectangle");
    };
    assert_eq!(rect["layer"], "bottom");
    assert_eq!(rect["is_filled"], true);
    assert_eq!(rect["has_stroke"], false);
    near(&rect["width"], 4.0);
    let [path] = of(&elements, "pcb_fabrication_note_path")[..] else {
        panic!("one path");
    };
    assert!(path.get("pcb_component_id").is_none());
    near(&path["route"][0]["x"], 5.0);
    near(&path["route"][1]["x"], 7.0);
    near(&path["stroke_width"], 0.1);
    let [dashed] = of(&elements, "pcb_note_line")[..] else {
        panic!("one line");
    };
    assert_eq!(dashed["name"], "Mechanical 5");
    assert_eq!(dashed["is_dashed"], true);
    near(&dashed["x2"], 4.0);
    assert!(!noted(&notes, "/boards/b/graphics/dashed/stroke/style"));
    assert!(noted(&notes, "/boards/b/graphics/triangle"));
}

#[test]
fn what_is_left_out_is_counted_once_for_each_layer_and_reason() {
    let (elements, notes) = written(|board| {
        let mut graphics: Map<String, Value> = (0..12)
            .map(|i| {
                let y = f64::from(i);
                (format!("l{i:02}"), stroked("loose", (0.0, y), (1.0, y)))
            })
            .collect();
        for id in ["m0", "m1"] {
            let mut opening = area("mask", &RECT);
            opening["filled"] = json!(true);
            graphics.insert(id.into(), opening);
        }
        board["graphics"] = Value::Object(graphics);
        // A text of the same layer and reason has its own count.
        board["texts"] = json!({"t":{"layer":"loose","text":"A","position":{"x":0,"y":0},"size":1,"anchor":"center"}});
    });
    assert!(of(&elements, "pcb_note_line").is_empty());
    let text = notes
        .iter()
        .find(|n| n.message.contains("Mechanical 1") && n.message.contains("1 text(s)"));
    assert_eq!(text.unwrap().field_paths, ["/boards/b/texts/t"]);
    for (name, count, listed) in [("Mechanical 1", 12, 10), ("Top Solder", 2, 2)] {
        let ours: Vec<&Note> = notes
            .iter()
            .filter(|n| n.message.contains(name) && n.message.contains("drawing(s)"))
            .collect();
        let [note] = ours[..] else {
            panic!("one note for {name}: {ours:?}");
        };
        assert_eq!(note.count, count);
        assert_eq!(note.field_paths.len(), listed);
    }
}

#[test]
fn texts_on_documentation_layers_are_note_texts() {
    let (elements, notes) = written(|board| {
        let text = |layer: &str, anchor: &str, turn: f64| {
            json!({"layer":layer,"text":layer,"position":{"x":3,"y":4},"size":1.5,
                "rotation":turn,"anchor":anchor})
        };
        board["texts"] = json!({
            "fab": owned(text("fab", "center", 90.0)),
            "high": text("fab", "top_center", 0.0),
            "mech": text("mech", "top_left", 90.0),
        });
    });
    let [fab] = of(&elements, "pcb_fabrication_note_text")[..] else {
        panic!("one fabrication text");
    };
    assert_eq!(fab["pcb_component_id"], "b/c");
    near(&fab["ccw_rotation"], 90.0);
    near(&fab["font_size"], 1.5);
    let [mech] = of(&elements, "pcb_note_text")[..] else {
        panic!("one mechanical text");
    };
    assert_eq!(mech["anchor_alignment"], "top_left");
    assert_eq!(mech["name"], "Mechanical 5");
    near(&mech["anchor_position"]["y"], 4.0);
    assert!(noted(&notes, "/boards/b/texts/high"));
    assert!(noted(&notes, "/boards/b/texts/mech/rotation"));
    assert!(!noted(&notes, "/boards/b/texts/fab/rotation"));
}

#[test]
fn a_wrap_width_note_says_what_is_shown() {
    let (_, notes) = written(|board| {
        board["texts"] = json!({"t":{"layer":"fab","text":"A B","position":{"x":0,"y":0},"size":1,"anchor":"center","wrap_width":1}});
    });
    assert!(notes
        .iter()
        .any(|n| n.message.contains("can reach past its frame")));
}

/// A star with five corners in one stroke, which crosses itself, about (x, 0).
fn star(x: f64) -> Vec<(f64, f64)> {
    let corner = |i: i32| {
        let (sin, cos) = (90.0 + 144.0 * f64::from(i)).to_radians().sin_cos();
        (x + 3.0 * cos, 3.0 * sin)
    };
    (0..5).map(corner).collect()
}

#[test]
fn a_lost_fill_rule_has_a_note() {
    let crossing = |layer: &str, filled: bool| {
        let mut drawing = area(layer, &star(-12.0));
        drawing["geometry"]["region"]["fill_rule"] = json!("even_odd");
        drawing["filled"] = json!(filled);
        drawing["stroke"] = json!({"width":0.1});
        owned(drawing)
    };
    let (elements, notes) = written(|board| {
        board["layers"]["paste"] = json!({"kind":"paste","side":"top"});
        let mut paste = crossing("paste", true);
        paste.as_object_mut().unwrap().remove("stroke");
        board["graphics"] = json!({
            "court": crossing("court", false),
            "edge": crossing("fab", false),
            "fab": crossing("fab", true),
            "mech": crossing("mech", true),
            "paste": paste,
        });
        let edge = area("court", &star(0.0));
        board["boundary"][0]["outer"] = edge["geometry"]["region"]["outer"].clone();
        board["boundary"][0]["holes"] = json!([]);
        board["boundary"][0]["fill_rule"] = json!("even_odd");
    });
    let rule = |id: &str| format!("/boards/b/graphics/{id}/geometry/region/fill_rule");
    for id in ["court", "fab", "mech"] {
        assert!(noted(&notes, &rule(id)), "{id}");
    }
    // Only the edge is drawn, and the file holds all of it.
    assert!(!noted(&notes, &rule("edge")));
    // As a pour is, paste whose area the file cannot say is left out.
    assert!(of(&elements, "pcb_solder_paste").is_empty());
    assert!(noted(&notes, "/boards/b/graphics/paste"));
    let [board] = of(&elements, "pcb_board")[..] else {
        panic!("one board");
    };
    assert_eq!(board["outline"].as_array().unwrap().len(), 5);
    assert!(noted(&notes, "/boards/b/boundary/fill_rule"));
}

#[test]
fn a_dashed_path_with_an_arc_says_that_the_arc_is_solid() {
    let style = "/boards/b/graphics/g/stroke/style";
    let arc = json!({"curve":{"type":"arc","center":{"x":-10,"y":3},"radius":1,
        "start_angle":-90,"sweep":90}});
    for (path, lost) in [
        (vec![line((-12.0, 2.0), (-10.0, 2.0))], false),
        (vec![line((-12.0, 2.0), (-10.0, 2.0)), arc.clone()], true),
        (vec![arc.clone(), line((-9.0, 3.0), (-9.0, 5.0))], true),
    ] {
        let (elements, notes) = written(|board| {
            board["graphics"]["g"] = json!({"layer":"mech",
                "stroke":{"width":0.1,"style":"dashed"},"geometry":{"type":"path","path":path}});
        });
        let [dashed] = of(&elements, "pcb_note_line")[..] else {
            panic!("one line");
        };
        assert_eq!(dashed["is_dashed"], true);
        assert_eq!(of(&elements, "pcb_note_path").len(), usize::from(lost));
        assert_eq!(noted(&notes, style), lost, "{notes:?}");
    }
}

#[test]
fn an_area_that_does_not_say_whether_it_is_filled_has_a_note() {
    let corners = [(-14.0, 3.0), (-10.0, 3.0), (-12.0, 6.0)];
    for layer in ["fab", "mech", "top"] {
        for shape in [&RECT[..], &corners[..]] {
            for filled in [Value::Null, json!(false)] {
                let (_, notes) = written(|board| {
                    let mut drawing = area(layer, shape);
                    drawing["stroke"] = json!({"width":0.1});
                    if !filled.is_null() {
                        drawing["filled"] = filled.clone();
                    }
                    board["graphics"]["g"] = drawing;
                });
                assert_eq!(
                    noted(&notes, "/boards/b/graphics/g/filled"),
                    filled.is_null(),
                    "{layer} {filled}: {notes:?}"
                );
            }
        }
    }
}

#[test]
fn a_text_on_a_negative_plane_is_no_copper() {
    for negative in [false, true] {
        let (elements, notes) = written(|board| {
            if negative {
                board["layers"]["top"]["polarity"] = json!("negative");
            }
            board["texts"]["t"] = json!({"layer":"top","text":"A","position":{"x":0,"y":0},
                "size":1,"anchor":"center"});
        });
        let texts = of(&elements, "pcb_copper_text").len();
        assert_eq!(texts, usize::from(!negative));
        assert_eq!(noted(&notes, "/boards/b/texts/t"), negative, "{notes:?}");
    }
}

#[test]
fn a_hidden_text_is_left_out_with_a_note() {
    for (layer, kind) in [("top", "pcb_copper_text"), ("mech", "pcb_note_text")] {
        for visible in [true, false] {
            let (elements, notes) = written(|board| {
                board["texts"]["t"] = json!({"layer":layer,"text":"A","visible":visible,
                    "position":{"x":0,"y":0},"size":1,"anchor":"center"});
            });
            assert_eq!(of(&elements, kind).len(), usize::from(visible));
            assert_eq!(noted(&notes, "/boards/b/texts/t"), !visible, "{notes:?}");
            assert!(!noted(&notes, "/boards/b/texts/t/visible"), "{notes:?}");
        }
    }
}

#[test]
fn the_name_of_a_layer_with_nothing_written_has_a_note() {
    let name = "/boards/b/layers/mech/name";
    // A line without a width is left out.
    let mut bare = stroked("mech", (0.0, 0.0), (1.0, 0.0));
    bare.as_object_mut().unwrap().remove("stroke");
    for (written_too, lost) in [(false, true), (true, false)] {
        let (_, notes) = written(|board| {
            board["graphics"]["bare"] = bare.clone();
            if written_too {
                board["graphics"]["line"] = stroked("mech", (0.0, 1.0), (1.0, 1.0));
            }
        });
        assert!(noted(&notes, "/boards/b/graphics/bare"));
        assert_eq!(noted(&notes, name), lost, "{notes:?}");
    }
}
