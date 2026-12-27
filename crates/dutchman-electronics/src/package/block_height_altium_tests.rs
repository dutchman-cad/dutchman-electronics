#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
use crate::{package::standard_body, standard::Recognizer};
use board_model::InputFormat;
use std::{collections::BTreeMap, path::Path};

#[test]
fn the_frozen_fixture_height_changes_match_the_readme_numbers() {
    let frozen: BTreeMap<String, Value> =
        serde_json::from_str(include_str!("../../tests/altium-package-sha256.json")).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let mut changed = BTreeMap::new();
    for name in frozen.keys().filter_map(|key| key.strip_suffix("/default")) {
        let bytes = std::fs::read(root.join(name)).unwrap();
        let outcome = altium_pcbdoc::Altium.read(&bytes).unwrap();
        let recognizer = Recognizer::new(&outcome.board);
        for p in &outcome.board.components {
            if p.models.is_empty()
                || !p
                    .models
                    .iter()
                    .all(|m| matches!(m.source, ModelSource::Extruded { .. }))
            {
                continue;
            }
            let Some(old) = recognizer.recognize_over_body(p) else {
                continue;
            };
            if chip_led::is_one(&old.package) {
                continue;
            }
            let (new, _, _) = standard_body(&recognizer, p, true).unwrap();
            if (old.height() - new.height()).abs() > 0.001 {
                changed.insert(
                    (name.to_owned(), p.designator.clone()),
                    (
                        (old.height() * 1000.0).round() as i64,
                        (new.height() * 1000.0).round() as i64,
                    ),
                );
            }
        }
    }
    // README.txt gives the new heights; the old heights are the standard body tops.
    let expected: BTreeMap<_, _> = ["all-features.PcbDoc", "dense-board.PcbDoc"]
        .into_iter()
        .flat_map(|name| {
            [
                ("Q1", 1000, 1100),
                ("U1", 1100, 1200),
                ("U2", 1550, 1750),
                ("U3", 1000, 1100),
            ]
            .map(|(part, old, new)| ((name.to_owned(), part.to_owned()), (old, new)))
        })
        .collect();
    assert_eq!(changed, expected);
}
