//! Designed pours arrive as zones whose saved fill is the copper that was a region before. The
//! numbers are those of the README.txt of our CC0 boards.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]
use board_model::{
    Board, Contour, CopperItem, InputFormat, Point, Pour, PourFill, PourIslands, Segment,
};
use dutchman_board_core::Budget;
use dutchman_board_model::{self as n, Curve, Document, FillStyle, FillValidity, NetRef};
use std::collections::BTreeSet;
use std::path::Path;

fn read(name: &str) -> Board {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../altium-pcbdoc/tests/boards");
    altium_pcbdoc::Altium
        .read(&std::fs::read(root.join(name)).unwrap())
        .unwrap()
        .board
}

fn convert(board: &Board) -> Document {
    board_neutral::convert(board, &[]).unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 0.001
}

#[test]
fn straight_spokes_stay_on_the_zone_until_kicad_writes_its_round_pads() {
    // The fixture README places a round GND pad inside each designed pour.
    let mut source = read("pour-settings.PcbDoc");
    let doc = convert(&source);
    let board = &doc.boards["board"];
    assert!(board
        .zones
        .values()
        .all(|zone| { zone.thermal.as_ref().unwrap().spoke_angle == Some(90.0) }));
    assert!(board
        .footprints
        .values()
        .flat_map(|f| f.pads.values())
        .all(|pad| {
            pad.padstack
                .thermal
                .values()
                .all(|t| t.spoke_angle.is_none())
        }));
    let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
    let text = String::from_utf8(written.bytes).unwrap();
    assert_eq!(text.matches("(thermal_bridge_angle 90)").count(), 9);
    assert!(!written
        .notes
        .iter()
        .any(|note| note.field_paths.iter().any(|path| {
            path.starts_with("/boards/board/zones/") && path.ends_with("/thermal/spoke_angle")
        })));

    for pour in &mut source.pours {
        if let Some(board_model::PourThermal::Relief { spoke_angle, .. }) = &mut pour.thermal {
            *spoke_angle = None;
        }
    }
    let unknown =
        dutchman_board_format_kicad::encode(&convert(&source), &Budget::default(), false).unwrap();
    assert_eq!(
        text.replace(" (thermal_bridge_angle 90)", ""),
        String::from_utf8(unknown.bytes).unwrap()
    );
}

/// The corners of a zone's boundary, which has only straight edges.
fn corners(zone: &n::Zone) -> Vec<(f64, f64)> {
    let [region] = zone.boundary.as_slice() else {
        panic!("{:?}", zone.boundary)
    };
    assert!(region.holes.is_empty());
    let mut corners: Vec<(f64, f64)> = region
        .outer
        .iter()
        .map(|used| match &used.curve {
            Curve::Line { start, .. } => (start.x, start.y),
            other => panic!("{other:?}"),
        })
        .collect();
    corners.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    corners
}

/// The zones of a board hold exactly the areas that were copper regions without the pours, on the
/// same layers and nets, and no other copper region changes.
fn assert_same_copper(source: &Board) {
    let mut plain = source.clone();
    plain.pours.clear();
    let plain = convert(&plain);
    let mut expected = plain.boards["board"].copper_regions.clone();
    let doc = convert(source);
    let board = &doc.boards["board"];
    assert_eq!(board.zones.len(), source.pours.len());
    for (k, pour) in source.pours.iter().enumerate() {
        let zone = &board.zones[&format!("pour-{k}")];
        let fill = zone.fill.as_ref().unwrap();
        assert_eq!(fill.validity, FillValidity::Current);
        assert_eq!(zone.fill_style, Some(FillStyle::Solid));
        for (layer, regions) in &fill.regions {
            assert!(zone.layers.contains(layer));
            let mut before = Vec::new();
            for &i in &pour.copper {
                let area = expected.remove(&format!("copper-{i}")).unwrap();
                assert_eq!((&area.layer, &area.net), (layer, &zone.net));
                before.extend(area.regions);
            }
            assert_eq!(regions, &before);
        }
    }
    assert_eq!(board.copper_regions, expected);
}

