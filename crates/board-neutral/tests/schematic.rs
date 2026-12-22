//! Fusion Electronics schematics in the neutral model, linked to their boards: our own CC0 files
//! for sheets, symbols, wires, and links, and small XML strings written by hand, marked as such,
//! for pins on nets, junctions, labels, and turned symbols, which no file of ours has.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_neutral::schematic::{add_eagle_schematic, MatchingBoard};
use dutchman_board_core::{Budget, Registry, Severity};
use dutchman_board_model as n;
use std::path::Path;

const TOL: f64 = 0.001;

/// A board and its schematic as one document.
fn linked(brd: &[u8], sch: &[u8]) -> n::Document {
    let (board, pad_names) = eagle_brd::read_with_pad_names(brd).unwrap();
    let mut doc = board_neutral::convert(&board.board, &board.notes).unwrap();
    let source = eagle_brd::schematic::read(sch).unwrap();
    let side = MatchingBoard {
        id: "board",
        pad_names: &pad_names,
    };
    add_eagle_schematic(&mut doc, "schematic", &source, Some(side)).unwrap();
    checked(doc)
}

fn alone(sch: &[u8]) -> n::Document {
    let mut doc = n::Document::new("project");
    let source = eagle_brd::schematic::read(sch).unwrap();
    add_eagle_schematic(&mut doc, "schematic", &source, None).unwrap();
    checked(doc)
}

fn checked(doc: n::Document) -> n::Document {
    let findings = n::validate(&doc, &Budget::default()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    for note in &doc.notes {
        Registry::core().check_note(note).unwrap();
    }
    doc
}

fn fixture(name: &str, extension: &str) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../eagle-brd/tests/boards/fusion");
    std::fs::read(root.join(name).join(format!("{name}.{extension}"))).unwrap()
}

fn occurrences(
    s: &n::Schematic,
) -> impl Iterator<Item = (&n::Sheet, &String, &n::SymbolOccurrence)> {
    s.sheets
        .iter()
        .flat_map(|sheet| sheet.occurrences.iter().map(move |(id, o)| (sheet, id, o)))
}

fn part<'a>(s: &'a n::Schematic, reference: &str) -> &'a n::SymbolOccurrence {
    occurrences(s)
        .find(|(_, _, o)| o.reference == reference)
        .unwrap()
        .2
}

/// The objects and count of the one note whose message starts with `start`.
fn note<'a>(doc: &'a n::Document, code: &str, start: &str) -> Option<(&'a [String], u64)> {
    let found: Vec<_> = doc
        .notes
        .iter()
        .filter(|n| n.code == code && n.message.starts_with(start))
        .collect();
    assert!(found.len() < 2, "{found:?}");
    found.first().map(|n| (n.objects.as_slice(), n.count))
}
const UNLINKED: &str = "schematic.link_unresolved";

#[test]
fn every_file_converts_and_links_every_part() {
    // Sheets, parts, library pins, and nets, as in docs/neutral-format/schematic.md.
    for (name, counts) in [
        ("f03-smd", [1, 1, 2, 0]),
        ("f04-tht", [1, 2, 4, 0]),
        ("f05-bottom-rotated", [1, 6, 4, 0]),
        ("f06-polygon", [1, 6, 4, 0]),
        ("f08-4layer", [1, 6, 4, 0]),
        ("f09-blind-buried", [1, 6, 4, 0]),
        ("f10-custom-part", [1, 7, 7, 0]),
        ("f11-schematic", [2, 7, 7, 2]),
        ("f12-design-rules", [2, 7, 7, 2]),
        ("f13-via-rings", [1, 0, 0, 0]),
    ] {
        let doc = linked(&fixture(name, "brd"), &fixture(name, "sch"));
        let s = &doc.schematics["schematic"];
        let pins = s.symbols.values().map(|x| x.pins.len()).sum::<usize>();
        let got = [s.sheets.len(), occurrences(s).count(), pins, s.nets.len()];
        assert_eq!(got, counts, "{name}");
        assert_eq!(s.board.as_deref(), Some("board"));
        let board = &doc.boards["board"];
        for (sheet, id, o) in occurrences(s) {
            let c = &board.components[o.component.as_ref().unwrap()];
            assert_eq!(c.designator, o.reference, "{name}");
            assert_eq!(c.value, o.value, "{name}");
            let back = c.schematic.as_ref().unwrap();
            assert_eq!((&back.id, back.sheet.as_ref()), (id, Some(&sheet.id)));
            // Every pin has its one pad, and every pad its pin.
            assert_eq!(o.pads.len(), s.symbols[&o.symbol].pins.len(), "{name}");
            let pads: usize = o.pads.values().map(|p| p.len()).sum();
            assert_eq!(pads, board.footprints[&c.footprint].pads.len(), "{name}");
        }
    }
}

