//! Small boards written by hand from KiCad's published file-format documentation, for the parts
//! of the format none of our KiCad-made boards use yet (the stack-up table, old versions, items
//! the reader does not read). Real boards that hold these are still wanted; see README.md.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::indexing_slicing
)]

use board_model::{Graphic, InputFormat, ReadError, Severity};
use kicad_pcb::KiCad;

fn read(text: &str) -> Result<board_model::ReadOutcome, ReadError> {
    KiCad.read(text.as_bytes())
}

const HEAD: &str = "(kicad_pcb (version 20241229) (generator \"pcbnew\") (generator_version \"9.0\")\n\
  (general (thickness 1.6))\n\
  (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user) (17 \"Dwgs.User\" user))\n";

#[test]
fn the_stackup_gives_the_thickness() {
    let text = format!(
        "{HEAD}(setup (stackup\n\
          (layer \"F.Mask\" (type \"Top Solder Mask\") (thickness 0.01))\n\
          (layer \"F.Cu\" (type \"copper\") (thickness 0.035))\n\
          (layer \"dielectric 1\" (type \"core\") (thickness 1.51) (material \"FR4\"))\n\
          (layer \"B.Cu\" (type \"copper\") (thickness 0.035))\n\
          (layer \"B.Mask\" (type \"Bottom Solder Mask\") (thickness 0.01))\n\
          (layer \"F.SilkS\" (type \"Top Silk Screen\"))))\n)"
    );
    let o = read(&text).unwrap();
    assert!((o.board.thickness.unwrap() - 1.6).abs() < 1e-9);
    assert!(!o
        .notes
        .iter()
        .any(|n| n.message.contains("stack-up adds up")));
}

#[test]
fn a_stackup_that_disagrees_with_the_general_thickness_wins_with_a_warning() {
    let text = format!(
        "{HEAD}(setup (stackup\n\
          (layer \"F.Cu\" 1 (type \"copper\") (thickness 0.035))\n\
          (layer \"dielectric 1\" 2 (type \"core\") (thickness 0.5))\n\
          (layer \"B.Cu\" 3 (type \"copper\") (thickness 0.035))))\n)"
    );
    let o = read(&text).unwrap();
    assert!((o.board.thickness.unwrap() - 0.57).abs() < 1e-9);
    assert!(o.notes.iter().any(
        |n| n.severity == Severity::Warning && n.message.contains("stack-up adds up to 0.570")
    ));
}

#[test]
fn unsupported_versions_are_named_in_a_dropped_note() {
    for version in [
        "1",
        "20171129",
        "20211013",
        "20260207",
        "20261231",
        "-1",
        "20240108.5",
        "nan",
        "18446744073709551616",
    ] {
        // An out-of-range version reads as an empty board whose Dropped note says why.
        let outcome = read(&format!("(kicad_pcb (version {version}))")).unwrap();
        assert!(outcome.board.copper.is_empty() && outcome.board.graphics.is_empty());
        assert!(
            outcome.notes.iter().any(|n| n.severity == Severity::Dropped
                && n.message.contains(version)
                && n.message.contains("KiCad 6 to 10")),
            "{:?}",
            outcome.notes
        );
    }
    assert!(read("(kicad_pcb)")
        .unwrap_err()
        .to_string()
        .contains("no version"));
    assert!(read("(kicad_pcb (version 20241229) (version 20240108))").is_err());
    assert!(read("(kicad_pcb (version 20241229 extra))").is_err());
}

#[test]
fn the_file_header_decides_support_not_the_generator_label() {
    for version in [20211014, 20221018, 20240108, 20241229, 20260206] {
        let text = format!("(kicad_pcb (version {version}) (generator_version \"1.0\"))");
        assert!(read(&text).is_ok());
    }
}

#[test]
fn what_is_not_read_is_named() {
    let text = format!(
        "{HEAD}(unknown_board_item (type aligned))\n\
         (gr_line (start 0 0) (end 1 1) (layer \"Dwgs.User\") (stroke (width 0.1) (type default)))\n\
         (zone (net 0) (net_name \"\") (layer \"F.Cu\") (polygon (pts (xy 0 0) (xy 1 0) (xy 1 1))))\n\
         (zone (keepout (tracks not_allowed)) (layer \"F.Cu\"))\n)"
    );
    let o = read(&text).unwrap();
    let dropped: Vec<&str> = o
        .notes
        .iter()
        .filter(|n| n.severity == Severity::Dropped)
        .map(|n| n.message.as_str())
        .collect();
    let has = |w: &str| dropped.iter().any(|m| m.contains(w));
    assert!(has("\"unknown_board_item\""), "{dropped:?}");
    assert!(has("layer Dwgs.User"), "{dropped:?}");
    assert!(has("no filled copper"), "{dropped:?}");
    assert!(has("keep-out"), "{dropped:?}");
    assert!(
        has("no closed outline")
            || o.notes
                .iter()
                .any(|n| n.message.contains("no closed outline"))
    );
}

#[test]
fn an_outline_that_does_not_close_is_left_out_with_a_note() {
    let text = format!(
        "{HEAD}(gr_line (start 0 0) (end 10 0) (layer \"Edge.Cuts\") (stroke (width 0.1) (type default)))\n\
         (gr_line (start 10 0) (end 10 10) (layer \"Edge.Cuts\") (stroke (width 0.1) (type default)))\n)"
    );
    let o = read(&text).unwrap();
    assert!(o.board.outline.outer.segments.is_empty());
    assert!(o.notes.iter().any(|n| n.message.contains("do not close")));
}

#[test]
fn net_names_given_as_strings_are_read() {
    let text = format!(
        "{HEAD}(segment (start 0 0) (end 1 0) (width 0.2) (layer \"F.Cu\") (net \"GND\"))\n)"
    );
    let o = read(&text).unwrap();
    assert!(matches!(
        o.board.copper.first(),
        Some(board_model::CopperItem::Track { net: Some(n), .. }) if n == "GND"
    ));
}

#[test]
fn text_that_is_not_a_board_is_an_error() {
    assert!(matches!(
        read("(kicad_sch (version 1))"),
        Err(ReadError::Invalid(_))
    ));
    assert!(matches!(read("hello"), Err(ReadError::Invalid(_))));
    assert!(matches!(read(""), Err(ReadError::Invalid(_))));
}

