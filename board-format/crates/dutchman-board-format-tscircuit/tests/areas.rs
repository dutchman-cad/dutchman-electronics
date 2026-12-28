//! Pours, layers, and holes as written: the element fields the vendored definitions ask for,
//! and a note for everything left out. The document's numbers are in `support/areas_board.rs`.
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

#[path = "support/areas_board.rs"]
mod areas_board;
use areas_board::{arc, circle, document, line, rectangle, value};

fn written(change: impl Fn(&mut Value)) -> (Vec<Value>, Vec<Note>) {
    let mut v = value();
    change(&mut v["boards"]["b"]);
    let encoded = encode(&document(v), &Budget::default(), false).unwrap();
    (
        serde_json::from_slice(&encoded.bytes).unwrap(),
        encoded.notes,
    )
}

/// The one element with this ID, if it was written.
fn element<'a>(elements: &'a [Value], key: &str, id: &str) -> Option<&'a Value> {
    let mut found = elements.iter().filter(|e| e[key] == id);
    let first = found.next();
    assert!(found.next().is_none(), "{id} is written twice");
    first
}

fn pour<'a>(elements: &'a [Value], id: &str) -> Option<&'a Value> {
    element(elements, "pcb_copper_pour_id", &format!("/boards/b/{id}"))
}

fn noted(notes: &[Note], code: &str, path: &str) -> bool {
    notes
        .iter()
        .any(|n| n.code == code && n.field_paths.iter().any(|p| p == path))
}

fn lost(notes: &[Note], path: &str) -> bool {
    noted(
        notes,
        "target.feature_dropped",
        &format!("/boards/b/{path}"),
    )
}

fn near(value: &Value, expected: f64) {
    let value = value.as_f64().unwrap();
    assert!((value - expected).abs() < 0.001, "{value} != {expected}");
}

/// The area inside a ring's vertices, without its arcs; positive when counterclockwise.
fn turn(ring: &Value) -> f64 {
    let v: Vec<(f64, f64)> = ring["vertices"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["x"].as_f64().unwrap(), p["y"].as_f64().unwrap()))
        .collect();
    let next = v.iter().cycle().skip(1);
    v.iter()
        .zip(next)
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum::<f64>()
        / 2.0
}

#[test]
fn rings_follow_the_order_the_definitions_ask_for() {
    let (elements, notes) = written(|_| {});
    for (id, holes, edges) in [
        ("copper_regions/rounded/0", 1, 8),
        ("copper_regions/disk/0", 0, 4),
        ("copper_regions/half/0", 0, 3),
        ("copper_regions/pie/0", 0, 5),
        ("zones/filled/fill/regions/x/0", 1, 4),
    ] {
        let pour = pour(&elements, id).unwrap();
        assert_eq!(pour["shape"], "brep", "{id}");
        let shape = &pour["brep_shape"];
        // Outer rings run clockwise, inner rings counterclockwise.
        assert!(turn(&shape["outer_ring"]) < 0.0, "{id}");
        let vertices = shape["outer_ring"]["vertices"].as_array().unwrap();
        assert_eq!(vertices.len(), edges, "{id}");
        // An arc turns at most 90 degrees, clockwise: its bulge is at least -tan(22.5).
        for bulge in vertices.iter().filter_map(|v| v["bulge"].as_f64()) {
            assert!((-0.414_214..0.0).contains(&bulge), "{id}: {bulge}");
        }
        let inner = shape["inner_rings"].as_array().unwrap();
        assert_eq!(inner.len(), holes, "{id}");
        assert!(inner.iter().all(|r| turn(r) > 0.0), "{id}");
    }
    // Exact arcs are no approximation.
    assert!(!notes.iter().any(|n| n.code == "geometry.approximated"));
    // Straight edges without holes stay a polygon.
    let plain = pour(&elements, "zones/filled/fill/regions/bottom/0").unwrap();
    assert_eq!(plain["shape"], "polygon");
    assert_eq!(plain["points"].as_array().unwrap().len(), 4);
}

