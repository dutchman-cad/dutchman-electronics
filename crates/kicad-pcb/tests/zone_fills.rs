//! We compare saved fills directly with our CC0 board files, without recalculating pours.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use board_model::{Board, Contour, CopperItem, Graphic, InputFormat, Segment, Side};
use kicad_pcb::{sexpr::Node, KiCad};
use std::{fs, path::Path};

fn text(n: &Node) -> String {
    match n {
        Node::Atom(s) => s.to_string(),
        Node::Str(s) => format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\"")),
        Node::List(items) => format!("({})", items.iter().map(text).collect::<Vec<_>>().join(" ")),
    }
}

fn zones<'a>(n: &'a Node, out: &mut Vec<&'a Node>) {
    if n.head() == Some("zone") {
        out.push(n);
    } else {
        for child in n.args() {
            zones(child, out);
        }
    }
}

// Source: each fixture's filled_polygon/pts/xy, in saved order. Repeated
// vertices close a hole or an island; two-vertex excursions are zero-width
// bridges. We partition by slicing at repeats, independently of the reader's
// stack implementation. No outline or thermal settings supply copper here.
fn loops(points: Vec<(f64, f64)>) -> Vec<Vec<(f64, f64)>> {
    let mut pending = vec![points];
    let mut result = Vec::new();
    while let Some(mut ring) = pending.pop() {
        if ring.first() == ring.last() {
            ring.pop();
        }
        let repeat = (0..ring.len()).find_map(|i| {
            (i + 1..ring.len())
                .find(|&j| ring[i] == ring[j])
                .map(|j| (i, j))
        });
        if let Some((i, j)) = repeat {
            pending.push(ring[i..j].to_vec());
            ring.drain(i..j);
            pending.push(ring);
        } else if ring.len() >= 3 && area(&ring).abs() > 1e-9 {
            result.push(ring);
        }
    }
    result
}

fn area(p: &[(f64, f64)]) -> f64 {
    p.iter()
        .zip(p.iter().cycle().skip(1))
        .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
        .sum::<f64>()
}

fn matches(c: &Contour, p: &[(f64, f64)]) -> bool {
    // Vertex counts and every saved vertex (including one per polygon) are
    // checked at 0.001 mm. Y is negated at the neutral-model boundary.
    c.segments.len() == p.len()
        && p.iter().all(|&(x, y)| {
            c.segments.iter().any(|s| match s {
                Segment::Line { from, .. } => {
                    (from.x - x).abs() < 0.001 && (from.y + y).abs() < 0.001
                }
                _ => false,
            })
        })
}

/// Every area a zone's saved fill became, as its layer's name, contour, and holes: copper, an
/// opening of the solder mask, or a drawn area of the silkscreen.
fn areas(board: &Board) -> Vec<(&str, &Contour, &[Contour])> {
    let copper = board.copper.iter().filter_map(|item| match item {
        CopperItem::Region {
            layer,
            contour,
            holes,
            ..
        } => Some((
            board.layers[*layer].name.as_str(),
            contour,
            holes.as_slice(),
        )),
        _ => None,
    });
    let openings = board.mask_openings.iter().map(|m| {
        let layer = if m.side == Side::Top {
            "F.Mask"
        } else {
            "B.Mask"
        };
        (layer, &m.contour, m.holes.as_slice())
    });
    let drawn = board.graphics.iter().filter_map(|g| match g {
        Graphic::Area {
            layer,
            contour,
            holes,
            ..
        } => Some((
            board.layers[*layer].name.as_str(),
            contour,
            holes.as_slice(),
        )),
        _ => None,
    });
    copper.chain(openings).chain(drawn).collect()
}

