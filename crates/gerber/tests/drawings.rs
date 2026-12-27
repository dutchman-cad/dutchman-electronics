#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! The layers of a set besides copper, mask, silkscreen, and paste, as
//! [`gerber::read_set_for_design`] keeps them: glue, drill maps, and drawings, and the outlines
//! and pins of the component layers. `fab-set/README.txt` gives the numbers.
#![allow(clippy::panic)]

use board_model::{Board, Graphic, LayerKind, Point, ReadOutcome, Segment, Severity, Side};
use gerber::{read_set, read_set_for_design, SetFile};
use std::path::Path;

const JOB: &str = "k10-fab-set-job.gbrjob";
const HEAD: &str = "%FSLAX46Y46*%\n%MOMM*%\n%LPD*%\nG01*\n";

fn folder(name: &str) -> Vec<SetFile> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name);
    let mut files: Vec<SetFile> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.is_file() && p.extension().is_none_or(|x| x != "txt"))
        .map(|p| SetFile {
            name: p.file_name().unwrap().to_str().unwrap().to_string(),
            bytes: std::fs::read(&p).unwrap(),
        })
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

fn full() -> ReadOutcome {
    read_set_for_design(JOB, &folder("fab-set/full")).unwrap()
}

fn has(out: &ReadOutcome, severity: Severity, text: &str) -> bool {
    out.notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(text))
}

fn layer_of(g: &Graphic) -> usize {
    match g {
        Graphic::Path { layer, .. }
        | Graphic::Area { layer, .. }
        | Graphic::Line { layer, .. }
        | Graphic::Arc { layer, .. } => *layer,
    }
}

/// The layers of drawings: name, side, purpose, and how many shapes each holds.
fn drawings(board: &Board) -> Vec<(&str, Option<Side>, String, usize)> {
    let layers = board.layers.iter().enumerate();
    layers
        .filter(|(_, l)| l.kind == LayerKind::Other)
        .map(|(i, l)| {
            let purpose = l.purpose.as_ref().map_or("", |p| p.words()).to_string();
            let count = board.graphics.iter().filter(|g| layer_of(g) == i).count();
            (l.name.as_str(), l.side, purpose, count)
        })
        .collect()
}

#[test]
fn every_drawing_of_a_full_set_is_kept() {
    let out = full();
    let found = drawings(&out.board);
    let find = |name: &str| {
        let full = format!("k10-fab-set-{name}");
        found
            .iter()
            .find(|(n, ..)| *n == full)
            .map(|(_, side, purpose, count)| (*side, purpose.as_str(), *count))
            .unwrap_or_else(|| panic!("no {name}: {found:#?}"))
    };
    let (top, bottom) = (Some(Side::Top), Some(Side::Bottom));
    // Each rectangle is four lines.
    assert_eq!(find("F_Fab.gbr"), (top, "assembly", 16));
    assert_eq!(find("B_Fab.gbr"), (bottom, "assembly", 8));
    // The file does not say that it is a courtyard, nor on which side.
    assert_eq!(find("F_Courtyard.gbr"), (None, "user", 16));
    assert_eq!(find("B_Courtyard.gbr"), (None, "user", 8));
    assert_eq!(find("User_1.gbr"), (None, "user", 4));
    assert_eq!(find("User_Comments.gbr"), (None, "comment", 1));
    // Two layers of the board hold nothing.
    assert_eq!(find("Margin.gbr"), (None, "user", 0));
    assert_eq!(find("User_Drawings.gbr"), (None, "comment", 0));
    // KiCad draws each glue dot as two half circles.
    let (side, purpose, count) = find("F_Adhesive.gta");
    assert_eq!((side, purpose), (top, "glue points"));
    assert!(count >= 8, "{count}");
    let (side, purpose, count) = find("B_Adhesive.gba");
    assert_eq!((side, purpose), (bottom, "glue points"));
    assert!(count >= 4, "{count}");
    for (map, least) in [("PTH-drl_map.gbr", 600), ("NPTH-drl_map.gbr", 400)] {
        let (side, purpose, count) = find(map);
        assert_eq!((side, purpose), (None, "drill map"));
        assert!(count > least, "{map}: {count}");
    }
    assert!(
        !out.notes.iter().any(|n| n.message.starts_with("omitted (")),
        "{:#?}",
        out.notes
    );
}

#[test]
fn a_package_leaves_them_out_and_says_so() {
    let files = folder("fab-set/full");
    let out = read_set(JOB, &files).unwrap();
    assert!(drawings(&out.board).is_empty());
    for what in ["glue", "drillmap", "other", "otherdrawing"] {
        let text = format!("omitted ({what}, not part of the board model)");
        assert!(has(&out, Severity::Info, &text), "{what}: {:#?}", out.notes);
    }
    // The copper is the same in both.
    assert_eq!(out.board.copper, full().board.copper);
    assert_eq!(out.board.components.len(), 6);
}