#[test]
fn a_region_no_pour_can_hold_is_left_out_with_a_note() {
    let (elements, notes) = written(|board| {
        // The definitions name no fill rule.
        board["copper_regions"]["half"]["regions"][0]["fill_rule"] = "even_odd".into();
    });
    for id in ["copper_regions/curved", "copper_regions/half"] {
        assert!(pour(&elements, &format!("{id}/0")).is_none(), "{id}");
        assert!(lost(&notes, id), "{id}");
    }
}

#[test]
fn pours_name_their_net() {
    let (elements, notes) = written(|_| {});
    for (id, net) in [
        ("copper_regions/rounded/0", "b/nets/g"),
        ("copper_regions/disk/0", "b/nets/s"),
        ("zones/filled/fill/regions/x/0", "b/nets/g"),
    ] {
        assert_eq!(pour(&elements, id).unwrap()["source_net_id"], net);
        assert!(elements
            .iter()
            .any(|e| e["type"] == "source_net" && e["source_net_id"] == net));
    }
    let pie = pour(&elements, "copper_regions/pie/0").unwrap();
    assert!(pie.get("source_net_id").is_none());
    assert!(!lost(&notes, "copper_regions/pie/net"));
    assert!(!lost(&notes, "copper_regions/rounded/net"));
}

#[test]
fn copper_on_no_net_is_written_and_only_an_unknown_net_is_noted() {
    for (state, noted) in [("unconnected", false), ("unknown", true)] {
        let net = json!({"state": state});
        let (elements, notes) = written(|board| {
            board["routes"]["r"]["net"] = net.clone();
            board["copper_regions"]["disk"]["net"] = net.clone();
            board["zones"]["filled"]["net"] = net.clone();
            board["components"]["c"]["pad_nets"]["embedded"] = net.clone();
        });
        let trace = element(&elements, "pcb_trace_id", "/boards/b/routes/r").unwrap();
        near(&trace["route"][0]["x"], -20.0);
        near(&trace["route"][0]["y"], -18.0);
        near(&trace["route"][0]["width"], 0.25);
        for id in ["copper_regions/disk/0", "zones/filled/fill/regions/x/0"] {
            let pour = pour(&elements, id).unwrap();
            assert!(pour.get("source_net_id").is_none(), "{state}: {id}");
        }
        for path in [
            "routes/r/net",
            "copper_regions/disk/net",
            "zones/filled/net",
            "components/c/pad_nets/embedded",
        ] {
            assert_eq!(lost(&notes, path), noted, "{state}: {path}");
        }
        assert!(!lost(&notes, "components/c/pad_nets/all"), "{state}");
    }
}

#[test]
fn only_a_current_fill_is_written_and_its_rules_are_noted() {
    let (elements, notes) = written(|_| {});
    assert!(noted(
        &notes,
        "target.intent_flattened",
        "/boards/b/zones/filled"
    ));
    for field in ["clearance", "priority", "fill/engine"] {
        assert!(lost(&notes, &format!("zones/filled/{field}")), "{field}");
    }
    for id in ["stale", "unfilled"] {
        assert!(lost(&notes, &format!("zones/{id}")), "{id}");
        let prefix = format!("/boards/b/zones/{id}/");
        assert!(!elements.iter().any(|e| e["pcb_copper_pour_id"]
            .as_str()
            .is_some_and(|p| p.starts_with(&prefix))));
    }
    // A zone on a layer that its current fill does not mention.
    let (elements, notes) = written(|board| {
        board["zones"]["filled"]["layers"] = json!(["x", "bottom", "top"]);
    });
    assert!(pour(&elements, "zones/filled/fill/regions/x/0").is_some());
    // The path names the fill: it has no entry for that layer.
    assert!(lost(&notes, "zones/filled/fill"));
}

