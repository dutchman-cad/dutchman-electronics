//! Eagle XML outline and stack reader. Evidence: docs/eagle/format-notes.md.
use board_model::*;
mod copper;
mod dimensions;
mod facts;
mod layers;
mod made_silk;
mod mapping;
mod mask;
mod offset_pads;
mod outline;
mod part_text;
mod pour;
mod rectangles;
mod roundness;
mod rules;
mod schematic;
mod silk;
mod text_metrics;
mod text_readability;
use quick_xml::{events::Event, Reader};
use std::collections::{BTreeMap, BTreeSet};

/// The library of each part of a board, which the board model does not hold.
pub fn circuit_facts(bytes: &[u8]) -> Result<circuit::CircuitFacts, ReadError> {
    facts::board(bytes)
}

/// Which pad of each part is which pin of its symbol, from a schematic (`.sch`).
pub fn schematic_facts(bytes: &[u8]) -> Result<circuit::CircuitFacts, ReadError> {
    schematic::read(bytes)
}

#[derive(Debug, Default)]
pub struct Eagle;
pub use made_silk::SilkFrom;
pub use part_text::{PartText, ReadOptions};

impl Eagle {
    /// Reads with a printed-layer choice and optional layer mapping. The ordinary `read` and
    /// `read_mapped` entry points keep all part texts for existing callers and design conversion.
    pub fn read_with_options(
        &self,
        bytes: &[u8],
        mapping: &LayerMap,
        options: &ReadOptions,
    ) -> Result<ReadOutcome, ReadError> {
        Ok(read_with_options(bytes, mapping, false, options)?.0)
    }

    /// Also returns omitted artwork for body bounds. Printing choices must not change
    /// replacement bodies that a caller sizes from the package's drawn outline. The last
    /// vector restores original layer roles for body sizing when printing changes them.
    pub fn read_for_print(
        &self,
        bytes: &[u8],
        mapping: &LayerMap,
        options: &ReadOptions,
    ) -> Result<(ReadOutcome, Vec<Graphic>, Vec<Layer>), ReadError> {
        let (outcome, _, body_graphics, body_layers) =
            read_with_options(bytes, mapping, false, options)?;
        Ok((outcome, body_graphics, body_layers))
    }
}
fn invalid(s: impl ToString) -> ReadError {
    ReadError::Invalid(s.to_string())
}
fn note(notes: &mut Vec<Note>, severity: Severity, message: impl ToString) {
    notes.push(Note {
        severity,
        message: message.to_string(),
    });
}
impl InputFormat for Eagle {
    fn id(&self) -> &'static str {
        "eagle_brd"
    }
    fn name(&self) -> &'static str {
        "Eagle / Fusion Electronics board"
    }
    fn extensions(&self) -> &'static [&'static str] {
        &["brd"]
    }
    fn detect(&self, head: &[u8], extension: Option<&str>) -> Detection {
        let mut r = Reader::from_reader(head);
        let mut path = Vec::new();
        for _ in 0..20_000 {
            match r.read_event() {
                Ok(Event::Start(e)) => {
                    let name = e.name().as_ref().to_vec();
                    if path.is_empty() && name != b"eagle" {
                        break;
                    }
                    if name == b"board" && path == [b"eagle".to_vec(), b"drawing".to_vec()] {
                        return Detection::Yes;
                    }
                    if path.len() >= 64 {
                        break;
                    }
                    path.push(name);
                }
                Ok(Event::Empty(e))
                    if e.name().as_ref() == b"board"
                        && path == [b"eagle".to_vec(), b"drawing".to_vec()] =>
                {
                    return Detection::Yes
                }
                Ok(Event::End(_)) => {
                    path.pop();
                }
                Ok(Event::Eof) | Err(_) => break,
                _ => {}
            }
        }
        if extension.is_some_and(|x| x.eq_ignore_ascii_case("brd")) {
            Detection::MaybeByName
        } else {
            Detection::No
        }
    }
    fn lists_layers(&self) -> bool {
        true
    }
    fn layers(&self, bytes: &[u8]) -> Result<Vec<LayerListing>, ReadError> {
        Ok(read_with_map(bytes, &LayerMap::default(), false)?.1)
    }
    fn read_mapped(&self, bytes: &[u8], mapping: &LayerMap) -> Result<ReadOutcome, ReadError> {
        Ok(read_with_map(bytes, mapping, false)?.0)
    }
    fn read(&self, bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
        read(bytes)
    }
}
fn num(s: &str) -> Result<f64, ReadError> {
    let n: f64 = s.parse().map_err(invalid)?;
    if !n.is_finite() || n.abs() > 100_000.0 {
        return Err(invalid("length or angle outside limits"));
    }
    Ok(n)
}
fn length(s: &str) -> Result<f64, ReadError> {
    if let Some(v) = s.strip_suffix("mm") {
        num(v)
    } else if let Some(v) = s.strip_suffix("mil") {
        Ok(num(v)? * 0.0254)
    } else {
        Err(invalid("unsupported stack length unit"))
    }
}
/// The bytes of names and texts that one step of the reader may copy onto the objects that
/// carry them. A file states a net, part, or package name once, and thousands of objects may
/// repeat it: 200,000 objects with names of 300 bytes stay below this.
const MAX_COPIED_NAME_BYTES: usize = 64 << 20;
/// Counts the bytes of the names that one step copies.
#[derive(Default)]
pub(crate) struct NameCopies(usize);
impl NameCopies {
    pub(crate) fn add(&mut self, bytes: usize) -> Result<(), ReadError> {
        self.0 = self.0.saturating_add(bytes);
        if self.0 > MAX_COPIED_NAME_BYTES {
            return Err(invalid(
                "names are too long for the number of objects that carry them",
            ));
        }
        Ok(())
    }
}
/// The most items of packages that one step of the reader looks at, over all placed parts. A
/// package is saved once and placed by many parts, so a file of a few megabytes can ask for
/// billions of looks, most of them at items that the step skips. 5,000 parts of 1,000 items each
/// take a quarter of this.
const MAX_PLACED_ITEMS: usize = 20_000_000;
/// Counts the package items that one step looks at.
#[derive(Default)]
pub(crate) struct PlacedItems(usize);
impl PlacedItems {
    pub(crate) fn add(&mut self, items: usize) -> Result<(), ReadError> {
        self.0 = self.0.saturating_add(items);
        if self.0 > MAX_PLACED_ITEMS {
            return Err(invalid("the placed parts have too many package items"));
        }
        Ok(())
    }
}
/// The name a library goes by: its `name`, and its `urn` when it has one. One board can hold
/// two libraries of the same name told apart only by their URN (one from a managed library,
/// one from a local copy); an element names its library by `library` and `library_urn` the
/// same way.
pub(crate) fn library_key(a: &BTreeMap<String, String>, name: &str, urn: &str) -> String {
    let name = a.get(name).map(String::as_str).unwrap_or_default();
    match a.get(urn).filter(|u| !u.is_empty()) {
        Some(urn) => format!("{name}\u{1f}{urn}"),
        None => name.to_string(),
    }
}

