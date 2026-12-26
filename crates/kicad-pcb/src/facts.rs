//! Pin names, library names, and supply nets of a board, for [`crate::circuit_facts`].
//!
//! The published format states a pad's `(pinfunction "NAME")`, the name of its pin in the
//! schematic's symbol, and `(pintype "TYPE")`, that pin's electrical type, among them
//! `power_out` (<https://dev-docs.kicad.org/en/file-formats/sexpr-intro/>). The page does not
//! say that a name can end in an underscore and the pad's number, as in `A_2` on pad 2 of the
//! SAVITAR V2 board (`tests/open-hardware/savitar-v2`), so we take off that ending only when the
//! number is the pad's own.

use board_model::circuit::{
    CircuitFacts, PartFacts, PinFact, MAX_FACT_BYTES, MAX_FACT_PARTS, MAX_FACT_PINS,
};
use board_model::{ReadError, MAX_INPUT_BYTES};

use crate::sexpr::{parse, Node};

fn short(text: Option<&str>) -> Option<&str> {
    text.filter(|t| !t.is_empty() && t.len() <= MAX_FACT_BYTES)
}

fn reference(fp: &Node) -> Option<&str> {
    fp.children("property")
        .find(|p| p.str_at(0) == Some("Reference"))
        .and_then(|p| p.str_at(1))
        .or_else(|| {
            fp.children("fp_text")
                .find(|t| t.str_at(0) == Some("reference"))
                .and_then(|t| t.str_at(1))
        })
}

/// A pad's net name: `(net "GND")`, or `(net 3 "GND")` in older files.
fn net_name(pad: &Node) -> Option<&str> {
    let net = pad.child("net")?;
    short(net.str_at(1).or_else(|| net.str_at(0)))
}

/// Whether the file says how thick the board is: `(general (thickness ..))`, or a stack-up with a
/// dielectric that has a thickness.
fn thickness_stated(root: &Node) -> bool {
    let positive = |node: &Node| {
        node.children("thickness")
            .any(|t| t.num(0).is_some_and(|v| v > 0.0))
    };
    let stack = root.child("setup").and_then(|s| s.child("stackup"));
    root.child("general").is_some_and(positive)
        || stack.is_some_and(|s| {
            s.children("layer")
                .any(|l| l.str_at(0).is_some_and(|n| n.starts_with("dielectric")) && positive(l))
        })
}

pub(crate) fn read(bytes: &[u8]) -> Result<CircuitFacts, ReadError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| ReadError::Invalid("the file is not UTF-8 text".into()))?;
    let root = parse(text.strip_prefix('\u{feff}').unwrap_or(text)).map_err(ReadError::Invalid)?;
    let mut facts = CircuitFacts {
        thickness_stated: thickness_stated(&root),
        ..CircuitFacts::default()
    };
    let footprints = root
        .args()
        .iter()
        .filter(|n| matches!(n.head(), Some("footprint" | "module")));
    for fp in footprints.take(MAX_FACT_PARTS) {
        let mut part = PartFacts::default();
        let library = fp.str_at(0).and_then(|id| id.split_once(':')).map(|p| p.0);
        part.names.extend(short(library).map(str::to_string));
        for pad in fp.children("pad") {
            let Some(number) = short(pad.str_at(0)) else {
                continue;
            };
            let mut name =
                short(pad.child("pinfunction").and_then(|n| n.str_at(0))).unwrap_or_default();
            if let Some(stem) = name
                .strip_suffix(number)
                .and_then(|n| n.strip_suffix('_'))
                .filter(|n| !n.is_empty())
            {
                name = stem;
            }
            let kind = short(pad.child("pintype").and_then(|n| n.str_at(0))).unwrap_or_default();
            if kind == "power_out" {
                facts.supplies.extend(net_name(pad).map(str::to_string));
            }
            if (!name.is_empty() || !kind.is_empty()) && part.pins.len() < MAX_FACT_PINS {
                part.pins.insert(
                    number.to_string(),
                    PinFact {
                        name: name.to_string(),
                        kind: kind.to_string(),
                    },
                );
            }
        }
        if let Some(reference) = short(reference(fp)) {
            facts.parts.entry(reference.to_string()).or_insert(part);
        }
    }
    Ok(facts)
}