#[test]
fn inner_layers_are_named_by_the_stack() {
    let (elements, _) = written(|_| {});
    for (id, layer) in [
        ("copper_regions/disk/0", "inner1"),
        ("zones/filled/fill/regions/x/0", "inner3"),
        ("copper_regions/half/0", "inner4"),
        ("copper_regions/pie/0", "bottom"),
    ] {
        assert_eq!(pour(&elements, id).unwrap()["layer"], layer, "{id}");
    }
    let trace = element(&elements, "pcb_trace_id", "/boards/b/routes/r").unwrap();
    assert_eq!(trace["route"][0]["layer"], "inner2");
    let via = element(&elements, "pcb_via_id", "/boards/b/vias/v").unwrap();
    assert_eq!(
        via["layers"],
        json!(["top", "bottom", "inner1", "inner2", "inner4"])
    );
    let pad = element(&elements, "pcb_plated_hole_id", "b/c/pads/all").unwrap();
    assert_eq!(
        pad["layers"],
        json!(["top", "bottom", "inner1", "inner2", "inner3", "inner4"])
    );
    let pad = element(&elements, "pcb_smtpad_id", "b/c/pads/embedded").unwrap();
    assert_eq!(pad["layer"], "inner1");
}

#[test]
fn inner_layers_without_a_known_order_are_left_out() {
    let (elements, notes) = written(|board| {
        board["stackup"]["strata"] = json!([]);
    });
    assert!(element(&elements, "pcb_trace_id", "/boards/b/routes/r").is_none());
    assert!(element(&elements, "pcb_smtpad_id", "b/c/pads/embedded").is_none());
    assert!(pour(&elements, "copper_regions/disk/0").is_none());
    for path in [
        "routes/r",
        "copper_regions/disk",
        "footprints/fp/pads/embedded",
        "zones/filled/fill/regions/x/0",
    ] {
        assert!(lost(&notes, path), "{path}");
    }
    // Outer copper needs no stack.
    assert!(pour(&elements, "copper_regions/rounded/0").is_some());
    assert!(pour(&elements, "zones/filled/fill/regions/bottom/0").is_some());
}

#[test]
fn shapes_on_a_negative_plane_are_not_copper() {
    let (elements, notes) = written(|board| {
        board["layers"]["z"]["polarity"] = "negative".into();
    });
    assert!(pour(&elements, "copper_regions/disk/0").is_none());
    assert!(lost(&notes, "copper_regions/disk"));
    // The layers below keep their places.
    let half = pour(&elements, "copper_regions/half/0").unwrap();
    assert_eq!(half["layer"], "inner4");
    // The hole has a ring on each layer but that plane, where its shape is a gap.
    let pad = element(&elements, "pcb_plated_hole_id", "b/c/pads/all").unwrap();
    let listed = json!(["top", "bottom", "inner2", "inner3", "inner4"]);
    assert_eq!(pad["layers"], listed);
    assert!(lost(&notes, "footprints/fp/pads/all/padstack/layers/z"));
}

#[test]
fn a_bottom_side_part_mirrors_its_copper_layers() {
    let (elements, notes) = written(|board| {
        board["components"]["c"]["placement"]["side"] = "bottom".into();
        board["footprints"]["fp"]["pads"]["all"]["padstack"]["layers"]["z"] =
            json!({"state":"no_copper"});
    });
    let pad = element(&elements, "pcb_plated_hole_id", "b/c/pads/all").unwrap();
    // The footprint has no ring on inner1 (z), so the part has none on inner4.
    let listed = json!(["top", "bottom", "inner1", "inner2", "inner3"]);
    assert_eq!(pad["layers"], listed);
    // Its pad on inner1 lies on inner4.
    let embedded = element(&elements, "pcb_smtpad_id", "b/c/pads/embedded").unwrap();
    assert_eq!(embedded["layer"], "inner4");
    near(&embedded["width"], 1.0);
    near(&embedded["height"], 0.5);
    assert!(!lost(&notes, "footprints/fp/pads/embedded"));
    // The bare slot's turn flips with the part.
    let slot = element(
        &elements,
        "pcb_hole_id",
        "/boards/b/components/c/pads/slot/drills/0",
    )
    .unwrap();
    near(&slot["ccw_rotation"], -30.0);
}