#[test]
fn a_model_turns_the_other_way_about_each_axis_and_is_not_scaled_silently() {
    let text = format!(
        "{HEAD}(footprint \"lib:U\" (layer \"F.Cu\") (at 10 10)\n\
           (property \"Reference\" \"U1\" (at 0 0 0) (layer \"F.SilkS\") (hide yes))\n\
           (model \"C:\\\\models\\\\box.step\" (offset (xyz 1 2 3)) (scale (xyz 2 1 1)) (rotate (xyz 90 0 -45))))\n)"
    );
    let o = read(&text).unwrap();
    let m = o.board.components[0].models.first().unwrap();
    assert_eq!(m.name, "box.step");
    assert_eq!(m.offset, [1.0, 2.0, 3.0]);
    assert_eq!(m.rotation_deg, [-90.0, 0.0, 45.0]);
    assert!(o.notes.iter().any(|n| n.message.contains("scale")));
    // A hidden reference is not drawn.
    assert!(o.board.texts.is_empty());
}

#[test]
fn absurdly_big_numbers_drop_their_items_with_a_note() {
    let text = format!(
        "{HEAD}(gr_rect (start 0 0) (end 10 5) (layer \"Edge.Cuts\") (stroke (width 0.1) (type default)))\n\
         (gr_rect (start 0 0) (end 1e300 5) (layer \"Edge.Cuts\") (stroke (width 0.1) (type default)))\n\
         (via (at 1e300 1) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"B.Cu\"))\n\
         (via (at 1 1) (size 1e300) (drill 0.4) (layers \"F.Cu\" \"B.Cu\"))\n\
         (segment (start 0 0) (end 1 1) (width 1e300) (layer \"F.Cu\"))\n\
         (gr_text \"A\" (at 1 1) (layer \"F.Cu\") (effects (font (size 1e300 1e300))))\n)"
    );
    let o = read(&text).unwrap();
    // Only the good rectangle is left; nothing infinite or huge reaches the board.
    assert_eq!(o.board.outline.outer.segments.len(), 4);
    assert!(o.board.outline.cutouts.is_empty());
    assert!(o.board.copper.is_empty());
    // The text keeps its default height, since its size was unreadable.
    assert!(o.board.texts.iter().all(|t| t.height < 10.0));
    assert!(o
        .notes
        .iter()
        .any(|n| n.severity == Severity::Dropped && n.message.contains("beyond 100 m")));
}

#[test]
fn an_oval_drill_is_a_slot_and_its_offset_moves_the_copper() {
    // A 3 x 2 oval pad at (10, 10) with `(drill oval 1.2 0.8 (offset 0.3 0))`: a slot 1.2 long
    // and 0.8 wide along the pad's x, at the pad's position, and the copper 0.3 to the right.
    let text = format!(
        "{HEAD}(footprint \"lib:J\" (layer \"F.Cu\") (at 10 10)
           (property \"Reference\" \"J1\" (at 0 0 0) (layer \"F.SilkS\") (effects (font (size 1 1))))
           (pad \"1\" thru_hole oval (at 0 0) (size 3 2) (drill oval 1.2 0.8 (offset 0.3 0)) (layers \"*.Cu\")))
)"
    );
    let o = read(&text).unwrap();
    let (at, hole, box_x) = o
        .board
        .copper
        .iter()
        .find_map(|c| match c {
            board_model::CopperItem::PolygonPad {
                at, hole, shapes, ..
            } => {
                let xs: Vec<f64> = shapes
                    .iter()
                    .flat_map(|s| s.segments.iter())
                    .map(|s| match s {
                        board_model::Segment::Line { from, .. } => from.x,
                        board_model::Segment::Arc { center, radius, .. } => center.x + radius,
                    })
                    .collect();
                let right = xs.iter().copied().fold(f64::MIN, f64::max);
                Some((*at, *hole, right))
            }
            _ => None,
        })
        .unwrap();
    assert!((at.x - 10.0).abs() < 1e-9 && (at.y + 10.0).abs() < 1e-9);
    assert_eq!(
        hole,
        Some(board_model::Hole::Slot {
            width: 0.8,
            length: 1.2,
            rotation_deg: 0.0
        })
    );
    // The copper's right edge: 10 + 0.3 + 1.5.
    assert!((box_x - 11.8).abs() < 1e-9, "{box_x}");
    assert!(o.notes.iter().any(|n| n.message.contains("drill offset")));
    assert!(!o.notes.iter().any(|n| n.message.contains("narrow side")));
}

#[test]
fn hidden_and_empty_texts_are_noted() {
    let text = format!(
        "{HEAD}(gr_text \"\" (at 1 1) (layer \"F.Cu\"))\n\
         (gr_text \"X\" (at 1 1) (layer \"F.Cu\") (hide yes))\n)"
    );
    let o = read(&text).unwrap();
    assert!(o.board.texts.is_empty());
    assert!(o.notes.iter().any(|n| n.message.contains("hidden text")));
    assert!(o.notes.iter().any(|n| n.message.contains("empty text")));
}

#[test]
fn a_fill_that_pinches_at_a_corner_is_two_pieces_without_holes() {
    // Two squares that touch at (10, 10), written as one ring that passes it twice.
    let text = format!(
        "{HEAD}(zone (net 0) (net_name \"\") (layer \"F.Cu\") (polygon (pts (xy 0 0) (xy 1 0) (xy 1 1)))\n\
         (filled_polygon (layer \"F.Cu\") (pts (xy 0 0) (xy 10 0) (xy 10 10) (xy 20 10) (xy 20 20) \
         (xy 10 20) (xy 10 10) (xy 0 10))))\n)"
    );
    let o = read(&text).unwrap();
    let holes: Vec<usize> = o
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            board_model::CopperItem::Region { holes, .. } => Some(holes.len()),
            _ => None,
        })
        .collect();
    assert_eq!(holes, vec![0, 0]);
}

#[test]
fn a_fill_with_one_bridge_gives_an_outer_contour_and_one_hole() {
    let text = format!(
        "{HEAD}(zone (net 0) (net_name \"\") (layer \"F.Cu\") (polygon (pts (xy 0 0) (xy 1 0) (xy 1 1)))\n\
         (filled_polygon (layer \"F.Cu\") (pts (xy 0 0) (xy 10 0) (xy 10 10) (xy 0 10) (xy 0 5) \
         (xy 4 5) (xy 4 7) (xy 6 7) (xy 6 5) (xy 4 5) (xy 0 5))))\n)"
    );
    let o = read(&text).unwrap();
    let (contour, holes) = o
        .board
        .copper
        .iter()
        .find_map(|c| match c {
            board_model::CopperItem::Region { contour, holes, .. } => Some((contour, holes)),
            _ => None,
        })
        .unwrap();
    // The bridge's start (0, 5) stays a vertex of the outer contour (on its left edge).
    assert_eq!(contour.segments.len(), 5);
    assert_eq!(holes.len(), 1);
    assert_eq!(holes[0].segments.len(), 4);
}

