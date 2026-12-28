//! Exact CC0 neutral outline examples and refusal contracts.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::Budget;
use dutchman_board_format_kicad::encode;
use dutchman_board_model::Document;
#[test]
fn exact_outline_and_budget() {
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/outline-arcs.json")).unwrap();
    let a = encode(&doc, &Budget::default(), false).unwrap();
    assert_eq!(
        a.bytes,
        encode(&doc, &Budget::default(), false).unwrap().bytes
    );
    let s = std::str::from_utf8(&a.bytes).unwrap();
    assert!(s.contains("(start 2 0) (end 38 0)"));
    assert!(s.contains("(center 20 -15) (end 23 -15)"));
    assert_eq!(s.matches("gr_arc").count(), 4);
    let budget = Budget {
        max_output_bytes: 10,
        ..Budget::default()
    };
    assert!(encode(&doc, &budget, false).is_err());
    assert!(encode(&doc, &Budget::default(), true).is_err());
}
#[test]
fn excluded_fields_are_reported() {
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/unknown-values.json")).unwrap();
    let output = encode(&doc, &Budget::default(), false).unwrap();
    assert!(output
        .notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p.contains("/vias/"))));
    assert!(!std::str::from_utf8(&output.bytes).unwrap().contains("(via"));
}

#[test]
fn unknown_stratum_thickness_does_not_invent_a_stack() {
    let mut doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    let board = doc.boards.values_mut().next().unwrap();
    let stratum = board.stackup.as_mut().unwrap().strata.first_mut().unwrap();
    stratum.thickness = None;
    let output = encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&output.bytes).unwrap();
    assert!(text.contains("(general (thickness 1.6))"));
    assert!(!text.contains("(stackup"));
    assert!(output
        .notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p.ends_with("/stackup"))));
}

#[test]
fn net_names_stand_only_on_the_objects_that_carry_them() {
    // KiCad 10.0.9 refuses a file with a `net` line of its own.
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    assert!(doc.boards.values().any(|b| !b.nets.is_empty()));
    let output = encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&output.bytes).unwrap();
    assert!(text.contains(" (net \""));
    assert!(!text.lines().any(|l| l.trim_start().starts_with("(net ")));
}

#[test]
fn route_envelope_and_exact_major_arcs() {
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    value["boards"]["b1"]["groups"] = serde_json::json!({});
    value["boards"]["b1"]["routes"] = serde_json::json!({
        "major": {"net":{"state":"net","id":"n_gnd"},"layer":"top_cu","width":{"type":"fixed","width":0.3},"path":[{"curve":{"type":"arc","center":{"x":20,"y":15},"radius":5,"start_angle":0,"sweep":270}}]},
        "unknown": {"layer":"top_cu","width":{"type":"fixed","width":0.3},"path":[{"curve":{"type":"line","start":{"x":0,"y":0},"end":{"x":1,"y":0}}}]}
    });
    let doc: Document = serde_json::from_value(value).unwrap();
    let result = encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&result.bytes).unwrap();
    // Track arcs have a line of their own; the arcs of a custom pad stand inside its line.
    assert_eq!(text.lines().filter(|l| l.starts_with("(arc ")).count(), 2);
    assert_eq!(
        text.lines().filter(|l| l.starts_with("(segment ")).count(),
        1
    );
    assert!(result.notes.iter().any(|n| n
        .field_paths
        .iter()
        .any(|p| p.ends_with("/routes/unknown/net"))));
    assert!(!result
        .notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p.ends_with("/routes/major"))));
    assert_eq!(
        result.bytes,
        encode(&doc, &Budget::default(), false).unwrap().bytes
    );
}

