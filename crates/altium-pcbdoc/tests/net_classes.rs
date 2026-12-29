//! Net classes. None of our boards has one, so these tests add class records to `small-board`,
//! whose README.txt gives three nets: GND, SIG, and N2. The records have the form of the class that
//! `variants-board` has; `docs/altium-design-rules.md` lists the evidence for each field.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use altium_pcbdoc::Altium;
use board_model::{CopperItem, InputFormat, NetClass, PartClass, ReadOutcome, Severity};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards")
}

fn read(name: &str) -> ReadOutcome {
    Altium
        .read(&std::fs::read(root().join(name)).unwrap())
        .unwrap()
}

/// The text records of the class stream, without their closing 0.
fn records(data: &[u8]) -> Vec<String> {
    let mut records = Vec::new();
    let mut rest = data;
    while !rest.is_empty() {
        let (length, after) = rest.split_at(4);
        let length = u32::from_le_bytes(length.try_into().unwrap());
        let (text, after) = after.split_at(usize::try_from(length).unwrap());
        assert_eq!(text.last(), Some(&0));
        records.push(String::from_utf8(text[..text.len() - 1].to_vec()).unwrap());
        rest = after;
    }
    records
}

fn stream(bytes: &[u8], path: &str) -> Vec<u8> {
    let mut data = Vec::new();
    cfb::CompoundFile::open(Cursor::new(bytes))
        .unwrap()
        .open_stream(path)
        .unwrap()
        .read_to_end(&mut data)
        .unwrap();
    data
}

/// The board with these classes after its own, each in the form of the class `variants`.
fn with_classes(name: &str, classes: &[&str]) -> Vec<u8> {
    let source = std::fs::read(root().join("variants-project/variants-board.PcbDoc")).unwrap();
    let own = records(&stream(&source, "/Classes6/Data"));
    let model = own.iter().find(|r| r.contains("|NAME=variants|")).unwrap();
    let fields = "NAME=variants|KIND=1|SUPERCLASS=FALSE|M0=R1|M1=R2";
    assert!(model.contains(&format!("|{fields}|")), "{model}");

    let bytes = std::fs::read(root().join(name)).unwrap();
    let mut data = stream(&bytes, "/Classes6/Data");
    for class in classes {
        let text = format!("{}\0", model.replace(fields, class));
        data.extend(u32::try_from(text.len()).unwrap().to_le_bytes());
        data.extend(text.as_bytes());
    }
    let count = u32::try_from(records(&data).len()).unwrap();
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes)).unwrap();
    for (path, content) in [
        ("/Classes6/Header", count.to_le_bytes().to_vec()),
        ("/Classes6/Data", data),
    ] {
        let mut out = file.create_stream(path).unwrap();
        out.write_all(&content).unwrap();
    }
    file.flush().unwrap();
    file.into_inner().into_inner()
}

fn class(name: &str, nets: &[&str]) -> NetClass {
    NetClass {
        name: name.into(),
        nets: nets.iter().map(|n| n.to_string()).collect(),
    }
}

fn notes(out: &ReadOutcome) -> Vec<&str> {
    let about = out.notes.iter().filter(|n| n.message.contains("class"));
    about
        .inspect(|n| assert_eq!(n.severity, Severity::Dropped))
        .map(|n| n.message.as_str())
        .collect()
}

#[test]
fn net_classes_are_read_with_their_nets() {
    let bytes = with_classes(
        "small-board.PcbDoc",
        &[
            "NAME=POWER|KIND=0|SUPERCLASS=FALSE|M0=GND",
            "NAME=D[0..1]|KIND=0|SUPERCLASS=FALSE|M0=SIG|M1=N2",
            "NAME=EMPTY|KIND=0|SUPERCLASS=FALSE",
        ],
    );
    let out = Altium.read(&bytes).unwrap();
    assert_eq!(
        out.board.net_classes,
        [
            class("POWER", &["GND"]),
            class("D[0..1]", &["N2", "SIG"]),
            class("EMPTY", &[]),
        ]
    );
    // The package has no place for a class. A conversion keeps it, and takes the note out.
    let left = "3 net classes omitted (not supported yet)";
    assert_eq!(notes(&out), [left]);
    assert!(out.board.marks.read_notes.contains(left));
    // The classes change nothing else on the board. README.txt: GND has one track, 0.250 wide.
    let mut same = out.board.clone();
    same.net_classes.clear();
    same.marks.read_notes.clear();
    assert_eq!(same, read("small-board.PcbDoc").board);
    let widths: Vec<f64> = (out.board.copper.iter())
        .filter_map(|item| match item {
            CopperItem::Track { width, net, .. } if net.as_deref() == Some("GND") => Some(*width),
            _ => None,
        })
        .collect();
    assert_eq!(widths.len(), 1);
    assert!((widths[0] - 0.250).abs() <= 0.001);
}