#[test]
fn a_pad_with_a_size_that_is_not_positive_is_dropped_with_a_note() {
    for size in ["-3 2", "3 0", "0 0", "3 -2"] {
        let text = format!(
            "{HEAD}(footprint \"t:x\" (layer \"F.Cu\") (at 5 5) (property \"Reference\" \"U1\")\n\
             (pad \"1\" smd roundrect (at 0 0) (size {size}) (layers \"F.Cu\") (roundrect_rratio 0.25) \
             (chamfer_ratio 0.25) (chamfer top_left)))\n)"
        );
        let o = read(&text).unwrap();
        assert!(
            !o.board.copper.iter().any(|c| matches!(
                c,
                board_model::CopperItem::Pad { .. } | board_model::CopperItem::PolygonPad { .. }
            )),
            "{size}"
        );
        assert!(o.notes.iter().any(
            |n| n.severity == Severity::Dropped && n.message.contains("not a positive number")
        ));
    }
}

#[test]
fn hostile_pad_shapes_do_not_panic() {
    for body in [
        "(pad \"1\" smd trapezoid (at 0 0) (size 1 1) (rect_delta 5 5) (layers \"F.Cu\"))",
        "(pad \"1\" smd roundrect (at 0 0) (size 1 1) (roundrect_rratio 7) (chamfer_ratio -3) (chamfer top_left top_right bottom_left bottom_right) (layers \"F.Cu\"))",
        "(pad \"1\" smd custom (at 0 0) (size 1 1) (layers \"F.Cu\") (options (anchor circle)) (primitives (gr_poly (pts (xy 0 0) (arc (start 1 0) (mid 2 1) (end 3 0))) (width 0) (fill yes)) (gr_circle (center 0 0) (end 0 0) (fill yes)) (gr_line (start 0 0) (end 0 0) (width 0.1))))",
    ] {
        let text = format!(
            "{HEAD}(footprint \"t:x\" (layer \"F.Cu\") (at 5 5) (property \"Reference\" \"U1\")\n{body})\n)"
        );
        read(&text).unwrap();
    }
}

#[test]
fn an_arc_in_a_custom_pad_polygon_stays_an_arc() {
    let text = format!(
        "{HEAD}(footprint \"t:x\" (layer \"F.Cu\") (at 5 5) (property \"Reference\" \"U1\")\n\
         (pad \"1\" smd custom (at 0 0) (size 1 1) (layers \"F.Cu\") (options (anchor rect)) \
         (primitives (gr_poly (pts (xy 0 0) (xy 2 0) (arc (start 2 0) (mid 3 1) (end 2 2)) (xy 0 2)) \
         (width 0) (fill yes)))))\n)"
    );
    let o = read(&text).unwrap();
    assert!(!o.notes.iter().any(|n| n.message.contains("straight edges")));
    let shapes = o
        .board
        .copper
        .iter()
        .find_map(|c| match c {
            board_model::CopperItem::PolygonPad { shapes, .. } => Some(shapes),
            _ => None,
        })
        .unwrap();
    // The anchor, and the polygon: three lines and one arc of radius 1 about (2, -1) from the pad, which sits at (5, -5) (Y is up).
    let arcs: Vec<_> = shapes[1]
        .segments
        .iter()
        .filter_map(|s| match s {
            board_model::Segment::Arc { center, radius, .. } => Some((*center, *radius)),
            _ => None,
        })
        .collect();
    assert_eq!(arcs.len(), 1);
    assert!((arcs[0].1 - 1.0).abs() < 1e-9);
    assert!((arcs[0].0.x - 7.0).abs() < 1e-9 && (arcs[0].0.y + 6.0).abs() < 1e-9);
}

fn font_text(embedded: &str) -> String {
    format!(
        "{HEAD}(gr_text \"Hi\" (at 5 5 0) (layer \"F.Cu\") \
         (effects (font (face \"Test Sans\") (size 1 1))))\n{embedded})"
    )
}

#[test]
fn a_font_the_board_does_not_embed_keeps_its_family_for_local_lookup() {
    let o = read(&font_text("")).unwrap();
    assert_eq!(
        o.board.texts[0].font,
        board_model::TextFont::TrueType {
            name: "Test Sans".into(),
            bold: false,
            italic: false,
        }
    );
    assert!(o.fonts.is_empty());
    assert!(!o.notes.iter().any(|n| n.message.contains("does not embed")));
}

#[test]
fn hostile_embedded_font_data_is_a_note_not_a_panic() {
    for data in [
        "",
        "|not base64!|",
        "|AAAA|",
        // zstd magic and a frame header declaring 4 GB.
        "|KLUv/aD/////|",
        // a valid zstd frame (an empty file) that is not a font.
        "|KLUv/QBYAAA=|",
    ] {
        let embedded = format!(
            "(embedded_fonts yes) (embedded_files (file (name \"x.ttf\") (type font) (data {data}) \
             (checksum \"00\")))"
        );
        let o = read(&font_text(&embedded)).unwrap();
        assert!(matches!(
            o.board.texts[0].font,
            board_model::TextFont::TrueType { .. }
        ));
        assert!(o.fonts.is_empty());
        assert!(o.notes.iter().any(|n| n.severity == Severity::Warning));
    }
}

fn zone_text(pts: &str) -> String {
    format!(
        "{HEAD}(zone (net 0) (net_name \"\") (layer \"F.Cu\") (polygon (pts (xy 0 0) (xy 1 0) (xy 1 1)))\n\
         (filled_polygon (layer \"F.Cu\") (pts {pts})))\n)"
    )
}

#[test]
fn a_fill_with_two_pieces_and_two_thousand_holes_is_split_and_assigned() {
    // A tall piece with 2000 bridged holes down its left side, pinched at one corner to a small
    // second piece.
    let height = 8000.0;
    let mut ring = format!(
        "(xy 0 0) (xy 1000 0) (xy 1000 {height}) (xy 1010 {height}) (xy 1010 {h2}) (xy 1000 {h2}) \
         (xy 1000 {height}) (xy 0 {height}) ",
        h2 = height + 10.0
    );
    for k in 1..=2000 {
        let y = height - 4.0 * f64::from(k);
        ring.push_str(&format!(
            "(xy 0 {y}) (xy 2 {y}) (xy 2 {y1}) (xy 3 {y1}) (xy 3 {y}) (xy 2 {y}) (xy 0 {y}) ",
            y1 = y + 1.0
        ));
    }
    let o = read(&zone_text(&ring)).unwrap();
    let mut regions: Vec<usize> = o
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            board_model::CopperItem::Region { holes, .. } => Some(holes.len()),
            _ => None,
        })
        .collect();
    regions.sort_unstable();
    assert_eq!(regions, vec![0, 2000]);
    assert!(!o
        .notes
        .iter()
        .any(|n| n.message.contains("kept as the one contour")));
}

