//! The outline: lines and arcs on layer 10, chained into closed contours.

use std::collections::BTreeMap;

use board_model::{Contour, Note, Outline, Point, ReadError, Segment, Severity};

use crate::{coordinate, note, to_mm, MAX_OUTLINE_PIECES, OUTLINE_LAYER};

/// Ends of drawn pieces this close (mm) are one point. The SCSI board's pieces miss each other
/// by up to 0.03 mm; a file's pieces that are farther apart are not joined.
const JOIN_TOLERANCE_MM: f64 = 0.1;

/// One drawn piece of the outline, in millimeters, running from `start` to `end`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Piece {
    start: Point,
    end: Point,
    arc: Option<ArcPart>,
}

#[derive(Clone, Copy, Debug)]
struct ArcPart {
    center: Point,
    radius: f64,
    start_deg: f64,
    end_deg: f64,
    clockwise: bool,
}

impl Piece {
    fn reversed(self) -> Piece {
        Piece {
            start: self.end,
            end: self.start,
            arc: self.arc.map(|a| ArcPart {
                start_deg: a.end_deg,
                end_deg: a.start_deg,
                clockwise: !a.clockwise,
                ..a
            }),
        }
    }
}

fn dist(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// Reads the layer-10 lines and arcs of the shape list, and counts every other record.
pub(crate) fn collect(
    shapes: &[serde_json::Value],
    origin: Point,
    notes: &mut Vec<Note>,
) -> Result<Vec<Piece>, ReadError> {
    let mut pieces = Vec::new();
    let mut skipped: BTreeMap<String, usize> = BTreeMap::new();
    let mut circles_on_outline = 0usize;
    for shape in shapes {
        let Some(text) = shape.as_str() else {
            *skipped.entry("non-text".into()).or_default() += 1;
            continue;
        };
        let fields: Vec<&str> = text.split('~').collect();
        let kind = fields.first().copied().unwrap_or_default();
        let on_outline = match kind {
            "TRACK" | "ARC" => fields.get(2).copied() == Some(OUTLINE_LAYER),
            _ => false,
        };
        if kind == "CIRCLE" && fields.get(5).copied() == Some(OUTLINE_LAYER) {
            circles_on_outline += 1;
        }
        if !on_outline {
            *skipped.entry(kind.to_owned()).or_default() += 1;
            continue;
        }
        if kind == "TRACK" {
            track(
                fields.get(4).copied().unwrap_or_default(),
                origin,
                &mut pieces,
            )?;
        } else {
            pieces.push(arc(fields.get(4).copied().unwrap_or_default(), origin)?);
        }
        if pieces.len() > MAX_OUTLINE_PIECES {
            return Err(ReadError::Invalid(format!(
                "more than {MAX_OUTLINE_PIECES} outline pieces"
            )));
        }
    }
    if circles_on_outline > 0 {
        notes.push(note(
            Severity::Dropped,
            format!(
                "EasyEDA: {circles_on_outline} circles on the outline layer were not read (no test board draws an outline or cutout as a circle)"
            ),
        ));
    }
    if !skipped.is_empty() {
        let list: Vec<String> = skipped.iter().map(|(k, n)| format!("{n} {k}")).collect();
        notes.push(note(
            Severity::Dropped,
            format!(
                "EasyEDA: records other than outline lines and arcs were not read: {}",
                list.join(", ")
            ),
        ));
    }
    Ok(pieces)
}

/// A TRACK's points: "x y x y ...", one line between each two neighbors.
fn track(points: &str, origin: Point, out: &mut Vec<Piece>) -> Result<(), ReadError> {
    let numbers = points
        .split_whitespace()
        .map(|t| coordinate(t, "an outline coordinate"))
        .collect::<Result<Vec<f64>, _>>()?;
    if numbers.len() & 1 == 1 || numbers.len() < 4 {
        return Err(ReadError::Invalid(
            "an outline line has an odd number of coordinates or fewer than two points".into(),
        ));
    }
    let pts: Vec<Point> = numbers
        .chunks_exact(2)
        .filter_map(|c| match c {
            [x, y] => Some(to_mm(*x, *y, origin)),
            _ => None,
        })
        .collect();
    for pair in pts.windows(2) {
        if let [a, b] = pair {
            out.push(Piece {
                start: *a,
                end: *b,
                arc: None,
            });
        }
    }
    Ok(())
}

/// An ARC's path: "M x y A rx ry rotation large sweep x y", in an SVG-like form. The file's Y
/// runs downward, so a sweep flag of 1 (clockwise on screen) is clockwise in the model too.
fn arc(path: &str, origin: Point) -> Result<Piece, ReadError> {
    let t: Vec<&str> = path.split_whitespace().collect();
    let not_yet = || {
        ReadError::NotYet(format!(
            "an outline arc written in a form no test board shows: {path:?}"
        ))
    };
    let [m, x0, y0, a, rx, ry, rot, large, sweep, x1, y1] = t.as_slice() else {
        return Err(not_yet());
    };
    if *m != "M" || *a != "A" {
        return Err(not_yet());
    }
    let num = |s: &str| coordinate(s, "an outline arc number");
    let (rx, ry, rot) = (num(rx)?, num(ry)?, num(rot)?);
    if rot != 0.0 || (rx - ry).abs() > 1e-9 || rx <= 0.0 {
        return Err(not_yet());
    }
    let flag = |s: &str| match s {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(not_yet()),
    };
    let (large, clockwise) = (flag(large)?, flag(sweep)?);
    let p = to_mm(num(x0)?, num(y0)?, origin);
    let q = to_mm(num(x1)?, num(y1)?, origin);
    let chord = dist(p, q);
    if chord < 1e-9 {
        return Err(not_yet());
    }
    // A radius too short for the chord is scaled up to half the chord, as SVG does.
    let radius = (rx * crate::MM_PER_UNIT).max(chord / 2.0);
    let half = (radius * radius - chord * chord / 4.0).max(0.0).sqrt();
    // Left of the direction p to q, when the center lies there: counter-clockwise and small,
    // or clockwise and large.
    let side = if clockwise == large { 1.0 } else { -1.0 };
    let (nx, ny) = (-(q.y - p.y) / chord, (q.x - p.x) / chord);
    let center = Point {
        x: (p.x + q.x) / 2.0 + side * half * nx,
        y: (p.y + q.y) / 2.0 + side * half * ny,
    };
    let angle = |a: Point| {
        (a.y - center.y)
            .atan2(a.x - center.x)
            .to_degrees()
            .rem_euclid(360.0)
    };
    Ok(Piece {
        start: p,
        end: q,
        arc: Some(ArcPart {
            center,
            radius,
            start_deg: angle(p),
            end_deg: angle(q),
            clockwise,
        }),
    })
}

/// Chains the pieces into closed contours: the one with the largest bounding box is the board,
/// closed contours inside it are cutouts.
pub(crate) fn close(pieces: Vec<Piece>, notes: &mut Vec<Note>) -> Result<Outline, ReadError> {
    if pieces.is_empty() {
        return Err(ReadError::Invalid(format!(
            "no outline: the file draws no lines or arcs on layer {OUTLINE_LAYER}"
        )));
    }
    let mut left = pieces;
    let mut loops: Vec<Vec<Piece>> = Vec::new();
    while !left.is_empty() {
        let first = left.remove(0);
        let mut chain = vec![first];
        let mut end = first.end;
        while dist(end, first.start) > JOIN_TOLERANCE_MM || chain.len() < 2 {
            let best = left
                .iter()
                .enumerate()
                .flat_map(|(i, p)| [(i, dist(end, p.start), false), (i, dist(end, p.end), true)])
                .min_by(|a, b| a.1.total_cmp(&b.1));
            match best {
                Some((i, d, flip)) if d <= JOIN_TOLERANCE_MM => {
                    let p = left.remove(i);
                    let p = if flip { p.reversed() } else { p };
                    end = p.end;
                    chain.push(p);
                }
                _ => {
                    return Err(ReadError::Invalid(format!(
                        "the outline on layer {OUTLINE_LAYER} is not closed: its pieces do not \
                         join into a loop within {JOIN_TOLERANCE_MM} mm"
                    )))
                }
            }
        }
        loops.push(chain);
    }
    let mut contours: Vec<(Contour, [f64; 4])> = loops
        .into_iter()
        .map(|chain| {
            let (contour, gap) = snap(&chain);
            if gap > 1e-6 {
                notes.push(note(
                    Severity::Warning,
                    format!(
                        "EasyEDA: the outline pieces miss each other by up to {gap:.3} mm; their ends were joined"
                    ),
                ));
            }
            let b = bounds(&contour);
            (contour, b)
        })
        .collect();
    let area = |b: &[f64; 4]| (b[2] - b[0]) * (b[3] - b[1]);
    contours.sort_by(|a, b| area(&b.1).total_cmp(&area(&a.1)));
    let mut it = contours.into_iter();
    let Some((mut outer, outer_box)) = it.next() else {
        return Err(ReadError::Invalid("no outline".into()));
    };
    if signed_area(&outer) < 0.0 {
        outer = reverse(outer);
    }
    let mut cutouts = Vec::new();
    let mut outside = 0usize;
    for (c, b) in it {
        if b[0] >= outer_box[0]
            && b[1] >= outer_box[1]
            && b[2] <= outer_box[2]
            && b[3] <= outer_box[3]
        {
            cutouts.push(c);
        } else {
            outside += 1;
        }
    }
    if !cutouts.is_empty() {
        notes.push(note(
            Severity::Warning,
            format!(
                "EasyEDA: {} more closed outline loops inside the board were read as cutouts; no test board draws a cutout, so this is not checked against one",
                cutouts.len()
            ),
        ));
    }
    if outside > 0 {
        notes.push(note(
            Severity::Dropped,
            format!("EasyEDA: {outside} closed outline loops outside the board were not read"),
        ));
    }
    Ok(Outline { outer, cutouts })
}

/// Makes the chain a closed contour: each joint is the arc's own end where an arc meets
/// something, else the middle of the two line ends. Returns the contour and the widest gap.
fn snap(chain: &[Piece]) -> (Contour, f64) {
    let n = chain.len();
    let mut gap = 0.0f64;
    let joint = |i: usize| -> Point {
        let a = chain.get(i).copied();
        let b = chain.get((i + 1) % n).copied();
        match (a, b) {
            (Some(a), Some(b)) => {
                if a.arc.is_some() {
                    a.end
                } else if b.arc.is_some() {
                    b.start
                } else {
                    Point {
                        x: (a.end.x + b.start.x) / 2.0,
                        y: (a.end.y + b.start.y) / 2.0,
                    }
                }
            }
            _ => Point { x: 0.0, y: 0.0 },
        }
    };
    let mut segments = Vec::with_capacity(n);
    for (i, p) in chain.iter().enumerate() {
        let prev = joint((i + n - 1) % n);
        let next = joint(i);
        gap = gap.max(dist(
            p.end,
            chain.get((i + 1) % n).map_or(p.end, |q| q.start),
        ));
        match p.arc {
            Some(a) => segments.push(Segment::Arc {
                center: a.center,
                radius: a.radius,
                start_deg: a.start_deg,
                end_deg: a.end_deg,
                clockwise: a.clockwise,
            }),
            None => segments.push(Segment::Line {
                from: prev,
                to: next,
            }),
        }
    }
    (Contour { segments }, gap)
}

fn start_of(s: &Segment) -> Point {
    match *s {
        Segment::Line { from, .. } => from,
        Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } => Point {
            x: center.x + radius * start_deg.to_radians().cos(),
            y: center.y + radius * start_deg.to_radians().sin(),
        },
    }
}

