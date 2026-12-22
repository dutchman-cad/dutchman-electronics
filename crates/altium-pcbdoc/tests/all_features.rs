//! The all-features board (`all-features`): dense-board with everything else the reader handles
//! added to it, to see where the reader stands on one board. When the reader learns something
//! new, add it to this board and a check here (see tests/boards/README.txt). Numbers from
//! README.txt, to 0.001 mm as AGENTS.md asks.

use altium_pcbdoc::Altium;
use board_model::{
    Contour, CopperItem, Graphic, Hole, HorizontalAnchor, InputFormat, LayerKind, ModelSource,
    PadShape, Point, ReadOutcome, Segment, Severity, Side, StrokeFont, TextFont, VerticalAnchor,
};

const TOLERANCE: f64 = 0.001;

fn read() -> Result<ReadOutcome, Box<dyn std::error::Error>> {
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/all-features.PcbDoc");
    Ok(Altium.read(&std::fs::read(path)?)?)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}

/// Every corner and arc end of a contour.
fn points(c: &Contour) -> Vec<Point> {
    c.segments
        .iter()
        .flat_map(|s| match *s {
            Segment::Line { from, to } => [from, to],
            Segment::Arc { center, radius, .. } => [
                Point {
                    x: center.x - radius,
                    y: center.y - radius,
                },
                Point {
                    x: center.x + radius,
                    y: center.y + radius,
                },
            ],
        })
        .collect()
}

/// (smallest x, smallest y, largest x, largest y) of a contour.
fn bounds(c: &Contour) -> (f64, f64, f64, f64) {
    points(c).iter().fold(
        (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ),
        |(a, b, c, d), p| (a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y)),
    )
}

fn layer_index(out: &ReadOutcome, name: &str) -> Result<usize, String> {
    out.board
        .layers
        .iter()
        .position(|l| l.name == name)
        .ok_or_else(|| format!("no layer {name}"))
}

/// Everything not read yet is named in a note; this is the list of what this board still loses.
/// A note that is not Info and not on this list is a regression; an item that drops off the list
/// is progress (remove it here and say so in the README).
#[test]
fn only_the_known_gaps_are_warned_about() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let known = [
        "1 track(s) on Mechanical 1 (not a copper or overlay layer) not read yet",
        "1 arc(s) on Mechanical 1 (not a copper or overlay layer) not read yet",
        "1 arc(s) on Mechanical 4 (not a copper or overlay layer) not read yet",
        "1 region(s) of KIND 0 on Mechanical 13 not read yet",
        "1 text(s) on Mechanical 2 (not a copper or overlay layer) not read yet",
        "2 copper item(s) on inner layers are left out",
    ];
    let unexpected: Vec<&str> = out
        .notes
        .iter()
        .filter(|n| n.severity != Severity::Info)
        .map(|n| n.message.as_str())
        .filter(|m| !known.iter().any(|k| m.starts_with(k)))
        .collect();
    assert!(unexpected.is_empty(), "{unexpected:?}");
    Ok(())
}

#[test]
fn four_copper_layers_two_of_them_planes_and_enig_on_both_faces(
) -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let planes: Vec<&str> = out
        .board
        .layers
        .iter()
        .filter(|l| l.kind == LayerKind::Plane)
        .map(|l| l.name.as_str())
        .collect();
    assert_eq!(planes, ["Layer 1", "Layer 2"]);
    let copper = out
        .board
        .layers
        .iter()
        .filter(|l| l.kind == LayerKind::Copper && l.position.is_some())
        .count();
    assert_eq!(copper, 2, "Top Layer and Bottom Layer");
    let t = out.board.thickness.ok_or("no thickness")?;
    assert!(near(t, 1.8122), "{t}");
    for plane in planes {
        let i = layer_index(&out, plane)?;
        let regions = out
            .board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Region { layer, .. } if *layer == i))
            .count();
        assert!(regions >= 1, "{plane} has no copper");
    }
    let finish = |f: &Option<board_model::SurfaceFinish>| f.as_ref().map(|f| f.process.clone());
    assert_eq!(
        finish(&out.board.appearance.top_finish).as_deref(),
        Some("ENIG")
    );
    assert_eq!(
        finish(&out.board.appearance.bottom_finish).as_deref(),
        Some("ENIG")
    );
    Ok(())
}

#[test]
fn the_solder_mask_is_blue_on_both_faces() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    for mask in [
        out.board.appearance.top_solder_mask,
        out.board.appearance.bottom_solder_mask,
    ] {
        let c = mask.ok_or("no mask color")?;
        assert_eq!((c.r, c.g, c.b), (17, 85, 204));
    }
    Ok(())
}

#[test]
fn the_solder_mask_opens_0_1_mm_round_each_pad() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let e = out.board.solder_mask_expansion.ok_or("no mask expansion")?;
    assert!(near(e, 0.1), "{e}");
    Ok(())
}

#[test]
fn the_board_has_one_round_cutout() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let [cutout] = out.board.outline.cutouts.as_slice() else {
        return Err(format!("{:?}", out.board.outline.cutouts).into());
    };
    let (x1, y1, x2, y2) = bounds(cutout);
    assert!(
        near(x1, 45.0) && near(y1, 4.0) && near(x2, 48.0) && near(y2, 7.0),
        "{:?}",
        (x1, y1, x2, y2)
    );
    Ok(())
}

/// Both planes keep away from the board cutout by their pull-back (#123): each holds a round
/// hole about the cutout's center (46.5, 5.5), of the cutout's radius 1.5 plus the pull-back
/// 0.508.
#[test]
fn the_planes_keep_their_pull_back_from_the_cutout() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    for plane in ["Layer 1", "Layer 2"] {
        let i = layer_index(&out, plane)?;
        let found = out.board.copper.iter().any(|c| match c {
            CopperItem::Region { layer, holes, .. } if *layer == i => holes.iter().any(|h| {
                h.segments.iter().all(|s| match *s {
                    Segment::Arc { center, radius, .. } => {
                        near(center.x, 46.5) && near(center.y, 5.5) && near(radius, 2.008)
                    }
                    Segment::Line { .. } => false,
                })
            }),
            _ => false,
        });
        assert!(found, "{plane} has no hole around the cutout");
    }
    Ok(())
}

