//! Geometry observed in the original F3–F8 and F11 exports.
use super::*;

fn size(a: &Attrs, key: &str) -> Result<f64, ReadError> {
    let v = length(a, key)?;
    if v <= 0.0 || v > 10_000.0 {
        return Err(bad("size outside limits"));
    }
    Ok(v)
}
/// How far, in mm, two numbers of the file that state one length may differ, each rounded to the
/// six decimals of an inch that our exports have.
const ROUNDED: f64 = 0.0001;
/// A width: zero or a size. KiCad writes zero-width lines around filled shapes.
pub(super) fn width_of(a: &Attrs) -> Result<f64, ReadError> {
    let v = length(a, "lineWidth")?;
    if !(0.0..=10_000.0).contains(&v) {
        return Err(bad("line width outside limits"));
    }
    Ok(v)
}
/// One polygon of a dictionary entry. A filled shape is written as its area and, beside it,
/// its outline marked `HOLLOW` (`k10-fab-cases`).
struct Part {
    contour: Contour,
    width: f64,
    hollow: bool,
}
/// The contours that are copper or an opening: the filled ones, or all of them when none is.
fn areas(parts: &[Part]) -> impl Iterator<Item = &Contour> {
    let filled = parts.iter().any(|p| !p.hollow);
    parts
        .iter()
        .filter(move |p| !filled || !p.hollow)
        .map(|p| &p.contour)
}
const DRAWN_NET: &str = "nets of drawn outlines and polylines on copper";
const UNREAD_SLOT: &str =
    "slot cavities that cannot be read (a slot is missing, which can open a net)";
const UNREAD_PROTECTION: &str = "via protection records that cannot be read";
/// Whether a shape has a stroke beside its filled area, which [`areas`] leaves out.
fn stroke_left(parts: &[Part]) -> bool {
    parts.iter().any(|p| !p.hollow) && parts.iter().any(|p| p.hollow && p.width > 0.0)
}
const STROKE_LEFT: &str =
    "strokes around filled pad shapes (each such pad, opening, or paste area \
     is smaller by half the line width)";
/// A routed slot (`SlotCavity` on a `ROUT` layer, `k10-fab-cases`): `length` end to end along x
/// and `width` across, turned `turn` degrees counter-clockwise.
#[derive(Clone, Copy, Default, PartialEq)]
struct Slot {
    at: Point,
    /// A `Location` was read: without one the slot has no place.
    located: bool,
    turn: f64,
    length: f64,
    width: f64,
    plated: bool,
    /// Its place, turn, size, or plating cannot be read, so it is left out.
    broken: bool,
}
impl Slot {
    fn key(&self) -> (u64, u64) {
        (self.at.x.to_bits(), self.at.y.to_bits())
    }
    /// The slot as the hole of a pad that is turned by `pad_turn`.
    fn hole(&self, pad_turn: f64) -> Hole {
        Hole::slot(self.width, self.length, self.turn - pad_turn).0
    }
}
/// What a line without a width is, in the words of the note that counts it.
fn no_width(board: &board_model::Board, layer: Option<usize>) -> String {
    let name = layer
        .and_then(|i| board.layers.get(i))
        .map_or("", |l| l.name.as_str());
    format!("line(s) of zero width on the layer {name:?} (they draw nothing)")
}
/// A line that states a width of zero draws nothing. On copper that is lost copper.
/// Elsewhere it is counted by its layer in `thin`, and the note is written once at the end.
fn lose_zero_width(
    losses: &mut BTreeMap<String, usize>,
    thin: &mut BTreeMap<Option<usize>, usize>,
    out: &ReadOutcome,
    layer: Option<usize>,
) {
    if is_copper(out, layer) {
        lose(losses, true, "drawn lines without a width we can draw");
    } else {
        let n = thin.entry(layer).or_default();
        *n = n.saturating_add(1);
    }
}
/// The size of a dictionary shape; `None` when a size or a corner radius cannot be used.
fn shape_of(name: &str, a: &Attrs) -> Option<(PadShape, f64, f64)> {
    if name == "Circle" {
        let d = size(a, "diameter").ok()?;
        return Some((PadShape::Round, d, d));
    }
    let x = size(a, "width").ok()?;
    let y = size(a, "height").ok()?;
    let shape = match name {
        "Oval" => PadShape::Oval,
        "RectRound" => {
            let radius = length(a, "radius").ok()?;
            // An end that is a half circle has a radius of half the shorter side, and the file
            // rounds both numbers: 0.035433 and 0.017717 inch for sides of 0.9 mm.
            let half = x.min(y) / 2.0;
            if radius < 0.0 || radius > half + ROUNDED {
                return None;
            }
            let radius = if radius > half - ROUNDED {
                half
            } else {
                radius
            };
            PadShape::RoundedRectangle {
                radius_ratio: radius / x.min(y),
            }
        }
        _ => PadShape::Rectangle,
    };
    Some((shape, x, y))
}
/// The outline of a `RectCham`: a rectangle about the origin that loses `chamfer` along both sides
/// of each corner it names with `true`. `upperLeft` is the corner at -x and +y, before the turn of
/// the pad and seen from the front, also for a pad on the back (`k10-cut-corners`, against KiCad's
/// own Gerber files of the board). With the outline, how many corners are cut. `None` when a value
/// cannot be used, or when no corner is named, which none of our exports explains.
fn cut_rectangle(a: &Attrs) -> Option<(Contour, usize)> {
    let (w, h) = (size(a, "width").ok()?, size(a, "height").ok()?);
    let cut = size(a, "chamfer").ok()?;
    let half = w.min(h) / 2.0;
    // At half the shorter side the cuts of two corners meet.
    if cut > half * (1.0 + 1e-6) {
        return None;
    }
    let cut = cut.min(half);
    let mut named = 0usize;
    let mut corner = |key: &str| match a.get(key).map(String::as_str) {
        Some("true") => {
            named = named.saturating_add(1);
            Some(cut)
        }
        Some("false") | None => Some(0.0),
        Some(_) => None,
    };
    let lower_right = corner("lowerRight")?;
    let upper_right = corner("upperRight")?;
    let upper_left = corner("upperLeft")?;
    let lower_left = corner("lowerLeft")?;
    if named == 0 {
        return None;
    }
    let (x, y) = (w / 2.0, h / 2.0);
    let mut points: Vec<Point> = Vec::new();
    for (px, py) in [
        (x - lower_right, -y),
        (x, lower_right - y),
        (x, y - upper_right),
        (x - upper_right, y),
        (upper_left - x, y),
        (-x, y - upper_left),
        (-x, lower_left - y),
        (lower_left - x, -y),
        (x - lower_right, -y),
    ] {
        let p = Point { x: px, y: py };
        // A corner that is not cut, and two cuts that meet, give a point twice.
        if points.last().is_none_or(|q| *q != p) {
            points.push(p);
        }
    }
    Some((polygon(&points).ok()?, named))
}
/// Counts one object that is left out, and says so when it is copper.
fn lose(losses: &mut BTreeMap<String, usize>, copper: bool, kind: &str) {
    let key = if copper {
        format!("{kind} (copper is missing, which can open a net)")
    } else {
        kind.to_string()
    };
    let n = losses.entry(key).or_default();
    *n = n.saturating_add(1);
}
fn is_copper(out: &ReadOutcome, layer: Option<usize>) -> bool {
    layer
        .and_then(|l| out.board.layers.get(l))
        .is_some_and(|l| l.kind == LayerKind::Copper)
}
#[derive(Default)]
struct Pad {
    mirrored: bool,
    number: Option<String>,
    net: Option<String>,
    stack: String,
    shape: String,
    at: Point,
    rotation: f64,
    owner: Option<String>,
    /// Its padstack, place, or turn cannot be read, so it is left out.
    broken: bool,
    /// Its PinRef names no component that is read.
    orphan: bool,
}
/// What the pads of one via say of its ring.
struct ViaRingSizes {
    /// The via's place in `copper`.
    via: usize,
    /// The size of its first pad.
    first: f64,
    /// The first and last layer it joins.
    span: (usize, usize),
    /// The ring's size on each of those layers that has a round pad.
    sizes: BTreeMap<usize, f64>,
}
/// The most bytes of net, part, drill, and layer names copied onto the objects that carry them.
const MAX_COPIED_NAME_BYTES: usize = 256 * 1024 * 1024;
/// The most bytes of dictionary names kept beside the references inside their entries.
const MAX_ENTRY_NAME_BYTES: usize = 64 * 1024 * 1024;
/// The most segments of dictionary polygons copied onto the pads and graphics that use them.
const MAX_COPIED_SEGMENTS: usize = 8_000_000;
/// The most pad records. A board has one for each copper, mask, and paste layer a pad or via
/// is on, so a few thousand vias on eight layers are already tens of thousands.
const MAX_PADS: usize = 1_000_000;
/// The most tracks, pads, areas, and drawings of a board.
const MAX_OBJECTS: usize = 1_000_000;
/// The most points, lines, and shapes that are read from layers a plain read leaves out. What is past
/// it is counted, so that a layer full of drawings does not refuse a board that reads without it.
const MAX_ARTWORK: usize = 500_000;
const PAST_ARTWORK: &str = "drawn features past the limit of 500000 points, lines, and shapes on \
     drawing layers";
const MISPLACED: &str = "drawn features with a place or turn that cannot be read";
/// The most polygons of one dictionary shape: each use of the shape walks them all. Our exports
/// and openly licensed boards write two at most.
const MAX_PARTS: usize = 256;
/// The most drill records, and the most via positions with a protection value.
const MAX_HOLES: usize = 200_000;

/// A pin name as the board gives it. The exporter writes `NPTH` and a count for a pad without a
/// number (`k10-one-thru-hole-pads`: `NPTH0` on the pad its board leaves unnumbered), which is
/// not a name of the board.
fn pin_name(pin: &str) -> Option<String> {
    let generated = pin
        .strip_prefix("NPTH")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    (!pin.is_empty() && !generated).then(|| pin.to_string())
}

