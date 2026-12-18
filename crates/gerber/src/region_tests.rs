//! Paired CC0 exports: compare saved pours, excluding plotted tracks and pad flashes.

use std::collections::BTreeMap;
use std::path::Path;

use board_model::{CopperItem, InputFormat};

use crate::layer::{self, Path as ObjectPath};
use crate::shape::{self, Area};

fn totals(areas: &[Area]) -> (f64, usize, usize) {
    (
        areas
            .iter()
            .map(|a| {
                shape::contour_area(&a.outer).abs()
                    - a.holes
                        .iter()
                        .map(|h| shape::contour_area(h).abs())
                        .sum::<f64>()
            })
            .sum(),
        areas.len(),
        areas.iter().map(|a| a.holes.len()).sum(),
    )
}

fn compare(folder: &str, board: &str) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let bytes =
        std::fs::read(root.join(format!("../kicad-pcb/tests/boards/{board}.kicad_pcb"))).unwrap();
    let expected = kicad_pcb::KiCad.read(&bytes).unwrap();
    let mut zones: BTreeMap<String, Vec<Area>> = BTreeMap::new();
    for item in expected.board.copper {
        if let CopperItem::Region {
            contour,
            holes,
            net: Some(net),
            ..
        } = item
        {
            zones.entry(net).or_default().push(Area {
                outer: contour,
                holes,
            });
        }
    }
    let mut plotted: BTreeMap<String, Vec<Area>> = BTreeMap::new();
    for entry in std::fs::read_dir(root.join("tests/boards").join(folder)).unwrap() {
        let entry = entry.unwrap();
        if !entry.path().is_file() {
            continue;
        }
        let bytes = std::fs::read(entry.path()).unwrap();
        let Ok(file) = layer::read(&bytes) else {
            continue;
        };
        if !file
            .function
            .as_ref()
            .is_some_and(|f| f.first().is_some_and(|s| s == "Copper"))
        {
            continue;
        }
        let nets: std::collections::BTreeSet<_> = file
            .objects
            .iter()
            .filter(|o| matches!(o.path, Some(ObjectPath::Region(_))) && o.dark)
            .filter_map(|o| o.net.as_deref().map(str::to_owned))
            .collect();
        for net in nets {
            let objects: Vec<_> = file
                .objects
                .iter()
                .filter(|o| {
                    !o.dark
                        || (matches!(o.path, Some(ObjectPath::Region(_)))
                            && o.net.as_deref() == Some(net.as_str()))
                })
                .cloned()
                .collect();
            plotted
                .entry(net)
                .or_default()
                .extend(crate::assemble::image(&objects).unwrap());
        }
    }
    assert_eq!(
        zones.keys().collect::<Vec<_>>(),
        plotted.keys().collect::<Vec<_>>(),
        "{folder}"
    );
    for (net, expected) in zones {
        // Coordinates come from the paired files' saved fills, not new board measurements.
        // Normalize KiCad's cut-in contours too, so holes are counted geometrically.
        let expected: Vec<_> = expected
            .iter()
            .flat_map(|a| shape::render(&[(true, a)]).unwrap())
            .collect();
        let got = totals(plotted.get(&net).unwrap());
        let want = totals(&expected);
        assert!(
            (got.0 - want.0).abs() <= 0.01,
            "{folder} {net}: {got:?} vs {want:?}"
        );
        assert_eq!((got.1, got.2), (want.1, want.2), "{folder} {net}");
    }
}

#[test]
fn all_features_saved_pours_agree() {
    compare("kicad-all-features", "k10-all-features");
}

#[test]
fn oval_drills_saved_pours_agree() {
    compare("kicad-oval-drills", "k10-oval-drills");
}

#[test]
fn via_fill_saved_pours_agree() {
    compare("k10-via-fill", "k10-via-fill");
}

#[test]
fn cut_in_and_later_clear_leave_one_island_with_two_holes() {
    // Constructed millimeter coordinates: a 10 x 10 square with a doubled bridge
    // to a 2 x 2 hole, followed by a separate 1 x 1 LPC clearing.
    let file = layer::read(b"%FSLAX46Y46*%%MOMM*%G36*X0Y0D02*X10000000Y0D01*X10000000Y10000000D01*X0Y10000000D01*X0Y5000000D01*X2000000Y5000000D01*X2000000Y7000000D01*X4000000Y7000000D01*X4000000Y5000000D01*X2000000Y5000000D01*X0Y5000000D01*X0Y0D01*G37*%LPC*%G36*X6000000Y6000000D02*X7000000Y6000000D01*X7000000Y7000000D01*X6000000Y7000000D01*X6000000Y6000000D01*G37*M02*").unwrap();
    let before = totals(&file.objects[0].areas);
    assert_eq!((before.1, before.2), (1, 1));
    assert!((before.0 - 96.0).abs() < 0.001);
    let result = totals(&crate::assemble::image(&file.objects).unwrap());
    assert_eq!((result.1, result.2), (1, 2));
    assert!((result.0 - 95.0).abs() < 0.001);
}
