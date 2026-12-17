//! The bytes of an Eagle XML `.brd` into the reader.
#![no_main]

use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = eagle_brd::Eagle.read(data);
});
