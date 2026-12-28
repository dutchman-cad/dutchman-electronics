//! The title block, the variants' further settings, pictures, tables, and barcodes of a board, for
//! a read that keeps a design. The forms are those of the published format
//! (https://dev-docs.kicad.org/en/file-formats/sexpr-intro/ and the board format page beside it)
//! and of our CC0 board `k10-keeps`, which KiCad 10.0.9 saved. What is not written there, such as
//! the words that a barcode or a cell may have, is what KiCad 10.0.9 took and saved when we ran it
//! as a program on changed copies of that board.
//!
//! A thing with a word that we do not know is not kept, so nothing is lost without a note.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

use board_model::kept::{
    Barcode, Kept, Picture, PictureFile, PictureKind, Table, TableCell, TableStroke, VariantPart,
};
use board_model::Point;

use crate::sexpr::{Node, MAX_SIZE};

/// The most bytes of one word of the title block, of a variant's field, or of a barcode.
const MAX_WORD: usize = 4_096;
/// The most bytes that all variants' fields of one board hold together.
const MAX_FIELD_BYTES: usize = 8 << 20;
/// The most bytes of one picture file, and of all different ones together.
const MAX_PICTURE: usize = 8 << 20;
const MAX_PICTURE_BYTES: usize = 24 << 20;
/// The most pictures, tables, cells of all tables, and barcodes that are kept.
const MAX_PICTURES: usize = 10_000;
const MAX_TABLES: usize = 1_000;
const MAX_CELLS: usize = 20_000;
const MAX_BARCODES: usize = 10_000;
/// The most bytes in one cell, and in all cells together.
const MAX_CELL: usize = 16_384;
const MAX_CELL_BYTES: usize = 8 << 20;

/// The first bytes of a PNG file, as our board `k10-keeps` has them. The PNG specification
/// (https://www.rfc-editor.org/rfc/rfc2083.txt): "The first eight bytes of a PNG file always
/// contain the following (decimal) values: 137 80 78 71 13 10 26 10".
const PNG: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];
/// The first bytes of a JPEG file. ITU-T T.81 (https://www.w3.org/Graphics/JPEG/itu-t81.pdf):
/// its table B.1 gives X'FFD8' for "Start of image", the format "shall begin with an SOI marker",
/// and "All markers shall be assigned two-byte codes: a X'FF' byte followed by a second byte",
/// so the next marker's first byte is FF.
const JPEG: [u8; 3] = [0xff, 0xd8, 0xff];

/// Which kind of kept thing answers a note.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    TitleBlock,
    Variant,
    Picture,
    Table,
    Barcode,
}

/// The notes that a kept thing answers: the words of each, and how many of its count.
pub(crate) type Answers = BTreeMap<Kind, BTreeMap<String, usize>>;

/// Collects what is kept while the board is read.
#[derive(Default)]
pub(crate) struct Keeper {
    /// Whether this read keeps a design.
    on: bool,
    kept: Kept,
    answers: Answers,
    /// The bytes of all picture files, and the files by a hash of their bytes.
    picture_bytes: usize,
    files: HashMap<u64, Vec<usize>>,
    cells: usize,
    cell_bytes: usize,
    field_bytes: usize,
}

/// Whether every list in a node has one of these names, and every bare word one of `words`.
fn knows(node: &Node, lists: &[&str], words: &[&str]) -> bool {
    node.args().iter().all(|item| match item {
        Node::List(_) => item.head().is_some_and(|head| lists.contains(&head)),
        Node::Atom(word) => words.contains(&word.as_str()),
        Node::Str(_) => false,
    })
}

/// A list of `yes` or `no`; `None` for another word.
fn yes_or_no(node: Option<&Node>) -> Option<bool> {
    let node = node?;
    match (node.args().len(), node.str_at(0)?) {
        (1, "yes") => Some(true),
        (1, "no") => Some(false),
        _ => None,
    }
}

/// `yes_or_no` of a word that may be missing, which means `otherwise`.
fn said(node: &Node, name: &str, otherwise: bool) -> Option<bool> {
    match node.child(name) {
        Some(found) => yes_or_no(Some(found)),
        None => Some(otherwise),
    }
}

