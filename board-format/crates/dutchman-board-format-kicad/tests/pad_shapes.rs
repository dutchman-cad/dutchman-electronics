//! Pads, mask and paste, and standalone holes: the written tokens and the loss notes. Dimensions
//! are those of the CC0 boards `k10-pad-shapes`, `k10-pad-shapes-turned`, `k10-padstack`, and
//! `k10-oval-drills`, or are given beside the test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Registry};
use dutchman_board_format_kicad::{encode, Encoded};
use dutchman_board_model::Document;
use serde_json::{json, Value};

const PAD: &str = "/boards/b/components/c/pads/p";

fn layers() -> Value {
    let mut layers = json!({});
    for (id, kind, side) in [
        ("top", "copper", "top"),
        ("bottom", "copper", "bottom"),
        ("top_mask", "solder_mask", "top"),
        ("bottom_mask", "solder_mask", "bottom"),
        ("top_paste", "paste", "top"),
        ("bottom_paste", "paste", "bottom"),
    ] {
        layers[id] = json!({"kind": kind, "side": side});
    }
    layers
}

/// One component at (10, -20) with one pad.
fn document(pad: Value, side: &str, rotation: f64) -> Document {
    serde_json::from_value(json!({
        "format": "name.pcb", "format_version": "1.0", "project": {"id": "pads"},
        "boards": {"b": {
            "layers": layers(),
            "footprints": {"f": {"pads": {"p": pad}}},
            "components": {"c": {
                "footprint": "f", "designator": "U1", "body_mode": "unknown",
                "placement": {"position": {"x": 10, "y": -20}, "rotation": rotation, "side": side},
                "pad_nets": {"p": {"state": "unconnected"}}
            }}
        }}
    }))
    .unwrap()
}

fn write(doc: &Document) -> (String, Encoded) {
    let result = encode(doc, &Budget::default(), false).unwrap();
    let again = encode(doc, &Budget::default(), false).unwrap();
    assert_eq!(result.bytes, again.bytes);
    for note in &result.notes {
        Registry::core().check_note(note).unwrap();
    }
    (String::from_utf8(result.bytes.clone()).unwrap(), result)
}

fn shape(shape: Value) -> Value {
    json!({"state": "shape", "shape": shape})
}

/// A surface pad with this copper.
fn surface(copper: Value) -> Value {
    json!({"number": "1", "position": {"x": 1, "y": 2}, "padstack": {"layers": {"top": copper}}})
}

/// A plated pad with the same copper on both layers.
fn drilled(copper: Value, drill: Value) -> Value {
    let mut drill = drill;
    drill["id"] = json!("d");
    drill["span"] = json!({"type": "through"});
    if drill["plating"].is_null() {
        drill["plating"] = json!("plated");
    }
    json!({"number": "1", "position": {"x": 0, "y": 0}, "drills": [drill],
        "padstack": {"layers": {"top": copper.clone(), "bottom": copper}}})
}

/// A pad on no net loses nothing; one whose net the document does not know gets a note.
#[test]
fn only_a_pad_whose_net_is_unknown_gets_a_net_note() {
    let pad = surface(shape(json!({"type": "circle", "diameter": 2})));
    let mut doc = document(pad, "top", 0.0);
    let net = "/boards/b/components/c/pads/p/net";
    let (bare, result) = write(&doc);
    assert_eq!(codes(&result, net), Vec::<&str>::new());
    let part = doc.boards.get_mut("b").unwrap().components.get_mut("c");
    let unknown = dutchman_board_model::NetRef::Unknown;
    part.unwrap().pad_nets.insert("p".into(), unknown);
    let (text, result) = write(&doc);
    assert_eq!(codes(&result, net), ["target.feature_dropped"]);
    // The file is the same: a pad of either kind has no net token.
    assert_eq!(text, bare);
    assert!(bare.contains("(size 2 2)") && !bare.contains("(net"));
    // A pad that `pad_nets` leaves out is on no known net either.
    let part = doc.boards.get_mut("b").unwrap().components.get_mut("c");
    part.unwrap().pad_nets.clear();
    let (text, result) = write(&doc);
    assert_eq!(codes(&result, net), ["target.feature_dropped"]);
    assert_eq!(text, bare);
}

/// The codes of the notes at exactly this path.
fn codes<'a>(result: &'a Encoded, path: &str) -> Vec<&'a str> {
    result
        .notes
        .iter()
        .filter(|n| n.field_paths.iter().any(|p| p == path))
        .map(|n| n.code.as_str())
        .collect()
}

fn assert_has(text: &str, part: &str) {
    assert!(text.contains(part), "{part} is not in\n{text}");
}

#[test]
fn chamfered_corners_and_trapezoids_follow_the_side() {
    let chamfer = json!({"type": "chamfered_rectangle", "width": 3, "height": 2, "chamfer": 0.5,
        "corners": ["top_left", "bottom_right"]});
    let trapezoid = json!({"type": "trapezoid", "width": 4, "top_width": 2, "height": 2});
    // k10-pad-shapes on the top, k10-pad-shapes-turned U3 on the bottom.
    for (side, corners, delta) in [
        ("top", "top_left bottom_right", "0 1"),
        ("bottom", "top_right bottom_left", "0 -1"),
    ] {
        let (text, _) = write(&document(surface(shape(chamfer.clone())), side, 0.0));
        assert_has(&text, "smd roundrect (size 3 2)");
        assert_has(&text, &format!("(chamfer_ratio 0.25) (chamfer {corners})"));
        let (text, _) = write(&document(surface(shape(trapezoid.clone())), side, 0.0));
        assert_has(&text, "smd trapezoid (size 3 2)");
        assert_has(&text, &format!("(rect_delta {delta})"));
    }
}