#[test]
fn unplated_holes_use_the_shapes_the_definitions_list() {
    let (elements, notes) = written(|_| {});
    let hole = |i: usize| element(&elements, "pcb_hole_id", &format!("/boards/b/drills/{i}"));
    for (i, shape, width, height) in [
        (1, "pill", 3.0, 1.0),
        (2, "rotated_pill", 3.0, 1.0),
        (3, "rect", 1.5, 1.5),
        (4, "rect", 2.0, 1.0),
    ] {
        let hole = hole(i).unwrap();
        assert_eq!(hole["hole_shape"], shape, "{i}");
        near(&hole["hole_width"], width);
        near(&hole["hole_height"], height);
        assert!(!lost(&notes, &format!("drills/{i}")), "{i}");
    }
    near(&hole(2).unwrap()["ccw_rotation"], 30.0);
    for (i, diameter) in [(0, 2.0), (5, 1.5)] {
        let hole = hole(i).unwrap();
        assert_eq!(hole["hole_shape"], "circle", "{i}");
        near(&hole["hole_diameter"], diameter);
    }
    // A turned square has no field for its turn, and a plated hole is no `pcb_hole`.
    for i in [6, 7] {
        assert!(hole(i).is_none(), "{i}");
        assert!(lost(&notes, &format!("drills/{i}")), "{i}");
    }
    let bare = element(
        &elements,
        "pcb_hole_id",
        "/boards/b/components/c/pads/slot/drills/0",
    )
    .unwrap();
    assert_eq!(bare["pcb_component_id"], "b/c");
}

#[test]
fn drill_details_a_hole_cannot_hold_are_noted() {
    let (_, notes) = written(|board| {
        board["drills"][0]["size_meaning"] = "tool".into();
    });
    assert!(lost(&notes, "drills/0/size_meaning"));
}

/// A quarter turn that was read back from a file is off by its last digits. It stays one edge.
#[test]
fn a_quarter_arc_with_rounded_ends_stays_one_edge() {
    let more = 1e-10;
    let outer = json!([
        line((0.0, 0.0), (4.0, 0.0)),
        arc((4.0, 1.0), 1.0, -90.0, 90.0 + more),
        line((5.0, 1.0), (0.0, 0.0)),
    ]);
    let (elements, _) = written(|board| {
        board["copper_regions"]["disk"]["regions"] = json!([{"outer": outer}]);
    });
    let pour = pour(&elements, "copper_regions/disk/0").unwrap();
    let ring = pour["brep_shape"]["outer_ring"]["vertices"]
        .as_array()
        .unwrap();
    assert_eq!(ring.len(), 3);
}

#[test]
fn contours_that_only_nearly_meet_keep_every_point() {
    let mut v = value();
    v["tolerances"] = json!({"linear": 0.01, "angular": 0.000000001});
    let mut outer = rectangle(-10.0, 0.0, -4.0, 6.0, false);
    // The last side stops 0.005 mm short of the first corner.
    outer[3] = line((-10.0, 6.0), (-10.0, 0.005));
    v["boards"]["b"]["copper_regions"]["disk"]["regions"] = json!([{
        "outer": outer,
        "holes": [rectangle(-8.0, 2.0, -6.0, 4.0, true)],
    }]);
    let encoded = encode(&document(v), &Budget::default(), false).unwrap();
    let elements: Vec<Value> = serde_json::from_slice(&encoded.bytes).unwrap();
    let pour = pour(&elements, "copper_regions/disk/0").unwrap();
    let outer = &pour["brep_shape"]["outer_ring"]["vertices"];
    assert_eq!(outer.as_array().unwrap().len(), 5);
}

#[test]
fn strict_mode_and_a_small_work_budget_refuse() {
    let doc = document(value());
    assert!(encode(&doc, &Budget::default(), true).is_err());
    let tiny = Budget {
        max_work_units: 1,
        ..Budget::default()
    };
    assert!(encode(&doc, &tiny, false).is_err());
}

