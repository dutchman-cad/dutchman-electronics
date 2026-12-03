//! The Gerber reader's overlays against those of the board's own reader (#198): the fab outputs of
//! a test board, read as a Gerber set, must draw what the board's reader draws for it, area by
//! area, within a stated tolerance.
//!
//! For each face (copper, finish, mask and silkscreen per side, inner copper in stack order) the
//! two drawings are compared by the area of their symmetric difference divided by the length of
//! the longer outline: the mean distance by which the two outlines are apart. Arcs are flattened
//! differently by the two paths (Gerber apertures and the readers' chords), so this is never zero.
#![cfg(feature = "gerber")]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::path::Path;

use dutchman_electronics::overlay::Copper;
use dutchman_electronics::package::{build_selected, Selection};
use geo::{Area, BooleanOps, Coord, Euclidean, Length, LineString, MultiPolygon, Polygon, Rect};
use serde_json::Value;

/// One drawing per face: the areas of its overlays united.
fn drawings(path: &Path, parameters: &[(String, String)]) -> BTreeMap<String, MultiPolygon> {
    let bytes = std::fs::read(path).unwrap();
    let selection = Selection {
        copper: Copper::All,
        ..Selection::default()
    };
    let package = build_selected(path, &bytes, parameters, &[], &selection).unwrap();
    // Inner layers are numbered from the top: a set without a job file knows their order, not
    // their heights.
    let mut inner: Vec<f64> = package.manifest["overlays"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|o| o["side"] == "inner")
        .map(|o| o["z"].as_f64().unwrap())
        .collect();
    inner.sort_by(|a, b| b.total_cmp(a));
    inner.dedup();
    let mut out: BTreeMap<String, MultiPolygon> = BTreeMap::new();
    for o in package.manifest["overlays"].as_array().unwrap() {
        // The readers split a face differently (the KiCad reader draws pads apart, and its mask
        // and silkscreen flat), so the drawings are compared per face.
        let kind = o["kind"].as_str().unwrap();
        let side = o["side"].as_str().unwrap_or("-");
        let name = o["name"].as_str().unwrap_or_default();
        let key = if name.starts_with("Finish") {
            format!("finish {side}")
        } else if side == "inner" {
            let z = o["z"].as_f64().unwrap();
            let n = inner.iter().position(|h| *h == z).unwrap() + 1;
            format!("{kind} inner {n}")
        } else {
            format!("{kind} {side}")
        };
        let polygons: Vec<Polygon> = o["areas"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| {
                Polygon::new(
                    ring(&a["outer"]),
                    a["holes"].as_array().unwrap().iter().map(ring).collect(),
                )
            })
            .collect();
        let shape = MultiPolygon::new(polygons);
        let entry = out.entry(key).or_insert_with(|| MultiPolygon::new(vec![]));
        *entry = entry.union(&shape);
    }
    out
}

fn ring(points: &Value) -> LineString {
    LineString::new(
        points
            .as_array()
            .unwrap()
            .iter()
            .map(|p| Coord {
                x: p[0].as_f64().unwrap(),
                y: p[1].as_f64().unwrap(),
            })
            .collect(),
    )
}

fn perimeter(shape: &MultiPolygon) -> f64 {
    shape
        .iter()
        .map(|p| {
            Euclidean.length(p.exterior())
                + p.interiors()
                    .iter()
                    .map(|r| Euclidean.length(r))
                    .sum::<f64>()
        })
        .sum()
}

/// For every face: (key, reference area, mean outline distance in mm). Nothing inside `left_out`
/// is compared.
fn compare(
    reference: &BTreeMap<String, MultiPolygon>,
    gerber: &BTreeMap<String, MultiPolygon>,
    left_out: &MultiPolygon,
) -> Vec<(String, f64, f64)> {
    let empty = MultiPolygon::new(vec![]);
    let mut keys: Vec<&String> = reference.keys().chain(gerber.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .map(|k| {
            let a = reference.get(k).unwrap_or(&empty).difference(left_out);
            let b = gerber.get(k).unwrap_or(&empty).difference(left_out);
            // Ink is printed only where the mask is: the KiCad reader's drawing keeps silkscreen
            // over mask openings that every other board's drawing leaves out.
            let (a, b) = match k.strip_prefix("silkscreen ") {
                Some(side) => {
                    let mask = reference.get(&format!("mask {side}")).unwrap_or(&empty);
                    (a.intersection(mask), b.intersection(mask))
                }
                None => (a, b),
            };
            let diff = a.xor(&b).unsigned_area();
            let length = perimeter(&a).max(perimeter(&b)).max(1e-9);
            (k.clone(), a.unsigned_area(), diff / length)
        })
        .collect()
}

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap()
}

