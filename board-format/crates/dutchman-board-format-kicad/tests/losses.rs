//! A note names exactly what is lost: a board with nothing to lose gets none, and each kind of
//! loss gets a note at its own field. The boards are made here.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, Note};
use dutchman_board_format_kicad::encode;
use serde_json::{json, Value};

/// A 20 by 10 mm board with a track, a via, and a part, all of which KiCad holds. The stack is
/// 0.01 + 0.035 + 1.51 + 0.035 + 0.01 = 1.6 mm.
fn plain() -> Value {
    let line = |a: [f64; 2], b: [f64; 2]| json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}});
    let ring = json!({"state":"shape","shape":{"type":"circle","diameter":0.8}});
    json!({"format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{"b":{
        "boundary":[{"outer":[line([0.0, 0.0], [20.0, 0.0]), line([20.0, 0.0], [20.0, 10.0]),
            line([20.0, 10.0], [0.0, 10.0]), line([0.0, 10.0], [0.0, 0.0])]}],
        "layers":{
            "top":{"kind":"copper","side":"top"},
            "bot":{"kind":"copper","side":"bottom"},
            "tm":{"kind":"solder_mask","side":"top"},
            "bm":{"kind":"solder_mask","side":"bottom"},
            "silk":{"kind":"silkscreen","side":"top"}
        },
        "stackup":{"nominal_thickness":1.6,"strata":[
            {"id":"s0","layer":"tm","thickness":0.01},
            {"id":"s1","layer":"top","thickness":0.035},
            {"id":"s2","thickness":1.51,"material":"FR4","dielectric_constant":4.5,
                "loss_tangent":0.02},
            {"id":"s3","layer":"bot","thickness":0.035},
            {"id":"s4","layer":"bm","thickness":0.01}
        ]},
        "nets":{"n":{"net_name":"GND"}},
        "footprints":{"f":{"name":"Mark","pads":{}}},
        "components":{"c":{"footprint":"f","designator":"H1","body_mode":"unknown",
            "placement":{"position":{"x":5,"y":5},"side":"top"}}},
        "routes":{"r":{"net":{"state":"net","id":"n"},"layer":"top",
            "width":{"type":"fixed","width":0.2},"path":[line([1.0, 1.0], [8.0, 1.0])]}},
        "vias":{"v":{"net":{"state":"net","id":"n"},"position":{"x":8,"y":1},
            "via_type":"through","span":{"start":"top","end":"bot"},
            "padstack":{"layers":{"top":ring,"bot":ring},"tenting":{"tm":true,"bm":true}},
            "drills":[{"id":"d","profile":{"type":"round","diameter":0.4},"plating":"plated",
                "span":{"type":"through"}}]}}
    }}})
}

fn written(value: Value) -> (String, Vec<Note>) {
    let document = serde_json::from_value(value).unwrap();
    let encoded = encode(&document, &Budget::default(), false).unwrap();
    (String::from_utf8(encoded.bytes).unwrap(), encoded.notes)
}

/// The board after `change`.
fn changed(change: impl Fn(&mut Value)) -> (String, Vec<Note>) {
    let mut value = plain();
    change(&mut value["boards"]["b"]);
    written(value)
}

fn paths(notes: &[Note]) -> Vec<&str> {
    let mut paths: Vec<&str> = notes
        .iter()
        .flat_map(|n| n.field_paths.iter().map(String::as_str))
        .collect();
    paths.sort_unstable();
    paths
}

/// The message of the one note at a path below the board.
fn message<'a>(notes: &'a [Note], path: &str) -> &'a str {
    let path = format!("/boards/b/{path}");
    let mut found = notes.iter().filter(|n| n.field_paths.contains(&path));
    let note = found.next().unwrap_or_else(|| panic!("{path}: {notes:?}"));
    assert!(found.next().is_none(), "{path}: {notes:?}");
    &note.message
}

