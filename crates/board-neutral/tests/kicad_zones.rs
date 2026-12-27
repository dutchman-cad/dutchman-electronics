//! A KiCad board keeps its zones: what `k10-zone-settings` states is in the document, and a
//! KiCad board written from it states it again. The numbers are in the board's README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{Board, InputFormat, PadZone, Pour, PourSettings, ReadOutcome};
use board_neutral::convert_read;
use dutchman_board_core::Budget;
use dutchman_board_model::{validate, Document, FillStyle, ThermalMode, Zone};

const BOARD: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/k10-zone-settings.kicad_pcb");
const LAYERED: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/k10-zone-layers.kicad_pcb");
const HATCHED: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/k10-feature-sweep.kicad_pcb");
const IDS: &[u8] = include_bytes!("../../kicad-pcb/tests/boards/k10-zone-ids.kicad_pcb");

fn converted(read: &ReadOutcome) -> Document {
    let doc = convert_read(read).unwrap();
    let findings = validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    doc
}

fn written(doc: &Document) -> String {
    let written = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
    String::from_utf8(written.bytes).unwrap()
}

fn round_trip(bytes: &[u8]) -> (ReadOutcome, String, ReadOutcome) {
    let source = kicad_pcb::KiCad.read(bytes).unwrap();
    let text = written(&converted(&source));
    let back = kicad_pcb::KiCad.read(text.as_bytes()).unwrap();
    (source, text, back)
}

fn zone<'a>(doc: &'a Document, name: &str) -> &'a Zone {
    doc.boards["board"]
        .zones
        .values()
        .find(|z| z.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no zone {name}"))
}

/// The pours of a board with their settings, by name and one layer, so that we compare a zone on
/// two layers layer by layer.
fn pours(board: &Board) -> Vec<(String, String, Pour, PourSettings)> {
    let mut out = Vec::new();
    for (i, pour) in board.pours.iter().enumerate() {
        let settings = board.zone_settings.pours[&i].clone();
        for &layer in &pour.layers {
            let name = settings.name.clone().unwrap_or_default();
            let layer = board.layers[layer].name.clone();
            out.push((name, layer, pour.clone(), settings.clone()));
        }
    }
    out.sort_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    out
}

fn pads(board: &Board) -> Vec<String> {
    let mut out: Vec<String> = board
        .zone_settings
        .pads
        .iter()
        .map(|(&i, zone): (&usize, &PadZone)| {
            format!("{:?} {zone:?}", board.copper[i].pad_number())
        })
        .collect();
    out.sort();
    out
}

#[test]
fn the_document_states_the_zones() {
    let source = kicad_pcb::KiCad.read(BOARD).unwrap();
    let doc = converted(&source);
    assert_eq!(doc.boards["board"].zones.len(), 6);

    let plane = zone(&doc, "plane");
    assert_eq!((plane.priority, plane.locked), (Some(3), Some(true)));
    assert_eq!((plane.clearance, plane.min_width), (Some(0.3), Some(0.2)));
    let thermal = plane.thermal.as_ref().unwrap();
    assert_eq!(thermal.mode, ThermalMode::Solid);
    assert_eq!((thermal.gap, thermal.spoke_width), (Some(0.4), Some(0.35)));
    let islands = plane.island_removal.as_ref().unwrap();
    assert_eq!((islands.enabled, islands.min_area), (true, Some(5.0)));
    assert_eq!(plane.fill_style, Some(FillStyle::Solid));
    assert!(plane.fill.is_some());

    assert!(zone(&doc, "unfilled").fill.is_none());
    assert_eq!(zone(&doc, "holed").boundary[0].holes.len(), 1);
    assert!(doc
        .notes
        .iter()
        .any(|n| n.code == "source.unsupported_dropped"
            && n.message.contains("relieve only pads with a hole")));
}

#[test]
fn zones_without_copper_are_written_unfilled() {
    let board = include_bytes!("../../kicad-pcb/tests/boards/k10-zone-unfilled.kicad_pcb");
    let (source, text, back) = round_trip(board);
    // "never", "noroom", and "never both" without a fill. "partly" is one zone saved as filled,
    // though KiCad left nothing on one of its layers.
    assert_eq!(text.matches("(fill (thermal_gap").count(), 3);
    assert_eq!(text.matches("(fill yes (thermal_gap").count(), 2);
    assert_eq!(pours(&source.board).len(), pours(&back.board).len());
}

