//! The fab outputs of our own test boards (tests/boards), read as whole sets.

#![allow(clippy::panic, clippy::type_complexity)]

use std::path::Path;

use std::collections::BTreeMap;
use std::f64::consts::PI;

use board_model::{
    Contour, CopperItem, Hole, LayerKind, Point, ReadOutcome, Segment, Severity, Side,
};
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

#[test]
fn cc0_sets_pin_copper_connectivity() {
    let mut findings = Vec::new();
    for (name, entry, drills) in [
        (
            "altium-all-features",
            "all-features_Copper_Signal_Top.gbr",
            None,
        ),
        ("kicad-all-features", "k10-all-features-job.gbrjob", None),
        (
            "kicad-all-features-plain",
            "k10-all-features-F_Cu.gtl",
            None,
        ),
        (
            "kicad-all-features-plain",
            "k10-all-features-F_Cu.gtl",
            Some("kicad-all-features-separate-drills"),
        ),
        ("kicad-oval-drills", "k10-oval-drills-job.gbrjob", None),
        (
            "kicad-oval-drills",
            "k10-oval-drills-job.gbrjob",
            Some("kicad-oval-drills/route"),
        ),
    ] {
        let mut files = folder(name);
        if let Some(drills) = drills {
            files.retain(|f| !f.name.ends_with(".drl"));
            files.extend(
                folder(drills)
                    .into_iter()
                    .filter(|f| f.name.ends_with(".drl")),
            );
        }
        let out = read_files(name, entry, files);
        let (result, notes) = board_model::connectivity::check(&out.board);
        // Zero is the regression target, pending verification against these exports.
        // Missing net attributes (the plain export and N/C pads) cannot prove isolation.
        if !result.complete || !result.shorts.is_empty() || !result.isolated.is_empty() {
            findings.push(format!(
                "{name} ({drills:?}): complete={}, shorts={:?}, isolated={:?}, notes={notes:?}",
                result.complete, result.shorts, result.isolated,
            ));
        }
    }
    assert!(findings.is_empty(), "{}", findings.join("\n"));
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

/// The holes of the set's pads, with or without lands, but the round plated ones ([`vias`]
/// counts those): (center, hole, plated).
fn pads(out: &ReadOutcome) -> Vec<(Point, Hole, bool)> {
    out.board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::PolygonPad {
                at,
                hole: Some(hole),
                plated,
                ..
            } if !(*plated && hole.is_round()) => Some((*at, *hole, *plated)),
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
fn kicad_front_copper_counts_the_attributes_it_does_not_use() {
    // Counted in k10-all-features-F_Cu.gtl by hand: the aperture functions ComponentPad,
    // Conductor, NonConductor, and ViaPad twice each (Conductor and NonConductor once on an
    // aperture and once on a region). SMDPad is used, .N and .P are read,
    // and the bookkeeping attributes CreationDate and SameCoordinates get no note.
    let out = read("kicad-all-features", "k10-all-features-job.gbrjob");
    assert!(has_note(
        &out,
        Severity::Info,
        "k10-all-features-F_Cu.gtl: attributes with no place in the board model were not used: \
         TA.AperFunction,ComponentPad (2), TA.AperFunction,Conductor (2), \
         TA.AperFunction,NonConductor (2), TA.AperFunction,ViaPad (2)"
        ),
        "{:?}",
        out.notes
            .iter()
            .filter(|n| n.message.contains("F_Cu.gtl"))
            .collect::<Vec<_>>()
    );
}

#[test]
fn kicad_all_features_reads_with_its_job_file() {
    let out = read("kicad-all-features", "k10-all-features-job.gbrjob");
    assert!(
        !out.notes.iter().any(|n| n.severity != Severity::Info),
        "{:#?}",
        out.notes
    );
    assert!(has_note(&out, Severity::Info, "omitted (paste"));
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
    // drill file all-features_PTH_Drill.gbr flashes R,0.70000X0.70000 at its center.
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

/// The parts of a set: (designator, footprint, x, y, rotation, side, value).
fn parts(out: &ReadOutcome) -> Vec<(String, String, f64, f64, f64, Side, String)> {
    let mut found: Vec<_> = out
        .board
        .components
        .iter()
        .map(|p| {
            assert!(p.fitted && p.models.is_empty() && !p.models_hidden, "{p:?}");
            (
                p.designator.clone(),
                p.footprint.clone(),
                p.at.x,
                p.at.y,
                p.rotation_deg,
                p.side,
                p.comment.clone(),
            )
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    found
}

/// The pads a set gave its parts, by owner: (owner, copper layer index, center).
fn owned_pads(out: &ReadOutcome) -> Vec<(String, usize, Point)> {
    out.board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::PolygonPad {
                owner: Some(o),
                layer,
                at,
                ..
            } => Some((o.clone(), *layer, *at)),
            _ => None,
        })
        .collect()
}

fn same_parts(
    found: &[(String, String, f64, f64, f64, Side, String)],
    expected: &[(&str, &str, f64, f64, f64, Side, &str)],
) {
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (f, e) in found.iter().zip(expected) {
        assert_eq!(
            (f.0.as_str(), f.1.as_str(), f.5, f.6.as_str()),
            (e.0, e.1, e.5, e.6)
        );
        assert!(
            (f.2 - e.2).abs() < 1e-3 && (f.3 - e.3).abs() < 1e-3 && (f.4 - e.4).abs() < 1e-9,
            "{f:?} is not {e:?}"
        );
    }
}

#[test]
fn kicad_component_layers_place_every_part() {
    // k10-all-features (its README.txt): R2 is on the bottom, turned 90; KiCad wrote its
    // `.CRot` as -90 (zero flipped along X), which is 90 in the board model.
    let out = read("kicad-all-features", "k10-all-features-job.gbrjob");
    same_parts(
        &parts(&out),
        &[
            ("J1", "Pin", 115.0, -128.0, 0.0, Side::Top, "PIN"),
            ("R1", "R_0603", 115.0, -158.0, 0.0, Side::Top, "10k"),
            ("R2", "R_0603", 135.0, -158.0, 90.0, Side::Bottom, "1k"),
            // R3 is do-not-populate on the board; a component layer lists it as a part.
            ("R3", "R_0603", 170.0, -164.0, 0.0, Side::Top, "4k7"),
            ("U1", "Shapes", 130.0, -108.0, 0.0, Side::Top, "SHAPES"),
            ("U3", "Zone", 180.0, -150.0, 0.0, Side::Top, "ZONE"),
            ("U4", "Stack", 155.0, -164.0, 0.0, Side::Top, "STACK"),
        ],
    );
    assert!(out.board.components.iter().all(|p| p.height.is_none()));
    assert!(
        !out.notes.iter().any(|n| n.severity != Severity::Info),
        "{:#?}",
        out.notes
    );
    assert!(has_note(&out, Severity::Info, "placed 7 part(s)"));
    // KiCad's library name and mount type, one note each, counted.
    assert!(has_note(
        &out,
        Severity::Info,
        ".CLbN on 7 part(s) was omitted"
    ));
    assert!(has_note(
        &out,
        Severity::Info,
        ".CMnt on 7 part(s) was omitted"
    ));
    // The SMD pads of the parts (`.P` on F.Cu and B.Cu) are theirs: U1's 8, R1's and R3's on
    // L1 (index 0) and R2's on L4 (index 3). So are the through-hole pads of J1, U1 (pad 9),
    // and U4, on the layer of all copper (index 4).
    let pads = owned_pads(&out);
    let count = |who: &str, layer: usize| {
        pads.iter()
            .filter(|(o, l, _)| o == who && *l == layer)
            .count()
    };
    assert_eq!(
        (
            count("U1", 0),
            count("R1", 0),
            count("R3", 0),
            count("R2", 3)
        ),
        (8, 2, 2, 2)
    );
    assert_eq!((count("J1", 4), count("U1", 4), count("U4", 4)), (1, 1, 1));
    assert_eq!(pads.len(), 17);
    assert!(!has_note(&out, Severity::Info, "get no standard body"));
    assert!(pads
        .iter()
        .any(|(o, _, at)| o == "R2" && (at.x - 135.0).abs() < 1e-9 && (at.y + 158.8).abs() < 1e-9));
}

#[test]
fn kicad_bottom_rotation_is_turned_half_a_turn() {
    // k10-oval-drills: U2 is on the bottom, turned 150; KiCad wrote `.CRot,-30`.
    let out = read("kicad-oval-drills", "k10-oval-drills-job.gbrjob");
    same_parts(
        &parts(&out),
        &[
            ("U1", "Slots", 125.0, -110.0, 0.0, Side::Top, ""),
            ("U2", "Slots", 125.0, -122.0, 150.0, Side::Bottom, ""),
        ],
    );
}

#[test]
fn a_set_without_component_layers_makes_its_parts_from_the_pad_attributes() {
    let files: Vec<SetFile> = folder("kicad-all-features")
        .into_iter()
        .filter(|f| !f.name.ends_with("-pos.gbr"))
        .collect();
    let out = read_files("kicad-all-features", "k10-all-features-job.gbrjob", files);
    let with = read("kicad-all-features", "k10-all-features-job.gbrjob");
    for name in ["R1", "R2", "R3"] {
        let made = out.board.components.iter().find(|c| c.designator == name);
        let given = with.board.components.iter().find(|c| c.designator == name);
        let (made, given) = (made.expect(name), given.expect(name));
        assert_eq!(made.side, given.side, "{name}");
        // Two pads about the part's origin: their middle is its place.
        assert!((made.at.x - given.at.x).abs() < 1e-3, "{name}");
        assert!((made.at.y - given.at.y).abs() < 1e-3, "{name}");
        assert!(made.footprint.is_empty() && made.rotation_deg == 0.0);
    }
    assert!(!owned_pads(&out).is_empty());
    assert!(has_note(&out, Severity::Info, "no component layer:"));
    assert_eq!(out.board.outline, with.board.outline);
    assert_eq!(out.board.mask_openings, with.board.mask_openings);
    assert_eq!(out.board.graphics, with.board.graphics);
}

/// Original hand-written CC0 geometry, in mm: two SMD flashes at (2, 2) and (8, 2) joined by a
/// draw, a third at (2, 8) alone, lettering-like copper at (8, 8) with no mask opening, and a
/// mask that opens over the three pads. No file states an attribute; the names give the roles.
fn hand_set(drill: Option<&str>) -> Vec<SetFile> {
    let head = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\n%ADD11C,0.2*%\n";
    let pads = "D10*\nX2000000Y2000000D03*\nX8000000Y2000000D03*\nX2000000Y8000000D03*\n";
    let file = |name: &str, body: String| SetFile {
        name: name.into(),
        bytes: format!("{head}{body}M02*\n").into_bytes(),
    };
    let mut files = vec![
        file(
            "b.gtl",
            format!(
                "{pads}D11*\nX2000000Y2000000D02*\nG01*\nX8000000Y2000000D01*\n\
                 X8000000Y8000000D02*\nX9000000Y8000000D01*\n"
            ),
        ),
        file("b.gts", pads.to_string()),
    ];
    if let Some(body) = drill {
        files.push(SetFile {
            name: "b-PTH.drl".into(),
            bytes: format!("M48\nMETRIC\nT1C0.4\n%\nT1\n{body}M30\n").into_bytes(),
        });
    }
    files
}

/// The net of each pad of no part, by its place.
fn bare_pads(out: &ReadOutcome) -> Vec<((f64, f64), Option<String>)> {
    let mut found: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::PolygonPad {
                at,
                net,
                shapes,
                owner: None,
                hole: None,
                ..
            } if !shapes.is_empty() => Some(((at.x, at.y), net.clone())),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.0 .0.total_cmp(&b.0 .0).then(a.0 .1.total_cmp(&b.0 .1)));
    found
}

#[test]
fn flashes_under_mask_openings_are_pads_and_touching_copper_is_one_net() {
    let out = read_files("hand", "b.gtl", hand_set(None));
    let pads = bare_pads(&out);
    let places: Vec<_> = pads.iter().map(|p| p.0).collect();
    assert_eq!(places, [(2.0, 2.0), (2.0, 8.0), (8.0, 2.0)]);
    assert_eq!(pads[0].1, pads[2].1);
    assert_ne!(pads[0].1, pads[1].1);
    assert!(pads.iter().all(|p| p.1.is_some()));
    // The copper no pad touches has no net.
    assert!(out
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Region { net: None, .. })));
    assert!(has_note(
        &out,
        Severity::Info,
        "3 flash(es) under a solder mask"
    ));
    assert!(has_note(&out, Severity::Info, "2 net(s), named Net-1"));
    let (result, notes) = board_model::connectivity::check(&out.board);
    assert!(
        result.complete && result.shorts.is_empty() && result.isolated.is_empty(),
        "{notes:?}"
    );
}