#[test]
fn a_board_with_nothing_to_lose_has_no_note() {
    let (text, notes) = written(plain());
    assert!(notes.is_empty(), "{notes:?}");
    assert!(!text.contains("(title_block"));
    assert!(text.contains(
        "(layer \"dielectric 1\" (thickness 1.51) (material \"FR4\") (epsilon_r 4.5) \
         (loss_tangent 0.02))"
    ));
}

#[test]
fn a_shown_name_that_is_a_layer_of_kicad_adds_no_stack_line() {
    let (text, notes) = changed(|board| {
        board["layers"].as_object_mut().unwrap().remove("silk");
        board["footprints"] = json!({});
        board["components"] = json!({});
        board["layers"]["top"]["attributes"] = json!({"shown_name":"F.SilkS"});
    });
    assert!(text.contains("(0 \"F.Cu\" signal) "), "{text}");
    assert!(!text.contains("F.SilkS"), "{text}");
    assert!(
        paths(&notes).contains(&"/boards/b/layers/top/attributes"),
        "{notes:?}"
    );
}

#[test]
fn the_name_of_the_board_is_its_title() {
    let (text, notes) = changed(|board| board["name"] = "Demo \"A\"".into());
    assert!(notes.is_empty(), "{notes:?}");
    let title = text
        .find("(title_block (title \"Demo \\\"A\\\"\"))\n")
        .unwrap();
    assert!(title < text.find("(layers ").unwrap());
}

#[test]
fn the_material_of_a_mask_is_written_on_its_sheet() {
    let (text, notes) = changed(|board| {
        let mask = &mut board["stackup"]["strata"][0];
        mask["material"] = "Solder Resist".into();
        mask["dielectric_constant"] = 3.5.into();
        mask["loss_tangent"] = 0.025.into();
    });
    assert!(notes.is_empty(), "{notes:?}");
    assert!(text.contains(
        "(layer \"F.Mask\" (type \"Top Solder Mask\") (thickness 0.01) (material \"Solder Resist\") (epsilon_r 3.5) \
         (loss_tangent 0.025))"
    ));
}

#[test]
fn a_copper_finish_that_both_outer_layers_state_is_written() {
    let (text, notes) = changed(|board| {
        board["stackup"]["strata"][1]["finish"] = "ENIG".into();
        board["stackup"]["strata"][3]["finish"] = "ENIG".into();
    });
    assert!(notes.is_empty(), "{notes:?}");
    assert!(text.contains("\n(copper_finish \"ENIG\")\n))\n"));

    let (text, notes) = changed(|board| board["stackup"]["strata"][3]["finish"] = "ENIG".into());
    assert!(!text.contains("copper_finish"));
    assert_eq!(paths(&notes), ["/boards/b/stackup/strata/3/finish"]);
}

#[test]
fn the_project_and_the_extensions_are_named() {
    let mut value = plain();
    value["project"] = json!({"id":"p","name":"Demo","attributes":{"a/b":"1"}});
    value["extensions"] = json!({"acme.example":{"version":"1","required":false,"value":1}});
    let (_, notes) = written(value);
    assert_eq!(
        paths(&notes),
        [
            "/extensions/acme.example",
            "/project/attributes/a~1b",
            "/project/name"
        ]
    );
    assert!(notes.iter().any(|n| n.message.contains("acme.example")));
}

#[test]
fn the_frame_is_named_only_when_it_says_something() {
    let (_, notes) = changed(|board| {
        board["frame"] = json!({"origin":{"x":0,"y":0},
            "source_transform":{"matrix":[1,0,0,0, 0,1,0,0, 0,0,1,0]}});
    });
    assert!(notes.is_empty(), "{notes:?}");
    let (_, notes) = changed(|board| {
        board["frame"] = json!({"origin":{"x":3,"y":0},
            "source_transform":{"matrix":[1,0,0,3, 0,1,0,0, 0,0,1,0]}});
    });
    assert_eq!(
        paths(&notes),
        ["/boards/b/frame/origin", "/boards/b/frame/source_transform"]
    );
}