#[test]
fn pours_keep_their_outlines_nets_and_copper() {
    // README.txt, one-pour: (5, 5) to (45, 25), no net.
    let source = read("one-pour.PcbDoc");
    assert_same_copper(&source);
    let doc = convert(&source);
    let zone = doc.boards["board"].zones.values().next().unwrap();
    assert_eq!(zone.net, NetRef::Unconnected);
    let found = corners(zone);
    let expected = [(5.0, 5.0), (5.0, 25.0), (45.0, 5.0), (45.0, 25.0)];
    for (a, b) in found.iter().zip(expected) {
        assert!(near(a.0, b.0) && near(a.1, b.1), "{found:?}");
    }
    assert_eq!(found.len(), 4);
    for name in [
        "pour-modes.PcbDoc",
        "dense-board.PcbDoc",
        "all-features.PcbDoc",
        "plane-polygon-connect.PcbDoc",
    ] {
        assert_same_copper(&read(name));
    }
}

#[test]
fn two_pours_on_one_net_are_two_zones() {
    // README.txt, small-board: GND pours on both faces, outline (2, 2) to (48, 28).
    let source = read("small-board.PcbDoc");
    assert_same_copper(&source);
    let doc = convert(&source);
    let zones: Vec<_> = doc.boards["board"].zones.values().collect();
    let [top, bottom] = zones.as_slice() else {
        panic!("{zones:?}")
    };
    assert_ne!(top.layers, bottom.layers);
    for zone in zones {
        assert_eq!(
            zone.net,
            NetRef::Net {
                id: "net-GND".into()
            }
        );
        let found = corners(zone);
        assert!(near(found[0].0, 2.0) && near(found[0].1, 2.0), "{found:?}");
        assert!(
            near(found[3].0, 48.0) && near(found[3].1, 28.0),
            "{found:?}"
        );
        assert!(near(zone.clearance.unwrap(), 0.254));
        let thermal = zone.thermal.as_ref().unwrap();
        assert!(near(thermal.gap.unwrap(), 0.254));
        assert!(near(thermal.spoke_width.unwrap(), 0.254));
    }
}

fn square(x: f64, y: f64, side: f64) -> Contour {
    let at = [
        Point { x, y },
        Point { x: x + side, y },
        Point {
            x: x + side,
            y: y + side,
        },
        Point { x, y: y + side },
    ];
    Contour {
        segments: (0..4)
            .map(|i| Segment::Line {
                from: at[i],
                to: at[(i + 1) % 4],
            })
            .collect(),
    }
}

/// four-layer with one more region on its first inner layer, and a pour that it fills.
fn inner() -> (Board, usize) {
    let mut board = read("four-layer.PcbDoc");
    let layer = board
        .layers
        .iter()
        .position(|l| l.name == "Layer 1")
        .unwrap();
    let item = board.copper.len();
    board.copper.push(CopperItem::Region {
        layer,
        contour: square(11.0, 11.0, 8.0),
        holes: vec![square(13.0, 13.0, 2.0)],
        net: None,
    });
    board.pours = vec![Pour {
        outline: square(10.0, 10.0, 10.0),
        layers: BTreeSet::from([layer]),
        net: None,
        fill: PourFill::Solid,
        copper: vec![item],
        clearance: None,
        thermal: None,
        min_width: None,
        islands: None,
        priority: None,
    }];
    (board, layer)
}

#[test]
fn a_pour_on_an_inner_layer_is_a_zone_on_that_layer() {
    let (source, layer) = inner();
    assert_same_copper(&source);
    let doc = convert(&source);
    let zone = &doc.boards["board"].zones["pour-0"];
    assert_eq!(zone.layers, BTreeSet::from([format!("layer-{layer}")]));
}

