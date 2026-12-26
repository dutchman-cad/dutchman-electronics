//! One `.kicad_sch` file: from its text to a [`SheetFile`].
//!
//! The tokens come from two published pages of KiCad's developer documentation:
//! <https://dev-docs.kicad.org/en/file-formats/sexpr-schematic/> ("schematic page" below) and
//! <https://dev-docs.kicad.org/en/file-formats/sexpr-intro/> ("syntax page"). What they do not
//! say is marked "KiCad 10.0.9 saves it" (seen in a file of ours that KiCad saved again) or
//! "KiCad 10.0.9 reads it" (its netlist changes with it).

use std::collections::BTreeMap;

use board_model::{Note, ReadError, Severity, MAX_INPUT_BYTES};
use kicad_sexpr::{limit_numbers, parse, Node};

use crate::model::{
    field, Field, Label, LabelKind, LibPin, LibSymbol, Line, Mirror, Point, PowerScope, SheetFile,
    SheetInstance, SheetPin, SheetSymbol, Symbol, SymbolInstance, Text, TitleBlock,
};

/// The oldest and newest version headers we read. The schematic page is "for all versions of
/// KiCad from 6.0"; 20211123 is the oldest header we gave KiCad 10.0.9 with files of ours. It
/// saves 20260306 itself, and refuses 20260307.
pub const OLDEST_VERSION: u64 = 20_211_123;
pub const NEWEST_VERSION: u64 = 20_260_306;

/// Before this version, KiCad 10.0.9 reads a field or a pin name of `~` as an empty one (seen
/// with header 20250227); with header 20250318 it keeps the `~`.
const TILDE_KEPT: u64 = 20_250_318;

/// The electrical types of a pin (syntax page, "Symbol Pin").
const PIN_KINDS: [&str; 12] = [
    "input",
    "output",
    "bidirectional",
    "tri_state",
    "passive",
    "free",
    "unspecified",
    "power_in",
    "power_out",
    "open_collector",
    "open_emitter",
    "no_connect",
];

/// What we read of a placed symbol, or need not read (where its texts were put automatically).
const SYMBOL_TOKENS: [&str; 16] = [
    "lib_id",
    "lib_name",
    "at",
    "mirror",
    "unit",
    "body_style",
    "convert",
    "in_bom",
    "on_board",
    "dnp",
    "exclude_from_sim",
    "uuid",
    "property",
    "pin",
    "instances",
    "fields_autoplaced",
];

/// What we read of a library symbol, or what only says how it looks and is counted by nobody:
/// whether its pin names and numbers are shown.
const LIBRARY_TOKENS: [&str; 10] = [
    "symbol",
    "extends",
    "power",
    "property",
    "pin",
    "pin_names",
    "pin_numbers",
    "in_bom",
    "on_board",
    "exclude_from_sim",
];

/// What a file loses while it is read, counted by reason.
#[derive(Default)]
struct Losses(BTreeMap<String, usize>);

impl Losses {
    fn add(&mut self, what: &str) {
        let count = self.0.entry(what.to_string()).or_default();
        *count = count.saturating_add(1);
    }

    fn into_notes(self) -> impl Iterator<Item = Note> {
        self.0.into_iter().map(|(what, count)| Note {
            severity: Severity::Dropped,
            message: format!("omitted from the schematic: {count} x {what}"),
        })
    }
}

/// True when the text starts (after white space) with the `(kicad_sch` token.
pub fn starts_like_a_schematic(head: &[u8]) -> bool {
    let text = head.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(head);
    text.trim_ascii_start()
        .strip_prefix(b"(kicad_sch")
        .is_some_and(|after| {
            after
                .first()
                .is_none_or(|b| b.is_ascii_whitespace() || *b == b'(' || *b == b')')
        })
}

