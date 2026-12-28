//! `k10-diff-pair`: the tracks of two differential pairs, and the width and gap of a pair in the
//! net classes of the project file.
use super::*;
use std::collections::BTreeSet;

const BOARD: &[u8] = include_bytes!("../boards/k10-diff-pair.kicad_pcb");
const PROJECT: &[u8] = include_bytes!("../boards/k10-diff-pair.kicad_pro");

fn tracks(out: &ReadOutcome, name: &str) -> Vec<(Point, Point, f64)> {
    let mut found: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Track {
                from,
                to,
                width,
                net,
                ..
            } if net.as_deref() == Some(name) => Some((*from, *to, *width)),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.0.x.total_cmp(&b.0.x));
    found
}

/// The distance from a point to the line through a track.
fn off(at: Point, track: (Point, Point, f64)) -> f64 {
    let (a, b, _) = track;
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    ((at.x - a.x) * dy - (at.y - a.y) * dx).abs() / dx.hypot(dy)
}

/// A track's net, layer, and width, and its points.
type Path<'a> = (&'a str, &'a str, f64, &'a [(f64, f64)]);

#[test]
fn each_track_of_a_pair_is_where_kicad_saved_it() {
    let out = design(BOARD);
    let paths: [Path<'_>; 4] = [
        (
            "USB_P",
            "F.Cu",
            0.2,
            &[(5.0, 10.0), (20.0, 10.0), (25.0, 15.0), (33.0, 15.0)],
        ),
        (
            "USB_N",
            "F.Cu",
            0.2,
            &[
                (5.0, 10.35),
                (19.855025, 10.35),
                (24.855025, 15.35),
                (33.0, 15.35),
            ],
        ),
        ("CLK+", "B.Cu", 0.12, &[(36.0, 5.0), (36.0, 25.0)]),
        ("CLK-", "B.Cu", 0.12, &[(36.3, 5.0), (36.3, 25.0)]),
    ];
    for (net, on, width, points) in paths {
        let found = tracks(&out, net);
        assert_eq!(found.len(), points.len() - 1, "{net}");
        for (track, ends) in found.iter().zip(points.windows(2)) {
            assert!(same(track.0, p(ends[0].0, ends[0].1)), "{net}: {track:?}");
            assert!(same(track.1, p(ends[1].0, ends[1].1)), "{net}: {track:?}");
            assert!(near(track.2, width), "{net}: {track:?}");
        }
        assert!(out.board.copper.iter().all(|c| match c {
            CopperItem::Track {
                layer: l, net: n, ..
            } if n.as_deref() == Some(net) => layer(&out, *l) == on,
            _ => true,
        }));
    }
    assert_eq!(out.board.copper.len(), 8);
}

#[test]
fn the_gap_between_the_tracks_is_the_gap_of_their_class() {
    let out = design(BOARD);
    let nets = ["USB_P", "USB_N", "CLK+", "CLK-"];
    let rules = kicad_pcb::project_rules(PROJECT, &BTreeSet::from(nets)).unwrap();
    for (one, other, name, width, gap) in [
        ("USB_P", "USB_N", "Usb", 0.2, 0.15),
        ("CLK+", "CLK-", "Clock", 0.12, 0.18),
    ] {
        let class = rules.classes.iter().find(|c| c.name == name).unwrap();
        assert_eq!(
            class.nets,
            BTreeSet::from([one.to_string(), other.to_string()])
        );
        assert!(near(class.diff_pair_width.unwrap(), width), "{name}");
        assert!(near(class.diff_pair_gap.unwrap(), gap), "{name}");
        for (a, b) in tracks(&out, one).into_iter().zip(tracks(&out, other)) {
            assert!(near(a.2, width) && near(b.2, width));
            for end in [b.0, b.1] {
                let between = off(end, a) - (a.2 + b.2) / 2.0;
                assert!(near(between, gap), "{one} and {other}: {between}");
            }
        }
    }
}

#[test]
fn the_classes_have_the_values_kicad_saved() {
    let rules = kicad_pcb::project_rules(PROJECT, &BTreeSet::new()).unwrap();
    // clearance, track width, pair width, pair gap
    let expected = [
        ("Default", None, [0.12, 0.2, 0.25, 0.22]),
        ("Usb", Some(0), [0.13, 0.21, 0.2, 0.15]),
        ("Clock", Some(1), [0.14, 0.22, 0.12, 0.18]),
    ];
    assert_eq!(rules.classes.len(), expected.len());
    for (name, priority, values) in expected {
        let class = rules.classes.iter().find(|c| c.name == name).unwrap();
        assert_eq!(class.priority, priority, "{name}");
        let read = [
            class.clearance,
            class.track_width,
            class.diff_pair_width,
            class.diff_pair_gap,
        ];
        for (value, expected) in read.into_iter().zip(values) {
            assert!(near(value.unwrap(), expected), "{name}: {value:?}");
        }
    }
    let least = rules.minimums.get("min_track_width").unwrap();
    assert!(near(least.as_f64().unwrap(), 0.1));
}