fn audit(kind: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    let mut checked = 0;
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("kicad_pcb") {
            continue;
        }
        let provenance = fs::read_to_string(path.with_extension("README.txt")).unwrap();
        assert!(provenance.contains("Released under CC0 1.0"));
        let source = fs::read_to_string(&path).unwrap();
        let root = kicad_pcb::sexpr::parse(&source).unwrap();
        // A KiCad 5 fill is saved as the middle of its edge's pen, and read half that pen wider.
        // `kicad5.rs` compares those with what KiCad 10 saves.
        let version = root.child("version").and_then(|v| v.num(0));
        if version.is_some_and(|v| v < 20_200_000.0) {
            continue;
        }
        let full = KiCad.read(source.as_bytes()).unwrap();
        let mut saved = Vec::new();
        zones(&root, &mut saved);
        for zone in saved {
            let actual_kind = if zone.child("keepout").is_some() {
                "keepout"
            } else if zone
                .child("fill")
                .and_then(|f| f.child("mode"))
                .and_then(|m| m.str_at(0))
                == Some("hatch")
            {
                "hatch"
            } else if path
                .file_stem()
                .unwrap()
                .to_string_lossy()
                .contains("thermal")
            {
                "thermal"
            } else {
                "solid"
            };
            if actual_kind != kind {
                continue;
            }
            checked += 1;
            // Keep the original version, layer table, and zone verbatim in
            // meaning. Isolating it makes extra outline copper detectable,
            // even on boards that also contain filled graphic polygons.
            let isolated = format!(
                "(kicad_pcb {} {} {})",
                text(root.child("version").unwrap()),
                text(root.child("layers").unwrap()),
                text(zone)
            );
            let read = KiCad.read(isolated.as_bytes()).unwrap();
            if kind == "keepout" {
                assert!(read.board.copper.is_empty(), "{}", path.display());
                assert_eq!(read.board.keepouts.len(), 1, "{}", path.display());
                continue;
            }
            let mut expected = Vec::new();
            for polygon in zone.children("filled_polygon") {
                let layer = polygon
                    .child("layer")
                    .or_else(|| zone.child("layer"))
                    .unwrap()
                    .str_at(0)
                    .unwrap();
                let rings = loops(
                    polygon
                        .child("pts")
                        .unwrap()
                        .children("xy")
                        .map(|p| p.pair().unwrap())
                        .collect(),
                );
                let winding = rings
                    .iter()
                    .map(|r| area(r))
                    .max_by(|a, b| a.abs().total_cmp(&b.abs()))
                    .unwrap();
                for ring in rings {
                    expected.push((
                        layer,
                        area(&ring).is_sign_positive() != winding.is_sign_positive(),
                        ring,
                    ));
                }
            }
            // An isolated zone holds no other copper, so all its copper is its fill's.
            assert!(
                read.board
                    .copper
                    .iter()
                    .all(|item| matches!(item, CopperItem::Region { .. })),
                "zone copper must be a region"
            );
            let mut actual = Vec::new();
            for (name, contour, holes) in areas(&read.board) {
                actual.push((name, false, contour));
                actual.extend(holes.iter().map(|h| (name, true, h)));
            }
            assert_eq!(actual.len(), expected.len(), "{}", path.display());
            for (layer, hole, ring) in expected {
                let index = actual
                    .iter()
                    .position(|(l, h, c)| *l == layer && *h == hole && matches(c, &ring))
                    .unwrap_or_else(|| {
                        panic!(
                            "{}: missing {layer} hole={hole}, {} vertices at {:?}",
                            path.display(),
                            ring.len(),
                            ring.first()
                        )
                    });
                actual.swap_remove(index);
                // Also verify the ordinary whole-board path, including
                // footprint-owned fills, without confusing graphic regions.
                assert!(
                    areas(&full.board)
                        .into_iter()
                        .any(|(name, contour, holes)| {
                            name == layer
                                && if hole {
                                    holes.iter().any(|h| matches(h, &ring))
                                } else {
                                    matches(contour, &ring)
                                }
                        }),
                    "{}",
                    path.display()
                );
            }
        }
    }
    assert!(checked > 0, "no {kind} zones checked");
}

#[test]
fn solid_saved_fills_keep_vertices_holes_and_islands() {
    audit("solid");
}

#[test]
fn thermal_saved_fills_keep_vertices_and_spokes() {
    audit("thermal");
}

#[test]
fn hatched_saved_fills_keep_every_hole() {
    audit("hatch");
}

#[test]
fn keepout_zones_are_not_copper_and_are_read_as_keepouts() {
    audit("keepout");
}
