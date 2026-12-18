//! Compare the protection-bearing exports of our CC0 via fixture in the STEP package.
#![cfg(all(feature = "kicad", feature = "odbpp"))]
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::collections::BTreeMap;
use std::path::Path;

use board_model::{Board, CopperItem, InputFormat};
use dutchman_electronics::package::{build_selected, Selection};

const TOLERANCE: f64 = 0.001;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}

// Follow surface -> placement -> point so a global radius count cannot hide a fill
// assigned to the wrong via. Heights are intentionally not compared: the ODB++ export
// rounds its stack to 1.58 mm, while the native board uses the default 1.6 mm.
fn cylinders(step: &str) -> Vec<(f64, f64, f64)> {
    let entities: BTreeMap<_, _> = step
        .lines()
        .filter_map(|line| line.strip_prefix('#')?.split_once('='))
        .collect();
    let mut result = Vec::new();
    for entity in entities.values() {
        let Some(surface) = entity.strip_prefix("CYLINDRICAL_SURFACE('',#") else {
            continue;
        };
        let (axis, radius) = surface.trim_end_matches(");").split_once(',').unwrap();
        let placement = entities[axis]
            .strip_prefix("AXIS2_PLACEMENT_3D('',#")
            .unwrap();
        let point = placement.split_once(',').unwrap().0;
        let coordinates: Vec<f64> = entities[point]
            .strip_prefix("CARTESIAN_POINT('',(")
            .unwrap()
            .trim_end_matches("));")
            .split(',')
            .map(|number| number.parse().unwrap())
            .collect();
        result.push((
            coordinates[0],
            coordinates[1],
            radius.parse::<f64>().unwrap(),
        ));
    }
    result.sort_by(|a, b| {
        a.0.total_cmp(&b.0)
            .then(a.1.total_cmp(&b.1))
            .then(a.2.total_cmp(&b.2))
    });
    result
}

fn protection(board: &Board) -> Vec<(f64, f64, bool, bool)> {
    let mut result: Vec<_> = board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Via { at, protection, .. } => Some((
                at.x,
                at.y,
                protection.filled == Some(true),
                protection.capped == Some(true),
            )),
            _ => None,
        })
        .collect();
    result.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    result
}

#[test]
fn kicad_and_odbpp_via_protection_gives_the_same_step_barrels() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let native = root.join("../kicad-pcb/tests/boards/k10-via-fill.kicad_pcb");
    let export = root.join("../odbpp/tests/boards/k10-via-fill.tgz");
    let mut walls = Vec::new();
    let mut protections = Vec::new();
    for path in [&native, &export] {
        let bytes = std::fs::read(path).unwrap();
        let outcome = if path == &native {
            kicad_pcb::KiCad.read(&bytes).unwrap()
        } else {
            dutchman_electronics::read_odbpp_archive(&bytes)
                .unwrap()
                .unwrap()
        };
        let vias = protection(&outcome.board);
        // Both README.txt files: five vias, three filled (including one capped),
        // and two open barrels. The plugged V4 remains hollow in the package.
        assert_eq!(vias.len(), 5);
        assert_eq!(vias.iter().filter(|v| !v.2).count(), 2);
        assert_eq!(vias.iter().filter(|v| v.2).count(), 3);
        assert_eq!(vias.iter().filter(|v| v.3).count(), 1);
        let package = build_selected(path, &bytes, &[], &[], &Selection::default()).unwrap();
        let step = &package
            .files
            .iter()
            .find(|f| f.0 == "plating.step")
            .unwrap()
            .1;
        let step = std::str::from_utf8(step).unwrap();
        assert_eq!(step.matches("MANIFOLD_SOLID_BREP(").count(), 5);
        let surfaces = cylinders(step);
        assert_eq!(surfaces.len(), 14);
        // Centers and drill diameter from the fixture README.txt files, in Y-up units.
        for (x, y, filled, capped) in [
            (110.0, -110.0, false, false),
            (120.0, -110.0, true, false),
            (130.0, -110.0, true, true),
            (110.0, -120.0, false, false),
            (120.0, -120.0, true, false),
        ] {
            assert!(vias
                .iter()
                .any(|v| near(v.0, x) && near(v.1, y) && v.2 == filled && v.3 == capped));
            let radii: Vec<_> = surfaces
                .iter()
                .filter(|s| near(s.0, x) && near(s.1, y))
                .map(|s| s.2)
                .collect();
            assert_eq!(radii.len(), if filled { 2 } else { 4 });
            assert_eq!(radii.iter().filter(|r| near(**r, 0.15)).count(), 2);
            // The package's existing 0.025 mm plating assumption leaves a 0.125 mm bore.
            assert_eq!(
                radii.iter().filter(|r| near(**r, 0.125)).count(),
                if filled { 0 } else { 2 }
            );
        }
        assert!(package
            .manifest
            .to_string()
            .contains("via caps and plugs are not modeled"));
        walls.push(surfaces);
        protections.push(vias);
    }
    for (a, b) in walls[0].iter().zip(&walls[1]) {
        assert!(near(a.0, b.0) && near(a.1, b.1) && near(a.2, b.2));
    }
    for (a, b) in protections[0].iter().zip(&protections[1]) {
        assert!(near(a.0, b.0) && near(a.1, b.1));
        assert_eq!((a.2, a.3), (b.2, b.3));
    }
}
