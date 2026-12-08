use board_model::{Detection, InputFormat, LayerKind, Segment};
use ipc2581::Ipc2581;
#[test]
fn exports() {
    for entry in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/boards")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|s| s == "xml") {
            let bytes = std::fs::read(&path).unwrap();
            assert_eq!(Ipc2581.detect(&bytes, None), Detection::Yes);
            let result = Ipc2581.read(&bytes).unwrap();
            assert!((result.board.thickness.unwrap() - 1.6).abs() < 0.001);
            let mut notes = std::collections::BTreeSet::new();
            assert!(result.notes.iter().all(|n| notes.insert(&n.message)));
        }
    }
}
#[test]
fn measured_shapes_and_stack() {
    let f = Ipc2581
        .read(include_bytes!("boards/k10-outline-shapes.xml"))
        .unwrap()
        .board;
    assert_eq!(f.outline.outer.segments.len(), 5);
    assert_eq!(f.outline.cutouts.len(), 3);
    assert!(f.outline.outer.segments.iter().any(|s|matches!(s,Segment::Arc{radius,center,..} if (*radius-4.0).abs()<0.001 && (center.x-146.0).abs()<0.001 && (center.y+104.0).abs()<0.001)));
    assert!(f.outline.cutouts.iter().any(
        |c| matches!(c.segments.first(),Some(Segment::Arc{radius,..}) if (*radius-1.5).abs()<0.001)
    ));
    let b = Ipc2581
        .read(include_bytes!("boards/k10-four-layer-stackup.xml"))
        .unwrap()
        .board;
    let expected = [0.01, 0.035, 0.2, 0.0175, 1.075, 0.0175, 0.2, 0.035, 0.01];
    assert_eq!(b.layers.len(), expected.len());
    for (l, t) in b.layers.iter().zip(expected) {
        assert!((l.position.unwrap().thickness - t).abs() < 0.001);
    }
    assert_eq!(
        b.layers
            .iter()
            .filter(|l| l.kind == LayerKind::Copper)
            .count(),
        4
    );
}
#[test]
fn rejects_hostile_input() {
    for xml in [
        "<unrelated/>",
        "<!DOCTYPE IPC-2581><IPC-2581/>",
        "<IPC-2581 revision='C' xmlns='http://webstds.ipc.org/2581'>&evil;</IPC-2581>",
        "<IPC-2581 revision='C' xmlns='http://webstds.ipc.org/2581'><x></IPC-2581>",
    ] {
        assert!(Ipc2581.read(xml.as_bytes()).is_err());
    }
    let bytes = include_bytes!("boards/k10-empty-outline.xml");
    assert!(Ipc2581.read(&bytes[..bytes.len() - 20]).is_err());
    assert_eq!(Ipc2581.detect(b"<other/>", Some("xml")), Detection::No);
}
#[test]
fn limits_and_revision() {
    let base = String::from_utf8(include_bytes!("boards/k10-empty-outline.xml").to_vec()).unwrap();
    for value in ["NaN", "inf", "100001"] {
        assert!(Ipc2581
            .read(base.replace("150.0", value).as_bytes())
            .is_err());
    }
    let revision = base.replace("revision=\"C\"", "revision=\"B\"");
    assert!(Ipc2581
        .read(revision.as_bytes())
        .unwrap_err()
        .to_string()
        .contains('B'));
    let deep = base.replace("<Profile>", &format!("<Profile>{}", "<a>".repeat(64)));
    assert!(Ipc2581.read(deep.as_bytes()).is_err());
    let attributes = (0..65).map(|i| format!(" a{i}='v'")).collect::<String>();
    assert!(Ipc2581
        .read(
            base.replace("<Datum ", &format!("<Datum {attributes} "))
                .as_bytes()
        )
        .is_err());
    assert!(Ipc2581
        .read(
            base.replace(
                "<Profile>",
                &format!("<Profile><!--{}-->", "x".repeat(1_048_577))
            )
            .as_bytes()
        )
        .is_err());
}