#[test]
fn pads_come_in_every_shape() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let pad = |x: f64, y: f64| {
        out.board.copper.iter().find_map(|c| match c {
            CopperItem::Pad {
                at,
                shape,
                size_x,
                size_y,
                ..
            } if near(at.x, x) && near(at.y, y) => Some((*shape, *size_x, *size_y)),
            _ => None,
        })
    };
    // U2: eight rounded rectangles, corner 25% (radius ratio 0.125).
    for (x, y) in [(10.8, 8.905), (10.8, 5.095), (16.2, 5.095), (16.2, 8.905)] {
        let (shape, w, h) = pad(x, y).ok_or(format!("no pad at ({x}, {y})"))?;
        assert_eq!(
            shape,
            PadShape::RoundedRectangle {
                radius_ratio: 0.125
            }
        );
        assert!(near(w, 1.5) && near(h, 0.6));
    }
    // J2: pad 1 a rounded rectangle (30%), pads 2 to 4 ovals 2.2 x 1.7.
    let (shape, ..) = pad(46.5, 18.81).ok_or("no J2.1")?;
    assert_eq!(shape, PadShape::RoundedRectangle { radius_ratio: 0.15 });
    for y in [16.27, 13.73, 11.19] {
        let (shape, w, h) = pad(46.5, y).ok_or(format!("no J2 pad at y {y}"))?;
        assert_eq!(shape, PadShape::Oval);
        assert!(near(w, 2.2) && near(h, 1.7));
    }
    // J1: pad 1 square, pads 2 to 4 octagons (polygon pads with a plated hole).
    let (shape, ..) = pad(3.5, 18.81).ok_or("no J1.1")?;
    assert_eq!(shape, PadShape::Rectangle);
    let octagons = out
        .board
        .copper
        .iter()
        .filter(
            |c| matches!(c, CopperItem::PolygonPad { at, hole: Some(_), .. } if near(at.x, 3.5)),
        )
        .count();
    assert_eq!(octagons, 3);
    Ok(())
}

#[test]
fn free_copper_fills_a_region_and_an_arc() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let top = layer_index(&out, "Top Layer")?;
    let regions: Vec<(f64, f64, f64, f64)> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region { layer, contour, .. } if *layer == top => Some(bounds(contour)),
            _ => None,
        })
        .collect();
    let has = |want: (f64, f64, f64, f64)| {
        regions.iter().any(|b| {
            near(b.0, want.0) && near(b.1, want.1) && near(b.2, want.2) && near(b.3, want.3)
        })
    };
    // The fill, the triangle, and the fill turned 30 degrees about its center (40, 2.4): its
    // corners (+-0.8, +-0.7) turned reach x +-1.0428 and y +-1.0062.
    assert!(has((35.8, 1.6, 37.4, 3.2)), "fill: {regions:?}");
    assert!(has((41.8, 1.4, 44.2, 3.6)), "triangle: {regions:?}");
    assert!(
        has((38.9572, 1.3938, 41.0428, 3.4062)),
        "turned fill: {regions:?}"
    );
    let arc = out.board.copper.iter().any(|c| {
        matches!(c, CopperItem::TrackArc { layer, center, radius, width, .. }
            if *layer == top && near(center.x, 25.0) && near(center.y, 3.6)
                && near(*radius, 1.0) && near(*width, 0.2))
    });
    assert!(arc, "no arc at (25, 3.6)");
    Ok(())
}

#[test]
fn texts_use_the_embedded_font_and_a_special_string() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let dejavu = out
        .board
        .texts
        .iter()
        .find(|t| t.content == "DejaVu")
        .ok_or("no DejaVu text")?;
    assert!(
        matches!(&dejavu.font, TextFont::TrueType { name, .. } if name == "DejaVu Sans Mono"),
        "{:?}",
        dejavu.font
    );
    assert!(out.font(&dejavu.font).is_some(), "the font is not embedded");
    assert_eq!(out.fonts.len(), 1, "only DejaVu Sans Mono is embedded");
    assert!(near(dejavu.at.x, 31.6) && near(dejavu.at.y, 1.3) && near(dejavu.height, 1.2));
    // ".Comment" on U1 is kept as the board stores it; the command resolves it to U1's comment
    // ("MCU") after reading.
    let mcu = out
        .board
        .texts
        .iter()
        .find(|t| t.content == ".Comment")
        .ok_or("no .Comment text")?;
    assert!(near(mcu.at.x, 25.4) && near(mcu.at.y, 12.7));
    Ok(())
}

#[test]
fn the_parts_of_dense_board_are_all_there() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    assert_eq!(out.board.components.len(), 34);
    // R3 and R4 each hold their own embedded copy of box-1608.step (see dense-board), and J1
    // holds header-1x4.step.
    let mut names: Vec<&str> = out.models.iter().map(|m| m.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["box-1608.step", "box-1608.step", "header-1x4.step"]);
    Ok(())
}

/// J1 is the through-hole header of `one-step-header`: its body is the same embedded STEP model
/// (housing and four pins reaching 3 mm below the top face), on J1's center, not turned or raised.
#[test]
fn j1_is_the_through_hole_header_step_model() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let j1 = out
        .board
        .components
        .iter()
        .find(|p| p.designator == "J1")
        .ok_or("no J1")?;
    let model = j1.models.first().ok_or("J1 has no model")?;
    assert_eq!(model.name, "header-1x4.step");
    let board_model::ModelSource::Embedded { id } = &model.source else {
        return Err(format!("{:?}", model.source).into());
    };
    assert_eq!(model.offset, [0.0; 3]);
    assert_eq!(model.rotation_deg, [0.0; 3]);
    let step =
        |o: &ReadOutcome, id: &str| o.models.iter().find(|m| m.id == id).map(|m| m.step.clone());
    let header_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/one-step-header.PcbDoc");
    let header = Altium.read(&std::fs::read(header_path)?)?;
    let original = header.models.first().map(|m| m.step.clone());
    assert!(original.is_some());
    assert_eq!(step(&out, id), original, "not the file of one-step-header");
    Ok(())
}

/// all-features.PrjPcb (beside the board): one board, PCBNumber DN-0001 and BoardRevision A.
/// With them, `.PCBNumber` on Top Overlay shows DN-0001 and `Rev .BoardRevision`, mirrored on
/// Bottom Overlay, shows Rev A, as Altium shows them (README.txt).
#[test]
fn the_project_fills_in_its_parameters() -> Result<(), Box<dyn std::error::Error>> {
    use altium_pcbdoc::{project, special_strings::resolve_texts};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let p = project::read(&std::fs::read(dir.join("all-features.PrjPcb"))?)?;
    assert_eq!(p.boards, ["all-features.PcbDoc"]);
    assert_eq!(
        p.parameters,
        [
            ("BoardRevision".to_string(), "A".to_string()),
            ("PCBNumber".to_string(), "DN-0001".to_string())
        ]
    );
    let mut out = read()?;
    let stored = |out: &ReadOutcome, s: &str| out.board.texts.iter().any(|t| t.content == s);
    assert!(stored(&out, ".PCBNumber") && stored(&out, "Rev .BoardRevision"));
    resolve_texts(&mut out.board, &p.parameters);
    let number = out
        .board
        .texts
        .iter()
        .find(|t| t.content == "DN-0001")
        .ok_or("no DN-0001")?;
    assert!(near(number.at.x, 6.2) && near(number.at.y, 27.6) && near(number.height, 0.7));
    assert!(!number.mirrored);
    let rev = out
        .board
        .texts
        .iter()
        .find(|t| t.content == "Rev A")
        .ok_or("no Rev A")?;
    assert!(near(rev.at.x, 44.0) && near(rev.at.y, 3.75) && near(rev.height, 0.6));
    assert!(rev.mirrored);
    Ok(())
}

