//! The hand-written projects of `tests/boards`, against every number of their READMEs, and
//! damaged copies of them.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic
)]

use board_model::{
    Board, CopperItem, Graphic, Hole, HorizontalAnchor, InputFormat, LayerKind, LayerPurpose,
    MarkedItem, PadPaste, PadShape, Point, PourIslands, PourThermal, ReadError, ReadOutcome,
    Segment, Severity, Side, Text, TextFont,
};
use librepcb::{read_project, Tree, Version, BOARDS_PATH, VERSION_PATH};
use std::collections::BTreeMap;
use std::path::Path;

/// The files of a project, in memory.
#[derive(Clone)]
struct Files(BTreeMap<String, Vec<u8>>);

impl Tree for Files {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match self.0.get(path) {
            Some(bytes) if bytes.len() > most => Err(ReadError::TooLarge { bytes: bytes.len() }),
            bytes => Ok(bytes.cloned()),
        }
    }
}

impl Files {
    fn of(name: &str) -> Self {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/boards")
            .join(name);
        let mut out = Self(BTreeMap::new());
        out.add(&root, "");
        out
    }

    fn add(&mut self, root: &Path, below: &str) {
        for entry in std::fs::read_dir(root.join(below)).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            let path = if below.is_empty() {
                name
            } else {
                format!("{below}/{name}")
            };
            if entry.path().is_dir() {
                self.add(root, &path);
            } else {
                self.0.insert(path, std::fs::read(entry.path()).unwrap());
            }
        }
    }

    /// The same project with one text of one file replaced.
    fn with(&self, path: &str, from: &str, to: &str) -> Self {
        let text = String::from_utf8(self.0[path].clone()).unwrap();
        assert!(text.contains(from), "{path} has no {from}");
        let mut out = self.clone();
        out.0
            .insert(path.into(), text.replacen(from, to, 1).into_bytes());
        out
    }

    fn read(&self) -> Result<ReadOutcome, ReadError> {
        read_project(self, None)
    }

    fn error(&self) -> String {
        self.read().unwrap_err().to_string()
    }
}

const BOARD: &str = "boards/main/board.lp";

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

fn at(p: Point, x: f64, y: f64) -> bool {
    near(p.x, x) && near(p.y, y)
}

fn note<'a>(out: &'a ReadOutcome, part: &str) -> &'a str {
    out.notes
        .iter()
        .map(|n| n.message.as_str())
        .find(|m| m.contains(part))
        .unwrap_or_else(|| panic!("no note with {part}: {:#?}", out.notes))
}

/// The copper items of one part, or those of no part.
fn owned<'a>(board: &'a Board, name: Option<&str>) -> Vec<&'a CopperItem> {
    board
        .copper
        .iter()
        .filter(|c| match c {
            CopperItem::Pad { owner, .. } | CopperItem::PolygonPad { owner, .. } => {
                owner.as_deref() == name
            }
            _ => false,
        })
        .collect()
}

/// Where each segment of a contour starts and ends, from its own numbers.
fn ends(s: &Segment) -> (Point, Point) {
    match *s {
        Segment::Line { from, to } => (from, to),
        Segment::Arc {
            center,
            radius,
            start_deg,
            end_deg,
            ..
        } => {
            let on = |deg: f64| Point {
                x: center.x + radius * deg.to_radians().cos(),
                y: center.y + radius * deg.to_radians().sin(),
            };
            (on(start_deg), on(end_deg))
        }
    }
}

#[test]
fn version_2_board_and_layers() {
    let out = Files::of("version-2").read().unwrap();
    let b = &out.board;
    assert_eq!(b.name, "Lamp");
    assert_eq!(b.thickness, Some(1.2));
    let names: Vec<&str> = b.layers.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names[..4], ["top_cu", "in1_cu", "in2_cu", "bot_cu"]);
    assert_eq!(b.layers[0].side, Some(Side::Top));
    assert_eq!(b.layers[3].side, Some(Side::Bottom));
    // Evenly spaced: the bottom copper ends at the board's bottom.
    let depth = |i: usize| b.layers[i].position.unwrap().depth;
    assert!(near(depth(0), 0.0) && near(depth(3), 1.2 - 0.035));
    assert!(near(depth(2) - depth(1), depth(1)));
    let words = &b.appearance.color_words;
    assert_eq!(words.top_solder_mask.as_deref(), Some("green"));
    assert_eq!(words.bottom_silkscreen.as_deref(), Some("white"));

    let outer = &b.outline.outer.segments;
    assert_eq!(outer.len(), 5);
    let Segment::Arc {
        center,
        radius,
        clockwise,
        ..
    } = outer[2]
    else {
        panic!("{outer:?}");
    };
    assert!(at(center, 38.0, 18.0) && near(radius, 2.0) && !clockwise);
    let (from, to) = ends(&outer[2]);
    assert!(at(from, 40.0, 18.0) && at(to, 38.0, 20.0));
    assert_eq!(b.outline.cutouts.len(), 1);
    assert!(at(ends(&b.outline.cutouts[0].segments[0]).1, 22.0, 13.0));
    assert!(b.nets_stated);
    assert_eq!(b.solder_mask_expansion, Some(0.1));
    assert_eq!(b.net_classes.len(), 1);
    assert_eq!(b.net_classes[0].name, "power");
    assert!(b.net_classes[0].nets.contains("GND"));
}

