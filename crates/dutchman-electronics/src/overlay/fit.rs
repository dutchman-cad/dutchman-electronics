//! Framed and placed texts of a converted board, for KiCad and Circuit JSON.
//!
//! Neither target wraps a text to a frame as Altium does (a KiCad text box wraps by KiCad's own
//! letter widths, which break other lines), so we write the lines as the frame breaks them.
//!
//! For KiCad we also move an Altium text's position, so that its letters lie where Altium's do.
//! KiCad puts a justified stroke text a capital's gap and a share of its pen inside the anchor,
//! and after the first letter's side bearing (`docs/kicad-text-metrics.md`). Altium starts the
//! pen at the position itself, or one pen width inside a frame's edge
//! (`docs/altium-text-frames.md`).
//!
//! For Circuit JSON we move an Altium text that is placed by the line its letters stand on, so
//! that the letters of Circuit JSON's font stand there (`docs/neutral-format/adapters.md`,
//! "Where a text stands in Circuit JSON").

use board_model::{
    EmbeddedFont, HorizontalAnchor, Point, StrokeFont, Text, TextFont, VerticalAnchor,
    KICAD_LINE_PITCH,
};
use board_text::FrameLine;
use dutchman_board_core::{Note, Stage};
use dutchman_board_model::{Document, LayerKind, KICAD_EM_PER_SIZE};
use std::collections::BTreeSet;

use super::system_fonts::{LocalFace, SystemFonts};
use super::text::{draw, frame_stroke_rise, kicad_rise};

/// The distance KiCad 10.0.9 puts between the baselines of a text in a TrueType font with no
/// line spacing stated, in text sizes: measured on its Gerber plot with DejaVu Sans Mono.
const KICAD_TRUETYPE_PITCH: f64 = 1.68;
/// Where KiCad puts a baseline of a TrueType text from its position, in text sizes: the last
/// line's above a bottom-justified text, the first line's below a top-justified one, and the
/// middle of the baselines below a centered one. Measured on the same plots.
const BOTTOM_BASELINE: f64 = 0.17;
const TOP_BASELINE: f64 = -1.0;
const CENTER_BASELINE: f64 = -0.415;
/// KiCad draws the letters of a TrueType font hinted at this many steps of its em
/// ([`FrameLine::drawn`]).
const KICAD_STEPS_PER_EM: f64 = 358.0;
/// How far the letters of a line may lie from their place before we say so, in mm.
const LINE_TOLERANCE: f64 = 0.003;

const BROKEN: &str = "The lines are broken where the source's text frame breaks them. The frame \
    is not kept, so an edited text does not wrap again";
/// The most distinct fonts we look for on this computer for one board.
const MOST_LOCAL_FONTS: usize = 16;
/// The most bytes of found font files we hold at once.
const MOST_LOCAL_FONT_BYTES: usize = 64 << 20;
/// The most characters of a font name that a note repeats.
const MOST_NAME: usize = 40;

const TRIMMED: &str = "Spaces and empty lines at the end of this text's lines are omitted, so \
    that KiCad puts the letters where the source has them";
const UNEVEN: &str = "KiCad lines up the lines of this text by their spacing and the source by \
    their letters, so a line can end up in a slightly different place. Compare it with the original board";

const SPACED: &str = "KiCad spaces the lines of its stroke font by its own rule, so they can lie \
    a little higher or lower than in the source";

/// How much longer than in the source we let a text of Circuit JSON be before we lower its
/// letters. The lines of our boards in Altium's Default font need up to 9.1 percent to keep the
/// height of their letters (`docs/neutral-format/adapters.md`, "How large a text is in Circuit JSON").
#[cfg(feature = "tscircuit")]
const LENGTH_TOLERANCE: f64 = 0.095;

#[cfg(feature = "tscircuit")]
const NO_STROKE_WIDTHS: &str = "We do not have the widths of all the letters of this text, so \
    its letters in Circuit JSON are as high as on the original board and it can be longer than \
    there";
#[cfg(feature = "tscircuit")]
const NO_FONT_WIDTHS: &str = "We do not have the letter shapes of this text's font, so we kept \
    the size we wrote before. Its letters in Circuit JSON can be lower than on the original board";

/// The note on the texts whose letters are lower than the source's so that they are not longer,
/// by up to `short` mm.
#[cfg(feature = "tscircuit")]
fn lower_note(short: f64) -> String {
    format!(
        "The letters of Circuit JSON are wider than the original's. To hold the length of these \
         texts, we made their letters lower than on the original board, by up to {short:.3} mm."
    )
}

/// How large the letters of a source text are, in mm.
#[derive(Clone, Copy, Debug)]
pub struct LetterMeasures {
    /// The height of the capitals: from pen line to pen line for a stroke font, and of the ink
    /// for a TrueType font.
    pub capital: f64,
    /// The length of the longest line, measured the same way. `None` when a stroke font lacks
    /// one of the letters.
    pub length: Option<f64>,
    /// The height of all lines from the top of the first capital to the baseline of the last,
    /// for a text of several lines.
    pub block: Option<f64>,
}

