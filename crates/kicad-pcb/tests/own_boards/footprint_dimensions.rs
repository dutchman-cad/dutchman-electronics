//! `k10-footprint-dimensions`: dimensions in a footprint, one moved and turned, and one moved,
//! turned, and put on the bottom.
use super::*;
use board_model::{Dimension, DimensionKind, Graphic, Severity};

const BOARD: &[u8] = include_bytes!("../boards/k10-footprint-dimensions.kicad_pcb");

/// Every straight stroke of KiCad 10.0.9's Gerber plot of the top silkscreen, on the page.
const TOP: [[f64; 4]; 46] = [
    [141.2859, 116.567, 139.7359, 113.8823],
    [148.2141, 112.567, 146.6641, 109.8823],
    [140.0359, 114.4019, 146.9641, 110.4019],
    [140.0359, 114.4019, 140.5732, 113.5585],
    [140.0359, 114.4019, 141.0349, 114.3583],
    [146.9641, 110.4019, 146.4268, 111.2453],
    [146.9641, 110.4019, 145.9651, 110.4455],
    [143.884, 115.067, 146.116, 114.933],
    [144.933, 113.884, 145.067, 116.116],
    [142.5359, 119.2321, 142.5359, 124.3321],
    [150.9641, 124.3321, 150.9641, 117.8301],
    [142.5359, 123.7321, 150.9641, 123.7321],
    [142.5359, 123.7321, 143.4229, 123.2703],
    [142.5359, 123.7321, 143.4229, 124.1938],
    [150.9641, 123.7321, 150.0771, 124.1938],
    [150.9641, 123.7321, 150.0771, 123.2703],
    [149.9641, 114.7321, 154.0641, 114.7321],
    [154.0641, 118.3301, 149.7321, 118.3301],
    [153.4641, 114.7321, 153.4641, 118.3301],
    [153.4641, 114.7321, 153.9259, 115.6191],
    [153.4641, 114.7321, 153.0024, 115.6191],
    [153.4641, 118.3301, 153.0024, 117.4431],
    [153.4641, 118.3301, 153.9259, 117.4431],
    [111.0, 111.5, 111.0, 108.4],
    [119.0, 111.5, 119.0, 108.4],
    [111.0, 109.0, 119.0, 109.0],
    [111.0, 109.0, 111.887, 108.5383],
    [111.0, 109.0, 111.887, 109.4617],
    [119.0, 109.0, 118.113, 109.4617],
    [119.0, 109.0, 118.113, 108.5383],
    [114.0, 111.5, 116.0, 112.5],
    [115.5, 111.0, 114.5, 113.0],
    [119.5, 114.0, 123.6, 114.0],
    [123.6, 117.0, 117.5, 117.0],
    [123.0, 114.0, 123.0, 117.0],
    [123.0, 114.0, 123.4617, 114.887],
    [123.0, 114.0, 122.5383, 114.887],
    [123.0, 117.0, 122.5383, 116.113],
    [123.0, 117.0, 123.4617, 116.113],
    [111.0, 114.5, 111.0, 119.6],
    [119.0, 119.6, 119.0, 117.5],
    [111.0, 119.0, 119.0, 119.0],
    [111.0, 119.0, 111.887, 118.5383],
    [111.0, 119.0, 111.887, 119.4617],
    [119.0, 119.0, 118.113, 119.4617],
    [119.0, 119.0, 118.113, 118.5383],
];

/// The same for the bottom silkscreen.
const BOTTOM: [[f64; 4]; 23] = [
    [178.7141, 116.567, 180.2641, 113.8823],
    [171.7859, 112.567, 173.3359, 109.8823],
    [179.9641, 114.4019, 173.0359, 110.4019],
    [179.9641, 114.4019, 178.9651, 114.3583],
    [179.9641, 114.4019, 179.4268, 113.5585],
    [173.0359, 110.4019, 174.0349, 110.4455],
    [173.0359, 110.4019, 173.5732, 111.2453],
    [176.116, 115.067, 173.884, 114.933],
    [174.933, 116.116, 175.067, 113.884],
    [170.0359, 114.7321, 165.9359, 114.7321],
    [165.9359, 118.3301, 170.2679, 118.3301],
    [166.5359, 114.7321, 166.5359, 118.3301],
    [166.5359, 114.7321, 166.9976, 115.6191],
    [166.5359, 114.7321, 166.0741, 115.6191],
    [166.5359, 118.3301, 166.0741, 117.4431],
    [166.5359, 118.3301, 166.9976, 117.4431],
    [177.4641, 119.2321, 177.4641, 124.3321],
    [169.0359, 124.3321, 169.0359, 117.8301],
    [177.4641, 123.7321, 169.0359, 123.7321],
    [177.4641, 123.7321, 176.5771, 124.1938],
    [177.4641, 123.7321, 176.5771, 123.2703],
    [169.0359, 123.7321, 169.9229, 123.2703],
    [169.0359, 123.7321, 169.9229, 124.1938],
];

/// Layer, kind, vertical, the two points, the height, and the text.
type Saved = (
    &'static str,
    DimensionKind,
    bool,
    [(f64, f64); 2],
    f64,
    Option<&'static str>,
);