#[test]
fn a_drilled_flash_is_no_smd_pad() {
    let out = read_files("hand", "b.gtl", hand_set(Some("X2.0Y8.0\n")));
    let places: Vec<_> = bare_pads(&out).iter().map(|p| p.0).collect();
    assert_eq!(places, [(2.0, 2.0), (8.0, 2.0)]);
    // It is the land of a through-hole pad.
    assert!(out.board.copper.iter().any(|c| matches!(
        c,
        CopperItem::PolygonPad { at, hole: Some(_), shapes, .. }
            if (at.x, at.y) == (2.0, 8.0) && shapes.len() == 1
    )));
    assert!(has_note(&out, Severity::Info, "2 net(s), named Net-1"));
}

/// The area a closed contour of lines and arcs encloses.
fn area(contour: &Contour) -> f64 {
    let mut twice = 0.0;
    for segment in &contour.segments {
        match *segment {
            Segment::Line { from, to } => twice += from.x * to.y - to.x * from.y,
            Segment::Arc {
                center,
                radius,
                start_deg,
                clockwise,
                ..
            } => {
                let sweep = segment.sweep_deg().unwrap_or(360.0).abs().to_radians();
                let sweep = if clockwise { -sweep } else { sweep };
                let a = start_deg.to_radians();
                let b = a + sweep;
                twice += center.x * radius * (b.sin() - a.sin())
                    - center.y * radius * (b.cos() - a.cos())
                    + radius * radius * sweep;
            }
        }
    }
    (twice / 2.0).abs()
}

/// Original hand-written CC0 geometry, in mm: five plated holes of 0.4 along y = 2. At x = 2
/// J1's pad, square on top and round below; at 6 a `ViaPad`; at 10 a plain round land the mask
/// opens; at 14 one it does not; at 18 a drawn square. No two lands overlap.
fn lands_set() -> Vec<SetFile> {
    let file = |name: &str, body: String| SetFile {
        name: name.into(),
        bytes: body.into_bytes(),
    };
    let copper = |first: &str| {
        format!(
            "%FSLAX46Y46*%\n%MOMM*%\n%TA.AperFunction,ComponentPad*%\n%ADD10{first}*%\n%TD*%\n\
             %TA.AperFunction,ViaPad*%\n%ADD11C,1*%\n%TD*%\n%ADD12C,1.6*%\nG01*\nD10*\n\
             %TO.P,J1,1*%\n%TO.N,A*%\nX2000000Y2000000D03*\n%TD*%\nD11*\nX6000000Y2000000D03*\n\
             D12*\nX10000000Y2000000D03*\nX14000000Y2000000D03*\nG36*\nX17000000Y1000000D02*\n\
             X19000000Y1000000D01*\nX19000000Y3000000D01*\nX17000000Y3000000D01*\n\
             X17000000Y1000000D01*\nG37*\nM02*\n"
        )
    };
    let mask = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,2.2*%\nD10*\nX2000000Y2000000D03*\n\
                X10000000Y2000000D03*\nM02*\n";
    vec![
        file("b.gtl", copper("R,2X2")),
        file("b.gbl", copper("C,1.8")),
        file("b.gts", mask.into()),
        file("b.gbs", mask.into()),
        file(
            "b-PTH.drl",
            "M48\nMETRIC\nT1C0.4\n%\nT1\nX2.0Y2.0\nX6.0Y2.0\nX10.0Y2.0\nX14.0Y2.0\n\
             X18.0Y2.0\nM30\n"
                .into(),
        ),
    ]
}

#[test]
fn flashed_lands_make_through_hole_pads_and_via_rings_and_draw_nothing_twice() {
    let out = read_files("hand", "b.gtl", lands_set());
    let pads: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::PolygonPad {
                at,
                shapes,
                bottom,
                owner,
                number,
                net,
                hole: Some(_),
                ..
            } => Some((at.x, shapes, bottom, owner, number, net)),
            _ => None,
        })
        .collect();
    let places: Vec<_> = pads.iter().map(|p| (p.0, p.1.len())).collect();
    assert_eq!(places, [(2.0, 1), (10.0, 1), (18.0, 0)]);
    let (_, shapes, bottom, owner, number, net) = pads[0];
    assert_eq!(
        (owner.as_deref(), number.as_deref(), net.as_deref()),
        (Some("J1"), Some("1"), Some("A"))
    );
    assert!((area(&shapes[0]) - 4.0).abs() < 1e-6);
    let back = bottom.as_ref().map(|s| area(&s[0])).unwrap_or_default();
    assert!((back - PI * 0.81).abs() < 1e-6, "{back}");
    assert!(pads[1].2.is_none());
    let vias: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                at,
                diameter,
                drill,
                ..
            } => Some((at.x, *diameter, *drill)),
            _ => None,
        })
        .collect();
    assert_eq!(vias, [(6.0, 1.0, 0.4), (14.0, 1.6, 0.4)]);
    assert!(out.board.components.iter().any(|c| c.designator == "J1"));

    // Each layer's copper is the area its file draws: the regions, the pads' faces, and the
    // vias' rings, none of them overlapping.
    let vias_area: f64 = vias.iter().map(|v| PI * v.1 * v.1 / 4.0).sum();
    for (layer, face) in [(0, false), (1, true)] {
        let mut total = vias_area;
        for item in &out.board.copper {
            match item {
                CopperItem::Region {
                    layer: l,
                    contour,
                    holes,
                    ..
                } if *l == layer => {
                    total += area(contour) - holes.iter().map(area).sum::<f64>();
                }
                CopperItem::PolygonPad { shapes, bottom, .. } => {
                    let shapes = match bottom {
                        Some(b) if face => b,
                        _ => shapes,
                    };
                    total += shapes.iter().map(area).sum::<f64>();
                }
                _ => {}
            }
        }
        let first = if face { PI * 0.81 } else { 4.0 };
        // The land at x = 2, the ViaPad, two 1.6 lands, and the drawn square.
        let drawn = first + PI * 0.25 + 2.0 * PI * 0.64 + 4.0;
        assert!((total - drawn).abs() < 1e-3, "{layer}: {total} {drawn}");
    }
}

