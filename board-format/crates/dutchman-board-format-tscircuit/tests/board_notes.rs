//! What the document says about the project and the board beside their geometry. The test board
//! is 20 by 10 mm and 1.6 mm thick, with copper on the top and bottom, and one part whose round
//! surface pad, 1 mm across, is at (-3, 0). A board with nothing to lose gets no note, and each
//! test adds one kind of content and reads the notes at its exact fields.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note};
use dutchman_board_format_tscircuit::encode;
use serde_json::{json, Value};

fn line(from: (f64, f64), to: (f64, f64)) -> Value {
    json!({"curve":{"type":"line","start":{"x":from.0,"y":from.1},"end":{"x":to.0,"y":to.1}}})
}

fn plain() -> Value {
    let corners = [(-10.0, -5.0), (10.0, -5.0), (10.0, 5.0), (-10.0, 5.0)];
    let outer: Vec<_> = (0..4)
        .map(|i| line(corners[i], corners[(i + 1) % 4]))
        .collect();
    let pad = json!({"number":"1","position":{"x":0,"y":0},"padstack":{"layers":{
        "top":{"state":"shape","shape":{"type":"circle","diameter":1}}}}});
    json!({"format":"name.pcb","format_version":"1.0","project":{"id":"plain"},"boards":{"b":{
        "boundary":[{"outer":outer}],
        "stackup":{"nominal_thickness":1.6},
        "layers":{"top":{"kind":"copper","side":"top"},
            "bottom":{"kind":"copper","side":"bottom"}},
        "footprints":{"fp":{"pads":{"p":pad}}},
        "components":{"c":{"footprint":"fp","designator":"R1","body_mode":"unknown",
            "placement":{"position":{"x":-3,"y":0},"side":"top"},
            "pad_nets":{"p":{"state":"unconnected"}}}}}}})
}

/// The `pcb_board`, if any, and the notes of the plain board after `change`.
fn written(change: impl FnOnce(&mut Value)) -> (Option<Value>, Vec<Note>) {
    let mut value = plain();
    change(&mut value);
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let board = elements.into_iter().find(|e| e["type"] == "pcb_board");
    (board, encoded.notes)
}

/// Every noted path, in order.
fn paths(notes: &[Note]) -> Vec<&str> {
    let mut paths: Vec<_> = notes
        .iter()
        .flat_map(|n| n.field_paths.iter().map(String::as_str))
        .collect();
    paths.sort_unstable();
    paths
}

fn message<'a>(notes: &'a [Note], path: &str) -> &'a str {
    let note = notes
        .iter()
        .find(|n| n.field_paths.iter().any(|p| p == path));
    &note.unwrap_or_else(|| panic!("no note at {path}")).message
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

#[test]
fn a_board_with_nothing_to_lose_gets_no_note() {
    let (board, notes) = written(|document| {
        // An empty name, an origin at zero, and colors that state nothing hold nothing.
        let board = &mut document["boards"]["b"];
        board["name"] = json!("");
        board["frame"] = json!({"origin":{"x":0,"y":0}});
        board["appearance"] = json!({"solder_mask":{},"silkscreen":{},"board_edge":{}});
    });
    assert!(notes.is_empty(), "{notes:?}");
    let board = board.unwrap();
    near(&board["width"], 20.0);
    near(&board["height"], 10.0);
    near(&board["thickness"], 1.6);
    for field in [
        "solder_mask_color",
        "silkscreen_color",
        "material",
        "default_nominal_trace_width",
    ] {
        assert!(board.get(field).is_none(), "{field}");
    }
    let document = serde_json::from_value(plain()).unwrap();
    assert!(encode(&document, &Budget::default(), true).is_ok());
}

#[test]
fn the_project_and_extensions_are_named() {
    let (_, notes) = written(|document| {
        document["project"]["name"] = json!("Lamp");
        document["project"]["attributes"] = json!({"rev/a": "2"});
        document["extensions"] =
            json!({"acme.example":{"version":"1","required":false,"value":[1]}});
    });
    assert_eq!(
        paths(&notes),
        [
            "/extensions/acme.example",
            "/project/attributes/rev~1a",
            "/project/name"
        ]
    );
    assert!(message(&notes, "/project/name").contains("\"Lamp\""));
    assert!(message(&notes, "/extensions/acme.example").contains("\"acme.example\""));
}

#[test]
fn a_board_name_and_origin_are_named() {
    let (_, notes) = written(|document| {
        let board = &mut document["boards"]["b"];
        board["name"] = json!("main");
        board["frame"] = json!({"origin":{"x":25,"y":0},
            "source_transform":{"matrix":[1,0,0,5, 0,1,0,0, 0,0,1,0]}});
    });
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/frame/origin",
            "/boards/b/frame/source_transform",
            "/boards/b/name"
        ]
    );
}

