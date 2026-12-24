//! Text as pen strokes, in Hershey fonts (`fonts/hershey/`, free to use with the acknowledgement
//! in `fonts/hershey/README.txt`).
//!
//! A stroke text is drawn at the text's height and pen width, in the font family closest to the
//! one it names ([`StrokeFont`]): Roman Simplex for Sans Serif (`rowmans.jhf`), Times Roman for
//! Serif (`timesr.jhf`), and for Default the Roman Simplex glyphs on Altium's grid, see
//! [`DEFAULT_GRID`]. A TrueType text whose font file the board does not embed (or that does
//! not parse) is drawn in Roman Simplex as well. Letter shapes then differ from the CAD program's
//! (and, in Default, so does nothing else about where the text lies: its width and placement
//! follow the CAD program's), which the package says in a Degraded note.
//!
//! A TrueType text whose font file is embedded is drawn with the real letter outlines instead
//! ([`board_text::outline`]): filled areas, no pen.
//!
//! A Hershey glyph is a list of pen strokes in font units, y down, with the baseline at 9 and
//! the top of a capital at -12. The text's height is taken as the height of a capital, and its
//! position as the point its [`board_model::TextAnchor`] names (by default the left end of its
//! baseline), before it is mirrored and turned. The anchor is resolved from what is drawn: each
//! line's advance width for the horizontal part, KiCad's text box (constants in `board_model`) for
//! the vertical one.

use std::sync::OnceLock;

use board_model::{
    HorizontalAnchor, Point, StrokeFont, Text, TextFont, VerticalAnchor, TEXT_BASELINE_GAP,
    TEXT_BOX_HEIGHT, TEXT_CAP_GAP, TEXT_SIDE_GAP_PER_HEIGHT, TEXT_SIDE_GAP_PER_PEN,
};
use board_text::{horizontal_share, positive, usable, wrapped_chars, MAX_CHARS};

/// Font units from the top of a capital down to the baseline.
const CAP_UNITS: f64 = 21.0;
/// The baseline, in font units (y down).
const BASELINE: f64 = 9.0;
/// Font units from one line's baseline to the next.
const LINE_UNITS: f64 = 32.0;
/// The first character the font holds; the rest follow in order.
const FIRST: u32 = 32;
/// Where `?` sits in the font (it stands in for characters the font lacks).
const QUESTION: usize = b'?' as usize - FIRST as usize;
/// The pen width for a TrueType text, as a share of its height (the width the test boards'
/// stroke texts use: 0.2 for 2.0).
const TRUETYPE_PEN: f64 = 0.1;

/// One glyph: its left and right edges and its strokes, in font units.
pub(super) struct Glyph {
    pub(super) left: f64,
    pub(super) right: f64,
    pub(super) strokes: Vec<Vec<(f64, f64)>>,
}

/// The glyphs a stroke font is drawn with. Default has no free equivalent: it takes the Roman
/// Simplex shapes (see [`DEFAULT_GRID`] for its spacing).
fn font(which: StrokeFont) -> &'static [Glyph] {
    static SIMPLEX: OnceLock<Vec<Glyph>> = OnceLock::new();
    static TIMES: OnceLock<Vec<Glyph>> = OnceLock::new();
    match which {
        StrokeFont::Serif => {
            TIMES.get_or_init(|| parse(include_str!("../../fonts/hershey/timesr.jhf")))
        }
        StrokeFont::SansSerif
        | StrokeFont::Default
        | StrokeFont::KiCad
        | StrokeFont::KiCadBold
        | StrokeFont::KiCadItalic
        | StrokeFont::KiCadBoldItalic => {
            SIMPLEX.get_or_init(|| parse(include_str!("../../fonts/hershey/rowmans.jhf")))
        }
    }
}

/// One step of the grid Altium's Default stroke font is laid out on, as a share of the text
/// height. Measured in Altium's Gerber export of our all-features board
/// (`crates/gerber/tests/boards/altium-all-features`, Legend_Top and Legend_Bot), which draws each
/// stroke text as its pen's centerlines: at heights 0.6, 0.7, 0.8 and 1.2 every corner lies on a
/// grid of 0.99967 h / 6 from the text's position (0.19993 at 1.2: "DUTCHMAN NODE 1"), a capital
/// reaches 6 steps up, and each character's ink starts at the left end of its cell and is at most
/// [`DEFAULT_INK_STEPS`] wide ("D", "M", "A", "N", "R", "-", "/", "0": 4 steps; "1": 2; ".": 1).
///
/// The next character follows [`DEFAULT_ADVANCE_STEPS`] on, a space included, or
/// [`DEFAULT_NARROW_STEPS`] after a narrow one ("1", "." and ":" in our exports). The same
/// numbers give the README's rectangles of the other boards (each reaches one stroke width past
/// the ink): one-text "TEST" against one-rotated-text "ROT" differ by 6 steps at height 2.0
/// (1.99935 mm), special-strings "L: Top Overlay" against "Top Overlay" by 6 + 5 + 6 steps at 1.5
/// (4.249 mm), and stroke-fonts' capitals end at 32.740 with only "I" narrow.
///
/// Which characters are narrow is Altium's own data, which we do not have; we take as narrow
/// every character whose Roman Simplex ink is at most a third of the capital height wide
/// ([`default_narrow`]). On stroke-fonts' lower-case and digit lines this puts the right end one
/// step short and about one and a half steps short of Altium's.
const DEFAULT_GRID: f64 = 0.99967 / 6.0;
const DEFAULT_ADVANCE_STEPS: f64 = 6.0;
const DEFAULT_NARROW_STEPS: f64 = 5.0;
const DEFAULT_INK_STEPS: f64 = 4.0;

/// The left and right end of a glyph's ink, in font units (`None` for a glyph without strokes).
fn ink_x(glyph: &Glyph) -> Option<(f64, f64)> {
    glyph
        .strokes
        .iter()
        .flatten()
        .fold(None, |range, &(x, _)| match range {
            None => Some((x, x)),
            Some((a, b)) => Some((f64::min(a, x), f64::max(b, x))),
        })
}

/// True for a character the Default font advances by [`DEFAULT_NARROW_STEPS`]: one whose Roman
/// Simplex ink is at most a third of a capital wide. A space has no ink but a full cell.
fn default_narrow(c: char, glyph: &Glyph) -> bool {
    !c.is_whitespace() && ink_x(glyph).is_some_and(|(a, b)| b - a <= CAP_UNITS / 3.0)
}