#[test]
fn a_hole_off_the_copper_becomes_a_drill_offset() {
    // k10-oval-drills pad 4: the copper lies 0.4 beside its slot.
    let rectangle = json!({"type": "rectangle", "width": 3, "height": 2});
    let slot = json!({"type": "slot", "width": 0.8, "length": 1.6});
    let mut copper = shape(rectangle.clone());
    copper["offset"] = json!({"x": 0.4, "y": 0});
    let (text, result) = write(&document(
        drilled(copper, json!({"profile": slot})),
        "top",
        0.0,
    ));
    assert_has(&text, "(drill oval 1.6 0.8 (offset 0.4 0)) (at 0 0 0)");
    assert!(codes(&result, &format!("{PAD}/position")).is_empty());

    // The same pad described around its copper: the KiCad pad moves to the hole, and says so.
    let drill = json!({"profile": slot, "offset": {"x": -0.4, "y": 0}});
    let (text, result) = write(&document(drilled(shape(rectangle), drill), "top", 90.0));
    assert_has(&text, "(drill oval 1.6 0.8 (offset 0.4 0)) (at -0.4 0 90)");
    assert_eq!(
        codes(&result, &format!("{PAD}/position")),
        ["target.intent_flattened"]
    );
    assert!(codes(&result, PAD).is_empty());
}

#[test]
fn a_padstack_is_written_from_the_front_of_the_board() {
    // k10-padstack U1 pad 1 and U2: circle 2 on the part's own side, rectangle 3 x 1.5 behind.
    let mut pad = drilled(
        shape(json!({"type": "circle", "diameter": 2})),
        json!({"profile": {"type": "round", "diameter": 0.8}}),
    );
    pad["padstack"]["layers"]["bottom"] =
        shape(json!({"type": "rectangle", "width": 3, "height": 1.5}));
    let (text, _) = write(&document(pad.clone(), "top", 0.0));
    assert_has(&text, "thru_hole circle (size 2 2)");
    assert_has(
        &text,
        "(padstack (mode front_inner_back) (layer \"Inner\" (shape circle) (size 2 2)) (layer \"B.Cu\" (shape rect) (size 3 1.5)))",
    );
    let (text, _) = write(&document(pad.clone(), "bottom", 180.0));
    assert_has(&text, "thru_hole rect (size 3 1.5)");
    assert_has(&text, "(layer \"B.Cu\" (shape circle) (size 2 2)))");

    // A back layer about another point, or of a custom shape, is a custom shape about the middle
    // of the front copper. The rectangle 3 x 1.5 moved by 0.1 reaches from -1.4 to 1.6.
    let mut moved = pad.clone();
    moved["padstack"]["layers"]["bottom"]["offset"] = json!({"x": 0.1, "y": 0});
    let mut custom = pad;
    custom["padstack"]["layers"]["bottom"] = shape(json!({"type": "polygon",
        "points": [{"x": -1, "y": -1}, {"x": 1, "y": -1}, {"x": 0, "y": 1}]}));
    for (pad, points) in [
        (moved, ["(xy -1.4 ", "(xy 1.6 "]),
        (custom, ["(xy -1 1)", "(xy 0 -1)"]),
    ] {
        let (text, result) = write(&document(pad, "top", 0.0));
        assert_has(&text, "thru_hole circle (size 2 2)");
        assert_has(&text, "(layer \"B.Cu\" (shape custom) ");
        for point in points {
            assert_has(&text, point);
        }
        assert!(codes(&result, PAD).is_empty());
    }
}

#[test]
fn a_custom_pad_hides_its_anchor_in_the_copper() {
    // The L of k10-pad-shapes pad 6, with Y up. The pad center is a corner of it, so the KiCad
    // pad moves inside.
    let points: Vec<Value> = [(0, 0), (0, -2), (1, -2), (1, -1), (2, -1), (2, 0)]
        .iter()
        .map(|(x, y)| json!({"x": x, "y": y}))
        .collect();
    let polygon = json!({"type": "polygon", "points": points});
    let (text, result) = write(&document(surface(shape(polygon)), "top", 0.0));
    assert_has(&text, "smd custom");
    assert_has(&text, "(options (clearance outline) (anchor circle))");
    assert_eq!(text.matches("(gr_poly (pts (xy ").count(), 1);
    assert_eq!(
        codes(&result, &format!("{PAD}/position")),
        ["target.intent_flattened"]
    );
    // A centered shape keeps the pad center.
    let round = json!({"type": "rounded_rectangle", "width": 3, "height": 2,
        "corner_radius": 0.5, "corners": ["top_left"]});
    let (text, result) = write(&document(surface(shape(round)), "top", 0.0));
    assert_has(&text, "(at 1 -2 0)");
    assert_eq!(text.matches("(arc ").count(), 1);
    assert!(codes(&result, &format!("{PAD}/position")).is_empty());
}

#[test]
fn shapes_outside_the_envelope_keep_their_note() {
    let square = |x: f64| {
        let corner = |a: f64, b: f64| json!({"x": x + a, "y": b});
        let line = |a: Value, b: Value| json!({"curve": {"type": "line", "start": a, "end": b}});
        json!({"outer": [
            line(corner(-1.0, -1.0), corner(1.0, -1.0)), line(corner(1.0, -1.0), corner(1.0, 1.0)),
            line(corner(1.0, 1.0), corner(-1.0, 1.0)), line(corner(-1.0, 1.0), corner(-1.0, -1.0)),
        ]})
    };
    let mut holed = square(0.0);
    holed["holes"] = json!([[{"curve": {"type": "circle", "center": {"x": 0, "y": 0},
        "radius": 0.5}, "reversed": true}]]);
    let custom =
        |operations: Value| surface(shape(json!({"type": "custom", "operations": operations})));
    let circle = || shape(json!({"type": "circle", "diameter": 2}));
    let round = json!({"type": "round", "diameter": 1});
    let mut blind = drilled(circle(), json!({"profile": round}));
    blind["drills"][0]["span"] = json!({"type": "unknown"});
    for (name, pad) in [
        (
            "hole in copper",
            custom(json!([{"op": "union", "region": holed}])),
        ),
        (
            "difference",
            custom(json!([{"op": "union", "region": square(0.0)},
                {"op": "difference", "region": square(1.0)}])),
        ),
        ("unknown span", blind),
        (
            "unknown plating",
            drilled(circle(), json!({"profile": round, "plating": "unknown"})),
        ),
        (
            "square hole",
            drilled(circle(), json!({"profile": {"type": "square", "size": 1}})),
        ),
    ] {
        let (text, result) = write(&document(pad, "top", 0.0));
        assert!(!text.contains("(pad "), "{name}");
        assert_eq!(codes(&result, PAD), ["target.feature_dropped"], "{name}");
    }
}

