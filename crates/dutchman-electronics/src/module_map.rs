//! `--module-map FILE.csv`: a person's own table of which parts of a board are sockets for
//! modules, or plugs that go into one.
//!
//! The first line names the columns, in any order: `board`, `reference`, `footprint`, `kind`,
//! `interface`, `group`, `anchor`, and `side`. The first three say which parts a row is for, as
//! in `--model-map`. `interface` is a JSON file, looked up from the table's own folder, that
//! names the positions of the contacts. docs/board-data.md explains both files.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use board_model::{Note, Severity, Side};
use serde_json::Value;

use crate::model_map::{named, records, Pattern};

const MOST_BYTES: u64 = 4 << 20;
const MOST_INTERFACE_BYTES: u64 = 1 << 20;
const MOST_INTERFACES: usize = 200;
const MOST_POSITIONS: usize = 1000;
/// The longest name of an interface or a position, in bytes.
const MOST_NAME: usize = 64;
const MOST_CELL: usize = 200;
/// Positions farther out than this (mm) are taken for a mistake.
const MOST_REACH: f64 = 1000.0;
/// The least distance between two positions, in mm.
const LEAST_APART: f64 = 0.1;
const SEEN: &str = "looking down onto the socket";

const COLUMNS: [&str; 8] = [
    "board",
    "reference",
    "footprint",
    "kind",
    "interface",
    "group",
    "anchor",
    "side",
];

/// The contacts that a socket and its plug share. X counts to the right and Y up, seen looking
/// down onto the socket.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Interface {
    pub name: String,
    /// Sorted by name.
    pub names: Vec<String>,
    /// The place of each name, in the same order.
    pub at: Vec<[f64; 2]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    Socket,
    Plug,
}

/// The pad (`PAD` or `REF.PAD`) that lies on one position, by its index.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Anchor {
    pub pad: String,
    pub position: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Row {
    /// The line of the table it starts on.
    pub line: usize,
    board: Pattern,
    reference: Pattern,
    footprint: Pattern,
    pub kind: Kind,
    /// An index into [`ModuleMap::interfaces`].
    pub interface: usize,
    /// Empty when each part stands by itself.
    pub group: String,
    pub anchor: Option<Anchor>,
    pub side: Option<Side>,
}

impl Row {
    /// Whether another row names the same part in the same words.
    fn same_part(&self, other: &Row) -> bool {
        (&self.board, &self.reference, &self.footprint)
            == (&other.board, &other.reference, &other.footprint)
    }

    /// Whether another row makes the same socket or plug of the same part.
    fn repeats(&self, other: &Row) -> bool {
        (self.kind, self.interface, &self.group) == (other.kind, other.interface, &other.group)
    }

    fn matches(&self, reference: &str, footprint: &str) -> bool {
        self.reference.matches(reference) && self.footprint.matches(footprint)
    }
}

/// The rows of a table and the interfaces they name.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModuleMap {
    rows: Vec<Row>,
    pub(crate) interfaces: Vec<Interface>,
    /// The table and the interface files.
    files: Vec<PathBuf>,
    /// Columns we do not use, as the table names them.
    pub(crate) unused: Vec<String>,
}

fn read_text(path: &Path, most: u64) -> Result<String, String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(most.saturating_add(1)).read_to_string(&mut text))
        .map_err(|e| e.to_string())?;
    if text.len() as u64 > most {
        return Err(format!("it is larger than {most} bytes"));
    }
    Ok(text)
}

fn short(text: &str) -> String {
    text.chars().take(80).collect()
}

/// A cell that is a plain name.
fn name_cell(what: &str, cell: &str) -> Result<String, String> {
    if cell.chars().count() > MOST_CELL {
        return Err(format!("{what} is longer than {MOST_CELL} characters"));
    }
    Ok(cell.to_string())
}

impl ModuleMap {
    /// Reads a table and the interface files that it names.
    pub fn read(path: &Path) -> Result<Self, String> {
        let folder = path.parent().unwrap_or(Path::new(""));
        let mut map = read_text(path, MOST_BYTES)
            .and_then(|text| Self::parse(&text, &mut |file| Interface::read(&folder.join(file))))
            .map_err(|e| format!("module map {}: {e}", path.display()))?;
        map.files = std::iter::once(path.to_path_buf())
            .chain(map.files.iter().map(|file| folder.join(file)))
            .collect();
        Ok(map)
    }

    /// The table and the interface files, so that no output replaces one of them.
    pub(crate) fn files(&self) -> &[PathBuf] {
        &self.files
    }

