#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

//! A `.gko` file (the keep-out layer) as the outline of a set without attributes, and gaps of an
//! outline that the width of the pen covers.
//! Original hand-written Gerber texts, released under CC0 1.0 (public domain).

use board_model::{DrawnAs, LayerKind, LayerMap, ReadOutcome, Segment};
use gerber::{
    read_set, read_set_for_design, read_set_mapped, set_layers, set_layers_mapped, SetFile,
};

/// A closed rectangle from the origin, its sides in whole millimeters.
fn rectangle(x: u32, y: u32) -> String {
    let (x, y) = (x * 1_000_000, y * 1_000_000);
    format!(
        "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\nX0Y0D02*\nG01*\nX{x}Y0D01*\n\
         X{x}Y{y}D01*\nX0Y{y}D01*\nX0Y0D01*\nM02*\n"
    )
}

fn file(name: &str, text: impl Into<String>) -> SetFile {
    SetFile {
        name: name.into(),
        bytes: text.into().into_bytes(),
    }
}

/// Top copper with two pads, and the given files.
fn set(more: Vec<SetFile>) -> Vec<SetFile> {
    let copper = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\nD10*\nX1000000Y1000000D03*\nX19000000Y9000000D03*\nM02*\n";
    let mut files = vec![file("plain.GTL", copper)];
    files.extend(more);
    files
}

fn outlines(out: &ReadOutcome) -> Vec<&str> {
    let layers = out.board.layers.iter();
    layers
        .filter(|l| l.kind == LayerKind::Outline)
        .map(|l| l.name.as_str())
        .collect()
}

fn says(out: &ReadOutcome, words: &str) -> bool {
    out.notes.iter().any(|n| n.message.contains(words))
}

const TAKEN: &str = "as the board outline: no file says that it is the outline";

#[test]
fn a_keep_out_file_is_the_outline_when_nothing_else_is() {
    for name in ["plain.GKO", "plain.gko", "plain.Gko"] {
        let files = set(vec![file(name, rectangle(20, 10))]);
        for read in [read_set, read_set_for_design] {
            let out = read("plain.GTL", &files).unwrap();
            assert_eq!(outlines(&out), [name]);
            assert_eq!(out.board.outline.outer.segments.len(), 4);
            assert!(says(&out, TAKEN), "{:?}", out.notes);
            assert!(says(&out, &format!("--layer {name}=none")));
            assert!(!says(&out, "say what they are for"));
        }
        let rows = set_layers(&files).unwrap();
        let row = rows.iter().find(|l| l.name == name).unwrap();
        assert_eq!(row.drawn_as, DrawnAs::Outline);
        assert_eq!(row.role_source.as_deref(), Some("file name"));
    }
    // A bare file.
    let alone = [file("plain.GKO", rectangle(20, 10))];
    let out = read_set("plain.GKO", &alone).unwrap();
    assert_eq!(outlines(&out), ["plain.GKO"]);
}

#[test]
fn another_outline_leaves_the_keep_out_file_out() {
    let stated = format!("%TF.FileFunction,Profile,NP*%\n{}", rectangle(30, 30));
    let job = r#"{"Header": {}, "FilesAttributes": [{"Path": "edge.gbr", "FileFunction": "Profile,NP"}]}"#;
    for more in [
        vec![file("plain.GM1", rectangle(30, 30))],
        vec![file("edge.gbr", stated)],
        vec![
            file("edge.gbr", rectangle(30, 30)),
            file("plain.gbrjob", job),
        ],
    ] {
        let outline = more[0].name.clone();
        let mut files = set(more);
        files.push(file("plain.GKO", rectangle(20, 10)));
        let out = read_set("plain.GTL", &files).unwrap();
        assert_eq!(outlines(&out), [outline.as_str()]);
        assert!(!says(&out, TAKEN), "{:?}", out.notes);
        assert!(says(&out, "say what they are for: plain.GKO"));
        let listed = set_layers(&files).unwrap();
        let row = listed.iter().find(|l| l.name == "plain.GKO").unwrap();
        assert_eq!(row.drawn_as, DrawnAs::LeftOut);
    }
}

#[test]
fn a_mapping_wins_over_the_name() {
    let files = set(vec![
        file("plain.GKO", rectangle(20, 10)),
        file("edge.gbr", rectangle(22, 12)),
    ]);
    // The other drawing runs around the copper, so it is found by its shape.
    for mapping in ["plain.GKO=mechanical", "plain.GKO=none"] {
        let mapping = LayerMap::parse(mapping).unwrap();
        let out = read_set_mapped("plain.GTL", &files, &mapping).unwrap();
        assert_eq!(outlines(&out), ["edge.gbr"]);
        assert!(!says(&out, "for its name alone"), "{:?}", out.notes);
        let listed = set_layers_mapped(&files, &mapping).unwrap();
        let row = listed.iter().find(|l| l.name == "plain.GKO").unwrap();
        assert_eq!(row.drawn_as, DrawnAs::LeftOut);
    }
}