/// The smallest box (min x, min y, max x, max y) holding every segment start and every arc's
/// four extreme points that lie on the arc.
fn bounds(c: &Contour) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let mut add = |p: Point| {
        b[0] = b[0].min(p.x);
        b[1] = b[1].min(p.y);
        b[2] = b[2].max(p.x);
        b[3] = b[3].max(p.y);
    };
    for s in &c.segments {
        add(start_of(s));
        if let Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        } = *s
        {
            let sweep = s.sweep_deg().unwrap_or(0.0);
            for k in 0..4 {
                let a = f64::from(k) * 90.0;
                let along = if sweep >= 0.0 {
                    (a - start_deg).rem_euclid(360.0)
                } else {
                    (start_deg - a).rem_euclid(360.0)
                };
                if along <= sweep.abs() {
                    add(Point {
                        x: center.x + radius * a.to_radians().cos(),
                        y: center.y + radius * a.to_radians().sin(),
                    });
                }
            }
        }
    }
    b
}

/// The area inside a closed contour, positive when it runs counter-clockwise.
fn signed_area(c: &Contour) -> f64 {
    let mut area = 0.0;
    for s in &c.segments {
        match *s {
            Segment::Line { from, to } => area += 0.5 * (from.x * to.y - to.x * from.y),
            Segment::Arc { radius, .. } => {
                let a = start_of(s);
                let theta = s.sweep_deg().unwrap_or(0.0).to_radians();
                let (e_x, e_y) = match *s {
                    Segment::Arc {
                        center, end_deg, ..
                    } => (
                        center.x + radius * end_deg.to_radians().cos(),
                        center.y + radius * end_deg.to_radians().sin(),
                    ),
                    _ => (a.x, a.y),
                };
                area += 0.5 * (a.x * e_y - e_x * a.y);
                area += 0.5 * radius * radius * (theta - theta.sin());
            }
        }
    }
    area
}

fn reverse(c: Contour) -> Contour {
    let segments = c
        .segments
        .into_iter()
        .rev()
        .map(|s| match s {
            Segment::Line { from, to } => Segment::Line { from: to, to: from },
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                clockwise,
            } => Segment::Arc {
                center,
                radius,
                start_deg: end_deg,
                end_deg: start_deg,
                clockwise: !clockwise,
            },
        })
        .collect();
    Contour { segments }
}