#[test]
fn a_hole_kicad_cannot_drill_says_so() {
    let copper = || shape(json!({"type": "rectangle", "width": 2, "height": 2}));
    let outline = json!({"outer": [{"curve": {"type": "circle", "center": {"x": 0, "y": 0},
        "radius": 0.5}}]});
    for (profile, reason) in [
        (json!({"type": "square", "size": 1}), "This hole is square"),
        (
            json!({"type": "custom", "region": outline}),
            "This hole has an outline of its own",
        ),
    ] {
        let mut doc = serde_json::to_value(document(
            drilled(copper(), json!({"profile": profile})),
            "top",
            0.0,
        ))
        .unwrap();
        doc["boards"]["b"]["drills"] = json!([{"id": "alone", "profile": profile,
            "offset": {"x": 5, "y": 5}, "plating": "unplated", "span": {"type": "through"}}]);
        let (text, result) = write(&serde_json::from_value(doc).unwrap());
        assert!(!text.contains("(pad "), "{reason}");
        for path in [PAD, "/boards/b/drills/0"] {
            assert_eq!(codes(&result, path), ["target.feature_dropped"], "{reason}");
            let note = result
                .notes
                .iter()
                .find(|n| n.field_paths.iter().any(|p| p == path))
                .unwrap();
            assert!(note.message.starts_with(reason), "{}", note.message);
            assert!(note
                .message
                .contains("KiCad has only round holes and slots"));
        }
    }
}

#[test]
fn mask_and_paste_layers_follow_what_is_known() {
    let copper = || shape(json!({"type": "rectangle", "width": 3, "height": 2}));
    // Unknown: no layer is named, and two notes say so.
    let (text, result) = write(&document(surface(copper()), "top", 0.0));
    assert_has(&text, "(layers \"F.Cu\") ");
    for field in ["mask/top", "paste"] {
        assert_eq!(
            codes(&result, &format!("{PAD}/{field}")),
            ["target.feature_dropped"]
        );
    }
    // Known margins, on the side the part is on.
    let mut pad = surface(copper());
    pad["padstack"]["margins"] =
        json!({"top_mask": {"absolute": 0.07}, "top_paste": {"absolute": -0.05, "ratio": 0.1}});
    for (side, letter) in [("top", "F"), ("bottom", "B")] {
        let (text, result) = write(&document(pad.clone(), side, 0.0));
        assert_has(
            &text,
            &format!("(layers \"{letter}.Cu\" \"{letter}.Mask\" \"{letter}.Paste\")"),
        );
        assert_has(
            &text,
            "(solder_mask_margin 0.07) (solder_paste_margin -0.05)",
        );
        assert_has(
            &text,
            "(1 \"F.Mask\" user) (3 \"B.Mask\" user) (13 \"F.Paste\" user) (15 \"B.Paste\" user) ",
        );
        assert!(codes(&result, &format!("{PAD}/mask/top")).is_empty());
        assert!(codes(&result, &format!("{PAD}/paste")).is_empty());
        // The ratio is a fraction of the pad's size, as k9-paste-ratio of the reader shows.
        assert_has(
            &text,
            "(solder_paste_margin -0.05) (solder_paste_margin_ratio 0.1)",
        );
        assert!(codes(&result, &format!("{PAD}/padstack/margins/top_paste/ratio")).is_empty());
    }
    // Paste over the whole pad, and mask over all of it.
    let mut pad = surface(copper());
    pad["padstack"]["layers"]["top_paste"] = copper();
    pad["padstack"]["tenting"] = json!({"top_mask": true});
    let (text, result) = write(&document(pad.clone(), "top", 0.0));
    assert_has(&text, "(layers \"F.Cu\" \"F.Paste\")");
    assert!(codes(&result, &format!("{PAD}/mask/top")).is_empty());
    // A paste shape of its own is not written, and neither is a full one in its place.
    pad["padstack"]["layers"]["top_paste"] = shape(json!({"type": "circle", "diameter": 1}));
    let (text, result) = write(&document(pad, "top", 0.0));
    assert_has(&text, "(layers \"F.Cu\") ");
    assert_eq!(
        codes(&result, &format!("{PAD}/padstack/layers/top_paste")),
        ["target.feature_dropped"]
    );
}

#[test]
fn a_drilled_pad_has_one_mask_margin() {
    let pad = |top: f64, bottom: f64| {
        let mut pad = drilled(
            shape(json!({"type": "circle", "diameter": 2})),
            json!({"profile": {"type": "round", "diameter": 1}}),
        );
        pad["padstack"]["margins"] =
            json!({"top_mask": {"absolute": top}, "bottom_mask": {"absolute": bottom}});
        pad
    };
    let (text, _) = write(&document(pad(0.1, 0.1), "top", 0.0));
    assert_has(&text, "(layers \"*.Cu\" \"*.Mask\")");
    assert_has(&text, "(solder_mask_margin 0.1)");
    let (text, result) = write(&document(pad(0.1, 0.2), "top", 0.0));
    assert!(!text.contains("solder_mask_margin"));
    for id in ["top_mask", "bottom_mask"] {
        let path = format!("{PAD}/padstack/margins/{id}/absolute");
        assert_eq!(codes(&result, &path), ["target.feature_dropped"]);
        // Neither margin is written, so no side can use the other one's.
        let note = result.notes.iter().find(|n| n.field_paths.contains(&path));
        let message = &note.unwrap().message;
        assert!(message.contains("neither is written"), "{message}");
    }
    // Tented on its own top side: only the other side of the board opens.
    let mut tented = pad(0.1, 0.2);
    tented["padstack"]["tenting"] = json!({"top_mask": true});
    let (text, _) = write(&document(tented, "bottom", 0.0));
    assert_has(&text, "(layers \"*.Cu\" \"F.Mask\")");
    assert_has(&text, "(solder_mask_margin 0.2)");
}

