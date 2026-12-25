//! Via spans, port names, and trace routes as written. The via numbers are those of
//! `examples/valid/four-layer-vias.json`, listed in `examples/README.md`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Disposition, Note};
use dutchman_board_format_tscircuit::encode;
use serde_json::{json, Value};

const VIAS: &str = include_str!("../../../examples/valid/four-layer-vias.json");
const PADS: &str = include_str!("../../../examples/valid/tscircuit-connectivity.json");

/// Encodes an example after `change` to its one board.
fn written(example: &str, change: impl Fn(&mut Value)) -> (Vec<Value>, Vec<Note>) {
    let mut value: Value = serde_json::from_str(example).unwrap();
    let boards = value["boards"].as_object_mut().unwrap();
    assert_eq!(boards.len(), 1);
    change(boards.values_mut().next().unwrap());
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    (
        serde_json::from_slice(&encoded.bytes).unwrap(),
        encoded.notes,
    )
}

fn of<'a>(elements: &'a [Value], kind: &str) -> Vec<&'a Value> {
    elements.iter().filter(|e| e["type"] == kind).collect()
}

fn via<'a>(elements: &'a [Value], id: &str) -> Option<&'a Value> {
    let end = format!("/vias/{id}");
    elements.iter().find(|e| {
        e["pcb_via_id"]
            .as_str()
            .is_some_and(|path| path.ends_with(&end))
    })
}

fn noted(notes: &[Note], code: &str, end: &str) -> bool {
    notes
        .iter()
        .any(|n| n.code == code && n.field_paths.iter().any(|p| p.ends_with(end)))
}

