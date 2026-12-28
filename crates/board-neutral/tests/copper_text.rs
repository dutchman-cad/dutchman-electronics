//! Text on copper: its letters are copper, so they keep the shape they have in the source or are
//! left out with a note. The boards are our own, with a text moved to copper in memory, because
//! none of them has text on copper in an embedded font. The numbers come from their README.txt,
//! from the Gerber file Altium wrote for one of them, from the STEP file KiCad wrote for another,
//! and from the glyph tables of the embedded DejaVu Sans Mono, which the comments name.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Contour, CopperItem, InputFormat, LayerKind, ReadOutcome, Segment, Side, StrokeFont, TextFont,
};
use board_neutral::{convert, convert_read, convert_read_within};
use dutchman_board_core::{Budget, Disposition, Note, RefusalKind};
use dutchman_board_model::{validate, Curve, CurveUse, Document, NetRef, Region};
use std::path::Path;

const TOLERANCE: f64 = 0.001;

fn bytes(path: &str) -> Vec<u8> {
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(path)).unwrap()
}

fn altium(name: &str) -> ReadOutcome {
    altium_pcbdoc::Altium
        .read(&bytes(&format!("altium-pcbdoc/tests/boards/{name}.PcbDoc")))
        .unwrap()
}

fn kicad(name: &str) -> ReadOutcome {
    let file = bytes(&format!("kicad-pcb/tests/boards/{name}.kicad_pcb"));
    kicad_pcb::KiCad.read(&file).unwrap()
}

/// The copper layer on one face.
fn copper_layer(read: &ReadOutcome, side: Side) -> usize {
    let on_side = |l: &board_model::Layer| l.kind == LayerKind::Copper && l.side == Some(side);
    read.board.layers.iter().position(on_side).unwrap()
}

/// `one-dejavu-text` with its text (height 2.000 at (10, 10)) on the top copper.
fn dejavu(content: &str) -> ReadOutcome {
    let mut read = altium("one-dejavu-text");
    let top = copper_layer(&read, Side::Top);
    let text = &mut read.board.texts[0];
    text.layer = top;
    text.content = content.into();
    read
}

/// Converts and checks that the document is valid.
fn converted(read: &ReadOutcome) -> Document {
    let doc = convert_read(read).unwrap();
    let findings = validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    doc
}

/// The letters of text `i` in the document.
fn letters(doc: &Document, i: usize) -> &[Region] {
    &doc.boards["board"].copper_regions[&format!("copper-text-{i}")].regions
}

/// The corners of a contour of straight lines.
fn corners(path: &[CurveUse]) -> Vec<(f64, f64)> {
    let corner = |used: &CurveUse| {
        let Curve::Line { start, end } = &used.curve else {
            panic!("{used:?}")
        };
        let p = if used.reversed { end } else { start };
        (p.x, p.y)
    };
    path.iter().map(corner).collect()
}

type Box4 = [f64; 4];

/// Smallest x and y, then largest x and y.
fn bounds(points: impl IntoIterator<Item = (f64, f64)>) -> Box4 {
    let empty = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    points.into_iter().fold(empty, |b, (x, y)| {
        [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]
    })
}

fn ink(regions: &[Region]) -> Box4 {
    bounds(regions.iter().flat_map(|r| corners(&r.outer)))
}

fn assert_box(got: Box4, want: Box4, tolerance: f64) {
    let same = got
        .iter()
        .zip(want)
        .all(|(g, w)| (g - w).abs() <= tolerance);
    assert!(same, "{got:?} is not {want:?} within {tolerance} mm");
}

fn area(points: &[(f64, f64)]) -> f64 {
    let next = points.iter().cycle().skip(1);
    let twice: f64 = points
        .iter()
        .zip(next)
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum();
    (twice / 2.0).abs()
}

fn region_area(r: &Region) -> f64 {
    let holes: f64 = r.holes.iter().map(|h| area(&corners(h))).sum();
    area(&corners(&r.outer)) - holes
}

fn at<'a>(notes: &'a [Note], path: &str) -> Vec<&'a Note> {
    let here = |n: &&Note| n.field_paths.iter().any(|p| p == path);
    notes.iter().filter(here).collect()
}

