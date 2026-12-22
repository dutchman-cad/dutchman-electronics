//! The schematic reader against our own CC0 Fusion Electronics `.sch` files: every count in the
//! table of docs/neutral-format/schematic.md, and the symbol positions of the `.sch.scr` scripts
//! the files were made with. None of the files has a pin on a net, a junction, a label, or a
//! turned symbol, so those tests use small XML strings written by hand, marked as such.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use board_model::{Point, ReadError, Severity};
use eagle_brd::schematic::{is_schematic, read, PinRef, ReadSchematic, Schematic};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

const TOL: f64 = 0.001;

/// File, then sheets, parts, library pins, nets, and buses.
const TABLE: [(&str, [usize; 5]); 10] = [
    ("f03-smd", [1, 1, 2, 0, 0]),
    ("f04-tht", [1, 2, 4, 0, 0]),
    ("f05-bottom-rotated", [1, 6, 4, 0, 0]),
    ("f06-polygon", [1, 6, 4, 0, 0]),
    ("f08-4layer", [1, 6, 4, 0, 0]),
    ("f09-blind-buried", [1, 6, 4, 0, 0]),
    ("f10-custom-part", [1, 7, 7, 0, 0]),
    ("f11-schematic", [2, 7, 7, 2, 1]),
    ("f12-design-rules", [2, 7, 7, 2, 1]),
    ("f13-via-rings", [1, 0, 0, 0, 0]),
];

fn path(name: &str, extension: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/boards/fusion")
        .join(name)
        .join(format!("{name}.{extension}"))
}

fn fixture(name: &str) -> ReadSchematic {
    read(&std::fs::read(path(name, "sch")).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn near(a: Point, x: f64, y: f64) -> bool {
    (a.x - x).abs() <= TOL && (a.y - y).abs() <= TOL
}

fn note<'a>(read: &'a ReadSchematic, start: &str) -> Option<&'a str> {
    read.notes
        .iter()
        .find(|n| n.message.starts_with(start))
        .map(|n| {
            assert_eq!(n.severity, Severity::Dropped, "{}", n.message);
            n.message.as_str()
        })
}

#[test]
fn every_count_in_the_table() {
    for (name, [sheets, parts, pins, nets, buses]) in TABLE {
        let r = fixture(name);
        let s = &r.schematic;
        assert_eq!(s.version, "9.7.0", "{name}");
        assert_eq!(s.sheets.len(), sheets, "{name} sheets");
        assert_eq!(s.parts.len(), parts, "{name} parts");
        let placed: usize = s.sheets.iter().map(|sheet| sheet.instances.len()).sum();
        assert_eq!(placed, parts, "{name}: every part is placed once");
        let library: usize = s.symbols.iter().map(|symbol| symbol.pins.len()).sum();
        assert_eq!(library, pins, "{name} library pins");
        let drawn: usize = s.sheets.iter().map(|sheet| sheet.nets.len()).sum();
        assert_eq!(drawn, nets, "{name} nets");
        let said = note(&r, "1 buses omitted (D[0..1]), with 1 drawn pieces");
        assert_eq!(said.is_some(), buses == 1, "{name} buses");
        for segment in segments(s) {
            assert_eq!(segment.wires.len(), 1, "{name}");
            assert!(segment.junctions.is_empty() && segment.labels.is_empty());
            assert!(
                segment.pins.is_empty(),
                "{name}: no file has a pin on a net"
            );
        }
    }
}

fn segments(s: &Schematic) -> impl Iterator<Item = &eagle_brd::schematic::NetSegment> {
    s.sheets
        .iter()
        .flat_map(|sheet| &sheet.nets)
        .flat_map(|net| &net.segments)
}

/// What an `ADD` or `VALUE` line of a script says about a part.
#[derive(Default, Debug)]
struct Scripted {
    sheet: usize,
    x: f64,
    y: f64,
    value: String,
}

