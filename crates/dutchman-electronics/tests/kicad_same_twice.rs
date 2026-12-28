//! A KiCad board that is converted to KiCad comes back the same when it is converted again.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]
#![cfg(feature = "kicad")]

use dutchman_board_core::Budget;
use kicad_pcb::sexpr::{parse, Node};

/// The board after a conversion to KiCad.
fn converted(text: &str) -> String {
    let read = kicad_pcb::read_for_design(text.as_bytes(), &Default::default()).unwrap();
    let document = board_neutral::convert_read(&read).unwrap();
    let out = dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    String::from_utf8(out.bytes).unwrap()
}

/// The first point of each drawing on the board's edge, in the file's order.
fn edge(text: &str) -> Vec<(String, f64, f64)> {
    let root = parse(text).unwrap();
    (root.args().iter())
        .filter(|n| n.child("layer").and_then(|l| l.str_at(0)) == Some("Edge.Cuts"))
        .map(|n| {
            let at = ["start", "center"].iter().find_map(|name| n.child(name));
            let (x, y) = at.and_then(Node::pair).unwrap();
            (n.head().unwrap().to_string(), x, y)
        })
        .collect()
}

#[test]
fn the_lines_of_the_edge_keep_their_order() {
    let line = |a: (i32, i32), b: (i32, i32)| {
        format!(
            "(gr_line (start {} {}) (end {} {}) (stroke (width 0.1) (type solid)) (layer \"Edge.Cuts\"))\n",
            a.0, a.1, b.0, b.1
        )
    };
    let circle = |x: i32| {
        format!(
            "(gr_circle (center {x} 5) (end {} 5) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\"))\n",
            x + 1
        )
    };
    let square = |x: i32| {
        format!(
            "(gr_rect (start {x} 10) (end {} 12) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\"))\n",
            x + 2
        )
    };
    // A round cut-out, the outline, a square one, a triangle of lines, and two more.
    let items = [
        circle(4),
        line((0, 0), (40, 0)),
        square(4),
        line((40, 0), (40, 20)),
        line((10, 10), (12, 10)),
        line((40, 20), (0, 20)),
        line((12, 10), (10, 12)),
        circle(20),
        line((0, 20), (0, 0)),
        line((10, 12), (10, 10)),
        square(30),
    ]
    .concat();
    let once = converted(&format!(
        "(kicad_pcb (version 20260206) (generator \"pcbnew\")
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (25 \"Edge.Cuts\" user))
         {items})"
    ));
    let first = |x: f64, y: f64, kind: &str| (kind.to_string(), x, y);
    let found = edge(&once);
    // The outline comes first, and each cut-out follows at the place of its first drawing. A
    // round cut-out comes back as two half circles.
    assert_eq!(found[0], first(0.0, 0.0, "gr_line"));
    assert_eq!(found[4], first(5.0, 5.0, "gr_arc"));
    assert_eq!(found[5], first(3.0, 5.0, "gr_arc"));
    assert_eq!(found[6], first(4.0, 10.0, "gr_line"));
    assert_eq!(found[10], first(10.0, 10.0, "gr_line"));
    assert_eq!(found[13], first(21.0, 5.0, "gr_arc"));
    assert_eq!(found[14], first(19.0, 5.0, "gr_arc"));
    assert_eq!(found[15], first(30.0, 10.0, "gr_line"));
    assert_eq!(found.len(), 19);
    let twice = converted(&once);
    assert_eq!(edge(&twice), found);
    assert_eq!(twice, once);
}

