//! The title block, more of the variants, pictures, tables, and barcodes, from the records that
//! the `board_neutral.*` extensions keep beside the board. The forms are those of our CC0 board
//! `k10-keeps`, which KiCad 10.0.9 saved, and `docs/neutral-format/kicad-writer.md` has the
//! evidence. A record that we cannot use gets a note. A table whose drawn lines or texts were
//! changed since is not used, and they are written as they are.
use super::annotations::Writer;
use super::dimensions::{flag, near, number, pair, unchanged};
use super::{point, quoted, Growth};
use dutchman_board_core::{Budget, Note, Refusal, Stage};
use dutchman_board_model::{Board, Document, Extension, Id, Point, ResourceData, Side};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const TITLE_BLOCK: &str = "board_neutral.title_block";
const VARIANTS: &str = "board_neutral.variants";
const PICTURES: &str = "board_neutral.pictures";
pub(super) const TABLES: &str = "board_neutral.tables";
const BARCODES: &str = "board_neutral.barcodes";

/// Each extension with words that every note it can answer has.
const KINDS: [(&str, &str); 5] = [
    (TITLE_BLOCK, "title block "),
    (VARIANTS, "variant "),
    (PICTURES, "picture(s) "),
    (TABLES, "table stroke(s) "),
    (BARCODES, "barcode"),
];

/// These allow tens of thousands of placed pictures or barcodes and cells per table, and a
/// thousand tables, beyond the documentation drawings of an ordinary board. Oversized lists
/// keep a loss note; the caller's work and output budgets are checked before reading them.
const MAX_PLACED: usize = 20_000;
const MAX_TABLES: usize = 1_000;
const MAX_CELLS: usize = 20_000;
/// The largest size, millimeters, and the largest picture file, bytes.
const MAX_SIZE: f64 = 1e4;
const MAX_PICTURE: u64 = 8 << 20;
/// How many characters of a picture's data KiCad 10.0.9 saves in one string.
const DATA_LINE: usize = 76;
/// The first bytes of a PNG and of a JPEG file in base64, as far as they fill whole characters.
/// The reader's `kept.rs` names the sources of the bytes.
const PNG: &str = "iVBORw0KGg";
const JPEG: &str = "/9j/";

/// Whether this writer knows the extension.
pub(super) fn ours(key: &str, extension: &Extension) -> bool {
    KINDS.iter().any(|(known, _)| *known == key) && extension.version == "1"
}

/// The path of one record of an extension. Its list has the name of the extension's last word.
fn path_of(key: &str, place: usize) -> String {
    match key.strip_prefix("board_neutral.") {
        Some(list) if key != TITLE_BLOCK => format!("/extensions/{key}/value/{list}/{place}"),
        _ => format!("/extensions/{key}"),
    }
}

fn value<'a>(document: &'a Document, key: &str) -> Option<&'a Value> {
    let extension = document.extensions.get(key)?;
    ours(key, extension).then_some(&extension.value)
}

/// A bounded list of records. A malformed list or an oversized one keeps an omission note.
fn records<'a>(
    document: &'a Document,
    key: &'static str,
    name: &str,
    limit: usize,
    failed: &mut BTreeSet<(&'static str, usize)>,
) -> &'a [Value] {
    let Some(value) = value(document, key) else {
        return &[];
    };
    let Some(list) = value.get(name).and_then(Value::as_array) else {
        failed.insert((key, 0));
        return &[];
    };
    if list.len() > limit {
        failed.insert((key, limit));
    }
    list.get(..list.len().min(limit)).unwrap_or_default()
}

/// What a variant says beyond the document's own `variants`.
pub(super) struct VariantDetails<'a> {
    pub(super) description: &'a str,
    /// By the ID of the component.
    pub(super) parts: BTreeMap<&'a str, VariantPart<'a>>,
}

pub(super) struct VariantPart<'a> {
    pub(super) exclude_from_bom: Option<bool>,
    pub(super) exclude_from_position_files: Option<bool>,
    pub(super) fields: BTreeMap<&'a str, &'a str>,
}

/// A picture or a barcode.
struct Item<'a> {
    layer: &'a Id,
    path: String,
    form: Form<'a>,
}

enum Form<'a> {
    Picture {
        at: Point,
        scale: f64,
        locked: bool,
        data: &'a str,
    },
    /// What is before and after the layer.
    Barcode(String, String),
}

