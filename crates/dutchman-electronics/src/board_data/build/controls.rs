//! Evidence for controls comes from part and pin names and the board's own copper.

use std::collections::{BTreeMap, BTreeSet};

use board_model::{Board, CopperItem, Placement, Point, Side};
use serde_json::json;

use super::{
    formats, knobs, pads_by_part, part_facts, Facts, Notes, Pads, Request, Source, MAX_PADS,
};
use crate::board_data::{model::number, Controls};

const MAX_CONTROLS: usize = 10_000;

/// Keep the first source (layout first), but never settle a disagreement by order.
pub(super) struct Evidence<T> {
    pub(super) first: Option<(T, Source)>,
    pub(super) conflict: bool,
}

impl<T> Default for Evidence<T> {
    fn default() -> Self {
        Self {
            first: None,
            conflict: false,
        }
    }
}

impl<T: Copy + Eq> Evidence<T> {
    pub(super) fn add(&mut self, value: T, source: Source) {
        self.conflict |= self.first.get_or_insert((value, source)).0 != value;
    }

    pub(super) fn known(&self) -> Option<(T, Source)> {
        self.first.filter(|_| !self.conflict)
    }
}

#[derive(Default)]
struct Description {
    point: Option<Source>,
    button: Option<Source>,
    jumper: Option<Source>,
    kind: Evidence<&'static str>,
    state: Evidence<&'static str>,
    normally_open: Evidence<bool>,
}

impl Description {
    fn scan(&mut self, name: &str, source: Source) {
        let lower = name.to_ascii_lowercase();
        let words = lower
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|w| !w.is_empty());
        // A signal label such as OPEN_DRAIN does not describe a jumper's state.
        let marking = !words.clone().any(|w| matches!(w, "not" | "never" | "no"))
            && (words.clone().count() == 1
                || words.clone().any(|word| {
                    matches!(
                        word.trim_end_matches(|c: char| c.is_ascii_digit()),
                        "jumper"
                            | "solderjumper"
                            | "solderbridge"
                            | "bridge"
                            | "sj"
                            | "jp"
                            | "jumperheader"
                            | "headerjumper"
                    )
                }));
        let cell = words
            .clone()
            .any(|word| matches!(word, "cell" | "battery" | "holder"));
        let mut previous = "";
        for word in words {
            // A number may describe the position, as in Bridged12.
            let word = word.trim_end_matches(|c: char| c.is_ascii_digit());
            match (previous, word) {
                (_, "testpoint" | "testpad") | ("test", "point" | "pad") => {
                    self.point.get_or_insert(source);
                }
                (_, "button" | "pushbutton" | "pushswitch" | "tactswitch" | "tactile" | "tact")
                | ("sw" | "switch", "push")
                | ("push" | "tact" | "tactile", "switch")
                    if !cell =>
                {
                    self.button.get_or_insert(source);
                }
                (_, "solderjumper" | "solderbridge") | ("solder", "jumper" | "bridge") => {
                    self.jumper.get_or_insert(source);
                    self.kind.add("solder", source);
                }
                (_, "jumperheader" | "headerjumper") => {
                    self.jumper.get_or_insert(source);
                    self.kind.add("header", source);
                }
                (_, "jumper") => {
                    self.jumper.get_or_insert(source);
                }
                (_, "header" | "pinheader") => self.kind.add("header", source),
                (_, "open" | "unbridged") if marking => self.state.add("open", source),
                (_, "closed" | "bridged") if marking => self.state.add("closed", source),
                _ => {}
            }
            match (previous, word) {
                ("push" | "button" | "pushbutton" | "sw", "no") | ("normally", "open") => {
                    self.normally_open.add(true, source)
                }
                ("push" | "button" | "pushbutton" | "sw", "nc") | ("normally", "closed") => {
                    self.normally_open.add(false, source)
                }
                _ => {}
            }
            previous = word;
        }
    }

    /// What the part's own names say: its reference, footprint, and value.
    fn own(part: &Placement, facts: &Facts) -> Self {
        let mut d = Self::default();
        let reference = part.designator.trim().to_ascii_uppercase();
        let prefix = reference.trim_end_matches(|c: char| c.is_ascii_digit());
        if prefix.len() < reference.len() {
            match prefix {
                "TP" => d.point = Some(Source::Layout),
                "BTN" | "PB" => d.button = Some(Source::Layout),
                "JP" => d.jumper = Some(Source::Layout),
                "SJ" => {
                    d.jumper = Some(Source::Layout);
                    d.kind.add("solder", Source::Layout);
                }
                _ => {}
            }
        }
        let own = facts.evidence.words(part);
        for name in own.names {
            d.scan(name, Source::Layout);
        }
        for value in own.values {
            d.scan(value, facts.evidence.value_source());
        }
        d
    }

    fn read(part: &Placement, facts: &Facts, shared: bool) -> Self {
        let mut d = Self::own(part, facts);
        if !shared {
            for (found, source) in part_facts(facts, &part.designator) {
                if let Some(found) = found {
                    for name in found.names.iter().chain(&found.value) {
                        d.scan(name, source);
                    }
                }
            }
        }
        d
    }
}

