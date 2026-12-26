//! `--model-map FILE.csv`: a person's own table of which STEP file each part gets.
//!
//! The first line names the columns, in any order: `board`, `reference`, `footprint`, `value`,
//! `model`, `dx`, `dy`, `dz`, `rx`, `ry`, and `rz`. An empty cell in the first four matches every
//! part; `*` stands for any text, and case does not count. The first row that matches a part
//! gives its model, whatever the board file says. Rows right after it with the same first four
//! cells add further models to the same part. `model` is a STEP file, looked up from the
//! table's own folder; `none`, or an empty cell, is for a part that has no body, such as a logo. The model is turned
//! about its X, then Y, then Z axis (degrees, counter-clockwise), and then moved (mm), in the
//! part's own frame: Z points away from the board.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

use board_model::{EmbeddedModel, ModelRef, ModelSource, Note, ReadOutcome, Severity};

/// The largest table, the most rows, and the most characters of a pattern.
const MOST_BYTES: u64 = 4 << 20;
const MOST_ROWS: usize = 20_000;
const MOST_PATTERN: usize = 200;
/// The most names a note lists.
const MOST_NAMES: usize = 20;
/// The most models one part gets.
const MOST_MODELS: usize = 64;
/// Moves farther than this (mm) are taken for a mistake.
const MOST_MOVE: f64 = 1000.0;

const PLACES: [&str; 6] = ["dx", "dy", "dz", "rx", "ry", "rz"];

/// A cell to compare with: texts between the `*`s, in lower case. `None` matches everything.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pattern(Option<Vec<String>>);

impl Pattern {
    pub(crate) fn new(cell: &str) -> Result<Self, String> {
        let cell = cell.trim().to_lowercase();
        if cell.chars().count() > MOST_PATTERN {
            return Err(format!("a cell is longer than {MOST_PATTERN} characters"));
        }
        Ok(Pattern(
            (!cell.is_empty()).then(|| cell.split('*').map(str::to_string).collect()),
        ))
    }

    /// `text` is in lower case.
    pub(crate) fn matches(&self, text: &str) -> bool {
        let Some(parts) = &self.0 else {
            return true;
        };
        let Some((first, rest)) = parts.split_first() else {
            return true;
        };
        let Some((last, middle)) = rest.split_last() else {
            return text == first;
        };
        let Some(mut left) = text
            .strip_prefix(first.as_str())
            .and_then(|t| t.strip_suffix(last.as_str()))
        else {
            return false;
        };
        for part in middle {
            let Some((_, after)) = left.split_once(part.as_str()) else {
                return false;
            };
            left = after;
        }
        true
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    /// The line of the table it starts on.
    line: usize,
    board: Pattern,
    reference: Pattern,
    footprint: Pattern,
    value: Pattern,
    /// `None` for a part without a body.
    model: Option<PathBuf>,
    offset: [f64; 3],
    turn: [f64; 3],
}

impl Row {
    /// Whether another row names the same part in the same words.
    fn same_part(&self, other: &Row) -> bool {
        let key = |r: &Row| {
            let Row {
                board,
                reference,
                footprint,
                value,
                ..
            } = r;
            [board, reference, footprint, value].map(|p| p.0.clone())
        };
        key(self) == key(other)
    }
}

/// The rows of a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ModelMap {
    rows: Vec<Row>,
    /// Columns we do not use, as the table names them.
    unused: Vec<String>,
}

