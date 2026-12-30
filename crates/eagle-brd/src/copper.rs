//! Copper observed in the pinned SparkFun boards; see docs/eagle/format-notes.md.
use super::*;
use board_model::PartFields;
pub(super) type Attrs = BTreeMap<String, String>;
type PackageShape = (String, Attrs, Vec<Attrs>);
const LIMIT: usize = 200_000;
/// The most parts and pads that get a note of their own; the others are counted. Each such note
/// repeats names, and one package pad can be left out once for every placed part.
const MAX_NAMED: usize = 100;

/// Says that something is left out by its name, or counts it under `rest` when `MAX_NAMED` others
/// have a note.
fn name_or_count(
    named: &mut usize,
    message: String,
    rest: &str,
    dropped: &mut BTreeMap<String, usize>,
    out: &mut ReadOutcome,
) {
    if *named < MAX_NAMED {
        *named = named.saturating_add(1);
        note(&mut out.notes, Severity::Dropped, message);
    } else {
        let count = dropped.entry(rest.to_string()).or_default();
        *count = count.saturating_add(1);
    }
}
#[derive(Default)]
pub(super) struct Saved {
    models: Vec<Attrs>,
    library: String,
    package: String,
    net: String,
    /// The name of every signal.
    signals: BTreeSet<String>,
    packages: BTreeMap<(String, String), Vec<PackageShape>>,
    elements: Vec<Attrs>,
    wires: Vec<(String, Attrs)>,
    vias: Vec<(String, Attrs)>,
    /// The program that saved the board makes outer via rings at their saved diameter.
    pub(super) keeps_saved_rings: bool,
    /// Version-dependent island removal and circular fill-pen behavior.
    pub(super) pour_settings: super::pour::Settings,
    /// Each pad's signal, empty when the board names more than one for it.
    contacts: BTreeMap<(String, String), String>,
    contested_contacts: usize,
    holes: Vec<Attrs>,
    pours: Vec<(String, Attrs, Vec<Attrs>)>,
    count: usize,
    plain: Vec<PackageShape>,
    attributes: BTreeMap<usize, Vec<Attrs>>,
    /// The package lines that are part of the board edge: element and shape.
    pub(super) outline_lines: BTreeSet<(usize, usize)>,
    copied: crate::NameCopies,
}
/// Styles of the shapes we draw that the model has no place for, counted by what was lost.
pub(super) type Unkept = BTreeMap<&'static str, usize>;
/// Counts what a drawn shape or a pad loses. A hatched polygon on copper has its own notes.
pub(super) fn count_unkept(tag: &str, a: &Attrs, unkept: &mut Unkept) {
    let mut lost = |what| {
        let count: &mut usize = unkept.entry(what).or_default();
        *count = count.saturating_add(1);
    };
    if tag == "wire" {
        // No source we may use lists the values of these two, so any that is saved counts.
        if a.contains_key("cap") {
            lost("line(s) with a saved end style (cap) drawn with round ends: the end style was omitted");
        }
        if a.contains_key("style") {
            lost("line(s) with a saved line style drawn solid: the line style was omitted");
        }
    }
    // Nor does one explain these two. A pour takes a pad's thermal switch into account.
    if matches!(tag, "pad" | "smd") && a.contains_key("first") {
        lost("pad(s) saved with a first mark: the mark was omitted");
    }
    if tag == "text" && a.contains_key("distance") {
        lost("text(s) with a saved line distance: the distance was omitted");
    }
    let copper = a
        .get("layer")
        .and_then(|v| v.parse::<u8>().ok())
        .is_some_and(|v| (1..=16).contains(&v));
    if tag == "polygon" && !copper && a.get("pour").is_some_and(|v| v == "hatch") {
        lost("hatched drawing polygon(s) drawn solid: their hatch was omitted");
    }
}
/// The hatched copper polygons of no signal. The file gives the width and the spacing of their
/// lines, and nothing we have shows the angle of the lines or where the grid starts, so we draw
/// them solid and say where ("Hatched copper of no signal" in docs/eagle/format-notes.md).
#[derive(Default)]
pub(super) struct Hatches {
    count: usize,
    /// What the first of them are and where they lie.
    places: Vec<String>,
}
impl Hatches {
    /// How many the note names one by one.
    const NAMED: usize = 10;
    /// Counts a drawn shape when it is one of them. `placed` is the origin, the turn, and the
    /// mirror of what it belongs to.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn add(
        &mut self,
        tag: &str,
        a: &Attrs,
        vertices: &[Attrs],
        placed: (Point, f64, bool),
        owner: &str,
        ids: &[u8],
        board: &Board,
    ) {
        let (origin, angle, mirror) = placed;
        let id = super::silk::placed_on(a, mirror).filter(|id| (1..=16).contains(id));
        let Some(id) = id else {
            return;
        };
        if tag != "polygon" || a.get("pour").is_none_or(|v| v != "hatch") {
            return;
        }
        self.count = self.count.saturating_add(1);
        if self.places.len() >= Self::NAMED {
            return;
        }
        let layer = ids
            .iter()
            .position(|v| *v == id)
            .and_then(|i| board.layers.get(i))
            .map(|l| super::pour::short(&l.name))
            .filter(|name| !name.is_empty())
            .map_or_else(
                || format!("layer {id}"),
                |name| format!("layer {id} ({name})"),
            );
        // Rounded to 0.001 mm, without the sign of a zero.
        let mm = |v: f64| match (v * 1000.0).round() / 1000.0 {
            0.0 => 0.0,
            v => v,
        };
        let far = f64::INFINITY;
        let (low, high) = vertices
            .iter()
            .filter_map(|v| point(v).ok())
            .map(|p| transform(p, origin, angle, mirror))
            .fold(
                (Point { x: far, y: far }, Point { x: -far, y: -far }),
                |(low, high), p| {
                    (
                        Point {
                            x: low.x.min(p.x),
                            y: low.y.min(p.y),
                        },
                        Point {
                            x: high.x.max(p.x),
                            y: high.y.max(p.y),
                        },
                    )
                },
            );
        let size = |key: &str| {
            a.get(key)
                .and_then(|v| num(v).ok())
                .map_or_else(|| "not stated".to_string(), |v| format!("{} mm", mm(v)))
        };
        self.places.push(format!(
            "{} on {layer}, corners from x {} to {} and y {} to {} mm (line width {}, spacing {})",
            super::pour::short(owner),
            mm(low.x),
            mm(high.x),
            mm(low.y),
            mm(high.y),
            size("width"),
            size("spacing"),
        ));
    }
    fn note(self, out: &mut ReadOutcome) {
        if self.count == 0 {
            return;
        }
        let more = self.count.saturating_sub(self.places.len());
        let more = if more > 0 {
            format!("; and {more} more")
        } else {
            String::new()
        };
        note(
            &mut out.notes,
            Severity::Warning,
            format!(
                "{} hatched copper polygon(s) of no signal drawn solid: their hatch was omitted. The design asks for a grid of copper lines there, and the new board has copper in its gaps too. We do not know at what angle the lines run or where the grid starts. Compare these places with the original: {}{more}",
                self.count,
                self.places.join("; "),
            ),
        );
    }
}
fn get<'a>(a: &'a Attrs, k: &str) -> Result<&'a str, ReadError> {
    a.get(k)
        .map(String::as_str)
        .ok_or_else(|| invalid(format!("missing {k}")))
}
/// Fusion (Eagle 9.7) keeps saved via rings; Eagle 9.2.2 raised them to the rule. We have
/// measured no version in between, so those follow the older behavior.
pub(super) fn keeps_saved_rings(version: &str) -> bool {
    let mut parts = version.split('.').map(|v| v.parse::<u32>().ok());
    let major = parts.next().flatten();
    let minor = parts.next().flatten().unwrap_or(0);
    major.is_some_and(|major| major > 9 || (major == 9 && minor >= 7))
}
/// What happens to the islands of a pour that touch nothing of its net, when the polygon has no
/// `orphans`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Islands {
    #[default]
    Keep,
    /// Exports of files of versions 6, 7, and 9.0 to 9.6 show that the program leaves them out.
    Remove,
    /// The same, without an export of such a file to show it.
    AssumeRemove,
}
impl Islands {
    pub(super) fn unsaid(version: &str) -> Self {
        let mut parts = version.split('.');
        let major = parts.next();
        let minor = parts.next().and_then(|v| v.parse::<u32>().ok());
        match (major, minor) {
            (Some("6" | "7"), _) => Self::Remove,
            (Some("8"), _) => Self::AssumeRemove,
            // Fusion writes 9.7 and later, and we have no export that shows its rule.
            (Some("9"), Some(0..=6)) => Self::Remove,
            _ => Self::Keep,
        }
    }
    pub(super) fn removes(self) -> bool {
        self != Self::Keep
    }
}
/// A via or pad ring from one ratio, minimum, and maximum annulus rule.
fn ring_rule(drill: f64, rules: &Attrs, keys: [&str; 3]) -> Result<f64, ReadError> {
    let [ratio, lo, hi] = keys;
    let ratio = num(get(rules, ratio)?)?;
    let lo = rule_length(get(rules, lo)?)?;
    let hi = rule_length(get(rules, hi)?)?;
    if !ratio.is_finite() || ratio < 0.0 || lo <= 0.0 || hi < lo {
        return Err(invalid("invalid annulus rules"));
    }
    Ok(drill + 2.0 * (drill * ratio).clamp(lo, hi))
}

