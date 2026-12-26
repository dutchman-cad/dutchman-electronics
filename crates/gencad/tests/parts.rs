//! Parts and pads against the boards that the exports come from.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
mod support;
use board_model::{Board, CopperItem, PadShape, Placement, Point, Side};
use support::{near, pads, read, read_kicad, same_box, Pad, PAIRS};

const RESISTOR: &str = include_str!("boards/k10-one-resistor.cad");
const BOTTOM: &str = include_str!("boards/k10-one-bottom-resistor.cad");

/// The name of a footprint without its library, which an export has and our KiCad reader has not.
fn plain(footprint: &str) -> Option<&str> {
    footprint.rsplit(':').next()
}

/// Every part of a board is one of the other board, with its place, turn, side, and names.
fn same_parts(name: &str, ours: &Board, theirs: &Board) {
    assert_eq!(ours.components.len(), theirs.components.len(), "{name}");
    let mut left: Vec<&Placement> = theirs.components.iter().collect();
    for part in &ours.components {
        let at = left.iter().position(|other| {
            let turn = (part.rotation_deg - other.rotation_deg).rem_euclid(360.0);
            part.designator == other.designator
                && plain(&part.footprint) == plain(&other.footprint)
                && part.comment == other.comment
                && part.side == other.side
                && near(part.at, other.at)
                && !(0.001..=359.999).contains(&turn)
        });
        let Some(at) = at else {
            panic!("{name}: {part:?} is not one of {left:?}");
        };
        left.remove(at);
    }
}

/// The pads whose copper the export has wrong, or whose hole is a slot there: their box is not
/// compared. `docs/gencad/format-notes.md` says what is wrong with each.
fn wrong_in_the_file(name: &str, pad: &Pad) -> bool {
    matches!(
        (name, pad.owner.as_str(), pad.number.as_str()),
        // Cut corners, turned twice.
        ("k10-pad-shapes-turned", "U1", "4")
            | ("k10-pad-shapes-turned", "U2", "3")
            // A trapezoid upside down. One that is not turned by a slant has the same box.
            | ("k10-pad-shapes-turned", "U2", "2")
            // Other trapezoids of the same size, for which the file has the drawing of pad 2.
            | ("k10-pad-shapes", "U1", "3" | "4")
            // The drawing of another pad.
            | ("k10-padstack", "U2", "1")
    )
}

/// The pads whose copper the export leaves out: KiCad gives this one the drawing of a
/// pad that only opens the mask or the paste. A note says so.
fn missing_in_the_file(name: &str, pad: &Pad) -> bool {
    (name, pad.owner.as_str(), pad.number.as_str()) == ("k10-bare-openings", "J1", "A")
}

/// Every pad of an export is a pad of the board, on the same faces, with the same hole and copper.
fn same_pads(name: &str, ours: &Board, theirs: &Board) {
    let mut left = pads(theirs);
    for pad in pads(ours) {
        let skip = wrong_in_the_file(name, &pad);
        let slots = name == "k10-oval-drills";
        let at = left.iter().position(|other| {
            let hole = match (pad.hole, other.hole) {
                (None, None) => true,
                (Some((a, wide, plated)), Some((b, narrow, other))) => {
                    near(a, b) && plated == other && (slots || (wide - narrow).abs() < 0.001)
                }
                _ => false,
            };
            pad.owner == other.owner
                && pad.number == other.number
                && pad.net == other.net
                && pad.faces == other.faces
                && hole
                && (skip || same_box(&pad, other))
        });
        let Some(at) = at else {
            let same: Vec<_> = left.iter().filter(|p| p.owner == pad.owner).collect();
            panic!("{name}: {pad:?} is not one of {same:?}");
        };
        left.remove(at);
    }
    left.retain(|pad| !missing_in_the_file(name, pad));
    assert!(left.is_empty(), "{name}: not in the export: {left:?}");
}

#[test]
fn every_part_and_pad_is_that_of_the_board() {
    for (name, cad, board) in PAIRS {
        let (ours, theirs) = (read(cad).board, read_kicad(board).board);
        same_parts(name, &ours, &theirs);
        same_pads(name, &ours, &theirs);
    }
}