#[test]
fn unplated_holes_are_pads_the_size_of_the_hole() {
    // The unplated slot of k10-oval-drills.
    let mut pad = drilled(
        json!({"state": "no_copper"}),
        json!({"profile": {"type": "slot", "width": 1, "length": 2.4}, "plating": "unplated"}),
    );
    let form = "np_thru_hole oval (size 2.4 1) (layers \"*.Cu\" \"*.Mask\") (drill oval 2.4 1)";
    let (text, result) = write(&document(pad.clone(), "top", 0.0));
    assert_has(&text, form);
    assert!(codes(&result, &format!("{PAD}/copper")).is_empty());
    // With only one side described, the copper on the other is unknown.
    pad["padstack"]["layers"]
        .as_object_mut()
        .unwrap()
        .remove("bottom");
    let (text, result) = write(&document(pad, "top", 0.0));
    assert_has(&text, form);
    assert_eq!(
        codes(&result, &format!("{PAD}/copper")),
        ["target.feature_dropped"]
    );
}

/// The form KiCad 10.0.9 keeps for an unplated pad with rings on the outer layers only: it loads
/// `F&B.Cu`, and plots no copper for the pad on the inner layers.
#[test]
fn an_unplated_hole_with_rings_on_the_outer_layers_keeps_them() {
    let none = json!({"state": "no_copper"});
    let copper = [circle(1.7), none.clone(), none, circle(1.7)];
    let mut doc = serde_json::to_value(four_layers(copper, hole())).unwrap();
    let pad = &mut doc["boards"]["b"]["footprints"]["f"]["pads"]["p"];
    pad["drills"][0]["plating"] = json!("unplated");
    let form = "np_thru_hole circle (size 1.7 1.7) (layers \"F&B.Cu\"";
    let (text, result) = write(&serde_json::from_value(doc.clone()).unwrap());
    assert_has(&text, form);
    assert!(codes(&result, PAD).is_empty());
    assert!(codes(&result, &format!("{PAD}/copper")).is_empty());
    // Inner layers that say nothing get no copper, with a note.
    let layers = &mut doc["boards"]["b"]["footprints"]["f"]["pads"]["p"]["padstack"]["layers"];
    let layers = layers.as_object_mut().unwrap();
    layers.remove("in1");
    layers.remove("in2");
    let (text, result) = write(&serde_json::from_value(doc).unwrap());
    assert_has(&text, form);
    assert_eq!(
        codes(&result, &format!("{PAD}/copper")),
        ["target.feature_dropped"]
    );
}

/// An unplated pad with rings of `across` on the outer layers of a board of four copper layers
/// with a track on an inner one, open on both faces, around a hole of 1 mm.
fn unplated_over_inner_copper(across: f64) -> Document {
    let none = json!({"state": "no_copper"});
    let copper = [circle(across), none.clone(), none, circle(across)];
    let mut doc = serde_json::to_value(four_layers(copper, hole())).unwrap();
    let board = &mut doc["boards"]["b"];
    let pad = &mut board["footprints"]["f"]["pads"]["p"];
    pad["drills"][0]["plating"] = json!("unplated");
    pad["padstack"]["margins"] =
        json!({"top_mask": {"absolute": 0.1}, "bottom_mask": {"absolute": 0.1}});
    let end = |x: f64| json!({"x": x, "y": 5});
    board["routes"] = json!({"r": {"net": {"state": "unconnected"}, "layer": "in1",
        "width": {"type": "fixed", "width": 0.2},
        "path": [{"curve": {"type": "line", "start": end(5.0), "end": end(8.0)}}]}});
    serde_json::from_value(doc).unwrap()
}

fn pad_lines(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("(pad ")).collect()
}

/// KiCad writes `*.Cu` for `F&B.Cu` when it saves, so the back ring is a pad of its own, and
/// each of the two opens the mask of its own face only.
#[test]
fn an_unplated_ring_over_inner_copper_is_one_pad_for_each_face() {
    let (text, result) = write(&unplated_over_inner_copper(1.7));
    let lines = pad_lines(&text);
    assert_eq!(lines.len(), 2, "{text}");
    assert_has(
        lines[0],
        "np_thru_hole circle (size 1.7 1.7) (layers \"F.Cu\" \"F.Mask\")",
    );
    assert_has(
        lines[1],
        "smd circle (size 1.7 1.7) (layers \"B.Cu\" \"B.Mask\")",
    );
    assert!(!lines.iter().any(|l| l.contains("Paste")), "{text}");
    let layers = codes(&result, &format!("{PAD}/padstack/layers"));
    assert_eq!(layers, ["target.intent_flattened"]);
}

/// The converter states only the two outer layers of such a pad.
#[test]
fn an_unplated_ring_with_no_word_on_the_inner_layers_is_split_too() {
    let mut doc = serde_json::to_value(unplated_over_inner_copper(1.7)).unwrap();
    let layers = doc["boards"]["b"]["footprints"]["f"]["pads"]["p"]["padstack"]["layers"]
        .as_object_mut()
        .unwrap();
    layers.retain(|_, layer| layer["state"] != "no_copper");
    assert_eq!(layers.len(), 2);
    let (text, _) = write(&serde_json::from_value(doc).unwrap());
    let lines = pad_lines(&text);
    assert_eq!(lines.len(), 2, "{text}");
    assert_has(lines[0], "(layers \"F.Cu\" \"F.Mask\")");
    assert_has(lines[1], "(layers \"B.Cu\" \"B.Mask\")");
}