/// The first pass has already bounded bytes, tokens, depth and events.
///
/// `artwork` holds the layers of kind [`LayerKind::Other`] whose drawings are read too. The result is
/// the layer of each opening in `mask_openings`. Only a `design` keeps the patterns of lines.
pub(super) fn read(
    bytes: &[u8],
    out: &mut ReadOutcome,
    left_out: &BTreeSet<String>,
    artwork: &BTreeSet<usize>,
    design: bool,
) -> Result<Vec<usize>, ReadError> {
    validate_references(bytes)?;
    let component_ids: BTreeSet<String> = out
        .board
        .components
        .iter()
        .map(|c| c.designator.clone())
        .collect();
    // The layers by name, found once and not by a walk over all layers for each use. The first pass
    // refuses a repeated name.
    let layer_index: BTreeMap<String, usize> = out
        .board
        .layers
        .iter()
        .enumerate()
        .map(|(i, l)| (l.name.clone(), i))
        .collect();
    let mut names = Budget::new(MAX_COPIED_NAME_BYTES, "copied net and part name limit");
    // What is spent on artwork is spent here too, so a board that reads without it reads with it.
    let mut artwork_left = if artwork.is_empty() { 0 } else { MAX_ARTWORK };
    let mut copied = Budget::new(
        MAX_COPIED_SEGMENTS.saturating_add(artwork_left),
        "copied primitive segment limit",
    );
    let most_objects = MAX_OBJECTS.saturating_add(artwork_left);
    let mut openings = Vec::new();
    let mut r = Reader::from_reader(bytes);
    let mut units = Units::default();
    let mut path = Vec::<String>::new();
    let mut shapes = BTreeMap::<String, (PadShape, f64, f64)>::new();
    let mut polygons = BTreeMap::<String, Vec<Part>>::new();
    let mut primitive_points = Vec::new();
    let mut parts = Vec::<Part>::new();
    let mut part_style = (0.0, false);
    // The width of the stroke around an `Outline` polygon.
    let mut outline_width = 0.0;
    let mut outline_hollow = false;
    let mut primitive_bad = false;
    // The open dictionary entry holds a cutout, which no shape here can take out.
    let mut primitive_cutout = false;
    let mut polyline_bad = false;
    let mut contour_bad = false;
    // The rectangles with cut corners that also have corners that are not cut, and how many copper
    // pads have such a shape.
    let mut part_cut = std::collections::BTreeSet::<String>::new();
    let mut sharp_corners = 0usize;
    // Dictionary entries whose outline width or fill cannot be read.
    let mut bad_widths = BTreeSet::<String>::new();
    let mut bad_fills = BTreeSet::<String>::new();
    // Padstacks whose hole definition has no plating status.
    let mut unstated_stacks = BTreeSet::<String>::new();
    let mut losses = BTreeMap::<String, usize>::new();
    let mut thin = BTreeMap::<Option<usize>, usize>::new();
    let mut named = Named::default();
    let mut ids = BTreeSet::new();
    let mut entry = String::new();
    let mut stacks = BTreeMap::<String, Option<String>>::new();
    let mut stack = String::new();
    let mut layer = None;
    // The layer and the protection role of the open LayerFeature. A Set of negative polarity is
    // not read, but the Sets after it are.
    let mut feature_layer = None;
    let mut feature_role = None;
    // The layer the open Set draws on, and whether its open Features are left out: their place or
    // turn cannot be read, or they are past the artwork limit.
    let mut set_layer = None;
    let mut skipped = false;
    let mut negative_set = false;
    let mut layer_name = String::new();
    let mut negative_layers = BTreeSet::new();
    let mut declared_layer = String::new();
    let mut spans = BTreeMap::<String, (String, String)>::new();

    // Protection roles measured in k10-via-fill.xml, not inferred from layer names.
    let mut protection_layers = BTreeMap::<String, (String, String)>::new();
    let mut protection_role = None;
    let mut protection_stack = String::new();
    // Whether the protection pad that is being read has given no place yet.
    let mut protection_unplaced = false;
    let mut protections = BTreeMap::<(String, u64, u64), ViaProtection>::new();
    let mut net = None;
    let mut geometry = String::new();
    let mut pad: Option<Pad> = None;
    let mut pads = Vec::new();
    let mut holes = BTreeMap::new();
    let mut slot: Option<Slot> = None;
    let mut slots = BTreeMap::<(u64, u64), Slot>::new();
    let mut line: Option<(String, Attrs)> = None;
    let mut contours: Vec<Vec<Point>> = Vec::new();
    let mut contour_points = 0usize;
    let mut line_defs = BTreeMap::<String, Attrs>::new();
    let mut line_id = String::new();
    let mut polyline = Vec::new();
    // The center of each curved step of the polyline, and whether it turns clockwise, by its end.
    let mut curves = BTreeMap::<usize, (Point, bool)>::new();
    let mut owner = None;
    let mut location = Point::default();
    // The turn of the open Features, in degrees.
    let mut turn = 0.0;
    let mut styles = BTreeMap::<String, (f64, bool)>::new();
    // The line patterns of dictionary shapes.
    let mut patterns = BTreeMap::<String, LineStyle>::new();
    let mut mask_centers = BTreeSet::new();
    // Nine neighboring 0.001 mm cells bound each lookup to at most 576 candidates.
    let mut mask_buckets = BTreeMap::<(bool, i64, i64), usize>::new();
    let mut unowned = 0usize;
    loop {
        let ev = r.read_event().map_err(bad)?;
        match ev {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(ev, Event::Empty(_));
                let name = std::str::from_utf8(e.name().as_ref())
                    .map_err(bad)?
                    .to_string();
                let mut a = attrs(e, r.decoder())?;
                units.open(&name, &mut a, empty)?;
                // A Set of negative polarity counts once, and only when it draws something.
                if negative_set
                    && matches!(
                        name.as_str(),
                        "Pad"
                            | "Line"
                            | "Arc"
                            | "Polyline"
                            | "Contour"
                            | "Outline"
                            | "StandardPrimitiveRef"
                            | "UserPrimitiveRef"
                    )
                {
                    negative_set = false;
                    *losses.entry("negative polarity (Set)".into()).or_default() += 1;
                }
                if layer.is_some_and(|l| artwork.contains(&l)) {
                    let cost = match name.as_str() {
                        "Line" | "Arc" | "Pad" | "Polygon" | "Cutout" | "PolyBegin"
                        | "PolyStepSegment" | "PolyStepCurve" => 1,
                        // Each use copies every polygon of the shape.
                        "UserPrimitiveRef" | "StandardPrimitiveRef" => a
                            .get("id")
                            .and_then(|id| polygons.get(id))
                            .into_iter()
                            .flatten()
                            .fold(1usize, |n, p| n.saturating_add(p.contour.segments.len())),
                        _ => 0,
                    };
                    if let Some(left) = artwork_left.checked_sub(cost) {
                        artwork_left = left;
                    } else {
                        artwork_left = 0;
                        lose(&mut losses, false, PAST_ARTWORK);
                        skipped = true;
                    }
                }
                let misplaced = layer.is_some()
                    && pad.is_none()
                    && match name.as_str() {
                        "Location" => point(&a, "x", "y").is_err(),
                        "Xform" => a.get("rotation").is_some_and(|r| num(r).is_err()),
                        _ => false,
                    };
                if misplaced {
                    lose(&mut losses, is_copper(out, layer), MISPLACED);
                    skipped = true;
                }
                if skipped && layer.is_some() {
                    // Nothing more of these Features is read, and nothing half read is kept.
                    layer = None;
                    pad = None;
                    line = None;
                    polyline.clear();
                    contours.clear();
                    contour_bad = false;
                    outline_width = 0.0;
                    outline_hollow = false;
                }
                match name.as_str() {
                    "EntryStandard" | "EntryUser" => {
                        entry = get(&a, "id")?.into();
                        if ids.len() >= 100_000 || !ids.insert(entry.clone()) {
                            return Err(bad("duplicate or excessive dictionary ids"));
                        }
                    }
                    "Circle" | "Oval" | "RectCenter" | "RectRound"
                        if path
                            .iter()
                            .any(|p| p == "EntryStandard" || p == "EntryUser") =>
                    {
                        if let Some(shape) = shape_of(&name, &a) {
                            // Our exports round all four corners or give no radius.
                            let square = ["upperRight", "upperLeft", "lowerRight", "lowerLeft"]
                                .iter()
                                .any(|k| a.get(*k).is_some_and(|v| v == "false"));
                            if let PadShape::RoundedRectangle { radius_ratio } = shape.0 {
                                if radius_ratio > 0.0 && square {
                                    *losses
                                        .entry(
                                            "square corner setting(s) of rounded rectangles (every \
                                             corner is drawn round)"
                                                .into(),
                                        )
                                        .or_default() += 1;
                                }
                            }
                            shapes.insert(entry.clone(), shape);
                        } else {
                            lose(
                                &mut losses,
                                false,
                                "dictionary shapes with a size that cannot be used",
                            );
                        }
                    }
                    "RectCham" if path.iter().any(|p| p == "EntryStandard") => {
                        if let Some((contour, cuts)) = cut_rectangle(&a) {
                            if parts.len() >= MAX_PARTS {
                                return Err(bad("a dictionary shape has too many polygons"));
                            }
                            parts.push(Part {
                                contour,
                                width: 0.0,
                                hollow: false,
                            });
                            if cuts < 4 {
                                part_cut.insert(entry.clone());
                            }
                        } else {
                            lose(
                                &mut losses,
                                false,
                                "dictionary shapes with cut corners that cannot be used",
                            );
                        }
                    }
                    "Cutout"
                        if path
                            .iter()
                            .any(|p| p == "EntryUser" || p == "EntryStandard") =>
                    {
                        primitive_cutout = true;
                    }
                    "PolyBegin" | "PolyStepSegment"
                        if path
                            .iter()
                            .any(|p| p == "EntryUser" || p == "EntryStandard") =>
                    {
                        if primitive_points.len() >= 400_000 {
                            return Err(bad("primitive point limit"));
                        }
                        match point(&a, "x", "y") {
                            Ok(p) => primitive_points.push(p),
                            Err(_) => primitive_bad = true,
                        }
                    }
                    "PadStackDef" => {
                        stack = get(&a, "name")?.into();
                        if stacks.len() >= 100_000 || stacks.insert(stack.clone(), None).is_some() {
                            return Err(bad("duplicate or excessive padstacks"));
                        }
                    }
                    "PadstackHoleDef" => {
                        // Only the plating status is used; the drill records give the sizes.
                        let status = a.get("platingStatus").cloned();
                        if status.is_none() {
                            unstated_stacks.insert(stack.clone());
                        }
                        if status.is_none() || size(&a, "diameter").is_err() {
                            lose(
                                &mut losses,
                                false,
                                "unreadable values of padstack hole definitions (the drill records are \
                                 used)",
                            );
                        }
                        *stacks
                            .get_mut(&stack)
                            .ok_or_else(|| bad("hole outside padstack"))? = status;
                    }
                    "Layer" => {
                        declared_layer = get(&a, "name")?.into();
                        if matches!(
                            a.get("layerFunction").map(String::as_str),
                            Some("HOLEFILL" | "COATINGCOND")
                        ) && a.get("polarity").is_some_and(|p| p == "POSITIVE")
                        {
                            if let Some((function, side)) =
                                a.get("layerFunction").zip(a.get("side"))
                            {
                                protection_layers.insert(
                                    declared_layer.clone(),
                                    (function.clone(), side.clone()),
                                );
                            } else {
                                lose(&mut losses, false, "via protection layers without a side");
                            }
                        }
                        if a.get("polarity").is_some_and(|p| p != "POSITIVE") {
                            *losses
                                .entry("negative polarity (Layer)".into())
                                .or_default() += 1;
                            negative_layers.insert(declared_layer.clone());
                        }
                    }
                    "Span" => {
                        spans.insert(
                            declared_layer.clone(),
                            (get(&a, "fromLayer")?.into(), get(&a, "toLayer")?.into()),
                        );
                    }
                    "LayerFeature" => {
                        layer_name = get(&a, "layerRef")?.into();
                        protection_role = protection_layers.get(&layer_name).cloned();
                        feature_role = protection_role.clone();
                        layer = layer_index.get(&layer_name).copied().filter(|i| {
                            artwork.contains(i)
                                || out.board.layers.get(*i).is_some_and(|l| {
                                    matches!(
                                        l.kind,
                                        LayerKind::Copper
                                            | LayerKind::Silkscreen
                                            | LayerKind::SolderMask
                                            | LayerKind::Paste
                                    )
                                })
                        });
                        feature_layer = layer;
                        set_layer = layer;
                        skipped = false;
                    }
                    "Pad" if protection_role.is_some() => {
                        protection_stack = a.get("padstackDefRef").cloned().unwrap_or_default();
                        protection_unplaced = !empty;
                        if empty {
                            lose(&mut losses, false, UNREAD_PROTECTION);
                        }
                    }
                    "Location"
                        if protection_role.is_some() && path.last().is_some_and(|p| p == "Pad") =>
                    {
                        protection_unplaced = false;
                        let Some(at) = point(&a, "x", "y")
                            .ok()
                            .filter(|_| !protection_stack.is_empty())
                        else {
                            lose(&mut losses, false, UNREAD_PROTECTION);
                            if !empty {
                                path.push(name);
                            }
                            continue;
                        };
                        let key = (protection_stack.clone(), at.x.to_bits(), at.y.to_bits());
                        if protections.len() >= MAX_HOLES && !protections.contains_key(&key) {
                            return Err(bad("via protection matching limit"));
                        }
                        let value = protections.entry(key).or_default();
                        if let Some((function, side)) = &protection_role {
                            match (
                                function.as_str(),
                                side.as_str(),
                                spans.contains_key(&layer_name),
                            ) {
                                ("HOLEFILL", _, true) => value.filled = Some(true),
                                ("HOLEFILL", "TOP", false) => value.plugged[0] = Some(true),
                                ("HOLEFILL", "BOTTOM", false) => value.plugged[1] = Some(true),
                                ("COATINGCOND", "ALL", true) => value.capped = Some(true),
                                _ => {
                                    *losses
                                        .entry("unsupported via protection roles".into())
                                        .or_default() += 1;
                                }
                            }
                        }
                    }
                    "EntryLineDesc" => {
                        line_id = a.get("id").cloned().unwrap_or_default();
                        if line_id.is_empty() {
                            lose(&mut losses, false, "line descriptions without an id");
                        }
                    }
                    "LineDesc" if path.iter().any(|p| p == "EntryLineDesc") => {
                        if !line_id.is_empty() {
                            line_defs.insert(line_id.clone(), a.clone());
                        }
                    }
                    "LineDesc" if path.iter().any(|p| p == "EntryUser") => {
                        if let Some(style) = pattern_of(&a, design, &mut losses) {
                            patterns.insert(entry.clone(), style);
                        }
                        if let Ok(width) = width_of(&a) {
                            if path.iter().any(|p| p == "Polygon") {
                                part_style.0 = width;
                            } else {
                                styles.entry(entry.clone()).or_default().0 = width;
                            }
                        } else {
                            bad_widths.insert(entry.clone());
                        }
                    }
                    "FillDesc" if path.iter().any(|p| p == "EntryUser") => {
                        if let Some(fill) = a.get("fillProperty") {
                            let hollow = fill == "HOLLOW";
                            if path.iter().any(|p| p == "Polygon") {
                                part_style.1 = hollow;
                            } else {
                                styles.entry(entry.clone()).or_default().1 = hollow;
                            }
                        } else {
                            bad_fills.insert(entry.clone());
                        }
                    }
                    "SlotCavity" if empty => lose(&mut losses, false, UNREAD_SLOT),
                    "SlotCavity" => {
                        slot = Some(Slot {
                            plated: a.get("platingStatus").is_some_and(|p| p == "PLATED"),
                            broken: !a.contains_key("platingStatus"),
                            ..Slot::default()
                        });
                    }
                    "Location" if slot.is_some() => {
                        if let Some(s) = slot.as_mut() {
                            match point(&a, "x", "y") {
                                Ok(at) => (s.at, s.located) = (at, true),
                                Err(_) => s.broken = true,
                            }
                        }
                    }
                    "Xform" if slot.is_some() => {
                        if a.keys().any(|k| k != "rotation") {
                            lose(
                                &mut losses,
                                false,
                                "slot cavity Xform settings other than rotation",
                            );
                        }
                        if let (Some(s), Some(turn)) = (slot.as_mut(), a.get("rotation")) {
                            match num(turn) {
                                Ok(turn) => s.turn = turn,
                                Err(_) => s.broken = true,
                            }
                        }
                    }
                    "Oval" if slot.is_some() => {
                        if let Some(s) = slot.as_mut() {
                            match (size(&a, "width"), size(&a, "height")) {
                                (Ok(length), Ok(width)) => (s.length, s.width) = (length, width),
                                _ => s.broken = true,
                            }
                        }
                    }
                    "LineDesc" if path.iter().any(|p| p == "EntryStandard") => {
                        if let Ok(width) = size(&a, "lineWidth") {
                            styles.entry(entry.clone()).or_default().0 = width;
                        }
                    }
                    "FillDesc" if path.iter().any(|p| p == "EntryStandard") => {
                        styles.entry(entry.clone()).or_default().1 =
                            a.get("fillProperty").is_some_and(|p| p == "HOLLOW");
                    }
                    "Features" => turn = 0.0,
                    "Location" if layer.is_some() && pad.is_none() => {
                        location = point(&a, "x", "y")?
                    }
                    "Xform" if layer.is_some() && pad.is_none() => {
                        turn = a.get("rotation").map_or(Ok(0.0), |r| num(r))?;
                        let plain = a.iter().all(|(key, value)| match key.as_str() {
                            "rotation" => true,
                            "mirror" => value == "false",
                            _ => false,
                        });
                        if !plain {
                            *losses
                                .entry(
                                    "mirrors and other unread Xform settings of drawn features"
                                        .into(),
                                )
                                .or_default() += 1;
                        }
                    }
                    "UserPrimitiveRef" | "StandardPrimitiveRef"
                        if layer.is_some() && pad.is_none() =>
                    {
                        let id = get(&a, "id")?;
                        let l = layer.ok_or_else(|| bad("graphic layer"))?;
                        let (width, hollow) = styles.get(id).copied().unwrap_or_default();
                        let standard = name == "StandardPrimitiveRef";
                        let copper = out
                            .board
                            .layers
                            .get(l)
                            .is_some_and(|l| l.kind == LayerKind::Copper);
                        if bad_fills.contains(id) {
                            lose(&mut losses, copper, "drawn shapes without a readable fill");
                        } else if let Some(parts) = polygons.get(id) {
                            // One use of a shape counts once, however many of its outlines
                            // cannot be drawn.
                            let mut unstroked = false;
                            for part in parts {
                                // A standard shape takes the stroke and fill of its entry. Each
                                // polygon of a user shape has its own.
                                let (part_width, part_hollow) = if standard {
                                    (width, hollow)
                                } else {
                                    (part.width, part.hollow)
                                };
                                if part_hollow && part_width <= 0.0 {
                                    unstroked = true;
                                    continue;
                                }
                                let contour = placed(&part.contour, location, turn, &mut copied)?;
                                if standard && copper && !part_hollow {
                                    // Copper of a net, and not a drawing on the copper layer.
                                    out.board.copper.push(CopperItem::Region {
                                        layer: l,
                                        contour,
                                        holes: vec![],
                                        net: names.copy_some(net.as_ref())?,
                                    });
                                    continue;
                                }
                                out.board.graphics.push(if part_hollow {
                                    Graphic::Path {
                                        layer: l,
                                        contour,
                                        width: part_width,
                                        owner: names.copy_some(owner.as_ref())?,
                                    }
                                } else {
                                    Graphic::Area {
                                        layer: l,
                                        contour,
                                        holes: vec![],
                                        owner: names.copy_some(owner.as_ref())?,
                                    }
                                });
                                if part_hollow {
                                    keep_pattern(out, patterns.get(id).copied());
                                }
                            }
                            if unstroked {
                                let what = if standard {
                                    "drawn standard shapes of a kind not read"
                                } else {
                                    "drawn outlines without a width we can draw"
                                };
                                lose(&mut losses, copper, what);
                            }
                        } else {
                            let contour = shapes
                                .get(id)
                                .map(|(shape, x, y)| pad_outline(*shape, *x, *y, location, turn));
                            let drawn = contour.filter(|_| !(standard && hollow && width <= 0.0));
                            if hollow && width <= 0.0 && bad_widths.contains(id) {
                                lose(
                                    &mut losses,
                                    copper,
                                    "drawn outlines without a width we can draw",
                                );
                            } else if let Some(contour) = drawn {
                                if standard && copper && !hollow {
                                    // Copper of a net, and not a drawing on the copper layer.
                                    out.board.copper.push(CopperItem::Region {
                                        layer: l,
                                        contour,
                                        holes: vec![],
                                        net: names.copy_some(net.as_ref())?,
                                    });
                                } else if hollow {
                                    out.board.graphics.push(Graphic::Path {
                                        layer: l,
                                        contour,
                                        width,
                                        owner: names.copy_some(owner.as_ref())?,
                                    });
                                    keep_pattern(out, patterns.get(id).copied());
                                } else {
                                    out.board.graphics.push(Graphic::Area {
                                        layer: l,
                                        contour,
                                        holes: vec![],
                                        owner: names.copy_some(owner.as_ref())?,
                                    });
                                }
                            } else if standard {
                                lose(
                                    &mut losses,
                                    copper,
                                    "drawn standard shapes of a kind not read",
                                );
                            } else {
                                lose(&mut losses, copper, "drawn user shapes of a kind not read");
                            }
                        }
                    }
                    "Polyline" if layer.is_some() => {
                        polyline.clear();
                        curves.clear();
                        polyline_bad = false;
                        lose_turn(turn, &mut losses);
                    }
                    "PolyBegin" | "PolyStepSegment"
                        if layer.is_some() && path.iter().any(|p| p == "Polyline") =>
                    {
                        if polyline.len() >= 400_000 {
                            return Err(bad("polyline limit"));
                        }
                        if !polyline_bad {
                            if let Ok(p) = point(&a, "x", "y") {
                                polyline.push(p);
                            } else {
                                polyline_bad = true;
                                polyline.clear();
                                lose(
                                    &mut losses,
                                    is_copper(out, layer),
                                    "drawn polylines with unreadable points",
                                );
                            }
                        }
                    }
                    "PolyStepCurve" if layer.is_some() && path.iter().any(|p| p == "Polyline") => {
                        if polyline.len() >= 400_000 {
                            return Err(bad("polyline limit"));
                        }
                        if !polyline_bad {
                            if let Ok(p) = point(&a, "x", "y") {
                                let curve = polyline.last().and_then(|from| curve_of(&a, *from, p));
                                if let Some(curve) = curve {
                                    curves.insert(polyline.len(), curve);
                                } else {
                                    lose(
                                        &mut losses,
                                        false,
                                        "curve bulges on drawn lines (each kept as a straight line)",
                                    );
                                }
                                polyline.push(p);
                            } else {
                                polyline_bad = true;
                                polyline.clear();
                                lose(
                                    &mut losses,
                                    is_copper(out, layer),
                                    "drawn polylines with unreadable points",
                                );
                            }
                        }
                    }
                    "LineDesc" if layer.is_some() && path.iter().any(|p| p == "Outline") => {
                        // Only a LineDescRef was seen to give an outline its stroke.
                        lose(
                            &mut losses,
                            false,
                            "line descriptions written inside filled outlines (no stroke is drawn \
                             from them)",
                        );
                    }
                    "FillDesc" if layer.is_some() && path.iter().any(|p| p == "Outline") => {
                        outline_hollow |= a.get("fillProperty").is_some_and(|p| p == "HOLLOW");
                    }
                    "LineDesc" if layer.is_some() && !polyline.is_empty() => {
                        if let Some(end) = a.get("lineEnd").filter(|s| *s != "ROUND") {
                            lose(
                                &mut losses,
                                is_copper(out, layer),
                                &format!("line ends ({})", named.shown(end)),
                            );
                        } else if let Ok(width) = size(&a, "lineWidth") {
                            if net.is_some() && is_copper(out, layer) {
                                lose(&mut losses, false, DRAWN_NET);
                            }
                            out.board.graphics.push(Graphic::Path {
                                layer: layer.ok_or_else(|| bad("polyline layer"))?,
                                contour: joined(&polyline, &curves),
                                width,
                                owner: names.copy_some(owner.as_ref())?,
                            });
                            keep_pattern(out, pattern_of(&a, design, &mut losses));
                        } else {
                            lose(
                                &mut losses,
                                is_copper(out, layer),
                                "drawn lines without a width we can draw",
                            );
                        }
                        polyline.clear();
                    }
                    "LineDescRef" if layer.is_some() => {
                        let drawn = line.is_some() || !polyline.is_empty();
                        let desc = a.get("id").and_then(|id| line_defs.get(id));
                        let usable = desc.and_then(|d| width_of(d).ok().map(|width| (d, width)));
                        if path.last().is_some_and(|p| p == "Outline") {
                            if let Some((_, width)) = usable {
                                outline_width = width;
                            } else {
                                lose(
                                    &mut losses,
                                    false,
                                    "drawn outlines without a width we can draw",
                                );
                            }
                        } else if let Some((desc, width)) = usable {
                            if width <= 0.0 && drawn {
                                line = None;
                                polyline.clear();
                                lose_zero_width(&mut losses, &mut thin, out, layer);
                            } else {
                                if let Some(end) =
                                    desc.get("lineEnd").filter(|s| drawn && *s != "ROUND")
                                {
                                    *losses
                                        .entry(format!(
                                            "line ends ({}) of lines drawn with round ends",
                                            named.shown(end)
                                        ))
                                        .or_default() += 1;
                                }
                                if let Some((kind, b)) = line.take() {
                                    if emit_line(
                                        &kind,
                                        &b,
                                        width,
                                        layer.ok_or_else(|| bad("line layer"))?,
                                        names.copy_some(owner.as_ref())?,
                                        names.copy_some(net.as_ref())?,
                                        out,
                                    ) {
                                        if !is_copper(out, layer) {
                                            let pattern = pattern_of(desc, design, &mut losses);
                                            keep_pattern(out, pattern);
                                        }
                                    } else {
                                        lose(
                                            &mut losses,
                                            is_copper(out, layer),
                                            "drawn lines and arcs that cannot be read",
                                        );
                                    }
                                } else if !polyline.is_empty() {
                                    if net.is_some() && is_copper(out, layer) {
                                        lose(&mut losses, false, DRAWN_NET);
                                    }
                                    out.board.graphics.push(Graphic::Path {
                                        layer: layer.ok_or_else(|| bad("polyline layer"))?,
                                        contour: joined(&polyline, &curves),
                                        width,
                                        owner: names.copy_some(owner.as_ref())?,
                                    });
                                    keep_pattern(out, pattern_of(desc, design, &mut losses));
                                    polyline.clear();
                                }
                            }
                        } else if drawn {
                            line = None;
                            polyline.clear();
                            lose(
                                &mut losses,
                                is_copper(out, layer),
                                "lines without a line description we can use",
                            );
                        }
                    }
                    "Set" => {
                        if layer.is_some() && a.get("geometryUsage").is_some_and(|v| v == "TEXT") {
                            *losses
                                .entry(
                                    "text records retained as strokes; font and anchor unavailable"
                                        .into(),
                                )
                                .or_default() += 1;
                        }
                        net = a.get("net").cloned();
                        owner = a.get("componentRef").cloned();
                        if owner.as_ref().is_some_and(|id| left_out.contains(id)) {
                            owner = None;
                            lose(
                                &mut losses,
                                false,
                                "links of drawn features to a component that is not read",
                            );
                        }
                        location = Point::default();
                        turn = 0.0;
                        layer = feature_layer;
                        protection_role = feature_role.clone();
                        negative_set = false;
                        if negative_layers.contains(&layer_name) {
                            layer = None;
                            protection_role = None;
                        }

                        geometry = a.get("geometry").cloned().unwrap_or_default();
                        if a.get("polarity").is_some_and(|p| p != "POSITIVE") {
                            negative_set = true;
                            layer = None;
                            protection_role = None;
                        }
                        set_layer = layer;
                        skipped = false;
                    }
                    "Pad" if layer.is_some() => {
                        let stack = a.get("padstackDefRef");
                        if stack.is_none() && empty {
                            lose(
                                &mut losses,
                                is_copper(out, layer),
                                "pads that cannot be read",
                            );
                        } else {
                            pad = Some(Pad {
                                net: names.copy_some(net.as_ref())?,
                                stack: stack.cloned().unwrap_or_default(),
                                broken: stack.is_none(),
                                ..Pad::default()
                            });
                        }
                    }
                    "PinRef" if pad.is_some() => {
                        if let Some(p) = pad.as_mut() {
                            if let Some(id) = a
                                .get("componentRef")
                                .filter(|id| component_ids.contains(*id))
                            {
                                p.owner = Some(id.clone());
                                p.number = a.get("pin").and_then(|pin| pin_name(pin));
                            } else {
                                p.orphan = true;
                            }
                        }
                    }
                    "Location" if pad.is_some() => {
                        if let Some(p) = pad.as_mut() {
                            match point(&a, "x", "y") {
                                Ok(at) => p.at = at,
                                Err(_) => p.broken = true,
                            }
                        }
                    }
                    "Xform" if pad.is_some() => {
                        if let Some(p) = pad.as_mut() {
                            match a.get("rotation").map_or(Ok(0.0), |r| num(r)) {
                                Ok(rotation) => p.rotation = rotation,
                                Err(_) => p.broken = true,
                            }
                            p.mirrored = a.get("mirror").is_some_and(|m| m == "true");
                            // Our exports write nothing else on a pad's Xform, so what another
                            // setting means is not read.
                            if a.keys()
                                .any(|k| !matches!(k.as_str(), "rotation" | "mirror"))
                            {
                                *losses
                                    .entry(
                                        "pad Xform settings other than rotation and mirror".into(),
                                    )
                                    .or_default() += 1;
                            }
                        }
                    }
                    "StandardPrimitiveRef" | "UserPrimitiveRef" if pad.is_some() => {
                        if let Some(p) = pad.as_mut() {
                            p.shape = get(&a, "id")?.into();
                        }
                    }
                    "Line" | "Arc" if layer.is_some() => {
                        line = Some((name.clone(), a.clone()));
                        lose_turn(turn, &mut losses);
                    }
                    "LineDesc" if line.is_some() => {
                        let (kind, b) = line.take().ok_or_else(|| bad("missing line"))?;
                        let copper = is_copper(out, layer);
                        match width_of(&a) {
                            Ok(width) if width <= 0.0 => {
                                lose_zero_width(&mut losses, &mut thin, out, layer);
                            }
                            Ok(width) => {
                                if let Some(end) = a.get("lineEnd").filter(|s| *s != "ROUND") {
                                    lose(
                                        &mut losses,
                                        copper,
                                        &format!("line ends ({})", named.shown(end)),
                                    );
                                } else if emit_line(
                                    &kind,
                                    &b,
                                    width,
                                    layer.ok_or_else(|| bad("line layer"))?,
                                    names.copy_some(owner.as_ref())?,
                                    names.copy_some(net.as_ref())?,
                                    out,
                                ) {
                                    if !copper {
                                        keep_pattern(out, pattern_of(&a, design, &mut losses));
                                    }
                                } else {
                                    lose(
                                        &mut losses,
                                        copper,
                                        "drawn lines and arcs that cannot be read",
                                    );
                                }
                            }
                            Err(_) => lose(
                                &mut losses,
                                copper,
                                "drawn lines without a width we can draw",
                            ),
                        }
                    }

                    "Contour" | "Outline" if layer.is_some() => {
                        if contour_bad {
                            contours.clear();
                            contour_bad = false;
                        }
                        lose_turn(turn, &mut losses);
                    }
                    "Polygon" | "Cutout" if layer.is_some() => {
                        if contours.len() >= 4096 && !layer.is_some_and(|l| artwork.contains(&l)) {
                            return Err(bad("copper contour limit"));
                        }
                        contours.push(Vec::new());
                    }
                    "PolyBegin" | "PolyStepSegment" if layer.is_some() => {
                        if let Some(c) = contours.last_mut() {
                            // Artwork has its own limit.
                            if !layer.is_some_and(|l| artwork.contains(&l)) {
                                contour_points = contour_points.saturating_add(1);
                            }
                            if contour_points > 400_000 {
                                return Err(bad("copper point limit"));
                            }
                            match point(&a, "x", "y") {
                                Ok(p) => c.push(p),
                                Err(_) => contour_bad = true,
                            }
                        }
                    }
                    "PolyStepCurve" if layer.is_some() && !contours.is_empty() => {
                        // Our exports hold a curved step in the outline of a package only. Keep
                        // the copper as a straight edge to the curve's end and say so, rather than
                        // refuse the whole board.
                        if let Some(c) = contours.last_mut() {
                            // Artwork has its own limit.
                            if !layer.is_some_and(|l| artwork.contains(&l)) {
                                contour_points = contour_points.saturating_add(1);
                            }
                            if contour_points > 400_000 {
                                return Err(bad("copper point limit"));
                            }
                            match point(&a, "x", "y") {
                                Ok(p) => c.push(p),
                                Err(_) => contour_bad = true,
                            }
                        }
                        *losses
                            .entry(
                                "curve bulges on pour edges (each kept as a straight edge)".into(),
                            )
                            .or_default() += 1;
                    }
                    "Hole" => {
                        if holes.len() >= MAX_HOLES {
                            return Err(bad("drill matching limit"));
                        }
                        let read = point(&a, "x", "y")
                            .ok()
                            .zip(size(&a, "diameter").ok())
                            .zip(a.get("platingStatus"));
                        if let Some(((at, diameter), status)) = read {
                            // One Set and one layer can hold very many drill records.
                            let key = (names.copy(&geometry)?, at.x.to_bits(), at.y.to_bits());
                            let hole = (diameter, status.clone(), names.copy(&layer_name)?);
                            match holes.entry(key) {
                                std::collections::btree_map::Entry::Vacant(slot) => {
                                    slot.insert(hole);
                                }
                                std::collections::btree_map::Entry::Occupied(first)
                                    if *first.get() == hole =>
                                {
                                    lose(
                                        &mut losses,
                                        false,
                                        "repeated drill records (the first is kept)",
                                    );
                                }
                                std::collections::btree_map::Entry::Occupied(_) => {
                                    return Err(bad("duplicate drill"));
                                }
                            }
                        } else {
                            lose(
                                &mut losses,
                                false,
                                "drill records that cannot be read (a hole or via barrel is \
                                 missing, which can open a net)",
                            );
                        }
                    }
                    _ => (),
                }
                if !empty {
                    path.push(name);
                }
            }
            Event::End(e) => {
                units.close();
                match e.name().as_ref() {
                    b"Polygon"
                        if path
                            .iter()
                            .any(|p| p == "EntryUser" || p == "EntryStandard") =>
                    {
                        if !primitive_points.is_empty() {
                            if parts.len() >= MAX_PARTS {
                                return Err(bad("a dictionary shape has too many polygons"));
                            }
                            match polygon(&primitive_points) {
                                Ok(contour) if !primitive_bad => parts.push(Part {
                                    contour,
                                    width: part_style.0,
                                    hollow: part_style.1,
                                }),
                                _ => lose(
                                    &mut losses,
                                    false,
                                    "dictionary polygons that are open or cannot be read",
                                ),
                            }
                            primitive_points.clear();
                            primitive_bad = false;
                        }
                        part_style = (0.0, false);
                    }
                    b"Cutout"
                        if path
                            .iter()
                            .any(|p| p == "EntryUser" || p == "EntryStandard") =>
                    {
                        primitive_points.clear();
                        primitive_bad = false;
                    }
                    b"EntryUser" | b"EntryStandard" => {
                        if primitive_cutout {
                            lose(&mut losses, false, "dictionary shapes with a cutout");
                            primitive_cutout = false;
                            primitive_points.clear();
                            primitive_bad = false;
                            parts.clear();
                            shapes.remove(&entry);
                        }
                        if primitive_bad || !primitive_points.is_empty() {
                            match polygon(&primitive_points) {
                                Ok(contour) if !primitive_bad => parts.push(Part {
                                    contour,
                                    width: 0.0,
                                    hollow: false,
                                }),
                                _ => lose(
                                    &mut losses,
                                    false,
                                    "dictionary polygons that are open or cannot be read",
                                ),
                            }
                            primitive_points.clear();
                            primitive_bad = false;
                        }
                        // The outline of a filled shape with no stroke adds nothing. Dropping it
                        // here leaves each use only polygons that it copies.
                        let filled = parts.iter().any(|p| !p.hollow);
                        if filled
                            && bad_widths.contains(&entry)
                            && parts.iter().any(|p| p.hollow && p.width <= 0.0)
                        {
                            lose(
                                &mut losses,
                                false,
                                "outlines of filled shapes without a width we can draw",
                            );
                        }
                        parts.retain(|p| !filled || !p.hollow || p.width > 0.0);
                        if !parts.is_empty() {
                            polygons.insert(entry.clone(), std::mem::take(&mut parts));
                        }
                    }
                    // Filled shapes written in place, as the letters of an outline font are.
                    b"Outline" if layer.is_some() => {
                        let l = layer.ok_or_else(|| bad("outline layer"))?;
                        if contour_bad {
                            lose(
                                &mut losses,
                                is_copper(out, layer),
                                "filled areas with an outline that cannot be used",
                            );
                            contours.clear();
                            contour_bad = false;
                        }
                        for points in contours.drain(..) {
                            let Ok(contour) = polygon(&points) else {
                                lose(
                                    &mut losses,
                                    is_copper(out, layer),
                                    "filled areas with an outline that cannot be used",
                                );
                                continue;
                            };
                            if net.is_some() && is_copper(out, layer) {
                                lose(&mut losses, false, DRAWN_NET);
                            }
                            if outline_width > 0.0 {
                                out.board.graphics.push(Graphic::Path {
                                    layer: l,
                                    contour: contour.clone(),
                                    width: outline_width,
                                    owner: names.copy_some(owner.as_ref())?,
                                });
                            } else if outline_hollow {
                                lose(
                                    &mut losses,
                                    is_copper(out, layer),
                                    "hollow outlines without a width we can draw",
                                );
                            }
                            if !outline_hollow {
                                out.board.graphics.push(Graphic::Area {
                                    layer: l,
                                    contour,
                                    holes: vec![],
                                    owner: names.copy_some(owner.as_ref())?,
                                });
                            }
                        }
                        outline_width = 0.0;
                        outline_hollow = false;
                    }
                    b"Polyline" if !polyline.is_empty() => {
                        polyline.clear();
                        lose(&mut losses, is_copper(out, layer), "features with no width");
                    }
                    b"Line" | b"Arc" if line.is_some() => {
                        line = None;
                        lose(&mut losses, is_copper(out, layer), "features with no width");
                    }
                    b"Pad" => {
                        if std::mem::take(&mut protection_unplaced) {
                            lose(&mut losses, false, UNREAD_PROTECTION);
                        }
                        if let Some(p) = pad.take() {
                            if pads.len() >= MAX_PADS {
                                return Err(bad("pad matching limit"));
                            }
                            if p.broken {
                                lose(
                                    &mut losses,
                                    is_copper(out, layer),
                                    "pads that cannot be read",
                                );
                            } else {
                                pads.push((layer.ok_or_else(|| bad("pad layer"))?, p));
                            }
                        }
                    }
                    b"Contour" if layer.is_some() => {
                        let pieces = if contour_bad {
                            None
                        } else {
                            match pour_pieces(&contours) {
                                Ok(pieces) => pieces,
                                // A drawing that takes too much work is left out.
                                Err(_) if layer.is_some_and(|l| artwork.contains(&l)) => None,
                                Err(why) => return Err(why),
                            }
                        };
                        if let Some(pieces) = pieces {
                            let index = layer.ok_or_else(|| bad("region layer"))?;
                            // A filled area on a mask or another drawing layer is a drawing.
                            let copper = is_copper(out, layer);
                            for (contour, holes) in pieces {
                                if copper {
                                    out.board.copper.push(CopperItem::Region {
                                        layer: index,
                                        contour,
                                        holes,
                                        net: names.copy_some(net.as_ref())?,
                                    });
                                } else {
                                    out.board.graphics.push(Graphic::Area {
                                        layer: index,
                                        contour,
                                        holes,
                                        owner: names.copy_some(owner.as_ref())?,
                                    });
                                }
                            }
                        } else {
                            lose(
                                &mut losses,
                                is_copper(out, layer),
                                "filled areas with an outline that cannot be used",
                            );
                        }
                        contours.clear();
                        contour_bad = false;
                    }
                    b"SlotCavity" => {
                        if let Some(s) = slot.take() {
                            if s.broken || !s.located {
                                lose(&mut losses, false, UNREAD_SLOT);
                            } else if s.length <= 0.0 {
                                *losses.entry("slot cavity shapes".into()).or_default() += 1;
                            } else if slots.len() >= MAX_HOLES {
                                return Err(bad("drill matching limit"));
                            } else {
                                match slots.entry(s.key()) {
                                    std::collections::btree_map::Entry::Vacant(place) => {
                                        place.insert(s);
                                    }
                                    std::collections::btree_map::Entry::Occupied(first) => {
                                        let what = if *first.get() == s {
                                            "repeated slot cavities (the first is kept)"
                                        } else {
                                            "slot cavities at the center of another one (the first \
                                             is kept; a slot is missing, which can open a net)"
                                        };
                                        lose(&mut losses, false, what);
                                    }
                                }
                            }
                        }
                    }
                    b"Features" if skipped => {
                        layer = set_layer;
                        skipped = false;
                    }
                    b"LayerFeature" => {
                        layer = None;
                        set_layer = None;
                        skipped = false;
                        feature_layer = None;
                        protection_role = None;
                        feature_role = None;
                        negative_set = false;
                    }
                    _ => (),
                }
                path.pop();
            }
            Event::Eof => break,
            _ => (),
        }
        if out
            .board
            .copper
            .len()
            .saturating_add(out.board.graphics.len())
            > most_objects
        {
            return Err(bad("copper object limit"));
        }
    }
    let mut emitted = BTreeSet::new();
    let mut slotted = BTreeSet::new();
    let mut rings = BTreeMap::<(String, u64, u64), ViaRingSizes>::new();
    // Vias with a pad of another size that their rings cannot hold.
    let mut odd_rings = BTreeSet::new();
    // Mask openings written as pad shapes: side, center, shape, size and turn, to measure each
    // against the copper under it.
    let mut drawn: Vec<(Side, Point, PadShape, f64, f64, f64)> = Vec::new();
    for (layer, p) in pads {
        // Only a mirrored circle is surely the same shape; our exports mirror no pad.
        if p.mirrored && !matches!(shapes.get(&p.shape), Some((PadShape::Round, ..))) {
            *losses
                .entry("pad mirroring(s) (the shape is drawn unmirrored)".into())
                .or_default() += 1;
        }
        let noncopper = out
            .board
            .layers
            .get(layer)
            .is_some_and(|l| l.kind != LayerKind::Copper);
        let kind = out.board.layers.get(layer).map(|l| l.kind);
        if matches!(kind, Some(LayerKind::Paste | LayerKind::Other)) {
            if let Some(parts) = polygons.get(&p.shape) {
                if stroke_left(parts) {
                    lose(&mut losses, false, STROKE_LEFT);
                }
                for contour in areas(parts) {
                    out.board.graphics.push(Graphic::Area {
                        layer,
                        contour: placed(contour, p.at, p.rotation, &mut copied)?,
                        holes: vec![],
                        owner: names.copy_some(p.owner.as_ref())?,
                    });
                }
                continue;
            }
            let contour = if let Some((shape, x, y)) = shapes.get(&p.shape).copied() {
                pad_outline(shape, x, y, p.at, p.rotation)
            } else {
                let what = match kind {
                    Some(LayerKind::Paste) => "paste",
                    _ => "drawn pad",
                };
                let what = format!("unsupported {what} shape ({})", named.shown(&p.shape));
                lose(&mut losses, false, &what);
                continue;
            };
            out.board.graphics.push(Graphic::Area {
                layer,
                contour,
                holes: vec![],
                owner: p.owner,
            });
            continue;
        }
        if noncopper && out.board.layers.get(layer).and_then(|l| l.side).is_none() {
            lose(&mut losses, false, "pads on a layer with no side");
            continue;
        }
        if noncopper {
            if let Some(side) = out.board.layers.get(layer).and_then(|l| l.side) {
                let bucket = (side == Side::Bottom, cell(p.at.x), cell(p.at.y));
                let count = mask_buckets.entry(bucket).or_default();
                *count += 1;
                if *count > 64 {
                    return Err(bad("mask matching bucket limit"));
                }
                mask_centers.insert((
                    bucket.0,
                    bucket.1,
                    bucket.2,
                    p.at.x.to_bits(),
                    p.at.y.to_bits(),
                ));
            }
        }
        if p.orphan {
            lose(
                &mut losses,
                false,
                "pad links to a component that is not read (the pad is kept without an owner)",
            );
        }
        let stack = stacks
            .get(&p.stack)
            .ok_or_else(|| bad(format!("unresolved padstack {}", p.stack)))?;
        let key = (p.stack.clone(), p.at.x.to_bits(), p.at.y.to_bits());
        let hole = if noncopper { None } else { holes.get(&key) };
        // A via's pads name no pin: a via belongs to no part (`k10-one-track-arc-via`). Where
        // the padstack states no plating status, the drill record's says what it is.
        let via = stack.as_ref().is_some_and(|s| s == "VIA")
            || (unstated_stacks.contains(&p.stack) && hole.is_some_and(|(_, s, _)| s == "VIA"));
        if p.owner.is_none() && !p.orphan && !noncopper && !via {
            unowned = unowned.saturating_add(1);
        }
        let position = (p.at.x.to_bits(), p.at.y.to_bits());
        let slot = if noncopper || via || hole.is_some() {
            None
        } else {
            slots.get(&position).copied()
        };
        if let Some(parts) = polygons.get(&p.shape) {
            if stroke_left(parts) {
                lose(&mut losses, false, STROKE_LEFT);
            }
            let shapes = areas(parts)
                .map(|c| placed(c, p.at, p.rotation, &mut copied))
                .collect::<Result<Vec<_>, _>>()?;
            if hole.is_some() {
                emitted.insert(key);
            }
            if noncopper {
                let side = out
                    .board
                    .layers
                    .get(layer)
                    .and_then(|l| l.side)
                    .ok_or_else(|| bad("mask side"))?;
                for contour in shapes {
                    openings.push(layer);
                    out.board.mask_openings.push(MaskOpening {
                        side,
                        contour,
                        holes: vec![],
                    });
                }
                continue;
            }
            if slot.is_some() {
                slotted.insert(position);
            }
            if part_cut.contains(&p.shape) {
                sharp_corners = sharp_corners.saturating_add(1);
            }
            out.board.copper.push(CopperItem::PolygonPad {
                number: p.number.clone(),
                net: p.net.clone(),
                inner: Vec::new(),
                layer,
                at: p.at,
                shapes,
                bottom: None,
                hole: slot
                    .map(|s| s.hole(0.0))
                    .or_else(|| hole.map(|(d, _, _)| Hole::Round { diameter: *d })),
                plated: slot
                    .map_or_else(|| hole.is_some_and(|(_, s, _)| s == "PLATED"), |s| s.plated),
                owner: p.owner.clone(),
                tented: [None; 2],
                mask_expansion: [None; 2],
            });
            continue;
        }
        let Some((shape, x, y)) = shapes.get(&p.shape).cloned() else {
            let what = if noncopper { "mask opening" } else { "pad" };
            lose(
                &mut losses,
                !noncopper,
                &format!("unsupported {what} shape ({})", named.shown(&p.shape)),
            );
            continue;
        };
        if noncopper {
            let side = out
                .board
                .layers
                .get(layer)
                .and_then(|l| l.side)
                .ok_or_else(|| bad("mask side"))?;
            drawn.push((side, p.at, shape, x, y, p.rotation));
            openings.push(layer);
            out.board.mask_openings.push(MaskOpening {
                side,
                contour: pad_outline(shape, x, y, p.at, p.rotation),
                holes: vec![],
            });
            continue;
        }
        if !noncopper && via {
            // A ring is a circle. Where two lie on one layer, the wider one is the copper there.
            let round = matches!(shape, PadShape::Round) && (x - y).abs() <= 0.000001;
            if !emitted.insert(key.clone()) {
                if let Some(ring) = rings.get_mut(&key) {
                    if round && (ring.span.0..=ring.span.1).contains(&layer) {
                        let size = ring.sizes.entry(layer).or_insert(x);
                        *size = size.max(x);
                    } else if (ring.first - x).abs() > 0.000001 {
                        odd_rings.insert(key);
                    }
                }
                continue;
            }
            let Some((drill, _, span)) = hole else {
                lose(
                    &mut losses,
                    true,
                    "vias without a drill record that can be read",
                );
                protections.remove(&key);
                continue;
            };
            let (a, b) = spans
                .get(span)
                .ok_or_else(|| bad("unresolved drill span"))?;
            let index = |n: &String| {
                layer_index
                    .get(n)
                    .copied()
                    .filter(|i| {
                        let layer = out.board.layers.get(*i);
                        layer.is_some_and(|l| l.kind == LayerKind::Copper)
                    })
                    .ok_or_else(|| bad("unresolved span endpoint"))
            };
            let endpoints = (index(a)?, index(b)?);
            if endpoints.0 > endpoints.1 {
                return Err(bad(format!("reversed drill span {span}")));
            }
            let mut sizes = BTreeMap::new();
            if (endpoints.0..=endpoints.1).contains(&layer) {
                sizes.insert(layer, x);
            }
            rings.insert(
                key.clone(),
                ViaRingSizes {
                    via: out.board.copper.len(),
                    first: x,
                    span: endpoints,
                    sizes,
                },
            );
            out.board.copper.push(CopperItem::Via {
                protection: protections.remove(&key).unwrap_or_default(),
                net: p.net.clone(),
                at: p.at,
                diameter: x,
                drill: *drill,
                tented: [None; 2],
                mask_expansion: [None; 2],
                layers: Some(endpoints),
            });
        } else {
            if !noncopper {
                emitted.insert(key);
            }
            if slot.is_some() {
                slotted.insert(position);
            }
            out.board.copper.push(CopperItem::Pad {
                number: p.number.clone(),
                net: p.net.clone(),
                inner: Vec::new(),
                layer,
                at: p.at,
                shape,
                size_x: x,
                size_y: y,
                bottom: None,
                rotation_deg: p.rotation,
                hole: slot
                    .map(|s| s.hole(p.rotation))
                    .or_else(|| hole.map(|(d, _, _)| Hole::Round { diameter: *d })),
                plated: slot
                    .map_or_else(|| hole.is_some_and(|(_, s, _)| s == "PLATED"), |s| s.plated),
                owner: p.owner.clone(),
                tented: [None; 2],
                mask_expansion: [None; 2],
            });
        }
    }
    // The via's own size is that of its topmost layer with a pad. A layer without a pad is not
    // listed: the file says nothing of it.
    for ViaRingSizes { via, sizes, .. } in rings.into_values() {
        let Some(CopperItem::Via { diameter, .. }) = out.board.copper.get_mut(via) else {
            continue;
        };
        if let Some(top) = sizes.values().next() {
            *diameter = *top;
        }
        let own = *diameter;
        let others: Vec<(usize, f64)> = sizes
            .into_iter()
            .filter(|(_, size)| (size - own).abs() > 0.000001)
            .collect();
        if !others.is_empty() {
            out.board.via_rings.insert(via, others);
        }
    }
    if !odd_rings.is_empty() {
        losses.insert(
            "via(s) with a pad of another size that is not round or lies outside the drill span"
                .into(),
            odd_rings.len(),
        );
    }
    let first_copper = out
        .board
        .layers
        .iter()
        .position(|l| l.kind == LayerKind::Copper);
    let (mut bare_holes, mut bare_vias) = (0usize, 0usize);
    for ((stack, x, y), (d, status, drill_layer)) in holes {
        let key = (stack, x, y);
        if !emitted.contains(&key) {
            let copper = |name: &String| {
                let i = layer_index.get(name).copied()?;
                let layer = out.board.layers.get(i)?;
                (layer.kind == LayerKind::Copper).then_some(i)
            };
            let span = spans
                .get(&drill_layer)
                .and_then(|(a, b)| copper(a).zip(copper(b)))
                .filter(|(a, b)| a <= b);
            if let Some(span) = span.filter(|_| status == "VIA") {
                bare_vias = bare_vias.saturating_add(1);
                out.board.copper.push(CopperItem::Via {
                    protection: protections.remove(&key).unwrap_or_default(),
                    net: None,
                    at: Point {
                        x: f64::from_bits(x),
                        y: f64::from_bits(y),
                    },
                    diameter: d,
                    drill: d,
                    tented: [None; 2],
                    mask_expansion: [None; 2],
                    layers: Some(span),
                });
                continue;
            }
            let plated = status != "NONPLATED";
            if plated {
                bare_holes = bare_holes.saturating_add(1);
            }
            let layer = first_copper.ok_or_else(|| bad("hole without copper layer"))?;
            out.board.copper.push(CopperItem::Pad {
                number: None,
                net: None,
                inner: Vec::new(),
                layer,
                at: Point {
                    x: f64::from_bits(x),
                    y: f64::from_bits(y),
                },
                shape: PadShape::Round,
                size_x: d,
                size_y: d,
                bottom: None,
                rotation_deg: 0.0,
                hole: Some(Hole::Round { diameter: d }),
                plated,
                owner: None,
                tented: [None; 2],
                mask_expansion: [None; 2],
            });
        }
    }
    // A slot with no copper pad, as an unplated one is written, is a pad of its own size.
    for (position, s) in &slots {
        if slotted.contains(position) {
            continue;
        }
        let layer = first_copper.ok_or_else(|| bad("slot without copper layer"))?;
        out.board.copper.push(CopperItem::Pad {
            number: None,
            net: None,
            inner: Vec::new(),
            layer,
            at: s.at,
            shape: PadShape::Oval,
            size_x: s.length,
            size_y: s.width,
            bottom: None,
            rotation_deg: s.turn,
            hole: Some(s.hole(s.turn)),
            plated: s.plated,
            owner: None,
            tented: [None; 2],
            mask_expansion: [None; 2],
        });
    }
    for (count, message) in [
        (
            bare_holes,
            "plated hole(s) match no copper pad; each is a round pad of the hole's size",
        ),
        (
            bare_vias,
            "via hole(s) match no via pad; the ring of each is the hole's size",
        ),
    ] {
        if count > 0 {
            out.notes.push(Note {
                severity: Severity::Info,
                message: format!("{count} {message}"),
            });
        }
    }
    measure_expansion(out, &drawn);
    if sharp_corners > 0 {
        // KiCad rounds them: `k10-pad-kinds`, column E.
        out.notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{sharp_corners} pad(s) with cut corners have their other corners drawn \
                 sharp; the file does not say whether those are rounded"
            ),
        });
    }
    if unowned > 0 {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{unowned} copper pads without a PinRef belong to no part; \
                 their ownership is omitted"
            ),
        });
    }
    if !protections.is_empty() {
        losses.insert("unmatched via protection pads".into(), protections.len());
    }
    for (layer, count) in thin {
        let n = losses.entry(no_width(&out.board, layer)).or_default();
        *n = n.saturating_add(count);
    }
    for (kind, count) in losses {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{count} {kind} omitted"),
        });
    }
    // What is drawn on the mask besides pads, taken before the areas move to the openings.
    let reaches = mask_reaches(&out.board, |_| true);
    let mut silk = Vec::new();
    let mut sideless = 0usize;
    // Line patterns are kept by the place of their drawing.
    let mut kept_patterns = std::mem::take(&mut out.board.appearance.line_styles);
    for (index, g) in std::mem::take(&mut out.board.graphics)
        .into_iter()
        .enumerate()
    {
        match g {
            Graphic::Area {
                layer,
                contour,
                holes,
                ..
            } if out
                .board
                .layers
                .get(layer)
                .is_some_and(|l| l.kind == LayerKind::SolderMask) =>
            {
                if let Some(side) = out.board.layers.get(layer).and_then(|l| l.side) {
                    openings.push(layer);
                    out.board.mask_openings.push(MaskOpening {
                        side,
                        contour,
                        holes,
                    });
                } else {
                    sideless = sideless.saturating_add(1);
                }
            }
            g => {
                if let Some(style) = kept_patterns.remove(&index) {
                    out.board.appearance.line_styles.insert(silk.len(), style);
                }
                silk.push(g);
            }
        }
    }
    out.board.graphics = silk;
    if sideless > 0 {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{sideless} mask areas on a layer with no side omitted"),
        });
    }
    let has_mask = |side| {
        out.board
            .layers
            .iter()
            .any(|l| l.kind == LayerKind::SolderMask && l.side == Some(side))
    };
    let mask_sides = [(false, has_mask(Side::Top)), (true, has_mask(Side::Bottom))];
    let mut unknown = 0usize;
    for item in &mut out.board.copper {
        if let CopperItem::Via { at, tented, .. } = item {
            for (state, (bottom, present)) in tented.iter_mut().zip(mask_sides) {
                if !present {
                    unknown += 1;
                }
                *state = present.then(|| {
                    let (x, y) = (cell(at.x), cell(at.y));
                    !(-1..=1).any(|dx| {
                        (-1..=1).any(|dy| {
                            mask_centers
                                .range(
                                    (bottom, x + dx, y + dy, 0, 0)
                                        ..=(bottom, x + dx, y + dy, u64::MAX, u64::MAX),
                                )
                                .take(64)
                                .any(|(_, _, _, px, py)| {
                                    (f64::from_bits(*px) - at.x).hypot(f64::from_bits(*py) - at.y)
                                        <= 0.001
                                })
                        })
                    })
                });
            }
        }
    }
    if unknown > 0 {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{unknown} via tenting sides unavailable without a solder-mask layer"),
        });
    }
    unsay(out, &reaches);
    Ok(openings)
}

