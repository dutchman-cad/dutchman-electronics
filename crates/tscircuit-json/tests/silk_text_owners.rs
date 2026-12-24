//! The part and the fields of a Circuit JSON silkscreen text, with exact numbers.
//!
//! The elements are written by hand with the field names of
//! `third_party/circuit-json/src/pcb/pcb_silkscreen_text.ts`. The "L" of tscircuit's alphabet is
//! the path (0.07544, 0.270996), (0.07544, 0.94897), (0.526613, 0.94897) in a unit box, Y down,
//! with a pen of 0.09 of the font size.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{Graphic, InputFormat, Point, ReadOutcome, Severity};
use tscircuit_json::CircuitJson;

/// The part R1 (turned and away from the origin), two parts both named U1, and one without a
/// source component.
const PARTS: &str = r#"
{"type":"source_component","source_component_id":"s1","name":"R1"},
{"type":"source_component","source_component_id":"s2","name":"U1"},
{"type":"source_component","source_component_id":"s3","name":"U1"},
{"type":"pcb_component","pcb_component_id":"p1","source_component_id":"s1","center":{"x":10,"y":10},"rotation":90},
{"type":"pcb_component","pcb_component_id":"p2","source_component_id":"s2","center":{"x":-10,"y":0}},
{"type":"pcb_component","pcb_component_id":"p3","source_component_id":"s3","center":{"x":0,"y":-10}},
{"type":"pcb_component","pcb_component_id":"bare","center":{"x":0,"y":0}}"#;

/// Reads a 40 x 40 board with the parts and one "L" of 1 mm with its top left at (2, 3).
fn read(fields: &str) -> ReadOutcome {
    let json = format!(
        r#"[{{"type":"pcb_board","width":40,"height":40,"center":{{"x":0,"y":0}},"num_layers":2}},{PARTS},
        {{"type":"pcb_silkscreen_text","layer":"top","text":"L","font_size":1,
        "anchor_position":{{"x":2,"y":3}},"anchor_alignment":"top_left"{fields}}}]"#
    );
    CircuitJson.read(json.as_bytes()).unwrap()
}