/// Checks that text 0 is neither copper nor text, and that its one note gives this reason.
fn assert_left_out(doc: &Document, reason: &str) {
    let board = &doc.boards["board"];
    assert!(board.copper_regions.is_empty(), "{reason}");
    assert!(board.texts.is_empty(), "{reason}");
    let notes = at(&doc.notes, "/texts/0");
    let [note] = notes.as_slice() else {
        panic!("{reason}: {notes:?}")
    };
    assert_eq!(note.code, "target.feature_dropped");
    assert!(
        note.message.contains("is on copper and is left out") && note.message.contains(reason),
        "{reason}: {}",
        note.message
    );
}

#[test]
fn a_copper_text_becomes_the_outlines_of_its_letters() {
    let read = dejavu("DejaVu");
    let doc = converted(&read);
    let letters = letters(&doc, 0);
    // D, e, j with its dot, a, V, and u.
    assert_eq!(letters.len(), 7);
    // README.txt gives Altium's own box of this text. It is up to 0.003 mm smaller than the font
    // file says, as `BOX_TOLERANCE` in the reader's text tests records.
    assert_box(ink(letters), [10.000, 9.643, 15.936, 11.305], 0.005);
    // The font file: the ink of "DejaVu" is x 137 to 7216 and y -426 to 1556 units, and 2 mm
    // are 2384 units (`hhea` ascender 1901, descender -483).
    assert_box(
        ink(letters),
        [10.0, 9.642617, 15.938758, 11.305369],
        TOLERANCE,
    );

    // It is copper on its layer, on no net, and no text beside it.
    let board = &doc.boards["board"];
    let region = &board.copper_regions["copper-text-0"];
    assert_eq!(region.layer, format!("layer-{}", read.board.texts[0].layer));
    assert!(read.board.nets_stated);
    assert_eq!(region.net, NetRef::Unconnected);
    assert!(board.texts.is_empty());

    let notes = at(&doc.notes, "/texts/0");
    let [note] = notes.as_slice() else {
        panic!("{notes:?}")
    };
    assert_eq!(note.code, "target.intent_flattened");
    assert_eq!(note.disposition, Disposition::Approximated);
    assert_eq!(note.error_bound, Some(TOLERANCE));
    assert!(note.message.contains("\"DejaVu\"") && note.message.contains("no longer editable"));
}

#[test]
fn a_frame_on_copper_has_the_ink_of_altiums_gerber() {
    let mut read = altium("text-frames");
    let top = copper_layer(&read, Side::Top);
    let place = |t: &board_model::Text| {
        t.content == "SAMPLE TEXT"
            && matches!(t.font, TextFont::TrueType { .. })
            && (t.at.x - 3.0).abs() <= TOLERANCE
    };
    let i = read.board.texts.iter().position(place).unwrap();
    read.board.texts[i].layer = top;
    let doc = converted(&read);
    // The regions of text-frames_Legend_Top.gbr between x = 3 and x = 9 and below y = 11.
    assert_box(
        ink(letters(&doc, i)),
        [3.0, 7.98798, 7.18544, 9.94973],
        TOLERANCE,
    );
    // The other texts are on the silkscreen and stay texts.
    let texts = &doc.boards["board"].texts;
    assert_eq!(texts.len(), read.board.texts.len() - 1);
}

