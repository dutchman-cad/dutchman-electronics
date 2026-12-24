//! Dimensions, on our CC0 Fusion board `f03-smd` with `<dimension>` elements added.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{
    DimensionKind, Graphic, InputFormat, LayerKind, LayerMap, Point, ReadOutcome, Severity,
    TextFont,
};
use eagle_brd::Eagle;

const BOARD: &str = include_str!("boards/fusion/f03-smd/f03-smd.brd");
/// Level ends 20 mm apart; the line is 4 mm above them.
const LEVEL: &str = r#"<dimension x1="2" y1="10" x2="22" y2="10" x3="12" y3="14" textsize="1" textratio="15" layer="47" width="0.1"/>"#;
/// Upright ends 12.7 mm apart; the line is 3 mm to the left. It states no width and no ratio.
const UPRIGHT: &str = r#"<dimension x1="5" y1="2" x2="5" y2="14.7" x3="2" y3="8.35" textsize="1.5" layer="47" unit="inch"/>"#;

fn with(plain: &str) -> String {
    assert!(BOARD.contains("<plain>"));
    BOARD.replace("<plain>", &format!("<plain>{plain}"))
}

fn read(plain: &str) -> ReadOutcome {
    Eagle.read(with(plain).as_bytes()).unwrap()
}

fn near(a: Point, x: f64, y: f64) {
    assert!(
        (a.x - x).abs() < 0.001 && (a.y - y).abs() < 0.001,
        "{a:?} is not ({x}, {y})"
    );
}

/// The ends and the width of each line of the dimension at `index`.
fn lines(out: &ReadOutcome, index: usize) -> Vec<(Point, Point, f64)> {
    out.board.dimensions[index]
        .graphics
        .iter()
        .map(|i| match &out.board.graphics[*i] {
            Graphic::Line {
                from, to, width, ..
            } => (*from, *to, *width),
            other => panic!("{other:?}"),
        })
        .collect()
}

fn notes<'a>(out: &'a ReadOutcome, words: &str) -> Vec<(Severity, &'a str)> {
    out.notes
        .iter()
        .filter(|n| n.message.contains(words))
        .map(|n| (n.severity, n.message.as_str()))
        .collect()
}

#[test]
fn ends_place_and_length_are_kept() {
    let out = read(&format!("{LEVEL}{UPRIGHT}"));
    let board = &out.board;
    assert_eq!(board.dimensions.len(), 2, "{:?}", out.notes);

    let level = &board.dimensions[0];
    assert_eq!(level.kind, DimensionKind::Aligned);
    assert_eq!(board.layers[level.layer].name, "Measures");
    near(level.from, 2.0, 10.0);
    near(level.to, 22.0, 10.0);
    // Above the ends is to the left of the way from the first to the second.
    assert!((level.height + 4.0).abs() < 0.001);
    assert!((level.line_width - 0.1).abs() < 1e-9);
    let text = &board.texts[level.text.unwrap()];
    assert_eq!((text.content.as_str(), text.layer), ("20", level.layer));
    assert!((text.height - 1.0).abs() < 1e-9 && text.rotation_deg == 0.0);
    assert!(
        matches!(text.font, TextFont::Stroke { width, .. } if (width - 0.15).abs() < 1e-9),
        "{:?}",
        text.font
    );
    near(text.at, 12.0, 15.15);
    let drawn = lines(&out, 0);
    assert_eq!(drawn.len(), 7);
    assert!(drawn.iter().all(|(_, _, w)| (w - 0.1).abs() < 1e-9));
    near(drawn[0].0, 2.0, 10.0);
    near(drawn[0].1, 2.0, 14.5);
    near(drawn[1].0, 22.0, 10.0);
    near(drawn[1].1, 22.0, 14.5);
    near(drawn[2].0, 2.0, 14.0);
    near(drawn[2].1, 22.0, 14.0);
    // The wings are 0.5 mm long, 27.5 degrees from the line, and open toward its middle.
    for (tip, end, _) in &drawn[3..5] {
        near(*tip, 2.0, 14.0);
        assert!((end.x - 2.4435).abs() < 0.001 && ((end.y - 14.0).abs() - 0.2309).abs() < 0.001);
    }
    for (tip, end, _) in &drawn[5..7] {
        near(*tip, 22.0, 14.0);
        assert!((end.x - 21.5565).abs() < 0.001);
    }

    let upright = &board.dimensions[1];
    near(upright.from, 5.0, 2.0);
    near(upright.to, 5.0, 14.7);
    assert!((upright.height + 3.0).abs() < 0.001);
    // No width is stated: the stroke of the text, 8 percent of 1.5 mm.
    assert!((upright.line_width - 0.12).abs() < 1e-9);
    let text = &board.texts[upright.text.unwrap()];
    // 12.7 mm in inches.
    assert_eq!((text.content.as_str(), text.rotation_deg), ("0.5", 90.0));
    let drawn = lines(&out, 1);
    near(drawn[2].0, 2.0, 2.0);
    near(drawn[2].1, 2.0, 14.7);
}