    /// `interface` reads an interface file by the name in the table.
    fn parse(
        text: &str,
        interface: &mut dyn FnMut(&str) -> Result<Interface, String>,
    ) -> Result<Self, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut lines = records(text)?.into_iter();
        let (_, header) = lines.next().ok_or("it is empty")?;
        let header: Vec<String> = header.iter().map(|c| c.trim().to_lowercase()).collect();
        let mut seen = BTreeSet::new();
        for name in header.iter().filter(|n| COLUMNS.contains(&n.as_str())) {
            if !seen.insert(name.as_str()) {
                return Err(format!("it has two columns named {name:?}"));
            }
        }
        for needed in ["kind", "interface"] {
            if !seen.contains(needed) {
                return Err(format!("its first line names no column {needed:?}"));
            }
        }
        if !seen.contains("reference") && !seen.contains("footprint") {
            return Err(
                "its first line names none of the columns \"reference\" and \"footprint\"".into(),
            );
        }
        let mut map = ModuleMap {
            unused: header
                .iter()
                .filter(|n| !n.is_empty() && !COLUMNS.contains(&n.as_str()))
                .cloned()
                .collect(),
            ..ModuleMap::default()
        };
        let mut known = BTreeMap::new();
        for (line, cells) in lines {
            let row = map.row(line, &header, &cells, &mut known, interface);
            map.rows.push(row.map_err(|e| format!("line {line}: {e}"))?);
        }
        for same in map.rows.chunk_by(Row::same_part) {
            for (i, row) in same.iter().enumerate() {
                if let Some(first) = same.iter().take(i).find(|other| row.repeats(other)) {
                    return Err(format!(
                        "line {}: it repeats line {}: the same part, kind, interface, and group",
                        row.line, first.line
                    ));
                }
            }
        }
        Ok(map)
    }

    fn row(
        &mut self,
        line: usize,
        header: &[String],
        cells: &[String],
        known: &mut BTreeMap<String, usize>,
        read: &mut dyn FnMut(&str) -> Result<Interface, String>,
    ) -> Result<Row, String> {
        if cells.len() > header.len() {
            return Err(format!(
                "it has {} cells, and the first line names {} columns",
                cells.len(),
                header.len()
            ));
        }
        let cell = |name: &str| {
            header
                .iter()
                .position(|h| h == name)
                .and_then(|i| cells.get(i))
                .map_or("", |c| c.trim())
        };
        if cell("reference").is_empty() && cell("footprint").is_empty() {
            return Err("it names no reference or footprint".into());
        }
        let kind = match cell("kind").to_lowercase().as_str() {
            "socket" => Kind::Socket,
            "plug" => Kind::Plug,
            other => {
                return Err(format!(
                    "kind is {:?}, not \"socket\" or \"plug\"",
                    short(other)
                ))
            }
        };
        let side = match cell("side").to_lowercase().as_str() {
            "" => None,
            "top" => Some(Side::Top),
            "bottom" => Some(Side::Bottom),
            other => {
                return Err(format!(
                    "side is {:?}, not \"top\" or \"bottom\"",
                    short(other)
                ))
            }
        };
        let file = cell("interface");
        if file.is_empty() {
            return Err("it names no interface file".into());
        }
        let interface = match known.get(file) {
            Some(index) => *index,
            None => {
                if self.interfaces.len() >= MOST_INTERFACES {
                    return Err(format!("more than {MOST_INTERFACES} interface files"));
                }
                let found = read(file).map_err(|e| format!("interface {}: {e}", short(file)))?;
                let index = self.interfaces.len();
                self.interfaces.push(found);
                self.files.push(PathBuf::from(file));
                known.insert(file.to_string(), index);
                index
            }
        };
        let anchor = match cell("anchor") {
            "" => None,
            text => Some(self.anchor(text, interface)?),
        };
        Ok(Row {
            line,
            board: Pattern::new(cell("board"))?,
            reference: Pattern::new(cell("reference"))?,
            footprint: Pattern::new(cell("footprint"))?,
            kind,
            interface,
            group: name_cell("group", cell("group"))?,
            anchor,
            side,
        })
    }

    fn anchor(&self, text: &str, interface: usize) -> Result<Anchor, String> {
        let text = name_cell("anchor", text)?;
        let (pad, position) = text
            .split_once('=')
            .map(|(pad, position)| (pad.trim(), position.trim()))
            .filter(|(pad, position)| !pad.is_empty() && !position.is_empty())
            .ok_or_else(|| {
                format!(
                    "anchor is {:?}, not PAD=POSITION or REF.PAD=POSITION",
                    short(&text)
                )
            })?;
        let interface = self.interfaces.get(interface).ok_or("no interface")?;
        let index = interface
            .names
            .iter()
            .position(|name| name == position)
            .ok_or_else(|| {
                format!(
                    "anchor names {:?}, which is no position of {}",
                    short(position),
                    interface.name
                )
            })?;
        Ok(Anchor {
            pad: pad.to_string(),
            position: index,
        })
    }

    /// The rows that may be for this board, by the board file's own name.
    pub(crate) fn rows_for(&self, file: &str) -> Vec<&Row> {
        let file = file.to_lowercase();
        let rows = self.rows.iter();
        rows.filter(|row| row.board.matches(&file)).collect()
    }

    /// The first row of `rows` that matches the part, with those right after it that name the
    /// same part in the same words.
    pub(crate) fn rows_of<'a>(
        rows: &'a [&'a Row],
        reference: &str,
        footprint: &str,
    ) -> &'a [&'a Row] {
        let [reference, footprint] = [reference, footprint].map(|t| t.trim().to_lowercase());
        rows.iter()
            .position(|row| row.matches(&reference, &footprint))
            .and_then(|i| rows.get(i..))
            .and_then(|rows| rows.chunk_by(|a, b| a.same_part(b)).next())
            .unwrap_or_default()
    }

    /// What to say about a table given with a board of a format in which we do not look for
    /// sockets.
    pub(crate) fn not_looked_for(format: &str) -> Option<Note> {
        (!crate::board_data::looks_beyond_leds(format)).then(|| Note {
            severity: Severity::Info,
            message: "The user's module map is not used: files of this format do not give us the \
                      parts with their pads"
                .into(),
        })
    }

    /// What the table holds that this board did not use. `used` has the lines that some part
    /// took.
    pub(crate) fn leftovers(&self, rows: &[&Row], used: &BTreeSet<usize>) -> Vec<String> {
        let mut out = Vec::new();
        if used.is_empty() {
            out.push("No row of the user's module map matches a part of this board".to_string());
        } else {
            let left: Vec<String> = rows
                .iter()
                .filter(|row| !used.contains(&row.line))
                .map(|row| row.line.to_string())
                .collect();
            if !left.is_empty() {
                out.push(format!(
                    "{} row(s) of the user's module map were used for no part of this board, at \
                     line(s) {}",
                    left.len(),
                    named(&left)
                ));
            }
        }
        if !self.unused.is_empty() {
            out.push(format!(
                "Columns of the user's module map that we do not use: {}",
                named(&self.unused)
            ));
        }
        out
    }
}