/// The via at (0, 18), 0.8 across with a 0.4 hole, has no ring on inner3. A plane there may join
/// it, keep away from it, or belong to another net.
#[test]
fn a_layer_without_a_ring_is_listed_where_copper_joins_the_hole() {
    let ringed = json!(["top", "bottom", "inner1", "inner2", "inner4"]);
    let joined = json!(["top", "bottom", "inner1", "inner2", "inner3", "inner4"]);
    let clear = circle((0.0, 18.0), 0.5, true);
    let beside = circle((3.0, 18.0), 0.5, true);
    // The ring ends 0.4 from the middle of the via; this clearance and this edge reach into it.
    let into = circle((0.6, 18.0), 0.3, true);
    for (what, net, top, hole, layers, past) in [
        ("a direct joint", "g", 19.5, None, &joined, false),
        ("a hole elsewhere", "g", 19.5, Some(&beside), &joined, false),
        (
            "a clearance into the ring",
            "g",
            19.5,
            Some(&into),
            &joined,
            true,
        ),
        ("an edge across the ring", "g", 18.2, None, &joined, true),
        ("a clearance", "g", 19.5, Some(&clear), &ringed, false),
        ("another net", "s", 19.5, None, &ringed, false),
    ] {
        let (elements, notes) = written(|board| {
            board["copper_regions"]["plane"] = json!({
                "net": {"state":"net","id":net}, "layer": "x",
                "regions": [{"outer": rectangle(-5.0, 14.0, 5.0, top, false),
                    "holes": hole.into_iter().collect::<Vec<_>>()}]});
        });
        let via = element(&elements, "pcb_via_id", "/boards/b/vias/v").unwrap();
        near(&via["outer_diameter"], 0.8);
        near(&via["hole_diameter"], 0.4);
        assert_eq!(&via["layers"], layers, "{what}");
        assert_eq!(
            noted(
                &notes,
                "target.intent_flattened",
                "/boards/b/vias/v/padstack/layers"
            ),
            past,
            "{what}"
        );
    }
}

/// A plated pad at (-24, 16), 2 across with a 1 mm hole, on a plane that joins it.
#[test]
fn a_plated_pad_lists_the_planes_that_join_it() {
    let none = json!({"state":"no_copper"});
    for (side, inner, layers) in [
        (
            "top",
            ["y"].as_slice(),
            json!(["top", "bottom", "inner1", "inner2", "inner3", "inner4"]),
        ),
        // On the bottom the footprint's inner2 (y) lies on inner3, away from the plane.
        (
            "bottom",
            ["y"].as_slice(),
            json!(["top", "bottom", "inner1", "inner2", "inner4"]),
        ),
        // Its inner3 (x) lies on inner2, where the plane joins the hole.
        (
            "bottom",
            ["x"].as_slice(),
            json!(["top", "bottom", "inner1", "inner2", "inner3", "inner4"]),
        ),
        (
            "bottom",
            ["z", "y", "x", "w"].as_slice(),
            json!(["top", "bottom", "inner2"]),
        ),
    ] {
        let (elements, _) = written(|board| {
            board["components"]["c"]["placement"]["side"] = side.into();
            for id in inner {
                board["footprints"]["fp"]["pads"]["all"]["padstack"]["layers"][*id] = none.clone();
            }
            board["copper_regions"]["plane"] = json!({
                "net": {"state":"net","id":"g"}, "layer": "y",
                "regions": [{"outer": rectangle(-28.0, 13.0, -20.0, 19.0, false)}]});
        });
        let pad = element(&elements, "pcb_plated_hole_id", "b/c/pads/all").unwrap();
        assert_eq!(pad["layers"], layers, "{side} {inner:?}");
    }
}

/// An inner layer that the stack does not have, with the name of one that it has, takes nothing
/// from the layers of the stack.
#[test]
fn an_unused_inner_layer_changes_nothing() {
    let named = |board: &mut Value| board["layers"]["y"]["name"] = "Mid Layer 1".into();
    let (plain, notes) = written(named);
    let (elements, with_unused) = written(|board| {
        named(board);
        board["layers"]["a-unused"] =
            json!({"kind":"copper","side":"internal","name":"Mid Layer 1"});
        board["vias"]["v"]["padstack"]["layers"]["a-unused"] = json!({"state":"no_copper"});
    });
    assert_eq!(elements, plain);
    assert_eq!(with_unused, notes);
    let boards: Vec<_> = elements
        .iter()
        .filter(|e| e["type"] == "pcb_board")
        .collect();
    assert_eq!(boards[0]["num_layers"], 6);
}

