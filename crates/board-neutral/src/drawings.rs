//! What a drawing, a text, and the layer it lies on keep: the part they belong to, the pen and the
//! font, and the purpose of the layer. A note names only what the document does not hold.
use board_model as b;
use dutchman_board_core::{Disposition, Note, Stage};
use dutchman_board_model as n;

/// The font name the document has for KiCad's own stroke font.
const KICAD_FONT: &str = "KiCad Font";

/// The owner that stands for a part, by its place in [`b::Board::components`].
pub(crate) fn part(index: usize) -> n::ObjectRef {
    n::ObjectRef {
        kind: n::ObjectKind::Component,
        id: format!("component-{index}"),
    }
}

/// The kind of a layer that is no layer of the finished board but whose purpose the document has
/// a kind for. Both kinds have a side.
pub(crate) fn layer_kind(layer: &b::Layer) -> Option<&'static str> {
    if layer.kind != b::LayerKind::Other || layer.side.is_none() {
        return None;
    }
    match layer.purpose {
        Some(b::LayerPurpose::Courtyard) => Some("courtyard"),
        Some(b::LayerPurpose::Assembly) => Some("fabrication"),
        _ => None,
    }
}

/// The purposes of a layer that the document has a role for.
pub(crate) fn roles(layer: &b::Layer) -> &'static [&'static str] {
    match layer.purpose {
        Some(b::LayerPurpose::Assembly) => &["assembly"],
        Some(b::LayerPurpose::Dimensions) => &["dimensions"],
        Some(b::LayerPurpose::GluePoints) => &["adhesive"],
        _ => &[],
    }
}

/// The other layer of a pair. The document has only pairs in which each layer names the other.
pub(crate) fn partner(board: &b::Board, layer: usize) -> Option<usize> {
    let other = board.layers.get(layer)?.pair?;
    let back = board.layers.get(other)?.pair;
    (other != layer && back == Some(layer)).then_some(other)
}

/// What the document does not say of a layer; `None` when nothing is lost. The stack holds where
/// a layer lies, and the count of a layer's objects is no property of the design.
pub(crate) fn layer_losses(board: &b::Board, index: usize, layer: &b::Layer) -> Option<String> {
    let mut lost = Vec::new();
    let kept = layer_kind(layer).is_some() || !roles(layer).is_empty();
    if let Some(purpose) = layer.purpose.as_ref().filter(|_| !kept) {
        lost.push(format!("its purpose ({})", purpose.words()));
    }
    if layer.pair.is_some() && partner(board, index).is_none() {
        lost.push("the layer it is paired with".to_string());
    }
    if lost.is_empty() {
        return None;
    }
    Some(layer_note(&b::english_list(&lost, b::Conjunction::Or)))
}

fn layer_note(lost: &str) -> String {
    format!("The new file loses this about the layer: {lost}. Check the layer there.")
}

/// Takes out of `notes` what is not true of a KiCad board made from `board`: that the purpose of
/// a layer is lost, where the layer holds nothing, where it is KiCad's own layer of that purpose,
/// or where the purpose is the centers of parts, which KiCad takes from the position of each
/// footprint. One note may count several layers: it keeps those that lose their purpose, and goes
/// when none is left.
pub fn leave_out_kept_purposes(board: &b::Board, notes: &mut Vec<Note>) {
    notes.retain_mut(|note| {
        let before = note.field_paths.len();
        let message = &note.message;
        note.field_paths.retain(|path| {
            let index = path
                .strip_prefix("/layers/")
                .and_then(|i| i.parse::<usize>().ok());
            !index.is_some_and(|i| keeps(board, i, message))
        });
        let gone = before.saturating_sub(note.field_paths.len());
        note.count = note.count.saturating_sub(gone as u64);
        gone == 0 || !note.field_paths.is_empty()
    });
}

