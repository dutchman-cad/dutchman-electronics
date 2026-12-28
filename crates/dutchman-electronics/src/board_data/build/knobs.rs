//! What a person can turn, slide, or hear on a board, and what a relay switches: encoders,
//! switches other than push buttons, relays, and buzzers. docs/board-data.md has the rules.

mod names;
pub(super) mod pads;
mod roles;
mod turns;

use std::collections::{BTreeMap, BTreeSet};

use board_model::circuit::MAX_FACT_BYTES;
use board_model::{Placement, Side};
use serde_json::{json, Map, Value};

use super::{formats, nodes, supplies, Facts, Notes, Request, Source};
use crate::board_data::nets::{combine, Graph, Lighting};
use crate::board_data::{model::number, Knobs, LitWhen};
use names::{describe, Description, Family, SWITCH_KIND};
use pads::Pads;
use roles::{both, contacts, Role, Roles};
use turns::Turns;

/// The most parts that the four lists hold together.
const MAX_KNOBS: usize = 10_000;

/// Whether one of the lists takes the part, so that it is no button, jumper, or test point.
pub(super) fn takes(request: &Request<'_>, part: &Placement, facts: &Facts, shared: bool) -> bool {
    listed(request, part, facts, shared).is_some()
}

/// What the lists take the part as. Of a format in which we only look for switches, a part that
/// the file itself calls one, and nothing else.
fn listed(
    request: &Request<'_>,
    part: &Placement,
    facts: &Facts,
    shared: bool,
) -> Option<Description> {
    let all = formats::is_first(request.format);
    let names = describe(part, facts, shared).filter(|_| all || part.source_kind == SWITCH_KIND);
    names.filter(|d| all || d.family.known().is_some_and(|f| f.0 == Family::Switch))
}

/// A part of the lists.
struct Part<'a> {
    index: usize,
    placed: &'a Placement,
    names: Description,
    family: Family,
    from: Source,
    /// Other parts have this reference too, so no pad is told to be this part's.
    shared: bool,
}

/// An answer with the file that proves it.
type Proven<T> = Option<(T, Source)>;

fn source(from: Option<Source>) -> Value {
    json!(from.map(Source::name))
}

/// The value of an answer, or `unknown`.
fn or_unknown(answer: Option<Value>) -> Value {
    answer.unwrap_or(json!("unknown"))
}

fn from<T>(answer: &Proven<T>) -> Value {
    source(answer.as_ref().map(|a| a.1))
}

/// One entry under work: its fields and the source of each.
pub(super) struct Entry {
    fields: Map<String, Value>,
    from: Map<String, Value>,
}

impl Entry {
    pub(super) fn add(&mut self, name: &str, value: Value, from: Value) {
        self.fields.insert(name.into(), value);
        self.from.insert(name.into(), from);
    }

    pub(super) fn finish(mut self) -> Value {
        self.fields.insert("from".into(), Value::Object(self.from));
        Value::Object(self.fields)
    }
}

pub(super) fn entry(
    request: &Request<'_>,
    placed: &Placement,
    from: Source,
    body: Option<String>,
    pads: &Pads<'_>,
    notes: &mut Notes,
) -> Entry {
    let board = request.board;
    let z = match placed.side {
        Side::Top => board.stack.as_ref().map(|s| s.body_top).or(board.thickness),
        Side::Bottom => Some(0.0),
    };
    let at = pads.center().zip(z).map(|(p, z)| [p.x, p.y, z].map(number));
    if at.is_none() {
        notes.add("the control's center is unknown", &placed.designator);
    }
    let pins: Vec<Value> = pads
        .pins
        .iter()
        .map(|(pin, pad)| json!({"pin": pin, "net": pad.net}))
        .collect();
    let layout = |known: bool| source(known.then_some(Source::Layout));
    let mut out = Entry {
        fields: Map::new(),
        from: Map::new(),
    };
    out.fields.insert("ref".into(), json!(placed.designator));
    out.fields.insert("body".into(), json!(body));
    let side = match placed.side {
        Side::Top => "top",
        Side::Bottom => "bottom",
    };
    out.fields.insert("side".into(), json!(side));
    out.fields
        .insert("rotation_deg".into(), number(placed.rotation_deg));
    out.from.insert("part".into(), source(Some(from)));
    out.add("at", json!(at), layout(at.is_some()));
    let known = !pins.is_empty();
    out.add("pins", json!(pins), layout(known));
    out
}

