//! Our CC0 board keeps grouped shapes as ordinary board items.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use board_model::{InputFormat, Severity};
use kicad_pcb::KiCad;

const BOARD: &[u8] = include_bytes!("boards/k10-dims-tables.kicad_pcb");

#[test]
fn groups_do_not_drop_or_duplicate_their_members() {
    let text = std::str::from_utf8(BOARD).unwrap();
    let root = kicad_pcb::sexpr::parse(text).unwrap();
    assert_eq!(root.children("group").count(), 6);
    assert_eq!(root.children("dimension").count(), 30);
    assert_eq!(root.children("table").count(), 6);
    assert_eq!(root.children("barcode").count(), 6);
    assert_eq!(root.children("image").count(), 1);
    let read = kicad_pcb::read_for_step(BOARD, &Default::default()).unwrap();
    assert!(!read.notes.iter().any(|n| n.message.contains("\"group\"")));
    let ungrouped = format!("{})", text.split("\t(group ").next().unwrap());
    let plain = kicad_pcb::read_for_step(ungrouped.as_bytes(), &Default::default()).unwrap();
    assert_eq!(read.board, plain.board);
    // Missing, repeated, or cyclic references never drive traversal of the board.
    let grouped = format!(
        "{} (group \"cycle\" (uuid \"cycle\") (members \"cycle\" \"missing\")))",
        text.trim_end().strip_suffix(')').unwrap()
    );
    let again = kicad_pcb::read_for_step(grouped.as_bytes(), &Default::default()).unwrap();
    assert_eq!(read.board.graphics, again.board.graphics);
    assert_eq!(read.board.copper, again.board.copper);
    assert_eq!(read.board.mask_openings, again.board.mask_openings);
    assert!(!again
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("group")));
    // Four rectangle sides, twelve table border segments, and 224 QR modules per face.
    assert_eq!(read.board.graphics.len(), 480);
    assert_eq!(read.board.copper.len(), 480);
    assert_eq!(read.board.mask_openings.len(), 480);
}

#[test]
fn step_tables_keep_cell_text_and_dimensions_and_images_are_info() {
    let o = kicad_pcb::read_for_step(BOARD, &Default::default()).unwrap();
    assert_eq!(o.board.texts.len(), 30);
    for layer in ["F.SilkS", "B.SilkS", "F.Cu", "B.Cu", "F.Mask", "B.Mask"] {
        let cells: Vec<_> = o
            .board
            .texts
            .iter()
            .filter(|t| o.board.layers[t.layer].name == layer && t.content != "CC0")
            .collect();
        assert_eq!(cells.len(), 4);
        assert!(cells.iter().all(|t| (t.height - 1.0).abs() < 0.001));
        let first = cells.iter().find(|t| t.content == "R1C1").unwrap();
        assert!((first.at.y + 165.5).abs() < 0.001);
    }
    for (kind, count) in [("dimension", 30), ("image", 1)] {
        let note = o
            .notes
            .iter()
            .find(|n| n.message.contains(&format!("\"{kind}\"")))
            .unwrap();
        assert_eq!(note.severity, Severity::Info);
        assert!(note.message.starts_with(&count.to_string()));
        assert!(note
            .message
            .contains("KiCad 10 STEP export leaves them out too"));
    }
}

#[test]
fn unreadable_table_bounds_are_reported() {
    for coords in ["NaN", "1e400", "-inf", "200000"] {
        let text = format!(
            r#"(kicad_pcb (version 20260206) (generator_version "10.0")
          (layers (0 "F.Cu" signal))
          (table (layer "F.Cu") (cells (table_cell "T"
            (start {coords} 0) (end 10 5)))) )"#
        );
        let o = KiCad.read(text.as_bytes()).unwrap();
        assert!(o.board.texts.is_empty());
        assert!(o.board.copper.is_empty());
        assert!(o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Dropped && n.message.contains("cell bounds")));
    }
}

