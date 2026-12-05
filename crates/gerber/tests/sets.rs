//! The fab outputs of our own test boards (tests/boards), read as whole sets.

#![allow(clippy::panic, clippy::type_complexity)]

use std::path::Path;

use std::collections::BTreeMap;

use board_model::{CopperItem, Hole, LayerKind, Point, ReadOutcome, Severity};
use gerber::{read_set, SetFile};

fn folder(name: &str) -> Vec<SetFile> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards")
        .join(name);
    let mut files: Vec<SetFile> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .filter_map(|e| e.ok())
        .filter(|e| e.path().is_file())
        .map(|e| SetFile {
            name: e.file_name().to_string_lossy().into_owned(),
            bytes: std::fs::read(e.path()).unwrap_or_default(),
        })
        .collect();
    files.sort_by(|a, b| a.name.cmp(&b.name));
    files
}

fn read(name: &str, entry: &str) -> ReadOutcome {
    read_files(name, entry, folder(name))
}

fn read_files(name: &str, entry: &str, files: Vec<SetFile>) -> ReadOutcome {
    read_set(entry, &files).unwrap_or_else(|e| panic!("{name}: {e}"))
}

/// Round plated drills of a set, counted by (drill, span).
fn vias(out: &ReadOutcome) -> BTreeMap<(String, Option<(usize, usize)>), usize> {
    let mut found = BTreeMap::new();
    for c in &out.board.copper {
        let value = match c {
            CopperItem::Via { drill, layers, .. } => Some((*drill, *layers)),
            CopperItem::PolygonPad {
                hole: Some(Hole::Round { diameter }),
                plated: true,
                ..
            } => Some((*diameter, None)),
            _ => None,
        };
        if let Some((drill, layers)) = value {
            *found.entry((format!("{drill:.3}"), layers)).or_insert(0) += 1;
        }
    }
    found
}

/// The holes of the set's drill pads: (centre, hole, plated).
fn pads(out: &ReadOutcome) -> Vec<(Point, Hole, bool)> {
    out.board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::PolygonPad {
                at,
                hole: Some(hole),
                plated,
                shapes,
                ..
            } if shapes.is_empty() && !(*plated && hole.is_round()) => Some((*at, *hole, *plated)),
            _ => None,
        })
        .collect()
}

fn has_note(out: &ReadOutcome, severity: Severity, text: &str) -> bool {
    out.notes
        .iter()
        .any(|n| n.severity == severity && n.message.contains(text))
}

fn count(
    found: &[(&str, Option<(usize, usize)>, usize)],
) -> BTreeMap<(String, Option<(usize, usize)>), usize> {
    found
        .iter()
        .map(|(d, span, n)| ((d.to_string(), *span), *n))
        .collect()
}

fn copper_layers(out: &ReadOutcome) -> usize {
    out.board
        .layers
        .iter()
        .filter(|l| matches!(l.kind, LayerKind::Copper | LayerKind::Plane) && l.position.is_some())
        .count()
}

#[test]
fn kicad_all_features_reads_with_its_job_file() {
    let out = read("kicad-all-features", "k10-all-features-job.gbrjob");
    assert!(
        !out.notes.iter().any(|n| n.severity != Severity::Info),
        "{:#?}",
        out.notes
    );
    assert!(has_note(&out, Severity::Info, "not read (paste"));
    assert_eq!(copper_layers(&out), 4);
    assert_eq!(out.board.layers[1].name, "In1.Cu");
    assert_eq!(out.board.layers[2].name, "In2.Cu");
    assert!((out.board.thickness.unwrap_or_default() - 1.6).abs() < 1e-3);
    assert!(out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via { tented, .. } => Some(tented),
            _ => None,
        })
        .all(|tented| *tented == [Some(true); 2]));
    // The spans of the drill files: through, blind L1-L2 and buried L2-L3.
    assert_eq!(
        vias(&out),
        count(&[
            ("0.200", Some((0, 1)), 1),
            ("0.400", None, 5),
            ("0.400", Some((0, 1)), 1),
            ("0.400", Some((1, 2)), 1),
            ("0.800", None, 3),
        ])
    );
    let unplated = pads(&out);
    assert_eq!(unplated.len(), 2);
    assert!(unplated
        .iter()
        .all(|(_, h, plated)| !plated && *h == Hole::Round { diameter: 1.0 }));
    assert_eq!(out.board.outline.cutouts.len(), 2);
}

