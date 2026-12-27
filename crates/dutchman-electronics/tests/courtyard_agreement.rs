//! Whether the readers give the same courtyard outlines for the same board when each is asked for
//! them through a layer mapping (`purpose:CourtyardTop` and `purpose:CourtyardBottom`).
//!
//! What our test boards hold, which decides what can be compared:
//! - Only k10-feature-sweep has courtyard geometry (one rectangle per side on its part U1), and
//!   only as a KiCad file. We have no Gerber, ODB++ or IPC-2581 export of it.
//! - The boards we exported to Gerber, ODB++ and IPC-2581 (k10-via-fill, k10-one-resistor,
//!   k10-one-bottom-resistor, k10-model-placements) carry no courtyard geometry in any format:
//!   their KiCad files draw none, and the exports hold the courtyard layers empty (Gerber files
//!   with no objects, ODB++ `F 0`, IPC-2581 layers with no features).
//! - The ODB++ reader takes no layer mapping yet. It refuses one instead of ignoring it, which this
//!   test pins so a silent change shows. The IPC-2581 reader's courtyards are compared with the KiCad
//!   ones in its own `tests/mapping.rs`.
#![cfg(all(
    feature = "kicad",
    feature = "gerber",
    feature = "odbpp",
    feature = "ipc2581"
))]

use board_model::{Board, Graphic, InputFormat, LayerKind, LayerMap, Segment, Side};
use dutchman_electronics::gerber::{read_set_mapped, SetFile};
use dutchman_electronics::kicad_pcb::KiCad;
use dutchman_electronics::package::{build_selected, Selection};
use ipc2581::Ipc2581;
use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const MAPPING: &str =
    "purpose:CourtyardTop=silkscreen-top\npurpose:CourtyardBottom=silkscreen-bottom";

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// A courtyard outline: its side and bounding box (min x, min y, max x, max y).
type Outline = (Side, [f64; 4]);

fn bounds(segments: &[Segment]) -> Option<[f64; 4]> {
    let mut b: Option<[f64; 4]> = None;
    let mut add = |x: f64, y: f64| {
        let v = b.get_or_insert([x, y, x, y]);
        v[0] = v[0].min(x);
        v[1] = v[1].min(y);
        v[2] = v[2].max(x);
        v[3] = v[3].max(y);
    };
    for s in segments {
        match s {
            Segment::Line { from, to } => {
                add(from.x, from.y);
                add(to.x, to.y);
            }
            Segment::Arc { center, radius, .. } => {
                add(center.x - radius, center.y - radius);
                add(center.x + radius, center.y + radius);
            }
        }
    }
    b
}

/// One outline per (courtyard layer, owning part): the bounding box of every stroke and area the
/// layer holds for that part, sorted by side then position. A KiCad rectangle with no fill is
/// drawn as four strokes, so the box is the strokes' centerlines.
fn courtyards(board: &Board) -> Vec<Outline> {
    let mut groups: Vec<(usize, Option<String>, Vec<Segment>)> = Vec::new();
    for g in &board.graphics {
        let (layer, owner, mut segments) = match g {
            Graphic::Area {
                layer,
                contour,
                owner,
                ..
            }
            | Graphic::Path {
                layer,
                contour,
                owner,
                ..
            } => (*layer, owner.clone(), contour.segments.clone()),
            Graphic::Line {
                layer,
                from,
                to,
                owner,
                ..
            } => (
                *layer,
                owner.clone(),
                vec![Segment::Line {
                    from: *from,
                    to: *to,
                }],
            ),
            Graphic::Arc { .. } => continue,
        };
        let is_courtyard = board.layers.get(layer).is_some_and(|l| {
            let name = l.name.to_ascii_lowercase();
            name.contains("courtyard") || name.contains("crtyd")
        });
        if !is_courtyard {
            continue;
        }
        match groups
            .iter_mut()
            .find(|(l, o, _)| *l == layer && *o == owner)
        {
            Some((_, _, all)) => all.append(&mut segments),
            None => groups.push((layer, owner, segments)),
        }
    }
    let mut found: Vec<Outline> = groups
        .iter()
        .filter_map(|(layer, _, segments)| {
            Some((board.layers.get(*layer)?.side?, bounds(segments)?))
        })
        .collect();
    found.sort_by(|a, b| {
        (a.0 as u8, a.1.map(|v| (v * 1000.0).round() as i64))
            .cmp(&(b.0 as u8, b.1.map(|v| (v * 1000.0).round() as i64)))
    });
    found
}

