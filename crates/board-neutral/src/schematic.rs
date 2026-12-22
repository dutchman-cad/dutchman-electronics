//! Conversion of an Eagle XML schematic into a document's `schematics`, with links to the
//! matching board. The mapping and its losses are in docs/neutral-format/schematic.md.
use std::collections::{BTreeMap, BTreeSet};

use board_model as b;
use dutchman_board_core::{Budget, Note, Stage};
use dutchman_board_model as n;
use eagle_brd::schematic as e;
use eagle_brd::PadNames;

/// The most library connections and pins we expand over all placed symbols.
const WORK_LIMIT: usize = 2_000_000;
/// The most object names one note lists.
const EXAMPLES: usize = 20;

/// The board a schematic describes.
#[derive(Debug, Clone, Copy)]
pub struct MatchingBoard<'a> {
    /// The board's ID in the document, `"board"` after [`crate::convert`].
    pub id: &'a str,
    /// The saved pad names of the same `.brd`, from [`eagle_brd::read_with_pad_names`].
    pub pad_names: &'a PadNames,
}

/// Adds `source` to the document's schematics as `id`. With a matching board, a symbol, a pin,
/// or a net is linked to it by reference and name when exactly one board object matches; any
/// other link stays unknown, with a note. On an error the document is unchanged.
pub fn add_eagle_schematic(
    doc: &mut n::Document,
    id: &str,
    source: &e::ReadSchematic,
    board: Option<MatchingBoard<'_>>,
) -> Result<(), b::ReadError> {
    if doc.schematics.contains_key(id) {
        return Err(b::ReadError::Invalid(format!(
            "the document already has a schematic {id:?}"
        )));
    }
    let original: &n::Document = doc;
    let mut out = original.clone();
    crate::decode_notes(&mut out, &source.notes);
    let built = build(
        &source.schematic,
        &format!("/schematics/{}", id.replace('~', "~0").replace('/', "~1")),
        board
            .map(|side| BoardIndex::new(original, side))
            .transpose()?
            .as_ref(),
    )?;
    out.notes.extend(built.notes);
    if let Some(side) = board {
        if let Some(target) = out.boards.get_mut(side.id) {
            for (component, identity) in built.identities {
                if let Some(c) = target.components.get_mut(&component) {
                    c.schematic.get_or_insert(identity);
                }
            }
        }
    }
    out.schematics.insert(id.into(), built.schematic);
    let findings =
        n::validate(&out, &Budget::default()).map_err(|e| b::ReadError::Invalid(e.to_string()))?;
    if !findings.is_empty() {
        return Err(b::ReadError::Invalid(format!(
            "neutral schematic validation: {findings:?}"
        )));
    }
    *doc = out;
    Ok(())
}

/// A pad of a placed component: component ID and pad ID.
type BoardPad = (n::Id, n::Id);

/// The board by name.
struct BoardIndex<'a> {
    id: &'a str,
    board: &'a n::Board,
    components: BTreeMap<&'a str, Vec<&'a n::Id>>,
    nets: BTreeMap<&'a str, Vec<&'a n::Id>>,
    /// Saved pad name by neutral pad ID.
    pad_names: BTreeMap<n::Id, &'a str>,
    /// What the board says about a pad's net; `None` is deliberately unconnected.
    pad_nets: BTreeMap<BoardPad, Option<&'a str>>,
    /// The pads the board puts on each net, by net ID.
    net_pads: BTreeMap<&'a str, Vec<BoardPad>>,
}

