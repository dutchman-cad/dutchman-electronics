//! Silkscreen drawings, from the vendored `pcb_silkscreen_line.ts`, `pcb_silkscreen_path.ts`,
//! `pcb_silkscreen_circle.ts`, and `pcb_silkscreen_rect.ts`. Only the circle and the rectangle can
//! be filled, and neither has a hole. Any other filled area becomes filled rectangles: exact ones
//! where all edges are square to one another, and thin parallel strips elsewhere.
use super::drawings::{self, Counted, Sheet, Sink};
use super::growth::Growth;
use super::{arc_points, bare_graphic, extras, full_circle, loss, polygon, side, SAME_POINT};
use dutchman_board_core::{Note, Refusal, RefusalKind, Stage, WorkMeter};
use dutchman_board_model::*;
use serde_json::json;
use std::collections::BTreeSet;

/// The most corners of one filled area that we cut into rectangles, with its arcs as chords.
const MOST_CORNERS: usize = 10_000;
/// The most rectangles that one filled area becomes.
const MOST_PIECES: usize = 4_096;
/// The most rectangles that all filled areas of a board become.
const MOST_BOARD_PIECES: usize = 20_000;
/// The most strips that we cut through one piece of an area.
const MOST_STRIPS: f64 = 50_000.0;
/// Millimeters: how far the edge of the strips may lie from the true edge, and how far when the
/// first needs too many pieces.
const REACH: [f64; 2] = [0.025, 0.05];
/// Millimeters: the most by which a chord that stands for an arc may lie from it.
const SAGITTA: f64 = 0.001;
/// Millimeters: levels of an area that are closer are one level.
const ONE_LEVEL: f64 = 0.001;

const CURVE: &str = "Circuit JSON fills only rectangles and circles. We do not cut an area with \
    a spline edge into rectangles, so its fill was left out";
const TOO_LARGE: &str = "The fill of this silkscreen area was left out: it has more than 10,000 \
    corners, or needs more than 4,096 rectangles, or more than are left of the 20,000 for the board";
const TOO_SLOW: &str = "The fill of this silkscreen area was left out: to cut it into rectangles \
    takes too much of the work that is allowed for one board";
const UNJOINED: &str =
    "The fill of this silkscreen area was left out: we cannot join its contours \
    into pieces of material";
const EMPTY: &str = "The fill of this silkscreen area was left out: no part of it is wide enough \
    for a rectangle";

