//! We use the board's pad centers, which already include the part's turn and flip.
use std::collections::{BTreeMap, BTreeSet};

use board_model::circuit::{PartFacts, MAX_FACT_BYTES, MAX_FACT_PINS};
use board_model::{CopperItem, Placement, Point, Side};
use serde_json::{json, Value};

use super::build::{Facts, Notes, Request};
use super::evidence::Evidence;
use super::model::{number, Source};

const MAX_CONNECTORS: usize = 10_000;
const MAX_TOTAL_PINS: usize = 100_000;

#[derive(Clone, Debug, PartialEq)]
pub struct Connector {
    pub body: Option<String>,
    pub reference: String,
    pub at: Option<[f64; 3]>,
    pub rotation_deg: f64,
    pub side: Side,
    pub facing: &'static str,
    pub from: Source,
    pub facing_from: Option<Source>,
    pub pins: Vec<ConnectorPin>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConnectorPin {
    pub number: String,
    pub name: Option<String>,
    pub name_from: Option<Source>,
    pub net: Option<String>,
    pub at: Option<[f64; 3]>,
}

impl Connector {
    pub(super) fn to_json(&self) -> Value {
        let pins = self
            .pins
            .iter()
            .map(|pin| {
                json!({
                    "number": pin.number,
                    "name": pin.name,
                    "net": pin.net,
                    "at": pin.at.map(|p| p.map(number)),
                    "from": {
                        "name": pin.name_from.map(Source::name),
                        "net": pin.net.as_ref().map(|_| Source::Layout.name()),
                    },
                })
            })
            .collect::<Vec<_>>();
        json!({
            "body": self.body,
            "ref": self.reference,
            "at": self.at.map(|p| p.map(number)),
            "rotation_deg": number(self.rotation_deg),
            "side": match self.side { Side::Top => "top", Side::Bottom => "bottom" },
            "facing": self.facing,
            "from": {"connector": self.from.name(), "facing": self.facing_from.map(Source::name)},
            "pins": pins,
        })
    }
}

fn words(name: &str) -> impl Iterator<Item = &str> {
    name.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
}

pub(super) fn connector_name(name: &str) -> bool {
    words(&name.to_ascii_lowercase()).any(|word| {
        matches!(
            word,
            "connector"
                | "conn"
                | "pinheader"
                | "pinsocket"
                | "header"
                | "terminalblock"
                | "boxheader"
                | "jst"
                | "usbc"
                | "rj45"
                | "rj11"
        ) || word
            .strip_prefix("conn")
            .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()))
    })
}

/// Whether the board itself says that a part is a connector: its reference, and its footprint's
/// name or the kind that the file gives it.
fn layout_match(part: &Placement, evidence: Evidence) -> bool {
    let reference = part.designator.trim();
    let prefix = reference.trim_end_matches(|c: char| c.is_ascii_digit());
    prefix.len() < reference.len()
        && matches!(
            prefix.to_ascii_uppercase().as_str(),
            "J" | "X" | "CN" | "P" | "CON" | "CONN"
        )
        && evidence.words(part).names.into_iter().any(connector_name)
}

fn facing(part: &Placement) -> (&'static str, Option<Source>) {
    let lower = part.footprint.to_ascii_lowercase();
    let vertical = words(&lower).any(|s| s == "vertical");
    let horizontal = words(&lower).any(|s| matches!(s, "horizontal" | "rightangle"))
        || words(&lower)
            .zip(words(&lower).skip(1))
            .any(|pair| pair == ("right", "angle"));
    match (vertical, horizontal) {
        (true, false) => (
            match part.side {
                Side::Top => "up",
                Side::Bottom => "down",
            },
            Some(Source::Layout),
        ),
        (false, true) => ("horizontal", Some(Source::Layout)),
        _ => ("unknown", None),
    }
}

#[derive(Default)]
struct Footprint<'a> {
    pins: BTreeMap<&'a str, Contact<'a>>,
    bounds: Option<(Point, Point)>,
}

struct Contact<'a> {
    at: Option<Point>,
    net: Option<&'a str>,
}

impl Footprint<'_> {
    // Two lands can share a number. Both still contribute to the footprint's extent.
    fn include(&mut self, at: Point) {
        let (low, high) = self.bounds.get_or_insert((at, at));
        low.x = low.x.min(at.x);
        low.y = low.y.min(at.y);
        high.x = high.x.max(at.x);
        high.y = high.y.max(at.y);
    }

    fn center(&self, z: f64) -> Option<[f64; 3]> {
        let (low, high) = self.bounds?;
        Some([low.x.midpoint(high.x), low.y.midpoint(high.y), z])
    }
}

