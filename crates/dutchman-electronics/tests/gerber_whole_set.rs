#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! `convert` on whole Gerber sets of our board k10-fab-set: a full KiCad export keeps its glue
//! and every drawing, and a set without any attribute gets its nets from the test netlist beside
//! it and its parts from the placement file. `crates/gerber/tests/fab-set/README.txt` gives the
//! numbers.
#![cfg(all(feature = "gerber", feature = "kicad", feature = "tscircuit"))]
#![allow(clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use board_model::{Board, CopperItem, Graphic, InputFormat, LayerKind, Point, Segment, Side};
use dutchman_board_core::Note;
use dutchman_electronics::convert;

fn fab_set(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../gerber/tests/fab-set")
        .join(name)
}

/// The board as read, the written text, and the notes of a conversion.
fn converted(entry: &str, target: &str, out: &str) -> (Board, String, Vec<Note>) {
    let folder = std::env::temp_dir().join(format!("de-whole-{out}-{}", std::process::id()));
    std::fs::remove_dir_all(&folder).ok();
    std::fs::create_dir_all(&folder).unwrap();
    let (input, written) = (fab_set(entry), folder.join(out));
    let request = convert::parse(&[
        input.to_str().unwrap(),
        "--to",
        target,
        "--out",
        written.to_str().unwrap(),
    ])
    .unwrap();
    let mut seen = None;
    let outcome = convert::run_seen(&request, &mut |made| {
        seen = Some((made.source.board.clone(), made.notes.to_vec()));
    });
    outcome.written.unwrap();
    let text = std::fs::read_to_string(&written).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();
    let (board, notes) = seen.unwrap();
    (board, text, notes)
}

fn kicad(text: &str) -> Board {
    kicad_pcb::read_for_design(text.as_bytes(), &kicad_pcb::Variables::default())
        .unwrap()
        .board
}

/// The points that say how far a segment reaches: its ends, and an arc in steps.
fn reach(segment: &Segment, points: &mut Vec<Point>) {
    match segment {
        Segment::Line { from, to } => points.extend([*from, *to]),
        Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } => {
            let sweep = segment.sweep_deg().unwrap_or(360.0);
            points.extend((0..=720).map(|i| {
                let turn = (start_deg + sweep * f64::from(i) / 720.0).to_radians();
                Point {
                    x: center.x + radius * turn.cos(),
                    y: center.y + radius * turn.sin(),
                }
            }));
        }
    }
}

/// The box around what each layer holds: its lowest and highest corners. Lines reach half their
/// width farther.
fn boxes(board: &Board) -> BTreeMap<usize, [f64; 4]> {
    let mut found: BTreeMap<usize, [f64; 4]> = BTreeMap::new();
    for graphic in &board.graphics {
        let mut points = Vec::new();
        let (layer, half) = match graphic {
            Graphic::Path {
                layer,
                contour,
                width,
                ..
            } => {
                contour.segments.iter().for_each(|s| reach(s, &mut points));
                (*layer, width / 2.0)
            }
            Graphic::Area { layer, contour, .. } => {
                contour.segments.iter().for_each(|s| reach(s, &mut points));
                (*layer, 0.0)
            }
            Graphic::Line {
                layer,
                from,
                to,
                width,
                ..
            } => {
                points.extend([*from, *to]);
                (*layer, width / 2.0)
            }
            Graphic::Arc {
                layer,
                center,
                radius,
                width,
                ..
            } => {
                for (x, y) in [(-1.0, -1.0), (1.0, 1.0)] {
                    points.push(Point {
                        x: center.x + x * radius,
                        y: center.y + y * radius,
                    });
                }
                (*layer, width / 2.0)
            }
        };
        let all = found
            .entry(layer)
            .or_insert([f64::MAX, f64::MAX, f64::MIN, f64::MIN]);
        for p in points {
            all[0] = all[0].min(p.x - half);
            all[1] = all[1].min(p.y - half);
            all[2] = all[2].max(p.x + half);
            all[3] = all[3].max(p.y + half);
        }
    }
    found
}

/// Each layer of drawings that holds something, by the name a reader of the KiCad board sees.
fn drawn(board: &Board) -> BTreeMap<String, [f64; 4]> {
    let boxes = boxes(board);
    let layers = board.layers.iter().enumerate();
    layers
        .filter(|(_, l)| l.kind == LayerKind::Other)
        .filter_map(|(i, l)| {
            let name = board.shown_names.get(&l.name).unwrap_or(&l.name);
            Some((name.clone(), *boxes.get(&i)?))
        })
        .collect()
}

