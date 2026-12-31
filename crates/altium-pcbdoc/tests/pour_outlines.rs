//! Designed pours: their outlines, layers, nets, and saved fills, checked against the numbers of
//! tests/boards/README.txt.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unreachable
)]

use altium_pcbdoc::Altium;
use board_model::{
    CopperItem, InputFormat, Pour, PourIslands, PourThermal, ReadOutcome, Segment, Side,
};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};

const TOLERANCE: f64 = 0.001;

fn bytes(name: &str) -> Vec<u8> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/boards");
    std::fs::read(root.join(name)).unwrap()
}

fn read(name: &str) -> ReadOutcome {
    Altium.read(&bytes(name)).unwrap()
}

/// The corners of a pour's outline, which has only straight edges.
fn corners(pour: &Pour) -> Vec<(f64, f64)> {
    pour.outline
        .segments
        .iter()
        .map(|s| match s {
            Segment::Line { from, .. } => (from.x, from.y),
            Segment::Arc { .. } => panic!("{s:?}"),
        })
        .collect()
}

fn assert_corners(pour: &Pour, expected: &[(f64, f64)]) {
    let found = corners(pour);
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (a, b) in found.iter().zip(expected) {
        assert!(
            (a.0 - b.0).abs() <= TOLERANCE && (a.1 - b.1).abs() <= TOLERANCE,
            "{found:?}"
        );
    }
}

/// Every piece of a pour's fill is a region on its layer and net.
fn assert_fill(out: &ReadOutcome, pour: &Pour) {
    assert!(!pour.copper.is_empty());
    for &item in &pour.copper {
        let CopperItem::Region { layer, net, .. } = &out.board.copper[item] else {
            panic!("{:?}", out.board.copper[item]);
        };
        assert!(pour.layers.contains(layer));
        assert_eq!(net, &pour.net);
    }
}

fn side(out: &ReadOutcome, pour: &Pour) -> Option<Side> {
    let layer = pour.layers.iter().next().unwrap();
    out.board.layers[*layer].side
}

fn says(out: &ReadOutcome, words: &str) -> bool {
    out.board
        .pour_notes
        .iter()
        .any(|n| n.message.contains(words))
}

/// The board's own relief rule: a gap and spokes of 10 mil, and 4 entries.
fn assert_relief(pour: &Pour) {
    let Some(PourThermal::Relief {
        gap,
        spoke_width,
        spoke_count,
        ..
    }) = pour.thermal
    else {
        panic!("{:?}", pour.thermal);
    };
    assert!((gap - 0.254).abs() <= TOLERANCE && (spoke_width - 0.254).abs() <= TOLERANCE);
    assert_eq!(spoke_count, 4);
}

#[test]
fn a_pour_without_a_net_keeps_its_recorded_outline() {
    // README.txt, one-pour: corners (5, 5), (45, 5), (45, 25), and (5, 25), Top Layer, no net.
    let out = read("one-pour.PcbDoc");
    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pours);
    };
    assert_corners(pour, &[(5.0, 5.0), (45.0, 5.0), (45.0, 25.0), (5.0, 25.0)]);
    assert_eq!(pour.net, None);
    assert_eq!(side(&out, pour), Some(Side::Top));
    assert_fill(&out, pour);
}

#[test]
fn only_the_solid_pour_of_pour_modes_is_listed() {
    // README.txt, pour-modes: Solid is x 2 to 12, y 10 to 20, on GND; the others are tracks.
    let out = read("pour-modes.PcbDoc");
    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pours);
    };
    assert_corners(
        pour,
        &[(2.0, 10.0), (12.0, 10.0), (12.0, 20.0), (2.0, 20.0)],
    );
    assert_eq!(pour.net.as_deref(), Some("GND"));
    assert_eq!(pour.copper.len(), 1);
    assert_fill(&out, pour);
    assert_relief(pour);
    assert!(pour
        .clearance
        .is_some_and(|c| (c - 0.254).abs() <= TOLERANCE));
    assert!(says(&out, "3 hatched or outline-only pour(s)"));
    // Altium's defaults, 5 mil and 2500 square mil, are read, so nothing is said about them.
    assert!(pour.min_width.is_some_and(|w| (w - 0.127).abs() < 1e-9));
    assert!(!says(&out, "island removal") && !says(&out, "minimum width"));
    // These are kept apart from the notes of the read, which package manifests hold.
    assert!(!out.notes.iter().any(|n| n.message.contains("hatched or")));
}

