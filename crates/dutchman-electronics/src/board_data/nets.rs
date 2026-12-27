//! What lights an LED or switches a buzzer on: from each of its ends we go through series
//! resistors, and through a transistor whose pins are named, to a supply, to ground, or to a net
//! that something drives. Every walk is bounded and passes no resistor twice.

use std::collections::{BTreeMap, BTreeSet};

use super::detect::letters;
use super::{LitWhen, Source};

/// The most resistors one walk passes.
const MAX_STEPS: usize = 8;
/// A net with more resistors than this is not followed.
const MAX_NET_RESISTORS: usize = 16;
/// We look for parts beside another one on a net with at most this many diodes and resistors.
const MAX_BESIDE: usize = 64;

/// Whether a net's name says ground. A sheet's path in front of the name is left off.
pub(super) fn is_ground(net: &str) -> bool {
    let name = last_name(net);
    let numbered = |rest: &str| rest.starts_with('_') || rest.chars().all(|c| c.is_ascii_digit());
    matches!(
        name.as_str(),
        "AGND"
            | "DGND"
            | "PGND"
            | "SGND"
            | "CGND"
            | "GNDA"
            | "GNDD"
            | "GNDPWR"
            | "VSS"
            | "AVSS"
            | "DVSS"
            | "0V"
    ) || name.strip_prefix("GND").is_some_and(numbered)
}

/// Whether a net's name rules out a positive supply, whatever a file says about it: a negative
/// supply, or a ground whose name is not in our list.
pub(super) fn never_supply(net: &str) -> bool {
    let name = last_name(net).to_ascii_uppercase();
    name.starts_with('-')
        || ["GND", "VSS", "VEE", "EARTH"]
            .iter()
            .any(|word| name.contains(word))
}

fn last_name(net: &str) -> String {
    net.rsplit('/')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase()
}

/// A voltage written as a name: "5V", "3V3", "3.3V", "1V8".
fn is_voltage(name: &str) -> bool {
    let Some((whole, rest)) = name.split_once('V') else {
        return false;
    };
    let number = |t: &str| {
        !t.is_empty()
            && t.chars().all(|c| c.is_ascii_digit() || c == '.')
            && t.starts_with(|c: char| c.is_ascii_digit())
    };
    number(whole) && (rest.is_empty() || rest.chars().all(|c| c.is_ascii_digit()))
}

/// Whether a net's name says a positive supply.
pub(super) fn is_rail_name(net: &str) -> bool {
    const SUPPLIES: [&str; 12] = [
        "VCC", "VDD", "AVCC", "AVDD", "DVDD", "IOVDD", "VBUS", "VUSB", "VIN", "VBAT", "VSYS",
        "VMOT",
    ];
    let name = last_name(net);
    if let Some(rest) = name.strip_prefix('+') {
        return rest.starts_with(|c: char| c.is_ascii_digit()) && is_voltage_start(rest)
            || SUPPLIES.contains(&rest)
            || rest == "BATT";
    }
    // "VCC", "VCC2", "VDD_3V3", but not "VCC_EN", which is a signal.
    let supply = SUPPLIES.iter().any(|base| {
        name.strip_prefix(base).is_some_and(|rest| {
            rest.chars().all(|c| c.is_ascii_digit())
                || rest.strip_prefix('_').is_some_and(is_voltage)
        })
    });
    supply || is_voltage(&name)
}

/// "3V3", "12V", "5V_USB": a voltage and, after `+`, anything behind an underscore.
fn is_voltage_start(name: &str) -> bool {
    is_voltage(name.split('_').next().unwrap_or_default())
}

