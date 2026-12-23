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

use board_model::{
    EmbeddedFont, HorizontalAnchor, Point, StrokeFont, Text, TextFont, VerticalAnchor,
    KICAD_LINE_PITCH,
};
use board_text::FrameLine;
use dutchman_board_core::{Note, Stage};
use dutchman_board_model::{Document, KICAD_EM_PER_SIZE};
use std::collections::BTreeSet;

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

const BROKEN: &str = "The lines are broken where the source's text frame breaks them. The frame \
    is not kept, so an edited text does not wrap again";
const SPACED: &str = "KiCad spaces the lines of its stroke font by its own rule, so they can lie \
    a little higher or lower than in the source";

/// The lines of a framed text, or `None` when we do not have the widths of its letters.
struct Rows {
    lines: Vec<String>,
    /// How far the frame reaches past its stored width, in mm.
    extension: f64,
    /// The ink of each line and the distance between lines, for a TrueType font.
    truetype: Option<(Vec<FrameLine>, f64)>,
}

fn rows(text: &Text, fonts: &[EmbeddedFont]) -> Option<Rows> {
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
            let font = board_text::embedded_face(fonts, text)?;
            let (lines, pitch) = board_text::frame_lines(text, &font.data).ok()??;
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
    rows(text, fonts).map(|rows| (rows.lines, rows.extension))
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
        HorizontalAnchor::Center => extension / 2.0,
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

/// The same for a TrueType text in a frame, which KiCad writes at `size`.
fn truetype_shift(text: &Text, size: f64, lines: &[FrameLine], pitch: f64) -> Option<(f64, f64)> {
    let below = lines.len().saturating_sub(1) as f64 * pitch;
    let (first, last) = (lines.first()?, lines.last()?);
    // In a frame each line's ink stands on its own position, one pitch above the next.
    let top = lines
        .iter()
        .enumerate()
        .map(|(row, l)| l.high - l.low - row as f64 * pitch)
        .fold(first.high - first.low, f64::max);
    let bottom = -below;
    // The last line's baseline, Altium's and KiCad's, from the position.
    let (rise, kicad) = match text.anchor.vertical {
        VerticalAnchor::Top => (-top, TOP_BASELINE * size - below),
        VerticalAnchor::Center => (-(bottom + top) / 2.0, CENTER_BASELINE * size - below / 2.0),
        VerticalAnchor::Bottom => (-bottom, BOTTOM_BASELINE * size),
        VerticalAnchor::Baseline => return None,
    };
    let altium = rise + bottom - last.low;
    let edge = |f: fn(&FrameLine) -> f64| lines.iter().map(f).fold(f64::INFINITY, f64::min);
    let dx = match text.anchor.horizontal {
        HorizontalAnchor::Left => -edge(|l| l.left),
        HorizontalAnchor::Center => 0.0,
        HorizontalAnchor::Right => edge(|l| l.right),
    };
    Some((dx, altium - kicad))
}

/// Writes the lines of each framed text into the document and, for a KiCad board made from an
/// Altium board, moves each text to where Altium draws it.
pub(crate) fn fit_texts(
    source: &board_model::ReadOutcome,
    altium: bool,
    kicad: bool,
    document: &mut Document,
) {
    let mut notes = Vec::new();
    // The paths of the adapter's notes that the move makes untrue.
    let mut placed = Vec::new();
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
            let rows = framed.then(|| rows(text, &source.fonts)).flatten();
            if let Some(rows) = &rows {
                out.text = rows.lines.join("\n");
                out.wrap_width = None;
                notes.push(
                    Note::new("target.intent_flattened", Stage::Encode, BROKEN)
                        .with_path(format!("{path}/wrap_width")),
                );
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
                        placed.push(format!("/texts/{index}"));
                    }
                    shift
                }
                TextFont::TrueType { .. } => {
                    let size = out.kicad_size();
                    rows.as_ref()
                        .and_then(|r| r.truetype.as_ref())
                        .and_then(|(lines, pitch)| {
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