#[test]
fn the_hole_of_a_letter_stays_a_hole_in_both_targets() {
    let doc = converted(&dejavu("o"));
    let [letter] = letters(&doc, 0) else {
        panic!("one letter, one area")
    };
    // The `o` of the font: outside x 137 to 1096, y -29 to 1147; inside x 332 to 901, y 127 to 991.
    let outside = bounds(corners(&letter.outer));
    assert_box(outside, [10.0, 9.975671, 10.80453, 10.962248], TOLERANCE);
    let [hole] = letter.holes.as_slice() else {
        panic!("one hole: {}", letter.holes.len())
    };
    let inside = bounds(corners(hole));
    assert_box(
        inside,
        [10.163591, 10.106544, 10.64094, 10.831376],
        TOLERANCE,
    );

    let budget = Budget::default();
    let path = "/boards/board/copper_regions/copper-text-0";
    let written = dutchman_board_format_kicad::encode(&doc, &budget, false).unwrap();
    assert!(!String::from_utf8_lossy(&written.bytes).contains("gr_text"));
    let lost = |notes: &[Note]| {
        at(notes, path)
            .iter()
            .any(|n| n.code == "target.feature_dropped")
    };
    assert!(!lost(&written.notes));
    // Read back from KiCad, the same copper: the hole hangs on a bridge without width.
    let back = kicad_pcb::KiCad.read(&written.bytes).unwrap().board;
    let points = |c: &Contour| -> Vec<(f64, f64)> {
        let from = |s: &Segment| match s {
            Segment::Line { from, .. } => (from.x, from.y),
            Segment::Arc { .. } => panic!("{s:?}"),
        };
        c.segments.iter().map(from).collect()
    };
    let areas: Vec<f64> = back
        .copper
        .iter()
        .map(|item| match item {
            CopperItem::Region { contour, holes, .. } => {
                let cut: f64 = holes.iter().map(|h| area(&points(h))).sum();
                area(&points(contour)) - cut
            }
            other => panic!("{other:?}"),
        })
        .collect();
    let [copper] = areas.as_slice() else {
        panic!("{areas:?}")
    };
    assert!((copper - region_area(letter)).abs() <= TOLERANCE);

    let written = dutchman_board_format_tscircuit::encode(&doc, &budget, false).unwrap();
    let json = String::from_utf8(written.bytes).unwrap();
    assert!(json.contains("\"pcb_copper_pour\"") && !json.contains("\"pcb_copper_text\""));
    assert!(!lost(&written.notes));
}

#[test]
fn a_turned_text_runs_up_and_a_mirrored_one_on_the_bottom_runs_left() {
    // The `L` of the font is 924 units wide and 1493 high: 0.775168 by 1.252517 mm.
    let mut read = dejavu("L");
    assert_box(
        ink(letters(&converted(&read), 0)),
        [10.0, 10.0, 10.775168, 11.252517],
        TOLERANCE,
    );
    read.board.texts[0].rotation_deg = 90.0;
    assert_box(
        ink(letters(&converted(&read), 0)),
        [8.747483, 10.0, 10.0, 10.775168],
        TOLERANCE,
    );
    let bottom = copper_layer(&read, Side::Bottom);
    let text = &mut read.board.texts[0];
    (text.rotation_deg, text.mirrored, text.layer) = (0.0, true, bottom);
    let doc = converted(&read);
    assert_box(
        ink(letters(&doc, 0)),
        [9.224832, 10.0, 10.0, 11.252517],
        TOLERANCE,
    );
    let region = &doc.boards["board"].copper_regions["copper-text-0"];
    assert_eq!(region.layer, format!("layer-{bottom}"));
}

#[test]
fn a_kicad_text_in_an_embedded_font_has_the_ink_of_kicads_step_export() {
    let mut read = kicad("embedded-font");
    let top = copper_layer(&read, Side::Top);
    assert_eq!(read.board.texts[0].content, "Regular 123");
    read.board.texts[0].layer = top;
    let doc = converted(&read);
    let letters = letters(&doc, 0);
    // KiCad 10.0.8 puts the stem of the R at x = 110.195394 and its foot at y = -110.830000.
    assert!((ink(letters)[0] - 110.195394).abs() <= TOLERANCE);
    assert!((ink(&letters[..1])[1] + 110.83).abs() <= TOLERANCE);
}

#[test]
fn an_empty_copper_text_leaves_nothing_but_a_note() {
    for content in ["", "  \n"] {
        let doc = converted(&dejavu(content));
        let board = &doc.boards["board"];
        assert!(board.copper_regions.is_empty() && board.texts.is_empty());
        let notes = at(&doc.notes, "/texts/0");
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(notes[0].message.contains("with no letters"));
    }
}

#[test]
fn a_copper_text_of_a_part_is_there_and_only_its_part_is_not() {
    let mut read = dejavu("DejaVu");
    let part = kicad("k10-one-resistor").board.components.remove(0);
    read.board.components = vec![part];
    read.board.texts[0].component = Some(0);
    let doc = converted(&read);
    assert_eq!(letters(&doc, 0).len(), 7);
    let owner = "/boards/board/copper_regions/copper-text-0/owner";
    let notes = at(&doc.notes, owner);
    let [note] = notes.as_slice() else {
        panic!("{:?}", doc.notes)
    };
    assert_eq!(note.code, "target.intent_flattened");
    assert!(note.message.contains("part of a footprint"));
    // The other note says that the letters are no longer editable. None says that they are lost.
    let notes = at(&doc.notes, "/texts/0");
    assert!(notes.iter().all(|n| n.code != "target.feature_dropped"));
}

