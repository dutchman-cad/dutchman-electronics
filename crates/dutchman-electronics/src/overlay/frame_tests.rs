//! Ink comparison with our CC0 board's Altium Gerber export. Coordinates use the
//! Gerber Layer Format Specification's FS, MO, D01/D02 and G36/G37 commands.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use super::*;
use board_model::InputFormat;
type Box4 = [f64; 4];
fn bounds(points: impl Iterator<Item = (f64, f64)>, radius: f64) -> Box4 {
    points.fold(
        [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        |b, (x, y)| {
            [
                b[0].min(x - radius),
                b[1].min(y - radius),
                b[2].max(x + radius),
                b[3].max(y + radius),
            ]
        },
    )
}
fn lines(mut boxes: Vec<Box4>) -> Vec<Box4> {
    boxes.sort_by(|a, b| a[1].total_cmp(&b[1]));
    let mut out: Vec<Box4> = Vec::new();
    for b in boxes {
        if let Some(last) = out.last_mut().filter(|last| b[1] <= last[3]) {
            *last = [
                last[0].min(b[0]),
                last[1].min(b[1]),
                last[2].max(b[2]),
                last[3].max(b[3]),
            ];
        } else {
            out.push(b);
        }
    }
    out
}
fn gerber(input: &str, expected_strokes: usize) -> Vec<Box4> {
    assert!(input.contains("%FSLAX45Y45*%") && input.contains("%MOMM*%"));
    assert!(input.contains("%ADD10C,0.15000*%"));
    let (mut x, mut y, mut region) = (0., 0., false);
    let mut contour = Vec::new();
    let mut out = Vec::new();
    let mut strokes = 0;
    for cmd in input.lines().map(str::trim) {
        match cmd {
            "G36*" => {
                region = true;
                contour.clear();
                continue;
            }
            "G37*" => {
                out.push(bounds(contour.iter().copied(), 0.));
                region = false;
                continue;
            }
            _ => {}
        }
        if !cmd.starts_with(['X', 'Y']) {
            continue;
        }
        let old = (x, y);
        let at = cmd.find('D').unwrap();
        let coord = &cmd[..at];
        if let Some(v) = coord.strip_prefix('X') {
            x = v.split('Y').next().unwrap().parse::<f64>().unwrap() / 100000.;
        }
        if let Some((_, v)) = coord.split_once('Y') {
            y = v.parse::<f64>().unwrap() / 100000.;
        }
        let draw = &cmd[at..] == "D01*";
        assert!(draw || &cmd[at..] == "D02*");
        if region {
            contour.push((x, y));
        } else if draw {
            out.push(bounds([old, (x, y)].into_iter(), 0.075));
            strokes += 1;
        }
    }
    assert_eq!(strokes, expected_strokes);
    out
}
#[test]
fn altium_frame_ink_matches_gerber() {
    let read = altium_pcbdoc::Altium
        .read(include_bytes!(
            "../../../altium-pcbdoc/tests/boards/text-frames.PcbDoc"
        ))
        .unwrap();
    assert_eq!(read.board.texts.len(), 8);
    let reference = gerber(
        include_str!("../../../altium-pcbdoc/tests/gerber/text-frames_Legend_Top.gbr"),
        205,
    );
    let mut worst: f64 = 0.;
    let mut font_worst = [0.0_f64; 2];
    for t in &read.board.texts {
        let ink = match &t.font {
            TextFont::Stroke { .. } => {
                let d = draw(t).unwrap();
                d.strokes
                    .iter()
                    .map(|s| bounds(s.iter().map(|p| (p.x, p.y)), d.pen / 2.))
                    .collect()
            }
            TextFont::TrueType { .. } => {
                let d = outline(t, &read.fonts[0].data, 1_000_000)
                    .ok()
                    .unwrap()
                    .unwrap();
                d.areas
                    .iter()
                    .map(|p| bounds(p.exterior().0.iter().map(|p| (p.x, p.y)), 0.))
                    .collect()
            }
        };
        let mine = lines(ink);
        let col = if t.at.x < 10. {
            0
        } else if t.at.x < 20. {
            1
        } else if t.at.x < 30. {
            2
        } else {
            3
        };
        let theirs = lines(
            reference
                .iter()
                .copied()
                .filter(|b| {
                    let x = (b[0] + b[2]) / 2.;
                    let y = (b[1] + b[3]) / 2.;
                    x >= [0., 10., 20., 30.][col]
                        && x < [10., 20., 30., 50.][col]
                        && (y > 15.) == (t.at.y > 15.)
                })
                .collect(),
        );
        println!(
            "{:?} {:?}: ours {mine:?}, Gerber {theirs:?}",
            t.font, t.anchor
        );
        assert_eq!(mine.len(), if t.content == "SAMPLE TEXT" { 2 } else { 1 });
        assert_eq!(mine.len(), theirs.len());
        // `lines` sorts bottom up; every line here is one word.
        let words: Vec<&str> = t.content.split_whitespace().rev().collect();
        assert_eq!(words.len(), mine.len());
        for ((a, b), word) in mine.iter().zip(&theirs).zip(&words) {
            // The Hershey E is 0.047 mm narrower than Altium's, so a stroke line ending
            // in E is that much short on the edge its justification leaves free: the
            // right edge when left justified, the left edge when right justified.
            // Centred, each edge is off by half of it and stays within 0.025 mm.
            let free_edge = match t.anchor.horizontal {
                board_model::HorizontalAnchor::Left => Some(2),
                board_model::HorizontalAnchor::Right => Some(0),
                board_model::HorizontalAnchor::Center => None,
            };
            for i in 0..4 {
                let difference = (a[i] - b[i]).abs();
                worst = worst.max(difference);
                let font = usize::from(matches!(t.font, TextFont::TrueType { .. }));
                font_worst[font] = font_worst[font].max(difference);
                // Hershey substitutes differ in shape, but each letter's ink starts where
                // Altium's does on its grid. Embedded outlines retain a small residual
                // from Altium's sampled Gerber boundaries.
                let tolerance = if font == 1 {
                    0.002
                } else if word.ends_with('E') && free_edge == Some(i) {
                    0.05
                } else {
                    0.025
                };
                assert!(
                    difference <= tolerance,
                    "edge {i}: {a:?} versus {b:?}: {difference}"
                );
            }
        }
    }
    println!("worst ink edge difference: {worst:.6} mm");
    println!(
        "stroke {:.6} mm; TrueType {:.6} mm",
        font_worst[0], font_worst[1]
    );
}

/// Every frame on the second board has SAMPLE above TEXT (README.txt).
#[test]
fn altium_frame_2_ink_matches_gerber() {
    let read = altium_pcbdoc::Altium
        .read(include_bytes!(
            "../../../altium-pcbdoc/tests/boards/text-frames-2.PcbDoc"
        ))
        .unwrap();
    assert_eq!(read.board.texts.len(), 14);
    let reference = gerber(
        include_str!("../../../altium-pcbdoc/tests/gerber/text-frames-2_Legend_Top.gbr"),
        315,
    );
    let mut font_worst = [0.0_f64; 2];
    let mut matched = 0;
    let mut failures = Vec::new();
    for t in &read.board.texts {
        let font = usize::from(matches!(t.font, TextFont::TrueType { .. }));
        let ink = if font == 0 {
            let d = draw(t).unwrap();
            d.strokes
                .iter()
                .map(|s| bounds(s.iter().map(|p| (p.x, p.y)), d.pen / 2.))
                .collect()
        } else {
            let d = outline(t, &read.fonts[0].data, 1_000_000)
                .ok()
                .unwrap()
                .unwrap();
            d.areas
                .iter()
                .map(|p| bounds(p.exterior().0.iter().map(|p| (p.x, p.y)), 0.))
                .collect()
        };
        let mine = lines(ink);
        let left = t.at.x - horizontal_share(t.anchor.horizontal) * t.wrap_width.unwrap();
        let bottom = t.at.y
            - match t.anchor.vertical {
                VerticalAnchor::Top => 4.5,
                VerticalAnchor::Center => 2.25,
                _ => 0.,
            };
        let selected: Vec<_> = reference
            .iter()
            .copied()
            .filter(|b| {
                let x = (b[0] + b[2]) / 2.;
                let y = (b[1] + b[3]) / 2.;
                x > left && x < left + t.wrap_width.unwrap() && y > bottom && y < bottom + 4.5
            })
            .collect();
        matched += selected.len();
        let theirs = lines(selected);
        assert_eq!(mine.len(), 2, "{t:?}");
        assert_eq!(theirs.len(), 2, "{t:?}");
        let worst = mine
            .iter()
            .zip(&theirs)
            .flat_map(|(a, b)| (0..4).map(move |i| (a[i] - b[i]).abs()))
            .fold(0.0_f64, f64::max);
        font_worst[font] = font_worst[font].max(worst);
        // Bottom-up: TEXT, then SAMPLE. Only SAMPLE's free horizontal edge
        // carries the known Hershey E width residual, proportional to height.
        let free_edge = match t.anchor.horizontal {
            HorizontalAnchor::Left => Some(2),
            HorizontalAnchor::Right => Some(0),
            HorizontalAnchor::Center => None,
        };
        for (row, (a, b)) in mine.iter().zip(&theirs).enumerate() {
            for edge in 0..4 {
                let tolerance = if font == 1 {
                    0.002
                } else if edge == 1 || edge == 3 {
                    0.001
                } else if row == 1 && free_edge == Some(edge) {
                    0.05 * t.height
                } else {
                    0.025 * t.height
                };
                if (a[edge] - b[edge]).abs() > tolerance {
                    failures.push(format!("{:?} {:?} at {:?}, row {row} edge {edge}: {a:?} versus {b:?}, tolerance {tolerance}", t.font, t.anchor, t.at));
                }
            }
        }
        // Ink-bottom pitch is independent of the glyph's bottom bearing.
        let pitch_error = ((mine[1][1] - mine[0][1]) - (theirs[1][1] - theirs[0][1])).abs();
        assert!(pitch_error <= 0.001, "{t:?}: pitch error {pitch_error}");
        println!("frame2 at ({:.3}, {:.3}) {:?} {:?} height {:.3}: {worst:.6} mm; ours {mine:?}; Gerber {theirs:?}", t.at.x, t.at.y, t.font, t.anchor, t.height);
    }
    assert_eq!(
        matched,
        reference.len(),
        "every Gerber primitive belongs to exactly one frame"
    );
    println!(
        "frame2 worst: stroke {:.6} mm; TrueType {:.6} mm",
        font_worst[0], font_worst[1]
    );
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
