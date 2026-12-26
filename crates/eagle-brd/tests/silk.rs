use board_model::{InputFormat, LayerKind, Side};
use eagle_brd::Eagle;
#[test]
fn board_and_mirrored_package_legend() {
    // R90(1,2)=(-2,1), mirror X and translate (10,20)=(12,21).
    let xml = r#"<eagle version="9"><drawing><layers><layer number="16" name="Bottom" active="yes"/></layers><board><plain><wire x1="0" y1="0" x2="2" y2="0" width="0.2" layer="21"/><wire x1="0" y1="0" x2="2" y2="0" width="0.2" curve="90" layer="21"/><circle x="3" y="4" radius="1" width="0" layer="21"/><circle x="3" y="4" radius="1" width="0.2" layer="21"/><rectangle x1="0" y1="0" x2="1" y2="1" layer="21"/><polygon layer="21" width="0.1"><vertex x="0" y="0"/><vertex x="1" y="0"/><vertex x="0" y="1"/></polygon><text x="3" y="4" size="1" layer="16" font="vector" ratio="15">Copper &amp; text</text></plain><libraries><library name="L"><packages><package name="P"><wire x1="1" y1="2" x2="3" y2="2" width="0.2" layer="21"/><text x="1" y="2" size="1" layer="25">&gt;NAME</text></package></packages></library></libraries><elements><element name="U1" value="chip" library="L" package="P" x="10" y="20" rot="MR90"/></elements></board></drawing></eagle>"#;
    let out = Eagle.read(xml.as_bytes()).unwrap();
    assert_eq!(out.board.graphics.len(), 8);
    assert_eq!(out.board.texts.len(), 2);
    assert_eq!(out.board.texts[0].content, "Copper & text");
    assert_eq!(
        out.board.layers[out.board.texts[0].layer].kind,
        LayerKind::Copper
    );
    let t = &out.board.texts[1];
    assert_eq!(t.content, "U1");
    assert!((t.at.x - 11.9204).abs() < 0.001 && (t.at.y - 20.94336).abs() < 0.001);
    assert!(t.mirrored);
    // Part MR90, text R0: Mx R(90) = R(-90) Mx, a mirrored turn of 270.
    assert!((t.rotation_deg - 270.).abs() < 0.001);
    assert_eq!(out.board.layers[t.layer].side, Some(Side::Bottom));
}

#[test]
fn alignments_and_smashed_attributes() {
    let mut plain = String::new();
    for align in [
        "bottom-left",
        "bottom-center",
        "bottom-right",
        "center-left",
        "center",
        "center-right",
        "top-left",
        "top-center",
        "top-right",
    ] {
        plain.push_str(&format!(
            r#"<text x="2" y="3" size="1" layer="21" align="{align}">A</text>"#
        ));
    }
    let xml = format!(
        r#"<eagle version="9"><drawing><board><plain>{plain}</plain><libraries><library name="L"><packages><package name="P"><text x="0" y="0" size="1" layer="25">&gt;NAME</text></package></packages></library></libraries><elements><element name="R2" value="1k" library="L" package="P" x="30" y="40"><attribute name="NAME" x="1" y="1" size="1" layer="25"/></element><element name="R1" value="10k" library="L" package="P" x="10" y="20" smashed="yes"><attribute name="NAME" x="4" y="5" size="1" layer="26" rot="MR90"/><attribute name="VALUE" x="6" y="7" size="1" layer="28" display="off"/></element></elements></board></drawing></eagle>"#
    );
    let out = Eagle.read(xml.as_bytes()).unwrap();
    // Nine board texts, R2's name once (from the package text, not also from its attribute),
    // and R1's smashed name.
    assert_eq!(out.board.texts.len(), 11);
    let r2: Vec<_> = out
        .board
        .texts
        .iter()
        .filter(|t| t.content == "R2")
        .collect();
    assert_eq!(r2.len(), 1);
    assert!((r2[0].at.x - 29.94336).abs() < 0.001 && (r2[0].at.y - 39.9204).abs() < 0.001);
    let t = &out.board.texts[10];
    // Smashed attributes are board positions: no addition of (10,20).
    // The model anchor compensates for its box padding.
    assert!((t.at.x - 3.9204).abs() < 0.001 && (t.at.y - 4.94336).abs() < 0.001);
    assert_eq!(t.content, "R1");
    assert!(t.mirrored);
    // MR90 on the board: Mx R(90) = R(-90) Mx, so the model turns the mirrored text by 270.
    assert!((t.rotation_deg - 270.).abs() < 0.001);
    let mut notes = std::collections::BTreeSet::new();
    assert!(out.notes.iter().all(|n| notes.insert(&n.message)));
}