/// The numbers of a list that has exactly `N`.
fn numbers<const N: usize>(node: Option<&Node>) -> Option<[f64; N]> {
    let node = node?;
    let found: Vec<f64> = node
        .args()
        .iter()
        .take(N.saturating_add(1))
        .map(|n| n.number().filter(|v| v.is_finite()))
        .collect::<Option<_>>()?;
    found.try_into().ok()
}

fn size(value: f64) -> Option<f64> {
    (value > 0.0 && value <= MAX_SIZE).then_some(value)
}

/// A place in the file, with Y up.
fn up(x: f64, y: f64) -> Point {
    Point { x, y: 0.0 - y }
}

/// Whether the node names its layer in the plain form `(layer "NAME")`.
fn plain_layer(node: &Node) -> bool {
    node.child("layer").is_some_and(|l| l.args().len() == 1)
}

fn picture_kind(bytes: &[u8]) -> Option<PictureKind> {
    if bytes.starts_with(&PNG) {
        Some(PictureKind::Png)
    } else if bytes.starts_with(&JPEG) {
        Some(PictureKind::Jpeg)
    } else {
        None
    }
}

/// Picture data uses whole padded groups of base64 digits. The font decoder also accepts
/// unpadded font data, so check the picture framing before using it.
fn picture_bytes(text: &str) -> Option<Vec<u8>> {
    let digits: Vec<u8> = text.bytes().filter(|c| !c.is_ascii_whitespace()).collect();
    let length = digits.len();
    if !length.is_multiple_of(4) {
        return None;
    }
    let padding = digits.iter().rev().take_while(|c| **c == b'=').count();
    if padding > 2 {
        return None;
    }
    if padding > 0 {
        let last = *digits.get(length.checked_sub(padding)?.checked_sub(1)?)?;
        let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let value = alphabet.iter().position(|c| *c == last)?;
        let mask = if padding == 2 { 15 } else { 3 };
        if value & mask != 0 {
            return None;
        }
    }
    let bytes = crate::fonts::base64(text)?;
    let expected = length
        .checked_div(4)?
        .checked_mul(3)?
        .checked_sub(padding)?;
    (!bytes.is_empty() && bytes.len() == expected).then_some(bytes)
}

impl Keeper {
    pub(crate) fn new(on: bool) -> Keeper {
        Keeper {
            on,
            ..Keeper::default()
        }
    }

    pub(crate) fn on(&self) -> bool {
        self.on
    }

    /// Says that a kept thing answers one of the notes with these words.
    fn answer(&mut self, kind: Kind, words: &str) {
        let answers = self.answers.entry(kind).or_default();
        let count = answers.entry(words.to_string()).or_default();
        *count = count.saturating_add(1);
    }

    /// How many pictures and barcodes are kept. They are in none of the board's other lists.
    pub(crate) fn placed(&self) -> usize {
        let barcodes = self.kept.barcodes.len();
        self.kept.pictures.len().saturating_add(barcodes)
    }

    /// Keeps the date, the revision, or the company of the title block, whose loss the note with
    /// these words says.
    pub(crate) fn title_word(&mut self, name: &str, value: &str, words: &str) {
        if !self.on || value.len() > MAX_WORD {
            return;
        }
        let block = &mut self.kept.title_block;
        let place = match name {
            "rev" => &mut block.revision,
            "date" => &mut block.date,
            "company" => &mut block.company,
            _ => return,
        };
        if place.is_empty() {
            *place = value.to_string();
            self.answer(Kind::TitleBlock, words);
        }
    }

    /// Keeps a comment of the title block. "N is a number from 1 to 9", says the published
    /// format, and KiCad 10.0.9 refuses a board with the comment 10.
    pub(crate) fn comment(&mut self, number: Option<f64>, value: &str, words: &str) {
        let number = number.and_then(|n| (1u8..=9).find(|k| f64::from(*k) == n));
        let (true, Some(number)) = (self.on && value.len() <= MAX_WORD, number) else {
            return;
        };
        let comments = &mut self.kept.title_block.comments;
        // The first of two with one number stays.
        if comments.contains_key(&number) {
            return;
        }
        comments.insert(number, value.to_string());
        self.answer(Kind::TitleBlock, words);
    }

