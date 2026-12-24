//! The room that the paths of a document take, checked before a writer builds any of them.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use dutchman_board_core::Budget;
use dutchman_board_model::{check_paths, Document};
use serde_json::{json, Value};

fn document(id: &str, board: Value) -> Document {
    serde_json::from_value(json!({
        "format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{id:board}
    }))
    .unwrap()
}

/// Whether the paths fit this many bytes. A refusal names the limit.
fn fits(doc: &Document, max_output_bytes: u64) -> bool {
    let budget = Budget {
        max_output_bytes,
        ..Budget::default()
    };
    match check_paths(doc, &budget) {
        Ok(()) => true,
        Err(over) => {
            assert_eq!(over.limit, "max_output_bytes");
            assert_eq!(over.allowed, max_output_bytes);
            assert!(over.requested > max_output_bytes);
            false
        }
    }
}

#[test]
fn a_long_board_id_counts_for_every_object() {
    let mut board = json!({});
    for i in 0..100 {
        board["nets"][format!("n{i:02}")] = json!({"net_name":"A"});
    }
    // `/boards/` with the ID of 2,000 bytes, and `/nets/n00`: 2,017 bytes for each net.
    let doc = document(&"b".repeat(2000), board.clone());
    assert!(fits(&doc, 201_700));
    assert!(!fits(&doc, 201_699));
    // The same nets on a board with a short ID.
    assert!(fits(&document("b", board), 1_800));
}

#[test]
fn a_shared_footprint_counts_for_every_part() {
    let mut board = json!({"footprints":{"f":{"pads":{}}}});
    for i in 0..100 {
        board["footprints"]["f"]["pads"][format!("p{i:02}")] =
            json!({"position":{"x":i,"y":0},"padstack":{}});
        board["components"][format!("c{i:02}")] = json!({
            "footprint":"f","designator":"U","body_mode":"unknown",
            "placement":{"position":{"x":0,"y":0},"side":"top"}
        });
    }
    // `/boards/b/components/c00/pads/p00` is 33 bytes, 10,000 times, and the parts and the
    // footprint themselves take 2,422.
    let doc = document("b", board);
    assert!(!fits(&doc, 332_421));
    assert!(fits(&doc, 332_422));
}

#[test]
fn the_entries_of_one_object_count_together_but_not_with_those_of_others() {
    let layers: Vec<String> = (0..50).map(|i| format!("l{i:02}")).collect();
    let margins: Value = (layers.iter())
        .map(|id| (id.clone(), json!({"absolute":0.1})))
        .collect::<serde_json::Map<_, _>>()
        .into();
    let id = "i".repeat(10_000);
    let zone = json!({"layers":layers,"boundary":[]});
    let via = json!({"position":{"x":0,"y":0},"via_type":"through",
        "padstack":{"margins":margins}});
    for (family, object) in [("zones", zone), ("vias", via)] {
        let one = document("b", json!({family:{id.clone():object}}));
        // Fifty paths of about 10,000 bytes.
        assert!(!fits(&one, 500_000), "{family}");
        assert!(fits(&one, 501_000), "{family}");
        let mut many = json!({family:{}});
        for i in 0..9 {
            many[family][format!("{i}{id}")] = object.clone();
        }
        assert!(fits(&document("b", many), 502_000), "{family}");
    }
    let mut part = json!({"footprints":{"f":{"pads":{}}}});
    part["footprints"]["f"]["pads"][&id] =
        json!({"position":{"x":0,"y":0},"padstack":{"margins":margins}});
    part["components"]["c"] = json!({"footprint":"f","designator":"U","body_mode":"unknown",
        "placement":{"position":{"x":0,"y":0},"side":"top"}});
    let part = document("b", part);
    assert!(!fits(&part, 500_000));
    assert!(fits(&part, 502_000));
}