#[test]
fn through_via_requires_known_geometry() {
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    for case in 0..4 {
        let mut doc = doc.clone();
        let board = doc.boards.values_mut().next().unwrap();
        board.vias.remove("via2");
        let via = board.vias.get_mut("via1").unwrap();
        match case {
            1 => via.span = None,
            2 => via.drills.clear(),
            3 => via.padstack.layers.clear(),
            _ => {}
        }
        // A via without drills or padstack layers is refused by the validator before the
        // writer sees it; that also keeps it out of the board.
        let encoded = match encode(&doc, &Budget::default(), false) {
            Ok(encoded) => encoded,
            Err(refusal) => {
                assert_ne!(case, 0, "{refusal:?}");
                assert_eq!(refusal.code, "check.invalid");
                continue;
            }
        };
        let text = std::str::from_utf8(&encoded.bytes).unwrap();
        assert_eq!(text.contains("(via "), case == 0);
        assert!(encoded.notes.iter().any(|n| n
            .field_paths
            .iter()
            .any(|p| p.starts_with("/boards/b1/vias/via1"))));
    }
}

/// KiCad has no form for a net that is not known, so one counted note names every such object.
#[test]
fn one_note_counts_all_copper_whose_net_is_unknown() {
    use dutchman_board_model::NetRef;
    let mut doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    let board = doc.boards.get_mut("b1").unwrap();
    board.vias.remove("via2");
    board.vias.get_mut("via1").unwrap().net = NetRef::Unknown;
    let mut route = board.routes.values().next().unwrap().clone();
    // The path goes on with a curve that KiCad tracks do not have.
    route.path.truncate(1);
    let mut stated = route.clone();
    stated.net = NetRef::Unconnected;
    route.net = NetRef::Unknown;
    board.routes = [("bare".to_string(), route), ("none".to_string(), stated)].into();
    board.groups.clear();
    let mut wanted = vec![
        "/boards/b1/routes/bare/net".to_string(),
        "/boards/b1/vias/via1/net".to_string(),
    ];
    for (pad, net) in &mut board.components.get_mut("c_r1").unwrap().pad_nets {
        *net = NetRef::Unknown;
        wanted.push(format!("/boards/b1/components/c_r1/pad_nets/{pad}"));
    }
    assert_eq!(wanted.len(), 4);
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    let said: Vec<_> = encoded
        .notes
        .iter()
        .filter(|n| n.message.starts_with("The original does not say which net"))
        .collect();
    let [note] = said.as_slice() else {
        panic!("{said:?}");
    };
    for path in &wanted {
        assert!(note.field_paths.contains(path), "{path}: {note:?}");
    }
    assert_eq!(note.count, note.field_paths.len() as u64);
    assert!(!note.field_paths.iter().any(|p| p.contains("/routes/none")));
}

#[test]
fn copper_without_a_net_is_written_with_an_empty_name() {
    use dutchman_board_model::NetRef;
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    for (net, noted) in [(NetRef::Unconnected, false), (NetRef::Unknown, true)] {
        let mut doc = doc.clone();
        let board = doc.boards.get_mut("b1").unwrap();
        board.vias.remove("via2");
        board.vias.get_mut("via1").unwrap().net = net.clone();
        let mut route = board.routes.values().next().unwrap().clone();
        route.net = net;
        // The path goes on with a curve that KiCad tracks do not have.
        route.path.truncate(1);
        board.routes = [("bare".to_string(), route)].into();
        board.groups.clear();
        let encoded = encode(&doc, &Budget::default(), false).unwrap();
        let text = std::str::from_utf8(&encoded.bytes).unwrap();
        for start in ["(via ", "(segment "] {
            let lines: Vec<_> = text.lines().filter(|l| l.starts_with(start)).collect();
            assert!(!lines.is_empty(), "{start}");
            assert!(lines.iter().all(|l| l.contains(" (net \"\")")), "{lines:?}");
        }
        let has = |path: &str| {
            encoded
                .notes
                .iter()
                .any(|n| n.field_paths.iter().any(|p| p == path))
        };
        for path in ["/boards/b1/vias/via1", "/boards/b1/routes/bare"] {
            assert_eq!(has(&format!("{path}/net")), noted, "{path}");
            assert!(!has(path), "{path}");
        }
    }
}

