//! Every test schematic against the netlist that KiCad 10.0.9 wrote for it: the nets with their
//! names and pins, the parts with their fields, and the sheets.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use kicad_sch::{read_path, Schematic};
use kicad_sexpr::Node;

const NAMES: [&str; 13] = [
    "bus-sheets",
    "buses",
    "label-names",
    "old-header",
    "pin-names",
    "power-symbols",
    "repeated-sheet",
    "saved-by-kicad",
    "sheets",
    "text-variables",
    "turns",
    "units",
    "wires",
];

fn folder() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/schematics")
}

fn ours(name: &str) -> Schematic {
    let path = folder().join(name).join(format!("{name}.kicad_sch"));
    read_path(&path).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn kicads(name: &str) -> Node {
    let path = folder().join(name).join(format!("{name}.net"));
    kicad_sexpr::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// The text of `(name "text")` in a node, or an empty one.
fn text(node: &Node, name: &str) -> String {
    node.child(name)
        .and_then(|n| n.str_at(0))
        .unwrap_or("")
        .to_string()
}

/// Reference, pin number, shown name, and electrical type.
type Pin = (String, String, String, String);

#[test]
fn every_schematic_is_compared() {
    let found: BTreeSet<String> = std::fs::read_dir(folder())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    let compared: BTreeSet<String> = NAMES.iter().map(|n| n.to_string()).collect();
    assert_eq!(found, compared);
}

#[test]
fn nets_equal_kicads() {
    for name in NAMES {
        let mut expected: BTreeMap<String, BTreeSet<Pin>> = BTreeMap::new();
        for net in kicads(name).child("nets").unwrap().children("net") {
            let pins = net
                .children("node")
                .map(|n| {
                    // KiCad adds this word when a no-connect mark is on the pin's net.
                    let kind = text(n, "pintype").replace("+no_connect", "");
                    (text(n, "ref"), text(n, "pin"), text(n, "pinfunction"), kind)
                })
                .collect();
            expected.insert(text(net, "name"), pins);
        }
        let mut found: BTreeMap<String, BTreeSet<Pin>> = BTreeMap::new();
        for net in ours(name).nets {
            let pins = net
                .pins
                .into_iter()
                .map(|p| {
                    // KiCad writes a pin's name with its number behind it, and none without.
                    let function = if p.name.is_empty() {
                        String::new()
                    } else {
                        format!("{}_{}", p.name, p.number)
                    };
                    (p.reference, p.number, function, p.kind)
                })
                .collect();
            assert!(
                found.insert(net.name.clone(), pins).is_none(),
                "{name}: two nets are called {}",
                net.name
            );
        }
        for (net, pins) in &expected {
            assert_eq!(found.get(net), Some(pins), "{name}: the net {net}");
        }
        for net in found.keys() {
            assert!(expected.contains_key(net), "{name}: {net} is not KiCad's");
        }
    }
}

#[derive(Debug, PartialEq)]
struct Listed {
    value: String,
    library: String,
    symbol: String,
    in_bom: bool,
    dnp: bool,
    fields: BTreeMap<String, String>,
}

#[test]
fn parts_equal_kicads() {
    for name in NAMES {
        let netlist = kicads(name);
        let expected: BTreeMap<String, Listed> = netlist
            .child("components")
            .unwrap()
            .children("comp")
            .map(|part| {
                let source = part.child("libsource").unwrap();
                let has = |flag: &str| part.children("property").any(|p| text(p, "name") == flag);
                let fields = part
                    .child("fields")
                    .unwrap()
                    .children("field")
                    .map(|f| (text(f, "name"), f.str_at(1).unwrap_or("").to_string()))
                    .collect();
                let listed = Listed {
                    value: text(part, "value"),
                    library: text(source, "lib"),
                    symbol: text(source, "part"),
                    in_bom: !has("exclude_from_bom"),
                    dnp: has("dnp"),
                    fields,
                };
                (text(part, "ref"), listed)
            })
            .collect();
        let found: BTreeMap<String, Listed> = ours(name)
            .parts
            .into_iter()
            .map(|p| {
                let listed = Listed {
                    // KiCad writes `~` for an empty value.
                    value: if p.value.is_empty() {
                        "~".into()
                    } else {
                        p.value
                    },
                    library: p.library,
                    symbol: p.symbol,
                    in_bom: p.in_bom,
                    dnp: p.dnp,
                    fields: p.fields.into_iter().map(|f| (f.name, f.value)).collect(),
                };
                (p.reference, listed)
            })
            .collect();
        for (part, listed) in &expected {
            assert_eq!(found.get(part), Some(listed), "{name}: the part {part}");
        }
        for part in found.keys() {
            assert!(expected.contains_key(part), "{name}: {part} is not KiCad's");
        }
    }
}

#[test]
fn sheets_equal_kicads() {
    for name in NAMES {
        let expected: BTreeSet<String> = kicads(name)
            .child("design")
            .unwrap()
            .children("sheet")
            .map(|s| text(s, "name"))
            .collect();
        let found: BTreeSet<String> = ours(name).sheets.into_iter().map(|s| s.name).collect();
        assert_eq!(found, expected, "{name}");
    }
}

/// The only things left out of our own schematics are the ones that are there to be left out.
#[test]
fn nothing_else_is_omitted() {
    for name in NAMES {
        let schematic = ours(name);
        let omitted: Vec<&str> = schematic
            .notes
            .iter()
            .filter(|n| n.message.contains("omitted"))
            .map(|n| n.message.as_str())
            .collect();
        match name {
            // U9 has no library symbol, and A1 and R12 are not on the board.
            "units" => {
                assert_eq!(omitted.len(), 2, "{omitted:?}");
                assert!(omitted[0].contains("(U9)"), "{omitted:?}");
                assert!(omitted[1].starts_with("2 parts"), "{omitted:?}");
            }
            // The two resistors of the sheet that is not on the board.
            "sheets" => {
                assert_eq!(omitted.len(), 1, "{omitted:?}");
                assert!(omitted[0].starts_with("2 parts"), "{omitted:?}");
            }
            _ => assert!(omitted.is_empty(), "{name}: {omitted:?}"),
        }
    }
}