/// A Dimension-layer `<circle>`: center and radius, when its radius is positive and its
/// width is zero or more.
pub(crate) fn dimension_circle(a: &BTreeMap<String, String>) -> Result<(Point, f64), ReadError> {
    let get = |k: &str| {
        a.get(k)
            .map(String::as_str)
            .ok_or_else(|| invalid(format!("missing {k}")))
    };
    let radius = num(get("radius")?)?;
    let width = a.get("width").map(|s| num(s)).transpose()?.unwrap_or(0.0);
    if radius <= 0.0 || width < 0.0 {
        return Err(invalid("circle dimensions"));
    }
    Ok((
        Point {
            x: num(get("x")?)?,
            y: num(get("y")?)?,
        },
        radius,
    ))
}
#[derive(Clone)]
struct Edge {
    a: Point,
    b: Point,
    curve: f64,
    /// The width of the wire in mm, `None` when it states one that we do not take. The outline
    /// is along the middle of the wire; only the pours' edge distance counts the width.
    width: Option<f64>,
}
/// The widest outline line whose width we take, in mm.
const MAX_OUTLINE_WIDTH: f64 = 10.0;
/// The saved width of an outline wire or circle: 0 when it states none.
fn outline_width(saved: Option<&String>) -> Option<f64> {
    saved.map_or(Some(0.0), |s| {
        s.parse()
            .ok()
            .filter(|w| (0.0..=MAX_OUTLINE_WIDTH).contains(w))
    })
}
fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= 0.001
}
/// The same wire drawn again, in either direction.
fn same_wire(a: &Edge, b: &Edge) -> bool {
    (near(a.a, b.a) && near(a.b, b.b) && (a.curve - b.curve).abs() < 1e-9)
        || (near(a.a, b.b) && near(a.b, b.a) && (a.curve + b.curve).abs() < 1e-9)
}
fn segment(e: &Edge) -> Result<Segment, ReadError> {
    if near(e.a, e.b) {
        return Err(invalid("zero-length outline wire"));
    }
    if e.curve == 0.0 {
        return Ok(Segment::Line { from: e.a, to: e.b });
    }
    if e.curve.abs() >= 360.0 {
        return Err(invalid("invalid arc sweep"));
    }
    let dx = e.b.x - e.a.x;
    let dy = e.b.y - e.a.y;
    let h = 0.5 / (e.curve.to_radians() / 2.0).tan();
    let center = Point {
        x: (e.a.x + e.b.x) / 2.0 - dy * h,
        y: (e.a.y + e.b.y) / 2.0 + dx * h,
    };
    let radius = (e.a.x - center.x).hypot(e.a.y - center.y);
    if !radius.is_finite() || radius > 100_000.0 {
        return Err(invalid("arc radius outside limits"));
    }
    let start = (e.a.y - center.y).atan2(e.a.x - center.x).to_degrees();
    Ok(Segment::Arc {
        center,
        radius,
        start_deg: start,
        end_deg: start + e.curve,
        clockwise: e.curve < 0.0,
    })
}
fn area(edges: &[Edge]) -> f64 {
    edges
        .iter()
        .map(|e| {
            let chord = e.a.x * e.b.y - e.b.x * e.a.y;
            let t = e.curve.to_radians();
            if t.abs() < 1e-12 {
                chord / 2.0
            } else {
                let r = (e.b.x - e.a.x).hypot(e.b.y - e.a.y) / (2.0 * (t / 2.0).sin());
                chord / 2.0 + r * r * (t - t.sin()) / 2.0
            }
        })
        .sum::<f64>()
        .abs()
}
fn inside(p: Point, edges: &[Edge]) -> bool {
    let mut crossings = 0usize;
    for e in edges {
        if e.curve == 0.0 {
            if (e.a.y > p.y) != (e.b.y > p.y)
                && p.x < (e.b.x - e.a.x) * (p.y - e.a.y) / (e.b.y - e.a.y) + e.a.x
            {
                crossings += 1;
            }
        } else if let Ok(Segment::Arc {
            center,
            radius,
            start_deg,
            ..
        }) = segment(e)
        {
            let y = (p.y - center.y) / radius;
            if y.abs() >= 1.0 {
                continue;
            }
            let a = y.asin().to_degrees();
            for angle in [a, 180.0 - a] {
                let along = if e.curve > 0.0 {
                    (angle - start_deg).rem_euclid(360.0)
                } else {
                    (start_deg - angle).rem_euclid(360.0)
                };
                if along < e.curve.abs() && center.x + radius * angle.to_radians().cos() > p.x {
                    crossings += 1;
                }
            }
        }
    }
    crossings % 2 == 1
}