#[test]
fn absent_pad_number_is_written_empty_with_a_note() {
    let mut doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    let empty_pads = |doc: &Document| {
        let encoded = encode(doc, &Budget::default(), false).unwrap();
        let noted = encoded
            .notes
            .iter()
            .any(|n| n.field_paths.iter().any(|p| p.ends_with("/pads/p1/number")));
        let text = String::from_utf8(encoded.bytes).unwrap();
        // The board's mounting hole is an unplated pad without a number; these are surface pads.
        (text.matches("(pad \"\" smd ").count(), noted)
    };
    assert_eq!(empty_pads(&doc), (0, false));
    let board = doc.boards.get_mut("b1").unwrap();
    let users = board
        .components
        .values()
        .filter(|c| c.footprint == "fp_r0603")
        .count();
    assert!(users > 0);
    board
        .footprints
        .get_mut("fp_r0603")
        .unwrap()
        .pads
        .get_mut("p1")
        .unwrap()
        .number = None;
    // Each component that uses the footprint writes the pad once, without a made-up number.
    assert_eq!(empty_pads(&doc), (users, true));
}

#[test]
fn unknown_pad_shape_is_not_written() {
    let mut doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    let board = doc.boards.get_mut("b1").unwrap();
    board
        .footprints
        .get_mut("fp_r0603")
        .unwrap()
        .pads
        .get_mut("p1")
        .unwrap()
        .padstack
        .layers
        .clear();
    // Empty stacks are invalid and are refused before any artifact is returned.
    assert!(encode(&doc, &Budget::default(), false).is_err());
}

#[test]
fn partial_vias_require_a_written_stack() {
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/four-layer-vias.json")).unwrap();
    let result = encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&result.bytes).unwrap();
    assert_eq!(text.matches("(via blind ").count(), 1);
    assert_eq!(text.matches("(via buried ").count(), 1);
    assert_eq!(text.matches("(via micro ").count(), 1);
    assert!(text.contains("(layers \"In1.Cu\" \"In2.Cu\")"));
    assert_eq!(
        result.bytes,
        encode(&doc, &Budget::default(), false).unwrap().bytes
    );
    let mut missing = doc.clone();
    missing.boards.get_mut("b1").unwrap().stackup = None;
    let result = encode(&missing, &Budget::default(), false).unwrap();
    assert!(!std::str::from_utf8(&result.bytes)
        .unwrap()
        .contains("(via "));
    for id in ["blind", "buried", "micro"] {
        assert!(result
            .notes
            .iter()
            .any(|n| n.field_paths.contains(&format!("/boards/b1/vias/{id}"))));
    }
}

fn has_note(notes: &[dutchman_board_core::Note], path: &str) -> bool {
    notes
        .iter()
        .any(|n| n.code == "target.feature_dropped" && n.field_paths.iter().any(|p| p == path))
}

#[test]
fn copper_order_alone_carries_vias_and_inner_routes() {
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/valid/four-layer-vias.json")).unwrap();
    value["boards"]["b1"]["routes"] = serde_json::json!({
        "inner": {"net":{"state":"net","id":"sig"},"layer":"in2","width":{"type":"fixed","width":0.25},"path":[{"curve":{"type":"line","start":{"x":5,"y":10},"end":{"x":15,"y":10}}}]}
    });
    let mut doc: Document = serde_json::from_value(value).unwrap();
    for stratum in &mut doc
        .boards
        .get_mut("b1")
        .unwrap()
        .stackup
        .as_mut()
        .unwrap()
        .strata
    {
        stratum.thickness = None;
    }
    let result = encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&result.bytes).unwrap();
    // The layers are named in order, and no thickness is made up for them.
    assert!(text.contains("(0 \"F.Cu\" signal) (4 \"In1.Cu\" signal) (6 \"In2.Cu\" signal)"));
    assert!(!text.contains("(stackup"));
    assert_eq!(text.matches("(via ").count(), 3);
    assert!(text.contains(
        "(segment (start 5 -10) (end 15 -10) (width 0.25) (layer \"In2.Cu\") (net \"SIG\"))"
    ));
}

#[test]
fn every_object_left_out_has_a_note_at_its_own_path() {
    let doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    let result = encode(&doc, &Budget::default(), false).unwrap();
    // A route with a curve that KiCad tracks do not have.
    let path = "/boards/b1/routes/r1";
    assert!(has_note(&result.notes, path), "{path}");
}

