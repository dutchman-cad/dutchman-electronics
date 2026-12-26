//! Text orientation measured in exported legend artwork; see docs/eagle/format-notes.md.
use board_model::{HorizontalAnchor, Text, VerticalAnchor};

/// The measured right-angle cases keep the box and reverse both anchor directions. A spin
/// text keeps its saved frame. Mirrored and oblique cases still need exported references.
pub(super) fn adjust(text: &mut Text, spin: bool) {
    if spin || text.mirrored || !matches!(text.rotation_deg, 180.0 | 270.0) {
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
