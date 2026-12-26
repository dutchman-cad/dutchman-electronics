#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![allow(clippy::panic)]
use board_model::{Contour, CopperItem, Hole, InputFormat, PadShape, Segment};
use eagle_brd::Eagle;

#[test]
fn offset_pads_reach_from_the_hole_along_their_own_x_axis() {
    let out = Eagle
        .read(include_bytes!("written-boards/offset-pads/offset-pads.brd"))
        .unwrap();
    assert_eq!(out.board.copper.len(), 2);
    for (item, (x, owner, left, right)) in out
        .board
        .copper
        .iter()
        .zip([(8.0, "T", 4.7, 9.1), (12.0, "B", 10.9, 15.3)])
    {
        let CopperItem::PolygonPad {
            at,
            shapes,
            hole,
            plated,
            number,
            net,
            owner: actual_owner,
            tented,
            ..
        } = item
        else {
            panic!("expected an outlined pad");
        };
        assert!((at.x - x).abs() < 0.001 && (at.y - 21.0).abs() < 0.001);
        assert_eq!(shapes.len(), 1);
        let [x0, y0, x1, y1] = bounds(&shapes[0]);
        assert!((x0 - left).abs() < 0.001 && (x1 - right).abs() < 0.001);
        assert!((y0 - 19.9).abs() < 0.001 && (y1 - 22.1).abs() < 0.001);
        assert_eq!(*hole, Some(Hole::Round { diameter: 0.8 }));
        assert!(*plated);
        assert_eq!(number.as_deref(), Some("1"));
        assert_eq!(net.as_deref(), Some("N"));
        assert_eq!(actual_owner.as_deref(), Some(owner));
        assert_eq!(*tented, [Some(true); 2]);
    }
    assert!(!out.notes.iter().any(|n| n.message.contains("offset")));
}

#[test]
fn the_boards_own_offset_rule_sets_the_length() {
    let source = include_str!("written-boards/offset-pads/offset-pads.brd");
    let xml = source.replace(
        r#"name="psElongationOffset" value="100""#,
        r#"name="psElongationOffset" value="50""#,
    );
    let out = Eagle.read(xml.as_bytes()).unwrap();
    let CopperItem::PolygonPad { shapes, .. } = &out.board.copper[1] else {
        panic!("expected an outlined pad");
    };
    let [x0, _, x1, _] = bounds(&shapes[0]);
    assert!((x0 - 10.9).abs() < 0.001 && (x1 - 14.2).abs() < 0.001);
}

#[test]
fn an_offset_rule_of_zero_leaves_a_round_pad() {
    let source = include_str!("written-boards/offset-pads/offset-pads.brd");
    let xml = source.replace(
        r#"name="psElongationOffset" value="100""#,
        r#"name="psElongationOffset" value="0""#,
    );
    let out = Eagle.read(xml.as_bytes()).unwrap();
    assert!(out.board.copper.iter().all(|item| matches!(
        item,
        CopperItem::Pad {
            shape: PadShape::Round,
            ..
        }
    )));
}

/// The box around a stadium: the ends of its straight sides and the extremes of its arcs.
fn bounds(c: &Contour) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |x: f64, y: f64| {
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    };
    for s in &c.segments {
        match *s {
            Segment::Line { from, to } => {
                add(from.x, from.y);
                add(to.x, to.y);
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                for step in 0..=90 {
                    let a = start_deg + (end_deg - start_deg) * f64::from(step) / 90.0;
                    let (sin, cos) = a.to_radians().sin_cos();
                    add(center.x + radius * cos, center.y + radius * sin);
                }
            }
        }
    }
    b
}

#[test]
fn other_pad_shapes_keep_their_geometry_and_have_no_offset_warning() {
    let source = include_str!("written-boards/offset-pads/offset-pads.brd");
    for (name, expected, width) in [
        ("round", PadShape::Round, 2.2),
        ("long", PadShape::Oval, 4.4),
    ] {
        let xml = source.replace("shape=\"offset\"", &format!("shape=\"{name}\""));
        let out = Eagle.read(xml.as_bytes()).unwrap();
        assert_eq!(out.board.copper.len(), 2);
        assert!(!out.notes.iter().any(|n| n.message.contains("offset pad")));
        for item in &out.board.copper {
            let CopperItem::Pad {
                shape,
                size_x,
                size_y,
                ..
            } = item
            else {
                panic!("expected a pad");
            };
            assert_eq!(*shape, expected);
            assert!((size_x - width).abs() < 0.001);
            assert!((size_y - 2.2).abs() < 0.001);
        }
    }
}
