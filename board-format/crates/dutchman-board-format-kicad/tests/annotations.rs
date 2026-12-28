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

/// KiCad 10.0.9 takes a width below half a nanometer for 0, and draws such a line 0.1 mm wide. A
/// nanometer it keeps. A filled shape without a line keeps the width 0.
#[test]
fn a_line_too_thin_for_kicad_stays_thin() {
    let mut value = board();
    value["boards"]["b1"]["graphics"] = json!({
        "thin": path("silk", 0.0000001, json!([line([5.0, 5.0], [15.0, 5.0])])),
        "open": {"layer": "silk", "filled": false, "stroke": {"width": 0.0000004},
            "geometry": {"type": "area", "region": {"outer": [
                {"curve": {"type": "circle", "center": {"x": 40, "y": 20}, "radius": 3}}]}}},
        "area": {"layer": "mask", "filled": true, "geometry": {"type": "area", "region":
            {"outer": contour(&[[5.0, 5.0], [15.0, 5.0], [10.0, 12.0]])}}},
    });
    let (text, _) = write(&value);
    for want in [
        "(gr_line (start 5 -5) (end 15 -5) (stroke (width 0.000001) (type default)) (layer \"F.SilkS\"))",
        "(gr_circle (center 40 -20) (end 43 -20) (stroke (width 0.000001) (type default)) (fill no) (layer \"F.SilkS\"))",
    ] {
        assert!(text.contains(want), "{want}\n{text}");
    }
    // Only a filled shape is written with a width of 0.
    for line in text.lines().filter(|l| l.contains("(stroke (width 0) ")) {
        assert!(line.contains("(fill yes)"), "{line}");
    }
}

/// An outline that is known to have a line of no width is drawn as KiCad would, and a note says so.
#[test]
fn an_outline_without_a_width_is_drawn_with_a_note() {
    let at = |key: &str| format!("layers/edge/attributes/{key}");
    for (attributes, width, noted_at) in [
        (json!({"outline_width": "0"}), "0.1", &["outline_width"][..]),
        (json!({"outline_width": "0.2"}), "0.2", &[][..]),
        (json!({}), "0.1", &[][..]),
        (
            json!({"outline_width": "0.2", "outline_widths": "0.3,0,0.3,0.3"}),
            "0.2",
            &["outline_widths"][..],
        ),
    ] {
        let mut value = board();
        value["boards"]["b1"]["layers"]["edge"]["attributes"] = attributes.clone();
        let (text, encoded) = write(&value);
        let edges = || text.lines().filter(|l| l.contains("(layer \"Edge.Cuts\")"));
        assert!(edges().count() > 0);
        assert!(!edges().any(|l| l.contains("(width 0)")), "{attributes}");
        assert!(
            edges().any(|l| l.contains(&format!("(stroke (width {width}) "))),
            "{attributes}\n{text}"
        );
        for key in ["outline_width", "outline_widths"] {
            assert_eq!(
                noted(&encoded, "geometry.approximated", &at(key)),
                noted_at.contains(&key),
                "{attributes} {key}"
            );
        }
    }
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
    // KiCad has 45 user layers, so one more mechanical layer has none.
    let mut value = board();
    for i in 1..=46 {
        let id = format!("m{i:02}");
        let b = &mut value["boards"]["b1"];
        b["layers"][&id] = json!({"kind": "mechanical", "side": "none"});
        b["texts"][&id] = text(&id);
    }
    let (text, encoded) = write(&value);
    assert!(text.contains("(127 \"User.45\" user)") && text.contains("(layer \"User.45\")"));
    assert!(!dropped(&encoded, "texts/m45") && dropped(&encoded, "texts/m46"));
}

