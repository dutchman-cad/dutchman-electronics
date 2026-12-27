//! `--model-map FILE.csv`: a person's own table of which STEP file each part gets.
//!
//! The first line names the columns, in any order: `board`, `reference`, `footprint`, `value`,
//! `model`, `color`, `light`, `dx`, `dy`, `dz`, `rx`, `ry`, and `rz`. An empty cell in the first four matches every
//! part; `*` stands for any text, and case does not count. The first row that matches a part
//! gives its model, whatever the board file says. Rows right after it with the same first four
//! cells add further models to the same part. `model` is a STEP file, looked up from the
//! table's own folder; `none`, or an empty cell without a color or light, is for a part that has no body.
//! An empty model with a color or light keeps the body: `color` changes its main piece, and
//! `light` states what color an LED shines in the board data. The model is turned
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

/// A footprint cell. A board may name the library before the footprint (`Connector:Plug`), and we
/// read only the footprint's own name, so a cell with a library matches that name too.
#[derive(Clone, Debug, PartialEq)]
struct Footprint {
    whole: Pattern,
    name: Option<Pattern>,
}

impl Footprint {
    fn new(cell: &str) -> Result<Self, String> {
        let name = cell.split_once(':').map(|(_, name)| name.trim());
        Ok(Footprint {
            whole: Pattern::new(cell)?,
            name: name
                .filter(|n| !n.is_empty())
                .map(Pattern::new)
                .transpose()?,
        })
    }

    /// `text` is in lower case.
    fn matches(&self, text: &str) -> bool {
        self.whole.matches(text)
            || (!text.contains(':') && self.name.as_ref().is_some_and(|name| name.matches(text)))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    /// The line of the table it starts on.
    line: usize,
    board: Pattern,
    reference: Pattern,
    footprint: Footprint,
    value: Pattern,
    /// `None` for a part without a body, or a color-only row.
    model: Option<PathBuf>,
    color: Option<board_model::Color>,
    light: Option<crate::board_data::LedColor>,
    keep_body: bool,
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
            [board, reference, &footprint.whole, value].map(|p| p.0.clone())
        };
        key(self) == key(other)
    }
}

/// The color choices of matched rows, applied after linked models have been found.
#[derive(Default)]
pub struct ColorChanges(
    pub(crate) Vec<crate::model_map_color::Request>,
    pub(crate) Vec<crate::model_map_light::Request>,
);

impl ColorChanges {
    /// Colors the selected bodies, keeping leads and extra pieces of standard bodies intact.
    pub fn apply(self, outcome: &mut ReadOutcome, bodies: crate::standard::Bodies) {
        let _ = self.apply_for(outcome, bodies, "");
    }

    /// Takes the models away that no color is for, so that looking up a linked file leaves them.
    pub(crate) fn set_aside_others(&self, outcome: &mut ReadOutcome) -> SetAside {
        let colored: BTreeSet<usize> = self.0.iter().map(|request| request.part).collect();
        SetAside {
            parts: outcome
                .board
                .components
                .iter_mut()
                .enumerate()
                .filter(|(index, _)| !colored.contains(index))
                .map(|(index, part)| (index, std::mem::take(&mut part.models)))
                .collect(),
            free: std::mem::take(&mut outcome.board.free_models),
        }
    }

    pub(crate) fn apply_for(
        self,
        outcome: &mut ReadOutcome,
        bodies: crate::standard::Bodies,
        format: &str,
    ) -> crate::model_map_color::Styles {
        crate::model_map_color::apply(self.0, outcome, bodies, format)
    }
}

/// The models of the parts that no color is for.
pub(crate) struct SetAside {
    parts: Vec<(usize, Vec<ModelRef>)>,
    free: Vec<ModelRef>,
}

impl SetAside {
    pub(crate) fn put_back(self, outcome: &mut ReadOutcome) {
        for (index, models) in self.parts {
            if let Some(part) = outcome.board.components.get_mut(index) {
                part.models = models;
            }
        }
        outcome.board.free_models = self.free;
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
            [
                "board",
                "reference",
                "footprint",
                "value",
                "model",
                "color",
                "light",
            ]
            .contains(&name)
                || PLACES.contains(&name)
        };
        let mut seen = BTreeSet::new();
        for name in header.iter().filter(|n| known(n)) {
            if !seen.insert(name.as_str()) {
                return Err(format!("it has two columns named {name:?}"));
            }
        }
        if !seen.contains("model") && !seen.contains("color") && !seen.contains("light") {
            return Err(
                "its first line names neither column \"model\" nor \"color\" nor \"light\"".into(),
            );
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
        let changes = self.apply_selected(file, None, outcome)?;
        outcome.notes.extend(crate::model_map_light::unavailable(
            &changes.1,
            &outcome.board,
        ));
        changes.apply(outcome, crate::standard::Bodies::Standard);
        Ok(())
    }

