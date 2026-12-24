//! Dimensions, `/Dimensions6/Data`: their numbers are drawn as texts; their lines and arrows are
//! not drawn. Evidence: docs/dimensions.md, "Altium".

use std::collections::{BTreeMap, BTreeSet};

use board_model::{
    english_list, Conjunction, Note, Point, Severity, StrokeFont, Text, TextAnchor, TextFont,
};

use crate::board::Properties;
use crate::copper::CopperLayers;

/// The bytes before a record's text: two that are not read and the text's `u32` length.
const HEADER: usize = 6;
/// The most layers one note names, and the longest name it repeats.
const MAX_LAYERS: usize = 8;
const MAX_LAYER_NAME: usize = 32;
/// The most dimensions whose numbers are drawn, the longest record that is taken apart, and the
/// longest number that is drawn.
const MAX_DRAWN: usize = 10_000;
const MAX_RECORD: usize = 65_536;
const MAX_CONTENT: usize = 256;
/// The mechanical layers are Mechanical 1 to 16, layer bytes 57 to 72 (see `layer_number.rs`).
const MECHANICAL_BASE: u8 = 56;
const MAX_MECHANICAL: u8 = 16;

/// The value of `key` (given with its `=`) in a `|KEY=VALUE` text that a NUL byte may end.
fn field<'a>(text: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    text.split(|&b| b == 0)
        .next()?
        .split(|&b| b == b'|')
        .find_map(|field| field.strip_prefix(key))
}

/// The record at `at`: its text, and the place of the next record. `None` when the bytes there
/// are not a whole record of a dimension.
fn record(data: &[u8], at: usize) -> Option<(&[u8], usize)> {
    let header = data.get(at..)?.get(..HEADER)?;
    let length = u32::from_le_bytes(header.get(2..)?.try_into().ok()?);
    let start = at.checked_add(HEADER)?;
    let end = start.checked_add(usize::try_from(length).ok()?)?;
    let text = data.get(start..end)?;
    field(text, b"DIMENSIONKIND=")?;
    Some((text, end))
}

/// What one record says of its number.
struct Number {
    layer: u8,
    /// The start of the text's baseline.
    at: Point,
    rotation_deg: f64,
    height: f64,
    stroke: f64,
    /// The measured length as the record words it, without prefix and suffix.
    value: String,
}

/// The number of one dimension, when the record has the form that our boards prove.
fn number(text: &[u8]) -> Option<Number> {
    if text.len() > MAX_RECORD {
        return None;
    }
    let record = Properties::parse(text);
    let is = |key: &str, value: &str| record.get(key) == Some(value);
    let length = |key: &str| record.length_mm(key).ok().flatten();
    let angle = |key: &str| {
        let degrees: f64 = record.get(key)?.trim().parse().ok()?;
        (degrees.is_finite() && degrees.abs() <= 360.0).then_some(degrees)
    };
    let point = |x: &str, y: &str| {
        Some(Point {
            x: length(x)?,
            y: length(y)?,
        })
    };
    if !(is("DIMENSIONKIND", "1") || is("DIMENSIONKIND", "6"))
        || !is("USETTFONTS", "FALSE")
        || !is("FONT", "DEFAULT")
        || !is("TEXT1MIRROR", "FALSE")
    {
        return None;
    }
    let mechanical: u8 = record
        .get("LAYER")?
        .strip_prefix("MECHANICAL")?
        .parse()
        .ok()?;
    if !(1..=MAX_MECHANICAL).contains(&mechanical) {
        return None;
    }
    let per_unit = match record.get("TEXTDIMENSIONUNIT")? {
        "Millimeters" => 1.0,
        "Centimeters" => 10.0,
        _ => return None,
    };
    let precision: usize = record.get("TEXTPRECISION")?.parse().ok()?;
    if precision > 6 {
        return None;
    }
    let from = point("REFERENCE0POINTX", "REFERENCE0POINTY")?;
    let to = point("REFERENCE1POINTX", "REFERENCE1POINTY")?;
    let (sin, cos) = angle("ANGLE")?.to_radians().sin_cos();
    let measured = ((to.x - from.x) * cos + (to.y - from.y) * sin).abs() / per_unit;
    Some(Number {
        layer: MECHANICAL_BASE.checked_add(mechanical)?,
        at: point("TEXT1X", "TEXT1Y")?,
        rotation_deg: angle("TEXT1ANGLE")?,
        height: length("TEXTHEIGHT").filter(|h| *h > 0.0)?,
        stroke: length("TEXTLINEWIDTH").filter(|w| *w > 0.0)?,
        value: format!("{measured:.precision$}"),
    })
}

