use board_model::{CopperItem, Detection, InputFormat, LayerKind, Segment};
use ipc2581::Ipc2581;
#[test]
fn exports() {
    for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/boards")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|s| s == "xml") {
            let bytes = std::fs::read(&path).unwrap();
            assert_eq!(Ipc2581.detect(&bytes, None), Detection::Yes);
            let result = Ipc2581.read(&bytes).unwrap();
            assert!((result.board.thickness.unwrap() - 1.6).abs() < 0.001);
            let mut notes = std::collections::BTreeSet::new();
            assert!(result.notes.iter().all(|n| notes.insert(&n.message)));
        }
    }
}
#[test]
fn measured_shapes_and_stack() {
    let f = Ipc2581
        .read(include_bytes!("boards/k10-outline-shapes.xml"))
        .unwrap()
        .board;
    assert_eq!(f.outline.outer.segments.len(), 5);
    assert_eq!(f.outline.cutouts.len(), 3);
    assert!(f.outline.outer.segments.iter().any(|s|matches!(s,Segment::Arc{radius,center,..} if (*radius-4.0).abs()<0.001 && (center.x-146.0).abs()<0.001 && (center.y+104.0).abs()<0.001)));
    assert!(f.outline.cutouts.iter().any(
        |c| matches!(c.segments.first(),Some(Segment::Arc{radius,..}) if (*radius-1.5).abs()<0.001)
    ));
    let b = Ipc2581
        .read(include_bytes!("boards/k10-four-layer-stackup.xml"))
        .unwrap()
        .board;
    let stack = b.stack.unwrap();
    close(stack.body_top, 1.51);
    assert_eq!(stack.copper, [0.035; 2]);
    assert_eq!(stack.mask, [0.01; 2]);
    let copper: Vec<_> = b
        .layers
        .iter()
        .filter(|l| l.kind == LayerKind::Copper)
        .collect();
    assert_eq!(copper.len(), 4);
    let positions: Vec<_> = copper.iter().map(|l| l.position.unwrap()).collect();
    for (p, (depth, thickness)) in positions.iter().zip([
        (-0.035, 0.035),
        (0.2, 0.0175),
        (1.2925, 0.0175),
        (1.51, 0.035),
    ]) {
        close(p.depth, depth);
        close(p.thickness, thickness);
    }
    close(positions[1].depth, 0.2);
    close(
        positions[2].depth - positions[1].depth - positions[1].thickness,
        1.075,
    );
    close(
        stack.body_top - positions[2].depth - positions[2].thickness,
        0.2,
    );
    close(stack.part_plane[0], 1.595);
    close(stack.part_plane[1], -0.085);
    assert!(b.layers.iter().all(|l| !l.name.starts_with("DIELECTRIC")));
    assert!(b
        .layers
        .iter()
        .filter(|l| l.kind != LayerKind::Copper)
        .all(|l| l.position.is_none()));
}
#[test]
fn rejects_hostile_input() {
    for xml in [
        "<unrelated/>",
        "<!DOCTYPE IPC-2581><IPC-2581/>",
        "<IPC-2581 revision='C' xmlns='http://webstds.ipc.org/2581'>&evil;</IPC-2581>",
        "<IPC-2581 revision='C' xmlns='http://webstds.ipc.org/2581'><x></IPC-2581>",
    ] {
        assert!(Ipc2581.read(xml.as_bytes()).is_err());
    }
    let bytes = include_bytes!("boards/k10-empty-outline.xml");
    assert!(Ipc2581.read(&bytes[..bytes.len() - 20]).is_err());
    assert_eq!(Ipc2581.detect(b"<other/>", Some("xml")), Detection::No);
}
#[test]
fn limits_and_revision() {
    let base = String::from_utf8(include_bytes!("boards/k10-empty-outline.xml").to_vec()).unwrap();
    for value in ["NaN", "inf", "100001"] {
        assert!(Ipc2581
            .read(base.replace("150.0", value).as_bytes())
            .is_err());
    }
    for other in ["A", "D", "C1", ""] {
        let revision = base.replace("revision=\"C\"", &format!("revision=\"{other}\""));
        let error = Ipc2581.read(revision.as_bytes()).unwrap_err().to_string();
        assert!(error.contains(&format!("revision {other}")), "{error}");
        assert_eq!(Ipc2581.detect(revision.as_bytes(), None), Detection::No);
    }
    let deep = base.replace("<Profile>", &format!("<Profile>{}", "<a>".repeat(64)));
    assert!(Ipc2581.read(deep.as_bytes()).is_err());
    let attributes = (0..65).map(|i| format!(" a{i}='v'")).collect::<String>();
    assert!(Ipc2581
        .read(
            base.replace("<Datum ", &format!("<Datum {attributes} "))
                .as_bytes()
        )
        .is_err());
    assert!(Ipc2581
        .read(
            base.replace(
                "<Profile>",
                &format!("<Profile><!--{}-->", "x".repeat(1_048_577))
            )
            .as_bytes()
        )
        .is_err());
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 0.001, "{a} != {b}");
}
#[test]
fn rectangle_and_defaults() {
    let base = include_str!("boards/k10-empty-outline.xml");
    let b = Ipc2581.read(base.as_bytes()).unwrap().board;
    assert_eq!(
        b.layers
            .iter()
            .filter(|l| l.kind == LayerKind::Copper)
            .count(),
        2
    );
    close(b.thickness.unwrap(), 1.6);
    for (x, y) in [(100., -100.), (150., -100.), (150., -130.), (100., -130.)] {
        assert!(b.outline.outer.segments.iter().any(|s| matches!(s,Segment::Line{from,..} if (from.x-x).abs()<0.001 && (from.y-y).abs()<0.001)));
    }
    let mismatch = base.replace("overallThickness=\"1.60\"", "overallThickness=\"2.0\"");
    let r = Ipc2581.read(mismatch.as_bytes()).unwrap();
    close(r.board.thickness.unwrap(), 1.6);
    assert!(r
        .notes
        .iter()
        .any(|n| n.severity == board_model::Severity::Warning));
    let start = base.find("<Stackup ").unwrap();
    let end = base.find("</Stackup>").unwrap() + "</Stackup>".len();
    let missing = format!("{}{}", &base[..start], &base[end..]);
    assert!(Ipc2581
        .read(missing.as_bytes())
        .unwrap()
        .notes
        .iter()
        .any(|n| n.severity == board_model::Severity::Info));
}
#[test]
fn references_units_and_entities() {
    let base = include_str!("boards/k10-empty-outline.xml");
    for xml in [
        base.replace("MILLIMETER", "MICRON"),
        base.replace("http://webstds.ipc.org/2581\"", "urn:wrong\""),
        base.replace("layerOrGroupRef=\"F.Cu\"", "layerOrGroupRef=\"absent\""),
        base.replace("<Profile>", "<?instruction x?><Profile>"),
        base.replace(
            "<CadData>",
            "<CadData><Layer name='F.Cu' layerFunction='CONDUCTOR'/>",
        ),
        base.replace("thickness=\"0.0350\"", "thickness=\"-1\""),
        base.replace(
            "<IPC-2581 ",
            "<!DOCTYPE x [<!ENTITY e SYSTEM 'file:///never'>]><IPC-2581 ",
        ),
    ] {
        assert!(Ipc2581.read(xml.as_bytes()).is_err());
    }
}

#[test]
fn measured_cutouts_and_area() {
    let b = Ipc2581
        .read(include_bytes!("boards/k10-outline-shapes.xml"))
        .unwrap()
        .board;
    let mut area = 0.0;
    let mut lines = 0;
    for s in &b.outline.outer.segments {
        match *s {
            Segment::Line { from, to } => {
                lines += 1;
                area += (from.x * to.y - to.x * from.y) / 2.0;
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => {
                close(center.x, 146.);
                close(center.y, -104.);
                close(radius, 4.);
                close(start_deg, 0.);
                close(end_deg, 90.);
                assert!(!clockwise);
                let (a, z) = (start_deg.to_radians(), end_deg.to_radians());
                area += (center.x * radius * (z.sin() - a.sin())
                    + center.y * radius * (a.cos() - z.cos())
                    + radius * radius * s.sweep_deg().unwrap().to_radians())
                    / 2.0;
            }
        }
    }
    assert_eq!(lines, 4);
    close(area, 1496.566);
    for vertices in [
        vec![(120., -110.), (128., -110.), (128., -114.), (120., -114.)],
        vec![(135., -120.), (142., -120.), (138.5, -126.)],
    ] {
        assert!(b.outline.cutouts.iter().any(|c| c.segments.len()==vertices.len() && vertices.iter().all(|(x,y)| c.segments.iter().any(|s| matches!(s,Segment::Line{from,..} if (from.x-x).abs()<0.001 && (from.y-y).abs()<0.001)))));
    }
    assert!(b.outline.cutouts.iter().any(|c| matches!(c.segments.as_slice(),[Segment::Arc{center,radius,start_deg,end_deg,clockwise}] if (center.x-110.).abs()<0.001 && (center.y+115.).abs()<0.001 && (*radius-1.5).abs()<0.001 && start_deg==end_deg && *clockwise)));
}
#[test]
fn count_limits() {
    let base = include_str!("boards/k10-empty-outline.xml");
    for (anchor, extra) in [
        ("<Profile>", "<Cutout/>".repeat(4097)),
        (
            "<Profile>",
            format!(
                "<Polygon>{}</Polygon>",
                "<PolyBegin x='0' y='0'/>".repeat(400001)
            ),
        ),
        (
            "<CadData>",
            (0..100001)
                .map(|i| format!("<Layer name='test{i}' layerFunction='DOCUMENT'/>"))
                .collect(),
        ),
        ("<Profile>", "<!--event-->".repeat(4000001)),
    ] {
        assert!(Ipc2581
            .read(base.replace(anchor, &format!("{anchor}{extra}")).as_bytes())
            .is_err());
    }
}

#[test]
fn exact_cutout_chains() {
    let base = include_str!("boards/k10-outline-shapes.xml");
    let mut lines = String::new();
    for vertices in [
        vec![
            (120., -110.),
            (128., -110.),
            (128., -114.),
            (120., -114.),
            (120., -110.),
        ],
        vec![(135., -120.), (142., -120.), (138.5, -126.), (135., -120.)],
    ] {
        for pair in vertices.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            lines.push_str(&format!(
                "<Line startX='{}' startY='{}' endX='{}' endY='{}'/>",
                a.0, a.1, b.0, b.1
            ));
        }
    }
    let xml = base.replace(
        "<LayerFeature layerRef=\"Edge.Cuts\">",
        &format!("<LayerFeature layerRef=\"Edge.Cuts\">{lines}"),
    );
    assert_ne!(xml, base);
    let board = Ipc2581.read(xml.as_bytes()).unwrap().board;
    assert_eq!(board.outline.outer.segments.len(), 5);
    assert_eq!(board.outline.cutouts.len(), 3);
    assert!(board.outline.cutouts.iter().any(|c| c.segments.len() == 3));
    assert!(board.outline.cutouts.iter().any(|c| c.segments.len() == 4));
}