/// The net of the pads with one role, when they are all on it.
fn role_net<'a>(role: Role, pads: &Pads<'a>, roles: &Roles<'a>) -> Proven<&'a str> {
    let mut found: Proven<&str> = None;
    for (pad, source) in roles.all(role) {
        let net = pads.pins.get(pad)?.net?;
        if found.is_some_and(|f| f.0 != net) {
            return None;
        }
        found = Some((net, found.map_or(source, |f| both(f.1, source))));
    }
    found
}

fn encoder(
    out: &mut Entry,
    part: &Part<'_>,
    pads: &Pads<'_>,
    roles: &Roles<'_>,
    facts: &Facts,
    notes: &mut Notes,
) {
    let reference = part.placed.designator.as_str();
    let ends = [Role::A, Role::B, Role::Common(None)];
    let [a, b, common] = ends.map(|role| role_net(role, pads, roles));
    if [&a, &b, &common].iter().any(|n| n.is_none()) {
        notes.add(
            "the net of its A, its B, or its common pin is unknown",
            reference,
        );
    }
    let nets_from = [a, b, common]
        .into_iter()
        .flatten()
        .map(|n| n.1)
        .reduce(both);
    let net = |n: Proven<&str>| n.map(|n| n.0.to_string());
    out.add(
        "nets",
        json!({"a": net(a), "b": net(b), "common": net(common)}),
        source(nets_from),
    );

    let pressed = match (roles.only(Role::Button(1)), roles.only(Role::Button(2))) {
        (Some((one, x)), Some((two, y))) => Some((json!([one, two]), both(x, y))),
        _ => {
            // No button: every pad is an end of the encoder or a tab, and no name says switch.
            let only_turns = !part.names.button
                && !pads.incomplete
                && ends.iter().all(|role| roles.all(*role).next().is_some())
                && pads.pins.keys().all(|pad| {
                    roles
                        .get(pad)
                        .is_some_and(|(role, _)| ends.contains(&role) || role == Role::Tab)
                });
            let from = roles.iter().map(|(_, _, source)| source).reduce(both);
            from.filter(|_| only_turns).map(|s| (Value::Null, s))
        }
    };
    if pressed.is_none() {
        notes.add("which pins its push button closes is unknown", reference);
    }
    out.add(
        "switch",
        or_unknown(pressed.as_ref().map(|a| json!(a.0))),
        from(&pressed),
    );

    let turns = Turns::read(part.placed, facts, part.shared);
    if turns.detents.conflict || turns.pulses.conflict {
        notes.add(
            "its texts give different numbers of detents or pulses",
            reference,
        );
    }
    for (name, count) in [
        ("detents_per_turn", turns.detents.known()),
        ("pulses_per_turn", turns.pulses.known()),
    ] {
        out.add(name, json!(count.map(|c| c.0)), from(&count));
    }
}

/// The pairs of pads joined in each position.
type Positions<'a> = Vec<Vec<[&'a str; 2]>>;