/// How far Altium's proportional stroke fonts (Sans Serif and Serif) advance, as a share of the
/// Hershey glyph's own width, for the three kinds of character we measured: capitals, lower
/// case, and the rest (digits, space and punctuation, which the board holds in one line, so
/// they share one factor). The Hershey shapes are not scaled, only the spacing is tightened.
/// A line's ink starts at the text's position: each stroke-fonts rectangle starts one stroke
/// width before it (the rectangle reaches one stroke width past the ink on each side), and in
/// Altium's Gerber of all-features "Sans" and "Serif" start their "S" there, so the first glyph's
/// left bearing is left out. Fitted at height 1.2 to the right ends of the stroke-fonts text
/// rectangles: per line, the factor `k` for which our ink ends at the rectangle's right end less
/// one stroke width, i.e. `k = (target - last glyph's width up to its ink's right end + first
/// glyph's left bearing) / (sum of the other glyphs' widths)`:
/// - Sans Serif: A-Z 29.218, a-z 24.711, digits and punctuation 28.03: 0.9284, 0.9052, 0.8702;
/// - Serif: A-Z 31.075, a-z 28.133, digits and punctuation 26.79: 0.9373, 0.9300, 0.8429.
///
/// The punctuation set is a single measurement, so the factor is a mean over those characters
/// (Altium sets punctuation much tighter than Hershey does); a line with other mixes is only
/// as close as its mix is to these. In all-features' "Sans" the "a", "n" and "s" then start
/// within 0.02 mm of where Altium's Gerber starts them.
#[derive(Clone, Copy)]
struct Tightness {
    upper: f64,
    lower: f64,
    other: f64,
}

const SANS_SERIF_TIGHTNESS: Tightness = Tightness {
    upper: 0.9284,
    lower: 0.9052,
    other: 0.8702,
};
const SERIF_TIGHTNESS: Tightness = Tightness {
    upper: 0.9373,
    lower: 0.9300,
    other: 0.8429,
};

impl Tightness {
    fn of(self, c: char) -> f64 {
        match c {
            'A'..='Z' => self.upper,
            'a'..='z' => self.lower,
            _ => self.other,
        }
    }
}

/// Parses the "James Hurt" format: per glyph a 5-character number, a 3-character count of
/// coordinate pairs, then the pairs (the first is the left and right edge), each letter less
/// `R`; " R" lifts the pen. Entries may wrap across lines.
fn parse(source: &str) -> Vec<Glyph> {
    let chars: Vec<u8> = source
        .bytes()
        .filter(|&b| b != b'\n' && b != b'\r')
        .collect();
    let mut glyphs = Vec::new();
    let mut at = 0usize;
    let unit = |b: u8| f64::from(b) - f64::from(b'R');
    while let Some(count) = chars
        .get(at.saturating_add(5)..at.saturating_add(8))
        .and_then(|c| std::str::from_utf8(c).ok())
        .and_then(|c| c.trim().parse::<usize>().ok())
    {
        let start = at.saturating_add(8);
        let end = start.saturating_add(count.saturating_mul(2));
        let Some(pairs) = chars.get(start..end) else {
            break;
        };
        let Some((&[l, r], rest)) = pairs.as_chunks::<2>().0.split_first() else {
            break;
        };
        let mut strokes = vec![Vec::new()];
        for pair in rest {
            match *pair {
                [b' ', b'R'] => strokes.push(Vec::new()),
                [x, y] => {
                    if let Some(s) = strokes.last_mut() {
                        s.push((unit(x), unit(y)));
                    }
                }
            }
        }
        strokes.retain(|s| !s.is_empty());
        glyphs.push(Glyph {
            left: unit(l),
            right: unit(r),
            strokes,
        });
        at = end;
    }
    glyphs
}

/// A text drawn as pen strokes on the board.
pub(super) struct Drawn {
    /// Each stroke as a chain of points in board coordinates.
    pub strokes: Vec<Vec<Point>>,
    /// The pen width, in mm.
    pub pen: f64,
    /// Characters the font does not hold, drawn as `?`.
    pub missing: usize,
    /// Characters past [`MAX_CHARS`], left out.
    pub cut: usize,
    /// The lines as they are drawn, after a frame's word wrapping.
    pub rows: Vec<String>,
    /// How far a frame reaches past its stored width to hold its longest word, in mm.
    pub extension: f64,
}