/// Reads one schematic file. Sheets below it are named in [`SheetFile::sheets`], not opened.
pub fn read_file(bytes: &[u8]) -> Result<SheetFile, ReadError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ReadError::TooLarge { bytes: bytes.len() });
    }
    let text = String::from_utf8_lossy(bytes);
    let mut root = parse(&text).map_err(ReadError::Invalid)?;
    if root.head() != Some("kicad_sch") {
        return Err(ReadError::Invalid(
            "the file does not start with (kicad_sch".into(),
        ));
    }
    // Schematic page, "Header Section": "The version token attribute defines the schematic
    // version using the YYYYMMDD date format."
    let version = root
        .child("version")
        .and_then(|v| v.str_at(0))
        .ok_or_else(|| ReadError::Invalid("the schematic has no version header".into()))?;
    let version = version
        .parse::<u64>()
        .map_err(|_| ReadError::Invalid("the schematic's version is not a number".into()))?;
    if !(OLDEST_VERSION..=NEWEST_VERSION).contains(&version) {
        return Err(ReadError::NotYet(format!(
            "this schematic's file version {version} is outside what we read ({OLDEST_VERSION} \
             through {NEWEST_VERSION}); save it with KiCad 10 and try again"
        )));
    }
    let mut file = SheetFile {
        version,
        page: "1".into(),
        ..SheetFile::default()
    };
    if matches!(text, std::borrow::Cow::Owned(_)) {
        file.notes.push(Note {
            severity: Severity::Warning,
            message: "the schematic has bytes that are not UTF-8 text; they were replaced".into(),
        });
    }
    let absurd = limit_numbers(&mut root);
    if absurd > 0 {
        file.notes.push(Note {
            severity: Severity::Dropped,
            message: format!(
                "omitted from the schematic: {absurd} positions or sizes that are absurdly large"
            ),
        });
    }
    let mut reader = Reader {
        file,
        losses: Losses::default(),
    };
    for item in root.args() {
        reader.item(item);
    }
    let Reader { mut file, losses } = reader;
    file.notes.extend(losses.into_notes());
    let derived = file.library.values().filter(|s| s.extends.is_some());
    let derived = derived.count();
    if derived > 0 {
        file.notes.push(Note {
            severity: Severity::Info,
            message: format!(
                "{derived} library symbols extend another one inside the file; they get its pins, \
                 which KiCad 10.0.9 leaves out of its netlist"
            ),
        });
    }
    Ok(file)
}

struct Reader {
    file: SheetFile,
    losses: Losses,
}

impl Reader {
    fn item(&mut self, node: &Node) {
        let Some(token) = node.head() else {
            self.losses.add("loose words between the items");
            return;
        };
        match token {
            // The header; `generator_version` is in every file KiCad 10.0.9 saves.
            "version" | "generator" | "generator_version" => {}
            "uuid" => self.file.uuid = text_at(node, 0),
            "paper" => {
                self.file.paper = node
                    .args()
                    .iter()
                    .filter_map(Node::text)
                    .map(String::from)
                    .collect();
            }
            "title_block" => self.file.title_block = title_block(node),
            "lib_symbols" => {
                for symbol in node.children("symbol") {
                    self.library_symbol(symbol);
                }
            }
            // Schematic page, "Root Sheet Instance Section": `(path "/" (page "PAGE"))`. KiCad
            // 10.0.9 saves it inside `sheet_instances`.
            "sheet_instances" => {
                let page = node
                    .children("path")
                    .find(|p| p.str_at(0) == Some("/"))
                    .and_then(|p| p.child("page"))
                    .and_then(|p| p.str_at(0));
                if let Some(page) = page {
                    self.file.page = page.to_string();
                }
            }
            "junction" => match place(node) {
                Some((at, _)) => self.file.junctions.push(at),
                None => self.losses.add("junction without a readable place"),
            },
            "no_connect" => match place(node) {
                Some((at, _)) => self.file.no_connects.push(at),
                None => self.losses.add("no-connect mark without a readable place"),
            },
            "wire" => match line(node) {
                Some(line) => self.file.wires.push(line),
                None => self.losses.add("wire without two readable ends"),
            },
            "bus" => match line(node) {
                Some(line) => self.file.buses.push(line),
                None => self.losses.add("bus without two readable ends"),
            },
            // Schematic page, "Bus Entry Section": "The size token attributes define the X and Y
            // distance of the end point from the position of the bus entry."
            "bus_entry" => {
                let size = node.child("size").and_then(Node::pair);
                match (place(node), size) {
                    (Some((at, _)), Some((dx, dy))) => self.file.bus_entries.push(Line {
                        a: at,
                        b: at.moved(Point::from_mm(dx, dy)),
                    }),
                    _ => self.losses.add("bus entry without two readable ends"),
                }
            }
            "label" => self.label(node, LabelKind::Local),
            "global_label" => self.label(node, LabelKind::Global),
            "hierarchical_label" => self.label(node, LabelKind::Hierarchical),
            "text" => match place(node) {
                Some((at, turn)) => self.file.texts.push(Text {
                    text: text_at(node, 0),
                    at,
                    turn,
                }),
                None => self.losses.add("text without a readable place"),
            },
            "symbol" => self.symbol(node),
            "sheet" => self.sheet(node),
            // KiCad 10.0.9 reads it: `{CTRL}` on a bus then carries the members listed here.
            "bus_alias" => {
                let members: Option<Vec<String>> = node.child("members").map(|m| {
                    m.args()
                        .iter()
                        .filter_map(Node::text)
                        .map(String::from)
                        .collect()
                });
                match (node.str_at(0), members) {
                    (Some(name), Some(members)) => {
                        self.file.bus_aliases.insert(name.to_string(), members);
                    }
                    _ => self.losses.add("bus alias without a name or members"),
                }
            }
            // KiCad 10.0.9 saves `(embedded_fonts no)` in a file without fonts.
            "embedded_fonts" if node.str_at(0) == Some("no") => {}
            "polyline" | "arc" | "circle" | "rectangle" | "bezier" => {
                self.losses.add("drawn shape")
            }
            "image" => self.losses.add("image"),
            // The symbols then keep the reference in their own field.
            "symbol_instances" => self
                .losses
                .add("`symbol_instances` list of an older file (the references may differ)"),
            other => {
                // The token is the file's own text; keep the note short.
                let short: String = other.chars().take(40).collect();
                self.losses.add(&format!("`{short}` item"));
            }
        }
    }