/// The copper layers a `layerSetup` design rule stacks, top to bottom: every layer number
/// from 1 to 16 it names. Observed values: `(1*16)`, `(1*2+15*16)`, `(1*2*15*16)`,
/// `((1*2)+(15*16))` and `([15:(1*2)+15*16])` (docs/eagle/format-notes.md).
fn setup_layers(setup: &str) -> BTreeSet<u8> {
    setup
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse::<u8>().ok())
        .filter(|n| (1..=16).contains(n))
        .collect()
}

/// What each dielectric of a `layerSetup` rule is, from the top down: `*` between two copper
/// layers is a core and `+` a prepreg, as our Fusion boards save them. `None` when the rule does
/// not name exactly the layers of the stack with one of the two between each pair, or when it
/// writes two cores around one copper layer, which no board can be built as.
fn dielectric_kinds(setup: &str, ids: &[u8]) -> Option<Vec<&'static str>> {
    let mut layers = Vec::new();
    let mut kinds: Vec<&'static str> = Vec::new();
    let mut chars = setup.chars().filter(|c| !c.is_whitespace()).peekable();
    let mut opened = false;
    while let Some(c) = chars.next() {
        match c {
            '0'..='9' => {
                let mut number = String::from(c);
                while let Some(digit) = chars.next_if(char::is_ascii_digit) {
                    number.push(digit);
                }
                // In `[2:` the number says where the blind vias of a span end; it is no layer
                // of the build here.
                if opened && chars.next_if_eq(&':').is_some() {
                    opened = false;
                    continue;
                }
                if layers.len() != kinds.len() {
                    return None;
                }
                layers.push(number.parse::<u8>().ok()?);
            }
            // `:15]` closes a blind span.
            ':' => while chars.next_if(char::is_ascii_digit).is_some() {},
            '*' | '+' => {
                if layers.len() != kinds.len().saturating_add(1) {
                    return None;
                }
                kinds.push(if c == '*' { "core" } else { "prepreg" });
            }
            '(' | ')' | '[' | ']' => {}
            _ => return None,
        }
        opened = c == '[';
    }
    let cores_touch = kinds.windows(2).any(|pair| pair == ["core", "core"]);
    (layers == ids && kinds.len().checked_add(1) == Some(ids.len()) && !cores_touch)
        .then_some(kinds)
}

/// The sheets of the stack from the top down: each copper layer and the dielectric below it, by
/// the design rules' `mtIsolate` entry for that layer's number. Empty when a sheet has no
/// thickness, or when the file has no dielectric array.
fn strata(layers: &[Layer], ids: &[u8], isolate: Option<&[f64]>) -> Vec<Stratum> {
    let Some(isolate) = isolate else {
        return Vec::new();
    };
    let sheet = |kind, name, thickness, layer| Stratum {
        kind,
        name,
        thickness,
        layer,
        material: None,
        dielectric_type: None,
        dielectric_constant: None,
        loss_tangent: None,
        finish: None,
        color: None,
        locked: false,
    };
    let mut strata = Vec::new();
    for (i, (id, layer)) in ids.iter().zip(layers).enumerate() {
        let Some(foil) = layer.position.map(|p| p.thickness).filter(|t| *t > 0.0) else {
            return Vec::new();
        };
        strata.push(sheet(
            StratumKind::Copper,
            layer.name.clone(),
            foil,
            Some(i),
        ));
        if i.saturating_add(1) < ids.len() {
            let gap = isolate.get(usize::from(*id).saturating_sub(1));
            let Some(gap) = gap.copied().filter(|t| *t > 0.0) else {
                return Vec::new();
            };
            // Eagle names no dielectric, so we take the name that KiCad gives it.
            let name = format!("dielectric {}", i.saturating_add(1));
            strata.push(sheet(StratumKind::Dielectric, name, gap, None));
        }
    }
    strata
}

