//! Checks the comparison that the round trip tests use for what the shared checks leave out: it
//! has to report each silent loss, and to accept what a note names or what is no loss. Every
//! board here is made up.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
#![cfg(all(feature = "kicad", feature = "tscircuit"))]
use board_model::{
    Board, Contour, ItemGroup, Layer, LayerKind, MarkedItem, Placement, Point, Pour, PourFill,
    Segment, Side, Stratum, StratumKind,
};
use dutchman_board_core::{Note, Stage};
use std::collections::{BTreeMap, BTreeSet};

#[allow(dead_code)]
#[path = "support/neutral_round_trip.rs"]
mod neutral_round_trip;
use neutral_round_trip::Target;
#[path = "support/board_difference.rs"]
mod board_difference;
use board_difference::{unexplained, with_the_names_of};

fn square(left: f64, side: f64) -> Contour {
    let corners = [(0.0, 0.0), (side, 0.0), (side, side), (0.0, side)];
    let at = |i: usize| {
        let (x, y) = corners[i % 4];
        Point { x: left + x, y }
    };
    let line = |i: usize| Segment::Line {
        from: at(i),
        to: at(i + 1),
    };
    Contour {
        segments: (0..4).map(line).collect(),
    }
}

fn part(designator: &str, x: f64, fields: &[(&str, &str)]) -> Placement {
    let field = |(name, value): &(&str, &str)| (name.to_string(), value.to_string());
    Placement {
        designator: designator.into(),
        footprint: "MADE-UP".into(),
        at: Point { x, y: 4.0 },
        rotation_deg: 0.0,
        side: Side::Top,
        models: Vec::new(),
        models_hidden: false,
        footprint_library: None,
        hidden_models: Vec::new(),
        source_kind: String::new(),
        comment: String::new(),
        fitted: true,
        height: None,
        properties: fields.iter().map(field).collect::<BTreeMap<_, _>>(),
    }
}

fn sheet(kind: StratumKind, layer: Option<usize>, material: Option<&str>) -> Stratum {
    Stratum {
        kind,
        name: "made up".into(),
        thickness: 0.05,
        layer,
        material: material.map(String::from),
        dielectric_type: None,
        dielectric_constant: None,
        loss_tangent: None,
        finish: None,
        color: None,
        locked: false,
    }
}

/// A square board with two parts, a zone, a locked part, and a group.
fn board() -> Board {
    let mut board = Board {
        layers: vec![Layer {
            name: "top".into(),
            kind: LayerKind::Copper,
            side: Some(Side::Top),
            position: None,
            purpose: None,
            pair: None,
            counts: None,
        }],
        components: vec![
            part("R1", 3.0, &[("Tolerance", "7 %")]),
            part("R2", 9.0, &[]),
        ],
        pours: vec![Pour {
            outline: square(1.0, 8.0),
            layers: BTreeSet::from([0]),
            net: Some("GND".into()),
            fill: PourFill::Solid,
            copper: Vec::new(),
            clearance: Some(0.23),
            thermal: None,
            min_width: Some(0.17),
            islands: None,
            priority: None,
        }],
        ..Board::default()
    };
    board.outline.outer = square(0.0, 20.0);
    board.marks.locked.insert(MarkedItem::Part(0));
    board.marks.groups.push(ItemGroup {
        name: "pair".into(),
        members: BTreeSet::from([MarkedItem::Part(0), MarkedItem::Part(1)]),
        ..ItemGroup::default()
    });
    board
}

/// The kinds of what differs without a note.
fn differs(from: &Board, to: &Board, notes: &[Note]) -> Vec<String> {
    let found = unexplained(from, to, notes, &[]);
    let kind = |text: &String| text.split(':').next().unwrap().to_string();
    found.iter().map(kind).collect()
}

fn note(code: &str, path: &str) -> Vec<Note> {
    vec![Note::new(code, Stage::Encode, "made up").with_path(path)]
}

const DROPPED: &str = "target.feature_dropped";
const FLATTENED: &str = "target.intent_flattened";

