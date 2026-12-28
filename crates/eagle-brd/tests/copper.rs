use board_model::{CopperItem, InputFormat, PadShape, Severity};
use eagle_brd::Eagle;
fn xml(body: &str) -> String {
    format!(
        r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board>{body}</board></drawing></eagle>"#
    )
}
#[test]
fn tracks_and_omissions() {
    let s = xml(
        r#"<signals><signal name="GND"><wire x1="0" y1="0" x2="2" y2="0" width="0.2" layer="1"/><wire x1="0" y1="0" x2="2" y2="0" width="0.3" layer="16" curve="-180"/><wire layer="2"/></signal></signals>"#,
    );
    let r = Eagle.read(s.as_bytes()).unwrap();
    assert_eq!(r.board.copper.len(), 2);
    assert!(matches!(
        r.board.copper[0],
        CopperItem::Track { width: 0.2, .. }
    ));
    assert!(matches!(
        r.board.copper[1],
        CopperItem::TrackArc { radius: 1.0, .. }
    ));
    assert!(r
        .notes
        .iter()
        .any(|n| n.message.contains("unstacked/noncopper layer 2")));
}
#[test]
fn placed_pads_and_missing_package() {
    let s = xml(
        r#"<libraries><library name="L"><packages><package name="P"><smd name="1" x="2" y="1" dx="2" dy="1" layer="1" roundness="30" rot="R90"/><pad name="2" x="0" y="0" drill="0.8" diameter="1.6"/><pad name="3" x="1" y="0" drill="0.8" diameter="1.6" shape="octagon"/></package></packages></library></libraries><elements><element name="U1" library="L" package="P" x="10" y="20" rot="R90"/><element name="U2" library="L" package="P" x="10" y="20" rot="MR90"/><element name="U3" library="L" package="missing" x="0" y="0"/></elements>"#,
    );
    let r = Eagle.read(s.as_bytes()).unwrap();
    assert_eq!(r.board.copper.len(), 6);
    // U2 is MR90: (2,1) turned 90 degrees is (-1,2), mirrored (1,2), at (10,20) gives (11,22).
    for (i, x, y, layer) in [(0, 9.0, 22.0, 0), (3, 11.0, 22.0, 1)] {
        match &r.board.copper[i] {
            CopperItem::Pad {
                at,
                layer: l,
                shape: PadShape::RoundedRectangle { radius_ratio },
                ..
            } => {
                assert!((at.x - x).abs() < 0.001 && (at.y - y).abs() < 0.001);
                assert_eq!(*l, layer);
                assert_eq!(*radius_ratio, 0.15);
            }
            _ => panic!("expected SMD"),
        }
    }
    assert!(matches!(r.board.copper[2], CopperItem::PolygonPad { .. }));
    // Through pads are one pad each, on the layer that stands for all copper. The SMD pads on
    // both sides (U2 is mirrored) add a paste layer per side.
    assert_eq!(r.board.layers.len(), 5);
    let all = r
        .board
        .layers
        .iter()
        .position(|l| l.name == "all copper layers")
        .unwrap();
    assert!(matches!(
        r.board.copper[1],
        CopperItem::Pad { layer, .. } if layer == all
    ));
    assert!(r
        .notes
        .iter()
        .any(|n| n.message.contains("missing saved package")));
}
#[test]
fn hostile_copper() {
    let s = xml(&format!(
        "<signals><signal name=\"x\">{}</signal></signals>",
        "<wire layer=\"1\"/>".repeat(200_001)
    ));
    assert!(Eagle.read(s.as_bytes()).is_err());
    let s = xml(
        r#"<signals><signal name="x"><wire layer="1" x1="0" y1="0" x2="NaN" y2="0" width="1"/></signal></signals>"#,
    );
    assert!(Eagle.read(s.as_bytes()).is_err());
}
// Independent streaming pass counts signal wires and saved package pads; it does
// not call any of the reader's attribute, layer or placement helpers.
#[test]
fn public_copper() {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping public copper: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    for (name, checks) in [
        // OpenLog C4: (14.0462,8.509) + R270*(-.85,0) = (14.0462,9.359).
        // R2: (1.27,8.255) + R90*(-.85,0) = (1.27,7.405).
        ("OpenLog", [("C4", 14.0462, 9.359), ("R2", 1.27, 7.405)]),
        // C4: (19.05,41.91)+(-.85,0). D1: (12.7,41.91)+R180*(.877,0).
        (
            "Qwiic_Joystick",
            [("C4", 18.2, 41.91), ("D1", 11.823, 41.91)],
        ),
        // U2 exposed pad is local (0,0). C1: (8.89,12.7)+R90*(-.5,0).
        ("Lipo_Fuel_Gauge", [("U2", 5.08, 7.62), ("C1", 8.89, 12.2)]),
    ] {
        let path = std::path::Path::new(&dir).join(format!("{name}.brd"));
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("Skipping missing {}", path.display());
            continue;
        };
        let mut reader = quick_xml::Reader::from_reader(bytes.as_slice());
        let mut package = String::new();
        let mut library = String::new();
        let mut packages = std::collections::BTreeMap::<(String, String), (usize, usize)>::new();
        let mut placed = Vec::new();
        let mut signal = false;
        let mut tracks = 0;
        loop {
            use quick_xml::events::Event;
            match reader.read_event().unwrap() {
                Event::Start(e) | Event::Empty(e) => {
                    let a: std::collections::BTreeMap<_, _> = e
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
                    match e.name().as_ref() {
                        b"library" => library = a["name"].clone(),
                        b"package" => package = a["name"].clone(),
                        b"smd" => {
                            packages
                                .entry((library.clone(), package.clone()))
                                .or_default()
                                .0 += 1
                        }
                        b"pad" => {
                            packages
                                .entry((library.clone(), package.clone()))
                                .or_default()
                                .1 += 1
                        }
                        b"element" => placed.push((a["library"].clone(), a["package"].clone())),
                        b"signal" => signal = true,
                        b"wire"
                            if signal
                                && matches!(
                                    a.get("layer").map(String::as_str),
                                    Some("1" | "16")
                                ) =>
                        {
                            tracks += 1
                        }
                        _ => {}
                    }
                }
                Event::End(e) if e.name().as_ref() == b"signal" => signal = false,
                Event::Eof => break,
                _ => {}
            }
        }
        let r = Eagle.read(&bytes).unwrap();
        assert_eq!(
            r.board
                .copper
                .iter()
                .filter(|c| matches!(c, CopperItem::Track { .. } | CopperItem::TrackArc { .. }))
                .count(),
            tracks,
            "{name}"
        );
        let expected: usize = placed
            .iter()
            .map(|k| packages.get(k).map(|(s, p)| s + p).unwrap_or(0))
            .sum();
        assert_eq!(
            r.board
                .copper
                .iter()
                .filter(|c| matches!(c, CopperItem::Pad { size_x, hole, plated, .. }
                        if *size_x > 0.0 && (hole.is_none() || *plated))
                    || matches!(c, CopperItem::PolygonPad { .. }))
                .count(),
            expected,
            "{name}: one item per placed pad"
        );
        for (owner, x, y) in checks {
            assert!(
                r.board.copper.iter().any(|c| match c {
                    CopperItem::Pad {
                        at, owner: Some(o), ..
                    }
                    | CopperItem::PolygonPad {
                        at, owner: Some(o), ..
                    } => o == owner && (at.x - x).abs() < 0.001 && (at.y - y).abs() < 0.001,
                    _ => false,
                }),
                "{name} {owner}"
            );
        }
    }
}