/// The measures of the letters of `text`, in the lines that its frame breaks it into. A stroke
/// text's height is its capitals' height (Altium's Gerber files, `docs/kicad-text-metrics.md`
/// for KiCad). `None` for a TrueType text whose font file the board does not hold or whose
/// letters we cannot measure.
pub fn letter_measures(text: &Text, fonts: &[EmbeddedFont]) -> Option<LetterMeasures> {
    let content = frame_layout(text, fonts)
        .map_or_else(|| text.content.clone(), |(lines, _)| lines.join("\n"));
    if content.chars().count() > board_text::MAX_CHARS {
        return None;
    }
    let below = content.split('\n').count().saturating_sub(1);
    match text.font {
        TextFont::Stroke { .. } => {
            let mut one = text.clone();
            one.at = Point { x: 0.0, y: 0.0 };
            one.rotation_deg = 0.0;
            one.mirrored = false;
            one.anchor = board_model::TextAnchor::default();
            let mut length = Some(0.0f64);
            let mut row = one.clone();
            row.wrap_width = None;
            for line in content.split('\n') {
                row.content = line.to_string();
                let extent = draw(&row).filter(|d| d.missing == 0).map(|d| {
                    let (min, max) = d
                        .strokes
                        .iter()
                        .flatten()
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                            (a.min(p.x), b.max(p.x))
                        });
                    (max - min).max(0.0)
                });
                length = length.zip(extent).map(|(a, b)| a.max(b));
            }
            let block = (below > 0)
                .then(|| {
                    one.content = vec!["H"; below.saturating_add(1)].join("\n");
                    let drawn = draw(&one)?;
                    let (min, max) = drawn
                        .strokes
                        .iter()
                        .flatten()
                        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
                            (a.min(p.y), b.max(p.y))
                        });
                    (max > min).then_some(max - min)
                })
                .flatten();
            Some(LetterMeasures {
                capital: text.height,
                length: length.filter(|l| *l > 0.0),
                block,
            })
        }
        TextFont::TrueType { .. } => {
            let font = board_text::embedded_face(fonts, text)?;
            let mut lines = text.clone();
            lines.content = content;
            let ink = board_text::ink_measures(&lines, &font.data).ok()??;
            let pitch = match text.line_pitch {
                Some(spacing) if text.wrap_width.is_none() => {
                    KICAD_TRUETYPE_PITCH * text.height * spacing / KICAD_LINE_PITCH
                }
                Some(spacing) => spacing * text.height,
                None => ink.pitch,
            };
            Some(LetterMeasures {
                capital: ink.capital,
                length: Some(ink.length),
                block: (below > 0).then_some(below as f64 * pitch + ink.capital),
            })
        }
    }
}

/// The font size of Circuit JSON for a text written as `content`: the smaller of the size that
/// gives the capitals the source's height and the size that gives the text the source's length
/// (with [`LENGTH_TOLERANCE`]), and for several lines the block the source's height, but never
/// smaller than `today`. Also how far the capitals then are under the source's, in mm.
#[cfg(feature = "tscircuit")]
fn letter_size(today: f64, truetype: bool, of: &LetterMeasures, content: &str) -> (f64, f64) {
    // A TrueType text is compared ink to ink, and the pen adds its width to the ink.
    let pen = if truetype {
        tscircuit_json::SILK_PEN
    } else {
        0.0
    };
    let capital = tscircuit_json::SILK_CAPITAL + pen;
    let below = content.split('\n').count().saturating_sub(1) as f64;
    let mut size = of.capital / capital;
    if let Some((length, share)) = of.length.zip(tscircuit_json::silk_length(content)) {
        size = size.min(length * (1.0 + LENGTH_TOLERANCE) / (share + pen));
    }
    if let Some(block) = of.block {
        size = size.min(block / (capital + below * tscircuit_json::SILK_LINE));
    }
    let size = size.max(today);
    (size, (of.capital - size * capital).max(0.0))
}

