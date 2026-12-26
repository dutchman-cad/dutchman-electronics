//! Stroke size measured in exported legend artwork; see docs/eagle/format-notes.md.
use board_model::{
    HorizontalAnchor, Text, TextFont, VerticalAnchor, TEXT_BASELINE_GAP, TEXT_BOX_HEIGHT,
    TEXT_CAP_GAP, TEXT_SIDE_GAP_PER_HEIGHT, TEXT_SIDE_GAP_PER_PEN,
};

/// How far the box of an Eagle text reaches past its last capital, as a share of the saved size.
const TRAILING_GAP_PER_SIZE: f64 = 0.2;

/// Saved size includes the pen. Fit our substitute's capital centerlines inside it and
/// compensate for the neutral model's box padding before mirroring and turning the offset.
pub(super) fn calibrate(text: &mut Text) {
    let TextFont::Stroke { width: pen, .. } = text.font else {
        return;
    };
    let trailing = TRAILING_GAP_PER_SIZE * text.height;
    text.height -= pen;
    let gap = TEXT_SIDE_GAP_PER_HEIGHT * text.height + TEXT_SIDE_GAP_PER_PEN * pen;
    let dx = match text.anchor.horizontal {
        HorizontalAnchor::Left => pen / 2.0 - gap,
        HorizontalAnchor::Right => gap - pen / 2.0 - trailing,
        HorizontalAnchor::Center => -trailing / 2.0,
    };
    let dy = match text.anchor.vertical {
        VerticalAnchor::Bottom => pen / 2.0 - TEXT_BASELINE_GAP * text.height,
        VerticalAnchor::Top => TEXT_CAP_GAP * text.height - pen / 2.0,
        VerticalAnchor::Center => (0.5 + TEXT_CAP_GAP - TEXT_BOX_HEIGHT / 2.0) * text.height,
        VerticalAnchor::Baseline => 0.0,
    };
    let dx = if text.mirrored { -dx } else { dx };
    let (sin, cos) = text.rotation_deg.to_radians().sin_cos();
    text.at.x += dx * cos - dy * sin;
    text.at.y += dx * sin + dy * cos;
}