#[test]
fn a_written_board_states_the_zones_again() {
    let (source, text, back) = round_trip(BOARD);
    let (want, got) = (pours(&source.board), pours(&back.board));
    // Six zones are kept, one of them on two layers: the one that relieves only through holes
    // stays copper.
    assert_eq!(want.len(), 7);
    assert_eq!(got.len(), want.len());
    for ((name, layer, a, s), (other, side, b, t)) in want.iter().zip(&got) {
        assert_eq!((name, layer), (other, side));
        assert_eq!(
            (&a.net, a.clearance, a.thermal, a.min_width, a.islands),
            (&b.net, b.clearance, b.thermal, b.min_width, b.islands),
            "{name} {layer}"
        );
        assert_eq!((a.priority, s.locked), (b.priority, t.locked), "{name}");
        assert_eq!(
            (s.thermal_gap, s.spoke_width),
            (t.thermal_gap, t.spoke_width)
        );
        // A zone written once for each layer has an ID for each, alike but for its end. A
        // teardrop comes back as an ordinary zone.
        let start = |own: &std::collections::BTreeMap<String, String>| {
            own.get("kicad.uuid")
                .and_then(|id| id.get(..34))
                .map(str::to_string)
        };
        assert_eq!(start(&s.own), start(&t.own), "{name}");
        let others = |own: &std::collections::BTreeMap<String, String>| {
            let mut own = own.clone();
            own.remove("kicad.uuid");
            own.remove("kicad.teardrop");
            own
        };
        assert_eq!(others(&s.own), others(&t.own), "{name}");
        // The teardrop of this board has no ID.
        let teardrop = s.own.contains_key("kicad.teardrop");
        assert_eq!(start(&t.own).is_none(), teardrop, "{name}");
        assert!(!t.own.contains_key("kicad.teardrop"), "{name}");
        assert_eq!(s.holes.len(), t.holes.len(), "{name}");
        assert_eq!(a.outline.segments.len(), b.outline.segments.len(), "{name}");
        assert_eq!(a.copper.is_empty(), b.copper.is_empty(), "{name}");
    }
    assert_eq!(pads(&source.board), pads(&back.board));
    // Never filled: KiCad's `fill` without `yes`, once.
    assert_eq!(text.matches("(fill (thermal_gap").count(), 1);
    // A zone's own settings decide what its pads get, so none is written as joined by no zone
    // beyond the two that the board states.
    assert_eq!(text.matches("(zone_connect 0)").count(), 2);
}

/// The zones and rule areas of a written board, each as its own text.
fn zone_forms(text: &str) -> Vec<&str> {
    text.split("\n(zone ").skip(1).map(until_closed).collect()
}

/// The text up to the parenthesis that closes the form it stands in.
fn until_closed(rest: &str) -> &str {
    let (mut open, mut quoted, mut escaped) = (0_usize, false, false);
    for (at, c) in rest.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '(' if !quoted => open += 1,
            ')' if !quoted => match open.checked_sub(1) {
                Some(left) => open = left,
                None => return &rest[..at],
            },
            _ => {}
        }
    }
    panic!("a form that never closes: {rest}")
}

#[test]
fn a_zone_and_a_rule_area_on_two_layers_stay_one_each() {
    let (source, text, back) = round_trip(LAYERED);
    assert_eq!(text.matches("(zone ").count(), 4, "{text}");
    let both = "(net \"GND\") (layers \"F.Cu\" \"B.Cu\") (name \"both\")";
    let zone = zone_forms(&text)
        .into_iter()
        .find(|z| z.starts_with(both))
        .unwrap_or_else(|| panic!("{text}"));
    for layer in ["F.Cu", "B.Cu"] {
        let fill = format!("(filled_polygon (layer \"{layer}\")");
        assert_eq!(zone.matches(&fill).count(), 1, "{zone}");
    }
    assert_eq!(
        text.matches("(zone (layers \"F.Cu\" \"B.Cu\") (name \"area\") (hatch edge 0.5) (keepout ")
            .count(),
        1,
        "{text}"
    );
    assert_eq!(pours(&source.board).len(), pours(&back.board).len());
    let names = |read: &ReadOutcome| {
        let keepouts = read.board.keepouts.iter();
        keepouts.map(|k| k.name.clone()).collect::<Vec<_>>()
    };
    assert_eq!(names(&source), [Some("area".to_string())]);
    assert_eq!(names(&source), names(&back));

    // Written and read a second time, the zones are the same.
    let (_, again, _) = round_trip(text.as_bytes());
    let (_, third, _) = round_trip(again.as_bytes());
    assert_eq!(zone_forms(&again).len(), 4);
    assert_eq!(zone_forms(&again), zone_forms(&third));
}