/// Step 11 (README.txt): four vias at y 7, each with its own solder mask set by hand: tented on
/// top, on the bottom, on both sides, and open with a manual expansion of 0.2. Every other via
/// keeps the board's rule (open, no expansion of its own).
#[test]
fn four_vias_have_their_own_solder_mask() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    // (x, tented top, tented bottom, manual expansion)
    let want = [
        (27.6, true, false, 0.1),
        (29.0, false, true, 0.1),
        (30.4, true, true, 0.1),
        (31.8, false, false, 0.2),
    ];
    let mut own = 0;
    for c in &out.board.copper {
        let CopperItem::Via {
            protection: _,
            net: None,
            at,
            diameter,
            drill,
            tented,
            mask_expansion,
            layers,
        } = c
        else {
            continue;
        };
        assert!(near(*diameter, 0.6) && near(*drill, 0.3), "{c:?}");
        assert_eq!(*layers, None, "{c:?}");
        match want.iter().find(|w| near(at.x, w.0) && near(at.y, 7.0)) {
            Some(&(_, top, bottom, expansion)) => {
                own += 1;
                assert_eq!(*tented, [Some(top), Some(bottom)], "{c:?}");
                assert!(
                    mask_expansion
                        .iter()
                        .all(|m| m.is_some_and(|e| near(e, expansion))),
                    "{c:?}"
                );
            }
            None => {
                assert_eq!(*tented, [Some(false), Some(false)], "{c:?}");
                assert_eq!(*mask_expansion, [None, None], "{c:?}");
            }
        }
    }
    assert_eq!(own, want.len());
    Ok(())
}

/// Step 11: "Sans" and "Serif" on Top Overlay in Altium's Sans Serif and Serif stroke fonts; every
/// other stroke text is in the Default font.
#[test]
fn texts_come_in_all_three_stroke_fonts() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    for t in &out.board.texts {
        let TextFont::Stroke { font, width } = &t.font else {
            continue;
        };
        let want = match t.content.as_str() {
            "Sans" => {
                assert!(near(t.at.x, 25.0) && near(t.at.y, 27.0), "{t:?}");
                StrokeFont::SansSerif
            }
            "Serif" => {
                assert!(near(t.at.x, 28.0) && near(t.at.y, 27.0), "{t:?}");
                StrokeFont::Serif
            }
            _ => StrokeFont::Default,
        };
        assert_eq!(*font, want, "{t:?}");
        if want != StrokeFont::Default {
            assert!(near(t.height, 0.7) && near(*width, 0.1), "{t:?}");
        }
    }
    let named = |s: &str| out.board.texts.iter().filter(|t| t.content == s).count();
    assert_eq!((named("Sans"), named("Serif")), (1, 1));
    Ok(())
}

/// Step 12 (README.txt): four free pads with their own solder mask, set by hand. M1 and M2 are
/// SMD pads (Top Layer, 1.2 x 0.8): Manual 0.2, and Manual (0.1 kept) with Tented ticked. M3 and
/// M4 are plated through-hole pads (round 1.6, hole 0.8): top and bottom unlinked, 0.2 / 0.05,
/// and Manual 0.1 from the hole's edge, which is (0.8 + 0.2 - 1.6) / 2 = -0.3 from the pad's
/// edge. Every other pad keeps the board's rule.
#[test]
fn four_pads_have_their_own_solder_mask() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    type Want = (f64, f64, [Option<bool>; 2], [Option<f64>; 2]);
    let want: [Want; 4] = [
        (35.6, 28.15, [None, None], [Some(0.2), Some(0.2)]),
        (37.6, 28.15, [Some(true), None], [Some(0.1), Some(0.1)]),
        (43.3, 8.5, [None, None], [Some(0.2), Some(0.05)]),
        (45.4, 8.5, [None, None], [Some(-0.3), Some(-0.3)]),
    ];
    let same = |a: &[Option<f64>; 2], b: &[Option<f64>; 2]| {
        a.iter().zip(b).all(|(a, b)| match (a, b) {
            (Some(a), Some(b)) => near(*a, *b),
            (None, None) => true,
            _ => false,
        })
    };
    let mut own = 0;
    for c in &out.board.copper {
        let (at, tented, expansion) = match c {
            CopperItem::Pad {
                at,
                tented,
                mask_expansion,
                ..
            }
            | CopperItem::PolygonPad {
                at,
                tented,
                mask_expansion,
                ..
            } => (at, tented, mask_expansion),
            _ => continue,
        };
        match want.iter().find(|w| near(at.x, w.0) && near(at.y, w.1)) {
            Some((_, _, t, e)) => {
                own += 1;
                assert_eq!(tented, t, "{c:?}");
                assert!(same(expansion, e), "{c:?}");
            }
            None => {
                assert_eq!(*tented, [None, None], "{c:?}");
                assert_eq!(*expansion, [None, None], "{c:?}");
            }
        }
    }
    assert_eq!(own, want.len());
    let size = |x: f64, y: f64| {
        out.board.copper.iter().find_map(|c| match c {
            CopperItem::Pad {
                at,
                size_x,
                size_y,
                hole: drill,
                plated,
                owner: None,
                ..
            } if near(at.x, x) && near(at.y, y) => Some((
                *size_x,
                *size_y,
                drill.and_then(|h| h.round_diameter()),
                *plated,
            )),
            _ => None,
        })
    };
    for (x, y, ..) in &want[..2] {
        let (w, h, drill, _) = size(*x, *y).ok_or(format!("no free pad at ({x}, {y})"))?;
        assert!(near(w, 1.2) && near(h, 0.8) && drill.is_none());
    }
    for (x, y, ..) in &want[2..] {
        let (w, h, drill, plated) = size(*x, *y).ok_or(format!("no free pad at ({x}, {y})"))?;
        assert!(near(w, 1.6) && near(h, 1.6) && plated);
        assert!(drill.is_some_and(|d| near(d, 0.8)));
    }
    Ok(())
}

