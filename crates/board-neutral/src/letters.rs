//! Text on a copper layer. Its ink is copper, so it must keep the shape it has in the source.
//!
//! A program that opens the board draws editable text in a font of its own choice. On silkscreen
//! that only looks different; on copper, wider letters can run over a track. So a text on copper
//! becomes the outlines of its letters when the board embeds its font, and it is left out, with a
//! note, when we do not know its letters exactly. Only KiCad's own stroke font stays text: a KiCad
//! board draws it in the same letters again.
use super::{path_of, Limits};
use board_model as b;
use board_text::Outlined;
use dutchman_board_core::{BudgetExceeded, Disposition, Note, Stage};
use dutchman_board_model as n;

/// Millimeters: the most the straight edges of a letter stray from its curves.
const TOLERANCE: f64 = 0.001;
/// A curve takes 256 straight pieces at most, so letters over 50 mm high get a wider tolerance.
const HEIGHT_PER_TOLERANCE: f64 = 50_000.0;
/// The most letters drawn for all texts on copper of one board.
const MAX_LETTERS: usize = 20_000;
/// The most points of all these letters together.
const MAX_POINTS: usize = 400_000;
/// Work units for opening the font of one text.
const FONT_WORK: usize = 1_000;
/// The most characters of a text or a font name that a note repeats.
const MAX_SHOWN: usize = 40;

/// What becomes of one text on copper.
pub(crate) enum Letters {
    /// The areas of its letters, and how far their edges may stray from the curves, in mm. A text
    /// of a KiCad board has the points KiCad itself draws, and no such number.
    Areas(Vec<n::Region>, Option<f64>),
    /// It stays text in KiCad's own stroke font, with this pen.
    Editable(Pen),
    /// It is left out, for this reason.
    LeftOut(String),
}

/// What makes a KiCad stroke text as wide as it is.
pub(crate) struct Pen {
    pub width: Option<f64>,
    pub bold: bool,
    pub italic: bool,
}

/// Draws the texts on copper of one board, within limits for all of them together.
pub(crate) struct Drawer<'a> {
    fonts: &'a [b::EmbeddedFont],
    letters: usize,
    points: usize,
}

/// The start of a string that may be very long, in quotes.
fn shown(text: &str) -> String {
    let mut start: String = text.chars().take(MAX_SHOWN).collect();
    if text.chars().nth(MAX_SHOWN).is_some() {
        start.push('…');
    }
    format!("{start:?}")
}

/// The pen of a text in KiCad's stroke font; `None` for every other font.
fn kicad_pen(font: &b::TextFont) -> Option<Pen> {
    let b::TextFont::Stroke { width, font } = font else {
        return None;
    };
    let (bold, italic) = match font {
        b::StrokeFont::KiCad => (false, false),
        b::StrokeFont::KiCadBold => (true, false),
        b::StrokeFont::KiCadItalic => (false, true),
        b::StrokeFont::KiCadBoldItalic => (true, true),
        b::StrokeFont::Default | b::StrokeFont::SansSerif | b::StrokeFont::Serif => return None,
    };
    Some(Pen {
        // Zero stands for the pen the font takes by itself.
        width: (*width > 0.0).then_some(*width),
        bold,
        italic,
    })
}

/// Whether a text box may break a line of this text, which only the font's widths tell.
fn may_wrap(text: &b::Text) -> bool {
    let spaced = |line: &str| line.trim().contains(char::is_whitespace);
    text.wrap_width.is_some() && text.content.lines().any(spaced)
}

fn left_out(reason: impl Into<String>) -> Letters {
    Letters::LeftOut(reason.into())
}

/// Why the letters that were drawn are not all of the text, if so.
fn incomplete(drawn: &Outlined) -> Option<String> {
    if drawn.cut > 0 {
        Some(format!(
            "it is longer than the {} characters we draw",
            board_text::MAX_CHARS
        ))
    } else if drawn.missing > 0 {
        Some(format!(
            "its font has no letter for {} of its characters",
            drawn.missing
        ))
    } else if drawn.over_budget > 0 {
        Some(beyond_limit())
    } else if drawn.failed > 0 {
        Some(format!("we cannot draw {} of its letters", drawn.failed))
    } else if drawn.areas.is_empty() {
        Some("its letters have no ink".into())
    } else {
        None
    }
}

fn beyond_limit() -> String {
    format!(
        "the texts on copper of this board have more than {MAX_LETTERS} letters or {MAX_POINTS} \
         points"
    )
}

/// One closed line of points as a contour.
fn contour(line: &geo::LineString) -> b::Contour {
    let at = |c: geo::Coord| b::Point { x: c.x, y: c.y };
    b::Contour {
        segments: line
            .lines()
            .map(|l| b::Segment::Line {
                from: at(l.start),
                to: at(l.end),
            })
            .collect(),
    }
}

