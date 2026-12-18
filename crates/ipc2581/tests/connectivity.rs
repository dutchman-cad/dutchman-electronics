use std::collections::BTreeSet;

use board_model::{connectivity, InputFormat};
use ipc2581::Ipc2581;

#[test]
fn cc0_exports_have_no_shorts_and_known_isolated_areas() {
    // Counts describe the saved copper in our CC0 exports, not unfilled zone outlines.
    let expected = [
        ("k10-empty-outline", 0, 0),
        ("k10-four-layer-stackup", 0, 0),
        ("k10-model-placements", 0, 0),
        ("k10-model-placements-library", 0, 0),
        ("k10-one-bottom-resistor", 0, 0),
        ("k10-one-resistor", 0, 0),
        ("k10-one-thru-hole-pads", 0, 0),
        ("k10-one-track-arc-via", 0, 0),
        ("k10-one-zone", 0, 1),
        ("k10-outline-shapes", 0, 0),
        ("k10-silkscreen", 0, 0),
        // GND planes on all four layers, every via on GND: the barrels join every plane.
        ("k10-via-fill", 0, 0),
        ("k10-via-tenting-spans", 0, 0),
    ];
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let actual: BTreeSet<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
        .collect();
    assert_eq!(
        actual,
        expected
            .iter()
            .map(|(name, _, _)| (*name).to_owned())
            .collect(),
        "Every XML export needs pinned connectivity counts"
    );
    let mut findings = Vec::new();
    for (name, shorts, isolated) in expected {
        let provenance =
            std::fs::read_to_string(folder.join(format!("{name}.README.txt"))).unwrap();
        assert!(provenance.starts_with(
            "Original test board made for Dutchman Electronics. Released under CC0 1.0"
        ));
        let bytes = std::fs::read(folder.join(format!("{name}.xml"))).unwrap();
        let read = Ipc2581.read(&bytes).unwrap();
        let (result, notes) = connectivity::check(&read.board);
        println!("{name}: {result:?}; {notes:?}");
        findings.push((name, shorts, isolated, result, notes));
    }
    for (name, shorts, isolated, result, notes) in findings {
        assert!(result.complete, "{name}: {notes:?}");
        assert_eq!(result.shorts.len(), shorts, "{name}: {result:?}");
        assert_eq!(
            result.isolated.values().sum::<usize>(),
            isolated,
            "{name}: {result:?}"
        );
    }
}