/// Takes back what is said of the tenting of vias that something drawn on the mask may open.
pub(super) fn unsay(out: &mut ReadOutcome, reaches: &[MaskReach]) {
    let unsaid = unsay_tenting(&mut out.board.copper, reaches, MAX_MASK_REACH_TESTS);
    if unsaid > 0 {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "{unsaid} via tenting side(s) omitted: a drawn area or line on the solder mask may \
                 lie over the via"
            ),
        });
    }
}

/// The boxes around the areas and strokes drawn on the solder mask, on the layers that `counts` takes.
pub(super) fn mask_reaches(
    board: &board_model::Board,
    counts: impl Fn(usize) -> bool,
) -> Vec<MaskReach> {
    let mut reaches = Vec::new();
    for graphic in &board.graphics {
        let layer = match graphic {
            Graphic::Area { layer, .. }
            | Graphic::Path { layer, .. }
            | Graphic::Line { layer, .. }
            | Graphic::Arc { layer, .. } => *layer,
        };
        let Some(side) = board
            .layers
            .get(layer)
            .filter(|l| l.kind == LayerKind::SolderMask && counts(layer))
            .and_then(|l| l.side)
        else {
            continue;
        };
        let mut add = |segments: &[Segment], half: f64| {
            reaches.extend(MaskReach::of(side, segments, half));
        };
        match graphic {
            Graphic::Area { contour, .. } => add(&contour.segments, 0.0),
            Graphic::Path { contour, width, .. } => {
                for segment in &contour.segments {
                    add(std::slice::from_ref(segment), width / 2.0);
                }
            }
            Graphic::Line {
                from, to, width, ..
            } => add(
                &[Segment::Line {
                    from: *from,
                    to: *to,
                }],
                width / 2.0,
            ),
            Graphic::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                width,
                ..
            } => add(
                &[Segment::Arc {
                    center: *center,
                    radius: *radius,
                    start_deg: *start_deg,
                    end_deg: *end_deg,
                    clockwise: false,
                }],
                width / 2.0,
            ),
        }
    }
    reaches
}

