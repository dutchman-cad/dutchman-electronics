//! Copper: the `features` file of each signal layer (tracks, arcs, pads, saved pour fill) and the
//! net names of `eda/data`. See docs/odbpp/format-notes.md for what each record and symbol means
//! and the export it was read in.
//!
//! A pad that the file marks as a via's (`.pad_usage` of 1) is not drawn: the via, with its drill
//! and span, comes from the drill layers, which take the ring diameter from the round via pads
//! handed back as [`Vias`].
use super::*;
use board_model::{Contour, CopperItem, LayerCounts, LayerKind, PadShape, Point, Segment};
use outline::number;

/// The most feature records, surface points and surface contours of one layer we read.
const MAX_RECORDS: usize = 1_000_000;
const MAX_POINTS: usize = 1_000_000;
const MAX_CONTOURS: usize = 10_000;
/// The most symbols and attribute names of one layer.
const MAX_SYMBOLS: usize = 4096;
/// The most net-to-feature entries and net names of `eda/data`.
const MAX_NET_FEATURES: usize = 2_000_000;
/// The most island edges tested while the surface holes of one layer look for their islands: a
/// plane of 100,000 edges with 10,000 holes.
const MAX_HOLE_TESTS: usize = 1_000_000_000;
/// The largest symbol size we accept, in mm.
const MAX_SIZE: f64 = 100.0;
/// Points closer than this, in mm, are the same point; a circle's two ends this close are
/// equally far from its center.
const TOLERANCE: f64 = 0.001;
/// Names of unknown symbols shown in a note.
const SHOWN_SYMBOLS: usize = 5;
/// `.pad_usage` of a pad of a component, and of a via.
const USAGE_PART: i64 = 0;
const USAGE_VIA: i64 = 1;

/// A symbol of the table at the top of a features file, with its sizes in mm.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Symbol {
    /// `r<diameter>`.
    Round(f64),
    /// `rect<width>x<height>`.
    Rect(f64, f64),
    /// `rect<width>x<height>xr<radius>`: rounded corners; the last number is the radius over
    /// the shorter side.
    Rounded(f64, f64, f64),
    /// `oval<width>x<height>`.
    Oval(f64, f64),
    /// `donut_r<outer>x<inner>`: a ring, read only on silkscreen layers.
    Donut(f64, f64),
}

/// The meaning of a symbol name in a file of these units; `None` for any other name.
fn symbol(name: &str, units: Units) -> Option<Symbol> {
    let size = |text: &str| symbol_size(text, units);
    let pair = |rest: &str| -> Option<(f64, f64)> {
        let (w, h) = rest.split_once('x')?;
        Some((size(w)?, size(h)?))
    };
    if let Some(rest) = name.strip_prefix("rect") {
        let Some((sides, radius)) = rest.split_once("xr") else {
            return pair(rest).map(|(w, h)| Symbol::Rect(w, h));
        };
        let ((w, h), radius) = (pair(sides)?, size(radius)?);
        let ratio = radius / w.min(h);
        (ratio <= 0.5 + 1e-9).then(|| Symbol::Rounded(w, h, ratio.min(0.5)))
    } else if let Some(rest) = name.strip_prefix("oval") {
        pair(rest).map(|(w, h)| Symbol::Oval(w, h))
    } else {
        size(name.strip_prefix('r')?).map(Symbol::Round)
    }
}

/// One size in a symbol's name, in mm.
pub(super) fn symbol_size(text: &str, units: Units) -> Option<f64> {
    text.parse::<f64>()
        .ok()
        .map(|v| units.symbol(v))
        .filter(|v| v.is_finite() && *v > 0.0 && *v <= MAX_SIZE)
}

/// The meaning of a ring symbol, `donut_r<outer>x<inner>`; `None` for any other name or an inner
/// diameter that is not smaller than the outer one.
fn ring_symbol(name: &str, units: Units) -> Option<Symbol> {
    let size = |text: &str| symbol_size(text, units);
    let (outer, inner) = name.strip_prefix("donut_r")?.split_once('x')?;
    let (outer, inner) = (size(outer)?, size(inner)?);
    (inner < outer).then_some(Symbol::Donut(outer, inner))
}

