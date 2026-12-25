//! Sketches written by hand, read against the numbers in their README.txt.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use board_model::{
    CopperItem, Detection, Graphic, Hole, HorizontalAnchor, InputFormat, PadShape, Point,
    ReadOutcome, Segment, Severity, Side,
};
use common::{deflated, note, packed, read, zip, DRAWING, PART, SHAPED, SKETCH};
use fritzing::Fritzing;

const TOP: usize = 0;
const BOTTOM: usize = 1;
const BOTH: usize = 2;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-3
}

fn is_at(p: Point, x: f64, y: f64) -> bool {
    near(p.x, x) && near(p.y, y)
}

fn demo() -> ReadOutcome {
    read(&packed(SKETCH, PART, DRAWING))
}

struct Pad {
    layer: usize,
    at: Point,
    shape: PadShape,
    size: (f64, f64),
    turn: f64,
    hole: Option<Hole>,
    plated: bool,
    net: Option<String>,
}

fn pad(out: &ReadOutcome, part: &str, pin: &str) -> Option<Pad> {
    out.board.copper.iter().find_map(|item| match item {
        CopperItem::Pad {
            number,
            owner,
            layer,
            at,
            shape,
            size_x,
            size_y,
            rotation_deg,
            hole,
            plated,
            net,
            ..
        } if number.as_deref() == Some(pin) && owner.as_deref() == Some(part) => Some(Pad {
            layer: *layer,
            at: *at,
            shape: *shape,
            size: (*size_x, *size_y),
            turn: *rotation_deg,
            hole: *hole,
            plated: *plated,
            net: net.clone(),
        }),
        _ => None,
    })
}

fn corners(segments: &[Segment]) -> Vec<Point> {
    segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => *from,
            Segment::Arc { .. } => panic!("an arc"),
        })
        .collect()
}

#[test]
fn the_outline_starts_at_the_lower_left_corner() {
    let out = demo();
    let edge = corners(&out.board.outline.outer.segments);
    assert_eq!(edge.len(), 4);
    for (p, (x, y)) in edge
        .iter()
        .zip([(0.0, 0.0), (25.4, 0.0), (25.4, 12.7), (0.0, 12.7)])
    {
        assert!(is_at(*p, x, y), "{edge:?}");
    }
    assert!(out.board.outline.cutouts.is_empty());
}

#[test]
fn a_part_on_the_top_keeps_the_places_of_its_pins() {
    let out = demo();
    let one = pad(&out, "U1", "1").unwrap();
    assert!(is_at(one.at, 6.35, 7.62));
    assert_eq!((one.layer, one.shape), (BOTH, PadShape::Rectangle));
    assert!(near(one.size.0, 1.905) && near(one.size.1, 1.905));
    assert!(matches!(one.hole, Some(Hole::Round { diameter }) if near(diameter, 0.889)));
    assert!(one.plated);
    let two = pad(&out, "U1", "2").unwrap();
    assert!(is_at(two.at, 11.43, 7.62));
    assert_eq!(two.shape, PadShape::Round);
    let three = pad(&out, "U1", "3").unwrap();
    assert!(is_at(three.at, 8.89, 9.144));
    assert_eq!(
        (three.layer, three.shape, three.plated),
        (TOP, PadShape::Rectangle, false)
    );
    assert!(near(three.size.0, 1.524) && near(three.size.1, 1.016));
    assert!(three.hole.is_none());
}

#[test]
fn a_part_on_the_bottom_is_mirrored() {
    let out = demo();
    assert!(is_at(pad(&out, "U2", "1").unwrap().at, 21.59, 7.62));
    assert!(is_at(pad(&out, "U2", "2").unwrap().at, 16.51, 7.62));
    assert!(pad(&out, "U2", "3").is_none());
    let dropped = note(&out, "its two sides differ and the part is on the bottom");
    assert_eq!(dropped.severity, Severity::Dropped);
    assert!(dropped.message.contains("omitted 1 pin's pad"));
}