#[test]
fn one_color_of_each_kind_is_written() {
    let (board, notes) = written(|document| {
        document["boards"]["b"]["appearance"] = json!({
            "solder_mask":{"top":{"rgba":[1,0,0,1]},"bottom":{"rgba":[1,0,0,1]}},
            "silkscreen":{"bottom":{"source":"white"}}});
    });
    assert!(notes.is_empty(), "{notes:?}");
    let board = board.unwrap();
    assert_eq!(board["solder_mask_color"], "#ff0000");
    assert_eq!(board["silkscreen_color"], "white");
}

#[test]
fn what_the_colors_and_finish_lose_is_named() {
    let (board, notes) = written(|document| {
        document["boards"]["b"]["appearance"] = json!({
            "solder_mask":{"top":{"source":"Green","rgba":[0,0.4,0,1]},
                "bottom":{"rgba":[0,0,1,1]}},
            "silkscreen":{"top":{"rgba":[0.5,1,1,0]}},
            "surface_finish":{"source":"ENIG"},
            "board_edge":{"source":"tan"}});
    });
    let board = board.unwrap();
    assert_eq!(board["solder_mask_color"], "#006600");
    assert_eq!(board["silkscreen_color"], "#80ffff00");
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/appearance/board_edge",
            "/boards/b/appearance/silkscreen/top/rgba",
            "/boards/b/appearance/solder_mask/bottom",
            "/boards/b/appearance/solder_mask/top/source",
            "/boards/b/appearance/surface_finish"
        ]
    );
    let rounded = notes.iter().find(|n| n.code == "numeric.quantized");
    assert!(rounded.is_some_and(|n| n.error_bound.is_some()));
}

#[test]
fn the_one_preferred_track_width_is_written() {
    let (board, notes) = written(|document| {
        document["boards"]["b"]["rules"] = json!({
            "width":{"scope":[{"type":"all"}],
                "constraint":{"type":"track_width","min":0.1,"preferred":0.2,"max":0.5}},
            "gap":{"scope":[{"type":"all"}],"constraint":{"type":"clearance","min":0.15}}});
    });
    near(&board.unwrap()["default_nominal_trace_width"], 0.2);
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/rules/gap",
            "/boards/b/rules/width/constraint/max",
            "/boards/b/rules/width/constraint/min"
        ]
    );
    assert!(message(&notes, "/boards/b/rules/gap").contains("clearance"));
}

#[test]
fn two_preferred_track_widths_are_not_written() {
    let (board, notes) = written(|document| {
        let rule = |width: f64| {
            json!({"scope":[{"type":"all"}],
                "constraint":{"type":"track_width","preferred":width}})
        };
        document["boards"]["b"]["rules"] = json!({"one":rule(0.2),"two":rule(0.3)});
    });
    assert!(board.unwrap().get("default_nominal_trace_width").is_none());
    assert_eq!(
        paths(&notes),
        ["/boards/b/rules/one", "/boards/b/rules/two"]
    );
}

#[test]
fn a_layer_says_what_of_it_is_lost() {
    let (_, notes) = written(|document| {
        let layers = &mut document["boards"]["b"]["layers"];
        layers["top"]["name"] = json!("Top Layer");
        layers["top"]["copper_type"] = json!("signal");
        // Its partner is the other side's layer of its kind, which top and bottom already say.
        layers["top"]["paired_layer"] = json!("bottom");
        layers["bottom"]["paired_layer"] = json!("top");
        layers["bottom"]["mapping_origin"] = json!({"origin":"source"});
        layers["notes"] = json!({"kind":"mechanical","side":"none","name":"Mechanical 1"});
        layers["loose"] = json!({"kind":"copper","side":"none"});
        layers["silk"] = json!({"kind":"silkscreen","side":"top"});
        layers["ink"] = json!({"kind":"silkscreen","side":"none"});
    });
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/layers/ink",
            "/boards/b/layers/loose",
            "/boards/b/layers/notes",
            "/boards/b/layers/top/copper_type",
            "/boards/b/layers/top/name"
        ]
    );
    assert!(message(&notes, "/boards/b/layers/notes").contains("Mechanical 1"));
    assert!(message(&notes, "/boards/b/layers/top/name").contains("name and copper type"));
}

#[test]
fn a_footprint_that_no_part_uses_is_named() {
    let (_, notes) = written(|document| {
        let spare = document["boards"]["b"]["footprints"]["fp"].clone();
        document["boards"]["b"]["footprints"]["spare"] = spare;
    });
    assert_eq!(paths(&notes), ["/boards/b/footprints/spare"]);
}