/// Where the drawings of a file of the full set are in KiCad.
fn place(file: &str) -> String {
    match file {
        "k10-fab-set-F_Adhesive.gta" => "F.Adhesive",
        "k10-fab-set-B_Adhesive.gba" => "B.Adhesive",
        "k10-fab-set-F_Fab.gbr" => "F.Fab",
        "k10-fab-set-B_Fab.gbr" => "B.Fab",
        "k10-fab-set-top-pos.gbr (courtyards)" => "F.Courtyard",
        "k10-fab-set-bottom-pos.gbr (courtyards)" => "B.Courtyard",
        own => own,
    }
    .to_string()
}

#[test]
fn a_full_export_keeps_its_glue_and_every_drawing_in_kicad() {
    let (source, text, notes) = converted("full/k10-fab-set-job.gbrjob", "kicad", "full.kicad_pcb");
    let before = drawn(&source);
    let after = drawn(&kicad(&text));
    let wanted: BTreeSet<String> = before.keys().map(|name| place(name)).collect();
    assert_eq!(wanted, after.keys().cloned().collect::<BTreeSet<_>>());
    // Glue, assembly drawings, and courtyards of two sides; the drawings of KiCad's two courtyard
    // layers, of User.1 and User.Comments, and of two drill maps; and the pins of two sides.
    assert_eq!(wanted.len(), 14, "{wanted:?}");
    for (name, a) in &before {
        let b = after[&place(name)];
        for (a, b) in a.iter().zip(b) {
            assert!((a - b).abs() < 0.002, "{name}: {a} {b}");
        }
    }
    // The glue dots on top reach 0.2 mm round C1 at (110, -120) and J2 at (140, -120).
    let glue = after["F.Adhesive"];
    for (is, wanted) in glue.iter().zip([109.8, -120.2, 140.2, -109.8]) {
        assert!((is - wanted).abs() < 0.002, "{glue:?}");
    }
    // Nothing of a drawing is named as left out.
    let lost: Vec<&Note> = notes
        .iter()
        .filter(|n| n.message.contains("missing from the new file"))
        .filter(|n| n.field_paths.iter().any(|p| p.contains("graphic")))
        .collect();
    assert!(lost.is_empty(), "{lost:#?}");
}

/// A straight line: its ends, its width, and its part.
type Stroke = (Point, Point, f64, Option<String>);

/// Every straight line of the layer that shows this name, one for each piece of a path. The layer
/// has nothing else.
fn strokes(board: &Board, name: &str) -> Vec<Stroke> {
    let index = board.layers.iter().position(|l| {
        let shown = board.shown_names.get(&l.name);
        l.name == name || shown.is_some_and(|shown| shown == name)
    });
    let index = index.unwrap_or_else(|| panic!("no {name}"));
    let mut out = Vec::new();
    for graphic in &board.graphics {
        match graphic {
            Graphic::Line {
                layer,
                from,
                to,
                width,
                owner,
            } if *layer == index => out.push((*from, *to, *width, owner.clone())),
            Graphic::Path {
                layer,
                contour,
                width,
                owner,
            } if *layer == index => {
                for s in &contour.segments {
                    let Segment::Line { from, to } = s else {
                        panic!("{name}: {s:?}");
                    };
                    out.push((*from, *to, *width, owner.clone()));
                }
            }
            Graphic::Arc { layer, .. } | Graphic::Area { layer, .. } => {
                assert!(*layer != index, "{name}: {graphic:?}");
            }
            _ => {}
        }
    }
    out
}

