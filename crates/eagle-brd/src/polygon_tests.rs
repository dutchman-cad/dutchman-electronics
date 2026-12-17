//! Outline evidence comes from saved XML, independently of the fill solver.
use super::*;
use quick_xml::events::Event;

fn compare_saved_outlines(bytes: &[u8]) -> usize {
    let mut reader = quick_xml::Reader::from_reader(bytes);
    let mut in_signal = false;
    let mut polygon = None;
    let mut vertices = Vec::new();
    let mut count = 0;
    loop {
        match reader.read_event().unwrap() {
            Event::Start(e) | Event::Empty(e) => {
                let attrs: Attrs = e
                    .attributes()
                    .map(|a| {
                        let a = a.unwrap();
                        (
                            String::from_utf8(a.key.as_ref().to_vec()).unwrap(),
                            a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                .unwrap()
                                .into_owned(),
                        )
                    })
                    .collect();
                match e.name().as_ref() {
                    b"signal" => in_signal = true,
                    b"polygon" if in_signal => {
                        polygon = Some(attrs);
                        vertices.clear();
                    }
                    b"vertex" if polygon.is_some() => vertices.push(attrs),
                    _ => {}
                }
            }
            Event::End(e) if e.name().as_ref() == b"signal" => in_signal = false,
            Event::End(e) if e.name().as_ref() == b"polygon" => {
                let Some(attrs) = polygon.take() else {
                    continue;
                };
                let drawn = shape(
                    "polygon",
                    &attrs,
                    &vertices,
                    0,
                    Point { x: 0.0, y: 0.0 },
                    0.0,
                    false,
                    "",
                )
                .unwrap();
                let Graphic::Area { contour, .. } = &drawn[0] else {
                    panic!("missing outline");
                };
                assert_eq!(contour.segments.len(), vertices.len());
                for ((segment, a), b) in contour
                    .segments
                    .iter()
                    .zip(&vertices)
                    .zip(vertices.iter().cycle().skip(1))
                {
                    // Expected endpoints and signed sweep come directly from the
                    // published board's vertex attributes, not reader helpers.
                    let xy = |v: &Attrs| Point {
                        x: v["x"].parse().unwrap(),
                        y: v["y"].parse().unwrap(),
                    };
                    let close = |a: Point, b: Point| {
                        assert!((a.x - b.x).hypot(a.y - b.y) <= 0.001);
                    };
                    let curve: f64 = a.get("curve").map_or(0.0, |v| v.parse().unwrap());
                    match *segment {
                        Segment::Line { from, to } => {
                            assert_eq!(curve, 0.0);
                            close(from, xy(a));
                            close(to, xy(b));
                        }
                        Segment::Arc {
                            center,
                            radius,
                            start_deg,
                            end_deg,
                            clockwise,
                        } => {
                            let at = |deg: f64| Point {
                                x: center.x + radius * deg.to_radians().cos(),
                                y: center.y + radius * deg.to_radians().sin(),
                            };
                            close(at(start_deg), xy(a));
                            close(at(end_deg), xy(b));
                            assert_eq!(clockwise, curve < 0.0);
                            let sweep = if clockwise {
                                (start_deg - end_deg).rem_euclid(360.0)
                            } else {
                                (end_deg - start_deg).rem_euclid(360.0)
                            };
                            assert!((sweep - curve.abs()).abs() <= 1e-6);
                        }
                    }
                }
                count += 1;
            }
            Event::Eof => break,
            _ => {}
        }
    }
    count
}

#[test]
fn cc0_saved_pour_outlines_match_vertices() {
    // These original CC0 exports save the vertices at (28.1,16.1),
    // (39.9,16.1), (39.9,25.9), and (28.1,25.9). See each .brd and
    // f06-polygon/README.txt for the distinction from the outer copper edge.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards/fusion");
    for name in [
        "f06-polygon",
        "f08-4layer",
        "f09-blind-buried",
        "f10-custom-part",
        "f11-schematic",
        "f12-design-rules",
    ] {
        let bytes = std::fs::read(root.join(name).join(format!("{name}.brd"))).unwrap();
        assert_eq!(compare_saved_outlines(&bytes), 1, "{name}");
    }
}

#[test]
fn published_pour_outlines_match_vertices() {
    // Sources: fixtures/eagle/boards.tsv, pinned maker-published boards,
    // accepted by docs/eagle/sources.md. No installation files are used.
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping public outlines: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    let mut count = 0;
    for line in include_str!("../../../fixtures/eagle/boards.tsv")
        .lines()
        .skip(1)
    {
        let name = line.split('\t').next().unwrap();
        let path = std::path::Path::new(&dir).join(format!("{name}.brd"));
        let bytes = std::fs::read(path).unwrap();
        count += compare_saved_outlines(&bytes);
    }
    assert!(count > 0);
}

#[test]
fn signed_curves_keep_saved_endpoints_including_the_closing_edge() {
    // Synthetic regression probes for the signed outgoing-edge convention
    // observed on pinned public boards in docs/eagle/format-notes.md.
    for curve in [-270, -90, 90, 270] {
        for vertex in 0..3 {
            let mut vertices = String::new();
            for (i, (x, y)) in [(0, 0), (10, 0), (10, 10)].into_iter().enumerate() {
                let sweep = if i == vertex { curve } else { 0 };
                vertices.push_str(&format!(
                    r#"<vertex x="{x}" y="{y}" curve="{sweep}"/>"#
                ));
            }
            let xml = format!(
                r#"<signals><signal name="GND"><polygon width="0.2" layer="1">{vertices}</polygon></signal></signals>"#
            );
            assert_eq!(compare_saved_outlines(xml.as_bytes()), 1);
        }
    }
}
