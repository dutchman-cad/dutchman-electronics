use board_model::{
    Board, Contour, CopperItem, Graphic, Layer, LayerKind, PadShape, Point, Segment, Side,
};
use serde_json::Value;

use super::*;

mod joined_outlines;
mod path_budget;

/// [`super::overlays`] for a board with no embedded fonts.
fn overlays(board: &Board, thickness: f64, board_part: &str) -> (Vec<Value>, Vec<Value>) {
    super::overlays(board, &[], thickness, board_part, Copper::Outer)
}

/// [`super::overlays_within`] for a board with no embedded fonts.
fn overlays_within(
    board: &Board,
    thickness: f64,
    board_part: &str,
    text_budget: usize,
    hole_budget: usize,
    face_budget: usize,
) -> (Vec<Value>, Vec<Value>) {
    super::overlays_within(
        board,
        &[],
        thickness,
        board_part,
        Copper::Outer,
        text_budget,
        hole_budget,
        face_budget,
    )
}

fn p(x: f64, y: f64) -> Point {
    Point { x, y }
}

fn layers() -> Vec<Layer> {
    let l = |name: &str, kind, side| Layer {
        name: name.into(),
        kind,
        side,
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    };
    vec![
        l("Top Layer", LayerKind::Copper, Some(Side::Top)),
        l("Bottom Layer", LayerKind::Copper, Some(Side::Bottom)),
        l("Multi-Layer", LayerKind::Copper, None),
        l("Top Overlay", LayerKind::Silkscreen, Some(Side::Top)),
        l("Mid Layer 1", LayerKind::Copper, None),
        l("Mechanical 1", LayerKind::Other, None),
    ]
}

fn board(copper: Vec<CopperItem>, graphics: Vec<Graphic>) -> Board {
    Board {
        layers: layers(),
        copper,
        graphics,
        ..Board::default()
    }
}

/// The area enclosed by one package ring (shoelace), positive when counter-clockwise.
fn ring_area(ring: &Value) -> f64 {
    let pts: Vec<(f64, f64)> = ring
        .as_array()
        .unwrap()
        .iter()
        .map(|q| (q[0].as_f64().unwrap(), q[1].as_f64().unwrap()))
        .collect();
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        / 2.0
}

/// The net area of an overlay: outer rings minus holes.
fn area(o: &Value) -> f64 {
    o["areas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            let outer = ring_area(&a["outer"]);
            assert!(outer > 0.0, "outer rings run counter-clockwise");
            let holes: f64 = a["holes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|h| {
                    let h = ring_area(h);
                    assert!(h < 0.0, "holes run clockwise");
                    h
                })
                .sum();
            outer + holes
        })
        .sum()
}

fn named<'a>(list: &'a [Value], name: &str) -> &'a Value {
    list.iter()
        .find(|o| o["name"] == name)
        .unwrap_or_else(|| panic!("no overlay {name} in {list:?}"))
}

/// A mask or silkscreen as one overlay: the part over bare laminate (`name`) with the part over
/// copper (`name` and " over copper") added to its areas. The two never overlap.
fn whole(list: &[Value], name: &str) -> Value {
    let mut all = list.iter().find(|o| o["name"] == name).cloned();
    let over = format!("{name} over copper");
    if let Some(c) = list.iter().find(|o| o["name"] == over.as_str()) {
        match all.as_mut() {
            Some(a) => {
                let more = c["areas"].as_array().unwrap().clone();
                a["areas"].as_array_mut().unwrap().extend(more);
            }
            None => all = Some(c.clone()),
        }
    }
    all.unwrap_or_else(|| panic!("no overlay {name} in {list:?}"))
}

fn track(layer: usize, from: Point, to: Point, width: f64) -> CopperItem {
    CopperItem::Track {
        layer,
        from,
        to,
        width,
        net: None,
    }
}

fn square(x0: f64, y0: f64, x1: f64, y1: f64) -> board_model::Contour {
    let c = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)];
    board_model::Contour {
        segments: c
            .iter()
            .zip(c.iter().cycle().skip(1))
            .map(|(a, b)| board_model::Segment::Line {
                from: p(a.0, a.1),
                to: p(b.0, b.1),
            })
            .collect(),
    }
}

#[test]
fn the_mask_is_the_outline_less_cutouts_openings_and_drills() {
    // A 20 x 10 board (200 mm2) with a 2 x 2 cutout (4 mm2) and, on the top, a bare 1 x 1 SMD
    // pad and a via of 1 mm across with a 0.5 mm drill. The mask lies over all copper, so the
    // via, which is tented, takes nothing from it. The pad's opening is grown by the default
    // mask expansion of 0.1 mm on each side: (1 + 2 * 0.1)^2 = 1.2^2 = 1.44 mm2.
    // Top mask: 200 - 4 - 1.44 = 194.56. Bottom: no pad, so 200 - 4 = 196.
    let mut b = board(
        vec![
            CopperItem::Pad {
                number: None,
                net: None,
                inner: Vec::new(),
                bottom: None,
                layer: 0,
                at: p(5.0, 5.0),
                shape: PadShape::Rectangle,
                size_x: 1.0,
                size_y: 1.0,
                rotation_deg: 0.0,
                hole: None,
                plated: false,
                owner: None,
                tented: [None, None],
                mask_expansion: [None, None],
            },
            CopperItem::Via {
                protection: Default::default(),
                net: None,
                at: p(15.0, 5.0),
                diameter: 1.0,
                drill: 0.5,
                tented: [Some(true), Some(true)],
                mask_expansion: [None, None],
                layers: None,
            },
        ],
        vec![],
    );
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    b.outline.cutouts = vec![square(8.0, 4.0, 10.0, 6.0)];
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    let top = &whole(&list, "Solder mask top");
    let bottom = &whole(&list, "Solder mask bottom");
    let on_laminate = named(&list, "Solder mask top");
    let on_copper = named(&list, "Solder mask top over copper");
    assert_eq!(on_laminate["kind"], "mask");
    assert_eq!(on_copper["kind"], "mask");
    // The coat is 0.010 thick. Over bare laminate it starts on the laminate's top, T + 0.005 =
    // 1.605. Over the tented via's copper its top is 0.010 above the copper's top (T + 0.045) and
    // it stands from the laminate's top round the copper, so 0.045 - 0.005 = 0.040 thick.
    assert_eq!(on_laminate["z"], 1.605);
    assert_eq!(on_copper["z"], 1.605);
    assert_eq!(on_laminate["thickness"], 0.01);
    assert_eq!(on_copper["thickness"], 0.04);
    // The board file gives no mask opacity, so the default, the same on both parts.
    assert_eq!(on_laminate["opacity"], 0.75);
    assert_eq!(on_copper["opacity"], 0.75);
    assert_eq!(on_laminate["color"], "#1f5f3a");
    assert_eq!(on_copper["color"], "#1f5f3a");
    // Bottom mask over laminate: z = 0 - 0.005 = -0.005; the via's copper reaches that face too,
    // under a coat from -0.035.
    assert_eq!(named(&list, "Solder mask bottom")["z"], -0.005);
    assert_eq!(named(&list, "Solder mask bottom over copper")["z"], -0.005);
    // A tented via's cap covers its drill, so the part over copper is the whole 1 mm disc and the
    // 0.010 skirt of coat round it: pi * 0.51^2 = 0.817 mm2 (drawn as a polygon, so a little
    // less). The two parts together are the whole mask, no area twice.
    let ring = PI * 0.51 * 0.51;
    assert!((area(on_copper) - ring).abs() < 0.02, "{}", area(on_copper));
    assert!((area(top) - 194.56).abs() < 1e-3, "{}", area(top));
    assert!(
        (area(on_laminate) + area(on_copper) - area(top)).abs() < 1e-9,
        "no area counted twice"
    );
    assert!((area(bottom) - 196.0).abs() < 1e-3, "{}", area(bottom));
    // Three holes in the mask over laminate: the cutout, the pad's opening and the via's disc with
    // its skirt.
    assert_eq!(
        on_laminate["areas"][0]["holes"].as_array().unwrap().len(),
        3
    );
}

#[test]
fn pads_on_the_bottom_only_open_the_bottom_mask() {
    // A 20 x 10 board (200 mm2) and one bare 1 x 1 SMD pad on Bottom Layer: the top mask is
    // whole (200), the bottom mask has the pad's opening, grown by the default mask expansion of
    // 0.1 mm a side: 1.2^2 = 1.44 mm2, so 200 - 1.44 = 198.56.
    let mut b = board(
        vec![CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            bottom: None,
            layer: 1,
            at: p(5.0, 5.0),
            shape: PadShape::Rectangle,
            size_x: 1.0,
            size_y: 1.0,
            rotation_deg: 0.0,
            hole: None,
            plated: false,
            owner: None,
            tented: [None, None],
            mask_expansion: [None, None],
        }],
        vec![],
    );
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    let top = &whole(&list, "Solder mask top");
    let bottom = &whole(&list, "Solder mask bottom");
    assert!((area(top) - 200.0).abs() < 1e-6, "{}", area(top));
    assert!(top["areas"][0]["holes"].as_array().unwrap().is_empty());
    assert!((area(bottom) - 198.56).abs() < 1e-5, "{}", area(bottom));
    assert_eq!(bottom["areas"][0]["holes"].as_array().unwrap().len(), 1);
}

#[test]
fn cutouts_past_the_cap_are_counted_not_united() {
    let mut b = board(vec![], vec![]);
    b.outline.outer = square(0.0, 0.0, 10.0, 10.0);
    b.outline.cutouts = vec![square(1.0, 1.0, 2.0, 2.0); MAX_ITEMS + 3];
    let (outline, cuts, bad, over) = mask_outline(&b, false, &Geometry::for_format(false, false));
    assert!(outline.is_some());
    assert_eq!((cuts.polygons.len(), bad, over), (MAX_ITEMS, 0, 3));
}

#[test]
fn an_outline_that_cannot_be_drawn_is_a_dropped_note_and_no_mask() {
    let mut b = board(vec![], vec![]);
    // A line of no area.
    b.outline.outer = square(0.0, 0.0, 10.0, 0.0);
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(list.iter().all(|o| o["kind"] != "mask"));
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["severity"], "Dropped");
    assert!(notes[0]["message"]
        .as_str()
        .unwrap()
        .contains("solder mask"));
    // A cutout that cannot be drawn is counted, and the mask still comes.
    let mut b = board(vec![], vec![]);
    b.outline.outer = square(0.0, 0.0, 10.0, 10.0);
    b.outline.cutouts = vec![square(1.0, 1.0, 2.0, 1.0)];
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!((area(&whole(&list, "Solder mask top")) - 100.0).abs() < 1e-6);
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0]["severity"], "Dropped");
}

#[test]
fn a_track_is_a_stroke_with_round_ends_on_its_face() {
    // one-track's numbers: (10, 15) to (20, 15), 0.5 wide, on Top Layer.
    let (list, notes) = overlays(
        &board(vec![track(0, p(10.0, 15.0), p(20.0, 15.0), 0.5)], vec![]),
        1.6,
        "Board",
    );
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(list.len(), 1);
    let o = &list[0];
    assert_eq!(o["name"], "Copper top");
    assert_eq!(o["part"], "Board");
    assert_eq!(o["kind"], "copper");
    assert!(o.get("finish").is_none());
    assert_eq!(o["side"], "top");
    // Copper z = T + 0 = 1.6; its thickness is 0.035.
    assert_eq!(o["z"], 1.6);
    assert_eq!(o["thickness"], 0.035);
    // 10 x 0.5 plus two half circles of radius 0.25; the polyline loses at most 0.02 mm a side.
    let exact = 5.0 + PI * 0.25 * 0.25;
    assert!(area(o) < exact && area(o) > exact - 0.01, "{}", area(o));
}

#[test]
fn a_bottom_track_is_drawn_below_the_board() {
    let (list, _) = overlays(
        &board(vec![track(1, p(10.0, 15.0), p(20.0, 15.0), 0.5)], vec![]),
        1.6,
        "Board",
    );
    let o = named(&list, "Copper bottom");
    // Bottom copper z = 0 - 0 = 0, extruded down.
    assert_eq!(o["z"], 0.0);
    assert_eq!(o["side"], "bottom");
}

#[test]
fn a_via_is_a_tented_disc_on_both_faces() {
    // one-via's numbers: diameter 1, hole 0.5. Vias are drawn tented: the copper is the whole
    // disc, with no hole, and the mask lies over it.
    let via = CopperItem::Via {
        protection: Default::default(),
        net: None,
        at: p(25.0, 15.0),
        diameter: 1.0,
        drill: 0.5,
        tented: [None, None],
        mask_expansion: [None, None],
        layers: None,
    };
    let mut b = board(vec![via], vec![]);
    b.outline.outer = square(0.0, 0.0, 50.0, 30.0);
    let (list, _) = overlays(&b, 1.6, "Board");
    let disc = PI * 0.25;
    for side in ["top", "bottom"] {
        let o = named(&list, &format!("Copper {side}"));
        assert_eq!(o["areas"].as_array().unwrap().len(), 1);
        assert_eq!(o["areas"][0]["holes"].as_array().unwrap().len(), 0);
        assert!(covers(o, 25.0, 15.0), "{side}: no copper over the drill");
        assert!((area(o) - disc).abs() < 0.01, "{side}: {}", area(o));
        let mask = &whole(&list, &format!("Solder mask {side}"));
        assert!(covers(mask, 25.0, 15.0), "{side}: no mask over the via");
    }
}

#[test]
fn a_plated_pad_is_bare_copper_on_both_faces_with_its_hole() {
    // one-plated-pad's numbers: round 2 x 2, hole 1, on Multi-Layer.
    let pad = CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 2,
        at: p(25.0, 15.0),
        shape: PadShape::Round,
        size_x: 2.0,
        size_y: 2.0,
        rotation_deg: 0.0,
        hole: Some(board_model::Hole::Round { diameter: 1.0 }),
        plated: true,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let (list, _) = overlays(&board(vec![pad], vec![]), 1.6, "Board");
    let ring = PI * (1.0 - 0.25);
    for name in ["Finish top", "Finish bottom"] {
        let o = named(&list, name);
        assert_eq!(o["finish"], "bare");
        // A pad's drill stays open, unlike a via's.
        assert!(!covers(o, 25.0, 15.0), "{name}: copper over the hole");
        assert!((area(o) - ring).abs() < 0.02, "{name}: {}", area(o));
    }
}

#[test]
fn copper_is_one_unit_and_the_finish_follows_the_opening() {
    // A track running into the middle of a 2 x 2 square pad: its last 1 mm is under the pad.
    let pad = CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(10.0, 0.0),
        shape: PadShape::Rectangle,
        size_x: 2.0,
        size_y: 2.0,
        rotation_deg: 0.0,
        hole: None,
        plated: false,
        owner: Some("R1".into()),
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let (list, _) = overlays(
        &board(vec![track(0, p(0.0, 0.0), p(10.0, 0.0), 0.5), pad], vec![]),
        1.6,
        "Board",
    );
    // The finish is the copper inside the opening, the pad grown by 0.1 mm: the pad (4 mm2) and
    // the 0.1 mm of track just outside it, 0.1 * 0.5 = 0.05 mm2.
    let finish = named(&list, "Finish top");
    assert!((area(finish) - 4.05).abs() < 1e-6, "{}", area(finish));
    // All copper in one: the track from x = 0 (with its round end) to the pad's edge at x = 9,
    // and the pad.
    let copper = area(named(&list, "Copper top"));
    let exact = 9.0 * 0.5 + PI * 0.25 * 0.25 / 2.0 + 4.0;
    assert!(copper < exact && copper > exact - 0.01, "{copper}");
}

#[test]
fn a_rotated_rectangle_pad_keeps_its_area() {
    let pad = CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(25.0, 15.0),
        shape: PadShape::Rectangle,
        size_x: 2.0,
        size_y: 1.0,
        rotation_deg: 30.0,
        hole: None,
        plated: false,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let (list, _) = overlays(&board(vec![pad], vec![]), 1.6, "Board");
    let o = named(&list, "Finish top");
    assert!((area(o) - 2.0).abs() < 1e-6);
    // one-rotated-pad: a corner at (25, 15) + rot30(1, 0.5).
    let (s, c) = 30f64.to_radians().sin_cos();
    let corner = [25.0 + c - 0.5 * s, 15.0 + s + 0.5 * c];
    let found = o["areas"][0]["outer"].as_array().unwrap().iter().any(|q| {
        (q[0].as_f64().unwrap() - corner[0]).abs() < 1e-6
            && (q[1].as_f64().unwrap() - corner[1]).abs() < 1e-6
    });
    assert!(found);
}

#[test]
fn touching_items_become_one_area() {
    let (list, _) = overlays(
        &board(
            vec![
                track(0, p(0.0, 0.0), p(10.0, 0.0), 0.5),
                track(0, p(10.0, 0.0), p(10.0, 10.0), 0.5),
            ],
            vec![],
        ),
        1.6,
        "Board",
    );
    assert_eq!(list[0]["areas"].as_array().unwrap().len(), 1);
}

#[test]
fn silkscreen_lines_and_arcs_are_drawn_and_other_layers_are_noted() {
    let graphics = vec![
        // one-overlay-line's numbers.
        Graphic::Line {
            layer: 3,
            from: p(10.0, 10.0),
            to: p(20.0, 10.0),
            width: 0.2,
            owner: None,
        },
        Graphic::Arc {
            layer: 3,
            center: p(30.0, 15.0),
            radius: 2.0,
            start_deg: 0.0,
            end_deg: 360.0,
            width: 0.2,
            owner: None,
        },
        Graphic::Line {
            layer: 5,
            from: p(0.0, 0.0),
            to: p(1.0, 0.0),
            width: 0.1,
            owner: None,
        },
    ];
    let (list, notes) = overlays(&board(vec![], graphics), 1.6, "Board");
    let o = &whole(&list, "Silkscreen top");
    assert_eq!(o["kind"], "silkscreen");
    assert!(o.get("finish").is_none());
    // No copper here, so the ink lies on the mask coat over bare laminate: from T + 0.005 + 0.010
    // = 1.615, 0.015 thick.
    assert_eq!(o["z"], 1.615);
    assert_eq!(o["thickness"], 0.015);
    // The line, and a ring of width 0.2 around radius 2 (with a hole).
    let exact = 10.0 * 0.2 + PI * 0.01 + 2.0 * PI * 2.0 * 0.2;
    assert!((area(o) - exact).abs() < 0.05, "{}", area(o));
    assert_eq!(o["areas"].as_array().unwrap().len(), 2);
    assert_eq!(notes.len(), 1);
    // Only lines and arcs are present, so the unsupported layer keeps its old note.
    assert!(notes[0]["message"]
        .as_str()
        .unwrap()
        .starts_with("1 line(s) and arc(s) on layers other than the silkscreen"));
}

#[test]
fn ink_ends_at_the_board_edge_and_at_a_cutout() {
    let square = |x0: f64, y0: f64, x1: f64, y1: f64| {
        let corners = [p(x0, y0), p(x1, y0), p(x1, y1), p(x0, y1)];
        Contour {
            segments: (0..4)
                .map(|i| Segment::Line {
                    from: corners[i],
                    to: corners[(i + 1) % 4],
                })
                .collect(),
        }
    };
    let line = |x: f64| Graphic::Line {
        layer: 3,
        from: p(2.0, 5.0),
        to: p(x, 5.0),
        width: 0.2,
        owner: None,
    };
    let mut b = board(vec![], vec![line(15.0)]);
    b.outline = board_model::Outline {
        outer: square(0.0, 0.0, 10.0, 10.0),
        cutouts: vec![square(4.0, 4.0, 6.0, 6.0)],
    };
    let cut = |notes: &[Value]| {
        let past = |n: &&Value| {
            n["message"]
                .as_str()
                .unwrap()
                .contains("past the board edge")
        };
        notes.iter().filter(past).count()
    };
    let (list, notes) = overlays(&b, 1.6, "Board");
    let ink = whole(&list, "Silkscreen top");
    for (x, there) in [
        (3.0, true),
        (5.0, false),
        (8.0, true),
        (9.9, true),
        (10.1, false),
    ] {
        assert_eq!(covers(&ink, x, 5.0), there, "x={x}");
    }
    assert_eq!(cut(&notes), 1, "{notes:?}");
    // Ink that stays on the board is left as drawn, with nothing to say.
    b.graphics = vec![line(3.5)];
    assert_eq!(cut(&overlays(&b, 1.6, "Board").1), 0);
}

#[test]
fn inner_layer_copper_and_bad_sizes_are_noted() {
    let (list, notes) = overlays(
        &board(
            vec![
                track(4, p(0.0, 0.0), p(1.0, 0.0), 0.2),
                track(0, p(0.0, 0.0), p(1.0, 0.0), f64::NAN),
                track(0, p(0.0, 0.0), p(1.0, 0.0), -1.0),
            ],
            vec![],
        ),
        1.6,
        "Board",
    );
    assert!(list.is_empty());
    let messages: Vec<&str> = notes
        .iter()
        .map(|n| n["message"].as_str().unwrap())
        .collect();
    assert_eq!(
        messages,
        [
            "1 copper item(s) on inner layers are left out, as they lie inside the board",
            // Two invalid items; no areas or manual openings change the vocabulary.
            "2 copper or silkscreen item(s) have unusable sizes or layers and were left out",
        ]
    );
}

#[test]
fn a_region_with_an_arc_is_drawn_within_the_chord() {
    use board_model::{Contour, Segment};
    // A half disc of radius 5: the arc from 0 to 180 degrees, closed by its diameter.
    let c = Contour {
        segments: vec![
            Segment::Arc {
                center: p(0.0, 0.0),
                radius: 5.0,
                start_deg: 0.0,
                end_deg: 180.0,
                clockwise: false,
            },
            Segment::Line {
                from: p(-5.0, 0.0),
                to: p(5.0, 0.0),
            },
        ],
    };
    let (list, _) = overlays(
        &board(
            vec![CopperItem::Region {
                layer: 0,
                contour: c,
                holes: vec![],
                net: None,
            }],
            vec![],
        ),
        1.6,
        "Board",
    );
    let a = area(&list[0]);
    let exact = PI * 25.0 / 2.0;
    assert!(a < exact && a > exact - 0.02 * 5.0 * PI, "{a}");
}

fn square_cw(x0: f64, y0: f64, side: f64) -> board_model::Contour {
    use board_model::{Contour, Segment};
    let c = [
        (x0, y0),
        (x0, y0 + side),
        (x0 + side, y0 + side),
        (x0 + side, y0),
    ];
    Contour {
        segments: (0..4)
            .map(|i| Segment::Line {
                from: p(c[i].0, c[i].1),
                to: p(c[(i + 1) % 4].0, c[(i + 1) % 4].1),
            })
            .collect(),
    }
}

#[test]
fn a_clockwise_pour_first_does_not_wipe_out_the_rest() {
    // The union picks its fill rule from the first ring; every ring must run the same way.
    let (list, _) = overlays(
        &board(
            vec![
                CopperItem::Region {
                    layer: 0,
                    contour: square_cw(0.0, 0.0, 2.0),
                    holes: vec![],
                    net: None,
                },
                track(0, p(10.0, 0.0), p(20.0, 0.0), 0.5),
            ],
            vec![],
        ),
        1.6,
        "Board",
    );
    let a = area(named(&list, "Copper top"));
    let exact = 4.0 + 5.0 + PI * 0.0625;
    assert!((a - exact).abs() < 0.01, "{a}");
}

#[test]
fn a_clockwise_pour_after_a_track_is_kept() {
    let (list, _) = overlays(
        &board(
            vec![
                track(0, p(10.0, 0.0), p(20.0, 0.0), 0.5),
                CopperItem::Region {
                    layer: 0,
                    contour: square_cw(0.0, 0.0, 2.0),
                    holes: vec![],
                    net: None,
                },
            ],
            vec![],
        ),
        1.6,
        "Board",
    );
    let a = area(named(&list, "Copper top"));
    assert!((a - (4.0 + 5.0 + PI * 0.0625)).abs() < 0.01, "{a}");
}

/// True when the point lies inside one of the overlay's areas (outer minus holes).
fn covers(o: &Value, x: f64, y: f64) -> bool {
    let inside = |ring: &Value| {
        let pts: Vec<(f64, f64)> = ring
            .as_array()
            .unwrap()
            .iter()
            .map(|q| (q[0].as_f64().unwrap(), q[1].as_f64().unwrap()))
            .collect();
        let mut odd = false;
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
            if (a.1 > y) != (b.1 > y) && x < a.0 + (y - a.1) * (b.0 - a.0) / (b.1 - a.1) {
                odd = !odd;
            }
        }
        odd
    };
    o["areas"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| inside(&a["outer"]) && !a["holes"].as_array().unwrap().iter().any(inside))
}

#[test]
fn an_arc_runs_counter_clockwise_from_its_start() {
    // A quarter arc of radius 5 from 0 to 90 degrees covers (3.54, 3.54), not (-3.54, -3.54).
    let arc = CopperItem::TrackArc {
        layer: 0,
        center: p(0.0, 0.0),
        radius: 5.0,
        start_deg: 0.0,
        end_deg: 90.0,
        width: 0.5,
        net: None,
    };
    let (list, _) = overlays(&board(vec![arc], vec![]), 1.6, "Board");
    let o = named(&list, "Copper top");
    let r = 5.0 / 2f64.sqrt();
    assert!(covers(o, r, r));
    assert!(!covers(o, -r, -r));
    assert!(!covers(o, 0.0, 0.0));
    // Round ends: the band plus two half circles.
    let exact = PI / 2.0 * 5.0 * 0.5 + PI * 0.0625;
    assert!((area(o) - exact).abs() < 0.05, "{}", area(o));
}

#[test]
fn a_whole_circle_arc_is_a_ring_with_its_hole_open() {
    let arc = CopperItem::TrackArc {
        layer: 0,
        center: p(0.0, 0.0),
        radius: 5.0,
        start_deg: 30.0,
        end_deg: 30.0,
        width: 0.5,
        net: None,
    };
    let (list, _) = overlays(&board(vec![arc], vec![]), 1.6, "Board");
    let o = named(&list, "Copper top");
    assert!(covers(o, 5.0, 0.0));
    assert!(!covers(o, 0.0, 0.0));
    // Both edges lie within the 0.02 mm chord of their circles, so the band can lose about
    // 0.02 x its 33 mm length.
    assert!((area(o) - 2.0 * PI * 5.0 * 0.5).abs() < 0.1, "{}", area(o));
}

#[test]
fn a_tall_slot_turned_a_quarter_lies_along_x() {
    // An oval 1 wide and 3 tall, turned 90 degrees, reaches x = +-1.5 and y = +-0.5.
    let pad = CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(0.0, 0.0),
        shape: PadShape::Oval,
        size_x: 1.0,
        size_y: 3.0,
        rotation_deg: 90.0,
        hole: None,
        plated: false,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let (list, _) = overlays(&board(vec![pad], vec![]), 1.6, "Board");
    let o = named(&list, "Finish top");
    assert!(covers(o, 1.4, 0.0) && covers(o, -1.4, 0.0));
    assert!(!covers(o, 0.0, 1.0));
    assert!((area(o) - (2.0 + PI * 0.25)).abs() < 0.01);
}

#[test]
fn silkscreen_is_cut_only_over_open_vias() {
    for tented in [None, Some(true), Some(false)] {
        let line = Graphic::Line {
            layer: 3,
            from: p(0.0, 0.0),
            to: p(10.0, 0.0),
            width: 0.2,
            owner: None,
        };
        let via = CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: p(5.0, 0.0),
            diameter: 1.0,
            drill: 0.5,
            tented: [tented; 2],
            mask_expansion: [None, None],
            layers: None,
        };
        let (list, _) = overlays(&board(vec![via], vec![line]), 1.6, "Board");
        let o = &whole(&list, "Silkscreen top");
        // Unspecified tenting defaults to covered. Only an explicitly open side
        // cuts ink, both at the drill and at the surrounding mask opening.
        for x in [5.0, 5.4] {
            assert_eq!(covers(o, x, 0.0), tented != Some(false), "{tented:?} x={x}");
        }
        assert!(covers(o, 1.0, 0.0));
    }
}

/// A bare 1 x 1 SMD pad at (5, 0) on `layer`.
fn square_pad(layer: usize) -> CopperItem {
    CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer,
        at: p(5.0, 0.0),
        shape: PadShape::Rectangle,
        size_x: 1.0,
        size_y: 1.0,
        rotation_deg: 0.0,
        hole: None,
        plated: false,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    }
}

#[test]
fn the_mask_opening_is_the_pad_grown_by_the_boards_expansion() {
    // A 20 x 10 board (200 mm2) and a bare 2 x 1 pad. With an expansion of 0.25 mm the opening
    // grows 0.25 on each side: (2 + 0.5) * (1 + 0.5) = 3.75 mm2, so the mask is 200 - 3.75 =
    // 196.25. With an expansion of 0 it is the pad itself: 200 - 2 = 198.
    let mut b = board(
        vec![CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            bottom: None,
            layer: 0,
            at: p(5.0, 5.0),
            shape: PadShape::Rectangle,
            size_x: 2.0,
            size_y: 1.0,
            rotation_deg: 0.0,
            hole: None,
            plated: false,
            owner: None,
            tented: [None, None],
            mask_expansion: [None, None],
        }],
        vec![],
    );
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    b.solder_mask_expansion = Some(0.25);
    let (list, _) = overlays(&b, 1.6, "Board");
    let top = area(&whole(&list, "Solder mask top"));
    assert!((top - 196.25).abs() < 1e-5, "{top}");
    // The copper itself is not grown.
    let pads = area(named(&list, "Finish top"));
    assert!((pads - 2.0).abs() < 1e-5, "{pads}");
    b.solder_mask_expansion = Some(0.0);
    let (list, _) = overlays(&b, 1.6, "Board");
    let top = area(&whole(&list, "Solder mask top"));
    assert!((top - 198.0).abs() < 1e-5, "{top}");
}

#[test]
fn a_tented_via_gets_no_mask_expansion() {
    // A 20 x 10 board and a via 1 mm across. The via is tented: however large the expansion,
    // the mask has no opening and lies over the via's copper whole: 200.
    let mut b = board(
        vec![CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: p(5.0, 5.0),
            diameter: 1.0,
            drill: 0.5,
            tented: [None, None],
            mask_expansion: [None, None],
            layers: None,
        }],
        vec![],
    );
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    b.solder_mask_expansion = Some(0.5);
    let (list, _) = overlays(&b, 1.6, "Board");
    let top = area(&whole(&list, "Solder mask top"));
    assert!((top - 200.0).abs() < 1e-5, "{top}");
}

#[test]
fn silkscreen_is_clipped_from_the_expanded_mask_openings() {
    // A silkscreen line 10 mm long and 0.2 mm wide along y = 0, and a bare 1 x 1 pad at (5, 0)
    // with a mask expansion of 0.25 mm. The opening spans x from 4.25 to 5.75, so 1.5 mm of
    // the line, 0.2 mm wide, is cut away: 1.5 * 0.2 = 0.3 mm2 less than the line alone. The
    // line is clear of the ring of laminate round the pad, not just of the copper.
    let line = Graphic::Line {
        layer: 3,
        from: p(0.0, 0.0),
        to: p(10.0, 0.0),
        width: 0.2,
        owner: None,
    };
    let mut alone = board(vec![], vec![line.clone()]);
    alone.solder_mask_expansion = Some(0.25);
    let mut padded = board(vec![square_pad(0)], vec![line]);
    padded.solder_mask_expansion = Some(0.25);
    let (list, _) = overlays(&alone, 1.6, "Board");
    let full = area(&whole(&list, "Silkscreen top"));
    let (list, _) = overlays(&padded, 1.6, "Board");
    let o = &whole(&list, "Silkscreen top");
    assert!((full - area(o) - 0.3).abs() < 1e-5, "{full} {}", area(o));
    assert!(!covers(o, 5.0, 0.0), "the pad is clear");
    assert!(!covers(o, 5.6, 0.0), "the ring round the pad is clear");
    assert!(!covers(o, 4.4, 0.0), "the ring round the pad is clear");
    assert!(covers(o, 5.9, 0.0));
    assert!(covers(o, 4.1, 0.0));
}

