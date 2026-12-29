#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! We check the mirror and rotation order described in docs/tscircuit.md.

use board_model::{Graphic, InputFormat, Point, ReadOutcome};

fn with(element: &str) -> ReadOutcome {
    let json = format!(
        r#"[{{"type":"pcb_board","pcb_board_id":"b","center":{{"x":0,"y":0}},"width":10,"height":10,"thickness":1.6,"num_layers":2}}, {element}]"#
    );
    tscircuit_json::CircuitJson.read(json.as_bytes()).unwrap()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

/// A bottom silkscreen text is the top text mirrored left to right about its anchor, then turned
/// `ccw_rotation` about the anchor; a bottom silkscreen line is not mirrored a second time.
#[test]
fn bottom_silkscreen_text_is_mirrored_about_its_anchor_and_turned_with_it() {
    let text = |layer: &str, turn: u32| {
        format!(
            r#"{{"type":"pcb_silkscreen_text","layer":"{layer}","text":"LR","font_size":1,"anchor_position":{{"x":2,"y":3}},"ccw_rotation":{turn}}}"#
        )
    };
    let lines = |o: &ReadOutcome| -> Vec<(Point, Point)> {
        o.board
            .graphics
            .iter()
            .filter_map(|g| match g {
                Graphic::Line { from, to, .. } => Some((*from, *to)),
                _ => None,
            })
            .collect()
    };
    let top = lines(&with(&text("top", 0)));
    let bottom = lines(&with(&text("bottom", 0)));
    let turned = lines(&with(&text("bottom", 90)));
    assert!(!top.is_empty() && top.len() == bottom.len() && top.len() == turned.len());
    for (((tf, tt), (bf, bt)), (rf, rt)) in top.iter().zip(&bottom).zip(&turned) {
        // Mirrored about the vertical line through the anchor (x = 2), Y unchanged.
        assert!(
            close(bf.x, 4.0 - tf.x) && close(bf.y, tf.y),
            "{bf:?} {tf:?}"
        );
        assert!(
            close(bt.x, 4.0 - tt.x) && close(bt.y, tt.y),
            "{bt:?} {tt:?}"
        );
        // A quarter turn counter-clockwise about the anchor (2, 3): (dx, dy) becomes (-dy, dx).
        assert!(
            close(rf.x, 2.0 - (bf.y - 3.0)) && close(rf.y, 3.0 + (bf.x - 2.0)),
            "{rf:?} {bf:?}"
        );
        assert!(
            close(rt.x, 2.0 - (bt.y - 3.0)) && close(rt.y, 3.0 + (bt.x - 2.0)),
            "{rt:?} {bt:?}"
        );
    }
    // Lines on the bottom silkscreen keep their coordinates.
    let o = with(
        r#"{"type":"pcb_silkscreen_line","layer":"bottom","x1":1,"y1":2,"x2":3,"y2":5,"stroke_width":0.1}"#,
    );
    let l = lines(&o);
    assert_eq!(l.len(), 1);
    let (from, to) = l[0];
    assert!(close(from.x, 1.0) && close(from.y, 2.0), "{from:?}");
    assert!(close(to.x, 3.0) && close(to.y, 5.0), "{to:?}");
}