/// Writes the drawings of the silkscreen, courtyard, fabrication, and mechanical layers. A
/// drawing that is left out is counted.
pub(super) fn graphics(
    b: &Board,
    (bp, parts): (&str, &super::Parts),
    out: &mut Vec<serde_json::Value>,
    notes: &mut Vec<Note>,
    (work, growth): (&mut WorkMeter, &mut Growth),
    counted: &mut Counted,
    // The mask openings that a pour already says.
    exposed: &BTreeSet<&str>,
) -> Result<(), Refusal> {
    let mut left = MOST_BOARD_PIECES;
    for (id, g) in &b.graphics {
        growth.check(out, notes)?;
        if exposed.contains(id.as_str()) {
            continue;
        }
        let path = object_path(bp, "graphics", id);
        let Some(on) = b.layers.get(&g.layer) else {
            counted.add(&g.layer, drawings::NO_KIND, &path);
            continue;
        };
        // Drawings on copper are written by `loose.rs` and the pours.
        if on.kind == LayerKind::Copper {
            continue;
        }
        let owner = parts.of(g.owner.as_ref());
        let why = match on.kind {
            LayerKind::Silkscreen
            | LayerKind::Courtyard
            | LayerKind::Fabrication
            | LayerKind::Mechanical
            | LayerKind::Paste => None,
            LayerKind::SolderMask => Some(drawings::OPENING),
            _ => Some(drawings::NO_KIND),
        };
        if let Some(why) = why {
            counted.add(&g.layer, why, &path);
            continue;
        }
        let Some(side) = side(on.side) else {
            counted.add(&g.layer, drawings::NO_SIDE, &path);
            continue;
        };
        if on.kind == LayerKind::Paste {
            let mut sink = Sink {
                out: &mut *out,
                notes: &mut *notes,
                work: &mut *work,
                growth: &mut *growth,
            };
            drawings::paste(g, (&g.layer, side, owner), &path, &mut sink, counted)?;
            continue;
        }
        if on.kind != LayerKind::Silkscreen {
            let sheet = Sheet {
                kind: on.kind,
                layer: &g.layer,
                side,
                name: on.name.as_deref().filter(|name| !name.is_empty()),
                owner,
            };
            let mut sink = Sink {
                out: &mut *out,
                notes: &mut *notes,
                work: &mut *work,
                growth: &mut *growth,
            };
            drawings::graphic(g, &sheet, &path, &mut sink, counted)?;
            continue;
        }
        let start = out.len();
        // A filled area that no one element draws.
        let cut_up = match &g.geometry {
            GraphicGeometry::Area { region } if g.filled == Some(true) => {
                Some(region).filter(|r| !is_one_element(r))
            }
            _ => None,
        };
        let lost = match cut_up {
            Some(region) => {
                let place = (side, path.as_str());
                match filled_area(
                    g,
                    region,
                    place,
                    out,
                    notes,
                    (&mut *work, &mut *growth),
                    &mut left,
                )? {
                    Some(lost) => Some(lost),
                    // Its note says why nothing was written.
                    None => continue,
                }
            }
            None => graphic(g, side, &path, out, notes, work, growth)?,
        };
        let Some(lost) = lost else {
            counted.add(&g.layer, drawings::NOT_DRAWN, &path);
            continue;
        };
        // The owner repeats on every element, and comes after the element is counted.
        growth.elements(out)?;
        for element in out.iter_mut().skip(start) {
            if let Some(fields) = element.as_object_mut() {
                growth.add(owner.unwrap_or(""))?;
                fields.insert("pcb_component_id".into(), json!(owner.unwrap_or("")));
            }
        }
        for field in lost {
            loss(notes, &format!("{path}/{field}"));
            growth.report(notes)?;
        }
        extras(
            &bare_graphic(g),
            &["layer", "geometry", "stroke", "filled", "owner"],
            &path,
            notes,
        );
        if g.owner.is_some() && owner.is_none() {
            loss(notes, &format!("{path}/owner"));
        }
        let style = g.stroke.as_ref().and_then(|s| s.style);
        if style.is_some_and(|s| s != StrokeStyle::Solid) {
            loss(notes, &format!("{path}/stroke/style"));
        }
    }
    Ok(())
}

/// A rectangle at any turn.
pub(super) struct Rectangle {
    pub(super) center: Point,
    pub(super) width: f64,
    pub(super) height: f64,
    /// Degrees; `None` for an upright one.
    pub(super) turn: Option<f64>,
}

/// The rectangle that four corners in order draw.
pub(super) fn rectangle(corners: &[Point]) -> Option<Rectangle> {
    let &[a, b, c, d] = corners else {
        return None;
    };
    // The diagonals of a parallelogram share their middle, and those of a rectangle are equal.
    let middle = |p: Point, q: Point| Point::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
    let center = middle(a, c);
    let (width, height) = (a.distance(b), b.distance(c));
    let square = center.distance(middle(b, d)) <= SAME_POINT
        && (a.distance(c) - b.distance(d)).abs() <= SAME_POINT;
    if !square || width <= SAME_POINT || height <= SAME_POINT {
        return None;
    }
    let level = |p: Point, q: Point| (p.y - q.y).abs() <= SAME_POINT;
    let plumb = |p: Point, q: Point| (p.x - q.x).abs() <= SAME_POINT;
    let upright = (level(a, b) && plumb(b, c)) || (plumb(a, b) && level(b, c));
    if upright {
        let (minx, maxx) = (a.x.min(c.x), a.x.max(c.x));
        let (miny, maxy) = (a.y.min(c.y), a.y.max(c.y));
        return Some(Rectangle {
            center: Point::new((minx + maxx) / 2.0, (miny + maxy) / 2.0),
            width: maxx - minx,
            height: maxy - miny,
            turn: None,
        });
    }
    Some(Rectangle {
        center,
        width,
        height,
        turn: Some((b.y - a.y).atan2(b.x - a.x).to_degrees()),
    })
}

/// Whether a circle or a rectangle element draws this filled area whole.
pub(super) fn is_one_element(region: &Region) -> bool {
    region.holes.is_empty()
        && (full_circle(&region.outer).is_some()
            || polygon(&region.outer)
                .and_then(|points| rectangle(&points))
                .is_some())
}