#[test]
fn version_2_parts_and_their_pads() {
    let out = Files::of("version-2").read().unwrap();
    let b = &out.board;
    let [u1, u2] = b.components.as_slice() else {
        panic!("{:?}", b.components);
    };
    assert_eq!(
        (u1.designator.as_str(), u1.footprint.as_str()),
        ("U1", "Test package")
    );
    assert_eq!(u1.comment, "U1 of Lamp");
    assert_eq!(u1.properties["RESISTANCE"], "10 kiloohm");
    assert!(at(u1.at, 10.0, 10.0) && u1.rotation_deg == 90.0 && u1.side == Side::Top);
    // Turned 90 and mirrored in x is, in the model, turned 270 and flipped about its own x axis.
    assert!(at(u2.at, 30.0, 10.0) && u2.rotation_deg == 270.0 && u2.side == Side::Bottom);
    assert!(b.marks.locked.contains(&MarkedItem::Part(0)));
    assert!(!b.marks.locked.contains(&MarkedItem::Part(1)));

    // Pads 1 to 4 and the bare hole.
    let pads = owned(b, Some("U1"));
    assert_eq!(pads.len(), 5);
    let CopperItem::Pad {
        number,
        net,
        layer: 0,
        at: place,
        shape: PadShape::RoundedRectangle { radius_ratio },
        size_x,
        size_y,
        rotation_deg,
        hole: None,
        tented: [None, None],
        mask_expansion: [None, None],
        ..
    } = pads[0]
    else {
        panic!("{:?}", pads[0]);
    };
    assert_eq!(number.as_deref(), Some("1"));
    assert_eq!(net.as_deref(), Some("GND"));
    assert!(at(*place, 9.0, 8.0) && near(*radius_ratio, 0.25) && near(*rotation_deg, 90.0));
    assert!(near(*size_x, 2.0) && near(*size_y, 1.0));

    let CopperItem::Pad {
        net,
        layer,
        at: place,
        shape: PadShape::Round,
        size_x,
        hole: Some(Hole::Round { diameter }),
        plated: true,
        rotation_deg,
        ..
    } = pads[1]
    else {
        panic!("{:?}", pads[1]);
    };
    assert_eq!(net.as_deref(), Some("OUT"));
    assert!(b.is_all_copper(*layer) && at(*place, 9.0, 12.0));
    assert!(near(*size_x, 1.2) && near(*diameter, 0.6) && near(*rotation_deg, 120.0));

    let CopperItem::PolygonPad {
        at: place,
        shapes,
        layer: 0,
        net: None,
        mask_expansion: [Some(mask), None],
        ..
    } = pads[2]
    else {
        panic!("{:?}", pads[2]);
    };
    assert!(at(*place, 11.0, 8.0) && near(*mask, 0.2));
    assert_eq!(shapes[0].segments.len(), 8);
    // The corner at (0.707107, 0.5) of the octagon, turned 90 about (11, 8).
    assert!(shapes[0].segments.iter().any(|s| at(
        ends(s).0,
        10.5,
        8.0 + std::f64::consts::FRAC_1_SQRT_2
    )));

    let CopperItem::PolygonPad {
        at: place,
        shapes,
        tented: [Some(true), None],
        ..
    } = pads[3]
    else {
        panic!("{:?}", pads[3]);
    };
    assert!(at(*place, 11.0, 12.0));
    let round: Vec<_> = shapes[0]
        .segments
        .iter()
        .filter_map(|s| match s {
            Segment::Arc { center, radius, .. } => Some((*center, *radius)),
            Segment::Line { .. } => None,
        })
        .collect();
    assert_eq!(round.len(), 1);
    assert!(at(round[0].0, 11.0, 12.5) && near(round[0].1, 0.5));

    let CopperItem::Pad {
        at: place,
        hole: Some(Hole::Round { diameter }),
        plated: false,
        number: None,
        ..
    } = pads[4]
    else {
        panic!("{:?}", pads[4]);
    };
    assert!(at(*place, 11.0, 10.0) && near(*diameter, 1.0));

    // The same footprint on the bottom.
    let below: Vec<(usize, Point)> = owned(b, Some("U2"))
        .iter()
        .map(|c| match c {
            CopperItem::Pad { layer, at, .. } | CopperItem::PolygonPad { layer, at, .. } => {
                (*layer, *at)
            }
            _ => panic!("{c:?}"),
        })
        .collect();
    for ((_, p), (x, y)) in below.iter().zip([
        (29.0, 12.0),
        (29.0, 8.0),
        (31.0, 12.0),
        (31.0, 8.0),
        (31.0, 10.0),
    ]) {
        assert!(at(*p, x, y), "{p:?} is not at {x}, {y}");
    }
    assert_eq!((below[0].0, below[2].0, below[3].0), (3, 3, 3));
    let net = |i: usize| owned(b, Some("U2"))[i].net().map(str::to_string);
    assert_eq!((net(0).as_deref(), net(1)), (Some("OUT"), None));
}

