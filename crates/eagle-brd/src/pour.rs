//! Bounded polygon filling from saved Eagle geometry; see docs/eagle/format-notes.md.
use super::{copper::Attrs, *};
use geo::{
    BooleanOps, BoundingRect, Buffer, Coord, Intersects, LineString, MultiPolygon, Polygon, Rect,
};
use std::panic::{catch_unwind, AssertUnwindSafe};

// Edge has 10,395 wires, vias, and contacts: nearly 4x item headroom per pour.
// The vertex budget fits nearly 3x that item count at 100 vertices each.
const VERTICES: usize = 3_000_000;
const OPERATIONS: usize = 40_000;
/// The obstacle and anchor vertices all pours of a board may use together.
const TOTAL_VERTICES: usize = 10 * VERTICES;
const TOLERANCE: f64 = 0.001;
/// Points closer than this are one point: an arc's computed end and the saved vertex there.
const SAME_POINT: f64 = 1e-6;
type Area = MultiPolygon<f64>;

fn check(area: &Area) -> Result<(), ReadError> {
    let count = area.0.iter().try_fold(0usize, |n, p| {
        p.interiors()
            .iter()
            .chain(std::iter::once(p.exterior()))
            .try_fold(n, |n, r| {
                n.checked_add(r.0.len()).filter(|n| *n <= VERTICES)
            })
    });
    if area.0.iter().any(|p| {
        std::iter::once(p.exterior())
            .chain(p.interiors())
            .any(|r| r.0.iter().any(|c| !c.x.is_finite() || !c.y.is_finite()))
    }) {
        return Err(invalid("nonfinite pour geometry"));
    }
    if count.is_none() {
        return Err(invalid("pour vertex limit exceeded"));
    }
    Ok(())
}
fn checked(area: Area) -> Result<Area, ReadError> {
    check(&area)?;
    Ok(area)
}
fn points(c: &Contour) -> Result<LineString<f64>, ReadError> {
    let mut out = Vec::new();
    for s in &c.segments {
        match *s {
            Segment::Line { from, to } => {
                out.push(Coord {
                    x: from.x,
                    y: from.y,
                });
                out.push(Coord { x: to.x, y: to.y });
            }
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => {
                let sweep = if clockwise {
                    -((start_deg - end_deg).rem_euclid(360.0))
                } else {
                    (end_deg - start_deg).rem_euclid(360.0)
                };
                let sweep = if sweep.abs() < 1e-9 {
                    if clockwise {
                        -360.0
                    } else {
                        360.0
                    }
                } else {
                    sweep
                };
                let step = (2.0
                    * (1.0 - TOLERANCE / radius.max(TOLERANCE))
                        .clamp(-1.0, 1.0)
                        .acos())
                .to_degrees()
                .max(0.01);
                let count = (sweep.abs() / step).ceil() as usize;
                if count > 10_000 {
                    return Err(invalid("pour arc sampling limit exceeded"));
                }
                for i in 0..=count {
                    let a = (start_deg + sweep * i as f64 / count.max(1) as f64).to_radians();
                    out.push(Coord {
                        x: center.x + radius * a.cos(),
                        y: center.y + radius * a.sin(),
                    });
                }
            }
        }
        if out.len() > VERTICES {
            return Err(invalid("pour sampling limit exceeded"));
        }
    }
    out.dedup_by(|b, a| same_point(*a, *b));
    Ok(LineString::new(out))
}
fn same_point(a: Coord<f64>, b: Coord<f64>) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= SAME_POINT
}
/// A closed contour's points. The last point is left out when it repeats the first: a
/// rounding-error gap there can make the geometry engine read the ring backward, and a
/// backward exterior grows to nothing.
fn ring(c: &Contour) -> Result<LineString<f64>, ReadError> {
    let mut line = points(c)?;
    while line.0.len() > 1
        && line
            .0
            .first()
            .zip(line.0.last())
            .is_some_and(|(a, b)| same_point(*a, *b))
    {
        line.0.pop();
    }
    Ok(line)
}
fn area(c: &Contour, holes: &[Contour]) -> Result<Area, ReadError> {
    Ok(MultiPolygon(vec![Polygon::new(
        ring(c)?,
        holes.iter().map(ring).collect::<Result<_, _>>()?,
    )]))
}
fn contour(r: &LineString<f64>) -> Contour {
    Contour {
        segments: r
            .0
            .windows(2)
            .filter_map(|w| {
                let (a, b) = (w.first()?, w.get(1)?);
                Some(Segment::Line {
                    from: Point { x: a.x, y: a.y },
                    to: Point { x: b.x, y: b.y },
                })
            })
            .collect(),
    }
}
// Circumscribed disks and stadiums keep every clearance at least its requested size.
fn stadium(from: Point, to: Point, radius: f64, outward: bool) -> Result<Area, ReadError> {
    let step = 2.0 * (radius / (radius + TOLERANCE)).clamp(0.0, 1.0).acos();
    let half = (std::f64::consts::PI / step.max(1e-9)).ceil().max(4.0) as usize;
    if half > 5_000 {
        return Err(invalid("pour arc sampling limit exceeded"));
    }
    let sampled_radius = if outward {
        radius / (std::f64::consts::PI / (2.0 * half as f64)).cos()
    } else {
        radius
    };
    let direction = (to.y - from.y).atan2(to.x - from.x);
    let mut coords = Vec::new();
    for (at, start) in [
        (to, direction - std::f64::consts::FRAC_PI_2),
        (from, direction + std::f64::consts::FRAC_PI_2),
    ] {
        // Exact tangent endpoints keep the two straight sides at the requested
        // distance. Half-step vertices circumscribe only the rounded caps.
        if outward {
            coords.push(Coord {
                x: at.x + radius * start.cos(),
                y: at.y + radius * start.sin(),
            });
        }
        for i in 0..=half {
            if outward && i == half {
                break;
            }
            let offset = if outward { 0.5 } else { 0.0 };
            let angle = start + std::f64::consts::PI * (i as f64 + offset) / half as f64;
            coords.push(Coord {
                x: at.x + sampled_radius * angle.cos(),
                y: at.y + sampled_radius * angle.sin(),
            });
        }
        if outward {
            let end = start + std::f64::consts::PI;
            coords.push(Coord {
                x: at.x + radius * end.cos(),
                y: at.y + radius * end.sin(),
            });
        }
    }
    Ok(MultiPolygon(vec![Polygon::new(
        LineString::new(coords),
        vec![],
    )]))
}