/// Copper no wider than the hole is drilled away: there is no ring to keep off the inner layers.
#[test]
fn an_unplated_pad_inside_its_hole_stays_one_pad() {
    for across in [0.5, 1.0] {
        let (text, _) = write(&unplated_over_inner_copper(across));
        let lines = pad_lines(&text);
        assert_eq!(lines.len(), 1, "{text}");
        assert_has(lines[0], "(layers \"F&B.Cu\" \"*.Mask\")");
    }
}

/// KiCad 10.0.9 saved every numbered unplated pad of our Altium board `outline-with-hole` (hole
/// of 3 mm at (10, 15)) without its number.
#[test]
fn the_number_of_an_unplated_pad_gets_a_note() {
    let number = format!("{PAD}/number");
    let hole = |plating: &str| {
        let pad = drilled(
            shape(json!({"type": "circle", "diameter": 3})),
            json!({"profile": {"type": "round", "diameter": 3}, "plating": plating}),
        );
        write(&document(pad, "top", 0.0))
    };
    let (text, result) = hole("unplated");
    assert_has(&text, "(pad \"1\" np_thru_hole circle (size 3 3)");
    assert_eq!(codes(&result, &number), ["target.feature_dropped"]);
    let (_, result) = hole("plated");
    assert!(codes(&result, &number).is_empty());
}

#[test]
fn standalone_holes_are_drilled_and_their_footprint_is_declared() {
    let mut doc: Value =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    // The example has a 3.2 mm unplated hole at (4, 26). It states no mask margin, so it must not
    // take the 0.05 mm of the board.
    let drills = doc["boards"]["b1"]["drills"].as_array_mut().unwrap();
    drills.push(
        json!({"id": "plated", "profile": {"type": "round", "diameter": 1},
        "offset": {"x": 5, "y": 5}, "plating": "plated", "span": {"type": "through"}}),
    );
    let doc: Document = serde_json::from_value(doc).unwrap();
    let (text, result) = write(&doc);
    assert_eq!(text.matches("neutral:board_drill").count(), 1);
    assert_has(
        &text,
        "(footprint \"neutral:board_drill\" (layer \"F.Cu\") (at 4 -26)\n(property \"Reference\" \"\")\n(attr board_only exclude_from_pos_files exclude_from_bom)\n(pad \"\" np_thru_hole circle (size 3.2 3.2) (layers \"*.Cu\" \"F.Mask\") (drill 3.2) (solder_mask_margin 0) (at 0 0 0))\n)",
    );
    // No cut-out stands in for the hole.
    assert!(!text.contains("(center 4 -26)"));
    assert_eq!(
        codes(&result, "/boards/b1/drills/0"),
        ["target.intent_flattened"]
    );
    assert_eq!(
        codes(&result, "/boards/b1/drills/1"),
        ["target.feature_dropped"]
    );
    assert!(codes(&result, "/boards/b1/drills").is_empty());
}

#[test]
fn many_placements_of_a_large_shape_stay_within_the_budget() {
    let points: Vec<Value> = (0..200)
        .map(|i| {
            let (y, x) = (f64::from(i) * 1.8).to_radians().sin_cos();
            json!({"x": x, "y": y})
        })
        .collect();
    let mut doc = document(
        surface(shape(json!({"type": "polygon", "points": points}))),
        "top",
        0.0,
    );
    let board = doc.boards.get_mut("b").unwrap();
    let part = board.components["c"].clone();
    for i in 0..2000 {
        let mut part = part.clone();
        // A designator used twice is refused before anything is written.
        part.designator = format!("R{i}");
        board.components.insert(format!("c{i}"), part);
    }
    // Checking costs about as much as one footprint; writing pays for every placement.
    let budget = Budget {
        max_work_units: 100_000,
        ..Budget::default()
    };
    assert!(dutchman_board_model::check(&doc, &budget).is_ok());
    let Err(refusal) = encode(&doc, &budget, false) else {
        panic!("the placements were not counted")
    };
    assert_ne!(refusal.code, "check.invalid");
    assert!(encode(&doc, &Budget::default(), false).is_ok());
}

/// The pad tokens of a file, each up to its place.
fn pad_tokens(text: &str) -> Vec<&str> {
    text.lines().filter(|l| l.starts_with("(pad ")).collect()
}

#[test]
fn a_pad_on_the_far_face_names_the_layers_of_that_face() {
    let copper = || shape(json!({"type": "rectangle", "width": 3, "height": 2}));
    let mut pad = surface(copper());
    pad["padstack"]["layers"] = json!({"bottom": copper()});
    pad["padstack"]["margins"] =
        json!({"bottom_mask": {"absolute": 0.07}, "bottom_paste": {"absolute": -0.05}});
    for (side, letter) in [("top", "B"), ("bottom", "F")] {
        let (text, result) = write(&document(pad.clone(), side, 0.0));
        let [token] = pad_tokens(&text)[..] else {
            panic!("{text}")
        };
        let layers = format!("(layers \"{letter}.Cu\" \"{letter}.Mask\" \"{letter}.Paste\")");
        assert_has(token, &layers);
        assert_has(
            token,
            "(solder_mask_margin 0.07) (solder_paste_margin -0.05)",
        );
        for field in ["", "/mask/bottom", "/paste", "/padstack/layers"] {
            assert!(codes(&result, &format!("{PAD}{field}")).is_empty());
        }
    }
    // Paste on the side without copper has no place.
    pad["padstack"]["margins"]["top_paste"] = json!({"absolute": 0.1});
    let (_, result) = write(&document(pad, "top", 0.0));
    let far = format!("{PAD}/padstack/layers/top_paste");
    assert_eq!(codes(&result, &far), ["target.feature_dropped"]);
}

