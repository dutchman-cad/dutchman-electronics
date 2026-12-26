use board_model::{
    CopperItem, Graphic, Hole, InputFormat, MarkedItem, PadShape, Segment, Severity, Side,
};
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

/// A long pad is as high as its diameter and longer along its own x axis by the
/// psElongationLong rule, 100% when the rule is missing or unreadable (Fusion's 3D export of
/// f04-tht draws a long pad 2 x its diameter).
#[test]
fn long_pads_are_ovals_elongated_by_the_rule() {
    let read = |rule: &str| {
        let xml = format!(
            r#"<eagle version="9"><drawing><layers/><board><designrules>{rule}</designrules><libraries><library name="L"><packages><package name="P"><pad name="1" x="1" y="0" drill="0.5" diameter="1" shape="long"/></package></packages></library></libraries><elements><element name="J1" library="L" package="P" x="10" y="20" rot="R90"/></elements></board></drawing></eagle>"#
        );
        Eagle.read(xml.as_bytes()).unwrap()
    };
    for (rule, length) in [
        ("", 2.0),
        (r#"<param name="psElongationLong" value="100"/>"#, 2.0),
        (r#"<param name="psElongationLong" value="50"/>"#, 1.5),
        (r#"<param name="psElongationLong" value="oops"/>"#, 2.0),
    ] {
        let r = read(rule);
        let pads: Vec<_> = r
            .board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Pad {
                    at,
                    shape,
                    size_x,
                    size_y,
                    rotation_deg,
                    hole,
                    plated,
                    ..
                } => Some((*at, *shape, *size_x, *size_y, *rotation_deg, *hole, *plated)),
                _ => None,
            })
            .collect();
        assert_eq!(pads.len(), 1, "{rule}");
        let (at, shape, sx, sy, rot, hole, plated) = pads.first().copied().unwrap();
        // R90 turns (1, 0) to (0, 1): the pad sits at (10, 21).
        assert!((at.x - 10.0).abs() < 0.001 && (at.y - 21.0).abs() < 0.001);
        assert_eq!(shape, PadShape::Oval);
        assert!(
            (sx - length).abs() < 1e-9 && (sy - 1.0).abs() < 1e-9,
            "{rule}"
        );
        assert!((rot - 90.0).abs() < 1e-9);
        assert_eq!(hole, Some(Hole::Round { diameter: 0.5 }));
        assert!(plated);
        assert!(!r
            .notes
            .iter()
            .any(|n| n.message.contains("unsupported pad shape")));
    }
}

#[test]
fn libraries_of_one_name_are_told_apart_by_urn() {
    // Two libraries named L, one local and one with a URN, each holding a package P whose one
    // pad sits at a different x: 1 in the local copy, 2 in the managed one. U1 names the local
    // library, U2 the managed one by its URN, both placed at (10, 20) unturned.
    let xml = r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><libraries><library name="L"><packages><package name="P"><pad name="1" x="1" y="0" drill="0.5" diameter="1"/></package></packages></library><library name="L" urn="urn:adsk.eagle:library:2"><packages><package name="P"><pad name="1" x="2" y="0" drill="0.5" diameter="1"/></package></packages></library></libraries><elements><element name="U1" library="L" package="P" x="10" y="20"/><element name="U2" library="L" library_urn="urn:adsk.eagle:library:2" package="P" x="10" y="20"/></elements></board></drawing></eagle>"#;
    let r = Eagle.read(xml.as_bytes()).unwrap();
    let mut xs: Vec<f64> = r
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Pad { at, .. } => Some(at.x),
            _ => None,
        })
        .collect();
    // A through pad may be drawn once per copper layer; its place is what matters here.
    xs.sort_by(f64::total_cmp);
    xs.dedup_by(|a, b| (*a - *b).abs() < 0.001);
    assert_eq!(xs.len(), 2, "{:?}", r.notes);
    assert!((xs[0] - 11.0).abs() < 0.001, "{xs:?}");
    assert!((xs[1] - 12.0).abs() < 0.001, "{xs:?}");
    assert!(
        !r.notes
            .iter()
            .any(|n| n.message.contains("library_urn")
                || n.message.contains("missing saved package")),
        "{:?}",
        r.notes
    );
}