/// Copper, FR-4, and copper: 0.035, 1.53, and 0.035 mm.
fn sheets(material: &str) -> Value {
    json!({"nominal_thickness":1.6,"strata":[
        {"id":"s1","layer":"top","thickness":0.035,"material":"copper"},
        {"id":"s2","thickness":1.53,"material":material,"dielectric_constant":4.5},
        {"id":"s3","layer":"bottom","thickness":0.035}]})
}

#[test]
fn a_substrate_of_fr4_is_written_and_the_sheets_are_named() {
    let (board, notes) = written(|document| {
        document["boards"]["b"]["stackup"] = sheets("FR-4");
    });
    assert_eq!(board.unwrap()["material"], "fr4");
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/stackup/strata/0/thickness",
            "/boards/b/stackup/strata/1/dielectric_constant",
            "/boards/b/stackup/strata/1/thickness",
            "/boards/b/stackup/strata/2/thickness"
        ]
    );
}

#[test]
fn a_material_without_a_name_in_the_format_is_noted() {
    let (board, notes) = written(|document| {
        document["boards"]["b"]["stackup"] = sheets("PP-006");
    });
    assert!(board.unwrap().get("material").is_none());
    let path = "/boards/b/stackup/strata/1/material";
    assert!(message(&notes, path).contains("\"PP-006\""));
}

#[test]
fn without_an_outline_the_board_fields_are_named() {
    let (board, notes) = written(|document| {
        let board = &mut document["boards"]["b"];
        board["boundary"] = json!([]);
        board["appearance"] = json!({"solder_mask":{"top":{"source":"red"}}});
        board["rules"] = json!({"width":{"scope":[{"type":"all"}],
            "constraint":{"type":"track_width","preferred":0.2}}});
    });
    assert!(board.is_none());
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/appearance/solder_mask/top",
            "/boards/b/rules/width",
            "/boards/b/stackup/nominal_thickness"
        ]
    );
}

#[test]
fn the_type_of_a_dielectric_is_noted() {
    let (_, notes) = written(|document| {
        document["boards"]["b"]["stackup"] = json!({"nominal_thickness":1.6,
            "strata":[{"id":"core","dielectric_type":"core"}]});
    });
    let path = "/boards/b/stackup/strata/0/dielectric_type";
    assert!(message(&notes, path).contains("core or prepreg"));
}

#[test]
fn a_part_that_is_not_mirrored_has_no_note() {
    let (_, notes) = written(|document| {
        document["boards"]["b"]["components"]["c"]["placement"]["mirror"] = json!(false);
    });
    assert_eq!(paths(&notes), [""; 0]);
}

#[test]
fn a_component_class_is_not_noted_again_as_a_group() {
    let member = json!([{"kind":"component","id":"c"}]);
    let class = json!({"name":"Power","attributes":{"kind":"component_class"},"members":member});
    let (_, notes) = written(|document| {
        document["boards"]["b"]["groups"] = json!({"class": class});
    });
    assert_eq!(paths(&notes), ["/boards/b/groups/class"]);
    let (_, notes) = written(|document| {
        document["boards"]["b"]["groups"] = json!({"class": class, "plain": {"members": member}});
    });
    assert_eq!(
        paths(&notes),
        ["/boards/b/groups", "/boards/b/groups/class"]
    );
}

#[test]
fn the_part_of_a_copper_shape_and_the_source_records_are_noted() {
    let (_, notes) = written(|document| {
        document["source_fidelity"] =
            json!([{"id":"s","source_format":"other","edit_validity":"unknown"}]);
        let corners = [(5.0, 0.0), (6.0, 0.0), (6.0, 1.0), (5.0, 1.0)];
        let outer: Vec<_> = (0..4)
            .map(|i| line(corners[i], corners[(i + 1) % 4]))
            .collect();
        document["boards"]["b"]["copper_regions"] = json!({"r":{"layer":"top",
            "net":{"state":"unconnected"},"owner":{"kind":"component","id":"c"},
            "regions":[{"outer":outer}]}});
    });
    let paths = paths(&notes);
    for expected in ["/source_fidelity", "/boards/b/copper_regions/r/owner"] {
        assert!(paths.contains(&expected), "{expected}: {paths:?}");
    }
}

