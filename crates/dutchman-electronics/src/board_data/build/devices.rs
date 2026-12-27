//! Screens and parts that turn or shake. Only KiCad and Eagle/Fusion supply these facts.
mod names;
mod roles;

use super::knobs::pads::{self, Pads};
use super::{knobs, nodes, supplies, Facts, Notes, Request, Source};
use crate::board_data::{detect::Words, model, nets::Graph, pins, Devices};
use board_model::circuit::MAX_FACT_BYTES;
use names::{Description, Family};
use roles::Roles;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

const MAX_DEVICES: usize = 10_000;
const BUS_ROLES: [&str; 5] = ["clock", "data", "select", "reset", "dc"];
const MOTOR_ROLES: [&str; 9] = [
    "plus", "minus", "a_plus", "a_minus", "b_plus", "b_minus", "signal", "power", "ground",
];

fn unknown(value: Value) -> Value {
    if value.is_null() {
        json!("unknown")
    } else {
        value
    }
}

fn display(
    out: &mut knobs::Entry,
    d: &Description,
    pads: &Pads<'_>,
    roles: &Roles<'_>,
    context: (&str, &Graph<'_>),
    notes: &mut Notes,
) {
    let (reference, graph) = context;
    out.add("tech", unknown(d.tech.value()), d.tech.source());
    out.add("pixels", d.pixels.value(), d.pixels.source());
    let chars = d
        .character
        .known()
        .map(|([cols, rows], _)| json!({"cols":cols,"rows":rows}));
    out.add("character", json!(chars), d.character.source());
    out.add("digits", d.digits.value(), d.digits.source());
    out.add("controller", d.controller.value(), d.controller.source());
    let mut bus = names::Claim::default();
    for claim in [&d.bus, &roles.bus] {
        if let Some((v, s)) = claim.known() {
            bus.add(*v, s);
        }
        bus.conflict |= claim.conflict;
    }
    if bus.conflict {
        notes.add("display bus claims contradict each other", reference);
    }
    let (nets, from) = roles.nets(&BUS_ROLES, pads, reference, notes);
    if nets
        .as_object()
        .is_some_and(|m| m.values().any(Value::is_null))
    {
        notes.add(
            "some display or actuator net roles are not proven",
            reference,
        );
    }
    out.add(
        "bus",
        json!({"type":unknown(bus.value()),"nets":nets}),
        json!({"type":bus.source(),"nets":from}),
    );
    let light_names: Vec<_> = roles
        .pads
        .iter()
        .filter_map(|(n, (role, s))| {
            let name = match *role {
                "backlight_plus" => "A",
                "backlight_minus" => "K",
                "backlight_red" => "RA",
                "backlight_green" => "GA",
                "backlight_blue" => "BA",
                _ => return None,
            };
            Some(pins::PadNames {
                number: (*n).into(),
                names: vec![(name.into(), *s)],
            })
        })
        .collect();
    let backlight = pins::read(&light_names)
        .filter(|p| !p.is_empty())
        .map(|pins| {
            let own = pads
                .pins
                .iter()
                .filter(|(n, _)| light_names.iter().any(|l| l.number == **n))
                .map(|(n, p)| ((*n).to_string(), p.net.map(str::to_string)))
                .collect();
            super::lights(
                &pins,
                &Words::default(),
                Source::Layout,
                reference,
                notes,
                false,
            )
            .iter()
            .map(|l| model::channel(&super::channel(l, &own, graph)))
            .collect::<Vec<_>>()
        });
    if backlight.as_ref().is_some_and(|channels| {
        channels
            .iter()
            .any(|c| c.get("lit_when").is_some_and(|v| v == "unknown"))
    }) {
        notes.add("what lights the display backlight is not proven", reference);
    }
    let light_from = light_names
        .iter()
        .flat_map(|p| &p.names)
        .map(|(_, s)| *s)
        .reduce(|a, b| if b == Source::Schematic { b } else { a })
        .map(Source::name);
    out.add("backlight", json!(backlight), json!(light_from));
    let (nets, from) = roles.nets(
        &[
            "touch_clock",
            "touch_data",
            "touch_select",
            "touch_reset",
            "touch_interrupt",
        ],
        pads,
        reference,
        notes,
    );
    let touch = d.touched || d.touch.first.is_some() || d.touch_controller.first.is_some();
    out.add("touch", if touch { json!({"kind":unknown(d.touch.value()),"controller":d.touch_controller.value(),"nets":nets}) } else { Value::Null }, if touch { json!({"kind":d.touch.source(),"controller":d.touch_controller.source(),"nets":from}) } else { Value::Null });
    out.add("window", Value::Null, Value::Null);
    out.add("active", Value::Null, Value::Null);
    notes.add(
        "display window and active area are not stated by the board file",
        reference,
    );
}

pub(super) fn read(
    request: &Request<'_>,
    body: &dyn Fn(usize) -> Option<String>,
    facts: &Facts,
    pads_by_part: &BTreeMap<&str, super::Pads>,
    shared: &BTreeSet<&str>,
    leds: &[usize],
    notes: &mut Notes,
) -> Devices {
    let mut out = Devices::default();
    let mut parts = Vec::new();
    for (index, part) in request.board.components.iter().enumerate() {
        let duplicate = shared.contains(part.designator.as_str());
        let Some(d) = Description::read(part, facts, duplicate) else {
            continue;
        };
        out.seen = true;
        if parts.len() >= MAX_DEVICES {
            notes.add(
                "displays, motors, and haptics after the first 10000 are left out",
                &part.designator,
            );
            break;
        }
        if part.designator.trim().is_empty() || part.designator.len() > MAX_FACT_BYTES {
            notes.add(
                "a display or actuator without a bounded reference is left out",
                part.designator.get(..MAX_FACT_BYTES).unwrap_or(""),
            );
            continue;
        }
        parts.push((index, part, d, duplicate));
    }
    if parts.is_empty() {
        return out;
    }
    let mut pads: BTreeMap<_, _> = parts
        .iter()
        .filter(|(_, _, _, shared)| !shared)
        .map(|(_, p, _, _)| (p.designator.as_str(), Pads::default()))
        .collect();
    pads::collect(request.board, &mut pads, notes);
    let passed = leds
        .iter()
        .copied()
        .chain(parts.iter().map(|(i, _, _, _)| *i))
        .collect();
    let nodes = nodes(request.board, pads_by_part, shared, facts, &passed);
    let supplies = supplies(facts);
    let graph = Graph::new(&nodes, &supplies);
    for (index, part, d, duplicate) in parts {
        let reference = part.designator.as_str();
        d.note(reference, notes);
        if duplicate {
            notes.add(
                "several parts have this reference, so its pads are not told apart",
                reference,
            );
        }
        let empty = Pads::default();
        let own = pads.get(reference).unwrap_or(&empty);
        let Some((family, source)) = d.family.first else {
            continue;
        };
        let mut out_part = knobs::entry(request, part, source, body(index), own, notes);
        let kind = if d.family.conflict {
            Value::Null
        } else {
            d.kind.value()
        };
        if kind.is_null() {
            notes.add("display or actuator kind is not proven", reference);
        }
        out_part.add(
            "kind",
            unknown(kind),
            if d.family.conflict {
                Value::Null
            } else {
                d.kind.source()
            },
        );
        // Duplicate references do not have pin facts that can be assigned to either part.
        let empty_facts = Facts::default();
        let roles = Roles::read(
            family,
            reference,
            own,
            if duplicate { &empty_facts } else { facts },
            notes,
        );
        match family {
            Family::Display => {
                display(&mut out_part, &d, own, &roles, (reference, &graph), notes);
                out.displays.push(out_part.finish());
            }
            Family::Motor | Family::Haptic => {
                let wanted: &[&str] = if family == Family::Motor {
                    &MOTOR_ROLES
                } else {
                    &["plus", "minus"]
                };
                let (nets, from) = roles.nets(wanted, own, reference, notes);
                if nets
                    .as_object()
                    .is_some_and(|m| m.values().any(Value::is_null))
                {
                    notes.add(
                        "some display or actuator net roles are not proven",
                        reference,
                    );
                }
                out_part.add("nets", nets, from);
                if family == Family::Haptic {
                    let ends = [roles.only("plus"), roles.only("minus")];
                    let (power, from) = knobs::power(own, ends, roles.conflict, &graph);
                    if from.is_none() {
                        notes.add("what switches the haptic on is unknown", reference);
                    }
                    out_part.add(
                        "on_when",
                        json!(power.lit_when.name()),
                        json!(from.map(Source::name)),
                    );
                    out_part.add(
                        "net",
                        json!(power.net.filter(|n| n.len() <= MAX_FACT_BYTES)),
                        json!(from.map(Source::name)),
                    );
                    out.haptics.push(out_part.finish());
                } else {
                    out.motors.push(out_part.finish());
                }
            }
        }
    }
    out
}