fn kicad(name: &str) -> Result<board_model::ReadOutcome> {
    let bytes = std::fs::read(crates().join(format!("kicad-pcb/tests/boards/{name}.kicad_pcb")))?;
    Ok(KiCad.read_mapped(&bytes, &LayerMap::parse(MAPPING)?)?)
}

fn gerber_set(name: &str) -> Result<Vec<SetFile>> {
    let dir = crates().join("gerber/tests/boards").join(name);
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_file() {
            files.push(SetFile {
                name: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                bytes: std::fs::read(&path)?,
            });
        }
    }
    files.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(files)
}

#[test]
fn k10_feature_sweep_courtyards_match_the_boards_numbers() -> Result<()> {
    // From crates/kicad-pcb/tests/boards/k10-feature-sweep.README.txt: U1 is at (100, 100) and
    // draws F.CrtYd (115,130)-(119,134) and B.CrtYd (121,130)-(125,134) in KiCad's Y-down page
    // millimeters; the neutral model negates Y.
    let out = kicad("k10-feature-sweep")?;
    let found = courtyards(&out.board);
    let expect: [Outline; 2] = [
        (Side::Top, [115.0, -134.0, 119.0, -130.0]),
        (Side::Bottom, [121.0, -134.0, 125.0, -130.0]),
    ];
    assert_eq!(found.len(), expect.len(), "{found:?}");
    for (f, e) in found.iter().zip(expect.iter()) {
        assert_eq!(f.0, e.0, "{found:?}");
        for (a, b) in f.1.iter().zip(e.1.iter()) {
            assert!((a - b).abs() < 0.001, "{found:?}");
        }
    }
    Ok(())
}

#[test]
fn exports_of_boards_with_no_courtyard_geometry_agree_with_kicad_on_none() -> Result<()> {
    for name in [
        "k10-one-resistor",
        "k10-one-bottom-resistor",
        "k10-model-placements",
        "k10-via-fill",
    ] {
        assert!(
            courtyards(&kicad(name)?.board).is_empty(),
            "{name}: KiCad reads a courtyard"
        );
        // The ODB++ reader takes no mapping yet: expected difference, it refuses.
        let odb = build_selected(
            &crates().join(format!("odbpp/tests/boards/{name}")),
            &[],
            &[],
            &[],
            &Selection {
                layer_map: Some(&LayerMap::parse(MAPPING)?),
                ..Selection::default()
            },
        );
        assert!(
            odb.as_ref()
                .err()
                .is_some_and(|e| e.contains("--layer does not apply to an ODB++ job")),
            "{name}: {:?}",
            odb.map(|_| ())
        );
        let path = crates().join(format!("ipc2581/tests/boards/{name}.xml"));
        let ipc = build_selected(
            &path,
            &std::fs::read(&path)?,
            &[],
            &[],
            &Selection {
                layer_map: Some(&LayerMap::parse(MAPPING)?),
                ..Selection::default()
            },
        );
        assert!(ipc.is_ok(), "{name}: {:?}", ipc.map(|_| ()));
        let out = Ipc2581.read_mapped(&std::fs::read(&path)?, &LayerMap::parse(MAPPING)?)?;
        assert!(
            courtyards(&out.board).is_empty(),
            "{name}: IPC-2581 reads a courtyard"
        );
    }
    Ok(())
}

#[test]
fn the_gerber_courtyard_files_of_k10_via_fill_draw_no_outline() -> Result<()> {
    // KiCad writes F_Courtyard.gbr and B_Courtyard.gbr as FileFunction Other,User with no
    // objects, so they carry no purpose and `purpose:Courtyard...` finds nothing; a mapping by
    // file name reads them and draws nothing, the same count (none) as the KiCad reading.
    let files = gerber_set("k10-via-fill")?;
    // Two files cannot share one role, so the legend files that hold it are left out first.
    let mapping = LayerMap::parse(
        "k10-via-fill-F_Silkscreen.gto=none\nk10-via-fill-B_Silkscreen.gbo=none\n\
         k10-via-fill-F_Courtyard.gbr=silkscreen-top\nk10-via-fill-B_Courtyard.gbr=silkscreen-bottom",
    )?;
    let out = read_set_mapped("k10-via-fill-job.gbrjob", &files, &mapping)?;
    assert!(courtyards(&out.board).is_empty());
    let silk_areas = out
        .board
        .graphics
        .iter()
        .filter(|g| {
            matches!(g, Graphic::Area { layer, .. }
                if out.board.layers.get(*layer).is_some_and(|l| l.kind == LayerKind::Silkscreen
                    && l.name.contains("Courtyard")))
        })
        .count();
    assert_eq!(silk_areas, 0);
    Ok(())
}