/// Step 12: quoted special strings. The file keeps them as typed; with the project's parameters
/// (PCBNumber DN-0001, BoardRevision A) they show what Altium shows, and `'.Designator'` on a
/// text of R7 shows R7.
#[test]
fn quoted_special_strings_show_what_altium_shows() -> Result<(), Box<dyn std::error::Error>> {
    use altium_pcbdoc::{project, special_strings::resolve_texts};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let p = project::read(&std::fs::read(dir.join("all-features.PrjPcb"))?)?;
    let mut out = read()?;
    // (stored, shown, x, y, owner)
    let want = [
        ("Rev. '.BoardRevision'", "Rev. A", 33.7, 18.5, None),
        (
            "'.PCBNumber' / '.BoardRevision'",
            "DN-0001 / A",
            5.4,
            11.7,
            None,
        ),
        ("'.Designator'", "R7", 41.3, 14.5, Some("R7")),
    ];
    let find = |out: &ReadOutcome, s: &str, x: f64, y: f64| {
        out.board
            .texts
            .iter()
            .find(|t| t.content == s && near(t.at.x, x) && near(t.at.y, y))
            .cloned()
    };
    for (stored, _, x, y, owner) in want {
        let t = find(&out, stored, x, y).ok_or(format!("no {stored:?}"))?;
        assert!(
            near(t.height, 0.6) && t.rotation_deg == 0.0 && !t.mirrored,
            "{t:?}"
        );
        assert!(
            matches!(t.font, TextFont::Stroke { font: StrokeFont::Default, width } if near(width, 0.1)),
            "{t:?}"
        );
        let designator = t
            .component
            .and_then(|i| out.board.components.get(i))
            .map(|c| c.designator.as_str());
        assert_eq!(designator, owner, "{t:?}");
    }
    resolve_texts(&mut out.board, &p.parameters);
    for (stored, shown, x, y, _) in want {
        assert!(
            find(&out, shown, x, y).is_some(),
            "{stored:?} does not show {shown:?}"
        );
    }
    Ok(())
}

/// Step 12: an empty text on Top Overlay at (9, 10.6). It shows nothing, so it is left out.
#[test]
fn the_empty_text_is_left_out() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    assert!(out.board.texts.iter().all(|t| !t.content.is_empty()));
    assert!(!out
        .board
        .texts
        .iter()
        .any(|t| near(t.at.x, 9.0) && near(t.at.y, 10.6)));
    Ok(())
}

/// The box of a contour: (smallest x, smallest y, largest x, largest y), as `want` is given.
fn has_bounds(c: &Contour, want: (f64, f64, f64, f64)) -> bool {
    let b = bounds(c);
    near(b.0, want.0) && near(b.1, want.1) && near(b.2, want.2) && near(b.3, want.3)
}

/// Whether two boxes of six (x, y, z lows, then highs) agree.
fn same_box(got: [f64; 6], want: [f64; 6]) -> bool {
    got.iter().zip(want).all(|(g, w)| near(*g, w))
}

/// The corners of a contour of straight lines, in order.
fn corners(c: &Contour) -> Vec<(f64, f64)> {
    c.segments
        .iter()
        .filter_map(|s| match *s {
            Segment::Line { from, .. } => Some((from.x, from.y)),
            Segment::Arc { .. } => None,
        })
        .collect()
}

/// Whether `got` holds exactly the corners `want`, in any order.
fn same_corners(got: &[(f64, f64)], want: &[(f64, f64)]) -> bool {
    got.len() == want.len()
        && want
            .iter()
            .all(|w| got.iter().any(|g| near(g.0, w.0) && near(g.1, w.1)))
}

/// Step 13 (README.txt): two bodies of D1 (the LED at (33, 25.5), top side, not turned). A
/// cylinder of radius 0.4 and height 2, turned 90 degrees about X, its base disc's center at
/// (31.2, 28.2) and 0.4 up (its DZ), so it lies on the board along -y: Altium's box x 30.8 to
/// 31.6, y 26.2 to 28.2, z 0 to 0.8. A sphere of radius 0.4 at (31.2, 25.7) whose center is 0.4
/// up: x 30.8 to 31.6, y 25.3 to 26.1, z 0 to 0.8.
#[test]
fn d1_has_a_tilted_cylinder_and_a_sphere() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let d1 = out
        .board
        .components
        .iter()
        .find(|p| p.designator == "D1")
        .ok_or("no D1")?;
    assert!(d1.side == Side::Top && d1.rotation_deg == 0.0, "{d1:?}");
    let cylinder = d1
        .models
        .iter()
        .find(|m| m.rotation_deg != [0.0; 3])
        .ok_or("no tilted body on D1")?;
    let ModelSource::Extruded {
        outline,
        standoff,
        height,
    } = &cylinder.source
    else {
        return Err(format!("{:?}", cylinder.source).into());
    };
    let [Segment::Arc { center, radius, .. }] = outline.segments.as_slice() else {
        return Err(format!("not a circle: {outline:?}").into());
    };
    assert_eq!(cylinder.rotation_deg, [90.0, 0.0, 0.0]);
    assert!(near(center.x, 0.0) && near(center.y, 0.0) && near(*standoff, 0.0));
    // Turned 90 about X, the circle's axis points along -y: the base disc stands at the offset,
    // the far end `height` towards -y.
    let [dx, dy, dz] = cylinder.offset;
    let (x, y) = (d1.at.x + dx, d1.at.y + dy);
    let got = [
        x - radius,
        y - height,
        dz - radius,
        x + radius,
        y,
        dz + radius,
    ];
    let want = [30.8, 26.2, 0.0, 31.6, 28.2, 0.8];
    assert!(same_box(got, want), "cylinder {got:?}, want {want:?}");
    let (center, z, radius) = d1
        .models
        .iter()
        .find_map(|m| match m.source {
            ModelSource::Sphere { center, z, radius } => Some((center, z, radius)),
            _ => None,
        })
        .ok_or("no sphere on D1")?;
    let (x, y) = (d1.at.x + center.x, d1.at.y + center.y);
    let got = [
        x - radius,
        y - radius,
        z - radius,
        x + radius,
        y + radius,
        z + radius,
    ];
    let want = [30.8, 25.3, 0.0, 31.6, 26.1, 0.8];
    assert!(same_box(got, want), "sphere {got:?}, want {want:?}");
    Ok(())
}

/// Step 13: a solid region on Top Overlay, (11.4, 28.3), (13.4, 28.3), (13, 29.1), (11.8, 29.1),
/// and a fill (15.4, 28.5) to (16.6, 28.9) turned 30 degrees about its center, whose box Altium
/// gives as x 15.380 to 16.620, y 28.227 to 29.173. Both are drawn as silkscreen areas.
#[test]
fn the_overlay_holds_a_region_and_a_turned_fill() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let overlay = layer_index(&out, "Top Overlay")?;
    let areas: Vec<&Contour> = out
        .board
        .graphics
        .iter()
        .filter_map(|g| match g {
            Graphic::Area { layer, contour, .. } if *layer == overlay => Some(contour),
            _ => None,
        })
        .collect();
    let region = [(11.4, 28.3), (13.4, 28.3), (13.0, 29.1), (11.8, 29.1)];
    assert!(
        areas.iter().any(|c| same_corners(&corners(c), &region)),
        "no overlay region: {areas:?}"
    );
    let turned: Vec<_> = areas
        .iter()
        .filter(|c| has_bounds(c, (15.380, 28.227, 16.620, 29.173)))
        .collect();
    let [fill] = turned.as_slice() else {
        return Err(format!("no turned fill: {areas:?}").into());
    };
    assert_eq!(corners(fill).len(), 4, "{fill:?}");
    Ok(())
}

