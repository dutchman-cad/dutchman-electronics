#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
//! KiCad to KiCad keeps the title block, the variants, the pictures, the tables, and the barcodes.
//! The board is our CC0 `k10-keeps`; the numbers are those of its README.txt.
#![cfg(feature = "kicad")]

use board_model::kept::Kept;
use board_model::ReadOutcome;
use dutchman_board_core::{Budget, Note};
use dutchman_board_model::Document;
use kicad_pcb::sexpr::{parse, Node};

const KEEPS: &str = include_str!("../../kicad-pcb/tests/boards/k10-keeps.kicad_pcb");
const KINDS: [&str; 5] = ["title_block", "variants", "pictures", "tables", "barcodes"];

fn design(text: &str) -> ReadOutcome {
    kicad_pcb::read_for_design(text.as_bytes(), &Default::default()).unwrap()
}

fn document(text: &str) -> Document {
    board_neutral::convert_read(&design(text)).unwrap()
}

fn write(document: &Document) -> (String, Vec<Note>) {
    let out = dutchman_board_format_kicad::encode(document, &Budget::default(), false).unwrap();
    (String::from_utf8(out.bytes).unwrap(), out.notes)
}

/// What is kept, without the places in lists that an order of drawing changes.
fn plain(read: &ReadOutcome) -> Kept {
    let mut kept = read.board.kept.clone();
    let layer = |i: usize| read.board.layers[i].name.clone();
    // The layers may stand elsewhere in the list, so compare their names.
    let names: Vec<String> = (kept.pictures.iter().map(|p| p.layer))
        .chain(kept.tables.iter().map(|t| t.layer))
        .chain(kept.barcodes.iter().map(|b| b.layer))
        .map(layer)
        .collect();
    kept.title_block
        .comments
        .insert(0, format!("layers: {names:?}"));
    for picture in &mut kept.pictures {
        picture.layer = 0;
    }
    for table in &mut kept.tables {
        table.layer = 0;
        table.graphics = vec![table.graphics.len()];
        table.texts = vec![table.texts.len()];
    }
    for barcode in &mut kept.barcodes {
        barcode.layer = 0;
    }
    kept
}

#[test]
fn everything_comes_back_and_a_second_write_is_the_same() {
    let source = document(KEEPS);
    let (once, notes) = write(&source);
    let (first, back) = (design(KEEPS), design(&once));
    assert_eq!(plain(&back), plain(&first));
    assert_eq!(back.board.name, first.board.name);
    assert_eq!(back.board.variants, first.board.variants);
    let (twice, _) = write(&document(&once));
    assert_eq!(twice, once);
    for kind in KINDS {
        let path = format!("/extensions/board_neutral.{kind}");
        let mut paths = notes.iter().flat_map(|n| &n.field_paths);
        assert!(!paths.any(|p| p.starts_with(&path)), "{notes:?}");
    }
    assert!(!notes
        .iter()
        .flat_map(|n| &n.field_paths)
        .any(|p| p.starts_with("/resources")));
}

#[test]
fn the_board_has_kicads_own_words() {
    let (text, _) = write(&document(KEEPS));
    let root = parse(&text).unwrap();
    let block = root.child("title_block").unwrap();
    let heads: Vec<_> = block.args().iter().filter_map(Node::head).collect();
    assert_eq!(&heads[..5], ["title", "date", "rev", "company", "comment"]);
    assert_eq!(heads.len(), 13);
    assert_eq!(root.children("image").count(), 2);
    assert_eq!(root.children("table").count(), 1);
    assert_eq!(root.children("barcode").count(), 5);
    let table = root.child("table").unwrap();
    assert_eq!(table.child("cells").unwrap().args().len(), 9);
    // The table is there once, not also as lines and texts.
    let shown = |words: &str| {
        let mut texts = root.children("gr_text");
        texts.any(|t| t.str_at(0) == Some(words))
    };
    assert!(!shown("Wide") && !shown("Tall"));
    // The data lines are those that KiCad saved.
    let lines = |root: &Node| {
        let data = root.child("image").unwrap().child("data").unwrap();
        data.args().to_vec()
    };
    assert_eq!(lines(&root), lines(&parse(KEEPS).unwrap()));
    let part = (root.children("footprint"))
        .find(|f| f.child("image").is_some())
        .unwrap();
    let lite = part.child("variant").unwrap();
    let heads: Vec<_> = lite.args().iter().filter_map(Node::head).collect();
    assert_eq!(
        heads,
        [
            "name",
            "dnp",
            "exclude_from_bom",
            "exclude_from_pos_files",
            "field",
            "field"
        ]
    );
}

