//! `k10-copper-polygons`: filled polygons drawn on copper, with a net and without, with and
//! without a stroke.
use super::*;

const BOARD: &[u8] = include_bytes!("../boards/k10-copper-polygons.kicad_pcb");

/// Layer, net, stroke, and corners.
type Drawn = (&'static str, Option<&'static str>, f64, Vec<Point>);

fn drawn() -> [Drawn; 4] {
    let at = |list: &[(f64, f64)]| list.iter().map(|&(x, y)| p(x, y)).collect::<Vec<_>>();
    [
        (
            "F.Cu",
            Some("GND"),
            0.0,
            at(&[
                (4.0, 4.0),
                (12.0, 4.0),
                (12.0, 7.0),
                (8.0, 7.0),
                (8.0, 12.0),
                (4.0, 12.0),
            ]),
        ),
        (
            "F.Cu",
            None,
            0.0,
            at(&[(16.0, 4.0), (24.0, 4.0), (20.0, 10.0)]),
        ),
        (
            "B.Cu",
            Some("GND"),
            0.2,
            at(&[(4.0, 4.0), (10.0, 4.0), (10.0, 9.0), (4.0, 9.0)]),
        ),
        (
            "B.Cu",
            None,
            0.3,
            at(&[
                (28.0, 4.0),
                (36.0, 4.0),
                (36.0, 12.0),
                (32.0, 14.0),
                (28.0, 12.0),
            ]),
        ),
    ]
}

#[test]
fn each_polygon_is_a_region_with_its_net_and_its_stroke_as_tracks() {
    let out = design(BOARD);
    assert!(out.board.nets_stated);
    let (mut regions, mut tracks) = (0, 0);
    for (name, net, width, want) in drawn() {
        let found: Vec<_> = out
            .board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Region {
                    layer: l,
                    contour,
                    holes,
                    net: n,
                } if layer(&out, *l) == name && n.as_deref() == net => Some((contour, holes)),
                _ => None,
            })
            .collect();
        let [(contour, holes)] = found.as_slice() else {
            panic!("{name} {net:?}: {found:?}");
        };
        assert!(holes.is_empty());
        check_corners(contour, &want);
        regions += 1;

        let edges: Vec<_> = out
            .board
            .copper
            .iter()
            .filter_map(|c| match c {
                CopperItem::Track {
                    layer: l,
                    from,
                    to,
                    width,
                    net: n,
                } if layer(&out, *l) == name && n.as_deref() == net => Some((*from, *to, *width)),
                _ => None,
            })
            .collect();
        let sides = if width > 0.0 { want.len() } else { 0 };
        assert_eq!(edges.len(), sides, "{name} {net:?}");
        for (i, &a) in want.iter().enumerate().take(sides) {
            let b = want[(i + 1) % want.len()];
            assert!(
                edges.iter().any(|&(from, to, w)| near(w, width)
                    && (same(from, a) && same(to, b) || same(from, b) && same(to, a))),
                "{name} {net:?}: no stroke from {a:?} to {b:?}"
            );
        }
        tracks += sides;
    }
    assert_eq!((regions, tracks), (4, 9));
    assert_eq!(out.board.copper.len(), regions + tracks);
}
