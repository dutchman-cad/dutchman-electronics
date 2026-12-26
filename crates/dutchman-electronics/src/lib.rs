//! Dutchman Electronics: the list of board formats this build can read.
//!
//! The neutral board model and the [`InputFormat`] trait live in the `board-model` crate. Each
//! format is its own crate (Altium `.PcbDoc` is `altium-pcbdoc`, KiCad `.kicad_pcb` is `kicad-pcb`), switched on by a cargo feature.
//! This crate only gathers them, so it knows no format's details.

pub use board_model;

pub mod board_data;
pub mod colors;
pub mod convert;
#[cfg(feature = "tscircuit")]
pub mod download;
#[cfg(feature = "gerber")]
mod gerber_set;
#[cfg(feature = "kicad")]
mod kicad_project;
#[cfg(feature = "librepcb")]
mod librepcb_project;
pub mod linked;
pub mod look;
mod model_format;
pub mod model_map;
mod model_map_color;
mod model_map_light;
mod model_names;
pub mod module;
#[cfg(feature = "odbpp")]
mod odb_job;
pub mod overlay;
pub mod package;
mod part_text;
#[cfg(feature = "kicad")]
pub mod schematic;
#[cfg(feature = "tscircuit")]
mod source_inputs;
pub mod standard;
mod step_color;
mod step_scale;
#[cfg(any(feature = "gerber", feature = "odbpp"))]
mod tar;
#[cfg(feature = "tscircuit")]
mod tsc_bodies;
#[cfg(feature = "tscircuit")]
mod tsx;
mod variant;
#[cfg(any(feature = "gerber", feature = "odbpp", feature = "librepcb"))]
// A build with LibrePCB alone reads whole files only.
#[cfg_attr(not(any(feature = "gerber", feature = "odbpp")), allow(dead_code))]
mod zip;
use board_model::{Detection, InputFormat};

#[cfg(feature = "altium")]
pub use altium_pcbdoc;
#[cfg(feature = "gerber")]
pub use gerber;
#[cfg(feature = "kicad")]
pub use kicad_pcb;
#[cfg(feature = "tscircuit")]
pub use tscircuit_json;

/// The Altium format, when this build includes it.
fn altium() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "altium")]
    return Some(Box::new(altium_pcbdoc::Altium));
    #[cfg(not(feature = "altium"))]
    return None;
}

/// The KiCad format, when this build includes it.
fn kicad() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "kicad")]
    return Some(Box::new(kicad_pcb::KiCad));
    #[cfg(not(feature = "kicad"))]
    return None;
}

/// The tscircuit Circuit JSON format, when this build includes it.
fn tscircuit() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "tscircuit")]
    return Some(Box::new(tscircuit_json::CircuitJson));
    #[cfg(not(feature = "tscircuit"))]
    return None;
}

/// The Gerber X2 fab outputs, when this build includes them.
fn gerber_x2() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "gerber")]
    return Some(Box::new(gerber::Gerber));
    #[cfg(not(feature = "gerber"))]
    return None;
}

/// The Eagle / Fusion Electronics XML board, when this build includes it.
fn eagle() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "eagle")]
    return Some(Box::new(eagle_brd::Eagle));
    #[cfg(not(feature = "eagle"))]
    return None;
}

/// The ODB++ job (a folder or ZIP), when this build includes it.
fn odbpp() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "odbpp")]
    return Some(Box::new(odbpp::Odbpp));
    #[cfg(not(feature = "odbpp"))]
    None
}

/// The LibrePCB project (a folder or a `.lppz` archive), when this build includes it.
fn librepcb() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "librepcb")]
    return Some(Box::new(::librepcb::LibrePcb));
    #[cfg(not(feature = "librepcb"))]
    None
}

/// Every input format compiled into this build.
fn ipc2581() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "ipc2581")]
    return Some(Box::new(ipc2581::Ipc2581));
    #[cfg(not(feature = "ipc2581"))]
    None
}

/// The EasyEDA Standard PCB document, when this build includes it.
fn easyeda() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "easyeda")]
    return Some(Box::new(::easyeda::EasyEda));
    #[cfg(not(feature = "easyeda"))]
    None
}

