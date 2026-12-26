//! Joins pins into nets and names each net as KiCad's netlist does.
//!
//! The published pages say what each item is, not how nets come from them. Every rule below is
//! what the netlist of KiCad 10.0.9 (`kicad-cli sch export netlist`) showed for small schematics
//! of our own; docs/support/kicad-schematic.md lists them, and the schematics in
//! `tests/schematics` hold each one beside the netlist KiCad wrote.
//!
//! 1. On one sheet, places join: wire ends, pins, junctions, labels, and sheet pins (a [`Piece`]).
//! 2. Pieces of one sheet join by the names of their labels and power symbols.
//! 3. A sheet pin joins the hierarchical label of its name on the sheet below.
//! 4. Global labels, power symbols, and hidden power pins join over all sheets.
//! 5. The strongest name names the net; without one, a pin does.

use std::collections::{BTreeMap, HashMap, HashSet};

use board_model::{Note, ReadError, Severity};

use crate::bus::{self, Bus, MAX_MEMBERS};
use crate::design::{net_text, Design};
use crate::model::{field, LabelKind, Line, Net, NetPin, Point, PowerScope};
use crate::place::{on_sheet, stacked_numbers, unit_letters};
use crate::vars::Tally;

/// The most comparisons of a place with a wire in one schematic: about a second of work.
const MAX_CHECKS: usize = 200_000_000;
/// The most nets that bus labels may stand for in one schematic.
const MAX_BUS_NETS: usize = 1_000_000;

/// The most pin numbers of all placed symbols together.
const MAX_PINS: usize = 2_000_000;
/// The most library pins looked at to find those of the placed units.
const MAX_PIN_CHECKS: usize = 50_000_000;

/// What gives a net its name, strongest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Class {
    GlobalLabel,
    /// A power symbol whose net reaches every sheet.
    GlobalPower,
    /// A hidden power input pin of an ordinary symbol: its name is a global net.
    HiddenPower,
    /// A power symbol whose net stays on its sheet.
    LocalPower,
    LocalLabel,
    HierarchicalLabel,
    SheetPin,
}

impl Class {
    fn is_global(self) -> bool {
        matches!(
            self,
            Class::GlobalLabel | Class::GlobalPower | Class::HiddenPower
        )
    }
}

/// A name on a piece.
#[derive(Clone, Debug)]
struct Name {
    class: Class,
    /// As it goes into the net name, without the sheet.
    text: String,
}

/// What is joined by place on one sheet, or one net of a bus.
#[derive(Default)]
struct Piece {
    sheet: usize,
    /// Indexes of its pins.
    pins: Vec<usize>,
    names: Vec<Name>,
    /// A no-connect mark sits on it.
    no_connect: bool,
}

/// A pin of a placed symbol on its sheet.
struct Pin {
    /// Index of its placed unit.
    placed: usize,
    numbers: Vec<String>,
    /// Its library name as net names show it: `/` as `{slash}` and spaces as `_`.
    name: String,
    /// Its shown name and type, after another function was chosen for it.
    function: String,
    kind: String,
    /// Another pin of the same unit has the same name and another number.
    name_repeats: bool,
    /// Its reference with the unit's letter: `U1A`.
    owner: String,
    /// It may name a net: not a power symbol's pin, and its part goes to the board.
    may_name: bool,
    /// It is listed in the netlist.
    listed: bool,
}

/// A sheet pin on a piece, to be joined with the sheet below.
struct Port {
    piece: usize,
    below: usize,
    text: String,
}

/// A bus label on a piece, and the pieces of its nets.
struct BusName {
    piece: usize,
    class: Class,
    text: String,
    bus: Bus,
    nets: Vec<usize>,
}

/// Sets of things that belong together.
#[derive(Default)]
struct Union {
    above: Vec<usize>,
}

impl Union {
    fn add(&mut self) -> usize {
        let index = self.above.len();
        self.above.push(index);
        index
    }