#[test]
fn a_set_whose_layers_cannot_be_told_says_what_to_rename() {
    let mut files = hand_set(None);
    for (f, name) in files.iter_mut().zip(["one.gbr", "two.gbr"]) {
        f.name = name.into();
    }
    let error = read_set("one.gbr", &files)
        .expect_err("no roles")
        .to_string();
    assert!(
        error.contains("one.gbr") && error.contains("two.gbr") && error.contains(".gtl"),
        "{error}"
    );
}

/// The kicad-all-features set with each file changed by `edit` (given its name).
fn edited(edit: impl Fn(&str, String) -> String) -> ReadOutcome {
    let files: Vec<SetFile> = folder("kicad-all-features")
        .into_iter()
        .map(|mut f| {
            f.bytes = edit(&f.name, String::from_utf8(f.bytes).unwrap_or_default()).into_bytes();
            f
        })
        .collect();
    read_files("kicad-all-features", "k10-all-features-job.gbrjob", files)
}

/// The kicad-all-features set with its top component layer changed by `edit`.
fn edited_top(edit: impl Fn(String) -> String) -> ReadOutcome {
    edited(|name, text| {
        if name == "k10-all-features-top-pos.gbr" {
            edit(text)
        } else {
            text
        }
    })
}

#[test]
fn heights_and_odd_attributes() {
    let out = edited_top(|t| {
        t.replace(
            "%TO.CRot,0*%\r\nX115000000Y-158000000D03*",
            "%TO.CHgt,0.8*%\r\n%TO.CRot,0*%\r\nX115000000Y-158000000D03*",
        )
        // U4: a value with an escaped comma, and a manufacturer.
        .replace(
            "%TO.CVal,STACK*%",
            "%TO.CVal,1\\u002C5k*%\r\n%TO.CMfr,Acme*%",
        )
        // U3: no rotation and a height that is not one; J1: a rotation that is not one.
        .replace(
            "%TO.CRot,0*%\r\nX180000000Y-150000000D03*",
            "%TO.CHgt,-1*%\r\nX180000000Y-150000000D03*",
        )
        .replace(
            "%TO.CRot,0*%\r\nX115000000Y-128000000D03*",
            "%TO.CRot,abc*%\r\nX115000000Y-128000000D03*",
        )
    });
    let part = |d: &str| {
        out.board
            .components
            .iter()
            .find(|p| p.designator == d)
            .unwrap_or_else(|| panic!("{d}"))
    };
    assert_eq!(part("R1").height, Some(0.8));
    assert_eq!(part("U4").comment, "1,5k");
    assert_eq!(part("U3").height, None);
    assert_eq!(part("U3").rotation_deg, 0.0);
    assert_eq!(part("J1").rotation_deg, 0.0);
    assert!(has_note(
        &out,
        Severity::Info,
        "1 part(s) have their height from .CHgt"
    ));
    assert!(has_note(
        &out,
        Severity::Info,
        ".CMfr on 1 part(s) was omitted"
    ));
    assert!(has_note(
        &out,
        Severity::Warning,
        "without a .CRot, placed at 0 degrees: U3"
    ));
    assert!(has_note(
        &out,
        Severity::Warning,
        "is not a decimal, placed at 0 degrees: J1 (abc)"
    ));
    assert!(has_note(
        &out,
        Severity::Warning,
        "read without a height: U3 (-1)"
    ));
}

#[test]
fn a_part_without_a_designator_is_left_out_and_twins_are_named() {
    let out = edited_top(|t| {
        t.replace("%TO.C,J1*%\r\n", "")
            .replace("%TO.C,U3*%", "%TO.C,R1*%")
    });
    let designators: Vec<&str> = out
        .board
        .components
        .iter()
        .map(|p| p.designator.as_str())
        .collect();
    assert_eq!(designators, ["R2", "U1", "U4", "R1", "R1", "R3"]);
    assert!(has_note(
        &out,
        Severity::Warning,
        "1 ComponentMain flash(es) without a .C (reference designator) were omitted: \
         k10-all-features-top-pos.gbr at (115.0000, -128.0000)"
    ));
    assert!(has_note(
        &out,
        Severity::Warning,
        "more than one part, all placed"
    ));
    assert!(has_note(&out, Severity::Warning, "R1 (2 parts)"));
}

#[test]
fn hostile_component_layers_are_not_a_panic() {
    for edit in [
        "%TO.C,\\u00*%",
        "%TO.C,\\uD800*%",
        "%TO.CRot,1e999*%",
        "%TO.CHgt,99999*%",
        "%TD.NoSuchAttribute*%",
        "%TO*%",
    ] {
        let out = edited_top(|t| t.replace("%TO.CMnt,Other*%", edit));
        assert_eq!(out.board.components.len(), 7, "{edit}");
    }
    // A ComponentMain flash in a step and repeat is not a part.
    let out = edited_top(|t| {
        t.replace(
            "%TO.CRot,0*%\r\nX130000000Y-108000000D03*",
            "%TO.CRot,0*%\r\n%SRX2Y1I1J1*%\r\nX130000000Y-108000000D03*\r\n%SR*%",
        )
    });
    assert_eq!(out.board.components.len(), 6);
    assert!(has_note(
        &out,
        Severity::Warning,
        "ComponentMain flash(es) were omitted"
    ));
}

#[test]
fn an_embedded_component_layer_is_left_out() {
    let out = edited_top(|t| t.replace("Component,L1,Top", "Component,L2,Top"));
    // Only R2, from the bottom layer.
    assert_eq!(out.board.components.len(), 1);
    assert!(has_note(
        &out,
        Severity::Dropped,
        "k10-all-features-top-pos.gbr: its parts sit on the top of copper layer L2, inside the \
         board (embedded components)"
    ));
    assert_eq!(owned_pads(&out).len(), 2);
}

#[test]
fn an_outer_and_an_embedded_component_layer_on_one_side() {
    // The top component layer, and a copy of it for the top of copper layer L3 (inside the
    // four-layer board): two layers on the top side, not two boards.
    let mut files = folder("kicad-all-features");
    let top = files
        .iter()
        .find(|f| f.name == "k10-all-features-top-pos.gbr")
        .map(|f| String::from_utf8_lossy(&f.bytes).into_owned())
        .unwrap_or_default();
    files.push(SetFile {
        name: "k10-all-features-in2-pos.gbr".into(),
        bytes: top
            .replace("Component,L1,Top", "Component,L3,Top")
            .into_bytes(),
    });
    let out = read_files("kicad-all-features", "k10-all-features-job.gbrjob", files);
    assert_eq!(out.board.components.len(), 7);
    assert!(has_note(
        &out,
        Severity::Dropped,
        "k10-all-features-in2-pos.gbr: its parts sit on the top of copper layer L3, inside the \
         board (embedded components)"
    ));
    assert_eq!(owned_pads(&out).len(), 17);
}

#[test]
fn a_clear_object_over_one_pad_leaves_the_part_without_pads() {
    // A clear flash over R1's pad 1, after it (KiCad's 0.8 mm via pad aperture).
    let out = edited(|name, text| {
        if name == "k10-all-features-F_Cu.gtl" {
            text.replace(
                "M02*",
                "%LPC*%\r\nD22*\r\nX114200000Y-158000000D03*\r\nM02*",
            )
        } else {
            text
        }
    });
    let pads = owned_pads(&out);
    assert!(!pads.iter().any(|(o, _, _)| o == "R1"));
    assert_eq!(pads.iter().filter(|(o, _, _)| o == "R3").count(), 2);
    assert!(has_note(
        &out,
        Severity::Info,
        "so they get no standard body: R1"
    ));
}

#[test]
fn one_designator_on_the_top_and_the_bottom() {
    // R2 on the bottom renamed R1, also on the bottom copper: both R1 are placed and each
    // gets the pads of its own side.
    let out = edited(|name, text| match name {
        "k10-all-features-bottom-pos.gbr" | "k10-all-features-B_Cu.gbl" => {
            text.replace(",R2", ",R1")
        }
        _ => text,
    });
    let sides: Vec<Side> = out
        .board
        .components
        .iter()
        .filter(|p| p.designator == "R1")
        .map(|p| p.side)
        .collect();
    assert_eq!(sides, [Side::Bottom, Side::Top]);
    let pads = owned_pads(&out);
    let on = |layer: usize| {
        pads.iter()
            .filter(|(o, l, _)| o == "R1" && *l == layer)
            .count()
    };
    assert_eq!((on(0), on(3)), (2, 2));
    assert!(has_note(&out, Severity::Warning, "R1 (2 parts)"));
}

#[test]
fn a_component_layer_without_a_job_file_or_its_copper_file() {
    // No job file and no bottom copper (L4): the bottom component layer still says the board
    // has four copper layers, so its part sits on the bottom, without pads of its own.
    let files: Vec<SetFile> = folder("kicad-all-features")
        .into_iter()
        .filter(|f| !f.name.ends_with(".gbrjob") && f.name != "k10-all-features-B_Cu.gbl")
        .collect();
    let out = read_files("kicad-all-features", "k10-all-features-F_Cu.gtl", files);
    assert_eq!(out.board.components.len(), 7);
    let r2 = out.board.components.iter().find(|p| p.designator == "R2");
    assert_eq!(r2.map(|p| p.side), Some(Side::Bottom));
    assert!(has_note(
        &out,
        Severity::Warning,
        "no file for copper layer(s) L4; they are left empty"
    ));
    let pads = owned_pads(&out);
    assert!(!pads.iter().any(|(o, _, _)| o == "R2"));
    assert_eq!(pads.len(), 4);
}

