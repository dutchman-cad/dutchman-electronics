//! What a drawing, a text, and a layer keep on their way into a document: the part they belong to,
//! the pen, the font, and the purpose. A note names only what is lost. The boards are our own CC0
//! Altium boards, and the numbers are those of their README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Graphic, HorizontalAnchor, LayerPurpose, ReadOutcome, StrokeFont, TextAnchor, TextFont,
    VerticalAnchor,
};
use dutchman_board_core::Budget;
use dutchman_board_model::{validate, Board, Document, FontRef, LayerKind, LayerRole, ObjectKind};
use std::path::Path;

fn read(name: &str) -> ReadOutcome {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let bytes = std::fs::read(root.join(format!("{name}.PcbDoc"))).unwrap();
    altium_pcbdoc::Altium.read_with_mechanical(&bytes).unwrap()
}

fn converted(read: &ReadOutcome) -> Document {
    let doc = board_neutral::convert_read(read).unwrap();
    let findings = validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    doc
}

fn board(doc: &Document) -> &Board {
    &doc.boards["board"]
}

/// The notes at this path or below it that say that a detail changed.
fn changed(doc: &Document, path: &str) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for note in &doc.notes {
        for at in &note.field_paths {
            let detail = at.strip_prefix(path).filter(|d| d.starts_with('/'));
            if let Some(detail) = detail.filter(|_| note.code == "target.feature_dropped") {
                found.push((detail.to_string(), note.message.clone()));
            }
        }
    }
    found
}

/// The loss notes at this path.
fn lost<'a>(doc: &'a Document, path: &str) -> Vec<&'a str> {
    doc.notes
        .iter()
        .filter(|n| n.code == "target.feature_dropped")
        .filter(|n| n.field_paths.iter().any(|p| p == path))
        .map(|n| n.message.as_str())
        .collect()
}

fn owner(graphic: &mut Graphic) -> &mut Option<String> {
    match graphic {
        Graphic::Path { owner, .. }
        | Graphic::Area { owner, .. }
        | Graphic::Line { owner, .. }
        | Graphic::Arc { owner, .. } => owner,
    }
}

#[test]
fn a_drawing_keeps_its_part_and_has_no_note() {
    // small-board: R1, R2, and R3 own one overlay line each, and three drawings are free.
    let mut source = read("small-board");
    let doc = converted(&source);
    let mut owned = Vec::new();
    for (i, graphic) in source.board.graphics.iter_mut().enumerate() {
        let made = &board(&doc).graphics[&format!("graphic-{i}")];
        let part = made.owner.as_ref().map(|o| {
            assert_eq!(o.kind, ObjectKind::Component);
            board(&doc).components[&o.id].designator.clone()
        });
        assert_eq!(part, *owner(graphic), "{i}");
        assert!(lost(&doc, &format!("/graphics/{i}/owner")).is_empty());
        owned.extend(part);
    }
    owned.sort_unstable();
    assert_eq!(owned, ["R1", "R2", "R3"]);
    assert_eq!(source.board.graphics.len(), 6);
}

#[test]
fn a_drawing_whose_part_is_not_certain_stays_free_with_a_note() {
    let mut source = read("small-board");
    let i = source
        .board
        .graphics
        .iter_mut()
        .position(|g| owner(g).as_deref() == Some("R1"))
        .unwrap();
    let path = format!("/graphics/{i}/owner");
    let free = |source: &ReadOutcome, words: &str| {
        let doc = converted(source);
        let graphic = &board(&doc).graphics[&format!("graphic-{i}")];
        assert!(graphic.owner.is_none());
        let [note] = lost(&doc, &path)[..] else {
            panic!("{:?}", doc.notes)
        };
        assert!(note.contains(words), "{note}");
    };
    *owner(&mut source.board.graphics[i]) = Some("R9".into());
    free(&source, "No part of the board is named \"R9\"");
    *owner(&mut source.board.graphics[i]) = Some("R1".into());
    for part in &mut source.board.components {
        part.designator = "R1".into();
    }
    free(&source, "More than one part is named \"R1\"");
}

#[test]
fn a_part_that_is_left_out_frees_its_drawings_and_texts() {
    let mut source = read("one-resistor-silkscreen");
    // Farther out than any coordinate of the document may be.
    source.board.components[0].at.x = 200_000.0;
    let doc = converted(&source);
    assert!(board(&doc).components.is_empty());
    assert!(!board(&doc).graphics.is_empty() && !board(&doc).texts.is_empty());
    for (kind, id) in [("graphics", "graphic-0"), ("texts", "text-0")] {
        let [note] = lost(&doc, &format!("/boards/board/{kind}/{id}/owner"))[..] else {
            panic!("{:?}", doc.notes)
        };
        assert!(note.contains("was left out"), "{note}");
    }
}

