//! Eagle XML schematics (`.sch`): sheets, library symbols with pins, placed symbols, nets with
//! their wires, junctions, labels, and pins, and the library's pin-to-pad connections.
//!
//! Evidence: docs/eagle/schematic-plan.md and "Schematics" in docs/eagle/format-notes.md, which
//! also says which shapes no test file shows yet. Lengths are millimeters, Y up; angles are
//! degrees, counterclockwise. A connection is only what a net's pin list states: we never infer
//! one from lines that touch or names that match.
use super::copper::{point, rot, Attrs};
use super::*;

/// The most objects (symbols, pins, parts, wires, and so on) one schematic may hold.
const OBJECT_LIMIT: usize = 200_000;
/// The longest name or value we keep, in bytes. Names repeat on every placed symbol.
const NAME_LIMIT: usize = 1_024;
/// The most items a note lists by name.
const LISTED: usize = 20;

/// A schematic and what its reader left out.
#[derive(Debug, Clone, PartialEq)]
pub struct ReadSchematic {
    pub schematic: Schematic,
    pub notes: Vec<Note>,
}

/// One schematic. Every index below was checked against the list it points into.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Schematic {
    /// The `version` the file was saved with.
    pub version: String,
    /// Library symbols, used or not, in file order.
    pub symbols: Vec<Symbol>,
    pub device_sets: Vec<DeviceSet>,
    pub parts: Vec<Part>,
    /// In file order. A sheet has no saved name or number.
    pub sheets: Vec<Sheet>,
}

/// A library symbol.
#[derive(Debug, Clone, PartialEq)]
pub struct Symbol {
    pub name: String,
    pub pins: Vec<Pin>,
}

/// A pin of a library symbol, at the point where a wire attaches, in the symbol's own frame.
#[derive(Debug, Clone, PartialEq)]
pub struct Pin {
    pub name: String,
    pub at: Point,
}

/// A library device set: its gates, and the devices that give them a package.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceSet {
    pub name: String,
    pub gates: Vec<Gate>,
    pub devices: Vec<Device>,
}

/// One symbol of a device set. A device set with several gates is drawn as several symbols.
#[derive(Debug, Clone, PartialEq)]
pub struct Gate {
    pub name: String,
    /// Index into [`Schematic::symbols`].
    pub symbol: usize,
}

/// A device: a package for the gates of its device set.
#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    /// Often empty.
    pub name: String,
    /// `None` for a symbol that stands for nothing on the board.
    pub package: Option<String>,
    pub connects: Vec<Connect>,
}

/// A library connection from a gate's pin to a package pad.
#[derive(Debug, Clone, PartialEq)]
pub struct Connect {
    /// Index into [`DeviceSet::gates`].
    pub gate: usize,
    /// Index into the pins of the gate's symbol.
    pub pin: usize,
    /// The pad as saved.
    pub pad: String,
}

/// A part of the design. Part names are unique in a schematic.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The reference designator.
    pub name: String,
    /// `None` when the file saves none.
    pub value: Option<String>,
    /// Index into [`Schematic::device_sets`].
    pub device_set: usize,
    /// Index into [`DeviceSet::devices`].
    pub device: usize,
}

/// One sheet.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Sheet {
    pub instances: Vec<Instance>,
    /// The nets drawn on this sheet. Another sheet may hold a net of the same name.
    pub nets: Vec<Net>,
}

/// A placed symbol: one gate of a part. A gate is placed at most once.
#[derive(Debug, Clone, PartialEq)]
pub struct Instance {
    /// Index into [`Schematic::parts`].
    pub part: usize,
    /// Index into the gates of the part's device set.
    pub gate: usize,
    /// Index into [`Schematic::symbols`].
    pub symbol: usize,
    pub at: Point,
    /// The saved angle. A mirrored symbol turns by it first and is then mirrored left to right,
    /// as parts on a board are; no test file shows the order on a sheet.
    pub angle_deg: f64,
    pub mirrored: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Net {
    pub name: String,
    pub segments: Vec<NetSegment>,
}

/// One separately drawn piece of a net.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NetSegment {
    pub wires: Vec<Wire>,
    pub junctions: Vec<Point>,
    pub labels: Vec<Label>,
    pub pins: Vec<PinRef>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Wire {
    pub from: Point,
    pub to: Point,
    /// The signed sweep of a curved wire, as in the board; 0 is straight.
    pub curve_deg: f64,
}

/// A label. It saves no text of its own: it stands in the net whose name it shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub at: Point,
    pub angle_deg: f64,
    pub mirrored: bool,
}