    /// Counts the lists of a symbol that we do not read. A setting that is off, or on as KiCad
    /// 10.0.9 saves it for every symbol (`in_pos_files`), says nothing new.
    fn leftovers(&mut self, node: &Node, known: &[&str], owner: &str) {
        for item in node.args() {
            let Some(token) = item.head().filter(|t| !known.contains(t)) else {
                continue;
            };
            let value = item.str_at(0);
            if value == Some("no") || (token == "in_pos_files" && value == Some("yes")) {
                continue;
            }
            match token {
                "polyline" | "arc" | "circle" | "rectangle" | "bezier" | "text" => {
                    self.losses
                        .add(&format!("drawn shape or text of a {owner}"));
                }
                // How many styles it has shows in the names of its units.
                "body_styles" => {}
                other => {
                    let short: String = other.chars().take(40).collect();
                    self.losses.add(&format!("`{short}` of a {owner}"));
                }
            }
        }
    }

    /// `~` as an empty text, in the files where KiCad takes it so.
    fn plain(&self, text: &str) -> String {
        if text == "~" && self.file.version < TILDE_KEPT {
            String::new()
        } else {
            text.to_string()
        }
    }

    /// The fields of a symbol or sheet. Syntax page, "Symbol Properties": `(property "KEY"
    /// "VALUE" ...)`.
    fn fields(&self, node: &Node) -> Vec<Field> {
        node.children("property")
            .filter_map(|p| {
                let mut quoted = p.args().iter().filter_map(|n| match n {
                    Node::Str(s) => Some(s.as_str()),
                    _ => None,
                });
                Some(Field {
                    name: quoted.next()?.to_string(),
                    value: self.plain(quoted.next().unwrap_or("")),
                })
            })
            .collect()
    }

    fn label(&mut self, node: &Node, kind: LabelKind) {
        let Some((at, turn)) = place(node) else {
            self.losses.add("label without a readable place");
            return;
        };
        let fields = self.fields(node);
        self.file.labels.push(Label {
            kind,
            text: text_at(node, 0),
            at,
            turn,
            shape: node
                .child("shape")
                .map(|s| text_at(s, 0))
                .unwrap_or_default(),
            fields,
        });
    }