#[test]
fn too_many_exact_edges_are_refused_quickly() {
    let base = String::from_utf8(include_bytes!("boards/k10-outline-shapes.xml").to_vec()).unwrap();
    let lines: String = (0..20_001)
        .map(|i| {
            format!(
                "<Line startX=\"{i}\" startY=\"0\" endX=\"{}\" endY=\"0\"/>",
                i + 1
            )
        })
        .collect();
    // The first line of the Edge.Cuts outline, so the added lines are exact outline edges.
    let anchor = "<Line startX=\"100.0\" startY=\"-100.0\" endX=\"146.0\" endY=\"-100.0\">";
    let edited = base.replacen(anchor, &format!("{lines}{anchor}"), 1);
    assert_ne!(edited, base);
    let start = std::time::Instant::now();
    assert!(Ipc2581.read(edited.as_bytes()).is_err());
    assert!(start.elapsed() < std::time::Duration::from_secs(10));
}

#[test]
fn copper_and_drilled_via() {
    use board_model::CopperItem;
    let b = Ipc2581
        .read(include_bytes!("boards/k10-one-track-arc-via.xml"))
        .unwrap()
        .board;
    assert_eq!(b.copper.len(), 4);
    assert!(b.copper.iter().any(|c| matches!(c, CopperItem::Via { at, diameter, drill, .. }
        if (at.x-140.0).abs()<0.001 && (at.y+120.0).abs()<0.001 && (*diameter-0.8).abs()<0.001 && (*drill-0.4).abs()<0.001)));
    assert!(b
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::TrackArc { radius, width, .. }
        if (*radius-5.0).abs()<0.001 && (*width-0.3).abs()<0.001)));
}

#[test]
fn invalid_pad_sizes_and_references() {
    let source = std::str::from_utf8(include_bytes!("boards/k10-one-resistor.xml")).unwrap();
    for size in ["0", "-1", "10001"] {
        // The shape of the pads and openings is left out; the board is still read.
        let changed = source.replace("width=\"0.90\"", &format!("width=\"{size}\""));
        let out = Ipc2581.read(changed.as_bytes()).unwrap();
        assert_eq!(out.board.components.len(), 1);
        assert!(says(
            &out,
            "dictionary shapes with a size that cannot be used"
        ));
        assert!(says(
            &out,
            "unsupported pad shape (RECT_1) (copper is missing, which can open a net)"
        ));
    }
    let changed = source.replace(
        "padstackDefRef=\"PADSTACK_1\"",
        "padstackDefRef=\"missing\"",
    );
    assert!(Ipc2581.read(changed.as_bytes()).is_err());
}

#[test]
fn via_spans_and_pad_sides() {
    use board_model::CopperItem;
    let b = Ipc2581
        .read(include_bytes!("boards/k10-via-tenting-spans.xml"))
        .unwrap()
        .board;
    assert_eq!(
        b.copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Via { .. }))
            .count(),
        7
    );
    for (x, first, last) in [(130.0, "F.Cu", "In1.Cu"), (135.0, "In1.Cu", "In2.Cu")] {
        assert!(b.copper.iter().any(|c| match c {
            CopperItem::Via {
                at,
                layers: Some((a, z)),
                ..
            } if (at.x - x).abs() < 0.001 =>
                b.layers[*a].name == first && b.layers[*z].name == last,
            _ => false,
        }));
    }
    for (bytes, side, count) in [
        (
            include_bytes!("boards/k10-one-resistor.xml").as_slice(),
            board_model::Side::Top,
            2,
        ),
        (
            include_bytes!("boards/k10-one-bottom-resistor.xml").as_slice(),
            board_model::Side::Bottom,
            2,
        ),
    ] {
        let b = Ipc2581.read(bytes).unwrap().board;
        assert_eq!(
            b.copper
                .iter()
                .filter(
                    |c| matches!(c,CopperItem::Pad{layer,..} if b.layers[*layer].side==Some(side))
                )
                .count(),
            count
        );
    }
}

#[test]
fn validates_references_outside_copper_and_forward_graphs() {
    let base = include_str!("boards/k10-empty-outline.xml");
    for (extra, missing) in [
        ("<Pad padstackDefRef='missing-stack'/>", "missing-stack"),
        ("<LayerFeature layerRef='missing-layer'/>", "missing-layer"),
        (
            "<StandardPrimitiveRef id='missing-shape'/>",
            "missing-shape",
        ),
        ("<UserPrimitiveRef id='missing-user'/>", "missing-user"),
    ] {
        let xml = base.replace("<CadData>", &format!("<CadData>{extra}"));
        assert!(Ipc2581
            .read(xml.as_bytes())
            .unwrap_err()
            .to_string()
            .contains(missing));
    }
    for extra in [
        "<DictionaryStandard units='MILLIMETER'><EntryStandard id='a'><StandardPrimitiveRef id='a'/></EntryStandard></DictionaryStandard>",
        "<DictionaryUser units='MILLIMETER'><EntryUser id='a'><UserPrimitiveRef id='b'/></EntryUser><EntryUser id='b'><UserPrimitiveRef id='a'/></EntryUser></DictionaryUser>",
        "<DictionaryStandard units='MILLIMETER'><EntryStandard id='a'/><EntryStandard id='a'/></DictionaryStandard>",
    ] {
        let xml = base.replace("<CadData>", &format!("<CadData>{extra}"));
        assert!(Ipc2581.read(xml.as_bytes()).is_err());
    }
    let extra = "<DictionaryStandard units='MILLIMETER'><EntryStandard id='forward'><StandardPrimitiveRef id='later'/></EntryStandard><EntryStandard id='later'><Circle diameter='1'/></EntryStandard></DictionaryStandard>";
    assert!(Ipc2581
        .read(
            base.replace("<CadData>", &format!("<CadData>{extra}"))
                .as_bytes()
        )
        .is_ok());
}

#[test]
fn measured_copper_coordinates() {
    use board_model::CopperItem;
    let board = Ipc2581
        .read(include_bytes!("boards/k10-one-track-arc-via.xml"))
        .unwrap()
        .board;
    for (name, a, b, width) in [
        ("F.Cu", (110., -110.), (120., -110.), 0.5),
        ("B.Cu", (110., -120.), (130., -120.), 0.4),
    ] {
        assert!(board.copper.iter().any(|c| match c {
            CopperItem::Track {
                layer,
                from,
                to,
                width: w,
                ..
            } =>
                board.layers[*layer].name == name
                    && (from.x - a.0).abs() < 0.001
                    && (from.y - a.1).abs() < 0.001
                    && (to.x - b.0).abs() < 0.001
                    && (to.y - b.1).abs() < 0.001
                    && (*w - width).abs() < 0.001,
            _ => false,
        }));
    }
    assert!(board.copper.iter().any(|c| match c {
        CopperItem::TrackArc {
            layer,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } => {
            assert_eq!(board.layers[*layer].name, "F.Cu");
            close(center.x, 130.);
            close(center.y, -115.);
            close(*radius, 5.);
            close(*start_deg, 0.);
            close(*end_deg, 90.);
            close(*width, 0.3);
            true
        }
        _ => false,
    }));
    assert!(board.copper.iter().any(|c| matches!(c, CopperItem::Via {layers: Some((a,b)), tented, ..} if board.layers[*a].name=="F.Cu" && board.layers[*b].name=="B.Cu" && tented.iter().all(Option::is_some))));
}

#[test]
fn every_measured_via_is_emitted_once() {
    use board_model::CopperItem;
    let board = Ipc2581
        .read(include_bytes!("boards/k10-via-tenting-spans.xml"))
        .unwrap()
        .board;
    assert_eq!(board.copper.len(), 7);
    for n in 1..=7 {
        let x = 100. + f64::from(n) * 5.;
        let vias: Vec<_> = board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Via {at,..} if (at.x-x).abs()<0.001))
            .collect();
        assert_eq!(vias.len(), 1);
        if let CopperItem::Via {
            at,
            diameter,
            drill,
            layers,
            tented,
            ..
        } = vias[0]
        {
            close(at.y, -115.);
            close(*diameter, 0.8);
            close(*drill, 0.4);
            assert_eq!(
                *tented,
                [Some(!matches!(n, 3 | 5)), Some(!matches!(n, 3 | 4))]
            );
            let (a, b) = layers.unwrap();
            let expected = match n {
                6 => ("F.Cu", "In1.Cu"),
                7 => ("In1.Cu", "In2.Cu"),
                _ => ("F.Cu", "B.Cu"),
            };
            assert_eq!(
                (board.layers[a].name.as_str(), board.layers[b].name.as_str()),
                expected
            );
        }
    }
}

