//! `$SHAPES`, `$COMPONENTS`, and `$DEVICES`: the parts, and their pads on the board.
use crate::{
    bad,
    geometry::{distance, Motion, JOIN},
    header::Header,
    layers::Layers,
    nets::Nets,
    pads::{Copper, Pads, Stack},
    text::{Line, Tally},
    tracks::MAX_COPPER,
    Budget,
};
use board_model::{
    pad_outline, Board, Contour, CopperItem, Hole, PadShape, Placement, Point, ReadError, Severity,
    Side,
};
use std::collections::{BTreeMap, BTreeSet};

/// The most pins looked at while the parts get their pads.
const MAX_PINS: usize = 4_000_000;
/// The most lines and arcs of pads drawn as polygons, over all parts.
const MAX_SEGMENTS: usize = 4_000_000;

/// One `PIN` of a shape.
struct Pin {
    name: String,
    stack: String,
    at: Point,
    turn_deg: f64,
}

/// One `COMPONENT`.
#[derive(Default)]
struct Component {
    name: String,
    device: Option<String>,
    at: Option<Point>,
    side: Option<Side>,
    turn_deg: f64,
    shape: Option<String>,
    /// Whether the two words after the shape's name are `MIRRORX FLIP`; `None` when they are
    /// missing, or others than that and `0 0`.
    mirrored: Option<bool>,
    /// The text of `SHEET`.
    sheet: Option<String>,
}

/// One `DEVICE`.
#[derive(Default)]
struct Device {
    /// `PART`: the value of one part that uses it.
    value: Option<String>,
    /// `PACKAGE`: the footprint's name.
    package: Option<String>,
}

/// The three sections while they are read.
#[derive(Default)]
pub(crate) struct Records {
    shapes: BTreeMap<String, Vec<Pin>>,
    /// The shape that `PIN` lines belong to. `None` while a repeated one is skipped.
    shape: Option<String>,
    components: Vec<Component>,
    devices: BTreeMap<String, Device>,
    /// The device that the lines belong to. `None` while a repeated one is skipped.
    device: Option<String>,
}

impl Records {
    /// A record of `$SHAPES`.
    pub(crate) fn shape(
        &mut self,
        header: &Header,
        line: &Line,
        tally: &mut Tally,
    ) -> Result<(), ReadError> {
        match line.keyword() {
            "SHAPE" => {
                let name = line.word(0)?;
                self.shape = if self.shapes.contains_key(name) {
                    tally.add(
                        Severity::Warning,
                        "shape(s) with the name of another one omitted: the first one is kept",
                        1,
                    );
                    None
                } else {
                    self.shapes.insert(name.to_string(), Vec::new());
                    Some(name.to_string())
                };
            }
            // `PIN name padstack x y TOP turn 0`.
            "PIN" if self.shapes.is_empty() => tally.unread("PIN", "SHAPES"),
            "PIN" => {
                let pin = Pin {
                    name: line.word(0)?.to_string(),
                    stack: line.word(1)?.to_string(),
                    at: header.local(line, 2)?,
                    turn_deg: line.number(5)?,
                };
                if line.word(4)? != "TOP" || line.get(6).is_some_and(|w| w != "0") {
                    tally.add(
                        Severity::Dropped,
                        "pin(s) of shapes on a side other than TOP, or mirrored, omitted: we do \
                         not know what that means",
                        1,
                    );
                    return Ok(());
                }
                if let Some(pins) = self.shape.as_ref().and_then(|n| self.shapes.get_mut(n)) {
                    pins.push(pin);
                }
            }
            other => tally.unread(other, "SHAPES"),
        }
        Ok(())
    }

    /// A record of `$COMPONENTS`.
    pub(crate) fn component(
        &mut self,
        header: &Header,
        line: &Line,
        tally: &mut Tally,
    ) -> Result<(), ReadError> {
        if line.keyword() == "COMPONENT" {
            self.components.push(Component {
                name: line.word(0)?.to_string(),
                ..Component::default()
            });
            return Ok(());
        }
        let Some(part) = self.components.last_mut() else {
            tally.unread(line.keyword(), "COMPONENTS");
            return Ok(());
        };
        match line.keyword() {
            "DEVICE" => part.device = Some(line.word(0)?.to_string()),
            "PLACE" => part.at = Some(header.place(line, 0)?),
            "LAYER" => {
                part.side = match line.word(0)? {
                    "TOP" => Some(Side::Top),
                    "BOTTOM" => Some(Side::Bottom),
                    _ => None,
                }
            }
            "ROTATION" => part.turn_deg = line.number(0)?.rem_euclid(360.0),
            "SHAPE" => {
                part.shape = Some(line.word(0)?.to_string());
                part.mirrored = match (line.get(1), line.get(2)) {
                    (Some("0"), Some("0")) => Some(false),
                    (Some("MIRRORX"), Some("FLIP")) => Some(true),
                    _ => None,
                };
            }
            "SHEET" => {
                part.sheet = line.quoted().or_else(|| line.get(0)).map(str::to_string);
            }
            other => tally.unread(other, "COMPONENTS"),
        }
        Ok(())
    }