#[test]
fn copper_on_both_faces_without_a_hole_is_two_pads() {
    let circle = |d: f64| shape(json!({"type": "circle", "diameter": d}));
    let mut pad = surface(circle(2.0));
    pad["padstack"]["layers"]["bottom"] = circle(1.5);
    pad["padstack"]["layers"]["bottom_paste"] = json!({"state": "no_copper"});
    pad["padstack"]["margins"] = json!({"top_mask": {"absolute": 0.07},
        "bottom_mask": {"absolute": 0.03}, "top_paste": {"absolute": 0}});
    for (side, near, far) in [("top", "F", "B"), ("bottom", "B", "F")] {
        let (text, result) = write(&document(pad.clone(), side, 0.0));
        let [first, second] = pad_tokens(&text)[..] else {
            panic!("{text}")
        };
        assert_has(first, "(pad \"1\" smd circle (size 2 2)");
        assert_has(
            first,
            &format!("(layers \"{near}.Cu\" \"{near}.Mask\" \"{near}.Paste\")"),
        );
        assert_has(first, "(solder_mask_margin 0.07) (solder_paste_margin 0)");
        assert_has(second, "(pad \"1\" smd circle (size 1.5 1.5)");
        assert_has(second, &format!("(layers \"{far}.Cu\" \"{far}.Mask\")"));
        assert_has(second, "(solder_mask_margin 0.03)");
        assert!(!second.contains("paste"));
        assert_eq!(
            codes(&result, &format!("{PAD}/padstack/layers")),
            ["target.intent_flattened"]
        );
        assert!(codes(&result, PAD).is_empty());
    }
}

#[test]
fn one_shape_and_one_setting_on_all_copper_is_one_pad() {
    // KiCad 10.0.9 keeps a surface pad on `*.Cu`, and saves it with both masks.
    let circle = || shape(json!({"type": "circle", "diameter": 2}));
    let mut pad = surface(circle());
    pad["padstack"]["layers"]["bottom"] = circle();
    pad["padstack"]["margins"] = json!({"top_mask": {"absolute": 0.07},
        "bottom_mask": {"absolute": 0.07}});
    for side in ["top", "bottom"] {
        let (text, result) = write(&document(pad.clone(), side, 0.0));
        let [only] = pad_tokens(&text)[..] else {
            panic!("{text}")
        };
        assert_has(only, "(pad \"1\" smd circle (size 2 2)");
        assert_has(only, "(layers \"*.Cu\" \"*.Mask\")");
        assert_has(only, "(solder_mask_margin 0.07)");
        assert!(codes(&result, &format!("{PAD}/padstack/layers")).is_empty());
        assert!(codes(&result, PAD).is_empty());
    }

    // A mask margin of its own on one face, or anything about paste, keeps the two pads.
    let mut margin = pad.clone();
    margin["padstack"]["margins"]["bottom_mask"] = json!({"absolute": 0.03});
    let mut paste = pad;
    paste["padstack"]["margins"]["top_paste"] = json!({"absolute": 0});
    for pad in [margin, paste] {
        let (text, _) = write(&document(pad, "top", 0.0));
        assert_eq!(pad_tokens(&text).len(), 2, "{text}");
    }
}

#[test]
fn a_pad_with_no_copper_and_no_hole_is_named() {
    let pad = surface(json!({"state": "no_copper"}));
    let (text, result) = write(&document(pad, "top", 0.0));
    assert!(pad_tokens(&text).is_empty());
    assert_eq!(codes(&result, PAD), ["target.feature_dropped"]);
    let message = "The pad has no copper and no hole";
    assert!(result.notes.iter().any(|n| n.message == message));
}

// ----- the other copper layers of a plated hole -----

/// A plated pad with a 1 mm hole on a board of four copper layers, from the top down.
fn four_layers(copper: [Value; 4], profile: Value) -> Document {
    let ids = ["top", "in1", "in2", "bottom"];
    let mut layers = json!({});
    for (id, copper) in ids.into_iter().zip(copper) {
        layers[id] = copper;
    }
    let pad = json!({"number": "1", "position": {"x": 0, "y": 0}, "padstack": {"layers": layers},
        "drills": [{"id": "d", "span": {"type": "through"}, "plating": "plated",
            "profile": profile}]});
    let mut doc = serde_json::to_value(document(pad, "top", 0.0)).unwrap();
    for id in ["in1", "in2"] {
        doc["boards"]["b"]["layers"][id] = json!({"kind": "copper", "side": "internal"});
    }
    let strata: Vec<Value> = ids
        .iter()
        .map(|id| json!({"id": format!("s-{id}"), "layer": id}))
        .collect();
    doc["boards"]["b"]["stackup"] = json!({"strata": strata});
    serde_json::from_value(doc).unwrap()
}

fn circle(diameter: f64) -> Value {
    shape(json!({"type": "circle", "diameter": diameter}))
}

fn rectangle(width: f64, height: f64) -> Value {
    shape(json!({"type": "rectangle", "width": width, "height": height}))
}

fn hole() -> Value {
    json!({"type": "round", "diameter": 1})
}

fn layer_codes<'a>(result: &'a Encoded, id: &str) -> Vec<&'a str> {
    codes(result, &format!("{PAD}/padstack/layers/{id}"))
}

/// An octagon with its corners 1.2 mm from the middle, as the union of one region.
fn octagon() -> Value {
    let corner = |i: u32| {
        let (sin, cos) = (22.5 + 45.0 * f64::from(i % 8)).to_radians().sin_cos();
        json!({"x": 1.2 * cos, "y": 1.2 * sin})
    };
    let outer: Vec<Value> = (0..8)
        .map(|i| json!({"curve": {"type": "line", "start": corner(i), "end": corner(i + 1)}}))
        .collect();
    shape(json!({"type": "custom",
        "operations": [{"op": "union", "region": {"outer": outer}}]}))
}