/// Step 13: pad TMB at (12, 21), plated hole 0.6, a Top-Middle-Bottom stack: top round 1.4,
/// middle round 1.0, bottom a rectangle 2.0 x 1.2. The middle is its copper on both inner layers,
/// so no note says that it is lost.
#[test]
fn the_top_middle_bottom_pad_has_its_middle_and_bottom_shapes(
) -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let tmb = out
        .board
        .copper
        .iter()
        .find_map(|c| match c {
            CopperItem::Pad {
                at,
                shape,
                size_x,
                size_y,
                bottom,
                hole,
                plated,
                inner,
                ..
            } if near(at.x, 12.0) && near(at.y, 21.0) => {
                Some((*shape, *size_x, *size_y, *bottom, *hole, *plated, inner))
            }
            _ => None,
        })
        .ok_or("no pad TMB")?;
    let (shape, w, h, bottom, hole, plated, inner) = tmb;
    assert!(
        shape == PadShape::Round && near(w, 1.4) && near(h, 1.4),
        "{tmb:?}"
    );
    let (bottom_shape, bw, bh) = bottom.ok_or("TMB has no bottom of its own")?;
    assert!(
        bottom_shape == PadShape::Rectangle && near(bw, 2.0) && near(bh, 1.2),
        "{tmb:?}"
    );
    assert!(
        plated
            && hole
                .and_then(|h| h.round_diameter())
                .is_some_and(|d| near(d, 0.6)),
        "{tmb:?}"
    );
    let on: Vec<usize> = inner.iter().map(|(layer, _)| *layer).collect();
    assert_eq!(
        on,
        [layer_index(&out, "Layer 1")?, layer_index(&out, "Layer 2")?]
    );
    for (_, contours) in inner {
        let [middle] = contours.as_slice() else {
            return Err(format!("not one contour: {contours:?}").into());
        };
        // A circle 1.0 across, centered on the pad.
        assert!(!middle.segments.is_empty());
        for segment in &middle.segments {
            assert!(
                matches!(segment, Segment::Arc { center, radius, .. }
                    if near(center.x, 12.0) && near(center.y, 21.0) && near(*radius, 0.5)),
                "{segment:?}"
            );
        }
    }
    assert!(
        !out.notes.iter().any(|n| n.message.contains("middle size")),
        "{:?}",
        out.notes
    );
    // It is the only pad on the board with a middle of its own.
    let own = out
        .board
        .copper
        .iter()
        .filter(|c| {
            matches!(c, CopperItem::Pad { inner, .. } | CopperItem::PolygonPad { inner, .. }
                if !inner.is_empty())
        })
        .count();
    assert_eq!(own, 1);
    Ok(())
}

/// Step 13: a mask opening drawn by hand on Top Solder, (45, 1.3) to (47, 2.3), over the Top
/// Layer GND pour.
#[test]
fn a_hand_drawn_opening_in_the_top_solder_mask() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let rectangle = [(45.0, 1.3), (47.0, 1.3), (47.0, 2.3), (45.0, 2.3)];
    let found: Vec<_> = out
        .board
        .mask_openings
        .iter()
        .filter(|m| same_corners(&corners(&m.contour), &rectangle))
        .collect();
    let [opening] = found.as_slice() else {
        return Err(format!("{:?}", out.board.mask_openings).into());
    };
    assert_eq!(opening.side, Side::Top);
    assert!(opening.holes.is_empty(), "{opening:?}");
    Ok(())
}

/// Step 13: pad CUS (35.4, 4.4), a custom pad made from the L (35, 4), (36.6, 4), (36.6, 4.8),
/// (35.8, 4.8), (35.8, 5.6), (35, 5.6); pad CHF (28.1, 5.2), a 1.6 x 1.0 rectangle with its two
/// upper corners chamfered 0.25. Both are Top Layer pads with no hole whose copper is that
/// outline, with no mask setting of their own: the board's 0.1 opens the mask around the
/// outline itself.
#[test]
fn custom_and_chamfered_pads_keep_their_outline() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let top = layer_index(&out, "Top Layer")?;
    let outline = |x: f64, y: f64| -> Result<Vec<(f64, f64)>, String> {
        let found: Vec<_> = out
            .board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::PolygonPad { at, .. } if near(at.x, x) && near(at.y, y)))
            .collect();
        let [CopperItem::PolygonPad {
            layer,
            shapes,
            bottom,
            hole,
            tented,
            mask_expansion,
            ..
        }] = found.as_slice()
        else {
            return Err(format!("no one pad at ({x}, {y}): {found:?}"));
        };
        assert_eq!(*layer, top, "{found:?}");
        assert!(bottom.is_none() && hole.is_none(), "{found:?}");
        assert_eq!(*tented, [None, None], "{found:?}");
        assert_eq!(*mask_expansion, [None, None], "{found:?}");
        let [shape] = shapes.as_slice() else {
            return Err(format!("not one outline: {shapes:?}"));
        };
        Ok(corners(shape))
    };
    let l = [
        (35.0, 4.0),
        (36.6, 4.0),
        (36.6, 4.8),
        (35.8, 4.8),
        (35.8, 5.6),
        (35.0, 5.6),
    ];
    let cus = outline(35.4, 4.4)?;
    assert!(same_corners(&cus, &l), "CUS: {cus:?}");
    let chamfered = [
        (27.3, 4.7),
        (28.9, 4.7),
        (28.9, 5.45),
        (28.65, 5.7),
        (27.55, 5.7),
        (27.3, 5.45),
    ];
    let chf = outline(28.1, 5.2)?;
    assert!(same_corners(&chf, &chamfered), "CHF: {chf:?}");
    let e = out.board.solder_mask_expansion.ok_or("no mask expansion")?;
    assert!(near(e, 0.1), "{e}");
    Ok(())
}

/// Step 13: net TD13's two teardrops, each a Top Layer region: below pad TDP x 2.246 to 2.754,
/// y 25.949 to 26.203, and above the via x 2.290 to 2.710, y 24.014 to 24.252.
#[test]
fn the_teardrops_of_td13_are_copper() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let top = layer_index(&out, "Top Layer")?;
    for want in [
        (2.246, 25.949, 2.754, 26.203),
        (2.290, 24.014, 2.710, 24.252),
    ] {
        let n = out
            .board
            .copper
            .iter()
            .filter(|c| {
                matches!(c, CopperItem::Region { layer, contour, holes,
 .. }
                    if *layer == top && holes.is_empty() && has_bounds(contour, want))
            })
            .count();
        assert_eq!(n, 1, "teardrop {want:?}");
    }
    Ok(())
}

