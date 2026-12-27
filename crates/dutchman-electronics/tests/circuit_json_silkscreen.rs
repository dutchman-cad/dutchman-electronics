//! The `pcb_silkscreen_*` elements of Circuit JSON to KiCad: lines, paths, rectangles, circles,
//! texts as pen strokes, and knockout texts as texts.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "tscircuit", feature = "kicad"))]
use board_model::{Graphic, HorizontalAnchor, InputFormat, TextFont, VerticalAnchor};
use dutchman_board_core::Budget;
use kicad_pcb::sexpr::Node;
use serde_json::{json, Value};
use support::{all_near, bounds, corners, near, numbers, through};

#[path = "support/circuit_json.rs"]
mod support;

/// Both ends of a written line, with Y up.
fn ends(line: &Node) -> [f64; 4] {
    let (a, b) = (numbers(line, "start"), numbers(line, "end"));
    [a[0], -a[1], b[0], -b[1]]
}

fn pen(node: &Node) -> f64 {
    let stroke = node.child("stroke").unwrap();
    numbers(stroke, "width")[0]
}

#[test]
fn lines_and_paths_keep_their_ends_and_pens() {
    let out = through(
        2,
        json!([
            {"type":"pcb_silkscreen_line","layer":"top","x1":-3,"y1":1,"x2":4,"y2":2,"stroke_width":0.2},
            {"type":"pcb_silkscreen_path","layer":"bottom","stroke_width":"0.15mm","route":[{"x":0,"y":0},{"x":2,"y":0},{"x":2,"y":3}]}
        ]),
    );
    assert_eq!(out.board.graphics.len(), 3);
    let top = out.drawn("line", "F.SilkS");
    let [line] = top.as_slice() else {
        panic!("{top:?}")
    };
    assert!(all_near(&ends(line), &[-3.0, 1.0, 4.0, 2.0]));
    assert!(near(pen(line), 0.2));
    let bottom = out.drawn("line", "B.SilkS");
    assert_eq!(bottom.len(), 2);
    for wanted in [[0.0, 0.0, 2.0, 0.0], [2.0, 0.0, 2.0, 3.0]] {
        assert!(bottom.iter().any(|l| all_near(&ends(l), &wanted)));
    }
    assert!(bottom.iter().all(|l| near(pen(l), 0.15)));
}

#[test]
fn rectangles_and_circles_keep_their_fill_and_stroke() {
    let out = through(
        2,
        json!([
            {"type":"pcb_silkscreen_rect","layer":"top","center":{"x":1,"y":2},"width":4,"height":2,"stroke_width":0.1,"is_filled":true,"has_stroke":false},
            {"type":"pcb_silkscreen_rect","layer":"bottom","center":{"x":-4,"y":-4},"width":2,"height":2,"stroke_width":0.1,"is_filled":false,"is_stroke_dashed":true},
            {"type":"pcb_silkscreen_circle","layer":"top","center":{"x":-5,"y":5},"radius":1.5,"stroke_width":0.12}
        ]),
    );
    let areas = out.drawn("poly", "F.SilkS");
    let [area] = areas.as_slice() else {
        panic!("{areas:?}")
    };
    assert!(all_near(&bounds(&corners(area)), &[-1.0, 1.0, 3.0, 3.0]));
    assert_eq!(out.drawn("line", "B.SilkS").len(), 4);
    assert!(out.noted("dashed silkscreen stroke(s): drawn solid"));
    let ring = out.board.graphics.iter().find_map(|g| match g {
        Graphic::Arc {
            center,
            radius,
            width,
            ..
        } => Some((center.x, center.y, *radius, *width)),
        _ => None,
    });
    let (x, y, radius, width) = ring.unwrap();
    assert!(all_near(&[x, y, radius, width], &[-5.0, 5.0, 1.5, 0.12]));
    let circles = out.drawn("circle", "F.SilkS").len();
    assert!(circles + out.drawn("arc", "F.SilkS").len() > 0);
}