#[test]
fn the_lines_of_the_drawings_are_the_lines_of_the_board_in_kicad() {
    let (_, text, _) = converted("full/k10-fab-set-job.gbrjob", "kicad", "lines.kicad_pcb");
    let back = kicad(&text);
    let source = kicad(&std::fs::read_to_string(fab_set("k10-fab-set.kicad_pcb")).unwrap());
    let near = |a: Point, b: Point| (a.x - b.x).abs() < 0.001 && (a.y - b.y).abs() < 0.001;
    for (mine, theirs, count) in [
        ("F.Fab", "F.Fab", 16),
        ("B.Fab", "B.Fab", 8),
        ("k10-fab-set-F_Courtyard.gbr", "F.CrtYd", 16),
        ("k10-fab-set-B_Courtyard.gbr", "B.CrtYd", 8),
        ("k10-fab-set-User_1.gbr", "User.1", 4),
        ("k10-fab-set-User_Comments.gbr", "Cmts.User", 1),
        ("F.SilkS", "F.SilkS", 1),
    ] {
        let found = strokes(&back, mine);
        let mut wanted = strokes(&source, theirs);
        assert_eq!((found.len(), wanted.len()), (count, count), "{mine}");
        for (from, to, width, owner) in found {
            let same = |w: &Stroke| {
                let ends = near(from, w.0) && near(to, w.1) || near(from, w.1) && near(to, w.0);
                ends && (width - w.2).abs() < 0.001 && owner == w.3
            };
            let at = wanted.iter().position(same);
            let at = at.unwrap_or_else(|| panic!("{mine}: {from:?} {to:?} {width} {owner:?}"));
            wanted.swap_remove(at);
        }
    }
    // A line of a part is in its footprint, and one of no part is on the board.
    let count = |form: &str, layer: &str| {
        let layer = format!("(layer \"{layer}\")");
        let lines = text.lines();
        lines
            .filter(|l| l.contains(form) && l.contains(&layer))
            .count()
    };
    assert_eq!(count("(fp_line ", "F.Fab"), 16);
    assert_eq!(count("(gr_line ", "F.Fab"), 0);
    // Each glue dot is one circle that can be edited.
    assert_eq!(count("(fp_circle ", "F.Adhes"), 4);
    assert_eq!(count("(fp_circle ", "B.Adhes"), 2);
}

#[test]
fn circuit_json_keeps_the_drawings_it_can_or_names_the_layer() {
    let (source, text, notes) = converted(
        "full/k10-fab-set-job.gbrjob",
        "tscircuit",
        "full.circuit.json",
    );
    let elements: Vec<serde_json::Value> = serde_json::from_str(&text).unwrap();
    let field = |e: &serde_json::Value, name: &str| {
        let value = e.get(name).and_then(serde_json::Value::as_str);
        value.unwrap_or_default().to_string()
    };
    let of = |kind: &str| {
        elements
            .iter()
            .filter(|e| field(e, "type") == kind)
            .collect::<Vec<_>>()
    };
    let width = |e: &serde_json::Value| e.get("stroke_width").and_then(serde_json::Value::as_f64);
    assert!(text.contains("pcb_courtyard"), "no courtyard");
    // The assembly drawings: the four lines of each of six parts.
    let assembly = of("pcb_fabrication_note_path");
    assert_eq!(assembly.len(), 24);
    // The glue: two half circles for each dot, with the name of the file.
    let dots = of("pcb_note_path");
    let glue = |file: &str, side: &str| {
        let own = dots
            .iter()
            .filter(|e| field(e, "name") == file && field(e, "layer") == side);
        own.count()
    };
    assert_eq!(glue("k10-fab-set-F_Adhesive.gta", "top"), 8);
    assert_eq!(glue("k10-fab-set-B_Adhesive.gba", "bottom"), 4);
    // The silkscreen: one line from (102, 126) to (112, 126), 0.2 wide.
    let silk = of("pcb_silkscreen_line");
    assert_eq!(silk.len(), 1, "{silk:#?}");
    for (name, value) in [
        ("x1", 102.0),
        ("y1", -126.0),
        ("x2", 112.0),
        ("y2", -126.0),
        ("stroke_width", 0.2),
    ] {
        let is = silk[0].get(name).and_then(serde_json::Value::as_f64);
        assert!((is.unwrap() - value).abs() < 1e-9, "{name}: {is:?}");
    }
    for (list, pen) in [(&assembly, 0.05), (&dots, 0.2)] {
        for e in list {
            // The glue dot of D1 has a pen of 0.199999.
            assert!((width(e).unwrap() - pen).abs() < 0.001, "{e}");
            assert!(!field(e, "pcb_component_id").is_empty(), "{e}");
        }
    }
    // A file that states no side has no place in Circuit JSON, and a note counts its drawings.
    let mut without_side = 0;
    for (index, layer) in source.layers.iter().enumerate() {
        let drawings = source.graphics.iter().filter(|g| {
            let (Graphic::Path { layer, .. }
            | Graphic::Area { layer, .. }
            | Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. }) = g;
            *layer == index
        });
        let count = drawings.count();
        if layer.kind != LayerKind::Other || layer.side.is_some() || count == 0 {
            continue;
        }
        without_side += 1;
        let said = format!(
            "Layer {:?} (mechanical, side none), {count} drawing(s) in all",
            layer.name
        );
        let note = notes.iter().find(|n| n.message.starts_with(&said));
        let note = note.unwrap_or_else(|| panic!("{said}: {notes:#?}"));
        assert!(note.message.ends_with("so it is left out"), "{note:?}");
    }
    // Two drill maps, KiCad's two courtyard layers, User.1, and User.Comments.
    assert_eq!(without_side, 6);
}