    fn root(&mut self, item: usize) -> usize {
        let mut at = item;
        // Each step halves the way, so later ones are short; the way has no circle.
        while let Some(&above) = self.above.get(at) {
            if above == at {
                break;
            }
            let further = self.above.get(above).copied().unwrap_or(above);
            if let Some(slot) = self.above.get_mut(at) {
                *slot = further;
            }
            at = further;
        }
        at
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.root(a), self.root(b));
        // The lower one stays on top, so the outcome does not depend on the order.
        if let Some(slot) = self.above.get_mut(a.max(b)) {
            *slot = a.min(b);
        }
    }
}

/// Wires or buses, to be found by a place on them.
struct Lines<'a> {
    lines: &'a [Line],
    /// Level lines by their Y and upright ones by their X.
    level: HashMap<i64, Vec<usize>>,
    upright: HashMap<i64, Vec<usize>>,
    slanted: Vec<usize>,
}

impl<'a> Lines<'a> {
    fn new(lines: &'a [Line]) -> Self {
        let mut found = Self {
            lines,
            level: HashMap::new(),
            upright: HashMap::new(),
            slanted: Vec::new(),
        };
        for (i, line) in lines.iter().enumerate() {
            if line.a.y == line.b.y {
                found.level.entry(line.a.y).or_default().push(i);
            } else if line.a.x == line.b.x {
                found.upright.entry(line.a.x).or_default().push(i);
            } else {
                found.slanted.push(i);
            }
        }
        found
    }

    /// One end of every line that goes through a place.
    fn through(&self, at: Point, checks: &mut usize) -> Vec<Point> {
        let level = self.level.get(&at.y).into_iter().flatten();
        let upright = self.upright.get(&at.x).into_iter().flatten();
        let mut found = Vec::new();
        for i in level.chain(upright).chain(&self.slanted) {
            *checks = checks.saturating_add(1);
            if *checks > MAX_CHECKS {
                break;
            }
            if let Some(line) = self.lines.get(*i).filter(|l| is_on(l, at)) {
                found.push(line.a);
            }
        }
        found
    }
}

/// True when a place is on a line, its ends included.
fn is_on(line: &Line, at: Point) -> bool {
    let between = |v: i64, a: i64, b: i64| (a.min(b)..=a.max(b)).contains(&v);
    let wide = |v: i64, from: i64| i128::from(v).saturating_sub(i128::from(from));
    between(at.x, line.a.x, line.b.x)
        && between(at.y, line.a.y, line.b.y)
        && wide(line.b.x, line.a.x).saturating_mul(wide(at.y, line.a.y))
            == wide(line.b.y, line.a.y).saturating_mul(wide(at.x, line.a.x))
}

/// The places of one kind of line on one sheet, joined as they connect.
#[derive(Default)]
struct Places {
    at: HashMap<Point, usize>,
}

impl Places {
    fn node(&mut self, union: &mut Union, at: Point) -> usize {
        *self.at.entry(at).or_insert_with(|| union.add())
    }

    /// Joins a place with every line through it.
    fn join_lines(&mut self, union: &mut Union, at: Point, through: &[Point]) -> usize {
        let node = self.node(union, at);
        for end in through {
            let other = self.node(union, *end);
            union.join(node, other);
        }
        node
    }
}

/// The nets of a schematic.
pub fn nets(
    design: &Design,
    notes: &mut Vec<Note>,
    tally: &mut Tally,
) -> Result<Vec<Net>, ReadError> {
    let mut joiner = Joiner::new(design);
    joiner.collect_pins(tally)?;
    for sheet in 0..design.sheets.len() {
        joiner.sheet(sheet, tally)?;
    }
    joiner.split_buses()?;
    joiner.join_by_name();
    joiner.join_sheets();
    let nets = joiner.name_nets();
    joiner.report(notes);
    Ok(nets)
}

fn too_many_pins() -> ReadError {
    ReadError::Invalid("the placed symbols have too many pins in all".into())
}

