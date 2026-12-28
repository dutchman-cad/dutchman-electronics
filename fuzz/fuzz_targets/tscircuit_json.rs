//! The text of a tscircuit Circuit JSON file into the reader, and into the read that `convert`
//! uses.
#![no_main]

use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;
use tscircuit_json::CircuitJson;

fuzz_target!(|data: &[u8]| {
    let _ = CircuitJson.read(data);
    let _ = CircuitJson.read_design(data, None);
    // The second board of a panel. A file of one board is refused here.
    let _ = CircuitJson.read_design(data, Some("2"));
});