/// The closed contours of the outline wires, and the pieces that are left open or unreadable.
fn chain_edges(mut edges: Vec<Edge>) -> (Vec<Vec<Edge>>, Vec<Vec<Edge>>) {
    let (mut contours, mut open) = (Vec::new(), Vec::new());
    while let Some(first) = edges.pop() {
        let start = first.a;
        let mut end = first.b;
        let mut chain = vec![first];
        while !near(start, end) {
            let Some(i) = edges.iter().position(|e| near(e.a, end) || near(e.b, end)) else {
                break;
            };
            let mut e = edges.swap_remove(i);
            if near(e.b, end) {
                std::mem::swap(&mut e.a, &mut e.b);
                e.curve = -e.curve;
            }
            end = e.b;
            chain.push(e);
        }
        if near(start, end) && closes(&chain) {
            contours.push(chain);
        } else {
            open.push(chain);
        }
    }
    (contours, open)
}
/// Whether the edges of a loop can be drawn and hold an area.
fn closes(chain: &[Edge]) -> bool {
    chain.iter().all(|e| segment(e).is_ok()) && area(chain) > 1e-6
}
/// Closes the open pieces with the Dimension lines of placed packages, where they can be. The
/// largest loop made so must hold every contour that `<plain>` closed by itself: a board whose
/// edge is closed stays as it is, whatever its packages draw. Returns the package lines used.
fn complete_edge(
    saved: &copper::Saved,
    contours: &mut Vec<Vec<Edge>>,
    open: &mut Vec<Vec<Edge>>,
    notes: &mut Vec<Note>,
) -> BTreeSet<(usize, usize)> {
    let mut used = BTreeSet::new();
    let Some(parts) = saved.outline_edges(outline::MAX_PART_EDGES) else {
        return used;
    };
    if parts.is_empty() {
        return used;
    }
    let plain: Vec<Edge> = open.iter().flatten().cloned().collect();
    let mut loops = outline::complete(&plain, &parts);
    loops.retain(|l| closes(&l.edges));
    let Some(largest) = loops
        .iter()
        .max_by(|a, b| area(&a.edges).total_cmp(&area(&b.edges)))
    else {
        return used;
    };
    let holds = |c: &Vec<Edge>| c.iter().all(|e| inside(e.a, &largest.edges));
    if !contours.iter().all(holds) {
        return used;
    }
    let taken: BTreeSet<usize> = loops.iter().flat_map(|l| l.plain.clone()).collect();
    let rest = plain.iter().enumerate().filter(|(i, _)| !taken.contains(i));
    let (closed, left) = chain_edges(rest.map(|(_, e)| e.clone()).collect());
    contours.extend(closed);
    *open = left;
    for found in loops {
        used.extend(found.parts);
        contours.push(found.edges);
    }
    let names: Vec<String> = saved.element_names(used.iter().map(|(element, _)| *element));
    note(
        notes,
        Severity::Info,
        format!(
            "Part of the board edge is drawn in the package of {}; we took {} Dimension line(s) \
             from there",
            english_list(&names, Conjunction::And),
            used.len()
        ),
    );
    used
}