#[test]
fn a_pour_that_does_not_fit_its_copper_leaves_the_copper_as_it_was() {
    let (good, _) = inner();
    let item = good.pours[0].copper[0];
    let mut plain = good.clone();
    plain.pours.clear();
    let plain = convert(&plain);
    let broken: [fn(&mut Pour); 5] = [
        |p| p.copper = vec![usize::MAX],
        |p| p.copper.push(0),
        |p| p.copper.clear(),
        |p| p.layers = BTreeSet::from([usize::MAX]),
        |p| p.net = Some("OTHER".into()),
    ];
    for (case, change) in broken.iter().enumerate() {
        let mut source = good.clone();
        // Item 0 is not a region.
        assert!(!matches!(source.copper[0], CopperItem::Region { .. }));
        change(&mut source.pours[0]);
        let doc = convert(&source);
        let board = &doc.boards["board"];
        assert!(board.zones.is_empty(), "case {case}");
        assert_eq!(
            board.copper_regions, plain.boards["board"].copper_regions,
            "case {case}"
        );
        assert!(
            doc.notes.iter().any(|n| n.message.contains("does not fit")),
            "case {case}"
        );
    }
    // Two pours cannot share a piece of copper.
    let mut source = good.clone();
    source.pours.push(source.pours[0].clone());
    let doc = convert(&source);
    assert_eq!(doc.boards["board"].zones.len(), 1);
    assert!(!doc.boards["board"]
        .copper_regions
        .contains_key(&format!("copper-{item}")));
}

#[test]
fn an_outline_that_crosses_itself_gives_up_the_zone_and_keeps_the_copper() {
    let (mut source, _) = inner();
    let at = |x, y| Point { x, y };
    let bow = [
        at(10.0, 10.0),
        at(20.0, 20.0),
        at(20.0, 10.0),
        at(10.0, 20.0),
    ];
    source.pours[0].outline = Contour {
        segments: (0..4)
            .map(|i| Segment::Line {
                from: bow[i],
                to: bow[(i + 1) % 4],
            })
            .collect(),
    };
    let item = source.pours[0].copper[0];
    let doc = convert(&source);
    let board = &doc.boards["board"];
    assert!(board.zones.is_empty());
    assert!(board.copper_regions.contains_key(&format!("copper-{item}")));
}

#[test]
fn kicad_gets_the_pours_as_zones_and_circuit_json_the_same_copper() {
    let source = read("small-board.PcbDoc");
    let mut plain = source.clone();
    plain.pours.clear();
    let (doc, plain) = (convert(&source), convert(&plain));
    let kicad = |doc: &Document| {
        let written = dutchman_board_format_kicad::encode(doc, &Budget::default(), false).unwrap();
        String::from_utf8(written.bytes).unwrap()
    };
    let (text, before) = (kicad(&doc), kicad(&plain));
    let count = |text: &str, start: &str| text.lines().filter(|l| l.starts_with(start)).count();
    // The clearance, the minimum width, and the relief are read, so KiCad can fill them again.
    assert_eq!(count(&text, "(zone "), 2);
    assert_eq!(count(&text, "(gr_poly "), 0);
    assert_eq!(count(&before, "(gr_poly "), 2);
    let pours = |doc: &Document| {
        let written =
            dutchman_board_format_tscircuit::encode(doc, &Budget::default(), false).unwrap();
        let elements: Vec<serde_json::Value> = serde_json::from_slice(&written.bytes).unwrap();
        let mut pours: Vec<String> = elements
            .into_iter()
            .filter(|e| e["type"] == "pcb_copper_pour")
            .map(|mut e| {
                // The name of the element follows its object.
                e.as_object_mut().unwrap().remove("pcb_copper_pour_id");
                e.to_string()
            })
            .collect();
        pours.sort();
        pours
    };
    assert_eq!(pours(&doc), pours(&plain));
}

