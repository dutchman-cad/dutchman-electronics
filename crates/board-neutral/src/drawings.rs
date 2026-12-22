//! What a drawing, a text, and the layer it lies on keep: the part they belong to, the pen and the
//! font, and the purpose of the layer. A note names only what the document does not hold.
use board_model as b;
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
    Some(format!(
        "The document does not say of this layer {}.",
        b::english_list(&lost, b::Conjunction::Or)
    ))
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

/// What the document does not hold of a text; `None` when nothing is lost.
pub(crate) fn text_losses(text: &b::Text, copper: bool) -> Option<String> {
    let mut lost: Vec<String> = Vec::new();
    if text.anchor.vertical == b::VerticalAnchor::Baseline {
        lost.push(
            "It is placed by its baseline, which the document does not have, so its place is that \
             of its bottom edge."
                .into(),
        );
    }
    if let b::TextFont::TrueType { name, .. } = &text.font {
        if name.trim().is_empty() {
            lost.push(
                "Its TrueType font has no name, so a program draws its letters in another one."
                    .into(),
            );
        } else {
            let name: String = name.chars().take(MAX_NAME).collect();
            lost.push(format!(
                "The document names its font {name:?} but does not hold the font's file."
            ));
        }
        // Only a KiCad text has a line pitch. No other source measures a TrueType text as KiCad
        // does, and our boards prove the ratio for one font family only, so nothing is scaled.
        if text.line_pitch.is_none() {
            lost.push(
                "Its height and place are those of the source, which measures TrueType text \
                 differently from KiCad, so its letters can differ in size and place there."
                    .into(),
            );
        }
    }
    let own_box = text.knockout_margin.is_some()
        || text.knockout_shape.is_some()
        || text.knockout_frame.is_some();
    if text.knockout && own_box {
        lost.push("The size of the box behind the knockout text is not kept.".into());
    }
    if copper {
        lost.push(
            "It is on copper in KiCad's own stroke font: a program that draws other letters may \
             let them touch other copper."
                .into(),
        );
    }
    (!lost.is_empty()).then(|| lost.join(" "))
}

/// The most characters of a font name that a note repeats.
const MAX_NAME: usize = 40;
