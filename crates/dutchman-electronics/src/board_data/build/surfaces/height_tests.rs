#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use super::*;
use board_model::{InputFormat, Side};
use std::path::Path;

#[test]
fn a_standard_heat_sink_lid_uses_the_files_block_height_on_either_side() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../altium-pcbdoc/tests/boards/dense-board.PcbDoc");
    let bytes = std::fs::read(path).unwrap();
    let mut outcome = altium_pcbdoc::Altium.read(&bytes).unwrap();
    for side in [Side::Top, Side::Bottom] {
        let p = outcome
            .board
            .components
            .iter_mut()
            .find(|p| p.designator == "U2")
            .unwrap();
        p.side = side;
        let recognizer = Recognizer::new(&outcome.board);
        let p = outcome
            .board
            .components
            .iter()
            .find(|p| p.designator == "U2")
            .unwrap();
        let how = (Bodies::Standard, AcceptModels::default());
        let found = lid(p, &outcome.models, &recognizer, how).unwrap();
        assert!((found.center.2 - 1.75).abs() < 0.001);
        let center = lens::body(p, &outcome.models, &recognizer, how)
            .top
            .unwrap();
        assert!((center.2 - found.center.2).abs() < 0.001);
        let placed = lens::on_board(p, center, [1.6, 0.0]);
        let want = if side == Side::Top { 3.35 } else { -1.75 };
        assert!((placed[2] - want).abs() < 0.001);
    }
}