/// What [`resize_for_circuit_json`] has to say of a text.
#[cfg_attr(not(feature = "tscircuit"), allow(dead_code))]
enum Resized {
    AsTheSource,
    /// Its capitals are lower than the source's by this many mm.
    Lower(f64),
    Unknown(&'static str),
}

/// Gives a text of an Altium or KiCad board the size at which Circuit JSON's letters are as high
/// as the source's, where that does not make it longer.
#[cfg(feature = "tscircuit")]
fn resize_for_circuit_json(
    text: &Text,
    fonts: &[EmbeddedFont],
    out: &mut dutchman_board_model::Text,
) -> Resized {
    let truetype = matches!(text.font, TextFont::TrueType { .. });
    let Some(of) = letter_measures(text, fonts) else {
        return Resized::Unknown(if truetype {
            NO_FONT_WIDTHS
        } else {
            NO_STROKE_WIDTHS
        });
    };
    let today = out.kicad_size();
    let (size, short) = letter_size(today, truetype, &of, &out.text);
    if size > today {
        let em = matches!(
            out.font,
            Some(dutchman_board_model::FontRef::TrueType { .. })
        );
        out.size = if em { size * KICAD_EM_PER_SIZE } else { size };
    }
    if short > LINE_TOLERANCE {
        Resized::Lower(short)
    } else if of.length.is_none() {
        Resized::Unknown(NO_STROKE_WIDTHS)
    } else {
        Resized::AsTheSource
    }
}

#[cfg(not(feature = "tscircuit"))]
fn resize_for_circuit_json(
    _: &Text,
    _: &[EmbeddedFont],
    _: &mut dutchman_board_model::Text,
) -> Resized {
    Resized::AsTheSource
}

/// The note on the texts that we moved for Circuit JSON, with the farthest that one of them
/// moved from the original's point, in mm.
fn anchor_note(far: f64) -> String {
    format!(
        "Circuit JSON does not say which point of a text its anchor is. We place these texts so \
         that their letters stand where the original has them when a program puts the outer \
         edges of the drawn letters on the anchor. A program that reads the anchor in another \
         way can draw them up to {far:.3} mm from there."
    )
}

/// Where the anchor of a `bottom_left` text of Circuit JSON lies from the position of `text`, in
/// the text's own frame before it is mirrored and turned (x toward its end, y up), so that the
/// letters stand on the line and start at the point where the source has them. `text` is placed
/// by the left end of that line, which for a stroke font is a pen line and for a TrueType font
/// the lower and left edge of the ink. `written` is what the file says, on a layer of this kind.
///
/// `None` for a text placed another way, and for one that Circuit JSON does not turn or mirror
/// as the source does.
#[cfg(feature = "tscircuit")]
fn circuit_json_anchor(
    text: &Text,
    written: &dutchman_board_model::Text,
    layer: LayerKind,
) -> Option<(f64, f64)> {
    if text.anchor != board_model::TextAnchor::default()
        || text.wrap_width.is_some()
        || text.line_pitch.is_some()
        || text.knockout
    {
        return None;
    }
    // A note text has no turn, and a fabrication note text no mirroring.
    let held = match layer {
        LayerKind::Silkscreen | LayerKind::Copper => true,
        LayerKind::Fabrication => !text.mirrored,
        LayerKind::Mechanical => text.rotation_deg == 0.0,
        _ => false,
    };
    if !held {
        return None;
    }
    let size = written.kicad_size();
    let (left, up) = tscircuit_json::bottom_left_letters(&written.text)?;
    Some(match text.font {
        TextFont::Stroke { .. } => (-left * size, -up * size),
        // The ink starts at the anchor already, and its lower edge is half a pen under the pen
        // line.
        TextFont::TrueType { .. } => (0.0, -(up - left) * size),
    })
}

#[cfg(not(feature = "tscircuit"))]
fn circuit_json_anchor(
    _: &Text,
    _: &dutchman_board_model::Text,
    _: LayerKind,
) -> Option<(f64, f64)> {
    None
}

/// Whether the adapter keeps this text's baseline by putting its bottom anchor under it, which
/// is where KiCad has the baseline: a one-line text of a named TrueType font.
fn moved_to_the_bottom(text: &Text) -> bool {
    matches!(&text.font, TextFont::TrueType { name, .. } if !name.trim().is_empty())
        && text.anchor.vertical == VerticalAnchor::Baseline
        && text.line_pitch.is_none()
        && text.wrap_width.is_none()
        && !text.content.contains('\n')
}

/// The lines of a framed text, or `None` when we do not have the widths of its letters.
struct Rows {
    lines: Vec<String>,
    /// How far the frame reaches past its stored width, in mm.
    extension: f64,
    /// The ink of each line and the distance between lines, for a TrueType font.
    truetype: Option<(Vec<FrameLine>, f64)>,
}

/// The fonts found on this computer for the framed texts whose font file the board does not
/// hold, each looked for once.
struct LocalFonts<'a> {
    system: &'a SystemFonts,
    found: Vec<(TextFont, Option<LocalFace>)>,
    bytes: usize,
}

impl LocalFonts<'_> {
    fn face(&mut self, wanted: &TextFont) -> Option<&LocalFace> {
        let at = match self.found.iter().position(|(font, _)| font == wanted) {
            Some(at) => at,
            None => {
                if self.found.len() >= MOST_LOCAL_FONTS {
                    return None;
                }
                let face = self.system.find(wanted).filter(|face| {
                    let bytes = self.bytes.saturating_add(face.data.len());
                    let fits = bytes <= MOST_LOCAL_FONT_BYTES;
                    if fits {
                        self.bytes = bytes;
                    }
                    fits
                });
                self.found.push((wanted.clone(), face));
                self.found.len().saturating_sub(1)
            }
        };
        self.found.get(at)?.1.as_ref()
    }
}

/// The note on a text whose lines we broke with a font of this computer.
fn local_font_note(name: &str) -> String {
    let name: String = name.chars().take(MOST_NAME).collect();
    format!(
        "The board does not hold the file of the font {name:?}, so the lines of the text frame \
         are broken with the letter widths of the font of that name installed on this computer, \
         which can differ from the source's"
    )
}

/// The lines of a framed text, with the font the board embeds, or with `local` for a TrueType
/// font whose file the board does not hold.
fn rows(text: &Text, fonts: &[EmbeddedFont], local: Option<&LocalFace>) -> Option<Rows> {
    match text.font {
        TextFont::Stroke { .. } => {
            let drawn = draw(text)?;
            (drawn.cut == 0).then_some(Rows {
                lines: drawn.rows,
                extension: drawn.extension,
                truetype: None,
            })
        }
        TextFont::TrueType { .. } => {
            let (data, index) = match board_text::embedded_face(fonts, text) {
                Some(font) => (&font.data, 0),
                None => local.map(|face| (&face.data, face.index))?,
            };
            let (lines, pitch) = board_text::frame_lines_face(text, data, index).ok()??;
            Some(Rows {
                lines: lines.iter().map(|l| l.text.clone()).collect(),
                extension: 0.0,
                truetype: Some((lines, pitch)),
            })
        }
    }
}

