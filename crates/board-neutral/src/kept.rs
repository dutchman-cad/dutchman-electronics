//! What a design holds beyond the shapes of the board, for a target that has a place for it: the
//! title block, more of the variants, pictures, tables, and barcodes. Each kind is an extension of
//! the document, so a document without them is as it always was, and a reader that does not know
//! them loses nothing else. `docs/neutral-format/document.md` describes the records.
use base64::Engine as _;
use board_model::kept as k;
use dutchman_board_core::{Budget, Note, Stage};
use dutchman_board_model as n;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// The extensions that hold them.
pub const TITLE_BLOCK: &str = "board_neutral.title_block";
pub const VARIANTS: &str = "board_neutral.variants";
pub const PICTURES: &str = "board_neutral.pictures";
pub const TABLES: &str = "board_neutral.tables";
pub const BARCODES: &str = "board_neutral.barcodes";

fn insert(doc: &mut n::Document, key: &str, value: Value) {
    doc.extensions.insert(
        key.into(),
        n::Extension {
            version: "1".into(),
            required: false,
            value,
        },
    );
}

/// Writes the extensions of what the board keeps. `notes` in a record are the messages of the
/// read's notes that a target leaves out when it writes all of the record.
pub(crate) fn extensions(
    board: &board_model::Board,
    out: &n::Board,
    budget: &Budget,
    doc: &mut n::Document,
) {
    let kept = &board.kept;
    let notes = &kept.read_notes;
    title_block(&kept.title_block, &notes.title_block, doc);
    variants(kept, out, doc);
    pictures(kept, out, budget, doc);
    let tables: Vec<Value> = kept.tables.iter().filter_map(|t| table(t, out)).collect();
    // The drawn form says what is lost when a table is not all in the document.
    if !tables.is_empty() {
        let whole = tables.len() == kept.tables.len();
        let said = answered(&notes.tables, whole);
        insert(doc, TABLES, json!({ "tables": tables, "notes": said }));
    }
    let barcodes: Vec<Value> = kept
        .barcodes
        .iter()
        .filter_map(|b| barcode(b, out))
        .collect();
    if !barcodes.is_empty() {
        let whole = barcodes.len() == kept.barcodes.len();
        let said = answered(&notes.barcodes, whole);
        insert(
            doc,
            BARCODES,
            json!({ "barcodes": barcodes, "notes": said }),
        );
    }
}

/// The messages that a record answers, or none when it does not hold all that the source has.
fn answered(notes: &BTreeSet<String>, whole: bool) -> Vec<&String> {
    notes.iter().filter(|_| whole).collect()
}

fn title_block(block: &k::TitleBlock, notes: &BTreeSet<String>, doc: &mut n::Document) {
    if *block == k::TitleBlock::default() {
        return;
    }
    // The keys of a JSON object are texts.
    let comments: BTreeMap<String, &String> = block
        .comments
        .iter()
        .map(|(number, text)| (number.to_string(), text))
        .collect();
    let value = json!({
        "date": block.date,
        "revision": block.revision,
        "company": block.company,
        "comments": comments,
        "notes": notes,
    });
    insert(doc, TITLE_BLOCK, value);
}

/// The ID of a part that the document has.
fn part(out: &n::Board, index: usize) -> Option<String> {
    let id = crate::drawings::part(index).id;
    out.components.contains_key(&id).then_some(id)
}

/// The ID of a layer that the document has.
fn layer(out: &n::Board, index: usize) -> Option<String> {
    let id = format!("layer-{index}");
    out.layers.contains_key(&id).then_some(id)
}

/// The owner of a picture or a barcode: `null` for one of the board. The outer `None` means that
/// the document does not have the part.
fn owner(out: &n::Board, component: Option<usize>) -> Option<Option<String>> {
    match component {
        None => Some(None),
        Some(index) => part(out, index).map(Some),
    }
}

fn variants(kept: &k::Kept, out: &n::Board, doc: &mut n::Document) {
    let mut whole = true;
    let mut records = Vec::new();
    for (index, details) in &kept.variants {
        let id = format!("variant-{index}");
        if !out.variants.contains_key(&id) {
            whole = false;
            continue;
        }
        let mut parts = Vec::new();
        for (component, said) in &details.parts {
            let Some(id) = part(out, *component) else {
                whole = false;
                continue;
            };
            parts.push(json!({
                "part": id,
                "exclude_from_bom": said.exclude_from_bom,
                "exclude_from_position_files": said.exclude_from_position_files,
                "fields": said.fields,
            }));
        }
        records.push(json!({
            "variant": id,
            "description": details.description,
            "parts": parts,
        }));
    }
    if !records.is_empty() {
        let said = answered(&kept.read_notes.variants, whole);
        insert(doc, VARIANTS, json!({ "variants": records, "notes": said }));
    }
}

