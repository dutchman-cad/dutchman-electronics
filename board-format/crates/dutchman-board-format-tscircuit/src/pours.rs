//! Copper regions as saved pours, on any copper layer of the stack.
//!
//! A region of straight lines without holes is a `polygon` pour. Any other region of lines and
//! circular arcs is a `brep` pour: an outer ring and inner rings of vertices, where a `bulge`
//! turns the edge after its vertex into an arc. Both forms are exact.
use super::{extras, layer, loss, polygon, serialized};
use dutchman_board_core::{Note, Refusal, WorkMeter};
use dutchman_board_model::*;
use serde_json::{json, Value};
use std::collections::BTreeMap;

/// The inner layers the vendored `layer_ref.ts` names: `inner1` to `inner8`.
const MAX_INNER: usize = 8;
/// Degrees: longer arcs become several edges, so a circle has enough vertices for a ring.
const MAX_EDGE_SWEEP: f64 = 90.0;
/// Chords for one curve when we test whether two contours cross.
const CROSSING_SAMPLES: usize = 64;

/// The Circuit JSON name of each copper layer. Inner layers take theirs from the order of the
/// strata, which must name every copper layer from the top to the bottom.
pub(super) fn layer_names(board: &Board) -> BTreeMap<&str, String> {
    let copper = |id: &str| {
        board
            .layers
            .get(id)
            .filter(|l| l.kind == LayerKind::Copper && l.side != Side::None)
    };
    let mut names: BTreeMap<&str, String> = board
        .layers
        .keys()
        .filter(|id| copper(id).is_some())
        .filter_map(|id| Some((id.as_str(), layer(board, id)?.to_string())))
        .collect();
    let stack: Vec<(&str, Side)> = board
        .stackup
        .iter()
        .flat_map(|s| &s.strata)
        .filter_map(|s| s.layer.as_deref())
        .filter_map(|id| Some((id, copper(id)?.side)))
        .collect();
    let all = board
        .layers
        .keys()
        .filter(|id| copper(id).is_some())
        .count();
    if let [(_, Side::Top), inner @ .., (_, Side::Bottom)] = stack.as_slice() {
        if inner.len() <= MAX_INNER
            && stack.len() == all
            && inner.iter().all(|(_, side)| *side == Side::Internal)
        {
            names.extend(
                inner
                    .iter()
                    .enumerate()
                    .map(|(i, (id, _))| (*id, format!("inner{}", i + 1))),
            );
        }
    }
    names
}

/// Writes every copper region of the board, in ID order.
pub(super) fn write(
    bid: &str,
    board: &Board,
    out: &mut Vec<Value>,
    notes: &mut Vec<Note>,
    work: &mut WorkMeter,
) -> Result<(), Refusal> {
    let names = layer_names(board);
    for (id, copper) in &board.copper_regions {
        let path = format!("/boards/{bid}/copper_regions/{id}");
        let net = match &copper.net {
            NetRef::Net { id } if board.nets.contains_key(id) => Some(format!("{bid}/nets/{id}")),
            _ => None,
        };
        let mut written = false;
        for (i, region) in copper.regions.iter().enumerate() {
            let shape = match names.get(copper.layer.as_str()) {
                Some(name) => pour(region, work)?.map(|shape| (shape, name)),
                None => None,
            };
            let Some((mut element, name)) = shape else {
                loss(notes, &path);
                continue;
            };
            if let Some(fields) = element.as_object_mut() {
                fields.insert("type".into(), json!("pcb_copper_pour"));
                fields.insert("pcb_copper_pour_id".into(), json!(format!("{path}/{i}")));
                fields.insert("layer".into(), json!(name));
                if let Some(net) = &net {
                    fields.insert("source_net_id".into(), json!(net));
                }
            }
            out.push(element);
            written = true;
        }
        let mut known = vec!["layer", "regions"];
        if written && net.is_some() {
            known.push("net");
        }
        extras(&serialized(copper), &known, &path, notes);
    }
    Ok(())
}

