//! `--heatsink-map FILE.csv`: a person's own table of the chips that take a heat sink.
//!
//! The first line names the columns, in any order: `board`, `reference`, `footprint`, `value`,
//! and `kind`. The first four choose parts as in a [model map](crate::model_map): an empty cell
//! matches every part, `*` stands for any text, and case does not count. The first row that
//! matches a part decides. `kind` is `chip` when the sink sits on the chip's lid, and `copper`
//! when the chip gives its heat through vias to copper on the board's other face. A row right
//! after it with the same first four cells may add the other kind.

use std::collections::BTreeSet;
use std::path::Path;

use board_model::{Note, Placement, Severity};

use crate::model_map::{named, records, text_of, Pattern};

const COLUMNS: [&str; 5] = ["board", "reference", "footprint", "value", "kind"];

/// Where a heat sink sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SinkKind {
    /// On the chip's lid.
    Chip,
    /// On copper of the board's other face, which vias join to the chip.
    Copper,
}

impl SinkKind {
    /// The kind's name in the table and in the board data.
    pub fn name(self) -> &'static str {
        match self {
            Self::Chip => "chip",
            Self::Copper => "copper",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Row {
    /// The line of the table it starts on.
    line: usize,
    board: Pattern,
    /// Reference, footprint, and value.
    part: [Pattern; 3],
    kind: SinkKind,
}

impl Row {
    fn same_part(&self, other: &Row) -> bool {
        (&self.board, &self.part) == (&other.board, &other.part)
    }
}

/// The rows of a table.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HeatsinkMap {
    rows: Vec<Row>,
    /// Columns we do not use, as the table names them.
    unused: Vec<String>,
}

/// Do we look for heat sink surfaces in this format?
pub(crate) fn applies_to(format: &str) -> bool {
    crate::board_data::finds_surfaces(format)
}

/// What to say when the table is given for a board of another format.
pub(crate) fn unused_note(format: &str) -> Option<Note> {
    (!applies_to(format)).then(|| Note {
        severity: Severity::Info,
        message: "The user's heat sink map is not used: files of this format do not give us both \
                  the parts with their pads and the pours with their nets"
            .into(),
    })
}

impl HeatsinkMap {
    /// Reads a table from a file.
    pub fn read(path: &Path) -> Result<Self, String> {
        Self::parse(&text_of(path, "heat sink map")?)
            .map_err(|e| format!("heat sink map {}: {e}", path.display()))
    }

