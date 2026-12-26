//! Circular fill pens and the connections they can cut. See the local measurement register.
use super::*;

/// Saved versions with usable pour measurements; other versions use the same assumed pen.
pub(super) fn measured_version(version: &str) -> bool {
    matches!(version, "6.1" | "6.6.0" | "7.6.0" | "7.7.0" | "9.6.2")
}

/// How much farther the pen sweeps than it is wide. The offsets approximate arcs, so without this
/// the swept edge would cross the edge it comes from again and again, and every crossing would
/// add points. With it the edge stays as it was wherever the pen reaches it.
const REACH: f64 = 3.0 * TOLERANCE;

/// The angle between two points of an arc of this radius that a chord may leave by [`TOLERANCE`].
fn arc_step(radius: f64) -> Result<f64, ReadError> {
    if !radius.is_finite() || radius <= 0.0 {
        return Err(invalid("invalid polygon fill pen width"));
    }
    let step =
        (2.0 * (1.0 - TOLERANCE / radius).clamp(-1.0, 1.0).acos()).min(std::f64::consts::FRAC_PI_4);
    if step <= 0.0 || std::f64::consts::TAU / step > 10_000.0 {
        return Err(invalid("pour pen sampling limit exceeded"));
    }
    Ok(step)
}

/// How many points an offset of this ring can have: each corner takes its two ends and an arc
/// over the angle that the edge turns there. A clearance circle of many short edges turns once
/// around in all, not once at every corner.
fn offset_points(ring: &LineString<f64>, step: f64) -> usize {
    let edges: Vec<f64> = ring
        .lines()
        .map(|l| l.delta())
        .filter(|d| d.x != 0.0 || d.y != 0.0)
        .map(|d| d.y.atan2(d.x))
        .collect();
    let next = edges.iter().cycle().skip(1);
    edges.iter().zip(next).fold(0usize, |n, (a, b)| {
        let turn = (b - a).abs();
        let turn = turn.min(std::f64::consts::TAU - turn).max(0.0);
        n.saturating_add((turn / step).ceil() as usize)
            .saturating_add(2)
    })
}

/// The area grown by `distance`, or shrunk by a negative one, with round corners.
fn offset(fill: &Area, distance: f64, step: f64) -> Result<Area, ReadError> {
    check(fill)?;
    let estimate = fill.0.iter().fold(0usize, |n, p| {
        std::iter::once(p.exterior())
            .chain(p.interiors())
            .fold(n, |n, r| n.saturating_add(offset_points(r, step)))
    });
    if estimate > VERTICES {
        return Err(invalid("pour pen vertex limit exceeded"));
    }
    checked(fill.buffer_with_style(BufferStyle::new(distance).line_join(LineJoin::Round(step))))
}

/// Centers where the pen fits, followed by the copper swept by that pen. The final intersection
/// prevents approximated offsets from adding copper inside an obstacle's clearance. The caller
/// owns the geometry panic boundary; every intermediate result has the pour's vertex limit.
pub(super) fn fit(fill: &Area, width: f64) -> Result<Area, ReadError> {
    let radius = width / 2.0;
    let step = arc_step(radius)?;
    let centers = offset(fill, -radius, step)?;
    let swept = offset(&centers, radius + REACH, step)?;
    Ok(without_specks(checked(swept.intersection(fill))?))
}

/// What the pen left out of the copper `old`, with a rim of [`REACH`] of the copper it drew. The
/// two only meet along an edge, and rounding can leave them apart there; with the rim they
/// overlap. The rim stays inside `old`, so it adds nothing to any clearance.
fn left_out(old: &Area, drawn: &Area) -> Result<Area, ReadError> {
    let lost = checked(old.difference(drawn))?;
    if lost.0.is_empty() {
        return Ok(lost);
    }
    checked(offset(&lost, REACH, arc_step(REACH)?)?.intersection(old))
}