/// A resistor's value in ohms: "330", "330R", "4k7", "2.2k", "1M", "100 ohm". A small "m" is
/// refused, since it may mean mega or milli.
pub(super) fn ohms(value: &str) -> Option<f64> {
    let mut tokens = value.split_whitespace();
    let mut text = tokens.next()?.to_string();
    if let Some(next @ ("k" | "K" | "M")) = tokens.next() {
        text.push_str(next);
    }
    let lower = text.to_lowercase();
    for unit in ["ohms", "ohm", "\u{3c9}", "\u{2126}"] {
        if lower.ends_with(unit) {
            let keep = lower.len().saturating_sub(unit.len());
            text = text
                .chars()
                .take(lower.get(..keep)?.chars().count())
                .collect();
            break;
        }
    }
    let text = text.replace(',', ".");
    let at = text.find(|c: char| !(c.is_ascii_digit() || c == '.'));
    let (whole, rest) = text.split_at(at.unwrap_or(text.len()));
    let mut rest_chars = rest.chars();
    let scale = match rest_chars.next() {
        None | Some('R') => 1.0,
        Some('k' | 'K') => 1e3,
        Some('M') => 1e6,
        Some(_) => return None,
    };
    let fraction = rest_chars.as_str();
    // "0603" is a size, not a value.
    if whole.len() > 1 && whole.starts_with('0') && !whole.starts_with("0.") {
        return None;
    }
    let number = if fraction.is_empty() {
        whole.to_string()
    } else if fraction.chars().all(|c| c.is_ascii_digit()) && !whole.contains('.') {
        format!("{whole}.{fraction}")
    } else {
        return None;
    };
    let ohms = number.parse::<f64>().ok()? * scale;
    (ohms.is_finite() && (0.0..=1e9).contains(&ohms)).then_some(ohms)
}

/// What one pin of a transistor does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Role {
    /// Base or gate.
    Control,
    /// Collector or drain.
    Switched,
    /// Emitter or source.
    Common,
}

pub(super) fn role(name: &str) -> Option<Role> {
    match name.to_ascii_uppercase().as_str() {
        "B" | "BASE" | "G" | "GATE" => Some(Role::Control),
        "C" | "COLLECTOR" | "D" | "DRAIN" => Some(Role::Switched),
        "E" | "EMITTER" | "S" | "SOURCE" => Some(Role::Common),
        _ => None,
    }
}

/// How a part counts on a net.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Kind {
    /// A resistor between two nets, with its value and the file that states it.
    Resistor(Option<(f64, Source)>),
    /// An LED, a capacitor, a test point: it drives nothing and stands in no way.
    Ignored,
    /// Something we do not pass: a diode, a coil, a fuse, a solder jumper, a resistor array.
    Blocking,
    /// A transistor, with each pad's role when the names prove all of them.
    Transistor(Option<BTreeMap<String, (Role, Source)>>),
    /// Anything that can set a net's level: a chip, a connector, a switch.
    Driver,
}

/// One part, for the walks.
#[derive(Clone, Debug)]
pub(super) struct Node {
    pub reference: String,
    pub kind: Kind,
    /// Its pads' numbers and nets.
    pub pads: Vec<(String, Option<String>)>,
}

#[derive(Default)]
struct Net {
    resistors: Vec<usize>,
    blocking: Vec<usize>,
    drivers: bool,
    transistors: Vec<(usize, Option<Role>)>,
}

/// Where one end of an LED leads.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) enum End {
    Rail(String),
    Ground,
    /// A net that something drives.
    Signal(String),
    /// A transistor to ground (`rail` is `None`) or to a supply, controlled by a net.
    Switch {
        control: String,
        rail: Option<String>,
        from: Source,
    },
    #[default]
    Open,
}

/// One walk from an LED's end.
#[derive(Clone, Debug, Default)]
pub(super) struct Walk {
    pub end: End,
    pub through: Vec<String>,
    /// The values of the resistors in the LED's own current path.
    pub ohms: Vec<Option<(f64, Source)>>,
    /// Whether a supply was known only from the schematic.
    pub schematic_supply: bool,
}

pub(super) struct Graph<'a> {
    nodes: &'a [Node],
    nets: BTreeMap<&'a str, Net>,
    /// Supplies that a file marks, with the file.
    supplies: &'a BTreeMap<String, Source>,
}