// Analytic, conservative bounds are computed once, without sampling curves.
fn contour_bounds(c: &Contour) -> Option<Rect<f64>> {
    let mut coords = Vec::new();
    for segment in &c.segments {
        match *segment {
            Segment::Line { from, to } => {
                coords.extend([(from.x, from.y), (to.x, to.y)]);
            }
            Segment::Arc { center, radius, .. } => {
                coords.extend([
                    (center.x - radius, center.y - radius),
                    (center.x + radius, center.y + radius),
                ]);
            }
        }
    }
    LineString::from(coords).bounding_rect()
}
fn grown(bounds: Rect<f64>, distance: f64) -> Rect<f64> {
    Rect::new(
        Coord {
            x: bounds.min().x - distance,
            y: bounds.min().y - distance,
        },
        Coord {
            x: bounds.max().x + distance,
            y: bounds.max().y + distance,
        },
    )
}
fn item_bounds(item: &CopperItem) -> Option<Rect<f64>> {
    let (at, radius) = match item {
        CopperItem::Track {
            from, to, width, ..
        } => {
            return Some(grown(
                Rect::new(
                    Coord {
                        x: from.x,
                        y: from.y,
                    },
                    Coord { x: to.x, y: to.y },
                ),
                *width / 2.0,
            ));
        }
        CopperItem::TrackArc {
            center,
            radius,
            width,
            ..
        } => (*center, radius + width / 2.0),
        CopperItem::Via { at, diameter, .. } => (*at, diameter / 2.0),
        CopperItem::Pad {
            at, size_x, size_y, ..
        } => (*at, size_x.hypot(*size_y) / 2.0),
        CopperItem::PolygonPad { shapes, .. } => {
            let coords: Vec<_> = shapes
                .iter()
                .filter_map(contour_bounds)
                .flat_map(|r| [r.min(), r.max()])
                .collect();
            return LineString::new(coords).bounding_rect();
        }
        CopperItem::Region { contour, .. } => return contour_bounds(contour),
    };
    Some(Rect::new(
        Coord {
            x: at.x - radius,
            y: at.y - radius,
        },
        Coord {
            x: at.x + radius,
            y: at.y + radius,
        },
    ))
}
fn on_layer(item: &CopperItem, layer: usize, board: &Board) -> bool {
    match item {
        CopperItem::Via { layers, .. } => layers.is_none_or(|(a, b)| (a..=b).contains(&layer)),
        CopperItem::Pad { layer: l, .. } | CopperItem::PolygonPad { layer: l, .. } => {
            *l == layer
                || board
                    .layers
                    .get(*l)
                    .is_some_and(|l| l.name == "all copper layers")
        }
        CopperItem::Track { layer: l, .. }
        | CopperItem::TrackArc { layer: l, .. }
        | CopperItem::Region { layer: l, .. } => *l == layer,
    }
}
// Unary union requires consistent exterior and hole winding, including when
// saved package contours and engine-produced contours share a batch.
fn oriented(ring: &LineString<f64>, counterclockwise: bool) -> LineString<f64> {
    let signed: f64 = ring
        .0
        .windows(2)
        .filter_map(|w| {
            let (a, b) = (w.first()?, w.get(1)?);
            Some(a.x * b.y - b.x * a.y)
        })
        .sum();
    let mut ring = ring.clone();
    if (signed > 0.0) != counterclockwise {
        ring.0.reverse();
    }
    ring
}
fn batch(shapes: Vec<Polygon<f64>>) -> Result<Area, ReadError> {
    let shapes = MultiPolygon(shapes);
    check(&shapes)?;
    if shapes.0.is_empty() {
        return Ok(shapes);
    }
    let shapes: Vec<_> = shapes
        .0
        .iter()
        .map(|p| {
            Polygon::new(
                oriented(p.exterior(), true),
                p.interiors().iter().map(|r| oriented(r, false)).collect(),
            )
        })
        .collect();
    checked(geo::unary_union(&shapes))
}

