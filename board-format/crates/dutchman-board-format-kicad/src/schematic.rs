//! Deterministic KiCad 10 schematic output for one sheet.
//!
//! We work in KiCad's own grid of 0.0001 mm, so that points that meet in the file meet exactly.
//! Before returning bytes we work out what KiCad would connect from the drawing, by the rules we
//! observed when running it, and compare that with the pin list of every net.
use std::collections::{BTreeMap, BTreeSet};

use dutchman_board_core::{Budget, Note, Refusal, RefusalKind, Severity, Stage, WorkMeter};
use dutchman_board_model::{
    check, Document, Point, Schematic, Sheet, Symbol, SymbolOccurrence, SymbolPin,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{meaningful, quoted, refuse, Encoded};

const GRID_PER_MM: f64 = 10_000.0;
/// The height of the A4 page we declare. Its lower left corner is the neutral origin.
const PAGE_HEIGHT: i64 = 2_100_000;
/// The neutral coordinate limit. KiCad lost a connection we tried at twice this distance.
const GRID_LIMIT: i64 = 1_000_000_000;
/// How far reference and value texts stand from the symbol origin: a drawing choice.
const TEXT_OFFSET: i64 = 25_400;
/// KiCad attaches a label that is at most this far from a wire, in grid steps.
const LABEL_REACH: i128 = 1;
/// Beyond this distance it never did. In between, it depends on the slope of the wire.
const LABEL_REACH_LIMIT: i128 = 3;

/// A point in grid steps, Y up.
type At = (i64, i64);

fn grid(v: f64) -> i64 {
    (v * GRID_PER_MM).round() as i64
}

fn number(v: i64) -> String {
    let sign = if v < 0 { "-" } else { "" };
    let (whole, part) = (v.unsigned_abs() / 10_000, v.unsigned_abs() % 10_000);
    if part == 0 {
        return format!("{sign}{whole}");
    }
    let text = format!("{sign}{whole}.{part:04}");
    text.trim_end_matches('0').to_string()
}

/// A sheet point in file coordinates, Y down from the top of the page.
fn on_page((x, y): At) -> String {
    format!("{} {}", number(x), number(PAGE_HEIGHT - y))
}

/// The number of quarter turns, 0 to 3, when the angle is a multiple of 90 degrees.
fn quarter_turns(degrees: f64) -> Option<u8> {
    let turns = (degrees / 90.0).round();
    if (degrees - 90.0 * turns).abs() > 1e-9 {
        return None;
    }
    [0_u8, 1, 2, 3]
        .into_iter()
        .find(|q| f64::from(*q) == turns.rem_euclid(4.0))
}

/// A JSON pointer to a member of `base`.
fn child(base: &str, segment: &str) -> String {
    format!("{base}/{}", segment.replace('~', "~0").replace('/', "~1"))
}

/// Text that KiCad takes literally: braces start escapes, variables, and overbars.
fn literal(text: &str) -> bool {
    !text
        .chars()
        .any(|c| c.is_control() || matches!(c, '{' | '}'))
}

/// Text that also starts no bus or pin range, which KiCad writes in brackets.
fn literal_name(text: &str) -> bool {
    !text.is_empty() && literal(text) && !text.contains(['[', ']'])
}

/// The pin number, when KiCad takes it literally. KiCad changes white space in it.
fn pin_number(pin: &SymbolPin) -> Option<&str> {
    pin.number
        .as_deref()
        .filter(|n| literal_name(n) && !n.contains(char::is_whitespace))
}

/// A library symbol name: letters, digits, `_`, `-`, and `.` stay, every other byte becomes
/// `%` and two hexadecimal digits, so different IDs keep different names.
fn symbol_name(id: &str) -> String {
    let mut name = String::new();
    for byte in id.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.') {
            name.push(char::from(byte));
        } else {
            name.push_str(&format!("%{byte:02X}"));
        }
    }
    name
}

/// Something drawn that takes part in a connection.
struct Item<'a> {
    kind: Kind<'a>,
    /// Both ends of a wire segment; twice the same point for everything else.
    ends: (At, At),
    /// The schematic net ID the document gives it.
    net: Option<&'a str>,
}

