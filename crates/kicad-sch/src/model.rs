//! What one schematic file holds, and what a whole schematic makes of it.
//!
//! Positions are on the drawing sheet as KiCad saves them: X to the right and Y **down**. Only a
//! library symbol's own pins have Y up (see `place.rs`).

use std::collections::BTreeMap;

use board_model::Note;

/// Steps of a [`Point`] in one millimeter.
pub const STEPS_PER_MM: f64 = 10_000.0;

/// A place in steps of 0.0001 mm. The published S-expression page says so ("Schematic
/// Coordinates": "maximum resolution of four decimal places or 0.0001 mm"). KiCad 10.0.9 rounds
/// to the nearest step: a wire end 0.00004 mm beside a pin still connects, one 0.00006 mm beside
/// it does not (our probe files, see docs/support/kicad-schematic.md).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Point {
    pub x: i64,
    pub y: i64,
}

impl Point {
    /// The nearest step to a place in millimeters. The parser has bounded the numbers.
    pub fn from_mm(x: f64, y: f64) -> Self {
        Self {
            x: (x * STEPS_PER_MM).round() as i64,
            y: (y * STEPS_PER_MM).round() as i64,
        }
    }

    pub fn mm(self) -> (f64, f64) {
        (self.x as f64 / STEPS_PER_MM, self.y as f64 / STEPS_PER_MM)
    }

    /// This place moved by another one.
    pub fn moved(self, by: Point) -> Self {
        Self {
            x: self.x.saturating_add(by.x),
            y: self.y.saturating_add(by.y),
        }
    }
}

/// A named text of a symbol, a sheet, or a label.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    pub name: String,
    pub value: String,
}

/// The value of the first field with this name.
pub fn field<'a>(fields: &'a [Field], name: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|f| f.name == name)
        .map(|f| f.value.as_str())
}

/// The texts of a drawing sheet's corner.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TitleBlock {
    pub title: String,
    pub date: String,
    pub revision: String,
    pub company: String,
    /// The numbered comments, 1 to 9.
    pub comments: BTreeMap<u32, String>,
}

/// How far the net of a power symbol reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerScope {
    /// Every sheet.
    Global,
    /// Its own sheet.
    Local,
}

/// A pin of a library symbol.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibPin {
    /// The unit it belongs to; 0 is every unit.
    pub unit: u32,
    /// The body style it belongs to; 0 is every style.
    pub style: u32,
    /// Its connection point beside the symbol's origin, with Y **up**.
    pub at: Point,
    /// Degrees: 0, 90, 180, or 270.
    pub turn: u16,
    /// Millimeters.
    pub length: f64,
    pub number: String,
    pub name: String,
    /// KiCad's word for its electrical type: `input`, `power_in`, `passive`, and so on.
    pub kind: String,
    pub hidden: bool,
    /// Other functions the pin may be set to: name and electrical type.
    pub alternates: Vec<(String, String)>,
}

/// A library symbol, as the schematic file keeps its own copy of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibSymbol {
    /// `library:name`.
    pub id: String,
    /// The symbol it takes its units and pins from.
    pub extends: Option<String>,
    /// Set for a power symbol.
    pub power: Option<PowerScope>,
    /// How many units it has, at least 1.
    pub units: u32,
    pub fields: Vec<Field>,
    pub pins: Vec<LibPin>,
}

/// How a placed symbol is flipped, after it is turned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mirror {
    #[default]
    None,
    /// `(mirror x)`: top and bottom change places.
    X,
    /// `(mirror y)`: left and right change places.
    Y,
}

/// What a placed symbol is called on one use of its sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SymbolInstance {
    pub project: String,
    /// The identifiers from the first sheet to this one: `/uuid/uuid`.
    pub path: String,
    pub reference: String,
    pub unit: u32,
}

/// A symbol placed on a sheet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Symbol {
    pub uuid: String,
    /// `library:name`.
    pub lib_id: String,
    /// The file's own copy to use when it differs from the library's symbol.
    pub lib_name: Option<String>,
    pub at: Point,
    /// Quarter turns counter-clockwise, 0 to 3.
    pub quarters: u8,
    pub mirror: Mirror,
    pub unit: u32,
    pub style: u32,
    pub in_bom: bool,
    pub on_board: bool,
    /// Do not populate.
    pub dnp: bool,
    pub exclude_from_sim: bool,
    pub fields: Vec<Field>,
    /// The other function chosen for a pin, by pin number.
    pub alternates: BTreeMap<String, String>,
    pub instances: Vec<SymbolInstance>,
}