#[test]
fn a_hole_inside_no_piece_is_left_out_with_a_note() {
    // Two pinched squares and a hole that hangs off the first one's corner, outside both.
    let ring =
        "(xy 0 0) (xy 10 0) (xy 10 10) (xy 20 10) (xy 20 20) (xy 10 20) (xy 10 10) (xy 0 10) \
        (xy -5 10) (xy -5 11) (xy -4 11) (xy -4 10) (xy -5 10) (xy 0 10)";
    let o = read(&zone_text(ring)).unwrap();
    let holes: Vec<usize> = o
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            board_model::CopperItem::Region { holes, .. } => Some(holes.len()),
            _ => None,
        })
        .collect();
    assert_eq!(holes, vec![0, 0]);
    assert!(o
        .notes
        .iter()
        .any(|n| n.severity == Severity::Warning && n.message.contains("inside none")));
}

#[test]
fn a_fill_with_arcs_is_kept_whole_with_a_note() {
    let ring = "(xy 0 0) (xy 10 0) (arc (start 10 0) (mid 11 5) (end 10 10)) (xy 0 10)";
    let o = read(&zone_text(ring)).unwrap();
    assert!(o.notes.iter().any(|n| {
        n.severity == Severity::Warning && n.message.contains("kept as the one contour")
    }));
}

fn via_layers(span: &str) -> board_model::ReadOutcome {
    read(&format!(
        "{HEAD}(via blind (at 1 2) (size 0.8) (drill 0.4) (layers {span}) (net 0))\n)"
    ))
    .unwrap()
}

#[test]
fn a_blind_via_needs_two_different_copper_layers_or_it_reads_as_through() {
    let warning = "blind or micro via(s) whose layers are not two different copper layers of the \
                   board were read as through vias";
    for span in [
        "\"F.Cu\" \"F.Cu\"",
        "\"F.Cu\" \"Dwgs.User\"",
        "\"F.Cu\" \"In9.Cu\"",
        "\"F.Cu\"",
    ] {
        let o = via_layers(span);
        let layers = o.board.copper.iter().find_map(|c| match c {
            board_model::CopperItem::Via { layers, .. } => Some(*layers),
            _ => None,
        });
        assert_eq!(layers, Some(None), "{span}");
        assert!(
            o.notes
                .iter()
                .any(|n| n.severity == Severity::Warning && n.message.contains(warning)),
            "{span}: {:?}",
            o.notes
        );
    }
    // Two different copper layers are a span (here the only two layers, so it is read as one
    // whatever the board does with it).
    let o = via_layers("\"F.Cu\" \"B.Cu\"");
    assert!(o.board.copper.iter().any(|c| matches!(
        c,
        board_model::CopperItem::Via {
            layers: Some(_),
            ..
        }
    )));
}

#[test]
fn a_buried_via_without_a_usable_span_reads_as_through_with_a_note() {
    let warning = "buried via(s) whose layers are not two different copper layers of the board \
                   were read as through vias";
    for (span, usable) in [("\"F.Cu\" \"In9.Cu\"", false), ("\"F.Cu\" \"B.Cu\"", true)] {
        let o = read(&format!(
            "{HEAD}(via buried (at 1 2) (size 0.8) (drill 0.4) (layers {span}) (net 0))\n)"
        ))
        .unwrap();
        assert!(o.board.copper.iter().any(|c| matches!(
            c,
            board_model::CopperItem::Via { layers, .. } if layers.is_some() == usable
        )));
        let warned = o
            .notes
            .iter()
            .any(|n| n.severity == Severity::Warning && n.message.contains(warning));
        assert_eq!(warned, !usable, "{span}: {:?}", o.notes);
    }
}

#[test]
fn an_empty_tenting_side_reads_as_covered() {
    // `(front)` with no value is read as `(front yes)`, as elsewhere in the reader.
    let o = read(&format!(
        "{HEAD}(via (at 1 2) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"B.Cu\") (tenting (front) (back no)) (net 0))\n)"
    ))
    .unwrap();
    assert!(o.board.copper.iter().any(|c| matches!(
        c,
        board_model::CopperItem::Via {
            tented: [Some(true), Some(false)],
            ..
        }
    )));
}

fn arc_pad_board(prim: &str) -> board_model::ReadOutcome {
    let text = format!(
        "{HEAD}(footprint \"t:x\" (layer \"F.Cu\") (at 5 5) (property \"Reference\" \"U1\")\n\
         (pad \"1\" smd custom (at 0 0) (size 1 1) (layers \"F.Cu\") (options (anchor rect)) \
         (primitives {prim})))\n)"
    );
    read(&text).unwrap()
}

fn pad_shapes(o: &board_model::ReadOutcome) -> Vec<board_model::Contour> {
    o.board
        .copper
        .iter()
        .find_map(|c| match c {
            board_model::CopperItem::PolygonPad { shapes, .. } => Some(shapes.clone()),
            _ => None,
        })
        .unwrap()
}

#[test]
fn a_clockwise_arc_stroke_and_its_counter_clockwise_twin_are_the_same_band() {
    // A quarter circle of radius 2 about the pad's center, written both ways round, and the
    // same with a half circle and with three quarters.
    for (a, m, b) in [
        ("2 0", "1.4142136 -1.4142136", "0 -2"),
        ("2 0", "0 -2", "-2 0"),
        ("2 0", "-2 0", "0 2"),
    ] {
        let one = arc_pad_board(&format!(
            "(gr_arc (start {a}) (mid {m}) (end {b}) (width 0.3))"
        ));
        let twin = arc_pad_board(&format!(
            "(gr_arc (start {b}) (mid {m}) (end {a}) (width 0.3))"
        ));
        // Shape 0 is the anchor; the stroke is what follows.
        let (s1, s2) = (pad_shapes(&one), pad_shapes(&twin));
        assert!(s1.len() >= 2, "{a} {m} {b}");
        // The two read the circle from the same points in another order, so they agree to the
        // last digits only: compare to six decimals.
        let show = |v: &[board_model::Contour]| format!("{v:.6?}").replace("-0.000000", "0.000000");
        assert_eq!(show(&s1), show(&s2), "{a} {m} {b}");
        assert!(!one.notes.iter().any(|n| n.severity == Severity::Dropped));
    }
}

#[test]
fn a_gr_arc_through_points_on_one_line_is_a_straight_stroke() {
    let o = arc_pad_board("(gr_arc (start 0 0) (mid 1 0) (end 2 0) (width 0.3))");
    let shapes = pad_shapes(&o);
    // The anchor and one capsule: two lines and two arcs, 2 + 0.3 long.
    assert_eq!(shapes.len(), 2);
    assert_eq!(shapes[1].segments.len(), 4);
    assert!(!o.notes.iter().any(|n| n.severity == Severity::Dropped));
}