fn keeps(board: &b::Board, index: usize, message: &str) -> bool {
    let Some(layer) = board.layers.get(index) else {
        return false;
    };
    let Some(purpose) = &layer.purpose else {
        return false;
    };
    let only = layer_note(&format!("its purpose ({})", purpose.words()));
    if message != only || matches!(layer.kind, b::LayerKind::Copper | b::LayerKind::Plane) {
        return false;
    }
    // What KiCad's own layers of notes are for, as the KiCad reader says.
    let kicad = match layer.name.as_str() {
        "Dwgs.User" => Some("drawings"),
        "Cmts.User" => Some("comments"),
        "Eco1.User" => Some("eco 1"),
        "Eco2.User" => Some("eco 2"),
        "Margin" => Some("margin"),
        _ => None,
    };
    // A user layer of KiCad is a layer of documents, which is all that an IPC-2581 file says of one.
    let own = layer.kind == b::LayerKind::Other
        && (kicad == Some(purpose.words()) || purpose.words() == "document");
    let holds = board.texts.iter().any(|text| text.layer == index)
        || board.graphics.iter().any(|graphic| {
            let (b::Graphic::Path { layer, .. }
            | b::Graphic::Area { layer, .. }
            | b::Graphic::Line { layer, .. }
            | b::Graphic::Arc { layer, .. }) = graphic;
            *layer == index
        });
    own || !holds || *purpose == b::LayerPurpose::ComponentCenter
}

/// Gives a text the font, the pen, and the style that the document can hold. A TrueType font is
/// held by its name, without its file; one without a name states no font.
pub(crate) fn set_font(font: &b::TextFont, text: &mut n::Text) {
    let (bold, italic) = match font {
        b::TextFont::Stroke { width, font } => {
            use b::StrokeFont as F;
            // Zero stands for the pen the font takes by itself.
            text.pen_width = (*width > 0.0).then_some(*width);
            let name = match font {
                F::Default => "Default",
                F::SansSerif => "Sans Serif",
                F::Serif => "Serif",
                F::KiCad | F::KiCadBold | F::KiCadItalic | F::KiCadBoldItalic => KICAD_FONT,
            };
            text.font = Some(n::FontRef::Stroke {
                name: name.to_string(),
                namespace: None,
                version: None,
            });
            (
                matches!(font, F::KiCadBold | F::KiCadBoldItalic),
                matches!(font, F::KiCadItalic | F::KiCadBoldItalic),
            )
        }
        b::TextFont::TrueType { name, bold, italic } => {
            if !name.trim().is_empty() {
                text.font = Some(n::FontRef::TrueType {
                    resource: None,
                    name: name.clone(),
                });
            }
            (*bold, *italic)
        }
    };
    text.bold = bold.then_some(true);
    text.italic = italic.then_some(true);
}

/// The em per Altium height of a font whose file the board does not give: the middle of the
/// families we measured, 0.752 to 0.886.
const EM_PER_HEIGHT: f64 = 0.819;
/// How far a letter size can be off with [`EM_PER_HEIGHT`], in percent, across those families.
const EM_ERROR_PERCENT: u32 = 9;

/// The document's size of a TrueType text is the font's em. A KiCad text, which alone has a line
/// pitch, states its size in KiCad's measure. Another source states the height of the font's cell,
/// whose ratio to the em is in the font's file; without that file the ratio is estimated, and the
/// note says so.
pub(crate) fn set_size(
    index: usize,
    source: &b::Text,
    fonts: &[b::EmbeddedFont],
    text: &mut n::Text,
) -> Option<Note> {
    if !matches!(text.font, Some(n::FontRef::TrueType { .. })) {
        return None;
    }
    if source.line_pitch.is_some() {
        text.size = source.height * n::KICAD_EM_PER_SIZE;
        // The width is in the measure of the size.
        text.width = source.width.map(|w| w * n::KICAD_EM_PER_SIZE);
        text.line_spacing = text.line_spacing.map(|s| s / n::KICAD_EM_PER_SIZE);
        return None;
    }
    let known = board_text::embedded_face(fonts, source)
        .and_then(|font| board_text::altium_em_per_height(&font.data));
    text.size = source.height * known.unwrap_or(EM_PER_HEIGHT);
    if keeps_baseline(source) {
        // The document's anchor is at the bottom, which lies under the baseline: move it down, in
        // the text's own frame.
        let down = text.size / n::KICAD_EM_PER_SIZE * n::KICAD_BASELINE_ABOVE_BOTTOM;
        let (sin, cos) = text.rotation.to_radians().sin_cos();
        text.position.x += down * sin;
        text.position.y -= down * cos;
    }
    if known.is_some() {
        return None;
    }
    let mut note = Note::new(
        "geometry.approximated",
        Stage::Encode,
        format!(
            "The board does not include the file of this text's font, so we estimate the text \
             size. Its letters can be up to {EM_ERROR_PERCENT} percent larger or smaller than \
             on the original board."
        ),
    )
    .with_path(format!("/texts/{index}/size"))
    .with_disposition(Disposition::Approximated);
    note.method = Some("font ratio".into());
    note.error_bound = Some(text.size * f64::from(EM_ERROR_PERCENT) / 100.0);
    Some(note)
}