/// A pin of a placed symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct PinRef {
    /// Index into [`Schematic::sheets`].
    pub sheet: usize,
    /// Index into [`Sheet::instances`].
    pub instance: usize,
    /// Index into the pins of the instance's symbol.
    pub pin: usize,
}

/// Whether the bytes hold an Eagle XML schematic rather than a board or a library.
pub fn is_schematic(bytes: &[u8]) -> bool {
    let mut r = Reader::from_reader(bytes);
    let mut path = Vec::new();
    for _ in 0..20_000 {
        let (name, opens) = match r.read_event() {
            Ok(Event::Start(e)) => (e.name().as_ref().to_vec(), true),
            Ok(Event::Empty(e)) => (e.name().as_ref().to_vec(), false),
            Ok(Event::End(_)) => {
                path.pop();
                continue;
            }
            Ok(Event::Eof) | Err(_) => return false,
            _ => continue,
        };
        if (path.is_empty() && name != b"eagle") || path.len() >= 64 {
            return false;
        }
        if name == b"schematic" && path == [b"eagle".to_vec(), b"drawing".to_vec()] {
            return true;
        }
        if opens {
            path.push(name);
        }
    }
    false
}

/// Reads an Eagle XML schematic. Malformed input, repeated names, and references to missing
/// library parts are errors; whatever else we do not read is counted in a note.
pub fn read(bytes: &[u8]) -> Result<ReadSchematic, ReadError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| invalid("only XML (Eagle 6+) schematics are read"))?;
    if !text
        .trim_start_matches('\u{feff}')
        .trim_start()
        .starts_with('<')
    {
        return Err(invalid("only XML (Eagle 6+) schematics are read"));
    }
    if text.contains("<!ENTITY") {
        return Err(invalid("entity declarations and DTD subsets are forbidden"));
    }
    let mut r = Reader::from_reader(bytes);
    let mut path: Vec<String> = Vec::new();
    let mut count = 0usize;
    let mut root_seen = false;
    let mut found = false;
    let mut capture = Capture::default();
    loop {
        match r.read_event().map_err(invalid)? {
            Event::Start(e) | Event::Empty(e) => {
                let end = r.buffer_position() as usize;
                let empty = bytes.get(..end).is_some_and(|b| b.ends_with(b"/>"));
                count += 1;
                if count > 2_000_000 || path.len() >= 64 {
                    return Err(invalid("XML element/depth limit exceeded"));
                }
                let name = std::str::from_utf8(e.name().as_ref())
                    .map_err(invalid)?
                    .to_string();
                let a = attributes(&e, r.decoder())?;
                if path.is_empty() {
                    if root_seen {
                        return Err(invalid("multiple XML roots"));
                    }
                    root_seen = true;
                    if name != "eagle" {
                        return Err(invalid("missing eagle root"));
                    }
                    let v = text_of(&a, "version")?;
                    if !matches!(v.split('.').next(), Some("6" | "7" | "8" | "9")) {
                        return Err(ReadError::NotYet(format!("Eagle version {v}")));
                    }
                    capture.out.version = v;
                }
                let parents: Vec<&str> = path.iter().map(String::as_str).collect();
                match parents.as_slice() {
                    ["eagle", "drawing"] if name == "schematic" => {
                        if found {
                            return Err(invalid("multiple schematics"));
                        }
                        found = true;
                        capture.unread("schematic", &a, &[]);
                    }
                    ["eagle", "drawing", "schematic", inside @ ..] => {
                        capture.element(inside, &name, &a)?;
                    }
                    _ => {}
                }
                if !empty {
                    path.push(name);
                }
            }
            Event::End(_) => {
                path.pop();
            }
            Event::Decl(e) => {
                if let Some(enc) = e.encoding() {
                    if !enc.map_err(invalid)?.eq_ignore_ascii_case(b"utf-8") {
                        return Err(invalid("only UTF-8 XML is supported"));
                    }
                }
            }
            Event::DocType(e) => {
                if e.as_ref().contains(&b'[') {
                    return Err(invalid("DTD subsets forbidden"));
                }
            }
            Event::GeneralRef(e) => {
                if !matches!(e.as_ref(), b"amp" | b"lt" | b"gt" | b"apos" | b"quot")
                    && !e.as_ref().starts_with(b"#")
                {
                    return Err(invalid("unknown XML entity"));
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !found || !path.is_empty() {
        return Err(invalid("missing schematic or incomplete XML"));
    }
    capture.finish()
}

/// A required attribute, short enough to keep.
fn text_of(a: &Attrs, key: &str) -> Result<String, ReadError> {
    optional_text(a, key)?.ok_or_else(|| invalid(format!("missing {key}")))
}
fn optional_text(a: &Attrs, key: &str) -> Result<Option<String>, ReadError> {
    match a.get(key) {
        Some(v) if v.len() > NAME_LIMIT => {
            Err(invalid(format!("{key} is longer than {NAME_LIMIT} bytes")))
        }
        v => Ok(v.cloned()),
    }
}
fn optional_num(a: &Attrs, key: &str) -> Result<f64, ReadError> {
    a.get(key).map_or(Ok(0.0), |v| num(v))
}
fn end(a: &Attrs, x: &str, y: &str) -> Result<Point, ReadError> {
    let get = |k: &str| {
        a.get(k)
            .ok_or_else(|| invalid(format!("missing {k}")))
            .and_then(|v| num(v))
    };
    Ok(Point {
        x: get(x)?,
        y: get(y)?,
    })
}
fn missing_parent() -> ReadError {
    invalid("schematic element outside its parent")
}
/// At most [`LISTED`] items as an English list, with a count of the rest.
fn listing(mut items: Vec<String>) -> String {
    let more = items.len().saturating_sub(LISTED);
    if more > 0 {
        items.truncate(LISTED);
        items.push(format!("{more} more"));
    }
    english_list(&items, Conjunction::And)
}

/// Attributes saved with a gate or a connection, resolved once every library is read.
struct SavedGate {
    set: usize,
    name: String,
    symbol: String,
}
struct SavedConnect {
    set: usize,
    device: usize,
    gate: String,
    pin: String,
    pad: String,
}
struct SavedInstance {
    sheet: usize,
    part: String,
    gate: String,
    at: Point,
    angle_deg: f64,
    mirrored: bool,
}
struct SavedPinRef {
    sheet: usize,
    net: usize,
    segment: usize,
    part: String,
    gate: String,
    pin: String,
}

#[derive(Default)]
struct Capture {
    out: Schematic,
    objects: usize,
    /// Library index by its name and URN.
    libraries: BTreeMap<String, usize>,
    library: usize,
    /// By library index and name.
    symbols: BTreeMap<(usize, String), usize>,
    /// By symbol index and name.
    pins: BTreeMap<(usize, String), usize>,
    /// By library index and name.
    sets: BTreeMap<(usize, String), usize>,
    /// The library of each device set.
    set_library: Vec<usize>,
    /// By device set index and name.
    devices: BTreeMap<(usize, String), usize>,
    gates: Vec<SavedGate>,
    connects: Vec<SavedConnect>,
    parts: Vec<Attrs>,
    instances: Vec<SavedInstance>,
    pin_refs: Vec<SavedPinRef>,
    // What we leave out, counted.
    buses: Vec<String>,
    bus_pieces: usize,
    attributes: usize,
    text_positions: usize,
    detached: usize,
    symbol_graphics: usize,
    packages: usize,
    gate_offsets: usize,
    unreadable: BTreeMap<&'static str, usize>,
    /// Attributes of elements we read, as "attribute of element".
    details: BTreeMap<String, usize>,
    /// Elements we do not read, by tag.
    others: BTreeMap<String, usize>,
}

impl Capture {
    /// Counts the attributes of `tag` that are not in `read`.
    fn unread(&mut self, tag: &str, a: &Attrs, read: &[&str]) {
        for key in a.keys().filter(|k| !read.contains(&k.as_str())) {
            *self.details.entry(format!("{key} of {tag}")).or_default() += 1;
        }
    }

    fn segment(&mut self) -> Result<&mut NetSegment, ReadError> {
        self.out
            .sheets
            .last_mut()
            .and_then(|s| s.nets.last_mut())
            .and_then(|n| n.segments.last_mut())
            .ok_or_else(missing_parent)
    }

    /// One element inside `schematic`; `path` holds its parents from there.
    fn element(&mut self, path: &[&str], tag: &str, a: &Attrs) -> Result<(), ReadError> {
        const SYMBOL: [&str; 4] = ["libraries", "library", "symbols", "symbol"];
        // Elements we only count take up no room.
        let kept = match path {
            ["libraries", "library", "packages", ..] => false,
            p if p == SYMBOL => tag == "pin",
            _ => matches!(
                tag,
                "library"
                    | "symbol"
                    | "deviceset"
                    | "gate"
                    | "device"
                    | "connect"
                    | "part"
                    | "sheet"
                    | "instance"
                    | "bus"
                    | "net"
                    | "segment"
                    | "wire"
                    | "junction"
                    | "label"
                    | "pinref"
            ),
        };
        if kept {
            self.objects += 1;
            if self.objects > OBJECT_LIMIT {
                return Err(invalid("schematic object limit exceeded"));
            }
        }
        match (path, tag) {
            (["libraries"], "library") => {
                text_of(a, "name")?;
                self.library = self.libraries.len();
                let key = library_key(a, "name", "urn");
                if self.libraries.insert(key, self.library).is_some() {
                    return Err(invalid("duplicate library"));
                }
                self.unread(tag, a, &["name", "urn"]);
            }
            (["libraries", "library", "symbols"], "symbol") => {
                let name = text_of(a, "name")?;
                let key = (self.library, name.clone());
                if self.symbols.insert(key, self.out.symbols.len()).is_some() {
                    return Err(invalid(format!("duplicate symbol {name}")));
                }
                self.out.symbols.push(Symbol {
                    name,
                    pins: Vec::new(),
                });
                self.unread(tag, a, &["name"]);
            }
            (p, "pin") if p == SYMBOL => {
                let name = text_of(a, "name")?;
                let at = point(a)?;
                let index = self.out.symbols.len().saturating_sub(1);
                let symbol = self.out.symbols.last_mut().ok_or_else(missing_parent)?;
                if self
                    .pins
                    .insert((index, name.clone()), symbol.pins.len())
                    .is_some()
                {
                    return Err(invalid(format!("duplicate pin {name} in {}", symbol.name)));
                }
                symbol.pins.push(Pin { name, at });
                self.unread(tag, a, &["name", "x", "y"]);
            }
            ([p @ .., _], "vertex") if p == SYMBOL => {}
            (p, _) if p == SYMBOL => self.symbol_graphics += 1,
            (["libraries", "library", "packages"], "package") => self.packages += 1,
            // The board's own packages are the ones that count; its reader reads those.
            (["libraries", "library", "packages", "package", ..], _) => {}
            (["libraries", "library", "devicesets"], "deviceset") => {
                let name = text_of(a, "name")?;
                let key = (self.library, name.clone());
                if self.sets.insert(key, self.out.device_sets.len()).is_some() {
                    return Err(invalid(format!("duplicate device set {name}")));
                }
                self.set_library.push(self.library);
                self.out.device_sets.push(DeviceSet {
                    name,
                    gates: Vec::new(),
                    devices: Vec::new(),
                });
                self.unread(tag, a, &["name"]);
            }
            (["libraries", "library", "devicesets", "deviceset", "gates"], "gate") => {
                let at = point(a)?;
                if at.x != 0.0 || at.y != 0.0 {
                    self.gate_offsets += 1;
                }
                self.gates.push(SavedGate {
                    set: self.out.device_sets.len().saturating_sub(1),
                    name: text_of(a, "name")?,
                    symbol: text_of(a, "symbol")?,
                });
                self.unread(tag, a, &["name", "symbol", "x", "y"]);
            }
            (["libraries", "library", "devicesets", "deviceset", "devices"], "device") => {
                let name = text_of(a, "name")?;
                let index = self.out.device_sets.len().saturating_sub(1);
                let set = self.out.device_sets.last_mut().ok_or_else(missing_parent)?;
                if self
                    .devices
                    .insert((index, name.clone()), set.devices.len())
                    .is_some()
                {
                    return Err(invalid(format!("duplicate device in {}", set.name)));
                }
                set.devices.push(Device {
                    name,
                    package: optional_text(a, "package")?.filter(|p| !p.is_empty()),
                    connects: Vec::new(),
                });
                self.unread(tag, a, &["name", "package"]);
            }
            (
                ["libraries", "library", "devicesets", "deviceset", "devices", "device", "connects"],
                "connect",
            ) => {
                let set = self.out.device_sets.last().ok_or_else(missing_parent)?;
                self.connects.push(SavedConnect {
                    device: set.devices.len().saturating_sub(1),
                    set: self.out.device_sets.len().saturating_sub(1),
                    gate: text_of(a, "gate")?,
                    pin: text_of(a, "pin")?,
                    pad: text_of(a, "pad")?,
                });
                self.unread(tag, a, &["gate", "pin", "pad"]);
            }
            (["parts"], "part") => {
                self.parts.push(a.clone());
                self.unread(
                    tag,
                    a,
                    &[
                        "name",
                        "library",
                        "library_urn",
                        "deviceset",
                        "device",
                        "value",
                    ],
                );
            }
            (["sheets"], "sheet") => {
                self.out.sheets.push(Sheet::default());
                self.unread(tag, a, &[]);
            }
            (["sheets", "sheet", "instances"], "instance") => {
                let (mirrored, angle_deg) = rot(a)?;
                self.instances.push(SavedInstance {
                    sheet: self.out.sheets.len().saturating_sub(1),
                    part: text_of(a, "part")?,
                    gate: text_of(a, "gate")?,
                    at: point(a)?,
                    angle_deg,
                    mirrored,
                });
                if a.get("smashed").is_some_and(|v| v == "yes") {
                    self.detached += 1;
                }
                self.unread(tag, a, &["part", "gate", "x", "y", "rot", "smashed"]);
            }
            (["sheets", "sheet", "instances", "instance"], "attribute") if a.contains_key("x") => {
                self.text_positions += 1;
            }
            (_, "attribute") => self.attributes += 1,
            (["sheets", "sheet", "busses"], "bus") => self.buses.push(text_of(a, "name")?),
            (["sheets", "sheet", "busses", "bus"], "segment") => {}
            (["sheets", "sheet", "busses", "bus", ..], _) => self.bus_pieces += 1,
            (["sheets", "sheet", "nets"], "net") => {
                let net = Net {
                    name: text_of(a, "name")?,
                    segments: Vec::new(),
                };
                let sheet = self.out.sheets.last_mut().ok_or_else(missing_parent)?;
                sheet.nets.push(net);
                self.unread(tag, a, &["name"]);
            }
            (["sheets", "sheet", "nets", "net"], "segment") => {
                self.out
                    .sheets
                    .last_mut()
                    .and_then(|s| s.nets.last_mut())
                    .ok_or_else(missing_parent)?
                    .segments
                    .push(NetSegment::default());
                self.unread(tag, a, &[]);
            }
            (["sheets", "sheet", "nets", "net", "segment"], "wire") => {
                let wire = Wire {
                    from: end(a, "x1", "y1")?,
                    to: end(a, "x2", "y2")?,
                    curve_deg: optional_num(a, "curve")?,
                };
                self.segment()?.wires.push(wire);
                self.unread(tag, a, &["x1", "y1", "x2", "y2", "curve"]);
            }
            // No test file holds the next three, so one of another shape is counted, not refused.
            (["sheets", "sheet", "nets", "net", "segment"], "junction") => match point(a) {
                Ok(at) => {
                    self.segment()?.junctions.push(at);
                    self.unread(tag, a, &["x", "y"]);
                }
                Err(_) => *self.unreadable.entry("junctions").or_default() += 1,
            },
            (["sheets", "sheet", "nets", "net", "segment"], "label") => {
                match point(a).and_then(|at| Ok((at, rot(a)?))) {
                    Ok((at, (mirrored, angle_deg))) => {
                        self.segment()?.labels.push(Label {
                            at,
                            angle_deg,
                            mirrored,
                        });
                        self.unread(tag, a, &["x", "y", "rot"]);
                    }
                    Err(_) => *self.unreadable.entry("labels").or_default() += 1,
                }
            }
            (["sheets", "sheet", "nets", "net", "segment"], "pinref") => {
                let names = (|| {
                    Ok::<_, ReadError>((
                        text_of(a, "part")?,
                        text_of(a, "gate")?,
                        text_of(a, "pin")?,
                    ))
                })();
                match names {
                    Ok((part, gate, pin)) => {
                        let sheet = self.out.sheets.last().ok_or_else(missing_parent)?;
                        let net = sheet.nets.last().ok_or_else(missing_parent)?;
                        self.pin_refs.push(SavedPinRef {
                            segment: net.segments.len().saturating_sub(1),
                            net: sheet.nets.len().saturating_sub(1),
                            sheet: self.out.sheets.len().saturating_sub(1),
                            part,
                            gate,
                            pin,
                        });
                        self.unread(tag, a, &["part", "gate", "pin"]);
                    }
                    Err(_) => *self.unreadable.entry("net pins").or_default() += 1,
                }
            }
            // Containers carry no design data of their own; their children are counted.
            (
                ["libraries", "library", "devicesets", "deviceset", "devices", "device", "technologies"],
                "technology",
            ) if a.get("name").is_none_or(String::is_empty) => {}
            (
                _,
                "libraries" | "packages" | "symbols" | "devicesets" | "gates" | "devices"
                | "connects" | "technologies" | "attributes" | "variantdefs" | "classes" | "parts"
                | "sheets" | "plain" | "instances" | "busses" | "nets",
            ) => {}
            _ => *self.others.entry(tag.into()).or_default() += 1,
        }
        Ok(())
    }

    /// Resolves the names the file refers by, and writes the notes.
    fn finish(self) -> Result<ReadSchematic, ReadError> {
        let Capture {
            mut out,
            libraries,
            symbols,
            pins,
            sets,
            set_library,
            devices,
            ..
        } = self;
        let mut notes = Vec::new();
        let mut gates: BTreeMap<(usize, String), usize> = BTreeMap::new();
        for g in self.gates {
            let symbol = set_library
                .get(g.set)
                .and_then(|library| symbols.get(&(*library, g.symbol.clone())))
                .ok_or_else(|| invalid(format!("missing symbol {}", g.symbol)))?;
            let set = out.device_sets.get_mut(g.set).ok_or_else(missing_parent)?;
            if gates
                .insert((g.set, g.name.clone()), set.gates.len())
                .is_some()
            {
                return Err(invalid(format!(
                    "duplicate gate {} in {}",
                    g.name, set.name
                )));
            }
            set.gates.push(Gate {
                name: g.name,
                symbol: *symbol,
            });
        }
        let mut loose_connects = 0usize;
        for c in self.connects {
            let set = out.device_sets.get_mut(c.set).ok_or_else(missing_parent)?;
            let found = gates.get(&(c.set, c.gate)).and_then(|gate| {
                let symbol = set.gates.get(*gate)?.symbol;
                Some((*gate, *pins.get(&(symbol, c.pin))?))
            });
            let Some((gate, pin)) = found else {
                loose_connects += 1;
                continue;
            };
            let device = set.devices.get_mut(c.device).ok_or_else(missing_parent)?;
            device.connects.push(Connect {
                gate,
                pin,
                pad: c.pad,
            });
        }
        let mut part_index: BTreeMap<String, usize> = BTreeMap::new();
        for a in self.parts {
            let name = text_of(&a, "name")?;
            text_of(&a, "library")?;
            let device_set = libraries
                .get(&library_key(&a, "library", "library_urn"))
                .and_then(|library| {
                    let set = a.get("deviceset")?.clone();
                    sets.get(&(*library, set)).copied()
                })
                .ok_or_else(|| invalid(format!("{name}: missing library or device set")))?;
            let device = *devices
                .get(&(device_set, text_of(&a, "device")?))
                .ok_or_else(|| invalid(format!("{name}: missing device")))?;
            if part_index.insert(name.clone(), out.parts.len()).is_some() {
                return Err(invalid(format!("duplicate part {name}")));
            }
            out.parts.push(Part {
                name,
                value: optional_text(&a, "value")?,
                device_set,
                device,
            });
        }
        // Sheet, instance, and symbol by part and gate.
        let mut placed: BTreeMap<(usize, usize), (usize, usize, usize)> = BTreeMap::new();
        for i in self.instances {
            let part = *part_index
                .get(&i.part)
                .ok_or_else(|| invalid(format!("placed symbol of missing part {}", i.part)))?;
            let set = out
                .parts
                .get(part)
                .map(|p| p.device_set)
                .ok_or_else(missing_parent)?;
            let missing_gate = || invalid(format!("{}: missing gate {}", i.part, i.gate));
            let gate = *gates.get(&(set, i.gate.clone())).ok_or_else(missing_gate)?;
            let symbol = out
                .device_sets
                .get(set)
                .and_then(|s| s.gates.get(gate))
                .map(|g| g.symbol)
                .ok_or_else(missing_gate)?;
            let sheet = out.sheets.get_mut(i.sheet).ok_or_else(missing_parent)?;
            let place = (i.sheet, sheet.instances.len(), symbol);
            if placed.insert((part, gate), place).is_some() {
                return Err(invalid(format!("{}: gate {} placed twice", i.part, i.gate)));
            }
            sheet.instances.push(Instance {
                part,
                gate,
                symbol,
                at: i.at,
                angle_deg: i.angle_deg,
                mirrored: i.mirrored,
            });
        }
        let mut loose_pins = 0usize;
        for p in self.pin_refs {
            let found = part_index.get(&p.part).and_then(|part| {
                let set = out.parts.get(*part)?.device_set;
                let gate = gates.get(&(set, p.gate))?;
                let (sheet, instance, symbol) = *placed.get(&(*part, *gate))?;
                Some(PinRef {
                    sheet,
                    instance,
                    pin: *pins.get(&(symbol, p.pin))?,
                })
            });
            match found {
                Some(pin) => out
                    .sheets
                    .get_mut(p.sheet)
                    .and_then(|s| s.nets.get_mut(p.net))
                    .and_then(|n| n.segments.get_mut(p.segment))
                    .ok_or_else(missing_parent)?
                    .pins
                    .push(pin),
                None => loose_pins += 1,
            }
        }

        let mut drop = |count: usize, message: String| {
            if count > 0 {
                note(&mut notes, Severity::Dropped, message);
            }
        };
        let buses = self.buses.len();
        drop(
            buses,
            format!(
                "{buses} buses omitted ({}), with {} drawn pieces; we take no connection from a bus",
                listing(self.buses),
                self.bus_pieces
            ),
        );
        drop(
            self.attributes,
            format!(
                "{} attributes of parts, devices, and the schematic omitted",
                self.attributes
            ),
        );
        drop(
            self.text_positions.max(self.detached),
            format!(
                "Text placement omitted: {} saved positions of names, values, or attributes; {} symbols have texts moved on their own",
                self.text_positions, self.detached
            ),
        );
        drop(
            self.symbol_graphics,
            format!(
                "{} lines, shapes, and texts of library symbols omitted",
                self.symbol_graphics
            ),
        );
        drop(
            self.packages,
            format!(
                "{} library packages omitted; the board file holds the ones it uses",
                self.packages
            ),
        );
        drop(
            self.gate_offsets,
            format!(
                "{} library gates have an offset of their own, which we do not apply",
                self.gate_offsets
            ),
        );
        drop(
            loose_connects,
            format!("{loose_connects} library connections name a missing gate or pin; omitted"),
        );
        drop(
            loose_pins,
            format!(
                "{loose_pins} net pins name no placed symbol's pin; those connections are lost"
            ),
        );
        for (what, count) in self.unreadable {
            drop(
                count,
                format!("{count} {what} with an unreadable shape omitted"),
            );
        }
        let counted = |counts: BTreeMap<String, usize>| {
            listing(
                counts
                    .into_iter()
                    .map(|(what, n)| format!("{n} {what}"))
                    .collect(),
            )
        };
        drop(
            self.details.len(),
            format!("Saved details not read: {}", counted(self.details)),
        );
        drop(
            self.others.len(),
            format!("Elements not read: {}", counted(self.others)),
        );
        Ok(ReadSchematic {
            schematic: out,
            notes,
        })
    }
}
