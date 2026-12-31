//! Width and clearance rules for one net or net class, in the neutral document, the KiCad project
//! file, and the custom rules file. The whole board's values are those of `dense-board`, from its
//! README.txt: width 0.150 to 0.500, clearance 0.254. The rules for nets and classes are built
//! here, in the form `InNetClass('name')` and `InNet('name')` beside `All`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{Board, DesignRule, InputFormat, NetClass, RuleConstraint, RuleTarget};
use dutchman_board_core::Budget;
use dutchman_board_model::{Constraint, Document, Selector};
use serde_json::{json, Value};
use std::path::Path;

fn dense_board() -> Board {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let mut board = altium_pcbdoc::Altium
        .read(&std::fs::read(boards.join("dense-board.PcbDoc")).unwrap())
        .unwrap()
        .board;
    board.net_classes = vec![class("POWER", &["VIN"])];
    board
}

fn class(name: &str, nets: &[&str]) -> NetClass {
    NetClass {
        name: name.into(),
        nets: nets.iter().map(|n| n.to_string()).collect(),
    }
}

fn of_class(name: &str) -> RuleTarget {
    RuleTarget::NetClass(name.into())
}

fn of_net(name: &str) -> RuleTarget {
    RuleTarget::Net(name.into())
}

fn width(min: f64, preferred: f64, max: f64) -> Option<RuleConstraint> {
    Some(RuleConstraint::TrackWidth {
        min: Some(min),
        preferred: Some(preferred),
        max: Some(max),
    })
}

fn clearance(min: f64) -> Option<RuleConstraint> {
    Some(RuleConstraint::Clearance { min })
}

/// A rule for one target, ranked above the board's own rules when `priority` is 0 or more.
fn add(
    board: &mut Board,
    name: &str,
    target: RuleTarget,
    priority: i32,
    constraint: Option<RuleConstraint>,
) {
    let kind = match constraint {
        Some(RuleConstraint::Clearance { .. }) => "Clearance",
        _ => "Width",
    };
    board.design_rules.push(DesignRule {
        name: name.into(),
        kind: kind.into(),
        scopes: match &target {
            RuleTarget::Net(n) => vec![format!("InNet('{n}')"), "All".into()],
            RuleTarget::NetClass(n) => vec![format!("InNetClass('{n}')"), "All".into()],
        },
        target: Some(target),
        enabled: true,
        priority: Some(priority),
        constraint,
        ..DesignRule::default()
    });
}

fn convert(board: &Board) -> Document {
    board_neutral::convert(board, &[]).unwrap()
}

/// The names of the neutral rules for one net or class.
fn carried(doc: &Document) -> Vec<String> {
    let mut names: Vec<String> = (doc.boards["board"].rules.values())
        .filter(|r| r.scope != [Selector::All])
        .map(|r| r.name.clone().unwrap())
        .collect();
    names.sort();
    names
}

fn noted(doc: &Document, start: &str) -> Vec<String> {
    (doc.notes.iter())
        .filter(|n| n.message.starts_with(start))
        .flat_map(|n| n.objects.clone())
        .collect()
}

/// The project file and the custom rules file.
fn written(doc: &Document) -> (Value, String) {
    let (board, project) = dutchman_board_format_kicad::encode_with_project(
        doc,
        "dense-board.kicad_pro",
        &Budget::default(),
        false,
    )
    .unwrap();
    let rules =
        dutchman_board_format_kicad::encode_zone_rules(doc, &board, &project, &Budget::default())
            .unwrap()
            .map(|r| String::from_utf8(r.bytes).unwrap())
            .unwrap_or_default();
    (serde_json::from_slice(&project.bytes).unwrap(), rules)
}

const OUTRANKED: &str = "Some design rules for one net or net class are omitted";

