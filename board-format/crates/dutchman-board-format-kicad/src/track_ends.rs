//! Track ends that are meant to meet.
//!
//! KiCad 10.0.9 joins two tracks only where their ends are the same point. A source can give two
//! arcs whose ends are less than a micrometer apart, because each is stored as a center, a
//! radius, and two angles. Its copper overlaps there, but KiCad's design check reports the net
//! as open. So the second end takes the place of the first.

use std::collections::BTreeMap;

use dutchman_board_model::Point;

/// Millimeters: ends this close are one point. It is the tolerance of our comparisons.
const JOIN: f64 = 0.001;

/// Millimeters: KiCad's own unit. Ends closer than this are written as they are.
const SAME: f64 = 0.000_001;

/// The ends written so far on one layer and net, one for each square of `JOIN` millimeters.
#[derive(Default)]
pub(super) struct TrackEnds(BTreeMap<(i64, i64), Point>);

impl TrackEnds {
    /// The ends of a piece of track from `a` to `b`, as they are written. A piece not longer
    /// than twice `JOIN` stays as it is, so that no piece loses its length.
    pub(super) fn piece(&mut self, a: Point, b: Point) -> (Point, Point) {
        if a.distance(b) <= 2.0 * JOIN {
            return (a, b);
        }
        (self.end(a), self.end(b))
    }

    /// The end written before within `JOIN` of `at`, or `at`, which is then one.
    fn end(&mut self, at: Point) -> Point {
        // A number past the range of the key takes its limit, and only shares a square.
        let square = ((at.x / JOIN).floor() as i64, (at.y / JOIN).floor() as i64);
        for x in -1..=1 {
            for y in -1..=1 {
                let near = (square.0.saturating_add(x), square.1.saturating_add(y));
                if let Some(end) = self.0.get(&near).filter(|end| end.distance(at) <= JOIN) {
                    return if end.distance(at) <= SAME { at } else { *end };
                }
            }
        }
        self.0.entry(square).or_insert(at);
        at
    }
}