/// Writes each picture file as one resource, and the pictures that show it.
fn pictures(kept: &k::Kept, out: &n::Board, budget: &Budget, doc: &mut n::Document) {
    let largest = (budget.max_string_bytes / 4)
        .saturating_mul(3)
        .min(budget.max_resource_bytes);
    // Half of what the models leave of a neutral file that can be read back.
    let held: u64 = doc
        .resources
        .values()
        .filter(|r| matches!(r.data, n::ResourceData::Embedded { .. }))
        .map(|r| encoded(r.byte_length))
        .fold(0, u64::saturating_add);
    let mut room = budget.max_input_bytes.saturating_sub(held) / 2;
    let mut files: BTreeMap<usize, Option<String>> = BTreeMap::new();
    let mut records = Vec::new();
    let mut lost = 0u64;
    for picture in &kept.pictures {
        let places = layer(out, picture.layer).zip(owner(out, picture.component));
        let Some((layer, owner)) = places else {
            lost = lost.saturating_add(1);
            continue;
        };
        let id = files.entry(picture.file).or_insert_with(|| {
            let file = kept.picture_files.get(picture.file)?;
            let length = file.bytes.len() as u64;
            if length > largest || encoded(length) > room {
                return None;
            }
            room = room.saturating_sub(encoded(length));
            let id = format!("picture-{}", picture.file);
            doc.resources.insert(id.clone(), resource(file));
            Some(id)
        });
        let Some(resource) = id else {
            lost = lost.saturating_add(1);
            continue;
        };
        records.push(json!({
            "resource": resource,
            "layer": layer,
            "part": owner,
            "position": [picture.at.x, picture.at.y],
            "scale": picture.scale,
            "locked": picture.locked,
        }));
    }
    if lost > 0 {
        let mut note = Note::new(
            "target.feature_dropped",
            Stage::Encode,
            "This picture is missing from the new file, because the file would get too large, or \
             because its part or its layer is missing",
        )
        .with_path(format!("/extensions/{PICTURES}"));
        note.count = lost;
        doc.notes.push(note);
    }
    if !records.is_empty() {
        let said = answered(&kept.read_notes.pictures, lost == 0);
        insert(doc, PICTURES, json!({ "pictures": records, "notes": said }));
    }
}

/// The length of this many bytes in base64.
fn encoded(length: u64) -> u64 {
    length.div_ceil(3).saturating_mul(4)
}

fn resource(file: &k::PictureFile) -> n::Resource {
    let digest: String = Sha256::digest(&file.bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    n::Resource {
        media_type: match file.kind {
            k::PictureKind::Png => "image/png",
            k::PictureKind::Jpeg => "image/jpeg",
        }
        .into(),
        byte_length: file.bytes.len() as u64,
        sha256: digest,
        original_name: None,
        data: n::ResourceData::Embedded {
            base64: base64::engine::general_purpose::STANDARD.encode(&file.bytes),
        },
        native_checksum: None,
        license: None,
    }
}

fn stroke(stroke: &k::TableStroke) -> Value {
    json!({ "width": stroke.width, "style": stroke.style, "color": stroke.color })
}

/// The record of a table whose lines and texts are all in the document, each with what it is
/// there, so that a target can tell whether somebody changed it since.
fn table(table: &k::Table, out: &n::Board) -> Option<Value> {
    let mut lines = Vec::new();
    for index in &table.graphics {
        let id = format!("graphic-{index}");
        let graphic = out.graphics.get(&id)?;
        let n::GraphicGeometry::Path { path } = &graphic.geometry else {
            return None;
        };
        let [used] = path.as_slice() else {
            return None;
        };
        let n::Curve::Line { start, end } = &used.curve else {
            return None;
        };
        let width = graphic.stroke.as_ref()?.width;
        lines.push(json!({
            "graphic": id,
            "line": [start.x, start.y, end.x, end.y],
            "width": width,
        }));
    }
    let mut texts = Vec::new();
    for index in &table.texts {
        let id = format!("text-{index}");
        let text = out.texts.get(&id)?;
        texts.push(json!({
            "id": id,
            "shows": text.text,
            "position": [text.position.x, text.position.y],
        }));
    }
    let cells: Vec<Value> = table.cells.iter().map(cell).collect();
    Some(json!({
        "layer": layer(out, table.layer)?,
        "locked": table.locked,
        "lines": lines,
        "texts": texts,
        "columns": table.columns,
        "column_widths": table.column_widths,
        "row_heights": table.row_heights,
        "outer_border": table.outer_border,
        "header_line": table.header_line,
        "row_lines": table.row_lines,
        "column_lines": table.column_lines,
        "border": stroke(&table.border),
        "separators": stroke(&table.separators),
        "cells": cells,
    }))
}

fn cell(cell: &k::TableCell) -> Value {
    json!({
        "text": cell.text,
        "from": [cell.from.x, cell.from.y],
        "to": [cell.to.x, cell.to.y],
        "margins": cell.margins,
        "span": cell.span,
        "angle": cell.angle,
        "face": cell.face,
        "size": cell.size,
        "pen": cell.pen,
        "line_spacing": cell.line_spacing,
        "bold": cell.bold,
        "italic": cell.italic,
        "across": cell.across,
        "up": cell.up,
        "mirrored": cell.mirrored,
    })
}

fn barcode(barcode: &k::Barcode, out: &n::Board) -> Option<Value> {
    Some(json!({
        "symbology": barcode.symbology,
        "layer": layer(out, barcode.layer)?,
        "part": owner(out, barcode.component)?,
        "position": [barcode.at.x, barcode.at.y],
        "angle": barcode.angle,
        "size": [barcode.width, barcode.height],
        "text": barcode.text,
        "text_height": barcode.text_height,
        "show_text": barcode.show_text,
        "error_correction": barcode.error_correction,
        "knockout": barcode.knockout,
        "margins": barcode.margins,
        "locked": barcode.locked,
    }))
}
