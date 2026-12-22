//! A board through its reader and the conversion to a neutral document. The first byte chooses
//! the reader: even for a KiCad board, odd for a Circuit JSON file.
#![no_main]

use board_model::InputFormat;
use dutchman_board_core::Budget;
use dutchman_board_model::validate;
use libfuzzer_sys::fuzz_target;

/// The conversion takes no budget of its own, so the input is bounded here.
const MAX_BOARD_BYTES: usize = 256 * 1024;

fuzz_target!(|data: &[u8]| {
    let Some((selector, bytes)) = data.split_first() else {
        return;
    };
    if bytes.len() > MAX_BOARD_BYTES {
        return;
    }
    let read = if selector & 1 == 0 {
        kicad_pcb::KiCad.read(bytes)
    } else {
        tscircuit_json::CircuitJson.read(bytes)
    };
    let Ok(outcome) = read else {
        return;
    };
    // The conversion validates with the default budget and refuses a document with findings.
    if let Ok(document) = board_neutral::convert(&outcome.board, &outcome.notes) {
        let findings = validate(&document, &Budget::default());
        assert!(
            matches!(&findings, Ok(found) if found.is_empty()),
            "{findings:?}"
        );
    }
});