/// One part with these attributes, in the parts `R1` of a board of one layer.
fn part_with(attributes: &str) -> String {
    format!(
        r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/></layers><board><libraries><library name="L"><packages><package name="P"/></packages></library></libraries><elements><element name="R1" library="L" package="P" value="10k" x="1" y="2" smashed="yes">{attributes}</element></elements></board></drawing></eagle>"#
    )
}

fn attribute(name: &str, value: &str) -> String {
    format!(
        r#"<attribute name="{name}" value="{value}" x="1" y="2" size="1" layer="27" display="off"/>"#
    )
}

#[test]
fn part_attributes_become_the_parts_fields() {
    let attributes = [
        attribute("MPN", "X-1"),
        attribute("VENDOR", ""),
        attribute("DATASHEET", "a &amp; b"),
        attribute("Mpn", "other case"),
        attribute("NAME", "R1"),
        attribute("VALUE", "10k"),
    ]
    .concat();
    let r = Eagle.read(part_with(&attributes).as_bytes()).unwrap();
    let fields: Vec<(&str, &str)> = r.board.components[0]
        .properties
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    assert_eq!(
        fields,
        [
            ("DATASHEET", "a & b"),
            ("MPN", "X-1"),
            ("Mpn", "other case"),
            ("VENDOR", ""),
        ]
    );
    assert!(r.board.texts.is_empty(), "{:?}", r.board.texts);
    assert!(
        !r.notes.iter().any(|n| n.message.contains("part field")),
        "{:?}",
        r.notes
    );
}

#[test]
fn a_repeated_attribute_name_takes_a_number() {
    let attributes = [
        attribute("MPN", "a"),
        attribute("MPN_2", "b"),
        attribute("MPN", "c"),
        // Said twice with one value: one field.
        attribute("MPN", "a"),
    ]
    .concat();
    let r = Eagle.read(part_with(&attributes).as_bytes()).unwrap();
    let fields = &r.board.components[0].properties;
    assert_eq!(fields.len(), 3, "{fields:?}");
    assert_eq!(fields["MPN"], "a");
    assert_eq!(fields["MPN_2"], "b");
    assert_eq!(fields["MPN_3"], "c");
    assert!(r
        .notes
        .iter()
        .any(|n| n.message.starts_with("1 part field(s) numbered")));
}

#[test]
fn attributes_past_the_limits_are_counted() {
    let mut attributes: String = (0..258)
        .map(|i| attribute(&format!("A{i:03}"), "v"))
        .collect();
    attributes.push_str(&attribute("", "no name"));
    attributes.push_str(&attribute(&"N".repeat(257), "long name"));
    let r = Eagle.read(part_with(&attributes).as_bytes()).unwrap();
    assert_eq!(r.board.components[0].properties.len(), 256);
    assert!(r
        .notes
        .iter()
        .any(|n| n.message.starts_with("4 part field(s) omitted")));
}

/// A shown attribute is its silkscreen text, once, and the field holds its value.
#[test]
fn a_shown_attribute_is_one_text_and_one_field() {
    let shown = r#"<attribute name="MPN" value="X-1" x="1" y="2" size="1" layer="21"/>"#;
    let r = Eagle.read(part_with(shown).as_bytes()).unwrap();
    assert_eq!(r.board.components[0].properties["MPN"], "X-1");
    let texts: Vec<&str> = r.board.texts.iter().map(|t| t.content.as_str()).collect();
    assert_eq!(texts, ["X-1"]);
}