#[test]
fn an_open_keep_out_file_gives_no_outline() {
    let open = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\nX0Y0D02*\nG01*\nX20000000Y0D01*\n\
                X20000000Y10000000D01*\nM02*\n";
    let out = read_set("plain.GTL", &set(vec![file("plain.GKO", open)])).unwrap();
    assert!(out.board.outline.outer.segments.is_empty());
    assert!(says(&out, "plain.GKO: "), "{:?}", out.notes);
    assert!(says(&out, "path(s) of the profile do not close"));
    assert!(says(&out, "plain.GKO was not taken for the board outline"));
    let rows = set_layers(&set(vec![file("plain.GKO", open)])).unwrap();
    let row = rows.iter().find(|l| l.name == "plain.GKO").unwrap();
    assert_eq!(row.drawn_as, DrawnAs::LeftOut);
}

#[test]
fn an_open_path_counts_once_wherever_its_draws_start() {
    // One path of three lines, from (0, 0) to (0, 10), with its draws in several orders, and
    // then with another line far from it.
    let draws = [
        "X0Y0D02*\nX20000000Y0D01*\n",
        "X20000000Y0D02*\nX20000000Y10000000D01*\n",
        "X20000000Y10000000D02*\nX0Y10000000D01*\n",
    ];
    let far = "X0Y50000000D02*\nX9000000Y50000000D01*\n";
    for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2], [0, 2, 1], [2, 0, 1]] {
        for (more, count) in [("", 1), (far, 2)] {
            let lines: String = order.iter().map(|i| draws[*i]).collect();
            let text =
                format!("%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\nG01*\n{lines}{more}M02*\n");
            let out = read_set("plain.GTL", &set(vec![file("plain.GKO", &text)])).unwrap();
            assert!(out.board.outline.outer.segments.is_empty());
            let note = format!("plain.GKO: {count} path(s) of the profile do not close");
            assert!(says(&out, &note), "{order:?}: {:?}", out.notes);
        }
    }
}

#[test]
fn an_open_keep_out_file_leaves_the_outline_to_a_drawing_around_the_copper() {
    let open = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\nX0Y0D02*\nG01*\nX20000000Y0D01*\n\
                X20000000Y10000000D01*\nM02*\n";
    let files = set(vec![
        file("plain.GKO", open),
        file("edge.gbr", rectangle(22, 12)),
    ]);
    let out = read_set("plain.GTL", &files).unwrap();
    assert_eq!(outlines(&out), ["edge.gbr"]);
    assert!(says(&out, "lines of this one alone run around"));
    assert!(says(&out, "path(s) of the profile do not close"));
}

/// A 20 by 10 mm rectangle whose last line stops `gap` millionths of a mm short of the start,
/// drawn with a round pen `pen` mm wide, and then more draws.
fn gapped(pen: &str, gap: u32, more: &str) -> String {
    format!(
        "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,{pen}*%\nD10*\nX0Y0D02*\nG01*\nX20000000Y0D01*\n\
         X20000000Y10000000D01*\nX0Y10000000D01*\nX0Y{gap}D01*\n{more}M02*\n"
    )
}

fn read_gapped(name: &str, text: String) -> ReadOutcome {
    read_set("plain.GTL", &set(vec![file(name, text)])).unwrap()
}

#[test]
fn a_gap_under_the_pen_width_is_closed() {
    for name in ["plain.GKO", "plain.GM1"] {
        let out = read_gapped(name, gapped("0.1", 50_000, ""));
        assert_eq!(outlines(&out), [name]);
        let segments = &out.board.outline.outer.segments;
        assert_eq!(segments.len(), 5);
        // No drawn point has moved.
        for (x, y) in [
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 10.0),
            (0.0, 10.0),
            (0.0, 0.05),
        ] {
            assert!(
                segments
                    .iter()
                    .any(|s| matches!(s, Segment::Line { from, .. }
                    if (from.x - x).abs() < 1e-9 && (from.y - y).abs() < 1e-9)),
                "({x}, {y}) in {segments:?}"
            );
        }
        let note = format!("{name}: closed 1 gap(s) of the profile");
        assert!(says(&out, &note), "{:?}", out.notes);
        assert!(says(&out, "largest 0.050 mm"));
        assert!(!says(&out, "do not close"));
    }
}