#[test]
fn the_document_holds_a_picture_file_once() {
    let document = document(KEEPS);
    let pictures = &document.extensions[board_neutral::PICTURES].value["pictures"];
    assert_eq!(pictures.as_array().unwrap().len(), 3);
    let images: Vec<_> = (document.resources.values())
        .filter(|r| r.media_type == "image/png")
        .collect();
    assert_eq!(images.len(), 1);
    assert_eq!(images[0].byte_length, 131);
    // The document goes through its file unchanged.
    let budget = Budget::default();
    let bytes = dutchman_board_format_neutral::encode(&document, &budget).unwrap();
    let again = dutchman_board_format_neutral::decode(&bytes.bytes, &budget).unwrap();
    assert_eq!(write(&again.document).0, write(&document).0);
}

#[test]
fn a_note_of_the_read_stays_only_where_it_is_true() {
    let document = document(KEEPS);
    let kept = dutchman_board_format_kicad::SharedSettings::new(&document);
    for words in [
        "title block date field(s)",
        "title block comment field(s)",
        "footprint variant field(s) MPN",
        "footprint variant setting(s) exclude_from_bom",
        "board variant description(s)",
        "picture(s) placed on the board",
        "picture(s) placed in footprints",
        "table stroke(s) with a non-solid style",
        "barcode(s) of an unsupported kind",
    ] {
        let note = document.notes.iter().find(|n| n.message.contains(words));
        assert!(kept.keeps(note.unwrap()), "{words}");
    }
    // Circuit JSON has no picture, so the note stays, and nothing else is said of the file.
    let out =
        dutchman_board_format_tscircuit::encode(&document, &Budget::default(), false).unwrap();
    assert!(!out
        .notes
        .iter()
        .flat_map(|n| &n.field_paths)
        .any(|p| { p.starts_with("/resources") || p.starts_with("/extensions/board_neutral.") }));
    assert!(document
        .notes
        .iter()
        .any(|n| n.message.contains("picture(s) placed on the board")));
}

#[test]
fn a_changed_table_is_written_as_it_is_drawn() {
    let mut document = document(KEEPS);
    let board = document.boards.values_mut().next().unwrap();
    let text = board.texts.values_mut().find(|t| t.text == "Tall").unwrap();
    text.text = "Taller".into();
    let (written, notes) = write(&document);
    let root = parse(&written).unwrap();
    assert_eq!(root.children("table").count(), 0);
    let mut texts = root.children("gr_text");
    assert!(texts.any(|t| t.str_at(0) == Some("Taller")));
    assert!(notes.iter().any(|n| n
        .message
        .contains("This table was changed after we read it")));
    // What the reader said of its lines is true again.
    let kept = dutchman_board_format_kicad::SharedSettings::new(&document);
    let note = (document.notes.iter()).find(|n| n.message.contains("table stroke(s)"));
    assert!(!kept.keeps(note.unwrap()));
}

