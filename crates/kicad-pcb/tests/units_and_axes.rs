use board_model::InputFormat;

#[test]
fn file_units_arrive_as_millimeters_and_ccw_degrees() {
    // model-placements.README.txt: mm, page offset (100, 100), Y down; U4 (38, 25), 90 degrees.
    let board = kicad_pcb::KiCad
        .read(include_bytes!("boards/model-placements.kicad_pcb"))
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