/// The parts of a `.sch.scr` script, which our own generator wrote:
/// `ADD R0603@fixtures 'R1' R0 (20 20);`, `VALUE R1 '10k';`, and `EDIT .s2;`.
fn script(name: &str) -> BTreeMap<String, Scripted> {
    let text = std::fs::read_to_string(path(name, "sch.scr")).unwrap();
    let mut parts: BTreeMap<String, Scripted> = BTreeMap::new();
    let mut sheet = 1;
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let bare = |w: &str| w.trim_matches(['\'', '(', ')', ';']).to_string();
        match words.first() {
            Some(&"EDIT") => sheet = bare(words[1]).trim_start_matches(".s").parse().unwrap(),
            Some(&"ADD") => {
                assert_eq!(words[3], "R0");
                let part = parts.entry(bare(words[2])).or_default();
                part.sheet = sheet;
                part.x = bare(words[4]).parse().unwrap();
                part.y = bare(words[5]).parse().unwrap();
            }
            Some(&"VALUE") => parts.entry(bare(words[1])).or_default().value = bare(words[2]),
            _ => {}
        }
    }
    parts
}

#[test]
fn symbols_sit_where_the_scripts_put_them() {
    for (name, [_, count, ..]) in TABLE {
        if count == 0 {
            continue;
        }
        let expected = script(name);
        assert_eq!(expected.len(), count, "{name}");
        let s = fixture(name).schematic;
        for (index, sheet) in s.sheets.iter().enumerate() {
            for i in &sheet.instances {
                let part = &s.parts[i.part];
                let want = &expected[&part.name];
                assert_eq!(index + 1, want.sheet, "{name} {}", part.name);
                assert!(near(i.at, want.x, want.y), "{name} {}: {i:?}", part.name);
                assert_eq!((i.angle_deg, i.mirrored), (0.0, false));
                assert_eq!(part.value.as_deref(), Some(want.value.as_str()));
            }
        }
    }
    // The script parser itself: f11's second sheet, by hand.
    let f11 = script("f11-schematic");
    let u1 = &f11["U1"];
    assert_eq!((u1.sheet, u1.x, u1.y), (2, 60.0, 20.0));
}

#[test]
fn nets_symbols_and_pads_of_the_two_sheet_files() {
    for name in ["f11-schematic", "f12-design-rules"] {
        let r = fixture(name);
        let s = &r.schematic;
        // NET 'D0' (20 60) (20 50); NET 'D1' (40 60) (40 50); both on sheet 1.
        let nets = &s.sheets[0].nets;
        assert!(s.sheets[1].nets.is_empty());
        for (net, (want, x)) in nets.iter().zip([("D0", 20.0), ("D1", 40.0)]) {
            assert_eq!(net.name, want);
            let wire = &net.segments[0].wires[0];
            assert!(
                near(wire.from, x, 60.0) && near(wire.to, x, 50.0),
                "{wire:?}"
            );
            assert_eq!(wire.curve_deg, 0.0);
        }
        // Pin positions as the file saves them.
        let fixt3 = s.symbols.iter().find(|x| x.name == "FIXT3").unwrap();
        for (pin, (want, y)) in fixt3
            .pins
            .iter()
            .zip([("1", 64.516), ("2", 0.0), ("3", -64.516)])
        {
            assert_eq!(pin.name, want);
            assert!(near(pin.at, -193.548, y), "{pin:?}");
        }
        // The library connects pin 1 to pad 1, and so on.
        let u1 = s.parts.iter().find(|p| p.name == "U1").unwrap();
        let device = &s.device_sets[u1.device_set].devices[u1.device];
        assert_eq!(device.package.as_deref(), Some("FIXT3"));
        let connects: Vec<_> = device
            .connects
            .iter()
            .map(|c| (c.gate, fixt3.pins[c.pin].name.as_str(), c.pad.as_str()))
            .collect();
        assert_eq!(connects, [(0, "1", "1"), (0, "2", "2"), (0, "3", "3")]);
        // Everything left out is named.
        assert!(
            note(&r, "27 attributes of parts").is_some(),
            "{:?}",
            r.notes
        );
        assert!(note(&r, "Text placement omitted: 14 saved positions").is_some());
        assert!(note(&r, "3 library packages omitted").is_some());
        assert!(note(&r, "Saved details not read")
            .is_some_and(|n| n.contains("7 direction of pin") && n.contains("7 length of pin")));
        assert!(note(&r, "Elements not read").is_some_and(|n| n.contains("1 class")));
    }
}