#[test]
fn a_user_layer_keeps_the_name_of_its_mechanical_layer() {
    let mut value = board();
    for (id, name) in [
        ("m1", "Top \"Glue\""),
        ("m2", "Notes"),
        // Each of these names is taken, or is one of KiCad's own.
        ("m3", "Notes"),
        ("m4", "F.Cu"),
        ("m5", "F.Silkscreen"),
        ("m6", " "),
    ] {
        let b = &mut value["boards"]["b1"];
        b["layers"][id] = json!({"kind": "mechanical", "side": "none", "name": name});
        b["texts"][id] = text(id);
    }
    let (text, encoded) = write(&value);
    for entry in [
        "(39 \"User.1\" user \"Top \\\"Glue\\\"\")",
        "(41 \"User.2\" user \"Notes\")",
        "(43 \"User.3\" user)",
        "(45 \"User.4\" user)",
        "(47 \"User.5\" user)",
        "(49 \"User.6\" user)",
    ] {
        assert_eq!(text.matches(entry).count(), 1, "{entry}\n{text}");
    }
    assert!(!any_note(&encoded, "texts"));
}

#[test]
fn glue_of_a_side_is_on_kicads_adhesive_layer() {
    let mut value = board();
    for (id, side, name) in [
        ("m1", "top", "board-glue.gta"),
        ("m2", "bottom", "B.Adhesive"),
        // KiCad has one layer of glue on a side, and glue of no side stays a user layer.
        ("m3", "top", "More glue"),
        ("m4", "none", "Glue"),
    ] {
        let b = &mut value["boards"]["b1"];
        b["layers"][id] =
            json!({"kind": "mechanical", "side": side, "name": name, "roles": ["adhesive"]});
        b["texts"][id] = text(id);
    }
    let (text, encoded) = write(&value);
    for entry in [
        "(9 \"F.Adhes\" user \"F.Adhesive\")",
        "(11 \"B.Adhes\" user \"B.Adhesive\")",
        "(39 \"User.1\" user \"More glue\")",
        "(41 \"User.2\" user \"Glue\")",
    ] {
        assert_eq!(text.matches(entry).count(), 1, "{entry}\n{text}");
    }
    for layer in ["F.Adhes", "B.Adhes", "User.1", "User.2"] {
        assert!(text.contains(&format!("(layer \"{layer}\")")), "{layer}");
    }
    assert!(!any_note(&encoded, "texts"));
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
    assert!(!dropped(&encoded, "graphics/dashed/stroke/style"));
    assert!(text.contains("(stroke (width 0.1) (type dash))"));
    for path in ["dashed/name", "maybe/filled"] {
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
fn each_line_pattern_is_written_by_its_name() {
    for (style, word) in [
        ("solid", "default"),
        ("dashed", "dash"),
        ("dotted", "dot"),
        ("dash_dot", "dash_dot"),
        ("dash_dot_dot", "dash_dot_dot"),
    ] {
        let mut value = board();
        let mut drawing = path("silk", 0.2, json!([line([1.0, 1.0], [6.0, 1.0])]));
        drawing["stroke"]["style"] = json!(style);
        value["boards"]["b1"]["graphics"] = json!({ "g": drawing });
        let (text, encoded) = write(&value);
        let stroke = format!("(stroke (width 0.2) (type {word}))");
        assert_eq!(text.matches(&stroke).count(), 1, "{text}");
        assert!(!any_note(&encoded, "graphics/g/stroke"), "{style}");
    }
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
    lost["text"] = json!("A\nB");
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
    // One line has no spacing to lose.
    literal["line_spacing"] = json!(1.2);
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
    assert!(!dropped(&encoded, "texts/literal/line_spacing"));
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
    assert!(!any_note(&encoded, "footprints/f/texts"));
    assert!(dropped(&encoded, "footprints/f/graphics/c_ellipse"));

    let (bottom, encoded) = write(&part("bottom", graphics, json!({"t": label})));
    // The contour is walked backward, so it keeps its direction after the reflection.
    assert!(bottom.contains(
        "(fp_line (start 1 2) (end 3 2) (stroke (width 0.12) (type default)) (layer \"B.SilkS\"))"
    ));
    assert!(bottom.contains("(fp_poly (pts (xy -2 -1) (xy 2 1) (xy 2 -1))"));
    assert!(bottom.contains("(layer \"B.Fab\")"));
    // 180 + 30 degrees is not upright, so KiCad must not turn the text.
    assert!(bottom.contains("(fp_text user \"AB\" (at 1 2 210) (unlocked yes) (layer \"B.SilkS\")"));
    assert!(bottom.contains("(justify left mirror)"));
    assert!(!any_note(&encoded, "footprints/f/texts"));
}

/// What the footprint of the only part holds, one object per line, and what follows it.
fn around_footprint(text: &str) -> (&str, &str) {
    let start = text.find("(footprint ").unwrap();
    let end = start + text[start..].find("\n)\n").unwrap();
    (&text[start..end], &text[end..])
}

#[test]
fn what_a_part_owns_on_the_board_is_written_in_its_footprint() {
    let own = |mut value: Value| {
        value["owner"] = json!({"kind": "component", "id": "r"});
        value
    };
    for (side, layer, name) in [("top", "silk", "F.SilkS"), ("bottom", "silk_b", "B.SilkS")] {
        let mut value = part(side, json!({}), json!({}));
        let b = &mut value["boards"]["b1"];
        b["components"]["r"]["placement"]["rotation"] = json!(90);
        b["graphics"] = json!({
            // From (20, 10), a quarter turn back takes (0, 2) to (2, 0) and (-1, 0) to (0, 1).
            "line": own(path(layer, 0.15, json!([line([20.0, 12.0], [19.0, 10.0])]))),
            "arc": own(path(layer, 0.2, json!([{"curve": {"type": "arc",
                "center": {"x": 20, "y": 13}, "radius": 1, "start_angle": 0, "sweep": 90}}]))),
            "free": path(layer, 0.1, json!([line([1.0, 1.0], [2.0, 1.0])])),
        });
        let mut label = own(text(layer));
        label["position"] = json!({"x": 20, "y": 14});
        label["rotation"] = json!(-90);
        b["texts"] = json!({"label": label, "free": text(layer)});
        let (text, encoded) = write(&value);
        let (inside, outside) = around_footprint(&text);
        // KiCad turns the footprint of a bottom part and does not mirror it.
        for want in [
            format!("(fp_line (start 2 0) (end 0 -1) (stroke (width 0.15) (type default)) (layer \"{name}\"))"),
            // The arc starts at (21, 13) and ends at (20, 14).
            "(fp_arc (start 3 1) ".to_string(),
            " (end 4 0) (stroke (width 0.2)".to_string(),
            format!("(fp_text user \"AB\" (at 4 0 270) (unlocked yes) (layer \"{name}\")"),
        ] {
            assert!(inside.contains(&want), "{side}: {want}\n{inside}");
        }
        assert!(outside.contains("(gr_line (start 1 -1) (end 2 -1)"));
        assert_eq!(outside.matches("(gr_text ").count(), 1);
        assert!(!outside.contains("(gr_arc ") && !any_note(&encoded, "graphics"));
        assert!(!any_note(&encoded, "texts"), "{:?}", encoded.notes);
    }
}

/// A keepout from (22, 11) to (24, 12) of R1, which stands at (20, 10).
fn part_keepout() -> Value {
    json!({"name": "antenna", "layers": ["top_cu"], "affects": ["track"],
        "restriction": "prohibit", "owner": {"kind": "component", "id": "r"},
        "regions": [{"outer": contour(&[[22.0, 11.0], [24.0, 11.0], [24.0, 12.0], [22.0, 12.0]])}]})
}

#[test]
fn a_keepout_of_a_part_is_in_its_footprint_in_board_coordinates() {
    for side in ["top", "bottom"] {
        let mut value = part(side, json!({}), json!({}));
        let mut locked = part_keepout();
        locked["locked"] = json!(true);
        value["boards"]["b1"]["keepouts"] = json!({"k": locked});
        let (text, encoded) = write(&value);
        let (inside, outside) = around_footprint(&text);
        assert!(
            inside.contains("(zone (layer \"F.Cu\") (name \"antenna\")"),
            "{inside}"
        );
        for corner in ["(xy 22 -11)", "(xy 24 -11)", "(xy 24 -12)", "(xy 22 -12)"] {
            assert!(inside.contains(corner), "{corner}\n{inside}");
        }
        assert!(!outside.contains("(zone "), "{outside}");
        assert!(dropped(&encoded, "keepouts/k/locked"));
        assert!(!any_note(&encoded, "keepouts/k/owner"));
    }
}

#[test]
fn copper_of_a_part_that_is_not_written_stays_on_the_board() {
    let mut value = part("internal", json!({}), json!({}));
    let keepout = part_keepout();
    value["boards"]["b1"]["copper_regions"] = json!({"c": {"layer": "top_cu",
        "net": {"state": "unconnected"}, "owner": keepout["owner"], "regions": keepout["regions"]}});
    value["boards"]["b1"]["keepouts"] = json!({"k": keepout});
    let (text, encoded) = write(&value);
    assert!(!text.contains("(footprint "), "{text}");
    assert_eq!(text.matches("(zone ").count(), 1);
    let copper = text
        .lines()
        .filter(|l| l.starts_with("(gr_poly ") && l.contains("(layer \"F.Cu\")"));
    assert_eq!(copper.count(), 1, "{text}");
    assert!(dropped(&encoded, "keepouts/k/owner"));
    assert!(dropped(&encoded, "copper_regions/c/owner"));
}

#[test]
fn an_owner_that_is_not_written_keeps_its_note() {
    let mut value = part("top", json!({}), json!({}));
    let b = &mut value["boards"]["b1"];
    b["components"]["r"]["placement"]["side"] = json!("internal");
    let mut mark = path("silk", 0.15, json!([line([20.0, 12.0], [19.0, 10.0])]));
    mark["owner"] = json!({"kind": "component", "id": "r"});
    b["graphics"] = json!({"mark": mark});
    let mut label = text("silk");
    label["owner"] = json!({"kind": "graphic", "id": "mark"});
    b["texts"] = json!({"label": label});
    let (text, encoded) = write(&value);
    assert!(text.contains("(gr_line (start 20 -12) (end 19 -10)"));
    assert!(text.contains("(gr_text \"AB\" (at 5 -6 0)"));
    assert!(dropped(&encoded, "graphics/mark/owner") && dropped(&encoded, "texts/label/owner"));
}

#[test]
fn a_field_takes_the_place_of_the_text_that_shows_it() {
    let mut value = part("top", json!({}), json!({}));
    let b = &mut value["boards"]["b1"];
    b["components"]["r"]["placement"]["rotation"] = json!(0);
    b["components"]["r"]["value"] = json!("10k");
    let label = |words: &str, layer: &str, x: f64| {
        let mut label = text(layer);
        label["text"] = json!(words);
        label["position"] = json!({"x": x, "y": 11});
        label["owner"] = json!({"kind": "component", "id": "r"});
        label
    };
    b["texts"] = json!({
        "a": label("R1", "fab", 21.0),
        "b": label("R1", "silk", 22.0),
        "c": label("R1", "silk", 23.0),
        "d": label("10k", "fab", 24.0),
        "e": label("R10", "silk", 25.0),
    });
    let (text, encoded) = write(&value);
    let effects = "(effects (font (size 1.5 1.5) (thickness 0.2))))";
    for want in [
        // The silkscreen shows the designator, so the field is there and not on F.Fab.
        "(property \"Reference\" \"R1\" (at 2 -1 0) (layer \"F.SilkS\")",
        "(property \"Value\" \"10k\" (at 4 -1 0) (layer \"F.Fab\")",
        "(fp_text user \"R1\" (at 1 -1 0) (layer \"F.Fab\")",
        "(fp_text user \"R1\" (at 3 -1 0) (layer \"F.SilkS\")",
        "(fp_text user \"R10\" (at 5 -1 0) (layer \"F.SilkS\")",
    ] {
        assert_eq!(
            text.matches(&format!("{want} {effects}")).count(),
            1,
            "{want}\n{text}"
        );
    }
    assert_eq!(text.matches("(property ").count(), 2);
    assert_eq!(text.matches("(fp_text ").count(), 3);
    assert!(!text.contains("(hide yes)") && !any_note(&encoded, "texts"));

    // A hidden text shows nothing, so the field is hidden too, on the side of its part.
    let mut value = part("bottom", json!({}), json!({}));
    let b = &mut value["boards"]["b1"];
    let mut hidden = label("R1", "silk_b", 21.0);
    hidden["visible"] = json!(false);
    b["texts"] = json!({"a": hidden});
    let (text, encoded) = write(&value);
    assert!(text.contains(
        "(property \"Reference\" \"R1\" (at 0 0 30) (layer \"B.SilkS\") (hide yes) \
         (effects (font (size 1.27 1.27)) (justify mirror)))"
    ));
    assert!(dropped(&encoded, "texts/a"));
}

#[test]
fn a_text_in_kicads_own_font_has_no_font_note() {
    let mut value = board();
    let mut own = text("silk");
    own["font"] = json!({"type": "stroke", "name": "KiCad Font"});
    let mut other = text("silk");
    other["font"] = json!({"type": "stroke", "name": "Default"});
    value["boards"]["b1"]["texts"] = json!({"own": own, "other": other});
    let (_, encoded) = write(&value);
    assert!(!any_note(&encoded, "texts/own"));
    assert!(dropped(&encoded, "texts/other/font"));
}

#[test]
fn a_truetype_font_is_the_face_of_the_text() {
    let mut value = board();
    let mut named = text("silk");
    named["font"] = json!({"type": "true_type", "name": "Sample \"Sans\""});
    named["bold"] = json!(true);
    named["italic"] = json!(true);
    named.as_object_mut().unwrap().remove("pen_width");
    value["boards"]["b1"]["texts"] = json!({"named": named});
    let (written, encoded) = write(&value);
    assert!(written.contains("(font (face \"Sample \\\"Sans\\\"\") (size "));
    assert!(written.contains("(bold yes) (italic yes)"));
    assert!(dropped(&encoded, "texts/named/font"));
    // Outline letters have no pen, so an unstated one is no loss.
    assert!(!dropped(&encoded, "texts/named/pen_width"));
}

#[test]
fn a_truetype_size_is_the_em_and_is_written_in_kicads_measure() {
    let mut value = board();
    let mut named = text("silk");
    named["font"] = json!({"type": "true_type", "name": "Sample Sans"});
    // An em of 2 x 1.4 x 358 / 358.25 is a KiCad size of 2, and so is its line spacing 1.61.
    named["size"] = json!(2.0 * 1.4 * 358.0 / 358.25);
    named["line_spacing"] = json!(1.61 / (1.4 * 358.0 / 358.25));
    value["boards"]["b1"]["texts"] = json!({"named": named});
    let (written, encoded) = write(&value);
    assert!(written.contains("(size 2 2)"), "{written}");
    assert!(!dropped(&encoded, "texts/named/line_spacing"));
}

#[test]
fn an_outline_fonts_line_spacing_is_written_and_a_wrap_width_is_told() {
    let mut value = board();
    let mut named = text("silk");
    named["text"] = json!("A\nB");
    named["font"] = json!({"type": "true_type", "name": "Sample Sans"});
    // Half of KiCad's own spacing, 1.61 sizes, stated against the em.
    named["line_spacing"] = json!(0.5 * 1.61 / (1.4 * 358.0 / 358.25));
    named["wrap_width"] = json!(20);
    value["boards"]["b1"]["texts"] = json!({"named": named});
    let (written, encoded) = write(&value);
    assert!(written.contains(") (line_spacing 0.5)"), "{written}");
    assert!(!dropped(&encoded, "texts/named/line_spacing"));
    assert!(encoded
        .notes
        .iter()
        .any(|n| n.message.starts_with("The text no longer wraps by itself")));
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

#[test]
fn courtyard_lines_that_close_nothing_go_to_the_fabrication_layer() {
    // A square of 4 by 2 mm, and a cross of 0.5 mm arms in its middle, one arm drawn twice.
    let square = contour(&[[-2.0, -1.0], [2.0, -1.0], [2.0, 1.0], [-2.0, 1.0]]);
    let arm = |to: [f64; 2]| path("yard", 0.05, json!([line([0.0, 0.0], to)]));
    let graphics = json!({
        "square": path("yard", 0.05, square),
        "east": arm([0.5, 0.0]),
        "east_again": arm([0.5, 0.0]),
        "north": arm([0.0, 0.5]),
        "west": arm([-0.5, 0.0]),
        "south": arm([0.0, -0.5]),
    });
    for (side, front) in [("top", "F"), ("bottom", "B")] {
        let (text, encoded) = write(&part(side, graphics.clone(), json!({})));
        let on = |layer: &str| {
            let end = format!("(layer \"{front}.{layer}\"))");
            let lines = text.lines().filter(|l| l.starts_with("(fp_line "));
            lines.filter(|l| l.ends_with(&end)).count()
        };
        assert_eq!((on("CrtYd"), on("Fab")), (4, 5), "{side}\n{text}");
        assert!(text.contains(&format!("\"{front}.Fab\" user)")));
        for id in ["east", "east_again", "north", "west", "south"] {
            assert!(flattened(
                &encoded,
                &format!("footprints/f/graphics/{id}/layer")
            ));
        }
        assert!(!any_note(&encoded, "footprints/f/graphics/square"));
    }
}

#[test]
fn a_layer_with_the_name_of_one_of_kicads_stays_that_layer() {
    let mut value = board();
    for (id, name, shown) in [
        ("m1", "Sketch", None),
        ("m2", "User.1", None),
        ("m3", "Dwgs.User", Some("User.Drawings")),
        ("m4", "User.3", Some("Build notes")),
        ("m5", "Margin", None),
    ] {
        let b = &mut value["boards"]["b1"];
        b["layers"][id] = json!({"kind": "mechanical", "side": "none", "name": name});
        if let Some(shown) = shown {
            b["layers"][id]["attributes"] = json!({"shown_name": shown});
        }
        b["texts"][id] = text(id);
    }
    let (written, encoded) = write(&value);
    for entry in [
        // The one layer without a name of KiCad's takes the first user layer that is free.
        "(41 \"User.2\" user \"Sketch\")",
        "(39 \"User.1\" user)",
        "(17 \"Dwgs.User\" user \"User.Drawings\")",
        "(43 \"User.3\" user \"Build notes\")",
        "(27 \"Margin\" user)",
    ] {
        assert_eq!(written.matches(entry).count(), 1, "{entry}\n{written}");
    }
    // In the order of KiCad's numbers, not of our IDs.
    let places = ["(17 ", "(27 ", "(39 ", "(41 ", "(43 "].map(|number| written.find(number));
    assert!(
        places.is_sorted() && places.iter().all(Option::is_some),
        "{written}"
    );
    for id in ["m1", "m2", "m3", "m4", "m5"] {
        assert!(!any_note(&encoded, &format!("layers/{id}")), "{id}");
    }
}