/// A table that stands for the lines and texts that draw it.
pub(super) struct Table<'a> {
    pub(super) layer: &'a Id,
    pub(super) graphics: Vec<&'a str>,
    pub(super) texts: Vec<&'a str>,
    /// Whether a cell has a font of its own.
    pub(super) names_a_font: bool,
    locked: bool,
    columns: usize,
    /// The border, the separators, and the sizes.
    frame: String,
    /// Each cell, before and after its layer.
    cells: Vec<(String, String)>,
}

impl Table<'_> {
    /// Writes the table on KiCad's layer `layer`.
    pub(super) fn write(
        &self,
        layer: &str,
        output: &mut String,
        budget: &Budget,
    ) -> Result<(), Refusal> {
        output.push_str(&format!(
            "(table (column_count {}){} (layer \"{layer}\") {} (cells",
            self.columns,
            locked(self.locked),
            self.frame
        ));
        for (before, after) in &self.cells {
            // Count the cell and its repeated layer before allocating the formatted line.
            let bytes = output
                .len()
                .saturating_add(before.len())
                .saturating_add(after.len())
                .saturating_add(layer.len())
                .saturating_add(13);
            budget.check("max_output_bytes", budget.max_output_bytes, bytes as u64)?;
            output.push_str(&format!("\n{before} (layer \"{layer}\") {after}"));
        }
        output.push_str("))\n");
        budget.check(
            "max_output_bytes",
            budget.max_output_bytes,
            output.len() as u64,
        )?;
        Ok(())
    }
}

fn locked(is: bool) -> &'static str {
    if is {
        " (locked yes)"
    } else {
        ""
    }
}

fn yes_no(is: bool) -> &'static str {
    if is {
        "yes"
    } else {
        "no"
    }
}

/// What the document keeps for a KiCad board.
#[derive(Default)]
pub(super) struct Kept<'a> {
    /// By the ID of the variant.
    pub(super) variants: BTreeMap<&'a str, VariantDetails<'a>>,
    /// The board's own under `None`, and those of each part under its ID.
    items: BTreeMap<Option<&'a str>, Vec<Item<'a>>>,
    pub(super) tables: Vec<Table<'a>>,
    /// The resources of the pictures.
    pub(super) files: BTreeSet<Id>,
    /// The records that we cannot use, by extension and place.
    failed: BTreeSet<(&'static str, usize)>,
}