enum Kind<'a> {
    Pin { occurrence: &'a str, pin: &'a str },
    Segment,
    Junction,
    Label(&'a str),
}

/// Whether `p` is within `reach` grid steps of the segment. Coordinates stay below 2^31, so
/// the squared cross product fits.
fn near(p: At, (a, b): (At, At), reach: i128) -> bool {
    let minus = |p: At, q: At| (i128::from(p.0 - q.0), i128::from(p.1 - q.1));
    let dot = |u: (i128, i128), v: (i128, i128)| u.0 * v.0 + u.1 * v.1;
    let (along, from_a, from_b) = (minus(b, a), minus(p, a), minus(p, b));
    let (t, length) = (dot(from_a, along), dot(along, along));
    if t <= 0 {
        return dot(from_a, from_a) <= reach * reach;
    }
    if t >= length {
        return dot(from_b, from_b) <= reach * reach;
    }
    let cross = along.0 * from_a.1 - along.1 * from_a.0;
    cross * cross <= reach * reach * length
}

fn root(parents: &mut [usize], mut i: usize) -> usize {
    while let Some(parent) = parents.get(i).copied().filter(|p| *p != i) {
        let next = parents.get(parent).copied().unwrap_or(parent);
        if let Some(slot) = parents.get_mut(i) {
            *slot = next;
        }
        i = next;
    }
    i
}

fn join(parents: &mut [usize], a: usize, b: usize) {
    let (a, b) = (root(parents, a), root(parents, b));
    if let Some(slot) = parents.get_mut(a.max(b)) {
        *slot = a.min(b);
    }
}

/// The group of each item, by KiCad's observed rules: ends, pins, junctions, and labels at one
/// point connect; a junction or a label connects the wires it lies on; equal labels connect.
/// Wires that cross, overlap, or pass a pin do not connect by themselves.
fn groups(items: &[Item], reach: i128, work: &mut WorkMeter) -> Result<Vec<usize>, Refusal> {
    let mut parents: Vec<usize> = (0..items.len()).collect();
    let mut points: BTreeMap<At, usize> = BTreeMap::new();
    let mut labels: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, item) in items.iter().enumerate() {
        for end in [item.ends.0, item.ends.1] {
            let first = *points.entry(end).or_insert(i);
            join(&mut parents, first, i);
        }
        let reach = match item.kind {
            Kind::Junction => 0,
            Kind::Label(text) => {
                let first = *labels.entry(text).or_insert(i);
                join(&mut parents, first, i);
                reach
            }
            _ => continue,
        };
        work.spend(items.len() as u64)?;
        for (k, wire) in items.iter().enumerate() {
            if matches!(wire.kind, Kind::Segment) && near(item.ends.0, wire.ends, reach) {
                join(&mut parents, i, k);
            }
        }
    }
    Ok((0..items.len()).map(|i| root(&mut parents, i)).collect())
}

struct Writer<'a> {
    /// The IDs every derived UUID starts from.
    scope: [&'a str; 2],
    output: String,
    notes: Vec<Note>,
    items: Vec<Item<'a>>,
    /// The net ID of each listed pin, by occurrence and pin.
    pin_nets: BTreeMap<(&'a str, &'a str), &'a str>,
}

impl<'a> Writer<'a> {
    fn dropped(&mut self, path: &str, message: &str) {
        self.notes
            .push(Note::new("target.feature_dropped", Stage::Encode, message).with_path(path));
    }

    /// Reports every nonempty field of an object except those named, which we handle.
    fn others<T: Serialize>(
        &mut self,
        object: &T,
        path: &str,
        handled: &[&str],
    ) -> Result<(), Refusal> {
        let value = serde_json::to_value(object)
            .map_err(|_| refuse("Cannot inspect a schematic object"))?;
        for (key, field) in value.as_object().into_iter().flatten() {
            if !handled.contains(&key.as_str()) && meaningful(field) {
                self.dropped(
                    &child(path, key),
                    "Outside the KiCad schematic writer envelope",
                );
            }
        }
        Ok(())
    }

