//! Design rules, against the numbers our own CC0 boards record in their README.txt
//! (`docs/altium-design-rules.md` lists them).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use altium_pcbdoc::Altium;
use board_model::{DesignRule, InputFormat, LeastClearance, ReadOutcome, RuleConstraint, Severity};
use std::io::{Cursor, Write};
use std::path::Path;

fn bytes(name: &str) -> Vec<u8> {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    std::fs::read(boards.join(name)).unwrap()
}

fn read(name: &str) -> ReadOutcome {
    Altium.read(&bytes(name)).unwrap()
}

fn named<'a>(rules: &'a [DesignRule], name: &str) -> &'a DesignRule {
    let mut found = rules.iter().filter(|r| r.name == name);
    let rule = found.next().unwrap_or_else(|| panic!("no rule {name}"));
    assert!(found.next().is_none(), "two rules {name}");
    rule
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 0.001, "{a} != {b}");
}

#[track_caller]
fn width(rule: &DesignRule, numbers: [f64; 3]) {
    let Some(RuleConstraint::TrackWidth {
        min: Some(min),
        preferred: Some(preferred),
        max: Some(max),
    }) = rule.constraint
    else {
        panic!("{:?}", rule.constraint)
    };
    near(min, numbers[0]);
    near(preferred, numbers[1]);
    near(max, numbers[2]);
}

#[test]
fn track_width_and_clearance_keep_their_recorded_numbers() {
    // README.txt, dense-board: width 0.150 to 0.500 (0.200 preferred), clearance 0.254, hole
    // size up to 3.500. all-features was made from it.
    for name in ["dense-board.PcbDoc", "all-features.PcbDoc"] {
        let rules = read(name).board.design_rules;
        let rule = named(&rules, "Width");
        width(rule, [0.150, 0.200, 0.500]);
        assert!(rule.board_wide && rule.enabled);
        assert_eq!(rule.kind, "Width");
        assert_eq!(rule.scopes, ["All", "All"]);
        let rule = named(&rules, "Clearance");
        let Some(RuleConstraint::Clearance { min }) = rule.constraint else {
            panic!("{:?}", rule.constraint)
        };
        near(min, 0.254);
        assert!(rule.board_wide && rule.enabled);
        let Some(LeastClearance::Stated(least)) = rule.least_clearance else {
            panic!("{:?}", rule.least_clearance)
        };
        near(least, 0.254);
        let rule = named(&rules, "HoleSize");
        let Some(RuleConstraint::HoleSize { min, max }) = rule.constraint else {
            panic!("{:?}", rule.constraint)
        };
        near(max, 3.5);
        // No README states the smallest hole; the file has 1 mil.
        near(min, 0.0254);
        assert!(rule.board_wide && rule.enabled);
    }
    // README.txt, one-track: Altium's default rule allows at most 0.254.
    let rules = read("one-track.PcbDoc").board.design_rules;
    width(named(&rules, "Width"), [0.254; 3]);
}

#[test]
fn scopes_and_priorities_stay_as_written() {
    // README.txt, plane-polygon-connect: the four rules it lists, and the board's own two last.
    let rules = read("plane-polygon-connect.PcbDoc").board.design_rules;
    for (name, kind, scope, priority) in [
        (
            "PlaneConnect_N",
            "PlaneConnect",
            "IsPad And (Name = 'Free-N')",
            1,
        ),
        (
            "PlaneConnect_D",
            "PlaneConnect",
            "IsPad And (Name = 'Free-D')",
            2,
        ),
        ("PlaneConnect", "PlaneConnect", "All", 3),
        (
            "PolygonConnect_N",
            "PolygonConnect",
            "IsPad And (Name = 'Free-N')",
            1,
        ),
        (
            "PolygonConnect_D",
            "PolygonConnect",
            "IsPad And (Name = 'Free-D')",
            2,
        ),
        ("PolygonConnect", "PolygonConnect", "All", 3),
    ] {
        let rule = named(&rules, name);
        assert_eq!(rule.kind, kind);
        assert_eq!(rule.scopes, [scope, "All"], "{name}");
        assert_eq!(rule.board_wide, scope == "All", "{name}");
        assert_eq!(rule.priority, Some(-priority), "{name}");
        assert_eq!(rule.constraint, None, "{name}");
    }
}