#[test]
fn a_board_without_copper_text_has_the_same_bytes_as_before() {
    let mut read = altium("one-dejavu-text");
    // The `convert` command, which wrote the recorded bytes, names a board after its file.
    read.board.name = "one-dejavu-text".into();
    let encoded = |doc: &Document| {
        dutchman_board_format_neutral::encode(doc, &Budget::default())
            .unwrap()
            .bytes
    };
    let written = encoded(&converted(&read));
    // Recorded before text on copper had a rule of its own, and again when the stack of an Altium
    // board got its masks and materials: only the stack, the two mask layers, and the hole-size
    // rule differ. And again when the notes became exact: the ten notes about layers whose every
    // fact is in the document are gone, and the one about the text names what is lost. And again
    // when a TrueType text got its font's name and the em as its size: only that text, with its
    // place at the bottom anchor, and its note differ. And again when the notes got plain words:
    // only the messages of four notes differ. And again when colors and more rules were read: the
    // faces have Altium's 3D view colors, with a note that says so in place of the one that they
    // are lost, the distance between holes is a rule, and the note about the 26 rules left names
    // their kinds. Only notes differ since: the one about the rules lists the record of each, and
    // the one about the text is one for each detail that changed, at that detail.
    assert_eq!(
        dutchman_board_format_neutral::sha256_hex(&written),
        "55e69f4d76741991ea44951d8c9ec300ad435da2b9a312d235c7509239e56053"
    );
    // Without the font file, `convert` differs only for a TrueType text's size.
    read.fonts.clear();
    assert_eq!(
        encoded(&convert(&read.board, &read.notes).unwrap()),
        encoded(&converted(&read))
    );
}

#[test]
fn letters_we_do_not_know_exactly_are_left_out() {
    // The conversion has no font file.
    let read = dejavu("DejaVu");
    let doc = convert(&read.board, &read.notes).unwrap();
    assert_left_out(&doc, "\"DejaVu Sans Mono\", is not in the board file");
    let note = &at(&doc.notes, "/texts/0")[0].message;
    assert!(note.contains("\"DejaVu\"") && note.contains("2.000 mm high at (10.000, 10.000) mm"));

    // The board has the font in another style only.
    let mut other = dejavu("DejaVu");
    if let TextFont::TrueType { bold, .. } = &mut other.board.texts[0].font {
        *bold = true;
    }
    assert_left_out(&converted(&other), "is not in the board file");

    // A damaged font file.
    let mut damaged = dejavu("DejaVu");
    damaged.fonts[0].data.truncate(100);
    assert_left_out(&converted(&damaged), "is not usable");

    // Letters the font does not have, and more of them than we draw.
    assert_left_out(
        &converted(&dejavu("A\u{4e2d}")),
        "no letter for 1 of its characters",
    );
    assert_left_out(
        &converted(&dejavu(&"A".repeat(1001))),
        "longer than the 1000",
    );

    // The filled box around cut-out letters.
    let mut knockout = dejavu("DejaVu");
    knockout.board.texts[0].knockout = true;
    assert_left_out(&converted(&knockout), "cut from a filled box");

    // A layer that may be drawn as a negative.
    let mut plane = dejavu("DejaVu");
    let layer = plane.board.texts[0].layer;
    plane.board.layers[layer].kind = LayerKind::Plane;
    assert_left_out(&converted(&plane), "plane layer");

    // Altium's own stroke fonts.
    for font in [
        StrokeFont::Default,
        StrokeFont::SansSerif,
        StrokeFont::Serif,
    ] {
        let mut stroke = dejavu("DejaVu");
        stroke.board.texts[0].font = TextFont::Stroke { width: 0.2, font };
        assert_left_out(
            &converted(&stroke),
            "line font built into the design program",
        );
    }
}

