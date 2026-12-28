use crate::{
    Board, Contour, CopperItem, Graphic, Hole, LayerKind, MaskOpening, Point, ReadError, Segment,
    Side,
};

impl MaskOpening {
    /// Opens a round-ended stroke. The returned areas are united by the drawing code.
    /// Arc strokes use an annular sector and endpoint discs, including strokes wider
    /// than their diameter. Equal arc angles describe a whole ring.
    pub fn stroke(side: Side, segment: Segment, width: f64) -> Result<Vec<Self>, ReadError> {
        let invalid = || ReadError::Invalid("invalid mask opening stroke".into());
        let finite = |p: Point| p.x.is_finite() && p.y.is_finite();
        if !width.is_finite() || width <= 0.0 || width / 2.0 == 0.0 {
            return Err(invalid());
        }
        let opening = |contour, holes| Self {
            side,
            contour,
            holes,
        };
        let circle = |at, radius| {
            Hole::Round {
                diameter: 2.0 * radius,
            }
            .outline(at, 0.0)
        };
        let half = width / 2.0;
        match segment {
            Segment::Line { from, to } => {
                let dx = to.x - from.x;
                let dy = to.y - from.y;
                let length = dx.hypot(dy) + width;
                let center = Point {
                    x: from.x / 2.0 + to.x / 2.0,
                    y: from.y / 2.0 + to.y / 2.0,
                };
                if !finite(from)
                    || !finite(to)
                    || !length.is_finite()
                    || !(center.x.abs() + length).is_finite()
                    || !(center.y.abs() + length).is_finite()
                {
                    return Err(invalid());
                }
                Ok(vec![opening(
                    Hole::Slot {
                        width,
                        length,
                        rotation_deg: dy.atan2(dx).to_degrees(),
                    }
                    .outline(center, 0.0),
                    vec![],
                )])
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => {
                let outer = radius + half;
                if !finite(center)
                    || !radius.is_finite()
                    || radius < 0.0
                    || !start_deg.is_finite()
                    || !end_deg.is_finite()
                    || !(end_deg - start_deg).is_finite()
                    || !(2.0 * outer).is_finite()
                    || !(center.x.abs() + outer).is_finite()
                    || !(center.y.abs() + outer).is_finite()
                {
                    return Err(invalid());
                }
                let inner = radius - half;
                let arc = |r, start, end, cw| Segment::Arc {
                    center,
                    radius: r,
                    start_deg: start,
                    end_deg: end,
                    clockwise: cw,
                };
                let sweep = arc(radius, start_deg, end_deg, clockwise)
                    .sweep_deg()
                    .ok_or_else(invalid)?;
                if sweep.abs() == 360.0 {
                    let holes = if inner > 0.0 {
                        vec![circle(center, inner)]
                    } else {
                        vec![]
                    };
                    return Ok(vec![opening(circle(center, outer), holes)]);
                }
                let at = |r: f64, degrees: f64| {
                    let (sin, cos) = degrees.to_radians().sin_cos();
                    Point {
                        x: center.x + r * cos,
                        y: center.y + r * sin,
                    }
                };
                let inner = inner.max(0.0);
                let mut segments = vec![
                    arc(outer, start_deg, end_deg, clockwise),
                    Segment::Line {
                        from: at(outer, end_deg),
                        to: at(inner, end_deg),
                    },
                    Segment::Line {
                        from: at(inner, start_deg),
                        to: at(outer, start_deg),
                    },
                ];
                if inner > 0.0 {
                    segments.insert(2, arc(inner, end_deg, start_deg, !clockwise));
                }
                Ok(vec![
                    opening(Contour { segments }, vec![]),
                    opening(circle(at(radius, start_deg), half), vec![]),
                    opening(circle(at(radius, end_deg), half), vec![]),
                ])
            }
        }
    }
}

/// The most boxes of mask drawings compared with vias; past it, tenting is left unsaid.
pub const MAX_MASK_REACH_TESTS: usize = 40_000_000;

/// The box around one drawing on the solder mask, which may open the mask over a via.
#[derive(Clone, Copy, Debug)]
pub struct MaskReach {
    side: Side,
    min: Point,
    max: Point,
}

impl MaskReach {
    /// The box around `segments`, grown by `half_width`. An arc counts as its whole circle.
    /// `None` when there is no segment.
    pub fn of(side: Side, segments: &[Segment], half_width: f64) -> Option<Self> {
        let mut min = Point {
            x: f64::INFINITY,
            y: f64::INFINITY,
        };
        let mut max = Point {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
        };
        for segment in segments {
            let (low, high) = match *segment {
                Segment::Line { from, to } => (
                    Point {
                        x: from.x.min(to.x),
                        y: from.y.min(to.y),
                    },
                    Point {
                        x: from.x.max(to.x),
                        y: from.y.max(to.y),
                    },
                ),
                Segment::Arc { center, radius, .. } => (
                    Point {
                        x: center.x - radius,
                        y: center.y - radius,
                    },
                    Point {
                        x: center.x + radius,
                        y: center.y + radius,
                    },
                ),
            };
            min.x = min.x.min(low.x - half_width);
            min.y = min.y.min(low.y - half_width);
            max.x = max.x.max(high.x + half_width);
            max.y = max.y.max(high.y + half_width);
        }
        (min.x <= max.x && min.y <= max.y).then_some(Self { side, min, max })
    }