/// Copper on such a layer is left out with a counted note, and all other copper stays: the track
/// on inner2, 0.25 wide, and the via of 0.8 with a 0.4 hole.
#[test]
fn copper_on_an_inner_layer_outside_the_stack_is_counted() {
    let (elements, notes) = written(|board| {
        board["layers"]["a-unused"] = json!({"kind":"copper","side":"internal","name":"Spare"});
        let mut route = board["routes"]["r"].clone();
        route["layer"] = "a-unused".into();
        board["routes"]["stray"] = route;
        let ring = json!({"state":"shape","shape":{"type":"circle","diameter":0.9}});
        board["vias"]["v"]["padstack"]["layers"]["a-unused"] = ring.clone();
        board["footprints"]["fp"]["pads"]["all"]["padstack"]["layers"]["a-unused"] = ring;
    });
    let trace = element(&elements, "pcb_trace_id", "/boards/b/routes/r").unwrap();
    assert_eq!(trace["route"][0]["layer"], "inner2");
    near(&trace["route"][0]["width"], 0.25);
    assert!(element(&elements, "pcb_trace_id", "/boards/b/routes/stray").is_none());
    let via = element(&elements, "pcb_via_id", "/boards/b/vias/v").unwrap();
    near(&via["outer_diameter"], 0.8);
    near(&via["hole_diameter"], 0.4);
    let pad = element(&elements, "pcb_plated_hole_id", "b/c/pads/all").unwrap();
    near(&pad["outer_diameter"], 2.0);
    for path in [
        "routes/stray",
        "vias/v/padstack/layers/a-unused",
        "footprints/fp/pads/all/padstack/layers/a-unused",
    ] {
        assert!(lost(&notes, path), "{path}");
    }
    let about: Vec<_> = notes
        .iter()
        .filter(|n| n.message.contains("\"Spare\""))
        .collect();
    assert_eq!(about.len(), 1);
    assert_eq!(about[0].count, 3);
    assert_eq!(
        about[0].field_paths,
        [
            "/boards/b/routes/stray",
            "/boards/b/vias/v/padstack/layers/a-unused",
            "/boards/b/footprints/fp/pads/all/padstack/layers/a-unused"
        ]
    );
}

#[test]
fn a_mask_opening_with_the_outline_of_a_pour_leaves_the_pour_uncovered() {
    let (elements, notes) = written(|board| {
        board["layers"]["mt"] = json!({"kind":"solder_mask","side":"top"});
        board["layers"]["mb"] = json!({"kind":"solder_mask","side":"bottom"});
        let of = |id: &str| board["copper_regions"][id]["regions"][0].clone();
        let (rounded, disk, pie) = (of("rounded"), of("disk"), of("pie"));
        let filled = json!({"outer":rectangle(-24.0, -11.0, -16.0, -7.0, false)});
        let short = json!({"outer":rectangle(-24.0, -11.0, -16.0, -7.5, false)});
        let opening = |layer: &str, region: &Value| json!({"layer":layer,"filled":true,"geometry":{"type":"area","region":region}});
        let mut owned = opening("mb", &pie);
        owned["owner"] = json!({"kind":"component","id":"c"});
        board["graphics"] = json!({
            // The top pour with its arcs and its hole, a current fill, and a part's opening.
            "same": opening("mt", &rounded),
            "fill": opening("mb", &filled),
            "owned": owned,
            // An inner pour, the pour of the other side, and an edge 0.5 mm short.
            "inner": opening("mt", &disk),
            "other": opening("mb", &rounded),
            "short": opening("mb", &short),
        });
    });
    let bare = elements
        .iter()
        .filter(|e| e["covered_with_solder_mask"] == false)
        .count();
    assert_eq!(bare, 3);
    // 10 by 6 from (-25, 0): its arcs and its hole make it a boundary representation.
    let rounded = pour(&elements, "copper_regions/rounded/0").unwrap();
    assert_eq!(rounded["covered_with_solder_mask"], false);
    assert_eq!(rounded["layer"], "top");
    assert_eq!(rounded["shape"], "brep");
    let pie = pour(&elements, "copper_regions/pie/0").unwrap();
    assert_eq!(pie["covered_with_solder_mask"], false);
    // 8 by 4 from (-24, -11).
    let fill = pour(&elements, "zones/filled/fill/regions/bottom/0").unwrap();
    assert_eq!(fill["covered_with_solder_mask"], false);
    near(&fill["points"][0]["x"], -24.0);
    near(&fill["points"][0]["y"], -11.0);
    near(&fill["points"][2]["x"], -16.0);
    near(&fill["points"][2]["y"], -7.0);
    let disk = pour(&elements, "copper_regions/disk/0").unwrap();
    assert!(disk.get("covered_with_solder_mask").is_none());
    for id in ["same", "fill"] {
        let path = format!("graphics/{id}");
        assert!(
            !notes
                .iter()
                .any(|n| n.field_paths.iter().any(|p| p.contains(&path))),
            "{id}"
        );
    }
    assert!(lost(&notes, "graphics/owned/owner"));
    for id in ["inner", "other", "short"] {
        assert!(lost(&notes, &format!("graphics/{id}")), "{id}");
    }
}