#[test]
fn class_and_net_rules_reach_the_neutral_document_and_kicad() {
    let mut board = dense_board();
    add(
        &mut board,
        "W_POWER",
        of_class("POWER"),
        1,
        width(0.2, 0.3, 0.4),
    );
    add(&mut board, "C_POWER", of_class("POWER"), 1, clearance(0.4));
    add(&mut board, "W_SCL", of_net("SCL"), 2, width(0.3, 0.3, 0.3));
    let doc = convert(&board);
    assert_eq!(carried(&doc), ["C_POWER", "W_POWER", "W_SCL"]);
    let out = &doc.boards["board"];
    let scope = |name: &str| {
        let rule = (out.rules.values()).find(|r| r.name.as_deref() == Some(name));
        let rule = rule.unwrap();
        (rule.scope.clone(), rule.priority)
    };
    let power = vec![Selector::NetClass {
        id: "netclass-0".into(),
    }];
    assert_eq!(scope("W_POWER"), (power.clone(), Some(1)));
    assert_eq!(scope("C_POWER"), (power, Some(1)));
    let scl = vec![Selector::Net {
        id: "net-SCL".into(),
    }];
    assert_eq!(scope("W_SCL"), (scl, Some(2)));
    let made = &out.netclasses["netclass-0"];
    assert_eq!((made.clearance, made.track_width), (Some(0.4), Some(0.3)));
    assert!(noted(&doc, OUTRANKED).is_empty());
    assert!(noted(&doc, "Some design rules pick the parts").is_empty());

    let (project, rules) = written(&doc);
    let classes = project["net_settings"]["classes"].as_array().unwrap();
    assert!(
        classes.contains(&json!({ "name": "POWER", "clearance": 0.4, "track_width": 0.3 })),
        "{classes:?}"
    );
    // The board's own minimums stay.
    let minimums = &project["board"]["design_settings"]["rules"];
    assert!(minimums["min_clearance"].as_f64().unwrap() <= 0.2541);
    let power_width = "(rule \"W_POWER\"\n (condition \"A.hasNetclass('POWER')\")\n \
                       (constraint track_width (min 0.2mm) (opt 0.3mm) (max 0.4mm)))\n";
    assert!(rules.starts_with("(version 1)\n"), "{rules}");
    assert!(rules.contains(power_width), "{rules}");
    assert!(
        rules.contains("(constraint clearance (min 0.4mm))"),
        "{rules}"
    );
    assert!(rules.contains("A.NetName == 'SCL'"), "{rules}");
    // The later rule wins in KiCad, so the highest rank comes last.
    assert!(rules.find("W_SCL") > rules.find("W_POWER"), "{rules}");
}

#[test]
fn a_missing_class_or_net_is_not_guessed() {
    let mut board = dense_board();
    add(&mut board, "a", of_class("Power"), 1, width(0.2, 0.3, 0.4));
    add(&mut board, "b", of_net("NOWHERE"), 2, clearance(0.4));
    let doc = convert(&board);
    assert!(carried(&doc).is_empty());
    assert!(!written(&doc).1.contains("NetName"));
    // Two classes of one name name neither.
    board.net_classes.push(class("Power", &["SCL"]));
    board.net_classes.push(class("Power", &["VIN"]));
    assert!(carried(&convert(&board)).is_empty());
}

#[test]
fn a_rule_that_is_outranked_or_shares_nets_with_an_unread_one_is_left_out() {
    // Below the whole board's rules, whose rank is -1.
    let mut board = dense_board();
    add(
        &mut board,
        "low",
        of_class("POWER"),
        -2,
        width(0.2, 0.3, 0.4),
    );
    let doc = convert(&board);
    assert!(carried(&doc).is_empty());
    assert_eq!(noted(&doc, OUTRANKED).len(), 1);
    assert_eq!(
        doc.boards["board"].netclasses["netclass-0"].track_width,
        None
    );

    // A higher ranked rule whose values were not read, for a net of the class.
    let mut board = dense_board();
    add(
        &mut board,
        "class",
        of_class("POWER"),
        1,
        width(0.2, 0.3, 0.4),
    );
    add(&mut board, "unread", of_net("VIN"), 2, None);
    add(&mut board, "other", of_net("SCL"), 0, width(0.2, 0.2, 0.2));
    let doc = convert(&board);
    assert_eq!(carried(&doc), ["other"]);
    assert_eq!(noted(&doc, OUTRANKED).len(), 1);
}