fn contacts<'a>(
    own: &[&'a CopperItem],
    parts: &mut BTreeMap<&str, Footprint<'a>>,
    notes: &mut Notes,
) {
    let mut remaining = MAX_TOTAL_PINS;
    for &item in own {
        let (owner, number, at, net) = match item {
            CopperItem::Pad {
                owner,
                number,
                at,
                net,
                ..
            }
            | CopperItem::PolygonPad {
                owner,
                number,
                at,
                net,
                ..
            } => (owner, number, *at, net.as_deref()),
            _ => continue,
        };
        let Some(reference) = owner.as_deref() else {
            continue;
        };
        let Some(part) = parts.get_mut(reference) else {
            continue;
        };
        let Some(number) = number.as_deref().filter(|n| !n.trim().is_empty()) else {
            notes.add("unnumbered connector pads are left out", reference);
            continue;
        };
        part.include(at);
        let net = net.filter(|s| !s.is_empty());
        if net.is_some_and(|s| s.len() > MAX_FACT_BYTES) {
            notes.add("long connector net names are left out", reference);
        }
        let net = net.filter(|s| s.len() <= MAX_FACT_BYTES);
        if let Some(pin) = part.pins.get_mut(number) {
            if pin.at != Some(at) {
                pin.at = None;
                notes.add("one connector pin has several positions", reference);
            }
            if pin.net != net {
                pin.net = None;
                notes.add("one connector pin has conflicting nets", reference);
            }
        } else if remaining == 0
            || part.pins.len() >= MAX_FACT_PINS
            || number.len() > MAX_FACT_BYTES
        {
            notes.add(
                "connector pins beyond the size or count limit are left out",
                reference,
            );
        } else {
            remaining = remaining.saturating_sub(1);
            part.pins.insert(number, Contact { at: Some(at), net });
        }
    }
}

pub(super) fn pin_name<'a>(part: Option<&'a PartFacts>, number: &str) -> Option<&'a str> {
    let name = part?.pins.get(number)?.name.trim();
    (!name.is_empty() && name != "~").then_some(name)
}

fn pins(
    part: &Footprint<'_>,
    reference: &str,
    z: Option<f64>,
    facts: &Facts,
    notes: &mut Notes,
) -> Vec<ConnectorPin> {
    let layout = facts.layout.parts.get(reference);
    let schematic = facts.schematic.parts.get(reference);
    if schematic.is_some_and(|p| p.pins.keys().any(|n| !part.pins.contains_key(n.as_str()))) {
        notes.add(
            "schematic connector pins without matching pads are left out",
            reference,
        );
    }
    part.pins
        .iter()
        .map(|(&number, pin)| {
            let named = match (pin_name(layout, number), pin_name(schematic, number)) {
                (Some(a), Some(b)) if a != b => {
                    notes.add("connector pin names disagree", reference);
                    None
                }
                (Some(name), _) => Some((name, Source::Layout)),
                (_, Some(name)) => Some((name, Source::Schematic)),
                _ => None,
            };
            let named = named.filter(|(name, _)| name.len() <= MAX_FACT_BYTES);
            if named.is_none() {
                notes.add("a connector pin name is unknown", reference);
            }
            ConnectorPin {
                number: number.to_string(),
                name: named.map(|(n, _)| n.to_string()),
                name_from: named.map(|(_, source)| source),
                net: pin.net.map(str::to_string),
                at: pin.at.zip(z).map(|(p, z)| [p.x, p.y, z]),
            }
        })
        .collect()
}

/// `own` has the pads of the board's parts, each pad once.
pub(super) fn collect(
    request: &Request<'_>,
    own: &[&CopperItem],
    facts: &Facts,
    shared: &BTreeSet<&str>,
    body: &dyn Fn(usize) -> Option<String>,
    notes: &mut Notes,
) -> Vec<Connector> {
    let board = request.board;
    let mut parts = BTreeMap::new();
    let mut found = Vec::new();
    for (index, part) in board.components.iter().enumerate() {
        let reference = part.designator.as_str();
        if reference.trim().is_empty() {
            continue;
        }
        let from = if layout_match(part, facts.evidence) {
            Source::Layout
        } else if !shared.contains(reference)
            && facts
                .schematic
                .parts
                .get(reference)
                .is_some_and(|p| p.symbols.iter().any(|s| connector_name(s)))
        {
            Source::Schematic
        } else {
            continue;
        };
        if found.len() >= MAX_CONNECTORS {
            notes.add("connectors beyond the count limit are left out", reference);
            continue;
        }
        if shared.contains(reference) {
            notes.add(
                "connectors sharing a reference have no pin assignments",
                reference,
            );
        } else {
            parts.insert(reference, Footprint::default());
        }
        found.push((index, part, from));
    }
    if !parts.is_empty() {
        contacts(own, &mut parts, notes);
    }
    let top = board.stack.as_ref().map(|s| s.body_top).or(board.thickness);
    found
        .into_iter()
        .map(|(index, part, from)| {
            let reference = part.designator.as_str();
            let z = match part.side {
                Side::Top => top,
                Side::Bottom => Some(0.0),
            };
            let footprint = parts.remove(reference).unwrap_or_default();
            if z.is_none() {
                notes.add("connector pin heights are unknown", reference);
            }
            let at = z.and_then(|z| footprint.center(z));
            if at.is_none() {
                notes.add("the connector footprint center is unknown", reference);
            }
            let (facing, facing_from) = facing(part);
            if facing_from.is_none() {
                notes.add("the connector facing is unknown", reference);
            }
            Connector {
                body: body(index),
                reference: reference.to_string(),
                at,
                rotation_deg: part.rotation_deg,
                side: part.side,
                facing,
                from,
                facing_from,
                pins: pins(&footprint, reference, z, facts, notes),
            }
        })
        .collect()
}