#[test]
fn a_footprint_is_written_by_name() {
    let mut doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    let board = doc.boards.get_mut("b1").unwrap();
    board.footprints.get_mut("fp_r0603").unwrap().name = Some("R0603".into());
    let result = encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&result.bytes).unwrap();
    assert!(text.contains("(footprint \"R0603\" "));
    // Without a name, the neutral ID stands in.
    assert!(text.contains("(footprint \"fp_zoo\" "));
}

#[test]
fn a_copper_layer_without_a_side_is_not_counted() {
    let mut value: serde_json::Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-envelope.json"
    ))
    .unwrap();
    value["boards"]["b"]["layers"]["unsided"] = serde_json::json!({"kind":"copper","side":"none"});
    let doc: Document = serde_json::from_value(value).unwrap();
    let result = encode(&doc, &Budget::default(), false).unwrap();
    let text = std::str::from_utf8(&result.bytes).unwrap();
    assert!(text.contains("thru_hole circle (size 0.6 0.6) (layers \"*.Cu\") (drill 0.3)"));
}

/// A bare board whose strata are this many copper layers. The layer IDs sort from the bottom up.
fn copper_board(count: usize) -> serde_json::Value {
    let id = |i: usize| format!("cu{:02}", count - i);
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/valid/six-layer-board.json")).unwrap();
    let board = &mut value["boards"]["b1"];
    for key in ["routes", "vias", "zones"] {
        board[key] = serde_json::json!({});
    }
    board["layers"] = serde_json::json!({});
    let mut strata = Vec::new();
    for i in 0..count {
        let side = match i {
            0 => "top",
            i if i + 1 == count => "bottom",
            _ => "internal",
        };
        board["layers"][id(i)] = serde_json::json!({"kind":"copper","side":side});
        board["routes"][format!("r{i:02}")] = serde_json::json!({
            "net":{"state":"net","id":"sig"},"layer":id(i),"width":{"type":"fixed","width":0.25},
            "path":[{"curve":{"type":"line","start":{"x":5,"y":i},"end":{"x":15,"y":i}}}]
        });
        strata.push(serde_json::json!({"id":format!("s{i}"),"layer":id(i)}));
    }
    board["stackup"] = serde_json::json!({"nominal_thickness":1.6,"strata":strata});
    value
}

fn encoded(value: serde_json::Value) -> (String, Vec<dutchman_board_core::Note>) {
    let doc: Document = serde_json::from_value(value).unwrap();
    let result = encode(&doc, &Budget::default(), false).unwrap();
    (String::from_utf8(result.bytes).unwrap(), result.notes)
}

#[test]
fn every_even_layer_count_has_the_layer_table_kicad_saves() {
    for count in (2..=32).step_by(2) {
        let (text, notes) = encoded(copper_board(count));
        let mut table = String::from("(layers (0 \"F.Cu\" signal) ");
        for i in 1..count - 1 {
            table.push_str(&format!("({} \"In{i}.Cu\" signal) ", 2 * i + 2));
        }
        table.push_str("(2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))\n");
        assert!(text.contains(&table), "{count} layers");
        assert_eq!(text.matches("(segment ").count(), count);
        assert!(!has_note(&notes, "/boards/b1/routes/r01"), "{count} layers");
        if count == 32 {
            assert!(text.contains("(62 \"In30.Cu\" signal)"));
            assert!(text.contains(
                "(segment (start 5 -30) (end 15 -30) (width 0.25) (layer \"In30.Cu\") (net \"SIG\"))"
            ));
        }
    }
}

