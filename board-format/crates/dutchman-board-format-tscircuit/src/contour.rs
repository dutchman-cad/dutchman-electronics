//! A closed contour as straight pieces, for the tests of what lies where.
use dutchman_board_core::{BudgetExceeded, WorkMeter};
use dutchman_board_model::*;

/// Chords for one curve.
const SAMPLES: usize = 32;

/// A contour as straight pieces, with the box around it.
pub(super) struct Contour {
    pub(super) points: Vec<Point>,
    low: Point,
    high: Point,
}

impl Contour {
    pub(super) fn new(path: &[CurveUse], work: &mut WorkMeter) -> Result<Contour, BudgetExceeded> {
        work.spend((path.len() as u64).saturating_mul(SAMPLES as u64))?;
        let points = sample_path(path, SAMPLES);
        let (mut low, mut high) = (
            Point::new(f64::INFINITY, f64::INFINITY),
            Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
        );
        for p in &points {
            low = Point::new(low.x.min(p.x), low.y.min(p.y));
            high = Point::new(high.x.max(p.x), high.y.max(p.y));
        }
        Ok(Contour { points, low, high })
    }

    pub(super) fn contains(&self, p: Point, work: &mut WorkMeter) -> Result<bool, BudgetExceeded> {
        work.spend(1)?;
        if p.x < self.low.x || p.x > self.high.x || p.y < self.low.y || p.y > self.high.y {
            return Ok(false);
        }
        work.spend(self.points.len() as u64)?;
        Ok(point_in_polygon(p, &self.points))
    }
}