#[test]
fn measured_smd_pads_and_placement_counts() {
    use board_model::{CopperItem, PadShape};
    for (bytes, side, positions, rotation) in [
        (
            include_bytes!("boards/k10-one-resistor.xml").as_slice(),
            board_model::Side::Top,
            [(124.2, -115.), (125.8, -115.)],
            0.,
        ),
        (
            include_bytes!("boards/k10-one-bottom-resistor.xml").as_slice(),
            board_model::Side::Bottom,
            [(125., -115.8), (125., -114.2)],
            90.,
        ),
    ] {
        let b = Ipc2581.read(bytes).unwrap().board;
        assert_eq!(b.copper.len(), 2);
        for (x, y) in positions {
            let pad = b.copper.iter().find(|c| matches!(c,CopperItem::Pad{at,..} if (at.x-x).abs()<0.001 && (at.y-y).abs()<0.001)).unwrap();
            if let CopperItem::Pad {
                layer,
                shape,
                size_x,
                size_y,
                rotation_deg,
                hole,
                ..
            } = pad
            {
                assert_eq!(b.layers[*layer].side, Some(side));
                assert_eq!(*shape, PadShape::Rectangle);
                close(*size_x, 0.9);
                close(*size_y, 0.95);
                close(*rotation_deg, rotation);
                assert!(hole.is_none());
            }
        }
    }
    let b = Ipc2581
        .read(include_bytes!("boards/k10-model-placements.xml"))
        .unwrap()
        .board;
    assert_eq!(b.copper.len(), 8);
    for side in [board_model::Side::Top, board_model::Side::Bottom] {
        assert_eq!(
            b.copper
                .iter()
                .filter(
                    |c| matches!(c,CopperItem::Pad{layer,..} if b.layers[*layer].side==Some(side))
                )
                .count(),
            4
        );
    }
}

#[test]
fn through_pads_and_saved_fill() {
    use board_model::{CopperItem, Hole, PadShape};
    let b = Ipc2581
        .read(include_bytes!("boards/k10-one-thru-hole-pads.xml"))
        .unwrap()
        .board;
    assert_eq!(b.copper.len(), 5);
    for layer in b
        .layers
        .iter()
        .enumerate()
        .filter(|(_, l)| l.kind == LayerKind::Copper)
        .map(|(i, _)| i)
    {
        for (x, shape, sx, sy, drill) in [
            (120., PadShape::Round, 1.8, 1.8, 1.),
            (125., PadShape::Oval, 2., 1.4, 0.8),
        ] {
            let pads: Vec<_> = b.copper.iter().filter(|c| matches!(c, CopperItem::Pad {layer: l, at, ..} if *l == layer && (at.x-x).abs()<0.001)).collect();
            assert_eq!(pads.len(), 1);
            if let CopperItem::Pad {
                at,
                shape: s,
                size_x,
                size_y,
                hole: Some(Hole::Round { diameter }),
                plated,
                ..
            } = pads[0]
            {
                close(at.y, -115.);
                assert_eq!(*s, shape);
                close(*size_x, sx);
                close(*size_y, sy);
                close(*diameter, drill);
                assert!(*plated);
            } else {
                panic!("missing drilled pad");
            }
        }
    }
    assert_eq!(b.copper.iter().filter(|c| matches!(c, CopperItem::Pad {at, size_x, size_y, hole: Some(Hole::Round {diameter}), plated: false, ..} if (at.x-130.).abs()<0.001 && (at.y+115.).abs()<0.001 && (*size_x-2.).abs()<0.001 && (*size_y-2.).abs()<0.001 && (*diameter-2.).abs()<0.001)).count(), 1);
    let b = Ipc2581
        .read(include_bytes!("boards/k10-one-zone.xml"))
        .unwrap()
        .board;
    assert_eq!(b.copper.len(), 2);
    let contour = b
        .copper
        .iter()
        .find_map(|c| {
            if let CopperItem::Region {
                layer,
                contour,
                holes,
                ..
            } = c
            {
                assert_eq!(b.layers[*layer].name, "F.Cu");
                // The via's clearance ring is a hole of the pour.
                Some(
                    contour
                        .segments
                        .iter()
                        .chain(holes.iter().flat_map(|h| &h.segments)),
                )
            } else {
                None
            }
        })
        .unwrap();
    let mut clearance = 0;
    for s in contour {
        if let Segment::Line { from, .. } = s {
            assert!((105.0..=145.0).contains(&from.x));
            assert!((-125.0..=-105.0).contains(&from.y));
            let radius = (from.x - 125.).hypot(from.y + 115.);
            if radius < 1. {
                assert!((radius - 0.9).abs() < 0.005);
                clearance += 1;
            }
        }
    }
    assert!(clearance > 20);
    assert!(b.copper.iter().any(|c| matches!(c, CopperItem::Via {at, diameter, drill, ..} if (at.x-125.).abs()<0.001 && (at.y+115.).abs()<0.001 && (*diameter-0.8).abs()<0.001 && (*drill-0.4).abs()<0.001)));
}

#[test]
fn honest_copper_notes() {
    for bytes in [
        include_bytes!("boards/k10-one-track-arc-via.xml").as_slice(),
        include_bytes!("boards/k10-via-tenting-spans.xml").as_slice(),
        include_bytes!("boards/k10-one-resistor.xml").as_slice(),
        include_bytes!("boards/k10-one-bottom-resistor.xml").as_slice(),
        include_bytes!("boards/k10-model-placements.xml").as_slice(),
        include_bytes!("boards/k10-one-thru-hole-pads.xml").as_slice(),
        include_bytes!("boards/k10-one-zone.xml").as_slice(),
    ] {
        let out = Ipc2581.read(bytes).unwrap();
        for n in out.notes {
            assert!(!n.message.contains("copper features"), "{}", n.message);
            assert!(!n.message.contains("pads and padstacks"), "{}", n.message);
            assert!(!n.message.contains("drills and holes"), "{}", n.message);
        }
    }
}

#[test]
fn polygon_primitive_pad() {
    use board_model::CopperItem;
    let base = include_str!("boards/k10-one-resistor.xml");
    let xml = base.replace("<RectCenter width=\"0.90\" height=\"0.950\"/>", "<Contour><Polygon><PolyBegin x='0' y='0'/><PolyStepSegment x='1' y='0'/><PolyStepSegment x='0' y='1'/><PolyStepSegment x='0' y='0'/></Polygon></Contour>");
    assert_ne!(xml, base);
    let b = Ipc2581.read(xml.as_bytes()).unwrap().board;
    assert_eq!(
        b.copper
            .iter()
            .filter(
                |c| matches!(c, CopperItem::PolygonPad {shapes, ..} if shapes[0].segments.len()==3)
            )
            .count(),
        2
    );
}

#[test]
fn every_export_copper_counts_by_layer() {
    use board_model::CopperItem;
    for (file, expected) in [
        ("k10-empty-outline.xml", vec![0, 0]),
        ("k10-four-layer-stackup.xml", vec![0, 0, 0, 0]),
        ("k10-model-placements.xml", vec![4, 4]),
        ("k10-one-bottom-resistor.xml", vec![0, 2]),
        ("k10-one-resistor.xml", vec![2, 0]),
        ("k10-one-thru-hole-pads.xml", vec![3, 2]),
        ("k10-one-track-arc-via.xml", vec![3, 2]),
        ("k10-one-zone.xml", vec![2, 1]),
        ("k10-outline-shapes.xml", vec![0, 0]),
        ("k10-silkscreen.xml", vec![0, 0]),
        ("k10-via-tenting-spans.xml", vec![6, 7, 6, 5]),
    ] {
        let bytes = std::fs::read(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/boards")
                .join(file),
        )
        .unwrap();
        let b = Ipc2581.read(&bytes).unwrap().board;
        let counts: Vec<_> = b
            .layers
            .iter()
            .enumerate()
            .filter(|(_, l)| l.kind == LayerKind::Copper)
            .map(|(i, _)| {
                b.copper
                    .iter()
                    .filter(|c| match c {
                        CopperItem::Track { layer, .. }
                        | CopperItem::TrackArc { layer, .. }
                        | CopperItem::Pad { layer, .. }
                        | CopperItem::PolygonPad { layer, .. }
                        | CopperItem::Region { layer, .. } => *layer == i,
                        CopperItem::Via {
                            layers: Some((a, z)),
                            ..
                        } => (*a..=*z).contains(&i),
                        CopperItem::Via { layers: None, .. } => true,
                    })
                    .count()
            })
            .collect();
        assert_eq!(counts, expected, "{file}");
    }
}

#[test]
fn unsupported_shape_is_counted() {
    let base = include_str!("boards/k10-one-resistor.xml");
    let xml = base.replace(
        "<RectCenter width=\"0.90\" height=\"0.950\"/>",
        "<UnmeasuredPad/>",
    );
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    assert!(out.notes.iter().any(|n| n.message
        == "2 unsupported pad shape (RECT_1) (copper is missing, which can open a net) omitted"));
    assert!(out
        .notes
        .iter()
        .any(|n| n.message == "2 unsupported mask opening shape (RECT_1) omitted"));
}

#[test]
fn mask_and_paste_pads_count_with_their_layer() {
    // F4 draws 4 pads on solder mask and 4 on its coating layer; F5 draws 2 each on mask and paste.
    let f4 = Ipc2581
        .read(include_bytes!("boards/k10-via-tenting-spans.xml"))
        .unwrap();
    assert!(
        f4.notes
            .iter()
            .any(|n| n.message.starts_with("4 pads that cover or tent a via")),
        "{:?}",
        f4.notes
    );
    let f5 = Ipc2581
        .read(include_bytes!("boards/k10-one-resistor.xml"))
        .unwrap();
    // Paste pads are read as filled areas now, so they are no longer counted as unread.
    assert!(
        !f5.notes
            .iter()
            .any(|n| n.message.starts_with("2 paste features")),
        "{:?}",
        f5.notes
    );
    let paste = f5
        .board
        .graphics
        .iter()
        .filter(|g| {
            matches!(g, board_model::Graphic::Area { layer, .. }
                if f5.board.layers[*layer].kind == board_model::LayerKind::Paste)
        })
        .count();
    assert_eq!(paste, 2);
}