impl<'a> Kept<'a> {
    /// Reads the records, and notes those that are not written.
    pub(super) fn read(
        document: &'a Document,
        board: &'a Board,
        notes: &mut Vec<Note>,
    ) -> Kept<'a> {
        let kept = Kept::of(document, board);
        for (key, _) in KINDS {
            let failed = kept.failed.iter().filter(|(of, _)| *of == key);
            let paths: Vec<String> = failed.map(|(_, place)| path_of(key, *place)).collect();
            if paths.is_empty() {
                continue;
            }
            let message = match key {
                TITLE_BLOCK => {
                    "We cannot read the words that the document keeps for the title block, so \
                     they are missing from the new file"
                }
                VARIANTS => {
                    "We cannot read a mark, a field, or the description that this assembly \
                     variant sets, or its part is not in the new file, so it is left out"
                }
                TABLES => {
                    "This table was changed after we read it, or we cannot read it, so it is \
                     only lines and texts in the new file"
                }
                BARCODES => {
                    "We cannot read this barcode, or its layer or part is not in the new file, \
                     so it is missing there"
                }
                _ => {
                    "We cannot read this picture, or its file, layer, or part is not in the new \
                     file, so it is missing there"
                }
            };
            let mut note = Note::new("target.feature_dropped", Stage::Encode, message);
            note.count = paths.len() as u64;
            note.field_paths = paths;
            notes.push(note);
        }
        kept
    }

    fn of(document: &'a Document, board: &'a Board) -> Kept<'a> {
        let mut kept = Kept::default();
        if let Some(found) = value(document, TITLE_BLOCK) {
            if words(found).is_none() {
                kept.failed.insert((TITLE_BLOCK, 0));
            }
        }
        for (place, record) in records(document, VARIANTS, "variants", MAX_PLACED, &mut kept.failed)
            .iter()
            .enumerate()
        {
            let Some((id, details, whole)) = variant(board, record) else {
                kept.failed.insert((VARIANTS, place));
                continue;
            };
            if !whole || kept.variants.contains_key(id) {
                kept.failed.insert((VARIANTS, place));
            }
            kept.variants.entry(id).or_insert(details);
        }
        for (place, record) in records(document, PICTURES, "pictures", MAX_PLACED, &mut kept.failed)
            .iter()
            .enumerate()
        {
            let path = path_of(PICTURES, place);
            let found = owner(board, record).zip(picture(document, board, record, path));
            match found.filter(|_| place < MAX_PLACED) {
                Some((owner, (item, file))) => {
                    kept.files.insert(file.clone());
                    kept.items.entry(owner).or_default().push(item);
                }
                None => {
                    kept.failed.insert((PICTURES, place));
                }
            }
        }
        for (place, record) in records(document, BARCODES, "barcodes", MAX_PLACED, &mut kept.failed)
            .iter()
            .enumerate()
        {
            let path = path_of(BARCODES, place);
            let found = owner(board, record).zip(barcode(board, record, path));
            match found.filter(|_| place < MAX_PLACED) {
                Some((owner, item)) => kept.items.entry(owner).or_default().push(item),
                None => {
                    kept.failed.insert((BARCODES, place));
                }
            }
        }
        // No line and no text is in two tables.
        let mut drawn: BTreeSet<&str> = BTreeSet::new();
        for (place, record) in records(document, TABLES, "tables", MAX_TABLES, &mut kept.failed)
            .iter()
            .enumerate()
        {
            let found = table(board, record).filter(|table| {
                let mut ids = table.graphics.iter().chain(&table.texts);
                place < MAX_TABLES && ids.all(|id| !drawn.contains(id))
            });
            match found {
                Some(table) => {
                    drawn.extend(table.graphics.iter().chain(&table.texts));
                    kept.tables.push(table);
                }
                None => {
                    kept.failed.insert((TABLES, place));
                }
            }
        }
        kept
    }

    /// The layers of everything kept.
    pub(super) fn layers(&self) -> BTreeSet<&'a Id> {
        let items = self.items.values().flatten().map(|item| item.layer);
        items.chain(self.tables.iter().map(|t| t.layer)).collect()
    }

    /// Writes the pictures and the barcodes of one part, or of the board.
    pub(super) fn write(
        &self,
        owner: Option<&Id>,
        annotations: &Writer,
        growth: &mut Growth,
        output: &mut String,
        notes: &mut Vec<Note>,
    ) -> Result<(), Refusal> {
        let items = self.items.get(&owner.map(String::as_str));
        for item in items.into_iter().flatten() {
            let Some(layer) = annotations.kept_layer(item.layer) else {
                notes.push(
                    Note::new(
                        "target.feature_dropped",
                        Stage::Encode,
                        "KiCad has no layer like the one this is on, so it is missing from the \
                         new file",
                    )
                    .with_path(item.path.clone()),
                );
                growth.report(notes)?;
                continue;
            };
            match &item.form {
                Form::Picture {
                    at,
                    scale,
                    locked: is_locked,
                    data,
                } => {
                    let scale = if *scale == 1.0 {
                        String::new()
                    } else {
                        format!(" (scale {scale})")
                    };
                    output.push_str(&format!(
                        "(image (at {}) (layer \"{layer}\"){scale}{} (data",
                        point(*at),
                        locked(*is_locked)
                    ));
                    // Count the whole picture before copying its data; it can be shared by
                    // many placements. Base64 has ASCII characters only.
                    let bytes = data
                        .len()
                        .saturating_add(data.len().div_ceil(DATA_LINE).saturating_mul(3));
                    growth.room(output.len().saturating_add(bytes).saturating_add(3))?;
                    for line in data.as_bytes().chunks(DATA_LINE) {
                        output.push_str("\n\"");
                        output.push_str(std::str::from_utf8(line).unwrap_or_default());
                        output.push('"');
                    }
                    output.push_str("))\n");
                }
                Form::Barcode(before, after) => {
                    output.push_str(&format!("{before} (layer \"{layer}\") {after}\n"));
                }
            }
            growth.check(output, notes)?;
        }
        Ok(())
    }
}