/// Writes a filled area as rectangles, and its stroke, if it has one, along each contour. Returns
/// the fields that are lost, or `None` when nothing was written and a note says why.
fn filled_area(
    g: &Graphic,
    region: &Region,
    (l, path): (&str, &str),
    out: &mut Vec<serde_json::Value>,
    notes: &mut Vec<Note>,
    (work, growth): (&mut WorkMeter, &mut Growth),
    left: &mut usize,
) -> Result<Option<Vec<String>>, Refusal> {
    let start = out.len();
    let (most, mut own) = growth.half(work);
    let found = rectangles(region, &mut own, (*left).min(MOST_PIECES));
    // The spending that passes the limit asks for work that is not done.
    work.spend(own.used().min(most))?;
    let found = match found {
        Err(e) if e.code == "budget.max_work_units" => Err(TOO_SLOW),
        found => found?,
    };
    let why = match found {
        Ok(fill) => {
            *left = left.saturating_sub(fill.boxes.len());
            fill.write(l, path, out, growth)?;
            if let Some(bound) = fill.bound {
                let mut note = Note::new(
                    "geometry.approximated",
                    Stage::Encode,
                    format!(
                        "Filled silkscreen area drawn as thin rectangles, whose edge is within \
                         {bound} mm of the true edge"
                    ),
                )
                .with_path(path);
                note.method =
                    Some("Parallel strips, each as wide as the area at its middle".into());
                note.error_bound = Some(bound);
                notes.push(note);
            }
            None
        }
        Err(why) => Some(why),
    };
    growth.check(out, notes)?;
    let mut lost = Vec::new();
    if let Some(stroke) = g.stroke.as_ref().filter(|s| s.width > 0.0) {
        let outer = std::iter::once((String::new(), "outer".to_string(), &region.outer));
        let holes = region
            .holes
            .iter()
            .enumerate()
            .map(|(h, p)| (format!("/holes/{h}"), format!("holes/{h}"), p));
        for (id, field, segments) in outer.chain(holes) {
            let id = format!("{path}{id}");
            let field = format!("geometry/region/{field}");
            if let Some((center, radius)) = full_circle(segments) {
                out.push(json!({"type":"pcb_silkscreen_circle","pcb_silkscreen_circle_id":id,"pcb_component_id":"","layer":l,"center":center,"radius":radius,"stroke_width":stroke.width,"is_filled":false}));
                growth.elements(out)?;
            } else {
                lost.extend(strokes(
                    segments,
                    (&field, &id),
                    l,
                    stroke.width,
                    path,
                    out,
                    notes,
                    work,
                    growth,
                )?);
            }
        }
    }
    let written = out.len() > start;
    if let Some(why) = why {
        let at = if written {
            format!("{path}/filled")
        } else {
            path.to_string()
        };
        notes.push(Note::new("target.feature_dropped", Stage::Encode, why).with_path(&at));
    }
    Ok(written.then_some(lost))
}

/// The rectangles of a filled area, as `[left, bottom, right, top]` in a frame that is turned by
/// `turn` degrees. `bound` is how far their edge may lie from the true edge; `None` when they cover
/// the area exactly.
struct Fill {
    turn: f64,
    boxes: Vec<[f64; 4]>,
    bound: Option<f64>,
}

impl Fill {
    fn write(
        &self,
        l: &str,
        path: &str,
        out: &mut Vec<serde_json::Value>,
        growth: &mut Growth,
    ) -> Result<(), Refusal> {
        let turn = self.turn;
        for (i, &[left, bottom, right, top]) in self.boxes.iter().enumerate() {
            let middle = Point::new((left + right) / 2.0, (bottom + top) / 2.0);
            let center = if turn == 0.0 {
                middle
            } else {
                turned(middle, turn)
            };
            let mut e = json!({"type":"pcb_silkscreen_rect","pcb_silkscreen_rect_id":format!("{path}/fill/{i}"),"pcb_component_id":"","layer":l,"center":center,"width":right - left,"height":top - bottom,"stroke_width":0.0,"has_stroke":false,"is_filled":true});
            if let Some(fields) = e.as_object_mut().filter(|_| turn != 0.0) {
                fields.insert("ccw_rotation".into(), json!(turn));
            }
            out.push(e);
            growth.elements(out)?;
        }
        Ok(())
    }
}

