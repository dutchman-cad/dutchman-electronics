use super::*;

fn board(name: &str) -> ReadOutcome {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(format!("{name}.circuit.json"));
    CircuitJson.read(&std::fs::read(path).unwrap()).unwrap()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.001
}

/// Every corner of a contour made of lines.
fn corners(c: &Contour) -> Vec<(f64, f64)> {
    c.segments
        .iter()
        .filter_map(|s| match s {
            Segment::Line { from, .. } => Some((from.x, from.y)),
            Segment::Arc { .. } => None,
        })
        .collect()
}

fn tracks(o: &ReadOutcome) -> Vec<&CopperItem> {
    o.board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Track { .. }))
        .collect()
}

fn has_note(o: &ReadOutcome, start: &str) -> bool {
    o.notes.iter().any(|n| n.message.contains(start))
}

#[test]
fn outline_only_is_a_centered_rectangle() {
    let o = board("outline-only");
    assert_eq!(o.board.thickness, Some(1.6));
    assert_eq!(
        corners(&o.board.outline.outer),
        vec![(-25.0, -15.0), (25.0, -15.0), (25.0, 15.0), (-25.0, 15.0)]
    );
    assert!(o.board.outline.cutouts.is_empty());
    assert!(o.board.copper.is_empty());
    let copper: Vec<&str> = o
        .board
        .layers
        .iter()
        .filter(|l| l.kind == LayerKind::Copper && l.side.is_some())
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(copper, vec!["top", "bottom"]);
    assert!(
        o.notes
            .iter()
            .all(|n| n.severity == board_model::Severity::Info),
        "{:?}",
        o.notes
    );
}

#[test]
fn a_hole_and_a_cutout_become_openings() {
    let o = board("holes-cutout");
    let cutouts = &o.board.outline.cutouts;
    assert_eq!(cutouts.len(), 2);
    let round = cutouts
        .iter()
        .find_map(|c| match c.segments.first() {
            Some(Segment::Arc { center, radius, .. }) if c.segments.len() == 1 => {
                Some((*center, *radius))
            }
            _ => None,
        })
        .unwrap();
    assert!(close(round.0.x, -15.0) && close(round.0.y, 0.0) && close(round.1, 1.5));
    let square = cutouts.iter().find(|c| c.segments.len() == 4).unwrap();
    assert_eq!(
        corners(square),
        vec![(5.0, -5.0), (15.0, -5.0), (15.0, 5.0), (5.0, 5.0)]
    );
}

#[test]
fn a_trace_a_via_and_pads() {
    let o = board("traces-vias");
    let t = tracks(&o);
    assert_eq!(t.len(), 1);
    let CopperItem::Track {
        layer,
        from,
        to,
        width,
        ..
    } = t[0]
    else {
        panic!("not a track")
    };
    assert_eq!(o.board.layers[*layer].name, "top");
    assert!(close(from.x, -11.175) && close(to.x, 11.175) && close(*width, 0.15));
    let vias: Vec<_> = o
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                at,
                diameter,
                drill,
                ..
            } => Some((*at, *diameter, *drill)),
            _ => None,
        })
        .collect();
    assert_eq!(vias.len(), 1);
    assert!(close(vias[0].0.y, 8.0) && close(vias[0].1, 0.6) && close(vias[0].2, 0.3));
    let pads = o
        .board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Pad { .. }))
        .count();
    assert_eq!(pads, 4);
    let names: Vec<&str> = o
        .board
        .components
        .iter()
        .map(|c| c.designator.as_str())
        .collect();
    assert_eq!(names, vec!["R1", "R2"]);
}

#[test]
fn silkscreen_text_and_graphics_are_read() {
    let o = board("silkscreen");
    // The text is drawn as tscircuit's view draws it, in pen strokes of its own alphabet.
    assert!(o.board.texts.is_empty());
    let pen: Vec<&Graphic> = o
        .board
        .graphics
        .iter()
        .filter(|g| matches!(g, Graphic::Line { width, .. } if close(*width, 0.18)))
        .collect();
    assert!(pen.len() > 20, "{pen:?}");
    for g in &pen {
        let Graphic::Line { layer, .. } = g else {
            panic!("not a line")
        };
        assert_eq!(o.board.layers[*layer].kind, LayerKind::Silkscreen);
        assert_eq!(o.board.layers[*layer].side, Some(Side::Top));
    }
    // "DUTCHMAN" at 2 mm: its ink (pen included) is centered on the anchor (0, 8). The glyphs
    // reach from 0.257813 (C's top) to 0.962139 (C's foot) of the size, plus the pen; from D's
    // stem (0.096 into the first advance of 0.692052) to N's right stem (7 advances and 0.509
    // in), plus the pen.
    let (x0, y0, x1, y1) = ink(&pen);
    assert!(
        close((x0 + x1) / 2.0, 0.0) && close((y0 + y1) / 2.0, 8.0),
        "{x0} {y0} {x1} {y1}"
    );
    assert!(
        close(y1 - y0, (0.962139 - 0.257813) * 2.0 + 0.18),
        "{}",
        y1 - y0
    );
    assert!(close(x1 - x0, 10.808182), "{}", x1 - x0);
    // A line, a rectangle (four lines) and a circle (one whole arc).
    let lines = o
        .board
        .graphics
        .iter()
        .filter(|g| matches!(g, Graphic::Line { width, .. } if !close(*width, 0.18)))
        .count();
    let arcs = o
        .board
        .graphics
        .iter()
        .filter(|g| matches!(g, Graphic::Arc { .. }))
        .count();
    assert_eq!((lines, arcs), (5, 1));
    assert!(!has_note(&o, "silkscreen graphics"), "{:?}", o.notes);
}

/// Reads a hand-written list of elements.
fn read_json(json: &str) -> ReadOutcome {
    CircuitJson.read(json.as_bytes()).unwrap()
}

fn silk(o: &ReadOutcome) -> &[Graphic] {
    &o.board.graphics
}

#[test]
fn silkscreen_path_oval_pill_and_bottom_layer() {
    let o = read_json(
        r#"[
        {"type":"pcb_board","width":10,"height":10,"center":{"x":0,"y":0},"num_layers":2},
        {"type":"pcb_silkscreen_path","layer":"bottom","stroke_width":0.2,
         "route":[{"x":0,"y":0},{"x":1,"y":0},{"x":1,"y":1}]},
        {"type":"pcb_silkscreen_oval","layer":"top","center":{"x":0,"y":0},
         "radius_x":2,"radius_y":1,"stroke_width":0.1},
        {"type":"pcb_silkscreen_pill","layer":"top","center":{"x":0,"y":0},
         "width":4,"height":2,"stroke_width":0.1},
        {"type":"pcb_silkscreen_line","layer":"top","x1":0,"y1":0,"stroke_width":0.1}
    ]"#,
    );
    let g = silk(&o);
    // A path of three points is two lines, on the bottom silkscreen.
    let Graphic::Line {
        layer, width, to, ..
    } = &g[1]
    else {
        panic!("{g:?}")
    };
    assert_eq!(o.board.layers[*layer].side, Some(Side::Bottom));
    assert!(close(*width, 0.2) && close(to.x, 1.0) && close(to.y, 1.0));
    // An oval and a pill are each four arcs and four lines (a fully rounded rectangle).
    assert_eq!(g.len(), 2 + 8 + 8);
    // The line with no end is unusable and counted.
    assert!(has_note(&o, "pcb_silkscreen_line"), "{:?}", o.notes);
}

#[test]
fn rounded_rectangle_and_polygon_pads() {
    let o = read_json(
        r#"[
        {"type":"pcb_board","width":10,"height":10,"center":{"x":0,"y":0},"num_layers":2},
        {"type":"pcb_smtpad","layer":"top","shape":"rect","x":1,"y":2,
         "width":2,"height":1,"rect_border_radius":0.25},
        {"type":"pcb_smtpad","layer":"top","shape":"rect","x":0,"y":0,"width":2,"height":1},
        {"type":"pcb_smtpad","layer":"top","shape":"polygon",
         "points":[{"x":0,"y":0},{"x":2,"y":0},{"x":1,"y":2}]},
        {"type":"pcb_smtpad","layer":"top","shape":"polygon","points":[{"x":0,"y":0}]}
    ]"#,
    );
    let c = &o.board.copper;
    assert_eq!(c.len(), 3);
    let CopperItem::Pad { shape, .. } = &c[0] else {
        panic!("{c:?}")
    };
    let PadShape::RoundedRectangle { radius_ratio } = shape else {
        panic!("{shape:?}")
    };
    // 0.25 mm on a 1 mm short side.
    assert!(close(*radius_ratio, 0.25));
    assert!(matches!(
        &c[1],
        CopperItem::Pad {
            shape: PadShape::Rectangle,
            ..
        }
    ));
    let CopperItem::PolygonPad { shapes, hole, .. } = &c[2] else {
        panic!("{c:?}")
    };
    assert_eq!(shapes.len(), 1);
    assert_eq!(corners(&shapes[0]).len(), 3);
    assert!(hole.is_none());
    assert!(has_note(&o, "pcb_smtpad"), "{:?}", o.notes);
}

#[test]
fn a_rounded_radius_is_capped_at_half_the_short_side() {
    let o = read_json(
        r#"[
        {"type":"pcb_board","width":10,"height":10,"center":{"x":0,"y":0},"num_layers":2},
        {"type":"pcb_smtpad","layer":"top","shape":"rect","x":0,"y":0,
         "width":2,"height":1,"rect_border_radius":5}]"#,
    );
    let CopperItem::Pad { shape, .. } = &o.board.copper[0] else {
        panic!()
    };
    assert_eq!(*shape, PadShape::RoundedRectangle { radius_ratio: 0.5 });
}

