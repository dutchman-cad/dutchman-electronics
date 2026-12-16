#![cfg(feature = "eagle")]
//! The command reads a public Eagle board into a package (boards from fixtures/eagle/fetch.sh).
#[test]
fn eagle_package() {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping Eagle CLI: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    for row in include_str!("../../../fixtures/eagle/boards.tsv")
        .lines()
        .skip(1)
    {
        let name = row.split('\t').next().unwrap();
        let input = std::path::Path::new(&dir).join(format!("{name}.brd"));
        if !input.is_file() {
            eprintln!("Skipping missing {}", input.display());
            continue;
        }
        let out = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../.lane")
            .join(format!("eagle-cli-package-{name}-{}", std::process::id()));
        let result = std::process::Command::new(env!("CARGO_BIN_EXE_dutchman-electronics"))
            .arg("read")
            .arg(input)
            .arg("--out")
            .arg(&out)
            .arg("--json")
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        let reply: serde_json::Value = serde_json::from_slice(&result.stdout).unwrap();
        assert!(reply.to_string().contains("missing_models"), "{reply}");
        // A pour left out over a limit or a geometry failure has a note with its reason.
        let lost: Vec<_> = reply["notes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|n| n["message"].as_str())
            .filter(|m| m.starts_with("Polygon net ") && m.contains(" omitted: "))
            .collect();
        assert!(lost.is_empty(), "{name}: {lost:?}");
        assert!(std::fs::read_dir(&out).unwrap().next().is_some());
        std::fs::remove_dir_all(&out).unwrap();
    }
}

#[test]
fn eagle_standard_body_from_placed_pads() {
    use board_model::InputFormat;
    let xml = r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/></layers><board><libraries><library name="L"><packages><package name="R0603"><smd name="1" x="-0.8" y="0" dx="0.8" dy="0.8" layer="1"/><smd name="2" x="0.8" y="0" dx="0.8" dy="0.8" layer="1"/></package></packages></library></libraries><elements><element name="R1" library="L" package="R0603" x="0" y="0"/></elements></board></drawing></eagle>"#;
    let out = eagle_brd::Eagle.read(xml.as_bytes()).unwrap();
    let recognizer = dutchman_electronics::standard::Recognizer::new(&out.board);
    assert!(recognizer.recognize(&out.board.components[0]).is_some());
}