/// The messages of the source's notes that are not true of the KiCad board, because it has all
/// that they say is lost.
pub(super) fn answers(document: &Document) -> BTreeSet<String> {
    let Some(board) = document.boards.values().next() else {
        return BTreeSet::new();
    };
    let kept = Kept::of(document, board);
    let mut found = BTreeSet::new();
    for (key, words) in KINDS {
        if kept.failed.iter().any(|(of, _)| *of == key) {
            continue;
        }
        let notes = value(document, key).and_then(|v| v.get("notes")?.as_array());
        let notes = notes.into_iter().flatten().filter_map(Value::as_str);
        found.extend(notes.filter(|n| n.contains(words)).map(str::to_string));
    }
    found
}

/// The words of the title block after the title: `(date ...)`, `(rev ...)`, `(company ...)`, and
/// the comments. "N is a number from 1 to 9", says the published format of a comment.
fn words(record: &Value) -> Option<String> {
    let mut out = String::new();
    for (key, token) in [
        ("date", "date"),
        ("revision", "rev"),
        ("company", "company"),
    ] {
        let word = record.get(key)?.as_str()?;
        if !word.is_empty() {
            out.push_str(&format!(" ({token} {})", quoted(word)));
        }
    }
    let comments = record.get("comments")?.as_object()?;
    let mut numbered = BTreeMap::new();
    for (number, text) in comments {
        let place = (1..=9u8).find(|n| n.to_string() == *number)?;
        numbered.insert(place, text.as_str()?);
    }
    for (number, text) in numbered {
        if !text.is_empty() {
            out.push_str(&format!(" (comment {number} {})", quoted(text)));
        }
    }
    Some(out)
}

/// The title block, whose title is the name of the board, or nothing.
pub(super) fn title_block(document: &Document, board: &Board) -> Option<String> {
    let title = board.name.as_deref().filter(|n| !n.is_empty());
    let title = title.map(|name| format!(" (title {})", quoted(name)));
    let rest = value(document, TITLE_BLOCK).and_then(words);
    let all = format!("{}{}", title.unwrap_or_default(), rest.unwrap_or_default());
    (!all.is_empty()).then(|| format!("(title_block{all})\n"))
}

/// The part that a record names, or the board; `None` when the part is not written.
fn owner<'a>(board: &'a Board, record: &Value) -> Option<Option<&'a str>> {
    let id = match record.get("part")? {
        Value::Null => return Some(None),
        id => id.as_str()?,
    };
    let (id, part) = board.components.get_key_value(id)?;
    let written = matches!(part.placement.side, Side::Top | Side::Bottom)
        && board.footprints.contains_key(&part.footprint);
    written.then_some(Some(id.as_str()))
}

fn layer<'a>(board: &'a Board, record: &Value) -> Option<&'a Id> {
    let (id, _) = board.layers.get_key_value(record.get("layer")?.as_str()?)?;
    Some(id)
}

/// The ID of the variant, what it says, and whether all of that can be written.
fn variant<'a>(board: &'a Board, record: &'a Value) -> Option<(&'a str, VariantDetails<'a>, bool)> {
    let id = record.get("variant")?.as_str()?;
    let (id, _) = board.variants.get_key_value(id)?;
    let mut whole = true;
    let mut parts = BTreeMap::new();
    let listed = record.get("parts")?.as_array()?;
    if listed.len() > MAX_PLACED {
        return None;
    }
    for said in listed {
        match variant_part(board, said) {
            Some((id, part)) => {
                whole &= parts.insert(id, part).is_none();
            }
            None => whole = false,
        }
    }
    let details = VariantDetails {
        description: record.get("description")?.as_str()?,
        parts,
    };
    Some((id.as_str(), details, whole))
}

fn variant_part<'a>(board: &'a Board, said: &'a Value) -> Option<(&'a str, VariantPart<'a>)> {
    let id = owner(board, said)??;
    let mark = |key: &str| match said.get(key)? {
        Value::Null => Some(None),
        set => set.as_bool().map(Some),
    };
    let mut fields = BTreeMap::new();
    let listed = said.get("fields")?.as_object()?;
    if listed.len() > MAX_CELLS {
        return None;
    }
    for (name, value) in listed {
        if name.is_empty() {
            return None;
        }
        fields.insert(name.as_str(), value.as_str()?);
    }
    let part = VariantPart {
        exclude_from_bom: mark("exclude_from_bom")?,
        exclude_from_position_files: mark("exclude_from_position_files")?,
        fields,
    };
    Some((id, part))
}

