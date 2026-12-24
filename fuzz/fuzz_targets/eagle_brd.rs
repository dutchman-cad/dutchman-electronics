//! The bytes of an Eagle XML `.brd` into the reader. `convert` uses this same read.
#![no_main]

#[path = "../guard.rs"]
mod guard;

use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    guard::run(|| {
        let _ = eagle_brd::Eagle.read(data);
    });
});