fn near(a: Point, x: f64, y: f64) -> bool {
    (a.x - x).abs() < 0.001 && (a.y - y).abs() < 0.001
}

#[test]
fn the_courtyards_of_the_component_layers() {
    let board = full().board;
    let found = drawings(&board);
    let top = "k10-fab-set-top-pos.gbr (courtyards)";
    let bottom = "k10-fab-set-bottom-pos.gbr (courtyards)";
    assert!(found.contains(&(top, Some(Side::Top), "courtyard".into(), 4)));
    assert!(found.contains(&(bottom, Some(Side::Bottom), "courtyard".into(), 2)));
    let outline = |part: &str| {
        let mut found = board.graphics.iter().filter_map(|g| match g {
            Graphic::Path {
                contour,
                width,
                owner: Some(owner),
                ..
            } if owner == part => Some((contour, *width)),
            _ => None,
        });
        let one = found.next().unwrap_or_else(|| panic!("no {part}"));
        assert!(found.next().is_none(), "{part}");
        one
    };
    // KiCad draws them 0.005 mm inside the middle of our lines, which are 1.05 and 0.65 mm off.
    let (contour, width) = outline("R1");
    assert!((width - 0.1).abs() < 1e-9);
    let corners: Vec<Point> = contour
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            Segment::Arc { .. } => panic!("{s:?}"),
        })
        .collect();
    let expected = [
        (111.045, -109.355),
        (111.045, -110.645),
        (108.955, -110.645),
        (108.955, -109.355),
    ];
    assert_eq!(corners.len(), 4);
    for (corner, (x, y)) in corners.iter().zip(expected) {
        assert!(near(*corner, x, y), "{corners:?}");
    }
    for part in ["C1", "J1", "J2", "R2", "D1"] {
        assert_eq!(outline(part).0.segments.len(), 4, "{part}");
    }
}

#[test]
fn the_pins_of_the_component_layers_have_their_place_and_number() {
    let out = full();
    let board = &out.board;
    let pin = |part: &str, name: &str| {
        let index = board.components.iter().position(|p| p.designator == part);
        let mut found = board
            .texts
            .iter()
            .filter(|t| t.component == index && t.content == name);
        let text = found
            .next()
            .unwrap_or_else(|| panic!("no {part}.{name}: {:?}", board.texts));
        assert!(found.next().is_none(), "{part}.{name}");
        // The letters start 0.3 mm beside the pin.
        let beside = if text.mirrored { 0.3 } else { -0.3 };
        (text.at.x + beside, text.at.y, text.mirrored)
    };
    for (part, name, x, y, bottom) in [
        ("R1", "1", 109.2, -110.0, false),
        ("R1", "2", 110.8, -110.0, false),
        ("C1", "1", 110.0, -120.8, false),
        ("J1", "3", 135.08, -110.0, false),
        ("J2", "1", 140.0, -120.0, false),
        ("R2", "1", 119.30718, -110.4, true),
        ("R2", "2", 120.69282, -109.6, true),
        ("D1", "A", 119.292893, -119.292893, true),
        ("D1", "K", 120.707107, -120.707107, true),
        ("D1", "3", 118.93934, -121.06066, true),
    ] {
        let (px, py, mirrored) = pin(part, name);
        assert!(
            (px - x).abs() < 0.001 && (py - y).abs() < 0.001,
            "{part}.{name}: {px} {py}"
        );
        assert_eq!(mirrored, bottom, "{part}.{name}");
    }
    assert_eq!(board.texts.len(), 13);
    let marks = drawings(board);
    let count = |name: &str| marks.iter().find(|(n, ..)| *n == name).unwrap().3;
    assert_eq!(count("k10-fab-set-top-pos.gbr (pins)"), 8);
    assert_eq!(count("k10-fab-set-bottom-pos.gbr (pins)"), 5);
    assert!(has(
        &out,
        Severity::Info,
        "6 outline(s) and 13 pin(s) of the component layers are drawn"
    ));
}

#[test]
fn drawings_without_attributes_are_known_by_the_names_kicad_gives_them() {
    let files = folder("fab-set/plain");
    let out = read_set_for_design("k10-fab-set-F_Cu.gtl", &files).unwrap();
    let with = full().board;
    let of = |board: &Board| {
        let mut list: Vec<(String, Option<Side>, String, usize)> = drawings(board)
            .into_iter()
            .filter(|(name, ..)| !name.contains("-pos.gbr") && !name.contains("drl_map"))
            .map(|(name, side, purpose, count)| (name.to_string(), side, purpose, count))
            .collect();
        list.sort_by(|a, b| a.0.cmp(&b.0));
        list
    };
    assert_eq!(of(&out.board), of(&with));
    // A package takes no more roles from names than before.
    let package = read_set("k10-fab-set-F_Cu.gtl", &files).unwrap();
    assert!(!package
        .notes
        .iter()
        .any(|n| n.message.contains("F_Fab.gbr as")));
}