struct Joiner<'a> {
    design: &'a Design,
    pins: Vec<Pin>,
    /// The pins of each sheet: the pin, its place, and the name it gives its net.
    on_sheet: Vec<Vec<(usize, Point, Option<Name>)>>,
    pieces: Vec<Piece>,
    union: Union,
    ports: Vec<Port>,
    buses: Vec<BusName>,
    checks: usize,
    /// Sheet pins without a label of their name on the sheet below.
    open_ports: usize,
    /// Bus labels that stand for more nets than we list.
    cut_buses: usize,
    /// Nets whose name two sheets give with equal strength.
    ties: usize,
    /// Nets that got a number behind their name.
    renamed: usize,
}

impl<'a> Joiner<'a> {
    fn new(design: &'a Design) -> Self {
        Self {
            design,
            pins: Vec::new(),
            on_sheet: Vec::new(),
            pieces: Vec::new(),
            union: Union::default(),
            ports: Vec::new(),
            buses: Vec::new(),
            checks: 0,
            open_ports: 0,
            cut_buses: 0,
            ties: 0,
            renamed: 0,
        }
    }

    /// Lists the pins of every placed unit with their places.
    fn collect_pins(&mut self, tally: &mut Tally) -> Result<(), ReadError> {
        let (mut looked, mut listed) = (0usize, 0usize);
        self.on_sheet
            .resize_with(self.design.sheets.len(), Vec::new);
        for (index, placed) in self.design.placed.iter().enumerate() {
            let (Some(symbol), Some((own, drawn))) =
                (self.design.symbol(placed), self.design.library(placed))
            else {
                continue;
            };
            let power = own.power.or(drawn.power);
            let owner = if drawn.units > 1 {
                format!("{}{}", placed.reference, unit_letters(placed.unit))
            } else {
                placed.reference.clone()
            };
            looked = looked.saturating_add(drawn.pins.len());
            if looked > MAX_PIN_CHECKS {
                return Err(too_many_pins());
            }
            let pins = self.design.pins(placed);
            // Which names stand on pins with different numbers.
            let mut first_number: HashMap<&str, &str> = HashMap::new();
            let mut repeated: HashSet<&str> = HashSet::new();
            for pin in &pins {
                let first = first_number.entry(&pin.name).or_insert(&pin.number);
                if *first != pin.number {
                    repeated.insert(&pin.name);
                }
            }
            let mut net_of_power = None;
            for pin in &pins {
                let name = pin_text(&pin.name);
                let chosen = symbol
                    .alternates
                    .get(&pin.number)
                    .and_then(|other| pin.alternates.iter().find(|(name, _)| name == other));
                let (function, kind) = match chosen {
                    Some((name, kind)) => (name.clone(), kind.clone()),
                    None => (pin.name.clone(), pin.kind.clone()),
                };
                // A power symbol's power input takes the symbol's value as its net; other pins
                // of a power symbol name nothing. A hidden power input of an ordinary symbol
                // takes its own name; a shown one names nothing.
                let given = match power {
                    Some(scope) if pin.kind == "power_in" => {
                        let text = net_of_power.get_or_insert_with(|| {
                            let value = field(&symbol.fields, "Value").unwrap_or("");
                            net_text(&self.design.symbol_text(placed, value, tally))
                        });
                        Some(Name {
                            class: match scope {
                                PowerScope::Global => Class::GlobalPower,
                                PowerScope::Local => Class::LocalPower,
                            },
                            text: text.clone(),
                        })
                    }
                    None if pin.kind == "power_in" && pin.hidden && !name.is_empty() => {
                        Some(Name {
                            class: Class::HiddenPower,
                            text: name.clone(),
                        })
                    }
                    _ => None,
                };
                let numbers = stacked_numbers(&pin.number);
                listed = listed.saturating_add(numbers.len());
                if listed > MAX_PINS {
                    return Err(too_many_pins());
                }
                let place = on_sheet(symbol, pin.at);
                if let Some(sheet) = self.on_sheet.get_mut(placed.sheet) {
                    sheet.push((self.pins.len(), place, given));
                }
                self.pins.push(Pin {
                    placed: index,
                    numbers,
                    name_repeats: repeated.contains(pin.name.as_str()),
                    name,
                    function: function.replace(' ', "_"),
                    kind,
                    owner: owner.clone(),
                    may_name: power.is_none() && placed.on_board,
                    listed: placed.on_board && !placed.reference.starts_with('#'),
                });
            }
        }
        Ok(())
    }