/// The area of a region, from the corners of its edge and its holes.
fn area(item: &CopperItem) -> f64 {
    let CopperItem::Region { contour, holes, .. } = item else {
        panic!("{item:?}");
    };
    let ring = |c: &board_model::Contour| {
        c.segments
            .iter()
            .map(|s| match s {
                Segment::Line { from, to } => (from.x * to.y - to.x * from.y) / 2.0,
                Segment::Arc { .. } => panic!("{s:?}"),
            })
            .sum::<f64>()
            .abs()
    };
    ring(contour) - holes.iter().map(ring).sum::<f64>()
}

#[test]
fn each_pour_setting_is_read_and_shows_in_the_saved_copper() {
    // README.txt, pour-settings: the lower left corner, the neck width, the islands, and the
    // pieces of each pour, and how much its body differs from that of pour 1 through its necks.
    let out = read("pour-settings.PcbDoc");
    assert_eq!(out.board.pours.len(), 9);
    assert!(out.board.pours.iter().all(|pour| matches!(
        pour.thermal,
        Some(PourThermal::Relief {
            spoke_angle: Some(90.0),
            ..
        })
    )));
    let default = PourIslands::RemoveSmaller(1.612_9);
    let [small, middle, large, head] = [0.972, 2.516, 5.226, 2.25];
    for (at, width, islands, pieces, necks) in [
        ((2.0, 3.0), Some(0.127), default, vec![middle, large], 0.0),
        // Two necks of 0.2 x 3, one of 0.2 x 1, and its head.
        (
            (18.0, 3.0),
            Some(0.25),
            default,
            vec![head, middle, large],
            -3.05,
        ),
        // The neck of 0.1 x 3.
        ((34.0, 3.0), None, default, vec![middle, large], 0.3),
        (
            (2.0, 17.0),
            Some(0.127),
            PourIslands::RemoveSmaller(4.0),
            vec![large],
            0.0,
        ),
        (
            (18.0, 17.0),
            Some(0.127),
            PourIslands::Keep,
            vec![small, middle, large],
            0.0,
        ),
        ((34.0, 17.0), Some(0.127), PourIslands::Remove, vec![], 0.0),
    ] {
        let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
        let pour = out.board.pours.iter().find(|p| {
            let first = corners(p)[0];
            near(first.0, at.0) && near(first.1, at.1)
        });
        let pour = pour.unwrap();
        match (pour.min_width, width) {
            (Some(a), Some(b)) => assert!((a - b).abs() < 1e-5, "{at:?}: {a}"),
            (a, b) => assert_eq!(a, b, "{at:?}"),
        }
        match (pour.islands, islands) {
            (Some(PourIslands::RemoveSmaller(a)), PourIslands::RemoveSmaller(b)) => {
                assert!((a - b).abs() < 1e-6, "{at:?}: {a}");
            }
            (a, b) => assert_eq!(a, Some(b), "{at:?}"),
        }
        assert_fill(&out, pour);
        assert_relief(pour);
        let mut areas: Vec<f64> = pour
            .copper
            .iter()
            .map(|&i| area(&out.board.copper[i]))
            .collect();
        areas.sort_by(f64::total_cmp);
        let body = areas.pop().unwrap();
        assert!((body - 51.018 - necks).abs() < 0.005, "{at:?}: body {body}");
        assert_eq!(areas.len(), pieces.len(), "{at:?}: {areas:?}");
        for (a, b) in areas.iter().zip(&pieces) {
            assert!((a - b).abs() < 0.005, "{at:?}: {areas:?}");
        }
    }
    assert!(says(&out, "1 solid pour(s): the minimum width is omitted"));
    assert!(!says(&out, "island removal"));
}