/// The outer diameter of a through pad by the top annulus rule, and whether the bottom rule gives
/// the same. Without a readable bottom rule there is nothing to compare, so it counts as different.
fn pad_ring(drill: f64, rules: &Attrs) -> Result<(f64, bool), ReadError> {
    let top = ring_rule(drill, rules, ["rvPadTop", "rlMinPadTop", "rlMaxPadTop"])?;
    let bottom = ring_rule(
        drill,
        rules,
        ["rvPadBottom", "rlMinPadBottom", "rlMaxPadBottom"],
    );
    Ok((top, bottom.is_ok_and(|b| (b - top).abs() < 0.001)))
}

/// The data fields of a part, from its saved attributes. `NAME` and `VALUE` only place the part's
/// name and value on the board. Whether an attribute shows, `display`, stays with its text in
/// `silk.rs`, so a field never draws anything.
fn part_properties(attributes: &[Attrs], tally: &mut PartFields) -> BTreeMap<String, String> {
    let mut fields = BTreeMap::new();
    for a in attributes {
        let name = a.get("name").map(String::as_str).unwrap_or_default();
        if !matches!(name, "NAME" | "VALUE") {
            let value = a.get("value").map(String::as_str).unwrap_or_default();
            tally.add(&mut fields, name, value);
        }
    }
    fields
}

