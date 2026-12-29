//! Pads whose copper differs from layer to layer. A `pcb_plated_hole` has one shape for all its
//! layers and a `pcb_smtpad` lies on one layer (`pcb_plated_hole.ts` and `pcb_smtpad.ts` in
//! `third_party/circuit-json/src/pcb`), so a file gives such a pad as a hole with surface pads over
//! it, which share its port and its part, or its number and its part when it has no port. A pad of
//! no part has neither: there the ID of each surface pad is the hole's ID, then its layer, as we
//! write them. Both ordinary reads and design reads make one pad of them again, only when the
//! copper stays the same: each surface pad holds all the copper of the hole.
use super::*;
use std::collections::BTreeSet;

/// Millimeters and degrees: values this close are the same.
const SAME: f64 = 1e-6;
/// Millimeters: how far a point may lie outside a shape and still count as on its edge. Our writer
/// allows 0.001 mm, and the chords below take a little more.
const REACH: f64 = 0.0015;
/// Millimeters: how far a chord may lie from its arc in that test.
const SAGITTA: f64 = 0.0003;
/// The most chords for one arc.
const MOST_CHORDS: f64 = 720.0;
/// The most comparisons of a point with an edge for one file.
const MOST_WORK: usize = 400_000_000;
/// The most pads that one note names.
const MOST_NAMED: usize = 10;
/// The most characters of a name in a note.
const MOST_NAME: usize = 40;

/// A pad element and its place in the copper.
pub(super) struct Drawn<'e> {
    pub(super) element: &'e Value,
    pub(super) index: usize,
    /// A `pcb_smtpad`, not a `pcb_plated_hole`.
    pub(super) surface: bool,
}

/// The shape of a pad that has a center, a size, and a turn.
#[derive(Clone, Copy)]
struct Form {
    at: Point,
    shape: PadShape,
    size: (f64, f64),
    turn: f64,
}

/// What a hole and the surface pads over it share: their port and their part.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Shared<'e> {
    Port(&'e str, Option<&'e str>),
    /// A pad without a net may have no port. Then its number and its part say which pad it is.
    Number(&'e str, &'e str),
    /// A pad of no part has neither: the hole's ID, which the surface pad's ID begins with.
    Id(&'e str),
}

/// The holes by what they share with their surface pads, with the corners of their copper.
type Holes<'e> = BTreeMap<Shared<'e>, Vec<(usize, Vec<Point>)>>;

/// The copper of a pad on one layer.
#[derive(Clone)]
struct Face {
    /// `None` for a polygon.
    form: Option<Form>,
    contour: Contour,
}

/// The surface pads that belong to one hole.
#[derive(Default)]
struct Over {
    /// On the top and the bottom: the copper and how far the mask opens past it.
    outer: [Option<(Face, f64)>; 2],
    inner: BTreeMap<usize, Contour>,
}

fn face(item: &CopperItem) -> Option<Face> {
    match item {
        CopperItem::Pad {
            at,
            shape,
            size_x,
            size_y,
            rotation_deg,
            ..
        } => {
            let (w, h, turn) = (*size_x, *size_y, *rotation_deg);
            let contour = match shape {
                PadShape::Round => circle(*at, w / 2.0),
                PadShape::Rectangle => rect(*at, w, h, turn, 0.0),
                PadShape::Oval => pill(*at, w, h, turn),
                PadShape::RoundedRectangle { radius_ratio } => {
                    rect(*at, w, h, turn, radius_ratio * w.min(h))
                }
            };
            Some(Face {
                form: Some(Form {
                    at: *at,
                    shape: *shape,
                    size: (w, h),
                    turn,
                }),
                contour,
            })
        }
        CopperItem::PolygonPad { shapes, .. } => match shapes.as_slice() {
            [only] => Some(Face {
                form: None,
                contour: only.clone(),
            }),
            _ => None,
        },
        _ => None,
    }
}

/// The corners of a contour, its arcs as chords.
fn ring(contour: &Contour) -> Vec<Point> {
    let mut out = Vec::new();
    for segment in &contour.segments {
        match *segment {
            Segment::Line { from, .. } => out.push(from),
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let sweep = end_deg - start_deg;
                let step = 2.0 * (1.0 - SAGITTA / radius.max(SAGITTA)).acos();
                let count = (sweep.to_radians().abs() / step)
                    .ceil()
                    .clamp(1.0, MOST_CHORDS);
                let chords = (0..count as u32).map(|i| {
                    let turn = (start_deg + sweep * f64::from(i) / count).to_radians();
                    Point {
                        x: center.x + radius * turn.cos(),
                        y: center.y + radius * turn.sin(),
                    }
                });
                out.extend(chords);
            }
        }
    }
    out
}