#[test]
fn version_2_paste_and_clearances() {
    let out = Files::of("version-2").read().unwrap();
    let b = &out.board;
    let index = |owner: &str, wanted: &str| {
        b.copper
            .iter()
            .position(|c| {
                c.pad_number() == Some(wanted)
                    && matches!(c, CopperItem::Pad { owner: Some(o), .. }
                        | CopperItem::PolygonPad { owner: Some(o), .. } if o == owner)
            })
            .unwrap()
    };
    let PadPaste::Rule(shrink) = b.pad_paste[&index("U1", "1")] else {
        panic!("{:?}", b.pad_paste);
    };
    assert!(near(shrink, -0.1));
    assert_eq!(b.pad_paste[&index("U1", "3")], PadPaste::Off);
    // Paste for the pin goes on the side away from the pad's own.
    let [Some(PadPaste::Off), Some(PadPaste::Rule(pin))] = b.hole_paste[&index("U1", "2")] else {
        panic!("{:?}", b.hole_paste);
    };
    assert!(near(pin, -0.12));
    assert!(matches!(
        b.hole_paste[&index("U2", "2")],
        [Some(PadPaste::Rule(_)), Some(PadPaste::Off)]
    ));
    let zones = &b.zone_settings.pads;
    assert_eq!(zones[&index("U1", "3")].clearance, Some(0.3));
    assert!(!zones.contains_key(&index("U1", "1")));
}

#[test]
fn version_2_drawings() {
    let out = Files::of("version-2").read().unwrap();
    let b = &out.board;
    let on = |kind: LayerKind, side: Side, purpose: Option<LayerPurpose>| {
        b.layers
            .iter()
            .position(|l| l.kind == kind && l.side == Some(side) && l.purpose == purpose)
            .unwrap()
    };
    let legend = on(LayerKind::Silkscreen, Side::Top, None);
    let mine: Vec<&Graphic> = b
        .graphics
        .iter()
        .filter(|g| match g {
            Graphic::Line { layer, .. } | Graphic::Arc { layer, .. } => *layer == legend,
            _ => false,
        })
        .collect();
    assert_eq!(mine.len(), 2);
    let Graphic::Line {
        from,
        to,
        width,
        owner,
        ..
    } = mine[0]
    else {
        panic!("{mine:?}");
    };
    // (-3, 2) and (3, 2), turned 90 about (10, 10).
    assert!(at(*from, 8.0, 7.0) && at(*to, 8.0, 13.0) && near(*width, 0.2));
    assert_eq!(owner.as_deref(), Some("U1"));
    let Graphic::Arc {
        center,
        radius,
        start_deg,
        end_deg,
        ..
    } = mine[1]
    else {
        panic!("{mine:?}");
    };
    // The center (3, 1) lies at (9, 13). Clockwise from (8, 13) to (9, 14), so counter-clockwise
    // from 90 to 180 degrees.
    assert!(at(*center, 9.0, 13.0) && near(*radius, 1.0));
    assert!(near(*start_deg, 90.0) && near(*end_deg, 180.0));

    let yard = on(
        LayerKind::Other,
        Side::Bottom,
        Some(LayerPurpose::Courtyard),
    );
    let lines = b
        .graphics
        .iter()
        .filter(|g| matches!(g, Graphic::Line { layer, width, .. } if *layer == yard && near(*width, 0.05)))
        .count();
    assert_eq!(lines, 4);

    // The copper dot of each part, on its own side.
    let dots: Vec<usize> = b
        .copper
        .iter()
        .enumerate()
        .filter_map(|(i, c)| match c {
            CopperItem::Region {
                layer, net: None, ..
            } => {
                assert!(b.marks.part_copper.contains_key(&i));
                Some(*layer)
            }
            _ => None,
        })
        .collect();
    assert_eq!(dots, [0, 3]);
}