/// A full circle as two arcs. `pour.rs` reads a pad's inner ring back from the first one.
fn circle(center: Point, radius: f64) -> Contour {
    let half = |start_deg| Segment::Arc {
        center,
        radius,
        start_deg,
        end_deg: start_deg + 180.0,
        clockwise: false,
    };
    Contour {
        segments: vec![half(0.0), half(180.0)],
    }
}
fn n(a: &Attrs, k: &str) -> Result<f64, ReadError> {
    num(get(a, k)?)
}
fn positive(a: &Attrs, k: &str) -> Result<f64, ReadError> {
    let v = n(a, k)?;
    if v <= 0.0 {
        return Err(invalid("nonpositive copper dimension"));
    }
    Ok(v)
}
pub(super) fn rot(a: &Attrs) -> Result<(bool, f64), ReadError> {
    let s = a.get("rot").map(String::as_str).unwrap_or("R0");
    let s = s.strip_prefix('S').unwrap_or(s);
    let (mirror, s) = match s.strip_prefix('M') {
        Some(s) => (true, s),
        None => (false, s),
    };
    Ok((
        mirror,
        num(s
            .strip_prefix('R')
            .ok_or_else(|| invalid("unsupported rotation"))?)?,
    ))
}
pub(super) fn point(a: &Attrs) -> Result<Point, ReadError> {
    Ok(Point {
        x: n(a, "x")?,
        y: n(a, "y")?,
    })
}
/// A package-local point on the board: turned by `angle`, then, for a mirrored (bottom-side)
/// part, mirrored left to right, then moved to `origin`. The order is observed: with it, the
/// pads of mirrored parts turned 90 or 270 degrees sit on their signals' track ends (Pro
/// Micro JP7, Qwiic Joystick JP7, MicroMod ESP32 Q2; docs/eagle/format-notes.md).
pub(super) fn transform(p: Point, origin: Point, angle: f64, mirror: bool) -> Point {
    let (s, c) = angle.to_radians().sin_cos();
    let x = c * p.x - s * p.y;
    let y = s * p.x + c * p.y;
    Point {
        x: origin.x + if mirror { -x } else { x },
        y: origin.y + y,
    }
}
impl Saved {
    pub(super) fn capture(
        &mut self,
        path: &[String],
        tag: &str,
        a: &Attrs,
    ) -> Result<bool, ReadError> {
        let parent = path.last().map(String::as_str);
        let board = path.iter().any(|p| p == "board");
        if !board {
            return Ok(false);
        }
        if tag == "library" && parent == Some("libraries") {
            get(a, "name")?;
            self.library = crate::library_key(a, "name", "urn");
        }
        if tag == "package" && parent == Some("packages") {
            self.package = get(a, "name")?.into();
            if self
                .packages
                .insert((self.library.clone(), self.package.clone()), Vec::new())
                .is_some()
            {
                return Err(invalid("duplicate package"));
            }
        }
        if tag == "signal" && parent == Some("signals") {
            self.net = get(a, "name")?.into();
            self.signals.insert(self.net.clone());
        }
        // What is kept below takes the name of the signal or package around it along.
        if path.iter().any(|p| p == "signal") {
            self.copied.add(self.net.len())?;
        } else if tag == "package" || path.iter().any(|p| p == "package") {
            self.copied
                .add(self.library.len().saturating_add(self.package.len()))?;
        }
        let used = match (tag, parent) {
            ("package3d", Some("packages3d")) => {
                self.models.push(a.clone());
                true
            }
            ("packages3d", Some("library"))
            | ("packageinstances", Some("package3d"))
            | ("packageinstance", Some("packageinstances")) => true,
            ("vertex", Some("polygon")) if path.iter().any(|p| p == "package") => {
                if let Some((_, _, vertices)) = self
                    .packages
                    .get_mut(&(self.library.clone(), self.package.clone()))
                    .and_then(|p| p.last_mut())
                {
                    vertices.push(a.clone());
                }
                true
            }
            (
                "smd" | "pad" | "hole" | "wire" | "rectangle" | "polygon" | "circle" | "text",
                Some("package"),
            ) => {
                self.packages
                    .get_mut(&(self.library.clone(), self.package.clone()))
                    .ok_or_else(|| invalid("missing package"))?
                    .push((tag.into(), a.clone(), Vec::new()));
                true
            }
            ("attribute", Some("element")) => {
                self.attributes
                    .entry(self.elements.len())
                    .or_default()
                    .push(a.clone());
                true
            }
            // Layer 20 wires are the outline, read above; every other plain shape is kept here
            // so a polygon's vertices always attach to their own polygon.
            ("text" | "circle" | "rectangle" | "polygon" | "wire", Some("plain"))
                if tag != "wire" || a.get("layer").is_none_or(|v| v != "20") =>
            {
                self.plain.push((tag.into(), a.clone(), Vec::new()));
                true
            }
            ("vertex", Some("polygon"))
                if path.last().is_some() && path.iter().any(|p| p == "plain") =>
            {
                if let Some((_, _, v)) = self.plain.last_mut() {
                    v.push(a.clone());
                }
                true
            }
            ("element", Some("elements")) => {
                self.elements.push(a.clone());
                true
            }
            ("contactref", Some("signal")) => {
                let key = (get(a, "element")?.into(), get(a, "pad")?.into());
                // RedBot names one pad of its GND signal twice; that says nothing new.
                let net = self.net.clone();
                let known = self.contacts.entry(key).or_insert_with(|| net.clone());
                if *known != net && !known.is_empty() {
                    known.clear();
                    self.contested_contacts += 1;
                }
                true
            }
            ("via", Some("signal")) => {
                self.vias.push((self.net.clone(), a.clone()));
                true
            }
            ("hole", Some("plain")) => {
                self.holes.push(a.clone());
                true
            }
            ("wire", Some("signal")) => {
                self.wires.push((self.net.clone(), a.clone()));
                true
            }
            ("polygon", Some("signal")) => {
                self.pours.push((self.net.clone(), a.clone(), Vec::new()));
                true
            }
            ("vertex", Some("polygon")) if path.iter().any(|p| p == "signal") => {
                if let Some((_, _, vertices)) = self.pours.last_mut() {
                    vertices.push(a.clone());
                }
                true
            }
            _ => false,
        };
        if used {
            self.count += 1;
            if self.count > LIMIT {
                return Err(invalid("copper object limit exceeded"));
            }
        }
        Ok(used)
    }
    pub(super) fn text(&mut self, path: &[String], text: &str) {
        let target = if path.iter().any(|p| p == "package") {
            self.packages
                .get_mut(&(self.library.clone(), self.package.clone()))
                .and_then(|v| v.last_mut())
        } else {
            self.plain.last_mut()
        };
        if let Some((tag, a, _)) = target {
            if tag == "text" {
                a.entry("content".into()).or_default().push_str(text);
            }
        }
    }
    /// The Dimension lines of every placed package, in board coordinates, or `None` when there
    /// are more than `limit`. A line or a placement that cannot be read is passed over.
    pub(super) fn outline_edges(&self, limit: usize) -> Option<Vec<crate::outline::PartEdge>> {
        type Line = (usize, Point, Point, f64, Option<f64>);
        let line = |(shape, (tag, a, _)): (usize, &PackageShape)| -> Option<Line> {
            if tag != "wire" || a.get("layer").is_none_or(|v| v != "20") {
                return None;
            }
            let at = |x, y| {
                Some(Point {
                    x: n(a, x).ok()?,
                    y: n(a, y).ok()?,
                })
            };
            let curve = a.get("curve").map(|s| num(s)).transpose().ok()?;
            Some((
                shape,
                at("x1", "y1")?,
                at("x2", "y2")?,
                curve.unwrap_or(0.0),
                crate::outline_width(a.get("width")),
            ))
        };
        // Each package is gone through once, however often it is placed.
        let lines: BTreeMap<&(String, String), Vec<Line>> = self
            .packages
            .iter()
            .map(|(key, shapes)| (key, shapes.iter().enumerate().filter_map(line).collect()))
            .filter(|(_, lines): &(_, Vec<Line>)| !lines.is_empty())
            .collect();
        let mut edges = Vec::new();
        if lines.is_empty() {
            return Some(edges);
        }
        for (element, el) in self.elements.iter().enumerate() {
            let (Ok(origin), Ok((mirror, angle)), Some(package)) =
                (point(el), rot(el), el.get("package"))
            else {
                continue;
            };
            let key = (
                crate::library_key(el, "library", "library_urn"),
                package.clone(),
            );
            for &(shape, a, b, curve, width) in lines.get(&key).into_iter().flatten() {
                if edges.len() >= limit {
                    return None;
                }
                edges.push(crate::outline::PartEdge {
                    edge: crate::Edge {
                        a: transform(a, origin, angle, mirror),
                        b: transform(b, origin, angle, mirror),
                        curve: if mirror { -curve } else { curve },
                        width,
                    },
                    source: (element, shape),
                });
            }
        }
        Some(edges)
    }
    pub(super) fn has_pours(&self) -> bool {
        !self.pours.is_empty()
    }
    /// The names of these elements, each once, the first ten.
    pub(super) fn element_names(&self, elements: impl Iterator<Item = usize>) -> Vec<String> {
        let elements: BTreeSet<usize> = elements.collect();
        let mut names: Vec<String> = elements
            .iter()
            .take(10)
            .filter_map(|i| self.elements.get(*i)?.get("name").cloned())
            .collect();
        if elements.len() > 10 {
            names.push(format!("{} more", elements.len().saturating_sub(10)));
        }
        names
    }
    /// Whether the file says the net of every piece of copper: a pad that no signal's
    /// `contactref` names is on no net, and one that two signals name is not known.
    pub(super) fn nets_stated(&self) -> bool {
        self.contested_contacts == 0
    }

