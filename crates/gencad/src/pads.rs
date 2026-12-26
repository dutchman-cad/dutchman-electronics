//! `$PADS` and `$PADSTACKS`: what a pad looks like, and on which layers.
use crate::{
    geometry::{self, area, chain, distance, ends, JOIN},
    header::Header,
    outline::piece,
    text::{Line, Tally},
    Budget,
};
use board_model::{Contour, PadShape, Point, ReadError, Segment, Severity};
use std::collections::BTreeMap;

/// The copper of one pad, in the pad's own frame: its hole is at (0, 0).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Copper {
    /// A shape the board model has a name for, `x` wide and `y` high about `center`.
    Plain {
        center: Point,
        shape: PadShape,
        x: f64,
        y: f64,
    },
    /// Closed contours, which may overlap.
    Drawn(Vec<Contour>),
}

const FURTHER: &str = "further drawing(s) of a pad omitted: the first one is kept";

/// One `PAD` of `$PADS` while its drawing is read.
#[derive(Default, PartialEq)]
struct Draft {
    copper: Option<Copper>,
    pieces: Vec<Segment>,
}

impl Draft {
    /// The pad's copper. `None` when it draws nothing.
    fn finish(self, work: &mut Budget, tally: &mut Tally) -> Result<Option<Copper>, ReadError> {
        if self.copper.is_some() {
            tally.add(Severity::Dropped, FURTHER, self.pieces.len());
            return Ok(self.copper);
        }
        let (contours, open) = chain(self.pieces, work)?;
        tally.add(
            Severity::Dropped,
            "piece(s) of pads that close no contour omitted",
            open,
        );
        Ok(match &contours[..] {
            [] => None,
            [one] => Some(plain(one).unwrap_or(Copper::Drawn(contours))),
            _ => {
                tally.add(
                    Severity::Warning,
                    "pad(s) drawn with more than one contour: each is read as copper, so a hole \
                     that one of them stands for is omitted",
                    1,
                );
                Some(Copper::Drawn(contours))
            }
        })
    }
}

/// The plain shape that a contour draws, when it draws one along the pad's axes: a rectangle, or
/// one with four quarter circles of one radius at its corners. KiCad 10.0.9 writes oval and
/// rounded pads that way (`k10-one-thru-hole-pads`, `k10-pad-shapes`).
fn plain(c: &Contour) -> Option<Copper> {
    // More pieces than four sides and four corners draw something else.
    if c.segments.len() > 8 {
        return None;
    }
    let mut low = Point {
        x: f64::INFINITY,
        y: f64::INFINITY,
    };
    let mut high = Point {
        x: f64::NEG_INFINITY,
        y: f64::NEG_INFINITY,
    };
    let mut corners: Vec<(Point, f64)> = Vec::new();
    for s in &c.segments {
        let (a, b) = ends(s);
        for p in [a, b] {
            low = Point {
                x: low.x.min(p.x),
                y: low.y.min(p.y),
            };
            high = Point {
                x: high.x.max(p.x),
                y: high.y.max(p.y),
            };
        }
        match (s, s.sweep_deg()) {
            (Segment::Line { .. }, _) => {
                if (a.x - b.x).abs() > JOIN && (a.y - b.y).abs() > JOIN {
                    return None;
                }
            }
            (Segment::Arc { center, radius, .. }, Some(sweep)) => {
                if (sweep.abs() - 90.0).abs() > 0.1 {
                    return None;
                }
                corners.push((*center, *radius));
            }
            _ => return None,
        }
    }
    let (x, y) = (high.x - low.x, high.y - low.y);
    let short = x.min(y);
    if short <= JOIN {
        return None;
    }
    let radius = match &corners[..] {
        [] => 0.0,
        [(_, r), ..] if corners.len() == 4 => *r,
        _ => return None,
    };
    for (center, r) in &corners {
        let beside = |at: f64, low: f64, high: f64| {
            (at - low - radius).abs() <= JOIN || (high - radius - at).abs() <= JOIN
        };
        if (r - radius).abs() > JOIN
            || !beside(center.x, low.x, high.x)
            || !beside(center.y, low.y, high.y)
        {
            return None;
        }
    }
    // Four corners at one place, or a contour that crosses itself, has another area.
    let expected = x * y - (4.0 - std::f64::consts::PI) * radius * radius;
    if (area(c).abs() - expected).abs() > JOIN * (x + y) {
        return None;
    }
    let shape = if radius <= 0.0 {
        PadShape::Rectangle
    } else if radius < short / 2.0 - JOIN {
        PadShape::RoundedRectangle {
            radius_ratio: radius / short,
        }
    } else if (x - y).abs() <= JOIN {
        PadShape::Round
    } else {
        PadShape::Oval
    };
    Some(Copper::Plain {
        center: Point {
            x: (low.x + high.x) / 2.0,
            y: (low.y + high.y) / 2.0,
        },
        shape,
        x,
        y,
    })
}