    /// A record of `$DEVICES`.
    pub(crate) fn device(&mut self, line: &Line, tally: &mut Tally) -> Result<(), ReadError> {
        if line.keyword() == "DEVICE" {
            let name = line.word(0)?;
            self.device = if self.devices.contains_key(name) {
                tally.add(
                    Severity::Warning,
                    "device(s) with the name of another one omitted: the first one is kept",
                    1,
                );
                None
            } else {
                self.devices.insert(name.to_string(), Device::default());
                Some(name.to_string())
            };
            return Ok(());
        }
        // A line before the first `DEVICE` belongs to none.
        if !matches!(line.keyword(), "PART" | "PACKAGE") || self.devices.is_empty() {
            tally.unread(line.keyword(), "DEVICES");
            return Ok(());
        }
        let word = line.word(0)?.to_string();
        if let Some(device) = self.device.as_ref().and_then(|n| self.devices.get_mut(n)) {
            if line.keyword() == "PART" {
                device.value = Some(word);
            } else {
                device.package = Some(word);
            }
        }
        Ok(())
    }

    /// Puts the parts and their pads on the board.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn finish(
        self,
        header: &Header,
        pads: &Pads,
        nets: &mut Nets,
        layers: &mut Layers,
        board: &mut Board,
        names: &mut Budget,
        tally: &mut Tally,
    ) -> Result<(), ReadError> {
        let mut writer = Writer {
            kicad: header.kicad,
            pads,
            nets,
            layers,
            board,
            names,
            tally,
            segments: Budget::new(MAX_SEGMENTS, "the pads have too many lines and arcs"),
        };
        let mut looked = Budget::new(MAX_PINS, "the parts have too many pins");
        let mut seen = BTreeSet::new();
        for part in &self.components {
            let (Some(at), Some(side)) = (part.at, part.side) else {
                writer.tally.add(
                    Severity::Dropped,
                    "part(s) without a PLACE, or on a LAYER other than TOP and BOTTOM, omitted",
                    1,
                );
                continue;
            };
            if !seen.insert(part.name.as_str()) && writer.nets.names_part(&part.name) {
                writer.nets.doubt();
                writer.tally.add(
                    Severity::Warning,
                    "part(s) with the name of another one: the file gives nets by the names of \
                     parts, so a pad may have the net of the other part's pad",
                    1,
                );
            }
            let device = part.device.as_ref().and_then(|d| self.devices.get(d));
            if part.device.is_some() && device.is_none() {
                writer.tally.add(
                    Severity::Warning,
                    "part(s) whose DEVICE is not in $DEVICES: what it says is omitted, and the \
                     footprint has the name of the SHAPE",
                    1,
                );
            }
            let placement = writer.placement(part, device, at, side)?;
            writer.board.components.push(placement);
            // Only these two pairs are in our exports: a part on the top as drawn, and one on the
            // bottom that is mirrored.
            let mirrored = side == Side::Bottom;
            if part.mirrored != Some(mirrored) {
                writer.tally.add(
                    Severity::Warning,
                    "part(s) without a SHAPE, or mirrored in a way we do not know: their pads are \
                     omitted",
                    1,
                );
                continue;
            }
            let Some(pins) = part.shape.as_ref().and_then(|s| self.shapes.get(s)) else {
                writer.tally.add(
                    Severity::Warning,
                    "part(s) with a SHAPE that is not in $SHAPES: their pads are omitted",
                    1,
                );
                continue;
            };
            looked.spend(pins.len())?;
            let frame = Motion {
                mirrored,
                turn_deg: part.turn_deg,
                to: at,
            };
            for pin in pins {
                writer.pin(part, pin, frame)?;
            }
        }
        Ok(())
    }
}

/// What the parts are written with.
struct Writer<'a> {
    kicad: bool,
    pads: &'a Pads,
    nets: &'a mut Nets,
    layers: &'a mut Layers,
    board: &'a mut Board,
    names: &'a mut Budget,
    tally: &'a mut Tally,
    segments: Budget,
}

/// The part's own value in KiCad's `SHEET "RefDes: R3, Value: 4k7"` (`k10-all-features`).
fn sheet_value<'a>(name: &str, sheet: &'a str) -> Option<&'a str> {
    sheet
        .strip_prefix("RefDes: ")?
        .strip_prefix(name)?
        .strip_prefix(", Value: ")
}

