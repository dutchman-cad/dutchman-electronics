//! The text of a tscircuit Circuit JSON file into the reader.
#![no_main]

use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = tscircuit_json::CircuitJson.read(data);
});
