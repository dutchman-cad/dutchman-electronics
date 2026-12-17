//! The text of an EasyEDA Standard board file into the reader.
#![no_main]

use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = easyeda::EasyEda.read(data);
});