#[test]
fn each_design_rule_is_named() {
    let (_, notes) = changed(|board| {
        board["rules"]["clear"] =
            json!({"scope":[{"type":"all"}],"constraint":{"type":"clearance","min":0.2}});
    });
    assert_eq!(paths(&notes), ["/boards/b/rules/clear"]);
}

#[test]
fn a_layer_name_that_kicad_replaces_is_named() {
    let (_, notes) = changed(|board| board["layers"]["silk"]["name"] = "F.Silkscreen".into());
    assert!(notes.is_empty(), "{notes:?}");
    let (_, notes) = changed(|board| {
        board["layers"]["top"]["name"] = "Top Layer".into();
        board["layers"]["silk"]["name"] = "Top Overlay".into();
    });
    assert_eq!(
        paths(&notes),
        ["/boards/b/layers/silk/name", "/boards/b/layers/top/name"]
    );
    assert!(message(&notes, "layers/top/name").ends_with("F.Cu is \"Top Layer\""));
    assert!(message(&notes, "layers/silk/name").ends_with("F.SilkS is \"Top Overlay\""));
}

#[test]
fn a_layer_that_the_table_does_not_get_is_named() {
    let (_, notes) = changed(|board| {
        board["layers"]["spare"] = json!({"kind":"mechanical","side":"none","name":"Spare"});
        board["layers"]["silk2"] = json!({"kind":"silkscreen","side":"top"});
    });
    // The mechanical layer holds nothing, so the table loses nothing without it.
    assert_eq!(paths(&notes), ["/boards/b/layers/silk2"]);
    assert!(message(&notes, "layers/silk2").starts_with("KiCad has one layer of this kind"));
}

#[test]
fn what_else_a_layer_says_is_named() {
    let (_, notes) = changed(|board| {
        board["layers"]["top"]["copper_type"] = "plane".into();
        board["layers"]["top"]["polarity"] = "negative".into();
        board["layers"]["bot"]["copper_type"] = "signal".into();
        board["layers"]["bot"]["locked"] = true.into();
        board["layers"]["tm"]["paired_layer"] = "bm".into();
        board["layers"]["bm"]["paired_layer"] = "tm".into();
    });
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/layers/bot/locked",
            "/boards/b/layers/top/copper_type",
            "/boards/b/layers/top/polarity"
        ]
    );
}

#[test]
fn a_net_is_named_when_its_name_or_data_is_lost() {
    let (_, notes) = changed(|board| {
        board["nets"]["n"]["aliases"] = json!(["0V"]);
        board["nets"]["quiet"] = json!({"net_name":"SPARE"});
        board["nets"]["twin"] = json!({"net_name":"GND"});
    });
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/nets/n/aliases",
            "/boards/b/nets/quiet/net_name",
            "/boards/b/nets/twin/net_name"
        ]
    );
    assert!(message(&notes, "nets/quiet/net_name")
        .starts_with("Nothing in the new file is on this net"));
    // Nothing is on the second net of the name, so it takes no new one.
    assert!(message(&notes, "nets/twin/net_name").starts_with("Nothing in the new file is on"));
}