impl<'a> BoardIndex<'a> {
    fn new(doc: &'a n::Document, side: MatchingBoard<'a>) -> Result<Self, b::ReadError> {
        let board = doc.boards.get(side.id).ok_or_else(|| {
            b::ReadError::Invalid(format!("the document has no board {:?}", side.id))
        })?;
        let mut components: BTreeMap<&str, Vec<&n::Id>> = BTreeMap::new();
        let mut pad_nets: BTreeMap<BoardPad, Option<&str>> = BTreeMap::new();
        for (id, c) in &board.components {
            // `convert` makes these to carry pads without a part; no source names them.
            if !id.starts_with("loose-component-") {
                components.entry(&c.designator).or_default().push(id);
            }
            for (pad, net) in &c.pad_nets {
                let net = match net {
                    n::NetRef::Net { id } => Some(id.as_str()),
                    n::NetRef::Unconnected => None,
                    n::NetRef::Unknown => continue,
                };
                pad_nets.insert((id.clone(), pad.clone()), net);
            }
        }
        let mut nets: BTreeMap<&str, Vec<&n::Id>> = BTreeMap::new();
        for (id, net) in &board.nets {
            nets.entry(&net.net_name).or_default().push(id);
            for pin in &net.pins {
                pad_nets
                    .entry((pin.component.clone(), pin.pad.clone()))
                    .or_insert(Some(id.as_str()));
            }
        }
        let mut net_pads: BTreeMap<&str, Vec<BoardPad>> = BTreeMap::new();
        for (pad, net) in &pad_nets {
            if let Some(net) = *net {
                net_pads.entry(net).or_default().push(pad.clone());
            }
        }
        Ok(BoardIndex {
            id: side.id,
            board,
            components,
            nets,
            // `convert` numbers pads by their place in the reader's copper list.
            pad_names: side
                .pad_names
                .iter()
                .map(|(i, name)| (format!("pad-{i}"), name.as_str()))
                .collect(),
            pad_nets,
            net_pads,
        })
    }

    /// Whether linking a schematic net to the board net `id` contradicts nothing: every linked
    /// pad of `pins` is on it, and every linked pad on it belongs to one of `pins`.
    fn agrees(&self, id: &str, pins: &BTreeSet<n::SymbolPinRef>, placed: &Occurrences) -> bool {
        let lists_pins = self.board.nets.get(id).is_some_and(|n| !n.pins.is_empty());
        let on_it = pins
            .iter()
            .filter_map(|pin| placed.pin_pads.get(pin))
            .flatten()
            .all(|pad| match self.pad_nets.get(pad) {
                Some(net) => *net == Some(id),
                None => !lists_pins,
            });
        on_it
            && self.net_pads.get(id).into_iter().flatten().all(|pad| {
                placed
                    .pad_pins
                    .get(pad)
                    .is_none_or(|pin| pins.contains(pin))
            })
    }
}

/// The one entry of a list that has exactly one.
fn only<'a, T>(list: Option<&'a Vec<T>>) -> Option<&'a T> {
    match list.map(Vec::as_slice) {
        Some([one]) => Some(one),
        _ => None,
    }
}

struct Built {
    schematic: n::Schematic,
    identities: Vec<(n::Id, n::SchematicIdentity)>,
    notes: Vec<Note>,
}

/// Notes under one schematic's path, each with a bounded list of names.
struct Notes {
    path: String,
    list: Vec<Note>,
}

impl Notes {
    /// Adds a note about `names`, or nothing when there are none.
    fn add(&mut self, code: &str, stage: Stage, field: &str, names: Vec<String>, message: &str) {
        if names.is_empty() {
            return;
        }
        let mut note = Note::new(code, stage, message).with_path(format!("{}{field}", self.path));
        note.count = names.len() as u64;
        note.omitted_examples = names.len().saturating_sub(EXAMPLES) as u64;
        note.objects = names;
        note.objects.truncate(EXAMPLES);
        self.list.push(note);
    }
    fn dropped(&mut self, field: &str, names: Vec<String>, message: &str) {
        self.add(
            "target.feature_dropped",
            Stage::Encode,
            field,
            names,
            message,
        );
    }
    fn unlinked(&mut self, field: &str, names: Vec<String>, message: &str) {
        self.add(
            "schematic.link_unresolved",
            Stage::Resolve,
            field,
            names,
            message,
        );
    }
    fn assumed(&mut self, field: &str, names: Vec<String>, message: &str) {
        self.add(
            "source.recovery_applied",
            Stage::Decode,
            field,
            names,
            message,
        );
    }
}