#[test]
fn altium_all_features_reads_without_a_job_file() {
    let out = read("altium-all-features", "all-features_Copper_Signal_Top.gbr");
    assert!(
        !out.notes.iter().any(|n| n.severity != Severity::Info),
        "{:#?}",
        out.notes
    );
    assert!(has_note(&out, Severity::Info, "no job file"));
    assert!(has_note(&out, Severity::Info, ";TYPE="));
    assert!(has_note(
        &out,
        Severity::Info,
        "read only for their square holes (drill files in Gerber form): all-features_NPTH_Drill.gbr, all-features_PTH_Drill.gbr"
    ));
    assert!(!has_note(&out, Severity::Info, "rectangle at"));
    assert_eq!(copper_layers(&out), 4);
    // Every round hole of the three plated Excellon files, through (Altium writes one file per
    // span), but SQH's.
    assert_eq!(
        vias(&out),
        count(&[
            ("0.300", None, 45),
            ("0.600", None, 1),
            ("0.700", None, 1),
            ("0.800", None, 2),
            ("1.000", None, 8),
            ("3.200", None, 2),
        ])
    );
    // SQH's square hole is a round 0.7 tool in all-features-SquareHoles-Plated.TXT; the X2
    // drill file all-features_PTH_Drill.gbr flashes R,0.70000X0.70000 at its centre.
    let found = pads(&out);
    let square: Vec<_> = found
        .iter()
        .filter(|(_, h, _)| matches!(h, Hole::Square { .. }))
        .collect();
    assert_eq!(square.len(), 1, "{found:?}");
    let (at, hole, plated) = square[0];
    assert!(*plated);
    assert!(
        (at.x - 39.6).abs() < 1e-9 && (at.y - 4.9).abs() < 1e-9,
        "{at:?}"
    );
    assert_eq!(
        *hole,
        Hole::Square {
            side: 0.7,
            rotation_deg: 0.0
        }
    );
    // RND and OCT's plated slots, 0.6 wide, by G85 in all-features-SlotHoles-Plated.TXT.
    let slots: Vec<_> = found
        .iter()
        .filter(|(_, h, _)| !matches!(h, Hole::Square { .. }))
        .collect();
    assert_eq!(slots.len(), 2, "{slots:?}");
    for (at, hole, plated) in &slots {
        assert!(*plated, "{at:?}");
        assert!(
            matches!(hole, Hole::Slot { width, .. } if (width - 0.6).abs() < 1e-9),
            "{at:?}: {hole:?}"
        );
    }
    assert_eq!(out.board.outline.outer.segments.len(), 8);
    assert_eq!(out.board.outline.cutouts.len(), 1);
}

/// all-features with its X2 drill file changed by `edit`: SQH's hole stays round, with a note
/// naming the flash's position, `flash` (as the note gives it).
fn altium_sqh_stays_round(flash: &str, edit: impl Fn(String) -> String) {
    let files: Vec<SetFile> = folder("altium-all-features")
        .into_iter()
        .map(|f| {
            if f.name == "all-features_PTH_Drill.gbr" {
                let text = String::from_utf8(f.bytes).unwrap_or_default();
                let changed = edit(text.clone());
                assert_ne!(changed, text);
                SetFile {
                    name: f.name,
                    bytes: changed.into_bytes(),
                }
            } else {
                f
            }
        })
        .collect();
    let out = read_files(
        "altium-all-features",
        "all-features_Copper_Signal_Top.gbr",
        files,
    );
    assert!(
        !pads(&out)
            .iter()
            .any(|(_, h, _)| matches!(h, Hole::Square { .. })),
        "{:?}",
        pads(&out)
    );
    assert_eq!(vias(&out).get(&("0.700".to_string(), None)), Some(&2));
    assert!(
        has_note(&out, Severity::Info, &format!("at {flash} mm matches no")),
        "{:#?}",
        out.notes
    );
}