/// Whether the part's own names call it a test point, a button, or a jumper. A library's name does
/// not: one library can hold buttons and slide switches.
pub(super) fn claims(part: &Placement, facts: &Facts, shared: bool) -> bool {
    let mut d = Description::own(part, facts);
    let found = part_facts(facts, &part.designator);
    for (found, source) in found.iter().filter(|_| !shared) {
        let Some(found) = found else { continue };
        // The first name is the library's.
        let names = found.names.iter().skip(1).chain(&found.symbols);
        for name in names.chain(&found.value) {
            d.scan(name, *source);
        }
    }
    d.point.or(d.button).or(d.jumper).is_some()
}

#[derive(Default)]
struct Copper<'a> {
    single: Option<Contact<'a>>,
    row: Vec<(&'a str, Point)>,
    count: usize,
    incomplete: bool,
}

#[derive(Clone, Copy)]
struct Contact<'a> {
    at: Point,
    side: Option<Side>,
    pin: Option<&'a str>,
    net: Option<&'a str>,
}

/// On a straight three-pad row we list the two neighbors of the middle pad.
fn positions<'a>(c: &Copper<'a>, kind: Option<(&str, Source)>) -> Option<Vec<[&'a str; 2]>> {
    if c.incomplete || c.count > 3 {
        return None;
    }
    match c.row.as_slice() {
        [(a, _), (b, _)] if a != b => Some(vec![[a, b]]),
        [a, b, d] if kind.is_some() && a.0 != b.0 && a.0 != d.0 && b.0 != d.0 => {
            let mut row = [*a, *b, *d];
            // A turned part's pads miss one line by the rounding of the turn.
            let level = |a: f64, b: f64| (a - b).abs() <= 1e-7;
            let horizontal = level(a.1.y, b.1.y) && level(b.1.y, d.1.y);
            let vertical = level(a.1.x, b.1.x) && level(b.1.x, d.1.x);
            if !horizontal && !vertical {
                return None;
            }
            let axis = |p: Point| if horizontal { p.x } else { p.y };
            row.sort_by(|a, b| axis(a.1).total_cmp(&axis(b.1)));
            let [left, middle, right] = row;
            (axis(left.1) < axis(middle.1) && axis(middle.1) < axis(right.1))
                .then_some(vec![[left.0, middle.0], [middle.0, right.0]])
        }
        _ => None,
    }
}