/// Validate even references in geometry that is not emitted. Definitions and uses
/// are collected separately so XML order cannot change reference validity.
fn validate_references(bytes: &[u8]) -> Result<(), ReadError> {
    type Key = (String, String);
    let mut definitions = BTreeSet::<Key>::new();
    let mut uses = Vec::<(Key, Option<Key>)>::new();
    let mut owner: Option<Key> = None;
    let mut names = Budget::new(MAX_ENTRY_NAME_BYTES, "dictionary reference name limit");
    let mut r = Reader::from_reader(bytes);
    loop {
        let event = r.read_event().map_err(bad)?;
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(e) | Event::Empty(e) => {
                let a = attrs(&e, r.decoder())?;
                let name = e.name();
                let definition = match name.as_ref() {
                    b"EntryStandard" => Some(("standard", "id")),
                    b"EntryUser" => Some(("user", "id")),
                    b"PadStackDef" => Some(("padstack", "name")),
                    b"Layer" => Some(("layer", "name")),
                    _ => None,
                };
                if let Some((space, attr)) = definition {
                    let key = (space.to_string(), get(&a, attr)?.to_string());
                    if definitions.len() >= 300_000 || !definitions.insert(key.clone()) {
                        return Err(bad(format!("duplicate or excessive {space} id {}", key.1)));
                    }
                    if space == "standard" || space == "user" {
                        owner = if empty { None } else { Some(key) };
                    }
                }
                for (attr, space) in [
                    ("padstackDefRef", "padstack"),
                    ("layerRef", "layer"),
                    ("fromLayer", "layer"),
                    ("toLayer", "layer"),
                ] {
                    if let Some(id) = a.get(attr) {
                        uses.push(((space.into(), id.clone()), None));
                    }
                }
                let space = match name.as_ref() {
                    b"StandardPrimitiveRef" => Some("standard"),
                    b"UserPrimitiveRef" => Some("user"),
                    b"LayerRef" => Some("layer"),
                    _ => None,
                };
                if let Some(space) = space {
                    let attr = if space == "layer" { "name" } else { "id" };
                    names.spend(owner.as_ref().map_or(0, |(_, id)| id.len()))?;
                    uses.push(((space.into(), get(&a, attr)?.into()), owner.clone()));
                }
                if uses.len() > 1_000_000 {
                    return Err(bad("reference limit"));
                }
            }
            Event::End(e) if matches!(e.name().as_ref(), b"EntryStandard" | b"EntryUser") => {
                owner = None
            }
            Event::Eof => break,
            _ => (),
        }
    }
    let mut pending = BTreeMap::<Key, usize>::new();
    let mut dependents = BTreeMap::<Key, Vec<Key>>::new();
    for (target, source) in uses {
        if !definitions.contains(&target) {
            return Err(bad(format!("unresolved {} id {}", target.0, target.1)));
        }
        if let Some(source) = source {
            *pending.entry(source.clone()).or_default() += 1;
            dependents.entry(target).or_default().push(source);
        }
    }
    let mut ready: Vec<_> = definitions
        .into_iter()
        .filter(|k| !pending.contains_key(k))
        .collect();
    while let Some(key) = ready.pop() {
        if let Some(children) = dependents.remove(&key) {
            for child in children {
                if let Some(count) = pending.get_mut(&child) {
                    *count -= 1;
                    if *count == 0 {
                        pending.remove(&child);
                        ready.push(child);
                    }
                }
            }
        }
    }
    if let Some((key, _)) = pending.first_key_value() {
        return Err(bad(format!("primitive reference cycle at {}", key.1)));
    }
    Ok(())
}