/// A bound on the second derivative of a curve by its parameter, and how far it turns, in
/// degrees. `None` for a spline.
fn bend(curve: &Curve) -> Option<(f64, f64)> {
    let round = |radius: f64, sweep: f64| {
        let turn = sweep.to_radians();
        Some((radius.abs() * turn * turn, sweep.abs()))
    };
    // How much the two legs at a control point differ.
    let legs = |p: Point, q: Point, r: Point| (p.x - 2.0 * q.x + r.x).hypot(p.y - 2.0 * q.y + r.y);
    match *curve {
        Curve::Line { .. } => Some((0.0, 0.0)),
        Curve::Circle { radius, .. } => round(radius, 360.0),
        Curve::Arc { radius, sweep, .. } => round(radius, sweep),
        Curve::Ellipse { rx, ry, .. } => round(rx.max(ry), 360.0),
        Curve::EllipticalArc { rx, ry, sweep, .. } => round(rx.max(ry), sweep),
        Curve::QuadraticBezier { p0, p1, p2 } => Some((2.0 * legs(p0, p1, p2), 0.0)),
        Curve::CubicBezier { p0, p1, p2, p3 } => {
            Some((6.0 * legs(p0, p1, p2).max(legs(p1, p2, p3)), 0.0))
        }
        Curve::Spline { .. } => None,
    }
}

/// The corners of each contour, and how far the chords among them lie from their curves.
type Outlines = (Vec<Vec<Point>>, f64);
/// Rectangles as `[left, bottom, right, top]`, and the height of the highest strip.
type Boxes = (Vec<[f64; 4]>, f64);

/// The contours of an area as corners, with curves as chords, and how far the chords lie from the
/// curves.
fn outlines(
    region: &Region,
    work: &mut WorkMeter,
) -> Result<Result<Outlines, &'static str>, Refusal> {
    let mut contours = Vec::new();
    let mut away = 0.0f64;
    let mut total = 0usize;
    for path in std::iter::once(&region.outer).chain(&region.holes) {
        let mut points: Vec<Point> = Vec::new();
        for used in path {
            let Some((a, b)) = used.effective_interval() else {
                return Ok(Err(CURVE));
            };
            // The most that the second derivative of the curve can be, and the turn in degrees.
            let Some((bend, turn)) = bend(&used.curve) else {
                return Ok(Err(CURVE));
            };
            // A chord over a step `h` of the parameter lies at most `bend * h * h / 8` away.
            let count = ((b - a) * (bend / (8.0 * SAGITTA)).sqrt())
                .max(turn * (b - a) / 45.0)
                .ceil()
                .max(1.0);
            if !count.is_finite() || count > MOST_CORNERS as f64 {
                return Ok(Err(TOO_LARGE));
            }
            total = total.saturating_add(count as usize);
            if total > MOST_CORNERS {
                return Ok(Err(TOO_LARGE));
            }
            work.spend(count as u64)?;
            let step = (b - a) / count;
            away = away.max(bend * step * step / 8.0);
            for p in used.sample(count as usize) {
                if points
                    .last()
                    .is_none_or(|last| last.distance(p) > SAME_POINT)
                {
                    points.push(p);
                }
            }
        }
        if points.len() > 1
            && matches!((points.first(), points.last()), (Some(a), Some(b)) if a.distance(*b) <= SAME_POINT)
        {
            points.pop();
        }
        contours.push(points);
    }
    Ok(Ok((contours, away)))
}

/// The direction of the longest straight edge of an area, the first of equal ones, in degrees from
/// above -90 to 90.
fn longest_edge(region: &Region) -> f64 {
    let mut longest = 0.0;
    let mut turn = 0.0;
    for used in std::iter::once(&region.outer)
        .chain(&region.holes)
        .flatten()
    {
        if !matches!(used.curve, Curve::Line { .. }) {
            continue;
        }
        let Some((a, b)) = used.endpoints() else {
            continue;
        };
        if a.distance(b) > longest + SAME_POINT {
            longest = a.distance(b);
            turn = (b.y - a.y).atan2(b.x - a.x).to_degrees();
        }
    }
    turn -= 180.0 * (turn / 180.0).round();
    if turn <= -90.0 + 1e-9 {
        turn += 180.0;
    }
    if turn.abs() <= 1e-9 {
        0.0
    } else {
        turn
    }
}

/// The contours in a frame that is turned by `turn` degrees.
fn in_frame(contours: &[Vec<Point>], turn: f64) -> Vec<Vec<Point>> {
    let mut framed = contours.to_vec();
    if turn != 0.0 {
        for point in framed.iter_mut().flatten() {
            *point = turned(*point, -turn);
        }
    }
    framed
}