#[test]
fn components_are_placed_by_designator() {
    let o = board("components");
    let by_name = |n: &str| {
        o.board
            .components
            .iter()
            .find(|c| c.designator == n)
            .unwrap()
    };
    assert_eq!(o.board.components.len(), 6);
    let c1 = by_name("C1");
    assert!(close(c1.at.x, -20.0) && close(c1.rotation_deg, 90.0));
    assert_eq!(c1.footprint, "cap0805_nonpolarized");
    assert_eq!(by_name("R2").side, Side::Bottom);
    assert_eq!(by_name("R1").side, Side::Top);
    // The header's four 1 mm plated holes: pin 1 has a square pad, pins 2 to 4 round ones; each
    // pad carries its own drill, so none is cut into the outline by hand.
    let openings = o
        .board
        .outline
        .cutouts
        .iter()
        .filter(|c| {
            matches!(c.segments.first(), Some(Segment::Arc { radius, .. }) if close(*radius, 0.5))
        })
        .count();
    let drilled_pads = o
        .board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Pad { hole: Some(board_model::Hole::Round { diameter }), .. } if close(*diameter, 1.0)))
        .count();
    assert_eq!((openings, drilled_pads), (0, 4));
    assert!(
        has_note(&o, "6 component(s) have no 3D model"),
        "{:?}",
        o.notes
    );
}

#[test]
fn a_shaped_outline_keeps_its_corners() {
    let o = board("shaped-outline");
    assert_eq!(
        corners(&o.board.outline.outer),
        vec![
            (0.0, 0.0),
            (40.0, 0.0),
            (40.0, 15.0),
            (20.0, 15.0),
            (20.0, 30.0),
            (0.0, 30.0)
        ]
    );
    assert_eq!(o.board.outline.cutouts.len(), 1);
}

#[test]
fn four_layers_have_two_inner_layers() {
    let o = board("four-layer");
    let copper: Vec<&str> = o
        .board
        .layers
        .iter()
        .filter(|l| l.kind == LayerKind::Copper && l.name != "all copper layers")
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(copper, vec!["top", "inner1", "inner2", "bottom"]);
    let positions: Vec<_> = o.board.layers.iter().filter_map(|l| l.position).collect();
    assert_eq!(positions.len(), 4);
    for (position, depth) in positions.iter().zip([0.0, 0.521667, 1.043333, 1.565]) {
        assert!((position.depth - depth).abs() <= 0.001);
        assert!((position.thickness - 0.035).abs() <= 0.001);
    }
}

#[test]
fn detect_by_contents_and_name() {
    let head = br#"[{"type":"source_group","source_group_id":"g"}]"#;
    assert_eq!(CircuitJson.detect(head, Some("json")), Detection::Yes);
    assert_eq!(
        CircuitJson.detect(b"{}", Some("circuit.json")),
        Detection::MaybeByName
    );
    assert_eq!(CircuitJson.detect(b"[1,2]", Some("json")), Detection::No);
}

#[test]
fn hostile_input_is_an_error_not_a_panic() {
    assert!(CircuitJson.read(b"not json").is_err());
    assert!(CircuitJson.read(b"{}").is_err());
    assert!(CircuitJson.read(b"[]").is_err());
    let no_size = br#"[{"type":"pcb_board","thickness":1.6}]"#;
    assert!(CircuitJson.read(no_size).is_err());
    let huge = br#"[{"type":"pcb_board","center":{"x":0,"y":0},"width":1e300,"height":5}]"#;
    assert!(CircuitJson.read(huge).is_err());
    let bad_hole =
        br#"[{"type":"pcb_board","center":{"x":0,"y":0},"width":5,"height":5,"thickness":1},
        {"type":"pcb_hole","hole_shape":"circle","x":"nope","y":0,"hole_diameter":1}]"#;
    let o = CircuitJson.read(bad_hole).unwrap();
    assert!(o.board.outline.cutouts.is_empty());
    assert!(o.notes.iter().any(|n| n.message.contains("pcb_hole")));
}

#[test]
fn lengths_with_units() {
    assert_eq!(length_of(&Value::from(serde_json::json!("2mm"))), Some(2.0));
    assert!(close(
        length_of(&Value::from(serde_json::json!("100mil"))).unwrap(),
        2.54
    ));
    assert!(close(
        length_of(&Value::from(serde_json::json!("0.1in"))).unwrap(),
        2.54
    ));
    assert_eq!(length_of(&Value::from(serde_json::json!(1.5))), Some(1.5));
    assert_eq!(length_of(&Value::from(serde_json::json!("abc"))), None);
}

#[test]
fn a_rounded_rectangle_is_closed() {
    let c = rect(Point::default(), 10.0, 6.0, 30.0, 1.0);
    assert_eq!(c.segments.len(), 8);
    for (a, b) in c.segments.iter().zip(c.segments.iter().cycle().skip(1)) {
        let end = match a {
            Segment::Line { to, .. } => *to,
            Segment::Arc {
                center,
                radius,
                end_deg,
                ..
            } => Point {
                x: center.x + radius * end_deg.to_radians().cos(),
                y: center.y + radius * end_deg.to_radians().sin(),
            },
        };
        let start = match b {
            Segment::Line { from, .. } => *from,
            Segment::Arc {
                center,
                radius,
                start_deg,
                ..
            } => Point {
                x: center.x + radius * start_deg.to_radians().cos(),
                y: center.y + radius * start_deg.to_radians().sin(),
            },
        };
        assert!(close(end.x, start.x) && close(end.y, start.y));
    }
}

/// A board with the given extra elements, 10 x 10 mm.
fn with(extra: &str) -> ReadOutcome {
    let more = if extra.is_empty() {
        String::new()
    } else {
        format!(",{extra}")
    };
    read_json(&format!(
        r#"[{{"type":"pcb_board","pcb_board_id":"b","center":{{"x":0,"y":0}},"width":10,"height":10,"thickness":1.6,"num_layers":2}}{more}]"#
    ))
}

fn pads(o: &ReadOutcome) -> Vec<&CopperItem> {
    o.board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Pad { .. } | CopperItem::PolygonPad { .. }))
        .collect()
}

/// How far a slot reaches along x and along y once turned: a stadium of `width` across and
/// `length` long, turned `deg`.
fn reach(width: f64, length: f64, deg: f64) -> (f64, f64) {
    let (s, c) = deg.to_radians().sin_cos();
    (
        (length - width) * c.abs() + width,
        (length - width) * s.abs() + width,
    )
}

/// The pill hole and pad as the elements measured on tscircuit's own boards give them (the
/// audio jack's and the buck regulator's), turned by `ccw_rotation` 90.
#[test]
fn pill_plated_holes_turn_the_hole_the_pad_and_the_copper_with_ccw_rotation() {
    let o = with(
        r#"{"type":"pcb_plated_hole","pcb_plated_hole_id":"a","outer_width":1.999996,"outer_height":1.1999976,"hole_width":1.5999968,"hole_height":0.7999984,"shape":"pill","x":-7.249934,"y":0,"is_covered_with_solder_mask":false,"ccw_rotation":90},
           {"type":"pcb_plated_hole","pcb_plated_hole_id":"b","outer_width":2,"outer_height":4,"hole_width":1,"hole_height":2,"shape":"pill","x":1.635,"y":10.69,"is_covered_with_solder_mask":false,"ccw_rotation":90},
           {"type":"pcb_plated_hole","pcb_plated_hole_id":"c","outer_width":2,"outer_height":4,"hole_width":1,"hole_height":2,"shape":"pill","x":-3.0,"y":1.0,"is_covered_with_solder_mask":false}"#,
    );
    // The holes are the pads' own: nothing is cut from the outline by hand.
    assert!(o.board.outline.cutouts.is_empty());
    let p = pads(&o);
    assert_eq!(p.len(), 3);
    let mut seen = Vec::new();
    for item in p {
        let CopperItem::Pad {
            shape,
            size_x,
            size_y,
            rotation_deg,
            hole:
                Some(Hole::Slot {
                    width,
                    length,
                    rotation_deg: slot_turn,
                }),
            plated,
            ..
        } = item
        else {
            panic!("a pill is a pad with a slot: {item:?}");
        };
        assert_eq!(*shape, PadShape::Oval);
        assert!(*plated);
        let total = rotation_deg + slot_turn;
        // The slot's reach on the board, and the pad's own.
        seen.push((
            (*size_x, *size_y, *rotation_deg),
            reach(*width, *length, total),
            reach(
                size_x.min(*size_y),
                size_x.max(*size_y),
                rotation_deg + if size_x > size_y { 0.0 } else { 90.0 },
            ),
        ));
    }
    // a: 2.0 x 1.2 pad and 1.6 x 0.8 hole turned a quarter: 0.8 wide, 1.6 tall; the pad 1.2 x 2.0.
    let a = seen.first().unwrap();
    assert!(close(a.0 .0, 1.999996) && close(a.0 .1, 1.1999976) && close(a.0 .2, 90.0));
    assert!(
        close(a.1 .0, 0.7999984) && close(a.1 .1, 1.5999968),
        "{a:?}"
    );
    assert!(close(a.2 .0, 1.1999976) && close(a.2 .1, 1.999996), "{a:?}");
    // b: 2 x 4 pad and 1 x 2 hole turned a quarter: the hole is 2 wide, 1 tall; the pad 4 x 2.
    let b = seen.get(1).unwrap();
    assert!(close(b.1 .0, 2.0) && close(b.1 .1, 1.0), "{b:?}");
    assert!(close(b.2 .0, 4.0) && close(b.2 .1, 2.0), "{b:?}");
    // c: the same pill with no rotation stands upright: 1 wide, 2 tall.
    let c = seen.get(2).unwrap();
    assert!(close(c.1 .0, 1.0) && close(c.1 .1, 2.0), "{c:?}");
    assert!(close(c.2 .0, 2.0) && close(c.2 .1, 4.0), "{c:?}");
}

