//! Text orientation measured in exported legend artwork; see docs/eagle/format-notes.md.
use board_model::{HorizontalAnchor, Text, VerticalAnchor};

/// A text whose saved turn is 180 or 270 degrees, mirrored or not, is printed a further half
/// turn inside its box, so we reverse both anchor directions and keep the point. A spin text
/// keeps its saved turn. Oblique turns are not measured and keep it too.
pub(super) fn adjust(text: &mut Text, spin: bool) {
    // The model mirrors a text before it turns it, so a mirrored text holds the negated turn.
    let saved = if text.mirrored {
        (360.0 - text.rotation_deg).rem_euclid(360.0)
    } else {
        text.rotation_deg
    };
    if spin || !matches!(saved, 180.0 | 270.0) {
        return;
    }
    text.rotation_deg = (text.rotation_deg + 180.0).rem_euclid(360.0);
    text.anchor.horizontal = match text.anchor.horizontal {
        HorizontalAnchor::Left => HorizontalAnchor::Right,
        HorizontalAnchor::Right => HorizontalAnchor::Left,
        HorizontalAnchor::Center => HorizontalAnchor::Center,
    };
    text.anchor.vertical = match text.anchor.vertical {
        VerticalAnchor::Bottom => VerticalAnchor::Top,
        VerticalAnchor::Top => VerticalAnchor::Bottom,
        VerticalAnchor::Center => VerticalAnchor::Center,
        VerticalAnchor::Baseline => VerticalAnchor::Baseline,
    };
}