/// The three boards of `tests/boards/sources`: a negative place, a turned part, and `ORIGIN`.
#[test]
fn places_turns_and_origins() {
    for (name, cad, board) in [
        (
            "gencad-negative",
            include_str!("boards/gencad-negative.cad"),
            include_str!("boards/sources/gencad-negative.kicad_pcb"),
        ),
        (
            "gencad-turned",
            include_str!("boards/gencad-turned.cad"),
            include_str!("boards/sources/gencad-turned.kicad_pcb"),
        ),
        (
            "gencad-origin",
            include_str!("boards/gencad-origin.cad"),
            include_str!("boards/sources/gencad-origin.kicad_pcb"),
        ),
        (
            "gencad-origin.stored",
            include_str!("boards/gencad-origin.stored.cad"),
            include_str!("boards/sources/gencad-origin.kicad_pcb"),
        ),
    ] {
        let (ours, theirs) = (read(cad).board, read_kicad(board).board);
        same_parts(name, &ours, &theirs);
        same_pads(name, &ours, &theirs);
    }
    // The numbers of sources/README.txt.
    let turned = read(include_str!("boards/gencad-turned.cad")).board;
    let CopperItem::Pad {
        at, rotation_deg, ..
    } = &turned.copper[0]
    else {
        panic!("a plain pad: {:?}", turned.copper[0]);
    };
    assert!(near(
        *at,
        Point {
            x: 124.30718,
            y: -115.4
        }
    ));
    assert!((rotation_deg - 30.0).abs() < 1e-9);
}

/// KiCad's options change the file and not the board.
#[test]
fn options_of_the_export_give_the_same_board() {
    let slots = include_str!("boards/k10-oval-drills.cad");
    for (name, plain, option) in [
        (
            "flip",
            BOTTOM,
            include_str!("boards/k10-one-bottom-resistor.flip.cad"),
        ),
        (
            "flip",
            slots,
            include_str!("boards/k10-oval-drills.flip.cad"),
        ),
        (
            "unique-pins",
            include_str!("boards/k10-bare-openings.cad"),
            include_str!("boards/k10-bare-openings.pins.cad"),
        ),
    ] {
        let (a, b) = (read(plain).board, read(option).board);
        same_parts(name, &a, &b);
        same_pads(name, &a, &b);
    }
    // Without $DEVICES the footprint has the name of the shape, and SHEET still has the value.
    let shapes = read(include_str!("boards/k10-one-bottom-resistor.shapes.cad")).board;
    same_pads("unique-footprints", &shapes, &read(BOTTOM).board);
    assert_eq!(shapes.components[0].footprint, "R1");
    assert_eq!(shapes.components[0].comment, "10k");
}

#[test]
fn a_shared_device_does_not_give_its_value_to_other_parts() {
    let board = read(include_str!("boards/k10-all-features.cad")).board;
    let value = |name: &str| {
        let part = board.components.iter().find(|c| c.designator == name);
        part.unwrap().comment.clone()
    };
    assert_eq!(
        [value("R1"), value("R3"), value("R2")],
        ["10k", "4k7", "1k"]
    );
}

/// A file that KiCad did not write has no known meaning in SHEET, and a pin may be named `none`.
#[test]
fn meanings_of_kicad_are_used_for_its_files_only() {
    let text = include_str!("boards/k10-one-thru-hole-pads.cad");
    let numbers = |text: &str| -> Vec<String> {
        pads(&read(text).board)
            .into_iter()
            .map(|p| p.number)
            .collect()
    };
    assert_eq!(numbers(text), ["", "1", "2"]);
    let other = text.replacen("KiCad 10.0.9", "Other", 1);
    assert_eq!(numbers(&other), ["none", "1", "2"]);
    let other =
        RESISTOR
            .replacen("KiCad 10.0.9", "Other", 1)
            .replacen("Value: 10k", "Value: 22k", 1);
    assert_eq!(read(&other).board.components[0].comment, "10k");
}