fn lost(notes: &[Note], end: &str) -> bool {
    noted(notes, "target.feature_dropped", end)
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

#[test]
fn partial_vias_name_their_drill_layers() {
    let (elements, notes) = written(VIAS, |_| {});
    for (id, x, y, size, drill, from, to) in [
        ("blind", 130.0, -115.0, 0.8, 0.4, "top", "inner1"),
        ("buried", 135.0, -115.0, 0.8, 0.4, "inner1", "inner2"),
        ("micro", 130.0, -150.0, 0.5, 0.2, "top", "inner1"),
    ] {
        let via = via(&elements, id).unwrap();
        near(&via["x"], x);
        near(&via["y"], y);
        near(&via["outer_diameter"], size);
        near(&via["hole_diameter"], drill);
        assert_eq!(via["topmost_drill_layer"], from, "{id}");
        assert_eq!(via["bottommost_drill_layer"], to, "{id}");
        assert_eq!(via["from_layer"], from, "{id}");
        assert_eq!(via["to_layer"], to, "{id}");
        assert_eq!(via["layers"], json!([from, to]), "{id}");
        assert_eq!(via["through_hole"], false, "{id}");
        let net = via["source_net_id"].as_str().unwrap();
        assert!(of(&elements, "source_net")
            .iter()
            .any(|e| e["source_net_id"] == net && e["name"] == "SIG"));
        // The whole via is not reported as left out.
        assert!(!lost(&notes, &format!("/vias/{id}")), "{id}");
    }
    // Only the microvia's kind has no field.
    assert!(lost(&notes, "/vias/micro/via_type"));
    assert!(!lost(&notes, "/vias/blind/via_type"));
}

#[test]
fn a_via_reaching_the_bottom_is_blind_and_skips_layers_without_copper() {
    let ring = json!({"state":"shape","shape":{"type":"circle","diameter":0.8}});
    // A via on no net loses nothing; one whose net is unknown gets a note.
    for (state, noted) in [("unconnected", false), ("unknown", true)] {
        let (elements, notes) = written(VIAS, |board| {
            let via = &mut board["vias"]["blind"];
            via["span"] = json!({"start":"in1","end":"bot_cu"});
            via["drills"][0]["span"] = json!({"type":"layers","start":"in1","end":"bot_cu"});
            via["padstack"]["layers"] =
                json!({"in1": ring, "in2": {"state":"no_copper"}, "bot_cu": ring});
            via["net"] = json!({"state": state});
            via["fill"] = "plugged".into();
        });
        let via = via(&elements, "blind").unwrap();
        assert_eq!(via["topmost_drill_layer"], "inner1");
        assert_eq!(via["bottommost_drill_layer"], "bottom");
        assert_eq!(via["layers"], json!(["inner1", "bottom"]));
        assert!(via.get("source_net_id").is_none());
        assert_eq!(lost(&notes, "/vias/blind/net"), noted, "{state}");
        assert!(lost(&notes, "/vias/blind/fill"));
    }
}

/// The via of `tscircuit-connectivity.json` is at (0, 8), 0.6 mm wide with a 0.3 mm hole.
#[test]
fn a_through_via_notes_its_net_only_when_it_is_unknown() {
    for (state, noted) in [("unconnected", false), ("unknown", true)] {
        let (elements, notes) = written(PADS, |board| {
            for via in board["vias"].as_object_mut().unwrap().values_mut() {
                via["net"] = json!({"state": state});
            }
        });
        let vias = of(&elements, "pcb_via");
        assert_eq!(vias.len(), 1);
        near(&vias[0]["x"], 0.0);
        near(&vias[0]["y"], 8.0);
        near(&vias[0]["outer_diameter"], 0.6);
        near(&vias[0]["hole_diameter"], 0.3);
        assert!(vias[0].get("source_net_id").is_none());
        let id = vias[0]["pcb_via_id"].as_str().unwrap();
        assert_eq!(lost(&notes, &format!("{id}/net")), noted, "{state}");
    }
}

/// R1 of `tscircuit-connectivity.json` has its surface pad at (-11, 0) and its plated pad at (-9, 0).
#[test]
fn a_pad_notes_its_net_only_when_it_is_unknown_or_left_out() {
    let pads = |net: Option<&str>| {
        let (elements, notes) = written(PADS, |board| {
            let part = &mut board["components"]["c"];
            part["pad_nets"] = json!({});
            if let Some(state) = net {
                part["pad_nets"] = json!({"p": {"state": state}, "plated": {"state": state}});
            }
            board["nets"]["signal"]["pins"] = json!([]);
        });
        for (kind, x) in [("pcb_smtpad", -11.0), ("pcb_plated_hole", -9.0)] {
            let pads = of(&elements, kind);
            assert_eq!(pads.len(), 1);
            near(&pads[0]["x"], x);
            near(&pads[0]["y"], 0.0);
            assert!(pads[0].get("pcb_port_id").is_none());
        }
        ["p", "plated"].map(|pad| lost(&notes, &format!("/components/c/pad_nets/{pad}")))
    };
    assert_eq!(pads(Some("unconnected")), [false; 2]);
    assert_eq!(pads(Some("unknown")), [true; 2]);
    assert_eq!(pads(None), [true; 2]);
}

/// A via that only joins planes has no ring at all: its copper ends at its 0.4 mm hole.
#[test]
fn a_via_without_a_ring_is_as_wide_as_its_hole() {
    let (elements, _) = written(VIAS, |board| {
        let none = json!({"state":"no_copper"});
        board["vias"]["buried"]["padstack"]["layers"] = json!({"in1": none, "in2": none});
    });
    let via = via(&elements, "buried").unwrap();
    near(&via["outer_diameter"], 0.4);
    near(&via["hole_diameter"], 0.4);
    assert_eq!(via["topmost_drill_layer"], "inner1");
    assert_eq!(via["bottommost_drill_layer"], "inner2");
    assert_eq!(via["layers"], json!([]));
}

#[test]
fn a_via_with_two_ring_sizes_gets_the_smaller_one() {
    let written = |change: fn(&mut Value)| {
        let (elements, notes) = written(VIAS, |board| {
            board["layers"]["mask_top"] = json!({"kind":"solder_mask","side":"top"});
            change(&mut board["vias"]["blind"]["padstack"]["layers"]);
        });
        let size = via(&elements, "blind").unwrap()["outer_diameter"].clone();
        (
            size,
            noted(&notes, "target.intent_flattened", "/vias/blind"),
        )
    };
    let (size, said) = written(|layers| layers["in1"]["shape"]["diameter"] = 0.7.into());
    near(&size, 0.7);
    assert!(said);
    // An opening in the mask that is smaller than the ring takes no copper away.
    let (size, said) = written(|layers| {
        layers["mask_top"] = json!({"state":"shape","shape":{"type":"circle","diameter":0.5}});
    });
    near(&size, 0.8);
    assert!(!said);
}

#[test]
fn a_span_that_is_unknown_or_contradicts_itself_is_left_out() {
    type Change = fn(&mut Value);
    let changes: [(&str, Change); 8] = [
        ("no span", |v| {
            v.as_object_mut().unwrap().remove("span");
        }),
        ("a drill of unknown depth", |v| {
            v["drills"][0]["span"] = json!({"type":"unknown"});
        }),
        ("another drill span", |v| {
            v["drills"][0]["span"] = json!({"type":"layers","start":"top_cu","end":"in2"});
        }),
        ("the wrong type", |v| v["via_type"] = "buried".into()),
        ("a through type", |v| v["via_type"] = "through".into()),
        ("copper beyond the span", |v| {
            v["padstack"]["layers"]["in2"] = v["padstack"]["layers"]["in1"].clone();
        }),
        ("an unplated drill", |v| {
            v["drills"][0]["plating"] = "unplated".into();
        }),
        ("no drill", |v| v["drills"] = json!([])),
    ];
    for (what, change) in changes {
        let (elements, notes) = written(VIAS, |board| change(&mut board["vias"]["blind"]));
        assert!(via(&elements, "blind").is_none(), "{what}");
        assert!(lost(&notes, "/vias/blind"), "{what}");
        assert!(via(&elements, "buried").is_some(), "{what}");
    }
    // Without the strata the inner layers have no order.
    let (elements, notes) = written(VIAS, |board| board["stackup"]["strata"] = json!([]));
    assert!(of(&elements, "pcb_via").is_empty());
    for id in ["blind", "buried", "micro"] {
        assert!(lost(&notes, &format!("/vias/{id}")), "{id}");
    }
}

/// The port of pad `id`: its name, and whether the pad, port, and net are linked.
fn port(elements: &[Value], id: &str) -> Option<String> {
    let port_id = format!("b/c/pads/{id}/port");
    let source = of(elements, "source_port")
        .into_iter()
        .find(|e| e["source_port_id"] == port_id.as_str())?;
    assert!(elements.iter().any(|e| {
        (e["type"] == "pcb_smtpad" || e["type"] == "pcb_plated_hole")
            && e["pcb_port_id"] == port_id.as_str()
    }));
    assert!(of(elements, "pcb_port")
        .iter()
        .any(|e| e["source_port_id"] == port_id.as_str()));
    assert!(of(elements, "source_trace").iter().any(|e| {
        e["connected_source_net_ids"] == json!(["b/nets/signal"])
            && e["connected_source_port_ids"]
                .as_array()
                .unwrap()
                .contains(&json!(port_id))
    }));
    Some(source["name"].as_str().unwrap().to_string())
}

#[test]
fn a_known_pad_number_names_the_port() {
    let (elements, notes) = written(PADS, |_| {});
    assert_eq!(port(&elements, "p").unwrap(), "1");
    assert_eq!(port(&elements, "plated").unwrap(), "2");
    assert!(!notes.iter().any(|n| n.code == "source.recovery_applied"));
}

#[test]
fn a_pad_without_a_number_keeps_its_net_on_a_generated_port() {
    // A missing number and a blank one both leave the pad unnumbered.
    for number in [Value::Null, json!(" ")] {
        let (elements, notes) = written(PADS, |board| {
            board["footprints"]["fp"]["pads"]["p"]["number"] = number.clone();
        });
        assert_eq!(port(&elements, "p").unwrap(), "unnumbered-p");
        assert_eq!(port(&elements, "plated").unwrap(), "2");
        let generated: Vec<_> = notes
            .iter()
            .filter(|n| n.code == "source.recovery_applied")
            .collect();
        assert_eq!(generated.len(), 1);
        assert_eq!(generated[0].disposition, Disposition::Substituted);
        assert_eq!(
            generated[0].field_paths,
            ["/boards/b/footprints/fp/pads/p/number"]
        );
        assert!(generated[0].message.contains("unnumbered-p"));
    }
}

#[test]
fn a_generated_name_never_repeats_a_real_number() {
    let (elements, _) = written(PADS, |board| {
        let pads = &mut board["footprints"]["fp"]["pads"];
        pads["p"]["number"] = Value::Null;
        pads["plated"]["number"] = "unnumbered-p".into();
    });
    assert_eq!(port(&elements, "plated").unwrap(), "unnumbered-p");
    assert_eq!(port(&elements, "p").unwrap(), "unnumbered-p-");
}

#[test]
fn a_pad_without_a_net_gets_no_generated_port() {
    let (elements, notes) = written(PADS, |board| {
        board["footprints"]["fp"]["pads"]["p"]["number"] = Value::Null;
        board["components"]["c"]["pad_nets"]["p"] = json!({"state":"unconnected"});
        board["nets"]["signal"]["pins"] = json!([{"component":"c","pad":"plated"}]);
    });
    assert!(port(&elements, "p").is_none());
    assert!(!notes.iter().any(|n| n.code == "source.recovery_applied"));
}

#[test]
fn routes_that_meet_at_a_via_stay_separate_traces() {
    let line = |a: [f64; 2], b: [f64; 2]| json!([{"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}}]);
    let (elements, _) = written(PADS, |board| {
        let mut top = board["routes"]["r"].clone();
        // The via is at (0, 8); one route ends there and the other starts there.
        top["path"] = line([-5.0, 8.0], [0.0, 8.0]);
        let mut bottom = top.clone();
        bottom["layer"] = "bottom".into();
        bottom["path"] = line([0.0, 8.0], [5.0, 8.0]);
        board["routes"] = json!({"top": top, "bottom": bottom});
    });
    let traces = of(&elements, "pcb_trace");
    assert_eq!(traces.len(), 2);
    for trace in traces {
        let route = trace["route"].as_array().unwrap();
        assert_eq!(route.len(), 2);
        assert!(route
            .iter()
            .all(|p| p["route_type"] == "wire" && p["layer"] == route[0]["layer"]));
        // They still share the net.
        assert_eq!(trace["source_trace_id"], "b/nets/signal/trace");
    }
    assert_eq!(of(&elements, "pcb_via").len(), 1);
}

#[test]
fn an_empty_pad_number_is_the_one_port_hint_and_needs_no_note() {
    let (elements, notes) = written(PADS, |board| {
        board["footprints"]["fp"]["pads"]["p"]["number"] = json!("");
    });
    assert_eq!(port(&elements, "p").unwrap(), "unnumbered-p");
    assert!(!notes.iter().any(|n| n.code == "source.recovery_applied"));
    let pad = of(&elements, "pcb_smtpad")
        .into_iter()
        .find(|e| e["pcb_port_id"] == "b/c/pads/p/port")
        .unwrap();
    assert_eq!(pad["port_hints"], json!([""]));
}

/// The second face of pad `p` gets the ID `p/bottom`, which another pad of the part has as its own.
#[test]
fn a_pad_named_like_the_other_face_of_a_pad_keeps_its_own_net() {
    let mut value: Value = serde_json::from_str(include_str!(
        "../../../examples/valid/tscircuit-connectivity.json"
    ))
    .unwrap();
    let board = &mut value["boards"]["b"];
    board["nets"]["a"] = json!({"net_name":"A"});
    let pads = &mut board["footprints"]["fp"]["pads"];
    let face = pads["p"]["padstack"]["layers"]["top"].clone();
    pads["p"]["padstack"]["layers"]["bottom"] = face.clone();
    pads["p/bottom"] = json!({"number":"3","position":{"x":7,"y":0},
        "padstack":{"layers":{"top":face}}});
    board["components"]["c"]["pad_nets"]["p/bottom"] = json!({"state":"net","id":"a"});
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let pads: Vec<&Value> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_smtpad")
        .collect();
    assert_eq!(pads.len(), 3);
    let ids: std::collections::BTreeSet<&str> = pads
        .iter()
        .map(|e| e["pcb_smtpad_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids.len(), 3, "{ids:?}");
    // Part `c` is at x = -12: `p` is at -11 on both sides, and the other pad is at -5.
    for pad in pads {
        let own = (pad["x"].as_f64().unwrap() + 5.0).abs() < 0.001;
        let net = if own {
            "b/nets/a/trace"
        } else {
            "b/nets/signal/trace"
        };
        let trace = elements
            .iter()
            .find(|e| e["type"] == "source_trace" && e["source_trace_id"] == net)
            .unwrap();
        let ports = trace["connected_source_port_ids"].as_array().unwrap();
        assert!(ports.contains(&pad["pcb_port_id"]), "{pad}");
    }
}