impl Symbol {
    /// The name of its library symbol in the file.
    pub fn library_key(&self) -> &str {
        self.lib_name.as_deref().unwrap_or(&self.lib_id)
    }
}

/// A piece of a wire or a bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Line {
    pub a: Point,
    pub b: Point,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LabelKind {
    /// Names a net on its own sheet.
    Local,
    /// Names a net on every sheet.
    Global,
    /// Joins a net to the pin of its name on the sheet symbol above.
    Hierarchical,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Label {
    pub kind: LabelKind,
    pub text: String,
    pub at: Point,
    /// Degrees.
    pub turn: f64,
    /// `input`, `output`, `bidirectional`, `tri_state`, or `passive`; empty on a local label.
    pub shape: String,
    pub fields: Vec<Field>,
}

/// A text that only explains.
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub text: String,
    pub at: Point,
    /// Degrees.
    pub turn: f64,
}

/// A connection point on the edge of a sheet symbol.
#[derive(Clone, Debug, PartialEq)]
pub struct SheetPin {
    pub name: String,
    /// `input`, `output`, `bidirectional`, `tri_state`, or `passive`.
    pub shape: String,
    pub at: Point,
}

/// The page number of a sheet on one use of the sheet above it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetInstance {
    pub project: String,
    /// The identifiers from the first sheet to the one the symbol is on.
    pub path: String,
    pub page: String,
}

/// A symbol that stands for another schematic file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetSymbol {
    pub uuid: String,
    pub at: Point,
    /// Width and height in millimeters.
    pub size: (f64, f64),
    pub name: String,
    /// The schematic file, beside the file this symbol is in.
    pub file: String,
    pub in_bom: bool,
    pub on_board: bool,
    pub dnp: bool,
    pub fields: Vec<Field>,
    pub pins: Vec<SheetPin>,
    pub instances: Vec<SheetInstance>,
}

/// Everything read from one `.kicad_sch` file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetFile {
    /// The version in its header: a date as YYYYMMDD.
    pub version: u64,
    pub uuid: String,
    /// The words of its paper size.
    pub paper: Vec<String>,
    /// The page number the file gives itself as the first sheet.
    pub page: String,
    pub title_block: TitleBlock,
    /// The library symbols, by the name a placed symbol uses.
    pub library: BTreeMap<String, LibSymbol>,
    pub symbols: Vec<Symbol>,
    pub wires: Vec<Line>,
    pub buses: Vec<Line>,
    /// Both ends of each bus entry.
    pub bus_entries: Vec<Line>,
    pub junctions: Vec<Point>,
    pub no_connects: Vec<Point>,
    pub labels: Vec<Label>,
    pub sheets: Vec<SheetSymbol>,
    pub texts: Vec<Text>,
    /// The nets a named bus stands for.
    pub bus_aliases: BTreeMap<String, Vec<String>>,
    /// What was left out or is doubtful.
    pub notes: Vec<Note>,
}

/// One use of a sheet in the whole schematic.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    /// `/` for the first sheet, `/Power/` for one below it.
    pub name: String,
    /// The identifiers from the first sheet to this one: `/uuid/uuid`.
    pub path: String,
    /// The file, from the first file's folder.
    pub file: String,
    pub page: String,
}

/// One placed unit of a part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartUnit {
    /// `A`, `B`, and so on.
    pub unit: String,
    /// The name of its sheet, as in [`Sheet::name`].
    pub sheet: String,
    pub uuid: String,
}

/// A part of the parts list.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub reference: String,
    pub value: String,
    pub library: String,
    pub symbol: String,
    /// Every field but the reference and the value, with its text variables filled in.
    pub fields: Vec<Field>,
    pub in_bom: bool,
    /// Do not populate.
    pub dnp: bool,
    pub units: Vec<PartUnit>,
}

/// A pin on a net.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetPin {
    pub reference: String,
    pub number: String,
    pub name: String,
    /// KiCad's word for the electrical type.
    pub kind: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Net {
    /// The name as KiCad's netlist writes it.
    pub name: String,
    pub pins: Vec<NetPin>,
}

/// A schematic with every sheet below it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Schematic {
    pub sheets: Vec<Sheet>,
    /// Each file once, by its path from the first file's folder.
    pub files: BTreeMap<String, SheetFile>,
    pub parts: Vec<Part>,
    pub nets: Vec<Net>,
    /// What was left out or is doubtful, of the files too.
    pub notes: Vec<Note>,
}