#[test]
fn a_drawn_shape_on_the_inner_layers_is_written_under_a_circle() {
    let copper = [circle(2.0), octagon(), octagon(), circle(2.0)];
    let (text, result) = write(&four_layers(copper, hole()));
    assert_has(&text, "thru_hole circle (size 2 2)");
    // The anchor reaches from the hole to the nearest edge: 1.2 cos 22.5.
    assert_has(
        &text,
        "(layer \"Inner\" (shape custom) (size 1.108655 1.108655)",
    );
    assert_has(&text, "(layer \"B.Cu\" (shape circle) (size 2 2))");
    assert_eq!(text.matches("(gr_poly ").count(), 1);
    assert!(codes(&result, PAD).is_empty());
    assert!(layer_codes(&result, "in1").is_empty());
}

#[test]
fn chamfered_corners_are_written_inside_and_behind() {
    let chamfered =
        || shape(json!({"type": "chamfered_rectangle", "width": 2, "height": 2, "chamfer": 0.5}));
    let copper = [circle(2.0), chamfered(), chamfered(), chamfered()];
    let (text, _) = write(&four_layers(copper, hole()));
    let entry = "(shape roundrect) (size 2 2) (roundrect_rratio 0) (chamfer_ratio 0.25) \
                 (chamfer top_left top_right bottom_left bottom_right))";
    assert_has(&text, &format!("(layer \"Inner\" {entry}"));
    assert_has(&text, &format!("(layer \"B.Cu\" {entry}"));
}

#[test]
fn an_inner_shape_off_the_middle_is_drawn_about_the_pad() {
    let off = json!({"state": "shape", "offset": {"x": 0.2, "y": 0},
        "shape": {"type": "circle", "diameter": 2}});
    let copper = [circle(2.0), off.clone(), off, circle(2.0)];
    let (text, result) = write(&four_layers(copper, hole()));
    // The edge of the moved circle is 0.8 from the hole.
    assert_has(&text, "(layer \"Inner\" (shape custom) (size 0.8 0.8)");
    assert_eq!(text.matches("(arc ").count(), 4);
    assert!(!text.contains("(offset "), "{text}");
    assert!(layer_codes(&result, "in1").is_empty());
}

#[test]
fn inner_layers_that_differ_get_a_circle_within_both() {
    let copper = [circle(2.0), circle(1.8), rectangle(1.6, 1.6), circle(2.0)];
    let (text, result) = write(&four_layers(copper, hole()));
    assert_has(&text, "(layer \"Inner\" (shape circle) (size 1.6 1.6))");
    for id in ["in1", "in2"] {
        assert_eq!(layer_codes(&result, id), ["geometry.approximated"], "{id}");
    }
    assert!(layer_codes(&result, "top").is_empty());
    assert!(codes(&result, PAD).is_empty());
}

#[test]
fn a_slot_gets_an_oval_within_the_inner_layers() {
    let copper = [
        rectangle(3.0, 2.0),
        rectangle(3.0, 2.0),
        rectangle(3.0, 1.6),
        rectangle(3.0, 2.0),
    ];
    let slot = json!({"type": "slot", "width": 0.5, "length": 1.5});
    let (text, result) = write(&four_layers(copper, slot));
    // 0.8 to the long edges, less half of one of the 64 steps along the 1 mm axis.
    assert_has(
        &text,
        "(layer \"Inner\" (shape oval) (size 2.584374 1.584374))",
    );
    assert_eq!(layer_codes(&result, "in2"), ["geometry.approximated"]);
}

#[test]
fn a_drawn_front_with_a_hole_becomes_a_circle_that_misses_it() {
    let line = |a: (f64, f64), b: (f64, f64)| {
        json!({"curve": {"type": "line", "start": {"x": a.0, "y": a.1},
            "end": {"x": b.0, "y": b.1}}})
    };
    let outer = [
        line((-2.0, -2.0), (2.0, -2.0)),
        line((2.0, -2.0), (2.0, 2.0)),
        line((2.0, 2.0), (-2.0, 2.0)),
        line((-2.0, 2.0), (-2.0, -2.0)),
    ];
    let holes = json!([[{"curve": {"type": "circle", "center": {"x": 1.5, "y": 0},
        "radius": 0.2}, "reversed": true}]]);
    let holed = || {
        shape(json!({"type": "custom", "operations": [
            {"op": "union", "region": {"outer": outer, "holes": holes}}]}))
    };
    let (text, result) = write(&four_layers([holed(), holed(), holed(), holed()], hole()));
    assert_has(&text, "thru_hole circle (size 2.6 2.6)");
    assert!(!text.contains("(padstack"), "{text}");
    for id in ["top", "in1", "in2", "bottom"] {
        assert_eq!(layer_codes(&result, id), ["geometry.approximated"], "{id}");
    }
}

#[test]
fn a_pad_whose_copper_misses_its_hole_on_one_layer_is_named() {
    let away = json!({"state": "shape", "offset": {"x": 5, "y": 0},
        "shape": {"type": "circle", "diameter": 2}});
    let copper = [circle(2.0), circle(1.8), away, circle(2.0)];
    let (text, result) = write(&four_layers(copper, hole()));
    assert!(pad_tokens(&text).is_empty());
    assert_eq!(codes(&result, PAD), ["target.feature_dropped"]);
}

#[test]
fn a_plated_hole_without_copper_is_kept_and_gets_no_ring() {
    let none = || json!({"state": "no_copper"});
    let tokens = "(layers \"*.Cu\") (remove_unused_layers yes) (keep_end_layers no) \
                  (zone_layer_connections)";
    for (profile, form) in [
        (hole(), "circle (size 1 1)"),
        (
            json!({"type": "slot", "width": 1, "length": 2.4}),
            "oval (size 2.4 1)",
        ),
    ] {
        let copper = [none(), none(), none(), none()];
        let (text, result) = write(&four_layers(copper, profile));
        assert_has(&text, &format!("(pad \"1\" thru_hole {form} {tokens}"));
        assert!(codes(&result, PAD).is_empty());
        assert!(codes(&result, &format!("{PAD}/copper")).is_empty());
    }
}

