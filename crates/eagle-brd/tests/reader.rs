use board_model::{Detection, InputFormat, Segment};
use eagle_brd::Eagle;
fn xml(plain: &str) -> String {
    format!(
        "<eagle version=\"9.6.2\"><drawing><board><plain>{plain}</plain></board></drawing></eagle>"
    )
}
#[test]
fn hostile_and_incomplete() {
    for s in [
        "binary",
        "<eagle version=\"9\"><drawing/></eagle>",
        "<!DOCTYPE eagle [<!ENTITY a 'x'>]><eagle/>",
        "<eagle version=\"10\"/>",
        "<eagle version=\"9\"><drawing><board>",
    ] {
        assert!(Eagle.read(s.as_bytes()).is_err(), "{s}");
    }
    let deep = format!(
        "<eagle version=\"9\">{}{}",
        "<x>".repeat(65),
        "</x>".repeat(65)
    );
    assert!(Eagle.read(deep.as_bytes()).is_err());
    assert_eq!(Eagle.detect(xml("").as_bytes(), None), Detection::Yes);
    assert_eq!(Eagle.detect(b"binary", Some("brd")), Detection::MaybeByName);
    assert_eq!(Eagle.detect(b"<library/>", None), Detection::No);
}
#[test]
fn open_and_zero_length_are_noted() {
    for s in [
        "<wire x1=\"0\" y1=\"0\" x2=\"1\" y2=\"0\" layer=\"20\"/>",
        "<wire x1=\"0\" y1=\"0\" x2=\"0\" y2=\"0\" layer=\"20\" curve=\"90\"/>",
    ] {
        let r = Eagle.read(xml(s).as_bytes()).unwrap();
        assert!(r.board.outline.outer.segments.is_empty());
        assert!(r.notes.iter().any(|n| n.message.contains("unreadable")));
    }
}
#[test]
fn square_and_cutout() {
    let mut wires = String::new();
    for (lo, hi) in [(0, 10), (2, 3)] {
        for (x, y, u, v) in [
            (lo, lo, hi, lo),
            (hi, lo, hi, hi),
            (hi, hi, lo, hi),
            (lo, hi, lo, lo),
        ] {
            wires += &format!("<wire layer=\"20\" x1=\"{x}\" y1=\"{y}\" x2=\"{u}\" y2=\"{v}\"/>");
        }
    }
    let r = Eagle.read(xml(&wires).as_bytes()).unwrap();
    assert_eq!(r.board.outline.outer.segments.len(), 4);
    assert_eq!(r.board.outline.cutouts.len(), 1);
    assert_eq!(r.board.thickness, Some(1.6));
}
fn endpoints(s: &Segment) -> ((f64, f64), (f64, f64)) {
    match s {
        Segment::Line { from, to } => ((from.x, from.y), (to.x, to.y)),
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => {
            let p = |a: f64| {
                (
                    center.x + radius * a.to_radians().cos(),
                    center.y + radius * a.to_radians().sin(),
                )
            };
            (p(*start_deg), p(*end_deg))
        }
    }
}
#[test]
fn public_boards() {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping public Eagle boards: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    for line in include_str!("../../../fixtures/eagle/boards.tsv")
        .lines()
        .skip(1)
    {
        let name = line.split('\t').next().unwrap();
        let path = std::path::Path::new(&dir).join(format!("{name}.brd"));
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("Skipping missing {}", path.display());
            continue;
        };
        let r = Eagle.read(&bytes).unwrap();
        let edges = &r.board.outline.outer.segments;
        assert!(!edges.is_empty(), "{name}");
        for (a, b) in edges.iter().zip(edges.iter().cycle().skip(1)) {
            let (_, a) = endpoints(a);
            let (b, _) = endpoints(b);
            assert!((a.0 - b.0).hypot(a.1 - b.1) <= 0.001, "{name}");
        }
        let expected = if [
            "Artemis",
            "MicroMod_Processor_Board-ESP32",
            "RedBot",
            "Edge",
        ]
        .contains(&name)
        {
            4
        } else {
            2
        };
        let stacked = r
            .board
            .layers
            .iter()
            .filter(|l| l.position.is_some())
            .count();
        assert_eq!(stacked, expected, "{name}");
        // Independent lexical pass: the endpoints of all Dimension wires bound the non-panel boards.
        if name != "Edge" {
            let text = std::str::from_utf8(&bytes).unwrap();
            let plain = text
                .split("<plain>")
                .nth(1)
                .unwrap()
                .split("</plain>")
                .next()
                .unwrap();
            let mut expected = (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            );
            for wire in plain.split("<wire ").skip(1) {
                let wire = wire.split("/>").next().unwrap();
                if !wire.contains("layer=\"20\"") {
                    continue;
                }
                for (x, y) in [("x1", "y1"), ("x2", "y2")] {
                    let value = |k: &str| {
                        wire.split(&format!("{k}=\""))
                            .nth(1)
                            .unwrap()
                            .split('"')
                            .next()
                            .unwrap()
                            .parse::<f64>()
                            .unwrap()
                    };
                    let (x, y) = (value(x), value(y));
                    expected.0 = expected.0.min(x);
                    expected.1 = expected.1.min(y);
                    expected.2 = expected.2.max(x);
                    expected.3 = expected.3.max(y);
                }
            }
            let mut actual = (
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            );
            for s in edges {
                for (x, y) in [endpoints(s).0, endpoints(s).1] {
                    actual.0 = actual.0.min(x);
                    actual.1 = actual.1.min(y);
                    actual.2 = actual.2.max(x);
                    actual.3 = actual.3.max(y);
                }
            }
            for (a, b) in [actual.0, actual.1, actual.2, actual.3]
                .into_iter()
                .zip([expected.0, expected.1, expected.2, expected.3])
            {
                assert!((a - b).abs() < 0.001, "{name}: {actual:?} {expected:?}");
            }
        } else {
            assert!(r.notes.iter().any(|n| n.message.contains("panel")));
        }
    }
}

