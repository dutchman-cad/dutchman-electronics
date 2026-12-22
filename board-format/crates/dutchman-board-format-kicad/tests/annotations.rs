//! Text and graphics: exact forms, the right layer, and a note for every loss. The board is
//! `copper-areas.json` without its copper; each test writes down the drawings it adds.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_kicad::{encode, Encoded};
use dutchman_board_model::Document;
use serde_json::{json, Value};

/// The example board with one layer of each kind and no copper.
fn board() -> Value {
    let mut value: Value =
        serde_json::from_str(include_str!("../../../examples/valid/copper-areas.json")).unwrap();
    let board = &mut value["boards"]["b1"];
    for key in ["zones", "copper_regions", "keepouts"] {
        board[key] = json!({});
    }
    for (id, kind, side) in [
        ("silk", "silkscreen", "top"),
        ("silk_b", "silkscreen", "bottom"),
        ("fab", "fabrication", "top"),
        ("fab_b", "fabrication", "bottom"),
        ("yard", "courtyard", "top"),
        ("yard_b", "courtyard", "bottom"),
        ("mask", "solder_mask", "top"),
        ("mask_b", "solder_mask", "bottom"),
        ("paste", "paste", "top"),
        ("paste_b", "paste", "bottom"),
        ("mech", "mechanical", "none"),
        ("mech_unused", "mechanical", "none"),
        ("odd", "unclassified", "none"),
        ("edge", "outline", "none"),
        ("silk_none", "silkscreen", "none"),
    ] {
        board["layers"][id] = json!({"kind": kind, "side": side});
    }
    value
}

/// The board with one component, R1, that uses one footprint with these drawings.
fn part(side: &str, graphics: Value, texts: Value) -> Value {
    let mut value = board();
    let board = &mut value["boards"]["b1"];
    board["footprints"] = json!({"f": {"pads": {}, "graphics": graphics, "texts": texts}});
    board["components"] = json!({"r": {"footprint": "f", "designator": "R1",
        "body_mode": "unknown",
        "placement": {"position": {"x": 20, "y": 10}, "rotation": 30, "side": side}}});
    value
}

fn write(value: &Value) -> (String, Encoded) {
    let doc: Document = serde_json::from_value(value.clone()).unwrap();
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    let again = encode(&doc, &Budget::default(), false).unwrap();
    assert_eq!(encoded.bytes, again.bytes);
    (String::from_utf8(encoded.bytes.clone()).unwrap(), encoded)
}

fn noted(encoded: &Encoded, code: &str, path: &str) -> bool {
    let path = format!("/boards/b1/{path}");
    encoded
        .notes
        .iter()
        .any(|n| n.code == code && n.field_paths.contains(&path))
}

fn dropped(encoded: &Encoded, path: &str) -> bool {
    noted(encoded, "target.feature_dropped", path)
}

fn flattened(encoded: &Encoded, path: &str) -> bool {
    noted(encoded, "target.intent_flattened", path)
}

/// Whether any note is at this path or below it.
fn any_note(encoded: &Encoded, path: &str) -> bool {
    let path = format!("/boards/b1/{path}");
    encoded
        .notes
        .iter()
        .flat_map(|n| &n.field_paths)
        .any(|p| *p == path || p.starts_with(&format!("{path}/")))
}

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
}

fn contour(corners: &[[f64; 2]]) -> Value {
    let next = corners.iter().cycle().skip(1);
    corners
        .iter()
        .zip(next)
        .map(|(a, b)| line(*a, *b))
        .collect()
}

fn path(layer: &str, width: f64, curves: Value) -> Value {
    json!({"layer": layer, "stroke": {"width": width},
        "geometry": {"type": "path", "path": curves}})
}

fn text(layer: &str) -> Value {
    json!({"text": "AB", "layer": layer, "anchor": "center", "position": {"x": 5, "y": 6},
        "size": 1.5, "pen_width": 0.2})
}