#[test]
fn exact_numbers_of_the_two_sheet_files() {
    for name in ["f11-schematic", "f12-design-rules"] {
        let doc = linked(&fixture(name, "brd"), &fixture(name, "sch"));
        let s = &doc.schematics["schematic"];
        // The ADD and VALUE lines of <name>.sch.scr.
        for (reference, sheet, x, value) in [
            ("R1", "sheet-1", 20.0, "10k"),
            ("R2", "sheet-1", 40.0, "1k"),
            ("R3", "sheet-1", 60.0, "2k2"),
            ("J1", "sheet-1", 80.0, "HDR2"),
            ("R4", "sheet-2", 20.0, "4k7"),
            ("R5", "sheet-2", 40.0, "100k"),
            ("U1", "sheet-2", 60.0, "FIXT3"),
        ] {
            let (on, _, o) = occurrences(s)
                .find(|(_, _, o)| o.reference == reference)
                .unwrap();
            assert_eq!(on.id, sheet, "{reference}");
            assert_eq!(o.value.as_deref(), Some(value));
            let place = &o.placement;
            assert!((place.position.x - x).abs() <= TOL, "{reference}");
            assert!((place.position.y - 20.0).abs() <= TOL, "{reference}");
            assert_eq!((place.rotation, place.mirror), (0.0, Some(false)));
        }
        // The NET lines.
        let wires: Vec<_> = s.sheets[0].wires.values().collect();
        assert_eq!(wires.len(), 2);
        for (wire, x) in wires.iter().zip([20.0, 40.0]) {
            let ends = [n::Point::new(x, 60.0), n::Point::new(x, 50.0)];
            for (got, want) in wire.points.iter().zip(ends) {
                assert!((got.x - want.x).abs() <= TOL && (got.y - want.y).abs() <= TOL);
            }
            let net = &s.nets[wire.net.as_ref().unwrap()];
            assert_eq!(net.net_name, if x == 20.0 { "D0" } else { "D1" });
            assert!(net.pins.is_empty());
            assert_eq!(net.board_net, None);
        }
        // The board's nets are B1, GND, and SIG.
        let (names, count) =
            note(&doc, UNLINKED, "The board does not have exactly one net").unwrap();
        assert_eq!((names, count), (&["D0".to_string(), "D1".into()][..], 2));
        assert!(note(
            &doc,
            "source.unsupported_dropped",
            "1 buses omitted (D[0..1])"
        )
        .is_some());
        let losses = doc.notes.iter().filter(|n| n.severity == Severity::Dropped);
        assert!(losses.count() >= 5);
    }
}