#[test]
fn footprints_pads_and_parts_are_named_field_by_field() {
    let (text, notes) = changed(|board| {
        board["footprints"]["unused"] = json!({"pads":{}});
        board["footprints"]["f"]["anchors"] = json!([{"name":"a","position":{"x":0,"y":0}}]);
        board["footprints"]["f"]["pads"]["p"] = json!({"number":"1","function":"A",
            "position":{"x":0,"y":0},"padstack":{"clearance":0.15,
                "thermal":{"top":{"mode":"relief"}},
                "layers":{"top":{"state":"shape",
                    "shape":{"type":"rectangle","width":1,"height":1}}}}});
        let part = &mut board["components"]["c"];
        part["name"] = "hole".into();
        part["schematic"] = json!({"id":"s1"});
        part["placement"]["z"] = 0.5.into();
        part["placement"]["mirror"] = true.into();
    });
    let paths = paths(&notes);
    for path in [
        "components/c/name",
        "components/c/schematic",
        "components/c/placement/z",
        "components/c/placement/mirror",
        "footprints/f/anchors",
        "footprints/f/pads/p/function",
        "footprints/unused",
    ] {
        let path = format!("/boards/b/{path}");
        assert!(paths.contains(&path.as_str()), "{path}: {notes:?}");
    }
    // The pad's clearance and connection are written, so no note says they are lost.
    for kept in ["clearance", "thermal"] {
        let path = format!("/boards/b/footprints/f/pads/p/padstack/{kept}");
        assert!(!paths.contains(&path.as_str()), "{path}: {notes:?}");
    }
    assert!(
        text.contains(" (clearance 0.15) (zone_connect 1)"),
        "{text}"
    );
    // No note stands for a collection as a whole.
    for path in ["/boards/b/components", "/boards/b/footprints"] {
        assert!(!paths.contains(&path), "{path}");
    }
}

#[test]
fn a_via_is_named_field_by_field() {
    let (_, notes) = changed(|board| {
        let via = &mut board["vias"]["v"];
        via["fill"] = "plugged".into();
        via["padstack"]["clearance"] = 0.2.into();
        via["drills"][0]["plating_thickness"] = 0.02.into();
    });
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/vias/v/drills/0/plating_thickness",
            "/boards/b/vias/v/fill",
            "/boards/b/vias/v/padstack/clearance"
        ]
    );
}

/// The one word `fill` is a KiCad setting when it names a property of the whole via. Plugged is a
/// setting for each side, so without a side it has a note.
#[test]
fn the_fill_of_a_via_is_written_where_kicad_has_a_word_for_it() {
    for (fill, token) in [("filled", "(filling yes)"), ("capped", "(capping yes)")] {
        let (text, notes) = changed(|board| board["vias"]["v"]["fill"] = fill.into());
        assert!(text.contains(token), "{text}");
        assert_eq!(paths(&notes), [""; 0], "{fill}");
    }
    let (text, notes) = changed(|board| {
        board["vias"]["v"]["fill"] = "plugged".into();
        board["vias"]["v"]["protection"] = json!({"plugged": {"top": true}});
    });
    assert!(
        text.contains("(plugging (front yes) (back none))"),
        "{text}"
    );
    assert_eq!(paths(&notes), [""; 0]);
    let (text, notes) = changed(|board| board["vias"]["v"]["fill"] = "plugged".into());
    assert!(!text.contains("(plugging"), "{text}");
    assert!(message(&notes, "vias/v/fill").contains("from which side"));
}

#[test]
fn what_a_sheet_of_the_stack_says_beyond_the_file_is_named() {
    let (_, notes) = changed(|board| {
        let strata = &mut board["stackup"]["strata"];
        strata[1]["dielectric_constant"] = 3.5.into();
        strata[1]["material"] = "Copper".into();
        strata[1]["copper_weight_oz"] = 1.into();
        strata[2]["name"] = "Core".into();
        strata[3]["z_top"] = (-2.0).into();
        strata[3]["z_bottom"] = (-2.035).into();
    });
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/stackup/strata/1/copper_weight_oz",
            "/boards/b/stackup/strata/1/dielectric_constant",
            "/boards/b/stackup/strata/2/name",
            "/boards/b/stackup/strata/3/z_bottom",
            "/boards/b/stackup/strata/3/z_top"
        ]
    );
}