fn point(p: b::Point) -> n::Point {
    n::Point::new(p.x, p.y)
}
fn broken() -> b::ReadError {
    b::ReadError::Invalid("the schematic refers to an object it does not hold".into())
}

/// The placed symbols, as far as linking them has come.
#[derive(Default)]
struct Occurrences {
    /// Occurrence IDs by sheet and instance.
    ids: Vec<Vec<n::Id>>,
    /// Linked pads by occurrence pin.
    pin_pads: BTreeMap<n::SymbolPinRef, Vec<BoardPad>>,
    /// The other direction.
    pad_pins: BTreeMap<BoardPad, n::SymbolPinRef>,
    identities: Vec<(n::Id, n::SchematicIdentity)>,
}

fn build(
    s: &e::Schematic,
    path: &str,
    board: Option<&BoardIndex<'_>>,
) -> Result<Built, b::ReadError> {
    let mut notes = Notes {
        path: path.into(),
        list: Vec::new(),
    };
    let symbols = s
        .symbols
        .iter()
        .enumerate()
        .map(|(i, symbol)| {
            let pins = symbol
                .pins
                .iter()
                .enumerate()
                .map(|(j, pin)| {
                    let pin = n::SymbolPin {
                        name: Some(pin.name.clone()),
                        attributes: BTreeMap::new(),
                        source_ref: None,
                        locked: None,
                        // The library numbers a package's pads, not a symbol's pins.
                        number: None,
                        position: point(pin.at),
                    };
                    (pin_id(j), pin)
                })
                .collect();
            let symbol = n::Symbol {
                name: Some(symbol.name.clone()),
                attributes: BTreeMap::new(),
                source_ref: None,
                locked: None,
                pins,
            };
            (symbol_id(i), symbol)
        })
        .collect();
    let mut sheets: Vec<n::Sheet> = (1..=s.sheets.len())
        .map(|number| n::Sheet {
            name: None,
            attributes: BTreeMap::new(),
            source_ref: None,
            locked: None,
            id: format!("sheet-{number}"),
            occurrences: BTreeMap::new(),
            wires: BTreeMap::new(),
            junctions: BTreeMap::new(),
            labels: BTreeMap::new(),
        })
        .collect();
    let mut placed = place(s, &mut sheets, board, &mut notes)?;
    let nets = nets(s, &mut sheets, &placed, board, &mut notes)?;
    if board.is_none() {
        notes.unlinked(
            "/board",
            vec!["board".into()],
            "No matching board was given, so every link to a component, pad, or net is unknown.",
        );
    }
    Ok(Built {
        schematic: n::Schematic {
            name: None,
            attributes: BTreeMap::new(),
            source_ref: None,
            locked: None,
            board: board.map(|b| b.id.to_string()),
            symbols,
            sheets,
            nets,
        },
        identities: std::mem::take(&mut placed.identities),
        notes: notes.list,
    })
}

// IDs count from 1, in file order.
fn pin_id(index: usize) -> n::Id {
    format!("pin-{}", index.saturating_add(1))
}
fn symbol_id(index: usize) -> n::Id {
    format!("symbol-{}", index.saturating_add(1))
}

