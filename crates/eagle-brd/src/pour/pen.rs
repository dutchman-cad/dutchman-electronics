//! Circular fill pens and the connections they can cut. See the local measurement register.
use super::*;

/// Exact saved versions with usable pen measurements. Other versions keep the previous fill.
pub(super) fn measured_version(version: &str) -> bool {
    matches!(version, "6.1" | "7.6.0" | "7.7.0" | "9.6.2")
}

/// Centers where the pen fits, followed by the copper swept by that pen. The final intersection
/// prevents approximated offsets from adding copper inside an obstacle's clearance. The caller
/// owns the geometry panic boundary; every intermediate result has the pour's vertex limit.
pub(super) fn fit(fill: &Area, width: f64) -> Result<Area, ReadError> {
    let radius = width / 2.0;
    if !radius.is_finite() || radius <= 0.0 {
        return Err(invalid("invalid polygon fill pen width"));
    }
    let step =
        (2.0 * (1.0 - TOLERANCE / radius).clamp(-1.0, 1.0).acos()).min(std::f64::consts::FRAC_PI_4);
    if step <= 0.0 || std::f64::consts::TAU / step > 10_000.0 {
        return Err(invalid("pour pen sampling limit exceeded"));
    }
    let offset = |fill: &Area, distance| -> Result<Area, ReadError> {
        check(fill)?;
        let samples = (std::f64::consts::TAU / step).ceil() as usize;
        let estimate = fill.0.iter().fold(0usize, |n, p| {
            std::iter::once(p.exterior())
                .chain(p.interiors())
                .fold(n, |n, r| {
                    n.saturating_add(r.0.len().saturating_mul(samples.saturating_add(1)))
                })
        });
        if estimate > VERTICES {
            return Err(invalid("pour pen vertex limit exceeded"));
        }
        checked(fill.buffer_with_style(BufferStyle::new(distance).line_join(LineJoin::Round(step))))
    };
    let centers = offset(fill, -radius)?;
    let swept = offset(&centers, radius)?;
    checked(swept.intersection(fill))
}

/// Report every net whose previously joined contacts are split by its fitted pours. All pours
/// of the net participate, so another pour or a track can still provide a connection. Touching
/// a pad through a spoke is sufficient: the contact need not contain the pad's center.
pub(super) fn connections(drawn: &mut [Drawn], board: &Board, notes: &mut Vec<Note>) {
    let work = Work::new();
    let nets: BTreeSet<_> = drawn
        .iter()
        .filter(|d| d.before_pen.is_some())
        .map(|d| d.net.as_str())
        .collect();
    for net in nets {
        let result = catch_unwind(AssertUnwindSafe(|| changed(drawn, board, net, &work)));
        match result {
            Ok(Ok(parts)) => {
                if let Some(at) = parts.first() {
                    note(
                        notes,
                        Severity::Warning,
                        format!("Polygon net {}: fitting the fill pen cuts off {} part(s) of the net that this copper joined before, one at ({:.3}, {:.3}) mm; connect them before making the board", short(net), parts.len(), at.x, at.y),
                    );
                }
            }
            _ => note(
                notes,
                Severity::Warning,
                format!("Polygon net {}: whether fitting the fill pen cuts a part of the net off was not checked; check its connections before making the board", short(net)),
            ),
        }
    }
    for d in drawn {
        d.before_pen = None;
    }
}

fn changed(
    drawn: &[Drawn],
    board: &Board,
    net: &str,
    work: &Work,
) -> Result<Vec<Coord<f64>>, ReadError> {
    let contacts = Contacts::new(board, net, work)?;
    let mut before = Vec::new();
    let mut after = Vec::new();
    for d in drawn.iter().filter(|d| d.net == net) {
        before.push(Filled::new(
            &contacts,
            d.layer,
            d.before_pen.as_ref().unwrap_or(&d.fill),
        )?);
        after.push(Filled::new(&contacts, d.layer, &d.fill)?);
    }
    let before = roots(&contacts, &before.iter().collect::<Vec<_>>())?;
    let after = roots(&contacts, &after.iter().collect::<Vec<_>>())?;
    let mut groups: BTreeMap<usize, BTreeMap<usize, Vec<usize>>> = BTreeMap::new();
    for (item, (&was, &now)) in before.iter().zip(&after).enumerate() {
        groups
            .entry(was)
            .or_default()
            .entry(now)
            .or_default()
            .push(item);
    }
    let mut places = Vec::new();
    for parts in groups.into_values() {
        let mut parts: Vec<_> = parts.into_values().collect();
        parts.sort_by_key(|part| std::cmp::Reverse(part.len()));
        for part in parts.iter().skip(1) {
            if let Some(shape) = contacts.shapes.iter().find(|s| part.first() == Some(&s.0)) {
                places.push(shape.3.center());
            }
        }
    }
    Ok(places)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use super::*;

    #[test]
    fn invalid_pens_and_over_budget_offsets_are_rejected() {
        let square = MultiPolygon(vec![Polygon::new(
            LineString::from(vec![(0.0, 0.0), (5.0, 0.0), (5.0, 5.0), (0.0, 5.0)]),
            vec![],
        )]);
        for width in [0.0, -1.0, f64::NAN, f64::INFINITY, 1e15] {
            assert!(fit(&square, width).is_err());
        }
        let large = MultiPolygon(vec![square.0[0].clone(); VERTICES / 8]);
        assert!(fit(&large, 0.2).is_err());
    }

    #[test]
    fn a_spoke_contact_does_not_need_the_pad_center_inside_the_fill() {
        // A 1 mm square pad sits in a 2 mm opening. A 0.2 mm spoke reaches only
        // the right edge of the pad. Its center is outside all pour copper.
        let mut board = Board::default();
        board.layers.push(Layer {
            name: "Top".into(),
            kind: LayerKind::Copper,
            side: Some(Side::Top),
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        board.copper.push(CopperItem::Pad {
            layer: 0,
            at: Point { x: 5.0, y: 5.0 },
            size_x: 1.0,
            size_y: 1.0,
            rotation_deg: 0.0,
            shape: PadShape::Rectangle,
            hole: None,
            plated: false,
            bottom: None,
            net: Some("GND".into()),
            owner: None,
            number: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
            inner: Vec::new(),
        });
        let spoke = MultiPolygon(vec![Polygon::new(
            LineString::from(vec![(5.4, 4.9), (8.0, 4.9), (8.0, 5.1), (5.4, 5.1)]),
            vec![],
        )]);
        let work = Work::new();
        let contacts = Contacts::new(&board, "GND", &work).unwrap();
        assert!(!spoke.intersects(&Coord { x: 5.0, y: 5.0 }));
        assert_eq!(contacts.under(0, &spoke).unwrap(), vec![vec![0]]);
        work.comparisons.set(0);
        assert!(contacts.under(0, &spoke).is_err());
    }
}