fn collect_copper<'a>(
    board: &Board,
    own: &[&'a CopperItem],
    result: &mut BTreeMap<&str, Copper<'a>>,
) {
    for &item in own {
        let (owner, number, net, at, layer) = match item {
            CopperItem::Pad {
                owner,
                number,
                net,
                at,
                layer,
                ..
            }
            | CopperItem::PolygonPad {
                owner,
                number,
                net,
                at,
                layer,
                ..
            } => (owner, number, net, at, layer),
            _ => continue,
        };
        let Some(owner) = owner.as_deref() else {
            continue;
        };
        let Some(c) = result.get_mut(owner) else {
            continue;
        };
        c.count = c.count.saturating_add(1);
        let pin = number.as_deref().filter(|n| !n.is_empty());
        c.incomplete |= pin.is_none() || c.count > MAX_PADS;
        if let Some(n) = pin.filter(|_| c.count <= 3) {
            c.row.push((n, *at));
        }
        c.single = (c.count == 1).then_some(Contact {
            at: *at,
            side: board.layers.get(*layer).and_then(|l| l.side),
            pin,
            net: net.as_deref(),
        });
    }
}

/// The height of the outer copper face, without the extra pad copper.
pub(super) fn copper_height(request: &Request<'_>, side: Side) -> Option<f64> {
    height(request, side, 0.0)
}

/// Match the solid copper drawing, including the extra pad copper in docs/kicad-stackup.md.
pub(super) fn pad_height(request: &Request<'_>, side: Side) -> Option<f64> {
    let kicad = request.format == "kicad_pcb";
    height(request, side, if kicad { 0.005 } else { 0.0 })
}

fn height(request: &Request<'_>, side: Side, extra: f64) -> Option<f64> {
    let (base, [top, bottom]) = match &request.board.stack {
        Some(stack) => (stack.body_top, stack.copper),
        None => {
            let [top, _] = request.planes?;
            (top, [crate::overlay::COPPER_THICKNESS; 2])
        }
    };
    let z = match side {
        Side::Top => base + top + extra,
        Side::Bottom => -bottom - extra,
    };
    z.is_finite().then_some(z)
}

fn side_name(side: Side) -> &'static str {
    match side {
        Side::Top => "top",
        Side::Bottom => "bottom",
    }
}

fn closes(
    part: &Placement,
    pads: &Pads,
    facts: &Facts,
    d: &Description,
) -> Option<([String; 2], Source)> {
    let mut common = Evidence::default();
    let mut open = Evidence::default();
    let mut closed = Evidence::default();
    for number in pads.keys() {
        let mut record = |name: &str, source| match name.to_ascii_uppercase().as_str() {
            "COM" | "COMMON" => common.add(number, source),
            "NO" | "N.O." => open.add(number, source),
            "NC" | "N.C." => closed.add(number, source),
            _ => {}
        };
        record(number, Source::Layout);
        for (found, source) in part_facts(facts, &part.designator) {
            if let Some(pin) = found.and_then(|f| f.pins.get(number)) {
                record(&pin.name, source);
            }
        }
    }
    if common.conflict || open.conflict || closed.conflict || d.normally_open.conflict {
        return None;
    }
    if let (Some((a, sa)), Some((b, sb))) = (common.known(), open.known()) {
        if a == b
            || closed.first.is_some_and(|(n, _)| n == a || n == b)
            || (pads.len() == 2 && d.normally_open.first.is_some_and(|(no, _)| !no))
        {
            return None;
        }
        let source = if [sa, sb].contains(&Source::Schematic) {
            Source::Schematic
        } else {
            Source::Layout
        };
        return Some(([a.clone(), b.clone()], source));
    }
    let (true, source) = d.normally_open.known()? else {
        return None;
    };
    if pads.len() != 2 || closed.first.is_some() {
        return None;
    }
    let mut pins = pads.keys();
    Some(([pins.next()?.clone(), pins.next()?.clone()], source))
}