#[test]
fn a_square_flash_of_another_size_leaves_the_hole_round() {
    altium_sqh_stays_round("(39.6000, 4.9000)", |t| {
        t.replace("%ADD80R,0.70000X0.70000*%", "%ADD80R,0.80000X0.80000*%")
    });
}

#[test]
fn a_square_flash_elsewhere_leaves_the_hole_round() {
    // The flash moved 0.001 mm, ten times the files' coarser step (0.0001 mm in the drill file).
    altium_sqh_stays_round("(39.6010, 4.9000)", |t| {
        t.replace("X3960000Y490000D02*", "X3960100Y490000D02*")
    });
}

#[test]
fn a_square_flash_of_the_other_plating_leaves_the_hole_round() {
    altium_sqh_stays_round("(39.6000, 4.9000)", |t| {
        t.replace(
            "%TF.FileFunction,Plated,1,4,PTH,Drill*%",
            "%TF.FileFunction,NonPlated,1,4,NPTH,Drill*%",
        )
    });
}

#[test]
fn a_set_without_x2_drill_files_says_square_holes_read_round() {
    let files: Vec<SetFile> = folder("altium-all-features")
        .into_iter()
        .filter(|f| !f.name.ends_with("_Drill.gbr"))
        .collect();
    let out = read_files(
        "altium-all-features",
        "all-features_Copper_Signal_Top.gbr",
        files,
    );
    assert_eq!(vias(&out).get(&("0.700".to_string(), None)), Some(&2));
    assert!(has_note(
        &out,
        Severity::Info,
        "no drill file in Gerber form"
    ));
}

/// The 9 slots of kicad-oval-drills/README.txt: (from, to, width, plated).
const SLOTS: [((f64, f64), (f64, f64), f64, bool); 9] = [
    ((109.4, -110.0), (110.6, -110.0), 0.8, true),
    ((118.0, -109.4), (118.0, -110.6), 0.8, true),
    ((125.48, -110.3), (126.52, -109.7), 0.8, true),
    ((133.6, -110.0), (134.4, -110.0), 0.8, true),
    ((110.0, -118.4), (110.0, -117.6), 0.8, true),
    ((140.3, -110.0), (141.7, -110.0), 1.0, false),
    ((128.984, -124.3), (127.944, -123.7), 0.8, true),
    ((121.236, -120.52), (121.836, -119.48), 0.8, true),
    ((122.846, -126.53), (122.154, -126.13), 0.8, true),
];

fn check_slots(out: &ReadOutcome) {
    let found = pads(out);
    assert_eq!(found.len(), SLOTS.len(), "{found:?}");
    for (from, to, width, plated) in SLOTS {
        let at = Point {
            x: (from.0 + to.0) / 2.0,
            y: (from.1 + to.1) / 2.0,
        };
        let along = (to.0 - from.0).hypot(to.1 - from.1);
        let turn = (to.1 - from.1).atan2(to.0 - from.0).to_degrees();
        let hit = found
            .iter()
            .find(|(p, _, _)| (p.x - at.x).hypot(p.y - at.y) < 1e-6);
        let Some((_, hole, is_plated)) = hit else {
            panic!("no slot at {at:?}: {found:?}");
        };
        assert_eq!(*is_plated, plated, "{at:?}");
        let Hole::Slot {
            width: w,
            length,
            rotation_deg,
        } = *hole
        else {
            panic!("{at:?} is {hole:?}");
        };
        assert!((w - width).abs() < 1e-9, "{at:?}: width {w}");
        assert!(
            (length - (along + width)).abs() < 1e-6,
            "{at:?}: length {length}"
        );
        // A slot turned half a turn is the same slot.
        let off = (rotation_deg - turn).rem_euclid(180.0);
        assert!(
            off.min(180.0 - off) < 1e-6,
            "{at:?}: turned {rotation_deg}, not {turn}"
        );
    }
    assert!(vias(out).is_empty());
}