#[test]
fn arc_sign_and_thickness() {
    let plain = "<wire layer=\"20\" x1=\"0\" y1=\"0\" x2=\"2\" y2=\"0\" curve=\"180\"/><wire layer=\"20\" x1=\"2\" y1=\"0\" x2=\"0\" y2=\"0\"/>";
    let r = Eagle.read(xml(plain).as_bytes()).unwrap();
    assert!(r.board.outline.outer.segments.iter().any(|s| match s {
        Segment::Arc {
            center,
            radius,
            clockwise,
            ..
        } =>
            center.x.abs() < 1.001
                && center.y.abs() < 0.001
                && (*radius - 1.0).abs() < 0.001
                && !*clockwise,
        _ => false,
    })); // Positive source sweep preserves the lower semicircle.
}

#[test]
fn attribute_and_encoding_limits() {
    let huge = format!("<eagle version=\"9\" value=\"{}\"/>", "x".repeat(65_537));
    let attrs = (0..129).map(|i| format!(" k{i}=\"x\"")).collect::<String>();
    for text in [
        huge,
        format!("<eagle version=\"9\"{attrs}/>"),
        format!("<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>{}", xml("")),
        format!("{}{}", xml(""), xml("")),
        xml("&unknown;"),
    ] {
        assert!(Eagle.read(text.as_bytes()).is_err());
    }
}

#[test]
fn layer_setup_sets_the_copper_stack() {
    // Layer 2 is marked active but the stack is two layers; layer 16 is inactive but stacked.
    let text = "<eagle version=\"9.6.2\"><drawing><layers>\
        <layer number=\"1\" name=\"Top\" active=\"yes\"/>\
        <layer number=\"2\" name=\"Route2\" active=\"yes\"/>\
        <layer number=\"16\" name=\"Bottom\" active=\"no\"/></layers>\
        <board><plain/><designrules name=\"x\">\
        <param name=\"layerSetup\" value=\"(1*16)\"/>\
        <param name=\"mtCopper\" value=\"0.035mm 0.035mm 0.035mm 0.035mm 0.035mm 0.035mm 0.035mm 0.035mm 0.035mm 0.035mm 0.035mm 0.035mm 0.035mm 0.035mm 0.035mm 0.035mm\"/>\
        <param name=\"mtIsolate\" value=\"1.5mm 0.15mm 0.2mm 0.15mm 0.2mm 0.15mm 0.2mm 0.15mm 0.2mm 0.15mm 0.2mm 0.15mm 0.2mm 0.15mm 0.2mm\"/>\
        </designrules></board></drawing></eagle>";
    let r = Eagle.read(text.as_bytes()).unwrap();
    let names: Vec<&str> = board_model::copper_stack(&r.board.layers)
        .iter()
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(names, ["Top", "Bottom"]);
    // The declared but unstacked copper layer is still listed, outside the stack.
    assert!(r
        .board
        .layers
        .iter()
        .any(|l| l.name == "Route2" && l.position.is_none()));
    assert!((r.board.thickness.unwrap() - 1.57).abs() < 0.001);
    assert!(r.notes.iter().any(|n| n.message.contains("layerSetup")));
}

#[test]
fn cdata_is_read() {
    let r = Eagle
        .read(xml("<text layer=\"21\"><![CDATA[A & B]]></text>").as_bytes())
        .unwrap();
    assert!(r.notes.iter().any(|n| n.message.contains("text")));
}