/// The copper without the parts and holes of less than [`SHARED`] that rounding leaves where two
/// edges nearly meet: nobody can make them, and a hole without an inside cannot be drawn.
fn without_specks(fill: Area) -> Area {
    let real =
        |ring: &LineString<f64>| Polygon::new(ring.clone(), Vec::new()).unsigned_area() > SHARED;
    MultiPolygon(
        fill.0
            .into_iter()
            .filter(|part| part.unsigned_area() > SHARED)
            .map(|part| {
                let (outer, mut holes) = part.into_inner();
                holes.retain(real);
                Polygon::new(outer, holes)
            })
            .collect(),
    )
}

/// Keep only removed patches needed to preserve previously joined contacts. Other pours,
/// tracks, and layers participate, so a separate conductor can make a neck unnecessary.
pub(super) fn connections(drawn: &mut [Drawn], board: &Board, notes: &mut Vec<Note>) {
    let work = Work::new();
    let nets: BTreeSet<_> = drawn
        .iter()
        .filter(|d| d.before_pen.is_some())
        .map(|d| d.net.clone())
        .collect();
    for net in nets {
        let result = catch_unwind(AssertUnwindSafe(|| preserve(drawn, board, &net, &work)));
        match result {
            Ok(Ok(kept)) => {
                for (layer, area, at) in kept {
                    note(notes, Severity::Warning, format!(
                        "Polygon net {} on copper layer index {layer}: kept {area:.6} mm2 of earlier fill near ({:.3}, {:.3}) mm to preserve a connection through a neck narrower than the fill pen; our clearances may be larger than the export's; check this neck before making the board",
                        short(&net), at.x, at.y,
                    ));
                }
            }
            _ => {
                // Never publish a known new open when the bounded check cannot finish.
                for d in drawn.iter_mut().filter(|d| d.net == net) {
                    if let Some(before) = d.before_pen.take() {
                        d.fill = before;
                        d.fixed = Some(Fixed::PenNeck);
                    }
                }
                note(notes, Severity::Warning, format!(
                    "Polygon net {}: safe fill pen connections could not be checked; kept the earlier fill for this net; check its necks before making the board",
                    short(&net),
                ));
            }
        }
    }
    for d in drawn {
        d.before_pen = None;
    }
}

/// Whether every pair joined before remains joined. Root numbers can change without a split.
fn preserves(before: &[usize], after: &[usize]) -> bool {
    let mut groups = BTreeMap::new();
    before.len() == after.len()
        && before
            .iter()
            .zip(after)
            .all(|(&was, &now)| *groups.entry(was).or_insert(now) == now)
}

type Kept = Vec<(usize, f64, Coord<f64>)>;