/// Splits a table into records of cells, each with the line it starts on. A cell in quotes may
/// hold commas, line ends, and doubled quotes.
pub(crate) fn records(text: &str) -> Result<Vec<(usize, Vec<String>)>, String> {
    let mut out = Vec::new();
    let (mut line, mut start) = (1_usize, 1_usize);
    let (mut cells, mut cell) = (Vec::new(), String::new());
    let mut quoted = false;
    let mut letters = text.chars().peekable();
    while let Some(c) = letters.next() {
        if c == '\n' {
            line = line.saturating_add(1);
        }
        match c {
            // A line that starts with # says nothing, whatever follows. A quoted # is a letter
            // of its cell.
            '#' if !quoted && cells.is_empty() && cell.trim().is_empty() => {
                cell.clear();
                while letters.next_if(|&next| next != '\n').is_some() {}
            }
            '"' if quoted && letters.peek() == Some(&'"') => {
                cell.push('"');
                letters.next();
            }
            '"' if quoted => quoted = false,
            _ if quoted => cell.push(c),
            '"' if cell.trim().is_empty() => {
                cell.clear();
                quoted = true;
            }
            ',' => cells.push(std::mem::take(&mut cell)),
            '\r' if letters.peek() == Some(&'\n') => {}
            '\n' => {
                cells.push(std::mem::take(&mut cell));
                out.push((start, std::mem::take(&mut cells)));
                start = line;
                if out.len() > MOST_ROWS {
                    return Err(format!("it has more than {MOST_ROWS} lines"));
                }
            }
            _ => cell.push(c),
        }
    }
    if quoted {
        return Err(format!("line {start}: a quote is not closed"));
    }
    if !cell.is_empty() || !cells.is_empty() {
        cells.push(cell);
        out.push((start, cells));
    }
    // An empty line says nothing.
    out.retain(|(_, cells)| cells.iter().any(|c| !c.trim().is_empty()));
    Ok(out)
}

/// The text of a table, whose kind `what` names in an error.
pub(crate) fn text_of(path: &Path, what: &str) -> Result<String, String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|f| {
            f.take(MOST_BYTES.saturating_add(1))
                .read_to_string(&mut text)
        })
        .map_err(|e| format!("{what} {}: {e}", path.display()))?;
    if text.len() as u64 > MOST_BYTES {
        return Err(format!(
            "{what} {}: it is larger than {MOST_BYTES} bytes",
            path.display()
        ));
    }
    Ok(text)
}

impl ModelMap {
    /// Reads a table from a file.
    pub fn read(path: &Path) -> Result<Self, String> {
        let text = text_of(path, "model map")?;
        let folder = path.parent().unwrap_or(Path::new(""));
        Self::parse(&text, folder).map_err(|e| format!("model map {}: {e}", path.display()))
    }