#[test]
fn many_unread_attribute_names_are_counted_in_one_note() {
    // Each of the 7 parts with 20 attribute names of its own, in place of `.CMnt`.
    let out = edited_top(|mut t| {
        for part in 0..7 {
            let names: String = (0..20)
                .map(|i| format!("%TO.Z{part}x{i},1*%\r\n"))
                .collect();
            t = t.replacen("%TO.CMnt,Other*%\r\n", &names, 1);
        }
        t
    });
    assert_eq!(out.board.components.len(), 7);
    let named = out
        .notes
        .iter()
        .filter(|n| n.message.contains("part(s) was omitted"))
        .count();
    // .CLbN, .CMnt (on R2) and 140 new names: the first 64 named, the rest counted.
    assert_eq!(named, 64);
    assert!(has_note(
        &out,
        Severity::Info,
        "more attribute(s) on parts, with names past the first 64"
    ));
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

#[test]
fn plain_names_and_attribute_precedence() {
    let files = folder("kicad-all-features-plain");
    let entry = "k10-all-features-F_Cu.gtl";
    let plain = read_set(entry, &files).expect("plain set");
    let mut x2_files = folder("kicad-all-features");
    x2_files.retain(|f| !f.name.ends_with("-pos.gbr"));
    // Without its `.P` attributes, the X2 set finds its pads as the plain set does.
    for f in &mut x2_files {
        f.bytes = String::from_utf8_lossy(&f.bytes)
            .lines()
            .filter(|l| !l.starts_with("%TO.P,"))
            .collect::<Vec<_>>()
            .join("\n")
            .into_bytes();
    }
    let x2 = read_set(entry, &x2_files).expect("X2 set");
    assert_eq!(plain.board.outline, x2.board.outline);
    let regions = |out: &ReadOutcome| {
        out.board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Region { .. }))
            .cloned()
            .collect::<Vec<_>>()
    };
    // Plain files have no `.N` attribute, so their nets are numbered; the X2 set names them.
    let without_nets = |items: Vec<CopperItem>| {
        items
            .into_iter()
            .map(|c| match c {
                CopperItem::Region {
                    layer,
                    contour,
                    holes,
                    ..
                } => CopperItem::Region {
                    layer,
                    contour,
                    holes,
                    net: None,
                },
                other => other,
            })
            .collect::<Vec<_>>()
    };
    assert!(regions(&plain).iter().all(|c| match c {
        CopperItem::Region { net, .. } => net.as_deref().is_none_or(|n| n.starts_with("Net-")),
        _ => false,
    }));
    assert!(regions(&x2)
        .iter()
        .any(|c| matches!(c, CopperItem::Region { net: Some(n), .. } if n == "GND")));
    assert_eq!(without_nets(regions(&plain)), without_nets(regions(&x2)));
    assert_eq!(plain.board.graphics, x2.board.graphics);
    assert_eq!(plain.board.mask_openings, x2.board.mask_openings);
    let listings = gerber::set_layers(&files).expect("list");
    let note = plain
        .notes
        .iter()
        .find(|n| n.message.contains("role from file name"))
        .expect("note");
    for l in &listings {
        if l.role_source.as_deref() == Some("file name") {
            assert!(note.message.contains(&l.name));
        }
    }
    let mut mixed = files.clone();
    let top = mixed.iter_mut().find(|f| f.name == entry).expect("top");
    top.bytes
        .splice(0..0, b"%TF.FileFunction,Copper,L1,Top*%\n".iter().copied());
    let listed = gerber::set_layers(&mixed).expect("mixed");
    assert_eq!(
        listed
            .iter()
            .find(|l| l.name == entry)
            .expect("top")
            .role_source
            .as_deref(),
        Some("attribute")
    );
    let mut mapping = board_model::LayerMap::default();
    mapping
        .push("k10-all-features-F_Silkscreen.gto=none")
        .expect("mapping");
    let mapped = gerber::read_set_mapped(entry, &files, &mapping).expect("mapped");
    assert!(mapped.board.graphics.len() < plain.board.graphics.len());
    let mut unknown = files.clone();
    unknown
        .iter_mut()
        .find(|f| f.name.ends_with("F_Silkscreen.gto"))
        .expect("legend")
        .name = "unknown.gbr".into();
    let out = read_set(entry, &unknown).expect("unknown");
    assert!(out.notes.iter().any(|n| n.message.contains("unknown.gbr")));
}

#[test]
fn altium_layer_comments_and_names_preserve_board() {
    let original = folder("altium-all-features");
    let entry = "all-features_Copper_Signal_Top.gbr";
    let x2 = read_set(entry, &original).expect("X2");
    let mut plain = original.clone();
    plain.retain(|f| !f.name.ends_with(".gbrjob"));
    for f in &mut plain {
        if f.name.ends_with(".gbr") {
            f.bytes = String::from_utf8_lossy(&f.bytes)
                .lines()
                .filter(|l| !l.contains("TF.FileFunction"))
                .collect::<Vec<_>>()
                .join("\n")
                .into_bytes();
        }
    }
    let out = read_set(entry, &plain).expect("comments");
    let regions = |o: &ReadOutcome| {
        o.board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Region { .. }))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(regions(&out), regions(&x2));
    assert_eq!(copper_layers(&out), 4);
    assert_eq!(out.board.copper, x2.board.copper);
    assert_eq!(out.board.mask_openings, x2.board.mask_openings);
    assert!(!out.board.mask_openings.is_empty());
    assert_eq!(out.board.graphics, x2.board.graphics);
    assert!(!out.board.graphics.is_empty());
    assert_eq!(out.board.outline, x2.board.outline);

    // Removing polarity as well exercises the negative default for named masks.
    let mut no_polarity = plain.clone();
    for f in &mut no_polarity {
        if f.name.contains("_Soldermask_") {
            f.bytes = String::from_utf8_lossy(&f.bytes)
                .lines()
                .filter(|l| !l.contains("TF.FilePolarity"))
                .collect::<Vec<_>>()
                .join("\n")
                .into_bytes();
        }
    }
    let default_mask = read_set(entry, &no_polarity).expect("named negative masks");
    assert_eq!(default_mask.board.mask_openings, x2.board.mask_openings);
    assert!(has_note(&out, Severity::Warning, "role from layer comment"));

    let list = gerber::set_layers(&plain).expect("list");
    assert_eq!(
        list.iter().find(|l| l.name == entry).expect("top").side,
        Some(Side::Top)
    );
    assert_eq!(
        list.iter()
            .find(|l| l.name == "all-features_Copper_Signal_Bot.gbr")
            .expect("bottom")
            .side,
        Some(Side::Bottom)
    );
    assert_eq!(
        list.iter()
            .filter(|l| l.role_source.as_deref() == Some("layer comment"))
            .count(),
        4
    );
    for f in &mut plain {
        f.bytes = String::from_utf8_lossy(&f.bytes)
            .replace("Altium Limited", "Other")
            .into_bytes();
    }
    assert!(!gerber::set_layers(&plain)
        .expect("non Altium")
        .iter()
        .any(|l| l.role_source.as_deref() == Some("layer comment")));
}

#[test]
fn altium_plain_plane_uses_negative_image() {
    let plane = include_bytes!("../../altium-pcbdoc/tests/gerber/plane-polygon-connect.GP1");
    let outline = b"%FSLAX46Y46*%%MOMM*%%TF.FileFunction,Profile,NP*%%ADD10C,0.01*%D10*X0Y0D02*X40000000Y0D01*X40000000Y40000000D01*X0Y40000000D01*X0Y0D01*M02*";
    let files = vec![
        SetFile {
            name: "plane.GP1".into(),
            bytes: plane.to_vec(),
        },
        SetFile {
            name: "outline.gbr".into(),
            bytes: outline.to_vec(),
        },
    ];
    let out = read_set("plane.GP1", &files).expect("plane");
    assert_eq!(
        gerber::set_layers(&files).expect("list")[0].drawn_as,
        board_model::DrawnAs::Copper(Some(2))
    );
    assert!(out.board.layers.iter().any(|l| l.kind == LayerKind::Plane));
    let mut explicit = files.clone();
    explicit[0].bytes = format!(
        "%TF.FileFunction,Copper,L2,Bot,Plane*%\n%TF.FilePolarity,Negative*%\n{}",
        String::from_utf8_lossy(plane)
    )
    .into_bytes();
    let x2 = read_set("plane.GP1", &explicit).expect("explicit plane");
    assert_eq!(out.board.copper, x2.board.copper);
    assert!(!out.board.copper.is_empty());
}