fn read(bytes: &[u8]) -> Result<ReadOutcome, ReadError> {
    Ok(read_with_map(bytes, &LayerMap::default(), false)?.0)
}
/// Reads a board for a design file, with explicit roles for some of its layers. All that is not on
/// one of them is as without the mapping ([`board_model::map_design`]): the stack, the polygon
/// pours, and the dimensions stay.
pub fn read_for_design(bytes: &[u8], mapping: &LayerMap) -> Result<ReadOutcome, ReadError> {
    Ok(read_with_map(bytes, mapping, true)?.0)
}
/// `design` applies the mapping to the finished board and keeps what [`read_for_design`] says.
fn read_with_map(
    bytes: &[u8],
    named: &LayerMap,
    design: bool,
) -> Result<(ReadOutcome, Vec<LayerListing>), ReadError> {
    let (outcome, layers, _, _) = read_with_options(bytes, named, design, &ReadOptions::default())?;
    Ok((outcome, layers))
}
type ReadData = (ReadOutcome, Vec<LayerListing>, Vec<Graphic>, Vec<Layer>);
fn read_with_options(
    bytes: &[u8],
    named: &LayerMap,
    design: bool,
    options: &ReadOptions,
) -> Result<ReadData, ReadError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let text =
        std::str::from_utf8(bytes).map_err(|_| invalid("only XML (Eagle 6+) boards are read"))?;
    if !text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('<')
    {
        return Err(invalid("only XML (Eagle 6+) boards are read"));
    }
    if text.contains("<!ENTITY") {
        return Err(invalid("entity declarations and DTD subsets are forbidden"));
    }
    // The mapping that counts while we read: none for a design.
    let none = LayerMap::default();
    let mapping = if design { &none } else { named };
    let mut r = Reader::from_reader(bytes);
    let mut path: Vec<String> = Vec::new();
    let mut count = 0usize;
    let mut found = false;
    let mut root_seen = false;
    let mut edges = Vec::new();
    let mut layers = BTreeMap::new();
    let mut inventory = layers::Inventory::default();
    let mut active = BTreeSet::new();
    let mut duplicates = 0usize;
    // Circles on the Dimension layer: circular board cut-outs (Fusion Electronics exports).
    let mut circles: Vec<(Point, f64, Option<f64>)> = Vec::new();
    let mut rules = BTreeMap::new();
    let mut unused_rules = BTreeSet::new();
    let mut classes: Vec<rules::Class> = Vec::new();
    let mut signal_classes: Vec<(String, String)> = Vec::new();
    let mut dropped: BTreeMap<String, usize> = BTreeMap::new();
    let mut saved_copper = copper::Saved::default();
    let mut saved_dimensions = dimensions::Saved::default();
    loop {
        match r.read_event().map_err(invalid)? {
            Event::Start(e) | Event::Empty(e) => {
                // Empty elements are identified from the original event through their lexical ending.
                let end = r.buffer_position() as usize;
                let empty = bytes.get(..end).is_some_and(|b| b.ends_with(b"/>"));
                count += 1;
                if count > 2_000_000 || path.len() >= 64 {
                    return Err(invalid("XML element/depth limit exceeded"));
                }
                let name = std::str::from_utf8(e.name().as_ref())
                    .map_err(invalid)?
                    .to_string();
                let mut a = BTreeMap::new();
                for attr in e.attributes() {
                    let attr = attr.map_err(invalid)?;
                    if attr.value.len() > 65_536 || a.len() >= 128 {
                        return Err(invalid("XML attribute limit exceeded"));
                    }
                    let k = std::str::from_utf8(attr.key.as_ref())
                        .map_err(invalid)?
                        .to_string();
                    let v = attr
                        .decoded_and_normalized_value(
                            quick_xml::XmlVersion::Implicit1_0,
                            r.decoder(),
                        )
                        .map_err(invalid)?
                        .into_owned();
                    a.insert(k, v);
                }
                inventory.capture(&path, &name, &a)?;
                let get = |k: &str| {
                    a.get(k)
                        .map(String::as_str)
                        .ok_or_else(|| invalid(format!("missing {k}")))
                };
                if path.is_empty() {
                    if root_seen {
                        return Err(invalid("multiple XML roots"));
                    }
                    root_seen = true;
                    if name != "eagle" {
                        return Err(invalid("missing eagle root"));
                    }
                    let v = get("version")?;
                    if !matches!(v.split('.').next(), Some("6" | "7" | "8" | "9")) {
                        return Err(ReadError::NotYet(format!("Eagle version {v}")));
                    }
                    saved_copper.keeps_saved_rings = copper::keeps_saved_rings(v);
                    saved_copper.pour_settings = pour::Settings::new(v);
                }
                let parent = path.last().map(String::as_str);
                if name == "board" && path == ["eagle", "drawing"] {
                    if found {
                        return Err(invalid("multiple boards"));
                    }
                    found = true;
                }
                let mut used = false;
                if name == "layer" && parent == Some("layers") {
                    let id: u8 = get("number")?.parse().map_err(invalid)?;
                    if (1..=16).contains(&id) {
                        layers.insert(id, get("name")?.to_string());
                        if a.get("active").is_some_and(|v| v == "yes") {
                            active.insert(id);
                        }
                    }
                    used = true;
                }
                if name == "param" && parent == Some("designrules") {
                    let key = get("name")?;
                    if matches!(
                        key,
                        "mdWireWire"
                            | "mdWirePad"
                            | "mdWireVia"
                            | "mdPadPad"
                            | "mdPadVia"
                            | "mdViaVia"
                            | "mdSmdPad"
                            | "mdSmdVia"
                            | "mdSmdSmd"
                            | "mdCopperDimension"
                            | "mtCopper"
                            | "mtIsolate"
                            | "layerSetup"
                            | "psElongationLong"
                            | "psElongationOffset"
                            | "rvViaOuter"
                            | "rlMinViaOuter"
                            | "rlMaxViaOuter"
                            | "rvViaInner"
                            | "rlMinViaInner"
                            | "rlMaxViaInner"
                            | "rvPadTop"
                            | "rlMinPadTop"
                            | "rlMaxPadTop"
                            | "rvPadBottom"
                            | "rlMinPadBottom"
                            | "rlMaxPadBottom"
                            | "rvPadInner"
                            | "rlMinPadInner"
                            | "rlMaxPadInner"
                            | "mvStopFrame"
                            | "mlMinStopFrame"
                            | "mlMaxStopFrame"
                            | "mlViaStopLimit"
                            | "mvCreamFrame"
                            | "mlMinCreamFrame"
                            | "mlMaxCreamFrame"
                            | "srRoundness"
                            | "srMinRoundness"
                            | "srMaxRoundness"
                    ) {
                        rules.insert(key.to_string(), get("value")?.to_string());
                        used = true;
                    } else if matches!(key, "slThermalIsolate" | "slThermalsForVias") {
                        // Without a value, the pour says what it lacks.
                        if let Some(value) = a.get("value") {
                            rules.insert(key.to_string(), value.to_string());
                        }
                        used = true;
                    } else {
                        // Not written as a rule, but the least width of a pour's zone.
                        // One without a value is not used.
                        if let (true, Some(value)) = (key == "msWidth", a.get("value")) {
                            rules.insert(key.to_string(), value.to_string());
                        }
                        unused_rules.insert(key.to_string());
                        used = true;
                    }
                }
                if name == "wire"
                    && path == ["eagle", "drawing", "board", "plain"]
                    && a.get("layer").is_some_and(|v| v == "20")
                {
                    if edges.len() >= 10_000 {
                        return Err(invalid("outline edge limit exceeded"));
                    }
                    let edge = Edge {
                        a: Point {
                            x: num(get("x1")?)?,
                            y: num(get("y1")?)?,
                        },
                        b: Point {
                            x: num(get("x2")?)?,
                            y: num(get("y2")?)?,
                        },
                        curve: a.get("curve").map(|s| num(s)).transpose()?.unwrap_or(0.0),
                        width: outline_width(a.get("width")),
                    };
                    // Saved boards can repeat a wire exactly (observed in MicroMod ESP32);
                    // a repeat would close a zero-area loop of its own.
                    if let Some(first) = edges.iter_mut().find(|e| same_wire(e, &edge)) {
                        first.width = first.width.into_iter().chain(edge.width).reduce(f64::max);
                        duplicates += 1;
                    } else {
                        edges.push(edge);
                    }
                    used = true;
                }
                if name == "circle"
                    && path == ["eagle", "drawing", "board", "plain"]
                    && a.get("layer").is_some_and(|v| v == "20")
                    && circles.len() < 10_000
                {
                    // A Dimension circle with a width of zero or more is a cut-out; an
                    // unreadable one stays counted as not read.
                    let read = dimension_circle(&a);
                    if let Ok((center, radius)) = read {
                        circles.push((center, radius, outline_width(a.get("width"))));
                        used = true;
                    }
                }
                if name == "dimension" && path == ["eagle", "drawing", "board", "plain"] {
                    saved_dimensions.capture(&a)?;
                    used = true;
                }
                if name == "class" && path == ["eagle", "drawing", "board", "classes"] {
                    if let (Some(number), Some(class)) = (a.get("number"), a.get("name")) {
                        classes.push(rules::Class {
                            number: number.clone(),
                            name: class.clone(),
                            values: rules::states(a.get("width")) || rules::states(a.get("drill")),
                        });
                        used = true;
                    }
                }
                if name == "clearance" && path == ["eagle", "drawing", "board", "classes", "class"]
                {
                    if let Some(class) = classes.last_mut() {
                        class.values |= rules::states(a.get("value"));
                        used = true;
                    }
                }
                if name == "signal" && path == ["eagle", "drawing", "board", "signals"] {
                    if let (Some(number), Some(signal)) = (a.get("class"), a.get("name")) {
                        signal_classes.push((number.clone(), signal.clone()));
                    }
                }
                if saved_copper.capture(&path, &name, &a)? {
                    used = true;
                }
                // Containers carry no design data of their own; their children are counted.
                let container = matches!(
                    name.as_str(),
                    "board"
                        | "plain"
                        | "libraries"
                        | "library"
                        | "packages"
                        | "package"
                        | "elements"
                        | "signals"
                        | "signal"
                        | "designrules"
                        | "attributes"
                        | "classes"
                        | "variantdefs"
                        | "errors"
                        | "autorouter"
                );
                if !used && found && !container {
                    let kind = a
                        .get("layer")
                        .map(|layer| format!("{name} on layer {layer}"))
                        .unwrap_or_else(|| name.clone());
                    *dropped.entry(kind).or_default() += 1;
                }
                if !empty {
                    path.push(name);
                }
            }
            Event::Text(e) if path.last().is_some_and(|p| p == "text") => {
                saved_copper.text(
                    &path,
                    &e.xml_content(quick_xml::XmlVersion::Implicit1_0)
                        .map_err(invalid)?,
                );
            }
            Event::CData(e) if path.last().is_some_and(|p| p == "text") => {
                saved_copper.text(&path, &e.decode().map_err(invalid)?);
            }
            Event::End(_) => {
                path.pop();
            }
            Event::Decl(e) => {
                if let Some(enc) = e.encoding() {
                    if !enc.map_err(invalid)?.eq_ignore_ascii_case(b"utf-8") {
                        return Err(invalid("only UTF-8 XML is supported"));
                    }
                }
            }
            Event::DocType(e) => {
                if e.as_ref().contains(&b'[') {
                    return Err(invalid("DTD subsets forbidden"));
                }
            }
            Event::GeneralRef(e) => {
                if path.last().is_some_and(|p| p == "text") {
                    let raw = format!("&{};", e.decode().map_err(invalid)?);
                    saved_copper.text(&path, &quick_xml::escape::unescape(&raw).map_err(invalid)?);
                }
                if !matches!(e.as_ref(), b"amp" | b"lt" | b"gt" | b"apos" | b"quot")
                    && !e.as_ref().starts_with(b"#")
                {
                    return Err(invalid("unknown XML entity"));
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !found || !path.is_empty() {
        return Err(invalid("missing board or incomplete XML"));
    }
    let mut out = ReadOutcome::default();
    out.board.design_rules = rules::design_rules(&rules, &mut unused_rules);
    rules::net_classes(classes, signal_classes, &mut out);
    if !unused_rules.is_empty() {
        note(
            &mut out.notes,
            Severity::Dropped,
            format!(
                "Design rules not represented: {}",
                english_list(
                    &unused_rules.into_iter().collect::<Vec<_>>(),
                    Conjunction::And
                )
            ),
        );
    }
    // Where the notes about the outline start.
    let mut outline_mark = out.notes.len();
    if edges.is_empty() {
        note(
            &mut out.notes,
            Severity::Dropped,
            "No readable Dimension outline wires",
        );
    }
    if edges.is_empty() && !circles.is_empty() {
        note(
            &mut out.notes,
            Severity::Dropped,
            format!(
                "{} Dimension circles without an outline omitted",
                circles.len()
            ),
        );
    }
    if duplicates > 0 {
        note(
            &mut out.notes,
            Severity::Info,
            format!("{duplicates} repeated Dimension wires read once"),
        );
    }
    for (name, n) in dropped {
        note(&mut out.notes,Severity::Dropped,format!("{n} {name} elements omitted (unsupported graphics, holes, text, or other design data)"));
    }
    if !edges.is_empty() {
        outline_mark = out.notes.len();
    }
    let (mut contours, mut open) = chain_edges(edges);
    if !open.is_empty() {
        let used = complete_edge(&saved_copper, &mut contours, &mut open, &mut out.notes);
        saved_copper.outline_lines = used;
    }
    for piece in open {
        note(
            &mut out.notes,
            Severity::Dropped,
            format!("{} open or unreadable outline pieces", piece.len()),
        );
    }
    contours.sort_by(|a, b| area(b).total_cmp(&area(a)));
    // The lines of the outline that we keep, with their widths, for the pours' edge distance.
    let mut walls = pour::Walls::default();
    if !contours.is_empty() {
        let outer = contours.remove(0);
        out.board.outline.outer = Contour {
            segments: outer.iter().map(segment).collect::<Result<_, _>>()?,
        };
        walls.add(&outer, &out.board.outline.outer);
        let (mut panels, mut pieces) = (0usize, 0usize);
        for c in contours {
            if c.iter().all(|e| inside(e.a, &outer)) {
                let cutout = Contour {
                    segments: c.iter().map(segment).collect::<Result<_, _>>()?,
                };
                walls.add(&c, &cutout);
                out.board.outline.cutouts.push(cutout);
            } else {
                panels += 1;
                pieces = pieces.saturating_add(c.len());
            }
        }
        let mut outside = 0usize;
        for (c, r, width) in &circles {
            let probes = [
                *c,
                Point { x: c.x + r, y: c.y },
                Point { x: c.x - r, y: c.y },
                Point { x: c.x, y: c.y + r },
                Point { x: c.x, y: c.y - r },
            ];
            if probes.iter().all(|p| inside(*p, &outer)) {
                let circle = Segment::Arc {
                    center: *c,
                    radius: *r,
                    start_deg: 0.0,
                    end_deg: 0.0,
                    clockwise: false,
                };
                walls.push(circle.clone(), *width);
                out.board.outline.cutouts.push(Contour {
                    segments: vec![circle],
                });
            } else {
                outside = outside.saturating_add(1);
            }
        }
        if outside > 0 {
            note(
                &mut out.notes,
                Severity::Dropped,
                format!("{outside} Dimension circles not inside the board outline omitted"),
            );
        }
        if panels > 0 {
            note(
                &mut out.notes,
                Severity::Dropped,
                format!("{panels} separate panel contours ({pieces} pieces) omitted; we keep the largest contour"),
            );
        }
    }
    // A zone filled again measures from the outline, so its rule counts half the line too.
    if saved_copper.has_pours() {
        rules::widen_edge_clearance(&mut out.board.design_rules, walls.widest());
    }
    saved_copper.pour_settings.walls = walls;
    // The error for a board without an outline quotes the first note, so the notes about the
    // outline go first then.
    if out.board.outline.outer.segments.is_empty() {
        out.notes.rotate_left(outline_mark);
    }
    let mut thickness = 0.0;
    let mut depth = 0.0;
    let copper = rules
        .get("mtCopper")
        .map(|s| {
            s.split_whitespace()
                .map(length)
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;
    let isolate = rules
        .get("mtIsolate")
        .map(|s| {
            s.split_whitespace()
                .map(length)
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;
    let ids: Vec<u8> = match rules.get("layerSetup") {
        Some(setup) => {
            let ids = setup_layers(setup);
            if ids.is_empty() {
                return Err(invalid("layerSetup names no copper layer"));
            }
            if ids != active {
                note(
                    &mut out.notes,
                    Severity::Info,
                    format!(
                        "Copper layers follow the layerSetup design rule {setup}, not the layers marked active"
                    ),
                );
            }
            ids.into_iter().collect()
        }
        None => active.into_iter().collect(),
    };
    if let (Some(c), Some(d)) = (&copper, &isolate) {
        for (i, id) in ids.iter().enumerate() {
            thickness += c
                .get(usize::from(*id) - 1)
                .copied()
                .ok_or_else(|| invalid("incomplete copper thickness array"))?;
            if i + 1 < ids.len() {
                thickness += d
                    .get(usize::from(*id) - 1)
                    .copied()
                    .ok_or_else(|| invalid("incomplete dielectric array"))?;
            }
        }
    } else {
        thickness = 1.6;
        note(
            &mut out.notes,
            Severity::Info,
            "Board thickness assumed to be 1.6 mm; copper depths are evenly spaced",
        );
    }
    if thickness <= 0.0 || thickness > 100.0 {
        return Err(invalid("invalid board thickness"));
    }
    for (i, id) in ids.iter().enumerate() {
        let t = copper
            .as_ref()
            .and_then(|c| c.get(usize::from(*id) - 1))
            .copied()
            .unwrap_or(0.035);
        out.board.layers.push(Layer {
            name: layers.get(id).cloned().unwrap_or_default(),
            kind: LayerKind::Copper,
            side: match id {
                1 => Some(Side::Top),
                16 => Some(Side::Bottom),
                _ => None,
            },
            position: Some(StackPosition {
                depth,
                thickness: t,
            }),
            purpose: None,
            pair: None,
            counts: None,
        });
        depth = if let Some(d) = &isolate {
            depth + t + d.get(usize::from(*id) - 1).copied().unwrap_or(0.0)
        } else {
            (i + 1) as f64 * (thickness - t) / (ids.len().saturating_sub(1).max(1) as f64)
        };
    }
    out.board.thickness = Some(thickness);
    // A layer map may move a copper layer away from copper, and the stack would no longer fit.
    if mapping.0.is_empty() {
        out.board.strata = strata(
            &out.board.layers,
            &ids,
            isolate.as_deref().filter(|_| copper.is_some()),
        );
        let setup = rules
            .get("layerSetup")
            .filter(|_| !out.board.strata.is_empty());
        if let Some(setup) = setup {
            match dielectric_kinds(setup, &ids) {
                Some(kinds) => {
                    let dielectrics = out
                        .board
                        .strata
                        .iter_mut()
                        .filter(|s| s.kind == StratumKind::Dielectric);
                    for (sheet, kind) in dielectrics.zip(kinds) {
                        sheet.dielectric_type = Some(kind.into());
                    }
                }
                None => note(
                    &mut out.notes,
                    Severity::Dropped,
                    format!(
                        "Core or prepreg of each dielectric is omitted: the layerSetup design rule {setup} does not say a build that can be made"
                    ),
                ),
            }
        }
        out.board.nets_stated = saved_copper.nets_stated();
    }
    let layers::Prepared {
        ids: legend_ids,
        listed,
        drawings,
        mapped,
    } = inventory.prepare(&ids, mapping, design.then_some(named), &mut out)?;
    let mut body_layers = out.board.layers.clone();
    let mut body_graphics = Vec::new();
    saved_copper.draw(
        &ids,
        &legend_ids,
        &drawings,
        &rules,
        (options, &mut body_graphics, &mapped),
        &mut out,
    )?;
    saved_dimensions.draw(&legend_ids, &drawings, &mut out);
    // Only a read that keeps a design gives keepouts, and ours are the areas of pour cutouts.
    if !design {
        out.board.keepouts.clear();
    }
    if design {
        board_model::map_design(&mut out, &listed, named, DesignMapping::default())?;
    }
    if !mapping.0.is_empty() {
        let original = read(bytes)?;
        let before = out.board.copper.clone();
        let drawn = (!out.board.dimensions.is_empty()).then(|| out.board.graphics.clone());
        mapping::apply(&mut out, &original.board.layers, &drawings)?;
        // A dimension points at its lines by place. When the mapping changes the drawings, the
        // lines and texts stay without that link.
        if drawn.is_some_and(|drawn| drawn != out.board.graphics) {
            out.board.dimensions.clear();
        }
        // A pour points at its fill by place, so none stays when the mapping changes copper.
        if before != out.board.copper && !out.board.pours.is_empty() {
            let lost = std::mem::take(&mut out.board.pours).len();
            out.board.pour_notes.clear();
            out.board.zone_settings.notes.clear();
            out.board.zone_settings.pads.clear();
            note(
                &mut out.notes,
                Severity::Info,
                format!("{lost} polygon pour(s) are computed by us and written as fixed copper, not as zones, because a layer mapping changes the copper: a target program cannot fill them again"),
            );
        }
    }
    let mut repeats = BTreeMap::<String, usize>::new();
    for n in &out.notes {
        let count = repeats.entry(n.message.clone()).or_default();
        *count = count.saturating_add(1);
    }
    let mut seen = BTreeSet::new();
    out.notes.retain_mut(|n| {
        if !seen.insert(n.message.clone()) {
            return false;
        }
        if let Some(count) = repeats.get(&n.message).filter(|count| **count > 1) {
            n.message = format!("{count} occurrences: {}", n.message);
        }
        true
    });
    // Printing may reclassify custom layers as silkscreen. Body bounds still use their
    // original roles, or a custom logo could resize a replacement body.
    body_layers.extend(out.board.layers.iter().skip(body_layers.len()).cloned());
    if body_layers == out.board.layers {
        body_layers.clear();
    }
    Ok((out, listed, body_graphics, body_layers))
}