    /// Keeps the description of the variant at this place of the board's list.
    pub(crate) fn describe_variant(&mut self, variant: usize, text: &str, words: &str) {
        if self.on && text.len() <= MAX_WORD {
            let details = self.kept.variants.entry(variant).or_default();
            details.description = text.to_string();
            self.answer(Kind::Variant, words);
        }
    }

    /// Keeps `(exclude_from_bom ...)` or `(exclude_from_pos_files ...)` of a part's variant.
    pub(crate) fn variant_setting(&mut self, item: &Node, part: &mut VariantPart, words: &str) {
        let place = match item.head() {
            Some("exclude_from_bom") => &mut part.exclude_from_bom,
            Some("exclude_from_pos_files") => &mut part.exclude_from_position_files,
            _ => return,
        };
        if let (true, None, Some(value)) = (self.on, &place, yes_or_no(Some(item))) {
            *place = Some(value);
            self.answer(Kind::Variant, words);
        }
    }

    /// Keeps a field of a part's variant.
    pub(crate) fn variant_field(
        &mut self,
        name: &str,
        value: &str,
        part: &mut VariantPart,
        words: &str,
    ) {
        let bytes = self
            .field_bytes
            .saturating_add(name.len())
            .saturating_add(value.len());
        let fits = name.len().max(value.len()) <= MAX_WORD && bytes <= MAX_FIELD_BYTES;
        if !self.on || name.is_empty() || !fits || part.fields.contains_key(name) {
            return;
        }
        self.field_bytes = bytes;
        part.fields.insert(name.to_string(), value.to_string());
        self.answer(Kind::Variant, words);
    }

    /// Puts what a part's entries say with the variant at this place. When two entries of one
    /// part name the same variant, what the first says stays; true when something was left out.
    pub(crate) fn variant_part(
        &mut self,
        variant: usize,
        component: usize,
        said: &VariantPart,
    ) -> bool {
        if *said == VariantPart::default() {
            return false;
        }
        let details = self.kept.variants.entry(variant).or_default();
        let part = details.parts.entry(component).or_default();
        let mut left = false;
        for (place, value) in [
            (&mut part.exclude_from_bom, said.exclude_from_bom),
            (
                &mut part.exclude_from_position_files,
                said.exclude_from_position_files,
            ),
        ] {
            match (&place, value) {
                (Some(_), Some(_)) => left = true,
                (None, Some(_)) => *place = value,
                (_, None) => {}
            }
        }
        for (name, value) in &said.fields {
            if part.fields.contains_key(name) {
                left = true;
            } else {
                part.fields.insert(name.clone(), value.clone());
            }
        }
        left
    }