/// The lines of a framed text as its frame breaks them, and how far a stroke frame reaches past
/// its stored width to hold its longest word, in mm. `None` for a text without a frame, and when
/// we do not have the widths of its letters. These are the lines of the package's silkscreen,
/// which we compare with Altium's Gerber files (`docs/altium-text-frames.md`).
pub fn frame_layout(text: &Text, fonts: &[EmbeddedFont]) -> Option<(Vec<String>, f64)> {
    text.wrap_width?;
    rows(text, fonts, None).map(|rows| (rows.lines, rows.extension))
}

/// How far to move a stroke text in its own frame (x toward its end, y up) for KiCad.
fn stroke_shift(text: &Text, width: f64, lines: &[String], extension: f64) -> Option<(f64, f64)> {
    let framed = text.wrap_width.is_some();
    let baseline = text.anchor.vertical == VerticalAnchor::Baseline;
    // Altium places a text outside a frame by the left end of its first baseline.
    if !framed && !(baseline && text.anchor.horizontal == HorizontalAnchor::Left) {
        return None;
    }
    let mut kicad = text.clone();
    kicad.at = Point { x: 0.0, y: 0.0 };
    kicad.content = lines.join("\n");
    kicad.rotation_deg = 0.0;
    kicad.mirrored = false;
    kicad.wrap_width = None;
    kicad.line_pitch = Some(KICAD_LINE_PITCH);
    kicad.font = TextFont::Stroke {
        width,
        font: StrokeFont::KiCad,
    };
    if baseline {
        kicad.anchor.vertical = VerticalAnchor::Bottom;
    }
    let drawn = draw(&kicad)?;
    let (min, max) = drawn
        .strokes
        .iter()
        .flatten()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p.x), b.max(p.x))
        });
    if !min.is_finite() || !max.is_finite() {
        return None;
    }
    let inset = if framed { width } else { 0.0 };
    let dx = match text.anchor.horizontal {
        HorizontalAnchor::Left => inset - min,
        // KiCad centers each line on the letters' advances, Altium on their ink.
        HorizontalAnchor::Center => extension / 2.0 - (min + max) / 2.0,
        HorizontalAnchor::Right => extension - inset - max,
    };
    let pitch = KICAD_LINE_PITCH * text.height;
    let altium = if baseline {
        0.0
    } else {
        frame_stroke_rise(text, width, lines.len(), pitch)
    };
    Some((dx, altium - kicad_rise(&kicad, width, lines.len(), pitch)))
}

/// The lines up to the last one with letters. KiCad gives an empty line at the end no room.
fn lettered(lines: &[FrameLine]) -> Option<&[FrameLine]> {
    let last = lines.iter().rposition(|l| l.high > l.low)?;
    lines.get(..=last)
}

/// How far each line with letters asks us to move a text toward its end, so that its letters
/// lie where the source has them: the least and the most.
fn across_range(anchor: HorizontalAnchor, lines: &[FrameLine]) -> Option<(f64, f64)> {
    let (low, high) = lines
        .iter()
        .filter(|l| l.high > l.low)
        .map(|l| match anchor {
            HorizontalAnchor::Left => -l.left,
            // KiCad centers each line on its advance, Altium on its ink.
            HorizontalAnchor::Center => (l.right - l.left) / 2.0,
            HorizontalAnchor::Right => l.right,
        })
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), d| {
            (a.min(d), b.max(d))
        });
    (low <= high).then_some((low, high))
}

/// How far the worst line of a text stays from its place after the move.
fn across_error(anchor: HorizontalAnchor, lines: &[FrameLine]) -> f64 {
    across_range(anchor, lines).map_or(0.0, |(low, high)| match anchor {
        HorizontalAnchor::Center => (high - low) / 2.0,
        HorizontalAnchor::Left | HorizontalAnchor::Right => high - low,
    })
}