#[test]
fn unknown_drills_can_be_mapped_and_roles_match_file_types() {
    let original = folder("kicad-all-features-plain");
    let entry = "k10-all-features-F_Cu.gtl";
    let mut files = original.clone();
    let mut map = board_model::LayerMap::default();
    for f in &mut files {
        if f.name.ends_with(".drl") {
            let text = String::from_utf8(f.bytes.clone()).unwrap();
            let role = if text.contains("FileFunction,NonPlated") {
                "unplated-holes"
            } else {
                "plated-holes"
            };
            map.push(&format!("{}={role}", f.name)).unwrap();
            f.bytes = text
                .lines()
                .filter(|l| !l.contains("; #@!"))
                .collect::<Vec<_>>()
                .join("\n")
                .into_bytes();
        }
    }
    let out = read_set(entry, &files).unwrap();
    for (name, _) in &map.0 {
        assert!(out.notes.iter().any(|n| n.message == format!(
            "{name}: the drill file does not say whether its holes are plated, so they are read as unplated; map with --layer \"{name}=plated-holes\" if they are plated"
        )));
    }
    let listed = gerber::set_layers(&files).unwrap();
    assert_eq!(
        listed.iter().filter(|l| l.name.ends_with(".drl")).count(),
        3
    );
    assert!(listed
        .iter()
        .filter(|l| l.name.ends_with(".drl"))
        .all(|l| l.drawn_as == board_model::DrawnAs::UnplatedHoles
            && l.kind.as_deref() == Some("drill")));
    gerber::read_set_mapped(entry, &files, &map).unwrap();
    // Compare an all-plated file alone: stripping attributes also removes its span
    // and via classification, but preserves each hole's position, size and plating.
    let name = "k10-all-features-front-in1.drl";
    let only = |files: &[SetFile]| {
        files
            .iter()
            .filter(|f| !f.name.ends_with(".drl") || f.name == name)
            .cloned()
            .collect::<Vec<_>>()
    };
    let mut single = board_model::LayerMap::default();
    single.push(&format!("{name}=plated-holes")).unwrap();
    let mapped = gerber::read_set_mapped(entry, &only(&files), &single).unwrap();
    let baseline = read_set(entry, &only(&original)).unwrap();
    let holes = |out: &ReadOutcome| {
        let mut holes = Vec::new();
        for c in &out.board.copper {
            if let CopperItem::Via { at, drill, .. } = c {
                holes.push((*at, Hole::Round { diameter: *drill }, true));
            } else if let CopperItem::PolygonPad {
                at,
                hole: Some(hole),
                plated,
                ..
            } = c
            {
                holes.push((*at, *hole, *plated));
            }
        }
        holes.sort_by_key(|h| format!("{h:?}"));
        holes
    };
    assert_eq!(holes(&mapped), holes(&baseline));
    // Mapping a file that already declares its span preserves that span.
    let mapped_span = gerber::read_set_mapped(entry, &only(&original), &single).unwrap();
    assert_eq!(vias(&mapped_span), vias(&baseline));
    let mut unplated = board_model::LayerMap::default();
    unplated.push(&format!("{name}=unplated-holes")).unwrap();
    let unplated = gerber::read_set_mapped(entry, &only(&files), &unplated).unwrap();
    let expected = holes(&baseline)
        .into_iter()
        .map(|(at, hole, _)| (at, hole, false))
        .collect::<Vec<_>>();
    assert_eq!(holes(&unplated), expected);
    let default = read_set(entry, &only(&files)).unwrap();
    assert_eq!(holes(&default), expected);
    assert!(gerber::set_layers(&original)
        .unwrap()
        .iter()
        .all(|l| !l.name.ends_with(".drl")));
    for role in ["none", "mechanical"] {
        let mut excluded = board_model::LayerMap::default();
        excluded.push(&format!("{name}={role}")).unwrap();
        let excluded = gerber::read_set_mapped(entry, &only(&files), &excluded).unwrap();
        assert!(holes(&excluded).is_empty());
        assert!(excluded
            .notes
            .iter()
            .any(|n| n.message.contains(name) && n.message.contains("mapping")));
    }
    let known = gerber::set_layers_mapped(&original, &map).unwrap();
    assert_eq!(known.iter().filter(|l| l.name.ends_with(".drl")).count(), 3);
    for (name, role, message) in [
        (map.0[0].0.as_str(), "mask-top", "is a drill file"),
        (entry, "plated-holes", "is not a drill file"),
    ] {
        let mut bad = board_model::LayerMap::default();
        bad.push(&format!("{name}={role}")).unwrap();
        assert!(gerber::read_set_mapped(entry, &files, &bad)
            .unwrap_err()
            .to_string()
            .contains(message));
    }
}

#[test]
fn layer_listing_counts_file_operations() {
    use board_model::{LayerCounts, LayerMap};
    let files = folder("kicad-all-features-plain");
    let mut mapping = LayerMap::default();
    mapping
        .push("k10-all-features-front-in1.drl=plated-holes")
        .unwrap();
    let listed = gerber::set_layers_mapped(&files, &mapping).unwrap();
    // Hand count from our exported operation lines:
    // Edge_Cuts: eight G01 D01 lines (four outside edges + four rectangular
    // cutout edges), six G02 D01 arcs (four corners + two circular cutout halves).
    // F_Mask: one G36/G37 region containing four D01 edges, then 18 D03
    // flashes: 13 single flashes through D20/D11, four D21, one D22.
    // front-in1.drl: T1 X130/Y-150 and T2 X120/Y-150: two holes.
    for (name, lines, arcs, areas, pads) in [
        ("k10-all-features-Edge_Cuts.gm1", 8, 6, 0, 0),
        ("k10-all-features-F_Mask.gts", 0, 0, 1, 18),
        ("k10-all-features-front-in1.drl", 0, 0, 0, 2),
    ] {
        let row = listed.iter().find(|l| l.name == name).unwrap();
        assert_eq!(
            row.counts,
            LayerCounts {
                lines,
                arcs,
                areas,
                texts: 0,
                pads,
                bodies: 0,
                vias: 0,
            },
            "{name}"
        );
    }
}

/// KiCad's separate plated and unplated drill files (`kicad-all-features-separate-drills`,
/// KiCad 10.0.8 `--excellon-separate-th`) are named `-PTH` and `-NPTH`. With their attribute
/// comments removed, the names alone give the same holes and plating; the listing says so.
#[test]
fn drill_plating_from_kicad_pth_and_npth_names() {
    let entry = "k10-all-features-F_Cu.gtl";
    let separate: Vec<SetFile> = folder("kicad-all-features-separate-drills")
        .into_iter()
        .filter(|f| f.name.ends_with("-PTH.drl") || f.name.ends_with("-NPTH.drl"))
        .collect();
    assert_eq!(separate.len(), 2);
    let artwork: Vec<SetFile> = folder("kicad-all-features-plain")
        .into_iter()
        .filter(|f| !f.name.ends_with(".drl"))
        .collect();
    let original: Vec<SetFile> = artwork.iter().chain(&separate).cloned().collect();
    let stripped: Vec<SetFile> = artwork
        .iter()
        .cloned()
        .chain(separate.iter().map(|f| {
            SetFile {
                name: f.name.clone(),
                bytes: String::from_utf8_lossy(&f.bytes)
                    .lines()
                    .filter(|l| !l.contains("; #@!"))
                    .collect::<Vec<_>>()
                    .join("\n")
                    .into_bytes(),
            }
        }))
        .collect();
    let holes = |out: &ReadOutcome| {
        let mut holes = Vec::new();
        for c in &out.board.copper {
            if let CopperItem::Via { at, drill, .. } = c {
                holes.push((*at, Hole::Round { diameter: *drill }, true));
            } else if let CopperItem::PolygonPad {
                at,
                hole: Some(hole),
                plated,
                ..
            } = c
            {
                holes.push((*at, *hole, *plated));
            }
        }
        holes.sort_by_key(|h| format!("{h:?}"));
        holes
    };
    let baseline = read_set(entry, &original).unwrap();
    let named = read_set(entry, &stripped).unwrap();
    assert!(!holes(&baseline).is_empty());
    assert!(holes(&baseline).iter().any(|h| h.2) && holes(&baseline).iter().any(|h| !h.2));
    assert_eq!(holes(&named), holes(&baseline));
    for (name, says) in [
        ("k10-all-features-PTH.drl", "plated (-PTH)"),
        ("k10-all-features-NPTH.drl", "unplated (-NPTH)"),
    ] {
        assert!(named.notes.iter().any(|n| n.message
            == format!(
                "{name}: the drill file does not say whether its holes are plated; its name says {says}"
            )));
    }
    let listed = gerber::set_layers(&stripped).unwrap();
    let row = |name: &str| listed.iter().find(|l| l.name == name).unwrap();
    assert_eq!(
        row("k10-all-features-PTH.drl").drawn_as,
        board_model::DrawnAs::PlatedHoles
    );
    assert_eq!(
        row("k10-all-features-NPTH.drl").drawn_as,
        board_model::DrawnAs::UnplatedHoles
    );
    for name in ["k10-all-features-PTH.drl", "k10-all-features-NPTH.drl"] {
        assert_eq!(row(name).role_source.as_deref(), Some("file name"));
        assert_eq!(row(name).kind.as_deref(), Some("drill"));
    }
    // With their comments the files say their plating, so they are not listed.
    assert!(gerber::set_layers(&original)
        .unwrap()
        .iter()
        .all(|l| !l.name.ends_with(".drl")));
}

/// The text with every line end rewritten, whatever it had before.
fn with_line_ends(bytes: &[u8], end: &str) -> Vec<u8> {
    let text = String::from_utf8_lossy(bytes);
    text.replace("\r\n", "\n").replace('\n', end).into_bytes()
}

#[test]
fn a_set_reads_the_same_with_lf_and_with_crlf_line_ends() {
    let with = |end: &str| -> Vec<SetFile> {
        folder("kicad-all-features")
            .into_iter()
            .map(|f| SetFile {
                bytes: with_line_ends(&f.bytes, end),
                name: f.name,
            })
            .collect()
    };
    let lf = read_files("lf", "k10-all-features-job.gbrjob", with("\n"));
    let crlf = read_files("crlf", "k10-all-features-job.gbrjob", with("\r\n"));
    assert!(!lf.board.copper.is_empty());
    assert_eq!(lf, crlf);
}

