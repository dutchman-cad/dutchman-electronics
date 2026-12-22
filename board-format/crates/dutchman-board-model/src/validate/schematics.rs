//! Validation of schematics: unique IDs, references, pin membership, and agreement with the
//! linked board. A missing link is unknown and gives no finding; a contradiction does.

use std::collections::{BTreeMap, BTreeSet};

use super::{j, ji, V};
use crate::common::NetRef;
use crate::document::{Board, Document};
use crate::geometry::Point;
use crate::schematic::{Schematic, Symbol, SymbolOccurrence, SymbolPinRef};

/// A pair of IDs: a component and its pad, or an occurrence and its pin.
type Pair<'a> = (&'a str, &'a str);

/// An occurrence with the sheet it is on and its JSON pointer.
struct Placed<'a> {
    occurrence: &'a SymbolOccurrence,
    sheet: &'a str,
    path: String,
}

/// The board links of one schematic, by board object.
#[derive(Default)]
struct Links<'a> {
    /// Occurrence ID by component ID.
    components: BTreeMap<&'a str, &'a str>,
    /// Occurrence and pin by component and pad.
    pads: BTreeMap<Pair<'a>, Pair<'a>>,
}

impl V<'_> {
    pub(super) fn schematics(&mut self, doc: &Document) {
        let mut described = BTreeSet::new();
        for (id, s) in &doc.schematics {
            let path = j("/schematics", id);
            self.id(&path, id);
            let mut board = None;
            if let Some(name) = &s.board {
                let bp = j(&path, "board");
                match doc.boards.get(name) {
                    None => self.err("ref.missing", &bp, "board does not exist"),
                    Some(b) => board = Some((name.as_str(), b)),
                }
                if !described.insert(name.as_str()) {
                    self.err(
                        "schematic.link",
                        &bp,
                        "another schematic already describes this board",
                    );
                    board = None;
                }
            }
            self.schematic(&path, s, board);
            if self.exceeded.is_some() {
                return;
            }
        }
    }

    fn schematic(&mut self, path: &str, s: &Schematic, board: Option<(&str, &Board)>) {
        for (id, symbol) in &s.symbols {
            self.symbol(&j(&j(path, "symbols"), id), id, symbol);
        }
        let placed = self.sheets(path, s);
        self.schematic_nets(path, s, &placed);
        if self.exceeded.is_some() {
            return;
        }
        match board {
            Some((id, b)) => {
                let links = self.component_links(&placed, b);
                self.identities(id, b, &placed, &links);
                self.net_links(path, s, b, &placed, &links);
            }
            // A named board that does not exist is already a finding.
            None if s.board.is_none() => self.links_without_board(path, s, &placed),
            None => {}
        }
    }

    fn symbol(&mut self, path: &str, id: &str, symbol: &Symbol) {
        self.id(path, id);
        for (pin_id, pin) in &symbol.pins {
            if !self.spend(1) {
                return;
            }
            let p = j(&j(path, "pins"), pin_id);
            self.id(&p, pin_id);
            if let Some(number) = &pin.number {
                self.id(&j(&p, "number"), number);
            }
            self.point(&j(&p, "position"), &pin.position);
        }
    }

    /// Checks an ID and that no other sheet of the schematic uses it for the same kind.
    fn sheet_id<'a>(&mut self, path: &str, id: &'a str, seen: &mut BTreeSet<&'a str>) {
        self.id(path, id);
        if !seen.insert(id) {
            self.err("id.duplicate", path, "ID is already used on another sheet");
        }
    }

    fn sheet_net(&mut self, path: &str, s: &Schematic, net: &Option<String>) {
        if let Some(net) = net {
            if !s.nets.contains_key(net) {
                self.err(
                    "ref.missing",
                    &j(path, "net"),
                    format!("schematic net {net:?} does not exist"),
                );
            }
        }
    }

    /// Checks every sheet and returns the placed symbols by occurrence ID.
    fn sheets<'a>(&mut self, path: &str, s: &'a Schematic) -> BTreeMap<&'a str, Placed<'a>> {
        let mut placed = BTreeMap::new();
        let mut sheet_ids = BTreeSet::new();
        let mut occurrences = BTreeSet::new();
        let mut wires = BTreeSet::new();
        let mut junctions = BTreeSet::new();
        let mut labels = BTreeSet::new();
        for (i, sheet) in s.sheets.iter().enumerate() {
            let sp = ji(&j(path, "sheets"), i);
            self.id(&j(&sp, "id"), &sheet.id);
            if !sheet_ids.insert(sheet.id.as_str()) {
                self.err("id.duplicate", &j(&sp, "id"), "duplicate sheet ID");
            }
            for (id, occurrence) in &sheet.occurrences {
                if !self.spend(1) {
                    return placed;
                }
                let p = j(&j(&sp, "occurrences"), id);
                self.sheet_id(&p, id, &mut occurrences);
                self.occurrence(&p, s, occurrence);
                placed.entry(id.as_str()).or_insert(Placed {
                    occurrence,
                    sheet: &sheet.id,
                    path: p,
                });
            }
            for (id, wire) in &sheet.wires {
                let p = j(&j(&sp, "wires"), id);
                self.sheet_id(&p, id, &mut wires);
                self.wire(&p, &wire.points);
                self.sheet_net(&p, s, &wire.net);
            }
            for (id, junction) in &sheet.junctions {
                let p = j(&j(&sp, "junctions"), id);
                self.sheet_id(&p, id, &mut junctions);
                self.point(&j(&p, "position"), &junction.position);
                self.sheet_net(&p, s, &junction.net);
            }
            for (id, label) in &sheet.labels {
                let p = j(&j(&sp, "labels"), id);
                self.sheet_id(&p, id, &mut labels);
                self.point(&j(&p, "position"), &label.position);
                self.fin(&j(&p, "rotation"), label.rotation);
                self.sheet_net(&p, s, &label.net);
            }
        }
        placed
    }

    fn occurrence(&mut self, path: &str, s: &Schematic, o: &SymbolOccurrence) {
        let place = j(path, "placement");
        self.point(&j(&place, "position"), &o.placement.position);
        self.fin(&j(&place, "rotation"), o.placement.rotation);
        if o.component.is_none() && !o.pads.is_empty() {
            self.err(
                "schematic.link",
                &j(path, "pads"),
                "pads are named but no component is linked",
            );
        }
        let Some(symbol) = s.symbols.get(&o.symbol) else {
            self.err("ref.missing", &j(path, "symbol"), "symbol does not exist");
            return;
        };
        for pin in o.pads.keys() {
            if !symbol.pins.contains_key(pin) {
                self.err(
                    "ref.missing",
                    &j(&j(path, "pads"), pin),
                    "pin does not exist in the symbol",
                );
            }
        }
    }

    fn wire(&mut self, path: &str, points: &[Point]) {
        if !self.spend(points.len() as u64) {
            return;
        }
        let pp = j(path, "points");
        if points.len() < 2 {
            self.err("path.empty", &pp, "a wire needs at least two points");
        }
        for (i, point) in points.iter().enumerate() {
            self.point(&ji(&pp, i), point);
        }
        for (i, pair) in points.windows(2).enumerate() {
            if pair.first() == pair.get(1) {
                self.err(
                    "curve.invalid",
                    &ji(&pp, i),
                    "a wire segment has zero length",
                );
            }
        }
    }

    /// Checks that the pins of every net exist and that no pin is on two nets.
    fn schematic_nets(&mut self, path: &str, s: &Schematic, placed: &BTreeMap<&str, Placed>) {
        let mut on_net: BTreeMap<Pair, &str> = BTreeMap::new();
        for (id, net) in &s.nets {
            let p = j(&j(path, "nets"), id);
            self.id(&p, id);
            let pp = j(&p, "pins");
            for pin in &net.pins {
                if !self.spend(1) {
                    return;
                }
                match placed.get(pin.occurrence.as_str()) {
                    None => self.err(
                        "ref.missing",
                        &pp,
                        format!("symbol occurrence {:?} does not exist", pin.occurrence),
                    ),
                    // A missing symbol definition is already a finding.
                    Some(o) => {
                        if s.symbols
                            .get(&o.occurrence.symbol)
                            .is_some_and(|symbol| !symbol.pins.contains_key(&pin.pin))
                        {
                            self.err(
                                "ref.missing",
                                &pp,
                                format!("pin {:?} does not exist in the symbol", pin.pin),
                            );
                        }
                    }
                }
                let key = (pin.occurrence.as_str(), pin.pin.as_str());
                if let Some(other) = on_net.insert(key, id) {
                    self.err(
                        "schematic.pin_net",
                        &pp,
                        format!("pin {:?} of {:?} is also on net {other:?}", key.1, key.0),
                    );
                }
            }
        }
    }

    /// Links to a board need the schematic to name one.
    fn links_without_board(&mut self, path: &str, s: &Schematic, placed: &BTreeMap<&str, Placed>) {
        let message = "the schematic names no board to look in";
        for o in placed.values() {
            if o.occurrence.component.is_some() {
                self.err("ref.missing", &j(&o.path, "component"), message);
            }
        }
        for (id, net) in &s.nets {
            if net.board_net.is_some() {
                let p = j(&j(&j(path, "nets"), id), "board_net");
                self.err("ref.missing", &p, message);
            }
        }
    }

    /// Checks the component and pad links, each of which must be one to one.
    fn component_links<'a>(
        &mut self,
        placed: &BTreeMap<&'a str, Placed<'a>>,
        b: &Board,
    ) -> Links<'a> {
        let mut links = Links::default();
        for (id, o) in placed {
            let cp = j(&o.path, "component");
            let Some(component_id) = &o.occurrence.component else {
                continue;
            };
            let Some(component) = b.components.get(component_id) else {
                self.err("ref.missing", &cp, "component does not exist on the board");
                continue;
            };
            if links.components.contains_key(component_id.as_str()) {
                self.err(
                    "schematic.link",
                    &cp,
                    "another symbol is already linked to this component",
                );
                continue;
            }
            links.components.insert(component_id.as_str(), *id);
            // A missing footprint is already a finding of the board.
            let footprint = b.footprints.get(&component.footprint);
            for (pin, pads) in &o.occurrence.pads {
                let pp = j(&j(&o.path, "pads"), pin);
                for pad in pads {
                    if !self.spend(1) {
                        return links;
                    }
                    if footprint.is_some_and(|f| !f.pads.contains_key(pad)) {
                        self.err("ref.missing", &pp, "pad does not exist in the footprint");
                    }
                    let key = (component_id.as_str(), pad.as_str());
                    if links.pads.insert(key, (*id, pin.as_str())).is_some() {
                        self.err(
                            "schematic.link",
                            &pp,
                            format!("pad {pad:?} is linked to two pins"),
                        );
                    }
                }
            }
        }
        links
    }

    /// Checks each component's own link to the schematic against the symbol's link to it.
    fn identities(
        &mut self,
        board_id: &str,
        b: &Board,
        placed: &BTreeMap<&str, Placed>,
        links: &Links,
    ) {
        for (id, component) in &b.components {
            let Some(identity) = &component.schematic else {
                continue;
            };
            let p = j(
                &j(&j(&j("/boards", board_id), "components"), id),
                "schematic",
            );
            let Some(named) = placed.get(identity.id.as_str()) else {
                self.err(
                    "ref.missing",
                    &j(&p, "id"),
                    "the schematic has no such symbol occurrence",
                );
                continue;
            };
            let back = links.components.get(id.as_str());
            if back.is_some_and(|o| *o != identity.id)
                || named.occurrence.component.as_ref().is_some_and(|c| c != id)
            {
                self.err(
                    "schematic.link",
                    &j(&p, "id"),
                    "the component and the symbol name different partners",
                );
            }
            if identity.sheet.as_ref().is_some_and(|s| s != named.sheet) {
                self.err(
                    "schematic.link",
                    &j(&p, "sheet"),
                    "the symbol is on another sheet",
                );
            }
        }
    }

    /// Checks that each linked board net has the same pins, in both directions, as far as the
    /// links reach.
    fn net_links(
        &mut self,
        path: &str,
        s: &Schematic,
        b: &Board,
        placed: &BTreeMap<&str, Placed>,
        links: &Links,
    ) {
        let on_board = board_pads(b);
        if !self.spend(on_board.len() as u64) {
            return;
        }
        let mut linked: BTreeMap<&str, &str> = BTreeMap::new();
        for (id, net) in &s.nets {
            let Some(board_net) = &net.board_net else {
                continue;
            };
            let p = j(&j(path, "nets"), id);
            let Some(target) = b.nets.get(board_net) else {
                self.err(
                    "ref.missing",
                    &j(&p, "board_net"),
                    "net does not exist on the board",
                );
                continue;
            };
            if linked.contains_key(board_net.as_str()) {
                self.err(
                    "schematic.link",
                    &j(&p, "board_net"),
                    "another schematic net is already linked to this board net",
                );
                continue;
            }
            linked.insert(board_net, id);
            for pin in &net.pins {
                let Some(o) = placed.get(pin.occurrence.as_str()) else {
                    continue;
                };
                let (Some(component), Some(pads)) =
                    (&o.occurrence.component, o.occurrence.pads.get(&pin.pin))
                else {
                    continue;
                };
                for pad in pads {
                    if !self.spend(1) {
                        return;
                    }
                    let agrees = match on_board.get(&(component.as_str(), pad.as_str())) {
                        Some(net) => *net == Some(board_net.as_str()),
                        // Unknown on the board, unless its net lists pins and leaves this one out.
                        None => target.pins.is_empty(),
                    };
                    if !agrees {
                        self.err(
                            "schematic.net_mismatch",
                            &j(&p, "pins"),
                            format!("pad {pad:?} of {component:?} is not on net {board_net:?}"),
                        );
                    }
                }
            }
        }
        for (pad, net) in &on_board {
            let Some(id) = net.and_then(|n| linked.get(n)) else {
                continue;
            };
            let Some((occurrence, pin)) = links.pads.get(pad) else {
                continue;
            };
            let pin = SymbolPinRef {
                occurrence: (*occurrence).to_string(),
                pin: (*pin).to_string(),
            };
            if s.nets.get(*id).is_some_and(|n| !n.pins.contains(&pin)) {
                self.err(
                    "schematic.net_mismatch",
                    &j(&j(&j(path, "nets"), id), "pins"),
                    format!(
                        "the pin of pad {:?} of component {:?} is missing",
                        pad.1, pad.0
                    ),
                );
            }
        }
    }
}

/// What the board says about each pad's net: a net ID, or `None` for deliberately unconnected.
/// A pad that is unknown is left out.
fn board_pads(b: &Board) -> BTreeMap<Pair<'_>, Option<&str>> {
    let mut pads = BTreeMap::new();
    for (id, component) in &b.components {
        for (pad, net) in &component.pad_nets {
            let net = match net {
                NetRef::Net { id } => Some(id.as_str()),
                NetRef::Unconnected => None,
                NetRef::Unknown => continue,
            };
            pads.insert((id.as_str(), pad.as_str()), net);
        }
    }
    for (id, net) in &b.nets {
        for pin in &net.pins {
            pads.entry((pin.component.as_str(), pin.pad.as_str()))
                .or_insert(Some(id.as_str()));
        }
    }
    pads
}