/// Fills the sheets' occurrences and links them to components and pads.
fn place(
    s: &e::Schematic,
    sheets: &mut [n::Sheet],
    board: Option<&BoardIndex<'_>>,
    notes: &mut Notes,
) -> Result<Occurrences, b::ReadError> {
    let mut placed = Occurrences::default();
    let mut on_a_sheet = BTreeSet::new();
    let mut multi_gate = BTreeSet::new();
    let (mut no_package, mut turned) = (Vec::new(), Vec::new());
    let (mut no_component, mut other_package, mut no_pads) = (Vec::new(), Vec::new(), Vec::new());
    let mut number = 0usize;
    let mut work = 0usize;
    for (sheet, target) in s.sheets.iter().zip(sheets) {
        let mut ids = Vec::new();
        for i in &sheet.instances {
            number += 1;
            let id = format!("occurrence-{number}");
            let part = s.parts.get(i.part).ok_or_else(broken)?;
            let set = s.device_sets.get(part.device_set).ok_or_else(broken)?;
            let device = set.devices.get(part.device).ok_or_else(broken)?;
            let gate = set.gates.get(i.gate).ok_or_else(broken)?;
            let symbol = s.symbols.get(i.symbol).ok_or_else(broken)?;
            on_a_sheet.insert(i.part);
            if i.mirrored && i.angle_deg.rem_euclid(180.0) != 0.0 {
                turned.push(part.name.clone());
            }
            let mut component = None;
            let mut pads: BTreeMap<n::Id, BTreeSet<n::Id>> = BTreeMap::new();
            if set.gates.len() > 1 {
                multi_gate.insert(part.name.clone());
            }
            if device.package.is_none() {
                no_package.push(part.name.clone());
            }
            if let (Some(board), Some(package), 1) = (board, &device.package, set.gates.len()) {
                if let Some(found) = only(board.components.get(part.name.as_str())).copied() {
                    component = Some(found.clone());
                    let footprint = board
                        .board
                        .components
                        .get(found)
                        .and_then(|c| board.board.footprints.get(&c.footprint));
                    match footprint.filter(|f| f.name.as_ref() == Some(package)) {
                        None => other_package.push(part.name.clone()),
                        Some(footprint) => {
                            work = work
                                .saturating_add(device.connects.len())
                                .saturating_add(symbol.pins.len());
                            if work > WORK_LIMIT {
                                return Err(b::ReadError::Invalid(
                                    "expanded schematic pin limit exceeded".into(),
                                ));
                            }
                            let linked = pin_pads(device, footprint, &board.pad_names);
                            for (index, pin) in symbol.pins.iter().enumerate() {
                                match linked.get(&index) {
                                    Some(found) => {
                                        pads.insert(pin_id(index), found.clone());
                                    }
                                    // Past the examples only the count is used.
                                    None if no_pads.len() >= EXAMPLES => {
                                        no_pads.push(String::new());
                                    }
                                    None => no_pads.push(format!("{}.{}", part.name, pin.name)),
                                }
                            }
                        }
                    }
                } else {
                    no_component.push(part.name.clone());
                }
            }
            if let Some(component) = &component {
                placed.identities.push((
                    component.clone(),
                    n::SchematicIdentity {
                        id: id.clone(),
                        sheet: Some(target.id.clone()),
                    },
                ));
                for (pin, pads) in &pads {
                    let pin = n::SymbolPinRef {
                        occurrence: id.clone(),
                        pin: pin.clone(),
                    };
                    for pad in pads {
                        let pad = (component.clone(), pad.clone());
                        placed.pad_pins.insert(pad.clone(), pin.clone());
                        placed.pin_pads.entry(pin.clone()).or_default().push(pad);
                    }
                }
            }
            let occurrence = n::SymbolOccurrence {
                name: None,
                attributes: BTreeMap::new(),
                source_ref: Some(format!("part {} gate {}", part.name, gate.name)),
                locked: None,
                symbol: symbol_id(i.symbol),
                reference: part.name.clone(),
                value: part.value.clone().filter(|v| !v.is_empty()),
                placement: n::SymbolPlacement {
                    position: point(i.at),
                    // Eagle turns and then mirrors; the model mirrors and then turns.
                    rotation: if i.mirrored {
                        (360.0 - i.angle_deg).rem_euclid(360.0)
                    } else {
                        i.angle_deg
                    },
                    mirror: Some(i.mirrored),
                },
                component,
                pads,
            };
            target.occurrences.insert(id.clone(), occurrence);
            ids.push(id);
        }
        placed.ids.push(ids);
    }
    let unplaced = s
        .parts
        .iter()
        .enumerate()
        .filter(|(i, _)| !on_a_sheet.contains(i))
        .map(|(_, p)| p.name.clone())
        .collect();
    notes.dropped(
        "/sheets",
        unplaced,
        "Parts with no symbol on any sheet have no place in the schematic model.",
    );
    notes.dropped(
        "/sheets",
        multi_gate.into_iter().collect(),
        "Parts with several gates: each placed gate is a symbol of its own, nothing ties the \
         gates of one part together, and none is linked to a board component.",
    );
    notes.dropped(
        "/sheets",
        no_package,
        "Symbols without a package, such as power symbols: kept as plain symbols, without a \
         board link; any power meaning is left out.",
    );
    notes.assumed(
        "/sheets",
        turned,
        "Symbols both turned and mirrored: we turn before we mirror, as on a board; no test \
         file shows the order on a sheet.",
    );
    notes.unlinked(
        "/sheets",
        no_component,
        "The board does not have exactly one component with this reference.",
    );
    notes.unlinked(
        "/sheets",
        other_package,
        "The board's component has another footprint than the schematic's device, so its pads \
         are not linked.",
    );
    notes.unlinked(
        "/sheets",
        no_pads,
        "Pins without a pad link: the library connects them to no pad, or to one that does not \
         have exactly one match on the board.",
    );
    Ok(placed)
}

