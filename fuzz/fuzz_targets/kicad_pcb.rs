//! The text of a KiCad `.kicad_pcb` (an s-expression) into the reader, and the same bytes as the
//! project file beside it.
#![no_main]

use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = kicad_pcb::KiCad.read(data);
    let nets = std::collections::BTreeSet::from(["A", "GND", "/sheet/USB_P"]);
    let _ = kicad_pcb::project_rules(data, &nets);
});
