use board_model::InputFormat;

#[test]
fn file_units_arrive_as_millimeters_and_ccw_degrees() {
    // tests/boards/README.txt: millimeters, Y up; C1 (-20, 0), turned 90 degrees.
    let board = tscircuit_json::CircuitJson
        .read(include_bytes!("boards/components.circuit.json"))
        .unwrap()
        .board;
    let part = board
        .components
        .iter()
        .find(|c| c.designator == "C1")
        .unwrap();
    for (actual, expected) in [
        (part.at.x, -20.0),
        (part.at.y, 0.0),
        (part.rotation_deg, 90.0),
    ] {
        assert!((actual - expected).abs() <= 0.001, "{actual} != {expected}");
    }
    // The same README places R1 at (-20, 10), which also checks the Y sign.
    let r1 = board
        .components
        .iter()
        .find(|c| c.designator == "R1")
        .unwrap();
    assert!((r1.at.x + 20.0).abs() <= 0.001);
    assert!((r1.at.y - 10.0).abs() <= 0.001);
}
