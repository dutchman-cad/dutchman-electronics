//! Tracks that a drill takes. A drill removes every bit of copper inside it, so a track or track
//! arc that lies wholly in a hole, clear of its edge, is not on the made board: it is no separate
//! piece of its net, and no missing connection.
use std::collections::BTreeSet;

use rstar::{RTree, RTreeObject, AABB};

use super::round::{Body, TOUCH};
use super::{layered, without_width, Budget};
use crate::{Board, CopperItem, Segment};

struct Drill {
    body: Body,
    /// The layers that a via's drill goes through. A pad's drill goes through the whole board.
    layers: Option<Vec<usize>>,
}
impl RTreeObject for Drill {
    type Envelope = AABB<[f64; 2]>;
    fn envelope(&self) -> Self::Envelope {
        self.body.bounds
    }
}

fn drill(
    board: &Board,
    item: &CopperItem,
    copper: &[usize],
    budget: &mut Budget,
) -> Result<Option<Drill>, &'static str> {
    let (hole, at, turn) = match item {
        CopperItem::Via { at, drill, .. } => {
            return Ok(Some(Drill {
                body: Body::via(*at, *drill)?,
                layers: Some(layered::targets(board, item, copper)?),
            }));
        }
        CopperItem::Pad {
            hole,
            at,
            rotation_deg,
            ..
        } => (hole, at, *rotation_deg),
        CopperItem::PolygonPad { hole, at, .. } => (hole, at, 0.0),
        _ => return Ok(None),
    };
    hole.as_ref()
        .map(|hole| Body::drill(hole, *at, turn, budget).map(|body| Drill { body, layers: None }))
        .transpose()
}

/// The indexes into [`Board::copper`] of the tracks and track arcs that lie wholly in a drill.
pub(super) fn items(board: &Board, budget: &mut Budget) -> Result<BTreeSet<usize>, &'static str> {
    let copper = layered::layers(board)?;
    let mut drills = Vec::new();
    for item in &board.copper {
        budget.work(1)?;
        drills.extend(drill(board, item, &copper, budget)?);
    }
    let drills = RTree::bulk_load(drills);
    let mut drilled = BTreeSet::new();
    for (id, item) in board.copper.iter().enumerate() {
        budget.work(1)?;
        if without_width(item) {
            continue;
        }
        let (layer, segment, width) = match *item {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                ..
            } => (layer, Segment::Line { from, to }, width),
            CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => {
                let arc = Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    clockwise: false,
                };
                (layer, arc, width)
            }
            _ => continue,
        };
        let track = Body::track(&segment, width)?;
        for drill in drills.locate_in_envelope_intersecting(&track.bounds) {
            budget.work(1)?;
            let through = drill.layers.as_ref().is_none_or(|l| l.contains(&layer));
            if through && track.lies_in(&drill.body, -TOUCH, budget)? {
                drilled.insert(id);
                break;
            }
        }
    }
    Ok(drilled)
}