    /// Rounds a point to KiCad's grid and reports a change.
    fn point(&mut self, p: Point, path: &str) -> At {
        let at = (grid(p.x), grid(p.y));
        let moved = |v: f64, steps: i64| (v - steps as f64 / GRID_PER_MM).abs() > 1e-9;
        if moved(p.x, at.0) || moved(p.y, at.1) {
            let mut note = Note::new(
                "numeric.quantized",
                Stage::Encode,
                "KiCad stores schematic coordinates in steps of 0.0001 mm",
            )
            .with_path(path);
            note.method = Some("round to 0.0001 mm".to_string());
            note.error_bound = Some(0.000_05);
            self.notes.push(note);
        }
        at
    }

    /// A UUID (version 8, RFC 9562) from the SHA-256 of the project, schematic, and object IDs.
    /// Each part carries its length, so no two lists of IDs give the same input.
    fn uuid(&self, parts: &[&str]) -> String {
        let mut hash = Sha256::new();
        for part in self.scope.iter().chain(parts) {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part.as_bytes());
        }
        let mut text = String::new();
        for (i, byte) in hash.finalize().iter().take(16).enumerate() {
            let byte = match i {
                6 => (byte & 0x0f) | 0x80,
                8 => (byte & 0x3f) | 0x80,
                _ => *byte,
            };
            if matches!(i, 4 | 6 | 8 | 10) {
                text.push('-');
            }
            text.push_str(&format!("{byte:02x}"));
        }
        text
    }

    fn symbol(&mut self, id: &str, symbol: &Symbol, path: &str) -> Result<(), Refusal> {
        self.others(symbol, path, &["pins"])?;
        let name = symbol_name(id);
        self.output.push_str(&format!(
            "(symbol \"neutral:{name}\" (in_bom yes) (on_board yes)\n\
             (property \"Reference\" \"U\" (at 0 0 0))\n\
             (property \"Value\" \"\" (at 0 0 0))\n\
             (symbol \"{name}_1_1\"\n"
        ));
        let mut numbers = BTreeSet::new();
        for (pin_id, pin) in &symbol.pins {
            let path = child(&child(path, "pins"), pin_id);
            self.others(pin, &path, &["name", "number", "position"])?;
            let (x, y) = self.point(pin.position, &child(&path, "position"));
            let mut name = pin.name.as_deref().unwrap_or_default();
            if !literal(name) {
                self.dropped(
                    &child(&path, "name"),
                    "KiCad would not take this pin name literally",
                );
                name = "";
            }
            let loss = match pin_number(pin) {
                None if pin.number.is_none() => Some("The pin number is not known"),
                None => Some("KiCad would not take this pin number literally"),
                Some(n) if !numbers.insert(n) => {
                    Some("KiCad cannot tell this pin from another one with the same number")
                }
                Some(_) => None,
            };
            if let Some(message) = loss {
                self.dropped(&child(&path, "number"), message);
            }
            // The neutral model has no electrical type, which KiCad calls unspecified.
            self.output.push_str(&format!(
                "(pin unspecified line (at {} {} 0) (length 0) (name {}) (number {}))\n",
                number(x),
                number(y),
                quoted(name),
                quoted(pin_number(pin).unwrap_or_default())
            ));
        }
        self.output.push_str("))\n");
        Ok(())
    }

    fn drawing(&mut self, sheet: &'a Sheet, path: &str) -> Result<(), Refusal> {
        for (id, junction) in &sheet.junctions {
            let path = child(&child(path, "junctions"), id);
            self.others(junction, &path, &["position", "net"])?;
            let at = self.point(junction.position, &child(&path, "position"));
            self.items.push(Item {
                kind: Kind::Junction,
                ends: (at, at),
                net: junction.net.as_deref(),
            });
            let line = format!(
                "(junction (at {}) (diameter 0) (uuid \"{}\"))\n",
                on_page(at),
                self.uuid(&["junction", id])
            );
            self.output.push_str(&line);
        }
        for (id, wire) in &sheet.wires {
            let path = child(&child(path, "wires"), id);
            self.others(wire, &path, &["points", "net"])?;
            let mut last = None;
            for (i, point) in wire.points.iter().enumerate() {
                let at = self.point(*point, &format!("{path}/points/{i}"));
                // Points that round to one grid point need no segment between them.
                let Some(start) = last.replace(at).filter(|start| *start != at) else {
                    continue;
                };
                self.items.push(Item {
                    kind: Kind::Segment,
                    ends: (start, at),
                    net: wire.net.as_deref(),
                });
                let line = format!(
                    "(wire (pts (xy {}) (xy {})) (stroke (width 0) (type default)) (uuid \"{}\"))\n",
                    on_page(start),
                    on_page(at),
                    self.uuid(&["wire", id, &i.to_string()])
                );
                self.output.push_str(&line);
            }
        }
        for (id, label) in &sheet.labels {
            let path = child(&child(path, "labels"), id);
            if !literal_name(&label.text) {
                self.dropped(&path, "KiCad would not take this label text literally");
                continue;
            }
            self.others(label, &path, &["text", "position", "rotation", "net"])?;
            let at = self.point(label.position, &child(&path, "position"));
            let turns = quarter_turns(label.rotation).unwrap_or_else(|| {
                self.dropped(
                    &child(&path, "rotation"),
                    "KiCad turns labels in steps of 90 degrees",
                );
                0
            });
            self.items.push(Item {
                kind: Kind::Label(&label.text),
                ends: (at, at),
                net: label.net.as_deref(),
            });
            let line = format!(
                "(label {} (at {} {}) (effects (font (size 1.27 1.27)) (justify {} bottom)) (uuid \"{}\"))\n",
                quoted(&label.text),
                on_page(at),
                u16::from(turns) * 90,
                if turns < 2 { "left" } else { "right" },
                self.uuid(&["label", id])
            );
            self.output.push_str(&line);
        }
        Ok(())
    }

    fn occurrence(
        &mut self,
        id: &'a str,
        o: &'a SymbolOccurrence,
        symbol: &'a Symbol,
        path: &str,
        references: &mut BTreeSet<&'a str>,
    ) -> Result<(), Refusal> {
        let Some(turns) = quarter_turns(o.placement.rotation) else {
            self.dropped(path, "KiCad turns symbols in steps of 90 degrees");
            return Ok(());
        };
        let mirrored = o.placement.mirror == Some(true);
        let origin = self.point(
            o.placement.position,
            &child(&child(path, "placement"), "position"),
        );
        let mut pins = Vec::new();
        for (pin_id, pin) in &symbol.pins {
            let (x, y) = (grid(pin.position.x), grid(pin.position.y));
            let x = if mirrored { -x } else { x };
            let (x, y) = match turns {
                0 => (x, y),
                1 => (-y, x),
                2 => (-x, -y),
                _ => (y, -x),
            };
            let at = (origin.0 + x, origin.1 + y);
            if at.0.abs() > GRID_LIMIT || at.1.abs() > GRID_LIMIT {
                self.dropped(path, "A pin of this symbol lies outside the sheet limits");
                return Ok(());
            }
            pins.push((pin_id.as_str(), at));
        }
        self.others(o, path, &["symbol", "reference", "value", "placement"])?;
        let field = child(path, "reference");
        let mut reference = o.reference.as_str();
        if !literal(reference) {
            self.dropped(&field, "KiCad would not take this reference literally");
            reference = "";
        } else if reference.is_empty() {
            self.dropped(&field, "KiCad replaces an empty reference");
        } else if reference.starts_with('#') {
            self.dropped(
                &field,
                "KiCad leaves a symbol whose reference starts with # out of its netlist",
            );
        } else if !references.insert(reference) {
            self.dropped(
                &field,
                "KiCad cannot tell this symbol from another one with the same reference",
            );
        }
        // KiCad turns first and mirrors last. The neutral order is the other way around, so a
        // mirrored symbol turns in the other direction.
        let turns = if mirrored { (4 - turns) % 4 } else { turns };
        let line = format!(
            "(symbol (lib_id \"neutral:{}\") (at {} {}){} (unit 1) (in_bom yes) (on_board yes) (uuid \"{}\")\n",
            symbol_name(&o.symbol),
            on_page(origin),
            u16::from(turns) * 90,
            if mirrored { " (mirror y)" } else { "" },
            self.uuid(&["symbol", id])
        );
        self.output.push_str(&line);
        self.output.push_str(&format!(
            "(property \"Reference\" {} (at {} 0))\n",
            quoted(reference),
            on_page((origin.0, origin.1 + TEXT_OFFSET))
        ));
        if let Some(value) = &o.value {
            if literal(value) {
                self.output.push_str(&format!(
                    "(property \"Value\" {} (at {} 0))\n",
                    quoted(value),
                    on_page((origin.0, origin.1 - TEXT_OFFSET))
                ));
            } else {
                self.dropped(
                    &child(path, "value"),
                    "KiCad would not take this value literally",
                );
            }
        }
        for (pin, at) in pins {
            let number_text = symbol
                .pins
                .get(pin)
                .and_then(pin_number)
                .unwrap_or_default();
            let line = format!(
                "(pin {} (uuid \"{}\"))\n",
                quoted(number_text),
                self.uuid(&["pin", id, pin])
            );
            self.output.push_str(&line);
            self.items.push(Item {
                kind: Kind::Pin {
                    occurrence: id,
                    pin,
                },
                ends: (at, at),
                net: self.pin_nets.get(&(id, pin)).copied(),
            });
        }
        let line = format!(
            "(instances (project \"\" (path \"/{}\" (reference {}) (unit 1)))))\n",
            self.uuid(&["sheet"]),
            quoted(reference)
        );
        self.output.push_str(&line);
        Ok(())
    }

    /// Refuses a drawing that connects more than the pin lists say, and reports each net that
    /// it connects only in part or gives another name.
    fn connections(
        &mut self,
        schematic: &Schematic,
        path: &str,
        budget: &Budget,
    ) -> Result<(), Refusal> {
        let mut work = WorkMeter::new(budget);
        let path = child(path, "nets");
        let possible = groups(&self.items, LABEL_REACH_LIMIT, &mut work)?;
        let mut nets: BTreeMap<usize, &str> = BTreeMap::new();
        for (item, group) in self.items.iter().zip(&possible) {
            if let Some(net) = item.net {
                let other = *nets.entry(*group).or_insert(net);
                if other != net {
                    return Err(shorted(format!(
                        "{path}: the drawing connects net {other:?} to net {net:?}"
                    )));
                }
            }
        }
        let mut unlisted = BTreeMap::new();
        let mut pins: BTreeMap<usize, u64> = BTreeMap::new();
        for (item, group) in self.items.iter().zip(&possible) {
            if let Kind::Pin { occurrence, pin } = item.kind {
                *pins.entry(*group).or_default() += 1;
                if item.net.is_none() {
                    unlisted.insert(*group, (occurrence, pin));
                }
            }
        }
        for (group, (occurrence, pin)) in unlisted {
            if nets.contains_key(&group) || pins.get(&group).is_some_and(|n| *n > 1) {
                return Err(shorted(format!(
                    "{path}: the drawing connects pin {pin:?} of {occurrence:?}, which no net lists"
                )));
            }
        }

        let certain = groups(&self.items, LABEL_REACH, &mut work)?;
        let mut labels: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
        let mut drawn: BTreeMap<&str, BTreeSet<usize>> = BTreeMap::new();
        let mut pin_groups: BTreeMap<&str, (usize, BTreeSet<usize>)> = BTreeMap::new();
        for (item, group) in self.items.iter().zip(&certain) {
            if let Kind::Label(text) = item.kind {
                labels.entry(*group).or_default().insert(text);
            }
            if let Some(net) = item.net {
                drawn.entry(net).or_default().insert(*group);
                if matches!(item.kind, Kind::Pin { .. }) {
                    let entry = pin_groups.entry(net).or_default();
                    entry.0 += 1;
                    entry.1.insert(*group);
                }
            }
        }
        let mut lost = Vec::new();
        for (id, net) in &schematic.nets {
            let path = child(&path, id);
            let (written, parts) = pin_groups
                .get(id.as_str())
                .map_or((0, 0), |(pins, groups)| (*pins, groups.len()));
            if written != net.pins.len() || parts > 1 {
                lost.push((
                    child(&path, "pins"),
                    "The written drawing does not connect every pin of this net",
                ));
            }
            let names: BTreeSet<&str> = drawn
                .get(id.as_str())
                .into_iter()
                .flatten()
                .filter_map(|group| labels.get(group))
                .flatten()
                .copied()
                .collect();
            if names != BTreeSet::from([net.net_name.as_str()]) {
                lost.push((
                    child(&path, "net_name"),
                    "KiCad names a net by its labels, and they do not give this name alone",
                ));
            }
        }
        for (path, message) in lost {
            self.dropped(&path, message);
        }
        Ok(())
    }
}

