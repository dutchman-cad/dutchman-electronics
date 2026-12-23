//! Design rules and net classes. The numbers are those of the README.txt of our CC0 boards
//! `f12-design-rules` and `f06-polygon`; the other boards are small hand-made ones, not evidence
//! of how Eagle saves a file.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use board_model::{InputFormat, LeastClearance, ReadOutcome, RuleConstraint};
use eagle_brd::Eagle;

const F12: &[u8] = include_bytes!("boards/fusion/f12-design-rules/f12-design-rules.brd");

fn read(inside: &str) -> ReadOutcome {
    let xml =
        format!(r#"<eagle version="9"><drawing><board><plain/>{inside}</board></drawing></eagle>"#);
    Eagle.read(xml.as_bytes()).unwrap()
}

fn has(out: &ReadOutcome, message: &str) -> bool {
    out.notes.iter().any(|note| note.message == message)
}

#[test]
fn f12_states_its_clearance_and_its_distance_to_the_edge() {
    let out = Eagle.read(F12).unwrap();
    let rules = &out.board.design_rules;
    assert_eq!(rules.len(), 2, "{rules:?}");
    let Some(RuleConstraint::Clearance { min }) = rules[0].constraint else {
        panic!("{rules:?}");
    };
    assert!((min - 0.2).abs() <= 0.001);
    assert!(rules[0].board_wide && rules[0].enabled);
    assert_eq!(rules[0].fields.len(), 9);
    let Some(RuleConstraint::EdgeClearance { min }) = rules[1].constraint else {
        panic!("{rules:?}");
    };
    assert!((min - 0.5).abs() <= 0.001);
    assert!(rules[1].board_wide && rules[1].enabled);
    // Class 0 holds every other net, so the board has no class of the designer.
    assert!(out.board.net_classes.is_empty());
    let unused = out
        .notes
        .iter()
        .find(|note| note.message.starts_with("Design rules not represented: "))
        .unwrap();
    for carried in ["mdWireWire", "mdSmdSmd", "mdCopperDimension"] {
        assert!(!unused.message.contains(carried), "{}", unused.message);
    }
    for kept in ["msWidth", "msDrill", "mdDrill", "mdViaViaSameLayer"] {
        assert!(unused.message.contains(kept), "{}", unused.message);
    }
}

#[test]
fn clearances_that_differ_stay_rules_for_their_two_kinds_of_object() {
    let out = read(
        r#"<designrules><param name="mdWireWire" value="6mil"/>
<param name="mdPadPad" value="0.2mm"/>
<param name="mdSmdSmd" value="0mil"/>
<param name="mdCopperDimension" value="0mil"/></designrules>"#,
    );
    let rules = &out.board.design_rules;
    assert_eq!(rules.len(), 2, "{rules:?}");
    for (rule, (name, mm)) in rules
        .iter()
        .zip([("mdWireWire", 0.1524), ("mdPadPad", 0.2)])
    {
        assert_eq!(rule.name, name);
        assert!(!rule.board_wide && rule.constraint.is_none());
        let Some(LeastClearance::Stated(least)) = rule.least_clearance else {
            panic!("{rule:?}");
        };
        assert!((least - mm).abs() <= 0.001);
    }
    assert!(has(
        &out,
        "Design rules not represented: mdCopperDimension and mdSmdSmd"
    ));
}

#[test]
fn net_classes_have_their_nets_and_their_values_are_noted() {
    let out = read(
        r#"<classes>
<class number="0" name="default" width="0" drill="0"></class>
<class number="1" name="power" width="0.3048" drill="0"></class>
<class number="2" name="quiet" width="0" drill="0"><clearance class="2" value="0.4"/></class>
<class number="3" name="plain" width="0" drill="0"></class>
</classes>
<signals><signal name="VIN" class="1"/><signal name="CLK" class="2"></signal>
<signal name="SIG" class="0"/><signal name="LOST" class="7"/></signals>"#,
    );
    let classes: Vec<(&str, Vec<&str>)> = out
        .board
        .net_classes
        .iter()
        .map(|c| (c.name.as_str(), c.nets.iter().map(String::as_str).collect()))
        .collect();
    assert_eq!(
        classes,
        [
            ("power", vec!["VIN"]),
            ("quiet", vec!["CLK"]),
            ("plain", vec![])
        ]
    );
    assert!(has(
        &out,
        "Net class width, drill, and clearance values omitted for power and quiet"
    ));
    assert!(has(
        &out,
        "Net class omitted for signals that name a class the file does not define: 1"
    ));
}

#[test]
fn a_board_without_rules_states_none() {
    let out = read("");
    assert!(out.board.design_rules.is_empty());
    assert!(out.board.net_classes.is_empty());
}