    /// Joins what connects by place on one sheet.
    fn sheet(&mut self, index: usize, tally: &mut Tally) -> Result<(), ReadError> {
        let Some(file) = self.design.sheet_file(index) else {
            return Ok(());
        };
        let mut union = Union::default();
        let (mut wires, mut buses) = (Places::default(), Places::default());
        let (wire_lines, bus_lines) = (Lines::new(&file.wires), Lines::new(&file.buses));
        for (lines, places) in [(&file.wires, &mut wires), (&file.buses, &mut buses)] {
            for line in lines {
                let (a, b) = (
                    places.node(&mut union, line.a),
                    places.node(&mut union, line.b),
                );
                union.join(a, b);
            }
        }
        // A bus entry joins what is at its two ends. An end on a bus joins nothing: the names of
        // the bus and the wire do. Two entries at one place of a bus stay apart.
        for entry in &file.bus_entries {
            let on_bus = [entry.a, entry.b]
                .iter()
                .any(|end| !bus_lines.through(*end, &mut self.checks).is_empty());
            if !on_bus {
                let a = wires.node(&mut union, entry.a);
                let b = wires.node(&mut union, entry.b);
                union.join(a, b);
            }
        }
        // A pin connects at its own place: to a wire's end, another pin, or a junction, not to
        // the middle of a wire. A pin of the type `no_connect` joins nothing.
        let mut nodes: Vec<(usize, usize)> = Vec::new();
        let mut names: Vec<(usize, Name)> = Vec::new();
        for (pin, at, given) in self.on_sheet.get(index).into_iter().flatten() {
            let alone = self.pins.get(*pin).is_some_and(|p| p.kind == "no_connect");
            let node = if alone {
                union.add()
            } else {
                wires.node(&mut union, *at)
            };
            nodes.push((*pin, node));
            if let Some(name) = given {
                names.push((node, name.clone()));
            }
        }
        // A no-connect mark counts where a pin or a wire ends, not in the middle of a wire.
        let marks: Vec<usize> = file
            .no_connects
            .iter()
            .filter_map(|at| wires.at.get(at).copied())
            .collect();
        // Wires that cross or touch in the middle connect only at a junction or a label.
        for at in &file.junctions {
            let on_buses = bus_lines.through(*at, &mut self.checks);
            if !on_buses.is_empty() {
                buses.join_lines(&mut union, *at, &on_buses);
            }
            // One on a bus alone makes no place for wires, or a label there would miss the bus.
            let on_wires = wire_lines.through(*at, &mut self.checks);
            if !on_wires.is_empty() || on_buses.is_empty() {
                wires.join_lines(&mut union, *at, &on_wires);
            }
        }
        // A label or a sheet pin holds on to everything through its place: to the wires there,
        // and only without one to the buses.
        let checks = &mut self.checks;
        let mut hold = |union: &mut Union, at: Point| {
            let through = wire_lines.through(at, checks);
            if through.is_empty() && !wires.at.contains_key(&at) {
                let through = bus_lines.through(at, checks);
                if !through.is_empty() {
                    return buses.join_lines(union, at, &through);
                }
            }
            wires.join_lines(union, at, &through)
        };
        for label in &file.labels {
            let node = hold(&mut union, label.at);
            let text = self.design.sheet_text(index, &label.text, tally);
            names.push((
                node,
                Name {
                    class: match label.kind {
                        LabelKind::Local => Class::LocalLabel,
                        LabelKind::Global => Class::GlobalLabel,
                        LabelKind::Hierarchical => Class::HierarchicalLabel,
                    },
                    text: net_text(&text),
                },
            ));
        }
        let mut ports: Vec<(usize, usize, String)> = Vec::new();
        for (i, symbol) in file.sheets.iter().enumerate() {
            let below = self.design.below.get(&(index, i)).copied();
            for pin in &symbol.pins {
                let node = hold(&mut union, pin.at);
                // The variables of a sheet pin are those of the sheet below, as in the sheet's
                // name: with the title `CT` there, KiCad 10.0.9 calls the pin `T${TITLE}` "TCT".
                let text = net_text(&self.design.sheet_text(
                    below.unwrap_or(index),
                    &pin.name,
                    tally,
                ));
                match below {
                    Some(below) => ports.push((node, below, text.clone())),
                    None => self.open_ports = self.open_ports.saturating_add(1),
                }
                names.push((
                    node,
                    Name {
                        class: Class::SheetPin,
                        text,
                    },
                ));
            }
        }
        if self.checks > MAX_CHECKS {
            return Err(ReadError::Invalid(
                "the schematic has too many wires and labels on the same lines".into(),
            ));
        }
        // One piece for each set of joined places that holds a pin or a name.
        let mut pieces: HashMap<usize, usize> = HashMap::new();
        for (pin, node) in nodes {
            let piece = self.piece_of(union.root(node), index, &mut pieces);
            if let Some(piece) = self.pieces.get_mut(piece) {
                piece.pins.push(pin);
            }
        }
        for (node, name) in names {
            let piece = self.piece_of(union.root(node), index, &mut pieces);
            if let Some(piece) = self.pieces.get_mut(piece) {
                piece.names.push(name);
            }
        }
        for (node, below, text) in ports {
            let piece = self.piece_of(union.root(node), index, &mut pieces);
            self.ports.push(Port { piece, below, text });
        }
        for node in marks {
            if let Some(piece) = pieces
                .get(&union.root(node))
                .and_then(|p| self.pieces.get_mut(*p))
            {
                piece.no_connect = true;
            }
        }
        Ok(())
    }

