#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
//! We compare via rings, drills, spans, nets, and stated protection in our CC0 exports.
//! Dimensions come from the source README files. Finished mask openings are checked in
//! `mask_formats_agree.rs`; Gerber uses those contours instead of automatic openings.
#![cfg(all(
    feature = "kicad",
    feature = "odbpp",
    feature = "ipc2581",
    feature = "gerber"
))]

use std::path::{Path, PathBuf};

use board_model::{
    Board, CopperItem, InputFormat, LayerKind, ReadError, ReadOutcome, ViaProtection,
};
use gerber::SetFile;
use odbpp::Tree;

const TOLERANCE: f64 = 0.001;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOLERANCE
}

fn crates() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// One via, reduced to what every format can be asked for.
#[derive(Clone, Debug)]
struct Via {
    x: f64,
    y: f64,
    diameter: f64,
    drill: f64,
    /// Copper layer numbers counted from the top, 0 first.
    span: (usize, usize),
    last_copper: usize,
    net: Option<String>,
    protection: ViaProtection,
    tented: [Option<bool>; 2],
}

fn vias(board: &Board) -> Vec<Via> {
    let copper: Vec<usize> = board
        .layers
        .iter()
        .enumerate()
        // The Gerber reader adds one copper-kind layer that holds every drill; it is no layer
        // of the stack.
        .filter(|(_, l)| matches!(l.kind, LayerKind::Copper | LayerKind::Plane))
        .filter(|(_, l)| !l.name.starts_with("drills (all"))
        .map(|(i, _)| i)
        .collect();
    let number = |index: usize| copper.iter().position(|c| *c == index).unwrap();
    assert!(copper.len() >= 2);
    let mut found: Vec<Via> = board
        .copper
        .iter()
        .filter_map(|item| match item {
            CopperItem::Via {
                protection,
                net,
                at,
                diameter,
                drill,
                tented,
                layers,
                ..
            } => Some(Via {
                x: at.x,
                y: at.y,
                diameter: *diameter,
                drill: *drill,
                span: match layers {
                    Some((a, b)) => (number(*a), number(*b)),
                    None => (0, copper.len() - 1),
                },
                last_copper: copper.len() - 1,
                net: net.clone(),
                protection: *protection,
                tented: *tented,
            }),
            _ => None,
        })
        .collect();
    found.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    found
}

struct Folder(PathBuf);

impl Tree for Folder {
    fn file(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        match std::fs::read(self.0.join(path)) {
            Ok(b) if b.len() > most => Err(ReadError::TooLarge { bytes: b.len() }),
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(ReadError::Invalid(e.to_string())),
        }
    }
    fn head(&self, path: &str, most: usize) -> Result<Option<Vec<u8>>, ReadError> {
        Ok(self.file(path, usize::MAX)?.map(|mut b| {
            b.truncate(most);
            b
        }))
    }
}

fn kicad(name: &str) -> ReadOutcome {
    let path = crates().join(format!("kicad-pcb/tests/boards/{name}.kicad_pcb"));
    kicad_pcb::KiCad
        .read(&std::fs::read(path).unwrap())
        .unwrap()
}

fn odbpp(name: &str) -> ReadOutcome {
    let root = crates().join("odbpp/tests/boards").join(name);
    let tree = Folder(root);
    let info = tree.file(odbpp::INFO_PATH, 1 << 24).unwrap().unwrap();
    let matrix = tree.file(odbpp::MATRIX_PATH, 1 << 24).unwrap().unwrap();
    odbpp::read_job(&info, &matrix)
        .unwrap()
        .read(&tree)
        .unwrap()
}

fn ipc2581(name: &str) -> ReadOutcome {
    let path = crates().join(format!("ipc2581/tests/boards/{name}.xml"));
    ipc2581::Ipc2581
        .read(&std::fs::read(path).unwrap())
        .unwrap()
}

fn gerber(name: &str) -> ReadOutcome {
    let dir = crates().join("gerber/tests/boards").join(name);
    let files: Vec<SetFile> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap())
        .filter(|e| e.path().is_file())
        .map(|e| SetFile {
            name: e.file_name().to_string_lossy().into_owned(),
            bytes: std::fs::read(e.path()).unwrap(),
        })
        .collect();
    gerber::read_set(&format!("{name}-job.gbrjob"), &files).unwrap()
}

/// What an export is expected to keep of the KiCad reading.
#[derive(Clone, Copy, PartialEq)]
enum Keeps {
    /// Protection as KiCad has it: filled, capped, and plugged on each side.
    Protection,
    /// No protection at all: the export has no field for it (see each board's README.txt).
    NoProtection,
}

