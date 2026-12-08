use board_model::{CopperItem, Hole, InputFormat};
use eagle_brd::Eagle;
#[test]
fn drills_spans_and_bad_elements() {
    let xml = r#"<eagle version="9"><drawing><layers/><board><designrules><param name="layerSetup" value="(1*2*15*16)"/><param name="rvViaOuter" value="0.25"/><param name="rlMinViaOuter" value="3mil"/><param name="rlMaxViaOuter" value="20mil"/></designrules><plain><hole x="3" y="4" drill="1"/><hole x="NaN"/></plain><libraries><library name="L"><packages><package name="P"><hole x="2" y="1" drill="0.8"/><pad name="1" x="0" y="0" drill="0.5" diameter="1"/></package></packages></library></libraries><elements><element name="U" library="L" package="P" x="10" y="20" rot="MR90"/></elements><signals><signal name="G"><via x="1" y="2" drill="0.2" diameter="0.6" extent="1-16"/><via x="2" y="2" drill="0.2" extent="1-2"/><via x="3" y="2" drill="0.2" diameter="0.6" extent="15-16"/><via x="4" y="2" drill="0.508" diameter="0.254" extent="1-16"/><via extent="16-1"/><via extent="1-3"/></signal></signals></board></drawing></eagle>"#;
    let r = Eagle.read(xml.as_bytes()).unwrap();
    let vias: Vec<_> = r
        .board
        .copper
        .iter()
        .filter_map(|c| {
            if let CopperItem::Via {
                layers, diameter, ..
            } = c
            {
                Some((*layers, *diameter))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(
        vias,
        vec![
            (None, 0.6),
            (Some((0, 1)), 0.3524),
            (Some((2, 3)), 0.6),
            // A saved diameter smaller than the rule ring is raised to it.
            (None, 0.762),
        ]
    );
    assert!(r.notes.iter().any(|n| n.message.contains("2 vias omitted")));
    assert!(r
        .notes
        .iter()
        .any(|n| n.message.contains("1 invalid board holes omitted")));
    // MR90: (2,1) -> (-1,2) -> (1,2) + (10,20).
    for (x, y, d, plated) in [
        (3., 4., 1., false),
        (11., 22., 0.8, false),
        (10., 20., 0.5, true),
    ] {
        assert!(r.board.copper.iter().any(|c| matches!(c, CopperItem::Pad {at,hole:Some(Hole::Round {diameter}),plated:p,..} if (at.x-x).abs()<0.001 && (at.y-y).abs()<0.001 && (*diameter-d).abs()<0.001 && *p==plated)));
    }
}
#[test]
fn public_holes() {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping public holes: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    for (name, samples, hole) in [
        // Artemis: via coordinates are already board coordinates (add zero); package hole uses R then mirror then element translation.
        (
            "Artemis",
            &[(4.388, 4.501, 0.15), (6.388, 5.501, 0.15)][..],
            None,
        ),
        // Edge: vias add zero. Hole: R270 * (-5.08, 0) + (1.5, 20).
        (
            "Edge",
            &[(24.5, 18.5, 0.2), (25.0, 19.5, 0.2)][..],
            Some((1.5000000000000009, 25.08, 1.4)),
        ),
        // Lipo_Fuel_Gauge: via coordinates are already board coordinates (add zero); package hole uses R then mirror then element translation.
        (
            "Lipo_Fuel_Gauge",
            &[(2.54, 17.78, 0.381), (2.54, 3.7846, 0.381)][..],
            None,
        ),
        // MicroMod_Processor_Board-ESP32: via coordinates are already board coordinates (add zero); package hole uses R then mirror then element translation.
        (
            "MicroMod_Processor_Board-ESP32",
            &[(6.997, 12.132, 0.2), (3.272, 9.02218125, 0.2)][..],
            None,
        ),
        // OpenLog: via coordinates are already board coordinates (add zero); package hole uses R then mirror then element translation.
        (
            "OpenLog",
            &[(4.445, 9.525, 0.381), (13.807440625, 11.89481875, 0.381)][..],
            None,
        ),
        // Pro_Micro: vias add zero. Hole: R270 * (2.2, 1.9) + (8.89, 31.75).
        (
            "Pro_Micro",
            &[(9.1287625, 3.00228125, 0.254), (14.859, 18.669, 0.254)][..],
            Some((10.79, 29.55, 0.85)),
        ),
        // Qwiic_Joystick: vias add zero. Hole: R0 * (0, 0) + (22.86, 48.26).
        (
            "Qwiic_Joystick",
            &[(9.525, 44.831, 0.381), (19.304, 30.48, 0.381)][..],
            Some((22.86, 48.26, 3.302)),
        ),
        // RedBot: vias add zero. Hole: R0 * (0, 0) + (240.03, 8.89).
        (
            "RedBot",
            &[(309.88, 31.75, 0.508), (256.54, 31.75, 0.508)][..],
            Some((240.03, 8.89, 2.032)),
        ),
        // Tiny-AVR-Programmer: vias add zero. Hole: R0 * (-0.1, 2.25) + (2.54, 7.62).
        (
            "Tiny-AVR-Programmer",
            &[(21.59, 12.7, 0.508), (13.97, 7.62, 0.508)][..],
            Some((2.44, 9.870000000000001, 1.1)),
        ),
        // WS2812_Breakout: vias add zero. Hole: R0 * (0, 0) + (15.24, 10.16).
        (
            "WS2812_Breakout",
            &[(8.50138125, 3.820159375, 0.508)][..],
            Some((15.24, 10.16, 3.302)),
        ),
    ] {
        let path = std::path::Path::new(&dir).join(format!("{name}.brd"));
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("Skipping missing {}", path.display());
            continue;
        };
        let r = Eagle.read(&bytes).unwrap();
        let mut xml = quick_xml::Reader::from_reader(bytes.as_slice());
        let mut signal = false;
        let mut expected = std::collections::BTreeMap::<String, usize>::new();
        let mut ends = Vec::new();
        let mut via_ends = Vec::new();
        let mut net = String::new();
        loop {
            use quick_xml::events::Event;
            match xml.read_event().unwrap() {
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
                        b"signal" => {
                            signal = true;
                            net = a["name"].clone();
                        }
                        b"via" if signal => {
                            *expected.entry(a["extent"].clone()).or_default() += 1;
                            via_ends.push((
                                net.clone(),
                                a["x"].parse::<f64>().unwrap(),
                                a["y"].parse::<f64>().unwrap(),
                            ));
                        }
                        b"wire" if signal => {
                            for (x, y) in [("x1", "y1"), ("x2", "y2")] {
                                ends.push((
                                    net.clone(),
                                    a[x].parse::<f64>().unwrap(),
                                    a[y].parse::<f64>().unwrap(),
                                ));
                            }
                        }
                        _ => (),
                    }
                }
                Event::End(e) if e.name().as_ref() == b"signal" => signal = false,
                Event::Eof => break,
                _ => (),
            }
        }
        let mut actual = std::collections::BTreeMap::new();
        for c in &r.board.copper {
            if let CopperItem::Via { layers, .. } = c {
                let extent = match layers {
                    None => "1-16".to_string(),
                    Some((a, b)) => format!("{}-{}", [1, 2, 15, 16][*a], [1, 2, 15, 16][*b]),
                };
                *actual.entry(extent).or_insert(0usize) += 1;
            }
        }
        assert_eq!(actual, expected, "{name}");
        for &(x, y, d) in samples {
            assert!(r.board.copper.iter().any(|c|matches!(c,CopperItem::Via{at,drill,..} if (at.x-x).abs()<0.001 && (at.y-y).abs()<0.001 && (*drill-d).abs()<0.001)),"{name}");
        }
        if let Some((x, y, d)) = hole {
            assert!(r.board.copper.iter().any(|c|matches!(c,CopperItem::Pad{at,hole:Some(Hole::Round{diameter}),plated:false,..} if (at.x-x).abs()<0.001 && (at.y-y).abs()<0.001 && (*diameter-d).abs()<0.001)),"{name}");
        }
        if name == "OpenLog" {
            let attached = via_ends
                .iter()
                .filter(|(net, x, y)| {
                    ends.iter().any(|(n, ex, ey)| {
                        n == net && (ex - x).abs() < 0.001 && (ey - y).abs() < 0.001
                    })
                })
                .count();
            assert!(attached * 2 > via_ends.len());
        }
    }
}

#[test]
fn unusable_vias_are_not_through_holes() {
    let xml = r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><signals><signal name="G"><via x="0" y="0" drill="0.3" extent="1-16"/><via x="0" y="0" drill="NaN" diameter="1" extent="1-16"/><via x="0" y="0" drill="0.3" diameter="1" shape="square" extent="1-16"/></signal></signals></board></drawing></eagle>"#;
    let r = Eagle.read(xml.as_bytes()).unwrap();
    assert_eq!(r.board.copper.len(), 1);
    assert!(r.notes.iter().any(|n| n.message.contains("2 vias omitted")));
    assert!(r.notes.iter().any(|n| n.message.contains("1 nonround via")));
}