/// KiCad 10.0.9 plots a pad with a hole that names a paste layer with its copper and its
/// `solder_paste_margin` there.
#[test]
fn a_drilled_pad_has_paste_on_the_sides_that_state_it() {
    let pad = |margins: Value| {
        let mut pad = drilled(
            shape(json!({"type": "circle", "diameter": 2})),
            json!({"profile": {"type": "round", "diameter": 1}}),
        );
        pad["padstack"]["margins"] = margins;
        pad
    };
    let front = json!({"top_paste": {"absolute": -0.1}});
    for (side, letter) in [("top", "F"), ("bottom", "B")] {
        let (text, result) = write(&document(pad(front.clone()), side, 0.0));
        assert_has(&text, &format!("(layers \"*.Cu\" \"{letter}.Paste\")"));
        assert_has(&text, "(solder_paste_margin -0.1)");
        assert!(codes(&result, &format!("{PAD}/padstack/layers/top_paste")).is_empty());
    }
    let both = json!({"top_paste": {"absolute": 0}, "bottom_paste": {"absolute": 0}});
    let (text, _) = write(&document(pad(both), "top", 0.0));
    assert_has(&text, "(layers \"*.Cu\" \"F.Paste\" \"B.Paste\")");
    assert_has(&text, "(solder_paste_margin 0)");
    // One margin serves both sides.
    let unlike = json!({"top_paste": {"absolute": -0.1}, "bottom_paste": {"absolute": 0.1}});
    let (text, result) = write(&document(pad(unlike), "top", 0.0));
    assert_has(&text, "(layers \"*.Cu\" \"F.Paste\")");
    assert_has(&text, "(solder_paste_margin -0.1)");
    assert_eq!(
        codes(&result, &format!("{PAD}/padstack/layers/bottom_paste")),
        ["target.feature_dropped"]
    );
    // A drawn opening that is not the copper is not written.
    let mut drawn = pad(json!({}));
    drawn["padstack"]["layers"]["top_paste"] = shape(json!({"type": "circle", "diameter": 1.5}));
    let (text, result) = write(&document(drawn, "top", 0.0));
    assert!(!text.contains("F.Paste\")"));
    assert_eq!(
        codes(&result, &format!("{PAD}/padstack/layers/top_paste")),
        ["target.feature_dropped"]
    );
}

const LISTED_NOTE: &str = "For an unplated pad, KiCad joins copper only on its front layer";

/// Whether the pad got the note about the layers KiCad does not ask to connect.
fn has_listed_note(result: &Encoded) -> bool {
    result
        .notes
        .iter()
        .any(|n| n.message.starts_with(LISTED_NOTE))
}

/// KiCad 10.0.9 keeps the layers an unplated pad names one by one: it saved them as written,
/// flashed the pad on those layers only, and drilled the hole.
#[test]
fn an_unplated_hole_with_copper_on_some_layers_names_them() {
    let none = || json!({"state": "no_copper"});
    let unplated = |copper: [Value; 4], side: &str| {
        let mut doc = serde_json::to_value(four_layers(copper, hole())).unwrap();
        let board = &mut doc["boards"]["b"];
        board["footprints"]["f"]["pads"]["p"]["drills"][0]["plating"] = json!("unplated");
        board["components"]["c"]["placement"]["side"] = json!(side);
        write(&serde_json::from_value(doc).unwrap())
    };
    let (text, result) = unplated([circle(2.0), circle(2.0), none(), circle(2.0)], "top");
    assert_has(
        &text,
        "np_thru_hole circle (size 2 2) (layers \"F.Cu\" \"In1.Cu\" \"B.Cu\"",
    );
    assert!(has_listed_note(&result));
    // A part on the bottom side has its padstack turned over.
    let (text, _) = unplated([circle(2.0), circle(2.0), none(), none()], "bottom");
    assert_has(&text, "(layers \"In2.Cu\" \"B.Cu\"");
    // One layer alone is joined as the document has it.
    let (text, result) = unplated([none(), none(), none(), circle(2.0)], "top");
    assert_has(&text, "(layers \"B.Cu\"");
    assert!(!has_listed_note(&result));
    // Without a stack the board has its two outer layers.
    let mut pad = drilled(
        circle(2.0),
        json!({"profile": hole(), "plating": "unplated"}),
    );
    pad["padstack"]["layers"]["bottom"] = none();
    let (text, result) = write(&document(pad.clone(), "top", 0.0));
    assert_has(&text, "np_thru_hole circle (size 2 2) (layers \"F.Cu\"");
    assert!(!has_listed_note(&result));
    // A layer that says nothing still leaves the pad out, and so does a plated hole.
    pad["padstack"]["layers"]
        .as_object_mut()
        .unwrap()
        .remove("bottom");
    let (text, result) = write(&document(pad.clone(), "top", 0.0));
    assert!(!text.contains("(pad "));
    assert_eq!(codes(&result, PAD), ["target.feature_dropped"]);
    pad["padstack"]["layers"]["bottom"] = none();
    pad["drills"][0]["plating"] = json!("plated");
    let (text, _) = write(&document(pad, "top", 0.0));
    assert!(!text.contains("(pad "));
}

#[test]
fn a_zone_connection_of_one_layer_is_noted_for_the_others() {
    let square = shape(json!({"type": "rectangle", "width": 2, "height": 2}));
    let mut pad = drilled(square, json!({"profile": {"type": "round", "diameter": 1}}));
    let path = format!("{PAD}/padstack/thermal");
    pad["padstack"]["thermal"] = json!({"top": {"mode": "solid"}});
    let (text, result) = write(&document(pad.clone(), "top", 0.0));
    assert_has(&text, "(zone_connect 2)");
    assert_eq!(codes(&result, &path), ["target.intent_flattened"]);
    pad["padstack"]["thermal"]["bottom"] = json!({"mode": "solid"});
    let (_, result) = write(&document(pad, "top", 0.0));
    assert!(codes(&result, &path).is_empty());
}
