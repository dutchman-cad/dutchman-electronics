//! Bounded polygon filling from saved Eagle geometry; see docs/eagle/format-notes.md.
use super::{copper::Attrs, *};
use geo::{BooleanOps, Buffer, Coord, Intersects, LineString, MultiPolygon, Polygon};
use std::panic::{catch_unwind, AssertUnwindSafe};

const VERTICES: usize = 100_000;
const OPERATIONS: usize = 20_000;
type Area = MultiPolygon<f64>;

fn checked(area: Area) -> Result<Area, ReadError> {
    let count = area.0.iter().try_fold(0usize, |n, p| {
        p.interiors()
            .iter()
            .chain(std::iter::once(p.exterior()))
            .try_fold(n, |n, r| {
                n.checked_add(r.0.len()).filter(|n| *n <= VERTICES)
            })
    });
    if count.is_none() {
        return Err(invalid("pour vertex limit exceeded"));
    }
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
                let step = (2.0 * (1.0 - 0.0001 / radius.max(0.0001)).clamp(-1.0, 1.0).acos())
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
    out.dedup();
    Ok(LineString::new(out))
}
fn area(c: &Contour, holes: &[Contour]) -> Result<Area, ReadError> {
    Ok(MultiPolygon(vec![Polygon::new(
        points(c)?,
        holes.iter().map(points).collect::<Result<_, _>>()?,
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
fn disk(at: Point, radius: f64) -> Result<Area, ReadError> {
    area(
        &Contour {
            segments: vec![Segment::Arc {
                center: at,
                radius,
                start_deg: 0.0,
                end_deg: 360.0,
                clockwise: false,
            }],
        },
        &[],
    )
}
fn geometry(item: &CopperItem, layer: usize, board: &Board) -> Result<Option<Area>, ReadError> {
    Ok(match item {
        CopperItem::Track {
            layer: l,
            from,
            to,
            width,
            ..
        } if *l == layer => Some(
            points(&Contour {
                segments: vec![Segment::Line {
                    from: *from,
                    to: *to,
                }],
            })?
            .buffer(*width / 2.0),
        ),
        CopperItem::TrackArc {
            layer: l,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } if *l == layer => Some(
            points(&Contour {
                segments: vec![Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                }],
            })?
            .buffer(*width / 2.0),
        ),
        CopperItem::Via {
            at,
            diameter,
            layers,
            ..
        } if layers.is_none_or(|(a, b)| (a..=b).contains(&layer)) => {
            Some(disk(*at, *diameter / 2.0)?)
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
                return Ok(Some(disk(*at, sx / 2.0)?));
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
                    Some(disk(*at, r)?)
                } else {
                    Some(LineString::new(coords).buffer(r))
                }
            } else {
                Some(MultiPolygon(vec![Polygon::new(LineString::new(coords), vec![])]).buffer(r))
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
            let mut result = MultiPolygon(vec![]);
            for c in shapes {
                result = checked(result.union(&area(c, &[])?))?;
            }
            Some(result)
        }
        _ => None,
    })
}

pub(super) fn draw(
    saved: Vec<(String, Attrs, Vec<Attrs>)>,
    ids: &[u8],
    rules: &Attrs,
    nets: &BTreeMap<usize, String>,
    out: &mut ReadOutcome,
) -> Result<(), ReadError> {
    if saved.is_empty() {
        return Ok(());
    }
    // Like Gerber, contain failures in the third-party boolean engine at the reader boundary.
    catch_unwind(AssertUnwindSafe(|| fill(saved, ids, rules, nets, out)))
        .map_err(|_| invalid("polygon geometry operation failed"))?
}
fn fill(
    mut saved: Vec<(String, Attrs, Vec<Attrs>)>,
    ids: &[u8],
    rules: &Attrs,
    nets: &BTreeMap<usize, String>,
    out: &mut ReadOutcome,
) -> Result<(), ReadError> {
    if saved.len() > 256 {
        return Err(invalid("pour count limit exceeded"));
    }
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
    let board = if out.board.outline.outer.segments.is_empty() {
        note(
            &mut out.notes,
            Severity::Warning,
            "Polygon fills could not be clipped: no board outline",
        );
        None
    } else {
        Some(
            area(&out.board.outline.outer, &out.board.outline.cutouts)?
                .buffer(-edge.unwrap_or(0.0)),
        )
    };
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
    let mut work = 0usize;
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
            _ => {
                note(
                    &mut out.notes,
                    Severity::Dropped,
                    format!("Polygon net {net}: unsupported pour style omitted"),
                );
                continue;
            }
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
        if let Some(b) = &board {
            result = checked(result.intersection(b))?;
        }
        let mut anchors = MultiPolygon(vec![]);
        let mut thermal_contacts = Vec::new();
        for graphic in &out.board.graphics {
            work += 1;
            if work > OPERATIONS {
                return Err(invalid("pour operation limit exceeded"));
            }
            let shape = match graphic {
                Graphic::Area {
                    layer: l,
                    contour,
                    holes,
                    ..
                } if *l == layer => Some(area(contour, holes)?),
                Graphic::Path {
                    layer: l,
                    contour,
                    width,
                    ..
                } if *l == layer => Some(points(contour)?.buffer(*width / 2.0)),
                _ => None,
            };
            if let Some(shape) = shape {
                result = checked(result.difference(&checked(shape.buffer(isolate))?))?;
            }
        }
        for (index, item) in out.board.copper.iter().enumerate() {
            work += 1;
            if work > OPERATIONS {
                return Err(invalid("pour operation limit exceeded"));
            }
            let Some(shape) = geometry(item, layer, &out.board)? else {
                continue;
            };
            let named = match item {
                CopperItem::Track { net, .. } | CopperItem::TrackArc { net, .. } => net.as_ref(),
                _ => nets.get(&index),
            };
            if named == Some(&net) {
                anchors = checked(anchors.union(&shape))?;
                if a.get("thermals").is_none_or(|v| v != "no")
                    && matches!(
                        item,
                        CopperItem::Pad { .. }
                            | CopperItem::PolygonPad { .. }
                            | CopperItem::Via { .. }
                    )
                {
                    thermal_contacts.push(shape);
                }
            } else {
                result = checked(result.difference(&checked(shape.buffer(isolate))?))?;
            }
        }
        for (l, n, r, shape) in &previous {
            if *l == layer && n == &net {
                anchors = checked(anchors.union(shape))?;
            }
            if *l == layer && n != &net && *r < rank {
                result = checked(result.difference(&checked(shape.buffer(isolate))?))?;
            }
        }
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
        previous.push((layer, net.clone(), rank, result.clone()));
        for p in &result.0 {
            out.board.copper.push(CopperItem::Region {
                layer,
                contour: contour(p.exterior()),
                holes: p.interiors().iter().map(contour).collect(),
                net: Some(net.clone()),
            });
        }
    }
    Ok(())
}