/// The rectangles of a filled area, at most `most`, or why there are none.
fn rectangles(
    region: &Region,
    work: &mut WorkMeter,
    most: usize,
) -> Result<Result<Fill, &'static str>, Refusal> {
    let (contours, away) = match outlines(region, work)? {
        Ok(found) => found,
        Err(why) => return Ok(Err(why)),
    };
    let longest = longest_edge(region);
    // All edges square to one another, and straight: rectangles cover the area exactly.
    let mut upright = longest - 90.0 * (longest / 90.0).round();
    if upright.abs() <= 1e-9 {
        upright = 0.0;
    }
    let straight = std::iter::once(&region.outer)
        .chain(&region.holes)
        .flatten()
        .all(|used| matches!(used.curve, Curve::Line { .. }));
    let framed = in_frame(&contours, upright);
    let square = framed.iter().all(|c| {
        let mut ends = c.iter().zip(c.iter().cycle().skip(1));
        ends.all(|(a, b)| (a.x - b.x).abs() <= SAME_POINT || (a.y - b.y).abs() <= SAME_POINT)
    });
    if straight && square {
        let Some(pieces) = merge_contours(&framed, region.fill_rule, work)? else {
            return Ok(Err(UNJOINED));
        };
        return Ok(match cut(&framed, &pieces, None, most, work)? {
            Some((boxes, _)) if boxes.is_empty() => Err(EMPTY),
            Some((boxes, _)) => Ok(Fill {
                turn: upright,
                boxes,
                bound: None,
            }),
            None => Err(TOO_LARGE),
        });
    }
    // Strips that are level, or that go along the longest straight edge when that needs fewer.
    let mut frames = Vec::new();
    for turn in [0.0, longest] {
        if turn == 0.0 && !frames.is_empty() {
            continue;
        }
        let framed = in_frame(&contours, turn);
        let Some(pieces) = merge_contours(&framed, region.fill_rule, work)? else {
            return Ok(Err(UNJOINED));
        };
        frames.push((turn, framed, pieces));
    }
    for reach in REACH {
        // A strip is half as high on each side of its middle. The rest of the reach is for the
        // chords and for corners that the join moves by less than a millionth.
        let height = 2.0 * (reach - away - 2.0 * SAME_POINT);
        let mut best: Option<Fill> = None;
        for (turn, framed, pieces) in &frames {
            let Some((boxes, highest)) = cut(framed, pieces, Some(height), most, work)? else {
                continue;
            };
            if best.as_ref().is_none_or(|b| boxes.len() < b.boxes.len()) {
                let bound = highest / 2.0 + away + 2.0 * SAME_POINT;
                best = Some(Fill {
                    turn: *turn,
                    boxes,
                    bound: Some((bound * 1e6).ceil() / 1e6),
                });
            }
        }
        if let Some(fill) = best {
            return Ok(if fill.boxes.is_empty() {
                Err(EMPTY)
            } else {
                Ok(fill)
            });
        }
    }
    Ok(Err(TOO_LARGE))
}

/// A point turned around the origin, counterclockwise.
fn turned(p: Point, degrees: f64) -> Point {
    let (sin, cos) = degrees.to_radians().sin_cos();
    Point::new(p.x * cos - p.y * sin, p.x * sin + p.y * cos)
}