#[test]
fn measured_placements_and_bom() {
    use board_model::{CopperItem, Side};
    for (bytes, count) in [
        (include_bytes!("boards/k10-one-resistor.xml").as_slice(), 1),
        (
            include_bytes!("boards/k10-one-bottom-resistor.xml").as_slice(),
            1,
        ),
        (
            include_bytes!("boards/k10-model-placements.xml").as_slice(),
            4,
        ),
    ] {
        let b = Ipc2581.read(bytes).unwrap().board;
        assert_eq!(b.components.len(), count);
        for c in &b.components {
            assert!(c.models.is_empty());
            let (x, y, rotation, side, footprint) = match c.designator.as_str() {
                "U1" => (112.0, -115.0, 90.0, Side::Bottom, "Part_1"),
                "U2" => (125.0, -115.0, -90.0, Side::Bottom, "Part_1"),
                "U3" => (138.0, -115.0, 0.0, Side::Top, "Part_1"),
                "U4" => (138.0, -125.0, 90.0, Side::Top, "Part_1"),
                "R1" if bytes == include_bytes!("boards/k10-one-bottom-resistor.xml") => {
                    (125.0, -115.0, 90.0, Side::Bottom, "R_0603_1")
                }
                "R1" => (125.0, -115.0, 0.0, Side::Top, "R_0603_1"),
                other => panic!("unexpected designator {other}"),
            };
            close(c.at.x, x);
            close(c.at.y, y);
            close(c.rotation_deg, rotation);
            assert_eq!(c.side, side);
            assert_eq!(c.footprint, footprint);
            let pins = if count == 4 {
                [(-2.0, -0.5), (1.0, 1.5)]
            } else {
                [(-0.8, 0.0), (0.8, 0.0)]
            };
            if count == 1 {
                assert_eq!(c.comment, "10k");
            }
            let pads: Vec<_> = b
                .copper
                .iter()
                .filter_map(|p| match p {
                    CopperItem::Pad {
                        at,
                        owner: Some(owner),
                        ..
                    } if owner == &c.designator => Some(at),
                    _ => None,
                })
                .collect();
            assert_eq!(pads.len(), 2);
            for (x, mut y) in pins {
                if c.side == Side::Bottom {
                    y = -y;
                }
                let r = c.rotation_deg.to_radians();
                let x1 = c.at.x + x * r.cos() - y * r.sin();
                let y1 = c.at.y + x * r.sin() + y * r.cos();
                assert!(pads.iter().any(|p| (p.x - x1).hypot(p.y - y1) < 0.001));
            }
        }
    }
}

#[test]
fn placement_join_errors_and_losses() {
    let source = include_str!("boards/k10-one-resistor.xml");
    let doubled = source.replace("</Component>", "</Component><Component refDes=\"R1\"/>");
    assert!(Ipc2581.read(doubled.as_bytes()).is_err());
    // A part that cannot be placed is left out; its pads keep their copper.
    let whole = Ipc2581.read(source.as_bytes()).unwrap().board.copper.len();
    let place = "<Location x=\"125.0\" y=\"-115.0\"/>";
    for (xml, note) in [
        (
            source.replace("packageRef=\"R_0603_1\"", "packageRef=\"missing\""),
            "1 components whose packageRef is missing or unknown omitted",
        ),
        (
            source.replace(place, &format!("<Xform mirror=\"true\"/>{place}")),
            "1 components with an unsupported Xform mirror, rotation, or other setting omitted",
        ),
        (
            // The first place only, the part's: the outline layer has the same one.
            source.replacen(place, "<Location x=\"?\" y=\"-115.0\"/>", 1),
            "1 components without a readable Location omitted",
        ),
    ] {
        assert_ne!(xml, source);
        let out = Ipc2581.read(xml.as_bytes()).unwrap();
        assert!(out.board.components.is_empty());
        assert_eq!(out.board.copper.len(), whole);
        assert!(says(&out, note), "{:?}", out.notes);
        assert!(says(&out, "pad links to a component that is not read"));
    }
    // A BOM that disagrees with itself is counted; the board is still read.
    for (xml, note) in [
        (
            source.replace("quantity=\"1\"", "quantity=\"2\""),
            "1 BOM items whose quantity differs from their RefDes count",
        ),
        (
            source.replace("populate=\"true\"", "populate=\"maybe\""),
            "1 BOM RefDes without a readable populate value (read as fitted)",
        ),
    ] {
        assert_ne!(xml, source);
        let out = Ipc2581.read(xml.as_bytes()).unwrap();
        assert_eq!(out.board.components.len(), 1);
        assert!(
            out.notes.iter().any(|n| n.message == note),
            "{:?}",
            out.notes
        );
    }
    let xml = source.replace("<RefDes name=\"R1\"", "<RefDes name=\"R2\"");
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    assert_eq!(out.board.components.len(), 1);
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("BOM RefDes without components")));
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("components without BOM")));
}

#[test]
fn bom_population_and_pin_losses() {
    let source = include_str!("boards/k10-one-resistor.xml");
    let out = Ipc2581
        .read(
            source
                .replace("populate=\"true\"", "populate=\"false\"")
                .as_bytes(),
        )
        .unwrap();
    assert!(!out.board.components[0].fitted);
    let out = Ipc2581
        .read(
            source
                .replace("<PinRef componentRef=\"R1\" pin=\"1\"/>", "")
                .as_bytes(),
        )
        .unwrap();
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("pins without pads")));
    assert!(out
        .notes
        .iter()
        .any(|n| n.message.contains("pads without a PinRef")));
}

#[test]
fn silk_strokes_and_mask_openings() {
    use board_model::{CopperItem, Graphic, Side};
    let silk = Ipc2581
        .read(include_bytes!("boards/k10-silkscreen.xml"))
        .unwrap()
        .board;
    assert!(silk.graphics.iter().any(|g| matches!(g, Graphic::Line {from,to,width,..} if (from.x-105.0).abs()<0.001 && (from.y+105.0).abs()<0.001 && (to.x-115.0).abs()<0.001 && (*width-0.15).abs()<0.001)));
    assert!(silk.graphics.iter().any(|g| matches!(g, Graphic::Arc {center,radius,width,..} if (center.x-120.0).abs()<0.001 && (center.y+108.0).abs()<0.001 && (*radius-3.0).abs()<0.001 && (*width-0.2).abs()<0.001)));
    assert!(silk.graphics.len() > 10);
    for bytes in [
        include_bytes!("boards/k10-via-tenting-spans.xml").as_slice(),
        include_bytes!("boards/k10-one-resistor.xml").as_slice(),
        include_bytes!("boards/k10-one-thru-hole-pads.xml").as_slice(),
    ] {
        let b = Ipc2581.read(bytes).unwrap().board;
        assert!(b.mask_openings.iter().any(|m| m.side == Side::Top));

        for c in b.copper {
            if let CopperItem::Via { tented, .. } = c {
                assert!(tented.iter().all(Option::is_some));
            }
        }
    }
}

#[test]
fn silk_dictionary_and_text_extent() {
    use board_model::Graphic;
    let b = Ipc2581
        .read(include_bytes!("boards/k10-silkscreen.xml"))
        .unwrap();
    assert!(b.board.graphics.iter().any(|g| matches!(g, Graphic::Path {contour,width,..} if (*width-0.15).abs()<0.001 && contour.segments.iter().any(|s|matches!(s,Segment::Arc{center,radius,..} if (center.x-135.0).abs()<0.001 && (center.y+108.0).abs()<0.001 && (*radius-2.0).abs()<0.001)))));
    let mut points = Vec::new();
    for g in &b.board.graphics {
        match g {
            Graphic::Line {
                from, to, width, ..
            } if (*width - 0.2).abs() < 0.001 => points.extend([*from, *to]),
            Graphic::Path { contour, width, .. } if (*width - 0.2).abs() < 0.001 => {
                for s in &contour.segments {
                    if let Segment::Line { from, to } = s {
                        points.extend([*from, *to]);
                    }
                }
            }
            _ => (),
        }
    }
    close(
        points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max)
            - points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min),
        1.5,
    );
    close(
        points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min),
        126.892856,
    );
    assert!(b
        .notes
        .iter()
        .any(|n| n.message.contains("font and anchor unavailable")));
    let part = Ipc2581
        .read(include_bytes!("boards/k10-one-resistor.xml"))
        .unwrap();
    assert!(part.board.graphics.iter().any(|g|matches!(g,Graphic::Line {owner:Some(owner),from,width,..} if owner=="R1" && (from.x-124.788333).abs()<0.001 && (from.y+115.579271).abs()<0.001 && (*width-0.158750).abs()<0.001)));
}

#[test]
fn silk_missing_width_and_unknown_mask_shape() {
    let f9 = std::str::from_utf8(include_bytes!("boards/k10-silkscreen.xml")).unwrap();
    let missing = f9.replacen("<Line startX=\"105.0\" startY=\"-105.0\" endX=\"115.0\" endY=\"-105.0\">\n                  <LineDesc lineWidth=\"0.150\" lineEnd=\"ROUND\"/>", "<Line startX=\"105.0\" startY=\"-105.0\" endX=\"115.0\" endY=\"-105.0\">", 1);
    // A missing dictionary width cannot silently produce a zero-width path.
    assert!(
        Ipc2581.read(missing.as_bytes()).is_err()
            || Ipc2581
                .read(missing.as_bytes())
                .unwrap()
                .notes
                .iter()
                .any(|n| n.message.contains("width"))
    );
    let f4 = std::str::from_utf8(include_bytes!("boards/k10-via-tenting-spans.xml")).unwrap();
    let unknown = f4.replacen(
        "<StandardPrimitiveRef id=\"CIRCLE_1\"/>",
        "<StandardPrimitiveRef id=\"UNKNOWN_MASK\"/>",
        1,
    );
    assert!(Ipc2581.read(unknown.as_bytes()).is_err());
    let unknown_layer = f9.replace("layerRef=\"F.Silkscreen\"", "layerRef=\"UNKNOWN_LAYER\"");
    assert!(Ipc2581.read(unknown_layer.as_bytes()).is_err());
}