#[test]
fn board_graphics_use_the_forms_of_our_boards() {
    let mut value = board();
    value["boards"]["b1"]["graphics"] = json!({
        "a_line": path("silk", 0.15, json!([line([5.0, 5.0], [15.0, 5.0])])),
        "b_circle": path("silk_b", 0.2, json!([
            {"curve": {"type": "circle", "center": {"x": 35, "y": 8}, "radius": 2}}])),
        "c_major": path("silk", 0.3, json!([{"curve": {"type": "arc",
            "center": {"x": 20, "y": 10}, "radius": 2, "start_angle": 0, "sweep": 270}}])),
        "d_area": {"layer": "mask", "filled": true, "geometry": {"type": "area", "region":
            {"outer": contour(&[[5.0, 5.0], [15.0, 5.0], [10.0, 12.0]])}}},
        "e_disc": {"layer": "silk", "filled": true, "stroke": {"width": 0.25},
            "geometry": {"type": "area", "region": {"outer": [
                {"curve": {"type": "circle", "center": {"x": 40, "y": 20}, "radius": 3}}]}}},
    });
    let (text, encoded) = write(&value);
    for want in [
        "(gr_line (start 5 -5) (end 15 -5) (stroke (width 0.15) (type default)) (layer \"F.SilkS\"))",
        "(gr_circle (center 35 -8) (end 37 -8) (stroke (width 0.2) (type default)) (fill no) (layer \"B.SilkS\"))",
        "(gr_poly (pts (xy 5 -5) (xy 15 -5) (xy 10 -12)) (stroke (width 0) (type default)) (fill yes) (layer \"F.Mask\"))",
        "(gr_circle (center 40 -20) (end 43 -20) (stroke (width 0.25) (type default)) (fill yes) (layer \"F.SilkS\"))",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    // 270 degrees become two arcs of 135 degrees.
    assert_eq!(text.matches("(gr_arc ").count(), 2);
    assert!(!any_note(&encoded, "graphics"));
}

#[test]
fn each_kind_and_side_has_its_layer_and_the_table_lists_it() {
    for (layer, name, entry) in [
        ("silk", "F.SilkS", "(5 \"F.SilkS\" user \"F.Silkscreen\")"),
        ("silk_b", "B.SilkS", "(7 \"B.SilkS\" user \"B.Silkscreen\")"),
        ("fab", "F.Fab", "(35 \"F.Fab\" user)"),
        ("fab_b", "B.Fab", "(33 \"B.Fab\" user)"),
        ("yard", "F.CrtYd", "(31 \"F.CrtYd\" user \"F.Courtyard\")"),
        ("yard_b", "B.CrtYd", "(29 \"B.CrtYd\" user \"B.Courtyard\")"),
        ("mask", "F.Mask", "(1 \"F.Mask\" user)"),
        ("mask_b", "B.Mask", "(3 \"B.Mask\" user)"),
        ("paste", "F.Paste", "(13 \"F.Paste\" user)"),
        ("paste_b", "B.Paste", "(15 \"B.Paste\" user)"),
        ("mech", "User.1", "(39 \"User.1\" user)"),
    ] {
        // Once with the layer table of the stack, and once with the smallest one.
        for stack in [true, false] {
            let mut value = board();
            let b = &mut value["boards"]["b1"];
            b["graphics"] = json!({"g": path(layer, 0.1, json!([line([1.0, 1.0], [2.0, 1.0])]))});
            b["texts"] = json!({"t": text(layer)});
            if !stack {
                b.as_object_mut().unwrap().remove("stackup");
            }
            let (text, encoded) = write(&value);
            assert_eq!(text.matches(entry).count(), 1, "{layer}\n{text}");
            assert_eq!(text.matches(&format!("(layer \"{name}\")")).count(), 2);
            assert!(!any_note(&encoded, "graphics") && !any_note(&encoded, "texts"));
        }
    }
    // A layer that nothing is drawn on is not listed.
    let (text, _) = write(&board());
    assert!(!text.contains("SilkS") && !text.contains("User."));
}

#[test]
fn a_layer_without_a_counterpart_is_left_out_with_a_note() {
    for layer in ["odd", "edge", "silk_none"] {
        let mut value = board();
        let b = &mut value["boards"]["b1"];
        b["graphics"] = json!({"g": path(layer, 0.1, json!([line([1.0, 1.0], [2.0, 1.0])]))});
        b["texts"] = json!({"t": text(layer)});
        let (text, encoded) = write(&value);
        assert!(!text.contains("(gr_text") && !text.contains("(start 1 -1)"));
        assert!(dropped(&encoded, "graphics/g") && dropped(&encoded, "texts/t"));
    }
    // Our boards show four user layers, so a fifth mechanical layer has none.
    let mut value = board();
    for i in 1..=5 {
        let id = format!("m{i}");
        let b = &mut value["boards"]["b1"];
        b["layers"][&id] = json!({"kind": "mechanical", "side": "none"});
        b["texts"][&id] = text(&id);
    }
    let (text, encoded) = write(&value);
    assert!(text.contains("(layer \"User.4\")"));
    assert!(!dropped(&encoded, "texts/m4") && dropped(&encoded, "texts/m5"));
}

#[test]
fn graphics_outside_the_envelope_have_notes() {
    let ring = json!({"outer": contour(&[[1.0, 1.0], [9.0, 1.0], [9.0, 9.0], [1.0, 9.0]]),
        "holes": [contour(&[[3.0, 3.0], [3.0, 6.0], [6.0, 6.0], [6.0, 3.0]])]});
    let mut value = board();
    value["boards"]["b1"]["graphics"] = json!({
        "ellipse": path("silk", 0.1, json!([{"curve": {"type": "ellipse",
            "center": {"x": 9, "y": 9}, "rx": 3, "ry": 1}}])),
        "no_width": {"layer": "silk", "geometry":
            {"type": "path", "path": [line([1.0, 1.0], [2.0, 1.0])]}},
        "dashed": {"layer": "silk", "name": "d", "stroke": {"width": 0.1, "style": "dashed"},
            "geometry": {"type": "path", "path": [line([3.0, 1.0], [4.0, 1.0])]}},
        "ring": {"layer": "silk", "filled": true, "stroke": {"width": 0.1},
            "geometry": {"type": "area", "region": ring}},
        "maybe": {"layer": "silk", "stroke": {"width": 0.1},
            "geometry": {"type": "area", "region": ring}},
    });
    let (text, encoded) = write(&value);
    for id in ["ellipse", "no_width"] {
        assert!(dropped(&encoded, &format!("graphics/{id}")), "{id}");
    }
    for path in ["dashed/stroke/style", "dashed/name", "maybe/filled"] {
        assert!(dropped(&encoded, &format!("graphics/{path}")), "{path}");
    }
    assert!(!dropped(&encoded, "graphics/dashed"));
    assert!(flattened(&encoded, "graphics/ring/geometry/region/holes"));
    // One fill without a stroke, and the eight edges of both contours, twice.
    assert_eq!(text.matches("(gr_poly ").count(), 1);
    assert!(text.contains("(stroke (width 0) (type default)) (fill yes)"));
    let silk_lines = text
        .lines()
        .filter(|l| l.starts_with("(gr_line") && l.contains("F.SilkS"));
    assert_eq!(silk_lines.count(), 1 + 8 + 8);
}

#[test]
fn text_uses_the_forms_of_our_boards() {
    let mut value = board();
    let mut plain = text("silk");
    plain["rotation"] = json!(30);
    let mut full = text("silk_b");
    full["text"] = json!("A \"B\"\n12");
    for (key, field) in [
        ("mirror", json!(true)),
        ("bold", json!(true)),
        ("italic", json!(true)),
        ("knockout", json!(true)),
        ("locked", json!(true)),
        ("visible", json!(true)),
        ("anchor", json!("top_left")),
    ] {
        full[key] = field;
    }
    value["boards"]["b1"]["texts"] = json!({"full": full, "plain": plain});
    let (text, encoded) = write(&value);
    assert!(text.contains(
        "(gr_text \"AB\" (at 5 -6 30) (layer \"F.SilkS\") (effects (font (size 1.5 1.5) (thickness 0.2))))"
    ));
    assert!(text.contains(
        "(gr_text \"A \\\"B\\\"\\n12\" (locked yes) (at 5 -6 0) (layer \"B.SilkS\" knockout) \
         (effects (font (size 1.5 1.5) (thickness 0.2) (bold yes) (italic yes)) (justify left top mirror)))"
    ));
    assert!(!any_note(&encoded, "texts"));
}

#[test]
fn text_outside_the_envelope_has_notes() {
    let mut value = board();
    let mut lost = text("silk");
    lost.as_object_mut().unwrap().remove("pen_width");
    lost["font"] = json!({"type": "stroke", "name": "original"});
    lost["line_spacing"] = json!(1.2);
    lost["wrap_width"] = json!(20);
    lost["name"] = json!("title");
    let mut hidden = text("silk");
    hidden["text"] = json!("HIDDEN");
    hidden["visible"] = json!(false);
    let mut variable = text("silk");
    variable["text"] = json!("Rev ${REVISION}");
    variable["expression"] = json!({"expression": "${REVISION}", "scope": "project"});
    let mut special = text("silk");
    special["text"] = json!("Part .Comment");
    special["expression"] =
        json!({"expression": ".Comment", "scope": "component", "resolved": "10k"});
    let mut literal = text("silk");
    literal["text"] = json!("${X}");
    value["boards"]["b1"]["texts"] = json!({"lost": lost, "hidden": hidden,
        "variable": variable, "special": special, "literal": literal});
    let (text, encoded) = write(&value);
    for path in [
        "lost/pen_width",
        "lost/font",
        "lost/line_spacing",
        "lost/wrap_width",
        "lost/name",
        "hidden",
        "variable/expression",
        "literal/text",
    ] {
        assert!(dropped(&encoded, &format!("texts/{path}")), "{path}");
    }
    assert!(flattened(&encoded, "texts/special/expression"));
    assert!(text.contains("\"Rev ${REVISION}\"") && text.contains("\"Part 10k\""));
    assert!(!text.contains("HIDDEN"));
    assert!(text.contains("(font (size 1.5 1.5)))"));
}

#[test]
fn footprint_drawings_are_reflected_onto_the_other_side() {
    let graphics = json!({
        "a_line": path("silk", 0.12, json!([line([1.0, 2.0], [3.0, 2.0])])),
        "b_area": {"layer": "fab", "filled": true, "geometry": {"type": "area", "region":
            {"outer": contour(&[[-2.0, -1.0], [2.0, -1.0], [2.0, 1.0]])}}},
        "c_ellipse": path("silk", 0.1, json!([{"curve": {"type": "ellipse",
            "center": {"x": 0, "y": 0}, "rx": 3, "ry": 1}}])),
    });
    let mut label = text("silk");
    label["anchor"] = json!("middle_left");
    label["position"] = json!({"x": 1, "y": 2});
    let (top, encoded) = write(&part("top", graphics.clone(), json!({"t": label})));
    assert!(top.contains(
        "(fp_line (start 1 -2) (end 3 -2) (stroke (width 0.12) (type default)) (layer \"F.SilkS\"))"
    ));
    // The angle of a footprint text includes the footprint's 30 degrees.
    assert!(top.contains("(fp_text user \"AB\" (at 1 -2 30) (layer \"F.SilkS\")"));
    assert!(top.contains("(justify left)"));
    assert!(!any_note(&encoded, "components/r/texts"));
    assert!(dropped(&encoded, "components/r/graphics/c_ellipse"));

    let (bottom, encoded) = write(&part("bottom", graphics, json!({"t": label})));
    // The contour is walked backward, so it keeps its direction after the reflection.
    assert!(bottom.contains(
        "(fp_line (start 1 2) (end 3 2) (stroke (width 0.12) (type default)) (layer \"B.SilkS\"))"
    ));
    assert!(bottom.contains("(fp_poly (pts (xy -2 -1) (xy 2 1) (xy 2 -1))"));
    assert!(bottom.contains("(layer \"B.Fab\")"));
    // 180 + 30 degrees is not upright, so the text turns to 30 and its anchor changes ends.
    assert!(bottom.contains("(fp_text user \"AB\" (at 1 2 30) (layer \"B.SilkS\")"));
    assert!(bottom.contains("(justify right mirror)"));
    assert!(flattened(&encoded, "components/r/texts/t/rotation"));
}

#[test]
fn the_output_budget_covers_drawings() {
    let mut value = board();
    value["boards"]["b1"]["texts"] = json!({"t": text("silk")});
    value["boards"]["b1"]["texts"]["t"]["text"] = json!("A".repeat(5000));
    let doc: Document = serde_json::from_value(value).unwrap();
    let budget = Budget {
        max_output_bytes: 4000,
        ..Budget::default()
    };
    assert!(encode(&doc, &budget, false).is_err());

    // Many short expressions with a long value are refused before the text is built.
    let mut value = board();
    let mut many = text("silk");
    many["text"] = json!(".".repeat(1000));
    many["expression"] =
        json!({"expression": ".", "scope": "component", "resolved": "A".repeat(1000)});
    value["boards"]["b1"]["texts"] = json!({"t": many});
    let doc: Document = serde_json::from_value(value).unwrap();
    let budget = Budget {
        max_output_bytes: 100_000,
        ..Budget::default()
    };
    assert!(encode(&doc, &budget, false).is_err());
}