/// How many switches move by themselves, and what each position joins.
fn positions<'a>(
    names: &Description,
    pads: &Pads<'a>,
    roles: &Roles<'a>,
) -> Proven<(usize, Positions<'a>)> {
    if pads.incomplete || roles.conflict || names.center_off || names.kind.conflict {
        return None;
    }
    let tab = |pad: &str| roles.get(pad).is_some_and(|(role, _)| role == Role::Tab);
    let single = names.single.known();
    let named = roles.iter().any(|(_, role, _)| role != Role::Tab);
    if names.kind.known().is_some_and(|k| k.0 == "dip") {
        // A way with a middle contact or two poles does not join the pads that face each other.
        if named || names.single.conflict || single.is_some_and(|s| !s.0) {
            return None;
        }
        let ways = pads.ways(&|pad| !tab(pad))?;
        let positions: Positions<'_> = ways.iter().map(|pair| vec![*pair]).collect();
        return Some(((ways.len(), positions), Source::Layout));
    }
    if !named {
        // One pole and one throw on two pads: open, or joined.
        let mut contacts = pads.pins.keys().filter(|pad| !tab(pad));
        let (Some(a), Some(b), None) = (contacts.next(), contacts.next(), contacts.next()) else {
            return None;
        };
        let (_, source) = single.filter(|s| s.0)?;
        return Some(((1, vec![vec![], vec![[a, b]]]), source));
    }
    let (poles, from, missing) = contacts(roles);
    if missing || pads.pins.keys().any(|pad| roles.get(pad).is_none()) {
        return None;
    }
    let mut closed = Vec::new();
    let mut open = Vec::new();
    for pole in &poles {
        let common = pole.common?;
        closed.extend(pole.closed.map(|pad| [common, pad]));
        open.extend(pole.open.map(|pad| [common, pad]));
    }
    // Poles that differ do not say which of them move together.
    let alike = |pairs: usize| pairs == 0 || pairs == poles.len();
    let positions = vec![closed, open];
    positions
        .iter()
        .all(|pairs| alike(pairs.len()))
        .then_some(())?;
    Some(((1, positions), from?))
}

fn switch(out: &mut Entry, part: &Part<'_>, pads: &Pads<'_>, roles: &Roles<'_>, notes: &mut Notes) {
    let reference = part.placed.designator.as_str();
    let kind = part.names.kind.known();
    if part.names.kind.conflict {
        notes.add("its names give different kinds of switch", reference);
    } else if kind.is_none() {
        notes.add("its names give no kind of switch", reference);
    }
    let found = positions(&part.names, pads, roles);
    if found.is_none() {
        notes.add("which pins the switch joins is unknown", reference);
    }
    let positions = found.as_ref().map(|((_, p), s)| (p, *s));
    out.add(
        "kind",
        or_unknown(kind.as_ref().map(|a| json!(a.0))),
        from(&kind),
    );
    out.add(
        "ways",
        json!(found.as_ref().map(|((ways, _), _)| ways)),
        from(&positions),
    );
    out.add(
        "positions",
        or_unknown(positions.as_ref().map(|a| json!(a.0))),
        from(&positions),
    );
}

/// The two ends of the one coil, the first or positive end first.
fn coil<'a>(roles: &Roles<'a>) -> Proven<[&'a str; 2]> {
    let mut ends: Vec<_> = roles
        .iter()
        .filter_map(|(pad, role, source)| match role {
            Role::Coil(end) => Some((end, pad, source)),
            _ => None,
        })
        .collect();
    ends.sort_by_key(|(end, pad, _)| (*end, *pad));
    match ends.as_slice() {
        [(Some(x), a, s), (Some(y), b, t)] if matches!((x, y), (0, 0) | (1, 2)) => {
            Some(([*a, *b], both(*s, *t)))
        }
        _ => None,
    }
}

fn relay(out: &mut Entry, part: &Part<'_>, roles: &Roles<'_>, notes: &mut Notes) {
    let reference = part.placed.designator.as_str();
    let coil = coil(roles);
    if coil.is_none() {
        notes.add("which pins are the relay's coil is unknown", reference);
    }
    out.add(
        "coil",
        or_unknown(coil.as_ref().map(|a| json!(a.0))),
        from(&coil),
    );
    let (poles, contacts_from, missing) = contacts(roles);
    if missing || poles.is_empty() {
        notes.add("some or all of the relay's contacts are unknown", reference);
    }
    let poles: Vec<Value> = poles
        .iter()
        .map(|p| json!({"common": p.common, "open": p.open, "closed": p.closed}))
        .collect();
    out.add("contacts", json!(poles), source(contacts_from));
}

