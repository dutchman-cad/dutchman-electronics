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
use geo::{Area, BooleanOps, Coord, Euclidean, Length, LineString, MultiPolygon, Polygon};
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

/// For every face: (key, reference area, mean outline distance in mm).
fn compare(
    reference: &BTreeMap<String, MultiPolygon>,
    gerber: &BTreeMap<String, MultiPolygon>,
) -> Vec<(String, f64, f64)> {
    let empty = MultiPolygon::new(vec![]);
    let mut keys: Vec<&String> = reference.keys().chain(gerber.keys()).collect();
    keys.sort();
    keys.dedup();
    keys.into_iter()
        .map(|k| {
            let a = reference.get(k).unwrap_or(&empty);
            let b = gerber.get(k).unwrap_or(&empty);
            // Ink is printed only where the mask is: the KiCad reader's drawing keeps silkscreen
            // over mask openings that every other board's drawing leaves out.
            let (a, b) = match k.strip_prefix("silkscreen ") {
                Some(side) => {
                    let mask = reference.get(&format!("mask {side}")).unwrap_or(&empty);
                    (a.intersection(mask), b.intersection(mask))
                }
                None => (a.clone(), b.clone()),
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
fn check(board: &str, project: &[(String, String)], set: &str, tolerance: impl Fn(&str) -> f64) {
    let reference = drawings(&root().join(board), project);
    let gerber = drawings(&root().join(set), &[]);
    let found = compare(&reference, &gerber);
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
        |_| KICAD_TOLERANCE,
    );
}

/// The stated tolerance for Altium's set: 0.02 mm for copper, finish and mask (measured: at most
/// 0.0074 mm, on the inner planes; Altium's Gerbers give 0.00001 mm, its drill files 0.0001 mm).
const ALTIUM_TOLERANCE: f64 = 0.02;

/// 0.04 mm for silkscreen (measured: 0.0147 mm top, 0.0272 mm bottom). The Gerbers are Altium's
/// own drawing of its texts, and what is left is in the letter shapes, not in this reader: the
/// package draws Altium's Default stroke font (the designators, "DUTCHMAN NODE 1", "v1 CC0") in
/// Roman Simplex on Altium's grid, and Altium's own Default glyphs differ ("1" alone, with its
/// foot, is 0.1 mm² a glyph); Sans Serif and Serif are Altium's Hershey shapes, but their
/// advances are a fitted factor per kind of character, so "Serif" is up to 0.06 mm off per
/// letter.
const ALTIUM_INK_TOLERANCE: f64 = 0.04;

#[cfg(feature = "altium")]
#[test]
fn altium_all_features_gerbers_draw_what_the_altium_reader_draws() {
    // Altium resolved the project's parameters (all-features.PrjPcb, see the set's README.txt)
    // in ".PCBNumber" and ".BoardRevision".
    check(
        "altium-pcbdoc/tests/boards/all-features.PcbDoc",
        &[
            ("PCBNumber".to_string(), "DN-0001".to_string()),
            ("BoardRevision".to_string(), "A".to_string()),
        ],
        "gerber/tests/boards/altium-all-features/all-features_Copper_Signal_Top.gbr",
        |face| {
            if face.starts_with("silkscreen") {
                ALTIUM_INK_TOLERANCE
            } else {
                ALTIUM_TOLERANCE
            }
        },
    );
}

/// The files of one of the gerber crate's sets (tests/boards/<name>), by name.
fn set_files(name: &str) -> Vec<(String, Vec<u8>)> {
    let dir = root().join("gerber/tests/boards").join(name);
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| {
            (
                e.file_name().to_string_lossy().into_owned(),
                std::fs::read(e.path()).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

/// The parts of the X3 component layers of a KiCad set against those of the board read by the
/// KiCad reader: designator, footprint, value, side, place within 0.001 mm and rotation.
#[cfg(feature = "kicad")]
fn same_placements(board: &str, set: &str, job: &str) {
    use dutchman_electronics::board_model::InputFormat;
    let bytes = std::fs::read(root().join(board)).unwrap();
    let kicad = dutchman_electronics::kicad_pcb::KiCad.read(&bytes).unwrap();
    let files: Vec<dutchman_electronics::gerber::SetFile> = set_files(set)
        .into_iter()
        .map(|(name, bytes)| dutchman_electronics::gerber::SetFile { name, bytes })
        .collect();
    let gerber = dutchman_electronics::gerber::read_set(job, &files).unwrap();
    let mut a = kicad.board.components.clone();
    let mut b = gerber.board.components.clone();
    assert!(!a.is_empty());
    a.sort_by(|x, y| x.designator.cmp(&y.designator));
    b.sort_by(|x, y| x.designator.cmp(&y.designator));
    assert_eq!(a.len(), b.len());
    for (k, g) in a.iter().zip(&b) {
        assert_eq!(
            (&k.designator, &k.footprint, &k.comment, k.side),
            (&g.designator, &g.footprint, &g.comment, g.side)
        );
        let turn = (k.rotation_deg - g.rotation_deg).rem_euclid(360.0);
        assert!(
            (k.at.x - g.at.x).abs() < 1e-3
                && (k.at.y - g.at.y).abs() < 1e-3
                && turn.min(360.0 - turn) < 1e-6,
            "{}: KiCad {:?} {}, Gerber {:?} {}",
            k.designator,
            k.at,
            k.rotation_deg,
            g.at,
            g.rotation_deg
        );
        assert!(g.fitted && g.models.is_empty() && g.height.is_none());
    }
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_all_features_component_layers_place_the_boards_parts() {
    same_placements(
        "kicad-pcb/tests/boards/k10-all-features.kicad_pcb",
        "kicad-all-features",
        "k10-all-features-job.gbrjob",
    );
}

#[cfg(feature = "kicad")]
#[test]
fn kicad_oval_drills_component_layers_place_the_boards_parts() {
    // U2 on the bottom, turned 150: a bottom-side rotation other than 90 or -90.
    same_placements(
        "kicad-pcb/tests/boards/k10-oval-drills.kicad_pcb",
        "kicad-oval-drills",
        "k10-oval-drills-job.gbrjob",
    );
}

/// A copy of the kicad-all-features set in a folder of its own, its top component layer changed
/// by `edit`, built as a package with `bodies`.
fn package_of_edited_set(
    tag: &str,
    edit: impl Fn(String) -> String,
    bodies: dutchman_electronics::standard::Bodies,
) -> Value {
    let dir = std::env::temp_dir().join(format!("de-x3-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, bytes) in set_files("kicad-all-features") {
        let bytes = if name == "k10-all-features-top-pos.gbr" {
            edit(String::from_utf8(bytes).unwrap()).into_bytes()
        } else {
            bytes
        };
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    let job = dir.join("k10-all-features-job.gbrjob");
    let bytes = std::fs::read(&job).unwrap();
    let selection = Selection {
        bodies,
        ..Selection::default()
    };
    let package = build_selected(&job, &bytes, &[], &[], &selection).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    package.manifest
}

fn part<'a>(manifest: &'a Value, name: &str) -> Option<&'a Value> {
    manifest["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
}

#[test]
fn a_component_layers_height_sizes_the_standard_body() {
    use dutchman_electronics::standard::Bodies;
    // R1 gets `.CHgt,0.8`; R2 and R3 have none.
    let manifest = package_of_edited_set(
        "height",
        |t| {
            t.replace(
                "%TO.CRot,0*%\r\nX115000000Y-158000000D03*",
                "%TO.CHgt,0.8*%\r\n%TO.CRot,0*%\r\nX115000000Y-158000000D03*",
            )
        },
        Bodies::Standard,
    );
    // The parts' own pads (`.P` on the outer copper) give the three 0603 parts standard bodies.
    for name in ["R1", "R2", "R3", "R1 leads", "R2 leads", "R3 leads"] {
        let p = part(&manifest, name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(p["model_source"], "standard", "{name}");
    }
    let notes = |name: &str| part(&manifest, name).unwrap()["notes"].to_string();
    assert!(
        notes("R1").contains(
            "height 0.800 mm, the part's height as the file gives it (.CHgt in a Gerber set), \
             in place of the standard 0.450 mm"
        ),
        "{}",
        notes("R1")
    );
    for name in ["R1 leads", "R2", "R3"] {
        assert!(!notes(name).contains(".CHgt"), "{name}");
    }
    // R1's body is a model of its own; R2 and R3 share theirs.
    assert_ne!(
        part(&manifest, "R1").unwrap()["model"],
        part(&manifest, "R2").unwrap()["model"]
    );
    assert_eq!(
        part(&manifest, "R2").unwrap()["model"],
        part(&manifest, "R3").unwrap()["model"]
    );
}

#[test]
fn bodies_none_places_no_body_for_a_gerber_set() {
    use dutchman_electronics::package::{GROUP_BOTTOM, GROUP_TOP};
    use dutchman_electronics::standard::Bodies;
    let manifest = package_of_edited_set("none", |t| t, Bodies::None);
    let bodies = manifest["parts"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|p| p["group"] == GROUP_TOP || p["group"] == GROUP_BOTTOM)
        .count();
    assert_eq!(bodies, 0);
    assert!(manifest["missing_models"].as_array().unwrap().is_empty());
    let with = package_of_edited_set("standard", |t| t, Bodies::Standard);
    assert!(part(&with, "R1").is_some());
}

/// We measure the saved copper, since the neutral model and Gerber exports do not
/// retain editable thermal rules. Restricting the comparison to the pad's
/// neighborhood prevents unrelated copper from hiding a missing spoke.
#[cfg(feature = "kicad")]
fn thermal_measurements(shape: &MultiPolygon, center: Coord) -> (usize, f64, f64) {
    use geo::{Contains, Point};
    let copper = |x: f64, y: f64| shape.contains(&Point::new(center.x + x, center.y + y));
    let radius = 1.05;
    let samples: Vec<bool> = (0..1440)
        .map(|i| {
            let angle = f64::from(i) * std::f64::consts::TAU / 1440.0;
            copper(radius * angle.cos(), radius * angle.sin())
        })
        .collect();
    let count = samples
        .iter()
        .zip(samples.iter().cycle().skip(1))
        .filter(|(a, b)| !**a && **b)
        .count();
    let boundary = |inside: f64, outside: f64, at: &dyn Fn(f64) -> bool| {
        let (mut a, mut b) = (inside, outside);
        assert!(at(a));
        assert!(!at(b));
        for _ in 0..32 {
            let mid = (a + b) / 2.0;
            if at(mid) {
                a = mid;
            } else {
                b = mid;
            }
        }
        (a + b) / 2.0
    };
    let diagonal = std::f64::consts::FRAC_1_SQRT_2;
    // Cross each spoke perpendicular to its 45-degree centerline, outside
    // the 0.8 mm pad radius and inside the 1.3 mm clearance radius.
    let mut widths = Vec::new();
    for (sx, sy) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
        let at = |t| {
            copper(
                sx * radius * diagonal - sy * t * diagonal,
                sy * radius * diagonal + sx * t * diagonal,
            )
        };
        let width = boundary(0.0, 0.45, &at) - boundary(0.0, -0.45, &at);
        widths.push(width);
    }
    for width in &widths {
        assert!(
            (width - widths[0]).abs() <= 0.001,
            "unequal spokes: {widths:?}"
        );
    }
    // On the horizontal axis there is no spoke. Measure the two copper
    // boundaries directly rather than interpreting a saved rule as geometry.
    let pad_edge = boundary(0.7, 1.0, &|x| copper(x, 0.0));
    let pour_edge = boundary(1.5, 1.0, &|x| copper(x, 0.0));
    (count, widths[0], pour_edge - pad_edge)
}

#[cfg(feature = "kicad")]
#[test]
fn thermal_spokes_and_local_filled_area_agree_with_kicad() {
    use geo::polygon;
    // k10-all-features.README.txt: J1 is at page (115,128), with four
    // 0.5 mm spokes and a 0.5 mm gap. Model coordinates have Y up.
    let center = Coord {
        x: 115.0,
        y: -128.0,
    };
    let reference = drawings(
        &root().join("kicad-pcb/tests/boards/k10-all-features.kicad_pcb"),
        &[("PCB_NUMBER".to_string(), "DN-0100".to_string())],
    );
    let reference = reference.get("copper top").unwrap();
    let expected = thermal_measurements(reference, center);
    assert_eq!(expected.0, 4);
    assert!((expected.1 - 0.5).abs() <= 0.001, "{expected:?}");
    assert!((expected.2 - 0.5).abs() <= 0.001, "{expected:?}");
    // The gap's faceted outer boundary is compared with the source below;
    // its nominal rule is not substituted for the saved filled geometry.
    let window = MultiPolygon::new(vec![polygon![
        (x: 113.0, y: -130.0), (x: 117.0, y: -130.0),
        (x: 117.0, y: -126.0), (x: 113.0, y: -126.0),
    ]]);
    // Exclude the bore: the two readers intentionally use different plated
    // drill diameters for overlays (see KICAD_TOLERANCE above).
    let bore = MultiPolygon::new(vec![polygon![
        (x: 114.5, y: -128.5), (x: 115.5, y: -128.5),
        (x: 115.5, y: -127.5), (x: 114.5, y: -127.5),
    ]]);
    let window = window.difference(&bore);
    let reference_area = reference.intersection(&window);
    for folder in ["kicad-all-features", "kicad-all-features-plain"] {
        // These exports keep filled copper rather than editable thermal
        // parameters, so we compare the filled area and its measured spokes.
        let entry = if folder == "kicad-all-features" {
            "k10-all-features-job.gbrjob"
        } else {
            "k10-all-features-F_Cu.gtl"
        };
        let path = root().join(format!("gerber/tests/boards/{folder}/{entry}"));
        let got = drawings(&path, &[]);
        let got = got.get("copper top").unwrap();
        let measured = thermal_measurements(got, center);
        assert_eq!(measured.0, expected.0, "{folder}");
        assert!(
            (measured.1 - expected.1).abs() <= 0.001,
            "{folder}: {measured:?} vs {expected:?}"
        );
        assert!(
            (measured.2 - expected.2).abs() <= 0.001,
            "{folder}: {measured:?} vs {expected:?}"
        );
        let area = got.intersection(&window);
        let difference = reference_area.xor(&area).unsigned_area();
        println!(
            "{folder}: spokes/width/gap {measured:?}, reference {expected:?}; local area {} vs {} mm2, difference {difference} mm2",
            area.unsigned_area(),
            reference_area.unsigned_area()
        );
        assert!(
            difference <= 0.01,
            "{folder}: local copper differs by {difference} mm2"
        );
    }
}

#[cfg(feature = "kicad")]
#[test]
fn saved_thermal_geometry_agrees_between_kicad_versions() {
    // Both README files specify the same board, with the pad at (115,-115).
    let center = Coord {
        x: 115.0,
        y: -115.0,
    };
    let older = drawings(
        &root().join("kicad-pcb/tests/boards/zone-thermal.kicad_pcb"),
        &[],
    );
    let newer = drawings(
        &root().join("kicad-pcb/tests/boards/k10-zone-thermal.kicad_pcb"),
        &[],
    );
    let older = older.get("copper top").unwrap();
    let newer = newer.get("copper top").unwrap();
    let expected = thermal_measurements(older, center);
    let got = thermal_measurements(newer, center);
    assert_eq!(expected.0, 4);
    assert_eq!(got.0, expected.0);
    assert!(
        (got.1 - expected.1).abs() <= 0.001,
        "{got:?} vs {expected:?}"
    );
    assert!(
        (got.2 - expected.2).abs() <= 0.001,
        "{got:?} vs {expected:?}"
    );
    assert!(older.xor(newer).unsigned_area() <= 0.01);
}