/// Checks one set against its board: the same faces, each within its tolerance in mm.
fn check(
    board: &str,
    project: &[(String, String)],
    set: &str,
    left_out: &MultiPolygon,
    tolerance: impl Fn(&str) -> f64,
) {
    let reference = drawings(&root().join(board), project);
    let gerber = drawings(&root().join(set), &[]);
    let found = compare(&reference, &gerber, left_out);
    let report: Vec<String> = found
        .iter()
        .map(|(k, area, d)| format!("{k}: {area:.3} mm², mean distance {d:.5} mm"))
        .collect();
    let report = report.join("\n");
    println!("{set}\n{report}");
    assert_eq!(
        reference.keys().collect::<Vec<_>>(),
        gerber.keys().collect::<Vec<_>>(),
        "{set}: the faces differ\n{report}"
    );
    for (key, area, distance) in &found {
        let limit = tolerance(key);
        assert!(*area > 0.0, "{set}: {key} is empty\n{report}");
        assert!(
            *distance <= limit,
            "{set}: {key} is {distance:.5} mm off, more than {limit} mm\n{report}"
        );
    }
}

/// The stated tolerance for KiCad's sets: 0.02 mm of mean outline distance per face (the sets give
/// coordinates to 0.000001 mm in the Gerbers and 0.001 mm in the drill files). What is left at
/// that scale is not the Gerber reader's: the KiCad reader cuts plated holes 0.0127 mm smaller in
/// copper (KiCad's own STEP bore) and flattens arc tracks with coarser chords (0.016 mm on the arc
/// track of k10-all-features), and the overlays of a board that is not KiCad's stop the solder
/// mask 0.0144 mm inside a rounded outline, as for Altium boards. Measured: at most 0.0128 mm.
const KICAD_TOLERANCE: f64 = 0.02;

#[cfg(feature = "kicad")]
#[test]
fn kicad_all_features_gerbers_draw_what_the_kicad_reader_draws() {
    // KiCad resolved the project's text variable (k10-all-features.kicad_pro) in the Gerbers.
    check(
        "kicad-pcb/tests/boards/k10-all-features.kicad_pcb",
        &[("PCB_NUMBER".to_string(), "DN-0100".to_string())],
        "gerber/tests/boards/kicad-all-features/k10-all-features-job.gbrjob",
        &MultiPolygon::new(vec![]),
        |_| KICAD_TOLERANCE,
    );
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_oval_drills_gerbers_draw_what_the_kicad_reader_draws() {
    check(
        "kicad-pcb/tests/boards/k10-oval-drills.kicad_pcb",
        &[],
        "gerber/tests/boards/kicad-oval-drills/k10-oval-drills-job.gbrjob",
        &MultiPolygon::new(vec![]),
        |_| KICAD_TOLERANCE,
    );
}

/// The stated tolerance for Altium's set: 0.02 mm for copper, finish and mask (measured: at most
/// 0.0024 mm; Altium's Gerbers give 0.00001 mm, its drill files 0.0001 mm).
const ALTIUM_TOLERANCE: f64 = 0.02;

/// 0.1 mm for silkscreen (measured: 0.052 mm top, 0.086 mm bottom). The Gerbers are Altium's own
/// drawing of its texts, and the Altium reader's stroke-font glyphs (the designators, "DUTCHMAN
/// NODE 1") and its inverted text frame ("INV") differ from them by up to 0.34 mm² a glyph, on
/// either side: the difference is in the Altium reader's texts, not in this reader.
const ALTIUM_INK_TOLERANCE: f64 = 0.1;

#[cfg(feature = "altium")]
#[test]
fn altium_all_features_gerbers_draw_what_the_altium_reader_draws() {
    // The Gerbers were made at step 14: step 15's three pads (OCT, RND and SQH, see
    // altium-pcbdoc/tests/boards/README.txt) came later, so the squares round them are left out.
    let left_out = MultiPolygon::new(
        [(28.3, 8.7), (34.1, 6.7), (39.6, 4.9)]
            .iter()
            .map(|&(x, y)| {
                Rect::new(
                    Coord {
                        x: x - 2.0,
                        y: y - 2.0,
                    },
                    Coord {
                        x: x + 2.0,
                        y: y + 2.0,
                    },
                )
                .to_polygon()
            })
            .collect(),
    );
    check(
        "altium-pcbdoc/tests/boards/all-features.PcbDoc",
        &[],
        "gerber/tests/boards/altium-all-features/all-features_Copper_Signal_Top.gbr",
        &left_out,
        |face| {
            if face.starts_with("silkscreen") {
                ALTIUM_INK_TOLERANCE
            } else {
                ALTIUM_TOLERANCE
            }
        },
    );
}