/// The shape fields of one pour, or `None` when the region is outside the envelope.
fn pour(region: &Region, work: &mut WorkMeter) -> Result<Option<Value>, Refusal> {
    if region.fill_rule.is_some() {
        return Ok(None);
    }
    if region.holes.is_empty() {
        if let Some(points) = polygon(&region.outer) {
            return Ok(Some(json!({"shape":"polygon","points":points})));
        }
    }
    let Some(outer) = ring(&region.outer) else {
        return Ok(None);
    };
    let Some(inner) = region
        .holes
        .iter()
        .map(|hole| ring(hole))
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(None);
    };
    // Rings that cross have no single meaning, so we do not write them.
    if !region.holes.is_empty() && contours_cross(region, work)? {
        return Ok(None);
    }
    Ok(Some(
        json!({"shape":"brep","brep_shape":{"outer_ring":outer,"inner_rings":inner}}),
    ))
}

/// A closed contour of lines and circular arcs as a ring. The vendored `brep.ts` runs an outer
/// ring clockwise and an inner ring counterclockwise, each the reverse of the neutral winding.
fn ring(path: &[CurveUse]) -> Option<Value> {
    let mut found = vertices(path, 1.0)?;
    if found.len() < 3 {
        // Two arcs can close a contour, but two vertices are no ring.
        found = vertices(path, 3.0)?;
    }
    (found.len() >= 3).then(|| json!({ "vertices": found }))
}

/// The start of each edge against the direction of use, with at least `least` edges per curve.
fn vertices(path: &[CurveUse], least: f64) -> Option<Vec<Value>> {
    let mut out = Vec::new();
    for used in path.iter().rev() {
        let (a, b) = used.effective_interval()?;
        let (a, b) = if used.reversed { (a, b) } else { (b, a) };
        let sweep = match used.curve {
            Curve::Line { .. } => 0.0,
            Curve::Arc { sweep, .. } => sweep * (b - a),
            Curve::Circle { .. } => 360.0 * (b - a),
            _ => return None,
        };
        let parts = (sweep.abs() / MAX_EDGE_SWEEP).ceil().max(least);
        // A valid arc turns once at most; this stops any other value.
        if !(1.0..=16.0).contains(&parts) {
            return None;
        }
        // The tangent of a quarter of the edge's sweep, counterclockwise when positive.
        let bulge = (sweep / parts / 4.0).to_radians().tan();
        let mut done = 0.0;
        while done < parts {
            let p = used.curve.point_at(a + (b - a) * done / parts)?;
            out.push(if sweep == 0.0 {
                json!({"x":p.x,"y":p.y})
            } else {
                json!({"x":p.x,"y":p.y,"bulge":bulge})
            });
            done += 1.0;
        }
    }
    Some(out)
}

/// Whether two different contours of one region cross, tested on fine chords. Edges are compared
/// in order of their left ends, so only edges that share a range of X meet.
fn contours_cross(region: &Region, work: &mut WorkMeter) -> Result<bool, Refusal> {
    let mut edges: Vec<(usize, Point, Point)> = Vec::new();
    for (i, path) in std::iter::once(&region.outer)
        .chain(&region.holes)
        .enumerate()
    {
        for used in path {
            let parts = if matches!(used.curve, Curve::Line { .. }) {
                1
            } else {
                CROSSING_SAMPLES
            };
            work.spend(parts as u64)?;
            let points = used.sample(parts);
            edges.extend(
                points
                    .iter()
                    .zip(points.iter().skip(1))
                    .map(|(a, b)| (i, *a, *b)),
            );
        }
    }
    edges.sort_by(|a, b| a.1.x.min(a.2.x).total_cmp(&b.1.x.min(b.2.x)));
    for (n, (i, a, b)) in edges.iter().enumerate() {
        let right = a.x.max(b.x);
        for (j, c, d) in edges.iter().skip(n + 1) {
            if c.x.min(d.x) > right {
                break;
            }
            work.spend(1)?;
            if i != j && segments_cross(*a, *b, *c, *d) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

fn segments_cross(a: Point, b: Point, c: Point, d: Point) -> bool {
    let side = |o: Point, p: Point, q: Point| (p.x - o.x) * (q.y - o.y) - (p.y - o.y) * (q.x - o.x);
    let opposite = |s: f64, t: f64| (s > 0.0 && t < 0.0) || (s < 0.0 && t > 0.0);
    opposite(side(a, b, c), side(a, b, d)) && opposite(side(c, d, a), side(c, d, b))
}