/// SparkFun publishes the Pro Micro as 1.3 by 0.7 inches (33.02 by 17.78 mm):
/// <https://learn.sparkfun.com/tutorials/qwiic-pro-micro-usb-c-atmega32u4-hookup-guide/hardware-overview>.
#[test]
fn pro_micro_matches_its_published_size() {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping Pro Micro: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    let Ok(bytes) = std::fs::read(std::path::Path::new(&dir).join("Pro_Micro.brd")) else {
        eprintln!("Skipping missing Pro_Micro.brd");
        return;
    };
    let r = Eagle.read(&bytes).unwrap();
    let (mut lo, mut hi) = ((f64::MAX, f64::MAX), (f64::MIN, f64::MIN));
    for s in &r.board.outline.outer.segments {
        for (x, y) in [endpoints(s).0, endpoints(s).1] {
            lo = (lo.0.min(x), lo.1.min(y));
            hi = (hi.0.max(x), hi.1.max(y));
        }
    }
    assert!((hi.0 - lo.0 - 17.78).abs() < 0.001, "{lo:?} {hi:?}");
    assert!((hi.1 - lo.1 - 33.02).abs() < 0.001, "{lo:?} {hi:?}");
}

#[test]
fn a_repeated_wire_is_read_once() {
    let mut wires = String::new();
    for (x, y, u, v) in [
        (0, 0, 10, 0),
        (10, 0, 10, 10),
        (10, 10, 0, 10),
        (0, 10, 0, 0),
    ] {
        wires += &format!("<wire layer=\"20\" x1=\"{x}\" y1=\"{y}\" x2=\"{u}\" y2=\"{v}\"/>");
    }
    wires += "<wire layer=\"20\" x1=\"10\" y1=\"10\" x2=\"0\" y2=\"10\"/>";
    let r = Eagle.read(xml(&wires).as_bytes()).unwrap();
    assert_eq!(r.board.outline.outer.segments.len(), 4);
    assert!(r.notes.iter().any(|n| n.message.contains("1 repeated")));
}

#[test]
fn dimension_reference_points_are_noted() {
    // Saved points from the first dimension in pinned Artemis.brd (boards.tsv).
    // These are file observations, not independently measured dimension values.
    let dimension = r#"<dimension x1="0.4" y1="0.4" x2="0.4" y2="9.6" x3="-1.5" y3="5" textsize="0.5" textratio="15" layer="50" dtype="vertical" width="0.05"/>"#;
    let result = Eagle.read(xml(&dimension.repeat(2)).as_bytes()).unwrap();
    let notes: Vec<_> = result
        .notes
        .iter()
        .filter(|n| n.message.contains("dimension annotation"))
        .collect();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].severity, board_model::Severity::Dropped);
    assert!(notes[0]
        .message
        .starts_with("2 occurrences: 1 dimension annotation on layer 50"));
    let points = notes[0]
        .message
        .split('[')
        .nth(1)
        .unwrap()
        .split(']')
        .next()
        .unwrap();
    for (saved, expected) in points.split(',').zip([0.4, 0.4, 0.4, 9.6, -1.5, 5.0]) {
        assert!((saved.trim().parse::<f64>().unwrap() - expected).abs() <= 0.001);
    }
    for bad in [
        dimension.replace("9.6", "NaN"),
        dimension.replace(" x3=\"-1.5\"", ""),
    ] {
        assert!(Eagle.read(xml(&bad).as_bytes()).is_err());
    }
}

/// A name of 60,000 letters is stated once in the file, and each object would keep a copy.
#[test]
fn one_long_name_is_not_copied_without_end() {
    let long = "N".repeat(60_000);
    let board = |net: &str, library: &str, part: &str, text: &str, parts: usize, each: usize| {
        let wires = r#"<wire x1="0" y1="0" x2="1" y2="0" width="0.2" layer="1"/>"#.repeat(each);
        let shapes: String = (0..each)
            .map(|i| format!(r#"<smd name="{i}" x="{i}" y="0" dx="0.5" dy="0.5" layer="1"/>"#))
            .collect();
        let elements: String = (0..parts)
            .map(|i| {
                format!(
                    r#"<element name="{part}{i}" library="{library}" package="P" x="0" y="{i}"/>"#
                )
            })
            .collect();
        format!(
            r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><libraries><library name="{library}"><packages><package name="P">{shapes}<text x="0" y="0" size="1" layer="21">{text}</text></package></packages></library></libraries><elements>{elements}</elements><signals><signal name="{net}">{wires}</signal></signals></board></drawing></eagle>"#
        )
    };
    for (what, xml) in [
        ("net", board(&long, "L", "U", "T", 1, 1_200)),
        ("library", board("N", &long, "U", "T", 1, 1_200)),
        ("part", board("N", "L", &long, "T", 1, 1_200)),
        ("text", board("N", "L", "U", &long, 1_200, 1)),
    ] {
        match Eagle.read(xml.as_bytes()) {
            Err(board_model::ReadError::Invalid(why)) => {
                assert!(why.contains("names are too long"), "{what}: {why}");
            }
            other => panic!("{what}: {:?}", other.map(|r| r.board.copper.len())),
        }
    }
    // A few objects may have such names, and thousands may have ordinary ones.
    for xml in [
        board(&long, &long, &long, &long, 2, 10),
        board("GND", "Library", "U", "T", 2, 1_200),
    ] {
        assert!(Eagle.read(xml.as_bytes()).is_ok());
    }
}
