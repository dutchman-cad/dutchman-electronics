#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]
use board_model::{DrawnAs, InputFormat, LayerCounts, LayerMap};
use ipc2581::Ipc2581;
use quick_xml::{events::Event, Reader};

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(format!(
        "{}/tests/boards/{name}.xml",
        env!("CARGO_MANIFEST_DIR")
    ))
    .unwrap()
}

#[test]
fn every_export_lists_every_declared_and_referenced_layer() {
    for entry in std::fs::read_dir(format!("{}/tests/boards", env!("CARGO_MANIFEST_DIR"))).unwrap()
    {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "xml") {
            continue;
        }
        let bytes = std::fs::read(path).unwrap();
        let listing = Ipc2581.layers(&bytes).unwrap();
        let mut r = Reader::from_reader(bytes.as_slice());
        let mut declared = 0;
        loop {
            match r.read_event().unwrap() {
                Event::Start(e) | Event::Empty(e) => {
                    if e.name().as_ref() == b"Layer" {
                        declared += 1;
                    }
                    for a in e.attributes() {
                        let a = a.unwrap();
                        if a.key.as_ref() == b"layerRef" {
                            let name = std::str::from_utf8(&a.value).unwrap();
                            assert!(listing.iter().any(|l| l.name == name), "{name}");
                        }
                    }
                }
                Event::Eof => break,
                _ => (),
            }
        }
        assert_eq!(listing.len(), declared);
    }
}

#[test]
fn four_layer_stack_and_empty_counts() {
    let rows = Ipc2581.layers(&fixture("k10-four-layer-stackup")).unwrap();
    let copper: Vec<_> = rows
        .iter()
        .filter(|r| matches!(r.drawn_as, DrawnAs::Copper(_)))
        .collect();
    for (i, name) in ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"].iter().enumerate() {
        assert_eq!(copper[i].name, *name);
        assert_eq!(copper[i].drawn_as, DrawnAs::Copper(Some(i + 1)));
        assert_eq!(copper[i].counts, LayerCounts::default());
    }
    for name in [
        "F.Mask",
        "B.Mask",
        "F.Silkscreen",
        "B.Silkscreen",
        "F.Paste",
        "B.Paste",
        "Edge.Cuts",
    ] {
        assert!(rows.iter().any(|r| r.name == name));
    }
    assert_eq!(
        rows.iter()
            .find(|r| r.name == "Edge.Cuts")
            .unwrap()
            .counts
            .lines,
        4
    );
}

#[test]
fn read_and_listing_share_counts_and_unsupported_mapping_is_refused() {
    for name in [
        "k10-one-track-arc-via",
        "k10-one-resistor",
        "k10-silkscreen",
    ] {
        let bytes = fixture(name);
        let board = Ipc2581.read(&bytes).unwrap().board;
        let rows = Ipc2581.layers(&bytes).unwrap();
        for l in board.layers {
            assert_eq!(
                l.counts,
                Some(rows.iter().find(|r| r.name == l.name).unwrap().counts)
            );
        }
    }
    let bytes = fixture("k10-four-layer-stackup");
    let xml = String::from_utf8(bytes).unwrap().replace(
        "layerFunction=\"SOLDERPASTE\"",
        "layerFunction=\"UNMEASURED\"",
    );
    let rows = Ipc2581.layers(xml.as_bytes()).unwrap();
    let unknown = rows
        .iter()
        .find(|r| r.kind.as_deref() == Some("UNMEASURED"))
        .unwrap();
    assert_eq!(unknown.drawn_as, DrawnAs::LeftOut);
    assert!(unknown.role_source.as_ref().unwrap().contains("not drawn"));
    let mapping = LayerMap(vec![("F.Cu".into(), "silkscreen-top".into())]);
    assert!(Ipc2581
        .read_mapped(xml.as_bytes(), &mapping)
        .unwrap_err()
        .to_string()
        .contains("layer mapping"));
}

#[test]
fn track_arc_and_via_counts_match_read_geometry() {
    let bytes = fixture("k10-one-track-arc-via");
    let rows = Ipc2581.layers(&bytes).unwrap();
    let top = rows.iter().find(|r| r.name == "F.Cu").unwrap();
    assert_eq!(top.counts.lines, 1);
    assert_eq!(top.counts.arcs, 1);
    assert_eq!(top.counts.vias, 1);
    let out = Ipc2581.read(&bytes).unwrap();
    assert_eq!(
        out.board
            .layers
            .iter()
            .find(|l| l.name == "F.Cu")
            .unwrap()
            .counts,
        Some(top.counts)
    );
}

#[test]
fn mapped_courtyard_retains_export_graphics() {
    let bytes = String::from_utf8(fixture("k10-silkscreen"))
        .unwrap()
        .replace("F.Silkscreen", "User.Artwork")
        .replace("layerFunction=\"SILKSCREEN\"", "layerFunction=\"DOCUMENT\"");
    let bytes = bytes.as_bytes();
    let original = Ipc2581.read(&fixture("k10-silkscreen")).unwrap();
    for role in ["courtyard", "courtyard-top", "courtyard-bottom"] {
        let mapping = LayerMap::parse(&format!("User.Artwork={role}")).unwrap();
        let out = Ipc2581.read_mapped(bytes, &mapping).unwrap();
        let index = out
            .board
            .layers
            .iter()
            .position(|l| l.name == "User.Artwork")
            .unwrap();
        assert_eq!(
            out.board.layers[index].purpose,
            Some(board_model::LayerPurpose::Courtyard)
        );
        // F9's README geometry is unchanged when we assign a purpose to its artwork.
        assert_eq!(out.board.graphics, original.board.graphics);
        assert!(!out.board.graphics.is_empty());
        assert!(out.notes.iter().any(|n| n.message.contains("mapping")));
    }
}
