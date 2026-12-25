#![no_main]
use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;
fuzz_target!(|data: &[u8]| {
    let _ = gencad::Gencad.read(data);
});