#[test]
fn version_2_traces_vias_and_a_pad_of_the_board() {
    let out = Files::of("version-2").read().unwrap();
    let b = &out.board;
    let tracks: Vec<_> = b
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Track {
                layer,
                from,
                to,
                width,
                net,
            } => Some((*layer, *from, *to, *width, net.clone())),
            _ => None,
        })
        .collect();
    let wanted = [
        (0, (9.0, 8.0), (9.0, 5.0), 0.5),
        (0, (12.0, 5.0), (9.0, 5.0), 0.5),
        (1, (12.0, 5.0), (15.0, 5.0), 0.25),
    ];
    assert_eq!(tracks.len(), wanted.len());
    for ((layer, from, to, width, net), (l, f, t, w)) in tracks.iter().zip(wanted) {
        assert_eq!(*layer, l);
        assert!(at(*from, f.0, f.1) && at(*to, t.0, t.1) && near(*width, w));
        assert_eq!(net.as_deref(), Some("GND"));
    }

    let vias: Vec<_> = b
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                at,
                diameter,
                drill,
                tented,
                mask_expansion,
                layers,
                ..
            } => Some((*at, *diameter, *drill, *tented, *mask_expansion, *layers)),
            _ => None,
        })
        .collect();
    assert_eq!(vias.len(), 3);
    let (p, diameter, drill, tented, mask, layers) = vias[0];
    assert!(at(p, 12.0, 5.0) && near(diameter, 1.2) && near(drill, 0.8));
    assert_eq!((tented, layers), ([Some(false); 2], None));
    assert!(near(mask[0].unwrap(), -0.1) && near(mask[1].unwrap(), -0.1));
    let (p, diameter, drill, tented, mask, layers) = vias[1];
    assert!(at(p, 15.0, 5.0) && near(diameter, 0.9) && near(drill, 0.4));
    assert_eq!((tented[1], layers), (Some(false), Some((1, 3))));
    assert_eq!(mask, [None, Some(0.15)]);
    let (p, diameter, drill, _, mask, _) = vias[2];
    assert!(at(p, 20.0, 5.0) && near(diameter, 0.8) && near(drill, 0.3));
    assert_eq!(mask, [Some(0.1); 2]);

    let free = owned(b, None);
    let CopperItem::Pad {
        net,
        layer,
        at: place,
        shape: PadShape::Oval,
        size_x,
        size_y,
        rotation_deg,
        hole:
            Some(Hole::Slot {
                width,
                length,
                rotation_deg: slot,
            }),
        plated: true,
        ..
    } = free
        .iter()
        .find(|c| c.net() == Some("OUT"))
        .expect("the pad of the board")
    else {
        panic!("{free:?}");
    };
    assert_eq!(net.as_deref(), Some("OUT"));
    assert!(b.is_all_copper(*layer) && at(*place, 24.0, 5.0));
    assert!(near(*size_x, 2.5) && near(*size_y, 1.0) && near(*rotation_deg, 20.0));
    assert!(near(*width, 0.6) && near(*length, 1.4) && near(*slot, 0.0));
}