// Reader loss accounting (docs/reader-loss-audit.md, Gerber). The snippets are original
// hand-written CC0 text; the sets are our CC0 fixtures.

/// Words of the bookkeeping attributes and records that must never get a note.
const BOOKKEEPING: [&str; 5] = [
    "MD5",
    "CreationDate",
    "SameCoordinates",
    "TF.Part",
    "GenerationSoftware",
];

fn assert_no_bookkeeping_note(out: &ReadOutcome) {
    for n in &out.notes {
        for word in BOOKKEEPING {
            assert!(!n.message.contains(word), "{word}: {}", n.message);
        }
    }
}

#[test]
fn kicad_set_counts_nets_design_rules_and_materials_it_does_not_keep() {
    let out = read("kicad-all-features", "k10-all-features-job.gbrjob");
    // GND and SIG; the N/C marks are no net.
    assert!(has_note(
        &out,
        Severity::Info,
        "2 net name(s) on the copper layers"
    ));
    assert!(has_note(
        &out,
        Severity::Info,
        "job file's 2 design rule entr"
    ));
    assert!(has_note(
        &out,
        Severity::Info,
        "stack-up gives Material for its materials"
    ));
    assert!(!has_note(&out, Severity::Info, "marks the board"));
    assert_no_bookkeeping_note(&out);
}

#[test]
fn a_set_without_nets_or_job_rules_has_no_such_note() {
    // Only N/C marks, and one design rule entry.
    let out = read("kicad-oval-drills", "k10-oval-drills-job.gbrjob");
    assert!(!has_note(&out, Severity::Info, "net name(s)"));
    assert!(has_note(
        &out,
        Severity::Info,
        "job file's 1 design rule entr"
    ));
    assert_no_bookkeeping_note(&out);
    // Altium writes no nets and has no job file here.
    let out = read("altium-all-features", "all-features_Copper_Signal_Top.gbr");
    assert!(!has_note(&out, Severity::Info, "net name(s)"));
    assert!(!has_note(&out, Severity::Info, "design rule"));
    assert!(!has_note(&out, Severity::Info, "marks the board"));
    assert!(!has_note(&out, Severity::Info, "stack-up gives"));
    assert_no_bookkeeping_note(&out);
}

fn with_more_nets(_name: &str, text: String) -> String {
    text.replace("%TO.N,SIG*%", "%TO.N,SIG,X1,X2,GND,N/C,*%")
}

#[test]
fn more_nets_are_counted_once_each() {
    let out = edited(with_more_nets);
    assert!(has_note(
        &out,
        Severity::Info,
        "4 net name(s) on the copper layers"
    ));
}

fn with_job_flags(name: &str, text: String) -> String {
    if !name.ends_with(".gbrjob") {
        return text;
    }
    let text = text.replace(
        "\"Finish\": \"ENIG\"",
        "\"Finish\": \"ENIG\", \"ImpedanceControlled\": true, \"EdgePlating\": true, \"Castellated\": false",
    );
    text.replace(
        "\"Name\": \"Top Silk Screen\"",
        "\"Name\": \"Top Silk Screen\", \"DielectricConstant\": 4.5, \"LossTangent\": null",
    )
}

// Original hand-written CC0 job; `ViaProtection` is a list of types (Job Format, GeneralSpecs).
#[test]
fn via_protection_of_the_job_file_is_named() {
    let read = |types: &str| {
        let mut files = hand_set(None);
        files.push(SetFile {
            name: "b.gbrjob".into(),
            bytes: format!(r#"{{"Header":{{}},"GeneralSpecs":{{"ViaProtection":[{types}]}}}}"#)
                .into_bytes(),
        });
        read_files("via protection", "b.gbrjob", files)
    };
    assert!(has_note(
        &read(r#""Ib","VII""#),
        Severity::Info,
        "protection of IPC-4761 type Ib, VII, without saying which vias"
    ));
    assert!(!has_note(&read(r#""None""#), Severity::Info, "IPC-4761"));
}

#[test]
fn job_flags_and_material_properties_are_named() {
    let out = edited(with_job_flags);
    assert!(has_note(
        &out,
        Severity::Info,
        "marks the board ImpedanceControlled, EdgePlating"
    ));
    assert!(!has_note(&out, Severity::Info, "Castellated"));
    assert!(has_note(
        &out,
        Severity::Info,
        "stack-up gives Material, DielectricConstant for"
    ));
    assert!(!has_note(&out, Severity::Info, "LossTangent"));
}

fn with_bookkeeping(name: &str, text: String) -> String {
    if !name.ends_with("-F_Cu.gtl") {
        return text;
    }
    let extra = "%TF.MD5,00112233445566778899aabbccddeeff*%\n%TF.Part,Single*%\n\
                 %TF.SameCoordinates,abc*%\nG04 a comment*\n";
    text.replace("%TF.FileFunction", &format!("{extra}%TF.FileFunction"))
}

#[test]
fn bookkeeping_attributes_and_comments_add_no_note() {
    let plain = read("kicad-all-features", "k10-all-features-job.gbrjob");
    let out = edited(with_bookkeeping);
    assert_eq!(out.notes.len(), plain.notes.len(), "{:#?}", out.notes);
    assert_no_bookkeeping_note(&out);
}

#[test]
fn back_and_castellated_drills_are_read_as_holes_and_counted() {
    let mut files = folder("kicad-oval-drills");
    files.retain(|f| !f.name.ends_with(".drl"));
    files.push(SetFile {
        name: "special.drl".into(),
        bytes: b"M48\n; #@! TF.FileFunction,MixedPlating,1,2\nMETRIC\n; #@! TA.AperFunction,Plated,PTH,BackDrill\nT1C0.9\n; #@! TA.AperFunction,Plated,PTH,CastellatedDrill\nT2C0.6\n; #@! TD\n%\nT1\nX110.0Y-110.0\nX112.0Y-110.0\nT2\nX120.0Y-110.0\nM30\n".to_vec(),
    });
    let out = read_files("special", "k10-oval-drills-job.gbrjob", files);
    assert_eq!(pads(&out).len() + vias(&out).values().sum::<usize>(), 3);
    assert!(has_note(
        &out,
        Severity::Info,
        "special.drl: 2 back-drill hole(s)"
    ));
    assert!(has_note(
        &out,
        Severity::Info,
        "special.drl: 1 castellated hole(s)"
    ));
}

#[test]
fn drill_bookkeeping_adds_no_note() {
    let mut files = folder("kicad-oval-drills");
    files.retain(|f| !f.name.ends_with(".drl"));
    files.push(SetFile {
        name: "plain.drl".into(),
        bytes: b"M48\n; DRILL file made by a test\n; FORMAT={-:-/ absolute / metric / decimal}\n; #@! TF.CreationDate,2026-11-29T00:00:00+00:00\n; #@! TF.GenerationSoftware,Test,Test,1\n; #@! TF.FileFunction,Plated,1,2,PTH\nFMAT,2\nMETRIC\n; #@! TA.AperFunction,Plated,PTH,ComponentDrill\nT1F00S00C0.800\n%\nG90\nT1\nX110.0Y-110.0\nM30\n".to_vec(),
    });
    let out = read_files("plain", "k10-oval-drills-job.gbrjob", files);
    assert!(
        !out.notes
            .iter()
            .any(|n| n.message.contains("plain.drl")
                && !n.message.starts_with("read the Gerber set")),
        "{:#?}",
        out.notes
    );
    assert_no_bookkeeping_note(&out);
}

#[test]
fn via_protection_is_unknown_in_export() {
    let out = read("k10-via-fill", "k10-via-fill-job.gbrjob");
    assert_eq!(
        out.notes
            .iter()
            .filter(|n| n.message.contains("Via filling, capping"))
            .count(),
        1
    );
    let board = out.board;
    let vias: Vec<_> = board
        .copper
        .iter()
        .filter_map(|item| {
            if let board_model::CopperItem::Via {
                at,
                drill,
                protection,
                ..
            } = item
            {
                Some((at, drill, protection))
            } else {
                None
            }
        })
        .collect();
    assert_eq!(vias.len(), 5);
    for (x, y) in [
        (110.0, -110.0),
        (120.0, -110.0),
        (130.0, -110.0),
        (110.0, -120.0),
        (120.0, -120.0),
    ] {
        let (_, drill, protection) = vias
            .iter()
            .find(|(at, ..)| (at.x - x).abs() < 0.001 && (at.y - y).abs() < 0.001)
            .unwrap();
        assert!((**drill - 0.3).abs() < 0.001);
        assert_eq!(**protection, board_model::ViaProtection::default());
    }
}

#[test]
fn a_copper_region_carries_the_net_its_object_attribute_names() {
    // The F.Cu file draws its zone as a region marked `%TO.N,GND*%`.
    let out = read("kicad-all-features", "k10-all-features-job.gbrjob");
    let nets: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Region { layer, net, .. } => {
                Some((out.board.layers[*layer].name.as_str(), net.as_deref()))
            }
            _ => None,
        })
        .collect();
    assert!(nets.iter().any(|(_, net)| *net == Some("GND")), "{nets:?}");
    // The fills with no `.N` of their own stay without a net.
    assert!(nets
        .iter()
        .all(|(_, net)| matches!(net, None | Some("GND") | Some("SIG"))));
}

#[test]
fn copper_draws_and_drills_keep_explicit_net_names() {
    let out = read("kicad-all-features", "k10-all-features-job.gbrjob");
    assert!(out
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::PolygonPad { net: Some(n), .. } if n == "GND")));
    assert!(out
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Region { net: Some(n), .. } if n == "SIG")));
    assert!(out
        .board
        .copper
        .iter()
        .any(|c| matches!(c, CopperItem::Via { net: Some(n), .. } if n == "GND" || n == "SIG")));
}