#[test]
fn unwritten_collections_keep_their_notes_with_locks_and_line_styles() {
    let (_, notes) = written(|document| {
        let board = &mut document["boards"]["b"];
        board["layers"]["silk"] = json!({"kind":"silkscreen","side":"top"});
        board["nets"]["n"] = json!({"net_name":"one"});

        board["frames"] = json!({"f":{"layer":"silk","min":{"x":1,"y":1},
        "max":{"x":2,"y":2},"locked":true,"border":{"width":0.1,"style":"dotted"}}});
        board["tables"] = json!({"t":{"layer":"silk","position":{"x":1,"y":1},
        "column_widths":[2],"row_heights":[1],"rows":[[{"text":"A"}]],"locked":true}});
        board["barcodes"] = json!({"q":{"layer":"silk","symbology":"qr","content":"A",
        "position":{"x":3,"y":1},"locked":true}});
        board["dimensions"] = json!({"d":{"layer":"silk","dimension_type":"linear",
        "references":[{"type":"point","point":{"x":1,"y":1}},
                      {"type":"point","point":{"x":2,"y":1}}],
        "units":"mm","precision":2,"locked":true}});
        board["bodies"] = json!({"s":{"shape":{"type":"sphere","center":[1,1,1],"radius":0.5},
        "locked":true}});
        board["nets"]["other"] = json!({"net_name":"other"});
        board["differential_pairs"] = json!({"pair":{"positive":"n","negative":"other"}});
    });
    for (family, label) in [
        ("barcodes", "The barcodes"),
        ("bodies", "The 3D bodies"),
        ("differential_pairs", "The differential pairs"),
        ("dimensions", "The dimensions"),
        ("frames", "The drawing frames"),
        ("tables", "The tables"),
    ] {
        assert_eq!(message(&notes, &format!("/boards/b/{family}")),
            format!("{label} could not all be written to the Circuit JSON file. Compare the file with the original board."));
    }
}

#[test]
fn known_extensions_and_picture_resources_get_no_second_note() {
    for other_resource in [false, true] {
        let (_, notes) = written(|document| {
            // The reader already accounts for these records. Their files get no second note.
            for (name, value) in [
                ("title_block", json!({"title":"A"})),
                ("pictures", json!({"pictures":[{"resource":"image"}]})),
                ("tables", json!({"tables":[{}]})),
                ("barcodes", json!({"barcodes":[{}]})),
                ("variants", json!({"variants":[{}]})),
            ] {
                document["extensions"][format!("board_neutral.{name}")] =
                    json!({"version":"1","required":false,"value":value});
            }
            let resource = json!({"media_type":"image/png","byte_length":0,
                "sha256":"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
                "data":{"storage":"embedded","base64":""}});
            document["resources"] = json!({"image":resource});
            if other_resource {
                document["resources"]["other"] = resource;
            }
        });
        if other_resource {
            assert_eq!(paths(&notes), ["/resources"]);
            assert_eq!(message(&notes, "/resources"),
                "The embedded files could not all be written to the Circuit JSON file. Compare the file with the original board.");
        } else {
            assert!(notes.is_empty(), "{notes:?}");
        }
    }
}

#[test]
fn an_empty_net_class_and_an_empty_group_still_get_collection_notes() {
    // Circuit JSON tests only whether the collection is empty; KiCad inspects its values.
    let (_, notes) = written(|document| {
        let board = &mut document["boards"]["b"];
        board["netclasses"] = json!({"empty":{}});
        board["groups"] = json!({"empty":{"members":[]}});
    });
    assert_eq!(paths(&notes), ["/boards/b/groups", "/boards/b/netclasses"]);
}

#[test]
fn variants_and_component_status_keep_their_notes() {
    let (_, notes) = written(|document| {
        let board = &mut document["boards"]["b"];
        board["variants"] = json!({"v":{"name":"Spare","overrides":{"c":{"fitted":false}}}});
        let part = &mut board["components"]["c"];
        part["locked"] = json!(true);
        part["exclude_from_bom"] = json!(true);
        part["exclude_from_position_files"] = json!(true);
        part["board_only"] = json!(true);
        part["allow_missing_courtyard"] = json!(true);
        part["allow_solder_mask_bridges"] = json!(true);
    });
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/components/c/allow_missing_courtyard",
            "/boards/b/components/c/allow_solder_mask_bridges",
            "/boards/b/components/c/board_only",
            "/boards/b/components/c/exclude_from_bom",
            "/boards/b/components/c/exclude_from_position_files",
            "/boards/b/components/c/locked",
            "/boards/b/variants/v",
        ]
    );
    assert_eq!(message(&notes, "/boards/b/components/c/locked"),
        "A part does not say whether it is locked in the Circuit JSON file. Lock it there if nobody should move it.");
    assert_eq!(message(&notes, "/boards/b/variants/v"),
        "An assembly variant could not be written and is missing from the Circuit JSON file. Add it there if you need it.");
}