#[test]
fn a_text_keeps_its_pen_its_font_and_its_part() {
    // mech-layer-kinds: two stroke texts of R1 on Top Designator, 0.5 mm high with a pen of
    // 0.08 mm, and 1.524 mm high with one of 0.254 mm.
    let doc = converted(&read("mech-layer-kinds"));
    for (height, pen) in [(0.5, 0.08), (1.524, 0.254)] {
        let on = |t: &&dutchman_board_model::Text| {
            let layer = &board(&doc).layers[&t.layer];
            layer.name.as_deref() == Some("Top Designator") && (t.size - height).abs() <= 0.001
        };
        let text = board(&doc).texts.values().find(on).unwrap();
        assert!((text.pen_width.unwrap() - pen).abs() <= 0.001);
        assert_eq!(text.owner.as_ref().unwrap().id, "component-0");
        assert!(matches!(&text.font, Some(FontRef::Stroke { name, .. }) if name == "Default"));
    }
}

#[test]
fn a_text_note_names_what_is_lost_and_nothing_else() {
    let mut source = read("one-resistor-silkscreen");
    let i = source
        .board
        .texts
        .iter()
        .position(|t| t.content == "R1")
        .unwrap();
    // The text is in the document, so each note is on its detail, and none is on the whole text.
    let path = format!("/boards/board/texts/text-{i}");
    let says = |source: &ReadOutcome| {
        let doc = converted(source);
        for whole in [&path, &format!("/texts/{i}")] {
            assert!(lost(&doc, whole).is_empty(), "{:?}", doc.notes);
        }
        changed(&doc, &path)
    };
    let text = &mut source.board.texts[i];
    text.font = TextFont::Stroke {
        width: 0.2,
        font: StrokeFont::KiCadBold,
    };
    text.anchor = TextAnchor {
        horizontal: HorizontalAnchor::Left,
        vertical: VerticalAnchor::Bottom,
    };
    // Every field of this text is in the document.
    assert!(says(&source).is_empty());
    let doc = converted(&source);
    let made = &board(&doc).texts[&format!("text-{i}")];
    assert_eq!((made.pen_width, made.bold), (Some(0.2), Some(true)));
    assert!(matches!(&made.font, Some(FontRef::Stroke { name, .. }) if name == "KiCad Font"));

    // Each real loss has its words, and only those.
    source.board.texts[i].anchor = TextAnchor::default();
    let notes = says(&source);
    let [(detail, note)] = &notes[..] else {
        panic!("{notes:?}")
    };
    assert_eq!(detail, "/position");
    assert!(note.contains("letters stand on"), "{note}");
    let text = &mut source.board.texts[i];
    text.anchor.vertical = VerticalAnchor::Top;
    text.font = TextFont::TrueType {
        name: "Sample Sans".into(),
        bold: false,
        italic: true,
    };
    let notes = says(&source);
    let [(font, named), (place, starts)] = &notes[..] else {
        panic!("{notes:?}")
    };
    assert_eq!((font.as_str(), place.as_str()), ("/font", "/position"));
    assert!(named.contains("\"Sample Sans\""), "{named}");
    assert!(starts.contains("empty space beside"), "{starts}");
    let text = &mut source.board.texts[i];
    text.font = TextFont::Stroke {
        width: 0.2,
        font: StrokeFont::KiCad,
    };
    text.knockout = true;
    text.knockout_margin = Some(0.3);
    let notes = says(&source);
    let [(detail, note)] = &notes[..] else {
        panic!("{notes:?}")
    };
    assert_eq!(detail, "/knockout");
    assert!(note.contains("box behind"), "{note}");
}

#[test]
fn a_truetype_text_keeps_its_font_name_and_style() {
    // Three boards with one text each in DejaVu Sans Mono, 2.000 mm high: plain, bold, and
    // italic. one-ttf-text has "TTF" in Arial, which the board does not embed.
    for (name, family, bold, italic) in [
        ("one-dejavu-text", "DejaVu Sans Mono", None, None),
        ("one-dejavu-bold-text", "DejaVu Sans Mono", Some(true), None),
        (
            "one-dejavu-italic-text",
            "DejaVu Sans Mono",
            None,
            Some(true),
        ),
        ("one-ttf-text", "Arial", None, None),
    ] {
        let doc = converted(&read(name));
        let text = board(&doc).texts.values().next().unwrap();
        assert_eq!(
            text.font,
            Some(FontRef::TrueType {
                resource: None,
                name: family.into()
            }),
            "{name}"
        );
        assert_eq!((text.bold, text.italic), (bold, italic), "{name}");
        // The document keeps the em. DejaVu Sans Mono: 2 x 2048 / 2384. Arial is not in the
        // file, so its em is estimated at 0.819 of the height.
        let em = if family == "Arial" { 1.638 } else { 1.718 };
        assert!((text.size - em).abs() <= 0.001, "{name}: {}", text.size);
        let estimated = doc.notes.iter().any(|n| n.code == "geometry.approximated");
        assert_eq!(estimated, family == "Arial", "{name}");
    }
}

#[test]
fn a_damaged_font_file_gives_an_estimated_size() {
    let mut source = read("one-dejavu-text");
    source.fonts[0].data.truncate(10);
    let doc = converted(&source);
    let text = &board(&doc).texts["text-0"];
    assert!((text.size - 1.638).abs() <= 0.001, "{}", text.size);
    assert!(doc.notes.iter().any(|n| n.code == "geometry.approximated"));
}