#[test]
fn a_neck_width_from_the_rules_is_read_and_gaps_on_the_own_net_are_said() {
    // README.txt, pour-settings, pours 7 to 9: the lower left corner, the neck width, and the
    // copper. Pour 7 obeys the Width rule. Pour 9 covers the track that pour 8 keeps away from.
    let out = read("pour-settings.PcbDoc");
    let near = |a: f64, b: f64| (a - b).abs() <= TOLERANCE;
    for (at, width, copper) in [
        ((2.0, 12.25), 0.254, 30.753),
        ((18.0, 12.25), 0.127, 50.415),
        ((34.0, 12.25), 0.127, 54.423),
    ] {
        let pour = out.board.pours.iter().find(|p| {
            let first = corners(p)[0];
            near(first.0, at.0) && near(first.1, at.1)
        });
        let pour = pour.unwrap();
        assert!(near(pour.min_width.unwrap(), width), "{at:?}");
        assert_fill(&out, pour);
        let [piece] = pour.copper.as_slice() else {
            panic!("{at:?}: {:?}", pour.copper);
        };
        let found = area(&out.board.copper[*piece]);
        assert!((found - copper).abs() < 0.005, "{at:?}: {found}");
    }
    // Each pour that states all that a refill follows has the note, and the other has none.
    let notes = &out.board.zone_settings.notes;
    for (k, pour) in out.board.pours.iter().enumerate() {
        let said = notes.get(&k).is_some_and(|own| {
            own.iter()
                .any(|n| n.message.contains("gaps around tracks and vias"))
        });
        assert_eq!(said, pour.min_width.is_some(), "{k}");
    }
    assert_eq!(notes.len(), 8);
}

#[test]
fn the_first_clearance_rule_for_a_pour_gives_its_clearance() {
    // README.txt, pour-clearances: the rule for one net comes first on a and c, and the one for
    // polygons on b. The GND pour is under the rule for polygons on a, and for all objects on c.
    for (name, gnd, hv) in [("a", 0.4, 0.5), ("b", 0.4, 0.4), ("c", 0.2, 0.5)] {
        let out = read(&format!("pour-clearances-{name}.PcbDoc"));
        assert_eq!(out.board.pours.len(), 2);
        for (net, gap) in [("GND", gnd), ("HV", hv)] {
            let mut pours = out.board.pours.iter();
            let pour = pours.find(|p| p.net.as_deref() == Some(net)).unwrap();
            let found = pour.clearance.unwrap();
            assert!((found - gap).abs() <= TOLERANCE, "{name} {net}: {found}");
        }
        assert!(!says(&out, "the clearance is omitted"));
    }
}

/// The names of the layers with these indexes, in the order of the board.
fn names(out: &ReadOutcome, layers: impl IntoIterator<Item = usize>) -> Vec<String> {
    let layers = layers.into_iter();
    layers.map(|l| out.board.layers[l].name.clone()).collect()
}

/// The layers of a cutout, and its corners.
type Cutout<'a> = (&'a [&'a str], &'a [(f64, f64)]);

