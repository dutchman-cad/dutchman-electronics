//! A polygon with `pour="cutout"` is no copper: it takes copper out of every pour on its layer,
//! whatever the signal or the rank of either. See docs/eagle/format-notes.md.
use super::*;
use board_model::Keepout;

/// The line width of every cutout that we measured.
const MEASURED_WIDTH: f64 = 0.2032;
/// A cutout with a wider line is left out: we take such a number for damage.
const WIDEST: f64 = 25.4;
/// The most cutouts that we apply.
const CUTOUTS: usize = 10_000;

type Saved = Vec<(String, Attrs, Vec<Attrs>)>;

/// The areas of one copper layer that are apart from each other, each with its bounds.
type Pieces = Vec<(Rect<f64>, Polygon<f64>)>;

/// What the cutouts of each copper layer cover together, by the layer's place in the stack.
#[derive(Default)]
pub(super) struct Cutouts(BTreeMap<usize, Pieces>);

/// Takes the cutouts out of `saved`, so that only pours stay in it. Their areas are also given to
/// the board as keepouts of poured copper, so that a program that fills the pours again keeps them
/// free.
pub(super) fn take(saved: &mut Saved, ids: &[u8], out: &mut ReadOutcome) -> Cutouts {
    let (cuts, pours): (Saved, Saved) = std::mem::take(saved)
        .into_iter()
        .partition(|(_, a, _)| a.get("pour").is_some_and(|v| v == "cutout"));
    *saved = pours;
    let mut crossings = CrossingBudget::default();
    let mut vertex_count = 0usize;
    let mut layers: BTreeMap<usize, (u8, Vec<Polygon<f64>>)> = BTreeMap::new();
    let mut other_widths = 0usize;
    for (index, (_, a, vertices)) in cuts.iter().enumerate() {
        let id = a.get("layer").and_then(|v| v.parse::<u8>().ok());
        let found = id.and_then(|id| Some((id, ids.iter().position(|v| *v == id)?)));
        let Some((id, layer)) = found else {
            omitted(out, a, "it is not on a copper layer of the board");
            continue;
        };
        let computed = catch_unwind(AssertUnwindSafe(|| {
            if index >= CUTOUTS {
                return Err(invalid("cutout count limit exceeded"));
            }
            grown_outline(a, vertices, layer, &mut crossings)
        }));
        let (area, width) = match computed {
            Ok(Ok(found)) => found,
            Ok(Err(error)) => {
                omitted(out, a, &error.to_string());
                continue;
            }
            Err(_) => {
                omitted(out, a, "polygon geometry engine panicked");
                continue;
            }
        };
        for p in &area.0 {
            for ring in std::iter::once(p.exterior()).chain(p.interiors()) {
                vertex_count = vertex_count.saturating_add(ring.0.len());
            }
        }
        if vertex_count > VERTICES {
            omitted(out, a, "cutout vertex limit exceeded");
            continue;
        }
        if (width - MEASURED_WIDTH).abs() > SAME_POINT {
            other_widths = other_widths.saturating_add(1);
        }
        layers
            .entry(layer)
            .or_insert_with(|| (id, Vec::new()))
            .1
            .extend(area.0);
    }
    if other_widths > 0 {
        note(
            &mut out.notes,
            Severity::Info,
            format!("{other_widths} polygon cutout(s) have a line width other than {MEASURED_WIDTH} mm: we assume that copper stops half of that width outside the outline, as it does at {MEASURED_WIDTH} mm"),
        );
    }
    let mut cutouts = Cutouts::default();
    for (layer, (id, pieces)) in layers {
        let joined = catch_unwind(AssertUnwindSafe(|| {
            let pieces = MultiPolygon(pieces);
            // Outlines that cross each other very often would hold up the union.
            check_crossings(
                &pieces,
                0.0,
                &mut CrossingBudget::default(),
                "the cutouts together",
            )?;
            batch(pieces.0)
        }));
        let area = match joined {
            Ok(Ok(area)) => area,
            failure => {
                let reason = match failure {
                    Ok(Err(error)) => error.to_string(),
                    _ => "polygon geometry engine panicked".to_string(),
                };
                note(
                    &mut out.notes,
                    Severity::Dropped,
                    format!("Polygon cutouts on layer {id} omitted: {reason}: a pour may cover the areas that they should leave free"),
                );
                continue;
            }
        };
        for p in &area.0 {
            out.board.keepouts.push(Keepout {
                contour: contour(p.exterior()),
                holes: p.interiors().iter().map(contour).collect(),
                layers: vec![layer],
                tracks: Some(false),
                vias: Some(false),
                pads: Some(false),
                pours: Some(true),
                parts: Some(false),
                owner: None,
                name: None,
            });
        }
        let pieces = area
            .0
            .into_iter()
            .filter_map(|p| Some((p.bounding_rect()?, p)))
            .collect();
        cutouts.0.insert(layer, pieces);
    }
    cutouts
}

fn omitted(out: &mut ReadOutcome, a: &Attrs, reason: &str) {
    let id = a.get("layer").map_or("?", |v| short(v));
    note(
        &mut out.notes,
        Severity::Dropped,
        format!("Polygon cutout on layer {id} omitted: {reason}: a pour may cover the area that it should leave free"),
    );
}

/// Where copper stops: the cutout's outline, moved outward by half of the cutout's own line width.
/// Also gives that width.
fn grown_outline(
    a: &Attrs,
    vertices: &[Attrs],
    layer: usize,
    crossings: &mut CrossingBudget,
) -> Result<(Area, f64), ReadError> {
    let width = a
        .get("width")
        .ok_or_else(|| invalid("missing polygon width"))
        .and_then(|v| num(v))?;
    if !(0.0..=WIDEST).contains(&width) {
        return Err(invalid("its line width is out of range"));
    }
    let origin = Point { x: 0.0, y: 0.0 };
    let shapes = copper::shape("polygon", a, vertices, layer, origin, 0.0, false, "")?;
    let Some(Graphic::Area { contour: c, .. }) = shapes.first() else {
        return Err(invalid("polygon has no area"));
    };
    let mut shape = area(c, &[])?;
    if check_crossings(&shape, width / 2.0, crossings, "its outline")?.is_some() {
        shape = every_lobe(&shape)?;
    }
    if width > 0.0 {
        shape = checked(shape.buffer(width / 2.0))?;
    }
    check(&shape)?;
    Ok((shape, width))
}

impl Cutouts {
    /// The fill of a pour on `layer` without what the cutouts of that layer cover, and the number
    /// of cutout vertices that the engine had to go through for it.
    pub(super) fn cut(&self, layer: usize, fill: Area) -> Result<(Area, usize), ReadError> {
        let (Some(pieces), Some(bounds)) = (self.0.get(&layer), fill.bounding_rect()) else {
            return Ok((fill, 0));
        };
        let near: Vec<Polygon<f64>> = pieces
            .iter()
            .filter(|(r, _)| r.intersects(&bounds))
            .map(|(_, p)| p.clone())
            .collect();
        if near.is_empty() {
            return Ok((fill, 0));
        }
        let vertices = near.iter().fold(0usize, |n, p| {
            std::iter::once(p.exterior())
                .chain(p.interiors())
                .fold(n, |n, r| n.saturating_add(r.0.len()))
        });
        let fill = checked(fill.difference(&MultiPolygon(near)))?;
        Ok((fill, vertices))
    }
}
