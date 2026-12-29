#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

//! A `.gko` file (the keep-out layer) as the outline of a set without attributes.
//! Original hand-written Gerber texts, released under CC0 1.0 (public domain).

use board_model::{DrawnAs, LayerKind, LayerMap, ReadOutcome};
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

/// Top copper with one pad, and the given files.
fn set(more: Vec<SetFile>) -> Vec<SetFile> {
    let copper = "%FSLAX46Y46*%\n%MOMM*%\n%ADD10C,1*%\nD10*\nX5000000Y5000000D03*\nM02*\n";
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
        let row = &set_layers(&files).unwrap()[1];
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
        file("edge.gbr", rectangle(30, 30)),
    ]);
    for (mapping, outline) in [
        ("edge.gbr=outline", Some("edge.gbr")),
        // The other drawing runs around the copper, so it is found by its shape.
        ("plain.GKO=none", Some("edge.gbr")),
    ] {
        let mapping = LayerMap::parse(mapping).unwrap();
        let out = read_set_mapped("plain.GTL", &files, &mapping).unwrap();
        assert_eq!(outlines(&out).first().copied(), outline);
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
    assert!(says(
        &out,
        "plain.GKO: 1 path(s) of the profile do not close"
    ));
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
