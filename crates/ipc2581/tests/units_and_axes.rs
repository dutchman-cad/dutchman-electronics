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
