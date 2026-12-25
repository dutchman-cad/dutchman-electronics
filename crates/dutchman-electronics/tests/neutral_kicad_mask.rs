//! Solder mask and paste settings from Altium boards to a KiCad file and back: tenting and
//! margins against the numbers in the boards' README.txt, within 0.001 mm.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "altium", feature = "kicad"))]
use board_model::{Board, CopperItem, InputFormat};
use dutchman_board_core::{Budget, Note};
use kicad_pcb::sexpr::{parse, Node};
use std::path::Path;

/// One board as it was written to KiCad.
struct Written {
    tree: Node,
    back: Board,
    /// The notes of the conversion and of the writer.
    notes: Vec<Note>,
}

fn source(name: &str) -> board_model::ReadOutcome {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    altium_pcbdoc::Altium
        .read(&std::fs::read(boards.join(name)).unwrap())
        .unwrap()
}

fn write(source: &board_model::ReadOutcome) -> Written {
    let doc = board_neutral::convert(&source.board, &source.notes).unwrap();
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let mut notes = doc.notes;
    notes.extend(written.notes);
    Written {
        tree: parse(std::str::from_utf8(&written.bytes).unwrap()).unwrap(),
        back: kicad_pcb::read_with(&written.bytes, &Default::default())
            .unwrap()
            .board,
        notes,
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

impl Written {
    fn lost(&self, end: &str) -> usize {
        self.notes
            .iter()
            .filter(|n| n.code == "target.feature_dropped")
            .flat_map(|n| &n.field_paths)
            .filter(|p| p.ends_with(end))
            .count()
    }

    /// The paste layers a pad names in the file, and its paste margin there.
    fn paste(&self, number: &str) -> (Vec<String>, Option<f64>) {
        let token = self
            .tree
            .children("footprint")
            .flat_map(|f| f.children("pad"))
            .find(|p| p.str_at(0) == Some(number))
            .unwrap();
        let layers = token.child("layers").unwrap().args().iter();
        let paste: Vec<String> = layers
            .filter_map(Node::text)
            .filter(|l| l.ends_with(".Paste"))
            .map(str::to_string)
            .collect();
        // A pad that states no margin takes the board's.
        let shared = self
            .tree
            .child("setup")
            .and_then(|s| s.child("pad_to_paste_clearance"))
            .and_then(|m| m.num(0));
        let margin = token
            .child("solder_paste_margin")
            .and_then(|m| m.num(0))
            .or((!paste.is_empty()).then(|| shared.unwrap_or(0.0)));
        (paste, margin)
    }

    /// The mask layers a pad names in the file, and the margin our reader takes from it.
    fn pad(&self, number: &str) -> (Vec<String>, Option<f64>) {
        let token = self
            .tree
            .children("footprint")
            .flat_map(|f| f.children("pad"))
            .find(|p| p.str_at(0) == Some(number))
            .unwrap();
        let layers = token.child("layers").unwrap().args().iter();
        let masks: Vec<String> = layers
            .filter_map(Node::text)
            .filter(|l| l.ends_with(".Mask"))
            .map(str::to_string)
            .collect();
        let margin = self
            .back
            .copper
            .iter()
            .find_map(|c| match c {
                CopperItem::Pad {
                    number: Some(n),
                    mask_expansion,
                    ..
                } if n == number => Some(*mask_expansion),
                _ => None,
            })
            .unwrap();
        // One KiCad value serves both sides.
        assert_eq!(margin[0], margin[1], "{number}");
        // A pad that states no margin takes the board's.
        let shared = self.back.solder_mask_expansion;
        let margin = margin[0].or(shared.filter(|_| !masks.is_empty()));
        (masks, margin)
    }
}

fn same(a: Option<f64>, b: Option<f64>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => near(a, b),
        (a, b) => a.is_none() && b.is_none(),
    }
}

#[test]
fn the_board_expansion_comes_back_on_each_pad() {
    for (name, expansion) in [
        ("mask-expansion-0.PcbDoc", 0.0),
        ("mask-expansion-0-05.PcbDoc", 0.05),
        ("mask-expansion-0-15.PcbDoc", 0.15),
        ("mask-expansion-0-2.PcbDoc", 0.2),
    ] {
        let written = write(&source(name));
        for number in ["1", "2"] {
            let (masks, margin) = written.pad(number);
            assert_eq!(masks, ["F.Mask"], "{name} pad {number}");
            assert!(
                same(margin, Some(expansion)),
                "{name} pad {number}: {margin:?}"
            );
        }
        // Both pads follow the board's paste rule too, 0 on these boards. A note on a mask or a
        // paste that the source does not state is at the margins.
        assert_eq!(written.lost("/padstack/margins"), 0, "{name}");
        for number in ["1", "2"] {
            let (layers, margin) = written.paste(number);
            assert_eq!(layers, ["F.Paste"], "{name} pad {number}");
            assert!(same(margin, Some(0.0)), "{name} pad {number}: {margin:?}");
        }
    }
}

#[test]
fn paste_follows_the_rule_and_the_pads_own_settings() {
    // README.txt, "paste.PcbDoc": the board's rule is -0.05, B has 0.1, and C gets no paste.
    let written = write(&source("paste.PcbDoc"));
    for (number, wanted, expansion) in [
        ("1", vec!["F.Paste"], Some(-0.05)),
        ("2", vec!["F.Paste"], Some(-0.05)),
        ("A", vec!["F.Paste"], Some(-0.05)),
        ("B", vec!["F.Paste"], Some(0.1)),
        ("C", vec![], None),
    ] {
        let (layers, margin) = written.paste(number);
        assert_eq!(layers, wanted, "{number}");
        assert!(same(margin, expansion), "{number}: {margin:?}");
    }
    assert_eq!(written.lost("/padstack/margins"), 0);
    // README.txt, "one-bottom-resistor": both pads are on the bottom, and the rule is 0.
    let written = write(&source("one-bottom-resistor.PcbDoc"));
    for number in ["1", "2"] {
        let (layers, margin) = written.paste(number);
        assert_eq!(layers, ["B.Paste"], "{number}");
        assert!(same(margin, Some(0.0)), "{number}: {margin:?}");
    }
}

#[test]
fn pad_overrides_come_back_or_are_named() {
    let written = write(&source("pad-mask-overrides.PcbDoc"));
    // README.txt, "Pad mask overrides". P5 has 0.2 on top and 0.05 on the bottom, and KiCad holds
    // one value for both.
    for (number, wanted, expansion) in [
        ("P1", vec!["F.Mask"], Some(0.1)),
        ("P2", vec!["F.Mask"], Some(0.0)),
        ("P3", vec!["F.Mask"], Some(0.2)),
        ("P4", vec![], None),
        // It states 0, so that the board's 0.1 does not reach it.
        ("P5", vec!["*.Mask"], Some(0.0)),
        ("P6", vec!["F.Mask"], Some(0.1)),
        ("P7", vec!["F.Mask"], Some(0.1)),
        ("P8", vec!["*.Mask"], Some(-0.4)),
    ] {
        let (masks, margin) = written.pad(number);
        assert_eq!(masks, wanted, "{number}");
        assert!(same(margin, expansion), "{number}: {margin:?}");
    }
    // P5 loses both values. P4 and P6 are tented, so the value under their mask opens nothing.
    assert_eq!(written.lost("/padstack/margins/mask-Top/absolute"), 1);
    assert_eq!(written.lost("/padstack/margins/mask-Bottom/absolute"), 1);
    assert_eq!(written.lost("/padstack/margins/mask-Top"), 0);
    assert_eq!(written.lost("/padstack/margins/mask-Bottom"), 0);
}

/// A via as it came back: x, diameter, drill, and tenting.
type Via = (f64, f64, f64, [Option<bool>; 2]);

/// The vias of a board, from left to right. None of them has a net.
fn vias(name: &str) -> (Written, Vec<Via>) {
    let written = write(&source(name));
    let mut found: Vec<_> = written
        .back
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                at,
                diameter,
                drill,
                tented,
                net,
                ..
            } => {
                assert!(near(at.y, 15.0));
                assert!(net.is_none());
                Some((at.x, *diameter, *drill, *tented))
            }
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    (written, found)
}

