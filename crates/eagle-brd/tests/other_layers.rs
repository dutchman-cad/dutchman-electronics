//! Drawings on the layers beside copper, silkscreen, mask and paste: what is read onto a
//! mechanical or fabrication layer of the same name, and what is left out, with which note.
//! Our CC0 Fusion board `f03-smd` carries the standard layer table; the drawings are added here.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Graphic, InputFormat, LayerKind, LayerMap, ReadOutcome, Severity, Side};
use eagle_brd::Eagle;

const BOARD: &str = include_str!("boards/fusion/f03-smd/f03-smd.brd");

fn with(plain: &str) -> String {
    assert!(BOARD.contains("<plain>") && BOARD.contains("</layers>"));
    BOARD
        .replace(
            "</layers>",
            r#"<layer number="100" name="tArt" color="7" fill="1" visible="yes" active="yes"/></layers>"#,
        )
        .replace("<plain>", &format!("<plain>{plain}"))
}

fn read(plain: &str) -> ReadOutcome {
    Eagle.read(with(plain).as_bytes()).unwrap()
}

fn wire(layer: u8) -> String {
    format!(r#"<wire x1="1" y1="1" x2="3" y2="1" width="0.2" layer="{layer}"/>"#)
}

fn layer_of(g: &Graphic) -> usize {
    match g {
        Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. }
        | Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. } => *layer,
    }
}

fn drawn_on(out: &ReadOutcome, name: &str) -> usize {
    out.board
        .graphics
        .iter()
        .filter(|g| out.board.layers[layer_of(g)].name == name)
        .count()
}

fn said(out: &ReadOutcome, severity: Severity, start: &str, holds: &str) -> bool {
    out.notes.iter().any(|n| {
        n.severity == severity && n.message.starts_with(start) && n.message.contains(holds)
    })
}

#[test]
fn documentation_layers_keep_their_drawings_and_names() {
    let mut plain: String = [47, 48, 49, 51, 52, 100].into_iter().map(wire).collect();
    plain.push_str(r#"<text x="2" y="2" size="1" layer="100">note</text>"#);
    let out = read(&plain);
    for name in [
        "Measures",
        "Document",
        "Reference",
        "tDocu",
        "bDocu",
        "tArt",
    ] {
        assert_eq!(drawn_on(&out, name), 1, "{name}: {:?}", out.notes);
    }
    let layer = |name: &str| out.board.layers.iter().find(|l| l.name == name).unwrap();
    assert_eq!(layer("Document").kind, LayerKind::Other);
    assert_eq!(layer("Document").side, None);
    assert_eq!(layer("tArt").side, Some(Side::Top));
    assert!(out
        .board
        .texts
        .iter()
        .any(|t| t.content == "note" && out.board.layers[t.layer].name == "tArt"));
    assert!(!out.notes.iter().any(|n| n.message.contains("on layer")));
}

#[test]
fn each_keepout_layer_has_its_own_note() {
    let plain: String = [39, 40, 41, 42, 43, 43].into_iter().map(wire).collect();
    let before = read("").board.graphics.len();
    let out = read(&plain);
    assert_eq!(out.board.graphics.len(), before);
    assert!(out.board.keepouts.is_empty());
    for (start, name) in [
        ("1 drawings on layer 39", "tKeepout"),
        ("1 drawings on layer 40", "bKeepout"),
        ("1 drawings on layer 41", "tRestrict"),
        ("1 drawings on layer 42", "bRestrict"),
        ("2 drawings on layer 43", "vRestrict"),
    ] {
        assert!(
            said(&out, Severity::Dropped, start, name),
            "{:?}",
            out.notes
        );
        assert!(said(&out, Severity::Dropped, start, "nothing is checked"));
        // Only the restriction layers of the two copper sides concern a pour.
        assert_eq!(
            said(&out, Severity::Dropped, start, "A copper pour may cover"),
            matches!(name, "tRestrict" | "bRestrict"),
            "{name}"
        );
    }
}

#[test]
fn layers_that_would_cut_the_board_warn() {
    let out = read(&wire(46));
    assert!(
        said(
            &out,
            Severity::Warning,
            "1 drawings on layer 46 (Milling) omitted",
            "cut"
        ),
        "{:?}",
        out.notes
    );
}

#[test]
fn each_reason_has_its_own_note() {
    let plain = [
        wire(23),
        r#"<text x="2" y="2" size="1" layer="21" font="fixed">A</text>"#.into(),
        r#"<rectangle x1="1" y1="1" x2="3" y2="2" layer="21" rot="MR90"/>"#.into(),
        r#"<wire x1="1" y1="1" x2="3" y2="1" width="0" layer="48"/>"#.into(),
        r#"<polygon width="0.2" layer="48"><vertex x="1" y="1"/></polygon>"#.into(),
    ]
    .concat();
    let out = read(&plain);
    for (start, reason) in [
        (
            "1 wire on layer 23 (tOrigins) omitted",
            "do not draw this layer",
        ),
        ("1 text on layer 21 (tPlace) omitted", "fixed font"),
        (
            "1 rectangle on layer 21 (tPlace) omitted",
            "unmeasured mirror flag",
        ),
        ("1 wire on layer 48 (Document) omitted", "no width"),
        ("1 polygon on layer 48 (Document) omitted", "broken"),
    ] {
        assert!(
            said(&out, Severity::Dropped, start, reason),
            "{:?}",
            out.notes
        );
    }
}

#[test]
fn texts_with_an_empty_value_are_not_written() {
    let xml = r#"<eagle version="9"><drawing><board><plain/><libraries><library name="L"><packages><package name="P"><text x="0" y="0" size="1" layer="27">&gt;VALUE</text></package></packages></library></libraries><elements><element name="R1" value="" library="L" package="P" x="1" y="2" smashed="yes"><attribute name="VALUE" x="3" y="4" size="1" layer="27"/></element><element name="R2" value="" library="L" package="P" x="5" y="6"/></elements></board></drawing></eagle>"#;
    let out = Eagle.read(xml.as_bytes()).unwrap();
    assert!(out.board.texts.is_empty(), "{:?}", out.board.texts);
    assert!(
        said(
            &out,
            Severity::Info,
            "2 texts have an empty value",
            "nothing is missing"
        ),
        "{:?}",
        out.notes
    );
}

#[test]
fn a_bottom_part_on_a_user_layer_of_one_side_warns() {
    let xml = r#"<eagle version="9"><drawing><layers><layer number="100" name="tArt" active="yes"/></layers><board><libraries><library name="L"><packages><package name="P"><circle x="1" y="0" radius="1" width="0.1" layer="100"/></package></packages></library></libraries><elements><element name="U1" library="L" package="P" x="10" y="20" rot="MR0"/></elements></board></drawing></eagle>"#;
    let out = Eagle.read(xml.as_bytes()).unwrap();
    assert_eq!(drawn_on(&out, "tArt"), 1);
    assert!(
        said(
            &out,
            Severity::Warning,
            "1 drawings of bottom parts",
            "layer 100 (tArt)"
        ),
        "{:?}",
        out.notes
    );
}

#[test]
fn a_mapping_can_still_leave_a_documentation_layer_out() {
    let xml = with(&[wire(48), wire(49)].concat());
    let map = LayerMap::parse("Document=none").unwrap();
    let out = Eagle.read_mapped(xml.as_bytes(), &map).unwrap();
    assert_eq!(drawn_on(&out, "Document"), 0);
    assert_eq!(drawn_on(&out, "Reference"), 1);
}
