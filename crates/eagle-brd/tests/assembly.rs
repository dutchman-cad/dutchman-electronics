//! Assembly geometry measured independently from the pinned public XML boards.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use board_model::{Graphic, InputFormat, LayerPurpose, Point, Segment, Side};
use eagle_brd::Eagle;
use quick_xml::{events::Event, Reader};
use std::collections::BTreeMap;

type Attrs = BTreeMap<String, String>;
type Shape = (String, Attrs);

#[test]
fn public_assembly_counts_and_wire_endpoints() {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping public assembly boards: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    let mut checked_wires = 0;
    for row in include_str!("../../../fixtures/eagle/boards.tsv")
        .lines()
        .skip(1)
        .take(1)
    {
        let name = row.split('\t').next().unwrap();
        let bytes =
            std::fs::read(std::path::Path::new(&dir).join(format!("{name}.brd"))).unwrap();
        let mut reader = Reader::from_reader(bytes.as_slice());
        let mut stack = Vec::<String>::new();
        let mut key = (String::new(), String::new());
        let mut packages = BTreeMap::<(String, String), Vec<Shape>>::new();
        let mut plain = Vec::new();
        let mut elements = Vec::new();
        loop {
            match reader.read_event().unwrap() {
                Event::Start(e) | Event::Empty(e) => {
                    let tag = String::from_utf8(e.name().as_ref().to_vec()).unwrap();
                    let a: Attrs = e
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
                    if tag == "library" {
                        key.0 = a["name"].clone();
                    }
                    if tag == "package" {
                        key.1 = a["name"].clone();
                    }
                    if matches!(tag.as_str(), "wire" | "rectangle" | "circle" | "polygon")
                        && a.get("layer").is_some_and(|v| v == "51" || v == "52")
                    {
                        match stack.last().map(String::as_str) {
                            Some("package") => packages
                                .entry(key.clone())
                                .or_default()
                                .push((tag.clone(), a.clone())),
                            Some("plain") => plain.push((tag.clone(), a.clone())),
                            _ => {}
                        }
                    }
                    if tag == "element" {
                        elements.push(a);
                    }
                    let end = reader.buffer_position() as usize;
                    if bytes.get(end.saturating_sub(2)) != Some(&b'/') {
                        stack.push(tag);
                    }
                }
                Event::End(_) => {
                    stack.pop();
                }
                Event::Eof => break,
                _ => {}
            }
        }
        let mut placed = plain.into_iter().map(|s| (s, None)).collect::<Vec<_>>();
        for e in &elements {
            if let Some(shapes) = packages.get(&(e["library"].clone(), e["package"].clone())) {
                placed.extend(shapes.iter().cloned().map(|s| (s, Some(e))));
            }
        }
        let out = Eagle.read(&bytes).unwrap();
        let graphics: Vec<_> = out
            .board
            .graphics
            .iter()
            .filter(|g| {
                let (Graphic::Line { layer, .. }
                | Graphic::Arc { layer, .. }
                | Graphic::Path { layer, .. }
                | Graphic::Area { layer, .. }) = g;
                out.board.layers[*layer].purpose == Some(LayerPurpose::Assembly)
            })
            .collect();
        assert_eq!(graphics.len(), placed.len(), "{name} assembly count");
        for ((tag, a), e) in placed {
            if tag != "wire" || a.get("curve").is_some_and(|v| v != "0") {
                continue;
            }
            let number = |a: &Attrs, k: &str| a[k].parse::<f64>().unwrap();
            let rotation = e
                .and_then(|e| e.get("rot"))
                .map(String::as_str)
                .unwrap_or("R0");
            let mirror = rotation.contains('M');
            let angle: f64 = rotation
                .trim_start_matches(['S', 'M', 'R'])
                .parse()
                .unwrap();
            let (sin, cos) = angle.to_radians().sin_cos();
            let point = |x, y| {
                let x = number(&a, x);
                let y = number(&a, y);
                Point {
                    x: e.map_or(0., |e| number(e, "x"))
                        + (cos * x - sin * y) * if mirror { -1. } else { 1. },
                    y: e.map_or(0., |e| number(e, "y")) + sin * x + cos * y,
                }
            };
            let from = point("x1", "y1");
            let to = point("x2", "y2");
            let close =
                |a: Point, b: Point| (a.x - b.x).abs() < 0.001 && (a.y - b.y).abs() < 0.001;
            let top = (a["layer"] == "51") != mirror;
            let found = graphics.iter().any(|g| {
                let Graphic::Path { layer, contour, .. } = g else {
                    return false;
                };
                let side = if top { Side::Top } else { Side::Bottom };
                out.board.layers[*layer].side == Some(side)
                    && contour.segments.iter().any(|s| {
                        matches!(s, Segment::Line { from: f, to: t }
                            if close(*f, from) && close(*t, to))
                    })
            });
            assert!(found, "{name} assembly wire endpoints");
            checked_wires += 1;
        }
        let omitted = out.notes.iter().any(|n| {
            n.message.contains("on layer 51 omitted") || n.message.contains("on layer 52 omitted")
        });
        assert!(!omitted, "{name} assembly omitted");
    }
    assert!(checked_wires > 0);
}
