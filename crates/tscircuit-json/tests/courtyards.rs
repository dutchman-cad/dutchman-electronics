//! Courtyards are listed, left out of a plain read, and read by a layer mapping.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{
    DrawnAs, Graphic, InputFormat, LayerMap, LayerPurpose, Point, ReadOutcome, Severity,
};
use tscircuit_json::CircuitJson;

const SWEEP: &[u8] = include_bytes!("boards/feature-sweep/feature-sweep.circuit.json");
const PARTS: &[u8] = include_bytes!("boards/components.circuit.json");

fn mapped(board: &[u8], map: &str) -> ReadOutcome {
    CircuitJson
        .read_mapped(board, &LayerMap::parse(map).unwrap())
        .unwrap()
}

/// The lines on a layer, each with its owner.
fn lines<'a>(out: &'a ReadOutcome, name: &str) -> Vec<(Point, Point, Option<&'a str>)> {
    out.board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Line {
                layer,
                from,
                to,
                owner,
                ..
            } if out.board.layers[*layer].name == name => Some((*from, *to, owner.as_deref())),
            _ => None,
        })
        .collect()
}

/// `[min x, min y, max x, max y]` of the lines' ends.
fn bounds<'a>(lines: impl Iterator<Item = &'a (Point, Point, Option<&'a str>)>) -> [f64; 4] {
    lines.flat_map(|(a, b, _)| [a, b]).fold(
        [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
        |[x0, y0, x1, y1], p| [x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)],
    )
}

fn near(actual: [f64; 4], expected: [f64; 4]) {
    for (a, e) in actual.iter().zip(expected) {
        assert!((a - e).abs() < 0.001, "{actual:?} != {expected:?}");
    }
}

fn courtyard_note(out: &ReadOutcome) -> Option<&str> {
    out.notes
        .iter()
        .find(|n| n.severity == Severity::Dropped && n.message.contains("courtyards"))
        .map(|n| n.message.as_str())
}

#[test]
fn a_plain_read_lists_courtyards_and_leaves_them_out() {
    let plain = CircuitJson.read(SWEEP).unwrap();
    assert!(plain
        .board
        .layers
        .iter()
        .all(|l| l.purpose != Some(LayerPurpose::Courtyard)));
    assert!(courtyard_note(&plain).unwrap().starts_with("2 "));
    let listed = CircuitJson.layers(SWEEP).unwrap();
    let row = listed.iter().find(|l| l.name == "courtyard-top").unwrap();
    assert_eq!(row.drawn_as, DrawnAs::LeftOut);
    assert_eq!(row.purpose, Some(LayerPurpose::Courtyard));
    assert_eq!((row.counts.lines, row.counts.arcs), (4, 1));
    assert!(listed.iter().all(|l| l.name != "courtyard-bottom"));
}

#[test]
fn a_purpose_mapping_reads_the_written_rectangle_and_circle() {
    // README.txt: courtyard 8 x 6 at (-30,-15), courtyard circle radius 3 at (-15,-15).
    let out = mapped(SWEEP, "purpose:CourtyardTop=silkscreen-top");
    let rect = lines(&out, "courtyard-top");
    assert_eq!(rect.len(), 4);
    near(bounds(rect.iter()), [-34.0, -18.0, -26.0, -12.0]);
    let arcs: Vec<_> = out
        .board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Arc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } if out.board.layers[*layer].name == "courtyard-top" => {
                Some([center.x, center.y, *radius, end_deg - start_deg])
            }
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 1);
    near(arcs[0], [-15.0, -15.0, 3.0, 360.0]);
    assert_eq!(courtyard_note(&out), None);
}

#[test]
fn outlines_belong_to_their_parts() {
    // The expected numbers are the courtyard elements of components.circuit.json.
    let top = mapped(PARTS, "courtyard-top=silkscreen-top");
    let all = lines(&top, "courtyard-top");
    assert_eq!(all.len(), 24);
    let of = |name: &str| bounds(all.iter().filter(move |l| l.2 == Some(name)));
    // A rectangle 3.36 x 1.9 at (-20, 0), turned 90 degrees.
    near(of("C1"), [-20.95, -1.68, -19.05, 1.68]);
    // A point outline with repeated points.
    near(of("U1"), [-2.9, 2.2275, 2.9, 7.7725]);
    assert_eq!(all.iter().filter(|l| l.2 == Some("U1")).count(), 8);
    assert!(lines(&top, "courtyard-bottom").is_empty());
    assert!(courtyard_note(&top).unwrap().starts_with("1 "));

    let bottom = mapped(PARTS, "courtyard-bottom=silkscreen-bottom");
    let r2 = lines(&bottom, "courtyard-bottom");
    assert_eq!(r2.len(), 4);
    assert!(r2.iter().all(|l| l.2 == Some("R2")));
    near(bounds(r2.iter()), [-1.48, -12.73, 1.48, -11.27]);
    assert!(courtyard_note(&bottom).unwrap().starts_with("5 "));
}

#[test]
fn unusable_courtyards_stay_counted() {
    let board = br#"[
        {"type":"pcb_board","width":10,"height":10},
        {"type":"pcb_courtyard_rect","layer":"top","center":{"x":0,"y":0},"width":2,"height":2},
        {"type":"pcb_courtyard_rect","layer":"top","width":-1,"height":2},
        {"type":"pcb_courtyard_circle","layer":"top","radius":1},
        {"type":"pcb_courtyard_outline","layer":"top","outline":[{"x":0,"y":0},{"x":0,"y":0}]}
    ]"#;
    let out = mapped(board, "courtyard-top=silkscreen-top");
    assert_eq!(lines(&out, "courtyard-top").len(), 4);
    assert!(courtyard_note(&out).unwrap().starts_with("3 "));
}

#[test]
fn an_outline_of_two_points_is_one_line() {
    // Our writer gives each straight courtyard drawing as such an outline.
    let board = br#"[
        {"type":"pcb_board","width":10,"height":10},
        {"type":"pcb_courtyard_outline","layer":"top","outline":[{"x":-2,"y":1},{"x":2,"y":1}]}
    ]"#;
    let out = mapped(board, "courtyard-top=silkscreen-top");
    let all = lines(&out, "courtyard-top");
    assert_eq!(all.len(), 1);
    near(bounds(all.iter()), [-2.0, 1.0, 2.0, 1.0]);
    assert_eq!(courtyard_note(&out), None);
}