/// Three touching sheets in place of the one dielectric, with the numbers of
/// `data/k10-sublayers.kicad_pcb`. The stack is 0.01 + 0.035 + 0.41 + 0.035 + 0.01 = 0.5 mm.
fn three_touching(board: &mut Value) {
    board["stackup"]["nominal_thickness"] = 0.5.into();
    let strata = board["stackup"]["strata"].as_array_mut().unwrap();
    strata.splice(
        2..3,
        [
            json!({"id":"d1","thickness":0.11,"material":"MatA","dielectric_constant":4.1,
                "loss_tangent":0.011}),
            json!({"id":"d2","thickness":0.13,"material":"MatB","dielectric_constant":3.3,
                "loss_tangent":0.013}),
            json!({"id":"d3","thickness":0.17,"material":"MatC","dielectric_constant":3.7,
                "loss_tangent":0.017}),
        ],
    );
}

/// The first dielectric of a board file, from its name to the next copper layer, on one line.
fn first_dielectric(text: &str) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let line = line.replace(" )", ")").replace(" (type \"prepreg\")", "");
    let start = line.find("(layer \"dielectric 1\"").unwrap();
    let rest = &line[start..];
    let end = rest[1..].find("(layer ").unwrap();
    rest[..=end].trim_end().to_string()
}

#[test]
fn touching_dielectrics_are_written_as_kicad_saves_sublayers() {
    let (text, notes) = changed(three_touching);
    let saved = include_str!("data/k10-sublayers.kicad_pcb");
    assert_eq!(first_dielectric(&text), first_dielectric(saved));
    assert!(!text.contains("dielectric 2"));
    assert!(notes.is_empty(), "{notes:?}");
}

#[test]
fn a_further_sublayer_without_a_material_holds_no_constants() {
    let (text, notes) = changed(|board| {
        three_touching(board);
        for i in [2, 3] {
            board["stackup"]["strata"][i]
                .as_object_mut()
                .unwrap()
                .remove("material");
        }
    });
    // The first sheet of the layer keeps its constants without a material.
    assert!(
        first_dielectric(&text).starts_with(
            "(layer \"dielectric 1\" (thickness 0.11) (epsilon_r 4.1) (loss_tangent 0.011) \
             addsublayer (thickness 0.13) addsublayer (thickness 0.17) (material \"MatC\")"
        ),
        "{text}"
    );
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/stackup/strata/3/dielectric_constant",
            "/boards/b/stackup/strata/3/loss_tangent"
        ]
    );
}

#[test]
fn a_stack_without_sheets_is_one_note() {
    let (text, notes) = changed(|board| {
        board["stackup"]["strata"][2]
            .as_object_mut()
            .unwrap()
            .remove("thickness");
    });
    assert!(!text.contains("(stackup"));
    assert_eq!(paths(&notes), ["/boards/b/stackup"]);
    assert!(message(&notes, "stackup").ends_with("a sheet has no known thickness"));
}

#[test]
fn a_sheet_with_only_a_name_and_a_setting_is_noted() {
    // Numbers: three sheets with no thickness; the middle one has a name and one setting.
    let (text, notes) = changed(|board| {
        board["stackup"] = json!({"strata":[
            {"id":"s1","layer":"top"},
            {"id":"s2","name":"Core","attributes":{"supplier":"any"}},
            {"id":"s3","layer":"bot"}
        ]});
    });
    assert!(!text.contains("(stackup"));
    assert!(message(&notes, "stackup").contains("with their names and other settings,"));
}

#[test]
fn a_stated_order_of_a_paste_margin_and_its_ratio_is_noted() {
    let path = "/boards/b/footprints/f/pads/p/padstack/margins/paste/order";
    for (ratio, noted) in [(-0.1, true), (0.0, false)] {
        let (_, notes) = changed(|board| {
            board["layers"]["paste"] = json!({"kind":"paste","side":"top"});
            board["footprints"]["f"]["pads"]["p"] = json!({"number":"1",
                "position":{"x":0,"y":0},"padstack":{
                    "margins":{"paste":{"absolute":-0.05,"ratio":ratio,
                        "order":"ratio_then_absolute"}},
                    "layers":{"top":{"state":"shape",
                        "shape":{"type":"rectangle","width":1,"height":1}}}}});
        });
        assert_eq!(paths(&notes).contains(&path), noted, "{notes:?}");
    }
}