#[test]
fn a_hole_without_copper_is_kept_and_an_opening_is_said() {
    let out = read(include_str!("boards/k10-mask-faces.cad"));
    let bare = pads(&out.board)
        .into_iter()
        .find(|p| p.number.is_empty())
        .unwrap();
    let (at, diameter, plated) = bare.hole.unwrap();
    assert!((diameter - 1.0).abs() < 1e-9 && !plated);
    assert!(near(
        at,
        Point {
            x: 117.0,
            y: -105.0
        }
    ));

    let out = read(include_str!("boards/k10-bare-openings.cad"));
    for note in [
        "5 pin(s) of parts with no copper and no hole omitted",
        "1 pad(s) with a number but no copper and no hole in the file omitted",
    ] {
        assert!(
            out.notes.iter().any(|n| n.message.starts_with(note)),
            "{note}: {:?}",
            out.notes
        );
    }
}

#[test]
fn a_slot_and_a_polygon_are_said() {
    let has = |text: &str, note: &str| read(text).notes.iter().any(|n| n.message.contains(note));
    assert!(has(
        include_str!("boards/k10-oval-drills.cad"),
        "hole(s) wider than the narrow side of their pad"
    ));
    assert!(has(
        include_str!("boards/k10-pad-shapes.cad"),
        "pad(s) drawn as polygons may differ from the board"
    ));
    assert!(!has(RESISTOR, "pad(s) drawn as polygons"));
}

#[test]
fn ovals_and_rounded_rectangles_are_plain_pads() {
    let board = read(include_str!("boards/k10-all-features.cad")).board;
    let shape = |wanted: &str| {
        board.copper.iter().find_map(|c| match c {
            CopperItem::Pad {
                owner,
                number,
                shape,
                ..
            } if owner.as_deref() == Some("U1") && number.as_deref() == Some(wanted) => {
                Some(*shape)
            }
            _ => None,
        })
    };
    assert_eq!(shape("1"), Some(PadShape::Round));
    assert_eq!(shape("2"), Some(PadShape::Rectangle));
    assert_eq!(shape("3"), Some(PadShape::Oval));
    let Some(PadShape::RoundedRectangle { radius_ratio }) = shape("4") else {
        panic!("{:?}", shape("4"));
    };
    assert!((radius_ratio - 0.25).abs() < 0.001);
    // Cut corners, a trapezoid, and two custom shapes are not.
    for number in ["5", "6", "7", "8"] {
        assert_eq!(shape(number), None, "{number}");
    }
}

#[test]
fn a_mirror_we_do_not_know_omits_the_pads_only() {
    for (from, to) in [
        (
            "SHAPE \"test:R_0603\" 0 0",
            "SHAPE \"test:R_0603\" MIRRORY 0",
        ),
        ("SHAPE \"test:R_0603\" 0 0", "SHAPE \"other\" 0 0"),
        ("LAYER TOP", "LAYER BOTTOM"),
    ] {
        assert!(RESISTOR.contains(from), "{from}");
        let out = read(&RESISTOR.replacen(from, to, 1));
        assert_eq!(out.board.components.len(), 1, "{to}");
        assert!(pads(&out.board).is_empty(), "{to}");
        assert!(
            out.notes
                .iter()
                .any(|n| n.message.contains("their pads are omitted")),
            "{to}"
        );
    }
    let out = read(&RESISTOR.replacen("LAYER TOP", "LAYER INSIDE", 1));
    assert!(out.board.components.is_empty());
    assert_eq!(read(BOTTOM).board.components[0].side, Side::Bottom);
}

/// A few lines of text that ask for more pads than we keep are refused before they are made.
#[test]
fn many_parts_with_many_pins_stop_at_a_limit() {
    let pins = "PIN \"1\" none 0 0 TOP 0 0\n".repeat(3000);
    let part = "COMPONENT \"R1\"\nPLACE 1 1\nLAYER TOP\nSHAPE \"many\" 0 0\n".repeat(3000);
    let text = RESISTOR
        .replacen("$SHAPES\n", &format!("$SHAPES\nSHAPE \"many\"\n{pins}"), 1)
        .replacen("$COMPONENTS\n", &format!("$COMPONENTS\n{part}"), 1);
    let error = board_model::InputFormat::read(&gencad::Gencad, text.as_bytes())
        .unwrap_err()
        .to_string();
    assert!(error.contains("too many pins"), "{error}");
}

