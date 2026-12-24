//! Against KiCad 10.0.8's measured boundaries of our CC0 font probe.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
use super::super::{spatial, step_outline, Geometry, MIN_CIRCLE_SIDES};
use super::*;
use board_model::InputFormat;
use board_text::{embedded_face, outline};
use geo::{Coord, LineString, MultiPolygon, Polygon};

fn distance(p: Coord, a: Coord, b: Coord) -> f64 {
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx * dx + dy * dy;
    let t = if length > 0.0 {
        ((p.x - a.x) * dx + (p.y - a.y) * dy) / length
    } else {
        0.0
    }
    .clamp(0.0, 1.0);
    (p.x - a.x - t * dx).hypot(p.y - a.y - t * dy)
}
fn deviation(a: &[(Coord, Coord)], b: &[(Coord, Coord)]) -> f64 {
    a.iter()
        .flat_map(|&(p, q)| {
            [
                p,
                Coord {
                    x: (p.x + q.x) / 2.0,
                    y: (p.y + q.y) / 2.0,
                },
                q,
            ]
        })
        .map(|p| {
            b.iter()
                .map(|&(x, y)| distance(p, x, y))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}
#[test]
fn font_probe_effective_and_step_boundaries() {
    let board = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/embedded-font-probe.kicad_pcb"
        ))
        .unwrap();
    let measured: serde_json::Value = serde_json::from_str(include_str!(
        "../../../kicad-pcb/tests/boards/embedded-font-probe-effective.json"
    ))
    .unwrap();
    let rows = measured["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 105);
    let step: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/data/fonts/embedded-font-probe-step.json"
    ))
    .unwrap();
    let geometry = Geometry {
        chord: 0.00005,
        min_sides: MIN_CIRCLE_SIDES,
        pad_sides: MIN_CIRCLE_SIDES,
    };
    let mut step_worst = 0.0f64;
    let mut worst = 0.0f64;
    let mut failures = Vec::new();
    let mut checked = 0;
    for row in rows {
        checked += 1;
        let x = row["at"][0].as_f64().unwrap() / 1e6;
        let y = -row["at"][1].as_f64().unwrap() / 1e6;
        let text = board
            .board
            .texts
            .iter()
            .find(|t| (t.at.x - x).abs() < 1e-8 && (t.at.y - y).abs() < 1e-8)
            .unwrap();
        let font = embedded_face(&board.fonts, text).unwrap();
        let drawn = outline(text, &font.data, 100000).ok().flatten().unwrap();
        assert_eq!((drawn.failed, drawn.over_budget), (0, 0));
        let ours: Vec<_> = drawn
            .areas
            .iter()
            .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()))
            .flat_map(|r| r.0.windows(2).map(|w| (w[0], w[1])))
            .collect();
        let point = |p: &serde_json::Value| Coord {
            x: p[0].as_f64().unwrap() / 1e6,
            y: -p[1].as_f64().unwrap() / 1e6,
        };
        let theirs: Vec<_> = row["edges"]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| (point(&e[0]), point(&e[1])))
            .collect();
        let error = deviation(&ours, &theirs).max(deviation(&theirs, &ours));
        worst = worst.max(error);
        if error > 0.001 {
            failures.push(format!(
                "{} {} {:?}: {error:.9} mm",
                text.content, text.height, text.font
            ));
        }
        let written = step_outline::font_outline(
            &spatial::union(&MultiPolygon::new(drawn.areas)),
            false,
            &MultiPolygon::new(Vec::new()),
            &geometry,
        );
        let written: Vec<_> = written
            .0
            .iter()
            .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()))
            .flat_map(|r| r.0.windows(2).map(|w| (w[0], w[1])))
            .collect();
        let reference = &step.as_array().unwrap()[checked - 1];
        assert_eq!(reference["at"][0].as_f64().unwrap(), x);
        assert_eq!(reference["at"][1].as_f64().unwrap(), -y);
        let reference: Vec<_> = reference["step_rings"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|r| {
                r.as_array().unwrap().windows(2).map(|w| {
                    let coord = |p: &serde_json::Value| Coord {
                        x: p[0].as_f64().unwrap(),
                        y: p[1].as_f64().unwrap(),
                    };
                    (coord(&w[0]), coord(&w[1]))
                })
            })
            .collect();
        let error = deviation(&written, &reference).max(deviation(&reference, &written));
        step_worst = step_worst.max(error);
        if error > 0.001 {
            failures.push(format!(
                "STEP {} {} {:?}: {error:.9} mm",
                text.content, text.height, text.font
            ));
        }
    }
    assert_eq!(checked, 105);
    println!("105 effective boundaries: worst {worst:.9} mm; STEP worst {step_worst:.9} mm");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn exact_embedded_italic_precedes_synthesis() {
    let read = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/embedded-font-probe.kicad_pcb"
        ))
        .unwrap();
    let text = read
        .board
        .texts
        .iter()
        .find(|t| matches!(t.font, TextFont::TrueType { italic: true, .. }))
        .unwrap();
    let upright = embedded_face(&read.fonts, text).unwrap().clone();
    assert!(!upright.bold && !upright.italic);
    let mut italic = upright.clone();
    italic.italic = true;
    let fonts = vec![upright, italic];
    assert!(embedded_face(&fonts, text).unwrap().italic);
}