#[test]
fn the_bottom_side_is_expanded_and_clipped_the_same_way() {
    // The same line and pad on the bottom face (layers 6 and 1), default expansion 0.1 mm: the
    // opening spans 5 +- (0.5 + 0.1), so the silkscreen is clear at x = 5.55 and present at
    // x = 5.7; the bottom mask loses 1.2^2 = 1.44 mm2 from 200.
    let mut b = board(
        vec![square_pad(1)],
        vec![Graphic::Line {
            layer: 6,
            from: p(0.0, 0.0),
            to: p(10.0, 0.0),
            width: 0.2,
            owner: None,
        }],
    );
    b.layers.push(Layer {
        name: "Bottom Overlay".into(),
        kind: LayerKind::Silkscreen,
        side: Some(Side::Bottom),
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    });
    b.outline.outer = square(0.0, -5.0, 20.0, 5.0);
    let (list, _) = overlays(&b, 1.6, "Board");
    let silk = &whole(&list, "Silkscreen bottom");
    assert!(!covers(silk, 5.55, 0.0));
    assert!(covers(silk, 5.7, 0.0));
    let mask = area(&whole(&list, "Solder mask bottom"));
    assert!((mask - 198.56).abs() < 1e-5, "{mask}");
    let top = area(&whole(&list, "Solder mask top"));
    assert!((top - 200.0).abs() < 1e-5, "{top}");
}

#[test]
fn items_far_off_the_board_or_on_other_layers_are_left_out() {
    let (list, notes) = overlays(
        &board(
            vec![
                track(0, p(1e9, 0.0), p(1e9 + 1.0, 0.0), 0.5),
                track(5, p(0.0, 0.0), p(1.0, 0.0), 0.5),
                track(99, p(0.0, 0.0), p(1.0, 0.0), 0.5),
            ],
            vec![],
        ),
        1.6,
        "Board",
    );
    assert!(list.is_empty());
    assert_eq!(
        notes[0]["message"],
        // No areas or manual openings: these three failures keep the original wording.
        "3 copper or silkscreen item(s) have unusable sizes or layers and were left out"
    );
}

#[test]
fn a_clockwise_arc_in_a_region_is_a_concave_corner() {
    use board_model::{Contour, Segment};
    // A 40 x 20 pour whose top right corner is a concave quarter circle of radius 5 around
    // (40, 20), running clockwise from (40, 15) to (35, 20): 800 - 25π/4.
    let line = |a: (f64, f64), b: (f64, f64)| Segment::Line {
        from: p(a.0, a.1),
        to: p(b.0, b.1),
    };
    let c = Contour {
        segments: vec![
            line((0.0, 0.0), (40.0, 0.0)),
            line((40.0, 0.0), (40.0, 15.0)),
            Segment::Arc {
                center: p(40.0, 20.0),
                radius: 5.0,
                start_deg: 270.0,
                end_deg: 180.0,
                clockwise: true,
            },
            line((35.0, 20.0), (0.0, 20.0)),
            line((0.0, 20.0), (0.0, 0.0)),
        ],
    };
    let (list, _) = overlays(
        &board(
            vec![CopperItem::Region {
                layer: 0,
                contour: c,
                holes: vec![],
                net: None,
            }],
            vec![],
        ),
        1.6,
        "Board",
    );
    let a = area(&list[0]);
    // The polyline's points sit on the circle, so it cuts the concave corner short by at most
    // the chord limit along the arc's 2.5π length: a little more area, never less.
    let exact = 800.0 - 25.0 * PI / 4.0;
    assert!(a > exact && a < exact + 0.02 * 2.5 * PI, "{a} vs {exact}");
    assert!(!covers(&list[0], 39.0, 19.0));
    assert!(covers(&list[0], 34.0, 19.0));
}

fn text_on(layer: usize, content: &str, height: f64, at: Point) -> board_model::Text {
    board_model::Text {
        layer,
        at,
        content: content.into(),
        height,
        width: None,
        rotation_deg: 0.0,
        mirrored: false,
        anchor: board_model::TextAnchor::default(),
        line_pitch: None,
        wrap_width: None,
        font: board_model::TextFont::Stroke {
            width: 0.2,
            font: board_model::StrokeFont::Default,
        },
        knockout_shape: None,
        knockout_frame: None,
        knockout: false,
        knockout_margin: None,
        component: None,
    }
}