/// A circle on copper in a package is copper, and a polygon that only cuts out a pour is not.
#[test]
fn package_circles_are_read_and_cutouts_are_not_copper() {
    let plain = concat!(
        r#"<polygon width="0" layer="1" pour="cutout"><vertex x="30" y="2"/>"#,
        r#"<vertex x="32" y="2"/><vertex x="30" y="4"/></polygon>"#,
    );
    let library = concat!(
        r#"<library name="L"><packages><package name="P">"#,
        r#"<circle x="1" y="2" radius="0.5" width="0.2" layer="1"/>"#,
        r#"<polygon width="0" layer="1" pour="cutout"><vertex x="1" y="2"/>"#,
        r#"<vertex x="3" y="2"/><vertex x="1" y="4"/></polygon>"#,
        r#"</package></packages></library>"#,
    );
    let element =
        r#"<element name="U1" library="L" package="P" value="v" x="10" y="20" rot="MR90"/>"#;
    let xml = include_str!("boards/fusion/f02-track-via/f02-track-via.brd")
        .replacen("<plain>", &format!("<plain>{plain}"), 1)
        .replacen("<libraries>", &format!("<libraries>{library}"), 1)
        .replacen("<elements>", &format!("<elements>{element}"), 1);
    let r = Eagle.read(xml.as_bytes()).unwrap();
    let [Graphic::Path { layer, owner, .. }] = r.board.graphics.as_slice() else {
        panic!("{:?}", r.board.graphics);
    };
    // The part is mirrored, so its copper is on the bottom.
    assert_eq!(r.board.layers[*layer].side, Some(Side::Bottom));
    assert_eq!(owner.as_deref(), Some("U1"));
    for text in [
        "cut out a pour omitted",
        "polygons omitted that cut out a pour",
    ] {
        assert!(r.notes.iter().any(|n| n.message.contains(text)), "{text}");
    }
}

