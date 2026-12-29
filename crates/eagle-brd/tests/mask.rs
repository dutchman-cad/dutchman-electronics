#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use board_model::{CopperItem, InputFormat, Segment, Side};
use eagle_brd::Eagle;

#[allow(clippy::unwrap_used)]
fn board(rules: &str) -> board_model::ReadOutcome {
    let xml = format!(
        r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><plain><rectangle x1="0" y1="0" x2="2" y2="3" layer="29"/></plain><libraries><library name="L"><packages><package name="P"><smd name="1" x="0" y="0" dx="2" dy="1" layer="1" stop="no" cream="no"/><pad name="2" x="1" y="0" drill="0.5" diameter="1" stop="no"/><circle x="1" y="2" radius="1" width="0" layer="29"/></package></packages></library></libraries><elements><element name="U1" library="L" package="P" x="10" y="20" rot="MR90"/></elements><signals><signal name="N"><via x="0" y="0" drill="0.5" diameter="1" extent="1-16"/><via x="2" y="0" drill="0.6" diameter="1" extent="1-16"/></signal></signals><designrules>{rules}</designrules></board></drawing></eagle>"#
    );
    Eagle.read(xml.as_bytes()).unwrap()
}
fn rules(lo: &str, hi: &str) -> String {
    format!(
        r#"<param name="mvStopFrame" value="1"/><param name="mlMinStopFrame" value="{lo}"/><param name="mlMaxStopFrame" value="{hi}"/><param name="mlViaStopLimit" value="0.5mm"/>"#
    )
}
#[test]
fn stop_rules_switches_and_mirrored_openings() {
    let out = board(&rules("4mil", "4mil"));
    assert!((out.board.solder_mask_expansion.unwrap() - 0.1016).abs() < 0.001);
    let vias: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via { tented, .. } => Some(*tented),
            _ => None,
        })
        .collect();
    assert_eq!(vias, vec![[Some(true); 2], [Some(false); 2]]);
    for c in &out.board.copper {
        if let CopperItem::Pad { tented, .. } = c {
            assert_eq!(*tented, [Some(true); 2]);
        }
    }
    assert_eq!(out.board.mask_openings.len(), 2);
    let circle = &out.board.mask_openings[1];
    assert_eq!(circle.side, Side::Bottom);
    assert!(
        matches!(circle.contour.segments[0], Segment::Arc { center, radius, .. } if (center.x-12.).abs()<0.001 && (center.y-21.).abs()<0.001 && radius==1.)
    );
    assert!(!out
        .notes
        .iter()
        .any(|n| n.message.contains("cream switches")));
}
#[test]
fn invalid_or_unmeasured_frames_are_not_invented() {
    for r in [
        String::new(),
        rules("-1mm", "-1mm"),
        rules("11mm", "11mm"),
        rules("4mil", "1mil"),
        rules("-1mil", "4mil"),
        rules("1mil", "11mm"),
        rules("NaNmm", "4mil"),
        rules("1mil", "4mil").replace(r#"value="1"/>"#, r#"value="-1"/>"#),
    ] {
        let out = board(&r);
        assert_eq!(out.board.solder_mask_expansion, None);
        assert_eq!(
            out.notes
                .iter()
                .filter(|n| n.message.contains("no expansion invented"))
                .count(),
            1
        );
    }
    assert_eq!(
        board(&rules("0.2mm", "0.2mm")).board.solder_mask_expansion,
        Some(0.2)
    );
}

#[test]
fn public_stop_shapes_and_via_tenting() {
    use quick_xml::{events::Event, Reader};
    use std::collections::{BTreeMap, BTreeSet};
    let Ok(dir) = std::env::var("DUTCHMAN_EAGLE_BOARDS") else {
        eprintln!("Skipping public mask boards: DUTCHMAN_EAGLE_BOARDS unset");
        return;
    };
    for row in include_str!("../../../fixtures/eagle/boards.tsv")
        .lines()
        .skip(1)
    {
        let name = row.split('\t').next().unwrap();
        let Ok(bytes) = std::fs::read(std::path::Path::new(&dir).join(format!("{name}.brd")))
        else {
            eprintln!("Skipping missing {name}");
            continue;
        };
        let mut reader = Reader::from_reader(bytes.as_slice());
        let mut stack = Vec::<String>::new();
        let mut key = (String::new(), String::new());
        let mut packages = BTreeMap::<(String, String), usize>::new();
        let mut elements = Vec::new();
        let mut shapes = 0;
        let mut drills = Vec::<f64>::new();
        let mut limit = 0.;
        loop {
            match reader.read_event().unwrap() {
                Event::Start(e) | Event::Empty(e) => {
                    let tag = String::from_utf8(e.name().as_ref().to_vec()).unwrap();
                    let a: BTreeMap<String, String> = e
                        .attributes()
                        .map(|a| {
                            let a = a.unwrap();
                            (
                                String::from_utf8(a.key.as_ref().to_vec()).unwrap(),
                                a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                                    .unwrap()
                                    .into_owned(),
                            )
                        })
                        .collect();
                    if tag == "library" {
                        key.0 = a["name"].clone();
                    }
                    if tag == "package" {
                        key.1 = a["name"].clone();
                    }
                    if matches!(tag.as_str(), "wire" | "circle" | "rectangle" | "polygon")
                        && a.get("layer")
                            .is_some_and(|v| matches!(v.as_str(), "29" | "30"))
                    {
                        match stack.last().map(String::as_str) {
                            Some("plain") => shapes += 1,
                            Some("package") => *packages.entry(key.clone()).or_default() += 1,
                            _ => {}
                        }
                    }
                    if tag == "element" {
                        elements.push((a["library"].clone(), a["package"].clone()));
                    }
                    if tag == "via" {
                        drills.push(a["drill"].parse().unwrap());
                    }
                    if tag == "param" && a.get("name").is_some_and(|v| v == "mlViaStopLimit") {
                        let v = &a["value"];
                        limit = if let Some(v) = v.strip_suffix("mil") {
                            v.parse::<f64>().unwrap() * 0.0254
                        } else {
                            v.strip_suffix("mm").unwrap().parse().unwrap()
                        };
                    }
                    // read_event exposes Start and Empty separately; use the source's
                    // closing slash to keep this independent counting pass small.
                    let end = reader.buffer_position() as usize;
                    if bytes.get(end.saturating_sub(2)) != Some(&b'/') {
                        stack.push(tag);
                    }
                }
                Event::End(_) => {
                    stack.pop();
                }
                Event::Eof => break,
                _ => {}
            }
        }
        shapes += elements
            .iter()
            .map(|k| packages.get(k).copied().unwrap_or(0))
            .sum::<usize>();
        let out = Eagle.read(&bytes).unwrap();
        // A stroked shape gives several overlapping openings: its fill and one stroke per edge.
        assert!(
            out.board.mask_openings.len() >= shapes,
            "{name} stop shapes"
        );
        // And none is left out.
        assert!(
            !out.notes
                .iter()
                .any(|n| n.message.contains("on layer 29") || n.message.contains("on layer 30")),
            "{name} stop shape omitted"
        );
        let covered = out
            .board
            .copper
            .iter()
            .filter(|c| matches!(c, CopperItem::Via { tented, .. } if *tented == [Some(true);2]))
            .count();
        assert_eq!(
            covered,
            drills.iter().filter(|d| **d <= limit).count(),
            "{name} covered vias"
        );
        let mut notes = BTreeSet::new();
        assert!(
            out.notes.iter().all(|n| notes.insert(&n.message)),
            "{name} repeated note"
        );
    }
}
/// The rule covers vias with a drill of up to 0.5 mm; a via saved as always open stays open.
#[test]
fn a_via_saved_as_always_open_is_not_covered() {
    let xml = format!(
        r#"<eagle version="9"><drawing><layers><layer number="1" name="Top" active="yes"/><layer number="16" name="Bottom" active="yes"/></layers><board><designrules>{}</designrules><signals><signal name="N"><via x="0" y="0" drill="0.3" diameter="1" extent="1-16"/><via x="2" y="0" drill="0.3" diameter="1" extent="1-16" alwaysstop="yes"/><via x="4" y="0" drill="0.3" diameter="1" extent="1-16" alwaysstop="no"/></signal></signals></board></drawing></eagle>"#,
        rules("4mil", "4mil")
    );
    let out = Eagle.read(xml.as_bytes()).unwrap();
    let vias: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via { tented, .. } => Some(*tented),
            _ => None,
        })
        .collect();
    assert_eq!(
        vias,
        vec![[Some(true); 2], [Some(false); 2], [Some(true); 2]]
    );
}

