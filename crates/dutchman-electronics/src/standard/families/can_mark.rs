//! Polarity marks follow numbered pad 1 of a footprint that identifies a polarized capacitor.
//! We use typical marking dimensions, rather than dimensions of a particular product.

use board_model::{Contour, Point, Segment};
use board_step::{Axis, Solid};

use super::super::{has, Extra, Standard, StdPad};
use super::{Part, DARK, LIGHT};

/// Add a mark only when the footprint establishes that pad 1 is plus. A can name or a
/// capacitor designator alone establishes neither polarity nor a numbering convention.
pub(super) fn apply(part: &Part<'_>, one: Option<StdPad>, mut found: Standard) -> Standard {
    if !part.polarized_can() {
        return found;
    }
    let Some(one) = one else { return found };
    let [a, b] = part.pads else { return found };
    if (a.x - b.x).hypot(a.y - b.y) <= 1e-6 || (one != *a && one != *b) {
        return found;
    }
    let center = Point {
        x: (a.x + b.x) / 2.0,
        y: (a.y + b.y) / 2.0,
    };
    let angle = (center.y - one.y).atan2(center.x - one.x).to_degrees();
    let through = a.through && b.through;
    // The can is the first extra of a mounted capacitor and the main body of a radial one.
    let can = if through {
        found.body.first()
    } else {
        found.extras.first().and_then(|extra| extra.solids.first())
    };
    let Some(can) = can else { return found };
    let Some(Segment::Arc { radius, .. }) = can.outline.segments.first() else {
        return found;
    };
    let (radius, bottom, top) = (*radius, can.from, can.to);
    let (outline, from, to, look) = if through {
        // A 60 degree sector of a 0.01 mm sleeve stripe, following the curved outside wall.
        (stripe(center, radius, angle), bottom, top, LIGHT)
    } else {
        // The chord is half a radius from the center, so the black segment is a quarter
        // of the diameter deep. Its 0.01 mm thickness avoids coincident top faces.
        (cap(center, radius, angle), top, top + 0.01, DARK)
    };
    found.extras.push(Extra {
        motion: None,
        name: "minus mark",
        solids: vec![Solid {
            outline,
            openings: Vec::new(),
            axis: Axis::Z,
            from,
            to,
        }],
        look,
    });
    found
}

impl Part<'_> {
    pub(in crate::standard) fn polarized_can(&self) -> bool {
        self.word(&["cp", "cpol", "polarized"])
            && !has(
                &self.footprint,
                &["nonpolar", "non_polar", "non-polar", "bipolar"],
            )
    }
}

fn point(center: Point, radius: f64, angle: f64) -> Point {
    let (sin, cos) = angle.to_radians().sin_cos();
    Point {
        x: center.x + radius * cos,
        y: center.y + radius * sin,
    }
}

fn arc(center: Point, radius: f64, start_deg: f64, end_deg: f64, clockwise: bool) -> Segment {
    Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        clockwise,
    }
}

fn cap(center: Point, radius: f64, angle: f64) -> Contour {
    let (start, end) = (angle - 60.0, angle + 60.0);
    Contour {
        segments: vec![
            arc(center, radius, start, end, false),
            Segment::Line {
                from: point(center, radius, end),
                to: point(center, radius, start),
            },
        ],
    }
}

fn stripe(center: Point, radius: f64, angle: f64) -> Contour {
    let (start, end, outside) = (angle - 30.0, angle + 30.0, radius + 0.01);
    Contour {
        segments: vec![
            arc(center, outside, start, end, false),
            Segment::Line {
                from: point(center, outside, end),
                to: point(center, radius, end),
            },
            arc(center, radius, end, start, true),
            Segment::Line {
                from: point(center, radius, start),
                to: point(center, outside, start),
            },
        ],
    }
}