fn shorted(message: String) -> Refusal {
    Refusal::new(RefusalKind::Unsupported, "kicad.schematic_net", message)
}

/// Validates and stages the one sheet of the one schematic of a document as a `.kicad_sch`
/// file. Strict mode refuses any inherited or additional loss. No destination I/O is performed.
///
/// Several sheets give the refusal `kicad.schematic_sheets`. A drawing that KiCad would connect
/// beyond a net's pin list gives `kicad.schematic_net`.
pub fn encode_schematic(
    document: &Document,
    budget: &Budget,
    strict: bool,
) -> Result<Encoded, Refusal> {
    if !check(document, budget)?.findings.is_empty() {
        return Err(Refusal::new(
            RefusalKind::Invalid,
            "check.invalid",
            "Invalid neutral document",
        ));
    }
    let mut schematics = document.schematics.iter();
    let (Some((id, schematic)), None) = (schematics.next(), schematics.next()) else {
        return Err(refuse("Select exactly one schematic"));
    };
    let [sheet] = schematic.sheets.as_slice() else {
        return Err(Refusal::new(
            RefusalKind::Unsupported,
            "kicad.schematic_sheets",
            format!(
                "The schematic has {} sheets; we write exactly one",
                schematic.sheets.len()
            ),
        ));
    };
    let mut pin_nets = BTreeMap::new();
    for (net_id, net) in &schematic.nets {
        for pin in &net.pins {
            pin_nets.insert((pin.occurrence.as_str(), pin.pin.as_str()), net_id.as_str());
        }
    }
    let mut w = Writer {
        scope: [&document.project.id, id],
        output: String::new(),
        notes: Vec::new(),
        items: Vec::new(),
        pin_nets,
    };
    w.others(
        document,
        "",
        &[
            "format",
            "format_version",
            "units",
            "tolerances",
            "schematics",
            "notes",
        ],
    )?;
    let path = child("/schematics", id);
    w.others(schematic, &path, &["symbols", "sheets", "nets"])?;
    for (net_id, net) in &schematic.nets {
        let path = child(&child(&path, "nets"), net_id);
        w.others(net, &path, &["net_name", "pins"])?;
    }
    let sheet_path = child(&child(&path, "sheets"), "0");
    w.others(
        sheet,
        &sheet_path,
        &["id", "occurrences", "wires", "junctions", "labels"],
    )?;

    w.output = format!(
        "(kicad_sch (version 20260306) (generator \"neutral\") (uuid \"{}\") (paper \"A4\")\n(lib_symbols\n",
        w.uuid(&["sheet"])
    );
    for (symbol_id, symbol) in &schematic.symbols {
        let path = child(&child(&path, "symbols"), symbol_id);
        w.symbol(symbol_id, symbol, &path)?;
    }
    w.output.push_str(")\n");
    w.drawing(sheet, &sheet_path)?;
    let mut references = BTreeSet::new();
    for (occurrence_id, o) in &sheet.occurrences {
        // Validation has checked that the symbol exists.
        let Some(symbol) = schematic.symbols.get(&o.symbol) else {
            continue;
        };
        let path = child(&child(&sheet_path, "occurrences"), occurrence_id);
        w.occurrence(occurrence_id, o, symbol, &path, &mut references)?;
        budget.check(
            "max_output_bytes",
            budget.max_output_bytes,
            w.output.len() as u64,
        )?;
    }
    w.output
        .push_str("(sheet_instances (path \"/\" (page \"1\")))\n)\n");
    budget.check(
        "max_output_bytes",
        budget.max_output_bytes,
        w.output.len() as u64,
    )?;
    w.connections(schematic, &path, budget)?;
    if strict
        && w.notes
            .iter()
            .chain(&document.notes)
            .any(|n| n.severity != Severity::Info)
    {
        return Err(refuse("Strict mode refuses encode or inherited losses"));
    }
    Ok(Encoded {
        bytes: w.output.into_bytes(),
        notes: w.notes,
    })
}
