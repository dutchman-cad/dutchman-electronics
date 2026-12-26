#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![allow(clippy::panic)]
use board_model::{CopperItem, Hole, InputFormat, PadShape, Severity};
use eagle_brd::Eagle;

#[test]
fn offset_pads_keep_the_known_ring_hole_and_connectivity_on_both_faces() {
    let out = Eagle
        .read(include_bytes!("written-boards/offset-pads/offset-pads.brd"))
        .unwrap();
    assert_eq!(out.board.copper.len(), 2);
    for (item, (x, owner, turn)) in out
        .board
        .copper
        .iter()
        .zip([(8.0, "T", 180.0), (12.0, "B", -180.0)])
    {
        let CopperItem::Pad {
            at,
            size_x,
            size_y,
            shape,
            hole,
            plated,
            number,
            net,
            owner: actual_owner,
            rotation_deg,
            tented,
            ..
        } = item
        else {
            panic!("expected a drilled pad");
        };
        assert!((at.x - x).abs() < 0.001 && (at.y - 21.0).abs() < 0.001);
        assert!((size_x - 2.2).abs() < 0.001 && (size_y - 2.2).abs() < 0.001);
        assert_eq!(*shape, PadShape::Round);
        assert_eq!(*hole, Some(Hole::Round { diameter: 0.8 }));
        assert!(*plated);
        assert_eq!(number.as_deref(), Some("1"));
        assert_eq!(net.as_deref(), Some("N"));
        assert_eq!(actual_owner.as_deref(), Some(owner));
        assert_eq!(*tented, [Some(true); 2]);
        assert!((rotation_deg - turn).abs() < 0.001);
        assert!(out.notes.iter().any(|n| n.severity == Severity::Warning
            && n.message.starts_with(&format!("{owner}: offset pad 1"))
            && n.message
                .contains("extension, its direction, and its elongation")));
    }
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("unsupported pad shape offset")));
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