fn said(text: &str, note: &str) -> bool {
    read(text).notes.iter().any(|n| n.message.starts_with(note))
}

#[test]
fn a_shape_without_its_mirror_words_omits_the_pads_only() {
    let text = RESISTOR.replacen("SHAPE \"test:R_0603\" 0 0", "SHAPE \"test:R_0603\"", 1);
    let out = read(&text);
    assert_eq!(out.board.components.len(), 1);
    assert!(pads(&out.board).is_empty());
    assert!(said(&text, "1 part(s) without a SHAPE, or mirrored"));
}

#[test]
fn what_a_sheet_and_a_missing_device_lose_is_said() {
    let sheet = "1 SHEET text(s) of parts omitted";
    assert!(!said(RESISTOR, sheet));
    assert!(said(&RESISTOR.replacen("KiCad 10.0.9", "Other", 1), sheet));
    assert!(said(&RESISTOR.replacen("RefDes: R1, ", "", 1), sheet));
    let device = "1 part(s) whose DEVICE is not in $DEVICES";
    assert!(!said(RESISTOR, device));
    let shapes = include_str!("boards/k10-one-bottom-resistor.shapes.cad");
    assert!(said(shapes, device));
}

/// A second pad with the name of the first one: the same drawing is no loss, another one is.
#[test]
fn a_repeated_pad_keeps_the_first_drawing() {
    let end = "\n$ENDPADS";
    let note = "1 pad(s) with the name of another one and another drawing omitted";
    let plain = read(RESISTOR).board;
    let same = "PAD P1 RECTANGULAR 0\nRECTANGLE -0.017716535433070866 -0.018700787401574805 \
                0.03543307086614173 0.03740157480314961\n$ENDPADS";
    let same = RESISTOR.replacen(end, same, 1);
    assert_eq!(read(&same).board, plain);
    assert!(!said(&same, note));
    let other = RESISTOR.replacen(end, "PAD P1 ROUND 0\nCIRCLE 0 0 0.01\n$ENDPADS", 1);
    assert_eq!(read(&other).board, plain);
    assert!(said(&other, note));
}

#[test]
fn a_hole_keeps_its_place_when_its_pad_draws_nothing() {
    let text = include_str!("boards/k10-one-thru-hole-pads.cad").replacen(
        "CIRCLE 0 0 0.03543307086614173\n",
        "",
        1,
    );
    let board = read(&text).board;
    let pad = pads(&board).into_iter().find(|p| p.number == "1").unwrap();
    let (_, diameter, plated) = pad.hole.unwrap();
    assert!((diameter - 1.0).abs() < 1e-9 && !plated);
    assert!(said(&text, "1 pad(s) with a hole whose drawing is missing"));
}

/// A square of 2 x 2 units of 0.01 inch with a smaller one inside it.
#[test]
fn a_pad_with_two_contours_is_said() {
    let square = |r: f64| {
        format!(
            "LINE -{r} -{r} {r} -{r}\nLINE {r} -{r} {r} {r}\n\
             LINE {r} {r} -{r} {r}\nLINE -{r} {r} -{r} -{r}\n"
        )
    };
    let rectangle = "RECTANGLE -0.017716535433070866 -0.018700787401574805 \
                     0.03543307086614173 0.03740157480314961\n";
    assert!(RESISTOR.contains(rectangle));
    let two = format!("{}{}", square(0.01), square(0.005));
    let text = RESISTOR.replacen(rectangle, &two, 1);
    let board = read(&text).board;
    assert_eq!(board.copper.len(), 2);
    for item in &board.copper {
        let CopperItem::PolygonPad { shapes, .. } = item else {
            panic!("a polygon: {item:?}");
        };
        assert_eq!(shapes.len(), 2);
    }
    assert!(said(&text, "1 pad(s) drawn with more than one contour"));
}
