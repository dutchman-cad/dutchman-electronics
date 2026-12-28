//! Bounded reader derived from our CC0 exports; see docs/ipc2581/format-notes.md.
mod copper;
mod layers;
mod mapping;
mod outlines;
mod parts;
use board_model::*;
use quick_xml::{events::Event, Reader, XmlVersion};
use std::collections::{BTreeMap, BTreeSet};

/// Most exact outline edges (Edge.Cuts lines and arcs) we chain; chaining is quadratic.
const MAX_EXACT_EDGES: usize = 20_000;
/// Most contour-by-point tests when choosing the outer contour.
const MAX_OUTLINE_WORK: usize = 50_000_000;
/// The longest name we accept. Many elements repeat or stand for the name of another, so a long
/// one would be copied and compared for each of them.
const MAX_NAME_BYTES: usize = 4096;
/// The drawings that a package has beside its outline.
const ASSEMBLY_DRAWINGS: &str =
    "package assembly drawings (only those on the file's own layers are read)";
/// The longest number we read. A line description's width is read again for each line that uses it.
const MAX_NUMBER_BYTES: usize = 1024;
/// The most different names from the file that notes give, and the most characters of each. The rest
/// share one note.
const MAX_NAMED: usize = 1000;
const MAX_NAMED_CHARS: usize = 200;
/// The attributes that hold such names.
const NAMES: [&str; 20] = [
    "OEMDesignNumber",
    "OEMDesignNumberRef",
    "componentRef",
    "fromLayer",
    "geometry",
    "id",
    "layerFunction",
    "layerOrGroupRef",
    "layerRef",
    "name",
    "net",
    "number",
    "packageRef",
    "padstackDefRef",
    "pin",
    "platingStatus",
    "polarity",
    "refDes",
    "side",
    "toLayer",
];
#[derive(Debug, Default)]
pub struct Ipc2581;
fn bad(s: impl ToString) -> ReadError {
    ReadError::Invalid(s.to_string())
}
/// A limit on work or on copies, spent while the work is done, so that a small file whose elements
/// multiply each other is refused early.
struct Budget {
    left: usize,
    /// What to say when nothing is left.
    over: &'static str,
}
impl Budget {
    fn new(most: usize, over: &'static str) -> Self {
        Self { left: most, over }
    }
    fn spend(&mut self, n: usize) -> Result<(), ReadError> {
        self.left = self.left.checked_sub(n).ok_or_else(|| bad(self.over))?;
        Ok(())
    }
    /// A copy of a text, spending its bytes.
    fn copy(&mut self, text: &str) -> Result<String, ReadError> {
        self.spend(text.len())?;
        Ok(text.to_string())
    }
    fn copy_some(&mut self, text: Option<&String>) -> Result<Option<String>, ReadError> {
        text.map(|t| self.copy(t)).transpose()
    }
}
/// The attributes of one element, and the millimeters in one unit of its lengths.
#[derive(Clone, Default)]
struct Attrs {
    values: BTreeMap<String, String>,
    /// [`Units::open`] sets it. `None` until the file has stated a unit for this element.
    mm: Option<f64>,
}
impl std::ops::Deref for Attrs {
    type Target = BTreeMap<String, String>;
    fn deref(&self) -> &Self::Target {
        &self.values
    }
}
/// The millimeters in one unit. KiCad 10.0.9 writes `MILLIMETER` for `--units mm` and `INCH` for
/// `--units in` (`tests/twins`). Another unit has no proof and is refused.
fn mm_in(unit: &str) -> Result<f64, ReadError> {
    match unit {
        "MILLIMETER" => Ok(1.0),
        "INCH" => Ok(25.4),
        _ => Err(bad(format!(
            "unsupported units {unit} (MILLIMETER and INCH are read)"
        ))),
    }
}
/// Follows which unit the file states where. Each dictionary of sizes states its own, and
/// `CadHeader` states the one of the layers, the stack, and the board after it.
#[derive(Default)]
struct Units {
    cad: Option<f64>,
    /// The open elements that state a unit of their own, with their depth.
    own: Vec<(usize, f64)>,
    depth: usize,
}
impl Units {
    /// Takes note of a start tag and gives its attributes their unit.
    fn open(&mut self, name: &str, a: &mut Attrs, empty: bool) -> Result<(), ReadError> {
        let stated = a.get("units").map(|unit| mm_in(unit)).transpose()?;
        match (name, stated) {
            ("CadHeader", None) => return Err(bad("CadHeader states no units")),
            ("CadHeader", Some(mm)) => {
                // A second header with another unit leaves open which one the board uses.
                if self.cad.is_some_and(|cad| cad.to_bits() != mm.to_bits()) {
                    return Err(bad("CadHeader states two different units"));
                }
                self.cad = Some(mm);
            }
            (_, Some(mm)) if !empty => self.own.push((self.depth, mm)),
            // Its sizes would have a unit that we can only guess.
            ("DictionaryStandard" | "DictionaryUser" | "DictionaryLineDesc", None) if !empty => {
                return Err(bad(format!("{name} states no units")));
            }
            _ => (),
        }
        a.mm = stated.or(self.own.last().map(|(_, mm)| *mm)).or(self.cad);
        if !empty {
            self.depth = self.depth.saturating_add(1);
        }
        Ok(())
    }
    /// Takes note of an end tag.
    fn close(&mut self) {
        self.depth = self.depth.saturating_sub(1);
        if self.own.last().is_some_and(|(at, _)| *at == self.depth) {
            self.own.pop();
        }
    }
}
fn get<'a>(a: &'a Attrs, k: &str) -> Result<&'a str, ReadError> {
    a.get(k)
        .map(String::as_str)
        .ok_or_else(|| bad(format!("missing {k}")))
}
/// The names that the notes give, so that a file of many or long names gets few and short notes.
#[derive(Default)]
struct Named(std::collections::BTreeSet<String>);
impl Named {
    /// The name as a note gives it: its start, or "others" once enough names are given.
    fn shown<'a>(&mut self, name: &'a str) -> &'a str {
        let end = name.char_indices().nth(MAX_NAMED_CHARS).map(|(at, _)| at);
        let name = end.and_then(|at| name.get(..at)).unwrap_or(name);
        if !self.0.contains(name) {
            if self.0.len() >= MAX_NAMED {
                return "others";
            }
            self.0.insert(name.to_string());
        }
        name
    }
}
fn num(s: &str) -> Result<f64, ReadError> {
    if s.len() > MAX_NUMBER_BYTES {
        return Err(bad("number outside limits"));
    }
    let n: f64 = s.parse().map_err(bad)?;
    if !n.is_finite() || n.abs() > 100_000.0 {
        return Err(bad("number outside limits"));
    }
    Ok(n)
}
/// A length or a coordinate, in millimeters: the one place where a unit of the file is converted.
fn length(a: &Attrs, k: &str) -> Result<f64, ReadError> {
    let stated = num(get(a, k)?)?;
    let mm =
        a.mm.ok_or_else(|| bad(format!("{k} comes before any units")))?;
    let value = stated * mm;
    if value.abs() > 100_000.0 {
        return Err(bad("number outside limits"));
    }
    Ok(value)
}
fn point(a: &Attrs, x: &str, y: &str) -> Result<Point, ReadError> {
    Ok(Point {
        x: length(a, x)?,
        y: length(a, y)?,
    })
}
fn attrs(
    e: &quick_xml::events::BytesStart<'_>,
    decoder: quick_xml::encoding::Decoder,
) -> Result<Attrs, ReadError> {
    let mut a = BTreeMap::new();
    for item in e.attributes() {
        let item = item.map_err(bad)?;
        if a.len() >= 64 || item.value.len() > 1_048_576 {
            return Err(bad("attribute limit"));
        }
        let key = std::str::from_utf8(item.key.as_ref()).map_err(bad)?;
        if item.value.len() > MAX_NAME_BYTES && NAMES.contains(&key) {
            return Err(bad(format!("{key} is longer than {MAX_NAME_BYTES} bytes")));
        }
        a.insert(
            key.into(),
            item.decoded_and_normalized_value(XmlVersion::Implicit1_0, decoder)
                .map_err(bad)?
                .into_owned(),
        );
    }
    Ok(Attrs {
        values: a,
        mm: None,
    })
}
fn root(a: &Attrs) -> Result<(), ReadError> {
    if get(a, "xmlns")? != "http://webstds.ipc.org/2581" {
        return Err(bad("unsupported IPC-2581 namespace"));
    }
    let rev = get(a, "revision")?;
    if rev != "C" {
        return Err(ReadError::NotYet(format!("IPC-2581 revision {rev}")));
    }
    Ok(())
}
impl InputFormat for Ipc2581 {
    fn id(&self) -> &'static str {
        "ipc2581"
    }
    fn name(&self) -> &'static str {
        "IPC-2581 board (measured revision C exports)"
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["xml"]
    }
    fn detect(&self, head: &[u8], _: Option<&str>) -> Detection {
        let mut r = Reader::from_reader(head);
        for _ in 0..100 {
            match r.read_event() {
                Ok(Event::Start(e) | Event::Empty(e)) => {
                    return if e.name().as_ref() == b"IPC-2581"
                        && attrs(&e, r.decoder()).and_then(|a| root(&a)).is_ok()
                    {
                        Detection::Yes
                    } else {
                        Detection::No
                    }
                }
                Ok(Event::Decl(_) | Event::Comment(_) | Event::Text(_)) => (),
                _ => break,
            }
        }
        Detection::No
    }
    fn lists_layers(&self) -> bool {
        true
    }
    fn layers(&self, bytes: &[u8]) -> Result<Vec<LayerListing>, ReadError> {
        let mut out = self.read(bytes)?;
        layers::inventory(bytes, &mut out)
    }
    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        self.read_mapped(bytes, &LayerMap::default())
    }
    fn read_mapped(&self, bytes: &[u8], mapping: &LayerMap) -> Result<ReadOutcome, ReadError> {
        read(
            bytes,
            Want {
                map: mapping,
                design: false,
            },
        )
    }
}
impl Ipc2581 {
    /// Reads a board as [`InputFormat::read_mapped`] does, and also the drawings on its courtyard,
    /// assembly, and documentation layers and the outline of each part's package. Each stays on a
    /// layer of kind [`LayerKind::Other`]. A design file keeps them; the solid of a board does not
    /// show them.
    pub fn read_for_design(
        &self,
        bytes: &[u8],
        mapping: &LayerMap,
    ) -> Result<ReadOutcome, ReadError> {
        read(
            bytes,
            Want {
                map: mapping,
                design: true,
            },
        )
    }
}
/// What to read beside the copper, mask, paste, and silkscreen.
#[derive(Clone, Copy)]
struct Want<'a> {
    map: &'a LayerMap,
    /// The drawings of every other layer too, for a conversion to another program's design.
    design: bool,
}
impl Want<'_> {
    /// Whether the artwork of a layer that a plain read leaves out is wanted.
    fn artwork(&self, layer: &Layer, function: &str) -> bool {
        layer.kind == LayerKind::Other
            && !holds_no_drawings(function)
            && (self.design || self.map.names(layer))
    }
}
/// The functions of our exports whose layers hold drills, sheets, or marks of vias, not drawings.
/// What they say is read as holes, thicknesses, and protection of vias.
fn holds_no_drawings(function: &str) -> bool {
    matches!(
        function,
        "DRILL" | "ROUT" | "HOLEFILL" | "COATINGCOND" | "COATINGNONCOND" | "DIELPREG" | "DIELCORE"
    )
}
/// The layer of the model for a declared one, without its place in the stack.
fn layer_of(name: String, function: &str, side: Option<Side>) -> Layer {
    let (kind, purpose) = match function {
        "CONDUCTOR" => (LayerKind::Copper, None),
        "SOLDERMASK" => (LayerKind::SolderMask, None),
        "SOLDERPASTE" => (LayerKind::Paste, None),
        "SILKSCREEN" => (LayerKind::Silkscreen, None),
        "BOARD_OUTLINE" => (LayerKind::Outline, None),
        "GLUE" => (LayerKind::Other, Some(LayerPurpose::GluePoints)),
        "COURTYARD" => (LayerKind::Other, Some(LayerPurpose::Courtyard)),
        "ASSEMBLY" => (LayerKind::Other, Some(LayerPurpose::Assembly)),
        other => (
            LayerKind::Other,
            Some(LayerPurpose::Other(other.to_lowercase())),
        ),
    };
    Layer {
        name,
        kind,
        side,
        position: None,
        purpose,
        pair: None,
        counts: None,
    }
}
fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) < 0.001
}
fn polygon(points: &[Point]) -> Result<Contour, ReadError> {
    if points.len() < 4
        || !points
            .first()
            .zip(points.last())
            .is_some_and(|(a, b)| near(*a, *b))
    {
        return Err(bad("open profile"));
    }
    Ok(Contour {
        segments: points
            .windows(2)
            .filter_map(|w| w.first().zip(w.get(1)))
            .map(|(a, b)| Segment::Line { from: *a, to: *b })
            .collect(),
    })
}
fn contains(contour: &Contour, point: Point) -> bool {
    let mut inside = false;
    for segment in &contour.segments {
        if let Segment::Line { from, to } = segment {
            if (from.y > point.y) != (to.y > point.y)
                && point.x < (to.x - from.x) * (point.y - from.y) / (to.y - from.y) + from.x
            {
                inside = !inside;
            }
        }
    }
    inside
}
fn winding(c: &mut Contour, positive: bool) {
    let area: f64 = c
        .segments
        .iter()
        .map(|s| match *s {
            Segment::Line { from, to } => (from.x * to.y - to.x * from.y) / 2.0,
            Segment::Arc {
                center,
                radius,
                start_deg,
                end_deg,
                ..
            } => {
                let a = start_deg.to_radians();
                let b = end_deg.to_radians();
                let sweep = s.sweep_deg().unwrap_or(0.0).to_radians();
                (center.x * radius * (b.sin() - a.sin())
                    + center.y * radius * (a.cos() - b.cos())
                    + radius * radius * sweep)
                    / 2.0
            }
        })
        .sum();
    if (area > 0.0) != positive {
        c.segments.reverse();
        for s in &mut c.segments {
            match s {
                Segment::Line { from, to } => std::mem::swap(from, to),
                Segment::Arc {
                    start_deg,
                    end_deg,
                    clockwise,
                    ..
                } => {
                    std::mem::swap(start_deg, end_deg);
                    *clockwise = !*clockwise;
                }
            }
        }
    }
}
/// A vertex of an outline contour: the contour's place (0 is the outer one), how often the contour
/// had been replaced when it was added, and the point.
type Vertex = (usize, usize, Point);
/// The vertices of the outline's contours by cell, so that a chain of exact edges finds its contour
/// without a walk over all of them.
#[derive(Default)]
struct Vertices {
    cells: BTreeMap<(i64, i64), Vec<Vertex>>,
    replaced: BTreeMap<usize, usize>,
}
impl Vertices {
    /// How far apart, in mm, a chain's start and its profile vertex may lie.
    const REACH: f64 = 0.01;
    /// Cells are twice as wide, so what is in reach lies in the same cell or one beside it.
    fn cell(p: Point) -> (i64, i64) {
        (
            (p.x / (2.0 * Self::REACH)).floor() as i64,
            (p.y / (2.0 * Self::REACH)).floor() as i64,
        )
    }
    fn add(&mut self, contour: usize, c: &Contour) {
        let version = self.replaced.get(&contour).copied().unwrap_or(0);
        for s in &c.segments {
            if let Segment::Line { from, .. } = s {
                let list = self.cells.entry(Self::cell(*from)).or_default();
                list.push((contour, version, *from));
            }
        }
    }
    /// Puts `c` in the place of `contour`, whose earlier vertices no longer count.
    fn replace(&mut self, contour: usize, c: &Contour) {
        let version = self.replaced.entry(contour).or_default();
        *version = version.saturating_add(1);
        self.add(contour, c);
    }
    /// The first contour with a vertex in reach of `p`. Each vertex looked at spends one of `tests`.
    fn first_near(&self, p: Point, tests: &mut Budget) -> Result<Option<usize>, ReadError> {
        let (x, y) = Self::cell(p);
        let mut found: Option<usize> = None;
        for dx in [-1i64, 0, 1] {
            for dy in [-1i64, 0, 1] {
                let Some(list) = self
                    .cells
                    .get(&(x.saturating_add(dx), y.saturating_add(dy)))
                else {
                    continue;
                };
                tests.spend(list.len())?;
                for (contour, version, from) in list {
                    if found.is_none_or(|f| *contour < f)
                        && self.replaced.get(contour).copied().unwrap_or(0) == *version
                        && (from.x - p.x).hypot(from.y - p.y) < Self::REACH
                    {
                        found = Some(*contour);
                    }
                }
            }
        }
        Ok(found)
    }
}
fn read(bytes: &[u8], want: Want<'_>) -> Result<ReadOutcome, ReadError> {
    if bytes.len() > MAX_INPUT_BYTES.min(128 * 1024 * 1024) {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let mut r = Reader::from_reader(bytes);
    let mut path: Vec<String> = Vec::new();
    let mut out = ReadOutcome::default();
    let mut seen = false;
    let mut events = 0usize;
    let mut profiles = 0usize;
    let mut points = 0usize;
    let mut units_seen = false;
    let mut units = Units::default();
    let mut steps = 0usize;
    let mut loops: Vec<Vec<Point>> = Vec::new();
    let mut layers = BTreeMap::<String, (String, Option<Side>)>::new();
    let mut layer_order = Vec::new();
    let mut stack = Vec::<(usize, String, f64)>::new();
    let mut unknown = BTreeMap::<String, usize>::new();
    let mut dropped = BTreeMap::<String, usize>::new();
    let mut named = Named::default();
    let mut edge_layer = false;
    let mut feature_kind = String::new();
    // The open LayerFeature is artwork that only this read wants.
    let mut artwork = false;
    // The layers whose pads `copper` reads as via protection, whether the layer that is being read
    // is one of them, and whether the pads of its set are read.
    let mut protection_layers = BTreeSet::<String>::new();
    let mut protects = false;
    let mut protects_set = false;
    let mut edges = Vec::<(Point, Point, Segment)>::new();
    let mut circle_defs = BTreeMap::<String, f64>::new();
    let mut definition = String::new();
    let mut location = Point { x: 0.0, y: 0.0 };
    let mut circles = Vec::new();
    loop {
        let event = r.read_event().map_err(bad)?;
        events = events.checked_add(1).ok_or_else(|| bad("event overflow"))?;
        if events > 4_000_000 || event.as_ref().len() > 1_048_576 {
            return Err(bad("XML event/token limit"));
        }
        match event {
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(event, Event::Empty(_));
                if path.len() >= 64 {
                    return Err(bad("XML depth limit"));
                }
                let name = std::str::from_utf8(e.name().as_ref())
                    .map_err(bad)?
                    .to_string();
                let mut a = attrs(e, r.decoder())?;
                units.open(&name, &mut a, empty)?;
                if path.is_empty() {
                    if seen || name != "IPC-2581" {
                        return Err(bad("expected one IPC-2581 root"));
                    }
                    root(&a)?;
                    seen = true;
                }
                let parent = path.last().map(String::as_str);
                let in_profile = path.iter().any(|s| s == "Profile");
                let mut used = false;
                match name.as_str() {
                    "CadHeader" => units_seen = true,
                    "Step" => {
                        steps += 1;
                        if steps > 1 || get(&a, "type")? != "BOARD" {
                            return Err(bad("multiple steps or panel unsupported"));
                        }
                        out.board.name = get(&a, "name")?.into();
                        used = true;
                    }
                    "Profile" => {
                        profiles += 1;
                        if profiles > 1 {
                            return Err(bad("multiple profiles unsupported"));
                        }
                        used = true;
                    }
                    "Polygon" | "Cutout" if in_profile => {
                        if loops.len() >= 4096 {
                            return Err(bad("contour limit"));
                        }
                        loops.push(Vec::new());
                        used = true;
                    }
                    "PolyBegin" | "PolyStepSegment" if in_profile => {
                        let p = point(&a, "x", "y")?;
                        let v = loops
                            .last_mut()
                            .ok_or_else(|| bad("point outside contour"))?;
                        points += 1;
                        if points > 400_000 {
                            return Err(bad("contour point limit"));
                        }
                        v.push(p);
                        used = true;
                    }
                    "Layer" if parent == Some("CadData") => {
                        if layers.len() >= 100_000 {
                            return Err(bad("layer limit"));
                        }
                        let side = match a.get("side").map(String::as_str) {
                            Some("TOP") => Some(Side::Top),
                            Some("BOTTOM") => Some(Side::Bottom),
                            _ => None,
                        };
                        if layers
                            .insert(
                                get(&a, "name")?.into(),
                                (get(&a, "layerFunction")?.into(), side),
                            )
                            .is_some()
                        {
                            return Err(bad("duplicate layer"));
                        }
                        if matches!(
                            a.get("layerFunction").map(String::as_str),
                            Some("HOLEFILL" | "COATINGCOND")
                        ) && a.get("polarity").is_some_and(|p| p == "POSITIVE")
                            && a.contains_key("side")
                        {
                            protection_layers.insert(get(&a, "name")?.into());
                        }
                        layer_order.push(get(&a, "name")?.to_string());
                        used = true;
                    }
                    "Stackup" => {
                        if out.board.thickness.is_some() {
                            return Err(bad("multiple stacks"));
                        }
                        let thickness = length(&a, "overallThickness")?;
                        if thickness <= 0.0 {
                            return Err(bad("nonpositive overall thickness"));
                        }
                        out.board.thickness = Some(thickness);
                        used = true;
                    }
                    "StackupLayer" => {
                        if stack.len() >= 100_000 {
                            return Err(bad("stack limit"));
                        }
                        stack.push((
                            get(&a, "sequence")?.parse().map_err(bad)?,
                            get(&a, "layerOrGroupRef")?.into(),
                            length(&a, "thickness")?,
                        ));
                        used = true;
                    }
                    "LayerFeature" => {
                        let id = get(&a, "layerRef")?;
                        let declared = layers.get(id);
                        feature_kind = declared.map(|(r, _)| r.clone()).unwrap_or_default();
                        artwork = declared.is_some_and(|(function, side)| {
                            want.artwork(&layer_of(id.into(), function, *side), function)
                        });
                        edge_layer = a.get("layerRef").is_some_and(|s| s == "Edge.Cuts");
                        protects = protection_layers.contains(get(&a, "layerRef")?);
                        protects_set = protects;
                    }
                    "Set" if protects => {
                        protects_set = a.get("polarity").is_none_or(|p| p == "POSITIVE");
                    }
                    // `copper` reads it, or counts it as a record that cannot be read.
                    "Pad" if protects_set => used = true,
                    "EntryUser" => {
                        definition = get(&a, "id")?.into();
                    }
                    "Circle" if path.iter().any(|s| s == "EntryUser") => {
                        // An unusable size is counted with the dictionary shapes, in `copper`.
                        let radius = length(&a, "diameter")
                            .ok()
                            .map(|d| d / 2.0)
                            .filter(|r| *r > 0.0);
                        if let Some(radius) = radius {
                            if circle_defs.len() >= 100_000
                                || circle_defs.insert(definition.clone(), radius).is_some()
                            {
                                return Err(bad("excessive or duplicate circle definition"));
                            }
                        }
                    }
                    "Location" if edge_layer => {
                        location = point(&a, "x", "y")?;
                    }
                    "UserPrimitiveRef" if edge_layer => {
                        if let Some(radius) = circle_defs.get(get(&a, "id")?) {
                            circles.push((location, *radius));
                        }
                    }
                    "Line" | "Arc" if edge_layer => {
                        let from = point(&a, "startX", "startY")?;
                        let to = point(&a, "endX", "endY")?;
                        let s = if name == "Line" {
                            Segment::Line { from, to }
                        } else {
                            let center = point(&a, "centerX", "centerY")?;
                            Segment::Arc {
                                center,
                                radius: (from.x - center.x).hypot(from.y - center.y),
                                start_deg: (from.y - center.y)
                                    .atan2(from.x - center.x)
                                    .to_degrees(),
                                end_deg: (to.y - center.y).atan2(to.x - center.x).to_degrees(),
                                clockwise: get(&a, "clockwise")? == "true",
                            }
                        };
                        // A line of no length draws nothing, and alone it matches no contour.
                        if matches!(s, Segment::Line { .. }) && near(from, to) {
                            if !empty {
                                path.push(name);
                            }
                            continue;
                        }
                        // Chaining exact edges compares each with the rest, so their count is
                        // bounded more tightly than profile points.
                        if edges.len() >= MAX_EXACT_EDGES {
                            return Err(bad("exact edge limit"));
                        }
                        edges.push((from, to, s));
                        used = true;
                    }
                    _ => (),
                }
                if feature_kind == "CONDUCTOR"
                    && path.iter().any(|p| p == "LayerFeature")
                    && matches!(
                        name.as_str(),
                        "Set"
                            | "Features"
                            | "UserSpecial"
                            | "Pad"
                            | "Location"
                            | "Xform"
                            | "StandardPrimitiveRef"
                            | "PinRef"
                            | "Line"
                            | "Arc"
                            | "LineDesc"
                            | "Contour"
                            | "Polygon"
                            | "Cutout"
                            | "PolyBegin"
                            | "PolyStepSegment"
                            | "Polyline"
                            | "Outline"
                            | "LineDescRef"
                    )
                {
                    used = true;
                }
                // A fill is read in an outline only.
                if feature_kind == "CONDUCTOR"
                    && name == "FillDesc"
                    && path.iter().any(|p| p == "LayerFeature")
                    && path.iter().any(|p| p == "Outline")
                {
                    used = true;
                }
                if (artwork || matches!(feature_kind.as_str(), "SILKSCREEN" | "SOLDERMASK"))
                    && path.iter().any(|p| p == "LayerFeature")
                    && matches!(
                        name.as_str(),
                        "Line"
                            | "Arc"
                            | "Polyline"
                            | "Outline"
                            | "Polygon"
                            | "Contour"
                            | "Pad"
                            | "LineDescRef"
                            | "NonstandardAttribute"
                    )
                {
                    used = true;
                }
                if artwork && name == "Cutout" {
                    used = true;
                }
                if feature_kind == "SOLDERPASTE"
                    && path.iter().any(|p| p == "LayerFeature")
                    && name == "Pad"
                {
                    used = true;
                }
                if a.contains_key("net") && name != "Set" {
                    let n = dropped
                        .entry("net assignments outside copper sets and electrical grouping".into())
                        .or_default();
                    *n = n.checked_add(1).ok_or_else(|| bad("count overflow"))?;
                }
                // Routed slots and their place, turn and size.
                if name == "SlotCavity"
                    || (path.iter().any(|p| p == "SlotCavity")
                        && matches!(name.as_str(), "Location" | "Xform" | "Oval"))
                {
                    used = true;
                }
                if matches!(
                    name.as_str(),
                    "PadStackDef" | "PadstackHoleDef" | "PadstackPadDef" | "Hole" | "Span"
                ) || (path.iter().any(|p| p == "PadStackDef")
                    && matches!(
                        name.as_str(),
                        "Location" | "StandardPrimitiveRef" | "UserPrimitiveRef"
                    ))
                    || (name == "LayerFeature" && feature_kind == "CONDUCTOR")
                {
                    used = true;
                }
                for key in ["plusTol", "minusTol"] {
                    if a.get(key)
                        .is_some_and(|v| v.parse::<f64>().is_ok_and(|n| n != 0.0))
                    {
                        *dropped
                            .entry(format!("hole tolerances ({key})"))
                            .or_default() += 1;
                    }
                }
                // These bookkeeping records have been checked in our exports; see format-notes.
                if matches!(
                    name.as_str(),
                    "IPC-2581"
                        | "Content"
                        | "FunctionMode"
                        | "StepRef"
                        | "LayerRef"
                        | "Ecad"
                        | "CadData"
                        | "CadHeader"
                        | "StackupGroup"
                        | "HistoryRecord"
                        | "FileRevision"
                        | "SoftwarePackage"
                        | "Certification"
                        | "LogisticHeader"
                        | "Role"
                        | "Enterprise"
                        | "Person"
                ) {
                    used = true;
                }
                // Inside a layer's features, containers and the parts of one feature (its place,
                // transform, line or fill description, shape reference, pin and outline steps) are
                // not features of their own: only the feature itself is counted.
                if (name == "LayerFeature" || path.iter().any(|p| p == "LayerFeature"))
                    && matches!(
                        name.as_str(),
                        "LayerFeature"
                            | "Set"
                            | "Features"
                            | "UserSpecial"
                            | "Location"
                            | "Xform"
                            | "LineDesc"
                            | "FillDesc"
                            | "StandardPrimitiveRef"
                            | "UserPrimitiveRef"
                            | "PinRef"
                            | "PolyBegin"
                            | "PolyStepSegment"
                            | "PolyStepCurve"
                    )
                {
                    used = true;
                }
                if matches!(
                    name.as_str(),
                    "Component" | "Package" | "Pin" | "PickupPoint"
                ) || (path.iter().any(|p| p == "Component" || p == "Pin")
                    && matches!(name.as_str(), "Location" | "Xform" | "StandardPrimitiveRef"))
                    || matches!(
                        name.as_str(),
                        "Bom" | "BomItem" | "RefDes" | "Characteristics"
                    )
                    || (name == "Textual"
                        && a.get("textualCharacteristicName")
                            .is_some_and(|s| s == "Value"))
                    // Every other characteristic of a BOM item is a field of its parts, and the
                    // approved vendor list adds to them.
                    || (name == "Textual"
                        && a.contains_key("textualCharacteristicName")
                        && path.iter().any(|p| p == "BomItem"))
                    || matches!(
                        name.as_str(),
                        "Avl" | "AvlHeader" | "AvlItem" | "AvlVmpn" | "AvlMpn" | "AvlVendor"
                    )
                {
                    used = true;
                }
                // `outlines` draws the packages of a design. Their assembly drawings are counted whole.
                if want.design && path.iter().any(|p| p == "Package") {
                    if name == "AssemblyDrawing" {
                        let n = dropped.entry(ASSEMBLY_DRAWINGS.into()).or_default();
                        *n = n.checked_add(1).ok_or_else(|| bad("count overflow"))?;
                    }
                    used =
                        used || matches!(
                            name.as_str(),
                            "AssemblyDrawing" | "OtherSideView" | "Outline"
                        ) || path
                            .iter()
                            .any(|p| p == "AssemblyDrawing" || p == "Outline");
                }
                if !used {
                    let category = if path.iter().any(|p| p == "Spec") || name == "Spec" {
                        "material properties"
                    } else if path.iter().any(|p| p == "Bom") || name == "Bom" {
                        "BOM entries"
                    } else if path.iter().any(|p| p == "Package" || p == "Component")
                        || matches!(name.as_str(), "Package" | "Component")
                    {
                        "components and packages"
                    } else if path.iter().any(|p| p == "PadStackDef")
                        || (matches!(name.as_str(), "PadStackDef" | "Pad" | "PinRef")
                            // A pad drawn on a mask, paste or coating layer is that layer's
                            // opening, counted with the layer's features below.
                            && !(path.iter().any(|p| p == "LayerFeature")
                                && feature_kind != "CONDUCTOR"))
                    {
                        "pads and padstacks"
                    } else if matches!(name.as_str(), "Hole" | "Span") {
                        "drills and holes"
                    } else if path.iter().any(|p| p == "LayerFeature") || name == "LayerFeature" {
                        match feature_kind.as_str() {
                            "CONDUCTOR" => "copper features",
                            // Our exports of k10-via-protection write a covered via and a tented
                            // one as the same pad on a layer of the same function and side.
                            "COATINGNONCOND" if name == "Pad" => {
                                "pads that cover or tent a via (the file does not say which)"
                            }
                            "SOLDERMASK" | "COATINGNONCOND" => "mask and coating features",
                            "HOLEFILL" | "COATINGCOND" => "via protection features",
                            "SOLDERPASTE" => "paste features",
                            _ => "silkscreen and documentation features",
                        }
                    } else if path.iter().any(|p| p.starts_with("Dictionary"))
                        || name.starts_with("Dictionary")
                    {
                        "reusable graphic definitions"
                    } else if matches!(name.as_str(), "BomRef" | "AvlRef") {
                        "BOM and sourcing references"
                    } else if matches!(name.as_str(), "SpecRef") {
                        "material properties"
                    } else if matches!(name.as_str(), "Datum" | "NonstandardAttribute") {
                        "design metadata"
                    } else {
                        ""
                    };
                    let n = if category.is_empty() {
                        unknown.entry(named.shown(&name).to_string()).or_default()
                    } else {
                        dropped
                            .entry(
                                if matches!(
                                    category,
                                    "copper features" | "pads and padstacks" | "drills and holes"
                                ) {
                                    format!("{category} ({})", named.shown(&name))
                                } else {
                                    category.into()
                                },
                            )
                            .or_default()
                    };
                    *n = n.checked_add(1).ok_or_else(|| bad("count overflow"))?;
                }
                if !empty {
                    path.push(name);
                }
            }
            Event::End(_) => {
                units.close();
                if path.pop().as_deref() == Some("LayerFeature") {
                    edge_layer = false;
                    protects = false;
                    protects_set = false;
                }
            }
            Event::DocType(_) => return Err(bad("DTD and entity declarations forbidden")),
            Event::GeneralRef(e) => {
                let raw = format!("&{};", e.decode().map_err(bad)?);
                quick_xml::escape::unescape(&raw).map_err(bad)?;
            }
            Event::Text(e) => {
                e.xml_content(XmlVersion::Implicit1_0).map_err(bad)?;
            }
            Event::PI(_) => return Err(bad("processing instructions unsupported")),
            Event::Eof => break,
            _ => (),
        }
    }
    if !seen || !units_seen || !path.is_empty() || profiles != 1 {
        return Err(bad("missing profile or truncated XML"));
    }
    let mut contours = loops
        .iter()
        .map(|p| polygon(p))
        .collect::<Result<Vec<_>, _>>()?;
    if contours.is_empty() {
        return Err(bad("missing outer contour"));
    }
    // Finding the outer contour tests every contour against every other one.
    let work = contours
        .len()
        .checked_mul(points)
        .ok_or_else(|| bad("outline work limit"))?;
    if work > MAX_OUTLINE_WORK {
        return Err(bad("outline work limit"));
    }
    let outer = contours
        .iter()
        .enumerate()
        .find(|(i, c)| {
            contours.iter().enumerate().all(|(j, other)| {
                *i == j
                    || other
                        .segments
                        .first()
                        .is_some_and(|s| matches!(s, Segment::Line {from,..} if contains(c, *from)))
            })
        })
        .map(|(i, _)| i)
        .ok_or_else(|| bad("profiles have no containing outer contour"))?;
    out.board.outline.outer = contours.remove(outer);
    out.board.outline.cutouts = contours;
    let mut tests = Budget::new(MAX_OUTLINE_WORK, "outline work limit");
    let mut vertices = Vertices::default();
    if !edges.is_empty() {
        vertices.add(0, &out.board.outline.outer);
        for (i, c) in out.board.outline.cutouts.iter().enumerate() {
            vertices.add(i.saturating_add(1), c);
        }
    }
    while !edges.is_empty() {
        let (first, start, s) = edges.remove(0);
        let mut end = start;
        let mut segments = vec![s];
        while !near(first, end) {
            let i = edges
                .iter()
                .position(|(a, b, _)| near(*a, end) || near(*b, end))
                .ok_or_else(|| bad("unconnected exact outline"))?;
            let (a, b, mut s) = edges.swap_remove(i);
            if near(b, end) {
                match &mut s {
                    Segment::Line { from, to } => std::mem::swap(from, to),
                    Segment::Arc {
                        start_deg,
                        end_deg,
                        clockwise,
                        ..
                    } => {
                        std::mem::swap(start_deg, end_deg);
                        *clockwise = !*clockwise;
                    }
                }
                end = a;
            } else {
                end = b;
            }
            segments.push(s);
        }
        // Match a chain by a shared profile vertex, never by its order in the XML.
        let place = vertices
            .first_near(first, &mut tests)?
            .ok_or_else(|| bad("exact chain has no matching profile"))?;
        let chain = Contour { segments };
        vertices.replace(place, &chain);
        let twin = match place.checked_sub(1) {
            None => Some(&mut out.board.outline.outer),
            Some(i) => out.board.outline.cutouts.get_mut(i),
        };
        *twin.ok_or_else(|| bad("exact chain has no matching profile"))? = chain;
    }
    for (center, radius) in circles {
        let mut twin = None;
        for c in &mut out.board.outline.cutouts {
            let on_circle = c
                .segments
                .iter()
                .take_while(|s| {
                    matches!(s, Segment::Line { from, .. }
                        if ((from.x - center.x).hypot(from.y - center.y) - radius).abs() < 0.01)
                })
                .count();
            tests.spend(on_circle.saturating_add(1))?;
            if on_circle == c.segments.len() {
                twin = Some(c);
                break;
            }
        }
        let twin = twin.ok_or_else(|| bad("circle has no matching profile cutout"))?;
        twin.segments = vec![Segment::Arc {
            center,
            radius,
            start_deg: 0.0,
            end_deg: 0.0,
            clockwise: false,
        }];
    }
    stack.sort_by_key(|s| s.0);
    let mut positions = BTreeMap::new();
    let mut body = 0.0;
    let mut total = 0.0;
    let mut copper = [0.0; 2];
    let mut mask = [0.0; 2];
    let mut previous = None;
    for (seq, name, t) in &stack {
        if previous == Some(*seq) || *t < 0.0 {
            return Err(bad("duplicate stack sequence or negative thickness"));
        }
        previous = Some(*seq);
        if !layers.contains_key(name) {
            return Err(bad("unresolved stack layer"));
        }
    }
    for (_, name, t) in stack.iter().rev() {
        let (role, side) = layers
            .get(name)
            .ok_or_else(|| bad("unresolved stack layer"))?;
        match (role.as_str(), side) {
            ("CONDUCTOR", Some(Side::Top)) => copper[0] = *t,
            ("CONDUCTOR", Some(Side::Bottom)) => copper[1] = *t,
            ("SOLDERMASK", Some(Side::Top)) => mask[0] = *t,
            ("SOLDERMASK", Some(Side::Bottom)) => mask[1] = *t,
            ("CONDUCTOR", _) => {
                positions.insert(name.clone(), (body, *t));
                body += t;
            }
            ("DIELPREG" | "DIELCORE", _) => body += t,
            _ => (),
        }
        total += t;
    }
    if stack.is_empty() {
        // A stack-up without layers can still give the thickness as a whole.
        out.board.thickness_assumed = out.board.thickness.is_none();
        total = out.board.thickness.unwrap_or(1.6);
        copper = [0.035; 2];
        mask = [0.01; 2];
        body = total - 0.09;
        out.notes.push(Note {
            severity: Severity::Info,
            message: "no stack-up: default stack-up assumed; inner copper placed evenly".into(),
        });
        let names: Vec<_> = layer_order
            .iter()
            .filter(|n| layers.get(*n).is_some_and(|(r, _)| r == "CONDUCTOR"))
            .cloned()
            .collect();
        let last = names.len().saturating_sub(1);
        if last > 0 {
            for (i, name) in names.into_iter().rev().enumerate() {
                positions.insert(
                    name,
                    (-0.035 + i as f64 * (body + 0.035) / last as f64, 0.035),
                );
            }
        }
    } else if out
        .board
        .thickness
        .is_some_and(|t| (t - total).abs() > 0.001)
    {
        out.notes.push(Note {
            severity: Severity::Warning,
            message: format!(
                "stack-up adds up to {total:.3} mm; using the sum instead of overallThickness"
            ),
        });
    }
    if total <= 0.0 || body <= 0.0 {
        return Err(bad("nonpositive board thickness"));
    }
    out.board.thickness = Some(total);
    out.board.stack = Some(Stack {
        body_top: body,
        copper,
        mask,
        part_plane: [body + copper[0] + 0.05, -(copper[1] + 0.05)],
        assumed: stack.is_empty(),
    });
    let ranks: BTreeMap<_, _> = stack
        .iter()
        .enumerate()
        .map(|(i, (_, n, _))| (n.clone(), i))
        .collect();
    layer_order.sort_by_key(|n| ranks.get(n).copied().unwrap_or(usize::MAX));
    let declared = layer_order
        .into_iter()
        .filter_map(|n| layers.remove(&n).map(|r| (n, r)));
    // The layers whose artwork only this read wants, by index.
    let mut drawn_layers = BTreeSet::new();
    for (name, (role, side)) in declared {
        if want.map.names_by_name(&name) {
            if role == "BOARD_OUTLINE" {
                return Err(bad(format!(
                    "layer mapping: {name} is the board edge and keeps its role"
                )));
            }
            if holds_no_drawings(&role) {
                return Err(bad(format!(
                    "layer mapping: {name} holds no drawings ({role}) and keeps its role"
                )));
            }
        }
        if matches!(role.as_str(), "DIELPREG" | "DIELCORE") {
            continue;
        }
        let mut layer = layer_of(name, &role, side);
        if want.artwork(&layer, &role) {
            drawn_layers.insert(out.board.layers.len());
        }
        if layer.kind == LayerKind::Copper {
            let (z, t) = match side {
                Some(Side::Top) => (body, copper[0]),
                Some(Side::Bottom) => (-copper[1], copper[1]),
                _ => positions
                    .get(&layer.name)
                    .copied()
                    .ok_or_else(|| bad("copper absent from stack"))?,
            };
            layer.position = Some(StackPosition {
                depth: body - z - t,
                thickness: t,
            });
        }
        out.board.layers.push(layer);
    }
    // A mapping that cannot be used is refused here, before the long part of the read.
    want.map.resolve(&out.board.layers, &mut Vec::new())?;
    winding(&mut out.board.outline.outer, true);
    for c in &mut out.board.outline.cutouts {
        winding(c, false);
    }
    if !unknown.is_empty() {
        let count: usize = unknown.values().sum();
        let names = unknown.keys().cloned().collect::<Vec<_>>().join(", ");
        dropped.insert(format!("unrecognized elements ({names})"), count);
    }
    for (kind, count) in dropped {
        out.notes.push(Note {
            severity: Severity::Dropped,
            message: format!("{count} {kind} omitted"),
        });
    }
    let left_out = parts::read(bytes, &mut out)?;
    let openings = copper::read(bytes, &mut out, &left_out, &drawn_layers, want.design)?;
    if out
        .board
        .copper
        .iter()
        .any(|item| matches!(item, CopperItem::Via { .. }))
    {
        out.notes.push(Note {
            severity: Severity::Info,
            message: "Via protection values absent from the export remain unknown".into(),
        });
    }
    layers::inventory(bytes, &mut out)?;
    mapping::apply(&mut out, &openings, want)?;
    if want.design {
        outlines::read(bytes, &mut out)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle(x: f64) -> Contour {
        let points = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (0.0, 0.0)];
        polygon(&points.map(|(dx, dy)| Point { x: x + dx, y: dy })).unwrap()
    }

    #[test]
    fn a_vertex_finds_the_first_contour_that_still_has_it() {
        let mut vertices = Vertices::default();
        for (i, x) in [5.0, 0.0, 0.0].into_iter().enumerate() {
            vertices.add(i, &triangle(x));
        }
        let mut tests = Budget::new(100, "limit");
        let mut at = |vertices: &Vertices, x: f64| {
            vertices
                .first_near(Point { x, y: 0.0 }, &mut tests)
                .unwrap()
        };
        assert_eq!(at(&vertices, 5.0), Some(0));
        assert_eq!(at(&vertices, 0.009), Some(1));
        assert_eq!(at(&vertices, 0.011), None);
        assert_eq!(at(&vertices, 3.0), None);
        // A replaced contour is found at its new vertices only.
        vertices.replace(1, &triangle(3.0));
        assert_eq!(at(&vertices, 0.0), Some(2));
        assert_eq!(at(&vertices, 3.0), Some(1));
        // Only the vertices beside the points were looked at: 1 + 2 + 2 + 0 + 2 + 1.
        assert_eq!(tests.left, 100 - 8);
    }

    #[test]
    fn a_crowd_of_vertices_stops_at_the_limit() {
        let mut vertices = Vertices::default();
        for i in 0..10 {
            vertices.add(i, &triangle(0.0));
        }
        let mut tests = Budget::new(15, "limit");
        assert!(vertices.first_near(Point::default(), &mut tests).is_ok());
        assert!(vertices.first_near(Point::default(), &mut tests).is_err());
    }
}