/// Each pad and via: its place in 0.01 mm, its part and number, and its net.
type Terminal = ((i64, i64), Option<String>, Option<String>);

fn terminals(board: &Board) -> BTreeSet<Terminal> {
    let place = |p: &Point| ((p.x * 100.0).round() as i64, (p.y * 100.0).round() as i64);
    board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via { at, net, .. } => Some((place(at), None, net.clone())),
            CopperItem::Pad {
                at,
                net,
                owner,
                number,
                hole,
                plated,
                ..
            }
            | CopperItem::PolygonPad {
                at,
                net,
                owner,
                number,
                hole,
                plated,
                ..
            } if hole.is_none() || *plated => {
                let pin = owner
                    .as_ref()
                    .map(|o| format!("{o}.{}", number.as_deref().unwrap_or("?")));
                Some((place(at), pin, net.clone()))
            }
            _ => None,
        })
        // The netlist has `?` where a net name has a space.
        .map(|(at, pin, net)| (at, pin, net.map(|n| n.replace(' ', "?"))))
        .collect()
}

#[test]
fn a_set_without_attributes_has_its_nets_and_parts_in_kicad() {
    let (_, text, _) = converted("plain/k10-fab-set-F_Cu.gtl", "kicad", "plain.kicad_pcb");
    let back = kicad(&text);
    let source = std::fs::read(fab_set("k10-fab-set.kicad_pcb")).unwrap();
    let source = kicad_pcb::KiCad.read(&source).unwrap().board;
    // 9 surface pads, 4 plated holes with pads, and a via.
    let expected = terminals(&source);
    assert_eq!(expected.len(), 14);
    assert_eq!(terminals(&back), expected);
    for (name, value, package, bottom) in [
        ("R1", "10k", "R_0603", false),
        ("R2", "4k7", "R_0603", true),
        ("C1", "100n,_X7R", "C_0603", false),
        ("D1", "", "SOT", true),
        ("J1", "PIN", "Header", false),
        ("J2", "DC", "Jack", false),
    ] {
        let find = |board: &Board| {
            let mut parts = board.components.iter().filter(|p| p.designator == name);
            let part = parts.next().unwrap_or_else(|| panic!("no {name}")).clone();
            assert!(parts.next().is_none(), "{name} twice");
            part
        };
        let (mine, theirs) = (find(&back), find(&source));
        assert_eq!((&*mine.comment, &*mine.footprint), (value, package));
        assert!(
            (mine.at.x - theirs.at.x).abs() < 0.001 && (mine.at.y - theirs.at.y).abs() < 0.001,
            "{name}: {:?}",
            mine.at
        );
        let turn = (mine.rotation_deg - theirs.rotation_deg).rem_euclid(360.0);
        assert!(!(0.001..=359.999).contains(&turn), "{name}: {turn}");
        assert_eq!(mine.side == Side::Bottom, bottom, "{name}");
        assert_eq!(theirs.side == Side::Bottom, bottom, "{name}");
    }
}

#[test]
fn a_user_drawing_stays_inside_the_board_after_conversion() {
    let (_, text, _) = converted("full/k10-fab-set-job.gbrjob", "kicad", "outline.kicad_pcb");
    let back = kicad(&text);
    // The README gives the edge as (100, 100) to (150, 130), in Y-down
    // coordinates, and User.1 as (101, 101) to (149, 129).
    let mut points = Vec::new();
    for segment in &back.outline.outer.segments {
        reach(segment, &mut points);
    }
    let edge = points.iter().fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |[left, low, right, high], p| [left.min(p.x), low.min(p.y), right.max(p.x), high.max(p.y)],
    );
    for (actual, expected) in edge.into_iter().zip([100.0, -130.0, 150.0, -100.0]) {
        assert!((actual - expected).abs() < 0.001, "{edge:?}");
    }
    assert!(back.outline.cutouts.is_empty());
    let drawing = drawn(&back)["k10-fab-set-User_1.gbr"];
    // A line 0.1 mm wide reaches 0.05 mm past its centerline.
    for (actual, expected) in drawing.into_iter().zip([100.95, -129.05, 149.05, -100.95]) {
        assert!((actual - expected).abs() < 0.001, "{drawing:?}");
    }
}
