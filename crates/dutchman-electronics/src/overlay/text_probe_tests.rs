//! Against KiCad 10.0.8's measured boundaries of our CC0 font probe.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
use super::*;
use board_model::InputFormat;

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
fn regular_and_bold_font_probes_match_kicads_effective_boundaries() {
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
    let mut worst = 0.0f64;
    let mut failures = Vec::new();
    let mut checked = 0;
    for row in rows {
        // Retain the 35 italic measurements, but do not assign an unverified face to them.
        if row["italic"].as_bool().unwrap() {
            continue;
        }
        checked += 1;
        let x = row["at"][0].as_f64().unwrap() / 1e6;
        let y = -row["at"][1].as_f64().unwrap() / 1e6;
        let text = board
            .board
            .texts
            .iter()
            .find(|t| (t.at.x - x).abs() < 1e-8 && (t.at.y - y).abs() < 1e-8)
            .unwrap();
        let font = board.fonts.iter().find(|f| f.serves(&text.font)).unwrap();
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
    }
    assert_eq!(checked, 70);
    println!("70 regular/bold probe boundaries: worst {worst:.9} mm");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
