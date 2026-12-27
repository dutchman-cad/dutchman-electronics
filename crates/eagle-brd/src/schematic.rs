//! The part of an Eagle XML schematic (`.sch`) that says which pad of a part is which pin of its
//! symbol, for [`crate::schematic_facts`]. It reads no sheets and no nets: the board has the nets.
//!
//! The elements and attributes are those of our own Fusion schematics
//! (`tests/boards/fusion/f11-schematic`): under `eagle/drawing/schematic`, the libraries'
//! `symbol`s with their `pin`s, their `deviceset`s with `gate`s, `device`s, and `connect`s, and
//! the `part`s that name a library, a device set, and a device. `docs/eagle/sources.md` lists each
//! attribute we use and what f11 does not show.

use std::collections::{BTreeMap, BTreeSet};

use board_model::circuit::{CircuitFacts, PartFacts, PinFact, MAX_FACT_PARTS, MAX_FACT_PINS};
use board_model::{Note, ReadError, Severity};

use crate::facts::walk;
use crate::{invalid, library_key};

/// The most pins that all parts together take from their devices.
const MAX_PART_PINS: usize = 1_000_000;

/// A device set or device of one library.
type Key = (String, String);

#[derive(Default)]
struct Device {
    package: Option<String>,
    /// Gate, pin, and pad.
    connects: Vec<(String, String, String)>,
}

#[derive(Default)]
struct Libraries {
    /// The library and set or symbol being read.
    library: String,
    symbol: String,
    set: String,
    device: String,
    /// Each pin, by library, symbol, and name.
    pins: BTreeSet<(Key, String)>,
    /// Each gate's symbol, by library, device set, and gate.
    gates: BTreeMap<(Key, String), String>,
    devices: BTreeMap<(Key, String), Device>,
    parts: Vec<BTreeMap<String, String>>,
    /// Connections that name several pads, which we have not seen in a file of ours.
    several: usize,
}

impl Libraries {
    fn take(&mut self, path: &[String], tag: &str, a: &BTreeMap<String, String>) {
        let Some(rest) = path.strip_prefix(&[
            "eagle".to_string(),
            "drawing".to_string(),
            "schematic".to_string(),
        ]) else {
            return;
        };
        let rest: Vec<&str> = rest.iter().map(String::as_str).collect();
        let get = |k: &str| a.get(k).cloned().unwrap_or_default();
        match (rest.as_slice(), tag) {
            (["libraries"], "library") => self.library = library_key(a, "name", "urn"),
            (["libraries", "library", "symbols"], "symbol") => self.symbol = get("name"),
            (["libraries", "library", "symbols", "symbol"], "pin") => {
                let symbol = (self.library.clone(), self.symbol.clone());
                self.pins.insert((symbol, get("name")));
            }
            (["libraries", "library", "devicesets"], "deviceset") => self.set = get("name"),
            (["libraries", "library", "devicesets", "deviceset", "gates"], "gate") => {
                let set = (self.library.clone(), self.set.clone());
                self.gates.insert((set, get("name")), get("symbol"));
            }
            (["libraries", "library", "devicesets", "deviceset", "devices"], "device") => {
                self.device = get("name");
                let set = (self.library.clone(), self.set.clone());
                let device = self.devices.entry((set, self.device.clone())).or_default();
                device.package = a.get("package").cloned();
            }
            (
                ["libraries", "library", "devicesets", "deviceset", "devices", "device", "connects"],
                "connect",
            ) => {
                let set = (self.library.clone(), self.set.clone());
                let pad = get("pad");
                if pad.contains(char::is_whitespace) {
                    self.several = self.several.saturating_add(1);
                } else if let Some(device) = self.devices.get_mut(&(set, self.device.clone())) {
                    if device.connects.len() < MAX_FACT_PINS {
                        device.connects.push((get("gate"), get("pin"), pad));
                    }
                }
            }
            (["parts"], "part") if self.parts.len() < MAX_FACT_PARTS => {
                self.parts.push(a.clone());
            }
            _ => {}
        }
    }

    fn facts(self) -> Result<CircuitFacts, ReadError> {
        let mut facts = CircuitFacts::default();
        let mut left = MAX_PART_PINS;
        for a in &self.parts {
            let get = |k: &str| a.get(k).cloned().unwrap_or_default();
            let library = library_key(a, "library", "library_urn");
            let set = (library, get("deviceset"));
            let device = self.devices.get(&(set.clone(), get("device")));
            let mut part = PartFacts {
                names: vec![get("library"), get("deviceset"), get("device")],
                value: a.get("value").cloned(),
                package: device.and_then(|d| d.package.clone()),
                ..PartFacts::default()
            };
            part.names.retain(|n| !n.is_empty());
            for (gate, pin, pad) in device.map(|d| d.connects.as_slice()).unwrap_or_default() {
                left = left
                    .checked_sub(1)
                    .ok_or_else(|| invalid("too many pins of all parts"))?;
                let Some(symbol) = self.gates.get(&(set.clone(), gate.clone())) else {
                    continue;
                };
                let key = (set.0.clone(), symbol.clone());
                if !self.pins.contains(&(key, pin.clone())) {
                    continue;
                }
                part.symbols.insert(symbol.clone());
                part.pins.insert(
                    pad.clone(),
                    PinFact {
                        name: pin.clone(),
                        kind: String::new(),
                    },
                );
            }
            facts.parts.entry(get("name")).or_insert(part);
        }
        if self.several > 0 {
            facts.notes.push(Note {
                severity: Severity::Dropped,
                message: format!(
                    "{} connections of a schematic pin to several pads omitted",
                    self.several
                ),
            });
        }
        Ok(facts)
    }
}

pub(crate) fn read(bytes: &[u8]) -> Result<CircuitFacts, ReadError> {
    let mut libraries = Libraries::default();
    let mut schematic = false;
    walk(bytes, &mut |path, tag, a| {
        schematic |= tag == "schematic" && path == ["eagle", "drawing"];
        libraries.take(path, tag, a);
    })?;
    if !schematic {
        return Err(invalid("not an Eagle XML schematic"));
    }
    libraries.facts()
}