#[test]
fn version_2_areas_holes_and_texts() {
    let out = Files::of("version-2").read().unwrap();
    let b = &out.board;
    let [plane] = b.pours.as_slice() else {
        panic!("{:?}", b.pours);
    };
    assert_eq!(plane.net.as_deref(), Some("GND"));
    assert_eq!(plane.layers.iter().copied().collect::<Vec<_>>(), [3]);
    assert_eq!(plane.outline.segments.len(), 4);
    assert!(plane.copper.is_empty());
    assert_eq!(
        (plane.clearance, plane.min_width, plane.priority),
        (Some(0.25), Some(0.2), Some(3))
    );
    assert_eq!(plane.islands, Some(PourIslands::Remove));
    assert_eq!(
        plane.thermal,
        Some(PourThermal::Spokes {
            gap: 0.3,
            spoke_width: 0.35
        })
    );
    let own = &b.zone_settings.pours[&0].own;
    assert_eq!(own["librepcb.min_board_clearance"], "0.5");
    assert_eq!(own["librepcb.min_npth_clearance"], "0.4");

    let [zone] = b.keepouts.as_slice() else {
        panic!("{:?}", b.keepouts);
    };
    assert_eq!(zone.layers, [0, 2]);
    assert_eq!(
        (zone.tracks, zone.pours, zone.parts),
        (Some(true), Some(true), Some(false))
    );
    assert!(at(ends(&zone.contour.segments[0]).0, 33.0, 13.0));

    let holes: Vec<_> = owned(b, None)
        .into_iter()
        .filter_map(|c| match c {
            CopperItem::Pad {
                at,
                hole: Some(hole),
                plated: false,
                tented,
                mask_expansion,
                ..
            } => Some((*at, *hole, *tented, *mask_expansion)),
            _ => None,
        })
        .collect();
    assert_eq!(holes.len(), 2, "the bent slot is left out");
    assert!(at(holes[0].0, 3.0, 17.0));
    assert_eq!(holes[0].1, Hole::Round { diameter: 2.0 });
    assert_eq!(holes[0].3, [Some(0.5); 2]);
    let Hole::Slot { width, length, .. } = holes[1].1 else {
        panic!("{holes:?}");
    };
    assert!(at(holes[1].0, 6.0, 17.0) && near(width, 1.0) && near(length, 3.0));
    assert_eq!(holes[1].2, [Some(true); 2]);

    let text = |content: &str| -> &Text {
        b.texts
            .iter()
            .find(|t| t.content == content)
            .unwrap_or_else(|| panic!("no text {content}"))
    };
    let name = text("U1");
    assert!(at(name.at, 9.0, 12.0) && near(name.rotation_deg, 90.0));
    assert_eq!(name.anchor.horizontal, HorizontalAnchor::Right);
    assert_eq!(name.component, Some(0));
    assert_eq!(b.layers[name.layer].kind, LayerKind::Silkscreen);
    let title = text("Lamp v3");
    assert!(at(title.at, 20.0, 17.5) && title.component.is_none());
    assert_eq!(title.anchor.horizontal, HorizontalAnchor::Center);
    assert!(near(title.height, 1.0));
    assert!(matches!(title.font, TextFont::Stroke { width, .. } if near(width, 0.2)));
    let back = text("Back");
    assert!(back.mirrored && at(back.at, 30.0, 1.0) && near(back.rotation_deg, 0.0));
    assert_eq!(b.layers[back.layer].side, Some(Side::Bottom));
}

#[test]
fn version_2_says_what_it_leaves_out() {
    let mut out = Files::of("version-2").read().unwrap();
    for expected in [
        "1 accepted warning(s)",
        "1 bent slot(s) without plating: omitted",
        "1 group(s) of limits of the design check: omitted",
        "2 hidden grab area(s)",
        "1 pad function(s)",
        "1 part(s) with a setting for glue",
        "1 plane(s): the file never holds their copper",
        "1 keepout zone(s): what each setting keeps out",
        "3 pad(s) with a shape of their own on inner layers",
        "2 drawing(s) of a documentation layer",
        "4 copper layer(s) whose depth",
        "1 locked flag(s)",
        "3 setting(s) of the editor",
        "2 library item(s) with facts about themselves",
        "2 drawing(s) marked as a place to click on",
        "2 fact(s) about the project",
    ] {
        note(&out, expected);
    }
    assert_eq!(out.notes.len(), 16, "{:#?}", out.notes);
    for n in &out.notes {
        assert!(
            n.severity != Severity::Dropped || n.message.contains("omitted"),
            "{}",
            n.message
        );
    }
    // An output that keeps planes is told that they have no copper, and not that they are gone.
    out.keep_zone_notes(true);
    assert!(!out.notes.iter().any(|n| n.message.contains("plane(s)")));
    assert_eq!(out.board.pour_notes.len(), 1);
}

#[test]
fn version_1_boards_are_chosen_by_name_folder_or_file() {
    let files = Files::of("version-1");
    let e = files.error();
    assert!(
        e.contains("2 boards (first, second)") && e.contains("--board"),
        "{e}"
    );
    for wanted in ["second", "boards/second/board.lp"] {
        let out = read_project(&files, Some(wanted)).unwrap();
        assert!(at(ends(&out.board.outline.outer.segments[0]).1, 20.0, 0.0));
    }
    let renamed = files.with("boards/second/board.lp", "\"second\"", "\"Big one\"");
    assert!(read_project(&renamed, Some("Big one")).is_ok());
    let e = read_project(&files, Some("third")).unwrap_err().to_string();
    assert!(e.contains("no board third; it has first, second"), "{e}");
}

#[test]
fn version_1_mask_rule_with_a_ratio() {
    let files = Files::of("version-1");
    let out = read_project(&files, Some("first")).unwrap();
    assert_eq!(out.board.solder_mask_expansion, None);
    let masks: Vec<_> = out
        .board
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                tented,
                mask_expansion,
                ..
            } => Some((tented[0], mask_expansion[0])),
            _ => None,
        })
        .collect();
    assert_eq!(masks.len(), 3);
    assert_eq!(masks[0].0, Some(false));
    assert!(near(masks[0].1.unwrap(), 0.07));
    assert_eq!(masks[1], (Some(true), None));
    assert_eq!(masks[2], (Some(false), Some(0.25)));
    let plane = &out.board.pours[0];
    assert_eq!((plane.net.as_deref(), plane.clearance), (None, Some(0.3)));
    assert_eq!(plane.thermal, Some(PourThermal::Isolated));
    assert_eq!(plane.islands, Some(PourIslands::Keep));
    assert_eq!(plane.outline.segments.len(), 3);

    let out = read_project(&files, Some("second")).unwrap();
    let CopperItem::Pad { mask_expansion, .. } = &out.board.copper[0] else {
        panic!("{:?}", out.board.copper);
    };
    assert!(near(mask_expansion[0].unwrap(), 0.1));
}