fn region(area: &geo::Polygon) -> n::Region {
    let holes: Vec<_> = area.interiors().iter().map(contour).collect();
    super::region(&contour(area.exterior()), &holes)
}

impl<'a> Drawer<'a> {
    pub(crate) fn new(fonts: &'a [b::EmbeddedFont]) -> Self {
        Drawer {
            fonts,
            letters: 0,
            points: 0,
        }
    }

    /// Decides about one text on a layer of this kind, and draws its letters. An error means
    /// that the work of the conversion is spent.
    pub(crate) fn draw(
        &mut self,
        text: &b::Text,
        kind: b::LayerKind,
        limits: &mut Limits,
    ) -> Result<Letters, BudgetExceeded> {
        if kind == b::LayerKind::Plane {
            return Ok(left_out(
                "we do not know whether text on a plane layer is copper or is cut from it",
            ));
        }
        let name = match &text.font {
            b::TextFont::TrueType { name, .. } => name,
            b::TextFont::Stroke { .. } => {
                return Ok(match kicad_pen(&text.font) {
                    Some(_) if may_wrap(text) => {
                        left_out("we do not know where its text box breaks the lines")
                    }
                    Some(pen) => Letters::Editable(pen),
                    None => left_out(
                        "it uses a stroke font of the design program, and we do not have its \
                         exact letters",
                    ),
                });
            }
        };
        if text.knockout {
            return Ok(left_out(
                "its letters are cut from a filled box, and we do not have the exact box",
            ));
        }
        limits
            .work
            .spend(FONT_WORK.saturating_add(self.fonts.len()) as u64)?;
        let Some(font) = board_text::embedded_face(self.fonts, text) else {
            return Ok(left_out(format!(
                "its font, {}, is not in the board file",
                shown(name)
            )));
        };
        let letters = text.content.chars().take(board_text::MAX_CHARS).count();
        limits.work.spend(letters as u64)?;
        self.letters = self.letters.saturating_add(letters);
        let left = MAX_POINTS.saturating_sub(self.points);
        if self.letters > MAX_LETTERS || left == 0 {
            return Ok(left_out(beyond_limit()));
        }
        let tolerance = (text.height / HEIGHT_PER_TOLERANCE).max(TOLERANCE);
        let drawn = match board_text::outline_within(text, &font.data, 0, left, tolerance) {
            Ok(Some(drawn)) => drawn,
            Ok(None) => return Ok(left_out("its height, place, or turn is not usable")),
            Err(_) => {
                return Ok(left_out(format!(
                    "the file of its font, {}, is not usable",
                    shown(name)
                )))
            }
        };
        // Uniting the contours of a letter can add points where they cross.
        let points = drawn
            .areas
            .iter()
            .flat_map(|a| std::iter::once(a.exterior()).chain(a.interiors()))
            .fold(0_usize, |sum, line| sum.saturating_add(line.0.len()))
            .max(drawn.points);
        self.points = self.points.saturating_add(points);
        limits.work.spend(points as u64)?;
        if points > left {
            return Ok(left_out(beyond_limit()));
        }
        if let Some(reason) = incomplete(&drawn) {
            return Ok(left_out(reason));
        }
        let kicad = text.line_pitch.is_some();
        let areas = drawn.areas.iter().map(region).collect();
        Ok(Letters::Areas(areas, (!kicad).then_some(tolerance)))
    }
}

/// The note for a text that became the areas of its letters.
pub(crate) fn drawn_note(i: usize, text: &b::Text, tolerance: Option<f64>) -> Note {
    let message = format!(
        "The text {} is on copper, so it is written as the filled outlines of its letters and is \
         no longer editable.",
        shown(&text.content)
    );
    let mut note = Note::new("target.intent_flattened", Stage::Encode, message)
        .with_path(path_of(i))
        .with_disposition(Disposition::Substituted);
    if tolerance.is_some() {
        note.disposition = Disposition::Approximated;
        note.method = Some("chords".into());
        note.requested_tolerance = tolerance;
        note.error_bound = tolerance;
    }
    note
}

/// The note for a text that is left out.
pub(crate) fn left_out_note(i: usize, text: &b::Text, reason: &str) -> Note {
    let message = format!(
        "The text {} is on copper and is left out: {reason}. Other letters could touch other \
         copper. It is {:.3} mm high at ({:.3}, {:.3}) mm.",
        shown(&text.content),
        text.height,
        text.at.x,
        text.at.y
    );
    Note::new("target.feature_dropped", Stage::Encode, message).with_path(path_of(i))
}
