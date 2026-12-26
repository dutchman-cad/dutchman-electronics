//! Bound stroked paths separately from copper-region holes and filled artwork.

use super::{Polygon, Side};

pub(super) const MAX_PATH_SEGMENTS: usize = 4096;

pub(super) struct PathBudget {
    left: usize,
    limit: usize,
    // Top, bottom, and inner layers. Count each affected path once per limit.
    points_dropped: [usize; 3],
    segments_dropped: [usize; 3],
}

impl PathBudget {
    pub(super) fn new(limit: usize) -> Self {
        Self {
            left: limit,
            limit,
            points_dropped: [0; 3],
            segments_dropped: [0; 3],
        }
    }

    /// Charge every flattened point, including the inner rim of a ring.
    pub(super) fn take(&mut self, polygon: &Polygon) -> bool {
        let points = polygon
            .interiors()
            .iter()
            .fold(polygon.exterior().0.len(), |n, ring| {
                n.saturating_add(ring.0.len())
            });
        match self.left.checked_sub(points) {
            Some(left) => {
                self.left = left;
                true
            }
            None => false,
        }
    }

    pub(super) fn omit(&mut self, side: Option<Side>, points: bool) {
        let [top, bottom, inner] = if points {
            &mut self.points_dropped
        } else {
            &mut self.segments_dropped
        };
        let count = match side {
            Some(Side::Top) => top,
            Some(Side::Bottom) => bottom,
            None => inner,
        };
        *count = count.saturating_add(1);
    }

    pub(super) fn messages(&self) -> Vec<String> {
        let mut messages = Vec::new();
        for (counts, reason) in [
            (
                &self.points_dropped,
                format!(
                    "the path drawing budget of {} points is used up",
                    self.limit
                ),
            ),
            (
                &self.segments_dropped,
                format!("the path drawing limit of {MAX_PATH_SEGMENTS} segments is reached"),
            ),
        ] {
            for (&count, side) in counts.iter().zip(["top", "bottom", "inner layers"]) {
                if count > 0 {
                    messages.push(format!(
                        "{count} drawn path(s) were partly or wholly omitted on {side}: {reason}"
                    ));
                }
            }
        }
        messages
    }
}
