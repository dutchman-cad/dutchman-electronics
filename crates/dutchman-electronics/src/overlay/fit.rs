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

const BROKEN: &str = "The lines are broken where the source's text frame breaks them. The frame \
    is not kept, so an edited text does not wrap again";
/// The most distinct fonts we look for on this computer for one board.
const MOST_LOCAL_FONTS: usize = 16;
/// The most bytes of found font files we hold at once.
const MOST_LOCAL_FONT_BYTES: usize = 64 << 20;
/// The most characters of a font name that a note repeats.
const MOST_NAME: usize = 40;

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
    // Altium stands each line's ink on its own position, KiCad spaces the baselines evenly, and a
    // letter that reaches below its baseline moves that line's baseline up in Altium. So we match
    // the baseline of the line that the anchor holds: the first line's at the top, the last line's
    // at the bottom, and the middle of the two in the center.
    let (altium, kicad) = match text.anchor.vertical {
        VerticalAnchor::Top => (-top - first.low, TOP_BASELINE * size),
        VerticalAnchor::Center => {
            // The position of the first line's ink bottom, from the anchor.
            let rise = -(bottom + top) / 2.0;
            let middle = rise - (below + first.low + last.low) / 2.0;
            (middle, CENTER_BASELINE * size)
        }
        VerticalAnchor::Bottom => (-last.low, BOTTOM_BASELINE * size),
        VerticalAnchor::Baseline => return None,
    };
    let edge = |f: fn(&FrameLine) -> f64| lines.iter().map(f).fold(f64::INFINITY, f64::min);
    let dx = match text.anchor.horizontal {
        HorizontalAnchor::Left => -edge(|l| l.left),
        // KiCad centers each line on its advance, Altium on its ink: take the shift in the middle
        // of the ones the lines need. A line without ink needs none.
        HorizontalAnchor::Center => {
            let (low, high) = lines
                .iter()
                .filter(|l| l.high > l.low)
                .map(|l| (l.right - l.left) / 2.0)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), d| {
                    (a.min(d), b.max(d))
                });
            if low <= high {
                (low + high) / 2.0
            } else {
                0.0
            }
        }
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
    system: &SystemFonts,
    document: &mut Document,
) {
    let mut notes = Vec::new();
    // The paths of the adapter's notes that the move makes untrue.
    let mut placed = Vec::new();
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
            let rows = framed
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

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use board_model::TextAnchor;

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