/// A size that KiCad can draw.
fn sized(value: f64) -> Option<f64> {
    (value > 0.0 && value <= MAX_SIZE).then_some(value)
}

fn picture<'a>(
    document: &'a Document,
    board: &'a Board,
    record: &Value,
    path: String,
) -> Option<(Item<'a>, &'a Id)> {
    let id = record.get("resource")?.as_str()?;
    let (id, resource) = document.resources.get_key_value(id)?;
    let ResourceData::Embedded { base64 } = &resource.data else {
        return None;
    };
    let known = base64.starts_with(PNG) || base64.starts_with(JPEG);
    if !known || resource.byte_length > MAX_PICTURE {
        return None;
    }
    let item = Item {
        layer: layer(board, record)?,
        path,
        form: Form::Picture {
            at: pair(record.get("position")?)?,
            scale: sized(number(record, "scale")?)?,
            locked: flag(record, "locked")?,
            data: base64,
        },
    };
    Some((item, id))
}

fn barcode<'a>(board: &'a Board, record: &Value, path: String) -> Option<Item<'a>> {
    let symbology = record.get("symbology")?.as_str()?;
    let levels = match symbology {
        "qr" | "microqr" => true,
        "datamatrix" | "code39" | "code128" => false,
        _ => return None,
    };
    let level = match record.get("error_correction")? {
        Value::Null => String::new(),
        level => match level.as_str()? {
            level @ ("L" | "M" | "Q" | "H") if levels => format!(" (ecc_level {level})"),
            _ => return None,
        },
    };
    let size = pair(record.get("size")?)?;
    let margins = match record.get("margins")? {
        Value::Null => String::new(),
        sides => {
            let sides = pair(sides)?;
            let free = 0.0..=MAX_SIZE;
            if !free.contains(&sides.x) || !free.contains(&sides.y) {
                return None;
            }
            format!(" (margins {} {})", sides.x, sides.y)
        }
    };
    let before = format!(
        "(barcode{} (at {} {})",
        locked(flag(record, "locked")?),
        point(pair(record.get("position")?)?),
        number(record, "angle")?
    );
    let after = format!(
        "(size {} {}) (text {}) (text_height {}) (type {symbology}){level} (hide {}) (knockout \
         {}){margins})",
        sized(size.x)?,
        sized(size.y)?,
        quoted(record.get("text")?.as_str()?),
        sized(number(record, "text_height")?)?,
        yes_no(!flag(record, "show_text")?),
        yes_no(flag(record, "knockout")?)
    );
    Some(Item {
        layer: layer(board, record)?,
        path,
        form: Form::Barcode(before, after),
    })
}

fn stroke(record: &Value) -> Option<String> {
    let style = record.get("style")?.as_str()?;
    let known = [
        "default",
        "solid",
        "dash",
        "dot",
        "dash_dot",
        "dash_dot_dot",
    ];
    let width = number(record, "width").filter(|w| (0.0..=MAX_SIZE).contains(w))?;
    if !known.contains(&style) {
        return None;
    }
    let color = match record.get("color")? {
        Value::Null => String::new(),
        color => {
            let [r, g, b, a]: [f64; 4] = list(color)?.try_into().ok()?;
            format!(" (color {r} {g} {b} {a})")
        }
    };
    Some(format!("(stroke (width {width}) (type {style}){color})"))
}

/// The numbers of an array.
fn list(value: &Value) -> Option<Vec<f64>> {
    let numbers = value.as_array()?;
    if numbers.len() > MAX_CELLS {
        return None;
    }
    numbers.iter().map(Value::as_f64).collect()
}

/// The sizes of the columns or the rows, as KiCad writes them, and how many there are.
fn sizes(value: &Value) -> Option<(String, usize)> {
    let sizes = list(value)?;
    let mut out = String::new();
    for size in &sizes {
        out.push_str(&format!(" {}", sized(*size)?));
    }
    Some((out, sizes.len()))
}