/// A rule whose objects are not known may take any net of those ranked below it.
#[test]
fn a_rule_with_an_unread_scope_or_class_keeps_out_those_below() {
    for unread_class in [false, true] {
        let mut board = dense_board();
        add(&mut board, "low", of_net("SCL"), 1, clearance(0.1));
        add(&mut board, "width", of_net("SCL"), 1, width(0.2, 0.2, 0.2));
        if unread_class {
            add(&mut board, "high", of_class("NOWHERE"), 2, clearance(0.5));
        } else {
            add(&mut board, "high", of_net("VIN"), 2, clearance(0.5));
            let high = board.design_rules.last_mut().unwrap();
            high.scopes = vec!["InNet('VIN') And OnLayer('Top')".into(), "All".into()];
            high.target = None;
        }
        add(&mut board, "above", of_net("VIN"), 3, clearance(0.3));
        let doc = convert(&board);
        // The other kind, and the rule that ranks above the unknown one, stay.
        assert_eq!(carried(&doc), ["above", "width"], "{unread_class}");
        assert_eq!(noted(&doc, OUTRANKED).len(), 1, "{unread_class}");
    }
}

#[test]
fn kicad_leaves_out_what_it_would_get_wrong() {
    // Looser than the board's rule, which a custom rule would replace.
    let mut board = dense_board();
    add(
        &mut board,
        "thin",
        of_class("POWER"),
        1,
        width(0.1, 0.12, 0.4),
    );
    add(&mut board, "near", of_class("POWER"), 1, clearance(0.1));
    let doc = convert(&board);
    assert_eq!(carried(&doc), ["near", "thin"]);
    let rules = written(&doc).1;
    assert!(!rules.contains("POWER"), "{rules}");

    // Names that a condition cannot hold, or that KiCad gives a meaning of its own.
    for name in ["A\"B", "A*", "A?", "A\\B", "${A}", "Default"] {
        let mut board = dense_board();
        board.net_classes = vec![class(name, &["VIN"])];
        add(&mut board, "odd", of_class(name), 1, clearance(0.4));
        let rules = written(&convert(&board)).1;
        assert!(!rules.contains("hasNetclass"), "{name}: {rules}");
    }
    for name in ["A (1),B", "D[0..1]", "+3V3/é"] {
        let mut board = dense_board();
        board.net_classes = vec![class(name, &["VIN"])];
        add(&mut board, "odd", of_class(name), 1, clearance(0.4));
        let rules = written(&convert(&board)).1;
        let condition = format!("A.hasNetclass('{name}')");
        assert!(rules.contains(&condition), "{name}: {rules}");
    }
}

/// KiCad compares net names without their case.
#[test]
fn a_net_rule_is_left_out_when_another_net_differs_only_by_case() {
    let mut board = dense_board();
    board.net_classes.push(class("LOWER", &["scl"]));
    add(&mut board, "scl", of_net("SCL"), 1, clearance(0.4));
    let rules = written(&convert(&board)).1;
    assert!(!rules.contains("NetName"), "{rules}");
}

#[test]
fn many_rules_for_a_large_class_stay_quick() {
    let mut board = dense_board();
    let names: Vec<String> = (0..5_000).map(|i| format!("N{i}")).collect();
    let nets: Vec<&str> = names.iter().map(String::as_str).collect();
    board.net_classes = vec![class("BIG", &nets)];
    for _ in 0..5_000 {
        add(&mut board, "many", of_class("BIG"), 1, clearance(0.4));
    }
    let doc = convert(&board);
    assert_eq!(carried(&doc), ["many"]);
    let count = (doc.boards["board"].rules.values())
        .filter(|r| matches!(r.constraint, Constraint::Clearance { .. }))
        .filter(|r| r.scope != [Selector::All])
        .count();
    assert_eq!(count, 1);
}

