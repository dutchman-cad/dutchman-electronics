//! Our own boards, against the numbers in their README.txt and in the Gerber and drill files that
//! DipTrace exported from them.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::expect_used
)]

use std::path::Path;

use board_model::{
    Board, Contour, CopperItem, Detection, Graphic, Hole, HorizontalAnchor, InputFormat, LayerKind,
    PadPaste, PadShape, Point, ReadError, ReadOutcome, Segment, Side, TextFont,
};
use diptrace::DipTrace;

const TOLERANCE: f64 = 1e-3;

fn bytes(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    std::fs::read(path).unwrap()
}

fn read(name: &str) -> ReadOutcome {
    DipTrace.read(&bytes(name)).unwrap()
}

/// Reads a board whose text is changed first.
fn changed(name: &str, from: &str, to: &str) -> Result<ReadOutcome, ReadError> {
    let text = String::from_utf8(bytes(name)).unwrap();
    assert!(text.contains(from), "{from}");
    DipTrace.read(text.replace(from, to).as_bytes())
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < TOLERANCE
}

fn at(p: Point, x: f64, y: f64) -> bool {
    near(p.x, x) && near(p.y, y)
}

/// The pads of a part, with number, place, layer, and net.
fn pads<'b>(board: &'b Board, part: &str) -> Vec<(&'b str, Point, usize, Option<&'b str>)> {
    (board.copper.iter())
        .filter_map(|item| match item {
            CopperItem::Pad {
                at, layer, owner, ..
            }
            | CopperItem::PolygonPad {
                at, layer, owner, ..
            } if owner.as_deref() == Some(part) => {
                Some((item.pad_number().unwrap(), *at, *layer, item.net()))
            }
            _ => None,
        })
        .collect()
}

fn vias(board: &Board) -> Vec<(Point, f64, f64)> {
    (board.copper.iter())
        .filter_map(|item| match item {
            CopperItem::Via {
                at,
                diameter,
                drill,
                ..
            } => Some((*at, *diameter, *drill)),
            _ => None,
        })
        .collect()
}

fn said(out: &ReadOutcome, words: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(words))
}

fn base_is_right(board: &Board) {
    assert!(near(board.thickness.unwrap(), 1.5696));
    assert_eq!(board.outline.outer.segments.len(), 4);
    let Segment::Line { from, to } = board.outline.outer.segments[1] else {
        panic!("not a line")
    };
    assert!(at(from, 50.0, 0.0) && at(to, 50.0, 30.0));
    let j1 = pads(board, "J1");
    assert_eq!((j1[0].0, j1[0].2, j1[0].3), ("1", 2, Some("NET1")));
    assert!(at(j1[0].1, 33.73, 20.0) && at(j1[1].1, 36.27, 20.0));
    let r1 = pads(board, "R1");
    assert_eq!((r1[1].0, r1[1].2, r1[1].3), ("2", 0, Some("NET1")));
    assert!(at(r1[0].1, 14.0, 10.0) && at(r1[1].1, 16.0, 10.0));
    let tracks: Vec<_> = (board.copper.iter())
        .filter_map(|item| match item {
            CopperItem::Track { from, to, .. } => Some((*from, *to)),
            _ => None,
        })
        .collect();
    assert_eq!(tracks.len(), 2);
    assert!(at(tracks[1].0, 24.0, 10.0) && at(tracks[1].1, 33.73, 20.0));
    assert!(vias(board).is_empty());
}

#[test]
fn the_base_board_is_read_in_each_unit() {
    for name in [
        "01-base/b1.dipxml",
        "09-units/b9-inch.dipxml",
        "09-units/b9-mil.dipxml",
    ] {
        base_is_right(&read(name).board);
    }
    let board = read("01-base/b1.dipxml").board;
    let names: Vec<&str> = board.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "Top",
            "Bottom",
            "all copper layers",
            "Top Silk",
            "Bottom Silk"
        ]
    );
    assert!(board.is_all_copper(2) && !board.is_all_copper(1));
    let r1 = &board.components[1];
    assert_eq!(
        (
            r1.designator.as_str(),
            r1.footprint.as_str(),
            r1.comment.as_str()
        ),
        ("R1", "TWO_SMD", "10k")
    );
    assert!(near(board.solder_mask_expansion.unwrap(), 0.05));
    assert!(board.nets_stated);
}