/// The pen strokes of `text`, or `None` when its height (zero, or over [`board_text::MAX_HEIGHT`]), pen
/// width, position (beyond the overlay limit) or rotation is not usable. Nothing is drawn before
/// those checks.
pub(super) fn draw(text: &Text) -> Option<Drawn> {
    let (pen, which) = match &text.font {
        TextFont::Stroke { width, font } => (*width, *font),
        TextFont::TrueType { bold, .. } if text.line_pitch.is_some() => (
            text.height * super::newstroke::PEN * if *bold { super::newstroke::BOLD } else { 1.0 },
            StrokeFont::KiCad,
        ),
        TextFont::TrueType { .. } => (text.height * TRUETYPE_PEN, StrokeFont::SansSerif),
    };
    let kicad = matches!(
        which,
        StrokeFont::KiCad
            | StrokeFont::KiCadBold
            | StrokeFont::KiCadItalic
            | StrokeFont::KiCadBoldItalic
    );
    let thickness = pen;
    // A KiCad text's default pen follows its width, and no pen is wider than a quarter of the
    // smaller of width and height (our board k10-text-width).
    let width = text.cell_width();
    let smaller = text.height.min(width);
    let pen = if kicad && pen == 0.0 {
        width
            / if matches!(which, StrokeFont::KiCadBold | StrokeFont::KiCadBoldItalic) {
                5.0
            } else {
                8.0
            }
    } else {
        pen
    };
    if !usable(text) || !positive(pen) {
        return None;
    }
    let pen = if kicad { pen.min(smaller / 4.0) } else { pen };
    let glyphs = font(which);
    let newstroke = super::newstroke::font();
    let question = if kicad {
        newstroke.get(&'?')?
    } else {
        glyphs.get(QUESTION)?
    };
    let cap = if kicad {
        super::newstroke::CAP
    } else {
        CAP_UNITS
    };
    let baseline = if kicad {
        super::newstroke::BASELINE
    } else {
        BASELINE
    };
    let scale = text.height / cap;
    // Glyphs and advances follow the width; the pen, the gaps, the slant, and everything up and
    // down do not.
    let stretch = text.stretch();
    // Default: every character takes a cell on Altium's grid ([`DEFAULT_GRID`], here in font
    // units); its ink starts at the cell's left end and is squeezed sideways when wider than
    // [`DEFAULT_INK_STEPS`]. The others run on the glyphs' widths times a fitted factor per kind
    // of character ([`Tightness`]), each glyph starting at its own pen position.
    let grid = (which == StrokeFont::Default).then(|| DEFAULT_GRID * text.height / scale);
    // Altium frame layout (#242), independently of ordinary text box gaps.
    let frame = text.wrap_width.is_some() && !kicad;
    // (A TrueType text drawn in strokes keeps the glyphs' own widths: nothing was measured for it.)
    let tightness = match (&text.font, which) {
        (TextFont::TrueType { .. }, _)
        | (
            _,
            StrokeFont::Default
            | StrokeFont::KiCad
            | StrokeFont::KiCadBold
            | StrokeFont::KiCadItalic
            | StrokeFont::KiCadBoldItalic,
        ) => None,
        (_, StrokeFont::SansSerif) => Some(SANS_SERIF_TIGHTNESS),
        (_, StrokeFont::Serif) => Some(SERIF_TIGHTNESS),
    };
    let glyph_for = |c: char| {
        if kicad {
            newstroke.get(&c)
        } else {
            u32::from(c)
                .checked_sub(FIRST)
                .and_then(|i| usize::try_from(i).ok())
                .and_then(|i| glyphs.get(i))
        }
    };
    let glyph_advance = |c: char, glyph: &Glyph, width: f64| {
        if kicad {
            (width * (text.cell_width() * 1_000_000.0 / cap)).round()
        } else if let Some(grid) = grid {
            grid * if default_narrow(c, glyph) {
                DEFAULT_NARROW_STEPS
            } else {
                DEFAULT_ADVANCE_STEPS
            }
        } else {
            width * tightness.map_or(1.0, |t| t.of(c))
        }
    };
    // Default's nominal ink reaches four grid steps, even where the substitute
    // Hershey shape (notably E) is narrower. Our three CC0 frame boards measure
    // this grid; no runtime widening rule is established for other fonts.
    let mut frame_extension = 0.0_f64;
    if frame && which == StrokeFont::Default {
        if let (Some(stored), Some(grid)) = (text.wrap_width, grid) {
            let input: String = text.content.chars().take(MAX_CHARS).collect();
            for word in input.split_whitespace() {
                let (mut advance, mut right) = (0.0_f64, 0.0_f64);
                for c in word.chars() {
                    let glyph = glyph_for(c).unwrap_or(question);
                    let ink_steps = if default_narrow(c, glyph) {
                        2.0
                    } else {
                        DEFAULT_INK_STEPS
                    };
                    right = advance + ink_steps * grid;
                    advance += glyph_advance(c, glyph, glyph.right - glyph.left);
                }
                frame_extension = frame_extension.max(right * scale + 2.0 * pen - stored);
            }
        }
    }
    // Keep the stored left edge: only the right edge of the layout frame moves.
    let side_gap = if frame || kicad || text.anchor == board_model::TextAnchor::default() {
        0.0
    } else {
        TEXT_SIDE_GAP_PER_HEIGHT * text.height + TEXT_SIDE_GAP_PER_PEN * pen
    };
    let chars = wrapped_chars(
        text,
        text.wrap_width
            .map(|w| (w + frame_extension - 2.0 * side_gap).max(f64::MIN_POSITIVE)),
        |c| {
            let glyph = glyph_for(c).unwrap_or(question);
            let width = (glyph.right - glyph.left)
                * if kicad {
                    super::newstroke::ADVANCE
                } else {
                    1.0
                };
            let advance = glyph_advance(c, glyph, width);
            if kicad {
                advance / 1_000_000.0
            } else {
                advance * scale * stretch
            }
        },
    );
    let (sin, cos) = text.rotation_deg.to_radians().sin_cos();
    let mirror = if text.mirrored { -1.0 } else { 1.0 };
    let place = |x: f64, y: f64| {
        let x = x * mirror;
        if kicad {
            Point {
                x: (text.at.x * 1_000_000.0 + x * cos - y * sin).trunc() / 1_000_000.0,
                y: (text.at.y * 1_000_000.0 + x * sin + y * cos).trunc() / 1_000_000.0,
            }
        } else {
            Point {
                x: text.at.x + x * cos - y * sin,
                y: text.at.y + x * sin + y * cos,
            }
        }
    };
    let mut drawn = Drawn {
        strokes: Vec::new(),
        pen,
        missing: 0,
        cut: text.content.chars().count().saturating_sub(MAX_CHARS),
        rows: chars
            .iter()
            .filter(|&&c| c != '\r')
            .collect::<String>()
            .split('\n')
            .map(str::to_string)
            .collect(),
        extension: frame_extension,
    };
    // First lay the glyphs out from the left end of each line's baseline, noting each line's
    // advance width; then shift every line by its anchor.
    let line_units = if frame {
        // Measured at heights 1 and 1.5 with a 0.15 mm pen: 1.1996 mm per mm of
        // height plus 0.36 mm, written as 2.4 pens. How it varies with the pen is
        // measured by the third CC0 frame board at 0.25 mm.
        (1.1996 * text.height + 2.4 * pen) / scale
    } else {
        text.line_pitch
            .map_or(LINE_UNITS / CAP_UNITS * cap, |p| p * cap)
    };
    let mut placed: Vec<(&Glyph, f64, f64, usize)> = Vec::new();
    let mut widths: Vec<f64> = Vec::new();
    let (mut pen_x, mut line) = (0.0f64, 0usize);
    let mut line_start = true;
    for c in chars {
        match c {
            '\n' => {
                widths.push(pen_x);
                pen_x = 0.0;
                line += 1;
                line_start = true;
                continue;
            }
            '\r' => continue,
            _ => {}
        }
        let found = glyph_for(c);
        let glyph = found.unwrap_or_else(|| {
            drawn.missing = drawn.missing.saturating_add(1);
            question
        });
        // Altium starts a Sans Serif or Serif line's ink at the position, without the first
        // glyph's left bearing ([`Tightness`]).
        if std::mem::take(&mut line_start) && tightness.is_some() {
            if let Some((a, _)) = ink_x(glyph) {
                pen_x -= a - glyph.left;
            }
        }
        let width = (glyph.right - glyph.left)
            * if kicad {
                super::newstroke::ADVANCE
            } else {
                1.0
            };
        // `inset` moves the glyph's left edge so that its ink starts at the pen position.
        let (squeeze, inset) = match (grid, ink_x(glyph)) {
            (Some(grid), Some((a, b))) => {
                let widest = DEFAULT_INK_STEPS * grid;
                let squeeze = if b - a > widest {
                    widest / (b - a)
                } else {
                    1.0
                };
                (squeeze, -(a - glyph.left) * squeeze)
            }
            _ => (1.0, 0.0),
        };
        placed.push((glyph, pen_x + inset, squeeze, line));
        pen_x += glyph_advance(c, glyph, width);
    }
    widths.push(pen_x);
    let rise = if frame {
        frame_stroke_rise(text, pen, widths.len(), line_units * scale)
    } else if kicad {
        kicad_rise(text, thickness, widths.len(), line_units * scale)
    } else {
        baseline_rise(text, widths.len(), line_units * scale)
    };
    let mut line_ink = vec![(f64::INFINITY, f64::NEG_INFINITY); widths.len()];
    if frame {
        for &(glyph, x0, squeeze, line) in &placed {
            if let Some(edges) = line_ink.get_mut(line) {
                for &(x, _) in glyph.strokes.iter().flatten() {
                    let x = x0 + (x - glyph.left) * squeeze;
                    edges.0 = edges.0.min(x);
                    edges.1 = edges.1.max(x);
                }
            }
        }
    }
    for (glyph, x0, squeeze, line) in placed {
        // The line's box reaches the side gap past its advance width on each side.
        // The default anchor is the bare left end of the baseline, with no box around it.
        let gap = if text.anchor == board_model::TextAnchor::default() {
            0.0
        } else {
            (TEXT_SIDE_GAP_PER_HEIGHT * text.height + TEXT_SIDE_GAP_PER_PEN * pen) / scale
        };
        let mut shift = widths.get(line).map_or(0.0, |w| {
            horizontal_share(text.anchor.horizontal) * (w + 2.0 * gap) - gap
        });
        if frame {
            if let Some(&(left, right)) = line_ink
                .get(line)
                .filter(|(l, r)| l.is_finite() && r.is_finite())
            {
                let share = horizontal_share(text.anchor.horizontal);
                shift = left + share * (right - left)
                    - (1.0 - 2.0 * share) * pen / scale
                    - share * frame_extension / scale;
            }
        }
        if kicad {
            // Whole-nanometer advances and justification, measured from our CC0 boards.
            // Stroke points remain fractional until transformed to board coordinates.
            // See docs/kicad-union-nm.md.
            let width_nm = widths.get(line).copied().unwrap_or(0.0);
            let offset_nm = (thickness * 1_000_000.0 / 1.52).trunc();
            shift = match text.anchor.horizontal {
                HorizontalAnchor::Center => (width_nm / 2.0).trunc(),
                HorizontalAnchor::Left => -offset_nm,
                HorizontalAnchor::Right => width_nm + offset_nm,
            };
        }
        for s in &glyph.strokes {
            drawn.strokes.push(
                s.iter()
                    .map(|&(x, y)| {
                        if kicad {
                            let unit = text.height * 1_000_000.0 / cap;
                            let slant =
                                if matches!(
                                    which,
                                    StrokeFont::KiCadItalic | StrokeFont::KiCadBoldItalic
                                ) || matches!(text.font, TextFont::TrueType { italic: true, .. })
                                {
                                    (-y - super::newstroke::SLANT_PIVOT) * super::newstroke::SLANT
                                } else {
                                    0.0
                                };
                            let local_y = if widths.len() == 1
                                && text.anchor.vertical != VerticalAnchor::Baseline
                            {
                                // Evaluate from the box origin before division. Splitting this
                                // into a baseline and a glyph offset loses exact integer ends
                                // near zero; the signed-anchor observations cover that case.
                                let share = match text.anchor.vertical {
                                    VerticalAnchor::Top => 0.0,
                                    VerticalAnchor::Bottom => 1.0,
                                    _ => 0.5,
                                };
                                -(y + cap + 50.0) * (text.height * 1_000_000.0) / cap
                                    + share * KICAD_BOX_HEIGHT * (text.height * 1_000_000.0)
                                    + KICAD_PEN_RISE * (thickness * 1_000_000.0)
                            } else {
                                rise * 1_000_000.0
                                    + (baseline - y - line as f64 * line_units) * unit
                            };
                            return place(
                                x0 - shift
                                    + (x - glyph.left) * squeeze * unit * stretch
                                    + slant * unit,
                                local_y,
                            );
                        }
                        place(
                            (x0 - shift + (x - glyph.left) * squeeze) * scale * stretch,
                            rise + (baseline - y - line as f64 * line_units) * scale,
                        )
                    })
                    .collect(),
            );
        }
    }
    Some(drawn)
}

