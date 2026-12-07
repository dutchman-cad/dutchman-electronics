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
        assert_eq!(r.board.layers.len(), expected, "{name}");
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