#[test]
fn measured_mask_centers_and_silk_triangle() {
    use board_model::{Graphic, Side};
    for (bytes, expected) in [
        (
            include_bytes!("boards/k10-via-tenting-spans.xml").as_slice(),
            vec![
                (Side::Top, 115.0),
                (Side::Top, 125.0),
                (Side::Bottom, 115.0),
                (Side::Bottom, 120.0),
            ],
        ),
        (
            include_bytes!("boards/k10-one-resistor.xml").as_slice(),
            vec![(Side::Top, 124.2), (Side::Top, 125.8)],
        ),
        (
            include_bytes!("boards/k10-one-thru-hole-pads.xml").as_slice(),
            vec![
                (Side::Top, 120.0),
                (Side::Top, 125.0),
                (Side::Top, 130.0),
                (Side::Bottom, 120.0),
                (Side::Bottom, 125.0),
                (Side::Bottom, 130.0),
            ],
        ),
    ] {
        let b = Ipc2581.read(bytes).unwrap().board;
        assert_eq!(b.mask_openings.len(), expected.len());
        for (side, x) in expected {
            assert!(b.mask_openings.iter().any(|m| {
                let mut min_x = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                for s in &m.contour.segments {
                    match s {
                        Segment::Line { from, to } => {
                            for p in [from, to] {
                                min_x = min_x.min(p.x);
                                max_x = max_x.max(p.x);
                                min_y = min_y.min(p.y);
                                max_y = max_y.max(p.y);
                            }
                        }
                        Segment::Arc { center, radius, .. } => {
                            min_x = min_x.min(center.x - radius);
                            max_x = max_x.max(center.x + radius);
                            min_y = min_y.min(center.y - radius);
                            max_y = max_y.max(center.y + radius);
                        }
                    }
                }
                m.side == side
                    && ((min_x + max_x) / 2.0 - x).abs() < 0.001
                    && ((min_y + max_y) / 2.0 + 115.0).abs() < 0.001
            }));
        }
    }
    let b = Ipc2581
        .read(include_bytes!("boards/k10-silkscreen.xml"))
        .unwrap()
        .board;
    assert!(b.graphics.iter().any(|g|matches!(g, Graphic::Path {contour,width,..} if (*width-0.15).abs()<0.001 && [(105.0,-120.0),(112.0,-120.0),(108.5,-126.0)].iter().all(|(x,y)|contour.segments.iter().any(|s|matches!(s,Segment::Line {from,..} if (from.x-x).abs()<0.001 && (from.y-y).abs()<0.001))))));
}

#[test]
fn dictionary_arcs_follow_location() {
    use board_model::Graphic;
    let base = include_str!("boards/k10-silkscreen.xml");
    let xml = base
        .replace(
            "<Circle diameter=\"4.0\">",
            "<RectRound width=\"4.0\" height=\"4.0\" radius=\"1.0\">",
        )
        .replace("</Circle>", "</RectRound>");
    // The circle dictionary is placed at the exported (135,-108) location.
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    assert!(out.board.graphics.iter().any(|g| matches!(g, Graphic::Path { contour, .. }
        if contour.segments.iter().any(|s| matches!(s, Segment::Arc { center, radius, .. }
            if (center.x - 136.0).abs() < 0.001 && (center.y + 107.0).abs() < 0.001 && (*radius - 1.0).abs() < 0.001)))));
}

#[test]
fn missing_mask_side_is_unknown_and_nearby_openings_match() {
    use board_model::CopperItem;
    let base = include_str!("boards/k10-via-tenting-spans.xml");
    let xml = base.replace(
        "layerFunction=\"SOLDERMASK\" polarity=\"POSITIVE\" side=\"BOTTOM\"",
        "layerFunction=\"COATINGNONCOND\" polarity=\"POSITIVE\" side=\"BOTTOM\"",
    );
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    let vias: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|p| match p {
            CopperItem::Via { tented, .. } => Some(tented),
            _ => None,
        })
        .collect();
    assert_eq!(vias.len(), 7);
    assert!(vias.iter().all(|t| t[1].is_none()));
    assert!(out
        .notes
        .iter()
        .any(|n| n.message == "7 via tenting sides unavailable without a solder-mask layer"));
    // Move only the mask locations, less than the stated 0.001 mm tolerance.
    let (before, mask) = base
        .split_once("<LayerFeature layerRef=\"F.Mask\">")
        .unwrap();
    let (mask, after) = mask.split_once("</LayerFeature>").unwrap();
    let moved = mask.replace(
        "<Location x=\"115.0\" y=\"-115.0\"/>",
        "<Location x=\"115.0005\" y=\"-115.0\"/>",
    );
    let xml = format!("{before}<LayerFeature layerRef=\"F.Mask\">{moved}</LayerFeature>{after}");
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    assert!(out.board.copper.iter().any(|p| matches!(p, CopperItem::Via { at, tented, .. } if (at.x-115.0).abs()<0.001 && tented[0]==Some(false))));
    let outside = xml.replace("115.0005", "115.0015");
    let out = Ipc2581.read(outside.as_bytes()).unwrap();
    assert!(out.board.copper.iter().any(|p| matches!(p, CopperItem::Via { at, tented, .. } if (at.x-115.0).abs()<0.001 && tented[0]==Some(true))));
}

#[test]
fn resolvable_models_add_nothing_to_the_export() {
    // F12 is F11 with every part's 3D model resolvable; KiCad still writes no body.
    let f11 = Ipc2581
        .read(include_bytes!("boards/k10-model-placements.xml"))
        .unwrap();
    let f12 = Ipc2581
        .read(include_bytes!("boards/k10-model-placements-library.xml"))
        .unwrap();
    assert_eq!(f12.board.components, f11.board.components);
    assert_eq!(f12.board.components.len(), 4);
    assert!(f12
        .board
        .components
        .iter()
        .all(|c| c.models.is_empty() && c.height.is_none()));
    assert_eq!(f12.notes, f11.notes);
    assert!(f12
        .notes
        .iter()
        .any(|n| n.message == "No 3D body available for package Part_1"));
}

#[test]
fn mask_expansion_is_measured_from_the_drawn_openings() {
    // F5 draws each opening exactly the size of its pad, so the rule is no expansion at all.
    let b = Ipc2581
        .read(include_bytes!("boards/k10-one-resistor.xml"))
        .unwrap()
        .board;
    assert_eq!(b.mask_openings.len(), 2);
    assert_eq!(b.solder_mask_expansion, Some(0.0));
}

#[test]
fn via_protection_known_numbers() {
    let out = Ipc2581
        .read(include_bytes!("boards/k10-via-fill.xml"))
        .unwrap();
    assert_eq!(
        out.notes
            .iter()
            .filter(|n| n.message.contains("Via protection values"))
            .count(),
        1
    );
    let board = out.board;
    let vias: Vec<_> = board
        .copper
        .iter()
        .filter_map(|item| {
            if let board_model::CopperItem::Via {
                at,
                drill,
                protection,
                ..
            } = item
            {
                Some((at, drill, protection))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(vias.len(), 5);
    for (x, y) in [
        (110.0, -110.0),
        (120.0, -110.0),
        (130.0, -110.0),
        (110.0, -120.0),
        (120.0, -120.0),
    ] {
        let (_, drill, protection) = vias
            .iter()
            .find(|(at, ..)| (at.x - x).abs() < 0.001 && (at.y - y).abs() < 0.001)
            .unwrap();
        assert!((**drill - 0.3).abs() < 0.001);
        // README.txt gives the via list; XML protection layers state only positive values.
        let mut expected = board_model::ViaProtection::default();
        if x == 120.0 || x == 130.0 {
            expected.filled = Some(true);
        }
        if x == 130.0 {
            expected.capped = Some(true);
        }
        if x == 110.0 && y == -120.0 {
            expected.plugged = [Some(true); 2];
        }
        assert_eq!(**protection, expected);
    }
}

#[test]
fn the_zone_region_carries_the_net_of_its_set() {
    let b = Ipc2581
        .read(include_bytes!("boards/k10-one-zone.xml"))
        .unwrap()
        .board;
    let nets: Vec<_> = b
        .copper
        .iter()
        .filter_map(|c| match c {
            board_model::CopperItem::Region { net, .. } => Some(net.as_deref()),
            _ => None,
        })
        .collect();
    assert_eq!(nets, vec![Some("GND")]);
}

#[test]
fn tracks_pads_and_vias_keep_their_set_net() {
    let b = Ipc2581
        .read(include_bytes!("boards/k10-one-track-arc-via.xml"))
        .unwrap()
        .board;
    assert!(b
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Track { net: Some(n), .. } if n == "SIG")));
    assert!(b
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Via { net: Some(n), .. } if n == "GND")));
    // The saved resistor has unassigned pads; add an explicit Set net in memory.
    let xml = include_str!("boards/k10-one-resistor.xml").replace("<Set>", "<Set net=\"SIG\">");
    let b = Ipc2581.read(xml.as_bytes()).unwrap().board;
    assert!(b
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Pad { net: Some(n), .. } if n == "SIG")));
}