/// Our design set with this file added, or put in the place of the one with its name.
fn with(name: &str, text: String) -> ReadOutcome {
    let mut files = folder("design-set");
    files.retain(|f| f.name != name);
    files.push(SetFile {
        name: name.into(),
        bytes: text.into_bytes(),
    });
    read_set_for_design("design-F_Cu.gbr", &files).unwrap()
}

#[test]
fn every_file_function_has_its_place() {
    let line = "%ADD10C,0.2*%\nD10*\nX0Y0D02*\nX1000000Y0D01*\nM02*\n";
    for (function, side, purpose) in [
        ("Glue,Top", Some(Side::Top), "glue points"),
        ("Carbonmask,Bot", Some(Side::Bottom), "carbon mask"),
        ("Goldmask,Top,1", Some(Side::Top), "gold mask"),
        ("Heatsinkmask,Top", Some(Side::Top), "heatsink mask"),
        ("Peelablemask,Top", Some(Side::Top), "peelable mask"),
        ("Silvermask,Top", Some(Side::Top), "silver mask"),
        ("Tinmask,Top", Some(Side::Top), "tin mask"),
        ("Depthrout,Bot", Some(Side::Bottom), "depth rout"),
        ("Vcut", None, "v-cut"),
        ("Vcut,Top", Some(Side::Top), "v-cut"),
        ("Viafill", None, "via fill"),
        ("Drillmap", None, "drill map"),
        ("Vcutmap", None, "v-cut map"),
        ("ArrayDrawing", None, "array drawing"),
        ("Other,Bend Lines", None, "bend lines"),
        ("Other,Courtyard", None, "courtyard"),
        ("OtherDrawing,Stack", None, "stack"),
    ] {
        let out = with(
            "extra.gbr",
            format!("%TF.FileFunction,{function}*%\n{HEAD}{line}"),
        );
        let found = drawings(&out.board);
        assert!(
            found.contains(&("extra.gbr", side, purpose.to_string(), 1)),
            "{function}: {found:?}"
        );
        let work = matches!(purpose, "depth rout" | "v-cut" | "via fill");
        assert_eq!(
            has(&out, Severity::Warning, "extra.gbr asks for"),
            work,
            "{function}"
        );
    }
    // What has no place is named: the pads of the copper files again, a side that is missing, and
    // a function without the field it needs.
    for function in ["Pads,Top", "Glue", "Other", "Something,Top"] {
        let out = with(
            "extra.gbr",
            format!("%TF.FileFunction,{function}*%\n{HEAD}{line}"),
        );
        assert!(!drawings(&out.board).iter().any(|(n, ..)| *n == "extra.gbr"));
        assert!(
            out.notes
                .iter()
                .any(|n| n.message.starts_with("omitted (") && n.message.contains("extra.gbr")),
            "{function}: {:#?}",
            out.notes
        );
    }
}

#[test]
fn a_file_that_is_there_twice_is_drawn_once() {
    let mut files = folder("fab-set/full");
    let glue = files.iter().find(|f| f.name.ends_with(".gta")).cloned();
    files.push(glue.unwrap());
    let out = read_set_for_design(JOB, &files).unwrap();
    assert_eq!(drawings(&out.board), drawings(&full().board));
    assert!(has(
        &out,
        Severity::Info,
        "k10-fab-set-F_Adhesive.gta is in the set twice; the second was omitted"
    ));
}

const COMPONENTS: &str = "design-Components.gbr";

/// A component layer with one part, R1 at (1, 1), and these commands after it. Aperture 11 draws a
/// body, 12 a courtyard, 13 an outline of no known type, and 14 is a pin.
fn components(rest: &str) -> ReadOutcome {
    let text = format!(
        "%TF.FileFunction,Component,L1,Top*%\n{HEAD}\
         %TA.AperFunction,ComponentMain*%\n%ADD10C,0.3*%\n\
         %TA.AperFunction,ComponentOutline,Body*%\n%ADD11C,0.1*%\n\
         %TA.AperFunction,ComponentOutline,Courtyard*%\n%ADD12C,0.1*%\n\
         %TA.AperFunction,ComponentOutline,Shadow*%\n%ADD13C,0.1*%\n\
         %TA.AperFunction,ComponentPin*%\n%ADD14C,0.1*%\n%TD*%\n\
         D10*\n%TO.C,R1*%\n%TO.CRot,0*%\nX1000000Y1000000D03*\n{rest}M02*\n"
    );
    with(COMPONENTS, text)
}