#[test]
fn a_plain_text_is_pen_strokes() {
    let out = through(
        2,
        json!([
            {"type":"pcb_silkscreen_text","layer":"top","text":"L","anchor_position":{"x":2,"y":3},"anchor_alignment":"center","font_size":1}
        ]),
    );
    assert!(out.board.texts.is_empty());
    let lines = out.drawn("line", "F.SilkS");
    assert_eq!(lines.len(), 2);
    assert!(lines.iter().all(|l| near(pen(l), 0.09)));
    // The stem of the L is 0.678 high, and its ink is centered on the anchor.
    let points: Vec<_> = lines
        .iter()
        .map(|l| ends(l))
        .flat_map(|e| [(e[0], e[1]), (e[2], e[3])])
        .collect();
    let [x0, y0, x1, y1] = bounds(&points);
    assert!(near(y1 - y0, 0.678), "{y0} {y1}");
    assert!(near((x0 + x1) / 2.0, 2.0) && near((y0 + y1) / 2.0, 3.0));
}

fn knockout_board() -> Value {
    json!([
        {"type":"source_component","source_component_id":"s","ftype":"simple_chip","name":"J1"},
        {"type":"pcb_component","pcb_component_id":"c","source_component_id":"s","center":{"x":3,"y":1},"rotation":0,"layer":"top"},
        {"type":"pcb_silkscreen_text","layer":"top","text":"OUT\nPUT","anchor_position":{"x":2,"y":3},"anchor_alignment":"top_left","font_size":1.5,"ccw_rotation":90,"is_knockout":true,"pcb_component_id":"c","knockout_padding":{"left":1,"right":1,"top":1,"bottom":1}},
        {"type":"pcb_silkscreen_text","layer":"bottom","text":"IN","anchor_position":{"x":-2,"y":-3},"is_knockout":true}
    ])
}

#[test]
fn a_knockout_text_stays_a_text_cut_out_of_its_box() {
    let out = through(2, knockout_board());
    let [first, second] = out.board.texts.as_slice() else {
        panic!("{:?}", out.board.texts)
    };
    assert!(out.board.graphics.is_empty());
    assert!(first.knockout && second.knockout);
    assert_eq!(first.content, "OUT\nPUT");
    assert!(all_near(
        // Capitals are 0.677974 of the font size high.
        &[first.at.x, first.at.y, first.height, first.rotation_deg],
        &[2.0, 3.0, 1.016961, 90.0]
    ));
    assert_eq!(first.anchor.horizontal, HorizontalAnchor::Left);
    assert_eq!(first.anchor.vertical, VerticalAnchor::Top);
    assert_eq!((first.component, first.mirrored), (Some(0), false));
    assert!(matches!(first.font, TextFont::Stroke { width, .. } if near(width, 0.135)));
    // Lines 1.152 of the font size apart.
    assert!(near(first.line_pitch.unwrap() * first.height, 1.728));
    // The defaults of the definitions: a font size of 0.2 mm, centered. Ours: the bottom is
    // mirrored.
    assert!((second.height - 0.135595).abs() < 1e-6 && second.mirrored);
    assert_eq!(second.anchor.vertical, VerticalAnchor::Center);
    assert_eq!(second.component, None);
    assert!(out.noted("2 knockout silkscreen text(s) kept as texts"));

    // KiCad: the text of the part in its footprint, the other one on the board.
    let own = out.footprint("J1").children("fp_text");
    let own: Vec<_> = own.filter(|t| t.str_at(1) == Some("OUT\nPUT")).collect();
    let on = own[0].child("layer").unwrap();
    assert_eq!(
        (on.str_at(0), on.str_at(1)),
        (Some("F.SilkS"), Some("knockout"))
    );
    let free: Vec<_> = out.tree.children("gr_text").collect();
    let on = free[0].child("layer").unwrap();
    assert_eq!(
        (on.str_at(0), on.str_at(1)),
        (Some("B.SilkS"), Some("knockout"))
    );
    let at = numbers(free[0], "at");
    assert!(near(at[0], -2.0) && near(at[1], 3.0), "{at:?}");
    assert_eq!(out.back.texts.iter().filter(|t| t.knockout).count(), 2);
}

