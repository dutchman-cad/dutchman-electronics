use board_model::{CopperItem, InputFormat, PadShape};
use eagle_brd::Eagle;
fn xml(body: &str) -> String {
    format!(
        r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board>{body}</board></drawing></eagle>"#
    )
}
#[test]
fn tracks_and_omissions() {
    let s = xml(
        r#"<signals><signal name="GND"><wire x1="0" y1="0" x2="2" y2="0" width="0.2" layer="1"/><wire x1="0" y1="0" x2="2" y2="0" width="0.3" layer="16" curve="-180"/><wire layer="2"/><polygon layer="1"><vertex x="0" y="0"/></polygon></signal></signals>"#,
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
        .any(|n| n.message.contains("unresolved polygon")));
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
    assert_eq!(r.board.copper.len(), 10);
    for (i, x, y, layer) in [(0, 9.0, 22.0, 0), (5, 9.0, 18.0, 1)] {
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
    assert!(matches!(r.board.copper[3], CopperItem::PolygonPad { .. }));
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
                                a.unescape_value().unwrap().into_owned(),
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
            .map(|k| packages.get(k).map(|(s, p)| s + 2 * p).unwrap_or(0))
            .sum();
        assert_eq!(
            r.board.copper.len() - tracks,
            expected,
            "{name}: through pads expand onto both copper layers"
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
