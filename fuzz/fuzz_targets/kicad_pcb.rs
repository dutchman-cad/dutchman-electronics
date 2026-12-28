//! The text of a KiCad `.kicad_pcb` (an s-expression) into the reader and into the read that
//! `convert` uses, and the same bytes as the project and custom rules files beside it.
#![no_main]

#[path = "../guard.rs"]
mod guard;

use board_model::InputFormat;
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    guard::run(|| {
        let _ = kicad_pcb::KiCad.read(data);
        // The variables of our board `k10-text-vars`; one of them uses another.
        let variables = kicad_pcb::Variables {
            file_name: Some("board.kicad_pcb".into()),
            project: [
                ("PCB_NUMBER", "DN-0042"),
                ("BOARD_ID", "${PCB_NUMBER}-${REVISION}"),
                ("FINISH", "ENIG"),
            ]
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .to_vec(),
        };
        let _ = kicad_pcb::read_for_design(data, &variables);
        let _ = kicad_pcb::board_rules(data);
        // The nets that the classes of our project `k10-project-rules` match, and one of a sheet.
        let nets = std::collections::BTreeSet::from([
            "USB_P",
            "USB_N",
            "+3V3",
            "SIG",
            "MIX",
            "/sheet/USB_P",
        ]);
        let _ = kicad_pcb::project_rules(data, &nets);
        let _ = kicad_pcb::has_custom_rules(data);
    });
});