#[test]
fn file_units_arrive_as_millimeters_and_ccw_degrees() {
    // kicad-all-features/README.txt records R2 (135, -158), bottom, 90 degrees;
    // its component layer writes .CRot -90 and millimeter fixed-point coordinates.
    let board = read("kicad-all-features", "k10-all-features-job.gbrjob").board;
    let part = board
        .components
        .iter()
        .find(|c| c.designator == "R2")
        .unwrap();
    for (actual, expected) in [
        (part.at.x, 135.0),
        (part.at.y, -158.0),
        (part.rotation_deg, 90.0),
    ] {
        assert!((actual - expected).abs() <= 0.001, "{actual} != {expected}");
    }
    assert_eq!(part.side, Side::Bottom);
}

// Original hand-written CC0 text: a drill file that declares its unit, tool, and one hole but no
// M48 header.
#[test]
fn a_drill_file_without_its_header_is_named_and_not_called_missing() {
    let bare = "%\nT1C1.0\nMETRIC\nT1\nX2.0Y2.0\nM30\n";
    let mut files = hand_set(None);
    files.push(SetFile {
        name: "b.drl".into(),
        bytes: bare.into(),
    });
    assert!(gerber::is_set_file(bare.as_bytes()));
    assert!(!gerber::is_set_file(
        b"T1 is the first tool.\nX1.0Y1.0 is a hit.\n"
    ));
    let says = "b.drl was omitted: the file does not start with M48, so its holes were not read";
    let out = read_files("no header", "b.gtl", files.clone());
    assert!(has_note(&out, Severity::Warning, says), "{:?}", out.notes);
    assert!(gerber::set_layers(&files).is_ok());
    files.push(SetFile {
        name: "b.gbrjob".into(),
        bytes:
            br#"{"Header":{},"FilesAttributes":[{"Path":"b.drl","FileFunction":"Plated,1,1,PTH"}]}"#
                .to_vec(),
    });
    let out = read_files("no header, job", "b.gbrjob", files);
    assert!(has_note(&out, Severity::Warning, says));
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("not in the folder")));
}

/// The areas of the mask openings, and the notes about a missing polarity.
fn mask_openings(out: &ReadOutcome) -> (Vec<f64>, usize) {
    let areas = out
        .board
        .mask_openings
        .iter()
        .map(|o| area(&o.contour) - o.holes.iter().map(area).sum::<f64>())
        .collect();
    let notes = out
        .notes
        .iter()
        .filter(|n| n.message.contains("states no polarity"))
        .count();
    (areas, notes)
}

// Original hand-written CC0 artwork: one 1.2 mm disc on a 10 by 10 mm board, mapped to the mask.
#[test]
fn a_file_mapped_to_the_mask_draws_its_openings() {
    let head = "%FSLAX46Y46*%\n%MOMM*%\n";
    let file = |name: &str, body: &str| SetFile {
        name: name.into(),
        bytes: format!("{head}{body}M02*\n").into_bytes(),
    };
    let disc = "%ADD10C,1.2*%\nD10*\nX5000000Y5000000D03*\n";
    let edge = "%ADD10C,0.1*%\nD10*\nX0Y0D02*\nG01*\nX10000000Y0D01*\nX10000000Y10000000D01*\n\
                X0Y10000000D01*\nX0Y0D01*\n";
    let files = |art: &str| {
        [
            file("a.gtl", "%ADD10C,1*%\nD10*\nX5000000Y5000000D03*\n"),
            file("a.gm1", edge),
            file("cover.art", art),
        ]
    };
    let mut map = board_model::LayerMap::default();
    map.push("cover.art=mask-top").unwrap();
    let read = |files: &[SetFile]| gerber::read_set_mapped("a.gtl", files, &map).unwrap();
    let disc_area = PI * 0.36;
    let (areas, notes) = mask_openings(&read(&files(disc)));
    assert_eq!((areas.len(), notes), (1, 1));
    assert!((areas[0] - disc_area).abs() < 1e-3, "{areas:?}");
    // A file that states its polarity keeps it, and so does one whose job file entry states it.
    let positive = files(&format!("%TF.FilePolarity,Positive*%\n{disc}"));
    let (areas, notes) = mask_openings(&read(&positive));
    assert_eq!((areas.len(), notes), (1, 0));
    assert!((areas[0] - (100.0 - disc_area)).abs() < 1e-2, "{areas:?}");
    let mut with_job = files(disc).to_vec();
    with_job.push(SetFile {
        name: "a.gbrjob".into(),
        bytes:
            br#"{"Header":{},"FilesAttributes":[{"Path":"cover.art","FilePolarity":"Positive"}]}"#
                .to_vec(),
    });
    let (areas, notes) = mask_openings(&read(&with_job));
    assert_eq!((areas.len(), notes), (1, 0));
    assert!((areas[0] - (100.0 - disc_area)).abs() < 1e-2, "{areas:?}");
    // With two job files none is used, so none says the polarity.
    with_job.push(SetFile {
        name: "b.gbrjob".into(),
        bytes: br#"{"Header":{},"FilesAttributes":[]}"#.to_vec(),
    });
    let (areas, notes) = mask_openings(&read(&with_job));
    assert_eq!((areas.len(), notes), (1, 1));
    assert!((areas[0] - disc_area).abs() < 1e-3, "{areas:?}");
}

// Original hand-written CC0 job: two copper layers, and a third copper entry without a thickness.
#[test]
fn a_stack_up_with_a_copper_entry_without_thickness_is_not_complete() {
    let mut files = hand_set(None);
    files.push(SetFile {
        name: "b.gbrjob".into(),
        bytes: br#"{"Header":{},"GeneralSpecs":{"LayerNumber":2,"BoardThickness":1.0},
            "MaterialStackup":[{"Type":"Copper"},{"Type":"Copper","Thickness":0.035},
            {"Type":"Dielectric","Thickness":0.93},{"Type":"Copper","Thickness":0.035}]}"#
            .to_vec(),
    });
    let out = read_files("stack", "b.gbrjob", files);
    assert_eq!(out.board.thickness, Some(1.0));
    assert!(out.board.stack.is_none());
    assert!(has_note(&out, Severity::Info, "with no complete stack-up"));
}

// Original hand-written CC0 text: two boards in one folder, each with its own drill file. XNC
// drill files that state no .ProjectId are told apart by their names.
#[test]
fn another_boards_drill_file_is_not_drilled_into_this_one() {
    let layer = |board: &str, name: &str| {
        let function = if name.ends_with("gm1") {
            "Profile,NP"
        } else {
            "Copper,L1,Top"
        };
        SetFile {
            name: name.into(),
            bytes: format!(
                "%TF.ProjectId,{board},1,x*%\n%TF.FileFunction,{function}*%\n%FSLAX46Y46*%\n\
                 %MOMM*%\n%ADD10C,1*%\nD10*\nX5000000Y5000000D03*\nM02*\n"
            )
            .into_bytes(),
        }
    };
    let drill = |name: &str, x: u32, more: &str| {
        SetFile {
        name: name.into(),
        bytes: format!(
            "M48\n; #@! TF.FileFunction,Plated,1,1,PTH\n{more}METRIC\nT1C1.0\n%\nT1\nX{x}.0Y9.0\nM30\n"
        )
        .into_bytes(),
    }
    };
    let holes = |entry: &str, files: &[SetFile]| {
        let out = read_files("two boards", entry, files.to_vec());
        let mut x: Vec<f64> = out
            .board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::PolygonPad {
                    at, hole: Some(_), ..
                } => Some(at.x),
                _ => None,
            })
            .collect();
        x.sort_by(f64::total_cmp);
        (x, out)
    };
    // One board's name starts with the other's.
    let files = [
        layer("a", "board-F_Cu.gtl"),
        layer("a", "board-Edge_Cuts.gm1"),
        layer("b", "board-v2-F_Cu.gtl"),
        layer("b", "board-v2-Edge_Cuts.gm1"),
        drill("board-PTH.drl", 10, ""),
        drill("board-v2-PTH.drl", 30, ""),
    ];
    for (entry, x, other) in [
        ("board-F_Cu.gtl", 10.0, "board-v2-PTH.drl"),
        ("board-v2-F_Cu.gtl", 30.0, "board-PTH.drl"),
    ] {
        let (found, out) = holes(entry, &files);
        assert_eq!(found, [x], "{entry}");
        assert!(out.notes.iter().any(|n| n.severity == Severity::Warning
            && n.message
                .starts_with("omitted as drill files of another board")
            && n.message.ends_with(&format!(": {other}"))));
    }
    // A file that the user gives its holes is this board's, whatever its name.
    let mut map = board_model::LayerMap::default();
    map.push("board-v2-PTH.drl=plated-holes").unwrap();
    let out = gerber::read_set_mapped("board-F_Cu.gtl", &files, &map).unwrap();
    assert!(!out.notes.iter().any(|n| n
        .message
        .starts_with("omitted as drill files of another board")));
    // A name that tells nothing: the holes stay, and a note says what is not known.
    let mut files = vec![
        layer("a", "one-F_Cu.gtl"),
        layer("b", "power-F_Cu.gtl"),
        drill("plated.drl", 10, ""),
    ];
    let (found, out) = holes("one-F_Cu.gtl", &files);
    assert_eq!(found, [10.0]);
    let says = "nothing says which board these drill files are for";
    assert!(has_note(&out, Severity::Warning, says));
    // The file's own .ProjectId decides, whatever its name.
    files[2] = drill("plated.drl", 10, "; #@! TF.ProjectId,b,1,x\n");
    let (found, out) = holes("one-F_Cu.gtl", &files);
    assert!(found.is_empty() && !has_note(&out, Severity::Warning, says));
    assert!(has_note(&out, Severity::Info, "power-F_Cu.gtl, plated.drl"));
    // A folder with one board's files needs no such name.
    let alone = [layer("a", "one-F_Cu.gtl"), drill("plated.drl", 10, "")];
    let (found, out) = holes("one-F_Cu.gtl", &alone);
    assert_eq!(found, [10.0]);
    assert!(!has_note(&out, Severity::Warning, says));
}