// Stroke sampled boundaries with circumscribed capsules instead of relying on
// the offset engine's default round-join resolution. The extra tolerance covers
// the chord error of sampled input curves.
fn stroke(line: &LineString<f64>, radius: f64) -> Result<Area, ReadError> {
    let mut pieces = Vec::new();
    let mut vertices = 0usize;
    for pair in line.0.windows(2) {
        if let (Some(a), Some(b)) = (pair.first(), pair.get(1)) {
            append(
                &mut pieces,
                &mut vertices,
                stadium(
                    Point { x: a.x, y: a.y },
                    Point { x: b.x, y: b.y },
                    radius,
                    true,
                )?,
            )?;
        }
    }
    batch(pieces)
}
fn expanded(shape: Area, distance: f64) -> Result<Area, ReadError> {
    let mut pieces = Vec::new();
    let mut vertices = 0usize;
    for polygon in &shape.0 {
        for ring in std::iter::once(polygon.exterior()).chain(polygon.interiors()) {
            append(
                &mut pieces,
                &mut vertices,
                stroke(ring, distance + TOLERANCE)?,
            )?;
        }
    }
    append(&mut pieces, &mut vertices, shape)?;
    batch(pieces)
}
fn append(
    pieces: &mut Vec<Polygon<f64>>,
    vertices: &mut usize,
    shape: Area,
) -> Result<(), ReadError> {
    for p in &shape.0 {
        for ring in std::iter::once(p.exterior()).chain(p.interiors()) {
            *vertices = vertices
                .checked_add(ring.0.len())
                .filter(|n| *n <= VERTICES)
                .ok_or_else(|| invalid("pour vertex limit exceeded"))?;
        }
    }
    pieces.extend(shape.0);
    Ok(())
}