#[test]
fn a_gap_is_closed_in_a_path_with_lines_shorter_than_the_pen() {
    // The first side ends in two draws of 0.05 mm, and its draws are not in the order of the path.
    let text = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\nG01*\nX19900000Y0D02*\n\
                X19950000Y0D01*\nX20000000Y0D01*\nX20000000Y10000000D01*\nX0Y10000000D01*\n\
                X0Y50000D01*\nX0Y0D02*\nX19900000Y0D01*\nM02*\n";
    let out = read_gapped("plain.GM1", text.into());
    assert_eq!(out.board.outline.outer.segments.len(), 7, "{:?}", out.notes);
    assert!(says(&out, "closed 1 gap(s)"));
    assert!(!says(&out, "do not close"));
}

#[test]
fn a_line_past_the_corner_is_cut_back() {
    // The points of an outline of 20 by 10 mm whose last corner is drawn too far: the last line
    // runs past the first point, both lines run past the corner, and the first line starts early.
    for (start, end) in [
        ("X0Y0", "X0Y-50000"),
        ("X-50000Y0", "X0Y-50000"),
        ("X-50000Y0", "X0Y0"),
    ] {
        let text = format!(
            "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\n{start}D02*\nG01*\nX20000000Y0D01*\n\
             X20000000Y10000000D01*\nX0Y10000000D01*\n{end}D01*\nM02*\n"
        );
        let out = read_gapped("plain.GKO", text);
        let segments = &out.board.outline.outer.segments;
        assert_eq!(segments.len(), 4, "{start} {end}: {segments:?}");
        for s in segments {
            let Segment::Line { from, .. } = s else {
                panic!("{s:?}");
            };
            assert!(
                [0.0, 20.0].iter().any(|x| (from.x - x).abs() < 1e-9)
                    && [0.0, 10.0].iter().any(|y| (from.y - y).abs() < 1e-9),
                "{start} {end}: {segments:?}"
            );
        }
        assert!(says(&out, "closed 1 gap(s)"), "{:?}", out.notes);
    }
}

#[test]
fn a_line_past_the_end_of_an_arc_is_cut_back() {
    // The left side runs 0.02 mm past the end of the corner arc.
    let text = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,0.1*%\nD10*\nG75*\nX1000000Y10000000D02*\nG03*\n\
                X0Y9000000I0J-1000000D01*\nG01*\nX0Y0D02*\nX0Y9020000D01*\nX0Y0D02*\n\
                X20000000Y0D01*\nX20000000Y10000000D01*\nX1000000Y10000000D01*\nM02*\n";
    let out = read_gapped("plain.GKO", text.into());
    let segments = &out.board.outline.outer.segments;
    assert_eq!(segments.len(), 5, "{segments:?} {:?}", out.notes);
    assert!(segments.iter().all(|s| match s {
        Segment::Line { from, to } =>
            from.y.max(to.y) <= 10.0 + 1e-9
                && !((from.y - 9.02).abs() < 1e-6 || (to.y - 9.02).abs() < 1e-6),
        _ => true,
    }));
}

#[test]
fn a_gap_over_the_pen_width_or_the_cap_stays_open() {
    for (pen, gap) in [("0.1", 150_000), ("1.0", 250_000)] {
        let out = read_gapped("plain.GM1", gapped(pen, gap, ""));
        assert!(out.board.outline.outer.segments.is_empty());
        assert!(says(&out, "path(s) of the profile do not close"));
        assert!(!says(&out, "gap(s)"), "{:?}", out.notes);
    }
}

#[test]
fn a_gap_with_two_ends_to_choose_from_stays_open() {
    // Another line starts in the gap.
    let out = read_gapped(
        "plain.GM1",
        gapped("0.1", 50_000, "X0Y30000D02*\nX-5000000Y30000D01*\n"),
    );
    assert!(out.board.outline.outer.segments.is_empty());
    assert!(says(&out, "path(s) of the profile do not close"));
    assert!(!says(&out, "gap(s)"), "{:?}", out.notes);
}

#[test]
fn a_closed_outline_has_no_note_about_gaps() {
    let out = read_gapped("plain.GM1", rectangle(20, 10));
    assert_eq!(out.board.outline.outer.segments.len(), 4);
    assert!(!says(&out, "gap(s)"), "{:?}", out.notes);
}

#[test]
fn two_keep_out_files_are_not_chosen_between() {
    let files = set(vec![
        file("a.GKO", rectangle(3, 3)),
        file("b.GKO", rectangle(2, 2)),
    ]);
    let out = read_set("plain.GTL", &files).unwrap();
    assert!(outlines(&out).is_empty());
    assert!(says(&out, "say what they are for: a.GKO"));
}