/// The same for a TrueType text in a frame, which KiCad writes at `size`.
fn truetype_shift(text: &Text, size: f64, lines: &[FrameLine], pitch: f64) -> Option<(f64, f64)> {
    let lines = lettered(lines)?;
    let below = lines.len().saturating_sub(1) as f64 * pitch;
    let (first, last) = (lines.first()?, lines.last()?);
    // The lowest and highest points of a line as KiCad draws them.
    let step = size * KICAD_EM_PER_SIZE / KICAD_STEPS_PER_EM;
    let low = |l: &FrameLine| l.drawn.map_or(l.low, |(bottom, _)| bottom * step);
    let high = |l: &FrameLine| l.drawn.map_or(l.high, |(_, top)| top * step);
    // In a frame each line's ink stands on its own position, one pitch above the next.
    let top = lines
        .iter()
        .enumerate()
        .map(|(row, l)| high(l) - low(l) - row as f64 * pitch)
        .fold(high(first) - low(first), f64::max);
    let bottom = -below;
    // Altium stands each line's ink on its own position, KiCad spaces the baselines evenly, and a
    // letter that reaches below its baseline moves that line's baseline up in Altium. So we match
    // the baseline of the line that the anchor holds: the first line's at the top, the last line's
    // at the bottom, and the middle of the two in the center.
    let (altium, kicad) = match text.anchor.vertical {
        VerticalAnchor::Top => (-top - low(first), TOP_BASELINE * size),
        VerticalAnchor::Center => {
            // The position of the first line's ink bottom, from the anchor.
            let rise = -(bottom + top) / 2.0;
            let middle = rise - (below + low(first) + low(last)) / 2.0;
            (middle, CENTER_BASELINE * size)
        }
        VerticalAnchor::Bottom => (-low(last), BOTTOM_BASELINE * size),
        VerticalAnchor::Baseline => return None,
    };
    // KiCad puts every line at one place, so take the edge of the block, or in the center the
    // middle of what the lines need.
    let dx = across_range(text.anchor.horizontal, lines).map_or(0.0, |(low, high)| {
        match text.anchor.horizontal {
            HorizontalAnchor::Left => high,
            HorizontalAnchor::Center => (low + high) / 2.0,
            HorizontalAnchor::Right => low,
        }
    });
    Some((dx, altium - kicad))
}

/// The text without the spaces at the end of its lines and the empty lines at its end, when
/// that changes it and leaves a letter. KiCad counts the spaces in a line's width.
fn trimmed(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.split('\n').map(str::trim_end).collect();
    let joined = lines.join("\n");
    let joined = joined.trim_end();
    (!joined.is_empty() && joined != text).then(|| joined.to_string())
}

/// The font size of a text of a Circuit JSON file that stayed a text. Its letters are Circuit
/// JSON's own, so the capitals' height that the reader took from the size gives it back.
#[cfg(feature = "tscircuit")]
fn own_font_size(circuit_json: bool, text: &Text) -> Option<f64> {
    (circuit_json && text.line_pitch.is_some()).then(|| text.height / tscircuit_json::SILK_CAPITAL)
}

#[cfg(not(feature = "tscircuit"))]
fn own_font_size(_: bool, _: &Text) -> Option<f64> {
    None
}