    /// Keeps a picture, and gives the words of its note: `usual`, which a target with pictures
    /// leaves out, or why no target gets this one.
    pub(crate) fn picture(
        &mut self,
        node: &Node,
        layer: Option<usize>,
        component: Option<usize>,
        usual: &'static str,
    ) -> &'static str {
        if !self.on {
            return usual;
        }
        match self.read_picture(node, layer, component) {
            Ok(picture) => {
                self.kept.pictures.push(picture);
                self.answer(Kind::Picture, usual);
                usual
            }
            Err(why) => why,
        }
    }

    /// The published format: "The data token attribute defines the image data in the portable
    /// network graphics format (PNG) encoded with MIME type base64", and "The optional scale token
    /// attribute defines the SCALE_FACTOR of the image". KiCad 10.0.9 keeps the bytes of a JPEG
    /// file too, and refuses a whole board whose base64 is broken.
    fn read_picture(
        &mut self,
        node: &Node,
        layer: Option<usize>,
        component: Option<usize>,
    ) -> Result<Picture, &'static str> {
        const FORM: &str =
            "picture(s) without a readable place, layer, or scale, or with a setting that we do \
             not know, omitted";
        const TOO_LARGE: &str =
            "picture(s) larger than 8 MiB, or past the 24 MiB or the 10,000 pictures of a board, \
             omitted";
        let words = ["at", "layer", "scale", "locked", "data", "uuid", "tstamp"];
        let layer = layer
            .filter(|_| knows(node, &words, &["locked"]) && plain_layer(node))
            .ok_or(FORM)?;
        let [x, y] = numbers(node.child("at")).ok_or(FORM)?;
        let scale = match node.child("scale") {
            Some(scale) => numbers::<1>(Some(scale)).and_then(|[s]| size(s)),
            None => Some(1.0),
        };
        let scale = scale.ok_or(FORM)?;
        if self.kept.pictures.len() >= MAX_PICTURES {
            return Err(TOO_LARGE);
        }
        let data = node.child("data").map_or(&[][..], Node::args);
        // Four characters are three bytes. White space between them is not counted out here, so
        // leave some room for it.
        let mut length = 0usize;
        let mut text = String::new();
        for piece in data {
            let piece = piece.text().ok_or(FORM)?;
            length = length.saturating_add(piece.len());
            if length > MAX_PICTURE / 2 * 3 {
                return Err(TOO_LARGE);
            }
            text.push_str(piece);
        }
        let bytes = picture_bytes(&text).ok_or("picture(s) whose base64 data is broken omitted")?;
        if bytes.len() > MAX_PICTURE {
            return Err(TOO_LARGE);
        }
        let kind =
            picture_kind(&bytes).ok_or("picture(s) that are no PNG and no JPEG file omitted")?;
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        let same = self.files.entry(hasher.finish()).or_default();
        let held = same.iter().copied().find(|index| {
            let file = self.kept.picture_files.get(*index);
            file.is_some_and(|file| file.bytes == bytes)
        });
        let file = match held {
            Some(file) => file,
            None => {
                let all = self.picture_bytes.saturating_add(bytes.len());
                if all > MAX_PICTURE_BYTES {
                    return Err(TOO_LARGE);
                }
                self.picture_bytes = all;
                let index = self.kept.picture_files.len();
                same.push(index);
                self.kept.picture_files.push(PictureFile { kind, bytes });
                index
            }
        };
        Ok(Picture {
            file,
            layer,
            component,
            at: up(x, y),
            scale,
            locked: crate::marks::locked(node),
        })
    }

    /// Keeps a barcode that is not drawn, whose loss the note with these words says.
    pub(crate) fn barcode(
        &mut self,
        node: &Node,
        layer: Option<usize>,
        component: Option<usize>,
        words: &str,
    ) {
        if !self.on || self.kept.barcodes.len() >= MAX_BARCODES {
            return;
        }
        if let Some(found) = layer.and_then(|layer| barcode(node, layer, component)) {
            self.kept.barcodes.push(found);
            self.answer(Kind::Barcode, words);
        }
    }

    /// Keeps a table whose drawn lines are `graphics` and whose cells' texts are `texts`. False
    /// when it is not kept as a table. `said` counts, for their words, the notes on its lines that
    /// the kept table answers: a line drawn solid, or one of zero width that is omitted.
    pub(crate) fn table(
        &mut self,
        node: &Node,
        layer: usize,
        (graphics, texts): (Vec<usize>, Vec<usize>),
        said: [(usize, &str); 2],
    ) -> bool {
        let Some(found) = table(node, layer, (graphics, texts)) else {
            return false;
        };
        let cells = self.cells.saturating_add(found.cells.len());
        let bytes = found.cells.iter().fold(self.cell_bytes, |sum, cell| {
            sum.saturating_add(cell.text.len())
        });
        if self.kept.tables.len() >= MAX_TABLES || cells > MAX_CELLS || bytes > MAX_CELL_BYTES {
            return false;
        }
        (self.cells, self.cell_bytes) = (cells, bytes);
        self.kept.tables.push(found);
        for (count, words) in said {
            for _ in 0..count {
                self.answer(Kind::Table, words);
            }
        }
        true
    }

    /// What is kept, and the notes that it answers.
    pub(crate) fn finish(self) -> (Kept, Answers) {
        (self.kept, self.answers)
    }
}