    fn parse(text: &str) -> Result<Self, String> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let mut lines = records(text)?.into_iter();
        let (_, header) = lines.next().ok_or("it is empty")?;
        let header: Vec<String> = header.iter().map(|c| c.trim().to_lowercase()).collect();
        let known = |name: &str| COLUMNS.contains(&name);
        let mut seen = BTreeSet::new();
        for name in header.iter().filter(|n| known(n)) {
            if !seen.insert(name.as_str()) {
                return Err(format!("it has two columns named {name:?}"));
            }
        }
        if !seen.contains("kind") {
            return Err("its first line names no column \"kind\"".into());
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
        let rows = lines
            .map(|(line, cells)| {
                row(line, &header, &cells).map_err(|e| format!("line {line}: {e}"))
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { rows, unused })
    }

    /// The kinds of surface that the table names for each part, by the part's index, and what to
    /// say about the table. `file` is the board file's own name, for the column `board`.
    pub(crate) fn choose(
        &self,
        file: &str,
        parts: &[Placement],
    ) -> (Vec<(usize, Vec<SinkKind>)>, Vec<String>) {
        let file = file.to_lowercase();
        let rows: Vec<&Row> = self
            .rows
            .iter()
            .filter(|r| r.board.matches(&file))
            .collect();
        let mut used = BTreeSet::new();
        let mut chosen = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let texts =
                [&part.designator, &part.footprint, &part.comment].map(|t| t.trim().to_lowercase());
            let found = rows
                .iter()
                .position(|r| r.part.iter().zip(&texts).all(|(p, t)| p.matches(t)));
            let same = found
                .and_then(|i| rows.get(i..))
                .and_then(|rows| rows.chunk_by(|a, b| a.same_part(b)).next())
                .unwrap_or_default();
            let mut kinds = Vec::new();
            for row in same {
                used.insert(row.line);
                if !kinds.contains(&row.kind) {
                    kinds.push(row.kind);
                }
            }
            if !kinds.is_empty() {
                chosen.push((index, kinds));
            }
        }
        let mut said = Vec::new();
        let left: Vec<String> = rows
            .iter()
            .filter(|row| !used.contains(&row.line))
            .map(|row| row.line.to_string())
            .collect();
        if chosen.is_empty() {
            said.push("No row of the user's heat sink map matches a part of this board".into());
        } else if !left.is_empty() {
            said.push(format!(
                "{} row(s) of the user's heat sink map were used for no part of this board, at \
                 line(s) {}",
                left.len(),
                named(&left)
            ));
        }
        if !self.unused.is_empty() {
            said.push(format!(
                "Columns of the user's heat sink map that we do not use: {}",
                named(&self.unused)
            ));
        }
        (chosen, said)
    }
}

fn row(line: usize, header: &[String], cells: &[String]) -> Result<Row, String> {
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
    let part = ["reference", "footprint", "value"].map(cell);
    if part.iter().all(|c| c.is_empty()) {
        return Err("it names no reference, footprint, or value".into());
    }
    let kind = match cell("kind").to_lowercase().as_str() {
        "chip" => SinkKind::Chip,
        "copper" => SinkKind::Copper,
        other => {
            let short: String = other.chars().take(40).collect();
            return Err(format!("kind is {short:?}, not \"chip\" or \"copper\""));
        }
    };
    let [reference, footprint, value] = part;
    Ok(Row {
        line,
        board: Pattern::new(cell("board"))?,
        part: [
            Pattern::new(reference)?,
            Pattern::new(footprint)?,
            Pattern::new(value)?,
        ],
        kind,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use super::*;
    use board_model::{Point, Side};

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
            footprint_library: None,
            hidden_models: Vec::new(),
            source_kind: String::new(),
            fitted: true,
            height: None,
            properties: Default::default(),
        }
    }

    #[test]
    fn a_wrong_table_is_refused_with_its_line() {
        for (text, wanted) in [
            ("", "it is empty"),
            ("reference\n", "no column \"kind\""),
            ("kind,board\n", "names none of the columns"),
            ("kind,value,value\n", "two columns named \"value\""),
            ("kind,value\nchip\n", "line 2: it names no reference"),
            (
                "kind,reference\nchip,U1\nlid,U2\n",
                "line 3: kind is \"lid\"",
            ),
            ("reference,kind\nU1,\n", "line 2: kind is \"\""),
            ("kind,value\nchip,x,1\n", "line 2: it has 3 cells"),
            ("kind,value\n\"chip,x\n", "line 2: a quote is not closed"),
        ] {
            let error = HeatsinkMap::parse(text).unwrap_err();
            assert!(error.contains(wanted), "{text:?}: {error}");
        }
    }

    #[test]
    fn the_first_row_that_matches_decides_and_its_neighbor_adds_the_other_kind() {
        let table = "board,reference,footprint,value,kind,why\n\
                     other.*,*,,,chip,\n\
                     mine.*,U1,,,Copper,\n\
                     mine.*,u1,,,chip,\n\
                     mine.*,U1,,,chip,\n\
                     ,U*,*QFN*,,chip,\n\
                     ,X9,,,chip,\n";
        let map = HeatsinkMap::parse(table).unwrap();
        let parts = [
            part("U1", "QFN-16", ""),
            part("R1", "0603", ""),
            part("U2", "my_qfn", ""),
        ];
        let (chosen, said) = map.choose("Mine.brd", &parts);
        assert_eq!(
            chosen,
            [
                (0, vec![SinkKind::Copper, SinkKind::Chip]),
                (2, vec![SinkKind::Chip])
            ]
        );
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(said[0].ends_with("at line(s) 7") && said[1].ends_with("use: why"));
        let (none, said) = map.choose("mine.brd", &parts[1..2]);
        assert!(none.is_empty() && said[0].starts_with("No row"));
    }
}