fn check(name: &str, found: &[Via], wanted: &[(f64, f64, f64, [bool; 2])]) {
    assert_eq!(found.len(), wanted.len(), "{name}");
    for (got, want) in found.iter().zip(wanted) {
        assert!(
            near(got.0, want.0) && near(got.1, want.1) && near(got.2, want.2),
            "{name}: {got:?} is not {want:?}"
        );
        assert_eq!(got.3, want.3.map(Some), "{name} at {}", want.0);
    }
}

#[test]
fn via_tenting_comes_back_on_each_side() {
    let (written, found) = vias("vias-tenting.PcbDoc");
    check(
        "vias-tenting",
        &found,
        &[
            (8.0, 0.6, 0.3, [false, false]),
            (16.0, 0.6, 0.3, [true, false]),
            (24.0, 0.6, 0.3, [false, true]),
            (32.0, 0.6, 0.3, [true, true]),
            (40.0, 0.6, 0.3, [false, false]),
        ],
    );
    // Open faces: four with the board's 0.1 mm and two with the 0.2 mm of the last via. The
    // board takes 0.1, and the last via is tented under two circles of its own openings, half
    // its 0.6 mm ring and 0.2 mm. Our reader reads them back as its margins.
    let margin = written
        .tree
        .child("setup")
        .and_then(|s| s.child("pad_to_mask_clearance"))
        .and_then(|m| m.num(0))
        .unwrap();
    assert!(near(margin, 0.1), "{margin}");
    assert_eq!(written.lost("/padstack/margins/mask-Top/absolute"), 0);
    assert_eq!(written.lost("/padstack/margins/mask-Bottom/absolute"), 0);
    let counted = written
        .notes
        .iter()
        .find(|n| n.message.contains("saves no mask margin on a via"))
        .unwrap();
    assert_eq!(counted.count, 2);
    let mut radii = Vec::new();
    for circle in written.tree.children("gr_circle") {
        let at = |name: &str| circle.child(name).and_then(|n| n.pair()).unwrap();
        radii.push(at("end").0 - at("center").0);
    }
    assert_eq!(radii.len(), 2, "{radii:?}");
    assert!(radii.iter().all(|r| near(*r, 0.5)), "{radii:?}");
    assert!(written.back.mask_openings.is_empty());
    for via in &written.back.copper {
        let CopperItem::Via {
            at, mask_expansion, ..
        } = via
        else {
            continue;
        };
        if near(at.x, 40.0) {
            for own in mask_expansion {
                assert!(own.is_some_and(|m| near(m, 0.2)), "{mask_expansion:?}");
            }
        } else {
            assert_eq!(*mask_expansion, [None, None], "{at:?}");
        }
    }

    let (written, found) = vias("vias-tented-rule.PcbDoc");
    let both = [true, true];
    check(
        "vias-tented-rule",
        &found,
        &[
            (8.0, 0.4, 0.2, both),
            (16.0, 0.6, 0.3, both),
            (24.0, 0.8, 0.4, both),
            (32.0, 1.0, 0.5, both),
            (41.0, 1.5, 0.8, both),
        ],
    );
    assert_eq!(written.lost("/padstack/margins/mask-Top"), 0);
}
