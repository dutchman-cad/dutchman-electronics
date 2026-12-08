#![allow(clippy::unwrap_used)]
use board_model::{DrawnAs, InputFormat};
use eagle_brd::Eagle;
pub fn xml() -> String {
    let layers = [
        (1, "Top"),
        (2, "Inner1"),
        (3, "Unused"),
        (15, "Inner2"),
        (16, "Bottom"),
        (25, "tNames"),
        (26, "bNames"),
        (27, "tValues"),
        (28, "bValues"),
        (48, "Document"),
        (150, "User"),
    ]
    .iter()
    .map(|(id, name)| format!(r#"<layer number="{id}" name="{name}" active="yes" visible="no"/>"#))
    .collect::<String>();
    format!(
        r#"<eagle version="9"><drawing><layers>{layers}</layers><board><plain><text x="1" y="2" size="1" layer="25">R1</text><wire x1="0" y1="0" x2="1" y2="0" width="0.1" layer="48"/></plain><signals><signal name="N"><via x="0" y="0" drill="0.3" diameter="0.6" extent="1-2"/></signal></signals><designrules><param name="layerSetup" value="(1*2*15*16)"/></designrules></board></drawing></eagle>"#
    )
}
#[test]
fn declared_layers_and_blind_span() {
    let rows = Eagle.layers(xml().as_bytes()).unwrap();
    assert_eq!(rows.len(), 11);
    let find = |name| rows.iter().find(|r| r.name == name).unwrap();
    assert_eq!(find("Unused").drawn_as, DrawnAs::Copper(None));
    assert_eq!(find("User").drawn_as, DrawnAs::LeftOut);
    assert_eq!(find("Top").counts.vias, 1);
    assert_eq!(find("Inner1").counts.vias, 1);
    assert_eq!(find("Inner2").counts.vias, 0);
    assert_eq!(find("Bottom").counts.vias, 0);
    assert!(find("User")
        .role_source
        .as_ref()
        .unwrap()
        .contains("visible=no"));
}
#[test]
fn public_boards_have_unique_declarations_and_notes() {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("DUTCHMAN_EAGLE_BOARDS unset; skipping");
        return;
    };
    for name in [
        "Artemis",
        "Edge",
        "Lipo_Fuel_Gauge",
        "MicroMod_Processor_Board-ESP32",
        "OpenLog",
        "Pro_Micro",
        "Qwiic_Joystick",
        "RedBot",
        "Tiny-AVR-Programmer",
        "WS2812_Breakout",
    ] {
        let path = std::path::Path::new(&dir).join(format!("{name}.brd"));
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("missing {}; skipping", path.display());
            continue;
        };
        let rows = Eagle.layers(&bytes).unwrap();
        let declarations = String::from_utf8_lossy(&bytes)
            .matches("<layer number=")
            .count();
        assert_eq!(rows.len(), declarations, "{name}");
        let out = Eagle.read(&bytes).unwrap();
        // A separate XML pass counts physical via coverage without using the inventory.
        let mut reader = quick_xml::Reader::from_reader(bytes.as_slice());
        let mut spans = Vec::new();
        loop {
            match reader.read_event().unwrap() {
                quick_xml::events::Event::Empty(e) | quick_xml::events::Event::Start(e)
                    if e.name().as_ref() == b"via" =>
                {
                    let extent = e
                        .attributes()
                        .map(|a| a.unwrap())
                        .find(|a| a.key.as_ref() == b"extent")
                        .unwrap();
                    let value = std::str::from_utf8(extent.value.as_ref()).unwrap();
                    let (first, last) = value.split_once('-').unwrap();
                    spans.push((first.parse::<u8>().unwrap(), last.parse::<u8>().unwrap()));
                }
                quick_xml::events::Event::Eof => break,
                _ => {}
            }
        }
        let number = |r: &board_model::LayerListing| {
            r.role_source
                .as_ref()
                .unwrap()
                .strip_prefix("number=")
                .unwrap()
                .split(';')
                .next()
                .unwrap()
                .parse::<u8>()
                .unwrap()
        };
        let stack: Vec<u8> = rows
            .iter()
            .filter(|r| matches!(r.drawn_as, DrawnAs::Copper(Some(_))))
            .map(number)
            .collect();
        let counted = source_counts(&bytes, &stack);
        for row in &rows {
            assert_eq!(
                row.counts,
                counted.get(&number(row)).copied().unwrap_or_default(),
                "{name}: {}",
                row.name
            );
            let layer = out
                .board
                .layers
                .iter()
                .find(|l| l.name == row.name)
                .unwrap();
            match row.drawn_as {
                DrawnAs::Copper(_) => assert_eq!(layer.kind, board_model::LayerKind::Copper),
                DrawnAs::Silkscreen(_) => {
                    assert_eq!(layer.kind, board_model::LayerKind::Silkscreen)
                }
                DrawnAs::Mask(_) => assert_eq!(layer.kind, board_model::LayerKind::SolderMask),
                DrawnAs::Outline => assert_eq!(layer.kind, board_model::LayerKind::Outline),
                _ => {}
            }
            assert_eq!(layer.counts, Some(row.counts), "{name}: {}", row.name);
            if let DrawnAs::Copper(Some(_)) = row.drawn_as {
                let source = row.role_source.as_ref().unwrap();
                let number = source
                    .strip_prefix("number=")
                    .unwrap()
                    .split(';')
                    .next()
                    .unwrap()
                    .parse::<u8>()
                    .unwrap();
                let expected = spans
                    .iter()
                    .filter(|(a, b)| *a <= number && number <= *b)
                    .count();
                assert_eq!(row.counts.vias, expected, "{name}: {}", row.name);
            }
        }
        let notes: std::collections::BTreeSet<_> = out.notes.iter().map(|n| &n.message).collect();
        assert_eq!(notes.len(), out.notes.len(), "{name}");
    }
}