#[test]
fn arcs_and_cutouts_are_in_the_outline() {
    let outline = read("02-outline/b2.dipxml").board.outline;
    let radii: Vec<f64> = (outline.outer.segments.iter())
        .filter_map(|s| match s {
            Segment::Arc { radius, .. } => Some((radius * 100.0).round() / 100.0),
            Segment::Line { .. } => None,
        })
        .collect();
    assert_eq!(radii, [5.0, 3.0, 3.0, 5.0]);
    assert_eq!(outline.cutouts.len(), 2);
    assert_eq!(outline.cutouts[0].segments.len(), 4);
    for piece in &outline.cutouts[1].segments {
        let Segment::Arc { center, radius, .. } = piece else {
            panic!("{piece:?}")
        };
        assert!(at(*center, 42.0, 8.0) && near(*radius, 4.0));
    }
    // A piece that closes nothing is said, not guessed.
    let from = "<Point X=\"42\" Y=\"4\" />";
    let out = changed("02-outline/b2.dipxml", from, "<Point X=\"42\" />").unwrap();
    assert_eq!(out.board.outline.cutouts.len(), 1);
    assert!(said(&out, "of a board cutout"), "{:?}", out.notes);
}

#[test]
fn every_pad_shape_is_the_one_in_the_gerber() {
    let board = read("03-pads/b3.dipxml").board;
    let u1: Vec<&CopperItem> = (board.copper.iter())
        .filter(|item| {
            matches!(item, CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. }
                if owner.as_deref() == Some("U1"))
        })
        .collect();
    assert_eq!(u1.len(), 11);
    let plain = |i: usize| match u1[i] {
        CopperItem::Pad {
            shape,
            size_x,
            size_y,
            rotation_deg,
            hole,
            plated,
            ..
        } => (*shape, *size_x, *size_y, *rotation_deg, *hole, *plated),
        other => panic!("{other:?}"),
    };
    assert_eq!(plain(0), (PadShape::Round, 1.5, 1.5, 0.0, None, false));
    assert_eq!(plain(1), (PadShape::Oval, 2.0, 1.0, 0.0, None, false));
    assert_eq!(plain(2), (PadShape::Rectangle, 2.0, 1.0, 0.0, None, false));
    // The corner is 0.3 percent of the shorter side: 0.0036 mm in the Gerber.
    let (PadShape::RoundedRectangle { radius_ratio }, ..) = plain(3) else {
        panic!("{:?}", plain(3))
    };
    assert!((radius_ratio * 1.2 - 0.0036).abs() < 1e-9);
    assert_eq!(plain(6).3, 30.0);
    let slot = Hole::Slot {
        width: 0.8,
        length: 2.0,
        rotation_deg: 0.0,
    };
    assert_eq!(plain(8), (PadShape::Oval, 3.0, 1.8, 0.0, Some(slot), true));
    assert_eq!(plain(9).3, 30.0);
    let unplated = Some(Hole::Round { diameter: 2.2 });
    assert_eq!((plain(10).4, plain(10).5), (unplated, false));

    let drawn = |i: usize| match u1[i] {
        CopperItem::PolygonPad { shapes, at, .. } => (&shapes[0].segments, *at),
        other => panic!("{other:?}"),
    };
    // Corners (-1, -1), (1, -1), (1, 0), (0, 1), (-1, 1) about (20, 26).
    assert_eq!(drawn(4).0.len(), 5);
    let Segment::Line { from, to } = drawn(4).0[2] else {
        panic!("not a line")
    };
    assert!(at(from, 21.0, 26.0) && at(to, 20.0, 27.0));
    // The D-shape: 2 x 1.2 about (24, 26), a half circle of radius 1 on top.
    let round = drawn(5).0.iter().find_map(|s| match s {
        Segment::Arc { center, radius, .. } => Some((*center, *radius)),
        Segment::Line { .. } => None,
    });
    let (center, radius) = round.unwrap();
    assert!(at(center, 24.0, 25.6) && near(radius, 1.0));
    // The hole stays on the pad's place, (9, 22); its copper lies 0.6 and 0.2 beside it.
    let (segments, place) = drawn(7);
    assert!(at(place, 9.0, 22.0));
    let ends: Vec<f64> = (segments.iter())
        .filter_map(|s| match s {
            Segment::Arc { center, .. } => Some(center.x),
            Segment::Line { .. } => None,
        })
        .collect();
    assert!(near(ends.iter().sum::<f64>() / ends.len() as f64, 9.6));

    let free = board.copper.iter().any(|item| {
        matches!(item, CopperItem::Pad { at: p, hole: Some(Hole::Round { diameter }), owner: None, plated: false, .. }
            if at(*p, 45.0, 5.0) && near(*diameter, 3.2))
    });
    assert!(free, "the mounting hole H1");
}