fn gencad() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "gencad")]
    return Some(Box::new(::gencad::Gencad));
    #[cfg(not(feature = "gencad"))]
    None
}

/// The Fritzing sketch, when this build includes it.
fn fritzing() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "fritzing")]
    return Some(Box::new(::fritzing::Fritzing));
    #[cfg(not(feature = "fritzing"))]
    None
}

/// True when a ZIP archive is a Fritzing sketch (`.fzz`), by its first file or by its name, and
/// this build reads those.
pub fn is_fritzing_archive(head: &[u8], extension: Option<&str>) -> bool {
    is_archive(head)
        && fritzing().is_some_and(|format| format.detect(head, extension) == Detection::Yes)
}

/// The DipTrace XML format, when this build includes it.
fn diptrace() -> Option<Box<dyn InputFormat>> {
    #[cfg(feature = "diptrace")]
    return Some(Box::new(::diptrace::DipTrace));
    #[cfg(not(feature = "diptrace"))]
    None
}

pub fn formats() -> Vec<Box<dyn InputFormat>> {
    [
        altium(),
        kicad(),
        tscircuit(),
        gerber_x2(),
        eagle(),
        ipc2581(),
        odbpp(),
        easyeda(),
        librepcb(),
        gencad(),
        fritzing(),
        diptrace(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// A file's extension as the formats see it, lower case: the last suffix, except for the
/// two-part suffixes some formats use (`board.circuit.json` gives `circuit.json`).
pub fn extension_of(path: &std::path::Path) -> Option<String> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    if name.ends_with(".circuit.json") {
        return Some("circuit.json".into());
    }
    path.extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
}

/// True when a file's first bytes are a ZIP archive's. A ZIP is read as a Gerber set (a ZIP of
/// fab outputs), an ODB++ job, or a LibrePCB project, when this build reads them.
pub fn is_zip(head: &[u8]) -> bool {
    #[cfg(any(feature = "gerber", feature = "odbpp", feature = "librepcb"))]
    return zip::is_zip(head);
    #[cfg(not(any(feature = "gerber", feature = "odbpp", feature = "librepcb")))]
    {
        let _ = head;
        false
    }
}

/// True for supported ZIP, gzip and ustar signatures, regardless of the file name.
pub fn is_archive(head: &[u8]) -> bool {
    #[cfg(any(feature = "gerber", feature = "odbpp"))]
    return zip::is_zip(head) || tar::is_tar(head);
    #[cfg(not(any(feature = "gerber", feature = "odbpp")))]
    return is_zip(head);
}

/// How many bytes from the start of a file [`detect`] is given. Eagle boards put `<board>`
/// after their settings and layer tables, 9 to 16 KiB in on our public test boards, so 4 KiB
/// was too few to recognize them by their contents.
pub const DETECT_HEAD_BYTES: usize = 64 * 1024;

/// Picks the format for a file: the first that says [`Detection::Yes`], else the first that
/// says [`Detection::MaybeByName`]. A ZIP goes to the Gerber reader, which says whether it holds
/// a Gerber set, unless it is a Fritzing sketch.
pub fn detect(head: &[u8], extension: Option<&str>) -> Option<Box<dyn InputFormat>> {
    if is_fritzing_archive(head, extension) {
        return fritzing();
    }
    if is_archive(head) {
        return gerber_x2();
    }
    let mut by_name = None;
    for format in formats() {
        match format.detect(head, extension) {
            Detection::Yes => return Some(format),
            Detection::MaybeByName if by_name.is_none() => by_name = Some(format),
            _ => {}
        }
    }
    by_name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_part_extensions() {
        use std::path::Path;
        assert_eq!(
            extension_of(Path::new("a/b.circuit.json")).as_deref(),
            Some("circuit.json")
        );
        assert_eq!(
            extension_of(Path::new("b.PcbDoc")).as_deref(),
            Some("pcbdoc")
        );
        assert_eq!(extension_of(Path::new("b.json")).as_deref(), Some("json"));
        assert_eq!(extension_of(Path::new("noext")), None);
    }

    #[test]
    fn plain_text_is_not_a_board() {
        assert!(detect(b"hello", Some("txt")).is_none());
    }

    #[cfg(all(
        feature = "altium",
        feature = "kicad",
        feature = "tscircuit",
        feature = "gerber",
        feature = "eagle",
        feature = "ipc2581",
        feature = "odbpp",
        feature = "easyeda",
        feature = "librepcb",
        feature = "gencad",
        feature = "fritzing",
        feature = "diptrace"
    ))]
    #[test]
    fn both_formats_are_listed_and_picked_by_name() {
        let ids: Vec<&str> = formats().iter().map(|f| f.id()).collect();
        assert_eq!(
            ids,
            vec![
                "altium_pcbdoc",
                "kicad_pcb",
                "tscircuit_circuit_json",
                "gerber_x2",
                "eagle_brd",
                "ipc2581",
                "odbpp",
                "easyeda_std",
                "librepcb",
                "gencad",
                "fritzing",
                "diptrace"
            ]
        );
        let picked = detect(b"not ole", Some("PcbDoc")).map(|f| f.id());
        assert_eq!(picked, Some("altium_pcbdoc"));
        let picked = detect(b"anything", Some("kicad_pcb")).map(|f| f.id());
        assert_eq!(picked, Some("kicad_pcb"));
    }

    #[cfg(feature = "fritzing")]
    #[test]
    fn a_fritzing_archive_does_not_go_to_the_gerber_reader() {
        // The start of a ZIP archive whose first file has the name of a sketch or of a layer.
        let head = |name: &str| {
            let mut head = b"PK\x03\x04".to_vec();
            head.extend([0; 22]);
            head.extend([u8::try_from(name.len()).unwrap_or(0), 0, 0, 0]);
            head.extend(name.as_bytes());
            head
        };
        let picked = |name: &str, ext: &str| detect(&head(name), Some(ext)).map(|f| f.id());
        assert_eq!(picked("Blink.fz", "zip"), Some("fritzing"));
        assert_eq!(picked("board.gtl", "fzz"), Some("fritzing"));
        assert_ne!(picked("board.gtl", "zip"), Some("fritzing"));
        let part = b"<module fritzingVersion='1' moduleId='a'>";
        assert!(detect(part, Some("fzp")).is_none());
    }

    #[cfg(feature = "kicad")]
    #[test]
    fn kicad_is_picked_by_its_content_whatever_the_name() {
        let picked = detect(b"(kicad_pcb (version 20241229)", Some("txt")).map(|f| f.id());
        assert_eq!(picked, Some("kicad_pcb"));
        let picked = detect(b"(kicad_pcb (version 20241229)", None).map(|f| f.id());
        assert_eq!(picked, Some("kicad_pcb"));
    }
}