#[test]
fn a_lock_that_is_not_written_is_not_called_impossible() {
    let (_, notes) = changed(|board| board["layers"]["bot"]["locked"] = true.into());
    assert_eq!(
        message(&notes, "layers/bot/locked"),
        "The new file does not keep that this layer is locked"
    );
    // The lock of a part is written, so it has no note.
    let (text, notes) = changed(|board| board["components"]["c"]["locked"] = true.into());
    assert!(notes.is_empty(), "{notes:?}");
    assert_eq!(text.matches("(locked yes)").count(), 1);
    assert!(text.contains("\n (locked yes))\n"), "{text}");
}

#[test]
fn a_nul_in_a_name_does_not_cut_it_off() {
    let (text, notes) = changed(|board| board["nets"]["n"]["net_name"] = json!("G\u{0}D"));
    assert!(!text.contains('\0'), "{text}");
    assert!(text.contains("(net \"G\u{fffd}D\")"), "{text}");
    let note = notes.iter().find(|n| n.message.contains("NUL character"));
    // It is on a track and on a via, and one net has the name.
    let note = note.unwrap();
    assert_eq!(note.count, 1);
    assert_eq!(note.field_paths, ["/boards/b/nets/n/net_name"]);
}

#[test]
fn nets_that_only_a_nul_tells_apart_stay_apart() {
    let (text, notes) = changed(|board| {
        board["nets"]["n"]["net_name"] = json!("G\u{0}D");
        board["nets"]["m"] = json!({"net_name":"G\u{fffd}D"});
        board["vias"]["v"]["net"] = json!({"state":"net","id":"m"});
    });
    // The second of the two in the order of their IDs, "n" after "m", takes the new name.
    assert!(text.contains("(net \"G\u{fffd}D_2\")"), "{text}");
    assert!(text.contains("(net \"G\u{fffd}D\")"), "{text}");
    assert!(
        paths(&notes).contains(&"/boards/b/nets/n/net_name"),
        "{notes:?}"
    );
}

#[test]
fn a_shown_name_that_loses_its_outer_spaces_is_named() {
    let (_, notes) = changed(|board| board["layers"]["silk"]["name"] = json!(" Words "));
    assert!(
        paths(&notes).contains(&"/boards/b/layers/silk/name"),
        "{notes:?}"
    );
}

#[test]
fn what_the_file_has_no_place_for_is_named_once_and_nothing_else_is() {
    let mut value = plain();
    value["source_fidelity"] =
        json!([{"id":"s","source_format":"other","edit_validity":"unknown"}]);
    let member = json!([{"kind":"component","id":"c"}]);
    let board = &mut value["boards"]["b"];
    let frame = json!({"layer":"silk","min":{"x":1,"y":1},"max":{"x":2,"y":2}});
    board["frames"] = json!({"f1":frame,"f2":frame});
    board["netclasses"] = json!({"wide":{"clearance":0.3}});
    board["groups"] = json!({
        "class":{"name":"Power","attributes":{"kind":"component_class"},"members":member},
        "plain":{"members":member}
    });
    // A net is no part that could hold the track.
    board["routes"]["r"]["owner"] = json!({"kind":"net","id":"n"});
    let (_, notes) = written(value);
    let paths = paths(&notes);
    for expected in [
        "/source_fidelity",
        "/boards/b/frames",
        "/boards/b/frames/f1",
        "/boards/b/frames/f2",
        "/boards/b/netclasses",
        "/boards/b/routes/r/owner",
    ] {
        let count = paths.iter().filter(|path| **path == expected).count();
        assert_eq!(count, 1, "{expected}: {paths:?}");
    }
    assert!(!paths.contains(&"/boards/b/groups"), "{paths:?}");
    assert!(!paths.contains(&"/boards/b/routes/r/path"), "{paths:?}");
}

#[test]
fn a_net_class_that_says_nothing_has_no_note() {
    let (_, notes) = changed(|board| board["netclasses"] = json!({"empty":{}}));
    assert!(!paths(&notes).contains(&"/boards/b/netclasses"));
}

