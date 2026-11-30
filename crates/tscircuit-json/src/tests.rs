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
    assert_eq!(o.board.texts.len(), 1);
    let t = &o.board.texts[0];
    assert_eq!(t.content, "DUTCHMAN");
    assert!(close(t.at.x, 0.0) && close(t.at.y, 8.0) && close(t.height, 2.0));
    assert_eq!(o.board.layers[t.layer].kind, LayerKind::Silkscreen);
    // A line, a rectangle (four lines) and a circle (one whole arc).
    let lines = o
        .board
        .graphics
        .iter()
        .filter(|g| matches!(g, Graphic::Line { .. }))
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
    assert_eq!(length_of(&Value::from("2mm")), Some(2.0));
    assert!(close(length_of(&Value::from("100mil")).unwrap(), 2.54));
    assert!(close(length_of(&Value::from("0.1in")).unwrap(), 2.54));
    assert_eq!(length_of(&Value::from(1.5)), Some(1.5));
    assert_eq!(length_of(&Value::from("abc")), None);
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
            assert_eq!(*tented, [None, None]);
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
            assert_eq!(*tented, [Some(true), Some(true)]);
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
fn obj_is_preferred_over_step_and_glb_uses_the_generic_body() {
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
    assert_eq!(link("U3"), None);
    // A local mesh is still linked, as before.
    assert_eq!(link("U4").as_deref(), Some("local/4.obj"));
    assert_eq!(link("U5"), None);
    assert!(has_note(
        &o,
        "1 component(s) link only to a mesh model (GLB or WRL), which is not converted"
    ));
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
    assert_eq!((m.r, m.g, m.b), (0x11, 0x22, 0x33));
    let s = named.board.appearance.top_silkscreen.unwrap();
    assert_eq!((s.r, s.g, s.b), (255, 255, 0));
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
    assert!(close(model.rotation_deg[2], -90.0));
    assert!(close(model.offset[0], 0.0));
    assert!(close(model.offset[1], 4.0));
    assert!(close(model.offset[2], -0.5));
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
    // These local turns, after the component's Rz(90) Rx(180), give the
    // viewer frame Ry(180) Rz(-270), with the body 0.5 mm below the bottom face.
    assert!(model.rotation_deg.iter().all(|v| close(*v, 0.0)));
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