/// How far above the anchor the first line's baseline lies, in the text's own frame (y up), for
/// a text of `lines` lines `pitch` mm apart: the baseline itself, or the text box of
/// [`board_model::TextAnchor`] hung from, centered on or standing on the anchor.
fn baseline_rise(text: &Text, lines: usize, pitch: f64) -> f64 {
    let h = text.height;
    let below_first = lines.saturating_sub(1) as f64 * pitch;
    let box_height = TEXT_BOX_HEIGHT * h + below_first;
    let first_baseline_below_top = (TEXT_CAP_GAP + 1.0) * h;
    match text.anchor.vertical {
        VerticalAnchor::Baseline => 0.0,
        VerticalAnchor::Top => -first_baseline_below_top,
        VerticalAnchor::Center => box_height / 2.0 - first_baseline_below_top,
        VerticalAnchor::Bottom => TEXT_BASELINE_GAP * h + below_first,
    }
}

// The frame export places the stroke centerline one pen width above its bottom.
pub(super) fn frame_stroke_rise(text: &Text, pen: f64, lines: usize, pitch: f64) -> f64 {
    let below = lines.saturating_sub(1) as f64 * pitch;
    match text.anchor.vertical {
        VerticalAnchor::Baseline => 0.0,
        VerticalAnchor::Bottom => pen + below,
        VerticalAnchor::Center => (below - text.height) / 2.0,
        VerticalAnchor::Top => -text.height - pen,
    }
}

/// KiCad's stroke-text box, in text heights: a capital's top lies 1/21 below the box top
/// and the box is 1.17 tall, so the baseline lies 0.17 - 1/21 above its bottom. Measured on
/// KiCad's STEP export of our CC0 justify probes (sizes 1 to 3 mm, pens 0.1 to 0.6 mm, top,
/// center and bottom); see docs/kicad-text-metrics.md, "Vertical justification".
const KICAD_CAP_GAP: f64 = 1.0 / 21.0;
const KICAD_BOX_HEIGHT: f64 = 1.17;
/// Every KiCad stroke text, whatever its justification, stands this many times its file
/// thickness higher than its box says (also where the pen is drawn thinner than the file says).
const KICAD_PEN_RISE: f64 = 0.052;