/// Writes the lines of each framed text into the document and, for a file made from an Altium
/// board, moves each text to where Altium draws it.
pub(crate) fn fit_texts(
    source: &board_model::ReadOutcome,
    altium: bool,
    kicad: bool,
    circuit_json: bool,
    system: &SystemFonts,
    document: &mut Document,
) {
    let mut notes = Vec::new();
    // The paths of the adapter's notes that the move makes untrue.
    let mut placed = Vec::new();
    // The texts we moved for Circuit JSON, and the farthest of those moves.
    let mut anchored = Vec::new();
    let mut far = 0.0f64;
    // The texts whose letters Circuit JSON has lower than the source, and the most by which.
    let mut lower = Vec::new();
    let mut short = 0.0f64;
    let mut local = LocalFonts {
        system,
        found: Vec::new(),
        bytes: 0,
    };
    for (board_id, out_board) in &mut document.boards {
        for (index, text) in source.board.texts.iter().enumerate() {
            let id = format!("text-{index}");
            let Some(out) = out_board.texts.get_mut(&id) else {
                continue;
            };
            if out.expression.is_some() || out.text != text.content {
                continue;
            }
            let path = format!("/boards/{board_id}/texts/{id}");
            let framed = text.wrap_width.is_some();
            // The name of the font, when only this computer has its file.
            let mut installed = None;
            let mut rows = framed
                .then(|| {
                    let face = match &text.font {
                        TextFont::TrueType { name, .. }
                            if board_text::embedded_face(&source.fonts, text).is_none() =>
                        {
                            installed = Some(name);
                            local.face(&text.font)
                        }
                        _ => None,
                    };
                    rows(text, &source.fonts, face)
                })
                .flatten();
            if let Some(rows) = &rows {
                if let Some(name) = installed {
                    notes.push(
                        Note::new(
                            "target.intent_flattened",
                            Stage::Encode,
                            local_font_note(name),
                        )
                        .with_path(format!("{path}/font")),
                    );
                }
                out.text = rows.lines.join("\n");
                out.wrap_width = None;
                notes.push(
                    Note::new("target.intent_flattened", Stage::Encode, BROKEN)
                        .with_path(format!("{path}/wrap_width")),
                );
            }
            let layer = out_board.layers.get(&out.layer).map(|l| l.kind);
            let written = matches!(
                layer,
                Some(
                    LayerKind::Silkscreen
                        | LayerKind::Copper
                        | LayerKind::Fabrication
                        | LayerKind::Mechanical
                )
            );
            // We know what a height means for Altium's and KiCad's texts alone; a KiCad text
            // is the one with a line pitch.
            if let Some(size) = own_font_size(circuit_json, text) {
                out.size = size;
            } else if !kicad && written && (altium || text.line_pitch.is_some()) {
                match resize_for_circuit_json(text, &source.fonts, out) {
                    Resized::AsTheSource => {}
                    Resized::Lower(by) => {
                        short = short.max(by);
                        lower.push(format!("{path}/size"));
                    }
                    Resized::Unknown(why) => notes.push(
                        Note::new("geometry.approximated", Stage::Encode, why)
                            .with_path(format!("{path}/size"))
                            .with_disposition(dutchman_board_core::Disposition::Approximated),
                    ),
                }
            }
            if altium && !kicad {
                if let Some((x, y)) = layer.and_then(|kind| circuit_json_anchor(text, out, kind)) {
                    far = far.max(x.hypot(y));
                    let x = if text.mirrored { -x } else { x };
                    let (sin, cos) = text.rotation_deg.to_radians().sin_cos();
                    // From the source's point: the adapter may have moved the document's.
                    out.position.x = text.at.x + x * cos - y * sin;
                    out.position.y = text.at.y + x * sin + y * cos;
                    placed.push(format!("{path}/position"));
                    anchored.push(format!("{path}/position"));
                } else if moved_to_the_bottom(text) {
                    // The adapter moved it to its bottom for KiCad and says nothing.
                    notes.push(
                        Note::new(
                            "geometry.approximated",
                            Stage::Encode,
                            board_neutral::PLACED_BY_BASELINE,
                        )
                        .with_path(format!("{path}/position"))
                        .with_disposition(dutchman_board_core::Disposition::Approximated),
                    );
                }
            }
            // A frame whose lines we do not know stays where the adapter put it.
            if !(altium && kicad) || framed != rows.is_some() {
                continue;
            }
            let shift = match text.font {
                TextFont::Stroke {
                    width,
                    font: StrokeFont::Default | StrokeFont::SansSerif | StrokeFont::Serif,
                } if width > 0.0 => {
                    let lines: Vec<String> = match &rows {
                        Some(rows) => rows.lines.clone(),
                        None => text.content.split('\n').map(str::to_string).collect(),
                    };
                    if framed && lines.len() > 1 {
                        notes.push(
                            Note::new("target.intent_flattened", Stage::Encode, SPACED)
                                .with_path(format!("{path}/line_spacing")),
                        );
                    }
                    let extension = rows.as_ref().map_or(0.0, |r| r.extension);
                    let shift = stroke_shift(text, width, &lines, extension);
                    if shift.is_some() {
                        placed.push(format!("{path}/position"));
                    }
                    shift
                }
                TextFont::TrueType { .. } => {
                    let size = out.kicad_size();
                    // The box of a knockout text holds its spaces, so we leave that text alone.
                    let cut = (!text.knockout).then(|| trimmed(&out.text)).flatten();
                    if let Some(cut) = cut {
                        out.text = cut;
                        notes.push(
                            Note::new("target.intent_flattened", Stage::Encode, TRIMMED)
                                .with_path(format!("{path}/text")),
                        );
                        if let Some((lines, _)) = rows.as_mut().and_then(|r| r.truetype.as_mut()) {
                            for line in lines {
                                line.right -= line.trailing;
                            }
                        }
                    }
                    rows.as_ref()
                        .and_then(|r| r.truetype.as_ref())
                        .and_then(|(lines, pitch)| {
                            let lines = lettered(lines)?;
                            if across_error(text.anchor.horizontal, lines) > LINE_TOLERANCE {
                                notes.push(
                                    Note::new("target.intent_flattened", Stage::Encode, UNEVEN)
                                        .with_path(format!("{path}/position")),
                                );
                            }
                            if lines.len() > 1 {
                                // The writer states this spacing as a multiple of KiCad's own.
                                let ratio = pitch / (KICAD_TRUETYPE_PITCH * size);
                                out.line_spacing =
                                    Some(ratio * KICAD_LINE_PITCH / KICAD_EM_PER_SIZE);
                            }
                            truetype_shift(text, size, lines, *pitch)
                        })
                }
                TextFont::Stroke { .. } => None,
            };
            if let Some((x, y)) = shift {
                let x = if text.mirrored { -x } else { x };
                let (sin, cos) = text.rotation_deg.to_radians().sin_cos();
                out.position.x += x * cos - y * sin;
                out.position.y += x * sin + y * cos;
            }
        }
    }
    for path in anchored {
        let mut note = Note::new("geometry.approximated", Stage::Encode, anchor_note(far))
            .with_path(path)
            .with_disposition(dutchman_board_core::Disposition::Approximated);
        note.method = Some("letter edges on the anchor".into());
        note.error_bound = Some(far);
        notes.push(note);
    }
    #[cfg(feature = "tscircuit")]
    for path in lower {
        let mut note = Note::new("geometry.approximated", Stage::Encode, lower_note(short))
            .with_path(path)
            .with_disposition(dutchman_board_core::Disposition::Approximated);
        note.method = Some("length held".into());
        note.error_bound = Some(short);
        notes.push(note);
    }
    #[cfg(not(feature = "tscircuit"))]
    let _ = (lower, short);
    // A counted note can name texts that moved and texts that did not. Those that did not keep
    // the words as they are.
    let placed: BTreeSet<String> = placed.into_iter().collect();
    let mut unmoved = Vec::new();
    document.notes.retain_mut(|note| {
        if !note.message.contains(board_neutral::PLACED_BY_BASELINE) {
            return true;
        }
        let (moved, kept): (Vec<String>, Vec<String>) =
            (note.field_paths.drain(..)).partition(|p| placed.contains(p));
        if moved.is_empty() {
            note.field_paths = kept;
            return true;
        }
        if !kept.is_empty() {
            let mut same = note.clone();
            same.count = kept.len() as u64;
            same.field_paths = kept;
            unmoved.push(same);
        }
        note.count = moved.len() as u64;
        note.field_paths = moved;
        note.message = note
            .message
            .replace(board_neutral::PLACED_BY_BASELINE, "")
            .trim()
            .to_string();
        !note.message.is_empty()
    });
    document.notes.append(&mut unmoved);
    document
        .notes
        .append(&mut dutchman_board_core::gather(notes));
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use board_model::TextAnchor;

    fn line(left: f64, right: f64, trailing: f64, low: f64, high: f64) -> FrameLine {
        FrameLine {
            text: String::new(),
            left,
            right,
            trailing,
            low,
            high,
            drawn: None,
        }
    }

    fn outline_text(horizontal: HorizontalAnchor) -> Text {
        Text {
            layer: 0,
            at: Point { x: 10.0, y: 10.0 },
            content: "A\n".into(),
            height: 2.0,
            width: None,
            rotation_deg: 0.0,
            mirrored: false,
            anchor: TextAnchor {
                horizontal,
                vertical: VerticalAnchor::Bottom,
            },
            line_pitch: None,
            wrap_width: Some(10.0),
            font: TextFont::TrueType {
                name: "Made Up".into(),
                bold: false,
                italic: false,
            },
            knockout_shape: None,
            knockout_frame: None,
            knockout: false,
            knockout_margin: None,
            component: None,
        }
    }

    /// An empty line at the end has no letters, so it moves nothing: the letters of the line
    /// above start at the position and stand on it.
    #[test]
    fn an_empty_last_line_does_not_move_an_outline_text() {
        let lines = [line(0.1, 0.2, 0.0, 0.0, 1.4), line(0.0, 0.0, 0.0, 0.0, 0.0)];
        let (x, y) =
            truetype_shift(&outline_text(HorizontalAnchor::Left), 1.0, &lines, 2.0).unwrap();
        assert!((x + 0.1).abs() < 1e-9, "{x}");
        assert!((y + BOTTOM_BASELINE).abs() < 1e-9, "{y}");
        assert!(across_error(HorizontalAnchor::Left, &lines) < 1e-9);
    }

    /// A letter that the font puts 0.01 mm below its baseline and KiCad draws 5 steps below it
    /// moves the text up by those 5 steps.
    #[test]
    fn an_outline_text_stands_where_kicad_draws_its_letters() {
        let step = KICAD_EM_PER_SIZE / KICAD_STEPS_PER_EM;
        let mut lines = [line(0.0, 0.0, 0.0, -0.01, 1.4)];
        lines[0].drawn = Some((-5.0, 358.0));
        let (_, y) =
            truetype_shift(&outline_text(HorizontalAnchor::Left), 1.0, &lines, 2.0).unwrap();
        assert!((y - (5.0 * step - BOTTOM_BASELINE)).abs() < 1e-9, "{y}");
    }

    /// Spaces at the end of lines and empty lines at the end go; spaces in front stay.
    #[test]
    fn the_ends_of_lines_lose_their_spaces() {
        assert_eq!(trimmed(" AB \nC \n").as_deref(), Some(" AB\nC"));
        assert_eq!(trimmed("AB\n\nC"), None);
        assert_eq!(trimmed("  "), None);
    }

    /// Two centered lines whose letters lie 0.1 and 0.3 mm from the middle of their advances
    /// move by 0.2 mm, and each stays 0.1 mm from its place.
    #[test]
    fn centered_lines_that_differ_stay_off_by_half_their_difference() {
        let lines = [line(0.0, 0.2, 0.0, 0.0, 1.4), line(0.0, 0.6, 0.0, 0.0, 1.4)];
        let (x, _) =
            truetype_shift(&outline_text(HorizontalAnchor::Center), 1.0, &lines, 2.0).unwrap();
        assert!((x - 0.2).abs() < 1e-9, "{x}");
        assert!((across_error(HorizontalAnchor::Center, &lines) - 0.1).abs() < 1e-9);
    }

    /// "CM" and "CT" centered in a frame, 1 mm high, in the Default stroke font. In KiCad 10.0.9
    /// with a 0.125 pen the ink of a centered "CM" spans -0.943452 to 0.895833 from its
    /// position and that of "CT" -0.752976 to 0.848214: their middles lie -0.023810 (-1/42) and
    /// 0.047619 (1/21) from it, so we move them that far back.
    #[test]
    fn a_centered_stroke_frame_is_centered_by_its_ink() {
        for (content, wanted) in [("CM", 1.0 / 42.0), ("CT", -1.0 / 21.0)] {
            let text = Text {
                layer: 0,
                at: Point { x: 10.0, y: 10.0 },
                content: content.into(),
                height: 1.0,
                width: None,
                rotation_deg: 0.0,
                mirrored: false,
                anchor: TextAnchor {
                    horizontal: HorizontalAnchor::Center,
                    vertical: VerticalAnchor::Center,
                },
                line_pitch: None,
                wrap_width: Some(10.0),
                font: TextFont::Stroke {
                    width: 0.125,
                    font: StrokeFont::Default,
                },
                knockout_shape: None,
                knockout_frame: None,
                knockout: false,
                knockout_margin: None,
                component: None,
            };
            let (dx, _) = stroke_shift(&text, 0.125, &[content.to_string()], 0.0).unwrap();
            assert!((dx - wanted).abs() < 0.001, "{content}: {dx}");
        }
    }

    /// A framed text in IBM Plex Sans, whose file no board gives us: with our copy of the font as
    /// the computer's we break its two words over two lines of a 3 mm frame (a word is never
    /// split); without any font folder we have no lines.
    #[test]
    fn a_font_of_this_computer_breaks_the_lines_of_a_frame() {
        let text = Text {
            layer: 0,
            at: Point { x: 10.0, y: 10.0 },
            content: "HHHH HHHH".into(),
            height: 1.0,
            width: None,
            rotation_deg: 0.0,
            mirrored: false,
            anchor: TextAnchor::default(),
            line_pitch: None,
            wrap_width: Some(3.0),
            font: TextFont::TrueType {
                name: "IBM Plex Sans".into(),
                bold: false,
                italic: false,
            },
            knockout_shape: None,
            knockout_frame: None,
            knockout: false,
            knockout_margin: None,
            component: None,
        };
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let installed = SystemFonts {
            roots: vec![folder.join("../../assets/social/fonts")],
        };
        for (system, wanted) in [
            (
                installed,
                Some(vec!["HHHH".to_string(), "HHHH".to_string()]),
            ),
            (SystemFonts::default(), None),
        ] {
            let mut local = LocalFonts {
                system: &system,
                found: Vec::new(),
                bytes: 0,
            };
            let lines = rows(&text, &[], local.face(&text.font)).map(|r| r.lines);
            assert_eq!(lines, wanted);
        }
    }
}

