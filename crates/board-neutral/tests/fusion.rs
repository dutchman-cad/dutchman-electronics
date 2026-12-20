//! Placement and hole measurements from the original CC0 Fusion expected.json files.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::InputFormat;
#[test]
fn fusion_placements_and_unplated_holes() {
    for name in ["f03-smd", "f04-tht"] {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../eagle-brd/tests/boards/fusion")
            .join(name);
        let expected: serde_json::Value =
            serde_json::from_slice(&std::fs::read(root.join("expected.json")).unwrap()).unwrap();
        let source = eagle_brd::Eagle
            .read(&std::fs::read(root.join(format!("{name}.brd"))).unwrap())
            .unwrap();
        let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
        assert!(
            dutchman_board_model::validate(&doc, &dutchman_board_core::Budget::default())
                .unwrap()
                .is_empty()
        );
        let board = &doc.boards["board"];
        for part in expected["parts"]["list"].as_array().unwrap() {
            let c = board
                .components
                .values()
                .find(|c| c.designator == part["ref"].as_str().unwrap())
                .unwrap();
            assert!((c.placement.position.x - part["x"].as_f64().unwrap()).abs() <= 0.001);
            assert!((c.placement.position.y - part["y"].as_f64().unwrap()).abs() <= 0.001);
            assert!((c.placement.rotation - part["rot"].as_f64().unwrap()).abs() <= 0.001);
            assert_eq!(c.value.as_deref(), part["value"].as_str());
        }
        let holes: Vec<_> = board
            .drills
            .iter()
            .filter(|d| d.plating == dutchman_board_model::Plating::Unplated)
            .collect();
        assert_eq!(
            holes.len(),
            expected["holes"]["unplated"]["count"].as_u64().unwrap() as usize
        );
        for (hole, diameter) in holes.iter().zip(
            expected["holes"]["unplated"]["diameters"]
                .as_array()
                .unwrap(),
        ) {
            let dutchman_board_model::DrillProfile::Round { diameter: actual } = hole.profile
            else {
                panic!("round hole expected")
            };
            assert!((actual - diameter.as_f64().unwrap()).abs() <= 0.001);
        }
    }
}