    fn symbol(&mut self, node: &Node) {
        let Some((at, turn)) = place(node) else {
            self.losses.add("placed symbol without a readable place");
            return;
        };
        // KiCad 10.0.9 refuses a file with a symbol turned by another angle.
        let Some(quarters) = quarters(turn) else {
            self.losses
                .add("placed symbol that is not turned by 0, 90, 180, or 270 degrees");
            return;
        };
        // KiCad 10.0.9 saves it (the schematic `saved-by-kicad`).
        let Some(lib_id) = node.child("lib_id").and_then(|l| l.str_at(0)) else {
            self.losses.add("placed symbol without a library symbol");
            return;
        };
        // KiCad 10.0.9 reads it: its netlist for the schematic `turns` changes with it.
        let mirror = match node.child("mirror").and_then(|m| m.str_at(0)) {
            None => Mirror::None,
            Some("x") => Mirror::X,
            Some("y") => Mirror::Y,
            Some(_) => {
                self.losses.add("placed symbol with an unknown mirror");
                return;
            }
        };
        self.leftovers(node, &SYMBOL_TOKENS, "placed symbol");
        let unit = whole(node, "unit").unwrap_or(1);
        // KiCad 10.0.9 saves `body_style`; it reads `convert` in a file with an older header.
        let style = whole(node, "body_style")
            .or_else(|| whole(node, "convert"))
            .unwrap_or(1);
        let mut alternates = BTreeMap::new();
        for pin in node.children("pin") {
            // KiCad 10.0.9 reads it: the netlist then shows the other name and type.
            if let (Some(number), Some(other)) = (
                pin.str_at(0),
                pin.child("alternate").and_then(|a| a.str_at(0)),
            ) {
                alternates.insert(number.to_string(), other.to_string());
            }
        }
        let mut instances = Vec::new();
        for project in node
            .children("instances")
            .flat_map(|i| i.children("project"))
        {
            for path in project.children("path") {
                instances.push(SymbolInstance {
                    project: text_at(project, 0),
                    path: text_at(path, 0),
                    reference: path
                        .child("reference")
                        .map(|r| text_at(r, 0))
                        .unwrap_or_default(),
                    unit: whole(path, "unit").unwrap_or(unit),
                });
            }
        }
        let symbol = Symbol {
            uuid: node
                .child("uuid")
                .map(|u| text_at(u, 0))
                .unwrap_or_default(),
            lib_id: lib_id.to_string(),
            // KiCad 10.0.9 reads it: the netlist then uses the symbol of this name.
            lib_name: node
                .child("lib_name")
                .and_then(|l| l.str_at(0))
                .map(String::from),
            at,
            quarters,
            mirror,
            unit,
            style,
            in_bom: yes(node, "in_bom", true),
            on_board: yes(node, "on_board", true),
            dnp: yes(node, "dnp", false),
            exclude_from_sim: yes(node, "exclude_from_sim", false),
            fields: self.fields(node),
            alternates,
            instances,
        };
        self.file.symbols.push(symbol);
    }

    fn sheet(&mut self, node: &Node) {
        let fields = self.fields(node);
        // The keys KiCad 10.0.9 reads; it also takes the two older ones with a space.
        let named = |new: &str, old: &str| {
            field(&fields, new)
                .or_else(|| field(&fields, old))
                .map(String::from)
        };
        let Some(file) = named("Sheetfile", "Sheet file") else {
            self.losses.add("sheet symbol without a file name");
            return;
        };
        let mut pins = Vec::new();
        for pin in node.children("pin") {
            match place(pin) {
                Some((at, _)) => pins.push(SheetPin {
                    name: text_at(pin, 0),
                    shape: text_at(pin, 1),
                    at,
                }),
                None => self.losses.add("sheet pin without a readable place"),
            }
        }
        let mut instances = Vec::new();
        for project in node
            .children("instances")
            .flat_map(|i| i.children("project"))
        {
            for path in project.children("path") {
                instances.push(SheetInstance {
                    project: text_at(project, 0),
                    path: text_at(path, 0),
                    page: path
                        .child("page")
                        .map(|p| text_at(p, 0))
                        .unwrap_or_default(),
                });
            }
        }
        let sheet = SheetSymbol {
            uuid: node
                .child("uuid")
                .map(|u| text_at(u, 0))
                .unwrap_or_default(),
            at: place(node).map(|(at, _)| at).unwrap_or_default(),
            size: node.child("size").and_then(Node::pair).unwrap_or_default(),
            name: named("Sheetname", "Sheet name").unwrap_or_default(),
            file,
            in_bom: yes(node, "in_bom", true),
            on_board: yes(node, "on_board", true),
            dnp: yes(node, "dnp", false),
            fields,
            pins,
            instances,
        };
        self.file.sheets.push(sheet);
    }

    /// A library symbol with its units. Syntax page, "Symbols".
    fn library_symbol(&mut self, node: &Node) {
        let Some(id) = node.str_at(0) else {
            self.losses.add("library symbol without a name");
            return;
        };
        let mut symbol = LibSymbol {
            id: id.to_string(),
            extends: node
                .child("extends")
                .and_then(|e| e.str_at(0))
                .map(String::from),
            // KiCad 10.0.9 reads `(power)`, `(power global)`, and `(power local)`: the net of a
            // local one stays on its sheet.
            power: node.child("power").map(|p| match p.str_at(0) {
                Some("local") => PowerScope::Local,
                _ => PowerScope::Global,
            }),
            units: 1,
            fields: self.fields(node),
            pins: Vec::new(),
        };
        self.leftovers(node, &LIBRARY_TOKENS, "library symbol");
        self.library_pins(node, 0, 0, &mut symbol.pins);
        for part in node.children("symbol") {
            // Syntax page, "Symbol Unit Identifier": "NAME_UNIT_STYLE"; "A UNIT value of zero (0)
            // indicates that the symbol is common to all units."
            let Some((unit, style)) = part.str_at(0).and_then(unit_and_style) else {
                self.losses
                    .add("symbol unit whose name has no unit and style");
                continue;
            };
            self.leftovers(part, &LIBRARY_TOKENS, "library symbol");
            symbol.units = symbol.units.max(unit);
            self.library_pins(part, unit, style, &mut symbol.pins);
        }
        self.file.library.insert(id.to_string(), symbol);
    }