    fn parse(text: &str, folder: &Path) -> Result<Self, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut lines = records(text)?.into_iter();
        let (_, header) = lines.next().ok_or("it is empty")?;
        let header: Vec<String> = header.iter().map(|c| c.trim().to_lowercase()).collect();
        let known = |name: &str| {
            ["board", "reference", "footprint", "value", "model"].contains(&name)
                || PLACES.contains(&name)
        };
        let mut seen = BTreeSet::new();
        for name in header.iter().filter(|n| known(n)) {
            if !seen.insert(name.as_str()) {
                return Err(format!("it has two columns named {name:?}"));
            }
        }
        if !seen.contains("model") {
            return Err("its first line names no column \"model\"".into());
        }
        if !["reference", "footprint", "value"]
            .iter()
            .any(|n| seen.contains(n))
        {
            return Err(
                "its first line names none of the columns \"reference\", \"footprint\", and \
                 \"value\""
                    .into(),
            );
        }
        let unused = header
            .iter()
            .filter(|n| !n.is_empty() && !known(n))
            .cloned()
            .collect();
        let mut rows = Vec::new();
        for (line, cells) in lines {
            let row = row(line, &header, &cells, folder);
            rows.push(row.map_err(|e| format!("line {line}: {e}"))?);
        }
        for same in rows.chunk_by(Row::same_part) {
            if let Some(row) = same.get(MOST_MODELS) {
                return Err(format!(
                    "line {}: more than {MOST_MODELS} models for the same part",
                    row.line
                ));
            }
        }
        Ok(ModelMap { rows, unused })
    }

    /// Gives each part of the board the model of the first row that matches it. `file` is the
    /// board file's own name, for the column `board`. A file that cannot be read is an error:
    /// the person asked for it by name.
    pub fn apply(&self, file: &str, outcome: &mut ReadOutcome) -> Result<(), String> {
        let file = file.to_lowercase();
        let rows: Vec<&Row> = self
            .rows
            .iter()
            .filter(|r| r.board.matches(&file))
            .collect();
        let mut budget = board_model::MAX_INPUT_BYTES;
        // The id and name of each file, so that it is read once.
        let mut files: BTreeMap<&Path, (String, String)> = BTreeMap::new();
        let (mut given, mut bare) = (Vec::new(), Vec::new());
        // The lines of the table that some part took.
        let mut used = BTreeSet::new();
        for part in &mut outcome.board.components {
            let [reference, footprint, value] =
                [&part.designator, &part.footprint, &part.comment].map(|t| t.trim().to_lowercase());
            let found = rows.iter().position(|r| {
                r.reference.matches(&reference)
                    && r.footprint.matches(&footprint)
                    && r.value.matches(&value)
            });
            let Some(rows) = found.and_then(|i| rows.get(i..)) else {
                continue;
            };
            let same = rows
                .chunk_by(|a, b| a.same_part(b))
                .next()
                .unwrap_or_default();
            used.extend(same.iter().map(|row| row.line));
            part.hidden_models.clear();
            part.models.clear();
            for (i, row) in same.iter().enumerate() {
                let Some(path) = row.model.as_deref() else {
                    continue;
                };
                // Two parts may share a reference, and each have its row: the same model at the
                // same place is there once.
                let again =
                    |r: &&Row| (&r.model, r.offset, r.turn) == (&row.model, row.offset, row.turn);
                if same.iter().take(i).any(again) {
                    continue;
                }
                let (id, name) = match files.get(path) {
                    Some(known) => known.clone(),
                    None => {
                        let (name, step) = crate::linked::step_at(path, &mut budget)
                            .filter(|(_, step)| crate::linked::is_step(step))
                            .ok_or_else(|| {
                                format!(
                                    "model map line {}: {} is not a STEP file that can be read",
                                    row.line,
                                    path.display()
                                )
                            })?;
                        let id = crate::linked::user_model_id(files.len(), &name);
                        outcome.models.push(EmbeddedModel {
                            id: id.clone(),
                            name: name.clone(),
                            step,
                        });
                        files.insert(path, (id.clone(), name.clone()));
                        (id, name)
                    }
                };
                part.models.push(ModelRef {
                    scale: [1.0; 3],
                    name,
                    source: ModelSource::Embedded { id },
                    offset: row.offset,
                    rotation_deg: row.turn,
                    color: None,
                    opacity: None,
                });
            }
            part.models_hidden = part.models.is_empty();
            if part.models_hidden {
                bare.push(part.designator.clone());
            } else {
                given.push(part.designator.clone());
            }
        }
        let mut say = |message: String| {
            outcome.notes.push(Note {
                severity: Severity::Info,
                message,
            });
        };
        if !given.is_empty() {
            say(format!(
                "{} part(s) got their 3D model from the user's model map: {}",
                given.len(),
                named(&given)
            ));
        }
        if !bare.is_empty() {
            say(format!(
                "{} part(s) have no 3D body, as the user's model map says: {}",
                bare.len(),
                named(&bare)
            ));
        }
        if given.is_empty() && bare.is_empty() {
            say("No row of the user's model map matches a part of this board".into());
        } else {
            let unused: Vec<String> = rows
                .iter()
                .filter(|row| !used.contains(&row.line))
                .map(|row| row.line.to_string())
                .collect();
            if !unused.is_empty() {
                say(format!(
                    "{} row(s) of the user's model map were used for no part of this board, at \
                     line(s) {}",
                    unused.len(),
                    named(&unused)
                ));
            }
        }
        if !self.unused.is_empty() {
            say(format!(
                "Columns of the user's model map that we do not use: {}",
                named(&self.unused)
            ));
        }
        Ok(())
    }
}

/// The board file's own name, for the column `board`.
pub fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub(crate) fn named(names: &[String]) -> String {
    let mut shown: Vec<String> = names.iter().take(MOST_NAMES).cloned().collect();
    let more = names.len().saturating_sub(MOST_NAMES);
    if more > 0 {
        shown.push(format!("{more} more"));
    }
    board_model::english_list(&shown, board_model::Conjunction::And)
}