#[test]
fn a_turned_part_turns_its_pads() {
    let out = demo();
    let one = pad(&out, "U3", "1").unwrap();
    assert!(is_at(one.at, 10.16, 6.9144), "{:?}", one.at);
    let three = pad(&out, "U3", "3").unwrap();
    assert!(near(three.turn, 90.0) && near(three.size.0, 1.524));
}

#[test]
fn parts_have_a_name_a_place_a_turn_and_a_side() {
    let out = demo();
    let parts: Vec<_> = out
        .board
        .components
        .iter()
        .map(|c| (c.designator.as_str(), c.side, c.rotation_deg))
        .collect();
    assert_eq!(
        parts,
        [
            ("U1", Side::Top, 0.0),
            ("U2", Side::Bottom, 180.0),
            ("U3", Side::Top, 270.0),
            ("R1", Side::Top, 0.0),
        ]
    );
    let u1 = &out.board.components[0];
    assert_eq!(u1.footprint, "demo-part");
    assert!(is_at(u1.at, 5.08, 10.16));
    let r1 = &out.board.components[3];
    assert_eq!(
        r1.properties.get("resistance").map(String::as_str),
        Some("10k")
    );
}

#[test]
fn traces_vias_and_holes_have_their_sizes() {
    let out = demo();
    let tracks: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            } => Some((*layer, *from, *to, *width, net.as_deref())),
            _ => None,
        })
        .collect();
    let [top, bottom] = tracks[..] else {
        panic!("{tracks:?}")
    };
    assert!(top.0 == TOP && near(top.3, 0.6096) && top.4 == Some("SDA"));
    assert!(is_at(top.1, 11.43, 7.62) && is_at(top.2, 14.3933, 7.62));
    assert!(bottom.0 == BOTTOM && near(bottom.3, 2.032) && bottom.4 == Some("SDA"));
    assert!(is_at(bottom.2, 16.51, 7.62));

    let via = out.board.copper.iter().find_map(|item| match item {
        CopperItem::Via {
            at,
            diameter,
            drill,
            net,
            ..
        } => Some((*at, *diameter, *drill, net.clone())),
        _ => None,
    });
    let (at, diameter, drill, net) = via.unwrap();
    assert!(is_at(at, 14.3933, 7.62) && near(diameter, 1.0) && near(drill, 0.4));
    assert_eq!(net.as_deref(), Some("SDA"));

    let hole = out.board.copper.iter().find_map(|item| match item {
        CopperItem::Pad {
            number: None,
            at,
            size_x,
            plated,
            ..
        } => Some((*at, *size_x, *plated)),
        _ => None,
    });
    let (at, size, plated) = hole.unwrap();
    assert!(is_at(at, 2.54, 10.16) && near(size, 3.2) && !plated);
    note(&out, "omitted the ring around 1 hole");
}

#[test]
fn nets_come_from_the_stated_connections() {
    let out = demo();
    let net = |part: &str, pin: &str| pad(&out, part, pin).unwrap().net;
    assert_eq!(net("U1", "2").as_deref(), Some("SDA"));
    assert_eq!(net("U2", "2").as_deref(), Some("SDA"));
    // The part file joins these two inside the part.
    assert_eq!(net("U1", "1").as_deref(), Some("Net-(U1-1)"));
    assert_eq!(net("U1", "3"), net("U1", "1"));
    assert_eq!(net("U2", "1"), None);
    // The net of the fill is not known.
    assert!(!out.board.nets_stated);
    note(&out, "which net a copper fill is on");
}

#[test]
fn a_fill_keeps_its_openings() {
    let out = demo();
    let fill = out.board.copper.iter().find_map(|item| match item {
        CopperItem::Region {
            layer,
            contour,
            holes,
            net,
        } => Some((*layer, contour, holes, net)),
        _ => None,
    });
    let (layer, contour, holes, net) = fill.unwrap();
    assert_eq!((layer, holes.len(), net), (BOTTOM, 1, &None));
    let edge = corners(&contour.segments);
    assert!(is_at(edge[0], 0.8467, 11.8533) && is_at(edge[2], 13.5467, 6.7733));
}

