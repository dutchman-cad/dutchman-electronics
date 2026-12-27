#![allow(clippy::indexing_slicing)]
//! Compare loss notes with the full serialization used before the small views.
use super::super::extras;
use super::*;
use serde_json::json;

fn noted(value: &Value, written: &[&str]) -> Vec<Note> {
    let mut notes = Vec::new();
    extras(value, written, "/object", &mut notes);
    notes
}

#[test]
fn small_views_keep_every_unwritten_field() -> Result<(), Box<dyn std::error::Error>> {
    let curve = json!({"curve":{"type":"line","start":{"x":0,"y":0},"end":{"x":1,"y":0}}});
    let region = json!({"outer":[curve]});
    let metadata = json!({"name":"shape","attributes":{"extra":"value"},
        "source_ref":"record","locked":true});
    let mut graphic = metadata.clone();
    graphic["layer"] = json!("top");
    graphic["geometry"] = json!({"type":"area","region":region});
    graphic["stroke"] = json!({"width":0.2,"style":"dash_dot_dot"});
    graphic["filled"] = json!(false);
    graphic["owner"] = json!({"kind":"component","id":"c"});
    let graphic: Graphic = serde_json::from_value(graphic)?;
    let mut copper = metadata.clone();
    copper["layer"] = json!("top");
    copper["regions"] = json!([region]);
    copper["owner"] = json!({"kind":"component","id":"c"});
    let copper: CopperRegion = serde_json::from_value(copper)?;
    let fill: FilledResult = serde_json::from_value(json!({"validity":"current", "engine":"fill",
        "engine_version":"1","input_digest":"digest","regions":{"top":[region]}}))?;
    let mut zone = metadata;
    zone["layers"] = json!(["top"]);
    zone["boundary"] = json!([region]);
    zone["fill"] = serialized(&fill);
    zone["priority"] = json!(2);
    zone["tie"] = json!("source_order");
    zone["clearance"] = json!(0.2);
    zone["min_width"] = json!(0.1);
    zone["thermal"] = json!({"mode":"relief","gap":0.2,"spoke_width":0.1});
    zone["island_removal"] = json!({"enabled":true,"min_area":0.3});
    zone["hatch"] = json!({"pitch":1,"angle":45,"width":0.2});
    zone["fill_style"] = json!("hatched");
    let zone: Zone = serde_json::from_value(zone)?;
    for (full, small, written) in [
        (
            serialized(&graphic),
            bare_graphic(&graphic),
            vec!["geometry"],
        ),
        (serialized(&copper), copper_value(&copper), vec!["regions"]),
        (
            serialized(&zone),
            zone_value(&zone),
            vec!["boundary", "fill"],
        ),
        (serialized(&fill), fill_value(&fill), vec!["regions"]),
    ] {
        assert_eq!(noted(&full, &written), noted(&small, &written));
    }
    Ok(())
}

#[test]
fn collection_notes_match_full_serialization_including_empty_objects(
) -> Result<(), Box<dyn std::error::Error>> {
    let member = json!([{"kind":"component","id":"c"}]);
    let class = json!({"name":"Power","attributes":{"kind":"component_class"},"members":member});
    for groups in [
        json!({}),
        json!({"g":{"members":[]}}),
        json!({"class":class}),
        json!({"class":class,"plain":{"members":member}}),
    ] {
        let board: Board = serde_json::from_value(json!({"groups":groups,
            "netclasses":{"empty":{}},"frames":{"f":{"layer":"silk",
                "min":{"x":0,"y":0},"max":{"x":1,"y":1}}}}))?;
        let mut full = serialized(&board);
        for (id, group) in &board.groups {
            if group.component_class().is_some() {
                if let Some(groups) = full["groups"].as_object_mut() {
                    groups.remove(id);
                }
            }
        }
        let mut old = Vec::new();
        extras(
            &full,
            &[
                "name",
                "frame",
                "boundary",
                "layers",
                "stackup",
                "appearance",
                "nets",
                "rules",
                "footprints",
                "components",
                "variants",
                "routes",
                "vias",
                "zones",
                "copper_regions",
                "keepouts",
                "drills",
                "texts",
                "graphics",
            ],
            "/boards/b",
            &mut old,
        );
        let mut new = Vec::new();
        unheld_board(&board, "/boards/b", &mut new);
        assert_eq!(old, new);
    }
    Ok(())
}
