use board_model::InputFormat;
use eagle_brd::Eagle;

#[allow(clippy::unwrap_used)]
#[test]
fn classes_carry_width_drill_clearance_and_members() {
    // Class values below are the ones written in this inline file.
    let xml = r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><plain><rectangle x1="0" y1="0" x2="2" y2="3" layer="20"/></plain><classes><class number="0" name="default" width="0" drill="0"/><class number="1" name="power" width="0.5" drill="0.3"><clearance class="1" value="0.25"/><clearance class="0" value="0.4"/></class></classes><signals><signal name="GND" class="1"/><signal name="VCC" class="1"/><signal name="SIG" class="0"/><signal name="NC"/></signals></board></drawing></eagle>"#;
    let out = Eagle.read(xml.as_bytes()).unwrap();
    let c = &out.board.net_classes;
    assert_eq!(c.len(), 2);
    assert_eq!(c[0].name, "default");
    assert_eq!(c[0].nets, ["SIG", "NC"]);
    assert_eq!(c[0].clearance, None);
    assert_eq!(c[1].name, "power");
    assert_eq!(c[1].nets, ["GND", "VCC"]);
    assert!((c[1].track_width.unwrap() - 0.5).abs() < 0.001);
    assert!((c[1].via_drill.unwrap() - 0.3).abs() < 0.001);
    assert!((c[1].clearance.unwrap() - 0.25).abs() < 0.001);
    let note = "1 cross-class clearance elements not read";
    assert!(out.notes.iter().any(|n| n.message.contains(note)));
}

#[allow(clippy::unwrap_used)]
#[test]
fn fusion_board_default_class_is_read() {
    // f02-track-via.brd (line 98) writes: class 0 "default", width 0, drill 0; its one
    // signal SIG has no class attribute, so it belongs to class 0.
    let bytes = include_bytes!("boards/fusion/f02-track-via/f02-track-via.brd");
    let out = Eagle.read(bytes).unwrap();
    let c = &out.board.net_classes;
    assert_eq!(c.len(), 1);
    assert_eq!(c[0].name, "default");
    assert!(c[0].track_width.unwrap().abs() < 0.001);
    assert_eq!(c[0].nets, ["SIG"]);
}