/// Each corner of a ring with the next one.
fn edges(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).map(|(a, b)| (*a, *b))
}

/// Whether a point lies in this ring or on its edge.
fn holds_point(ring: &[Point], p: Point) -> bool {
    let mut inside = false;
    for (a, b) in edges(ring) {
        let (dx, dy) = (b.x - a.x, b.y - a.y);
        let length = dx * dx + dy * dy;
        let along = if length > 0.0 {
            (((p.x - a.x) * dx + (p.y - a.y) * dy) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        if (p.x - a.x - along * dx).hypot(p.y - a.y - along * dy) <= REACH {
            return true;
        }
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) * dx / dy {
            inside = !inside;
        }
    }
    inside
}

/// Whether all the copper in `own` lies in `ring`. `None` past the work limit.
fn holds(ring: &[Point], own: &[Point], work: &mut usize) -> Option<bool> {
    let size = own.len().saturating_mul(2).saturating_mul(ring.len());
    *work = work.saturating_add(size);
    if *work > MOST_WORK {
        return None;
    }
    let held = edges(own).all(|(a, b)| {
        let middle = Point {
            x: (a.x + b.x) / 2.0,
            y: (a.y + b.y) / 2.0,
        };
        holds_point(ring, a) && holds_point(ring, middle)
    });
    Some(held && !own.is_empty())
}

/// How far the mask opens past the pad on each face; `None` where it covers the pad, or where the
/// pad does not say.
fn openings(item: &CopperItem) -> [Option<f64>; 2] {
    match item {
        CopperItem::Pad {
            tented,
            mask_expansion,
            ..
        }
        | CopperItem::PolygonPad {
            tented,
            mask_expansion,
            ..
        } => {
            let [(top, by_top), (bottom, by_bottom)] = [
                (tented[0], mask_expansion[0]),
                (tented[1], mask_expansion[1]),
            ];
            [
                by_top.filter(|_| top == Some(false)),
                by_bottom.filter(|_| bottom == Some(false)),
            ]
        }
        _ => [None; 2],
    }
}

/// The number, the net, and the part of a pad.
type Label<'a> = (Option<&'a str>, Option<&'a str>, Option<&'a str>);

fn label(item: &CopperItem) -> Option<Label<'_>> {
    match item {
        CopperItem::Pad {
            number, net, owner, ..
        }
        | CopperItem::PolygonPad {
            number, net, owner, ..
        } => Some((number.as_deref(), net.as_deref(), owner.as_deref())),
        _ => None,
    }
}

/// How a note names this pad.
fn name(item: &CopperItem) -> String {
    let short = |name: &str| name.chars().take(MOST_NAME).collect::<String>();
    let (number, _, owner) = label(item).unwrap_or_default();
    match (owner, number.filter(|n| !n.is_empty())) {
        (Some(owner), Some(number)) => format!("{} pad {}", short(owner), short(number)),
        (Some(owner), None) => format!("a pad of {}", short(owner)),
        (None, Some(number)) => format!("pad {}", short(number)),
        (None, None) => "a pad without a number".into(),
    }
}

/// The same shape after its pad is turned to `turn`: its shape, width, and height.
fn turned_to(form: &Form, turn: f64) -> Option<(PadShape, f64, f64)> {
    let (w, h) = form.size;
    if is_round(form) {
        return Some((form.shape, w, h));
    }
    let past = (form.turn - turn).rem_euclid(180.0);
    if past <= SAME || past >= 180.0 - SAME {
        Some((form.shape, w, h))
    } else if (past - 90.0).abs() <= SAME {
        Some((form.shape, h, w))
    } else {
        None
    }
}

/// Whether a shape is a circle, which looks the same at any turn.
fn is_round(form: &Form) -> bool {
    let (w, h) = form.size;
    let ends = match form.shape {
        PadShape::Round | PadShape::Oval => true,
        PadShape::Rectangle => false,
        PadShape::RoundedRectangle { radius_ratio } => radius_ratio >= 0.5 - SAME,
    };
    ends && (w - h).abs() <= SAME
}

/// One turn with the front and the back shape in it, when both are centered on the hole.
type Shapes = (f64, (PadShape, f64, f64), (PadShape, f64, f64));
fn one_turn(at: Point, front: &Face, back: &Face) -> Option<Shapes> {
    let (front, back) = (front.form?, back.form?);
    let centered = |f: &Form| (f.at.x - at.x).abs() <= SAME && (f.at.y - at.y).abs() <= SAME;
    if !centered(&front) || !centered(&back) {
        return None;
    }
    let turn = if is_round(&front) {
        back.turn
    } else {
        front.turn
    };
    Some((turn, turned_to(&front, turn)?, turned_to(&back, turn)?))
}