    /// Syntax page, "Symbol Pin": `(pin TYPE STYLE (at X Y ANGLE) (length L) (name "N" ...)
    /// (number "1" ...))`.
    fn library_pins(&mut self, node: &Node, unit: u32, style: u32, pins: &mut Vec<LibPin>) {
        for pin in node.children("pin") {
            let Some((at, turn)) = place(pin) else {
                self.losses.add("symbol pin without a readable place");
                continue;
            };
            let kind = text_at(pin, 0);
            if !PIN_KINDS.contains(&kind.as_str()) {
                self.losses
                    .add("electrical type of a pin that we do not know");
            }
            let alternates = pin
                .children("alternate")
                .map(|a| (text_at(a, 0), text_at(a, 1)))
                .collect();
            pins.push(LibPin {
                unit,
                style,
                at,
                turn: quarters(turn).map_or(0, |q| u16::from(q).saturating_mul(90)),
                length: pin.child("length").and_then(|l| l.num(0)).unwrap_or(0.0),
                number: pin
                    .child("number")
                    .map(|n| text_at(n, 0))
                    .unwrap_or_default(),
                name: self.plain(&pin.child("name").map(|n| text_at(n, 0)).unwrap_or_default()),
                kind,
                hidden: pin.is_yes("hide"),
                alternates,
            });
        }
    }
}

/// The `i`th argument as text, or an empty one.
fn text_at(node: &Node, i: usize) -> String {
    node.str_at(i).unwrap_or("").to_string()
}

/// The place and angle of `(at X Y [ANGLE])` (syntax page, "Position Identifier").
fn place(node: &Node) -> Option<(Point, f64)> {
    let at = node.child("at")?;
    let (x, y) = at.pair()?;
    Some((Point::from_mm(x, y), at.num(2).unwrap_or(0.0)))
}

/// The two ends of a wire or bus. Schematic page, "Wire and Bus Section": "the list of X and Y
/// coordinates of start and end points". KiCad 10.0.9 refuses a file with a third point.
fn line(node: &Node) -> Option<Line> {
    let mut points = node.child("pts")?.children("xy");
    let (ax, ay) = points.next()?.pair()?;
    let (bx, by) = points.next()?.pair()?;
    points.next().is_none().then(|| Line {
        a: Point::from_mm(ax, ay),
        b: Point::from_mm(bx, by),
    })
}

/// An angle in degrees as quarter turns, when it is one.
fn quarters(angle: f64) -> Option<u8> {
    let turned = angle.rem_euclid(360.0);
    [(0.0, 0), (90.0, 1), (180.0, 2), (270.0, 3), (360.0, 0)]
        .into_iter()
        .find(|(at, _)| (turned - at).abs() < 1e-6)
        .map(|(_, quarters)| quarters)
}

/// The whole number of `(name N)`.
fn whole(node: &Node, name: &str) -> Option<u32> {
    node.child(name)?.str_at(0)?.parse().ok()
}

/// The value of `(name yes|no)`, or what a file without it means.
fn yes(node: &Node, name: &str, otherwise: bool) -> bool {
    match node.child(name).and_then(|n| n.str_at(0)) {
        Some("yes") => true,
        Some("no") => false,
        _ => otherwise,
    }
}

/// The unit and body style at the end of `NAME_UNIT_STYLE`.
fn unit_and_style(name: &str) -> Option<(u32, u32)> {
    let mut parts = name.rsplitn(3, '_');
    let style = parts.next()?.parse().ok()?;
    let unit = parts.next()?.parse().ok()?;
    parts.next()?;
    Some((unit, style))
}

/// The texts of `(title_block ...)` (syntax page, "Title Block").
fn title_block(node: &Node) -> TitleBlock {
    let text = |name: &str| node.child(name).map(|n| text_at(n, 0)).unwrap_or_default();
    TitleBlock {
        title: text("title"),
        date: text("date"),
        revision: text("rev"),
        company: text("company"),
        comments: node
            .children("comment")
            .filter_map(|c| Some((c.str_at(0)?.parse().ok()?, text_at(c, 1))))
            .collect(),
    }
}