/// [`baseline_rise`] for KiCad's stroke font: its own box and the pen's rise.
pub(super) fn kicad_rise(text: &Text, thickness: f64, lines: usize, pitch: f64) -> f64 {
    let h = text.height;
    let below_first = lines.saturating_sub(1) as f64 * pitch;
    let first_baseline_below_top = (KICAD_CAP_GAP + 1.0) * h;
    let rise = match text.anchor.vertical {
        VerticalAnchor::Baseline => return 0.0,
        VerticalAnchor::Top => -first_baseline_below_top,
        VerticalAnchor::Center => {
            (KICAD_BOX_HEIGHT * h + below_first) / 2.0 - first_baseline_below_top
        }
        VerticalAnchor::Bottom => (KICAD_BOX_HEIGHT - 1.0 - KICAD_CAP_GAP) * h + below_first,
    };
    rise + KICAD_PEN_RISE * thickness
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(content: &str, rotation_deg: f64, mirrored: bool) -> Text {
        Text {
            layer: 0,
            at: Point { x: 10.0, y: 10.0 },
            content: content.into(),
            height: 2.1,
            width: None,
            rotation_deg,
            mirrored,
            anchor: board_model::TextAnchor::default(),
            line_pitch: None,
            wrap_width: None,
            font: TextFont::Stroke {
                width: 0.2,
                font: board_model::StrokeFont::Default,
            },
            knockout_shape: None,
            knockout_frame: None,
            knockout: false,
            knockout_margin: None,
            component: None,
        }
    }

    #[test]
    fn text_box_wrap_matches_explicit_lines_and_spacing() {
        let mut boxed = text_in("HH HH HH HH HH HH", StrokeFont::KiCad, 2.0);
        boxed.wrap_width = Some(14.0);
        boxed.line_pitch = Some(board_model::KICAD_LINE_PITCH);
        boxed.anchor = board_model::TextAnchor {
            horizontal: HorizontalAnchor::Center,
            vertical: VerticalAnchor::Center,
        };
        let mut explicit = boxed.clone();
        explicit.wrap_width = None;
        explicit.content = "HH HH\nHH HH\nHH HH".into();
        assert_eq!(
            draw(&boxed).unwrap().strokes,
            draw(&explicit).unwrap().strokes
        );
        boxed.line_pitch = Some(2.415);
        explicit.line_pitch = boxed.line_pitch;
        assert_eq!(
            draw(&boxed).unwrap().strokes,
            draw(&explicit).unwrap().strokes
        );
    }

    #[test]
    fn wrapping_preserves_long_words_empty_lines_and_bounded_work() {
        let mut t = text("abcdef gh\n\nijk", 0.0, false);
        t.wrap_width = Some(3.0);
        assert_eq!(
            wrapped_chars(&t, t.wrap_width, |_| 1.0)
                .into_iter()
                .collect::<String>(),
            "abcdef\ngh\n\nijk"
        );
        t.content = "a ".repeat(MAX_CHARS);
        assert!(
            wrapped_chars(&t, t.wrap_width, |_| 1.0)
                .into_iter()
                .collect::<String>()
                .len()
                <= 2 * MAX_CHARS
        );
        t.wrap_width = None;
        t.content = "a  b\n\nlongword".into();
        assert_eq!(
            wrapped_chars(&t, t.wrap_width, |_| 1.0)
                .into_iter()
                .collect::<String>(),
            t.content
        );
    }

    #[test]
    fn greedy_wrap_preserves_words_breaks_and_character_budget() {
        let mut t = text("AA BB", 0.0, false);
        let layout = |t: &Text, width| {
            wrapped_chars(t, Some(width), |_| 1.0)
                .into_iter()
                .collect::<String>()
        };
        assert_eq!(layout(&t, 5.0), "AA BB");
        assert_eq!(layout(&t, 4.9), "AA\nBB");
        t.content = "AAAAAA BB\r\n\nCC DD\n".into();
        assert_eq!(layout(&t, 3.0), "AAAAAA\nBB\n\nCC\nDD\n");
        t.content = "AA  BB".into();
        assert_eq!(layout(&t, 6.0), "AA  BB");
        assert_eq!(layout(&t, 5.0), "AA\nBB");
        t.content = "A ".repeat(MAX_CHARS);
        assert_eq!(
            wrapped_chars(&t, Some(1.0), |_| 1.0)
                .iter()
                .filter(|&&c| c == 'A')
                .count(),
            MAX_CHARS / 2
        );
    }

    #[test]
    fn stroke_frames_preserve_explicit_breaks_and_transform_every_anchor() {
        for font in [
            StrokeFont::Default,
            StrokeFont::SansSerif,
            StrokeFont::Serif,
        ] {
            for horizontal in [
                HorizontalAnchor::Left,
                HorizontalAnchor::Center,
                HorizontalAnchor::Right,
            ] {
                for vertical in [
                    VerticalAnchor::Top,
                    VerticalAnchor::Center,
                    VerticalAnchor::Bottom,
                ] {
                    for (rotation, mirrored) in [(0.0, false), (37.0, true)] {
                        let mut t = text("HH HH", rotation, mirrored);
                        t.height = 2.0;
                        t.anchor = board_model::TextAnchor {
                            horizontal,
                            vertical,
                        };
                        t.font = TextFont::Stroke { width: 0.2, font };
                        // Two Hs fit, but two words do not. For Default, each cell is
                        // 1.99935 mm; proportional H advances are below that at this size.
                        t.wrap_width = Some(6.0);
                        let actual = draw(&t).unwrap();
                        t.wrap_width = Some(100.0);
                        t.content = "HH\nHH".into();
                        let expected = draw(&t).unwrap();
                        assert_eq!(
                            actual.strokes, expected.strokes,
                            "{font:?} {horizontal:?} {vertical:?}"
                        );
                        t.content = "HH HH".into();
                        t.wrap_width = Some(100.0);
                        let actual = draw(&t).unwrap();
                        t.wrap_width = Some(100.0);
                        assert_eq!(actual.strokes, draw(&t).unwrap().strokes);
                        t.content = "HHHHHH".into();
                        t.wrap_width = Some(1.0);
                        let actual = draw(&t).unwrap();
                        t.wrap_width = Some(100.0);
                        let expected = draw(&t).unwrap();
                        let extension = if font == StrokeFont::Default {
                            (34.0 * DEFAULT_GRID * t.height + 0.4 - 1.0)
                                * horizontal_share(horizontal)
                        } else {
                            0.0
                        };
                        let (sin, cos) = rotation.to_radians().sin_cos();
                        let dx = extension * if mirrored { -1.0 } else { 1.0 };
                        for (a, b) in actual
                            .strokes
                            .iter()
                            .flatten()
                            .zip(expected.strokes.iter().flatten())
                        {
                            assert!((a.x - b.x - dx * cos).abs() < 1e-9);
                            assert!((a.y - b.y - dx * sin).abs() < 1e-9);
                        }
                    }
                }
            }
        }
    }

    fn bounds(d: &Drawn) -> (f64, f64, f64, f64) {
        let pts = d.strokes.iter().flatten();
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for p in pts {
            (x0, y0, x1, y1) = (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y));
        }
        (x0, y0, x1, y1)
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn the_font_holds_ascii_32_to_127() {
        let glyphs = font(StrokeFont::SansSerif);
        assert_eq!(glyphs.len(), 96);
        assert!(glyphs[0].strokes.is_empty(), "a space draws nothing");
        // 'H' (72) is "9G]KFK[ RYFY[ RKPYP": two uprights and a bar, so three strokes.
        assert_eq!(glyphs[72 - 32].strokes.len(), 3);
    }

    fn text_in(content: &str, which: StrokeFont, height: f64) -> Text {
        let mut t = text(content, 0.0, false);
        t.height = height;
        t.font = TextFont::Stroke {
            width: height / 10.0,
            font: which,
        };
        t
    }

    fn near(a: f64, b: f64, by: f64) -> bool {
        (a - b).abs() < by
    }

    #[test]
    fn the_times_font_holds_ascii_32_to_127_and_stands_as_high_as_simplex() {
        let times = font(StrokeFont::Serif);
        assert!(times.len() >= 95);
        assert!(times[0].strokes.is_empty());
        let (a, b) = (
            draw(&text_in("H", StrokeFont::Serif, 2.1)).unwrap(),
            draw(&text_in("H", StrokeFont::SansSerif, 2.1)).unwrap(),
        );
        let (ay, by) = (bounds(&a), bounds(&b));
        assert!(close(ay.1, by.1) && close(ay.3, by.3), "{ay:?} {by:?}");
        assert_ne!(a.strokes, b.strokes, "serif letters are not the sans ones");
    }

    #[test]
    fn sans_serif_advances_by_the_glyphs_width_times_its_fitted_factor() {
        // 'H' is 22 units wide in Roman Simplex (-11 to 11); at 0.1 mm per unit "HH" starts its
        // second H 2.2 mm times the capitals' factor after the first.
        let one = bounds(&draw(&text_in("H", StrokeFont::SansSerif, 2.1)).unwrap());
        let two = bounds(&draw(&text_in("HH", StrokeFont::SansSerif, 2.1)).unwrap());
        assert!(
            near(two.2 - one.2, 2.2 * SANS_SERIF_TIGHTNESS.upper, 1e-9),
            "{one:?} {two:?}"
        );
    }

    #[test]
    fn default_grid_matches_the_readme_rectangles() {
        let end = |s: &str, h: f64| bounds(&draw(&text_in(s, StrokeFont::Default, h)).unwrap()).2;
        // README.txt of the Altium test boards: "TEST" (one-text) ends at x 17.53097 from a
        // position of 10, "ROT" (one-rotated-text, turned up) at y 20.53162 from 15; both end in
        // the same letter, so the extra character is one cell of 6 steps at height 2.0.
        let at_2 = (17.53097 - 10.0) - (20.53162 - 15.0);
        assert!(near(end("TEST", 2.0) - end("ROT", 2.0), at_2, 1e-4));
        // special-strings: "L: Top Overlay" ends at 22.144, "Top Overlay" at 17.895, both from
        // x = 2 at height 1.5: "L", the narrow ":" and a space, 6 + 5 + 6 steps.
        assert!(near(
            end("L: Top Overlay", 1.5) - end("Top Overlay", 1.5),
            22.144 - 17.895,
            1e-3
        ));
    }

    /// The text of the stroke-fonts board's nine lines (README.txt) at height 1.2, stroke 0.15,
    /// from x 2.0, with the right end of each line's rectangle: Altium's rectangle reaches one
    /// stroke width past the ink (the pen's centerline, which is what we draw) on each side.
    const STROKE_FONT_LINES: [(StrokeFont, &str, f64); 9] = [
        (StrokeFont::Default, "ABCDEFGHIJKLMNOPQRSTUVWXYZ", 32.740),
        (StrokeFont::Default, "abcdefghijklmnopqrstuvwxyz", 32.140),
        (StrokeFont::Default, "0123456789 .,:;-+=/()[]#%&*?!", 34.340),
        (StrokeFont::SansSerif, "ABCDEFGHIJKLMNOPQRSTUVWXYZ", 29.218),
        (StrokeFont::SansSerif, "abcdefghijklmnopqrstuvwxyz", 24.711),
        (
            StrokeFont::SansSerif,
            "0123456789 .,:;-+=/()[]#%&*?!",
            28.030,
        ),
        (StrokeFont::Serif, "ABCDEFGHIJKLMNOPQRSTUVWXYZ", 31.075),
        (StrokeFont::Serif, "abcdefghijklmnopqrstuvwxyz", 28.133),
        (StrokeFont::Serif, "0123456789 .,:;-+=/()[]#%&*?!", 26.790),
    ];

    fn stroke_fonts_line(font: StrokeFont, content: &str) -> Drawn {
        let mut t = text_in(content, font, 1.2);
        t.at = Point { x: 2.0, y: 10.0 };
        t.font = TextFont::Stroke { width: 0.15, font };
        draw(&t).unwrap()
    }

    #[test]
    fn sans_serif_and_serif_lines_end_where_the_stroke_fonts_board_says() {
        // The factors are fitted to these very lines, so only the rounding of the factors (four
        // digits) and of the README's numbers (0.001) is left: 0.01 mm.
        for (font, content, right) in &STROKE_FONT_LINES[3..] {
            let ink = bounds(&stroke_fonts_line(*font, content)).2;
            assert!(near(ink + 0.15, *right, 0.01), "{content} {ink} {right}");
        }
    }

    #[test]
    fn default_lines_end_where_the_stroke_fonts_board_says() {
        // The capitals have one narrow letter ("I"), as in Altium, and end where Altium's do.
        // Which lower-case letters, digits and signs Altium sets narrow we do not know; taking
        // ours by their Roman Simplex width leaves those two lines a step or two short.
        for ((font, content, right), by) in STROKE_FONT_LINES[..3].iter().zip([0.002, 0.25, 0.35]) {
            let ink = bounds(&stroke_fonts_line(*font, content)).2;
            assert!(near(ink + 0.15, *right, by), "{content} {ink} {right}");
        }
    }

    #[test]
    fn default_text_runs_on_altium_s_grid() {
        for h in [0.8, 1.5, 2.0, 5.0] {
            let step = DEFAULT_GRID * h;
            // The same letter again moves by 6 steps, or 5 after a narrow one.
            for (c, steps) in [("T", 6.0), ("W", 6.0), ("i", 5.0), (".", 5.0), ("1", 5.0)] {
                let one = bounds(&draw(&text_in(c, StrokeFont::Default, h)).unwrap());
                let two = bounds(&draw(&text_in(&c.repeat(2), StrokeFont::Default, h)).unwrap());
                assert!(near(two.2 - one.2, steps * step, 1e-9), "{c} {h}");
                // Its ink starts at the position and is at most 4 steps wide.
                assert!(
                    near(one.0, 10.0, 1e-9) && one.2 <= 10.0 + 4.0 * step + 1e-9,
                    "{c} {one:?}"
                );
            }
        }
        // A space has no ink but a whole cell: "T T" puts its second T 12 steps on.
        let tt = bounds(&draw(&text_in("T T", StrokeFont::Default, 1.2)).unwrap());
        let t = bounds(&draw(&text_in("T", StrokeFont::Default, 1.2)).unwrap());
        assert!(near(tt.2 - t.2, 12.0 * DEFAULT_GRID * 1.2, 1e-9));
    }

    #[test]
    fn a_capital_stands_on_the_baseline_and_is_the_text_height() {
        // 'H' in Roman Simplex runs from y -12 to 9: with a height of 2.1 (0.1 mm per unit) it
        // stands from the baseline at y 10 up to 12.1.
        let d = draw(&text("H", 0.0, false)).unwrap();
        let (x0, y0, _, y1) = bounds(&d);
        assert!(close(y0, 10.0) && close(y1, 12.1), "{y0} {y1}");
        assert!(
            close(x0, 10.0),
            "the first glyph's ink starts at the position, without its left bearing"
        );
        assert_eq!((d.pen, d.missing, d.cut), (0.2, 0, 0));
    }

    #[test]
    fn a_turned_text_runs_up_and_a_mirrored_one_runs_left() {
        let (_, _, x1, _) = bounds(&draw(&text("HH", 0.0, false)).unwrap());
        let up = bounds(&draw(&text("HH", 90.0, false)).unwrap());
        // Turned 90 degrees counter-clockwise: the text runs up from the position, and the
        // capitals stand to its left.
        assert!(close(up.3 - 10.0, x1 - 10.0), "{up:?}");
        assert!(close(up.0, 10.0 - 2.1), "{up:?}");
        let left = bounds(&draw(&text("HH", 0.0, true)).unwrap());
        assert!(close(10.0 - left.0, x1 - 10.0), "{left:?}");
    }

    #[test]
    fn unknown_characters_become_question_marks_and_long_texts_are_cut() {
        let d = draw(&text("Ω1", 0.0, false)).unwrap();
        assert_eq!(d.missing, 1);
        let long = "A".repeat(MAX_CHARS + 5);
        assert_eq!(draw(&text(&long, 0.0, false)).unwrap().cut, 5);
    }

    #[test]
    fn a_mirrored_text_turned_90_degrees_runs_down_with_its_capitals_to_the_left() {
        // Local coordinates (x along the text, y up from the baseline) of "HH" are, from the
        // unrotated bounds, x in [x0 - 10, x1 - 10] and y in [0, 2.1]. Mirroring negates x. A
        // turn of 90 degrees counter-clockwise maps (x, y) to (-y, x), so a point lands at
        // X = 10 - y and Y = 10 + (-x) = 10 - x. Hence X runs over [10 - 2.1, 10] and Y over
        // [10 - (x1 - 10), 10 - (x0 - 10)] = [20 - x1, 20 - x0].
        let (x0, _, x1, _) = bounds(&draw(&text("HH", 0.0, false)).unwrap());
        let got = bounds(&draw(&text("HH", 90.0, true)).unwrap());
        let want = (10.0 - 2.1, 20.0 - x1, 10.0, 20.0 - x0);
        assert!(
            close(got.0, want.0)
                && close(got.1, want.1)
                && close(got.2, want.2)
                && close(got.3, want.3),
            "{got:?} {want:?}"
        );
    }

    #[test]
    fn a_second_line_sits_below_the_first() {
        let (_, y0, _, _) = bounds(&draw(&text("H\nH", 0.0, false)).unwrap());
        assert!(close(y0, 10.0 - 32.0 * 0.1), "{y0}");
    }

    #[test]
    fn unusable_texts_are_none() {
        let mut t = text("H", 0.0, false);
        t.height = 0.0;
        assert!(draw(&t).is_none());
        let mut t = text("H", f64::NAN, false);
        t.rotation_deg = f64::NAN;
        assert!(draw(&t).is_none());
    }

    #[test]
    fn a_huge_height_or_huge_coordinates_are_none() {
        let mut t = text("H", 0.0, false);
        t.height = 1.0e6;
        assert!(draw(&t).is_none());
        let mut t = text("H", 0.0, false);
        t.at.x = 1.0e9;
        assert!(draw(&t).is_none());
        let mut t = text("H", 0.0, false);
        t.at.y = -1.0e9;
        assert!(draw(&t).is_none());
        let mut t = text("H", 0.0, false);
        t.height = board_text::MAX_HEIGHT;
        assert!(draw(&t).is_some());
    }

    #[test]
    fn a_truetype_text_gets_a_pen_a_tenth_of_its_height() {
        let mut t = text("H", 0.0, false);
        t.font = TextFont::TrueType {
            name: "Arial".into(),
            bold: false,
            italic: false,
        };
        assert!(close(draw(&t).unwrap().pen, 0.21));
    }
}