#[test]
fn each_pour_cutout_keeps_poured_copper_out_on_its_layers() {
    // README.txt, pour-cutouts: the cutouts by layer, each with its corners.
    let every = ["Top Layer", "Layer 1", "Layer 2", "Bottom Layer"];
    let expected: [Cutout; 5] = [
        (
            &every,
            &[(36.0, 13.0), (41.0, 13.0), (41.0, 18.0), (36.0, 18.0)],
        ),
        (&["Layer 1"], &[(34.0, 4.0), (42.0, 4.0), (38.0, 10.0)]),
        (
            &["Top Layer"],
            &[(20.0, 25.0), (27.0, 25.0), (27.0, 29.0), (20.0, 29.0)],
        ),
        (
            &["Top Layer"],
            &[(10.0, 12.0), (16.0, 12.0), (16.0, 18.0), (10.0, 18.0)],
        ),
        (
            &["Bottom Layer"],
            &[
                (8.0, 9.0),
                (16.0, 9.0),
                (16.0, 13.0),
                (12.0, 13.0),
                (12.0, 19.0),
                (8.0, 19.0),
            ],
        ),
    ];
    let file = bytes("pour-cutouts.PcbDoc");
    for out in [
        Altium.read(&file).unwrap(),
        Altium.read_with_mechanical(&file).unwrap(),
    ] {
        assert_eq!(out.board.keepouts.len(), expected.len());
        for (cutout, (layers, corners)) in out.board.keepouts.iter().zip(expected) {
            assert_eq!(names(&out, cutout.layers.iter().copied()), layers);
            let found: Vec<_> = (cutout.contour.segments.iter())
                .map(|s| match s {
                    Segment::Line { from, .. } => (from.x, from.y),
                    Segment::Arc { .. } => panic!("{s:?}"),
                })
                .collect();
            assert_eq!(found.len(), corners.len(), "{found:?}");
            for (a, b) in found.iter().zip(corners) {
                let near = (a.0 - b.0).abs() <= TOLERANCE && (a.1 - b.1).abs() <= TOLERANCE;
                assert!(near, "{found:?}");
            }
            let others = [cutout.tracks, cutout.vias, cutout.pads, cutout.parts];
            assert_eq!((cutout.pours, others), (Some(true), [Some(false); 4]));
        }
        let read = "5 polygon pour cutout(s) read as areas that poured copper keeps out of";
        assert!(out.notes.iter().any(|n| n.message == read));
        assert!(!out.notes.iter().any(|n| n.message.contains("KIND 1")));
    }
}

#[test]
fn a_pour_on_an_inner_layer_has_its_layer_and_net() {
    // README.txt, pour-cutouts.
    let out = read("pour-cutouts.PcbDoc");
    let found: Vec<_> = (out.board.pours.iter())
        .map(|p| {
            assert_fill(&out, p);
            let layer = names(&out, p.layers.iter().copied()).remove(0);
            let left = corners(p).iter().map(|c| c.0).fold(f64::MAX, f64::min);
            (layer, p.net.clone().unwrap(), left.round() as i32)
        })
        .collect();
    let expected = [
        ("Top Layer", "GND", 2),
        ("Layer 1", "GND", 2),
        ("Layer 2", "GND", 26),
        ("Layer 2", "PWR", 2),
        ("Bottom Layer", "GND", 2),
    ];
    let found: Vec<_> = (found.iter())
        .map(|(layer, net, x)| (layer.as_str(), net.as_str(), *x))
        .collect();
    assert_eq!(found, expected);
}

#[test]
fn a_pour_has_no_clearance_where_a_cutout_may_be_missing() {
    // The last cutout of the file, on Bottom Layer, no longer says what it is.
    let kind = "|KIND=1|SUBPOLYINDEX=-1";
    let out = changed_in(
        "pour-cutouts.PcbDoc",
        "/Regions6/Data",
        kind,
        "|KINX=1|SUBPOLYINDEX=-1",
    );
    assert_eq!(out.board.keepouts.len(), 4);
    for pour in &out.board.pours {
        let bottom = side(&out, pour) == Some(Side::Bottom);
        assert_eq!(pour.clearance.is_none(), bottom);
    }
    assert!(says(
        &out,
        "1 solid pour(s): the clearance is omitted, because a region on its layer that may be a \
         pour cutout is not readable"
    ));
}

#[test]
fn a_pour_setting_that_is_not_readable_stays_unsaid() {
    let area = "AREATHRESHOLD=250000000000.000000";
    for (old, new, width, islands) in [
        ("REMOVENECKS=TRUE", "REMOVENECKS=what", false, true),
        (
            "NECKWIDTHTHRESHOLD=5mil",
            "NECKWIDTHTHRESHOLD=0mil",
            false,
            true,
        ),
        (
            "NECKWIDTHTHRESHOLD=5mil",
            "NECKWIDTHTHRESHOLD=5foo",
            false,
            true,
        ),
        ("REMOVEDEAD=FALSE", "REMOVEDEAD=WRONG", true, false),
        (
            "REMOVEISLANDSBYAREA=TRUE",
            "REMOVEISLANDSBYAREA=what",
            true,
            false,
        ),
        (area, "AREATHRESHOLD=-50000000000.000000", true, false),
    ] {
        let out = changed(old, new);
        let [pour] = out.board.pours.as_slice() else {
            panic!("{new}: {:?}", out.board.pours);
        };
        assert_eq!(pour.min_width.is_some(), width, "{new}");
        assert_eq!(pour.islands.is_some(), islands, "{new}");
        assert_eq!(says(&out, "the minimum width is omitted"), !width, "{new}");
        assert_eq!(says(&out, "island removal is omitted"), !islands, "{new}");
    }
}