#[test]
fn a_name_placeholder_counts_in_any_case_and_other_words_stay() {
    let read = |smashed: &str, attributes: &str| {
        let xml = format!(
            r#"<eagle version="9"><drawing><board><libraries><library name="L"><packages><package name="P"><text x="0" y="0" size="1" layer="25">&gt;Name</text><text x="0" y="2" size="1" layer="27">&gt;value</text><text x="0" y="4" size="1" layer="21">&gt;Names</text></package></packages></library></libraries><elements><element name="R1" value="10k" library="L" package="P" x="10" y="20"{smashed}>{attributes}</element></elements></board></drawing></eagle>"#
        );
        let out = Eagle.read(xml.as_bytes()).unwrap();
        let mut texts: Vec<_> = out.board.texts.into_iter().map(|t| t.content).collect();
        texts.sort();
        texts
    };
    assert_eq!(read("", ""), ["10k", ">Names", "R1"]);
    // A smashed part prints its saved copies only, once each.
    let copies = r#"<attribute name="NAME" x="10" y="20" size="1" layer="25"/><attribute name="VALUE" x="10" y="22" size="1" layer="27"/>"#;
    let smashed = r#" smashed="yes""#;
    assert_eq!(read(smashed, copies), ["10k", ">Names", "R1"]);
    assert_eq!(read(smashed, ""), [">Names"]);
}