/// Whether the document can put this text's baseline where the source has it: a one-line text of
/// a TrueType font that is placed by its baseline, from a source other than KiCad. The baseline of
/// KiCad's own stroke font is not moved.
fn keeps_baseline(text: &b::Text) -> bool {
    matches!(&text.font, b::TextFont::TrueType { name, .. } if !name.trim().is_empty())
        && text.anchor.vertical == b::VerticalAnchor::Baseline
        && text.line_pitch.is_none()
        && !text.content.contains('\n')
}

/// The adapter's sentence on a text that it cannot place by its baseline.
pub const PLACED_BY_BASELINE: &str =
    "The original places this text by the line its letters stand on. The new file places it by \
     its bottom edge instead, so it can sit a little higher or lower.";

/// The path of a text in the document, by its place in [`b::Board::texts`]. A note on a text that is
/// in the document names the detail that changed, below this path.
pub(crate) fn text_path(index: usize) -> String {
    format!("/boards/board/texts/text-{index}")
}

/// One note for each detail of a text that the document holds in another way, or not at all, at
/// that detail. The text itself is there; a detail that changes its look counts as dropped.
pub(crate) fn text_losses(index: usize, text: &b::Text, copper: bool) -> Vec<Note> {
    let mut lost: Vec<(&str, String)> = Vec::new();
    if text.anchor.vertical == b::VerticalAnchor::Baseline && !keeps_baseline(text) {
        lost.push(("position", PLACED_BY_BASELINE.into()));
    }
    if let b::TextFont::TrueType { name, .. } = &text.font {
        let message = if name.trim().is_empty() {
            "The TrueType font of this text has no name, so the new file does not name it, and a \
             program draws the letters in another font."
                .into()
        } else {
            let name: String = name.chars().take(MAX_NAME).collect();
            format!(
                "The new file names the font {name:?} but does not include it. Install that \
                 font, or the letters can look different."
            )
        };
        lost.push(("font", message));
        // KiCad puts the first letter's side bearing after the anchor; other programs start the
        // ink at it.
        if text.line_pitch.is_none() && text.anchor.horizontal == b::HorizontalAnchor::Left {
            lost.push((
                "position",
                "This text can start a little farther along its line than on the original board: \
                 the new file does not take off the empty space beside its first letter."
                    .into(),
            ));
        }
    }
    let own_box = text.knockout_margin.is_some()
        || text.knockout_shape.is_some()
        || text.knockout_frame.is_some();
    if text.knockout && own_box {
        lost.push((
            "knockout",
            "The new file does not state the size of the box behind these cut-out letters, so it \
             can be different. Compare it with the original board."
                .into(),
        ));
    }
    if copper {
        lost.push((
            "font",
            "This text is on copper in KiCad's own stroke font. A program that does not have that \
             font draws other letters, and they may touch other copper."
                .into(),
        ));
    }
    let path = text_path(index);
    lost.into_iter()
        .map(|(field, message)| {
            Note::new("target.feature_dropped", Stage::Encode, message)
                .with_path(format!("{path}/{field}"))
        })
        .collect()
}

/// The most characters of a font name that a note repeats.
const MAX_NAME: usize = 40;
