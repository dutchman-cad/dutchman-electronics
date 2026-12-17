use ipc2581::Ipc2581;

fn messages(xml: &str) -> Vec<String> {
    Ipc2581
        .read(xml.as_bytes())
        .unwrap()
        .notes
        .into_iter()
        .map(|n| n.message)
        .collect()
}

#[test]
fn bom_characteristics_and_vendor_entries_are_counted() {
    let base = include_str!("boards/k10-one-resistor.xml");
    assert!(!messages(base)
        .iter()
        .any(|m| m.contains("BOM characteristics") || m.contains("vendor list")));

    // Values below are ones we wrote into the export for this test.
    let edited = base
        .replace(
            r#"<Textual definitionSource="KICAD" textualCharacteristicName="Value""#,
            r#"<Textual definitionSource="KICAD" textualCharacteristicName="MPN" textualCharacteristicValue="RC0603-10K"/>
        <Textual definitionSource="KICAD" textualCharacteristicName="Value""#,
        )
        .replace(
            r#"<AvlItem OEMDesignNumber="test_R_0603_10k"/>"#,
            r#"<AvlItem OEMDesignNumber="test_R_0603_10k"><AvlVmpn qualified="true" chosen="true"><AvlMpn name="RC0603-10K"/></AvlVmpn></AvlItem>"#,
        );
    assert_ne!(edited, base);
    let notes = messages(&edited);
    assert!(
        notes
            .iter()
            .any(|m| m.contains("BOM characteristics with text") && m.ends_with("MPN (1)")),
        "{notes:?}"
    );
    assert!(
        notes
            .iter()
            .any(|m| m.starts_with("2 approved vendor list")),
        "{notes:?}"
    );
    let out = Ipc2581.read(edited.as_bytes()).unwrap();
    assert_eq!(out.board.components[0].comment, "10k");
}
