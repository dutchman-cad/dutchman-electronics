#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! Original in-memory CC0 pads; dimensions are in layered_read.README.txt.
use board_model::{CopperItem, InputFormat};
use serde_json::json;
use tscircuit_json::CircuitJson;

#[test]
fn ordinary_reads_join_the_same_copper_as_design_reads() {
    for covered in [false, true] {
        let bytes = serde_json::to_vec(&json!([
            {"type":"pcb_board", "pcb_board_id":"b", "center":{"x":0,"y":0},
                "width":20,"height":10,"thickness":1.6,"num_layers":4},
            {"type":"pcb_plated_hole", "pcb_plated_hole_id":"h", "pcb_port_id":"p", "port_hints":["1"],
                "shape":"circle", "x":0,"y":0,"hole_diameter":0.9,"outer_diameter":1.5,
                "layers":["top","inner1","inner2","bottom"]},
            {"type":"pcb_smtpad", "pcb_smtpad_id":"t", "pcb_port_id":"p", "port_hints":["1"],
                "shape":"circle", "x":0,"y":0,"radius":1,"layer":"top","is_covered_with_solder_mask":covered},
            {"type":"pcb_smtpad", "pcb_smtpad_id":"b", "pcb_port_id":"p", "port_hints":["1"],
                "shape":"circle", "x":0,"y":0,"radius":1.5,"layer":"bottom","is_covered_with_solder_mask":covered}
        ])).unwrap();
        for read in [
            CircuitJson.read(&bytes).unwrap(),
            CircuitJson.read_design(&bytes, None).unwrap(),
        ] {
            if covered {
                // The existing plated-hole policy opens its mask. Covered surface pads cannot
                // be joined without changing that opening, so both reads keep the warning.
                assert_eq!(read.board.copper.len(), 3);
                assert!(read
                    .notes
                    .iter()
                    .any(|n| n.message.contains("stays a separate pad")));
            } else {
                assert_eq!(read.board.copper.len(), 1, "{:?}", read.notes);
                assert!(
                    matches!(&read.board.copper[0], CopperItem::Pad { size_x, bottom: Some((_, width, _)), tented, .. }
                    if (*size_x - 2.0).abs() < 0.001 && (*width - 3.0).abs() < 0.001 && *tented == [Some(false); 2])
                );
            }
        }
    }
}