/// A barcode in the form that KiCad 10.0.9 saves (`k10-keeps`): `(at X Y ANGLE)`, a size, the text
/// and its height, the type, `ecc_level` for the two QR kinds only, `hide`, `knockout`, and the
/// margins.
fn barcode(node: &Node, layer: usize, component: Option<usize>) -> Option<Barcode> {
    let words = [
        "at",
        "layer",
        "size",
        "text",
        "text_height",
        "type",
        "ecc_level",
        "hide",
        "knockout",
        "margins",
        "locked",
        "uuid",
    ];
    if !knows(node, &words, &["locked"]) || !plain_layer(node) {
        return None;
    }
    let at = node.child("at")?;
    let [x, y, angle] = match at.args().len() {
        2 => numbers::<2>(Some(at)).map(|[x, y]| [x, y, 0.0])?,
        _ => numbers::<3>(Some(at))?,
    };
    let [width, height] = numbers(node.child("size"))?;
    let [text_height] = numbers(node.child("text_height"))?;
    let text = node.child("text")?.str_at(0)?;
    let symbology = node.child("type")?.str_at(0)?;
    let levels = match symbology {
        "qr" | "microqr" => true,
        "datamatrix" | "code39" | "code128" => false,
        _ => return None,
    };
    let error_correction = match node.child("ecc_level") {
        None => None,
        Some(level) => match level.str_at(0)? {
            "L" if levels => Some('L'),
            "M" if levels => Some('M'),
            "Q" if levels => Some('Q'),
            "H" if levels => Some('H'),
            _ => return None,
        },
    };
    let margins = match node.child("margins") {
        None => None,
        Some(margins) => {
            let sides: [f64; 2] = numbers(Some(margins))?;
            if !sides.iter().all(|v| (0.0..=MAX_SIZE).contains(v)) {
                return None;
            }
            Some(sides)
        }
    };
    (text.len() <= MAX_WORD).then_some(())?;
    Some(Barcode {
        symbology: symbology.to_string(),
        layer,
        component,
        at: up(x, y),
        angle,
        width: size(width)?,
        height: size(height)?,
        text: text.to_string(),
        text_height: size(text_height)?,
        show_text: !said(node, "hide", false)?,
        error_correction,
        knockout: said(node, "knockout", false)?,
        margins,
        locked: crate::marks::locked(node),
    })
}

/// The pen of a table's lines. The published format names the types of a stroke; `solid`,
/// `default`, and `dash_dot_dot` came back from KiCad 10.0.9 as they were, and so did the color.
fn stroke(node: &Node) -> Option<TableStroke> {
    let stroke = node.child("stroke")?;
    if !knows(stroke, &["width", "type", "color"], &[]) {
        return None;
    }
    let [width] = numbers(stroke.child("width"))?;
    let style = match stroke.child("type") {
        Some(style) => style.str_at(0)?,
        None => "default",
    };
    let styles = [
        "default",
        "solid",
        "dash",
        "dot",
        "dash_dot",
        "dash_dot_dot",
    ];
    if !styles.contains(&style) || !(0.0..=MAX_SIZE).contains(&width) {
        return None;
    }
    let color = match stroke.child("color") {
        None => None,
        Some(color) => {
            let [r, g, b, a]: [f64; 4] = numbers(Some(color))?;
            let channel = |v: f64| (0.0..=255.0).contains(&v);
            if !(channel(r) && channel(g) && channel(b) && (0.0..=1.0).contains(&a)) {
                return None;
            }
            Some([r, g, b, a])
        }
    };
    Some(TableStroke {
        width,
        style: style.to_string(),
        color,
    })
}

fn sizes(node: Option<&Node>) -> Option<Vec<f64>> {
    let sizes = node?.args();
    if sizes.is_empty() || sizes.len() > MAX_CELLS {
        return None;
    }
    sizes.iter().map(|n| n.number().and_then(size)).collect()
}

/// A table in the form that KiCad 10.0.9 saves (`k10-keeps`).
fn table(node: &Node, layer: usize, (graphics, texts): (Vec<usize>, Vec<usize>)) -> Option<Table> {
    let words = [
        "column_count",
        "uuid",
        "locked",
        "layer",
        "border",
        "separators",
        "column_widths",
        "row_heights",
        "cells",
    ];
    if !knows(node, &words, &["locked"]) || !plain_layer(node) {
        return None;
    }
    let border = node.child("border")?;
    let separators = node.child("separators")?;
    if !knows(border, &["external", "header", "stroke"], &[])
        || !knows(separators, &["rows", "cols", "stroke"], &[])
    {
        return None;
    }
    let column_widths = sizes(node.child("column_widths"))?;
    let row_heights = sizes(node.child("row_heights"))?;
    let columns = column_widths.len();
    let [count]: [f64; 1] = numbers(node.child("column_count"))?;
    let listed = node.child("cells")?.args();
    let all = columns.checked_mul(row_heights.len())?;
    if count != columns as f64 || listed.len() != all || all > MAX_CELLS {
        return None;
    }
    let name = node.child("layer")?.str_at(0)?;
    Some(Table {
        layer,
        locked: crate::marks::locked(node),
        graphics,
        texts,
        columns,
        column_widths,
        row_heights,
        outer_border: yes_or_no(border.child("external"))?,
        header_line: yes_or_no(border.child("header"))?,
        row_lines: yes_or_no(separators.child("rows"))?,
        column_lines: yes_or_no(separators.child("cols"))?,
        border: stroke(border)?,
        separators: stroke(separators)?,
        cells: listed
            .iter()
            .map(|c| cell(c, name))
            .collect::<Option<_>>()?,
    })
}

