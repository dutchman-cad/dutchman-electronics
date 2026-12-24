//! Texts in a line font. Proof: `docs/librepcb/plan.md`, "Texts".

use crate::{circuit::Component, notes::Tally, sexpr::Node, Version};
use board_model::{
    HorizontalAnchor, Point, ReadError, StrokeFont, Text, TextAnchor, TextFont, VerticalAnchor,
    KICAD_LINE_PITCH,
};

/// The most bytes one text may grow to when its fields are filled in.
const MAX_TEXT: usize = 64 * 1024;

/// What the fields of a text stand for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Fields<'a> {
    pub part: Option<&'a Component>,
    pub project: Option<&'a str>,
    pub version: Option<&'a str>,
}

impl Fields<'_> {
    /// Fills in the fields of `text` that we know. The others, and a text that would grow too
    /// long, stay as written and are counted.
    pub fn fill(&self, text: &str, tally: &mut Tally) -> String {
        self.fill_with(text, true, tally)
    }

    fn fill_with(&self, text: &str, values: bool, tally: &mut Tally) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, field)) = rest.split_once("{{") {
            let Some((name, after)) = field.split_once("}}") else {
                break;
            };
            out.push_str(before);
            let known = match (name.trim(), self.part) {
                ("NAME", Some(part)) => Some(part.name.clone()),
                // A value may name another field, but not itself.
                ("VALUE", Some(part)) if values => Some(self.fill_with(&part.value, false, tally)),
                ("PROJECT", _) => self.project.map(str::to_string),
                ("VERSION", _) => self.version.map(str::to_string),
                _ => None,
            };
            match known {
                Some(value) => out.push_str(&value),
                None => {
                    tally.assumed(
                        1,
                        "field(s) of texts and values that we cannot fill in: kept as written",
                    );
                    out.push_str("{{");
                    out.push_str(name);
                    out.push_str("}}");
                }
            }
            if out.len() > MAX_TEXT {
                tally.assumed(1, "text(s) too long with their fields: kept as written");
                return text.to_string();
            }
            rest = after;
        }
        out.push_str(rest);
        out
    }
}