/// A reader that knows a pour's minimum width and islands gets a KiCad zone. This states each kind
/// of island removal on the pours of small-board.
#[test]
fn a_minimum_width_and_the_islands_reach_the_zone() {
    for (islands, enabled, min_area, tokens) in [
        (PourIslands::Keep, false, None, "(island_removal_mode 1)"),
        (PourIslands::Remove, true, None, "(island_removal_mode 0)"),
        (
            PourIslands::RemoveSmaller(2.5),
            true,
            Some(2.5),
            "(island_removal_mode 2) (island_area_min 2.5)",
        ),
    ] {
        let mut source = read("small-board.PcbDoc");
        for pour in &mut source.pours {
            pour.min_width = Some(0.2);
            pour.islands = Some(islands);
        }
        let doc = convert(&source);
        let zone = &doc.boards["board"].zones["pour-0"];
        assert_eq!(zone.min_width, Some(0.2));
        assert_eq!(
            zone.island_removal,
            Some(n::IslandRemoval { enabled, min_area })
        );
        let written = dutchman_board_format_kicad::encode(&doc, &Budget::default(), false).unwrap();
        let text = String::from_utf8(written.bytes).unwrap();
        assert_eq!(text.matches("(min_thickness 0.2)").count(), 2);
        assert_eq!(text.matches(tokens).count(), 2, "{tokens}");
    }
}

