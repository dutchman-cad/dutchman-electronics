//! We read only the author's CC0 symbol data, never the generated font or converter.
use super::text::Glyph;
use std::collections::HashMap;
use std::sync::OnceLock;

/// Capital height in mils; measured against kicad-cli; see docs/kicad-text-metrics.md.
pub(super) const CAP: f64 = 1050.0;
/// Baseline in mils; measured against kicad-cli; see docs/kicad-text-metrics.md.
pub(super) const BASELINE: f64 = 0.0;
/// Advance multiplier on unnamed pins; measured against kicad-cli; see docs/kicad-text-metrics.md.
pub(super) const ADVANCE: f64 = 1.0;
/// Approximate pen share for a missing named face, which has no explicit stroke width.
pub(super) const PEN: f64 = 0.1;
/// Approximate bold multiplier for a missing named face; never used for explicit widths.
pub(super) const BOLD: f64 = 1.5;
/// Italic shear; measured against kicad-cli; see docs/kicad-text-metrics.md.
pub(super) const SLANT: f64 = 0.125;
/// Shear pivot above the baseline in library units, fitted to our italic H cells.
pub(super) const SLANT_PIVOT: f64 = 50.0;

#[derive(Default)]
struct Symbol {
    strokes: Vec<Vec<(f64, f64)>>,
    pins: HashMap<String, (f64, f64)>,
    edges: Vec<f64>,
}
fn number(token: Option<&&str>) -> Option<f64> {
    token?.parse::<i16>().ok().map(f64::from)
}
/// Partial symbols are errors; bounds are smaller than the board input limit.
fn library(source: &str) -> Result<HashMap<String, Symbol>, ()> {
    if source.len() > 2_000_000 {
        return Err(());
    }
    let mut out = HashMap::new();
    let mut current: Option<(String, Symbol)> = None;
    for line in source.lines().take(100_000) {
        if line.len() > 16_384 {
            return Err(());
        }
        let v: Vec<_> = line.split_whitespace().take(2048).collect();
        match v.first().copied() {
            Some("DEF") => {
                if current.is_some() || out.len() >= 4096 {
                    return Err(());
                }
                current = Some((v.get(1).ok_or(())?.to_string(), Symbol::default()));
            }
            Some("ENDDEF") => {
                let (name, symbol) = current.take().ok_or(())?;
                out.insert(name, symbol);
            }
            Some("P") => {
                let symbol = &mut current.as_mut().ok_or(())?.1;
                let count = v.get(1).ok_or(())?.parse::<usize>().map_err(|_| ())?;
                if !(2..=512).contains(&count) || symbol.strokes.len() >= 256 {
                    return Err(());
                }
                let end = 5usize
                    .checked_add(count.checked_mul(2).ok_or(())?)
                    .ok_or(())?;
                let coords = v.get(5..end).ok_or(())?;
                let mut stroke = Vec::new();
                for pair in coords.as_chunks::<2>().0 {
                    stroke.push((
                        number(pair.first()).ok_or(())?,
                        number(pair.get(1)).ok_or(())?,
                    ));
                }
                symbol.strokes.push(stroke);
            }
            Some("X") => {
                let symbol = &mut current.as_mut().ok_or(())?.1;
                if symbol.pins.len() >= 128 || symbol.edges.len() >= 128 {
                    return Err(());
                }
                let x = number(v.get(3)).ok_or(())?;
                let y = number(v.get(4)).ok_or(())?;
                let name = *v.get(1).ok_or(())?;
                if matches!(name, "~" | "P" | "S") {
                    symbol.edges.push(x);
                }
                if name != "~" {
                    symbol.pins.insert(name.to_owned(), (x, y));
                }
            }
            _ => {}
        }
    }
    if current.is_some() {
        return Err(());
    }
    Ok(out)
}
fn compose(tokens: &[&str], symbols: &HashMap<String, Symbol>) -> Option<Glyph> {
    let mut result = Glyph {
        left: 0.0,
        right: 0.0,
        strokes: Vec::new(),
    };
    let mut base = None;
    let mut at = 0usize;
    while let Some(token) = tokens.get(at) {
        at = at.saturating_add(1);
        let (name, mirror) = token
            .strip_prefix('!')
            .map_or((*token, false), |s| (s, true));
        let symbol = symbols.get(name)?;
        let (mut dx, mut dy) = (0.0, 0.0);
        if let Some((a, b)) = tokens.get(at).and_then(|t| t.split_once('=')) {
            let parent: &Symbol = base?;
            let &(px, py) = parent.pins.get(a)?;
            let &(cx, cy) = symbol.pins.get(b)?;
            dx = px - if mirror { -cx } else { cx };
            dy = py - cy;
            at = at.saturating_add(1);
        }
        if base.is_none() {
            let left = symbol.edges.iter().copied().reduce(f64::min)?;
            let right = symbol.edges.iter().copied().reduce(f64::max)?;
            (result.left, result.right) = if mirror {
                (-right, -left)
            } else {
                (left, right)
            };
            base = Some(symbol);
        }
        if result.strokes.len().saturating_add(symbol.strokes.len()) > 512 {
            return None;
        }
        result.strokes.extend(symbol.strokes.iter().map(|s| {
            s.iter()
                .map(|&(x, y)| (if mirror { -x + dx } else { x + dx }, -y - dy))
                .collect()
        }));
    }
    base?;
    Some(result)
}
fn mapping(source: &str, symbols: &HashMap<String, Symbol>) -> HashMap<char, Glyph> {
    let mut out = HashMap::new();
    if source.len() > 1_000_000 {
        return out;
    }
    let mut code = 32u32;
    for line in source.lines().take(50_000) {
        let line = line.split('#').next().unwrap_or_default();
        let v: Vec<_> = line.split_whitespace().take(128).collect();
        match v.first().copied() {
            Some("startchar") => code = v.get(1).and_then(|n| n.parse().ok()).unwrap_or(32),
            Some("skipcodes") => {
                code = code.saturating_add(v.get(1).and_then(|n| n.parse().ok()).unwrap_or(0))
            }
            Some("+") => {
                if let (Some(c), Some(g)) = (
                    char::from_u32(code),
                    v.get(1..).and_then(|t| compose(t, symbols)),
                ) {
                    out.insert(c, g);
                }
                code = code.saturating_add(1);
            }
            // Unsupported layout operators become counted missing glyphs.
            Some(op) if op.starts_with('+') && op != "+)" && op != "+|" => {
                code = code.saturating_add(1)
            }
            _ => {}
        }
    }
    // The supplied charlist predates kana.lib; unambiguous names supplement it.
    for (c, name) in [
        ('ア', "A_KATA"),
        ('エ', "E_KATA"),
        ('フ', "FU_KATA"),
        ('ヘ', "HE_KATA"),
        ('ヒ', "HI_KATA"),
    ] {
        if let Some(g) = compose(&[name], symbols) {
            out.insert(c, g);
        }
    }
    out
}
pub(super) fn font() -> &'static HashMap<char, Glyph> {
    static FONT: OnceLock<HashMap<char, Glyph>> = OnceLock::new();
    FONT.get_or_init(|| {
        let mut symbols = HashMap::new();
        for source in [
            include_str!("../../fonts/newstroke/font.lib"),
            include_str!("../../fonts/newstroke/symbol.lib"),
            include_str!("../../fonts/newstroke/kana.lib"),
        ] {
            if let Ok(parsed) = library(source) {
                symbols.extend(parsed);
            }
        }
        mapping(include_str!("../../fonts/newstroke/charlist.txt"), &symbols)
    })
}
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;
    #[test]
    fn original_symbol_counts_and_known_shapes() {
        for (source, count) in [
            (include_str!("../../fonts/newstroke/font.lib"), 516),
            (include_str!("../../fonts/newstroke/symbol.lib"), 363),
            (include_str!("../../fonts/newstroke/kana.lib"), 24),
        ] {
            assert_eq!(library(source).ok().unwrap().len(), count);
        }
        for (c, count, bounds) in [
            ('A', 2, [-350.0, -1050.0, 350.0, 0.0]),
            ('g', 2, [-250.0, -700.0, 250.0, 350.0]),
            ('0', 1, [-300.0, -1050.0, 300.0, 0.0]),
            ('(', 1, [-100.0, -1200.0, 200.0, 400.0]),
            (')', 1, [-200.0, -1200.0, 100.0, 400.0]),
            ('€', 3, [-500.0, -1050.0, 250.0, 0.0]),
            ('ア', 2, [-600.0, -1000.0, 600.0, 100.0]),
        ] {
            let g = &font()[&c];
            assert_eq!(g.strokes.len(), count, "{c}");
            let mut b = [
                f64::INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::NEG_INFINITY,
            ];
            for &(x, y) in g.strokes.iter().flatten() {
                b = [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)];
            }
            assert_eq!(b, bounds, "{c}");
        }
        let l = &font()[&'('];
        let r = &font()[&')'];
        for (a, b) in l.strokes[0].iter().zip(&r.strokes[0]) {
            assert_eq!(*a, (-b.0, b.1));
        }
    }
    #[test]
    fn broken_libraries_are_errors() {
        for s in [
            "DEF",
            "ENDDEF",
            "DEF x\nP 999999\nENDDEF",
            "DEF x\nP 2 0 1 0 0\nENDDEF",
            "DEF x\nX ~ ~ NaN 0\nENDDEF",
        ] {
            assert!(library(s).is_err());
        }
        assert!(library("garbage").ok().unwrap().is_empty());
        let s = include_str!("../../fonts/newstroke/font.lib");
        for end in (0..s.len()).step_by(997) {
            if let Some(prefix) = s.get(..end) {
                let _ = library(prefix);
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod drawing_tests {
    use super::super::text;
    use board_model::{Point, StrokeFont, Text, TextAnchor, TextFont};
    #[test]
    fn kicad_uses_newstroke_and_altium_keeps_hershey() {
        let mut t = Text {
            layer: 0,
            at: Point { x: 0.0, y: 0.0 },
            content: "A".into(),
            height: 1.05,
            width: None,
            rotation_deg: 0.0,
            mirrored: false,
            anchor: TextAnchor::default(),
            line_pitch: None,
            wrap_width: None,
            font: TextFont::Stroke {
                width: 0.1,
                font: StrokeFont::KiCad,
            },
            knockout_shape: None,
            knockout_frame: None,
            knockout: false,
            knockout_margin: None,
            component: None,
        };
        let k = text::draw(&t).unwrap();
        assert_eq!(k.strokes.len(), 2);
        assert_eq!(k.strokes.first().unwrap().len(), 2);
        t.font = TextFont::Stroke {
            width: 0.1,
            font: StrokeFont::SansSerif,
        };
        let a = text::draw(&t).unwrap();
        assert_eq!(a.strokes.len(), 3);
        t.font = TextFont::Stroke {
            width: 0.1,
            font: StrokeFont::KiCadBoldItalic,
        };
        let b = text::draw(&t).unwrap();
        assert!((b.pen - 0.1).abs() < 1e-12);
        assert_ne!(k.strokes, b.strokes);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod measured_tests {
    use super::super::{knockout, stroke, text};
    use board_model::{
        HorizontalAnchor, Point, StrokeFont, Text, TextAnchor, TextFont, VerticalAnchor,
    };
    use geo::{BoundingRect, Contains};

    fn sample(content: &str, size: f64, thickness: f64) -> Text {
        Text {
            layer: 0,
            at: Point::default(),
            content: content.into(),
            height: size,
            width: None,
            rotation_deg: 0.0,
            mirrored: false,
            anchor: TextAnchor {
                horizontal: HorizontalAnchor::Left,
                vertical: VerticalAnchor::Center,
            },
            line_pitch: None,
            wrap_width: None,
            font: TextFont::Stroke {
                width: thickness,
                font: StrokeFont::KiCad,
            },
            knockout_shape: None,
            knockout_frame: None,
            knockout: false,
            knockout_margin: None,
            component: None,
        }
    }
    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() <= 0.002, "{actual} vs {expected}");
    }
    #[test]
    fn measured_h_and_hg_geometry() {
        // KiCad 10.0.8 effective stroke ends, converted from nm/Y down to mm/Y up.
        // See docs/kicad-h-geometry-derivation.md for the earlier STEP discrepancy.
        for (size, thickness, baseline, stem) in [
            (1.0, 0.15, -0.454819, 0.336779),
            (1.0, 0.3, -0.447019, 0.435463),
            (2.0, 0.15, -0.917438, 0.574874),
            (2.0, 0.3, -0.909638, 0.673558),
        ] {
            for content in ["H", "Hg", "HH", "HHHH"] {
                let t = sample(content, size, thickness);
                let d = text::draw(&t).unwrap();
                close(d.pen, thickness.min(size / 4.0));
                close(d.strokes[0][0].x, stem);
                close(d.strokes[0][0].y, baseline);
                close(d.strokes[0][1].y, baseline + size);
                close(d.strokes[2][0].x - d.strokes[0][0].x, 12.0 / 21.0 * size);
                if content == "HH" || content == "HHHH" {
                    for i in 1..content.len() {
                        close(
                            d.strokes[3 * i][0].x - d.strokes[0][0].x,
                            i as f64 * 22.0 / 21.0 * size,
                        );
                    }
                }
                let ink: Vec<_> = d
                    .strokes
                    .iter()
                    .flat_map(|s| s.windows(2))
                    .filter_map(|p| stroke(p[0], p[1], d.pen))
                    .collect();
                let bounds = geo::unary_union(&ink).bounding_rect().unwrap();
                close(bounds.min().x, stem - d.pen / 2.0);
                close(bounds.max().y, baseline + size + d.pen / 2.0);
                let span = if content == "Hg" {
                    31.0 / 21.0 * size
                } else {
                    (12.0 + 22.0 * (content.len() - 1) as f64) / 21.0 * size
                };
                close(bounds.max().x, stem + span + d.pen / 2.0);
                close(
                    bounds.min().y,
                    baseline - d.pen / 2.0 - if content == "Hg" { size / 3.0 } else { 0.0 },
                );
                let inverted = knockout(&t, ink);
                let outer = geo::MultiPolygon(inverted).bounding_rect().unwrap();
                let margin = (size / 9.0).max(d.pen / 2.0);
                close(bounds.min().x - outer.min().x, margin);
                close(bounds.min().y - outer.min().y, margin);
                close(outer.max().x - bounds.max().x, margin);
                close(outer.max().y - bounds.max().y, margin);
            }
        }
    }
    #[test]
    fn centering_mirroring_bold_and_italic_follow_measurements() {
        for content in ["H", "Hg"] {
            for size in [1.0, 2.0] {
                for thickness in [0.15, 0.3] {
                    let mut t = sample(content, size, thickness);
                    t.anchor.horizontal = HorizontalAnchor::Center;
                    let plain = text::draw(&t).unwrap();
                    let xs: Vec<_> = plain.strokes.iter().flatten().map(|p| p.x).collect();
                    close(
                        xs.iter().copied().fold(f64::INFINITY, f64::min)
                            + xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
                        0.0,
                    );
                    t.mirrored = true;
                    let back = text::draw(&t).unwrap();
                    for (a, b) in plain
                        .strokes
                        .iter()
                        .flatten()
                        .zip(back.strokes.iter().flatten())
                    {
                        close(a.x, -b.x);
                        close(a.y, b.y);
                    }
                    t.mirrored = false;
                    t.font = TextFont::Stroke {
                        width: thickness,
                        font: StrokeFont::KiCadBold,
                    };
                    let bold = text::draw(&t).unwrap();
                    assert_eq!(plain.strokes, bold.strokes);
                    assert_eq!(plain.pen, bold.pen);
                    t.font = TextFont::Stroke {
                        width: thickness,
                        font: StrokeFont::KiCadItalic,
                    };
                    let italic = text::draw(&t).unwrap();
                    let baseline = -0.4626 * size + 0.052 * thickness;
                    for (a, b) in plain
                        .strokes
                        .iter()
                        .flatten()
                        .zip(italic.strokes.iter().flatten())
                    {
                        close(b.x - a.x, 0.125 * (a.y - baseline - size / 21.0));
                        close(a.y, b.y);
                    }
                }
            }
        }
    }
    #[test]
    fn bar_centerline_matches_exported_height() {
        // CC0 grid cell 78: STEP ink y=-1.7258143..1.4308217, nominal pen 0.3.
        // Its narrowed polygon sides are an export residual, not a shorter glyph.
        let mut t = sample("|", 2.0, 0.3);
        t.anchor.horizontal = HorizontalAnchor::Center;
        let d = text::draw(&t).unwrap();
        let a = d.strokes[0][0];
        let b = d.strokes[0][1];
        close((b.y - a.y).abs(), 1.4308217 + 1.7258143 - 0.3);
        close(a.x, 0.0);
        close(b.x, 0.0);
        close(d.pen, 0.3);
    }
    #[test]
    fn top_center_and_bottom_justification_match_the_step_probes() {
        // KiCad 10.0.8 STEP of our CC0 justify probe board (one centered "H" per cell): the top
        // of the ink (top justify) or its bottom (bottom and center), less the pen's half width
        // (the caps come back as circles), in the text frame. (size, file thickness, value).
        let top = [
            (1.0, 0.15, 0.03517 - 0.075),
            (1.0, 0.4, 0.09818 - 0.125),
            (2.0, 0.25, 0.04276 - 0.125),
            (3.0, 0.1, -0.08766 - 0.05),
            (3.0, 0.15, -0.06007 - 0.075),
        ];
        let bottom = [
            (1.0, 0.4, 0.01818 + 0.125),
            (2.0, 0.25, 0.13276 + 0.125),
            (3.0, 0.15, 0.29995 + 0.075),
        ];
        let center = [
            (1.0, 0.1, -0.50742 + 0.05),
            (2.0, 0.3, -1.05915 + 0.15),
            (3.0, 0.15, -1.45505 + 0.075),
        ];
        for (vertical, cases, cap_top) in [
            (VerticalAnchor::Top, &top[..], true),
            (VerticalAnchor::Bottom, &bottom[..], false),
            (VerticalAnchor::Center, &center[..], false),
        ] {
            for &(size, thickness, expected) in cases {
                let mut t = sample("H", size, thickness);
                t.anchor = TextAnchor {
                    horizontal: HorizontalAnchor::Center,
                    vertical,
                };
                let d = text::draw(&t).unwrap();
                let ys = d.strokes.iter().flatten().map(|p| p.y);
                let y = if cap_top {
                    ys.fold(f64::NEG_INFINITY, f64::max)
                } else {
                    ys.fold(f64::INFINITY, f64::min)
                };
                assert!(
                    (y - expected).abs() <= 0.0005,
                    "{vertical:?} {size} {thickness}: {y} against {expected}"
                );
            }
        }
    }
    #[test]
    fn automatic_pen_keeps_zero_layout_thickness() {
        for size in [0.8, 1.0, 1.27, 1.5, 2.0, 3.0] {
            for (font, divisor) in [(StrokeFont::KiCad, 8.0), (StrokeFont::KiCadBold, 5.0)] {
                let mut t = sample("H", size, 0.0);
                t.anchor.horizontal = HorizontalAnchor::Center;
                t.font = TextFont::Stroke { width: 0.0, font };
                let d = text::draw(&t).unwrap();
                close(d.pen, size / divisor);
                close(d.strokes[0][0].y, -0.4626 * size);
            }
        }
    }
    #[test]
    fn italic_h_matches_observed_ink_bounds() {
        // Independent KiCad 10.0.8 STEP readings, cells 86 and 87 of our CC0 grid.
        for (size, expected) in [
            (1.0, [-0.3663, -0.5294, 0.4795, 0.6202]),
            (2.0, [-0.6579, -0.9920, 0.8842, 1.1576]),
        ] {
            let mut t = sample("H", size, 0.15);
            t.anchor.horizontal = HorizontalAnchor::Center;
            t.font = TextFont::Stroke {
                width: 0.15,
                font: StrokeFont::KiCadItalic,
            };
            let d = text::draw(&t).unwrap();
            let ink: Vec<_> = d
                .strokes
                .iter()
                .flat_map(|s| s.windows(2))
                .filter_map(|p| stroke(p[0], p[1], d.pen))
                .collect();
            let bounds = geo::unary_union(&ink).bounding_rect().unwrap();
            for (actual, wanted) in [
                bounds.min().x,
                bounds.min().y,
                bounds.max().x,
                bounds.max().y,
            ]
            .into_iter()
            .zip(expected)
            {
                close(actual, wanted);
            }
        }
    }
    #[test]
    fn knockout_counter_is_a_separate_filled_island() {
        let t = sample("o", 2.0, 0.15);
        let d = text::draw(&t).unwrap();
        let ink: Vec<_> = d
            .strokes
            .iter()
            .flat_map(|s| s.windows(2))
            .filter_map(|p| stroke(p[0], p[1], d.pen))
            .collect();
        let bounds = geo::unary_union(&ink).bounding_rect().unwrap();
        let result = knockout(&t, ink);
        assert_eq!(result.len(), 2);
        assert_eq!(
            result.iter().filter(|p| !p.interiors().is_empty()).count(),
            1
        );
        assert!(result
            .iter()
            .any(|p| p.contains(&geo::Point::from(bounds.center()))));
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod nanometer_tests {
    use super::super::text;
    use board_model::{
        HorizontalAnchor, Point, StrokeFont, Text, TextAnchor, TextFont, VerticalAnchor,
    };
    #[test]
    fn measured_effective_stroke_ends_match_to_the_nanometer() {
        // Observations from our CC0 text-strings board and controlled copies of its text.
        // Each expected integer is an endpoint returned by KiCad 10.0.8 as a tool.
        let rows: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/data/kicad-stroke-ends.json")).unwrap();
        let geometry: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/data/kicad-h-geometry-stroke-ends.json"
        ))
        .unwrap();
        for r in rows
            .as_array()
            .unwrap()
            .iter()
            .chain(geometry.as_array().unwrap())
        {
            let n = |key: &str| r[key].as_f64().unwrap();
            let t = Text {
                layer: 0,
                at: Point {
                    x: r["at"][0].as_f64().unwrap() / 1e6,
                    y: -r["at"][1].as_f64().unwrap() / 1e6,
                },
                content: r["text"].as_str().unwrap().into(),
                height: n("size") / 1e6,
                width: None,
                rotation_deg: n("angle"),
                mirrored: r["mirror"].as_bool().unwrap_or(false),
                anchor: TextAnchor {
                    horizontal: match r["h"].as_i64().unwrap() {
                        -1 => HorizontalAnchor::Left,
                        1 => HorizontalAnchor::Right,
                        _ => HorizontalAnchor::Center,
                    },
                    vertical: match r["v"].as_i64().unwrap() {
                        -1 => VerticalAnchor::Top,
                        1 => VerticalAnchor::Bottom,
                        _ => VerticalAnchor::Center,
                    },
                },
                line_pitch: None,
                wrap_width: None,
                font: TextFont::Stroke {
                    width: n("pen") / 1e6,
                    font: match (
                        r["italic"].as_bool().unwrap_or(false),
                        r["bold"].as_bool().unwrap_or(false),
                    ) {
                        (true, true) => StrokeFont::KiCadBoldItalic,
                        (true, false) => StrokeFont::KiCadItalic,
                        (false, true) => StrokeFont::KiCadBold,
                        (false, false) => StrokeFont::KiCad,
                    },
                },
                knockout_shape: None,
                knockout_frame: None,
                knockout: false,
                knockout_margin: None,
                component: None,
            };
            let d = text::draw(&t).unwrap();
            let actual: Vec<_> = d
                .strokes
                .iter()
                .flat_map(|s| s.windows(2))
                // Effective text shapes omit repeated points in the CC0 slash glyph.
                .filter(|s| s[0] != s[1])
                .map(|s| {
                    s.iter()
                        .map(|p| [(p.x * 1e6).round() as i64, (-p.y * 1e6).round() as i64])
                        .collect::<Vec<_>>()
                })
                .collect();
            let expected: Vec<Vec<[i64; 2]>> =
                serde_json::from_value(r["segments"].clone()).unwrap();
            assert_eq!(actual, expected, "text observation: {r}");
        }
    }
}