fn geometry(
    item: &CopperItem,
    layer: usize,
    board: &Board,
    grow: f64,
    outward: bool,
) -> Result<Option<Area>, ReadError> {
    Ok(match item {
        CopperItem::Track {
            layer: l,
            from,
            to,
            width,
            ..
        } if *l == layer => Some(if outward {
            stadium(*from, *to, *width / 2.0 + grow, true)?
        } else {
            LineString::from(vec![(from.x, from.y), (to.x, to.y)]).buffer(*width / 2.0)
        }),
        CopperItem::TrackArc {
            layer: l,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } if *l == layer => {
            let line = points(&Contour {
                segments: vec![Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                }],
            })?;
            Some(if outward {
                stroke(&line, *width / 2.0 + grow + TOLERANCE)?
            } else {
                line.buffer(*width / 2.0)
            })
        }
        CopperItem::Via {
            at,
            diameter,
            layers,
            ..
        } if layers.is_none_or(|(a, b)| (a..=b).contains(&layer)) => {
            Some(stadium(*at, *at, *diameter / 2.0 + grow, outward)?)
        }
        CopperItem::Pad {
            layer: l,
            at,
            shape,
            size_x,
            size_y,
            rotation_deg,
            ..
        } if *l == layer
            || board
                .layers
                .get(*l)
                .is_some_and(|l| l.name == "all copper layers") =>
        {
            let (sx, sy) = (*size_x, *size_y);
            if matches!(shape, PadShape::Round) {
                return Ok(Some(stadium(*at, *at, sx / 2.0 + grow, outward)?));
            }
            let r = match shape {
                PadShape::Round => sx.min(sy) / 2.0,
                PadShape::Oval => sx.min(sy) / 2.0,
                PadShape::RoundedRectangle { radius_ratio } => sx.min(sy) * radius_ratio,
                _ => 0.0,
            };
            let mut coords = Vec::new();
            for (x, y) in [
                (-sx / 2.0 + r, -sy / 2.0 + r),
                (sx / 2.0 - r, -sy / 2.0 + r),
                (sx / 2.0 - r, sy / 2.0 - r),
                (-sx / 2.0 + r, sy / 2.0 - r),
            ] {
                let p = copper::transform(Point { x, y }, *at, *rotation_deg, false);
                coords.push(Coord { x: p.x, y: p.y });
            }
            // Buffer a center line for stadiums/discs; a reduced rectangle otherwise.
            if sx <= 2.0 * r + 1e-12 || sy <= 2.0 * r + 1e-12 {
                coords.dedup();
                if coords.len() == 1 {
                    Some(stadium(*at, *at, r + grow, outward)?)
                } else {
                    Some(if outward {
                        stroke(&LineString::new(coords), r + grow)?
                    } else {
                        LineString::new(coords).buffer(r)
                    })
                }
            } else {
                Some({
                    let shape = MultiPolygon(vec![Polygon::new(LineString::new(coords), vec![])]);
                    if outward {
                        expanded(shape, r + grow)?
                    } else {
                        shape.buffer(r)
                    }
                })
            }
        }
        CopperItem::PolygonPad {
            layer: l, shapes, ..
        } if *l == layer
            || board
                .layers
                .get(*l)
                .is_some_and(|l| l.name == "all copper layers") =>
        {
            let mut pieces = Vec::new();
            let mut vertices = 0usize;
            for c in shapes {
                append(&mut pieces, &mut vertices, area(c, &[])?)?;
            }
            let result = batch(pieces)?;
            Some(if outward {
                expanded(result, grow)?
            } else {
                result
            })
        }
        _ => None,
    })
}