#[test]
fn public_legend_counts_and_board_text_positions() {
    use quick_xml::{events::Event, Reader};
    use std::collections::BTreeMap;
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping public legend boards: DUTCHMAN_EAGLE_BOARDS unset");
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
        let out = Eagle.read(&bytes).unwrap();
        let mut reader = Reader::from_reader(bytes.as_slice());
        let mut stack = Vec::<String>::new();
        let mut library = String::new();
        let mut package = String::new();
        let mut packages =
            BTreeMap::<(String, String), Vec<(String, BTreeMap<String, String>)>>::new();
        let mut elements = Vec::new();
        // Per element, the name/value fields whose attribute is switched off.
        let mut hidden = Vec::<Vec<String>>::new();
        let mut board_texts = Vec::new();
        let mut shapes = 0usize;
        let mut texts = 0usize;
        let mut picked = Vec::new();
        loop {
            let event = reader.read_event().unwrap();
            match event {
                Event::Start(ref e) | Event::Empty(ref e) => {
                    let tag = String::from_utf8(e.name().as_ref().to_vec()).unwrap();
                    let a: BTreeMap<String, String> = e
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
                    let parent = stack.last().map(String::as_str);
                    if tag == "library" {
                        library = a["name"].clone();
                    }
                    if tag == "package" {
                        package = a["name"].clone();
                    }
                    if parent == Some("package")
                        && matches!(
                            tag.as_str(),
                            "wire" | "rectangle" | "polygon" | "circle" | "text"
                        )
                    {
                        packages
                            .entry((library.clone(), package.clone()))
                            .or_default()
                            .push((tag.clone(), a.clone()));
                    }
                    let silk = a.get("layer").is_some_and(|s| {
                        matches!(s.as_str(), "21" | "22" | "25" | "26" | "27" | "28")
                    });
                    if parent == Some("plain") && silk {
                        if tag == "text" && a.get("font").is_none_or(|s| s != "fixed") {
                            texts += 1;
                            board_texts.push(a.clone());
                        } else if matches!(
                            tag.as_str(),
                            "wire" | "rectangle" | "circle" | "polygon"
                        ) {
                            shapes += 1 + usize::from(
                                tag == "polygon"
                                    && a.get("width")
                                        .is_some_and(|s| s.parse::<f64>().unwrap() > 0.0),
                            );
                        }
                    }
                    if tag == "element" {
                        elements.push(a.clone());
                        hidden.push(Vec::new());
                    }
                    if tag == "attribute" && parent == Some("element") {
                        let smashed =
                            elements.last().is_some_and(|e: &BTreeMap<String, String>| {
                                e.get("smashed").is_some_and(|s| s == "yes")
                            });
                        let field = matches!(a["name"].as_str(), "NAME" | "VALUE");
                        let off = a.get("display").is_some_and(|s| s == "off");
                        if field && off {
                            hidden.last_mut().unwrap().push(a["name"].to_lowercase());
                        }
                        // An unsmashed part shows its name and value through the package text.
                        if silk
                            && !off
                            && a.get("font").is_none_or(|s| s != "fixed")
                            && (smashed || !field)
                            && shows_letters(&a, elements.last())
                        {
                            texts += 1;
                        }
                    }
                    if matches!(event, Event::Start(_)) {
                        stack.push(tag);
                    }
                }
                Event::Text(e)
                    if stack.last().is_some_and(|s| s == "text")
                        && stack.iter().any(|s| s == "package") =>
                {
                    if let Some((_, a)) = packages
                        .get_mut(&(library.clone(), package.clone()))
                        .and_then(|v| v.last_mut())
                    {
                        a.entry("content".into())
                            .or_default()
                            .push_str(&e.xml_content(quick_xml::XmlVersion::Implicit1_0).unwrap());
                    }
                }
                Event::GeneralRef(e)
                    if stack.last().is_some_and(|s| s == "text")
                        && stack.iter().any(|s| s == "package") =>
                {
                    if let Some((_, a)) = packages
                        .get_mut(&(library.clone(), package.clone()))
                        .and_then(|v| v.last_mut())
                    {
                        let raw = format!("&{};", e.decode().unwrap());
                        a.entry("content".into())
                            .or_default()
                            .push_str(&quick_xml::escape::unescape(&raw).unwrap());
                    }
                }
                Event::End(_) => {
                    stack.pop();
                }
                Event::Eof => break,
                _ => {}
            }
        }
        for (el, hidden) in elements.iter().zip(&hidden) {
            if let Some(items) = packages.get(&(el["library"].clone(), el["package"].clone())) {
                for (tag, a) in items {
                    if !a.get("layer").is_some_and(|s| {
                        matches!(s.as_str(), "21" | "22" | "25" | "26" | "27" | "28")
                    }) {
                        continue;
                    }
                    if tag == "text" {
                        let word = a.get("content").map(|s| s.to_lowercase());
                        let field = match word.as_deref() {
                            Some(">name") => Some("name"),
                            Some(">value") => Some("value"),
                            _ => None,
                        };
                        let shown = match field {
                            None => true,
                            Some(f) => {
                                el.get("smashed").is_none_or(|s| s != "yes")
                                    && !hidden.iter().any(|h| h == f)
                            }
                        };
                        // A text with an empty value is not written.
                        let content = match field {
                            Some(f) => el.get(f),
                            None => a.get("content"),
                        };
                        let letters = content.is_some_and(|c| !c.trim().is_empty());
                        if a.get("font").is_none_or(|s| s != "fixed") && shown && letters {
                            texts += 1;
                        }
                    } else {
                        shapes += 1 + usize::from(
                            tag == "polygon"
                                && a.get("width")
                                    .is_some_and(|s| s.parse::<f64>().unwrap() > 0.0),
                        );
                    }
                }
            }
        }
        for a in board_texts.iter().take(2) {
            let x: f64 = a["x"].parse().unwrap();
            let y: f64 = a["y"].parse().unwrap();
            picked.push((x, y));
            assert!(
                out.board.texts.iter().any(|t| t.component.is_none()
                    && (xml_anchor(t).0 - x).abs() < 0.001
                    && (xml_anchor(t).1 - y).abs() < 0.001),
                "{name}: board text at {x},{y}"
            );
        }
        // Qwiic Joystick has no board text on a silkscreen layer.
        assert_eq!(
            picked.len(),
            board_texts.len().min(2),
            "{name}: board text anchors"
        );
        let drawn_shapes = out
            .board
            .graphics
            .iter()
            .filter(|g| {
                let layer = match g {
                    board_model::Graphic::Path { layer, .. }
                    | board_model::Graphic::Area { layer, .. }
                    | board_model::Graphic::Line { layer, .. }
                    | board_model::Graphic::Arc { layer, .. } => *layer,
                };
                out.board.layers[layer].kind == LayerKind::Silkscreen
            })
            .count();
        let drawn_texts = out
            .board
            .texts
            .iter()
            .filter(|t| out.board.layers[t.layer].kind == LayerKind::Silkscreen)
            .count();
        assert_eq!(drawn_shapes, shapes, "{name}: shapes");
        assert_eq!(drawn_texts, texts, "{name}: texts");
        let mut notes = std::collections::BTreeSet::new();
        assert!(
            out.notes.iter().all(|n| notes.insert(&n.message)),
            "{name}: repeated note"
        );
    }
}

#[test]
fn fusion_smashed_texts_use_saved_board_positions() {
    let bytes = include_bytes!("boards/fusion/f05-bottom-rotated/f05-bottom-rotated.brd");
    let out = Eagle.read(bytes).unwrap();
    // The board's saved <attribute> elements for R2 and R4 (smashed="yes"), read from the XML:
    // their x, y, size, and rot are board coordinates, and MR90 is mirrored text turned 270 degrees.
    // Coordinates below include the centerline anchor correction at size 1.27, ratio 8.
    for (content, x, y, rotation, mirrored, side) in [
        ("R2", 30.06807325, 5.887426575, 90.0, false, Side::Top),
        ("1k", 30.15951075, 5.887426575, 90.0, false, Side::Top),
        ("R4", 11.93192675, 15.887426575, 270.0, true, Side::Bottom),
        ("4k7", 11.84048925, 15.887426575, 270.0, true, Side::Bottom),
    ] {
        let texts: Vec<_> = out
            .board
            .texts
            .iter()
            .filter(|t| t.content == content)
            .collect();
        // No duplicate at the package default position.
        assert_eq!(texts.len(), 1);
        let text = texts[0];
        assert!((text.at.x - x).abs() < 0.001);
        assert!((text.at.y - y).abs() < 0.001);
        assert!((text.rotation_deg - rotation).abs() < 0.001);
        assert!((text.height - 1.1684).abs() < 0.001);
        assert_eq!(text.mirrored, mirrored);
        assert_eq!(out.board.layers[text.layer].side, Some(side));
    }
    assert!(!out.notes.iter().any(|n| n
        .message
        .contains("element smashed attributes not interpreted")));
}