/// A board with one zone that was saved without a fill, through these corners.
fn unfilled(corners: &str) -> String {
    format!(
        "(kicad_pcb (version 20260206) (generator \"t\") (general (thickness 1.6))
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))
         (gr_rect (start 0 0) (end 40 40) (stroke (width 0.1) (type solid)) (fill no)
          (layer \"Edge.Cuts\"))
         (zone (net \"A\") (layer \"F.Cu\") (name \"Z1\") (hatch edge 0.5)
          (connect_pads (clearance 0.2)) (min_thickness 0.2) (filled_areas_thickness no)
          (fill (thermal_gap 0.5) (thermal_bridge_width 0.5)) (polygon (pts {corners}))))"
    )
}

#[test]
fn an_unfilled_zone_that_crosses_itself_keeps_its_zone() {
    let text = unfilled("(xy 5 5) (xy 20 20) (xy 20 5) (xy 5 20)");
    let (source, text, _) = round_trip(text.as_bytes());
    let doc = converted(&source);
    let zone = zone(&doc, "Z1");
    // Two triangles that meet at (12.5, 12.5), each 15 mm by 7.5 mm / 2.
    let area = |r: &dutchman_board_model::Region| {
        dutchman_board_model::signed_area(&dutchman_board_model::sample_path(&r.outer, 8))
    };
    assert_eq!(zone.boundary.len(), 2);
    assert!(zone
        .boundary
        .iter()
        .all(|r| (area(r) - 56.25).abs() < 0.001));
    assert_eq!(zone.clearance, Some(0.2));
    assert!(zone.fill.is_none());
    assert!(text.contains("(zone "), "{text}");
    let says = |words: &str| doc.notes.iter().any(|n| n.message.contains(words));
    assert!(says("taken apart into 2 contour(s)"));
    assert!(!says("plain shapes"));
}

#[test]
fn an_unfilled_zone_without_a_clear_outline_is_left_out_with_its_reason() {
    // Twice around the square from (20, 20) to (25, 25), so the fill rules disagree there.
    let text = unfilled(
        "(xy 10 10) (xy 30 10) (xy 30 25) (xy 20 25) (xy 20 20) (xy 25 20) (xy 25 30) (xy 10 30)",
    );
    let doc = converted(&kicad_pcb::KiCad.read(text.as_bytes()).unwrap());
    assert!(doc.boards["board"].zones.is_empty());
    let says = |words: &str| doc.notes.iter().any(|n| n.message.contains(words));
    assert!(says("This copper pour was left out"));
    assert!(says("no copper of it is left"));
    assert!(!says("plain shapes"));
}

#[test]
fn a_hatched_zone_stays_a_hatched_zone() {
    let (source, _, back) = round_trip(HATCHED);
    let hatches = |board: &Board| {
        board
            .zone_settings
            .pours
            .values()
            .filter(|s| s.hatch.is_some())
            .map(|s| (s.hatch, s.own.clone()))
            .collect::<Vec<_>>()
    };
    let want = hatches(&source.board);
    assert_eq!(want.len(), 1);
    assert_eq!(want[0].0, Some([0.5, 1.0, 45.0]));
    assert_eq!(hatches(&back.board), want);
}

#[test]
fn an_attribute_that_kicad_does_not_save_is_not_written() {
    let source = kicad_pcb::KiCad.read(BOARD).unwrap();
    let mut doc = converted(&source);
    let board = doc.boards.get_mut("board").unwrap();
    for zone in board.zones.values_mut() {
        zone.attributes
            .insert("kicad.smoothing".into(), "fillet) (net \"A\"".into());
    }
    assert!(!written(&doc).contains("fillet)"));
}

#[test]
fn a_written_zone_keeps_its_id() {
    // KiCad's refill gives the area that two zones of one priority share by their IDs.
    let (_, text, back) = round_trip(IDS);
    for id in [
        "ffffffff-ffff-4fff-8fff-fffffffffff1",
        "11111111-1111-4111-8111-111111111111",
    ] {
        assert_eq!(text.matches(&format!("(uuid \"{id}\")")).count(), 1, "{id}");
    }
    let ids: Vec<_> = pours(&back.board)
        .into_iter()
        .map(|(name, _, _, settings)| (name, settings.own.get("kicad.uuid").cloned()))
        .collect();
    assert_eq!(
        ids,
        [
            (
                "A".to_string(),
                Some("ffffffff-ffff-4fff-8fff-fffffffffff1".to_string())
            ),
            (
                "B".to_string(),
                Some("11111111-1111-4111-8111-111111111111".to_string())
            ),
        ]
    );
}

#[test]
fn a_teardrop_is_written_as_an_ordinary_zone() {
    let (source, text, _) = round_trip(BOARD);
    let teardrops = source
        .board
        .zone_settings
        .pours
        .values()
        .filter(|s| s.own.contains_key("kicad.teardrop"));
    assert_eq!(teardrops.count(), 1);
    assert!(!text.contains("(teardrop"));
}
