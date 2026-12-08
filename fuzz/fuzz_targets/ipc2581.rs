#![no_main]
use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;
fuzz_target!(|data: &[u8]| {
    let _ = ipc2581::Ipc2581.read(data);
});