#[test]
fn parts_on_the_bottom_are_mirrored_and_turned() {
    for name in ["04-bottom/b4.dipxml", "04-bottom/b4nf.dipxml"] {
        let board = read(name).board;
        let j1 = pads(&board, "J1");
        assert!(at(j1[0].1, 36.0143, 20.7643) && at(j1[1].1, 33.9857, 19.2357));
        let r1 = pads(&board, "R1");
        assert!(at(r1[0].1, 15.0, 11.0) && at(r1[1].1, 15.0, 9.0));
        assert_eq!((r1[0].2, r1[1].3), (1, Some("NET1")));
        let part = &board.components[1];
        assert_eq!((part.side, part.rotation_deg), (Side::Bottom, 270.0));
        // Its silkscreen moves to the other side with it.
        for graphic in &board.graphics {
            let Graphic::Line { layer, owner, .. } = graphic else {
                panic!("{graphic:?}")
            };
            assert_eq!((*layer, owner.as_deref()), (4, Some("R1")));
        }
    }
}

#[test]
fn tracks_change_width_and_layer_where_the_file_says() {
    let board = read("05-tracks/b5.dipxml").board;
    let track = |net: &str| -> Vec<(usize, f64)> {
        (board.copper.iter())
            .filter(|item| item.net() == Some(net))
            .filter_map(|item| match item {
                CopperItem::Track { layer, width, .. }
                | CopperItem::TrackArc { layer, width, .. } => Some((*layer, *width)),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        track("NET1"),
        [(0, 0.25), (0, 0.5), (1, 1.0), (1, 1.0), (0, 0.5)]
    );
    assert_eq!(track("BOT"), [(1, 0.8), (1, 0.2)]);
    assert_eq!(track("ARC").len(), 3);
    let arc = board.copper.iter().find_map(|item| match item {
        CopperItem::TrackArc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => Some((*center, *radius, *start_deg, *end_deg)),
        _ => None,
    });
    let (center, radius, start, end) = arc.unwrap();
    assert!(at(center, 14.0, 22.0) && near(radius, 4.0));
    assert!(near(start, 0.0) && near(end, 180.0));
    let vias = vias(&board);
    assert_eq!(vias.len(), 2);
    assert!(at(vias[0].0, 24.0, 10.0) && near(vias[0].1, 0.8) && near(vias[0].2, 0.4));
    assert!(at(vias[1].0, 28.0, 18.0) && near(vias[1].1, 1.4) && near(vias[1].2, 0.7));
}

#[test]
fn only_the_vias_in_the_drill_files_are_holes() {
    // The drill files have the through holes (42, 14), (42, 4), and (30, 26), and the one from
    // the top to the plane at (46, 14). Three marks of the file are no holes.
    let board = read("10-via-marks/b10.dipxml").board;
    let mut found: Vec<_> = (board.copper.iter())
        .filter_map(|item| match item {
            CopperItem::Via { at, layers, .. } => {
                Some((at.x.round() as i64, at.y.round() as i64, *layers))
            }
            _ => None,
        })
        .collect();
    found.sort_unstable();
    assert_eq!(
        found,
        [
            (30, 26, None),
            (42, 4, None),
            (42, 14, None),
            (46, 14, Some((0, 1)))
        ]
    );
    // Neither trace changes its layer, but one is joined to the other: a hole at 20.08, 10.
    let joined = vias(&read("14-via-joined/b14.dipxml").board);
    assert!(joined.len() == 1 && at(joined[0].0, 20.0833, 10.0));
    // Traces that only touch, on two layers, joined to nothing: no hole in the drill file.
    assert!(vias(&read("13-via-joins/b13.dipxml").board).is_empty());
}

#[test]
fn more_pad_shapes_and_sides_are_the_ones_in_the_gerber() {
    let board = read("11-parts/b11.dipxml").board;
    let on = |x: f64, y: f64| {
        (board.copper.iter())
            .find(|item| match item {
                CopperItem::Pad { at: p, .. } | CopperItem::PolygonPad { at: p, .. } => {
                    at(*p, x, y)
                }
                _ => false,
            })
            .unwrap_or_else(|| panic!("no pad at {x}, {y}"))
    };
    // A part on the top with one pad on each side.
    for (x, face) in [(8.6, 0), (11.4, 1)] {
        assert!(matches!(on(x, 20.0), CopperItem::Pad { layer, .. } if *layer == face));
    }
    // An ellipse of 3 x 2: the same corners as in the Gerber lie on it.
    let CopperItem::PolygonPad { shapes, .. } = on(10.0, 26.0) else {
        panic!("not drawn")
    };
    for s in &shapes[0].segments {
        let Segment::Line { from, .. } = s else {
            panic!("{s:?}")
        };
        let on_it = ((from.x - 10.0) / 1.5).powi(2) + (from.y - 26.0).powi(2);
        assert!((on_it - 1.0).abs() < 1e-9);
    }
    // A corner of 25 percent of the shorter side.
    let CopperItem::Pad { shape, .. } = on(14.0, 26.0) else {
        panic!("not plain")
    };
    assert_eq!(*shape, PadShape::RoundedRectangle { radius_ratio: 0.25 });
    // A D-shape of 1.2 x 2: straight up to 0.4 above the middle.
    let CopperItem::PolygonPad { shapes, .. } = on(18.9, 26.0) else {
        panic!("not drawn")
    };
    let center = shapes[0].segments.iter().find_map(|s| match s {
        Segment::Arc { center, radius, .. } => Some((*center, *radius)),
        Segment::Line { .. } => None,
    });
    let (center, radius) = center.unwrap();
    assert!(at(center, 18.9, 26.4) && near(radius, 0.6));
    // The fiducial states only its width.
    assert!(
        matches!(on(44.0, 22.0), CopperItem::Pad { shape: PadShape::Round, size_y, .. } if near(*size_y, 1.0))
    );
}

#[test]
fn a_via_mark_where_no_layer_changes_is_no_hole() {
    // The same mark on the point (20, 10), where both pieces are on the top.
    let out = changed(
        "05-tracks/b5.dipxml",
        "<Point Id=\"1\" X=\"20\" Y=\"10\"",
        "<Point Id=\"1\" ViaStyle=\"0\" X=\"20\" Y=\"10\"",
    )
    .unwrap();
    assert_eq!(vias(&out.board).len(), 2);
}

/// The area of a contour of straight pieces.
fn area(contour: &Contour) -> f64 {
    let sum: f64 = (contour.segments.iter())
        .map(|s| match s {
            Segment::Line { from, to } => from.x * to.y - to.x * from.y,
            Segment::Arc { .. } => panic!("{s:?}"),
        })
        .sum();
    (sum / 2.0).abs()
}

fn pour_area(board: &Board) -> f64 {
    let regions = board.pours[0]
        .copper
        .iter()
        .map(|i| match &board.copper[*i] {
            CopperItem::Region { contour, holes, .. } => {
                area(contour) - holes.iter().map(area).sum::<f64>()
            }
            other => panic!("{other:?}"),
        });
    regions.sum()
}

#[test]
fn a_pour_has_the_copper_that_diptrace_draws() {
    let out = read("06-pour/b6.dipxml");
    let pour = &out.board.pours[0];
    assert_eq!(pour.net.as_deref(), Some("GND"));
    assert_eq!(
        (pour.outline.segments.len(), pour.clearance),
        (4, Some(0.3))
    );
    // A track of another net cuts the pour in two.
    assert_eq!(pour.copper.len(), 2);
    // The area that the lines in DipTrace's Gerber file cover, counted in squares of 0.04 mm.
    let drawn = pour_area(&out.board);
    assert!((drawn - 918.65).abs() < 0.5, "{drawn}");
    assert!(!said(&out, "filled copper"), "{:?}", out.notes);

    // The hatched pour of the other board: 23 lines and the edge, 0.3 mm wide.
    let out = read("12-layers/b12.dipxml");
    let drawn = pour_area(&out.board);
    assert!((drawn - 112.90).abs() < 0.2, "{drawn}");
    let hatch = out.board.zone_settings.pours[&0].hatch.unwrap();
    assert_eq!(hatch, [0.3, 1.0, 0.0]);
}

#[test]
fn a_pour_without_saved_copper_says_so() {
    let out = read("06-pour/b6u.dipxml");
    assert!(out.board.pours[0].copper.is_empty());
    assert!(said(&out, "filled copper of 1 copper pour(s) is omitted"));
    // A packed text that is no fill is a note, not a crash.
    let from = "<CopperPourFillsZ>";
    let out = changed("06-pour/b6.dipxml", from, "<CopperPourFillsZ>AAAA").unwrap();
    assert!(said(&out, "not in the form we read"), "{:?}", out.notes);
    assert!(out.board.pours[0].copper.is_empty());
}

#[test]
fn drawings_and_texts_are_on_their_side() {
    let out = read("07-drawings/b7.dipxml");
    let board = &out.board;
    let areas = |layer: usize| {
        let on = |g: &&Graphic| matches!(g, Graphic::Area { layer: l, .. } if *l == layer);
        board.graphics.iter().filter(on).count()
    };
    assert_eq!((areas(3), areas(4)), (2, 1));
    assert_eq!(board.layers[3].kind, LayerKind::Silkscreen);
    let text = |words: &str| board.texts.iter().find(|t| t.content == words).unwrap();
    // Capitals and pen of BOTTOM, 14 points, as DipTrace's Gerber draws them.
    let bottom = text("BOTTOM");
    assert!(near(bottom.height, 3.5731) && bottom.mirrored && bottom.layer == 4);
    let TextFont::Stroke { width, .. } = bottom.font else {
        panic!("{:?}", bottom.font)
    };
    assert!(near(width, 0.549));
    assert!(at(bottom.at, 38.0, 26.0));
    assert_eq!(text("ROT30").rotation_deg, 30.0);
    assert_eq!(text("BROT90").rotation_deg, 90.0);
    assert!(!text("ABC 20").mirrored);

    // R1 pad 2 has an open mask of 0.25 mm and no paste.
    let index = (board.copper.iter())
        .position(|c| matches!(c, CopperItem::Pad { at: p, .. } if at(*p, 16.0, 10.0)))
        .unwrap();
    let CopperItem::Pad {
        tented,
        mask_expansion,
        ..
    } = &board.copper[index]
    else {
        panic!("not a pad")
    };
    assert_eq!(
        (*tented, *mask_expansion),
        ([Some(false), None], [Some(0.25), None])
    );
    assert_eq!(board.pad_paste.get(&index), Some(&PadPaste::Off));
    assert_eq!(board.pad_paste.len(), 1);
}

#[test]
fn the_stack_the_names_and_the_classes_are_the_files() {
    let board = read("08-stack-nets/b8.dipxml").board;
    assert!(near(board.thickness.unwrap(), 0.905));
    assert_eq!(board.layers[0].name, "Front");
    let back = board.layers[1].position.unwrap();
    assert!(near(back.depth, 0.87) && near(back.thickness, 0.035));
    assert_eq!(board.strata.len(), 5);
    assert_eq!(board.net_classes.len(), 1);
    assert_eq!(board.net_classes[0].name, "Power");
    assert!(board.net_classes[0].nets.contains("PWR"));
    let r1 = board.components.iter().find(|p| p.designator == "R1");
    assert!(near(r1.unwrap().height.unwrap(), 2.5));
}

#[test]
fn a_binary_file_says_how_to_save_it_as_xml() {
    let Err(ReadError::NotYet(why)) = DipTrace.read(b"\x07DTBOARD\x02") else {
        panic!("read")
    };
    assert!(why.contains("Save As"), "{why}");
    let yes = |head: &[u8], ext| DipTrace.detect(head, ext);
    assert_eq!(yes(&bytes("01-base/b1.dipxml"), None), Detection::Yes);
    assert_eq!(yes(b"\x07DTBOARD", Some("DIP")), Detection::MaybeByName);
    assert_eq!(
        yes(b"<Source Type=\"DipTrace-Schematic\"", None),
        Detection::No
    );
}

#[test]
fn broken_files_are_refused_or_noted_and_never_crash() {
    let name = "05-tracks/b5.dipxml";
    for (from, to) in [
        ("Units=\"mm\"", "Units=\"cubit\""),
        ("<Lay Id=\"1\"", "<Lay Id=\"7\""),
        (
            "<Point X=\"50\" Y=\"0\" Arc=\"N\" />",
            "<Point X=\"NaN\" Y=\"0\" Arc=\"N\" />",
        ),
        ("DipTrace-PCB", "DipTrace-Schematic"),
    ] {
        assert!(changed(name, from, to).is_err(), "{to}");
    }
    let out = changed(name, "ViaStyle=\"1\"", "ViaStyle=\"99999999999\"").unwrap();
    assert_eq!(vias(&out.board).len(), 1);
    let out = changed(name, "Width=\"0.8\"", "Width=\"-1e300\"").unwrap();
    assert!(said(&out, "it has no width"), "{:?}", out.notes);
    // Cut off anywhere, and with single bytes changed.
    let whole = bytes(name);
    for end in (0..whole.len()).step_by(997) {
        assert!(DipTrace.read(&whole[..end]).is_err());
    }
    for i in (0..whole.len()).step_by(101) {
        let mut broken = whole.clone();
        broken[i] = b'9';
        let _ = DipTrace.read(&broken);
    }
}

/// Text, middle, turn, whether it is mirrored, and which end is on its place.
type Printed = (&'static str, f64, f64, f64, bool, HorizontalAnchor);

/// The middles of the names' boxes in the Gerber files, from README.txt. A name that starts or
/// ends at its place has that end here, half a pen outside the box.
#[test]
fn part_names_are_where_the_gerber_has_them() {
    let turned: [Printed; 19] = [
        ("F1", 11.0, 45.988, 0.0, false, HorizontalAnchor::Center),
        ("F4", 18.012, 47.0, 90.0, false, HorizontalAnchor::Center),
        ("F7", 33.341, 47.221, 30.0, false, HorizontalAnchor::Center),
        ("F11", 47.0, 45.988, 0.0, true, HorizontalAnchor::Center),
        ("F14", 54.012, 47.0, 90.0, true, HorizontalAnchor::Center),
        ("F17", 11.0, 35.222, 0.0, false, HorizontalAnchor::Left),
        ("F41", 23.0, 32.754, 0.0, false, HorizontalAnchor::Right),
        ("F44", 35.012, 34.0, 90.0, false, HorizontalAnchor::Center),
        ("F47", 40.988, 30.0, 270.0, false, HorizontalAnchor::Center),
        ("F71", 56.0, 34.422, 0.0, false, HorizontalAnchor::Center),
        ("F74", 8.0, 17.554, 0.0, false, HorizontalAnchor::Center),
        ("F77", 16.778, 20.0, 90.0, false, HorizontalAnchor::Center),
        ("F111", 35.222, 20.0, 270.0, false, HorizontalAnchor::Center),
        ("F114", 44.0, 19.988, 0.0, false, HorizontalAnchor::Center),
        ("F117", 56.0, 22.422, 0.0, false, HorizontalAnchor::Center),
        ("F141", 10.0, 10.422, 0.0, false, HorizontalAnchor::Left),
        ("F144", 17.578, 8.0, 90.0, false, HorizontalAnchor::Center),
        ("F147", 34.446, 8.0, 90.0, false, HorizontalAnchor::Center),
        ("LF14", 44.0, 5.988, 0.0, false, HorizontalAnchor::Center),
    ];
    let upright: [Printed; 19] = [
        ("F1", 11.0, 45.988, 0.0, false, HorizontalAnchor::Center),
        ("F4", 23.0, 45.988, 0.0, false, HorizontalAnchor::Center),
        ("F7", 35.0, 45.988, 0.0, false, HorizontalAnchor::Center),
        ("F11", 47.0, 45.988, 0.0, true, HorizontalAnchor::Center),
        ("F14", 59.0, 45.988, 0.0, true, HorizontalAnchor::Center),
        ("F17", 11.0, 35.222, 0.0, false, HorizontalAnchor::Left),
        ("F41", 23.0, 32.754, 0.0, false, HorizontalAnchor::Right),
        ("F44", 35.012, 34.0, 90.0, false, HorizontalAnchor::Center),
        ("F47", 47.012, 34.0, 90.0, false, HorizontalAnchor::Center),
        ("F71", 56.0, 34.422, 0.0, false, HorizontalAnchor::Center),
        ("F74", 8.0, 17.554, 0.0, false, HorizontalAnchor::Center),
        ("F77", 16.778, 20.0, 90.0, false, HorizontalAnchor::Center),
        ("F111", 35.222, 20.0, 270.0, false, HorizontalAnchor::Center),
        ("F114", 44.0, 19.988, 0.0, false, HorizontalAnchor::Center),
        ("F117", 56.0, 22.422, 0.0, false, HorizontalAnchor::Center),
        ("F141", 10.0, 10.422, 0.0, false, HorizontalAnchor::Left),
        ("F144", 20.0, 11.222, 0.0, false, HorizontalAnchor::Center),
        ("F147", 32.0, 4.754, 0.0, false, HorizontalAnchor::Center),
        ("LF14", 44.0, 5.988, 0.0, false, HorizontalAnchor::Center),
    ];
    for (name, printed) in [
        ("15-part-names/b15r.dipxml", turned),
        ("15-part-names/b15n.dipxml", upright),
    ] {
        let board = read(name).board;
        assert_eq!(board.texts.len(), 19);
        for (words, x, y, turn, mirrored, end) in printed {
            let text = board.texts.iter().find(|t| t.content == words).unwrap();
            // DipTrace sets the capitals 0.012 mm off the middle of their box.
            let off = (text.at.x - x).hypot(text.at.y - y);
            assert!(
                off < 0.02,
                "{name} {words}: {:?} is not at {x}, {y}",
                text.at
            );
            assert_eq!(text.rotation_deg, turn, "{name} {words}");
            assert_eq!((text.mirrored, text.anchor.horizontal), (mirrored, end));
            assert_eq!(text.layer, if mirrored { 4 } else { 3 });
            assert!(near(text.height, 1.2762), "{}", text.height);
            assert!(text.component.is_some());
        }
    }
}

#[test]
fn a_silk_line_without_a_width_has_the_board_s() {
    let from = "Layer=\"Top Silk\" LineWidth=\"0.15\"";
    let out = changed("01-base/b1.dipxml", from, "Layer=\"Top Silk\"").unwrap();
    let pens: Vec<f64> = (out.board.graphics.iter())
        .filter_map(|g| match g {
            Graphic::Line { width, .. } => Some(*width),
            _ => None,
        })
        .collect();
    assert_eq!(pens, [0.127, 0.127]);
}