/// One thing read from a layer, in file order.
#[derive(Debug)]
pub(super) enum Shape {
    Track {
        from: Point,
        to: Point,
        width: f64,
    },
    Arc {
        from: Point,
        to: Point,
        center: Point,
        width: f64,
    },
    Pad {
        at: Point,
        shape: PadShape,
        size_x: f64,
        size_y: f64,
        rotation_deg: f64,
    },
    Region {
        outer: Vec<Point>,
        holes: Vec<Vec<Point>>,
    },
    /// A ring pad: center and outer and inner diameters (only where rings are read).
    Ring {
        at: Point,
        outer: f64,
        inner: f64,
    },
}

/// What a layer's features file held that we read or left out.
#[derive(Debug, Default)]
pub(super) struct Layer {
    /// Each shape with the position of its record among the layer's feature records, counted from
    /// 0: the number `eda/data` names it by.
    pub(super) found: Vec<(usize, Shape)>,
    /// What the file holds, by kind of record, whether or not we read it.
    pub counts: LayerCounts,
    pub(super) lost: BTreeMap<&'static str, usize>,
    pub(super) symbols: BTreeSet<String>,
    /// The texts of the file's attribute text table (`&<n> <text>`), by number.
    pub(super) strings: BTreeMap<usize, String>,
    /// The record positions that carry the `.string` attribute, with the number of the text
    /// they name.
    pub(super) text_of: BTreeMap<usize, usize>,
    /// Pads not marked `.smd`.
    unmarked: usize,
    /// The round pads marked as a via's, with their diameters.
    via_pads: Vec<(usize, Point, f64)>,
}

/// The via pads of every copper layer, for the drill layers to match their hits to.
#[derive(Debug, Default)]
pub(super) struct Vias {
    /// Every via pad the file holds, round or not.
    pub total: usize,
    /// The round ones: layer index, center, diameter, and net.
    pub round: Vec<(usize, Point, f64, Option<String>)>,
}

impl Layer {
    fn lose(&mut self, why: &'static str) {
        let n = self.lost.entry(why).or_default();
        *n = n.saturating_add(1);
    }
}

pub(super) const NEGATIVE: &str = "negative polarity, whose meaning is not established";
pub(super) const SYMBOL: &str = "a symbol that is not understood";
const DIRECTION: &str = "an arc whose direction is not `Y` or whose ends are not on its circle";
const ROTATION: &str = "a mirrored pad turned by an angle that is not a multiple of 90 degrees";
const ORIENT: &str = "a pad orientation other than 8 and 9";
const NUMBERS: &str = "numbers that could not be read";
const KIND: &str = "a record that is not understood";
const USAGE: &str = "a pad of a usage other than part and via";
const SURFACE: &str = "a surface that is open, has an arc, or an unknown record";
const HOLE: &str = "a surface hole inside no island";

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) < TOLERANCE
}

/// The value of attribute `index` in a record's trailing `;0=1,1=0` list: `Some(None)` for a
/// flag without a value (`;0=0,1`: attribute 1), `None` when the list does not name it.
fn attribute(words: &[&str], index: usize) -> Option<Option<i64>> {
    let at = words.iter().position(|w| w.starts_with(';'))?;
    let list = words
        .get(at..)?
        .iter()
        .map(|w| w.trim_start_matches(';'))
        .collect::<Vec<_>>()
        .join("");
    list.split(',').find_map(|item| {
        let (key, value) = match item.split_once('=') {
            Some((k, v)) => (k, Some(v)),
            None => (item, None),
        };
        (key.trim().parse::<usize>().ok()? == index).then(|| value.and_then(|v| v.parse().ok()))
    })
}

/// A contour's points with repeated points taken out, if they form a closed ring.
fn ring(points: &[Point]) -> Option<Vec<Point>> {
    let mut out: Vec<Point> = Vec::with_capacity(points.len());
    for p in points {
        if out.last().is_none_or(|q| q.x != p.x || q.y != p.y) {
            out.push(*p);
        }
    }
    let closed = out
        .first()
        .zip(out.last())
        .is_some_and(|(a, b)| near(*a, *b));
    (closed && out.len() >= 4).then_some(out)
}

