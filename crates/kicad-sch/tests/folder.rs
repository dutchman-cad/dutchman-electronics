//! Reading from a folder: the project file beside the schematic, and files that are not there.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::path::PathBuf;

use kicad_sch::read_path;

const TITLE: &str = "(kicad_sch (version 20260306) (uuid \"root\") (lib_symbols \
    (symbol \"t:P\" (symbol \"P_1_1\" (pin passive line (at 0 0 0) (length 1) (name \"\") \
    (number \"1\"))))) (label \"${PV}\" (at 0 0 0)) \
    (symbol (lib_id \"t:P\") (at 0 0 0) (unit 1) (uuid \"a\") \
    (property \"Reference\" \"J1\") (property \"Value\" \"x\")))";

/// A new folder of the system's place for temporary files.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("kicad-sch-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn the_project_beside_the_schematic_gives_its_variables() {
    let folder = folder("project");
    let schematic = folder.join("a.kicad_sch");
    std::fs::write(&schematic, TITLE).unwrap();
    std::fs::write(
        folder.join("a.kicad_pro"),
        "{\"text_variables\":{\"PV\":\"VOLTS\"}}",
    )
    .unwrap();
    let good = read_path(&schematic).unwrap();
    std::fs::write(folder.join("a.kicad_pro"), "not a project").unwrap();
    let broken = read_path(&schematic).unwrap();
    std::fs::remove_dir_all(&folder).unwrap();

    assert_eq!(good.nets[0].name, "/VOLTS");
    assert_eq!(broken.nets[0].name, "/${PV}");
    let noted = |words: &str| broken.notes.iter().any(|n| n.message.contains(words));
    assert!(noted(
        "text variables of the project file beside the schematic are omitted"
    ));
    assert!(noted("text variables are not known"));
}

#[test]
fn a_file_that_is_not_there_is_an_error() {
    let folder = folder("missing");
    let missing = read_path(&folder.join("none.kicad_sch"));
    let not_a_file = read_path(&folder);
    std::fs::remove_dir_all(&folder).unwrap();
    assert!(missing.unwrap_err().to_string().contains("cannot be read"));
    assert!(not_a_file.unwrap_err().to_string().contains("not a file"));
}