#[test]
fn a_damaged_record_is_noted_and_the_rest_is_written() {
    let mut document = document(KEEPS);
    let mut change = |key: &str, change: &dyn Fn(&mut serde_json::Value)| {
        let extension = document.extensions.get_mut(key).unwrap();
        change(&mut extension.value);
    };
    change(board_neutral::PICTURES, &|v| {
        v["pictures"][0]["resource"] = "nothing".into();
    });
    change(board_neutral::BARCODES, &|v| {
        v["barcodes"][0]["symbology"] = "qr) (net 1".into();
    });
    change(board_neutral::TITLE_BLOCK, &|v| {
        v["comments"] = serde_json::json!({ "10": "no such comment" });
    });
    change(board_neutral::VARIANTS, &|v| {
        v["variants"][0]["parts"][0]["part"] = "component-999".into();
    });
    let (text, notes) = write(&document);
    let root = parse(&text).unwrap();
    let in_parts: usize = (root.children("footprint"))
        .map(|f| f.children("image").count())
        .sum();
    assert_eq!(root.children("image").count() + in_parts, 2);
    assert_eq!(root.children("barcode").count(), 4);
    assert_eq!(root.child("title_block").unwrap().args().len(), 1);
    for kind in ["pictures", "barcodes", "title_block", "variants"] {
        let path = format!("/extensions/board_neutral.{kind}");
        let mut paths = notes.iter().flat_map(|n| &n.field_paths);
        assert!(paths.any(|p| p.starts_with(&path)), "{kind}: {notes:?}");
    }
    let kept = dutchman_board_format_kicad::SharedSettings::new(&document);
    let note = (document.notes.iter()).find(|n| n.message.contains("picture(s) placed"));
    assert!(!kept.keeps(note.unwrap()));
}

#[test]
fn a_board_without_them_has_no_new_records() {
    let text = include_str!("../../kicad-pcb/tests/boards/k10-marks.kicad_pcb");
    let mut document = document(text);
    for kind in ["pictures", "tables", "barcodes"] {
        let key = format!("board_neutral.{kind}");
        assert!(!document.extensions.contains_key(&key));
    }
    // An older document, without any of the records, is written with its title alone.
    let mut keeps = self::document(KEEPS);
    keeps.extensions.clear();
    let (written, _) = write(&keeps);
    assert!(written.contains("(title_block (title \"Keeps\"))\n"));
    document.extensions.clear();
    assert!(write(&document).0.starts_with("(kicad_pcb "));
}

#[test]
fn a_group_with_a_table_in_it_loses_nothing() {
    let table = "(table (column_count 1) (uuid \"t\") (layer \"Dwgs.User\") \
        (border (external yes) (header no) (stroke (width 0.2) (type solid))) \
        (separators (rows no) (cols no) (stroke (width 0.1) (type solid))) \
        (column_widths 10) (row_heights 6) \
        (cells (table_cell \"A\" (start 5 5) (end 15 11) (margins 1 1 1 1) (span 1 1) \
        (layer \"Dwgs.User\") (effects (font (size 1 1) (thickness 0.15))))))";
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"pcbnew\") \
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (17 \"Dwgs.User\" user) \
         (25 \"Edge.Cuts\" user)) \
         (gr_rect (start 0 0) (end 30 30) (stroke (width 0.1) (type solid)) (fill no) \
         (layer \"Edge.Cuts\")) {table} \
         (gr_text \"B\" (at 20 20 0) (layer \"Dwgs.User\") (uuid \"b\") \
         (effects (font (size 1 1) (thickness 0.15)))) \
         (group \"G\" (uuid \"g\") (members \"t\" \"b\")))"
    );
    let (written, notes) = write(&document(&text));
    let root = parse(&written).unwrap();
    let group = root.child("group").unwrap();
    assert_eq!(group.child("members").unwrap().args().len(), 2);
    assert!(!notes
        .iter()
        .flat_map(|n| &n.field_paths)
        .any(|p| p.contains("/groups/")));
}

#[test]
fn a_malformed_record_list_keeps_the_omission_note() {
    for kind in ["variants", "pictures", "tables", "barcodes"] {
        let mut document = document(KEEPS);
        let key = format!("board_neutral.{kind}");
        document.extensions.get_mut(&key).unwrap().value[kind] = false.into();
        let (_, notes) = write(&document);
        assert!(
            notes
                .iter()
                .flat_map(|n| &n.field_paths)
                .any(|p| p.starts_with(&format!("/extensions/{key}/"))),
            "{kind}: {notes:?}"
        );
        let settings = dutchman_board_format_kicad::SharedSettings::new(&document);
        for note in &document.notes {
            if note.message.contains(match kind {
                "variants" => "variant ",
                "pictures" => "picture(s) ",
                "tables" => "table stroke(s) ",
                _ => "barcode",
            }) {
                assert!(!settings.keeps(note), "{}", note.message);
            }
        }
    }
}