/// Whether `p` lies inside the polygon `ring` (even-odd).
fn inside(p: Point, ring: &[Point]) -> bool {
    let mut inside = false;
    for pair in ring.windows(2) {
        let (Some(a), Some(b)) = (pair.first(), pair.get(1)) else {
            continue;
        };
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
            if p.x < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// A surface being read.
struct Surface {
    index: usize,
    positive: bool,
    ok: bool,
    done: Vec<(bool, Vec<Point>)>,
    current: Option<(bool, Vec<Point>)>,
}

/// The turn of a pad in our model, counter-clockwise in degrees, from the record's orientation
/// word and angle. With the orientation 8 the angle is clockwise (a top part turned 90 degrees
/// reads 270, one turned 30 reads 330), with 9 it is the board's; `None` for a 9 that is not a
/// multiple of 90 degrees, which none of our exports holds.
fn turned(orient: &str, angle: f64) -> Option<f64> {
    let quarter = angle / 90.0;
    if orient == "9" && (quarter - quarter.round()).abs() > 1e-6 {
        return None;
    }
    let a = angle.rem_euclid(360.0);
    Some(if orient == "9" {
        a
    } else {
        (360.0 - a).rem_euclid(360.0)
    })
}

/// Reads one copper layer's features file, in a job whose unit is `job`.
pub(super) fn parse(bytes: &[u8], job: Units) -> Result<Layer, ReadError> {
    parse_as(bytes, job, false, false)
}

/// Reads one layer's features file. Its unit is its own, or the job's when it states none. With
/// `rings`, a `donut_r<outer>x<inner>` pad is a ring. With `mask` a pad marked as a via's is an ordinary pad (a solder mask opens over a via like over any
/// pad) instead of being handed to the drill layers.
pub(super) fn parse_as(
    bytes: &[u8],
    job: Units,
    rings: bool,
    mask: bool,
) -> Result<Layer, ReadError> {
    let all = text_lines(bytes, MAX_FEATURE_BYTES, "a layer")?;
    let units = Units::of_file(&all, job, "a layer's features file")?;
    let point = |x: Option<&&str>, y: Option<&&str>| units.point(x?, y?);
    let mut out = Layer::default();
    let mut symbols: BTreeMap<usize, Option<Symbol>> = BTreeMap::new();
    let (mut usage_at, mut smd_at, mut string_at) = (None, None, None);
    let (mut records, mut points) = (0usize, 0usize);
    let mut surface: Option<Surface> = None;
    let mut tests = Budget::new(
        MAX_HOLE_TESTS,
        "a copper layer has too many surface holes for the size of its surfaces",
    );
    for line in all {
        if line.starts_with('#') || line.starts_with("UNITS=") {
            continue;
        }
        let mut words = line.split_whitespace();
        let Some(tag) = words.next() else { continue };
        let rest: Vec<&str> = words.collect();
        if let Some(n) = tag.strip_prefix('$') {
            if let (Ok(n), Some(name)) = (n.parse::<usize>(), rest.first()) {
                if symbols.len() >= MAX_SYMBOLS {
                    return Err(bad("a copper layer has too many symbols"));
                }
                let meaning = symbol(name, units)
                    .or_else(|| rings.then(|| ring_symbol(name, units)).flatten());
                if meaning.is_none() && out.symbols.len() < MAX_SYMBOLS {
                    out.symbols.insert((*name).chars().take(40).collect());
                }
                symbols.insert(n, meaning);
            }
            continue;
        }
        if let Some(n) = tag.strip_prefix('@') {
            if let (Ok(n), Some(name)) = (n.parse::<usize>(), rest.first()) {
                match *name {
                    ".pad_usage" => usage_at = Some(n),
                    ".smd" => smd_at = Some(n),
                    ".string" => string_at = Some(n),
                    _ => {}
                }
            }
            continue;
        }
        if let Some(n) = tag.strip_prefix('&') {
            if let Ok(n) = n.parse::<usize>() {
                if out.strings.len() >= MAX_SYMBOLS {
                    return Err(bad("a layer has too many attribute texts"));
                }
                let text = line.get(tag.len()..).unwrap_or("").trim();
                out.strings.insert(n, text.to_string());
            }
            continue;
        }
        if tag == "F" {
            continue;
        }
        if tag == "SE" {
            match surface.take() {
                Some(s) => finish_surface(s, &mut out, &mut tests)?,
                None => out.lose(SURFACE),
            }
            continue;
        }
        // Inside a surface only its own records are allowed.
        if let Some(s) = surface.as_mut() {
            match tag {
                "OB" => {
                    if s.done.len() >= MAX_CONTOURS {
                        return Err(bad("a copper surface has too many contours"));
                    }
                    // A contour inside a contour: the surface is counted and omitted.
                    if s.current.is_some() {
                        s.ok = false;
                    }
                    let island = rest.get(2).copied() == Some("I");
                    let hole = rest.get(2).copied() == Some("H");
                    match point(rest.first(), rest.get(1)).filter(|_| island || hole) {
                        Some(p) => s.current = Some((island, vec![p])),
                        None => {
                            s.ok = false;
                            s.current = Some((false, Vec::new()));
                        }
                    }
                }
                "OS" => {
                    points = points.saturating_add(1);
                    if points > MAX_POINTS {
                        return Err(bad("a copper layer has too many surface points"));
                    }
                    match (s.current.as_mut(), point(rest.first(), rest.get(1))) {
                        (Some((_, pts)), Some(p)) => pts.push(p),
                        _ => s.ok = false,
                    }
                }
                "OE" => match s.current.take() {
                    Some(c) => s.done.push(c),
                    None => s.ok = false,
                },
                _ => s.ok = false,
            }
            continue;
        }
        if matches!(tag, "OB" | "OS" | "OE") {
            out.lose(SURFACE);
            continue;
        }
        let index = records;
        records = records.saturating_add(1);
        if records > MAX_RECORDS {
            return Err(bad("a copper layer has too many records"));
        }
        if let Some(Some(text)) = string_at.and_then(|a| attribute(&rest, a)) {
            if let Ok(text) = usize::try_from(text) {
                out.text_of.insert(index, text);
            }
        }
        let num = |i: usize| rest.get(i).copied().and_then(number);
        let positive = |i: usize| rest.get(i).copied() == Some("P");
        let named = |i: usize| -> Option<Option<Symbol>> {
            let at = rest.get(i)?.parse::<usize>().ok()?;
            symbols.get(&at).copied()
        };
        match tag {
            "S" => {
                out.counts.areas = out.counts.areas.saturating_add(1);
                surface = Some(Surface {
                    index,
                    positive: positive(0),
                    ok: positive(0) || rest.first().copied() == Some("N"),
                    done: Vec::new(),
                    current: None,
                });
            }
            "L" => {
                out.counts.lines = out.counts.lines.saturating_add(1);
                let ends = point(rest.first(), rest.get(1)).zip(point(rest.get(2), rest.get(3)));
                match (ends, named(4)) {
                    _ if !positive(5) => out.lose(NEGATIVE),
                    (Some((from, to)), Some(Some(Symbol::Round(width)))) => {
                        out.found.push((index, Shape::Track { from, to, width }));
                    }
                    (Some(_), Some(_)) => out.lose(SYMBOL),
                    _ => out.lose(NUMBERS),
                }
            }
            "A" => {
                out.counts.arcs = out.counts.arcs.saturating_add(1);
                let ends = point(rest.first(), rest.get(1)).zip(point(rest.get(2), rest.get(3)));
                let center = point(rest.get(4), rest.get(5));
                match (ends.zip(center), named(6)) {
                    _ if !positive(7) => out.lose(NEGATIVE),
                    (Some(((from, to), center)), Some(Some(Symbol::Round(width)))) => {
                        let radius = (from.x - center.x).hypot(from.y - center.y);
                        let end_radius = (to.x - center.x).hypot(to.y - center.y);
                        // `Y` is clockwise (format notes); `N` is in none of our exports.
                        if rest.get(9).copied() == Some("Y")
                            && radius > TOLERANCE
                            && (radius - end_radius).abs() < TOLERANCE
                            && !near(from, to)
                        {
                            out.found.push((
                                index,
                                Shape::Arc {
                                    from,
                                    to,
                                    center,
                                    width,
                                },
                            ));
                        } else {
                            out.lose(DIRECTION);
                        }
                    }
                    (Some(_), Some(_)) => out.lose(SYMBOL),
                    _ => out.lose(NUMBERS),
                }
            }
            "P" => {
                let words: Vec<&str> = rest.clone();
                let usage = usage_at
                    .and_then(|a| attribute(&words, a))
                    .map(|v| v.unwrap_or(-1));
                let via = usage == Some(USAGE_VIA);
                let usage = if mask && via { Some(USAGE_PART) } else { usage };
                let marked_smd = smd_at.is_some_and(|a| attribute(&words, a).is_some());
                let at = point(rest.first(), rest.get(1));
                if via {
                    out.counts.vias = out.counts.vias.saturating_add(1);
                } else {
                    out.counts.pads = out.counts.pads.saturating_add(1);
                }
                if !positive(3) {
                    out.lose(NEGATIVE);
                } else if usage == Some(USAGE_VIA) {
                    // The via comes with the drill layers; a round pad gives its ring.
                    if let (Some(at), Some(Some(Symbol::Round(d)))) = (at, named(2)) {
                        out.via_pads.push((index, at, d));
                    }
                } else if usage.is_some_and(|u| u != USAGE_PART) {
                    out.lose(USAGE);
                } else if let (Some(at), Some(Some(Symbol::Donut(outer, inner)))) = (at, named(2)) {
                    out.found.push((index, Shape::Ring { at, outer, inner }));
                } else if let (Some(at), Some(meaning), Some(angle)) = (at, named(2), num(6)) {
                    let orient = rest.get(5).copied().unwrap_or("");
                    let pad = match meaning {
                        _ if orient != "8" && orient != "9" => Err(ORIENT),
                        Some(Symbol::Round(d)) => Ok((PadShape::Round, d, d, 0.0)),
                        Some(Symbol::Rect(w, h)) => turned(orient, angle)
                            .map(|r| (PadShape::Rectangle, w, h, r))
                            .ok_or(ROTATION),
                        Some(Symbol::Rounded(w, h, radius_ratio)) => turned(orient, angle)
                            .map(|r| (PadShape::RoundedRectangle { radius_ratio }, w, h, r))
                            .ok_or(ROTATION),
                        Some(Symbol::Oval(w, h)) => turned(orient, angle)
                            .map(|r| (PadShape::Oval, w, h, r))
                            .ok_or(ROTATION),
                        Some(Symbol::Donut(..)) | None => Err(SYMBOL),
                    };
                    match pad {
                        Ok((shape, size_x, size_y, rotation_deg)) => {
                            if !marked_smd {
                                out.unmarked = out.unmarked.saturating_add(1);
                            }
                            out.found.push((
                                index,
                                Shape::Pad {
                                    at,
                                    shape,
                                    size_x,
                                    size_y,
                                    rotation_deg,
                                },
                            ));
                        }
                        Err(why) => out.lose(why),
                    }
                } else if at.is_some() && named(2).is_some() && num(6).is_some() {
                    out.lose(SYMBOL);
                } else {
                    out.lose(NUMBERS);
                }
            }
            _ => out.lose(KIND),
        }
    }
    if surface.is_some() {
        return Err(bad("a copper surface is not closed"));
    }
    Ok(out)
}

/// The lowest and highest coordinates of a contour's points.
fn bounds(points: &[Point]) -> (Point, Point) {
    let mut lo = Point {
        x: f64::INFINITY,
        y: f64::INFINITY,
    };
    let mut hi = Point {
        x: f64::NEG_INFINITY,
        y: f64::NEG_INFINITY,
    };
    for p in points {
        lo = Point {
            x: lo.x.min(p.x),
            y: lo.y.min(p.y),
        };
        hi = Point {
            x: hi.x.max(p.x),
            y: hi.y.max(p.y),
        };
    }
    (lo, hi)
}

/// Turns a finished surface into regions: each island with the holes that lie inside it. Each island
/// edge tested spends one of `tests`.
fn finish_surface(s: Surface, out: &mut Layer, tests: &mut Budget) -> Result<(), ReadError> {
    if !s.positive && s.ok {
        out.lose(NEGATIVE);
        return Ok(());
    }
    if !s.ok || s.current.is_some() {
        out.lose(SURFACE);
        return Ok(());
    }
    let mut islands = Vec::new();
    let mut holes = Vec::new();
    for (island, pts) in &s.done {
        match ring(pts) {
            Some(r) if *island => islands.push((r, Vec::new())),
            Some(r) => holes.push(r),
            None => {
                out.lose(SURFACE);
                return Ok(());
            }
        }
    }
    if islands.is_empty() {
        out.lose(SURFACE);
        return Ok(());
    }
    let boxes: Vec<(Point, Point)> = islands.iter().map(|(outer, _)| bounds(outer)).collect();
    for hole in holes {
        let mut owner = None;
        if let Some(p) = hole.first() {
            for (i, ((outer, _), (lo, hi))) in islands.iter().zip(&boxes).enumerate() {
                tests.spend(1)?;
                if p.x < lo.x || p.x > hi.x || p.y < lo.y || p.y > hi.y {
                    continue;
                }
                tests.spend(outer.len())?;
                if inside(*p, outer) {
                    owner = Some(i);
                    break;
                }
            }
        }
        match owner.and_then(|i| islands.get_mut(i)) {
            Some((_, inner)) => inner.push(hole),
            None => out.lose(HOLE),
        }
    }
    for (outer, holes) in islands {
        out.found.push((s.index, Shape::Region { outer, holes }));
    }
    Ok(())
}

/// Net names from `eda/data`: which net each feature of each layer belongs to.
#[derive(Debug, Default)]
pub(super) struct Nets {
    /// The layers the file lists, in its order (lower-case folder names).
    layers: Vec<String>,
    names: Vec<String>,
    by_feature: BTreeMap<(usize, usize), usize>,
    /// The features listed under `NET $NONE$`: the file says they are on no net.
    none: BTreeSet<(usize, usize)>,
}

impl Nets {
    /// The place of a layer in the file's list. Look it up once for a layer, not for each feature.
    fn layer(&self, folder: &str) -> Option<usize> {
        self.layers.iter().position(|l| l == folder)
    }

    /// The net of a feature of the layer at `layer`; its name's bytes are spent from `names`.
    fn of(
        &self,
        layer: Option<usize>,
        feature: usize,
        names: &mut Budget,
    ) -> Result<Option<String>, ReadError> {
        layer
            .and_then(|at| self.by_feature.get(&(at, feature)))
            .and_then(|net| self.names.get(*net))
            .map(|name| names.copy(name))
            .transpose()
    }

    /// Whether the file says which net this feature is on, or that it is on none.
    fn states(&self, layer: Option<usize>, feature: usize) -> bool {
        layer.is_some_and(|at| {
            self.by_feature.contains_key(&(at, feature)) || self.none.contains(&(at, feature))
        })
    }
}

/// Reads the `LYR`, `NET` and `FID C` lines of `eda/data`. A net named `$NONE$` is no net.
pub(super) fn parse_nets(bytes: &[u8]) -> Result<Nets, ReadError> {
    let all = text_lines(bytes, MAX_FEATURE_BYTES, "eda/data")?;
    let mut nets = Nets::default();
    let mut current: Option<usize> = None;
    let mut on_none = false;
    for line in all {
        if line.starts_with('#') {
            continue;
        }
        let mut words = line.split_whitespace();
        match words.next() {
            Some("LYR") => nets.layers = words.map(str::to_string).collect(),
            Some("NET") => {
                let name = line.strip_prefix("NET").unwrap_or("").trim();
                on_none = name == "$NONE$";
                current = if name.is_empty() || on_none {
                    None
                } else if nets.names.len() >= MAX_NET_FEATURES {
                    return Err(bad("eda/data has too many nets"));
                } else {
                    nets.names.push(name.to_string());
                    Some(nets.names.len().saturating_sub(1))
                };
            }
            Some("FID") => {
                let (Some("C"), Some(layer), Some(feature)) = (
                    words.next(),
                    words.next().and_then(|w| w.parse::<usize>().ok()),
                    words.next().and_then(|w| w.parse::<usize>().ok()),
                ) else {
                    continue;
                };
                if let Some(net) = current {
                    if nets.by_feature.len() >= MAX_NET_FEATURES {
                        return Err(bad("eda/data has too many net features"));
                    }
                    nets.by_feature.insert((layer, feature), net);
                } else if on_none && nets.none.len() < MAX_NET_FEATURES {
                    // Past the cap a feature only counts as one whose net is not known.
                    nets.none.insert((layer, feature));
                }
            }
            _ => {}
        }
    }
    Ok(nets)
}

pub(super) fn contour(points: &[Point]) -> Contour {
    Contour {
        segments: points
            .windows(2)
            .filter_map(|w| w.first().zip(w.get(1)))
            .map(|(a, b)| Segment::Line { from: *a, to: *b })
            .collect(),
    }
}

fn note(severity: Severity, message: String) -> Note {
    Note { severity, message }
}

/// The counts of one layer's features file, for the `layers` listing; `None` when the layer has
/// no readable file. `rings` and `mask` are as for [`parse_as`].
pub(super) fn counts(
    tree: &dyn Tree,
    step: &str,
    name: &str,
    job: Units,
    rings: bool,
    mask: bool,
) -> Option<LayerCounts> {
    let path = layer_path(step, name, "features")?;
    let bytes = tree.file(&path, MAX_FEATURE_BYTES).ok()??;
    parse_as(&bytes, job, rings, mask).ok().map(|l| l.counts)
}

/// Reads the copper of every signal layer into `board` and says what it left out.
pub(super) fn read(
    job: &Job,
    tree: &dyn Tree,
    step: &str,
    board: &mut Board,
    owners: &parts::Owners,
) -> Result<(Vec<Note>, Vias), ReadError> {
    let mut notes = Vec::new();
    let mut via_pads = Vias::default();
    let nets = match tree.file(&format!("steps/{step}/eda/data"), MAX_FEATURE_BYTES) {
        Ok(Some(bytes)) => parse_nets(&bytes).unwrap_or_else(|e| {
            notes.push(note(
                Severity::Warning,
                format!("ODB++: net names are omitted: {e}"),
            ));
            Nets::default()
        }),
        Ok(None) => Nets::default(),
        Err(e) => {
            notes.push(note(
                Severity::Warning,
                format!("ODB++: net names are omitted: {e}"),
            ));
            Nets::default()
        }
    };
    let mut lost: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut symbols: BTreeSet<String> = BTreeSet::new();
    let (mut unmarked, mut unplaced, mut missing) = (0usize, 0usize, 0usize);
    let mut names = Budget::new(
        MAX_NET_NAME_BYTES,
        "the copper repeats too many bytes of net names",
    );
    // Whether `eda/data` says of every piece of copper which net it is on.
    let mut nets_stated = true;
    for signal in job.signals() {
        let bytes = match layer_path(step, &signal.name, "features") {
            Some(path) => tree.file(&path, MAX_FEATURE_BYTES)?,
            None => None,
        };
        let Some(bytes) = bytes else {
            missing = missing.saturating_add(1);
            continue;
        };
        let layer = parse(&bytes, job.info.units).map_err(|e| match e {
            ReadError::Invalid(s) => bad(format!("{}: {s}", signal.name)),
            other => other,
        })?;
        let Some(index) = board
            .layers
            .iter()
            .position(|l| l.kind == LayerKind::Copper && l.name == signal.name)
        else {
            unplaced = unplaced.saturating_add(layer.counts.total());
            continue;
        };
        let folder = folder_name(&signal.name).unwrap_or_default();
        let listed = nets.layer(&folder);
        let pins = owners.get(&folder);
        for (feature, shape) in layer.found {
            let pin = pins.and_then(|p| p.get(&feature));
            nets_stated &= nets.states(listed, feature);
            board.copper.push(match shape {
                // Rings are only read on silkscreen layers.
                Shape::Ring { .. } => continue,
                Shape::Track { from, to, width } => CopperItem::Track {
                    layer: index,
                    from,
                    to,
                    width,
                    net: nets.of(listed, feature, &mut names)?,
                },
                Shape::Arc {
                    from,
                    to,
                    center,
                    width,
                } => {
                    // The record runs clockwise from its start; our arcs run counter-clockwise.
                    let angle = |p: Point| (p.y - center.y).atan2(p.x - center.x).to_degrees();
                    CopperItem::TrackArc {
                        layer: index,
                        center,
                        radius: (from.x - center.x).hypot(from.y - center.y),
                        start_deg: angle(to),
                        end_deg: angle(from),
                        width,
                        net: nets.of(listed, feature, &mut names)?,
                    }
                }
                Shape::Pad {
                    at,
                    shape,
                    size_x,
                    size_y,
                    rotation_deg,
                } => CopperItem::Pad {
                    number: pin.and_then(|p| p.number.clone()),
                    net: nets.of(listed, feature, &mut names)?,
                    inner: Vec::new(),
                    layer: index,
                    at,
                    shape,
                    size_x,
                    size_y,
                    bottom: None,
                    rotation_deg,
                    hole: None,
                    plated: false,
                    owner: pin.map(|p| p.part.clone()),
                    tented: [None; 2],
                    mask_expansion: [None; 2],
                },
                Shape::Region { outer, holes } => CopperItem::Region {
                    layer: index,
                    contour: contour(&outer),
                    holes: holes.iter().map(|h| contour(h)).collect(),
                    net: nets.of(listed, feature, &mut names)?,
                },
            });
        }
        if let Some(l) = board.layers.get_mut(index) {
            l.counts = Some(layer.counts);
        }
        for (why, n) in layer.lost {
            let e = lost.entry(why).or_default();
            *e = e.saturating_add(n);
        }
        symbols.extend(layer.symbols);
        via_pads.total = via_pads.total.saturating_add(layer.counts.vias);
        for (feature, at, d) in layer.via_pads {
            nets_stated &= nets.states(listed, feature);
            via_pads
                .round
                .push((index, at, d, nets.of(listed, feature, &mut names)?));
        }
        unmarked = unmarked.saturating_add(layer.unmarked);
    }
    board.nets_stated = nets_stated;
    if missing > 0 {
        notes.push(note(
            Severity::Dropped,
            format!(
                "ODB++: {missing} copper layer(s) have no features file that we \
                 read; any copper on them is omitted"
            ),
        ));
    }
    if unplaced > 0 {
        notes.push(note(
            Severity::Warning,
            format!(
                "ODB++: {unplaced} copper record(s) are on layers that have no place in the \
                 stack, and are omitted"
            ),
        ));
    }
    for (why, n) in lost {
        let shown = if why == SYMBOL && !symbols.is_empty() {
            let list: Vec<&str> = symbols
                .iter()
                .take(SHOWN_SYMBOLS)
                .map(String::as_str)
                .collect();
            format!(" ({})", list.join(", "))
        } else {
            String::new()
        };
        notes.push(note(
            Severity::Dropped,
            format!("ODB++: {n} copper record(s) are omitted: {why}{shown}"),
        ));
    }
    if unmarked > 0 {
        notes.push(note(
            Severity::Info,
            format!(
                "ODB++: {unmarked} pad(s) are not marked surface-mount; any hole they have comes \
                 with the drill layers"
            ),
        ));
    }
    let unowned = board
        .copper
        .iter()
        .filter(|item| matches!(item, CopperItem::Pad { owner: None, .. }))
        .count();
    if unowned > 0 {
        notes.push(note(
            Severity::Dropped,
            format!("ODB++: {unowned} copper pads have no established component ownership"),
        ));
    }
    Ok((notes, via_pads))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, side: f64) -> Vec<Point> {
        [
            (0.0, 0.0),
            (side, 0.0),
            (side, side),
            (0.0, side),
            (0.0, 0.0),
        ]
        .map(|(dx, dy)| Point { x: x + dx, y: dy })
        .to_vec()
    }

    /// Two islands of 10 mm, 20 mm apart, and `holes` holes of 1 mm in the second.
    fn surface(holes: usize) -> Surface {
        let mut done = vec![(true, square(0.0, 10.0)), (true, square(20.0, 10.0))];
        done.extend((0..holes).map(|_| (false, square(22.0, 1.0))));
        Surface {
            index: 7,
            positive: true,
            ok: true,
            done,
            current: None,
        }
    }

    #[test]
    fn holes_join_their_island_and_test_no_other() {
        let mut out = Layer::default();
        // Per hole: a box each for two islands, and the five points of the second.
        let mut tests = Budget::new(3 * 7, "limit");
        finish_surface(surface(3), &mut out, &mut tests).unwrap();
        assert_eq!(tests.left, 0);
        let holes: Vec<usize> = out
            .found
            .iter()
            .filter_map(|(_, shape)| match shape {
                Shape::Region { holes, .. } => Some(holes.len()),
                _ => None,
            })
            .collect();
        assert_eq!(holes, [0, 3]);
    }

    #[test]
    fn hole_tests_stop_at_their_limit() {
        let mut tests = Budget::new(3 * 7, "limit");
        let refused = finish_surface(surface(4), &mut Layer::default(), &mut tests);
        assert!(matches!(refused, Err(ReadError::Invalid(why)) if why == "limit"));
    }

    #[test]
    fn copied_net_names_stop_at_their_limit() {
        let nets = parse_nets(b"LYR f.cu b.cu\nNET LONG_NAME\nFID C 1 0\nFID C 1 1\n").unwrap();
        let layer = nets.layer("b.cu");
        assert_eq!(layer, Some(1));
        let mut names = Budget::new(12, "limit");
        let first = nets.of(layer, 0, &mut names).unwrap();
        assert_eq!(first.as_deref(), Some("LONG_NAME"));
        // A feature or a layer without a net copies nothing.
        assert_eq!(nets.of(layer, 2, &mut names).unwrap(), None);
        assert_eq!(nets.of(None, 0, &mut names).unwrap(), None);
        assert!(nets.of(layer, 1, &mut names).is_err());
    }
}