#[test]
fn version_0_1_turns_mirrored_parts_the_other_way() {
    let out = Files::of("version-0.1").read().unwrap();
    let b = &out.board;
    assert_eq!(b.thickness, Some(1.6));
    note(&out, "1 board thickness not in the file: 1.6 mm assumed");
    let [part] = b.components.as_slice() else {
        panic!("{:?}", b.components);
    };
    assert_eq!((part.designator.as_str(), part.side), ("J1", Side::Bottom));
    assert!(near(part.rotation_deg, 270.0));
    assert_eq!(part.comment, "Plug");

    let pads = owned(b, Some("J1"));
    assert_eq!(pads.len(), 4);
    let CopperItem::Pad {
        at: place,
        net,
        layer,
        shape: PadShape::Oval,
        hole: Some(Hole::Round { diameter }),
        ..
    } = pads[0]
    else {
        panic!("{:?}", pads[0]);
    };
    assert!(at(*place, 10.0, 12.0) && near(*diameter, 0.8) && b.is_all_copper(*layer));
    assert_eq!(net.as_deref(), Some("GND"));
    let CopperItem::Pad {
        at: place,
        layer: 1,
        shape: PadShape::Rectangle,
        rotation_deg,
        size_x,
        ..
    } = pads[1]
    else {
        panic!("{:?}", pads[1]);
    };
    assert!(at(*place, 10.0, 8.0) && near(*rotation_deg, 0.0) && near(*size_x, 1.0));
    assert!(matches!(pads[2], CopperItem::PolygonPad { layer: 0, at: p, .. } if at(*p, 8.0, 10.0)));
    assert!(matches!(pads[3], CopperItem::Pad { plated: false, at: p, .. } if at(*p, 13.0, 9.0)));

    let [Graphic::Line { from, to, .. }] = b.graphics.as_slice() else {
        panic!("{:?}", b.graphics);
    };
    assert!(at(*from, 12.0, 13.0) && at(*to, 12.0, 7.0));
    let [text] = b.texts.as_slice() else {
        panic!("{:?}", b.texts);
    };
    assert_eq!(text.content, "J1");
    assert!(text.mirrored && near(text.rotation_deg, 30.0) && at(text.at, 12.0, 12.0));
}

#[test]
fn version_0_1_copper_and_cutouts() {
    let out = Files::of("version-0.1").read().unwrap();
    let b = &out.board;
    // The circle inside the outline is a cutout, although both are on the outline layer.
    let [cutout] = b.outline.cutouts.as_slice() else {
        panic!("{:?}", b.outline);
    };
    assert_eq!(cutout.segments.len(), 2);
    for s in &cutout.segments {
        let Segment::Arc { center, radius, .. } = s else {
            panic!("{cutout:?}");
        };
        assert!(at(*center, 16.0, 4.0) && near(*radius, 1.0));
    }
    assert!(b.copper.iter().any(|c| matches!(c,
        CopperItem::Track { layer: 1, from, to, .. }
            if at(*from, 10.0, 12.0) && at(*to, 5.0, 5.0))));
    let vias: Vec<_> = b
        .copper
        .iter()
        .filter_map(|c| match c {
            CopperItem::Via {
                tented,
                mask_expansion,
                diameter,
                ..
            } => Some((tented[0], mask_expansion[0], *diameter)),
            _ => None,
        })
        .collect();
    assert_eq!(
        vias,
        [(Some(true), None, 0.7), (Some(false), Some(0.1), 1.6)]
    );
    note(&out, "1 square or octagonal via(s): read as round");
    assert_eq!(b.pours[0].thermal, Some(PourThermal::Solid));
    assert_eq!(b.pours[0].islands, Some(PourIslands::Remove));
}

