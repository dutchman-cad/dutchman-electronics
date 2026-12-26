//! `$TRACKS` and `$ROUTES`: tracks, track arcs, and vias, with their nets.
use crate::{
    bad,
    geometry::{distance, JOIN},
    header::Header,
    layers::Layers,
    outline::piece,
    pads::{Copper, Pads},
    text::{Line, Tally},
    Budget,
};
use board_model::{
    Board, CopperItem, PadShape, Point, ReadError, Segment, Severity, ViaProtection,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

/// The net KiCad 10.0.9 writes for copper on no net (`k10-copper-nets`).
const NO_NET: &str = "_noname_";

/// What one record of `$ROUTES` draws.
enum Drawn {
    /// A line or an arc, with the name of its track and of its layer.
    Piece {
        track: Option<Rc<str>>,
        layer: Option<Rc<str>>,
        at: Segment,
    },
    Via {
        stack: String,
        at: Point,
        drill: f64,
    },
}

/// The two sections while they are read. A net, a track, and a layer hold until the next record of
/// their kind; the last two also over a new `ROUTE` (`k10-copper-nets`: the track of its second
/// route has no `LAYER`).
#[derive(Default)]
pub(crate) struct Records {
    /// The widths in `$TRACKS`, in millimeters.
    widths: BTreeMap<String, f64>,
    net: Option<Rc<str>>,
    track: Option<Rc<str>>,
    layer: Option<Rc<str>>,
    /// Each layer that a `LAYER` record names.
    layers: BTreeSet<Rc<str>>,
    drawn: Vec<(Option<Rc<str>>, Drawn)>,
    /// Whether copper comes before the first `ROUTE`.
    pub(crate) unnamed: bool,
}

impl Records {
    /// A record of `$TRACKS`: `TRACK name width`.
    pub(crate) fn track(
        &mut self,
        header: &Header,
        line: &Line,
        tally: &mut Tally,
    ) -> Result<(), ReadError> {
        if line.keyword() != "TRACK" {
            tally.unread(line.keyword(), "TRACKS");
            return Ok(());
        }
        let width = header.length(line, 1)?;
        let first = *self
            .widths
            .entry(line.word(0)?.to_string())
            .or_insert(width);
        if first != width {
            tally.add(
                Severity::Warning,
                "track(s) with the name of another one and another width omitted: the first width \
                 is kept",
                1,
            );
        }
        Ok(())
    }

    /// A record of `$ROUTES`.
    pub(crate) fn route(
        &mut self,
        header: &Header,
        line: &Line,
        tally: &mut Tally,
    ) -> Result<(), ReadError> {
        let drawn = match line.keyword() {
            "ROUTE" => {
                self.net = Some(line.word(0)?.into());
                return Ok(());
            }
            "TRACK" => {
                self.track = Some(line.word(0)?.into());
                return Ok(());
            }
            "LAYER" => {
                let name: Rc<str> = line.word(0)?.into();
                self.layers.insert(name.clone());
                self.layer = Some(name);
                return Ok(());
            }
            "LINE" | "ARC" => match piece(header, line, true, tally)? {
                Some(at) => Drawn::Piece {
                    track: self.track.clone(),
                    layer: self.layer.clone(),
                    at,
                },
                None => return Ok(()),
            },
            // `VIA padstack x y ALL drill name`.
            "VIA" => {
                if line.word(3)? != "ALL" {
                    tally.add(
                        Severity::Warning,
                        "via(s) with a word other than ALL after their place: that word is \
                         omitted, and the layers are those of the padstack",
                        1,
                    );
                }
                Drawn::Via {
                    stack: line.word(0)?.to_string(),
                    at: header.place(line, 1)?,
                    drill: header.length(line, 4)?,
                }
            }
            other => {
                tally.unread(other, "ROUTES");
                return Ok(());
            }
        };
        self.unnamed |= self.net.is_none();
        self.drawn.push((self.net.clone(), drawn));
        Ok(())
    }

    pub(crate) fn layers(&self) -> impl Iterator<Item = &str> {
        self.layers.iter().map(|name| &**name)
    }

    /// Puts the tracks and vias on the board.
    pub(crate) fn finish(
        self,
        header: &Header,
        pads: &Pads,
        layers: &Layers,
        board: &mut Board,
        names: &mut Budget,
        tally: &mut Tally,
    ) -> Result<(), ReadError> {
        for (net, drawn) in self.drawn {
            let net = match net.as_deref() {
                None => None,
                Some(NO_NET) if header.kicad => None,
                Some(name) => Some(names.copy(name)?),
            };
            let item = match drawn {
                Drawn::Piece { track, layer, at } => {
                    let width = track
                        .and_then(|t| self.widths.get(&*t).copied())
                        .filter(|w| *w > 0.0);
                    let Some(width) = width else {
                        tally.add(
                            Severity::Dropped,
                            "piece(s) of tracks omitted: $TRACKS has no width for them",
                            1,
                        );
                        continue;
                    };
                    let Some(layer) = layer.and_then(|l| layers.find(&l)) else {
                        tally.add(
                            Severity::Dropped,
                            "piece(s) of tracks on a layer we do not know omitted",
                            1,
                        );
                        continue;
                    };
                    track_item(at, layer, width, net)
                }
                Drawn::Via { stack, at, drill } => {
                    match via(&stack, at, drill, net, pads, layers, board, tally) {
                        Some(via) => via,
                        None => continue,
                    }
                }
            };
            if board.copper.len() >= MAX_COPPER {
                return Err(bad(format!("more than {MAX_COPPER} pieces of copper")));
            }
            board.copper.push(item);
        }
        Ok(())
    }
}

/// The most pieces of copper of one board.
pub(crate) const MAX_COPPER: usize = 4_000_000;

fn track_item(at: Segment, layer: usize, width: f64, net: Option<String>) -> CopperItem {
    match at {
        Segment::Line { from, to } => CopperItem::Track {
            layer,
            from,
            to,
            width,
            net,
        },
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => CopperItem::TrackArc {
            layer,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            net,
        },
    }
}

/// A via with the pad and the layers of its padstack. `None` for one that we cannot draw, which is
/// counted.
#[allow(clippy::too_many_arguments)]
fn via(
    stack: &str,
    at: Point,
    drill: f64,
    net: Option<String>,
    pads: &Pads,
    layers: &Layers,
    board: &Board,
    tally: &mut Tally,
) -> Option<CopperItem> {
    let known = pads
        .stack(stack)
        .and_then(|s| Some((s, pads.copper(s)?)))
        .filter(|_| drill > 0.0);
    let Some((stack, copper)) = known else {
        tally.add(
            Severity::Dropped,
            "via(s) with no hole, no padstack, or no copper in it omitted",
            1,
        );
        return None;
    };
    let Copper::Plain {
        center,
        shape,
        x,
        y,
    } = copper
    else {
        tally.add(
            Severity::Dropped,
            "via(s) with a pad drawn as a polygon omitted",
            1,
        );
        return None;
    };
    if *shape != PadShape::Round {
        tally.add(
            Severity::Warning,
            "via(s) with a pad that is not round: a ring as wide as its narrow side stands there, \
             and the rest is omitted",
            1,
        );
    }
    if distance(*center, Point::default()) > JOIN {
        tally.add(
            Severity::Warning,
            "via(s) with a pad set off from the hole: that distance is omitted, and the ring \
             stands about the hole",
            1,
        );
    }
    let mut found = Vec::new();
    for name in &stack.layers {
        match layers.find(name) {
            Some(i) => found.push(i),
            None => tally.add(
                Severity::Dropped,
                "layer(s) of vias that we do not know omitted",
                1,
            ),
        }
    }
    let first = found.iter().copied().min();
    let last = found.iter().copied().max();
    let span = match first.zip(last) {
        Some((0, last)) if last == layers.bottom() => None,
        Some((first, last)) if first < last && board.unplaced_copper.is_empty() => {
            Some((first, last))
        }
        _ => {
            tally.add(
                Severity::Warning,
                "via(s) whose padstack does not say where they end: they are read as through vias",
                1,
            );
            None
        }
    };
    Some(CopperItem::Via {
        protection: ViaProtection::default(),
        net,
        at,
        diameter: x.min(*y),
        drill,
        tented: [None; 2],
        mask_expansion: [None; 2],
        layers: span,
    })
}