/// One flash of a negative plane Gerber: a hole in the plane's copper at `at`.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Flash {
    /// A round clearance of this diameter.
    Round(f64),
    /// A thermal (aperture macro primitive 7): a ring cleared from `inner` out to `outer`
    /// (diameters) with four spokes `gap` wide, turned `rotation` degrees.
    Thermal {
        outer: f64,
        inner: f64,
        gap: f64,
        rotation: f64,
    },
}

/// The flashes of one of Altium's plane Gerbers in tests/gerber (format 4.4 in mm, as their
/// headers say): round apertures `%ADDnnC,d*%` and thermals `%ADDnnTHDnn*%` whose macro is
/// `7,0,0,outer,inner,gap,rotation*`; a flash is `D03` at the current point, which `X` and `Y`
/// set and keep. Tracks (`D01`, `D02`) and regions (`G36`) are not flashes.
fn gerber_flashes(name: &str) -> Result<Vec<(Point, Flash)>, Box<dyn std::error::Error>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/gerber")
        .join(name);
    let text = std::fs::read_to_string(path)?;
    assert!(text.contains("%FSLAX44Y44*%") && text.contains("%MOMM*%"));
    let number = |s: &str| s.parse::<f64>();
    let mut macros: std::collections::HashMap<String, Flash> = Default::default();
    let mut apertures: std::collections::HashMap<String, Flash> = Default::default();
    let mut pending_macro: Option<String> = None;
    let (mut x, mut y) = (0.0, 0.0);
    let mut current: Option<Flash> = None;
    let mut flashes = Vec::new();
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix("%AM").and_then(|l| l.strip_suffix('*')) {
            pending_macro = Some(name.to_string());
            continue;
        }
        if let Some(name) = pending_macro.take() {
            let f: Vec<&str> = line.trim_end_matches('*').split(',').collect();
            let [kind, _, _, outer, inner, gap, rotation] = f.as_slice() else {
                return Err(format!("macro {name}: {line}").into());
            };
            assert_eq!(*kind, "7", "{line}");
            macros.insert(
                name,
                Flash::Thermal {
                    outer: number(outer)?,
                    inner: number(inner)?,
                    gap: number(gap)?,
                    rotation: number(rotation)?,
                },
            );
            continue;
        }
        if let Some(def) = line.strip_prefix("%ADD").and_then(|l| l.strip_suffix("*%")) {
            let code: String = def.chars().take_while(char::is_ascii_digit).collect();
            let rest = def.get(code.len()..).unwrap_or_default();
            let flash = match rest.strip_prefix("C,") {
                Some(d) => Flash::Round(number(d)?),
                None => *macros.get(rest).ok_or(format!("no macro {rest}"))?,
            };
            apertures.insert(code, flash);
            continue;
        }
        if line.starts_with('%') || line.starts_with("G04") {
            continue;
        }
        if let Some(code) = line.strip_prefix('D').and_then(|l| l.strip_suffix('*')) {
            if let Ok(n) = code.parse::<u32>() {
                if n >= 10 {
                    current = apertures.get(code).copied();
                    continue;
                }
            }
        }
        // X and Y up to the D code.
        let mut rest = line;
        for (axis, value) in [('X', &mut x), ('Y', &mut y)] {
            if let Some(after) = rest.strip_prefix(axis) {
                let digits: String = after
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '-')
                    .collect();
                *value = number(&digits)? / 10_000.0;
                rest = after.get(digits.len()..).unwrap_or_default();
            }
        }
        if rest.starts_with("D03") {
            let flash = current.ok_or(format!("a flash with no aperture: {line}"))?;
            flashes.push((Point { x, y }, flash));
        }
    }
    Ok(flashes)
}

/// The holes the reader cuts in one plane: round clearances (center, diameter), and the relief
/// pieces grouped by their center, each piece with its arcs' radii and the far ends of its
/// straight sides.
type Reliefs = Vec<(Point, Vec<(Vec<f64>, Vec<Point>)>)>;

fn plane_holes(out: &ReadOutcome, plane: &str) -> Result<(Vec<(Point, f64)>, Reliefs), String> {
    let i = layer_index(out, plane)?;
    let mut round = Vec::new();
    let mut reliefs: Reliefs = Vec::new();
    for h in out.board.copper.iter().filter_map(|c| match c {
        CopperItem::Region { layer, holes, .. } if *layer == i => Some(holes),
        _ => None,
    }) {
        for hole in h {
            let arcs: Vec<(Point, f64)> = hole
                .segments
                .iter()
                .filter_map(|s| match *s {
                    Segment::Arc { center, radius, .. } => Some((center, radius)),
                    Segment::Line { .. } => None,
                })
                .collect();
            let ends: Vec<Point> = hole
                .segments
                .iter()
                .filter_map(|s| match *s {
                    Segment::Line { from, .. } => Some(from),
                    Segment::Arc { .. } => None,
                })
                .collect();
            // A slot's or square's clearance (no arc, or arcs about two centers) is checked in
            // step 15's own test.
            let Some(&(center, radius)) = arcs.first() else {
                continue;
            };
            if arcs
                .iter()
                .any(|(c, _)| !(near(c.x, center.x) && near(c.y, center.y)))
            {
                continue;
            }
            if ends.is_empty() {
                round.push((center, 2.0 * radius));
                continue;
            }
            let piece = (arcs.iter().map(|a| a.1).collect(), ends);
            match reliefs
                .iter_mut()
                .find(|(c, _)| near(c.x, center.x) && near(c.y, center.y))
            {
                Some((_, pieces)) => pieces.push(piece),
                None => reliefs.push((center, vec![piece])),
            }
        }
    }
    Ok((round, reliefs))
}