fn cell(node: &Node, layer: &str) -> Option<TableCell> {
    // `render_cache` is the drawn form of the letters, which KiCad makes itself.
    let words = [
        "start",
        "end",
        "margins",
        "span",
        "angle",
        "layer",
        "uuid",
        "effects",
        "render_cache",
    ];
    let items = node.args();
    let known = items.iter().skip(1).all(|item| {
        let head = item.head();
        head.is_some_and(|head| words.contains(&head))
    });
    let own_layer = node.child("layer").and_then(|l| l.str_at(0));
    if node.head() != Some("table_cell") || !known || !plain_layer(node) || own_layer != Some(layer)
    {
        return None;
    }
    let text = node.str_at(0).filter(|text| text.len() <= MAX_CELL)?;
    let [x0, y0] = numbers(node.child("start"))?;
    let [x1, y1] = numbers(node.child("end"))?;
    let margins: [f64; 4] = numbers(node.child("margins"))?;
    if !margins.iter().all(|m| (0.0..=MAX_SIZE).contains(m)) {
        return None;
    }
    let span: [f64; 2] = numbers(node.child("span"))?;
    let whole = |v: f64| {
        let fits = v.fract() == 0.0 && (0.0..=MAX_CELLS as f64).contains(&v);
        fits.then_some(v as u32)
    };
    let angle = match node.child("angle") {
        None => 0.0,
        Some(angle) => {
            let [angle] = numbers(Some(angle))?;
            [0.0, 90.0, 180.0, 270.0]
                .into_iter()
                .find(|turn| *turn == angle)?
        }
    };
    let effects = node.child("effects")?;
    let font = effects.child("font")?;
    // KiCad 10.0.9 names the words of a cell's font when it meets another: "Expecting face, size,
    // line_spacing, thickness, bold, or italic."
    let letters = [
        "face",
        "size",
        "line_spacing",
        "thickness",
        "bold",
        "italic",
    ];
    if !knows(effects, &["font", "justify"], &[]) || !knows(font, &letters, &["bold", "italic"]) {
        return None;
    }
    let sides = ["left", "right", "top", "bottom", "mirror"];
    let justify = effects.child("justify");
    if justify.is_some_and(|j| !knows(j, &[], &sides)) {
        return None;
    }
    let has = |side: &str| justify.is_some_and(|j| j.has_flag(side));
    let between = |low: &str, high: &str| match (has(low), has(high)) {
        (true, false) => Some(-1),
        (false, true) => Some(1),
        (false, false) => Some(0),
        (true, true) => None,
    };
    let flag = |name: &str| match font.child(name) {
        Some(found) => yes_or_no(Some(found)),
        None => Some(font.has_flag(name)),
    };
    let one = |name: &str| match font.child(name) {
        Some(found) => numbers::<1>(Some(found)).and_then(|[v]| size(v)).map(Some),
        None => Some(None),
    };
    let [height, width] = numbers(font.child("size"))?;
    let face = match font.child("face") {
        Some(face) => Some(face.str_at(0).filter(|f| f.len() <= MAX_WORD)?.to_string()),
        None => None,
    };
    Some(TableCell {
        text: text.to_string(),
        from: up(x0, y0),
        to: up(x1, y1),
        margins,
        span: [whole(span[0])?, whole(span[1])?],
        angle,
        face,
        size: [size(height)?, size(width)?],
        pen: one("thickness")?,
        line_spacing: one("line_spacing")?,
        bold: flag("bold")?,
        italic: flag("italic")?,
        across: between("left", "right")?,
        up: between("bottom", "top")?,
        mirrored: has("mirror"),
    })
}