/// One layer of copper with `body` as the profile's operations, after a 50 by 50 mm board edge.
/// Original hand-written CC0 geometry.
fn with_profile(body: &str) -> ReadOutcome {
    let head = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\nG01*\nG75*\n";
    let edge = "X0Y0D02*\nX50000000Y0D01*\nX50000000Y50000000D01*\nX0Y50000000D01*\nX0Y0D01*\n";
    let file = |name: &str, body: &str| SetFile {
        name: name.into(),
        bytes: format!("{head}{body}M02*\n").into_bytes(),
    };
    let files = vec![
        file("a.gtl", "X5000000Y5000000D03*\n"),
        file("a.gm1", &format!("{edge}{body}")),
    ];
    read_files("profile", "a.gtl", files)
}

// A D-shaped cutout, 20 mm wide, whose curved side has a radius of 100 mm: the whole circle lies
// far outside the board, the cutout within it.
#[test]
fn a_cutout_with_a_flat_arc_stays_in_the_board() {
    let out = with_profile(
        "X35000000Y20000000D02*\nX35000000Y15000000D01*\nX15000000Y15000000D01*\n\
         X15000000Y20000000D01*\nG02*\nX35000000Y20000000I10000000J-99498744D01*\n",
    );
    assert_eq!(out.board.outline.cutouts.len(), 1);
    assert_eq!(out.board.outline.cutouts[0].segments.len(), 4);
    assert!(!out.notes.iter().any(|n| n.message.contains("outside")));
    // One that does lie outside is still omitted with its note.
    let out = with_profile(
        "X60000000Y20000000D02*\nX65000000Y20000000D01*\nX65000000Y25000000D01*\n\
         X60000000Y20000000D01*\n",
    );
    assert!(out.board.outline.cutouts.is_empty());
    assert!(has_note(
        &out,
        Severity::Dropped,
        "1 closed path(s) outside"
    ));
}

// Two triangles that fill one 4 mm square from opposite corners have the same box and area. The
// first one drawn again, the other way round and as a region, is the same path.
#[test]
fn two_cutouts_of_one_size_in_one_box_are_both_kept() {
    let first = "X10000000Y10000000D02*\nX14000000Y10000000D01*\nX10000000Y14000000D01*\n\
                 X10000000Y10000000D01*\n";
    let second = "X14000000Y14000000D02*\nX10000000Y14000000D01*\nX14000000Y10000000D01*\n\
                  X14000000Y14000000D01*\n";
    let again = "G36*\nX10000000Y14000000D02*\nX14000000Y10000000D01*\nX10000000Y10000000D01*\n\
                 X10000000Y14000000D01*\nG37*\n";
    let cutouts = |body: &str| with_profile(body).board.outline.cutouts.len();
    assert_eq!(cutouts(&format!("{first}{again}")), 1);
    assert_eq!(cutouts(&format!("{again}{second}")), 2);
}

// Original hand-written CC0 geometry: the board's edge again, once 0.03 mm inside the first one and
// once 0.3 mm inside it. The first is the edge drawn twice, the second a real path.
#[test]
fn the_edge_drawn_again_is_no_cutout() {
    let ring = |low: u32, high: u32| {
        format!(
            "X{low}Y{low}D02*\nX{high}Y{low}D01*\nX{high}Y{high}D01*\nX{low}Y{high}D01*\n\
             X{low}Y{low}D01*\n"
        )
    };
    let says = "1 closed path(s) along the whole edge of the board were omitted";
    let near = with_profile(&ring(30_000, 49_970_000));
    assert!(near.board.outline.cutouts.is_empty());
    assert!(has_note(&near, Severity::Warning, says));
    let far = with_profile(&ring(300_000, 49_700_000));
    assert_eq!(far.board.outline.cutouts.len(), 1);
    assert!(!has_note(&far, Severity::Warning, says));
}

// Original hand-written CC0 geometry: one round cutout as an arc and as a polygon of 24 corners on
// it, whose sides leave the arc by 0.017 mm.
#[test]
fn a_cutout_as_an_arc_and_as_short_lines_is_one() {
    let mut body = String::from(
        "G75*\nX22000000Y20000000D02*\nG03*\nX22000000Y20000000I-2000000J0D01*\nG01*\n",
    );
    for i in 0..=24 {
        let turn = f64::from(i % 24) * PI / 12.0;
        let at = |c: f64| ((20.0 + 2.0 * c) * 1e6).round();
        let draw = if i == 0 { "D02" } else { "D01" };
        body += &format!("X{}Y{}{draw}*\n", at(turn.cos()), at(turn.sin()));
    }
    let cutouts = with_profile(&body).board.outline.cutouts;
    assert_eq!(cutouts.len(), 1);
}

/// A set whose outline has a name that says nothing: `top.gtl` holds a 10 mm track, and each
/// further file is given with its commands.
fn unnamed(files: &[(&str, &str)]) -> ReadOutcome {
    let head = "%FSLAX24Y24*%\n%MOMM*%\n%ADD10C,0.5*%\nD10*\n";
    let file = |name: &str, body: &str| SetFile {
        name: name.to_string(),
        bytes: format!("{head}{body}M02*\n").into_bytes(),
    };
    let mut set = vec![file("top.gtl", "X50000Y30000D02*\nX150000Y70000D01*\n")];
    set.extend(files.iter().map(|(name, body)| file(name, body)));
    read_set("top.gtl", &set).unwrap_or_else(|e| panic!("{e}"))
}

const EDGE: &str = "X20000Y20000D02*\nX180000Y20000D01*\nX180000Y80000D01*\n\
                    X20000Y80000D01*\nX20000Y20000D01*\n";

#[test]
fn the_only_drawing_around_the_copper_is_the_outline() {
    let out = unnamed(&[
        ("board.xyz", EDGE),
        // A drawing beside the copper.
        ("notes.xyz", "X20000Y90000D02*\nX180000Y90000D01*\n"),
    ]);
    assert_eq!(out.board.outline.outer.segments.len(), 4);
    let said = |words: &str| out.notes.iter().any(|n| n.message.contains(words));
    assert!(said("we read board.xyz as the board outline"));
    assert!(said("say what they are for: notes.xyz"));
}

/// A drawing without a role can hold the outlines of parts beside the board's edge.
#[test]
fn only_the_edge_is_taken_from_a_drawing_without_a_role() {
    let part = "X50000Y40000D02*\nX70000Y40000D01*\nX70000Y50000D01*\nX50000Y50000D01*\n\
                X50000Y40000D01*\n";
    let drawing = format!("{EDGE}{part}");
    let out = unnamed(&[("board.xyz", drawing.as_str())]);
    assert_eq!(out.board.outline.outer.segments.len(), 4);
    assert!(out.board.outline.cutouts.is_empty());
    assert!(has_note(
        &out,
        Severity::Warning,
        "1 closed path(s) inside it were not read as cutouts"
    ));
}

/// A file that cannot be read could be the outline as well as the other one.
#[test]
fn no_outline_is_chosen_beside_a_file_that_cannot_be_read() {
    // A macro that is none is found only when the file is read in full.
    let out = unnamed(&[("board.xyz", EDGE), ("other.xyz", "%AMBAD*nonsense*%\n")]);
    assert!(out.board.outline.outer.segments.is_empty());
    assert!(has_note(&out, Severity::Warning, "other.xyz was omitted"));
    assert!(has_note(
        &out,
        Severity::Warning,
        "board.xyz was not taken for the board outline"
    ));
}

#[test]
fn an_outline_that_is_not_certain_stays_unread() {
    let frame = "X0Y0D02*\nX990000Y0D01*\nX990000Y990000D01*\nX0Y990000D01*\nX0Y0D01*\n";
    let area = format!("G36*\n{EDGE}G37*\n");
    let flash = format!("{EDGE}X30000Y30000D03*\n");
    for files in [
        // Two files have the same right to it.
        vec![("one.xyz", EDGE), ("two.xyz", EDGE)],
        // The frame of a sheet, a filled area such as a copper plane, and pads.
        vec![("one.xyz", frame)],
        vec![("one.xyz", area.as_str())],
        vec![("one.xyz", flash.as_str())],
    ] {
        let out = unnamed(&files);
        assert!(out.board.outline.outer.segments.is_empty(), "{files:?}");
    }
}