pub(super) fn draw(
    saved: Vec<(String, Attrs, Vec<Attrs>)>,
    ids: &[u8],
    rules: &Attrs,
    out: &mut ReadOutcome,
) -> Result<(), ReadError> {
    if saved.is_empty() {
        return Ok(());
    }
    fill(saved, ids, rules, out)
}
fn fill(
    mut saved: Vec<(String, Attrs, Vec<Attrs>)>,
    ids: &[u8],
    rules: &Attrs,
    out: &mut ReadOutcome,
) -> Result<(), ReadError> {
    let mut clearance: f64 = 0.0;
    for key in [
        "mdWireWire",
        "mdWirePad",
        "mdWireVia",
        "mdPadPad",
        "mdPadVia",
        "mdViaVia",
    ] {
        if let Some(v) = rules.get(key) {
            let value = copper::rule_length(v)?;
            if value < 0.0 {
                return Err(invalid("negative copper clearance"));
            }
            clearance = clearance.max(value);
        }
    }
    let edge = rules
        .get("mdCopperDimension")
        .map(|v| copper::rule_length(v))
        .transpose()?;
    if edge.is_some_and(|v| v < 0.0) {
        return Err(invalid("negative board clearance"));
    }
    if out.board.outline.outer.segments.is_empty() {
        note(
            &mut out.notes,
            Severity::Warning,
            "Polygon fills could not be clipped: no board outline",
        );
    }
    let copper_bounds: Vec<_> = out.board.copper.iter().map(item_bounds).collect();
    let graphic_bounds: Vec<_> = out
        .board
        .graphics
        .iter()
        .map(|g| match g {
            Graphic::Area { contour, .. } => contour_bounds(contour),
            Graphic::Path { contour, width, .. } => {
                contour_bounds(contour).map(|r| grown(r, *width / 2.0))
            }
            _ => None,
        })
        .collect();
    // Smaller rank wins. Stable order gives deterministic handling of equal ranks.
    saved.sort_by_key(|(_, a, _)| {
        a.get("rank")
            .and_then(|s| s.parse::<u8>().ok())
            .unwrap_or(1)
    });
    if clearance > 0.0 {
        note(&mut out.notes, Severity::Info, "Polygon clearance conservatively uses the largest saved copper rule for every obstacle");
    }
    let mut previous: Vec<(usize, String, u8, Area)> = Vec::new();
    let mut spent = 0usize;
    // Only polygons that we try to fill count against the limit, not those left out by style.
    let mut attempted = 0usize;
    let mut filled = false;
    for (net, a, vertices) in saved {
        let get = |k: &str| {
            a.get(k)
                .map(String::as_str)
                .ok_or_else(|| invalid(format!("missing polygon {k}")))
        };
        let id: u8 = get("layer")?.parse().map_err(invalid)?;
        let Some(layer) = ids.iter().position(|v| *v == id) else {
            note(
                &mut out.notes,
                Severity::Dropped,
                format!("Polygon net {net} on unavailable layer {id} omitted"),
            );
            continue;
        };
        let width = num(get("width")?)?;
        let isolate = a.get("isolate").map(|v| num(v)).transpose()?.unwrap_or(0.0);
        let rank = a
            .get("rank")
            .map(|v| v.parse::<u8>().map_err(invalid))
            .transpose()?
            .unwrap_or(1);
        if width < 0.0 || !(1..=6).contains(&rank) || isolate < 0.0 {
            return Err(invalid("invalid polygon attributes"));
        }
        let isolate = isolate.max(clearance);
        if let Some(spacing) = a.get("spacing") {
            if num(spacing)? < 0.0 {
                return Err(invalid("negative polygon spacing"));
            }
        }
        match a.get("pour").map(String::as_str).unwrap_or("solid") {
            "solid" => (),
            "hatch" => note(
                &mut out.notes,
                Severity::Warning,
                format!("Polygon net {net}: hatch rendered solid; grid orientation and origin are not established by the test boards, so spacing is not drawn"),
            ),
            "cutout" => {
                note(
                    &mut out.notes,
                    Severity::Warning,
                    format!("Polygon cutout on layer {id} not applied: a pour may cover the area that it should leave free"),
                );
                continue;
            }
            _ => {
                note(
                    &mut out.notes,
                    Severity::Dropped,
                    format!("Polygon net {net}: unsupported pour style omitted"),
                );
                continue;
            }
        }
        let pour_index = attempted;
        attempted = attempted.saturating_add(1);
        let computed = catch_unwind(AssertUnwindSafe(|| -> Result<Area, ReadError> {
            if pour_index >= 256 {
                return Err(invalid("pour count limit exceeded"));
            }
            let shapes = copper::shape(
                "polygon",
                &a,
                &vertices,
                layer,
                Point { x: 0.0, y: 0.0 },
                0.0,
                false,
                "",
            )?;
            let Some(Graphic::Area { contour: c, .. }) = shapes.first() else {
                return Err(invalid("polygon has no area"));
            };
            let mut result = checked(area(c, &[])?.buffer(width / 2.0))?;
            let Some(bounds) = result.bounding_rect() else {
                return Err(invalid("empty polygon geometry"));
            };
            if !out.board.outline.outer.segments.is_empty() {
                let board = area(&out.board.outline.outer, &out.board.outline.cutouts)?
                    .buffer(-edge.unwrap_or(0.0));
                result = checked(result.intersection(&board))?;
            }
            let mut work = 0usize;
            let mut obstacles = Vec::new();
            let mut anchors = Vec::new();
            let mut thermal_contacts = Vec::new();
            let mut obstacle_vertices = 0usize;
            let mut anchor_vertices = 0usize;
            let mut count = || -> Result<(), ReadError> {
                work = work.saturating_add(1);
                if work > OPERATIONS {
                    return Err(invalid("pour operation limit exceeded"));
                }
                Ok(())
            };
            for (graphic, cached) in out.board.graphics.iter().zip(&graphic_bounds) {
                if !cached.is_some_and(|r| grown(r, isolate + TOLERANCE).intersects(&bounds)) {
                    continue;
                }
                let shape = match graphic {
                    Graphic::Area {
                        layer: l,
                        contour,
                        holes,
                        ..
                    } if *l == layer => {
                        count()?;
                        Some(expanded(area(contour, holes)?, isolate)?)
                    }
                    Graphic::Path {
                        layer: l,
                        contour,
                        width,
                        ..
                    } if *l == layer => {
                        count()?;
                        Some(stroke(
                            &points(contour)?,
                            *width / 2.0 + isolate + TOLERANCE,
                        )?)
                    }
                    _ => None,
                };
                if let Some(shape) = shape {
                    append(&mut obstacles, &mut obstacle_vertices, shape)?;
                }
            }
            for (item, cached) in out.board.copper.iter().zip(&copper_bounds) {
                let same = item.net() == Some(net.as_str());
                let grow = if same { 0.0 } else { isolate };
                if !on_layer(item, layer, &out.board)
                    || !cached.is_some_and(|r| grown(r, grow + TOLERANCE).intersects(&bounds))
                {
                    continue;
                }
                count()?;
                if let Some(shape) = geometry(item, layer, &out.board, grow, !same)? {
                    if same {
                        if a.get("thermals").is_none_or(|v| v != "no")
                            && matches!(
                                item,
                                CopperItem::Pad { .. }
                                    | CopperItem::PolygonPad { .. }
                                    | CopperItem::Via { .. }
                            )
                        {
                            thermal_contacts.push(shape.clone());
                        }
                        append(&mut anchors, &mut anchor_vertices, shape)?;
                    } else {
                        append(&mut obstacles, &mut obstacle_vertices, shape)?;
                    }
                }
            }
            for (l, n, r, shape) in &previous {
                if *l != layer
                    || !shape
                        .bounding_rect()
                        .is_some_and(|b| grown(b, isolate + TOLERANCE).intersects(&bounds))
                {
                    continue;
                }
                if n == &net {
                    count()?;
                    append(&mut anchors, &mut anchor_vertices, shape.clone())?;
                } else if *r < rank {
                    count()?;
                    append(
                        &mut obstacles,
                        &mut obstacle_vertices,
                        expanded(shape.clone(), isolate)?,
                    )?;
                }
            }
            spent = spent
                .saturating_add(obstacle_vertices)
                .saturating_add(anchor_vertices);
            if spent > TOTAL_VERTICES {
                return Err(invalid("vertex limit of all pours together exceeded"));
            }
            if !obstacles.is_empty() {
                result = checked(result.difference(&batch(obstacles)?))?;
            }
            let anchors = batch(anchors)?;
            if a.get("orphans").is_some_and(|v| v == "no") {
                let before = result.0.len();
                result.0.retain(|p| p.intersects(&anchors));
                if result.0.len() != before {
                    note(
                        &mut out.notes,
                        Severity::Dropped,
                        format!(
                            "Polygon net {net}: {} unconnected islands omitted",
                            before - result.0.len()
                        ),
                    );
                }
            }
            // Check the final fill: clipping, clearances, priorities, and orphan
            // removal can eliminate a contact. Tracks do not request pad reliefs.
            if thermal_contacts
                .iter()
                .any(|shape| result.intersects(shape))
            {
                note(&mut out.notes,Severity::Warning,format!("Polygon net {net}: thermal reliefs were not drawn; complete spoke geometry is not established by saved rules, so connections are solid"));
            }
            Ok(result)
        }));
        let result = match computed {
            Ok(Ok(result)) => result,
            failure => {
                let reason = match failure {
                    Ok(Err(error)) => error.to_string(),
                    _ => "polygon geometry engine panicked".to_string(),
                };
                note(
                    &mut out.notes,
                    Severity::Dropped,
                    format!("Polygon net {net} on layer {id} omitted: {reason}"),
                );
                continue;
            }
        };
        previous.push((layer, net.clone(), rank, result.clone()));
        filled |= !result.0.is_empty();
        for p in &result.0 {
            out.board.copper.push(CopperItem::Region {
                layer,
                contour: contour(p.exterior()),
                holes: p.interiors().iter().map(contour).collect(),
                net: Some(net.clone()),
            });
        }
    }
    if filled {
        note(&mut out.notes, Severity::Info, "Polygon pours are computed by us and written as fixed copper, not as zones: a target program cannot fill them again");
    }
    Ok(())
}