    fn add_piece(&mut self, sheet: usize) -> usize {
        self.pieces.push(Piece {
            sheet,
            ..Piece::default()
        });
        self.union.add()
    }

    fn piece_of(&mut self, node: usize, sheet: usize, pieces: &mut HashMap<usize, usize>) -> usize {
        if let Some(piece) = pieces.get(&node) {
            return *piece;
        }
        let piece = self.add_piece(sheet);
        pieces.insert(node, piece);
        piece
    }

    /// Gives every net of every bus label a piece of its own with the label's strength, so that
    /// the nets join and name themselves like any other.
    fn split_buses(&mut self) -> Result<(), ReadError> {
        let mut total = 0usize;
        for piece in 0..self.pieces.len() {
            let first = self.buses.len();
            let Some((sheet, mut names)) =
                self.pieces.get(piece).map(|p| (p.sheet, p.names.clone()))
            else {
                continue;
            };
            // A bus with one label twice is one label.
            names.sort_by(|a, b| (a.class, &a.text).cmp(&(b.class, &b.text)));
            names.dedup_by(|a, b| a.class == b.class && a.text == b.text);
            for name in names {
                let Some(bus) = bus::parse(&name.text, &self.design.aliases) else {
                    continue;
                };
                let listed: Vec<String> = bus.nets().into_iter().map(String::from).collect();
                if listed.len() >= MAX_MEMBERS {
                    self.cut_buses = self.cut_buses.saturating_add(1);
                }
                total = total.saturating_add(listed.len());
                if total > MAX_BUS_NETS {
                    return Err(ReadError::Invalid(format!(
                        "the bus labels stand for more than {MAX_BUS_NETS} nets"
                    )));
                }
                let mut nets = Vec::with_capacity(listed.len());
                for text in listed {
                    let net = self.add_piece(sheet);
                    if let Some(piece) = self.pieces.get_mut(net) {
                        piece.names.push(Name {
                            class: name.class,
                            text,
                        });
                    }
                    nets.push(net);
                }
                self.buses.push(BusName {
                    piece,
                    class: name.class,
                    text: name.text,
                    bus,
                    nets,
                });
            }
            self.join_bus_names(first);
        }
        Ok(())
    }