/// Counts a line or fill that a turn applies to: they are read at the positions written, unturned.
fn lose_turn(turn: f64, losses: &mut BTreeMap<String, usize>) {
    if turn != 0.0 {
        *losses
            .entry("turns of drawn lines and fills".into())
            .or_default() += 1;
    }
}

/// The pattern of a line that is not solid, for a read that keeps a `design`. KiCad 10.0.9 writes its
/// dashed, dotted, dash-dot, and dash-dot-dot lines so, and nothing for a solid one (`line-styles`).
fn pattern_of(
    desc: &Attrs,
    design: bool,
    losses: &mut BTreeMap<String, usize>,
) -> Option<LineStyle> {
    match desc.get("lineProperty").filter(|_| design)?.as_str() {
        "DASHED" => Some(LineStyle::Dashed),
        "DOTTED" => Some(LineStyle::Dotted),
        "CENTER" => Some(LineStyle::DashDot),
        "PHANTOM" => Some(LineStyle::DashDotDot),
        other => {
            lose(
                losses,
                false,
                &format!("line patterns ({other}) of lines drawn solid"),
            );
            None
        }
    }
}

/// Gives the drawing that was added last its line pattern.
fn keep_pattern(out: &mut ReadOutcome, pattern: Option<LineStyle>) {
    if let Some((last, pattern)) = out.board.graphics.len().checked_sub(1).zip(pattern) {
        out.board.appearance.line_styles.insert(last, pattern);
    }
}

