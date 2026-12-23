//! How far the saved fill of zones stays from the board's edge and from unplated holes.
//!
//! A program that fills a zone again takes those two distances from the board's settings, which
//! our project file may have lowered to the closest copper on the board. The saved fill says what
//! the zones themselves keep, and `crate::zone_rules` states that for them.
use super::*;

/// What the zones of one copper layer keep, in millimeters.
pub(crate) struct Room {
    pub layer: String,
    /// The distance of the fill from the board's edge, or the limit when nothing is closer.
    pub edge: f64,
    /// The same for unplated holes, with the largest zone clearance of the layer as the limit.
    /// `None` when the board has no unplated hole.
    pub hole: Option<f64>,
}

/// The zones of one layer, as the written board states them.
struct Layer {
    /// The largest clearance of its zones.
    clearance: f64,
    /// Whether every one of its zones has a saved fill.
    filled: bool,
}

/// Measures each copper layer whose zones all have a saved fill. `edge_limit` is the largest
/// distance from the board's edge that is of interest.
pub(crate) fn measure(
    board: &str,
    edge_limit: f64,
    meter: &mut WorkMeter,
) -> Result<Vec<Room>, Refusal> {
    let mut parts = Parts::default();
    let mut zones: BTreeMap<String, Layer> = BTreeMap::new();
    forms(board, |form| {
        meter.spend(1)?;
        if word(form, 0) == Some("zone") && find(form, "keepout").is_none() {
            // A zone on several layers names them all, and saves a fill for each.
            let named = find(form, "layer").or_else(|| find(form, "layers"));
            let clearance = find(form, "connect_pads").and_then(|c| value(c, "clearance"));
            for name in named
                .into_iter()
                .flat_map(|list| (1..list.len()).filter_map(move |i| word(list, i)))
            {
                meter.spend(form.len() as u64)?;
                let layer = zones.entry(name.to_string()).or_insert(Layer {
                    clearance: 0.0,
                    filled: true,
                });
                layer.clearance = layer.clearance.max(clearance.unwrap_or(0.0));
                layer.filled &= lists(form).any(|list| {
                    word(list, 0) == Some("filled_polygon")
                        && find(list, "layer").and_then(|l| word(l, 1)) == Some(name)
                });
            }
        }
        parts.add(form);
        Ok(())
    })?;
    let mut rings = Rings::default();
    let mut rooms = Vec::new();
    for (name, layer) in zones {
        if !layer.filled {
            continue;
        }
        let bit = layers(&name);
        let edge = parts.fill_to_edge(bit, edge_limit, meter)?;
        let hole = parts.fill_to_hole(bit, layer.clearance, &mut rings, meter)?;
        rooms.push(Room {
            layer: name,
            edge,
            hole,
        });
    }
    Ok(rooms)
}

impl Parts<'_> {
    /// The pieces of the contours of zone fill on a layer.
    fn fill_pieces(&self, layer: u64) -> Vec<&Piece> {
        self.pieces
            .iter()
            .filter(|piece| {
                self.copper
                    .get(piece.copper)
                    .is_some_and(|c| matches!(c.kind, Kind::Fill) && c.layers & layer != 0)
            })
            .collect()
    }

    /// The least distance of zone fill to the outline or to an unplated slot, which KiCad takes
    /// for an edge too.
    fn fill_to_edge(&self, layer: u64, limit: f64, meter: &mut WorkMeter) -> Result<f64, Refusal> {
        let edges: Vec<(&Edge, f64)> = self
            .outline
            .iter()
            .map(|edge| (edge, 0.0))
            .chain(
                self.holes
                    .iter()
                    .filter(|hole| !hole.plated && hole.slot())
                    .map(|hole| (&hole.axis, hole.radius)),
            )
            .collect();
        let index = BoxIndex::new(
            edges
                .iter()
                .map(|(edge, radius)| edge.bounds().grown(*radius)),
        );
        let mut least = limit;
        for piece in self.fill_pieces(layer) {
            let place = piece.edge.bounds().grown(limit);
            for near in index.near(&place, meter)? {
                let Some((edge, radius)) = edges.get(near) else {
                    continue;
                };
                meter.spend(1)?;
                least = least.min(piece.edge.gap(edge).0 - radius);
            }
        }
        Ok(least.max(0.0))
    }

    /// The least distance of zone fill to an unplated hole, zero when fill covers one.
    fn fill_to_hole(
        &self,
        layer: u64,
        limit: f64,
        rings: &mut Rings,
        meter: &mut WorkMeter,
    ) -> Result<Option<f64>, Refusal> {
        let mut holes = self.holes.iter().filter(|hole| !hole.plated).peekable();
        if holes.peek().is_none() {
            return Ok(None);
        }
        let pieces = self.fill_pieces(layer);
        let index = BoxIndex::new(pieces.iter().map(|piece| piece.edge.bounds()));
        let fills: Vec<&Copper> = self
            .copper
            .iter()
            .filter(|c| matches!(c.kind, Kind::Fill) && c.layers & layer != 0)
            .collect();
        let mut least = limit;
        for hole in holes {
            let place = hole.axis.bounds().grown(hole.radius + limit);
            for near in index.near(&place, meter)? {
                let Some(piece) = pieces.get(near) else {
                    continue;
                };
                meter.spend(1)?;
                least = least.min(piece.edge.gap(&hole.axis).0 - hole.radius);
            }
            for fill in &fills {
                meter.spend(1)?;
                if self.covers(fill, hole.axis.from, rings, meter)? {
                    least = 0.0;
                }
            }
        }
        Ok(Some(least.max(0.0)))
    }
}