/// Where KiCad's own Gerber export puts the ink of the texts on the `text-justify` board, against
/// where we draw them: the justification (and its mirroring and turning) is resolved from our
/// glyph advances, so the anchor-relevant edge of each text must land where KiCad's does.
#[cfg(all(test, feature = "kicad"))]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unreachable,
    clippy::indexing_slicing
)]
mod kicad_gerber {
    use super::*;
    use board_model::InputFormat;

    /// A box of pen center lines `[min_x, min_y, max_x, max_y]` and the pen width.
    type Ink = ([f64; 4], f64);

    fn dir() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../kicad-pcb/tests")
    }

    /// The texts' boxes `gerber_text_extents.py` read from KiCad's export of one silkscreen.
    fn gerber(board: &str, side: &str) -> Vec<Ink> {
        let path = dir().join(format!("gerber/{board}-{side}_Silkscreen.extents.txt"));
        if !path.exists() {
            return Vec::new();
        }
        std::fs::read_to_string(path)
            .unwrap()
            .lines()
            .map(|l| {
                let v: Vec<f64> = l.split_whitespace().map(|n| n.parse().unwrap()).collect();
                ([v[0], v[1], v[2], v[3]], v[4])
            })
            .collect()
    }

    /// The box of the center lines of everything we draw of `t`.
    fn ours(t: &Text) -> [f64; 4] {
        let d = draw(t).unwrap();
        let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        for p in d.strokes.iter().flatten() {
            b = [b[0].min(p.x), b[1].min(p.y), b[2].max(p.x), b[3].max(p.y)];
        }
        b
    }

    /// The distance from `p` to the box `b`, zero inside it.
    fn gap(p: Point, b: &[f64; 4]) -> f64 {
        (b[0] - p.x)
            .max(p.x - b[2])
            .max(0.0)
            .hypot((b[1] - p.y).max(p.y - b[3]).max(0.0))
    }

    /// Ink edges are compared at the pen's center line (both sides draw the same pen). Where we
    /// differ from KiCad: its letter shapes (we draw Roman Simplex; the other letters of a text
    /// can be wider or narrower), so the test text is "HIH", whose outer edges are the Hs'
    /// outer strokes, and only the edges the anchor decides are compared: the left or right
    /// edge (the middle) of a text anchored by its left or right end (middle), and the top or
    /// bottom edge (the middle) of one anchored at the top or bottom (middle). A turned text's
    /// box edges all follow from the corners of its first and last H, so all four are compared.
    ///
    /// The tolerance, 0.02 mm, covers the side-gap constants fitted to this board, plus the
    /// Gerber's own rounding (1 nm). The vertical edges follow KiCad's stroke-text box measured
    /// on our justify probes ([`kicad_rise`]): the top of the 3 mm text with a 0.15 mm pen lands
    /// within 0.0001 mm of this Gerber's (it was 0.015 mm off before). Cell 59 (1 mm, file
    /// thickness 0.3) stays 0.0026 mm off: this KiCad 9 Gerber raises it by the drawn 0.25 mm
    /// pen, KiCad 10's STEP by the file thickness. Every turned text lands within 0.003 mm of
    /// KiCad's; every horizontal edge within 0.001 mm.
    const TOLERANCE: f64 = 0.02;

    #[test]
    fn every_justification_lands_where_kicads_own_gerber_has_it() {
        let bytes = std::fs::read(dir().join("boards/text-justify.kicad_pcb")).unwrap();
        let o = kicad_pcb::KiCad.read(&bytes).unwrap();
        let (top, bottom) = (gerber("text-justify", "F"), gerber("text-justify", "B"));
        assert_eq!(o.board.texts.len(), top.len() + bottom.len());
        let mut checked = 0;
        for t in &o.board.texts {
            let side = if o.board.layers[t.layer].name == "B.SilkS" {
                &bottom
            } else {
                &top
            };
            let (theirs, _) = side
                .iter()
                .min_by(|a, b| gap(t.at, &a.0).total_cmp(&gap(t.at, &b.0)))
                .unwrap();
            let mine = ours(t);
            // (our value, KiCad's) for each edge or middle compared.
            let [l, b, r, tp] = [0, 1, 2, 3];
            let mid = |v: &[f64; 4], i: usize, j: usize| (v[i] + v[j]) / 2.0;
            let mut pairs: Vec<(&str, f64, f64)> = Vec::new();
            if t.rotation_deg == 0.0 {
                // A mirrored text's left end is on the board's right.
                let (start, end) = if t.mirrored { (r, l) } else { (l, r) };
                pairs.push(match t.anchor.horizontal {
                    HorizontalAnchor::Left => {
                        // Cell 59's KiCad 9 Gerber uses clamped thickness for placement.
                        // Our KiCad 10.0.8 effective-shape probe measures the left H
                        // stem at 0.435463 for size 1, file thickness 0.3.
                        // See docs/kicad-h-geometry-derivation.md.
                        let expected = if matches!(t.font, TextFont::Stroke { width, .. } if width > t.height / 4.0) {
                            assert_eq!((t.height, t.rotation_deg, t.mirrored), (1.0, 0.0, false));
                            t.at.x + 0.435463
                        } else { theirs[start] };
                        ("start", mine[start], expected)
                    },
                    HorizontalAnchor::Center => ("middle", mid(&mine, l, r), mid(theirs, l, r)),
                    HorizontalAnchor::Right => ("end", mine[end], theirs[end]),
                });
                pairs.push(match t.anchor.vertical {
                    VerticalAnchor::Top => ("top", mine[tp], theirs[tp]),
                    VerticalAnchor::Bottom => ("bottom", mine[b], theirs[b]),
                    _ => ("middle", mid(&mine, b, tp), mid(theirs, b, tp)),
                });
            } else {
                for (name, i) in [("left", l), ("bottom", b), ("right", r), ("top", tp)] {
                    pairs.push((name, mine[i], theirs[i]));
                }
            }
            for (name, m, k) in pairs {
                assert!(
                    (m - k).abs() <= TOLERANCE,
                    "{:?} turned {} mirrored {} height {}: {name} edge {m:.3} against KiCad's {k:.3}",
                    t.anchor,
                    t.rotation_deg,
                    t.mirrored,
                    t.height
                );
                checked += 1;
            }
        }
        assert!(checked >= 2 * (top.len() + bottom.len()), "{checked}");
    }

    /// `k10-text-width`: KiCad's `(size HEIGHT WIDTH)` with a width apart from the height, at
    /// each justification, turned, mirrored, italic, and in two lines. The letters follow the
    /// width; the pen's limit is a quarter of the smaller number, and a pen that the file does
    /// not state is an eighth of the width, or a fifth for bold. All four edges are compared.
    #[test]
    fn a_text_narrower_or_wider_than_high_lands_where_kicads_gerber_has_it() {
        let bytes = std::fs::read(dir().join("gerber/k10-text-width.kicad_pcb")).unwrap();
        let o = kicad_pcb::KiCad.read(&bytes).unwrap();
        let (top, bottom) = (gerber("k10-text-width", "F"), gerber("k10-text-width", "B"));
        assert_eq!(o.board.texts.len(), 20);
        assert_eq!(top.len() + bottom.len(), 20);
        let mut checked = 0;
        // The boxes of the knockout texts are their filled boxes, not their letters.
        for t in o.board.texts.iter().filter(|t| !t.knockout) {
            let side = if o.board.layers[t.layer].name == "B.SilkS" {
                &bottom
            } else {
                &top
            };
            let (theirs, pen) = side
                .iter()
                .min_by(|a, b| gap(t.at, &a.0).total_cmp(&gap(t.at, &b.0)))
                .unwrap();
            let mine = ours(t);
            let drawn = draw(t).unwrap().pen;
            assert!(
                (drawn - pen).abs() <= 0.001,
                "{} x {:?}: pen {drawn} against KiCad's {pen}",
                t.height,
                t.width
            );
            for i in 0..4 {
                assert!(
                    (mine[i] - theirs[i]).abs() <= TOLERANCE,
                    "{:?} {} x {:?} at {:?}: edge {i} {:.4} against KiCad's {:.4}",
                    t.anchor,
                    t.height,
                    t.width,
                    t.at,
                    mine[i],
                    theirs[i]
                );
            }
            checked += 1;
        }
        assert_eq!(checked, 17);
    }

    /// Ordinary strings ("R1", "GND", "0.1uF", "J3" at 1, 1.5 and 2.5 mm, centered and right-
    /// justified): the constants of [`board_model::TextAnchor`] were fitted on "HIH", so other
    /// letters show how far Roman Simplex's glyph widths are from KiCad's. The vertical edges
    /// (every string stands on the baseline and reaches the capital height) stay within 0.01 mm.
    /// Horizontally, the residual is the difference of the last (right) or the outer glyphs' widths
    /// and scales with the height: measured, the right edge of a right-justified string is off by at
    /// most 0.287 heights (the "1" of "R1"; "GND" and "J3" end exactly with KiCad's) and the ink's
    /// middle of a centered one by at most 0.144 heights (the same string). The tolerances are
    /// those worst cases with a 5 percent margin.
    const STRING_RIGHT_EDGE: f64 = 0.30;
    const STRING_MIDDLE: f64 = 0.15;
    const STRING_VERTICAL: f64 = 0.01;

    #[test]
    fn ordinary_strings_land_within_the_glyph_width_differences() {
        let bytes = std::fs::read(dir().join("boards/text-strings.kicad_pcb")).unwrap();
        let o = kicad_pcb::KiCad.read(&bytes).unwrap();
        let top = gerber("text-strings", "F");
        assert_eq!(o.board.texts.len(), top.len());
        assert_eq!(o.board.texts.len(), 24);
        for t in &o.board.texts {
            let (theirs, _) = top
                .iter()
                .min_by(|a, b| gap(t.at, &a.0).total_cmp(&gap(t.at, &b.0)))
                .unwrap();
            let mine = ours(t);
            let what = format!(
                "{:?} {:?} at height {}",
                t.anchor.horizontal, t.content, t.height
            );
            for i in [1, 3] {
                assert!(
                    (mine[i] - theirs[i]).abs() <= STRING_VERTICAL,
                    "{what}: vertical edge {i} {} against {}",
                    mine[i],
                    theirs[i]
                );
            }
            let (residual, allowed) = match t.anchor.horizontal {
                HorizontalAnchor::Right => (mine[2] - theirs[2], STRING_RIGHT_EDGE * t.height),
                HorizontalAnchor::Center => (
                    (mine[0] + mine[2] - theirs[0] - theirs[2]) / 2.0,
                    STRING_MIDDLE * t.height,
                ),
                HorizontalAnchor::Left => unreachable!(),
            };
            assert!(
                residual.abs() <= allowed,
                "{what}: {residual:+.3} over {allowed:.3}"
            );
        }
    }
}

#[cfg(all(test, feature = "kicad"))]
#[path = "text_probe_tests.rs"]
mod probe_tests;

#[cfg(all(test, feature = "altium"))]
#[path = "frame_tests.rs"]
mod frame_tests;