/// Pads of mirrored (bottom-side) parts turned 90 or 270 degrees, each at the end of a track
/// of its own signal: the expected positions are those track ends, read from the file.
#[test]
fn mirrored_pads_sit_on_their_track_ends() {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping mirrored pads: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    for (board, owner, x, y, bottom) in [
        // JP7 (MR90) pad 10 ends wire (1.27,24.13) on layer 16.
        ("Pro_Micro", "JP7", 1.27, 24.13, false),
        // JP7 (MR270) SMD 1 ends wire (3.81,44.196) on layer 16.
        ("Qwiic_Joystick", "JP7", 3.81, 44.196, true),
        // Q2 (MR90) SMD 3 ends wire (19.095,10.3358) on layer 16.
        (
            "MicroMod_Processor_Board-ESP32",
            "Q2",
            19.095,
            10.3358,
            true,
        ),
    ] {
        let path = std::path::Path::new(&dir).join(format!("{board}.brd"));
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("Skipping missing {}", path.display());
            continue;
        };
        let r = Eagle.read(&bytes).unwrap();
        let bottom_layer = r
            .board
            .layers
            .iter()
            .position(|l| l.side == Some(board_model::Side::Bottom))
            .unwrap();
        assert!(
            r.board.copper.iter().any(|c| match c {
                CopperItem::Pad {
                    at,
                    owner: Some(o),
                    layer,
                    ..
                }
                | CopperItem::PolygonPad {
                    at,
                    owner: Some(o),
                    layer,
                    ..
                } =>
                    o == owner
                        && (at.x - x).abs() < 0.001
                        && (at.y - y).abs() < 0.001
                        && (!bottom || *layer == bottom_layer),
                _ => false,
            }),
            "{board} {owner}"
        );
    }
}

