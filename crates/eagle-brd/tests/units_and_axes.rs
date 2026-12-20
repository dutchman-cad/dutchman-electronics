use board_model::InputFormat;

#[test]
fn file_units_arrive_as_millimeters_and_ccw_degrees() {
    // f05-bottom-rotated/README.txt: millimeters; R4 (12, 16), 90 degrees, bottom.
    let board = eagle_brd::Eagle
        .read(include_bytes!(
            "boards/fusion/f05-bottom-rotated/f05-bottom-rotated.brd"
        ))
        .unwrap()
        .board;
    let part = board
        .components
        .iter()
        .find(|c| c.designator == "R4")
        .unwrap();
    for (actual, expected) in [
        (part.at.x, 12.0),
        (part.at.y, 16.0),
        (part.rotation_deg, 90.0),
    ] {
        assert!((actual - expected).abs() <= 0.001, "{actual} != {expected}");
    }
}