#[test]
fn texts_and_pictures_lie_on_the_silkscreen() {
    let out = demo();
    let [top, low] = &out.board.texts[..] else {
        panic!("{:?}", out.board.texts)
    };
    for (text, content, mirrored) in [(top, "TOP", false), (low, "LOW", true)] {
        assert_eq!((text.content.as_str(), text.mirrored), (content, mirrored));
        assert!(is_at(text.at, 8.1844, 9.8496), "{:?}", text.at);
        assert!(near(text.height, 1.778) && near(text.rotation_deg, 0.0));
        assert_eq!(text.anchor.horizontal, HorizontalAnchor::Center);
    }
    assert_eq!(out.board.layers[low.layer].side, Some(Side::Bottom));
    let area = out.board.graphics.iter().find_map(|item| match item {
        Graphic::Area { layer, contour, .. } => Some((layer, contour)),
        _ => None,
    });
    let (layer, contour) = area.unwrap();
    assert_eq!(out.board.layers[*layer].side, Some(Side::Top));
    assert!(is_at(corners(&contour.segments)[0], 20.32, 12.7));
}

#[test]
fn a_carried_part_shows_its_silkscreen() {
    let out = demo();
    let frames: Vec<_> = out
        .board
        .graphics
        .iter()
        .filter_map(|item| match item {
            Graphic::Path {
                layer,
                contour,
                width,
                owner,
            } => Some((*layer, corners(&contour.segments), *width, owner.as_deref())),
            _ => None,
        })
        .collect();
    assert_eq!(frames.len(), 2, "U1 and U3 are on the top: {frames:?}");
    let (layer, edge, width, owner) = &frames[0];
    assert_eq!(out.board.layers[*layer].side, Some(Side::Top));
    assert_eq!((edge.len(), *owner), (4, Some("U1")));
    assert!(near(*width, 0.2032));
    // The frame starts 5 mil from the corner of the drawing.
    assert!(is_at(edge[0], 5.207, 10.033), "{edge:?}");
}

#[test]
fn whatever_is_left_out_has_a_note() {
    let out = demo();
    for words in [
        "omitted the pads of 1 part: they come from Fritzing's parts library",
        "omitted 1 area that keeps copper out",
        "omitted the silkscreen drawing of 1 part on the bottom",
        "omitted the printed name of 1 part",
        "1 wire belongs to the breadboard or schematic view",
        "states no board thickness",
        "drawn in our own letters",
    ] {
        note(&out, words);
    }
}

#[test]
fn a_sketch_without_its_archive_has_no_pads() {
    let out = read(SKETCH.as_bytes());
    assert_eq!(out.board.components.len(), 4);
    assert!(pad(&out, "U1", "1").is_none());
    note(&out, "omitted the pads of 4 parts");
}

#[test]
fn a_board_with_one_layer_has_copper_on_the_bottom() {
    let sketch = SKETCH.replacen(
        "name=\"layers\" value=\"2\"",
        "name=\"layers\" value=\"1\"",
        1,
    );
    let out = read(&packed(&sketch, PART, DRAWING));
    let one = pad(&out, "U1", "1").unwrap();
    assert!(one.layer == BOTTOM && !one.plated && one.hole.is_some());
    note(&out, "because the board has one copper layer");
    // The trace on the top and pin 3 of U1 and U3 stay where the sketch has them.
    note(
        &out,
        "3 pieces of copper lie on the top, though the sketch says",
    );
}

#[test]
fn an_area_that_keeps_copper_out_has_its_place_and_side() {
    // 18 x 9 units, with the upper left corner at 80, 50.
    let sketch = SKETCH.replacen(
        "<title>Blocker1</title>",
        "<property name=\"width\" value=\"5.08\"/><property name=\"height\" value=\"2.54\"/>\
         <title>Blocker1</title>",
        1,
    );
    let out = read(&packed(&sketch, PART, DRAWING));
    let [area] = &out.board.keepouts[..] else {
        panic!("{:?}", out.board.keepouts)
    };
    assert_eq!((&area.layers[..], area.pours), (&[BOTTOM][..], Some(true)));
    assert_eq!(
        (area.tracks, area.vias, area.pads, area.parts),
        (None, None, None, None)
    );
    let edge = corners(&area.contour.segments);
    assert_eq!(edge.len(), 4);
    assert!(
        is_at(edge[0], 20.0378, 1.1289) && is_at(edge[2], 25.1178, 3.6689),
        "{edge:?}"
    );
    note(&out, "1 area keeps copper fills out");
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("omitted 1 area")));

    // A top area on a bottom layer is on neither.
    let mixed = sketch.replacen("Copper0BlockerModuleID", "Copper1BlockerModuleID", 1);
    let out = read(mixed.as_bytes());
    assert!(out.board.keepouts.is_empty());
    note(
        &out,
        "omitted 1 area that keeps copper out: its layer is unknown",
    );
}

