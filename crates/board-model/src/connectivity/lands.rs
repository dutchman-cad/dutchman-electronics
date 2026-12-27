//! The copper of an item on the requested physical layers, with shared shapes within a request.
use std::rc::Rc;

use super::round::{Body, Fit};
use super::{Budget, MAX_ITEMS, MAX_VERTICES};
use crate::{Board, Contour, CopperItem, Hole, LayerKind, PadShape, Point, Segment, Side};

/// One shape of an item after drilling.
pub(super) struct Made {
    pub(super) solid: Rc<Body>,
    pub(super) hole: Option<Rc<Body>>,
    /// The plated barrel that this shape is on.
    pub(super) barrel: Option<Rc<Body>>,
    /// An unplated drill took the whole shape.
    pub(super) gone: bool,
    /// The drill lies in this shape, or this shape in the drill.
    pub(super) held: bool,
    /// The plated drill cuts through the edge of this shape.
    pub(super) crossed: bool,
}

/// A shape of an item on a layer. `implied` is a land on a plane that the file does not state.
pub(super) struct Placed {
    pub(super) layer: usize,
    pub(super) made: Rc<Made>,
    pub(super) implied: bool,
}

/// A drill and whether it is plated.
type Drill<'a> = Option<(&'a Rc<Body>, bool)>;

fn make(solid: Rc<Body>, drill: Drill, budget: &mut Budget) -> Result<Rc<Made>, &'static str> {
    let mut made = Made {
        solid,
        hole: None,
        barrel: None,
        gone: false,
        held: false,
        crossed: false,
    };
    if let Some((drill, plated)) = drill {
        let barrel = plated.then(|| Rc::clone(drill));
        match Fit::of(&made.solid, drill, budget)? {
            Fit::Ring => {
                made.held = true;
                made.hole = Some(Rc::clone(drill));
                made.barrel = barrel;
            }
            Fit::Gone => {
                made.held = true;
                made.gone = !plated;
                made.solid = Rc::clone(drill);
                made.barrel = barrel;
            }
            Fit::Apart { touches, crosses } => {
                if crosses && !plated {
                    return Err("a drill partly crosses its land boundary");
                }
                // The hole is elsewhere, or another shape has it: nothing is cut from this one.
                // A detached custom-pad shape does not touch its pad's barrel.
                made.crossed = crosses;
                made.barrel = barrel.filter(|_| touches);
            }
        }
    }
    Ok(Rc::new(made))
}

/// The shapes of a pad on one layer, as the board states them.
enum Stated<'a> {
    Plain(PadShape, [f64; 2]),
    Contours(&'a [Contour]),
}

struct Pad {
    at: Point,
    turn: f64,
    hole: Option<Hole>,
    plated: bool,
    /// The hole's body, once a layer needed it.
    drill: Option<Rc<Body>>,
}
impl Pad {
    fn drill(&mut self, budget: &mut Budget) -> Result<Option<Rc<Body>>, &'static str> {
        if let (None, Some(hole)) = (&self.drill, &self.hole) {
            self.drill = Some(Rc::new(Body::drill(hole, self.at, self.turn, budget)?));
        }
        Ok(self.drill.clone())
    }
    fn lands(
        &mut self,
        stated: &Stated,
        budget: &mut Budget,
    ) -> Result<Vec<Rc<Made>>, &'static str> {
        let mut bodies = Vec::new();
        match stated {
            Stated::Plain(shape, size) => {
                bodies.push(Rc::new(Body::land(
                    *shape, *size, self.at, self.turn, budget,
                )?));
            }
            Stated::Contours(contours) => {
                if contours.len() > MAX_ITEMS {
                    return Err("more than 200,000 pad shapes");
                }
                for contour in *contours {
                    bodies.push(Rc::new(Body::contour(contour, &[], budget)?));
                }
            }
        }
        if bodies.is_empty() && !self.plated {
            return Ok(Vec::new());
        }
        let drill = self.drill(budget)?;
        if bodies.is_empty() {
            // Only the barrel is on this layer.
            bodies.extend(drill.clone());
        }
        let drill = drill.as_ref().map(|d| (d, self.plated));
        bodies
            .into_iter()
            .map(|solid| make(solid, drill, budget))
            .collect()
    }
}

/// The front or back of a pad: none for a size of zero, or for a round pad that its hole covers.
fn plain<'a>(shape: PadShape, size: [f64; 2], hole: Option<&Hole>) -> Stated<'a> {
    let [x, y] = size;
    let covered = matches!(
        (shape, hole),
        (PadShape::Round, Some(Hole::Round { diameter })) if *diameter >= x && *diameter >= y
    );
    if x == 0.0 || y == 0.0 || covered {
        Stated::Contours(&[])
    } else {
        Stated::Plain(shape, size)
    }
}

fn single(layer: usize, body: Body, budget: &mut Budget) -> Result<Vec<Placed>, &'static str> {
    Ok(vec![Placed {
        layer,
        made: make(Rc::new(body), None, budget)?,
        implied: false,
    }])
}

fn is_plane(board: &Board, layer: usize) -> bool {
    board
        .layers
        .get(layer)
        .is_some_and(|l| l.kind == LayerKind::Plane)
}