/// A board of `pour-clearances`, from its README.txt.
fn pour_clearances(name: &str) -> Board {
    altium_board(&format!("pour-clearances-{name}.PcbDoc"))
}

fn altium_board(name: &str) -> Board {
    let boards = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    let file = boards.join(name);
    altium_pcbdoc::Altium
        .read(&std::fs::read(file).unwrap())
        .unwrap()
        .board
}

fn zones(board: &Board) -> (usize, Vec<String>) {
    let doc = convert(board);
    let encoded = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(encoded.bytes).unwrap();
    let fixed = (encoded.notes.iter())
        .filter(|n| {
            n.message
                .starts_with("This zone becomes fixed copper shapes")
        })
        .map(|n| n.message.clone())
        .collect();
    (text.matches("(connect_pads").count(), fixed)
}

#[test]
fn only_the_first_clearance_rule_for_every_object_is_carried() {
    // README.txt: 0.2 for every object comes before 0.3.
    let doc = convert(&pour_clearances("c"));
    let whole: Vec<_> = (doc.boards["board"].rules.values())
        .filter(|r| r.scope == [Selector::All])
        .filter_map(|r| match r.constraint {
            Constraint::Clearance { min } => Some(min),
            _ => None,
        })
        .collect();
    let [min] = whole[..] else {
        panic!("{whole:?}");
    };
    assert!((min - 0.2).abs() <= 0.001, "{min}");
    let ranked = "Some design rules are omitted: a rule of the same kind, for every object";
    assert_eq!(noted(&doc, ranked).len(), 1);
}

#[test]
fn a_zone_stays_as_saved_when_kicad_cannot_have_a_clearance_rule_it_follows() {
    let board = pour_clearances("c");
    assert_eq!(zones(&board), (2, Vec::new()));
    // KiCad would take the star for any text, so the rule for this net is left out, and so is the
    // one below it for the class with that net. Each pour keeps another distance than one of them.
    let mut renamed = board.clone();
    let star = "HV*".to_string();
    for rule in &mut renamed.design_rules {
        if rule.target == Some(of_net("HV")) {
            rule.target = Some(RuleTarget::Net(star.clone()));
        }
    }
    for class in &mut renamed.net_classes {
        if class.nets.remove("HV") {
            class.nets.insert(star.clone());
        }
    }
    let (kept, fixed) = zones(&renamed);
    assert_eq!((kept, fixed.len()), (0, 1), "{fixed:?}");
    assert!(fixed[0].contains("a clearance rule for one net or net class is left out"));
}

#[test]
fn a_pour_cutout_becomes_a_kicad_rule_area_without_fill() {
    // README.txt, pour-cutouts: five pours, and five cutouts, one of them on every copper layer.
    let doc = convert(&altium_board("pour-cutouts.PcbDoc"));
    let encoded = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(encoded.bytes).unwrap();
    assert_eq!(text.matches("(connect_pads").count(), 5);
    let areas: Vec<_> = (text.lines())
        .filter(|line| line.contains("(keepout"))
        .collect();
    assert_eq!(areas.len(), 5);
    let rules = "(tracks allowed) (vias allowed) (pads allowed) (copperpour not_allowed) \
                 (footprints allowed)";
    assert!(areas.iter().all(|area| area.contains(rules)), "{areas:?}");
    let on = |layers: &str| areas.iter().filter(|area| area.contains(layers)).count();
    assert_eq!(on(r#"(layers "F.Cu" "In1.Cu" "In2.Cu" "B.Cu")"#), 1);
    assert_eq!(on(r#"(layer "F.Cu")"#), 2);
    assert_eq!(on(r#"(layer "In1.Cu")"#), 1);
    assert_eq!(on(r#"(layer "B.Cu")"#), 1);
}
