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

#[test]
fn circuit_json_keeps_the_drawings_it_can_or_names_the_layer() {
    let (source, text, notes) = converted(
        "full/k10-fab-set-job.gbrjob",
        "tscircuit",
        "full.circuit.json",
    );
    // Courtyards of parts and assembly drawings have elements of their own; a note names every
    // other layer, whose filled shapes Circuit JSON cannot hold.
    assert!(text.contains("pcb_courtyard"), "no courtyard");
    assert!(text.contains("pcb_fabrication_note"), "no drawing");
    for name in drawn(&source).keys() {
        let named = notes.iter().any(|n| n.message.contains(name.as_str()));
        let kept = name.ends_with("(courtyards)") || name.ends_with("_Fab.gbr");
        assert!(named || kept, "{name}: {notes:#?}");
    }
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
