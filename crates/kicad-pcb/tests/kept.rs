#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
//! The title block, variants, pictures, tables, and barcodes that a read for a design keeps, on
//! our CC0 board `k10-keeps`. The numbers are those of its README.txt.

use board_model::kept::PictureKind;
use board_model::{InputFormat, ReadOutcome};
use kicad_pcb::KiCad;

const BOARD: &str = include_str!("boards/k10-keeps.kicad_pcb");
/// The first twelve bytes of a PNG file, and those of a JPEG file, in base64.
const PNG: &str = "iVBORw0KGgoAAAAN";
const JPEG: &str = "/9j/4AAQSkZJRgAB";

fn design(text: &str) -> ReadOutcome {
    kicad_pcb::read_for_design(text.as_bytes(), &Default::default()).unwrap()
}

/// A board with these items.
fn small(items: &str) -> String {
    format!(
        "(kicad_pcb (version 20260206) (generator \"pcbnew\") \
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) \
         (17 \"Dwgs.User\" user) (25 \"Edge.Cuts\" user)) \
         (gr_rect (start 0 0) (end 30 30) (stroke (width 0.1) (type solid)) (fill no) \
         (layer \"Edge.Cuts\")) {items})"
    )
}

fn image(data: &str) -> String {
    format!("(image (at 5 5) (layer \"F.SilkS\") (data \"{data}\"))")
}

fn says(read: &ReadOutcome, words: &str) -> bool {
    read.notes.iter().any(|n| n.message.contains(words))
}

#[test]
fn the_title_block_is_kept_whole() {
    let read = design(BOARD);
    let block = &read.board.kept.title_block;
    assert_eq!(read.board.name, "Keeps");
    assert_eq!(block.date, "2026-12-24");
    assert_eq!(block.revision, "B2");
    assert_eq!(block.company, "Dutchman Test");
    assert_eq!(block.comments.len(), 9);
    for (number, text) in &block.comments {
        assert_eq!(*text, format!("Comment {number}"));
    }
    // Each of the four notes is answered, word for word.
    let answered = &read.board.kept.read_notes.title_block;
    assert_eq!(answered.len(), 4);
    for message in answered {
        assert!(read.notes.iter().any(|n| n.message == *message));
    }
}

#[test]
fn a_comment_that_is_not_kept_leaves_its_note() {
    // KiCad 10.0.9 refuses a board with the comment 10.
    let read = design(&small(
        "(title_block (title \"T\") (rev \"1\") (comment 1 \"a\") (comment 10 \"b\"))",
    ));
    let kept = &read.board.kept;
    assert_eq!(kept.title_block.comments.len(), 1);
    assert_eq!(
        kept.read_notes.title_block.iter().collect::<Vec<_>>(),
        ["1 title block revision field(s) (omitted)"]
    );
    let long = "x".repeat(5_000);
    let read = design(&small(&format!("(title_block (company \"{long}\"))")));
    assert!(read.board.kept.title_block.company.is_empty());
    assert!(read.board.kept.read_notes.title_block.is_empty());
    assert!(says(&read, "title block company field(s) (omitted)"));
}

#[test]
fn a_variant_keeps_its_description_marks_and_fields() {
    let read = design(BOARD);
    let part = |name: &str| {
        let mut parts = read.board.components.iter();
        parts.position(|c| c.designator == name).unwrap()
    };
    let place = |name: &str| {
        let mut variants = read.board.variants.iter();
        variants.position(|v| v.name == name).unwrap()
    };
    let kept = &read.board.kept;
    let lite = &kept.variants[&place("LITE")];
    assert_eq!(lite.description, "The cheap one");
    let r1 = &lite.parts[&part("R1")];
    assert_eq!(r1.exclude_from_bom, Some(true));
    assert_eq!(r1.exclude_from_position_files, Some(true));
    assert_eq!(r1.fields["MPN"], "CD-2");
    // The value is among those of the variant itself.
    assert_eq!(r1.fields.len(), 1);
    let full = &kept.variants[&place("FULL")];
    assert_eq!(full.description, "");
    assert_eq!(full.parts[&part("R1")].fields["MPN"], "EF-3");
    assert_eq!(full.parts[&part("U1")].exclude_from_bom, Some(false));
    let said = |words: &str| {
        let mut notes = read.notes.iter();
        notes.any(|n| n.message.contains(words) && !kept.read_notes.variants.contains(&n.message))
    };
    assert!(!said("variant field(s)") && !said("variant setting(s)") && !said("description"));
}