#[test]
fn other_layer_counts_and_orders_keep_only_outer_copper() {
    let mut cases: Vec<_> = [3, 5, 31, 33, 34].map(copper_board).into();
    // An inner layer above the top one, and one layer that is in the stack twice.
    let mut swapped = copper_board(6);
    swapped["boards"]["b1"]["stackup"]["strata"]
        .as_array_mut()
        .unwrap()
        .swap(0, 1);
    let mut twice = copper_board(6);
    twice["boards"]["b1"]["stackup"]["strata"][2]["layer"] = serde_json::json!("cu05");
    cases.extend([swapped, twice]);
    for case in cases {
        let (text, notes) = encoded(case);
        assert!(text
            .contains("(layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))"));
        assert!(!text.contains("\"In"));
        assert_eq!(text.matches("(segment ").count(), 2);
        assert!(has_note(&notes, "/boards/b1/stackup"));
        assert!(has_note(&notes, "/boards/b1/routes/r01"));
        assert!(!has_note(&notes, "/boards/b1/routes/r00"));
    }
}

#[test]
fn each_via_kind_is_written_with_its_own_word() {
    let value =
        serde_json::from_str(include_str!("../../../examples/valid/six-layer-board.json")).unwrap();
    let (text, notes) = encoded(value);
    for via in [
        "(via (at 10 -25) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"B.Cu\")",
        "(via blind (at 15 -25) (size 0.8) (drill 0.4) (layers \"F.Cu\" \"In2.Cu\")",
        "(via buried (at 20 -25) (size 0.8) (drill 0.4) (layers \"In1.Cu\" \"In4.Cu\")",
        "(via micro (at 25 -25) (size 0.5) (drill 0.2) (layers \"In4.Cu\" \"B.Cu\")",
    ] {
        assert!(text.contains(via), "{via}");
    }
    assert_eq!(text.matches("(via ").count(), 4);
    // Nothing on this board changes its meaning, the buried via included.
    assert!(notes.iter().all(|n| n.code != "target.intent_flattened"));
}

/// The two-layer example with these strata, as layer ID and thickness.
fn stacked(strata: &[(Option<&str>, f64)]) -> (String, Vec<dutchman_board_core::Note>) {
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    let board = &mut value["boards"]["b1"];
    board["stackup"]["nominal_thickness"] = strata.iter().map(|(_, t)| t).sum::<f64>().into();
    let listed = strata.iter().enumerate();
    board["stackup"]["strata"] = listed
        .map(
            |(i, (layer, t))| serde_json::json!({"id":format!("s{i}"),"layer":layer,"thickness":t}),
        )
        .collect();
    encoded(value)
}

const MASK: (Option<&str>, f64) = (Some("top_mask"), 0.01);
const TOP: (Option<&str>, f64) = (Some("top_cu"), 0.035);
const BOTTOM: (Option<&str>, f64) = (Some("bot_cu"), 0.035);

#[test]
fn dielectrics_that_touch_are_the_sheets_of_one() {
    let (text, notes) = stacked(&[MASK, TOP, (None, 0.25), (None, 0.5), (None, 0.75), BOTTOM]);
    assert!(text.contains(
        "(setup (stackup\n(layer \"F.SilkS\" (type \"Top Silk Screen\") (color \"#FFFFFFFF\"))\n\
         (layer \"F.Paste\" (type \"Top Solder Paste\"))\n\
         (layer \"F.Mask\" (type \"Top Solder Mask\") (color \"#00661AE6\") (thickness 0.01))\n\
         (layer \"F.Cu\" (type \"copper\") (thickness 0.035))\n\
         (layer \"dielectric 1\" (thickness 0.25) addsublayer (thickness 0.5) addsublayer (thickness 0.75))\n\
         (layer \"B.Cu\" (type \"copper\") (thickness 0.035))\n"
    ));
    // Each sheet keeps its own thickness, so nothing is flattened.
    let flattened = notes
        .iter()
        .filter(|n| n.code == "target.intent_flattened")
        .flat_map(|n| &n.field_paths)
        .filter(|p| p.starts_with("/boards/b1/stackup/strata/"));
    assert_eq!(flattened.count(), 0);
}