/// `own` has the pads of the board's parts, each pad once.
pub(super) fn read(
    request: &Request<'_>,
    body: &dyn Fn(usize) -> Option<String>,
    facts: &Facts,
    own: &[&CopperItem],
    shared: &BTreeSet<&str>,
    notes: &mut Notes,
) -> Controls {
    let mut out = Controls::default();
    let mut copper = BTreeMap::new();
    let mut parts = Vec::new();
    let empty = Pads::new();
    for (index, part) in request.board.components.iter().enumerate() {
        let r = part.designator.as_str();
        let duplicate = shared.contains(r);
        if formats::finds_switches(request.format) && knobs::takes(request, part, facts, duplicate)
        {
            continue;
        }
        let d = Description::read(part, facts, duplicate);
        let sources = [d.point, d.button, d.jumper];
        let Some(source) = sources.into_iter().flatten().next() else {
            continue;
        };
        if parts.len() >= MAX_CONTROLS {
            notes.add("controls after the first 10000 are left out", r);
            break;
        }
        if sources.iter().flatten().count() != 1 || r.trim().is_empty() {
            notes.add(
                "the control has conflicting names or no reference and is left out",
                r,
            );
            continue;
        }
        if !duplicate {
            copper.insert(r, Copper::default());
        }
        parts.push((index, part, d, source));
    }
    if !copper.is_empty() {
        collect_copper(request.board, own, &mut copper);
    }
    let pads = if parts.is_empty() {
        BTreeMap::new()
    } else {
        pads_by_part(own.iter().copied())
    };
    for (index, part, d, source) in parts {
        let r = part.designator.as_str();
        let c = copper.get(r);
        let own = c.and_then(|_| pads.get(r)).unwrap_or(&empty);
        let body = body(index);
        if d.point.is_some() {
            let pad = c.and_then(|p| p.single);
            let net = pad.and_then(|p| p.net);
            let side = pad.and_then(|p| p.side).unwrap_or(part.side);
            let at = pad
                .zip(pad_height(request, side))
                .map(|(p, z)| [p.at.x, p.at.y, z].map(number));
            if net.is_none() || at.is_none() {
                notes.add("the test point's net or position is unknown", r);
            }
            out.test_points.push(json!({
                "ref": r, "body": body, "copper": pad.and_then(|p| p.pin),
                "net": net, "at": at, "side": side_name(side),
                "from": {"part": source.name(), "net": net.map(|_| "layout"), "at": at.as_ref().map(|_| "layout")}
            }));
            continue;
        }
        let complete = c.is_some_and(|p| !p.incomplete) && !own.is_empty();
        if !complete || own.values().any(Option::is_none) {
            notes.add("some control pins or nets are missing or ambiguous", r);
        }
        let pins: Vec<_> = own
            .iter()
            .map(|(pin, net)| json!({"pin": pin, "net": net}))
            .collect();
        let pin_source = (!pins.is_empty()).then_some("layout");
        if d.button.is_some() {
            let pair = if complete {
                closes(part, own, facts, &d)
            } else {
                None
            };
            if pair.is_none() {
                notes.add("which pins close when pressed is unknown", r);
            }
            out.buttons.push(json!({
                "ref": r, "body": body, "pins": pins,
                "closes": pair.as_ref().map_or(json!("unknown"), |(p,_)| json!(p)),
                "from": {"part": source.name(), "pins": pin_source, "closes": pair.map(|(_,s)| s.name())}
            }));
        } else {
            let kind = d.kind.known();
            let state = d.state.known();
            let positions = c.and_then(|c| positions(c, kind));
            let position_source = positions.as_ref().map(|pairs| {
                match kind {
                    // Three pads are a row of neighbors only on a part of a known kind.
                    Some((_, source)) if pairs.len() == 2 => source.name(),
                    _ => "layout",
                }
            });
            if kind.is_none() || state.is_none() || positions.is_none() {
                notes.add("the jumper's kind, positions, or drawn state is unknown", r);
            }
            out.jumpers.push(json!({
                "ref": r, "body": body, "pins": pins,
                "kind": kind.map_or("unknown", |(k,_)| k),
                "positions": positions.as_ref().map_or(json!("unknown"), |p| json!(p)),
                "state": state.map_or("unknown", |(s,_)| s),
                "from": {"part": source.name(), "pins": pin_source, "kind": kind.map(|(_,s)| s.name()),
                    "positions": position_source, "state": state.map(|(_,s)| s.name())}
            }));
        }
    }
    out
}
