use board_model::{Graphic, InputFormat, Segment, Side};
use eagle_brd::Eagle;

#[test]
fn placements_and_owned_copper() {
    let xml = r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><libraries><library name="L"><packages><package name="P"><wire x1="1" y1="2" x2="3" y2="2" width="0.2" layer="1"/><rectangle x1="1" y1="2" x2="3" y2="4" layer="1"/><polygon layer="1"><vertex x="1" y="2"/><vertex x="3" y="2"/><vertex x="1" y="4"/></polygon></package></packages></library></libraries><elements><element name="U1" library="L" package="P" value="chip" x="10" y="20" rot="MR90"/><element name="U1" library="L" package="absent" value="other" x="2" y="3" rot="R90"/><element name="bad" x="oops"/></elements></board></drawing></eagle>"#;
    let r = Eagle.read(xml.as_bytes()).unwrap();
    assert_eq!(r.board.components.len(), 2);
    let p = &r.board.components[0];
    assert_eq!(
        (&*p.designator, &*p.footprint, &*p.comment),
        ("U1", "P", "chip")
    );
    assert_eq!(
        (p.at.x, p.at.y, p.rotation_deg, p.side),
        (10., 20., 90., Side::Bottom)
    );
    assert!(p.fitted && p.models.is_empty() && !p.models_hidden && p.height.is_none());
    assert_eq!(r.board.components[1].side, Side::Top);
    assert_eq!(r.board.graphics.len(), 3);
    for g in &r.board.graphics {
        let (layer, contour, owner) = match g {
            Graphic::Path {
                layer,
                contour,
                owner,
                ..
            }
            | Graphic::Area {
                layer,
                contour,
                owner,
                ..
            } => (layer, contour, owner),
            _ => panic!("unexpected graphic"),
        };
        assert_eq!(*layer, 1);
        assert_eq!(owner.as_deref(), Some("U1"));
        // R90(1,2)=(-2,1); mirror X=(2,1); translate=(12,21).
        match contour.segments[0] {
            Segment::Line { from, to } => {
                assert!((from.x - 12.).abs() < 0.001 && (from.y - 21.).abs() < 0.001);
                // R90(3,2)=(-2,3), mirror and translate=(12,23).
                assert!((to.x - 12.).abs() < 0.001 && (to.y - 23.).abs() < 0.001);
            }
            _ => panic!("expected line"),
        }
    }
    for text in [
        "missing saved package",
        "1 repeated designators",
        "invalid element",
    ] {
        assert!(r.notes.iter().any(|n| n.message.contains(text)));
    }
}

#[test]
fn public_parts_and_package_copper() {
    use quick_xml::{events::Event, Reader};
    use std::collections::BTreeMap;
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping public parts: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    for row in include_str!("../../../fixtures/eagle/boards.tsv")
        .lines()
        .skip(1)
    {
        let name = row.split('\t').next().unwrap();
        let path = std::path::Path::new(&dir).join(format!("{name}.brd"));
        let Ok(bytes) = std::fs::read(path) else {
            eprintln!("Skipping missing {name}");
            continue;
        };
        let mut reader = Reader::from_reader(bytes.as_slice());
        let mut path = Vec::new();
        let mut library = String::new();
        let mut package = String::new();
        let mut shapes = BTreeMap::<(String, String), Vec<u8>>::new();
        let mut elements = Vec::new();
        loop {
            let event = reader.read_event().unwrap();
            let empty = matches!(&event, Event::Empty(_));
            match event {
                Event::Start(e) | Event::Empty(e) => {
                    let tag = String::from_utf8(e.name().as_ref().to_vec()).unwrap();
                    let attrs: BTreeMap<String, String> = e
                        .attributes()
                        .map(|a| {
                            let a = a.unwrap();
                            (
                                String::from_utf8(a.key.as_ref().to_vec()).unwrap(),
                                a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                    .unwrap()
                                    .into_owned(),
                            )
                        })
                        .collect();
                    let parent = path.last().map(String::as_str);
                    if tag == "library" {
                        library = attrs["name"].clone();
                    }
                    if tag == "package" {
                        package = attrs["name"].clone();
                    }
                    if parent == Some("package")
                        && matches!(tag.as_str(), "wire" | "rectangle" | "polygon" | "circle")
                    {
                        let layer: u8 = attrs["layer"].parse().unwrap();
                        if (1..=16).contains(&layer) {
                            let entry = shapes
                                .entry((library.clone(), package.clone()))
                                .or_default();
                            entry.push(layer);
                            // A polygon with a width is a filled area plus its stroked edge.
                            if tag == "polygon"
                                && attrs
                                    .get("width")
                                    .is_some_and(|w| w.parse::<f64>().unwrap() > 0.0)
                            {
                                entry.push(layer);
                            }
                        }
                    }
                    if tag == "element" && parent == Some("elements") {
                        elements.push(attrs);
                    }
                    // Empty events end at '/>'; Start events do not.
                    if !empty {
                        path.push(tag);
                    }
                }
                Event::End(_) => {
                    path.pop();
                }
                Event::Eof => break,
                _ => {}
            }
        }
        let r = Eagle.read(&bytes).unwrap();
        assert_eq!(r.board.components.len(), elements.len(), "{name}");
        // Omissions are counted, one note per kind: Edge alone has 1176 smashed elements.
        let messages: std::collections::BTreeSet<_> = r.notes.iter().map(|n| &n.message).collect();
        assert_eq!(messages.len(), r.notes.len(), "{name}: repeated notes");
        // Check every part, including top and bottom, rather than only two samples.
        for (p, a) in r.board.components.iter().zip(&elements) {
            assert_eq!(p.designator, a["name"]);
            assert_eq!(p.footprint, a["package"]);
            assert_eq!(p.comment, a["value"]);
            let rotation = a.get("rot").map(String::as_str).unwrap_or("R0");
            let bottom = rotation.starts_with('M');
            let angle: f64 = rotation
                .trim_start_matches('M')
                .trim_start_matches('R')
                .parse()
                .unwrap();
            // Eagle turns, then mirrors X; the model turns a bottom part, then flips y:
            // the same frame at 180 - angle.
            let expected = if bottom {
                (180.0 - angle).rem_euclid(360.0)
            } else {
                angle
            };
            assert!((p.rotation_deg - expected).abs() < 0.001);
            assert_eq!(p.side, if bottom { Side::Bottom } else { Side::Top });
            for (actual, key) in [(p.at.x, "x"), (p.at.y, "y")] {
                assert!((actual - a[key].parse::<f64>().unwrap()).abs() < 0.001);
            }
        }
        let expected: usize = elements
            .iter()
            .map(|a| {
                shapes
                    .get(&(a["library"].clone(), a["package"].clone()))
                    .map_or(0, Vec::len)
            })
            .sum();
        // Package copper only: silkscreen graphics are checked in tests/silk.rs.
        let copper = r
            .board
            .graphics
            .iter()
            .filter(|g| match g {
                Graphic::Path { layer, .. }
                | Graphic::Area { layer, .. }
                | Graphic::Line { layer, .. }
                | Graphic::Arc { layer, .. } => {
                    r.board.layers[*layer].kind == board_model::LayerKind::Copper
                }
            })
            .count();
        assert_eq!(copper, expected, "{name}");
    }
}
