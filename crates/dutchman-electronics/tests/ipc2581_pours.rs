//! Compare our paired CC0 exports without constructing package overlays.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
#![cfg(all(feature = "ipc2581", feature = "kicad"))]
use board_model::{Board, Contour, CopperItem, InputFormat, Segment};
use std::{collections::BTreeMap, path::Path};

type Totals = BTreeMap<Option<String>, (f64, usize, usize)>;

// Green's theorem integrates circular arcs exactly, without a tessellation tolerance.
fn area(c: &Contour) -> f64 {
    c.segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, to } => (from.x * to.y - to.x * from.y) / 2.0,
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let a = start_deg.to_radians();
                let b = end_deg.to_radians();
                (center.x * radius * (b.sin() - a.sin())
                    + center.y * radius * (a.cos() - b.cos())
                    + radius * radius * s.sweep_deg().unwrap().to_radians())
                    / 2.0
            }
        })
        .sum::<f64>()
        .abs()
}

fn totals(b: &Board) -> Totals {
    let mut totals = Totals::new();
    for item in &b.copper {
        if let CopperItem::Region {
            contour,
            holes,
            net,
            ..
        } = item
        {
            let total = totals.entry(net.clone()).or_default();
            total.0 += area(contour) - holes.iter().map(area).sum::<f64>();
            total.1 += 1;
            total.2 += holes.len();
        }
    }
    totals
}

#[test]
fn all_paired_k10_pours_match_area_islands_and_holes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ipc2581/tests/boards");
    let mut paired = Vec::new();
    for entry in std::fs::read_dir(&root).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_string_lossy().into_owned();
        if !name.starts_with("k10-") || path.extension().is_none_or(|e| e != "xml") {
            continue;
        }
        // Use each export's recorded source, including the library-model variant.
        let readme = std::fs::read_to_string(root.join(format!("{name}.README.txt"))).unwrap();
        assert!(readme.starts_with("Original test board made for Dutchman Electronics."));
        let source = readme
            .lines()
            .find_map(|l| l.strip_prefix("Source:"))
            .map(str::trim)
            .map(str::to_owned)
            .unwrap_or_else(|| format!("../../../kicad-pcb/tests/boards/{name}.kicad_pcb"));
        let source = root.join(source);
        assert!(source.is_file(), "{name}: missing recorded source");
        let ipc = ipc2581::Ipc2581
            .read(&std::fs::read(path).unwrap())
            .unwrap()
            .board;
        let kicad = kicad_pcb::KiCad
            .read(&std::fs::read(source).unwrap())
            .unwrap()
            .board;
        let got = totals(&ipc);
        let want = totals(&kicad);
        assert_eq!(
            got.keys().collect::<Vec<_>>(),
            want.keys().collect::<Vec<_>>(),
            "{name}"
        );
        for (net, (area, islands, holes)) in &want {
            let actual = got.get(net).unwrap();
            assert!(
                (actual.0 - area).abs() <= 0.01,
                "{name} {net:?}: {actual:?} versus {area} mm2"
            );
            assert_eq!((actual.1, actual.2), (*islands, *holes), "{name} {net:?}");
        }
        if name == "k10-one-zone" {
            // The GND ring in this export and its recorded source runs around the SIG
            // via clearance and returns along the same bridge: one island and one hole.
            assert_eq!(
                (got[&Some("GND".into())].1, got[&Some("GND".into())].2),
                (1, 1)
            );
        }
        paired.push(name);
    }
    assert_eq!(
        paired.len(),
        13,
        "update coverage when adding paired exports: {paired:?}"
    );
}