/// The plus and the minus pad. On a part with two pads, one named end proves the other.
fn ends<'a>(pads: &Pads<'a>, roles: &Roles<'a>) -> [Proven<&'a str>; 2] {
    let mut plus = roles.only(Role::Plus);
    let mut minus = roles.only(Role::Minus);
    let named = [Role::Plus, Role::Minus].map(|role| roles.all(role).count());
    if pads.pins.len() == 2 && !pads.incomplete {
        let other = |known: &str| pads.pins.keys().copied().find(|pad| *pad != known);
        match (plus, minus) {
            (Some((pad, source)), None) if named == [1, 0] => {
                minus = other(pad).map(|pad| (pad, source));
            }
            (None, Some((pad, source))) if named == [0, 1] => {
                plus = other(pad).map(|pad| (pad, source));
            }
            _ => {}
        }
    }
    [plus, minus]
}

/// What puts power across the part. Without named ends we try a part with two pads both ways
/// round: current flows from a supply to ground, so at most one of them gives an answer.
pub(super) fn power(
    pads: &Pads<'_>,
    [plus, minus]: [Proven<&str>; 2],
    conflict: bool,
    graph: &Graph<'_>,
) -> (Lighting, Option<Source>) {
    let net = |pad: &str| pads.pins.get(pad).and_then(|p| p.net);
    let mut tries = Vec::new();
    let mut named_by = Source::Layout;
    if let (Some((plus, s)), Some((minus, t))) = (plus, minus) {
        tries.extend(net(plus).zip(net(minus)));
        named_by = both(s, t);
    } else if !conflict && !pads.incomplete && plus.is_none() && minus.is_none() {
        let mut both_pads = pads.pins.values().map(|p| p.net);
        if let (Some(Some(a)), Some(Some(b)), None) =
            (both_pads.next(), both_pads.next(), both_pads.next())
        {
            tries.extend([(a, b), (b, a)]);
        }
    }
    let mut found = tries
        .into_iter()
        .filter(|(plus, minus)| plus != minus)
        .map(|(plus, minus)| {
            let beside = graph.beside(plus, minus);
            combine(
                &graph.walk_past(Some(plus), true, &beside),
                &graph.walk_past(Some(minus), false, &beside),
            )
        })
        .filter(|l| l.lit_when != LitWhen::Unknown);
    match (found.next(), found.next()) {
        (Some(one), None) => {
            let from = if one.schematic {
                Source::Schematic
            } else {
                named_by
            };
            (one, Some(from))
        }
        _ => (Lighting::default(), None),
    }
}

fn buzzer(
    out: &mut Entry,
    part: &Part<'_>,
    pads: &Pads<'_>,
    roles: &Roles<'_>,
    graph: &Graph<'_>,
    notes: &mut Notes,
) {
    let reference = part.placed.designator.as_str();
    let kind = part.names.sound.known();
    if kind.is_none() {
        let why = if part.names.sound.conflict {
            "its names give different kinds of buzzer"
        } else {
            "whether the buzzer is active or passive is not stated"
        };
        notes.add(why, reference);
    }
    out.add(
        "kind",
        or_unknown(kind.as_ref().map(|a| json!(a.0))),
        from(&kind),
    );
    let ends = ends(pads, roles);
    if ends.iter().any(Option::is_none) {
        notes.add("the buzzer's plus or minus pin is unknown", reference);
    }
    for (name, end) in ["plus", "minus"].into_iter().zip(&ends) {
        out.add(name, json!(end.map(|e| e.0)), from(end));
    }
    let (power, from) = power(pads, ends, roles.conflict, graph);
    if from.is_none() {
        notes.add("what switches the buzzer on is unknown", reference);
    }
    out.add("on_when", json!(power.lit_when.name()), source(from));
    let driven = power.net.filter(|n| n.len() <= MAX_FACT_BYTES);
    out.fields.insert("net".into(), json!(driven));
}