#[test]
fn a_schematic_is_told_from_a_board() {
    assert!(is_schematic(
        &std::fs::read(path("f03-smd", "sch")).unwrap()
    ));
    let board = std::fs::read(path("f03-smd", "brd")).unwrap();
    assert!(!is_schematic(&board));
    assert!(matches!(read(&board), Err(ReadError::Invalid(_))));
    assert!(!is_schematic(b"not XML"));
}

/// Hand-written, not saved by any program: a two-pin resistor R, and a device set DUAL of two
/// gates. `parts` and `sheets` go in as they are.
fn hand_written(parts: &str, sheets: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE eagle SYSTEM "eagle.dtd">
<eagle version="9.7.0"><drawing><schematic><libraries><library name="L">
<symbols><symbol name="R"><pin name="A" x="-5" y="0"/><pin name="B" x="5" y="0"/></symbol></symbols>
<devicesets>
<deviceset name="RES"><gates><gate name="G$1" symbol="R" x="0" y="0"/></gates>
<devices><device name="" package="P"><connects>
<connect gate="G$1" pin="A" pad="1"/><connect gate="G$1" pin="B" pad="2"/>
</connects></device></devices></deviceset>
<deviceset name="DUAL"><gates><gate name="A" symbol="R" x="0" y="0"/>
<gate name="B" symbol="R" x="0" y="-10"/></gates>
<devices><device name=""/></devices></deviceset>
</devicesets></library></libraries>
<parts>{parts}</parts><sheets>{sheets}</sheets></schematic></drawing></eagle>"#
    )
}
const R1: &str = r#"<part name="R1" library="L" deviceset="RES" device="" value="1k"/>"#;

fn sheet(instances: &str, nets: &str) -> String {
    format!("<sheet><instances>{instances}</instances><nets>{nets}</nets></sheet>")
}