/// The board pads behind each pin of a device's only gate, by pin index. A pin is left out
/// when any of its connections has no single pad, or when another pin claims the same pad.
fn pin_pads(
    device: &e::Device,
    footprint: &n::Footprint,
    names: &BTreeMap<n::Id, &str>,
) -> BTreeMap<usize, BTreeSet<n::Id>> {
    let mut by_name: BTreeMap<&str, Vec<&n::Id>> = BTreeMap::new();
    for pad in footprint.pads.keys() {
        if let Some(name) = names.get(pad).copied() {
            by_name.entry(name).or_default().push(pad);
        }
    }
    let mut pins: BTreeMap<usize, BTreeSet<n::Id>> = BTreeMap::new();
    let mut claims: BTreeMap<&n::Id, usize> = BTreeMap::new();
    let mut unsure = BTreeSet::new();
    for c in &device.connects {
        let Some(pad) = only(by_name.get(c.pad.as_str())).copied() else {
            unsure.insert(c.pin);
            continue;
        };
        let first = *claims.entry(pad).or_insert(c.pin);
        if first != c.pin {
            unsure.extend([first, c.pin]);
        }
        pins.entry(c.pin).or_default().insert(pad.clone());
    }
    pins.retain(|pin, _| !unsure.contains(pin));
    pins
}