/// The ring of the via at (0, 18) has a radius of 0.4. A straight edge runs across it between two
/// corners that coarse chords would have, so only the arc itself reaches past it. An edge 0.003
/// inside the ring needs a note; one 0.0005 inside adds no copper within 0.001.
#[test]
fn a_ring_is_measured_on_its_arc_to_a_thousandth() {
    let (sin, cos) = 81f64.to_radians().sin_cos();
    for (reach, past) in [(0.397, true), (0.3995, false)] {
        let at = |x: f64| (x, 18.0 + (reach - x * cos) / sin);
        let outer = json!([
            line((-5.0, 14.0), (5.0, 14.0)),
            line((5.0, 14.0), at(5.0)),
            line(at(5.0), at(-5.0)),
            line(at(-5.0), (-5.0, 14.0))
        ]);
        let (_, notes) = written(|board| {
            board["copper_regions"]["plane"] = json!({
                "net": {"state":"net","id":"g"}, "layer": "x",
                "regions": [{"outer": outer}]});
        });
        let said = noted(
            &notes,
            "target.intent_flattened",
            "/boards/b/vias/v/padstack/layers",
        );
        assert_eq!(said, past, "{reach}");
    }
}

/// Drawings on copper are on no net. Lines and arcs become traces, and filled shapes pours.
#[test]
fn drawings_on_copper_become_traces_and_pours_on_no_net() {
    let path = |segments: Value| json!({"type":"path","path":segments});
    let area = |region: Value| json!({"type":"area","region":region});
    let stroked = |layer: &str, geometry: Value| json!({"layer":layer,"geometry":geometry,"stroke":{"width":0.3},"filled":false});
    let square = || json!({"outer":rectangle(2.0, -16.0, 4.0, -14.0, false)});
    let (elements, notes) = written(|board| {
        let mut dashed = stroked("top", path(json!([line((6.0, -16.0), (8.0, -16.0))])));
        dashed["stroke"]["style"] = "dashed".into();
        let mut owned = stroked("top", path(json!([line((9.0, -16.0), (10.0, -16.0))])));
        owned["owner"] = json!({"kind":"component","id":"c"});
        let plate = json!({"outer":rectangle(10.0, -16.0, 14.0, -12.0, false),
            "holes":[rectangle(11.0, -15.0, 13.0, -13.0, true)]});
        board["graphics"] = json!({
            "bend": stroked("top", path(json!([
                line((-8.0, -16.0), (-4.0, -16.0)), arc((-4.0, -14.0), 2.0, -90.0, 90.0)]))),
            "ring": {"layer":"bottom","stroke":{"width":0.2},"filled":false,
                "geometry":area(json!({"outer":rectangle(-1.0, -16.0, 3.0, -12.0, false),
                    "holes":[rectangle(0.0, -15.0, 2.0, -13.0, true)]}))},
            "plate": {"layer":"z","geometry":area(plate),"filled":true,
                "owner":{"kind":"component","id":"c"}},
            "rim": {"layer":"bottom","geometry":area(square()),"stroke":{"width":0.2},"filled":true},
            "dashed": dashed,
            "owned": owned,
            "bare": {"layer":"top","geometry":path(json!([line((15.0, -16.0), (16.0, -16.0))]))},
        });
    });
    let trace = |id: &str| {
        let id = format!("/boards/b/graphics/{id}");
        element(&elements, "pcb_trace_id", &id)
    };
    let bend = trace("bend").unwrap();
    assert!(bend.get("source_trace_id").is_none());
    assert!(bend.get("pcb_component_id").is_none());
    let route = bend["route"].as_array().unwrap();
    near(&route[0]["x"], -8.0);
    near(&route[1]["x"], -4.0);
    near(&route[0]["width"], 0.3);
    assert_eq!(route[0]["layer"], "top");
    near(&route.last().unwrap()["x"], -2.0);
    near(&route.last().unwrap()["y"], -14.0);
    // The two edges of a ring are two traces, with no copper between them.
    for id in ["ring", "ring/1"] {
        assert_eq!(
            trace(id).unwrap()["route"].as_array().unwrap().len(),
            5,
            "{id}"
        );
    }
    let plate = pour(&elements, "graphics/plate").unwrap();
    assert_eq!(plate["layer"], "inner1");
    assert_eq!(
        plate["brep_shape"]["inner_rings"].as_array().unwrap().len(),
        1
    );
    assert!(plate.get("source_net_id").is_none());
    assert!(trace("plate").is_none());
    assert!(lost(&notes, "graphics/plate/owner"));
    // A filled shape with a stroke is both: the stroke widens the copper.
    assert_eq!(pour(&elements, "graphics/rim").unwrap()["layer"], "bottom");
    assert_eq!(trace("rim").unwrap()["route"].as_array().unwrap().len(), 5);
    assert_eq!(trace("owned").unwrap()["pcb_component_id"], "b/c");
    assert!(lost(&notes, "graphics/dashed/stroke/style"));
    assert!(trace("bare").is_none());
    assert!(lost(&notes, "graphics/bare"));
    for id in ["bend", "ring", "rim", "owned"] {
        assert!(!lost(&notes, &format!("graphics/{id}")), "{id}");
    }
}

