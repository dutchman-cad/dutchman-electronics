//! What a design holds that is no shape of the board: the title block, more of the assembly
//! variants, pictures, tables, and barcodes. Only a read that keeps a design gives them, and a
//! target without a place for one of them loses what the read's notes say.

use std::collections::{BTreeMap, BTreeSet};

use crate::Point;

/// What the source holds beyond the shapes of the board. It is empty when there is nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Kept {
    pub title_block: TitleBlock,
    /// More of the variants of [`crate::Board::variants`], by their index there.
    pub variants: BTreeMap<usize, VariantDetails>,
    /// Each picture file once, however many pictures show it.
    pub picture_files: Vec<PictureFile>,
    pub pictures: Vec<Picture>,
    pub tables: Vec<Table>,
    pub barcodes: Vec<Barcode>,
    /// The messages of the read's notes that hold only for a target without a place for what is
    /// kept here.
    pub read_notes: KeptNotes,
}

/// The messages of the read's notes that each kind of kept thing answers whole.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeptNotes {
    pub title_block: BTreeSet<String>,
    pub variants: BTreeSet<String>,
    pub pictures: BTreeSet<String>,
    pub tables: BTreeSet<String>,
    pub barcodes: BTreeSet<String>,
}

/// The words of the drawing's title block beside the title, which is [`crate::Board::name`]. A
/// word that the source does not state is empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TitleBlock {
    pub date: String,
    pub revision: String,
    pub company: String,
    /// The comments by their number.
    pub comments: BTreeMap<u8, String>,
}

/// What a variant says beyond [`crate::Variant`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VariantDetails {
    pub description: String,
    /// By index into [`crate::Board::components`].
    pub parts: BTreeMap<usize, VariantPart>,
}

/// What a variant changes of one part beyond its fitted state and its value.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VariantPart {
    pub exclude_from_bom: Option<bool>,
    pub exclude_from_position_files: Option<bool>,
    /// The part's own fields by name.
    pub fields: BTreeMap<String, String>,
}

/// The kind of a picture file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureKind {
    Png,
    Jpeg,
}

/// A picture file, byte for byte as the source holds it. Nobody has decoded it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureFile {
    pub kind: PictureKind,
    pub bytes: Vec<u8>,
}

/// A picture placed on the board.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// Index into [`Kept::picture_files`].
    pub file: usize,
    /// Index into [`crate::Board::layers`].
    pub layer: usize,
    /// The part whose footprint holds it: an index into [`crate::Board::components`].
    pub component: Option<usize>,
    /// The middle of the picture, in board coordinates. For a picture in a footprint it is the
    /// distance from the part as the source stores it: before the part's turn, and for a part on
    /// the bottom already as seen through the board.
    pub at: Point,
    /// 1 is the size that the file itself states.
    pub scale: f64,
    pub locked: bool,
}

/// The pen of a table's lines.
#[derive(Clone, Debug, PartialEq)]
pub struct TableStroke {
    pub width: f64,
    /// `solid`, `default` (the program's own choice), `dash`, `dot`, `dash_dot`, or
    /// `dash_dot_dot`.
    pub style: String,
    /// Red, green, and blue from 0 to 255, and how opaque it is from 0 to 1.
    pub color: Option<[f64; 4]>,
}

/// A table of texts. It is also drawn: its lines and texts are among the board's.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    /// Index into [`crate::Board::layers`].
    pub layer: usize,
    pub locked: bool,
    /// The lines that draw it: indexes into [`crate::Board::graphics`].
    pub graphics: Vec<usize>,
    /// The texts of its cells: indexes into [`crate::Board::texts`].
    pub texts: Vec<usize>,
    pub columns: usize,
    pub column_widths: Vec<f64>,
    pub row_heights: Vec<f64>,
    /// Whether the lines round the table, below its first row, between its rows, and between its
    /// columns are drawn.
    pub outer_border: bool,
    pub header_line: bool,
    pub row_lines: bool,
    pub column_lines: bool,
    /// The pen of the outer border and the header line.
    pub border: TableStroke,
    /// The pen of the lines between rows and columns.
    pub separators: TableStroke,
    /// Row by row.
    pub cells: Vec<TableCell>,
}

/// One cell of a table.
#[derive(Clone, Debug, PartialEq)]
pub struct TableCell {
    /// As the source stores it, with its variables.
    pub text: String,
    /// The upper left and the lower right corner.
    pub from: Point,
    pub to: Point,
    /// Left, top, right, bottom.
    pub margins: [f64; 4],
    /// How many columns and rows it covers. A cell under a merged one covers none.
    pub span: [u32; 2],
    /// The turn of the text in the cell, in degrees; 0, 90, 180, or 270.
    pub angle: f64,
    /// The font's name; `None` is the program's own font.
    pub face: Option<String>,
    /// The letters' height and width as the source states them.
    pub size: [f64; 2],
    pub pen: Option<f64>,
    pub line_spacing: Option<f64>,
    pub bold: bool,
    pub italic: bool,
    /// -1 is left, 0 the middle, and 1 right.
    pub across: i8,
    /// -1 is the bottom, 0 the middle, and 1 the top.
    pub up: i8,
    pub mirrored: bool,
}

/// A barcode that is not drawn, with its settings. One that is drawn is among the board's
/// graphics.
#[derive(Clone, Debug, PartialEq)]
pub struct Barcode {
    /// `qr`, `microqr`, `datamatrix`, `code39`, or `code128`.
    pub symbology: String,
    /// Index into [`crate::Board::layers`].
    pub layer: usize,
    /// The part whose footprint holds it: an index into [`crate::Board::components`].
    pub component: Option<usize>,
    /// As in [`Picture::at`].
    pub at: Point,
    /// Degrees, as the source stores them.
    pub angle: f64,
    pub width: f64,
    pub height: f64,
    pub text: String,
    pub text_height: f64,
    pub show_text: bool,
    /// `L`, `M`, `Q`, or `H`, for the kinds that have a choice.
    pub error_correction: Option<char>,
    pub knockout: bool,
    /// The free space of a knockout, across and up.
    pub margins: Option<[f64; 2]>,
    pub locked: bool,
}