#[test]
fn a_version_that_no_project_shows_is_refused() {
    let files = Files::of("version-2");
    for (line, shown) in [
        ("3", "3"),
        ("LIBREPCB-PROJECT3", "3"),
        ("0.2", "0.2"),
        ("", ""),
    ] {
        let mut other = files.clone();
        other.0.insert(VERSION_PATH.into(), line.into());
        let e = other.error();
        assert!(
            e.contains(&format!("LibrePCB file version \"{shown}\""))
                && e.contains("0.1, 1, and 2"),
            "{e}"
        );
    }
    assert_eq!(
        librepcb::version(b"LIBREPCB-PROJECT2\n").unwrap(),
        Version::V2
    );
    assert_eq!(librepcb::version(b"0.1\n").unwrap(), Version::V0_1);
    assert!(librepcb::version(&[0xff]).is_err());
    let mut none = files;
    none.0.remove(VERSION_PATH);
    assert!(none.error().contains(VERSION_PATH));
}

#[test]
fn damaged_values_are_refused() {
    let files = Files::of("version-2");
    for (path, from, to) in [
        (BOARD, "(inner 2)", "(inner -1)"),
        (BOARD, "(inner 2)", "(inner 4000000000)"),
        (BOARD, "(thickness 1.2)", "(thickness 0)"),
        (BOARD, "(thickness 1.2)", "(thickness NaN)"),
        (BOARD, "(position 10.0 10.0)", "(position 10.0)"),
        (BOARD, "(position 10.0 10.0)", "(position 10.0 1e300)"),
        (BOARD, "(flip false)", "(flip maybe)"),
        (BOARD, "(width 0.5)", "(width 0.0)"),
        (BOARD, "(drill 0.4) (size 0.9)", "(drill 0.9) (size 0.4)"),
        (BOARD, "(from in1_cu)", "(from in9_cu)"),
        (BOARD, "(priority 3)", "(priority three)"),
        (BOARD, "(connect_style thermal)", "(connect_style welded)"),
        (BOARD, "(angle 90.0)", "(angle 360.0)"),
        (BOARD, "(min 0.1) (max 0.1)", "(min 0.2) (max 0.1)"),
        (BOARD, "(shape roundrect)", "(shape star)"),
        (BOARD, "(radius 1.0)", "(radius 1.5)"),
        (BOARD, "(size 2.5 1.0)", "(size 2.5 0.0)"),
        (BOARD, "(design_rules", "(old_rules"),
        (BOARD, "(librepcb_board", "(librepcb_schematic"),
        (BOARDS_PATH, "boards/main/board.lp", "../main/board.lp"),
        (BOARDS_PATH, "boards/main/board.lp", "boards/other/board.lp"),
        (BOARDS_PATH, "(board \"boards/main/board.lp\")", ""),
    ] {
        assert!(files.with(path, from, to).read().is_err(), "{from} -> {to}");
    }
    for path in [BOARD, BOARDS_PATH, "circuit/circuit.lp"] {
        let mut cut = files.clone();
        let bytes = cut.0.get_mut(path).unwrap();
        bytes.truncate(bytes.len() / 2);
        assert!(cut.read().is_err(), "half of {path}");
        cut.0.remove(path);
        assert!(cut.error().contains(path), "no {path}");
    }
}

#[test]
fn a_file_cut_anywhere_never_crashes() {
    let files = Files::of("version-2");
    for path in files.0.keys() {
        for tenth in 0..10 {
            let mut cut = files.clone();
            let bytes = cut.0.get_mut(path).unwrap();
            bytes.truncate(bytes.len() * tenth / 10);
            let _ = cut.read();
        }
    }
}

#[test]
fn oversized_input_is_refused() {
    let files = Files::of("version-2");
    // More nesting, more values, and more shapes than any board has.
    let deep = format!("{}{}", "(a ".repeat(100_000), ")".repeat(100_000));
    let mut nested = files.clone();
    nested.0.insert(BOARD.into(), deep.into_bytes());
    assert!(nested.error().contains("nested too deeply"));
    let many = format!("(librepcb_board{})", " x".repeat(4_000_001));
    let mut wide = files.clone();
    wide.0.insert(BOARD.into(), many.into_bytes());
    assert!(wide.error().contains("too many values"));
    let mut large = files;
    large
        .0
        .insert(BOARD.into(), vec![b' '; librepcb::MAX_FILE_BYTES + 1]);
    assert!(matches!(large.read(), Err(ReadError::TooLarge { .. })));
}

#[test]
fn a_part_without_its_library_keeps_its_place() {
    let mut files = Files::of("version-2");
    files.0.retain(|path, _| !path.starts_with("library/pkg/"));
    let out = files.read().unwrap();
    assert_eq!(out.board.components.len(), 2);
    assert!(owned(&out.board, Some("U1")).is_empty());
    note(&out, "2 part(s) whose device, package, or footprint");
    // The trace from its pad has no end any more; the two others stay.
    note(&out, "1 trace(s) with an end we cannot find");
}