/// Hand-written, not saved by any program: parts of a two-pin resistor RES, a two-gate DUAL, and
/// a SUPPLY without a package. The pins are at (-5, 0) and (5, 0) in the symbol.
fn hand_written(parts: &[(&str, &str)], sheets: &[(&str, &str)]) -> String {
    let parts: String = parts
        .iter()
        .map(|(name, set)| {
            format!(r#"<part name="{name}" library="L" deviceset="{set}" device=""/>"#)
        })
        .collect();
    let sheets: String = sheets
        .iter()
        .map(|(instances, nets)| {
            format!("<sheet><instances>{instances}</instances><nets>{nets}</nets></sheet>")
        })
        .collect();
    format!(
        r#"<eagle version="9.7.0"><drawing><schematic><libraries><library name="L">
<symbols><symbol name="R"><pin name="A" x="-5" y="0"/><pin name="B" x="5" y="0"/></symbol></symbols>
<devicesets>
<deviceset name="RES"><gates><gate name="G" symbol="R" x="0" y="0"/></gates>
<devices><device name="" package="P"><connects>
<connect gate="G" pin="A" pad="1"/><connect gate="G" pin="B" pad="2"/>
</connects></device></devices></deviceset>
<deviceset name="DUAL"><gates><gate name="X" symbol="R" x="0" y="0"/>
<gate name="Y" symbol="R" x="0" y="0"/></gates>
<devices><device name="" package="P"/></devices></deviceset>
<deviceset name="SUPPLY"><gates><gate name="G" symbol="R" x="0" y="0"/></gates>
<devices><device name=""/></devices></deviceset>
</devicesets></library></libraries>
<parts>{parts}</parts><sheets>{sheets}</sheets></schematic></drawing></eagle>"#
    )
}

/// Hand-written: a 40 by 20 mm board of two-pad parts, with each net's part and pad names.
fn hand_written_board(parts: &[&str], nets: &[(&str, &[(&str, &str)])]) -> String {
    let elements: String = parts
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let x = 5 + 5 * i;
            format!(r#"<element name="{name}" library="L" package="P" value="" x="{x}" y="10"/>"#)
        })
        .collect();
    let signals: String = nets
        .iter()
        .map(|(name, pads)| {
            let pads: String = pads
                .iter()
                .map(|(part, pad)| format!(r#"<contactref element="{part}" pad="{pad}"/>"#))
                .collect();
            format!(r#"<signal name="{name}">{pads}</signal>"#)
        })
        .collect();
    format!(
        r#"<eagle version="9.7.0"><drawing><layers><layer number="1" name="Top" active="yes"/>
<layer number="16" name="Bottom" active="yes"/></layers><board><plain>
<wire x1="0" y1="0" x2="40" y2="0" width="0" layer="20"/>
<wire x1="40" y1="0" x2="40" y2="20" width="0" layer="20"/>
<wire x1="40" y1="20" x2="0" y2="20" width="0" layer="20"/>
<wire x1="0" y1="20" x2="0" y2="0" width="0" layer="20"/></plain>
<libraries><library name="L"><packages><package name="P">
<smd name="1" x="-1" y="0" dx="1" dy="1" layer="1"/><smd name="2" x="1" y="0" dx="1" dy="1" layer="1"/>
</package></packages></library></libraries>
<elements>{elements}</elements><signals>{signals}</signals></board></drawing></eagle>"#
    )
}

fn at(part: &str, gate: &str, x: u32, rot: &str) -> String {
    format!(r#"<instance part="{part}" gate="{gate}" x="{x}" y="20" rot="{rot}"/>"#)
}
fn net(name: &str, pins: &[(&str, &str, &str)], drawing: &str) -> String {
    let pins: String = pins
        .iter()
        .map(|(part, gate, pin)| format!(r#"<pinref part="{part}" gate="{gate}" pin="{pin}"/>"#))
        .collect();
    format!(r#"<net name="{name}"><segment>{pins}{drawing}</segment></net>"#)
}

/// Hand-written XML: IN - R1 - MID - R2 - OUT, on a schematic and a board.
#[test]
fn hand_written_pins_link_nets_that_agree() {
    let instances = at("R1", "G", 10, "R0") + &at("R2", "G", 30, "R0");
    let nets = net("IN", &[("R1", "G", "A")], "")
        + &net(
            "MID",
            &[("R1", "G", "B"), ("R2", "G", "A")],
            r#"<wire x1="15" y1="20" x2="25" y2="20"/><junction x="20" y="20"/>
               <label x="21" y="22" rot="R90"/>"#,
        )
        + &net("OUT", &[("R2", "G", "B")], "");
    let sch = hand_written(&[("R1", "RES"), ("R2", "RES")], &[(&instances, &nets)]);
    let brd = hand_written_board(
        &["R1", "R2"],
        &[
            ("IN", &[("R1", "1")]),
            ("MID", &[("R1", "2"), ("R2", "1")]),
            ("OUT", &[("R2", "2")]),
        ],
    );
    let doc = linked(brd.as_bytes(), sch.as_bytes());
    let s = &doc.schematics["schematic"];
    for net in s.nets.values() {
        let board_net = &doc.boards["board"].nets[net.board_net.as_ref().unwrap()];
        assert_eq!(board_net.net_name, net.net_name);
        assert_eq!(net.pins.len(), if net.net_name == "MID" { 2 } else { 1 });
    }
    let junction = s.sheets[0].junctions.values().next().unwrap();
    assert_eq!(junction.position, n::Point::new(20.0, 20.0));
    let label = s.sheets[0].labels.values().next().unwrap();
    assert_eq!((label.text.as_str(), label.rotation), ("MID", 90.0));
    assert_eq!(label.net, junction.net);
    assert_eq!(
        note(&doc, "source.recovery_applied", "Labels save no text")
            .unwrap()
            .1,
        1
    );
    assert!(
        doc.notes.iter().all(|n| n.code != UNLINKED),
        "{:?}",
        doc.notes
    );

    // The board swaps R2's pads: MID and OUT no longer agree, and IN still does.
    let swapped = hand_written_board(
        &["R1", "R2"],
        &[
            ("IN", &[("R1", "1")]),
            ("MID", &[("R1", "2"), ("R2", "2")]),
            ("OUT", &[("R2", "1")]),
        ],
    );
    let doc = linked(swapped.as_bytes(), sch.as_bytes());
    let (names, _) = note(&doc, UNLINKED, "The board does not have exactly one net").unwrap();
    assert_eq!(names, ["MID", "OUT"]);
    let s = &doc.schematics["schematic"];
    let of = |name: &str| s.nets.values().find(|n| n.net_name == name).unwrap();
    assert!(of("IN").board_net.is_some() && of("MID").board_net.is_none());
}

/// Hand-written XML: a pin at (5, 0) of a turned and a mirrored symbol at (10, 20).
#[test]
fn hand_written_turns_and_mirrors_place_pins() {
    // As parts on a board: turned first, then mirrored left to right.
    for (rot, x, y) in [
        ("R0", 15.0, 20.0),
        ("R90", 10.0, 25.0),
        ("R270", 10.0, 15.0),
        ("MR0", 5.0, 20.0),
        ("MR90", 10.0, 25.0),
        ("MR270", 10.0, 15.0),
    ] {
        let sch = hand_written(&[("R1", "RES")], &[(&at("R1", "G", 10, rot), "")]);
        let doc = alone(sch.as_bytes());
        let s = &doc.schematics["schematic"];
        let o = part(s, "R1");
        let pin = s.symbols[&o.symbol]
            .pins
            .values()
            .find(|p| p.name.as_deref() == Some("B"))
            .unwrap();
        let got = o.placement.apply_point(pin.position);
        assert!(
            (got.x - x).abs() <= TOL && (got.y - y).abs() <= TOL,
            "{rot}: {got:?}"
        );
        assert_eq!(o.placement.mirror, Some(rot.starts_with('M')));
        let assumed = note(
            &doc,
            "source.recovery_applied",
            "Symbols both turned and mirrored",
        );
        assert_eq!(assumed.is_some(), matches!(rot, "MR90" | "MR270"), "{rot}");
        // No board was given: said once, and no link claimed.
        assert_eq!(note(&doc, UNLINKED, "No matching board").unwrap().1, 1);
        assert_eq!((&s.board, &o.component), (&None, &None));
    }
}

/// Hand-written XML: what is not unique, or has no place in the model, is kept apart and noted.
#[test]
fn hand_written_ambiguous_objects_stay_unlinked() {
    let first = at("R1", "G", 10, "R0") + &at("U1", "X", 20, "R0") + &at("U1", "Y", 30, "R0");
    let second = at("P1", "G", 10, "R0") + &at("R2", "G", 20, "R0") + &at("R3", "G", 30, "R0");
    let on_two = net("X1", &[("R1", "G", "B")], "") + &net("X2", &[("R1", "G", "B")], "");
    let sch = hand_written(
        &[
            ("R1", "RES"),
            ("U1", "DUAL"),
            ("P1", "SUPPLY"),
            ("R2", "RES"),
            ("R3", "RES"),
            ("R9", "RES"),
        ],
        &[
            (&first, &(net("VCC", &[("R1", "G", "A")], "") + &on_two)),
            (&second, &net("VCC", &[("P1", "G", "A")], "")),
        ],
    );
    // R3 is not on the board.
    let brd = hand_written_board(&["R1", "U1", "P1", "R2"], &[("VCC", &[("R1", "1")])]);
    let doc = linked(brd.as_bytes(), sch.as_bytes());
    let s = &doc.schematics["schematic"];
    for name in ["R1", "R2"] {
        assert!(part(s, name).component.is_some(), "{name}");
    }
    for name in ["U1", "P1", "R3"] {
        assert_eq!(part(s, name).component, None, "{name}");
    }
    let dropped = "target.feature_dropped";
    assert_eq!(
        note(&doc, dropped, "Parts with several gates").unwrap().0,
        ["U1"]
    );
    assert_eq!(
        note(&doc, dropped, "Symbols without a package").unwrap().0,
        ["P1"]
    );
    assert_eq!(
        note(&doc, dropped, "Parts with no symbol").unwrap().0,
        ["R9"]
    );
    let missing = note(
        &doc,
        UNLINKED,
        "The board does not have exactly one component",
    );
    assert_eq!(missing.unwrap().0, ["R3"]);
    // Two nets named VCC stay two nets, and neither is linked.
    let vcc: Vec<_> = s.nets.values().filter(|n| n.net_name == "VCC").collect();
    assert_eq!(vcc.len(), 2);
    assert!(vcc
        .iter()
        .all(|n| n.board_net.is_none() && n.pins.len() == 1));
    let recovered = "source.recovery_applied";
    assert_eq!(
        note(&doc, recovered, "Several nets have this name")
            .unwrap()
            .0,
        ["VCC"]
    );
    // R1's pin B is on X1 and X2 at once, so it is on neither.
    assert_eq!(
        note(&doc, recovered, "Pins that the file puts").unwrap().1,
        1
    );
    assert!(s
        .nets
        .values()
        .filter(|n| n.net_name.starts_with('X'))
        .all(|n| n.pins.is_empty()));
}

#[test]
fn a_refused_schematic_leaves_the_document_alone() {
    let source = eagle_brd::schematic::read(&fixture("f03-smd", "sch")).unwrap();
    let mut doc = alone(&fixture("f03-smd", "sch"));
    let before = doc.clone();
    assert!(add_eagle_schematic(&mut doc, "schematic", &source, None).is_err());
    let names = eagle_brd::PadNames::new();
    let side = MatchingBoard {
        id: "nowhere",
        pad_names: &names,
    };
    assert!(add_eagle_schematic(&mut doc, "second", &source, Some(side)).is_err());
    assert_eq!(doc, before);
}
