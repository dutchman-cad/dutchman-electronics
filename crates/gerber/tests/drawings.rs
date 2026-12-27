#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! The layers of a set besides copper, mask, silkscreen, and paste, as
//! [`gerber::read_set_for_design`] keeps them: glue, drill maps, and drawings, and the outlines
//! and pins of the component layers. `fab-set/README.txt` gives the numbers.
#![allow(clippy::panic)]

use board_model::{
    Board, Graphic, LayerKind, LayerPurpose, Point, ReadOutcome, Segment, Severity, Side,
};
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

/// A straight line: its ends, its width, and its part.
type Stroke = (Point, Point, f64, Option<String>);

/// Every line of a layer, one for each piece of a path. The layer has nothing else.
fn strokes(board: &Board, layer: &str) -> Vec<Stroke> {
    let index = board.layers.iter().position(|l| l.name == layer);
    let index = index.unwrap_or_else(|| panic!("no {layer}"));
    let mut out = Vec::new();
    for g in board.graphics.iter().filter(|g| layer_of(g) == index) {
        match g {
            Graphic::Line {
                from,
                to,
                width,
                owner,
                ..
            } => out.push((*from, *to, *width, owner.clone())),
            Graphic::Path {
                contour,
                width,
                owner,
                ..
            } => out.extend(contour.segments.iter().map(|s| match s {
                Segment::Line { from, to } => (*from, *to, *width, owner.clone()),
                Segment::Arc { .. } => panic!("{layer}: {s:?}"),
            })),
            other => panic!("{layer}: {other:?}"),
        }
    }
    out
}

/// The board the set was exported from.
fn source() -> Board {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fab-set/k10-fab-set.kicad_pcb");
    let variables = kicad_pcb::Variables::default();
    kicad_pcb::read_for_design(&std::fs::read(path).unwrap(), &variables)
        .unwrap()
        .board
}

/// Each line of a drawing file beside the lines of the board's layer: same ends within 0.001 mm,
/// in either order, and same width.
#[test]
fn every_line_of_the_drawings_is_the_boards_own_line() {
    let board = source();
    let plain = read_set_for_design("k10-fab-set-F_Cu.gtl", &folder("fab-set/plain")).unwrap();
    for (set, parts) in [(full().board, true), (plain.board, false)] {
        for (file, layer, count) in [
            ("F_Fab.gbr", "F.Fab", 16),
            ("B_Fab.gbr", "B.Fab", 8),
            ("F_Courtyard.gbr", "F.CrtYd", 16),
            ("B_Courtyard.gbr", "B.CrtYd", 8),
            ("User_1.gbr", "User.1", 4),
            ("User_Comments.gbr", "Cmts.User", 1),
            ("F_Silkscreen.gto", "F.SilkS", 1),
        ] {
            let mut wanted = strokes(&board, layer);
            let found = strokes(&set, &format!("k10-fab-set-{file}"));
            assert_eq!((found.len(), wanted.len()), (count, count), "{file}");
            for (from, to, width, owner) in found {
                let same = |w: &Stroke| {
                    let ends = near(from, w.0.x, w.0.y) && near(to, w.1.x, w.1.y)
                        || near(from, w.1.x, w.1.y) && near(to, w.0.x, w.0.y);
                    ends && (width - w.2).abs() < 0.001 && (!parts || owner == w.3)
                };
                let at = wanted.iter().position(same);
                let at = at.unwrap_or_else(|| panic!("{file}: {from:?} {to:?} {width} {owner:?}"));
                wanted.swap_remove(at);
            }
        }
    }
}

/// The start, the middle, and the end of an arc.
fn three_points(segment: &Segment) -> [Point; 3] {
    let Segment::Arc {
        center,
        radius,
        start_deg,
        ..
    } = segment
    else {
        panic!("{segment:?}");
    };
    let sweep = segment.sweep_deg().unwrap();
    [0.0, 0.5, 1.0].map(|at| {
        let turn = (start_deg + sweep * at).to_radians();
        Point {
            x: center.x + radius * turn.cos(),
            y: center.y + radius * turn.sin(),
        }
    })
}