/// One `PADSTACK`: a hole, and a pad on each of some layers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Stack {
    /// The hole's diameter in millimeters; 0 for none.
    pub(crate) drill: f64,
    /// The name of its pad: that of the first layer listed.
    pub(crate) pad: Option<String>,
    /// The names of its layers, as listed.
    pub(crate) layers: Vec<String>,
}

/// The two sections while they are read.
#[derive(Default)]
pub(crate) struct Records {
    drafts: BTreeMap<String, Draft>,
    /// The pads whose name comes once more, with what the later record draws.
    drafts_again: Vec<(String, Draft)>,
    /// The pad the lines after its `PAD` line draw, and whether it is the last one of
    /// `drafts_again`.
    pad: Option<(String, bool)>,
    stacks: BTreeMap<String, Stack>,
    /// The padstacks whose name comes once more, with what the later record says.
    again: Vec<(String, Stack)>,
    /// The padstack that `PAD` lines belong to, and whether it is the last one of `again`.
    stack: Option<(String, bool)>,
}

/// The pads and padstacks of a file, by name.
#[derive(Default)]
pub(crate) struct Pads {
    copper: BTreeMap<String, Copper>,
    stacks: BTreeMap<String, Stack>,
}

/// The most layers of one padstack that we keep.
const MAX_LAYERS: usize = 256;

impl Records {
    /// A record of `$PADS`.
    pub(crate) fn pad(
        &mut self,
        header: &Header,
        line: &Line,
        tally: &mut Tally,
    ) -> Result<(), ReadError> {
        let keyword = line.keyword();
        if keyword == "PAD" {
            // `PAD name shape drill`. The shape is told by the lines that follow, and the
            // padstacks that use the pad have the drill again.
            let name = line.word(0)?.to_string();
            // Vias of one size and different protection share a name in `k10-all-features`, each
            // time with the same drawing.
            let again = self.drafts.contains_key(&name);
            if again {
                self.drafts_again.push((name.clone(), Draft::default()));
            } else {
                self.drafts.insert(name.clone(), Draft::default());
            }
            self.pad = Some((name, again));
            return Ok(());
        }
        if !matches!(keyword, "CIRCLE" | "RECTANGLE" | "LINE" | "ARC") {
            tally.unread(keyword, "PADS");
            return Ok(());
        }
        let draft = match &self.pad {
            Some((_, true)) => self.drafts_again.last_mut().map(|(_, d)| d),
            Some((name, false)) => self.drafts.get_mut(name),
            None => None,
        };
        let Some(draft) = draft else {
            tally.unread(keyword, "PADS");
            return Ok(());
        };
        let copper = match keyword {
            "CIRCLE" => {
                let diameter = 2.0 * header.length(line, 2)?;
                Copper::Plain {
                    center: header.local(line, 0)?,
                    shape: PadShape::Round,
                    x: diameter,
                    y: diameter,
                }
            }
            "RECTANGLE" => {
                let corner = header.local(line, 0)?;
                let size = header.local(line, 2)?;
                Copper::Plain {
                    center: Point {
                        x: corner.x + size.x / 2.0,
                        y: corner.y + size.y / 2.0,
                    },
                    shape: PadShape::Rectangle,
                    x: size.x,
                    y: size.y,
                }
            }
            _ => {
                if let Some(s) = piece(header, line, false, tally)? {
                    geometry::push(&mut draft.pieces, s)?;
                }
                return Ok(());
            }
        };
        let empty = matches!(copper, Copper::Plain { x, y, .. } if x <= 0.0 || y <= 0.0);
        if empty {
            tally.add(
                Severity::Dropped,
                "pad drawing(s) without a size omitted",
                1,
            );
        } else if draft.copper.is_some() {
            tally.add(Severity::Dropped, FURTHER, 1);
        } else {
            draft.copper = Some(copper);
        }
        Ok(())
    }