/// The first name that one object of a JSON text gives twice; the JSON reader would silently
/// keep the last. `text` is valid JSON.
fn repeated_name(text: &str) -> Option<String> {
    let mut open: Vec<BTreeSet<String>> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(['{', '}', '"']) {
        let tail = rest.get(at..)?;
        if let Some(after) = tail.strip_prefix('{') {
            open.push(BTreeSet::new());
            rest = after;
        } else if let Some(after) = tail.strip_prefix('}') {
            open.pop();
            rest = after;
        } else {
            let mut texts = serde_json::Deserializer::from_str(tail).into_iter::<String>();
            let name = texts.next()?.ok()?;
            rest = tail.get(texts.byte_offset()..)?;
            // A text before a colon is a name.
            if rest.trim_start().starts_with(':') && !open.last_mut()?.insert(name.clone()) {
                return Some(name);
            }
        }
    }
    None
}

impl Interface {
    fn read(path: &Path) -> Result<Self, String> {
        Self::parse(&read_text(path, MOST_INTERFACE_BYTES)?)
    }

    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let data: Value =
            serde_json::from_str(text).map_err(|e| format!("it is not JSON that we read: {e}"))?;
        if let Some(name) = repeated_name(text) {
            return Err(format!("it gives {:?} twice", short(&name)));
        }
        let name_of = |what: &str, name: &str| {
            if name.trim().is_empty() || name.len() > MOST_NAME {
                return Err(format!(
                    "{what} {:?} is empty or longer than {MOST_NAME} bytes",
                    short(name)
                ));
            }
            Ok(name.to_string())
        };
        let text_at = |key: &str| data.get(key).and_then(Value::as_str);
        let name = name_of(
            "the name",
            text_at("interface").ok_or("it has no name in \"interface\"")?,
        )?;
        for (key, wanted) in [("units", "mm"), ("seen", SEEN)] {
            if text_at(key) != Some(wanted) {
                return Err(format!("its {key:?} is not {wanted:?}"));
            }
        }
        let positions = data
            .get("positions")
            .and_then(Value::as_object)
            .filter(|p| !p.is_empty())
            .ok_or("it has no \"positions\"")?;
        if positions.len() > MOST_POSITIONS {
            return Err(format!("it has more than {MOST_POSITIONS} positions"));
        }
        let mut found = BTreeMap::new();
        for (key, value) in positions {
            let at = value
                .get("at")
                .and_then(Value::as_array)
                .and_then(|at| match at.as_slice() {
                    [x, y] => Some([x.as_f64()?, y.as_f64()?]),
                    _ => None,
                })
                .filter(|at| at.iter().all(|v| v.is_finite() && v.abs() <= MOST_REACH))
                .ok_or_else(|| {
                    format!(
                        "position {:?}: \"at\" is not two numbers from -{MOST_REACH} to \
                         {MOST_REACH}",
                        short(key)
                    )
                })?;
            found.insert(name_of("the position name", key)?, at);
        }
        let mut before: Vec<(&String, [f64; 2])> = Vec::new();
        for (name, &[x, y]) in &found {
            let near = |(_, [bx, by]): &&(&String, [f64; 2])| {
                // Decimals such as 0.1 are not exact in binary.
                (x - bx).hypot(y - by) < LEAST_APART - 1e-9
            };
            if let Some((other, _)) = before.iter().find(near) {
                return Err(format!(
                    "positions {other:?} and {name:?} are less than {LEAST_APART} mm apart"
                ));
            }
            before.push((name, [x, y]));
        }
        let (names, at) = found.into_iter().unzip();
        Ok(Interface { name, names, at })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;