/// The sizes of texts in Circuit JSON, with the numbers of our boards' fonts.
#[cfg(all(test, feature = "tscircuit"))]
#[allow(clippy::unwrap_used)]
mod letter_size_tests {
    use super::*;

    fn text(content: &str, height: f64, font: TextFont) -> Text {
        Text {
            layer: 0,
            at: Point { x: 10.0, y: 10.0 },
            content: content.into(),
            height,
            width: None,
            rotation_deg: 0.0,
            mirrored: false,
            anchor: board_model::TextAnchor::default(),
            line_pitch: None,
            wrap_width: None,
            font,
            knockout_shape: None,
            knockout_frame: None,
            knockout: false,
            knockout_margin: None,
            component: None,
        }
    }

    fn stroke(font: StrokeFont, width: f64) -> TextFont {
        TextFont::Stroke { width, font }
    }

    fn size(text: &Text, today: f64) -> (f64, f64) {
        let of = letter_measures(text, &[]).unwrap();
        letter_size(today, false, &of, &text.content)
    }

    fn near(found: f64, expected: f64, within: f64) {
        assert!((found - expected).abs() <= within, "{found} {expected}");
    }

    #[test]
    fn a_default_text_is_as_high_as_the_source() {
        // TEST is 6 percent longer at this size, within the tolerance: 2 / 0.677974.
        let (found, short) = size(&text("TEST", 2.0, stroke(StrokeFont::Default, 0.2)), 2.0);
        near(found, 2.949966, 1e-6);
        near(short, 0.0, 1e-9);
    }

