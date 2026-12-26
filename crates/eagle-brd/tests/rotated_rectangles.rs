#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#![allow(clippy::panic)]
use board_model::{Contour, Graphic, InputFormat, Point, Segment, Side};
use eagle_brd::Eagle;

fn starts(c: &Contour) -> Vec<Point> {
    c.segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            _ => panic!("expected a straight rectangle edge"),
        })
        .collect()
}

#[test]
fn rectangles_turn_about_their_midpoint_before_the_part_transform() {
    let out = Eagle
        .read(include_bytes!(
            "written-boards/rotated-rectangles/rotated-rectangles.brd"
        ))
        .unwrap();
    assert_eq!(out.board.graphics.len(), 6);
    let expected = [
        [(4.0, 1.0), (4.0, 5.0), (2.0, 5.0), (2.0, 1.0)],
        [(5.0, 4.0), (1.0, 4.0), (1.0, 2.0), (5.0, 2.0)],
        [(2.0, 5.0), (2.0, 1.0), (4.0, 1.0), (4.0, 5.0)],
        [
            (2.292893, 0.878680),
            (5.121320, 3.707107),
            (3.707107, 5.121320),
            (0.878680, 2.292893),
        ],
        [(9.0, 24.0), (5.0, 24.0), (5.0, 22.0), (9.0, 22.0)],
        [(11.0, 24.0), (15.0, 24.0), (15.0, 22.0), (11.0, 22.0)],
    ];
    for (i, (graphic, corners)) in out.board.graphics.iter().zip(expected).enumerate() {
        let Graphic::Area {
            layer,
            contour,
            holes,
            owner,
        } = graphic
        else {
            panic!("expected a filled rectangle");
        };
        assert!(holes.is_empty());
        let pts = starts(contour);
        assert_eq!(pts.len(), 4);
        for (p, (x, y)) in pts.iter().zip(corners) {
            assert!((p.x - x).abs() < 0.001 && (p.y - y).abs() < 0.001);
        }
        let twice_area: f64 = pts
            .iter()
            .zip(pts.iter().cycle().skip(1))
            .take(4)
            .map(|(p, q)| p.x * q.y - q.x * p.y)
            .sum();
        assert!((twice_area.abs() / 2.0 - 8.0).abs() < 0.001);
        let side = if i == 5 { Side::Bottom } else { Side::Top };
        assert_eq!(out.board.layers[*layer].side, Some(side));
        assert_eq!(
            owner.as_deref(),
            match i {
                4 => Some("T"),
                5 => Some("B"),
                _ => None,
            }
        );
    }
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("rectangle") && n.message.contains("omitted")));
}

#[test]
fn unturned_rectangles_keep_their_path_and_mask_uses_the_same_pivot() {
    let xml = r#"<eagle version="9"><drawing><board><plain><rectangle x1="1" y1="2" x2="5" y2="4" layer="21"/><rectangle x1="1" y1="2" x2="5" y2="4" layer="29" rot="R90"/></plain></board></drawing></eagle>"#;
    let out = Eagle.read(xml.as_bytes()).unwrap();
    let Graphic::Area { contour, .. } = &out.board.graphics[0] else {
        panic!("expected a fill")
    };
    assert_eq!(
        starts(contour),
        [(1.0, 2.0), (5.0, 2.0), (5.0, 4.0), (1.0, 4.0)].map(|(x, y)| Point { x, y })
    );
    assert_eq!(out.board.mask_openings.len(), 1);
    let corners = starts(&out.board.mask_openings[0].contour);
    assert_eq!(corners.len(), 4);
    for (p, (x, y)) in corners
        .iter()
        .zip([(4.0, 1.0), (4.0, 5.0), (2.0, 5.0), (2.0, 1.0)])
    {
        assert!((p.x - x).abs() < 0.001 && (p.y - y).abs() < 0.001);
    }
}

#[test]
fn invalid_turns_are_counted_and_do_not_draw_unrotated_shapes() {
    for rotation in ["RNaN", "Rinf", "bad", "R100001", "MR90"] {
        let xml = format!(
            r#"<eagle version="9"><drawing><board><plain><rectangle x1="1" y1="2" x2="5" y2="4" layer="21" rot="{rotation}"/></plain></board></drawing></eagle>"#
        );
        let out = Eagle.read(xml.as_bytes()).unwrap();
        assert!(out.board.graphics.is_empty());
        assert!(out
            .notes
            .iter()
            .any(|n| n.message.contains("rectangle turn")));
    }
}