#[test]
fn a_pad_may_be_square_on_the_top_and_round_on_the_bottom() {
    let ring = "cx=\"250\" cy=\"100\" r=\"27.5\" fill=\"none\" stroke=\"#f\" stroke-width=\"20\"";
    let drawing = format!(
        "<svg width=\"0.3in\" height=\"0.2in\" viewBox=\"0 0 300 200\"><g id=\"copper1\">\
         <g id=\"connector1pin\"><rect x=\"222.5\" y=\"72.5\" width=\"55\" height=\"55\" \
         fill=\"none\" stroke=\"#f\" stroke-width=\"20\"/><circle {ring}/></g></g>\
         <g id=\"copper0\"><circle id=\"connector1pin\" {ring}/></g></svg>"
    );
    let out = read(&packed(SKETCH, PART, &drawing));
    let two = pad(&out, "U1", "2").unwrap();
    assert!(is_at(two.at, 11.43, 7.62) && two.plated);
    assert_eq!((two.layer, two.shape), (BOTH, PadShape::Rectangle));
    let bottom = out.board.copper.iter().find_map(|item| match item {
        CopperItem::Pad { bottom, owner, .. } if owner.as_deref() == Some("U1") => *bottom,
        _ => None,
    });
    let (shape, x, y) = bottom.unwrap();
    assert!(shape == PadShape::Round && near(x, 1.905) && near(y, 1.905));
    // Which side is which is not known for a part on the bottom.
    assert!(pad(&out, "U2", "2").is_none());
}

#[test]
fn a_picture_on_copper_is_copper_without_a_net() {
    let sketch = SKETCH.replacen(
        "<pcbView layer=\"silkscreen\"><geometry z=\"4\" x=\"81\"",
        "<pcbView layer=\"copper0\"><geometry z=\"4\" x=\"81\"",
        1,
    );
    let out = read(sketch.as_bytes());
    let regions = out.board.copper.iter().filter(|item| {
        matches!(
            item,
            CopperItem::Region {
                layer: BOTTOM,
                net: None,
                ..
            }
        )
    });
    assert_eq!(regions.count(), 2, "the fill and the picture");
    assert_eq!(out.board.components.len(), 4);
    assert!(out.board.graphics.is_empty());
}

#[test]
fn a_second_file_for_a_part_and_a_long_field_are_counted() {
    let sketch = SKETCH.replacen(
        "value=\"10k\"",
        &format!("value=\"{}\"", "9".repeat(201)),
        1,
    );
    let out = read(&zip(&[
        deflated("a.fz", sketch.as_bytes()),
        deflated("part.demo.fzp", PART.as_bytes()),
        deflated("part.other.fzp", PART.as_bytes()),
        deflated("svg.pcb.demo.svg", DRAWING.as_bytes()),
    ]));
    note(
        &out,
        "omitted 1 part file: another one is for the same kind of part",
    );
    note(&out, "omitted the end of 1 data field of parts");
    let kept = out.board.components[3].properties.get("resistance");
    assert_eq!(kept.map(String::len), Some(200));
}