/// README.txt: a filled circle of radius 0.2 at the place of each part. KiCad draws it as a circle
/// of radius 0.1 with a line 0.2 wide.
#[test]
fn glue_dots_are_circles_of_their_part() {
    let board = full().board;
    let mut found = Vec::new();
    for (i, layer) in board.layers.iter().enumerate() {
        if layer.purpose != Some(LayerPurpose::GluePoints) {
            continue;
        }
        for g in board.graphics.iter().filter(|g| layer_of(g) == i) {
            let Graphic::Path {
                contour,
                width,
                owner,
                ..
            } = g
            else {
                panic!("{g:?}");
            };
            // The dot of D1, which is turned, has a pen of 0.199999.
            assert!((width - 0.2).abs() < 0.001, "{width}");
            assert_eq!(contour.segments.len(), 2);
            let part = board
                .components
                .iter()
                .find(|p| Some(&p.designator) == owner.as_ref())
                .unwrap_or_else(|| panic!("{owner:?}"));
            for s in &contour.segments {
                let Segment::Arc { center, radius, .. } = s else {
                    panic!("{s:?}");
                };
                assert!(near(*center, part.at.x, part.at.y), "{center:?}");
                assert!((radius - 0.1).abs() < 0.001);
                assert!((s.sweep_deg().unwrap().abs() - 180.0).abs() < 0.01);
            }
            // Both halves run clockwise from the right: through the bottom, then the top.
            let (x, y) = (part.at.x, part.at.y);
            for (s, (from, middle)) in contour.segments.iter().zip([(0.1, -0.1), (-0.1, 0.1)]) {
                let points = three_points(s);
                assert!(near(points[0], x + from, y), "{points:?}");
                assert!(near(points[1], x, y + middle), "{points:?}");
                assert!(near(points[2], x - from, y), "{points:?}");
            }
            found.push(part.designator.clone());
        }
    }
    found.sort();
    assert_eq!(found, ["C1", "D1", "J1", "J2", "R1", "R2"]);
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
    // Each rectangle is one path.
    assert_eq!(find("F_Fab.gbr"), (top, "assembly", 4));
    assert_eq!(find("B_Fab.gbr"), (bottom, "assembly", 2));
    // The file does not say that it is a courtyard, nor on which side.
    assert_eq!(find("F_Courtyard.gbr"), (None, "user", 4));
    assert_eq!(find("B_Courtyard.gbr"), (None, "user", 2));
    assert_eq!(find("User_1.gbr"), (None, "user", 1));
    assert_eq!(find("User_Comments.gbr"), (None, "comment", 1));
    // Two layers of the board hold nothing.
    assert_eq!(find("Margin.gbr"), (None, "user", 0));
    assert_eq!(find("User_Drawings.gbr"), (None, "comment", 0));
    // KiCad draws each glue dot as two half circles, which are one path here.
    assert_eq!(find("F_Adhesive.gta"), (top, "glue points", 4));
    assert_eq!(find("B_Adhesive.gba"), (bottom, "glue points", 2));
    // The files have 635 and 428 draws, and their letters and frames go on from draw to draw.
    assert_eq!(find("PTH-drl_map.gbr"), (None, "drill map", 105));
    assert_eq!(find("NPTH-drl_map.gbr"), (None, "drill map", 71));
    // Every draw is one line or arc of a path.
    let segments = |name: &str| {
        let full = format!("k10-fab-set-{name}");
        let index = out.board.layers.iter().position(|l| l.name == full);
        let graphics = out.board.graphics.iter();
        let own = graphics.filter(|g| Some(layer_of(g)) == index);
        own.flat_map(|g| match g {
            Graphic::Path { contour, .. } => contour.segments.clone(),
            other => panic!("{name}: {other:?}"),
        })
        .collect::<Vec<_>>()
    };
    let draws = |name: &str| segments(name).len();
    // A round mark of the plated map is two half circles, clockwise from (130.5, -110) through
    // the bottom and back through the top.
    let map = segments("PTH-drl_map.gbr");
    for points in [
        [(130.5, -110.0), (130.0, -110.5), (129.5, -110.0)],
        [(129.5, -110.0), (130.0, -109.5), (130.5, -110.0)],
    ] {
        let same = |s: &&Segment| {
            matches!(s, Segment::Arc { .. })
                && three_points(s)
                    .iter()
                    .zip(points)
                    .all(|(is, (x, y))| near(*is, x, y))
        };
        assert!(map.iter().any(|s| same(&s)), "{points:?}");
    }
    assert_eq!(draws("PTH-drl_map.gbr"), 635);
    assert_eq!(draws("NPTH-drl_map.gbr"), 428);
    for text in ["kept as filled areas", "tie to", "size zero"] {
        assert!(
            !out.notes.iter().any(|n| n.message.contains(text)),
            "{:#?}",
            out.notes
        );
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
    // The drawings of a part are its own too, so only the courtyard layers are looked at.
    let outline = |part: &str| {
        let courtyard =
            |g: &&Graphic| board.layers[layer_of(g)].purpose == Some(LayerPurpose::Courtyard);
        let own = board.graphics.iter().filter(courtyard);
        let mut found = own.filter_map(|g| match g {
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
fn component_text(rest: &str) -> String {
    format!(
        "%TF.FileFunction,Component,L1,Top*%\n{HEAD}\
         %TA.AperFunction,ComponentMain*%\n%ADD10C,0.3*%\n\
         %TA.AperFunction,ComponentOutline,Body*%\n%ADD11C,0.1*%\n\
         %TA.AperFunction,ComponentOutline,Courtyard*%\n%ADD12C,0.1*%\n\
         %TA.AperFunction,ComponentOutline,Shadow*%\n%ADD13C,0.1*%\n\
         %TA.AperFunction,ComponentPin*%\n%ADD14C,0.1*%\n%TD*%\n\
         D10*\n%TO.C,R1*%\n%TO.CRot,0*%\nX1000000Y1000000D03*\n{rest}M02*\n"
    )
}

fn components(rest: &str) -> ReadOutcome {
    with(COMPONENTS, component_text(rest))
}

#[test]
fn bodies_and_functions_of_pins() {
    let out = components(
        "D11*\nX0Y0D02*\nX2000000Y0D01*\nG75*\nG03*\nX0Y0I-1000000J0D01*\nG01*\n\
         D14*\n%TO.P,R1,1,GND*%\nX0Y0D03*\n%TO.P,R1,2,a\\u000Ab*%\nX2000000Y0D03*\n",
    );
    // The body of R1 is on the assembly drawing, beside the line that this has.
    let found = drawings(&out.board);
    let assembly = ("design-F_Fab.gbr", Some(Side::Top), "assembly".into(), 2);
    assert!(found.contains(&assembly), "{found:?}");
    assert!(!found.iter().any(|(n, ..)| n.ends_with("(bodies)")));
    assert!(has(
        &out,
        Severity::Info,
        "1 body outline(s) of parts in the component layers are drawn on the assembly drawing"
    ));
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
fn a_body_without_a_part_or_an_assembly_drawing_has_a_layer_of_its_own() {
    let body = format!("{COMPONENTS} (bodies)");
    let own = (body.as_str(), Some(Side::Top), "3D body".to_string(), 1);
    let square = "X0Y0D02*\nX1000000Y0D01*\nX0Y1000000D01*\nX0Y0D01*\n";
    // No part of the board is named R9.
    let out = components(&format!("D11*\n%TO.C,R9*%\n{square}"));
    assert!(drawings(&out.board).contains(&own));
    // Without the assembly drawing, the body of R1 stays apart as well.
    let mut files = folder("design-set");
    files.retain(|f| f.name != COMPONENTS && f.name != "design-F_Fab.gbr");
    files.push(SetFile {
        name: COMPONENTS.into(),
        bytes: component_text(&format!("D11*\n{square}")).into_bytes(),
    });
    let out = read_set_for_design("design-F_Cu.gbr", &files).unwrap();
    assert!(drawings(&out.board).contains(&own));
    assert!(!has(&out, Severity::Info, "body outline(s)"));
}

/// The graphics that a file with this body adds to our design set, on an assembly drawing of the
/// bottom, and the outcome.
fn drawing(body: &str) -> (Vec<Graphic>, ReadOutcome) {
    let head =
        format!("%TF.FileFunction,AssemblyDrawing,Bot*%\n{HEAD}%ADD10C,0.2*%\n%ADD11R,1X1*%\n");
    let out = with("extra.gbr", format!("{head}{body}M02*\n"));
    let index = out.board.layers.iter().position(|l| l.name == "extra.gbr");
    let index = index.unwrap();
    let graphics = out.board.graphics.iter();
    let own = graphics.filter(|g| layer_of(g) == index).cloned().collect();
    (own, out)
}

fn lines(graphics: &[Graphic]) -> usize {
    graphics
        .iter()
        .filter(|g| matches!(g, Graphic::Path { .. }))
        .count()
}

#[test]
fn what_would_look_different_as_a_line_stays_filled() {
    // A line; a square dragged; a dot; a flash; and a line under a clear dot, whose picture is one
    // area here.
    let (found, out) = drawing(
        "D10*\nX0Y0D02*\nX5000000Y0D01*\nD11*\nX0Y5000000D02*\nX5000000Y5000000D01*\n\
         D10*\nX9000000Y0D02*\nX9000000Y0D01*\nX9000000Y5000000D03*\n\
         X0Y8000000D02*\nX5000000Y8000000D01*\n%LPC*%\nX0Y8150000D03*\n%LPD*%\n",
    );
    assert_eq!((lines(&found), found.len()), (1, 5), "{found:#?}");
    assert!(
        has(
            &out,
            Severity::Info,
            "kept as filled areas, not as lines: 1 drawn with an aperture that is not round, \
             1 dots, which end where they start, and 1 where a clear object can cut them"
        ),
        "{:#?}",
        out.notes
    );
    // A clear object before a line takes nothing from it.
    let (found, out) = drawing("%LPC*%\nD10*\nX0Y0D03*\n%LPD*%\nX0Y0D02*\nX5000000Y0D01*\n");
    assert_eq!((lines(&found), found.len()), (1, 1));
    assert!(!has(&out, Severity::Info, "kept as filled areas"));
}

#[test]
fn a_negative_drawing_and_a_pen_of_no_width() {
    let (found, out) = drawing(
        "%TF.FilePolarity,Negative*%\n%TO.C,R1*%\nD10*\nX1000000Y1000000D02*\nX5000000Y1000000D01*\n",
    );
    assert_eq!(lines(&found), 0);
    assert!(!found.is_empty());
    assert!(has(
        &out,
        Severity::Info,
        "not as lines: 1 on a layer that draws what is not there"
    ));
    assert!(has(
        &out,
        Severity::Warning,
        "1 drawing(s) of parts are combined with others"
    ));
    let (found, out) = drawing("%ADD12C,0*%\nD12*\nX0Y0D02*\nX5000000Y0D01*\n");
    assert!(found.is_empty());
    assert!(has(
        &out,
        Severity::Info,
        "1 draw(s) on the silkscreen and drawing layers with a round aperture of size zero"
    ));
}

#[test]
fn lines_join_while_they_go_on_with_one_width_and_part() {
    let (found, out) = drawing(
        "%ADD12C,0.3*%\nD10*\n%TO.C,R1*%\nX0Y0D02*\nX1000000Y0D01*\nX1000000Y1000000D01*\n\
         D12*\nX2000000Y1000000D01*\n%TO.C,U1*%\nX3000000Y1000000D01*\n\
         G75*\nG03*\nX3000000Y1000000I500000J0D01*\nG01*\n%TO.C,R9*%\nX4000000Y1000000D01*\n",
    );
    let shown: Vec<(usize, f64, Option<&str>)> = found
        .iter()
        .map(|g| match g {
            Graphic::Path {
                contour,
                width,
                owner,
                ..
            } => (contour.segments.len(), *width, owner.as_deref()),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        shown,
        [
            (2, 0.2, Some("R1")),
            (1, 0.3, Some("R1")),
            (2, 0.3, Some("U1")),
            (1, 0.3, None),
        ]
    );
    assert!(has(
        &out,
        Severity::Warning,
        "1 drawing(s) name a part that the board does not have, or has more than once, so their \
         tie to it was omitted: R9"
    ));
}

#[test]
fn a_silkscreen_has_lines_in_a_design_and_areas_in_a_package() {
    // A line of R1, one that a clear dot cuts, and a dot.
    let text = format!(
        "%TF.FileFunction,Legend,Top*%\n{HEAD}%ADD10C,0.2*%\nD10*\n%TO.C,R1*%\nX0Y0D02*\n\
         X5000000Y0D01*\nX5000000Y3000000D01*\n%TD*%\nX0Y8000000D02*\nX5000000Y8000000D01*\n\
         X9000000Y5000000D03*\n%LPC*%\nX0Y8150000D03*\nM02*\n"
    );
    let design = with("silk.gbr", text.clone());
    let own = |out: &ReadOutcome| {
        let index = out.board.layers.iter().position(|l| l.name == "silk.gbr");
        let index = index.unwrap();
        assert_eq!(out.board.layers[index].kind, LayerKind::Silkscreen);
        let graphics = out.board.graphics.iter();
        graphics
            .filter(|g| layer_of(g) == index)
            .cloned()
            .collect::<Vec<Graphic>>()
    };
    let found = own(&design);
    assert_eq!((lines(&found), found.len()), (1, 3), "{found:#?}");
    let Graphic::Path { contour, owner, .. } = &found[0] else {
        panic!("{found:?}");
    };
    assert_eq!(contour.segments.len(), 2);
    assert_eq!(owner.as_deref(), Some("R1"));
    assert!(has(
        &design,
        Severity::Info,
        "not as lines: 1 where a clear object can cut them"
    ));
    let mut files = folder("design-set");
    files.push(SetFile {
        name: "silk.gbr".into(),
        bytes: text.into_bytes(),
    });
    let package = own(&read_set("design-F_Cu.gbr", &files).unwrap());
    assert_eq!((lines(&package), package.len()), (0, 4), "{package:#?}");
}

#[test]
fn a_flash_and_a_region_belong_to_their_part() {
    let (found, _) = drawing(
        "%TO.C,R1*%\nD11*\nX0Y0D03*\nG36*\nX0Y0D02*\nX1000000Y0D01*\nX0Y1000000D01*\n\
         X0Y0D01*\nG37*\n",
    );
    assert_eq!(found.len(), 2);
    for g in &found {
        assert!(
            matches!(g, Graphic::Area { owner: Some(o), .. } if o == "R1"),
            "{g:?}"
        );
    }
}

#[test]
fn a_drawing_has_a_limit_on_its_lines() {
    // 500,010 lines that do not meet, with a pen thin enough for the limit on corners.
    let mut body = String::from("%ADD12C,0.0002*%\nD12*\n");
    for i in 0..500_010 {
        let (x, y) = (i % 1000 * 10_000, i / 1000 * 10_000);
        body.push_str(&format!("X{x}Y{y}D02*\nX{}Y{y}D01*\n", x + 5000));
    }
    let (found, out) = drawing(&body);
    // The one line of each of the set's own two drawings and its three paste openings come from
    // the same limit.
    assert!(found.len() <= 500_000 && found.len() > 499_900);
    assert!(has(
        &out,
        Severity::Dropped,
        "line(s) of the paste and drawing layers past the first 500000 were omitted"
    ));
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
                // The four sides of the rectangle are one path.
                let found = drawings(&out.board);
                let user = found.iter().find(|d| d.0.ends_with("-User_1.gbr")).unwrap();
                assert_eq!((user.3, strokes(&out.board, user.0).len()), (1, 4), "{set}");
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