#[test]
fn a_font_without_a_name_is_not_stated() {
    let mut source = read("one-dejavu-text");
    source.board.texts[0].font = TextFont::TrueType {
        name: String::new(),
        bold: false,
        italic: false,
    };
    let doc = converted(&source);
    assert!(board(&doc).texts["text-0"].font.is_none());
    let notes = changed(&doc, "/boards/board/texts/text-0");
    let unnamed =
        |(detail, note): &(String, String)| detail == "/font" && note.contains("has no name");
    assert!(notes.iter().any(unnamed), "{notes:?}");
}

#[test]
fn a_layer_keeps_its_purpose_and_its_pair() {
    // mech-layer-kinds has four pairs by hand: Courtyard, Assembly, Component Outline, and
    // Designator, on top and bottom.
    let source = read("mech-layer-kinds");
    let doc = converted(&source);
    let find = |name: &str| {
        let layers = source.board.layers.iter();
        let i = layers
            .enumerate()
            .find(|(_, l)| l.name == name)
            .map(|(i, _)| i)
            .unwrap();
        (i, &board(&doc).layers[&format!("layer-{i}")])
    };
    for (name, kind, word) in [
        ("Courtyard", LayerKind::Courtyard, None),
        ("Assembly", LayerKind::Fabrication, None),
        (
            "Component Outline",
            LayerKind::Mechanical,
            Some("component outline"),
        ),
        ("Designator", LayerKind::Mechanical, Some("designator")),
    ] {
        let (top, made) = find(&format!("Top {name}"));
        let (bottom, other) = find(&format!("Bottom {name}"));
        assert_eq!((made.kind, other.kind), (kind, kind));
        assert_eq!(made.paired_layer, Some(format!("layer-{bottom}")));
        assert_eq!(other.paired_layer, Some(format!("layer-{top}")));
        assert_eq!(
            made.roles.contains(&LayerRole::Assembly),
            name == "Assembly"
        );
        // Only a purpose that the document has no word for is lost.
        let note = lost(&doc, &format!("/layers/{top}")).join("|");
        match word {
            Some(word) => assert!(note.contains(word) && !note.contains("paired"), "{note}"),
            None => assert_eq!(note, ""),
        }
    }
    // The copper keeps its place in the stack, so it loses nothing.
    let (copper, _) = find("Top Layer");
    assert!(lost(&doc, &format!("/layers/{copper}")).is_empty());
}

#[test]
fn a_pair_that_is_not_mutual_has_a_note() {
    let mut source = read("mech-layer-kinds");
    let layers = &mut source.board.layers;
    let of = |layers: &[board_model::Layer], name: &str| {
        layers.iter().position(|l| l.name == name).unwrap()
    };
    let top = of(layers, "Top Courtyard");
    let bottom = of(layers, "Bottom Courtyard");
    assert_eq!(layers[top].purpose, Some(LayerPurpose::Courtyard));
    layers[bottom].pair = None;
    let doc = converted(&source);
    assert_eq!(
        board(&doc).layers[&format!("layer-{top}")].paired_layer,
        None
    );
    let note = lost(&doc, &format!("/layers/{top}")).join("|");
    assert!(
        note.contains("paired with") && !note.contains("purpose"),
        "{note}"
    );
}

#[test]
fn circuit_json_keeps_part_lines_in_board_coordinates() {
    for name in ["small-board", "one-resistor-silkscreen"] {
        let doc = converted(&read(name));
        let encoded =
            dutchman_board_format_tscircuit::encode(&doc, &Budget::default(), false).unwrap();
        let elements: serde_json::Value = serde_json::from_slice(&encoded.bytes).unwrap();
        for (id, graphic) in &board(&doc).graphics {
            let path = format!("/boards/board/graphics/{id}");
            let expected = graphic
                .owner
                .as_ref()
                .map(|o| format!("board/{}", o.id))
                .unwrap_or_default();
            let written: Vec<_> = elements
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| {
                    [
                        "pcb_silkscreen_line_id",
                        "pcb_silkscreen_path_id",
                        "pcb_silkscreen_circle_id",
                        "pcb_silkscreen_rect_id",
                    ]
                    .iter()
                    .any(|key| {
                        e.get(*key)
                            .and_then(serde_json::Value::as_str)
                            .is_some_and(|p| p == path || p.starts_with(&format!("{path}/")))
                    })
                })
                .collect();
            assert!(!written.is_empty(), "{name}: {path}");
            for e in written {
                assert_eq!(e["pcb_component_id"], expected);
                if name == "one-resistor-silkscreen" && graphic.owner.is_some() {
                    for (key, value) in [
                        ("x1", 24.0),
                        ("y1", 15.8),
                        ("x2", 26.0),
                        ("y2", 15.8),
                        ("stroke_width", 0.15),
                    ] {
                        assert!((e[key].as_f64().unwrap() - value).abs() <= 0.001);
                    }
                }
            }
            assert!(!encoded
                .notes
                .iter()
                .any(|n| n.field_paths.contains(&format!("{path}/owner"))));
        }
    }
}