#[test]
fn curve_steps_in_a_pour_are_kept_straight_and_noted() {
    let xml = std::str::from_utf8(include_bytes!("boards/k10-one-zone.xml")).unwrap();
    // Change only one element name in the F.Cu pour's contour; no curve layout is inferred.
    let at = xml.find(r#"<LayerFeature layerRef="F.Cu">"#).unwrap();
    let (head, tail) = xml.split_at(at);
    let xml = format!(
        "{head}{}",
        tail.replacen("<PolyStepSegment", "<PolyStepCurve", 1)
    );
    let result = Ipc2581.read(xml.as_bytes()).unwrap();
    assert!(result.notes.iter().any(
        |n| n.message == "1 curve bulges on pour edges (each kept as a straight edge) omitted"
    ));
}

/// Reads `xml` and gives the reason it was refused.
fn refusal(xml: &str) -> String {
    match Ipc2581.read(xml.as_bytes()) {
        Err(why) => why.to_string(),
        Ok(_) => "read succeeded".into(),
    }
}

/// An empty board with `features` in a set of the top copper layer that belongs to `net`.
fn with_top_copper(net: &str, features: &str) -> String {
    let base = include_str!("boards/k10-empty-outline.xml");
    let anchor = "<LayerFeature layerRef=\"Edge.Cuts\">";
    let copper = format!(
        "<LayerFeature layerRef=\"F.Cu\"><Set net=\"{net}\"><Features>{features}</Features></Set></LayerFeature>"
    );
    let xml = base.replacen(anchor, &format!("{copper}{anchor}"), 1);
    assert_ne!(xml, base);
    xml
}

const TRACK: &str = "<Line startX=\"110\" startY=\"-110\" endX=\"120\" endY=\"-110\"><LineDesc lineWidth=\"0.2\" lineEnd=\"ROUND\"/></Line>";

#[test]
fn names_are_bounded_one_by_one_and_as_copies() {
    let name = "N".repeat(4000);
    let board = Ipc2581
        .read(with_top_copper(&name, &TRACK.repeat(3)).as_bytes())
        .unwrap()
        .board;
    assert_eq!(board.copper.len(), 3);
    assert!(board.copper.iter().all(|c| matches!(c,
        board_model::CopperItem::Track { net: Some(net), .. } if *net == name)));
    // 68,000 copies of 4,000 bytes are over the limit of 256 MiB.
    let why = refusal(&with_top_copper(&name, &TRACK.repeat(68_000)));
    assert!(why.contains("copied net and part name limit"), "{why}");
    let why = refusal(&with_top_copper(&"N".repeat(4097), TRACK));
    assert!(why.contains("net is longer than 4096 bytes"), "{why}");
}

#[test]
fn a_long_bom_value_is_not_copied_without_limit() {
    let base = include_str!("boards/k10-one-resistor.xml");
    // 70 parts share one value of 1,000,000 bytes; the limit is 64 MiB.
    let value = format!(
        "<Textual textualCharacteristicName=\"Value\" textualCharacteristicValue=\"{}\"/>",
        "v".repeat(1_000_000)
    );
    let parts = |n: usize| -> String {
        (0..n)
            .map(|i| format!("<RefDes name=\"X{i}\" populate=\"true\"/>"))
            .collect()
    };
    let with = |n: usize| {
        let item = format!("<BomItem quantity=\"{n}\">{}{value}</BomItem>", parts(n));
        let bom = base.find("<BomItem ").unwrap();
        format!("{}{item}{}", &base[..bom], &base[bom..])
    };
    assert!(Ipc2581.read(with(3).as_bytes()).is_ok());
    let why = refusal(&with(70));
    assert!(why.contains("copied BOM value limit"), "{why}");
}

#[test]
fn a_long_dictionary_name_is_not_copied_for_every_reference_in_it() {
    let base = include_str!("boards/k10-empty-outline.xml");
    let entries = |n: usize| {
        format!(
            "<EntryUser id=\"A\"/><EntryUser id=\"{}\">{}</EntryUser></DictionaryUser>",
            "B".repeat(4000),
            "<UserPrimitiveRef id=\"A\"/>".repeat(n)
        )
    };
    let with = |n: usize| base.replacen("</DictionaryUser>", &entries(n), 1);
    assert_ne!(with(1), base);
    assert!(Ipc2581.read(with(3).as_bytes()).is_ok());
    // 17,000 copies of 4,000 bytes are over the limit of 64 MiB.
    let why = refusal(&with(17_000));
    assert!(why.contains("dictionary reference name limit"), "{why}");
}

#[test]
fn features_of_many_layers_stay_on_their_own_layer() {
    let base = include_str!("boards/k10-empty-outline.xml");
    let layers: String = (0..300)
        .map(|i| format!("<Layer name=\"S{i}\" layerFunction=\"SILKSCREEN\" polarity=\"POSITIVE\" side=\"TOP\"/>"))
        .collect();
    // Layer i gets i % 3 lines, in two separate places of the file.
    let features: String = (0..600)
        .map(|k| {
            let i = k % 300;
            let lines = if k < 300 { (i % 3).min(1) } else { i % 3 / 2 };
            format!(
                "<LayerFeature layerRef=\"S{i}\"><Set><Features>{}</Features></Set></LayerFeature>",
                TRACK.repeat(lines)
            )
        })
        .collect();
    let anchor = "<LayerFeature layerRef=\"Edge.Cuts\">";
    let xml = base
        .replacen("<Stackup ", &format!("{layers}<Stackup "), 1)
        .replacen(anchor, &format!("{features}{anchor}"), 1);
    let board = Ipc2581.read(xml.as_bytes()).unwrap().board;
    let mut drawn = vec![0; board.layers.len()];
    for g in &board.graphics {
        match g {
            board_model::Graphic::Line { layer, .. } => drawn[*layer] += 1,
            other => panic!("only lines were added: {other:?}"),
        }
    }
    for i in 0..300 {
        let name = format!("S{i}");
        let at = board.layers.iter().position(|l| l.name == name).unwrap();
        assert_eq!(drawn[at], i % 3, "{name}");
        assert_eq!(board.layers[at].counts.unwrap().lines, i % 3, "{name}");
    }
}

/// A via's pads name no pin, and that is no loss. A part's pad without one is still counted.
#[test]
fn via_pads_are_not_pads_without_a_part() {
    for bytes in [
        &include_bytes!("boards/k10-one-track-arc-via.xml")[..],
        &include_bytes!("boards/k10-one-zone.xml")[..],
        &include_bytes!("boards/k10-via-fill.xml")[..],
        &include_bytes!("boards/k10-via-tenting-spans.xml")[..],
    ] {
        let out = Ipc2581.read(bytes).unwrap();
        assert!(!out.notes.iter().any(|n| n.message.contains("PinRef")));
    }
    let source = include_str!("boards/k10-one-resistor.xml");
    let out = Ipc2581
        .read(
            source
                .replace("<PinRef componentRef=\"R1\" pin=\"1\"/>", "")
                .as_bytes(),
        )
        .unwrap();
    assert!(out.notes.iter().any(|n| n.message
        == "1 copper pads without a PinRef belong to no part; their ownership is omitted"));
}

/// A board of real size has tens of thousands of pad and drill records. Each is read.
#[test]
fn tens_of_thousands_of_pads_and_holes_are_read() {
    let records = |record: fn(f64, f64) -> String| {
        (0..25_000i32)
            .map(|i| {
                record(
                    101.0 + f64::from(i % 200) * 0.2,
                    -101.0 - f64::from(i / 200) * 0.2,
                )
            })
            .collect::<String>()
    };
    let pads = records(|x, y| {
        format!(
            "<Pad padstackDefRef=\"PADSTACK_1\"><Location x=\"{x:.2}\" y=\"{y:.2}\"/>\
             <StandardPrimitiveRef id=\"RECT_1\"/></Pad>"
        )
    });
    let holes = records(|x, y| {
        format!(
            "<Hole name=\"H\" diameter=\"0.1\" platingStatus=\"NONPLATED\" \
             x=\"{x:.2}\" y=\"{y:.2}\"/>"
        )
    });
    let source = include_str!("boards/k10-one-resistor.xml");
    let read = |added: String| {
        let at = "<LayerFeature layerRef=\"F.Cu\">";
        assert_eq!(source.matches(at).count(), 1);
        let xml = source.replace(at, &(added + at));
        Ipc2581.read(xml.as_bytes()).unwrap().board.copper.len()
    };
    let before = read(String::new());
    let added = read(format!(
        "<LayerFeature layerRef=\"F.Cu\"><Set>{pads}</Set></LayerFeature>"
    ));
    assert_eq!(added, before + 25_000);
    let added = read(format!(
        "<LayerFeature layerRef=\"F.Cu\"><Set geometry=\"H\">{holes}</Set></LayerFeature>"
    ));
    assert_eq!(added, before + 25_000);
}

/// A line of no length on the outline layer, as real boards hold, does not refuse the board.
#[test]
fn an_outline_line_of_no_length_is_passed_over() {
    let source = include_str!("boards/k10-outline-shapes.xml");
    let at = source
        .find("<LayerFeature layerRef=\"Edge.Cuts\">")
        .unwrap();
    let set = at + source[at..].find("<Line ").unwrap();
    let dot = "<Line startX=\"85.0\" startY=\"-125.0\" endX=\"85.0\" endY=\"-125.0\">\
               <LineDesc lineWidth=\"0.05\" lineEnd=\"ROUND\"/></Line>";
    let xml = format!("{}{dot}{}", &source[..set], &source[set..]);
    let with = Ipc2581.read(xml.as_bytes()).unwrap().board;
    let without = Ipc2581.read(source.as_bytes()).unwrap().board;
    assert_eq!(with.outline, without.outline);
}

/// A filled area on a solder mask layer is an opening of that side, not copper on a layer that has
/// none.
#[test]
fn a_filled_area_on_a_mask_layer_is_an_opening() {
    use board_model::Side;
    let source = include_str!("boards/k10-one-zone.xml");
    let xml = source.replace(
        "<LayerFeature layerRef=\"F.Cu\">",
        "<LayerFeature layerRef=\"F.Mask\">",
    );
    assert_ne!(xml, source);
    let before = Ipc2581.read(source.as_bytes()).unwrap().board;
    let board = Ipc2581.read(xml.as_bytes()).unwrap().board;
    let mask = board
        .layers
        .iter()
        .position(|l| l.name == "F.Mask")
        .unwrap();
    assert!(!board.copper.iter().any(|item| matches!(item,
        CopperItem::Region { layer, .. } if *layer == mask)));
    // The export's one pour, and the pad of its via: the change above moves both to the mask.
    let top = |board: &board_model::Board| {
        board
            .mask_openings
            .iter()
            .filter(|m| m.side == Side::Top)
            .count()
    };
    assert_eq!(top(&board), top(&before) + 2);
}

/// Lines of zero width draw nothing: the note says so, and on which layer.
#[test]
fn lines_of_zero_width_are_named_with_their_layer() {
    let source = include_str!("boards/k10-silkscreen.xml");
    let xml = source.replace("lineWidth=\"0.150\"", "lineWidth=\"0.0\"");
    assert_ne!(xml, source);
    let notes = Ipc2581.read(xml.as_bytes()).unwrap().notes;
    assert!(
        notes.iter().any(|n| n.message.contains(
            "line(s) of zero width on the layer \"F.Silkscreen\" (they draw nothing) omitted"
        )),
        "{notes:?}"
    );
}

/// Settings that no export of ours holds are counted, not passed over in silence.
#[test]
fn square_corners_and_mirrored_pads_are_noted() {
    let source = include_str!("cases/k10-fab-cases.xml");
    let xml = source
        .replace("upperRight=\"true\"", "upperRight=\"false\"")
        .replace(
            "<Xform rotation=\"30.0\"/>",
            "<Xform rotation=\"30.0\" mirror=\"true\"/>",
        );
    assert_ne!(xml, source);
    let notes = Ipc2581.read(xml.as_bytes()).unwrap().notes;
    for what in ["square corner setting(s)", "pad mirroring(s)"] {
        assert!(notes.iter().any(|n| n.message.contains(what)), "{notes:?}");
    }
    let plain = Ipc2581.read(source.as_bytes()).unwrap().notes;
    assert!(!plain
        .iter()
        .any(|n| n.message.contains("square corner") || n.message.contains("pad mirroring")));
}

#[test]
fn sets_after_a_negative_set_are_read() {
    let read = |features: &str| {
        let xml = with_top_copper("A", TRACK);
        let end = "</Set></LayerFeature>";
        let xml = xml.replacen(end, &format!("</Set>{features}</LayerFeature>"), 1);
        let out = Ipc2581.read(xml.as_bytes()).unwrap();
        let tracks = out.board.copper.iter();
        let tracks = tracks.filter(|c| matches!(c, CopperItem::Track { .. }));
        let notes = out.notes.iter().filter(|n| n.message.contains("negative"));
        (
            tracks.count(),
            notes.map(|n| n.message.clone()).collect::<Vec<_>>(),
        )
    };
    let set = |polarity: &str, features: &str| {
        format!("<Set net=\"B\"{polarity}><Features>{features}</Features></Set>")
    };
    let negative = " polarity=\"NEGATIVE\"";
    // The negative set is left out and counted; the one after it is not.
    let sets = set(negative, &TRACK.repeat(2)) + &set("", TRACK);
    assert_eq!(
        read(&sets),
        (2, vec!["1 negative polarity (Set) omitted".to_string()])
    );
    // A negative set that draws nothing loses nothing.
    let sets = set(negative, "") + &set("", TRACK);
    assert_eq!(read(&sets), (2, vec![]));
}

/// An empty board with `features` in a set of `layer`, and a 4 mm by 2 mm rectangle and a circle
/// of 2 mm in its dictionary of standard shapes.
#[allow(clippy::unwrap_used)]
fn with_shapes(layer: &str, features: &str) -> board_model::ReadOutcome {
    let xml = with_top_copper("A", features);
    let shapes = "<DictionaryStandard units=\"MILLIMETER\">\
        <EntryStandard id=\"BAR\"><RectCenter width=\"4.0\" height=\"2.0\"/></EntryStandard>\
        <EntryStandard id=\"DOT\"><Circle diameter=\"2.0\"/></EntryStandard>\
        <EntryStandard id=\"ODD\"><Donut/></EntryStandard></DictionaryStandard>";
    let xml = xml
        .replacen("<DictionaryStandard units=\"MILLIMETER\"/>", shapes, 1)
        .replacen(
            "<LayerFeature layerRef=\"F.Cu\"><Set",
            &format!("<LayerFeature layerRef=\"{layer}\"><Set"),
            1,
        );
    assert!(xml.contains("id=\"BAR\"") && xml.contains(&format!("\"{layer}\"><Set")));
    Ipc2581.read(xml.as_bytes()).unwrap()
}

/// The box around a contour's lines: low x, low y, high x, high y.
fn lines_box(contour: &board_model::Contour) -> [f64; 4] {
    let mut out = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for s in &contour.segments {
        if let Segment::Line { from, to } = s {
            for p in [from, to] {
                out = [
                    out[0].min(p.x),
                    out[1].min(p.y),
                    out[2].max(p.x),
                    out[3].max(p.y),
                ];
            }
        }
    }
    out
}

fn says(out: &board_model::ReadOutcome, text: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(text))
}

