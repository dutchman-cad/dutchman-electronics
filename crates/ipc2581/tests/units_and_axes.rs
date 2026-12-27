use board_model::InputFormat;

#[test]
fn file_units_arrive_as_millimeters_and_ccw_degrees() {
    // k10-model-placements.README.txt refers to the KiCad README: U4 (38, 25), 90 degrees.
    // The export stores page coordinates (138, -125) in MILLIMETER, with Y up.
    let board = ipc2581::Ipc2581
        .read(include_bytes!("boards/k10-model-placements.xml"))
        .unwrap()
        .board;
    let part = board
        .components
        .iter()
        .find(|c| c.designator == "U4")
        .unwrap();
    for (actual, expected) in [
        (part.at.x, 138.0),
        (part.at.y, -125.0),
        (part.rotation_deg, 90.0),
    ] {
        assert!((actual - expected).abs() <= 0.001, "{actual} != {expected}");
    }
}

/// The export and its source are one board, so each part must have one place and one turn, on both sides.
#[test]
fn parts_stand_as_on_the_source_board() {
    let source = kicad_pcb::KiCad
        .read(include_bytes!("twins/k10-drawings.kicad_pcb"))
        .unwrap()
        .board;
    let turns = [
        ("R1", board_model::Side::Top, 0.0),
        ("R2", board_model::Side::Top, 30.0),
        ("R3", board_model::Side::Bottom, 0.0),
        ("R4", board_model::Side::Bottom, 30.0),
        ("R5", board_model::Side::Bottom, 90.0),
    ];
    for xml in [
        include_str!("twins/k10-drawings.C.mm.xml"),
        include_str!("twins/k10-drawings.C.in.xml"),
    ] {
        let board = ipc2581::Ipc2581.read(xml.as_bytes()).unwrap().board;
        for (name, side, turn) in turns {
            let find = |b: &board_model::Board| {
                b.components
                    .iter()
                    .find(|c| c.designator == name)
                    .unwrap()
                    .clone()
            };
            let (ours, theirs) = (find(&board), find(&source));
            assert_eq!((ours.side, theirs.side), (side, side), "{name}");
            for (a, b) in [
                (ours.at.x, theirs.at.x),
                (ours.at.y, theirs.at.y),
                (ours.rotation_deg, turn),
                (ours.rotation_deg, theirs.rotation_deg),
            ] {
                assert!((a - b).abs() <= 0.001, "{name}: {a} != {b}");
            }
        }
    }
}