#[test]
fn unknown_records_are_counted() {
    let files = Files::of("version-2").with(
        BOARD,
        "(thickness 1.2)",
        "(thickness 1.2) (dimension (length 4.0)) (dimension (length 5.0))",
    );
    let out = files.read().unwrap();
    assert_eq!(
        note(&out, "dimension"),
        "2 unknown record(s) dimension in librepcb_board: omitted"
    );
    let files = Files::of("version-2").with(BOARD, "(layer top_legend)", "(layer secret_ink)");
    note(
        &files.read().unwrap(),
        "1 text(s) on the mask, on an outline",
    );
}

#[test]
fn a_keepout_of_a_part_names_the_part() {
    let package = "library/pkg/00000000-0000-4000-8000-000000000500/package.lp";
    let hole = "(hole 00000000-0000-4000-8000-000000000544";
    let zone = format!(
        "(zone 00000000-0000-4000-8000-000000000545 (top true) (inner false) (bottom false)
   (no_copper true) (no_planes true) (no_exposure false) (no_devices false)
   (vertex (position 1.0 1.0) (angle 0.0))
   (vertex (position 2.0 1.0) (angle 0.0))
   (vertex (position 2.0 2.0) (angle 0.0))
  )
  {hole}"
    );
    let out = Files::of("version-2").with(package, hole, &zone).read();
    let mut found: Vec<_> = (out.unwrap().board.keepouts.into_iter())
        .map(|k| (k.owner, k.layers))
        .collect();
    found.sort();
    // The second part is on the bottom. The keepout of the board belongs to no part.
    let part = |name: &str| Some(name.to_string());
    assert_eq!(
        found,
        [
            (None, vec![0, 2]),
            (part("U1"), vec![0]),
            (part("U2"), vec![3])
        ]
    );
}

#[test]
fn a_hole_off_the_middle_and_a_second_one() {
    let board = "(diameter 0.6)\n    (vertex (position 0.4 0.0) (angle 0.0))\n    (vertex (position -0.4 0.0) (angle 0.0))\n   )";
    let files = Files::of("version-2")
        .with(
            BOARD,
            board,
            "(diameter 0.6)
    (vertex (position 0.5 0.0) (angle 0.0))
   )
   (hole 00000000-0000-4000-8000-000000000224 (diameter 0.4)
    (vertex (position -0.5 0.0) (angle 0.0))
   )",
        )
        .with(
            BOARD,
            "(position 24.0 5.0) (rotation 20.0)",
            "(position 24.0 5.0) (rotation 0.0)",
        );
    let out = files.read().unwrap();
    let free: Vec<_> = owned(&out.board, None)
        .into_iter()
        .filter(|c| c.net() == Some("OUT"))
        .collect();
    let [CopperItem::PolygonPad {
        at: first,
        shapes,
        hole: Some(Hole::Round { diameter }),
        ..
    }, CopperItem::Pad {
        at: second, size_x, ..
    }] = free.as_slice()
    else {
        panic!("{free:?}");
    };
    // The pad's copper stays about (24, 5), and the hole is drilled beside its middle.
    assert!(at(*first, 24.5, 5.0) && near(*diameter, 0.6));
    assert!(at(*second, 23.5, 5.0) && near(*size_x, 0.4));
    let left = shapes[0]
        .segments
        .iter()
        .map(|s| ends(s).0.x)
        .fold(f64::INFINITY, f64::min);
    assert!(near(left, 24.0 - 1.25), "{left}");
    note(&out, "1 further hole(s) of a pad");
}

#[test]
fn layers_are_listed_with_their_counts() {
    let listed = librepcb::layers(&Files::of("version-2"), None).unwrap();
    let row = |name: &str| listed.iter().find(|l| l.name == name).unwrap();
    assert_eq!(row("top_cu").drawn_as.name(), "copper-1");
    assert_eq!(row("bot_cu").drawn_as.name(), "copper-4");
    assert_eq!(row("all copper layers").drawn_as.name(), "copper-all");
    assert_eq!(row("top_legend").drawn_as.name(), "silkscreen-top");
    assert_eq!(row("top_courtyard").purpose, Some(LayerPurpose::Courtyard));
    // Two traces and the dot; vias at (12, 5) and (20, 5); pads 1, 3, and 4 of U1.
    let top = row("top_cu").counts;
    assert_eq!((top.lines, top.areas, top.vias, top.pads), (2, 1, 2, 3));
    assert_eq!(row("bot_cu").counts.vias, 3);
}

#[test]
fn one_file_alone_is_refused() {
    let format = librepcb::LibrePcb;
    let e = format.read(b"(librepcb_board)").unwrap_err().to_string();
    assert!(e.contains("folder"), "{e}");
    assert_eq!(format.id(), "librepcb");
}