#[test]
fn a_shape_drawn_outside_a_pad_is_read_with_its_turn() {
    use board_model::Graphic;
    let bar = "<Xform rotation=\"90.0\"/><Location x=\"120\" y=\"-110\"/><StandardPrimitiveRef id=\"BAR\"/>";
    let silk = with_shapes("F.Silkscreen", bar);
    let [Graphic::Area { contour, .. }] = silk.board.graphics.as_slice() else {
        panic!("one area: {:?}", silk.board.graphics);
    };
    let turned = [119.0, -112.0, 121.0, -108.0];
    for (found, wanted) in lines_box(contour).into_iter().zip(turned) {
        close(found, wanted);
    }
    // On copper it is copper of its net.
    let copper = with_shapes("F.Cu", bar);
    let [CopperItem::Region { contour, net, .. }] = copper.board.copper.as_slice() else {
        panic!("one region: {:?}", copper.board.copper);
    };
    assert_eq!(net.as_deref(), Some("A"));
    for (found, wanted) in lines_box(contour).into_iter().zip(turned) {
        close(found, wanted);
    }
    // A shape that is not read, and what is not applied, are counted.
    let odd = with_shapes("F.Silkscreen", "<StandardPrimitiveRef id=\"ODD\"/>");
    assert!(odd.board.graphics.is_empty());
    assert!(says(
        &odd,
        "1 drawn standard shapes of a kind not read omitted"
    ));
    let mirrored = "<Xform mirror=\"true\"/><StandardPrimitiveRef id=\"DOT\"/>";
    assert!(says(
        &with_shapes("F.Silkscreen", mirrored),
        "1 mirrors and other unread Xform settings of drawn features omitted"
    ));
    let line = format!("<Xform rotation=\"90.0\"/>{TRACK}");
    assert!(says(
        &with_shapes("F.Silkscreen", &line),
        "1 turns of drawn lines and fills omitted"
    ));
}

/// A polyline of no width leaves the board readable, and counts as lost.
#[test]
fn a_polyline_without_a_width_is_counted() {
    let line = "<Polyline><PolyBegin x=\"110\" y=\"-110\"/><PolyStepSegment x=\"112\" y=\"-110\"/>\
        <LineDesc lineWidth=\"0.0\" lineEnd=\"ROUND\"/></Polyline>";
    let out = with_shapes("F.Silkscreen", line);
    assert!(out.board.graphics.is_empty());
    assert!(says(
        &out,
        "1 drawn lines without a width we can draw omitted"
    ));
}

#[test]
fn a_polyline_reads_its_curved_steps_and_its_own_width() {
    use board_model::Graphic;
    let steps = "<PolyBegin x=\"110\" y=\"-110\"/><PolyStepSegment x=\"112\" y=\"-110\"/>\
        <PolyStepCurve x=\"114\" y=\"-112\" centerX=\"112\" centerY=\"-112\" clockwise=\"true\"/>\
        <PolyStepSegment x=\"114\" y=\"-115\"/>";
    let width = "<LineDesc lineWidth=\"0.2\" lineEnd=\"ROUND\"/>";
    let out = with_shapes(
        "F.Silkscreen",
        &format!("<Polyline>{steps}{width}</Polyline>"),
    );
    let [Graphic::Path { contour, width, .. }] = out.board.graphics.as_slice() else {
        panic!("one path: {:?}", out.board.graphics);
    };
    close(*width, 0.2);
    assert_eq!(contour.segments.len(), 3);
    for (found, wanted) in lines_box(contour)
        .into_iter()
        .zip([110.0, -115.0, 114.0, -110.0])
    {
        close(found, wanted);
    }
    // The curved step is the quarter circle that its center gives.
    let board_model::Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise,
    } = contour.segments[1]
    else {
        panic!("an arc: {contour:?}");
    };
    for (found, wanted) in [
        (center.x, 112.0),
        (center.y, -112.0),
        (radius, 2.0),
        (start_deg, 90.0),
        (end_deg, 0.0),
    ] {
        close(found, wanted);
    }
    assert!(clockwise);
    // One whose ends are on no circle about its center is a straight line, and that is said.
    let bent = steps.replace("centerX=\"112\"", "centerX=\"111\"");
    let out = with_shapes(
        "F.Silkscreen",
        &format!("<Polyline>{bent}{width}</Polyline>"),
    );
    assert!(says(
        &out,
        "1 curve bulges on drawn lines (each kept as a straight line) omitted"
    ));
    // Without a width there is nothing to draw, and that is said.
    let bare = with_shapes("F.Silkscreen", &format!("<Polyline>{steps}</Polyline>"));
    assert!(bare.board.graphics.is_empty());
    assert!(says(&bare, "1 features with no width omitted"));
}

#[test]
fn a_plated_hole_or_via_hole_without_a_pad_is_kept() {
    use board_model::Hole;
    // The board's plated hole of 1 mm, moved 2 mm away from its pads.
    let base = include_str!("boards/k10-one-thru-hole-pads.xml");
    let hole = |x: &str| format!("minusTol=\"0.0\" x=\"{x}\" y=\"-115.0\"/>");
    let moved = base.replacen(&hole("120.0"), &hole("122.0"), 1);
    assert_ne!(moved, base);
    let holes = |xml: &str| {
        let out = Ipc2581.read(xml.as_bytes()).unwrap();
        let mut found = Vec::new();
        for item in &out.board.copper {
            if let CopperItem::Pad {
                at,
                size_x,
                hole: Some(Hole::Round { diameter }),
                plated: true,
                ..
            } = item
            {
                if (*diameter - 1.0).abs() < 0.001 {
                    found.push((at.x, *size_x));
                }
            }
        }
        (found, says(&out, "1 plated hole(s) match no copper pad"))
    };
    assert_eq!(holes(base), (vec![(120.0, 1.8); 2], false));
    assert_eq!(holes(&moved), (vec![(122.0, 1.0)], true));

    let base = include_str!("boards/k10-one-track-arc-via.xml");
    let from = "minusTol=\"0.0\" x=\"140.0\"";
    assert!(base.contains(from));
    let more =
        "<Hole name=\"H2\" diameter=\"0.40\" platingStatus=\"VIA\" x=\"142.0\" y=\"-120.0\"/>\
        <Hole name=\"H1\" ";
    let out = Ipc2581
        .read(base.replacen("<Hole name=\"H1\" ", more, 1).as_bytes())
        .unwrap();
    let vias: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                at,
                diameter,
                layers,
                ..
            } => Some((at.x, *diameter, *layers)),
            _ => None,
        })
        .collect();
    let [ringed, bare] = vias.as_slice() else {
        panic!("two vias: {vias:?}");
    };
    assert_eq!((ringed.0, ringed.1), (140.0, 0.8));
    assert_eq!((bare.0, bare.1, bare.2), (142.0, 0.4, ringed.2));
    assert!(says(&out, "1 via hole(s) match no via pad"));
}