    /// Joins the nets of the labels on one bus: [`Joiner::buses`] from `first` on, strongest
    /// name first.
    fn join_bus_names(&mut self, first: usize) {
        let on_bus = self.buses.get(first..).unwrap_or(&[]);
        // Vectors join by position: the 1st net of `D[4..7]` with the 1st of `X[0..3]`.
        let mut by_position: Vec<usize> = Vec::new();
        for name in on_bus {
            if matches!(name.bus, Bus::Vector(_)) {
                for (i, net) in name.nets.iter().enumerate() {
                    match by_position.get(i) {
                        Some(other) => self.union.join(*other, *net),
                        None => by_position.push(*net),
                    }
                }
            }
        }
        // Groups join by the names inside them: `U.A` of `U{A B}` with `V.A` of `V{B A}`.
        let mut groups = on_bus.iter().filter_map(|name| match &name.bus {
            Bus::Group(members) => Some((name, members)),
            Bus::Vector(_) => None,
        });
        let Some((strongest, members)) = groups.next() else {
            return;
        };
        let by_name: HashMap<&str, usize> = members
            .iter()
            .zip(&strongest.nets)
            .rev()
            .map(|(member, net)| (member.bare.as_str(), *net))
            .collect();
        for (name, members) in groups {
            for (member, net) in members.iter().zip(&name.nets) {
                let other = match by_name.get(member.bare.as_str()) {
                    Some(other) => Some(*other),
                    // Two labels: KiCad 10.0.9 joins a name the strongest group does not have
                    // with that group's first net. On a sheet pin it stays apart.
                    None if name.class != Class::SheetPin && strongest.class != Class::SheetPin => {
                        strongest.nets.first().copied()
                    }
                    None => None,
                };
                if let Some(other) = other {
                    self.union.join(other, *net);
                }
            }
        }
        // A group and a vector join by position, but only through a sheet pin; two labels do not.
        for name in on_bus {
            let through_pin = name.class == Class::SheetPin || strongest.class == Class::SheetPin;
            if matches!(name.bus, Bus::Vector(_)) && through_pin {
                for (net, other) in name.nets.iter().zip(&strongest.nets) {
                    self.union.join(*net, *other);
                }
            }
        }
    }

    /// Joins the pieces with the same name: on one sheet every label and power symbol, and over
    /// all sheets the global ones. A sheet pin does not join by its name.
    fn join_by_name(&mut self) {
        let mut on_sheet: HashMap<(usize, &str), usize> = HashMap::new();
        let mut global: HashMap<&str, usize> = HashMap::new();
        for (i, piece) in self.pieces.iter().enumerate() {
            for name in &piece.names {
                if name.class == Class::SheetPin {
                    continue;
                }
                let first = *on_sheet
                    .entry((piece.sheet, name.text.as_str()))
                    .or_insert(i);
                self.union.join(first, i);
                if name.class.is_global() {
                    let first = *global.entry(&name.text).or_insert(i);
                    self.union.join(first, i);
                }
            }
        }
    }

    /// Joins each sheet pin with the hierarchical label of its name on the sheet below, and the
    /// nets of a bus one by one.
    fn join_sheets(&mut self) {
        let mut labels: HashMap<(usize, &str), usize> = HashMap::new();
        for (i, piece) in self.pieces.iter().enumerate() {
            for name in &piece.names {
                if name.class == Class::HierarchicalLabel {
                    labels.entry((piece.sheet, name.text.as_str())).or_insert(i);
                }
            }
        }
        let mut bus_labels: HashMap<(usize, &str), &BusName> = HashMap::new();
        let mut bus_pins: HashMap<(usize, &str), &BusName> = HashMap::new();
        for name in &self.buses {
            match name.class {
                Class::HierarchicalLabel => {
                    let sheet = self.pieces.get(name.piece).map_or(0, |p| p.sheet);
                    bus_labels
                        .entry((sheet, name.text.as_str()))
                        .or_insert(name);
                }
                Class::SheetPin => {
                    bus_pins.insert((name.piece, name.text.as_str()), name);
                }
                _ => {}
            }
        }
        for port in &self.ports {
            let Some(label) = labels.get(&(port.below, port.text.as_str())) else {
                self.open_ports = self.open_ports.saturating_add(1);
                continue;
            };
            self.union.join(port.piece, *label);
            let pin = bus_pins.get(&(port.piece, port.text.as_str()));
            let label = bus_labels.get(&(port.below, port.text.as_str()));
            if let (Some(pin), Some(label)) = (pin, label) {
                for (a, b) in pin.nets.iter().zip(&label.nets) {
                    self.union.join(*a, *b);
                }
            }
        }
    }

