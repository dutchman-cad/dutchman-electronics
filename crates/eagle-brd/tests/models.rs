use board_model::{InputFormat, Severity};
use eagle_brd::Eagle;

#[test]
fn cloud_links_are_counted_without_models() {
    for (records, links, expected) in [
        (
            r#"<package3d name="P" urn="urn:adsk.eagle:package:39289/1" type="box" locally_modified="yes"><packageinstances><packageinstance name="P"/></packageinstances></package3d>"#,
            vec!["urn:adsk.eagle:package:39289/1"; 2],
            vec![
                "2 parts link cloud-only 3D package identifiers: no model file or dimensions held in the board; no body fetched or resolved",
            ],
        ),
        (
            "",
            vec!["missing"; 2],
            vec!["2 parts reference 3D packages not saved in the board; no body available"],
        ),
        (
            r#"<package3d name="P" urn="unused" type="box"/>"#,
            vec![],
            vec!["1 saved 3D package records are unused; no body available"],
        ),
        ("", vec![], vec![]),
    ] {
        let elements: String = links.iter().enumerate().map(|(i, urn)| format!(r#"<element name="U{i}" library="L" package="P" x="0" y="0" package3d_urn="{urn}"/>"#)).collect();
        let xml = format!(
            r#"<eagle version="9"><drawing><board><libraries><library name="L"><packages><package name="P"/></packages><packages3d>{records}</packages3d></library></libraries><elements>{elements}</elements></board></drawing></eagle>"#
        );
        let out = Eagle.read(xml.as_bytes()).unwrap();
        assert!(out.models.is_empty());
        assert!(
            out.board
                .components
                .iter()
                .all(|p| p.models.is_empty() && !p.models_hidden)
        );
        let notes: Vec<_> = out
            .notes
            .iter()
            .filter(|n| n.message.contains("3D"))
            .collect();
        assert_eq!(
            notes.iter().map(|n| n.message.as_str()).collect::<Vec<_>>(),
            expected
        );
        assert!(notes.iter().all(|n| n.severity == Severity::Dropped));
        assert!(
            !out.notes
                .iter()
                .any(|n| n.message.contains("package3d_urn"))
        );
    }
}

#[test]
fn public_cloud_links() {
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping public 3D links: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    for row in include_str!("../../../fixtures/eagle/boards.tsv")
        .lines()
        .skip(1)
    {
        let name = row.split('\t').next().unwrap();
        let path = std::path::Path::new(&dir).join(format!("{name}.brd"));
        let Ok(bytes) = std::fs::read(&path) else {
            eprintln!("Skipping missing {}", path.display());
            continue;
        };
        let out = Eagle.read(&bytes).unwrap();
        assert!(out.models.is_empty());
        assert!(out.board.components.iter().all(|p| p.models.is_empty()));
        let notes: Vec<_> = out
            .notes
            .iter()
            .filter(|n| n.message.contains("3D package"))
            .collect();
        assert_eq!(
            notes.len(),
            usize::from(name == "Lipo_Fuel_Gauge"),
            "{name}"
        );
        if name == "Lipo_Fuel_Gauge" {
            assert!(out.board.components.iter().any(|p| p.designator == "I2C"));
            assert_eq!(
                notes[0].message,
                "1 parts link cloud-only 3D package identifiers: no model file or dimensions held in the board; no body fetched or resolved"
            );
        }
        let unique: std::collections::BTreeSet<_> = out.notes.iter().map(|n| &n.message).collect();
        assert_eq!(unique.len(), out.notes.len(), "{name}");
    }
}
