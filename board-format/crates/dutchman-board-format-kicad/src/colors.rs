//! The colors of the solder mask and silkscreen, as words in the physical stack.
//!
//! A word is written when KiCad reads it as the color that the document states, so a word from
//! another program never changes the board's look without a note. A color that no word gives is
//! written by its numbers, as `#RRGGBBAA`. The colors of the words are those that we observed
//! from KiCad 10, in `docs/kicad-colors.md`.
use super::{annotations, quoted};
use dutchman_board_core::{Note, Stage};
use dutchman_board_model::{object_path, Board, Color, LayerKind, Side};

/// How far a stated channel may be from KiCad's color, in parts of one: half of one 8-bit step.
const SAME_CHANNEL: f64 = 0.5 / 255.0;

/// The layer table entries of the two silkscreens, as our KiCad 10 boards list them.
const SILK: [(Side, &str, &str); 2] = [
    (
        Side::Top,
        "F.SilkS",
        "(5 \"F.SilkS\" user \"F.Silkscreen\")",
    ),
    (
        Side::Bottom,
        "B.SilkS",
        "(7 \"B.SilkS\" user \"B.Silkscreen\")",
    ),
];

/// The color of a `#RRGGBB` or `#RRGGBBAA` word: KiCad takes a channel as linear light, scales
/// it (0.8 on a solder mask), and shows its sRGB encoding.
fn custom(word: &str, mask: bool) -> Option<[f64; 4]> {
    let hex = word.strip_prefix('#')?;
    if !matches!(hex.len(), 6 | 8) || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |start: usize| {
        let pair = hex.get(start..start.saturating_add(2))?;
        u8::from_str_radix(pair, 16).ok()
    };
    let scale = if mask { 0.8 } else { 1.0 };
    let encoded = |v: u8| {
        let x = f64::from(v) / 255.0 * scale;
        let s = if x <= 0.003_130_8 {
            12.92 * x
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        };
        (s * 255.0).round().clamp(0.0, 255.0) / 255.0
    };
    let alpha = if hex.len() == 8 {
        f64::from(byte(6)?) / 255.0
    } else {
        1.0
    };
    Some([
        encoded(byte(0)?),
        encoded(byte(2)?),
        encoded(byte(4)?),
        alpha,
    ])
}

/// How KiCad shows a color word. A word it does not know gets its default color.
fn shown(word: &str, mask: bool) -> [f64; 4] {
    if let Some(color) = custom(word, mask) {
        return color;
    }
    let key = word.to_ascii_lowercase();
    let [r, g, b]: [u8; 3] = if mask {
        match key.as_str() {
            "green" => [0x47, 0x6f, 0x5e],
            "red" => [0xc6, 0x45, 0x49],
            "blue" => [0x12, 0x77, 0xbd],
            "black" => [0x34; 3],
            "white" => [0xe3; 3],
            "purple" => [0x59, 0x12, 0x71],
            "yellow" => [0xcd, 0xcd, 0],
            _ => [0x50, 0x7c, 0x69],
        }
    } else {
        match key.as_str() {
            "white" => [0xfb; 3],
            "black" => [0x3b; 3],
            "yellow" => [0xe2, 0xe3, 0],
            "red" => [0xdb, 0x4d, 0x51],
            "green" => [0x4f, 0x7c, 0x69],
            "blue" => [0x16, 0x84, 0xd1],
            _ => [0xff; 3],
        }
    };
    [
        f64::from(r) / 255.0,
        f64::from(g) / 255.0,
        f64::from(b) / 255.0,
        1.0,
    ]
}

/// KiCad's own name for a word that differs from it only in case.
fn name(word: &str) -> &str {
    ["Green", "Red", "Blue", "Black", "White", "Purple", "Yellow"]
        .into_iter()
        .find(|n| n.eq_ignore_ascii_case(word))
        .unwrap_or(word)
}

/// What to write for a color: its word when that says the same color (or the document states no
/// numbers), and else its numbers as `#RRGGBBAA`. The second value is a word that was replaced.
fn word(color: &Color, mask: bool) -> Option<(String, Option<&str>)> {
    let stated = color.source.as_deref().filter(|w| !w.is_empty());
    let Some(rgba) = color.rgba else {
        return stated.map(|w| (name(w).to_string(), None));
    };
    let same = stated.filter(|w| {
        rgba.iter()
            .zip(shown(w, mask))
            .all(|(a, b)| (a - b).abs() <= SAME_CHANNEL)
    });
    if let Some(word) = same {
        return Some((word.to_string(), None));
    }
    let [r, g, b, a] = rgba.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    let custom = format!("#{r:02X}{g:02X}{b:02X}{a:02X}");
    // A `#` word with these numbers is the same color in another spelling.
    let lost = stated.filter(|w| {
        !(w.eq_ignore_ascii_case(&custom)
            || a == u8::MAX && custom.get(..7).is_some_and(|c| w.eq_ignore_ascii_case(c)))
    });
    Some((custom, lost))
}