#[test]
fn other_kinds_are_kept_but_not_read() {
    // docs/altium-design-rules.md has the reason for each kind.
    let rules = read("dense-board.PcbDoc").board.design_rules;
    for name in ["RoutingVias", "DiffPairsRouting"] {
        let rule = named(&rules, name);
        assert_eq!(rule.constraint, None, "{name}");
        assert_eq!(rule.fields["RULEKIND"], name);
    }
}

#[test]
fn the_via_rule_does_not_bound_the_vias_of_our_boards() {
    // README.txt, vias-sizes: vias from 0.400/0.200 to 1.500/0.800. The board's rule names one
    // size, so reading it as the smallest or the largest via would be wrong.
    let board = read("vias-sizes.PcbDoc").board;
    let rule = named(&board.design_rules, "RoutingVias");
    assert!(rule.board_wide && rule.enabled);
    assert_eq!(rule.constraint, None);
}

/// One `/DifferentialPairs6/Data` record in the form of openly licensed boards.
fn pair_record(name: &str, positive: &str, negative: &str) -> Vec<u8> {
    let text = format!(
        "|SELECTION=FALSE|LAYER=TOP|POSITIVENETNAME={positive}|NEGATIVENETNAME={negative}\
         |NAME={name}|GATHERCONTROL=FALSE|UNIQUEID=ABCDEFGH\0"
    );
    let mut out = u32::try_from(text.len()).unwrap().to_le_bytes().to_vec();
    out.extend(text.into_bytes());
    out
}

#[test]
fn differential_pairs_have_their_names_and_two_nets() {
    // `all-features` has the nets `AIN1`, `AIN2`, `SDA`, and `SCL`, and no pair of its own.
    let mut data = pair_record("AIN", "AIN1", "AIN2");
    data.extend(pair_record("I2C", "SDA", "SCL"));
    data.extend(pair_record("GONE", "AIN3", "nothing"));
    let changed = with_pairs("all-features.PcbDoc", &3u32.to_le_bytes(), &data);
    let out = Altium.read(&changed).unwrap();
    let pairs: Vec<_> = (out.board.differential_pairs.iter())
        .map(|p| [p.name.as_str(), &p.positive, &p.negative])
        .collect();
    assert_eq!(pairs, [["AIN", "AIN1", "AIN2"], ["I2C", "SDA", "SCL"]]);
    let notes: Vec<_> = (out.notes.iter())
        .filter(|n| n.message.contains("differential pair"))
        .collect();
    assert_eq!(notes.len(), 2, "{notes:?}");
    assert!(notes[0]
        .message
        .starts_with("1 differential pair omitted: "));
    // The package has no place for the two that are read. A conversion takes this note out.
    let left = "2 differential pairs omitted (not supported yet)";
    assert_eq!(notes[1].message, left);
    assert!(out.board.marks.read_notes.contains(left));
    assert!(read("all-features.PcbDoc")
        .board
        .differential_pairs
        .is_empty());
}

/// The board with these two streams of its (empty) differential pairs.
fn with_pairs(name: &str, header: &[u8], data: &[u8]) -> Vec<u8> {
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes(name))).unwrap();
    for (path, content) in [
        ("/DifferentialPairs6/Header", header),
        ("/DifferentialPairs6/Data", data),
    ] {
        file.create_stream(path)
            .unwrap()
            .write_all(content)
            .unwrap();
    }
    file.flush().unwrap();
    file.into_inner().into_inner()
}

#[test]
fn differential_pairs_that_cannot_be_read_get_a_counted_note() {
    let about = |out: &ReadOutcome| {
        out.notes
            .iter()
            .filter(|n| n.message.contains("differential pair"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert!(about(&read("one-track.PcbDoc")).is_empty());
    let changed = with_pairs("one-track.PcbDoc", &2u32.to_le_bytes(), &[0; 10]);
    let out = Altium.read(&changed).unwrap();
    let notes = about(&out);
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert_eq!(notes[0].severity, Severity::Dropped);
    assert!(notes[0].message.starts_with("2 differential pairs omitted"));
}