#[test]
fn altiums_stroke_text_on_copper_is_left_out_and_the_others_stay() {
    // README.txt: one text of `special-strings` is on Top Layer, in the stroke font.
    let read = altium("special-strings");
    let on_copper = |i: &usize| {
        let layer = read.board.texts[*i].layer;
        read.board.layers[layer].kind == LayerKind::Copper
    };
    let copper: Vec<usize> = (0..read.board.texts.len()).filter(on_copper).collect();
    let [i] = copper.as_slice() else {
        panic!("{copper:?}")
    };
    let doc = converted(&read);
    let texts = &doc.boards["board"].texts;
    assert_eq!(texts.len(), read.board.texts.len() - 1);
    assert!(!texts.contains_key(&format!("text-{i}")));
    let notes = at(&doc.notes, &format!("/texts/{i}"));
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].message.contains("is on copper and is left out"));
}

#[test]
fn kicads_own_stroke_font_stays_text_with_its_pen() {
    // README.txt of `k10-text-vars`: a text of 1.5 mm on F.Cu; the file gives a pen of 0.2 mm.
    let read = kicad("k10-text-vars");
    let top = copper_layer(&read, Side::Top);
    let i = read
        .board
        .texts
        .iter()
        .position(|t| t.layer == top)
        .unwrap();
    let doc = converted(&read);
    let text = &doc.boards["board"].texts[&format!("text-{i}")];
    assert_eq!((text.size, text.pen_width), (1.5, Some(0.2)));
    assert_eq!((text.bold, text.italic), (None, None));
    assert!(doc.boards["board"].copper_regions.is_empty());
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let written = String::from_utf8(written.bytes).unwrap();
    // The 31 texts of 1.5 mm on the silkscreen have the same pen. A pen of zero is unknown.
    assert_eq!(
        written.matches("(size 1.5 1.5) (thickness 0.2)").count(),
        32
    );
    for (i, source) in read.board.texts.iter().enumerate() {
        let TextFont::Stroke { width, .. } = source.font else {
            panic!("{:?}", source.font)
        };
        let pen = doc.boards["board"].texts[&format!("text-{i}")].pen_width;
        assert_eq!(pen, (width > 0.0).then_some(width), "text-{i}");
    }

    // A bold and slanted text keeps both.
    let mut slanted = read.clone();
    slanted.board.texts[i].font = TextFont::Stroke {
        width: 0.0,
        font: StrokeFont::KiCadBoldItalic,
    };
    let doc = converted(&slanted);
    let text = &doc.boards["board"].texts[&format!("text-{i}")];
    assert_eq!(text.pen_width, None);
    assert_eq!((text.bold, text.italic), (Some(true), Some(true)));

    // A text box may break "F.Cu B2" into two lines, and the document does not say where.
    let mut boxed = read;
    boxed.board.texts[i].wrap_width = Some(5.0);
    let doc = converted(&boxed);
    assert!(!doc.boards["board"].texts.contains_key(&format!("text-{i}")));
    let notes = at(&doc.notes, &format!("/texts/{i}"));
    assert!(notes[0].message.contains("breaks the lines"), "{notes:?}");
}

#[test]
fn the_letters_of_one_board_have_a_limit() {
    // 20 texts of 1000 letters are drawn; the next one is over the 20,000 letters of a board.
    let mut read = dejavu(&"-".repeat(1000));
    let mut text = read.board.texts[0].clone();
    text.content = "L".into();
    let full = read.board.texts[0].clone();
    read.board.texts = vec![full; 20];
    read.board.texts.push(text);
    for (i, t) in read.board.texts.iter_mut().enumerate() {
        t.height = 0.5;
        t.at.y = i as f64;
    }
    let doc = convert_read(&read).unwrap();
    assert_eq!(doc.boards["board"].copper_regions.len(), 20);
    let notes = at(&doc.notes, "/texts/20");
    assert!(notes[0].message.contains("20000 letters"), "{notes:?}");

    // The work counts against the caller's budget as well.
    let small = Budget {
        max_work_units: 900,
        ..Budget::default()
    };
    let refusal = convert_read_within(&dejavu("DejaVu"), &small).unwrap_err();
    assert_eq!(refusal.kind, RefusalKind::Budget);
    assert_eq!(refusal.code, "budget.max_work_units");
}