#[test]
fn a_zero_length_track_is_a_dot_and_a_zero_length_arc_is_noted() {
    let s = xml(
        r#"<signals><signal name="x"><wire x1="1" y1="1" x2="1" y2="1" width="0.3" layer="1"/><wire x1="2" y1="2" x2="2" y2="2" width="0.3" layer="1" curve="90"/></signal></signals>"#,
    );
    let r = Eagle.read(s.as_bytes()).unwrap();
    assert_eq!(r.board.copper.len(), 1);
    assert!(matches!(
        r.board.copper[0],
        CopperItem::Track { width: 0.3, .. }
    ));
    assert!(r
        .notes
        .iter()
        .any(|n| n.message.contains("1 signal wires with no readable shape")));
}

#[test]
fn fusion_pour_matches_step_area_and_bounds_without_thermal_contacts() {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/boards/fusion/f06-polygon/f06-polygon.brd"
    ))
    .unwrap();
    let r = Eagle.read(&bytes).unwrap();
    let (contour, holes) = r
        .board
        .copper
        .iter()
        .find_map(|c| match c {
            CopperItem::Region {
                layer: 0,
                contour,
                holes,
                net: Some(net),
            } if net == "GND" => Some((contour, holes)),
            _ => None,
        })
        .expect("computed GND pour");
    let area = |c: &board_model::Contour| {
        c.segments
            .iter()
            .map(|s| match s {
                board_model::Segment::Line { from, to } => (from.x * to.y - to.x * from.y) / 2.0,
                _ => panic!("computed rings are linear"),
            })
            .sum::<f64>()
            .abs()
    };
    // f06 STEP solid #132, planar face #6445, edge loop #1091: centimeters
    // converted to mm, then the shoelace area of its 20 straight edges.
    let reference = 119.99061173813615;
    let got = area(contour) - holes.iter().map(area).sum::<f64>();
    assert!((got - reference).abs() / reference < 0.005, "area {got}");
    let points: Vec<_> = contour
        .segments
        .iter()
        .filter_map(|s| match s {
            board_model::Segment::Line { from, .. } => Some(*from),
            _ => None,
        })
        .collect();
    for (got, want) in [
        (
            points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min),
            28.0,
        ),
        (
            points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max),
            40.0,
        ),
        (
            points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min),
            16.0,
        ),
        (
            points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max),
            26.0,
        ),
    ] {
        assert!((got - want).abs() <= 0.001);
    }
    assert!(holes.is_empty());
    assert!(!r
        .notes
        .iter()
        .any(|n| n.message.contains("thermal reliefs")));
    assert!(!r
        .notes
        .iter()
        .any(|n| n.message.contains("unresolved polygon")));
}

