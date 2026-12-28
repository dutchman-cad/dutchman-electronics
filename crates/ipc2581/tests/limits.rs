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

/// Drawn lines on the silkscreen that take their width from the description `id`.
fn lines(id: &str, count: usize) -> String {
    format!(
        "<Set><Features><Line startX=\"110\" startY=\"-110\" endX=\"111\" endY=\"-110\">\
         <LineDescRef id=\"{id}\"/></Line></Features></Set>"
    )
    .repeat(count)
}

fn with_line(width: &str, end: &str, count: usize) -> String {
    let entry = format!(
        "<EntryLineDesc id=\"HOSTILE\"><LineDesc lineWidth=\"{width}\" lineEnd=\"{end}\"/>\
         </EntryLineDesc>"
    );
    let xml = after(SOURCE, "<DictionaryLineDesc units=\"MILLIMETER\">", &entry);
    after(
        &xml,
        "<LayerFeature layerRef=\"F.Silkscreen\">",
        &lines("HOSTILE", count),
    )
}

/// A description of almost 1 MiB would be copied, or read as a number, for each line.
#[test]
fn long_line_descriptions_are_not_read_whole_for_each_line() {
    let xml = with_line("0.1", &"x".repeat(1_000_000), COUNT);
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    let note = out
        .notes
        .iter()
        .find(|n| n.message.starts_with("20000 line ends (xxx"))
        .unwrap();
    assert!(note.message.len() < 400, "{}", note.message.len());

    let xml = with_line(&format!("0.1{}", "0".repeat(1_000_000)), "ROUND", COUNT);
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    assert!(out.notes.iter().any(|n| n
        .message
        .starts_with("20000 lines without a line description we can use")));
}

#[test]
fn many_different_names_share_one_note() {
    let odd: String = (0..1_500).map(|i| format!("<Odd_{i}/>")).collect();
    let xml = after(
        SOURCE,
        "<LayerFeature layerRef=\"F.Cu\">",
        &format!("<Set>{odd}</Set>"),
    );
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    let of = |what: &str| {
        out.notes
            .iter()
            .filter(|n| n.message.contains(what))
            .count()
    };
    assert!((900..=1_000).contains(&of("copper features (Odd_")));
    assert_eq!(of("copper features (others)"), 1);
}

#[test]
fn long_names_shared_by_many_records_are_refused() {
    let long = "g".repeat(4096);
    let holes: String = (0..70_000)
        .map(|i| {
            format!(
                "<Hole name=\"H\" diameter=\"0.3\" platingStatus=\"VIA\" x=\"{}\" y=\"{}\"/>",
                i % 1_000,
                i / 1_000
            )
        })
        .collect();
    let xml = after(
        SOURCE,
        "<LayerFeature layerRef=\"F.Cu_B.Cu_1\">",
        &format!("<Set geometry=\"{long}\">{holes}</Set>"),
    );
    let message = Ipc2581.read(xml.as_bytes()).unwrap_err().to_string();
    assert!(message.contains("name limit"), "{message}");

    // Many layers that all pair with one layer of the other side.
    let layer = |name: &str, side: &str| {
        format!("<Layer name=\"{name}\" layerFunction=\"HOSTILE\" side=\"{side}\"/>")
    };
    let tops: String = (0..17_000)
        .map(|i| layer(&format!("T{i}"), "TOP"))
        .collect();
    let xml = after(SOURCE, "<CadData>", &(layer(&long, "BOTTOM") + &tops));
    let message = Ipc2581.read(xml.as_bytes()).unwrap_err().to_string();
    assert!(message.contains("copied layer name limit"), "{message}");
}

#[test]
fn packages_past_the_first_thousand_share_one_note() {
    let packages: String = (0..1_100)
        .map(|i| format!("<Package name=\"P_{i}\"/>"))
        .collect();
    let parts: String = (0..1_100)
        .map(|i| {
            format!(
                "<Component refDes=\"X{i}\" packageRef=\"P_{i}\" layerRef=\"F.Cu\">\
                 <Location x=\"110.0\" y=\"-110.0\"/></Component>"
            )
        })
        .collect();
    let xml = after(SOURCE, "</Package>", &packages);
    let xml = after(&xml, "</Component>", &parts);
    let out = Ipc2581.read(xml.as_bytes()).unwrap();
    let of = |what: &str| {
        out.notes
            .iter()
            .filter(|n| n.message.contains(what))
            .count()
    };
    assert_eq!(of("No 3D body available for package "), 1_000);
    assert_eq!(of("more package(s), whose names are omitted"), 1);
    assert!(out.board.components.len() > 1_100);
}
