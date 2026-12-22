//! The bytes of an Eagle XML `.brd` or `.sch` into the readers.
#![no_main]

use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = eagle_brd::Eagle.read(data);
    let _ = eagle_brd::schematic::read(data);
});