#[test]
fn a_picture_file_is_kept_once() {
    let read = design(BOARD);
    let kept = &read.board.kept;
    assert_eq!(kept.pictures.len(), 3);
    assert_eq!(kept.picture_files.len(), 1);
    let file = &kept.picture_files[0];
    assert_eq!((file.kind, file.bytes.len()), (PictureKind::Png, 131));
    let layer = |i: usize| read.board.layers[i].name.as_str();
    let of_board: Vec<_> = (kept.pictures.iter())
        .filter(|p| p.component.is_none())
        .map(|p| (layer(p.layer), p.scale, p.locked))
        .collect();
    assert_eq!(
        of_board,
        [("F.SilkS", 0.5, false), ("Dwgs.User", 1.0, true)]
    );
    let of_part = kept.pictures.iter().find(|p| p.component.is_some());
    let of_part = of_part.unwrap();
    let part = &read.board.components[of_part.component.unwrap()];
    assert_eq!(part.designator, "R1");
    // KiCad's Y goes down.
    assert_eq!((of_part.at.x, of_part.at.y), (0.0, -6.0));
    assert_eq!(kept.read_notes.pictures.len(), 2);
}

#[test]
fn a_picture_that_is_none_is_left_out_with_its_reason() {
    for (item, reason) in [
        (
            image("iVBORw0KGgo*AAAN"),
            "whose base64 data is broken omitted",
        ),
        // Excess padding and nonzero unused bits cannot be saved as canonical base64.
        (
            image("iVBORw0KGgoA===="),
            "whose base64 data is broken omitted",
        ),
        (image("iVBORw0KGgp="), "whose base64 data is broken omitted"),
        (
            image("iVBORw0KGgoAAB=="),
            "whose base64 data is broken omitted",
        ),
        // Three characters are no whole bytes.
        (
            image("iVBORw0KGgoAAAA"),
            "whose base64 data is broken omitted",
        ),
        (image(""), "whose base64 data is broken omitted"),
        (
            image("R0lGODlhAQABAAAA"),
            "that are no PNG and no JPEG file omitted",
        ),
        (
            image(PNG).replace("(at 5 5)", "(at 5 5) (scale 0)"),
            "without a readable place, layer, or scale",
        ),
        (
            image(PNG).replace("(at 5 5)", "(at 5 5) (tint 1)"),
            "with a setting that we do not know, omitted",
        ),
        (
            image(PNG).replace("F.SilkS", "User.9"),
            "without a readable place, layer, or scale",
        ),
    ] {
        let read = design(&small(&item));
        assert!(read.board.kept.pictures.is_empty(), "{item}");
        assert!(read.board.kept.picture_files.is_empty(), "{item}");
        assert!(says(&read, reason), "{item}: {:?}", read.notes);
        assert!(read.board.kept.read_notes.pictures.is_empty());
    }
    for (data, kind) in [(PNG, PictureKind::Png), (JPEG, PictureKind::Jpeg)] {
        let read = design(&small(&image(data)));
        assert_eq!(read.board.kept.picture_files[0].kind, kind);
        assert_eq!(read.board.kept.picture_files[0].bytes.len(), 12);
    }
}

#[test]
fn a_picture_that_is_too_large_is_left_out() {
    // 12 bytes, then 8 MiB of zeros in lines of 3 KiB.
    let line = format!("\"{}\" ", "A".repeat(4_096));
    let data = format!("\"{PNG}\" {}", line.repeat(2_731));
    let item = image(PNG).replace(&format!("\"{PNG}\""), &data);
    let read = design(&small(&item));
    assert!(read.board.kept.pictures.is_empty());
    assert!(says(&read, "picture(s) larger than 8 MiB"));
}

#[test]
fn one_lost_picture_keeps_the_others_and_its_note() {
    let read = design(&small(&format!("{}{}", image(PNG), image("AAAA"))));
    let kept = &read.board.kept;
    assert_eq!(kept.pictures.len(), 1);
    // The note of the kept one is answered, the other's is not.
    assert_eq!(
        kept.read_notes.pictures.iter().collect::<Vec<_>>(),
        ["1 picture(s) placed on the board (\"image\") omitted"]
    );
    assert!(says(&read, "1 picture(s) that are no PNG"));
}

#[test]
fn a_table_keeps_its_columns_rows_and_merged_cells() {
    let read = design(BOARD);
    let [table] = read.board.kept.tables.as_slice() else {
        panic!("{:?}", read.board.kept.tables);
    };
    assert_eq!(read.board.layers[table.layer].name, "Dwgs.User");
    assert!(table.locked);
    assert_eq!(table.columns, 3);
    assert_eq!(table.column_widths, [8.0, 6.0, 4.0]);
    assert_eq!(table.row_heights, [3.0, 4.0, 5.0]);
    assert!(table.outer_border && table.row_lines && !table.column_lines);
    assert_eq!((table.border.width, table.separators.width), (0.2, 0.1));
    assert_eq!(table.border.style, "dash");
    let cells: Vec<_> = table
        .cells
        .iter()
        .map(|c| (c.text.as_str(), c.span))
        .collect();
    assert_eq!(cells[0], ("Wide", [2, 1]));
    assert_eq!(cells[1], ("", [0, 0]));
    assert_eq!(cells[2], ("Tall", [1, 2]));
    assert_eq!(cells[4], ("b\nc", [1, 1]));
    // The variable stays one.
    assert_eq!(cells[7].0, "${REVISION}");
    assert_eq!(table.cells[0].margins, [0.4, 0.3, 0.4, 0.3]);
    assert_eq!((table.cells[0].across, table.cells[0].up), (-1, 1));
    // The drawn form is still there: seven texts, for two cells are empty.
    assert_eq!(table.texts.len(), 7);
    assert!(!table.graphics.is_empty());
    assert_eq!(read.board.kept.read_notes.tables.len(), 1);
}