/// Whether `text` holds the number `value`, and not only as a part of a longer number.
fn holds(text: &str, value: &str) -> bool {
    let digit = |c: char| c.is_ascii_digit() || c == '.';
    text.match_indices(value).any(|(at, _)| {
        let before = text.get(..at).and_then(|s| s.chars().next_back());
        let after = at
            .checked_add(value.len())
            .and_then(|end| text.get(end..))
            .and_then(|s| s.chars().next());
        !before.is_some_and(digit) && !after.is_some_and(digit)
    })
}

/// The numbers of the dimensions as texts, and a note with what is left out.
///
/// The text that a dimension shows is in `wide`, where no record of `/Texts6/Data` points to it
/// (`used` holds those that one does). They are in the order of the dimensions. A text is drawn
/// only when there is one for each dimension and it holds the length that its record measures.
pub(crate) fn read(
    data: &[u8],
    wide: &BTreeMap<usize, String>,
    used: &BTreeSet<usize>,
    layers: &mut CopperLayers,
    notes: &mut Vec<Note>,
) -> Vec<Text> {
    let mut count = 0usize;
    let mut numbers = Vec::new();
    let mut names: BTreeSet<String> = BTreeSet::new();
    let mut more_layers = false;
    let mut at = 0usize;
    let mut damaged = None;
    // Every record is at least `HEADER` bytes long, so this ends.
    while at < data.len() {
        let Some((text, next)) = record(data, at) else {
            damaged = Some(at);
            break;
        };
        at = next;
        count = count.saturating_add(1);
        if numbers.len() < MAX_DRAWN {
            numbers.push(number(text));
        }
        // Only a plain name is repeated in the note.
        let name = field(text, b"LAYER=")
            .filter(|n| !n.is_empty() && n.len() <= MAX_LAYER_NAME)
            .filter(|n| n.iter().all(u8::is_ascii_alphanumeric));
        if let Some(name) = name {
            let name = String::from_utf8_lossy(name);
            if names.len() < MAX_LAYERS {
                names.insert(name.into_owned());
            } else if !names.contains(name.as_ref()) {
                more_layers = true;
            }
        }
    }
    if let Some(at) = damaged {
        notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "/Dimensions6/Data is damaged or cut short at byte {at}; the dimensions from \
                 there on are omitted"
            ),
        });
    }
    if count == 0 {
        return Vec::new();
    }

    let shown: Vec<&String> = wide
        .iter()
        .filter(|(index, text)| !used.contains(*index) && !text.is_empty())
        .map(|(_, text)| text)
        .take(count.saturating_add(1))
        .collect();
    let mut texts = Vec::new();
    // With more or fewer of them, we cannot tell whose each one is.
    if shown.len() == count {
        for (number, content) in numbers.into_iter().zip(shown) {
            let Some(number) = number else {
                continue;
            };
            if content.len() > MAX_CONTENT || !holds(content, &number.value) {
                continue;
            }
            let Some(layer) = layers.overlay_layer(number.layer) else {
                continue;
            };
            texts.push(Text {
                layer,
                at: number.at,
                content: content.clone(),
                height: number.height,
                width: None,
                rotation_deg: number.rotation_deg,
                mirrored: false,
                anchor: TextAnchor::default(),
                font: TextFont::Stroke {
                    width: number.stroke,
                    font: StrokeFont::Default,
                },
                component: None,
                knockout: false,
                knockout_margin: None,
                knockout_shape: None,
                knockout_frame: None,
                line_pitch: None,
                wrap_width: None,
            });
        }
    }

    let mut names: Vec<String> = names.into_iter().collect();
    if more_layers {
        names.push("other layers".into());
    }
    let on = if names.is_empty() {
        String::new()
    } else {
        format!(" on {}", english_list(&names, Conjunction::And))
    };
    let drawn = texts.len();
    let left = count.saturating_sub(drawn);
    notes.push(Note {
        severity: Severity::Dropped,
        message: format!(
            "{count} dimension(s){on}: their lines, arrows, and link to the measured points are \
             omitted; {drawn} number(s) are drawn as plain text and {left} are omitted"
        ),
    });
    texts
}