impl<'a> Graph<'a> {
    pub fn new(nodes: &'a [Node], supplies: &'a BTreeMap<String, Source>) -> Self {
        let mut nets: BTreeMap<&str, Net> = BTreeMap::new();
        for (index, node) in nodes.iter().enumerate() {
            let mut seen = BTreeSet::new();
            for (number, net) in &node.pads {
                let Some(name) = net.as_deref() else {
                    continue;
                };
                let role = match &node.kind {
                    Kind::Transistor(Some(roles)) => roles.get(number).map(|r| r.0),
                    _ => None,
                };
                if !seen.insert((name, role.map(|r| r as u8))) {
                    continue;
                }
                let entry = nets.entry(name).or_default();
                match node.kind {
                    Kind::Resistor(_) => entry.resistors.push(index),
                    Kind::Ignored => {}
                    Kind::Blocking => entry.blocking.push(index),
                    Kind::Transistor(_) => entry.transistors.push((index, role)),
                    Kind::Driver => entry.drivers = true,
                }
            }
        }
        Self {
            nodes,
            nets,
            supplies,
        }
    }

    fn rail(&self, net: &str) -> bool {
        !is_ground(net)
            && (is_rail_name(net) || (self.supplies.contains_key(net) && !never_supply(net)))
    }

    /// The nets of a resistor's other side, when it is between `net` and one other net.
    fn across(&self, resistor: usize, net: &str) -> Option<&'a str> {
        let node = self.nodes.get(resistor)?;
        let mut others = node
            .pads
            .iter()
            .filter_map(|(_, n)| n.as_deref())
            .filter(|n| *n != net);
        let other = others.next()?;
        others.all(|n| n == other).then_some(other)
    }

    /// The one net of a transistor's pads of one role, and the file that names them.
    fn pin(&self, transistor: usize, role: Role) -> Option<(&'a str, Source)> {
        let node = self.nodes.get(transistor)?;
        let Kind::Transistor(Some(roles)) = &node.kind else {
            return None;
        };
        let mut found: Option<(&str, Source)> = None;
        for (number, net) in &node.pads {
            let Some((here, source)) = roles.get(number) else {
                continue;
            };
            if *here != role {
                continue;
            }
            let net = net.as_deref()?;
            if found.is_some_and(|f| f.0 != net) {
                return None;
            }
            found = Some((net, *source));
        }
        found
    }

    /// The diodes and resistors that lie directly between two nets. Beside a part on the same two
    /// nets, such as a buzzer, they do not change which level switches it.
    pub fn beside(&self, a: &str, b: &str) -> BTreeSet<usize> {
        let (Some(first), Some(second)) = (self.nets.get(a), self.nets.get(b)) else {
            return BTreeSet::new();
        };
        let count = |net: &Net| net.blocking.len().saturating_add(net.resistors.len());
        let fewer = if count(first) <= count(second) {
            first
        } else {
            second
        };
        if count(fewer) > MAX_BESIDE {
            return BTreeSet::new();
        }
        let between = |index: &usize| {
            self.nodes.get(*index).is_some_and(|node| {
                let nets: BTreeSet<Option<&str>> =
                    node.pads.iter().map(|(_, net)| net.as_deref()).collect();
                (matches!(node.kind, Kind::Resistor(_)) || letters(&node.reference) == "D")
                    && nets == BTreeSet::from([Some(a), Some(b)])
            })
        };
        fewer
            .blocking
            .iter()
            .chain(&fewer.resistors)
            .copied()
            .filter(between)
            .collect()
    }

    /// Goes from one end of an LED, on `start`, away from it. `anode` says which end.
    pub fn walk(&self, start: Option<&str>, anode: bool) -> Walk {
        self.walk_past(start, anode, &BTreeSet::new())
    }

    /// The same for any part with a plus and a minus end, past the parts in `beside`.
    pub fn walk_past(&self, start: Option<&str>, anode: bool, beside: &BTreeSet<usize>) -> Walk {
        let mut out = Walk::default();
        let Some(mut net) = start else {
            return out;
        };
        let mut used = BTreeSet::new();
        for _ in 0..=MAX_STEPS {
            if is_ground(net) {
                out.end = End::Ground;
                return out;
            }
            if self.rail(net) {
                out.schematic_supply =
                    !is_rail_name(net) && self.supplies.get(net) == Some(&Source::Schematic);
                out.end = End::Rail(net.to_string());
                return out;
            }
            let Some(here) = self.nets.get(net) else {
                return out;
            };
            if here.drivers {
                out.end = End::Signal(net.to_string());
                return out;
            }
            let blocked = here.blocking.iter().any(|b| !beside.contains(b));
            if blocked || here.resistors.len() > MAX_NET_RESISTORS {
                return out;
            }
            let mut onward = here
                .resistors
                .iter()
                .filter(|r| !used.contains(*r) && !beside.contains(*r));
            let next = onward.next().copied();
            if onward.next().is_some() {
                return out;
            }
            match (next, here.transistors.as_slice()) {
                (Some(resistor), []) => {
                    let Some(node) = self.nodes.get(resistor) else {
                        return out;
                    };
                    let (Some(other), Kind::Resistor(value)) =
                        (self.across(resistor, net), &node.kind)
                    else {
                        return out;
                    };
                    used.insert(resistor);
                    out.through.push(node.reference.clone());
                    out.ohms.push(*value);
                    net = other;
                }
                (None, [(transistor, Some(Role::Switched))]) => {
                    self.switch(*transistor, anode, &mut used, &mut out);
                    return out;
                }
                _ => return out,
            }
        }
        out
    }

    /// A transistor between the LED and ground (on the cathode's side) or a supply (on the
    /// anode's): it conducts while its base or gate is high for the first, low for the second.
    fn switch(&self, transistor: usize, anode: bool, used: &mut BTreeSet<usize>, out: &mut Walk) {
        let (Some(node), Some((common, from)), Some((mut net, _))) = (
            self.nodes.get(transistor),
            self.pin(transistor, Role::Common),
            self.pin(transistor, Role::Control),
        ) else {
            return;
        };
        let rail = if anode {
            if !self.rail(common) {
                return;
            }
            Some(common.to_string())
        } else {
            if !is_ground(common) {
                return;
            }
            None
        };
        out.through.push(node.reference.clone());
        // On to what drives the base: resistors to a supply or ground only hold its level.
        for _ in 0..=MAX_STEPS {
            if is_ground(net) || self.rail(net) {
                return;
            }
            let Some(here) = self.nets.get(net) else {
                return;
            };
            if here.drivers {
                out.end = End::Switch {
                    control: net.to_string(),
                    rail,
                    from,
                };
                return;
            }
            let other_transistor = here.transistors.iter().any(|t| t.0 != transistor);
            if !here.blocking.is_empty()
                || other_transistor
                || here.resistors.len() > MAX_NET_RESISTORS
            {
                return;
            }
            let mut onward = here.resistors.iter().filter_map(|&r| {
                let other = self.across(r, net)?;
                (!used.contains(&r) && !is_ground(other) && !self.rail(other)).then_some((r, other))
            });
            let (Some((resistor, other)), None) = (onward.next(), onward.next()) else {
                return;
            };
            used.insert(resistor);
            out.through
                .extend(self.nodes.get(resistor).map(|n| n.reference.clone()));
            net = other;
        }
    }
}