/// A table of one column and one row.
fn one_cell(font: &str) -> String {
    format!(
        "(table (column_count 1) (layer \"Dwgs.User\") \
         (border (external yes) (header no) (stroke (width 0.2) (type solid))) \
         (separators (rows no) (cols no) (stroke (width 0.1) (type solid))) \
         (column_widths 10) (row_heights 6) \
         (cells (table_cell \"A\" (start 5 5) (end 15 11) (margins 1 1 1 1) (span 1 1) \
         (layer \"Dwgs.User\") (effects (font (size 1 1) (thickness 0.15){font})))))"
    )
}

#[test]
fn a_table_that_is_not_kept_says_so() {
    const LOST: &str = "are now single lines and texts";
    let read = design(&small(&one_cell("")));
    assert_eq!(read.board.kept.tables.len(), 1);
    assert_eq!(read.board.kept.tables[0].graphics.len(), 4);
    assert!(!says(&read, LOST));
    let long = one_cell("").replace("\"A\"", &format!("\"{}\"", "A".repeat(20_000)));
    for item in [
        one_cell(" (glow yes)"),
        one_cell("").replace("(column_count 1)", "(column_count 2)"),
        one_cell("").replace("(row_heights 6)", "(row_heights 6 6)"),
        one_cell("").replace("(external yes)", "(external maybe)"),
        long,
    ] {
        let read = design(&small(&item));
        assert!(read.board.kept.tables.is_empty());
        assert!(says(&read, LOST), "{:?}", read.notes);
        // It is drawn as before.
        assert_eq!(read.board.texts.len(), 1);
    }
}

#[test]
fn a_barcode_that_is_not_drawn_keeps_its_settings() {
    let read = design(BOARD);
    let kept = &read.board.kept;
    // The QR code is drawn.
    let kinds: Vec<_> = (kept.barcodes.iter())
        .map(|b| (b.symbology.as_str(), b.text.as_str()))
        .collect();
    assert_eq!(kinds.len(), 5);
    for wanted in [
        ("microqr", "KEEP1"),
        ("datamatrix", "KEEP2"),
        ("code39", "KEEP3"),
        ("code128", "KEEP4"),
        ("code128", "TURNED"),
    ] {
        assert!(kinds.contains(&wanted), "{kinds:?}");
    }
    let turned = kept.barcodes.iter().find(|b| b.text == "TURNED").unwrap();
    assert!(turned.locked && turned.knockout && !turned.show_text);
    assert_eq!((turned.angle, turned.margins), (90.0, Some([1.0, 0.5])));
    assert_eq!(
        (turned.width, turned.height, turned.text_height),
        (6.0, 6.0, 1.0)
    );
    let micro = kept.barcodes.iter().find(|b| b.text == "KEEP1").unwrap();
    assert_eq!(micro.error_correction, Some('M'));
    let unsaid = |n: &&board_model::Note| {
        n.message.contains("barcode") && !kept.read_notes.barcodes.contains(&n.message)
    };
    assert_eq!(read.notes.iter().find(unsaid), None);
}

#[test]
fn a_barcode_of_a_kind_that_we_do_not_know_is_not_kept() {
    let code = |kind: &str| {
        small(&format!(
            "(barcode (at 5 5 0) (layer \"F.SilkS\") (size 6 6) (text \"A\") (text_height 1) \
             (type {kind}) (hide no) (knockout no))"
        ))
    };
    assert_eq!(design(&code("code39")).board.kept.barcodes.len(), 1);
    let read = design(&code("aztec"));
    assert!(read.board.kept.barcodes.is_empty());
    assert!(read.board.kept.read_notes.barcodes.is_empty());
    assert!(says(&read, "barcode(s) of an unsupported kind"));
}

#[test]
fn a_read_for_a_package_keeps_none_of_them() {
    let read = KiCad.read(BOARD.as_bytes()).unwrap();
    assert_eq!(read.board.kept, Default::default());
    // Nor does a board without them.
    let read = design(&small(""));
    assert_eq!(read.board.kept, Default::default());
}