/// The parts to list, in the board's order. We set `seen` for a part that we leave out too.
fn parts<'a>(
    request: &Request<'a>,
    facts: &Facts,
    shared: &BTreeSet<&str>,
    seen: &mut bool,
    notes: &mut Notes,
) -> Vec<Part<'a>> {
    let mut out = Vec::new();
    for (index, placed) in request.board.components.iter().enumerate() {
        let reference = placed.designator.as_str();
        let shared = shared.contains(reference);
        let Some(names) = listed(request, placed, facts, shared) else {
            continue;
        };
        *seen = true;
        if out.len() >= MAX_KNOBS {
            notes.add(
                "encoders, switches, relays, and buzzers after the first 10000 are left out",
                reference,
            );
            break;
        }
        let Some((family, from)) = names.family.known() else {
            notes.add(
                "its names give different kinds of control, so it is left out",
                reference,
            );
            continue;
        };
        if reference.trim().is_empty() || reference.len() > MAX_FACT_BYTES {
            notes.add(
                "a control without a reference, or with a very long one, is left out",
                reference.get(..MAX_FACT_BYTES).unwrap_or(reference),
            );
            continue;
        }
        out.push(Part {
            index,
            placed,
            names,
            family,
            from,
            shared,
        });
    }
    out
}

/// The four lists. `leds` are the parts that we list as LEDs.
pub(super) fn read(
    request: &Request<'_>,
    body: &dyn Fn(usize) -> Option<String>,
    facts: &Facts,
    pads_by_part: &BTreeMap<&str, super::Pads>,
    shared: &BTreeSet<&str>,
    leds: &[usize],
    notes: &mut Notes,
) -> Knobs {
    let mut out = Knobs {
        only_switches: !formats::is_first(request.format),
        ..Knobs::default()
    };
    let parts = parts(request, facts, shared, &mut out.seen, notes);
    if parts.is_empty() {
        return out;
    }
    let mut pads: BTreeMap<&str, Pads<'_>> = parts
        .iter()
        .filter(|p| !p.shared)
        .map(|p| (p.placed.designator.as_str(), Pads::default()))
        .collect();
    pads::collect(request.board, &mut pads, notes);

    // A buzzer drives nothing and stands in no way, like an LED.
    let buzzers: BTreeSet<usize> = parts
        .iter()
        .filter(|p| p.family == Family::Buzzer)
        .map(|p| p.index)
        .collect();
    let nodes = if !buzzers.is_empty() {
        let passed = leds.iter().copied().chain(buzzers).collect();
        nodes(request.board, pads_by_part, shared, facts, &passed)
    } else {
        Vec::new()
    };
    let supplies = supplies(facts);
    let graph = Graph::new(&nodes, &supplies);

    for part in &parts {
        let reference = part.placed.designator.as_str();
        if part.shared {
            notes.add(
                "several parts have this reference, so its pads are not told apart",
                reference,
            );
        }
        let none = Pads::default();
        let pads = pads.get(reference).unwrap_or(&none);
        let roles = Roles::read(part.family, reference, pads, facts);
        if roles.conflict {
            notes.add("its pin names contradict each other", reference);
        }
        let mut entry = entry(
            request,
            part.placed,
            part.from,
            body(part.index),
            pads,
            notes,
        );
        match part.family {
            Family::Encoder => {
                encoder(&mut entry, part, pads, &roles, facts, notes);
                out.encoders.push(entry.finish());
            }
            Family::Switch => {
                switch(&mut entry, part, pads, &roles, notes);
                out.switches.push(entry.finish());
            }
            Family::Relay => {
                relay(&mut entry, part, &roles, notes);
                out.relays.push(entry.finish());
            }
            Family::Buzzer => {
                buzzer(&mut entry, part, pads, &roles, &graph, notes);
                out.buzzers.push(entry.finish());
            }
        }
    }
    out
}