#[test]
fn two_pours_on_one_net_keep_their_own_layers_and_fills() {
    // README.txt, small-board: a GND pour on the top and on the bottom, both with the outline
    // (2, 2), (48, 2), (48, 28), (2, 28).
    let out = read("small-board.PcbDoc");
    let [top, bottom] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pours);
    };
    for (pour, face) in [(top, Side::Top), (bottom, Side::Bottom)] {
        assert_corners(pour, &[(2.0, 2.0), (48.0, 2.0), (48.0, 28.0), (2.0, 28.0)]);
        assert_eq!(pour.net.as_deref(), Some("GND"));
        assert_eq!(side(&out, pour), Some(face));
        assert_fill(&out, pour);
    }
    assert!(top.copper.iter().all(|i| !bottom.copper.contains(i)));
}

#[test]
fn a_scoped_connect_rule_leaves_the_thermal_unsaid() {
    // README.txt, plane-polygon-connect: a pour (2, 22), (24, 22), (24, 28), (2, 28) on GND, and
    // PolygonConnect rules for the pads N and D beside the board's own.
    let out = read("plane-polygon-connect.PcbDoc");
    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pours);
    };
    assert_corners(
        pour,
        &[(2.0, 22.0), (24.0, 22.0), (24.0, 28.0), (2.0, 28.0)],
    );
    assert_eq!(pour.thermal, None);
    assert!(says(&out, "the thermal relief is omitted"));
}

#[test]
fn a_rule_for_every_object_that_comes_first_holds_for_the_pour() {
    // README.txt, plane-polygon-connect: the board's own PolygonConnect rule (Relief, 10 mil,
    // 4 entries) has priority 3, after the rules for the pads N (1) and D (2), and the lowest
    // number wins. Given 0, it comes before both, so no pad has another connection.
    let name = "plane-polygon-connect.PcbDoc";
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes(name))).unwrap();
    let mut stream = file.open_stream("/Rules6/Data").unwrap();
    let mut data = Vec::new();
    stream.read_to_end(&mut data).unwrap();
    let old = b"NAME=PolygonConnect|ENABLED=TRUE|PRIORITY=3";
    let at = data.windows(old.len()).position(|w| w == old).unwrap();
    data[at + old.len() - 1] = b'0';
    stream.seek(SeekFrom::Start(0)).unwrap();
    stream.write_all(&data).unwrap();
    drop(stream);
    file.flush().unwrap();
    let out = Altium.read(&file.into_inner().into_inner()).unwrap();
    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pours);
    };
    assert_relief(pour);
    assert!(!says(&out, "the thermal relief is omitted"));
}

/// pour-modes with `old` written over `new`, of the same length, where `old` last stands in
/// /Polygons6/Data: in the record of the solid pour.
fn changed(old: &str, new: &str) -> ReadOutcome {
    changed_in("pour-modes.PcbDoc", "/Polygons6/Data", old, new)
}

/// A board with `new` written over the last `old` of a stream.
fn changed_in(board: &str, stream: &str, old: &str, new: &str) -> ReadOutcome {
    assert_eq!(old.len(), new.len());
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes(board))).unwrap();
    let mut stream = file.open_stream(stream).unwrap();
    let mut data = Vec::new();
    stream.read_to_end(&mut data).unwrap();
    let at = data
        .windows(old.len())
        .rposition(|w| w == old.as_bytes())
        .unwrap();
    data[at..at + new.len()].copy_from_slice(new.as_bytes());
    stream.seek(SeekFrom::Start(0)).unwrap();
    stream.write_all(&data).unwrap();
    drop(stream);
    file.flush().unwrap();
    Altium.read(&file.into_inner().into_inner()).unwrap()
}