const ALIGNED: DimensionKind = DimensionKind::Aligned;
const ALONG: DimensionKind = DimensionKind::Orthogonal;
const CENTER: DimensionKind = DimensionKind::Center;

#[rustfmt::skip]
const SAVED: [Saved; 12] = [
    ("F.SilkS", ALIGNED, false, [(11.0, 12.0), (19.0, 12.0)], -3.0, Some("8.000")),
    ("F.SilkS", ALONG, false, [(11.0, 14.0), (19.0, 17.0)], 5.0, Some("8.000")),
    ("F.SilkS", ALONG, true, [(19.0, 14.0), (17.0, 17.0)], 4.0, Some("3.000")),
    ("F.SilkS", CENTER, false, [(15.0, 12.0), (16.0, 12.5)], 0.0, None),
    ("F.SilkS", ALIGNED, false, [(41.535898, 17.0), (48.464102, 13.0)], -3.0, Some("8.000")),
    ("F.SilkS", ALONG, false, [(42.535898, 18.732051), (50.964102, 17.330127)], 5.0, Some("8.428")),
    ("F.SilkS", ALONG, true, [(49.464102, 14.732051), (49.232051, 18.330127)], 4.0, Some("3.598")),
    ("F.SilkS", CENTER, false, [(45.0, 15.0), (46.116025, 14.933013)], 0.0, None),
    ("B.SilkS", ALIGNED, false, [(78.464102, 17.0), (71.535898, 13.0)], 3.0, Some("8.000")),
    ("B.SilkS", ALONG, false, [(77.464102, 18.732051), (69.035898, 17.330127)], 5.0, Some("8.428")),
    ("B.SilkS", ALONG, true, [(70.535898, 14.732051), (70.767949, 18.330127)], -4.0, Some("3.598")),
    ("B.SilkS", CENTER, false, [(75.0, 15.0), (73.883975, 14.933013)], 0.0, None),
];

fn found<'a>(out: &'a ReadOutcome, want: &Saved) -> &'a Dimension {
    let [from, to] = want.3.map(|(x, y)| p(x, y));
    let mut hits = out
        .board
        .dimensions
        .iter()
        .filter(|d| d.kind == want.1 && same(d.from, from) && same(d.to, to));
    let hit = hits.next().unwrap_or_else(|| panic!("{want:?} is missing"));
    assert!(hits.next().is_none(), "{want:?} is there twice");
    hit
}

#[test]
fn each_dimension_measures_what_kicad_saved() {
    let out = design(BOARD);
    assert_eq!(out.board.dimensions.len(), SAVED.len());
    for want in SAVED {
        let d = found(&out, &want);
        let (name, _, vertical, _, height, text) = want;
        assert_eq!(layer(&out, d.layer), name, "{want:?}");
        assert_eq!(d.vertical, vertical, "{want:?}");
        assert!(near(d.height, height), "{want:?}: {}", d.height);
        assert!(near(d.line_width, 0.2) && near(d.arrow_length, 1.0));
        assert!(near(d.extension_offset, 0.5));
        if text.is_some() {
            assert!(near(d.extension_height, 0.6));
        }
        let words = d.text.map(|t| {
            let text = &out.board.texts[t];
            assert_eq!(text.layer, d.layer, "{want:?}");
            text.content.as_str()
        });
        assert_eq!(words, text, "{want:?}");
        assert_eq!(d.graphics.len(), if text.is_some() { 7 } else { 2 });
    }
}

#[test]
fn the_strokes_are_those_kicad_plots() {
    let out = design(BOARD);
    for (name, plotted) in [("F.SilkS", &TOP[..]), ("B.SilkS", &BOTTOM[..])] {
        let mut left: Vec<_> = out
            .board
            .dimensions
            .iter()
            .flat_map(|d| &d.graphics)
            .filter_map(|&g| match &out.board.graphics[g] {
                Graphic::Line {
                    layer: l,
                    from,
                    to,
                    width,
                    ..
                } if layer(&out, *l) == name => {
                    assert!(near(*width, 0.2));
                    Some((*from, *to))
                }
                _ => None,
            })
            .collect();
        assert_eq!(left.len(), plotted.len(), "{name}");
        for &[x1, y1, x2, y2] in plotted {
            let (a, b) = (Point { x: x1, y: -y1 }, Point { x: x2, y: -y2 });
            let at = left
                .iter()
                .position(|(from, to)| {
                    same(*from, a) && same(*to, b) || same(*from, b) && same(*to, a)
                })
                .unwrap_or_else(|| panic!("{name}: no stroke from {a:?} to {b:?}"));
            left.swap_remove(at);
        }
    }
}

#[test]
fn a_note_says_that_they_no_longer_follow_their_part() {
    let out = design(BOARD);
    let note = out
        .notes
        .iter()
        .find(|n| n.message.contains("dimension(s) of footprints"))
        .unwrap();
    assert_eq!(note.severity, Severity::Info);
    assert!(note.message.starts_with("12 "), "{}", note.message);
}