/// The center of a curved step from `from` to `to`, and whether it turns clockwise. `None` when that is
/// not stated, or when the two ends do not lie on one circle about it.
pub(super) fn curve_of(a: &Attrs, from: Point, to: Point) -> Option<(Point, bool)> {
    let center = point(a, "centerX", "centerY").ok()?;
    let clockwise = match a.get("clockwise")?.as_str() {
        "true" => true,
        "false" => false,
        _ => return None,
    };
    let radius = |p: Point| (p.x - center.x).hypot(p.y - center.y);
    let (start, end) = (radius(from), radius(to));
    (start > 0.0 && (start - end).abs() < 0.001).then_some((center, clockwise))
}

/// The lines from point to point, and the arc where `curves` has one for the point it ends at.
pub(super) fn joined(points: &[Point], curves: &BTreeMap<usize, (Point, bool)>) -> Contour {
    let angle = |p: Point, center: Point| (p.y - center.y).atan2(p.x - center.x).to_degrees();
    Contour {
        segments: points
            .windows(2)
            .enumerate()
            .filter_map(|(i, w)| {
                let (from, to) = (*w.first()?, *w.get(1)?);
                Some(match curves.get(&i.saturating_add(1)) {
                    Some((center, clockwise)) => Segment::Arc {
                        center: *center,
                        radius: (from.x - center.x).hypot(from.y - center.y),
                        start_deg: angle(from, *center),
                        end_deg: angle(to, *center),
                        clockwise: *clockwise,
                    },
                    None => Segment::Line { from, to },
                })
            })
            .collect(),
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_line(
    kind: &str,
    a: &Attrs,
    width: f64,
    layer: usize,
    owner: Option<String>,
    net: Option<String>,
    out: &mut ReadOutcome,
) -> bool {
    let (Ok(from), Ok(to)) = (point(a, "startX", "startY"), point(a, "endX", "endY")) else {
        return false;
    };
    let copper = out
        .board
        .layers
        .get(layer)
        .is_some_and(|l| l.kind == LayerKind::Copper);
    if kind == "Line" {
        if copper {
            out.board.copper.push(CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            });
        } else {
            out.board.graphics.push(Graphic::Line {
                layer,
                from,
                to,
                width,
                owner,
            });
        }
    } else {
        let Some((center, clockwise)) = point(a, "centerX", "centerY").ok().zip(a.get("clockwise"))
        else {
            return false;
        };
        let radius = (from.x - center.x).hypot(from.y - center.y);
        let mut start_deg = (from.y - center.y).atan2(from.x - center.x).to_degrees();
        let mut end_deg = (to.y - center.y).atan2(to.x - center.x).to_degrees();
        if clockwise == "true" {
            std::mem::swap(&mut start_deg, &mut end_deg);
        }
        if copper {
            out.board.copper.push(CopperItem::TrackArc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                net,
            });
        } else {
            out.board.graphics.push(Graphic::Arc {
                layer,
                center,
                radius,
                start_deg,
                end_deg,
                width,
                owner,
            });
        }
    }
    true
}