/// Whether an element's attribute shows any letters: its value, its name, or both.
fn shows_letters(
    a: &std::collections::BTreeMap<String, String>,
    element: Option<&std::collections::BTreeMap<String, String>>,
) -> bool {
    let name = a.get("name").map(String::as_str).unwrap_or_default();
    let display = a.get("display").map(String::as_str);
    let shown = match name {
        "NAME" => element.and_then(|e| e.get("name")),
        "VALUE" => element.and_then(|e| e.get("value")),
        _ if matches!(display, Some("name" | "both")) => return !name.is_empty(),
        _ => a.get("value"),
    };
    shown.is_some_and(|v| !v.trim().is_empty())
}

/// The model draws every line solid with round ends and every area full. What a file saves
/// otherwise is counted, for the shapes of the board, of its parts, and of its signals.
#[test]
fn lost_line_ends_dashes_and_hatches_are_counted() {
    let xml = r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><plain><wire x1="0" y1="0" x2="2" y2="0" width="0.2" layer="21" style="longdash"/><wire x1="0" y1="1" x2="2" y2="1" width="0.2" layer="21"/><wire x1="0" y1="2" x2="2" y2="2" width="0.2" layer="51" style="longdash"/><polygon layer="21" width="0.1" pour="hatch"><vertex x="0" y="0"/><vertex x="1" y="0"/><vertex x="0" y="1"/></polygon></plain><libraries><library name="L"><packages><package name="P"><wire x1="1" y1="2" x2="3" y2="2" width="0.2" layer="21" cap="flat"/><wire x1="1" y1="3" x2="3" y2="3" width="0.2" layer="1" style="longdash"/></package></packages></library></libraries><elements><element name="U1" library="L" package="P" x="10" y="20"/><element name="U2" library="L" package="P" x="20" y="20"/></elements><signals><signal name="N"><wire x1="5" y1="5" x2="6" y2="6" width="0.2" layer="1" curve="90" cap="flat"/></signal></signals></board></drawing></eagle>"#;
    let out = Eagle.read(xml.as_bytes()).unwrap();
    let mut lost: Vec<_> = out
        .notes
        .iter()
        .map(|n| n.message.as_str())
        .filter(|m| m.contains("drawn"))
        .collect();
    lost.sort_unstable();
    assert_eq!(
        lost,
        [
            "1 hatched drawing polygon(s) drawn solid: their hatch was omitted",
            // Two parts and the signal; two parts and the board. The line on layer 51 is not
            // drawn at all, and has its own note.
            "3 line(s) with a saved end style (cap) drawn with round ends: the end style was omitted",
            "3 line(s) with a saved line style drawn solid: the line style was omitted",
        ]
    );
}

/// Undo only the neutral box-padding compensation when checking saved board coordinates.
fn xml_anchor(t: &board_model::Text) -> (f64, f64) {
    use board_model::{HorizontalAnchor as H, TextFont, VerticalAnchor as V};
    let pen = match t.font {
        TextFont::Stroke { width, .. } => width,
        _ => 0.0,
    };
    let gap = 0.048 * t.height + 0.656 * pen;
    // The box of an Eagle text reaches 0.2 of the saved size (height and pen) past its ink.
    let trailing = 0.2 * (t.height + pen);
    let dx = match t.anchor.horizontal {
        H::Left => pen / 2.0 - gap,
        H::Right => gap - pen / 2.0 - trailing,
        H::Center => -trailing / 2.0,
    };
    let dy = match t.anchor.vertical {
        V::Bottom => pen / 2.0 - 0.13 * t.height,
        V::Top => 0.04 * t.height - pen / 2.0,
        V::Center => -0.045 * t.height,
        V::Baseline => 0.0,
    };
    let dx = if t.mirrored { -dx } else { dx };
    let (s, c) = t.rotation_deg.to_radians().sin_cos();
    (t.at.x - dx * c + dy * s, t.at.y - dx * s - dy * c)
}