    /// A record of `$PADSTACKS`.
    pub(crate) fn padstack(
        &mut self,
        header: &Header,
        line: &Line,
        tally: &mut Tally,
    ) -> Result<(), ReadError> {
        match line.keyword() {
            "PADSTACK" => {
                let name = line.word(0)?.to_string();
                let stack = Stack {
                    drill: header.length(line, 1)?.max(0.0),
                    ..Stack::default()
                };
                let again = self.stacks.contains_key(&name);
                if again {
                    self.again.push((name.clone(), stack));
                } else {
                    self.stacks.insert(name.clone(), stack);
                }
                self.stack = Some((name, again));
            }
            "PAD" => {
                let stack = match &self.stack {
                    Some((_, true)) => self.again.last_mut().map(|(_, s)| s),
                    Some((name, false)) => self.stacks.get_mut(name),
                    None => None,
                };
                let Some(stack) = stack else {
                    tally.unread("PAD", "PADSTACKS");
                    return Ok(());
                };
                let (pad, layer) = (line.word(0)?, line.word(1)?);
                if [2, 3]
                    .iter()
                    .any(|i| line.get(*i).is_some_and(|w| w != "0"))
                {
                    tally.add(
                        Severity::Dropped,
                        "number(s) after the layer of a padstack's pad omitted: we do not know \
                         what they mean",
                        1,
                    );
                }
                if stack.layers.len() >= MAX_LAYERS {
                    tally.add(
                        Severity::Dropped,
                        "layer(s) of padstacks past the first 256 omitted",
                        1,
                    );
                    return Ok(());
                }
                match &stack.pad {
                    None => stack.pad = Some(pad.to_string()),
                    Some(first) if first == pad => {}
                    Some(_) => tally.add(
                        Severity::Dropped,
                        "padstack layer(s) with a pad of their own: that pad is omitted, and the \
                         padstack's first pad stands there",
                        1,
                    ),
                }
                if !stack.layers.iter().any(|l| l == layer) {
                    stack.layers.push(layer.to_string());
                }
            }
            other => tally.unread(other, "PADSTACKS"),
        }
        Ok(())
    }

    /// Joins the drawings and puts the padstacks right.
    pub(crate) fn finish(
        self,
        header: &Header,
        work: &mut Budget,
        tally: &mut Tally,
    ) -> Result<Pads, ReadError> {
        let differ = self
            .again
            .iter()
            .filter(|(name, stack)| self.stacks.get(name) != Some(stack))
            .count();
        tally.add(
            Severity::Warning,
            "padstack(s) with the name of another one and other contents omitted: the first one \
             is kept",
            differ,
        );
        let differ = self
            .drafts_again
            .iter()
            .filter(|(name, draft)| self.drafts.get(name) != Some(draft))
            .count();
        tally.add(
            Severity::Warning,
            "pad(s) with the name of another one and another drawing omitted: the first one is \
             kept",
            differ,
        );
        let mut pads = Pads {
            stacks: self.stacks,
            ..Pads::default()
        };
        for (name, draft) in self.drafts {
            if let Some(copper) = draft.finish(work, tally)? {
                pads.copper.insert(name, copper);
            }
        }
        if header.kicad {
            pads.replace_flipped();
        }
        Ok(pads)
    }
}