/// Reads a `stroke_text`, whose position is in board coordinates. `None` when it draws nothing.
/// The caller sets the layer and the component.
pub fn read(
    node: &Node,
    version: Version,
    fields: &Fields<'_>,
    tally: &mut Tally,
) -> Result<Option<Text>, ReadError> {
    tally.others(
        node,
        &[
            "layer",
            "height",
            "stroke_width",
            "letter_spacing",
            "line_spacing",
            "align",
            "position",
            "rotation",
            "auto_rotate",
            "mirror",
            "lock",
            "value",
        ],
    );
    let content = fields.fill(node.need("value")?, tally);
    if content.trim().is_empty() {
        tally.info(1, "empty text(s): nothing to draw");
        return Ok(None);
    }
    let height = node.positive("height")?;
    let width = node.positive("stroke_width")?;
    let mirrored = node.flag("mirror")?.unwrap_or(false);
    let stored = node.number("rotation")?;
    // Version 0.1 turns a mirrored text the other way.
    let stored = if mirrored && version == Version::V0_1 {
        -stored
    } else {
        stored
    };
    let mut turn = stored.rem_euclid(360.0);
    let align = node.child("align");
    let mut horizontal = match align.and_then(|a| a.word(0)) {
        Some("center") => HorizontalAnchor::Center,
        Some("right") => HorizontalAnchor::Right,
        _ => HorizontalAnchor::Left,
    };
    let mut vertical = match align.and_then(|a| a.word(1)) {
        Some("center") => VerticalAnchor::Center,
        Some("top") => VerticalAnchor::Top,
        _ => VerticalAnchor::Bottom,
    };
    if node.flag("auto_rotate")?.unwrap_or(false) {
        // The turn as the reader of the text sees it: a mirrored text is read from below.
        let seen = if mirrored {
            (-turn).rem_euclid(360.0)
        } else {
            turn
        };
        let shown = if mirrored {
            turn < 90.0 || turn == 180.0
        } else {
            turn <= 270.0
        };
        if !shown {
            tally.assumed(
                1,
                "text(s) that turn themselves upright, at a turn that no file proves: assumed",
            );
        }
        if seen > 90.0 && seen <= 270.0 {
            // Half a turn about the middle of its box.
            turn = (turn + 180.0).rem_euclid(360.0);
            horizontal = match horizontal {
                HorizontalAnchor::Left => HorizontalAnchor::Right,
                HorizontalAnchor::Center => HorizontalAnchor::Center,
                HorizontalAnchor::Right => HorizontalAnchor::Left,
            };
            vertical = match vertical {
                VerticalAnchor::Top => VerticalAnchor::Bottom,
                VerticalAnchor::Bottom => VerticalAnchor::Top,
                other => other,
            };
        }
    }
    if !matches!(node.get("letter_spacing"), None | Some("auto")) {
        tally.dropped(1, "letter spacing(s) of texts: omitted");
    }
    let more = content.split('\n').count().saturating_sub(1);
    let mut pitch = KICAD_LINE_PITCH;
    if more > 0 {
        tally.assumed(
            1,
            "text(s) of several lines: the distance between the lines is assumed",
        );
        if !matches!(node.get("line_spacing"), None | Some("auto")) {
            pitch = node.positive("line_spacing")?;
        }
    }
    // From the position to the first line's baseline, along the text's own up direction. The
    // height is that of a capital, and its feet stand on the baseline.
    let further = more as f64 * pitch * height;
    let up = match vertical {
        VerticalAnchor::Top => -height,
        VerticalAnchor::Center => (further - height) / 2.0,
        VerticalAnchor::Bottom | VerticalAnchor::Baseline => further,
    };
    let at = node.pair("position")?;
    let (sin, cos) = turn.to_radians().sin_cos();
    Ok(Some(Text {
        knockout: false,
        knockout_margin: None,
        knockout_shape: None,
        knockout_frame: None,
        layer: 0,
        at: Point {
            x: at.x - sin * up,
            y: at.y + cos * up,
        },
        content,
        height,
        width: None,
        rotation_deg: turn,
        mirrored,
        anchor: TextAnchor {
            horizontal,
            vertical: VerticalAnchor::Baseline,
        },
        line_pitch: (more > 0).then_some(pitch),
        wrap_width: None,
        font: TextFont::Stroke {
            width,
            font: StrokeFont::Default,
        },
        component: None,
    }))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;
    use crate::sexpr::parse;

    fn text(fields: &str, version: Version) -> Text {
        let source = format!(
            "(stroke_text 00000000-0000-4000-8000-000000000001 (layer top_legend) (height 1.0)
             (stroke_width 0.2) (letter_spacing auto) (line_spacing auto) (lock false) {fields})"
        );
        let node = parse(source.as_bytes(), "stroke_text", "a text").unwrap();
        read(&node, version, &Fields::default(), &mut Tally::default())
            .unwrap()
            .unwrap()
    }

    fn near(p: Point, x: f64, y: f64) -> bool {
        (p.x - x).abs() < 1e-9 && (p.y - y).abs() < 1e-9
    }

    #[test]
    fn the_alignment_moves_the_baseline() {
        let at = |align: &str| {
            text(
                &format!(
                    "(align left {align}) (position 5.0 6.0) (rotation 90.0) (auto_rotate false)
                     (mirror false) (value \"H\")"
                ),
                Version::V2,
            )
            .at
        };
        // Up is the board's -X at a quarter turn.
        assert!(near(at("bottom"), 5.0, 6.0));
        assert!(near(at("center"), 5.5, 6.0));
        assert!(near(at("top"), 6.0, 6.0));
    }

    #[test]
    fn a_text_that_would_stand_on_its_head_is_turned_in_its_box() {
        let t = text(
            "(align left bottom) (position 5.0 6.0) (rotation 180.0) (auto_rotate true)
             (mirror false) (value \"H\")",
            Version::V2,
        );
        assert_eq!(t.rotation_deg, 0.0);
        assert_eq!(t.anchor.horizontal, HorizontalAnchor::Right);
        // Its box lay below the position, and still does.
        assert!(near(t.at, 5.0, 5.0));
    }

    #[test]
    fn version_0_1_turns_a_mirrored_text_the_other_way() {
        let fields = "(align left bottom) (position 5.0 6.0) (rotation -30.0) (auto_rotate true)
                      (mirror true) (value \"H\")";
        assert_eq!(text(fields, Version::V0_1).rotation_deg, 30.0);
        assert_eq!(text(fields, Version::V1).rotation_deg, 330.0);
    }

    #[test]
    fn fields_are_filled_once_and_the_unknown_stay() {
        let part = Component {
            name: "R1".into(),
            value: "{{VALUE}} {{NAME}} {{RESISTANCE}}".into(),
            ..Component::default()
        };
        let fields = Fields {
            part: Some(&part),
            project: Some("Lamp"),
            version: Some("v1"),
        };
        let mut tally = Tally::default();
        assert_eq!(
            fields.fill("{{PROJECT}} {{ VERSION }} {{NAME}} {{", &mut tally),
            "Lamp v1 R1 {{"
        );
        assert!(tally.into_notes().is_empty());
        let mut tally = Tally::default();
        assert_eq!(
            fields.fill("{{VALUE}}", &mut tally),
            "{{VALUE}} R1 {{RESISTANCE}}"
        );
        assert_eq!(tally.into_notes().len(), 1);
    }
}