#[test]
fn qr_modules_match_measured_matrix_with_bottom_step_reflection() {
    use board_model::{Contour, CopperItem, Graphic, Segment, Side};
    let o = KiCad.read(BOARD).unwrap();
    let matrix = include_str!("boards/k10-dims-tables.qr.txt");
    for (column, layer_name) in ["F.SilkS", "B.SilkS", "F.Cu", "B.Cu", "F.Mask", "B.Mask"]
        .into_iter()
        .enumerate()
    {
        let layer = o
            .board
            .layers
            .iter()
            .position(|l| l.name == layer_name)
            .unwrap();
        let contours: Vec<&Contour> = if column < 2 {
            o.board
                .graphics
                .iter()
                .filter_map(|g| match g {
                    Graphic::Area {
                        layer: l, contour, ..
                    } if *l == layer => Some(contour),
                    _ => None,
                })
                .collect()
        } else if column < 4 {
            o.board
                .copper
                .iter()
                .filter_map(|g| match g {
                    CopperItem::Region {
                        layer: l, contour, ..
                    } if *l == layer => Some(contour),
                    _ => None,
                })
                .collect()
        } else {
            let side = if column == 4 { Side::Top } else { Side::Bottom };
            o.board
                .mask_openings
                .iter()
                .filter(|m| {
                    m.side == side
                        && m.contour
                            .segments
                            .iter()
                            .any(|s| matches!(s, Segment::Line {from,..} if from.y < -177.0))
                })
                .map(|m| &m.contour)
                .collect()
        };
        assert_eq!(contours.len(), 224);
        let center_x = 110.0 + 30.0 * column as f64;
        let mut actual = vec![vec![false; 21]; 21];
        for contour in contours {
            assert_eq!(contour.segments.len(), 4);
            let points: Vec<_> = contour
                .segments
                .iter()
                .map(|s| match s {
                    Segment::Line { from, .. } => *from,
                    _ => panic!("QR cell must be rectangular"),
                })
                .collect();
            let left = points.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
            let right = points.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
            let top = points.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
            let bottom = points.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
            assert!((right - left - 8.0 / 21.0).abs() < 0.001);
            assert!((top - bottom - 8.0 / 21.0).abs() < 0.001);
            let x = ((left - center_x + 4.0) * 21.0 / 8.0).round() as usize;
            let y = ((-178.0 - top) * 21.0 / 8.0).round() as usize;
            assert!(!actual[y][x]);
            actual[y][x] = true;
        }
        for (y, row) in matrix.lines().enumerate() {
            for (x, byte) in row.bytes().enumerate() {
                assert_eq!(
                    actual[y][if column % 2 == 1 { 20 - x } else { x }],
                    byte == b'1',
                    "{layer_name}, row {y}, column {x}"
                );
            }
        }
        let caption = o
            .board
            .texts
            .iter()
            .find(|t| t.layer == layer && t.content == "CC0")
            .unwrap();
        assert_eq!(caption.mirrored, column % 2 == 1);
        assert!((caption.height - 1.27).abs() < 0.001);
        assert!((caption.at.x - center_x).abs() < 0.001);
        assert!((caption.at.y + 187.761848).abs() < 0.001);
    }
    assert!(!o
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("barcode")));
}

#[test]
fn invalid_barcodes_receive_notes() {
    let text = std::str::from_utf8(BOARD).unwrap();
    for replacement in [
        "(size NaN 8)",
        "(size -1 8)",
        "(size 8 1e300)",
        "(size 8 16)",
    ] {
        let o = KiCad
            .read(text.replace("(size 8 8)", replacement).as_bytes())
            .unwrap();
        assert!(o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Dropped && n.message.contains("barcode")));
    }
    for (from, to) in [
        ("(type qr)", "(type unknown)"),
        ("(ecc_level L)", "(ecc_level unknown)"),
    ] {
        let o = KiCad.read(text.replace(from, to).as_bytes()).unwrap();
        assert!(o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Dropped && n.message.contains("barcode")));
    }
}

#[test]
fn barcode_rotation_moves_modules_and_caption_together() {
    use board_model::{Graphic, Segment};
    for angle in [90.0_f64, 180.0, 270.0, 37.0] {
        let source = |a| {
            format!(
                r#"(kicad_pcb (version 20260206) (generator_version "10.0")
          (layers (37 "F.SilkS" user))
          (barcode (type qr) (at 110 182 {a}) (size 8 8) (text "CC0")
          (layer "F.SilkS") (ecc_level L) (text_height 1.27) (hide no) (knockout no)))"#
            )
        };
        let base = KiCad.read(source(0.0).as_bytes()).unwrap().board;
        let turned = KiCad.read(source(angle).as_bytes()).unwrap().board;
        let (sin, cos) = angle.to_radians().sin_cos();
        let turn = |p: board_model::Point| board_model::Point {
            x: 110.0 + (p.x - 110.0) * cos - (p.y + 182.0) * sin,
            y: -182.0 + (p.x - 110.0) * sin + (p.y + 182.0) * cos,
        };
        assert_eq!(base.graphics.len(), 224);
        for (a, b) in base.graphics.iter().zip(&turned.graphics) {
            let (Graphic::Area { contour: a, .. }, Graphic::Area { contour: b, .. }) = (a, b)
            else {
                panic!()
            };
            for (a, b) in a.segments.iter().zip(&b.segments) {
                let (Segment::Line { from: a, .. }, Segment::Line { from: b, .. }) = (a, b) else {
                    panic!()
                };
                let expected = turn(*a);
                assert!((expected.x - b.x).abs() < 0.001 && (expected.y - b.y).abs() < 0.001);
            }
        }
        let expected = turn(base.texts[0].at);
        assert!((expected.x - turned.texts[0].at.x).abs() < 0.001);
        assert!((expected.y - turned.texts[0].at.y).abs() < 0.001);
        assert_eq!(turned.texts[0].rotation_deg, angle);
    }
}