    pub(super) fn draw(
        self,
        ids: &[u8],
        legend_ids: &[u8],
        drawings: &BTreeSet<usize>,
        rules: &Attrs,
        print: (&crate::ReadOptions, &mut Vec<Graphic>, &BTreeSet<usize>),
        out: &mut ReadOutcome,
    ) -> Result<(), ReadError> {
        // XML and capture limits bound both collections. URNs are identifiers, never paths.
        let mut used = BTreeSet::new();
        let mut cloud = 0usize;
        let mut missing = 0usize;
        let records: BTreeSet<_> = self
            .models
            .iter()
            .filter_map(|record| record.get("urn").filter(|v| !v.is_empty()))
            .collect();
        for element in &self.elements {
            if let Some(urn) = element.get("package3d_urn") {
                if records.contains(urn) {
                    used.insert(urn);
                    cloud = cloud.saturating_add(1);
                } else {
                    missing = missing.saturating_add(1);
                }
            }
        }
        for (count, message) in [
            (
                cloud,
                "parts link cloud-only 3D package identifiers: no model file or dimensions held in the board; no body fetched or resolved",
            ),
            (
                missing,
                "parts reference 3D packages not saved in the board; no body available",
            ),
            (
                self.models
                    .iter()
                    .filter(|record| record.get("urn").is_none_or(|urn| !used.contains(urn)))
                    .count(),
                "saved 3D package records are unused; no body available",
            ),
        ] {
            if count > 0 {
                note(
                    &mut out.notes,
                    Severity::Dropped,
                    format!("{count} {message}"),
                );
            }
        }
        let mask = super::mask::Rules::new(rules, out);
        let corners = super::roundness::Rule::new(rules, out);
        // Surface pads whose corners rest on something we have not measured.
        let (mut by_minimum, mut own_below) = (0usize, 0usize);
        // The parts come before all drawing, so that what a part draws can name it. For each
        // element: the index of its part, when it can be placed.
        let mut names = BTreeMap::<String, usize>::new();
        // Counted per kind and reason, one note each after the pads.
        let mut dropped = BTreeMap::<String, usize>::new();
        let mut placed = Vec::new();
        let mut field_tally = PartFields::default();
        for (index, el) in self.elements.iter().enumerate() {
            let parsed = (|| {
                Ok::<_, ReadError>((
                    get(el, "name")?.to_string(),
                    point(el)?,
                    rot(el)?,
                    (
                        {
                            get(el, "library")?;
                            crate::library_key(el, "library", "library_urn")
                        },
                        get(el, "package")?.to_string(),
                    ),
                ))
            })();
            let Ok((owner, origin, (mirror, angle), key)) = parsed else {
                *dropped
                    .entry("invalid elements omitted".into())
                    .or_default() += 1;
                placed.push(None);
                continue;
            };
            *names.entry(owner.clone()).or_default() += 1;
            // `capture` files an attribute under the number of elements read by then.
            let properties = self
                .attributes
                .get(&index.saturating_add(1))
                .map(|attributes| part_properties(attributes, &mut field_tally))
                .unwrap_or_default();
            for field in el.keys().filter(|k| {
                if matches!(k.as_str(), "smashed" | "locked")
                    && el
                        .get(*k)
                        .is_some_and(|v| matches!(v.as_str(), "yes" | "no"))
                {
                    return false;
                }
                !matches!(
                    k.as_str(),
                    "name"
                        | "library"
                        | "library_urn"
                        | "package"
                        | "value"
                        | "x"
                        | "y"
                        | "rot"
                        | "package3d_urn"
                )
            }) {
                *dropped
                    .entry(format!("element {field} attributes not interpreted"))
                    .or_default() += 1;
            }
            if el.get("locked").is_some_and(|v| v == "yes") {
                let part = MarkedItem::Part(out.board.components.len());
                out.board.marks.locked.insert(part);
            }
            out.board.components.push(Placement {
                designator: owner.clone(),
                footprint: key.1.clone(),
                at: origin,
                // The model turns a bottom part's frame, then flips it about its X axis (y to -y).
                // Eagle turns by `angle`, then mirrors X: the same as turning by 180 - angle, then
                // flipping y.
                rotation_deg: if mirror {
                    (180.0 - angle).rem_euclid(360.0)
                } else {
                    angle
                },
                side: if mirror { Side::Bottom } else { Side::Top },
                models: Vec::new(),
                models_hidden: false,
                footprint_library: None,
                hidden_models: Vec::new(),
                source_kind: String::new(),
                comment: el.get("value").cloned().unwrap_or_default(),
                fitted: true,
                height: None,
                properties,
            });
            placed.push(Some((
                out.board.components.len().saturating_sub(1),
                (owner, origin, (mirror, angle), key),
            )));
        }
        let locks = out.board.marks.locked.len();
        if locks > 0 {
            // An output that keeps marks leaves this note out.
            let message = format!("{locks} locked flag(s) (editor state is not retained)");
            out.board.marks.read_notes.insert(message.clone());
            note(&mut out.notes, Severity::Info, message);
        }
        let owners: Vec<Option<usize>> = placed
            .iter()
            .map(|p| p.as_ref().map(|(index, _)| *index))
            .collect();
        let mut unkept = Unkept::new();
        let mut hatches = Hatches::default();
        let mut copied = crate::NameCopies::default();
        super::silk::draw(
            super::silk::Artwork {
                plain: &self.plain,
                packages: &self.packages,
                elements: &self.elements,
                outline: &self.outline_lines,
                owners: &owners,
                attributes: &self.attributes,
            },
            (legend_ids, drawings),
            print,
            (&mut unkept, &mut hatches, &mut copied),
            out,
        )?;
        let mut omitted = BTreeMap::<String, usize>::new();
        let mut unreadable = 0usize;
        for (net, a) in self.wires {
            let id = get(&a, "layer")?;
            let layer = ids.iter().position(|v| v.to_string() == id);
            let Some(layer) = layer else {
                *omitted.entry(id.into()).or_default() += 1;
                continue;
            };
            let e = Edge {
                a: Point {
                    x: n(&a, "x1")?,
                    y: n(&a, "y1")?,
                },
                b: Point {
                    x: n(&a, "x2")?,
                    y: n(&a, "y2")?,
                },
                curve: a.get("curve").map(|v| num(v)).transpose()?.unwrap_or(0.0),
                width: None,
            };
            let width = positive(&a, "width")?;
            // A straight wire of zero length is a dot of copper (Pro Micro saves one); a
            // wire that makes no segment otherwise is counted and left out.
            let shape = if near(e.a, e.b) && e.curve == 0.0 {
                Ok(Segment::Line { from: e.a, to: e.b })
            } else {
                segment(&e)
            };
            let Ok(shape) = shape else {
                unreadable += 1;
                continue;
            };
            let item = match shape {
                Segment::Line { from, to } => CopperItem::Track {
                    layer,
                    from,
                    to,
                    width,
                    net: Some(net),
                },
                Segment::Arc {
                    center,
                    radius,
                    start_deg,
                    end_deg,
                    clockwise,
                } => {
                    let (start_deg, end_deg) = if clockwise {
                        (end_deg, start_deg)
                    } else {
                        (start_deg, end_deg)
                    };
                    CopperItem::TrackArc {
                        layer,
                        center,
                        radius,
                        start_deg,
                        end_deg,
                        width,
                        net: Some(net),
                    }
                }
            };
            count_unkept("wire", &a, &mut unkept);
            out.board.copper.push(item);
        }
        if unreadable > 0 {
            note(
                &mut out.notes,
                Severity::Dropped,
                format!(
                    "{unreadable} signal wires with no readable shape (a zero-length arc or a full-turn sweep)"
                ),
            );
        }
        for (id, count) in omitted {
            note(
                &mut out.notes,
                Severity::Dropped,
                format!("{count} signal wires on unstacked/noncopper layer {id}"),
            );
        }
        // Drilled pads and open vias whose opening rests on an assumption.
        let mut assumed_openings = 0usize;
        let mut automatic = 0usize;
        let mut other_inner = 0usize;
        let mut no_ring = 0usize;
        let mut bad_vias = 0usize;
        let mut shapes = 0usize;
        for (net, a) in self.vias {
            let via = (|| -> Result<CopperItem, ReadError> {
                let (first, last) = get(&a, "extent")?
                    .split_once('-')
                    .ok_or_else(|| invalid("invalid extent"))?;
                let first = ids
                    .iter()
                    .position(|v| v.to_string() == first)
                    .ok_or_else(|| invalid("unstacked extent"))?;
                let last = ids
                    .iter()
                    .position(|v| v.to_string() == last)
                    .ok_or_else(|| invalid("unstacked extent"))?;
                if first >= last {
                    return Err(invalid("reversed extent"));
                }
                let drill = positive(&a, "drill")?;
                let saved = if a.contains_key("diameter") {
                    Some(positive(&a, "diameter")?)
                } else {
                    None
                };
                let outer = ring_rule(
                    drill,
                    rules,
                    ["rvViaOuter", "rlMinViaOuter", "rlMaxViaOuter"],
                );
                let inner = ring_rule(
                    drill,
                    rules,
                    ["rvViaInner", "rlMinViaInner", "rlMaxViaInner"],
                );
                let inner_ring = inner.as_ref().ok().copied();
                let buried = first > 0 && last.checked_add(1).is_some_and(|n| n < ids.len());
                let diameter = if self.keeps_saved_rings {
                    // See "Via rings" in docs/eagle/format-notes.md: outer layers keep the
                    // saved diameter, and inner layers always follow the inner rule.
                    let ring = match (saved, buried) {
                        (_, true) => {
                            let ring = inner?;
                            automatic += 1;
                            ring
                        }
                        (Some(d), false) => d,
                        (None, false) => {
                            let ring = outer?;
                            automatic += 1;
                            ring
                        }
                    };
                    // With more than two layers, every via but a buried one joins both kinds.
                    if ids.len() > 2
                        && !buried
                        && inner_ring.is_none_or(|r| (r - ring).abs() >= 0.001)
                    {
                        other_inner += 1;
                    }
                    if ring < drill {
                        no_ring += 1;
                    }
                    ring.max(drill)
                } else {
                    // Before 9.7 a saved diameter is a lower bound: Edge saves 0.254 on
                    // 0.2 and 0.508 drills, and its Gerbers hold the larger rule rings.
                    match (saved, outer) {
                        (Some(d), Ok(r)) if r > d => {
                            automatic += 1;
                            r
                        }
                        (Some(d), _) => d,
                        (None, Ok(r)) => {
                            automatic += 1;
                            r
                        }
                        (None, Err(e)) => return Err(e),
                    }
                };
                if diameter < drill || diameter > 100_000.0 {
                    return Err(invalid("invalid via diameter"));
                }
                let at = point(&a)?;
                if a.get("shape").is_some_and(|v| v != "round") {
                    shapes += 1;
                }
                // A via saved as always open has no cover, whatever its drill.
                let tented = if a.get("alwaysstop").is_some_and(|v| v == "yes") {
                    [Some(false); 2]
                } else {
                    [mask.via(drill); 2]
                };
                // An open via below the largest stop frame has an opening of its own.
                let own = mask
                    .growth(diameter)
                    .filter(|g| g.below_max && tented != [Some(true); 2])
                    .map(|g| g.by);
                if own.is_some() {
                    assumed_openings += 1;
                }
                Ok(CopperItem::Via {
                    protection: Default::default(),
                    net: (!net.is_empty()).then_some(net),
                    at,
                    diameter,
                    drill,
                    layers: if first == 0 && last.checked_add(1) == Some(ids.len()) {
                        None
                    } else {
                        Some((first, last))
                    },
                    tented,
                    mask_expansion: [own; 2],
                })
            })();
            match via {
                Ok(v) => {
                    out.board.copper.push(v);
                }
                Err(_) => bad_vias += 1,
            }
        }
        for (count, severity, message) in [
            (
                automatic,
                Severity::Info,
                if self.keeps_saved_rings {
                    "via diameters taken from annulus rules (no saved diameter, or a buried via); microvia rules not evaluated"
                } else {
                    "via diameters taken from outer annulus rules (missing or smaller saved diameter); inner/microvia rules not evaluated"
                },
            ),
            (
                other_inner,
                Severity::Warning,
                "vias drawn with their outer ring on inner layers too; the design rules set another size there",
            ),
            (
                no_ring,
                Severity::Warning,
                "vias saved with a ring smaller than their hole, drawn without a ring",
            ),
            (
                bad_vias,
                Severity::Dropped,
                "vias omitted: invalid dimensions, unavailable annulus rules, or reversed/out-of-stack extent",
            ),
            (
                shapes,
                Severity::Warning,
                "nonround via shapes approximated as round",
            ),
        ] {
            if count > 0 {
                note(&mut out.notes, severity, format!("{count} {message}"));
            }
        }
        let mut expanded = 0usize;
        let mut assumed = 0usize;
        let mut ruled = 0_usize;
        let mut uneven_rings = 0_usize;
        let mut bad_holes = 0usize;
        let mut bad_package_holes = 0usize;
        let mut holed = 0usize;
        let mut unframed = 0usize;
        let mut smallest_cream = 0usize;
        // Through-hole pads go on one layer that stands for all copper, as in the other readers.
        let mut all_copper: Option<usize> = None;
        for a in self.holes {
            if point(&a)
                .and_then(|at| free_hole(&a, at, None, &mut all_copper, out))
                .is_err()
            {
                bad_holes += 1;
            }
        }
        let long_factor = 1.0
            + rules
                .get("psElongationLong")
                .and_then(|v| num(v).ok())
                .filter(|v| (0.0..=1000.0).contains(v))
                .unwrap_or(100.0)
                / 100.0;
        // Through pads left with their outer shape inside, and the inner rings made.
        let mut unruled = 0usize;
        let mut thermal_pads = BTreeMap::new();
        let mut rings = 0usize;
        let mut looked_at = crate::PlacedItems::default();
        let mut named_missing = 0usize;
        let mut named_shapes = 0usize;
        let mut named_layers = 0usize;
        for (_, (owner, origin, (mirror, angle), key)) in placed.into_iter().flatten() {
            let Some(pads) = self.packages.get(&key) else {
                name_or_count(
                    &mut named_missing,
                    format!(
                        "{}: missing saved package {}/{}; pads omitted",
                        super::pour::short(&owner),
                        super::pour::short(key.0.split('\u{1f}').next().unwrap_or_default()),
                        super::pour::short(&key.1)
                    ),
                    "more part(s) with a missing saved package; pads omitted",
                    &mut dropped,
                    out,
                );
                continue;
            };
            looked_at.add(pads.len())?;
            for (tag, a, vertices) in pads {
                if matches!(tag.as_str(), "text" | "circle")
                    || a.get("layer")
                        .and_then(|v| v.parse::<u8>().ok())
                        .is_some_and(|v| v > 16)
                {
                    continue;
                }
                // The part's and the pad's name, on a pad and on its paste or in a note.
                let named = ["name", "shape"]
                    .iter()
                    .filter_map(|key| a.get(*key))
                    .fold(owner.len(), |n, name| n.saturating_add(name.len()));
                copied.add(named.saturating_mul(2))?;
                if matches!(tag.as_str(), "wire" | "rectangle" | "polygon") {
                    expanded = expanded
                        .checked_add(vertices.len())
                        .and_then(|n| n.checked_add(1))
                        .ok_or_else(|| invalid("expanded package geometry limit exceeded"))?;
                    if expanded > LIMIT {
                        return Err(invalid("expanded package geometry limit exceeded"));
                    }
                    let result =
                        package_graphic(tag, a, vertices, ids, origin, angle, mirror, &owner);
                    match result {
                        Ok(g) => {
                            count_unkept(tag, a, &mut unkept);
                            hatches.add(
                                tag,
                                a,
                                vertices,
                                (origin, angle, mirror),
                                &owner,
                                ids,
                                &out.board,
                            );
                            out.board.graphics.extend(g);
                        }
                        Err(why) => {
                            *dropped
                                .entry(format!("package {tag}s omitted {why}"))
                                .or_default() += 1
                        }
                    }
                    continue;
                }
                if tag == "hole" {
                    expanded += 1;
                    if expanded > LIMIT {
                        return Err(invalid("expanded hole limit exceeded"));
                    }
                    let result = point(a).and_then(|p| {
                        free_hole(
                            a,
                            transform(p, origin, angle, mirror),
                            Some(owner.clone()),
                            &mut all_copper,
                            out,
                        )
                    });
                    if result.is_err() {
                        bad_package_holes += 1;
                    }
                    continue;
                }
                let net = a
                    .get("name")
                    .and_then(|name| self.contacts.get(&(owner.clone(), name.clone())))
                    .filter(|name| !name.is_empty())
                    .cloned();
                copied.add(net.as_ref().map_or(0, String::len))?;
                // The package pad's name, by which a `contactref` finds it.
                let number = a.get("name").filter(|name| !name.is_empty()).cloned();
                let at = transform(point(a)?, origin, angle, mirror);
                let (pm, pa) = rot(a)?;
                if pm {
                    return Err(invalid("mirrored package-local pad rotation unsupported"));
                }
                // Turned with the part, then mirrored: a mirror negates the turn.
                let rotation = if mirror { -(angle + pa) } else { angle + pa };
                let through = tag == "pad";
                let (shape, sx, sy, oct) = if through {
                    let drill = positive(a, "drill")?;
                    let saved = a.get("diameter").map(|v| num(v)).transpose()?;
                    if saved.is_some_and(|d| d <= 0.0) {
                        return Err(invalid("invalid pad diameter"));
                    }
                    // See "Pad rings" in docs/eagle/format-notes.md: before 9.7 a saved
                    // diameter is a lower bound; from 9.7 on it is kept, as a via's is.
                    let d = match (saved, pad_ring(drill, rules)) {
                        (Some(d), _) if self.keeps_saved_rings => d,
                        (Some(d), Ok((ring, _))) if ring <= d => d,
                        (_, Ok((ring, same))) => {
                            ruled += 1;
                            if !same {
                                uneven_rings += 1;
                            }
                            ring
                        }
                        (Some(d), Err(_)) => d,
                        (None, Err(_)) => {
                            assumed += 1;
                            drill * 1.5
                        }
                    };
                    match a.get("shape").map(String::as_str).unwrap_or("round") {
                        "round" => (PadShape::Round, d, d, false),
                        // Round here; the copper beyond the round end is drawn below.
                        "offset" => (PadShape::Round, d, d, false),
                        "square" => (PadShape::Rectangle, d, d, false),
                        "octagon" => (PadShape::Rectangle, d, d, true),
                        // A long pad is a stadium as high as its diameter and longer along
                        // its own x axis by the psElongationLong rule (100% when the rule is
                        // missing): Fusion's own 3D export of f04-tht draws 2 x diameter.
                        "long" => (PadShape::Oval, d * long_factor, d, false),
                        other => {
                            name_or_count(
                                &mut named_shapes,
                                format!(
                                    "{}: unsupported pad shape {}",
                                    super::pour::short(&owner),
                                    super::pour::short(other)
                                ),
                                "more pad(s) of an unsupported shape omitted",
                                &mut dropped,
                                out,
                            );
                            continue;
                        }
                    }
                } else {
                    let r = a
                        .get("roundness")
                        .map(|v| num(v))
                        .transpose()?
                        .unwrap_or(0.0);
                    if !(0.0..=100.0).contains(&r) {
                        return Err(invalid("invalid SMD roundness"));
                    }
                    let (dx, dy) = (positive(a, "dx")?, positive(a, "dy")?);
                    let (radius_ratio, assumed) = corners.ratio(r, dx.min(dy));
                    match assumed {
                        super::roundness::Assumed::Minimum => by_minimum += 1,
                        super::roundness::Assumed::OwnBelow => own_below += 1,
                        super::roundness::Assumed::No => (),
                    }
                    (PadShape::RoundedRectangle { radius_ratio }, dx, dy, false)
                };
                let layers: Vec<usize> = if through {
                    vec![*all_copper.get_or_insert_with(|| {
                        out.board.layers.push(Layer {
                            name: "all copper layers".into(),
                            kind: LayerKind::Copper,
                            side: None,
                            position: None,
                            purpose: None,
                            pair: None,
                            counts: None,
                        });
                        out.board.layers.len() - 1
                    })]
                } else {
                    let mut id: u8 = get(a, "layer")?.parse().map_err(invalid)?;
                    if mirror {
                        id = match id {
                            1 => 16,
                            16 => 1,
                            _ => id,
                        };
                    }
                    match ids.iter().position(|v| *v == id) {
                        Some(i) => vec![i],
                        None => {
                            name_or_count(
                                &mut named_layers,
                                format!(
                                    "{}: SMD on unstacked layer {id}",
                                    super::pour::short(&owner)
                                ),
                                "more SMD(s) on unstacked layers omitted",
                                &mut dropped,
                                out,
                            );
                            continue;
                        }
                    }
                };
                // A through pad's copper on the inner layers is a ring by the inner rule,
                // whatever its saved size and shape ("Pad rings" in the format notes).
                let inner: Vec<(usize, Vec<Contour>)> = if through && ids.len() > 2 {
                    let ring = ring_rule(
                        positive(a, "drill")?,
                        rules,
                        ["rvPadInner", "rlMinPadInner", "rlMaxPadInner"],
                    );
                    match ring {
                        Ok(diameter) => (1..ids.len().saturating_sub(1))
                            .map(|layer| (layer, vec![circle(at, diameter / 2.0)]))
                            .collect(),
                        Err(_) => {
                            unruled += 1;
                            Vec::new()
                        }
                    }
                } else {
                    Vec::new()
                };
                rings = rings.saturating_add(inner.len());
                if rings > LIMIT {
                    return Err(invalid("inner pad ring limit exceeded"));
                }
                for layer in layers {
                    expanded += 1;
                    if expanded > LIMIT {
                        return Err(invalid("expanded pad limit exceeded"));
                    }
                    // A pad that no plain shape describes is drawn as its outline.
                    let outline = if oct {
                        let k = (2.0_f64.sqrt() - 1.0) * sx / 2.0;
                        let h = sx / 2.0;
                        let pts = [
                            (-k, -h),
                            (k, -h),
                            (h, -k),
                            (h, k),
                            (k, h),
                            (-k, h),
                            (-h, k),
                            (-h, -k),
                        ];
                        let mut segments = Vec::new();
                        for (a, b) in pts.iter().zip(pts.iter().cycle().skip(1)).take(8) {
                            segments.push(Segment::Line {
                                from: transform(Point { x: a.0, y: a.1 }, at, rotation, false),
                                to: transform(Point { x: b.0, y: b.1 }, at, rotation, false),
                            });
                        }
                        Some(Contour { segments })
                    } else if through && a.get("shape").is_some_and(|v| v == "offset") {
                        crate::offset_pads::outline(
                            point(a)?,
                            pa,
                            sx,
                            rules,
                            (origin, angle, mirror),
                        )
                    } else {
                        None
                    };
                    // `stop="no"` keeps the pad covered, so it has no opening.
                    let covered = a.get("stop").is_some_and(|v| v == "no");
                    let own = match mask.growth(sx.min(sy)).filter(|_| !covered) {
                        Some(growth) => {
                            if through && growth.below_max {
                                assumed_openings += 1;
                            }
                            Some(growth.by)
                        }
                        None => None,
                    };
                    let item = if let Some(outline) = outline {
                        CopperItem::PolygonPad {
                            number: number.clone(),
                            net: net.clone(),
                            layer,
                            at,
                            shapes: vec![outline],
                            bottom: None,
                            inner: inner.clone(),
                            hole: if through {
                                Some(Hole::Round {
                                    diameter: positive(a, "drill")?,
                                })
                            } else {
                                None
                            },
                            plated: through,
                            owner: Some(owner.clone()),
                            tented: [Some(covered); 2],
                            mask_expansion: [own; 2],
                        }
                    } else {
                        CopperItem::Pad {
                            number: number.clone(),
                            net: net.clone(),
                            layer,
                            at,
                            shape,
                            size_x: sx,
                            size_y: sy,
                            rotation_deg: rotation,
                            bottom: None,
                            inner: inner.clone(),
                            hole: if through {
                                Some(Hole::Round {
                                    diameter: positive(a, "drill")?,
                                })
                            } else {
                                None
                            },
                            plated: through,
                            owner: Some(owner.clone()),
                            tented: [Some(covered); 2],
                            mask_expansion: [own; 2],
                        }
                    };
                    // The place the pad gets in `copper`, by which its paste is kept.
                    let index = out.board.copper.len();
                    if through {
                        holed += 1;
                    } else if a.get("cream").is_some_and(|v| v == "no") {
                        out.board.pad_paste.insert(index, PadPaste::Off);
                    } else if let Some(side) = out.board.layers.get(layer).and_then(|l| l.side) {
                        let mut attrs = Attrs::new();
                        attrs.insert(
                            "layer".into(),
                            if side == Side::Top { "31" } else { "32" }.into(),
                        );
                        match super::silk::layer(&attrs, false, ids, &BTreeSet::new(), out) {
                            Ok(paste_layer) => {
                                // A layer map may send the cream layer to another role; the
                                // opening is then drawn there. In a design it is drawn on the
                                // cream layer first, and the pad itself has no paste.
                                let leaves = drawings.contains(&paste_layer);
                                if leaves {
                                    out.board.pad_paste.insert(index, PadPaste::Off);
                                }
                                let on_paste = out.board.layers.get(paste_layer).is_some_and(|l| {
                                    l.kind == LayerKind::Paste && l.side == Some(side)
                                });
                                let rule = mask.paste(sx.min(sy));
                                smallest_cream +=
                                    usize::from(rule.as_ref().is_some_and(|p| p.by_min));
                                match rule {
                                    Some(p) if on_paste && !leaves => {
                                        // As for the mask: the largest frame is the board's rule.
                                        let paste = if p.below_max {
                                            PadPaste::Own(p.expansion)
                                        } else {
                                            PadPaste::Rule(p.expansion)
                                        };
                                        out.board.pad_paste.insert(index, paste);
                                    }
                                    rule => {
                                        if rule.is_none() {
                                            unframed += 1;
                                        }
                                        let grow = rule.map_or(0.0, |p| p.expansion);
                                        let (x, y) = (sx + 2.0 * grow, sy + 2.0 * grow);
                                        // An opening that shrinks to nothing is no paste.
                                        if x > 0.0 && y > 0.0 {
                                            let radius = match shape {
                                                PadShape::RoundedRectangle { radius_ratio } => {
                                                    x.min(y) * radius_ratio
                                                }
                                                _ => 0.0,
                                            };
                                            out.board.graphics.push(Graphic::Area {
                                                layer: paste_layer,
                                                contour: paste_contour(at, x, y, radius, rotation),
                                                holes: Vec::new(),
                                                owner: Some(owner.clone()),
                                            });
                                        }
                                    }
                                }
                            }
                            Err(_) => {
                                *dropped
                                    .entry("SMD paste openings on omitted layers".into())
                                    .or_default() += 1;
                            }
                        }
                    } else {
                        *dropped
                            .entry("SMD paste openings without a layer side".into())
                            .or_default() += 1;
                    }
                    count_unkept(tag, a, &mut unkept);
                    let quarters = rotation / 90.0;
                    thermal_pads.insert(
                        index,
                        super::pour::thermal::Pad {
                            turned: (quarters - quarters.round()).abs() > 1e-6,
                            off: a.get("thermals").is_some_and(|v| v == "no"),
                            unmeasured: through && a.get("shape").is_some_and(|v| v == "offset"),
                            octagon: oct,
                        },
                    );
                    out.board.copper.push(item);
                }
            }
        }
        for (what, count) in unkept {
            note(&mut out.notes, Severity::Warning, format!("{count} {what}"));
        }
        hatches.note(out);
        for (what, count) in dropped {
            note(&mut out.notes, Severity::Dropped, format!("{count} {what}"));
        }
        if unruled > 0 {
            note(
                &mut out.notes,
                Severity::Warning,
                format!(
                    "{unruled} through pad inner rings omitted: the inner annulus rules are missing or unreadable, so these pads have their outer shape on inner layers too"
                ),
            );
        }
        out.notes.extend(field_tally.notes());
        let repeats = names.values().filter(|n| **n > 1).count();
        if repeats > 0 {
            note(
                &mut out.notes,
                Severity::Warning,
                format!("{repeats} repeated designators; every element retained"),
            );
        }
        for (count, place) in [(bad_holes, "board"), (bad_package_holes, "package")] {
            if count > 0 {
                note(
                    &mut out.notes,
                    Severity::Dropped,
                    format!("{count} invalid {place} holes omitted"),
                );
            }
        }
        if self.contested_contacts > 0 {
            note(
                &mut out.notes,
                Severity::Warning,
                format!(
                    "{} pads are listed in more than one signal; read without a net",
                    self.contested_contacts
                ),
            );
        }
        if assumed > 0 {
            note(
                &mut out.notes,
                Severity::Info,
                format!(
                    "{assumed} pads without diameter approximated as 1.5 times drill; the board has no readable annulus rules for pads"
                ),
            );
        }
        if ruled > 0 {
            note(
                &mut out.notes,
                Severity::Info,
                format!(
                    "{ruled} pad diameters taken from the outer annulus rules (missing or smaller saved diameter)"
                ),
            );
        }
        if uneven_rings > 0 {
            note(
                &mut out.notes,
                Severity::Warning,
                format!(
                    "{uneven_rings} pad(s) have the ring of the top annulus rule on both sides; the bottom rule differs or is missing, and is not used"
                ),
            );
        }
        if unframed > 0 {
            note(
                &mut out.notes,
                Severity::Dropped,
                format!(
                    "{unframed} solder paste opening(s) are drawn at the size of their pads, and the paste of those pads is unknown: a cream frame rule that is missing or invalid is omitted"
                ),
            );
        }
        if smallest_cream > 0 {
            note(
                &mut out.notes,
                Severity::Info,
                format!(
                    "{smallest_cream} surface pad(s) have the smallest cream frame of the rules as the edge of their paste opening: we assume that mlMinCreamFrame limits it from below, as mlMaxCreamFrame does from above"
                ),
            );
        }
        if by_minimum > 0 {
            note(
                &mut out.notes,
                Severity::Info,
                format!(
                    "{by_minimum} surface pad(s) take their corner radius from srMinRoundness: we assume that it works as srMaxRoundness does, which is measured"
                ),
            );
        }
        if own_below > 0 {
            note(
                &mut out.notes,
                Severity::Info,
                format!(
                    "{own_below} surface pad(s) have a roundness of their own below the board's: we keep the pad's own, and have not measured which one Eagle takes"
                ),
            );
        }
        if assumed_openings > 0 {
            note(
                &mut out.notes,
                Severity::Info,
                format!(
                    "{assumed_openings} drilled pad(s) or open via(s) get less than the largest stop frame: we assume that mvStopFrame multiplies the diameter of their ring, as it does the smaller side of a surface pad"
                ),
            );
        }
        // Holes without a pad are the only unplated items here.
        let bare_holes = out
            .board
            .copper
            .iter()
            .filter(|c| {
                matches!(
                    c,
                    CopperItem::Pad {
                        plated: false,
                        hole: Some(_),
                        ..
                    }
                )
            })
            .count();
        if mask.varies() && bare_holes > 0 {
            note(
                &mut out.notes,
                Severity::Info,
                format!(
                    "{bare_holes} hole(s) without a pad get the largest stop frame as their mask opening: no measurement shows what Eagle does there"
                ),
            );
        }
        if holed > 0 {
            note(
                &mut out.notes,
                Severity::Info,
                format!(
                    "{holed} pad(s) with a hole: whether they get solder paste is not read, and no paste opening is drawn for them"
                ),
            );
        }
        let mut pour_settings = self.pour_settings;
        pour_settings.pads = thermal_pads;
        super::pour::draw(self.pours, ids, rules, pour_settings, &mut copied, out)?;
        unused_signals(&self.signals, out);
        Ok(())
    }
}

