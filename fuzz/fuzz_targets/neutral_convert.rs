//! A board through its reader, the conversion to a neutral document, and the KiCad and Circuit
//! JSON writers. The first byte chooses the reader: even for a KiCad board, odd for a Circuit JSON
//! file.
#![no_main]

use board_model::InputFormat;
use dutchman_board_core::Budget;
use dutchman_board_format_kicad::{encode_with_project_and_models, encode_zone_rules};
use dutchman_board_model::validate;
use libfuzzer_sys::fuzz_target;

/// The readers take no budget, so the input is bounded here.
const MAX_BOARD_BYTES: usize = 256 * 1024;

/// The conversion makes a few copies of each object, which a budget bounds together with the input.
fn convert_budget() -> Budget {
    Budget {
        max_work_units: 10_000_000,
        ..Budget::default()
    }
}

/// The writers take a budget. This one is enough for our own boards, and no input takes long.
fn writer_budget() -> Budget {
    Budget {
        max_output_bytes: 32 * 1024 * 1024,
        max_work_units: 2_000_000,
        ..Budget::default()
    }
}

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
    // The conversion validates its document and refuses one with findings.
    let converted =
        board_neutral::convert_within(&outcome.board, &outcome.notes, &convert_budget());
    if let Ok(document) = converted {
        let findings = validate(&document, &Budget::default());
        assert!(
            matches!(&findings, Ok(found) if found.is_empty()),
            "{findings:?}"
        );
        let budget = writer_budget();
        let written = encode_with_project_and_models(&document, "a.kicad_pro", &budget, false);
        if let Ok((board, project, _)) = written {
            let _ = encode_zone_rules(&document, &board, &project, &budget);
        }
        let _ = dutchman_board_format_tscircuit::encode_with_models(&document, &budget, false);
    }
});