#[test]
fn qr_levels_and_hidden_captions_are_preserved() {
    let source = std::str::from_utf8(BOARD).unwrap();
    for level in ["L", "M", "Q", "H"] {
        let o = KiCad
            .read(
                source
                    .replace("(ecc_level L)", &format!("(ecc_level {level})"))
                    .replace("(hide no)", "(hide yes)")
                    .as_bytes(),
            )
            .unwrap();
        assert!(!o.board.texts.iter().any(|t| t.content == "CC0"));
        assert!(!o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Dropped && n.message.contains("barcode")));
    }
}

#[test]
fn hidden_knockout_keeps_its_backing_and_has_no_caption_ink() {
    let source = std::str::from_utf8(BOARD)
        .unwrap()
        .replace("(knockout no)", "(knockout yes)")
        .replace("(hide no)", "(hide yes)");
    let o = KiCad.read(source.as_bytes()).unwrap();
    let cutouts: Vec<_> = o
        .board
        .texts
        .iter()
        .filter(|t| t.knockout_shape.is_some())
        .collect();
    assert_eq!(cutouts.len(), 6);
    for text in cutouts {
        assert!(text.content.is_empty());
        assert!(text.knockout);
        let shape = text.knockout_shape.as_ref().unwrap();
        assert_eq!(shape.holes.len(), 224);
        assert_eq!(shape.margin, 0.8);
    }
    assert!(!o
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("barcode")));
}

#[test]
fn knockout_margin_tracks_the_measured_square_sizes() {
    let source = std::str::from_utf8(BOARD)
        .unwrap()
        .replace("(knockout no)", "(knockout yes)");
    for size in [4.0, 8.0, 16.0] {
        let o = KiCad
            .read(
                source
                    .replace("(size 8 8)", &format!("(size {size} {size})"))
                    .as_bytes(),
            )
            .unwrap();
        for caption in o.board.texts.iter().filter(|t| t.knockout_shape.is_some()) {
            assert_eq!(caption.knockout_shape.as_ref().unwrap().margin, size / 10.0);
        }
    }
}

#[test]
fn malformed_barcode_settings_and_unencodable_payloads_are_reported() {
    let source = std::str::from_utf8(BOARD).unwrap();
    for (from, to) in [
        ("(text \"CC0\")".to_string(), "(text \"\")".to_string()),
        (
            "(text \"CC0\")".to_string(),
            format!("(text \"{}\")", "a".repeat(4097)),
        ),
        (
            "(text \"CC0\")".to_string(),
            format!("(text \"{}\")", "a".repeat(3000)),
        ),
        (
            "(text_height 1.27)".to_string(),
            "(text_height NaN)".to_string(),
        ),
        ("(at 170 182 0)".to_string(), "(at 170 182 NaN)".to_string()),
        (
            "(at 170 182 0)".to_string(),
            "(at 200000 182 0)".to_string(),
        ),
    ] {
        let o = KiCad.read(source.replace(&from, &to).as_bytes()).unwrap();
        assert!(
            o.notes
                .iter()
                .any(|n| n.severity == Severity::Dropped && n.message.contains("barcode")),
            "{from}"
        );
    }
}

#[test]
fn whitespace_payloads_keep_knockout_modules_even_without_caption_ink() {
    let source = std::str::from_utf8(BOARD)
        .unwrap()
        .replace("(text \"CC0\")", "(text \" \")")
        .replace("(knockout no)", "(knockout yes)");
    let o = KiCad.read(source.as_bytes()).unwrap();
    let captions: Vec<_> = o
        .board
        .texts
        .iter()
        .filter(|t| t.knockout_shape.is_some())
        .collect();
    assert_eq!(captions.len(), 6);
    assert!(captions
        .iter()
        .all(|t| !t.knockout_shape.as_ref().unwrap().holes.is_empty()));
}