#[test]
fn bodies_and_functions_of_pins() {
    let out = components(
        "D11*\nX0Y0D02*\nX2000000Y0D01*\nG75*\nG03*\nX0Y0I-1000000J0D01*\nG01*\n\
         D14*\n%TO.P,R1,1,GND*%\nX0Y0D03*\n%TO.P,R1,2,a\\u000Ab*%\nX2000000Y0D03*\n",
    );
    let found = drawings(&out.board);
    let body = format!("{COMPONENTS} (bodies)");
    assert!(
        found.contains(&(body.as_str(), Some(Side::Top), "3D body".into(), 1)),
        "{found:?}"
    );
    let texts: Vec<&str> = out.board.texts.iter().map(|t| t.content.as_str()).collect();
    assert_eq!(texts, ["1 GND", "2 a b"]);
    assert!(!has(&out, Severity::Warning, "do not end where they start"));
    // A pin does not make a pad.
    assert_eq!(
        out.board.copper,
        components("").board.copper,
        "{:#?}",
        out.notes
    );
}

#[test]
fn broken_component_layers_say_what_is_missing() {
    let out = components(
        // An outline that stays open, one of a part that is not there, one of no known type, and
        // a clear one.
        "D12*\nX0Y0D02*\nX2000000Y0D01*\nX2000000Y2000000D01*\n%TO.C,R9*%\nX0Y0D02*\n\
         X1000000Y0D01*\nX0Y1000000D01*\nX0Y0D01*\nD13*\nX0Y0D02*\nX2000000Y0D01*\n\
         D12*\n%LPC*%\nX0Y0D02*\nX2000000Y0D01*\n%LPD*%\n\
         D14*\nX0Y0D03*\n%TO.P,*%\nX0Y0D03*\n%TO.P,R1*%\nX0Y0D03*\n",
    );
    for (severity, text) in [
        (
            Severity::Warning,
            "do not end where they start, kept as they are drawn: R1",
        ),
        (Severity::Warning, "their tie to a part was omitted: R9"),
        (Severity::Dropped, "were omitted: \"Shadow\" (1)"),
        (Severity::Warning, "1 ComponentOutline draw(s) were omitted"),
        (Severity::Warning, "2 ComponentPin flash(es) were omitted"),
    ] {
        assert!(has(&out, severity, text), "{text}: {:#?}", out.notes);
    }
    // The pin without a number is drawn, with nothing beside it.
    assert!(out.board.texts.is_empty());
    let pins = format!("{COMPONENTS} (pins)");
    assert!(drawings(&out.board)
        .iter()
        .any(|(n, _, _, c)| *n == pins && *c == 1));
}

#[test]
fn a_hundred_thousand_pins() {
    let mut pins = String::from("D14*\n");
    for i in 0..100_000 {
        pins.push_str(&format!(
            "%TO.P,R1,{i}*%\nX{}Y{}D03*\n",
            i % 1000 * 10_000,
            i / 1000 * 10_000
        ));
    }
    let out = components(&pins);
    assert_eq!(out.board.texts.len(), 100_000);
    assert!(has(&out, Severity::Info, "0 outline(s) and 100000 pin(s)"));
}

// The rectangle of User.1 encloses all copper, but it is still a drawing. Its
// README gives (101, 101) to (149, 129), inside the real 50 x 30 mm board edge.
#[test]
fn a_user_drawing_never_supplies_a_missing_board_outline() {
    for set in ["fab-set/full", "fab-set/plain"] {
        let mut files = folder(set);
        files.retain(|f| !f.name.ends_with(".gbrjob") && !f.name.contains("Edge_Cuts"));
        for design in [false, true] {
            let out = if design {
                read_set_for_design("k10-fab-set-F_Cu.gtl", &files)
            } else {
                read_set("k10-fab-set-F_Cu.gtl", &files)
            }
            .unwrap();
            assert!(
                out.board.outline.outer.segments.is_empty(),
                "{set}, {design}"
            );
            assert!(!has(&out, Severity::Warning, "as the board outline"));
            if design {
                assert!(drawings(&out.board)
                    .iter()
                    .any(|(name, _, _, count)| { name.ends_with("-User_1.gbr") && *count == 4 }));
            }
        }
    }
}

#[test]
fn a_long_pin_label_reports_its_missing_end() {
    let function = "a".repeat(100);
    let out = components(&format!("D14*%TO.P,R1,1,{function}*%X0Y0D03*"));
    assert_eq!(out.board.texts.len(), 1);
    assert_eq!(out.board.texts[0].content.chars().count(), 64);
    assert!(has(
        &out,
        Severity::Dropped,
        "1 component pin label(s) were shortened"
    ));
}