/// The numbers of `boards/mask-twice/README.txt`.
#[test]
fn a_mask_outline_that_goes_around_an_area_twice_opens_it() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/boards/mask-twice/mask-twice.brd"
    );
    let out = Eagle.read(&std::fs::read(path).unwrap()).unwrap();
    // Whether a point is in an opening: inside its outline and in none of its holes.
    let ring = |c: &board_model::Contour, x: f64, y: f64| {
        let mut inside = false;
        for segment in &c.segments {
            let Segment::Line { from, to } = *segment else {
                return None;
            };
            if (from.y > y) != (to.y > y)
                && x < from.x + (y - from.y) / (to.y - from.y) * (to.x - from.x)
            {
                inside = !inside;
            }
        }
        Some(inside)
    };
    let open = |x: f64, y: f64| {
        out.board.mask_openings.iter().any(|o| {
            ring(&o.contour, x, y) == Some(true)
                && o.holes.iter().all(|h| ring(h, x, y) == Some(false))
        })
    };
    // The other openings are the strokes of the pen, whose ends are round. The area is one outline
    // with one hole: the slits leave no slivers.
    let areas: Vec<_> = out
        .board
        .mask_openings
        .iter()
        .filter(|o| ring(&o.contour, 0.0, 0.0).is_some())
        .collect();
    assert_eq!(areas.len(), 1, "{areas:?}");
    assert_eq!(areas[0].holes.len(), 1);
    assert!(open(4.0, 5.0), "{:?}", out.board.mask_openings);
    assert!(open(5.0, 5.0));
    assert!(!open(6.0, 5.0));
    let said = |n: &board_model::Note| n.message.contains("goes around some area twice");
    assert!(out.notes.iter().any(said), "{:?}", out.notes);
}

