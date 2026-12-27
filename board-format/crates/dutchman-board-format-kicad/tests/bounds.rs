//! Small documents that ask for far too much, or for a number that does not exist. Where two
//! limits are set, the refusal tells which one was reached first. No test measures time.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use dutchman_board_core::{Budget, RefusalKind};
use dutchman_board_format_kicad::{encode, encode_project};
use dutchman_board_model::Document;
use serde_json::{json, Value};

fn line(a: [f64; 2], b: [f64; 2]) -> Value {
    json!({"curve":{"type":"line","start":{"x":a[0],"y":a[1]},"end":{"x":b[0],"y":b[1]}}})
}

/// A closed contour through these corners.
fn contour(corners: &[[f64; 2]]) -> Value {
    let next = corners.iter().cycle().skip(1);
    corners
        .iter()
        .zip(next)
        .map(|(a, b)| line(*a, *b))
        .collect()
}

fn board() -> Value {
    json!({
        "layers":{"top":{"kind":"copper","side":"top"},"bot":{"kind":"copper","side":"bottom"},
            "silk":{"kind":"silkscreen","side":"top"}},
        "stackup":{"nominal_thickness":1.6,"strata":[{"id":"s1","layer":"top"},{"id":"s2","layer":"bot"}]}
    })
}

fn named(id: &str, board: Value) -> Document {
    serde_json::from_value(json!({
        "format":"name.pcb","format_version":"1.0","project":{"id":"p"},"boards":{id:board}
    }))
    .unwrap()
}

/// One part at the origin that uses this footprint.
fn part(footprint: Value, rotation: f64) -> Document {
    let mut value = board();
    value["footprints"] = json!({"f": footprint});
    value["components"] = json!({"c":{"footprint":"f","designator":"U1","body_mode":"unknown",
        "placement":{"position":{"x":0,"y":0},"rotation":rotation,"side":"top"}}});
    named("b", value)
}

fn limits(max_work_units: u64, max_output_bytes: u64) -> Budget {
    Budget {
        max_work_units,
        max_output_bytes,
        ..Budget::default()
    }
}