fn messages(notes: &[Value]) -> Vec<String> {
    notes
        .iter()
        .map(|n| n["message"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_text_on_a_top_copper_layer_lands_in_copper_top() {
    let mut b = board(vec![], vec![]);
    b.texts.push(text_on(0, "H", 2.0, p(10.0, 10.0)));
    let (list, notes) = overlays(&b, 1.6, "Board");
    let o = named(&list, "Copper top");
    assert!(o.get("finish").is_none());
    assert!(area(o) > 0.0);
    assert!(list.iter().all(|o| o["name"] != "Silkscreen top"));
    assert!(
        messages(&notes)
            .iter()
            .all(|m| !m.contains("unusable") && !m.contains("limit")),
        "{notes:?}"
    );
}

#[test]
fn a_huge_text_or_one_far_away_adds_nothing_and_is_one_unusable_item_each() {
    let mut b = board(vec![], vec![]);
    b.texts.push(text_on(3, "HHHH", 1.0e6, p(10.0, 10.0)));
    b.texts.push(text_on(3, "HHHH", 2.0, p(1.0e9, 10.0)));
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(list.is_empty(), "{list:?}");
    let unusable: Vec<String> = messages(&notes)
        .into_iter()
        .filter(|m| m.contains("unusable"))
        .collect();
    // No filled graphics or manual openings: retain the original note vocabulary.
    assert_eq!(
        unusable,
        ["2 copper or silkscreen item(s) have unusable sizes or layers and were left out"]
    );
    assert!(
        messages(&notes).iter().all(|m| !m.contains("Hershey")),
        "{notes:?}"
    );
}

#[test]
fn texts_past_the_segment_budget_are_counted_not_drawn() {
    // "HHHH" is four capitals of three one-segment strokes: 12 segments a text. A budget of 20
    // lets two texts in (12, then 24 spent); the other eight are past the limit.
    let mut b = board(vec![], vec![]);
    for i in 0..10 {
        let at = p(10.0, 10.0 + f64::from(i) * 5.0);
        b.texts.push(text_on(3, "HHHH", 2.0, at));
    }
    let (list, notes) = overlays_within(&b, 1.6, "Board", 20, MAX_HOLE_VERTICES, MAX_SOLID_FACES);
    assert!(area(&whole(&list, "Silkscreen top")) > 0.0);
    let m = messages(&notes);
    assert!(
        m.contains(&"8 text(s) past the drawing limit were not drawn".to_string()),
        "{m:?}"
    );
    assert!(
        m.iter()
            .any(|m| m.starts_with("2 text(s) are drawn in the Hershey")),
        "{m:?}"
    );
}

#[test]
fn a_text_whose_strokes_all_fail_is_one_unusable_item_not_drawn() {
    // Near the coordinate limit, so the text passes the checks but its strokes fall outside.
    let mut b = board(vec![], vec![]);
    b.texts.push(text_on(3, "HHHH", 2.0, p(24_999.99, 10.0)));
    let (_, notes) = overlays(&b, 1.6, "Board");
    let m = messages(&notes);
    assert!(
        m.iter().all(|m| !m.contains("Hershey")),
        "a text without a stroke is not counted as drawn: {m:?}"
    );
    // A failed stroke text adds one unusable item, with the original vocabulary.
    assert!(
        m.iter().any(|m| m.starts_with("1 copper or silkscreen")),
        "{m:?}"
    );
}

#[test]
fn truetype_font_notes_are_capped_at_twenty_names() {
    let mut b = board(vec![], vec![]);
    for i in 0..23 {
        let mut t = text_on(3, "H", 2.0, p(10.0, 10.0 + f64::from(i) * 5.0));
        t.font = board_model::TextFont::TrueType {
            name: format!("Font {i:02}"),
            bold: false,
            italic: false,
        };
        b.texts.push(t);
    }
    let (_, notes) = overlays(&b, 1.6, "Board");
    let m = messages(&notes);
    assert_eq!(
        m.iter().filter(|m| m.contains("TrueType font \"")).count(),
        20
    );
    assert!(
        m.contains(&"and 3 more TrueType font(s) used by drawn texts".to_string()),
        "{m:?}"
    );
}

fn pour(holes: Vec<board_model::Contour>) -> Board {
    board(
        vec![CopperItem::Region {
            layer: 0,
            contour: square(0.0, 0.0, 10.0, 10.0),
            holes,
            net: None,
        }],
        vec![],
    )
}

#[test]
fn a_region_is_its_outline_less_its_holes() {
    // A clockwise hole, as the reader may hand it over: the winding makes no difference.
    let (list, notes) = overlays(&pour(vec![square_cw(4.0, 4.0, 2.0)]), 1.6, "Board");
    let copper = named(&list, "Copper top");
    assert!((area(copper) - 96.0).abs() < 1e-9, "{}", area(copper));
    assert!(!covers(copper, 5.0, 5.0));
    assert!(covers(copper, 1.0, 1.0) && covers(copper, 7.0, 5.0));
    assert!(notes.is_empty(), "{notes:?}");
    // The same with a hole wound counter-clockwise, and with one that strays outside the outline.
    let (list, _) = overlays(
        &pour(vec![
            square(4.0, 4.0, 6.0, 6.0),
            square(9.0, 9.0, 12.0, 12.0),
        ]),
        1.6,
        "Board",
    );
    let copper = named(&list, "Copper top");
    assert!((area(copper) - 95.0).abs() < 1e-9, "{}", area(copper));
}

#[test]
fn a_hole_that_cannot_be_drawn_is_counted_and_the_pour_stays() {
    let flat = board_model::Contour {
        segments: vec![board_model::Segment::Line {
            from: p(1.0, 1.0),
            to: p(1.0, 1.0),
        }],
    };
    let (list, notes) = overlays(&pour(vec![flat, square(4.0, 4.0, 6.0, 6.0)]), 1.6, "Board");
    let copper = named(&list, "Copper top");
    assert!((area(copper) - 96.0).abs() < 1e-9);
    // Only copper regions are present, so their hole failure keeps its old wording.
    assert!(
        messages(&notes)
            .iter()
            .any(|m| m.starts_with("1 hole(s) of copper regions could not be drawn")),
        "{notes:?}"
    );
    assert!(
        !messages(&notes).iter().any(|m| m.contains("unusable")),
        "{notes:?}"
    );
}

#[test]
fn holes_that_remove_the_whole_region_are_not_unusable() {
    let (list, notes) = overlays(&pour(vec![square(-1.0, -1.0, 11.0, 11.0)]), 1.6, "Board");
    assert!(list.iter().all(|o| o["name"] != "Copper top"));
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_hole_touching_the_edge_notches_the_outline() {
    // A 2 x 2 hole on the left edge of the 10 x 10 pour.
    let (list, notes) = overlays(&pour(vec![square(0.0, 4.0, 2.0, 6.0)]), 1.6, "Board");
    let copper = named(&list, "Copper top");
    assert!((area(copper) - 96.0).abs() < 1e-9, "{}", area(copper));
    assert!(!covers(copper, 1.0, 5.0) && covers(copper, 3.0, 5.0));
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn overlapping_holes_are_cut_once() {
    // Two 2 x 2 holes overlapping in a 1 x 1 square: the union is 7.
    let holes = vec![square(3.0, 3.0, 5.0, 5.0), square(4.0, 4.0, 6.0, 6.0)];
    let (list, _) = overlays(&pour(holes), 1.6, "Board");
    let copper = named(&list, "Copper top");
    assert!((area(copper) - 93.0).abs() < 1e-9, "{}", area(copper));
}

#[test]
fn regions_past_the_hole_budget_are_drawn_solid_and_noted() {
    let b = pour(vec![square(4.0, 4.0, 6.0, 6.0)]);
    let (list, notes) = overlays_within(&b, 1.6, "Board", 20, 3, MAX_SOLID_FACES);
    let copper = named(&list, "Copper top");
    assert!((area(copper) - 100.0).abs() < 1e-9, "{}", area(copper));
    // One copper region exceeds the hole budget; no area graphics alter the wording.
    assert!(
        messages(&notes)
            .iter()
            .any(|m| m.starts_with("1 copper region(s) are drawn solid")),
        "{notes:?}"
    );
    // With room for the four vertices the hole is cut.
    let (list, _) = overlays_within(&b, 1.6, "Board", 20, 4, MAX_SOLID_FACES);
    assert!((area(named(&list, "Copper top")) - 96.0).abs() < 1e-9);
}

#[test]
fn holes_past_the_cap_are_noted_not_cut() {
    let holes: Vec<_> = (0..MAX_REGION_HOLES + 3)
        .map(|i| {
            let x = 0.5 + (i % 100) as f64 * 0.09;
            let y = 0.5 + (i / 100) as f64 * 0.09;
            square(x, y, x + 0.05, y + 0.05)
        })
        .collect();
    let (_, notes) = overlays(&pour(holes), 1.6, "Board");
    assert!(
        messages(&notes)
            .iter()
            .any(|m| m.starts_with("3 hole(s) past the first 10000")),
        "{notes:?}"
    );
}

/// A 20 x 10 board with, on the copper layer `copper` and the silkscreen layer `silk`: a track
/// along y = 8 from x = 2 to 8 (0.5 wide), a 2 x 2 pad at (15, 5) and a silkscreen line along
/// y = 2.
fn stacked_board(copper: usize, silk: usize) -> Board {
    let pad = CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: copper,
        at: p(15.0, 5.0),
        shape: PadShape::Rectangle,
        size_x: 2.0,
        size_y: 2.0,
        rotation_deg: 0.0,
        hole: None,
        plated: false,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let line = Graphic::Line {
        layer: silk,
        from: p(2.0, 2.0),
        to: p(4.0, 2.0),
        width: 0.2,
        owner: None,
    };
    let mut b = board(
        vec![track(copper, p(2.0, 8.0), p(8.0, 8.0), 0.5), pad],
        vec![line],
    );
    b.layers.push(Layer {
        name: "Bottom Overlay".into(),
        kind: LayerKind::Silkscreen,
        side: Some(Side::Bottom),
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    });
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    b
}

/// The face count the estimate gives a package overlay: 2 for each area plus its ring vertices.
fn faces_of(o: &Value) -> usize {
    o["areas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            2 + a["outer"].as_array().unwrap().len()
                + a["holes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|h| h.as_array().unwrap().len())
                    .sum::<usize>()
        })
        .sum()
}

#[test]
fn each_overlay_has_its_z_thickness_and_color() {
    // T = 1.6: laminate and copper start at the face; the finish on top of the copper
    // (T + 0.035). The mask is a coat 0.010 thick: over bare laminate from its top (T + 0.005),
    // over copper (and a 0.010 skirt round it) from the laminate's top up to 0.010 above the
    // copper's top (0.040 thick). The silkscreen (0.015 thick) lies on the
    // coat: from T + 0.015 over laminate, from T + 0.045 over copper.
    let (list, notes) = overlays(&stacked_board(0, 3), 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    // Top: laminate, copper, finish, mask over laminate and over copper, silkscreen (over
    // laminate only: the line is clear of the copper); bottom: laminate and mask.
    assert_eq!(list.len(), 8);
    for (name, z, thickness, color) in [
        ("Laminate top", 1.6, 0.005, "#2a2f1c"),
        ("Copper top", 1.6, 0.035, "#b87333"),
        ("Finish top", 1.635, 0.004, "#d4af37"),
        ("Solder mask top", 1.605, 0.01, "#1f5f3a"),
        ("Solder mask top over copper", 1.605, 0.04, "#1f5f3a"),
        ("Silkscreen top", 1.615, 0.015, "#f2f2f2"),
    ] {
        let o = named(&list, name);
        assert_eq!(o["z"], z, "{name}");
        assert_eq!(o["thickness"], thickness, "{name}");
        assert_eq!(o["color"], color, "{name}");
    }
    assert_eq!(named(&list, "Solder mask top")["opacity"], 0.75);
    assert_eq!(named(&list, "Solder mask top over copper")["opacity"], 0.75);
    assert!(list
        .iter()
        .all(|o| o["name"] != "Silkscreen top over copper"));
    assert_eq!(named(&list, "Laminate top")["kind"], "laminate");
    assert!(named(&list, "Laminate top").get("opacity").is_none());
}

#[test]
fn the_mask_opacity_is_the_files_but_at_least_the_floor() {
    let mut b = stacked_board(0, 3);
    b.appearance.top_solder_mask = Some(board_model::Color {
        r: 17,
        g: 85,
        b: 204,
        opacity: Some(0.6),
    });
    let (list, _) = overlays(&b, 1.6, "Board");
    // 0.6 is under the 0.75 floor, so the floor is used.
    assert_eq!(whole(&list, "Solder mask top")["opacity"], 0.75);
    assert_eq!(whole(&list, "Solder mask top")["color"], "#1155cc");
    // A file value above the floor is kept.
    b.appearance.top_solder_mask = Some(board_model::Color {
        r: 17,
        g: 85,
        b: 204,
        opacity: Some(0.9),
    });
    let (list, _) = overlays(&b, 1.6, "Board");
    assert_eq!(whole(&list, "Solder mask top")["opacity"], 0.9);
    // The other side has none, so the default.
    assert_eq!(whole(&list, "Solder mask bottom")["opacity"], 0.75);
    // A copper stays copper-colored whatever the mask.
    assert_eq!(named(&list, "Copper top")["color"], "#b87333");
}

#[test]
fn silkscreen_is_real_ink_and_lies_on_the_mask_coat_where_it_is() {
    // On each side the silkscreen is 0.015 mm thick and its bottom is at the top of the mask coat
    // under it: over bare laminate (0.005 + 0.010 = 0.015), over copper (0.035 + 0.010 = 0.045).
    // A line from x = 2 to 12 at y = 8 runs over the track (x 2 to 8) and then over laminate.
    for (side, sign, board) in [
        ("top", 1.0, stacked_board(0, 3)),
        ("bottom", -1.0, stacked_board(1, 6)),
    ] {
        let mut board = board;
        let silk = if sign > 0.0 { 3 } else { 6 };
        board.graphics = vec![Graphic::Line {
            layer: silk,
            from: p(2.0, 8.0),
            to: p(12.0, 8.0),
            width: 0.2,
            owner: None,
        }];
        let (list, _) = overlays(&board, 1.6, "Board");
        let face = if sign > 0.0 { 1.6 } else { 0.0 };
        // The height of an overlay's lower and upper face away from the board face.
        let span = |name: &str| {
            let o = named(&list, name);
            let z = (o["z"].as_f64().unwrap() - face) * sign;
            (z, z + o["thickness"].as_f64().unwrap())
        };
        for (silk_name, mask_name, copper) in [
            (
                format!("Silkscreen {side}"),
                format!("Solder mask {side}"),
                false,
            ),
            (
                format!("Silkscreen {side} over copper"),
                format!("Solder mask {side} over copper"),
                true,
            ),
        ] {
            let (silk_bottom, silk_top) = span(&silk_name);
            let (_, mask_top) = span(&mask_name);
            let base = if copper { 0.035 } else { 0.005 };
            assert!(
                (mask_top - (base + 0.010)).abs() < 1e-9,
                "{side}: {mask_top}"
            );
            assert!(
                (silk_bottom - mask_top).abs() < 1e-9,
                "{silk_name}: ink starts at the mask top, {silk_bottom} vs {mask_top}"
            );
            assert!((silk_top - silk_bottom - 0.015).abs() < 1e-9, "{silk_name}");
        }
        // The line is split where it crosses the track's end (x = 8.25, round cap) with no
        // overlap: the two parts together are the whole line, 10 * 0.2 + the round caps.
        let on_copper = named(&list, &format!("Silkscreen {side} over copper"));
        let on_laminate = named(&list, &format!("Silkscreen {side}"));
        assert!(covers(on_copper, 5.0, 8.0));
        assert!(!covers(on_laminate, 5.0, 8.0));
        assert!(covers(on_laminate, 10.0, 8.0));
        assert!(!covers(on_copper, 10.0, 8.0));
        let whole_line = 10.0 * 0.2 + PI * 0.01;
        assert!(
            (area(on_copper) + area(on_laminate) - whole_line).abs() < 0.05,
            "{side}: {} + {}",
            area(on_copper),
            area(on_laminate)
        );
    }
}

#[test]
fn the_mask_covers_a_track_and_opens_over_a_pad() {
    let (list, _) = overlays(&stacked_board(0, 3), 1.6, "Board");
    let mask = &whole(&list, "Solder mask top");
    let copper = named(&list, "Copper top");
    // On the track (y = 8): copper under the mask. Beside it (y = 8.5, the track ends at 8.25):
    // mask over bare laminate.
    assert!(covers(copper, 5.0, 8.0));
    assert!(covers(mask, 5.0, 8.0));
    assert!(covers(mask, 5.0, 8.5));
    assert!(!covers(copper, 5.0, 8.5));
    // The pad is copper too, and the mask is open over it, and over its ring of expansion
    // (the pad spans x 14 to 16, the opening 13.9 to 16.1) where there is laminate only.
    assert!(covers(copper, 15.0, 5.0));
    assert!(!covers(mask, 15.0, 5.0));
    assert!(!covers(mask, 16.05, 5.0));
    assert!(covers(mask, 16.2, 5.0));
    let finish = named(&list, "Finish top");
    assert!(covers(finish, 15.0, 5.0));
    assert!(!covers(finish, 16.05, 5.0));
    // The laminate is the whole face.
    assert!(covers(named(&list, "Laminate top"), 5.0, 8.5));
    assert!(covers(named(&list, "Laminate top"), 15.0, 5.0));
}

#[test]
fn the_bottom_side_mirrors_the_top() {
    let (top, _) = overlays(&stacked_board(0, 3), 1.6, "Board");
    let (bottom, notes) = overlays(&stacked_board(1, 6), 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(bottom.len(), top.len());
    for (name, z) in [
        ("Laminate bottom", 0.0),
        ("Copper bottom", 0.0),
        ("Finish bottom", -0.035),
        ("Solder mask bottom", -0.005),
        ("Solder mask bottom over copper", -0.005),
        ("Silkscreen bottom", -0.015),
    ] {
        let o = named(&bottom, name);
        let t = named(&top, &name.replace("bottom", "top"));
        assert_eq!(o["z"], z, "{name}");
        assert_eq!(o["side"], "bottom");
        assert_eq!(o["thickness"], t["thickness"], "{name}");
        assert_eq!(o["color"], t["color"], "{name}");
        assert_eq!(o["areas"], t["areas"], "{name}");
    }
    let mask = &whole(&bottom, "Solder mask bottom");
    assert!(covers(mask, 5.0, 8.0));
    assert!(covers(mask, 5.0, 8.5));
    assert!(!covers(mask, 15.0, 5.0));
}

#[test]
fn the_largest_overlays_are_drawn_flat_past_the_face_budget() {
    let b = stacked_board(0, 3);
    let (full, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    let total: usize = full.iter().map(faces_of).sum();
    let biggest = full.iter().map(faces_of).max().unwrap();
    let largest: Vec<&str> = full
        .iter()
        .filter(|o| faces_of(o) == biggest)
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert_eq!(largest.len(), 1, "{largest:?}");
    let largest = largest[0];
    // A budget just under the total sends the largest overlay flat, and with it every other
    // overlay of its side, so that no flat sheet hides inside a solid one (a flat mask under
    // solid copper). The other side keeps its solids.
    let (list, notes) = overlays_within(&b, 1.6, "Board", 20, MAX_HOLE_VERTICES, total - 1);
    let side_of = |name: &str| {
        if name.contains(" top") || name == "Laminate top" {
            "top"
        } else {
            "bottom"
        }
    };
    let largest_side = side_of(largest);
    for o in &list {
        let name = o["name"].as_str().unwrap();
        assert_eq!(
            o.get("thickness").is_none(),
            side_of(name) == largest_side,
            "{largest}: {o}"
        );
    }
    assert_eq!(list.len(), full.len());
    let degraded: Vec<String> = notes
        .iter()
        .filter(|n| n["severity"] == "Degraded")
        .map(|n| n["message"].as_str().unwrap().to_string())
        .collect();
    // One note for each overlay of that side, the largest first among them.
    let flat_names: Vec<&str> = full
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .filter(|n| side_of(n) == largest_side)
        .collect();
    assert_eq!(degraded.len(), flat_names.len(), "{notes:?}");
    for name in flat_names {
        assert!(
            degraded.iter().any(|m| m.contains(name)),
            "{name}: {degraded:?}"
        );
    }
    // A budget that the other side just fills on its own keeps that side solid, however large
    // its overlays are beside the small ones of the flat side.
    let other: usize = full
        .iter()
        .filter(|o| side_of(o["name"].as_str().unwrap()) != largest_side)
        .map(faces_of)
        .sum();
    let (list, _) = overlays_within(&b, 1.6, "Board", 20, MAX_HOLE_VERTICES, other);
    for o in &list {
        let name = o["name"].as_str().unwrap();
        assert_eq!(
            o.get("thickness").is_none(),
            side_of(name) == largest_side,
            "{largest}: {o}"
        );
    }
    // No room at all: every overlay is flat and each is named.
    let (list, notes) = overlays_within(&b, 1.6, "Board", 20, MAX_HOLE_VERTICES, 0);
    assert!(list.iter().all(|o| o.get("thickness").is_none()));
    // Flat sheets are lifted off the face, away from the board, so they do not z-fight it.
    for (name, z) in [
        ("Laminate top", 1.601),
        ("Copper top", 1.603),
        ("Finish top", 1.605),
        ("Solder mask top", 1.607),
        ("Solder mask top over copper", 1.607),
        ("Silkscreen top", 1.61),
        ("Solder mask bottom", -0.007),
    ] {
        assert_eq!(named(&list, name)["z"], z, "{name}");
    }
    let all = messages(&notes).join("\n");
    for o in &list {
        assert!(all.contains(o["name"].as_str().unwrap()), "{all}");
    }
}

// ---- TrueType outlines ----

#[cfg(feature = "altium")]
type Fonts = Vec<board_model::EmbeddedFont>;

/// A test board read through the Altium reader: its board and the font files it embeds.
#[cfg(feature = "altium")]
fn read_board(name: &str) -> (Board, Fonts) {
    let path = format!(
        "{}/../altium-pcbdoc/tests/boards/{name}.PcbDoc",
        env!("CARGO_MANIFEST_DIR")
    );
    let bytes = std::fs::read(path).unwrap();
    let outcome = crate::detect(&bytes, Some("PcbDoc"))
        .unwrap()
        .read(&bytes)
        .unwrap();
    (outcome.board, outcome.fonts)
}

/// The box (x0, y0, x1, y1) around every outer ring of an overlay.
#[cfg(feature = "altium")]
fn bounds(o: &Value) -> (f64, f64, f64, f64) {
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for a in o["areas"].as_array().unwrap() {
        for q in a["outer"].as_array().unwrap() {
            let (x, y) = (q[0].as_f64().unwrap(), q[1].as_f64().unwrap());
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    (x0, y0, x1, y1)
}

/// A one-text silkscreen board: "one-dejavu-text" with its text changed.
#[cfg(feature = "altium")]
fn dejavu_board(content: &str, rotation_deg: f64, mirrored: bool) -> (Board, Fonts) {
    let (mut b, fonts) = read_board("one-dejavu-text");
    let t = &mut b.texts[0];
    t.content = content.into();
    t.rotation_deg = rotation_deg;
    t.mirrored = mirrored;
    (b, fonts)
}

#[cfg(feature = "altium")]
#[test]
fn dejavu_texts_fill_the_boxes_altium_reports() {
    // The README's boxes. The layout takes the left edge of the ink from the glyphs' bounding
    // boxes, while the boxes here come from the flattened outline, which can lie inside them
    // by up to one chord (0.02 mm) on curved edges. The 0.01 mm tolerance is empirical for these
    // three fonts and letters (the largest difference measured is about 0.004 mm); it is not
    // guaranteed by the chord.
    for (name, want) in [
        ("one-dejavu-text", (10.000, 9.643, 15.936, 11.305)),
        ("one-dejavu-bold-text", (10.000, 9.977, 13.905, 11.305)),
        ("one-dejavu-italic-text", (10.000, 9.977, 16.075, 11.313)),
    ] {
        let (b, fonts) = read_board(name);
        assert_eq!(b.texts.len(), 1, "{name}");
        let (list, notes) = super::overlays(&b, &fonts, 1.6, "Board", Copper::Outer);
        let got = bounds(&whole(&list, "Silkscreen top"));
        eprintln!("{name}: {got:?} against {want:?}");
        let pairs = [
            (got.0, want.0),
            (got.1, want.1),
            (got.2, want.2),
            (got.3, want.3),
        ];
        for (g, w) in pairs {
            assert!((g - w).abs() < 0.01, "{name}: {got:?} against {want:?}");
        }
        let m = messages(&notes);
        assert!(
            m.iter()
                .all(|m| !m.contains("single strokes") && !m.contains("Hershey")),
            "a text in its own font is not degraded: {m:?}"
        );
    }
}

#[cfg(feature = "altium")]
#[test]
fn a_hole_in_a_letter_stays_a_hole() {
    // "O" is a ring: one area with one hole.
    let (b, fonts) = dejavu_board("O", 0.0, false);
    let (list, _) = super::overlays(&b, &fonts, 1.6, "Board", Copper::Outer);
    let o = &whole(&list, "Silkscreen top");
    let areas = o["areas"].as_array().unwrap();
    assert_eq!(areas.len(), 1);
    assert_eq!(areas[0]["holes"].as_array().unwrap().len(), 1);
    assert!(area(o) < ring_area(&areas[0]["outer"]) * 0.8);
    // "B" has two holes.
    let (b, fonts) = dejavu_board("B", 0.0, false);
    let (list, _) = super::overlays(&b, &fonts, 1.6, "Board", Copper::Outer);
    let o = &whole(&list, "Silkscreen top");
    let areas = o["areas"].as_array().unwrap();
    assert_eq!(areas.len(), 1);
    assert_eq!(areas[0]["holes"].as_array().unwrap().len(), 2);
}

#[cfg(feature = "altium")]
#[test]
fn a_mirrored_text_runs_left_and_a_turned_one_runs_up() {
    let flat = {
        let (b, fonts) = dejavu_board("DejaVu", 0.0, false);
        let (list, _) = super::overlays(&b, &fonts, 1.6, "Board", Copper::Outer);
        bounds(&whole(&list, "Silkscreen top"))
    };
    let height = flat.3 - flat.1;
    // Mirrored (a bottom text): the ink's left edge becomes its right edge, at the position.
    let (mut b, fonts) = dejavu_board("DejaVu", 0.0, true);
    b.layers.push(board_model::Layer {
        name: "Bottom Overlay".into(),
        kind: LayerKind::Silkscreen,
        side: Some(Side::Bottom),
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    });
    b.texts[0].layer = b.layers.len() - 1;
    let (list, _) = super::overlays(&b, &fonts, 1.6, "Board", Copper::Outer);
    let m = bounds(&whole(&list, "Silkscreen bottom"));
    assert!((m.2 - (10.0 - (flat.0 - 10.0))).abs() < 1e-5, "{m:?}");
    assert!((m.0 - (10.0 - (flat.2 - 10.0))).abs() < 1e-5, "{m:?}");
    assert!(
        (m.1 - flat.1).abs() < 1e-5 && (m.3 - flat.3).abs() < 1e-5,
        "{m:?}"
    );
    // Turned 90 degrees counter-clockwise: the text runs up from the position and its letters
    // stand to the left of it (local (x, y) lands at (10 - y, 10 + x)).
    let (b, fonts) = dejavu_board("DejaVu", 90.0, false);
    let (list, _) = super::overlays(&b, &fonts, 1.6, "Board", Copper::Outer);
    let t = bounds(&whole(&list, "Silkscreen top"));
    assert!(
        (t.1 - flat.0).abs() < 1e-5 && (t.3 - flat.2).abs() < 1e-5,
        "{t:?}"
    );
    assert!((t.0 - (10.0 - (flat.3 - 10.0))).abs() < 1e-5, "{t:?}");
    assert!((t.2 - (10.0 - (flat.1 - 10.0))).abs() < 1e-5, "{t:?}");
    assert!((t.2 - t.0 - height).abs() < 1e-5, "{t:?}");
}

#[cfg(feature = "altium")]
#[test]
fn a_font_that_does_not_parse_falls_back_to_strokes_with_a_note() {
    let (b, mut fonts) = dejavu_board("DejaVu", 0.0, false);
    fonts[0].data = b"this is not a font".to_vec();
    let (list, notes) = super::overlays(&b, &fonts, 1.6, "Board", Copper::Outer);
    assert!(area(&whole(&list, "Silkscreen top")) > 0.0);
    let m = messages(&notes);
    assert!(
        m.iter().any(|m| m.contains("\"DejaVu Sans Mono\"")
            && m.contains("single strokes")
            && m.contains("cannot be read")),
        "{m:?}"
    );
}

#[cfg(feature = "altium")]
#[test]
fn a_font_the_board_does_not_embed_falls_back_to_strokes_with_a_note() {
    let (mut b, fonts) = dejavu_board("DejaVu", 0.0, false);
    b.texts[0].font = board_model::TextFont::TrueType {
        name: "Arial".into(),
        bold: false,
        italic: false,
    };
    let (list, notes) = super::overlays(&b, &fonts, 1.6, "Board", Copper::Outer);
    assert!(area(&whole(&list, "Silkscreen top")) > 0.0);
    let m = messages(&notes);
    assert!(
        m.iter()
            .any(|m| m.contains("\"Arial\"") && m.contains("does not embed")),
        "{m:?}"
    );
}

#[cfg(feature = "altium")]
#[test]
fn outline_points_count_against_the_text_budget() {
    // A budget of 20 points holds not even one letter: nothing is drawn, and all six glyphs
    // are counted.
    let (b, fonts) = dejavu_board("DejaVu", 0.0, false);
    let (list, notes) = super::overlays_within(
        &b,
        &fonts,
        1.6,
        "Board",
        Copper::Outer,
        20,
        MAX_HOLE_VERTICES,
        MAX_SOLID_FACES,
    );
    assert!(list.iter().all(|o| o["name"] != "Silkscreen top"));
    let m = messages(&notes);
    assert!(
        m.contains(&"6 glyph(s) past the drawing limit were not drawn".to_string()),
        "{m:?}"
    );
    // A budget for some glyphs but not all draws the first ones and counts the rest.
    let (list, notes) = super::overlays_within(
        &b,
        &fonts,
        1.6,
        "Board",
        Copper::Outer,
        150,
        MAX_HOLE_VERTICES,
        MAX_SOLID_FACES,
    );
    assert!(area(&whole(&list, "Silkscreen top")) > 0.0);
    assert!(
        messages(&notes)
            .iter()
            .any(|m| m.ends_with("glyph(s) past the drawing limit were not drawn")),
        "{notes:?}"
    );
}

#[cfg(feature = "altium")]
#[test]
fn a_character_the_font_lacks_is_noted() {
    // U+0E01 (Thai) is not in DejaVu Sans Mono; it draws as the .notdef glyph.
    let (b, fonts) = dejavu_board("A\u{0e01}", 0.0, false);
    let (list, notes) = super::overlays(&b, &fonts, 1.6, "Board", Copper::Outer);
    assert!(area(&whole(&list, "Silkscreen top")) > 0.0);
    assert!(
        messages(&notes)
            .iter()
            .any(|m| m.starts_with("1 character(s) the text's font has no glyph for")),
        "{notes:?}"
    );
}

/// A 20 x 10 rectangle with corners rounded to radius 3, counter-clockwise, as one contour.
fn rounded_rect() -> Contour {
    let line = |a: (f64, f64), b: (f64, f64)| Segment::Line {
        from: p(a.0, a.1),
        to: p(b.0, b.1),
    };
    let arc = |c: (f64, f64), s: f64, e: f64| Segment::Arc {
        center: p(c.0, c.1),
        radius: 3.0,
        start_deg: s,
        end_deg: e,
        clockwise: false,
    };
    Contour {
        segments: vec![
            line((-7.0, -5.0), (7.0, -5.0)),
            arc((7.0, -2.0), 270.0, 0.0),
            line((10.0, -2.0), (10.0, 2.0)),
            arc((7.0, 2.0), 0.0, 90.0),
            line((7.0, 5.0), (-7.0, 5.0)),
            arc((-7.0, 2.0), 90.0, 180.0),
            line((-10.0, 2.0), (-10.0, -2.0)),
            arc((-7.0, -2.0), 180.0, 270.0),
        ],
    }
}

/// The same outline walked the other way round, with clockwise arcs.
fn reversed(c: &Contour) -> Contour {
    Contour {
        segments: c
            .segments
            .iter()
            .rev()
            .map(|s| match *s {
                Segment::Line { from, to } => Segment::Line { from: to, to: from },
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    clockwise,
                } => Segment::Arc {
                    center,
                    radius,
                    start_deg: end_deg,
                    end_deg: start_deg,
                    clockwise: !clockwise,
                },
            })
            .collect(),
    }
}

/// Every point of every arc of `c`, taken `nudge` mm towards the arc's center, 400 to an arc.
fn arc_samples(c: &Contour, nudge: f64) -> Vec<geo::Point> {
    let mut out = Vec::new();
    for s in &c.segments {
        if let Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } = *s
        {
            let sweep = s.sweep_deg().unwrap();
            for k in 0..=400 {
                let a = (start_deg + sweep * f64::from(k) / 400.0).to_radians();
                let r = radius - nudge;
                out.push(geo::Point::new(
                    center.x + r * a.cos(),
                    center.y + r * a.sin(),
                ));
            }
        }
    }
    out
}

#[test]
fn the_covering_outline_holds_every_point_of_the_true_corner_arcs() {
    use geo::Intersects;
    // The corner arcs bulge out of the region: their chords (inscribed) fall short by up to
    // CHORD, so the covering polygon must go outside them, and by at most the bound derived at
    // `contour_covering`: CHORD / cos(5.625 degrees).
    for c in [rounded_rect(), reversed(&rounded_rect())] {
        let covering = contour_covering(&c, &Geometry::for_format(false, true)).unwrap();
        for pt in arc_samples(&c, 1e-9) {
            assert!(
                covering.intersects(&pt),
                "{pt:?} is outside the covering polygon"
            );
        }
        // No chord polygon gets there: the inscribed ring misses the arcs between its points.
        let inscribed = contour(&c).unwrap();
        let missed = arc_samples(&c, 1e-9)
            .iter()
            .filter(|pt| !inscribed.intersects(*pt))
            .count();
        assert!(missed > 0);
        // And it stays within the bound of the true arc: every vertex is within
        // r (1 / cos(d / 2) - 1) of a circle of its arc, d <= 11.25 degrees.
        let bound = CHORD / (5.625f64).to_radians().cos();
        for v in &covering.exterior().0 {
            let off = [(7.0, -2.0), (7.0, 2.0), (-7.0, 2.0), (-7.0, -2.0)]
                .iter()
                .map(|&(cx, cy)| ((v.x - cx).hypot(v.y - cy) - 3.0).abs())
                .fold(f64::MAX, f64::min);
            // A straight-edge vertex lies on a corner circle too (the arc ends), so only the
            // arc vertices count: those off every line of the rectangle.
            let on_line = v.x.abs() == 10.0 || v.y.abs() == 5.0;
            assert!(
                on_line || off <= bound + 1e-9,
                "{v:?} is {off} from its arc"
            );
        }
    }
}

#[test]
fn the_covering_outline_leaves_a_notch_arc_to_its_chords() {
    use geo::Intersects;
    // A 10 x 10 square with a round notch of radius 2 bitten into its top edge: the arc turns
    // clockwise round the square, with the notch's center outside the region, so the polygon
    // must hold the notch's chords (inscribed in it) and still hold the whole region.
    let c = Contour {
        segments: vec![
            Segment::Line {
                from: p(0.0, 0.0),
                to: p(10.0, 0.0),
            },
            Segment::Line {
                from: p(10.0, 0.0),
                to: p(10.0, 10.0),
            },
            Segment::Line {
                from: p(10.0, 10.0),
                to: p(7.0, 10.0),
            },
            Segment::Arc {
                center: p(5.0, 10.0),
                radius: 2.0,
                start_deg: 0.0,
                end_deg: 180.0,
                clockwise: true,
            },
            Segment::Line {
                from: p(3.0, 10.0),
                to: p(0.0, 10.0),
            },
            Segment::Line {
                from: p(0.0, 10.0),
                to: p(0.0, 0.0),
            },
        ],
    };
    let covering = contour_covering(&c, &Geometry::for_format(false, true)).unwrap();
    // The true region lies on the far side of the notch arc from its center.
    for pt in arc_samples(&c, -1e-9) {
        assert!(covering.intersects(&pt), "{pt:?} is outside");
    }
    assert!(covering.exterior().0.len() < 80);
}

#[test]
fn a_covering_cutout_holds_its_whole_true_hole() {
    use geo::Intersects;
    // A round hole of radius 1.5 as one full-circle arc: the cut polygon holds the true disc, so
    // the mask never covers the hole's rim.
    let hole = Contour {
        segments: vec![Segment::Arc {
            center: p(4.0, 3.0),
            radius: 1.5,
            start_deg: 0.0,
            end_deg: 0.0,
            clockwise: false,
        }],
    };
    let covering = contour_covering(&hole, &Geometry::for_format(false, true)).unwrap();
    for pt in arc_samples(&hole, 1e-9) {
        assert!(covering.intersects(&pt), "{pt:?} is outside the cut");
    }
}

#[test]
fn the_mask_face_holds_the_true_outline_and_its_holes_stay_open() {
    let mut b = board(vec![], vec![]);
    b.outline.outer = rounded_rect();
    b.outline.cutouts = vec![Contour {
        segments: vec![Segment::Arc {
            center: p(0.0, 0.0),
            radius: 1.5,
            start_deg: 0.0,
            end_deg: 0.0,
            clockwise: false,
        }],
    }];
    let (list, _) = overlays(&b, 1.6, "Board");
    let mask = &whole(&list, "Solder mask top");
    // Before snapping: 185.274148061 mm2; after: 184.688021826 mm2,
    // a loss of 0.586126235. The eight outer endpoints move < 0.014516 mm
    // and their adjacent lengths sum to < 81.4496 mm. The one hole endpoint
    // moves < 0.007258 mm, with adjacent lengths < 0.59095 mm. Shoelace
    // gives |delta A| <= sum |d| (adjacent lengths)/2 < 0.594 mm2.
    // Neighbor lengths include preceding snaps. Retain the old 0.3 mm2
    // flattening allowance, plus this local bound, rather than the perimeter.
    let want = 200.0 - (4.0 - std::f64::consts::PI) * 9.0 - std::f64::consts::PI * 1.5_f64.powi(2);
    assert!((area(mask) - want).abs() < 0.3 + 0.594);
    assert_eq!(mask["areas"].as_array().unwrap().len(), 1);
    assert_eq!(mask["areas"][0]["holes"].as_array().unwrap().len(), 1);
    // Annotated endpoints snap onto the true circle by at most CHORD. Check
    // coverage beyond that allowed boundary band; the opening must stay open.
    for pt in arc_samples(&b.outline.outer, CHORD + 1e-6) {
        assert!(covers(mask, pt.x(), pt.y()), "{pt:?} is not under the mask");
    }
    for pt in arc_samples(&b.outline.cutouts[0], CHORD + 1e-6) {
        assert!(!covers(mask, pt.x(), pt.y()), "{pt:?} is under the mask");
    }
}

#[test]
fn a_rounded_rectangle_pad_has_its_corners_cut_round() {
    // 3 x 2 with a radius of a quarter of the short side: 0.5 mm.
    let pad = CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(10.0, 5.0),
        shape: PadShape::RoundedRectangle { radius_ratio: 0.25 },
        size_x: 3.0,
        size_y: 2.0,
        rotation_deg: 90.0,
        hole: None,
        plated: false,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let (list, _) = overlays(&board(vec![pad], vec![]), 1.6, "Board");
    let pads = named(&list, "Finish top");
    let exact = 6.0 - 4.0 * 0.25 * (1.0 - PI / 4.0);
    assert!((area(pads) - exact).abs() < 0.01, "{}", area(pads));
    // Turned a quarter: 2 wide and 3 tall, and a corner of the plain rectangle is not covered.
    assert!(covers(pads, 10.0, 6.4) && !covers(pads, 10.9, 6.4));
    assert!(covers(pads, 10.9, 5.0) && !covers(pads, 11.1, 5.0));
}

#[test]
fn a_polygon_pad_is_the_union_of_its_pieces_with_its_hole_and_a_grown_opening() {
    // A 1 x 1 square and an L-shaped piece overlapping it by a quarter square: 3.75 mm2, with a
    // 0.4 mm hole at the center.
    let corners = |pts: &[(f64, f64)]| board_model::Contour {
        segments: pts
            .iter()
            .enumerate()
            .map(|(i, &(x, y))| {
                let (nx, ny) = pts[(i + 1) % pts.len()];
                Segment::Line {
                    from: p(x, y),
                    to: p(nx, ny),
                }
            })
            .collect(),
    };
    let pad = CopperItem::PolygonPad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(10.0, 5.0),
        shapes: vec![
            corners(&[(9.5, 4.5), (10.5, 4.5), (10.5, 5.5), (9.5, 5.5)]),
            corners(&[
                (10.0, 5.0),
                (12.0, 5.0),
                (12.0, 4.0),
                (11.0, 4.0),
                (11.0, 3.0),
                (10.0, 3.0),
            ]),
        ],
        hole: Some(board_model::Hole::Round { diameter: 0.4 }),
        plated: true,
        owner: Some("U1".into()),
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let mut b = board(vec![pad], vec![]);
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    b.solder_mask_expansion = Some(0.25);
    let (list, _) = overlays(&b, 1.6, "Board");
    let pads = named(&list, "Finish top");
    let hole = PI * 0.2 * 0.2;
    assert!((area(pads) - (3.75 - hole)).abs() < 0.01, "{}", area(pads));
    assert!(covers(pads, 11.5, 4.5) && covers(pads, 10.5, 3.5) && !covers(pads, 11.5, 3.5));
    assert!(!covers(pads, 10.0, 5.0), "copper over the hole");
    // The mask opens 0.25 wider than the copper all round: open 0.2 outside the L's end, shut
    // 0.3 outside it.
    let mask = &whole(&list, "Solder mask top");
    assert!(!covers(mask, 12.2, 4.5) && covers(mask, 12.3, 4.5));
    assert!(!covers(mask, 10.5, 2.8) && covers(mask, 10.5, 2.7));
}

#[test]
fn a_rounded_rectangle_opening_is_the_true_offset_of_the_pad() {
    // 3 x 2, corner radius 0.5, mask expansion 0.25: the opening is the pad offset by 0.25, whose
    // corners have radius 0.75. Its area is A + P * e + pi * e^2 with A = 6 - 4 * 0.25 * (1 -
    // pi/4) = 5.7854 and P = 2 * (3 + 2) - 8 * 0.5 + 2 * pi * 0.5 = 9.1416, so 8.2671; the 20 x 10
    // board's mask is 200 less that.
    let pad = CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(10.0, 5.0),
        shape: PadShape::RoundedRectangle { radius_ratio: 0.25 },
        size_x: 3.0,
        size_y: 2.0,
        rotation_deg: 0.0,
        hole: None,
        plated: false,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let mut b = board(vec![pad], vec![]);
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    b.solder_mask_expansion = Some(0.25);
    let (list, _) = overlays(&b, 1.6, "Board");
    let mask = area(&whole(&list, "Solder mask top"));
    assert!((mask - (200.0 - 8.2671)).abs() < 0.02, "{mask}");
}

fn via_at(
    tented: [Option<bool>; 2],
    mask_expansion: Option<f64>,
    layers: Option<(usize, usize)>,
) -> Board {
    let mut b = board(
        vec![CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: p(5.0, 5.0),
            diameter: 1.0,
            drill: 0.5,
            tented,
            mask_expansion: [mask_expansion; 2],
            layers,
        }],
        vec![],
    );
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    b
}

/// The area of an overlay that may be missing when nothing is drawn on it.
fn area_or_zero(list: &[Value], name: &str) -> f64 {
    list.iter().find(|o| o["name"] == name).map_or(0.0, area)
}

#[test]
fn an_open_via_side_has_a_mask_opening_a_ring_of_finish_and_an_open_drill() {
    // A 20 x 10 board (200 mm2), a via 1 mm across with a 0.5 mm drill, open on top and tented
    // on the bottom, with the default expansion 0.1: the top opening is a disc of radius
    // 0.5 + 0.1 = 0.6, pi * 0.36 = 1.1310, so the mask is 200 - 1.1310 = 198.8690. The top copper
    // is a ring, pi * (0.25 - 0.0625) = 0.5890 (the drill is open), and the finish is the copper
    // inside the opening: the same ring. The bottom is tented as before: a whole mask (200) over
    // a solid disc, pi * 0.25 = 0.7854.
    let b = via_at([Some(false), Some(true)], None, None);
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    let mask = &whole(&list, "Solder mask top");
    assert!((area(mask) - 198.869).abs() < 0.01, "{}", area(mask));
    assert!(!covers(mask, 5.0, 5.0));
    let ring = PI * 0.1875;
    let copper = named(&list, "Copper top");
    assert!((area(copper) - ring).abs() < 0.01, "{}", area(copper));
    assert!(!covers(copper, 5.0, 5.0), "the drill is open");
    let finish = named(&list, "Finish top");
    assert!((area(finish) - ring).abs() < 0.01, "{}", area(finish));
    assert!(!covers(finish, 5.0, 5.0));
    assert!(covers(finish, 5.0, 5.4), "the ring is finished");
    let laminate = named(&list, "Laminate top");
    assert!(!covers(laminate, 5.0, 5.0), "the drill cuts the laminate");
    let bottom_mask = &whole(&list, "Solder mask bottom");
    assert!(
        (area(bottom_mask) - 200.0).abs() < 1e-5,
        "{}",
        area(bottom_mask)
    );
    let bottom = named(&list, "Copper bottom");
    assert!((area(bottom) - PI * 0.25).abs() < 0.01, "{}", area(bottom));
    assert!(covers(bottom, 5.0, 5.0), "the tented side keeps its disc");
    assert!(covers(named(&list, "Laminate bottom"), 5.0, 5.0));
    assert_eq!(area_or_zero(&list, "Finish bottom"), 0.0);
}

#[test]
fn a_via_uses_its_own_mask_expansion_before_the_boards() {
    // Open both sides, the via's own expansion 0.3 (the board's 0.5): each opening has radius
    // 0.5 + 0.3 = 0.8, pi * 0.64 = 2.0106, so each mask is 200 - 2.0106 = 197.9894.
    let mut b = via_at([Some(false), Some(false)], Some(0.3), None);
    b.solder_mask_expansion = Some(0.5);
    let (list, _) = overlays(&b, 1.6, "Board");
    for side in ["top", "bottom"] {
        let mask = area(&whole(&list, &format!("Solder mask {side}")));
        assert!((mask - 197.9894).abs() < 0.02, "{side}: {mask}");
    }
    // Without its own, the board's: radius 0.5 + 0.5 = 1, pi, so 200 - 3.1416 = 196.8584.
    let b = {
        let mut b = via_at([Some(false), Some(false)], None, None);
        b.solder_mask_expansion = Some(0.5);
        b
    };
    let (list, _) = overlays(&b, 1.6, "Board");
    let mask = area(&whole(&list, "Solder mask top"));
    assert!((mask - 196.8584).abs() < 0.03, "{mask}");
}

#[test]
fn a_via_the_file_says_nothing_about_is_tented_with_an_info_note() {
    let (list, notes) = overlays(&via_at([None, Some(true)], None, None), 1.6, "Board");
    let mask = area(&whole(&list, "Solder mask top"));
    assert!((mask - 200.0).abs() < 1e-5, "{mask}");
    let note = notes
        .iter()
        .find(|n| n["message"] == "1 via(s) drawn tented; the file doesn't say")
        .unwrap_or_else(|| panic!("{notes:?}"));
    assert_eq!(note["severity"], "Info");
    // Said both ways: no note.
    let (_, notes) = overlays(&via_at([Some(true), Some(true)], None, None), 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_blind_via_is_drawn_only_on_the_face_its_span_reaches() {
    // Span from Top Layer (index 0) to Multi-Layer (index 2, no side): it reaches the top face
    // only. Open on both sides in the file, it opens the top mask (200 - pi * 0.36 = 198.869) and
    // has no ring, opening or drill on the bottom: the bottom mask is whole (200) and the
    // bottom copper is empty.
    let b = via_at([Some(false), Some(false)], None, Some((0, 2)));
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    let top = area(&whole(&list, "Solder mask top"));
    assert!((top - 198.869).abs() < 0.01, "{top}");
    let bottom = area(&whole(&list, "Solder mask bottom"));
    assert!((bottom - 200.0).abs() < 1e-5, "{bottom}");
    assert_eq!(area_or_zero(&list, "Copper bottom"), 0.0);
    assert_eq!(area_or_zero(&list, "Finish bottom"), 0.0);
    assert!(covers(named(&list, "Laminate bottom"), 5.0, 5.0));
}

#[test]
fn inner_rings_are_only_on_the_layers_in_the_span() {
    // Four copper layers, 1.6 mm: top (depth 0), In1 (0.5), In2 (1.0), bottom (1.565). A blind
    // via from top to In1 reaches In1 (depth 0.5 is within 0 to 0.5) and not In2 (1.0): In1 has
    // the ring (the disc, pi * 0.25 = 0.7854 less the drill pi * 0.0625 = 0.1963: 0.5890) and In2
    // has nothing. A through via (no span) is on both.
    let layer = |name: &str, side, depth: f64| Layer {
        name: name.into(),
        kind: LayerKind::Copper,
        side,
        position: Some(board_model::StackPosition {
            depth,
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    };
    let mut b = via_at([Some(true), Some(true)], None, Some((0, 1)));
    b.layers = vec![
        layer("F.Cu", Some(Side::Top), 0.0),
        layer("In1.Cu", None, 0.5),
        layer("In2.Cu", None, 1.0),
        layer("B.Cu", Some(Side::Bottom), 1.565),
    ];
    let run = |b: &Board| super::overlays(b, &[], 1.6, "Board", Copper::All).0;
    let list = run(&b);
    let ring = PI * 0.1875;
    assert!((area(named(&list, "Copper In1.Cu")) - ring).abs() < 0.01);
    assert_eq!(area_or_zero(&list, "Copper In2.Cu"), 0.0);
    // No bottom ring either: the span does not reach it.
    assert_eq!(area_or_zero(&list, "Copper bottom"), 0.0);
    assert!(area(named(&list, "Copper top")) > 0.5);
    if let CopperItem::Via { layers, .. } = &mut b.copper[0] {
        *layers = None;
    }
    let list = run(&b);
    for name in ["Copper In1.Cu", "Copper In2.Cu"] {
        assert!((area(named(&list, name)) - ring).abs() < 0.01, "{name}");
    }
}

#[test]
fn a_blind_via_drill_cuts_only_the_faces_and_inner_layers_its_span_reaches() {
    // Four copper layers (top, In1 at depth 0.5, In2 at 1.0, bottom) and a blind via from the top
    // to In1 at (5, 5), drill 0.5. A copper pour covers In2 (a 10 x 10 square, 100 mm2) and a
    // silkscreen line along y = 5 runs on both faces (layers 4 and 5), with its round ends on
    // the 20 x 10 board, where the outline cuts nothing from it. The drill must not
    // punch In2 (area stays 100) or cut bottom ink. A tented top keeps its ink too; an open top
    // cuts it. Expansion -0.4 is clamped to the drill radius (0.25), isolating the drill cut.
    let layer = |name: &str, kind, side, depth: Option<f64>| Layer {
        name: name.into(),
        kind,
        side,
        position: depth.map(|depth| board_model::StackPosition {
            depth,
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    };
    let mut b = via_at([Some(true), Some(true)], None, Some((0, 1)));
    b.layers = vec![
        layer("F.Cu", LayerKind::Copper, Some(Side::Top), Some(0.0)),
        layer("In1.Cu", LayerKind::Copper, None, Some(0.5)),
        layer("In2.Cu", LayerKind::Copper, None, Some(1.0)),
        layer("B.Cu", LayerKind::Copper, Some(Side::Bottom), Some(1.565)),
        layer("F.SilkS", LayerKind::Silkscreen, Some(Side::Top), None),
        layer("B.SilkS", LayerKind::Silkscreen, Some(Side::Bottom), None),
    ];
    let line = |layer| Graphic::Line {
        layer,
        from: p(2.0, 5.0),
        to: p(12.0, 5.0),
        width: 0.2,
        owner: None,
    };
    b.graphics = vec![line(4), line(5)];
    b.copper.push(CopperItem::Region {
        layer: 2,
        contour: square(0.0, 0.0, 10.0, 10.0),
        holes: vec![],
        net: None,
    });
    for tented in [true, false] {
        if let CopperItem::Via {
            tented: flags,
            mask_expansion,
            ..
        } = &mut b.copper[0]
        {
            *flags = [Some(tented); 2];
            *mask_expansion = [Some(-0.4); 2];
        }
        for mode in [Mask::Flat, Mask::Conformal] {
            let (list, _) = super::overlays_with_mask(&b, &[], 1.6, "Board", Copper::All, mode);
            let in2 = area(named(&list, "Copper In2.Cu"));
            assert!((in2 - 100.0).abs() < 1e-5, "{in2}");
            let top_silk = whole(&list, "Silkscreen top");
            let bottom_silk = whole(&list, "Silkscreen bottom");
            let top = area(&top_silk);
            let bottom = area(&bottom_silk);
            assert_eq!(covers(&top_silk, 5.0, 5.0), tented, "{mode:?}");
            assert!(covers(&bottom_silk, 5.0, 5.0), "{mode:?}");
            // Each whole line is 10 * 0.2 + pi * 0.1^2 mm2, before chord approximation.
            assert!((bottom - (2.0 + PI * 0.01)).abs() < 0.002, "{bottom}");
            if tented {
                if mode == Mask::Flat {
                    // With no copper split, the two rings are identical.
                    assert_eq!(top_silk["areas"], bottom_silk["areas"]);
                }
                // Conformal top ink is split over the via cap; bottom ink is one ring.
                // Shared split edges cancel in shoelace, but summing the pieces changes
                // floating-point operation order (about 2e-15 mm2), not the covered area.
                assert!((top - bottom).abs() < 1e-12, "{mode:?}: {top} {bottom}");
            } else {
                // A radius-0.25 disc crossing a 0.2-wide strip removes
                // 2 * (0.1 * sqrt(0.25^2 - 0.1^2) + 0.25^2 * asin(0.1/0.25))
                // = 0.097265 mm2, with a 0.02 mm2 chord approximation allowance.
                assert!(
                    (bottom - top - 0.097265).abs() < 0.02,
                    "{mode:?}: {top} {bottom}"
                );
            }
        }
    }
}

#[test]
fn a_negative_via_expansion_shrinks_the_opening_but_not_below_the_drill() {
    // The via is 1 mm across with a 0.5 mm drill, open on both sides. An expansion of -0.2 gives
    // an opening of radius 0.5 - 0.2 = 0.3: the mask is 200 - pi * 0.09 = 199.7173. An expansion
    // of -0.4 would give 0.1, below the drill's 0.25, so the opening stays at the drill:
    // 200 - pi * 0.0625 = 199.8036.
    for (e, want) in [(-0.2, 199.7173), (-0.4, 199.8036)] {
        let b = via_at([Some(false), Some(false)], Some(e), None);
        let (list, _) = overlays(&b, 1.6, "Board");
        for side in ["top", "bottom"] {
            let mask = area(&whole(&list, &format!("Solder mask {side}")));
            assert!((mask - want).abs() < 0.01, "{e} {side}: {mask}");
        }
    }
}

/// A 20 x 10 board with one pad of the given shape and size at (5, 5) on the top face, the
/// board's mask expansion 0.25.
fn mask_pad(
    shape: PadShape,
    size: (f64, f64),
    drill: Option<f64>,
    tented: [Option<bool>; 2],
    mask_expansion: [Option<f64>; 2],
) -> Board {
    let mut b = board(
        vec![CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            bottom: None,
            layer: 0,
            at: p(5.0, 5.0),
            shape,
            size_x: size.0,
            size_y: size.1,
            rotation_deg: 0.0,
            hole: drill.map(|diameter| board_model::Hole::Round { diameter }),
            plated: false,
            owner: None,
            tented,
            mask_expansion,
        }],
        vec![],
    );
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    b.solder_mask_expansion = Some(0.25);
    b
}

#[test]
fn a_tented_pad_side_has_no_opening_and_no_finish() {
    // The 2 x 1 pad is tented on top: the mask has no opening, so it is the whole 200 mm2, and
    // the copper stays under it with no finish.
    let b = mask_pad(
        PadShape::Rectangle,
        (2.0, 1.0),
        None,
        [Some(true), None],
        [None, None],
    );
    let (list, _) = overlays(&b, 1.6, "Board");
    let mask = area(&whole(&list, "Solder mask top"));
    assert!((mask - 200.0).abs() < 1e-5, "{mask}");
    assert_eq!(area_or_zero(&list, "Finish top"), 0.0);
    let copper = area(named(&list, "Copper top"));
    assert!((copper - 2.0).abs() < 1e-5, "{copper}");
    // Said open: the board's 0.25 applies, (2.5) * (1.5) = 3.75, so 196.25.
    let b = mask_pad(
        PadShape::Rectangle,
        (2.0, 1.0),
        None,
        [Some(false), None],
        [None, None],
    );
    let (list, _) = overlays(&b, 1.6, "Board");
    let mask = area(&whole(&list, "Solder mask top"));
    assert!((mask - 196.25).abs() < 1e-5, "{mask}");
}

#[test]
fn a_pads_own_expansion_replaces_the_boards_and_may_shrink_the_opening() {
    // Own 0.5: (2 + 1) * (1 + 1) = 6, so 194.
    let b = mask_pad(
        PadShape::Rectangle,
        (2.0, 1.0),
        None,
        [None, None],
        [Some(0.5), None],
    );
    let (list, _) = overlays(&b, 1.6, "Board");
    let mask = area(&whole(&list, "Solder mask top"));
    assert!((mask - 194.0).abs() < 1e-5, "{mask}");
    // Own -0.25: (2 - 0.5) * (1 - 0.5) = 0.75, so 199.25; the finish is the copper inside the
    // opening, the same 0.75.
    let b = mask_pad(
        PadShape::Rectangle,
        (2.0, 1.0),
        None,
        [None, None],
        [Some(-0.25), None],
    );
    let (list, _) = overlays(&b, 1.6, "Board");
    let mask = area(&whole(&list, "Solder mask top"));
    assert!((mask - 199.25).abs() < 1e-5, "{mask}");
    let finish = area(named(&list, "Finish top"));
    assert!((finish - 0.75).abs() < 1e-5, "{finish}");
}

#[test]
fn an_expansion_that_shrinks_a_pad_away_leaves_it_covered() {
    // -0.6 on a 2 x 1 pad leaves a width of 0.8 and a height of -0.2: no opening, the whole
    // 200 mm2 of mask, no finish.
    let b = mask_pad(
        PadShape::Rectangle,
        (2.0, 1.0),
        None,
        [None, None],
        [Some(-0.6), None],
    );
    let (list, _) = overlays(&b, 1.6, "Board");
    let mask = area(&whole(&list, "Solder mask top"));
    assert!((mask - 200.0).abs() < 1e-5, "{mask}");
    assert_eq!(area_or_zero(&list, "Finish top"), 0.0);
}

#[test]
fn a_shrunk_opening_never_goes_below_the_drill() {
    // A round pad 2 mm across with a 1.5 mm drill, expansion -0.5: the pad shrinks to 1 mm,
    // but the opening stays as wide as the drill, 1.5 mm: pi * 0.75^2 = 1.7671, so the mask is
    // 200 - 1.7671 = 198.2329.
    let b = mask_pad(
        PadShape::Round,
        (2.0, 2.0),
        Some(1.5),
        [None, None],
        [Some(-0.5), None],
    );
    let (list, _) = overlays(&b, 1.6, "Board");
    let mask = area(&whole(&list, "Solder mask top"));
    assert!((mask - 198.2329).abs() < 0.03, "{mask}");
}

#[test]
fn a_via_uses_its_own_expansion_on_each_side() {
    // Open both sides, a 1 mm via with a 0.5 mm drill. Top +0.3: radius 0.8, pi * 0.64 =
    // 2.0106, so 197.9894. Bottom -0.2: radius 0.3 (above the drill's 0.25), pi * 0.09 =
    // 0.2827, so 199.7173.
    let mut b = via_at([Some(false), Some(false)], None, None);
    if let Some(CopperItem::Via { mask_expansion, .. }) = b.copper.first_mut() {
        *mask_expansion = [Some(0.3), Some(-0.2)];
    }
    let (list, _) = overlays(&b, 1.6, "Board");
    let top = area(&whole(&list, "Solder mask top"));
    assert!((top - 197.9894).abs() < 0.02, "{top}");
    let bottom = area(&whole(&list, "Solder mask bottom"));
    assert!((bottom - 199.7173).abs() < 0.02, "{bottom}");
}

#[test]
fn filled_graphics_keep_holes_and_follow_the_conformal_split() {
    // We have 8*6 - 1*2 = 46 mm2 of ink. The copper's 0.010 mm mask skirt
    // reaches x=5.010; the other skirt edges lie outside the ink. We therefore
    // place (4 + 0.010)*6 - 1*2 = 22.06 mm2 over copper and
    // 46 - 22.06 = 23.94 mm2 over laminate, with the ink's hole still open.
    let mut b = board(
        vec![CopperItem::Region {
            layer: 0,
            contour: square(1.0, 1.0, 5.0, 7.0),
            holes: vec![],
            net: None,
        }],
        vec![Graphic::Area {
            layer: 3,
            contour: square(1.0, 1.0, 9.0, 7.0),
            holes: vec![square(2.0, 2.0, 3.0, 4.0)],
            owner: None,
        }],
    );
    b.outline.outer = square(0.0, 0.0, 10.0, 10.0);
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    let laminate_ink = area(named(&list, "Silkscreen top"));
    let copper_ink = area(named(&list, "Silkscreen top over copper"));
    // The shared skirt is thinned once, so its edge may sit up to THIN inside x=5.010
    // (never inside the copper): the 6 mm of crossing ink moves by at most 6*THIN.
    assert!(
        laminate_ink > 23.94 - 0.001 && laminate_ink < 23.94 + 6.0 * thin::THIN + 0.001,
        "{laminate_ink}"
    );
    assert!(
        (laminate_ink + copper_ink - 46.0).abs() < 0.001,
        "{copper_ink}"
    );
    // The same area on copper draws its holes too, through the shared graphics path.
    b.copper.clear();
    if let Graphic::Area { layer, .. } = &mut b.graphics[0] {
        *layer = 0;
    }
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    assert!((area(named(&list, "Copper top")) - 46.0).abs() < 0.001);
}

#[test]
fn hand_drawn_openings_cut_both_coats_and_ink_on_only_their_side() {
    // We have a 10*10 board with copper at x=0..5 and ink covering the board.
    // The opening at x=2..8, y=2..8 removes 36 - 2*2 = 32 mm2.
    // We split both coats at x=5.010, including the copper's 0.010 mm skirt:
    // over copper we keep 5.010*10 - ((5.010 - 2)*6 - (5.010 - 4)*2)
    // = 50.1 - 16.04 = 34.06 mm2; over laminate we keep 68 - 34.06
    // = 33.94 mm2. The skirt transfers 0.010*(10 - 6 + 2) = 0.06 mm2
    // between coats. We still finish only the actual copper: 3*6 - 1*2 = 16 mm2.
    let mut b = board(
        vec![CopperItem::Region {
            layer: 0,
            contour: square(0.0, 0.0, 5.0, 10.0),
            holes: vec![],
            net: None,
        }],
        vec![Graphic::Area {
            layer: 3,
            contour: square(0.0, 0.0, 10.0, 10.0),
            holes: vec![],
            owner: None,
        }],
    );
    b.outline.outer = square(0.0, 0.0, 10.0, 10.0);
    b.mask_openings.push(board_model::MaskOpening {
        side: Side::Top,
        contour: square(2.0, 2.0, 8.0, 8.0),
        holes: vec![square(4.0, 4.0, 6.0, 6.0)],
    });
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    // The thinned skirt edge may sit up to THIN inside x=5.010, so up to 6*THIN of the
    // 6 mm crossing moves from over copper to over laminate; each pair still sums to 68.
    for kind in ["Solder mask", "Silkscreen"] {
        let low = area(named(&list, &format!("{kind} top")));
        let high = area(named(&list, &format!("{kind} top over copper")));
        assert!(
            low > 33.94 - 0.001 && low < 33.94 + 6.0 * thin::THIN + 0.001,
            "{kind}: {low}"
        );
        assert!((low + high - 68.0).abs() < 0.001, "{kind}: {low} + {high}");
    }
    assert!((area(named(&list, "Solder mask bottom")) - 100.0).abs() < 0.001);
    assert!((area(named(&list, "Finish top")) - 16.0).abs() < 0.001);
    // A second opening on the bottom leaves the top unchanged.
    b.mask_openings.push(board_model::MaskOpening {
        side: Side::Bottom,
        contour: square(1.0, 1.0, 3.0, 4.0),
        holes: vec![],
    });
    let (list, _) = overlays(&b, 1.6, "Board");
    assert!((area(&whole(&list, "Solder mask top")) - 68.0).abs() < 0.001);
    assert!((area(named(&list, "Solder mask bottom")) - 94.0).abs() < 0.001);
}

#[test]
fn bottom_pad_geometry_controls_copper_finish_and_openings() {
    let mut item = square_pad(2);
    if let CopperItem::Pad {
        at,
        size_x,
        size_y,
        bottom,
        hole,
        mask_expansion,
        rotation_deg,
        ..
    } = &mut item
    {
        *at = p(5.0, 5.0);
        *size_x = 2.0;
        *size_y = 3.0;
        *bottom = Some((PadShape::Rectangle, 4.0, 2.0));
        *hole = Some(board_model::Hole::Round { diameter: 1.0 });
        *mask_expansion = [Some(0.0), Some(0.5)];
        *rotation_deg = 90.0;
    }
    let mut b = board(vec![item], vec![]);
    b.outline.outer = square(0.0, 0.0, 10.0, 10.0);
    // The drill is approximated by a regular 32-gon of radius 0.5.
    // Its area is n*r^2*sin(2*pi/n)/2.
    let hole_area = 32.0 * 0.25 * (2.0 * PI / 32.0).sin() / 2.0;
    for polygon in [false, true] {
        if polygon {
            b.copper = vec![CopperItem::PolygonPad {
                number: None,
                net: None,
                inner: Vec::new(),
                layer: 2,
                at: p(5.0, 5.0),
                shapes: vec![square(4.0, 3.5, 6.0, 6.5)],
                bottom: Some(vec![square(3.0, 4.0, 7.0, 6.0)]),
                hole: Some(board_model::Hole::Round { diameter: 1.0 }),
                plated: true,
                owner: None,
                tented: [None, None],
                mask_expansion: [Some(0.0), Some(0.0)],
            }];
        }
        let (list, notes) = overlays(&b, 1.6, "Board");
        assert!(notes.is_empty(), "{notes:?}");
        // Top 2*3, bottom 4*2, each with its drill removed. Finish covers both.
        for (side, expected) in [("top", 6.0), ("bottom", 8.0)] {
            for kind in ["Copper", "Finish"] {
                assert!(
                    (area(named(&list, &format!("{kind} {side}"))) - (expected - hole_area)).abs()
                        < 0.001
                );
            }
        }
        // The rectangle turns 90 degrees about (5,5): its bottom long axis
        // reaches y=7, while the polygon's board coordinates reach x=7.
        for kind in ["Copper", "Finish"] {
            let bottom = named(&list, &format!("{kind} bottom"));
            assert_eq!(covers(bottom, 5.0, 6.5), !polygon);
            assert_eq!(covers(bottom, 6.5, 5.0), polygon);
            assert!(!covers(bottom, -5.0, 6.5));
            assert!(!covers(bottom, 5.0, 5.0)); // drill
        }
        assert!((area(&whole(&list, "Solder mask top")) - 94.0).abs() < 0.001);
        // Bottom rectangular opening grows to 5*3; polygon uses zero expansion: 4*2.
        let expected = if polygon { 92.0 } else { 85.0 };
        assert!((area(&whole(&list, "Solder mask bottom")) - expected).abs() < 0.001);
    }
}

#[test]
fn unknown_mask_opacity_uses_default_and_ink_stays_opaque() {
    let mut b = board(
        vec![CopperItem::Region {
            layer: 0,
            contour: square(1.0, 1.0, 2.0, 3.0),
            holes: vec![],
            net: None,
        }],
        vec![Graphic::Area {
            layer: 3,
            contour: square(1.0, 1.0, 3.0, 3.0),
            holes: vec![],
            owner: None,
        }],
    );
    b.outline.outer = square(0.0, 0.0, 10.0, 10.0);
    let color = |opacity| board_model::Color {
        r: 10,
        g: 20,
        b: 30,
        opacity,
    };
    b.appearance.top_solder_mask = Some(color(None));
    for opacity in [None, Some(0.0), Some(0.4), Some(1.0)] {
        b.appearance.top_silkscreen = Some(color(opacity));
        let (list, notes) = overlays(&b, 1.6, "Board");
        assert!(notes.is_empty(), "{notes:?}");
        let silk = whole(&list, "Silkscreen top");
        // Ink stays opaque for every file value, so no opacity key is serialized.
        for name in ["Silkscreen top", "Silkscreen top over copper"] {
            assert!(named(&list, name).get("opacity").is_none());
        }
        assert_eq!(named(&list, "Solder mask top")["opacity"], 0.75);
        // The 1*2 copper splits the 2*2 ink into two equal coats.
        // Opacity changes no geometry: total ink 4 and total mask 100 mm2.
        assert!((area(&silk) - 4.0).abs() < 0.001);
        assert!((area(&whole(&list, "Solder mask top")) - 100.0).abs() < 0.001);
    }
}

#[test]
fn filled_ink_is_cut_by_pad_openings_and_drills() {
    // Ink covers 100 mm2. A 1*1 pad opens 1.2*1.2 = 1.44 mm2.
    // A separate plated drill removes a regular 32-gon of radius 0.5:
    // area = 32*0.5^2*sin(2*pi/32)/2.
    let mut pad = square_pad(0);
    if let CopperItem::Pad { at, .. } = &mut pad {
        *at = p(2.0, 2.0);
    }
    let drill = CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        layer: 2,
        at: p(7.0, 7.0),
        shape: PadShape::Rectangle,
        size_x: 2.0,
        size_y: 2.0,
        bottom: None,
        rotation_deg: 0.0,
        hole: Some(board_model::Hole::Round { diameter: 1.0 }),
        plated: true,
        owner: None,
        tented: [Some(true), Some(true)],
        mask_expansion: [None, None],
    };
    let b = board(
        vec![pad, drill],
        vec![Graphic::Area {
            layer: 3,
            contour: square(0.0, 0.0, 10.0, 10.0),
            holes: vec![],
            owner: None,
        }],
    );
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    let hole_area = 32.0 * 0.25 * (2.0 * PI / 32.0).sin() / 2.0;
    assert!((area(&whole(&list, "Silkscreen top")) - (100.0 - 1.44 - hole_area)).abs() < 0.001);
}

#[test]
fn unusable_and_over_budget_areas_are_noted() {
    let mut b = board(
        vec![],
        vec![Graphic::Area {
            layer: 3,
            contour: square(1.0, 1.0, 3.0, 3.0),
            holes: vec![],
            owner: None,
        }],
    );
    b.mask_openings.push(board_model::MaskOpening {
        side: Side::Top,
        contour: Contour::default(),
        holes: vec![],
    });
    let (list, notes) = overlays_within(&b, 1.6, "Board", 100, 0, MAX_SOLID_FACES);
    assert!(list.is_empty());
    // Four line points exceed zero budget: one budget drop. The empty opening
    // needs zero points but has no polygon: one unusable item, counted separately.
    assert_eq!(messages(&notes), [
        "1 drawn area(s) left out, the smallest first: the drawing budget of 0 points is used up (1 on \"Top Overlay\")",
        "1 copper, silkscreen, graphic, or mask opening item(s) have unusable sizes or layers and were left out",
    ]);
    assert!(notes.iter().all(|n| n["severity"] == "Dropped"));
}

#[test]
fn curved_areas_charge_their_flattened_points() {
    let circle = Contour {
        segments: vec![Segment::Arc {
            center: p(5.0, 5.0),
            radius: 1.0,
            start_deg: 0.0,
            end_deg: 360.0,
            clockwise: false,
        }],
    };
    // A radius-1 circle uses 32 steps plus its repeated endpoint, not 4097.
    // 100 areas and 100 openings therefore cost 200*33 = 6600 points.
    let mut b = board(
        vec![],
        vec![
            Graphic::Area {
                layer: 3,
                contour: circle.clone(),
                holes: vec![],
                owner: None,
            };
            100
        ],
    );
    b.mask_openings = vec![
        board_model::MaskOpening {
            side: Side::Bottom,
            contour: circle,
            holes: vec![],
        };
        100
    ];
    let (list, notes) = overlays_within(&b, 1.6, "Board", 100, 6600, MAX_SOLID_FACES);
    assert!(notes.is_empty(), "{notes:?}");
    assert!(covers(named(&list, "Silkscreen top"), 5.0, 5.0));
    let mut budget = 32;
    let mut counts = HoleCounts::default();
    let opening = &b.mask_openings[0];
    assert!(drawn_region(
        &Geometry::for_format(false, false),
        &opening.contour,
        &[],
        &mut budget,
        &mut counts
    )
    .is_empty());
    assert_eq!(counts.budget_dropped, 1);
    assert_eq!(budget, 32);
}

#[test]
fn bottom_filled_graphic_keeps_board_coordinates_and_extrudes_down() {
    let mut b = board(vec![], vec![]);
    b.layers.push(Layer {
        name: "Bottom Overlay".into(),
        kind: LayerKind::Silkscreen,
        side: Some(Side::Bottom),
        position: None,
        purpose: None,
        pair: None,
        counts: None,
    });
    b.graphics.push(Graphic::Area {
        layer: 6,
        contour: square(2.0, 3.0, 6.0, 5.0),
        holes: vec![square(3.0, 3.5, 4.0, 4.5)],
        owner: None,
    });
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    let silk = named(&list, "Silkscreen bottom");
    // Bottom mirrors the stack in Z; board coordinates already include placement.
    assert_eq!(silk["z"], -0.015);
    assert!(covers(silk, 5.0, 4.0));
    assert!(!covers(silk, 3.5, 4.0));
    assert!(!covers(silk, -5.0, 4.0));
    assert!(!covers(silk, 5.0, -4.0));
}

#[test]
fn single_face_pads_ignore_bottom_overrides_and_keep_position_and_rotation() {
    for layer in [0, 1] {
        for polygon in [false, true] {
            let mut item = square_pad(layer);
            if let CopperItem::Pad {
                at,
                size_x,
                size_y,
                bottom,
                rotation_deg,
                mask_expansion,
                ..
            } = &mut item
            {
                *at = p(5.0, 4.0);
                *size_x = 4.0;
                *size_y = 1.0;
                *rotation_deg = 90.0;
                *bottom = Some((PadShape::Rectangle, 8.0, 8.0));
                *mask_expansion = [Some(0.0), Some(0.0)];
            }
            if polygon {
                item = CopperItem::PolygonPad {
                    number: None,
                    net: None,
                    inner: Vec::new(),
                    layer,
                    at: p(5.0, 4.0),
                    shapes: vec![square(4.5, 2.0, 5.5, 6.0)],
                    bottom: Some(vec![square(1.0, 0.0, 9.0, 8.0)]),
                    hole: None,
                    plated: false,
                    owner: None,
                    tented: [None, None],
                    mask_expansion: [Some(0.0), Some(0.0)],
                };
            }
            let mut b = board(vec![item], vec![]);
            b.outline.outer = square(0.0, 0.0, 10.0, 10.0);
            let (list, notes) = overlays(&b, 1.6, "Board");
            assert_eq!(
                messages(&notes),
                ["1 pad(s) have bottom geometry, which is ignored"]
            );
            assert_eq!(notes[0]["severity"], "Info");
            let side = if layer == 0 { "top" } else { "bottom" };
            for kind in ["Copper", "Finish"] {
                let shape = named(&list, &format!("{kind} {side}"));
                // A 4x1 rectangle turned 90 degrees about (5,4) runs along Y.
                assert!(covers(shape, 5.0, 5.5));
                assert!(!covers(shape, 6.5, 4.0));
                assert!(!covers(shape, -5.0, 5.5));
            }
            let mask = whole(&list, &format!("Solder mask {side}"));
            assert!(!covers(&mask, 5.0, 5.5));
            assert!(covers(&mask, 6.5, 4.0));
        }
    }
}

#[test]
fn a_through_pad_with_one_empty_side_is_one_unusable_item() {
    for diameter in [0.0, 0.2] {
        let mut item = square_pad(2);
        if let CopperItem::Pad {
            at, bottom, hole, ..
        } = &mut item
        {
            *at = p(5.0, 5.0);
            *bottom = Some((PadShape::Rectangle, 0.0, 1.0));
            *hole = Some(board_model::Hole::Round { diameter });
        }
        let (list, notes) = overlays(&board(vec![item], vec![]), 1.6, "Board");
        assert!(covers(named(&list, "Copper top"), 5.3, 5.0));
        // One empty side is one failed pad, even if its drill is also unusable.
        assert_eq!(
            messages(&notes),
            ["1 copper or silkscreen item(s) have unusable sizes or layers and were left out"]
        );
    }
}

#[test]
fn a_graphic_line_on_copper_is_drawn_under_the_mask() {
    let mut b = board(
        vec![],
        vec![Graphic::Line {
            layer: 0,
            from: p(2.0, 3.0),
            to: p(8.0, 3.0),
            width: 1.0,
            owner: None,
        }],
    );
    b.outline.outer = square(0.0, 0.0, 10.0, 10.0);
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    for name in ["Copper top", "Solder mask top over copper"] {
        assert!(covers(named(&list, name), 5.0, 3.0));
        assert!(!covers(named(&list, name), 5.0, 4.0));
    }
    assert_eq!(area_or_zero(&list, "Finish top"), 0.0);
}

#[test]
fn area_presence_selects_the_expanded_note_vocabulary() {
    for area_present in [false, true] {
        for opening_present in [false, true] {
            let mut b = board(vec![track(0, p(1.0, 1.0), p(2.0, 1.0), 0.0)], vec![]);
            if area_present {
                b.graphics.push(Graphic::Area {
                    layer: 3,
                    contour: square(3.0, 3.0, 4.0, 4.0),
                    holes: vec![],
                    owner: None,
                });
            }
            if opening_present {
                b.mask_openings.push(board_model::MaskOpening {
                    side: Side::Bottom,
                    contour: square(6.0, 6.0, 7.0, 7.0),
                    holes: vec![],
                });
            }
            let (_, notes) = overlays(&b, 1.6, "Board");
            // The same zero-width track fails once in every case. Only the
            // presence of areas or manual openings changes the note vocabulary.
            let expected = if area_present || opening_present {
                "1 copper, silkscreen, graphic, or mask opening item(s) have unusable sizes or layers and were left out"
            } else {
                "1 copper or silkscreen item(s) have unusable sizes or layers and were left out"
            };
            assert_eq!(messages(&notes), [expected]);
        }
    }
}

/// Read the exported geometry back so coverage includes every point, not just the centerline.
fn exported_shape(overlay: &Value) -> MultiPolygon {
    let ring = |value: &Value| {
        LineString::new(
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|point| Coord {
                    x: point[0].as_f64().unwrap(),
                    y: point[1].as_f64().unwrap(),
                })
                .collect(),
        )
    };
    MultiPolygon::new(
        overlay["areas"]
            .as_array()
            .unwrap()
            .iter()
            .map(|area| {
                Polygon::new(
                    ring(&area["outer"]),
                    area["holes"].as_array().unwrap().iter().map(ring).collect(),
                )
            })
            .collect(),
    )
}

#[test]
fn tented_hairline_tracks_are_fully_covered_without_overlapping_mask_pieces() {
    use geo::Area;

    // We cover a vertical and a diagonal track, including one narrower than THIN.
    for width in [0.05, thin::THIN / 2.0] {
        for (from, to) in [(p(2.0, 2.0), p(2.0, 4.0)), (p(2.0, 2.0), p(4.0, 3.0))] {
            for layer in [0, 1] {
                let mut b = board(
                    vec![track(layer, from, to, width)],
                    vec![Graphic::Line {
                        layer: 3,
                        from: p(1.0, 3.0),
                        to: p(5.0, 3.0),
                        width: 0.2,
                        owner: None,
                    }],
                );
                b.outline.outer = square(0.0, 0.0, 6.0, 6.0);
                let opaque = board_model::Color {
                    r: 31,
                    g: 95,
                    b: 58,
                    opacity: Some(1.0),
                };
                b.appearance.top_solder_mask = Some(opaque);
                b.appearance.bottom_solder_mask = Some(opaque);
                let (list, notes) = overlays(&b, 1.6, "Board");
                assert!(notes.is_empty(), "{notes:?}");
                let side = if layer == 0 { "top" } else { "bottom" };
                assert_eq!(
                    named(&list, &format!("Solder mask {side} over copper"))["opacity"],
                    1.0
                );
                let copper = exported_shape(named(&list, &format!("Copper {side}")));
                let high = exported_shape(named(&list, &format!("Solder mask {side} over copper")));
                let low = exported_shape(named(&list, &format!("Solder mask {side}")));
                assert!(copper.unsigned_area() > 0.0);
                assert!(
                    copper.difference(&high).unsigned_area() < 1e-10,
                    "bare copper: width {width}, {from:?} to {to:?}, {side}"
                );
                assert!(high.intersection(&low).unsigned_area() < 1e-10);
                assert!((high.union(&low).unsigned_area() - 36.0).abs() < 1e-8);
                if layer == 0 {
                    let silk = exported_shape(named(&list, "Silkscreen top over copper"));
                    assert!(
                        silk.difference(&high).unsigned_area() < 1e-7,
                        "width {width}, {from:?} to {to:?}: {}",
                        silk.difference(&high).unsigned_area()
                    );
                }
            }
        }
    }
}

#[cfg(feature = "altium")]
#[test]
fn dense_board_mask_covers_tented_copper() {
    use board_model::InputFormat;
    use geo::Area;

    let read = altium_pcbdoc::Altium
        .read(include_bytes!(
            "../../../altium-pcbdoc/tests/boards/dense-board.PcbDoc"
        ))
        .unwrap();
    let (list, notes) = overlays(&read.board, read.board.thickness.unwrap(), "Board");
    assert!(messages(&notes)
        .iter()
        .all(|m| !m.starts_with("Solder mask")));
    for side in ["top", "bottom"] {
        let copper = exported_shape(named(&list, &format!("Copper {side}")));
        let finish = exported_shape(named(&list, &format!("Finish {side}")));
        let high = exported_shape(named(&list, &format!("Solder mask {side} over copper")));
        let low = exported_shape(named(&list, &format!("Solder mask {side}")));
        // We check copper under the mask, excluding intentional openings and drills.
        // The finish is independently thinned, so it cannot define the openings exactly.
        let tented = copper.intersection(&high.union(&low));
        let bare = tented.difference(&high).unsigned_area();
        assert!(finish.unsigned_area() > 0.0);
        // Export rounds coordinates to 0.000001 mm; boolean cuts of those rounded
        // edges leave sub-micrometer-square residuals. We allow 0.000001 mm2.
        assert!(bare < 1e-6, "{side}: {bare} mm2 of bare copper under mask");
        assert!(high.intersection(&low).unsigned_area() < 1e-8);
    }
}

#[test]
fn a_mask_piece_smaller_than_the_sliver_cutoff_still_covers_copper() {
    use geo::Area;

    for width in [0.05, thin::THIN / 2.0] {
        // We place most of the track outside the face. Only its round tip and skirt
        // reach inside, leaving a mask piece smaller than MIN_AREA after clipping.
        let mut b = board(
            vec![track(0, p(2.0, -2.0), p(2.0, -0.3 * width), width)],
            vec![],
        );
        b.outline.outer = square(0.0, 0.0, 6.0, 6.0);
        let (list, notes) = overlays(&b, 1.6, "Board");
        assert!(notes.is_empty(), "{notes:?}");
        let copper = exported_shape(named(&list, "Copper top"));
        let high = exported_shape(named(&list, "Solder mask top over copper"));
        let face = exported_shape(named(&list, "Laminate top"));
        let tip = copper.intersection(&face);
        assert!(tip.unsigned_area() > 0.0);
        assert!(high.unsigned_area() > 0.0 && high.unsigned_area() < thin::MIN_AREA);
        assert!(tip.difference(&high).unsigned_area() < 1e-8);
    }
}

/// CC0 fixtures and their exact dimensions are documented beside the boards. Measure only
/// overlay construction and serialization, excluding file parsing, with one warmup and 3 runs.
#[cfg(all(feature = "altium", feature = "kicad"))]
fn overlay_fixtures() -> Vec<(&'static str, board_model::ReadOutcome)> {
    use board_model::InputFormat;
    vec![
        (
            "Altium dense-board",
            altium_pcbdoc::Altium
                .read(include_bytes!(
                    "../../../altium-pcbdoc/tests/boards/dense-board.PcbDoc"
                ))
                .unwrap(),
        ),
        (
            "Altium all-features",
            altium_pcbdoc::Altium
                .read(include_bytes!(
                    "../../../altium-pcbdoc/tests/boards/all-features.PcbDoc"
                ))
                .unwrap(),
        ),
        (
            "KiCad all-features",
            kicad_pcb::KiCad
                .read(include_bytes!(
                    "../../../kicad-pcb/tests/boards/k10-all-features.kicad_pcb"
                ))
                .unwrap(),
        ),
    ]
}

#[cfg(all(feature = "altium", feature = "kicad"))]
#[test]
#[ignore = "release measurement; run explicitly with --ignored --nocapture"]
fn measure_fixture_overlays() {
    for (name, read) in overlay_fixtures() {
        let run = || {
            super::overlays(
                &read.board,
                &read.fonts,
                read.board.thickness.unwrap(),
                "Board",
                Copper::Outer,
            )
        };
        let _ = run();
        let mut times = Vec::new();
        for _ in 0..3 {
            let start = std::time::Instant::now();
            let (list, notes) = run();
            times.push(start.elapsed().as_secs_f64());
            let points: usize = list.iter().map(|o| faces(&exported_shape(o))).sum();
            assert!(
                !notes.iter().any(|n| n["message"]
                    .as_str()
                    .unwrap()
                    .contains("could not be built")),
                "{notes:?}"
            );
            println!(
                "{name}: {points} estimated faces, {:.6} s",
                times.last().unwrap()
            );
        }
    }
}

#[cfg(all(feature = "altium", feature = "kicad"))]
#[test]
fn fixture_mask_and_silk_rings_are_valid_after_export() {
    use geo::{Area, Validation};
    for (name, read) in overlay_fixtures() {
        let (list, notes) = super::overlays(
            &read.board,
            &read.fonts,
            read.board.thickness.unwrap(),
            "Board",
            Copper::Outer,
        );
        assert!(!list.is_empty(), "{name}: {notes:?}");
        for side in ["top", "bottom"] {
            let prefix = format!("Silkscreen {side}:");
            assert!(
                messages(&notes)
                    .iter()
                    .filter(|m| m.starts_with(&prefix))
                    .count()
                    <= 1
            );
        }
        for overlay in list
            .iter()
            .filter(|o| matches!(o["kind"].as_str(), Some("mask" | "silkscreen")))
        {
            let shape = exported_shape(overlay);
            for p in shape.iter() {
                for ring in std::iter::once(p.exterior()).chain(p.interiors()) {
                    assert!(ring.0.len() >= 4, "{name}: {}", overlay["name"]);
                    let ring = geo::Polygon::new(ring.clone(), vec![]);
                    assert!(ring.unsigned_area() >= 1e-6, "{name}: {}", overlay["name"]);
                    assert!(
                        ring.is_valid(),
                        "{name}: {}: {:?}",
                        overlay["name"],
                        ring.validation_errors()
                    );
                }
            }
        }
    }
}

#[test]
fn the_shared_skirt_is_thinned_and_still_contains_all_copper() {
    use geo::Area;
    let copper = geo::MultiPolygon::new(vec![stroke(p(0.0, 0.0), p(10.0, 2.0), 0.0025).unwrap()]);
    let dense = copper.union(&copper.buffer(MASK_COAT));
    let skirt = mask_skirt(&copper);
    assert!(faces(&skirt) < faces(&dense));
    assert!(copper.difference(&skirt).unsigned_area() < 1e-12);
}

#[test]
fn split_filter_counts_degenerate_rings_and_keeps_small_copper_pieces() {
    let rect = |x, y, w, h| contour(&square(x, y, x + w, y + h)).unwrap();
    let small = rect(0.0, 0.0, 0.02, 0.02);
    let empty = rect(2.0, 0.0, 0.02, 0.02);
    let zero = geo::Polygon::new(
        geo::LineString::from(vec![(3.0, 0.0), (4.0, 0.0), (5.0, 0.0), (3.0, 0.0)]),
        vec![],
    );
    let crossing = geo::Polygon::new(
        geo::LineString::from(vec![
            (6.0, 0.0),
            (8.0, 2.0),
            (6.0, 2.0),
            (9.0, 0.0),
            (6.0, 0.0),
        ]),
        vec![],
    );
    let bad_hole = geo::Polygon::new(
        rect(10.0, 0.0, 2.0, 2.0).exterior().clone(),
        vec![rect(10.5, 0.5, 0.0001, 0.0001).exterior().clone()],
    );
    let (out, n) = split_pieces(
        geo::MultiPolygon::new(vec![small.clone(), empty, zero, crossing, bad_hole]),
        &geo::MultiPolygon::new(vec![small.clone()]),
        false,
    );
    assert_eq!(n, 4);
    assert_eq!(out.0.len(), 2);
    assert!(out.0.contains(&small));
    assert!(out.0.iter().all(|p| p.interiors().is_empty()));
}

#[test]
fn undrilled_pads_report_unused_bottom_geometry_on_every_layer() {
    for layer in [0, 1, 2, 4, 5, usize::MAX] {
        for polygon in [false, true] {
            let mut item = square_pad(layer);
            if let CopperItem::Pad { bottom, .. } = &mut item {
                *bottom = Some((PadShape::Rectangle, 8.0, 8.0));
            }
            if polygon {
                item = CopperItem::PolygonPad {
                    number: None,
                    net: None,
                    inner: Vec::new(),
                    layer,
                    at: p(5.0, 5.0),
                    shapes: vec![square(4.0, 4.0, 6.0, 6.0)],
                    bottom: Some(vec![square(1.0, 1.0, 9.0, 9.0)]),
                    hole: None,
                    plated: false,
                    owner: None,
                    tented: [None, None],
                    mask_expansion: [None, None],
                };
            }
            let mut b = board(vec![item], vec![]);
            b.layers[4].position = Some(board_model::StackPosition {
                depth: 0.8,
                thickness: 0.035,
            });
            let (_, notes) = super::overlays(&b, &[], 1.6, "Board", Copper::All);
            assert!(
                notes.iter().any(|n| n["severity"] == "Info"
                    && n["message"] == "1 pad(s) have bottom geometry, which is ignored"),
                "{layer}, {polygon}: {notes:?}"
            );
        }
    }
}

#[test]
fn unusable_layers_do_not_spend_the_silk_drawing_budget() {
    let large = Contour {
        segments: vec![Segment::Arc {
            center: p(5.0, 5.0),
            radius: 1000.0,
            start_deg: 0.0,
            end_deg: 360.0,
            clockwise: false,
        }],
    };
    let mut b = board(
        vec![],
        vec![
            Graphic::Area {
                layer: 5,
                contour: large,
                holes: vec![],
                owner: None,
            };
            100
        ],
    );
    b.graphics.push(Graphic::Area {
        layer: 3,
        contour: square(1.0, 1.0, 3.0, 3.0),
        holes: vec![],
        owner: None,
    });
    // One large mechanical area would use the entire budget. We skip all
    // 100 before charging it, leaving room for the 2*2 = 4 mm2 of silk.
    let budget = arc_steps(1000.0, 360.0) + 1;
    let (list, notes) = overlays_within(&b, 1.6, "Board", 100, budget, MAX_SOLID_FACES);
    assert!((area(named(&list, "Silkscreen top")) - 4.0).abs() < 0.001);
    assert_eq!(
        messages(&notes),
        ["100 graphic(s) on layers other than copper and silkscreen are not drawn yet"]
    );
}

#[test]
fn openings_use_the_item_budget_left_after_copper_and_graphics() {
    let mut b = board(
        vec![track(0, p(0.0, 0.0), p(1.0, 0.0), 0.0); MAX_ITEMS - 2],
        vec![Graphic::Line {
            layer: 5,
            from: p(0.0, 0.0),
            to: p(1.0, 0.0),
            width: 0.0,
            owner: None,
        }],
    );
    b.outline.outer = square(0.0, 0.0, 10.0, 10.0);
    b.mask_openings = vec![
        board_model::MaskOpening {
            side: Side::Top,
            contour: square(1.0, 1.0, 3.0, 3.0),
            holes: vec![],
        },
        board_model::MaskOpening {
            side: Side::Bottom,
            contour: square(1.0, 1.0, 3.0, 3.0),
            holes: vec![],
        },
    ];
    let (list, notes) = overlays(&b, 1.6, "Board");
    // Copper and the graphic leave one slot: top loses 2*2, bottom stays 10*10.
    assert!((area(named(&list, "Solder mask top")) - 96.0).abs() < 0.001);
    assert!((area(named(&list, "Solder mask bottom")) - 100.0).abs() < 0.001);
    assert!(notes.iter().any(|n| n["severity"] == "Dropped"
        && n["message"] == "1 copper, graphic, mask opening, or text item(s) past the first 200000 were not drawn"));
}

#[test]
fn mixed_regions_and_areas_name_both_in_hole_notes() {
    for (holes, budget, expected) in [
        (vec![Contour::default()], 100, "1 hole(s) of copper regions and drawn areas could not be drawn and were left filled"),
        (vec![Contour::default(); MAX_REGION_HOLES + 1], 100, "1 hole(s) past the first 10000 of a copper region or drawn area were not cut from it"),
        (vec![square(1.0, 1.0, 2.0, 2.0)], 0, "1 copper region(s) and drawn area(s) are drawn solid: the board's holes went past 200000 vertices"),
    ] {
        let b = board(
            vec![CopperItem::Region {
                layer: 0,
                contour: square(0.0, 0.0, 4.0, 4.0),
                holes,
                net: None,
            }],
            vec![Graphic::Area {
                layer: 3,
                contour: square(5.0, 5.0, 6.0, 6.0),
                holes: vec![],
                owner: None,
            }],
        );
        let (_, notes) = overlays_within(&b, 1.6, "Board", 100, budget, MAX_SOLID_FACES);
        assert!(messages(&notes).iter().any(|m| m == expected), "{notes:?}");
    }
}

#[test]
fn pile_union_keeps_polygon_and_text_order_without_cloning() {
    let mut pile = Pile::default();
    for i in 0..500 {
        let at = p(f64::from(i % 25) * 2.0, f64::from(i / 25) * 2.0);
        pile.polygons.extend(circle(at, 0.6));
        pile.outlined.extend(circle(p(at.x + 0.6, at.y), 0.4));
    }
    let previous: Vec<Polygon> = pile
        .polygons
        .iter()
        .chain(&pile.outlined)
        .cloned()
        .collect();
    assert_eq!(pile.union(), geo::unary_union(&previous));
}

#[test]
fn large_independent_mask_skirts_still_cover_every_copper_island() {
    let copper = MultiPolygon::new(
        (0..4200)
            .filter_map(|i| {
                circle(
                    Point {
                        x: f64::from(i % 100) * 2.0,
                        y: f64::from(i / 100) * 2.0,
                    },
                    0.35,
                )
            })
            .collect(),
    );
    let skirt = mask_skirt(&copper);
    assert!(copper.difference(&skirt).0.is_empty());
    assert_eq!(skirt.0.len(), copper.0.len());
}

#[test]
fn repeated_rounded_mask_holes_keep_coordinates_and_report_invalid_rings() {
    let rectangle = |x: f64, y: f64, side: f64| {
        LineString::from(vec![
            (x, y),
            (x + side, y),
            (x + side, y + side),
            (x, y + side),
            (x, y),
        ])
    };
    let valid_holes: Vec<_> = (0..4200)
        .map(|i| {
            rectangle(
                2.0 + f64::from(i % 100) * 2.0,
                2.0 + f64::from(i / 100) * 2.0,
                0.5,
            )
        })
        .collect();
    let exterior = rectangle(0.0, 0.0, 240.0);
    let mut holes = valid_holes.clone();
    // We add one nonzero-area crossing and one ring that collapses at 1 nm precision.
    holes.push(LineString::from(vec![
        (210.0, 2.0),
        (212.0, 4.0),
        (210.0, 5.0),
        (213.0, 2.0),
        (210.0, 2.0),
    ]));
    holes.push(rectangle(220.0, 2.0, 0.000_000_000_4));
    let shape = MultiPolygon::new(vec![Polygon::new(exterior.clone(), holes)]);
    let (actual, dropped) = split_pieces(shape, &MultiPolygon::new(vec![]), false);
    assert_eq!(dropped, 2);
    assert_eq!(
        actual,
        MultiPolygon::new(vec![Polygon::new(exterior, valid_holes)])
    );
}

#[test]
fn flat_mask_covers_copper_with_one_coat_and_one_ink_height() {
    use geo::Contains;
    for (side, copper, silk_layer, face, sign) in
        [("top", 0, 3, 1.6, 1.0), ("bottom", 1, 6, 0.0, -1.0)]
    {
        let mut b = stacked_board(copper, silk_layer);
        b.graphics = vec![Graphic::Line {
            layer: silk_layer,
            from: p(2.0, 8.0),
            to: p(12.0, 8.0),
            width: 0.2,
            owner: None,
        }];
        // A 2 x 2 explicit opening, independent of the pad opening.
        b.mask_openings.push(board_model::MaskOpening {
            side: if side == "top" {
                Side::Top
            } else {
                Side::Bottom
            },
            contour: square(9.0, 4.0, 11.0, 6.0),
            holes: vec![],
        });
        for mode in [Mask::Conformal, Mask::Flat] {
            let (list, notes) =
                super::overlays_with_mask(&b, &[], 1.6, "Board", Copper::Outer, mode);
            assert!(notes.is_empty(), "{notes:?}");
            let mask = named(&list, &format!("Solder mask {side}"));
            let ink = named(&list, &format!("Silkscreen {side}"));
            if mode == Mask::Flat {
                assert!(!list
                    .iter()
                    .any(|o| o["name"].as_str().unwrap().ends_with(" over copper")));
                assert_eq!(mask["z"], face);
                assert_eq!(mask["thickness"], 0.045);
                assert!((ink["z"].as_f64().unwrap() - (face + sign * 0.045)).abs() < 0.001);
                assert_eq!(ink["thickness"], 0.015);
                let shape = exported_shape(mask);
                assert!(
                    shape.contains(&geo::Point::new(5.0, 8.0)),
                    "mask covers the track"
                );
                assert!(!shape.contains(&geo::Point::new(15.0, 5.0)), "pad opening");
                assert!(
                    !shape.contains(&geo::Point::new(10.0, 5.0)),
                    "explicit opening"
                );
                // 200 mm2 minus a 2.2 x 2.2 pad opening and a 2 x 2 explicit opening.
                assert!((area(mask) - (200.0 - 2.2 * 2.2 - 4.0)).abs() < 0.001);
                assert_eq!(mask["areas"][0]["holes"].as_array().unwrap().len(), 2);
            } else {
                assert!((mask["z"].as_f64().unwrap() - (face + sign * 0.005)).abs() < 0.001);
                assert_eq!(mask["thickness"], 0.010);
                assert_eq!(
                    named(&list, &format!("Solder mask {side} over copper"))["thickness"],
                    0.040
                );
                assert_eq!(
                    named(&list, &format!("Silkscreen {side} over copper"))["thickness"],
                    0.015
                );
                assert_eq!(list, overlays(&b, 1.6, "Board").0);
            }
        }
        let (flat, notes) = super::overlays_within_mask(
            &b,
            &[],
            1.6,
            "Board",
            Copper::Outer,
            Mask::Flat,
            MAX_TEXT_SEGMENTS,
            POINTS,
            0,
        );
        assert!(!notes.is_empty());
        for (name, lift) in [("Solder mask", 0.007), ("Silkscreen", 0.01)] {
            let o = named(&flat, &format!("{name} {side}"));
            assert!(o.get("thickness").is_none());
            assert!((o["z"].as_f64().unwrap() - (face + sign * lift)).abs() < 0.001);
        }
    }
}

/// A plated 3 x 2 rectangle on Multi-Layer at (5, 5), turned 90, with a slot 0.8 x 2.2 along the
/// pad's x: on the board the slot runs along y, from y 3.9 to 6.1. And a 2 x 2 pad at (15, 5)
/// with a square hole of side 1 turned 45: a diamond reaching 0.7071 from its center.
#[test]
fn slot_and_square_holes_are_cut_from_the_copper_by_their_outline() {
    let pad = |x: f64, w: f64, h: f64, turn: f64, hole: board_model::Hole| CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 2,
        at: p(x, 5.0),
        shape: PadShape::Rectangle,
        size_x: w,
        size_y: h,
        rotation_deg: turn,
        hole: Some(hole),
        plated: true,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let slot = board_model::Hole::Slot {
        width: 0.8,
        length: 2.2,
        rotation_deg: 0.0,
    };
    let square = board_model::Hole::Square {
        side: 1.0,
        rotation_deg: 45.0,
    };
    let b = board(
        vec![
            pad(5.0, 3.0, 2.0, 90.0, slot),
            pad(15.0, 2.0, 2.0, 0.0, square),
        ],
        vec![],
    );
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    let copper = named(&list, "Copper top");
    // Inside the slot, off its side, beyond its end but on the pad.
    assert!(!covers(copper, 5.0, 5.9) && !covers(copper, 5.0, 4.1));
    assert!(covers(copper, 5.5, 5.0) && covers(copper, 5.0, 6.3));
    // Inside the diamond, past its corner, and between corners.
    assert!(!covers(copper, 15.6, 5.0) && !covers(copper, 15.0, 5.6));
    assert!(covers(copper, 15.75, 5.0) && covers(copper, 15.4, 5.4));
    // 6 - (pi 0.16 + 0.8 x 1.4) and 4 - 1, the slot's half circles within a chord of their arc.
    let want = 6.0 - (PI * 0.16 + 1.12) + 4.0 - 1.0;
    let got = area(copper);
    assert!((got - want).abs() < 0.01, "{got}, want {want}");
    // The finish is the same copper, holes and all.
    assert!((area(named(&list, "Finish top")) - got).abs() < 1e-6);
}

/// A pad's mask opening never shrinks below its hole: a 1 x 1 pad with a slot 0.8 x 2.2 along x
/// and an expansion of -0.3 opens 2.2 x 0.8 (the slot's reach), not 0.4 x 0.4.
#[test]
fn a_shrunk_opening_covers_a_slot_hole() {
    let mut b = board(
        vec![CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            bottom: None,
            layer: 2,
            at: p(5.0, 5.0),
            shape: PadShape::Rectangle,
            size_x: 1.0,
            size_y: 1.0,
            rotation_deg: 0.0,
            hole: Some(board_model::Hole::Slot {
                width: 0.8,
                length: 2.2,
                rotation_deg: 0.0,
            }),
            plated: true,
            owner: None,
            tented: [None, None],
            mask_expansion: [Some(-0.3), Some(-0.3)],
        }],
        vec![],
    );
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    let (list, _) = overlays(&b, 1.6, "Board");
    let mask = area(&whole(&list, "Solder mask top"));
    assert!((mask - (200.0 - 2.2 * 0.8)).abs() < 0.01, "{mask}");
}

#[test]
fn missing_local_face_is_noted_when_drawing_with_lookup_disabled() {
    let mut b = board(vec![], vec![]);
    b.texts.push(board_model::Text {
        layer: 3,
        at: p(2.0, 2.0),
        content: "A".into(),
        height: 1.0,
        width: None,
        rotation_deg: 0.0,
        mirrored: false,
        anchor: Default::default(),
        line_pitch: Some(board_model::KICAD_LINE_PITCH),
        wrap_width: None,
        font: TextFont::TrueType {
            name: "Our missing family".into(),
            bold: false,
            italic: false,
        },
        knockout_shape: None,
        knockout_frame: None,
        knockout: false,
        knockout_margin: None,
        component: None,
    });
    let (drawn, notes) = super::overlays_with_system_fonts(
        &b,
        &[],
        1.6,
        "board",
        Copper::Outer,
        &SystemFonts::default(),
    );
    assert!(!drawn.is_empty());
    assert!(notes
        .iter()
        .any(|n| n["message"].as_str().is_some_and(|s| s.contains(
            "font Our missing family not found on this computer, drawn with the stroke font"
        ))));
}

#[cfg(feature = "kicad")]
#[test]
fn knockout_fixture_draws_a_grown_box_with_letter_openings() {
    use board_model::InputFormat;
    use geo::{BoundingRect, Contains};
    let source = include_bytes!("../../../kicad-pcb/tests/boards/text-knockout.kicad_pcb");
    let o = kicad_pcb::KiCad.read(source).unwrap();
    let mut t = o.board.texts[0].clone();
    // Check local geometry for rotation and mirroring, as well as the actual overlay output.
    for (angle, mirror) in [(0.0, false), (30.0, false), (90.0, true)] {
        t.rotation_deg = angle;
        t.mirrored = mirror;
        let d = text::draw(&t).unwrap();
        let glyphs: Vec<_> = d
            .strokes
            .iter()
            .flat_map(|s| s.windows(2))
            .filter_map(|p| stroke(p[0], p[1], d.pen))
            .collect();
        let result = knockout(&t, glyphs.clone());
        // A has a counter: the box and the filled island inside its opening.
        assert_eq!(result.len(), 2);
        let rectangle = result.iter().find(|p| !p.interiors().is_empty()).unwrap();
        // The actual ink is excluded, including the center of a glyph stroke.
        let first = glyphs[0].exterior().0[0];
        assert!(!rectangle.contains(&geo::Point::new(first.x, first.y)));
        if angle == 0.0 {
            let ink = geo::unary_union(&glyphs).bounding_rect().unwrap();
            let outer = rectangle.bounding_rect().unwrap();
            let margin = (t.height / 9.0).max(d.pen / 2.0);
            assert!((outer.min().x - (ink.min().x - margin)).abs() < 1e-9);
            assert!((outer.min().y - (ink.min().y - margin)).abs() < 1e-9);
            assert!((outer.max().x - (ink.max().x + margin)).abs() < 1e-9);
            assert!((outer.max().y - (ink.max().y + margin)).abs() < 1e-9);
        }
    }
    let mut inverted = o.board.clone();
    inverted.texts.truncate(1);
    let (drawn, _) = super::overlays_with_system_fonts(
        &inverted,
        &[],
        1.6,
        "board",
        Copper::Outer,
        &SystemFonts::default(),
    );
    assert!(drawn
        .iter()
        .filter(|v| v["kind"] == "silkscreen")
        .any(|v| v["areas"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| !a["holes"].as_array().unwrap().is_empty())));
    let normal = &o.board.texts[1];
    let before = text::draw(normal).unwrap();
    let mut copied = normal.clone();
    copied.knockout = true;
    assert_eq!(before.strokes, text::draw(&copied).unwrap().strokes);
}

/// A bare pad on the top layer, drawn with Circuit JSON's resolution policy.
fn pad_area(
    shape: PadShape,
    size_x: f64,
    size_y: f64,
    rotation_deg: f64,
    hole: Option<board_model::Hole>,
) -> f64 {
    let pad = CopperItem::Pad {
        number: None,
        net: None,
        bottom: None,
        inner: Vec::new(),
        layer: 0,
        at: p(25.0, 15.0),
        shape,
        size_x,
        size_y,
        rotation_deg,
        hole,
        plated: hole.is_some(),
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let (list, _) = overlays_with_system_fonts_and_budget(
        &board(vec![pad], vec![]),
        &[],
        1.6,
        "Board",
        Copper::Outer,
        Mask::Conformal,
        MAX_TEXT_SEGMENTS,
        POINTS,
        MAX_SOLID_FACES,
        false,
        true,
        false,
        &SystemFonts::default(),
    );
    area(named(&list, "Finish top"))
}

#[test]
fn tscircuit_round_and_pill_pads_and_their_holes_hold_the_true_area_to_a_tenth_of_a_percent() {
    use board_model::Hole;
    let within = |got: f64, want: f64| {
        assert!(
            (got / want - 1.0).abs() < 0.001,
            "area {got} is {:.3} percent off the true {want}",
            (got / want - 1.0) * 100.0
        );
    };
    // A round pad, small and large.
    for d in [0.6, 1.0, 1.6, 2.2, 6.0] {
        within(pad_area(PadShape::Round, d, d, 0.0, None), PI * d * d / 4.0);
    }
    // A pill pad, turned or not (the pad the audio jack and the buck regulator measured).
    let pill = |w: f64, h: f64| (w.max(h) - w.min(h)) * w.min(h) + PI * w.min(h).powi(2) / 4.0;
    for (w, h, turn) in [
        (2.0, 1.2, 0.0),
        (2.0, 1.2, 90.0),
        (4.0, 2.0, 90.0),
        (2.3, 4.6, 30.0),
    ] {
        within(pad_area(PadShape::Oval, w, h, turn, None), pill(w, h));
    }
    // A ring: a round pad round a round hole.
    let ring = |d: f64, hole: f64| PI * (d * d - hole * hole) / 4.0;
    for (d, hole) in [(1.6, 0.8), (2.2, 1.0), (6.0, 3.2)] {
        within(
            pad_area(
                PadShape::Round,
                d,
                d,
                0.0,
                Some(Hole::Round { diameter: hole }),
            ),
            ring(d, hole),
        );
    }
    // A pill pad round a slot: the same.
    let slot = Hole::Slot {
        width: 0.8,
        length: 1.6,
        rotation_deg: 0.0,
    };
    within(
        pad_area(PadShape::Oval, 2.0, 1.2, 90.0, Some(slot)),
        pill(2.0, 1.2) - pill(1.6, 0.8),
    );
}

#[test]
fn a_rect_pad_with_a_round_or_slot_hole_and_a_castellated_pad_draw_their_copper() {
    use board_model::Hole;
    // On the all-copper layer, as tscircuit's plated holes are: the pad shows on both faces.
    let on_all = |shape, size_x, size_y, rotation_deg, hole, at: Point| CopperItem::Pad {
        number: None,
        net: None,
        bottom: None,
        inner: Vec::new(),
        layer: 2,
        at,
        shape,
        size_x,
        size_y,
        rotation_deg,
        hole: Some(hole),
        plated: true,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let copper = vec![
        on_all(
            PadShape::Rectangle,
            1.5,
            2.5,
            30.0,
            Hole::Round { diameter: 0.8 },
            p(10.0, 10.0),
        ),
        on_all(
            PadShape::Oval,
            2.0,
            1.2,
            90.0,
            Hole::Slot {
                width: 0.8,
                length: 1.6,
                rotation_deg: 0.0,
            },
            p(20.0, 10.0),
        ),
        // Castellated: the hole is centered on the board's edge, x = 0.
        on_all(
            PadShape::Rectangle,
            1.0,
            1.6,
            0.0,
            Hole::Round { diameter: 0.6 },
            p(0.0, 20.0),
        ),
    ];
    let (list, _) = overlays(&board(copper, vec![]), 1.6, "Board");
    for name in ["Finish top", "Finish bottom"] {
        let o = named(&list, name);
        // The rectangle less its drill, the pill less its slot, the castellated pad less its drill.
        let want = (1.5 * 2.5 - PI * 0.16)
            + (pill_area(2.0, 1.2) - pill_area(1.6, 0.8))
            + (1.6 - PI * 0.09);
        assert!(
            (area(o) / want - 1.0).abs() < 0.002,
            "{name}: {} against {want}",
            area(o)
        );
        assert!(
            covers(o, 10.0 + 0.5, 10.0 + 0.5) || covers(o, 10.0, 11.0),
            "{name}: the rect pad"
        );
        assert!(
            !covers(o, 10.0, 10.0),
            "{name}: copper over the round drill"
        );
        assert!(covers(o, 20.5, 10.0), "{name}: the pill pad");
        assert!(!covers(o, 20.0, 10.0), "{name}: copper over the slot");
        assert!(covers(o, 0.4, 20.0), "{name}: the castellated pad");
    }
}

fn pill_area(a: f64, b: f64) -> f64 {
    let (long, short) = (a.max(b), a.min(b));
    (long - short) * short + PI * short * short / 4.0
}

/// Reference polygons exported by KiCad 10.0.8 from our own CC0 test boards.
/// No KiCad source or external geometry runtime is used for this comparison.
#[cfg(feature = "kicad")]
#[test]
fn kicad_step_layer_evidence() {
    use board_model::InputFormat;
    fn ring(v: &Value) -> LineString {
        LineString::from(
            v.as_array()
                .unwrap()
                .iter()
                .map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap()))
                .collect::<Vec<_>>(),
        )
    }
    fn poly(v: &Value) -> Polygon {
        let rings = v.as_array().unwrap();
        Polygon::new(ring(&rings[0]), rings.iter().skip(1).map(ring).collect())
    }
    let refs: Value =
        serde_json::from_str(include_str!("../../tests/data/kicad-step-layers.json")).unwrap();
    for (name, layers) in refs.as_object().unwrap() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../kicad-pcb/tests/boards")
            .join(format!("{name}.kicad_pcb"));
        let outcome = kicad_pcb::KiCad
            .read(&std::fs::read(path).unwrap())
            .unwrap();
        let (list, _) = super::kicad_overlays(
            &outcome.board,
            &outcome.fonts,
            outcome.board.thickness.unwrap_or(1.6),
            "Board",
            Copper::All,
            Mask::Conformal,
        );
        let mut inner = list
            .iter()
            .filter(|o| o["side"] == "inner")
            .collect::<Vec<_>>();
        inner.sort_by(|a, b| {
            b["z"]
                .as_f64()
                .unwrap()
                .total_cmp(&a["z"].as_f64().unwrap())
        });
        let mut ref_inner = layers
            .as_object()
            .unwrap()
            .iter()
            .filter(|(k, _)| k.contains("inner"))
            .collect::<Vec<_>>();
        ref_inner.sort_by(|a, b| {
            b.1["z"][0]
                .as_f64()
                .unwrap()
                .total_cmp(&a.1["z"][0].as_f64().unwrap())
        });
        for (key, reference) in layers.as_object().unwrap() {
            let parts = key.split_whitespace().collect::<Vec<_>>();
            let overlays = if parts[1] == "inner" {
                vec![inner[ref_inner.iter().position(|(k, _)| *k == key).unwrap()]]
            } else {
                list.iter()
                    .filter(|o| {
                        o["kind"] == parts[0] && o["side"] == parts[1] && o["finish"] != "bare"
                    })
                    .collect()
            };
            let actual = overlays.iter().fold(MultiPolygon::new(vec![]), |acc, o| {
                o["areas"].as_array().unwrap().iter().fold(acc, |acc, a| {
                    acc.union(&MultiPolygon::new(vec![Polygon::new(
                        ring(&a["outer"]),
                        a["holes"].as_array().unwrap().iter().map(ring).collect(),
                    )]))
                })
            });
            let g = &reference["geom"];
            let expected = if g["type"] == "Polygon" {
                MultiPolygon::new(vec![poly(&g["coordinates"])])
            } else {
                MultiPolygon::new(
                    g["coordinates"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(poly)
                        .collect(),
                )
            };
            // The supplied all-features export omits the fixture's objects at X >= 149.9.
            // Keep the full-board measurement visible, then test the shared region.
            let actual = if name == "k10-all-features" && parts[0] == "copper" {
                println!("FULL {name} {key}: {:.6}", actual.unsigned_area());
                let window = Polygon::new(
                    LineString::from(vec![
                        (0., -1000.),
                        (149.5, -1000.),
                        (149.5, 0.),
                        (0., 0.),
                        (0., -1000.),
                    ]),
                    vec![],
                );
                actual.intersection(&MultiPolygon::new(vec![window]))
            } else {
                actual
            };
            let diff = actual.xor(&expected).unsigned_area();
            let pct = diff / expected.unsigned_area() * 100.0;
            println!(
                "LAYER {name} {key}: ref {:.6} actual {:.6} diff {:.6} ({pct:.3}%)",
                expected.unsigned_area(),
                actual.unsigned_area(),
                diff
            );
            // Copper residuals include the existing 0.02 mm chord / 0.005 mm thinning bounds.
            // pad-arcs contains STEP-specific distorted custom primitives, documented in LANE-TESTS.
            if parts[0] == "copper" {
                let bound = if name == "pad-arcs" && parts[1] == "top" {
                    16.0
                } else {
                    2.0
                };
                assert!(pct < bound, "{name} {key}: {pct}");
            }
            if parts[0] == "silkscreen" {
                assert!(!actual.0.is_empty(), "{name} {key}");
            }
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_filled_silk_keeps_its_interior() {
    use board_model::InputFormat;
    let outcome = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/k10-silk-filled.kicad_pcb"
        ))
        .unwrap();
    let (list, _) = super::kicad_overlays(
        &outcome.board,
        &[],
        1.6,
        "Board",
        Copper::Outer,
        Mask::Conformal,
    );
    let top = whole(&list, "Silkscreen top");
    // README: filled 42 mm2 L, 56 mm2 rectangle, circles of radii 3 and 1.5,
    // and 9 mm2 footprint rectangle; open rectangle has no ink at its center.
    for (x, y) in [
        (106., -106.),
        (124., -108.),
        (136., -108.5),
        (120., -122.),
        (123., -122.),
    ] {
        assert!(covers(&top, x, y));
    }
    assert!(!covers(&top, 108., -119.));
    assert!(area(&top) > 42. + 56. + std::f64::consts::PI * 11.25 + 9. - 1.);
    assert!(covers(&whole(&list, "Silkscreen bottom"), 144.5, -106.));
}

/// KiCad 10.0.8 STEP export of our CC0 silk-knockout-O board (its README): the box is the
/// bounds of the polygonal stroke ink grown by a ninth of the text height, and the ink cut
/// from it goes through the same outline simplification as plain text.
#[cfg(feature = "kicad")]
#[test]
fn kicad_knockout_box_grows_the_polygonal_ink_and_matches_the_step_area() {
    use board_model::InputFormat;
    let outcome = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/silk-knockout-O.kicad_pcb"
        ))
        .unwrap();
    let (list, _) = super::kicad_overlays(
        &outcome.board,
        &[],
        1.6,
        "Board",
        Copper::Outer,
        Mask::Conformal,
    );
    let top = whole(&list, "Silkscreen top");
    let areas = top["areas"].as_array().unwrap();
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for q in areas.iter().flat_map(|a| a["outer"].as_array().unwrap()) {
        let (x, y) = (q[0].as_f64().unwrap(), q[1].as_f64().unwrap());
        b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
    }
    for (ours, kicad) in b
        .into_iter()
        .zip([124.036111, -111.214660, 125.963888, -108.620216])
    {
        // Our text stands 0.00007 mm higher than KiCad's (its placement, not the box).
        assert!((ours - kicad).abs() < 1e-4, "{ours} versus {kicad}");
    }
    // The box with the O cut out, and the filled island in the O's counter.
    assert_eq!(areas.len(), 2);
    let holes: usize = areas
        .iter()
        .map(|a| a["holes"].as_array().unwrap().len())
        .sum();
    assert_eq!(holes, 1);
    let kicad_area = 4.192317;
    assert!(
        (area(&top) - kicad_area).abs() < kicad_area * 0.005,
        "{}",
        area(&top)
    );
}

/// KiCad 10.0.8 STEP measurements from our CC0 one-resistor board. The
/// substrate is 1.510 mm, the pad top 1.550, mask 1.560, and ink 1.585.
#[cfg(feature = "kicad")]
#[test]
fn kicad_step_planes_pad_height_and_advance_center() {
    use board_model::InputFormat;
    let outcome = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/one-resistor.kicad_pcb"
        ))
        .unwrap();
    let (list, _) = super::kicad_overlays(
        &outcome.board,
        &outcome.fonts,
        1.510,
        "Board",
        Copper::All,
        Mask::Conformal,
    );
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.001, "{a} != {b}");
    for (name, z) in [
        ("Solder mask top", 1.560),
        ("Solder mask bottom", -0.050),
        ("Silkscreen top", 1.585),
    ] {
        let o = named(&list, name);
        near(o["z"].as_f64().unwrap(), z);
        assert!(o.get("thickness").is_none());
    }
    let pad = named(&list, "Copper pads top");
    near(
        pad["z"].as_f64().unwrap() + pad["thickness"].as_f64().unwrap(),
        1.550,
    );
    near(area(pad), 1.710);
    let ink = named(&list, "Silkscreen top");
    let xs: Vec<_> = ink["areas"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|a| a["outer"].as_array().unwrap())
        .map(|p| p[0].as_f64().unwrap())
        .collect();
    // Centering by visible ink incorrectly placed the left edge at 123.957381.
    near(xs.iter().copied().reduce(f64::min).unwrap(), 123.987618);
    near(xs.iter().copied().reduce(f64::max).unwrap(), 126.072849);
}

#[test]
fn fine_geometry_bounds_circular_area_without_changing_default_geometry() {
    let fine = Geometry {
        chord: 0.0005,
        min_sides: MIN_CIRCLE_SIDES,
        pad_sides: MIN_CIRCLE_SIDES,
    };
    let p = fine.circle(Point::default(), 0.5).unwrap();
    assert!((p.unsigned_area() - PI * 0.25).abs() < 0.002);
    assert!(p.exterior().0.len() > circle(Point::default(), 0.5).unwrap().exterior().0.len());
}

#[test]
fn exporting_winding_without_cloning_preserves_legacy_coordinates() {
    use geo::orient::{Direction, Orient};
    let outer = circle(p(4.1234567, 5.7654321), 3.0).unwrap();
    let hole = circle(p(4.1234567, 5.7654321), 0.25).unwrap();
    let legacy_ring = |line: &LineString| {
        let mut points: Vec<_> = line
            .coords()
            .map(|c| [(c.x * 1e6).round() / 1e6, (c.y * 1e6).round() / 1e6])
            .collect();
        points.dedup();
        while points.len() > 1 && points.first() == points.last() {
            points.pop();
        }
        points
    };
    for reverse in [false, true] {
        let mut outer = outer.exterior().clone();
        let mut hole = hole.exterior().clone();
        if reverse {
            outer.0.reverse();
            hole.0.reverse();
        }
        let shape = MultiPolygon::new(vec![Polygon::new(outer, vec![hole])]);
        let legacy: Vec<_> = shape
            .orient(Direction::Default)
            .iter()
            .map(|p| {
                let holes: Vec<_> = p.interiors().iter().map(legacy_ring).collect();
                json!({"outer": legacy_ring(p.exterior()), "holes": holes})
            })
            .collect();
        assert_eq!(
            serde_json::to_vec(&areas(&shape)).unwrap(),
            serde_json::to_vec(&legacy).unwrap()
        );
    }
}

#[test]
fn parallel_export_preserves_serial_values_and_order_including_arcs() {
    let board = board(
        vec![CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: p(10.0, 10.0),
            diameter: 0.7,
            drill: 0.3,
            tented: [Some(false); 2],
            mask_expansion: [None; 2],
            layers: None,
        }],
        vec![],
    );
    let parallel = overlays(&board, 1.6, "Board");
    SERIAL_EXPORT.with(|s| s.set(true));
    let serial = overlays(&board, 1.6, "Board");
    SERIAL_EXPORT.with(|s| s.set(false));
    assert_eq!(
        serde_json::to_vec(&parallel).unwrap(),
        serde_json::to_vec(&serial).unwrap()
    );
}

#[test]
fn source_arcs_survive_fine_geometry_and_thinned_strokes() {
    for chord in [CHORD, KICAD_CHORD] {
        let geometry = Geometry {
            chord,
            min_sides: MIN_CIRCLE_SIDES,
            pad_sides: MIN_CIRCLE_SIDES,
        };
        let scope = arcs::Scope::new();
        let circle = geometry.circle(p(10.0, 10.0), 0.5).unwrap();
        let width = 0.2 - KICAD_THIN;
        let stroke = geometry.stroke(p(2.0, 2.0), p(4.0, 2.0), width).unwrap();
        let (sources, over) = scope.finish();
        assert!(!over);
        for (shape, radius, count) in [(circle, 0.5, 1), (stroke, width / 2.0, 2)] {
            let (shape, _) = thin::thin(&MultiPolygon::new(vec![shape]), chord);
            let exported = areas_with_arcs(&shape, Some(&sources));
            let arcs = exported[0]["outer_arcs"].as_array().unwrap();
            assert_eq!(arcs.len(), count);
            for arc in arcs {
                assert!((arc["radius"].as_f64().unwrap() - radius).abs() < 1e-9);
            }
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_saved_zone_fill_keeps_clearance_and_corner_circles() {
    use board_model::InputFormat;
    let outcome = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/one-zone.kicad_pcb"
        ))
        .unwrap();
    let (list, _) = super::kicad_overlays(
        &outcome.board,
        &outcome.fonts,
        1.51,
        "Board",
        Copper::All,
        Mask::Conformal,
    );
    let copper = named(&list, "Copper top");
    let arcs: Vec<_> = copper["areas"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|a| {
            a.get("outer_arcs")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .chain(
                    a.get("holes_arcs")
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .flat_map(|h| h.as_array().into_iter().flatten()),
                )
        })
        .collect();
    // Measured KiCad STEP circles: four 0.124002 mm zone corners and
    // one 0.904857 mm clearance, plus the via's two exact rims.
    for (radius, count) in [(0.124002, 4), (0.904857, 1)] {
        assert_eq!(
            arcs.iter()
                .filter(|a| (a["radius"].as_f64().unwrap() - radius).abs() < 0.001)
                .count(),
            count
        );
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_step_mask_respects_explicit_via_tenting() {
    use board_model::InputFormat;
    for (data, tented) in [
        (
            include_bytes!("../../../kicad-pcb/tests/boards/rims-via-yes.kicad_pcb").as_slice(),
            true,
        ),
        (
            include_bytes!("../../../kicad-pcb/tests/boards/rims-via-no.kicad_pcb").as_slice(),
            false,
        ),
    ] {
        let outcome = kicad_pcb::KiCad.read(data).unwrap();
        let (list, _) = super::kicad_overlays(
            &outcome.board,
            &outcome.fonts,
            1.51,
            "Board",
            Copper::All,
            Mask::Conformal,
        );
        for name in ["Solder mask top", "Solder mask bottom"] {
            let mask = named(&list, name);
            let expected = if tented {
                400.0
            } else {
                400.0 - PI * 0.4 * 0.4
            };
            assert!((area(mask) - expected).abs() < 0.001);
            assert_eq!(
                mask["areas"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|a| a["holes"].as_array().unwrap().len())
                    .sum::<usize>(),
                usize::from(!tented)
            );
        }
        assert!(area(named(&list, "Copper top")) < PI * 0.4 * 0.4);
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_cached_fill_probe_changes_only_the_circle_radius() {
    use board_model::InputFormat;
    for (data, radius) in [
        (
            include_bytes!("../../../kicad-pcb/tests/boards/rims-zone-small.kicad_pcb").as_slice(),
            0.5,
        ),
        (
            include_bytes!("../../../kicad-pcb/tests/boards/rims-zone-large.kicad_pcb").as_slice(),
            0.75,
        ),
    ] {
        let outcome = kicad_pcb::KiCad.read(data).unwrap();
        let (list, _) = super::kicad_overlays(
            &outcome.board,
            &outcome.fonts,
            1.51,
            "Board",
            Copper::All,
            Mask::Conformal,
        );
        let copper = named(&list, "Copper top");
        let arcs = copper["areas"][0]["outer_arcs"].as_array().unwrap();
        assert_eq!(arcs.len(), 4);
        for a in arcs {
            assert!((a["radius"].as_f64().unwrap() - radius).abs() < 0.001);
        }
        // The default drawing policy continues to emit the original polygon.
        let (default, _) =
            super::overlays(&outcome.board, &outcome.fonts, 1.51, "Board", Copper::All);
        assert!(named(&default, "Copper top")["areas"][0]
            .get("outer_arcs")
            .is_none());
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_plated_pad_bore_uses_the_inset_drill_circle() {
    use board_model::InputFormat;
    let outcome = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/one-thru-hole-pads.kicad_pcb"
        ))
        .unwrap();
    let (list, _) = super::kicad_overlays(
        &outcome.board,
        &outcome.fonts,
        1.51,
        "Board",
        Copper::All,
        Mask::Conformal,
    );
    for side in ["top", "bottom"] {
        let copper = named(&list, &format!("Copper {side}"));
        let radii: Vec<_> = copper["areas"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|a| a["holes_arcs"].as_array().into_iter().flatten())
            .flat_map(|h| h.as_array().into_iter().flatten())
            .map(|a| a["radius"].as_f64().unwrap())
            .collect();
        for expected in [0.375, 0.475] {
            assert!(
                radii.iter().any(|r| (r - expected).abs() < 1e-6),
                "{radii:?}"
            );
        }
    }
}

#[test]
fn minimum_pad_sides_preserve_chords_and_matching_holes() {
    let coarse = Geometry::for_format(false, false);
    let fine = Geometry::for_format(false, true);
    assert_eq!(Geometry::for_format(true, false).pad_sides, 32.0);
    let via = Geometry {
        min_sides: fine.pad_sides,
        ..fine
    };
    assert_eq!(
        via.circle(Point::default(), 0.3)
            .unwrap()
            .exterior()
            .0
            .len(),
        97
    );
    let at = Point { x: 0.0, y: 0.0 };
    assert_eq!(coarse.arc_steps(0.1, 360.0), 32);
    assert_eq!(fine.arc_steps(0.1, 360.0), 32);
    for (shape, x, y, hole) in [
        (PadShape::Round, 0.2, 0.2, Hole::Round { diameter: 0.2 }),
        (
            PadShape::Oval,
            0.6,
            0.2,
            Hole::Slot {
                width: 0.2,
                length: 0.6,
                rotation_deg: 0.0,
            },
        ),
        (
            PadShape::Rectangle,
            0.2,
            0.2,
            Hole::Square {
                side: 0.2,
                rotation_deg: 0.0,
            },
        ),
    ] {
        let pad = fine.pad(at, shape, x, y, 30.0).expect("valid pad");
        assert_eq!(Some(pad.clone()), fine.hole_polygon(at, 30.0, hole));
        if shape == PadShape::Round {
            assert_eq!(pad.exterior().0.len(), 97);
            assert_eq!(
                coarse
                    .pad(at, shape, x, y, 30.0)
                    .expect("valid pad")
                    .exterior()
                    .0
                    .len(),
                33
            );
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_embedded_font_preserves_the_pen_bearing_and_baseline() {
    use board_model::InputFormat;
    let input = include_bytes!("../../../kicad-pcb/tests/boards/embedded-font.kicad_pcb");
    let read = kicad_pcb::KiCad.read(input).unwrap();
    let regular = &read.board.texts[0];
    let font = read.fonts.iter().find(|f| f.serves(&regular.font)).unwrap();
    let outlined = board_text::outline(regular, &font.data, 100_000)
        .unwrap_or_else(|_| panic!("embedded font failed"))
        .unwrap();
    // The straight stem of Regular's R starts at x=110.195394 and its
    // baseline is y=-110.830000 in KiCad 10.0.8's STEP export.
    let left = outlined
        .areas
        .iter()
        .flat_map(|p| p.exterior().0.iter())
        .map(|p| p.x)
        .fold(f64::INFINITY, f64::min);
    assert!((left - 110.195394).abs() < 0.001, "{left}");
    let first = outlined.areas.first().unwrap();
    let bottom = first
        .exterior()
        .0
        .iter()
        .map(|p| p.y)
        .fold(f64::INFINITY, f64::min);
    assert!((bottom + 110.83).abs() < 0.001, "{bottom}");
}

#[test]
fn custom_pad_arcs_keep_the_kicad_chord_limit() {
    let c = board_model::Contour {
        segments: vec![board_model::Segment::Arc {
            center: Point { x: 0.0, y: 0.0 },
            radius: 1.5,
            start_deg: 0.0,
            end_deg: 360.0,
            clockwise: false,
        }],
    };
    let fine = super::Geometry {
        chord: super::KICAD_CHORD,
        min_sides: MIN_CIRCLE_SIDES,
        pad_sides: MIN_CIRCLE_SIDES,
    }
    .contour(&c)
    .unwrap();
    let coarse = super::contour(&c).unwrap();
    assert!(fine.exterior().0.len() > coarse.exterior().0.len());
    for pair in fine.exterior().0.windows(2) {
        let mid = (pair[0] + pair[1]) / 2.0;
        assert!(1.5 - mid.x.hypot(mid.y) <= 0.0005 + 1e-9);
    }
}

#[cfg(feature = "kicad")]
#[test]
fn controlled_silk_step_boards_keep_their_known_dimensions() {
    use board_model::InputFormat;
    for kind in ["line", "text", "arc", "join"] {
        for width in [15, 20] {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
                "../kicad-pcb/tests/boards/silk-step-{kind}-{width}.kicad_pcb"
            ));
            let read = kicad_pcb::KiCad
                .read(&std::fs::read(path).unwrap())
                .unwrap();
            assert!((read.board.thickness.unwrap() - 1.6).abs() < 0.001);
            if kind == "text" {
                let text = &read.board.texts[0];
                assert_eq!(text.content, "|");
                assert!((text.height - 2.0).abs() < 0.001);
                let drawn = super::text::draw(text).unwrap();
                assert!((drawn.pen - f64::from(width) / 100.0).abs() < 0.001);
            } else {
                assert_eq!(
                    read.board.graphics.len(),
                    if kind == "join" { 2 } else { 1 }
                );
            }
        }
    }
}

#[test]
fn kicad_mask_outline_keeps_curved_edges_within_one_micron() {
    let mut board = Board::default();
    board.outline.outer = Contour {
        segments: vec![Segment::Arc {
            center: p(0.0, 0.0),
            radius: 5.0,
            start_deg: 0.0,
            end_deg: 360.0,
            clockwise: false,
        }],
    };
    let (outline, _, bad, _) = mask_outline(&board, true, &Geometry::for_format(true, false));
    assert_eq!(bad, 0);
    let outline = outline.unwrap();
    for polygon in &outline.0 {
        for pair in polygon.exterior().0.windows(2) {
            let [a, b] = pair else { continue };
            let radius = ((a.x + b.x) / 2.0).hypot((a.y + b.y) / 2.0);
            assert!((radius - 5.0).abs() < 0.001);
        }
    }
}

#[test]
fn custom_pad_mask_uses_the_selected_chord_budget() {
    // pad-arcs' ring primitive has a 1.35 mm outside radius (README.txt).
    let c = Contour {
        segments: vec![Segment::Arc {
            center: p(0.0, 0.0),
            radius: 1.35,
            start_deg: 0.0,
            end_deg: 360.0,
            clockwise: false,
        }],
    };
    for by in [0.0, 0.05] {
        let shapes = grown_with_geometry(&c, by, &Geometry::for_format(true, false));
        let outer = shapes.last().unwrap().exterior();
        for pair in outer.0.windows(2) {
            let [a, b] = pair else { continue };
            let reach = ((a.x + b.x) / 2.0).hypot((a.y + b.y) / 2.0);
            assert!((reach - 1.35 - by).abs() < 0.001, "{reach}");
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_filled_graphic_circles_keep_true_circle_precision() {
    use board_model::InputFormat;
    for (bytes, name) in [
        (
            include_bytes!("../../../kicad-pcb/tests/boards/k10-copper-shapes.kicad_pcb")
                .as_slice(),
            "Copper top",
        ),
        (
            include_bytes!("../../../kicad-pcb/tests/boards/k10-silk-filled.kicad_pcb").as_slice(),
            "Silkscreen top",
        ),
    ] {
        let outcome = kicad_pcb::KiCad.read(bytes).unwrap();
        let (list, _) = super::kicad_overlays(
            &outcome.board,
            &outcome.fonts,
            1.51,
            "Board",
            Copper::All,
            Mask::Conformal,
        );
        let overlay = named(&list, name);
        let ring = overlay["areas"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["outer"].as_array().unwrap())
            .find(|r| {
                r.iter().all(|p| {
                    let x = p[0].as_f64().unwrap();
                    let y = p[1].as_f64().unwrap();
                    (x - 136.0).hypot(y + 108.5) < 3.001
                })
            })
            .unwrap();
        for i in 0..ring.len() {
            let a = &ring[i];
            let b = &ring[(i + 1) % ring.len()];
            let x = (a[0].as_f64().unwrap() + b[0].as_f64().unwrap()) / 2.0;
            let y = (a[1].as_f64().unwrap() + b[1].as_f64().unwrap()) / 2.0;
            assert!((3.0 - (x - 136.0).hypot(y + 108.5)).abs() < 0.001);
        }
        assert!(overlay["areas"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a.get("outer_arcs").is_some()));
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_inner_padstack_area_matches_the_export() {
    let outcome = kicad_pcb::read_for_step(
        include_bytes!("../../../kicad-pcb/tests/boards/k10-padstack.kicad_pcb"),
        &Default::default(),
    )
    .unwrap();
    let (list, _) = super::kicad_overlays(
        &outcome.board,
        &outcome.fonts,
        1.51,
        "Board",
        Copper::All,
        Mask::Conformal,
    );
    let inner: Vec<_> = list
        .iter()
        .filter(|o| o["kind"] == "copper" && o["side"] == "inner")
        .collect();
    assert_eq!(inner.len(), 2);
    for overlay in inner {
        assert!((area(overlay) - 11.669).abs() < 0.01);
        assert!((overlay["thickness"].as_f64().unwrap() - 0.035).abs() < 0.001);
    }
}

#[cfg(feature = "kicad")]
#[test]
fn bottom_ink_worker_returns_its_circle_annotations() {
    let outcome = kicad_pcb::read_for_step(
        include_bytes!("../../../kicad-pcb/tests/boards/one-bottom-resistor.kicad_pcb"),
        &Default::default(),
    )
    .unwrap();
    let (list, _) = super::kicad_overlays(
        &outcome.board,
        &outcome.fonts,
        1.6,
        "Board",
        Copper::All,
        Mask::Conformal,
    );
    let ink = named(&list, "Silkscreen bottom");
    let count: usize = ink["areas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|area| {
            area["outer_arcs"].as_array().map_or(0, Vec::len)
                + area["holes_arcs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|hole| hole.as_array().map_or(0, Vec::len))
                    .sum::<usize>()
        })
        .sum();
    // The fixture's bottom Reference R1: KiCad's cap has eleven circular edges.
    // These circles already describe the generated outline; none may be lost
    // when that outline is prepared on the bottom-side worker.
    assert_eq!(count, 11);
}

#[cfg(feature = "kicad")]
#[test]
fn joined_copper_line_caps_retain_their_three_source_circles() {
    use board_model::InputFormat;
    let outcome = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/k10-copper-shapes.kicad_pcb"
        ))
        .unwrap();
    let (list, _) = super::kicad_overlays(
        &outcome.board,
        &outcome.fonts,
        1.51,
        "Board",
        Copper::All,
        Mask::Conformal,
    );
    let circles: Vec<_> = named(&list, "Copper bottom")["areas"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|a| a["outer_arcs"].as_array().into_iter().flatten())
        .collect();
    // KiCad's STEP keeps one 0.15 mm cap circle at each corner of the stroked triangle.
    assert_eq!(circles.len(), 3);
    for (x, y) in [(142.0, -104.0), (147.0, -104.0), (144.5, -110.0)] {
        assert!(circles
            .iter()
            .any(|a| (a["center"][0].as_f64().unwrap() - x).abs() < 0.001
                && (a["center"][1].as_f64().unwrap() - y).abs() < 0.001
                && (a["radius"].as_f64().unwrap() - 0.15).abs() < 0.001));
    }
}

/// tscircuit's own view of a fiducial (the SparkFun Qwiic shield example's: a 1 mm copper dot
/// covered with mask with a 1 mm `soldermask_margin`) and of a masked trace: the dot bare inside
/// a 3 mm opening of tan board, and the trace under a lighter green than the rest of the mask.
#[cfg(feature = "tscircuit")]
#[test]
fn a_tscircuit_fiducial_opens_a_ring_of_tan_board_and_masked_copper_is_lighter() {
    let json = r#"[{"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":20,"height":20,"thickness":1.6,"num_layers":2},
        {"type":"pcb_smtpad","pcb_smtpad_id":"f","layer":"top","shape":"circle","x":0,"y":0,"radius":0.5,"soldermask_margin":1,"is_covered_with_solder_mask":true},
        {"type":"pcb_trace","pcb_trace_id":"t","route":[{"route_type":"wire","x":-5,"y":5,"width":0.2,"layer":"top"},{"route_type":"wire","x":5,"y":5,"width":0.2,"layer":"top"}]},
        {"type":"pcb_silkscreen_line","layer":"top","x1":-1,"y1":0,"x2":1,"y2":0,"stroke_width":0.1},
        {"type":"pcb_copper_pour","pcb_copper_pour_id":"g","shape":"rect","layer":"top","center":{"x":7,"y":-7},"width":2,"height":2,"covered_with_solder_mask":true}]"#;
    let board = board_model::InputFormat::read(&tscircuit_json::CircuitJson, json.as_bytes())
        .unwrap()
        .board;
    let (list, _) = tscircuit_overlays(&board, &[], 1.6, "Board", Copper::Outer, Mask::Conformal);
    let within = |got: f64, want: f64, what: &str| {
        assert!(
            (got / want - 1.0).abs() < 0.002,
            "{what}: {got} is not {want}"
        );
    };
    // The bare dot: 1 mm across.
    within(area(named(&list, "Finish top")), PI * 0.25, "finish");
    // The opening is the dot grown by the margin, 3 mm across, cut from the 20 x 20 mask.
    within(
        area(&whole(&list, "Solder mask top")) + area(named(&list, "Solder mask top over pour")),
        400.0 - PI * 1.5 * 1.5,
        "mask",
    );
    // The ring shows the view's tan board.
    assert_eq!(named(&list, "Laminate top")["color"], "#c9a26e");
    assert_eq!(named(&list, "Solder mask top")["color"], "#0f4f30");
    assert_eq!(
        named(&list, "Solder mask top over copper")["color"],
        "#17613b"
    );
    // The mask over the 2 x 2 pour is the view's lighter shade, and only there.
    let over_pour = named(&list, "Solder mask top over pour");
    assert_eq!(over_pour["color"], "#22663d");
    within(area(over_pour), 4.0, "mask over pour");
    // tscircuit's view prints silkscreen across the opening and the dot: the 2 mm line, 0.1 mm
    // wide, is whole (more than its 0.2 mm2 straight part; its round ends are polygons).
    let silk = area(&whole(&list, "Silkscreen top"));
    assert!(silk > 0.2 && silk < 0.2 + PI * 0.05 * 0.05, "{silk}");
}

#[test]
fn silk_crosses_tented_vias_and_is_cut_only_on_open_sides() {
    // A 4 mm long, 1 mm wide round-ended line has area 4 + pi * 0.5^2 mm2.
    // We use a 0.6 mm via and a 0.3 mm drill, as in vias-tenting. An open side
    // removes pi * 0.4^2 with default expansion; a negative expansion is
    // clamped to the drill and removes pi * 0.15^2. Tented sides remove zero.
    for flags in [
        [Some(true); 2],
        [Some(false); 2],
        [Some(true), Some(false)],
        [Some(false), Some(true)],
        [None; 2],
    ] {
        for expansion in [None, Some(-1.0)] {
            for mode in [Mask::Flat, Mask::Conformal] {
                let mut b = via_at(flags, expansion, None);
                if let Some(CopperItem::Via {
                    diameter, drill, ..
                }) = b.copper.first_mut()
                {
                    *diameter = 0.6;
                    *drill = 0.3;
                }
                b.layers.push(Layer {
                    name: "Bottom Overlay".into(),
                    kind: LayerKind::Silkscreen,
                    side: Some(Side::Bottom),
                    position: None,
                    purpose: None,
                    pair: None,
                    counts: None,
                });
                for layer in [3, 6] {
                    b.graphics.push(Graphic::Line {
                        layer,
                        from: p(3.0, 5.0),
                        to: p(7.0, 5.0),
                        width: 1.0,
                        owner: None,
                    });
                }
                let (list, _) =
                    super::overlays_with_mask(&b, &[], 1.6, "Board", Copper::Outer, mode);
                for (side, flag) in ["top", "bottom"].into_iter().zip(flags) {
                    let silk = whole(&list, &format!("Silkscreen {side}"));
                    let radius: f64 = if expansion.is_some() { 0.15 } else { 0.4 };
                    let cut = if flag == Some(false) {
                        PI * radius.powi(2)
                    } else {
                        0.0
                    };
                    let expected = 4.0 + PI * 0.5_f64.powi(2) - cut;
                    assert!(
                        (area(&silk) - expected).abs() < 0.02,
                        "{side} {flags:?} {expansion:?} {mode:?}: {} vs {expected}",
                        area(&silk)
                    );
                    assert_eq!(covers(&silk, 5.0, 5.0), flag != Some(false));
                }
            }
        }
    }
}

#[cfg(feature = "altium")]
#[test]
fn altium_tenting_fixture_keeps_silk_over_covered_drills() {
    use board_model::InputFormat;
    let mut b = altium_pcbdoc::Altium
        .read(include_bytes!(
            "../../../altium-pcbdoc/tests/boards/vias-tenting.PcbDoc"
        ))
        .unwrap()
        .board;
    // README.txt: five 0.6/0.3 vias at x 8, 16, 24, 32, 40; y 15.
    // Top tents 16 and 32; bottom tents 24 and 32. The first four
    // expansions are 0.1, the last 0.2. We replace labels with a 48 x 1
    // ink rectangle. Each face loses two radius-0.4 openings and one
    // radius-0.5 opening: 48 - pi * (2 * 0.4^2 + 0.5^2) mm2.
    b.texts.clear();
    b.graphics.clear();
    for side in [Side::Top, Side::Bottom] {
        let layer = b.layers.len();
        b.layers.push(Layer {
            name: format!("Test ink {side:?}"),
            kind: LayerKind::Silkscreen,
            side: Some(side),
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        b.graphics.push(Graphic::Area {
            layer,
            contour: square(1.0, 14.5, 49.0, 15.5),
            holes: vec![],
            owner: None,
        });
    }
    for mode in [Mask::Flat, Mask::Conformal] {
        let (list, _) = super::overlays_with_mask(&b, &[], 1.6, "Board", Copper::Outer, mode);
        for (side, covered) in [("top", [16.0, 32.0]), ("bottom", [24.0, 32.0])] {
            let silk = whole(&list, &format!("Silkscreen {side}"));
            let expected = 48.0 - PI * (2.0 * 0.4_f64.powi(2) + 0.5_f64.powi(2));
            assert!(
                (area(&silk) - expected).abs() < 0.02,
                "{side} {mode:?}: {}",
                area(&silk)
            );
            for x in [8.0, 16.0, 24.0, 32.0, 40.0] {
                assert_eq!(covers(&silk, x, 15.0), covered.contains(&x), "{side} x={x}");
            }
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_export_cuts_silk_at_both_open_and_tented_vias() {
    use board_model::InputFormat;
    for (bytes, expected) in [
        (
            include_bytes!("../../../kicad-pcb/tests/boards/silk-via-control.kicad_pcb").as_slice(),
            4.0,
        ),
        (
            include_bytes!("../../../kicad-pcb/tests/boards/silk-via-tented.kicad_pcb").as_slice(),
            3.874744209,
        ),
        (
            include_bytes!("../../../kicad-pcb/tests/boards/silk-via-open.kicad_pcb").as_slice(),
            3.874744209,
        ),
    ] {
        let b = kicad_pcb::KiCad.read(bytes).unwrap().board;
        for mode in [Mask::Flat, Mask::Conformal] {
            let (list, _) = super::kicad_overlays(&b, &[], 1.6, "Board", Copper::Outer, mode);
            for side in ["top", "bottom"] {
                let silk = named(&list, &format!("Silkscreen {side}"));
                // KiCad STEP: 4 mm2 rectangle less its sampled radius-0.2 drill.
                assert!(
                    (area(silk) - expected).abs() < 0.001,
                    "{side}: {}",
                    area(silk)
                );
                assert_eq!(covers(silk, 10.0, -10.0), expected == 4.0);
            }
        }
    }
}

#[test]
fn overlapping_slot_drills_leave_one_opening_with_exact_end_arcs() {
    let pad = |x| CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 2,
        at: p(x, 5.0),
        shape: PadShape::Rectangle,
        size_x: 5.0,
        size_y: 4.0,
        rotation_deg: 0.0,
        hole: Some(Hole::Slot {
            width: 1.0,
            length: 3.0,
            rotation_deg: 0.0,
        }),
        plated: true,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let b = board(vec![pad(5.0), pad(6.0)], vec![]);
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(notes.is_empty(), "{notes:?}");
    for name in ["Copper top", "Copper bottom", "Finish top", "Finish bottom"] {
        let layer = named(&list, name);
        // The two pads unite to 6 x 4. The drills unite to a capsule of total
        // length 4 and width 1: 3 x 1 plus a circle of radius 0.5.
        let expected = 24.0 - (3.0 + PI / 4.0);
        assert!((area(layer) - expected).abs() < 0.01, "{name}");
        assert!(!covers(layer, 3.6, 5.0) && !covers(layer, 7.4, 5.0));
        let rims: Vec<_> = layer["areas"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|a| a["holes_arcs"].as_array().into_iter().flatten())
            .flat_map(|h| h.as_array().into_iter().flatten())
            .collect();
        assert!(!rims.is_empty(), "{name}");
        assert!(rims
            .iter()
            .all(|a| (a["radius"].as_f64().unwrap() - 0.5).abs() < 1e-6));
    }
}

#[test]
fn every_overlay_stays_out_of_touching_slot_drills() {
    for (dx, dy) in [(1.0, 0.0), (0.0, 1.0), (3.0, 0.0)] {
        let pad = |x, y| CopperItem::Pad {
            number: None,
            net: None,
            inner: vec![],
            bottom: None,
            layer: 2,
            at: p(x, y),
            shape: PadShape::Rectangle,
            size_x: 5.0,
            size_y: 4.0,
            rotation_deg: 0.0,
            hole: Some(Hole::Slot {
                width: 1.0,
                length: 3.0,
                rotation_deg: 0.0,
            }),
            plated: true,
            owner: None,
            tented: [Some(true), Some(true)],
            mask_expansion: [None, None],
        };
        let mut b = board(
            vec![pad(5.0, 5.0), pad(5.0 + dx, 5.0 + dy)],
            vec![Graphic::Area {
                layer: 3,
                contour: square(1.0, 1.0, 12.0, 9.0),
                holes: vec![],
                owner: None,
            }],
        );
        b.outline.outer = square(0.0, 0.0, 15.0, 10.0);
        let (list, notes) = overlays(&b, 1.6, "Board");
        assert!(notes.is_empty(), "{notes:?}");
        for overlay in &list {
            let name = overlay["name"].as_str().unwrap();
            assert!(!covers(overlay, 5.0, 5.0), "{name}: first drill");
            assert!(!covers(overlay, 5.0 + dx, 5.0 + dy), "{name}: second drill");
            // Annotations belong to the ring they describe, including point contacts
            // where a boolean operation can choose an outer rather than an inner ring.
            for a in overlay["areas"].as_array().unwrap() {
                if let Some(holes_arcs) = a["holes_arcs"].as_array() {
                    assert_eq!(
                        holes_arcs.len(),
                        a["holes"].as_array().unwrap().len(),
                        "{name}"
                    );
                }
            }
        }
        assert!(list.iter().any(|o| o["kind"] == "silkscreen"));
        assert!(list.iter().any(|o| o["kind"] == "mask"));
        assert!(list.iter().any(|o| o["kind"] == "copper"));
    }
}

#[test]
fn stroke_and_fill_openings_cut_mask_and_ink_and_finish_copper() {
    // We open a 3 x 0.5 capsule, a quarter-circle of radius 1 and width 0.5,
    // and a 2 x 1 fill over laminate. The two strokes expose copper:
    // 3*0.5 + pi*0.25^2 + (pi/2)*1*0.5 + pi*0.25^2.
    let exposed = 1.5 + PI / 8.0 + PI / 4.0;
    for (side, name, other) in [
        (Side::Top, "top", "bottom"),
        (Side::Bottom, "bottom", "top"),
    ] {
        let mut b = board(
            (0..2)
                .map(|layer| CopperItem::Region {
                    layer,
                    contour: square(0.0, 0.0, 10.0, 5.0),
                    holes: vec![],
                    net: None,
                })
                .collect(),
            vec![],
        );
        b.layers.push(Layer {
            name: "Bottom Overlay".into(),
            kind: LayerKind::Silkscreen,
            side: Some(Side::Bottom),
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        for layer in [3, 6] {
            b.graphics.push(Graphic::Area {
                layer,
                contour: square(0.0, 0.0, 10.0, 10.0),
                holes: vec![],
                owner: None,
            });
        }
        b.outline.outer = square(0.0, 0.0, 10.0, 10.0);
        for segment in [
            Segment::Line {
                from: p(1.0, 2.0),
                to: p(4.0, 2.0),
            },
            Segment::Arc {
                center: p(7.0, 2.0),
                radius: 1.0,
                start_deg: 0.0,
                end_deg: 90.0,
                clockwise: false,
            },
        ] {
            b.mask_openings
                .extend(board_model::MaskOpening::stroke(side, segment, 0.5).unwrap());
        }
        b.mask_openings.push(board_model::MaskOpening {
            side,
            contour: square(2.0, 7.0, 4.0, 8.0),
            holes: vec![],
        });
        for mode in [Mask::Conformal, Mask::Flat] {
            let (list, notes) =
                super::overlays_with_mask(&b, &[], 1.6, "Board", Copper::Outer, mode);
            assert!(notes.is_empty(), "{notes:?}");
            for kind in ["Solder mask", "Silkscreen"] {
                let remaining = area(&whole(&list, &format!("{kind} {name}")));
                assert!(
                    (remaining - (100.0 - exposed - 2.0)).abs() < 0.04,
                    "{kind}: {remaining}"
                );
                assert!((area(&whole(&list, &format!("{kind} {other}"))) - 100.0).abs() < 0.001);
            }
            assert!((area(named(&list, &format!("Finish {name}"))) - exposed).abs() < 0.04);
            let finish = exported_shape(named(&list, &format!("Finish {name}")));
            // Both round caps extend beyond their centerline endpoints.
            for (x, y) in [(0.8, 2.0), (4.2, 2.0), (8.2, 2.0), (7.0, 3.2)] {
                assert!(geo::Contains::contains(&finish, &geo::Point::new(x, y)));
            }
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn drilled_copper_junction_keeps_both_fitted_outer_runs() {
    use board_model::InputFormat;
    let outcome = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/k10-all-features.kicad_pcb"
        ))
        .unwrap();
    let (list, _) = super::kicad_overlays(
        &outcome.board,
        &outcome.fonts,
        1.51,
        "Board",
        Copper::All,
        Mask::Conformal,
    );
    let junction: Vec<_> = named(&list, "Copper bottom")["areas"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|area| area["outer_arcs"].as_array().into_iter().flatten())
        .filter(|arc| {
            (arc["center"][0].as_f64().unwrap() - 130.0).abs() < 0.01
                && (arc["center"][1].as_f64().unwrap() + 145.0).abs() < 0.01
        })
        .collect();
    // The CC0 fixture joins a 0.8 mm via to a 0.3 mm bottom track here.
    // Its reference STEP has two outer circular runs, plus the separate bore.
    assert_eq!(junction.len(), 2);
    assert!(junction
        .iter()
        .all(|arc| (arc["radius"].as_f64().unwrap() - 0.4).abs() < 0.005));
}

#[cfg(feature = "kicad")]
#[test]
fn copper_contour_strokes_keep_filled_graphic_corners() {
    use board_model::InputFormat;
    let fixtures: &[(&[u8], &str, f64, f64, usize)] = &[
        // The filled trapezoid's obtuse bottom corners remain straight in the
        // reference STEP; only the two acute top corners carry circles.
        (
            include_bytes!("../../../kicad-pcb/tests/boards/k10-all-features.kicad_pcb"),
            "Copper top",
            154.0,
            -148.5,
            2,
        ),
        // The thicker 0.3 mm triangle stroke retains all three corner circles.
        (
            include_bytes!("../../../kicad-pcb/tests/boards/k10-copper-shapes.kicad_pcb"),
            "Copper bottom",
            144.5,
            -107.0,
            3,
        ),
    ];
    for &(bytes, name, x, y, circles) in fixtures {
        let outcome = kicad_pcb::KiCad.read(bytes).unwrap();
        let (list, _) = super::kicad_overlays(
            &outcome.board,
            &outcome.fonts,
            outcome.board.thickness.unwrap_or(1.6),
            "Board",
            Copper::All,
            Mask::Conformal,
        );
        let arcs: Vec<_> = named(&list, name)["areas"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|area| area["outer_arcs"].as_array().into_iter().flatten())
            .filter(|arc| {
                (arc["center"][0].as_f64().unwrap() - x).abs() < 4.1
                    && (arc["center"][1].as_f64().unwrap() - y).abs() < 3.6
            })
            .collect();
        assert_eq!(arcs.len(), circles, "{name} near ({x}, {y}): {arcs:?}");
    }
}

#[cfg(feature = "kicad")]
#[test]
fn curved_drilled_copper_keeps_two_band_circles() {
    use board_model::InputFormat;
    let outcome = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/k10-all-features.kicad_pcb"
        ))
        .unwrap();
    let (list, _) = super::kicad_overlays(
        &outcome.board,
        &outcome.fonts,
        1.51,
        "Board",
        Copper::All,
        Mask::Conformal,
    );
    let band: Vec<_> = named(&list, "Copper top")["areas"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|area| area["outer_arcs"].as_array().into_iter().flatten())
        .filter(|arc| {
            (arc["center"][0].as_f64().unwrap() - 125.0).abs() < 0.05
                && (arc["center"][1].as_f64().unwrap() + 145.0).abs() < 0.05
        })
        .collect();
    // The CC0 fixture's 5 mm, 0.25 mm-wide arc exports an outer radius of
    // 5.125 mm and a fitted inner radius of 4.879644 mm in the reference STEP.
    assert_eq!(band.len(), 2, "{band:?}");
    for radius in [5.125, 4.879644] {
        assert!(
            band.iter()
                .any(|arc| (arc["radius"].as_f64().unwrap() - radius).abs() < 0.001),
            "{band:?}"
        );
    }
}

#[test]
fn neutral_castellated_pad_copper_ends_at_the_outline() {
    let mut b = board(
        vec![CopperItem::Pad {
            number: None,
            net: None,
            layer: 2,
            at: p(10.0, 0.0),
            shape: PadShape::Round,
            size_x: 1.6,
            size_y: 1.6,
            bottom: None,
            inner: vec![],
            rotation_deg: 0.0,
            hole: Some(Hole::Round { diameter: 1.0 }),
            plated: true,
            owner: None,
            tented: [None, None],
            mask_expansion: [None, None],
        }],
        vec![],
    );
    b.outline.outer = square(0.0, 0.0, 50.0, 30.0);
    let (list, _) = overlays(&b, 1.6, "board");
    for side in ["top", "bottom"] {
        let copper = named(&list, &format!("Copper {side}"));
        // Half an annular pad: pi*(0.8^2 - 0.5^2)/2 = 0.195*pi mm2.
        // The neutral overlay uses sampled arcs, with a coarser chord than KiCad.
        assert!((area(copper) - 0.195 * PI).abs() < 0.005);
        for a in copper["areas"].as_array().unwrap() {
            for point in a["outer"].as_array().unwrap() {
                assert!(point[1].as_f64().unwrap() >= -1e-6);
            }
        }
    }
}

#[test]
fn castellated_pad_overrides_use_the_translated_board_outline() {
    let mut b = board(
        vec![CopperItem::Pad {
            number: None,
            net: None,
            layer: 2,
            at: p(10.0, 7.0),
            shape: PadShape::Rectangle,
            size_x: 2.0,
            size_y: 2.0,
            bottom: Some((PadShape::Rectangle, 4.0, 2.0)),
            inner: vec![(4, vec![square(8.5, 6.0, 11.5, 8.0)])],
            rotation_deg: 0.0,
            hole: Some(Hole::Round { diameter: 1.0 }),
            plated: true,
            owner: None,
            tented: [None, None],
            mask_expansion: [None, None],
        }],
        vec![],
    );
    b.outline.outer = square(0.0, 7.0, 50.0, 37.0);
    b.layers[4].position = Some(board_model::StackPosition {
        depth: 0.8,
        thickness: 0.035,
    });
    let (list, _) = super::overlays(&b, &[], 1.6, "board", Copper::All);
    for (name, half_rectangle) in [
        ("Copper top", 2.0),
        ("Copper bottom", 4.0),
        ("Copper Mid Layer 1", 3.0),
    ] {
        let copper = named(&list, name);
        // Half each rectangle, less half the radius-0.5 drill: pi/8 mm2.
        assert!((area(copper) - (half_rectangle - PI / 8.0)).abs() < 0.005);
        for a in copper["areas"].as_array().unwrap() {
            for point in a["outer"].as_array().unwrap() {
                assert!(point[1].as_f64().unwrap() >= 7.0 - 1e-6, "{name}");
            }
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn custom_half_disk_mask_rims_match_step_faces() {
    // KiCad 10.0.8 STEP faces of our CC0 fixtures split the outer half-disk
    // rims: U1/U3/U4 into two circles, and the turned U2 into three.
    for (bytes, expected, half_disk_circles) in [
        (
            include_bytes!("../../../kicad-pcb/tests/boards/pad-arcs.kicad_pcb").as_slice(),
            [23, 16],
            [5, 4],
        ),
        (
            include_bytes!("../../../kicad-pcb/tests/boards/k10-all-features.kicad_pcb").as_slice(),
            [23, 10],
            [2, 0],
        ),
    ] {
        let board = kicad_pcb::read_for_step(bytes, &kicad_pcb::Variables::default())
            .unwrap()
            .board;
        let (drawn, _) = super::kicad_overlays(
            &board,
            &[],
            board.thickness.unwrap_or(1.6),
            "Board",
            Copper::Outer,
            Mask::Conformal,
        );
        for ((side, count), half_disks) in ["top", "bottom"]
            .into_iter()
            .zip(expected)
            .zip(half_disk_circles)
        {
            let mask = drawn
                .iter()
                .find(|o| o["kind"] == "mask" && o["side"] == side)
                .unwrap();
            let arcs: Vec<_> = mask["areas"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|area| {
                    area["outer_arcs"].as_array().into_iter().flatten().chain(
                        area["holes_arcs"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .flat_map(|h| h.as_array().into_iter().flatten()),
                    )
                })
                .collect();
            assert_eq!(arcs.len(), count, "{side}");
            let outer_half_disks = arcs
                .iter()
                .filter(|arc| {
                    let radius = arc["radius"].as_f64().unwrap();
                    let x = arc["center"][0].as_f64().unwrap();
                    if expected[1] == 16 {
                        (1.48..1.51).contains(&radius)
                            && [106.0, 144.0, 150.0].iter().any(|cx| (x - cx).abs() < 0.02)
                    } else {
                        (1.18..1.21).contains(&radius) && (x - 140.0).abs() < 0.02
                    }
                })
                .count();
            assert_eq!(
                outer_half_disks, half_disks,
                "{side}: fitted outer half-disks"
            );
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn custom_pad_rings_keep_their_annulus_and_separate_anchor() {
    use board_model::InputFormat;
    let outcome = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/pad-arcs.kicad_pcb"
        ))
        .unwrap();
    // README: a radius-1.2 circle stroked at width 0.3, plus a diameter-0.5
    // anchor. The anchor is disconnected from the annulus. Rotation cannot
    // change these radii or their combined area.
    let expected = std::f64::consts::PI * (1.35_f64.powi(2) - 1.05_f64.powi(2) + 0.25_f64.powi(2));
    for (center, side) in [
        (p(118.0, -108.0), "top"),
        (p(116.392305, -116.0), "top"),
        (p(138.0, -108.0), "bottom"),
    ] {
        let mut isolated = outcome.board.clone();
        isolated.copper.retain(|item| {
            matches!(item, CopperItem::PolygonPad { at, .. }
                if (at.x - center.x).hypot(at.y - center.y) < 0.000001)
        });
        assert_eq!(isolated.copper.len(), 1);
        isolated.graphics.clear();
        isolated.texts.clear();
        let (list, _) =
            super::kicad_overlays(&isolated, &[], 1.6, "Board", Copper::Outer, Mask::Conformal);
        let copper = named(&list, &format!("Copper {side}"));
        assert_eq!(copper["areas"].as_array().unwrap().len(), 2);
        // The sampled circular boundaries lose at most 0.0015 mm2 here.
        assert!((area(copper) - expected).abs() < 0.0015);
        assert!(covers(copper, center.x, center.y));
        for angle in 0..36 {
            let (s, c) = (f64::from(angle) * 10.0).to_radians().sin_cos();
            assert!(covers(copper, center.x + 1.2 * c, center.y + 1.2 * s));
            assert!(!covers(copper, center.x + 0.7 * c, center.y + 0.7 * s));
            assert!(!covers(copper, center.x + 1.351 * c, center.y + 1.351 * s));
            assert!(covers(copper, center.x + 1.051 * c, center.y + 1.051 * s));
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn copper_text_uses_the_measured_step_writer() {
    use board_model::InputFormat;
    let outcome = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/k10-text-vars.kicad_pcb"
        ))
        .unwrap();
    let (list, _) = super::kicad_overlays(
        &outcome.board,
        &outcome.fonts,
        1.51,
        "Board",
        Copper::All,
        Mask::Conformal,
    );
    let copper = list.iter().find(|o| o["name"] == "Copper top").unwrap();
    // KiCad 10.0.8 STEP from our CC0 board: 3.476639714775 mm², 26 circular edges.
    assert!((area(copper) / 3.476639714775 - 1.0).abs() < 0.005);
    let circles: usize = copper["areas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            a["outer_arcs"].as_array().map_or(0, Vec::len)
                + a["holes_arcs"].as_array().map_or(0, |holes| {
                    holes
                        .iter()
                        .map(|h| h.as_array().map_or(0, Vec::len))
                        .sum::<usize>()
                })
        })
        .sum();
    assert_eq!(circles, 26);
    // One micron inside the measured bottom of the u, beyond the old round-stroke boundary.
    assert!(covers(copper, 109.316416, -159.799414));
}

#[test]
fn mapped_pad_artwork_keeps_drills_and_routes_mask_openings() {
    // A 2 mm round pad with a 1.5 mm drill on a 200 mm2 board.
    // Disabling copper leaves only the drill opening: 200 - pi * 0.75^2.
    for role in ["none", "copper-Bottom Layer"] {
        let mut b = mask_pad(
            PadShape::Round,
            (2.0, 2.0),
            Some(1.5),
            [None, None],
            [Some(-0.5), None],
        );
        let original = b.layers.clone();
        let mapping = board_model::LayerMap::parse(&format!("Top Layer={role}")).unwrap();
        let mut notes = vec![];
        for (i, layer) in mapping.resolve(&b.layers, &mut notes).unwrap() {
            b.layers[i] = layer;
        }
        board_model::map_pad_roles(
            &mut b.copper,
            &mut b.graphics,
            &original,
            &b.layers,
            &mut notes,
        )
        .unwrap();
        let (list, _) = overlays(&b, 1.6, "Board");
        let expected = 200.0 - PI * 0.75 * 0.75;
        assert!(
            (area(&whole(&list, "Solder mask top")) - expected).abs() < 0.03,
            "{role}"
        );
        assert!(
            (area(&whole(&list, "Solder mask bottom")) - expected).abs() < 0.03,
            "{role}"
        );
        assert_eq!(area_or_zero(&list, "Copper top"), 0.0);
        if role == "none" {
            assert_eq!(area_or_zero(&list, "Copper bottom"), 0.0);
            assert_eq!(area_or_zero(&list, "Finish top"), 0.0);
        } else {
            // The bottom ring keeps its copper and the opening cannot shrink below the drill.
            assert!((area_or_zero(&list, "Copper bottom") - PI * (1.0 - 0.75 * 0.75)).abs() < 0.03);
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_silk_trapezoid_uses_the_measured_two_circular_edges() {
    let outcome = kicad_pcb::read_for_step(
        include_bytes!("../../../kicad-pcb/tests/boards/k10-all-features.kicad_pcb"),
        &Default::default(),
    )
    .unwrap();
    let mut board = outcome.board;
    // The CC0 board's unfilled silk trapezoid has corners (188,119),
    // (194,119), (193,124), (189,124) and a 0.15 mm stroke.
    board.texts.clear();
    board.graphics.retain(|g| match g {
        Graphic::Line { from, to, .. } => [from, to]
            .iter()
            .all(|p| p.x >= 188.0 && p.x <= 194.0 && p.y >= -124.0 && p.y <= -119.0),
        _ => false,
    });
    assert_eq!(board.graphics.len(), 4);
    for mode in [Mask::Conformal, Mask::Flat] {
        let (list, _) = super::kicad_overlays(&board, &[], 1.51, "Board", Copper::All, mode);
        let ink = named(&list, "Silkscreen top");
        assert_eq!(silk_arc_count(ink), 2);
        assert!((area(ink) - 3.01369329).abs() < 0.003);
    }
}

#[cfg(feature = "kicad")]
fn silk_arc_count(ink: &Value) -> usize {
    ink["areas"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| {
            a["outer_arcs"].as_array().map_or(0, Vec::len)
                + a["holes_arcs"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|h| h.as_array().map_or(0, Vec::len))
                    .sum::<usize>()
        })
        .sum()
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_outlined_silk_text_keeps_its_measured_circular_edges() {
    let outcome = kicad_pcb::read_for_step(
        include_bytes!("../../../kicad-pcb/tests/boards/k10-all-features.kicad_pcb"),
        &Default::default(),
    )
    .unwrap();
    let mut board = outcome.board;
    board.graphics.clear();
    board.texts.retain(|t| t.content == "TrueType 789");
    assert_eq!(board.texts.len(), 1);
    assert!(!outcome.fonts.is_empty());
    for mode in [Mask::Conformal, Mask::Flat] {
        let (list, _) =
            super::kicad_overlays(&board, &outcome.fonts, 1.51, "Board", Copper::All, mode);
        // The exported r,u,e,y,p,e,8,9 have 2+2+4+1+2+4+4+9 edges.
        assert_eq!(silk_arc_count(named(&list, "Silkscreen top")), 28);
    }
}

#[cfg(feature = "kicad")]
#[test]
fn bezier_paths_keep_the_step_circular_edge_counts() {
    use board_model::InputFormat;
    let read = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/bezier-step.kicad_pcb"
        ))
        .unwrap();
    for (drawn, _) in bezier_policy_drawings(&read.board) {
        for kind in ["copper", "silkscreen"] {
            let ink = drawn
                .iter()
                .find(|o| o["kind"] == kind && o["side"] == "top")
                .unwrap();
            for (row, expected) in [11, 11, 12, 6, 8, 10, 2, 2].into_iter().enumerate() {
                let y = -(105.0 + 18.0 * row as f64);
                let area = ink["areas"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|a| {
                        let pts = a["outer"].as_array().unwrap();
                        pts.iter().all(|p| (p[1].as_f64().unwrap() - y).abs() < 7.0)
                    })
                    .unwrap();
                assert_eq!(
                    area["outer_arcs"].as_array().unwrap().len(),
                    expected,
                    "{kind} row {row}"
                );
            }
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn bezier_paths_match_measured_step_boundaries_within_one_micron() {
    use board_model::InputFormat;
    let read = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/bezier-step.kicad_pcb"
        ))
        .unwrap();
    let reference: Value = serde_json::from_str(include_str!(
        "../../../kicad-pcb/tests/boards/bezier-step.edges.json"
    ))
    .unwrap();
    let point = |p: &Value| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
    let distance = |p: (f64, f64), a: (f64, f64), b: (f64, f64)| {
        let d = (b.0 - a.0, b.1 - a.1);
        let len = d.0 * d.0 + d.1 * d.1;
        let t = if len > 0.0 {
            ((p.0 - a.0) * d.0 + (p.1 - a.1) * d.1) / len
        } else {
            0.0
        }
        .clamp(0.0, 1.0);
        (p.0 - a.0 - t * d.0).hypot(p.1 - a.1 - t * d.1)
    };
    for (drawn, _) in bezier_policy_drawings(&read.board) {
        for (row, edges) in reference.as_array().unwrap().iter().enumerate() {
            let mut theirs = Vec::new();
            for e in edges.as_array().unwrap() {
                let a = point(&e["p"]);
                let b = point(&e["q"]);
                if let Some(radius) = e["radius"].as_f64() {
                    let c = point(&e["center"]);
                    let start = (a.1 - c.1).atan2(a.0 - c.0);
                    let end = (b.1 - c.1).atan2(b.0 - c.0);
                    let positive = (end - start).rem_euclid(std::f64::consts::TAU);
                    let sweep = e["sweep"].as_f64().unwrap();
                    // Rounded endpoints can put a nearly semicircular cap on either
                    // side of pi. Choose the direction closest to the measured sweep.
                    let negative = std::f64::consts::TAU - positive;
                    let signed = if (positive - sweep).abs() <= (negative - sweep).abs() {
                        sweep
                    } else {
                        -sweep
                    };
                    // Sagitta <= 0.00001 mm, derived from r*(1-cos(step/2)).
                    let n = (sweep / (2.0 * (1.0 - 0.00001 / radius).clamp(-1.0, 1.0).acos()))
                        .ceil()
                        .max(1.0) as usize;
                    let mut last = None;
                    for i in 0..=n {
                        let t = start + signed * i as f64 / n as f64;
                        let current = (c.0 + radius * t.cos(), c.1 + radius * t.sin());
                        if let Some(previous) = last {
                            theirs.push((previous, current));
                        }
                        last = Some(current);
                    }
                } else {
                    theirs.push((a, b));
                }
            }
            for kind in ["copper", "silkscreen"] {
                let shift = if kind == "copper" { 40.0 } else { 0.0 };
                let ink = drawn
                    .iter()
                    .find(|o| o["kind"] == kind && o["side"] == "top")
                    .unwrap();
                let y = -(105.0 + 18.0 * row as f64);
                let area = ink["areas"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|a| {
                        a["outer"]
                            .as_array()
                            .unwrap()
                            .iter()
                            .all(|p| (point(p).1 - y).abs() < 7.0)
                    })
                    .unwrap();
                let points: Vec<_> = area["outer"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|p| {
                        let (x, y) = point(p);
                        (x + shift, y)
                    })
                    .collect();
                let ours: Vec<_> = points
                    .iter()
                    .zip(points.iter().cycle().skip(1))
                    .map(|(a, b)| (*a, *b))
                    .collect();
                for (source, target) in [(&ours, &theirs), (&theirs, &ours)] {
                    let error = source
                        .iter()
                        .flat_map(|&(a, b)| [a, ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0), b])
                        .map(|p| {
                            target
                                .iter()
                                .map(|&(a, b)| distance(p, a, b))
                                .fold(f64::INFINITY, f64::min)
                        })
                        .fold(0.0, f64::max);
                    assert!(error <= 0.001, "{kind} row {row}: {error}");
                }
            }
        }
    }
}

#[cfg(feature = "kicad")]
fn bezier_policy_drawings(board: &Board) -> Vec<(Vec<Value>, Vec<Value>)> {
    let thickness = board.thickness.unwrap_or(1.6);
    let mut drawings = vec![overlays(board, thickness, "Board")];
    for mask in [Mask::Conformal, Mask::Flat] {
        drawings.push(super::kicad_overlays(
            board,
            &[],
            thickness,
            "Board",
            Copper::All,
            mask,
        ));
    }
    drawings
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_mask_sheets_follow_enabled_sides_even_without_openings() {
    use board_model::InputFormat;
    // This CC0 board has a 50 x 40 mm outline and no mask layers or openings.
    let source = include_str!("../../../kicad-pcb/tests/boards/silk-step-line-20.kicad_pcb");
    for (top, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
        let layers = format!(
            "{} {} (25 \"Edge.Cuts\" user)",
            if top { "(1 \"F.Mask\" user)" } else { "" },
            if bottom { "(3 \"B.Mask\" user)" } else { "" },
        );
        let input = source.replacen("(25 \"Edge.Cuts\" user)", &layers, 1);
        let read = kicad_pcb::KiCad.read(input.as_bytes()).unwrap();
        for mode in [Mask::Conformal, Mask::Flat] {
            let (list, _) =
                super::kicad_overlays(&read.board, &[], 1.6, "Board", Copper::All, mode);
            for (side, enabled) in [("top", top), ("bottom", bottom)] {
                let name = format!("Solder mask {side}");
                assert_eq!(list.iter().any(|item| item["name"] == name), enabled);
                if enabled {
                    assert!((area(named(&list, &name)) - 2000.0).abs() < 0.001);
                }
            }
            assert!(area(named(&list, "Silkscreen top")) > 0.0);
        }
        // The neutral drawing policy still supplies its default coats.
        let (list, _) = overlays(&read.board, 1.6, "Board");
        for side in ["top", "bottom"] {
            assert!((area(named(&list, &format!("Solder mask {side}"))) - 2000.0).abs() < 0.001);
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn custom_pad_rings_controls_preserve_specified_copper() {
    use board_model::InputFormat;
    // Each README specifies radius 1.2, a diameter-0.5 anchor and, where
    // present, a diameter-0.3 plated drill (0.025 mm lining on either wall).
    // We keep these concentric rings even when an exported STEP is invalid.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad-pcb/tests/boards");
    for width in [0.2_f64, 0.3, 0.4] {
        for drill in [0.0_f64, 0.3] {
            let name = format!("copper-rule-ring-w{width}-d{drill}");
            let bytes = std::fs::read(root.join(format!("{name}.kicad_pcb"))).unwrap();
            let read = kicad_pcb::KiCad.read(&bytes).unwrap();
            let (list, _) = super::kicad_overlays(
                &read.board,
                &[],
                1.6,
                "Board",
                Copper::Outer,
                Mask::Conformal,
            );
            let bore = if drill > 0.0 { 0.125_f64 } else { 0.0 };
            let expected = std::f64::consts::PI
                * ((1.2 + width / 2.0).powi(2) - (1.2 - width / 2.0).powi(2) + 0.25_f64.powi(2)
                    - bore.powi(2));
            for side in if drill > 0.0 {
                &["top", "bottom"][..]
            } else {
                &["top"][..]
            } {
                let copper = named(&list, &format!("Copper {side}"));
                assert!((area(copper) - expected).abs() < 0.0015, "{name} {side}");
                assert_eq!(covers(copper, 110.0, -110.0), drill == 0.0);
                for angle in 0..36 {
                    let (s, c) = (f64::from(angle) * 10.0).to_radians().sin_cos();
                    assert!(covers(copper, 110.0 + 1.2 * c, -110.0 + 1.2 * s));
                    assert!(!covers(copper, 110.0 + 0.7 * c, -110.0 + 0.7 * s));
                }
            }
        }
    }
}

#[test]
fn framed_knockout_cuts_ink_from_the_frame_instead_of_fitting_the_letters() {
    let mut t = text_on(3, "H", 2.0, p(155.15, -113.0));
    t.knockout = true;
    t.knockout_frame = Some(square(142.0, -122.0, 158.0, -104.0));
    let ink = contour(&square(155.0, -114.0, 156.0, -112.0)).unwrap();
    let result = MultiPolygon::new(knockout(&t, vec![ink]));
    // Our 16 by 18 mm frame minus the controlled 1 by 2 mm ink rectangle.
    assert!((result.unsigned_area() - 286.0).abs() < 0.001);
    use geo::Contains;
    assert!(result.contains(&geo::Point::new(143.0, -105.0)));
    assert!(!result.contains(&geo::Point::new(155.5, -113.0)));
    // Empty ink still leaves the entire native background.
    let empty = MultiPolygon::new(knockout(&t, vec![]));
    assert!((empty.unsigned_area() - 288.0).abs() < 0.001);
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_table_text_on_mask_cuts_an_opening() {
    let mut board = kicad_pcb::read_for_step(
        include_bytes!("../../../kicad-pcb/tests/boards/k10-dims-tables.kicad_pcb"),
        &Default::default(),
    )
    .unwrap()
    .board;
    board
        .texts
        .retain(|t| board.layers[t.layer].kind == LayerKind::SolderMask && t.content != "CC0");
    assert_eq!(board.texts.len(), 8);
    let draw = |b: &Board, kicad| {
        overlays_with_system_fonts_and_budget(
            b,
            &[],
            1.51,
            "Board",
            Copper::Outer,
            Mask::Flat,
            MAX_TEXT_SEGMENTS,
            POINTS,
            MAX_SOLID_FACES,
            kicad,
            false,
            false,
            &SystemFonts::default(),
        )
        .0
    };
    let with_ink = draw(&board, true);
    let legacy_with_ink = draw(&board, false);
    board.texts.clear();
    let borders_only = draw(&board, true);
    let legacy_without_ink = draw(&board, false);
    for side in ["top", "bottom"] {
        let name = format!("Solder mask {side}");
        let removed = area(named(&borders_only, &name)) - area(named(&with_ink, &name));
        assert!(removed > 4.0 && removed < 8.0, "{side}: {removed}");
        // Other formats keep their existing rendering policy.
        assert_eq!(
            named(&legacy_with_ink, &name),
            named(&legacy_without_ink, &name)
        );
    }
}

#[cfg(feature = "kicad")]
#[test]
fn qr_knockout_combines_modules_and_caption_on_all_faces() {
    use board_model::InputFormat;
    let source = include_str!("../../../kicad-pcb/tests/boards/k10-dims-tables.kicad_pcb");
    for hide in [false, true] {
        let source = source.replace("(knockout no)", "(knockout yes)");
        let source = if hide {
            source.replace("(hide no)", "(hide yes)")
        } else {
            source
        };
        let mut b = kicad_pcb::KiCad.read(source.as_bytes()).unwrap().board;
        b.graphics.clear();
        b.copper.clear();
        b.mask_openings.clear();
        b.texts.retain(|t| t.knockout_shape.is_some());
        assert_eq!(b.texts.len(), 6);
        let (list, _) = super::kicad_overlays(&b, &[], 1.51, "Board", Copper::Outer, Mask::Flat);
        for side in ["top", "bottom"] {
            for kind in ["Silkscreen", "Copper", "Solder mask"] {
                let overlay = whole(&list, &format!("{kind} {side}"));
                let actual = if kind == "Solder mask" {
                    180.0 * 100.0 - area(&overlay)
                } else {
                    area(&overlay)
                };
                let expected = if hide {
                    9.6 * 9.6 - 224.0 * (8.0 / 21.0_f64).powi(2)
                } else {
                    81.627004
                };
                assert!(
                    (actual - expected).abs() < 0.03,
                    "{kind} {side} hide={hide}: {actual} vs {expected}"
                );
            }
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn qr_rotated_bounds_match_independent_kicad_polygon_probes() {
    use board_model::InputFormat;
    let source = include_str!("../../../kicad-pcb/tests/boards/k10-dims-tables.kicad_pcb");
    for (angle, expected) in [
        (0, [166.0, -188.428750, 174.0, -178.0]),
        (90, [166.0, -186.0, 176.428750, -178.0]),
        (180, [166.0, -186.0, 174.0, -175.571250]),
        (270, [163.571250, -186.0, 174.0, -178.0]),
        (37, [164.398198, -187.938882, 175.601802, -176.398198]),
    ] {
        let source = source.replace("(at 170 182 0)", &format!("(at 170 182 {angle})"));
        let mut b = kicad_pcb::KiCad.read(source.as_bytes()).unwrap().board;
        b.copper.retain(|c| matches!(c, CopperItem::Region { .. }));
        b.texts.retain(|t| t.content == "CC0");
        let (list, _) = super::kicad_overlays(&b, &[], 1.51, "Board", Copper::Outer, Mask::Flat);
        let copper = whole(&list, "Copper top");
        let mut bounds = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for q in copper["areas"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|a| a["outer"].as_array().unwrap())
        {
            let (x, y) = (q[0].as_f64().unwrap(), q[1].as_f64().unwrap());
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x),
                bounds[3].max(y),
            ];
        }
        for (actual, expected) in bounds.into_iter().zip(expected) {
            // Raw KiCad text polygons and the STEP stroke approximation differ by
            // about 0.007 mm at this size; module coordinates use 0.001 mm tests.
            assert!(
                (actual - expected).abs() < 0.01,
                "angle {angle}: {actual} vs {expected}"
            );
        }
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_table_copper_keeps_measured_text_circles_and_boundary() {
    use geo::{Distance, Euclidean};
    let board = kicad_pcb::read_for_step(
        include_bytes!("../../../kicad-pcb/tests/boards/k10-dims-tables.kicad_pcb"),
        &Default::default(),
    )
    .unwrap()
    .board;
    let (overlays, _) = super::kicad_overlays(
        &board,
        &[],
        board.thickness.unwrap_or(1.6),
        "board",
        Copper::Outer,
        Mask::Conformal,
    );
    // Independent STEP measurements: 120 edges per copper face, including
    // 96 in the table, 20 in the caption and four in the grouped rectangle.
    // The reference boundary witness was 0.018660 mm from the old text.
    for (side, x, reference_area) in [
        ("top", 169.48749104262143, 62.420258544165),
        ("bottom", 199.48749104262143, 62.420237206283),
    ] {
        let copper = overlays
            .iter()
            .find(|o| o["name"] == format!("Copper {side}"))
            .unwrap();
        let areas = copper["areas"].as_array().unwrap();
        let mut circles = 0;
        let mut area = 0.0;
        let mut gap = f64::INFINITY;
        for a in areas {
            let ring = |v: &Value| {
                LineString::new(
                    v.as_array()
                        .unwrap()
                        .iter()
                        .map(|p| Coord {
                            x: p[0].as_f64().unwrap(),
                            y: p[1].as_f64().unwrap(),
                        })
                        .collect(),
                )
            };
            let exterior = ring(&a["outer"]);
            gap = gap.min(Euclidean.distance(&geo::Point::new(x, -169.8611587667078), &exterior));
            let holes: Vec<_> = a["holes"].as_array().unwrap().iter().map(ring).collect();
            area += Polygon::new(exterior, holes).unsigned_area();
            circles += a["outer_arcs"].as_array().map_or(0, Vec::len);
            circles += a["holes_arcs"]
                .as_array()
                .map_or(0, |h| h.iter().map(|h| h.as_array().unwrap().len()).sum());
        }
        assert_eq!(circles, 120, "{side}");
        assert!(gap < 0.002, "{side}: {gap}");
        assert!(
            (area / reference_area - 1.0).abs() < 0.005,
            "{side}: {area}"
        );
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_mask_table_text_uses_the_measured_hole_boundary() {
    use geo::{Distance, Euclidean};
    let board = kicad_pcb::read_for_step(
        include_bytes!("../../../kicad-pcb/tests/boards/k10-dims-tables.kicad_pcb"),
        &Default::default(),
    )
    .unwrap()
    .board;
    let (overlays, _) = super::kicad_overlays(
        &board,
        &[],
        board.thickness.unwrap_or(1.6),
        "board",
        Copper::Outer,
        Mask::Conformal,
    );
    // Independent STEP witness on the rounded top of the 2 in R2C1.
    // Preparing solid ink instead of a mask hole leaves this 0.016853 mm away.
    for (side, x) in [("top", 229.4999995), ("bottom", 259.4999995)] {
        let mask = overlays
            .iter()
            .find(|o| o["name"] == format!("Solder mask {side}"))
            .unwrap();
        let circles: usize = mask["areas"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                a["outer_arcs"].as_array().map_or(0, Vec::len)
                    + a["holes_arcs"].as_array().map_or(0, |holes| {
                        holes
                            .iter()
                            .map(|h| h.as_array().unwrap().len())
                            .sum::<usize>()
                    })
            })
            .sum();
        assert_eq!(circles, 118, "{side}");
        for witness in [
            geo::Point::new(x, -170.01296598657285),
            geo::Point::new(x - 0.0125091801193, -169.86110021588766),
        ] {
            let gap = mask["areas"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|a| a["holes"].as_array().unwrap())
                .map(|h| {
                    let ring = LineString::new(
                        h.as_array()
                            .unwrap()
                            .iter()
                            .map(|p| Coord {
                                x: p[0].as_f64().unwrap(),
                                y: p[1].as_f64().unwrap(),
                            })
                            .collect(),
                    );
                    Euclidean.distance(&witness, &ring)
                })
                .fold(f64::INFINITY, f64::min);
            assert!(gap < 0.002, "{side}: {gap}");
        }
    }
}

#[test]
fn kicad_silk_arc_probe_geometry_matches_exported_faces() {
    use board_model::InputFormat;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad-pcb/tests/boards");
    // Areas measured from KiCad 10.0.8 STEP on our CC0 probes. The filled
    // chains must reach the circle writer; the large stroked arc meets Edge.Cuts.
    for (name, expected) in [
        ("silk-arc-along", 16.709932),
        ("silk-arc-chords", 27.250859),
        ("silk-arc-turns", 17.175970),
        ("silk-rule-radius-10", 3.000590),
    ] {
        let read = kicad_pcb::KiCad
            .read(&std::fs::read(root.join(format!("{name}.kicad_pcb"))).unwrap())
            .unwrap();
        let (list, _) = super::kicad_overlays(
            &read.board,
            &read.fonts,
            read.board.stack.as_ref().unwrap().body_top,
            "Board",
            Copper::All,
            Mask::Conformal,
        );
        let silk = named(&list, "Silkscreen top");
        assert!(
            (area(silk) - expected).abs() / expected <= 0.005,
            "{name}: {}",
            area(silk)
        );
        assert!((silk["z"].as_f64().unwrap() - 1.605).abs() < 0.001);
        assert!(silk.get("thickness").is_none());
        let apex = match name {
            "silk-arc-along" => Some((124.0, -110.0)),
            "silk-arc-chords" => Some((144.0, -105.2805)),
            "silk-arc-turns" => Some((119.0, -105.0)),
            _ => None,
        };
        if let Some((x, y)) = apex {
            // Measured circular apices, within the fixture's 0.001 mm budget.
            // Distance to the segments avoids depending on tessellation phase.
            let distance = silk["areas"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|a| a["outer"].as_array().unwrap().windows(2))
                .map(|pair| {
                    let ax = pair[0][0].as_f64().unwrap();
                    let ay = pair[0][1].as_f64().unwrap();
                    let dx = pair[1][0].as_f64().unwrap() - ax;
                    let dy = pair[1][1].as_f64().unwrap() - ay;
                    let t = (((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    (x - ax - t * dx).hypot(y - ay - t * dy)
                })
                .fold(f64::INFINITY, f64::min);
            assert!(distance < 0.001, "{name}: apex distance {distance}");
        }
        if name == "silk-rule-radius-10" {
            for point in silk["areas"]
                .as_array()
                .unwrap()
                .iter()
                .flat_map(|a| a["outer"].as_array().unwrap())
            {
                assert!(point[1].as_f64().unwrap() <= -100.0 + 0.001);
            }
        }
    }
}

#[test]
fn kicad_touching_slots_keep_the_two_notch_ink_pieces() {
    use board_model::InputFormat;
    let source = include_bytes!("../../../kicad-pcb/tests/boards/k10-holes-edge-touch.kicad_pcb");
    let read = kicad_pcb::KiCad.read(source).unwrap();
    let (list, _) = super::kicad_overlays(
        &read.board,
        &read.fonts,
        read.board.stack.as_ref().unwrap().body_top,
        "Board",
        Copper::All,
        Mask::Conformal,
    );
    let silk = named(&list, "Silkscreen top");
    // The two ink pieces KiCad 10.0.8 keeps in the notches between the touching
    // slot ends on the CC0 edge-touch board (areas and bounds from its STEP).
    // The layer comparison holds every boundary point to 0.01 mm, so the bounds
    // use that limit. Our pieces are smaller (0.000463 mm2 for the right notch)
    // because the slot rims are tessellated differently; the test asks that
    // each piece is there and holds at least half of KiCad's area.
    for (expected_area, expected_bounds) in [
        (0.000551571, [111.0, -110.510886, 111.089928, -110.491615]),
        (0.000135523, [108.95453, -110.50298, 109.0, -110.497019]),
    ] {
        let pieces = silk["areas"].as_array().unwrap();
        let piece = pieces
            .iter()
            .find(|a| {
                let ring = a["outer"].as_array().unwrap();
                ring.iter().all(|p| {
                    let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
                    x >= expected_bounds[0] - 0.01
                        && x <= expected_bounds[2] + 0.01
                        && y >= expected_bounds[1] - 0.01
                        && y <= expected_bounds[3] + 0.01
                })
            })
            .unwrap_or_else(|| panic!("missing notch {expected_bounds:?}"));
        let actual_area = ring_area(&piece["outer"]).abs();
        assert!(
            actual_area >= 0.5 * expected_area && actual_area <= expected_area * 1.005,
            "notch {expected_bounds:?}: {actual_area}"
        );
        let mut bounds = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for p in piece["outer"].as_array().unwrap() {
            let (x, y) = (p[0].as_f64().unwrap(), p[1].as_f64().unwrap());
            bounds = [
                bounds[0].min(x),
                bounds[1].min(y),
                bounds[2].max(x),
                bounds[3].max(y),
            ];
        }
        for (actual, expected) in bounds.into_iter().zip(expected_bounds) {
            assert!((actual - expected).abs() <= 0.01, "{bounds:?}");
        }
    }
}

#[test]
fn gerber_mask_circle_keeps_fabrication_precision() {
    let mut b = board(vec![], vec![]);
    b.outline.outer = square(0.0, 0.0, 20.0, 20.0);
    b.mask_openings.push(board_model::MaskOpening {
        side: Side::Top,
        contour: Contour {
            segments: vec![
                Segment::Arc {
                    center: p(10.0, 10.0),
                    radius: 3.0,
                    start_deg: 0.0,
                    end_deg: 180.0,
                    clockwise: false,
                },
                Segment::Arc {
                    center: p(10.0, 10.0),
                    radius: 3.0,
                    start_deg: 180.0,
                    end_deg: 0.0,
                    clockwise: false,
                },
            ],
        },
        holes: vec![],
    });
    let (list, _) = gerber_overlays(&b, &[], 1.6, "Board", Copper::Outer, Mask::Flat);
    let expected = 400.0 - 9.0 * std::f64::consts::PI;
    assert!((area(named(&list, "Solder mask top")) - expected).abs() < 0.01);
}

/// Original hand-written CC0 geometry: a hole-only drill pad, as a Gerber set gives it.
fn drill_pad(at: Point, hole: board_model::Hole, plated: bool) -> CopperItem {
    CopperItem::PolygonPad {
        number: None,
        net: None,
        layer: 2,
        at,
        shapes: vec![],
        bottom: None,
        inner: vec![],
        hole: Some(hole),
        plated,
        owner: None,
        tented: [Some(true); 2],
        mask_expansion: [None; 2],
    }
}

/// Copper and legend ink as plotted over 8..12 mm, drilled by `drills`, on a 20 x 20 board.
fn gerber_drilled(drills: Vec<CopperItem>) -> Vec<Value> {
    let mut copper = vec![CopperItem::Region {
        layer: 0,
        contour: square(8.0, 8.0, 12.0, 12.0),
        holes: vec![],
        net: None,
    }];
    copper.extend(drills);
    let mut b = board(
        copper,
        vec![Graphic::Area {
            layer: 3,
            contour: square(8.0, 8.0, 12.0, 12.0),
            holes: vec![],
            owner: None,
        }],
    );
    b.outline.outer = square(0.0, 0.0, 20.0, 20.0);
    gerber_overlays(&b, &[], 1.6, "Board", Copper::Outer, Mask::Flat).0
}

/// The areas of the top copper, silkscreen, laminate and mask, against what the drills take
/// from the 16 mm2 of artwork, the 400 mm2 face and the closed mask.
fn assert_gerber_drilled(list: &[Value], bore: f64, drill: f64) {
    for (name, want) in [
        ("Copper top", 16.0 - bore),
        ("Silkscreen top", 16.0 - drill),
        ("Laminate top", 400.0 - drill),
        ("Solder mask top", 400.0),
    ] {
        let found = area(named(list, name));
        assert!((found - want).abs() < 0.002, "{name}: {found}, want {want}");
    }
}

fn disc(diameter: f64) -> f64 {
    std::f64::consts::PI * diameter * diameter / 4.0
}

#[test]
fn gerber_drills_cut_laminate_and_ink_at_the_drill_and_plated_copper_at_the_bore() {
    let hole = board_model::Hole::Round { diameter: 0.8 };
    let list = gerber_drilled(vec![drill_pad(p(10.0, 10.0), hole, true)]);
    // 25 micrometers of lining on every side.
    assert_gerber_drilled(&list, disc(0.75), disc(0.8));
}

#[test]
fn gerber_unplated_drills_cut_copper_at_the_drill() {
    let hole = board_model::Hole::Round { diameter: 1.0 };
    let list = gerber_drilled(vec![drill_pad(p(10.0, 10.0), hole, false)]);
    assert_gerber_drilled(&list, disc(1.0), disc(1.0));
}

#[test]
fn gerber_plated_slots_keep_their_lining_and_lose_all_ink() {
    let hole = board_model::Hole::Slot {
        width: 0.8,
        length: 1.84,
        rotation_deg: 30.0,
    };
    let list = gerber_drilled(vec![drill_pad(p(10.0, 10.0), hole, true)]);
    assert_gerber_drilled(&list, disc(0.75) + 0.75 * 1.04, disc(0.8) + 0.8 * 1.04);
}

#[test]
fn gerber_tented_vias_have_the_via_bore_and_no_ink() {
    let list = gerber_drilled(vec![CopperItem::Via {
        protection: Default::default(),
        net: None,
        at: p(10.0, 10.0),
        diameter: 0.4,
        drill: 0.4,
        tented: [Some(true); 2],
        mask_expansion: [Some(0.0); 2],
        layers: None,
    }]);
    assert_gerber_drilled(&list, disc(0.374508), disc(0.4));
}

#[test]
fn gerber_ink_left_beside_a_drill_stays_however_small() {
    // 0.02 x 0.03 mm of this ink lies outside the 0.8 mm drill's top.
    let hole = board_model::Hole::Round { diameter: 0.8 };
    let mut b = board(
        vec![drill_pad(p(10.0, 10.0), hole, false)],
        vec![Graphic::Area {
            layer: 3,
            contour: square(9.99, 10.2, 10.01, 10.43),
            holes: vec![],
            owner: None,
        }],
    );
    b.outline.outer = square(0.0, 0.0, 20.0, 20.0);
    let (list, _) = gerber_overlays(&b, &[], 1.6, "Board", Copper::Outer, Mask::Flat);
    let left = area(named(&list, "Silkscreen top"));
    assert!((left - 0.0006).abs() < 0.00002, "{left}");
}

#[test]
fn gerber_vias_add_no_copper_the_layer_files_do_not_draw() {
    let list = gerber_drilled(vec![CopperItem::Via {
        protection: Default::default(),
        net: None,
        at: p(15.0, 15.0),
        diameter: 0.4,
        drill: 0.4,
        tented: [Some(true); 2],
        mask_expansion: [Some(0.0); 2],
        layers: None,
    }]);
    assert!((area(named(&list, "Copper top")) - 16.0).abs() < 0.002);
    assert!((area(named(&list, "Silkscreen top")) - 16.0).abs() < 0.002);
}

/// Every ring of an overlay, outer rings first within each area.
fn all_rings(o: &Value) -> Vec<Vec<(f64, f64)>> {
    let ring = |r: &Value| {
        r.as_array()
            .unwrap()
            .iter()
            .map(|q| (q[0].as_f64().unwrap(), q[1].as_f64().unwrap()))
            .collect::<Vec<_>>()
    };
    o["areas"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|a| {
            std::iter::once(ring(&a["outer"]))
                .chain(a["holes"].as_array().unwrap().iter().map(ring))
        })
        .collect()
}

#[test]
fn rounded_board_corners_keep_their_straight_edges_on_the_board_edge() {
    // A 20 x 10 board with corners of radius 3: its straight edges are x = +-10 and y = +-5,
    // running between the tangent points. Rim annotation once pulled them 0.0145 mm inward.
    let mut b = board(vec![], vec![]);
    b.outline.outer = rounded_rect();
    let (list, _) = overlays(&b, 1.6, "Board");
    for name in ["Solder mask top", "Solder mask bottom", "Laminate top"] {
        let o = named(&list, name);
        let outer = &all_rings(o)[0];
        for t in [
            (-7.0, -5.0),
            (7.0, -5.0),
            (10.0, -2.0),
            (10.0, 2.0),
            (7.0, 5.0),
            (-7.0, 5.0),
            (-10.0, 2.0),
            (-10.0, -2.0),
        ] {
            assert!(
                outer.iter().any(|q| (q.0 - t.0).hypot(q.1 - t.1) <= 2e-6),
                "{name}: the tangent point {t:?} is missing from {outer:?}"
            );
        }
        for x in [-6.9, -3.0, 0.0, 3.0, 6.9] {
            assert!(covers(o, x, -4.9999) && covers(o, x, 4.9999), "{name} {x}");
        }
        for y in [-1.9, 0.0, 1.9] {
            assert!(covers(o, -9.9999, y) && covers(o, 9.9999, y), "{name} {y}");
        }
    }
}

#[test]
fn large_altium_circles_stay_within_five_microns_of_the_true_circle() {
    // A 5 mm round pad (mask opening 5.2 mm) and a round cutout of radius 2.
    let pad = CopperItem::Pad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(10.0, 10.0),
        shape: PadShape::Round,
        size_x: 5.0,
        size_y: 5.0,
        rotation_deg: 0.0,
        hole: None,
        plated: false,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    };
    let mut b = board(vec![pad], vec![]);
    b.outline.outer = square(0.0, 0.0, 30.0, 20.0);
    b.outline.cutouts = vec![Contour {
        segments: vec![Segment::Arc {
            center: p(22.0, 10.0),
            radius: 2.0,
            start_deg: 0.0,
            end_deg: 0.0,
            clockwise: false,
        }],
    }];
    let (list, _) = overlays(&b, 1.6, "Board");
    // Largest distance of a ring's vertices and chord midpoints from the circle.
    let stray = |o: &Value, c: (f64, f64), r: f64| {
        let rings: Vec<_> = all_rings(o)
            .into_iter()
            .filter(|ring| {
                ring.iter()
                    .all(|q| ((q.0 - c.0).hypot(q.1 - c.1) - r).abs() < 0.05)
            })
            .collect();
        assert!(!rings.is_empty(), "no ring of radius {r}");
        rings
            .iter()
            .flat_map(|ring| {
                ring.iter()
                    .zip(ring.iter().cycle().skip(1))
                    .flat_map(|(a, b)| [*a, ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0)])
            })
            .map(|q| ((q.0 - c.0).hypot(q.1 - c.1) - r).abs())
            .fold(0.0f64, f64::max)
    };
    let finish = stray(named(&list, "Finish top"), (10.0, 10.0), 2.5);
    assert!(finish <= 0.005, "{finish}");
    let mask = whole(&list, "Solder mask top");
    let opening = stray(&mask, (10.0, 10.0), 2.6);
    assert!(opening <= 0.005, "{opening}");
    let cutout = stray(&mask, (22.0, 10.0), 2.0);
    assert!(cutout <= 0.005 + 2e-6, "{cutout}");
    // Other formats keep the tolerances measured against their own exports.
    assert_eq!(Geometry::for_format(true, false).chord, KICAD_CHORD);
    assert_eq!(Geometry::for_format(false, true).chord, CHORD);
}

/// An octagon as the Altium reader gives it: corners cut at 45 degrees by a quarter of the
/// shorter side, turned by `deg`.
fn octagon(at: Point, size_x: f64, size_y: f64, deg: f64) -> Contour {
    let (a, b) = (size_x / 2.0, size_y / 2.0);
    let c = size_x.min(size_y) / 4.0;
    let corners = [
        (a, -b + c),
        (a, b - c),
        (a - c, b),
        (-a + c, b),
        (-a, b - c),
        (-a, -b + c),
        (-a + c, -b),
        (a - c, -b),
    ]
    .map(|(x, y)| turned(at, x, y, deg));
    Contour {
        segments: corners
            .iter()
            .zip(corners.iter().cycle().skip(1))
            .map(|(&from, &to)| Segment::Line { from, to })
            .collect(),
    }
}

#[test]
fn an_octagon_pad_opens_the_mask_as_an_octagon_of_the_grown_size() {
    for deg in [0.0, 30.0, 90.0, 217.0] {
        let pad = CopperItem::PolygonPad {
            number: None,
            net: None,
            inner: Vec::new(),
            layer: 0,
            at: p(10.0, 5.0),
            shapes: vec![octagon(p(10.0, 5.0), 2.0, 1.0, deg)],
            bottom: None,
            hole: None,
            plated: false,
            owner: None,
            tented: [None, None],
            mask_expansion: [None, None],
        };
        let mut b = board(vec![pad], vec![]);
        b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
        let (list, _) = overlays(&b, 1.6, "Board");
        // Grown by 0.1 on every side: 2.2 x 1.2 with corners cut by 0.3.
        let want = 200.0 - (2.2 * 1.2 - 4.0 * 0.3 * 0.3 / 2.0);
        let got = area(&whole(&list, "Solder mask top"));
        assert!((got - want).abs() < 1e-4, "{deg}: {got} {want}");
    }
    // Anything else is still offset: a rectangle, or an eight-sided shape with other cuts.
    assert!(grown_octagon(&square(0.0, 0.0, 1.0, 1.0), 0.1).is_none());
    let mut other = octagon(p(0.0, 0.0), 2.0, 1.0, 0.0);
    if let Some(Segment::Line { from, .. }) = other.segments.get_mut(0) {
        from.y += 0.05;
    }
    assert!(grown_octagon(&other, 0.1).is_none());
}

#[test]
fn a_small_piece_of_ink_split_off_at_the_coat_over_copper_is_kept() {
    // Copper ends at x = 5 and its coat at 5.01. A 0.15 mm silk line ends so that its round
    // end reaches 0.003 mm past the coat: well under 0.001 mm2 of ink over bare laminate.
    let tip = 5.013;
    let b = board(
        vec![CopperItem::Region {
            layer: 0,
            contour: square(0.0, 3.0, 5.0, 7.0),
            holes: vec![],
            net: None,
        }],
        vec![Graphic::Line {
            layer: 3,
            from: p(3.0, 5.0),
            to: p(tip - 0.075, 5.0),
            width: 0.15,
            owner: None,
        }],
    );
    let (list, _) = overlays(&b, 1.6, "Board");
    let ink = whole(&list, "Silkscreen top");
    assert!(covers(&ink, tip - 0.0005, 5.0), "{ink}");
}

#[test]
fn altium_plane_slot_via_intersection_keeps_the_copper_corner() {
    // Our CC0 all-features board, README step 15. RND has no net; the
    // GND via at (34, 5) gets a clearance on the +3V3 plane.
    let geometry = Geometry::for_format(false, false).plane();
    let slot = Hole::Slot {
        width: 1.616,
        length: 2.416,
        rotation_deg: 45.0,
    }
    .outline(p(34.1, 6.7), 0.0);
    let slot = geometry.contour(&slot).unwrap();
    let via = geometry.circle(p(34.0, 5.0), 0.658).unwrap();
    let overlap = slot.intersection(&via);
    // Analytic intersection of r=.808 about (33.8171572875,6.4171572875)
    // and r=.658 about (34,5); the former coarse chords missed by .016 mm.
    let distance = overlap
        .0
        .iter()
        .flat_map(|p| p.exterior().0.iter())
        .map(|p| (p.x - 34.08003184445).hypot(p.y - 5.65311477083))
        .fold(f64::INFINITY, f64::min);
    assert!(
        distance < 0.003,
        "slot/via intersection moved {distance} mm"
    );
}

/// Top (depth 0), In1 (0.5), and bottom (1.565) copper, the layer for all copper (3), and a copper
/// layer "Signal" (4) whose place in the stack is not known. The board is 30 x 20 mm.
fn stack_with_an_unplaced_layer(copper: Vec<CopperItem>, graphics: Vec<Graphic>) -> Board {
    let layer = |name: &str, side, depth: Option<f64>| Layer {
        name: name.into(),
        kind: LayerKind::Copper,
        side,
        position: depth.map(|depth| board_model::StackPosition {
            depth,
            thickness: 0.035,
        }),
        purpose: None,
        pair: None,
        counts: None,
    };
    let mut b = board(copper, graphics);
    b.layers = vec![
        layer("F.Cu", Some(Side::Top), Some(0.0)),
        layer("In1.Cu", None, Some(0.5)),
        layer("B.Cu", Some(Side::Bottom), Some(1.565)),
        layer("Multi-Layer", None, None),
        layer("Signal", None, None),
    ];
    b.unplaced_copper = vec![4];
    b.outline.outer = square(0.0, 0.0, 30.0, 20.0);
    b
}

/// A 2 x 2 mm pad with a 1 x 1 mm square hole at (20, 10): 3 mm2 of copper.
fn square_drilled_pad(layer: usize) -> CopperItem {
    CopperItem::Pad {
        number: None,
        net: None,
        layer,
        at: p(20.0, 10.0),
        shape: PadShape::Rectangle,
        size_x: 2.0,
        size_y: 2.0,
        rotation_deg: 0.0,
        bottom: None,
        inner: Vec::new(),
        hole: Some(board_model::Hole::Square {
            side: 1.0,
            rotation_deg: 0.0,
        }),
        plated: false,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    }
}

/// A 1 mm track from (2, 5) to (8, 5) and a 0.5 mm arc of radius 3 about (10, 10), 0 to 90 degrees.
fn a_line_and_an_arc(layer: usize) -> Vec<CopperItem> {
    vec![
        track(layer, p(2.0, 5.0), p(8.0, 5.0), 1.0),
        CopperItem::TrackArc {
            layer,
            center: p(10.0, 10.0),
            radius: 3.0,
            start_deg: 0.0,
            end_deg: 90.0,
            width: 0.5,
            net: None,
        },
    ]
}

/// Whether the overlay, if there is one, has the middle of the track and of the arc.
fn has_line_and_arc(list: &[Value], name: &str) -> [bool; 2] {
    let at = 10.0 + 3.0 / 2f64.sqrt();
    list.iter()
        .find(|o| o["name"] == name)
        .map_or([false; 2], |o| [covers(o, 5.0, 5.499), covers(o, at, at)])
}

const COPPER_OVERLAYS: [&str; 4] = [
    "Copper top",
    "Copper In1.Cu",
    "Copper bottom",
    "Copper Signal",
];

#[test]
fn a_through_hole_pad_on_all_copper_is_on_every_placed_layer() {
    let b = stack_with_an_unplaced_layer(vec![square_drilled_pad(3)], vec![]);
    let (list, notes) = super::overlays(&b, &[], 1.6, "Board", Copper::All);
    assert!(notes.is_empty(), "{notes:?}");
    for name in ["Copper top", "Copper In1.Cu", "Copper bottom"] {
        let a = area_or_zero(&list, name);
        assert!((a - 3.0).abs() < 0.001, "{name}: {a}");
    }
    assert_eq!(area_or_zero(&list, "Copper Signal"), 0.0);
}

#[test]
fn a_line_and_an_arc_on_one_inner_layer_are_on_that_layer_only() {
    let b = stack_with_an_unplaced_layer(a_line_and_an_arc(1), vec![]);
    let (list, notes) = super::overlays(&b, &[], 1.6, "Board", Copper::All);
    assert!(notes.is_empty(), "{notes:?}");
    for name in COPPER_OVERLAYS {
        let expected = [name == "Copper In1.Cu"; 2];
        assert_eq!(has_line_and_arc(&list, name), expected, "{name}");
    }
}

#[test]
fn a_line_and_an_arc_with_no_known_place_are_on_no_layer_and_named() {
    let graphics = vec![Graphic::Line {
        layer: 4,
        from: p(2.0, 15.0),
        to: p(8.0, 15.0),
        width: 1.0,
        owner: None,
    }];
    let mut b = stack_with_an_unplaced_layer(a_line_and_an_arc(4), graphics);
    b.texts.push(text_on(4, "HH", 2.0, p(2.0, 2.0)));
    for copper in [Copper::Outer, Copper::All] {
        let (list, notes) = super::overlays(&b, &[], 1.6, "Board", copper);
        for name in COPPER_OVERLAYS {
            assert_eq!(area_or_zero(&list, name), 0.0, "{copper:?} {name}");
        }
        assert_eq!(
            messages(&notes),
            [
                "4 copper item(s) are drawn on no layer, as the layer stack does not say where \
              their layers lie: \"Signal\""
            ],
            "{copper:?}"
        );
    }
}

#[test]
fn a_drilled_pad_with_no_known_place_has_no_copper_and_keeps_its_hole() {
    let b = stack_with_an_unplaced_layer(vec![square_drilled_pad(4)], vec![]);
    let (list, notes) = super::overlays(&b, &[], 1.6, "Board", Copper::All);
    for name in COPPER_OVERLAYS {
        assert_eq!(area_or_zero(&list, name), 0.0, "{name}");
    }
    assert!(!covers(&whole(&list, "Solder mask top"), 20.0, 10.0));
    assert_eq!(
        messages(&notes),
        [
            "1 copper item(s) are drawn on no layer, as the layer stack does not say where their \
          layers lie: \"Signal\""
        ]
    );
}

#[test]
fn a_via_that_ends_on_a_layer_with_no_known_place_has_no_inner_ring() {
    // A 4 x 4 pour on In1 (16 mm2) around a via with a 0.5 mm drill: the drill is still cut,
    // 16 - pi * 0.0625 = 15.8037.
    let via = CopperItem::Via {
        protection: Default::default(),
        net: None,
        at: p(5.0, 5.0),
        diameter: 1.0,
        drill: 0.5,
        tented: [Some(true), Some(true)],
        mask_expansion: [None; 2],
        layers: Some((0, 4)),
    };
    let pour = CopperItem::Region {
        layer: 1,
        contour: square(3.0, 3.0, 7.0, 7.0),
        holes: vec![],
        net: None,
    };
    let b = stack_with_an_unplaced_layer(vec![via.clone(), pour], vec![]);
    let (list, notes) = super::overlays(&b, &[], 1.6, "Board", Copper::All);
    let inner = area(named(&list, "Copper In1.Cu"));
    assert!((inner - 15.8037).abs() < 0.01, "{inner}");
    assert!(area(named(&list, "Copper top")) > 0.5);
    assert_eq!(area_or_zero(&list, "Copper bottom"), 0.0);
    assert_eq!(
        messages(&notes),
        [
            "1 via(s) have no ring on any inner layer, as the layer stack does not say where the \
          layers they end on lie: \"Signal\""
        ]
    );
    // Alone, it leaves In1 empty.
    let b = stack_with_an_unplaced_layer(vec![via], vec![]);
    let (list, _) = super::overlays(&b, &[], 1.6, "Board", Copper::All);
    assert_eq!(area_or_zero(&list, "Copper In1.Cu"), 0.0);
}

/// The band a 0.01 mm wide line covers, as the KiCad reader states it.
fn hairline_stadium(a: Point, b: Point) -> Contour {
    let h = 0.005;
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let (x, y) = (-dy / dx.hypot(dy) * h, dx / dx.hypot(dy) * h);
    let left = y.atan2(x).to_degrees();
    let cap = |center, from: f64| Segment::Arc {
        center,
        radius: h,
        start_deg: from.rem_euclid(360.0),
        end_deg: (from - 180.0).rem_euclid(360.0),
        clockwise: true,
    };
    Contour {
        segments: vec![
            Segment::Line {
                from: p(a.x + x, a.y + y),
                to: p(b.x + x, b.y + y),
            },
            cap(b, left),
            Segment::Line {
                from: p(b.x - x, b.y - y),
                to: p(a.x - x, a.y - y),
            },
            cap(a, left - 180.0),
        ],
    }
}

#[test]
fn a_logo_with_a_hairline_border_is_drawn_whole() {
    // A polygon of 6,000 points over copper, opened in the mask with a 0.01 mm border: 216,000
    // points with 32-sided round ends, so more than the budget for copper holes.
    let n = 6000;
    let at = |k: usize| {
        let a = 2.0 * PI * (k % n) as f64 / n as f64;
        p(10.0 + 5.0 * a.cos(), 10.0 + 5.0 * a.sin())
    };
    let opening = |contour| board_model::MaskOpening {
        side: Side::Top,
        contour,
        holes: vec![],
    };
    let mut b = board(
        vec![CopperItem::Region {
            layer: 0,
            contour: square(2.0, 2.0, 18.0, 18.0),
            holes: vec![],
            net: None,
        }],
        vec![],
    );
    b.outline.outer = square(0.0, 0.0, 20.0, 20.0);
    // The border first, as the reader states it.
    b.mask_openings = (0..n)
        .map(|k| opening(hairline_stadium(at(k), at(k + 1))))
        .collect();
    b.mask_openings.push(opening(Contour {
        segments: (0..n)
            .map(|k| Segment::Line {
                from: at(k),
                to: at(k + 1),
            })
            .collect(),
    }));
    let (list, notes) = overlays(&b, 1.6, "Board");
    assert!(
        !messages(&notes).iter().any(|m| m.contains("left out")),
        "{notes:?}"
    );
    // The copper that shows: the polygon and the outer half of its border. Thinning puts chords
    // of at most 0.005 mm sagitta into its edge, which takes up to two thirds of that along the
    // 31.4 mm around it: 0.105. Without the border, 0.157 would be missing.
    let finish = area(named(&list, "Finish top"));
    let whole = PI * 5.005 * 5.005;
    assert!(finish < whole + 1e-6 && whole - finish < 0.11, "{finish}");
}

#[test]
fn a_used_up_area_budget_keeps_the_largest_and_names_the_layer() {
    let mut graphics: Vec<Graphic> = (0..20)
        .map(|i| {
            let x = f64::from(i) * 0.3;
            Graphic::Area {
                layer: 3,
                contour: square(x, 0.0, x + 0.2, 0.2),
                holes: vec![],
                owner: None,
            }
        })
        .collect();
    graphics.push(Graphic::Area {
        layer: 3,
        contour: square(1.0, 1.0, 9.0, 9.0),
        holes: vec![],
        owner: None,
    });
    let mut b = board(vec![], graphics);
    b.outline.outer = square(0.0, 0.0, 10.0, 10.0);
    let (list, notes) = super::overlays_within_mask(
        &b,
        &[],
        1.6,
        "Board",
        Copper::Outer,
        Mask::Conformal,
        100,
        PointBudgets {
            holes: 8,
            areas: 12,
        },
        MAX_SOLID_FACES,
    );
    assert_eq!(
        messages(&notes),
        ["18 drawn area(s) left out, the smallest first: the drawing budget of 12 points is used up (18 on \"Top Overlay\")"]
    );
    assert!((area(named(&list, "Silkscreen top")) - (64.0 + 2.0 * 0.04)).abs() < 0.001);
}

/// A polygon pad 3.0 x 1.5 obround at (5, 5), turned `turn`, with this mask expansion.
fn obround_pad(turn: f64, hole: Option<board_model::Hole>, expansion: f64) -> CopperItem {
    CopperItem::PolygonPad {
        number: None,
        net: None,
        inner: Vec::new(),
        bottom: None,
        layer: 0,
        at: p(5.0, 5.0),
        shapes: vec![board_model::pad_outline(
            PadShape::Oval,
            3.0,
            1.5,
            p(5.0, 5.0),
            turn,
        )],
        hole,
        plated: hole.is_some(),
        owner: None,
        tented: [None, None],
        mask_expansion: [Some(expansion); 2],
    }
}

/// How much of the top mask of a 20 x 10 board with this copper is open, and the notes.
fn opened_area(copper: Vec<CopperItem>) -> (f64, Vec<String>) {
    let mut b = board(copper, vec![]);
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    let (list, notes) = overlays(&b, 1.6, "Board");
    (
        200.0 - area(&whole(&list, "Solder mask top")),
        messages(&notes),
    )
}

#[test]
fn a_negative_expansion_shrinks_a_convex_polygon_pad() {
    // 3.0 x 1.5 shrunk by 0.2 is 2.6 x 1.1 with round ends: 1.5 * 1.1 + pi * 0.55^2.
    let expected = 1.5 * 1.1 + PI * 0.55 * 0.55;
    for turn in [0.0, 30.0] {
        let (open, notes) = opened_area(vec![obround_pad(turn, None, -0.2)]);
        assert!(notes.is_empty(), "{notes:?}");
        assert!((open - expected).abs() < 0.02, "{turn}: {open}");
    }
}

#[test]
fn a_polygon_pad_shrunk_to_nothing_has_no_opening() {
    let (open, notes) = opened_area(vec![obround_pad(30.0, None, -0.914)]);
    assert!(notes.is_empty(), "{notes:?}");
    assert!(open.abs() < 1e-6, "{open}");
}

#[test]
fn a_shrunk_away_drilled_pad_leaves_one_round_mask_pad_opening_per_side() {
    let mut b = board(
        vec![obround_pad(
            0.0,
            Some(board_model::Hole::Round { diameter: 0.9 }),
            -0.914,
        )],
        vec![],
    );
    b.outline.outer = square(0.0, 0.0, 20.0, 10.0);
    b.mask_openings = [board_model::Side::Top, board_model::Side::Bottom]
        .map(|side| board_model::MaskOpening {
            side,
            contour: board_model::pad_outline(PadShape::Round, 1.6, 1.6, p(5.0, 5.0), 0.0),
            holes: Vec::new(),
        })
        .to_vec();
    let (list, _) = overlays(&b, 1.6, "Board");
    for name in ["Solder mask top", "Solder mask bottom"] {
        let open = 200.0 - area(&whole(&list, name));
        assert!((open - PI * 0.8 * 0.8).abs() < 0.02, "{name}: {open}");
    }
}

#[test]
fn a_negative_expansion_keeps_a_polygon_pad_that_is_not_convex() {
    use board_model::{Contour, Segment};
    // An L of 3 mm2.
    let corners = [
        p(4.0, 4.0),
        p(6.0, 4.0),
        p(6.0, 5.0),
        p(5.0, 5.0),
        p(5.0, 6.0),
        p(4.0, 6.0),
    ];
    let mut pad = obround_pad(0.0, None, -0.2);
    if let CopperItem::PolygonPad { shapes, .. } = &mut pad {
        *shapes = vec![Contour {
            segments: corners
                .iter()
                .zip(corners.iter().cycle().skip(1))
                .map(|(&from, &to)| Segment::Line { from, to })
                .collect(),
        }];
    }
    let (open, notes) = opened_area(vec![pad]);
    assert!((open - 3.0).abs() < 1e-3, "{open}");
    assert!(
        notes.iter().any(|n| n.contains("negative mask expansion")),
        "{notes:?}"
    );
}