    fn holds(&self, p: Point) -> bool {
        (self.min.x..=self.max.x).contains(&p.x) && (self.min.y..=self.max.y).contains(&p.y)
    }
}

/// The boxes around the areas and strokes drawn on the solder mask, on the layers that `counts` takes.
pub fn mask_reaches(board: &Board, counts: impl Fn(usize) -> bool) -> Vec<MaskReach> {
    let mut reaches = Vec::new();
    for graphic in &board.graphics {
        let layer = match graphic {
            Graphic::Area { layer, .. }
            | Graphic::Path { layer, .. }
            | Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. } => *layer,
        };
        let Some(side) = board
            .layers
            .get(layer)
            .filter(|l| l.kind == LayerKind::SolderMask && counts(layer))
            .and_then(|l| l.side)
        else {
            continue;
        };
        let mut add = |segments: &[Segment], half: f64| {
            reaches.extend(MaskReach::of(side, segments, half));
        };
        match graphic {
            Graphic::Area { contour, .. } => add(&contour.segments, 0.0),
            Graphic::Path { contour, width, .. } => {
                for segment in &contour.segments {
                    add(std::slice::from_ref(segment), width / 2.0);
                }
            }
            Graphic::Line {
                from, to, width, ..
            } => add(
                &[Segment::Line {
                    from: *from,
                    to: *to,
                }],
                width / 2.0,
            ),
            Graphic::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => add(
                &[Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                }],
                width / 2.0,
            ),
        }
    }
    reaches
}