#[test]
fn a_pad_on_both_sides_without_a_hole_is_two_pads() {
    let drawing = DRAWING.replacen(
        "<circle id=\"connector1pin\" cx=\"250\" cy=\"100\" r=\"27.5\" fill=\"none\"",
        "<circle id=\"connector1pin\" cx=\"250\" cy=\"100\" r=\"27.5\" fill=\"#f7bd13\"",
        1,
    );
    assert_ne!(drawing, DRAWING);
    let out = read(&packed(SKETCH, PART, &drawing));
    let layers: Vec<_> = out
        .board
        .copper
        .iter()
        .enumerate()
        .filter_map(|(i, item)| match item {
            CopperItem::Pad {
                number,
                owner,
                layer,
                ..
            } if number.as_deref() == Some("2") && owner.as_deref() == Some("U1") => {
                Some((*layer, out.board.further_layers.contains(&i)))
            }
            _ => None,
        })
        .collect();
    assert_eq!(layers, [(TOP, false), (BOTTOM, true)]);
}

#[test]
fn a_pad_of_another_shape_is_a_polygon() {
    let drawing = DRAWING.replacen(
        "<rect id=\"connector2pin\" x=\"120\" y=\"20\" width=\"60\" height=\"40\"",
        "<path id=\"connector2pin\" d=\"M120 20H180V60z\"",
        1,
    );
    let out = read(&packed(SKETCH, PART, &drawing));
    let shapes = out.board.copper.iter().find_map(|item| match item {
        CopperItem::PolygonPad { owner, shapes, .. } if owner.as_deref() == Some("U1") => {
            Some(shapes.clone())
        }
        _ => None,
    });
    let shapes = shapes.unwrap();
    assert_eq!((shapes.len(), shapes[0].segments.len()), (1, 3));
}

#[test]
fn a_drawing_without_a_unit_has_no_pads() {
    let drawing = DRAWING.replacen("width=\"0.3in\"", "width=\"30\"", 1);
    let out = read(&packed(SKETCH, PART, &drawing));
    assert!(pad(&out, "U1", "1").is_none());
    let dropped = note(&out, "the drawing's size has no unit that we know");
    assert!(dropped.message.contains("omitted 9 pins' pads"));
}

#[test]
fn a_shaped_board_has_its_curves_and_cutouts() {
    let out = read(SHAPED.as_bytes());
    let edge = corners(&out.board.outline.outer.segments);
    let high = edge
        .iter()
        .fold((0.0_f64, 0.0_f64), |(x, y), p| (x.max(p.x), y.max(p.y)));
    assert!(near(high.0, 20.0) && near(high.1, 10.0));
    assert!(edge.len() > 40);
    let cutout = corners(&out.board.outline.cutouts[0].segments);
    assert_eq!(cutout.len(), 4);
    for (x, y) in [(10.0, 3.0), (15.0, 3.0), (15.0, 7.0), (10.0, 7.0)] {
        assert!(cutout.iter().any(|p| is_at(*p, x, y)), "{cutout:?}");
    }
    assert!(matches!(
        out.board.copper[..],
        [CopperItem::Track { layer: BOTTOM, from, to, .. }]
            if is_at(from, 5.08, 7.46) && is_at(to, 7.62, 4.92)
    ));
    note(&out, "read as cut out of the board");
    note(&out, "omitted 1 shape in a board's drawing");
    // Nothing on this board is on a net that the sketch does not tell.
    assert!(out.board.nets_stated);
    note(&out, "curves in the outline");
}

#[test]
fn sketches_are_known_by_their_contents() {
    let fzz = packed(SKETCH, PART, DRAWING);
    let is = |bytes: &[u8], ext: Option<&str>| Fritzing.detect(bytes, ext);
    assert_eq!(is(&fzz, None), Detection::Yes);
    assert_eq!(is(SKETCH.as_bytes(), None), Detection::Yes);
    assert_eq!(is(SHAPED.as_bytes(), Some("xml")), Detection::Yes);
    // A part file or a drawing alone is not a sketch.
    assert_eq!(is(PART.as_bytes(), Some("fzp")), Detection::No);
    assert_eq!(is(DRAWING.as_bytes(), Some("svg")), Detection::No);
    let other = common::zip(&[common::stored("board.gbr", b"G04*")]);
    assert_eq!(is(&other, Some("zip")), Detection::No);
    assert_eq!(is(&other, Some("fzz")), Detection::Yes);
    assert_eq!(is(b"", Some("fz")), Detection::MaybeByName);
}
