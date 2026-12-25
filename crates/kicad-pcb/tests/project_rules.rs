//! The design rules of a KiCad project file, against `k10-project-rules.README.txt`: KiCad 10.0.9
//! saved that file and printed the class of each net.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use std::collections::BTreeSet;

use kicad_pcb::{project_rules, ProjectClass};

const PROJECT: &[u8] = include_bytes!("boards/k10-project-rules.kicad_pro");
const NETS: [&str; 5] = ["USB_P", "USB_N", "+3V3", "SIG", "MIX"];

fn near(value: Option<f64>, expected: f64) -> bool {
    value.is_some_and(|v| (v - expected).abs() <= 0.001)
}

/// A class's name, priority, values, and nets.
type Expected = (&'static str, Option<i32>, [f64; 6], &'static [&'static str]);

/// clearance, track, via, via drill, pair width, pair gap
fn values(class: &ProjectClass) -> [Option<f64>; 6] {
    [
        class.clearance,
        class.track_width,
        class.via_diameter,
        class.via_drill,
        class.diff_pair_width,
        class.diff_pair_gap,
    ]
}

#[test]
fn the_classes_their_values_and_their_nets_are_those_kicad_shows() {
    let rules = project_rules(PROJECT, &BTreeSet::from(NETS)).unwrap();
    let expected: [Expected; 3] = [
        ("Default", None, [0.15, 0.13, 0.45, 0.2, 0.14, 0.16], &[]),
        (
            "Fast",
            Some(0),
            [0.1, 0.12, 0.5, 0.25, 0.12, 0.17],
            &["MIX", "USB_N", "USB_P"],
        ),
        (
            "Power",
            Some(1),
            [0.3, 0.5, 0.8, 0.4, 0.18, 0.19],
            &["+3V3", "MIX"],
        ),
    ];
    assert_eq!(rules.classes.len(), 3);
    for (class, (name, priority, numbers, nets)) in rules.classes.iter().zip(expected) {
        assert_eq!(class.name, name);
        assert_eq!(class.priority, priority, "{name}");
        for (value, expected) in values(class).into_iter().zip(numbers) {
            assert!(near(value, expected), "{name}: {value:?} {expected}");
        }
        assert!(
            class.nets.iter().eq(nets.iter()),
            "{name}: {:?}",
            class.nets
        );
    }
    assert_eq!(
        rules.problems,
        ["The microvia sizes and differential pair via gap of 3 net class(es) are left out"]
    );
    assert!(!rules.exclusions);
}

#[test]
fn the_board_minimums_are_those_saved() {
    let rules = project_rules(PROJECT, &BTreeSet::new()).unwrap();
    for (key, expected) in [
        ("min_clearance", 0.09),
        ("min_track_width", 0.1),
        ("min_via_diameter", 0.4),
        ("min_through_hole_diameter", 0.2),
        ("min_via_annular_width", 0.05),
        ("min_hole_to_hole", 0.21),
        ("min_hole_clearance", 0.22),
        ("min_copper_edge_clearance", 0.23),
    ] {
        let value = rules.minimums.get(key).and_then(|v| v.as_f64());
        assert!(near(value, expected), "{key}: {value:?}");
    }
    assert_eq!(rules.minimums.len(), 17);
    for (check, severity) in [("clearance", "error"), ("hole_to_hole", "warning")] {
        assert_eq!(
            rules.severities.get(check).map(String::as_str),
            Some(severity)
        );
    }
    assert!(!rules.minimums.contains_key("max_error"));
}

/// A class lists its nets itself only in net settings of version 2, and before version 4 the order
/// of the classes is their priority. Both as KiCad 10.0.9 read hand-made projects.
#[test]
fn older_net_settings_list_nets_in_the_class_and_rank_classes_by_their_order() {
    let project = |version: u8| {
        format!(
            r#"{{"net_settings":{{"meta":{{"version":{version}}},"classes":[
                {{"name":"Default"}},
                {{"name":"Zed","priority":5,"nets":["A","GONE"]}},
                {{"name":"Abe","priority":0}}],
                "netclass_assignments":{{"B":"Abe"}}}}}}"#
        )
    };
    let nets = BTreeSet::from(["A", "B"]);
    let read = |version| project_rules(project(version).as_bytes(), &nets).unwrap();
    let priorities = |version| {
        let classes = read(version).classes;
        classes.iter().map(|c| c.priority).collect::<Vec<_>>()
    };
    assert_eq!(priorities(2), [None, Some(1), Some(2)]);
    assert_eq!(priorities(4), [None, Some(5), Some(0)]);
    assert!(read(2).classes[1].nets.iter().eq(["A"].iter()));
    assert!(read(3).classes[1].nets.is_empty());
    // One name as well as a list of names.
    assert!(read(4).classes[2].nets.iter().eq(["B"].iter()));
}