#[test]
fn kicad_oval_drills_give_every_slot() {
    check_slots(&read("kicad-oval-drills", "k10-oval-drills-job.gbrjob"));
}

#[test]
fn routed_slots_are_the_same_slots() {
    // The Gerbers with the drill files KiCad wrote with `--excellon-oval-format route`.
    let mut files: Vec<SetFile> = folder("kicad-oval-drills")
        .into_iter()
        .filter(|f| !f.name.ends_with(".drl"))
        .collect();
    files.extend(folder("kicad-oval-drills/route"));
    let out = read_files("kicad-oval-drills", "k10-oval-drills-job.gbrjob", files);
    check_slots(&out);
}

// Original hand-written CC0 Excellon snippet; the profile/layers are our CC0 fixture.
#[test]
fn a_through_via_drill_is_a_via_and_a_component_drill_a_pad() {
    let mut files = folder("kicad-oval-drills");
    files.retain(|f| !f.name.ends_with(".drl"));
    files.push(SetFile { name: "mixed.drl".into(), bytes: b"M48\n; #@! TF.FileFunction,MixedPlating,1,2\nMETRIC\n; #@! TA.AperFunction,Plated,PTH,ViaDrill\nT1C0.4\n; #@! TA.AperFunction,Plated,PTH,ComponentDrill\nT2C0.8\n%\nT1\nX110.0Y-110.0\nT2\nX120.0Y-110.0\nM30\n".to_vec() });
    let out = read_files("vias", "k10-oval-drills-job.gbrjob", files);
    let drilled: Vec<(bool, f64)> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                drill,
                layers: None,
                tented: [Some(true), Some(true)],
                ..
            } => Some((true, *drill)),
            CopperItem::PolygonPad {
                hole: Some(Hole::Round { diameter }),
                plated: true,
                ..
            } => Some((false, *diameter)),
            _ => None,
        })
        .collect();
    assert_eq!(drilled, vec![(true, 0.4), (false, 0.8)]);
}

// Original hand-written CC0 Excellon snippets; the profile/layers are our CC0 fixture.
#[test]
fn mixed_drill_tools_reach_the_board_and_unknown_tools_are_not_guessed() {
    let mut files = folder("kicad-oval-drills");
    files.retain(|f| !f.name.ends_with(".drl"));
    files.push(SetFile { name: "mixed.drl".into(), bytes: b"M48\n; #@! TF.FileFunction,MixedPlating,1,2\nMETRIC\n; #@! TA.AperFunction,Plated,PTH,ComponentDrill\nT1C0.8\n; #@! TA.AperFunction,NonPlated,NPTH,ComponentDrill\nT2C0.8\n; #@! TD\nT3C0.8\n%\nT1\nX109.0Y-110.0G85X111.0Y-110.0\nT2\nX119.0Y-110.0G85X121.0Y-110.0\nT3\nX125.0Y-110.0\nM30\n".to_vec() });
    let entry = files
        .iter()
        .find(|f| f.name.ends_with(".gbrjob"))
        .expect("job")
        .name
        .clone();
    let out = read_files("mixed", &entry, files);
    let holes = pads(&out);
    assert_eq!(holes.len(), 2);
    for (at, hole, _) in &holes {
        assert!((at.y + 110.0).abs() < 0.001);
        assert!((at.x - 110.0).abs() < 0.001 || (at.x - 120.0).abs() < 0.001);
        assert_eq!(
            *hole,
            Hole::Slot {
                width: 0.8,
                length: 2.8,
                rotation_deg: 0.0
            }
        );
    }
    assert!(holes.iter().any(|(_, _, plated)| *plated));
    assert!(holes.iter().any(|(_, _, plated)| !plated));
    assert!(has_note(&out, Severity::Warning, "its tool does not say"));
}