// Inline boards are original synthetic XML; only the polygon's stated dimensions vary.
fn pour_board(attributes: &str, extra: &str) -> String {
    xml(&format!(
        r#"<signals><signal name="GND"><polygon width="0.2" layer="1" {attributes}><vertex x="0" y="0"/><vertex x="10" y="0"/><vertex x="10" y="10"/><vertex x="0" y="10"/></polygon></signal>{extra}</signals>"#
    ))
}
fn pour_area(r: &board_model::ReadOutcome) -> f64 {
    let area = |c: &board_model::Contour| {
        c.segments
            .iter()
            .map(|s| match s {
                board_model::Segment::Line { from, to } => (from.x * to.y - to.x * from.y) / 2.0,
                // No arc is expected: NaN fails every area check below.
                _ => f64::NAN,
            })
            .sum::<f64>()
            .abs()
    };
    r.board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region { contour, holes, .. } => {
                Some(area(contour) - holes.iter().map(area).sum::<f64>())
            }
            _ => None,
        })
        .sum()
}
#[test]
fn pours_clear_other_nets_and_keep_layers_separate() {
    let clear = Eagle
        .read(pour_board("thermals=\"no\"", "").as_bytes())
        .unwrap();
    assert!((pour_area(&clear) - 104.0314).abs() < 0.01);
    let wire = |layer| {
        format!(
            r#"<signal name="SIG"><wire x1="5" y1="-1" x2="5" y2="11" width="1" layer="{layer}"/></signal>"#
        )
    };
    let top = Eagle
        .read(pour_board("isolate=\"0.5\"", &wire(1)).as_bytes())
        .unwrap();
    let bottom = Eagle
        .read(pour_board("isolate=\"0.5\"", &wire(16)).as_bytes())
        .unwrap();
    assert!((pour_area(&clear) - pour_area(&top) - 20.4).abs() < 0.01);
    assert!((pour_area(&clear) - pour_area(&bottom)).abs() < 0.001);
}
#[test]
fn orphan_and_hatch_choices_are_reported() {
    let empty = Eagle
        .read(pour_board("orphans=\"no\"", "").as_bytes())
        .unwrap();
    assert_eq!(pour_area(&empty), 0.0);
    assert!(empty
        .notes
        .iter()
        .any(|n| n.message.contains("unconnected islands")));
    let hatch = Eagle
        .read(pour_board("pour=\"hatch\" spacing=\"1\" thermals=\"yes\"", "").as_bytes())
        .unwrap();
    assert!(pour_area(&hatch) > 100.0);
    assert!(hatch
        .notes
        .iter()
        .any(|n| n.message.contains("hatch rendered solid")));
    let solid = Eagle
        .read(pour_board("thermals=\"yes\"", "").as_bytes())
        .unwrap();
    assert!((pour_area(&hatch) - pour_area(&solid)).abs() < 0.001);
    assert!(!hatch
        .notes
        .iter()
        .any(|n| n.message.contains("thermal reliefs were not drawn")));
}
#[test]
fn islands_without_a_word_on_them_follow_the_program_that_saved_the_board() {
    // A wall of another net cuts the pour in two; a track of its own net lies in the left part.
    let rest = r#"<signal name="SIG"><wire x1="5" y1="-1" x2="5" y2="11" width="0.4" layer="1"/></signal><signal name="GND"><wire x1="1" y1="1" x2="1" y2="3" width="0.3" layer="1"/></signal>"#;
    let read = |version: &str, orphans: &str| {
        let s = pour_board(&format!("isolate=\"0.5\" {orphans}"), rest)
            .replace(r#"version="9""#, &format!(r#"version="{version}""#));
        let r = Eagle.read(s.as_bytes()).unwrap();
        let notes: Vec<_> = r
            .notes
            .iter()
            .filter(|n| n.message.contains("unconnected islands"))
            .map(|n| (n.severity, n.message.clone()))
            .collect();
        (pour_area(&r), notes)
    };
    let (both, none) = read("9.7.0", "");
    assert!(none.is_empty(), "{none:?}");
    let (kept, none) = read("6.5.0", r#"orphans="yes""#);
    assert!((kept - both).abs() < 0.001 && none.is_empty(), "{none:?}");
    for (version, orphans, severity, words) in [
        (
            "6.5.0",
            "",
            Severity::Info,
            "as the program leaves them out",
        ),
        (
            "7.7.0",
            "",
            Severity::Info,
            "as the program leaves them out",
        ),
        ("8.0.0", "", Severity::Info, "we assume"),
        (
            "9.6.2",
            "",
            Severity::Info,
            "as the program leaves them out",
        ),
        (
            "9.7.0",
            r#"orphans="no""#,
            Severity::Dropped,
            "1 unconnected islands omitted",
        ),
    ] {
        let (left, notes) = read(version, orphans);
        assert!(
            (left - both / 2.0).abs() < 0.2,
            "{version}: {left} of {both}"
        );
        assert_eq!(notes.len(), 1, "{version}: {notes:?}");
        assert!(
            notes[0].0 == severity && notes[0].1.contains(words),
            "{notes:?}"
        );
    }
}
#[test]
fn invalid_polygon_is_an_error() {
    let s = pour_board("rank=\"255\"", "");
    assert!(Eagle.read(s.as_bytes()).is_err());
}

#[test]
fn ranked_polygons_and_same_net_pad_connections() {
    let high = r#"<signal name="SIG"><polygon width="0" layer="1" rank="1" thermals="no"><vertex x="4" y="-1"/><vertex x="6" y="-1"/><vertex x="6" y="11"/><vertex x="4" y="11"/></polygon></signal>"#;
    let r = Eagle
        .read(pour_board("rank=\"2\" isolate=\"0.5\"", high).as_bytes())
        .unwrap();
    let ground: Vec<_> = r
        .board
        .copper
        .iter()
        .filter(|c| matches!(c,CopperItem::Region {net:Some(n),..} if n=="GND"))
        .collect();
    assert_eq!(ground.len(), 2);
    let pad = r#"<libraries><library name="L"><packages><package name="P"><smd name="1" x="0" y="0" dx="1" dy="1" layer="1"/></package></packages></library></libraries><elements><element name="U1" library="L" package="P" x="5" y="5"/></elements>"#;
    let s = pour_board("orphans=\"no\" thermals=\"no\"", "")
        .replace("<signals>", &format!("{pad}<signals>"))
        .replace(
            "<signal name=\"GND\">",
            "<signal name=\"GND\"><contactref element=\"U1\" pad=\"1\"/>",
        );
    let connected = Eagle.read(s.as_bytes()).unwrap();
    assert!(pour_area(&connected) > 104.0);
    assert!(!connected
        .notes
        .iter()
        .any(|n| n.message.contains("thermal reliefs")));
    let with_thermals = Eagle
        .read(s.replace("thermals=\"no\"", "thermals=\"yes\"").as_bytes())
        .unwrap();
    assert!((pour_area(&connected) - pour_area(&with_thermals)).abs() < 0.001);
    assert!(with_thermals
        .notes
        .iter()
        .any(|n| n.message.contains("thermal reliefs were not drawn")));
}
#[test]
fn curved_polygon_and_rule_clearance() {
    // A quarter disk of radius 10 mm, grown by half the 0.2 mm edge width, in each of its
    // four turns: the arc's computed ends differ from the saved vertices by rounding only.
    let pi = std::f64::consts::PI;
    let expected = 25.0 * pi + (20.0 + 5.0 * pi) * 0.1 + pi * 0.01;
    let mut corners = [(0, 0), (10, 10), (0, 10)];
    for _ in 0..4 {
        let [a, b, c] = corners;
        let curved = xml(&format!(
            r#"<signals><signal name="GND"><polygon width="0.2" layer="1"><vertex x="{}" y="{}" curve="90"/><vertex x="{}" y="{}"/><vertex x="{}" y="{}"/></polygon></signal></signals>"#,
            a.0, a.1, b.0, b.1, c.0, c.1
        ));
        let r = Eagle.read(curved.as_bytes()).unwrap();
        let got = pour_area(&r);
        assert!((got - expected).abs() < 0.05, "{corners:?}: {got}");
        corners = corners.map(|(x, y)| (-y, x));
    }
    let wire =
        r#"<signal name="SIG"><wire x1="5" y1="-1" x2="5" y2="11" width="1" layer="1"/></signal>"#;
    let s = pour_board("isolate=\"0.1\"", wire);
    let no_rule = Eagle.read(s.as_bytes()).unwrap();
    let s = s.replace(
        "<board>",
        "<board><designrules><param name=\"mdWireWire\" value=\"1mm\"/></designrules>",
    );
    let with_rule = Eagle.read(s.as_bytes()).unwrap();
    assert!((pour_area(&no_rule) - pour_area(&with_rule) - 18.36).abs() < 0.01);
}

#[test]
fn same_net_via_keeps_an_island_but_other_net_via_clears_it() {
    let via = r#"<via x="5" y="5" drill="0.3" diameter="1" extent="1-16"/>"#;
    let same = pour_board("orphans=\"no\" thermals=\"no\"", "").replace(
        "<signal name=\"GND\">",
        &format!("<signal name=\"GND\">{via}"),
    );
    let r = Eagle.read(same.as_bytes()).unwrap();
    assert!(pour_area(&r) > 104.0);
    let other = pour_board(
        "isolate=\"0.5\" thermals=\"no\"",
        &format!("<signal name=\"SIG\">{via}</signal>"),
    );
    let r = Eagle.read(other.as_bytes()).unwrap();
    assert!((pour_area(&r) - (104.0314 - std::f64::consts::PI)).abs() < 0.03);
}

#[test]
fn thermal_fallback_requires_a_same_net_contact_in_the_final_fill() {
    let via = r#"<via x="5" y="5" drill="0.3" diameter="1" extent="1-16"/>"#;
    let wire = r#"<wire x1="1" y1="5" x2="9" y2="5" width="0.2" layer="1"/>"#;
    for (contact, expected) in [
        (via.to_string(), true),
        (via.replace("x=\"5\"", "x=\"20\""), false),
        (wire.to_string(), false),
    ] {
        let s = pour_board("thermals=\"yes\"", "").replace(
            "<signal name=\"GND\">",
            &format!("<signal name=\"GND\">{contact}"),
        );
        let r = Eagle.read(s.as_bytes()).unwrap();
        assert_eq!(
            r.notes
                .iter()
                .any(|n| n.message.contains("thermal reliefs were not drawn")),
            expected
        );
    }
    // An other-net obstacle removes the entire pour, including its contact.
    let obstacle = r#"<signal name="SIG"><wire x1="5" y1="-10" x2="5" y2="20" width="30" layer="1"/></signal>"#;
    let s = pour_board("thermals=\"yes\"", obstacle).replace(
        "<signal name=\"GND\">",
        &format!("<signal name=\"GND\">{via}"),
    );
    let r = Eagle.read(s.as_bytes()).unwrap();
    assert_eq!(pour_area(&r), 0.0);
    assert!(!r
        .notes
        .iter()
        .any(|n| n.message.contains("thermal reliefs")));
}

#[test]
fn two_thousand_clearance_disks_fit_in_one_pour() {
    // Original synthetic board: 100 x 80 mm, 0.2 mm edge width, and a
    // 50 x 40 grid at 2 mm pitch. Each clearance radius is 0.2 + 0.1 mm.
    let mut vias = String::from("<signal name=\"SIG\">");
    for x in 0..50 {
        for y in 0..40 {
            vias.push_str(&format!(
                r#"<via x="{}" y="{}" drill="0.2" diameter="0.4" extent="1-16"/>"#,
                1 + 2 * x,
                1 + 2 * y
            ));
        }
    }
    vias.push_str("</signal>");
    let s = pour_board("isolate=\"0.1\" thermals=\"no\"", &vias)
        .replace("x=\"10\"", "x=\"100\"")
        .replace("y=\"10\"", "y=\"80\"");
    let r = Eagle.read(s.as_bytes()).unwrap();
    let expected = 8000.0 + 360.0 * 0.1 + std::f64::consts::PI * 0.01
        - 2000.0 * std::f64::consts::PI * 0.3_f64.powi(2);
    assert!((pour_area(&r) - expected).abs() < expected * 0.005);
    assert!(!r.notes.iter().any(|n| n.message.contains("limit exceeded")));
}

#[test]
fn a_failed_pour_preserves_other_pours_and_tracks() {
    // A 90,000 mm semicircle exceeds the 10,000-sample arc budget before
    // any Boolean work. The ordinary GND rectangle must still be drawn.
    let bad = r#"<signal name="BAD"><polygon width="0" layer="1" thermals="no"><vertex x="-90000" y="0" curve="180"/><vertex x="90000" y="0"/><vertex x="0" y="1"/></polygon><wire x1="20" y1="20" x2="21" y2="20" width="0.2" layer="1"/></signal>"#;
    for attributes in ["thermals=\"no\"", "rank=\"2\" thermals=\"no\""] {
        let s = pour_board(attributes, bad);
        let r = Eagle.read(s.as_bytes()).unwrap();
        assert!((pour_area(&r) - 104.0314).abs() < 0.01);
        assert!(r
            .board
            .copper
            .iter()
            .any(|c| matches!(c, CopperItem::Track { .. })));
        let dropped: Vec<_> = r
            .notes
            .iter()
            .filter(|n| {
                n.severity == board_model::Severity::Dropped
                    && n.message.contains("Polygon net BAD on layer 1 omitted")
            })
            .collect();
        assert_eq!(dropped.len(), 1);
        assert!(dropped[0]
            .message
            .contains("pour arc sampling limit exceeded"));
    }
}

#[test]
fn outside_tracks_leave_the_pour_unchanged() {
    let clear = Eagle
        .read(pour_board("thermals=\"no\"", "").as_bytes())
        .unwrap();
    let outside = r#"<signal name="SIG"><wire x1="20" y1="20" x2="30" y2="20" width="1" layer="1"/></signal>"#;
    let r = Eagle
        .read(pour_board("isolate=\"0.5\" thermals=\"no\"", outside).as_bytes())
        .unwrap();
    assert!((pour_area(&r) - pour_area(&clear)).abs() < 0.001);
}

#[test]
fn overlapping_clearances_are_subtracted_once() {
    let one =
        r#"<signal name="SIG"><via x="5" y="5" drill="0.3" diameter="1" extent="1-16"/></signal>"#;
    let two = r#"<signal name="SIG"><via x="5" y="5" drill="0.3" diameter="1" extent="1-16"/><via x="5" y="5" drill="0.3" diameter="1" extent="1-16"/></signal>"#;
    let single = Eagle
        .read(pour_board("isolate=\"0.5\" thermals=\"no\"", one).as_bytes())
        .unwrap();
    let overlap = Eagle
        .read(pour_board("isolate=\"0.5\" thermals=\"no\"", two).as_bytes())
        .unwrap();
    assert!((pour_area(&single) - pour_area(&overlap)).abs() < 0.001);
    assert!((pour_area(&overlap) - (104.0314 - std::f64::consts::PI)).abs() < 0.03);
    let partial = two.replacen("x=\"5\"", "x=\"5.5\"", 1);
    let partial = Eagle
        .read(pour_board("isolate=\"0.5\" thermals=\"no\"", &partial).as_bytes())
        .unwrap();
    // Intersection of two unit disks whose centers are 0.5 mm apart.
    let intersection = 2.0 * 0.25_f64.acos() - 0.25 * 3.75_f64.sqrt();
    let removed = 2.0 * std::f64::consts::PI - intersection;
    assert!((pour_area(&partial) - (104.0314 - removed)).abs() < 0.03);
}

#[test]
fn cutout_pour_is_explicitly_omitted() {
    // Synthetic probe, not evidence of cutout subtraction semantics.
    let r = Eagle
        .read(pour_board("pour=\"cutout\"", "").as_bytes())
        .unwrap();
    assert_eq!(pour_area(&r), 0.0);
    assert!(r.notes.iter().any(|n| {
        n.severity == board_model::Severity::Dropped
            && n.message.contains("Polygon cutout on layer 1 omitted")
    }));
    assert!(!r.notes.iter().any(|n| n.message.contains("fixed copper")));
}

/// Polygons left out by their style do not use up the limit of 256 fills.
#[test]
fn skipped_polygons_do_not_use_up_the_pour_limit() {
    let cutout = r#"<polygon width="0" layer="1" pour="cutout"><vertex x="20" y="20"/><vertex x="21" y="20"/><vertex x="21" y="21"/></polygon>"#;
    let extra = format!(r#"<signal name="CUT">{}</signal>"#, cutout.repeat(300));
    let r = Eagle
        .read(pour_board("rank=\"2\" thermals=\"no\"", &extra).as_bytes())
        .unwrap();
    assert!((pour_area(&r) - 104.0314).abs() < 0.01);
    assert!(!r.notes.iter().any(|n| n.message.contains("limit exceeded")));
    assert!(r.notes.iter().any(|n| n.message.contains("fixed copper")));
}

/// The marks and settings of pads that no source of ours explains, and the line distance of a
/// text, are counted. The pads keep their copper.
#[test]
fn settings_of_pads_and_texts_that_we_do_not_read_are_counted() {
    let s = xml(
        r#"<plain><text x="0" y="0" size="1" layer="21" distance="70">A</text><text x="0" y="5" size="1" layer="21">B</text></plain><libraries><library name="L"><packages><package name="P"><pad name="1" x="0" y="0" drill="0.8" diameter="1.6" first="yes"/><pad name="2" x="5" y="0" drill="0.8" diameter="1.6" thermals="no"/><smd name="3" x="10" y="0" dx="1" dy="1" layer="1" thermals="no"/></package></packages></library></libraries><elements><element name="U1" library="L" package="P" x="10" y="20"/></elements>"#,
    );
    let r = Eagle.read(s.as_bytes()).unwrap();
    let pads = |c: &&CopperItem| matches!(c, CopperItem::Pad { .. });
    assert_eq!(r.board.copper.iter().filter(pads).count(), 3);
    for wanted in [
        "1 pad(s) saved with a first mark: the mark was omitted",
        "2 pad(s) with a thermal setting of their own: the setting was omitted",
        "1 text(s) with a saved line distance: the distance was omitted",
    ] {
        let found = r.notes.iter().filter(|n| n.message == wanted).count();
        assert_eq!(found, 1, "{wanted}: {:?}", r.notes);
    }
}

/// The board model has a net only where copper is on it, so a signal without any is named.
#[test]
fn a_signal_without_copper_is_named() {
    let s = xml(
        r#"<signals><signal name="GND"><wire x1="0" y1="0" x2="2" y2="0" width="0.2" layer="1"/></signal><signal name="SPARE"/><signal name="LOST"><contactref element="U9" pad="1"/></signal></signals>"#,
    );
    let r = Eagle.read(s.as_bytes()).unwrap();
    let named: Vec<_> = r
        .notes
        .iter()
        .filter(|n| n.message.contains("signal(s) omitted"))
        .collect();
    assert_eq!(named.len(), 1, "{:?}", r.notes);
    assert_eq!(
        named[0].message,
        "2 signal(s) omitted, because no copper that we read is on them: LOST, SPARE"
    );
    assert_eq!(named[0].severity, board_model::Severity::Dropped);
}

/// The copper of a pour is copper of its signal, and a long list of unused signals is cut short.
#[test]
fn a_signal_with_a_pour_is_used_and_ten_unused_ones_are_named() {
    let signals = |count: usize| -> String {
        (1..=count)
            .map(|i| format!(r#"<signal name="S{i:02}"/>"#))
            .collect()
    };
    let said = |count: usize| -> Vec<String> {
        let r = Eagle
            .read(pour_board("thermals=\"no\"", &signals(count)).as_bytes())
            .unwrap();
        assert!(pour_area(&r) > 100.0);
        r.notes
            .into_iter()
            .map(|n| n.message)
            .filter(|m| m.contains("signal(s) omitted"))
            .collect()
    };
    assert_eq!(said(0), Vec::<String>::new());
    let ten = "S01, S02, S03, S04, S05, S06, S07, S08, S09, S10";
    let why = "signal(s) omitted, because no copper that we read is on them";
    assert_eq!(said(10), [format!("10 {why}: {ten}")]);
    assert_eq!(said(12), [format!("12 {why}: {ten}, and 2 more")]);
}

// A package is saved once, so what is left out of it is left out again for every placed part.
#[test]
fn notes_of_pads_left_out_of_many_parts_stop_at_a_limit() {
    let elements: String = (0..300)
        .map(|i| {
            format!(
                r#"<element name="U{i}" library="L" package="P" x="0" y="0"/><element name="M{i}" library="L" package="missing" x="0" y="0"/>"#
            )
        })
        .collect();
    let board = xml(&format!(
        r#"<libraries><library name="L"><packages><package name="P"><pad name="1" x="0" y="0" drill="1" shape="star"/><smd name="2" x="0" y="0" dx="1" dy="1" layer="5"/></package></packages></library></libraries><elements>{elements}</elements>"#
    ));
    let read = Eagle.read(board.as_bytes()).unwrap();
    for (named, counted) in [
        (
            "missing saved package L/missing",
            "200 more part(s) with a missing saved package; pads omitted",
        ),
        (
            "unsupported pad shape star",
            "200 more pad(s) of an unsupported shape omitted",
        ),
        (
            "SMD on unstacked layer 5",
            "200 more SMD(s) on unstacked layers omitted",
        ),
    ] {
        let with = |words: &str| {
            read.notes
                .iter()
                .filter(|n| n.message.contains(words))
                .count()
        };
        assert_eq!(with(counted), 1, "{counted}");
        assert_eq!(with(named), 100, "{named}");
    }
}

#[test]
fn many_parts_of_a_package_with_many_items_end_with_an_error() {
    // 3,000 parts of a package with 10,000 texts that are drawn from the parts' own attributes:
    // a file under 1 MB that asks for 30 million looks and draws nothing.
    let texts = r#"<text x="0" y="0" size="1" layer="25">&gt;NAME</text>"#.repeat(10_000);
    let elements =
        r#"<element name="U" library="L" package="P" x="0" y="0" smashed="yes"/>"#.repeat(3_000);
    let board = xml(&format!(
        r#"<libraries><library name="L"><packages><package name="P">{texts}</package></packages></library></libraries><elements>{elements}</elements>"#
    ));
    let error = Eagle.read(board.as_bytes()).unwrap_err().to_string();
    assert!(error.contains("too many package items"), "{error}");
}