/// The file, after a check that every number in it is one.
fn write(doc: &Document) -> String {
    let encoded = encode(doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(encoded.bytes).unwrap();
    assert!(!text.contains("inf") && !text.contains("NaN"), "{text}");
    text
}

fn shape(shape: Value) -> Value {
    json!({"state":"shape","shape":shape})
}

fn surface(copper: Value, rotation: f64) -> Value {
    json!({"pads":{"p":{"number":"1","position":{"x":0,"y":0},"rotation":rotation,
        "padstack":{"layers":{"top":copper}}}}})
}

#[test]
fn pad_angles_are_summed_within_one_turn() {
    let rectangle = shape(json!({"type":"rectangle","width":2,"height":1}));
    let huge = 2.0 * (1e308 % 360.0) % 360.0;
    for (part_turn, pad_turn, expected) in [
        (270.0, 180.0, 90.0),
        (-45.0, -45.0, -90.0),
        (30.0, 40.0, 70.0),
        (1e308, 1e308, huge),
    ] {
        let text = write(&part(surface(rectangle.clone(), pad_turn), part_turn));
        let pad = format!("(pad \"1\" smd rect (size 2 1) (layers \"F.Cu\") (at 0 0 {expected})");
        assert!(text.contains(&pad), "{pad} is not in\n{text}");
    }
}

#[test]
fn a_slot_turned_far_from_its_copper_is_still_written() {
    let mut copper = shape(json!({"type":"rectangle","width":3,"height":2}));
    copper["rotation"] = json!(-1e308);
    let pad = json!({"number":"1","position":{"x":0,"y":0},"rotation":1e308,
        "padstack":{"layers":{"top":copper,"bot":copper}},
        "drills":[{"id":"d","plating":"plated","span":{"type":"through"},
            "profile":{"type":"slot","width":0.5,"length":1,"rotation":1e308}}]});
    let text = write(&part(json!({"pads":{"p":pad}}), 1e308));
    assert!(text.contains("(pad \"1\" thru_hole "), "{text}");
    assert!(text.contains("(drill oval 1 0.5)"), "{text}");
}

#[test]
fn a_footprint_text_turned_very_far_has_an_angle() {
    let text = |rotation: f64| {
        json!({"pads":{},"texts":{"t":{"text":"A","size":1,"pen_width":0.1,"layer":"silk",
            "anchor":"center","position":{"x":0,"y":0},"rotation":rotation}}})
    };
    // KiCad keeps a footprint text upright unless it is unlocked, so an angle between 90 and 270
    // comes with that word.
    let huge = 2.0 * (1e308 % 360.0) % 360.0;
    assert!(huge > 90.0 && huge <= 270.0);
    for (part_turn, own, expected) in [
        (30.0, 40.0, "70)".to_string()),
        (1e308, 1e308, format!("{huge}) (unlocked yes)")),
    ] {
        let written = write(&part(text(own), part_turn));
        let wanted = format!("(fp_text user \"A\" (at 0 0 {expected} (layer");
        assert!(written.contains(&wanted), "{wanted} is not in\n{written}");
    }
}

#[test]
fn the_mean_width_of_a_trapezoid_is_a_number() {
    let trapezoid = |width: f64| {
        let copper = json!({"type":"trapezoid","width":width,"top_width":width,"height":1});
        write(&part(surface(shape(copper), 0.0), 0.0))
    };
    assert!(trapezoid(3.0).contains("smd trapezoid (size 3 1)"));
    // The sum of both widths is past the largest number.
    assert!(trapezoid(1.2e308).contains(&format!("smd trapezoid (size {} 1)", 1.2e308)));
}

#[test]
fn the_paths_of_lost_objects_count_while_they_are_collected() {
    // 100 tracks of varying width are left out; each path repeats the long ID of the board.
    let mut value = board();
    for i in 0..100 {
        value["routes"][format!("r{i:03}")] = json!({"net":{"state":"unconnected"},"layer":"top",
            "width":{"type":"profile","stations":[{"position":0,"width":0.2}]},
            "path":[line([1.0, 1.0], [2.0, 2.0])]});
    }
    // Each of 40 pads looks at 102 layers, which is more work than the budget has.
    for i in 0..100 {
        value["layers"][format!("paste{i:03}")] = json!({"kind":"paste","side":"top"});
    }
    let circle = shape(json!({"type":"circle","diameter":1}));
    for i in 0..40 {
        value["footprints"]["f"]["pads"][format!("p{i}")] = json!({"number":"1",
            "position":{"x":i,"y":0},"padstack":{"layers":{"top":circle}}});
    }
    value["components"] = json!({"c":{"footprint":"f","designator":"U1","body_mode":"unknown",
        "placement":{"position":{"x":0,"y":0},"side":"top"}}});
    let doc = named(&"b".repeat(2000), value);
    let refusal = encode(&doc, &limits(1500, 100_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
    assert_eq!(refusal.kind, RefusalKind::Budget);
    let refusal = encode(&doc, &limits(1500, 100_000_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
}

#[test]
fn the_notes_of_a_project_file_have_a_limit() {
    // Only the first of these net classes keeps the name they share; the others get new ones.
    let mut value = board();
    for i in 0..200 {
        value["netclasses"][format!("c{i:03}")] = json!({"name":"same","clearance":0.2});
    }
    let doc = named(&"b".repeat(2000), value);
    let written = encode_project(&doc, "a.kicad_pro", &Budget::default(), false).unwrap();
    assert!(written.bytes.len() < 20_000, "{}", written.bytes.len());
    let lost: u64 = written.notes.iter().map(|note| note.count).sum();
    assert!(lost >= 199, "{lost}");
    let refusal = encode_project(&doc, "a.kicad_pro", &limits(1500, 100_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}

#[test]
fn a_shared_pad_costs_the_holes_that_are_compared() {
    // The two layers are equal, so every corner of the hole is compared for every part. A custom
    // shape with a hole is outside the envelope, so the pads add no output.
    let ring: Vec<[f64; 2]> = (0..300)
        .map(|i| {
            let angle = -f64::from(i) * std::f64::consts::TAU / 300.0;
            [angle.cos(), angle.sin()]
        })
        .collect();
    let copper = shape(
        json!({"type":"custom","operations":[{"op":"union","region":{
        "outer":contour(&[[-2.0, -2.0], [2.0, -2.0], [2.0, 2.0], [-2.0, 2.0]]),
        "holes":[contour(&ring)]}}]}),
    );
    let mut value = board();
    value["footprints"] = json!({"f":{"pads":{"p":{"number":"1","position":{"x":0,"y":0},
        "padstack":{"layers":{"top":copper,"bot":copper}},
        "drills":[{"id":"d","profile":{"type":"round","diameter":0.3},"plating":"plated",
            "span":{"type":"through"}}]}}}});
    for i in 0..600 {
        value["components"][format!("c{i:03}")] = json!({
            "footprint":"f","designator":format!("U{i}"),"body_mode":"unknown",
            "placement":{"position":{"x":10,"y":10},"side":"top"}
        });
    }
    let doc = named("b", value);
    encode(&doc, &Budget::default(), false).unwrap();
    let refusal = encode(&doc, &limits(250_000, u64::MAX), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
}

fn part_at(footprint: &str, x: usize) -> Value {
    json!({"footprint":footprint,"designator":format!("U{x}"),"body_mode":"unknown",
        "placement":{"position":{"x":x,"y":0},"side":"top"}})
}

#[test]
fn the_copper_of_all_parts_counts_together() {
    // One short track for each of 60 parts, each with the long name of its net.
    let mut value = board();
    value["nets"] = json!({"n":{"net_name":"N".repeat(2000)}});
    value["footprints"] = json!({"f":{"pads":{}}});
    for i in 0..60 {
        let id = format!("c{i:02}");
        value["components"][&id] = part_at("f", i);
        value["routes"][format!("r{i:02}")] = json!({"net":{"state":"net","id":"n"},"layer":"top",
            "width":{"type":"fixed","width":0.2},"owner":{"kind":"component","id":id},
            "path":[line([1.0, 1.0], [2.0, 2.0])]});
    }
    let doc = named("b", value);
    let text = write(&doc);
    assert_eq!(text.matches("(fp_line ").count(), 60);
    let refusal = encode(&doc, &limits(1_000_000, 100_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}

#[test]
fn many_short_segments_of_an_outline_are_joined() {
    // A rectangle whose lower right corner is 500 steps of 2.5 nm.
    let mut corners = vec![[0.0, 0.0], [10.0, 0.0]];
    corners.extend((1..=500).map(|i| [10.0 + f64::from(i) * 2.5e-6, 0.0]));
    corners.extend([[10.00125, 5.0], [0.0, 5.0]]);
    let mut value = board();
    value["boundary"] = json!([{"outer":contour(&corners)}]);
    let text = write(&named("b", value));
    let edges: Vec<&str> = (text.lines())
        .filter(|line| line.contains("(layer \"Edge.Cuts\")"))
        .collect();
    assert_eq!(edges.len(), 4, "{edges:?}");
}

#[test]
fn many_groups_of_one_track_write_it_once() {
    let mut value = board();
    let path: Vec<Value> = (0..50)
        .map(|i| line([f64::from(i), 1.0], [f64::from(i + 1), 1.0]))
        .collect();
    value["routes"] = json!({"r":{"net":{"state":"unconnected"},"layer":"top",
        "width":{"type":"fixed","width":0.2},"path":path}});
    for i in 0..50 {
        value["groups"][format!("g{i:02}")] = json!({"members":[{"kind":"route","id":"r"}]});
    }
    let encoded = encode(&named("b", value), &Budget::default(), false).unwrap();
    let text = String::from_utf8(encoded.bytes).unwrap();
    let groups: Vec<&str> = (text.lines())
        .filter(|line| line.starts_with("(group "))
        .collect();
    assert_eq!(groups.len(), 50);
    // The first group has its own ID and those of the 50 pieces, and the others only their own.
    assert_eq!(groups[0].matches("00000000-0000-4000-8000-").count(), 51);
    for group in &groups[1..] {
        assert_eq!(group.matches("00000000-0000-4000-8000-").count(), 1);
    }
    let lost = (encoded.notes.iter())
        .flat_map(|note| &note.field_paths)
        .filter(|path| path.starts_with("/boards/b/groups/") && path.ends_with("/members"));
    assert_eq!(lost.count(), 49);
}

#[test]
fn a_courtyard_of_very_many_pieces_stays_as_it_is() {
    let courtyard = |pieces: i32| {
        let path: Vec<Value> = (0..pieces)
            .map(|i| line([f64::from(i), 0.0], [f64::from(i + 1), 0.0]))
            .collect();
        let mut value = board();
        value["layers"]["yard"] = json!({"kind":"courtyard","side":"top"});
        value["footprints"] = json!({"f":{"pads":{},"graphics":{"g":{"layer":"yard",
            "stroke":{"width":0.05},"geometry":{"type":"path","path":path}}}}});
        value["components"] = json!({"c":part_at("f", 0)});
        let text = write(&named("b", value));
        let on = |layer: &str| {
            let layer = format!("(layer \"{layer}\")");
            (text.lines())
                .filter(|line| line.contains("(fp_line ") && line.contains(&layer))
                .count()
        };
        (on("F.CrtYd"), on("F.Fab"))
    };
    // Lines that close nothing move away from the courtyard, unless there are more than we look
    // through.
    assert_eq!(courtyard(10), (0, 10));
    assert_eq!(courtyard(2_100), (2_100, 0));
}

#[test]
fn the_name_of_a_net_counts_for_every_rule() {
    // The project file holds none of these rules. The custom rules file repeats the name in each.
    let rules = |count: usize| {
        let mut value = board();
        value["nets"] = json!({"n":{"net_name":"N".repeat(2000)}});
        for i in 0..count {
            value["rules"][format!("r{i:03}")] = json!({"priority":1,
                "scope":[{"type":"net","id":"n"}],"constraint":{"type":"clearance","min":0.3}});
        }
        encode_project(
            &named("b", value),
            "a.kicad_pro",
            &limits(1_000_000, 300_000),
            false,
        )
    };
    rules(10).unwrap();
    assert_eq!(rules(200).unwrap_err().code, "budget.max_output_bytes");
}

#[test]
fn the_name_of_a_class_counts_for_every_net() {
    let mut value = board();
    value["netclasses"] = json!({"c":{"name":"C".repeat(2000)}});
    for i in 0..100 {
        value["nets"][format!("n{i:02}")] = json!({"net_name":format!("N{i}"),"classes":["c"]});
    }
    let doc = named("b", value);
    encode_project(&doc, "a.kicad_pro", &Budget::default(), false).unwrap();
    let budget = limits(1_000_000, 100_000);
    let refusal = encode_project(&doc, "a.kicad_pro", &budget, false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}

#[test]
fn many_pairs_of_the_same_long_names_are_work() {
    let pairs = |count: usize| {
        let stem = "N".repeat(64_000);
        let mut value = board();
        value["nets"] = json!({"p":{"net_name":format!("{stem}_P")},
            "n":{"net_name":format!("{stem}_N")}});
        for i in 0..count {
            value["differential_pairs"][format!("d{i:03}")] =
                json!({"positive":"p","negative":"n"});
        }
        let budget = limits(500_000, 100_000_000);
        encode_project(&named("b", value), "a.kicad_pro", &budget, false)
    };
    pairs(10).unwrap();
    assert_eq!(pairs(300).unwrap_err().code, "budget.max_work_units");
}

fn extension(key: &str, value: Value) -> Document {
    let mut doc = named("b", board());
    doc.extensions.insert(
        key.into(),
        serde_json::from_value(json!({
            "version":"1", "required":false, "value":value
        }))
        .unwrap(),
    );
    doc
}

#[test]
fn preserved_records_spend_work_before_building_strings() {
    let doc = extension(
        "board_neutral.tables",
        json!({"tables":vec![Value::Null; 1000]}),
    );
    encode(&doc, &Budget::default(), false).unwrap();
    let refusal = encode(&doc, &limits(500, u64::MAX), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
}

#[test]
fn preserved_words_have_a_combined_output_limit() {
    let doc = extension(
        "board_neutral.barcodes",
        json!({"barcodes":vec!["X".repeat(1000); 100]}),
    );
    encode(&doc, &Budget::default(), false).unwrap();
    let refusal = encode(&doc, &limits(u64::MAX, 50_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}

#[test]
fn preserved_records_bound_nesting_before_descending() {
    let mut nested = json!(0);
    for _ in 0..12 {
        nested = json!([nested]);
    }
    let doc = extension("board_neutral.tables", json!({"tables":[nested]}));
    encode(&doc, &Budget::default(), false).unwrap();
    let budget = Budget {
        max_depth: 8,
        ..Budget::default()
    };
    let refusal = encode(&doc, &budget, false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_depth");
}

/// A shared embedded picture, repeated on the board. These bytes have a PNG signature; the
/// writer copies them without decoding pixels. No image file is added to the fixtures.
fn pictures(count: usize) -> Document {
    let picture = json!({"resource":"r","part":null,"layer":"silk","position":[0,0],
        "scale":1,"locked":false});
    let mut doc = extension(
        "board_neutral.pictures",
        json!({"pictures":vec![picture; count]}),
    );
    let data = format!("iVBORw0KGgoA{}==", "A".repeat(1354));
    doc.resources.insert(
        "r".into(),
        serde_json::from_value(json!({
            "media_type":"image/png","byte_length":1024,
            "sha256":"c889ec5faf131e7a2a89786eceb5602754786deae80402ee631988d7765c4849",
            "data":{"storage":"embedded","base64":data}
        }))
        .unwrap(),
    );
    doc
}

#[test]
fn picture_data_counts_for_every_placement_before_copying() {
    let doc = pictures(100);
    let written = write(&doc);
    assert_eq!(written.matches("(image ").count(), 100);
    let refusal = encode(&doc, &limits(u64::MAX, 50_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}

#[test]
fn picture_data_spends_work_for_every_placement() {
    let doc = pictures(100);
    // More than the record fields need, less than copying all the shared data needs.
    let refusal = encode(&doc, &limits(4_000, u64::MAX), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
}

#[test]
fn rounding_the_finished_board_counts_quoted_bytes_as_work() {
    let mut value = board();
    value["name"] = json!("T".repeat(64_000));
    let doc = named("b", value);
    assert!(write(&doc).contains(&"T".repeat(64_000)));
    let refusal = encode(&doc, &limits(500, u64::MAX), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
}

#[test]
fn expanding_group_members_spends_work() {
    let mut value = board();
    let path: Vec<Value> = (0..100)
        .map(|i| line([f64::from(i), 0.0], [f64::from(i + 1), 0.0]))
        .collect();
    value["routes"] = json!({"r":{"net":{"state":"unconnected"},"layer":"top",
        "width":{"type":"fixed","width":0.2},"path":path}});
    for i in 0..500 {
        value["groups"][format!("g{i:03}")] = json!({"members":[{"kind":"route","id":"r"}]});
    }
    let doc = named("b", value);
    assert_eq!(write(&doc).matches("(segment ").count(), 100);
    let refusal = encode(&doc, &limits(1_200, u64::MAX), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_work_units");
}

fn table_cells(count: usize) -> Document {
    let cell = json!({"margins":[0,0,0,0],"span":[1,1],"angle":0,"text":"A",
        "from":[0,0],"to":[1,1],"face":null,"size":[1,1],"line_spacing":null,
        "pen":null,"bold":false,"italic":false,"across":0,"up":0,"mirrored":false});
    let stroke = json!({"style":"default","width":0.1,"color":null});
    extension(
        "board_neutral.tables",
        json!({"tables":[{"layer":"silk","locked":false,
        "lines":[],"texts":[],"column_widths":[2],"row_heights":vec![2;count],
        "cells":vec![cell;count],"outer_border":true,"header_line":false,
        "row_lines":true,"column_lines":true,"border":stroke,"separators":stroke}]}),
    )
}

#[test]
fn table_cells_check_output_as_they_are_written() {
    let doc = table_cells(100);
    let written = write(&doc);
    assert_eq!(written.matches("(table_cell ").count(), 100);
    // The preserved record is smaller than the formatted cells. The refusal comes while
    // writing the table, rather than after allocating the entire output.
    let refusal = encode(&doc, &limits(u64::MAX, 10_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}

#[test]
fn variant_names_count_while_the_board_list_is_built() {
    let mut value = board();
    for i in 0..100 {
        value["variants"][format!("v{i:03}")] =
            json!({"name":format!("{i}{}", "V".repeat(1000)),"overrides":{}});
    }
    let doc = named("b", value);
    assert_eq!(write(&doc).matches("(variant ").count(), 100);
    let refusal = encode(&doc, &limits(u64::MAX, 50_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}

#[test]
fn variant_fields_count_before_an_entry_is_finished() {
    let mut doc = part(json!({"pads":{}}), 0.0);
    doc.boards.get_mut("b").unwrap().variants.insert(
        "v".into(),
        serde_json::from_value(json!({"name":"assembly","overrides":{}})).unwrap(),
    );
    let fields: serde_json::Map<String, Value> = (0..100)
        .map(|i| (format!("field{i:03}"), json!("value")))
        .collect();
    doc.extensions.insert(
        "board_neutral.variants".into(),
        serde_json::from_value(json!({
            "version":"1","required":false,"value":{"variants":[{"variant":"v","description":"",
            "parts":[{"part":"c","exclude_from_bom":null,"exclude_from_position_files":null,
                "fields":fields}]}]}
        }))
        .unwrap(),
    );
    assert_eq!(write(&doc).matches("(field (name ").count(), 100);
    let refusal = encode(&doc, &limits(u64::MAX, 3_000), false).unwrap_err();
    assert_eq!(refusal.code, "budget.max_output_bytes");
}

#[test]
fn table_aliases_share_one_group_member_and_later_groups_note_the_loss() {
    let mut doc = table_cells(1);
    let board = doc.boards.get_mut("b").unwrap();
    for (id, y) in [("a", 0.0), ("b", 1.0)] {
        board.graphics.insert(
            id.into(),
            serde_json::from_value(json!({
                "layer":"silk","stroke":{"width":0.1},
                "geometry":{"type":"path","path":[line([0.0,y],[2.0,y])]}
            }))
            .unwrap(),
        );
    }
    let members = json!([{"kind":"graphic","id":"a"},{"kind":"graphic","id":"b"}]);
    for id in ["first", "later"] {
        board.groups.insert(
            id.into(),
            serde_json::from_value(json!({"members":members})).unwrap(),
        );
    }
    doc.extensions
        .get_mut("board_neutral.tables")
        .unwrap()
        .value["tables"][0]["lines"] = json!([
        {"graphic":"a","width":0.1,"line":[0,0,2,0]},
        {"graphic":"b","width":0.1,"line":[0,1,2,1]}
    ]);
    let encoded = encode(&doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(encoded.bytes).unwrap();
    assert_eq!(text.matches("(table ").count(), 1);
    let groups: Vec<_> = text
        .lines()
        .filter(|line| line.starts_with("(group "))
        .collect();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].matches("00000000-0000-4000-8000-").count(), 2);
    assert_eq!(groups[1].matches("00000000-0000-4000-8000-").count(), 1);
    let lost: Vec<_> = encoded
        .notes
        .iter()
        .flat_map(|note| &note.field_paths)
        .filter(|path| path.ends_with("/members"))
        .map(String::as_str)
        .collect();
    // Two members are lost of the one list, which the note names once.
    assert_eq!(lost, ["/boards/b/groups/later/members"]);
    let counted = encoded.notes.iter().filter(|note| {
        note.field_paths
            .iter()
            .any(|path| path.ends_with("/members"))
    });
    assert_eq!(counted.map(|note| note.count).sum::<u64>(), 2);
}