#[test]
fn a_class_without_settings_says_how_many_nets_it_leaves_at_the_other_values() {
    let project = br#"{"net_settings":{"classes":[{"name":"Default","clearance":0.2},
            {"name":"Power","clearance":0.3}],
        "netclass_assignments":{"SIG":["Gone","Power"],"NOT_ON_BOARD":["Gone"]},
        "netclass_patterns":[{"pattern":"USB_*","netclass":"Gone"},
            {"pattern":"SIG","netclass":"Gone"},{"pattern":"ZZZ","netclass":"Empty"}]}}"#;
    let rules = project_rules(project, &BTreeSet::from(NETS)).unwrap();
    // USB_P, USB_N, and SIG, each once.
    let said = |words: &str| rules.problems.iter().any(|p| p.contains(words));
    assert_eq!(rules.problems.len(), 2, "{:?}", rules.problems);
    assert!(
        said("3 net(s) in the net class \"Gone\""),
        "{:?}",
        rules.problems
    );
    assert!(said("\"Empty\", which it holds no settings for. No net"));
    // The class that does have settings keeps its net, and no class is made up.
    assert_eq!(rules.classes.len(), 2);
    let power = rules.classes.iter().find(|c| c.name == "Power").unwrap();
    assert!(power.nets.iter().eq(["SIG"].iter()));
}

#[test]
fn a_value_we_cannot_take_is_named() {
    let project = br#"{"board":{"design_settings":{"rules":{"min_clearance":"0.2"},
        "rule_severities":{"clearance":2}}},
        "net_settings":{"meta":{"version":4},"classes":{},"netclass_patterns":{},
        "netclass_assignments":[["A","P"]]}}"#;
    let rules = project_rules(project, &BTreeSet::from(["A"])).unwrap();
    for word in [
        "min_clearance",
        "severity",
        "classes",
        "netclass_patterns",
        "netclass_assignments",
    ] {
        assert!(
            rules.problems.iter().any(|p| p.contains(word)),
            "{word}: {:?}",
            rules.problems
        );
    }
}

#[test]
fn a_project_says_whether_fillets_may_leave_a_zone() {
    let fillets = include_bytes!("boards/k10-external-fillets.kicad_pro");
    let nets = BTreeSet::from(["GND"]);
    assert!(project_rules(fillets, &nets).unwrap().external_fillets);
    assert!(!project_rules(PROJECT, &nets).unwrap().external_fillets);
}

#[test]
fn a_class_whose_pattern_we_did_not_evaluate_is_not_said_to_hold_no_net() {
    let long = "?".repeat(513);
    let project = format!(
        r#"{{"net_settings":{{"classes":[],"netclass_patterns":[
            {{"pattern":"(?:GND|VCC)","netclass":"Choice"}},
            {{"pattern":"{long}","netclass":"Long"}}]}}}}"#
    );
    let rules = project_rules(project.as_bytes(), &BTreeSet::from(NETS)).unwrap();
    for name in ["Choice", "Long"] {
        let note = rules
            .problems
            .iter()
            .find(|p| p.contains(&format!("\"{name}\"")))
            .unwrap();
        assert!(note.contains("We matched no net to it"), "{note}");
        assert!(!note.contains("No net of this board"), "{note}");
    }
}

/// 1,001 nets that each of these patterns puts in one class: 1,000 patterns pass the limit of
/// 1,000,000 nets, 999 do not.
#[test]
fn patterns_that_put_too_many_nets_in_classes_stop_with_a_problem() {
    let names: Vec<String> = (0..1_001).map(|i| format!("N{i}")).collect();
    let nets: BTreeSet<&str> = names.iter().map(String::as_str).collect();
    for (count, stopped) in [(999, false), (1_000, true)] {
        let patterns = vec![r#"{"pattern":"*","netclass":"All"}"#; count].join(",");
        let project = format!(
            r#"{{"net_settings":{{"classes":[{{"name":"All"}}],"netclass_patterns":[{patterns}]}}}}"#
        );
        let rules = project_rules(project.as_bytes(), &nets).unwrap();
        let said = rules
            .problems
            .iter()
            .any(|p| p.contains("put too many nets in classes"));
        assert_eq!(said, stopped, "{count}: {:?}", rules.problems);
        let class = rules.classes.iter().find(|c| c.name == "All").unwrap();
        assert_eq!(class.nets.len(), 1_001);
    }
}

/// 1,025 classes: the last one is past the 1,024 read, so the project does hold its settings.
#[test]
fn a_class_past_the_limit_is_not_said_to_have_no_settings() {
    let classes: Vec<String> = (0..1025).map(|i| format!(r#"{{"name":"C{i}"}}"#)).collect();
    let project = format!(
        r#"{{"net_settings":{{"classes":[{}],"netclass_assignments":{{"SIG":["C1024"]}}}}}}"#,
        classes.join(",")
    );
    let rules = project_rules(project.as_bytes(), &BTreeSet::from(NETS)).unwrap();
    let note = rules
        .problems
        .iter()
        .find(|p| p.contains("\"C1024\""))
        .unwrap();
    assert!(note.contains("past the 1024 net classes"), "{note}");
    assert!(!note.contains("holds no settings"), "{note}");
}