/// Names the signals that no copper and no pour is on: the board model has a net only where
/// something is on it.
fn unused_signals(signals: &BTreeSet<String>, out: &mut ReadOutcome) {
    /// How many the note names, and how much of each name.
    const NAMED: usize = 10;
    const LETTERS: usize = 100;
    let copper = out.board.copper.iter().filter_map(CopperItem::net);
    let pours = out.board.pours.iter().filter_map(|p| p.net.as_deref());
    let used: BTreeSet<&str> = copper.chain(pours).collect();
    let unused: Vec<&String> = signals
        .iter()
        .filter(|name| !used.contains(name.as_str()))
        .collect();
    if unused.is_empty() {
        return;
    }
    let names: Vec<String> = unused
        .iter()
        .take(NAMED)
        .map(|name| name.chars().take(LETTERS).collect())
        .collect();
    let more = match unused.len().saturating_sub(NAMED) {
        0 => String::new(),
        more => format!(", and {more} more"),
    };
    let message = format!(
        "{} signal(s) omitted, because no copper that we read is on them: {}{more}",
        unused.len(),
        names.join(", ")
    );
    note(&mut out.notes, Severity::Dropped, message);
}

pub(super) fn rule_length(s: &str) -> Result<f64, ReadError> {
    if let Some(v) = s.strip_suffix("mil") {
        Ok(num(v)? * 0.0254)
    } else if let Some(v) = s.strip_suffix("mm") {
        num(v)
    } else {
        Err(invalid("unknown annulus unit"))
    }
}
fn free_hole(
    a: &Attrs,
    at: Point,
    owner: Option<String>,
    all: &mut Option<usize>,
    out: &mut ReadOutcome,
) -> Result<(), ReadError> {
    let diameter = positive(a, "drill")?;
    let layer = *all.get_or_insert_with(|| {
        out.board.layers.push(Layer {
            name: "all copper layers".into(),
            kind: LayerKind::Copper,
            side: None,
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        });
        out.board.layers.len() - 1
    });
    out.board.copper.push(CopperItem::Pad {
        number: None,
        net: None,
        layer,
        at,
        shape: PadShape::Round,
        size_x: diameter,
        size_y: diameter,
        rotation_deg: 0.0,
        bottom: None,
        inner: Vec::new(),
        hole: Some(Hole::Round { diameter }),
        plated: false,
        owner,
        tented: [None; 2],
        mask_expansion: [None; 2],
    });
    Ok(())
}

