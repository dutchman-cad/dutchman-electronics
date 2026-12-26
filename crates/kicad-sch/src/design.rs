//! A whole schematic: the first file, the sheets below it, and what their texts say once the
//! text variables are filled in. `nets.rs` and `parts.rs` build on it.

use std::collections::{BTreeMap, HashMap};

use board_model::{Note, ReadError, Severity, MAX_INPUT_BYTES};

use crate::bus;
use crate::file::read_file;
use crate::model::{field, LibPin, LibSymbol, Sheet, SheetFile, SheetSymbol, Symbol};
use crate::place::{drawn_symbol, unit_letters, unit_pins};
use crate::vars::{expand, Tally, MAX_LEN};

/// The most uses of sheets in one schematic.
pub const MAX_SHEETS: usize = 1000;
/// The deepest sheet below the first one.
pub const MAX_SHEET_DEPTH: usize = 32;
/// The most placed symbols, lines, and labels over all uses of all sheets.
const MAX_ITEMS: usize = 2_000_000;

/// What the KiCad project beside a schematic adds to it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Project {
    /// The project file's name without `.kicad_pro`.
    pub name: String,
    /// Its text variables.
    pub variables: BTreeMap<String, String>,
}

impl Project {
    /// Reads a `.kicad_pro` file: JSON with the text variables in `text_variables`, as in our
    /// CC0 test project `crates/kicad-pcb/tests/boards/k10-text-vars.kicad_pro`. `None` when the
    /// bytes are not such a file.
    pub fn parse(name: &str, bytes: &[u8]) -> Option<Self> {
        let value: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        let object = value.as_object()?;
        let variables = object
            .get("text_variables")
            .and_then(|v| v.as_object())
            .into_iter()
            .flatten()
            .filter_map(|(key, value)| Some((key.clone(), value.as_str()?.to_string())))
            .collect();
        Some(Self {
            name: name.to_string(),
            variables,
        })
    }
}

/// One use of a sheet.
pub struct Use {
    /// Index of its file in [`Design::files`].
    pub file: usize,
    /// The sheet above it, and the index of its symbol there.
    pub above: Option<(usize, usize)>,
    pub depth: usize,
    pub sheet: Sheet,
    /// The sheet's own name, filled in.
    pub own_name: String,
    /// What the names of its nets start with: like the sheet's name, with a `/` inside a name
    /// written as `{slash}`.
    pub net_prefix: String,
    pub in_bom: bool,
    pub on_board: bool,
    pub dnp: bool,
}

/// One unit of a part on one use of a sheet.
pub struct Placed {
    pub sheet: usize,
    /// Index in the sheet file's symbols.
    pub symbol: usize,
    pub reference: String,
    pub unit: u32,
    pub in_bom: bool,
    pub on_board: bool,
    pub dnp: bool,
}

/// The files, the sheets, and the placed symbols of a schematic.
#[derive(Default)]
pub struct Design {
    /// Path from the first file's folder, and what the file holds.
    pub files: Vec<(String, SheetFile)>,
    pub sheets: Vec<Use>,
    pub placed: Vec<Placed>,
    pub project: Option<Project>,
    /// The bus aliases of every file: KiCad 10.0.9 uses one file's alias on another's sheet.
    pub aliases: BTreeMap<String, Vec<String>>,
    /// The first placed unit of each reference, for `${R1:VALUE}`.
    by_reference: HashMap<String, usize>,
    /// The sheet below each sheet symbol: (sheet, symbol) to sheet.
    pub below: HashMap<(usize, usize), usize>,
}

fn note(severity: Severity, message: String) -> Note {
    Note { severity, message }
}