/// The hole's pad with the copper of its surface pads. `inner_layers` are the inner copper layers.
fn combined(
    base: &CopperItem,
    over: Over,
    inner_layers: std::ops::Range<usize>,
) -> Option<CopperItem> {
    let own = face(base)?;
    let ((number, net, owner), mut mask_expansion) = (label(base)?, openings(base));
    let (at, layer, hole, tented) = match base {
        CopperItem::Pad {
            at,
            layer,
            hole,
            rotation_deg,
            tented,
            ..
        } => (*at, *layer, hole.map(|h| h.turned(*rotation_deg)), *tented),
        CopperItem::PolygonPad {
            at,
            layer,
            hole,
            tented,
            ..
        } => (*at, *layer, *hole, *tented),
        _ => return None,
    };
    for (own, over) in mask_expansion.iter_mut().zip(&over.outer) {
        if let Some((_, by)) = over {
            *own = Some(*by);
        }
    }
    let [top, bottom] = over.outer.map(|o| o.map(|(face, _)| face));
    // An inner layer that says nothing would take the shape of the front.
    let mut inner = over.inner;
    if top.is_some() {
        for layer in inner_layers {
            inner.entry(layer).or_insert_with(|| own.contour.clone());
        }
    }
    let inner = inner.into_iter().map(|(l, c)| (l, vec![c])).collect();
    let front = top.unwrap_or_else(|| own.clone());
    let back = bottom.unwrap_or(own);
    let number = number.map(str::to_owned);
    let net = net.map(str::to_owned);
    let owner = owner.map(str::to_owned);
    if let Some((turn, (shape, size_x, size_y), back)) = one_turn(at, &front, &back) {
        return Some(CopperItem::Pad {
            number,
            net,
            inner,
            layer,
            at,
            shape,
            size_x,
            size_y,
            bottom: (back != (shape, size_x, size_y)).then_some(back),
            rotation_deg: turn,
            hole: hole.map(|h| h.turned(-turn)),
            plated: true,
            owner,
            tented,
            mask_expansion,
        });
    }
    Some(CopperItem::PolygonPad {
        number,
        net,
        inner,
        layer,
        at,
        bottom: (back.contour != front.contour).then(|| vec![back.contour]),
        shapes: vec![front.contour],
        hole,
        plated: true,
        owner,
        tented,
        mask_expansion,
    })
}

/// What stands before the layer in the ID of a surface pad: `{hole}/{layer}`, or
/// `{hole}/{layer}/{piece}` for a further piece of copper on that layer.
fn stem(e: &Value) -> Option<&str> {
    let layer = text(e, "layer").filter(|layer| !layer.is_empty())?;
    let id = text(e, "pcb_smtpad_id")?;
    let before =
        |id: &'_ str| -> Option<usize> { Some(id.strip_suffix(layer)?.strip_suffix('/')?.len()) };
    let end = before(id).or_else(|| {
        let (rest, piece) = id.rsplit_once('/')?;
        let number = !piece.is_empty() && piece.bytes().all(|b| b.is_ascii_digit());
        number.then(|| before(rest)).flatten()
    })?;
    id.get(..end).filter(|stem| !stem.is_empty())
}