/// Whether a shape on a copper layer only cuts out a pour, so that it is no copper itself.
pub(super) fn cuts_out(tag: &str, a: &Attrs) -> bool {
    tag == "polygon"
        && a.get("pour").is_some_and(|v| v == "cutout")
        && a.get("layer")
            .and_then(|v| v.parse::<u8>().ok())
            .is_some_and(|v| (1..=16).contains(&v))
}

// Only package shapes observed in the public boards are interpreted here. The error is the
// reason the shape is left out, counted in a note.
#[allow(clippy::too_many_arguments)]
fn package_graphic(
    tag: &str,
    a: &Attrs,
    vertices: &[Attrs],
    ids: &[u8],
    origin: Point,
    angle: f64,
    mirror: bool,
    owner: &str,
) -> Result<Vec<Graphic>, String> {
    let saved: u8 = get(a, "layer")
        .ok()
        .and_then(|v| v.parse().ok())
        .ok_or("with an invalid layer")?;
    if !(1..=16).contains(&saved) {
        return Err(format!("on noncopper layer {saved}"));
    }
    if cuts_out(tag, a) {
        return Err("that cut out a pour".into());
    }
    // A mirrored part moves to the opposite copper layer: 1 and 16, 2 and 15, and so on.
    let id = if mirror { 17 - saved } else { saved };
    let layer = ids
        .iter()
        .position(|v| *v == id)
        .ok_or_else(|| format!("on unstacked copper layer {id}"))?;
    shape(tag, a, vertices, layer, origin, angle, mirror, owner)
        .map_err(|_| "with invalid geometry".to_string())
}