impl Pads {
    /// KiCad's option `--flip-bottom-pads` gives the bottom parts padstacks named like another one
    /// with an `F` at the end, on layers that the board does not have. Those take the layers of
    /// the other one. Proof: `k10-one-bottom-resistor.flip` and `k10-oval-drills.flip`, beside the
    /// same boards without the option.
    fn replace_flipped(&mut self) {
        let flipped: Vec<(String, Vec<String>)> = self
            .stacks
            .iter()
            .filter_map(|(name, stack)| {
                let twin = self.stacks.get(name.strip_suffix('F')?)?;
                (twin.pad == stack.pad && twin.drill == stack.drill)
                    .then(|| (name.clone(), twin.layers.clone()))
            })
            .collect();
        for (name, layers) in flipped {
            if let Some(stack) = self.stacks.get_mut(&name) {
                stack.layers = layers;
            }
        }
    }

    pub(crate) fn stack(&self, name: &str) -> Option<&Stack> {
        self.stacks.get(name)
    }

    pub(crate) fn stacks(&self) -> impl Iterator<Item = &Stack> {
        self.stacks.values()
    }

    /// The copper of a padstack's pad. `None` for a padstack that names no pad, or one that draws
    /// nothing.
    pub(crate) fn copper(&self, stack: &Stack) -> Option<&Copper> {
        self.copper.get(stack.pad.as_ref()?)
    }
}

impl Copper {
    /// Whether a round hole at the pad's zero point leaves no copper around it.
    pub(crate) fn is_all_hole(&self, drill: f64) -> bool {
        matches!(self, Self::Plain { center, shape: PadShape::Round | PadShape::Oval, x, y }
            if distance(*center, Point::default()) <= JOIN && x.max(*y) <= drill + JOIN)
    }

    /// How wide the copper is across its narrow side, for a plain shape.
    pub(crate) fn narrow(&self) -> Option<f64> {
        match self {
            Self::Plain { x, y, .. } => Some(x.min(*y)),
            Self::Drawn(_) => None,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
mod tests {
    use super::*;
    use board_model::pad_outline;

    fn shape(shape: PadShape, x: f64, y: f64) -> Option<Copper> {
        plain(&pad_outline(shape, x, y, Point { x: 1.0, y: -2.0 }, 0.0))
    }

    #[test]
    fn plain_shapes_are_told_from_their_outlines() {
        for (drawn, x, y) in [
            (PadShape::Rectangle, 3.0, 2.0),
            (PadShape::RoundedRectangle { radius_ratio: 0.25 }, 3.0, 2.0),
            (PadShape::Oval, 2.0, 1.4),
            (PadShape::Oval, 1.0, 2.5),
            (PadShape::Round, 1.8, 1.8),
        ] {
            let Some(Copper::Plain {
                center,
                shape: found,
                x: wide,
                y: high,
            }) = shape(drawn, x, y)
            else {
                panic!("{drawn:?}");
            };
            assert!(distance(center, Point { x: 1.0, y: -2.0 }) < 1e-9);
            assert!((wide - x).abs() < 1e-9 && (high - y).abs() < 1e-9);
            match (drawn, found) {
                (
                    PadShape::RoundedRectangle { radius_ratio: a },
                    PadShape::RoundedRectangle { radius_ratio: b },
                ) => assert!((a - b).abs() < 1e-9),
                _ => assert_eq!(drawn, found),
            }
        }
    }

    #[test]
    fn other_outlines_stay_as_they_are() {
        let turned = pad_outline(PadShape::Rectangle, 3.0, 2.0, Point::default(), 30.0);
        assert_eq!(plain(&turned), None);
        let points = [(-1.0, -1.0), (1.0, -1.0), (2.0, 1.0), (-2.0, 1.0)];
        let segments = (0..4)
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % 4]);
                Segment::Line {
                    from: Point { x: a.0, y: a.1 },
                    to: Point { x: b.0, y: b.1 },
                }
            })
            .collect();
        assert_eq!(plain(&Contour { segments }), None);
    }
}
