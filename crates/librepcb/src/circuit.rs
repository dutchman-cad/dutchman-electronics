//! The nets, net classes, and components of `circuit/circuit.lp`.

use crate::{
    bad,
    notes::Tally,
    sexpr::{number, parse, Node},
};
use board_model::{NetClass, PartFields, ReadError};
use std::collections::{BTreeMap, BTreeSet};

/// The class that every project starts with. It is not the designer's.
const DEFAULT_CLASS: &str = "default";
/// The longest name or value of a part or a net, in bytes: each is copied to everything it is on.
const MAX_NAME: usize = 64 * 1024;

/// A name or value that is not too long to be copied.
pub fn short(text: &str) -> Result<String, ReadError> {
    if text.len() > MAX_NAME {
        return Err(bad("the project has a name or value that is too long"));
    }
    Ok(text.to_string())
}

#[derive(Clone, Debug, Default)]
pub struct Net {
    pub name: String,
    pub class: String,
}

#[derive(Clone, Debug, Default)]
pub struct Class {
    pub name: String,
    /// The drill of a via with `drill auto`; `None` for the board's own.
    pub via_drill: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct Component {
    pub name: String,
    pub value: String,
    pub fields: BTreeMap<String, String>,
    /// The net of each signal; signals on none are not in it.
    pub nets: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Default)]
pub struct Circuit {
    pub nets: BTreeMap<String, Net>,
    pub classes: BTreeMap<String, Class>,
    pub components: BTreeMap<String, Component>,
}

impl Circuit {
    /// The name of a net given by its identifier.
    pub fn net_name(&self, id: &str) -> Option<&str> {
        self.nets.get(id).map(|n| n.name.as_str())
    }

    /// The designer's classes with their nets.
    pub fn net_classes(&self) -> Vec<NetClass> {
        self.classes
            .iter()
            .filter(|(_, class)| class.name != DEFAULT_CLASS)
            .map(|(id, class)| NetClass {
                name: class.name.clone(),
                nets: self
                    .nets
                    .values()
                    .filter(|n| n.class == *id)
                    .map(|n| n.name.clone())
                    .collect::<BTreeSet<_>>(),
            })
            .collect()
    }
}

pub fn read(
    bytes: &[u8],
    tally: &mut Tally,
    fields: &mut PartFields,
) -> Result<Circuit, ReadError> {
    let root = parse(bytes, "librepcb_circuit", "circuit.lp")?;
    tally.others(&root, &["variant", "netclass", "net", "bus", "component"]);
    tally.dropped(
        root.all("bus").count(),
        "bus(es): omitted; their nets are kept",
    );
    // Every project has one variant, which is the board as it is.
    tally.dropped(
        root.all("variant").count().saturating_sub(1),
        "more assembly variant(s): omitted; every part is kept",
    );
    let mut out = Circuit::default();
    for c in root.all("netclass") {
        class(c, tally, &mut out)?;
    }
    for n in root.all("net") {
        tally.others(n, &["auto", "name", "netclass"]);
        out.nets.insert(
            n.id()?.to_string(),
            Net {
                name: short(n.need("name")?)?,
                class: n.get("netclass").unwrap_or_default().to_string(),
            },
        );
    }
    for c in root.all("component") {
        let component = component(c, tally, fields)?;
        out.components.insert(c.id()?.to_string(), component);
    }
    Ok(out)
}

fn class(node: &Node, tally: &mut Tally, out: &mut Circuit) -> Result<(), ReadError> {
    const RULES: [&str; 3] = [
        "min_copper_copper_clearance",
        "min_copper_width",
        "min_via_drill_diameter",
    ];
    tally.others(
        node,
        &[
            "name",
            "default_trace_width",
            "default_via_drill_diameter",
            "min_copper_copper_clearance",
            "min_copper_width",
            "min_via_drill_diameter",
        ],
    );
    let mut rules = 0_usize;
    for rule in RULES {
        if node.child(rule).is_some() && node.number(rule)? != 0.0 {
            rules = rules.saturating_add(1);
        }
    }
    if !matches!(node.get("default_trace_width"), None | Some("inherit")) {
        rules = rules.saturating_add(1);
    }
    tally.dropped(rules, "rule(s) of a net class: omitted");
    let via_drill = match node.get("default_via_drill_diameter") {
        None | Some("inherit") => None,
        Some(n) => Some(number(n, "via drill")?),
    };
    if via_drill.is_some_and(|d| d <= 0.0) {
        return Err(bad("a net class has a via drill of zero or less"));
    }
    out.classes.insert(
        node.id()?.to_string(),
        Class {
            name: short(node.get("name").unwrap_or_default())?,
            via_drill,
        },
    );
    Ok(())
}

fn component(
    node: &Node,
    tally: &mut Tally,
    counted: &mut PartFields,
) -> Result<Component, ReadError> {
    // `lib_component` and `lib_variant` name the schematic's symbols; `device` lists the parts to
    // buy.
    tally.others(
        node,
        &[
            "lib_component",
            "lib_variant",
            "lib_device",
            "name",
            "value",
            "lock_assembly",
            "attribute",
            "device",
            "signal",
        ],
    );
    tally.dropped(
        node.all("device")
            .map(|d| d.all("part").count())
            .fold(0, usize::saturating_add),
        "order part(s) of a component (part number and manufacturer): omitted",
    );
    let mut out = Component {
        name: short(node.need("name")?)?,
        value: short(node.get("value").unwrap_or_default())?,
        ..Component::default()
    };
    for a in node.all("attribute") {
        let value = a.get("value").unwrap_or_default();
        let value = match a.get("unit") {
            None | Some("none") => value.to_string(),
            Some(unit) => format!("{value} {unit}"),
        };
        counted.add(&mut out.fields, a.word(0).unwrap_or_default(), &value);
    }
    for s in node.all("signal") {
        if let Some(net) = s.get("net").filter(|n| *n != "none") {
            out.nets.insert(s.id()?.to_string(), net.to_string());
        }
    }
    Ok(out)
}