/// Step 14 (README.txt): the planes have their nets, Layer 1 GND and Layer 2 +3V3, and every hole
/// the reader cuts in them is a flash of Altium's own Gerbers of the two planes
/// (tests/gerber/all-features.GP1 and .GP2), and every flash a hole, each to 0.001: a thermal
/// (ring from the inner to the outer diameter, four 0.254 spokes at 45 degrees) round each hole
/// of the plane's net, a round clearance of the hole plus 2 x 0.508 round every other, and no hole
/// at all at DIR (3, 8.4), GND, whose own PlaneConnect rule is Direct. The README's counts: Layer
/// 1 has 21 GND vias at 1.824 / 1.316 and the two GND header pins at 2.524 / 2.016, and 35 round
/// clearances; Layer 2 has the 8 +3V3 vias at 1.824 / 1.316 and 51 round clearances, DIR's 1.716
/// among them. The board cutout (radius 1.5 + the pull-back 0.508 about (46.5, 5.5)) is a region
/// in the Gerber, not a flash; it is checked on its own above.
#[test]
fn the_planes_match_altiums_gerbers() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    for (plane, file, thermals, rounds) in [
        ("Layer 1", "all-features.GP1", 23, 35),
        ("Layer 2", "all-features.GP2", 8, 51),
    ] {
        let flashes = gerber_flashes(file)?;
        let (round, reliefs) = plane_holes(&out, plane)?;
        // The Gerbers were made at step 14: step 15's three pads came later and are checked in
        // their own test.
        let round: Vec<(Point, f64)> = round
            .into_iter()
            .filter(|(c, d)| !(near(c.x, 46.5) && near(c.y, 5.5) && near(*d, 4.016)))
            .filter(|(c, _)| !STEP_15.iter().any(|&(x, y)| near(c.x, x) && near(c.y, y)))
            .collect();
        let want_round: Vec<(Point, f64)> = flashes
            .iter()
            .filter_map(|(at, f)| match *f {
                Flash::Round(d) => Some((*at, d)),
                Flash::Thermal { .. } => None,
            })
            .collect();
        assert_eq!(want_round.len(), rounds, "{plane}: Gerber round flashes");
        assert_eq!(round.len(), rounds, "{plane}: {round:?}");
        for (at, d) in &want_round {
            assert!(
                round
                    .iter()
                    .any(|(c, e)| near(c.x, at.x) && near(c.y, at.y) && near(*e, *d)),
                "{plane}: no clearance of {d} at {at:?}"
            );
        }
        let want_thermal: Vec<_> = flashes
            .iter()
            .filter(|(_, f)| matches!(f, Flash::Thermal { .. }))
            .collect();
        assert_eq!(want_thermal.len(), thermals, "{plane}: Gerber thermals");
        assert_eq!(reliefs.len(), thermals, "{plane}: reliefs");
        for (at, flash) in want_thermal {
            let Flash::Thermal {
                outer,
                inner,
                gap,
                rotation,
            } = *flash
            else {
                continue;
            };
            assert!(near(gap, 0.254) && near(rotation, 45.0), "{flash:?}");
            let (_, pieces) = reliefs
                .iter()
                .find(|(c, _)| near(c.x, at.x) && near(c.y, at.y))
                .ok_or(format!("{plane}: no relief at {at:?}"))?;
            assert_eq!(pieces.len(), 4, "{plane}: relief at {at:?}");
            for (radii, ends) in pieces {
                let mut radii = radii.clone();
                radii.sort_by(f64::total_cmp);
                assert!(
                    radii.len() == 2 && near(radii[0], inner / 2.0) && near(radii[1], outer / 2.0),
                    "{plane} at {at:?}: {radii:?}, want {inner} / {outer}"
                );
                for p in ends {
                    // Half a spoke from the nearer spoke line, y = x or y = -x through the center.
                    let (dx, dy) = (p.x - at.x, p.y - at.y);
                    let d = (dx - dy).abs().min((dx + dy).abs()) / 2f64.sqrt();
                    assert!(
                        near(d, gap / 2.0),
                        "{plane} at {at:?}: {p:?} is {d} from a spoke"
                    );
                }
            }
        }
    }
    // DIR: Altium flashes nothing on Layer 1 there, and the reader cuts nothing.
    let flashes = gerber_flashes("all-features.GP1")?;
    let dir = |p: &Point| (p.x - 3.0).abs() < 1.0 && (p.y - 8.4).abs() < 1.0;
    assert!(!flashes.iter().any(|(at, _)| dir(at)), "a flash at DIR");
    let (round, reliefs) = plane_holes(&out, "Layer 1")?;
    assert!(!round.iter().any(|(c, _)| dir(c)) && !reliefs.iter().any(|(c, _)| dir(c)));
    // On Layer 2 DIR is GND, another net: a clearance of 0.700 + 2 x 0.508.
    let (round, _) = plane_holes(&out, "Layer 2")?;
    assert!(round
        .iter()
        .any(|(c, d)| near(c.x, 3.0) && near(c.y, 8.4) && near(*d, 1.716)));
    Ok(())
}

/// Step 13: two TrueType texts in DejaVu Sans Mono on Top Overlay. "INV" (height 0.7 at
/// (22.6, 28.45)) is inverted with a 0.15 margin: a knockout text whose box reaches 0.15 past its
/// letters (Altium's box: x 22.450 to 23.760, y 28.300 to 29.038). "FRM" (height 0.5) is set in a frame 3 x 0.8 from (26.6, 28.3),
/// justified center and middle, so it is anchored by its center at the frame's center
/// (28.1, 28.7), the point Altium's panel shows.
#[test]
fn inverted_and_framed_texts() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let overlay = layer_index(&out, "Top Overlay")?;
    let text = |s: &str| {
        let found: Vec<_> = out.board.texts.iter().filter(|t| t.content == s).collect();
        match found.as_slice() {
            [t] => Ok(*t),
            _ => Err(format!("{s}: {found:?}")),
        }
    };
    for t in [text("INV")?, text("FRM")?] {
        assert_eq!(t.layer, overlay, "{t:?}");
        assert!(
            matches!(&t.font, TextFont::TrueType { name, .. } if name == "DejaVu Sans Mono"),
            "{t:?}"
        );
        assert!(t.rotation_deg == 0.0 && !t.mirrored, "{t:?}");
    }
    let inv = text("INV")?;
    assert!(near(inv.at.x, 22.6) && near(inv.at.y, 28.45) && near(inv.height, 0.7));
    assert_eq!(
        (inv.anchor.horizontal, inv.anchor.vertical),
        (HorizontalAnchor::Left, VerticalAnchor::Baseline)
    );
    assert!(inv.knockout && near(inv.knockout_margin.ok_or("no margin")?, 0.15));
    assert!(!text("FRM")?.knockout);
    let frm = text("FRM")?;
    assert!(near(frm.wrap_width.ok_or("missing frame width")?, 3.0));
    assert!(near(frm.at.x, 28.1) && near(frm.at.y, 28.7) && near(frm.height, 0.5));
    assert_eq!(
        (frm.anchor.horizontal, frm.anchor.vertical),
        (HorizontalAnchor::Center, VerticalAnchor::Center)
    );
    Ok(())
}

/// Step 15: the centers of the three free pads OCT, RND and SQH.
const STEP_15: [(f64, f64); 3] = [(28.3, 8.7), (34.1, 6.7), (39.6, 4.9)];