#[cfg(feature = "tscircuit")]
mod gltf;
#[cfg(feature = "tscircuit")]
mod obj;
#[cfg(feature = "tscircuit")]
mod stl;

#[cfg(feature = "tscircuit")]
mod wrl;

#[cfg(feature = "tscircuit")]
mod texture;

#[cfg(all(test, feature = "tscircuit"))]
mod mutation_tests;

/// Reads an ODB++ job from in-memory ZIP, tar, or gzip-compressed tar bytes.
/// Returns `Ok(None)` when no job is present. Uses the same bounded archive and
/// job readers as folder-based conversion, without reading or writing files. The board has its
/// solder paste; [`package::build_outcome`] leaves it out of a package.
#[cfg(feature = "odbpp")]
pub fn read_odbpp_archive(bytes: &[u8]) -> Result<Option<board_model::ReadOutcome>, String> {
    odb_job::read_archive(bytes)
}

/// Reads one board of a LibrePCB project from the bytes of a `.lppz` archive, without reading or
/// writing files. `board` names the board when the project has more than one. Returns `Ok(None)`
/// when the archive holds no project.
#[cfg(feature = "librepcb")]
pub fn read_librepcb_archive(
    bytes: &[u8],
    board: Option<&str>,
) -> Result<Option<board_model::ReadOutcome>, String> {
    librepcb_project::read_archive(bytes, board)
}