/// Which patches join copper that is apart without them: from the last, the smallest, to the
/// first, each one that still brings two pieces together. Those give the same connections as all
/// of them, since every patch left out touched only copper that was one piece already.
fn joining(
    contacts: &Contacts<'_>,
    after: &[Filled<'_>],
    patches: &[Filled<'_>],
) -> Result<Vec<bool>, ReadError> {
    let mut joined = contacts.joined.clone();
    let mut touched: Vec<Vec<usize>> = patches
        .iter()
        .map(|p| p.under.iter().flatten().copied().collect())
        .collect();
    // Each piece of the fitted fills gets a number after those of the net's items.
    let mut firsts = Vec::new();
    for fill in after {
        firsts.push(joined.len());
        for under in &fill.under {
            let piece = joined.len();
            joined.push(piece);
            for &item in under {
                join(&mut joined, piece, item);
            }
        }
    }
    let all: Vec<&Filled<'_>> = patches.iter().collect();
    for (i, (fill, &first)) in after.iter().zip(&firsts).enumerate() {
        let later: Vec<&Filled<'_>> = after.iter().skip(i.saturating_add(1)).collect();
        contacts.compare(fill, &later)?;
        contacts.compare(fill, &all)?;
        let met = contacts.met.borrow();
        for (other, &start) in after.iter().zip(&firsts).skip(i.saturating_add(1)) {
            for &(a, b) in met.get(&(fill.id, other.id)).into_iter().flatten() {
                join(
                    &mut joined,
                    first.saturating_add(a),
                    start.saturating_add(b),
                );
            }
        }
        for (patch, touched) in patches.iter().zip(&mut touched) {
            let found = met.get(&(fill.id, patch.id)).into_iter().flatten();
            touched.extend(found.map(|&(a, _)| first.saturating_add(a)));
        }
    }
    let mut keep = vec![false; patches.len()];
    for (keep, touched) in keep.iter_mut().zip(&touched).rev() {
        let Some((&first, rest)) = touched.split_first() else {
            continue;
        };
        for &other in rest {
            if root(&mut joined, first) != root(&mut joined, other) {
                join(&mut joined, first, other);
                *keep = true;
            }
        }
    }
    Ok(keep)
}

fn preserve(drawn: &mut [Drawn], board: &Board, net: &str, work: &Work) -> Result<Kept, ReadError> {
    if changed(drawn, board, net, work)?.is_empty() {
        return Ok(Vec::new());
    }
    let contacts = Contacts::new(board, net, work)?;
    let mut before = Vec::new();
    let mut after = Vec::new();
    let mut patches = Vec::new();
    let mut vertices = 0usize;
    for (index, d) in drawn.iter().enumerate().filter(|(_, d)| d.net == net) {
        before.push(Filled::new(
            &contacts,
            d.layer,
            d.before_pen.as_ref().unwrap_or(&d.fill),
        )?);
        after.push(Filled::new(&contacts, d.layer, &d.fill)?);
        if let Some(old) = &d.before_pen {
            let lost = left_out(old, &d.fill)?;
            for p in lost.0 {
                for ring in std::iter::once(p.exterior()).chain(p.interiors()) {
                    vertices = vertices.saturating_add(ring.0.len());
                }
                if vertices > TOTAL_VERTICES {
                    return Err(invalid("retained neck vertex limit exceeded"));
                }
                patches.push((index, d.layer, MultiPolygon(vec![p])));
            }
        }
    }
    // Try discarding large patches first. Each retained connected patch must be necessary:
    // later discards can only break more connections, never make an earlier patch redundant.
    patches.sort_by(|a, b| b.2.unsigned_area().total_cmp(&a.2.unsigned_area()));
    let candidates: Vec<_> = patches
        .iter()
        .map(|(_, layer, area)| Filled::new(&contacts, *layer, area))
        .collect::<Result<_, _>>()?;
    let before = roots(&contacts, &before.iter().collect::<Vec<_>>())?;
    // The full check below is made once a patch, so it only sees those that join something.
    let mut keep = joining(&contacts, &after, &candidates)?;
    let joined = |keep: &[bool]| -> Result<bool, ReadError> {
        let fills: Vec<_> = after
            .iter()
            .chain(
                candidates
                    .iter()
                    .zip(keep)
                    .filter_map(|(fill, keep)| keep.then_some(fill)),
            )
            .collect();
        Ok(preserves(&before, &roots(&contacts, &fills)?))
    };
    if !joined(&keep)? {
        return Err(invalid("earlier fill connections could not be restored"));
    }
    for index in 0..keep.len() {
        if !keep.get(index).copied().unwrap_or(false) {
            continue;
        }
        if let Some(value) = keep.get_mut(index) {
            *value = false;
        }
        let needed = !joined(&keep)?;
        if let Some(value) = keep.get_mut(index) {
            *value = needed;
        }
    }
    let mut restored = BTreeMap::<usize, Area>::new();
    let mut kept = Vec::new();
    for ((index, layer, area), keep) in patches.iter().zip(keep) {
        if !keep {
            continue;
        }
        if let Some((at, _)) = place(area) {
            // Without the rim, which the pen draws anyway.
            let own = drawn
                .get(*index)
                .map_or(0.0, |d| area.difference(&d.fill).unsigned_area());
            kept.push((*layer, own, at));
        }
        let fill = restored.entry(*index).or_insert_with(|| {
            drawn
                .get(*index)
                .map_or_else(|| MultiPolygon(Vec::new()), |d| d.fill.clone())
        });
        *fill = checked(fill.union(area))?;
    }
    let final_fills: Vec<_> = drawn
        .iter()
        .enumerate()
        .filter(|(_, d)| d.net == net)
        .map(|(index, d)| Filled::new(&contacts, d.layer, restored.get(&index).unwrap_or(&d.fill)))
        .collect::<Result<_, _>>()?;
    if !preserves(
        &before,
        &roots(&contacts, &final_fills.iter().collect::<Vec<_>>())?,
    ) {
        return Err(invalid("retained neck union lost a connection"));
    }
    // Finish all fallible geometry before changing a pour.
    for (index, fill) in restored {
        if let Some(d) = drawn.get_mut(index) {
            d.fill = fill;
            d.fixed = Some(Fixed::PenNeck);
        }
    }
    Ok(kept)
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
    fn preserving_connections_compares_groups_rather_than_root_numbers() {
        assert!(preserves(&[0, 0, 2], &[7, 7, 8]));
        assert!(preserves(&[0, 1, 2], &[7, 7, 7]));
        assert!(!preserves(&[0, 0, 2], &[7, 8, 8]));
        assert!(!preserves(&[0], &[]));
    }

    #[test]
    fn specks_go_and_real_holes_and_parts_stay() {
        let square = |x: f64, side: f64| {
            LineString::from(vec![
                (x, 1.0),
                (x + side, 1.0),
                (x + side, 1.0 + side),
                (x, 1.0 + side),
                (x, 1.0),
            ])
        };
        let outer = LineString::from(vec![(0.0, 0.0), (9.0, 0.0), (9.0, 9.0), (0.0, 9.0)]);
        let real = Polygon::new(outer.clone(), vec![square(1.0, 1.0), square(4.0, 0.01)]);
        let mut holes = real.interiors().to_vec();
        holes.push(square(6.0, 1e-6));
        let speck = Polygon::new(square(20.0, 1e-6), Vec::new());
        let fill = MultiPolygon(vec![Polygon::new(outer, holes), speck]);
        assert_eq!(without_specks(fill), MultiPolygon(vec![real]));
    }

    fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Polygon<f64> {
        Polygon::new(
            LineString::from(vec![(x0, y0), (x1, y0), (x1, y1), (x0, y1)]),
            Vec::new(),
        )
    }

    #[test]
    fn what_the_pen_leaves_out_overlaps_the_copper_it_draws() {
        // Two 4 mm squares with a neck 0.4 mm wide, and a pen of 0.6 mm.
        let old = MultiPolygon(vec![rect(0.0, 0.0, 4.0, 4.0)])
            .union(&MultiPolygon(vec![rect(4.0, 1.8, 6.0, 2.2)]))
            .union(&MultiPolygon(vec![rect(6.0, 0.0, 10.0, 4.0)]));
        let drawn = fit(&old, 0.6).unwrap();
        assert_eq!(drawn.0.len(), 2);
        let lost = left_out(&old, &drawn).unwrap();
        let neck = lost
            .0
            .iter()
            .find(|p| p.intersects(&Coord { x: 5.0, y: 2.0 }))
            .unwrap();
        for square in &drawn.0 {
            let shared = MultiPolygon(vec![neck.clone()])
                .intersection(&MultiPolygon(vec![square.clone()]))
                .unsigned_area();
            assert!(shared > 0.4 * REACH / 2.0, "{shared}");
        }
        // Nothing outside the old copper.
        assert!(lost.difference(&old).unsigned_area() < 1e-9);
    }

    #[test]
    fn a_circle_of_many_edges_is_estimated_as_one_turn() {
        let circle = |points: usize| {
            LineString::from_iter((0..=points).map(|i| {
                let turn = std::f64::consts::TAU * (i % points) as f64 / points as f64;
                Coord {
                    x: turn.cos(),
                    y: turn.sin(),
                }
            }))
        };
        let step = 0.1;
        // Two ends and one piece of arc for each corner, however many there are.
        assert_eq!(offset_points(&circle(200), step), 600);
        // A square turns by 90 degrees at each corner: 16 pieces.
        assert_eq!(offset_points(&circle(4), step), 4 * (16 + 2));
    }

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
