//! The whole bytes of an Altium `.PcbDoc` (an OLE container) into the reader, and into the read
//! that `convert` uses. Each must return a board or an error: never panic, never run away.
#![no_main]

#[path = "../guard.rs"]
mod guard;

use altium_pcbdoc::{special_strings, Altium};
use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    guard::run(|| {
        let _ = altium_pcbdoc::list_streams(data);
        let _ = Altium.read(data);
        if let Ok(mut out) = Altium.read_with_mechanical(data) {
            // The two parameters of our board `param-project`.
            let parameters = [("PCBNumber", "DN-0001"), ("BoardRevision", "A")]
                .map(|(n, v)| (n.to_string(), v.to_string()));
            let _ = special_strings::resolve_texts(&mut out.board, &parameters);
        }
    });
});
