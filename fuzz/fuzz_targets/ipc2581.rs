//! The bytes of an IPC-2581 file into the reader. `convert` uses this same read.
#![no_main]

use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = ipc2581::Ipc2581.read(data);
});