#[allow(clippy::too_many_arguments)]
pub(super) fn shape(
    tag: &str,
    a: &Attrs,
    vertices: &[Attrs],
    layer: usize,
    origin: Point,
    angle: f64,
    mirror: bool,
    owner: &str,
) -> Result<Vec<Graphic>, ReadError> {
    let tx = |p| transform(p, origin, angle, mirror);
    let edge = |a: Point, b: Point, curve: f64| {
        segment(&Edge {
            a: tx(a),
            b: tx(b),
            curve: if mirror { -curve } else { curve },
            width: None,
        })
    };
    let xy = |x, y| -> Result<Point, ReadError> {
        Ok(Point {
            x: n(a, x)?,
            y: n(a, y)?,
        })
    };
    if tag == "wire" {
        return Ok(vec![Graphic::Path {
            layer,
            contour: Contour {
                segments: vec![edge(
                    xy("x1", "y1")?,
                    xy("x2", "y2")?,
                    a.get("curve").map(|v| num(v)).transpose()?.unwrap_or(0.0),
                )?],
            },
            width: positive(a, "width")?,
            owner: Some(owner.into()),
        }]);
    }
    let mut segments = Vec::new();
    if tag == "rectangle" {
        let p = xy("x1", "y1")?;
        let q = xy("x2", "y2")?;
        let points = crate::rectangles::corners(p, q, a)?;
        for (p, q) in points.iter().zip(points.iter().cycle().skip(1)).take(4) {
            segments.push(edge(*p, *q, 0.0)?);
        }
    } else {
        // Drop a vertex within 0.001 mm of the one kept before it, and a closing vertex on the
        // first: Tiny AVR's flame logo has an edge of 0.0001 mm, too short for one segment.
        let mut kept: Vec<(Point, f64)> = Vec::new();
        for v in vertices {
            let at = point(v)?;
            let curve = v.get("curve").map(|c| num(c)).transpose()?.unwrap_or(0.0);
            if kept.last().is_some_and(|(p, _)| near(*p, at)) {
                continue;
            }
            kept.push((at, curve));
        }
        while kept.len() > 1
            && kept
                .first()
                .zip(kept.last())
                .is_some_and(|(a, b)| near(a.0, b.0))
        {
            kept.pop();
        }
        if kept.len() < 3 {
            return Err(invalid("short polygon"));
        }
        for (p, q) in kept
            .iter()
            .zip(kept.iter().cycle().skip(1))
            .take(kept.len())
        {
            segments.push(edge(p.0, q.0, p.1)?);
        }
    }
    let contour = Contour { segments };
    let mut out = Vec::new();
    // A package polygon's width strokes its edge (Artemis 0.0254, LiPo 0.0127, MicroMod 0.05):
    // the copper reaches half of it past the vertices.
    if tag == "polygon" {
        if let Some(width) = a.get("width").map(|v| num(v)).transpose()? {
            if width > 0.0 {
                out.push(Graphic::Path {
                    layer,
                    contour: contour.clone(),
                    width,
                    owner: Some(owner.into()),
                });
            }
        }
    }
    out.insert(
        0,
        Graphic::Area {
            layer,
            contour,
            holes: Vec::new(),
            owner: Some(owner.into()),
        },
    );
    Ok(out)
}