    /// The nets with a listed pin, by name.
    fn name_nets(&mut self) -> Vec<Net> {
        let mut together: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for piece in 0..self.pieces.len() {
            together
                .entry(self.union.root(piece))
                .or_default()
                .push(piece);
        }
        let mut taken: HashMap<String, usize> = HashMap::new();
        let mut nets = Vec::new();
        for pieces in together.values() {
            let pins: Vec<&Pin> = pieces
                .iter()
                .filter_map(|p| self.pieces.get(*p))
                .flat_map(|p| &p.pins)
                .filter_map(|p| self.pins.get(*p))
                .collect();
            let mut listed: BTreeMap<(&str, &str), NetPin> = BTreeMap::new();
            for pin in pins.iter().filter(|p| p.listed) {
                let Some(placed) = self.design.placed.get(pin.placed) else {
                    continue;
                };
                for number in &pin.numbers {
                    listed
                        .entry((placed.reference.as_str(), number.as_str()))
                        .or_insert_with(|| NetPin {
                            reference: placed.reference.clone(),
                            number: number.clone(),
                            name: pin.function.clone(),
                            kind: pin.kind.clone(),
                        });
                }
            }
            if listed.is_empty() {
                continue;
            }
            let (given, tie) = self.given_name(pieces);
            if tie {
                self.ties = self.ties.saturating_add(1);
            }
            let name = given.unwrap_or_else(|| {
                let marked = pieces
                    .iter()
                    .filter_map(|p| self.pieces.get(*p))
                    .any(|p| p.no_connect);
                pin_name(&pins, marked)
            });
            // Two nets never share a name: KiCad 10.0.9 writes `_1` behind the second one.
            let name = match taken.get(&name).copied() {
                None => name,
                Some(mut number) => {
                    self.renamed = self.renamed.saturating_add(1);
                    // The number goes up past a net that has such a name of its own.
                    let mut free = format!("{name}_{number}");
                    while taken.contains_key(&free) {
                        number = number.saturating_add(1);
                        free = format!("{name}_{number}");
                    }
                    taken.insert(name, number.saturating_add(1));
                    free
                }
            };
            taken.insert(name.clone(), 1);
            nets.push(Net {
                name,
                pins: listed.into_values().collect(),
            });
        }
        nets.sort_by(|a, b| a.name.cmp(&b.name));
        nets
    }

    /// The strongest name of a net, and whether another sheet gives a global one just as strong.
    ///
    /// Global names come before all others. Among them the sheet nearest to the first one wins,
    /// then a label over a power symbol, and that over a hidden pin. Among the others the kind
    /// comes first (local power, label, hierarchical label, sheet pin) and then the nearest
    /// sheet. The rest is alphabetical, by the whole name with its sheet.
    fn given_name(&self, pieces: &[usize]) -> (Option<String>, bool) {
        let mut best: Option<((bool, usize, usize, String), usize)> = None;
        let mut tie = false;
        for piece in pieces.iter().filter_map(|p| self.pieces.get(*p)) {
            let Some(sheet) = self.design.sheets.get(piece.sheet) else {
                continue;
            };
            for name in &piece.names {
                let kind = name.class as usize;
                let rank = if name.class.is_global() {
                    (false, sheet.depth, kind, name.text.clone())
                } else {
                    let full = format!("{}{}", sheet.net_prefix, name.text);
                    (true, kind, sheet.depth, full)
                };
                if let Some((other, on)) = &best {
                    // KiCad 10.0.9 itself names such a net now one way and now the other.
                    let rival = !rank.0 && !other.0 && rank.1 == other.1;
                    if rival && *on != piece.sheet && rank.3 != other.3 {
                        tie = true;
                    } else if (rank.0, rank.1) < (other.0, other.1) {
                        tie = false;
                    }
                }
                if best.as_ref().is_none_or(|(other, _)| rank < *other) {
                    best = Some((rank, piece.sheet));
                }
            }
        }
        (best.map(|((_, _, _, name), _)| name), tie)
    }