/// `locked="yes"` locks the part. Any other value but `no` is one we do not know.
#[test]
fn a_locked_element_is_a_locked_part() {
    let element = |name: &str, locked: &str| {
        format!(r#"<element name="{name}" library="L" package="P" x="1" y="2"{locked}/>"#)
    };
    let xml = format!(
        concat!(
            r#"<eagle version="9"><drawing><layers>"#,
            r#"<layer number="1" name="Top" active="yes"/></layers><board><libraries>"#,
            r#"<library name="L"><packages><package name="P"/></packages></library>"#,
            r#"</libraries><elements><element name="bad" x="oops" locked="yes"/>{}{}{}{}"#,
            r#"</elements></board></drawing></eagle>"#
        ),
        element("U1", ""),
        element("U2", r#" locked="yes""#),
        element("U3", r#" locked="no""#),
        element("U4", r#" locked="maybe""#),
    );
    let r = Eagle.read(xml.as_bytes()).unwrap();
    assert_eq!(r.board.components[1].designator, "U2");
    let locked: Vec<_> = r.board.marks.locked.iter().copied().collect();
    assert_eq!(locked, [MarkedItem::Part(1)]);
    // An output without marks loses the lock and says so; one with marks leaves the note out.
    let lost = "1 locked flag(s) (editor state is not retained)";
    assert!(r.notes.iter().any(|n| n.message == lost));
    assert!(r.board.marks.read_notes.contains(lost));
    // Only the value we do not know.
    assert!(r
        .notes
        .iter()
        .any(|n| n.message == "1 element locked attributes not interpreted"));
}

/// We draw a hatched polygon of no signal solid, and say where and what it should be.
#[test]
fn a_hatched_polygon_of_no_signal_is_noted() {
    let plain = concat!(
        r#"<polygon width="0.2" layer="1" pour="hatch" spacing="1"><vertex x="30" y="2"/>"#,
        r#"<vertex x="32" y="2"/><vertex x="30" y="4"/></polygon>"#,
    );
    // The one on layer 2, which the board does not have, is not drawn, so it is not counted here.
    let library = concat!(
        r#"<library name="L"><packages><package name="P">"#,
        r#"<polygon width="0.127" layer="1" pour="hatch"><vertex x="1" y="2"/>"#,
        r#"<vertex x="3" y="2"/><vertex x="1" y="4"/></polygon>"#,
        r#"<polygon width="0.127" layer="2" pour="hatch"><vertex x="1" y="2"/>"#,
        r#"<vertex x="3" y="2"/><vertex x="1" y="4"/></polygon>"#,
        r#"</package></packages></library>"#,
    );
    let element =
        r#"<element name="U1" library="L" package="P" value="v" x="10" y="20" rot="MR90"/>"#;
    let read = |plain: &str| {
        let xml = include_str!("boards/fusion/f02-track-via/f02-track-via.brd")
            .replacen("<plain>", &format!("<plain>{plain}"), 1)
            .replacen("<libraries>", &format!("<libraries>{library}"), 1)
            .replacen("<elements>", &format!("<elements>{element}"), 1);
        let r = Eagle.read(xml.as_bytes()).unwrap();
        let mut found: Vec<_> = r
            .notes
            .into_iter()
            .filter(|n| n.message.contains("hatched copper polygon(s)"))
            .collect();
        assert_eq!(found.len(), 1, "{found:?}");
        found.remove(0)
    };
    let note = read(plain);
    assert_eq!(note.severity, Severity::Warning);
    let text = &note.message;
    assert!(
        text.starts_with("2 hatched copper polygon(s) of no signal drawn solid"),
        "{text}"
    );
    // R90(1,2)=(-2,1), R90(3,2)=(-2,3), and R90(1,4)=(-4,1); mirror X, then move by (10,20).
    assert!(
        text.ends_with(concat!(
            "a drawing of the board on layer 1 (Top), corners from x 30 to 32 and y 2 to 4 mm ",
            "(line width 0.2 mm, spacing 1 mm); U1 on layer 16 (Bottom), corners from x 12 to 14 ",
            "and y 21 to 23 mm (line width 0.127 mm, spacing not stated)",
        )),
        "{text}"
    );
    // Ten are named, the others counted.
    let text = read(&plain.repeat(12)).message;
    assert!(text.starts_with("13 hatched"), "{text}");
    assert!(text.ends_with("spacing 1 mm); and 3 more"), "{text}");
}

#[test]
fn a_package_legend_belongs_to_its_own_part() {
    // Two parts of one name at different places, and one that cannot be placed before them.
    let element =
        |x: u8| format!(r#"<element name="U1" library="L" package="P" value="v" x="{x}" y="20"/>"#);
    let xml = format!(
        concat!(
            r#"<eagle version="9"><drawing><layers>"#,
            r#"<layer number="1" name="Top" active="yes"/></layers><board><libraries>"#,
            r#"<library name="L"><packages><package name="P">"#,
            r#"<wire x1="-1" y1="0" x2="1" y2="0" width="0.2" layer="21"/>"#,
            r#"<text x="0" y="1" size="1" layer="25">&gt;NAME</text></package></packages></library>"#,
            r#"</libraries><elements><element name="bad" x="oops"/>{}{}</elements></board>"#,
            r#"</drawing></eagle>"#
        ),
        element(10),
        element(30)
    );
    let board = Eagle.read(xml.as_bytes()).unwrap().board;
    assert_eq!(board.graphics.len(), 2);
    for g in &board.graphics {
        assert!(matches!(g, Graphic::Path { owner: Some(o), .. } if o == "U1"));
    }
    let texts: Vec<_> = board.texts.iter().map(|t| (t.at.x, t.component)).collect();
    assert_eq!(texts.len(), 2);
    for ((x, owner), (want, part)) in texts.iter().zip([(9.94336, 0), (29.94336, 1)]) {
        assert!((x - want).abs() < 0.001);
        assert_eq!(*owner, Some(part));
    }
}