    const PAIR: &str = r#"{"interface": "pair", "units": "mm", "note": "ours",
        "seen": "looking down onto the socket",
        "positions": {"EN": {"at": [0, 0]}, "GND": {"at": [2.54, -1], "use": "ground"}}}"#;

    fn map(text: &str) -> Result<ModuleMap, String> {
        ModuleMap::parse(text, &mut |file| match file {
            "pair.json" => Interface::parse(PAIR),
            _ => Err("no such file".into()),
        })
    }

    #[test]
    fn a_table_is_read_in_any_order_of_columns() {
        let text = "Interface,kind,reference,side,anchor,group,maker\n\
                    # ours\n\
                    pair.json,Socket,J1,,J1.1=EN,X,us\n\
                    pair.json,plug,J1,Bottom,,,\n\
                    pair.json,socket,J*,top,,,\n";
        let map = map(text).unwrap();
        assert_eq!(map.unused, ["maker"]);
        assert_eq!(map.interfaces.len(), 1);
        let rows = map.rows_for("any.kicad_pcb");
        // A stacking header is both.
        let both = ModuleMap::rows_of(&rows, "j1", "");
        assert_eq!(both.len(), 2);
        assert_eq!((both[0].kind, both[0].side), (Kind::Socket, None));
        let anchor = both[0].anchor.as_ref().unwrap();
        assert_eq!((anchor.pad.as_str(), anchor.position), ("J1.1", 0));
        assert_eq!(
            (both[1].kind, both[1].side),
            (Kind::Plug, Some(Side::Bottom))
        );
        assert_eq!(ModuleMap::rows_of(&rows, "J2", "").len(), 1);
        assert!(ModuleMap::rows_of(&rows, "R1", "").is_empty());
        let said = map.leftovers(&rows, &BTreeSet::from([3, 4]));
        assert!(said[0].ends_with("at line(s) 5"), "{said:?}");
        assert!(said[1].ends_with("that we do not use: maker"), "{said:?}");
    }

    #[test]
    fn a_wrong_table_is_refused_with_its_line() {
        let group = "g".repeat(201);
        let long = format!("reference,kind,interface,group\nJ1,plug,pair.json,{group}\n");
        for (text, wanted) in [
            ("", "it is empty"),
            ("reference,kind\n", "no column \"interface\""),
            ("reference,interface\n", "no column \"kind\""),
            ("kind,interface\n", "names none of the columns"),
            ("kind,interface,kind\n", "two columns named \"kind\""),
            (
                "reference,kind,interface\n,plug,pair.json\n",
                "line 2: it names no reference or footprint",
            ),
            (
                "reference,kind,interface\n\nJ1,hole,pair.json\n",
                "line 3: kind is \"hole\"",
            ),
            (
                "reference,kind,interface\nJ1,plug,\n",
                "line 2: it names no interface file",
            ),
            (
                "reference,kind,interface\nJ1,plug,x.json\n",
                "line 2: interface x.json: no such file",
            ),
            (
                "reference,kind,interface,side\nJ1,plug,pair.json,left\n",
                "line 2: side is \"left\"",
            ),
            (
                "reference,kind,interface,anchor\nJ1,plug,pair.json,1\n",
                "line 2: anchor is \"1\"",
            ),
            (
                "reference,kind,interface,anchor\nJ1,plug,pair.json,1=STEP\n",
                "line 2: anchor names \"STEP\", which is no position of pair",
            ),
            (
                "reference,kind,interface\nJ1,plug,pair.json,1\n",
                "line 2: it has 4 cells",
            ),
            (
                "reference,kind,interface\nJ1,plug,pair.json\nj1,Plug,pair.json\n",
                "line 3: it repeats line 2",
            ),
            (long.as_str(), "line 2: group is longer"),
        ] {
            let error = map(text).unwrap_err();
            assert!(error.contains(wanted), "{text:?}: {error}");
        }
    }

    #[test]
    fn an_interface_file_is_read_and_a_wrong_one_is_refused() {
        let pair = Interface::parse(PAIR).unwrap();
        assert_eq!((pair.name.as_str(), pair.names.len()), ("pair", 2));
        assert_eq!(pair.at[1], [2.54, -1.0]);
        let long = "x".repeat(65);
        for (from, to, wanted) in [
            ("{\"interface", "[\"interface", "not JSON"),
            ("\"mm\"", "\"inch\"", "\"units\" is not \"mm\""),
            ("looking down onto", "from below", "\"seen\" is not"),
            ("\"interface\"", "\"name\"", "no name in \"interface\""),
            ("\"pair\"", "\"\"", "is empty or longer"),
            ("\"positions\"", "\"places\"", "no \"positions\""),
            ("\"GND\"", "\"EN\"", "it gives \"EN\" twice"),
            ("\"GND\"", "\"\\u0045N\"", "it gives \"EN\" twice"),
            ("[2.54, -1]", "[2.54]", "\"at\" is not two numbers"),
            ("[2.54, -1]", "[2.54, null]", "\"at\" is not two numbers"),
            ("[2.54, -1]", "[1e9, 0]", "\"at\" is not two numbers"),
            ("[2.54, -1]", "[1e999, 0]", "not JSON"),
            ("[2.54, -1]", "[0.05, 0.05]", "less than 0.1 mm apart"),
            ("GND", long.as_str(), "longer than 64 bytes"),
        ] {
            let error = Interface::parse(&PAIR.replacen(from, to, 1)).unwrap_err();
            assert!(error.contains(wanted), "{from} -> {to}: {error}");
        }
        assert!(Interface::parse(&PAIR.replacen("[2.54, -1]", "[0.1, 0]", 1)).is_ok());
        // A name may come again in another object, and a text that is no name may repeat one.
        assert_eq!(
            repeated_name(r#"{"a": {"a": "a"}, "b": ["a", {"a": 1}]}"#),
            None
        );
        let many: Vec<String> = (0..1001)
            .map(|i| format!("\"{i}\": {{\"at\": [{}, {}]}}", i % 40, i / 40))
            .collect();
        let start = PAIR.find("{\"EN").unwrap();
        let text = format!("{}{{{}}}}}", &PAIR[..start], many.join(","));
        let error = Interface::parse(&text).unwrap_err();
        assert!(error.contains("more than 1000 positions"), "{error}");
    }

    #[test]
    fn files_that_are_too_large_or_missing_are_refused_by_name() {
        let folder = std::env::temp_dir().join(format!("module-map-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let table = folder.join("modules.csv");
        std::fs::write(&table, "reference,kind,interface\nJ1,plug,pair.json\n").unwrap();
        let missing = ModuleMap::read(&table).unwrap_err();
        std::fs::write(folder.join("pair.json"), " ".repeat((1 << 20) + 1)).unwrap();
        let large = ModuleMap::read(&table).unwrap_err();
        std::fs::write(folder.join("pair.json"), PAIR).unwrap();
        let good = ModuleMap::read(&table);
        std::fs::remove_dir_all(&folder).unwrap();
        for (error, wanted) in [(missing, "line 2"), (large, "larger than 1048576 bytes")] {
            assert!(error.contains("modules.csv"), "{error}");
            assert!(error.contains("interface pair.json"), "{error}");
            assert!(error.contains(wanted), "{error}");
        }
        let files = good.unwrap().files;
        assert_eq!(files, [table, folder.join("pair.json")]);
    }
}