fn row(line: usize, header: &[String], cells: &[String], folder: &Path) -> Result<Row, String> {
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
    let number = |name: &str| -> Result<f64, String> {
        let text = cell(name);
        if text.is_empty() {
            return Ok(0.0);
        }
        text.parse::<f64>()
            .ok()
            .filter(|v| v.is_finite() && v.abs() <= MOST_MOVE)
            .ok_or_else(|| {
                let short: String = text.chars().take(40).collect();
                format!("{name} is {short:?}, not a number from -{MOST_MOVE} to {MOST_MOVE}")
            })
    };
    if ["reference", "footprint", "value"]
        .iter()
        .all(|n| cell(n).is_empty())
    {
        return Err("it names no reference, footprint, or value".into());
    }
    let model = match cell("model") {
        none if none.is_empty() || none.eq_ignore_ascii_case("none") => None,
        // A link in a board may name a mesh beside its STEP file. A line of this table names the
        // very file that it means.
        file if crate::linked::stem_of_mesh(file).is_some() => {
            let short: String = file.chars().take(80).collect();
            return Err(format!("model is {short:?}, a mesh: name a STEP file"));
        }
        file => Some(folder.join(file)),
    };
    let [dx, dy, dz, rx, ry, rz] = PLACES;
    Ok(Row {
        line,
        board: Pattern::new(cell("board"))?,
        reference: Pattern::new(cell("reference"))?,
        footprint: Pattern::new(cell("footprint"))?,
        value: Pattern::new(cell("value"))?,
        model,
        offset: [number(dx)?, number(dy)?, number(dz)?],
        turn: [number(rx)?, number(ry)?, number(rz)?],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use board_model::{Placement, Point, Side};

    fn map(text: &str) -> Result<ModelMap, String> {
        ModelMap::parse(text, Path::new("lib"))
    }

    fn matches(pattern: &str, text: &str) -> bool {
        Pattern::new(pattern).unwrap().matches(text)
    }

    #[test]
    fn a_star_stands_for_any_text() {
        assert!(matches("", "anything"));
        assert!(matches("1X04", "1x04"));
        assert!(!matches("1X04", "1x04-s"));
        assert!(matches("1x0*", "1x04-s"));
        assert!(matches("*usb*b*", "conn-usb-mini-b-smd"));
        assert!(!matches("*usb*b", "conn-usb-mini"));
        // The text before and after the star may not be the same letters.
        assert!(!matches("aba*aba", "aba"));
        assert!(matches("*", ""));
    }

    #[test]
    fn a_table_is_read_with_quotes_comments_and_any_order_of_columns() {
        let text = "\u{feff}Model,Footprint,VALUE,rz,maker\r\n\
                    # my parts\r\n\
                    \r\n\
                    \"a, b.step\",\"say \"\"hi\"\"\",,90\r\n\
                    none,LOGO*\r\n\
                    ,TP-*\r\n";
        let map = map(text).unwrap();
        assert_eq!(map.unused, ["maker"]);
        let [first, second, third] = map.rows.as_slice() else {
            panic!("{map:?}")
        };
        assert_eq!(first.model, Some(Path::new("lib").join("a, b.step")));
        assert!(first.footprint.matches("say \"hi\""));
        assert_eq!((first.turn, first.offset), ([0.0, 0.0, 90.0], [0.0; 3]));
        assert_eq!((second.model.as_ref(), second.line), (None, 5));
        assert_eq!((third.model.as_ref(), third.line), (None, 6));
    }

    #[test]
    fn only_a_hash_that_starts_a_line_and_is_not_quoted_is_a_comment() {
        let table = map("reference,footprint,value,model\n\
             # 1, \"not closed\n\
             \x20 # more\n\
             \"#PWR01\",,,none\n\
             ,,\"#6-32 nut\",none\n\
             R1,,#2,none\n")
        .unwrap();
        let lines: Vec<usize> = table.rows.iter().map(|r| r.line).collect();
        assert_eq!(lines, [4, 5, 6]);
    }

    #[test]
    fn a_mesh_is_refused_with_its_line() {
        for name in ["part.stl", "part.WRL", "a/part.wrz", "part.obj", "part.glb"] {
            let error = map(&format!("reference,model\nR1,ok.step\nR2,{name}\n")).unwrap_err();
            assert!(
                error.contains("line 3") && error.contains("mesh"),
                "{error}"
            );
        }
    }

    #[test]
    fn one_part_gets_only_so_many_models() {
        let table = |rows: usize| format!("model,value\n{}", "a.step,x\n".repeat(rows));
        assert_eq!(map(&table(64)).unwrap().rows.len(), 64);
        let error = map(&table(65)).unwrap_err();
        assert!(error.starts_with("line 66: more than 64"), "{error}");
    }

    #[test]
    fn a_wrong_table_is_refused_with_its_line() {
        for (text, wanted) in [
            ("", "it is empty"),
            ("footprint,value\n", "no column \"model\""),
            ("model,dx\n", "names none of the columns"),
            ("model,value,value\n", "two columns named \"value\""),
            ("model,value\na.step\n", "line 2: it names no reference"),
            ("model,value,dx\na.step,x,far\n", "line 2: dx is \"far\""),
            ("model,value,dx\na.step,x,NaN\n", "line 2: dx is"),
            ("model,value,dx\na.step,x,1e9\n", "line 2: dx is"),
            ("model,value\na.step,x,1\n", "line 2: it has 3 cells"),
            ("model,value\n\"a.step,x\n", "line 2: a quote is not closed"),
        ] {
            let error = map(text).unwrap_err();
            assert!(error.contains(wanted), "{text:?}: {error}");
        }
    }

    fn part(designator: &str, footprint: &str, value: &str) -> Placement {
        Placement {
            designator: designator.into(),
            footprint: footprint.into(),
            comment: value.into(),
            at: Point::default(),
            rotation_deg: 0.0,
            side: Side::Top,
            models: Vec::new(),
            models_hidden: false,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            fitted: true,
            height: None,
            properties: Default::default(),
        }
    }

    #[test]
    fn the_first_row_that_matches_gives_the_model() {
        let folder = std::env::temp_dir().join(format!("model-map-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let step = "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\nENDSEC;\nEND-ISO-10303-21;\n";
        std::fs::write(folder.join("plug.step"), step).unwrap();
        let table = "board,reference,footprint,value,model,dx,rz\n\
                     other.brd,,,*,missing.step,,\n\
                     ,J1,,,none,,\n\
                     mine.*,,1X04*,,plug.step,1.5,90\n\
                     mine.*,,1x04*,,plug.step,9,90\n\
                     mine.*,,1x04*,,plug.step,1.5,90\n\
                     mine.*,,1X04*,extra,plug.step,20,\n";
        std::fs::write(folder.join("parts.csv"), table).unwrap();
        let map = ModelMap::read(&folder.join("parts.csv")).unwrap();
        let mut outcome = ReadOutcome::default();
        outcome.board.components = vec![
            part("J1", "1X04", ""),
            part("J2", "1x04-S", ""),
            part("J3", "1X04", ""),
            part("R1", "0603", "10k"),
        ];
        map.apply("Mine.brd", &mut outcome).unwrap();
        let [j1, j2, j3, r1] = outcome.board.components.as_slice() else {
            panic!("four parts")
        };
        assert!(j1.models_hidden && j1.models.is_empty());
        // The next row names the same part, the one after repeats the first, and the last one
        // names other parts.
        assert_eq!(j2.models, j3.models);
        assert_eq!(j2.models.len(), 2);
        assert_eq!(j2.models[1].offset, [9.0, 0.0, 0.0]);
        assert_eq!(j2.models[0].offset, [1.5, 0.0, 0.0]);
        assert_eq!(j2.models[0].rotation_deg, [0.0, 0.0, 90.0]);
        assert_eq!(crate::linked::model_source(&j2.models[0]), "user");
        assert!(r1.models.is_empty() && !r1.models_hidden);
        assert_eq!(outcome.models.len(), 1);
        // Two notes on the parts, and one on line 7, which no part used.
        assert_eq!(outcome.notes.len(), 3);
        assert!(outcome.notes[2].message.ends_with("at line(s) 7"));
        // For the other board, the file is asked for by name and is not there.
        let error = map.apply("other.brd", &mut outcome).unwrap_err();
        assert!(error.contains("line 2"), "{error}");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn lines_that_no_part_used_are_counted_and_numbered() {
        let table = map("footprint,model,board\n\
             1X04*,none,\n\
             TYPO*,none,\n\
             x,none,other.brd\n\
             1X*,none,\n")
        .unwrap();
        let mut outcome = ReadOutcome::default();
        outcome.board.components = vec![part("J1", "1X04", "")];
        table.apply("mine.brd", &mut outcome).unwrap();
        // The line for another board says nothing about this one.
        let said = |words: &str| outcome.notes.iter().any(|n| n.message.contains(words));
        assert!(said(
            "2 row(s) of the user's model map were used for no part of this board, at line(s) 3 \
             and 5"
        ));
    }
}