/// On a plane that is drawn negative, a shape is a gap and not copper.
#[test]
fn a_drawing_on_a_negative_plane_is_no_copper() {
    let (elements, notes) = written(|board| {
        board["layers"]["w"]["polarity"] = "negative".into();
        board["graphics"] = json!({"gap": {"layer":"w","filled":true,
            "geometry":{"type":"area","region":{"outer":rectangle(2.0, -16.0, 4.0, -14.0, false)}}}});
    });
    assert!(pour(&elements, "graphics/gap").is_none());
    assert!(lost(&notes, "graphics/gap"));
}

/// What a drawing says beside its shape is noted for a trace, a paste shape, and a mask opening.
#[test]
fn a_drawing_that_is_written_names_what_it_loses() {
    let (_, notes) = written(|board| {
        board["layers"]["mt"] = json!({"kind":"solder_mask","side":"top"});
        board["layers"]["pt"] = json!({"kind":"paste","side":"top"});
        let same = board["copper_regions"]["rounded"]["regions"][0].clone();
        let square = json!({"outer":rectangle(2.0, -16.0, 4.0, -14.0, false)});
        board["graphics"] = json!({
            "trace": {"layer":"top","attributes":{"a":"1"},"stroke":{"width":0.3},"filled":false,
                "geometry":{"type":"path","path":[line((9.0, -16.0), (10.0, -16.0))]}},
            "paste": {"layer":"pt","attributes":{"a":"1"},"filled":true,
                "geometry":{"type":"area","region":square}},
            "opening": {"layer":"mt","attributes":{"a":"1"},"filled":true,
                "geometry":{"type":"area","region":same}},
        });
    });
    for id in ["trace", "paste", "opening"] {
        assert!(lost(&notes, &format!("graphics/{id}/attributes")), "{id}");
        assert!(!lost(&notes, &format!("graphics/{id}")), "{id}");
        assert!(!lost(&notes, &format!("graphics/{id}/geometry")), "{id}");
    }
}