#[test]
fn a_board_says_the_same_as_itself_in_any_order() {
    let from = board();
    assert_eq!(differs(&from, &from, &[]), Vec::<String>::new());
    let mut to = board();
    to.components.reverse();
    to.marks.locked = BTreeSet::from([MarkedItem::Part(1)]);
    assert_eq!(differs(&from, &to, &[]), Vec::<String>::new());
    // A board without an outline is the same as itself too.
    let empty = Board::default();
    assert_eq!(differs(&empty, &empty, &[]), Vec::<String>::new());
}

/// What a loss is called, the loss, a note that explains it, and a note about another thing.
type Loss = (&'static str, fn(&mut Board), Vec<Note>, Vec<Note>);

#[test]
fn each_loss_needs_a_note_of_its_own() {
    let losses: [Loss; 5] = [
        (
            "locks",
            |b| b.marks.locked.clear(),
            note(DROPPED, "/boards/board/components/component-0/locked"),
            note(DROPPED, "/boards/board/components/component-0/value"),
        ),
        (
            "groups",
            |b| b.marks.groups.clear(),
            note(DROPPED, "/boards/board/groups/group-0"),
            note(DROPPED, "/boards/board/netclasses/class-0"),
        ),
        (
            "part fields",
            |b| b.components[0].properties.clear(),
            note(
                DROPPED,
                "/boards/board/components/component-0/properties/Tolerance",
            ),
            note(DROPPED, "/boards/board/components/component-0/height"),
        ),
        (
            "zone clearances",
            |b| b.pours[0].clearance = None,
            note(DROPPED, "/boards/board/zones/pour-0/clearance"),
            note(DROPPED, "/boards/board/zones/pour-0/min_width"),
        ),
        (
            "zone widths",
            |b| b.pours[0].min_width = Some(0.18),
            note(DROPPED, "/boards/board/zones/pour-0/min_width"),
            note(DROPPED, "/boards/board/zones/pour-0/clearance"),
        ),
    ];
    for (what, lose, own, other) in losses {
        let mut to = board();
        lose(&mut to);
        assert_eq!(differs(&board(), &to, &[]), [what]);
        assert_eq!(differs(&board(), &to, &other), [what], "{other:?}");
        assert_eq!(
            differs(&board(), &to, &own),
            Vec::<String>::new(),
            "{own:?}"
        );
    }
}

#[test]
fn a_note_about_a_whole_object_explains_all_that_it_says() {
    let mut to = board();
    to.pours.clear();
    for notes in [
        note(FLATTENED, "/boards/board/zones/pour-0"),
        note(DROPPED, "/pours"),
    ] {
        assert_eq!(
            differs(&board(), &to, &notes),
            Vec::<String>::new(),
            "{notes:?}"
        );
    }
    // A note that only changes an object does not explain the lock that went with it.
    let mut to = board();
    to.marks.locked.clear();
    let whole = "/boards/board/components/component-0";
    assert_eq!(
        differs(&board(), &to, &note(FLATTENED, whole)),
        ["locks"],
        "changed"
    );
    assert_eq!(
        differs(&board(), &to, &note(DROPPED, whole)),
        Vec::<String>::new(),
        "left out"
    );
}

#[test]
fn a_note_about_a_pad_does_not_explain_its_part() {
    let mut to = board();
    to.components[1].comment = "4k7".into();
    let pad = "/boards/board/components/component-1/pads/pad-0/net";
    assert_eq!(differs(&board(), &to, &note(DROPPED, pad)), ["parts"]);
    let value = "/boards/board/components/component-1/value";
    assert_eq!(
        differs(&board(), &to, &note(DROPPED, value)),
        Vec::<String>::new()
    );
}

#[test]
fn a_field_may_take_the_name_that_the_target_has_for_it() {
    let with = |fields: &[(&str, &str)]| {
        let mut board = board();
        board.components[0] = part("R1", 3.0, fields);
        board
    };
    let to_circuit = |from: &[(&str, &str)], to: &[(&str, &str)]| {
        differs(
            &with_the_names_of(&with(from), Target::Circuit),
            &with(to),
            &[],
        )
    };
    let to_kicad = |from: &[(&str, &str)], to: &[(&str, &str)]| {
        differs(
            &with_the_names_of(&with(from), Target::Kicad),
            &with(to),
            &[],
        )
    };
    let none = Vec::<String>::new();
    let number = "manufacturer_part_number";
    // An empty field says nothing.
    assert_eq!(to_circuit(&[("Note", "")], &[]), none);
    assert_eq!(to_circuit(&[("MPN", "X-1")], &[(number, "X-1")]), none);
    let both = [(number, ""), ("MPN", "X-1")];
    assert_eq!(to_circuit(&both, &[(number, "X-1")]), none);
    assert_eq!(
        to_circuit(&[("MPN", "X-1")], &[(number, "X-2")]),
        ["part fields"]
    );
    assert_eq!(to_circuit(&[("MPN", "X-1")], &[]), ["part fields"]);
    let sheet = "made-up.pdf";
    assert_eq!(
        to_kicad(&[("DATASHEET", sheet)], &[("Datasheet", sheet)]),
        none
    );
    // KiCad keeps the name of a part number as it is.
    assert_eq!(
        to_kicad(&[("MPN", "X-1")], &[(number, "X-1")]),
        ["part fields"]
    );
    // Two fields of nearly one name both stay.
    let two = [("DATASHEET", "a.pdf"), ("Datasheet", "b.pdf")];
    assert_eq!(to_kicad(&two, &two), none);
    assert_eq!(to_kicad(&two, &two[1..]), ["part fields"]);
}

#[test]
fn a_repeated_designator_belongs_to_the_first_part_only() {
    let mut from = board();
    from.components[1].designator = "R1".into();
    let mut to = board();
    to.components[1].designator.clear();
    assert_eq!(differs(&from, &to, &[]), Vec::<String>::new());
    to.components[0].designator.clear();
    assert!(differs(&from, &to, &[]).contains(&"parts".to_string()));
}

#[test]
fn only_a_copper_sheet_may_lose_the_word_copper() {
    let stack = |copper: Option<&str>, core: Option<&str>| {
        let mut board = board();
        board.strata = vec![
            sheet(StratumKind::Copper, Some(0), copper),
            sheet(StratumKind::Dielectric, None, core),
        ];
        board
    };
    let from = stack(Some("Copper"), Some("made-up core"));
    let kept = stack(None, Some("made-up core"));
    assert_eq!(differs(&from, &kept, &[]), Vec::<String>::new());
    let lost = stack(None, None);
    assert_eq!(differs(&from, &lost, &[]), ["stack sheets"]);
    let silver = stack(Some("silver"), Some("made-up core"));
    assert_eq!(differs(&silver, &kept, &[]), ["stack sheets"]);
}

/// KiCad gets the dimensions of a KiCad board as dimensions, so they are compared there, and
/// Circuit JSON gets only their lines and texts.
#[test]
fn dimensions_are_compared_where_the_target_has_them() {
    let bytes = include_bytes!("../../kicad-pcb/tests/boards/k10-dimension-arrows.kicad_pcb");
    for (target, drawings) in [(Target::Kicad, false), (Target::Circuit, true)] {
        let read = kicad_pcb::read_for_design(bytes, &Default::default()).unwrap();
        let there = neutral_round_trip::trip("dimensions", read, target);
        assert_eq!(there.source.dimensions.len(), 13, "{target:?}");
        assert_eq!(there.dimensions_are_drawings, drawings, "{target:?}");
        if !drawings {
            let back = there.reread().board;
            let only = ["dimensions"];
            let found = unexplained(&there.source, &back, &there.notes, &only);
            assert!(found.is_empty(), "{found:#?}");
            let mut fewer = back.clone();
            fewer.dimensions.pop();
            assert_eq!(
                unexplained(&there.source, &fewer, &there.notes, &only).len(),
                1
            );
        }
    }
}