/// Fills the sheets' wires, junctions, and labels, and returns the nets with their pins.
fn nets(
    s: &e::Schematic,
    sheets: &mut [n::Sheet],
    placed: &Occurrences,
    board: Option<&BoardIndex<'_>>,
    notes: &mut Notes,
) -> Result<BTreeMap<n::Id, n::SchematicNet>, b::ReadError> {
    // Which net each pin is on; `None` when the file puts it on more than one.
    let mut pin_net: BTreeMap<e::PinRef, Option<usize>> = BTreeMap::new();
    let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, net) in s.sheets.iter().flat_map(|sheet| &sheet.nets).enumerate() {
        *uses.entry(net.name.as_str()).or_default() += 1;
        for pin in net.segments.iter().flat_map(|segment| &segment.pins) {
            let on = pin_net.entry(*pin).or_insert(Some(i));
            if *on != Some(i) {
                *on = None;
            }
        }
    }
    let mut contested = Vec::new();
    let mut members: BTreeMap<usize, BTreeSet<n::SymbolPinRef>> = BTreeMap::new();
    for (pin, net) in pin_net {
        let occurrence = placed
            .ids
            .get(pin.sheet)
            .and_then(|ids| ids.get(pin.instance))
            .ok_or_else(broken)?;
        let pin = n::SymbolPinRef {
            occurrence: occurrence.clone(),
            pin: pin_id(pin.pin),
        };
        match net {
            Some(net) => {
                members.entry(net).or_default().insert(pin);
            }
            None => contested.push(format!("{} {}", pin.occurrence, pin.pin)),
        }
    }

    let mut out = BTreeMap::new();
    let (mut split, mut curved, mut dots) = (Vec::new(), Vec::new(), Vec::new());
    let (mut labeled, mut mirrored, mut unlinked) = (Vec::new(), Vec::new(), Vec::new());
    let (mut wires, mut junctions, mut labels) = (0usize, 0usize, 0usize);
    let mut index = 0usize;
    for (sheet, target) in s.sheets.iter().zip(sheets) {
        for net in &sheet.nets {
            let pins = members.remove(&index).unwrap_or_default();
            index += 1;
            let id = format!("net-{index}");
            for segment in &net.segments {
                for wire in &segment.wires {
                    wires += 1;
                    if wire.from == wire.to {
                        dots.push(net.name.clone());
                    } else if wire.curve_deg != 0.0 {
                        curved.push(net.name.clone());
                    } else {
                        let wire = n::Wire {
                            name: None,
                            attributes: BTreeMap::new(),
                            source_ref: None,
                            locked: None,
                            points: vec![point(wire.from), point(wire.to)],
                            net: Some(id.clone()),
                        };
                        target.wires.insert(format!("wire-{wires}"), wire);
                    }
                }
                for at in &segment.junctions {
                    junctions += 1;
                    let junction = n::Junction {
                        name: None,
                        attributes: BTreeMap::new(),
                        source_ref: None,
                        locked: None,
                        position: point(*at),
                        net: Some(id.clone()),
                    };
                    target
                        .junctions
                        .insert(format!("junction-{junctions}"), junction);
                }
                for label in &segment.labels {
                    labels += 1;
                    labeled.push(net.name.clone());
                    if label.mirrored {
                        mirrored.push(net.name.clone());
                    }
                    let label = n::Label {
                        name: None,
                        attributes: BTreeMap::new(),
                        source_ref: None,
                        locked: None,
                        text: net.name.clone(),
                        position: point(label.at),
                        rotation: label.angle_deg,
                        net: Some(id.clone()),
                    };
                    target.labels.insert(format!("label-{labels}"), label);
                }
            }
            if net.segments.len() > 1 {
                split.push(net.name.clone());
            }
            let name = net.name.as_str();
            let board_net = board
                .filter(|_| uses.get(name) == Some(&1))
                .and_then(|board| {
                    let found = only(board.nets.get(name)).copied()?;
                    board.agrees(found, &pins, placed).then(|| found.clone())
                });
            if board.is_some() && board_net.is_none() {
                unlinked.push(net.name.clone());
            }
            let net = n::SchematicNet {
                name: None,
                attributes: BTreeMap::new(),
                source_ref: None,
                locked: None,
                net_name: net.name.clone(),
                pins,
                board_net,
            };
            out.insert(id, net);
        }
    }
    let repeated = uses
        .into_iter()
        .filter(|(_, count)| *count > 1)
        .map(|(name, _)| name.to_string())
        .collect();
    notes.assumed(
        "/nets",
        repeated,
        "Several nets have this name. No test file shows whether they are one net, so each \
         stays a net of its own.",
    );
    notes.assumed(
        "/nets",
        contested,
        "Pins that the file puts on more than one net are on none.",
    );
    notes.assumed(
        "/sheets",
        labeled,
        "Labels save no text; we give each the name of its net.",
    );
    notes.dropped("/sheets", mirrored, "The mirroring of a label is left out.");
    notes.dropped(
        "/sheets",
        curved,
        "Curved wires are left out: a schematic wire has straight segments only.",
    );
    notes.dropped("/sheets", dots, "Wires of zero length are left out.");
    notes.dropped(
        "/nets",
        split,
        "How a net's wires are grouped into separately drawn pieces is left out.",
    );
    notes.unlinked(
        "/nets",
        unlinked,
        "The board does not have exactly one net of this name whose linked pads agree with the \
         schematic's pins.",
    );
    Ok(out)
}