#[test]
fn the_stack_lists_the_layers_of_the_table() {
    // KiCad 10.0.9 ignores a stack that does not. The example has a mask on top only.
    for (strata, mask) in [
        (
            vec![MASK, TOP, (None, 1.5), BOTTOM],
            "(layer \"F.Mask\" (type \"Top Solder Mask\") (color \"#00661AE6\") (thickness 0.01))",
        ),
        // A mask without a sheet has a line without a thickness, and a note.
        (
            vec![TOP, (None, 1.5), BOTTOM],
            "(layer \"F.Mask\" (type \"Top Solder Mask\") (color \"#00661AE6\"))",
        ),
    ] {
        let (text, notes) = stacked(&strata);
        let (table, rest) = text.split_once("(setup (stackup\n").unwrap();
        // The example's vias state the mask margin that follows the stack in `setup`.
        let (stack, _) = rest
            .split_once("\n)\n(pad_to_mask_clearance 0.05))\n")
            .unwrap();
        for name in [
            "F.SilkS", "F.Paste", "F.Mask", "B.Mask", "B.Paste", "B.SilkS",
        ] {
            let name = format!("\"{name}\"");
            let listed = usize::from(table.contains(&name));
            assert_eq!(stack.matches(&name).count(), listed, "{name}: {stack}");
        }
        assert!(stack.contains(mask), "{stack}");
        let unknown = notes.iter().any(|n| {
            n.message
                .starts_with("The original board does not give this value")
                && n.field_paths
                    .iter()
                    .any(|p| p == "/boards/b1/stackup/strata")
        });
        // The bottom part's pad has a mask opening, so B.Mask is in the table, without a sheet.
        let bare = |line: &str| line.contains(".Mask\"") && !line.contains("thickness");
        assert_eq!(unknown, stack.lines().any(bare), "{stack}");
    }
}

#[test]
fn a_sheet_in_a_place_our_boards_do_not_show_leaves_the_stack_out() {
    for (strata, at) in [
        // A dielectric above the top copper, and one below the bottom copper.
        (vec![(None, 0.1), TOP, (None, 1.5), BOTTOM], 0),
        (vec![TOP, (None, 1.5), BOTTOM, (None, 0.1)], 3),
        // A mask under the copper, two masks, and copper on copper.
        (vec![TOP, MASK, (None, 1.5), BOTTOM], 1),
        (vec![MASK, MASK, TOP, (None, 1.5), BOTTOM], 1),
        (vec![TOP, BOTTOM], 1),
    ] {
        let (text, notes) = stacked(&strata);
        assert!(!text.contains("(stackup"), "{strata:?}");
        // The layer table does not need the sheets.
        assert!(text.contains("(layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)"));
        let path = format!("/boards/b1/stackup/strata/{at}");
        assert!(has_note(&notes, &path), "{strata:?}");
    }
}