    #[test]
    fn a_sans_serif_text_is_no_longer_than_the_source() {
        // Altium's Gerber of all-features has "Sans", 0.7 mm high, 2.1262 long.
        let (found, short) = size(&text("Sans", 0.7, stroke(StrokeFont::SansSerif, 0.1)), 0.7);
        near(found, 2.1262 * 1.095 / 2.509751, 0.01);
        near(short, 0.7 - found * 0.677974, 1e-6);
    }

    #[test]
    fn a_kicad_stroke_text_is_as_long_as_kicads_h() {
        // docs/kicad-text-metrics.md: an H 1 mm high is 0.5714 wide between its pen lines.
        let mut h = text("H", 1.0, stroke(StrokeFont::KiCad, 0.15));
        h.line_pitch = Some(KICAD_LINE_PITCH);
        let (found, _) = size(&h, 1.0);
        near(found, 0.5714 * 1.095 / 0.468262, 0.002);
    }

    #[test]
    fn a_text_without_widths_is_as_high_as_the_source() {
        let unknown = text("T\u{3a9}", 2.0, stroke(StrokeFont::Default, 0.2));
        let of = letter_measures(&unknown, &[]).unwrap();
        assert_eq!(of.length, None);
        near(
            letter_size(2.0, false, &of, &unknown.content).0,
            2.949966,
            1e-6,
        );
        let font = TextFont::TrueType {
            name: "Made Up".into(),
            bold: false,
            italic: false,
        };
        assert!(letter_measures(&text("T", 2.0, font), &[]).is_none());
    }

    #[test]
    fn several_lines_are_no_higher_than_the_source_and_never_smaller_than_before() {
        let of = LetterMeasures {
            capital: 1.0,
            length: None,
            block: Some(2.6),
        };
        near(
            letter_size(1.0, false, &of, "E\nTE").0,
            2.6 / (0.677974 + 1.152),
            1e-6,
        );
        near(letter_size(2.0, false, &of, "E\nTE").0, 2.0, 1e-9);
    }
}
