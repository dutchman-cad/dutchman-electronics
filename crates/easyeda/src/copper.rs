//! Copper: tracks, pads, and vias on the two outer copper layers.
//!
//! Object layouts, as observed in the test boards and checked against the Gerber and drill files
//! their makers published (`~` separates fields; a unit is 0.254 mm):
//! - `TRACK~width~layer~net~x y x y ...~id~locked`: a chain of round-ended lines. Layer 1 is top
//!   copper and layer 2 is bottom copper.
//! - `VIA~x~y~diameter~net~holeRadius~id~locked`: the ring is `diameter` across and the drill is
//!   twice `holeRadius`. Every via seen has copper on both layers and goes through the board.
//! - `PAD~shape~x~y~width~height~layer~net~number~holeRadius~points~rotation~id~holeLength~
//!   holePoints~plated~...`: `shape` is `RECT`, `ELLIPSE`, or `OVAL`; `layer` is 1 or 2 for a
//!   surface pad and 11 for a through pad (copper on both layers). The hole, when `holeRadius` is
//!   above zero, is centered on the pad. `plated` is `Y` or `yes`. Width and height are taken
//!   before the rotation turns the pad.
//! - A `LIB` part holds its own pads and tracks after `#@$` separators, in board coordinates
//!   already (the part's own turn is applied), so they are read the same way.
//!
//! The Y axis of the file points down; we flip it.

use crate::MM_PER_UNIT;
use board_model::{CopperItem, Hole, Note, PadShape, Point, ReadError, Severity, ViaProtection};
use serde_json::Value;
use std::collections::BTreeMap;

/// The most copper items we build from one file.
const MAX_ITEMS: usize = 2_000_000;
/// Two sizes closer than this (file units) are equal.
const SAME_SIZE: f64 = 1e-6;
/// A hole whose stated length exceeds its diameter by more than this (file units) is a slot.
const SLOT_OVER: f64 = 0.1;
/// Two ends closer than this (mm) are one point.
const SAME_POINT: f64 = 1e-6;

/// The file ids of the two outer copper layers.
const TOP_ID: &str = "1";
const BOTTOM_ID: &str = "2";
/// The file id of the layer a through pad is on: copper on both faces.
const THROUGH_ID: &str = "11";

/// Index of the top copper layer in the board's layer list.
pub const TOP: usize = 0;
/// Index of the bottom copper layer in the board's layer list.
pub const BOTTOM: usize = 1;

use crate::outline::Frame;

/// What [`read`] found.
#[derive(Default)]
pub struct Copper {
    pub items: Vec<CopperItem>,
    /// Top-level objects handled here (read, or dropped with a note of their own), by kind.
    pub handled: BTreeMap<String, usize>,
    /// Objects inside parts that are not read, by kind.
    pub unread_in_parts: BTreeMap<String, usize>,
    /// Objects dropped and why: reason, then how many.
    pub dropped: BTreeMap<String, usize>,
}

impl Copper {
    /// The notes for everything dropped here.
    pub fn notes(&self) -> Vec<Note> {
        let mut notes: Vec<Note> = self
            .dropped
            .iter()
            .map(|(reason, n)| Note {
                severity: Severity::Dropped,
                message: format!("{n} {reason}"),
            })
            .collect();
        if !self.unread_in_parts.is_empty() {
            notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "not read inside parts (only their pads and copper tracks are): {}",
                    crate::counts(&self.unread_in_parts)
                ),
            });
        }
        notes
    }

    fn drop_one(&mut self, reason: &str) {
        let n = self.dropped.entry(reason.to_string()).or_default();
        *n = n.saturating_add(1);
    }
}