fn pad_outline(shape: PadShape, x: f64, y: f64, at: Point, turn: f64) -> Contour {
    let r = match shape {
        PadShape::Round | PadShape::Oval => x.min(y) / 2.0,
        PadShape::Rectangle => 0.0,
        PadShape::RoundedRectangle { radius_ratio } => x.min(y) * radius_ratio,
    };
    let (sin, cos) = turn.to_radians().sin_cos();
    let place = |x: f64, y: f64| Point {
        x: at.x + x * cos - y * sin,
        y: at.y + x * sin + y * cos,
    };
    let (hx, hy) = (x / 2.0, y / 2.0);
    let mut segments = Vec::new();
    for (cx, cy, start) in [
        (hx - r, hy - r, 0.0),
        (-hx + r, hy - r, 90.0),
        (-hx + r, -hy + r, 180.0),
        (hx - r, -hy + r, 270.0),
    ] {
        let (s, c) = f64::to_radians(start).sin_cos();
        let from = place(cx + r * c, cy + r * s);
        let to = place(cx - r * s, cy + r * c);
        if r > 0.0 {
            segments.push(Segment::Arc {
                center: place(cx, cy),
                radius: r,
                start_deg: start + turn,
                end_deg: start + turn + 90.0,
                clockwise: false,
            });
        }
        // The next corner starts at the end of this straight side.
        let next = match start as u16 {
            0 => place(-hx + r, hy),
            90 => place(-hx, -hy + r),
            180 => place(hx - r, -hy),
            _ => place(hx, hy - r),
        };
        let end = if r > 0.0 { to } else { from };
        if (end.x - next.x).hypot(end.y - next.y) > 1e-12 {
            segments.push(Segment::Line {
                from: end,
                to: next,
            });
        }
    }
    Contour { segments }
}