/// Makes one pad of each plated hole and the surface pads over it. `count` is the number of copper
/// layers, which are the first ones of the board from the top down.
pub(super) fn merge<'e>(
    reader: &mut Reader,
    elements: &[Value],
    (drawn, count): (&[Drawn<'e>], usize),
    copper: &mut Vec<CopperItem>,
    smt_pads: &mut Vec<(Option<&'e str>, usize)>,
) {
    if count < 2 || !drawn.iter().any(|d| d.surface) {
        return;
    }
    let last = count.saturating_sub(1);
    // The holes by what their surface pads share with them.
    let mut holes: Holes = BTreeMap::new();
    let key = |e: &'e Value| {
        let part = text(e, "pcb_component_id").filter(|id| !id.is_empty());
        if let Some(port) = text(e, "pcb_port_id").filter(|id| !id.is_empty()) {
            return Some(Shared::Port(port, part));
        }
        let hint = e.get("port_hints")?.as_array()?.first()?.as_str();
        let number = hint.filter(|number| !number.is_empty())?;
        Some(Shared::Number(number, part?))
    };
    let of_hole = |e: &'e Value| key(e).or_else(|| text(e, "pcb_plated_hole_id").map(Shared::Id));
    let of_surface = |e: &'e Value| key(e).or_else(|| stem(e).map(Shared::Id));
    for d in drawn.iter().filter(|d| !d.surface) {
        let own = copper.get(d.index).and_then(face);
        if let (Some(key), Some(own)) = (of_hole(d.element), own) {
            let list = holes.entry(key).or_default();
            list.push((d.index, ring(&own.contour)));
        }
    }
    if holes.is_empty() {
        return;
    }
    // One pad has no paste of its own on each face, so a surface pad with paste stays.
    let pasted: BTreeSet<&str> = elements
        .iter()
        .filter(|e| text(e, "type") == Some("pcb_solder_paste"))
        .filter_map(|e| text(e, "pcb_smtpad_id"))
        .collect();
    let mut found: BTreeMap<usize, Over> = BTreeMap::new();
    let mut gone: BTreeSet<usize> = BTreeSet::new();
    let mut apart: BTreeMap<usize, String> = BTreeMap::new();
    let mut work = 0usize;
    for d in drawn.iter().filter(|d| d.surface) {
        let Some(list) = of_surface(d.element).and_then(|key| holes.get(&key)) else {
            continue;
        };
        let Some(item) = copper.get(d.index) else {
            continue;
        };
        let layer = match item {
            CopperItem::Pad { layer, .. } | CopperItem::PolygonPad { layer, .. } => *layer,
            _ => continue,
        };
        let Some(own) = face(item).filter(|_| layer <= last) else {
            continue;
        };
        let edge = ring(&own.contour);
        let mut under = None;
        for (index, hole) in list {
            match holds(&edge, hole, &mut work) {
                Some(true) => {
                    under = Some(*index);
                    break;
                }
                Some(false) => {}
                None => {
                    reader.skip("comparison(s) of a surface pad with the hole of its port omitted, because the file has too many: the two stay separate pads");
                    break;
                }
            }
        }
        let Some((index, hole)) = under.and_then(|i| Some((i, copper.get(i)?))) else {
            continue;
        };
        if label(hole) != label(item) {
            continue;
        }
        // The face of the board, and how far the mask opens there past the surface pad and past
        // the hole's pad.
        let side = [0, last].iter().position(|l| *l == layer);
        let opening = side.map(|side| {
            let by = |item| openings(item).get(side).copied().flatten();
            (by(item), by(hole))
        });
        let opened = match opening {
            None => Some(0.0),
            Some((Some(by), Some(own))) if by >= own - SAME => Some(by),
            Some(_) => None,
        };
        let has_paste = text(d.element, "pcb_smtpad_id").is_some_and(|id| pasted.contains(id));
        let Some(by) = opened.filter(|_| !has_paste) else {
            apart.entry(index).or_insert_with(|| name(hole));
            continue;
        };
        let over = found.entry(index).or_default();
        let taken = match side.and_then(|side| over.outer.get_mut(side)) {
            Some(slot) if slot.is_none() => {
                *slot = Some((own, by));
                true
            }
            Some(_) => false,
            None if over.inner.contains_key(&layer) => false,
            None => over.inner.insert(layer, own.contour).is_none(),
        };
        if taken {
            gone.insert(d.index);
        }
    }
    if !apart.is_empty() {
        let more = apart.len().saturating_sub(MOST_NAMED);
        let mut names: Vec<String> = apart.into_values().take(MOST_NAMED).collect();
        if more > 0 {
            names.push(format!("{more} more"));
        }
        reader.notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "Surface copper over the hole of {} stays a separate pad: one pad cannot hold \
                 its solder mask or paste",
                names.join(", ")
            ),
        });
    }
    let merged = found.len();
    for (index, over) in found {
        if let Some(slot) = copper.get_mut(index) {
            if let Some(pad) = combined(slot, over, 1..last) {
                *slot = pad;
            }
        }
    }
    if merged == 0 {
        return;
    }
    reader.notes.push(Note {
        severity: Severity::Info,
        message: format!(
            "{merged} plated hole(s) with more copper on some layers: each is read as one pad \
             with the surface pads over it"
        ),
    });
    // The surface pads leave the copper, so the places after them move up.
    let mut places: Vec<Option<usize>> = Vec::with_capacity(copper.len());
    let mut next = 0usize;
    for index in 0..copper.len() {
        if gone.contains(&index) {
            places.push(None);
        } else {
            places.push(Some(next));
            next = next.saturating_add(1);
        }
    }
    let mut kept = places.iter();
    copper.retain(|_| kept.next().is_some_and(Option::is_some));
    let place = |index: usize| places.get(index).copied().flatten();
    *smt_pads = std::mem::take(smt_pads)
        .into_iter()
        .filter_map(|(id, index)| Some((id, place(index)?)))
        .collect();
}