fn table<'a>(board: &'a Board, record: &'a Value) -> Option<Table<'a>> {
    let layer = layer(board, record)?;
    // KiCad locks a table whole.
    let is_locked = flag(record, "locked")?;
    let mut graphics = Vec::new();
    let lines = record.get("lines")?.as_array()?;
    if lines.len() > MAX_CELLS.saturating_mul(4) {
        return None;
    }
    for line in lines {
        let id = line.get("graphic")?.as_str()?;
        let width = number(line, "width")?;
        if unchanged(board, id, layer, line.get("line")?, width)? != is_locked {
            return None;
        }
        graphics.push(id);
    }
    let mut texts = Vec::new();
    let shown_texts = record.get("texts")?.as_array()?;
    if shown_texts.len() > MAX_CELLS {
        return None;
    }
    for shown in shown_texts {
        let id = shown.get("id")?.as_str()?;
        let text = board.texts.get(id)?;
        let same = text.layer == *layer
            && text.owner.is_none()
            && text.visible != Some(false)
            && (text.locked == Some(true)) == is_locked
            && text.text == shown.get("shows")?.as_str()?
            && near(text.position, pair(shown.get("position")?)?);
        if !same {
            return None;
        }
        texts.push(id);
    }
    let (widths, columns) = sizes(record.get("column_widths")?)?;
    let (heights, rows) = sizes(record.get("row_heights")?)?;
    let cells = record.get("cells")?.as_array()?;
    let all = columns.checked_mul(rows)?;
    if columns == 0 || rows == 0 || cells.len() != all || all > MAX_CELLS {
        return None;
    }
    let shown = |key: &str| flag(record, key).map(yes_no);
    let frame = format!(
        "(border (external {}) (header {}) {}) (separators (rows {}) (cols {}) {}) \
         (column_widths{widths}) (row_heights{heights})",
        shown("outer_border")?,
        shown("header_line")?,
        stroke(record.get("border")?)?,
        shown("row_lines")?,
        shown("column_lines")?,
        stroke(record.get("separators")?)?
    );
    Some(Table {
        layer,
        graphics,
        texts,
        names_a_font: cells
            .iter()
            .any(|c| c.get("face").is_some_and(Value::is_string)),
        locked: is_locked,
        columns,
        frame,
        cells: cells.iter().map(cell).collect::<Option<_>>()?,
    })
}

/// A cell before and after its layer, in the order that KiCad 10.0.9 saves.
fn cell(record: &Value) -> Option<(String, String)> {
    let margins = list(record.get("margins")?)?;
    let [left, top, right, bottom]: [f64; 4] = margins.try_into().ok()?;
    let span = record.get("span")?.as_array()?;
    let [columns, rows] = span.as_slice() else {
        return None;
    };
    let angle = number(record, "angle")?;
    let turn = if angle == 0.0 {
        String::new()
    } else {
        format!(" (angle {angle})")
    };
    let before = format!(
        "(table_cell {} (start {}) (end {}) (margins {left} {top} {right} {bottom}) (span {} {}){turn}",
        quoted(record.get("text")?.as_str()?),
        point(pair(record.get("from")?)?),
        point(pair(record.get("to")?)?),
        columns.as_u64()?,
        rows.as_u64()?
    );
    let mut font = String::from("(font");
    match record.get("face")? {
        Value::Null => {}
        face => font.push_str(&format!(" (face {})", quoted(face.as_str()?))),
    }
    let size = pair(record.get("size")?)?;
    font.push_str(&format!(" (size {} {})", sized(size.x)?, sized(size.y)?));
    for (key, token) in [("line_spacing", "line_spacing"), ("pen", "thickness")] {
        match record.get(key)? {
            Value::Null => {}
            given => font.push_str(&format!(" ({token} {})", sized(given.as_f64()?)?)),
        }
    }
    for token in ["bold", "italic"] {
        if flag(record, token)? {
            font.push_str(&format!(" ({token} yes)"));
        }
    }
    font.push(')');
    let side = |key: &str, low: &'static str, high: &'static str| match record.get(key)?.as_i64()? {
        -1 => Some(low),
        0 => Some(""),
        1 => Some(high),
        _ => None,
    };
    let mirror = if flag(record, "mirrored")? {
        " mirror"
    } else {
        ""
    };
    let sides = format!(
        "{}{}{mirror}",
        side("across", " left", " right")?,
        side("up", " bottom", " top")?
    );
    let justify = if sides.is_empty() {
        String::new()
    } else {
        format!(" (justify{sides})")
    };
    Some((before, format!("(effects {font}{justify}))")))
}