/// Whether a pin's name stands for a pad without a number: KiCad 10.0.9 writes `none`, and with
/// `--unique-pins` also `none_0` and so on (`k10-one-thru-hole-pads`, `k10-bare-openings.pins`).
fn is_no_number(pin: &str) -> bool {
    pin.strip_prefix("none").is_some_and(|rest| {
        rest.is_empty()
            || rest
                .strip_prefix('_')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    })
}

impl Writer<'_> {
    fn placement(
        &mut self,
        part: &Component,
        device: Option<&Device>,
        at: Point,
        side: Side,
    ) -> Result<Placement, ReadError> {
        let own = part
            .sheet
            .as_deref()
            .filter(|_| self.kicad)
            .and_then(|sheet| sheet_value(&part.name, sheet));
        if own.is_none() && part.sheet.as_deref().is_some_and(|s| !s.trim().is_empty()) {
            self.tally.add(
                Severity::Dropped,
                "SHEET text(s) of parts omitted: we know only the one that KiCad writes, with the \
                 part's name and value",
                1,
            );
        }
        let shared = device.and_then(|d| d.value.as_deref());
        if own.is_none() && shared.is_some() && self.kicad {
            self.tally.add(
                Severity::Warning,
                "part(s) with the value of their device: KiCad gives parts with one footprint one \
                 device, so it may be the value of another part",
                1,
            );
        }
        let footprint = device
            .and_then(|d| d.package.as_deref())
            .or(part.shape.as_deref());
        Ok(Placement {
            designator: self.names.copy(&part.name)?,
            footprint: self.names.copy(footprint.unwrap_or_default())?,
            at,
            rotation_deg: part.turn_deg,
            side,
            models: Vec::new(),
            models_hidden: false,
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            comment: self.names.copy(own.or(shared).unwrap_or_default())?,
            fitted: true,
            height: None,
            properties: BTreeMap::new(),
        })
    }

    /// The copper layers of a padstack on a part. Those of a mirrored part name the other face.
    fn faces(&mut self, stack: &Stack, mirrored: bool) -> BTreeSet<usize> {
        let bottom = self.layers.bottom();
        let mut found = BTreeSet::new();
        for name in &stack.layers {
            match self.layers.find(name) {
                Some(0) if mirrored => found.insert(bottom),
                Some(i) if mirrored && i == bottom => found.insert(0),
                Some(i) => found.insert(i),
                None => {
                    self.tally.add(
                        Severity::Dropped,
                        "layer(s) of pads that we do not know omitted",
                        1,
                    );
                    false
                }
            };
        }
        found
    }

    /// One pin of one part.
    fn pin(&mut self, part: &Component, pin: &Pin, frame: Motion) -> Result<(), ReadError> {
        let pads = self.pads;
        let Some(stack) = pads.stack(&pin.stack) else {
            self.tally.add(
                Severity::Dropped,
                "pin(s) of parts with a padstack that is not in $PADSTACKS omitted",
                1,
            );
            return Ok(());
        };
        let drill = stack.drill;
        // `k10-mask-faces` pad 4 of the file: a hole with no copper has no `PAD` line.
        let bare = Copper::Plain {
            center: Point::default(),
            shape: PadShape::Round,
            x: drill,
            y: drill,
        };
        let found = self.faces(stack, frame.mirrored);
        let copper = match pads.copper(stack) {
            _ if drill > 0.0 && found.is_empty() => &bare,
            Some(copper) => copper,
            None if drill > 0.0 => {
                self.tally.add(
                    Severity::Dropped,
                    "pad(s) with a hole whose drawing is missing or empty: the copper is omitted, \
                     and the hole is kept",
                    1,
                );
                &bare
            }
            // `k10-bare-openings`: a real pad with the drawing of one that only opens the paste.
            None if self.kicad && !is_no_number(&pin.name) => {
                self.tally.add(
                    Severity::Dropped,
                    "pad(s) with a number but no copper and no hole in the file omitted: KiCad's \
                     export can give a pad the drawing of an opening in the mask or the paste, so \
                     copper can be missing here, and a net can be open",
                    1,
                );
                return Ok(());
            }
            None => {
                self.tally.add(
                    Severity::Dropped,
                    "pin(s) of parts with no copper and no hole omitted: such a pad opens the \
                     solder mask or the paste, and the file does not say which",
                    1,
                );
                return Ok(());
            }
        };
        let number = if self.kicad && is_no_number(&pin.name) {
            ""
        } else {
            pin.name.as_str()
        };
        let net = self.nets.of(&part.name, &pin.name);
        let net = net.as_deref();
        let place = frame.after(pin.at, pin.turn_deg);
        let bottom = self.layers.bottom();
        if drill <= 0.0 {
            if found.is_empty() {
                self.tally.add(
                    Severity::Dropped,
                    "pin(s) of parts on no layer that we know omitted",
                    1,
                );
            }
            for layer in found {
                self.push(part, number, net, copper, place, layer, Vec::new(), None)?;
            }
            return Ok(());
        }
        let hole = Some((drill, !copper.is_all_hole(drill)));
        if copper
            .narrow()
            .is_some_and(|n| n < drill - JOIN && !copper.is_all_hole(drill))
        {
            self.tally.add(
                Severity::Warning,
                "hole(s) wider than the narrow side of their pad: the board likely has a slot \
                 there, whose other size is omitted from the file. They are read as round holes",
                1,
            );
        }
        let (layer, inner) = if found.is_empty() {
            (self.layers.all(self.board), Vec::new())
        } else if found.contains(&0) && found.contains(&bottom) {
            let without = (1..bottom)
                .filter(|i| !found.contains(i))
                .map(|i| (i, Vec::new()))
                .collect();
            (self.layers.all(self.board), without)
        } else {
            self.tally.add(
                Severity::Dropped,
                "further copper layer(s) of pads with a hole omitted: such a pad lacks one face",
                found.len().saturating_sub(1),
            );
            (found.first().copied().unwrap_or(0), Vec::new())
        };
        self.push(part, number, net, copper, place, layer, inner, hole)
    }

    /// Adds one pad. `hole` is its diameter, and whether it is plated.
    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        part: &Component,
        number: &str,
        net: Option<&str>,
        copper: &Copper,
        place: Motion,
        layer: usize,
        inner: Vec<(usize, Vec<Contour>)>,
        hole: Option<(f64, bool)>,
    ) -> Result<(), ReadError> {
        if self.board.copper.len() >= MAX_COPPER {
            return Err(bad(format!("more than {MAX_COPPER} pieces of copper")));
        }
        let number = Some(self.names.copy(number)?);
        let net = net.map(|net| self.names.copy(net)).transpose()?;
        let owner = match part.name.as_str() {
            "" => None,
            name => Some(self.names.copy(name)?),
        };
        let plated = hole.is_some_and(|(_, plated)| plated);
        let at = place.to;
        let shapes = match copper {
            Copper::Plain {
                center,
                shape,
                x,
                y,
            } => {
                // The hole stands on the pad's place, so copper set off from it is an outline.
                if hole.is_none() || distance(*center, Point::default()) <= JOIN {
                    self.board.copper.push(CopperItem::Pad {
                        number,
                        net,
                        inner,
                        layer,
                        at: place.point(*center),
                        shape: *shape,
                        size_x: *x,
                        size_y: *y,
                        bottom: None,
                        rotation_deg: place.turn_deg,
                        hole: hole.map(|(diameter, _)| Hole::Round { diameter }),
                        plated,
                        owner,
                        tented: [None; 2],
                        mask_expansion: [None; 2],
                    });
                    return Ok(());
                }
                vec![place.contour(&pad_outline(*shape, *x, *y, *center, 0.0))]
            }
            Copper::Drawn(contours) => {
                for c in contours {
                    self.segments.spend(c.segments.len())?;
                }
                if self.kicad {
                    // `k10-pad-shapes` and `k10-pad-shapes-turned`.
                    self.tally.add(
                        Severity::Warning,
                        "pad(s) drawn as polygons may differ from the board: KiCad 10 exports \
                         trapezoids upside down, and turns pads with cut corners twice",
                        1,
                    );
                }
                contours.iter().map(|c| place.contour(c)).collect()
            }
        };
        self.board.copper.push(CopperItem::PolygonPad {
            number,
            net,
            inner,
            layer,
            at,
            shapes,
            bottom: None,
            hole: hole.map(|(diameter, _)| Hole::Round { diameter }),
            plated,
            owner,
            tented: [None; 2],
            mask_expansion: [None; 2],
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_gives_the_value_and_none_is_no_number() {
        assert_eq!(
            sheet_value("R 1", "RefDes: R 1, Value: 1\"0 k"),
            Some("1\"0 k")
        );
        assert_eq!(sheet_value("R1", "RefDes: R1, Value: "), Some(""));
        assert_eq!(sheet_value("R1", "RefDes: R12, Value: 4k7"), None);
        assert!(is_no_number("none") && is_no_number("none_12"));
        assert!(!is_no_number("none_") && !is_no_number("nonexx") && !is_no_number("1"));
    }
}