#[test]
fn rect_pads_with_a_round_or_pill_hole_draw_their_copper_with_their_own_turn_and_size() {
    let o = with(
        r#"{"type":"pcb_plated_hole","pcb_plated_hole_id":"r","shape":"circular_hole_with_rect_pad","hole_diameter":0.8,"rect_pad_width":1.5,"rect_pad_height":2.5,"rect_ccw_rotation":30,"x":1,"y":2,"is_covered_with_solder_mask":false},
           {"type":"pcb_plated_hole","pcb_plated_hole_id":"s","shape":"pill_hole_with_rect_pad","hole_width":2,"hole_height":1,"hole_ccw_rotation":90,"rect_pad_width":3,"rect_pad_height":3,"rect_ccw_rotation":0,"x":-1,"y":-2,"is_covered_with_solder_mask":true}"#,
    );
    assert!(o.board.outline.cutouts.is_empty());
    let p = pads(&o);
    assert_eq!(p.len(), 2);
    match p.first() {
        Some(CopperItem::Pad {
            shape: PadShape::Rectangle,
            size_x,
            size_y,
            rotation_deg,
            hole: Some(Hole::Round { diameter }),
            plated: true,
            tented,
            at,
            ..
        }) => {
            assert!(close(*size_x, 1.5) && close(*size_y, 2.5) && close(*rotation_deg, 30.0));
            assert!(close(*diameter, 0.8) && close(at.x, 1.0) && close(at.y, 2.0));
            assert_eq!(*tented, [Some(false), Some(false)]);
        }
        other => panic!("{other:?}"),
    }
    match p.get(1) {
        Some(CopperItem::Pad {
            size_x,
            size_y,
            rotation_deg,
            hole:
                Some(Hole::Slot {
                    width,
                    length,
                    rotation_deg: turn,
                }),
            tented,
            ..
        }) => {
            assert!(close(*size_x, 3.0) && close(*size_y, 3.0) && close(*rotation_deg, 0.0));
            // A 2 x 1 hole turned 90 stands upright.
            let (rx, ry) = reach(*width, *length, rotation_deg + turn);
            assert!(close(rx, 1.0) && close(ry, 2.0), "{rx} {ry}");
            // tscircuit's view opens a covered plated hole by its pad when it gives no margin.
            assert_eq!(*tented, [Some(false), Some(false)]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_drill_off_the_pad_center_keeps_the_copper_and_puts_the_pad_on_the_drill() {
    let o = with(
        r#"{"type":"pcb_plated_hole","pcb_plated_hole_id":"o","shape":"circular_hole_with_rect_pad","hole_diameter":1,"rect_pad_width":2,"rect_pad_height":2,"hole_offset_x":0.5,"hole_offset_y":-0.25,"x":1,"y":1,"is_covered_with_solder_mask":false}"#,
    );
    match pads(&o).first() {
        Some(CopperItem::PolygonPad {
            at,
            shapes,
            hole: Some(Hole::Round { diameter }),
            plated: true,
            ..
        }) => {
            assert!(close(at.x, 1.5) && close(at.y, 0.75) && close(*diameter, 1.0));
            // The copper is still the 2 x 2 square about (1, 1).
            let c = corners(shapes.first().unwrap());
            assert_eq!(c.len(), 4);
            assert!(c
                .iter()
                .all(|(x, y)| (close(*x, 0.0) || close(*x, 2.0))
                    && (close(*y, 0.0) || close(*y, 2.0))));
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn every_plated_hole_of_the_header_board_has_a_pad_with_a_hole() {
    let o = board("components");
    let plated: Vec<_> = o
        .board
        .copper
        .iter()
        .filter(|c| {
            matches!(
                c,
                CopperItem::Pad { plated: true, .. } | CopperItem::PolygonPad { plated: true, .. }
            )
        })
        .collect();
    assert_eq!(plated.len(), 4);
    assert!(plated.iter().all(|c| match c {
        CopperItem::Pad { hole, .. } | CopperItem::PolygonPad { hole, .. } => hole.is_some(),
        _ => false,
    }));
}

#[test]
fn a_component_carries_the_kind_the_source_gives() {
    let o = board("components");
    let kinds: Vec<(&str, &str)> = o
        .board
        .components
        .iter()
        .map(|p| (p.designator.as_str(), p.source_kind.as_str()))
        .collect();
    assert!(kinds.contains(&("R1", "simple_resistor")), "{kinds:?}");
    assert!(kinds.contains(&("C1", "simple_capacitor")), "{kinds:?}");
}

#[test]
fn obj_is_preferred_over_step_and_glb_is_linked() {
    let part = |n: u32, cad: &str| {
        format!(
            r#"{{"type":"source_component","source_component_id":"s{n}","name":"U{n}","ftype":"simple_chip"}},
               {{"type":"pcb_component","pcb_component_id":"p{n}","source_component_id":"s{n}","center":{{"x":{n},"y":0}},"rotation":0,"layer":"top"}},
               {{"type":"cad_component","cad_component_id":"c{n}","pcb_component_id":"p{n}","source_component_id":"s{n}","footprinter_string":"soic8",{cad}"position":{{"x":0,"y":0,"z":0}}}}"#
        )
    };
    let o = with(&[
        part(1, r#""model_step_url":"https://cdn.test/a/1.step","model_obj_url":"https://cdn.test/a/1.obj","#),
        part(2, r#""model_obj_url":"https://cdn.test/a/2.obj","#),
        part(3, r#""model_glb_url":"https://cdn.test/a/3.glb","#),
        part(4, r#""model_obj_url":"local/4.obj","#),
        part(5, ""),
    ]
    .join(","));
    let link = |d: &str| {
        o.board
            .components
            .iter()
            .find(|p| p.designator == d)
            .and_then(|p| p.models.first())
            .map(|m| match &m.source {
                board_model::ModelSource::External { file, .. } => file.clone(),
                _ => String::new(),
            })
    };
    assert_eq!(link("U1").as_deref(), Some("https://cdn.test/a/1.obj"));
    assert_eq!(link("U2").as_deref(), Some("https://cdn.test/a/2.obj"));
    assert_eq!(link("U3").as_deref(), Some("https://cdn.test/a/3.glb"));
    // A local mesh is still linked, as before.
    assert_eq!(link("U4").as_deref(), Some("local/4.obj"));
    assert_eq!(link("U5"), None);
    assert!(!has_note(&o, "link only to"));
    // U5 has no model at all, and that is the Dropped note's; the mesh-only two are not in it.
    assert!(has_note(
        &o,
        "1 component(s) have no 3D model in the Circuit JSON"
    ));
}

#[test]
fn the_look_is_tscircuits_own_unless_the_board_names_colors() {
    let o = with("");
    let a = &o.board.appearance;
    let mask = a.top_solder_mask.unwrap();
    assert_eq!(
        (mask.r, mask.g, mask.b, mask.opacity),
        (0x0f, 0x4f, 0x30, Some(1.0))
    );
    assert_eq!(a.bottom_solder_mask, a.top_solder_mask);
    let silk = a.top_silkscreen.unwrap();
    assert_eq!((silk.r, silk.g, silk.b), (255, 255, 255));
    assert_eq!(
        a.top_finish.as_ref().map(|f| f.process.as_str()),
        Some(VIEW_FINISH)
    );
    let named = read_json(
        r##"[{"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":10,"height":10,"solder_mask_color":"#112233","silkscreen_color":"yellow"}]"##,
    );
    let m = named.board.appearance.top_solder_mask.unwrap();
    // A named mask is opaque, as in tscircuit's view.
    assert_eq!((m.r, m.g, m.b, m.opacity), (0x11, 0x22, 0x33, Some(1.0)));
    // Over copper the view's default mask is a lighter green, and over a pour lighter still
    // (its copper at half opacity under the mask over copper at 0.9).
    let over = a.top_mask_over_copper.unwrap();
    assert_eq!((over.r, over.g, over.b), (0x17, 0x61, 0x3b));
    let pour = a.top_mask_over_pour.unwrap();
    assert_eq!((pour.r, pour.g, pour.b), (34, 102, 61));
    assert_eq!(a.board_edge, None);
    // A dark named mask over copper: mixed 0.32 toward white; its edge 0.24 toward black.
    let over = named.board.appearance.top_mask_over_copper.unwrap();
    assert_eq!((over.r, over.g, over.b), (93, 105, 116));
    let edge = named.board.appearance.board_edge.unwrap();
    assert_eq!((edge.r, edge.g, edge.b), (13, 26, 39));
    // The view's own names: `green` is its green, `red` its red, `yellow` its yellow.
    let s = named.board.appearance.top_silkscreen.unwrap();
    assert_eq!((s.r, s.g, s.b), (0xd1, 0xa8, 0x00));
    for (name, mask) in [("green", (0x0f, 0x4f, 0x30)), ("red", (0x8b, 0x1e, 0x1e))] {
        let o = read_json(&format!(
            r#"[{{"type":"pcb_board","pcb_board_id":"b","center":{{"x":0,"y":0}},"width":10,"height":10,"solder_mask_color":"{name}"}}]"#
        ));
        let m = o.board.appearance.top_solder_mask.unwrap();
        assert_eq!((m.r, m.g, m.b), mask, "{name}");
    }
    // A light mask gets near-black silkscreen and is mixed toward black over copper.
    let white = read_json(
        r#"[{"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":10,"height":10,"solder_mask_color":"rgb(255, 255, 255)"}]"#,
    );
    let s = white.board.appearance.top_silkscreen.unwrap();
    assert_eq!((s.r, s.g, s.b), (0x11, 0x18, 0x27));
    let over = white.board.appearance.top_mask_over_copper.unwrap();
    assert_eq!((over.r, over.g, over.b), (184, 184, 184));
}

#[test]
fn cad_models_use_the_cad_center_angle_and_origin_in_the_component_frame() {
    // A CAD model's origin at (1, 2, 0.5), rotated clockwise 90 degrees and placed at
    // (12, 23), needs translation (10, 24, -0.5). The PCB frame is (10,20).
    let o = with(
        r#"
        {"type":"source_component","source_component_id":"s","name":"U1"},
        {"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{"x":10,"y":20},"rotation":0,"layer":"top"},
        {"type":"cad_component","source_component_id":"s","pcb_component_id":"p","model_step_url":"https://example.test/model.step","position":{"x":12,"y":23},"rotation":{"z":90},"model_origin_position":{"x":1,"y":2,"z":0.5}}
    "#,
    );
    let model = &o.board.components[0].models[0];
    // Turned a quarter turn counterclockwise, the origin (1, 2) stands at (-2, 1) from the CAD
    // position, which is at (2, 3) from the part.
    assert!(close(model.rotation_deg[2], 90.0));
    assert!(close(model.offset[0], 4.0));
    assert!(close(model.offset[1], 2.0));
    assert!(close(model.offset[2], -0.5));
}

#[test]
fn a_part_with_two_cad_models_gets_both_and_another_part_of_the_source_none() {
    let o = with(
        r#"
        {"type":"source_component","source_component_id":"s","name":"U1"},
        {"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{"x":1,"y":2},"rotation":0,"layer":"top"},
        {"type":"pcb_component","pcb_component_id":"q","source_component_id":"s","center":{"x":5,"y":2},"rotation":0,"layer":"top"},
        {"type":"cad_component","source_component_id":"s","pcb_component_id":"p","model_step_url":"a.step","position":{"x":1,"y":2,"z":0.8},"rotation":{"x":0,"y":0,"z":0}},
        {"type":"cad_component","source_component_id":"s","pcb_component_id":"p","model_step_url":"b.step","position":{"x":2,"y":2,"z":0.8},"rotation":{"x":90,"y":0,"z":90}}
    "#,
    );
    let parts = &o.board.components;
    assert_eq!((parts[0].models.len(), parts[1].models.len()), (2, 0));
    let second = &parts[0].models[1];
    assert!(close(second.offset[0], 1.0));
    // Rx(90) Rz(90): the neutral turns are about X first, then Y, then Z.
    for (read, expected) in second.rotation_deg.iter().zip([0.0, -90.0, 90.0]) {
        assert!((read - expected).abs() < 1e-6, "{:?}", second.rotation_deg);
    }
}

#[test]
fn a_cad_model_of_no_placed_part_is_noted() {
    let o = with(
        r#"
        {"type":"cad_component","source_component_id":"gone","model_step_url":"a.step","position":{"x":1,"y":2,"z":0.8}},
        {"type":"cad_component","source_component_id":"gone","position":{"x":1,"y":2,"z":0.8}}
    "#,
    );
    let note = "1 3D models that belong to no placed part omitted";
    assert!(o.notes.iter().any(|n| n.message == note), "{:?}", o.notes);
}

#[test]
fn a_bottom_cad_model_keeps_its_y_flip_and_elevation() {
    let o = with(
        r#"
        {"type":"source_component","source_component_id":"s","name":"U1"},
        {"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{"x":10,"y":20},"rotation":90,"layer":"bottom"},
        {"type":"cad_component","source_component_id":"s","pcb_component_id":"p","model_step_url":"https://example.test/model.step","position":{"x":10,"y":20,"z":-1.3},"rotation":{"x":0,"y":180,"z":270}}
    "#,
    );
    let model = &o.board.components[0].models[0];
    // The viewer draws Ry(180) Rz(270), which is the component's Rz(90) Rx(180) and then half a
    // turn about Z, with the body 0.5 mm below the bottom face.
    assert!(close(model.rotation_deg[0], 0.0));
    assert!(close(model.rotation_deg[1], 0.0));
    assert!(close(model.rotation_deg[2].abs(), 180.0));
    assert!(close(model.offset[0], 0.0));
    assert!(close(model.offset[1], 0.0));
    assert!(close(model.offset[2], 0.5));
}

#[test]
fn explicit_and_routed_vias_keep_their_drills_open_in_the_surface_copper() {
    let o = with(
        r#"
        {"type":"pcb_via","x":0,"y":0,"outer_diameter":0.6,"hole_diameter":0.3},
        {"type":"pcb_trace","route":[{"route_type":"via","x":1,"y":2}]}
    "#,
    );
    let vias: Vec<_> = o
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via { tented, drill, .. } => Some((tented, drill)),
            _ => None,
        })
        .collect();
    assert_eq!(vias.len(), 2);
    for (tented, drill) in vias {
        assert_eq!(*tented, [Some(false), Some(false)]);
        assert!(close(*drill, 0.3));
    }
    assert!(has_note(
        &o,
        "2 Circuit JSON via(s) drawn with exposed drills"
    ));
}

#[test]
fn route_vias_reuse_explicit_drills_and_read_the_route_hole_dimension() {
    let o = with(
        r#"
        {"type":"pcb_trace","route":[{"route_type":"via","x":0,"y":0,"via_diameter":0.3,"via_hole_diameter":0.2},{"route_type":"via","x":1,"y":0,"via_diameter":0.4,"via_hole_diameter":0.25}]},
        {"type":"pcb_via","x":0,"y":0,"outer_diameter":0.3,"hole_diameter":0.2}
    "#,
    );
    let mut vias: Vec<_> = o
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                diameter, drill, ..
            } => Some((*diameter, *drill)),
            _ => None,
        })
        .collect();
    vias.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert_eq!(vias, [(0.3, 0.2), (0.4, 0.25)]);
    assert!(has_note(
        &o,
        "1 trace-route via reference(s) reuse an explicit pcb_via"
    ));
}

#[test]
fn obj_uses_the_mesh_viewer_rotation_and_displaced_origin() {
    let o = with(
        r#"
        {"type":"source_component","source_component_id":"s","name":"J1"},
        {"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{"x":10,"y":20},"rotation":0,"layer":"top"},
        {"type":"cad_component","source_component_id":"s","pcb_component_id":"p","model_obj_url":"https://example.test/model.obj","position":{"x":12,"y":23},"rotation":{"z":90},"model_origin_position":{"x":1,"y":2,"z":0.5}}
    "#,
    );
    let m = &o.board.components[0].models[0];
    assert!(close(m.rotation_deg[2], 90.0));
    assert!(close(m.offset[0], 4.0));
    assert!(close(m.offset[1], 2.0));
    assert!(close(m.offset[2], -0.5));
}

#[test]
fn bottom_obj_without_angles_uses_the_viewers_x_flip() {
    let o = with(
        r#"
        {"type":"source_component","source_component_id":"s","name":"J1"},
        {"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{"x":0,"y":0},"rotation":0,"layer":"bottom"},
        {"type":"cad_component","source_component_id":"s","pcb_component_id":"p","model_obj_url":"https://example.test/model.obj"}
    "#,
    );
    assert!(o.board.components[0].models[0]
        .rotation_deg
        .iter()
        .all(|v| close(*v, 0.0)));
}

/// The opening tscircuit's own view leaves in the solder mask: for each pad, its tenting and
/// expansion (top, then bottom).
fn masks(o: &ReadOutcome) -> Vec<(Option<bool>, Option<f64>)> {
    o.board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad {
                tented,
                mask_expansion,
                ..
            }
            | CopperItem::PolygonPad {
                tented,
                mask_expansion,
                ..
            } => Some((tented[0], mask_expansion[0])),
            CopperItem::Via {
                tented,
                mask_expansion,
                ..
            } => Some((tented[0], mask_expansion[0])),
            _ => None,
        })
        .collect()
}

/// The fiducials of the SparkFun Qwiic shield example: a 1 mm copper dot covered with mask, with
/// a 1 mm `soldermask_margin`. tscircuit's view shows the dot bare inside a 3 mm ring of bare
/// board; the dot alone is not the whole look.
#[test]
fn a_covered_pad_with_a_margin_opens_the_mask_by_the_pad_grown_by_it() {
    let o = with(
        r#"{"type":"pcb_smtpad","pcb_smtpad_id":"f","layer":"top","shape":"circle","x":-10.11,"y":-18.98,"radius":0.5,"soldermask_margin":1,"is_covered_with_solder_mask":true},
           {"type":"pcb_smtpad","pcb_smtpad_id":"g","layer":"bottom","shape":"circle","x":-10.11,"y":-18.98,"radius":0.5,"soldermask_margin":1,"is_covered_with_solder_mask":true},
           {"type":"pcb_smtpad","pcb_smtpad_id":"t","layer":"top","shape":"rect","x":0,"y":0,"width":1,"height":2,"is_covered_with_solder_mask":true},
           {"type":"pcb_smtpad","pcb_smtpad_id":"u","layer":"top","shape":"rect","x":0,"y":0,"width":1,"height":2,"is_covered_with_solder_mask":false,"soldermask_margin":0.5},
           {"type":"pcb_smtpad","pcb_smtpad_id":"n","layer":"top","shape":"pill","x":0,"y":0,"width":1,"height":2,"is_covered_with_solder_mask":true,"soldermask_margin":-0.1}"#,
    );
    match pads(&o).first() {
        Some(CopperItem::Pad {
            shape: PadShape::Round,
            size_x,
            size_y,
            at,
            ..
        }) => {
            // The copper stays the 1 mm dot.
            assert!(close(*size_x, 1.0) && close(*size_y, 1.0));
            assert!(close(at.x, -10.11) && close(at.y, -18.98));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        masks(&o),
        vec![
            // Opened by the dot grown 1 mm: a 3 mm opening.
            (Some(false), Some(1.0)),
            (Some(false), Some(1.0)),
            // Covered with no margin: under the mask.
            (Some(true), None),
            // Not covered: opened by the pad itself; the margin is not read.
            (Some(false), Some(0.0)),
            // A negative margin leaves the mask over the pad's rim.
            (Some(false), Some(-0.1)),
        ]
    );
    assert!(o.board.mask_openings.is_empty());
    // Uncovered pads and vias are opened by themselves, not by a fab's default margin.
    assert_eq!(o.board.solder_mask_expansion, Some(0.0));
}

#[test]
fn uneven_rect_margins_tent_the_pad_and_cut_an_opening_of_their_own() {
    let o = with(
        r#"{"type":"pcb_smtpad","pcb_smtpad_id":"r","layer":"bottom","shape":"rect","x":1,"y":2,"width":2,"height":1,"is_covered_with_solder_mask":true,"soldermask_margin":0.1,"soldermask_margin_left":0.5}"#,
    );
    assert_eq!(masks(&o), vec![(Some(true), None)]);
    let opening = o.board.mask_openings.first().unwrap();
    assert_eq!(opening.side, Side::Bottom);
    // Left 0.5, the other sides 0.1: x from 1 - 1 - 0.5 to 1 + 1 + 0.1, y from 1.4 to 2.6.
    let c = corners(&opening.contour);
    let (xs, ys): (Vec<f64>, Vec<f64>) = c.iter().copied().unzip();
    let min = |v: &[f64]| v.iter().copied().fold(f64::MAX, f64::min);
    let max = |v: &[f64]| v.iter().copied().fold(f64::MIN, f64::max);
    assert!(close(min(&xs), -0.5) && close(max(&xs), 2.1), "{c:?}");
    assert!(close(min(&ys), 1.4) && close(max(&ys), 2.6), "{c:?}");
}

#[test]
fn a_covered_plated_hole_and_hole_with_a_margin_leave_a_ring_of_bare_board() {
    let o = with(
        r#"{"type":"pcb_plated_hole","pcb_plated_hole_id":"p","shape":"circle","outer_diameter":1.6,"hole_diameter":1,"x":0,"y":0,"layers":["top","bottom"],"is_covered_with_solder_mask":true,"soldermask_margin":0.3},
           {"type":"pcb_plated_hole","pcb_plated_hole_id":"q","shape":"circle","outer_diameter":1.6,"hole_diameter":1,"x":3,"y":0,"layers":["top","bottom"],"is_covered_with_solder_mask":false,"soldermask_margin":0.3},
           {"type":"pcb_hole","pcb_hole_id":"h","hole_shape":"circle","hole_diameter":3.302,"x":2,"y":2,"is_covered_with_solder_mask":true,"soldermask_margin":0.4},
           {"type":"pcb_hole","pcb_hole_id":"k","hole_shape":"circle","hole_diameter":2,"x":-2,"y":-2,"is_covered_with_solder_mask":false,"soldermask_margin":0.4}"#,
    );
    assert_eq!(
        masks(&o),
        vec![(Some(false), Some(0.3)), (Some(false), Some(0.0))]
    );
    // The covered hole's ring, on both faces: a circle 0.4 mm wider all round.
    assert_eq!(o.board.outline.cutouts.len(), 2);
    let sides: Vec<Side> = o.board.mask_openings.iter().map(|m| m.side).collect();
    assert_eq!(sides, vec![Side::Top, Side::Bottom]);
    for m in &o.board.mask_openings {
        match m.contour.segments.first() {
            Some(Segment::Arc { center, radius, .. }) => {
                assert!(close(*radius, 3.302 / 2.0 + 0.4));
                assert!(close(center.x, 2.0) && close(center.y, 2.0));
            }
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn vias_are_open_unless_the_via_or_the_board_tents_them() {
    let o = read_json(
        r#"[{"type":"pcb_board","pcb_board_id":"b","center":{"x":0,"y":0},"width":10,"height":10,"default_via_tented_on_bottom":true},
            {"type":"pcb_via","pcb_via_id":"a","x":0,"y":0,"outer_diameter":0.6,"hole_diameter":0.3,"layers":["top","bottom"]},
            {"type":"pcb_via","pcb_via_id":"b","x":1,"y":0,"outer_diameter":0.6,"hole_diameter":0.3,"layers":["top","bottom"],"is_tented":true,"tented_on_bottom":false}]"#,
    );
    let tents: Vec<[Option<bool>; 2]> = o
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via { tented, .. } => Some(*tented),
            _ => None,
        })
        .collect();
    assert_eq!(
        tents,
        vec![[Some(false), Some(true)], [Some(true), Some(false)],]
    );
}

/// The bounds of pen strokes, the pen included: (min x, min y, max x, max y).
fn ink(lines: &[&Graphic]) -> (f64, f64, f64, f64) {
    lines.iter().fold(
        (f64::MAX, f64::MAX, f64::MIN, f64::MIN),
        |(x0, y0, x1, y1), g| match g {
            Graphic::Line {
                from, to, width, ..
            } => {
                let h = width / 2.0;
                (
                    x0.min(from.x - h).min(to.x - h),
                    y0.min(from.y - h).min(to.y - h),
                    x1.max(from.x + h).max(to.x + h),
                    y1.max(from.y + h).max(to.y + h),
                )
            }
            _ => (x0, y0, x1, y1),
        },
    )
}

#[test]
fn silkscreen_text_follows_its_alignment_turn_and_side() {
    let o = with(
        r#"{"type":"pcb_silkscreen_text","layer":"top","text":"L","font_size":1,"anchor_position":{"x":2,"y":3},"anchor_alignment":"top_left"},
           {"type":"pcb_silkscreen_text","layer":"bottom","text":"L","font_size":1,"anchor_position":{"x":0,"y":0}},
           {"type":"pcb_silkscreen_text","layer":"top","text":"L","font_size":1,"anchor_position":{"x":0,"y":0},"ccw_rotation":90},
           {"type":"pcb_silkscreen_text","layer":"top","text":"\u00e9","font_size":1,"anchor_position":{"x":0,"y":0}}"#,
    );
    // "L" is M0.10 0.27 L0.10 0.95 L0.51 0.95 (Y down): three points, two strokes.
    let g: Vec<&Graphic> = o.board.graphics.iter().collect();
    assert_eq!(g.len(), 6);
    // Top left: the ink's top-left corner is on the anchor.
    let (x0, _, _, y1) = ink(&g[0..2]);
    assert!(close(x0, 2.0) && close(y1, 3.0), "{x0} {y1}");
    // On the bottom the text is mirrored: the foot of the L points to -X.
    let Graphic::Line { from, to, .. } = g[3] else {
        panic!("not a line")
    };
    assert!(to.x < from.x, "{from:?} {to:?}");
    // Turned a quarter: the stem runs along X, the foot points up (+Y).
    let Graphic::Line { from, to, .. } = g[5] else {
        panic!("not a line")
    };
    assert!(to.y > from.y && close(to.x, from.x), "{from:?} {to:?}");
    // A character the alphabet lacks is left blank and counted.
    assert!(has_note(&o, "no glyph for"), "{:?}", o.notes);
}

/// The SparkFun DE9 example's ground pours are boundary representations: an outer ring and
/// inner rings round every pad. A bulge turns an edge into an arc.
#[test]
fn brep_pours_keep_their_holes_and_arcs_and_an_uncovered_pour_is_bare() {
    let o = with(
        r#"{"type":"pcb_copper_pour","pcb_copper_pour_id":"p","shape":"brep","layer":"top","covered_with_solder_mask":true,
            "brep_shape":{"outer_ring":{"vertices":[{"x":-4,"y":-4},{"x":4,"y":-4,"bulge":1},{"x":4,"y":4},{"x":-4,"y":4}]},
                          "inner_rings":[{"vertices":[{"x":-1,"y":-1},{"x":-1,"y":1},{"x":1,"y":1},{"x":1,"y":-1}]}]}},
           {"type":"pcb_copper_pour","pcb_copper_pour_id":"q","shape":"brep","layer":"bottom","covered_with_solder_mask":false,
            "brep_shape":{"outer_ring":{"vertices":[{"x":-2,"y":-2},{"x":2,"y":-2},{"x":2,"y":2}]}}}"#,
    );
    let regions: Vec<&CopperItem> = o
        .board
        .copper
        .iter()
        .filter(|c| matches!(c, CopperItem::Region { .. }))
        .collect();
    assert_eq!(regions.len(), 2);
    let CopperItem::Region { contour, holes, .. } = regions[0] else {
        panic!("not a region")
    };
    assert_eq!(holes.len(), 1);
    // The right edge bulges out into a half circle about (4, 0), counter-clockwise from -90.
    match contour.segments.get(1) {
        Some(Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        }) => {
            assert!(close(center.x, 4.0) && close(center.y, 0.0), "{center:?}");
            assert!(
                close(*radius, 4.0) && close(*start_deg, -90.0),
                "{radius} {start_deg}"
            );
            assert_eq!(
                contour.segments[1].sweep_deg().map(|s| close(s, 180.0)),
                Some(true)
            );
        }
        other => panic!("{other:?}"),
    }
    // The uncovered pour is opened in the bottom mask.
    assert_eq!(o.board.mask_openings.len(), 1);
    assert_eq!(o.board.mask_openings[0].side, Side::Bottom);
    assert!(
        !o.notes
            .iter()
            .any(|n| n.severity == Severity::Dropped && n.message.contains("pcb_copper_pour")),
        "{:?}",
        o.notes
    );
}

#[test]
fn new_mesh_links_keep_preference_units_and_stl_origin_frame() {
    for (field, url, expected_y) in [
        ("model_glb_url", "part.glb", -2.),
        ("model_gltf_url", "part.gltf", -2.),
        ("model_stl_url", "part.stl", 2.),
    ] {
        let o = with(&format!(
            r#"
        {{"type":"source_component","source_component_id":"s","name":"U1"}},
        {{"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{{"x":0,"y":0}},"rotation":0,"layer":"top"}},
        {{"type":"cad_component","source_component_id":"s","pcb_component_id":"p","{field}":"https://example.test/{url}","model_unit_to_mm_scale_factor":2,"model_origin_position":{{"x":1,"y":2,"z":3}}}}
        "#
        ));
        let m = &o.board.components[0].models[0];
        assert_eq!(m.scale, [2.; 3]);
        assert!(close(m.offset[1], expected_y));
        assert!(close(m.offset[0], -1.));
        assert!(close(m.offset[2], -3.));
        assert!(!has_note(&o, "which is not converted"));
    }
}

#[test]
fn wrl_uses_the_step_placement_frame_on_both_sides() {
    for side in ["top", "bottom"] {
        let fixture = format!(
            r#"
        {{"type":"source_component","source_component_id":"s","name":"U1"}},
        {{"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{{"x":2,"y":3}},"rotation":35,"layer":"{side}"}},
        {{"type":"cad_component","source_component_id":"s","pcb_component_id":"p","model_wrl_url":"https://example.test/part.wrl","position":{{"x":4,"y":5,"z":2}},"rotation":{{"x":10,"y":20,"z":30}},"model_origin_position":{{"x":1,"y":2,"z":3}},"model_unit_to_mm_scale_factor":2.54}}
        "#
        );
        let wrl = with(&fixture);
        let step = with(
            &fixture
                .replace("model_wrl_url", "model_step_url")
                .replace("part.wrl", "part.step"),
        );
        let a = &wrl.board.components[0].models[0];
        let b = &step.board.components[0].models[0];
        assert_eq!(a.offset, b.offset);
        assert_eq!(a.rotation_deg, b.rotation_deg);
        assert_eq!(a.scale, b.scale);
        assert!(
            matches!(&a.source, board_model::ModelSource::External { file, .. } if file.ends_with("part.wrl"))
        );
        assert!(!has_note(&wrl, "link only to a WRL"));
    }
}

#[test]
fn source_records_and_unretained_fields_are_counted() {
    let fixture = include_bytes!("../tests/boards/components.circuit.json");
    let elements = parse(fixture).unwrap();
    let read = CircuitJson.read(fixture).unwrap();
    {
        let kind = "schematic_component";
        let count = elements
            .iter()
            .filter(|e| text(e, "type") == Some(kind))
            .count();
        assert!(count > 0);
        let prefix = format!("{count} ");
        assert!(
            read.notes
                .iter()
                .any(|n| n.message.starts_with(&prefix) && n.message.contains(kind)),
            "{kind}: {:?}",
            read.notes
        );
    }
    assert!(!has_note(&read, "do_not_place (not retained"));
    assert!(!has_note(&read, "partially represented"));
    assert!(!has_note(&read, "source identifier field"));
    let changed = with(
        r#"{"type":"pcb_hole","hole_shape":"circle","hole_diameter":1,"x":0,"y":0,"clearance":0.2,"do_not_place":true}"#,
    );
    assert!(has_note(
        &changed,
        "1 pcb_hole field(s) clearance (not retained"
    ));
    assert!(has_note(
        &changed,
        "1 pcb_hole field(s) do_not_place (not retained"
    ));
}

#[test]
fn unknown_elements_and_unnamed_placements_are_not_silent() {
    let read = with(
        r#"{"type":"future_element"},{"type":"future_element"},{"type":"pcb_component","center":{"x":0,"y":0}}"#,
    );
    assert!(has_note(
        &read,
        "2 future_element elements (not part of the board model)"
    ));
    assert!(has_note(
        &read,
        "1 pcb_component elements without a named source component"
    ));
}

#[test]
fn feature_sweep_keeps_filled_ink_and_polygon_plated_hole() {
    let o = board("feature-sweep/feature-sweep");
    assert_eq!(o.board.thickness, Some(2.0));
    let fill = o
        .board
        .graphics
        .iter()
        .find_map(|g| match g {
            Graphic::Area { contour, .. } => Some(contour),
            _ => None,
        })
        .expect("filled silkscreen rectangle");
    assert_eq!(
        corners(fill),
        vec![(12.0, 26.0), (18.0, 26.0), (18.0, 30.0), (12.0, 30.0)]
    );
    let pad = o.board.copper.iter().find(|p| matches!(p,
        CopperItem::PolygonPad { at, plated: true, .. } if close(at.x, -39.5) && close(at.y, -12.0)
    )).expect("offset drill in polygon pad");
    match pad {
        CopperItem::PolygonPad {
            shapes,
            hole: Some(Hole::Round { diameter }),
            ..
        } => {
            assert!(close(*diameter, 1.0));
            assert_eq!(
                corners(&shapes[0]),
                vec![
                    (-42.0, -14.0),
                    (-38.0, -14.0),
                    (-38.0, -10.0),
                    (-42.0, -10.0)
                ]
            );
        }
        other => panic!("unexpected pad {other:?}"),
    }
    assert!(!has_note(&o, "filled silkscreen shapes"));
    assert!(has_note(&o, "courtyards"));
    assert!(has_note(&o, "fabrication notes"));
    assert!(o
        .board
        .copper
        .iter()
        .any(|p| matches!(p, CopperItem::Region { layer: 1, .. })));
}

#[test]
fn filled_ink_does_not_require_a_positive_outline_pen() {
    for (kind, fields) in [
        (
            "pcb_silkscreen_rect",
            serde_json::json!({"width": 6, "height": 4, "ccw_rotation": 30}),
        ),
        ("pcb_silkscreen_circle", serde_json::json!({"radius": 2})),
    ] {
        let mut e = fields;
        e["center"] = serde_json::json!({"x": 10, "y": 20});
        e["is_filled"] = true.into();
        e["stroke_width"] = 0.into();
        let g = silk_graphics(&Value::from(e.clone()), kind, 3)
            .unwrap()
            .graphics;
        assert!(matches!(&g[0], Graphic::Area { layer: 3, holes, .. } if holes.is_empty()));
        e["is_filled"] = false.into();
        assert!(silk_graphics(&Value::from(e), kind, 3).is_none());
    }
}

#[test]
fn route_only_via_keeps_exported_diameters() {
    let e = serde_json::json!({"route": [{"route_type":"via", "x":20, "y":0,
        "hole_diameter":0.7, "outer_diameter":1.3, "from_layer":"top", "to_layer":"bottom"}]});
    let e = Value::from(e);
    let vias = traces(&e, &Value::Null, &|_| Some(0)).unwrap().vias;
    assert!(matches!(&vias[0], CopperItem::Via { diameter, drill, .. }
        if close(*diameter, 1.3) && close(*drill, 0.7)));
}

#[test]
fn a_trace_that_stays_at_one_place_is_named() {
    let wire =
        |x: f64| serde_json::json!({"route_type":"wire", "x":x, "y":0, "width":0.2, "layer":"top"});
    let read = |points: Vec<serde_json::Value>| {
        let e = Value::from(serde_json::json!({ "route": points }));
        traces(&e, &Value::Null, &|_| Some(0)).unwrap()
    };
    let dot = read(vec![wire(1.0), wire(1.0)]);
    assert!(dot.tracks.is_empty());
    assert_eq!(dot.lost.len(), 1);
    // A repeated point of a longer trace loses nothing.
    let long = read(vec![wire(1.0), wire(1.0), wire(2.0)]);
    assert_eq!((long.tracks.len(), long.lost.len()), (1, 0));
}

#[test]
fn malformed_polygon_plated_holes_are_reported() {
    for outline in [serde_json::json!([]), serde_json::json!([{"x":0,"y":0}])] {
        let bytes = serde_json::to_vec(&serde_json::json!([
            {"type":"pcb_board", "width":10,"height":10},
            {"type":"pcb_plated_hole", "shape":"hole_with_polygon_pad", "x":0,"y":0,
             "hole_shape":"circle","hole_diameter":1,"pad_outline":outline}
        ]))
        .unwrap();
        let o = CircuitJson.read(&bytes).unwrap();
        assert!(o.board.copper.is_empty());
        assert!(has_note(&o, "pcb_plated_hole"));
    }
}

#[test]
fn oval_approximation_is_visible_in_notes() {
    let o = board("feature-sweep/feature-sweep");
    assert!(o.notes.iter().any(|n| n.severity == Severity::Warning
        && n.message
            .starts_with("2 oval element(s) approximated by pill contours")));
}

#[test]
fn panel_probe_reports_the_extra_board_and_panel() {
    let o = board("feature-sweep/panel");
    assert!(has_note(&o, "panel boards: 1, 2; read board 1"));
    assert_eq!(o.board.outline.cutouts.len(), 1);
    assert!(o.board.copper.is_empty());
    assert_eq!(
        o.board.outline.cutouts[0],
        circle(Point { x: -15.0, y: 0.0 }, 1.0)
    );
    assert!(has_note(&o, "pcb_panel"));
    assert_eq!(
        corners(&o.board.outline.outer),
        vec![(-25.0, -10.0), (-5.0, -10.0), (-5.0, 10.0), (-25.0, 10.0)]
    );
}

#[test]
fn panel_selection_keeps_second_board_position_and_rejects_unknown() {
    let bytes = include_bytes!("../tests/boards/feature-sweep/panel.circuit.json");
    let o = CircuitJson.read_board(bytes, Some("2")).unwrap();
    assert_eq!(
        corners(&o.board.outline.outer),
        vec![(5.0, -10.0), (25.0, -10.0), (25.0, 10.0), (5.0, 10.0)]
    );
    assert_eq!(
        o.board.outline.cutouts,
        vec![circle(Point { x: 15.0, y: 0.0 }, 1.5)]
    );
    // The probe has no pads or traces on either board.
    assert!(o.board.copper.is_empty());
    for name in ["0", "3", "missing"] {
        let error = CircuitJson
            .read_board(bytes, Some(name))
            .unwrap_err()
            .to_string();
        assert!(error.contains("choices: 1, 2"));
    }
}

#[test]
fn panel_unassigned_geometry_is_dropped_and_nested_geometry_is_selected() {
    let mut elements: Vec<serde_json::Value> = serde_json::from_slice(include_bytes!(
        "../tests/boards/feature-sweep/panel.circuit.json"
    ))
    .unwrap();
    elements.push(serde_json::json!({"type":"pcb_hole","x":0,"y":0,
        "hole_shape":"circle","hole_diameter":4}));
    elements.push(
        serde_json::json!({"type":"source_group","subcircuit_id":"child",
        "parent_subcircuit_id":"subcircuit_source_group_1"}),
    );
    elements.push(serde_json::json!({"type":"pcb_hole","x":16,"y":0,
        "hole_shape":"circle","hole_diameter":1,"subcircuit_id":"child"}));
    let bytes = serde_json::to_vec(&elements).unwrap();
    let first = CircuitJson.read(&bytes).unwrap();
    assert_eq!(first.board.outline.cutouts.len(), 1);
    assert!(has_note(&first, "1 unassigned"));
    let second = CircuitJson.read_board(&bytes, Some("2")).unwrap();
    assert_eq!(second.board.outline.cutouts.len(), 2);
}

/// One silkscreen text with the given content, as the graphics it draws.
fn silk_text_lines(content: &str) -> Vec<Graphic> {
    let json = format!(
        r#"[{{"type":"pcb_board","width":10,"height":10,"center":{{"x":0,"y":0}},"num_layers":2}},
        {{"type":"pcb_silkscreen_text","layer":"top","text":{content:?},"font_size":1,
        "anchor_position":{{"x":0,"y":0}},"anchor_alignment":"center"}}]"#
    );
    read_json(&json).board.graphics
}

#[test]
fn a_crlf_line_break_in_silkscreen_text_is_the_same_as_an_lf_one() {
    let lf = silk_text_lines("AB\nCD");
    assert!(!lf.is_empty());
    assert_eq!(silk_text_lines("AB\r\nCD"), lf);
    assert_eq!(silk_text_lines("AB\\nCD"), lf);
}

#[test]
fn unsupported_notes_preserve_counts_and_severity() {
    let input = br#"[
        {"type":"pcb_board","width":10,"height":10,"center":{"x":0,"y":0}},
        {"type":"pcb_example"},
        {"type":"pcb_example"}
    ]"#;
    let outcome = CircuitJson.read(input).unwrap();
    let note = outcome
        .notes
        .iter()
        .find(|n| n.message == "2 pcb_example elements omitted (not supported yet)")
        .expect("unsupported records must be counted in an omission note");
    assert_eq!(note.severity, Severity::Dropped);
}

#[test]
fn resistors_and_capacitors_keep_their_displayed_values() {
    let o = board("components");
    let value = |n: &str| {
        let part = o.board.components.iter().find(|c| c.designator == n);
        part.unwrap().comment.clone()
    };
    assert_eq!(value("R1"), "10k\u{3a9}");
    assert_eq!(value("C1"), "100nF");
    assert_eq!(value("R2"), "1k\u{3a9}");
    assert_eq!(value("U1"), "");
}

#[test]
fn a_hostile_value_text_is_kept_whole_or_left_out_with_a_note() {
    let read = |value: &str| {
        let value = serde_json::to_string(value).unwrap();
        read_json(&format!(
            r#"[{{"type":"pcb_board","width":10,"height":10,"center":{{"x":0,"y":0}}}},
            {{"type":"source_component","source_component_id":"s","name":"R1","ftype":"simple_resistor","display_resistance":{value}}},
            {{"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{{"x":0,"y":0}},"rotation":0,"layer":"top"}}]"#
        ))
    };
    for text in ["", "a \"b\"\r\nc"] {
        assert_eq!(read(text).board.components[0].comment, text);
    }
    let long = read(&"9".repeat(100_000));
    assert_eq!(long.board.components[0].comment, "");
    assert!(
        has_note(&long, "1 part value texts longer than 256 bytes omitted"),
        "{:?}",
        long.notes
    );
}

#[test]
fn a_manufacturer_part_number_is_a_field_of_the_part() {
    let read = |number: &str| {
        read_json(&format!(
            r#"[{{"type":"pcb_board","width":10,"height":10,"center":{{"x":0,"y":0}}}},
            {{"type":"source_component","source_component_id":"s","name":"U1","ftype":"simple_chip","manufacturer_part_number":"{number}"}},
            {{"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{{"x":0,"y":0}},"rotation":0,"layer":"top"}}]"#
        ))
    };
    let stated = read("TL072CDR");
    let fields = &stated.board.components[0].properties;
    assert_eq!(fields.len(), 1, "{fields:?}");
    assert_eq!(fields["manufacturer_part_number"], "TL072CDR");
    assert!(
        !has_note(
            &stated,
            "1 source_component field(s) manufacturer_part_number (not retained in the board model)"
        ),
        "{:?}",
        stated.notes
    );
    assert!(read("").board.components[0].properties.is_empty());
    let long = read(&"9".repeat(257));
    assert!(long.board.components[0].properties.is_empty());
    assert!(
        has_note(&long, "1 part number texts longer than 256 bytes omitted"),
        "{:?}",
        long.notes
    );
}

#[test]
fn a_display_value_is_the_value_before_a_typed_display_field() {
    let read = |ftype: &str, fields: &str| {
        let o = read_json(&format!(
            r#"[{{"type":"pcb_board","width":10,"height":10,"center":{{"x":0,"y":0}}}},
            {{"type":"source_component","source_component_id":"s","name":"X1","ftype":"{ftype}"{fields}}},
            {{"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{{"x":0,"y":0}},"rotation":0,"layer":"top"}}]"#
        ));
        o.board.components[0].comment.clone()
    };
    assert_eq!(read("simple_chip", r#","display_value":"TL072""#), "TL072");
    let both = r#","display_value":"10k 1%","display_resistance":"10k""#;
    assert_eq!(read("simple_resistor", both), "10k 1%");
    assert_eq!(read("simple_chip", r#","display_resistance":"10k""#), "");
}

#[test]
fn the_letters_of_a_bottom_left_text_lie_where_its_glyphs_say() {
    // The pen is 0.09 of the size. T and E stand on the line at 0.94897 of the unit box, and g
    // reaches 1.160601, so it lifts them.
    let near = |text: &str, up: f64| {
        let (left, found) = bottom_left_letters(text).unwrap();
        assert!((left - 0.045).abs() < 1e-9, "{left}");
        assert!((found - up).abs() < 1e-6, "{text}: {found}");
    };
    near("TE", 0.045);
    near("T g", 0.045 + 0.211631);
    for none in ["", " T", "T\nE", "T\\nE", "T\u{3a9}"] {
        assert_eq!(bottom_left_letters(none), None, "{none:?}");
    }
}

/// The outline is drawn as the rectangle of the board's size only when the file says nothing
/// else, or with a note.
#[test]
fn an_outline_that_cannot_be_read_is_named() {
    let read = |outline: &str| {
        read_json(&format!(
            r#"[{{"type":"pcb_board","width":40,"height":40,"num_layers":2{outline}}}]"#
        ))
    };
    for outline in [
        r#","outline":[{"x":-20,"y":-20},{"x":20,"y":"oops"},{"x":20,"y":20},{"x":-20,"y":20}]"#,
        r#","outline":[{"x":-20,"y":-20},{"x":20,"y":-20}]"#,
        r#","outline":"L""#,
    ] {
        let o = read(outline);
        assert_eq!(corners(&o.board.outline.outer).len(), 4);
        assert!(has_note(&o, "1 board outline(s) omitted"), "{outline}");
    }
    for outline in ["", r#","outline":null"#, r#","outline":[]"#] {
        assert!(!has_note(&read(outline), "board outline(s)"), "{outline}");
    }
}

/// Each route loses a track: at a via to a layer that the board does not have, and at a pad
/// that it passes through on such a layer or on another one than the track.
#[test]
fn tracks_lost_at_a_missing_layer_are_named() {
    let layer_of = |name: Option<&str>| ["top", "bottom"].iter().position(|l| Some(*l) == name);
    let read = |points: &str| {
        let route = format!(r#"{{"route":[{points}]}}"#);
        let e = Value::from(serde_json::from_str::<serde_json::Value>(&route).unwrap());
        traces(&e, &Value::Null, &layer_of).unwrap()
    };
    let start = r#"{"route_type":"wire","x":0,"y":0,"width":0.2,"layer":"top"}"#;
    let via = |to: &str| {
        format!(r#"{{"route_type":"via","x":5,"y":0,"from_layer":"top","to_layer":"{to}"}}"#)
    };
    let end = r#"{"route_type":"wire","x":10,"y":0,"width":0.2,"layer":"bottom"}"#;
    let pad = |from: &str, to: &str| {
        format!(
            r#"{{"route_type":"through_pad","start":{{"x":5,"y":0}},"end":{{"x":6,"y":0}},"width":0.2,"start_layer":"{from}","end_layer":"{to}"}}"#
        )
    };
    let whole = read(&format!("{start},{},{end}", via("bottom")));
    assert_eq!((whole.tracks.len(), whole.lost.len()), (2, 0));
    let cut = read(&format!("{start},{},{end}", via("inner9")));
    assert_eq!(cut.tracks.len(), 1);
    assert_eq!(cut.lost.len(), 1);
    assert!(cut.lost[0].contains("go on to no layer of the board"));
    // At its end a route loses nothing.
    assert!(read(&format!("{start},{}", via("inner9"))).lost.is_empty());

    assert!(read(&format!("{start},{},{end}", pad("top", "bottom")))
        .lost
        .is_empty());
    assert_eq!(
        read(&format!("{start},{},{end}", pad("inner9", "bottom"))).lost,
        [NO_LAYER]
    );
    assert_eq!(
        read(&format!("{start},{},{end}", pad("bottom", "bottom"))).lost,
        [NO_VIA]
    );
}

/// A route names the layers that its via joins, not the depth of the hole.
#[test]
fn a_route_via_to_an_inner_layer_is_read_as_through_with_a_note() {
    let read = |to: &str, more: &str| {
        read_json(&format!(
            r#"[{{"type":"pcb_board","width":40,"height":40,"num_layers":4}},
            {{"type":"pcb_trace","route":[
                {{"route_type":"wire","x":0,"y":0,"width":0.2,"layer":"top"}},
                {{"route_type":"via","x":5,"y":0,"from_layer":"top","to_layer":"{to}"}},
                {{"route_type":"wire","x":9,"y":0,"width":0.2,"layer":"{to}"}}]}}{more}]"#
        ))
    };
    let named = "1 trace route via(s) that join an inner layer";
    let inner = read("inner1", "");
    assert!(inner
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Via { layers: None, .. })));
    assert!(has_note(&inner, named), "{:?}", inner.notes);
    assert!(!has_note(&read("bottom", ""), "inner layer"));
    // A `pcb_via` at the same place says how deep its hole goes.
    let own = r#",{"type":"pcb_via","x":5,"y":0,"topmost_drill_layer":"top","bottommost_drill_layer":"inner1"}"#;
    let own = read("inner1", own);
    assert!(!has_note(&own, named), "{:?}", own.notes);
}

/// The definitions require a width at every route point, so ours is a guess.
#[test]
fn a_trace_without_a_width_is_drawn_with_a_note() {
    let read = |points: serde_json::Value| {
        let e = Value::from(serde_json::json!({ "route": points }));
        traces(&e, &Value::Null, &|_| Some(0)).unwrap()
    };
    let route = read(serde_json::json!([
        {"route_type":"wire", "x":0, "y":0, "layer":"top"},
        {"route_type":"wire", "x":1, "y":0, "width":"wide", "layer":"top"},
        {"route_type":"wire", "x":2, "y":0, "width":0.3, "layer":"top"},
        // The width of the last point is not used.
        {"route_type":"wire", "x":3, "y":0, "layer":"top"}
    ]));
    let widths: Vec<f64> = route
        .tracks
        .iter()
        .filter_map(|t| match t {
            CopperItem::Track { width, .. } => Some(*width),
            _ => None,
        })
        .collect();
    assert_eq!(widths, [0.15, 0.15, 0.3]);
    let named = "trace segment(s) without a width that can be read: drawn 0.15 mm wide";
    assert_eq!(route.lost, [named, named]);
}

/// A panel may hold thousands of boards: each is found by its ID, not by comparing them all.
#[test]
fn the_boards_of_a_panel_are_found_by_their_id() {
    let same = serde_json::json!({"type":"pcb_board","pcb_board_id":"b","width":10,"height":10,"num_layers":2});
    let named = |id: &str| serde_json::json!({"type":"pcb_board","pcb_board_id":id,"width":20,"height":20,"num_layers":2});
    let hole = |id: &str| serde_json::json!({"type":"pcb_hole","pcb_board_id":id,"x":0,"y":0,"hole_shape":"circle","hole_diameter":1});
    let (last, nameless) = (named("c"), serde_json::json!({"type":"pcb_board"}));
    let [a, b, c] = [&same, &nameless, &last].map(|board| Value::from(board.clone()));
    assert_eq!(
        board_ids(&[&a, &b, &a, &c]),
        BTreeMap::from([("b", 0), ("c", 3)])
    );
    let bytes = serde_json::to_vec(&[
        same.clone(),
        same.clone(),
        last.clone(),
        hole("b"),
        hole("c"),
        hole("c"),
    ])
    .unwrap();
    for (board, holes) in [("1", 1), ("2", 0), ("3", 2)] {
        let o = CircuitJson.read_board(&bytes, Some(board)).unwrap();
        assert_eq!(o.board.outline.cutouts.len(), holes, "{board}");
        // A twin of the chosen board, equal in every field, is not read with it.
        assert!(!has_note(&o, "more board(s)"), "{:?}", o.notes);
    }
}

/// A name of a million letters is stated once, and each stroke, pad, or track of the part or net
/// would keep a copy.
#[test]
fn one_long_name_is_not_copied_without_end() {
    let long = "N".repeat(1_000_000);
    let read = |name: &str, net: &str, extra: &str, design: bool| {
        let bytes = format!(
            r#"[{{"type":"pcb_board","width":10,"height":10,"num_layers":2}},
            {{"type":"source_component","source_component_id":"s","name":"{name}"}},
            {{"type":"pcb_component","pcb_component_id":"c","source_component_id":"s","center":{{"x":0,"y":0}}}},
            {{"type":"source_net","source_net_id":"n","name":"{net}"}},{extra}]"#
        );
        if design {
            CircuitJson.read_design(bytes.as_bytes(), None)
        } else {
            CircuitJson.read(bytes.as_bytes())
        }
    };
    let letters = "H".repeat(200);
    let silk = format!(
        r#"{{"type":"pcb_silkscreen_text","pcb_component_id":"c","layer":"top","anchor_position":{{"x":0,"y":0}},"text":"{letters}"}}"#
    );
    let note = silk.replace("silkscreen", "note");
    let points: Vec<String> = (0..200)
        .map(|x| format!(r#"{{"route_type":"wire","x":{x},"y":0,"width":0.2,"layer":"top"}}"#))
        .collect();
    let points = points.join(",");
    let trace = format!(r#"{{"type":"pcb_trace","source_net_id":"n","route":[{points}]}}"#);
    let path = format!(
        r#"{{"type":"pcb_courtyard_outline","pcb_component_id":"c","layer":"top","outline":[{points}]}}"#
    );
    for (what, extra, design) in [
        ("silkscreen", &silk, false),
        ("track", &trace, false),
        ("note", &note, true),
        ("courtyard", &path, true),
    ] {
        match read(&long, &long, extra, design) {
            Err(ReadError::Invalid(why)) => {
                assert!(why.contains("names are too long"), "{what}: {why}");
            }
            other => panic!("{what}: {:?}", other.map(|o| o.board.graphics.len())),
        }
        // An ordinary name is no limit, and neither is a long one of a few items.
        assert!(read("U1", "GND", extra, design).is_ok(), "{what}");
    }
    let dot = silk.replace(&letters, "I");
    assert!(read(&long, &long, &dot, false).is_ok());
}

#[test]
fn a_cad_model_goes_by_the_part_it_names_whatever_source_it_states() {
    // It names the second part of the source `s`, and another source component.
    let o = with(
        r#"
        {"type":"source_component","source_component_id":"s","name":"U1"},
        {"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{"x":1,"y":2},"rotation":0,"layer":"top"},
        {"type":"pcb_component","pcb_component_id":"q","source_component_id":"s","center":{"x":5,"y":2},"rotation":0,"layer":"top"},
        {"type":"cad_component","source_component_id":"other","pcb_component_id":"q","model_step_url":"q.step","position":{"x":5,"y":2,"z":0.8}}
    "#,
    );
    let models: Vec<usize> = o.board.components.iter().map(|p| p.models.len()).collect();
    assert_eq!(models, [0, 1]);
    assert!(!has_note(&o, "belong to no placed part"), "{:?}", o.notes);
}

#[test]
fn models_past_the_first_64_of_a_part_are_counted() {
    let cad = |link: &str| {
        format!(
            r#"{{"type":"cad_component","pcb_component_id":"p",{link}"position":{{"x":1,"y":2,"z":0.8}}}}"#
        )
    };
    let mut elements = vec![
        r#"{"type":"source_component","source_component_id":"s","name":"U1"}"#.to_string(),
        r#"{"type":"pcb_component","pcb_component_id":"p","source_component_id":"s","center":{"x":1,"y":2},"layer":"top"}"#
            .to_string(),
    ];
    // Components without a model link take none of the 64 places.
    elements.extend((0..70).map(|_| cad("")));
    elements.extend((0..66).map(|n| cad(&format!(r#""model_step_url":"{n}.step","#))));
    let o = with(&elements.join(","));
    assert_eq!(o.board.components[0].models.len(), 64);
    let note = "2 3D models past the first 64 of a part omitted";
    assert!(o.notes.iter().any(|n| n.message == note), "{:?}", o.notes);
}

// ---- Small files whose records multiply each other --------------------------------------------

/// `count` elements, each made from its number.
fn many(count: usize, element: impl Fn(usize) -> String) -> String {
    (0..count).map(element).collect::<Vec<_>>().join(",")
}

#[test]
fn many_unresolved_nets_and_errors_give_few_notes() {
    // Each error looked at all notes before it, and each pad without its net gave one.
    let pads = many(50_000, |i| {
        format!(
            r#"{{"type":"pcb_smtpad","shape":"circle","x":{i},"y":0,"radius":0.1,"layer":"top","source_net_id":"none"}},{{"type":"pcb_some_error","message":"m"}}"#
        )
    });
    let read = with(&pads);
    assert!(has_note(
        &read,
        "50000 copper item(s) whose net link could not be resolved"
    ));
    assert!(has_note(&read, "49980 more errors tscircuit reported"));
    assert!(read.notes.len() < 100, "{}", read.notes.len());
}

#[test]
fn a_trace_looks_up_its_net_once_for_all_vias_of_its_route() {
    // 60,000 ports, and 60,000 route vias that each stand for one explicit via.
    let ports = many(60_000, |_| r#""p""#.into());
    let route = many(60_000, |_| {
        r#"{"route_type":"via","x":1,"y":1,"to_layer":"bottom"}"#.into()
    });
    let read = with(&format!(
        r#"{{"type":"source_net","source_net_id":"n","name":"GND"}},
        {{"type":"source_trace","source_trace_id":"t","connected_source_port_ids":["s"],"connected_source_net_ids":["n"]}},
        {{"type":"pcb_port","pcb_port_id":"p","source_port_id":"s"}},
        {{"type":"pcb_via","x":1,"y":1,"outer_diameter":0.6,"hole_diameter":0.3}},
        {{"type":"pcb_trace","pcb_port_ids":[{ports}],"route":[{route}]}}"#
    ));
    let nets: Vec<_> = read.board.copper.iter().map(CopperItem::net).collect();
    assert_eq!(nets, [Some("GND")]);
}

#[test]
fn names_of_unknown_elements_and_fields_are_short_and_few_in_notes() {
    // One element with a long type and many fields repeated the type for each field.
    let fields = many(50_000, |i| format!(r#""min_{i}":1"#));
    let long = "x".repeat(100_000);
    let read = with(&format!(r#"{{"type":"{long}",{fields}}}"#));
    assert!(read.notes.len() < 1_100, "{}", read.notes.len());
    assert!(read.notes.iter().all(|n| n.message.len() < 3_000));
    assert!(has_note(&read, "49000 other element(s) or field(s)"));
    // Many types.
    let read = with(&many(3_000, |i| format!(r#"{{"type":"odd_{i}"}}"#)));
    assert!(read.notes.len() < 1_100, "{}", read.notes.len());
    assert!(has_note(&read, "2000 elements of other types omitted"));
}

#[test]
fn texts_past_the_limit_are_counted_and_not_drawn() {
    let words = format!("A{}", " ".repeat(79_999));
    let text = |kind: &str| {
        format!(
            r#"{{"type":"{kind}","text":"{words}","layer":"top","anchor_position":{{"x":0,"y":0}}}}"#
        )
    };
    // 80,000 bytes each: 50 fit in 4,000,000. Their few strokes stay below the stroke budget.
    let read = with(&many(60, |_| text("pcb_silkscreen_text")));
    assert!(has_note(
        &read,
        "10 silkscreen texts past the stroke budget"
    ));
    let json = format!(
        r#"[{{"type":"pcb_board","pcb_board_id":"b","center":{{"x":0,"y":0}},"width":10,"height":10,"num_layers":2}},{}]"#,
        many(60, |_| text("pcb_note_text"))
    );
    let read = CircuitJson.read_design(json.as_bytes(), None).unwrap();
    assert!(has_note(
        &read,
        "10 texts on copper or in notes past the stroke budget, omitted"
    ));
}