#[test]
fn more_than_ten_objects_of_a_kind_keep_their_order() {
    let items: String = (0..25)
        .map(|i| {
            format!(
                "(segment (start {i} 1) (end {i} 4) (width 0.2) (layer \"F.Cu\") (net \"N{i}\"))
                 (gr_line (start {i} 6) (end {i} 9) (stroke (width 0.1) (type solid)) (layer \"F.SilkS\"))
                 (gr_text \"T{i}\" (at {i} 12 0) (layer \"F.SilkS\") (effects (font (size 1 1) (thickness 0.1))))\n"
            )
        })
        .collect();
    let once = converted(&format!(
        "(kicad_pcb (version 20260206) (generator \"pcbnew\")
         (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (25 \"Edge.Cuts\" user))
         (gr_rect (start -5 -5) (end 40 20) (stroke (width 0.1) (type solid)) (fill no) (layer \"Edge.Cuts\"))
         {items})"
    ));
    let root = parse(&once).unwrap();
    let texts: Vec<String> = (root.children("gr_text"))
        .map(|t| t.str_at(0).unwrap().to_string())
        .collect();
    let wanted: Vec<String> = (0..25).map(|i| format!("T{i}")).collect();
    assert_eq!(texts, wanted);
    let across: Vec<f64> = (root.children("segment"))
        .map(|s| s.child("start").and_then(Node::pair).unwrap().0)
        .collect();
    let wanted: Vec<f64> = (0..25).map(f64::from).collect();
    assert_eq!(across, wanted);
    assert_eq!(converted(&once), once);
}

#[test]
fn a_pad_keeps_the_name_of_the_outer_layers() {
    let board = include_str!("../../kicad-pcb/tests/boards/k10-pad-layers.kicad_pcb");
    let once = converted(board);
    let root = parse(&once).unwrap();
    let part = root.child("footprint").unwrap();
    let pads: Vec<(String, String, Vec<String>)> = (part.children("pad"))
        .map(|p| {
            let layers = p.child("layers").unwrap().args();
            let copper = layers.iter().filter_map(Node::text);
            (
                p.str_at(0).unwrap().to_string(),
                p.str_at(1).unwrap().to_string(),
                (copper.filter(|l| l.ends_with(".Cu")))
                    .map(str::to_string)
                    .collect(),
            )
        })
        .collect();
    let wanted = [
        ("1", "thru_hole", "F&B.Cu"),
        ("2", "thru_hole", "*.Cu"),
        ("3", "thru_hole", "*.Cu"),
        ("", "np_thru_hole", "F&B.Cu"),
        // A pad without a hole becomes one on each face, which a note says.
        ("5", "smd", "F.Cu"),
        ("5", "smd", "B.Cu"),
    ];
    let wanted: Vec<_> = (wanted.iter())
        .map(|(n, k, l)| (n.to_string(), k.to_string(), vec![l.to_string()]))
        .collect();
    assert_eq!(pads, wanted);
    assert_eq!(converted(&once), once);
    let read = kicad_pcb::read_for_design(board.as_bytes(), &Default::default()).unwrap();
    let document = board_neutral::convert_read(&read).unwrap();
    let said = "without a hole lie on both outer copper layers";
    assert!(document.notes.iter().any(|n| n.message.contains(said)));
    // Nothing is said about the pads that keep it.
    let out = dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
    assert!(
        out.notes.iter().all(|n| !n.message.contains("pad_layers")),
        "{:?}",
        out.notes
    );
}

/// Every KiCad 10 board of our own, by its file name.
fn boards() -> Vec<(String, String)> {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut found = Vec::new();
    for folder in [
        crates.join("kicad-pcb/tests/boards"),
        crates.join("../board-format/crates/dutchman-board-format-kicad/tests/data"),
    ] {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name.starts_with("k10-") && name.ends_with(".kicad_pcb") {
                found.push((name, std::fs::read_to_string(&path).unwrap()));
            }
        }
    }
    found.sort();
    assert!(found.len() > 50, "{}", found.len());
    found
}

/// The ends of each item of a kind on the front copper.
fn copper_ends(text: &str, kind: &str) -> Vec<[(f64, f64); 2]> {
    let root = parse(text).unwrap();
    let end = |n: &Node, name: &str| n.child(name).and_then(Node::pair).unwrap();
    (root.children(kind))
        .filter(|n| n.child("layer").and_then(|l| l.str_at(0)) == Some("F.Cu"))
        .map(|n| [end(n, "start"), end(n, "end")])
        .collect()
}

/// A second conversion changes nothing: all that a board can lose is lost, and noted, in the first.
#[test]
fn every_board_is_the_same_after_a_second_conversion() {
    let mut changed = Vec::new();
    for (name, text) in boards() {
        let mut once = converted(&text);
        // This board has more QR codes than we draw at once. The others stay barcodes, and the
        // next conversion draws them: a barcode that stays is worth more than the same bytes.
        if name == "k10-qr-encoder.kicad_pcb" {
            assert!(once.contains("(barcode"), "{name}");
            for _ in 0..8 {
                if once.contains("(barcode") {
                    once = converted(&once);
                }
            }
        }
        // A curve drawn on copper comes back as short lines, and the next conversion takes a line on
        // copper as a track, like any other. The copper is the same.
        let curves = match name.as_str() {
            "k10-feature-sweep.kicad_pcb" => Some(40),
            "k10-zero-strokes-everywhere.kicad_pcb"
            | "k10-zero-strokes-everywhere-written.kicad_pcb" => Some(20),
            _ => None,
        };
        if let Some(more_than) = curves {
            let drawn = copper_ends(&once, "gr_line");
            assert!(drawn.len() > more_than, "{}", drawn.len());
            once = converted(&once);
            let tracks = copper_ends(&once, "segment");
            assert!(drawn.iter().all(|ends| tracks.contains(ends)));
        }
        let twice = converted(&once);
        if once != twice {
            let mut lines = once.lines().zip(twice.lines());
            let first = lines.find(|(a, b)| a != b);
            changed.push(format!("{name}: {first:?}"));
        }
    }
    assert!(changed.is_empty(), "{changed:#?}");
}

/// The locks, line styles, and groups of every board come back, or a note says what is lost.
#[test]
fn every_board_keeps_its_marks_or_says_so() {
    let read = |text: &str| kicad_pcb::read_for_design(text.as_bytes(), &Default::default());
    let mut lost = Vec::new();
    for (name, text) in boards() {
        let source = read(&text).unwrap();
        let document = board_neutral::convert_read(&source).unwrap();
        let out =
            dutchman_board_format_kicad::encode(&document, &Budget::default(), false).unwrap();
        let back = read(std::str::from_utf8(&out.bytes).unwrap()).unwrap();
        let said = |word: &str| {
            (source.notes.iter().any(|n| n.message.contains(word)))
                || (document.notes.iter().chain(&out.notes)).any(|n| n.message.contains(word))
        };
        let (a, b) = (&source.board, &back.board);
        for (what, before, after, word) in [
            ("locks", a.marks.locked.len(), b.marks.locked.len(), "lock"),
            (
                "groups",
                a.marks.groups.len(),
                b.marks.groups.len(),
                "group",
            ),
            (
                "line styles",
                a.appearance.line_styles.len(),
                b.appearance.line_styles.len(),
                "style",
            ),
            (
                "pad joins",
                a.zone_settings.pads.len(),
                b.zone_settings.pads.len(),
                "zone",
            ),
        ] {
            if before != after && !said(word) {
                lost.push(format!("{name}: {before} {what}, then {after}"));
            }
        }
    }
    assert!(lost.is_empty(), "{lost:#?}");
}

#[test]
fn separate_boards_keep_their_cutouts_after_the_ordering_change() {
    // These are the same rectangles as the reader's separate-outline regression:
    // a 30 x 20 board, a 12 x 8 board, and a 2 x 2 board, with 2 x 2 cutouts.
    let text = r#"(kicad_pcb (version 20260206)
      (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
      (gr_rect (start 0 0) (end 30 20) (layer "Edge.Cuts"))
      (gr_rect (start 60 5) (end 62 7) (layer "Edge.Cuts"))
      (gr_rect (start 42 7) (end 44 9) (layer "Edge.Cuts"))
      (gr_rect (start 3 3) (end 5 5) (layer "Edge.Cuts"))
      (gr_rect (start 40 5) (end 52 13) (layer "Edge.Cuts")))"#;
    let read =
        |text: &str| kicad_pcb::read_for_design(text.as_bytes(), &Default::default()).unwrap();
    let source = read(text);
    let once = converted(text);
    let back = read(&once);
    for board in [&source.board, &back.board] {
        assert_eq!(
            board
                .outlines()
                .map(|o| o.cutouts.len())
                .collect::<Vec<_>>(),
            [1, 1, 0]
        );
        let document = board_neutral::convert(board, &[]).unwrap();
        assert_eq!(document.boards["board"].boundary.len(), 3);
    }
    assert_eq!(converted(&once), once);
}

#[test]
fn stable_ordering_keeps_the_gap_repair_beside_a_closed_hole() {
    let text = r#"(kicad_pcb (version 20260206)
      (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (25 "Edge.Cuts" user))
      (gr_circle (center 10 5) (end 11 5) (layer "Edge.Cuts"))
      (gr_line (start 0 0) (end 20 0) (layer "Edge.Cuts"))
      (gr_line (start 20 0.02) (end 20 10) (layer "Edge.Cuts"))
      (gr_line (start 20 10) (end 0 10) (layer "Edge.Cuts"))
      (gr_line (start 0 10) (end 0 0) (layer "Edge.Cuts")))"#;
    let source = kicad_pcb::read_for_design(text.as_bytes(), &Default::default()).unwrap();
    assert_eq!(source.board.outline.outer.segments.len(), 4);
    assert_eq!(source.board.outline.cutouts.len(), 1);
    assert!(source.notes.iter().any(|n| n.message.contains("gap")));
    let once = converted(text);
    assert_eq!(converted(&once), once);
}