/// Hand-written XML: no file of ours has these elements yet.
#[test]
fn hand_written_pins_junctions_labels_and_turned_symbols() {
    let xml = hand_written(
        &format!(r#"{R1}<part name="U1" library="L" deviceset="DUAL" device=""/>"#),
        &sheet(
            r#"<instance part="R1" gate="G$1" x="10" y="20" rot="R90"/>
               <instance part="U1" gate="B" x="30" y="20" rot="MR270"/>"#,
            r#"<net name="N"><segment>
               <wire x1="10" y1="25" x2="30" y2="25" width="0.15" layer="91"/>
               <pinref part="R1" gate="G$1" pin="B"/><pinref part="U1" gate="B" pin="A"/>
               <pinref part="U1" gate="A" pin="A"/><pinref part="R1"/>
               <junction x="20" y="25"/><junction x="20"/>
               <label x="21" y="26" size="1.778" layer="95" rot="R180"/>
               </segment></net>"#,
        ),
    );
    let r = read(xml.as_bytes()).unwrap();
    let sheet = &r.schematic.sheets[0];
    let turned: Vec<_> = sheet
        .instances
        .iter()
        .map(|i| (i.gate, i.angle_deg, i.mirrored))
        .collect();
    assert_eq!(turned, [(0, 90.0, false), (1, 270.0, true)]);
    let segment = &sheet.nets[0].segments[0];
    let pin = |instance, pin| PinRef {
        sheet: 0,
        instance,
        pin,
    };
    assert_eq!(segment.pins, [pin(0, 1), pin(1, 0)]);
    assert_eq!(segment.junctions.len(), 1);
    assert!(near(segment.junctions[0], 20.0, 25.0));
    assert!(near(segment.labels[0].at, 21.0, 26.0));
    assert_eq!(segment.labels[0].angle_deg, 180.0);
    // Gate A of U1 is on no sheet; one pin reference and one junction are incomplete.
    assert!(note(&r, "1 net pins name no placed symbol's pin").is_some());
    assert!(note(&r, "1 net pins with an unreadable shape").is_some());
    assert!(note(&r, "1 junctions with an unreadable shape").is_some());
    assert!(note(&r, "1 library gates have an offset").is_some());
}

/// Hand-written XML: malformed files are errors, never a panic or a partial schematic.
#[test]
fn hand_written_malformed_schematics_are_refused() {
    let at = r#"x="1" y="2""#;
    let one = format!(r#"<instance part="R1" gate="G$1" {at}/>"#);
    let cases = [
        (hand_written(&format!("{R1}{R1}"), ""), "duplicate part"),
        (
            hand_written(&R1.replace("RES", "NONE"), ""),
            "missing library or device set",
        ),
        (
            hand_written("", &sheet(&one, "")),
            "placed symbol of missing part",
        ),
        (
            hand_written(R1, &sheet(&format!("{one}{one}"), "")),
            "placed twice",
        ),
        (
            hand_written(R1, &sheet(&one.replace("G$1", "Z"), "")),
            "missing gate",
        ),
        (
            hand_written(R1, &sheet(&one.replace("\"1\"", "\"NaN\""), "")),
            "outside limits",
        ),
        (
            hand_written(R1, &sheet(&one.replace("\"1\"", "\"100001\""), "")),
            "outside limits",
        ),
        (
            hand_written(&R1.replace("R1", &"R".repeat(1025)), ""),
            "longer than",
        ),
        (
            hand_written(R1, "").replace("symbol=\"R\"", "symbol=\"Q\""),
            "missing symbol",
        ),
        (
            hand_written(R1, "").replace("\"eagle.dtd\"", "\"eagle.dtd\" [ ]"),
            "DTD subsets",
        ),
        (hand_written(R1, &"<sheet>".repeat(70)), "depth limit"),
    ];
    for (xml, want) in cases {
        let error = read(xml.as_bytes()).unwrap_err().to_string();
        assert!(error.contains(want), "{want}: {error}");
    }
    let whole = hand_written(R1, &sheet(&one, ""));
    read(whole.as_bytes()).unwrap();
    for cut in 0..whole.len() - 1 {
        assert!(read(&whole.as_bytes()[..cut]).is_err(), "cut at {cut}");
    }
    let crowded = sheet("", &"<net name=\"N\"/>".repeat(200_001));
    let error = read(hand_written("", &crowded).as_bytes()).unwrap_err();
    assert!(error.to_string().contains("object limit"), "{error}");
}

#[test]
fn the_board_reader_names_its_pads() {
    let bytes = std::fs::read(path("f11-schematic", "brd")).unwrap();
    let (outcome, names) = eagle_brd::read_with_pad_names(&bytes).unwrap();
    let mut by_part: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (index, name) in &names {
        let owner = match &outcome.board.copper[*index] {
            board_model::CopperItem::Pad { owner, .. }
            | board_model::CopperItem::PolygonPad { owner, .. } => owner,
            other => panic!("pad {name} is {other:?}"),
        };
        by_part
            .entry(owner.as_deref().unwrap())
            .or_default()
            .push(name);
    }
    // README.txt: five R0603, one TH2 with two pads, and one FIXT3 with three.
    assert_eq!(by_part.len(), 7);
    for (part, pads) in by_part {
        let want: &[&str] = if part == "U1" {
            &["1", "2", "3"]
        } else {
            &["1", "2"]
        };
        assert_eq!(pads, want, "{part}");
    }
}