/// What the two walks of one LED add up to.
#[derive(Debug, Default)]
pub(super) struct Lighting {
    pub lit_when: LitWhen,
    pub net: Option<String>,
    pub rail: Option<String>,
    /// Set when the schematic was needed for the answer.
    pub schematic: bool,
}

/// Combines the anode's walk with the cathode's.
pub(super) fn combine(anode: &Walk, cathode: &Walk) -> Lighting {
    let mut out = Lighting {
        schematic: anode.schematic_supply || cathode.schematic_supply,
        ..Lighting::default()
    };
    let lit = |out: &mut Lighting, when, net: &str| {
        out.lit_when = when;
        out.net = Some(net.to_string());
    };
    match (&anode.end, &cathode.end) {
        (End::Rail(rail), end) => {
            out.rail = Some(rail.clone());
            match end {
                End::Ground => out.lit_when = LitWhen::Always,
                End::Signal(net) => lit(&mut out, LitWhen::Low, net),
                End::Switch {
                    control,
                    rail: None,
                    from,
                } => {
                    lit(&mut out, LitWhen::High, control);
                    out.schematic |= *from == Source::Schematic;
                }
                _ => {}
            }
        }
        (End::Signal(net), End::Ground) => lit(&mut out, LitWhen::High, net),
        (
            End::Switch {
                control,
                rail: Some(rail),
                from,
            },
            end,
        ) => {
            out.rail = Some(rail.clone());
            if *end == End::Ground {
                lit(&mut out, LitWhen::Low, control);
                out.schematic |= *from == Source::Schematic;
            }
        }
        _ => {}
    }
    out
}

