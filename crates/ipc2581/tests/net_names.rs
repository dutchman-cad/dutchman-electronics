//! Compare only our CC0 exports and their recorded source boards.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]
use board_model::{Board, CopperItem, InputFormat, Point, Segment};
use ipc2581::Ipc2581;
use kicad_pcb::KiCad;
use std::{collections::BTreeMap, path::Path};

type Key = (Option<String>, &'static str);

fn points(item: &CopperItem) -> (&'static str, Vec<Point>) {
    match item {
        CopperItem::Track { from, .. } => ("track", vec![*from]),
        CopperItem::TrackArc { center, .. } => ("arc", vec![*center]),
        CopperItem::Via { at, .. } => ("via", vec![*at]),
        CopperItem::Pad { at, .. } | CopperItem::PolygonPad { at, .. } => ("pad", vec![*at]),
        CopperItem::Region { contour, .. } => (
            "region",
            contour
                .segments
                .iter()
                .filter_map(|s| match s {
                    Segment::Line { from, .. } => Some(*from),
                    Segment::Arc { .. } => None,
                })
                .collect(),
        ),
    }
}

fn near(a: Point, b: Point) -> bool {
    (a.x - b.x).hypot(a.y - b.y) <= 0.001
}

fn inventory(board: &Board) -> BTreeMap<Key, Vec<Vec<Point>>> {
    let mut result = BTreeMap::<Key, Vec<Vec<Point>>>::new();
    for item in &board.copper {
        let (kind, positions) = points(item);
        let entries = result
            .entry((item.net().map(str::to_owned), kind))
            .or_default();
        // Our exports store through-hole pad faces separately; the neutral
        // KiCad model stores both faces on one pad. Count each pad center once.
        if kind == "pad" && entries.iter().any(|old| near(old[0], positions[0])) {
            continue;
        }
        entries.push(positions);
    }
    result
}

#[test]
fn every_export_preserves_source_net_names_counts_and_positions() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixtures = root.join("tests/boards");
    let mut checked = 0;
    for entry in std::fs::read_dir(&fixtures).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|s| s.to_str()) != Some("xml") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let source = if stem == "k10-model-placements-library" {
            fixtures.join("sources").join(format!("{stem}.kicad_pcb"))
        } else {
            root.join("../kicad-pcb/tests/boards")
                .join(format!("{stem}.kicad_pcb"))
        };
        let xml = std::fs::read(&path).unwrap();
        let actual = inventory(&Ipc2581.read(&xml).unwrap().board);
        let expected = inventory(&KiCad.read(&std::fs::read(source).unwrap()).unwrap().board);
        let counts = |items: &BTreeMap<Key, Vec<Vec<Point>>>| {
            items
                .iter()
                .map(|(k, v)| (k.clone(), v.len()))
                .collect::<BTreeMap<_, _>>()
        };
        assert_eq!(counts(&actual), counts(&expected), "{stem}");
        for (key, positions) in &actual {
            for position in positions {
                // Filled contours may start at different vertices in each file.
                assert!(
                    expected[key].iter().any(|other| {
                        position.iter().any(|a| other.iter().any(|b| near(*a, *b)))
                    }),
                    "{stem}: {key:?} at {position:?}"
                );
            }
        }
        // Net strings are taken from Set attributes in our exports. Check exact
        // spelling independently of the KiCad reader, including XML unescaping.
        let mut reader = quick_xml::Reader::from_reader(xml.as_slice());
        let mut names = std::collections::BTreeSet::new();
        loop {
            match reader.read_event().unwrap() {
                quick_xml::events::Event::Start(e) | quick_xml::events::Event::Empty(e)
                    if e.name().as_ref() == b"Set" =>
                {
                    for attr in e.attributes() {
                        let attr = attr.unwrap();
                        if attr.key.as_ref() == b"net" {
                            names.insert(
                                attr.decoded_and_normalized_value(
                                    quick_xml::XmlVersion::Implicit1_0,
                                    reader.decoder(),
                                )
                                .unwrap()
                                .into_owned(),
                            );
                        }
                    }
                }
                quick_xml::events::Event::Eof => break,
                _ => (),
            }
        }
        for (net, _) in actual.keys() {
            if let Some(net) = net {
                assert!(names.contains(net), "{stem}: {net}");
            }
        }
        checked += 1;
    }
    assert_eq!(checked, 13, "every CC0 export must be compared");
}