#[test]
fn a_broken_or_unknown_record_leaves_the_copper_without_a_pour() {
    let copper = read("pour-modes.PcbDoc").board.copper.len();
    for (old, new, words) in [
        // The board has one net.
        ("|NET=0", "|NET=7", "partly readable"),
        // The saved copper is on the top.
        ("LAYER=TOP", "LAYER=MID", "partly readable"),
        // An arc without a radius.
        ("KIND1=0", "KIND1=1", "curved-edged"),
    ] {
        let out = changed(old, new);
        assert!(out.board.pours.is_empty(), "{new}");
        assert_eq!(out.board.copper.len(), copper, "{new}");
        assert!(says(&out, words), "{new}: {:?}", out.board.pour_notes);
    }
}

#[test]
fn a_pour_with_an_arc_keeps_it() {
    // README.txt, pour-modes: Solid is x 2 to 12, y 10 to 20. Its record is the last one; make its
    // lower edge an arc of radius 5 mm that bulges out, so the saved copper stays inside.
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes("pour-modes.PcbDoc"))).unwrap();
    let mut stream = file.open_stream("/Polygons6/Data").unwrap();
    let mut data = Vec::new();
    stream.read_to_end(&mut data).unwrap();
    let mut at = 0;
    let mut last = 0;
    while at < data.len() {
        last = at;
        at += 4 + u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    }
    let text = String::from_utf8_lossy(&data[last + 4..]).into_owned();
    let changed: Vec<String> = text
        .split('|')
        .map(|field| match field.split_once('=') {
            Some(("KIND0", _)) => "KIND0=1".into(),
            Some(("CX0", _)) => "CX0=275.59055mil".into(),
            Some(("CY0", _)) => "CY0=393.7008mil".into(),
            Some(("R0", _)) => "R0=196.85035mil".into(),
            Some(("SA0", _)) => "SA0=180".into(),
            Some(("EA0", _)) => "EA0=360".into(),
            _ => field.into(),
        })
        .collect();
    let changed = changed.join("|").into_bytes();
    data.truncate(last);
    data.extend(u32::try_from(changed.len()).unwrap().to_le_bytes());
    data.extend(changed);
    drop(stream);
    let mut stream = file.create_stream("/Polygons6/Data").unwrap();
    stream.write_all(&data).unwrap();
    drop(stream);
    file.flush().unwrap();
    let out = Altium.read(&file.into_inner().into_inner()).unwrap();

    let [pour] = out.board.pours.as_slice() else {
        panic!("{:?}", out.board.pour_notes);
    };
    assert_eq!(pour.outline.segments.len(), 4);
    let arcs: Vec<_> = pour
        .outline
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Arc { center, radius, .. } => Some((*center, *radius, s.sweep_deg())),
            Segment::Line { .. } => None,
        })
        .collect();
    let [(center, radius, sweep)] = arcs.as_slice() else {
        panic!("{:?}", pour.outline);
    };
    assert!((center.x - 7.0).abs() <= TOLERANCE && (center.y - 10.0).abs() <= TOLERANCE);
    assert!((radius - 5.0).abs() <= TOLERANCE);
    assert_eq!(*sweep, Some(180.0));
    assert_fill(&out, pour);
    assert!(!says(&out, "curved-edged"));
}

#[test]
fn a_pour_without_saved_copper_is_not_listed() {
    let mut file = cfb::CompoundFile::open(Cursor::new(bytes("one-pour.PcbDoc"))).unwrap();
    for stream in ["/Regions6/Data", "/ShapeBasedRegions6/Data"] {
        file.create_stream(stream).unwrap();
    }
    file.flush().unwrap();
    let out = Altium.read(&file.into_inner().into_inner()).unwrap();
    assert!(out.board.pours.is_empty());
    assert!(says(&out, "1 unfilled pour(s)"));
}