impl<'a> Graph<'a> {
    /// The first of `inputs` that data sent on `start` reaches, directly or through series
    /// resistors.
    pub fn reaches(&self, start: &str, inputs: &BTreeSet<String>) -> Option<String> {
        let mut net: &str = start;
        let mut used = BTreeSet::new();
        for _ in 0..=MAX_STEPS {
            if inputs.contains(net) {
                return Some(net.to_string());
            }
            let here = self.nets.get(net)?;
            if here.drivers || !here.blocking.is_empty() || here.resistors.len() > MAX_NET_RESISTORS
            {
                return None;
            }
            let mut onward = here.resistors.iter().filter(|r| !used.contains(*r));
            let (Some(&resistor), None) = (onward.next(), onward.next()) else {
                return None;
            };
            used.insert(resistor);
            net = self.across(resistor, net)?;
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(reference: &str, kind: Kind, nets: &[&str]) -> Node {
        Node {
            reference: reference.to_string(),
            kind,
            pads: nets
                .iter()
                .enumerate()
                .map(|(i, net)| ((i + 1).to_string(), Some((*net).to_string())))
                .collect(),
        }
    }

    #[test]
    fn supply_and_ground_names() {
        for rail in [
            "+3V3",
            "+5V",
            "5V",
            "3.3V",
            "VCC",
            "VDD_3V3",
            "/Power/+12V",
            "+BATT",
        ] {
            assert!(is_rail_name(rail), "{rail}");
        }
        for signal in ["VCC_EN", "D+", "-12V", "LED", "Net-(D1-A)", "V5_SENSE"] {
            assert!(!is_rail_name(signal), "{signal}");
        }
        assert!(is_ground("GND") && is_ground("/x/GND2") && is_ground("VSS"));
        assert!(!is_ground("GNDSENSE"));
    }

    #[test]
    fn resistor_values() {
        assert_eq!(ohms("330"), Some(330.0));
        assert_eq!(ohms("4k7"), Some(4700.0));
        assert_eq!(ohms("4R7"), Some(4.7));
        assert_eq!(ohms("2.2K 1%"), Some(2200.0));
        assert_eq!(ohms("100 Ohm"), Some(100.0));
        assert_eq!(ohms("1 k"), Some(1000.0));
        for bad in ["", "1m", "0603", "R", "1k5.5", "k", "DNP"] {
            assert_eq!(ohms(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_ring_of_resistors_ends() {
        let nodes = vec![
            part("R1", Kind::Resistor(None), &["A", "B"]),
            part("R2", Kind::Resistor(None), &["B", "C"]),
            part("R3", Kind::Resistor(None), &["C", "A"]),
        ];
        let supplies = BTreeMap::new();
        let graph = Graph::new(&nodes, &supplies);
        assert_eq!(graph.walk(Some("A"), true).end, End::Open);
    }

    #[test]
    fn a_long_ladder_is_not_followed_to_its_end() {
        let nodes: Vec<Node> = (0..10_000)
            .map(|i| {
                let nets = [format!("N{i}"), format!("N{}", i + 1)];
                part("R", Kind::Resistor(None), &[&nets[0], &nets[1]])
            })
            .collect();
        let supplies = BTreeMap::new();
        let graph = Graph::new(&nodes, &supplies);
        let walk = graph.walk(Some("N0"), true);
        assert_eq!(walk.end, End::Open);
        assert!(walk.through.len() <= MAX_STEPS + 1);
    }
}