// Count source records separately from the reader's inventory and geometry paths.
fn source_counts(
    bytes: &[u8],
    stack: &[u8],
) -> std::collections::BTreeMap<u8, board_model::LayerCounts> {
    use std::collections::BTreeMap;
    type Attrs = BTreeMap<String, String>;
    let mut xml = quick_xml::Reader::from_reader(bytes);
    let mut path = Vec::<String>::new();
    let (mut library, mut package) = (String::new(), String::new());
    let mut definitions = BTreeMap::<(String, String), Vec<(String, Attrs)>>::new();
    let mut elements = Vec::<Attrs>::new();
    let mut shapes = Vec::<(String, Attrs, bool)>::new();
    loop {
        let event = xml.read_event().unwrap();
        let empty = matches!(event, quick_xml::events::Event::Empty(_));
        match event {
            quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let a: Attrs = e
                    .attributes()
                    .map(|a| {
                        let a = a.unwrap();
                        (
                            String::from_utf8_lossy(a.key.as_ref()).into_owned(),
                            a.decoded_and_normalized_value(
                                quick_xml::XmlVersion::Implicit1_0,
                                xml.decoder(),
                            )
                            .unwrap()
                            .into_owned(),
                        )
                    })
                    .collect();
                if tag == "library" {
                    library = a.get("name").cloned().unwrap_or_default();
                }
                if tag == "package" {
                    package = a.get("name").cloned().unwrap_or_default();
                }
                if tag == "element" {
                    elements.push(a.clone());
                }
                let parent = path.last().map(String::as_str);
                if matches!(
                    tag.as_str(),
                    "wire"
                        | "circle"
                        | "rectangle"
                        | "polygon"
                        | "text"
                        | "attribute"
                        | "pad"
                        | "smd"
                        | "via"
                ) {
                    if parent == Some("package") {
                        definitions
                            .entry((library.clone(), package.clone()))
                            .or_default()
                            .push((tag.clone(), a));
                    } else if matches!(parent, Some("plain" | "signal" | "element")) {
                        shapes.push((tag.clone(), a, false));
                    }
                }
                if !empty {
                    path.push(tag);
                }
            }
            quick_xml::events::Event::End(_) => {
                path.pop();
            }
            quick_xml::events::Event::Eof => break,
            _ => {}
        }
    }
    for e in elements {
        let key = (
            e.get("library").cloned().unwrap_or_default(),
            e.get("package").cloned().unwrap_or_default(),
        );
        let mirrored = e.get("rot").is_some_and(|r| r.contains('M'));
        for (tag, a) in definitions.get(&key).into_iter().flatten() {
            shapes.push((tag.clone(), a.clone(), mirrored));
        }
    }
    let mut result = BTreeMap::<u8, board_model::LayerCounts>::new();
    for (tag, a, mirror) in shapes {
        if a.get("display").is_some_and(|s| s == "off") {
            continue;
        }
        let targets: Vec<u8> = if tag == "pad" {
            stack.to_vec()
        } else if tag == "via" {
            let (first, last) = a.get("extent").unwrap().split_once('-').unwrap();
            let (first, last) = (first.parse::<u8>().unwrap(), last.parse::<u8>().unwrap());
            stack
                .iter()
                .copied()
                .filter(|id| first <= *id && *id <= last)
                .collect()
        } else {
            a.get("layer")
                .and_then(|s| s.parse::<u8>().ok())
                .map(|id| {
                    let opposite = match id {
                        1..=16 => 17 - id,
                        21..=42 if id % 2 == 1 => id + 1,
                        21..=42 => id - 1,
                        51 => 52,
                        52 => 51,
                        _ => id,
                    };
                    vec![if mirror { opposite } else { id }]
                })
                .unwrap_or_default()
        };
        for id in targets {
            let c = result.entry(id).or_default();
            match tag.as_str() {
                "pad" | "smd" => c.pads += 1,
                "via" => c.vias += 1,
                "text" | "attribute" => c.texts += 1,
                "circle" => c.arcs += 1,
                "wire" if a.get("curve").is_some_and(|s| s != "0") => c.arcs += 1,
                "wire" => c.lines += 1,
                _ => c.areas += 1,
            }
        }
    }
    result
}