// A pad-sized stencil opening, with the same rounded corners and placement as copper.
pub(super) fn paste_contour(at: Point, sx: f64, sy: f64, radius: f64, rotation: f64) -> Contour {
    let x = sx / 2.0;
    let y = sy / 2.0;
    let mut segments = Vec::new();
    let tx = |x, y| transform(Point { x, y }, at, rotation, false);
    for (cx, cy, start) in [
        (x - radius, y - radius, 0.0_f64),
        (-x + radius, y - radius, 90.0),
        (-x + radius, -y + radius, 180.0),
        (x - radius, -y + radius, 270.0),
    ] {
        if radius > 0.0 {
            segments.push(Segment::Arc {
                center: tx(cx, cy),
                radius,
                start_deg: start + rotation,
                end_deg: start + 90.0 + rotation,
                clockwise: false,
            });
        }
        let angle = (start + 90.0).to_radians();
        let from = tx(cx + radius * angle.cos(), cy + radius * angle.sin());
        let (nx, ny) = match start as u16 {
            0 => (-x + radius, y),
            90 => (-x, -y + radius),
            180 => (x - radius, -y),
            _ => (x, y - radius),
        };
        let to = tx(nx, ny);
        if from != to {
            segments.push(Segment::Line { from, to });
        }
    }
    Contour { segments }
}

#[cfg(test)]
mod ring_version_tests {
    use super::keeps_saved_rings;

    #[test]
    fn saved_rings_are_kept_from_version_9_7_on() {
        for kept in ["9.7", "9.7.0", "9.10.1", "10.0", "11"] {
            assert!(keeps_saved_rings(kept), "{kept}");
        }
        for raised in ["9.6.2", "9.2.2", "9", "7.7.0", "", "x.7"] {
            assert!(!keeps_saved_rings(raised), "{raised}");
        }
    }
}

#[cfg(test)]
#[path = "polygon_tests.rs"]
mod polygon_tests;
