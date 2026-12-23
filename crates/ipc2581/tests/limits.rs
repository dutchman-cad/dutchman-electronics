//! Hostile files near the limits end in bounded work: many pads and slots at one point, many
//! dictionary shapes, and a shape of many polygons used many times.
#![allow(clippy::unwrap_used)]

use board_model::InputFormat;
use ipc2581::Ipc2581;

const SOURCE: &str = include_str!("cases/k10-fab-cases.xml");
const COUNT: usize = 20_000;

/// `text` put right after the first `mark` of the export.
fn after(source: &str, mark: &str, text: &str) -> String {
    let at = source.find(mark).unwrap() + mark.len();
    format!("{}{text}{}", &source[..at], &source[at..])
}

/// A dictionary shape of one filled triangle and `outlines` outlines with no stroke.
fn entry(id: &str, outlines: usize) -> String {
    let polygon = |fill: &str| {
        format!(
            "<Contour><Polygon><PolyBegin x=\"0\" y=\"0\"/><PolyStepSegment x=\"1\" y=\"0\"/>\
             <PolyStepSegment x=\"0\" y=\"1\"/><PolyStepSegment x=\"0\" y=\"0\"/>{fill}\
             </Polygon></Contour>"
        )
    };
    let hollow = polygon("<FillDesc fillProperty=\"HOLLOW\"/>");
    format!(
        "<EntryUser id=\"{id}\"><UserSpecial>{}{}</UserSpecial></EntryUser>",
        polygon(""),
        hollow.repeat(outlines)
    )
}

#[test]
fn many_pads_slots_and_shapes_at_one_point_are_read() {
    let entries: String = (0..COUNT)
        .map(|i| entry(&format!("HOSTILE_{i}"), 0))
        .collect();
    let entries = entries + &entry("HOSTILE_MANY", 255);
    let xml = after(SOURCE, "<DictionaryUser units=\"MILLIMETER\">", &entries);
    let pad = "<Set><Pad padstackDefRef=\"PADSTACK_1\"><Location x=\"110.0\" y=\"-110.0\"/>\
               <UserPrimitiveRef id=\"HOSTILE_MANY\"/></Pad></Set>";
    let xml = after(&xml, "<LayerFeature layerRef=\"F.Cu\">", &pad.repeat(COUNT));
    let slot = "<Set><SlotCavity name=\"S\" platingStatus=\"PLATED\">\
                <Location x=\"110.0\" y=\"-110.0\"/><Oval width=\"1.6\" height=\"0.6\"/>\
                </SlotCavity></Set>";
    let xml = after(
        &xml,
        "<LayerFeature layerRef=\"F.Cu_B.Cu_1\">",
        &slot.repeat(COUNT),
    );
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    assert!(out.board.copper.len() > COUNT);
}

#[test]
fn a_shape_of_too_many_polygons_is_refused() {
    let xml = after(
        SOURCE,
        "<DictionaryUser units=\"MILLIMETER\">",
        &entry("HOSTILE", 256),
    );
    let message = Ipc2581.read(xml.as_bytes()).unwrap_err().to_string();
    assert!(message.contains("too many polygons"), "{message}");
}