#[test]
fn a_knockout_text_of_kicad_survives_circuit_json() {
    let first = through(2, knockout_board());
    let doc = board_neutral::convert(&first.back, &[]).unwrap();
    let written = dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&written.bytes).unwrap();
    let again = support::through_all(&elements);
    let knockouts = |board: &board_model::Board| {
        let mut found: Vec<_> = board
            .texts
            .iter()
            .filter(|t| t.knockout)
            .map(|t| (t.content.clone(), t.at, t.height, t.mirrored))
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0));
        found
    };
    let (before, after) = (knockouts(&first.back), knockouts(&again.back));
    assert_eq!((before.len(), after.len()), (2, 2));
    for (a, b) in before.iter().zip(&after) {
        assert_eq!((&a.0, a.3), (&b.0, b.3));
        // A document with no source board writes the height as the font size, so the capitals are
        // lower. `convert` picks the size: see the next test.
        let height = a.2 * tscircuit_json::SILK_CAPITAL;
        assert!(all_near(&[a.1.x, a.1.y, height], &[b.1.x, b.1.y, b.2]));
    }
    // A plain read still draws the letters, for the picture of the board.
    let plain = tscircuit_json::CircuitJson.read(&written.bytes).unwrap();
    assert!(plain.board.texts.is_empty() && !plain.board.graphics.is_empty());
}

/// `convert --to tscircuit` picks the font size at which the letters are as high as KiCad's, or as
/// long. An "H" 1 mm high is 0.5714 mm wide in KiCad (docs/kicad-text-metrics.md) and 0.468262 of
/// the font size in Circuit JSON, and it may be 9.5 percent longer (docs/neutral-format/adapters.md),
/// so the length sets the size: 1.33618 of the height, with capitals 0.905896 of it.
#[test]
fn a_knockout_text_does_not_grow_on_the_way_through_convert() {
    let first = through(
        2,
        json!([
            {"type":"pcb_silkscreen_text","layer":"top","text":"H","anchor_position":{"x":2,"y":3},"font_size":3,"is_knockout":true}
        ]),
    );
    let folder = std::env::temp_dir().join(format!("de-knockout-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (input, out) = (
        folder.join("board.kicad_pcb"),
        folder.join("board.circuit.json"),
    );
    let kicad = dutchman_board_format_kicad::encode(&first.doc, &Budget::default(), false).unwrap();
    std::fs::write(&input, &kicad.bytes).unwrap();
    let done = std::process::Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .arg("convert")
        .arg(&input)
        .args(["--to", "tscircuit", "--force", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{error}");
    let written = std::fs::read(&out).unwrap();
    std::fs::remove_dir_all(&folder).ok();
    let again = tscircuit_json::CircuitJson
        .read_design(&written, None)
        .unwrap();
    let [text] = again.board.texts.as_slice() else {
        panic!("{:?}", again.board.texts)
    };
    let [source] = first.back.texts.as_slice() else {
        panic!("{:?}", first.back.texts)
    };
    assert!(near(source.height, 2.033922));
    assert!((text.height - 1.842522).abs() < 0.005, "{}", text.height);
    assert!(text.knockout && near(text.at.x, 2.0) && near(text.at.y, 3.0));
}

/// A knockout text that we read from Circuit JSON has the letters of Circuit JSON, so it keeps its
/// font size when it is written again.
#[test]
fn a_knockout_text_of_circuit_json_keeps_its_size_through_convert() {
    let folder = std::env::temp_dir().join(format!("de-knockout-again-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let (input, out) = (
        folder.join("source.circuit.json"),
        folder.join("board.circuit.json"),
    );
    let mut source = knockout_board();
    source.as_array_mut().unwrap().insert(
        0,
        json!({"type":"pcb_board","center":{"x":0,"y":0},"width":20,"height":20}),
    );
    std::fs::write(&input, serde_json::to_vec(&source).unwrap()).unwrap();
    let done = std::process::Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
        .arg("convert")
        .arg(&input)
        .args(["--to", "tscircuit", "--force", "--out"])
        .arg(&out)
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{error}");
    let written: Vec<Value> = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
    std::fs::remove_dir_all(&folder).ok();
    let size = |content: &str| {
        let text = written
            .iter()
            .find(|e| e["type"] == "pcb_silkscreen_text" && e["text"] == content);
        text.unwrap()["font_size"].as_f64().unwrap()
    };
    assert!(near(size("OUT\nPUT"), 1.5) && near(size("IN"), 0.2));
}