/// Takes back "tented" for each side of a via whose center lies in the box of a drawing on that
/// side's mask: the drawing may open the mask over it. Once `most_tests` boxes have been compared,
/// the sides left are taken back too. Returns how many sides were.
pub fn unsay_tenting(copper: &mut [CopperItem], reaches: &[MaskReach], most_tests: usize) -> usize {
    let mut left = most_tests;
    let mut unsaid = 0usize;
    for item in copper {
        let CopperItem::Via { at, tented, .. } = item else {
            continue;
        };
        for (state, side) in tented.iter_mut().zip([Side::Top, Side::Bottom]) {
            if *state != Some(true) {
                continue;
            }
            let over = reaches.iter().any(|reach| {
                let spent = left == 0;
                left = left.saturating_sub(1);
                spent || (reach.side == side && reach.holds(*at))
            });
            if over {
                *state = None;
                unsaid = unsaid.saturating_add(1);
            }
        }
    }
    unsaid
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drawing_over_a_via_takes_back_that_its_side_is_tented() {
        // A line from (0, 0) to (10, 0), 1 wide, on the top mask; vias at y = 0.4 and y = 0.6.
        let line = Segment::Line {
            from: Point { x: 0.0, y: 0.0 },
            to: Point { x: 10.0, y: 0.0 },
        };
        let reaches: Vec<_> = MaskReach::of(Side::Top, &[line], 0.5).into_iter().collect();
        let via = |y| CopperItem::Via {
            protection: Default::default(),
            net: None,
            at: Point { x: 5.0, y },
            diameter: 0.3,
            drill: 0.2,
            tented: [Some(true); 2],
            mask_expansion: [None; 2],
            layers: None,
        };
        let sides = |copper: &[CopperItem]| -> Vec<[Option<bool>; 2]> {
            copper
                .iter()
                .filter_map(|c| match c {
                    CopperItem::Via { tented, .. } => Some(*tented),
                    _ => None,
                })
                .collect()
        };
        let mut copper = vec![via(0.4), via(0.6)];
        assert_eq!(unsay_tenting(&mut copper, &reaches, 100), 1);
        assert_eq!(
            sides(&copper),
            [[None, Some(true)], [Some(true), Some(true)]]
        );
        // With no comparisons left, no side is said to be tented.
        let mut copper = vec![via(0.6)];
        assert_eq!(unsay_tenting(&mut copper, &reaches, 0), 2);
        assert_eq!(sides(&copper), [[None, None]]);
    }

    #[test]
    fn a_line_has_its_width_and_round_ends() {
        let openings = MaskOpening::stroke(
            Side::Bottom,
            Segment::Line {
                from: Point { x: 1.0, y: 2.0 },
                to: Point { x: 6.0, y: 2.0 },
            },
            0.5,
        )
        .unwrap();
        assert_eq!(openings.len(), 1);
        assert_eq!(openings[0].side, Side::Bottom);
        let arcs: Vec<_> = openings[0]
            .contour
            .segments
            .iter()
            .filter_map(|s| match s {
                Segment::Arc { center, radius, .. } => Some((*center, *radius)),
                _ => None,
            })
            .collect();
        assert_eq!(
            arcs,
            vec![
                (Point { x: 6.0, y: 2.0 }, 0.25),
                (Point { x: 1.0, y: 2.0 }, 0.25)
            ]
        );
    }

    #[test]
    fn arcs_keep_their_radius_caps_and_ring_hole() {
        for clockwise in [false, true] {
            for width in [0.5, 4.0, 5.0] {
                let arc = |end_deg| Segment::Arc {
                    center: Point { x: 5.0, y: 5.0 },
                    radius: 2.0,
                    start_deg: 350.0,
                    end_deg,
                    clockwise,
                };
                let parts = MaskOpening::stroke(Side::Top, arc(10.0), width).unwrap();
                assert_eq!(parts.len(), 3);
                assert!(
                    matches!(parts[0].contour.segments[0], Segment::Arc { radius, clockwise: cw, .. } if radius == 2.0 + width / 2.0 && cw == clockwise)
                );
                for cap in &parts[1..] {
                    assert!(cap.contour.segments.iter().all(
                        |s| matches!(s, Segment::Arc { radius, .. } if *radius == width / 2.0)
                    ));
                }
                let ring = MaskOpening::stroke(Side::Top, arc(350.0), width).unwrap();
                assert_eq!(ring.len(), 1);
                assert_eq!(ring[0].holes.len(), usize::from(width < 4.0));
            }
        }
    }

    #[test]
    fn invalid_strokes_are_errors() {
        let line = Segment::Line {
            from: Point { x: 0.0, y: 0.0 },
            to: Point { x: 1.0, y: 0.0 },
        };
        for width in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert!(MaskOpening::stroke(Side::Top, line.clone(), width).is_err());
        }
        for radius in [-1.0, f64::NAN, f64::INFINITY] {
            let arc = Segment::Arc {
                center: Point { x: 0.0, y: 0.0 },
                radius,
                start_deg: 0.0,
                end_deg: 90.0,
                clockwise: false,
            };
            assert!(MaskOpening::stroke(Side::Top, arc, 0.5).is_err());
        }
        let overflow = Segment::Line {
            from: Point {
                x: -f64::MAX,
                y: 0.0,
            },
            to: Point {
                x: f64::MAX,
                y: 0.0,
            },
        };
        assert!(MaskOpening::stroke(Side::Top, overflow, 0.5).is_err());
    }
}