#[test]
fn full_embedded_font_text_row_keeps_its_step_boundary_and_area() {
    use geo::Area;
    let read = kicad_pcb::KiCad
        .read(include_bytes!(
            "../../../kicad-pcb/tests/boards/embedded-font.kicad_pcb"
        ))
        .unwrap();
    let (overlays, _) = super::super::overlays(
        &read.board,
        &read.fonts,
        read.board.thickness.unwrap(),
        "Board",
        super::super::Copper::Outer,
    );
    let ring = |value: &serde_json::Value| {
        LineString::from(
            value
                .as_array()
                .unwrap()
                .iter()
                .map(|p| Coord {
                    x: p[0].as_f64().unwrap(),
                    y: p[1].as_f64().unwrap(),
                })
                .collect::<Vec<_>>(),
        )
    };
    let ours = MultiPolygon::new(
        overlays
            .iter()
            .filter(|o| o["kind"] == "silkscreen" && o["side"] == "top")
            .flat_map(|o| o["areas"].as_array().unwrap())
            .map(|a| {
                Polygon::new(
                    ring(&a["outer"]),
                    a["holes"].as_array().unwrap().iter().map(&ring).collect(),
                )
            })
            .collect(),
    );
    let reference: serde_json::Value = serde_json::from_str(include_str!(
        "../../tests/data/fonts/embedded-font-step.json"
    ))
    .unwrap();
    let reference = MultiPolygon::new(
        reference
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                let rings = p.as_array().unwrap();
                Polygon::new(ring(&rings[0]), rings[1..].iter().map(&ring).collect())
            })
            .collect(),
    );
    let edges = |shape: &MultiPolygon| {
        shape
            .0
            .iter()
            .flat_map(|p| std::iter::once(p.exterior()).chain(p.interiors()))
            .flat_map(|r| r.0.windows(2).map(|w| (w[0], w[1])))
            .collect::<Vec<_>>()
    };
    let (a, b) = (edges(&ours), edges(&reference));
    let error = deviation(&a, &b).max(deviation(&b, &a));
    let area_error = (ours.unsigned_area() / reference.unsigned_area() - 1.0).abs();
    println!(
        "full embedded-font row: boundary {error:.9} mm; area {:.6}%",
        area_error * 100.0
    );
    // Original layer-harness limits, unchanged from the passing embedded-font row.
    assert!(error <= 0.01, "boundary {error}");
    assert!(area_error <= 0.005, "area {area_error}");
}