#[test]
fn a_pads_solder_mask_margin_wins_over_its_footprints() {
    let text = format!(
        "{HEAD}(footprint \"t:x\" (layer \"F.Cu\") (at 5 5) (solder_mask_margin 0.07) \
         (property \"Reference\" \"U1\")\n\
         (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\") (solder_mask_margin -0.05))\n\
         (pad \"2\" smd rect (at 2 0) (size 1 1) (layers \"F.Cu\")))\n\
         (footprint \"t:y\" (layer \"F.Cu\") (at 15 5) (property \"Reference\" \"U2\")\n\
         (pad \"1\" smd rect (at 0 0) (size 1 1) (layers \"F.Cu\")))\n)"
    );
    let o = read(&text).unwrap();
    let got: Vec<_> = o
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            board_model::CopperItem::Pad {
                mask_expansion,
                tented,
                ..
            } => Some((*mask_expansion, *tented)),
            _ => None,
        })
        .collect();
    assert_eq!(
        got,
        vec![
            // None of them names a mask layer, so the mask covers their front.
            ([Some(-0.05); 2], [Some(true), None]),
            ([Some(0.07); 2], [Some(true), None]),
            ([None; 2], [Some(true), None]),
        ]
    );
}

#[test]
fn a_copper_polygon_with_an_arc_keeps_it_filled_or_as_its_edge() {
    // On F.Cu: from (10, 9) an arc through (11, 10) to (10, 11) (radius 1 about (10, 10)), then
    // straight to (9.5, 11), (9.5, 9) and back. Filled, it is one region whose edge holds the arc;
    // not filled, its edge is three tracks and a track arc.
    let shape = |fill: &str| {
        format!(
            "{HEAD}(gr_poly (pts (arc (start 10 9) (mid 11 10) (end 10 11)) (xy 9.5 11) (xy 9.5 9))\n\
               (stroke (width 0.1) (type solid)) (fill {fill}) (layer \"F.Cu\"))\n)"
        )
    };
    let o = read(&shape("yes")).unwrap();
    assert!(
        o.notes.iter().all(|n| n.severity != Severity::Dropped),
        "{:?}",
        o.notes
    );
    let region = o.board.copper.iter().find_map(|c| match c {
        board_model::CopperItem::Region { contour, holes, .. } => Some((contour, holes)),
        _ => None,
    });
    let (contour, holes) = region.unwrap();
    assert!(holes.is_empty());
    assert!(contour.segments.iter().any(|s| matches!(
        s,
        board_model::Segment::Arc { radius, .. } if (radius - 1.0).abs() < 1e-9
    )));
    let o = read(&shape("no")).unwrap();
    assert!(
        o.notes.iter().all(|n| n.severity != Severity::Dropped),
        "{:?}",
        o.notes
    );
    let arcs = o
        .board
        .copper
        .iter()
        .filter(|c| matches!(c, board_model::CopperItem::TrackArc { radius, start_deg, end_deg, .. }
            if (radius - 1.0).abs() < 1e-9 && (start_deg - 270.0).abs() < 1e-6 && (end_deg - 90.0).abs() < 1e-6))
        .count();
    assert_eq!(arcs, 1);
    let tracks = o
        .board
        .copper
        .iter()
        .filter(|c| matches!(c, board_model::CopperItem::Track { .. }))
        .count();
    assert_eq!(tracks, 3);
    assert!(!o
        .board
        .copper
        .iter()
        .any(|c| matches!(c, board_model::CopperItem::Region { .. })));
}

#[test]
fn a_footprint_zone_fill_off_copper_is_named_and_not_copper() {
    let text = format!(
        "{HEAD}(footprint \"lib:Z\" (layer \"F.Cu\") (at 10 10)\n\
           (zone (layer \"Dwgs.User\") (polygon (pts (xy 9 9) (xy 11 9) (xy 11 11)))\n\
             (filled_polygon (layer \"Dwgs.User\") (pts (xy 9 9) (xy 11 9) (xy 11 11)))))\n)"
    );
    let o = read(&text).unwrap();
    assert!(!o
        .board
        .copper
        .iter()
        .any(|c| matches!(c, board_model::CopperItem::Region { .. })));
    assert!(o.notes.iter().any(|n| n.severity == Severity::Dropped
        && n.message == "1 zone fill(s) on layer Dwgs.User (only copper, mask, and silkscreen zones are read)"));
}