#[test]
fn a_dimension_that_is_kept_whole_has_no_loss_note() {
    let out = read(LEVEL);
    let dropped = |out: &ReadOutcome| {
        notes(out, "dimension")
            .iter()
            .filter(|(severity, message)| {
                *severity == Severity::Dropped && !message.contains("3D package")
            })
            .count()
    };
    assert_eq!(dropped(&out), dropped(&read("")));
    assert_eq!(
        notes(&out, "do not follow the board"),
        [(
            Severity::Warning,
            "1 dimension(s) are drawn as lines, arrows, and text that do not follow the board when it changes"
        )]
    );
    assert_eq!(notes(&out, "that we chose").len(), 1);
    assert_eq!(notes(&out, "state no unit").len(), 1);
    assert!(notes(&out, "state no line width").is_empty());
    assert!(notes(&out, "state no text ratio").is_empty());

    let out = read(UPRIGHT);
    assert!(notes(&out, "state no unit").is_empty());
    assert_eq!(notes(&out, "state no line width").len(), 1);
    assert_eq!(notes(&out, "state no text ratio").len(), 1);
}

#[test]
fn what_our_sources_do_not_show_is_omitted_with_its_reason() {
    let before = read("");
    for (from, to, reason) in [
        (
            "layer=\"47\"",
            "layer=\"47\" dtype=\"horizontal\"",
            "what its type measures",
        ),
        ("y2=\"10\"", "y2=\"13\"", "slanted ends"),
        ("x3=\"12\"", "x3=\"15\"", "not beside the middle"),
        ("x2=\"22\"", "x2=\"2\"", "at one place"),
        ("textsize=\"1\"", "", "text size or stroke"),
        ("textratio=\"15\"", "textratio=\"0\"", "text size or stroke"),
        ("width=\"0.1\"", "width=\"-1\"", "its line width"),
        ("layer=\"47\"", "layer=\"1\"", "on this layer"),
        ("layer=\"47\"", "layer=\"20\"", "on this layer"),
        ("layer=\"47\"", "layer=\"29\"", "on this layer"),
        ("layer=\"47\"", "layer=\"37\"", "on this layer"),
        ("layer=\"47\"", "layer=\"none\"", "on this layer"),
    ] {
        assert!(LEVEL.contains(from));
        let out = read(&LEVEL.replace(from, to));
        assert!(out.board.dimensions.is_empty(), "{to}");
        assert_eq!(out.board.graphics, before.board.graphics, "{to}");
        assert_eq!(out.board.texts, before.board.texts, "{to}");
        let said = notes(&out, "1 dimension annotation on layer");
        assert_eq!(said.len(), 1, "{to}: {:?}", out.notes);
        assert_eq!(said[0].0, Severity::Dropped);
        assert!(
            said[0].1.contains("omitted") && said[0].1.contains(reason),
            "{to}: {}",
            said[0].1
        );
    }
}

#[test]
fn a_setting_without_a_source_is_named() {
    let more = LEVEL.replace("layer=", "visible=\"yes\" unit=\"mic\" layer=");
    let out = read(&more);
    assert_eq!(out.board.dimensions.len(), 1);
    assert_eq!(
        notes(&out, "settings that our sources do not explain"),
        [(
            Severity::Dropped,
            "1 dimension(s) have settings that our sources do not explain, which are omitted: unit and visible"
        )]
    );
}

#[test]
fn past_the_limit_dimensions_are_counted() {
    let out = read(&LEVEL.repeat(10_002));
    assert_eq!(out.board.dimensions.len(), 10_000);
    assert_eq!(
        notes(&out, "more than we keep"),
        [(
            Severity::Dropped,
            "2 dimension(s) omitted: the board has more than we keep"
        )]
    );
}

#[test]
fn a_silkscreen_dimension_is_drawn_there() {
    let out = read(&LEVEL.replace("layer=\"47\"", "layer=\"21\""));
    let layer = out.board.dimensions[0].layer;
    assert_eq!(out.board.layers[layer].kind, LayerKind::Silkscreen);
}

#[test]
fn a_layer_map_never_leaves_a_dimension_with_other_lines() {
    // The bottom copper becomes silkscreen, so its drawings join the board's.
    let bottom = r#"<wire x1="1" y1="1" x2="3" y2="1" width="0.2" layer="16"/>"#;
    let xml = with(&format!("{bottom}{LEVEL}"));
    let plain = Eagle.read(xml.as_bytes()).unwrap();
    let name = &plain
        .board
        .layers
        .iter()
        .find(|l| l.kind == LayerKind::Copper && l.side == Some(board_model::Side::Bottom))
        .unwrap()
        .name;
    let map = LayerMap::parse(&format!("{name}=silkscreen-bottom")).unwrap();
    let mapped = Eagle.read_mapped(xml.as_bytes(), &map).unwrap();
    for d in &mapped.board.dimensions {
        for i in &d.graphics {
            assert!(matches!(
                &mapped.board.graphics[*i],
                Graphic::Line { layer, .. } if *layer == d.layer
            ));
        }
    }
}