/// The path of a sheet file from the first file's folder, when it stays inside that folder. The
/// name counts from the folder of the file that names it: KiCad 10.0.9 finds `sdd.kicad_sch` of
/// `sub/sdc.kicad_sch` in `sub`, and not `sub/sde.kicad_sch`.
pub fn sheet_path(above: &str, name: &str) -> Option<String> {
    if name.is_empty() || name.starts_with('/') || name.contains(['\\', ':', '\0']) {
        return None;
    }
    let mut parts: Vec<&str> = above.split('/').collect();
    parts.pop();
    for part in name.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Writes a name as KiCad's netlist does inside a net name: each `/` as `{slash}`, line breaks
/// left out, and `<NO NET>` for an empty one.
pub fn net_text(text: &str) -> String {
    if text.is_empty() {
        return "<NO NET>".into();
    }
    text.replace(['\n', '\r'], "").replace('/', "{slash}")
}

impl Design {
    /// Reads the first file and every sheet below it. `open` gives the bytes of a file by its
    /// path from the first file's folder.
    pub fn load(
        first: &str,
        bytes: &[u8],
        project: Option<&Project>,
        open: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
        notes: &mut Vec<Note>,
        tally: &mut Tally,
    ) -> Result<Self, ReadError> {
        let mut design = Design {
            files: vec![(first.to_string(), read_file(bytes)?)],
            project: project.cloned(),
            ..Design::default()
        };
        let mut known: HashMap<String, Option<usize>> = HashMap::from([(first.into(), Some(0))]);
        let mut total = bytes.len();
        let (uuid, page) = design
            .files
            .first()
            .map(|(_, f)| (f.uuid.clone(), f.page.clone()))
            .unwrap_or_default();
        design.sheets.push(Use {
            file: 0,
            above: None,
            depth: 0,
            sheet: Sheet {
                name: "/".into(),
                path: format!("/{uuid}"),
                file: first.to_string(),
                page,
            },
            // KiCad 10.0.9 fills in `${SHEETNAME}` so on the first sheet.
            own_name: "Root".into(),
            net_prefix: "/".into(),
            in_bom: true,
            on_board: true,
            dnp: false,
        });
        let mut next = 0;
        while let Some(above) = design.sheets.get(next) {
            let (file, depth) = (above.file, above.depth);
            let symbols = design.file(file).map_or(0, |f| f.sheets.len());
            for symbol in 0..symbols {
                design.add_sheet(next, symbol, depth, &mut known, &mut total, open, notes)?;
            }
            next = next.saturating_add(1);
        }
        for (_, file) in &design.files {
            for (name, members) in &file.bus_aliases {
                design.aliases.insert(name.clone(), members.clone());
            }
        }
        bus::drop_hollow(&mut design.aliases);
        design.name_sheets(tally);
        design.place_symbols(notes)?;
        Ok(design)
    }

    /// Opens the file of one sheet symbol and adds its sheet.
    #[allow(clippy::too_many_arguments)]
    fn add_sheet(
        &mut self,
        above: usize,
        symbol: usize,
        depth: usize,
        known: &mut HashMap<String, Option<usize>>,
        total: &mut usize,
        open: &mut dyn FnMut(&str) -> Result<Vec<u8>, String>,
        notes: &mut Vec<Note>,
    ) -> Result<(), ReadError> {
        let Some(parent) = self.sheets.get(above) else {
            return Ok(());
        };
        let Some((parent_path, parent_file)) = self.files.get(parent.file) else {
            return Ok(());
        };
        let Some(drawn) = parent_file.sheets.get(symbol) else {
            return Ok(());
        };
        let shown = short(&drawn.name);
        let mut lost = |why: &str| {
            notes.push(note(
                Severity::Dropped,
                format!("the sheet \"{shown}\" and what is on it are omitted: {why}"),
            ));
        };
        if self.sheets.len() >= MAX_SHEETS {
            return Err(ReadError::Invalid(format!(
                "the schematic has more than {MAX_SHEETS} sheets"
            )));
        }
        let depth = depth.saturating_add(1);
        if depth > MAX_SHEET_DEPTH {
            lost(&format!("it is more than {MAX_SHEET_DEPTH} sheets deep"));
            return Ok(());
        }
        let Some(path) = sheet_path(parent_path, &drawn.file) else {
            lost("its file is not inside the schematic's folder");
            return Ok(());
        };
        let (uuid, page) = (drawn.uuid.clone(), sheet_page(drawn, &parent.sheet.path));
        let sheet_ids = format!("{}/{uuid}", parent.sheet.path);
        let flags = (
            parent.in_bom && drawn.in_bom,
            parent.on_board && drawn.on_board,
            parent.dnp || drawn.dnp,
        );
        let index = match known.get(&path) {
            Some(Some(index)) => *index,
            Some(None) => {
                lost("its file could not be read");
                return Ok(());
            }
            None => {
                let read = open(&path).and_then(|bytes| {
                    *total = total.saturating_add(bytes.len());
                    read_file(&bytes).map_err(|e| e.to_string())
                });
                if *total > MAX_INPUT_BYTES {
                    return Err(ReadError::TooLarge { bytes: *total });
                }
                match read {
                    Ok(file) => {
                        let index = self.files.len();
                        known.insert(path.clone(), Some(index));
                        self.files.push((path.clone(), file));
                        index
                    }
                    Err(why) => {
                        known.insert(path, None);
                        lost(&format!("its file could not be read ({why})"));
                        return Ok(());
                    }
                }
            }
        };
        // A sheet that holds itself has no end. KiCad 10.0.9 leaves such a sheet out too.
        let mut chain = Some(above);
        while let Some(sheet) = chain.and_then(|i| self.sheets.get(i)) {
            if sheet.file == index {
                lost("its file is one of the sheets above it");
                return Ok(());
            }
            chain = sheet.above.map(|(i, _)| i);
        }
        let child = self.sheets.len();
        self.below.insert((above, symbol), child);
        self.sheets.push(Use {
            file: index,
            above: Some((above, symbol)),
            depth,
            sheet: Sheet {
                name: String::new(),
                path: sheet_ids,
                file: path,
                page,
            },
            own_name: String::new(),
            net_prefix: String::new(),
            in_bom: flags.0,
            on_board: flags.1,
            dnp: flags.2,
        });
        Ok(())
    }

    /// Fills in each sheet's name. A sheet's name is filled in with its **own** texts: with the
    /// title `T1` above and `CT` below, KiCad 10.0.9 calls the sheet `Sub ${TITLE}` "Sub CT".
    fn name_sheets(&mut self, tally: &mut Tally) {
        for i in 0..self.sheets.len() {
            let Some((above, symbol)) = self.sheets.get(i).and_then(|s| s.above) else {
                continue;
            };
            let Some(raw) = self
                .sheet_file(above)
                .and_then(|f| f.sheets.get(symbol))
                .map(|s| s.name.clone())
            else {
                continue;
            };
            let own = self.sheet_text(i, &raw, tally);
            let (name, prefix) = self.sheets.get(above).map_or(("/", "/"), |s| {
                (s.sheet.name.as_str(), s.net_prefix.as_str())
            });
            let mut name = format!("{name}{own}/");
            let mut prefix = format!("{prefix}{}/", net_text(&own));
            // Names of deep sheets repeat the ones above; keep a hostile file from growing them.
            if prefix.len() > MAX_LEN {
                (name, prefix) = ("/".into(), "/".into());
            }
            if let Some(sheet) = self.sheets.get_mut(i) {
                sheet.own_name = own;
                sheet.sheet.name = name;
                sheet.net_prefix = prefix;
            }
        }
    }

    /// Lists every symbol of every use of every sheet with its reference and unit there.
    fn place_symbols(&mut self, notes: &mut Vec<Note>) -> Result<(), ReadError> {
        let project = self.project.as_ref().map(|p| p.name.as_str());
        let mut placed = Vec::new();
        let (mut items, mut guessed) = (0usize, 0usize);
        for (i, sheet) in self.sheets.iter().enumerate() {
            let Some((_, file)) = self.files.get(sheet.file) else {
                continue;
            };
            for count in [
                file.symbols.len(),
                file.wires.len(),
                file.buses.len(),
                file.labels.len(),
                file.bus_entries.len(),
                file.junctions.len(),
            ] {
                items = items.saturating_add(count);
            }
            if items > MAX_ITEMS {
                return Err(ReadError::Invalid(format!(
                    "the sheets hold more than {MAX_ITEMS} symbols, lines, and labels in all"
                )));
            }
            for (j, symbol) in file.symbols.iter().enumerate() {
                let (reference, unit, sure) = reference(symbol, &sheet.sheet.path, project);
                if !sure {
                    guessed = guessed.saturating_add(1);
                }
                placed.push(Placed {
                    sheet: i,
                    symbol: j,
                    reference,
                    unit,
                    in_bom: sheet.in_bom && symbol.in_bom,
                    on_board: sheet.on_board && symbol.on_board,
                    dnp: sheet.dnp || symbol.dnp,
                });
            }
        }
        if guessed > 0 {
            notes.push(note(
                Severity::Warning,
                format!(
                    "{guessed} symbols do not say what they are called on their sheet; we took \
                     their first or their written reference"
                ),
            ));
        }
        for (i, one) in placed.iter().enumerate() {
            self.by_reference.entry(one.reference.clone()).or_insert(i);
        }
        self.placed = placed;
        Ok(())
    }

    pub fn file(&self, index: usize) -> Option<&SheetFile> {
        self.files.get(index).map(|(_, f)| f)
    }

    /// The file of a sheet.
    pub fn sheet_file(&self, sheet: usize) -> Option<&SheetFile> {
        self.file(self.sheets.get(sheet)?.file)
    }

    /// The symbol of a placed unit.
    pub fn symbol(&self, placed: &Placed) -> Option<&Symbol> {
        self.sheet_file(placed.sheet)?.symbols.get(placed.symbol)
    }

    /// The library symbol of a placed unit, and the one its units and pins come from.
    pub fn library(&self, placed: &Placed) -> Option<(&LibSymbol, &LibSymbol)> {
        let file = self.sheet_file(placed.sheet)?;
        let own = file
            .library
            .get(file.symbols.get(placed.symbol)?.library_key())?;
        Some((own, drawn_symbol(&file.library, own)?))
    }

    /// The pins of a placed unit.
    pub fn pins(&self, placed: &Placed) -> Vec<&LibPin> {
        match (self.library(placed), self.symbol(placed)) {
            (Some((_, drawn)), Some(symbol)) => {
                unit_pins(drawn, placed.unit, symbol.style).collect()
            }
            _ => Vec::new(),
        }
    }

    /// A text of a sheet with its variables filled in.
    pub fn sheet_text(&self, sheet: usize, text: &str, tally: &mut Tally) -> String {
        if !text.contains("${") {
            return text.to_string();
        }
        expand(text, &|name| self.sheet_value(sheet, name), tally)
    }

    /// A text of a placed symbol with its variables filled in.
    pub fn symbol_text(&self, placed: &Placed, text: &str, tally: &mut Tally) -> String {
        if !text.contains("${") {
            return text.to_string();
        }
        expand(text, &|name| self.symbol_value(placed, name), tally)
    }

    /// What a variable means on a sheet. Every name was tried in a field and a label of our own
    /// (the test schematic `text-variables` and its lower sheet).
    fn sheet_value(&self, index: usize, name: &str) -> Option<String> {
        let sheet = self.sheets.get(index)?;
        let (_, file) = self.files.get(sheet.file)?;
        let title = &file.title_block;
        let value = match name {
            "TITLE" => &title.title,
            "REVISION" => &title.revision,
            "COMPANY" => &title.company,
            "ISSUE_DATE" => &title.date,
            "SHEETNAME" => &sheet.own_name,
            "SHEETPATH" => &sheet.sheet.name,
            "#" => &sheet.sheet.page,
            "##" => return Some(self.sheets.len().to_string()),
            // The first file's name on every sheet, and the sheet's own file name.
            "FILENAME" => return self.files.first().map(|(path, _)| path.clone()),
            "SHEETFILE" => {
                return Some(match sheet.above {
                    Some((above, symbol)) => {
                        self.sheet_file(above)?.sheets.get(symbol)?.file.clone()
                    }
                    None => sheet.sheet.file.clone(),
                })
            }
            "PROJECTNAME" => {
                return Some(self.project.as_ref().map_or("", |p| p.name.as_str()).into())
            }
            _ => {
                if let Some(number) = name.strip_prefix("COMMENT") {
                    let number = number.parse::<u32>().ok().filter(|n| (1..=9).contains(n))?;
                    let comment = title.comments.get(&number);
                    return comment.map_or(Some(String::new()), |c| limited(c));
                }
                if let Some((reference, key)) = name.split_once(':') {
                    return self.other_value(reference, key);
                }
                self.project.as_ref()?.variables.get(name)?
            }
        };
        limited(value)
    }

    /// The value of `${R1:VALUE}`. A second `:` would lead on to a third symbol, and a long name
    /// through thousands of them; it stays as it is written.
    fn other_value(&self, reference: &str, key: &str) -> Option<String> {
        if key.contains(':') {
            return None;
        }
        let other = self
            .by_reference
            .get(reference)
            .and_then(|i| self.placed.get(*i));
        match other {
            Some(other) => self.symbol_value(other, key),
            None => limited(&format!("<Unresolved: {reference}>")),
        }
    }

    /// What a variable means in a field of a placed symbol.
    fn symbol_value(&self, placed: &Placed, name: &str) -> Option<String> {
        let symbol = self.symbol(placed)?;
        let when = |yes: bool, words: &str| {
            Some(if yes {
                words.to_string()
            } else {
                String::new()
            })
        };
        let library = || self.library(placed);
        match name {
            "UNIT" => return Some(unit_letters(placed.unit)),
            "SYMBOL_LIBRARY" => return limited(library_name(symbol).0),
            "SYMBOL_NAME" => return limited(library_name(symbol).1),
            "SYMBOL_DESCRIPTION" => {
                return limited(field(&library()?.0.fields, "Description").unwrap_or(""))
            }
            "SYMBOL_KEYWORDS" => {
                return limited(field(&library()?.0.fields, "ki_keywords").unwrap_or(""))
            }
            "DNP" => return when(placed.dnp, "DNP"),
            "EXCLUDE_FROM_BOM" => return when(!placed.in_bom, "Excluded from BOM"),
            "EXCLUDE_FROM_SIM" => return when(symbol.exclude_from_sim, "Excluded from simulation"),
            _ => {}
        }
        if name.eq_ignore_ascii_case("Reference") {
            return limited(&placed.reference);
        }
        // KiCad 10.0.9 finds a field by its name whatever its letters' case.
        if let Some(own) = symbol
            .fields
            .iter()
            .find(|f| f.name.eq_ignore_ascii_case(name))
        {
            return limited(&own.value);
        }
        self.sheet_value(placed.sheet, name)
    }
}

/// A value for a variable, unless it is too long to put into other texts.
fn limited(value: &str) -> Option<String> {
    (value.len() <= MAX_LEN).then(|| value.to_string())
}

/// The start of a name from the file, for a note.
pub fn short(name: &str) -> String {
    name.chars().take(60).collect()
}

/// The library and the name of a placed symbol, as KiCad 10.0.9's netlist lists them: a symbol
/// with its own copy in the file (`lib_name`) has that name and no library.
pub fn library_name(symbol: &Symbol) -> (&str, &str) {
    match &symbol.lib_name {
        Some(name) => ("", name.as_str()),
        None => symbol
            .lib_id
            .split_once(':')
            .unwrap_or(("", symbol.lib_id.as_str())),
    }
}

/// What a symbol is called on one use of its sheet, which unit it is, and whether the file says
/// so for this very sheet.
///
/// Schematic page, "Symbol Section": the path "is the path to the sheet instance for the
/// instance data", and there "can be instance data from other project when schematics are shared
/// across multiple projects". KiCad 10.0.9 takes the entry of its project, without a project the
/// last one with the sheet's path, and with no such path the first one listed.
fn reference(symbol: &Symbol, path: &str, project: Option<&str>) -> (String, u32, bool) {
    let here = || symbol.instances.iter().filter(move |i| i.path == path);
    let own = here()
        .find(|i| project.is_some_and(|p| p == i.project))
        .or_else(|| here().next_back());
    let (name, unit) = match own.or_else(|| symbol.instances.first()) {
        Some(instance) => (instance.reference.as_str(), instance.unit),
        None => (
            field(&symbol.fields, "Reference").unwrap_or(""),
            symbol.unit,
        ),
    };
    // KiCad 10.0.9 lists a symbol with an empty reference so.
    let name = if name.is_empty() { "U?" } else { name };
    (name.to_string(), unit, own.is_some())
}

/// The page number a sheet symbol gives for one use of the sheet it is on.
fn sheet_page(symbol: &SheetSymbol, path: &str) -> String {
    symbol
        .instances
        .iter()
        .rfind(|i| i.path == path)
        .map(|i| i.page.clone())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sheet_file_stays_in_the_folder() {
        let path = |above, name| sheet_path(above, name);
        assert_eq!(
            path("a.kicad_sch", "b.kicad_sch").as_deref(),
            Some("b.kicad_sch")
        );
        assert_eq!(
            path("sub/a.kicad_sch", "b.kicad_sch").as_deref(),
            Some("sub/b.kicad_sch")
        );
        assert_eq!(
            path("sub/a.kicad_sch", "../b.kicad_sch").as_deref(),
            Some("b.kicad_sch")
        );
        for outside in [
            "../b.kicad_sch",
            "/etc/b",
            "C:\\b",
            "..\\b",
            "x/../../b",
            "",
            ".",
        ] {
            assert_eq!(path("a.kicad_sch", outside), None, "{outside}");
        }
    }

    #[test]
    fn a_project_gives_its_text_variables() {
        let project = Project::parse("p", br#"{"text_variables":{"PV":"x","N":3}}"#);
        assert_eq!(
            project.map(|p| (p.name, p.variables)),
            Some(("p".into(), BTreeMap::from([("PV".into(), "x".into())])))
        );
        assert_eq!(Project::parse("p", b"[1]"), None);
        assert_eq!(Project::parse("p", b"nonsense"), None);
    }
}