/// Sets the board's mask expansion when every drawn opening that sits on a pad or via of the
/// same shape and center is larger than that copper by one amount on every side. The openings
/// stay explicit; without the rule the overlay would grow each pad by its default expansion on
/// top of the opening already drawn.
fn measure_expansion(out: &mut ReadOutcome, drawn: &[(Side, Point, PadShape, f64, f64, f64)]) {
    const TOLERANCE: f64 = 0.001;
    type Under = (Point, PadShape, f64, f64, f64);
    let mut unders = BTreeMap::<(bool, i64, i64), Vec<Under>>::new();
    for item in &out.board.copper {
        let (layer, at, under) = match item {
            CopperItem::Pad {
                layer,
                at,
                shape,
                size_x,
                size_y,
                rotation_deg,
                ..
            } => (
                Some(*layer),
                *at,
                (*at, *shape, *size_x, *size_y, *rotation_deg),
            ),
            CopperItem::Via { at, diameter, .. } => {
                (None, *at, (*at, PadShape::Round, *diameter, *diameter, 0.0))
            }
            _ => continue,
        };
        let sides: Vec<Side> = match layer {
            Some(l) => out
                .board
                .layers
                .get(l)
                .and_then(|l| l.side)
                .into_iter()
                .collect(),
            None => vec![Side::Top, Side::Bottom],
        };
        for side in sides {
            let list = unders
                .entry((side == Side::Bottom, cell(at.x), cell(at.y)))
                .or_default();
            if list.len() < 64 {
                list.push(under);
            }
        }
    }
    let (mut least, mut most, mut matched) = (f64::INFINITY, f64::NEG_INFINITY, 0usize);
    for &(side, at, shape, ox, oy, turn) in drawn {
        let (bx, by) = (cell(at.x), cell(at.y));
        let mut found = None;
        'cells: for dx in -1..=1 {
            for dy in -1..=1 {
                let key = (
                    side == Side::Bottom,
                    bx.saturating_add(dx),
                    by.saturating_add(dy),
                );
                for &(uat, ushape, ux, uy, uturn) in unders.get(&key).into_iter().flatten() {
                    let apart = (uat.x - at.x).hypot(uat.y - at.y);
                    if ushape != shape || apart > TOLERANCE {
                        continue;
                    }
                    let (mut w, mut h) = (ox, oy);
                    if shape != PadShape::Round {
                        let diff = (turn - uturn).rem_euclid(180.0);
                        if (diff - 90.0).abs() < 1e-6 {
                            std::mem::swap(&mut w, &mut h);
                        } else if diff > 1e-6 && (180.0 - diff) > 1e-6 {
                            continue;
                        }
                    }
                    let (ex, ey) = (w - ux, h - uy);
                    if (ex - ey).abs() <= TOLERANCE {
                        found = Some(ex / 2.0);
                        break 'cells;
                    }
                }
            }
        }
        if let Some(e) = found {
            matched += 1;
            least = least.min(e);
            most = most.max(e);
        }
    }
    if matched > 0 && (most - least).abs() <= TOLERANCE && least >= -TOLERANCE {
        out.board.solder_mask_expansion = Some(least.max(0.0));
    }
}

fn cell(value: f64) -> i64 {
    (value / 0.001).floor() as i64
}

/// A copy of a dictionary polygon turned by `turn` degrees and moved to `at`; its segments are spent
/// from `copied`.
fn placed(
    contour: &Contour,
    at: Point,
    turn: f64,
    copied: &mut Budget,
) -> Result<Contour, ReadError> {
    copied.spend(contour.segments.len())?;
    let mut contour = contour.clone();
    move_contour(&mut contour, at, turn);
    Ok(contour)
}

fn move_contour(contour: &mut Contour, at: Point, turn: f64) {
    let (sin, cos) = turn.to_radians().sin_cos();
    let place = |p: Point| Point {
        x: at.x + p.x * cos - p.y * sin,
        y: at.y + p.x * sin + p.y * cos,
    };
    for segment in &mut contour.segments {
        match segment {
            Segment::Line { from, to } => {
                *from = place(*from);
                *to = place(*to);
            }
            Segment::Arc {
                center,
                start_deg,
                end_deg,
                ..
            } => {
                *center = place(*center);
                *start_deg += turn;
                *end_deg += turn;
            }
        }
    }
}

/// The copper and holes of one filled area: its first outline, less the cutouts after it. `None`
/// when an outline cannot be used; a limit on work is an error.
#[allow(clippy::type_complexity)]
fn pour_pieces(outlines: &[Vec<Point>]) -> Result<Option<Vec<(Contour, Vec<Contour>)>>, ReadError> {
    let Ok(mut cs) = outlines
        .iter()
        .map(|p| polygon(p))
        .collect::<Result<Vec<_>, _>>()
    else {
        return Ok(None);
    };
    if cs.is_empty() {
        return Ok(Some(Vec::new()));
    }
    let contour = cs.remove(0);
    let Some(mut pieces) = split_pour(&contour)? else {
        return Ok(None);
    };
    let mut cutout_tests = 0usize;
    for hole in cs {
        let Some(Segment::Line { from: sample, .. }) = hole.segments.first() else {
            return Ok(None);
        };
        let sample = *sample;
        let mut target = None;
        for (i, (outer, _)) in pieces.iter().enumerate() {
            cutout_tests = cutout_tests.saturating_add(outer.segments.len());
            if cutout_tests > 40_000_000 {
                return Err(bad("pour cutout containment limit"));
            }
            if contains(outer, sample) {
                target = Some(i);
                break;
            }
        }
        let Some(piece) = target.and_then(|i| pieces.get_mut(i)) else {
            return Ok(None);
        };
        piece.1.push(hole);
    }
    Ok(Some(pieces))
}

/// Split repeated-vertex bridges observed in k10-one-zone.xml into copper and holes.
/// Export coordinates have six decimal places; use that grid without merging nearby corners.
#[allow(clippy::type_complexity)]
fn split_pour(contour: &Contour) -> Result<Option<Vec<(Contour, Vec<Contour>)>>, ReadError> {
    let key = |p: Point| ((p.x * 1e6).round() as i64, (p.y * 1e6).round() as i64);
    let mut stack = Vec::<Point>::new();
    let mut positions = BTreeMap::new();
    let mut loops = Vec::new();
    let Some(Segment::Line { from: first, .. }) = contour.segments.first() else {
        return Ok(None);
    };
    let first = *first;
    for p in contour
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Line { from, .. } => Some(*from),
            _ => None,
        })
        .chain(std::iter::once(first))
    {
        let k = key(p);
        if let Some(pos) = positions.get(&k).copied() {
            let tail: Vec<Point> = stack.drain(pos + 1..).collect();
            for q in &tail {
                positions.remove(&key(*q));
            }
            let mut ring: Vec<Point> = stack.get(pos).copied().into_iter().collect();
            ring.extend(tail);
            if ring.len() >= 3 {
                ring.push(p);
                let c = polygon(&ring)?;
                let area = pour_area(&c);
                if area.abs() > 1e-9 {
                    loops.push((c, area));
                }
                if loops.len() > 4096 {
                    return Err(bad("pour loop limit"));
                }
            }
        } else {
            positions.insert(k, stack.len());
            stack.push(p);
        }
    }
    let Some(largest) = loops
        .iter()
        .map(|(_, a)| *a)
        .max_by(|a, b| a.abs().total_cmp(&b.abs()))
    else {
        return Ok(None);
    };
    loops.sort_by(|a, b| a.1.abs().total_cmp(&b.1.abs()));
    let (outer, holes): (Vec<_>, Vec<_>) = loops
        .into_iter()
        .partition(|(_, a)| (*a > 0.0) == (largest > 0.0));
    let mut pieces: Vec<_> = outer.into_iter().map(|(c, _)| (c, Vec::new())).collect();
    let mut tests = 0usize;
    for (hole, _) in holes {
        let Some(Segment::Line { from: p, .. }) = hole.segments.first() else {
            return Ok(None);
        };
        let p = *p;
        let mut target = None;
        for (i, (outer, _)) in pieces.iter().enumerate() {
            tests = tests.saturating_add(outer.segments.len());
            if tests > 40_000_000 {
                return Err(bad("pour containment limit"));
            }
            if contains(outer, p) {
                target = Some(i);
                break;
            }
        }
        let Some(piece) = target.and_then(|i| pieces.get_mut(i)) else {
            return Ok(None);
        };
        piece.1.push(hole);
    }
    Ok(Some(pieces))
}

fn pour_area(c: &Contour) -> f64 {
    c.segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, to } => (from.x * to.y - to.x * from.y) * 0.5,
            _ => 0.0,
        })
        .sum()
}

#[cfg(test)]
mod pour_tests {
    use super::*;

    #[test]
    fn bridged_hole_and_second_island_keep_area() {
        // Geometry-only probe: a 10 x 10 square, a 2 x 2 hole, and a 2 x 2 island.
        let points: Vec<_> = [
            (0., 0.),
            (10., 0.),
            (10., 10.),
            (0., 10.),
            (0., 0.),
            (2., 2.),
            (2., 4.),
            (4., 4.),
            (4., 2.),
            (2., 2.),
            (0., 0.),
            (20., 0.),
            (22., 0.),
            (22., 2.),
            (20., 2.),
            (20., 0.),
            (0., 0.),
        ]
        .into_iter()
        .map(|(x, y)| Point { x, y })
        .collect();
        let pieces = split_pour(&polygon(&points).unwrap()).unwrap().unwrap();
        assert_eq!(pieces.len(), 2);
        assert_eq!(pieces.iter().map(|(_, h)| h.len()).sum::<usize>(), 1);
        let area: f64 = pieces
            .iter()
            .map(|(c, h)| pour_area(c).abs() - h.iter().map(|c| pour_area(c).abs()).sum::<f64>())
            .sum();
        assert!((area - 100.).abs() < 0.001);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_generated_name_is_not_a_pad_number() {
        assert_eq!(pin_name("1"), Some("1".to_string()));
        assert_eq!(pin_name("NPTH"), Some("NPTH".to_string()));
        assert_eq!(pin_name("NPTH0"), None);
    }

    #[test]
    fn copies_of_a_polygon_stop_at_their_limit() {
        let points = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.0, 0.0)];
        let shape = polygon(&points.map(|(x, y)| Point { x, y })).unwrap();
        let mut copied = Budget::new(7, "limit");
        let at = Point { x: 10.0, y: 20.0 };
        let copy = placed(&shape, at, 90.0, &mut copied).unwrap();
        // The corner (1, 0) turns to (0, 1) and moves to (10, 21).
        assert!(copy
            .segments
            .iter()
            .any(|s| matches!(s, Segment::Line { from, .. }
            if (from.x - 10.0).abs() < 0.001 && (from.y - 21.0).abs() < 0.001)));
        assert!(placed(&shape, at, 0.0, &mut copied).is_ok());
        assert!(placed(&shape, at, 0.0, &mut copied).is_err());
    }
}
