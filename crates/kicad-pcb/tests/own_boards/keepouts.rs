//! `k10-keepouts`: rule areas that keep out one kind of thing each, on one layer, on every copper
//! layer, and in a turned footprint.
use super::*;

const BOARD: &[u8] = include_bytes!("../boards/k10-keepouts.kicad_pcb");

#[test]
fn each_rule_area_keeps_out_one_kind_on_its_layers() {
    let out = design(BOARD);
    assert_eq!(out.board.keepouts.len(), 15);
    for kind in 0..5_u8 {
        let x = 4.0 + 9.0 * f64::from(kind);
        let square = |y: f64| vec![p(x, y), p(x + 6.0, y), p(x + 6.0, y + 6.0), p(x, y + 6.0)];
        let triangle = vec![p(x, 28.0), p(x + 6.0, 28.0), p(x + 3.0, 36.0)];
        for (want, layers) in [
            (square(4.0), &["In1.Cu"][..]),
            (square(15.0), &["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"]),
            (triangle, &["B.Cu"]),
        ] {
            let found: Vec<_> = out
                .board
                .keepouts
                .iter()
                .filter(|k| {
                    let got = corners(&k.contour);
                    got.len() == want.len() && want.iter().all(|w| got.iter().any(|g| same(*g, *w)))
                })
                .collect();
            let [keepout] = found.as_slice() else {
                panic!("kind {kind}, {layers:?}: {found:?}");
            };
            assert!(keepout.holes.is_empty());
            let mut names: Vec<_> = keepout.layers.iter().map(|&l| layer(&out, l)).collect();
            names.sort_unstable();
            let mut expected = layers.to_vec();
            expected.sort_unstable();
            assert_eq!(names, expected, "kind {kind}");
            let settings = [
                keepout.tracks,
                keepout.vias,
                keepout.pads,
                keepout.pours,
                keepout.parts,
            ];
            for (i, setting) in settings.into_iter().enumerate() {
                assert_eq!(setting, Some(i == usize::from(kind)), "kind {kind}, {i}");
            }
        }
    }
    assert!(out.board.copper.is_empty());
    assert!(!said(&out, "keep-out"));
}