/// The two edges of a circle with a wide pen are drawn the same way, and it stays a ring.
#[test]
fn a_mask_ring_keeps_its_hole_and_its_arcs() {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/boards/mask-twice/mask-twice.brd"
    ))
    .unwrap();
    let ring = "<circle x=\"5\" y=\"1.5\" radius=\"0.9\" width=\"0.6\" layer=\"29\"/></plain>";
    assert_eq!(text.matches("</plain>").count(), 1);
    let out = Eagle
        .read(text.replace("</plain>", ring).as_bytes())
        .unwrap();
    let arcs = |c: &board_model::Contour| {
        let mut segments = c.segments.iter();
        segments.all(|s| !matches!(s, Segment::Line { .. }))
    };
    let rings = out
        .board
        .mask_openings
        .iter()
        .filter(|o| o.holes.len() == 1 && arcs(&o.contour) && o.holes.iter().all(arcs));
    assert_eq!(rings.count(), 1, "{:?}", out.board.mask_openings);
    assert!(out.notes.iter().any(|n| n
        .message
        .starts_with("1 solder mask opening(s) whose outline")));
}

/// The numbers of `written-boards/mask-stop/README.txt`.
#[test]
fn each_pad_grows_by_its_smaller_side_between_the_bounds() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/written-boards/mask-stop/mask-stop.brd"
    );
    let out = Eagle.read(&std::fs::read(path).unwrap()).unwrap();
    let near = |got: Option<f64>, want: f64| got.is_some_and(|v| (v - want).abs() < 0.001);
    assert!(near(out.board.solder_mask_expansion, 0.1016));
    let pad = |name: &str| {
        out.board
            .copper
            .iter()
            .find_map(|c| match c {
                CopperItem::Pad {
                    number,
                    tented,
                    mask_expansion,
                    ..
                } if number.as_deref() == Some(name) => Some((*tented, *mask_expansion)),
                _ => None,
            })
            .unwrap()
    };
    for (name, want) in [
        ("1", 0.0762),
        ("2", 0.088),
        ("3", 0.1),
        ("4", 0.1016),
        ("5", 0.1),
        ("6", 0.088),
        ("8", 0.1016),
        ("9", 0.09),
    ] {
        let (tented, own) = pad(name);
        assert_eq!(tented, [Some(false); 2], "pad {name}");
        assert!(
            near(own[0], want) && near(own[1], want),
            "pad {name}: {own:?}"
        );
    }
    assert_eq!(pad("7"), ([Some(true); 2], [None; 2]));
    let vias: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                tented,
                mask_expansion,
                ..
            } => Some((*tented, *mask_expansion)),
            _ => None,
        })
        .collect();
    assert_eq!(vias.len(), 3);
    assert_eq!(vias[0], ([Some(true); 2], [None; 2]));
    // At the largest bound a via takes the board's value.
    assert_eq!(vias[1], ([Some(false); 2], [None; 2]));
    assert_eq!(vias[2].0, [Some(false); 2]);
    assert!(near(vias[2].1[0], 0.09) && near(vias[2].1[1], 0.09));
    let said = |start: &str| {
        out.notes
            .iter()
            .filter(|n| n.message.starts_with(start))
            .count()
    };
    assert_eq!(
        said("2 drilled pad(s) or open via(s)"),
        1,
        "{:?}",
        out.notes
    );
    assert_eq!(said("1 hole(s) without a pad"), 1, "{:?}", out.notes);
    assert!(!out.notes.iter().any(|n| n.message.contains("stop-frame")));
}