/// Compares every via of `export` with the KiCad reading of the same board.
fn compare(name: &str, format: &str, kicad: &[Via], export: &[Via], keeps: Keeps) {
    assert_eq!(kicad.len(), export.len(), "{name} {format}: via count");
    for k in kicad {
        let found: Vec<&Via> = export
            .iter()
            .filter(|e| near(e.x, k.x) && near(e.y, k.y))
            .collect();
        assert_eq!(found.len(), 1, "{name} {format}: via at {},{}", k.x, k.y);
        let e = found[0];
        let at = format!("{name} {format}: via at {},{}", k.x, k.y);
        assert!(
            near(e.diameter, k.diameter),
            "{at}: pad {} vs {}",
            e.diameter,
            k.diameter
        );
        assert!(
            near(e.drill, k.drill),
            "{at}: drill {} vs {}",
            e.drill,
            k.drill
        );
        assert_eq!(e.span, k.span, "{at}: span");
        assert_eq!(e.last_copper, k.last_copper, "{at}: copper layer count");
        // A net the export does not name is not compared; one it names must agree.
        if e.net.is_some() {
            assert_eq!(e.net, k.net, "{at}: net");
        }
        // Tenting is read from the mask artwork: a side the export states must agree.
        for (side, (export, kicad)) in e.tented.iter().zip(&k.tented).enumerate() {
            let reaches_face = if side == 0 {
                k.span.0 == 0
            } else {
                k.span.1 == k.last_copper
            };
            if format != "gerber" && reaches_face && export.is_some() {
                assert_eq!(export, kicad, "{at}: tenting of side {side}");
            }
        }
        let flags = |p: &ViaProtection| {
            (
                p.filled == Some(true),
                p.capped == Some(true),
                p.plugged[0] == Some(true),
                p.plugged[1] == Some(true),
            )
        };
        match keeps {
            Keeps::Protection => {
                assert_eq!(
                    flags(&e.protection),
                    flags(&k.protection),
                    "{at}: protection"
                )
            }
            Keeps::NoProtection => {
                // The export carries no fill, cap, or plug data, so every property is unknown.
                assert!(
                    e.protection.is_unknown(),
                    "{at}: protection {:?}",
                    e.protection
                )
            }
        }
    }
}

/// The five vias of k10-via-fill (README.txt, KiCad's coordinates are Y down): centers
/// (110, 110), (120, 110), (130, 110), (110, 120), and (120, 120), all 0.3 mm drill, 0.6 mm
/// diameter, and net GND. V5 is blind from F.Cu to In1.Cu; the rest run through.
fn check_via_fill(vias: &[Via]) {
    assert_eq!(vias.len(), 5);
    for (x, y, last) in [
        (110.0, -110.0, 3),
        (120.0, -110.0, 3),
        (130.0, -110.0, 3),
        (110.0, -120.0, 3),
        (120.0, -120.0, 1),
    ] {
        let v = vias.iter().find(|v| near(v.x, x) && near(v.y, y)).unwrap();
        assert!(near(v.diameter, 0.6) && near(v.drill, 0.3));
        assert_eq!(v.span, (0, last));
    }
}

#[test]
fn via_fill_vias_agree_between_kicad_odbpp_ipc2581_and_gerber() {
    let name = "k10-via-fill";
    let kicad = vias(&kicad(name).board);
    check_via_fill(&kicad);
    // The ODB++ export keeps fill, cap, and the plugs as protection layers of the job.
    let odb = vias(&odbpp(name).board);
    check_via_fill(&odb);
    compare(name, "odbpp", &kicad, &odb, Keeps::Protection);
    // The positive protection layers are documented in docs/ipc2581/format-notes.md,
    // which corrects the older README's claim that the XML carries no protection.
    let ipc = vias(&ipc2581(name).board);
    check_via_fill(&ipc);
    compare(name, "ipc2581", &kicad, &ipc, Keeps::Protection);
    let gerber = vias(&gerber(name).board);
    check_via_fill(&gerber);
    compare(name, "gerber", &kicad, &gerber, Keeps::NoProtection);
    // The README gives net GND; do not let missing net names hide a disagreement.
    for found in [&kicad, &odb, &ipc, &gerber] {
        assert!(found.iter().all(|v| v.net.as_deref() == Some("GND")));
    }
    // Automatic Gerber openings stay disabled; the explicit mask contours carry them.
    assert!(gerber.iter().all(|v| v.tented == [Some(true); 2]));
}

#[test]
fn track_arc_via_and_tenting_span_vias_agree_between_kicad_odbpp_and_ipc2581() {
    for name in ["k10-one-track-arc-via", "k10-via-tenting-spans"] {
        let kicad = vias(&kicad(name).board);
        assert!(!kicad.is_empty());
        // Neither board has a fill, cap, or plug (their README.txt files give none), and
        // these two exports carry no such data for them.
        compare(
            name,
            "odbpp",
            &kicad,
            &vias(&odbpp(name).board),
            Keeps::NoProtection,
        );
        compare(
            name,
            "ipc2581",
            &kicad,
            &vias(&ipc2581(name).board),
            Keeps::NoProtection,
        );
    }
}