/// Cuts each piece of material into rectangles `[left, bottom, right, top]`, and returns them with
/// the height of the highest strip. `None` when there are more than `most`.
///
/// Without a `height`, the edges are level and plumb, and we cut at the height of every corner, so
/// the rectangles are the area. With one, we cut strips no higher than that, also at the top and
/// bottom of each contour and at each level edge, and a strip is as wide as the area at its
/// middle. Rectangles with the same left and right sides that lie on one another are one.
fn cut(
    contours: &[Vec<Point>],
    pieces: &[MergedPiece],
    height: Option<f64>,
    most: usize,
    work: &mut WorkMeter,
) -> Result<Option<Boxes>, Refusal> {
    let mut boxes: Vec<[f64; 4]> = Vec::new();
    let mut highest = 0.0f64;
    for piece in pieces {
        let rings: Vec<&[Point]> = std::iter::once(&piece.outer)
            .chain(&piece.holes)
            .filter_map(|ring| match ring {
                MergedRing::Input(i) => contours.get(*i).map(Vec::as_slice),
                MergedRing::Traced(points) => Some(points.as_slice()),
            })
            .collect();
        // Each edge that is not level, from its lower end to its upper one.
        let mut sides: Vec<(Point, Point)> = Vec::new();
        let mut levels = Vec::new();
        let mut range: Option<(f64, f64)> = None;
        for ring in &rings {
            let mut ring_range: Option<(f64, f64)> = None;
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                ring_range =
                    Some(ring_range.map_or((a.y, a.y), |(lo, hi)| (lo.min(a.y), hi.max(a.y))));
                if (a.y - b.y).abs() <= SAME_POINT {
                    levels.push(a.y);
                } else if a.y < b.y {
                    sides.push((*a, *b));
                } else {
                    sides.push((*b, *a));
                }
                if height.is_none() {
                    levels.push(a.y);
                }
            }
            if let Some((low, high)) = ring_range {
                levels.extend([low, high]);
                range = Some(range.map_or((low, high), |(lo, hi)| (lo.min(low), hi.max(high))));
            }
        }
        let Some((low, high)) = range else {
            continue;
        };
        let close = if height.is_some() {
            ONE_LEVEL
        } else {
            SAME_POINT
        };
        levels.sort_by(f64::total_cmp);
        levels.dedup_by(|a, b| (*a - *b).abs() <= close);
        // The first and last level stay where the piece ends, also when it is very low.
        if levels.len() < 2 {
            levels = vec![low, high];
        } else if let Some(last) = levels.last_mut() {
            *last = high;
        }
        sides.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
        let mut waiting = sides.into_iter().peekable();
        let mut active: Vec<(Point, Point)> = Vec::new();
        // The rectangles that reach the level we are at, and may go on.
        let mut open: Vec<[f64; 4]> = Vec::new();
        let mut strips = 0.0;
        for (&from, &to) in levels.iter().zip(levels.iter().skip(1)) {
            let count = height.map_or(1.0, |h| ((to - from) / h).ceil().max(1.0));
            strips += count;
            if !count.is_finite() || strips > MOST_STRIPS {
                return Ok(None);
            }
            let count = count as u32;
            let step = (to - from) / f64::from(count);
            highest = highest.max(step);
            for n in 0..count {
                let bottom = from + step * f64::from(n);
                let top = if n + 1 == count {
                    to
                } else {
                    from + step * f64::from(n + 1)
                };
                let middle = (bottom + top) / 2.0;
                while let Some(side) = waiting.next_if(|side| side.0.y <= middle) {
                    active.push(side);
                }
                active.retain(|side| side.1.y > middle);
                work.spend(active.len() as u64 + 1)?;
                let mut at: Vec<f64> = active
                    .iter()
                    .map(|(a, b)| a.x + (b.x - a.x) * (middle - a.y) / (b.y - a.y))
                    .collect();
                at.sort_by(f64::total_cmp);
                let mut next = Vec::new();
                // Material lies between the first and second side, the third and fourth, and so on.
                for &[left, right] in at.as_chunks::<2>().0 {
                    if right - left <= SAME_POINT {
                        continue;
                    }
                    work.spend(open.len() as u64 + 1)?;
                    let same = |r: &[f64; 4]| {
                        (r[0] - left).abs() <= SAME_POINT
                            && (r[2] - right).abs() <= SAME_POINT
                            && (r[3] - bottom).abs() <= SAME_POINT
                    };
                    next.push(match open.iter().position(same) {
                        Some(i) => {
                            let [x0, y0, x1, _] = open.swap_remove(i);
                            [x0, y0, x1, top]
                        }
                        None => [left, bottom, right, top],
                    });
                }
                boxes.append(&mut open);
                open = next;
                if boxes.len().saturating_add(open.len()) > most {
                    return Ok(None);
                }
            }
        }
        boxes.append(&mut open);
    }
    Ok(Some((boxes, highest)))
}