#[test]
fn what_a_via_or_a_shared_line_loses_is_counted() {
    let base = include_str!("boards/k10-one-track-arc-via.xml");
    let rings = |out: &board_model::ReadOutcome| -> Vec<f64> {
        let copper = out.board.copper.iter();
        copper
            .filter_map(|c| match c {
                CopperItem::Via { diameter, .. } => Some(*diameter),
                _ => None,
            })
            .collect()
    };
    // The via's pad on the bottom layer becomes 1.2 mm wide; the one on the top stays 0.8 mm.
    let (head, tail) = base.split_at(base.rfind("id=\"CIRCLE_1\"").unwrap());
    let wide = format!("{head}{}", tail.replacen("CIRCLE_1", "WIDE", 1)).replacen(
        "</DictionaryStandard>",
        "<EntryStandard id=\"WIDE\"><Circle diameter=\"1.20\"/></EntryStandard></DictionaryStandard>",
        1,
    );
    for (xml, wider) in [(base, false), (wide.as_str(), true)] {
        let out = Ipc2581.read(xml.as_bytes()).unwrap();
        assert_eq!(rings(&out), [0.8]);
        assert!(!says(&out, "via(s) with a pad of another size"));
        let by_layer: Vec<(&str, f64)> = out
            .board
            .via_rings
            .values()
            .flatten()
            .map(|(layer, size)| (out.board.layers[*layer].name.as_str(), *size))
            .collect();
        let expected: &[(&str, f64)] = if wider { &[("B.Cu", 1.2)] } else { &[] };
        assert_eq!(by_layer, expected);
    }

    // The top track takes its width and its end from the dictionary of lines.
    for (end, noted) in [("ROUND", false), ("FLAT", true)] {
        let desc = format!(
            "<DictionaryLineDesc units=\"MILLIMETER\"><EntryLineDesc id=\"L\">\
            <LineDesc lineWidth=\"0.50\" lineEnd=\"{end}\"/></EntryLineDesc></DictionaryLineDesc>"
        );
        let xml = base
            .replacen("<DictionaryLineDesc units=\"MILLIMETER\"/>", &desc, 1)
            .replacen(
                "endY=\"-110.0\">\n                  <LineDesc lineWidth=\"0.50\" lineEnd=\"ROUND\"/>",
                "endY=\"-110.0\"><LineDescRef id=\"L\"/>",
                1,
            );
        assert!(xml.contains("<LineDescRef id=\"L\"/>"));
        let out = Ipc2581.read(xml.as_bytes()).unwrap();
        assert!(out
            .board
            .copper
            .iter()
            .any(|c| matches!(c, CopperItem::Track { width, .. } if (width - 0.5).abs() < 0.001)));
        assert_eq!(
            says(
                &out,
                "1 line ends (FLAT) of lines drawn with round ends omitted"
            ),
            noted
        );
    }
}

/// A board with one good track and `odd` beside it: the track is read and `note` says what is not.
#[allow(clippy::unwrap_used)]
fn keeps_the_track(odd: &str, note: &str) {
    let out = Ipc2581
        .read(with_top_copper("A", &format!("{odd}{TRACK}")).as_bytes())
        .unwrap();
    assert!(
        matches!(out.board.copper.as_slice(), [CopperItem::Track { .. }]),
        "{:?}",
        out.board.copper
    );
    assert!(says(&out, note), "{:?}", out.notes);
}

#[test]
fn one_odd_line_or_pad_does_not_refuse_the_board() {
    let lost = "(copper is missing, which can open a net) omitted";
    let line = |x: &str, inner: &str| {
        format!("<Line startX=\"{x}\" startY=\"-112\" endX=\"120\" endY=\"-112\">{inner}</Line>")
    };
    let desc = "<LineDesc lineWidth=\"0.2\" lineEnd=\"ROUND\"/>";
    keeps_the_track(
        &line("110", "<LineDesc lineWidth=\"0.0\" lineEnd=\"ROUND\"/>"),
        &format!("1 drawn lines without a width we can draw {lost}"),
    );
    keeps_the_track(
        &line("110", "<LineDescRef id=\"NOPE\"/>"),
        &format!("1 lines without a line description we can use {lost}"),
    );
    keeps_the_track(
        &line("?", desc),
        &format!("1 drawn lines and arcs that cannot be read {lost}"),
    );
    keeps_the_track(
        &format!(
            "<Polyline><PolyBegin x=\"110\" y=\"-112\"/><PolyStepSegment x=\"?\" y=\"-112\"/>\
             <PolyStepSegment x=\"112\" y=\"-112\"/>{desc}</Polyline>"
        ),
        &format!("1 drawn polylines with unreadable points {lost}"),
    );
    keeps_the_track(
        "<Contour><Polygon><PolyBegin x=\"110\" y=\"-112\"/><PolyStepSegment x=\"112\" y=\"-112\"/>\
         <PolyStepSegment x=\"112\" y=\"-114\"/></Polygon></Contour>",
        &format!("1 filled areas with an outline that cannot be used {lost}"),
    );
    keeps_the_track(
        "<Pad><Location x=\"120\" y=\"-112\"/></Pad>",
        &format!("1 pads that cannot be read {lost}"),
    );
}

#[test]
fn an_unknown_pin_link_leaves_the_pad_without_an_owner() {
    let base = include_str!("boards/k10-one-resistor.xml");
    let whole = Ipc2581.read(base.as_bytes()).unwrap().board.copper.len();
    let xml = base.replace(
        "componentRef=\"R1\" pin=\"1\"",
        "componentRef=\"R9\" pin=\"1\"",
    );
    assert_ne!(xml, base);
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    assert_eq!(out.board.copper.len(), whole);
    assert!(says(&out, "pad links to a component that is not read"));
}

#[test]
fn an_unusable_drill_record_or_polygon_does_not_refuse_the_board() {
    let base = include_str!("boards/k10-one-track-arc-via.xml");
    let hole = "<Hole name=\"H1\" diameter=\"0.40\"";
    let xml = base.replacen(hole, "<Hole name=\"H1\" diameter=\"0\"", 1);
    assert_ne!(xml, base);
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    assert!(!out
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Via { .. })));
    assert!(out
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Track { .. })));
    assert!(says(&out, "1 drill records that cannot be read"));
    assert!(says(&out, "1 vias without a drill record that can be read"));

    // The padstack's own size is not used, so the via stays.
    let def = "<PadstackHoleDef name=\"PH400000\" diameter=\"0.40\"";
    let xml = base.replacen(def, "<PadstackHoleDef name=\"PH400000\" diameter=\"0\"", 1);
    assert_ne!(xml, base);
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    assert!(out
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Via { .. })));
    assert!(says(
        &out,
        "1 unreadable values of padstack hole definitions"
    ));

    let resistor = include_str!("boards/k10-one-resistor.xml");
    let xml = resistor.replace(
        "<RectCenter width=\"0.90\" height=\"0.950\"/>",
        "<Contour><Polygon><PolyBegin x='0' y='0'/><PolyStepSegment x='1' y='0'/><PolyStepSegment x='0' y='1'/></Polygon></Contour>",
    );
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    assert_eq!(out.board.components.len(), 1);
    assert!(says(
        &out,
        "1 dictionary polygons that are open or cannot be read"
    ));
}

#[test]
fn an_odd_user_shape_or_mask_layer_does_not_refuse_the_board() {
    let base = include_str!("boards/k10-silkscreen.xml");
    let whole = Ipc2581.read(base.as_bytes()).unwrap().board.graphics.len();
    for (from, to, note) in [
        (
            "<FillDesc fillProperty=\"HOLLOW\"/>",
            "<FillDesc/>",
            "drawn shapes without a readable fill",
        ),
        (
            "<LineDesc lineWidth=\"0.150\" lineEnd=\"ROUND\"/>",
            "<LineDesc lineWidth=\"0\" lineEnd=\"ROUND\"/>",
            "drawn outlines without a width we can draw",
        ),
    ] {
        let xml = base.replacen(from, to, 1);
        assert_ne!(xml, base);
        let out = Ipc2581.read(xml.as_bytes()).unwrap();
        assert!(out.board.graphics.len() < whole);
        assert!(!out.board.graphics.is_empty());
        assert!(says(&out, note), "{:?}", out.notes);
    }

    let resistor = include_str!("boards/k10-one-resistor.xml");
    let from = "name=\"F.Mask\" layerFunction=\"SOLDERMASK\" polarity=\"POSITIVE\" side=\"TOP\"";
    let xml = resistor.replace(from, &from.replace("\"TOP\"", "\"ALL\""));
    assert_ne!(xml, resistor);
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    assert_eq!(out.board.components.len(), 1);
    assert!(says(&out, "pads on a layer with no side"));
}

#[test]
fn odd_bom_and_package_records_are_counted() {
    let base = include_str!("boards/k10-one-resistor.xml");
    for (from, to, note) in [
        (
            "quantity=\"1\"",
            "quantity=\"?\"",
            "BOM quantities that cannot be read",
        ),
        (
            "<RefDes name=\"R1\"",
            "<RefDes",
            "BOM RefDes without a name",
        ),
        (
            "textualCharacteristicValue=\"10k\"",
            "",
            "BOM values that cannot be read",
        ),
        ("<Pin number=\"1\"", "<Pin", "package pins without a number"),
    ] {
        let xml = base.replacen(from, to, 1);
        assert_ne!(xml, base);
        let out = Ipc2581.read(xml.as_bytes()).unwrap();
        assert_eq!(out.board.components.len(), 1);
        assert!(says(&out, note), "{:?}", out.notes);
    }
}