#[test]
fn unwritten_collections_keep_their_collection_and_object_notes() {
    let (_, notes) = changed(|board| {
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
    for (family, object, label) in [
        ("barcodes", "q", "A barcode"),
        ("bodies", "s", "A 3D body"),
        ("dimensions", "d", "A dimension"),
        ("frames", "f", "A drawing frame"),
        ("tables", "t", "A table"),
    ] {
        assert!(paths(&notes).contains(&format!("/boards/b/{family}").as_str()));
        assert_eq!(message(&notes, &format!("{family}/{object}")),
            format!("{label} could not be written and is missing from the KiCad board. Add it there if you need it."));
    }
    assert_eq!(message(&notes, "differential_pairs"),
        "The differential pairs could not all be written to the KiCad board. Compare the file with the original board.");
}

#[test]
fn a_locked_route_keeps_its_lock_and_the_note_for_an_extra_record() {
    let mut value = plain();
    value["boards"]["b"]["routes"]["r"]["locked"] = json!(true);
    value["extensions"] = json!({"extra.record":{
        "version":"1","required":false,"value":{"record":"unknown"}}});
    let (text, notes) = written(value);
    assert!(
        text.contains("(segment (start 1 -1) (end 8 -1) (width 0.2)"),
        "{text}"
    );
    assert!(text.contains("(locked yes)"), "{text}");
    assert_eq!(paths(&notes), ["/extensions/extra.record"]);
    assert_eq!(
        notes[0].message,
        "KiCad has no place for the extension \"extra.record\""
    );
}

#[test]
fn route_metadata_changes_only_the_notes() {
    let (before, _) = written(plain());
    let (after, notes) = changed(|board| {
        let route = &mut board["routes"]["r"];
        route["attributes"] = json!({"extra":"record"});
        route["source_ref"] = json!("record");
        route["cap"] = json!("square");
        route["join"] = json!("bevel");
    });
    assert_eq!(before, after);
    assert_eq!(
        paths(&notes),
        [
            "/boards/b/routes/r/attributes",
            "/boards/b/routes/r/cap",
            "/boards/b/routes/r/join",
            "/boards/b/routes/r/source_ref"
        ]
    );
    assert_eq!(
        message(&notes, "routes/r/attributes"),
        "A track loses its extra data fields in the KiCad board. The copper is not affected."
    );
    assert_eq!(message(&notes, "routes/r/cap"),
        "A track loses the shape of its ends in the KiCad board. They can look different, such as round in place of square.");
}

/// KiCad reads `library:name`, so a name with a colon is written whole and noted once, for every
/// part that uses the footprint.
#[test]
fn a_footprint_name_with_a_colon_has_one_note() {
    let (text, notes) = changed(|board| {
        board["footprints"]["f"]["name"] = "power:SOT/23".into();
        let mut second = board["components"]["c"].clone();
        second["designator"] = "H2".into();
        board["components"]["d"] = second;
    });
    assert_eq!(text.matches("(footprint \"power:SOT/23\"").count(), 2);
    let own: Vec<&Note> = notes
        .iter()
        .filter(|n| n.field_paths == ["/boards/b/footprints/f/name"])
        .collect();
    let [note] = own[..] else {
        panic!("{notes:?}");
    };
    assert_eq!(note.code, "target.intent_flattened");
    assert!(note.message.contains("name of a library"), "{note:?}");
    let (_, notes) = changed(|_| {});
    assert!(notes.is_empty(), "{notes:?}");
    // With a library of its own, the name stays whole.
    let (text, notes) = changed(|board| {
        board["footprints"]["f"]["name"] = "SOT:23".into();
        board["footprints"]["f"]["attributes"] = json!({"library":"power"});
    });
    assert!(text.contains("(footprint \"power:SOT:23\""), "{text}");
    assert!(notes.is_empty(), "{notes:?}");
}