/// Writes one drawing. Returns the fields that are left out of what was written, or `None` when
/// nothing was written.
fn graphic(
    g: &Graphic,
    l: &str,
    path: &str,
    out: &mut Vec<serde_json::Value>,
    notes: &mut Vec<Note>,
    work: &mut WorkMeter,
    growth: &mut Growth,
) -> Result<Option<Vec<String>>, Refusal> {
    let (segments, field) = match &g.geometry {
        GraphicGeometry::Path { path } => (path, "geometry/path"),
        GraphicGeometry::Area { region } if region.holes.is_empty() => {
            (&region.outer, "geometry/region/outer")
        }
        _ => return Ok(None),
    };
    let area = matches!(g.geometry, GraphicGeometry::Area { .. });
    let filled = g.filled == Some(true);
    if g.stroke.is_none() && !filled {
        // Nothing says that it has any ink.
        return Ok(None);
    }
    let mut lost = Vec::new();
    if area && g.filled.is_none() {
        lost.push("filled".to_string());
    }
    let width = g.stroke.as_ref().map_or(0.0, |s| s.width);
    if let Some((center, radius)) = full_circle(segments) {
        out.push(json!({"type":"pcb_silkscreen_circle","pcb_silkscreen_circle_id":path,"pcb_component_id":"","layer":l,"center":center,"radius":radius,"stroke_width":width,"is_filled":filled}));
        // A circle has no `has_stroke`, so a filled one cannot say that its edge has a stroke.
        if filled && g.stroke.is_some() {
            lost.push("stroke".to_string());
        }
        return Ok(Some(lost));
    }
    if let Some(r) = polygon(segments)
        .filter(|_| area)
        .and_then(|points| rectangle(&points))
    {
        let mut e = json!({"type":"pcb_silkscreen_rect","pcb_silkscreen_rect_id":path,"pcb_component_id":"","layer":l,"center":r.center,"width":r.width,"height":r.height,"stroke_width":width,"has_stroke":g.stroke.is_some(),"is_filled":filled});
        if let (Some(turn), Some(fields)) = (r.turn, e.as_object_mut()) {
            fields.insert("ccw_rotation".into(), json!(turn));
        }
        out.push(e);
        return Ok(Some(lost));
    }
    // No other element says that it is filled. Its edge alone is not written: an edge needs a
    // stroke width, and the drawing states none.
    let Some(stroke) = &g.stroke else {
        return Ok(None);
    };
    if filled {
        lost.push("filled".to_string());
    }
    let written = out.len();
    lost.extend(strokes(
        segments,
        (field, path),
        l,
        stroke.width,
        path,
        out,
        notes,
        work,
        growth,
    )?);
    Ok((out.len() > written).then_some(lost))
}

/// Writes the pieces of a stroked path as lines and paths, with IDs below `id`. Returns the pieces
/// that are left out, below `field`.
#[allow(clippy::too_many_arguments)]
fn strokes(
    segments: &[CurveUse],
    (field, id): (&str, &str),
    l: &str,
    width: f64,
    path: &str,
    out: &mut Vec<serde_json::Value>,
    notes: &mut Vec<Note>,
    work: &mut WorkMeter,
    growth: &mut Growth,
) -> Result<Vec<String>, Refusal> {
    let mut lost = Vec::new();
    let straight = |s: &CurveUse| matches!(s.curve, Curve::Line { .. });
    // Separate runs preserve disconnected paths without inventing joins.
    let runs = segments.len() > 1 && segments.iter().all(straight);
    for (i, s) in segments.iter().enumerate() {
        let before = out.len();
        if straight(s) {
            if let Some((a, b)) = s.endpoints() {
                out.push(if runs {
                    json!({"type":"pcb_silkscreen_path","pcb_silkscreen_path_id":format!("{id}/{i}"),"pcb_component_id":"","layer":l,"route":[a,b],"stroke_width":width})
                } else {
                    json!({"type":"pcb_silkscreen_line","pcb_silkscreen_line_id":format!("{id}/{i}"),"pcb_component_id":"","layer":l,"stroke_width":width,"x1":a.x,"y1":a.y,"x2":b.x,"y2":b.y})
                });
            }
        } else if let Curve::Arc { radius, sweep, .. } = s.curve {
            match arc_points(s, radius, sweep, path, notes, work) {
                Ok(route) => {
                    growth.points(out.len(), "route", &route)?;
                    out.push(json!({"type":"pcb_silkscreen_path","pcb_silkscreen_path_id":format!("{id}/{i}"),"pcb_component_id":"","layer":l,"route":[],"stroke_width":width}));
                }
                // Too many chords for one drawing: only this arc is left out.
                Err(e) if e.kind == RefusalKind::Unsupported => {}
                Err(e) => return Err(e),
            }
        }
        if out.len() == before {
            lost.push(format!("{field}/{i}"));
        }
        growth.check(out, notes)?;
    }
    Ok(lost)
}