/// The six-layer example has four vias and two inner tracks, 0.25 wide on In3.Cu and 0.4 wide on
/// In4.Cu. An inner layer outside its stack must take none of them.
#[test]
fn an_inner_layer_outside_the_stack_takes_no_copper_with_it() {
    let plain: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/valid/six-layer-board.json")).unwrap();
    let (before, _) = encoded(plain.clone());
    assert_eq!(before.matches("(via ").count(), 4);

    let mut value = plain;
    let id = value["boards"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap()
        .clone();
    let board = &mut value["boards"][&id];
    board["layers"]["a-unused"] =
        serde_json::json!({"kind":"copper","side":"internal","name":"Spare"});
    for via in ["through", "blind", "buried", "micro"] {
        board["vias"][via]["padstack"]["layers"]["a-unused"] =
            serde_json::json!({"state":"no_copper"});
    }
    let path = format!("/boards/{id}/layers/a-unused");
    let (text, notes) = encoded(value.clone());
    assert_eq!(text, before);
    // The layer holds nothing, so nothing is lost when KiCad's table does not have it.
    assert!(notes.iter().all(|n| !n.field_paths.contains(&path)));

    let board = &mut value["boards"][&id];
    board["vias"]["through"]["padstack"]["layers"]["a-unused"] =
        board["vias"]["through"]["padstack"]["layers"]["gnd"].clone();
    let mut stray = board["routes"]["inner_signal"].clone();
    stray["layer"] = "a-unused".into();
    board["routes"]["stray"] = stray;
    let (text, notes) = encoded(value);
    assert_eq!(text, before);
    let about: Vec<_> = notes
        .iter()
        .filter(|n| n.message.contains("\"Spare\""))
        .collect();
    assert_eq!(about.len(), 1);
    assert_eq!(about[0].count, 2);
    assert_eq!(
        about[0].field_paths,
        [
            format!("/boards/{id}/routes/stray"),
            format!("/boards/{id}/vias/through/padstack/layers/a-unused")
        ]
    );
    assert!(has_note(&notes, &format!("/boards/{id}/routes/stray")));
}

#[test]
fn a_stated_empty_pad_number_is_written_empty_without_a_note() {
    let mut doc: Document =
        serde_json::from_str(include_str!("../../../examples/valid/two-layer-board.json")).unwrap();
    let board = doc.boards.get_mut("b1").unwrap();
    let users = board
        .components
        .values()
        .filter(|c| c.footprint == "fp_r0603")
        .count();
    board
        .footprints
        .get_mut("fp_r0603")
        .unwrap()
        .pads
        .get_mut("p1")
        .unwrap()
        .number = Some(String::new());
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    assert!(!encoded
        .notes
        .iter()
        .any(|n| n.field_paths.iter().any(|p| p.ends_with("/pads/p1/number"))));
    let text = String::from_utf8(encoded.bytes).unwrap();
    assert!(users > 0);
    assert_eq!(text.matches("(pad \"\" smd ").count(), users);
}

#[test]
fn a_very_short_outline_segment_is_joined_to_the_line_beside_it() {
    // A rectangle of 10.0000025 by 5 mm whose bottom edge ends in a step of 2.5 nm.
    let mut value = copper_board(2);
    let corners = [
        [0.0, 0.0],
        [10.0, 0.0],
        [10.0000025, 0.0],
        [10.0000025, 5.0],
        [0.0, 5.0],
    ];
    let outer: Vec<_> = (corners.iter())
        .zip(corners.iter().cycle().skip(1))
        .map(|(a, b)| {
            serde_json::json!({"curve":{"type":"line",
                "start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
        })
        .collect();
    value["boards"]["b1"]["boundary"] = serde_json::json!([{"outer": outer}]);
    let (text, notes) = encoded(value);
    let edges: Vec<_> = text
        .lines()
        .filter(|l| l.contains("(layer \"Edge.Cuts\")"))
        .collect();
    assert_eq!(edges.len(), 4, "{edges:?}");
    assert!(edges[0].starts_with("(gr_line (start 0 0) (end 10.0000025 0)"));
    assert!(edges[1].starts_with("(gr_line (start 10.0000025 0) (end 10.0000025 -5)"));
    assert!(notes.iter().any(|n| n.code == "target.intent_flattened"
        && n.field_paths.iter().any(|p| p == "/boards/b1/boundary/0")));
}

/// A layer that the table does not get is noted only when something is on it.
#[test]
fn only_a_layer_that_holds_something_is_missed_in_the_table() {
    let mut value: serde_json::Value =
        serde_json::from_str(include_str!("../../../examples/valid/six-layer-board.json")).unwrap();
    let id = value["boards"]
        .as_object()
        .unwrap()
        .keys()
        .next()
        .unwrap()
        .clone();
    let board = &mut value["boards"][&id];
    for spare in ["spare", "used"] {
        board["layers"][spare] =
            serde_json::json!({"kind":"unclassified","side":"none","name": spare});
    }
    board["graphics"]["stray"] = serde_json::json!({"layer": "used", "filled": false,
        "stroke": {"width": 0.1}, "geometry": {"type": "path", "path": [
            {"curve": {"type": "line", "start": {"x": 0, "y": 0}, "end": {"x": 1, "y": 0}}}]}});
    let (_, notes) = encoded(value);
    let missed: Vec<_> = notes
        .iter()
        .filter(|n| n.message.starts_with("KiCad's layer table does not get"))
        .collect();
    assert_eq!(missed.len(), 1, "{missed:?}");
    assert_eq!(missed[0].field_paths, [format!("/boards/{id}/layers/used")]);
}