    /// Applies a table to an opened board, including its name within a project.
    pub fn apply_path(
        &self,
        path: &Path,
        choice: Option<&str>,
        outcome: &mut ReadOutcome,
    ) -> Result<ColorChanges, String> {
        #[cfg(feature = "librepcb")]
        let name = crate::librepcb_project::board_name(path, choice)?;
        #[cfg(not(feature = "librepcb"))]
        let name: Option<String> = None;
        let name = name.or_else(|| {
            (crate::extension_of(path).as_deref() == Some("pcbdoc"))
                .then(|| path.file_stem().map(|n| n.to_string_lossy().into_owned()))
                .flatten()
        });
        let _ = choice;
        self.apply_selected(&file_name(path), name.as_deref(), outcome)
    }

    fn apply_selected(
        &self,
        file: &str,
        board: Option<&str>,
        outcome: &mut ReadOutcome,
    ) -> Result<ColorChanges, String> {
        let file = file.to_lowercase();
        let board = board.map(str::to_lowercase);
        let rows: Vec<&Row> = self
            .rows
            .iter()
            .filter(|r| {
                r.board.matches(&file) || board.as_ref().is_some_and(|b| r.board.matches(b))
            })
            .collect();
        let mut budget = board_model::MAX_INPUT_BYTES;
        // The id and name of each file, so that it is read once.
        let mut files: BTreeMap<&Path, (String, String)> = BTreeMap::new();
        let (mut given, mut bare) = (Vec::new(), Vec::new());
        // The lines of the table that some part took.
        let mut used = BTreeSet::new();
        let mut colors = Vec::new();
        let mut lights = Vec::new();
        for (part_index, part) in outcome.board.components.iter_mut().enumerate() {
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
            lights.extend(same.iter().filter_map(|row| {
                row.light.map(|color| crate::model_map_light::Request {
                    part: part_index,
                    color,
                    line: row.line,
                })
            }));
            let keep_body = same.first().is_some_and(|r| r.keep_body);
            if !keep_body {
                part.hidden_models.clear();
                part.models.clear();
            }
            for (i, row) in same.iter().enumerate() {
                let again = |r: &&Row| {
                    (&r.model, r.offset, r.turn, r.color, r.keep_body)
                        == (&row.model, row.offset, row.turn, row.color, row.keep_body)
                };
                if same.iter().take(i).any(again) {
                    continue;
                }
                let model_index = if row.keep_body { 0 } else { part.models.len() };
                if let Some(color) = row.color {
                    colors.push(crate::model_map_color::Request {
                        part: part_index,
                        model: model_index,
                        color,
                        line: row.line,
                    });
                }
                let Some(path) = row.model.as_deref() else {
                    continue;
                };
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
            if keep_body {
                if !part.models.is_empty() {
                    part.models_hidden = false;
                }
                continue;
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
        if used.is_empty() {
            say("No row of the user's model map matches a part of this board".into());
        }
        // One table may serve many boards, so a row for another board is no mistake by itself.
        let here: BTreeSet<usize> = rows.iter().map(|row| row.line).collect();
        let lines = |of_this_board: bool| -> Vec<String> {
            self.rows
                .iter()
                .filter(|row| !used.contains(&row.line))
                .filter(|row| here.contains(&row.line) == of_this_board)
                .map(|row| row.line.to_string())
                .collect()
        };
        let (unused, elsewhere) = (lines(true), lines(false));
        if !unused.is_empty() {
            say(format!(
                "{} row(s) of the user's model map were used for no part of this board, at \
                 line(s) {}",
                unused.len(),
                named(&unused)
            ));
        }
        if !elsewhere.is_empty() {
            say(format!(
                "{} row(s) of the user's model map name another board, at line(s) {}",
                elsewhere.len(),
                named(&elsewhere)
            ));
        }
        if !self.unused.is_empty() {
            say(format!(
                "Columns of the user's model map that we do not use: {}",
                named(&self.unused)
            ));
        }
        Ok(ColorChanges(colors, lights))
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
    let color = crate::model_map_color::parse(cell("color"))?;
    let light = crate::model_map_light::parse(cell("light"))?;
    let keep_body = (color.is_some() || light.is_some()) && cell("model").is_empty();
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
        footprint: Footprint::new(cell("footprint"))?,
        value: Pattern::new(cell("value"))?,
        model,
        color,
        light,
        keep_body,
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

    #[cfg(feature = "librepcb")]
    #[test]
    fn librepcb_project_rows_name_the_selected_board() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../librepcb/tests/boards");
        for (project, choice, name) in [
            ("version-1", Some("first"), "first"),
            ("version-1", Some("second"), "second"),
            ("version-2", None, "main"),
        ] {
            let path = root.join(project);
            let mut outcome = crate::librepcb_project::read(&path, choice)
                .unwrap()
                .unwrap();
            // The project fixtures isolate board geometry; this part tests the table after reading.
            outcome.board.components.push(part("TEST1", "test", ""));
            let table = map(&format!(
                "board,reference,model\n{name},TEST1,none\nmissing,TEST1,none\n"
            ))
            .unwrap();
            table.apply_path(&path, choice, &mut outcome).unwrap();
            assert!(outcome.board.components.last().unwrap().models_hidden);
            assert!(outcome.notes.iter().any(|n| n.severity == Severity::Info
                && n.message.ends_with("name another board, at line(s) 3")));
            // A direct board.lp path still accepts its old file-name selector.
            let own = path.join(format!("boards/{name}/board.lp"));
            let table = map("board,reference,model\nboard.lp,TEST1,none\n").unwrap();
            table.apply_path(&own, None, &mut outcome).unwrap();
        }
    }

    #[cfg(feature = "altium")]
    #[test]
    fn altium_project_rows_name_the_selected_board() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../altium-pcbdoc/tests/boards/param-project/param-project.PrjPcb");
        for name in ["param-board", "param-board-2"] {
            let input = crate::package::open(
                &path,
                &crate::package::Open {
                    board: Some(name),
                    ..Default::default()
                },
            )
            .unwrap();
            let (_, mut outcome) = crate::package::read_design(&input, Some(name), None).unwrap();
            outcome.board.components.push(part("TEST1", "test", ""));
            let table = map(&format!(
                "board,reference,model\n{name},TEST1,none\nmissing,TEST1,none\n"
            ))
            .unwrap();
            table
                .apply_path(&input.path, Some(name), &mut outcome)
                .unwrap();
            assert!(outcome.board.components.last().unwrap().models_hidden);
            assert!(outcome.notes.iter().any(|n| n.severity == Severity::Info
                && n.message.ends_with("name another board, at line(s) 3")));
            let table = map(&format!(
                "board,reference,model\n{name}.PcbDoc,TEST1,none\n"
            ))
            .unwrap();
            table.apply_path(&input.path, None, &mut outcome).unwrap();
        }
    }

    #[cfg(feature = "altium")]
    #[test]
    fn an_altium_projects_only_board_needs_no_choice() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../altium-pcbdoc/tests/boards/variants-project/variants-project.PrjPcb");
        let input = crate::package::open(&path, &Default::default()).unwrap();
        let (_, mut outcome) = crate::package::read_design(&input, None, None).unwrap();
        let table = map("board,reference,model\nvariants-board,R1,none\n").unwrap();
        table.apply_path(&input.path, None, &mut outcome).unwrap();
        assert!(
            outcome
                .board
                .components
                .iter()
                .find(|p| p.designator == "R1")
                .unwrap()
                .models_hidden
        );
        assert!(
            !outcome
                .board
                .components
                .iter()
                .find(|p| p.designator == "R2")
                .unwrap()
                .models_hidden
        );
    }

    #[test]
    fn a_footprint_may_name_its_library() {
        let same = |cell: &str, text: &str| Footprint::new(cell).unwrap().matches(text);
        assert!(same("Connector:Plug_1x04", "plug_1x04"));
        assert!(same("*:Plug*", "plug_1x04"));
        assert!(same("Plug_1x04", "plug_1x04"));
        assert!(same("Connector:Plug", "connector:plug"));
        assert!(!same("Connector:Plug", "other:plug"));
        assert!(!same("Connector:Socket", "plug_1x04"));
        // A library alone names no footprint.
        assert!(!same("Connector:", "plug_1x04"));
        assert!(same("", "plug_1x04"));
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
            ("footprint,value\n", "neither column \"model\""),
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

    pub(super) fn part(designator: &str, footprint: &str, value: &str) -> Placement {
        Placement {
            designator: designator.into(),
            footprint: footprint.into(),
            comment: value.into(),
            at: Point::default(),
            rotation_deg: 0.0,
            side: Side::Top,
            models: Vec::new(),
            models_hidden: false,
            footprint_library: None,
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
        // Two notes on the parts, one on line 7, which no part used, and one on the other board's.
        assert_eq!(outcome.notes.len(), 4);
        assert!(outcome.notes[2].message.ends_with("at line(s) 7"));
        assert!(outcome.notes[3]
            .message
            .ends_with("another board, at line(s) 2"));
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
        // The row for another board is named apart: a table may serve many boards.
        let said = |words: &str| outcome.notes.iter().any(|n| n.message.contains(words));
        assert!(said(
            "2 row(s) of the user's model map were used for no part of this board, at line(s) 3 \
             and 5"
        ));
        assert!(said(
            "1 row(s) of the user's model map name another board, at line(s) 4"
        ));
        assert!(outcome.notes.iter().all(|n| n.severity == Severity::Info));
    }
}

#[cfg(test)]
#[path = "model_map_tests.rs"]
mod color_tests;