/// A footprint whose `attr` holds `dnp` is not fitted; one without it, or without `attr`, is.
#[test]
fn a_do_not_populate_footprint_is_not_fitted() {
    let footprint = |reference: &str, attr: &str| {
        format!(
            "(footprint \"R_0603\" (layer \"F.Cu\") (at 10 10) {attr}
              (property \"Reference\" \"{reference}\" (at 0 0) (layer \"F.SilkS\")))
"
        )
    };
    let text = format!(
        "{HEAD}{}{}{})",
        footprint("R1", "(attr smd dnp)"),
        footprint("R2", "(attr smd exclude_from_bom)"),
        footprint("R3", "")
    );
    let o = read(&text).unwrap();
    let fitted: Vec<(&str, bool)> = o
        .board
        .components
        .iter()
        .map(|c| (c.designator.as_str(), c.fitted))
        .collect();
    assert_eq!(fitted, [("R1", false), ("R2", true), ("R3", true)]);
}

/// Two entries of one variant that disagree about a DNP part: the first is kept, so the part is
/// in one list only, and a warning says so.
#[test]
fn a_part_is_never_both_fitted_and_left_out_in_one_variant() {
    let text = format!(
        "{HEAD}(variants (variant (name \"V\")))\n\
         (footprint \"R_0603\" (layer \"F.Cu\") (at 10 10) (attr smd dnp)\n\
           (property \"Reference\" \"R1\" (at 0 0) (layer \"F.SilkS\"))\n\
           (variant (name \"V\") (dnp no)) (variant (name \"V\") (dnp yes)))\n)"
    );
    let o = read(&text).unwrap();
    let [v] = o.board.variants.as_slice() else {
        panic!("{:?}", o.board.variants)
    };
    assert_eq!(v.fitted, ["R1"]);
    assert!(v.not_fitted.is_empty());
    assert!(o.notes.iter().any(|n| n.severity == Severity::Warning
        && n.message.contains("both fit and leave out a part in V")));
}

/// Every variant and every part of it is found by name, in a board with many of both.
#[test]
fn many_variants_and_parts_are_each_read_once() {
    let names: String = (0..5_000)
        .map(|i| format!("(variant (name \"V{i}\"))"))
        .collect();
    let parts: String = (0..200)
        .map(|i| {
            format!(
                "(footprint \"R\" (layer \"F.Cu\") (at {i} 10)
                 (property \"Reference\" \"R{i}\" (at 0 0) (layer \"F.SilkS\"))
                 (variant (name \"V4999\") (dnp yes)) (variant (name \"V4999\") (dnp yes))
                 (variant (name \"V{i}\") (dnp yes)))"
            )
        })
        .collect();
    let text = format!("{HEAD}(variants {names} (variant (name \"V7\"))) {parts})");
    let o = read(&text).unwrap();
    assert_eq!(o.board.variants.len(), 5_000);
    assert_eq!(o.board.variants[4_999].not_fitted.len(), 200);
    assert_eq!(o.board.variants[7].not_fitted, ["R7"]);
    assert!(o.notes.iter().any(|n| n.message.contains("listed twice")));
}

/// Layers are compared with each other, and a rule area on `*.Cu` lies on each of them, so a
/// board has no more than 256.
#[test]
fn a_board_with_hundreds_of_layers_is_an_error() {
    let board = |count: usize| {
        let layers: String = (0..count)
            .map(|i| format!("({i} \"In{i}.Cu\" signal)"))
            .collect();
        format!("(kicad_pcb (version 20260206) (generator \"t\") (layers {layers}))")
    };
    assert!(KiCad.read(board(256).as_bytes()).is_ok());
    for result in [
        KiCad.read(board(257).as_bytes()).map(|_| ()),
        KiCad.layers(board(257).as_bytes()).map(|_| ()),
    ] {
        assert!(matches!(result, Err(ReadError::Invalid(m)) if m.contains("256 layers")));
    }
}

/// Two colors of one layer: the first counts, in one entry of the stack-up or in two.
#[test]
fn a_second_color_of_a_layer_is_noted_once_for_each() {
    let text = "(kicad_pcb (version 20260206) (generator \"t\")
      (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (1 \"F.Mask\" user) (3 \"B.Mask\" user))
      (setup (stackup
        (layer \"F.Mask\" (color \"Red\") (color \"Blue\"))
        (layer \"B.Mask\" (color \"Red\"))
        (layer \"F.Mask\" (color \"Green\")))))";
    let o = read(text).unwrap();
    let notes: Vec<&str> = o
        .notes
        .iter()
        .map(|n| n.message.as_str())
        .filter(|m| m.contains("unused appearance data"))
        .collect();
    let all = notes.join(" ");
    assert!(all.contains("Blue") && all.contains("Green"), "{all}");
    assert!(!all.contains("Red"), "{all}");
}

/// A pad with both a back shape of its own (KiCad's pad stack, `(mode front_inner_back)` with a
/// `B.Cu` layer, as on k10-padstack) and an oval drill (`(drill oval 2 0.8)`, as on
/// k10-oval-drills), and one that also has a drill offset. The first stays a plain pad: oval
/// 3 x 1.6 on the front, a 3.2 x 2 rectangle on the back, a slot 2 long and 0.8 wide along x.
/// The second, rect 3 x 2 with a round 2.4 back and `(offset 0.4 0)`, is drawn as outlines on
/// both faces, each moved 0.4 along x off its 1.6 x 0.8 slot, which stays on the pad's position.
#[test]
fn a_pad_with_a_back_shape_and_an_oval_drill_keeps_both() {
    let text = "(kicad_pcb (version 20260206) (generator \"pcbnew\") (generator_version \"10.0\")\n\
      (general (thickness 1.6))\n\
      (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n\
      (footprint \"test:Both\" (layer \"F.Cu\") (at 100 100)\n\
        (pad \"1\" thru_hole oval (at 10 10) (size 3 1.6) (drill oval 2 0.8) (layers \"*.Cu\")\n\
          (padstack (mode front_inner_back) (layer \"B.Cu\" (shape rect) (size 3.2 2))))\n\
        (pad \"2\" thru_hole rect (at 20 10) (size 3 2) (drill oval 1.6 0.8 (offset 0.4 0)) (layers \"*.Cu\")\n\
          (padstack (mode front_inner_back) (layer \"B.Cu\" (shape circle) (size 2.4 2.4)))))\n\
      (gr_rect (start 100 100) (end 150 130) (stroke (width 0.1) (type default)) (fill no) (layer \"Edge.Cuts\")))";
    let o = read(text).unwrap();
    let near = |a: f64, b: f64| (a - b).abs() <= 0.001;
    let slot = |h: &Option<board_model::Hole>, w: f64, l: f64| {
        matches!(*h, Some(board_model::Hole::Slot { width, length, rotation_deg })
            if near(width, w) && near(length, l) && near(rotation_deg, 0.0))
    };
    let bounds = |c: &[board_model::Contour]| {
        let mut b = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for s in c.iter().flat_map(|c| &c.segments) {
            let (lo, hi) = match *s {
                board_model::Segment::Line { from, to } => (from, to),
                board_model::Segment::Arc { center, radius, .. } => (
                    board_model::Point {
                        x: center.x - radius,
                        y: center.y - radius,
                    },
                    board_model::Point {
                        x: center.x + radius,
                        y: center.y + radius,
                    },
                ),
            };
            for p in [lo, hi] {
                b = (b.0.min(p.x), b.1.min(p.y), b.2.max(p.x), b.3.max(p.y));
            }
        }
        b
    };
    let at = |p: &board_model::Point, x: f64, y: f64| near(p.x, x) && near(p.y, y);
    let first = o
        .board
        .copper
        .iter()
        .find(|c| matches!(c, board_model::CopperItem::Pad { at: p, .. } if at(p, 110.0, -110.0)))
        .unwrap();
    let board_model::CopperItem::Pad {
        shape,
        size_x,
        size_y,
        bottom,
        hole,
        plated,
        ..
    } = first
    else {
        unreachable!()
    };
    assert!(*shape == board_model::PadShape::Oval && near(*size_x, 3.0) && near(*size_y, 1.6));
    let (bs, bw, bh) = bottom.unwrap();
    assert!(bs == board_model::PadShape::Rectangle && near(bw, 3.2) && near(bh, 2.0));
    assert!(slot(hole, 0.8, 2.0) && *plated, "{hole:?}");
    let second = o
        .board
        .copper
        .iter()
        .find(|c| matches!(c, board_model::CopperItem::PolygonPad { at: p, .. } if at(p, 120.0, -110.0)))
        .unwrap();
    let board_model::CopperItem::PolygonPad {
        shapes,
        bottom,
        hole,
        ..
    } = second
    else {
        unreachable!()
    };
    assert!(slot(hole, 0.8, 1.6), "{hole:?}");
    let f = bounds(shapes);
    assert!(
        near(f.0, 118.9) && near(f.1, -111.0) && near(f.2, 121.9) && near(f.3, -109.0),
        "{f:?}"
    );
    let b = bounds(bottom.as_deref().unwrap());
    assert!(
        near(b.0, 119.2) && near(b.1, -111.2) && near(b.2, 121.6) && near(b.3, -108.8),
        "{b:?}"
    );
}

#[test]
fn kicad_10_knockout_layer_flag_and_child_are_equivalent() {
    let source = include_str!("boards/text-knockout.kicad_pcb");
    for s in [
        source.to_owned(),
        source.replace(
            "(layer \"F.SilkS\" knockout)",
            "(layer \"F.SilkS\") (knockout yes)",
        ),
    ] {
        let o = read(&s).unwrap();
        assert_eq!(o.board.texts.len(), 2);
        assert!(o.board.texts[0].knockout);
        assert!(!o.board.texts[1].knockout);
    }
}

#[test]
fn hidden_models_are_counted_once_and_the_first_shown_model_survives() {
    for hidden in ["(hide yes)", "hide"] {
        for shown in ["", "(model \"shown.step\" (hide no))"] {
            let text = format!(
                "{HEAD}(footprint \"test:R_0603\" (layer \"F.Cu\") (at 5 5)
                 (property \"Reference\" \"R1\")
                 (model \"hidden.step\" {hidden})
                 (model \"also-hidden.step\" {hidden}) {shown}))"
            );
            let o = read(&text).unwrap();
            let p = &o.board.components[0];
            assert_eq!(p.models_hidden, shown.is_empty());
            // The hidden links are kept apart, for a target that keeps links.
            let links: Vec<&str> = p.hidden_models.iter().map(|m| m.name.as_str()).collect();
            assert_eq!(links, ["hidden.step", "also-hidden.step"]);
            assert_eq!(p.models.len(), usize::from(!shown.is_empty()));
            if !shown.is_empty() {
                assert_eq!(p.models[0].name, "shown.step");
            }
            let notes: Vec<_> = o
                .notes
                .iter()
                .filter(|n| n.message.contains("hidden 3D model"))
                .collect();
            assert_eq!(notes.len(), 1);
            assert_eq!(notes[0].severity, Severity::Info);
            assert_eq!(
                notes[0].message,
                "2 hidden 3D model(s) were omitted, as KiCad hides them"
            );
            assert!(!o.notes.iter().any(|n| n.message.contains("extra 3D")));
        }
    }
}

#[test]
fn model_opacity_is_optional_clamped_and_finite() {
    for (setting, expected, noted) in [
        ("", None, false),
        ("(opacity 0.5)", Some(0.5), false),
        ("(opacity 1.7)", Some(1.0), true),
        ("(opacity -0.2)", Some(0.0), true),
        ("(opacity 0)", Some(0.0), false),
        ("(opacity NaN)", None, true),
        ("(opacity inf)", None, true),
        ("(opacity -inf)", None, true),
        ("(opacity 1e400)", None, true),
    ] {
        let o = read(&format!(
            "{HEAD}(footprint \"test:U\" (layer \"F.Cu\") (at 5 5)
             (model \"shown.step\" {setting})))"
        ))
        .unwrap();
        assert_eq!(
            o.board.components[0].models[0].opacity, expected,
            "{setting}"
        );
        assert_eq!(
            o.notes.iter().any(|n| n.message.contains("opacity")),
            noted,
            "{setting}"
        );
    }
}

#[test]
fn several_model_references_keep_their_own_transforms_and_limit() {
    let visible = "(model \"a.step\" (offset (xyz 1 2 3)) (rotate (xyz 10 20 30)) (opacity 0.4) (scale (xyz 1.5 1.5 1.5)))";
    let text = format!("{HEAD}(footprint \"test\" (layer \"F.Cu\") (at 0 0) (property \"Reference\" \"R1\") {visible} (model \"hidden.step\" hide) (model \"b.step\" (offset (xyz 4 5 6)))))");
    let text = text.replacen(HEAD, &format!("{HEAD}(gr_rect (start 0 0) (end 20 10) (stroke (width 0.1)) (fill no) (layer \"Edge.Cuts\"))"), 1);
    let o = read(&text).unwrap();
    let m = &o.board.components[0].models;
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].offset, [1., 2., 3.]);
    assert_eq!(m[1].offset, [4., 5., 6.]);
    assert_eq!(m[0].rotation_deg, [-10., -20., -30.]);
    assert_eq!(m[0].opacity, Some(0.4));
    assert_eq!(m[0].scale, [1.5; 3]);
    assert!(!o
        .notes
        .iter()
        .any(|n| n.severity == Severity::Warning || n.severity == Severity::Dropped));
    assert!(o
        .notes
        .iter()
        .any(|n| n.message.starts_with("3 3D model file(s)")));
    let text = format!(
        "{HEAD}(footprint \"test\" (layer \"F.Cu\") (at 0 0) {}))",
        "(model \"a.step\")".repeat(67)
    );
    let o = read(&text).unwrap();
    assert_eq!(o.board.components[0].models.len(), 64);
    assert!(o
        .notes
        .iter()
        .any(|n| n.message.starts_with("3 3D model reference(s) past the 64")));
    assert!(o
        .notes
        .iter()
        .any(|n| n.message.starts_with("67 3D model file(s)")));
}

#[test]
fn text_defaults_and_file_thickness_survive_reading() {
    use board_model::TextFont;
    // Defaults measured on our CC0 text-nothick board at these six sizes.
    // The model keeps file thickness for placement; drawing alone clamps its pen.
    for size in [0.8, 1.0, 1.27, 1.5, 2.0, 3.0] {
        for style in ["", "(bold yes)"] {
            for explicit in [false, true] {
                let thickness = if explicit { "(thickness 0.3)" } else { "" };
                let effects = format!("(effects (font (size {size} {size}) {style} {thickness}))");
                let source = format!(
                    "(kicad_pcb (version 20241229) (generator pcbnew)
                     (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (37 \"F.SilkS\" user))
                     (gr_text \"H\" (at 10 10) (layer \"F.SilkS\") {effects})
                     (footprint \"Test\" (layer \"F.Cu\") (at 20 20)
                       (property \"Reference\" \"R1\" (at 0 0) (layer \"F.SilkS\") {effects})))"
                );
                let board = read(&source).unwrap().board;
                assert_eq!(board.texts.len(), 2);
                for text in board.texts {
                    let TextFont::Stroke { width, .. } = text.font else {
                        panic!("stroke font")
                    };
                    let expected = if explicit { 0.3 } else { 0.0 };
                    assert!(
                        (width - expected).abs() < 0.002,
                        "{}: {width} vs {expected}",
                        text.content
                    );
                }
            }
        }
    }
}

/// Original hand-written CC0 boards. KiCad 10.0.9's Gerber export of the mask opens on them:
/// without a board setting only the front of the second via, and with one that opens both sides,
/// all four.
#[test]
fn vias_without_a_word_follow_the_board() {
    let read_with = |setup: &str| {
        let text = format!(
            r#"(kicad_pcb (version 20260206) (generator "hand")
(general (thickness 1.6))
(layers (0 "F.Cu" signal) (2 "B.Cu" signal) (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user))
{setup}
(via (at 10 10) (size 1) (drill 0.4) (layers "F.Cu" "B.Cu") (net "N"))
(via (at 14 10) (size 1) (drill 0.4) (layers "F.Cu" "B.Cu") (tenting (front no) (back none)) (net "N"))
(gr_rect (start 0 0) (end 30 20) (stroke (width 0.1) (type default)) (fill no) (layer "Edge.Cuts"))
)"#
        );
        let read = KiCad.read(text.as_bytes()).unwrap();
        let vias = read.board.copper.iter().filter_map(|item| match item {
            board_model::CopperItem::Via { tented, .. } => Some(*tented),
            _ => None,
        });
        vias.collect::<Vec<_>>()
    };
    let (covered, open) = (Some(true), Some(false));
    assert_eq!(read_with(""), [[covered, covered], [open, covered]]);
    let setup = "(setup (pad_to_mask_clearance 0) (tenting (front no) (back no)))";
    assert_eq!(read_with(setup), [[open, open], [open, open]]);
}

#[test]
fn legacy_via_overrides_remain_covered_in_step() {
    for flags in ["none", "front", "back", "front back", ""] {
        let text = format!(
            r#"{HEAD}(via (at 1 2) (size 0.8) (drill 0.4) (layers "F.Cu" "B.Cu") (tenting {flags}) (net 0)))"#
        );
        let o = KiCad.read(text.as_bytes()).unwrap();
        assert!(matches!(
            o.board.copper.as_slice(),
            [board_model::CopperItem::Via {
                tented: [Some(true), Some(true)],
                ..
            }]
        ));
        assert!(o
            .notes
            .iter()
            .any(|n| n.message.contains("legacy via tenting")));
    }
}

/// A board with one drawing, whose stroke is written with a width of 0.
fn zero_width_drawing(shape: &str, layer: &str) -> board_model::ReadOutcome {
    read(&format!(
        "(kicad_pcb (version 20260206) (generator \"pcbnew\") (generator_version \"10.0\")\n\
         (general (thickness 1.6))\n\
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user) \
         (1 \"F.Mask\" user) (3 \"B.Mask\" user) (5 \"F.SilkS\" user) (7 \"B.SilkS\" user))\n\
         ({shape} (layer \"{layer}\")))"
    ))
    .unwrap()
}

/// Our board `k10-zero-strokes-everywhere` proves KiCad's width of 0.1. No board of ours has a
/// fill with another word than `yes`, `no`, `none`, or `solid`, so such a shape keeps its 0.
#[test]
fn a_mask_line_of_width_zero_opens_or_is_noted() {
    let line = "gr_line (start 1 1) (end 5 1) (stroke (width 0) (type solid))";
    for layer in ["F.Mask", "B.Mask"] {
        let out = zero_width_drawing(line, layer);
        assert_eq!(out.board.mask_openings.len(), 1);
        assert!(!out.notes.iter().any(|n| n.message.contains("zero width")));
    }

    let ring = "gr_circle (center 5 5) (end 6 5) (stroke (width 0) (type solid)) (fill other)";
    let back = zero_width_drawing(ring, "B.Mask");
    assert!(back.board.mask_openings.is_empty());
    let note = "1 drawing item(s) of zero width on the Bottom solder mask omitted";
    assert!(
        back.notes
            .iter()
            .any(|n| n.severity == Severity::Dropped && n.message == note),
        "{:?}",
        back.notes
    );
}

/// The width that KiCad gives goes to what is not filled. A circle that says nothing of a fill is.
#[test]
fn a_drawing_of_width_zero_gets_the_width_that_kicad_gives() {
    let width = |shape: &str, layer: &str| {
        let out = zero_width_drawing(shape, layer);
        match out.board.graphics.as_slice() {
            [Graphic::Line { width, .. } | Graphic::Arc { width, .. }] => *width,
            other => panic!("{shape}: {other:?}"),
        }
    };
    let stroke = "(stroke (width 0) (type solid))";
    let line = format!("gr_line (start 1 1) (end 5 1) {stroke}");
    let arc = format!("gr_arc (start 1 1) (mid 2 2) (end 3 1) {stroke}");
    let circle = format!("gr_circle (center 5 5) (end 6 5) {stroke}");
    assert_eq!(width(&line, "F.SilkS"), 0.1);
    assert_eq!(width(&arc, "F.SilkS"), 0.1);
    assert_eq!(width(&format!("{circle} (fill no)"), "F.SilkS"), 0.1);
    assert_eq!(width(&line, "B.SilkS"), 0.1);
    let disc = zero_width_drawing(&circle, "F.SilkS").board.graphics;
    assert!(matches!(disc.as_slice(), [Graphic::Area { .. }]));
    // A stated width is kept, and so is what it says of the fill.
    let wide = circle.replace("(width 0)", "(width 0.3)");
    assert_eq!(width(&wide, "F.SilkS"), 0.3);
}

/// The board's own outline is drawn 0.1 wide too.
#[test]
fn an_outline_of_width_zero_is_drawn_as_kicad_draws_it() {
    let shape = "gr_rect (start 0 0) (end 9 5) (stroke (width 0) (type solid)) (fill no)";
    let out = zero_width_drawing(shape, "Edge.Cuts");
    assert_eq!(out.board.outline_width, Some(0.1));
    // KiCad fills a rectangle that says nothing of a fill, and then its line has no width.
    let out = zero_width_drawing(&shape.replace(" (fill no)", ""), "Edge.Cuts");
    assert_eq!(out.board.outline_width, None);
}

/// KiCad 10.0.9, run on such a file, gives an old line and arc a width of 0.1 too, and an old
/// polygon on the outline, which it does not fill.
#[test]
fn drawings_of_kicad_5_without_a_width_are_read_as_kicad_loads_them() {
    let out = read(
        "(kicad_pcb (version 20171130) (host pcbnew \"(5.1.9)\")\n\
         (general (thickness 1.6))\n\
         (layers (0 F.Cu signal) (31 B.Cu signal) (37 F.SilkS user) (44 Edge.Cuts user))\n\
         (gr_line (start 1 1) (end 5 1) (layer F.SilkS) (width 0))\n\
         (gr_arc (start 5 5) (end 7 5) (angle 90) (layer F.SilkS) (width 0))\n\
         (gr_circle (center 15 5) (end 16 5) (layer F.SilkS) (width 0))\n\
         (gr_poly (pts (xy 0 0) (xy 20 0) (xy 20 10) (xy 0 10)) (layer Edge.Cuts) (width 0)))",
    )
    .unwrap();
    assert!(matches!(
        out.board.graphics.as_slice(),
        [
            Graphic::Line { width: 0.1, .. },
            Graphic::Arc { width: 0.1, .. },
            Graphic::Area { .. }
        ]
    ));
    assert_eq!(out.board.outline_width, Some(0.1));
}
