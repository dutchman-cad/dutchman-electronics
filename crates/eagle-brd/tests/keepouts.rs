//! Keepout and restrict layers (39 to 43): the neutral model has no place for them, so each is
//! counted in a note that says what it forbids. The XML is this test's own; no board is involved.
use board_model::{InputFormat, Severity};
use eagle_brd::Eagle;

#[test]
fn restrict_layers_are_counted_with_what_they_forbid() {
    let xml = r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/><layer number="41" name="tRestrict" active="yes"/><layer number="42" name="bRestrict" active="yes"/><layer number="43" name="vRestrict" active="yes"/></layers><board><plain><wire x1="0" y1="0" x2="20" y2="0" width="0" layer="20"/><wire x1="20" y1="0" x2="20" y2="10" width="0" layer="20"/><wire x1="20" y1="10" x2="0" y2="10" width="0" layer="20"/><wire x1="0" y1="10" x2="0" y2="0" width="0" layer="20"/><rectangle x1="2" y1="2" x2="4" y2="4" layer="41"/><rectangle x1="5" y1="2" x2="6" y2="4" layer="41"/><rectangle x1="2" y1="6" x2="4" y2="8" layer="42"/><polygon width="0" layer="43"><vertex x="8" y="2"/><vertex x="10" y="2"/><vertex x="8" y="4"/></polygon><rectangle x1="12" y1="2" x2="14" y2="4" layer="39"/></plain></board></drawing></eagle>"#;
    let out = Eagle.read(xml.as_bytes()).unwrap();
    let dropped: Vec<&str> = out
        .notes
        .iter()
        .filter(|n| n.severity == Severity::Dropped)
        .map(|n| n.message.as_str())
        .collect();
    let has = |start: &str| dropped.iter().any(|m| m.starts_with(start));
    assert!(has(
        "2 rectangle on layer 41 (tRestrict: restrict, no routing on the top)"
    ));
    assert!(has(
        "1 rectangle on layer 42 (bRestrict: restrict, no routing on the bottom)"
    ));
    assert!(has("1 polygon on layer 43 (vRestrict: restrict, no vias)"));
    assert!(has(
        "1 rectangle on layer 39 (tKeepout: keepout, no components on the top)"
    ));
    // The restricts are not copper.
    assert!(out.board.copper.is_empty());
}
