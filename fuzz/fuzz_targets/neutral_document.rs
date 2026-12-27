//! A neutral board document through the decoder, the validator, its canonical form, and the KiCad
//! and Circuit JSON writers, with the project file, the custom rules, and the model files. The
//! canonical bytes must decode and give the same bytes again.
#![no_main]

use dutchman_board_core::{Budget, RefusalKind};
use dutchman_board_format_kicad::{
    combine_notes, encode_with_project_and_models, encode_zone_rules, SharedSettings,
};
use dutchman_board_format_neutral::{decode, dump, encode};
use dutchman_board_model::validate;
use libfuzzer_sys::fuzz_target;

/// Small enough that no input takes long: a shared footprint is written for every part that uses
/// it, and a long name for every object that has it.
fn small_budget() -> Budget {
    Budget {
        max_input_bytes: 32 * 1024,
        max_depth: 32,
        max_values: 20_000,
        max_collection_entries: 10_000,
        max_string_bytes: 4096,
        max_resource_bytes: 64 * 1024,
        max_total_resource_bytes: 256 * 1024,
        max_output_bytes: 16 * 1024 * 1024,
        // An outline with arcs and a cut-out takes the most: its curves are compared point by point.
        max_work_units: 200_000,
    }
}

fuzz_target!(|data: &[u8]| {
    let budget = small_budget();
    let Ok(decoded) = decode(data, &budget) else {
        return;
    };
    let document = decoded.document;
    let Ok(findings) = validate(&document, &budget) else {
        return;
    };
    let first = match dump(&document, &budget) {
        Ok(first) => first,
        Err(refusal) => {
            // JSON carries only finite numbers, so nothing but a limit may refuse here.
            assert_eq!(refusal.kind, RefusalKind::Budget, "{refusal}");
            return;
        }
    };
    let encoded = encode(&document, &budget);
    assert_eq!(encoded.is_ok(), findings.is_empty());
    if let Ok(encoded) = encoded {
        assert_eq!(encoded.bytes, first.bytes);
    }

    // The canonical form states every default, so it is larger than the input: default limits.
    let again = decode(&first.bytes, &Budget::default()).expect("canonical bytes decode");
    let second = dump(&again.document, &budget).expect("canonical bytes encode again");
    assert!(first.bytes == second.bytes, "the canonical form changed");

    for strict in [false, true] {
        let _ = dutchman_board_format_kicad::encode(&document, &budget, strict);
        let _ = dutchman_board_format_tscircuit::encode(&document, &budget, strict);
        let _ = dutchman_board_format_tscircuit::encode_with_models(&document, &budget, strict);
        // Net classes, rules, and differential pairs go beside the board.
        let set = encode_with_project_and_models(&document, "a.kicad_pro", &budget, strict);
        if let Ok((board, project, _)) = set {
            let _ = encode_zone_rules(&document, &board, &project, &budget);
            let settings = SharedSettings::new(&document);
            for note in &document.notes {
                let _ = settings.keeps(note);
            }
            let _ = combine_notes(&document, board.notes, project.notes);
        }
    }
});