/// four-layer with pours on its first inner layer: each has an outline, a net, and its saved copper
/// as (contour, hole) pieces.
type Saved = (Contour, &'static str, Vec<(Contour, Option<Contour>)>);

fn poured(pours: &[Saved]) -> Board {
    let (mut board, layer) = inner();
    board.pours.clear();
    for (outline, net, pieces) in pours {
        let net = Some(net.to_string());
        let mut copper = Vec::new();
        for (contour, hole) in pieces {
            copper.push(board.copper.len());
            board.copper.push(CopperItem::Region {
                layer,
                contour: contour.clone(),
                holes: hole.iter().cloned().collect(),
                net: net.clone(),
            });
        }
        board.pours.push(Pour {
            outline: outline.clone(),
            layers: BTreeSet::from([layer]),
            net,
            fill: PourFill::Solid,
            copper,
            clearance: None,
            thermal: None,
            min_width: None,
            islands: None,
            priority: None,
        });
    }
    board
}

fn priorities(doc: &Document, count: usize) -> Vec<Option<i32>> {
    let zones = &doc.boards["board"].zones;
    (0..count)
        .map(|k| zones[&format!("pour-{k}")].priority)
        .collect()
}

fn noted(doc: &Document, part: &str) -> bool {
    doc.notes.iter().any(|n| n.message.contains(part))
}

/// A plate with the outline `square(x, y, side)`, filled around the square hole.
fn plate(x: f64, y: f64, side: f64, hole: Contour, net: &'static str) -> Saved {
    let outline = square(x, y, side);
    (outline.clone(), net, vec![(outline, Some(hole))])
}

fn whole(x: f64, y: f64, side: f64, net: &'static str) -> Saved {
    let outline = square(x, y, side);
    (outline.clone(), net, vec![(outline, None)])
}

#[test]
fn the_pour_with_the_copper_in_the_overlap_is_higher() {
    let doc = convert(&poured(&[
        plate(10.0, 10.0, 30.0, square(17.75, 17.75, 10.5), "GND"),
        whole(18.0, 18.0, 10.0, "PWR"),
    ]));
    assert_eq!(priorities(&doc, 2), [Some(0), Some(1)]);
    assert!(noted(&doc, "derived from the saved copper"));
    assert!(!noted(&doc, "pour order"));
}

#[test]
fn three_nested_pours_get_three_priorities() {
    let doc = convert(&poured(&[
        plate(10.0, 10.0, 30.0, square(13.75, 13.75, 20.5), "GND"),
        plate(14.0, 14.0, 20.0, square(17.75, 17.75, 10.5), "PWR"),
        whole(18.0, 18.0, 10.0, "V5"),
    ]));
    assert_eq!(priorities(&doc, 3), [Some(0), Some(1), Some(2)]);
}

#[test]
fn pours_side_by_side_need_no_order() {
    let doc = convert(&poured(&[
        whole(10.0, 10.0, 10.0, "GND"),
        whole(20.0, 10.0, 10.0, "PWR"),
    ]));
    assert_eq!(priorities(&doc, 2), [None, None]);
    assert!(!noted(&doc, "pour order"));
    assert!(!noted(&doc, "derived from the saved copper"));
}

#[test]
fn copper_of_both_in_the_overlap_gives_no_order() {
    let doc = convert(&poured(&[
        whole(10.0, 10.0, 30.0, "GND"),
        whole(18.0, 18.0, 10.0, "PWR"),
    ]));
    assert_eq!(priorities(&doc, 2), [None, None]);
    assert!(noted(&doc, "pour order of 1 pair(s)"));
}

/// The large pour has copper around a via of its net inside the small one, which is there in
/// either order, so the small pour is still the higher one.
#[test]
fn copper_at_a_via_of_its_own_net_is_no_evidence() {
    let mut large = plate(10.0, 10.0, 30.0, square(17.75, 17.75, 10.5), "GND");
    large.2.push((square(21.7, 21.7, 0.6), None));
    let small = plate(18.0, 18.0, 10.0, square(21.2, 21.2, 1.6), "PWR");
    let mut board = poured(&[large, small]);
    let doc = convert(&board);
    assert_eq!(priorities(&doc, 2), [None, None]);
    board.copper.push(CopperItem::Via {
        protection: Default::default(),
        net: Some("GND".into()),
        at: Point { x: 22.0, y: 22.0 },
        diameter: 0.6,
        drill: 0.3,
        tented: [None, None],
        mask_expansion: [None, None],
        layers: None,
    });
    let doc = convert(&board);
    assert_eq!(priorities(&doc, 2), [Some(0), Some(1)]);
}

/// KiCad refuses equal priorities where outlines of one net touch or overlap, so the smaller one
/// goes above, and of two equal ones the later pour.
#[test]
fn pours_of_one_net_that_meet_get_different_priorities() {
    let both = |first: Saved, second: Saved| convert(&poured(&[first, second]));
    let large = || whole(10.0, 10.0, 30.0, "GND");
    let small = || whole(18.0, 18.0, 10.0, "GND");
    let doc = both(large(), small());
    assert_eq!(priorities(&doc, 2), [Some(0), Some(1)]);
    assert!(noted(&doc, "outlines of one net touch or overlap"));
    assert!(!noted(&doc, "derived from the saved copper"));
    assert!(!noted(&doc, "pour order"));
    assert_eq!(priorities(&both(small(), large()), 2), [Some(1), Some(0)]);
    // Side by side along an edge, and at one corner.
    for (x, y) in [(20.0, 10.0), (20.0, 20.0)] {
        let doc = both(whole(10.0, 10.0, 10.0, "GND"), whole(x, y, 10.0, "GND"));
        assert_eq!(priorities(&doc, 2), [Some(0), Some(1)], "({x}, {y})");
    }
    // Apart, their priorities have no meaning.
    let doc = both(
        whole(10.0, 10.0, 10.0, "GND"),
        whole(20.01, 10.0, 10.0, "GND"),
    );
    assert_eq!(priorities(&doc, 2), [None, None]);
}

/// The order that the saved copper shows stands, and pours of one net are ranked around it.
#[test]
fn pours_of_one_net_keep_the_order_against_other_nets() {
    // README-like numbers: a GND plate from (10, 10) to (40, 40) around a PWR plate from
    // (14, 14) to (34, 34), and a small GND pour inside the PWR outline, in its hole.
    let doc = convert(&poured(&[
        plate(10.0, 10.0, 30.0, square(13.75, 13.75, 20.5), "GND"),
        plate(14.0, 14.0, 20.0, square(17.75, 17.75, 10.5), "PWR"),
        whole(18.0, 18.0, 10.0, "GND"),
    ]));
    // PWR is above the large GND pour, and the small GND pour above PWR, so the two GND pours
    // already differ.
    assert_eq!(priorities(&doc, 3), [Some(0), Some(1), Some(2)]);
}