/// The strokes, as ends, width, and owner.
fn strokes(o: &ReadOutcome) -> Vec<(Point, Point, f64, Option<&str>)> {
    o.board
        .graphics
        .iter()
        .map(|g| match g {
            Graphic::Line {
                from,
                to,
                width,
                owner,
                ..
            } => (*from, *to, *width, owner.as_deref()),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn near(p: Point, x: f64, y: f64) -> bool {
    (p.x - x).abs() < 0.001 && (p.y - y).abs() < 0.001
}

fn warned(o: &ReadOutcome, part: &str) -> bool {
    o.notes
        .iter()
        .any(|n| n.severity == Severity::Warning && n.message.contains(part))
}

/// Whether the "L" has its stem at `stem` and its foot ending at `foot`, from 2.955 down to
/// 2.277.
fn is_l(o: &ReadOutcome, stem: f64, foot: f64) -> bool {
    let s = strokes(o);
    s.len() == 2
        && near(s[0].0, stem, 2.955)
        && near(s[0].1, stem, 2.277)
        && near(s[1].0, stem, 2.277)
        && near(s[1].1, foot, 2.277)
        && s.iter().all(|l| (l.2 - 0.09).abs() < 0.001)
}

fn owners(o: &ReadOutcome) -> Vec<Option<&str>> {
    strokes(o).iter().map(|s| s.3).collect()
}

#[test]
fn a_text_belongs_to_its_part_and_is_not_moved() {
    let o = read(r#","pcb_component_id":"p1","font":"tscircuit2024""#);
    assert!(is_l(&o, 2.045, 2.496), "{:?}", strokes(&o));
    assert_eq!(owners(&o), [Some("R1"), Some("R1")]);
    assert!(!warned(&o, "silkscreen"), "{:?}", o.notes);
}

#[test]
fn an_empty_or_absent_name_is_no_part_and_no_note() {
    for fields in [
        "",
        r#","pcb_component_id":"""#,
        r#","pcb_component_id":null"#,
    ] {
        let o = read(fields);
        assert_eq!(owners(&o), [None, None], "{fields}");
        assert!(!warned(&o, "silkscreen"), "{:?}", o.notes);
    }
}

#[test]
fn a_name_without_a_part_is_noted_and_the_text_stays() {
    for (fields, note) in [
        (r#","pcb_component_id":"gone""#, "names no pcb_component"),
        (r#","pcb_component_id":7"#, "names no pcb_component"),
        (
            r#","pcb_component_id":"bare""#,
            "without a named source component",
        ),
    ] {
        let o = read(fields);
        assert!(is_l(&o, 2.045, 2.496), "{fields}");
        assert_eq!(owners(&o), [None, None], "{fields}");
        assert!(warned(&o, note), "{fields}: {:?}", o.notes);
    }
}

#[test]
fn parts_with_one_name_give_their_texts_that_name() {
    for id in ["p2", "p3"] {
        let o = read(&format!(r#","pcb_component_id":"{id}""#));
        assert_eq!(owners(&o), [Some("U1"), Some("U1")], "{id}");
    }
}

#[test]
fn a_text_without_letters_draws_nothing() {
    for content in ["", "   ", "\\n"] {
        for part in ["p1", "gone"] {
            let json = format!(
                r#"[{{"type":"pcb_board","width":40,"height":40}},{PARTS},
                {{"type":"pcb_silkscreen_text","layer":"top","text":"{content}",
                "pcb_component_id":"{part}","anchor_position":{{"x":0,"y":0}}}}]"#
            );
            let o = CircuitJson.read(json.as_bytes()).unwrap();
            assert!(o.board.graphics.is_empty(), "{content:?}");
            assert_eq!(warned(&o, "names no pcb_component"), part == "gone");
        }
    }
}

#[test]
fn is_mirrored_is_drawn_and_the_bottom_is_mirrored_without_it() {
    let mirrored = |o: &ReadOutcome| is_l(o, 1.955, 1.504);
    assert!(mirrored(&read(r#","is_mirrored":true"#)));
    assert!(is_l(&read(r#","is_mirrored":false"#), 2.045, 2.496));
    // The last "layer" wins.
    assert!(mirrored(&read(r#","layer":"bottom""#)));
    let stated = read(r#","layer":{"name":"bottom"},"is_mirrored":false"#);
    assert!(is_l(&stated, 2.045, 2.496), "{:?}", strokes(&stated));
}

#[test]
fn a_text_without_a_font_size_is_a_fifth_of_a_millimeter_high() {
    let json = r#"[{"type":"pcb_board","width":40,"height":40},
        {"type":"pcb_silkscreen_text","layer":"top","text":"L","anchor_position":{"x":0,"y":0}}]"#;
    let o = CircuitJson.read(json.as_bytes()).unwrap();
    let s = strokes(&o);
    assert_eq!(s.len(), 2);
    // The ink is 0.108 x 0.154 mm, centered on the anchor, with a pen of 0.018 mm.
    assert!(near(s[0].0, -0.045, 0.068), "{s:?}");
    assert!(near(s[1].1, 0.045, -0.068), "{s:?}");
    assert!((s[0].2 - 0.018).abs() < 0.001);
}

#[test]
fn fields_we_cannot_draw_as_given_are_noted() {
    for (fields, note) in [
        (r#","font":"arial""#, "a font other than tscircuit2024"),
        (r#","is_knockout":"yes""#, "is_knockout that is not"),
        (r#","font_size":"big""#, "font_size that is not a length"),
        (
            r#","anchor_alignment":"left""#,
            "not one of the nine anchors",
        ),
        (r#","ccw_rotation":"askew""#, "not a usable angle"),
        (r#","is_mirrored":1"#, "is_mirrored that is not"),
        (r#","layer":"inner1""#, "neither the top nor the bottom"),
    ] {
        let o = read(&format!(r#","pcb_component_id":"p1"{fields}"#));
        assert!(warned(&o, note), "{fields}: {:?}", o.notes);
        assert_eq!(owners(&o).first(), Some(&Some("R1")), "{fields}");
    }
    let knockout =
        read(r#","is_knockout":true,"knockout_padding":{"left":1,"right":1,"top":1,"bottom":1}"#);
    assert!(is_l(&knockout, 2.045, 2.496));
    assert!(knockout
        .notes
        .iter()
        .any(|n| n.message.contains("knockout silkscreen texts")));
    let padding = read(r#","knockout_padding":{"left":1,"right":1,"top":1,"bottom":1}"#);
    assert!(!warned(&padding, "silkscreen"), "{:?}", padding.notes);
}
