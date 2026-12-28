#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! We keep saved fill geometry even when zone boundaries overlap or priorities change.
//! These synthetic contours use the saved polygon form of our CC0 zone fixtures.

use board_model::InputFormat;
use kicad_pcb::KiCad;

const HEAD: &str = r#"(kicad_pcb (version 20241229) (generator "pcbnew")
  (general (thickness 1.6))
  (layers (0 "F.Cu" signal) (2 "B.Cu" signal))
"#;

fn region_area(c: &board_model::CopperItem) -> Option<(Option<String>, f64)> {
    let ring = |contour: &board_model::Contour| {
        contour
            .segments
            .iter()
            .map(|s| match s {
                board_model::Segment::Line { from, to } => (from.x * to.y - to.x * from.y) / 2.0,
                // No arc is expected: NaN fails the area checks.
                _ => f64::NAN,
            })
            .sum::<f64>()
            .abs()
    };
    match c {
        board_model::CopperItem::Region {
            contour,
            holes,
            net,
            ..
        } => Some((
            net.clone(),
            ring(contour) - holes.iter().map(ring).sum::<f64>(),
        )),
        _ => None,
    }
}

#[test]
fn overlapping_pours_keep_the_fill_the_file_saved_for_each() {
    // We write two overlapping 10 mm zone boundaries and two nonoverlapping saved fills:
    // a 100 mm2 square and a 75 mm2 L. We test preservation of those saved fills,
    // not a refill or a claim about how KiCad chooses priority.
    let text = format!(
        "{HEAD}(net 0 \"\") (net 1 \"GND\") (net 2 \"VCC\")\n\
         (zone (net 1) (net_name \"GND\") (layer \"F.Cu\") (priority 1)\n\
           (polygon (pts (xy 0 0) (xy 10 0) (xy 10 10) (xy 0 10)))\n\
           (filled_polygon (layer \"F.Cu\") (pts (xy 0 0) (xy 10 0) (xy 10 10) (xy 0 10))))\n\
         (zone (net 2) (net_name \"VCC\") (layer \"F.Cu\")\n\
           (polygon (pts (xy 5 5) (xy 15 5) (xy 15 15) (xy 5 15)))\n\
           (filled_polygon (layer \"F.Cu\") (pts (xy 10 5) (xy 15 5) (xy 15 15) (xy 5 15) (xy 5 10) (xy 10 10))))\n)"
    );
    let first = text.find("(zone (net 1)").unwrap();
    let second = text.find("(zone (net 2)").unwrap();
    let reversed = format!(
        "{}{}{})",
        &text[..first],
        &text[second..text.len() - 1],
        &text[first..second]
    );
    for text in [&text, &reversed] {
        for text in [text.clone(), text.replace("(priority 1)", "(priority 0)")] {
            let o = KiCad.read(text.as_bytes()).unwrap();
            let mut areas: Vec<_> = o.board.copper.iter().filter_map(region_area).collect();
            areas.sort_by(|a, b| a.0.cmp(&b.0));
            assert_eq!(areas.len(), 2);
            assert_eq!(areas[0].0.as_deref(), Some("GND"));
            assert!((areas[0].1 - 100.0).abs() < 0.001);
            assert_eq!(areas[1].0.as_deref(), Some("VCC"));
            assert!((areas[1].1 - 75.0).abs() < 0.001);
            assert!((areas[0].1 + areas[1].1 - 175.0).abs() < 0.001);
        }
    }
}
