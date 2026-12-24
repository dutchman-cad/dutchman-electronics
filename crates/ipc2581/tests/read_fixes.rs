//! Shapes, slots, outlines, and mask drawings that must not be changed or lost without a note,
//! each written into one of our own CC0 exports.
#![allow(clippy::unwrap_used)]

use board_model::{CopperItem, Graphic, Hole, InputFormat, ReadOutcome};
use ipc2581::Ipc2581;

const FAB: &str = include_str!("cases/k10-fab-cases.xml");
const EMPTY: &str = include_str!("boards/k10-empty-outline.xml");
const VIA: &str = include_str!("boards/k10-one-track-arc-via.xml");
/// A 2 x 2 square around (120, -110).
const SQUARE: &str = "<Polygon><PolyBegin x=\"119\" y=\"-111\"/>\
    <PolyStepSegment x=\"121\" y=\"-111\"/><PolyStepSegment x=\"121\" y=\"-109\"/>\
    <PolyStepSegment x=\"119\" y=\"-109\"/><PolyStepSegment x=\"119\" y=\"-111\"/></Polygon>";

fn read(xml: &str) -> ReadOutcome {
    Ipc2581.read(xml.as_bytes()).unwrap()
}

/// `text` put right after the first `mark` of the export.
fn after(source: &str, mark: &str, text: &str) -> String {
    let at = source.find(mark).unwrap() + mark.len();
    format!("{}{text}{}", &source[..at], &source[at..])
}

/// `text` put right before the first `mark` of the export.
fn before(source: &str, mark: &str, text: &str) -> String {
    let at = source.find(mark).unwrap();
    format!("{}{text}{}", &source[..at], &source[at..])
}

/// The empty board with one set of `features` on `layer`.
fn drawn(source: &str, layer: &str, features: &str) -> String {
    let feature = format!(
        "<LayerFeature layerRef=\"{layer}\"><Set net=\"A\"><Features>{features}</Features></Set>\
         </LayerFeature>"
    );
    before(source, "<LayerFeature layerRef=\"Edge.Cuts\">", &feature)
}

fn says(out: &ReadOutcome, text: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(text))
}

#[test]
fn a_dictionary_shape_with_a_cutout_is_left_out_whole() {
    let inner = SQUARE.replace("Polygon", "Cutout");
    let entry = format!(
        "<EntryUser id=\"CUT\"><UserSpecial><Contour>{SQUARE}{inner}</Contour></UserSpecial>\
         </EntryUser>"
    );
    let xml = after(EMPTY, "<DictionaryUser units=\"MILLIMETER\">", &entry);
    let out = read(&drawn(
        &xml,
        "F.Silkscreen",
        "<UserPrimitiveRef id=\"CUT\"/>",
    ));
    assert!(out.board.graphics.is_empty(), "{:?}", out.board.graphics);
    assert!(says(&out, "1 dictionary shapes with a cutout omitted"));
    assert!(says(&out, "1 drawn user shapes of a kind not read omitted"));
}

/// How many pads have a slot for a hole.
fn slot_pads(out: &ReadOutcome) -> usize {
    out.board
        .copper
        .iter()
        .filter(|c| {
            matches!(
                c,
                CopperItem::Pad {
                    hole: Some(Hole::Slot { .. }),
                    ..
                }
            )
        })
        .count()
}

/// A plated slot `width` by `height` at (150, -150), away from the board's own.
fn slot(width: &str, height: &str) -> String {
    format!(
        "<Set><SlotCavity name=\"S\" platingStatus=\"PLATED\"><Location x=\"150\" y=\"-150\"/>\
         <Oval width=\"{width}\" height=\"{height}\"/></SlotCavity></Set>"
    )
}

fn with_slots(source: &str, sets: &str) -> String {
    after(source, "<LayerFeature layerRef=\"F.Cu_B.Cu_1\">", sets)
}

#[test]
fn a_slot_without_a_place_or_on_another_is_counted() {
    let whole = slot_pads(&read(FAB));
    let nowhere = slot("2", "1").replace("<Location x=\"150\" y=\"-150\"/>", "");
    let out = read(&with_slots(FAB, &nowhere));
    assert_eq!(slot_pads(&out), whole);
    assert!(says(&out, "1 slot cavities that cannot be read"));

    let crossed = slot("2", "1") + &slot("1", "2");
    let out = read(&with_slots(FAB, &crossed));
    assert_eq!(slot_pads(&out), whole + 1);
    assert!(says(&out, "1 slot cavities at the center of another one"));
}

