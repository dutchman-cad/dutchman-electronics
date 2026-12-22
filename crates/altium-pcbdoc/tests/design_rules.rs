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
use board_model::{DesignRule, InputFormat, ReadOutcome, RuleConstraint, Severity};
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

/// A length field of the source record, in mm.
fn field(rule: &DesignRule, key: &str) -> f64 {
    let mil: f64 = rule.fields[key]
        .strip_suffix("mil")
        .unwrap()
        .parse()
        .unwrap();
    mil * 0.0254
}

#[track_caller]
fn width(rule: &DesignRule, numbers: [f64; 3]) {
    let Some(RuleConstraint::TrackWidth {
        min,
        preferred,
        max,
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
        // The board model has no constraint for a hole's size, so only the record has it.
        let rule = named(&rules, "HoleSize");
        assert_eq!(rule.constraint, None);
        near(field(rule, "MAXLIMIT"), 3.5);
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
fn via_and_pair_rules_are_kept_but_not_read() {
    // No README states a value for either kind (docs/altium-design-rules.md).
    let rules = read("dense-board.PcbDoc").board.design_rules;
    for name in ["RoutingVias", "DiffPairsRouting"] {
        let rule = named(&rules, name);
        assert_eq!(rule.constraint, None, "{name}");
        assert_eq!(rule.fields["RULEKIND"], name);
    }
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
fn unread_differential_pairs_get_a_counted_note() {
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