/// The material of a silkscreen: the `material` attribute of its layer.
fn material(board: &Board, side: Side) -> Option<(&str, &str)> {
    board
        .layers
        .iter()
        .filter(|(_, l)| l.kind == LayerKind::Silkscreen && l.side == side)
        .find_map(|(id, l)| {
            let material = l.attributes.get("material").filter(|m| !m.is_empty())?;
            Some((id.as_str(), material.as_str()))
        })
}

/// Writes the material of each silkscreen into its line of the stack. Run before [`write`], which
/// puts the color in front of it.
pub(super) fn write_materials(
    board: &Board,
    output: &mut String,
    notes: &mut Vec<Note>,
    path: &str,
) {
    for (side, name, _) in SILK {
        let Some((id, material)) = material(board, side) else {
            continue;
        };
        if !insert(output, name, &format!("(material {})", quoted(material))) {
            notes.push(
                Note::new(
                    "target.feature_dropped",
                    Stage::Encode,
                    format!(
                        "The layer stack in the new file has no line for the silkscreen, so its \
                         material {material:?} is left out"
                    ),
                )
                .with_path(object_path(path, "layers", id) + "/attributes/material"),
            );
        }
    }
}

/// Lists a silkscreen that has a color or a material and a layer in the document, though nothing
/// is drawn on it: both stand on its line of the stack.
pub(super) fn list_layers(board: &Board, output: &mut String) {
    for (side, name, entry) in SILK {
        let colored = board
            .appearance
            .silkscreen
            .get(&side)
            .is_some_and(|c| word(c, false).is_some());
        let said = colored || material(board, side).is_some();
        let layered = board
            .layers
            .values()
            .any(|l| l.kind == LayerKind::Silkscreen && l.side == side);
        if said && layered && !output.contains(&format!("\"{name}\" user")) {
            if let Some(at) = output.find(annotations::LAST_LAYER) {
                output.insert_str(at, &format!("{entry} "));
            }
        }
    }
}

/// Adds a token to the line of a layer, after the type. False when the stack has no such line.
fn insert(output: &mut String, name: &str, token: &str) -> bool {
    let Some(start) = output.find(annotations::STACK_START) else {
        return false;
    };
    let stack = output.get(start..).unwrap_or_default();
    let Some(end) = stack.find(annotations::STACK_END) else {
        return false;
    };
    let line = format!("\n(layer \"{name}\"");
    let Some(found) = stack.get(..end).and_then(|sheets| sheets.find(&line)) else {
        return false;
    };
    let mut at = found.saturating_add(line.len());
    let rest = stack.get(at..).unwrap_or_default();
    if rest.starts_with(" (type \"") {
        if let Some(close) = rest.find("\")") {
            at = at.saturating_add(close).saturating_add(2);
        }
    }
    output.insert_str(start.saturating_add(at), &format!(" {token}"));
    true
}

/// Writes the colors into the stack, with a note for each color of the look that is not written.
pub(super) fn write(board: &Board, output: &mut String, notes: &mut Vec<Note>, path: &str) {
    let look = &board.appearance;
    let mut lost = |field: String, message: &str| {
        notes.push(
            Note::new("target.feature_dropped", Stage::Encode, message)
                .with_path(format!("{path}/appearance/{field}")),
        );
    };
    for (field, colors, suffix) in [
        ("solder_mask", &look.solder_mask, "Mask"),
        ("silkscreen", &look.silkscreen, "SilkS"),
    ] {
        for (side, color) in colors {
            if color.source.is_none() && color.rgba.is_none() {
                continue;
            }
            let (place, prefix) = match side {
                Side::Top => ("top", Some("F")),
                Side::Bottom => ("bottom", Some("B")),
                Side::Internal => ("internal", None),
                Side::None => ("none", None),
            };
            let field = format!("{field}/{place}");
            let Some((word, replaced)) = word(color, suffix == "Mask") else {
                continue;
            };
            if let Some(replaced) = replaced {
                lost(
                    format!("{field}/source"),
                    &format!(
                        "KiCad reads its color names its own way, so the new file has this \
                         color's numbers and not its name {replaced:?}"
                    ),
                );
            }
            let token = format!("(color {})", quoted(&word));
            let written = prefix.is_some_and(|p| insert(output, &format!("{p}.{suffix}"), &token));
            if !written {
                lost(
                    field,
                    "The layer stack in the new file has no layer for this color, so the color \
                     is left out",
                );
            }
        }
    }
    for (field, color) in [
        ("surface_finish", &look.surface_finish),
        ("board_edge", &look.board_edge),
    ] {
        let stated = color
            .as_ref()
            .is_some_and(|c| c.source.is_some() || c.rgba.is_some());
        if stated {
            lost(
                field.to_string(),
                "A KiCad board file has no color for this, so it is not written",
            );
        }
    }
}