#[test]
fn a_slot_stays_when_the_pad_at_its_place_has_a_shape_not_read() {
    let whole = slot_pads(&read(FAB));
    let xml = after(
        FAB,
        "<DictionaryStandard units=\"MILLIMETER\">",
        "<EntryStandard id=\"ODD\"><Donut/></EntryStandard>",
    );
    let pad = "<Set><Pad padstackDefRef=\"PADSTACK_1\"><Location x=\"150\" y=\"-150\"/>\
               <StandardPrimitiveRef id=\"ODD\"/></Pad></Set>";
    let xml = after(&xml, "<LayerFeature layerRef=\"F.Cu\">", pad);
    let out = read(&with_slots(&xml, &slot("2", "1")));
    assert_eq!(slot_pads(&out), whole + 1);
    assert!(says(&out, "unsupported pad shape (ODD)"));
}

#[test]
fn a_stroke_around_a_filled_pad_shape_is_counted() {
    let stroke = SQUARE.replace(
        "</Polygon>",
        "<LineDesc lineWidth=\"0.2\" lineEnd=\"ROUND\"/><FillDesc fillProperty=\"HOLLOW\"/></Polygon>",
    );
    let entry = format!(
        "<EntryUser id=\"BOTH\"><UserSpecial><Contour>{SQUARE}</Contour><Contour>{stroke}\
         </Contour></UserSpecial></EntryUser>"
    );
    let xml = after(FAB, "<DictionaryUser units=\"MILLIMETER\">", &entry);
    let pad = "<Set><Pad padstackDefRef=\"PADSTACK_1\"><Location x=\"150\" y=\"-150\"/>\
               <UserPrimitiveRef id=\"BOTH\"/></Pad></Set>";
    let out = read(&after(&xml, "<LayerFeature layerRef=\"F.Cu\">", pad));
    assert!(says(&out, "1 strokes around filled pad shapes"));
}

#[test]
fn another_pad_xform_setting_is_counted() {
    let xml = FAB.replace(
        "<Xform rotation=\"30.0\"/>",
        "<Xform rotation=\"30.0\" shear=\"1\"/>",
    );
    assert_ne!(xml, FAB);
    assert!(says(
        &read(&xml),
        "pad Xform settings other than rotation and mirror"
    ));
}

/// A filled outline on top copper with `more` after its polygon.
fn outline(more: &str) -> ReadOutcome {
    let features = format!("<UserSpecial><Outline>{SQUARE}{more}</Outline></UserSpecial>");
    read(&drawn(EMPTY, "F.Cu", &features))
}

fn areas(out: &ReadOutcome) -> usize {
    out.board
        .graphics
        .iter()
        .filter(|g| matches!(g, Graphic::Area { .. }))
        .count()
}

#[test]
fn an_outline_on_copper_is_read_and_says_what_it_loses() {
    let filled = outline("");
    assert_eq!(areas(&filled), 1);
    assert!(says(&filled, "1 nets of drawn outlines and polylines"));
    assert!(!says(&filled, "copper features"), "{:?}", filled.notes);

    let inline = outline("<LineDesc lineWidth=\"0.2\" lineEnd=\"ROUND\"/>");
    assert_eq!(areas(&inline), 1);
    assert!(says(&inline, "1 line descriptions written inside"));

    let hollow = outline("<FillDesc fillProperty=\"HOLLOW\"/>");
    assert_eq!(areas(&hollow), 0);
    assert!(says(&hollow, "1 hollow outlines without a width"));
    assert!(!says(&hollow, "copper features"), "{:?}", hollow.notes);
}

#[test]
fn a_mask_area_over_a_via_takes_back_that_it_is_tented() {
    let tented = |out: &ReadOutcome| {
        out.board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Via { tented, .. } => Some(*tented),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(tented(&read(VIA)), [[Some(true), Some(true)]]);
    // The via is at (140, -120).
    let area = SQUARE
        .replace("119", "139")
        .replace("121", "141")
        .replace("-111", "-121")
        .replace("-109", "-119");
    let feature = format!(
        "<LayerFeature layerRef=\"F.Mask\"><Set><Features><Contour>{area}</Contour></Features>\
         </Set></LayerFeature>"
    );
    let out = read(&before(VIA, "<LayerFeature layerRef=\"F.Cu\">", &feature));
    assert_eq!(tented(&out), [[None, Some(true)]]);
    assert!(says(&out, "1 via tenting side(s) omitted"));
}