fn num(text: &str) -> Option<f64> {
    text.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn bump(map: &mut BTreeMap<String, usize>, kind: &str) {
    let n = map.entry(kind.to_string()).or_default();
    *n = n.saturating_add(1);
}

/// Reads the copper of every shape.
pub fn read(shapes: &[Value], frame: Frame) -> Result<Copper, ReadError> {
    let mut out = Copper::default();
    for shape in shapes.iter().filter_map(Value::as_str) {
        let fields: Vec<&str> = shape.split('~').collect();
        match fields.first().copied().unwrap_or("") {
            "TRACK" => {
                if is_copper_layer(fields.get(2).copied().unwrap_or("")) {
                    bump(&mut out.handled, "TRACK");
                    track(&fields, frame, &mut out);
                }
            }
            "VIA" => {
                bump(&mut out.handled, "VIA");
                via(&fields, frame, &mut out);
            }
            "PAD" => {
                bump(&mut out.handled, "PAD");
                pad(&fields, frame, &mut out);
            }
            "LIB" => part(shape, frame, &mut out),
            _ => {}
        }
        if out.items.len() > MAX_ITEMS {
            return Err(ReadError::Invalid(format!(
                "more than {MAX_ITEMS} copper items"
            )));
        }
    }
    Ok(out)
}

/// A part: its header, then its own objects.
fn part(shape: &str, frame: Frame, out: &mut Copper) {
    for object in shape.split("#@$").skip(1) {
        let fields: Vec<&str> = object.split('~').collect();
        let kind = fields.first().copied().unwrap_or("");
        match kind {
            "PAD" => pad(&fields, frame, out),
            "VIA" => via(&fields, frame, out),
            "TRACK" if is_copper_layer(fields.get(2).copied().unwrap_or("")) => {
                track(&fields, frame, out)
            }
            other => bump(&mut out.unread_in_parts, other),
        }
    }
}

fn is_copper_layer(id: &str) -> bool {
    id == TOP_ID || id == BOTTOM_ID
}

fn layer_index(id: &str) -> usize {
    if id == BOTTOM_ID {
        BOTTOM
    } else {
        TOP
    }
}

fn point(frame: Frame, x: f64, y: f64) -> Point {
    Point {
        x: (x - frame.ox) * MM_PER_UNIT,
        y: -(y - frame.oy) * MM_PER_UNIT,
    }
}

fn net(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

fn track(fields: &[&str], frame: Frame, out: &mut Copper) {
    let field = |i: usize| fields.get(i).copied().unwrap_or("");
    let width = num(field(1)).map(|w| w * MM_PER_UNIT).filter(|w| *w > 0.0);
    let values: Vec<Option<f64>> = field(4).split_whitespace().map(num).collect();
    let points: Option<Vec<Point>> = values
        .chunks(2)
        .map(|pair| match pair {
            [Some(x), Some(y)] => Some(point(frame, *x, *y)),
            _ => None,
        })
        .collect();
    let (Some(width), Some(points)) = (width, points) else {
        out.drop_one("TRACK object(s) on copper with a damaged width or point");
        return;
    };
    if points.len() < 2 {
        out.drop_one("TRACK object(s) on copper with fewer than two points");
        return;
    }
    let layer = layer_index(field(2));
    let net = net(field(3));
    for pair in points.windows(2) {
        let [from, to] = pair else { continue };
        if (from.x - to.x).hypot(from.y - to.y) <= SAME_POINT {
            out.drop_one("zero-length track piece(s) on copper");
            continue;
        }
        out.items.push(CopperItem::Track {
            layer,
            from: *from,
            to: *to,
            width,
            net: net.clone(),
        });
    }
}

fn via(fields: &[&str], frame: Frame, out: &mut Copper) {
    let field = |i: usize| fields.get(i).copied().unwrap_or("");
    let (Some(x), Some(y), Some(ring), Some(radius)) =
        (num(field(1)), num(field(2)), num(field(3)), num(field(5)))
    else {
        out.drop_one("VIA object(s) with a damaged number");
        return;
    };
    let (diameter, drill) = (ring * MM_PER_UNIT, 2.0 * radius * MM_PER_UNIT);
    if diameter <= 0.0 || drill <= 0.0 || drill > diameter + 1e-9 {
        out.drop_one("VIA object(s) with a ring or hole size that is not sensible");
        return;
    }
    out.items.push(CopperItem::Via {
        protection: ViaProtection::default(),
        net: net(field(4)),
        at: point(frame, x, y),
        diameter,
        drill,
        tented: [None, None],
        mask_expansion: [None, None],
        layers: None,
    });
}

fn pad(fields: &[&str], frame: Frame, out: &mut Copper) {
    let field = |i: usize| fields.get(i).copied().unwrap_or("");
    let (Some(x), Some(y), Some(w), Some(h), Some(radius)) = (
        num(field(2)),
        num(field(3)),
        num(field(4)),
        num(field(5)),
        num(field(9)),
    ) else {
        out.drop_one("PAD object(s) with a damaged number");
        return;
    };
    let rotation = if field(11).trim().is_empty() {
        Some(0.0)
    } else {
        num(field(11))
    };
    let Some(rotation) = rotation else {
        out.drop_one("PAD object(s) with a damaged rotation");
        return;
    };
    if w <= 0.0 || h <= 0.0 || radius < 0.0 {
        out.drop_one("PAD object(s) with a size that is not sensible");
        return;
    }
    let layer_id = field(6).trim();
    if !(is_copper_layer(layer_id) || layer_id == THROUGH_ID) {
        out.drop_one("PAD object(s) on layers other than the two outer copper layers");
        return;
    }
    // A right angle turns every shape we read onto itself or its mirror, so the direction of
    // the turn does not matter there. No board has measured a pad at any other angle.
    let quarter = rotation / 90.0;
    if (quarter - quarter.round()).abs() > 1e-6 {
        out.drop_one("PAD object(s) at an angle that is not a multiple of 90 degrees");
        return;
    }
    let shape = match field(1) {
        "RECT" => PadShape::Rectangle,
        "OVAL" => PadShape::Oval,
        "ELLIPSE" if (w - h).abs() <= SAME_SIZE => PadShape::Round,
        _ => {
            out.drop_one("PAD object(s) of a shape other than RECT, OVAL, or a round ELLIPSE");
            return;
        }
    };
    let mut hole = None;
    let mut plated = false;
    if radius > 0.0 {
        hole = Some(Hole::Round {
            diameter: 2.0 * radius * MM_PER_UNIT,
        });
        plated = match field(15).trim().to_ascii_uppercase().as_str() {
            "Y" | "YES" => true,
            "N" | "NO" => false,
            _ => {
                out.drop_one("PAD object(s) whose plating field is neither Y nor N");
                return;
            }
        };
        if num(field(13)).is_some_and(|len| len > 2.0 * radius + SLOT_OVER) {
            out.drop_one("pad hole(s) drawn as a slot, read as round");
        }
    }
    out.items.push(CopperItem::Pad {
        net: net(field(7)),
        inner: Vec::new(),
        layer: layer_index(layer_id),
        at: point(frame, x, y),
        shape,
        size_x: w * MM_PER_UNIT,
        size_y: h * MM_PER_UNIT,
        bottom: None,
        // Only right angles get here, so the turn's direction cannot change the copper.
        rotation_deg: (-rotation).rem_euclid(360.0) + 0.0,
        hole,
        plated,
        owner: None,
        tented: [None, None],
        mask_expansion: [None, None],
    });
}