#[test]
fn what_is_not_read_is_counted() {
    let bytes = with_classes(
        "small-board.PcbDoc",
        &[
            "NAME=A|KIND=0|SUPERCLASS=FALSE|M0=GND|M1=VCC",
            "NAME=B|KIND=0|M0=GND",
            "NAME=C|KIND=3|SUPERCLASS=FALSE|M0=R1-1",
        ],
    );
    let out = Altium.read(&bytes).unwrap();
    assert_eq!(out.board.net_classes, [class("A", &["GND"])]);
    assert_eq!(
        notes(&out),
        [
            "1 pad class omitted (not supported yet)",
            "1 net class omitted: the record has a form that is not supported yet",
            "1 member of a net class omitted: /Nets6/Data does not have the net: \"VCC\" in \"A\"",
            "1 net class omitted (not supported yet)",
        ]
    );
}

/// The part class with these designators, as the board holds it.
fn part_class(out: &ReadOutcome, name: &str, designators: &[&str]) -> PartClass {
    let parts = (out.board.components.iter().enumerate())
        .filter(|(_, part)| designators.contains(&part.designator.as_str()))
        .map(|(i, _)| i)
        .collect();
    PartClass {
        name: name.into(),
        parts,
    }
}

/// README.txt of `variants-project`, step 5: the component class "variants" with R1 and R2. Every
/// other class on our boards is one that Altium makes itself, and those are left out.
#[test]
fn only_the_designers_classes_are_read() {
    let out = read("variants-project/variants-board.PcbDoc");
    assert!(out.board.net_classes.is_empty());
    let variants = part_class(&out, "variants", &["R1", "R2"]);
    assert_eq!(variants.parts.len(), 2);
    assert_eq!(out.board.part_classes, [variants]);
    let left = "1 component class omitted (not supported yet)";
    assert_eq!(notes(&out), [left]);
    assert!(out.board.marks.read_notes.contains(left));
    let mut boards = 0;
    for entry in std::fs::read_dir(root()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "PcbDoc") {
            let out = Altium.read(&std::fs::read(&path).unwrap()).unwrap();
            // README.txt, pour-clearances-a, -b, and -c: the net class POWER.
            let name = path.file_stem().unwrap().to_str().unwrap();
            let expected: Vec<NetClass> = (name.starts_with("pour-clearances-"))
                .then(|| NetClass {
                    name: "POWER".into(),
                    nets: ["HV", "PWR"].map(String::from).into(),
                })
                .into_iter()
                .collect();
            assert_eq!(out.board.net_classes, expected, "{path:?}");
            assert!(out.board.part_classes.is_empty(), "{path:?}");
            let left = expected
                .iter()
                .map(|_| "1 net class omitted (not supported yet)");
            assert_eq!(notes(&out), left.collect::<Vec<_>>(), "{path:?}");
            boards += 1;
        }
    }
    assert!(boards > 0);
}

#[test]
fn a_broken_class_stream_leaves_the_board_as_it_is() {
    let bytes = std::fs::read(root().join("small-board.PcbDoc")).unwrap();
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes)).unwrap();
    let mut data = file.create_stream("/Classes6/Data").unwrap();
    data.write_all(&[255; 9]).unwrap();
    drop(data);
    file.flush().unwrap();
    let out = Altium.read(&file.into_inner().into_inner()).unwrap();
    assert_eq!(out.board, read("small-board.PcbDoc").board);
    let notes = notes(&out);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(notes[0].starts_with("the classes of the board are omitted"));
}