    fn report(&self, notes: &mut Vec<Note>) {
        let mut say = |count: usize, severity: Severity, message: &str| {
            if count > 0 {
                notes.push(Note {
                    severity,
                    message: format!("{count} {message}"),
                });
            }
        };
        say(
            self.open_ports,
            Severity::Warning,
            "sheet pins have no hierarchical label of their name on the sheet below; nothing is \
             connected through them",
        );
        say(
            self.cut_buses,
            Severity::Dropped,
            "bus labels stand for 1024 nets or more; the nets after the first 1024 are omitted",
        );
        say(
            self.ties,
            Severity::Warning,
            "nets have two equally strong global names on different sheets; KiCad may show the \
             other one",
        );
        say(
            self.renamed,
            Severity::Info,
            "nets have the name of another net and got a number behind it; KiCad may number them \
             the other way around",
        );
    }
}

/// A pin's name as net names show it.
fn pin_text(name: &str) -> String {
    if name.is_empty() {
        return String::new();
    }
    net_text(&name.replace(' ', "_"))
}

/// The name of a net that no label or power symbol names: after one of its pins.
///
/// A net with one pin, or with a no-connect mark, is `unconnected-(U1-OUT-Pad1)`; any other is
/// `Net-(U1-OUT)`. `-Pad1` stands for a pin without a name, or behind a name that the unit has
/// on several pins. A name without `-Pad` is taken before one with it, and then the first in
/// the alphabet, so `U1-OUT` comes before `R1-Pad1`, and `R10` before `R9`.
fn pin_name(pins: &[&Pin], marked: bool) -> String {
    let alone = marked || pins.len() == 1;
    let usable = pins.iter().filter(|p| p.may_name);
    let name_of = |pin: &Pin| {
        let number = pin.numbers.first().map_or("", String::as_str);
        let named = !pin.name.is_empty() && pin.name != number;
        let with_pad = alone || !named || pin.name_repeats;
        let mut text = pin.owner.clone();
        if named {
            text.push('-');
            text.push_str(&pin.name);
        }
        if with_pad {
            text.push_str("-Pad");
            text.push_str(number);
        }
        (with_pad, text)
    };
    let best = usable
        .map(|p| name_of(p))
        .min()
        .or_else(|| pins.iter().map(|p| name_of(p)).min());
    let text = best.map(|(_, text)| text).unwrap_or_default();
    if alone {
        format!("unconnected-({text})")
    } else {
        format!("Net-({text})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(ax: i64, ay: i64, bx: i64, by: i64) -> Line {
        Line {
            a: Point { x: ax, y: ay },
            b: Point { x: bx, y: by },
        }
    }

    #[test]
    fn a_place_is_on_a_line_or_not() {
        let slanted = line(0, 0, 10, 20);
        assert!(is_on(&slanted, Point { x: 5, y: 10 }));
        assert!(is_on(&slanted, Point { x: 10, y: 20 }));
        assert!(!is_on(&slanted, Point { x: 5, y: 11 }));
        assert!(!is_on(&slanted, Point { x: 11, y: 22 }));
        assert!(is_on(&line(3, 3, 3, 3), Point { x: 3, y: 3 }));
        let far = i64::MAX / 4;
        assert!(!is_on(&line(-far, -far, far, far), Point { x: 1, y: 0 }));
    }

    #[test]
    fn sets_join() {
        let mut union = Union::default();
        let items: Vec<usize> = (0..6).map(|_| union.add()).collect();
        union.join(items[4], items[5]);
        union.join(items[1], items[4]);
        assert_eq!(union.root(items[5]), items[1]);
        assert_eq!(union.root(items[0]), items[0]);
    }
}