/// Step 15: OCT (28.3, 8.7), an octagon 1.8 turned 30 with a slot 0.6 x 1.4 turned 15, and RND
/// (34.1, 6.7), a round pad 1.8 turned 30 with the same slot, both plated. Altium turns the
/// slot with the pad, so on the board both slots lie at 45 degrees: from the center each reaches
/// (1.4 - 0.6) / 2 x cos 45 + 0.3 = 0.583 in x and in y (at 15 it would be 0.686 and 0.404). The
/// octagon is a polygon pad whose hole turn is on the board (45); the round pad keeps its 30 and
/// the slot its own 15. OCT's corners are the octagon's (0.9, 0.45), (0.45, 0.9) and so on
/// (corners cut by a quarter of the size), turned 30.
#[test]
fn turned_slots_turn_with_their_pad() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let slot = |rotation_deg| Hole::Slot {
        width: 0.6,
        length: 1.4,
        rotation_deg,
    };
    let same = |a: Option<Hole>, b: Hole| match (a, b) {
        (
            Some(Hole::Slot {
                width: wa,
                length: la,
                rotation_deg: ra,
            }),
            Hole::Slot {
                width: wb,
                length: lb,
                rotation_deg: rb,
            },
        ) => near(wa, wb) && near(la, lb) && near(ra, rb),
        _ => false,
    };
    let reaches_0_583 = |hole: Hole, at: Point, turn: f64| {
        let (x0, y0, x1, y1) = bounds(&hole.outline(at, turn));
        [at.x - x0, x1 - at.x, at.y - y0, y1 - at.y]
            .iter()
            .all(|r| near(*r, 0.583))
    };
    // OCT
    let (at, shapes, hole, plated) = out
        .board
        .copper
        .iter()
        .find_map(|c| match c {
            CopperItem::PolygonPad {
                at,
                shapes,
                hole,
                plated,
                ..
            } if near(at.x, 28.3) && near(at.y, 8.7) => Some((*at, shapes, *hole, *plated)),
            _ => None,
        })
        .ok_or("no polygon pad OCT")?;
    assert!(plated && same(hole, slot(45.0)), "OCT: {hole:?}");
    assert!(
        hole.is_some_and(|h| reaches_0_583(h, at, 0.0)),
        "OCT: {hole:?}"
    );
    let [shape] = shapes.as_slice() else {
        return Err(format!("OCT: {shapes:?}").into());
    };
    let (s, c) = 30f64.to_radians().sin_cos();
    let octagon: Vec<(f64, f64)> = [
        (0.9, -0.45),
        (0.9, 0.45),
        (0.45, 0.9),
        (-0.45, 0.9),
        (-0.9, 0.45),
        (-0.9, -0.45),
        (-0.45, -0.9),
        (0.45, -0.9),
    ]
    .iter()
    .map(|&(x, y)| (28.3 + x * c - y * s, 8.7 + x * s + y * c))
    .collect();
    let got = corners(shape);
    assert!(
        got.len() == 8
            && octagon
                .iter()
                .all(|w| got.iter().any(|g| near(g.0, w.0) && near(g.1, w.1))),
        "OCT: {got:?}, want {octagon:?}"
    );
    // RND
    let (at, shape, size, rotation, hole, plated) = out
        .board
        .copper
        .iter()
        .find_map(|c| match c {
            CopperItem::Pad {
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                hole,
                plated,
                ..
            } if near(at.x, 34.1) && near(at.y, 6.7) => Some((
                *at,
                *shape,
                (*size_x, *size_y),
                *rotation_deg,
                *hole,
                *plated,
            )),
            _ => None,
        })
        .ok_or("no pad RND")?;
    assert!(
        shape == PadShape::Round && near(size.0, 1.8) && near(size.1, 1.8) && near(rotation, 30.0),
        "RND: {shape:?} {size:?} {rotation}"
    );
    assert!(plated && same(hole, slot(15.0)), "RND: {hole:?}");
    assert!(
        hole.is_some_and(|h| reaches_0_583(h, at, rotation)),
        "RND: {hole:?}"
    );
    Ok(())
}

/// Step 15: SQH (39.6, 4.9), a plated rectangle pad 1.4 x 1.4 with a square hole of side 0.7,
/// neither turned. Neither plane is its net, so each plane clears it, and OCT's and RND's slots,
/// in the shape of the hole grown by 0.508, as Altium's Gerber X2 of the two planes flashes them
/// (crates/gerber/tests/boards/altium-all-features): a square 1.716 across with sharp corners,
/// and a slot 1.616 wide and 2.416 long at 45 degrees.
#[test]
fn the_square_hole_pad_and_the_planes_step_15() -> Result<(), Box<dyn std::error::Error>> {
    let out = read()?;
    let sqh = out
        .board
        .copper
        .iter()
        .find_map(|c| match c {
            CopperItem::Pad {
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                hole,
                plated,
                ..
            } if near(at.x, 39.6) && near(at.y, 4.9) => {
                Some((*shape, *size_x, *size_y, *rotation_deg, *hole, *plated))
            }
            _ => None,
        })
        .ok_or("no pad SQH")?;
    let (shape, w, h, rotation, hole, plated) = sqh;
    assert!(
        shape == PadShape::Rectangle && near(w, 1.4) && near(h, 1.4) && near(rotation, 0.0),
        "{sqh:?}"
    );
    assert!(
        plated
            && matches!(hole, Some(Hole::Square { side, rotation_deg })
                if near(side, 0.7) && near(rotation_deg, 0.0)),
        "{sqh:?}"
    );
    for plane in ["Layer 1", "Layer 2"] {
        let i = layer_index(&out, plane)?;
        let holes: Vec<&Contour> = out
            .board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Region { layer, holes, .. } if *layer == i => Some(holes),
                _ => None,
            })
            .flatten()
            .collect();
        for (x, y) in STEP_15.iter().take(2) {
            // The slot's two round ends, 0.4 from the center along 45 degrees.
            let d = 0.4 / 2f64.sqrt();
            let found = holes.iter().any(|h| {
                let ends: Vec<_> = h
                    .segments
                    .iter()
                    .filter_map(|s| match *s {
                        Segment::Arc { center, radius, .. } => Some((center, radius)),
                        Segment::Line { .. } => None,
                    })
                    .collect();
                ends.len() == 2
                    && [d, -d].iter().all(|d| {
                        ends.iter()
                            .any(|(c, r)| near(c.x, x + d) && near(c.y, y + d) && near(*r, 0.808))
                    })
            });
            assert!(found, "{plane}: no grown slot at ({x}, {y})");
        }
        let (x, y) = STEP_15[2];
        let found = holes.iter().any(|h| {
            h.segments.len() == 4
                && h.segments.iter().all(|s| match *s {
                    Segment::Line { from, .. } => {
                        near((from.x - x).abs(), 0.858) && near((from.y - y).abs(), 0.858)
                    }
                    Segment::Arc { .. } => false,
                })
        });
        assert!(found, "{plane}: no grown square at ({x}, {y})");
    }
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("slot or square hole")));
    Ok(())
}