fn via(
    board: &Board,
    item: &CopperItem,
    layers: &[usize],
    target: Option<usize>,
    budget: &mut Budget,
) -> Result<Vec<Placed>, &'static str> {
    let CopperItem::Via {
        at,
        diameter,
        drill,
        layers: span,
        ..
    } = item
    else {
        return Ok(Vec::new());
    };
    if !diameter.is_finite() || *diameter <= 0.0 {
        return Err("a via has an invalid diameter");
    }
    if !drill.is_finite() || *drill <= 0.0 {
        return Err("a via has an invalid hole");
    }
    if span.is_some_and(|(a, b)| !layers.contains(&a) || !layers.contains(&b)) {
        return Err("a via span refers to a nonphysical copper layer");
    }
    // A reader may list the layers in another order than the stack, so the depths count where
    // the layers have them.
    let depth = |l: usize| Some(board.layers.get(l)?.position?.depth);
    let within = |l: usize, a: usize, b: usize| match (depth(l), depth(a), depth(b)) {
        (Some(l), Some(a), Some(b)) if a != b => a.min(b) <= l && l <= a.max(b),
        _ => a.min(b) <= l && l <= a.max(b),
    };
    let land = Rc::new(Body::via(*at, diameter.max(*drill))?);
    let barrel = Rc::new(Body::via(*at, *drill)?);
    let made = make(land, Some((&barrel, true)), budget)?;
    Ok(layers
        .iter()
        .filter(|&&l| target.is_none_or(|t| t == l) && span.is_none_or(|(a, b)| within(l, a, b)))
        .map(|&layer| Placed {
            layer,
            made: Rc::clone(&made),
            implied: is_plane(board, layer),
        })
        .collect())
}

#[cfg(any(test, feature = "connectivity-reference"))]
pub(super) fn geometry(
    board: &Board,
    item: &CopperItem,
    layers: &[usize],
    budget: &mut Budget,
) -> Result<Vec<Placed>, &'static str> {
    geometry_on(board, item, layers, None, budget)
}

/// Expands only the requested physical layer, retaining the full stack for via spans.
pub(super) fn geometry_on(
    board: &Board,
    item: &CopperItem,
    layers: &[usize],
    target: Option<usize>,
    budget: &mut Budget,
) -> Result<Vec<Placed>, &'static str> {
    let (layer, front, back, inner, mut pad) = match item {
        CopperItem::Track {
            layer,
            from,
            to,
            width,
            ..
        } => {
            let line = Segment::Line {
                from: *from,
                to: *to,
            };
            return single(*layer, Body::track(&line, *width)?, budget);
        }
        CopperItem::TrackArc {
            layer,
            center,
            radius,
            start_deg,
            end_deg,
            width,
            ..
        } => {
            let arc = Segment::Arc {
                center: *center,
                radius: *radius,
                start_deg: *start_deg,
                end_deg: *end_deg,
                clockwise: false,
            };
            return single(*layer, Body::track(&arc, *width)?, budget);
        }
        CopperItem::Region {
            layer,
            contour,
            holes,
            ..
        } => {
            if holes.len() > MAX_VERTICES || contour.segments.len() > MAX_VERTICES {
                return Err("more than 1,000,000 region segments or holes");
            }
            return Body::areas(contour, holes, budget)?
                .into_iter()
                .map(|body| {
                    make(Rc::new(body), None, budget).map(|made| Placed {
                        layer: *layer,
                        made,
                        implied: false,
                    })
                })
                .collect();
        }
        CopperItem::Via { .. } => return via(board, item, layers, target, budget),
        CopperItem::Pad {
            layer,
            at,
            shape,
            size_x,
            size_y,
            bottom,
            rotation_deg,
            inner,
            hole,
            plated,
            ..
        } => {
            let valid = |v: &f64| v.is_finite() && *v >= 0.0;
            if !valid(size_x) || !valid(size_y) || !rotation_deg.is_finite() {
                return Err("a pad has invalid dimensions or rotation");
            }
            if bottom.is_some_and(|(_, x, y)| !valid(&x) || !valid(&y)) {
                return Err("a pad has invalid bottom dimensions");
            }
            (
                *layer,
                plain(*shape, [*size_x, *size_y], hole.as_ref()),
                bottom.map(|(shape, x, y)| plain(shape, [x, y], None)),
                inner,
                Pad {
                    at: *at,
                    turn: *rotation_deg,
                    hole: *hole,
                    plated: *plated && hole.is_some(),
                    drill: None,
                },
            )
        }
        CopperItem::PolygonPad {
            layer,
            at,
            shapes,
            bottom,
            inner,
            hole,
            plated,
            ..
        } => (
            *layer,
            Stated::Contours(shapes),
            bottom.as_deref().map(Stated::Contours),
            inner,
            Pad {
                at: *at,
                turn: 0.0,
                hole: *hole,
                plated: *plated && hole.is_some(),
                drill: None,
            },
        ),
    };
    if layer >= board.layers.len() {
        return Err("a pad refers to a missing layer");
    }
    let targets = if board.is_all_copper(layer) {
        layers
    } else {
        std::slice::from_ref(&layer)
    };
    // The front and the back, once a layer needed them.
    let mut shared: [Option<Vec<Rc<Made>>>; 2] = [None, None];
    let mut result = Vec::new();
    for &target in targets.iter().filter(|&&l| target.is_none_or(|t| t == l)) {
        let stated = inner.iter().find(|(l, _)| *l == target);
        let lands = if let Some((_, shapes)) = stated {
            pad.lands(&Stated::Contours(shapes), budget)?
        } else {
            let side = board.layers.get(target).and_then(|l| l.side);
            let [on_front, on_back] = &mut shared;
            let (made, source) = match &back {
                Some(back) if side == Some(Side::Bottom) => (on_back, back),
                _ => (on_front, &front),
            };
            match made {
                Some(lands) => lands.clone(),
                None => made.insert(pad.lands(source, budget)?).clone(),
            }
        };
        if result.len().saturating_add(lands.len()) > MAX_ITEMS {
            return Err("more than 200,000 expanded copper pieces");
        }
        let implied = stated.is_none() && is_plane(board, target);
        result.extend(lands.into_iter().map(|made| Placed {
            layer: target,
            made,
            implied,
        }));
    }
    Ok(result)
}
